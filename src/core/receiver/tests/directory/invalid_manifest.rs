//! Malformed but hash-consistent metadata served by an actual local provider.
//! Test data is constructed in memory and never used as a filesystem path.

use super::*;
use crate::core::manifest::{PathEncoding, UnixTimestamp};

type InvalidCase = (&'static str, Vec<u8>, &'static str);

fn invalid_cases(size: u64) -> Vec<InvalidCase> {
    let valid = directory_manifest(size);
    let mut cases = Vec::new();

    // Serialize the invalid structures without the trusted sender's
    // validation. No production path, protocol or validator is bypassed.
    let mut add = |label, manifest: TransferManifest, reason| {
        assert!(manifest.validate().is_err());
        cases.push((label, serde_json::to_vec(&manifest).unwrap(), reason));
    };

    let mut manifest = valid.clone();
    manifest.schema_version = 2;
    add(
        "schema",
        manifest,
        "unsupported transfer manifest schema version",
    );

    let mut manifest = valid.clone();
    manifest.root.path.components[0] = "..".into();
    add("root_component", manifest, "invalid path component");

    let mut manifest = valid.clone();
    manifest.entries[0].path.components[1] = "..".into();
    add("entry_component", manifest, "invalid path component");

    let mut manifest = valid.clone();
    manifest.entries[0].path.components[1] = "a/b".into();
    add(
        "separator",
        manifest,
        "manifest path component contains a separator",
    );

    let mut manifest = valid.clone();
    manifest.root.path.encoding = PathEncoding::UnixBytesHex;
    manifest.root.path.components = vec!["6469726563746f7279".into()];
    manifest.entries[0].path.encoding = PathEncoding::UnixBytesHex;
    manifest.entries[0].path.components = vec!["6469726563746f7279".into(), "2e2e".into()];
    add(
        "encoded_component",
        manifest,
        "encoded manifest path component cannot be traversal",
    );

    let mut manifest = valid.clone();
    manifest.entries[0].path.components[0] = "other".into();
    add(
        "outside_root",
        manifest,
        "manifest entry path is outside the root",
    );

    let mut manifest = valid.clone();
    manifest.entries[0]
        .path
        .components
        .insert(1, "missing".into());
    add(
        "missing_parent",
        manifest,
        "manifest entry is missing its directory parent",
    );

    let mut manifest = valid.clone();
    manifest.entries[0].metadata.modified = Some(UnixTimestamp {
        seconds: 0,
        nanos: 1_000_000_000,
    });
    add(
        "timestamp",
        manifest,
        "manifest timestamp nanos are invalid",
    );

    let mut manifest = valid;
    manifest.entries[0]
        .payload
        .as_mut()
        .unwrap()
        .collection_name = "other".into();
    add(
        "payload_name",
        manifest,
        "manifest payload collection name is not reserved",
    );

    cases.push((
        "malformed_json",
        b"{".to_vec(),
        "invalid transfer manifest JSON",
    ));
    cases
}

#[tokio::test]
async fn directory_wire_rejects_hash_consistent_invalid_manifests() {
    let root = tempfile::tempdir().unwrap();
    let output = root.path().join("output");
    std::fs::create_dir(&output).unwrap();
    let sentinel = root.path().join("sentinel");
    std::fs::write(&sentinel, b"unchanged").unwrap();

    // A large enough blob distinguishes the verified child-size probes
    // from a complete payload request. Its data need never be exported.
    let payload = vec![0x73_u8; 64 * 1024 + 13];
    let size = payload.len() as u64;
    for (label, bytes, reason) in invalid_cases(size) {
        let digest: [u8; 32] = Sha256::digest(&bytes).into();
        let manifest_bytes = bytes.len() as u64;
        let observed = ObservedDirectory::with_manifest(bytes, &payload, size).await;
        assert_eq!(observed.expected.manifest_digest, digest);
        assert_eq!(observed.expected.manifest_bytes, manifest_bytes);
        assert_eq!(
            observed.expected.root_hash,
            *observed.ticket.hash().as_bytes()
        );
        assert_eq!(observed.expected.entry_count, 1);
        assert_eq!(observed.expected.file_count, 1);
        assert_eq!(observed.expected.total_size_bytes, size);

        let failure = assert_metadata_rejection(
            &observed.ticket.to_string(),
            options(&output),
            observed.expected,
        )
        .await;
        assert!(
            failure
                .chain()
                .any(|cause| cause.to_string().contains(reason)),
            "unexpected validation stage for {label}"
        );
        observed.assert_preflight_prefix(label, 3);
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"unchanged");
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 2);
        observed.close().await;
    }

    // Positive control of the same provider fixture and output directory.
    let observed = ObservedDirectory::new(&payload, size).await;
    let received = receive_expected_directory(
        &observed.ticket.to_string(),
        options(&output),
        observed.expected,
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(received.file_path, output.join("directory"));
    assert_eq!(
        std::fs::read(received.file_path.join("one.bin")).unwrap(),
        payload
    );
    let actual = observed.take();
    assert_eq!(actual.len(), 4);
    assert!(actual[..3] == observed.preflight());
    let full = GetRequest::all(observed.ticket.hash());
    for index in 0..4_u64 {
        assert!(actual[3].ranges[index] == full.ranges[index]);
    }
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"unchanged");
    assert_eq!(std::fs::read_dir(&output).unwrap().count(), 1);
    observed.close().await;
}
