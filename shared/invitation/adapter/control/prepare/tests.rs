use super::*;
use crate::invitation::control::{ControlOwner, Incoming, PublishedControl, ReceiverControl};
use sendmer::{
    AddrInfoOptions, EventEmitter, RelayModeOption, TransferEventData, TransferEventEnvelope,
};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Mutex;

const WINDOW: Duration = Duration::from_secs(30);
const CONTENT: &[u8] = b"real bounded invitation payload";

fn listen(owner: &ControlOwner) -> PublishedControl<'_> {
    owner
        .listen(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), 120_000)
        .unwrap()
}

fn accept<'a>(published: &'a PublishedControl<'_>) -> Incoming<'a> {
    let deadline = Instant::now() + WINDOW;
    loop {
        assert!(Instant::now() < deadline);
        if let Some(incoming) = published.poll().unwrap() {
            return incoming;
        }
        thread::sleep(Duration::from_millis(1));
    }
}

fn connect<'a>(owner: &'a ControlOwner, published: &PublishedControl<'_>) -> ReceiverControl<'a> {
    owner
        .connect(
            published.local_addr(),
            &published.offer().fingerprint(),
            published.short_code(),
        )
        .unwrap()
}

fn options() -> SendOptions {
    SendOptions {
        relay_mode: RelayModeOption::Disabled,
        ticket_type: AddrInfoOptions::Addresses,
        magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
        max_total_size_bytes: NonZeroU64::new(1024),
        max_import_memory_bytes: NonZeroU64::new(1024),
        ..Default::default()
    }
}

fn source(root: &tempfile::TempDir) -> PathBuf {
    let path = root.path().join("payload.bin");
    std::fs::write(&path, CONTENT).unwrap();
    path
}

#[derive(Default)]
struct Events(Mutex<Vec<TransferEventEnvelope>>);

impl EventEmitter for Events {
    fn emit(&self, event: &TransferEventEnvelope) {
        self.0.lock().unwrap().push(event.clone());
    }
}

impl Events {
    fn cancelled(&self) {
        let events = self.0.lock().unwrap();
        assert!(matches!(
            events.first().unwrap().event,
            TransferEventData::Started
        ));
        let terminals: Vec<_> = events
            .iter()
            .filter(|event| event.event.is_terminal())
            .collect();
        assert_eq!(terminals.len(), 1);
        assert!(matches!(terminals[0].event, TransferEventData::Cancelled));
        assert!(events.iter().all(|e| e.session_id == events[0].session_id));
        drop(events);
    }
}

#[test]
fn real_file_summary_bound_to_prepared_share_and_both_local_decisions() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
    let root = tempfile::tempdir().unwrap();
    let path = source(&root);
    let events = Arc::new(Events::default());
    let (view_tx, view_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    thread::scope(|scope| {
        let receiver = &receiver;
        let published = &published;
        let task = scope.spawn(move || {
            let reservation = connect(receiver, published)
                .confirm(1024, |view| {
                    assert_eq!(view.summary.size, CONTENT.len() as u64);
                    Decision::Allow
                })
                .unwrap();
            view_tx.send(reservation.view().unwrap()).unwrap();
            release_rx.recv_timeout(WINDOW).unwrap();
        });
        let auth = accept(published).authenticate().unwrap();
        let prepared = auth
            .prepare_file(path, options(), Some(events.clone()))
            .unwrap();
        assert_eq!(sender.budget.shares(), 1);
        assert!(matches!(
            sender.budget.acquire(Resource::Share),
            Err(ControlError::Capacity)
        ));
        let summary = prepared.summary();
        assert_eq!(summary.size, CONTENT.len() as u64);
        assert_ne!(summary.root_hash, [0; 32]);
        let reserved = prepared
            .confirm(|view| {
                assert_eq!(view.summary, summary);
                Decision::Allow
            })
            .unwrap();
        assert_eq!(view_rx.recv_timeout(WINDOW).unwrap().summary, summary);
        assert_eq!(reserved.summary(), summary);
        assert_eq!(reserved.check_live(), Ok(()));
        reserved.cancel().unwrap();
        assert_eq!(sender.budget.shares(), 0);
        release_tx.send(()).unwrap();
        task.join().unwrap();
    });
    events.cancelled();
    assert_eq!(sender.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.usage(), (0, 0));
}

struct PreparationGate {
    events: Arc<Events>,
    entered: mpsc::SyncSender<()>,
    resume: Mutex<mpsc::Receiver<()>>,
}

impl EventEmitter for PreparationGate {
    fn emit(&self, event: &TransferEventEnvelope) {
        self.events.emit(event);
        if matches!(event.event, TransferEventData::Started) {
            self.entered.send(()).unwrap();
            self.resume.lock().unwrap().recv_timeout(WINDOW).unwrap();
        }
    }
}

#[test]
fn revoke_during_real_preparation_retains_slot_until_late_handle_is_cancelled() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
    let root = tempfile::tempdir().unwrap();
    let path = source(&root);
    let events = Arc::new(Events::default());
    let (entered_tx, entered_rx) = mpsc::sync_channel(1);
    let (resume_tx, resume_rx) = mpsc::channel();
    let gate = Arc::new(PreparationGate {
        events: events.clone(),
        entered: entered_tx,
        resume: Mutex::new(resume_rx),
    });
    thread::scope(|scope| {
        let worker = scope.spawn(|| connect(&receiver, &published));
        let auth = accept(&published).authenticate().unwrap();
        let receiver = worker.join().unwrap();
        let prepare = scope.spawn(move || auth.prepare_file(path, options(), Some(gate)));
        entered_rx.recv_timeout(WINDOW).unwrap();
        assert_eq!(sender.budget.shares(), 1);
        published.revoke().unwrap();
        assert_eq!(sender.budget.shares(), 1);
        assert!(matches!(
            sender.budget.acquire(Resource::Share),
            Err(ControlError::Capacity)
        ));
        resume_tx.send(()).unwrap();
        assert!(matches!(
            prepare.join().unwrap(),
            Err(ControlError::Revoked)
        ));
        assert_eq!(sender.budget.shares(), 0);
        drop(receiver);
    });
    events.cancelled();
}

#[test]
fn owner_close_cancels_ready_core_without_releasing_lease_early() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
    let root = tempfile::tempdir().unwrap();
    let events = Arc::new(Events::default());
    thread::scope(|scope| {
        let worker = scope.spawn(|| connect(&receiver, &published));
        let auth = accept(&published).authenticate().unwrap();
        let receiver = worker.join().unwrap();
        let prepared = auth
            .prepare_file(source(&root), options(), Some(events.clone()))
            .unwrap();
        sender.close().unwrap();
        assert_eq!(sender.budget.shares(), 1);
        assert_eq!(prepared.check_live(), Err(ControlError::Closed));
        let deadline = Instant::now() + WINDOW;
        while !prepared.worker.task.as_ref().unwrap().is_finished() {
            assert!(
                Instant::now() < deadline,
                "actual Core cleanup did not settle"
            );
            thread::sleep(POLL);
        }
        events.cancelled();
        assert_eq!(sender.budget.shares(), 1);
        prepared.cancel().unwrap();
        assert_eq!(sender.budget.shares(), 0);
        drop(receiver);
    });
}

#[test]
fn invalid_sources_and_unbounded_options_fail_before_core_worker() {
    let root = tempfile::tempdir().unwrap();
    let path = source(&root);
    assert!(matches!(
        restrict_options(root.path(), options()),
        Err(ControlError::InvalidSource)
    ));
    let mut too_small = options();
    too_small.max_total_size_bytes = NonZeroU64::new(1);
    assert!(matches!(
        restrict_options(&path, too_small),
        Err(ControlError::InvalidSource)
    ));
    let mut unbounded = options();
    unbounded.max_import_memory_bytes = None;
    assert!(matches!(
        restrict_options(&path, unbounded),
        Err(ControlError::InvalidSource)
    ));
    let mut relative_lifetime = options();
    relative_lifetime.session_lifetime = Some(Duration::from_secs(1));
    assert!(matches!(
        restrict_options(&path, relative_lifetime),
        Err(ControlError::InvalidSource)
    ));
    let bounded = restrict_options(&path, options()).unwrap();
    assert!(bounded.manifest_mode);
    assert_eq!(bounded.max_files, NonZeroU64::new(1));
    assert_eq!(bounded.max_receivers, NonZeroU64::new(1));
}

#[test]
fn peer_disconnect_during_preparation_cancels_late_handle_and_joins() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
    let root = tempfile::tempdir().unwrap();
    let path = source(&root);
    let events = Arc::new(Events::default());
    let (entered_tx, entered_rx) = mpsc::sync_channel(1);
    let (resume_tx, resume_rx) = mpsc::channel();
    let gate = Arc::new(PreparationGate {
        events: events.clone(),
        entered: entered_tx,
        resume: Mutex::new(resume_rx),
    });
    thread::scope(|scope| {
        let worker = scope.spawn(|| connect(&receiver, &published));
        let auth = accept(&published).authenticate().unwrap();
        let receiver = worker.join().unwrap();
        let prepare = scope.spawn(move || auth.prepare_file(path, options(), Some(gate)));
        entered_rx.recv_timeout(WINDOW).unwrap();
        drop(receiver);
        assert_eq!(sender.budget.shares(), 1);
        resume_tx.send(()).unwrap();
        assert!(matches!(prepare.join().unwrap(), Err(ControlError::Closed)));
        assert_eq!(sender.budget.shares(), 0);
    });
    events.cancelled();
}
