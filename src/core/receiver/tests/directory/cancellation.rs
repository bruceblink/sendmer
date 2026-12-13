//! Real directory transfer cancellation and persisted verified-range evidence.
//! A later explicit Core call is a positive control, not an invitation grant.

use super::*;
use crate::core::events::{EventEmitter, TransferEventEnvelope, is_transfer_cancelled};
use crate::core::receive_cache::ReceiveCacheLease;
use crate::core::storage::load_fs_store;
use iroh_blobs::{
    HashAndFormat,
    api::Store,
    protocol::{ChunkRangesSeq, GetRequest},
    provider::events::{EventMask, ProviderMessage, RequestMode, ThrottleMode},
};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::{mpsc, watch};

const FIRST: &[u8] = &[0x41; 64 * 1024];
const SECOND_LEN: usize = 4 * 1024 * 1024 + 13;
const CANCEL_AFTER: u64 = 512 * 1024;
const RATE: u64 = 1024 * 1024;
const WINDOW: Duration = Duration::from_secs(45);

type Requests = Arc<Mutex<Vec<GetRequest>>>;

struct CancelOnProgress {
    events: RecordingEmitter,
    cancel: watch::Sender<bool>,
}

impl EventEmitter for CancelOnProgress {
    fn emit(&self, event: &TransferEventEnvelope) {
        self.events.emit(event);
        if let TransferEventData::Progress {
            processed, total, ..
        } = event.event
            && event.phase == TransferPhase::Transferring
            && processed >= CANCEL_AFTER
            && processed < total
        {
            self.cancel.send_replace(true);
        }
    }
}

fn manifest(second: &[u8]) -> TransferManifest {
    let mut manifest = directory_manifest(FIRST.len() as u64);
    manifest.entries[0].path =
        ManifestPath::from_path(Path::new("directory/first.bin"), true).unwrap();
    manifest.entries.extend([
        ManifestEntry {
            id: "00000001".into(),
            kind: ManifestEntryKind::Directory,
            path: ManifestPath::from_path(Path::new("directory/nested"), true).unwrap(),
            payload: None,
            metadata: Default::default(),
        },
        ManifestEntry {
            id: "00000002".into(),
            kind: ManifestEntryKind::File,
            path: ManifestPath::from_path(Path::new("directory/nested/second.bin"), true).unwrap(),
            payload: Some(ManifestPayload {
                collection_name: ".sendmer/entry/00000002".into(),
                size: second.len() as u64,
            }),
            metadata: Default::default(),
        },
    ]);
    manifest.validate().unwrap();
    manifest
}

async fn observe(
    mut rx: mpsc::Receiver<ProviderMessage>,
    records: Requests,
    slow: Arc<AtomicBool>,
) {
    while let Some(message) = rx.recv().await {
        match message {
            ProviderMessage::GetRequestReceived(message) => {
                records.lock().unwrap().push(message.request.clone());
                let _ = message.tx.send(Ok(())).await;
            }
            ProviderMessage::Throttle(message) => {
                if slow.load(Ordering::Acquire) {
                    // Pace the actual provider bytes; no mocked progress or
                    // failure. A finite delay never holds shutdown indefinitely.
                    tokio::time::sleep(Duration::from_secs_f64(message.size as f64 / RATE as f64))
                        .await;
                }
                let _ = message.tx.send(Ok(())).await;
            }
            _ => {}
        }
    }
}

fn assert_cancelled(events: &RecordingEmitter, output: &Path) {
    let events = events.events();
    assert!(events.iter().any(|event| matches!(
        event.event, TransferEventData::Progress { processed, total, .. }
            if event.phase == TransferPhase::Transferring
                && processed >= CANCEL_AFTER && processed < total
    )));
    let terminals: Vec<_> = events
        .iter()
        .filter(|event| event.event.is_terminal())
        .collect();
    assert_eq!(terminals.len(), 1);
    assert!(matches!(terminals[0].event, TransferEventData::Cancelled));
    assert!(
        events
            .iter()
            .all(|event| event.session_id == events[0].session_id)
    );
    assert!(
        events
            .iter()
            .all(|event| event.phase != TransferPhase::Exporting)
    );
    assert!(!output.join("directory").exists());
    assert_eq!(
        std::fs::read(output.join("keep.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 1);
}

async fn inspect_cache(
    options: &ReceiveCacheOptions,
    ticket: &BlobTicket,
    expected: ReceiveDirectoryExpectation,
    second: &[u8],
) -> GetRequest {
    // Acquire the same exclusive lease after cancellation. Inspect the real
    // reopened store, not the progress counter or the advisory JSON snapshot.
    let lease = ReceiveCacheLease::open(options, ticket.hash_and_format()).unwrap();
    let db: Store = load_fs_store(lease.entry_dir()).await.unwrap().into();
    let first = db
        .remote()
        .local(HashAndFormat {
            hash: Hash::new(FIRST),
            format: BlobFormat::Raw,
        })
        .await
        .unwrap();
    assert!(
        first.is_complete(),
        "first payload must already be verified"
    );
    let second = db
        .remote()
        .local(HashAndFormat {
            hash: Hash::new(second),
            format: BlobFormat::Raw,
        })
        .await
        .unwrap();
    assert!(
        !second.is_complete(),
        "second payload must remain incomplete"
    );
    assert!(second.local_bytes() >= 128 * 1024);
    assert!(second.local_bytes() < SECOND_LEN as u64);
    let local = db.remote().local(ticket.hash_and_format()).await.unwrap();
    assert!(!local.is_complete());
    let missing = local.missing();
    let observed = crate::core::receiver::resume::observe_directory_cache(&db, expected)
        .await
        .unwrap();
    assert_eq!(
        observed.verified_payload,
        FIRST.len() as u64 + second.local_bytes()
    );
    assert!(observed.missing == missing);
    eprintln!(
        "directory_cancel_evidence first_complete=true second_verified_bytes={} second_size={SECOND_LEN} collection_complete=false",
        second.local_bytes()
    );
    db.shutdown().await.unwrap();
    drop(db);
    lease.preserve().unwrap();
    missing
}

fn assert_first_attempt(
    records: &Requests,
    ticket: &BlobTicket,
    preflight: &[GetRequest; 3],
    missing: &GetRequest,
) {
    let requests = records.lock().unwrap();
    assert_eq!(
        requests.len(),
        4,
        "no automatic second data attempt after cancellation"
    );
    assert!(requests[..3] == preflight[..]);
    let full = GetRequest::all(ticket.hash());
    for index in 0..5_u64 {
        assert!(requests[3].ranges[index] == full.ranges[index]);
    }
    assert!(&requests[3] != missing);
    drop(requests);
}

fn assert_second_attempt(records: &Requests, preflight: &[GetRequest; 3], missing: &GetRequest) {
    let requests = records.lock().unwrap();
    assert_eq!(requests.len(), 8);
    assert!(requests[4..7] == preflight[..]);
    assert!(
        &requests[7] == missing,
        "explicit second call must request the actual missing ranges"
    );
    drop(requests);
}

fn assert_completed(
    root: &Path,
    output: &Path,
    second: &[u8],
    next: &RecordingEmitter,
    previous: &RecordingEmitter,
) {
    assert_eq!(root, output.join("directory"));
    assert_eq!(std::fs::read(root.join("first.bin")).unwrap(), FIRST);
    assert_eq!(
        std::fs::read(root.join("nested/second.bin")).unwrap(),
        second
    );
    assert_eq!(
        std::fs::read(output.join("keep.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 2);
    assert_eq!(std::fs::read_dir(root).unwrap().count(), 2);
    assert_eq!(std::fs::read_dir(root.join("nested")).unwrap().count(), 1);
    let events = next.events();
    let terminals: Vec<_> = events
        .iter()
        .filter(|event| event.event.is_terminal())
        .collect();
    assert_eq!(terminals.len(), 1);
    assert!(matches!(terminals[0].event, TransferEventData::Completed));
    assert_ne!(terminals[0].session_id, previous.events()[0].session_id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn checked_directory_cancellation_preserves_real_partial_cache() {
    let root = tempfile::tempdir().unwrap();
    let output = root.path().join("output");
    std::fs::create_dir(&output).unwrap();
    std::fs::write(output.join("keep.txt"), b"unrelated").unwrap();
    let cache = ReceiveCacheOptions::new(root.path().join("cache"));
    let second = vec![0x72; SECOND_LEN];
    let records = Requests::default();
    let slow = Arc::new(AtomicBool::new(true));
    let (events, rx) = EventSender::channel(
        32,
        EventMask {
            get: RequestMode::Intercept,
            throttle: ThrottleMode::Intercept,
            ..EventMask::DEFAULT
        },
    );
    let observer = tokio::spawn(observe(rx, records.clone(), slow.clone()));
    let (router, ticket, expected, metadata) = share_directory_payloads_with_events(
        manifest(&second).to_json_bytes().unwrap(),
        &[
            (".sendmer/entry/00000000", FIRST),
            (".sendmer/entry/00000002", &second),
        ],
        3,
        (FIRST.len() + second.len()) as u64,
        Some(events),
    )
    .await;
    let ticket_text = ticket.to_string();
    let options = || ReceiveOptions {
        receive_cache: Some(cache.clone()),
        ..receive_options(&output)
    };
    let (cancel, signal) = watch::channel(false);
    let emitter = Arc::new(CancelOnProgress {
        events: RecordingEmitter::default(),
        cancel,
    });
    let (result, evidence) = tokio::time::timeout(
        WINDOW,
        crate::receive_expected_directory_recoverable(
            &ticket_text,
            options(),
            expected,
            Some(emitter.clone()),
            Some(signal),
        ),
    )
    .await
    .unwrap();
    assert!(
        evidence.is_none(),
        "user cancellation cannot mint recovery evidence"
    );
    let failure = result.expect_err("actual in-progress directory receive must cancel");
    assert!(is_transfer_cancelled(&failure));
    assert!(*emitter.cancel.borrow());
    assert_cancelled(&emitter.events, &output);
    assert_eq!(
        std::fs::read_dir(root.path().join("cache/v1"))
            .unwrap()
            .count(),
        1
    );

    let missing = inspect_cache(&cache, &ticket, expected, &second).await;
    let preflight = [
        GetRequest::new(ticket.hash(), ChunkRangesSeq::verified_child_sizes()),
        GetRequest::blob(metadata[0]),
        GetRequest::blob(metadata[1]),
    ];
    assert_first_attempt(&records, &ticket, &preflight, &missing);

    // Explicit trusted Core call with the same approved fixture; this is
    // not authorization to resume a cancelled invitation. No grant is used.
    slow.store(false, Ordering::Release);
    let next = Arc::new(RecordingEmitter::default());
    let result = tokio::time::timeout(
        WINDOW,
        receive_expected_directory(&ticket_text, options(), expected, Some(next.clone()), None),
    )
    .await
    .unwrap()
    .unwrap();
    assert_completed(&result.file_path, &output, &second, &next, &emitter.events);
    assert_eq!(
        std::fs::read_dir(root.path().join("cache/v1"))
            .unwrap()
            .count(),
        0
    );
    assert_second_attempt(&records, &preflight, &missing);
    eprintln!(
        "directory_cancel_evidence cancelled_terminal=1 automatic_retry=false explicit_core_missing_range_match=true output_verified=true cache_removed=true"
    );
    router.shutdown().await.unwrap();
    observer.abort();
    let _ = observer.await;
}

#[path = "idle_recovery.rs"]
mod idle_recovery;
