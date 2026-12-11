//! Test-only cancellation boundary driven by real export progress.

use std::future::{Future, pending};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

tokio::task_local! {
    static EXPORT_PROGRESS_BARRIER: Arc<Notify>;
}

/// Pause only the explicitly scoped test future. The normal export path,
/// including unrelated concurrent tests, never waits on this barrier.
pub(super) async fn pause_before_progress() {
    if EXPORT_PROGRESS_BARRIER
        .try_with(|barrier| barrier.notify_one())
        .is_ok()
    {
        pending::<()>().await;
    }
}

/// Cancel after a real export stream yields its first non-error progress
/// item, before it is consumed and before the final path is committed.
/// A fast store may have completed its copy already: the test proves the
/// cancellation/commit boundary, not a particular background scheduling order.
pub(in crate::core) async fn cancel_after_export_progress<F, T>(export: F)
where
    F: Future<Output = anyhow::Result<T>>,
{
    let reached = Arc::new(Notify::new());
    let export = EXPORT_PROGRESS_BARRIER.scope(Arc::clone(&reached), export);
    tokio::pin!(export);

    tokio::time::timeout(Duration::from_secs(10), async {
        tokio::select! {
            result = &mut export => match result {
                Ok(_) => panic!("export completed before progress barrier"),
                Err(error) => panic!("export failed before progress barrier: {error:#}"),
            },
            () = reached.notified() => {}
        }
    })
    .await
    .expect("export progress barrier was not reached");
    // Dropping the scoped future here cancels the outer export before commit.
}

#[tokio::test]
async fn scoped_barrier_cancels_immediately_ready_work_and_does_not_leak() {
    let reached = std::cell::Cell::new(false);
    let completed = std::cell::Cell::new(false);
    cancel_after_export_progress(async {
        reached.set(true);
        pause_before_progress().await;
        completed.set(true);
        Ok(())
    })
    .await;
    assert!(reached.get());
    assert!(!completed.get());

    tokio::time::timeout(Duration::from_secs(1), pause_before_progress())
        .await
        .expect("unscoped progress must not wait");
}

#[tokio::test]
#[should_panic(expected = "export completed before progress barrier")]
async fn rejects_completion_without_barrier() {
    cancel_after_export_progress(async { Ok(()) }).await;
}

#[tokio::test]
#[should_panic(expected = "export failed before progress barrier")]
async fn rejects_failure_without_barrier() {
    cancel_after_export_progress(async { Err::<(), _>(anyhow::anyhow!("fixture error")) }).await;
}
