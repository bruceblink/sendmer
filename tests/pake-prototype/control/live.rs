//! Real Core API handoff for synthetic temporary-file shares.
//! The sender process owns the only live SendHandle and exports its Ticket
//! only after the PAKE approval gate. No live Ticket is printed or provisioned.
use super::wire::Fault;
use iroh_blobs::{BlobFormat, ticket::BlobTicket};
use sendmer::{
    AddrInfoOptions, EntryType, ReceiveCacheOptions, ReceiveLimits, ReceiveOptions,
    RelayModeOption, SendHandle, SendOptions,
};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use tokio::{runtime::Runtime, sync::watch};
use zeroize::Zeroizing;

const FILE_NAME: &str = "pake-fixture.bin";
const BYTES: usize = 128 * 1024 + 13;
const CANCEL_BYTES: usize = 2 * 1024 * 1024 + 13;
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
use probe::CoreProbe;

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
        let (manifest, cancel_on_progress) = match mode.as_str() {
            "fixture" => return Ok(None),
            "legacy" => (false, None),
            "tm1" => (true, None),
            "legacy-cancel-receiver" => (false, Some(true)),
            "tm1-cancel-receiver" => (true, Some(true)),
            "legacy-cancel-sender" => (false, Some(false)),
            "tm1-cancel-sender" => (true, Some(false)),
            _ => return Err(Fault::Setup),
        };
        let root = PathBuf::from(std::env::var_os("SENDMER_PAKE_TEST_ROOT").ok_or(Fault::Setup)?);
        if !root.is_dir() {
            return Err(Fault::Setup);
        }
        let probe = cancel_on_progress.map(|local| Arc::new(CoreProbe::new(root.clone(), local)));
        Ok(Some(Self {
            root,
            manifest,
            probe,
        }))
    }

    fn bytes(&self) -> usize {
        if self.probe.is_some() {
            CANCEL_BYTES
        } else {
            BYTES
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

    pub(super) fn receive(&self, summary: Summary, ticket_bytes: &[u8]) -> Result<(), Fault> {
        let text = std::str::from_utf8(ticket_bytes).map_err(|_| Fault::Payload)?;
        let ticket: BlobTicket = text.parse().map_err(|_| Fault::Payload)?;
        summary.validate_ticket(&ticket)?;
        if let Some(probe) = &self.probe {
            probe.record_transfer(&ticket);
        }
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
        let limits = ReceiveLimits {
            max_files: NonZeroU64::new(1),
            max_total_size_bytes: NonZeroU64::new(summary.size),
        };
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

pub(super) struct Share {
    rt: Runtime,
    handle: SendHandle,
    summary: Summary,
}

impl Share {
    pub(super) fn start(config: &Config) -> Result<Self, Fault> {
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
        Ok(Self {
            rt,
            handle,
            summary,
        })
    }

    pub(super) fn summary(&self) -> [u8; SUMMARY_BYTES] {
        self.summary.encode()
    }

    // Called only after both signed approvals and the single accept.
    pub(super) fn ticket(&self) -> Zeroizing<Vec<u8>> {
        Zeroizing::new(self.handle.ticket().to_string().into_bytes())
    }

    pub(super) fn finish(self, success: bool) -> Result<(), Fault> {
        let Self { rt, handle, .. } = self;
        rt.block_on(async {
            tokio::time::timeout(CORE_TIMEOUT, async {
                if success {
                    handle.close().await
                } else {
                    handle.cancel().await
                }
            })
            .await
        })
        .map_err(|_| Fault::Timeout)?
        .map_err(|_| Fault::Core)
    }
}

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
        Self::create(manifest, Some(local_cancel))
    }

    fn create(manifest: bool, local_cancel: Option<bool>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let probe =
            local_cancel.map(|local| Arc::new(CoreProbe::new(dir.path().to_path_buf(), local)));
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
        match (
            self.manifest,
            self.probe.as_ref().map(|probe| probe.cancel_on_progress()),
        ) {
            (false, None) => "legacy",
            (true, None) => "tm1",
            (false, Some(true)) => "legacy-cancel-receiver",
            (true, Some(true)) => "tm1-cancel-receiver",
            (false, Some(false)) => "legacy-cancel-sender",
            (true, Some(false)) => "tm1-cancel-sender",
        }
    }

    pub(super) fn wait_partial(&self, deadline: Instant) {
        self.probe
            .as_ref()
            .expect("cancellation fixture")
            .wait_partial(deadline);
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
