//! Real authenticated directory preparation rejects source symlinks.
use super::*;
use sendmer::{TransferErrorCode, TransferPhase};
use std::os::unix::fs::symlink;

fn assert_rejected(path: PathBuf, expected: ControlError, entered_core: bool) {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
    let events = Arc::new(Events::default());

    thread::scope(|scope| {
        let peer = scope.spawn(|| {
            let result = connect(&receiver, &published).confirm_directory(
                8,
                4,
                1024,
                8 * 1024 * 1024,
                |_| panic!("invalid source must not reach receiver confirmation"),
            );
            assert!(result.is_err(), "invalid source obtained an authorization");
        });
        let auth = accept(&published).authenticate().unwrap();
        match auth.prepare_directory(path, directory_options(), Some(events.clone())) {
            Err(error) => assert_eq!(error, expected),
            Ok(_) => panic!("invalid source obtained a prepared directory"),
        }
        assert_eq!(sender.budget.shares(), 0);
        peer.join().unwrap();
    });
    assert_eq!(sender.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.usage(), (0, 0));

    let recorded = events.0.lock().unwrap();
    if entered_core {
        assert!(matches!(
            recorded.first().unwrap().event,
            TransferEventData::Started
        ));
        assert_eq!(recorded.iter().filter(|e| e.event.is_terminal()).count(), 1);
        assert!(
            recorded
                .iter()
                .all(|e| e.phase == TransferPhase::Preparing
                    && e.session_id == recorded[0].session_id)
        );
        assert!(matches!(
            &recorded.last().unwrap().event,
            TransferEventData::Failed { error }
                if error.code == TransferErrorCode::InvalidInput
                    && error.phase == TransferPhase::Preparing && !error.retryable
        ));
    } else {
        assert!(recorded.is_empty(), "root link must fail before Core");
    }
    drop(recorded);
}

#[test]
fn directory_invitation_rejects_root_symlink_without_core() {
    let root = tempfile::tempdir().unwrap();
    let outside = root.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let sentinel = outside.join("private.bin");
    std::fs::write(&sentinel, CONTENT).unwrap();
    let link = root.path().join("link");
    symlink(&outside, &link).unwrap();

    assert_rejected(link.clone(), ControlError::InvalidSource, false);
    assert!(
        std::fs::symlink_metadata(link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read(sentinel).unwrap(), CONTENT);
}

#[test]
fn directory_invitation_rejects_nested_file_and_directory_symlinks() {
    let root = tempfile::tempdir().unwrap();
    let outside = root.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let sentinel = outside.join("private.bin");
    std::fs::write(&sentinel, CONTENT).unwrap();
    let source = root.path().join("source");
    std::fs::create_dir(&source).unwrap();
    let valid = source.join("valid.bin");
    std::fs::write(&valid, b"valid").unwrap();

    for target in [&sentinel, &outside] {
        let link = source.join("link");
        symlink(target, &link).unwrap();
        // The bounded TM1 scan rejects a nested link before Core resource setup.
        assert_rejected(source.clone(), ControlError::Core, true);
        assert_eq!(std::fs::read(&valid).unwrap(), b"valid");
        assert_eq!(std::fs::read(&sentinel).unwrap(), CONTENT);
        assert_eq!(std::fs::read_link(&link).unwrap(), *target);
        std::fs::remove_file(link).unwrap();
    }
}
