use super::*;
use crate::invitation::admission::{AdmissionOwner, PublishedInvitation};
use crate::invitation::bootstrap::PinnedOffer;

const SUMMARY: FileSummary = FileSummary {
    size: 128 * 1024 + 13,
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

pub(super) fn authenticate<'a>(
    p: &'a PublishedInvitation<'_>,
) -> (Authenticated<'a>, ReceiverAuthenticated) {
    let receiver = PinnedOffer::parse(&p.offer().encode(), &p.offer().fingerprint(), 0)
        .unwrap()
        .begin(0)
        .unwrap();
    let (request, handshake) = receiver.start_confirmation(p.short_code()).unwrap();
    let admitted = p
        .admit(&request.hello, &request.share, &request.signature)
        .unwrap();
    let (pb, signature, mac) = admitted.start().unwrap();
    let (ca, awaiting) = handshake.finish(&pb, &signature).unwrap();
    let (cb, awaiting_ready) = mac.confirm(&ca).unwrap();
    let (ready, receiver) = awaiting.confirm(&cb).unwrap();
    let sender = awaiting_ready.verify(&ready).unwrap();
    assert_eq!(
        sender.context().unwrap().bytes(),
        receiver.attempt.context().bytes()
    );
    (sender, receiver)
}

fn confirmation<'a>(
    p: &'a PublishedInvitation<'_>,
) -> (SenderConfirmation<'a>, ReceiverConfirmation) {
    let (sender, receiver) = authenticate(p);
    let (encrypted, sender) = sender.prepare_summary(SUMMARY).unwrap();
    let receiver = receiver.receive_summary(encrypted, SUMMARY.size).unwrap();
    (sender, receiver)
}

fn allow(view: &ConfirmationView) -> Decision {
    assert_eq!(view.summary, SUMMARY);
    Decision::Allow
}

#[test]
fn both_local_decisions_reserve_exactly_one_handoff() {
    let owner = AdmissionOwner::new().unwrap();
    let published = owner.publish(53318).unwrap();
    let (sender, receiver) = confirmation(&published);
    let sender_view = sender.view().unwrap();
    let receiver_view = receiver.view().unwrap();
    assert_eq!(sender_view.invitation_id, receiver_view.invitation_id);
    assert_eq!(sender_view.attempt_id, receiver_view.attempt_id);
    assert_eq!(sender_view.summary, receiver_view.summary);
    assert_eq!(
        receiver_view.peer_fingerprint,
        published.offer().fingerprint()
    );
    assert_ne!(sender_view.peer_fingerprint, receiver_view.peer_fingerprint);
    let (a, sender) = sender
        .decide(|view| {
            assert_eq!(*view, sender_view);
            allow(view)
        })
        .unwrap();
    let sender = sender.unwrap();
    let (b, receiver) = receiver
        .decide(&a, |view| {
            assert_eq!(*view, receiver_view);
            allow(view)
        })
        .unwrap();
    let receiver = receiver.unwrap();
    assert_eq!(receiver.view().unwrap(), receiver_view);
    let authorization = sender.authorize(&b).unwrap();
    assert_eq!(authorization.summary(), SUMMARY);
    assert_eq!(authorization.check_live(), Ok(()));
    // A second reservation or fresh authentication cannot reopen this record.
    let auth = &authorization.confirmation.auth;
    assert_eq!(
        auth.publication
            .owner
            .registry
            .accept(&auth.session, Instant::now()),
        Err(crate::invitation::lifecycle::registry::Error::Lifecycle(
            crate::invitation::lifecycle::Error::Used
        ))
    );
    authorization.abandon().unwrap();
    assert_eq!(published.revoke(), Err(AdmissionError::Used));
}

#[test]
fn sender_rejection_never_invokes_receiver_local_decision() {
    let owner = AdmissionOwner::new().unwrap();
    let published = owner.publish(53318).unwrap();
    let (sender, receiver) = confirmation(&published);
    let (frame, next) = sender.decide(|_| Decision::Reject).unwrap();
    assert_eq!(frame[0], 0);
    assert!(next.is_none());
    assert!(matches!(
        receiver.decide(&frame, |_| panic!(
            "rejected sender cannot request user decision"
        )),
        Err(AdmissionError::Rejected)
    ));
    assert_eq!(published.revoke(), Err(AdmissionError::Revoked));
}

#[test]
fn receiver_rejection_consumes_original_invitation() {
    let owner = AdmissionOwner::new().unwrap();
    let published = owner.publish(53318).unwrap();
    let (sender, receiver) = confirmation(&published);
    let (a, next) = sender.decide(allow).unwrap();
    let (b, receiver) = receiver.decide(&a, |_| Decision::Reject).unwrap();
    assert_eq!(b[0], 0);
    assert!(receiver.is_none());
    assert!(matches!(
        next.unwrap().authorize(&b),
        Err(AdmissionError::Rejected)
    ));
    assert_eq!(published.revoke(), Err(AdmissionError::Revoked));
}

#[test]
fn malformed_summary_and_receiver_local_limit_are_fail_closed() {
    for change in [0, 1, 2] {
        let owner = AdmissionOwner::new().unwrap();
        let published = owner.publish(53318).unwrap();
        let (sender, receiver) = authenticate(&published);
        let (mut sealed, sender) = sender.prepare_summary(SUMMARY).unwrap();
        let max = if change == 1 {
            SUMMARY.size - 1
        } else {
            SUMMARY.size
        };
        if change == 0 {
            sealed.ciphertext[0] ^= 1;
        }
        if change == 2 {
            sealed.ciphertext.push(0);
        }
        let expected = if change == 0 {
            Error::Ciphertext
        } else {
            Error::Summary
        };
        assert!(
            matches!(receiver.receive_summary(sealed, max), Err(AdmissionError::Crypto(error)) if error == expected)
        );
        drop(sender);
        assert_eq!(published.revoke(), Err(AdmissionError::Revoked));
    }
    let mut bytes = SUMMARY.encode();
    assert_eq!(FileSummary::decode(&bytes, SUMMARY.size), Ok(SUMMARY));
    for index in [0, 1, 9] {
        bytes[index] ^= 1;
        assert_eq!(
            FileSummary::decode(&bytes, SUMMARY.size),
            Err(Error::Summary.into())
        );
        bytes[index] ^= 1;
    }
    assert_eq!(
        FileSummary::decode(&bytes[..49], SUMMARY.size),
        Err(Error::Summary.into())
    );
}

/// 目录摘要的固定格式和每项本地配额都必须在确认前校验。
#[test]
fn directory_summary_encoding_and_limits_fail_closed() {
    let bytes = DIRECTORY.encode();
    assert_eq!(bytes.len(), DIRECTORY_SUMMARY_BYTES);
    assert_eq!(
        DirectorySummary::decode(&bytes, 3, 2, 100, 50),
        Ok(DIRECTORY)
    );
    assert_eq!(
        DirectorySummary::decode(&bytes[..DIRECTORY_SUMMARY_BYTES - 1], 3, 2, 100, 50),
        Err(Error::Summary.into())
    );
    for limits in [
        (2, 2, 100, 50),
        (3, 1, 100, 50),
        (3, 2, 99, 50),
        (3, 2, 100, 49),
    ] {
        assert_eq!(
            DirectorySummary::decode(&bytes, limits.0, limits.1, limits.2, limits.3),
            Err(Error::Summary.into())
        );
    }
    let mut malformed = bytes;
    malformed[11..19].copy_from_slice(&4_u64.to_be_bytes());
    assert_eq!(
        DirectorySummary::decode(&malformed, 3, 4, 100, 50),
        Err(Error::Summary.into())
    );
    malformed[..3].copy_from_slice(&[1, 1, 3]);
    assert_eq!(
        DirectorySummary::decode(&malformed, 3, 2, 100, 50),
        Err(Error::Summary.into())
    );
}

#[test]
fn tampered_sender_approval_never_reaches_local_callback() {
    let owner = AdmissionOwner::new().unwrap();
    let published = owner.publish(53318).unwrap();
    let (sender, receiver) = confirmation(&published);
    let (mut a, next) = sender.decide(allow).unwrap();
    a[1] ^= 1;
    assert!(matches!(
        receiver.decide(&a, |_| panic!("unauthenticated sender approval")),
        Err(AdmissionError::Crypto(Error::Identity))
    ));
    drop(next);
    assert_eq!(published.revoke(), Err(AdmissionError::Revoked));
}

#[test]
fn cross_session_receiver_approval_cannot_authorize_another_invitation() {
    let owner = AdmissionOwner::new().unwrap();
    let a = owner.publish(53318).unwrap();
    let b = owner.publish(53319).unwrap();
    let (sender_a, receiver_a) = confirmation(&a);
    let (sender_b, _) = confirmation(&b);
    let (approval_a, sender_a) = sender_a.decide(allow).unwrap();
    let (_, sender_b) = sender_b.decide(allow).unwrap();
    let (response_a, _) = receiver_a.decide(&approval_a, allow).unwrap();
    assert!(matches!(
        sender_b.unwrap().authorize(&response_a),
        Err(AdmissionError::Crypto(Error::Identity))
    ));
    assert_eq!(b.revoke(), Err(AdmissionError::Revoked));
    let auth = sender_a.unwrap().authorize(&response_a).unwrap();
    drop(auth);
    assert_eq!(a.revoke(), Err(AdmissionError::Used));
}

#[test]
fn revoke_or_expire_during_local_decision_cannot_authorize() {
    for expire in [false, true] {
        let owner = AdmissionOwner::new().unwrap();
        let now = Instant::now();
        let p = owner.publish(53318).unwrap();
        let (sender, _receiver) = confirmation(&p);
        let expected = if expire {
            AdmissionError::Expired
        } else {
            AdmissionError::Revoked
        };
        let result = sender.decide(|_| {
            if expire {
                let deadline =
                    now + crate::invitation::lifecycle::DEFAULT_TTL + Duration::from_secs(1);
                let error = p
                    .owner
                    .registry
                    .revoke_owned(&p.publication, deadline)
                    .unwrap_err();
                assert_eq!(AdmissionError::from(error), AdmissionError::Expired);
            } else {
                p.revoke().unwrap();
            }
            Decision::Allow
        });
        assert!(matches!(result, Err(error) if error == expected));
    }
}

#[test]
fn receiver_approval_after_authoritative_expiry_is_rejected() {
    let owner = AdmissionOwner::new().unwrap();
    let now = Instant::now();
    let p = owner.publish(53318).unwrap();
    let (sender, receiver) = confirmation(&p);
    let (a, sender) = sender.decide(allow).unwrap();
    let (b, _) = receiver.decide(&a, allow).unwrap();
    let deadline = now + crate::invitation::lifecycle::DEFAULT_TTL + Duration::from_secs(1);
    assert_eq!(
        p.owner.registry.revoke_owned(&p.publication, deadline),
        Err(crate::invitation::lifecycle::registry::Error::Lifecycle(
            crate::invitation::lifecycle::Error::Expired
        ))
    );
    assert!(matches!(
        sender.unwrap().authorize(&b),
        Err(AdmissionError::Expired)
    ));
}

#[test]
fn revoked_reservation_cannot_be_used_or_reopened() {
    let owner = AdmissionOwner::new().unwrap();
    let p = owner.publish(53318).unwrap();
    let (sender, receiver) = confirmation(&p);
    let (a, sender) = sender.decide(allow).unwrap();
    let (b, _) = receiver.decide(&a, allow).unwrap();
    let authorization = sender.unwrap().authorize(&b).unwrap();
    p.revoke().unwrap();
    assert_eq!(authorization.check_live(), Err(AdmissionError::Revoked));
    assert_eq!(authorization.abandon(), Err(AdmissionError::Revoked));
    assert_eq!(p.revoke(), Err(AdmissionError::Revoked));
}

#[cfg(feature = "invitation")]
fn signed_delivery<'a>(
    p: &'a PublishedInvitation<'_>,
) -> (delivery::SenderDelivery<'a>, delivery::OpenedTicket) {
    let (sender, receiver) = confirmation(p);
    let (approval, sender) = sender.decide(allow).unwrap();
    let (remote, receiver) = receiver.decide(&approval, allow).unwrap();
    let sender = sender.unwrap().authorize(&remote).unwrap();
    let (envelope, delivery) = sender.seal_ticket(b"synthetic bound ticket").unwrap();
    let opened = receiver.unwrap().open_ticket(envelope).unwrap();
    (delivery, opened)
}

#[cfg(feature = "invitation")]
#[test]
fn resume_grant_binds_original_proofs_and_is_consumed_once() {
    let owner = AdmissionOwner::new().unwrap();
    let published = owner.publish(53318).unwrap();
    let (sender, receiver) = signed_delivery(&published);
    let request = receiver.resume_request().unwrap();
    let mut forged = request;
    forged[0] ^= 1;
    let identity = AdmissionError::Crypto(Error::Identity);
    assert_eq!(sender.grant_resume(&forged), Err(identity));
    let other = owner.publish(53319).unwrap();
    let (_other_sender, other_receiver) = signed_delivery(&other);
    assert_eq!(
        sender.grant_resume(&other_receiver.resume_request().unwrap()),
        Err(identity)
    );
    let grant = sender.grant_resume(&request).unwrap();
    receiver.verify_resume_grant(&request, &grant).unwrap();
    assert_eq!(receiver.verify_resume_grant(&forged, &grant), Err(identity));
    assert_eq!(
        receiver.verify_resume_grant(&request, &request),
        Err(identity)
    );
    assert_eq!(
        other_receiver.verify_resume_grant(&request, &grant),
        Err(identity)
    );
    assert_eq!(sender.grant_resume(&request), Err(AdmissionError::Used));
    assert_eq!(sender.check_live(), Ok(()));
    sender.complete(&receiver.receipt().unwrap()).unwrap();
    assert_eq!(published.revoke(), Err(AdmissionError::Used));
}

#[cfg(feature = "invitation")]
#[test]
fn resume_grant_and_receipt_cannot_resurrect_revoked_authorization() {
    let owner = AdmissionOwner::new().unwrap();
    let before = owner.publish(53318).unwrap();
    let (sender, receiver) = signed_delivery(&before);
    let request = receiver.resume_request().unwrap();
    before.revoke().unwrap();
    assert_eq!(sender.grant_resume(&request), Err(AdmissionError::Revoked));
    assert_eq!(
        sender.complete(&receiver.receipt().unwrap()),
        Err(AdmissionError::Revoked)
    );

    let after = owner.publish(53319).unwrap();
    let (sender, receiver) = signed_delivery(&after);
    let request = receiver.resume_request().unwrap();
    let grant = sender.grant_resume(&request).unwrap();
    receiver.verify_resume_grant(&request, &grant).unwrap();
    after.revoke().unwrap();
    assert_eq!(sender.grant_resume(&request), Err(AdmissionError::Revoked));
    assert_eq!(
        sender.complete(&receiver.receipt().unwrap()),
        Err(AdmissionError::Revoked)
    );
}
