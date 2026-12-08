use super::{
    Authentication, CoreOutcome, DEFAULT_TTL, Error, MAX_FAILURES, MAX_TTL, Party, WINDOW,
};
use std::time::{Duration, Instant};

type Invitation = super::Invitation<u64, u64>;
type Attempt = super::Attempt<u64, u64>;
type State = super::State<u64, u64>;

fn published(id: u64, now: Instant) -> Invitation {
    let mut invitation = Invitation::new(id, now, DEFAULT_TTL).unwrap();
    invitation.publish(now).unwrap();
    invitation
}

fn authenticated(id: u64, now: Instant) -> (Invitation, Attempt) {
    let mut invitation = published(id, now);
    let session = invitation.begin_auth(now, 100).unwrap();
    invitation
        .finish_auth(now, session, Authentication::Verified)
        .unwrap();
    (invitation, session)
}

fn confirmed(id: u64, now: Instant) -> (Invitation, Attempt) {
    let (mut invitation, session) = authenticated(id, now);
    invitation
        .confirm(now, session, Party::Sender, true)
        .unwrap();
    invitation
        .confirm(now, session, Party::Receiver, true)
        .unwrap();
    (invitation, session)
}

#[test]
fn lifetime_and_publish_boundaries_use_monotonic_time() {
    let now = Instant::now();
    for invalid in [Duration::ZERO, MAX_TTL + Duration::from_millis(1)] {
        assert!(matches!(
            Invitation::new(1, now, invalid),
            Err(Error::InvalidTtl)
        ));
    }
    assert!(Invitation::new(1, now, MAX_TTL).is_ok());
    let mut invitation = Invitation::new(1, now, DEFAULT_TTL).unwrap();
    assert_eq!(invitation.deadline, now + DEFAULT_TTL);
    assert_eq!(invitation.begin_auth(now, 1), Err(Error::OutOfOrder));
    invitation.publish(now).unwrap();
    assert_eq!(invitation.publish(now), Err(Error::OutOfOrder));
    assert_eq!(
        invitation.begin_auth(now + DEFAULT_TTL, 1),
        Err(Error::Expired)
    );
    assert_eq!(invitation.state, State::Expired);
}

#[test]
fn rolling_window_admits_five_attempts_then_waits_until_exact_boundary() {
    let now = Instant::now();
    let mut invitation = published(1, now);
    for _ in 0..5 {
        let attempt = invitation.begin_auth(now, 1).unwrap();
        assert_eq!(
            invitation.finish_auth(now, attempt, Authentication::Failed),
            Err(Error::AuthenticationFailed)
        );
    }
    assert_eq!(
        invitation.begin_auth(now + WINDOW - Duration::from_millis(1), 1),
        Err(Error::RateLimited)
    );
    let next = invitation.begin_auth(now + WINDOW, 1).unwrap();
    assert_eq!(next.sequence, 6);
    assert_eq!(invitation.failures, 5);
}

#[test]
fn cumulative_failure_limit_revokes_without_waiting_for_expiry() {
    let now = Instant::now();
    let mut invitation = published(1, now);
    for window in 0..4 {
        let at = now + WINDOW * window;
        for _ in 0..5 {
            let attempt = invitation.begin_auth(at, 1).unwrap();
            assert_eq!(
                invitation.finish_auth(at, attempt, Authentication::Failed),
                Err(Error::AuthenticationFailed)
            );
        }
    }
    assert_eq!(invitation.failures, MAX_FAILURES);
    assert_eq!(invitation.state, State::Revoked);
    assert_eq!(
        invitation.begin_auth(now + WINDOW * 4, 1),
        Err(Error::Revoked)
    );
}

#[test]
fn pending_auth_is_single_and_stale_completion_cannot_bind_another_peer() {
    let now = Instant::now();
    let mut invitation = published(1, now);
    let first = invitation.begin_auth(now, 1).unwrap();
    assert_eq!(invitation.begin_auth(now, 2), Err(Error::Busy));
    invitation
        .finish_auth(now, first, Authentication::Failed)
        .unwrap_err();
    let second = invitation.begin_auth(now, 2).unwrap();
    assert_eq!(
        invitation.finish_auth(now, first, Authentication::Verified),
        Err(Error::WrongSession)
    );
    invitation
        .finish_auth(now, second, Authentication::Verified)
        .unwrap();
    assert_eq!(invitation.begin_auth(now, 3), Err(Error::OutOfOrder));
}

#[test]
fn adapter_restart_does_not_accept_old_invitation_completion() {
    let now = Instant::now();
    let mut old = published(1, now);
    let old_attempt = old.begin_auth(now, 100).unwrap();
    drop(old);
    let mut fresh = published(2, now);
    let attempt = fresh.begin_auth(now, 100).unwrap();
    assert_eq!(
        fresh.finish_auth(now, old_attempt, Authentication::Verified),
        Err(Error::WrongSession)
    );
    fresh
        .finish_auth(now, attempt, Authentication::Verified)
        .unwrap();
}

#[test]
fn expiration_is_checked_at_completion_and_before_ticket_handoff() {
    let now = Instant::now();
    let expires = now + DEFAULT_TTL;
    let mut pending = published(1, now);
    let attempt = pending
        .begin_auth(expires - Duration::from_millis(1), 1)
        .unwrap();
    assert_eq!(
        pending.finish_auth(expires, attempt, Authentication::Verified),
        Err(Error::Expired)
    );
    assert!(pending.pending.is_none());
    let (mut ready, session) = confirmed(2, now);
    assert_eq!(ready.accept(expires, session), Err(Error::Expired));
}

#[test]
fn both_confirmations_are_bound_to_the_same_authenticated_session() {
    let now = Instant::now();
    let (mut invitation, session) = authenticated(1, now);
    let wrong = Attempt {
        peer: 200,
        ..session
    };
    assert_eq!(
        invitation.confirm(now, wrong, Party::Sender, true),
        Err(Error::WrongSession)
    );
    assert_eq!(
        invitation.confirm(now, session, Party::Receiver, true),
        Err(Error::OutOfOrder)
    );
    assert_eq!(invitation.accept(now, session), Err(Error::OutOfOrder));
    invitation
        .confirm(now, session, Party::Sender, true)
        .unwrap();
    assert_eq!(invitation.accept(now, session), Err(Error::OutOfOrder));
    invitation
        .confirm(now, session, Party::Receiver, true)
        .unwrap();
    assert_eq!(invitation.accept(now, wrong), Err(Error::WrongSession));
    invitation.accept(now, session).unwrap();
    assert_eq!(invitation.accept(now, session), Err(Error::Used));
    assert_eq!(invitation.begin_auth(now, 200), Err(Error::Used));
}

#[test]
fn either_party_can_reject_before_delivery() {
    let now = Instant::now();
    for party in [Party::Sender, Party::Receiver] {
        let (mut invitation, session) = authenticated(1, now);
        assert_eq!(
            invitation.confirm(now, session, party, false),
            Err(Error::UserRejected)
        );
        assert_eq!(invitation.state, State::Revoked);
        assert_eq!(invitation.accept(now, session), Err(Error::Revoked));
    }
}

#[test]
fn simultaneous_acceptance_under_one_sender_lock_has_one_winner() {
    use std::sync::{Barrier, Mutex};

    let now = Instant::now();
    let (invitation, session) = confirmed(1, now);
    let invitation = Mutex::new(invitation);
    let barrier = Barrier::new(3);
    let results = std::thread::scope(|scope| {
        let accept = || {
            barrier.wait();
            invitation.lock().unwrap().accept(now, session)
        };
        let first = scope.spawn(accept);
        let second = scope.spawn(accept);
        barrier.wait();
        [first.join().unwrap(), second.join().unwrap()]
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results.iter().filter(|r| **r == Err(Error::Used)).count(),
        1
    );
}

#[test]
fn core_retry_is_same_session_only_and_never_reopens_invitation() {
    let now = Instant::now();
    let (mut invitation, session) = confirmed(1, now);
    let wrong = Attempt {
        peer: 200,
        ..session
    };
    invitation.accept(now, session).unwrap();
    assert_eq!(invitation.retry(now, session), Err(Error::Busy));
    for outcome in [CoreOutcome::RetryableFailure, CoreOutcome::Cancelled] {
        invitation.finish_core(now, session, outcome).unwrap();
        assert_eq!(invitation.retry(now, wrong), Err(Error::WrongSession));
        assert_eq!(invitation.accept(now, session), Err(Error::Used));
        invitation.retry(now, session).unwrap();
    }
    invitation
        .finish_core(now, session, CoreOutcome::Completed)
        .unwrap();
    assert_eq!(invitation.retry(now, session), Err(Error::Used));
}

#[test]
fn permanent_failure_and_expiry_close_retry_gate() {
    let now = Instant::now();
    let (mut failed, session) = confirmed(1, now);
    failed.accept(now, session).unwrap();
    failed
        .finish_core(now, session, CoreOutcome::PermanentFailure)
        .unwrap();
    assert_eq!(failed.retry(now, session), Err(Error::Used));
    let (mut expired, session) = confirmed(2, now);
    expired.accept(now, session).unwrap();
    expired
        .finish_core(now, session, CoreOutcome::RetryableFailure)
        .unwrap();
    assert_eq!(
        expired.retry(now + DEFAULT_TTL, session),
        Err(Error::Expired)
    );
}

#[test]
fn sender_shutdown_revokes_pending_and_accepted_state() {
    let now = Instant::now();
    let mut pending = published(1, now);
    let attempt = pending.begin_auth(now, 100).unwrap();
    pending.revoke(now).unwrap();
    assert!(pending.pending.is_none());
    assert_eq!(
        pending.finish_auth(now, attempt, Authentication::Verified),
        Err(Error::Revoked)
    );
    let (mut accepted, session) = confirmed(2, now);
    accepted.accept(now, session).unwrap();
    accepted
        .finish_core(now, session, CoreOutcome::Cancelled)
        .unwrap();
    accepted.revoke(now).unwrap();
    assert_eq!(accepted.retry(now, session), Err(Error::Revoked));
}

#[test]
fn failed_handoff_is_terminal_and_never_authorizes_retry() {
    let now = Instant::now();
    let (mut invitation, session) = confirmed(1, now);
    let other = Attempt { peer: 9, ..session };
    invitation.accept(now, session).unwrap();
    assert_eq!(
        invitation.fail_handoff(now, other),
        Err(Error::WrongSession)
    );
    invitation.fail_handoff(now, session).unwrap();
    assert_eq!(invitation.state, State::Used);
    assert_eq!(invitation.accept(now, session), Err(Error::Used));
    assert_eq!(invitation.retry(now, session), Err(Error::Used));
    assert_eq!(invitation.begin_auth(now, 9), Err(Error::Used));
}
