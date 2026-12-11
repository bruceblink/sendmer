//! Real provider fixture and independent local missing-range inspection.

use super::{BYTES, Mode, mark};
#[path = "request_ordinals.rs"]
mod request_ordinals;
use iroh::{Endpoint, EndpointAddr, RelayMode, endpoint::presets, protocol::Router};
use iroh_blobs::{
    BlobFormat, BlobsProtocol, Hash,
    api::Store,
    format::collection::Collection,
    protocol::{ALPN, ChunkRangesSeq, GetRequest},
    provider::events::{EventMask, EventSender, ProviderMessage, RequestMode, ThrottleMode},
    store::fs::FsStore,
    ticket::BlobTicket,
};
use request_ordinals::RequestOrdinals;
use sendmer::manifest::{
    MANIFEST_COLLECTION_NAME, ManifestEntry, ManifestEntryKind, ManifestPath, ManifestPayload,
    ManifestRoot, TransferManifest,
};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

const PAYLOAD: &str = ".sendmer/entry/00000000";

async fn wait_provider(root: &Path, name: &str) {
    // A failed child must not indefinitely hold the real provider.
    let result = tokio::time::timeout(Duration::from_secs(8), async {
        while !root.join(name).exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    if result.is_err() {
        eprintln!("signed-resume provider barrier timed out: {name}");
    }
}

pub(super) type Requests = Arc<Mutex<Vec<GetRequest>>>;

async fn observe(
    mut rx: tokio::sync::mpsc::Receiver<ProviderMessage>,
    hash: Hash,
    root: PathBuf,
    mode: Mode,
    records: Requests,
) {
    let metadata = GetRequest::new(hash, ChunkRangesSeq::verified_child_sizes());
    let mut requests = RequestOrdinals::default();
    let mut budgets = [0_u64; 2];
    let mut stalled = [false; 2];
    while let Some(message) = rx.recv().await {
        match message {
            ProviderMessage::GetRequestReceived(message) => {
                let key = (message.connection_id, message.request_id);
                let is_data = message.request.hash == hash && message.request != metadata;
                let (ordinal, reused) = requests.register(key, is_data);
                if reused {
                    eprintln!("signed-resume mode={} provider-key-reused", mode.name());
                }
                if let Some(index) = ordinal {
                    records.lock().unwrap().push(message.request.clone());
                    eprintln!(
                        "signed-resume mode={} provider-data-request={}",
                        mode.name(),
                        index + 1
                    );
                }
                let _ = message.tx.send(Ok(())).await;
            }
            ProviderMessage::Throttle(message) => {
                let key = (message.connection_id, message.request_id);
                if let Some(index) = requests.lookup(key)
                    && index < 2
                    && (index == 0 || mode == Mode::RevokeRunning)
                    && !stalled[index]
                {
                    if budgets[index] >= 1024 * 1024 {
                        stalled[index] = true;
                        eprintln!(
                            "signed-resume mode={} provider-stall={} permitted-bytes={}",
                            mode.name(),
                            index + 1,
                            budgets[index]
                        );
                        if index == 0 {
                            // Wait for the child's real idle-timeout terminal,
                            // not a fabricated failure or synthetic progress.
                            wait_provider(&root, "first-settled").await;
                        } else {
                            mark(&root, "second-stalled");
                            wait_provider(&root, "second-settled").await;
                        }
                    } else {
                        budgets[index] = budgets[index].saturating_add(message.size);
                    }
                }
                let _ = message.tx.send(Ok(())).await;
            }
            _ => {}
        }
    }
}

pub(super) async fn fixture_provider(
    root: &Path,
    mode: Mode,
    records: Requests,
) -> (Router, BlobTicket, tokio::task::JoinHandle<()>) {
    let db: Store = FsStore::load(root.join("provider")).await.unwrap().into();
    let path = ManifestPath::from_path(Path::new("payload.bin"), true).unwrap();
    let manifest = TransferManifest {
        schema_version: 1,
        root: ManifestRoot {
            kind: ManifestEntryKind::File,
            path: path.clone(),
        },
        entries: vec![ManifestEntry {
            id: "00000000".into(),
            kind: ManifestEntryKind::File,
            path,
            payload: Some(ManifestPayload {
                collection_name: PAYLOAD.into(),
                size: BYTES as u64,
            }),
            metadata: Default::default(),
        }],
    }
    .to_json_bytes()
    .unwrap();
    let data = db.add_bytes(vec![0x71; BYTES]).temp_tag().await.unwrap();
    let metadata = db.add_bytes(manifest).temp_tag().await.unwrap();
    let collection: Collection = [
        (MANIFEST_COLLECTION_NAME, metadata.hash()),
        (PAYLOAD, data.hash()),
    ]
    .into_iter()
    .collect();
    let tag = collection.store(&db).await.unwrap();
    let hash = tag.hash();
    let (events, rx) = EventSender::channel(
        32,
        EventMask {
            get: RequestMode::Intercept,
            throttle: ThrottleMode::Intercept,
            ..EventMask::DEFAULT
        },
    );
    let observer = tokio::spawn(observe(rx, hash, root.to_path_buf(), mode, records));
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
        .find(|address| address.is_ipv4() && address.ip().is_loopback())
        .unwrap();
    let ticket = BlobTicket::new(
        EndpointAddr::new(endpoint.id()).with_ip_addr(address),
        hash,
        BlobFormat::HashSeq,
    );
    let router = Router::builder(endpoint)
        .accept(ALPN, BlobsProtocol::new(&db, Some(events)))
        .spawn();
    (router, ticket, observer)
}

pub(super) async fn missing(root: &Path, ticket: &BlobTicket) -> (u64, GetRequest) {
    let entry = root
        .join("cache/v1")
        .join(format!("1-{}", ticket.hash().to_hex()));
    let store = FsStore::load(entry).await.unwrap();
    let local = store
        .remote()
        .local(ticket.hash_and_format())
        .await
        .unwrap();
    assert!(!local.is_complete());
    let evidence = (local.local_bytes(), local.missing());
    store.shutdown().await.unwrap();
    evidence
}
