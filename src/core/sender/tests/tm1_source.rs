//! Actual Unix source entries rejected during bounded TM1 preflight.
use super::super::lifecycle::send_handle_with_events;
use super::super::validation::validate_share_limits;
use super::support::RecordingEmitter;
use crate::core::events::{TransferErrorCode, TransferEventData, TransferPhase};
use crate::core::options::{RelayModeOption, SendOptions};
use std::os::unix::{fs::symlink, net::UnixListener};
use std::path::Path;
use std::sync::Arc;

fn options() -> SendOptions {
    SendOptions {
        manifest_mode: true,
        relay_mode: RelayModeOption::Disabled,
        // No optional file or payload quota: the source check is unconditional for TM1.
        ..SendOptions::default()
    }
}

async fn assert_preflight_rejected(source: &Path, expected: &str) {
    let error = validate_share_limits(source, &options()).unwrap_err();
    assert!(error.to_string().contains(expected));

    let events = Arc::new(RecordingEmitter::default());
    let failure = match send_handle_with_events(
        source.to_path_buf(),
        options(),
        Some(events.clone()),
    )
    .await
    {
        Err(error) => error,
        Ok(_) => panic!("invalid TM1 source must not produce a handle"),
    };
    assert!(
        failure
            .chain()
            .any(|cause| cause.to_string().contains(expected))
    );
    let events = events.events();
    assert_eq!(events.len(), 2);
    assert!(matches!(events[0].event, TransferEventData::Started));
    assert_eq!(events[0].session_id, events[1].session_id);
    assert!(
        events
            .iter()
            .all(|event| event.phase == TransferPhase::Preparing)
    );
    assert!(matches!(
        &events[1].event,
        TransferEventData::Failed { error }
            if error.code == TransferErrorCode::InvalidInput
                && error.phase == TransferPhase::Preparing
                && !error.retryable
                && error.message == "invalid TM1 source entries or configured resource limit exceeded"
    ));
}

#[tokio::test]
async fn tm1_preflight_rejects_static_nested_and_dangling_symlinks() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    let nested = source.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::create_dir(nested.join("empty")).unwrap();
    std::fs::write(nested.join("valid"), b"valid").unwrap();
    let outside = temp.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let sentinel = outside.join("sentinel");
    std::fs::write(&sentinel, b"unchanged").unwrap();
    validate_share_limits(&source, &options()).unwrap();

    for target in [&sentinel, &outside, &outside.join("missing")] {
        let link = nested.join("link");
        symlink(target, &link).unwrap();
        assert_preflight_rejected(&source, "symbolic link").await;
        assert_eq!(std::fs::read_link(&link).unwrap(), *target);
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"unchanged");
        std::fs::remove_file(link).unwrap();
    }
    validate_share_limits(&source, &options()).unwrap();
}

#[tokio::test]
async fn tm1_preflight_rejects_unix_socket_without_optional_quotas() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("valid"), b"valid").unwrap();
    let socket = source.join("socket");
    let listener = UnixListener::bind(&socket).unwrap();
    assert_preflight_rejected(&source, "unsupported source entry").await;
    drop(listener);
    std::fs::remove_file(socket).unwrap();
    validate_share_limits(&source, &options()).unwrap();
}
