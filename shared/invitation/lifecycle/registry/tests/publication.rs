use super::*;

#[test]
fn publication_generation_cannot_admit_or_revoke_replacement() {
    let now = Instant::now();
    let registry = registry(now);
    let original = registry
        .register_owned(id(1), now, DEFAULT_TTL, now)
        .unwrap();
    let permit = registry.admit_owned(&original, peer(1), now).unwrap();
    assert_eq!(permit.check_pending(now), Ok(()));
    let other = Registry::new(now, Limits::default()).unwrap();
    assert!(matches!(
        other.admit_owned(&original, peer(1), now),
        Err(Error::Stale)
    ));
    assert_eq!(other.revoke_owned(&original, now), Err(Error::Stale));
    let later = now + DEFAULT_TTL;
    assert_eq!(
        permit.check_pending(later),
        Err(Error::Lifecycle(LifecycleError::Expired))
    );
    assert_eq!(workers(&registry), 1);
    assert_eq!(registry.reap(later), Ok(1));
    let replacement = registry
        .register_owned_for_profile(
            id(1),
            later,
            DEFAULT_TTL,
            later,
            BootstrapProfile::DirectoryV1,
        )
        .unwrap();
    assert!(matches!(
        registry.admit_owned(&original, peer(1), later),
        Err(Error::Stale)
    ));
    assert_eq!(registry.revoke_owned(&original, later), Err(Error::Stale));
    assert_eq!(permit.check_pending(later), Err(Error::Stale));
    drop(permit);
    let current = registry.admit_owned(&replacement, peer(2), later).unwrap();
    let session = current.finish(later, Authentication::Verified).unwrap();
    assert_eq!(registry.check_authenticated(&session, later), Ok(()));
    assert_eq!(
        other.check_authenticated(&session, later),
        Err(Error::Stale)
    );
    registry.revoke_owned(&replacement, later).unwrap();
    assert_eq!(
        registry.check_authenticated(&session, later),
        Err(Error::Lifecycle(LifecycleError::Revoked))
    );
}

#[test]
fn registration_never_rebases_original_publication_deadline() {
    let now = Instant::now();
    let registry = registry(now);
    let late = now + DEFAULT_TTL;
    assert!(matches!(
        registry.register_owned(id(1), now, DEFAULT_TTL, late),
        Err(Error::Lifecycle(LifecycleError::Expired))
    ));
    assert!(registry.lock().unwrap().entries.is_empty());
    let published_at = late;
    let deadline = published_at + DEFAULT_TTL;
    let token = registry
        .register_owned(
            id(1),
            published_at,
            DEFAULT_TTL,
            published_at + Duration::from_secs(1),
        )
        .unwrap();
    let permit = registry
        .admit_owned(&token, peer(1), deadline - Duration::from_millis(1))
        .unwrap();
    assert_eq!(
        permit.check_pending(deadline),
        Err(Error::Lifecycle(LifecycleError::Expired))
    );
    assert_eq!(workers(&registry), 1);
    assert!(matches!(
        permit.finish(deadline, Authentication::Verified),
        Err(Error::Lifecycle(LifecycleError::Expired))
    ));
    assert_eq!(workers(&registry), 0);
}

#[test]
fn live_registry_samples_clock_inside_lock() {
    let before = Instant::now();
    let registry = Registry::new_live(Limits::default()).unwrap();
    let mut inner = registry.lock().unwrap();
    let observed = Instant::now();
    assert!(inner.time(before) >= observed);
    assert!(inner.live_clock);
    drop(inner);
}

#[test]
fn profile_is_immutable_with_publication_generation_and_blocks_legacy_resume() {
    let now = Instant::now();
    let registry = registry(now);
    let publication = registry
        .register_owned_for_profile(id(7), now, DEFAULT_TTL, now, BootstrapProfile::DirectoryV1)
        .unwrap();
    assert_eq!(publication.profile, BootstrapProfile::DirectoryV1);

    let session = registry
        .admit_owned(&publication, peer(7), now)
        .unwrap()
        .finish(now, Authentication::Verified)
        .unwrap();
    assert_eq!(session.profile, BootstrapProfile::DirectoryV1);
    registry
        .confirm(&session, now, Party::Sender, true)
        .unwrap();
    registry
        .confirm(&session, now, Party::Receiver, true)
        .unwrap();
    registry.accept(&session, now).unwrap();
    assert_eq!(
        registry.grant_resume(&session, now),
        Err(Error::ProfileUnavailable)
    );

    let other = Registry::new(now, Limits::default()).unwrap();
    assert!(matches!(
        other.admit_owned(&publication, peer(7), now),
        Err(Error::Stale)
    ));

    // The historical test-only SMI4 profile retains its prior resume behavior.
    let recovery = registry
        .register_owned_for_profile(id(8), now, DEFAULT_TTL, now, BootstrapProfile::RecoveryV1)
        .unwrap();
    let recovery_session = registry
        .admit_owned(&recovery, peer(8), now)
        .unwrap()
        .finish(now, Authentication::Verified)
        .unwrap();
    registry
        .confirm(&recovery_session, now, Party::Sender, true)
        .unwrap();
    registry
        .confirm(&recovery_session, now, Party::Receiver, true)
        .unwrap();
    registry.accept(&recovery_session, now).unwrap();
    assert_eq!(registry.grant_resume(&recovery_session, now), Ok(()));
}
