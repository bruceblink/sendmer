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
const SENDER_TEST: &str = concat!(module_path!(), "::production_sender_process");
const RECEIVER_TEST: &str = concat!(module_path!(), "::production_receiver_process");

fn fixture_root() -> PathBuf {
    PathBuf::from(std::env::var_os("SENDMER_WORKER_TEST_ROOT").unwrap())
}

struct SenderEvents {
    owner: Arc<ControlOwner>,
    starts: AtomicUsize,
    completed: AtomicUsize,
}

impl EventEmitter for SenderEvents {
    fn emit(&self, event: &TransferEventEnvelope) {
        if matches!(event.event, TransferEventData::Started) {
            self.starts.fetch_add(1, Ordering::Relaxed);
        }
        if event.event.is_terminal() {
            assert!(matches!(event.event, TransferEventData::Completed));
            // Completion is emitted by actual Core cleanup, before the
            // adapter's Worker.join returns and before either lease drops.
            assert_eq!(self.owner.fixture_usage(), (1, 0, 1));
            self.completed.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[test]
#[ignore = "child-only production invitation sender"]
fn production_sender_process() {
    let root = fixture_root();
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
        starts: AtomicUsize::new(0),
        completed: AtomicUsize::new(0),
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
    reservation.deliver_with_resume().unwrap();
    assert_eq!(events.starts.load(Ordering::Relaxed), 1);
    assert_eq!(events.completed.load(Ordering::Relaxed), 1);
    assert_eq!(owner.fixture_usage(), (0, 0, 0));
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(AdmissionError::Used))
    );
    mark(&root, "sender-joined");
}

struct ReceiverEvents {
    root: PathBuf,
    starts: AtomicUsize,
    paused: AtomicBool,
    terminals: Mutex<Vec<TransferEventEnvelope>>,
}

impl EventEmitter for ReceiverEvents {
    fn emit(&self, event: &TransferEventEnvelope) {
        if matches!(event.event, TransferEventData::Started) {
            self.starts.fetch_add(1, Ordering::Relaxed);
        }
        // Telemetry schedules the external fault, but does not prove recovery.
        if self.starts.load(Ordering::Relaxed) == 1
            && let TransferEventData::Progress {
                processed, total, ..
            } = event.event
            && processed >= MIN_PROGRESS
            && processed < total
            && !self.paused.swap(true, Ordering::Relaxed)
        {
            mark(&self.root, "first-progress");
            wait(&self.root, "continue-progress");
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
            assert!(matches!(event.event, TransferEventData::Completed));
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
        starts: AtomicUsize::new(0),
        paused: AtomicBool::new(false),
        terminals: Mutex::new(Vec::new()),
    });
    let received = reservation
        .receive_file_with_resume(receiver_options(&root), Some(events.clone()))
        .unwrap();
    assert_eq!(received.receipt, Ok(()));
    assert_eq!(received.result.file_path, root.join("output/payload.bin"));
    assert_eq!(
        fs::read(received.result.file_path).unwrap(),
        vec![0x71; BYTES]
    );
    assert_eq!(fs::read_dir(root.join("cache/v1")).unwrap().count(), 0);
    assert_eq!(events.starts.load(Ordering::Relaxed), 2);
    let terminals = events.terminals.lock().unwrap();
    assert_eq!(terminals.len(), 2);
    assert_ne!(terminals[0].session_id, terminals[1].session_id);
    drop(terminals);
    assert_eq!(owner.fixture_usage(), (0, 0, 0));
}

fn child_command(root: &Path, test: &str) -> Command {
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
        .env_remove("IROH_SECRET")
        .env_remove("SENDMER_DISABLE_RECOVERY_SNAPSHOT")
        .env_remove("RUST_LOG");
    command
}

fn spawn_receiver(root: &Path) -> Process {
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
        child_command(root, RECEIVER_TEST)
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

async fn actual_partial_cache(root: &Path) {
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
    assert!(local.local_bytes() >= MIN_PROGRESS / 2);
    store.shutdown().await.unwrap();
}

#[test]
fn real_production_worker_resumes_after_process_stall_and_joins() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    fs::write(path.join("payload.bin"), vec![0x71; BYTES]).unwrap();
    fs::create_dir(path.join("output")).unwrap();
    fs::create_dir(path.join("sender-tmp")).unwrap();
    let mut sender = Process(
        child_command(path, SENDER_TEST)
            .env("TMPDIR", path.join("sender-tmp"))
            .spawn()
            .unwrap(),
    );
    let mut receiver = spawn_receiver(path);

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
    rt.block_on(actual_partial_cache(path));
    mark(path, "continue-first");

    receiver.finish();
    sender.finish();
    assert!(path.join("sender-joined").is_file());
    assert_eq!(fs::read_dir(path.join("sender-tmp")).unwrap().count(), 0);
}
