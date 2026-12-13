use super::import::ImportedCollection;
use crate::core::manifest::{MAX_MANIFEST_ENTRIES, MAX_MANIFEST_PATH_DEPTH};
use crate::core::options::{AddrInfoOptions, SendOptions};
use crate::core::storage::unique_temp_dir;
use crate::core::transport::base_endpoint_builder;
use anyhow::Context;
use iroh::Endpoint;
use iroh::address_lookup::PkarrPublisher;
use std::collections::{BTreeSet, HashSet};
use std::future::Future;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;
use tracing::warn;
use walkdir::WalkDir;

/// 只检查一次 Ctrl+C future，避免准备步骤在取消后继续打开资源。
pub(super) async fn ctrl_c_requested<F>(signal: Pin<&mut F>) -> bool
where
    F: Future<Output = std::io::Result<()>> + ?Sized,
{
    tokio::select! {
        biased;
        _ = signal => true,
        _ = tokio::task::yield_now() => false,
    }
}

/// Prepare endpoint with the given options
pub(super) async fn prepare_endpoint(options: &SendOptions) -> anyhow::Result<Endpoint> {
    let mut builder = base_endpoint_builder(options, vec![iroh_blobs::protocol::ALPN.to_vec()])?;

    if options.ticket_type == AddrInfoOptions::Id {
        builder = builder.address_lookup(PkarrPublisher::n0_dns());
    }

    builder.bind().await.map_err(Into::into)
}

/// Prepare temporary directory for blob storage
pub(super) fn prepare_temp_directory() -> anyhow::Result<PathBuf> {
    unique_temp_dir(".sendmer-send-")
}

/// Validate the path to be shared
pub(super) fn validate_share_path(
    path: &Path,
    allow_empty_directories: bool,
) -> anyhow::Result<()> {
    let canonical_cwd = std::env::current_dir()?.canonicalize()?;
    let source_metadata = std::fs::symlink_metadata(path).with_context(|| {
        format!(
            "share path {} does not exist or cannot be accessed",
            path.display()
        )
    })?;
    anyhow::ensure!(
        !source_metadata.file_type().is_symlink(),
        "cannot share symbolic link {}; symbolic links are not supported",
        path.display()
    );
    let canonical_path = path.canonicalize().with_context(|| {
        format!(
            "share path {} does not exist or cannot be accessed",
            path.display()
        )
    })?;

    if canonical_path == canonical_cwd {
        anyhow::bail!("can not share from the current directory");
    }

    anyhow::ensure!(
        canonical_path.is_file() || canonical_path.is_dir(),
        "share path {} is not a file or directory",
        path.display()
    );

    if canonical_path.is_dir() && !allow_empty_directories {
        validate_share_directory_contents(&canonical_path)?;
    }

    Ok(())
}

/// Reject source entries that the current file-only collection format cannot preserve.
///
/// Each directory must contain a regular file somewhere below it. This prevents an
/// empty directory or a symbolic link from being silently omitted during import.
fn validate_share_directory_contents(root: &Path) -> anyhow::Result<()> {
    let mut directories = BTreeSet::new();
    let mut directories_with_files = HashSet::new();

    for entry in WalkDir::new(root) {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type().is_dir() {
            directories.insert(path.to_path_buf());
            continue;
        }
        if entry.file_type().is_file() {
            for ancestor in path.ancestors().skip(1) {
                if !ancestor.starts_with(root) {
                    break;
                }
                directories_with_files.insert(ancestor.to_path_buf());
            }
            continue;
        }
        if entry.file_type().is_symlink() {
            anyhow::bail!(
                "cannot share symbolic link {}; symbolic links are not supported",
                path.display()
            );
        }
        anyhow::bail!("cannot share unsupported source entry {}", path.display());
    }

    if let Some(empty_directory) = directories
        .iter()
        .find(|directory| !directories_with_files.contains(*directory))
    {
        anyhow::bail!(
            "cannot share empty directory {}; empty directories are not supported",
            empty_directory.display()
        );
    }

    Ok(())
}

/// Enforce TM1 structure and configured share-size limits before endpoint or temp-store setup.
pub(super) fn validate_share_limits(path: &Path, options: &SendOptions) -> anyhow::Result<()> {
    if !options.manifest_mode
        && options.max_files.is_none()
        && options.max_total_size_bytes.is_none()
    {
        return Ok(());
    }

    let mut file_count = 0_u64;
    let mut total_size_bytes = 0_u64;
    let walk = WalkDir::new(path).follow_root_links(!options.manifest_mode);
    for (index, entry) in walk.into_iter().enumerate() {
        let entry = entry?;
        if options.manifest_mode {
            validate_tm1_walk_entry(index, entry.depth())?;
            validate_tm1_source_type(entry.path(), entry.file_type())?;
        }
        if !entry.file_type().is_file() {
            continue;
        }

        if let Some(max_files) = options.max_files {
            file_count = file_count.saturating_add(1);
            if file_count > max_files.get() {
                anyhow::bail!(
                    "share contains more than {} files; --max-files is {}",
                    max_files,
                    max_files
                );
            }
        }

        if let Some(max_total_size_bytes) = options.max_total_size_bytes {
            let file_size = entry.metadata()?.len();
            total_size_bytes = total_size_bytes
                .checked_add(file_size)
                .ok_or_else(|| anyhow::anyhow!("share total size exceeds u64 range"))?;
            if total_size_bytes > max_total_size_bytes.get() {
                anyhow::bail!(
                    "share contains more than {} bytes; --max-total-size is {}",
                    max_total_size_bytes,
                    max_total_size_bytes
                );
            }
        }
    }

    Ok(())
}

/// TM1 permits only actual directories and regular files, without following links.
pub(super) fn validate_tm1_source_type(
    path: &Path,
    file_type: std::fs::FileType,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        !file_type.is_symlink(),
        "cannot share symbolic link {}; symbolic links are not supported",
        path.display()
    );
    anyhow::ensure!(
        file_type.is_file() || file_type.is_dir(),
        "cannot share unsupported source entry {}",
        path.display()
    );
    Ok(())
}

/// A directory root is separate from its entries and occupies the first path component.
pub(super) fn validate_tm1_walk_entry(index: usize, depth: usize) -> anyhow::Result<()> {
    anyhow::ensure!(
        index <= MAX_MANIFEST_ENTRIES,
        "share exceeds the TM1 limit of {MAX_MANIFEST_ENTRIES} entries"
    );
    anyhow::ensure!(
        depth < MAX_MANIFEST_PATH_DEPTH,
        "share exceeds the TM1 path depth limit of {MAX_MANIFEST_PATH_DEPTH} components"
    );
    Ok(())
}

/// Recheck limits against the bytes and files that the blob store actually imported.
///
/// The first metadata scan happens before storage setup. A source file can change between
/// that scan and import, so the imported blob totals are the final limit decision.
pub(super) fn validate_imported_share_limits(
    imported: &ImportedCollection,
    max_files: Option<NonZeroU64>,
    max_total_size_bytes: Option<NonZeroU64>,
) -> anyhow::Result<()> {
    validate_imported_share_totals(
        imported.file_count,
        imported.size,
        max_files,
        max_total_size_bytes,
    )
}

pub(super) fn validate_imported_share_totals(
    file_count: u64,
    total_size_bytes: u64,
    max_files: Option<NonZeroU64>,
    max_total_size_bytes: Option<NonZeroU64>,
) -> anyhow::Result<()> {
    if let Some(max_files) = max_files {
        anyhow::ensure!(
            file_count <= max_files.get(),
            "imported share contains more than {} files; --max-files is {}",
            max_files,
            max_files
        );
    }
    if let Some(max_total_size_bytes) = max_total_size_bytes {
        anyhow::ensure!(
            total_size_bytes <= max_total_size_bytes.get(),
            "imported share contains more than {} bytes; --max-total-size is {}",
            max_total_size_bytes,
            max_total_size_bytes
        );
    }
    Ok(())
}

pub(super) async fn wait_until_endpoint_is_online(
    endpoint: &iroh::Endpoint,
    wait_for_online: bool,
) -> anyhow::Result<()> {
    if wait_for_online {
        match tokio::time::timeout(ENDPOINT_ONLINE_WAIT_TIMEOUT, endpoint.online()).await {
            Ok(()) => {}
            Err(_error) => {
                warn!(
                    timeout_secs = ENDPOINT_ONLINE_WAIT_TIMEOUT.as_secs(),
                    "endpoint online probe timed out; continuing with available addresses"
                );
            }
        }
    }
    Ok(())
}

pub(super) fn detect_entry_type(path: &Path) -> crate::core::types::EntryType {
    if path.is_file() {
        crate::core::types::EntryType::File
    } else {
        crate::core::types::EntryType::Directory
    }
}

const ENDPOINT_ONLINE_WAIT_TIMEOUT: Duration = Duration::from_secs(10);
