use super::*;
use crate::core::{
    events::{EventEmitter, TransferEventData, TransferEventEnvelope},
    manifest::{
        MANIFEST_COLLECTION_NAME, ManifestEntry, ManifestEntryKind, ManifestPath, ManifestPayload,
        ManifestRoot, TransferManifest,
    },
    options::{ReceiveCacheOptions, ReceiveRetryPolicy, RelayModeOption},
};
use iroh::{Endpoint, EndpointAddr, RelayMode, endpoint::presets, protocol::Router};
use iroh_blobs::{
    BlobsProtocol,
    format::collection::Collection,
    protocol::{ALPN, ChunkRangesSeq},
    provider::events::{EventMask, EventSender, ProviderMessage, RequestMode, ThrottleMode},
    ticket::BlobTicket,
};
use std::{
    net::SocketAddr,
    path::Path,
    sync::{Arc, Mutex},
};

const PAYLOAD_BYTES: usize = 4 * 1024 * 1024 + 13;
const STALL_AFTER_BYTES: u64 = 1024 * 1024;
const PAYLOAD_NAME: &str = ".sendmer/entry/00000000";

fn timeout_error(phase: TransferPhase, retryable: bool) -> anyhow::Error {
    receive_failure(
        anyhow::anyhow!("fixture"),
        TransferErrorCode::Timeout,
        phase,
        retryable,
        "fixture",
    )
}

#[test]
fn only_settled_transfer_timeout_can_be_a_recovery_candidate() {
    assert!(eligible_timeout(
        RecoveryTerminalState::Failed,
        &timeout_error(TransferPhase::Transferring, true)
    ));
    for phase in [
        TransferPhase::Preparing,
        TransferPhase::Connecting,
        TransferPhase::Metadata,
        TransferPhase::Exporting,
        TransferPhase::Finalizing,
    ] {
        assert!(!eligible_timeout(
            RecoveryTerminalState::Failed,
            &timeout_error(phase, true)
        ));
    }
    for state in [
        RecoveryTerminalState::Cancelled,
        RecoveryTerminalState::Completed,
        RecoveryTerminalState::Expired,
    ] {
        assert!(!eligible_timeout(
            state,
            &timeout_error(TransferPhase::Transferring, true)
        ));
    }
    assert!(!eligible_timeout(
        RecoveryTerminalState::Failed,
        &timeout_error(TransferPhase::Transferring, false)
    ));
    assert!(!eligible_timeout(
        RecoveryTerminalState::Failed,
        &anyhow::anyhow!("timeout")
    ));
    let generic = receive_failure(
        anyhow::anyhow!("fixture"),
        TransferErrorCode::TransferInterrupted,
        TransferPhase::Transferring,
        true,
        "fixture",
    );
    assert!(!eligible_timeout(RecoveryTerminalState::Failed, &generic));
}

fn options(root: &Path) -> ReceiveOptions {
    ReceiveOptions {
        output_dir: Some(root.join("output")),
        receive_cache: Some(ReceiveCacheOptions::new(root.join("cache"))),
        relay_mode: RelayModeOption::Disabled,
        magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
        retry_policy: ReceiveRetryPolicy {
            download_retry_limit: 1,
            download_idle_timeout_ms: Some(2000),
            metadata_timeout_ms: Some(15000),
            connect_timeout_ms: Some(10000),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[tokio::test]
async fn invalid_input_and_explicit_cancellation_cannot_mint_evidence() {
    let root = tempfile::tempdir().unwrap();
    let expected = ReceiveFileExpectation {
        root_hash: [1; 32],
        size: 1,
    };
    let (result, evidence) = receive_expected_file_recoverable(
        "invalid",
        ReceiveOptions::default(),
        expected,
        None,
        None,
    )
    .await;
    assert!(result.is_err() && evidence.is_none());
    let (result, evidence) =
        receive_expected_file_recoverable("invalid", options(root.path()), expected, None, None)
            .await;
    assert!(result.is_err() && evidence.is_none());
    let (_cancel, signal) = watch::channel(true);
    let (result, evidence) = receive_expected_file_recoverable(
        "invalid",
        options(root.path()),
        expected,
        None,
        Some(signal),
    )
    .await;
    assert!(result.is_err() && evidence.is_none());
    assert!(!root.path().join("cache").exists());
}

fn manifest() -> Vec<u8> {
    let path = ManifestPath::from_path(Path::new("payload.bin"), true).unwrap();
    TransferManifest {
        schema_version: 1,
        root: ManifestRoot {
            kind: ManifestEntryKind::File,
            path: path.clone(),
        },
        entries: vec![ManifestEntry {
            id: "00000000".into(),
            kind: ManifestEntryKind::File,
            path,
            payload: Some(ManifestPayload {
                collection_name: PAYLOAD_NAME.into(),
                size: PAYLOAD_BYTES as u64,
            }),
            metadata: Default::default(),
        }],
    }
    .to_json_bytes()
    .unwrap()
}

type Requests = Arc<Mutex<Vec<GetRequest>>>;

// Only stall the first actual full-collection data request after real bytes
// were served. Metadata and subsequent data requests use the real provider
// normally. No mock return, synthetic Core error or cancellation is injected.
async fn throttle_first_data(
    mut rx: tokio::sync::mpsc::Receiver<ProviderMessage>,
    root: Hash,
    records: Requests,
    mut release: watch::Receiver<bool>,
) {
    let metadata = GetRequest::new(root, ChunkRangesSeq::verified_child_sizes());
    let mut first = None;
    let mut sent = 0u64;
    let mut stalled = false;
    while let Some(message) = rx.recv().await {
        match message {
            ProviderMessage::GetRequestReceived(message) => {
                if message.request.hash == root && message.request != metadata {
                    records.lock().unwrap().push(message.request.clone());
                    if first.is_none() {
                        first = Some((message.connection_id, message.request_id));
                    }
                }
                let _ = message.tx.send(Ok(())).await;
            }
            ProviderMessage::Throttle(message) => {
                if !stalled && first == Some((message.connection_id, message.request_id)) {
                    if sent >= STALL_AFTER_BYTES {
                        stalled = true;
                        // Release after the first real Core attempt settles;
                        // the finite fallback prevents the fixture itself
                        // from indefinitely blocking provider cleanup.
                        let _ = tokio::time::timeout(
                            Duration::from_secs(8),
                            release.wait_for(|released| *released),
                        )
                        .await;
                    } else {
                        sent = sent.saturating_add(message.size);
                    }
                }
                let _ = message.tx.send(Ok(())).await;
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct Events(Mutex<Vec<TransferEventEnvelope>>);

impl EventEmitter for Events {
    fn emit(&self, event: &TransferEventEnvelope) {
        self.0.lock().unwrap().push(event.clone());
    }
}

async fn provider(
    root: &Path,
    records: Requests,
    release: watch::Receiver<bool>,
) -> (Router, BlobTicket, tokio::task::JoinHandle<()>) {
    let db: Store = load_fs_store(&root.join("source-store"))
        .await
        .unwrap()
        .into();
    let data = db
        .add_bytes(vec![0x71; PAYLOAD_BYTES])
        .temp_tag()
        .await
        .unwrap();
    let manifest = db.add_bytes(manifest()).temp_tag().await.unwrap();
    let collection: Collection = [
        (MANIFEST_COLLECTION_NAME, manifest.hash()),
        (PAYLOAD_NAME, data.hash()),
    ]
    .into_iter()
    .collect();
    let tag = collection.store(&db).await.unwrap();
    let hash = tag.hash();
    // The test store has GC disabled, as in normal receive. Retain no stale
    // provider handle after shutdown.
    let (events, rx) = EventSender::channel(
        32,
        EventMask {
            get: RequestMode::Intercept,
            throttle: ThrottleMode::Intercept,
            ..EventMask::DEFAULT
        },
    );
    let observer = tokio::spawn(throttle_first_data(rx, hash, records, release));
    let endpoint = Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Disabled)
        .bind_addr("127.0.0.1:0".parse::<SocketAddr>().unwrap())
        .unwrap()
        .bind()
        .await
        .unwrap();
    let address = endpoint
        .bound_sockets()
        .into_iter()
        .find(|address| address.is_ipv4() && address.ip().is_loopback())
        .unwrap();
    let ticket = BlobTicket::new(
        EndpointAddr::new(endpoint.id()).with_ip_addr(address),
        hash,
        BlobFormat::HashSeq,
    );
    let router = Router::builder(endpoint)
        .accept(ALPN, BlobsProtocol::new(&db, Some(events)))
        .spawn();
    (router, ticket, observer)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_idle_failure_reopens_cache_and_second_call_uses_exact_missing_ranges() {
    let root = tempfile::tempdir().unwrap();
    let records = Requests::default();
    let (release, pause) = watch::channel(false);
    let (router, ticket, observer) = provider(root.path(), records.clone(), pause).await;
    let expected = ReceiveFileExpectation {
        root_hash: *ticket.hash().as_bytes(),
        size: PAYLOAD_BYTES as u64,
    };
    let ticket_text = ticket.to_string();
    let events = Arc::new(Events::default());
    let (first, evidence) = tokio::time::timeout(
        Duration::from_secs(45),
        receive_expected_file_recoverable(
            &ticket_text,
            options(root.path()),
            expected,
            Some(events.clone()),
            None,
        ),
    )
    .await
    .unwrap();
    release.send_replace(true);
    let error = first.expect_err("real idle timeout must fail first receive");
    assert!(eligible_timeout(RecoveryTerminalState::Failed, &error));
    let evidence = evidence.expect("settled failure and actual partial persistent ranges");
    assert!(evidence.proof.verified >= STALL_AFTER_BYTES / 2);
    let missing = evidence.proof.missing.clone();
    assert!(!root.path().join("output/payload.bin").exists());
    let result = tokio::time::timeout(
        Duration::from_secs(45),
        resume_expected_file(&ticket_text, evidence, Some(events.clone()), None),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        std::fs::read(result.file_path).unwrap(),
        vec![0x71; PAYLOAD_BYTES]
    );
    assert_eq!(
        std::fs::read_dir(root.path().join("cache/v1"))
            .unwrap()
            .count(),
        0
    );
    {
        let records = records.lock().unwrap();
        assert_eq!(records.len(), 2, "exactly two actual data requests");
        assert!(
            records[1] == missing,
            "second provider request must match actual reopened missing ranges"
        );
        drop(records);
    }
    {
        let events = events.0.lock().unwrap();
        let terminals: Vec<_> = events
            .iter()
            .filter(|event| event.event.is_terminal())
            .collect();
        assert_eq!(terminals.len(), 2);
        assert!(
            matches!(&terminals[0].event, TransferEventData::Failed { error } if error.code == TransferErrorCode::Timeout && error.retryable)
        );
        assert!(matches!(&terminals[1].event, TransferEventData::Completed));
        assert_ne!(terminals[0].session_id, terminals[1].session_id);
        drop(events);
    }
    // Router shutdown owns the BlobsProtocol store shutdown.
    router.shutdown().await.unwrap();
    observer.abort();
    let _ = observer.await;
}

// Test-only seed: create a real partial HashSeq cache without pretending that
// this fixture has already experienced a failed network receive.
async fn partial_cache(root: &Path) -> (BlobTicket, ReceiveRecoveryEvidence) {
    let options = options(root);
    let payload_hash = Hash::new(vec![0x71; PAYLOAD_BYTES]);
    let manifest_bytes = manifest();
    let collection: Collection = [
        (MANIFEST_COLLECTION_NAME, Hash::new(&manifest_bytes)),
        (PAYLOAD_NAME, payload_hash),
    ]
    .into_iter()
    .collect();
    let memory = iroh_blobs::store::mem::MemStore::new();
    let tag = collection.clone().store(&memory).await.unwrap();
    let hash = HashAndFormat {
        hash: tag.hash(),
        format: BlobFormat::HashSeq,
    };
    let lease = ReceiveCacheLease::open(options.receive_cache.as_ref().unwrap(), hash).unwrap();
    let db: Store = load_fs_store(lease.entry_dir()).await.unwrap().into();
    let _manifest = db.add_bytes(manifest_bytes).temp_tag().await.unwrap();
    let _root = collection.store(&db).await.unwrap();
    let local = inspect_local(&db, hash).await.unwrap();
    let proof = ResumeProof::new(lease.entry_dir().to_path_buf(), &local).unwrap();
    db.sync_db().await.unwrap();
    db.shutdown().await.unwrap();
    drop(db);
    lease.preserve().unwrap();

    let expected = ReceiveFileExpectation {
        root_hash: *hash.hash.as_bytes(),
        size: PAYLOAD_BYTES as u64,
    };
    let proof = reopen(&options, expected, proof).await.unwrap();
    let ticket = BlobTicket::new(
        EndpointAddr::new(iroh::SecretKey::generate().public()),
        hash.hash,
        hash.format,
    );
    let paths = recovery_paths(&options).unwrap();
    let evidence = ReceiveRecoveryEvidence {
        options,
        expected,
        ticket_digest: Hash::new(ticket.to_string().as_bytes()),
        proof,
        paths,
    };
    (ticket, evidence)
}

#[tokio::test]
async fn changed_ticket_is_rejected_before_network_or_output() {
    let root = tempfile::tempdir().unwrap();
    let (_, evidence) = partial_cache(root.path()).await;
    let error = resume_expected_file("different-ticket", evidence, None, None)
        .await
        .expect_err("changed ticket");
    let details = classified_transfer_error(&error).unwrap();
    assert_eq!(details.code, TransferErrorCode::InvalidInput);
    assert!(!details.retryable);
    assert!(!root.path().join("output").exists());
}

#[tokio::test]
async fn changed_or_completed_cache_is_rejected_under_new_lease() {
    let root = tempfile::tempdir().unwrap();
    let (ticket, evidence) = partial_cache(root.path()).await;
    let lease = ReceiveCacheLease::open(
        evidence.options.receive_cache.as_ref().unwrap(),
        ticket.hash_and_format(),
    )
    .unwrap();
    let db: Store = load_fs_store(lease.entry_dir()).await.unwrap().into();
    let _payload = db
        .add_bytes(vec![0x71; PAYLOAD_BYTES])
        .temp_tag()
        .await
        .unwrap();
    assert!(
        inspect_local(&db, ticket.hash_and_format())
            .await
            .unwrap()
            .is_complete()
    );
    db.sync_db().await.unwrap();
    db.shutdown().await.unwrap();
    drop(db);
    lease.preserve().unwrap();
    let error = resume_expected_file(&ticket.to_string(), evidence, None, None)
        .await
        .expect_err("completed cache must not consume a signed retry");
    let details = classified_transfer_error(&error).unwrap();
    assert_eq!(details.code, TransferErrorCode::Filesystem);
    assert!(!details.retryable);
    assert!(!root.path().join("output/payload.bin").exists());
}

#[tokio::test]
async fn output_inside_existing_cache_entry_is_rejected_before_mutation() {
    let root = tempfile::tempdir().unwrap();
    let (ticket, mut evidence) = partial_cache(root.path()).await;
    let entry = evidence.proof.entry.clone();
    let target = entry.join("output");
    let cache = evidence
        .options
        .receive_cache
        .as_ref()
        .unwrap()
        .root_dir
        .clone();
    let manifest = entry.join("manifest.json");
    let before = std::fs::read(&manifest).unwrap();
    evidence.options.output_dir = Some(target.clone());

    let guard = verify_export_separation(&target, &cache).unwrap_err();
    let details = classified_transfer_error(&guard).unwrap();
    assert_eq!(details.phase, TransferPhase::Exporting);
    assert!(!details.retryable);
    let (result, next) = receive_expected_file_recoverable(
        &ticket.to_string(),
        evidence.options,
        evidence.expected,
        None,
        None,
    )
    .await;
    let error = result.expect_err("output under a cache entry must never be exported");
    assert_eq!(
        classified_transfer_error(&error).unwrap().code,
        TransferErrorCode::InvalidInput
    );
    assert!(next.is_none());
    assert!(!target.exists());
    assert_eq!(std::fs::read(&manifest).unwrap(), before);
    assert!(entry.is_dir());
}

#[cfg(unix)]
#[tokio::test]
async fn output_alias_retargeting_rejects_original_recovery_evidence() {
    let root = tempfile::tempdir().unwrap();
    let (ticket, evidence) = partial_cache(root.path()).await;
    let target = evidence.options.output_dir.as_ref().unwrap().clone();
    let other = root.path().join("other-output");
    std::fs::create_dir(&other).unwrap();
    std::os::unix::fs::symlink(&other, &target).unwrap();
    let entry = evidence.proof.entry.clone();
    let error = resume_expected_file(&ticket.to_string(), evidence, None, None)
        .await
        .expect_err("new output alias cannot consume original evidence");
    assert_eq!(
        classified_transfer_error(&error).unwrap().code,
        TransferErrorCode::InvalidInput
    );
    assert_eq!(std::fs::read_dir(other).unwrap().count(), 0);
    assert!(entry.is_dir());
}
