//! Verify actual directory recovery observations against a real reopened store.

use super::*;
use crate::core::{
    receive_cache::ReceiveCacheLease, receiver::resume::observe_directory_cache as observe,
    storage::load_fs_store,
};
use iroh_blobs::{HashAndFormat, api::Store};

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
