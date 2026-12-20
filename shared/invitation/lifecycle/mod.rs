//! Shared internal invitation lifecycle and executable contract.
//!
//! Normal candidate uses publication, authentication and consent reservation.
//! Core receipt/retry transitions remain test-only.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const DEFAULT_TTL: Duration = Duration::from_secs(600);
const MAX_TTL: Duration = Duration::from_secs(1800);
const WINDOW: Duration = Duration::from_secs(60);
const MAX_WINDOW_ATTEMPTS: usize = 5;
const MAX_FAILURES: u8 = 20;

/// Trusted local profile selection, stored with each immutable Registry entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum BootstrapProfile {
    Legacy,
    #[cfg(test)]
    DirectoryV1,
    #[cfg(test)]
    RecoveryV1,
}

impl BootstrapProfile {
    pub(super) const fn permits_legacy_resume(self) -> bool {
        match self {
            Self::Legacy => true,
            #[cfg(test)]
            Self::DirectoryV1 => false,
            #[cfg(test)]
            Self::RecoveryV1 => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Attempt<I, P> {
    invitation: I,
    sequence: u8,
    peer: P,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State<I, P> {
    Created,
    Published,
    Authenticated {
        session: Attempt<I, P>,
        sender_confirmed: bool,
        receiver_confirmed: bool,
    },
    Accepted {
        session: Attempt<I, P>,
        active: bool,
    },
    Used,
    Expired,
    Revoked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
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
pub enum Party {
    Sender,
    Receiver,
}

// Trusted local outcome only, never an assertion accepted from a remote peer.
#[derive(Clone, Copy)]
pub enum Authentication {
    Verified,
    Failed,
}

#[cfg(test)]
#[derive(Clone, Copy)]
enum CoreOutcome {
    Completed,
    RetryableFailure,
    PermanentFailure,
    Cancelled,
}

pub struct Invitation<I, P> {
    id: I,
    deadline: Instant,
    state: State<I, P>,
    pending: Option<Attempt<I, P>>,
    recent: VecDeque<Instant>,
    failures: u8,
    sequence: u8,
}

impl<I: Copy + Eq, P: Copy + Eq> Invitation<I, P> {
    pub fn new(id: I, now: Instant, ttl: Duration) -> Result<Self, Error> {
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

    pub fn publish(&mut self, now: Instant) -> Result<(), Error> {
        self.check(now)?;
        if self.state != State::Created {
            return Err(Error::OutOfOrder);
        }
        self.state = State::Published;
        Ok(())
    }

    pub fn begin_auth(&mut self, now: Instant, peer: P) -> Result<Attempt<I, P>, Error> {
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

    pub fn finish_auth(
        &mut self,
        now: Instant,
        attempt: Attempt<I, P>,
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

    pub fn confirm(
        &mut self,
        now: Instant,
        session: Attempt<I, P>,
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
    pub fn accept(&mut self, now: Instant, session: Attempt<I, P>) -> Result<(), Error> {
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

    pub fn fail_handoff(&mut self, now: Instant, session: Attempt<I, P>) -> Result<(), Error> {
        self.check(now)?;
        let State::Accepted {
            session: current,
            active: true,
        } = self.state
        else {
            return Err(Error::OutOfOrder);
        };
        if current != session {
            return Err(Error::WrongSession);
        }
        self.state = State::Used;
        Ok(())
    }

    #[cfg(test)]
    fn finish_core(
        &mut self,
        now: Instant,
        session: Attempt<I, P>,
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
    #[cfg(test)]
    fn retry(&mut self, now: Instant, session: Attempt<I, P>) -> Result<(), Error> {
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

    pub fn revoke(&mut self, now: Instant) -> Result<(), Error> {
        self.check(now)?;
        self.pending = None;
        self.state = State::Revoked;
        Ok(())
    }
}

pub mod registry;

#[cfg(test)]
mod tests;
