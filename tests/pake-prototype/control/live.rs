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
use std::time::Duration;
use tokio::runtime::Runtime;
use zeroize::Zeroizing;

const FILE_NAME: &str = "pake-fixture.bin";
const BYTES: usize = 128 * 1024 + 13;
const CORE_TIMEOUT: Duration = Duration::from_secs(20);
const SUMMARY_BYTES: usize = 50;

fn payload() -> Vec<u8> {
    (0..BYTES).map(|i| (i % 251) as u8).collect()
}

fn io_error(_: std::io::Error) -> Fault {
    Fault::Core
}

// Preserve only stable error categories, never the Ticket, paths or error chain.
struct CoreDiagnostics;
impl sendmer::EventEmitter for CoreDiagnostics {
    fn emit(&self, event: &sendmer::TransferEventEnvelope) {
        if let sendmer::TransferEventData::Failed { error } = &event.event {
            eprintln!(
                "pake_live_core_error code={:?} phase={:?}",
                error.code, error.phase
            );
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

    fn decode(bytes: &[u8]) -> Result<Self, Fault> {
        if bytes.len() != SUMMARY_BYTES || bytes[..2] != [1, 1] {
            return Err(Fault::Payload);
        }
        let count = u64::from_be_bytes(bytes[2..10].try_into().unwrap());
        let size = u64::from_be_bytes(bytes[10..18].try_into().unwrap());
        if count != 1 || size != BYTES as u64 {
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

pub(super) struct Config {
    root: PathBuf,
    manifest: bool,
}

impl Config {
    pub(super) fn from_local_input() -> Result<Option<Self>, Fault> {
        let mode = std::env::var("SENDMER_PAKE_TEST_TRANSFER").map_err(|_| Fault::Setup)?;
        let manifest = match mode.as_str() {
            "fixture" => return Ok(None),
            "legacy" => false,
            "tm1" => true,
            _ => return Err(Fault::Setup),
        };
        let root = PathBuf::from(std::env::var_os("SENDMER_PAKE_TEST_ROOT").ok_or(Fault::Setup)?);
        if !root.is_dir() {
            return Err(Fault::Setup);
        }
        Ok(Some(Self { root, manifest }))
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
        Summary::decode(bytes)
    }

    pub(super) fn receive(&self, summary: Summary, ticket_bytes: &[u8]) -> Result<(), Fault> {
        let text = std::str::from_utf8(ticket_bytes).map_err(|_| Fault::Payload)?;
        let ticket: BlobTicket = text.parse().map_err(|_| Fault::Payload)?;
        summary.validate_ticket(&ticket)?;
        // Only the bounded, approved file share is permitted to enter Core.
        let options = ReceiveOptions {
            output_dir: Some(self.output()),
            relay_mode: RelayModeOption::Disabled,
            magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
            receive_cache: Some(ReceiveCacheOptions::new(self.cache())),
            ..Default::default()
        };
        let limits = ReceiveLimits {
            max_files: NonZeroU64::new(1),
            max_total_size_bytes: NonZeroU64::new(summary.size),
        };
        let rt = runtime()?;
        let result = rt
            .block_on(async {
                tokio::time::timeout(
                    CORE_TIMEOUT,
                    sendmer::receive_with_limits_and_cancellation(
                        text.to_owned(),
                        options,
                        limits,
                        Some(std::sync::Arc::new(CoreDiagnostics)),
                        None,
                    ),
                )
                .await
            })
            .map_err(|_| Fault::Timeout)?
            .map_err(|_| Fault::Core)?;
        if result.file_path != self.output().join(FILE_NAME) {
            return Err(Fault::Core);
        }
        self.verify_output()
    }

    fn verify_output(&self) -> Result<(), Fault> {
        let target = self.output().join(FILE_NAME);
        if !target.is_file() || std::fs::read(&target).map_err(io_error)? != payload() {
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
            || metadata.len() != BYTES as u64
            || std::fs::read(&path).map_err(io_error)? != payload()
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
            max_total_size_bytes: NonZeroU64::new(BYTES as u64),
            ..Default::default()
        };
        let handle = rt
            .block_on(async {
                tokio::time::timeout(CORE_TIMEOUT, sendmer::send_handle(path, options)).await
            })
            .map_err(|_| Fault::Timeout)?
            .map_err(|_| Fault::Core)?;
        // Never claim a summary based on a requested rather than actual share.
        if handle.entry_type() != EntryType::File
            || handle.size() != BYTES as u64
            || handle.hash() != handle.ticket().hash()
        {
            let _ = rt.block_on(handle.cancel());
            return Err(Fault::Payload);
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
}

impl Fixture {
    pub(super) fn new(manifest: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let config = Config {
            root: dir.path().to_path_buf(),
            manifest,
        };
        std::fs::create_dir(config.root.join("source")).unwrap();
        std::fs::create_dir(config.output()).unwrap();
        std::fs::write(config.source(), payload()).unwrap();
        Self { dir, manifest }
    }

    pub(super) fn root(&self) -> &Path {
        self.dir.path()
    }

    pub(super) fn verify(&self, delivered: bool) {
        let config = Config {
            root: self.root().to_path_buf(),
            manifest: self.manifest,
        };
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
    assert!(Summary::decode(&bytes).is_ok());
    let mut invalid = bytes;
    invalid[10] = 0xff;
    assert!(matches!(Summary::decode(&invalid), Err(Fault::Payload)));
    assert!(matches!(Summary::decode(&bytes[..49]), Err(Fault::Payload)));
}
