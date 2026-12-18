//! Test-only evidence from the original CandidateWorker's actual FsStore.
//! This observes executed BAO exports, not serialized GET frames.
use super::*;
use iroh_blobs::{
    hashseq::HashSeq,
    protocol::{ChunkRanges, ChunkRangesSeq},
};

const PREFIX: &str = "exporting bao: ";
const TRACE_READY: &str = "candidate synthetic fixture FsStore trace ready";
const MAX_TRACE_BYTES: u64 = 256 * 1024;

pub(super) fn start_trace(root: &Path) {
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter("iroh_blobs::store::fs=trace")
        .without_time()
        .with_ansi(false)
        .with_writer(File::create(root.join("sender-ranges")).unwrap())
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();
    // A separate non-export record proves the filter and writer are active.
    tracing::trace!(target: "iroh_blobs::store::fs", "{TRACE_READY}");
}

// Extract the exact rendered hash and ChunkRanges from the dependency's
// existing trace. Reject malformed matching records instead of ignoring them.
// Size is not part of the request and is deliberately not compared.
fn exports(trace: &str) -> Vec<String> {
    trace
        .lines()
        .filter_map(|line| line.split_once(PREFIX))
        .map(|(_, value)| {
            let (range, size) = value.rsplit_once(" size=").expect("BAO export size");
            assert!(size.parse::<u64>().is_ok(), "invalid BAO export size");
            range.to_owned()
        })
        .collect()
}

fn read_exports(root: &Path) -> Vec<String> {
    let path = root.join("sender-ranges");
    let size = fs::metadata(&path).unwrap().len();
    assert!(size <= MAX_TRACE_BYTES, "BAO trace too large: {size}");
    let trace = fs::read_to_string(path).unwrap();
    assert!(
        trace.lines().any(|line| line.contains(TRACE_READY)),
        "FsStore trace filter/writer did not record self-check; bytes={size}"
    );
    exports(&trace)
}

// Model real FsStore exports for valid fixture offsets in a GET. In iroh-blobs
// 0.103.1, provider::handle_get_impl sends offset 0 directly and lazily calls
// Store::get_bytes(root) before the first nonempty child range. That internal
// read itself calls export_bao(root, all), once per request, even if root was
// already sent or not requested on the Wire. It is not a further network GET.
fn projected(request: &GetRequest, links: &HashSeq) -> Vec<String> {
    let mut result = Vec::new();
    let root_range = &request.ranges[0];
    if !root_range.is_empty() {
        result.push(format!("{} {root_range:?}", request.hash));
    }
    let mut decoded = false;
    for (index, hash) in links.iter().enumerate() {
        let chunks = &request.ranges[index as u64 + 1];
        if chunks.is_empty() {
            continue;
        }
        if !decoded {
            result.push(format!("{} {:?}", request.hash, ChunkRanges::all()));
            decoded = true;
        }
        result.push(format!("{hash} {chunks:?}"));
    }
    result
}

pub(super) struct ResumeRanges {
    before: Vec<String>,
    expected: Vec<String>,
    wire: wire_requests::ExpectedRequests,
}

impl ResumeRanges {
    pub(super) async fn from_cache(root: &Path, store: &FsStore, missing: &GetRequest) -> Self {
        let links = HashSeq::new(store.get_bytes(missing.hash).await.unwrap()).unwrap();
        // Collection metadata + manifest + the two fixture files.
        assert_eq!(links.len(), 4);
        let preflight = GetRequest::new(missing.hash, ChunkRangesSeq::verified_child_sizes());
        let mut expected = projected(&preflight, &links);
        assert_eq!(expected.len(), 6);
        for index in 0..2 {
            let metadata = GetRequest::blob(links.get(index).unwrap());
            expected.extend(projected(&metadata, &links));
        }
        assert_eq!(expected.len(), 8);
        let before = read_exports(root);
        // The new, empty receiver cache initially requests the complete
        // collection; all actual exports start before the partial pause.
        // Exact total and order also reject unexpected duplicate exports.
        let full = projected(&GetRequest::all(missing.hash), &links);
        assert_eq!(full.len(), 6);
        let mut original = expected.clone();
        original.extend(full.iter().cloned());
        assert_eq!(
            before, original,
            "original preflight and first data exports differ"
        );
        let resumed = projected(missing, &links);
        assert!(!resumed.is_empty());
        assert_ne!(resumed, full);
        expected.extend(resumed);
        // Both first Core cleanup and independent cache inspection precede
        // grant-ready. The sender is live but cannot yet receive resume.
        let wire = wire_requests::ExpectedRequests::new(&links, missing);
        Self {
            before,
            expected,
            wire,
        }
    }

    pub(super) fn assert_after(&self, root: &Path) {
        let after = read_exports(root);
        let tail = after
            .strip_prefix(self.before.as_slice())
            .expect("original exports changed");
        assert_eq!(
            tail,
            self.expected.as_slice(),
            "resumed BAO export sequence differs"
        );
        eprintln!("directory candidate actual resumed BAO exports match cache missing ranges");
        self.wire.assert_after(root);
    }
}

#[test]
fn export_trace_only_selects_actual_bao_and_preserves_ranges() {
    assert_eq!(
        exports(
            "TRACE iroh_blobs::store::fs: exporting bao: hash [1..3, 5..] size=8192\nTRACE iroh_blobs::store::fs: other"
        ),
        ["hash [1..3, 5..]"]
    );
}

#[test]
#[should_panic(expected = "BAO export size")]
fn malformed_matching_export_is_not_silently_ignored() {
    exports("TRACE iroh_blobs::store::fs: exporting bao: hash [1..]");
}

#[test]
fn projection_skips_empty_offsets_and_stops_at_collection_end() {
    let hash = Hash::from_bytes([1; 32]);
    let children = [Hash::from_bytes([2; 32]), Hash::from_bytes([3; 32])];
    let links: HashSeq = children.into_iter().collect();
    let all = ChunkRanges::all();
    let empty = ChunkRanges::empty();
    let request = GetRequest::new(
        hash,
        ChunkRangesSeq::from_ranges_infinite([empty, all.clone()]),
    );
    assert_eq!(
        projected(&request, &links),
        [
            format!("{hash} {all:?}"),
            format!("{} {all:?}", children[0]),
            format!("{} {all:?}", children[1])
        ]
    );
    assert_eq!(
        projected(&GetRequest::blob(hash), &links),
        [format!("{hash} {all:?}")]
    );
}

#[test]
fn collection_export_models_exactly_one_internal_root_read() {
    let root = Hash::from_bytes([1; 32]);
    let child = Hash::from_bytes([2; 32]);
    let links: HashSeq = std::iter::once(child).collect();
    let all = ChunkRanges::all();
    let empty = ChunkRanges::empty();
    let root_record = format!("{root} {all:?}");
    let child_record = format!("{child} {all:?}");
    assert_eq!(
        projected(&GetRequest::all(root), &links),
        [
            root_record.clone(),
            root_record.clone(),
            child_record.clone()
        ]
    );
    assert_eq!(
        projected(
            &GetRequest::new(root, ChunkRangesSeq::from_ranges([empty, all])),
            &links
        ),
        [root_record.clone(), child_record]
    );
    assert_eq!(projected(&GetRequest::blob(root), &links), [root_record]);
}
