//! Assertions over actual Core terminal events, output and cache.
use super::*;

pub(super) fn assert_not_resumed(root: &Path, events: &SenderEvents) {
    let events = events.0.lock().unwrap();
    let terminals: Vec<_> = events
        .iter()
        .filter(|event| event.event.is_terminal())
        .collect();
    assert_eq!(terminals.len(), 1);
    assert!(
        matches!(&terminals[0].event, TransferEventData::Failed { error }
        if error.code == TransferErrorCode::Timeout && error.phase == TransferPhase::Transferring && error.retryable)
    );
    assert!(
        events
            .iter()
            .all(|event| event.session_id == terminals[0].session_id)
    );
    drop(events);
    assert_uncommitted(root);
}

pub(super) fn assert_uncommitted(root: &Path) {
    assert!(!root.join("output/directory").exists());
    assert_eq!(std::fs::read_dir(root.join("output")).unwrap().count(), 1);
    assert_eq!(
        std::fs::read(root.join("output/keep.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(std::fs::read_dir(root.join("cache/v1")).unwrap().count(), 1);
}

pub(super) fn assert_completed(
    root: &Path,
    events: &SenderEvents,
    result: &sendmer::ReceiveResult,
) {
    assert_eq!(result.file_path, root.join("output/directory"));
    assert_eq!(
        std::fs::read(root.join("output/directory/first.bin")).unwrap(),
        b"two"
    );
    assert_eq!(
        std::fs::read(root.join("output/directory/nested/second.bin")).unwrap(),
        vec![0x63; PAYLOAD]
    );
    assert_eq!(
        std::fs::read(root.join("output/keep.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(std::fs::read_dir(root.join("cache/v1")).unwrap().count(), 0);
    let events = events.0.lock().unwrap();
    let terminals: Vec<_> = events
        .iter()
        .filter(|event| event.event.is_terminal())
        .collect();
    assert_eq!(terminals.len(), 2);
    assert_ne!(terminals[0].session_id, terminals[1].session_id);
    assert!(matches!(terminals[1].event, TransferEventData::Completed));
    drop(events);
}

pub(super) fn assert_interrupted(events: &SenderEvents, baseline: u64, mode: Mode) {
    let events = events.0.lock().unwrap();
    let terminals: Vec<_> = events
        .iter()
        .filter(|event| event.event.is_terminal())
        .collect();
    assert_eq!(terminals.len(), 2);
    assert_ne!(terminals[0].session_id, terminals[1].session_id);
    assert!(
        matches!(&terminals[0].event, TransferEventData::Failed { error }
        if error.code == TransferErrorCode::Timeout
            && error.phase == TransferPhase::Transferring && error.retryable)
    );
    if mode == Mode::SecondTimeout {
        assert!(
            matches!(&terminals[1].event, TransferEventData::Failed { error }
            if error.code == TransferErrorCode::Timeout
                && error.phase == TransferPhase::Transferring && error.retryable)
        );
    } else {
        assert_eq!(mode.marker(), Mode::RevokeDuringRecovery.marker());
        assert!(matches!(terminals[1].event, TransferEventData::Cancelled));
    }
    assert!(
        events
            .iter()
            .all(|event| event.session_id == terminals[0].session_id
                || event.session_id == terminals[1].session_id)
    );
    assert!(
        events
            .iter()
            .any(|event| event.session_id == terminals[1].session_id
                && event.phase == TransferPhase::Transferring
                && matches!(event.event, TransferEventData::Progress { processed, total, .. }
            if processed >= baseline + 128 * 1024 && processed < total))
    );
    drop(events);
}
