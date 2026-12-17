#![warn(clippy::all)]
#![warn(clippy::nursery)]

//! Sendmer's public, crate-root API for sending and receiving files.
//!
//! Use the opaque SendHandle to own a share and close or cancel its resources.
//! A receiving client can configure retry policy and limits without importing
//! internal modules.
//!
//! ```no_run
//! use sendmer::{EntryType, ReceiveOptions, ReceiveRetryPolicy, SendOptions, send_handle};
//!
//! async fn share(path: std::path::PathBuf) -> anyhow::Result<()> {
//!     let handle = send_handle(path, SendOptions::default()).await?;
//!     let _: EntryType = handle.entry_type();
//!     let _ = handle.ticket();
//!     handle.close().await
//! }
//!
//! let options = ReceiveOptions {
//!     retry_policy: ReceiveRetryPolicy { download_retry_limit: 4, ..Default::default() },
//!     ..Default::default()
//! };
//! assert_eq!(options.retry_policy.download_retry_limit, 4);
//! ```
//!
//! The implementation module is private:
//!
//! ```compile_fail
//! use sendmer::core::sender;
//! ```
//!
//! Legacy SendResult metadata and lifecycle methods remain available, but
//! internal resource handles are not public:
//!
//! ```compile_fail
//! # #![allow(deprecated)]
//! fn access_internal_router(result: sendmer::SendResult) {
//!     let _ = result.router;
//! }
//! ```
mod core;

// Retain the published argument types for one compatibility cycle. The CLI's
// presentation and updater implementation are private to the binary.
#[cfg(feature = "cli")]
mod cli_args;
#[cfg(feature = "cli")]
pub use cli_args::{
    Args, CacheArgs, CacheCommands, CachePruneArgs, Commands, CommonArgs, Format, ReceiveArgs,
    SendArgs,
};

/// Transfer manifest model. Its wire format is unchanged.
pub use core::manifest;

#[allow(deprecated)]
pub use core::{
    endpoint_secret,
    events::{
        AppHandle, EventEmitter, LegacyTransferEvent, ParseTransferSessionIdError, Role,
        TRANSFER_EVENT_SCHEMA_VERSION, TransferError, TransferErrorCode, TransferEvent,
        TransferEventData, TransferEventEnvelope, TransferEventStreamError,
        TransferEventStreamValidator, TransferPhase, TransferSessionId, emit_event,
    },
    options::{
        AddrInfoOptions, ReceiveCacheOptions, ReceiveLimits, ReceiveOptions, ReceiveRetryPolicy,
        RelayModeOption, SendOptions, apply_options,
    },
    receive_cache::{ReceiveCachePruneReport, prune_receive_cache},
    receiver::{
        ReceiveFileExpectation, receive, receive_expected_file, receive_with_events,
        receive_with_events_and_cancellation, receive_with_limits_and_cancellation,
    },
    recovery::{RECOVERY_SNAPSHOT_SCHEMA_VERSION, RecoverySnapshot, RecoveryTerminalState},
    results::{ReceiveResult, SendHandle, SenderTransferStatus},
    sender::{send_handle, send_handle_with_events},
    types::{EntryType, PreparedManifestSummary},
};

/// 解析邀请交付前的 BlobTicket 根 hash，供适配器校验授权摘要绑定。
#[doc(hidden)]
pub fn ticket_root_hash(ticket: &str) -> anyhow::Result<[u8; 32]> {
    let ticket: iroh_blobs::ticket::BlobTicket = ticket.parse().map_err(anyhow::Error::msg)?;
    Ok(*ticket.hash().as_bytes())
}

#[doc(hidden)]
pub use core::provider_observer::{ProviderRequestObservation, ProviderRequestObserver};

#[cfg(feature = "manifest")]
#[doc(hidden)]
pub use core::receiver::{ReceiveDirectoryExpectation, receive_expected_directory};

// Unfrozen Core seam for the invitation adapter. This is not a network
// authorization; the adapter must verify its signed grant before consuming it.
#[cfg(all(feature = "manifest", feature = "persistent-recovery"))]
#[doc(hidden)]
pub use core::receiver::{
    CheckedReceiveResult, DirectoryRecoveryEvidence, ReceiveRecoveryEvidence,
    receive_expected_directory_recoverable, receive_expected_file_recoverable,
    resume_expected_directory, resume_expected_file, validate_receive_recovery_paths,
};

/// Compatibility entry point retained for one release cycle.
#[deprecated(since = "0.12.0", note = "use send_handle or send_handle_with_events")]
pub use core::sender::send;

/// Compatibility entry point retained for callers that need an event consumer.
#[deprecated(
    since = "0.12.0",
    note = "use receive_with_limits_and_cancellation with no cancellation receiver"
)]
pub use core::receiver::receive_with_limits;

/// Compatibility entry point retained for one release cycle.
#[deprecated(since = "0.12.0", note = "use receive_with_events_and_cancellation")]
pub use core::receiver::receive_with_cancellation;

/// Compatibility result type retained for one release cycle.
#[deprecated(since = "0.12.0", note = "use SendHandle")]
pub use core::results::SendResult;
