//! Refresh advisory checkpoints from iroh's verified local ranges, never telemetry.

use super::context::ReceiveContext;
use iroh_blobs::api::remote::LocalInfo;
use std::time::{Duration, Instant};

fn recovery_timing_start() -> Option<Instant> {
    (std::env::var_os("SENDMER_BENCH_RECOVERY_TIMINGS").as_deref()
        == Some(std::ffi::OsStr::new("1")))
    .then(Instant::now)
}

/// 输出恢复阶段耗时。默认关闭，避免把性能测量逻辑加入正常传输日志。
fn log_recovery_timing(operation: &'static str, started: Option<Instant>) {
    if let Some(started) = started {
        tracing::info!(
            target = "sendmer::recovery_benchmark",
            operation,
            elapsed_us = started.elapsed().as_micros() as u64,
            "recovery timing"
        );
    }
}

impl ReceiveContext {
    /// Bound metadata observation time. Recovery bookkeeping must not become
    /// a new unbounded dependency of network progress or cleanup.
    pub(super) async fn refresh_recovery(&self, processed: Option<u64>) {
        let Some(lease) = &self.cache_lease else {
            return;
        };
        if !lease.begin_checkpoint() {
            return;
        }
        let started = recovery_timing_start();
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            self.db.remote().local(self.hash_and_format()),
        )
        .await;
        log_recovery_timing("local", started);
        match result {
            Ok(Ok(local)) => self.checkpoint_recovery(&local, processed).await,
            _ => tracing::warn!("receive recovery observation unavailable; using blob store"),
        }
    }

    /// Commit submitted iroh metadata writes before publishing a live range
    /// summary. A process can otherwise die while the metadata transaction
    /// that references its verified blob files is still open.
    pub(super) async fn checkpoint_recovery(&self, local: &LocalInfo, processed: Option<u64>) {
        let Some(lease) = &self.cache_lease else {
            return;
        };
        if !lease.begin_checkpoint() {
            return;
        }
        let sync_started = recovery_timing_start();
        let result = tokio::time::timeout(Duration::from_secs(2), self.db.sync_db()).await;
        log_recovery_timing("sync_db", sync_started);
        match result {
            Ok(Ok(())) => {
                let journal_started = recovery_timing_start();
                lease.checkpoint_recovery(local, processed);
                log_recovery_timing("journal", journal_started);
            }
            _ => tracing::warn!("receive recovery metadata sync unavailable; using blob store"),
        }
    }
}
