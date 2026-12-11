//! 发送和接收结果定义。
//!
//! 本文件定义：SendResult, ReceiveResult。

use crate::core::events::{TransferError, TransferErrorCode, TransferPhase};
use crate::core::progress::TransferEventEmitter;
use crate::core::shutdown::with_shutdown_deadline;
use crate::core::types::EntryType;
use iroh_blobs::{Hash, ticket::BlobTicket};
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::watch;

pub use crate::core::progress::SenderTransferStatus;

/// Opaque owner for an active send operation.
///
/// The handle exposes transfer metadata and lifecycle methods without leaking
/// the Router, blob store, or temporary-directory implementation details to
/// GUI and service callers.
pub struct SendHandle {
    inner: SendResult,
}

/// 已完成 TM1 导入后的清单摘要来源。
///
/// 这些字段来自同一次 Core 导入结果。邀请适配器不能用目录重新扫描结果替代它。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PreparedManifestSummary {
    pub root_kind: EntryType,
    pub entry_count: u64,
    pub file_count: u64,
    pub total_size_bytes: u64,
    pub manifest_bytes: u64,
    pub manifest_digest: [u8; 32],
}

/// Compatibility result with public metadata and ordered lifecycle methods.
///
/// Internal router and store resources are crate-owned. New clients should
/// use the opaque SendHandle and never clean these resources themselves.
pub struct SendResult {
    pub ticket: BlobTicket,
    pub hash: Hash,
    pub size: u64,
    pub entry_type: EntryType,
    pub(crate) file_count: u64,
    pub(crate) manifest_summary: Option<PreparedManifestSummary>,

    // CRITICAL: These fields must be kept alive for the duration of the share
    pub(crate) router: iroh::protocol::Router, // Keeps the server running and protocols active
    pub(crate) temp_tag: iroh_blobs::api::TempTag, // Prevents data from being garbage collected
    pub(crate) blobs_data_dir: PathBuf,        // Path for cleanup when share stops
    pub(crate) _progress_handle: n0_future::task::AbortOnDropHandle<anyhow::Result<()>>, // Keeps event channel open
    pub(crate) _store: iroh_blobs::store::fs::FsStore, // Keeps the blob storage alive
    pub(crate) transfer_status_rx: watch::Receiver<SenderTransferStatus>,
    pub(crate) transfer_status_tx: watch::Sender<SenderTransferStatus>,
    pub(crate) receiver_slot_rx: watch::Receiver<bool>,
    pub(crate) event_emitter: TransferEventEmitter,
    pub(crate) shutdown_signal_tx: watch::Sender<bool>,
    pub(crate) session_expiry_task: Option<n0_future::task::AbortOnDropHandle<()>>,
}

fn normalize_sender_cleanup_result(cleanup_result: std::io::Result<()>) -> anyhow::Result<()> {
    match cleanup_result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn finalize_sender_shutdown(
    shutdown_result: anyhow::Result<()>,
    cleanup_result: anyhow::Result<()>,
) -> anyhow::Result<()> {
    if let Err(error) = &cleanup_result {
        tracing::warn!(error = %error, "failed to clean sender temporary data dir");
    }
    shutdown_result
}

impl SendResult {
    /// Convert the legacy result into the stable lifecycle handle API.
    pub const fn into_handle(self) -> SendHandle {
        SendHandle { inner: self }
    }

    pub fn transfer_status(&self) -> SenderTransferStatus {
        *self.transfer_status_rx.borrow()
    }

    pub fn subscribe_transfer_status(&self) -> watch::Receiver<SenderTransferStatus> {
        self.transfer_status_rx.clone()
    }

    /// Arm a fixed sender lifetime only after endpoint readiness has completed.
    pub(crate) fn arm_session_lifetime(&mut self, lifetime: Option<Duration>) {
        let Some(lifetime) = lifetime else {
            return;
        };

        let router = self.router.clone();
        let shutdown_signal_tx = self.shutdown_signal_tx.clone();
        let transfer_status_tx = self.transfer_status_tx.clone();
        let event_emitter = self.event_emitter.clone();
        self.session_expiry_task = Some(n0_future::task::AbortOnDropHandle::new(tokio::spawn(
            async move {
                let mut shutdown_signal_rx = shutdown_signal_tx.subscribe();
                tokio::select! {
                    _ = tokio::time::sleep(lifetime) => {}
                    changed = shutdown_signal_rx.changed() => {
                        if changed.is_err() || *shutdown_signal_rx.borrow() {
                            return;
                        }
                    }
                }

                if *shutdown_signal_rx.borrow() {
                    return;
                }

                let _ = shutdown_signal_tx.send(true);
                match with_shutdown_deadline("expired sender router shutdown", async {
                    router.shutdown().await.map_err(anyhow::Error::from)
                })
                .await
                {
                    Ok(()) => event_emitter.emit_failed(TransferError::new(
                        TransferErrorCode::Timeout,
                        TransferPhase::Finalizing,
                        false,
                        "sender session lifetime expired",
                    )),
                    Err(_error) => {
                        tracing::warn!("failed to shut down expired sender session");
                        event_emitter
                            .emit_internal_failure("unable to shut down expired sender session");
                    }
                }
                let _ = transfer_status_tx.send(SenderTransferStatus::Expired);
            },
        )));
    }

    /// Shut down the active share, release store handles, and remove its temporary blob data.
    ///
    /// Iroh may need a few seconds to notify peers before closing an unhealthy QUIC
    /// connection. Wait for that shutdown so file-backed handles are released before
    /// removing the sender-owned directory.
    pub async fn shutdown(self) -> anyhow::Result<()> {
        self.settle(true, false).await
    }

    /// Cancel the active share and emit the mutually exclusive cancelled terminal event.
    pub async fn cancel(self) -> anyhow::Result<()> {
        self.settle(false, false).await
    }

    async fn settle(self, complete: bool, checked: bool) -> anyhow::Result<()> {
        let event_emitter = self.event_emitter.clone();
        let (shutdown, cleanup) = self.shutdown_resource_results().await;
        let result = if checked {
            // An invitation's joined Worker cannot report settlement when
            // removing the owned temporary directory actually failed.
            shutdown.and(cleanup)
        } else {
            // Preserve the published direct-Ticket compatibility contract.
            finalize_sender_shutdown(shutdown, cleanup)
        };
        match &result {
            Ok(()) if complete => event_emitter.emit_completed(),
            Ok(()) => event_emitter.emit_cancelled(),
            Err(_) => event_emitter.emit_failed(sender_finalization_error()),
        }
        result
    }

    /// Release sender resources without deciding the public session terminal state.
    pub(crate) async fn shutdown_resources(self) -> anyhow::Result<()> {
        let (shutdown, cleanup) = self.shutdown_resource_results().await;
        finalize_sender_shutdown(shutdown, cleanup)
    }

    async fn shutdown_resource_results(self) -> (anyhow::Result<()>, anyhow::Result<()>) {
        let Self {
            router,
            temp_tag,
            blobs_data_dir,
            _progress_handle,
            _store,
            session_expiry_task,
            shutdown_signal_tx,
            ..
        } = self;

        // Explicit close wins over a pending expiry and prevents the task from
        // acting after the owner has started ordered resource cleanup.
        drop(session_expiry_task);

        // Wake pending provider throttle waits before asking the router to close so
        // cancellation does not inherit the configured upload delay.
        let _ = shutdown_signal_tx.send(true);
        drop(temp_tag);
        let shutdown_result = with_shutdown_deadline("sender router shutdown", async {
            router.shutdown().await.map_err(anyhow::Error::from)
        })
        .await;

        // Windows cannot remove the blob directory while router/store handles still own files.
        drop(router);
        drop(_progress_handle);
        drop(_store);

        let cleanup_result =
            normalize_sender_cleanup_result(tokio::fs::remove_dir_all(&blobs_data_dir).await);
        (shutdown_result, cleanup_result)
    }
}

fn sender_finalization_error() -> TransferError {
    TransferError::new(
        TransferErrorCode::Internal,
        TransferPhase::Finalizing,
        false,
        "unable to finalize sender resources",
    )
}

impl SendHandle {
    /// Return the ticket that peers can use to receive this share.
    pub const fn ticket(&self) -> &BlobTicket {
        &self.inner.ticket
    }

    /// Return the collection hash advertised by the ticket.
    pub const fn hash(&self) -> Hash {
        self.inner.hash
    }

    /// Return the imported payload size in bytes.
    pub const fn size(&self) -> u64 {
        self.inner.size
    }

    /// Return the number of regular payload files in the imported collection.
    /// TM1 metadata/control entries are not counted.
    pub const fn file_count(&self) -> u64 {
        self.inner.file_count
    }

    /// Return whether the share represents a single file or a directory.
    pub const fn entry_type(&self) -> EntryType {
        self.inner.entry_type
    }

    /// 返回同一次 TM1 导入产生的清单摘要来源；非 TM1 发送返回 None。
    #[cfg(feature = "manifest")]
    pub const fn manifest_summary(&self) -> Option<PreparedManifestSummary> {
        self.inner.manifest_summary
    }

    /// Read the current aggregate sender status.
    pub fn transfer_status(&self) -> SenderTransferStatus {
        self.inner.transfer_status()
    }

    /// Subscribe to aggregate sender status changes without exposing internals.
    pub fn subscribe_transfer_status(&self) -> watch::Receiver<SenderTransferStatus> {
        self.inner.subscribe_transfer_status()
    }

    /// Observe the actual provider admission capacity for a signed retry.
    ///
    /// This is not a reservation, a release, or network authorization.
    /// A stopped provider must never report an available slot.
    #[doc(hidden)]
    pub fn receiver_slot_available(&self) -> anyhow::Result<bool> {
        anyhow::ensure!(
            !*self.inner.shutdown_signal_tx.borrow()
                && self.inner.receiver_slot_rx.has_changed().is_ok(),
            "receiver admission unavailable"
        );
        Ok(*self.inner.receiver_slot_rx.borrow())
    }

    /// Gracefully close the share and remove its temporary data.
    pub async fn close(self) -> anyhow::Result<()> {
        self.inner.shutdown().await
    }

    /// Cancel the share using the same ordered cleanup as `close`.
    pub async fn cancel(self) -> anyhow::Result<()> {
        self.inner.cancel().await
    }

    /// Close the share, requiring both router shutdown and directory cleanup.
    ///
    /// Internal invitation composition seam; legacy close semantics are unchanged.
    #[doc(hidden)]
    pub async fn close_checked(self) -> anyhow::Result<()> {
        self.inner.settle(true, true).await
    }

    /// Cancel the share, requiring both router shutdown and directory cleanup.
    #[doc(hidden)]
    pub async fn cancel_checked(self) -> anyhow::Result<()> {
        self.inner.settle(false, true).await
    }
}

/// 接收结果结构体。
#[derive(Debug)]
pub struct ReceiveResult {
    pub message: String,
    pub file_path: PathBuf,
}

#[cfg(test)]
mod tests {
    use super::{finalize_sender_shutdown, normalize_sender_cleanup_result};
    use crate::core::{
        events::{EventEmitter, TransferErrorCode, TransferEvent, TransferEventData},
        options::{ReceiveOptions, ReceiveRetryPolicy, RelayModeOption, SendOptions},
        progress::SenderTransferStatus,
        receiver, sender,
    };
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[derive(Default)]
    struct RecordingEmitter {
        events: Mutex<Vec<TransferEvent>>,
    }

    impl RecordingEmitter {
        fn events(&self) -> Vec<TransferEvent> {
            self.events.lock().expect("events lock").clone()
        }
    }

    impl EventEmitter for RecordingEmitter {
        fn emit(&self, event: &TransferEvent) {
            self.events.lock().expect("events lock").push(event.clone());
        }
    }

    #[test]
    fn normalize_sender_cleanup_result_ignores_not_found() {
        let err = std::io::Error::new(std::io::ErrorKind::NotFound, "missing dir");
        normalize_sender_cleanup_result(Err(err)).expect("not found should be ignored");
    }

    #[test]
    fn finalize_sender_shutdown_preserves_shutdown_error() {
        let shutdown_error = anyhow::anyhow!("shutdown failed");
        let cleanup_error = anyhow::anyhow!("cleanup failed");
        let err = finalize_sender_shutdown(Err(shutdown_error), Err(cleanup_error))
            .expect_err("shutdown error should be preserved");
        assert!(err.to_string().contains("shutdown failed"));
    }

    #[test]
    fn finalize_sender_shutdown_returns_ok_when_shutdown_succeeds() {
        finalize_sender_shutdown(Ok(()), Err(anyhow::anyhow!("cleanup failed")))
            .expect("cleanup errors should not fail successful shutdown");
    }

    // The cleanup target is crate-owned. Deliberately replace only that
    // private path with a test-owned regular file; no permissions tricks,
    // shared directory changes or production injection switches.
    async fn checked_cleanup_failure(complete: bool) {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source.bin");
        let blocked = root.path().join("not-a-directory");
        tokio::fs::write(&source, b"checked sender cleanup")
            .await
            .unwrap();
        tokio::fs::write(&blocked, b"fixture sentinel")
            .await
            .unwrap();
        let emitter = Arc::new(RecordingEmitter::default());
        let mut result = sender::send(
            source,
            SendOptions {
                relay_mode: RelayModeOption::Disabled,
                ..SendOptions::default()
            },
            Some(emitter.clone()),
        )
        .await
        .unwrap();
        let original = std::mem::replace(&mut result.blobs_data_dir, blocked.clone());
        let endpoint = result.router.endpoint().clone();
        let handle = result.into_handle();
        let settled = if complete {
            handle.close_checked().await
        } else {
            handle.cancel_checked().await
        };
        assert!(endpoint.is_closed());
        // The deliberate test path change must not leak the original data.
        tokio::fs::remove_dir_all(original).await.unwrap();
        assert!(settled.is_err());
        assert_eq!(tokio::fs::read(blocked).await.unwrap(), b"fixture sentinel");
        let events = emitter.events();
        assert_eq!(events.len(), 2);
        assert!(matches!(events[0].event, TransferEventData::Started));
        assert!(
            matches!(&events[1].event, TransferEventData::Failed { error }
            if error.code == TransferErrorCode::Internal
                && error.phase == crate::core::events::TransferPhase::Finalizing
                && !error.retryable
                && error.message == "unable to finalize sender resources")
        );
        assert_eq!(events[0].session_id, events[1].session_id);
    }

    #[tokio::test]
    async fn checked_sender_close_reports_actual_cleanup_failure() {
        checked_cleanup_failure(true).await;
    }

    #[tokio::test]
    async fn checked_sender_cancel_reports_actual_cleanup_failure() {
        checked_cleanup_failure(false).await;
    }

    #[tokio::test]
    async fn sender_shutdown_closes_endpoint_before_removing_blob_store() {
        let source_dir = tempfile::tempdir().expect("source directory");
        let source_file = source_dir.path().join("source.bin");
        tokio::fs::write(&source_file, b"shutdown cleanup")
            .await
            .expect("write source file");
        let options = SendOptions {
            relay_mode: RelayModeOption::Disabled,
            ..SendOptions::default()
        };
        let emitter = Arc::new(RecordingEmitter::default());

        let result = sender::send(source_file, options, Some(emitter.clone()))
            .await
            .expect("start sender");
        let blobs_data_dir = result.blobs_data_dir.clone();
        let endpoint = result.router.endpoint().clone();
        assert!(blobs_data_dir.exists());

        result.shutdown().await.expect("shutdown sender");

        assert!(endpoint.is_closed(), "shutdown should close the endpoint");
        assert!(!blobs_data_dir.exists());
        let events = emitter.events();
        assert!(matches!(events[0].event, TransferEventData::Started));
        assert!(matches!(events[1].event, TransferEventData::Completed));
        assert_eq!(events[0].session_id, events[1].session_id);
        assert_eq!([events[0].sequence, events[1].sequence], [1, 2]);
    }

    #[tokio::test]
    async fn sender_session_expires_after_ready_and_emits_timeout() {
        let source_dir = tempfile::tempdir().expect("source directory");
        let source_file = source_dir.path().join("expiry.bin");
        tokio::fs::write(&source_file, b"session expiry")
            .await
            .expect("write source file");
        let options = SendOptions {
            relay_mode: RelayModeOption::Disabled,
            session_lifetime: Some(Duration::from_millis(50)),
            ..SendOptions::default()
        };
        let emitter = Arc::new(RecordingEmitter::default());
        let result = sender::send(source_file, options, Some(emitter.clone()))
            .await
            .expect("start sender");
        let endpoint = result.router.endpoint().clone();
        let blobs_data_dir = result.blobs_data_dir.clone();
        let mut status_rx = result.subscribe_transfer_status();

        tokio::time::timeout(Duration::from_secs(2), async {
            while status_rx.changed().await.is_ok() {
                if *status_rx.borrow() == SenderTransferStatus::Expired {
                    return;
                }
            }
            panic!("sender status channel closed before expiry");
        })
        .await
        .expect("sender should expire after its fixed lifetime");

        assert!(endpoint.is_closed(), "expiry should close the endpoint");
        let events = emitter.events();
        assert!(matches!(
            events.last().map(|event| &event.event),
            Some(TransferEventData::Failed { error })
                if error.code == TransferErrorCode::Timeout
        ));

        result
            .shutdown()
            .await
            .expect("expired sender should still clean up");
        assert!(!blobs_data_dir.exists());
        assert_eq!(events[0].session_id, events[1].session_id);
    }

    #[tokio::test]
    async fn send_handle_cancel_emits_cancelled_and_orders_cleanup() {
        let source_dir = tempfile::tempdir().expect("source directory");
        let source_file = source_dir.path().join("handle.bin");
        tokio::fs::write(&source_file, b"opaque handle")
            .await
            .expect("write source file");
        let options = SendOptions {
            relay_mode: RelayModeOption::Disabled,
            ..SendOptions::default()
        };
        let emitter = Arc::new(RecordingEmitter::default());

        let result = sender::send(source_file, options, Some(emitter.clone()))
            .await
            .expect("start sender");
        let expected_ticket = result.ticket.clone();
        let expected_hash = result.hash;
        let expected_size = result.size;
        let expected_entry_type = result.entry_type;
        let blobs_data_dir = result.blobs_data_dir.clone();
        let endpoint = result.router.endpoint().clone();

        let handle = result.into_handle();
        assert_eq!(handle.ticket(), &expected_ticket);
        assert_eq!(handle.hash(), expected_hash);
        assert_eq!(handle.size(), expected_size);
        assert_eq!(handle.file_count(), 1);
        assert_eq!(handle.entry_type(), expected_entry_type);
        handle.cancel().await.expect("cancel sender handle");

        assert!(endpoint.is_closed(), "cancel should close the endpoint");
        assert!(!blobs_data_dir.exists());
        let events = emitter.events();
        assert!(matches!(events[0].event, TransferEventData::Started));
        assert!(matches!(events[1].event, TransferEventData::Cancelled));
        assert_eq!(events[0].session_id, events[1].session_id);
        assert_eq!([events[0].sequence, events[1].sequence], [1, 2]);
    }

    #[tokio::test]
    async fn send_handle_cancel_revokes_ticket_for_later_receives() {
        use tracing::instrument::WithSubscriber;
        use tracing_subscriber::fmt::format::FmtSpan;

        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_env_filter("sendmer::revocation_regression=info")
            .with_span_events(FmtSpan::NEW | FmtSpan::CLOSE)
            .with_test_writer()
            .finish();
        async {
            let source_dir = tempfile::tempdir().expect("source directory");
            let target_dir = tempfile::tempdir().expect("target directory");
            let source_file = source_dir.path().join("revoked.bin");
            tokio::fs::write(&source_file, b"revoked ticket")
                .await
                .expect("write source file");
            let options = SendOptions {
                relay_mode: RelayModeOption::Disabled,
                ..SendOptions::default()
            };

            let result = sender::send(source_file, options, None)
                .await
                .expect("start sender");
            let ticket = result.ticket.to_string();
            result.into_handle().cancel().await.expect("cancel sender");

            let receive_options = ReceiveOptions {
                output_dir: Some(target_dir.path().to_path_buf()),
                relay_mode: RelayModeOption::Disabled,
                retry_policy: ReceiveRetryPolicy {
                    size_fetch_retry_limit: 1,
                    size_fetch_backoff_ms: 0,
                    download_retry_limit: 1,
                    download_retry_backoff_ms: 0,
                    connect_timeout_ms: Some(100),
                    metadata_timeout_ms: Some(100),
                    download_idle_timeout_ms: Some(100),
                    ..ReceiveRetryPolicy::default()
                },
                ..ReceiveOptions::default()
            };
            let receive = tokio::time::timeout(
                Duration::from_secs(2),
                receiver::receive_with_events(ticket, receive_options, None),
            )
            .await
            .expect("revoked ticket should fail promptly")
            .expect_err("a cancelled sender must reject later receives");

            assert!(!target_dir.path().join("revoked.bin").exists());
            assert!(
                receive.to_string().contains("connect")
                    || receive.to_string().contains("sender")
                    || receive.to_string().contains("interrupted"),
                "revoked receive should report a connection failure: {receive:#}"
            );
        }
        .with_subscriber(subscriber)
        .await;
    }
}
