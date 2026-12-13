//! Verify real mid-save failure, staging cleanup and complete-cache reopening.

use super::*;
use crate::core::filesystem::export_test_barrier::with_completed_manifest_file;
use std::sync::atomic::{AtomicBool, Ordering};

const FIRST: &[u8] = b"first verified payload";
const SECOND: &[u8] = b"second verified payload";

fn two_file_manifest() -> TransferManifest {
    let mut manifest = directory_manifest(FIRST.len() as u64);
    manifest.entries[0].path =
        ManifestPath::from_path(Path::new("directory/first.bin"), true).unwrap();
    manifest.entries.push(ManifestEntry {
        id: "00000001".into(),
        kind: ManifestEntryKind::Directory,
        path: ManifestPath::from_path(Path::new("directory/nested"), true).unwrap(),
        payload: None,
        metadata: Default::default(),
    });
    manifest.entries.push(ManifestEntry {
        id: "00000002".into(),
        kind: ManifestEntryKind::File,
        path: ManifestPath::from_path(Path::new("directory/nested/second.bin"), true).unwrap(),
        payload: Some(ManifestPayload {
            collection_name: ".sendmer/entry/00000002".into(),
            size: SECOND.len() as u64,
        }),
        metadata: Default::default(),
    });
    manifest.validate().unwrap();
    manifest
}

fn assert_failed_output(output: &Path) {
    assert!(!output.join("directory").exists());
    assert_eq!(
        std::fs::read(output.join("keep.txt")).unwrap(),
        b"unrelated"
    );
    let names: Vec<_> = std::fs::read_dir(output)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, [std::ffi::OsString::from("keep.txt")]);
}

fn assert_failure_events(events: &RecordingEmitter) {
    let events = events.events();
    let terminals: Vec<_> = events
        .iter()
        .filter(|event| event.event.is_terminal())
        .collect();
    assert_eq!(terminals.len(), 1);
    assert!(
        events
            .iter()
            .all(|event| event.session_id == events[0].session_id)
    );
    assert!(matches!(
        &terminals[0].event,
        TransferEventData::Failed { error }
            if error.code == TransferErrorCode::Filesystem
                && error.phase == TransferPhase::Exporting
                && !error.retryable
    ));
}

#[tokio::test]
async fn checked_directory_mid_save_failure_cleans_staging_and_reuses_cache() {
    let root = tempfile::tempdir().unwrap();
    let output = root.path().join("output");
    let cache = root.path().join("cache");
    std::fs::create_dir(&output).unwrap();
    std::fs::write(output.join("keep.txt"), b"unrelated").unwrap();

    let manifest = two_file_manifest();
    let (provider, ticket, expected, _) = share_directory_payloads_with_events(
        manifest.to_json_bytes().unwrap(),
        &[
            (".sendmer/entry/00000000", FIRST),
            (".sendmer/entry/00000002", SECOND),
        ],
        3,
        (FIRST.len() + SECOND.len()) as u64,
        None,
    )
    .await;
    let ticket = ticket.to_string();
    let options = || ReceiveOptions {
        receive_cache: Some(ReceiveCacheOptions::new(cache.clone())),
        ..receive_options(&output)
    };

    let hook_ran = Arc::new(AtomicBool::new(false));
    let ran = hook_ran.clone();
    let hook_output = output.clone();
    let events = Arc::new(RecordingEmitter::default());
    let failure = with_completed_manifest_file(
        move |first_file| {
            assert_eq!(first_file.file_name().unwrap(), "first.bin");
            assert_eq!(std::fs::read(first_file).unwrap(), FIRST);
            assert!(!hook_output.join("directory").exists());
            let staged_root = first_file.parent().unwrap();
            assert_eq!(staged_root.file_name().unwrap(), "directory");
            assert_eq!(staged_root.parent().unwrap().parent().unwrap(), hook_output);
            let blocked_directory = staged_root.join("nested");
            assert!(!blocked_directory.exists());
            // Real filesystem conflict, not a synthetic returned error. The
            // next manifest entry must create this path as a directory.
            std::fs::write(&blocked_directory, b"test-only blocker").unwrap();
            ran.store(true, Ordering::Release);
        },
        receive_expected_directory(&ticket, options(), expected, Some(events.clone()), None),
    )
    .await
    .expect_err("save must fail after the first file has been exported");

    assert!(hook_ran.load(Ordering::Acquire));
    assert!(
        failure
            .chain()
            .any(|cause| cause.downcast_ref::<std::io::Error>().is_some())
    );
    assert_failure_events(&events);
    assert_failed_output(&output);
    assert_eq!(std::fs::read_dir(cache.join("v1")).unwrap().count(), 1);

    // No remote data source is available for the retry. Success proves the
    // complete verified data survived failure and the cache lease reopened.
    provider.shutdown().await.unwrap();
    let retry_events = Arc::new(RecordingEmitter::default());
    let result = receive_expected_directory(
        &ticket,
        options(),
        expected,
        Some(retry_events.clone()),
        None,
    )
    .await
    .expect("complete retained cache must save without the original provider");
    assert_eq!(result.file_path, output.join("directory"));
    assert_eq!(
        std::fs::read(result.file_path.join("first.bin")).unwrap(),
        FIRST
    );
    assert_eq!(
        std::fs::read(result.file_path.join("nested/second.bin")).unwrap(),
        SECOND
    );
    assert_eq!(
        std::fs::read(output.join("keep.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(std::fs::read_dir(&output).unwrap().count(), 2);
    assert_eq!(std::fs::read_dir(&result.file_path).unwrap().count(), 2);
    assert_eq!(
        std::fs::read_dir(result.file_path.join("nested"))
            .unwrap()
            .count(),
        1
    );
    assert_eq!(std::fs::read_dir(cache.join("v1")).unwrap().count(), 0);
    let events = retry_events.events();
    let terminals: Vec<_> = events
        .iter()
        .filter(|event| event.event.is_terminal())
        .collect();
    assert_eq!(terminals.len(), 1);
    assert!(matches!(terminals[0].event, TransferEventData::Completed));
}
