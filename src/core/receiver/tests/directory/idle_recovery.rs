//! Actual checked directory timeout, strict settlement, and local consuming
//! retry. The test calls a trusted Core seam, not a network grant.

use super::*;
use crate::core::{events::classified_transfer_error, options::ReceiveRetryPolicy};
use crate::{
    DirectoryRecoveryEvidence, receive_expected_directory_recoverable, resume_expected_directory,
};

const STALL_AFTER: u64 = 1024 * 1024;

async fn stall_first_data(
    mut rx: mpsc::Receiver<ProviderMessage>,
    records: Requests,
    mut release: watch::Receiver<bool>,
) {
    let mut first = None;
    let mut sent = 0_u64;
    let mut stalled = false;
    while let Some(message) = rx.recv().await {
        match message {
            ProviderMessage::GetRequestReceived(message) => {
                let count = {
                    let mut records = records.lock().unwrap();
                    records.push(message.request.clone());
                    records.len()
                };
                if count == 4 {
                    first = Some((message.connection_id, message.request_id));
                }
                let _ = message.tx.send(Ok(())).await;
            }
            ProviderMessage::Throttle(message) => {
                if !stalled && first == Some((message.connection_id, message.request_id)) {
                    if sent >= STALL_AFTER {
                        stalled = true;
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

struct Fixture {
    root: tempfile::TempDir,
    output: std::path::PathBuf,
    cache: ReceiveCacheOptions,
    second: Vec<u8>,
    router: Router,
    ticket: BlobTicket,
    expected: ReceiveDirectoryExpectation,
    metadata: [Hash; 2],
    records: Requests,
    release: watch::Sender<bool>,
    observer: tokio::task::JoinHandle<()>,
    events: Arc<RecordingEmitter>,
}

impl Fixture {
    async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let output = root.path().join("output");
        std::fs::create_dir(&output).unwrap();
        std::fs::write(output.join("keep.txt"), b"unrelated").unwrap();
        let cache = ReceiveCacheOptions::new(root.path().join("cache"));
        let second = vec![0x72; SECOND_LEN];
        let records = Requests::default();
        let (release, pause) = watch::channel(false);
        let (events, rx) = EventSender::channel(
            32,
            EventMask {
                get: RequestMode::Intercept,
                throttle: ThrottleMode::Intercept,
                ..EventMask::DEFAULT
            },
        );
        let observer = tokio::spawn(stall_first_data(rx, records.clone(), pause));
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
        Self {
            root,
            output,
            cache,
            second,
            router,
            ticket,
            expected,
            metadata,
            records,
            release,
            observer,
            events: Arc::new(RecordingEmitter::default()),
        }
    }

    fn options(&self) -> ReceiveOptions {
        ReceiveOptions {
            receive_cache: Some(self.cache.clone()),
            retry_policy: ReceiveRetryPolicy {
                download_retry_limit: 1,
                download_idle_timeout_ms: Some(2000),
                metadata_timeout_ms: Some(15000),
                connect_timeout_ms: Some(10000),
                ..Default::default()
            },
            ..receive_options(&self.output)
        }
    }

    fn preflight(&self) -> [GetRequest; 3] {
        [
            GetRequest::new(self.ticket.hash(), ChunkRangesSeq::verified_child_sizes()),
            GetRequest::blob(self.metadata[0]),
            GetRequest::blob(self.metadata[1]),
        ]
    }

    async fn capture(&self) -> DirectoryRecoveryEvidence {
        let (result, evidence) = tokio::time::timeout(
            WINDOW,
            receive_expected_directory_recoverable(
                &self.ticket.to_string(),
                self.options(),
                self.expected,
                Some(self.events.clone()),
                None,
            ),
        )
        .await
        .unwrap();
        self.release.send_replace(true);
        let error = result.expect_err("real transfer idle timeout");
        let details = classified_transfer_error(&error).unwrap();
        assert_eq!(details.code, TransferErrorCode::Timeout);
        assert_eq!(details.phase, TransferPhase::Transferring);
        assert!(details.retryable);
        let events = self.events.events();
        let terminals: Vec<_> = events
            .iter()
            .filter(|event| event.event.is_terminal())
            .collect();
        assert_eq!(terminals.len(), 1);
        assert!(
            matches!(&terminals[0].event, TransferEventData::Failed { error } if error.code == TransferErrorCode::Timeout)
        );
        assert!(!self.output.join("directory").exists());
        assert_eq!(std::fs::read_dir(&self.output).unwrap().count(), 1);
        evidence.expect("strictly settled and reopened actual partial directory payload")
    }

    async fn close(self) {
        self.router.shutdown().await.unwrap();
        self.observer.abort();
        let _ = self.observer.await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn directory_recovery_real_idle_timeout_yields_consumable_local_evidence() {
    let f = Fixture::new().await;
    let evidence = f.capture().await;
    let missing = inspect_cache(&f.cache, &f.ticket, f.expected, &f.second).await;
    assert_first_attempt(&f.records, &f.ticket, &f.preflight(), &missing);
    let next = Arc::new(RecordingEmitter::default());
    let result = tokio::time::timeout(
        WINDOW,
        resume_expected_directory(&f.ticket.to_string(), evidence, Some(next.clone()), None),
    )
    .await
    .unwrap()
    .unwrap();
    assert_completed(&result.file_path, &f.output, &f.second, &next, &f.events);
    assert_eq!(
        std::fs::read_dir(f.root.path().join("cache/v1"))
            .unwrap()
            .count(),
        0
    );
    assert_second_attempt(&f.records, &f.preflight(), &missing);
    eprintln!(
        "directory_recovery_evidence settled_timeout=true second_data_get_exact=true cache_removed=true"
    );
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn directory_recovery_changed_cache_rejected_before_remote_get() {
    let f = Fixture::new().await;
    let evidence = f.capture().await;
    let lease = ReceiveCacheLease::open(&f.cache, f.ticket.hash_and_format()).unwrap();
    let db: Store = load_fs_store(lease.entry_dir()).await.unwrap().into();
    let tag = db.add_bytes(f.second.clone()).temp_tag().await.unwrap();
    assert!(
        db.remote()
            .local(f.ticket.hash_and_format())
            .await
            .unwrap()
            .is_complete()
    );
    db.sync_db().await.unwrap();
    drop(tag);
    db.shutdown().await.unwrap();
    drop(db);
    lease.preserve().unwrap();

    let error = resume_expected_directory(&f.ticket.to_string(), evidence, None, None)
        .await
        .expect_err("changed cache cannot consume original evidence");
    let details = classified_transfer_error(&error).unwrap();
    assert_eq!(details.code, TransferErrorCode::Filesystem);
    assert_eq!(details.phase, TransferPhase::Preparing);
    assert!(!details.retryable);
    assert_eq!(f.records.lock().unwrap().len(), 4);
    assert!(!f.output.join("directory").exists());
    f.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn directory_recovery_changed_ticket_rejected_before_remote_get() {
    let f = Fixture::new().await;
    let evidence = f.capture().await;
    let error = resume_expected_directory("different-ticket", evidence, None, None)
        .await
        .expect_err("changed Ticket cannot consume original evidence");
    let details = classified_transfer_error(&error).unwrap();
    assert_eq!(details.code, TransferErrorCode::InvalidInput);
    assert_eq!(details.phase, TransferPhase::Preparing);
    assert!(!details.retryable);
    assert_eq!(f.records.lock().unwrap().len(), 4);
    assert!(!f.output.join("directory").exists());
    f.close().await;
}
