//! Real original Worker/Registry/SMI4 owner composition. No Core retry.
use super::*;
use crate::invitation::control::recovery_candidate::CandidateWorker;
use sendmer::{
    AddrInfoOptions, AppHandle, EventEmitter, ProviderRequestObserver, ReceiveCacheOptions,
    ReceiveDirectoryExpectation, ReceiveOptions, RelayModeOption, SendOptions, TransferEventData,
    TransferEventEnvelope, TransferPhase,
};
use std::{
    io::{Read, Write},
    num::NonZeroU64,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
use zeroize::Zeroizing;

const WINDOW: Duration = Duration::from_secs(45);
const PAYLOAD: usize = 4 * 1024 * 1024 + 13;

struct WorkerLive<'a> {
    // Drop and join the original Worker before giving up its Session/Wire.
    worker: CandidateWorker<'a>,
    owner: SessionOwner<'a>,
    wire: CandidateWire<'a>,
    negotiated: SenderNegotiated<'a>,
}

impl WorkerLive<'_> {
    fn check_live(&self) -> Result<(), ControlError> {
        self.owner.check(&self.negotiated.attempt.context)?;
        self.wire.boundary()?;
        self.worker.check_live()?;
        self.owner.check(&self.negotiated.attempt.context)
    }

    fn await_slot(&self) -> Result<(), ControlError> {
        self.check_live()?;
        self.wire.await_worker_slot(&self.worker)?;
        // Capacity alone cannot authorize the session. Registry-only revoke
        // during a real slot wait must still prevent a positive result.
        self.check_live()
    }

    fn settle(mut self) -> Result<(), ControlError> {
        let result = self.worker.settle();
        // Lease and original control connection remain owned through join,
        // including the failure path; only the subsequent Drop returns them.
        assert_eq!(self.owner.original.transport.shares(), 1);
        assert_eq!(self.owner.original.transport.usage(), (1, 0));
        result
    }
}

fn prepare_worker_sender<'a>(
    p: &'a RegisteredPublication,
    wire: CandidateWire<'a>,
    path: PathBuf,
    events: AppHandle,
) -> Result<WorkerLive<'a>, ControlError> {
    prepare_worker_sender_with_rate(
        p,
        wire,
        path,
        events,
        NonZeroU64::new(64 * 1024).unwrap(),
        None,
    )
}

fn prepare_worker_sender_with_rate<'a>(
    p: &'a RegisteredPublication,
    mut wire: CandidateWire<'a>,
    path: PathBuf,
    events: AppHandle,
    rate: NonZeroU64,
    provider_request_observer: Option<ProviderRequestObserver>,
) -> Result<WorkerLive<'a>, ControlError> {
    let (auth, mut owner) = authenticate_registered_session(p, &mut wire)?;
    let options = SendOptions {
        relay_mode: RelayModeOption::Disabled,
        ticket_type: AddrInfoOptions::Addresses,
        magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
        max_total_size_bytes: NonZeroU64::new((PAYLOAD + 3) as u64),
        max_import_memory_bytes: NonZeroU64::new((PAYLOAD * 2) as u64),
        max_upload_rate_bytes_per_sec: Some(rate),
        max_files: NonZeroU64::new(2),
        provider_request_observer,
        ..Default::default()
    };
    let (worker, summary) =
        wire.prepare_worker(path, options, events, || owner.check(&owner.context))?;
    let delivery = send_directory_from(
        auth,
        &mut wire,
        summary,
        true,
        |context, step| owner.transition(context, step),
        |wire| wire.issue_worker_ticket(&worker),
    )?;
    owner.check(&delivery.attempt.context)?;
    let offered = delivery.offer(true)?;
    wire.send(Kind::CapabilityOffer, &offered.record)?;
    owner.check(&offered.delivery.attempt.context)?;
    let reply = wire.receive::<RECORD_BYTES>(Kind::CapabilityReply)?;
    let negotiated = offered.accept(&reply)?.ok_or(ControlError::State)?;
    owner.check(&negotiated.attempt.context)?;
    wire.boundary()?;
    worker.check_live()?;
    Ok(WorkerLive {
        worker,
        owner,
        wire,
        negotiated,
    })
}

struct WorkerReceiver<'a> {
    live: LiveReceiver<'a>,
    ticket: Zeroizing<String>,
    summary: DirectorySummary,
}

fn prepare_worker_receiver<'a>(
    pin: &[u8; 32],
    code: &ShortCode,
    transport: &'a CandidateOwner,
    mut wire: CandidateWire<'a>,
) -> Result<WorkerReceiver<'a>, ControlError> {
    let ksf = transport.ksf()?;
    let auth = receiver_handshake_at(&mut wire, pin, code, wall_ms())?;
    wire.authenticated()?;
    drop(ksf);
    let mut received = None;
    let delivery = receive_directory_with_summary(
        auth,
        &mut wire,
        true,
        (PAYLOAD + 3) as u64,
        |bytes, summary| {
            let text = std::str::from_utf8(bytes).map_err(|_| Error::PayloadSize)?;
            let root = sendmer::ticket_root_hash(text).map_err(|_| Error::PayloadSize)?;
            received = Some((Zeroizing::new(text.to_owned()), summary));
            Ok(root)
        },
    )?;
    let (ticket, summary) = received.ok_or(ControlError::State)?;
    let live = ReceiverReady { delivery, wire }
        .negotiate(true)?
        .ok_or(ControlError::State)?;
    Ok(WorkerReceiver {
        live,
        ticket,
        summary,
    })
}

#[derive(Default)]
struct SenderEvents(Mutex<Vec<TransferEventEnvelope>>);

impl EventEmitter for SenderEvents {
    fn emit(&self, event: &TransferEventEnvelope) {
        self.0.lock().unwrap().push(event.clone());
    }
}

impl SenderEvents {
    fn assert_cancelled(&self) {
        let events = self.0.lock().unwrap();
        let terminals: Vec<_> = events
            .iter()
            .filter(|event| event.event.is_terminal())
            .collect();
        assert_eq!(terminals.len(), 1);
        assert!(matches!(terminals[0].event, TransferEventData::Cancelled));
        assert!(
            events
                .iter()
                .all(|event| event.session_id == terminals[0].session_id)
        );
        drop(events);
    }
}

struct ProgressGate {
    observed: AtomicBool,
    root: PathBuf,
    cancel: tokio::sync::watch::Sender<bool>,
}

impl EventEmitter for ProgressGate {
    fn emit(&self, event: &TransferEventEnvelope) {
        if let TransferEventData::Progress {
            processed, total, ..
        } = event.event
            && event.phase == TransferPhase::Transferring
            && processed >= 128 * 1024
            && processed < total
            && !self.observed.swap(true, Ordering::AcqRel)
        {
            mark(&self.root, "partial");
            wait_marker(&self.root, "cancel");
            self.cancel.send_replace(true);
        }
    }
}

fn mark(root: &Path, marker: &str) {
    std::fs::write(root.join(marker), []).unwrap();
}

fn wait_marker(root: &Path, marker: &str) {
    let deadline = Instant::now() + WINDOW;
    while !root.join(marker).is_file() {
        assert!(
            Instant::now() < deadline,
            "missing worker barrier: {marker}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

// A real independent Core endpoint has its own process-local identity.
// Only the control address, trusted pin and short code cross stdin/env.
// The actual data Ticket is delivered exclusively via the original Wire.
struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Process {
    fn spawn(p: &RegisteredPublication, root: &Path) -> Self {
        Self::spawn_named(p, root, "registry_worker_receiver_process")
    }

    fn spawn_named(p: &RegisteredPublication, root: &Path, test: &str) -> Self {
        let name = format!("{}::{test}", module_path!());
        let name = name.split_once("::").unwrap().1;
        let mut child = Self(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name, "--ignored", "--test-threads=1", "--quiet"])
                .env_remove("IROH_SECRET")
                .env(
                    "SENDMER_REGISTRY_WORKER_ADDRESS",
                    p.listener.local_addr().unwrap().to_string(),
                )
                .env("SENDMER_REGISTRY_WORKER_ROOT", root)
                .stdin(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut stdin = child.0.stdin.take().unwrap();
        stdin.write_all(&p.publisher.offer.0.fingerprint()).unwrap();
        stdin.write_all(p.code.expose().as_bytes()).unwrap();
        drop(stdin);
        child
    }

    fn wait_marker(&mut self, root: &Path, marker: &str) {
        let deadline = Instant::now() + WINDOW;
        while !root.join(marker).is_file() {
            assert!(
                self.0.try_wait().unwrap().is_none(),
                "receiver exited before {marker}"
            );
            assert!(
                Instant::now() < deadline,
                "missing independent receiver barrier: {marker}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn finish(&mut self) {
        let deadline = Instant::now() + WINDOW;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert!(status.success(), "independent directory receiver failed");
                return;
            }
            assert!(
                Instant::now() < deadline,
                "independent directory receiver did not settle"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
#[ignore = "child-only independent Core identity fixture"]
fn registry_worker_receiver_process() {
    run_worker_receiver(|transport, receiver, root| {
        child_receive(transport, receiver, root, |_| {})
    });
}

fn run_worker_receiver(exercise: impl FnOnce(&CandidateOwner, &mut WorkerReceiver<'_>, &Path)) {
    with_worker_receiver(|transport, mut receiver, root| {
        exercise(transport, &mut receiver, root);
        wait_marker(root, "settled");
        assert_eq!(transport.shares(), 0);
        assert_eq!(transport.usage(), (1, 0));
        drop(receiver);
        assert_eq!(transport.usage(), (0, 0));
        assert_eq!(std::fs::read_dir(root.join("output")).unwrap().count(), 0);
    });
}

fn with_worker_receiver(exercise: impl FnOnce(&CandidateOwner, WorkerReceiver<'_>, &Path)) {
    let address: std::net::SocketAddr = std::env::var("SENDMER_REGISTRY_WORKER_ADDRESS")
        .unwrap()
        .parse()
        .unwrap();
    assert!(address.ip().is_loopback());
    let root = PathBuf::from(std::env::var_os("SENDMER_REGISTRY_WORKER_ROOT").unwrap());
    let mut input = Zeroizing::new(Vec::new());
    std::io::stdin().take(289).read_to_end(&mut input).unwrap();
    assert!((33..=288).contains(&input.len()));
    let pin: [u8; 32] = input[..32].try_into().unwrap();
    let code = ShortCode::parse(std::str::from_utf8(&input[32..]).unwrap()).unwrap();
    drop(input);
    let transport = CandidateOwner::default();
    let start = Instant::now();
    let socket = TcpStream::connect_timeout(&address, Duration::from_secs(10)).unwrap();
    let wire = transport
        .wire(socket, start, start + Duration::from_secs(90))
        .unwrap();
    let receiver = prepare_worker_receiver(&pin, &code, &transport, wire).unwrap();
    exercise(&transport, receiver, &root);
    assert_eq!(transport.usage(), (0, 0));
    assert_eq!(transport.shares(), 0);
}

fn child_receive(
    transport: &CandidateOwner,
    receiver: &mut WorkerReceiver<'_>,
    root: &Path,
    before_busy: impl FnOnce(&mut LiveReceiver<'_>),
) {
    let summary = receiver.summary;
    assert_eq!(summary.file_count, 2);
    assert_eq!(summary.total_size_bytes, (PAYLOAD + 3) as u64);
    let expected = ReceiveDirectoryExpectation {
        root_hash: summary.payload_root_digest,
        entry_count: summary.entry_count,
        file_count: summary.file_count,
        total_size_bytes: summary.total_size_bytes,
        manifest_bytes: summary.manifest_bytes,
        manifest_digest: summary.manifest_digest,
    };
    let options = ReceiveOptions {
        output_dir: Some(root.join("output")),
        receive_cache: Some(ReceiveCacheOptions::new(root.join("cache"))),
        relay_mode: RelayModeOption::Disabled,
        magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
        ..Default::default()
    };
    let (cancel, signal) = tokio::sync::watch::channel(false);
    let gate = Arc::new(ProgressGate {
        observed: AtomicBool::new(false),
        root: root.to_owned(),
        cancel,
    });
    let ticket = &receiver.ticket;
    std::thread::scope(|scope| {
        let transfer = scope.spawn(move || {
            let _lease = transport.share().unwrap();
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(sendmer::receive_expected_directory_recoverable(
                ticket,
                options,
                expected,
                Some(gate),
                Some(signal),
            ))
        });
        let deadline = Instant::now() + WINDOW;
        while !root.join("partial").is_file() {
            if transfer.is_finished() {
                let (result, evidence) = transfer.join().expect("actual directory receive worker");
                panic!(
                    "actual directory receive ended before partial progress: {result:?}, evidence={}",
                    evidence.is_some()
                );
            }
            assert!(Instant::now() < deadline, "no actual partial progress");
            std::thread::sleep(Duration::from_millis(10));
        }
        before_busy(&mut receiver.live);
        wait_marker(root, "busy");
        assert_eq!(transport.usage(), (1, 0));
        assert_eq!(transport.shares(), 1);
        assert_eq!(receiver.live.wire.boundary(), Ok(()));
        mark(root, "confirmed");
        let (result, evidence) = transfer.join().unwrap();
        assert!(result.is_err(), "cancelled directory must not commit");
        assert!(
            evidence.is_none(),
            "a user cancellation must not authorize recovery"
        );
    });
}

fn wait_busy(busy: &AtomicBool) {
    let deadline = Instant::now() + WINDOW;
    while !busy.load(Ordering::Acquire) {
        assert!(
            Instant::now() < deadline,
            "original provider slot was not observed busy"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[derive(Clone, Copy)]
enum Action {
    Release,
    RegistryRevoke,
    Revoke,
}

fn exercise_slot(
    p: &RegisteredPublication,
    sender: WorkerLive<'_>,
    receiver: &mut Process,
    root: &Path,
    action: Action,
) {
    let busy = sender.worker.busy_signal();
    let (result_tx, result_rx) = mpsc::sync_channel(1);
    receiver.wait_marker(root, "partial");
    std::thread::scope(|scope| {
        let wait = scope.spawn(move || {
            let result = sender.await_slot();
            result_tx.send(result).unwrap();
            sender.settle().unwrap();
        });
        wait_busy(&busy);
        assert_eq!(p.transport.usage(), (1, 0));
        assert_eq!(p.transport.shares(), 1);
        assert!(matches!(
            result_rx.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        mark(root, "busy");
        receiver.wait_marker(root, "confirmed");
        match action {
            Action::Release => {}
            Action::RegistryRevoke => {
                p.registry
                    .revoke_owned(&p.publication, Instant::now())
                    .unwrap();
                // No transport stop; a still occupied slot cannot authorize.
                assert!(matches!(
                    result_rx.try_recv(),
                    Err(mpsc::TryRecvError::Empty)
                ));
            }
            Action::Revoke => p.revoke().unwrap(),
        }
        mark(root, "cancel");
        let result = result_rx
            .recv_timeout(WINDOW)
            .expect("bounded original provider wait");
        match action {
            Action::Release => assert_eq!(result, Ok(())),
            Action::RegistryRevoke => assert_eq!(
                result,
                Err(ControlError::Admission(AdmissionError::Revoked))
            ),
            Action::Revoke => assert_eq!(result, Err(ControlError::Revoked)),
        }
        wait.join().unwrap();
    });
    mark(root, "settled");
    receiver.finish();
}

fn accept_worker<'a>(p: &'a RegisteredPublication, receiver: &mut Process) -> CandidateWire<'a> {
    p.listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + WINDOW;
    loop {
        assert!(
            receiver.0.try_wait().unwrap().is_none(),
            "receiver exited before connection"
        );
        assert!(
            Instant::now() < deadline,
            "no independent receiver connection"
        );
        match p.listener.accept() {
            Ok((socket, _)) => {
                return p
                    .transport
                    .wire(socket, Instant::now(), p.deadline)
                    .unwrap();
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(error) => panic!("accept independent receiver: {error}"),
        }
    }
}

fn scenario(action: Action) {
    let p = RegisteredPublication::new(Duration::from_secs(90));
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("directory");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    std::fs::write(source.join("one.bin"), vec![0x63; PAYLOAD]).unwrap();
    std::fs::write(source.join("two.bin"), b"two").unwrap();
    let events = Arc::new(SenderEvents::default());
    let mut receiver = Process::spawn(&p, root.path());
    let sw = accept_worker(&p, &mut receiver);
    let sender = prepare_worker_sender(&p, sw, source, Some(events.clone())).unwrap();
    assert_eq!(sender.check_live(), Ok(()));
    exercise_slot(&p, sender, &mut receiver, root.path(), action);
    events.assert_cancelled();
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(p.transport.shares(), 0);
    assert_eq!(
        std::fs::read_dir(root.path().join("output"))
            .unwrap()
            .count(),
        0
    );
    let terminal = match action {
        Action::Release => crate::invitation::lifecycle::Error::Used,
        Action::RegistryRevoke | Action::Revoke => crate::invitation::lifecycle::Error::Revoked,
    };
    assert_eq!(
        p.registry
            .admit_owned(&p.publication, ([91; 32], [91; 16]), Instant::now())
            .err(),
        Some(RegistryError::Lifecycle(terminal))
    );
}

#[test]
fn registry_worker_waits_for_actual_directory_provider_slot_release() {
    scenario(Action::Release);
}

#[test]
fn registry_worker_registry_only_revocation_cannot_accept_slot_release() {
    scenario(Action::RegistryRevoke);
}

#[test]
fn registry_worker_revoke_stops_original_slot_wait_and_settles() {
    scenario(Action::Revoke);
}

mod grant;
mod receipt;
// The instrumented provider needs root-only iroh test dependencies.
// The independent adapter still tests the original actual Worker grant.
#[cfg(feature = "cli")]
mod consume;
