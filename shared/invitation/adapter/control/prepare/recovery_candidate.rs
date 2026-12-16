//! Test-only bridge to the same real Core Worker, command channel and share lease.
//! It never authorizes a resume grant or substitutes a synthetic provider.
use super::*;
use crate::invitation::{admission::consent::DirectorySummary, control::wire::Wire};

pub struct CandidateWorker<'a>(Worker<'a>);

impl<'a> CandidateWorker<'a> {
    pub(in crate::invitation::control) fn start(
        wire: &Wire<'a>,
        path: PathBuf,
        options: SendOptions,
        events: AppHandle,
        check_registry: impl Fn() -> Outcome,
    ) -> Result<(Self, DirectorySummary), ControlError> {
        let options = directory::restrict_directory_options(&path, options)?;
        check_registry()?;
        wire.check()?;
        let mut worker = Worker::start(wire.budget(), wire.share_stop(), path, options, events)?;
        let result = (|| loop {
            check_registry()?;
            wire.check()?;
            worker.stop.check()?;
            match worker.ready.recv_timeout(POLL) {
                Ok(result) => {
                    let PreparedSummary::Directory(summary) = result? else {
                        return Err(ControlError::InvalidSource);
                    };
                    check_registry()?;
                    wire.check()?;
                    worker.check_live()?;
                    return Ok(summary);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(ControlError::Core),
            }
        })();
        match result {
            Ok(summary) => Ok((Self(worker), summary)),
            Err(error) => {
                worker.finish()?;
                Err(error)
            }
        }
    }

    // Invoke the actual original Worker Issue command, after the caller has
    // verified bilateral approval and accepted the original Registry Session.
    pub(in crate::invitation::control) fn issue(&self, wire: &Wire<'_>) -> Ticket {
        wire.boundary()?;
        self.0.check_live()?;
        let (tx, rx) = mpsc::sync_channel(1);
        self.0
            .commands
            .try_send(Command::Issue(tx))
            .map_err(|_| ControlError::Core)?;
        loop {
            wire.boundary()?;
            self.0.check_live()?;
            match rx.recv_timeout(POLL) {
                Ok(result) => {
                    let ticket = result?;
                    wire.boundary()?;
                    self.0.check_live()?;
                    return Ok(ticket);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(ControlError::Core),
            }
        }
    }

    pub(in crate::invitation::control) fn await_slot(&self, wire: &Wire<'_>) -> Outcome {
        self.0.await_resume_slot(wire)
    }

    pub fn busy_signal(&self) -> Arc<AtomicBool> {
        self.0.stop.observed_busy_slot.clone()
    }

    pub fn check_live(&self) -> Outcome {
        self.0.check_live()
    }

    // Test-only bridge to the original Worker success command. The caller
    // must first verify the original receipt and complete the Registry.
    pub fn finish_verified_receipt(&mut self) -> Outcome {
        self.0.finish_success()
    }

    // Cancellation and actual joined cleanup, not verified receipt success.
    pub fn settle(&mut self) -> Outcome {
        self.0.finish()
    }
}
