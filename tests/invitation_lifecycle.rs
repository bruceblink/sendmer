//! E13.1 executable lifecycle contract. Test-only, not a PAKE implementation.
//! Every authentication outcome and identity in this model is synthetic.
//! No Ticket, keys, network listener or public API is provided by this module.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

const DEFAULT_TTL: Duration = Duration::from_secs(600);
const MAX_TTL: Duration = Duration::from_secs(1800);
const WINDOW: Duration = Duration::from_secs(60);
const MAX_WINDOW_ATTEMPTS: usize = 5;
const MAX_FAILURES: u8 = 20;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Attempt {
    invitation: u64,
    sequence: u8,
    peer: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Created,
    Published,
    Authenticated {
        session: Attempt,
        sender_confirmed: bool,
        receiver_confirmed: bool,
    },
    Accepted {
        session: Attempt,
        active: bool,
    },
    Used,
    Expired,
    Revoked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Error {
    InvalidTtl,
    OutOfOrder,
    WrongSession,
    Busy,
    RateLimited,
    AuthenticationFailed,
    UserRejected,
    Used,
    Expired,
    Revoked,
}

#[derive(Clone, Copy)]
enum Party {
    Sender,
    Receiver,
}

// This is a trusted test input, not an assertion accepted from a remote peer.
#[derive(Clone, Copy)]
enum Authentication {
    Verified,
    Failed,
}

#[derive(Clone, Copy)]
enum CoreOutcome {
    Completed,
    RetryableFailure,
    PermanentFailure,
    Cancelled,
}

struct Invitation {
    id: u64,
    deadline: Instant,
    state: State,
    pending: Option<Attempt>,
    recent: VecDeque<Instant>,
    failures: u8,
    sequence: u8,
}

impl Invitation {
    fn new(id: u64, now: Instant, ttl: Duration) -> Result<Self, Error> {
        if ttl.is_zero() || ttl > MAX_TTL {
            return Err(Error::InvalidTtl);
        }
        let deadline = now.checked_add(ttl).ok_or(Error::InvalidTtl)?;
        Ok(Self {
            id,
            deadline,
            state: State::Created,
            pending: None,
            recent: VecDeque::new(),
            failures: 0,
            sequence: 0,
        })
    }

    // Only the sender's monotonic time is used here. Receiver wall-clock
    // tolerance can never extend this deadline.
    fn check(&mut self, now: Instant) -> Result<(), Error> {
        match self.state {
            State::Used => return Err(Error::Used),
            State::Expired => return Err(Error::Expired),
            State::Revoked => return Err(Error::Revoked),
            _ => {}
        }
        if now >= self.deadline {
            self.pending = None;
            self.state = State::Expired;
            return Err(Error::Expired);
        }
        Ok(())
    }

    fn publish(&mut self, now: Instant) -> Result<(), Error> {
        self.check(now)?;
        if self.state != State::Created {
            return Err(Error::OutOfOrder);
        }
        self.state = State::Published;
        Ok(())
    }

    fn begin_auth(&mut self, now: Instant, peer: u64) -> Result<Attempt, Error> {
        self.check(now)?;
        match self.state {
            State::Accepted { .. } => return Err(Error::Used),
            State::Published => {}
            _ => return Err(Error::OutOfOrder),
        }
        if self.pending.is_some() {
            return Err(Error::Busy);
        }
        // Count admitted attempts before any expensive verification. Failed
        // and successful admissions both consume a rolling-window slot.
        while self
            .recent
            .front()
            .is_some_and(|start| now.saturating_duration_since(*start) >= WINDOW)
        {
            self.recent.pop_front();
        }
        if self.recent.len() >= MAX_WINDOW_ATTEMPTS {
            return Err(Error::RateLimited);
        }
        self.sequence = self.sequence.checked_add(1).expect("bounded test attempts");
        let attempt = Attempt {
            invitation: self.id,
            sequence: self.sequence,
            peer,
        };
        self.pending = Some(attempt);
        self.recent.push_back(now);
        Ok(attempt)
    }

    fn finish_auth(
        &mut self,
        now: Instant,
        attempt: Attempt,
        outcome: Authentication,
    ) -> Result<(), Error> {
        self.check(now)?;
        if self.state != State::Published || self.pending != Some(attempt) {
            return Err(Error::WrongSession);
        }
        self.pending = None;
        match outcome {
            Authentication::Failed => {
                self.failures += 1;
                if self.failures >= MAX_FAILURES {
                    self.state = State::Revoked;
                }
                Err(Error::AuthenticationFailed)
            }
            Authentication::Verified => {
                self.state = State::Authenticated {
                    session: attempt,
                    sender_confirmed: false,
                    receiver_confirmed: false,
                };
                Ok(())
            }
        }
    }

    fn confirm(
        &mut self,
        now: Instant,
        session: Attempt,
        party: Party,
        allow: bool,
    ) -> Result<(), Error> {
        self.check(now)?;
        let State::Authenticated {
            session: current,
            mut sender_confirmed,
            mut receiver_confirmed,
        } = self.state
        else {
            return Err(Error::OutOfOrder);
        };
        if current != session {
            return Err(Error::WrongSession);
        }
        if !allow {
            self.state = State::Revoked;
            return Err(Error::UserRejected);
        }
        match party {
            Party::Sender if !sender_confirmed => sender_confirmed = true,
            Party::Receiver if sender_confirmed && !receiver_confirmed => receiver_confirmed = true,
            _ => return Err(Error::OutOfOrder),
        }
        self.state = State::Authenticated {
            session,
            sender_confirmed,
            receiver_confirmed,
        };
        Ok(())
    }

    // Models the one-time authorization to hand off a Ticket. Caller must hold
    // the sender's state lock for this whole transition. No actual Ticket is
    // produced, and a real implementation must also protect delivery failure.
    fn accept(&mut self, now: Instant, session: Attempt) -> Result<(), Error> {
        self.check(now)?;
        let State::Authenticated {
            session: current,
            sender_confirmed,
            receiver_confirmed,
        } = self.state
        else {
            return Err(if matches!(self.state, State::Accepted { .. }) {
                Error::Used
            } else {
                Error::OutOfOrder
            });
        };
        if current != session {
            return Err(Error::WrongSession);
        }
        if !sender_confirmed || !receiver_confirmed {
            return Err(Error::OutOfOrder);
        }
        self.state = State::Accepted {
            session,
            active: true,
        };
        Ok(())
    }

    fn finish_core(
        &mut self,
        now: Instant,
        session: Attempt,
        outcome: CoreOutcome,
    ) -> Result<(), Error> {
        self.check(now)?;
        let State::Accepted {
            session: current,
            active,
        } = self.state
        else {
            return Err(Error::OutOfOrder);
        };
        if current != session {
            return Err(Error::WrongSession);
        }
        if !active {
            return Err(Error::OutOfOrder);
        }
        self.state = match outcome {
            CoreOutcome::Completed | CoreOutcome::PermanentFailure => State::Used,
            CoreOutcome::RetryableFailure | CoreOutcome::Cancelled => State::Accepted {
                session,
                active: false,
            },
        };
        Ok(())
    }

    // Only the original authenticated session may retry its existing in-memory
    // Ticket after an allowed result. This never authorizes another handoff.
    fn retry(&mut self, now: Instant, session: Attempt) -> Result<(), Error> {
        self.check(now)?;
        let State::Accepted {
            session: current,
            active,
        } = self.state
        else {
            return Err(Error::OutOfOrder);
        };
        if current != session {
            return Err(Error::WrongSession);
        }
        if active {
            return Err(Error::Busy);
        }
        self.state = State::Accepted {
            session,
            active: true,
        };
        Ok(())
    }

    fn revoke(&mut self, now: Instant) -> Result<(), Error> {
        self.check(now)?;
        self.pending = None;
        self.state = State::Revoked;
        Ok(())
    }
}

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
