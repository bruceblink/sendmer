use super::*;

#[test]
fn live_control_retains_original_socket_and_leases_until_drop() {
    let p = fixture();
    let s = CandidateOwner::default();
    let r = CandidateOwner::default();
    let pair = synthetic_pair(&p, &s, &r);
    assert_eq!(s.usage(), (1, 0));
    assert_eq!(r.usage(), (1, 0));
    let offered = pair.sender.offer(true).unwrap();
    let receiver = pair.receiver.negotiate(true).unwrap().unwrap();
    let sender = offered.finish().unwrap().unwrap();
    assert_eq!(sender.wire.boundary(), Ok(()));
    assert_eq!(receiver.wire.boundary(), Ok(()));
    s.revoke();
    assert_eq!(sender.wire.check(), Err(ControlError::Revoked));
    assert_eq!(s.usage(), (1, 0));
    drop(sender);
    assert_eq!(s.usage(), (0, 0));
    // TCP FIN observation can lag the local close. Bound this observation,
    // not the original operation or the actual lease ownership.
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match receiver.wire.boundary() {
            Err(ControlError::Closed) => break,
            Ok(()) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            other => panic!("expected peer close: {other:?}"),
        }
    }
    assert_eq!(r.usage(), (1, 0));
    drop(receiver);
    assert_eq!(r.usage(), (0, 0));
}

#[test]
fn live_control_requires_bilateral_opt_in() {
    for a in [false, true] {
        for b in [false, true] {
            if a && b {
                continue;
            }
            let p = fixture();
            let s = CandidateOwner::default();
            let r = CandidateOwner::default();
            let pair = synthetic_pair(&p, &s, &r);
            let offered = pair.sender.offer(a).unwrap();
            assert!(pair.receiver.negotiate(b).unwrap().is_none());
            assert!(offered.finish().unwrap().is_none());
            assert_eq!(s.usage(), (0, 0));
            assert_eq!(r.usage(), (0, 0));
        }
    }
}

#[test]
fn live_control_rejects_wrong_order_and_oversize_before_body() {
    for oversized in [false, true] {
        let p = fixture();
        let s = CandidateOwner::default();
        let r = CandidateOwner::default();
        let ReadyPair {
            sender,
            mut receiver,
        } = synthetic_pair(&p, &s, &r);
        let offered = sender.offer(true).unwrap();
        receiver
            .wire
            .receive::<RECORD_BYTES>(Kind::CapabilityOffer)
            .unwrap();
        let mut bad = if oversized {
            Kind::CapabilityReply.header()
        } else {
            Kind::CapabilityOffer.header()
        };
        if oversized {
            bad[5..].copy_from_slice(&u32::MAX.to_be_bytes());
        }
        // Only the malformed header is sent, not a body.
        receiver.wire.write_raw(&bad).unwrap();
        assert!(matches!(offered.finish(), Err(ControlError::Frame)));
        assert_eq!(s.usage(), (0, 0));
        assert_eq!(r.usage(), (1, 0));
        drop(receiver);
        assert_eq!(r.usage(), (0, 0));
    }
}

#[test]
fn live_control_rejects_tampered_signed_reply() {
    let p = fixture();
    let s = CandidateOwner::default();
    let r = CandidateOwner::default();
    let ReadyPair {
        sender,
        mut receiver,
    } = synthetic_pair(&p, &s, &r);
    let offered = sender.offer(true).unwrap();
    let offer = receiver
        .wire
        .receive::<RECORD_BYTES>(Kind::CapabilityOffer)
        .unwrap();
    let (mut reply, _) = receiver.delivery.respond(true, &offer).unwrap();
    reply[66] ^= 1;
    receiver.wire.send(Kind::CapabilityReply, &reply).unwrap();
    assert!(matches!(
        offered.finish(),
        Err(ControlError::Admission(
            crate::invitation::admission::AdmissionError::Crypto(Error::Identity)
        ))
    ));
    assert_eq!(s.usage(), (0, 0));
    drop(receiver.wire);
    assert_eq!(r.usage(), (0, 0));
}

#[test]
fn live_control_partial_reply_does_not_extend_deadline() {
    let p = fixture();
    let s = CandidateOwner::default();
    let r = CandidateOwner::default();
    let ReadyPair {
        sender,
        mut receiver,
    } = synthetic_pair(&p, &s, &r);
    let mut offered = sender.offer(true).unwrap();
    receiver
        .wire
        .receive::<RECORD_BYTES>(Kind::CapabilityOffer)
        .unwrap();
    receiver
        .wire
        .write_raw(&Kind::CapabilityReply.header()[..4])
        .unwrap();
    offered
        .wire
        .tighten(Instant::now() + Duration::from_millis(250));
    // Authenticated() must not reset a tightened absolute deadline.
    offered.wire.authenticated().unwrap();
    assert!(matches!(offered.finish(), Err(ControlError::Timeout)));
    assert_eq!(s.usage(), (0, 0));
    assert_eq!(r.usage(), (1, 0));
    drop(receiver);
    assert_eq!(r.usage(), (0, 0));
}

#[test]
fn live_control_closed_owner_and_peer_disconnect_fail_closed() {
    for local_close in [false, true] {
        let p = fixture();
        let s = CandidateOwner::default();
        let r = CandidateOwner::default();
        let ReadyPair {
            sender,
            mut receiver,
        } = synthetic_pair(&p, &s, &r);
        let offered = sender.offer(true).unwrap();
        receiver
            .wire
            .receive::<RECORD_BYTES>(Kind::CapabilityOffer)
            .unwrap();
        if local_close {
            s.close();
            assert_eq!(s.usage(), (1, 0));
            assert!(matches!(offered.finish(), Err(ControlError::Closed)));
            assert_eq!(r.usage(), (1, 0));
            drop(receiver);
        } else {
            drop(receiver);
            assert!(matches!(offered.finish(), Err(ControlError::Closed)));
        }
        assert_eq!(s.usage(), (0, 0));
        assert_eq!(r.usage(), (0, 0));
    }
}

#[cfg(feature = "invitation")]
#[tokio::test]
async fn live_control_transmits_real_tm1_ticket_before_capability() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("directory");
    std::fs::create_dir_all(source.join("empty")).unwrap();
    std::fs::write(source.join("one.bin"), b"one").unwrap();
    std::fs::write(source.join("two.bin"), b"two").unwrap();
    let handle = sendmer::send_handle(
        source,
        sendmer::SendOptions {
            relay_mode: sendmer::RelayModeOption::Disabled,
            manifest_mode: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let prepared = handle.manifest_summary().unwrap();
    let summary = DirectorySummary {
        entry_count: prepared.entry_count,
        file_count: prepared.file_count,
        total_size_bytes: prepared.total_size_bytes,
        manifest_bytes: prepared.manifest_bytes,
        manifest_digest: prepared.manifest_digest,
        payload_root_digest: *handle.hash().as_bytes(),
    };
    let ticket = zeroize::Zeroizing::new(handle.ticket().to_string());
    let p = fixture();
    let s = CandidateOwner::default();
    let r = CandidateOwner::default();
    let pair = delivered_pair(&p, &s, &r, summary, ticket.as_bytes(), |bytes| {
        let text = std::str::from_utf8(bytes).map_err(|_| Error::PayloadSize)?;
        sendmer::ticket_root_hash(text).map_err(|_| Error::PayloadSize)
    });
    let offered = pair.sender.offer(true).unwrap();
    let receiver = pair.receiver.negotiate(true).unwrap().unwrap();
    let sender = offered.finish().unwrap().unwrap();
    assert_eq!(sender.wire.boundary(), Ok(()));
    assert_eq!(receiver.wire.boundary(), Ok(()));
    drop(sender);
    drop(receiver);
    assert_eq!(s.usage(), (0, 0));
    assert_eq!(r.usage(), (0, 0));
    handle.cancel().await.unwrap();
}
