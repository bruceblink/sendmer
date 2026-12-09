//! Isolated same-invitation, same-process receive retry with one in-memory
//! Ticket. An authenticated, single-use resume grant precedes the second call.
use super::{CORE_TIMEOUT, Config, Fault, Fixture, PARTIAL_PROGRESS, Wire, io_error, runtime};
use iroh_blobs::{HashAndFormat, protocol::GetRequest, store::fs::FsStore};
use sendmer::{
    EventEmitter, ReceiveLimits, ReceiveResult, Role, TransferErrorCode, TransferEventData,
    TransferEventEnvelope, TransferEventStreamValidator, TransferSessionId,
};
use std::future::{Future, pending};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;

#[derive(Default)]
struct AttemptState {
    validator: TransferEventStreamValidator,
    id: Option<TransferSessionId>,
    local_cancel: bool,
    resumed_progress: bool,
    terminal: Option<TransferEventData>,
    invalid: bool,
}

struct AttemptProbe {
    request_cancel: bool,
    observe_progress: Option<(PathBuf, u64)>,
    cancel: watch::Sender<bool>,
    state: Mutex<AttemptState>,
}

impl AttemptProbe {
    fn new(request_cancel: bool) -> Self {
        let (cancel, _) = watch::channel(false);
        Self {
            request_cancel,
            observe_progress: None,
            cancel,
            state: Mutex::new(AttemptState::default()),
        }
    }

    fn observe_resumed_progress(mut self, root: &Path, verified: u64) -> Self {
        // Receiver progress includes the already-downloaded collection.
        // Require actual additional progress beyond the reopened cache.
        self.observe_progress = Some((root.to_owned(), verified + 128 * 1024));
        self
    }

    fn validated_terminal(&self) -> Result<(TransferSessionId, TransferEventData), Fault> {
        let state = self.state.lock().map_err(|_| Fault::Evidence)?;
        if state.invalid
            || !state.validator.is_terminal()
            || state.validator.is_rejected()
            || state.local_cancel != self.request_cancel
        {
            return Err(Fault::Evidence);
        }
        Ok((
            state.id.clone().ok_or(Fault::Evidence)?,
            state.terminal.clone().ok_or(Fault::Evidence)?,
        ))
    }

    fn terminal(&self, expected: TransferEventData) -> Result<TransferSessionId, Fault> {
        let (id, terminal) = self.validated_terminal()?;
        if terminal != expected {
            return Err(Fault::Evidence);
        }
        Ok(id)
    }
}

impl EventEmitter for AttemptProbe {
    fn emit(&self, event: &TransferEventEnvelope) {
        let mut state = self.state.lock().unwrap();
        if event.role != Role::Receiver || state.validator.accept(event).is_err() {
            state.invalid = true;
            return;
        }
        if state.id.is_none() {
            state.id = Some(event.session_id.clone());
        }
        if event.event.is_terminal() {
            state.terminal = Some(event.event.clone());
        }
        if self.request_cancel
            && !state.local_cancel
            && matches!(&event.event, TransferEventData::Progress { processed, total, .. }
                if *processed >= PARTIAL_PROGRESS && processed < total)
        {
            state.local_cancel = true;
            self.cancel.send_replace(true);
        }
        if let Some((root, minimum)) = &self.observe_progress
            && !state.resumed_progress
            && matches!(&event.event, TransferEventData::Progress { processed, total, .. }
                if processed >= minimum && processed < total)
        {
            state.resumed_progress = true;
            drop(state);
            // Only an observation marker, never a cancellation command.
            std::fs::write(root.join("resumed-progress"), b"partial\n")
                .expect("write actual second-attempt progress");
        }
    }
}

// Only one owner observes the original control socket; no concurrent frame
// reads/writes run while the second Core receive is outstanding. The monitor
// is a future in the same select, not a detached worker.
async fn control_fault(wire: Option<&Wire>) -> Fault {
    let Some(wire) = wire else {
        return pending().await;
    };
    loop {
        if let Err(error) = wire.resume_boundary() {
            return error;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn settle_with_control<F: Future>(
    transfer: F,
    cancel: &watch::Sender<bool>,
    deadline: Instant,
    wire: Option<&Wire>,
) -> (F::Output, Option<Fault>) {
    tokio::pin!(transfer);
    let reason = tokio::select! {
        biased;
        result = &mut transfer => return (result, None),
        _ = tokio::time::sleep_until(deadline.into()) => Fault::Timeout,
        reason = control_fault(wire) => reason,
    };
    // Request cooperative cancellation and preserve the actual result.
    // Cleanup or an already-committed export may win over this signal.
    cancel.send_replace(true);
    (transfer.await, Some(reason))
}

struct AttemptOutcome {
    result: Result<ReceiveResult, Fault>,
    interruption: Option<Fault>,
}

async fn attempt(
    config: &Config,
    ticket: &str,
    limits: ReceiveLimits,
    deadline: Instant,
    probe: Arc<AttemptProbe>,
    wire: Option<&Wire>,
) -> AttemptOutcome {
    if Instant::now() >= deadline {
        return AttemptOutcome {
            result: Err(Fault::Timeout),
            interruption: Some(Fault::Timeout),
        };
    }
    let transfer = sendmer::receive_with_limits_and_cancellation(
        ticket.to_owned(),
        config.receive_options(),
        limits,
        Some(probe.clone()),
        Some(probe.cancel.subscribe()),
    );
    let (result, interruption) = settle_with_control(transfer, &probe.cancel, deadline, wire).await;
    let result = result.map_err(|_| {
        let state = probe.state.lock().unwrap();
        if state.terminal == Some(TransferEventData::Cancelled) {
            Fault::Cancelled
        } else {
            Fault::Core
        }
    });
    AttemptOutcome {
        result,
        interruption,
    }
}

async fn inspect_partial(config: &Config, transfer: HashAndFormat) -> Result<u64, Fault> {
    if std::fs::read_dir(config.output())
        .map_err(io_error)?
        .count()
        != 0
    {
        return Err(Fault::Evidence);
    }
    let entry = config
        .cache()
        .join("v1")
        .join(format!("1-{}", transfer.hash.to_hex()));
    if !entry.join("manifest.json").is_file() || !entry.join("blobs.db").is_file() {
        return Err(Fault::Evidence);
    }
    let report = sendmer::prune_receive_cache(config.cache())
        .await
        .map_err(|_| Fault::Core)?;
    if report.retained_entries != 1 || report.active_entries != 0 {
        return Err(Fault::Evidence);
    }
    let store = FsStore::load(&entry).await.map_err(|_| Fault::Core)?;
    let local = store.remote().local(transfer).await;
    // Always close the inspection store before the next Core attempt.
    store.shutdown().await.map_err(|_| Fault::Core)?;
    let local = local.map_err(|_| Fault::Core)?;
    let verified = local.local_bytes();
    if local.is_complete()
        || verified < PARTIAL_PROGRESS / 2
        || local.missing() == GetRequest::all(transfer.hash)
    {
        return Err(Fault::Evidence);
    }
    Ok(verified)
}

fn write_ready(config: &Config, verified: u64) -> Result<(), Fault> {
    let temp = config.root.join("resume-ready.tmp");
    std::fs::write(&temp, format!("{verified}\n")).map_err(io_error)?;
    std::fs::rename(temp, config.root.join("resume-ready")).map_err(io_error)
}

fn wait_release(root: &Path, deadline: Instant) -> Result<(), Fault> {
    wait_marker(root, "resume-release", deadline)
}

pub(super) fn wait_marker(root: &Path, marker: &str, deadline: Instant) -> Result<(), Fault> {
    while !root.join(marker).is_file() {
        if Instant::now() >= deadline {
            return Err(Fault::Timeout);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

// The one borrowed, already-decoded Ticket and the original Wire remain in
// receiver_protocol's scope for both sequential Core attempts. No replacement
// invitation, provider handle or authenticated control exchange is created.
pub(super) fn receive(
    config: &Config,
    wire: &mut Wire,
    ticket: &str,
    transfer: HashAndFormat,
    limits: ReceiveLimits,
    authorize: impl FnOnce(&mut Wire) -> Result<(), Fault>,
) -> Result<(), Fault> {
    let deadline = wire.deadline().min(Instant::now() + CORE_TIMEOUT);
    wire.tighten_deadline(deadline);
    let rt = runtime()?;
    let first = Arc::new(AttemptProbe::new(true));
    let first_result = rt.block_on(attempt(
        config,
        ticket,
        limits,
        deadline,
        first.clone(),
        None,
    ));
    if first_result.interruption.is_some() || !matches!(first_result.result, Err(Fault::Cancelled))
    {
        return Err(Fault::Evidence);
    }
    let first_id = first.terminal(TransferEventData::Cancelled)?;
    let verified = rt.block_on(inspect_partial(config, transfer))?;
    write_ready(config, verified)?;
    // Trusted local test orchestration observes the fully settled first
    // attempt; this file is not a production authorization credential.
    wait_release(&config.root, deadline)?;
    if Instant::now() >= deadline {
        return Err(Fault::Timeout);
    }
    // A silent socket is not authorization. Require the sender's signed
    // grant over the original approvals and encrypted Ticket digest.
    authorize(wire)?;
    std::fs::write(config.root.join("resume-granted"), b"verified\n").map_err(io_error)?;
    if config.root.join("hold-after-grant").is_file() {
        wait_marker(&config.root, "release-after-grant", deadline)?;
    }
    // Recheck liveness after the grant. Revocation is cooperative; neither
    // the signature nor this check can recall an already delivered Ticket.
    wire.resume_boundary()?;
    std::fs::write(config.root.join("resume-started"), b"one\n").map_err(io_error)?;
    let mut probe = AttemptProbe::new(false);
    if config.root.join("observe-resumed-progress").is_file() {
        probe = probe.observe_resumed_progress(&config.root, verified);
    }
    let second = Arc::new(probe);
    let outcome = rt.block_on(attempt(
        config,
        ticket,
        limits,
        deadline,
        second.clone(),
        Some(wire),
    ));
    let (second_id, terminal) = second.validated_terminal()?;
    if first_id == second_id {
        return Err(Fault::Evidence);
    }
    let result = match outcome.result {
        Ok(result) if terminal == TransferEventData::Completed => result,
        Ok(_) => return Err(Fault::Evidence),
        Err(error) => {
            // Do not infer Cancelled from control EOF or overwrite an actual
            // Core failure. Test evidence must agree with the real event.
            if config.root.join("observe-resumed-progress").is_file() {
                let record = stopped_record(error, outcome.interruption, &terminal)
                    .ok_or(Fault::Evidence)?;
                if !config.root.join("resumed-progress").is_file() {
                    return Err(Fault::Evidence);
                }
                let after = rt.block_on(inspect_partial(config, transfer))?;
                if after <= verified {
                    return Err(Fault::Evidence);
                }
                std::fs::write(
                    config.root.join("resumed-stopped"),
                    format!("{record}\n{after}\n"),
                )
                .map_err(io_error)?;
            }
            return Err(outcome
                .interruption
                .filter(|reason| *reason == Fault::Timeout)
                .unwrap_or(error));
        }
    };
    if result.file_path != config.output().join(super::FILE_NAME) {
        return Err(Fault::Evidence);
    }
    config.verify_output()?;
    std::fs::write(
        config.root.join("resume-completed"),
        b"cancelled_then_completed\n",
    )
    .map_err(io_error)?;
    eprintln!(
        "pake_live_core_evidence mode=same_session_resume verified_cache_bytes={verified} core_attempts=2 terminal=completed"
    );
    // Core has actually committed and cleaned up. An observed stop must
    // suppress the completion receipt, not delete or relabel the output.
    if let Some(reason) = outcome.interruption {
        return Err(reason);
    }
    if config.root.join("hold-before-receipt").is_file() {
        wait_marker(&config.root, "release-before-receipt", deadline)?;
    }
    wire.resume_boundary()
}

fn stopped_record(
    error: Fault,
    interruption: Option<Fault>,
    terminal: &TransferEventData,
) -> Option<&'static str> {
    if interruption == Some(Fault::Timeout) {
        return None;
    }
    match (error, terminal) {
        (Fault::Cancelled, TransferEventData::Cancelled) if interruption == Some(Fault::Closed) => {
            Some("control_cancelled")
        }
        (Fault::Core, TransferEventData::Failed { error })
            if error.retryable
                && matches!(
                    error.code,
                    TransferErrorCode::ConnectionFailed
                        | TransferErrorCode::TransferInterrupted
                        | TransferErrorCode::Timeout
                ) =>
        {
            Some("transport_failed")
        }
        _ => None,
    }
}

pub(super) fn wait_ready(root: &Path, deadline: Instant) {
    while !root.join("resume-ready").is_file() {
        assert!(Instant::now() < deadline, "first receive did not settle");
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn release(root: &Path) {
    assert!(root.join("resume-ready").is_file());
    assert!(!root.join("resume-started").exists());
    std::fs::write(root.join("resume-release"), b"continue\n").unwrap();
}

fn verified_bytes(root: &Path) -> u64 {
    let verified = std::fs::read_to_string(root.join("resume-ready"))
        .unwrap()
        .trim()
        .parse::<u64>()
        .unwrap();
    assert!(verified >= PARTIAL_PROGRESS / 2);
    verified
}

pub(super) fn hold_after_grant(root: &Path) {
    assert!(!root.join("resume-granted").exists());
    std::fs::write(root.join("hold-after-grant"), b"hold\n").unwrap();
}

pub(super) fn wait_granted(root: &Path, deadline: Instant) {
    wait_marker(root, "resume-granted", deadline).expect("verified resume grant");
}

pub(super) fn release_grant(root: &Path) {
    assert!(root.join("resume-granted").is_file());
    assert!(!root.join("resume-started").exists());
    std::fs::write(root.join("release-after-grant"), b"continue\n").unwrap();
}

pub(super) fn verify_completed(fixture: &Fixture) {
    let _ = verified_bytes(fixture.root());
    assert_eq!(
        std::fs::read(fixture.root().join("resume-granted")).unwrap(),
        b"verified\n"
    );
    assert_eq!(
        std::fs::read(fixture.root().join("resume-started")).unwrap(),
        b"one\n"
    );
    assert_eq!(
        std::fs::read(fixture.root().join("resume-completed")).unwrap(),
        b"cancelled_then_completed\n"
    );
}

pub(super) fn verify_stopped(fixture: &Fixture, transfer: HashAndFormat) {
    let verified = verified_bytes(fixture.root());
    assert!(!fixture.root().join("resume-started").exists());
    assert!(!fixture.root().join("resume-completed").exists());
    assert_eq!(
        runtime()
            .unwrap()
            .block_on(inspect_partial(&fixture.config(), transfer)),
        Ok(verified)
    );
}

pub(super) fn verify_interrupted_attempt(fixture: &Fixture, transfer: HashAndFormat, result: &str) {
    let root = fixture.root();
    assert!(root.join("resume-granted").is_file());
    assert!(root.join("resume-started").is_file());
    assert!(root.join("resumed-progress").is_file());
    assert!(!root.join("resume-completed").exists());
    let record = std::fs::read_to_string(root.join("resumed-stopped")).unwrap();
    let mut lines = record.lines();
    let terminal = lines.next().unwrap();
    let after = lines.next().unwrap().parse::<u64>().unwrap();
    assert!(lines.next().is_none());
    match terminal {
        "control_cancelled" => assert_eq!(result, "Err(Cancelled)"),
        "transport_failed" => assert_eq!(result, "Err(Core)"),
        _ => panic!("unexpected resumed terminal: {terminal}"),
    }
    assert!(after > verified_bytes(root));
    assert_eq!(
        runtime()
            .unwrap()
            .block_on(inspect_partial(&fixture.config(), transfer)),
        Ok(after)
    );
}

#[test]
fn control_loss_requests_cooperative_cancel_and_preserves_settled_result() {
    use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, _) = listener.accept().unwrap();
    // Configure while connected and synchronize on actual EOF.
    client.set_read_timeout(Some(CORE_TIMEOUT)).unwrap();
    server.shutdown(Shutdown::Write).unwrap();
    assert_eq!(client.peek(&mut [0u8; 1]).unwrap(), 0);
    let deadline = Instant::now() + CORE_TIMEOUT;
    let wire = Wire::new(client, deadline).unwrap();
    let (cancel, mut signal) = watch::channel(false);
    let outcome = runtime().unwrap().block_on(settle_with_control(
        async {
            // A real resource owner may finish cleanup after cancellation.
            signal.wait_for(|stop| *stop).await.unwrap();
            "actual settled result"
        },
        &cancel,
        deadline,
        Some(&wire),
    ));
    assert_eq!(outcome, ("actual settled result", Some(Fault::Closed)));
    assert!(*cancel.borrow());
}

#[test]
fn completed_transfer_wins_over_simultaneously_ready_control_loss() {
    use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, _) = listener.accept().unwrap();
    client.set_read_timeout(Some(CORE_TIMEOUT)).unwrap();
    server.shutdown(Shutdown::Write).unwrap();
    assert_eq!(client.peek(&mut [0u8; 1]).unwrap(), 0);
    let deadline = Instant::now() + CORE_TIMEOUT;
    let wire = Wire::new(client, deadline).unwrap();
    let (cancel, _) = watch::channel(false);
    let outcome = runtime().unwrap().block_on(settle_with_control(
        async { "committed" },
        &cancel,
        deadline,
        Some(&wire),
    ));
    assert_eq!(outcome, ("committed", None));
    assert!(!*cancel.borrow());
    assert_eq!(wire.resume_boundary(), Err(Fault::Closed));
}
