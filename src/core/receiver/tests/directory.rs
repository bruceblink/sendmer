use super::super::{ReceiveDirectoryExpectation, receive_expected_directory};
use super::support::RecordingEmitter;
use crate::core::events::{TransferErrorCode, TransferEventData, TransferPhase};
use crate::core::manifest::{
    MANIFEST_COLLECTION_NAME, ManifestEntry, ManifestEntryKind, ManifestPath, ManifestPayload,
    ManifestRoot, TransferManifest,
};
#[cfg(feature = "persistent-recovery")]
use crate::core::options::ReceiveCacheOptions;
use crate::core::options::{ReceiveOptions, RelayModeOption};
use iroh::{Endpoint, EndpointAddr, RelayMode, endpoint::presets, protocol::Router};
use iroh_blobs::{
    BlobFormat, BlobsProtocol, Hash, format::collection::Collection, hashseq::HashSeq,
    protocol::ALPN, provider::events::EventSender, store::mem::MemStore, ticket::BlobTicket,
};
use sha2::{Digest, Sha256};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

async fn share_directory() -> (Router, BlobTicket, ReceiveDirectoryExpectation) {
    let (router, ticket, expected, _) = share_directory_with_events(b"one", 3, None).await;
    (router, ticket, expected)
}

async fn share_directory_with_events(
    payload_bytes: &[u8],
    declared_size: u64,
    events: Option<EventSender>,
) -> (Router, BlobTicket, ReceiveDirectoryExpectation, [Hash; 2]) {
    let bytes = directory_manifest(declared_size).to_json_bytes().unwrap();
    share_directory_bytes_with_events(bytes, payload_bytes, declared_size, events).await
}

fn directory_manifest(declared_size: u64) -> TransferManifest {
    let payload_name = ".sendmer/entry/00000000";
    TransferManifest {
        schema_version: 1,
        root: ManifestRoot {
            kind: ManifestEntryKind::Directory,
            path: ManifestPath::from_path(Path::new("directory"), true).unwrap(),
        },
        entries: vec![ManifestEntry {
            id: "00000000".into(),
            kind: ManifestEntryKind::File,
            path: ManifestPath::from_path(Path::new("directory/one.bin"), true).unwrap(),
            payload: Some(ManifestPayload {
                collection_name: payload_name.into(),
                size: declared_size,
            }),
            metadata: Default::default(),
        }],
    }
}

// Test-only raw provider: bypass sender validation so the real receiver
// must reject invalid bytes even when their approved length/hash agree.
async fn share_directory_bytes_with_events(
    bytes: Vec<u8>,
    payload_bytes: &[u8],
    declared_size: u64,
    events: Option<EventSender>,
) -> (Router, BlobTicket, ReceiveDirectoryExpectation, [Hash; 2]) {
    share_directory_payloads_with_events(
        bytes,
        &[(".sendmer/entry/00000000", payload_bytes)],
        1,
        declared_size,
        events,
    )
    .await
}

async fn share_directory_payloads_with_events(
    bytes: Vec<u8>,
    payloads: &[(&str, &[u8])],
    entry_count: u64,
    declared_size: u64,
    events: Option<EventSender>,
) -> (Router, BlobTicket, ReceiveDirectoryExpectation, [Hash; 2]) {
    let manifest_bytes = bytes.len() as u64;
    let manifest_digest = Sha256::digest(&bytes).into();
    let store = MemStore::new();
    let manifest = store.add_bytes(bytes).temp_tag().await.unwrap();
    let mut tags = Vec::with_capacity(payloads.len());
    for &(_, bytes) in payloads {
        tags.push(store.add_bytes(bytes.to_vec()).temp_tag().await.unwrap());
    }
    let collection: Collection = std::iter::once((MANIFEST_COLLECTION_NAME, manifest.hash()))
        .chain(
            payloads
                .iter()
                .zip(&tags)
                .map(|((name, _), tag)| (*name, tag.hash())),
        )
        .collect();
    let root = collection.store(&store).await.unwrap();
    let links = HashSeq::new(store.get_bytes(root.hash()).await.unwrap()).unwrap();
    let metadata = [links.get(0).unwrap(), manifest.hash()];
    // The process-local Core identity is shared by its send and receive entry points.
    let endpoint = Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Disabled)
        .bind_addr("127.0.0.1:0".parse::<SocketAddr>().unwrap())
        .unwrap()
        .bind()
        .await
        .unwrap();
    let address = endpoint
        .bound_sockets()
        .into_iter()
        .find(|address| address.is_ipv4() && address.ip().is_loopback())
        .unwrap();
    let ticket = BlobTicket::new(
        EndpointAddr::new(endpoint.id()).with_ip_addr(address),
        root.hash(),
        BlobFormat::HashSeq,
    );
    let expected = ReceiveDirectoryExpectation {
        root_hash: *root.hash().as_bytes(),
        entry_count,
        file_count: payloads.len() as u64,
        total_size_bytes: declared_size,
        manifest_bytes,
        manifest_digest,
    };
    let router = Router::builder(endpoint)
        .accept(ALPN, BlobsProtocol::new(&store, events))
        .spawn();
    (router, ticket, expected, metadata)
}

fn receive_options(output: &Path) -> ReceiveOptions {
    ReceiveOptions {
        output_dir: Some(output.into()),
        relay_mode: RelayModeOption::Disabled,
        magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
        ..Default::default()
    }
}

async fn assert_metadata_rejection(
    ticket: &str,
    options: ReceiveOptions,
    expected: ReceiveDirectoryExpectation,
) -> anyhow::Error {
    let output = options.output_dir.clone().unwrap();
    let emitter = Arc::new(RecordingEmitter::default());
    let failure =
        receive_expected_directory(ticket, options, expected, Some(emitter.clone()), None)
            .await
            .expect_err("mismatched directory summary must fail");
    let events = emitter.events();
    assert!(events.iter().all(|event| !matches!(
        event.phase,
        TransferPhase::Transferring | TransferPhase::Exporting
    )));
    assert_eq!(
        events
            .iter()
            .filter(|event| event.event.is_terminal())
            .count(),
        1
    );
    assert!(
        matches!(
            &events.last().unwrap().event,
            TransferEventData::Failed { error }
                if error.code == TransferErrorCode::RemoteRejected
                    && error.phase == TransferPhase::Metadata
                    && !error.retryable
        ),
        "unexpected failure {failure:#}, events {events:?}"
    );
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 0);
    failure
}

#[tokio::test]
async fn checked_directory_rejects_summary_mismatches_before_transfer() {
    let root = tempfile::tempdir().unwrap();
    let output = root.path().join("output");
    std::fs::create_dir(&output).unwrap();
    let (sender, ticket, expected) = share_directory().await;
    let ticket = ticket.to_string();
    let mut other_digest = expected.manifest_digest;
    other_digest[0] ^= 1;
    let mut other_root = expected.root_hash;
    other_root[0] ^= 1;
    for mismatch in [
        ReceiveDirectoryExpectation {
            root_hash: other_root,
            ..expected
        },
        ReceiveDirectoryExpectation {
            entry_count: expected.entry_count + 1,
            ..expected
        },
        ReceiveDirectoryExpectation {
            total_size_bytes: 0,
            ..expected
        },
        ReceiveDirectoryExpectation {
            total_size_bytes: expected.total_size_bytes + 1,
            ..expected
        },
        ReceiveDirectoryExpectation {
            manifest_digest: other_digest,
            ..expected
        },
    ] {
        assert_metadata_rejection(&ticket, receive_options(&output), mismatch).await;
    }
    let failure = assert_metadata_rejection(
        &ticket,
        receive_options(&output),
        ReceiveDirectoryExpectation {
            file_count: 0,
            ..expected
        },
    )
    .await;
    assert_eq!(
        crate::core::events::classified_transfer_error(&failure)
            .unwrap()
            .message,
        "collection metadata does not fit the approved directory",
        "unexpected error: {failure:#}"
    );
    let failure = assert_metadata_rejection(
        &ticket,
        receive_options(&output),
        ReceiveDirectoryExpectation {
            manifest_bytes: expected.manifest_bytes + 1,
            ..expected
        },
    )
    .await;
    assert!(failure.chain().any(|cause| cause.to_string()
        == "sender reported a TM1 manifest length different from the approved directory summary"));
    sender.shutdown().await.unwrap();
}

#[cfg(feature = "persistent-recovery")]
#[tokio::test]
async fn checked_directory_revalidates_complete_cache_before_export() {
    let root = tempfile::tempdir().unwrap();
    let output = root.path().join("output");
    let conflict = output.join("directory");
    std::fs::create_dir_all(&conflict).unwrap();
    let (sender, ticket, expected) = share_directory().await;
    let ticket = ticket.to_string();
    let options = || ReceiveOptions {
        receive_cache: Some(ReceiveCacheOptions::new(root.path().join("cache"))),
        ..receive_options(&output)
    };
    // A real download followed by an export conflict leaves all verified blobs in the cache.
    receive_expected_directory(&ticket, options(), expected, None, None)
        .await
        .expect_err("existing target must reject the first export");
    sender.shutdown().await.unwrap();
    std::fs::remove_dir(&conflict).unwrap();

    let mut other_digest = expected.manifest_digest;
    other_digest[0] ^= 1;
    for (mismatch, cause) in [
        (
            ReceiveDirectoryExpectation {
                file_count: 0,
                ..expected
            },
            "cached collection does not match the approved file count",
        ),
        (
            ReceiveDirectoryExpectation {
                manifest_bytes: expected.manifest_bytes + 1,
                ..expected
            },
            "cached manifest length does not match the approved directory summary",
        ),
        (
            ReceiveDirectoryExpectation {
                manifest_digest: other_digest,
                ..expected
            },
            "received manifest does not match the approved directory",
        ),
    ] {
        let failure = assert_metadata_rejection(&ticket, options(), mismatch).await;
        assert!(failure.chain().any(|error| error.to_string() == cause));
    }
    let result = receive_expected_directory(&ticket, options(), expected, None, None)
        .await
        .expect("the same complete cache must export with the approved summary");
    assert_eq!(result.file_path, conflict);
    assert_eq!(std::fs::read(conflict.join("one.bin")).unwrap(), b"one");
    assert_eq!(
        std::fs::read_dir(root.path().join("cache/v1"))
            .unwrap()
            .count(),
        0
    );
}

#[cfg(feature = "persistent-recovery")]
#[tokio::test]
async fn checked_directory_rejects_overlapping_cache_without_creating_directories() {
    let root = tempfile::tempdir().unwrap();
    let (sender, ticket, expected) = share_directory().await;
    let ticket = ticket.to_string();
    let output = root.path().join("output");
    for (output, cache) in [
        (output.clone(), output.clone()),
        (output.clone(), output.join("cache")),
        (output.join("export"), output),
    ] {
        let options = ReceiveOptions {
            receive_cache: Some(ReceiveCacheOptions::new(cache)),
            ..receive_options(&output)
        };
        let failure = receive_expected_directory(&ticket, options, expected, None, None)
            .await
            .expect_err("overlap must fail before storage setup");
        let details = crate::core::events::classified_transfer_error(&failure).unwrap();
        assert_eq!(details.code, TransferErrorCode::InvalidInput);
        assert_eq!(details.phase, TransferPhase::Preparing);
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    }
    sender.shutdown().await.unwrap();
}

#[path = "directory/wire.rs"]
mod wire;

#[cfg(feature = "persistent-recovery")]
#[path = "directory/save_failure.rs"]
mod save_failure;

#[cfg(feature = "persistent-recovery")]
#[path = "directory/cancellation.rs"]
mod cancellation;

#[cfg(feature = "persistent-recovery")]
#[path = "directory/recovery_proof.rs"]
mod recovery_proof;
