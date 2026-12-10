//! Actual production prepared-worker recovery, with a POSIX process pause.
//!
//! Only the test-owned sender process is stopped. Its real Core provider,
//! original Ticket, TCP control connection, registry and worker stay intact.

use super::{BYTES, Process, WINDOW, authenticate, mark, wait};
use crate::invitation::{
    admission::{AdmissionError, consent::Decision},
    control::{ControlError, ControlOwner},
    short_code::ShortCode,
};
use iroh_blobs::{BlobFormat, Hash, HashAndFormat, store::fs::FsStore};
use sendmer::{
    AddrInfoOptions, EventEmitter, ReceiveCacheOptions, ReceiveOptions, ReceiveRetryPolicy,
    RelayModeOption, SendOptions, TransferErrorCode, TransferEventData, TransferEventEnvelope,
    TransferPhase,
};
use std::{
    fs::{self, File},
    io::{Read, Write},
    net::SocketAddr,
    num::NonZeroU64,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const MIN_PROGRESS: u64 = 512 * 1024;
const RESUMED_PROGRESS: u64 = 256 * 1024;
const SENDER_TEST: &str = concat!(module_path!(), "::production_sender_process");
const RECEIVER_TEST: &str = concat!(module_path!(), "::production_receiver_process");

#[derive(Clone, Copy, PartialEq, Eq)]
enum WorkerMode {
    Complete,
    RevokeRunning,
}

impl WorkerMode {
    const fn name(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::RevokeRunning => "revoke-running",
        }
    }

    fn from_env() -> Self {
        match std::env::var("SENDMER_WORKER_TEST_MODE").unwrap().as_str() {
            "complete" => Self::Complete,
            "revoke-running" => Self::RevokeRunning,
            _ => panic!("unknown production worker fixture mode"),
        }
    }
}

fn fixture_root() -> PathBuf {
    PathBuf::from(std::env::var_os("SENDMER_WORKER_TEST_ROOT").unwrap())
}

struct SenderEvents {
    owner: Arc<ControlOwner>,
    root: PathBuf,
    mode: WorkerMode,
    starts: AtomicUsize,
    settled: AtomicUsize,
}

impl EventEmitter for SenderEvents {
    fn emit(&self, event: &TransferEventEnvelope) {
        if matches!(event.event, TransferEventData::Started) {
            self.starts.fetch_add(1, Ordering::Relaxed);
        }
        if event.event.is_terminal() {
            // Actual Core cleanup has settled, but Worker.join still owns
            // the share. The error path may already have dropped its Wire.
            let usage = self.owner.fixture_usage();
            if self.mode == WorkerMode::Complete {
                assert!(matches!(event.event, TransferEventData::Completed));
                assert_eq!(usage, (1, 0, 1));
            } else {
                assert!(matches!(event.event, TransferEventData::Cancelled));
                assert!(usage.0 <= 1);
                assert_eq!((usage.1, usage.2), (0, 1));
                // The failed exchange closes its Wire before joining this
                // worker. Do not release the paused receiver until EOF is
                // guaranteed by the actual connection lease dropping.
                let deadline = Instant::now() + WINDOW;
                while self.owner.fixture_usage().0 != 0 {
                    assert!(
                        Instant::now() < deadline,
                        "revoked control connection did not close"
                    );
                    thread::sleep(Duration::from_millis(10));
                }
                assert_eq!(self.owner.fixture_usage(), (0, 0, 1));
                mark(&self.root, "sender-terminal");
                wait(&self.root, "continue-sender-join");
                assert_eq!(self.owner.fixture_usage(), (0, 0, 1));
            }
            self.settled.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[test]
#[ignore = "child-only production invitation sender"]
fn production_sender_process() {
    let root = fixture_root();
    let mode = WorkerMode::from_env();
    let owner = Arc::new(ControlOwner::new().unwrap());
    let published = owner
        .listen("127.0.0.1:0".parse().unwrap(), 120_000)
        .unwrap();

    // Synthetic bootstrap only, in the parent's private temporary directory.
    // No Ticket or short code in arguments, stdout or test logs.
    let mut bootstrap = Zeroizing::new(Vec::new());
    writeln!(&mut *bootstrap, "{}", published.local_addr()).unwrap();
    bootstrap.extend_from_slice(&published.offer().fingerprint());
    bootstrap.extend_from_slice(published.short_code().expose().as_bytes());
    fs::write(root.join("bootstrap.tmp"), &*bootstrap).unwrap();
    fs::rename(root.join("bootstrap.tmp"), root.join("bootstrap")).unwrap();
    drop(bootstrap);

    let events = Arc::new(SenderEvents {
        owner: owner.clone(),
        root: root.clone(),
        mode,
        starts: AtomicUsize::new(0),
        settled: AtomicUsize::new(0),
    });
    let prepared = authenticate(&published)
        .prepare_file(
            root.join("payload.bin"),
            SendOptions {
                relay_mode: RelayModeOption::Disabled,
                ticket_type: AddrInfoOptions::Addresses,
                magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
                max_total_size_bytes: NonZeroU64::new(BYTES as u64),
                max_import_memory_bytes: NonZeroU64::new(BYTES as u64),
                max_upload_rate_bytes_per_sec: NonZeroU64::new(512 * 1024),
                ..Default::default()
            },
            Some(events.clone()),
        )
        .unwrap();
    let summary = prepared.summary();
    assert_eq!(summary.size, BYTES as u64);
    fs::write(root.join("root-hash"), summary.root_hash).unwrap();
    let reservation = prepared
        .confirm(|view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();
    assert_eq!(owner.fixture_usage(), (1, 0, 1));
    let result = if mode == WorkerMode::RevokeRunning {
        // The receiver is paused at real resumed payload progress.
        // Revoke only this original publication, not the service owner.
        thread::scope(|scope| {
            let revoker = scope.spawn(|| {
                wait(&root, "revoke-sender");
                assert_eq!(owner.fixture_usage(), (1, 0, 1));
                published.revoke().unwrap();
                mark(&root, "sender-revoked");
            });
            let result = reservation.deliver_with_resume();
            revoker.join().unwrap();
            result
        })
    } else {
        reservation.deliver_with_resume()
    };
    assert_eq!(
        result,
        if mode == WorkerMode::Complete {
            Ok(())
        } else {
            Err(ControlError::Revoked)
        }
    );
    assert_eq!(events.starts.load(Ordering::Relaxed), 1);
    assert_eq!(events.settled.load(Ordering::Relaxed), 1);
    assert_eq!(owner.fixture_usage(), (0, 0, 0));
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(if mode == WorkerMode::Complete {
            AdmissionError::Used
        } else {
            AdmissionError::Revoked
        }))
    );
    mark(&root, "sender-joined");
}

struct ReceiverEvents {
    root: PathBuf,
    mode: WorkerMode,
    starts: AtomicUsize,
    paused: AtomicBool,
    resumed_paused: AtomicBool,
    terminals: Mutex<Vec<TransferEventEnvelope>>,
}

impl ReceiverEvents {
    fn observe_progress(&self, processed: u64, total: u64) {
        if processed >= total {
            return;
        }
        let starts = self.starts.load(Ordering::Relaxed);
        if starts == 1 && processed >= MIN_PROGRESS && !self.paused.swap(true, Ordering::Relaxed) {
            mark(&self.root, "first-progress");
            wait(&self.root, "continue-progress");
        } else if starts == 2
            && self.mode == WorkerMode::RevokeRunning
            && !self.resumed_paused.load(Ordering::Relaxed)
        {
            // The first cache was independently reopened by the parent
            // after real cleanup. Require new progress, not the original
            // cached bytes or the second call's Started event alone.
            let verified: u64 = fs::read_to_string(self.root.join("first-verified"))
                .unwrap()
                .parse()
                .unwrap();
            if processed >= verified.saturating_add(RESUMED_PROGRESS)
                && !self.resumed_paused.swap(true, Ordering::Relaxed)
            {
                mark(&self.root, "resumed-progress");
                wait(&self.root, "continue-resumed");
            }
        }
    }
}

impl EventEmitter for ReceiverEvents {
    fn emit(&self, event: &TransferEventEnvelope) {
        if matches!(event.event, TransferEventData::Started) {
            self.starts.fetch_add(1, Ordering::Relaxed);
        }
        // Telemetry schedules the external fault, but does not prove recovery.
        if let TransferEventData::Progress {
            processed, total, ..
        } = event.event
        {
            self.observe_progress(processed, total);
        }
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
            // The actual first store and endpoint have settled. Reopen it
            // independently before releasing the evidence-producing call.
            mark(&self.root, "first-settled");
            wait(&self.root, "continue-first");
        } else {
            assert_eq!(count, 2);
            if self.mode == WorkerMode::Complete {
                assert!(matches!(event.event, TransferEventData::Completed));
            } else {
                assert!(self.resumed_paused.load(Ordering::Relaxed));
                assert!(
                    matches!(&event.event, TransferEventData::Cancelled)
                        || matches!(&event.event, TransferEventData::Failed { error }
                        if error.retryable && matches!(error.code, TransferErrorCode::TransferInterrupted | TransferErrorCode::ConnectionFailed))
                );
            }
        }
    }
}

fn receiver_options(root: &Path) -> ReceiveOptions {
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

#[test]
#[ignore = "child-only production invitation receiver"]
fn production_receiver_process() {
    let root = fixture_root();
    let mode = WorkerMode::from_env();
    // Listen only for the existing sanitized Core failure record, before
    // endpoint shutdown. Resume the sender so cleanup can exchange closes.
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter("sendmer::core::receiver::entry=error")
        .without_time()
        .with_ansi(false)
        .with_writer(File::create(root.join("receiver-trace")).unwrap())
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();

    let address: SocketAddr = std::env::var("SENDMER_WORKER_TEST_ADDRESS")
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
    let events = Arc::new(ReceiverEvents {
        root: root.clone(),
        mode,
        starts: AtomicUsize::new(0),
        paused: AtomicBool::new(false),
        resumed_paused: AtomicBool::new(false),
        terminals: Mutex::new(Vec::new()),
    });
    let result =
        reservation.receive_file_with_resume(receiver_options(&root), Some(events.clone()));
    if mode == WorkerMode::Complete {
        let received = result.unwrap();
        assert_eq!(received.receipt, Ok(()));
        assert_eq!(received.result.file_path, root.join("output/payload.bin"));
        assert_eq!(
            fs::read(received.result.file_path).unwrap(),
            vec![0x71; BYTES]
        );
        assert_eq!(fs::read_dir(root.join("cache/v1")).unwrap().count(), 0);
    } else {
        assert!(matches!(result, Err(ControlError::Core)));
        assert!(events.resumed_paused.load(Ordering::Relaxed));
        assert!(!root.join("output/payload.bin").exists());
    }
    assert_eq!(events.starts.load(Ordering::Relaxed), 2);
    let terminals = events.terminals.lock().unwrap();
    assert_eq!(terminals.len(), 2);
    assert_ne!(terminals[0].session_id, terminals[1].session_id);
    drop(terminals);
    assert_eq!(owner.fixture_usage(), (0, 0, 0));
}

fn child_command(root: &Path, test: &str, mode: WorkerMode) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            test.split_once("::").unwrap().1,
            "--ignored",
            "--test-threads=1",
            "--quiet",
        ])
        .env("SENDMER_WORKER_TEST_ROOT", root)
        .env("SENDMER_WORKER_TEST_MODE", mode.name())
        .env_remove("IROH_SECRET")
        .env_remove("SENDMER_DISABLE_RECOVERY_SNAPSHOT")
        .env_remove("RUST_LOG");
    command
}

fn spawn_receiver(root: &Path, mode: WorkerMode) -> Process {
    wait(root, "bootstrap");
    let bootstrap = Zeroizing::new(fs::read(root.join("bootstrap")).unwrap());
    fs::remove_file(root.join("bootstrap")).unwrap();
    let end = bootstrap.iter().position(|byte| *byte == b'\n').unwrap();
    let address: SocketAddr = std::str::from_utf8(&bootstrap[..end])
        .unwrap()
        .parse()
        .unwrap();
    assert!(address.ip().is_loopback());
    let mut receiver = Process(
        child_command(root, RECEIVER_TEST, mode)
            .env("SENDMER_WORKER_TEST_ADDRESS", address.to_string())
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    receiver
        .0
        .stdin
        .take()
        .unwrap()
        .write_all(&bootstrap[end + 1..])
        .unwrap();
    drop(bootstrap);
    receiver
}

fn signal(sender: &mut Process, signal: &str) {
    assert!(
        sender.0.try_wait().unwrap().is_none(),
        "sender must still be live"
    );
    assert!(
        Command::new("/bin/kill")
            .arg(signal)
            .arg(sender.0.id().to_string())
            .status()
            .unwrap()
            .success(),
        "failed to signal test-owned sender"
    );
}

fn wait_for_timeout(root: &Path) {
    let deadline = Instant::now() + WINDOW;
    loop {
        let trace = fs::read_to_string(root.join("receiver-trace")).unwrap_or_default();
        if trace.lines().any(|line| {
            line.contains("download operation failed")
                && line.contains("code=Timeout")
                && line.contains("phase=Transferring")
                && line.contains("retryable=true")
        }) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "actual receive idle timeout not observed"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

async fn actual_partial_cache(root: &Path) -> u64 {
    let hash = Hash::from_bytes(
        fs::read(root.join("root-hash"))
            .unwrap()
            .try_into()
            .unwrap(),
    );
    let entry = root.join("cache/v1").join(format!("1-{}", hash.to_hex()));
    assert!(entry.is_dir());
    let store = FsStore::load(entry).await.unwrap();
    let local = store
        .remote()
        .local(HashAndFormat {
            hash,
            format: BlobFormat::HashSeq,
        })
        .await
        .unwrap();
    assert!(!local.is_complete());
    let verified = local.local_bytes();
    assert!(verified >= MIN_PROGRESS / 2);
    store.shutdown().await.unwrap();
    verified
}

fn worker_scenario(mode: WorkerMode) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    fs::write(path.join("payload.bin"), vec![0x71; BYTES]).unwrap();
    fs::create_dir(path.join("output")).unwrap();
    fs::create_dir(path.join("sender-tmp")).unwrap();
    let mut sender = Process(
        child_command(path, SENDER_TEST, mode)
            .env("TMPDIR", path.join("sender-tmp"))
            .spawn()
            .unwrap(),
    );
    let mut receiver = spawn_receiver(path, mode);

    wait(path, "first-progress");
    signal(&mut sender, "-STOP");
    mark(path, "continue-progress");
    // Resume before the real cleanup, never fake an outcome or reopen proof.
    wait_for_timeout(path);
    signal(&mut sender, "-CONT");
    wait(path, "first-settled");
    assert!(!path.join("output/payload.bin").exists());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let first_verified = rt.block_on(actual_partial_cache(path));
    fs::write(path.join("first-verified"), first_verified.to_string()).unwrap();
    mark(path, "continue-first");

    if mode == WorkerMode::RevokeRunning {
        wait(path, "resumed-progress");
        assert!(!path.join("output/payload.bin").exists());
        mark(path, "revoke-sender");
        wait(path, "sender-revoked");
        wait(path, "sender-terminal");
        // Real Core has emitted Cancelled but the Worker has not joined.
        assert!(!path.join("sender-joined").exists());
        mark(path, "continue-resumed");
        mark(path, "continue-sender-join");
    }
    receiver.finish();
    sender.finish();
    assert!(path.join("sender-joined").is_file());
    assert_eq!(fs::read_dir(path.join("sender-tmp")).unwrap().count(), 0);
    if mode == WorkerMode::RevokeRunning {
        let retained = rt.block_on(actual_partial_cache(path));
        assert!(retained > first_verified);
        assert!(!path.join("output/payload.bin").exists());
    }
}

#[test]
fn real_production_worker_resumes_after_process_stall_and_joins() {
    worker_scenario(WorkerMode::Complete);
}

#[test]
fn real_production_worker_revokes_running_resume_and_joins() {
    worker_scenario(WorkerMode::RevokeRunning);
}
