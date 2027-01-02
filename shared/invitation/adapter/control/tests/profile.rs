use super::*;

#[test]
fn directory_profile_connect_requires_matching_local_selection_before_ksf() {
    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = sender
        .listen_for_profile(
            SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            60_000,
            BootstrapProfile::DirectoryV1,
        )
        .unwrap();
    assert_eq!(published.offer().profile(), BootstrapProfile::DirectoryV1);

    thread::scope(|scope| {
        let worker = scope.spawn(|| accept(&published).authenticate());
        let result = receiver.connect(
            published.local_addr(),
            &published.offer().fingerprint(),
            published.short_code(),
        );
        assert!(matches!(result, Err(ControlError::Frame)));
        assert!(matches!(worker.join().unwrap(), Err(ControlError::Closed)));
    });
    assert!(published.poll().unwrap().is_none());

    assert_eq!(sender.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.usage(), (0, 0));
}

#[test]
fn directory_profile_schema_mismatch_rejects_real_offer_before_ksf_without_retry() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let now_ms = wall_ms().unwrap();
    let published = crate::invitation::bootstrap::PublishedOffer::new_for_profile(
        now_ms,
        60_000,
        address.port(),
        BootstrapProfile::DirectoryV1,
    )
    .unwrap();
    let pin = published.offer().fingerprint();
    let code = ShortCode::generate().unwrap();
    let mut offer = published.offer().encode();
    let profile_start = OFFER_BYTES - (5 + 16 + 8 + 32 + 2 + 37);
    offer[profile_start..profile_start + 5].copy_from_slice(&[0, 2, 0, 1, 1]);

    thread::scope(|scope| {
        let client = scope.spawn(|| {
            receiver.connect_for_profile(address, &pin, &code, BootstrapProfile::DirectoryV1)
        });
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .write_all(
                &Kind::Offer
                    .header_for_profile(BootstrapProfile::DirectoryV1)
                    .unwrap(),
            )
            .unwrap();
        socket.write_all(&offer).unwrap();
        assert!(matches!(
            client.join().unwrap(),
            Err(ControlError::Admission(AdmissionError::Crypto(
                Error::Offer
            )))
        ));
        listener.set_nonblocking(true).unwrap();
        assert!(matches!(
            listener.accept(),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock
        ));
    });

    assert_eq!(receiver.budget.usage(), (0, 0));
}

#[test]
fn directory_profile_real_pake_fails_closed_before_control_entry() {
    let offer_header = Kind::Offer
        .header_for_profile(BootstrapProfile::DirectoryV1)
        .unwrap();
    assert_eq!(offer_header, [0x53, 0x4d, 0x49, 0x35, 13, 0, 0, 0, 128]);
    let hello_header = Kind::Hello
        .header_for_profile(BootstrapProfile::DirectoryV1)
        .unwrap();
    assert_eq!(hello_header, [0x53, 0x4d, 0x49, 0x35, 14, 0, 0, 0, 80]);
    assert!(
        Kind::Summary
            .header_for_profile(BootstrapProfile::DirectoryV1)
            .is_none()
    );
    #[cfg(feature = "invitation")]
    assert!(
        Kind::ResumeRequest
            .header_for_profile(BootstrapProfile::DirectoryV1)
            .is_none()
    );

    let sender = ControlOwner::new().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let published = sender
        .listen_for_profile(
            SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            60_000,
            BootstrapProfile::DirectoryV1,
        )
        .unwrap();
    let pin = published.offer().fingerprint();
    let code = published.short_code();

    thread::scope(|scope| {
        let server = scope.spawn(|| {
            assert!(matches!(
                accept(&published).authenticate(),
                Err(ControlError::State)
            ));
        });
        let client = scope.spawn(|| {
            assert!(matches!(
                receiver.connect_for_profile(
                    published.local_addr(),
                    &pin,
                    code,
                    BootstrapProfile::DirectoryV1,
                ),
                Err(ControlError::State)
            ));
        });
        server.join().unwrap();
        client.join().unwrap();
    });

    assert_eq!(sender.budget.usage(), (0, 0));
    assert_eq!(receiver.budget.usage(), (0, 0));
}

#[test]
fn directory_profile_expired_offer_rejects_before_ksf_without_retry() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let receiver = ControlOwner::new().unwrap();
    let expired_at_ms = wall_ms().unwrap().saturating_sub(60_000);
    let published = crate::invitation::bootstrap::PublishedOffer::new_for_profile(
        expired_at_ms,
        1_000,
        address.port(),
        BootstrapProfile::DirectoryV1,
    )
    .unwrap();
    let pin = published.offer().fingerprint();
    let code = ShortCode::generate().unwrap();
    let offer = published.offer().encode();

    thread::scope(|scope| {
        let client = scope.spawn(|| {
            receiver.connect_for_profile(address, &pin, &code, BootstrapProfile::DirectoryV1)
        });
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .write_all(
                &Kind::Offer
                    .header_for_profile(BootstrapProfile::DirectoryV1)
                    .unwrap(),
            )
            .unwrap();
        socket.write_all(&offer).unwrap();
        assert!(matches!(client.join().unwrap(), Err(ControlError::Timeout)));
        listener.set_nonblocking(true).unwrap();
        assert!(matches!(
            listener.accept(),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock
        ));
    });

    assert_eq!(receiver.budget.usage(), (0, 0));
}

#[test]
fn directory_profile_revocation_interrupts_pake_before_ready_and_releases_resources() {
    let owner = ControlOwner::new().unwrap();
    let published = owner
        .listen_for_profile(
            SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            60_000,
            BootstrapProfile::DirectoryV1,
        )
        .unwrap();
    let mut peer = TcpStream::connect(published.local_addr()).unwrap();

    thread::scope(|scope| {
        let server = scope.spawn(|| accept(&published).authenticate());
        peer.set_read_timeout(Some(TEST_WINDOW)).unwrap();
        let mut offer = [0; 9 + OFFER_BYTES];
        peer.read_exact(&mut offer).unwrap();
        assert_eq!(
            &offer[..9],
            &Kind::Offer
                .header_for_profile(BootstrapProfile::DirectoryV1)
                .unwrap()
        );
        let now = wall_ms().unwrap();
        let attempt = PinnedOffer::parse_for_profile(
            BootstrapProfile::DirectoryV1,
            &published.offer().encode(),
            &published.offer().fingerprint(),
            now,
        )
        .unwrap()
        .begin(now)
        .unwrap();
        let (request, _) = attempt.start_confirmation(published.short_code()).unwrap();
        peer.write_all(
            &Kind::Hello
                .header_for_profile(BootstrapProfile::DirectoryV1)
                .unwrap(),
        )
        .unwrap();
        peer.write_all(&request.hello).unwrap();
        peer.write_all(
            &Kind::ReceiverShare
                .header_for_profile(BootstrapProfile::DirectoryV1)
                .unwrap(),
        )
        .unwrap();
        peer.write_all(&share_frame(&request.share, &request.signature))
            .unwrap();
        let mut response = [0; 9 + 129];
        peer.read_exact(&mut response).unwrap();
        assert_eq!(
            &response[..9],
            &Kind::SenderShare
                .header_for_profile(BootstrapProfile::DirectoryV1)
                .unwrap()
        );
        assert_eq!(owner.budget.usage(), (1, 1));

        published.revoke().unwrap();
        assert!(matches!(server.join().unwrap(), Err(ControlError::Revoked)));
        assert!(matches!(published.poll(), Err(ControlError::Revoked)));
    });

    assert_eq!(owner.budget.usage(), (0, 0));
}

#[test]
fn directory_profile_rejects_legacy_offer_and_legacy_hello_before_ksf() {
    // A local DirectoryV1 choice cannot parse a Legacy Offer or change magic.
    let legacy_sender = ControlOwner::new().unwrap();
    let directory_receiver = ControlOwner::new().unwrap();
    let legacy_publication = listen(&legacy_sender);
    thread::scope(|scope| {
        let server = scope.spawn(|| accept(&legacy_publication).authenticate());
        let result = directory_receiver.connect_for_profile(
            legacy_publication.local_addr(),
            &legacy_publication.offer().fingerprint(),
            legacy_publication.short_code(),
            BootstrapProfile::DirectoryV1,
        );
        assert!(matches!(result, Err(ControlError::Frame)));
        assert!(matches!(server.join().unwrap(), Err(ControlError::Closed)));
    });
    assert_eq!(legacy_sender.budget.usage(), (0, 0));
    assert_eq!(directory_receiver.budget.usage(), (0, 0));

    // The DirectoryV1 sender also rejects a Legacy Hello header at the
    // exact header boundary, before receiving a body or acquiring KSF.
    let directory_sender = ControlOwner::new().unwrap();
    let directory_publication = directory_sender
        .listen_for_profile(
            SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            60_000,
            BootstrapProfile::DirectoryV1,
        )
        .unwrap();
    let mut peer = TcpStream::connect(directory_publication.local_addr()).unwrap();
    thread::scope(|scope| {
        let server = scope.spawn(|| accept(&directory_publication).authenticate());
        peer.set_read_timeout(Some(TEST_WINDOW)).unwrap();
        let mut offer = [0; 9 + OFFER_BYTES];
        peer.read_exact(&mut offer).unwrap();
        assert_eq!(
            &offer[..9],
            &Kind::Offer
                .header_for_profile(BootstrapProfile::DirectoryV1)
                .unwrap()
        );
        peer.write_all(&Kind::Hello.header()).unwrap();
        assert!(matches!(server.join().unwrap(), Err(ControlError::Frame)));
    });
    assert_eq!(directory_sender.budget.usage(), (0, 0));
}

#[test]
fn directory_profile_interrupted_offer_closes_without_retry_or_resource_leak() {
    let profile = BootstrapProfile::DirectoryV1;
    let receiver = ControlOwner::new().unwrap();
    let header = Kind::Offer.header_for_profile(profile).unwrap();
    for received in [
        header.len() - 1,
        header.len(),
        header.len() + OFFER_BYTES - 1,
    ] {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let published = crate::invitation::bootstrap::PublishedOffer::new_for_profile(
            wall_ms().unwrap(),
            60_000,
            address.port(),
            profile,
        )
        .unwrap();
        let pin = published.offer().fingerprint();
        let code = ShortCode::generate().unwrap();
        let mut frame = header.to_vec();
        frame.extend_from_slice(&published.offer().encode());

        thread::scope(|scope| {
            let client =
                scope.spawn(|| receiver.connect_for_profile(address, &pin, &code, profile));
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(TEST_WINDOW)).unwrap();
            socket.write_all(&frame[..received]).unwrap();
            socket.shutdown(std::net::Shutdown::Write).unwrap();
            assert!(matches!(client.join().unwrap(), Err(ControlError::Closed)));
            // A partial offer cannot start an exchange or trigger a second connection.
            assert_eq!(socket.read(&mut [0; 1]).unwrap(), 0);
            listener.set_nonblocking(true).unwrap();
            assert!(matches!(
                listener.accept(),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock
            ));
        });
        assert_eq!(receiver.budget.usage(), (0, 0));
    }
}
