//! Trusted local fixture evidence for two separate Core endpoint identities.
//! The progress marker and terminal record are not network messages or Tickets.
use super::{Fault, PARTIAL_PROGRESS, io_error};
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
            if self.cancel_on_progress {
                self.cancel.send_replace(true);
            }
            std::fs::write(self.root.join("receiver-progress"), b"partial\n")
                .expect("write trusted progress marker");
        }
    }

    // Called only after the receive future returns. Do not infer terminal
    // state from a closed socket or from the requested cancellation.
    pub(super) fn write_receiver_evidence(&self) -> Result<(), Fault> {
        let state = self.state.lock().unwrap();
        if !state.partial || state.transfer.is_none() || state.receiver.count != 1 {
            return Err(Fault::Core);
        }
        let record = match &state.receiver.last {
            Some(TransferEventData::Cancelled) if self.cancel_on_progress => "cancelled\n",
            Some(TransferEventData::Failed { error })
                if !self.cancel_on_progress && error.retryable =>
            {
                match error.code {
                    TransferErrorCode::ConnectionFailed => "connection_failed\n",
                    TransferErrorCode::TransferInterrupted => "transfer_interrupted\n",
                    TransferErrorCode::Timeout => "timeout\n",
                    _ => return Err(Fault::Core),
                }
            }
            _ => return Err(Fault::Core),
        };
        std::fs::write(self.root.join("receiver-terminal"), record).map_err(io_error)
    }

    pub(super) fn verify_interrupted(&self, local_cancel: bool) -> HashAndFormat {
        assert_eq!(self.cancel_on_progress, local_cancel);
        let state = self.state.lock().unwrap();
        assert_eq!(state.sender.count, 1);
        assert_eq!(state.sender.last, Some(TransferEventData::Cancelled));
        let transfer = state
            .transfer
            .expect("live sender recorded its actual collection");
        drop(state);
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
