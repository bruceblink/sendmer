//! Opt-in checked receive and one consuming retry seam.
use super::{ReceiveContext, RecoveryAttempt, RecoveryTerminalState};
use crate::core::receiver::{
    entry::{ReceiveExpectation, ReceiveFileExpectation, receive_expected_attempt},
    errors::receive_failure,
};
use crate::core::{
    events::{AppHandle, TransferErrorCode, TransferPhase, classified_transfer_error},
    options::ReceiveOptions,
    receive_cache::ReceiveCacheLease,
    results::ReceiveResult,
    shutdown::with_shutdown_deadline,
    storage::load_fs_store,
};
use iroh_blobs::{
    BlobFormat, Hash, HashAndFormat,
    api::{Store, remote::LocalInfo},
    protocol::GetRequest,
};
use std::{path::PathBuf, time::Duration};
use tokio::sync::watch;

pub(in crate::core::receiver) mod directory;
mod paths;
use paths::RecoveryPaths;

pub(super) fn eligible_failure(
    context: &ReceiveContext,
    terminal: RecoveryTerminalState,
    error: &anyhow::Error,
) -> bool {
    // Only the explicit transfer idle watchdog is accepted initially.
    // Generic retryable protocol errors can include local quota/storage
    // failures; never infer eligibility from their fallback classification.
    matches!(context.expected, Some(ReceiveExpectation::File(_)))
        && context.active_staging_dir.is_none()
        && eligible_timeout(terminal, error)
}

fn eligible_timeout(terminal: RecoveryTerminalState, error: &anyhow::Error) -> bool {
    terminal == RecoveryTerminalState::Failed
        && classified_transfer_error(error).is_some_and(|details| {
            details.code == TransferErrorCode::Timeout
                && details.phase == TransferPhase::Transferring
                && details.retryable
        })
}

pub(super) fn recovery_error() -> anyhow::Error {
    receive_failure(
        anyhow::anyhow!("receive recovery evidence unavailable"),
        TransferErrorCode::Filesystem,
        TransferPhase::Preparing,
        false,
        "receive recovery evidence unavailable",
    )
}

fn recovery_input_error() -> anyhow::Error {
    receive_failure(
        anyhow::anyhow!("invalid receive recovery input"),
        TransferErrorCode::InvalidInput,
        TransferPhase::Preparing,
        false,
        "invalid receive recovery input",
    )
}

pub(super) async fn inspect_local(db: &Store, hash: HashAndFormat) -> anyhow::Result<LocalInfo> {
    tokio::time::timeout(Duration::from_secs(2), db.remote().local(hash))
        .await
        .map_err(|_| recovery_error())?
        .map_err(|_| recovery_error())
}

pub(in crate::core::receiver) struct ResumeProof {
    pub(super) entry: PathBuf,
    verified: u64,
    missing: GetRequest,
}

impl ResumeProof {
    pub(super) fn new(entry: PathBuf, local: &LocalInfo) -> Option<Self> {
        let verified = local.local_bytes();
        if verified == 0 || local.is_complete() {
            return None;
        }
        Some(Self {
            entry,
            verified,
            missing: local.missing(),
        })
    }

    pub(super) fn matches(&self, local: &LocalInfo) -> bool {
        !local.is_complete()
            && local.local_bytes() == self.verified
            && local.missing() == self.missing
    }
}

/// The existing Core receive result used by the opt-in adapter seam.
pub type CheckedReceiveResult = anyhow::Result<ReceiveResult>;

/// Non-cloneable local evidence from a settled checked receive.
///
/// Does not contain a Ticket, signing key, snapshot assertion, or network permission.
/// Only a trusted adapter may consume this after verifying its original grant.
pub struct ReceiveRecoveryEvidence {
    options: ReceiveOptions,
    expected: ReceiveFileExpectation,
    ticket_digest: Hash,
    proof: ResumeProof,
    paths: RecoveryPaths,
}

async fn reopen(
    options: &ReceiveOptions,
    expected: ReceiveFileExpectation,
    proof: ResumeProof,
) -> anyhow::Result<ResumeProof> {
    let cache = options.receive_cache.as_ref().ok_or_else(recovery_error)?;
    let hash = HashAndFormat {
        hash: Hash::from_bytes(expected.root_hash),
        format: BlobFormat::HashSeq,
    };
    let lease = ReceiveCacheLease::open(cache, hash)?;
    if lease.entry_dir() != proof.entry {
        return Err(recovery_error());
    }
    let db: Store = load_fs_store(lease.entry_dir()).await?.into();
    // Observe the reopened verified ranges, never recovery.json or progress.
    // A concurrent writer or late store update must not change the evidence.
    let result = inspect_local(&db, hash).await.and_then(|local| {
        if proof.matches(&local) {
            Ok(proof)
        } else {
            Err(recovery_error())
        }
    });
    let shutdown = with_shutdown_deadline("recovery evidence store shutdown", async {
        db.shutdown().await.map_err(anyhow::Error::from)
    })
    .await;
    drop(db);
    shutdown?;
    lease.preserve()?;
    result
}

fn recovery_paths(options: &ReceiveOptions) -> anyhow::Result<RecoveryPaths> {
    let output = options
        .output_dir
        .as_ref()
        .ok_or_else(recovery_input_error)?;
    let cache = options
        .receive_cache
        .as_ref()
        .ok_or_else(recovery_input_error)?;
    cache.validate().map_err(|_| recovery_input_error())?;
    RecoveryPaths::resolve(output, &cache.root_dir).map_err(|_| recovery_input_error())
}

/// Read-only validation of the local invitation recovery directories.
///
/// Reject overlapping or ambiguous paths before authentication or cache setup.
/// The caller must still control these directories for the duration of transfer.
pub fn validate_receive_recovery_paths(options: &ReceiveOptions) -> anyhow::Result<()> {
    recovery_paths(options).map(drop)
}

pub(in crate::core::receiver) fn validate_directory_cache_separation(
    output: &std::path::Path,
    cache: &std::path::Path,
) -> anyhow::Result<()> {
    let cache = std::path::absolute(cache).map_err(|_| recovery_input_error())?;
    RecoveryPaths::resolve(output, &cache)
        .map(drop)
        .map_err(|_| recovery_input_error())
}

pub(in crate::core::receiver) fn verify_export_separation(
    output: &std::path::Path,
    cache: &std::path::Path,
) -> anyhow::Result<()> {
    RecoveryPaths::resolve(output, cache)
        .map(drop)
        .map_err(|_| {
            receive_failure(
                anyhow::anyhow!("receive output overlaps or cannot be separated from cache"),
                TransferErrorCode::Filesystem,
                TransferPhase::Exporting,
                false,
                "receive output and cache directories must be separate",
            )
        })
}

/// First checked attempt, opt-in only.
///
/// The primary result remains authoritative. An evidence token requires a
/// settled retryable transfer idle timeout and an actually reopenable partial cache. No user cancellation grants a retry.
/// Absolute output/cache paths avoid changing targets across attempts.
pub async fn receive_expected_file_recoverable(
    ticket: &str,
    options: ReceiveOptions,
    expected: ReceiveFileExpectation,
    events: AppHandle,
    cancellation: Option<watch::Receiver<bool>>,
) -> (CheckedReceiveResult, Option<ReceiveRecoveryEvidence>) {
    let paths = match recovery_paths(&options) {
        Ok(paths) => paths,
        Err(error) => return (Err(error), None),
    };
    let mut mode = RecoveryAttempt::Capture;
    let result = receive_expected_attempt(
        ticket,
        &options,
        expected,
        events,
        cancellation.clone(),
        &mut mode,
    )
    .await;
    let evidence = if let RecoveryAttempt::Settled(proof) = mode
        && result.is_err()
        && !super::super::entry::cancellation_requested(cancellation.as_ref())
        && recovery_paths(&options).is_ok_and(|current| current == paths)
    {
        reopen(&options, expected, proof)
            .await
            .ok()
            .filter(|_| !super::super::entry::cancellation_requested(cancellation.as_ref()))
            .map(|proof| ReceiveRecoveryEvidence {
                options,
                expected,
                ticket_digest: Hash::new(ticket.as_bytes()),
                proof,
                paths,
            })
    } else {
        None
    };
    (result, evidence)
}

/// Consume exactly one local evidence token.
///
/// The adapter must first verify the original signed ResumeGrant.
/// Revalidate identical missing ranges under the new exclusive cache lease before sending any payload request.
/// No further evidence token is produced by this call.
pub async fn resume_expected_file(
    ticket: &str,
    evidence: ReceiveRecoveryEvidence,
    events: AppHandle,
    cancellation: Option<watch::Receiver<bool>>,
) -> anyhow::Result<ReceiveResult> {
    let ReceiveRecoveryEvidence {
        options,
        expected,
        ticket_digest,
        proof,
        paths,
    } = evidence;
    if Hash::new(ticket.as_bytes()) != ticket_digest || recovery_paths(&options)? != paths {
        return Err(recovery_input_error());
    }
    receive_expected_attempt(
        ticket,
        &options,
        expected,
        events,
        cancellation,
        &mut RecoveryAttempt::Resume(proof),
    )
    .await
}

#[cfg(test)]
mod tests;
