//! Isolated same-invitation, same-process receive retry with one in-memory
//! Ticket. An authenticated, single-use resume grant precedes the second call.
use super::{CORE_TIMEOUT, Config, Fault, Fixture, PARTIAL_PROGRESS, Wire, io_error, runtime};
use iroh_blobs::{HashAndFormat, protocol::GetRequest, store::fs::FsStore};
use sendmer::{
    EventEmitter, ReceiveLimits, ReceiveResult, Role, TransferEventData, TransferEventEnvelope,
    TransferEventStreamValidator, TransferSessionId,
};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;

#[derive(Default)]
struct AttemptState {
    validator: TransferEventStreamValidator,
    id: Option<TransferSessionId>,
    local_cancel: bool,
    terminal: Option<TransferEventData>,
    invalid: bool,
}

struct AttemptProbe {
    request_cancel: bool,
    cancel: watch::Sender<bool>,
    state: Mutex<AttemptState>,
}

impl AttemptProbe {
    fn new(request_cancel: bool) -> Self {
        let (cancel, _) = watch::channel(false);
        Self {
            request_cancel,
            cancel,
            state: Mutex::new(AttemptState::default()),
        }
    }

    fn terminal(&self, expected: TransferEventData) -> Result<TransferSessionId, Fault> {
        let state = self.state.lock().map_err(|_| Fault::Evidence)?;
        if state.invalid
            || !state.validator.is_terminal()
            || state.validator.is_rejected()
            || state.terminal.as_ref() != Some(&expected)
            || state.local_cancel != self.request_cancel
        {
            return Err(Fault::Evidence);
        }
        state.id.clone().ok_or(Fault::Evidence)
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
    }
}

async fn attempt(
    config: &Config,
    ticket: &str,
    limits: ReceiveLimits,
    deadline: Instant,
    probe: Arc<AttemptProbe>,
) -> Result<ReceiveResult, Fault> {
    if Instant::now() >= deadline {
        return Err(Fault::Timeout);
    }
    let transfer = sendmer::receive_with_limits_and_cancellation(
        ticket.to_owned(),
        config.receive_options(),
        limits,
        Some(probe.clone()),
        Some(probe.cancel.subscribe()),
    );
    tokio::pin!(transfer);
    tokio::select! {
        biased;
        result = &mut transfer => {
            result.map_err(|_| {
                let state = probe.state.lock().unwrap();
                if state.terminal == Some(TransferEventData::Cancelled) {
                    Fault::Cancelled
                } else {
                    Fault::Core
                }
            })
        }
        _ = tokio::time::sleep_until(deadline.into()) => {
            // Watchdog cancellation never grants retry eligibility. Wait
            // for cleanup rather than aborting the Core future.
            probe.cancel.send_replace(true);
            let _ = transfer.await;
            Err(Fault::Timeout)
        }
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

fn wait_marker(root: &Path, marker: &str, deadline: Instant) -> Result<(), Fault> {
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
    let first_result = rt.block_on(attempt(config, ticket, limits, deadline, first.clone()));
    if !matches!(first_result, Err(Fault::Cancelled)) {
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
    let second = Arc::new(AttemptProbe::new(false));
    let result = rt.block_on(attempt(config, ticket, limits, deadline, second.clone()))?;
    let second_id = second.terminal(TransferEventData::Completed)?;
    if first_id == second_id || result.file_path != config.output().join(super::FILE_NAME) {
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
    Ok(())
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
