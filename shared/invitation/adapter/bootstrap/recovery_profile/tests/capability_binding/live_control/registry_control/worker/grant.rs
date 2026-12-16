//! Sender-side signed grant on the original test-only control connection.
//! A deliberately untrusted peer can sign before its Core settles: that is
//! not an honest evidence-bearing receiver, and never starts a Core retry.
use super::*;

impl WorkerLive<'_> {
    pub(super) fn grant_once(&mut self) -> Result<(), ControlError> {
        let worker = &self.worker;
        grant_on_original(
            &self.owner,
            &self.negotiated,
            &mut self.wire,
            || worker.check_live(),
            |wire| wire.await_worker_slot(worker),
        )
    }
}

// Same signed grant sequence for the real Worker and the root-only
// instrumented real-provider fixture. Each must prove its own slot state.
pub(super) fn grant_on_original(
    owner: &SessionOwner<'_>,
    negotiated: &SenderNegotiated<'_>,
    wire: &mut CandidateWire<'_>,
    check_provider: impl Fn() -> Result<(), ControlError>,
    await_slot: impl FnOnce(&CandidateWire<'_>) -> Result<(), ControlError>,
) -> Result<(), ControlError> {
    grant_on_original_with_delivery(
        owner,
        negotiated,
        wire,
        check_provider,
        await_slot,
        |wire, grant| wire.send(Kind::DirectoryResumeGrant, &grant),
    )
}

// Test-only injection at delivery, after the original Registry consumes
// the permission and the original sender signs the verified request.
pub(super) fn grant_on_original_with_delivery(
    owner: &SessionOwner<'_>,
    negotiated: &SenderNegotiated<'_>,
    wire: &mut CandidateWire<'_>,
    check_provider: impl Fn() -> Result<(), ControlError>,
    await_slot: impl FnOnce(&CandidateWire<'_>) -> Result<(), ControlError>,
    deliver: impl FnOnce(&mut CandidateWire<'_>, [u8; 64]) -> Result<(), ControlError>,
) -> Result<(), ControlError> {
    let context = &negotiated.attempt.context;
    // Only the phase-specific bounded read may accept pending request bytes.
    owner.check(context)?;
    wire.check()?;
    check_provider()?;
    let request = wire.receive::<64>(Kind::DirectoryResumeRequest)?;
    negotiated.binding.verify_request(&request)?;
    let check = |wire: &CandidateWire<'_>| {
        owner.check(context)?;
        wire.boundary()?;
        check_provider()?;
        owner.check(context)
    };
    check(wire)?;
    await_slot(wire)?;
    check(wire)?;
    owner
        .original
        .registry
        .grant_resume(&owner.session, Instant::now())
        .map_err(registry_error)?;
    // Registry consumption is not rolled back after any subsequent failure.
    let grant = negotiated
        .binding
        .sign_grant(negotiated.attempt.key, &request)?;
    check(wire)?;
    deliver(wire, grant)
}

fn request(live: &LiveReceiver<'_>) -> [u8; 64] {
    // This is intentionally an adversarial peer, NOT a trusted request
    // constructor. Signing proves original identity, not local Core evidence.
    live._negotiated
        .binding
        .sign_request(&live._negotiated.attempt.key)
        .unwrap()
}

#[test]
#[ignore = "child-only independent signed-request peer"]
fn registry_worker_grant_receiver_process() {
    run_worker_receiver(|transport, receiver, root| {
        let signed = request(&receiver.live);
        child_receive(transport, receiver, root, |live| {
            // Send while the actual first transfer still owns its slot:
            // a malicious authenticated receiver can make this claim.
            live.wire
                .send(Kind::DirectoryResumeRequest, &signed)
                .unwrap();
        });
        if root.join("expect-revoke").is_file() {
            assert!(
                receiver
                    .live
                    .wire
                    .receive::<64>(Kind::DirectoryResumeGrant)
                    .is_err()
            );
            return;
        }
        let grant = receiver
            .live
            .wire
            .receive::<64>(Kind::DirectoryResumeGrant)
            .unwrap();
        receiver
            .live
            ._negotiated
            .binding
            .verify_grant(&signed, &grant)
            .unwrap();
        // Even a valid signed grant cannot make the cancelled Core attempt
        // eligible. No second Core call; send replay as an adversarial test.
        receiver
            .live
            .wire
            .send(Kind::DirectoryResumeRequest, &signed)
            .unwrap();
        assert!(
            receiver
                .live
                .wire
                .receive::<64>(Kind::DirectoryResumeGrant)
                .is_err()
        );
    });
}

fn signed_scenario(action: Action) {
    let p = RegisteredPublication::new(Duration::from_secs(90));
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("directory");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    std::fs::write(source.join("one.bin"), vec![0x63; PAYLOAD]).unwrap();
    std::fs::write(source.join("two.bin"), b"two").unwrap();
    if !matches!(action, Action::Release) {
        mark(root.path(), "expect-revoke");
    }
    let events = Arc::new(SenderEvents::default());
    let mut receiver = Process::spawn_named(
        &p,
        root.path(),
        "grant::registry_worker_grant_receiver_process",
    );
    let sw = accept_worker(&p, &mut receiver);
    let mut sender = prepare_worker_sender(&p, sw, source, Some(events.clone())).unwrap();
    let busy = sender.worker.busy_signal();
    let (result_tx, result_rx) = mpsc::sync_channel(1);
    receiver.wait_marker(root.path(), "partial");
    std::thread::scope(|scope| {
        let work = scope.spawn(move || {
            let result = sender.grant_once();
            result_tx.send(result).unwrap();
            if matches!(action, Action::Release) {
                assert_eq!(
                    sender.grant_once(),
                    Err(registry_error(RegistryError::Lifecycle(
                        crate::invitation::lifecycle::Error::Used,
                    ))),
                );
            }
            sender.settle().unwrap();
        });
        wait_busy(&busy);
        assert_eq!(p.transport.usage(), (1, 0));
        assert_eq!(p.transport.shares(), 1);
        assert!(matches!(
            result_rx.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        mark(root.path(), "busy");
        receiver.wait_marker(root.path(), "confirmed");
        match action {
            Action::Release => {}
            Action::RegistryRevoke => p
                .registry
                .revoke_owned(&p.publication, Instant::now())
                .unwrap(),
            Action::Revoke => p.revoke().unwrap(),
        }
        mark(root.path(), "cancel");
        let result = result_rx.recv_timeout(WINDOW).unwrap();
        match action {
            Action::Release => assert_eq!(result, Ok(())),
            Action::RegistryRevoke => assert_eq!(
                result,
                Err(ControlError::Admission(AdmissionError::Revoked))
            ),
            Action::Revoke => assert_eq!(result, Err(ControlError::Revoked)),
        }
        work.join().unwrap();
    });
    mark(root.path(), "settled");
    receiver.finish();
    events.assert_cancelled();
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(p.transport.shares(), 0);
}

#[test]
fn registry_worker_signed_request_waits_and_grants_once() {
    signed_scenario(Action::Release);
}

#[test]
fn registry_worker_signed_request_registry_revocation_prevents_grant() {
    signed_scenario(Action::RegistryRevoke);
}

#[test]
fn registry_worker_signed_request_wire_revocation_prevents_grant() {
    signed_scenario(Action::Revoke);
}

#[test]
fn registry_worker_invalid_signature_does_not_spend_grant() {
    let p = RegisteredPublication::new(Duration::from_secs(90));
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("directory");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("one.bin"), vec![0x63; PAYLOAD]).unwrap();
    std::fs::write(source.join("two.bin"), b"two").unwrap();
    let transport = CandidateOwner::default();
    let (sw, rw) = p.wires(&transport);
    let (mut sender, mut receiver) = std::thread::scope(|scope| {
        let p = &p;
        let s = scope.spawn(move || prepare_worker_sender(p, sw, source, None));
        let r =
            prepare_worker_receiver(&p.publisher.offer.0.fingerprint(), &p.code, &transport, rw)
                .unwrap();
        (s.join().unwrap().unwrap(), r)
    });
    let mut invalid = request(&receiver.live);
    invalid[0] ^= 1;
    receiver
        .live
        .wire
        .send(Kind::DirectoryResumeRequest, &invalid)
        .unwrap();
    assert!(matches!(
        sender.grant_once(),
        Err(ControlError::Admission(AdmissionError::Crypto(
            Error::Identity
        )))
    ));
    // Test-only direct inspection by consuming the still-unused Registry
    // grant. Nothing is written to the peer and no retry is performed.
    p.registry
        .grant_resume(&sender.owner.session, Instant::now())
        .unwrap();
    assert_eq!(
        p.registry
            .grant_resume(&sender.owner.session, Instant::now()),
        Err(RegistryError::Lifecycle(
            crate::invitation::lifecycle::Error::Used
        ))
    );
    sender.settle().unwrap();
    drop(receiver);
    assert_eq!(transport.usage(), (0, 0));
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(p.transport.shares(), 0);
}
