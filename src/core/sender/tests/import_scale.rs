//! P13.1 actual filesystem import; not a synthetic Store::add_bytes benchmark.

mod payload;

use super::super::lifecycle::send;
use crate::core::options::{RelayModeOption, SendOptions};
use crate::core::test_resources::{directory_bytes, process_cpu_micros, process_peak_rss_bytes};
use iroh_blobs::{Hash, api::Store, format::collection::Collection};
use payload::Pattern;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;
use std::time::Instant;

const MAX_FILES: usize = 100_000;
const MAX_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Copy)]
struct Workload {
    files: usize,
    file_bytes: usize,
    pattern: Pattern,
    import_budget: Option<NonZeroU64>,
}

impl Workload {
    fn total(self) -> anyhow::Result<u64> {
        anyhow::ensure!((1..=MAX_FILES).contains(&self.files), "invalid file count");
        anyhow::ensure!(
            self.file_bytes >= 8,
            "file size must be at least eight bytes"
        );
        let total = (self.files as u64)
            .checked_mul(self.file_bytes as u64)
            .ok_or_else(|| anyhow::anyhow!("payload size overflow"))?;
        anyhow::ensure!(total <= MAX_BYTES, "payload exceeds fixture budget");
        Ok(total)
    }
}

fn env_value(name: &str, default: &str) -> anyhow::Result<String> {
    match std::env::var(name) {
        Ok(value) => Ok(value),
        Err(std::env::VarError::NotPresent) => Ok(default.to_owned()),
        Err(error) => Err(error.into()),
    }
}

fn benchmark_workload() -> anyhow::Result<Workload> {
    let pattern = env_value("SENDMER_BENCH_IMPORT_PATTERN", "unique-v1")?;
    let budget = env_value("SENDMER_BENCH_IMPORT_MEMORY_BYTES", "")?;
    let workload = Workload {
        files: env_value("SENDMER_BENCH_IMPORT_FILES", "1000")?.parse()?,
        file_bytes: env_value("SENDMER_BENCH_IMPORT_FILE_BYTES", "64")?.parse()?,
        pattern: Pattern::parse(&pattern)
            .ok_or_else(|| anyhow::anyhow!("invalid content pattern"))?,
        import_budget: if budget.is_empty() {
            None
        } else {
            Some(budget.parse::<NonZeroU64>()?)
        },
    };
    workload.total()?;
    Ok(workload)
}

fn create_files(
    root: &std::path::Path,
    workload: Workload,
) -> anyhow::Result<BTreeMap<String, Hash>> {
    std::fs::create_dir(root)?;
    let mut expected = BTreeMap::new();
    for index in 0..workload.files {
        let name = format!("file-{index:08}.bin");
        let bytes = workload.pattern.fill(index as u64, workload.file_bytes);
        std::fs::write(root.join(&name), &bytes)?;
        expected.insert(format!("share/{name}"), Hash::new(&bytes));
    }
    Ok(expected)
}

async fn measure(workload: Workload) -> anyhow::Result<()> {
    let bytes = workload.total()?;
    let source = tempfile::tempdir()?;
    let root = source.path().join("share");
    let expected = create_files(&root, workload)?;
    let expected_distinct = match workload.pattern {
        Pattern::Repeated => 1,
        Pattern::Unique => workload.files,
    };
    anyhow::ensure!(
        expected.values().collect::<BTreeSet<_>>().len() == expected_distinct,
        "source hash distinctness mismatch"
    );

    let started = Instant::now();
    let cpu_before = process_cpu_micros();
    let result = send(
        root,
        SendOptions {
            relay_mode: RelayModeOption::Disabled,
            max_import_memory_bytes: workload.import_budget,
            ..SendOptions::default()
        },
        None,
    )
    .await?;
    let setup = started.elapsed();
    let setup_cpu = process_cpu_micros().saturating_sub(cpu_before);
    let setup_peak_rss = process_peak_rss_bytes();
    let store_path = result.blobs_data_dir.clone();
    let verify_started = Instant::now();
    let verify = async {
        anyhow::ensure!(
            result.file_count == workload.files as u64,
            "imported file count mismatch"
        );
        anyhow::ensure!(result.size == bytes, "imported byte count mismatch");
        let db: Store = result._store.clone().into();
        db.sync_db().await?;
        let collection = Collection::load(result.hash, &db).await?;
        let actual = collection
            .iter()
            .map(|(name, hash)| (name.to_owned(), *hash))
            .collect::<BTreeMap<_, _>>();
        anyhow::ensure!(
            collection.len() == expected.len(),
            "collection entry count mismatch"
        );
        anyhow::ensure!(
            actual == expected,
            "imported collection differs from source hashes"
        );
        let distinct = actual.values().copied().collect::<BTreeSet<_>>();
        anyhow::ensure!(
            distinct.len() == expected_distinct,
            "imported hash distinctness mismatch"
        );
        for hash in distinct {
            let payload = db.get_bytes(hash).await?;
            anyhow::ensure!(
                payload.len() == workload.file_bytes && Hash::new(&payload) == hash,
                "stored payload verification failed"
            );
        }
        let local = db.remote().local(result.ticket.hash_and_format()).await?;
        anyhow::ensure!(local.is_complete(), "imported store is incomplete");
        let stored_bytes = directory_bytes(&store_path)?;
        anyhow::ensure!(stored_bytes > 0, "empty store measurement");
        Ok::<u64, anyhow::Error>(stored_bytes)
    }
    .await;
    let verify_time = verify_started.elapsed();
    let close_started = Instant::now();
    // Always attempt checked cleanup, including on verification failure.
    let cleanup = result.into_handle().close_checked().await;
    let close_time = close_started.elapsed();
    cleanup?;
    anyhow::ensure!(!store_path.exists(), "sender store was not removed");
    let store_bytes = verify?;
    println!(
        "sender_import pattern={} files={} file_bytes={} distinct_payloads={} logical_payload_bytes={} import_budget_bytes={:?} setup_ms={:.3} setup_cpu_ms={:.3} setup_peak_rss_bytes={} verified_store_bytes={} verify_ms={:.3} close_ms={:.3}",
        workload.pattern.name(),
        workload.files,
        workload.file_bytes,
        expected_distinct,
        bytes,
        workload.import_budget.map(NonZeroU64::get),
        setup.as_secs_f64() * 1000.0,
        setup_cpu as f64 / 1000.0,
        setup_peak_rss,
        store_bytes,
        verify_time.as_secs_f64() * 1000.0,
        close_time.as_secs_f64() * 1000.0,
    );
    Ok(())
}

#[tokio::test]
async fn actual_import_distinguishes_repeated_and_independent_content() -> anyhow::Result<()> {
    for pattern in [Pattern::Repeated, Pattern::Unique] {
        measure(Workload {
            files: 4,
            file_bytes: 4096,
            pattern,
            import_budget: NonZeroU64::new(4096),
        })
        .await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "explicit P13.1 independent filesystem import benchmark; run one workload per process"]
async fn sender_import_resource_baseline() -> anyhow::Result<()> {
    measure(benchmark_workload()?).await
}

#[test]
fn import_workload_rejects_out_of_budget_values() {
    let workload = Workload {
        files: MAX_FILES,
        file_bytes: 8,
        pattern: Pattern::Unique,
        import_budget: None,
    };
    assert_eq!(workload.total().unwrap(), 800_000);
    assert!(
        Workload {
            files: MAX_FILES + 1,
            ..workload
        }
        .total()
        .is_err()
    );
    assert!(
        Workload {
            file_bytes: 7,
            ..workload
        }
        .total()
        .is_err()
    );
    assert!(
        Workload {
            file_bytes: 1024 * 1024,
            ..workload
        }
        .total()
        .is_err()
    );
}
