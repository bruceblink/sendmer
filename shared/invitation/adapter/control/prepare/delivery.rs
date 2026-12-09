//! One original authorized handoff, checked Core receive and signed receipt.
//!
//! Receipt failure never removes or relabels successfully committed output.
use super::{Outcome, POLL, PreparedReservation};
use crate::invitation::control::{
    ControlError, ReceiverReservation,
    budget::Resource,
    wire::{DeliveryReply, Kind},
};
use sendmer::{AppHandle, ReceiveFileExpectation, ReceiveOptions, ReceiveResult};
use tokio::sync::watch;

impl PreparedReservation<'_> {
    /// Only the private, joined worker can issue the original live Ticket.
    /// A valid receipt consumes the invitation before provider shutdown.
    pub fn deliver(self) -> Outcome {
        self.deliver_inner(false)
    }

    /// Explicit trusted-local opt-in for the signed one-grant candidate.
    /// Retains the same provider, Ticket, absolute deadline and receipt.
    /// No second Core receive is enabled by this method alone.
    pub fn deliver_with_resume(self) -> Outcome {
        self.deliver_inner(true)
    }

    fn deliver_inner(self, allow_resume: bool) -> Outcome {
        let Self {
            mut worker,
            reservation,
        } = self;
        let result = (|| {
            let ticket = worker.issue_ticket(&reservation)?;
            let mut wire = reservation.wire;
            let (envelope, delivery) = reservation.authorization.seal_ticket(&ticket)?;
            drop(ticket);
            worker.check_live()?;
            wire.boundary()?;
            delivery.check_live()?;
            wire.write_envelope(&envelope)?;
            let receipt = match wire.read_delivery_reply(allow_resume)? {
                DeliveryReply::Receipt(receipt) => receipt,
                DeliveryReply::Resume(request) => {
                    worker.check_live()?;
                    // Reject already-observed peer EOF/unexpected bytes before
                    // granting. A half-closed socket may still be writable.
                    wire.boundary()?;
                    let grant = delivery.grant_resume(&request)?;
                    worker.check_live()?;
                    wire.boundary()?;
                    wire.write(Kind::ResumeGrant, &grant)?;
                    // The second message must be the receipt, never another
                    // request. Registry independently guards one grant.
                    wire.read::<64>(Kind::Receipt)?
                }
            };
            delivery.complete(&receipt)?;
            worker.finish_success()
        })();
        if result.is_err() {
            worker.finish()?;
        }
        result
    }
}

/// Actual Core result and separate local receipt-send status.
/// A sent receipt is not proof of the remote Registry's final settlement.
pub struct ReceivedFile {
    pub result: ReceiveResult,
    pub receipt: Outcome,
}

impl ReceiverReservation<'_> {
    /// Receive the single approved TM1 root using only the original envelope.
    /// Output and recovery options are trusted local settings.
    pub fn receive_file(
        self,
        options: ReceiveOptions,
        events: AppHandle,
    ) -> Result<ReceivedFile, ControlError> {
        let Self {
            authorization,
            mut wire,
        } = self;
        authorization.view()?;
        let _lease = wire.budget().acquire(Resource::Share)?;
        let envelope = wire.read_envelope()?;
        let opened = authorization.open_ticket(envelope)?;
        let summary = opened.summary();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|_| ControlError::Core)?;
        wire.boundary()?;
        let (cancel, signal) = watch::channel(false);
        let (result, interrupted) = rt.block_on(async {
            let transfer = sendmer::receive_expected_file(
                opened.ticket()?,
                options,
                ReceiveFileExpectation {
                    root_hash: summary.root_hash,
                    size: summary.size,
                },
                events,
                Some(signal),
            );
            tokio::pin!(transfer);
            let mut interrupted = None;
            let result = loop {
                tokio::select! {
                    biased;
                    result = &mut transfer => break result,
                    () = tokio::time::sleep(POLL) => {
                        if let Err(error) = wire.boundary() {
                            interrupted = Some(error);
                            cancel.send_replace(true);
                            break transfer.await;
                        }
                    }
                }
            };
            Ok::<_, ControlError>((result, interrupted))
        })?;
        // Actual Core outcome is authoritative; do not infer a Cancelled
        // terminal from socket EOF or overwrite an actual successful export.
        let result = result.map_err(|_| ControlError::Core)?;
        let receipt = (|| {
            if let Some(error) = interrupted {
                return Err(error);
            }
            wire.boundary()?;
            let receipt = opened.receipt()?;
            wire.write(Kind::Receipt, &receipt)
        })();
        Ok(ReceivedFile { result, receipt })
    }
}

#[cfg(test)]
mod tests;
