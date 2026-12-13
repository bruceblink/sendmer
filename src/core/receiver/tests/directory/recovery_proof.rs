//! Test-only feasibility check for a directory-specific recovery observation.
//! Cache observations are not eligibility tokens or network authorization.

use super::*;
use crate::core::{
    manifest::{MAX_MANIFEST_BYTES, MAX_MANIFEST_ENTRIES},
    options::{MAX_LEGACY_COLLECTION_ITEMS, MAX_LEGACY_COLLECTION_METADATA_BYTES},
    receive_cache::ReceiveCacheLease,
    receiver::{entry::ReceiveExpectation, tm1_quota::validate_expected_manifest},
    storage::load_fs_store,
};
use iroh_blobs::{
    HashAndFormat,
    api::{Store, proto::BlobStatus},
    protocol::{ChunkRanges, GetRequest},
};
use std::collections::BTreeMap;

#[derive(PartialEq, Eq)]
pub(super) struct DirectoryCacheObservation {
    expected: ReceiveDirectoryExpectation,
    pub(super) verified_payload: u64,
    pub(super) missing: GetRequest,
}

async fn complete_metadata(
    db: &Store,
    hash: Hash,
    cap: u64,
    exact: Option<u64>,
) -> anyhow::Result<impl AsRef<[u8]>> {
    let BlobStatus::Complete { size } = db.status(hash).await? else {
        anyhow::bail!("incomplete recovery metadata");
    };
    anyhow::ensure!(size <= cap && exact.is_none_or(|value| value == size));
    let bytes = db.get_bytes(hash).await?;
    anyhow::ensure!(bytes.len() as u64 == size && Hash::new(&bytes) == hash);
    Ok(bytes)
}

async fn approved_collection(
    db: &Store,
    expected: ReceiveDirectoryExpectation,
) -> anyhow::Result<(Collection, TransferManifest)> {
    anyhow::ensure!(
        expected.entry_count <= MAX_MANIFEST_ENTRIES as u64
            && expected.file_count <= expected.entry_count
            && expected.file_count < MAX_LEGACY_COLLECTION_ITEMS as u64
            && expected.manifest_bytes <= MAX_MANIFEST_BYTES as u64
    );
    let root = Hash::from_bytes(expected.root_hash);
    let root_size = expected
        .file_count
        .checked_add(2)
        .and_then(|count| count.checked_mul(32))
        .ok_or_else(|| anyhow::anyhow!("invalid recovery root length"))?;
    let bytes = complete_metadata(
        db,
        root,
        MAX_LEGACY_COLLECTION_METADATA_BYTES,
        Some(root_size),
    )
    .await?;
    // Decode only after checking the approved hash and bounded length.
    let (meta_hash, _) = bytes
        .as_ref()
        .split_first_chunk::<32>()
        .ok_or_else(|| anyhow::anyhow!("missing collection metadata hash"))?;
    let meta = complete_metadata(
        db,
        Hash::from_bytes(*meta_hash),
        MAX_LEGACY_COLLECTION_METADATA_BYTES,
        None,
    )
    .await?;
    anyhow::ensure!(meta.as_ref().starts_with(Collection::HEADER));
    let collection = Collection::load(root, db).await?;
    anyhow::ensure!(collection.len() as u64 == expected.file_count + 1);
    let manifest_hash = {
        let mut manifests = collection
            .iter()
            .filter(|(name, _)| name == MANIFEST_COLLECTION_NAME);
        let (_, manifest_hash) = manifests
            .next()
            .ok_or_else(|| anyhow::anyhow!("missing manifest"))?;
        anyhow::ensure!(manifests.next().is_none());
        *manifest_hash
    };
    let bytes = complete_metadata(
        db,
        manifest_hash,
        MAX_MANIFEST_BYTES as u64,
        Some(expected.manifest_bytes),
    )
    .await?;
    let manifest = TransferManifest::from_json_bytes(bytes.as_ref())?;
    validate_expected_manifest(
        Some(ReceiveExpectation::Directory(expected)),
        &manifest,
        bytes.as_ref(),
    )?;
    Ok((collection, manifest))
}

// iroh 0.103 exposes a validated size only after the last BAO chunk is
// present. Until then accept only bounded, complete non-final chunks in
// the approved size, not a guessed length or an open-ended present range.
fn unvalidated_present_bytes(
    mut boundaries: impl ExactSizeIterator<Item = u64>,
    declared: u64,
) -> anyhow::Result<u64> {
    anyhow::ensure!(
        boundaries.len().is_multiple_of(2),
        "unbounded present range"
    );
    let non_final_chunks = declared.saturating_sub(1) / 1024;
    let mut verified = 0_u64;
    while let Some(start) = boundaries.next() {
        let end = boundaries.next().unwrap();
        anyhow::ensure!(
            start < end && end <= non_final_chunks,
            "unvalidated range crosses approved final chunk"
        );
        verified = verified
            .checked_add(
                (end - start)
                    .checked_mul(1024)
                    .ok_or_else(|| anyhow::anyhow!("payload range overflow"))?,
            )
            .ok_or_else(|| anyhow::anyhow!("payload range sum overflow"))?;
    }
    Ok(verified)
}

#[test]
fn directory_recovery_unknown_size_requires_bounded_non_final_chunks() {
    assert_eq!(
        unvalidated_present_bytes([0, 2].into_iter(), 2049).unwrap(),
        2048
    );
    assert_eq!(
        unvalidated_present_bytes([0, 1, 2, 3].into_iter(), 4097).unwrap(),
        2048
    );
    assert_eq!(unvalidated_present_bytes([].into_iter(), 0).unwrap(), 0);
    assert!(unvalidated_present_bytes([0, 2].into_iter(), 2048).is_err());
    assert!(unvalidated_present_bytes([0].into_iter(), 2049).is_err());
    assert!(unvalidated_present_bytes([3, 4].into_iter(), 2049).is_err());
}

async fn payload_observation(
    db: &Store,
    hash: Hash,
    declared: u64,
) -> anyhow::Result<(u64, GetRequest)> {
    let local = db
        .remote()
        .local(HashAndFormat {
            hash,
            format: BlobFormat::Raw,
        })
        .await?;
    let verified = local.local_bytes();
    anyhow::ensure!(verified <= declared, "payload ranges exceed approved size");
    let missing = local.missing();
    match db.status(hash).await? {
        BlobStatus::Complete { size } => {
            anyhow::ensure!(size == declared && local.is_complete() && verified == size)
        }
        BlobStatus::Partial { size } => {
            anyhow::ensure!(!local.is_complete() && size.is_none_or(|size| size == declared));
            if size.is_none() {
                let present: ChunkRanges = ChunkRanges::all().difference(&missing.ranges[0]);
                let bounded = unvalidated_present_bytes(
                    present.boundaries().iter().map(|chunk| chunk.0),
                    declared,
                )?;
                anyhow::ensure!(
                    bounded == verified,
                    "unvalidated payload bytes disagree with ranges"
                );
            }
        }
        BlobStatus::NotFound => anyhow::ensure!(verified == 0 && missing.ranges[0].is_all()),
    }
    Ok((verified, missing))
}

/// Caller owns the exclusive cache lease. Only observes actual Store ranges;
/// the production failure/settlement and cancellation gates are not bypassed.
pub(super) async fn observe(
    db: &Store,
    expected: ReceiveDirectoryExpectation,
) -> anyhow::Result<DirectoryCacheObservation> {
    let (collection, manifest) = approved_collection(db, expected).await?;
    let local = db
        .remote()
        .local(HashAndFormat {
            hash: Hash::from_bytes(expected.root_hash),
            format: BlobFormat::HashSeq,
        })
        .await?;
    anyhow::ensure!(!local.is_complete() && local.children() == Some(expected.file_count + 2));
    let missing = local.missing();
    anyhow::ensure!(missing.ranges[0].is_empty() && missing.ranges[1].is_empty());
    let mut payloads: BTreeMap<_, _> = manifest
        .entries
        .iter()
        .filter_map(|entry| entry.payload.as_ref())
        .map(|payload| (payload.collection_name.as_str(), payload.size))
        .collect();
    let mut verified_payload = 0_u64;
    for (index, (name, hash)) in collection.iter().enumerate() {
        let requested = &missing.ranges[index as u64 + 2];
        if name == MANIFEST_COLLECTION_NAME {
            anyhow::ensure!(requested.is_empty());
            continue;
        }
        let size = payloads
            .remove(name.as_str())
            .ok_or_else(|| anyhow::anyhow!("unapproved payload mapping"))?;
        let (verified, raw_missing) = payload_observation(db, *hash, size).await?;
        anyhow::ensure!(
            *requested == raw_missing.ranges[0],
            "inconsistent payload ranges"
        );
        // Count logical payload slots, not unique hashes. Repeated file
        // contents still represent distinct entries in the approved summary.
        verified_payload = verified_payload
            .checked_add(verified)
            .ok_or_else(|| anyhow::anyhow!("payload observation overflow"))?;
    }
    anyhow::ensure!(payloads.is_empty());
    anyhow::ensure!(
        verified_payload > 0 && verified_payload < expected.total_size_bytes,
        "no useful partial payload evidence"
    );
    Ok(DirectoryCacheObservation {
        expected,
        verified_payload,
        missing,
    })
}

const FIRST: &[u8] = b"first";
const SECOND: &[u8] = b"second";
const THIRD: &[u8] = b"third";

fn fixture() -> (Vec<u8>, Collection) {
    let mut manifest = directory_manifest(FIRST.len() as u64);
    for (id, path, payload) in [
        ("00000001", "directory/two.bin", SECOND),
        ("00000002", "directory/z.bin", THIRD),
    ] {
        manifest.entries.push(ManifestEntry {
            id: id.into(),
            kind: ManifestEntryKind::File,
            path: ManifestPath::from_path(Path::new(path), true).unwrap(),
            payload: Some(ManifestPayload {
                collection_name: format!(".sendmer/entry/{id}"),
                size: payload.len() as u64,
            }),
            metadata: Default::default(),
        });
    }
    let bytes = manifest.to_json_bytes().unwrap();
    let collection: Collection = [
        (MANIFEST_COLLECTION_NAME, Hash::new(&bytes)),
        (".sendmer/entry/00000000", Hash::new(FIRST)),
        (".sendmer/entry/00000001", Hash::new(SECOND)),
        (".sendmer/entry/00000002", Hash::new(THIRD)),
    ]
    .into_iter()
    .collect();
    (bytes, collection)
}

async fn settle(db: Store, lease: ReceiveCacheLease) {
    db.sync_db().await.unwrap();
    db.shutdown().await.unwrap();
    drop(db);
    lease.preserve().unwrap();
}

#[tokio::test]
async fn directory_recovery_observation_requires_actual_partial_payload() {
    let root = tempfile::tempdir().unwrap();
    let options = ReceiveCacheOptions::new(root.path().join("cache"));
    let (bytes, collection) = fixture();
    let memory = MemStore::new();
    let root_tag = collection.clone().store(&memory).await.unwrap();
    let hash = HashAndFormat {
        hash: root_tag.hash(),
        format: BlobFormat::HashSeq,
    };
    let expected = ReceiveDirectoryExpectation {
        root_hash: *hash.hash.as_bytes(),
        entry_count: 3,
        file_count: 3,
        total_size_bytes: (FIRST.len() + SECOND.len() + THIRD.len()) as u64,
        manifest_bytes: bytes.len() as u64,
        manifest_digest: Sha256::digest(&bytes).into(),
    };
    let lease = ReceiveCacheLease::open(&options, hash).unwrap();
    let db: Store = load_fs_store(lease.entry_dir()).await.unwrap().into();
    let _manifest = db.add_bytes(bytes).temp_tag().await.unwrap();
    let _root = collection.store(&db).await.unwrap();
    // A genuine nonempty partial collection, but no file payload bytes.
    let metadata_only = db.remote().local(hash).await.unwrap();
    assert!(metadata_only.local_bytes() > 0 && !metadata_only.is_complete());
    assert!(observe(&db, expected).await.is_err());
    let first = db.add_bytes(FIRST.to_vec()).temp_tag().await.unwrap();
    let before = observe(&db, expected).await.unwrap();
    assert_eq!(before.verified_payload, FIRST.len() as u64);
    drop((first, _manifest, _root));
    settle(db, lease).await;

    let lease = ReceiveCacheLease::open(&options, hash).unwrap();
    let db: Store = load_fs_store(lease.entry_dir()).await.unwrap().into();
    let reopened = observe(&db, expected).await.unwrap();
    assert!(before == reopened);
    for wrong in [
        ReceiveDirectoryExpectation {
            root_hash: [0; 32],
            ..expected
        },
        ReceiveDirectoryExpectation {
            entry_count: 4,
            ..expected
        },
        ReceiveDirectoryExpectation {
            file_count: 2,
            ..expected
        },
        ReceiveDirectoryExpectation {
            total_size_bytes: expected.total_size_bytes + 1,
            ..expected
        },
        ReceiveDirectoryExpectation {
            manifest_bytes: expected.manifest_bytes + 1,
            ..expected
        },
        ReceiveDirectoryExpectation {
            manifest_digest: [0; 32],
            ..expected
        },
    ] {
        assert!(observe(&db, wrong).await.is_err());
    }
    let _second = db.add_bytes(SECOND.to_vec()).temp_tag().await.unwrap();
    let changed = observe(&db, expected).await.unwrap();
    assert_eq!(
        changed.verified_payload,
        (FIRST.len() + SECOND.len()) as u64
    );
    assert!(changed != before && changed.missing != before.missing);
    let _third = db.add_bytes(THIRD.to_vec()).temp_tag().await.unwrap();
    assert!(db.remote().local(hash).await.unwrap().is_complete());
    assert!(observe(&db, expected).await.is_err());
    drop((_second, _third));
    settle(db, lease).await;
    assert!(!root.path().join("output").exists());
}
