//! The signed request is a peer claim, not proof that its data slot is free.
//! Exercise the original Worker with a real still-owned checked receive.

use super::*;
use crate::invitation::admission::AdmissionError;
use crate::invitation::control::prepare::Stop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use tokio::sync::watch;

pub(super) const SLOT_BYTES: usize = 4 * 1024 * 1024 + 13;

#[derive(Clone, Copy, Debug)]
enum Action {
    Release,
    Revoke,
    Disconnect,
    Expire,
}

impl Action {
    const fn mode(self) -> &'static str {
        match self {
            Self::Release => "slot-release",
            Self::Revoke => "slot-revoke",
            Self::Disconnect => "slot-disconnect",
            Self::Expire => "slot-expire",
        }
    }

    fn parse(mode: &str) -> Option<Self> {
        [Self::Release, Self::Revoke, Self::Disconnect, Self::Expire]
            .into_iter()
            .find(|action| action.mode() == mode)
    }
}

pub(super) fn is_mode(mode: &str) -> bool {
    Action::parse(mode).is_some()
}

fn mark(root: &Path, marker: &str) {
    std::fs::write(root.join(marker), []).unwrap();
}

fn wait_marker(root: &Path, marker: &str) {
    let deadline = Instant::now() + WINDOW;
    while !root.join(marker).is_file() {
        assert!(
            Instant::now() < deadline,
            "missing slot wait fixture barrier: {marker}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

struct ProgressGate {
    observed: AtomicBool,
    ready: mpsc::SyncSender<()>,
    release: Mutex<mpsc::Receiver<()>>,
}

impl EventEmitter for ProgressGate {
    fn emit(&self, event: &TransferEventEnvelope) {
        if let TransferEventData::Progress {
            processed, total, ..
        } = event.event
            && processed >= 128 * 1024
            && processed < total
            && !self.observed.swap(true, Ordering::AcqRel)
        {
            // Keep the actual Core future, endpoint and connection alive
            // until the parent has observed the sender's actual slot wait.
            self.ready.send(()).unwrap();
            self.release
                .lock()
                .unwrap()
                .recv_timeout(WINDOW)
                .expect("release real receive progress gate");
        }
    }
}

fn wait_busy(observed: &AtomicBool, stop: &Stop) {
    let deadline = Instant::now() + WINDOW;
    while !observed.load(Ordering::Acquire) {
        stop.check().expect("original live worker");
        assert!(Instant::now() < deadline, "provider slot wait not observed");
        thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn receive_worker(
    remote: ReceiverReservation<'_>,
    root: &Path,
    receiver: &ControlOwner,
    mode: &str,
) {
    let action = Action::parse(mode).expect("known slot wait fixture");
    thread::scope(|scope| {
        let ReceiverReservation {
            authorization,
            mut wire,
        } = remote;
        let opened = authorization
            .open_ticket(wire.read_envelope().unwrap())
            .unwrap();
        let summary = opened.summary();
        let ticket = Zeroizing::new(opened.ticket().unwrap().to_owned());
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (release_tx, release_rx) = mpsc::sync_channel(1);
        let (cancel, signal) = watch::channel(false);
        let gate = Arc::new(ProgressGate {
            observed: AtomicBool::new(false),
            ready: ready_tx,
            release: Mutex::new(release_rx),
        });
        let receive_options = receive_options(root);
        let transfer = scope.spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(sendmer::receive_expected_file(
                &ticket,
                receive_options,
                ReceiveFileExpectation {
                    root_hash: summary.root_hash,
                    size: summary.size,
                },
                Some(gate),
                Some(signal),
            ))
        });
        ready_rx
            .recv_timeout(WINDOW)
            .expect("real partial transfer");
        // Deliberately request a grant while Core is still active. A real
        // peer can make this claim; the production receiver never does.
        let request = opened.resume_request().unwrap();
        wire.write(Kind::ResumeRequest, &request).unwrap();
        mark(root, "request-sent");
        wait_marker(root, "sender-busy");
        assert_eq!(
            wire.boundary(),
            Ok(()),
            "grant emitted while old slot was busy"
        );
        mark(root, "busy-confirmed");
        match action {
            Action::Release | Action::Disconnect => {}
            Action::Revoke => {
                assert_eq!(
                    wire.read::<64>(Kind::ResumeGrant),
                    Err(ControlError::Closed)
                );
            }
            Action::Expire => {
                assert!(matches!(
                    wire.read::<64>(Kind::ResumeGrant),
                    Err(ControlError::Closed | ControlError::Timeout)
                ));
            }
        }
        let mut wire = Some(wire);
        if matches!(action, Action::Disconnect) {
            drop(wire.take());
        }
        cancel.send_replace(true);
        release_tx.send(()).unwrap();
        assert!(
            transfer.join().unwrap().is_err(),
            "cancelled first receive cannot commit"
        );
        if matches!(action, Action::Release) {
            let grant = wire
                .as_mut()
                .unwrap()
                .read::<64>(Kind::ResumeGrant)
                .unwrap();
            opened.verify_resume_grant(&request, &grant).unwrap();
        }
        // No receipt and no second Core call. Even a delivered grant cannot
        // revive an abandoned handoff or mint another Ticket.
        drop(wire);
    });
    assert_eq!(std::fs::read_dir(root.join("output")).unwrap().count(), 0);
    assert_eq!(receiver.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.shares(), 0);
}

fn scenario(action: Action) {
    let owner = ControlOwner::new().unwrap();
    // Exercise a real original invitation expiry, not a renewed deadline.
    let ttl_ms = if matches!(action, Action::Expire) {
        20_000
    } else {
        60_000
    };
    let published = owner
        .listen(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), ttl_ms)
        .unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("payload.bin");
    std::fs::write(&path, vec![0x63; SLOT_BYTES]).unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    let events = Arc::new(Events::default());

    let mut receiver = Process::spawn(&published, root.path(), action.mode());
    thread::scope(|scope| {
        let prepared = authenticate(&published)
            .prepare_file(
                path,
                SendOptions {
                    max_total_size_bytes: NonZeroU64::new(SLOT_BYTES as u64),
                    max_import_memory_bytes: NonZeroU64::new(SLOT_BYTES as u64),
                    max_upload_rate_bytes_per_sec: NonZeroU64::new(64 * 1024),
                    ..options()
                },
                Some(events.clone()),
            )
            .unwrap();
        let reserved = prepared.confirm(|_| Decision::Allow).unwrap();
        let stop = reserved.worker.stop.clone();
        let delivery = scope.spawn(move || reserved.deliver_with_resume());
        wait_marker(root.path(), "request-sent");
        wait_busy(&stop.observed_busy_slot, &stop);
        assert_eq!(owner.budget.usage(), (1, 0));
        assert_eq!(owner.budget.shares(), 1);
        mark(root.path(), "sender-busy");
        wait_marker(root.path(), "busy-confirmed");
        if matches!(action, Action::Revoke) {
            published.revoke().unwrap();
        }
        receiver.finish();
        let result = delivery.join().unwrap();
        let expected = match action {
            Action::Release | Action::Disconnect => ControlError::Closed,
            Action::Revoke => ControlError::Revoked,
            Action::Expire => ControlError::Timeout,
        };
        assert_eq!(result, Err(expected));
        if matches!(action, Action::Expire) {
            assert!(Instant::now() >= stop.deadline);
        }
    });
    events.terminal(false);
    assert_eq!(
        std::fs::read_dir(root.path().join("output"))
            .unwrap()
            .count(),
        0
    );
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(owner.budget.shares(), 0);
    let terminal = match action {
        Action::Release | Action::Disconnect => AdmissionError::Used,
        Action::Revoke => AdmissionError::Revoked,
        Action::Expire => AdmissionError::Expired,
    };
    assert_eq!(published.revoke(), Err(ControlError::Admission(terminal)));
}

#[test]
fn signed_grant_waits_for_actual_slot_release() {
    scenario(Action::Release);
}

#[test]
fn revoke_or_disconnect_during_actual_slot_wait_never_sends_grant() {
    scenario(Action::Revoke);
    scenario(Action::Disconnect);
}

#[test]
fn actual_slot_wait_cannot_extend_original_invitation_deadline() {
    scenario(Action::Expire);
}
