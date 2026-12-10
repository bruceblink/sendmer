//! Actual signed invitation recovery across independent processes.
//! The provider is a test-owned iroh router with controlled throttling, not
//! a substitute for the production prepared sender or an injected Core result.

use crate::invitation::admission::consent::{Decision, FileSummary};
use crate::invitation::control::{ControlError, ControlOwner, PublishedControl, SenderControl};
use crate::invitation::short_code::ShortCode;
use iroh::{Endpoint, EndpointAddr, RelayMode, endpoint::presets, protocol::Router};
use iroh_blobs::{
    BlobFormat, BlobsProtocol, Hash,
    api::Store,
    format::collection::Collection,
    protocol::{ALPN, ChunkRangesSeq, GetRequest},
    provider::events::{EventMask, EventSender, ProviderMessage, RequestMode, ThrottleMode},
    store::fs::FsStore,
    ticket::BlobTicket,
};
use sendmer::{
    EventEmitter, ReceiveCacheOptions, ReceiveOptions, ReceiveRetryPolicy, RelayModeOption,
    TransferErrorCode, TransferEventData, TransferEventEnvelope, TransferPhase,
    manifest::{
        MANIFEST_COLLECTION_NAME, ManifestEntry, ManifestEntryKind, ManifestPath, ManifestPayload,
        ManifestRoot, TransferManifest,
    },
};
use std::{
    io::{Read, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const BYTES: usize = 4 * 1024 * 1024 + 13;
const PAYLOAD: &str = ".sendmer/entry/00000000";
const WINDOW: Duration = Duration::from_secs(35);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Success,
    RevokeBefore,
    RevokeRunning,
    RevokeCommitted,
}

impl Mode {
    const fn name(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::RevokeBefore => "revoke-before",
            Self::RevokeRunning => "revoke-running",
            Self::RevokeCommitted => "revoke-committed",
        }
    }

    fn parse(value: &str) -> Self {
        [
            Self::Success,
            Self::RevokeBefore,
            Self::RevokeRunning,
            Self::RevokeCommitted,
        ]
        .into_iter()
        .find(|mode| mode.name() == value)
        .expect("known fixture mode")
    }
}

fn mark(root: &Path, name: &str) {
    std::fs::write(root.join(name), []).expect("fixture barrier");
}

fn wait(root: &Path, name: &str) {
    let deadline = Instant::now() + WINDOW;
    while !root.join(name).exists() {
        assert!(
            Instant::now() < deadline,
            "fixture barrier not reached: {name}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

async fn wait_provider(root: &Path, name: &str) {
    // A failed child must not indefinitely hold the real provider.
    let _ = tokio::time::timeout(Duration::from_secs(8), async {
        while !root.join(name).exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
}

type Requests = Arc<Mutex<Vec<GetRequest>>>;

async fn observe(
    mut rx: tokio::sync::mpsc::Receiver<ProviderMessage>,
    hash: Hash,
    root: PathBuf,
    mode: Mode,
    records: Requests,
) {
    let metadata = GetRequest::new(hash, ChunkRangesSeq::verified_child_sizes());
    let mut data_requests = Vec::new();
    let mut budgets = [0_u64; 2];
    let mut stalled = [false; 2];
    while let Some(message) = rx.recv().await {
        match message {
            ProviderMessage::GetRequestReceived(message) => {
                if message.request.hash == hash && message.request != metadata {
                    data_requests.push((message.connection_id, message.request_id));
                    records.lock().unwrap().push(message.request.clone());
                }
                let _ = message.tx.send(Ok(())).await;
            }
            ProviderMessage::Throttle(message) => {
                let key = (message.connection_id, message.request_id);
                if let Some(index) = data_requests.iter().position(|request| *request == key)
                    && index < 2
                    && (index == 0 || mode == Mode::RevokeRunning)
                    && !stalled[index]
                {
                    if budgets[index] >= 1024 * 1024 {
                        stalled[index] = true;
                        if index == 0 {
                            // Wait for the child's real idle-timeout terminal,
                            // not a fabricated failure or synthetic progress.
                            wait_provider(&root, "first-settled").await;
                        } else {
                            mark(&root, "second-stalled");
                            wait_provider(&root, "second-settled").await;
                        }
                    } else {
                        budgets[index] = budgets[index].saturating_add(message.size);
                    }
                }
                let _ = message.tx.send(Ok(())).await;
            }
            _ => {}
        }
    }
}

async fn fixture_provider(
    root: &Path,
    mode: Mode,
    records: Requests,
) -> (Router, BlobTicket, tokio::task::JoinHandle<()>) {
    let db: Store = FsStore::load(root.join("provider")).await.unwrap().into();
    let path = ManifestPath::from_path(Path::new("payload.bin"), true).unwrap();
    let manifest = TransferManifest {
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
                collection_name: PAYLOAD.into(),
                size: BYTES as u64,
            }),
            metadata: Default::default(),
        }],
    }
    .to_json_bytes()
    .unwrap();
    let data = db.add_bytes(vec![0x71; BYTES]).temp_tag().await.unwrap();
    let metadata = db.add_bytes(manifest).temp_tag().await.unwrap();
    let collection: Collection = [
        (MANIFEST_COLLECTION_NAME, metadata.hash()),
        (PAYLOAD, data.hash()),
    ]
    .into_iter()
    .collect();
    let tag = collection.store(&db).await.unwrap();
    let hash = tag.hash();
    let (events, rx) = EventSender::channel(
        32,
        EventMask {
            get: RequestMode::Intercept,
            throttle: ThrottleMode::Intercept,
            ..EventMask::DEFAULT
        },
    );
    let observer = tokio::spawn(observe(rx, hash, root.to_path_buf(), mode, records));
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

// Markers are private fixture barriers only. They do not enter the protocol,
// grant eligibility, the Core return value or the verified ranges.
struct Events {
    root: PathBuf,
    mode: Mode,
    terminals: Mutex<Vec<TransferEventEnvelope>>,
}

impl EventEmitter for Events {
    fn emit(&self, event: &TransferEventEnvelope) {
        if !event.event.is_terminal() {
            return;
        }
        let mut terminals = self.terminals.lock().unwrap();
        terminals.push(event.clone());
        let count = terminals.len();
        drop(terminals);
        if count == 1 {
            assert!(matches!(&event.event, TransferEventData::Failed { error }
                if error.code == TransferErrorCode::Timeout
                && error.phase == TransferPhase::Transferring && error.retryable));
            mark(&self.root, "first-settled");
            // The parent independently reopens the actual cache after
            // cleanup and before the evidence-producing Core call returns.
            wait(&self.root, "continue-first");
        } else if count == 2 {
            mark(&self.root, "second-settled");
            if self.mode == Mode::RevokeCommitted {
                assert!(matches!(event.event, TransferEventData::Completed));
                wait(&self.root, "continue-second");
            }
        }
    }
}

#[test]
#[ignore = "child-only signed recovery fixture"]
fn resume_receiver_worker() {
    let root = PathBuf::from(std::env::var_os("SENDMER_RESUME_TEST_ROOT").unwrap());
    let mode = Mode::parse(&std::env::var("SENDMER_RESUME_TEST_MODE").unwrap());
    let address: SocketAddr = std::env::var("SENDMER_RESUME_TEST_ADDRESS")
        .unwrap()
        .parse()
        .unwrap();
    assert!(address.ip().is_loopback());
    let mut input = Zeroizing::new(Vec::new());
    std::io::stdin().take(289).read_to_end(&mut input).unwrap();
    assert!((33..=288).contains(&input.len()));
    let pin: [u8; 32] = input[..32].try_into().unwrap();
    let code = ShortCode::parse(std::str::from_utf8(&input[32..]).unwrap()).unwrap();
    drop(input);
    let owner = ControlOwner::new().unwrap();
    let reservation = owner
        .connect(address, &pin, &code)
        .unwrap()
        .confirm(BYTES as u64, |view| {
            assert_eq!(view.summary.size, BYTES as u64);
            Decision::Allow
        })
        .unwrap();
    let events = Arc::new(Events {
        root: root.clone(),
        mode,
        terminals: Mutex::new(Vec::new()),
    });
    let result = reservation.receive_file_with_resume(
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
        },
        Some(events.clone()),
    );
    match mode {
        Mode::Success | Mode::RevokeCommitted => {
            let received = result.unwrap();
            assert_eq!(received.result.file_path, root.join("output/payload.bin"));
            assert_eq!(
                received.receipt,
                if mode == Mode::Success {
                    Ok(())
                } else {
                    Err(ControlError::Closed)
                }
            );
            assert_eq!(
                std::fs::read(received.result.file_path).unwrap(),
                vec![0x71; BYTES]
            );
            assert_eq!(std::fs::read_dir(root.join("cache/v1")).unwrap().count(), 0);
        }
        Mode::RevokeBefore => {
            assert!(matches!(
                result,
                Err(ControlError::Closed | ControlError::Core)
            ));
            assert!(!root.join("output/payload.bin").exists());
        }
        Mode::RevokeRunning => {
            assert!(matches!(result, Err(ControlError::Core)));
            assert!(!root.join("output/payload.bin").exists());
        }
    }
    let terminals = events.terminals.lock().unwrap();
    if mode == Mode::RevokeBefore {
        assert_eq!(terminals.len(), 1);
    } else {
        assert_eq!(terminals.len(), 2);
        assert_ne!(terminals[0].session_id, terminals[1].session_id);
        if mode == Mode::RevokeRunning {
            assert!(
                matches!(&terminals[1].event, TransferEventData::Cancelled)
                    || matches!(&terminals[1].event, TransferEventData::Failed { error }
                    if error.retryable && matches!(error.code, TransferErrorCode::TransferInterrupted | TransferErrorCode::ConnectionFailed))
            );
        } else {
            assert!(matches!(terminals[1].event, TransferEventData::Completed));
        }
    }
    drop(terminals);
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Process {
    fn spawn(published: &PublishedControl<'_>, root: &Path, mode: Mode) -> Self {
        let worker = concat!(module_path!(), "::resume_receiver_worker");
        let mut child = Self(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    worker.split_once("::").unwrap().1,
                    "--ignored",
                    "--test-threads=1",
                    "--quiet",
                ])
                .env_remove("IROH_SECRET")
                .env_remove("SENDMER_DISABLE_RECOVERY_SNAPSHOT")
                .env("SENDMER_RESUME_TEST_ROOT", root)
                .env("SENDMER_RESUME_TEST_MODE", mode.name())
                .env(
                    "SENDMER_RESUME_TEST_ADDRESS",
                    published.local_addr().to_string(),
                )
                .stdin(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut stdin = child.0.stdin.take().unwrap();
        stdin.write_all(&published.offer().fingerprint()).unwrap();
        stdin
            .write_all(published.short_code().expose().as_bytes())
            .unwrap();
        drop(stdin);
        child
    }

    fn finish(&mut self) {
        let deadline = Instant::now() + WINDOW;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert!(status.success(), "independent recovery receiver failed");
                return;
            }
            assert!(Instant::now() < deadline, "receiver did not settle");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn authenticate<'a>(published: &'a PublishedControl<'_>) -> SenderControl<'a> {
    let deadline = Instant::now() + WINDOW;
    loop {
        assert!(Instant::now() < deadline);
        if let Some(incoming) = published.poll().unwrap() {
            return incoming.authenticate().unwrap();
        }
        thread::sleep(Duration::from_millis(10));
    }
}

async fn missing(root: &Path, ticket: &BlobTicket) -> (u64, GetRequest) {
    let entry = root
        .join("cache/v1")
        .join(format!("1-{}", ticket.hash().to_hex()));
    let store = FsStore::load(entry).await.unwrap();
    let local = store
        .remote()
        .local(ticket.hash_and_format())
        .await
        .unwrap();
    assert!(!local.is_complete());
    let evidence = (local.local_bytes(), local.missing());
    store.shutdown().await.unwrap();
    evidence
}

struct RevokeOnPanic<'a, 'b>(&'a PublishedControl<'b>);

impl Drop for RevokeOnPanic<'_, '_> {
    fn drop(&mut self) {
        if thread::panicking() {
            let _ = self.0.revoke();
        }
    }
}

fn scenario(mode: Mode) {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    std::fs::create_dir(root.path().join("provider")).unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let records = Requests::default();
    let (router, ticket, observer) =
        rt.block_on(fixture_provider(root.path(), mode, records.clone()));
    let owner = ControlOwner::new().unwrap();
    let published = owner
        .listen("127.0.0.1:0".parse().unwrap(), 120_000)
        .unwrap();
    let mut child = Process::spawn(&published, root.path(), mode);
    let reservation = authenticate(&published)
        .confirm(
            FileSummary {
                root_hash: *ticket.hash().as_bytes(),
                size: BYTES as u64,
            },
            |_| Decision::Allow,
        )
        .unwrap();

    let (verified, expected) = thread::scope(|scope| {
        let _guard = RevokeOnPanic(&published);
        let router_ref = &router;
        let ticket_text = Zeroizing::new(ticket.to_string().into_bytes());
        let delivery = scope.spawn(move || {
            reservation.deliver_fixture_with_resume(ticket_text, || {
                if router_ref.is_shutdown() {
                    Err(ControlError::Closed)
                } else {
                    Ok(())
                }
            })
        });
        wait(root.path(), "first-settled");
        // The child is paused at a trusted local test barrier after the real
        // first cleanup. No child store is open while we inspect this cache.
        let (verified, expected) = rt.block_on(missing(root.path(), &ticket));
        assert!(verified >= 512 * 1024);
        assert!(!root.path().join("output/payload.bin").exists());
        if mode == Mode::RevokeBefore {
            published.revoke().unwrap();
        } else {
            mark(root.path(), "continue-first");
            match mode {
                Mode::RevokeRunning => {
                    wait(root.path(), "second-stalled");
                    assert!(!root.path().join("second-settled").exists());
                    published.revoke().unwrap();
                }
                Mode::RevokeCommitted => {
                    wait(root.path(), "second-settled");
                    published.revoke().unwrap();
                }
                _ => {}
            }
        }
        let result = delivery.join().unwrap();
        assert_eq!(
            result,
            if mode == Mode::Success {
                Ok(())
            } else {
                Err(ControlError::Revoked)
            }
        );
        rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(10), router.shutdown())
                .await
                .unwrap()
                .unwrap();
        });
        mark(root.path(), "continue-first");
        mark(root.path(), "continue-second");
        (verified, expected)
    });
    child.finish();
    let requests = records.lock().unwrap();
    if mode == Mode::RevokeBefore {
        assert_eq!(
            requests.len(),
            1,
            "no second data request before a signed grant"
        );
    } else {
        assert_eq!(
            requests.len(),
            2,
            "one original and one resumed data request"
        );
        assert!(
            requests[1] == expected,
            "resumed request must equal actual reopened missing ranges"
        );
    }
    drop(requests);
    if matches!(mode, Mode::RevokeBefore | Mode::RevokeRunning) {
        let (retained, _) = rt.block_on(missing(root.path(), &ticket));
        assert!(retained >= verified);
        assert!(!root.path().join("output/payload.bin").exists());
    }
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(if mode == Mode::Success {
            crate::invitation::admission::AdmissionError::Used
        } else {
            crate::invitation::admission::AdmissionError::Revoked
        }))
    );
    observer.abort();
    let _ = rt.block_on(observer);
}

#[test]
fn real_signed_resume_recovers_exact_missing_ranges() {
    scenario(Mode::Success);
}

#[test]
fn real_signed_resume_revoke_before_grant_blocks_second_core() {
    scenario(Mode::RevokeBefore);
}

#[test]
fn real_signed_resume_revoke_running_preserves_partial_cache() {
    scenario(Mode::RevokeRunning);
}

#[test]
fn real_signed_resume_revoke_after_commit_preserves_output() {
    scenario(Mode::RevokeCommitted);
}
