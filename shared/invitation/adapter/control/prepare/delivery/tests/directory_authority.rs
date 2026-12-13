//! A directory approval remains single-use even when a second peer knows
//! the real short code. Current directory recovery is deliberately disabled.

use super::*;
use crate::invitation::admission::AdmissionError;

const MODE: &str = "directory-resume-disabled";

pub(super) fn is_mode(mode: &str) -> bool {
    mode == MODE
}

fn assert_summary(summary: DirectorySummary) {
    assert_eq!(summary.entry_count, 3);
    assert_eq!(summary.file_count, 2);
    assert_eq!(summary.total_size_bytes, 6);
}

fn assert_no_receive(root: &Path) {
    let output = root.join("output");
    assert_eq!(
        std::fs::read(output.join("keep.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 1);
    assert!(!root.join("cache").exists());
}

pub(super) fn receive_worker(
    owner: &ControlOwner,
    address: SocketAddr,
    pin: &[u8; 32],
    code: &ShortCode,
    root: &Path,
) {
    let reservation = owner
        .connect(address, pin, code)
        .unwrap()
        .confirm_directory(8, 4, 1024, 8 * 1024 * 1024, |view| {
            assert_summary(view.summary);
            Decision::Allow
        })
        .unwrap();
    let ReceiverDirectoryReservation {
        authorization,
        mut wire,
    } = reservation;
    // Real original envelope and approved root verification. This peer
    // deliberately sends a forbidden frame instead of starting Core.
    let opened = authorization
        .open_ticket(wire.read_envelope().unwrap())
        .unwrap();
    assert_summary(opened.summary());
    assert!(opened.ticket().is_ok());
    wire.boundary().unwrap();
    // The sender rejects the header without reading the body. Its close
    // may race the second write on a fast local socket; the parent's
    // exact ResumeDisabled assertion still requires actual header receipt.
    assert!(matches!(
        wire.write(Kind::ResumeRequest, &[0; 64]),
        Ok(()) | Err(ControlError::Closed)
    ));
    assert_eq!(
        wire.read::<64>(Kind::ResumeGrant),
        Err(ControlError::Closed)
    );
    drop(opened);
    drop(wire);
    assert_no_receive(root);
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(owner.budget.shares(), 0);
}

// Use a real fresh receiver identity, fresh attempt and the same correct
// trusted fingerprint/code. Rejection must be the sender's authorization
// result, not a failed password, forged signature or missing listener.
fn assert_duplicate_authentication_rejected(published: &PublishedControl<'_>) {
    let duplicate = ControlOwner::new().unwrap();
    thread::scope(|scope| {
        let peer = scope.spawn(|| {
            let result = duplicate.connect(
                published.local_addr(),
                &published.offer().fingerprint(),
                published.short_code(),
            );
            assert!(matches!(result, Err(ControlError::Closed)));
        });
        let deadline = Instant::now() + WINDOW;
        let incoming = loop {
            assert!(
                Instant::now() < deadline,
                "duplicate connection was not accepted"
            );
            if let Some(incoming) = published.poll().unwrap() {
                break incoming;
            }
            thread::sleep(Duration::from_millis(1));
        };
        assert!(matches!(
            incoming.authenticate(),
            Err(ControlError::Admission(AdmissionError::Used))
        ));
        peer.join().unwrap();
    });
    assert_eq!(duplicate.budget.usage(), (0, 0));
    assert_eq!(duplicate.budget.shares(), 0);
}

#[test]
fn directory_duplicate_auth_and_disabled_resume_do_not_expand_authority() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("directory");
    std::fs::create_dir_all(path.join("nested")).unwrap();
    std::fs::write(path.join("first.bin"), b"one").unwrap();
    std::fs::write(path.join("nested/second.bin"), b"two").unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    std::fs::write(root.path().join("output/keep.txt"), b"unrelated").unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), MODE);
    let prepared = authenticate(&published)
        .prepare_directory(path, directory_options(), Some(events.clone()))
        .unwrap();
    let summary = prepared.directory_summary();
    assert_summary(summary);
    let reservation = prepared
        .confirm_directory(|view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();

    // First reject another authentication while the original reservation
    // still owns the live worker. The failed attempt may not consume it.
    assert_duplicate_authentication_rejected(&published);
    assert_eq!(reservation.check_live(), Ok(()));
    assert_eq!(owner.budget.usage(), (1, 0));
    assert_eq!(owner.budget.shares(), 1);

    // Only the original worker delivers a Ticket; a forbidden recovery
    // frame must be rejected at the header boundary, not signature-checked.
    assert_eq!(reservation.deliver(), Err(ControlError::ResumeDisabled));
    receiver.finish();
    events.terminal(false);
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(owner.budget.shares(), 0);
    assert_no_receive(root.path());

    // Failed handoff consumes the approval. A new valid authentication
    // cannot revive it even though the same listener is still running.
    assert_duplicate_authentication_rejected(&published);
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(AdmissionError::Used))
    );
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(owner.budget.shares(), 0);
    assert_no_receive(root.path());
}
