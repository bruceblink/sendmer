//! Independent real-provider evidence for directory approval preflight.
//! Size probes include verified last chunks; they are not bulk payload GETs.

use super::*;
use iroh_blobs::protocol::{ChunkRangesSeq, GetRequest};
use iroh_blobs::provider::events::{EventMask, ProviderMessage, RequestMode};
use std::sync::Mutex;
use tokio::task::JoinHandle;

type Requests = Arc<Mutex<Vec<GetRequest>>>;

struct ObservedDirectory {
    router: Router,
    ticket: BlobTicket,
    expected: ReceiveDirectoryExpectation,
    metadata: [Hash; 2],
    requests: Requests,
    observer: JoinHandle<()>,
}

impl ObservedDirectory {
    async fn new(payload: &[u8], declared_size: u64) -> Self {
        let bytes = directory_manifest(declared_size).to_json_bytes().unwrap();
        Self::with_manifest(bytes, payload, declared_size).await
    }

    async fn with_manifest(bytes: Vec<u8>, payload: &[u8], declared_size: u64) -> Self {
        let requests = Requests::default();
        let observed = requests.clone();
        let (events, mut rx) = EventSender::channel(
            32,
            EventMask {
                get: RequestMode::Intercept,
                ..EventMask::DEFAULT
            },
        );
        let observer = tokio::spawn(async move {
            while let Some(message) = rx.recv().await {
                if let ProviderMessage::GetRequestReceived(message) = message {
                    // Record before allowing the real request. Never block
                    // an unexpected GET to manufacture a passing test.
                    observed.lock().unwrap().push(message.request.clone());
                    let _ = message.tx.send(Ok(())).await;
                }
            }
        });
        let (router, ticket, expected, metadata) =
            share_directory_bytes_with_events(bytes, payload, declared_size, Some(events)).await;
        Self {
            router,
            ticket,
            expected,
            metadata,
            requests,
            observer,
        }
    }

    fn preflight(&self) -> [GetRequest; 3] {
        [
            GetRequest::new(self.ticket.hash(), ChunkRangesSeq::verified_child_sizes()),
            GetRequest::blob(self.metadata[0]),
            GetRequest::blob(self.metadata[1]),
        ]
    }

    fn take(&self) -> Vec<GetRequest> {
        std::mem::take(&mut *self.requests.lock().unwrap())
    }

    fn assert_preflight_prefix(&self, phase: &str, count: usize) {
        let actual = self.take();
        let allowed = self.preflight();
        // Do not log raw hashes, ticket or address. Exact range equality
        // distinguishes size probes from later complete payload requests.
        assert!(
            actual == allowed[..count],
            "unexpected provider GETs in {phase}; observed={} expected={count}",
            actual.len()
        );
        eprintln!(
            "directory_wire_evidence phase={phase} get_count={count} exact_preflight_prefix=true bulk_gets=0"
        );
    }

    async fn close(self) {
        self.router.shutdown().await.unwrap();
        self.observer.abort();
        let _ = self.observer.await;
    }
}

fn options(output: &Path) -> ReceiveOptions {
    // One metadata/data attempt makes this request-sequence proof independent
    // of the separate retry coverage. Retain production default policy.
    let mut options = receive_options(output);
    options.retry_policy.size_fetch_retry_limit = 1;
    options.retry_policy.download_retry_limit = 1;
    options
}

#[tokio::test]
async fn directory_wire_preflight_rejects_unapproved_bulk_requests() {
    let root = tempfile::tempdir().unwrap();
    let output = root.path().join("output");
    std::fs::create_dir(&output).unwrap();
    let payload = vec![0x71_u8; 64 * 1024 + 13];
    let observed = ObservedDirectory::new(&payload, payload.len() as u64).await;
    let ticket = observed.ticket.to_string();
    let expected = observed.expected;
    let mut other_root = expected.root_hash;
    other_root[0] ^= 1;
    let mut other_digest = expected.manifest_digest;
    other_digest[0] ^= 1;
    for (phase, mismatch, count) in [
        (
            "root_mismatch",
            ReceiveDirectoryExpectation {
                root_hash: other_root,
                ..expected
            },
            0,
        ),
        (
            "file_count_bound",
            ReceiveDirectoryExpectation {
                file_count: 0,
                ..expected
            },
            1,
        ),
        (
            "manifest_length",
            ReceiveDirectoryExpectation {
                manifest_bytes: expected.manifest_bytes + 1,
                ..expected
            },
            2,
        ),
        (
            "manifest_digest",
            ReceiveDirectoryExpectation {
                manifest_digest: other_digest,
                ..expected
            },
            3,
        ),
    ] {
        assert_metadata_rejection(&ticket, options(&output), mismatch).await;
        observed.assert_preflight_prefix(phase, count);
    }
    // Positive control: the identical root and approved summary must cause
    // a real complete data GET after the same three metadata requests.
    let result = receive_expected_directory(&ticket, options(&output), expected, None, None)
        .await
        .unwrap();
    let actual = observed.take();
    let preflight = observed.preflight();
    assert_eq!(actual.len(), 4, "expected one bulk GET after preflight");
    assert!(actual[..3] == preflight);
    let empty = MemStore::new();
    let expected_request = empty
        .remote()
        .local(observed.ticket.hash_and_format())
        .await
        .unwrap()
        .missing();
    assert!(
        actual[3] == expected_request,
        "expected complete collection GET"
    );
    // Independently ensure the expected request includes every fixture blob.
    let full = GetRequest::all(observed.ticket.hash());
    for index in 0..4_u64 {
        assert!(actual[3].ranges[index] == full.ranges[index]);
    }
    empty.shutdown().await.unwrap();
    assert_eq!(result.file_path, output.join("directory"));
    assert_eq!(
        std::fs::read(result.file_path.join("one.bin")).unwrap(),
        payload
    );
    eprintln!(
        "directory_wire_evidence phase=approved get_count=4 exact_preflight_prefix=true bulk_gets=1 output_verified=true"
    );
    observed.close().await;
}

#[tokio::test]
async fn directory_wire_rejects_actual_payload_mapping_mismatch() {
    let root = tempfile::tempdir().unwrap();
    let output = root.path().join("output");
    std::fs::create_dir(&output).unwrap();
    let payload = vec![0x72_u8; 64 * 1024 + 13];
    // The summary and canonical manifest agree, but the actual verified
    // collection child size is larger. No bulk GET may be requested.
    let observed = ObservedDirectory::new(&payload, payload.len() as u64 - 1).await;
    let failure = assert_metadata_rejection(
        &observed.ticket.to_string(),
        options(&output),
        observed.expected,
    )
    .await;
    assert!(
        failure
            .chain()
            .any(|cause| cause.to_string() == "manifest payload mapping mismatch")
    );
    observed.assert_preflight_prefix("payload_mapping", 3);
    observed.close().await;
}

#[path = "invalid_manifest.rs"]
mod invalid_manifest;
