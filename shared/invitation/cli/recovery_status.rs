//! Redacted local diagnostics for opted-in recovery attempts.
//!
//! Core remains authoritative. These messages cannot authorize a retry,
//! contain a Ticket or include a remote-controlled file name or error text.

use super::terminal;
use sendmer::{
    EventEmitter, TransferErrorCode, TransferEventData, TransferEventEnvelope, TransferPhase,
};

pub(super) struct RecoveryStatus;

fn message(event: &TransferEventData) -> Option<&'static str> {
    match event {
        TransferEventData::Started => Some("Receive attempt started."),
        TransferEventData::Completed => Some("Receive attempt completed."),
        TransferEventData::Cancelled => Some("Receive attempt cancelled."),
        TransferEventData::Failed { error }
            if error.code == TransferErrorCode::Timeout
                && error.phase == TransferPhase::Transferring
                && error.retryable =>
        {
            Some("Receive attempt failed: transfer idle timeout.")
        }
        TransferEventData::Failed { .. } => Some("Receive attempt failed."),
        _ => None,
    }
}

impl EventEmitter for RecoveryStatus {
    fn emit(&self, event: &TransferEventEnvelope) {
        if let Some(text) = message(&event.event) {
            // Output failure must not change actual Core settlement.
            let _ = terminal::message(text);
        }
        if let TransferEventData::Failed { error } = &event.event {
            // Only stable enum categories, never the error's message or
            // underlying chain. The first actual terminal stays authoritative.
            let _ = terminal::message(&format!(
                "Receive failure category: {:?}/{:?}/retryable={}.",
                error.code, error.phase, error.retryable
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_is_fixed_and_does_not_render_names_or_raw_errors() {
        assert_eq!(
            message(&TransferEventData::Started),
            Some("Receive attempt started.")
        );
        assert_eq!(
            message(&TransferEventData::FileNames {
                file_names: vec!["synthetic-sensitive-name".into()],
            }),
            None
        );
        assert_eq!(
            message(&TransferEventData::Cancelled),
            Some("Receive attempt cancelled.")
        );
        for (phase, retryable, expected) in [
            (
                TransferPhase::Transferring,
                true,
                "Receive attempt failed: transfer idle timeout.",
            ),
            (TransferPhase::Metadata, true, "Receive attempt failed."),
            (
                TransferPhase::Transferring,
                false,
                "Receive attempt failed.",
            ),
        ] {
            let event = TransferEventData::Failed {
                error: sendmer::TransferError::new(
                    TransferErrorCode::Timeout,
                    phase,
                    retryable,
                    "synthetic-sensitive-error",
                ),
            };
            assert_eq!(message(&event), Some(expected));
        }
    }
}
