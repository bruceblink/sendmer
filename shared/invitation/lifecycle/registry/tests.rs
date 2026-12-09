use super::*;
use crate::lifecycle::DEFAULT_TTL;
use std::sync::Barrier;

fn id(n: u8) -> Id {
    [n; 16]
}
fn peer(n: u8) -> Peer {
    ([n; 32], [n; 16])
}
fn registry(now: Instant) -> Registry {
    Registry::new(now, Limits::default()).unwrap()
}
fn register(registry: &Registry, n: u8, now: Instant) {
    registry.register(id(n), now, DEFAULT_TTL).unwrap();
}
fn workers(registry: &Registry) -> usize {
    registry.lock().unwrap().workers
}
fn authenticated(registry: &Registry, n: u8, now: Instant) -> Session {
    registry
        .admit(id(n), peer(n), now)
        .unwrap()
        .finish(now, Authentication::Verified)
        .unwrap()
}
fn confirmed(registry: &Registry, n: u8, now: Instant) -> Session {
    let session = authenticated(registry, n, now);
    registry
        .confirm(&session, now, Party::Sender, true)
        .unwrap();
    registry
        .confirm(&session, now, Party::Receiver, true)
        .unwrap();
    session
}

#[test]
fn registry_rejects_invalid_config_and_bounds_entries() {
    let now = Instant::now();
    let invalid = Limits {
        memory_kib: KSF_MEMORY_KIB as usize - 1,
        ..Limits::default()
    };
    assert!(matches!(
        Registry::new(now, invalid),
        Err(Error::InvalidLimits)
    ));
    let registry = Registry::new(
        now,
        Limits {
            invitations: 1,
            ..Limits::default()
        },
    )
    .unwrap();
    register(&registry, 1, now);
    assert_eq!(
        registry.register(id(1), now, DEFAULT_TTL),
        Err(Error::Duplicate)
    );
    registry.revoke(id(1), now).unwrap();
    assert_eq!(registry.register(id(2), now, DEFAULT_TTL), Err(Error::Full));
    assert_eq!(
        registry.reap(now + DEFAULT_TTL - Duration::from_millis(1)),
        Ok(0)
    );
    assert_eq!(registry.reap(now + DEFAULT_TTL), Ok(1));
    register(&registry, 2, now + DEFAULT_TTL);
}

#[test]
fn registry_memory_and_worker_limits_are_independent() {
    let now = Instant::now();
    for limits in [
        Limits {
            workers: 4,
            memory_kib: KSF_MEMORY_KIB as usize,
            ..Limits::default()
        },
        Limits {
            workers: 1,
            memory_kib: 4 * KSF_MEMORY_KIB as usize,
            ..Limits::default()
        },
    ] {
        let registry = Registry::new(now, limits).unwrap();
        register(&registry, 1, now);
        register(&registry, 2, now);
        let permit = registry.admit(id(1), peer(1), now).unwrap();
        assert!(matches!(
            registry.admit(id(2), peer(2), now),
            Err(Error::Busy)
        ));
        assert_eq!(workers(&registry), 1);
        assert_eq!(registry.lock().unwrap().starts.len(), 1);
        drop(permit);
        assert_eq!(workers(&registry), 0);
        assert!(registry.admit(id(2), peer(2), now).is_ok());
    }
}

#[test]
fn registry_concurrent_admission_never_exceeds_memory_budget() {
    let now = Instant::now();
    let registry = registry(now);
    let barrier = Barrier::new(9);
    std::thread::scope(|scope| {
        let mut threads = Vec::new();
        for n in 1..=8 {
            register(&registry, n, now);
            let registry = &registry;
            let barrier = &barrier;
            threads.push(scope.spawn(move || {
                let result = registry.admit(id(n), peer(n), now);
                barrier.wait();
                barrier.wait();
                match result {
                    Ok(permit) => {
                        drop(permit);
                        true
                    }
                    Err(Error::Busy) => false,
                    Err(error) => panic!("unexpected admission result: {error:?}"),
                }
            }));
        }
        barrier.wait();
        let admitted = workers(&registry);
        let starts = registry.lock().unwrap().starts.len();
        barrier.wait();
        assert_eq!(admitted, 2);
        assert_eq!(starts, 2);
        let winners = threads
            .into_iter()
            .map(|t| usize::from(t.join().unwrap()))
            .sum::<usize>();
        assert_eq!(winners, 2);
    });
    assert_eq!(workers(&registry), 0);
}

#[test]
fn registry_per_invitation_admission_and_global_rate_are_not_bypassed() {
    let now = Instant::now();
    let registry = registry(now);
    for n in 1..=21 {
        register(&registry, n, now);
    }
    for n in 1..=20 {
        let permit = registry.admit(id(n), peer(n), now).unwrap();
        let denied = registry.admit(id(n), peer(99), now);
        // Global limits precede per-invitation limits once exhausted.
        if n == 20 {
            assert!(matches!(denied, Err(Error::GlobalRateLimited)));
        } else {
            assert!(matches!(
                denied,
                Err(Error::Lifecycle(LifecycleError::Busy))
            ));
        }
        assert!(matches!(
            permit.finish(now, Authentication::Failed),
            Err(Error::Lifecycle(LifecycleError::AuthenticationFailed))
        ));
    }
    assert_eq!(workers(&registry), 0);
    assert_eq!(registry.lock().unwrap().starts.len(), 20);
    assert!(matches!(
        registry.admit(id(21), peer(21), now + WINDOW - Duration::from_millis(1)),
        Err(Error::GlobalRateLimited)
    ));
    assert!(registry.admit(id(21), peer(21), now + WINDOW).is_ok());
}

#[test]
fn registry_abandoned_attempts_consume_local_failure_and_rolling_slots() {
    let now = Instant::now();
    let registry = registry(now);
    register(&registry, 1, now);
    for _ in 0..5 {
        drop(registry.admit(id(1), peer(1), now).unwrap());
    }
    assert_eq!(workers(&registry), 0);
    let inner = registry.lock().unwrap();
    assert_eq!(inner.entries[&id(1)].invitation.failures, 5);
    let boundary = inner.last_now + WINDOW;
    drop(inner);
    assert!(matches!(
        registry.admit(id(1), peer(1), now),
        Err(Error::Lifecycle(LifecycleError::RateLimited))
    ));
    assert!(registry.admit(id(1), peer(1), boundary).is_ok());
}

#[test]
fn registry_revocation_does_not_release_a_running_worker() {
    let now = Instant::now();
    let registry = Registry::new(
        now,
        Limits {
            workers: 1,
            ..Limits::default()
        },
    )
    .unwrap();
    register(&registry, 1, now);
    register(&registry, 2, now);
    let permit = registry.admit(id(1), peer(1), now).unwrap();
    registry.revoke(id(1), now).unwrap();
    assert_eq!(workers(&registry), 1);
    assert!(matches!(
        registry.admit(id(2), peer(2), now),
        Err(Error::Busy)
    ));
    assert!(matches!(
        permit.finish(now, Authentication::Verified),
        Err(Error::Lifecycle(LifecycleError::Revoked))
    ));
    assert_eq!(workers(&registry), 0);
    assert!(registry.admit(id(2), peer(2), now).is_ok());
}

#[test]
fn registry_expired_worker_cannot_mutate_replacement_or_release_its_slot() {
    let now = Instant::now();
    let registry = registry(now);
    register(&registry, 1, now);
    let old = registry.admit(id(1), peer(1), now).unwrap();
    let later = now + DEFAULT_TTL;
    assert_eq!(registry.reap(later), Ok(1));
    register(&registry, 1, later);
    let current = registry.admit(id(1), peer(1), later).unwrap();
    assert_eq!(workers(&registry), 2);
    assert!(matches!(
        old.finish(later, Authentication::Verified),
        Err(Error::Stale)
    ));
    assert_eq!(workers(&registry), 1);
    assert!(current.finish(later, Authentication::Verified).is_ok());
    assert_eq!(workers(&registry), 0);
}

#[test]
fn registry_cross_instance_and_stale_sessions_are_rejected() {
    let now = Instant::now();
    let old_registry = registry(now);
    let current = registry(now);
    register(&old_registry, 1, now);
    register(&current, 1, now);
    let old = confirmed(&old_registry, 1, now);
    let valid = confirmed(&current, 1, now);
    assert_eq!(current.accept(&old, now), Err(Error::Stale));
    assert!(current.accept(&valid, now).is_ok());
    let later = now + DEFAULT_TTL;
    assert_eq!(current.reap(later), Ok(1));
    register(&current, 1, later);
    assert_eq!(current.accept(&valid, later), Err(Error::Stale));
}

#[test]
fn registry_accept_is_atomic_and_retry_never_reopens_handoff() {
    let now = Instant::now();
    let registry = registry(now);
    register(&registry, 1, now);
    let session = confirmed(&registry, 1, now);
    assert_eq!(
        registry.check_accepted(&session, now),
        Err(Error::Lifecycle(LifecycleError::WrongSession))
    );
    std::thread::scope(|scope| {
        let a = scope.spawn(|| registry.accept(&session, now));
        let b = scope.spawn(|| registry.accept(&session, now));
        let results = [a.join().unwrap(), b.join().unwrap()];
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert!(results.contains(&Err(Error::Lifecycle(LifecycleError::Used))));
    });
    assert_eq!(registry.check_accepted(&session, now), Ok(()));
    registry
        .finish_core(&session, now, CoreOutcome::RetryableFailure)
        .unwrap();
    assert_eq!(
        registry.check_accepted(&session, now),
        Err(Error::Lifecycle(LifecycleError::WrongSession))
    );
    registry.retry(&session, now).unwrap();
    assert_eq!(registry.check_accepted(&session, now), Ok(()));
    assert_eq!(
        registry.accept(&session, now),
        Err(Error::Lifecycle(LifecycleError::Used))
    );
    registry.complete_delivery(&session, now).unwrap();
    assert_eq!(
        registry.check_accepted(&session, now),
        Err(Error::Lifecycle(LifecycleError::Used))
    );
    assert_eq!(
        registry.complete_delivery(&session, now),
        Err(Error::Lifecycle(LifecycleError::Used))
    );
    assert_eq!(
        registry.retry(&session, now),
        Err(Error::Lifecycle(LifecycleError::Used))
    );
}

#[test]
fn registry_close_revokes_pending_and_authenticated_sessions_without_early_release() {
    let now = Instant::now();
    let registry = registry(now);
    for n in 1..=3 {
        register(&registry, n, now);
    }
    let session = confirmed(&registry, 1, now);
    let permit = registry.admit(id(2), peer(2), now).unwrap();
    registry.close(now).unwrap();
    registry.close(now).unwrap();
    assert_eq!(workers(&registry), 1);
    assert_eq!(
        registry.register(id(4), now, DEFAULT_TTL),
        Err(Error::Closed)
    );
    assert!(matches!(
        registry.admit(id(3), peer(3), now),
        Err(Error::Closed)
    ));
    assert_eq!(
        registry.accept(&session, now),
        Err(Error::Lifecycle(LifecycleError::Revoked))
    );
    assert!(matches!(
        permit.finish(now, Authentication::Verified),
        Err(Error::Lifecycle(LifecycleError::Revoked))
    ));
    assert_eq!(workers(&registry), 0);
}

#[test]
fn registry_worker_panic_releases_permit_and_settles_attempt() {
    let now = Instant::now();
    let registry = registry(now);
    register(&registry, 1, now);
    let permit = registry.admit(id(1), peer(1), now).unwrap();
    let worker = std::thread::spawn(move || {
        let _permit = permit;
        panic!("intentional test worker failure");
    });
    assert!(worker.join().is_err());
    assert_eq!(workers(&registry), 0);
    assert!(registry.admit(id(1), peer(1), now).is_ok());
}

#[test]
fn registry_failed_handoff_is_terminal_and_replay_cannot_reopen_it() {
    let now = Instant::now();
    let registry = registry(now);
    register(&registry, 1, now);
    let session = confirmed(&registry, 1, now);
    registry.accept(&session, now).unwrap();
    registry.fail_handoff(&session, now).unwrap();
    assert_eq!(
        registry.accept(&session, now),
        Err(Error::Lifecycle(LifecycleError::Used))
    );
    assert_eq!(
        registry.retry(&session, now),
        Err(Error::Lifecycle(LifecycleError::Used))
    );
    assert!(matches!(
        registry.admit(id(1), peer(2), now),
        Err(Error::Lifecycle(LifecycleError::Used))
    ));
    assert_eq!(workers(&registry), 0);
}

#[test]
fn registry_unknown_and_expired_admissions_do_not_consume_capacity() {
    let now = Instant::now();
    let registry = registry(now);
    assert!(matches!(
        registry.admit(id(9), peer(9), now),
        Err(Error::Unknown)
    ));
    registry.register(id(1), now, DEFAULT_TTL).unwrap();
    let deadline = now + DEFAULT_TTL;
    assert!(matches!(
        registry.admit(id(1), peer(1), deadline),
        Err(Error::Lifecycle(LifecycleError::Expired))
    ));
    // An older timestamp cannot move the registry clock backwards.
    assert!(matches!(
        registry.admit(id(1), peer(1), now),
        Err(Error::Lifecycle(LifecycleError::Expired))
    ));
    assert_eq!(workers(&registry), 0);
    assert!(registry.lock().unwrap().starts.is_empty());
}

#[test]
fn resume_grant_requires_active_original_session_and_is_one_shot() {
    let now = Instant::now();
    let registry = registry(now);
    register(&registry, 1, now);
    let session = confirmed(&registry, 1, now);
    assert_eq!(
        registry.grant_resume(&session, now),
        Err(Error::Lifecycle(LifecycleError::OutOfOrder))
    );
    registry.accept(&session, now).unwrap();

    let other = Registry::new(now, Limits::default()).unwrap();
    assert_eq!(other.grant_resume(&session, now), Err(Error::Stale));
    std::thread::scope(|scope| {
        let a = scope.spawn(|| registry.grant_resume(&session, now));
        let b = scope.spawn(|| registry.grant_resume(&session, now));
        let results = [a.join().unwrap(), b.join().unwrap()];
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert!(results.contains(&Err(Error::Lifecycle(LifecycleError::Used))));
    });
    assert_eq!(
        registry.accept(&session, now),
        Err(Error::Lifecycle(LifecycleError::Used))
    );
    registry.complete_delivery(&session, now).unwrap();
    assert_eq!(
        registry.grant_resume(&session, now),
        Err(Error::Lifecycle(LifecycleError::Used))
    );
}

#[test]
fn resume_grant_linearizes_with_revoke_and_expiry_without_reopening_handoff() {
    let now = Instant::now();
    let registry = registry(now);
    register(&registry, 1, now);
    register(&registry, 2, now);
    let target = confirmed(&registry, 1, now);
    let survivor = confirmed(&registry, 2, now);
    registry.accept(&target, now).unwrap();
    registry.accept(&survivor, now).unwrap();
    let barrier = Barrier::new(2);
    std::thread::scope(|scope| {
        let grant = scope.spawn(|| {
            barrier.wait();
            registry.grant_resume(&target, now)
        });
        let revoke = scope.spawn(|| {
            barrier.wait();
            registry.revoke(id(1), now)
        });
        let result = grant.join().unwrap();
        assert!(matches!(
            result,
            Ok(()) | Err(Error::Lifecycle(LifecycleError::Revoked))
        ));
        assert_eq!(revoke.join().unwrap(), Ok(()));
    });
    assert_eq!(
        registry.grant_resume(&target, now),
        Err(Error::Lifecycle(LifecycleError::Revoked))
    );
    assert_eq!(
        registry.complete_delivery(&target, now),
        Err(Error::Lifecycle(LifecycleError::Revoked))
    );
    assert_eq!(registry.grant_resume(&survivor, now), Ok(()));
    registry.complete_delivery(&survivor, now).unwrap();

    register(&registry, 3, now);
    let expired = confirmed(&registry, 3, now);
    registry.accept(&expired, now).unwrap();
    let later = now + DEFAULT_TTL;
    assert_eq!(
        registry.grant_resume(&expired, later),
        Err(Error::Lifecycle(LifecycleError::Expired))
    );
    registry.reap(later).unwrap();
    register(&registry, 3, later);
    let replacement = confirmed(&registry, 3, later);
    registry.accept(&replacement, later).unwrap();
    assert_eq!(registry.grant_resume(&expired, later), Err(Error::Stale));
    assert_eq!(registry.grant_resume(&replacement, later), Ok(()));
}

#[test]
fn resumed_completion_and_revocation_linearize_without_terminal_resurrection() {
    for order in [Some(true), Some(false), None] {
        let now = Instant::now();
        let registry = registry(now);
        register(&registry, 1, now);
        let session = confirmed(&registry, 1, now);
        registry.accept(&session, now).unwrap();
        registry.grant_resume(&session, now).unwrap();

        let (completed, revoked) = match order {
            Some(true) => (
                registry.complete_delivery(&session, now),
                registry.revoke(id(1), now),
            ),
            Some(false) => {
                let revoked = registry.revoke(id(1), now);
                (registry.complete_delivery(&session, now), revoked)
            }
            None => {
                let barrier = Barrier::new(2);
                std::thread::scope(|scope| {
                    let complete = scope.spawn(|| {
                        barrier.wait();
                        registry.complete_delivery(&session, now)
                    });
                    let revoke = scope.spawn(|| {
                        barrier.wait();
                        registry.revoke(id(1), now)
                    });
                    (complete.join().unwrap(), revoke.join().unwrap())
                })
            }
        };
        let terminal = match (completed, revoked) {
            (Ok(()), Err(Error::Lifecycle(LifecycleError::Used))) => LifecycleError::Used,
            (Err(Error::Lifecycle(LifecycleError::Revoked)), Ok(())) => LifecycleError::Revoked,
            unexpected => panic!("nonlinear terminal outcomes: {unexpected:?}"),
        };
        if let Some(completion_first) = order {
            assert_eq!(
                terminal,
                if completion_first {
                    LifecycleError::Used
                } else {
                    LifecycleError::Revoked
                }
            );
        }
        assert_eq!(
            registry.complete_delivery(&session, now),
            Err(Error::Lifecycle(terminal))
        );
        assert_eq!(
            registry.grant_resume(&session, now),
            Err(Error::Lifecycle(terminal))
        );
    }
}

mod publication;
