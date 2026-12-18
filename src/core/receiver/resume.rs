//! Fail-closed local recovery evidence.
//!
//! Network authorization belongs to the invitation adapter, not the Core
//! or its advisory snapshot.
use super::{cleanup::cleanup_failed_receive, context::ReceiveContext};
use crate::core::recovery::RecoveryTerminalState;

pub(super) enum RecoveryAttempt {
    Disabled,
    #[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
    Capture,
    #[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
    Settled(ResumeProof),
    #[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
    Resume(ResumeProof),
    #[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
    CaptureDirectory,
    #[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
    SettledDirectory(DirectoryProof),
    #[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
    ResumeDirectory(DirectoryProof),
}

impl RecoveryAttempt {
    pub(super) async fn cleanup_failure(
        &mut self,
        context: &mut ReceiveContext,
        terminal: RecoveryTerminalState,
        error: &anyhow::Error,
    ) -> anyhow::Result<()> {
        #[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
        if matches!(self, Self::Capture)
            && eligible_failure(context, terminal, error)
            && let Some(lease) = &context.cache_lease
        {
            let entry = lease.entry_dir().to_path_buf();
            let proof = inspect_local(&context.db, context.hash_and_format())
                .await
                .ok()
                .and_then(|local| ResumeProof::new(entry, &local));
            let result = super::cleanup::cleanup_failed_receive_strict(context, terminal).await;
            if result.is_ok()
                && let Some(proof) = proof
            {
                *self = Self::Settled(proof);
            }
            return result;
        }
        #[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
        if matches!(self, Self::CaptureDirectory)
            && let Some(expected) = enabled::directory::eligible_directory(context, terminal, error)
            && let Some(lease) = &context.cache_lease
        {
            let proof =
                DirectoryProof::capture(lease.entry_dir().to_path_buf(), &context.db, expected)
                    .await;
            let proof = enabled::directory::diagnose("capture", proof).ok();
            let result = super::cleanup::cleanup_failed_receive_strict(context, terminal).await;
            let result = enabled::directory::diagnose("strict_cleanup", result);
            if result.is_ok()
                && let Some(proof) = proof
            {
                *self = Self::SettledDirectory(proof);
            }
            return result;
        }
        #[cfg(not(all(feature = "manifest", feature = "persistent-recovery")))]
        let _ = (self, error);
        cleanup_failed_receive(context, terminal).await
    }

    #[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
    pub(super) async fn verify_reopened(&self, context: &ReceiveContext) -> anyhow::Result<()> {
        if let Self::Resume(proof) = self {
            let lease = context.cache_lease.as_ref().ok_or_else(recovery_error)?;
            let local = inspect_local(&context.db, context.hash_and_format()).await?;
            if lease.entry_dir() != proof.entry || !proof.matches(&local) {
                return Err(recovery_error());
            }
        }
        if let Self::ResumeDirectory(proof) = self {
            let lease = context.cache_lease.as_ref().ok_or_else(recovery_error)?;
            let Some(super::entry::ReceiveExpectation::Directory(expected)) = context.expected
            else {
                return Err(recovery_error());
            };
            proof
                .verify(lease.entry_dir(), &context.db, expected)
                .await?;
        }
        Ok(())
    }
}

#[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
use enabled::{ResumeProof, eligible_failure, inspect_local, recovery_error};
#[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
mod enabled;
#[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
pub use enabled::{
    CheckedReceiveResult, ReceiveRecoveryEvidence, receive_expected_file_recoverable,
    resume_expected_file, validate_receive_recovery_paths,
};
#[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
pub(super) use enabled::{validate_directory_cache_separation, verify_export_separation};

#[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
use enabled::directory::DirectoryProof;
#[cfg(all(test, feature = "manifest", feature = "persistent-recovery"))]
pub(super) use enabled::directory::observation::observe as observe_directory_cache;
#[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
pub use enabled::directory::{
    DirectoryRecoveryEvidence, receive_expected_directory_recoverable, resume_expected_directory,
};
