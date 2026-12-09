//! Optional Core composition with a joined resource owner.
//!
//! A single owned worker retains the actual Core preparation future and
//! handle until settlement; it never drops the future on an invitation
//! timeout or exposes a bearer Ticket before authorization.
use super::{
    ConfirmationView, ControlError, Decision, FileSummary, SenderControl, SenderReservation,
    budget::{Budget, Lease, Resource},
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

const POLL: Duration = Duration::from_millis(10);
type Outcome = Result<(), ControlError>;
type Ready = Result<FileSummary, ControlError>;

#[derive(Clone)]
pub(super) struct Stop {
    owner: Arc<AtomicBool>,
    publication: Option<Arc<AtomicBool>>,
    requested: Arc<AtomicBool>,
    deadline: Instant,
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

// All bounds are trusted local policy. The new path only accepts TM1 regular
// single-file shares; legacy direct Ticket and directory paths are unchanged.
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

fn actual_summary(handle: &SendHandle, limit: NonZeroU64) -> Ready {
    if handle.entry_type() != EntryType::File
        || handle.file_count() != 1
        || handle.size() > limit.get()
    {
        return Err(ControlError::InvalidSource);
    }
    Ok(FileSummary {
        size: handle.size(),
        root_hash: *handle.hash().as_bytes(),
    })
}

async fn cancel_handle(handle: SendHandle) -> Outcome {
    handle.cancel().await.map_err(|_| ControlError::Cleanup)
}

fn report_failure(ready: &SyncSender<Ready>, error: ControlError) {
    let _ = ready.send(Err(error));
}

// Do not select away from send_handle_with_events. On stop during
// preparation, the actual future settles and any late handle is cancelled.
// Only this worker can obtain or consume the real SendHandle.
async fn run_share(
    path: PathBuf,
    options: SendOptions,
    events: AppHandle,
    stop: Stop,
    ready: SyncSender<Ready>,
) -> Outcome {
    if let Err(error) = stop.check() {
        report_failure(&ready, error);
        return Ok(());
    }
    let limit = options
        .max_total_size_bytes
        .ok_or(ControlError::InvalidSource)?;
    let handle = match sendmer::send_handle_with_events(path, options, events).await {
        Ok(handle) => handle,
        Err(_) => {
            report_failure(&ready, stop.check().err().unwrap_or(ControlError::Core));
            return Ok(());
        }
    };
    let summary = stop.check().and_then(|()| actual_summary(&handle, limit));
    match summary {
        Ok(summary) => {
            if ready.send(Ok(summary)).is_ok() {
                // Owner stop/deadline remains active even while the caller
                // is waiting for a trusted local confirmation callback.
                while stop.check().is_ok() {
                    tokio::time::sleep(POLL).await;
                }
            }
        }
        Err(error) => report_failure(&ready, error),
    }
    cancel_handle(handle).await
}

fn run_worker(
    path: PathBuf,
    options: SendOptions,
    events: AppHandle,
    stop: Stop,
    ready: SyncSender<Ready>,
) -> Outcome {
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(_) => {
            report_failure(&ready, ControlError::Core);
            return Ok(());
        }
    };
    rt.block_on(run_share(path, options, events, stop, ready))
}

struct Worker<'a> {
    budget: &'a Budget,
    stop: Stop,
    ready: Receiver<Ready>,
    task: Option<JoinHandle<Outcome>>,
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
        let worker_stop = stop.clone();
        let task = thread::Builder::new()
            .name("sendmer-invitation-share".into())
            .spawn(move || run_worker(path, options, events, worker_stop, tx))
            .map_err(|_| ControlError::Core)?;
        Ok(Self {
            budget,
            stop,
            ready,
            task: Some(task),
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

    fn finish(&mut self) -> Outcome {
        self.stop.request();
        let Some(task) = self.task.take() else {
            return Ok(());
        };
        if !matches!(task.join(), Ok(Ok(()))) {
            // A failed cleanup/join must not enable another provider under
            // this owner. Keep the original Registry isolated and stop all
            // control admissions via the shared owner flag.
            self.budget.close();
            return Err(ControlError::Cleanup);
        }
        Ok(())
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
    summary: FileSummary,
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
            Ok(summary) => Ok(PreparedSender {
                worker,
                sender: self,
                summary,
            }),
            Err(error) => {
                worker.finish()?;
                Err(error)
            }
        }
    }
}

impl<'a> PreparedSender<'a> {
    pub const fn summary(&self) -> FileSummary {
        self.summary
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

    pub fn cancel(mut self) -> Outcome {
        self.worker.finish()
    }
}

/// The live imported share and one-shot authorization remain coupled.
/// Actual encrypted Ticket handoff is deliberately a later slice.
pub struct PreparedReservation<'a> {
    worker: Worker<'a>,
    reservation: SenderReservation<'a>,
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

#[cfg(test)]
mod tests;
