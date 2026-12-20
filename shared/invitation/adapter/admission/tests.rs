use super::*;
use crate::invitation::bootstrap::{BootstrapProfile, PinnedOffer, ReceiverAttempt};

fn receiver(p: &PublishedInvitation<'_>) -> ReceiverAttempt {
    PinnedOffer::parse_for_profile(
        p.profile(),
        &p.offer().encode(),
        &p.offer().fingerprint(),
        0,
    )
    .unwrap()
    .begin(0)
    .unwrap()
}

fn request<'a>(
    p: &'a PublishedInvitation<'_>,
    r: &ReceiverAttempt,
) -> ([u8; 65], crate::invitation::ReceiverStart, Admitted<'a>) {
    let (pa, state) = r.start_pake(p.short_code()).unwrap();
    let sig = r.sign_share(&pa).unwrap();
    let permit = p.admit(&r.hello(), &pa, &sig).unwrap();
    (pa.try_into().unwrap(), state, permit)
}

#[test]
fn actual_signed_pake_holds_permit_until_verified_ready() {
    let owner = AdmissionOwner::new().unwrap();
    let a = owner.publish(53318).unwrap();
    let b = owner.publish(53319).unwrap();
    let c = owner.publish(53320).unwrap();
    let ra = receiver(&a);
    let rb = receiver(&b);
    let rc = receiver(&c);
    let (pa, receiver_state, admitted) = request(&a, &ra);
    let (_, _, other) = request(&b, &rb);
    let (pc, _) = rc.start_pake(c.short_code()).unwrap();
    let sigc = rc.sign_share(&pc).unwrap();
    assert!(matches!(
        c.admit(&rc.hello(), &pc, &sigc),
        Err(AdmissionError::Capacity)
    ));

    let (pb, signature, pending) = admitted.start().unwrap();
    ra.verify_sender_share(&pa, &pb, &signature).unwrap();
    let receiver = receiver_state.finish(&pb).unwrap();
    let ca = receiver.confirmation().to_vec();
    let (cb, ready) = pending.confirm(&ca).unwrap();
    let confirmed = receiver.confirm(&cb).unwrap();
    let sig = ra.sign_ready(&confirmed, &pa, &pb, &ca, &cb).unwrap();
    // Still two reservations, despite successful MAC verification.
    assert!(matches!(
        c.admit(&rc.hello(), &pc, &sigc),
        Err(AdmissionError::Capacity)
    ));
    let session = ready.verify(&sig).unwrap();
    assert_eq!(session.context().unwrap().bytes(), ra.context().bytes());
    let admitted_c = c.admit(&rc.hello(), &pc, &sigc).unwrap();
    drop(admitted_c);
    drop(other);
    drop(session);
    let sig_a = ra.sign_share(&pa).unwrap();
    assert!(matches!(
        a.admit(&ra.hello(), &pa, &sig_a),
        Err(AdmissionError::Revoked)
    ));
}

#[test]
fn revoke_and_close_retain_worker_reservation_until_drop() {
    let owner = AdmissionOwner::new().unwrap();
    let a = owner.publish(53318).unwrap();
    let b = owner.publish(53319).unwrap();
    let c = owner.publish(53320).unwrap();
    let ra = receiver(&a);
    let rb = receiver(&b);
    let rc = receiver(&c);
    let (_, _, pa) = request(&a, &ra);
    let (_, _, pb) = request(&b, &rb);
    a.revoke().unwrap();
    let (pc, _) = rc.start_pake(c.short_code()).unwrap();
    let sig = rc.sign_share(&pc).unwrap();
    assert!(matches!(
        c.admit(&rc.hello(), &pc, &sig),
        Err(AdmissionError::Capacity)
    ));
    assert!(matches!(pa.start(), Err(AdmissionError::Revoked)));
    let admitted = c.admit(&rc.hello(), &pc, &sig).unwrap();
    owner.close().unwrap();
    assert!(matches!(admitted.start(), Err(AdmissionError::Revoked)));
    assert!(matches!(pb.start(), Err(AdmissionError::Revoked)));
    assert!(matches!(owner.publish(53321), Err(AdmissionError::Closed)));
}

#[test]
fn monotonic_deadline_cannot_be_extended_by_wall_clock_or_late_registration() {
    let owner = AdmissionOwner::new().unwrap();
    let now = Instant::now();
    let p = owner
        .publish_at(53318, 600_000, now, u64::MAX - 600_000)
        .unwrap();
    let r = receiver(&p);
    let (_, _, admitted) = request(&p, &r);
    // Advance only the isolated internal registry, never public caller time.
    owner.registry.reap(now + DEFAULT_TTL).unwrap();
    assert!(matches!(admitted.start(), Err(AdmissionError::State)));
    assert!(matches!(
        owner.publish_at(53319, 600_000, now, 0),
        Err(AdmissionError::Expired)
    ));
}

#[test]
fn invalid_share_signature_and_wrong_ready_never_authenticate() {
    let owner = AdmissionOwner::new().unwrap();
    let p = owner.publish(53318).unwrap();
    let r = receiver(&p);
    let (pa, receiver) = r.start_pake(p.short_code()).unwrap();
    let mut sig = r.sign_share(&pa).unwrap();
    sig[0] ^= 1;
    assert!(matches!(
        p.admit(&r.hello(), &pa, &sig),
        Err(AdmissionError::Crypto(Error::Identity))
    ));
    let admitted = p
        .admit(&r.hello(), &pa, &r.sign_share(&pa).unwrap())
        .unwrap();
    let (pb, _, pending) = admitted.start().unwrap();
    let receiver = receiver.finish(&pb).unwrap();
    let ca = receiver.confirmation().to_vec();
    let (_, ready) = pending.confirm(&ca).unwrap();
    assert!(matches!(
        ready.verify(&[0; 64]),
        Err(AdmissionError::Crypto(Error::Identity))
    ));
    // Failed ready did not turn into an authenticated state.
    assert!(
        p.admit(&r.hello(), &pa, &r.sign_share(&pa).unwrap())
            .is_ok()
    );
}

#[test]
fn expired_ready_cannot_authenticate_even_with_valid_signature() {
    let owner = AdmissionOwner::new().unwrap();
    let published_at = Instant::now();
    let p = owner
        .publish_at(53318, 600_000, published_at, 1_790_000_000_000)
        .unwrap();
    let r = receiver(&p);
    let (pa, state, admitted) = request(&p, &r);
    let (pb, _, pending) = admitted.start().unwrap();
    let receiver = state.finish(&pb).unwrap();
    let ca = receiver.confirmation().to_vec();
    let (cb, ready) = pending.confirm(&ca).unwrap();
    let confirmed = receiver.confirm(&cb).unwrap();
    let signature = r.sign_ready(&confirmed, &pa, &pb, &ca, &cb).unwrap();
    assert_eq!(
        ready
            .admitted
            .permit
            .check_pending(published_at + DEFAULT_TTL),
        Err(RegistryError::Lifecycle(LifecycleError::Expired))
    );
    assert!(matches!(
        ready.verify(&signature),
        Err(AdmissionError::Expired)
    ));
}

#[test]
fn directory_profile_is_bound_to_admission_and_cannot_use_legacy_resume_grant() {
    let owner = AdmissionOwner::new().unwrap();
    let publication = owner
        .publish_for_profile(53318, 600_000, BootstrapProfile::DirectoryV1)
        .unwrap();
    assert_eq!(publication.profile(), BootstrapProfile::DirectoryV1);
    assert_eq!(publication.offer().profile(), BootstrapProfile::DirectoryV1);

    let receiver = receiver(&publication);
    let (pa, receiver_start, admitted) = request(&publication, &receiver);
    let (pb, sender_signature, pending) = admitted.start().unwrap();
    receiver
        .verify_sender_share(&pa, &pb, &sender_signature)
        .unwrap();
    let receiver_pending = receiver_start.finish(&pb).unwrap();
    let ca = receiver_pending.confirmation().to_vec();
    let (cb, ready) = pending.confirm(&ca).unwrap();
    let confirmed = receiver_pending.confirm(&cb).unwrap();
    let ready_signature = receiver.sign_ready(&confirmed, &pa, &pb, &ca, &cb).unwrap();
    let session = ready.verify(&ready_signature).unwrap();

    assert_eq!(
        session.context().unwrap().envelope_digest,
        publication.offer().digest()
    );
    assert_eq!(
        owner
            .registry
            .grant_resume(&session.session, Instant::now()),
        Err(RegistryError::ProfileUnavailable)
    );
}
