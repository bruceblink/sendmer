//! Trusted local fixture evidence for two separate Core endpoint identities.
//! The progress marker and terminal record are not network messages or Tickets.
use super::{Fault, PARTIAL_PROGRESS};
use iroh_blobs::{HashAndFormat, ticket::BlobTicket};
use sendmer::{Role, TransferErrorCode, TransferEventData, TransferEventEnvelope};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::watch;

#[derive(Default)]
struct Terminal {
    count: usize,
    last: Option<TransferEventData>,
}

#[derive(Default)]
struct ProbeState {
    partial: bool,
    transfer: Option<HashAndFormat>,
    sender: Terminal,
    receiver: Terminal,
}

pub(super) struct CoreProbe {
    root: PathBuf,
    cancel_on_progress: bool,
    cancel: watch::Sender<bool>,
    state: Mutex<ProbeState>,
}

impl CoreProbe {
    pub(super) fn new(root: PathBuf, cancel_on_progress: bool) -> Self {
        let (cancel, _) = watch::channel(false);
        Self {
            root,
            cancel_on_progress,
            cancel,
            state: Mutex::new(ProbeState::default()),
        }
    }

    pub(super) fn cancel_on_progress(&self) -> bool {
        self.cancel_on_progress
    }

    pub(super) fn cancel_sender(&self) -> watch::Sender<bool> {
        self.cancel.clone()
    }

    pub(super) fn wait_partial(&self, deadline: Instant) {
        loop {
            if self.root.join("receiver-progress").is_file() {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "no actual partial receive progress"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub(super) fn record_transfer(&self, ticket: &BlobTicket) {
        let previous = self
            .state
            .lock()
            .unwrap()
            .transfer
            .replace(ticket.hash_and_format());
        assert!(
            previous.is_none(),
            "one Core operation per cancellation fixture process"
        );
    }

    pub(super) fn observe(&self, event: &TransferEventEnvelope) {
        let mut state = self.state.lock().unwrap();
        let first_partial = !state.partial
            && event.role == Role::Receiver
            && matches!(&event.event, TransferEventData::Progress { processed, total, .. }
                if *processed >= PARTIAL_PROGRESS && processed < total);
        if first_partial {
            state.partial = true;
        }
        if event.event.is_terminal() {
            let terminal = match event.role {
                Role::Sender => &mut state.sender,
                Role::Receiver => &mut state.receiver,
            };
            terminal.count += 1;
            terminal.last = Some(event.event.clone());
        }
        drop(state);
        if first_partial {
            if let TransferEventData::Progress {
                processed, total, ..
            } = &event.event
            {
                eprintln!("pake_live_core_evidence partial processed={processed} total={total}");
            }
            if self.cancel_on_progress {
                self.cancel.send_replace(true);
            }
            std::fs::write(self.root.join("receiver-progress"), b"partial\n")
                .expect("write trusted progress marker");
        }
    }

    // Keep evidence errors separate from actual Core results. A missing,
    // unexpected or duplicated terminal must fail the test with diagnostics.
    pub(super) fn write_receiver_evidence(&self, result: Result<(), Fault>) -> Result<(), Fault> {
        let state = self.state.lock().unwrap();
        let terminal = &state.receiver;
        let observed = match &terminal.last {
            Some(TransferEventData::Completed) => "completed",
            Some(TransferEventData::Cancelled) => "cancelled",
            Some(TransferEventData::Failed { error }) => {
                eprintln!(
                    "pake_live_core_evidence failure code={:?} phase={:?} retryable={}",
                    error.code, error.phase, error.retryable
                );
                "failed"
            }
            _ => "missing",
        };
        eprintln!(
            "pake_live_core_evidence mode={} result={result:?} terminal={observed} count={} partial={} bound={}",
            if self.cancel_on_progress {
                "receiver_cancel"
            } else {
                "owner_close"
            },
            terminal.count,
            state.partial,
            state.transfer.is_some()
        );
        if !state.partial || state.transfer.is_none() || terminal.count != 1 {
            return Err(Fault::Evidence);
        }
        let record = receiver_record(self.cancel_on_progress, result, terminal.last.as_ref())
            .ok_or(Fault::Evidence)?;
        drop(state);
        std::fs::write(self.root.join("receiver-terminal"), record).map_err(|error| {
            eprintln!(
                "pake_live_core_evidence write_failed kind={:?}",
                error.kind()
            );
            Fault::Evidence
        })
    }

    pub(super) fn verify_sender_cancelled(&self) -> HashAndFormat {
        let state = self.state.lock().unwrap();
        assert_eq!(state.sender.count, 1);
        assert_eq!(state.sender.last, Some(TransferEventData::Cancelled));
        state
            .transfer
            .expect("live sender recorded its actual collection")
    }

    pub(super) fn verify_interrupted(&self, local_cancel: bool) -> HashAndFormat {
        assert_eq!(self.cancel_on_progress, local_cancel);
        let transfer = self.verify_sender_cancelled();
        assert_eq!(
            std::fs::read(self.root.join("receiver-progress")).unwrap(),
            b"partial\n"
        );
        let record = std::fs::read_to_string(self.root.join("receiver-terminal")).unwrap();
        if local_cancel {
            assert_eq!(record, "cancelled\n");
        } else {
            assert!(
                matches!(
                    record.as_str(),
                    "connection_failed\n" | "transfer_interrupted\n" | "timeout\n"
                ),
                "unexpected receiver terminal: {record}"
            );
        }
        transfer
    }
}

// Require the actual Core return and terminal event to agree. In particular,
// a watchdog-induced Cancelled cannot satisfy the sender-close test.
fn receiver_record(
    local_cancel: bool,
    result: Result<(), Fault>,
    terminal: Option<&TransferEventData>,
) -> Option<&'static str> {
    match (local_cancel, result, terminal) {
        (true, Err(Fault::Cancelled), Some(TransferEventData::Cancelled)) => Some("cancelled\n"),
        (false, Err(Fault::Core), Some(TransferEventData::Failed { error })) if error.retryable => {
            match error.code {
                TransferErrorCode::ConnectionFailed => Some("connection_failed\n"),
                TransferErrorCode::TransferInterrupted => Some("transfer_interrupted\n"),
                TransferErrorCode::Timeout => Some("timeout\n"),
                _ => None,
            }
        }
        _ => None,
    }
}

#[test]
fn receiver_evidence_rejects_completion_watchdog_and_mismatched_terminal() {
    use sendmer::{TransferError, TransferPhase};
    let interrupted = TransferEventData::Failed {
        error: TransferError::new(
            TransferErrorCode::TransferInterrupted,
            TransferPhase::Transferring,
            true,
            "fixture transport interrupted",
        ),
    };
    assert_eq!(
        receiver_record(false, Err(Fault::Core), Some(&interrupted)),
        Some("transfer_interrupted\n")
    );
    assert_eq!(
        receiver_record(
            true,
            Err(Fault::Cancelled),
            Some(&TransferEventData::Cancelled)
        ),
        Some("cancelled\n")
    );
    for (local, result, terminal) in [
        (false, Ok(()), Some(&TransferEventData::Completed)),
        (
            false,
            Err(Fault::Timeout),
            Some(&TransferEventData::Cancelled),
        ),
        (
            false,
            Err(Fault::Cancelled),
            Some(&TransferEventData::Cancelled),
        ),
        (true, Err(Fault::Core), Some(&interrupted)),
        (false, Err(Fault::Core), None),
    ] {
        assert_eq!(receiver_record(local, result, terminal), None);
    }
}
