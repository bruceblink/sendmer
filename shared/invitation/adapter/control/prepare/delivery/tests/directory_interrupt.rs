//! Real authenticated directory interruption through the original worker
//! and receiver monitor. No local cache is treated as network authority.

use super::*;
use crate::invitation::admission::AdmissionError;
use std::sync::atomic::{AtomicBool, Ordering};

const FIRST_BYTES: usize = 64 * 1024;
const SECOND_BYTES: usize = 4 * 1024 * 1024 + 13;
const TOTAL_BYTES: u64 = (FIRST_BYTES + SECOND_BYTES) as u64;
const INTERRUPT_AFTER: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    ReceiverClose,
    SenderRevoke,
}

impl Action {
    const fn mode(self) -> &'static str {
        match self {
            Self::ReceiverClose => "directory-control-close",
            Self::SenderRevoke => "directory-control-revoke",
        }
    }

    fn parse(mode: &str) -> Option<Self> {
        [Self::ReceiverClose, Self::SenderRevoke]
            .into_iter()
            .find(|action| action.mode() == mode)
    }
}

pub(super) fn is_mode(mode: &str) -> bool {
    Action::parse(mode).is_some()
}

fn assert_summary(summary: DirectorySummary) {
    assert_eq!(summary.entry_count, 3);
    assert_eq!(summary.file_count, 2);
    assert_eq!(summary.total_size_bytes, TOTAL_BYTES);
}

struct InterruptOnProgress {
    events: Events,
    owner: Arc<ControlOwner>,
    action: Action,
    marker: PathBuf,
    observed: AtomicBool,
}

impl EventEmitter for InterruptOnProgress {
    fn emit(&self, event: &TransferEventEnvelope) {
        self.events.emit(event);
        if let TransferEventData::Progress {
            processed, total, ..
        } = event.event
            && processed >= INTERRUPT_AFTER
            && processed < total
            && !self.observed.swap(true, Ordering::AcqRel)
        {
            // Leases must still belong to the actual live receiver.
            assert_eq!(self.owner.budget.usage(), (1, 0));
            assert_eq!(self.owner.budget.shares(), 1);
            std::fs::write(&self.marker, []).unwrap();
            if self.action == Action::ReceiverClose {
                // Cooperative control close is observed by the production
                // monitor, which cancels and awaits the actual Core future.
                self.owner.close().unwrap();
            }
        }
    }
}

fn assert_output(root: &Path) {
    let output = root.join("output");
    assert!(!output.join("directory").exists());
    assert_eq!(
        std::fs::read(output.join("keep.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 1);
    // Cache presence is not proof of verified ranges or authorization.
    // The independent Core cancellation test checks the reopened store.
    assert_eq!(std::fs::read_dir(root.join("cache/v1")).unwrap().count(), 1);
}

pub(super) fn receive_worker(
    owner: &Arc<ControlOwner>,
    address: SocketAddr,
    pin: &[u8; 32],
    code: &ShortCode,
    root: &Path,
    mode: &str,
) {
    let action = Action::parse(mode).unwrap();
    let reservation = owner
        .connect(address, pin, code)
        .unwrap()
        .confirm_directory(8, 4, TOTAL_BYTES, 8 * 1024 * 1024, |view| {
            assert_summary(view.summary);
            Decision::Allow
        })
        .unwrap();
    let emitter = Arc::new(InterruptOnProgress {
        events: Events::default(),
        owner: owner.clone(),
        action,
        marker: root.join("directory-partial"),
        observed: AtomicBool::new(false),
    });
    let received = reservation.receive_directory(receive_options(root), Some(emitter.clone()));
    assert!(matches!(received, Err(ControlError::Core)));
    assert!(emitter.observed.load(Ordering::Acquire));
    emitter.events.terminal(false);
    assert_output(root);
    assert_eq!(owner.budget.shares(), 0);
    assert_eq!(owner.budget.usage(), (0, 0));
}

fn wait_partial(root: &Path) {
    let deadline = Instant::now() + WINDOW;
    while !root.join("directory-partial").is_file() {
        assert!(Instant::now() < deadline, "missing real partial receive");
        thread::sleep(Duration::from_millis(10));
    }
}

fn scenario(action: Action) {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("directory");
    std::fs::create_dir_all(path.join("nested")).unwrap();
    std::fs::write(path.join("first.bin"), vec![0x41; FIRST_BYTES]).unwrap();
    std::fs::write(path.join("nested/second.bin"), vec![0x72; SECOND_BYTES]).unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    std::fs::write(root.path().join("output/keep.txt"), b"unrelated").unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), action.mode());
    let prepared = authenticate(&published)
        .prepare_directory(
            path,
            SendOptions {
                max_total_size_bytes: NonZeroU64::new(TOTAL_BYTES),
                max_import_memory_bytes: NonZeroU64::new(TOTAL_BYTES),
                max_upload_rate_bytes_per_sec: NonZeroU64::new(128 * 1024),
                ..directory_options()
            },
            Some(events.clone()),
        )
        .unwrap();
    assert_summary(prepared.directory_summary());
    let reservation = prepared
        .confirm_directory(|view| {
            assert_summary(view.summary);
            Decision::Allow
        })
        .unwrap();
    thread::scope(|scope| {
        let delivery = scope.spawn(move || reservation.deliver());
        if action == Action::SenderRevoke {
            wait_partial(root.path());
            assert_eq!(owner.budget.usage(), (1, 0));
            assert_eq!(owner.budget.shares(), 1);
            published.revoke().unwrap();
        }
        receiver.finish();
        let expected = match action {
            Action::ReceiverClose => ControlError::Closed,
            Action::SenderRevoke => ControlError::Revoked,
        };
        assert_eq!(delivery.join().unwrap(), Err(expected));
    });
    assert!(root.path().join("directory-partial").is_file());
    events.terminal(false);
    assert_output(root.path());
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(owner.budget.shares(), 0);
    let terminal = match action {
        Action::ReceiverClose => AdmissionError::Used,
        Action::SenderRevoke => AdmissionError::Revoked,
    };
    assert_eq!(published.revoke(), Err(ControlError::Admission(terminal)));
}

#[test]
fn real_directory_control_close_cancels_and_settles_resources() {
    scenario(Action::ReceiverClose);
}

#[test]
fn real_directory_sender_revoke_cancels_and_settles_resources() {
    scenario(Action::SenderRevoke);
}
