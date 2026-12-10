//! Actual simultaneous TCP and PAKE ownership under service pressure.

use super::*;

fn submit_signed_request(peer: &mut TcpStream, published: &PublishedControl<'_>) {
    let now = wall_ms().unwrap();
    let attempt = PinnedOffer::parse(
        &published.offer().encode(),
        &published.offer().fingerprint(),
        now,
    )
    .unwrap()
    .begin(now)
    .unwrap();
    let (request, _) = attempt.start_confirmation(published.short_code()).unwrap();
    peer.write_all(&Kind::Hello.header()).unwrap();
    peer.write_all(&request.hello).unwrap();
    peer.write_all(&Kind::ReceiverShare.header()).unwrap();
    peer.write_all(&share_frame(&request.share, &request.signature))
        .unwrap();
}

fn hold_sender_mac(peer: &mut TcpStream, published: &PublishedControl<'_>) {
    read_offer(peer);
    submit_signed_request(peer, published);
    // The real sender completed its KSF and SPAKE share. Its unique
    // transport and admission permits stay live while awaiting the MAC.
    let mut response = [0; 9 + 129];
    peer.read_exact(&mut response).unwrap();
    assert_eq!(&response[..9], &Kind::SenderShare.header());
}

fn hold_receiver_share(incoming: &mut Incoming<'_>) {
    incoming
        .wire
        .write(Kind::Offer, &incoming.publication.offer().encode())
        .unwrap();
    let hello = incoming.wire.read::<HELLO_BYTES>(Kind::Hello).unwrap();
    let share = incoming.wire.read::<129>(Kind::ReceiverShare).unwrap();
    assert_ne!(hello, [0; HELLO_BYTES]);
    assert_ne!(share, [0; 129]);
}

fn authenticated_exchange(published: &PublishedControl<'_>, receiver: &ControlOwner) {
    thread::scope(|scope| {
        let peer = scope.spawn(|| {
            receiver
                .connect(
                    published.local_addr(),
                    &published.offer().fingerprint(),
                    published.short_code(),
                )
                .unwrap()
                .confirm(SUMMARY.size, allow)
                .unwrap()
        });
        let reservation = accept(published)
            .authenticate()
            .unwrap()
            .confirm(SUMMARY, allow)
            .unwrap();
        let remote = peer.join().unwrap();
        assert_eq!(reservation.summary(), remote.view().unwrap().summary);
        assert_eq!(reservation.check_live(), Ok(()));
        drop(reservation);
        drop(remote);
    });
}

#[test]
fn actual_sender_ksf_and_connection_pressure_rejects_and_recovers() {
    let owner = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let a = listen(&owner);
    let b = listen(&owner);
    let c = listen(&owner);
    let d = listen(&owner);
    let e = listen(&owner);
    let mut peer_a = TcpStream::connect(a.local_addr()).unwrap();
    let mut peer_b = TcpStream::connect(b.local_addr()).unwrap();
    let mut peer_c = TcpStream::connect(c.local_addr()).unwrap();
    let mut peer_d = TcpStream::connect(d.local_addr()).unwrap();

    thread::scope(|scope| {
        let first = scope.spawn(|| accept(&a).authenticate());
        hold_sender_mac(&mut peer_a, &a);
        let second = scope.spawn(|| accept(&b).authenticate());
        hold_sender_mac(&mut peer_b, &b);
        assert_eq!(owner.budget.usage(), (2, MAX_KSF_WORK));

        // A third authentic signed share competes with two actual pending
        // PAKE exchanges. A fourth connection has only a partial frame.
        let third = scope.spawn(|| accept(&c).authenticate());
        read_offer(&mut peer_c);
        let fourth = scope.spawn(|| accept(&d).authenticate());
        read_offer(&mut peer_d);
        peer_d.write_all(&Kind::Hello.header()[..4]).unwrap();
        assert_eq!(owner.budget.usage(), (MAX_CONNECTIONS, MAX_KSF_WORK));
        let waiting = TcpStream::connect(e.local_addr()).unwrap();
        assert!(matches!(e.poll(), Err(ControlError::Capacity)));

        submit_signed_request(&mut peer_c, &c);
        assert!(matches!(third.join().unwrap(), Err(ControlError::Capacity)));
        assert_eq!(owner.budget.usage(), (3, MAX_KSF_WORK));
        // A released connection slot can admit the queued connection,
        // without granting a KSF slot or creating another worker.
        let queued = accept(&e);
        assert_eq!(owner.budget.usage(), (MAX_CONNECTIONS, MAX_KSF_WORK));
        drop(queued);
        drop(waiting);

        d.revoke().unwrap();
        assert!(matches!(fourth.join().unwrap(), Err(ControlError::Revoked)));
        assert_eq!(owner.budget.usage(), (2, MAX_KSF_WORK));
        a.revoke().unwrap();
        assert!(matches!(first.join().unwrap(), Err(ControlError::Revoked)));
        assert_eq!(owner.budget.usage(), (1, 1));

        // The rejected third publication was never admitted. Reuse its
        // original invitation with a new actual authenticated receiver.
        authenticated_exchange(&c, &receiver);
        assert_eq!(owner.budget.usage(), (1, 1));
        assert_eq!(receiver.budget.usage(), (0, 0));
        owner.close().unwrap();
        assert!(matches!(second.join().unwrap(), Err(ControlError::Closed)));
    });
    assert_eq!(owner.budget.usage(), (0, 0));
    assert!(matches!(e.poll(), Err(ControlError::Closed)));
}

#[test]
fn actual_receiver_ksf_pressure_rejects_third_before_hello_and_recovers() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let a = listen(&sender);
    let b = listen(&sender);
    let c = listen(&sender);
    thread::scope(|scope| {
        let first = scope
            .spawn(|| receiver.connect(a.local_addr(), &a.offer().fingerprint(), a.short_code()));
        let mut incoming_a = accept(&a);
        hold_receiver_share(&mut incoming_a);
        let second = scope
            .spawn(|| receiver.connect(b.local_addr(), &b.offer().fingerprint(), b.short_code()));
        let mut incoming_b = accept(&b);
        hold_receiver_share(&mut incoming_b);
        assert_eq!(receiver.budget.usage(), (2, MAX_KSF_WORK));

        let third = scope
            .spawn(|| receiver.connect(c.local_addr(), &c.offer().fingerprint(), c.short_code()));
        let mut incoming_c = accept(&c);
        incoming_c
            .wire
            .write(Kind::Offer, &c.offer().encode())
            .unwrap();
        assert!(matches!(third.join().unwrap(), Err(ControlError::Capacity)));
        assert_eq!(receiver.budget.usage(), (2, MAX_KSF_WORK));
        // The third peer must close before sending even its Hello.
        assert_eq!(
            incoming_c.wire.read::<HELLO_BYTES>(Kind::Hello),
            Err(ControlError::Closed)
        );
        drop(incoming_c);

        drop(incoming_a);
        assert!(matches!(first.join().unwrap(), Err(ControlError::Closed)));
        assert_eq!(receiver.budget.usage(), (1, 1));

        authenticated_exchange(&c, &receiver);
        assert_eq!(receiver.budget.usage(), (1, 1));
        receiver.close().unwrap();
        assert!(matches!(second.join().unwrap(), Err(ControlError::Closed)));
        drop(incoming_b);
    });
    assert_eq!(receiver.budget.usage(), (0, 0));
    assert_eq!(sender.budget.usage(), (0, 0));
}

#[test]
fn real_failed_authentication_pressure_enforces_per_invitation_window() {
    let owner = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let limited = listen(&owner);
    let unaffected = listen(&owner);
    for _ in 0..5 {
        let mut peer = TcpStream::connect(limited.local_addr()).unwrap();
        thread::scope(|scope| {
            let worker = scope.spawn(|| accept(&limited).authenticate());
            // Real valid shares, deliberately abandoned before proof of
            // password possession. Each failed admitted attempt counts.
            hold_sender_mac(&mut peer, &limited);
            assert_eq!(owner.budget.usage(), (1, 1));
            drop(peer);
            assert!(matches!(worker.join().unwrap(), Err(ControlError::Closed)));
        });
        assert_eq!(owner.budget.usage(), (0, 0));
    }

    let mut peer = TcpStream::connect(limited.local_addr()).unwrap();
    thread::scope(|scope| {
        let worker = scope.spawn(|| accept(&limited).authenticate());
        read_offer(&mut peer);
        submit_signed_request(&mut peer, &limited);
        assert!(matches!(
            worker.join().unwrap(),
            Err(ControlError::Admission(AdmissionError::RateLimited))
        ));
    });
    assert_eq!(owner.budget.usage(), (0, 0));
    // Per-publication throttling is not a service-wide close.
    authenticated_exchange(&unaffected, &receiver);
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.usage(), (0, 0));
}
