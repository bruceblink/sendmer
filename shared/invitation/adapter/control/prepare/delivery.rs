//! One original authorized handoff, checked Core receive and signed receipt.
//!
//! Receipt failure never removes or relabels successfully committed output.
use super::{Outcome, POLL, PreparedReservation};
use crate::invitation::admission::consent::delivery::OpenedTicket;
use crate::invitation::control::{
    ControlError, ReceiverReservation,
    budget::Resource,
    wire::{DeliveryReply, Kind, Wire},
};
use sendmer::{AppHandle, ReceiveFileExpectation, ReceiveOptions, ReceiveResult};
use std::future::Future;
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
        self.receive_file_inner(options, events, false)
    }

    /// Explicit local recovery choice.
    ///
    /// A second checked Core call is possible only after the first has settled a retryable idle timeout, verified
    /// persistent ranges, and the original sender grants one resume.
    pub fn receive_file_with_resume(
        self,
        options: ReceiveOptions,
        events: AppHandle,
    ) -> Result<ReceivedFile, ControlError> {
        self.receive_file_inner(options, events, true)
    }

    fn receive_file_inner(
        self,
        options: ReceiveOptions,
        events: AppHandle,
        allow_resume: bool,
    ) -> Result<ReceivedFile, ControlError> {
        let Self {
            authorization,
            mut wire,
        } = self;
        authorization.view()?;
        let _lease = wire.budget().acquire(Resource::Share)?;
        let envelope = wire.read_envelope()?;
        let opened = authorization.open_ticket(envelope)?;
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|_| ControlError::Core)?;
        wire.boundary()?;
        let (result, interrupted) = rt.block_on(receive_attempt(
            &opened,
            &mut wire,
            options,
            events,
            allow_resume,
        ))?;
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

// Observe the original connection throughout actual Core work, including
// cleanup. Never detach a future on revocation or deadline.
async fn monitor<F: Future>(
    wire: &Wire<'_>,
    cancel: watch::Sender<bool>,
    transfer: F,
) -> (F::Output, Option<ControlError>) {
    tokio::pin!(transfer);
    loop {
        tokio::select! {
            biased;
            result = &mut transfer => return (result, None),
            () = tokio::time::sleep(POLL) => {
                if let Err(error) = wire.boundary() {
                    cancel.send_replace(true);
                    return (transfer.await, Some(error));
                }
            }
        }
    }
}

type AttemptResult = (sendmer::CheckedReceiveResult, Option<ControlError>);

async fn receive_attempt(
    opened: &OpenedTicket,
    wire: &mut Wire<'_>,
    options: ReceiveOptions,
    events: AppHandle,
    allow_resume: bool,
) -> Result<AttemptResult, ControlError> {
    let summary = opened.summary();
    let expected = ReceiveFileExpectation {
        root_hash: summary.root_hash,
        size: summary.size,
    };
    let (cancel, signal) = watch::channel(false);
    if !allow_resume {
        return Ok(monitor(
            wire,
            cancel,
            sendmer::receive_expected_file(
                opened.ticket()?,
                options,
                expected,
                events,
                Some(signal),
            ),
        )
        .await);
    }

    let ((first, evidence), interrupted) = monitor(
        wire,
        cancel,
        sendmer::receive_expected_file_recoverable(
            opened.ticket()?,
            options,
            expected,
            events.clone(),
            Some(signal),
        ),
    )
    .await;
    if first.is_ok() || interrupted.is_some() {
        return Ok((first, interrupted));
    }
    let Some(evidence) = evidence else {
        return Ok((first, None));
    };

    // No additional Ticket, PAKE, consent or lease. Local evidence is not
    // authority to resume; verify the original peer's one-time signed grant.
    wire.boundary()?;
    let request = opened.resume_request()?;
    wire.write(Kind::ResumeRequest, &request)?;
    let grant = wire.read::<64>(Kind::ResumeGrant)?;
    opened.verify_resume_grant(&request, &grant)?;
    wire.boundary()?;
    let (cancel, signal) = watch::channel(false);
    Ok(monitor(
        wire,
        cancel,
        sendmer::resume_expected_file(opened.ticket()?, evidence, events, Some(signal)),
    )
    .await)
}

#[cfg(test)]
mod tests;
