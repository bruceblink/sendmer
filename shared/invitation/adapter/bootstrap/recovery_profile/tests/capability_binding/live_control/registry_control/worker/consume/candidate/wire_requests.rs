//! Exact decoded GET observations from the test-owned CandidateWorker.
use super::*;
use iroh_blobs::{hashseq::HashSeq, protocol::ChunkRangesSeq};
use std::collections::HashSet;

const MAX_SNAPSHOT_BYTES: u64 = 64 * 1024;

pub(super) fn write_snapshot(root: &Path, name: &str, observer: &ProviderRequestObserver) {
    let mut out = Vec::new();
    for record in observer.snapshot() {
        writeln!(
            out,
            "{}\t{}\t{}\t{:?}",
            record.connection_id,
            record
                .connection_generation
                .expect("observed connection start"),
            record.request_id,
            record.request
        )
        .unwrap();
    }
    assert!(out.len() as u64 <= MAX_SNAPSHOT_BYTES);
    fs::write(root.join(name), out).unwrap();
}

#[derive(Debug, PartialEq, Eq)]
struct Record {
    connection: u64,
    generation: u64,
    request: u64,
    decoded: String,
}

fn parse(snapshot: &str) -> Vec<Record> {
    let mut identities = HashSet::new();
    snapshot
        .lines()
        .map(|line| {
            let mut fields = line.splitn(4, '\t');
            let connection = fields.next().unwrap().parse::<u64>().unwrap();
            let generation = fields.next().unwrap().parse::<u64>().unwrap();
            let request = fields.next().unwrap().parse::<u64>().unwrap();
            let decoded = fields.next().expect("decoded GET").to_owned();
            assert!(!decoded.is_empty(), "empty decoded GET");
            assert!(
                identities.insert((generation, request)),
                "duplicate provider request identity"
            );
            Record {
                connection,
                generation,
                request,
                decoded,
            }
        })
        .collect()
}

fn read(root: &Path, name: &str) -> Vec<Record> {
    let path = root.join(name);
    assert!(fs::metadata(&path).unwrap().len() <= MAX_SNAPSHOT_BYTES);
    parse(&fs::read_to_string(path).unwrap())
}

pub(super) struct ExpectedRequests {
    first: Vec<String>,
    resumed: Vec<String>,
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
        Self {
            first: first.iter().map(|request| format!("{request:?}")).collect(),
            resumed: resumed
                .iter()
                .map(|request| format!("{request:?}"))
                .collect(),
        }
    }

    pub(super) fn assert_after(&self, root: &Path) {
        let first = read(root, "wire-first");
        let second = read(root, "wire-second");
        self.assert_sequences(&first, &second);
        eprintln!("directory candidate decoded Wire GET sequence matches cache missing ranges");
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

#[test]
#[should_panic(expected = "duplicate provider request identity")]
fn duplicate_identity_is_rejected() {
    parse("1\t1\t2\tfirst\n1\t1\t2\tsecond");
}

#[test]
#[should_panic(expected = "decoded GET")]
fn missing_request_is_rejected() {
    parse("1\t1\t2");
}

#[test]
fn recycled_raw_ids_are_distinguished_by_connection_generation() {
    let records = parse("1\t1\t2\tfirst\n1\t2\t2\tsecond");
    assert_eq!(records[0].connection, records[1].connection);
    assert_eq!(records[0].request, records[1].request);
    assert_ne!(records[0].generation, records[1].generation);
}
