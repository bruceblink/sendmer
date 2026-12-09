//! Real Core API handoff for synthetic temporary-file shares.
//! The sender process owns the only live SendHandle and exports its Ticket
//! only after the PAKE approval gate. No live Ticket is printed or provisioned.
use super::wire::{Fault, Wire};
use iroh_blobs::{BlobFormat, ticket::BlobTicket};
use sendmer::{ReceiveCacheOptions, ReceiveLimits, ReceiveOptions, RelayModeOption};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use tokio::{runtime::Runtime, sync::watch};

const FILE_NAME: &str = "pake-fixture.bin";
const BYTES: usize = 128 * 1024 + 13;
const CANCEL_BYTES: usize = 2 * 1024 * 1024 + 13;
const SURVIVOR_BYTES: usize = 1024 * 1024 + 13;
const CANCEL_RATE: u64 = 128 * 1024;
const PARTIAL_PROGRESS: u64 = 256 * 1024;
const CORE_TIMEOUT: Duration = Duration::from_secs(20);
const SUMMARY_BYTES: usize = 50;

fn payload(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| (i % 251) as u8).collect()
}

fn io_error(_: std::io::Error) -> Fault {
    Fault::Core
}

mod probe;
mod resume;
use probe::{CoreProbe, ProbeMode};

// Preserve only stable error categories, never the Ticket, paths or error chain.
struct CoreDiagnostics {
    probe: Option<Arc<CoreProbe>>,
    cancelled: AtomicBool,
}

impl CoreDiagnostics {
    fn new(probe: Option<Arc<CoreProbe>>) -> Self {
        Self {
            probe,
            cancelled: AtomicBool::new(false),
        }
    }
}

impl sendmer::EventEmitter for CoreDiagnostics {
    fn emit(&self, event: &sendmer::TransferEventEnvelope) {
        if let sendmer::TransferEventData::Failed { error } = &event.event {
            eprintln!(
                "pake_live_core_error code={:?} phase={:?}",
                error.code, error.phase
            );
        }
        if matches!(event.event, sendmer::TransferEventData::Cancelled) {
            self.cancelled.store(true, Ordering::Release);
        }
        if let Some(probe) = &self.probe {
            probe.observe(event);
        }
    }
}

fn runtime() -> Result<Runtime, Fault> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(io_error)
}

#[derive(Clone, Copy)]
pub(super) struct Summary {
    root_hash: [u8; 32],
    size: u64,
}

impl Summary {
    fn encode(self) -> [u8; SUMMARY_BYTES] {
        let mut bytes = [0; SUMMARY_BYTES];
        bytes[0] = 1; // schema
        bytes[1] = 1; // regular-file root
        bytes[2..10].copy_from_slice(&1_u64.to_be_bytes());
        bytes[10..18].copy_from_slice(&self.size.to_be_bytes());
        bytes[18..].copy_from_slice(&self.root_hash);
        bytes
    }

    fn decode(bytes: &[u8], expected_bytes: u64) -> Result<Self, Fault> {
        if bytes.len() != SUMMARY_BYTES || bytes[..2] != [1, 1] {
            return Err(Fault::Payload);
        }
        let count = u64::from_be_bytes(bytes[2..10].try_into().unwrap());
        let size = u64::from_be_bytes(bytes[10..18].try_into().unwrap());
        if count != 1 || size != expected_bytes {
            return Err(Fault::Payload);
        }
        Ok(Self {
            root_hash: bytes[18..].try_into().unwrap(),
            size,
        })
    }

    fn validate_ticket(self, ticket: &BlobTicket) -> Result<(), Fault> {
        if ticket.format() != BlobFormat::HashSeq || ticket.hash().as_bytes() != &self.root_hash {
            return Err(Fault::Payload);
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(super) struct Config {
    root: PathBuf,
    manifest: bool,
    probe: Option<Arc<CoreProbe>>,
}

impl Config {
    pub(super) fn from_local_input() -> Result<Option<Self>, Fault> {
        let mode = std::env::var("SENDMER_PAKE_TEST_TRANSFER").map_err(|_| Fault::Setup)?;
        let (manifest, probe_mode) = match mode.as_str() {
            "fixture" => return Ok(None),
            "legacy" => (false, None),
            "tm1" => (true, None),
            "legacy-cancel-receiver" => (false, Some(ProbeMode::ReceiverCancel)),
            "tm1-cancel-receiver" => (true, Some(ProbeMode::ReceiverCancel)),
            "legacy-cancel-sender" => (false, Some(ProbeMode::SenderCancel)),
            "tm1-cancel-sender" => (true, Some(ProbeMode::SenderCancel)),
            "legacy-survivor" => (false, Some(ProbeMode::Complete)),
            "tm1-survivor" => (true, Some(ProbeMode::Complete)),
            "legacy-resume" => (false, Some(ProbeMode::Resume)),
            "tm1-resume" => (true, Some(ProbeMode::Resume)),
            _ => return Err(Fault::Setup),
        };
        let root = PathBuf::from(std::env::var_os("SENDMER_PAKE_TEST_ROOT").ok_or(Fault::Setup)?);
        if !root.is_dir() {
            return Err(Fault::Setup);
        }
        let probe = probe_mode.map(|mode| Arc::new(CoreProbe::new(root.clone(), mode)));
        Ok(Some(Self {
            root,
            manifest,
            probe,
        }))
    }

    fn bytes(&self) -> usize {
        match self.probe.as_ref().map(|probe| probe.mode()) {
            Some(ProbeMode::Complete | ProbeMode::Resume) => SURVIVOR_BYTES,
            Some(_) => CANCEL_BYTES,
            None => BYTES,
        }
    }

    fn source(&self) -> PathBuf {
        self.root.join("source").join(FILE_NAME)
    }
    fn output(&self) -> PathBuf {
        self.root.join("output")
    }
    fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub(super) fn check_summary(&self, bytes: &[u8]) -> Result<Summary, Fault> {
        Summary::decode(bytes, self.bytes() as u64)
    }

    pub(super) fn resume_enabled(&self) -> bool {
        self.probe
            .as_ref()
            .is_some_and(|probe| probe.mode() == ProbeMode::Resume)
    }

    pub(super) fn receive(
        &self,
        summary: Summary,
        ticket_bytes: &[u8],
        wire: &mut Wire,
        authorize: impl FnOnce(&mut Wire) -> Result<(), Fault>,
    ) -> Result<(), Fault> {
        let text = std::str::from_utf8(ticket_bytes).map_err(|_| Fault::Payload)?;
        let ticket: BlobTicket = text.parse().map_err(|_| Fault::Payload)?;
        summary.validate_ticket(&ticket)?;
        if let Some(probe) = &self.probe {
            probe.record_transfer(&ticket);
        }
        let options = self.receive_options();
        let limits = ReceiveLimits {
            max_files: NonZeroU64::new(1),
            max_total_size_bytes: NonZeroU64::new(summary.size),
        };
        if self.resume_enabled() {
            return resume::receive(
                self,
                wire,
                text,
                ticket.hash_and_format(),
                limits,
                authorize,
            );
        }
        let rt = runtime()?;
        let cancel = self
            .probe
            .as_ref()
            .map_or_else(|| watch::channel(false).0, |probe| probe.cancel_sender());
        let diagnostics = Arc::new(CoreDiagnostics::new(self.probe.clone()));
        let result = rt.block_on(async {
            let transfer = sendmer::receive_with_limits_and_cancellation(
                text.to_owned(),
                options,
                limits,
                Some(diagnostics.clone()),
                Some(cancel.subscribe()),
            );
            tokio::pin!(transfer);
            let (result, deadline_requested) = tokio::select! {
                biased;
                result = &mut transfer => (result, false),
                _ = tokio::time::sleep(CORE_TIMEOUT) => {
                    // Request cooperative cancellation, then await Core cleanup.
                    // A transport failure may already be finalizing; do not
                    // overwrite it with a timeout just because cleanup is slow.
                    eprintln!("pake_live_core_evidence receive_deadline_requested");
                    cancel.send_replace(true);
                    (transfer.await, true)
                }
            };
            result.map_err(|_| {
                if diagnostics.cancelled.load(Ordering::Acquire) {
                    if deadline_requested {
                        Fault::Timeout
                    } else {
                        Fault::Cancelled
                    }
                } else {
                    Fault::Core
                }
            })
        });
        if let Some(probe) = &self.probe {
            probe.write_receiver_evidence(result.as_ref().map(|_| ()).map_err(|fault| *fault))?;
        }
        let result = result?;
        if result.file_path != self.output().join(FILE_NAME) {
            return Err(Fault::Core);
        }
        self.verify_output()
    }

    fn receive_options(&self) -> ReceiveOptions {
        // Only the bounded, approved file share is permitted to enter Core.
        let mut options = ReceiveOptions {
            output_dir: Some(self.output()),
            relay_mode: RelayModeOption::Disabled,
            magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
            receive_cache: Some(ReceiveCacheOptions::new(self.cache())),
            ..Default::default()
        };
        if self.probe.is_some() {
            // Test-only bounded retry/deadline profile. The normal fixture's
            // receive options are unchanged.
            options.retry_policy = sendmer::ReceiveRetryPolicy {
                size_fetch_retry_limit: 1,
                download_retry_limit: 1,
                size_fetch_backoff_ms: 0,
                download_retry_backoff_ms: 0,
                connect_timeout_ms: Some(5000),
                metadata_timeout_ms: Some(5000),
                download_idle_timeout_ms: Some(5000),
                ..Default::default()
            };
        }
        options
    }

    fn verify_output(&self) -> Result<(), Fault> {
        let target = self.output().join(FILE_NAME);
        if !target.is_file() || std::fs::read(&target).map_err(io_error)? != payload(self.bytes()) {
            return Err(Fault::Core);
        }
        // Assert no partial/staging output and that persistent receive-cache
        // was actually opened, then removed its completed v1 entry.
        if std::fs::read_dir(self.output()).map_err(io_error)?.count() != 1
            || std::fs::read_dir(self.cache().join("v1"))
                .map_err(io_error)?
                .count()
                != 0
        {
            return Err(Fault::Core);
        }
        Ok(())
    }
}

mod share;
pub(super) use share::Share;

// The parent prepares a temporary file and passes no Ticket to either peer.
pub(super) struct Fixture {
    dir: tempfile::TempDir,
    pub(super) manifest: bool,
    probe: Option<Arc<CoreProbe>>,
}

impl Fixture {
    pub(super) fn new(manifest: bool) -> Self {
        Self::create(manifest, None)
    }

    pub(super) fn new_cancellation(manifest: bool, local_cancel: bool) -> Self {
        Self::create(manifest, Some(ProbeMode::cancellation(local_cancel)))
    }

    pub(super) fn new_survivor(manifest: bool) -> Self {
        Self::create(manifest, Some(ProbeMode::Complete))
    }

    pub(super) fn new_resume(manifest: bool) -> Self {
        Self::create(manifest, Some(ProbeMode::Resume))
    }

    fn create(manifest: bool, mode: Option<ProbeMode>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let probe = mode.map(|mode| Arc::new(CoreProbe::new(dir.path().to_path_buf(), mode)));
        let fixture = Self {
            dir,
            manifest,
            probe,
        };
        let config = fixture.config();
        std::fs::create_dir(config.root.join("source")).unwrap();
        std::fs::create_dir(config.output()).unwrap();
        std::fs::write(config.source(), payload(config.bytes())).unwrap();
        fixture
    }

    pub(super) fn config(&self) -> Config {
        Config {
            root: self.root().to_path_buf(),
            manifest: self.manifest,
            probe: self.probe.clone(),
        }
    }

    pub(super) fn root(&self) -> &Path {
        self.dir.path()
    }

    pub(super) fn transfer_mode(&self) -> &'static str {
        match (self.manifest, self.probe.as_ref().map(|probe| probe.mode())) {
            (false, None) => "legacy",
            (true, None) => "tm1",
            (false, Some(ProbeMode::ReceiverCancel)) => "legacy-cancel-receiver",
            (true, Some(ProbeMode::ReceiverCancel)) => "tm1-cancel-receiver",
            (false, Some(ProbeMode::SenderCancel)) => "legacy-cancel-sender",
            (true, Some(ProbeMode::SenderCancel)) => "tm1-cancel-sender",
            (false, Some(ProbeMode::Complete)) => "legacy-survivor",
            (true, Some(ProbeMode::Complete)) => "tm1-survivor",
            (false, Some(ProbeMode::Resume)) => "legacy-resume",
            (true, Some(ProbeMode::Resume)) => "tm1-resume",
        }
    }

    pub(super) fn wait_partial(&self, deadline: Instant) {
        self.probe
            .as_ref()
            .expect("cancellation fixture")
            .wait_partial(deadline);
    }

    pub(super) fn release_survivor(&self) {
        self.probe
            .as_ref()
            .expect("survivor fixture")
            .release_survivor();
    }

    pub(super) fn verify_completed(&self) {
        self.probe
            .as_ref()
            .expect("survivor fixture")
            .verify_completed();
        self.verify(true);
    }

    pub(super) fn wait_resume_ready(&self, deadline: Instant) {
        resume::wait_ready(self.root(), deadline);
    }

    pub(super) fn release_resume(&self) {
        resume::release(self.root());
    }

    pub(super) fn hold_after_resume_grant(&self) {
        resume::hold_after_grant(self.root());
    }

    pub(super) fn wait_resume_granted(&self, deadline: Instant) {
        resume::wait_granted(self.root(), deadline);
    }

    pub(super) fn release_resume_grant(&self) {
        resume::release_grant(self.root());
    }

    pub(super) fn observe_resumed_progress(&self) {
        std::fs::write(self.root().join("observe-resumed-progress"), b"observe\n").unwrap();
    }

    pub(super) fn wait_resumed_progress(&self, deadline: Instant) {
        resume::wait_marker(self.root(), "resumed-progress", deadline)
            .expect("actual resumed progress");
    }

    pub(super) fn hold_before_resume_receipt(&self) {
        std::fs::write(self.root().join("hold-before-receipt"), b"hold\n").unwrap();
    }

    pub(super) fn wait_resume_completed(&self, deadline: Instant) {
        resume::wait_marker(self.root(), "resume-completed", deadline)
            .expect("actual completed resume");
    }

    pub(super) fn release_resume_receipt(&self) {
        assert!(self.root().join("resume-completed").is_file());
        std::fs::write(self.root().join("release-before-receipt"), b"continue\n").unwrap();
    }

    pub(super) fn verify_resumed_interrupted(&self, result: &str) {
        let transfer = self
            .probe
            .as_ref()
            .expect("resume fixture")
            .verify_resume_sender(false);
        resume::verify_interrupted_attempt(self, transfer, result);
    }

    pub(super) fn verify_completed_but_revoked(&self) {
        self.probe
            .as_ref()
            .expect("resume fixture")
            .verify_resume_sender(false);
        resume::verify_completed(self);
        self.verify(true);
    }

    pub(super) fn verify_resumed(&self) {
        self.probe
            .as_ref()
            .expect("resume fixture")
            .verify_resume_sender(true);
        resume::verify_completed(self);
        self.verify(true);
    }

    pub(super) fn verify_resume_stopped(&self) {
        let transfer = self
            .probe
            .as_ref()
            .expect("resume fixture")
            .verify_resume_sender(false);
        resume::verify_stopped(self, transfer);
    }

    pub(super) fn verify(&self, delivered: bool) {
        let config = self.config();
        if delivered {
            assert_eq!(config.verify_output(), Ok(()));
        } else {
            assert_eq!(std::fs::read_dir(config.output()).unwrap().count(), 0);
            assert!(
                !config.cache().exists(),
                "rejection must precede Core receive"
            );
        }
    }

    // Verify the actual persistent store is reopenable and incomplete after
    // Core has returned, rather than treating a cancellation event as proof
    // of resource cleanup or of missing-range preservation.
    pub(super) fn verify_interrupted(&self, local_cancel: bool) {
        let config = self.config();
        let transfer = self
            .probe
            .as_ref()
            .expect("cancellation fixture")
            .verify_interrupted(local_cancel);
        assert_eq!(std::fs::read_dir(config.output()).unwrap().count(), 0);
        let entry = config
            .cache()
            .join("v1")
            .join(format!("1-{}", transfer.hash.to_hex()));
        assert!(entry.join("manifest.json").is_file());
        assert!(entry.join("blobs.db").is_file());
        runtime().unwrap().block_on(async {
            let report = sendmer::prune_receive_cache(config.cache()).await.unwrap();
            assert_eq!(report.retained_entries, 1);
            assert_eq!(report.active_entries, 0);
            let store = iroh_blobs::store::fs::FsStore::load(&entry).await.unwrap();
            let local = store.remote().local(transfer).await.unwrap();
            assert!(!local.is_complete());
            assert!(local.local_bytes() >= PARTIAL_PROGRESS / 2);
            assert_ne!(
                local.missing(),
                iroh_blobs::protocol::GetRequest::all(transfer.hash)
            );
            store.shutdown().await.unwrap();
        });
    }
}

#[test]
fn live_summary_rejects_unbounded_size_and_truncation() {
    use iroh_blobs::Hash;
    // The real process matrix also checks actual Ticket/hash mismatches.
    let summary = Summary {
        root_hash: *Hash::new(b"approved").as_bytes(),
        size: BYTES as u64,
    };
    let bytes = summary.encode();
    assert!(Summary::decode(&bytes, BYTES as u64).is_ok());
    let mut invalid = bytes;
    invalid[10] = 0xff;
    assert!(matches!(
        Summary::decode(&invalid, BYTES as u64),
        Err(Fault::Payload)
    ));
    assert!(matches!(
        Summary::decode(&bytes[..49], BYTES as u64),
        Err(Fault::Payload)
    ));
}
