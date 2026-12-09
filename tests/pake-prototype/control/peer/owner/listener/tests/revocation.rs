use super::*;

#[test]
fn targeted_revocation_preserves_other_admitted_worker_and_route_tombstone() {
    let mut owner = ListenerOwner::new(2).unwrap();
    let (a, context_a, _) = route(&mut owner, 1);
    let (b, context_b, receiver_b) = route(&mut owner, 2);
    let (c, _, _) = route(&mut owner, 3);
    let parked_a = connect(a);
    let parked_b = connect(b);
    assert_eq!(owner.poll().unwrap().admissions, vec![Ok(()), Ok(())]);

    // Unknown local ID must not affect any worker.
    assert_eq!(owner.revoke([99; 16]), Err(Fault::Authorization));
    assert!(
        owner
            .sender
            .workers
            .iter()
            .all(|worker| !*worker.stop.borrow())
    );
    assert_eq!(owner.revoke(context_a.invitation_id), Ok(()));
    assert_eq!(owner.revoke(context_a.invitation_id), Ok(()));
    assert!(!owner.sender.closed);
    // A cancelled but not yet joined worker retains its slot.
    assert_eq!(owner.sender.workers.len(), 2);
    for worker in &owner.sender.workers {
        assert_eq!(
            *worker.stop.borrow(),
            worker.invitation_id == context_a.invitation_id
        );
    }
    assert_closed(parked_a);
    assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Revoked)]);
    assert_eq!(owner.sender.workers.len(), 1);
    assert_eq!(
        owner.sender.workers[0].invitation_id,
        context_b.invitation_id
    );

    let replay = connect(a);
    assert_eq!(
        owner.poll().unwrap().admissions,
        vec![Err(Fault::Authorization)]
    );
    assert_closed(replay);
    let (old_context, old_key, _) = fixture(1);
    assert_eq!(
        owner.bind_route(old_context, old_key, None),
        Err(Fault::Authorization)
    );

    // A fresh unrelated route can use the joined slot, while the original
    // admitted B connection can complete without a replacement Gate.
    let fresh = connect(c);
    assert_eq!(owner.poll().unwrap().admissions, vec![Ok(())]);
    fresh.shutdown(Shutdown::Both).unwrap();
    assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Closed)]);
    assert_eq!(receive_fixture(parked_b, &context_b, &receiver_b), Ok(()));
    assert_eq!(wait_completed(&mut owner, 1), vec![Ok(())]);
    assert!(owner.close().unwrap().is_empty());
    assert_eq!(
        owner.revoke(context_a.invitation_id),
        Err(Fault::Authorization)
    );
}

#[test]
fn targeted_revocation_of_consumed_invitation_keeps_route_closed() {
    let mut owner = ListenerOwner::new(2).unwrap();
    let (a, context, key) = route(&mut owner, 1);
    let peer = connect(a);
    assert_eq!(owner.poll().unwrap().admissions, vec![Ok(())]);
    assert_eq!(receive_fixture(peer, &context, &key), Ok(()));
    assert_eq!(wait_completed(&mut owner, 1), vec![Ok(())]);
    // Verified completion is now an authoritative Used terminal, not
    // a lingering active Accepted record. The local route still fails
    // closed when the Registry refuses a terminal transition.
    assert_eq!(
        owner
            .sender
            .registry
            .revoke(context.invitation_id, Instant::now()),
        Err(crate::lifecycle::registry::Error::Lifecycle(
            crate::lifecycle::Error::Used
        ))
    );
    assert_eq!(
        owner.revoke(context.invitation_id),
        Err(Fault::Authorization)
    );
    assert_eq!(
        owner.revoke(context.invitation_id),
        Err(Fault::Authorization)
    );
    let replay = connect(a);
    assert_eq!(
        owner.poll().unwrap().admissions,
        vec![Err(Fault::Authorization)]
    );
    assert_closed(replay);
    assert!(owner.close().unwrap().is_empty());
}

#[test]
fn targeted_revocation_fails_closed_when_registry_is_already_terminal() {
    let mut owner = ListenerOwner::new(2).unwrap();
    let (a, context, _) = route(&mut owner, 1);
    let parked = connect(a);
    assert_eq!(owner.poll().unwrap().admissions, vec![Ok(())]);
    // Model a Registry transition that precedes the local routing action.
    owner
        .sender
        .registry
        .revoke(context.invitation_id, Instant::now())
        .unwrap();
    // Do not turn the Registry error into success. The known route still
    // stops its owned worker and remains permanently disabled.
    assert_eq!(
        owner.revoke(context.invitation_id),
        Err(Fault::Authorization)
    );
    assert_eq!(
        owner.revoke(context.invitation_id),
        Err(Fault::Authorization)
    );
    assert_eq!(owner.sender.workers.len(), 1);
    assert!(*owner.sender.workers[0].stop.borrow());
    assert_closed(parked);
    assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Revoked)]);
    let replay = connect(a);
    assert_eq!(
        owner.poll().unwrap().admissions,
        vec![Err(Fault::Authorization)]
    );
    assert_closed(replay);
    assert!(owner.close().unwrap().is_empty());
}

// Start two real, independently receiving Core processes. The survivor
// blocks at a trusted partial-progress barrier until revocation is requested.
// No Ticket is passed to a parent orchestration or logged.
fn concurrent_core_revocation(manifest: bool) {
    use crate::control::{Process, Role};
    let revoked = live::Fixture::new_cancellation(manifest, false);
    let survivor = live::Fixture::new_survivor(!manifest);
    let mut owner = ListenerOwner::new(4).unwrap();
    let (a_context, a_sender, a_receiver) = fixture(1);
    let (b_context, b_sender, b_receiver) = fixture(2);
    let a = owner
        .bind_route(a_context.clone(), a_sender, Some(revoked.config()))
        .unwrap();
    let b = owner
        .bind_route(b_context.clone(), b_sender, Some(survivor.config()))
        .unwrap();
    let deadline = Instant::now() + DEADLINE;
    let mut a_child = Process::spawn(
        a,
        Role::Receiver,
        &a_context,
        &a_receiver.to_bytes(),
        false,
        Policy::Allow,
        Some(&revoked),
    );
    let mut b_child = Process::spawn(
        b,
        Role::Receiver,
        &b_context,
        &b_receiver.to_bytes(),
        false,
        Policy::Allow,
        Some(&survivor),
    );
    let mut admitted = 0;
    while admitted < 2 {
        let report = owner.poll().unwrap();
        assert!(report.completed.is_empty());
        assert!(report.admissions.iter().all(Result::is_ok));
        admitted += report.admissions.len();
        assert!(
            Instant::now() < deadline,
            "concurrent Core admission deadline"
        );
        if admitted < 2 {
            thread::sleep(Duration::from_millis(10));
        }
    }
    revoked.wait_partial(deadline);
    survivor.wait_partial(deadline);
    assert_eq!(owner.sender.workers.len(), 2);
    assert!(
        owner
            .sender
            .workers
            .iter()
            .all(|worker| !worker.handle.is_finished())
    );
    assert_eq!(owner.revoke(a_context.invitation_id), Ok(()));
    assert!(!owner.sender.closed);
    for worker in &owner.sender.workers {
        assert_eq!(
            *worker.stop.borrow(),
            worker.invitation_id == a_context.invitation_id
        );
    }
    // Release only the local observation barrier, never cancel the other
    // receiver. The exact original B session must finish and export.
    survivor.release_survivor();
    assert_eq!(a_child.finish(deadline), "Err(Core)");
    assert_eq!(b_child.finish(deadline), "Ok(())");
    let outcomes = wait_completed(&mut owner, 2);
    assert!(outcomes.contains(&Err(Fault::Revoked)));
    assert!(outcomes.contains(&Ok(())));
    revoked.verify_interrupted(false);
    survivor.verify_completed();
    // Inspect actual Registry terminals after both real Core operations.
    assert_eq!(
        owner
            .sender
            .registry
            .revoke(a_context.invitation_id, Instant::now()),
        Err(crate::lifecycle::registry::Error::Lifecycle(
            crate::lifecycle::Error::Revoked
        ))
    );
    assert_eq!(
        owner
            .sender
            .registry
            .revoke(b_context.invitation_id, Instant::now()),
        Err(crate::lifecycle::registry::Error::Lifecycle(
            crate::lifecycle::Error::Used
        ))
    );

    let replay = connect(a);
    assert_eq!(
        owner.poll().unwrap().admissions,
        vec![Err(Fault::Authorization)]
    );
    assert_closed(replay);
    assert!(owner.close().unwrap().is_empty());
}

#[test]
fn targeted_revocation_isolates_two_real_core_sessions() {
    for manifest in [false, true] {
        concurrent_core_revocation(manifest);
    }
}
