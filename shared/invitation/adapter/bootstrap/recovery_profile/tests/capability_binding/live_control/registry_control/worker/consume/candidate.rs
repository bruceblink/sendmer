//! Native real CandidateWorker recovery. The parent owns both child
//! processes; only the test-owned sender is paused. The actual original
//! control socket and Worker survive the pause, and the receiver observes
//! a real Core timeout before the sender is continued for cleanup.
use super::*;
use iroh_blobs::{BlobFormat, Hash, HashAndFormat, protocol::GetRequest, store::fs::FsStore};
use std::{fs, fs::File, net::SocketAddr};

mod ranges;
#[cfg(windows)]
mod windows_pause;
mod wire_requests;

const MIN_PROGRESS: u64 = 512 * 1024;
const SENDER_TEST: &str = concat!(module_path!(), "::candidate_sender_process");
const RECEIVER_TEST: &str = concat!(module_path!(), "::candidate_receiver_process");

fn fixture_root() -> PathBuf {
    PathBuf::from(std::env::var_os("SENDMER_REGISTRY_WORKER_ROOT").unwrap())
}

fn child_command(root: &Path, name: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            name.split_once("::").unwrap().1,
            "--ignored",
            "--test-threads=1",
            "--quiet",
        ])
        .env("SENDMER_REGISTRY_WORKER_ROOT", root)
        .env_remove("IROH_SECRET")
        .env_remove("SENDMER_DISABLE_RECOVERY_SNAPSHOT")
        .env_remove("RUST_LOG");
    command
}

// Only synthetic bootstrap material is written to the private tempdir.
// The encrypted data Ticket still crosses exclusively on the real Wire.
fn publish_bootstrap(p: &RegisteredPublication, root: &Path) {
    let mut bootstrap = Zeroizing::new(Vec::new());
    writeln!(&mut *bootstrap, "{}", p.listener.local_addr().unwrap()).unwrap();
    bootstrap.extend_from_slice(&p.publisher.offer.0.fingerprint());
    bootstrap.extend_from_slice(p.code.expose().as_bytes());
    fs::write(root.join("bootstrap.tmp"), &*bootstrap).unwrap();
    drop(bootstrap);
    fs::rename(root.join("bootstrap.tmp"), root.join("bootstrap")).unwrap();
}

fn accept_sender_wire(p: &RegisteredPublication) -> CandidateWire<'_> {
    p.listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + WINDOW;
    loop {
        match p.listener.accept() {
            Ok((socket, _)) => {
                return p
                    .transport
                    .wire(socket, Instant::now(), p.deadline)
                    .unwrap();
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < deadline,
                    "no independent receiver connection"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("accept original candidate receiver: {error}"),
        }
    }
}

// Local observation of the original Worker, not a substitute for the
// actual grant or receipt verification. No sender terminal event may be
// emitted at these two intermediate boundaries.
fn assert_original_unsettled(
    p: &RegisteredPublication,
    sender: &WorkerLive<'_>,
    events: &SenderEvents,
) {
    sender.check_live().unwrap();
    assert_eq!(p.transport.usage(), (1, 0));
    assert_eq!(p.transport.shares(), 1);
    let events = events.0.lock().unwrap();
    assert!(events.iter().all(|event| !event.event.is_terminal()));
    drop(events);
}

#[test]
#[ignore = "child-only native CandidateWorker sender"]
fn candidate_sender_process() {
    let root = fixture_root();
    ranges::start_trace(&root);
    let p = RegisteredPublication::new(Duration::from_secs(90));
    publish_bootstrap(&p, &root);
    let wire = accept_sender_wire(&p);
    let events = Arc::new(SenderEvents::default());
    // A finite initial pace leaves sufficient real data after the first
    // progress marker. The external pause, not the rate, causes the timeout.
    let observer = ProviderRequestObserver::new();
    let mut sender = prepare_worker_sender_with_rate(
        &p,
        wire,
        root.join("directory"),
        Some(events.clone()),
        NonZeroU64::new(256 * 1024).unwrap(),
        Some(observer.clone()),
    )
    .unwrap();
    sender.check_live().unwrap();
    wait_marker(&root, "first-settled");
    wire_requests::write_snapshot(&root, "wire-first", &observer);
    wait_marker(&root, "cache-inspected");
    assert_original_unsettled(&p, &sender, &events);
    // The quiet boundary must finish before the peer can send its legal
    // request. This marker orders the test only; the signed grant is still
    // verified on the original control connection.
    mark(&root, "grant-ready");
    sender.grant_once().unwrap();
    registry_used(&p, &sender.owner);
    wait_marker(&root, "second-settled");
    wire_requests::write_snapshot(&root, "wire-second", &observer);
    assert_original_unsettled(&p, &sender, &events);
    let invalid = root.join("candidate-invalid-receipt").is_file();
    if invalid {
        super::super::receipt::settle_invalid_receipt(&p, &mut sender, &root);
    } else {
        super::super::receipt::settle_receipt(
            &p,
            &mut sender,
            &root,
            super::super::receipt::ReceiptMode::Complete,
        );
    }
    super::super::receipt::assert_single_terminal(&events, !invalid);
    // The receiver checks the live Wire after its actual send. Keep the
    // original control lease until that check has concluded in either mode.
    wait_marker(&root, "receipt-sent");
    sender.wire.boundary().unwrap();
    mark(&root, "settled");
    drop(sender);
    wire_requests::write_snapshot(&root, "wire-final", &observer);
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(p.transport.shares(), 0);
    assert_eq!(
        p.registry
            .admit_owned(&p.publication, ([91; 32], [91; 16]), Instant::now())
            .err(),
        Some(RegistryError::Lifecycle(
            crate::invitation::lifecycle::Error::Used
        ))
    );
    mark(&root, "sender-joined");
}

struct FirstProgress {
    events: Arc<SenderEvents>,
    root: PathBuf,
    paused: AtomicBool,
}

impl EventEmitter for FirstProgress {
    fn emit(&self, event: &TransferEventEnvelope) {
        self.events.emit(event);
        if let TransferEventData::Progress {
            processed, total, ..
        } = event.event
            && event.phase == TransferPhase::Transferring
            && processed >= MIN_PROGRESS
            && processed < total
            && !self.paused.swap(true, Ordering::AcqRel)
        {
            mark(&self.root, "first-progress");
            wait_marker(&self.root, "continue-progress");
        }
    }
}

fn receive(transport: &CandidateOwner, receiver: WorkerReceiver<'_>, root: &Path) {
    let share = transport.share().unwrap();
    let rt = runtime();
    let events = Arc::new(SenderEvents::default());
    fs::write(root.join("root-hash"), receiver.summary.payload_root_digest).unwrap();
    let gate = Arc::new(FirstProgress {
        events: events.clone(),
        root: root.to_owned(),
        paused: AtomicBool::new(false),
    });
    let evidenced = EvidencedReceiver::capture_with_emitter(
        receiver,
        &rt,
        root,
        &events,
        gate.clone(),
        super::MetadataProfile::WorkerCandidate,
    );
    assert!(gate.paused.load(Ordering::Acquire));
    // Assert the failed Core session, no output commit, unrelated-file
    // preservation and the retained cache before allowing any grant.
    assert_not_resumed(root, &events);
    assert_eq!(transport.usage(), (1, 0));
    assert_eq!(transport.shares(), 1);
    mark(root, "first-settled");
    wait_marker(root, "cache-inspected");
    wait_marker(root, "grant-ready");
    let granted = evidenced.authorize().unwrap();
    let (mut receiver, result) = granted.consume(&rt, events.clone()).unwrap();
    assert_completed(root, &events, &result);
    // The two actual terminal events belong to distinct Core sessions;
    // all preceding progress and lifecycle events must belong to one of
    // those same sessions, never a silently introduced third attempt.
    {
        let events = events.0.lock().unwrap();
        let terminals: Vec<_> = events
            .iter()
            .filter(|event| event.event.is_terminal())
            .collect();
        assert_eq!(terminals.len(), 2);
        assert!(
            events
                .iter()
                .all(|event| event.session_id == terminals[0].session_id
                    || event.session_id == terminals[1].session_id)
        );
        drop(events);
    }
    mark(root, "second-settled");
    let invalid = root.join("candidate-invalid-receipt").is_file();
    receipt::send(&mut receiver, root, invalid);
    mark(root, "receipt-sent");
    wait_marker(root, "settled");
    // Sender-side receipt rejection must not undo the committed second Core
    // result or introduce a further receiver terminal event.
    assert_completed(root, &events, &result);
    assert_eq!(transport.usage(), (1, 0));
    assert_eq!(transport.shares(), 1);
    drop(share);
    drop(receiver);
}

#[test]
#[ignore = "child-only native CandidateWorker receiver"]
fn candidate_receiver_process() {
    let root = fixture_root();
    // Existing sanitized Core failure record precedes endpoint cleanup.
    // Release the sender only after that actual error, not a fake timer.
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter("sendmer::core::receiver::entry=error")
        .without_time()
        .with_ansi(false)
        .with_writer(File::create(root.join("receiver-trace")).unwrap())
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();
    with_worker_receiver(receive);
}

fn spawn_receiver(root: &Path) -> Process {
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
            .env("SENDMER_REGISTRY_WORKER_ADDRESS", address.to_string())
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

#[cfg(unix)]
fn signal(sender: &mut Process, signal: &str) {
    assert!(
        sender.0.try_wait().unwrap().is_none(),
        "test-owned sender exited"
    );
    assert!(
        Command::new("/bin/kill")
            .arg(signal)
            .arg(sender.0.id().to_string())
            .status()
            .unwrap()
            .success()
    );
}

fn wait_for_timeout(receiver: &mut Process, root: &Path) {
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
            receiver.0.try_wait().unwrap().is_none(),
            "receiver exited before timeout"
        );
        assert!(
            Instant::now() < deadline,
            "actual directory timeout not observed"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

async fn inspect_partial_cache(root: &Path) -> ranges::ResumeRanges {
    let hash = Hash::from_bytes(
        fs::read(root.join("root-hash"))
            .unwrap()
            .try_into()
            .unwrap(),
    );
    let entry = root.join("cache/v1").join(format!("1-{}", hash.to_hex()));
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
    assert!(verified >= MIN_PROGRESS / 2 && verified < PAYLOAD as u64);
    let missing = local.missing();
    assert_eq!(missing.hash, hash);
    assert_ne!(missing, GetRequest::all(hash));
    let observation = ranges::ResumeRanges::from_cache(root, &store, &missing).await;
    store.shutdown().await.unwrap();
    eprintln!("directory candidate partial cache verified={verified}");
    observation
}

#[cfg(unix)]
#[test]
fn registry_worker_real_directory_timeout_consumes_original_signed_grant_posix() {
    exercise_candidate(false);
}

#[cfg(unix)]
#[test]
fn registry_worker_real_directory_timeout_rejects_invalid_receipt_posix() {
    exercise_candidate(true);
}

#[cfg(windows)]
#[test]
fn registry_worker_real_directory_timeout_consumes_original_signed_grant_windows() {
    exercise_candidate(false);
}

#[cfg(windows)]
#[test]
fn registry_worker_real_directory_timeout_rejects_invalid_receipt_windows() {
    exercise_candidate(true);
}

fn exercise_candidate(invalid: bool) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    if invalid {
        mark(path, "candidate-invalid-receipt");
    }
    fs::create_dir_all(path.join("directory/nested")).unwrap();
    fs::write(path.join("directory/first.bin"), b"two").unwrap();
    fs::write(
        path.join("directory/nested/second.bin"),
        vec![0x63; PAYLOAD],
    )
    .unwrap();
    fs::create_dir(path.join("output")).unwrap();
    fs::write(path.join("output/keep.txt"), b"unrelated").unwrap();
    fs::create_dir(path.join("sender-tmp")).unwrap();
    let mut sender = Process(
        child_command(path, SENDER_TEST)
            .env("TMPDIR", path.join("sender-tmp"))
            .env("TMP", path.join("sender-tmp"))
            .env("TEMP", path.join("sender-tmp"))
            .spawn()
            .unwrap(),
    );
    sender.wait_marker(path, "bootstrap");
    let mut receiver = spawn_receiver(path);
    receiver.wait_marker(path, "first-progress");
    #[cfg(unix)]
    signal(&mut sender, "-STOP");
    #[cfg(windows)]
    let pause = windows_pause::Pause::attach(&mut sender, path);
    mark(path, "continue-progress");
    wait_for_timeout(&mut receiver, path);
    #[cfg(unix)]
    signal(&mut sender, "-CONT");
    #[cfg(windows)]
    pause.resume();
    receiver.wait_marker(path, "first-settled");
    assert!(!path.join("output/directory").exists());
    let ranges = runtime().block_on(inspect_partial_cache(path));
    mark(path, "cache-inspected");
    receiver.finish();
    sender.finish();
    ranges.assert_after(path);
    assert!(path.join("sender-joined").is_file());
    assert_eq!(fs::read_dir(path.join("sender-tmp")).unwrap().count(), 0);
    assert_eq!(
        fs::read(path.join("output/directory/nested/second.bin")).unwrap(),
        vec![0x63; PAYLOAD]
    );
    assert_eq!(
        fs::read(path.join("output/directory/first.bin")).unwrap(),
        b"two"
    );
    assert_eq!(
        fs::read(path.join("output/keep.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(fs::read_dir(path.join("cache/v1")).unwrap().count(), 0);
}

#[test]
fn metadata_attempts_are_scoped_to_the_fixture() {
    assert_eq!(super::MetadataProfile::CountedProvider.attempts(), 1);
    assert_eq!(
        super::MetadataProfile::WorkerCandidate.attempts(),
        super::ReceiveRetryPolicy::default().size_fetch_retry_limit
    );
}
