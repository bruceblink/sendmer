//! Typed decoded GET observations from the test-owned CandidateWorker.
use super::*;
use iroh_blobs::{hashseq::HashSeq, protocol::ChunkRangesSeq};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const MAX_SNAPSHOT_BYTES: u64 = 64 * 1024;

pub(super) fn write_snapshot(root: &Path, name: &str, observer: &ProviderRequestObserver) {
    let records: Vec<_> = observer
        .snapshot()
        .into_iter()
        .map(|record| Record {
            connection: record.connection_id,
            generation: record
                .connection_generation
                .expect("observed connection start"),
            request: record.request_id,
            decoded: record.request,
        })
        .collect();
    let out = serde_json::to_vec(&records).unwrap();
    assert!(out.len() as u64 <= MAX_SNAPSHOT_BYTES);
    fs::write(root.join(name), out).unwrap();
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    connection: u64,
    generation: u64,
    request: u64,
    decoded: GetRequest,
}

fn parse(snapshot: &[u8]) -> Vec<Record> {
    let records: Vec<Record> = serde_json::from_slice(snapshot).expect("decoded GET snapshot");
    let mut identities = HashSet::new();
    let mut connections = HashMap::new();
    for record in &records {
        assert_ne!(record.generation, 0, "missing connection generation");
        assert!(
            identities.insert((record.generation, record.request)),
            "duplicate provider request identity"
        );
        let connection = connections
            .entry(record.generation)
            .or_insert(record.connection);
        assert_eq!(
            *connection, record.connection,
            "changed connection identity"
        );
    }
    records
}

fn read(root: &Path, name: &str) -> Vec<Record> {
    let path = root.join(name);
    assert!(fs::metadata(&path).unwrap().len() <= MAX_SNAPSHOT_BYTES);
    parse(&fs::read(path).unwrap())
}

pub(super) struct ExpectedRequests {
    first: Vec<GetRequest>,
    resumed: Vec<GetRequest>,
}

impl ExpectedRequests {
    pub(super) fn new(links: &HashSeq, missing: &GetRequest) -> Self {
        let preflight = [
            GetRequest::new(missing.hash, ChunkRangesSeq::verified_child_sizes()),
            GetRequest::blob(links.get(0).unwrap()),
            GetRequest::blob(links.get(1).unwrap()),
        ];
        let mut first = preflight.to_vec();
        first.push(GetRequest::all(missing.hash));
        let mut resumed = preflight.to_vec();
        resumed.push(missing.clone());
        assert_ne!(first, resumed);
        Self { first, resumed }
    }

    pub(super) fn assert_after(&self, root: &Path) {
        let first = read(root, "wire-first");
        let second = read(root, "wire-second");
        let final_snapshot = read(root, "wire-final");
        self.assert_sequences(&first, &second);
        assert_eq!(final_snapshot, second, "GET after second settlement");
        eprintln!(
            "directory candidate typed decoded Wire GET sequence matches cache missing ranges"
        );
    }

    fn assert_sequences(&self, first: &[Record], second: &[Record]) {
        assert_eq!(first.len(), 4, "first GET count");
        assert_eq!(second.len(), 8, "total GET count");
        assert_eq!(&second[..4], first, "original GET evidence changed");
        assert_eq!(
            first.iter().map(|item| &item.decoded).collect::<Vec<_>>(),
            self.first.iter().collect::<Vec<_>>(),
            "first decoded GET sequence"
        );
        let resumed = &second[4..];
        assert_eq!(
            resumed.iter().map(|item| &item.decoded).collect::<Vec<_>>(),
            self.resumed.iter().collect::<Vec<_>>(),
            "resumed decoded GET sequence"
        );
        assert!(
            resumed
                .iter()
                .all(|item| first.iter().all(|old| old.generation != item.generation)),
            "resumed GET reused an original Core connection generation"
        );
    }
}

fn record(generation: u64, decoded: GetRequest) -> Record {
    Record {
        connection: 1,
        generation,
        request: 2,
        decoded,
    }
}

#[test]
#[should_panic(expected = "duplicate provider request identity")]
fn duplicate_identity_is_rejected() {
    let hash = Hash::from_bytes([1; 32]);
    let records = [
        record(1, GetRequest::blob(hash)),
        record(1, GetRequest::all(hash)),
    ];
    parse(&serde_json::to_vec(&records).unwrap());
}

#[test]
#[should_panic(expected = "decoded GET snapshot")]
fn missing_request_is_rejected() {
    parse(br#"[{"connection":1,"generation":1,"request":2}]"#);
}

#[test]
fn recycled_raw_ids_are_distinguished_by_connection_generation() {
    let hash = Hash::from_bytes([1; 32]);
    let records = vec![
        record(1, GetRequest::blob(hash)),
        record(2, GetRequest::all(hash)),
    ];
    assert_eq!(parse(&serde_json::to_vec(&records).unwrap()), records);
}

#[test]
#[should_panic(expected = "changed connection identity")]
fn conflicting_generation_mapping_is_rejected() {
    let hash = Hash::from_bytes([1; 32]);
    let first = record(1, GetRequest::blob(hash));
    let mut second = record(1, GetRequest::all(hash));
    second.connection = 3;
    second.request = 4;
    parse(&serde_json::to_vec(&[first, second]).unwrap());
}

#[test]
fn nontrivial_missing_ranges_survive_snapshot_roundtrip() {
    use iroh_blobs::protocol::ChunkRanges;

    let hash = Hash::from_bytes([1; 32]);
    let request = GetRequest::new(
        hash,
        ChunkRangesSeq::from_ranges([ChunkRanges::empty(), ChunkRanges::all()]),
    );
    let records = vec![record(1, request)];
    assert_eq!(parse(&serde_json::to_vec(&records).unwrap()), records);
}
