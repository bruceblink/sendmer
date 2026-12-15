//! Root-only real iroh provider. First data GET stalls; subsequent GETs
//! are recorded exactly. Admission uses the actual connection IDs.
use super::*;
use iroh::{Endpoint, EndpointAddr, RelayMode, endpoint::presets, protocol::Router};
use iroh_blobs::{
    BlobFormat, BlobsProtocol, Hash,
    format::collection::Collection,
    hashseq::HashSeq,
    protocol::{ALPN, ChunkRangesSeq, GetRequest},
    provider::events::{
        AbortReason, ConnectMode, EventMask, EventSender, ProviderMessage, RequestMode,
        ThrottleMode,
    },
    store::{fs::FsStore, mem::MemStore},
    ticket::BlobTicket,
};
use sendmer::manifest::{
    MANIFEST_COLLECTION_NAME, ManifestEntry, ManifestEntryKind, ManifestPath, ManifestPayload,
    ManifestRoot, TransferManifest,
};
use sha2::{Digest, Sha256};

#[derive(Default)]
struct Observed {
    active: Option<u64>,
    requests: Vec<GetRequest>,
    had_connection: bool,
    resumed_data_connection: Option<u64>,
}

async fn observe(
    mut rx: tokio::sync::mpsc::Receiver<ProviderMessage>,
    state: Arc<Mutex<Observed>>,
    root: PathBuf,
) {
    let mut first = None;
    let mut bytes = 0_u64;
    let mut stalled = false;
    let pause_resume = Mode::from_root(&root) == Mode::RevokeDuringRecovery;
    let mut resume = None;
    let mut resume_bytes = 0_u64;
    let mut resume_stalled = false;
    while let Some(message) = rx.recv().await {
        match message {
            ProviderMessage::ClientConnected(message) => {
                let result = {
                    let mut state = state.lock().unwrap();
                    if state.active.is_none() {
                        state.active = Some(message.connection_id);
                        state.had_connection = true;
                        drop(state);
                        Ok(())
                    } else {
                        drop(state);
                        Err(AbortReason::RateLimited)
                    }
                };
                let _ = message.tx.send(result).await;
            }
            ProviderMessage::ConnectionClosed(message) => {
                let mut state = state.lock().unwrap();
                if state.active == Some(message.connection_id) {
                    state.active = None;
                }
            }
            ProviderMessage::GetRequestReceived(message) => {
                {
                    let mut state = state.lock().unwrap();
                    state.requests.push(message.request.clone());
                    if state.requests.len() == 4 {
                        first = Some((message.connection_id, message.request_id));
                    } else if pause_resume && state.requests.len() == 8 {
                        resume = Some((message.connection_id, message.request_id));
                        state.resumed_data_connection = Some(message.connection_id);
                    }
                }
                let _ = message.tx.send(Ok(())).await;
            }
            ProviderMessage::Throttle(message) => {
                if !stalled && first == Some((message.connection_id, message.request_id)) {
                    if bytes >= 1024 * 1024 {
                        stalled = true;
                        let _ = tokio::time::timeout(Duration::from_secs(8), async {
                            while !root.join("first-settled").exists() {
                                tokio::time::sleep(Duration::from_millis(10)).await;
                            }
                        })
                        .await;
                    } else {
                        bytes = bytes.saturating_add(message.size);
                    }
                } else if !resume_stalled
                    && resume == Some((message.connection_id, message.request_id))
                {
                    if resume_bytes >= 1024 * 1024 {
                        // Hold the actual second data request incomplete. Do not
                        // release it merely because a control marker was written.
                        resume_stalled = true;
                        mark(&root, "resume-provider-stalled");
                        let _ = tokio::time::timeout(Duration::from_secs(12), async {
                            while !root.join("second-settled").exists() {
                                tokio::time::sleep(Duration::from_millis(10)).await;
                            }
                        })
                        .await;
                    } else {
                        let before = resume_bytes / (128 * 1024);
                        resume_bytes = resume_bytes.saturating_add(message.size);
                        let crossed = (resume_bytes / (128 * 1024)).saturating_sub(before);
                        // Core progress events are throttled to 200 ms. Pace
                        // only this test's actual second data GET, not metadata.
                        if crossed != 0 {
                            tokio::time::sleep(Duration::from_millis(100 * crossed.min(8))).await;
                        }
                    }
                }
                let _ = message.tx.send(Ok(())).await;
            }
            _ => {}
        }
    }
}

fn manifest() -> TransferManifest {
    let file = |id: &str, path: &str, size: u64| ManifestEntry {
        id: id.into(),
        kind: ManifestEntryKind::File,
        path: ManifestPath::from_path(Path::new(path), true).unwrap(),
        payload: Some(ManifestPayload {
            collection_name: format!(".sendmer/entry/{id}"),
            size,
        }),
        metadata: Default::default(),
    };
    let manifest = TransferManifest {
        schema_version: 1,
        root: ManifestRoot {
            kind: ManifestEntryKind::Directory,
            path: ManifestPath::from_path(Path::new("directory"), true).unwrap(),
        },
        entries: vec![
            file("00000000", "directory/first.bin", 3),
            ManifestEntry {
                id: "00000001".into(),
                kind: ManifestEntryKind::Directory,
                path: ManifestPath::from_path(Path::new("directory/nested"), true).unwrap(),
                payload: None,
                metadata: Default::default(),
            },
            file("00000002", "directory/nested/second.bin", PAYLOAD as u64),
        ],
    };
    manifest.validate().unwrap();
    manifest
}

#[derive(Debug, PartialEq)]
pub(super) struct CacheSnapshot {
    pub(super) missing: GetRequest,
    pub(super) verified: u64,
}

pub(super) struct Fixture {
    router: Router,
    pub(super) ticket: BlobTicket,
    pub(super) summary: DirectorySummary,
    metadata: [Hash; 2],
    observed: Arc<Mutex<Observed>>,
    observer: tokio::task::JoinHandle<()>,
}

impl Fixture {
    pub(super) async fn new(root: &Path) -> Self {
        let bytes = manifest().to_json_bytes().unwrap();
        let manifest_bytes = bytes.len() as u64;
        let manifest_digest = Sha256::digest(&bytes).into();
        let store = MemStore::new();
        let manifest = store.add_bytes(bytes).temp_tag().await.unwrap();
        let first = store.add_bytes(b"two".to_vec()).temp_tag().await.unwrap();
        let second = store
            .add_bytes(vec![0x63; PAYLOAD])
            .temp_tag()
            .await
            .unwrap();
        let collection: Collection = [
            (MANIFEST_COLLECTION_NAME, manifest.hash()),
            (".sendmer/entry/00000000", first.hash()),
            (".sendmer/entry/00000002", second.hash()),
        ]
        .into_iter()
        .collect();
        let tag = collection.store(&store).await.unwrap();
        let links = HashSeq::new(store.get_bytes(tag.hash()).await.unwrap()).unwrap();
        let metadata = [links.get(0).unwrap(), manifest.hash()];
        let endpoint = Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Disabled)
            .bind_addr("127.0.0.1:0".parse::<std::net::SocketAddr>().unwrap())
            .unwrap()
            .bind()
            .await
            .unwrap();
        let address = endpoint
            .bound_sockets()
            .into_iter()
            .find(|address| address.is_ipv4() && address.ip().is_loopback())
            .unwrap();
        let ticket = BlobTicket::new(
            EndpointAddr::new(endpoint.id()).with_ip_addr(address),
            tag.hash(),
            BlobFormat::HashSeq,
        );
        let summary = DirectorySummary {
            entry_count: 3,
            file_count: 2,
            total_size_bytes: (PAYLOAD + 3) as u64,
            manifest_bytes,
            manifest_digest,
            payload_root_digest: *tag.hash().as_bytes(),
        };
        let (events, rx) = EventSender::channel(
            32,
            EventMask {
                connected: ConnectMode::Intercept,
                get: RequestMode::Intercept,
                throttle: ThrottleMode::Intercept,
                ..EventMask::DEFAULT
            },
        );
        let observed = Arc::new(Mutex::new(Observed::default()));
        let observer = tokio::spawn(observe(rx, observed.clone(), root.to_owned()));
        let router = Router::builder(endpoint)
            .accept(ALPN, BlobsProtocol::new(&store, Some(events)))
            .spawn();
        Self {
            router,
            ticket,
            summary,
            metadata,
            observed,
            observer,
        }
    }

    pub(super) fn check_live(&self) -> Result<(), ControlError> {
        if self.observer.is_finished() {
            return Err(ControlError::Closed);
        }
        Ok(())
    }

    pub(super) fn await_slot(&self, wire: &CandidateWire<'_>) -> Result<(), ControlError> {
        self.await_idle(|| wire.boundary())
    }

    pub(super) fn await_released(&self) -> Result<(), ControlError> {
        // The control connection has been closed; independently require
        // the actual data connection to be released before reopening cache.
        self.await_idle(|| Ok(()))
    }

    fn await_idle(&self, check: impl Fn() -> Result<(), ControlError>) -> Result<(), ControlError> {
        let deadline = Instant::now() + WINDOW;
        loop {
            check()?;
            self.check_live()?;
            {
                let state = self.observed.lock().unwrap();
                if state.had_connection && state.active.is_none() {
                    return Ok(());
                }
            }
            assert!(
                Instant::now() < deadline,
                "real provider connection did not close"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn preflight(&self) -> [GetRequest; 3] {
        [
            GetRequest::new(self.ticket.hash(), ChunkRangesSeq::verified_child_sizes()),
            GetRequest::blob(self.metadata[0]),
            GetRequest::blob(self.metadata[1]),
        ]
    }

    async fn inspect_cache(&self, root: &Path) -> CacheSnapshot {
        let entry = root
            .join("cache/v1")
            .join(format!("1-{}", self.ticket.hash().to_hex()));
        let store = FsStore::load(entry).await.unwrap();
        let local = store
            .remote()
            .local(self.ticket.hash_and_format())
            .await
            .unwrap();
        assert!(!local.is_complete());
        let verified = local.local_bytes();
        assert!(verified > 128 * 1024);
        let missing = local.missing();
        store.shutdown().await.unwrap();
        CacheSnapshot { missing, verified }
    }

    pub(super) async fn inspect(&self, root: &Path) -> CacheSnapshot {
        let cache = self.inspect_cache(root).await;
        let state = self.observed.lock().unwrap();
        assert_eq!(state.requests.len(), 4);
        assert_eq!(&state.requests[..3], &self.preflight());
        assert_eq!(state.requests[3].hash, self.ticket.hash());
        assert_ne!(state.requests[3], cache.missing);
        cache
    }

    pub(super) fn assert_busy(&self) {
        let state = self.observed.lock().unwrap();
        assert!(
            state.resumed_data_connection.is_some(),
            "missing resumed data connection"
        );
        assert_eq!(
            state.active, state.resumed_data_connection,
            "resumed data connection is not active"
        );
        assert_eq!(state.requests.len(), 8);
    }

    pub(super) async fn inspect_cancelled(&self, root: &Path, before: &CacheSnapshot) {
        self.check_live().unwrap();
        self.assert_resumed(&before.missing);
        let after = self.inspect_cache(root).await;
        assert!(
            after.verified >= before.verified + 128 * 1024,
            "actual verified cache did not grow sufficiently"
        );
        assert_ne!(after.missing, before.missing);
        self.assert_resumed(&before.missing);
    }

    pub(super) fn assert_resumed(&self, missing: &GetRequest) {
        let state = self.observed.lock().unwrap();
        assert_eq!(state.requests.len(), 8);
        assert_eq!(&state.requests[4..7], &self.preflight());
        assert_eq!(&state.requests[7], missing);
    }

    pub(super) async fn close(self) {
        self.router.shutdown().await.unwrap();
        self.observer.abort();
        let _ = self.observer.await;
    }
}
