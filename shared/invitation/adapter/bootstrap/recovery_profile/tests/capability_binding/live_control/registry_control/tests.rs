use super::*;
use crate::invitation::lifecycle::Error as LifecycleError;

const TTL: Duration = Duration::from_secs(30);

fn ready_pair<'a>(
    p: &'a RegisteredPublication,
    receiver: &'a CandidateOwner,
) -> (RegisteredReady<'a>, ReceiverReady<'a>) {
    let (sw, rw) = p.wires(receiver);
    std::thread::scope(|scope| {
        let sender = scope.spawn(move || {
            authenticate_registered(p, sw, SUMMARY, &SUMMARY.payload_root_digest, true)
        });
        let receiver = authenticate_registered_receiver(p, receiver, rw, true).unwrap();
        (sender.join().unwrap().unwrap(), receiver)
    })
}

#[test]
fn registry_control_accepts_only_original_session_and_settles_on_drop() {
    let p = RegisteredPublication::new(TTL);
    let r = CandidateOwner::default();
    let (sender, receiver) = ready_pair(&p, &r);
    assert!(sender.owner.accepted);
    assert_eq!(
        sender.owner.check(&sender.inner.delivery.attempt.context),
        Ok(())
    );
    assert_eq!(p.transport.usage(), (1, 0));
    assert_eq!(r.usage(), (1, 0));

    // Another authenticated identity/context is not the original session.
    let other = RegisteredPublication::new(TTL);
    let other_receiver = CandidateOwner::default();
    let (other_sender, other_ready) = ready_pair(&other, &other_receiver);
    assert!(matches!(
        sender
            .owner
            .check(&other_sender.inner.delivery.attempt.context),
        Err(ControlError::Admission(AdmissionError::Crypto(
            Error::Identity
        )))
    ));
    assert_eq!(
        other
            .registry
            .check_accepted(&sender.owner.session, Instant::now()),
        Err(RegistryError::Stale)
    );
    drop(other_sender);
    drop(other_ready);
    assert_eq!(other.transport.usage(), (0, 0));
    assert_eq!(other_receiver.usage(), (0, 0));

    let offered = sender.offer(true).unwrap();
    let receiver = receiver.negotiate(true).unwrap().unwrap();
    let sender = offered.finish().unwrap().unwrap();
    assert_eq!(sender.check_live(), Ok(()));
    assert!(matches!(
        p.registry
            .admit_owned(&p.publication, ([99; 32], [99; 16]), Instant::now()),
        Err(RegistryError::Lifecycle(LifecycleError::Used))
    ));
    drop(sender);
    drop(receiver);
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(r.usage(), (0, 0));
    assert!(matches!(
        p.registry
            .admit_owned(&p.publication, ([98; 32], [98; 16]), Instant::now()),
        Err(RegistryError::Lifecycle(LifecycleError::Used))
    ));
}

#[test]
fn registry_control_revocation_before_reply_prevents_negotiation() {
    let p = RegisteredPublication::new(TTL);
    let r = CandidateOwner::default();
    let (sender, receiver) = ready_pair(&p, &r);
    let offered = sender.offer(true).unwrap();
    // Revoke only after the initial Registry check, before allowing a
    // valid signed reply. The post-read Registry check must reject it.
    let (entered, waiting) = std::sync::mpsc::sync_channel(0);
    let receiver = std::thread::scope(|scope| {
        let worker = scope.spawn(move || offered.finish_with(|| entered.send(()).unwrap()));
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        p.registry
            .revoke_owned(&p.publication, Instant::now())
            .unwrap();
        let receiver = receiver.negotiate(true).unwrap().unwrap();
        assert!(matches!(
            worker.join().unwrap(),
            Err(ControlError::Admission(AdmissionError::Revoked))
        ));
        receiver
    });
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(r.usage(), (1, 0));
    drop(receiver);
    assert_eq!(r.usage(), (0, 0));
}

#[test]
fn registry_control_revocation_interrupts_partial_reply_without_early_release() {
    let p = RegisteredPublication::new(TTL);
    let r = CandidateOwner::default();
    let (sender, mut receiver) = ready_pair(&p, &r);
    let offered = sender.offer(true).unwrap();
    receiver
        .wire
        .receive::<RECORD_BYTES>(Kind::CapabilityOffer)
        .unwrap();
    receiver
        .wire
        .write_raw(&Kind::CapabilityReply.header()[..4])
        .unwrap();
    // Pass the initial Registry check, then revoke while the worker
    // owns the Wire and a partial reply. No scheduler-dependent sleep.
    let (entered, waiting) = std::sync::mpsc::sync_channel(0);
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || offered.finish_with(|| entered.send(()).unwrap()));
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        p.revoke().unwrap();
        assert!(matches!(worker.join().unwrap(), Err(ControlError::Revoked)));
    });
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(r.usage(), (1, 0));
    drop(receiver);
    assert_eq!(r.usage(), (0, 0));
}

#[test]
fn registry_control_expiry_cannot_be_extended_by_live_socket() {
    let p = RegisteredPublication::new(TTL);
    let r = CandidateOwner::default();
    let (sender, receiver) = ready_pair(&p, &r);
    // Exercise the exact authoritative deadline without a sleep or CI
    // scheduling race. Registry clamps subsequent real-clock samples.
    assert_eq!(
        p.registry.check_accepted(&sender.owner.session, p.deadline),
        Err(RegistryError::Lifecycle(LifecycleError::Expired))
    );
    assert_eq!(sender.inner.wire.check(), Ok(()));
    assert!(matches!(
        sender.offer(true),
        Err(ControlError::Admission(AdmissionError::Expired))
    ));
    assert_eq!(p.transport.usage(), (0, 0));
    drop(receiver);
    assert_eq!(r.usage(), (0, 0));
}

#[test]
fn registry_control_denial_never_accepts_or_delivers_ticket() {
    let p = RegisteredPublication::new(TTL);
    let r = CandidateOwner::default();
    let (sw, rw) = p.wires(&r);
    std::thread::scope(|scope| {
        let publication = &p;
        let sender = scope.spawn(move || {
            authenticate_registered(publication, sw, SUMMARY, &SUMMARY.payload_root_digest, true)
        });
        let receiver = authenticate_registered_receiver(&p, &r, rw, false);
        assert!(matches!(
            receiver,
            Err(ControlError::Admission(AdmissionError::Crypto(
                Error::ApprovalFrame
            )))
        ));
        assert!(matches!(
            sender.join().unwrap(),
            Err(ControlError::Admission(AdmissionError::Rejected))
        ));
    });
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(r.usage(), (0, 0));
    assert!(matches!(
        p.registry
            .admit_owned(&p.publication, ([99; 32], [99; 16]), Instant::now()),
        Err(RegistryError::Lifecycle(LifecycleError::Revoked))
    ));
}

#[test]
fn registry_control_disconnect_during_pake_releases_actual_permit() {
    let p = RegisteredPublication::new(TTL);
    let r = CandidateOwner::default();
    let (sw, mut rw) = p.wires(&r);
    std::thread::scope(|scope| {
        let publication = &p;
        let worker = scope.spawn(move || {
            authenticate_registered(publication, sw, SUMMARY, &SUMMARY.payload_root_digest, true)
        });
        let bytes = rw.receive::<OFFER_BYTES>(Kind::Offer).unwrap();
        let attempt =
            RecoveryOffer::parse(V1, &bytes, &p.publisher.offer.0.fingerprint(), wall_ms())
                .unwrap()
                .begin(wall_ms())
                .unwrap();
        rw.send(Kind::Hello, &attempt.hello()).unwrap();
        let (pa, _) = attempt.start_pake(&p.code).unwrap();
        let proof = attempt.sign_share(&pa).unwrap();
        rw.send(Kind::ReceiverShare, &[pa.as_slice(), &proof].concat())
            .unwrap();
        rw.receive::<129>(Kind::SenderShare).unwrap();
        assert_eq!(p.transport.usage(), (1, 1));
        // Probe actual Registry capacity using a second publication. The
        // first permit remains reserved until the actual worker settles.
        let now = Instant::now();
        let other = p.registry.register_owned([31; 16], now, TTL, now).unwrap();
        let third = p.registry.register_owned([32; 16], now, TTL, now).unwrap();
        let held = p
            .registry
            .admit_owned(&other, ([31; 32], [31; 16]), now)
            .unwrap();
        assert!(matches!(
            p.registry.admit_owned(&third, ([32; 32], [32; 16]), now),
            Err(RegistryError::Busy)
        ));
        drop(rw);
        assert!(matches!(worker.join().unwrap(), Err(ControlError::Closed)));
        assert_eq!(p.transport.usage(), (0, 0));
        assert_eq!(r.usage(), (0, 0));
        let released = p
            .registry
            .admit_owned(&third, ([32; 32], [32; 16]), Instant::now())
            .unwrap();
        drop(released);
        drop(held);
        let retry = p
            .registry
            .admit_owned(&p.publication, ([77; 32], [77; 16]), Instant::now())
            .unwrap();
        drop(retry);
    });
}
