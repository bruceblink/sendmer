//! Separately typed, opt-in directory recovery evidence. Never a signed grant.

use super::{
    CheckedReceiveResult, ReceiveContext, RecoveryAttempt, RecoveryPaths, RecoveryTerminalState,
    eligible_timeout, recovery_error, recovery_input_error, recovery_paths,
};
use crate::core::{
    events::AppHandle,
    options::ReceiveOptions,
    receive_cache::ReceiveCacheLease,
    receiver::entry::{
        ReceiveDirectoryExpectation, ReceiveExpectation, cancellation_requested,
        receive_expected_directory_attempt,
    },
    results::ReceiveResult,
    shutdown::with_shutdown_deadline,
    storage::load_fs_store,
};
use iroh_blobs::{BlobFormat, Hash, HashAndFormat, api::Store};
use std::path::{Path, PathBuf};
use tokio::sync::watch;

// Static stage labels only: never expose paths, hashes, tickets or underlying
// storage errors through tracing.
pub(in crate::core::receiver) fn diagnose<T>(
    stage: &'static str,
    result: anyhow::Result<T>,
) -> anyhow::Result<T> {
    if result.is_err() {
        tracing::warn!(stage, "directory recovery evidence stage failed");
    }
    result
}

pub(in crate::core::receiver) mod observation;
use observation::{DirectoryCacheObservation, observe};

pub(in crate::core::receiver) fn eligible_directory(
    context: &ReceiveContext,
    terminal: RecoveryTerminalState,
    error: &anyhow::Error,
) -> Option<ReceiveDirectoryExpectation> {
    if let Some(ReceiveExpectation::Directory(expected)) = context.expected
        && context.active_staging_dir.is_none()
        && eligible_timeout(terminal, error)
    {
        Some(expected)
    } else {
        None
    }
}

pub(in crate::core::receiver) struct DirectoryProof {
    entry: PathBuf,
    observation: DirectoryCacheObservation,
}

impl DirectoryProof {
    pub(in crate::core::receiver) async fn capture(
        entry: PathBuf,
        db: &Store,
        expected: ReceiveDirectoryExpectation,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            entry,
            observation: observe(db, expected).await?,
        })
    }

    pub(in crate::core::receiver) async fn verify(
        &self,
        entry: &Path,
        db: &Store,
        expected: ReceiveDirectoryExpectation,
    ) -> anyhow::Result<()> {
        if self.entry != entry || self.observation != observe(db, expected).await? {
            return Err(recovery_error());
        }
        Ok(())
    }
}

/// Non-cloneable local evidence from a strictly settled checked directory
/// receive. Contains neither the original Ticket nor any network authority.
pub struct DirectoryRecoveryEvidence {
    options: ReceiveOptions,
    expected: ReceiveDirectoryExpectation,
    ticket_digest: Hash,
    proof: DirectoryProof,
    paths: RecoveryPaths,
}

async fn reopen(
    options: &ReceiveOptions,
    expected: ReceiveDirectoryExpectation,
    proof: DirectoryProof,
) -> anyhow::Result<DirectoryProof> {
    let cache = options.receive_cache.as_ref().ok_or_else(recovery_error)?;
    let lease = diagnose(
        "reopen_lease",
        ReceiveCacheLease::open(
            cache,
            HashAndFormat {
                hash: Hash::from_bytes(expected.root_hash),
                format: BlobFormat::HashSeq,
            },
        ),
    )?;
    if lease.entry_dir() != proof.entry {
        return diagnose("reopen_entry", Err(recovery_error()));
    }
    let db: Store = diagnose("reopen_store", load_fs_store(lease.entry_dir()).await)?.into();
    let result = diagnose(
        "reopen_verify",
        proof.verify(lease.entry_dir(), &db, expected).await,
    );
    let shutdown = with_shutdown_deadline("directory recovery evidence store shutdown", async {
        db.shutdown().await.map_err(anyhow::Error::from)
    })
    .await;
    drop(db);
    diagnose("reopen_shutdown", shutdown)?;
    diagnose("reopen_preserve", lease.preserve())?;
    result?;
    Ok(proof)
}

/// Explicit trusted-adapter seam for local directory evidence.
///
/// Ordinary directory receives never capture evidence. Only a failed retryable transfer timeout, successful strict
/// cleanup and an unchanged, reopenable partial payload can yield evidence.
/// An evidence token is not permission to retry the invitation.
pub async fn receive_expected_directory_recoverable(
    ticket: &str,
    options: ReceiveOptions,
    expected: ReceiveDirectoryExpectation,
    events: AppHandle,
    cancellation: Option<watch::Receiver<bool>>,
) -> (CheckedReceiveResult, Option<DirectoryRecoveryEvidence>) {
    let paths = match recovery_paths(&options) {
        Ok(paths) => paths,
        Err(error) => return (Err(error), None),
    };
    let mut mode = RecoveryAttempt::CaptureDirectory;
    let result = receive_expected_directory_attempt(
        ticket,
        &options,
        expected,
        events,
        cancellation.clone(),
        &mut mode,
    )
    .await;
    let evidence = if let RecoveryAttempt::SettledDirectory(proof) = mode
        && result.is_err()
        && !cancellation_requested(cancellation.as_ref())
        && recovery_paths(&options).is_ok_and(|current| current == paths)
        && let Ok(proof) = reopen(&options, expected, proof).await
        && !cancellation_requested(cancellation.as_ref())
        && recovery_paths(&options).is_ok_and(|current| current == paths)
    {
        Some(DirectoryRecoveryEvidence {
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

/// Consume the original local evidence once.
///
/// A trusted adapter must first verify a directory-specific signed grant; no such adapter path is enabled
/// yet. Revalidate under the actual new cache lease before network GETs.
pub async fn resume_expected_directory(
    ticket: &str,
    evidence: DirectoryRecoveryEvidence,
    events: AppHandle,
    cancellation: Option<watch::Receiver<bool>>,
) -> anyhow::Result<ReceiveResult> {
    let DirectoryRecoveryEvidence {
        options,
        expected,
        ticket_digest,
        proof,
        paths,
    } = evidence;
    if Hash::new(ticket.as_bytes()) != ticket_digest || recovery_paths(&options)? != paths {
        return Err(recovery_input_error());
    }
    receive_expected_directory_attempt(
        ticket,
        &options,
        expected,
        events,
        cancellation,
        &mut RecoveryAttempt::ResumeDirectory(proof),
    )
    .await
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;
    use std::io::{self, Write};
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct TraceBuffer(Arc<Mutex<Vec<u8>>>);

    impl Write for TraceBuffer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn diagnostic_preserves_original_result() {
        assert_eq!(diagnose("capture", Ok(7)).unwrap(), 7);
        let error = diagnose::<()>("capture", Err(anyhow::anyhow!("original error"))).unwrap_err();
        assert_eq!(error.to_string(), "original error");
    }

    #[test]
    fn diagnostic_emits_static_stage_without_error_payload() {
        let buffer = TraceBuffer::default();
        let writer = buffer.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::WARN)
            .without_time()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            let secret = "synthetic-private-path-and-ticket";
            let error = diagnose::<()>("reopen_store", Err(anyhow::anyhow!(secret))).unwrap_err();
            assert_eq!(error.to_string(), secret);
            assert_eq!(diagnose("capture", Ok(7)).unwrap(), 7);
        });
        let log = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("directory recovery evidence stage failed"));
        assert!(log.contains("reopen_store"));
        assert!(!log.contains("synthetic-private-path-and-ticket"));
        assert!(!log.contains("capture"));
    }
}
