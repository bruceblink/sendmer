//! Bounded, authenticated metadata classification for exact TM1 quotas.
use super::context::{DownloadPlan, ReceiveContext};
use super::entry::{ReceiveDirectoryExpectation, ReceiveExpectation};
use super::errors::{receive_failure, receive_protocol_failure};
use crate::core::events::{TransferErrorCode, TransferPhase, classified_transfer_error};
use crate::core::manifest::{
    MANIFEST_COLLECTION_NAME, MAX_MANIFEST_BYTES, ManifestEntryKind, TransferManifest,
};
use crate::core::options::{MAX_LEGACY_COLLECTION_METADATA_BYTES, ReceiveLimits};
use iroh_blobs::{
    Hash,
    api::{Store, proto::BlobStatus},
    format::collection::Collection,
    get::{GetError, fsm},
    hashseq::HashSeq,
    protocol::GetRequest,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

// At most one reserved manifest can be discounted, with its own hard byte cap.
pub(super) fn possibly_fits(plan: &DownloadPlan, limits: ReceiveLimits) -> bool {
    super::limits::validate_receive_limits(
        plan.total_files.saturating_sub(1),
        plan.payload_size.saturating_sub(MAX_MANIFEST_BYTES as u64),
        limits,
    )
    .is_ok()
}

fn protocol_error(error: GetError) -> anyhow::Error {
    receive_protocol_failure(
        error.into(),
        TransferPhase::Metadata,
        "TM1 metadata transfer was interrupted",
    )
}

async fn bounded_blob(
    context: &ReceiveContext,
    hash: Hash,
    size: u64,
    cap: u64,
) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(size <= cap, "metadata exceeds size limit");
    let conn = super::policy::await_receive_phase(
        context.retry_policy.connect_timeout(),
        TransferPhase::Connecting,
        "connect for TM1 quota metadata",
        async {
            context
                .endpoint
                .connect(context.addr.clone(), iroh_blobs::protocol::ALPN)
                .await
                .map_err(|error| {
                    receive_failure(
                        error.into(),
                        TransferErrorCode::ConnectionFailed,
                        TransferPhase::Connecting,
                        true,
                        "unable to connect to the sender",
                    )
                })
        },
    )
    .await?;
    let connected = fsm::start(conn, GetRequest::blob(hash), Default::default())
        .next()
        .await
        .map_err(|error| protocol_error(error.into()))?;
    let fsm::ConnectedNext::StartRoot(root) = connected
        .next()
        .await
        .map_err(|error| protocol_error(error.into()))?
    else {
        anyhow::bail!("missing metadata root");
    };
    let (content, actual) = root
        .next()
        .next()
        .await
        .map_err(|error| protocol_error(error.into()))?;
    anyhow::ensure!(actual == size, "metadata size changed");
    let (end, bytes) = content
        .concatenate_into_vec()
        .await
        .map_err(|error| protocol_error(error.into()))?;
    let fsm::EndBlobNext::Closing(closing) = end.next() else {
        anyhow::bail!("unexpected metadata children");
    };
    closing
        .next()
        .await
        .map_err(|error| protocol_error(error.into()))?;
    anyhow::ensure!(
        bytes.len() as u64 == size && Hash::new(&bytes) == hash,
        "metadata integrity mismatch"
    );
    Ok(bytes)
}

pub(super) async fn classify(
    context: &ReceiveContext,
    hashes: &HashSeq,
    sizes: &[u64],
    plan: DownloadPlan,
) -> anyhow::Result<DownloadPlan> {
    let policy = context.retry_policy;
    let mut attempt = 1;
    loop {
        let result = super::policy::await_receive_phase(
            policy.metadata_timeout(),
            TransferPhase::Metadata,
            "validate TM1 quota metadata",
            async {
                classify_inner(context, hashes, sizes, plan).await.map_err(|error| {
                    receive_failure(error, TransferErrorCode::RemoteRejected, TransferPhase::Metadata, false, "received transfer exceeds local resource limits or has invalid metadata")
                })
            },
        ).await;
        match result {
            Err(ref error)
                if attempt < policy.size_fetch_retry_limit
                    && classified_transfer_error(error)
                        .is_some_and(|details| details.retryable) =>
            {
                tokio::time::sleep(super::policy::size_fetch_backoff(attempt, policy)).await;
                attempt += 1;
            }
            _ => return result,
        }
    }
}

async fn classify_inner(
    context: &ReceiveContext,
    hashes: &HashSeq,
    sizes: &[u64],
    mut plan: DownloadPlan,
) -> anyhow::Result<DownloadPlan> {
    let meta_hash = hashes
        .get(0)
        .ok_or_else(|| anyhow::anyhow!("missing metadata"))?;
    let bytes = bounded_blob(
        context,
        meta_hash,
        sizes[0],
        MAX_LEGACY_COLLECTION_METADATA_BYTES,
    )
    .await?;
    anyhow::ensure!(
        bytes.starts_with(Collection::HEADER),
        "invalid collection metadata header"
    );
    // Decode in a separate ephemeral store: never alter recovery ranges or tags.
    let store = iroh_blobs::store::mem::MemStore::new();
    let _meta = store.add_bytes(bytes).temp_tag().await?;
    let _root = store
        .add_bytes(hashes.clone().into_inner())
        .temp_tag()
        .await?;
    let collection = Collection::load(context.ticket.hash(), &*store).await?;
    let ((hash, size), entries) = manifest_mapping(&collection, &sizes[1..])?;
    if let Some(ReceiveExpectation::Directory(expected)) = context.expected {
        anyhow::ensure!(
            size == expected.manifest_bytes,
            "sender reported a TM1 manifest length different from the approved directory summary"
        );
    }
    let bytes = bounded_blob(context, hash, size, MAX_MANIFEST_BYTES as u64).await?;
    let manifest = TransferManifest::from_json_bytes(&bytes)?;
    validate_payload_mapping(entries, &manifest)?;
    validate_expected_manifest(context.expected, &manifest, &bytes)?;
    plan.total_files -= 1;
    plan.payload_size -= size;
    plan.manifest_children = 1;
    Ok(plan)
}

pub(super) type PayloadSizes<'a> = BTreeMap<&'a str, u64>;

/// Reuse the remote metadata checks with verified sizes from the complete local collection.
pub(super) async fn cached_directory_payload_sizes<'a>(
    db: &Store,
    collection: &'a Collection,
    expected: ReceiveDirectoryExpectation,
) -> anyhow::Result<PayloadSizes<'a>> {
    anyhow::ensure!(
        expected.file_count.checked_add(1) == Some(collection.len() as u64),
        "cached collection does not match the approved file count"
    );
    let mut sizes = Vec::with_capacity(collection.len());
    for (_, hash) in collection.iter() {
        let BlobStatus::Complete { size } = db.status(*hash).await? else {
            anyhow::bail!("cached directory contains an incomplete blob");
        };
        sizes.push(size);
    }
    let ((_, size), entries) = manifest_mapping(collection, &sizes)?;
    anyhow::ensure!(
        size == expected.manifest_bytes,
        "cached manifest length does not match the approved directory summary"
    );
    Ok(entries)
}

fn manifest_mapping<'a>(
    collection: &'a Collection,
    sizes: &[u64],
) -> anyhow::Result<((Hash, u64), PayloadSizes<'a>)> {
    anyhow::ensure!(collection.len() == sizes.len(), "metadata count mismatch");
    let mut entries = BTreeMap::new();
    let mut reserved = None;
    for ((name, hash), &size) in collection.iter().zip(sizes) {
        if name == MANIFEST_COLLECTION_NAME {
            anyhow::ensure!(
                reserved.replace((*hash, size)).is_none(),
                "duplicate manifest"
            );
        } else {
            anyhow::ensure!(
                entries.insert(name.as_str(), size).is_none(),
                "duplicate payload name"
            );
        }
    }
    let reserved = reserved.ok_or_else(|| anyhow::anyhow!("no TM1 manifest"))?;
    anyhow::ensure!(
        reserved.1 <= MAX_MANIFEST_BYTES as u64,
        "manifest exceeds size limit"
    );
    Ok((reserved, entries))
}

pub(super) fn validate_payload_mapping(
    mut entries: PayloadSizes<'_>,
    manifest: &TransferManifest,
) -> anyhow::Result<()> {
    for payload in manifest
        .entries
        .iter()
        .filter_map(|entry| entry.payload.as_ref())
    {
        anyhow::ensure!(
            entries.remove(payload.collection_name.as_str()) == Some(payload.size),
            "manifest payload mapping mismatch"
        );
    }
    anyhow::ensure!(entries.is_empty(), "unexpected collection payload");
    Ok(())
}

pub(super) fn validate_expected_manifest(
    expected: Option<ReceiveExpectation>,
    manifest: &TransferManifest,
    bytes: &[u8],
) -> anyhow::Result<()> {
    match expected {
        Some(ReceiveExpectation::File(expected)) => anyhow::ensure!(
            manifest.root.kind == ManifestEntryKind::File
                && manifest.entries.len() == 1
                && manifest.total_payload_size()? == expected.size,
            "received manifest does not match the approved single file"
        ),
        Some(ReceiveExpectation::Directory(expected)) => {
            let file_count = manifest
                .entries
                .iter()
                .filter(|entry| entry.kind == ManifestEntryKind::File)
                .count() as u64;
            // Hash the verified wire bytes so any change in the encoded manifest is detected.
            anyhow::ensure!(
                manifest.root.kind == ManifestEntryKind::Directory
                    && manifest.root.path.components.len() == 1
                    && manifest.entries.len() as u64 == expected.entry_count
                    && file_count == expected.file_count
                    && manifest.total_payload_size()? == expected.total_size_bytes
                    && bytes.len() as u64 == expected.manifest_bytes
                    && Sha256::digest(bytes)[..] == expected.manifest_digest,
                "received manifest does not match the approved directory"
            );
            // Parsing accepts compatibility forms such as extra JSON fields. A
            // directory invitation binds the exact encoding produced by Core.
            anyhow::ensure!(
                manifest
                    .entries
                    .first()
                    .is_none_or(|entry| entry.path > manifest.root.path)
                    && manifest
                        .entries
                        .windows(2)
                        .all(|pair| pair[0].path < pair[1].path)
                    && serde_json::to_vec(manifest)? == bytes,
                "received directory manifest is not in canonical TM1 form"
            );
        }
        None => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::manifest::{
        ManifestEntry, ManifestEntryKind, ManifestPath, ManifestPayload, ManifestRoot, PathEncoding,
    };

    fn manifest_bytes() -> Vec<u8> {
        let path = ManifestPath {
            encoding: PathEncoding::Utf8,
            components: vec!["file".into()],
        };
        TransferManifest {
            schema_version: 1,
            root: ManifestRoot {
                kind: ManifestEntryKind::File,
                path: path.clone(),
            },
            entries: vec![ManifestEntry {
                id: "00000000".into(),
                kind: ManifestEntryKind::File,
                path,
                payload: Some(ManifestPayload {
                    collection_name: ".sendmer/entry/00000000".into(),
                    size: 3,
                }),
                metadata: Default::default(),
            }],
        }
        .to_json_bytes()
        .unwrap()
    }

    #[test]
    fn tm1_mapping_rejects_duplicate_reserved_and_payload_entries() {
        let hash = Hash::new(b"test");
        for name in [MANIFEST_COLLECTION_NAME, ".sendmer/entry/00000000"] {
            let collection: Collection = [
                (MANIFEST_COLLECTION_NAME, hash),
                (".sendmer/entry/00000000", hash),
                (name, hash),
            ]
            .into_iter()
            .collect();
            assert!(manifest_mapping(&collection, &[20, 3, 3]).is_err());
        }
    }

    #[test]
    fn tm1_mapping_rejects_missing_oversized_and_misaligned_metadata() {
        let hash = Hash::new(b"test");
        let collection: Collection = std::iter::once((MANIFEST_COLLECTION_NAME, hash)).collect();
        assert!(manifest_mapping(&collection, &[]).is_err());
        assert!(manifest_mapping(&collection, &[MAX_MANIFEST_BYTES as u64 + 1]).is_err());
        let legacy: Collection = std::iter::once(("file", hash)).collect();
        assert!(manifest_mapping(&legacy, &[3]).is_err());
    }

    #[test]
    fn tm1_mapping_rejects_forged_manifest_and_unlisted_payloads() {
        let name = ".sendmer/entry/00000000";
        let manifest = TransferManifest::from_json_bytes(&manifest_bytes()).unwrap();
        assert!(validate_payload_mapping(BTreeMap::from([(name, 3)]), &manifest).is_ok());
        assert!(validate_payload_mapping(BTreeMap::from([(name, 4)]), &manifest).is_err());
        assert!(validate_payload_mapping(BTreeMap::new(), &manifest).is_err());
        assert!(
            validate_payload_mapping(BTreeMap::from([(name, 3), ("extra", 1)]), &manifest).is_err()
        );
    }

    #[test]
    fn directory_manifest_requires_canonical_encoding_even_with_matching_summary() {
        use super::super::entry::ReceiveDirectoryExpectation;

        let directory = |id: &str, name: &str| ManifestEntry {
            id: id.into(),
            kind: ManifestEntryKind::Directory,
            path: ManifestPath {
                encoding: PathEncoding::Utf8,
                components: vec!["directory".into(), name.into()],
            },
            payload: None,
            metadata: Default::default(),
        };
        let mut manifest = TransferManifest {
            schema_version: 1,
            root: ManifestRoot {
                kind: ManifestEntryKind::Directory,
                path: ManifestPath {
                    encoding: PathEncoding::Utf8,
                    components: vec!["directory".into()],
                },
            },
            entries: vec![directory("00000000", "a"), directory("00000001", "b")],
        };
        let canonical = manifest.to_json_bytes().unwrap();
        let validate = |bytes: &[u8]| {
            let manifest = TransferManifest::from_json_bytes(bytes).unwrap();
            let expected = ReceiveExpectation::Directory(ReceiveDirectoryExpectation {
                root_hash: [0; 32],
                entry_count: 2,
                file_count: 0,
                total_size_bytes: 0,
                manifest_bytes: bytes.len() as u64,
                manifest_digest: Sha256::digest(bytes).into(),
            });
            validate_expected_manifest(Some(expected), &manifest, bytes)
        };
        validate(&canonical).unwrap();

        let mut extra = canonical;
        extra.pop();
        extra.extend_from_slice(b",\"extra\":true}");
        assert!(validate(&extra).is_err());
        let pretty = serde_json::to_vec_pretty(&manifest).unwrap();
        assert!(validate(&pretty).is_err());

        manifest.entries = vec![directory("00000000", "b"), directory("00000001", "a")];
        assert!(validate(&manifest.to_json_bytes().unwrap()).is_err());

        manifest.entries[0].path = manifest.root.path.clone();
        assert!(validate(&manifest.to_json_bytes().unwrap()).is_err());
    }
}
