use super::*;
use crate::control::{Process, Role};

fn admit_resume(
    owner: &mut ListenerOwner,
    fixture: &live::Fixture,
) -> (SocketAddr, Context, Process, Instant) {
    let (context, sender, receiver) = super::fixture(1);
    let addr = owner
        .bind_route(context.clone(), sender, Some(fixture.config()))
        .unwrap();
    let deadline = Instant::now() + DEADLINE;
    let child = Process::spawn(
        addr,
        Role::Receiver,
        &context,
        &receiver.to_bytes(),
        false,
        Policy::Allow,
        Some(fixture),
    );
    loop {
        let report = owner.poll().unwrap();
        assert!(report.completed.is_empty());
        if !report.admissions.is_empty() {
            assert_eq!(report.admissions, vec![Ok(())]);
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    fixture.wait_resume_ready(deadline);
    assert_eq!(owner.sender.workers.len(), 1);
    assert!(!owner.sender.workers[0].handle.is_finished());
    (addr, context, child, deadline)
}

fn assert_replay_denied(owner: &mut ListenerOwner, addr: SocketAddr) {
    let replay = connect(addr);
    let report = owner.poll().unwrap();
    assert_eq!(report.admissions, vec![Err(Fault::Authorization)]);
    assert!(report.completed.is_empty());
    assert_closed(replay);
}

#[test]
fn same_session_resume_reuses_original_ticket_and_persisted_cache() {
    for manifest in [false, true] {
        let fixture = live::Fixture::new_resume(manifest);
        let mut owner = ListenerOwner::new(4).unwrap();
        let (addr, context, mut child, deadline) = admit_resume(&mut owner, &fixture);
        // Original accepted session remains active while the receiver's
        // first Core operation is settled. Reject a new PAKE admission.
        assert_replay_denied(&mut owner, addr);
        assert_eq!(owner.sender.workers.len(), 1);
        fixture.release_resume();
        assert_eq!(child.finish(deadline), "Ok(())");
        assert_eq!(wait_completed(&mut owner, 1), vec![Ok(())]);
        fixture.verify_resumed();
        assert_eq!(
            owner
                .sender
                .registry
                .revoke(context.invitation_id, Instant::now()),
            Err(crate::lifecycle::registry::Error::Lifecycle(
                crate::lifecycle::Error::Used
            ))
        );
        assert_replay_denied(&mut owner, addr);
        assert!(owner.close().unwrap().is_empty());
    }
}

#[test]
fn same_session_resume_rejects_closed_original_control_after_revocation() {
    for manifest in [false, true] {
        let fixture = live::Fixture::new_resume(manifest);
        let mut owner = ListenerOwner::new(4).unwrap();
        let (addr, context, mut child, deadline) = admit_resume(&mut owner, &fixture);
        assert_eq!(owner.revoke(context.invitation_id), Ok(()));
        assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Revoked)]);
        // The actual sender is stopped and its worker joined before the
        // original receiver gets a chance to start a second Core call.
        fixture.release_resume();
        assert_eq!(child.finish(deadline), "Err(Closed)");
        fixture.verify_resume_stopped();
        assert!(!fixture.root().join("resume-granted").exists());
        assert_replay_denied(&mut owner, addr);
        assert!(owner.close().unwrap().is_empty());
    }
}

#[test]
fn same_session_resume_revocation_after_verified_grant_stops_second_core_call() {
    for manifest in [false, true] {
        let fixture = live::Fixture::new_resume(manifest);
        fixture.hold_after_resume_grant();
        let mut owner = ListenerOwner::new(4).unwrap();
        let (addr, context, mut child, deadline) = admit_resume(&mut owner, &fixture);
        fixture.release_resume();
        fixture.wait_resume_granted(deadline);
        assert_eq!(owner.sender.workers.len(), 1);
        assert!(!owner.sender.workers[0].handle.is_finished());
        assert!(!fixture.root().join("resume-started").exists());

        // The grant was actually verified before revocation. Stop and join
        // the original provider, then allow the local boundary to proceed.
        assert_eq!(owner.revoke(context.invitation_id), Ok(()));
        assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Revoked)]);
        fixture.release_resume_grant();
        assert_eq!(child.finish(deadline), "Err(Closed)");
        fixture.verify_resume_stopped();
        assert_eq!(
            std::fs::read(fixture.root().join("resume-granted")).unwrap(),
            b"verified\n"
        );
        assert_replay_denied(&mut owner, addr);
        assert!(owner.close().unwrap().is_empty());
    }
}

fn assert_registry_revoked(owner: &ListenerOwner, context: &Context) {
    assert_eq!(
        owner
            .sender
            .registry
            .revoke(context.invitation_id, Instant::now()),
        Err(crate::lifecycle::registry::Error::Lifecycle(
            crate::lifecycle::Error::Revoked
        ))
    );
}

#[test]
fn same_session_resume_revocation_during_second_receive_preserves_partial_cache() {
    for manifest in [false, true] {
        let fixture = live::Fixture::new_resume(manifest);
        fixture.observe_resumed_progress();
        let mut owner = ListenerOwner::new(4).unwrap();
        let (addr, context, mut child, deadline) = admit_resume(&mut owner, &fixture);
        fixture.release_resume();
        fixture.wait_resumed_progress(deadline);
        assert!(!fixture.root().join("resume-completed").exists());
        assert_eq!(owner.sender.workers.len(), 1);
        assert!(!owner.sender.workers[0].handle.is_finished());
        assert_eq!(owner.revoke(context.invitation_id), Ok(()));
        assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Revoked)]);
        let outcome = child.finish(deadline);
        fixture.verify_resumed_interrupted(&outcome);
        assert_registry_revoked(&owner, &context);
        assert_replay_denied(&mut owner, addr);
        assert!(owner.close().unwrap().is_empty());
    }
}

#[test]
fn same_session_resume_revocation_after_core_commit_preserves_output_and_revoked_registry() {
    for manifest in [false, true] {
        let fixture = live::Fixture::new_resume(manifest);
        fixture.hold_before_resume_receipt();
        let mut owner = ListenerOwner::new(4).unwrap();
        let (addr, context, mut child, deadline) = admit_resume(&mut owner, &fixture);
        fixture.release_resume();
        // A real completed Core result and verified export are observed
        // before revocation. The original receipt has not been sent.
        fixture.wait_resume_completed(deadline);
        fixture.verify(true);
        assert_eq!(owner.sender.workers.len(), 1);
        assert!(!owner.sender.workers[0].handle.is_finished());
        assert_eq!(owner.revoke(context.invitation_id), Ok(()));
        assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Revoked)]);
        fixture.release_resume_receipt();
        assert_eq!(child.finish(deadline), "Err(Closed)");
        fixture.verify_completed_but_revoked();
        assert_registry_revoked(&owner, &context);
        assert_replay_denied(&mut owner, addr);
        assert!(owner.close().unwrap().is_empty());
    }
}
