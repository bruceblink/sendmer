//! Core preparation and authorization state for directory invitations.
use super::*;
use crate::invitation::admission::consent::{DirectoryConfirmationView, DirectorySummary};
use sendmer::{AppHandle, EntryType, SendHandle, SendOptions};
use std::num::NonZeroU64;
use std::path::Path;

#[derive(Clone, Copy)]
pub(super) enum PreparedSummary {
    File(FileSummary),
    Directory(DirectorySummary),
}

pub(super) fn restrict_directory_options(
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

pub(super) fn actual_directory_summary(
    handle: &SendHandle,
    limit: NonZeroU64,
) -> Result<DirectorySummary, ControlError> {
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
    Ok(DirectorySummary {
        entry_count: prepared.entry_count,
        file_count: prepared.file_count,
        total_size_bytes: prepared.total_size_bytes,
        manifest_bytes: prepared.manifest_bytes,
        manifest_digest: prepared.manifest_digest,
        payload_root_digest: *handle.hash().as_bytes(),
    })
}

impl<'a> SenderControl<'a> {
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
    pub const fn directory_summary(&self) -> DirectorySummary {
        match self.summary {
            PreparedSummary::Directory(summary) => summary,
            PreparedSummary::File(_) => panic!("directory summary requested for file"),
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
}

/// 真实 TM1 目录和双方确认仍由同一个 Core worker 持有。
pub struct PreparedDirectoryReservation<'a> {
    pub(super) worker: Worker<'a>,
    pub(super) reservation: SenderDirectoryReservation<'a>,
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
