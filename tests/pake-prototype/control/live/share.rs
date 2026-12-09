//! Sender Core resource ownership independent of blocking control I/O.
use super::{
    CANCEL_RATE, CORE_TIMEOUT, Config, CoreDiagnostics, Fault, SUMMARY_BYTES, Summary, io_error,
    payload, runtime,
};
use sendmer::{AddrInfoOptions, EntryType, RelayModeOption, SendHandle, SendOptions};
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};
use tokio::{
    runtime::Runtime,
    sync::{oneshot, watch},
    task::JoinHandle,
};
use zeroize::Zeroizing;

pub(in crate::control) struct Share {
    rt: Runtime,
    handle: Arc<Mutex<Option<SendHandle>>>,
    finish: Option<oneshot::Sender<bool>>,
    task: Option<JoinHandle<Result<bool, Fault>>>,
    summary: Summary,
}

impl Share {
    pub(in crate::control) fn start(
        config: &Config,
        stop: watch::Receiver<bool>,
    ) -> Result<Self, Fault> {
        let path = config.source();
        // A manually invoked ignored test cannot use this worker to send an
        // arbitrary file. Check the exact synthetic fixture and no symlink.
        let metadata = std::fs::symlink_metadata(&path).map_err(io_error)?;
        if !metadata.is_file()
            || metadata.len() != config.bytes() as u64
            || std::fs::read(&path).map_err(io_error)? != payload(config.bytes())
        {
            return Err(Fault::Setup);
        }
        let rt = runtime()?;
        let options = SendOptions {
            relay_mode: RelayModeOption::Disabled,
            ticket_type: AddrInfoOptions::Addresses,
            magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
            manifest_mode: config.manifest,
            max_files: NonZeroU64::new(1),
            max_total_size_bytes: NonZeroU64::new(config.bytes() as u64),
            max_upload_rate_bytes_per_sec: config.probe.as_ref().and(NonZeroU64::new(CANCEL_RATE)),
            ..Default::default()
        };
        let events: sendmer::AppHandle = config.probe.as_ref().map(|probe| {
            Arc::new(CoreDiagnostics::new(Some(probe.clone()))) as Arc<dyn sendmer::EventEmitter>
        });
        let handle = rt
            .block_on(async {
                tokio::time::timeout(
                    CORE_TIMEOUT,
                    sendmer::send_handle_with_events(path, options, events),
                )
                .await
            })
            .map_err(|_| Fault::Timeout)?
            .map_err(|_| Fault::Core)?;
        // Never claim a summary based on a requested rather than actual share.
        if handle.entry_type() != EntryType::File
            || handle.size() != config.bytes() as u64
            || handle.hash() != handle.ticket().hash()
        {
            let _ = rt.block_on(handle.cancel());
            return Err(Fault::Payload);
        }
        if let Some(probe) = &config.probe {
            probe.record_transfer(handle.ticket());
        }
        let summary = Summary {
            root_hash: *handle.hash().as_bytes(),
            size: handle.size(),
        };
        let handle = Arc::new(Mutex::new(Some(handle)));
        let (finish, decision) = oneshot::channel();
        let task = rt.spawn(finalize_on_signal(handle.clone(), stop, decision));
        Ok(Self {
            rt,
            handle,
            finish: Some(finish),
            task: Some(task),
            summary,
        })
    }

    pub(in crate::control) fn summary(&self) -> [u8; SUMMARY_BYTES] {
        self.summary.encode()
    }

    // Only the authorized protocol path reads the Ticket. The task may
    // already have consumed the handle in response to owner cancellation.
    pub(in crate::control) fn ticket(&self) -> Result<Zeroizing<Vec<u8>>, Fault> {
        let handle = self.handle.lock().map_err(|_| Fault::Core)?;
        let handle = handle.as_ref().ok_or(Fault::Revoked)?;
        Ok(Zeroizing::new(handle.ticket().to_string().into_bytes()))
    }

    pub(in crate::control) fn finish(mut self, success: bool) -> Result<(), Fault> {
        self.finish_inner(success)
    }

    fn finish_inner(&mut self, success: bool) -> Result<(), Fault> {
        let mut task = self.task.take().ok_or(Fault::Core)?;
        if let Some(finish) = self.finish.take() {
            // A closed receiver means the owner-stop path won already.
            let _ = finish.send(success);
        }
        let cancelled = self.rt.block_on(async {
            match tokio::time::timeout(CORE_TIMEOUT, &mut task).await {
                Ok(result) => result.map_err(|_| Fault::Core)?,
                Err(_) => {
                    // Preserve the existing deadline as a failure boundary,
                    // but never detach or abort a resource cleanup future.
                    let _ = task.await;
                    Err(Fault::Timeout)
                }
            }
        })?;
        if success && cancelled {
            return Err(Fault::Revoked);
        }
        Ok(())
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        if self.task.is_some() {
            let _ = self.finish_inner(false);
        }
    }
}

async fn wait_stop(mut stop: watch::Receiver<bool>) {
    loop {
        if *stop.borrow() || stop.changed().await.is_err() {
            return;
        }
    }
}

// The handle is taken exactly once; no lock is held during Core I/O.
// Owner cancellation no longer waits for the SMI3 reader to return.
async fn finalize_on_signal(
    handle: Arc<Mutex<Option<SendHandle>>>,
    stop: watch::Receiver<bool>,
    finish: oneshot::Receiver<bool>,
) -> Result<bool, Fault> {
    let success = tokio::select! {
        biased;
        _ = wait_stop(stop) => false,
        decision = finish => decision.unwrap_or(false),
    };
    let handle = handle
        .lock()
        .map_err(|_| Fault::Core)?
        .take()
        .ok_or(Fault::Core)?;
    if success {
        handle.close().await
    } else {
        handle.cancel().await
    }
    .map_err(|_| Fault::Core)?;
    Ok(!success)
}

// Direct resource-owner regression. There is no control socket and no finish
// decision before the stop; the real Core handle must be consumed by its task.
#[test]
fn owner_stop_cancels_live_share_without_control_io() {
    use super::Fixture;
    use std::time::{Duration, Instant};
    let fixture = Fixture::new_cancellation(false, false);
    let (stop, signal) = watch::channel(false);
    let share = Share::start(&fixture.config(), signal).unwrap();
    let deadline = Instant::now() + CORE_TIMEOUT;
    stop.send_replace(true);
    while !share.task.as_ref().unwrap().is_finished() {
        assert!(
            Instant::now() < deadline,
            "Core owner did not settle after stop"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(matches!(share.ticket(), Err(Fault::Revoked)));
    share.finish(false).unwrap();
    fixture.probe.as_ref().unwrap().verify_sender_cancelled();
}
