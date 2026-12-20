use super::*;
use crate::invitation::admission::consent::{DirectoryConfirmationView, DirectorySummary};
use crate::invitation::bootstrap::BootstrapProfile;
use std::io::{Read, Write};
use std::net::Ipv4Addr;
use std::sync::mpsc;
use std::thread;

const SUMMARY: FileSummary = FileSummary {
    size: 131_085,
    root_hash: [42; 32],
};
const DIRECTORY: DirectorySummary = DirectorySummary {
    entry_count: 3,
    file_count: 2,
    total_size_bytes: 100,
    manifest_bytes: 50,
    manifest_digest: [7; 32],
    payload_root_digest: [8; 32],
};
const TEST_WINDOW: Duration = Duration::from_secs(30);

fn listen(owner: &ControlOwner) -> PublishedControl<'_> {
    owner
        .listen(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), 60_000)
        .unwrap()
}

fn accept<'a>(published: &'a PublishedControl<'_>) -> Incoming<'a> {
    let deadline = Instant::now() + TEST_WINDOW;
    loop {
        assert!(Instant::now() < deadline, "accept deadline");
        if let Some(incoming) = published.poll().unwrap() {
            return incoming;
        }
        thread::sleep(Duration::from_millis(1));
    }
}

fn allow(view: &ConfirmationView) -> Decision {
    assert_eq!(view.summary, SUMMARY);
    Decision::Allow
}

fn allow_directory(view: &DirectoryConfirmationView) -> Decision {
    assert_eq!(view.summary, DIRECTORY);
    Decision::Allow
}

#[test]
fn real_tcp_authentication_and_consent_retain_original_connections() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
    let pin = published.offer().fingerprint();
    let (done_tx, done_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    thread::scope(|scope| {
        let receiver = &receiver;
        let published = &published;
        let worker = scope.spawn(move || {
            let auth = receiver
                .connect(published.local_addr(), &pin, published.short_code())
                .unwrap();
            assert_eq!(receiver.budget.usage(), (1, 0));
            let reservation = auth.confirm(SUMMARY.size, allow).unwrap();
            done_tx.send(reservation.view().unwrap()).unwrap();
            release_rx.recv_timeout(TEST_WINDOW).unwrap();
            drop(reservation);
        });
        let incoming = accept(published);
        assert_eq!(sender.budget.usage(), (1, 0));
        let auth = incoming.authenticate().unwrap();
        assert_eq!(sender.budget.usage(), (1, 0));
        let reservation = auth.confirm(SUMMARY, allow).unwrap();
        let view = done_rx.recv_timeout(TEST_WINDOW).unwrap();
        assert_eq!(view.summary, reservation.summary());
        assert_eq!(view.peer_fingerprint, pin);
        assert_eq!(reservation.check_live(), Ok(()));
        assert_eq!(sender.budget.usage(), (1, 0));
        published.revoke().unwrap();
        assert_eq!(reservation.check_live(), Err(ControlError::Revoked));
        assert_eq!(sender.budget.usage(), (1, 0));
        release_tx.send(()).unwrap();
        worker.join().unwrap();
        drop(reservation);
    });
    assert_eq!(sender.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.usage(), (0, 0));
    assert!(matches!(published.poll(), Err(ControlError::Revoked)));
}

#[test]
fn directory_tcp_confirmation_binds_fixed_summary_and_both_approvals() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
    let pin = published.offer().fingerprint();
    let (done_tx, done_rx) = mpsc::channel();
    thread::scope(|scope| {
        let receiver = &receiver;
        let published = &published;
        let worker = scope.spawn(move || {
            let auth = receiver
                .connect(published.local_addr(), &pin, published.short_code())
                .unwrap();
            let reservation = auth
                .confirm_directory(3, 2, 100, 50, allow_directory)
                .unwrap();
            done_tx.send(reservation.view().unwrap()).unwrap();
            reservation
        });
        let reservation = accept(published)
            .authenticate()
            .unwrap()
            .confirm_directory(DIRECTORY, allow_directory)
            .unwrap();
        let view = done_rx.recv_timeout(TEST_WINDOW).unwrap();
        assert_eq!(view.summary, reservation.summary());
        assert_eq!(reservation.check_live(), Ok(()));
        drop(reservation);
        drop(worker.join().unwrap());
    });
    assert_eq!(sender.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.usage(), (0, 0));
}

#[test]
fn late_revoke_of_consumed_authorization_does_not_signal_worker_stop() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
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
        let reservation = accept(&published)
            .authenticate()
            .unwrap()
            .confirm(SUMMARY, allow)
            .unwrap();
        let receiver_reservation = peer.join().unwrap();
        // Consume the accepted reservation with the actual Registry transition.
        // Keep the wire alive to observe whether a late revoke signals it.
        let SenderReservation {
            authorization,
            wire,
        } = reservation;
        authorization.abandon().unwrap();
        assert_eq!(
            published.revoke(),
            Err(ControlError::Admission(AdmissionError::Used))
        );
        assert!(!published.stopped.load(Ordering::Acquire));
        assert_eq!(wire.check(), Ok(()));
        assert_eq!(sender.budget.usage(), (1, 0));
        drop(wire);
        drop(receiver_reservation);
    });
    assert_eq!(sender.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.usage(), (0, 0));
}

#[test]
fn wrong_pin_never_starts_receiver_ksf_or_authenticates_sender() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
    let mut pin = published.offer().fingerprint();
    pin[0] ^= 1;
    thread::scope(|scope| {
        let worker =
            scope.spawn(|| receiver.connect(published.local_addr(), &pin, published.short_code()));
        let incoming = accept(&published);
        assert!(matches!(incoming.authenticate(), Err(ControlError::Closed)));
        assert!(matches!(
            worker.join().unwrap(),
            Err(ControlError::Admission(AdmissionError::Crypto(
                Error::Identity
            )))
        ));
    });
    assert_eq!(sender.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.usage(), (0, 0));
}

#[test]
fn wrong_code_fails_real_tcp_authentication_and_releases_both_budgets() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
    let pin = published.offer().fingerprint();
    let wrong = ShortCode::parse("abacus abacus abacus abacus abacus abacus").unwrap();
    // Avoid a probabilistic assertion if the random code happens to match.
    let wrong = if wrong.expose() == published.short_code().expose() {
        ShortCode::parse("zoom zoom zoom zoom zoom zoom").unwrap()
    } else {
        wrong
    };
    thread::scope(|scope| {
        let worker = scope.spawn(|| receiver.connect(published.local_addr(), &pin, &wrong));
        let result = accept(&published).authenticate();
        assert!(matches!(
            result,
            Err(ControlError::Admission(AdmissionError::Crypto(
                Error::Confirmation
            )))
        ));
        assert!(matches!(worker.join().unwrap(), Err(ControlError::Closed)));
    });
    assert_eq!(sender.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.usage(), (0, 0));
}

#[test]
fn either_local_rejection_never_returns_a_reservation() {
    for sender_rejects in [false, true] {
        let sender = ControlOwner::new().unwrap();
        let receiver = ControlOwner::new().unwrap();
        let published = listen(&sender);
        let pin = published.offer().fingerprint();
        thread::scope(|scope| {
            let worker = scope.spawn(|| {
                receiver
                    .connect(published.local_addr(), &pin, published.short_code())
                    .unwrap()
                    .confirm(SUMMARY.size, |_| {
                        assert!(!sender_rejects, "sender rejection must not invoke receiver");
                        Decision::Reject
                    })
            });
            let result = accept(&published)
                .authenticate()
                .unwrap()
                .confirm(SUMMARY, |_| {
                    if sender_rejects {
                        Decision::Reject
                    } else {
                        Decision::Allow
                    }
                });
            assert!(matches!(
                result,
                Err(ControlError::Admission(AdmissionError::Rejected))
            ));
            assert!(matches!(
                worker.join().unwrap(),
                Err(ControlError::Admission(AdmissionError::Rejected))
            ));
        });
        assert_eq!(sender.budget.usage(), (0, 0));
        assert_eq!(receiver.budget.usage(), (0, 0));
    }
}

#[test]
fn connection_capacity_is_shared_across_publications_and_not_released_by_revoke() {
    let owner = ControlOwner::new().unwrap();
    let a = listen(&owner);
    let b = listen(&owner);
    let mut peers = Vec::new();
    let mut connections = Vec::new();
    for _ in 0..MAX_CONNECTIONS {
        peers.push(TcpStream::connect(a.local_addr()).unwrap());
        connections.push(accept(&a));
    }
    let waiting = TcpStream::connect(b.local_addr()).unwrap();
    assert!(matches!(b.poll(), Err(ControlError::Capacity)));
    assert!(matches!(
        owner.connect(b.local_addr(), &b.offer().fingerprint(), b.short_code()),
        Err(ControlError::Capacity)
    ));
    a.revoke().unwrap();
    assert_eq!(owner.budget.usage(), (MAX_CONNECTIONS, 0));
    assert!(matches!(b.poll(), Err(ControlError::Capacity)));
    assert!(matches!(
        connections.pop().unwrap().authenticate(),
        Err(ControlError::Revoked)
    ));
    let admitted = accept(&b);
    assert_eq!(owner.budget.usage(), (MAX_CONNECTIONS, 0));
    owner.close().unwrap();
    assert!(matches!(b.poll(), Err(ControlError::Closed)));
    assert_eq!(owner.budget.usage(), (MAX_CONNECTIONS, 0));
    drop(admitted);
    drop(connections);
    drop(waiting);
    drop(peers);
    assert_eq!(owner.budget.usage(), (0, 0));
}

#[test]
fn shared_ksf_budget_remains_owned_after_close() {
    let owner = ControlOwner::new().unwrap();
    assert_eq!(MAX_KSF_WORK, 2);
    let a = owner.budget.acquire(Resource::Ksf).unwrap();
    let b = owner.budget.acquire(Resource::Ksf).unwrap();
    assert!(matches!(
        owner.budget.acquire(Resource::Ksf),
        Err(ControlError::Capacity)
    ));
    owner.close().unwrap();
    assert_eq!(owner.budget.usage(), (0, 2));
    assert!(matches!(
        owner.budget.acquire(Resource::Ksf),
        Err(ControlError::Closed)
    ));
    drop(a);
    drop(b);
    assert_eq!(owner.budget.usage(), (0, 0));
}

fn read_offer(socket: &mut TcpStream) {
    socket.set_read_timeout(Some(TEST_WINDOW)).unwrap();
    let mut bytes = [0; 9 + OFFER_BYTES];
    socket.read_exact(&mut bytes).unwrap();
    assert_eq!(&bytes[..9], &Kind::Offer.header());
}

#[test]
fn oversized_or_wrong_order_header_is_rejected_without_body() {
    for oversized in [false, true] {
        let owner = ControlOwner::new().unwrap();
        let published = listen(&owner);
        let mut peer = TcpStream::connect(published.local_addr()).unwrap();
        thread::scope(|scope| {
            let worker = scope.spawn(|| accept(&published).authenticate());
            read_offer(&mut peer);
            let mut header = if oversized {
                Kind::Hello.header()
            } else {
                Kind::Ready.header()
            };
            if oversized {
                header[5..].copy_from_slice(&u32::MAX.to_be_bytes());
            }
            peer.write_all(&header).unwrap();
            assert!(matches!(worker.join().unwrap(), Err(ControlError::Frame)));
        });
        assert_eq!(owner.budget.usage(), (0, 0));
    }
}

#[test]
fn revoke_interrupts_partial_frame_without_releasing_early() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let mut peer = TcpStream::connect(published.local_addr()).unwrap();
    thread::scope(|scope| {
        let worker = scope.spawn(|| accept(&published).authenticate());
        read_offer(&mut peer);
        peer.write_all(&Kind::Hello.header()[..4]).unwrap();
        assert_eq!(owner.budget.usage(), (1, 0));
        published.revoke().unwrap();
        assert!(matches!(worker.join().unwrap(), Err(ControlError::Revoked)));
    });
    assert_eq!(owner.budget.usage(), (0, 0));
}

#[test]
fn partial_frame_cannot_renew_absolute_deadline() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let mut peer = TcpStream::connect(published.local_addr()).unwrap();
    let mut incoming = accept(&published);
    // Private test-only tightening of the real socket's absolute deadline.
    incoming
        .wire
        .tighten(Instant::now() + Duration::from_millis(250));
    peer.write_all(&Kind::Hello.header()[..4]).unwrap();
    assert!(matches!(
        incoming.authenticate(),
        Err(ControlError::Timeout)
    ));
    assert_eq!(owner.budget.usage(), (0, 0));
}

#[test]
fn peer_disconnect_during_pake_releases_actual_sender_ksf() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let pin = published.offer().fingerprint();
    let mut peer = TcpStream::connect(published.local_addr()).unwrap();
    thread::scope(|scope| {
        let worker = scope.spawn(|| accept(&published).authenticate());
        read_offer(&mut peer);
        let now = wall_ms().unwrap();
        let attempt = PinnedOffer::parse(&published.offer().encode(), &pin, now)
            .unwrap()
            .begin(now)
            .unwrap();
        let (request, _) = attempt.start_confirmation(published.short_code()).unwrap();
        peer.write_all(&Kind::Hello.header()).unwrap();
        peer.write_all(&request.hello).unwrap();
        peer.write_all(&Kind::ReceiverShare.header()).unwrap();
        peer.write_all(&share_frame(&request.share, &request.signature))
            .unwrap();
        let mut response = [0; 9 + 129];
        peer.read_exact(&mut response).unwrap();
        assert_eq!(&response[..9], &Kind::SenderShare.header());
        assert_eq!(owner.budget.usage(), (1, 1));
        drop(peer);
        assert!(matches!(worker.join().unwrap(), Err(ControlError::Closed)));
    });
    assert_eq!(owner.budget.usage(), (0, 0));
}

#[test]
fn receiver_ksf_is_held_through_real_request_until_owner_stops() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = listen(&sender);
    let pin = published.offer().fingerprint();
    thread::scope(|scope| {
        let worker =
            scope.spawn(|| receiver.connect(published.local_addr(), &pin, published.short_code()));
        let mut incoming = accept(&published);
        incoming
            .wire
            .write(Kind::Offer, &published.offer().encode())
            .unwrap();
        let hello = incoming.wire.read::<HELLO_BYTES>(Kind::Hello).unwrap();
        let request = incoming.wire.read::<129>(Kind::ReceiverShare).unwrap();
        assert_ne!(hello, [0; HELLO_BYTES]);
        assert_ne!(request, [0; 129]);
        assert_eq!(receiver.budget.usage(), (1, 1));
        let other = receiver.budget.acquire(Resource::Ksf).unwrap();
        assert!(matches!(
            receiver.budget.acquire(Resource::Ksf),
            Err(ControlError::Capacity)
        ));
        receiver.close().unwrap();
        assert!(matches!(worker.join().unwrap(), Err(ControlError::Closed)));
        assert_eq!(receiver.budget.usage(), (0, 1));
        drop(other);
    });
    assert_eq!(receiver.budget.usage(), (0, 0));
}

#[cfg(feature = "invitation")]
#[test]
fn oversized_ticket_envelope_is_rejected_before_body_read() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let mut peer = TcpStream::connect(published.local_addr()).unwrap();
    let mut incoming = accept(&published);
    let mut header = Kind::Hello.header();
    header[4] = 6;
    header[5..].copy_from_slice(&u32::MAX.to_be_bytes());
    peer.write_all(&header).unwrap();
    assert!(matches!(
        incoming.wire.read_envelope(),
        Err(ControlError::Frame)
    ));
}

mod pressure;

#[test]
fn production_smi3_rejects_smi4_magic_on_both_roles() {
    production_smi3_rejects_candidate_magic_on_both_roles(b"SMI4");
}

#[test]
fn production_smi3_rejects_smi5_magic_on_both_roles() {
    production_smi3_rejects_candidate_magic_on_both_roles(b"SMI5");
}

fn production_smi3_rejects_candidate_magic_on_both_roles(magic: &[u8; 4]) {
    // Exact legacy header lengths and kinds; only the magic differs.
    // Do not send a body. Both real legacy roles must reject before KSF
    // acquisition and settle the original connection lease.
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let mut peer = TcpStream::connect(published.local_addr()).unwrap();
    thread::scope(|scope| {
        let worker = scope.spawn(|| accept(&published).authenticate());
        read_offer(&mut peer);
        let mut header = Kind::Hello.header();
        header[..4].copy_from_slice(magic);
        peer.write_all(&header).unwrap();
        assert!(matches!(worker.join().unwrap(), Err(ControlError::Frame)));
    });
    assert_eq!(owner.budget.usage(), (0, 0));

    let receiver = ControlOwner::new().unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let pin = published.offer().fingerprint();
    thread::scope(|scope| {
        let worker = scope.spawn(|| receiver.connect(address, &pin, published.short_code()));
        let (mut socket, _) = listener.accept().unwrap();
        let mut header = Kind::Offer.header();
        header[..4].copy_from_slice(magic);
        socket.write_all(&header).unwrap();
        assert!(matches!(worker.join().unwrap(), Err(ControlError::Frame)));
    });
    assert_eq!(receiver.budget.usage(), (0, 0));
}

#[test]
fn production_smi3_rejects_schema4_offer_before_ksf() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let now_ms = wall_ms().unwrap();
    let offer =
        crate::invitation::bootstrap::production_offer_for_test(now_ms, 60_000, address.port());
    let pin = offer.fingerprint();
    let code = ShortCode::generate().unwrap();

    thread::scope(|scope| {
        let worker = scope.spawn(|| receiver.connect(address, &pin, &code));
        let (mut socket, _) = listener.accept().unwrap();
        let (legacy_kind, body) = (Kind::Offer.header(), offer.encode());
        socket.write_all(&legacy_kind).unwrap();
        socket.write_all(&body).unwrap();
        assert!(matches!(
            worker.join().unwrap(),
            Err(ControlError::Admission(AdmissionError::Crypto(
                Error::Offer
            )))
        ));
    });

    assert_eq!(receiver.budget.usage(), (0, 0));
}

mod profile;
