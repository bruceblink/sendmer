use pakery_core::crypto::Hash;
use pakery_crypto::Sha256Hash;
use sendmer::{
    EntryType, SendHandle,
    manifest::{ManifestEntryKind, TransferManifest},
};

pub const BYTES: usize = 99;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DirectorySummary {
    pub entry_count: u64,
    pub file_count: u64,
    pub total_size_bytes: u64,
    pub manifest_bytes: u64,
    pub manifest_digest: [u8; 32],
    pub payload_root_digest: [u8; 32],
}

impl DirectorySummary {
    /// 从 Core 句柄读取真实 TM1 导入结果，禁止适配器重新扫描目录。
    pub fn from_handle(handle: &SendHandle) -> anyhow::Result<Self> {
        let prepared = handle
            .manifest_summary()
            .ok_or_else(|| anyhow::anyhow!("directory summary requires a TM1 manifest"))?;
        anyhow::ensure!(prepared.root_kind == EntryType::Directory);
        Ok(Self {
            entry_count: prepared.entry_count,
            file_count: prepared.file_count,
            total_size_bytes: prepared.total_size_bytes,
            manifest_bytes: prepared.manifest_bytes,
            manifest_digest: prepared.manifest_digest,
            payload_root_digest: *handle.hash().as_bytes(),
        })
    }

    pub fn from_manifest(
        manifest: &TransferManifest,
        payload_root_digest: [u8; 32],
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(manifest.root.kind == ManifestEntryKind::Directory);
        let bytes = manifest.to_json_bytes()?;
        let file_count = manifest
            .entries
            .iter()
            .filter(|entry| entry.kind == ManifestEntryKind::File)
            .count() as u64;
        Ok(Self {
            entry_count: manifest.entries.len() as u64,
            file_count,
            total_size_bytes: manifest
                .entries
                .iter()
                .filter_map(|entry| entry.payload.as_ref())
                .try_fold(0_u64, |total, payload| {
                    total
                        .checked_add(payload.size)
                        .ok_or_else(|| anyhow::anyhow!("directory payload size overflow"))
                })?,
            manifest_bytes: bytes.len() as u64,
            manifest_digest: Sha256Hash::digest(&bytes).try_into().expect("SHA-256 size"),
            payload_root_digest,
        })
    }

    pub fn encode(self) -> [u8; BYTES] {
        let mut output = [0_u8; BYTES];
        output[..3].copy_from_slice(&[1, 1, 2]);
        for (index, value) in [
            self.entry_count,
            self.file_count,
            self.total_size_bytes,
            self.manifest_bytes,
        ]
        .into_iter()
        .enumerate()
        {
            let start = 3 + index * 8;
            output[start..start + 8].copy_from_slice(&value.to_be_bytes());
        }
        output[35..67].copy_from_slice(&self.manifest_digest);
        output[67..].copy_from_slice(&self.payload_root_digest);
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sendmer::manifest::{ManifestPath, ManifestRoot, PathEncoding};

    #[test]
    fn empty_directory_summary_is_fixed_and_binds_payload_root() {
        let manifest = TransferManifest {
            schema_version: 1,
            root: ManifestRoot {
                kind: ManifestEntryKind::Directory,
                path: ManifestPath {
                    encoding: PathEncoding::Utf8,
                    components: vec!["share".into()],
                },
            },
            entries: vec![],
        };
        let summary = DirectorySummary::from_manifest(&manifest, [7; 32]).unwrap();
        assert_eq!(summary.entry_count, 0);
        assert_eq!(summary.file_count, 0);
        assert_eq!(summary.total_size_bytes, 0);
        assert_eq!(summary.payload_root_digest, [7; 32]);
        assert_eq!(summary.encode().len(), BYTES);
    }

    /// 验证摘要字段来自真实 TM1 导入句柄，而不是再次扫描目录。
    #[tokio::test]
    async fn summary_reads_actual_tm1_import() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("directory");
        std::fs::create_dir(&source).unwrap();
        std::fs::write(source.join("one.bin"), b"one").unwrap();
        std::fs::write(source.join("two.bin"), b"two").unwrap();
        let handle = sendmer::send_handle(
            source,
            sendmer::SendOptions {
                relay_mode: sendmer::RelayModeOption::Disabled,
                manifest_mode: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();

        let summary = DirectorySummary::from_handle(&handle).unwrap();
        assert_eq!(summary.entry_count, 2);
        assert_eq!(summary.file_count, 2);
        assert_eq!(summary.total_size_bytes, 6);
        assert!(summary.manifest_bytes > 0);
        assert_ne!(summary.manifest_digest, [0; 32]);
        assert_eq!(summary.payload_root_digest, *handle.hash().as_bytes());
        handle.cancel().await.unwrap();
    }
}
