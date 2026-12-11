//! Optional Core composition with a joined resource owner.
//!
//! A single owned worker retains the actual Core preparation future and
//! handle until settlement; it never drops the future on an invitation
//! timeout or exposes a bearer Ticket before authorization.
use super::{
    ConfirmationView, ControlError, Decision, DirectoryConfirmationView, DirectorySummary,
    FileSummary, SenderControl, SenderDirectoryReservation, SenderReservation,
    budget::{Budget, Lease, Resource},
    wire::Wire,
};
use sendmer::{AppHandle, EntryType, SendHandle, SendOptions};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const POLL: Duration = Duration::from_millis(10);
type Outcome = Result<(), ControlError>;
type Ready = Result<PreparedSummary, ControlError>;
type Ticket = Result<Zeroizing<Vec<u8>>, ControlError>;
type Settled = Result<bool, ControlError>; // true only for verified-receipt close

#[derive(Clone, Copy)]
enum PreparedSummary {
    File(FileSummary),
    Directory(DirectorySummary),
}
enum Command {
    Issue(SyncSender<Ticket>),
    ResumeReady(SyncSender<Outcome>),
    Complete,
}

#[derive(Clone)]
pub(super) struct Stop {
    owner: Arc<AtomicBool>,
    publication: Option<Arc<AtomicBool>>,
    requested: Arc<AtomicBool>,
    deadline: Instant,
    #[cfg(test)]
    observed_busy_slot: Arc<AtomicBool>,
}

impl Stop {
    pub(super) fn new(
        owner: Arc<AtomicBool>,
        publication: Option<Arc<AtomicBool>>,
        deadline: Instant,
    ) -> Self {
        Self {
            owner,
            publication,
            requested: Arc::new(AtomicBool::new(false)),
            deadline,
            #[cfg(test)]
            observed_busy_slot: Arc::new(AtomicBool::new(false)),
        }
    }

    fn request(&self) {
        self.requested.store(true, Ordering::Release);
    }

    fn check(&self) -> Outcome {
        if self.owner.load(Ordering::Acquire) || self.requested.load(Ordering::Acquire) {
            return Err(ControlError::Closed);
        }
        if self
            .publication
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
        {
            return Err(ControlError::Revoked);
        }
        if Instant::now() >= self.deadline {
            return Err(ControlError::Timeout);
        }
        Ok(())
    }
}

// All bounds are trusted local policy. File and directory invitation paths
// accept only explicit TM1 preparation limits.
fn restrict_options(path: &Path, mut options: SendOptions) -> Result<SendOptions, ControlError> {
    let limit = options
        .max_total_size_bytes
        .ok_or(ControlError::InvalidSource)?;
    if options.max_import_memory_bytes.is_none() || options.session_lifetime.is_some() {
        return Err(ControlError::InvalidSource);
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|_| ControlError::InvalidSource)?;
    if !metadata.is_file() || metadata.len() > limit.get() {
        return Err(ControlError::InvalidSource);
    }
    options.manifest_mode = true;
    options.max_files = NonZeroU64::new(1);
    options.max_receivers = NonZeroU64::new(1);
    options
        .validate()
        .map_err(|_| ControlError::InvalidSource)?;
    Ok(options)
}

fn restrict_directory_options(
    path: &Path,
    mut options: SendOptions,
) -> Result<SendOptions, ControlError> {
    let total_limit = options
        .max_total_size_bytes
        .ok_or(ControlError::InvalidSource)?;
    let file_limit = options.max_files.ok_or(ControlError::InvalidSource)?;
    if options.max_import_memory_bytes.is_none() || options.session_lifetime.is_some() {
        return Err(ControlError::InvalidSource);
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|_| ControlError::InvalidSource)?;
    if !metadata.is_dir() {
        return Err(ControlError::InvalidSource);
    }
    options.manifest_mode = true;
    options.max_files = Some(file_limit);
    options.max_total_size_bytes = Some(total_limit);
    options.max_receivers = NonZeroU64::new(1);
    options
        .validate()
        .map_err(|_| ControlError::InvalidSource)?;
    Ok(options)
}

fn actual_summary(handle: &SendHandle, limit: NonZeroU64) -> Ready {
    match handle.entry_type() {
        EntryType::File => {
            if handle.file_count() != 1 || handle.size() > limit.get() {
                return Err(ControlError::InvalidSource);
            }
            Ok(PreparedSummary::File(FileSummary {
                size: handle.size(),
                root_hash: *handle.hash().as_bytes(),
            }))
        }
        EntryType::Directory => {
            let prepared = handle
                .manifest_summary()
                .ok_or(ControlError::InvalidSource)?;
            if prepared.root_kind != EntryType::Directory
                || prepared.file_count != handle.file_count()
                || prepared.total_size_bytes != handle.size()
                || handle.size() > limit.get()
            {
                return Err(ControlError::InvalidSource);
            }
            Ok(PreparedSummary::Directory(DirectorySummary {
                entry_count: prepared.entry_count,
                file_count: prepared.file_count,
                total_size_bytes: prepared.total_size_bytes,
                manifest_bytes: prepared.manifest_bytes,
                manifest_digest: prepared.manifest_digest,
                payload_root_digest: *handle.hash().as_bytes(),
            }))
        }
    }
}

fn report_failure(ready: &SyncSender<Ready>, error: ControlError) {
    let _ = ready.send(Err(error));
}

async fn settle_handle(handle: SendHandle, complete: bool) -> Settled {
    if complete {
        handle.close_checked().await
    } else {
        handle.cancel_checked().await
    }
    .map_err(|_| ControlError::Cleanup)?;
    Ok(complete)
}

// A receiver can finish its local endpoint shutdown without the sender
// receiving QUIC CONNECTION_CLOSE (for example during packet loss). Only the
// original provider actor can release the connection admission slot.
async fn wait_resume_slot(handle: &SendHandle, stop: &Stop) -> Outcome {
    loop {
        stop.check()?;
        if handle
            .receiver_slot_available()
            .map_err(|_| ControlError::Core)?
        {
            return stop.check();
        }
        #[cfg(test)]
        stop.observed_busy_slot.store(true, Ordering::Release);
        tokio::time::sleep(POLL).await;
    }
}

async fn serve_handle(handle: &SendHandle, stop: &Stop, commands: Receiver<Command>) -> bool {
    let mut issued = false;
    while stop.check().is_ok() {
        match commands.try_recv() {
            Ok(Command::Issue(response)) => {
                let ticket = if issued || handle.hash() != handle.ticket().hash() {
                    Err(ControlError::State)
                } else {
                    issued = true;
                    stop.check()
                        .map(|()| Zeroizing::new(handle.ticket().to_string().into_bytes()))
                };
                if response.send(ticket).is_err() {
                    return false;
                }
            }
            Ok(Command::ResumeReady(response)) => {
                let ready = if issued {
                    wait_resume_slot(handle, stop).await
                } else {
                    Err(ControlError::State)
                };
                if response.send(ready).is_err() || ready.is_err() {
                    return false;
                }
            }
            Ok(Command::Complete) => return issued && stop.check().is_ok(),
            Err(mpsc::TryRecvError::Empty) => tokio::time::sleep(POLL).await,
            Err(mpsc::TryRecvError::Disconnected) => return false,
        }
    }
    false
}

// Do not select away from actual preparation. The original worker owns
// any late handle and closes or cancels it before releasing the lease.
async fn run_share(
    path: PathBuf,
    options: SendOptions,
    events: AppHandle,
    stop: Stop,
    ready: SyncSender<Ready>,
    commands: Receiver<Command>,
) -> Settled {
    if let Err(error) = stop.check() {
        report_failure(&ready, error);
        return Ok(false);
    }
    let limit = options
        .max_total_size_bytes
        .ok_or(ControlError::InvalidSource)?;
    let handle = match sendmer::send_handle_with_events(path, options, events).await {
        Ok(handle) => handle,
        Err(_) => {
            report_failure(&ready, stop.check().err().unwrap_or(ControlError::Core));
            return Ok(false);
        }
    };
    let summary = stop.check().and_then(|()| actual_summary(&handle, limit));
    let complete = match summary {
        Ok(summary) => {
            ready.send(Ok(summary)).is_ok() && serve_handle(&handle, &stop, commands).await
        }
        Err(error) => {
            report_failure(&ready, error);
            false
        }
    };
    settle_handle(handle, complete).await
}

fn run_worker(
    path: PathBuf,
    options: SendOptions,
    events: AppHandle,
    stop: Stop,
    ready: SyncSender<Ready>,
    commands: Receiver<Command>,
) -> Settled {
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(_) => {
            report_failure(&ready, ControlError::Core);
            return Ok(false);
        }
    };
    rt.block_on(run_share(path, options, events, stop, ready, commands))
}

struct Worker<'a> {
    budget: &'a Budget,
    stop: Stop,
    ready: Receiver<Ready>,
    task: Option<JoinHandle<Settled>>,
    commands: SyncSender<Command>,
    // Retained until the actual worker, runtime and cleanup have settled.
    _lease: Lease<'a>,
}

impl<'a> Worker<'a> {
    fn start(
        budget: &'a Budget,
        stop: Stop,
        path: PathBuf,
        options: SendOptions,
        events: AppHandle,
    ) -> Result<Self, ControlError> {
        let lease = budget.acquire(Resource::Share)?;
        let (tx, ready) = mpsc::sync_channel(1);
        let (commands, rx) = mpsc::sync_channel(1);
        let worker_stop = stop.clone();
        let task = thread::Builder::new()
            .name("sendmer-invitation-share".into())
            .spawn(move || run_worker(path, options, events, worker_stop, tx, rx))
            .map_err(|_| ControlError::Core)?;
        Ok(Self {
            budget,
            stop,
            ready,
            task: Some(task),
            commands,
            _lease: lease,
        })
    }

    fn wait_ready(&self, sender: &SenderControl<'_>) -> Ready {
        loop {
            sender.check_live()?;
            self.stop.check()?;
            match self.ready.recv_timeout(POLL) {
                Ok(result) => {
                    let summary = result?;
                    sender.check_live()?;
                    self.check_live()?;
                    return Ok(summary);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(ControlError::Core),
            }
        }
    }

    fn check_live(&self) -> Outcome {
        self.stop.check()?;
        if self.task.as_ref().is_none_or(JoinHandle::is_finished) {
            return Err(ControlError::Core);
        }
        Ok(())
    }

    fn issue_ticket(&self, reservation: &SenderReservation<'_>) -> Ticket {
        reservation.check_live()?;
        self.check_live()?;
        let (tx, rx) = mpsc::sync_channel(1);
        self.commands
            .try_send(Command::Issue(tx))
            .map_err(|_| ControlError::Core)?;
        loop {
            reservation.check_live()?;
            self.check_live()?;
            match rx.recv_timeout(POLL) {
                Ok(ticket) => return ticket,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(ControlError::Core),
            }
        }
    }

    // The signed request has already been verified and consumed. Wait only
    // for actual provider capacity, while still observing the same control
    // connection, owner stop, revocation and original absolute deadline.
    fn await_resume_slot(&self, wire: &Wire<'_>) -> Outcome {
        wire.boundary()?;
        self.check_live()?;
        let (tx, rx) = mpsc::sync_channel(1);
        self.commands
            .try_send(Command::ResumeReady(tx))
            .map_err(|_| ControlError::Core)?;
        loop {
            wire.boundary()?;
            self.check_live()?;
            match rx.recv_timeout(POLL) {
                Ok(result) => return result,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(ControlError::Core),
            }
        }
    }

    fn join(&mut self) -> Settled {
        let Some(task) = self.task.take() else {
            return Ok(false);
        };
        match task.join() {
            Ok(Ok(complete)) => Ok(complete),
            _ => {
                self.budget.close();
                Err(ControlError::Cleanup)
            }
        }
    }

    fn finish(&mut self) -> Outcome {
        self.stop.request();
        self.join().map(|_| ())
    }

    fn finish_success(&mut self) -> Outcome {
        if self.commands.try_send(Command::Complete).is_err() {
            self.finish()?;
            return Err(ControlError::Core);
        }
        if self.join()? {
            Ok(())
        } else {
            self.stop.check().and(Err(ControlError::Core))
        }
    }
}

impl Drop for Worker<'_> {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

/// One actual prepared share, with its original authenticated control
/// connection. No caller-supplied summary or raw Ticket enters this path.
pub struct PreparedSender<'a> {
    worker: Worker<'a>,
    sender: SenderControl<'a>,
    summary: PreparedSummary,
}

impl<'a> SenderControl<'a> {
    /// Prepare a single regular TM1 file using explicit nonzero payload and
    /// import-memory limits. Invitation expiry remains the absolute deadline;
    /// a second ready-relative Core session lifetime is not accepted here.
    pub fn prepare_file(
        self,
        path: PathBuf,
        options: SendOptions,
        events: AppHandle,
    ) -> Result<PreparedSender<'a>, ControlError> {
        self.check_live()?;
        let options = restrict_options(&path, options)?;
        let mut worker = Worker::start(
            self.wire.budget(),
            self.wire.share_stop(),
            path,
            options,
            events,
        )?;
        match worker.wait_ready(&self) {
            Ok(PreparedSummary::File(summary)) => Ok(PreparedSender {
                worker,
                sender: self,
                summary: PreparedSummary::File(summary),
            }),
            Ok(PreparedSummary::Directory(_)) => {
                worker.finish()?;
                Err(ControlError::InvalidSource)
            }
            Err(error) => {
                worker.finish()?;
                Err(error)
            }
        }
    }

    /// Prepare a directory through the same Core worker and retain its exact TM1 summary.
    pub fn prepare_directory(
        self,
        path: PathBuf,
        options: SendOptions,
        events: AppHandle,
    ) -> Result<PreparedSender<'a>, ControlError> {
        self.check_live()?;
        let options = restrict_directory_options(&path, options)?;
        let mut worker = Worker::start(
            self.wire.budget(),
            self.wire.share_stop(),
            path,
            options,
            events,
        )?;
        match worker.wait_ready(&self) {
            Ok(PreparedSummary::Directory(summary)) => Ok(PreparedSender {
                worker,
                sender: self,
                summary: PreparedSummary::Directory(summary),
            }),
            Ok(PreparedSummary::File(_)) => {
                worker.finish()?;
                Err(ControlError::InvalidSource)
            }
            Err(error) => {
                worker.finish()?;
                Err(error)
            }
        }
    }
}

impl<'a> PreparedSender<'a> {
    pub const fn summary(&self) -> FileSummary {
        match self.summary {
            PreparedSummary::File(summary) => summary,
            PreparedSummary::Directory(_) => panic!("file summary requested for directory"),
        }
    }

    pub const fn directory_summary(&self) -> DirectorySummary {
        match self.summary {
            PreparedSummary::Directory(summary) => summary,
            PreparedSummary::File(_) => panic!("directory summary requested for file"),
        }
    }

    pub fn check_live(&self) -> Outcome {
        self.sender.check_live()?;
        self.worker.check_live()
    }

    pub fn confirm(
        self,
        local: impl FnOnce(&ConfirmationView) -> Decision,
    ) -> Result<PreparedReservation<'a>, ControlError> {
        let Self {
            mut worker,
            sender,
            summary,
        } = self;
        let PreparedSummary::File(summary) = summary else {
            worker.finish()?;
            return Err(ControlError::InvalidSource);
        };
        let result = worker
            .check_live()
            .and_then(|()| sender.confirm(summary, local));
        match result {
            Ok(reservation) => {
                worker.check_live()?;
                reservation.check_live()?;
                Ok(PreparedReservation {
                    worker,
                    reservation,
                })
            }
            Err(error) => {
                worker.finish()?;
                Err(error)
            }
        }
    }

    pub fn confirm_directory(
        self,
        local: impl FnOnce(&DirectoryConfirmationView) -> Decision,
    ) -> Result<PreparedDirectoryReservation<'a>, ControlError> {
        let Self {
            mut worker,
            sender,
            summary,
        } = self;
        let PreparedSummary::Directory(summary) = summary else {
            worker.finish()?;
            return Err(ControlError::InvalidSource);
        };
        let result = worker
            .check_live()
            .and_then(|()| sender.confirm_directory(summary, local));
        match result {
            Ok(reservation) => {
                worker.check_live()?;
                reservation.check_live()?;
                Ok(PreparedDirectoryReservation {
                    worker,
                    reservation,
                })
            }
            Err(error) => {
                worker.finish()?;
                Err(error)
            }
        }
    }

    pub fn cancel(mut self) -> Outcome {
        self.worker.finish()
    }
}

/// The live imported share and one-shot authorization remain coupled.
/// Only the consuming delivery operation can request the original Ticket.
pub struct PreparedReservation<'a> {
    worker: Worker<'a>,
    reservation: SenderReservation<'a>,
}

/// 真实 TM1 目录和双方确认仍由同一个 Core worker 持有。
pub struct PreparedDirectoryReservation<'a> {
    worker: Worker<'a>,
    reservation: SenderDirectoryReservation<'a>,
}

impl PreparedDirectoryReservation<'_> {
    pub const fn summary(&self) -> DirectorySummary {
        self.reservation.summary()
    }

    pub fn check_live(&self) -> Outcome {
        self.reservation.check_live()?;
        self.worker.check_live()
    }

    pub fn cancel(mut self) -> Outcome {
        self.worker.finish()
    }
}

impl PreparedReservation<'_> {
    pub const fn summary(&self) -> FileSummary {
        self.reservation.summary()
    }

    pub fn check_live(&self) -> Outcome {
        self.reservation.check_live()?;
        self.worker.check_live()
    }

    pub fn cancel(mut self) -> Outcome {
        self.worker.finish()
    }
}

mod delivery;
pub use delivery::ReceivedFile;

#[cfg(test)]
mod tests;
