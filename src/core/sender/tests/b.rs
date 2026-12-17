use super::super::lifecycle::send;
use super::super::setup::{ShareRequest, setup_data_sharing, shutdown_started_sender_setup};
use super::super::validation::prepare_endpoint;
#[cfg(unix)]
use super::super::validation::validate_share_path;
use super::support::RecordingEmitter;
use crate::core::events::{Role, TransferErrorCode, TransferEventData, TransferPhase};
use crate::core::options::{AddrInfoOptions, RelayModeOption, SendOptions};
use crate::core::progress::TransferEventEmitter;
use crate::core::types::EntryType;
use std::num::NonZeroU64;
use std::sync::Arc;

#[tokio::test]
async fn send_rejects_empty_directory_during_preparation() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let empty = temp_dir.path().join("empty-share");
    std::fs::create_dir_all(&empty).expect("create empty directory");
    let emitter = Arc::new(RecordingEmitter::default());

    let result = send(
        empty,
        SendOptions {
            relay_mode: RelayModeOption::Disabled,
            ..SendOptions::default()
        },
        Some(emitter.clone()),
    )
    .await;
    let error = match result {
        Ok(_) => panic!("empty directory should fail before sender setup"),
        Err(error) => error,
    };

    assert!(error.to_string().contains("empty directory"));
    let events = emitter.events();
    assert_eq!(events.len(), 2);
    assert!(matches!(events[0].event, TransferEventData::Started));
    assert!(matches!(
        &events[1].event,
        TransferEventData::Failed { error }
            if error.code == TransferErrorCode::InvalidInput
                && error.phase == TransferPhase::Preparing
                && !error.retryable
    ));
}

#[tokio::test]
async fn send_rejects_file_limit_before_network_setup() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let share = temp_dir.path().join("share");
    std::fs::create_dir_all(&share).expect("create share directory");
    std::fs::write(share.join("one.txt"), b"one").expect("write first file");
    std::fs::write(share.join("two.txt"), b"two").expect("write second file");
    let emitter = Arc::new(RecordingEmitter::default());

    let result = send(
        share,
        SendOptions {
            relay_mode: RelayModeOption::Disabled,
            max_files: NonZeroU64::new(1),
            ..SendOptions::default()
        },
        Some(emitter.clone()),
    )
    .await;
    let error = match result {
        Ok(_) => panic!("file limit should fail before sender setup"),
        Err(error) => error,
    };

    assert!(error.to_string().contains("more than 1 files"));
    let events = emitter.events();
    assert_eq!(events.len(), 2);
    assert!(matches!(events[0].event, TransferEventData::Started));
    assert!(matches!(
        &events[1].event,
        TransferEventData::Failed { error }
            if error.code == TransferErrorCode::InvalidInput
                && error.phase == TransferPhase::Preparing
                && !error.retryable
    ));
}

#[tokio::test]
async fn send_rejects_total_size_limit_before_network_setup() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let share = temp_dir.path().join("share");
    std::fs::create_dir_all(&share).expect("create share directory");
    std::fs::write(share.join("payload.bin"), b"payload").expect("write payload");
    let emitter = Arc::new(RecordingEmitter::default());

    let result = send(
        share,
        SendOptions {
            relay_mode: RelayModeOption::Disabled,
            max_total_size_bytes: NonZeroU64::new(6),
            ..SendOptions::default()
        },
        Some(emitter.clone()),
    )
    .await;
    let error = match result {
        Ok(_) => panic!("total size limit should fail before sender setup"),
        Err(error) => error,
    };

    assert!(error.to_string().contains("more than 6 bytes"));
    let events = emitter.events();
    assert_eq!(events.len(), 2);
    assert!(matches!(events[0].event, TransferEventData::Started));
    assert!(matches!(
        &events[1].event,
        TransferEventData::Failed { error }
            if error.code == TransferErrorCode::InvalidInput
                && error.phase == TransferPhase::Preparing
                && !error.retryable
    ));
}

#[cfg(unix)]
#[test]
fn validate_share_path_rejects_symbolic_link_source() {
    use std::os::unix::fs::symlink;

    let temp_dir = tempfile::tempdir().expect("temp dir");
    let source = temp_dir.path().join("source.txt");
    let link = temp_dir.path().join("source-link.txt");
    std::fs::write(&source, b"content").expect("write source file");
    symlink(&source, &link).expect("create source link");

    let error = validate_share_path(&link, false).expect_err("symbolic link should be rejected");

    assert!(error.to_string().contains("symbolic link"));
}

#[tokio::test]
async fn sender_setup_failure_removes_blob_store() {
    let source_dir = tempfile::tempdir().expect("source directory");
    let missing_source = source_dir.path().join("missing-source.bin");
    let storage_root = tempfile::tempdir().expect("storage root");
    let blobs_data_dir = storage_root.path().join("sender-store");
    let options = SendOptions {
        relay_mode: RelayModeOption::Disabled,
        ticket_type: AddrInfoOptions::RelayAndAddresses,
        ..SendOptions::default()
    };
    let endpoint = prepare_endpoint(&options)
        .await
        .expect("create sender endpoint");
    let share_request = ShareRequest {
        path: missing_source,
        entry_type: EntryType::File,
        event_emitter: started_sender_emitter(),
        max_upload_rate_bytes_per_sec: None,
        max_receivers: None,
        max_files: None,
        max_total_size_bytes: None,
        max_import_memory_bytes: None,
        manifest_mode: false,
        provider_request_observer: None,
    };

    let error = match setup_data_sharing(endpoint, blobs_data_dir.clone(), share_request).await {
        Ok(_) => panic!("missing source should fail sender setup"),
        Err(error) => error,
    };

    assert!(!error.to_string().is_empty());
    assert!(
        !blobs_data_dir.exists(),
        "sender setup failure should remove its blob store"
    );
}

#[tokio::test]
async fn cancelling_after_router_starts_removes_blob_store() {
    let source_dir = tempfile::tempdir().expect("source directory");
    let source_file = source_dir.path().join("source.bin");
    tokio::fs::write(&source_file, b"cancel after setup")
        .await
        .expect("write source file");
    let storage_root = tempfile::tempdir().expect("storage root");
    let blobs_data_dir = storage_root.path().join("sender-store");
    let options = SendOptions {
        relay_mode: RelayModeOption::Disabled,
        ticket_type: AddrInfoOptions::RelayAndAddresses,
        ..SendOptions::default()
    };
    let endpoint = prepare_endpoint(&options)
        .await
        .expect("create sender endpoint");
    let setup = setup_data_sharing(
        endpoint,
        blobs_data_dir.clone(),
        ShareRequest {
            path: source_file,
            entry_type: EntryType::File,
            event_emitter: started_sender_emitter(),
            max_upload_rate_bytes_per_sec: None,
            max_receivers: None,
            max_files: None,
            max_total_size_bytes: None,
            max_import_memory_bytes: None,
            manifest_mode: false,
            provider_request_observer: None,
        },
    )
    .await
    .expect("start sender router");

    let error = shutdown_started_sender_setup(
        setup,
        EntryType::File,
        AddrInfoOptions::RelayAndAddresses,
        started_sender_emitter(),
        anyhow::anyhow!("Operation cancelled"),
    )
    .await;

    assert!(error.to_string().contains("Operation cancelled"));
    assert!(
        !blobs_data_dir.exists(),
        "cancelling a started sender should remove its blob store"
    );
}

#[tokio::test]
async fn sender_setup_reports_source_size_after_stream_import() {
    let source_dir = tempfile::tempdir().expect("source directory");
    let source_file = source_dir.path().join("source.bin");
    let payload = b"stream import size";
    tokio::fs::write(&source_file, payload)
        .await
        .expect("write source file");
    let storage_root = tempfile::tempdir().expect("storage root");
    let blobs_data_dir = storage_root.path().join("sender-store");
    let options = SendOptions {
        relay_mode: RelayModeOption::Disabled,
        ticket_type: AddrInfoOptions::RelayAndAddresses,
        ..SendOptions::default()
    };
    let endpoint = prepare_endpoint(&options)
        .await
        .expect("create sender endpoint");
    let setup = setup_data_sharing(
        endpoint,
        blobs_data_dir,
        ShareRequest {
            path: source_file,
            entry_type: EntryType::File,
            event_emitter: started_sender_emitter(),
            max_upload_rate_bytes_per_sec: None,
            max_receivers: None,
            max_files: None,
            max_total_size_bytes: None,
            max_import_memory_bytes: None,
            manifest_mode: false,
            provider_request_observer: None,
        },
    )
    .await
    .expect("start sender setup");

    assert_eq!(setup.imported.size, payload.len() as u64);
    let error = shutdown_started_sender_setup(
        setup,
        EntryType::File,
        AddrInfoOptions::RelayAndAddresses,
        started_sender_emitter(),
        anyhow::anyhow!("size regression test cleanup"),
    )
    .await;
    assert!(error.to_string().contains("size regression test cleanup"));
}

fn started_sender_emitter() -> TransferEventEmitter {
    let emitter = TransferEventEmitter::new(None, Role::Sender);
    emitter.emit_started(TransferPhase::Preparing);
    emitter
}

#[cfg(feature = "manifest")]
#[tokio::test]
async fn manifest_root_kind_change_rejected_before_router_start() {
    let root = tempfile::tempdir().expect("source root");
    let source = root.path().join("changed-root");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("one.bin"), b"one").unwrap();
    let store = root.path().join("store");
    let options = SendOptions {
        relay_mode: RelayModeOption::Disabled,
        manifest_mode: true,
        ..Default::default()
    };
    let endpoint = prepare_endpoint(&options).await.unwrap();
    let request = ShareRequest {
        path: source,
        entry_type: EntryType::File,
        event_emitter: TransferEventEmitter::new(None, Role::Sender),
        max_upload_rate_bytes_per_sec: None,
        max_receivers: None,
        max_files: NonZeroU64::new(1),
        max_total_size_bytes: NonZeroU64::new(10),
        max_import_memory_bytes: NonZeroU64::new(10),
        manifest_mode: true,
        provider_request_observer: None,
    };
    let result = setup_data_sharing(endpoint, store.clone(), request).await;
    assert!(
        result.is_err(),
        "actual directory must not be labelled file"
    );
    assert!(!store.exists(), "failed preparation must remove its store");
}

#[cfg(feature = "manifest")]
#[tokio::test]
async fn send_handle_counts_actual_tm1_payload_files_not_manifest_entries() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("directory");
    std::fs::create_dir_all(source.join("empty")).unwrap();
    std::fs::write(source.join("one.bin"), b"one").unwrap();
    std::fs::write(source.join("two.bin"), b"two").unwrap();
    let handle = crate::send_handle(
        source,
        SendOptions {
            relay_mode: RelayModeOption::Disabled,
            manifest_mode: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(handle.entry_type(), EntryType::Directory);
    assert_eq!(handle.file_count(), 2);
    assert_eq!(handle.size(), 6);
    let summary = handle
        .manifest_summary()
        .expect("TM1 directory summary source");
    assert_eq!(summary.root_kind, EntryType::Directory);
    assert_eq!(summary.entry_count, 3);
    assert_eq!(summary.file_count, 2);
    assert_eq!(summary.total_size_bytes, 6);
    assert!(summary.manifest_bytes > 0);
    assert_ne!(summary.manifest_digest, [0; 32]);
    handle.cancel().await.unwrap();
}

#[tokio::test]
async fn actual_quic_connection_owns_provider_slot_until_remote_close() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("payload.bin");
    std::fs::write(&source, b"provider admission fixture").unwrap();
    let handle = send(
        source,
        SendOptions {
            relay_mode: RelayModeOption::Disabled,
            ticket_type: AddrInfoOptions::Addresses,
            magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
            max_receivers: NonZeroU64::new(1),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap()
    .into_handle();
    assert!(handle.receiver_slot_available().unwrap());
    let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .bind_addr("127.0.0.1:0".parse::<std::net::SocketAddr>().unwrap())
        .unwrap()
        .bind()
        .await
        .unwrap();
    let conn = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        endpoint.connect(handle.ticket().addr().clone(), iroh_blobs::protocol::ALPN),
    )
    .await
    .unwrap()
    .unwrap();
    wait_for_provider_capacity(&handle, false).await;
    // Reading the status cannot consume or release the original connection.
    assert!(!handle.receiver_slot_available().unwrap());
    conn.close(0_u32.into(), b"fixture settled");
    drop(conn);
    endpoint.close().await;
    wait_for_provider_capacity(&handle, true).await;
    handle.cancel().await.unwrap();
}

async fn wait_for_provider_capacity(handle: &crate::core::results::SendHandle, expected: bool) {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while handle.receiver_slot_available().unwrap() != expected {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("actual remote provider admission did not settle");
}
