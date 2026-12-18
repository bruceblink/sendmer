//! Bounded local directory payload observations; never network authority.

use super::super::recovery_error;
use super::diagnose;
use crate::core::{
    manifest::{
        MANIFEST_COLLECTION_NAME, MAX_MANIFEST_BYTES, MAX_MANIFEST_ENTRIES, TransferManifest,
    },
    options::{MAX_LEGACY_COLLECTION_ITEMS, MAX_LEGACY_COLLECTION_METADATA_BYTES},
    receiver::{
        entry::{ReceiveDirectoryExpectation, ReceiveExpectation},
        tm1_quota::validate_expected_manifest,
    },
};
use iroh_blobs::{
    BlobFormat, Hash, HashAndFormat,
    api::{Store, proto::BlobStatus},
    format::collection::Collection,
    protocol::{ChunkRanges, GetRequest},
};
use std::{collections::BTreeMap, time::Duration};

// These conservative limits govern optional recovery evidence, not ordinary
// directory transfers. Store internals can allocate before returning ranges;
// this is not a process-wide allocator or hard real-time deadline.
const MAX_EVIDENCE_FILES: u64 = 1024;
const MAX_EVIDENCE_ENTRIES: u64 = 4096;
const MAX_EVIDENCE_BOUNDARIES: usize = 8192;
const OBSERVATION_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(PartialEq, Eq)]
pub(in crate::core::receiver) struct DirectoryCacheObservation {
    expected: ReceiveDirectoryExpectation,
    pub(in crate::core::receiver) verified_payload: u64,
    pub(in crate::core::receiver) missing: GetRequest,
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

fn validate_budget(expected: ReceiveDirectoryExpectation) -> anyhow::Result<()> {
    anyhow::ensure!(
        expected.entry_count <= MAX_EVIDENCE_ENTRIES
            && expected.entry_count <= MAX_MANIFEST_ENTRIES as u64
            && expected.file_count <= MAX_EVIDENCE_FILES
            && expected.file_count <= expected.entry_count
            && expected.file_count < MAX_LEGACY_COLLECTION_ITEMS as u64
            && expected.manifest_bytes <= MAX_MANIFEST_BYTES as u64
    );
    Ok(())
}

fn charge_boundaries(remaining: &mut usize, count: usize) -> anyhow::Result<()> {
    *remaining = remaining
        .checked_sub(count)
        .ok_or_else(|| anyhow::anyhow!("directory recovery range budget exceeded"))?;
    Ok(())
}

async fn approved_collection(
    db: &Store,
    expected: ReceiveDirectoryExpectation,
) -> anyhow::Result<(Collection, TransferManifest)> {
    validate_budget(expected)?;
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
    let missing = local.missing();
    anyhow::ensure!(missing.ranges[0].boundaries().len() <= MAX_EVIDENCE_BOUNDARIES);
    let verified = local.local_bytes();
    anyhow::ensure!(verified <= declared, "payload ranges exceed approved size");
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
pub(in crate::core::receiver) async fn observe(
    db: &Store,
    expected: ReceiveDirectoryExpectation,
) -> anyhow::Result<DirectoryCacheObservation> {
    diagnose(
        "observe_timeout",
        tokio::time::timeout(OBSERVATION_TIMEOUT, observe_inner(db, expected))
            .await
            .map_err(|_| recovery_error()),
    )?
    .map_err(|_| recovery_error())
}

async fn observe_inner(
    db: &Store,
    expected: ReceiveDirectoryExpectation,
) -> anyhow::Result<DirectoryCacheObservation> {
    let (collection, manifest) =
        diagnose("observe_metadata", approved_collection(db, expected).await)?;
    let local = diagnose(
        "observe_root_ranges",
        db.remote()
            .local(HashAndFormat {
                hash: Hash::from_bytes(expected.root_hash),
                format: BlobFormat::HashSeq,
            })
            .await
            .map_err(anyhow::Error::from),
    )?;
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
    let mut remaining_boundaries = MAX_EVIDENCE_BOUNDARIES;
    for (index, (name, hash)) in collection.iter().enumerate() {
        let requested = &missing.ranges[index as u64 + 2];
        charge_boundaries(&mut remaining_boundaries, requested.boundaries().len())?;
        if name == MANIFEST_COLLECTION_NAME {
            anyhow::ensure!(requested.is_empty());
            continue;
        }
        let size = payloads
            .remove(name.as_str())
            .ok_or_else(|| anyhow::anyhow!("unapproved payload mapping"))?;
        let (verified, raw_missing) = diagnose(
            "observe_payload_ranges",
            payload_observation(db, *hash, size).await,
        )?;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_recovery_budgets_reject_over_limit() {
        let expected = ReceiveDirectoryExpectation {
            root_hash: [0; 32],
            entry_count: MAX_EVIDENCE_ENTRIES,
            file_count: MAX_EVIDENCE_FILES,
            total_size_bytes: 1,
            manifest_bytes: MAX_MANIFEST_BYTES as u64,
            manifest_digest: [0; 32],
        };
        assert!(validate_budget(expected).is_ok());
        assert!(
            validate_budget(ReceiveDirectoryExpectation {
                file_count: MAX_EVIDENCE_FILES + 1,
                ..expected
            })
            .is_err()
        );
        assert!(
            validate_budget(ReceiveDirectoryExpectation {
                entry_count: MAX_EVIDENCE_ENTRIES + 1,
                ..expected
            })
            .is_err()
        );
        assert!(
            validate_budget(ReceiveDirectoryExpectation {
                manifest_bytes: MAX_MANIFEST_BYTES as u64 + 1,
                ..expected
            })
            .is_err()
        );
        let mut budget = MAX_EVIDENCE_BOUNDARIES;
        charge_boundaries(&mut budget, MAX_EVIDENCE_BOUNDARIES - 1).unwrap();
        charge_boundaries(&mut budget, 1).unwrap();
        assert!(charge_boundaries(&mut budget, 1).is_err());
        assert_eq!(budget, 0);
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
}
