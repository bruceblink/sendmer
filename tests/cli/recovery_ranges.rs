//! Observe real provider requests across a receiver process crash.
//! This fixture is deliberately independent of sendmer's sender telemetry.
//! It uses the locked iroh-blobs provider, not a mock or a wire protocol fork.

use super::sendmer_bin;
use iroh::{Endpoint, EndpointAddr, RelayMode, endpoint::presets, protocol::Router};
use iroh_blobs::format::collection::Collection;
use iroh_blobs::hashseq::HashSeq;
use iroh_blobs::protocol::{ALPN, ChunkRanges, ChunkRangesSeq, GetRequest};
use iroh_blobs::provider::events::{
    EventMask, EventSender, ProviderMessage, RequestMode, RequestUpdate, ThrottleMode,
};
use iroh_blobs::store::fs::FsStore;
use iroh_blobs::ticket::BlobTicket;
use iroh_blobs::{BlobFormat, BlobsProtocol};
use sendmer::RecoverySnapshot;
use std::io::{Read, Seek, SeekFrom};
use std::net::SocketAddr;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

const FIRST_BYTES: usize = 64 * 1024;
const SECOND_BYTES: usize = 2 * 1024 * 1024 + 13;
const MINIMUM_CHECKPOINT: u64 = 256 * 1024;
const INITIAL_RATE: u64 = 256 * 1024;

#[derive(Clone)]
struct Observation {
    request: GetRequest,
    payload_sent: Option<u64>,
    overhead_sent: Option<u64>,
    aborted: bool,
}

type Observations = Arc<Mutex<Vec<Observation>>>;

/// Record the request actually received by the provider, then the provider's
/// completion counters. Never print hashes, addresses or ticket contents.
async fn observe_requests(
    mut events: mpsc::Receiver<ProviderMessage>,
    observations: Observations,
    slow: Arc<AtomicBool>,
) {
    let mut updates = JoinSet::new();
    while let Some(message) = events.recv().await {
        while let Some(result) = updates.try_join_next() {
            result.expect("provider observation task");
        }
        match message {
            ProviderMessage::GetRequestReceivedNotify(message) => {
                let index = {
                    let mut records = observations.lock().unwrap();
                    let index = records.len();
                    records.push(Observation {
                        request: message.request.clone(),
                        payload_sent: None,
                        overhead_sent: None,
                        aborted: false,
                    });
                    index
                };
                let records = observations.clone();
                let mut stream = message.rx;
                updates.spawn(async move {
                    while let Ok(Some(update)) = stream.recv().await {
                        match update {
                            RequestUpdate::Completed(done) => {
                                let mut records = records.lock().unwrap();
                                records[index].payload_sent = Some(done.stats.payload_bytes_sent);
                                records[index].overhead_sent = Some(done.stats.other_bytes_sent);
                                break;
                            }
                            RequestUpdate::Aborted(_) => {
                                records.lock().unwrap()[index].aborted = true;
                                break;
                            }
                            _ => {}
                        }
                    }
                });
            }
            ProviderMessage::Throttle(message) => {
                // Only the initial process is paced, leaving a deterministic
                // opportunity to kill it after a durable partial checkpoint.
                if slow.load(Ordering::Relaxed) {
                    sleep(Duration::from_secs_f64(
                        message.size as f64 / INITIAL_RATE as f64,
                    ))
                    .await;
                }
                let _ = message.tx.send(Ok(())).await;
            }
            _ => {}
        }
    }
    updates.abort_all();
    while updates.join_next().await.is_some() {}
}

fn receiver(ticket: &BlobTicket, cache: &Path, output: &Path) -> Command {
    let mut cmd = Command::new(sendmer_bin());
    cmd.args([
        "receive",
        "--relay",
        "disabled",
        "--magic-ipv4-addr",
        "127.0.0.1:0",
        "--no-progress",
        "--cache-dir",
    ])
    .arg(cache)
    .arg("--output-dir")
    .arg(output)
    .arg(ticket.to_string())
    .env_remove("RUST_LOG")
    .env_remove("IROH_SECRET")
    .env_remove("SENDMER_DISABLE_RECOVERY_SNAPSHOT")
    .kill_on_drop(true);
    cmd
}

fn checkpoint_ready(entry: &Path) -> bool {
    let Ok(bytes) = std::fs::read(entry.join("recovery.json")) else {
        return false;
    };
    let Ok(record) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    let Ok(snapshot) = serde_json::from_value::<RecoverySnapshot>(record["snapshot"].clone())
    else {
        return false;
    };
    snapshot.can_resume()
        && snapshot.last_terminal_state.is_none()
        && snapshot.verified_bytes() >= MINIMUM_CHECKPOINT
}

async fn interrupt_after_checkpoint(child: &mut Child, entry: &Path) {
    timeout(Duration::from_secs(20), async {
        loop {
            assert!(
                child
                    .try_wait()
                    .expect("inspect initial receiver")
                    .is_none(),
                "initial receiver exited before committing a partial checkpoint"
            );
            if checkpoint_ready(entry) {
                break;
            }
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("wait for committed partial checkpoint");
    child.kill().await.expect("kill initial receiver");
    child.wait().await.expect("reap initial receiver");
}

/// Count logical bytes represented by a BAO range set, clipping the final
/// chunk to the known blob size rather than assuming a full 1 KiB tail.
fn requested_bytes(ranges: &ChunkRanges, size: u64) -> u64 {
    ranges
        .boundaries()
        .chunks(2)
        .map(|pair| {
            let offset = |chunk: u64| chunk.saturating_mul(1024).min(size);
            let start = offset(pair[0].0);
            let end = pair.get(1).map_or(size, |chunk| offset(chunk.0));
            end - start
        })
        .sum()
}

async fn inspect_reopened_cache(entry: &Path, ticket: &BlobTicket) -> (u64, GetRequest) {
    let store = FsStore::load(entry).await.expect("reopen persisted cache");
    let local = store
        .remote()
        .local(ticket.hash_and_format())
        .await
        .expect("observe actual verified store ranges");
    let verified = local.local_bytes();
    let missing = local.missing();
    assert!(!local.is_complete(), "fixture must be genuinely partial");
    assert!(verified >= MINIMUM_CHECKPOINT);
    store.shutdown().await.expect("release inspected cache");
    (verified, missing)
}

/// Classify unexpected requests without logging raw hashes, addresses or
/// tickets. Preserve the exact request-count and missing-range assertions.
fn report_requests(records: &[Observation], root: iroh_blobs::Hash, sizes: &[u64], phase: &str) {
    let metadata = GetRequest::new(root, ChunkRangesSeq::verified_child_sizes());
    eprintln!(
        "recovery_range_diagnostic phase={phase} observed={}",
        records.len()
    );
    for (index, record) in records.iter().take(12).enumerate() {
        let same_root = record.request.hash == root;
        let kind = if record.request == metadata {
            "metadata"
        } else if same_root {
            "data_or_other"
        } else {
            "different_root"
        };
        let bytes: Vec<_> = if same_root {
            sizes
                .iter()
                .enumerate()
                .map(|(i, size)| requested_bytes(&record.request.ranges[i as u64], *size))
                .collect()
        } else {
            Vec::new()
        };
        eprintln!(
            "recovery_range_diagnostic request={index} kind={kind} requested_by_blob={bytes:?} completed_payload={:?} completed_overhead={:?} aborted={}",
            record.payload_sent, record.overhead_sent, record.aborted,
        );
    }
}

fn report_receiver_retries(log: &mut std::fs::File) {
    let mut bytes = Vec::new();
    if log.seek(SeekFrom::Start(0)).is_ok() && log.take(256 * 1024).read_to_end(&mut bytes).is_ok()
    {
        let text = String::from_utf8_lossy(&bytes);
        eprintln!(
            "recovery_range_diagnostic metadata_connect_failures={} metadata_failures={} download_attempt_failures={}",
            text.matches("collection metadata connection attempt failed")
                .count(),
            text.matches("collection metadata attempt failed").count(),
            text.matches("blob download attempt failed").count(),
        );
    }
}

async fn wait_for_resumed_observations(
    records: &Observations,
    root: iroh_blobs::Hash,
    sizes: &[u64],
    initial_count: usize,
) -> Vec<Observation> {
    timeout(Duration::from_secs(5), async {
        loop {
            {
                let records = records.lock().unwrap();
                if records.len() > initial_count + 3 {
                    report_requests(&records, root, sizes, "resumed");
                }
                let resumed = records.get(initial_count..).unwrap_or_default();
                let metadata = GetRequest::new(root, ChunkRangesSeq::verified_child_sizes());
                let has_metadata = resumed
                    .iter()
                    .any(|record| record.request == metadata && record.payload_sent.is_some());
                let has_data = resumed.iter().any(|record| {
                    record.request.hash == root
                        && record.request != metadata
                        && record.payload_sent.is_some()
                });
                if has_metadata && has_data {
                    return records.clone();
                }
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("provider must report completed metadata and data requests")
}

fn verify_observations(
    records: &[Observation],
    expected: &GetRequest,
    sizes: &[u64],
    verified: u64,
    initial_count: usize,
) {
    let metadata = GetRequest::new(expected.hash, ChunkRangesSeq::verified_child_sizes());
    assert!(initial_count >= 2);
    assert_eq!(records[0].request, metadata);
    assert!(
        records[..initial_count]
            .iter()
            .skip(1)
            .all(|record| record.request.hash == expected.hash)
    );
    let resumed = &records[initial_count..];
    let resumed_metadata = resumed
        .iter()
        .find(|record| record.request == metadata)
        .expect("resumed metadata request");
    let resumed_data = resumed
        .iter()
        .find(|record| record.request.hash == expected.hash && record.request != metadata)
        .expect("resumed data request");
    // The actual deserialized request at the provider must equal the request
    // independently obtained from the reopened store before the new process.
    assert!(
        resumed_data.request == *expected,
        "resumed wire ranges differ from reopened store"
    );
    assert!(!records[0].aborted && !resumed_metadata.aborted && !resumed_data.aborted);
    let requested: u64 = sizes
        .iter()
        .enumerate()
        .map(|(index, size)| requested_bytes(&resumed_data.request.ranges[index as u64], *size))
        .sum();
    let total: u64 = sizes.iter().sum();
    assert_eq!(requested, total - verified);
    assert_eq!(resumed_data.payload_sent, Some(requested));
    assert!(requested > 0 && requested < SECOND_BYTES as u64);
    let metadata_bytes = resumed_metadata.payload_sent.unwrap();
    assert!(metadata_bytes > 0);
    eprintln!(
        "recovery_range_evidence schema=1 logical_total_bytes={total} durable_verified_bytes={verified} requested_missing_bytes={requested} provider_data_payload_bytes={} provider_data_overhead_bytes={} provider_metadata_payload_bytes={metadata_bytes} provider_metadata_overhead_bytes={} fully_cached_blobs=3 observed_get_requests={} exact_request_match=true",
        resumed_data.payload_sent.unwrap(),
        resumed_data.overhead_sent.unwrap(),
        resumed_metadata.overhead_sent.unwrap(),
        records.len(),
    );
}

async fn cross_process_range_evidence() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let output = tempfile::tempdir().unwrap();
    let store = FsStore::load(source.path()).await.unwrap();
    let first = vec![0x31_u8; FIRST_BYTES];
    let second = vec![0x72_u8; SECOND_BYTES];
    let first_tag = store.add_bytes(first.clone()).temp_tag().await.unwrap();
    let second_tag = store.add_bytes(second.clone()).temp_tag().await.unwrap();
    let mut collection = Collection::default();
    collection.push("range-proof/first.bin".into(), first_tag.hash());
    collection.push("range-proof/second.bin".into(), second_tag.hash());
    let root = collection.store(&store).await.unwrap();
    let root_bytes = store.get_bytes(root.hash()).await.unwrap();
    let links = HashSeq::new(root_bytes.clone()).unwrap();
    assert_eq!(links.len(), 3);
    let metadata = store.get_bytes(links.get(0).unwrap()).await.unwrap();
    let sizes = [
        root_bytes.len() as u64,
        metadata.len() as u64,
        FIRST_BYTES as u64,
        SECOND_BYTES as u64,
    ];
    let records = Observations::default();
    let slow = Arc::new(AtomicBool::new(true));
    let (events, rx) = EventSender::channel(
        32,
        EventMask {
            get: RequestMode::NotifyLog,
            throttle: ThrottleMode::Intercept,
            ..EventMask::DEFAULT
        },
    );
    let observer = tokio::spawn(observe_requests(rx, records.clone(), slow.clone()));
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
        .find(|addr| addr.is_ipv4() && addr.ip().is_loopback())
        .expect("provider loopback socket");
    let ticket = BlobTicket::new(
        EndpointAddr::new(endpoint.id()).with_ip_addr(address),
        root.hash(),
        BlobFormat::HashSeq,
    );
    let router = Router::builder(endpoint)
        .accept(ALPN, BlobsProtocol::new(&store, Some(events)))
        .spawn();
    let entry = cache
        .path()
        .join("v1")
        .join(format!("1-{}", ticket.hash().to_hex()));
    // Retain local synthetic process logs only for safe retry counters when
    // the strict initial count fails. Never print the raw diagnostic chain.
    let mut initial_log = tempfile::tempfile().unwrap();
    let mut initial = receiver(&ticket, cache.path(), output.path())
        .stdout(Stdio::null())
        .stderr(Stdio::from(initial_log.try_clone().unwrap()))
        .spawn()
        .unwrap();
    interrupt_after_checkpoint(&mut initial, &entry).await;
    assert!(!output.path().join("range-proof").exists());
    let initial_count = {
        let records = records.lock().unwrap();
        if records.len() < 2 {
            report_requests(&records, ticket.hash(), &sizes, "initial");
            report_receiver_retries(&mut initial_log);
        }
        assert!(records.len() >= 2, "initial metadata and data requests");
        records.len()
    };
    let (verified, missing) = inspect_reopened_cache(&entry, &ticket).await;
    // Root, Collection metadata, and first file are already fully verified.
    // The second file is genuinely partial; its non-aligned tail is included.
    for index in 0..3 {
        assert!(
            missing.ranges[index].is_empty(),
            "complete child was requested"
        );
    }
    assert!(!missing.ranges[3].is_empty());
    let second_missing = requested_bytes(&missing.ranges[3], SECOND_BYTES as u64);
    assert!(second_missing > 0 && second_missing < SECOND_BYTES as u64);
    slow.store(false, Ordering::Relaxed);

    let resumed = timeout(
        Duration::from_secs(30),
        receiver(&ticket, cache.path(), output.path()).output(),
    )
    .await
    .expect("resumed receiver deadline")
    .expect("run resumed receiver");
    assert!(resumed.status.success(), "resumed receiver failed");
    let observed =
        wait_for_resumed_observations(&records, ticket.hash(), &sizes, initial_count).await;
    verify_observations(&observed, &missing, &sizes, verified, initial_count);
    assert_eq!(
        std::fs::read(output.path().join("range-proof/first.bin")).unwrap(),
        first
    );
    assert_eq!(
        std::fs::read(output.path().join("range-proof/second.bin")).unwrap(),
        second
    );
    assert!(!entry.exists(), "completed recovery must remove its cache");
    timeout(Duration::from_secs(10), router.shutdown())
        .await
        .expect("provider shutdown deadline")
        .expect("provider shutdown");
    observer.abort();
    let _ = observer.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn persistent_receive_cache_proves_actual_missing_range_request() {
    timeout(Duration::from_secs(75), cross_process_range_evidence())
        .await
        .expect("cross-process missing range evidence deadline");
}
