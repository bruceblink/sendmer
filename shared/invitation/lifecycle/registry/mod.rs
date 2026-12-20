//! Process-local shared candidate registry. No network or secret storage.
//!
//! A permit reserves capacity until its worker finishes or drops it, not
//! merely until the corresponding invitation expires or is revoked.
#[cfg(test)]
use super::CoreOutcome;
use super::{Attempt, Authentication, Error as LifecycleError, Invitation, State, WINDOW};
use super::{BootstrapProfile, Party};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

// The dependency-free candidate reservation is shared with the normal
// invitation library without linking crypto into the root test target.
#[path = "../../parameters.rs"]
mod parameters;
pub use parameters::KSF_MEMORY_KIB;
type Id = [u8; 16];
type Peer = ([u8; 32], [u8; 16]);
type Lifecycle = Invitation<Id, Peer>;

#[derive(Clone, Copy)]
pub struct Limits {
    invitations: usize,
    workers: usize,
    memory_kib: usize,
    starts: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            invitations: 64,
            workers: 4,
            memory_kib: 128 * 1024,
            starts: 20,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Error {
    InvalidLimits,
    Duplicate,
    Full,
    Unknown,
    Stale,
    Closed,
    Busy,
    GlobalRateLimited,
    Exhausted,
    Poisoned,
    ProfileUnavailable,
    Lifecycle(LifecycleError),
}

impl From<LifecycleError> for Error {
    fn from(error: LifecycleError) -> Self {
        Self::Lifecycle(error)
    }
}

struct Entry {
    generation: u64,
    profile: BootstrapProfile,
    invitation: Lifecycle,
    #[cfg(any(test, feature = "invitation"))]
    resume_granted: bool,
}

struct Inner {
    limits: Limits,
    entries: BTreeMap<Id, Entry>,
    next_generation: u64,
    workers: usize,
    starts: VecDeque<Instant>,
    last_now: Instant,
    live_clock: bool,
    closed: bool,
}

impl Inner {
    fn time(&mut self, now: Instant) -> Instant {
        // Live owners sample inside the lock. Caller samples can only
        // advance this clock; the executable contract uses injected time.
        let now = if self.live_clock {
            now.max(Instant::now())
        } else {
            now
        };
        self.last_now = self.last_now.max(now);
        self.last_now
    }

    fn reap(&mut self, now: Instant) -> usize {
        let before = self.entries.len();
        // Keep terminal records until their original deadline; do not let a
        // failed invitation be immediately recreated to bypass its counters.
        self.entries
            .retain(|_, entry| now < entry.invitation.deadline);
        before - self.entries.len()
    }

    fn trim_starts(&mut self, now: Instant) {
        while self
            .starts
            .front()
            .is_some_and(|start| now.saturating_duration_since(*start) >= WINDOW)
        {
            self.starts.pop_front();
        }
    }

    fn entry_for(&mut self, session: &Session) -> Result<&mut Entry, Error> {
        let entry = self.entries.get_mut(&session.id).ok_or(Error::Unknown)?;
        if entry.generation != session.generation || entry.profile != session.profile {
            return Err(Error::Stale);
        }
        Ok(entry)
    }

    const fn release(&mut self) {
        self.workers = self
            .workers
            .checked_sub(1)
            .expect("one release per admitted worker");
    }
}

#[derive(Clone)]
pub struct Registry {
    inner: Arc<Mutex<Inner>>,
}

// Only a completed admitted attempt can produce a session; its private
// owner and generation prevent cross-registry or replacement-entry reuse.
pub struct Session {
    owner: Weak<Mutex<Inner>>,
    id: Id,
    generation: u64,
    profile: BootstrapProfile,
    attempt: Attempt<Id, Peer>,
}

// Local publication capability, not a wire credential. Generation prevents
// an old owner from admitting into or revoking a replacement entry.
pub struct Publication {
    owner: Weak<Mutex<Inner>>,
    id: Id,
    generation: u64,
    profile: BootstrapProfile,
}

// Not Clone: a single owner settles the attempt and releases the reservation.
pub struct Permit {
    inner: Arc<Mutex<Inner>>,
    session: Option<Session>,
}

impl Registry {
    #[cfg(test)]
    pub fn new(now: Instant, limits: Limits) -> Result<Self, Error> {
        Self::create(now, limits, false)
    }

    pub fn new_live(limits: Limits) -> Result<Self, Error> {
        Self::create(Instant::now(), limits, true)
    }

    fn create(now: Instant, limits: Limits, live_clock: bool) -> Result<Self, Error> {
        if limits.invitations == 0
            || limits.workers == 0
            || limits.starts == 0
            || limits.memory_kib < KSF_MEMORY_KIB as usize
        {
            return Err(Error::InvalidLimits);
        }
        Ok(Self {
            inner: Arc::new(Mutex::new(Inner {
                limits,
                entries: BTreeMap::new(),
                next_generation: 0,
                workers: 0,
                starts: VecDeque::new(),
                last_now: now,
                live_clock,
                closed: false,
            })),
        })
    }

    fn lock(&self) -> Result<MutexGuard<'_, Inner>, Error> {
        self.inner.lock().map_err(|_| Error::Poisoned)
    }

    // Only the trusted publisher calls this; wire IDs must be fresh random
    // values. The internal generation is NOT a substitute for wire freshness.
    #[cfg(test)]
    pub fn register(&self, id: Id, now: Instant, ttl: Duration) -> Result<(), Error> {
        self.register_owned(id, now, ttl, now).map(|_| ())
    }

    #[cfg(test)]
    pub fn register_owned(
        &self,
        id: Id,
        published_at: Instant,
        ttl: Duration,
        observed_now: Instant,
    ) -> Result<Publication, Error> {
        self.register_owned_for_profile(
            id,
            published_at,
            ttl,
            observed_now,
            BootstrapProfile::Legacy,
        )
    }

    pub(crate) fn register_owned_for_profile(
        &self,
        id: Id,
        published_at: Instant,
        ttl: Duration,
        observed_now: Instant,
        profile: BootstrapProfile,
    ) -> Result<Publication, Error> {
        let mut inner = self.lock()?;
        if inner.closed {
            return Err(Error::Closed);
        }
        let now = inner.time(observed_now.max(published_at));
        inner.reap(now);
        if inner.entries.contains_key(&id) {
            return Err(Error::Duplicate);
        }
        if inner.entries.len() >= inner.limits.invitations {
            return Err(Error::Full);
        }
        // Do not extend the original deadline while waiting for the lock.
        let mut invitation = Invitation::new(id, published_at, ttl)?;
        invitation.publish(now)?;
        let generation = inner
            .next_generation
            .checked_add(1)
            .ok_or(Error::Exhausted)?;
        inner.next_generation = generation;
        inner.entries.insert(
            id,
            Entry {
                generation,
                profile,
                invitation,
                #[cfg(any(test, feature = "invitation"))]
                resume_granted: false,
            },
        );
        drop(inner);
        Ok(Publication {
            owner: Arc::downgrade(&self.inner),
            id,
            generation,
            profile,
        })
    }

    #[cfg(test)]
    pub fn admit(&self, id: Id, peer: Peer, now: Instant) -> Result<Permit, Error> {
        self.admit_inner(id, None, None, peer, now)
    }

    pub fn admit_owned(
        &self,
        publication: &Publication,
        peer: Peer,
        now: Instant,
    ) -> Result<Permit, Error> {
        if !publication.owner.ptr_eq(&Arc::downgrade(&self.inner)) {
            return Err(Error::Stale);
        }
        self.admit_inner(
            publication.id,
            Some(publication.generation),
            Some(publication.profile),
            peer,
            now,
        )
    }

    fn admit_inner(
        &self,
        id: Id,
        generation: Option<u64>,
        profile: Option<BootstrapProfile>,
        peer: Peer,
        now: Instant,
    ) -> Result<Permit, Error> {
        let mut inner = self.lock()?;
        if inner.closed {
            return Err(Error::Closed);
        }
        let now = inner.time(now);
        let entry = inner.entries.get(&id).ok_or(Error::Unknown)?;
        if generation.is_some_and(|expected| expected != entry.generation)
            || profile.is_some_and(|expected| expected != entry.profile)
        {
            return Err(Error::Stale);
        }
        inner.trim_starts(now);
        // Dividing before comparing avoids overflow in reservation accounting.
        let memory_slots = inner.limits.memory_kib / KSF_MEMORY_KIB as usize;
        if inner.workers >= inner.limits.workers || inner.workers >= memory_slots {
            return Err(Error::Busy);
        }
        if inner.starts.len() >= inner.limits.starts {
            return Err(Error::GlobalRateLimited);
        }
        let entry = inner.entries.get_mut(&id).ok_or(Error::Unknown)?;
        let attempt = entry.invitation.begin_auth(now, peer)?;
        let session = Session {
            owner: Arc::downgrade(&self.inner),
            id,
            generation: entry.generation,
            profile: entry.profile,
            attempt,
        };
        inner.workers += 1;
        inner.starts.push_back(now);
        drop(inner);
        Ok(Permit {
            inner: self.inner.clone(),
            session: Some(session),
        })
    }

    fn with_session<T>(
        &self,
        session: &Session,
        now: Instant,
        action: impl FnOnce(&mut Lifecycle, Instant, Attempt<Id, Peer>) -> Result<T, LifecycleError>,
    ) -> Result<T, Error> {
        if !session.owner.ptr_eq(&Arc::downgrade(&self.inner)) {
            return Err(Error::Stale);
        }
        let mut inner = self.lock()?;
        let now = inner.time(now);
        let entry = inner.entry_for(session)?;
        let result = action(&mut entry.invitation, now, session.attempt);
        drop(inner);
        result.map_err(Into::into)
    }

    pub fn confirm(
        &self,
        session: &Session,
        now: Instant,
        party: Party,
        allow: bool,
    ) -> Result<(), Error> {
        self.with_session(session, now, |invite, now, attempt| {
            invite.confirm(now, attempt, party, allow)
        })
    }

    pub fn accept(&self, session: &Session, now: Instant) -> Result<(), Error> {
        self.with_session(session, now, Lifecycle::accept)
    }

    pub fn fail_handoff(&self, session: &Session, now: Instant) -> Result<(), Error> {
        self.with_session(session, now, Lifecycle::fail_handoff)
    }

    // Only the verified receipt path uses this bridge. Do not expose the
    // retry transition to the control adapter without trusted outcome evidence.
    #[cfg(test)]
    pub fn complete_delivery(&self, session: &Session, now: Instant) -> Result<(), Error> {
        self.finish_core(session, now, CoreOutcome::Completed)
    }

    // One bounded local policy grant for an already accepted session.
    // A signed peer request is not proof of the peer's actual Core outcome.
    // Keep Accepted(active=true); do not create another handoff or infer
    // Cancelled/RetryableFailure. Serialize with revoke/expiry under the
    // same Registry lock, and consume the grant even if its delivery fails.
    #[cfg(any(test, feature = "invitation"))]
    pub fn grant_resume(&self, session: &Session, now: Instant) -> Result<(), Error> {
        if !session.owner.ptr_eq(&Arc::downgrade(&self.inner)) {
            return Err(Error::Stale);
        }
        let mut inner = self.lock()?;
        let now = inner.time(now);
        let entry = inner.entry_for(session)?;
        if !entry.profile.permits_legacy_resume() {
            return Err(Error::ProfileUnavailable);
        }
        entry.invitation.check(now)?;
        match entry.invitation.state {
            State::Accepted {
                session: current,
                active: true,
            } if current == session.attempt => {}
            State::Accepted {
                session: current, ..
            } if current != session.attempt => {
                return Err(LifecycleError::WrongSession.into());
            }
            _ => return Err(LifecycleError::OutOfOrder.into()),
        }
        if entry.resume_granted {
            return Err(LifecycleError::Used.into());
        }
        entry.resume_granted = true;
        drop(inner);
        Ok(())
    }

    #[cfg(test)]
    fn finish_core(
        &self,
        session: &Session,
        now: Instant,
        outcome: CoreOutcome,
    ) -> Result<(), Error> {
        self.with_session(session, now, |invite, now, attempt| {
            invite.finish_core(now, attempt, outcome)
        })
    }

    #[cfg(test)]
    fn retry(&self, session: &Session, now: Instant) -> Result<(), Error> {
        self.with_session(session, now, Lifecycle::retry)
    }

    #[cfg(test)]
    pub fn revoke(&self, id: Id, now: Instant) -> Result<(), Error> {
        let mut inner = self.lock()?;
        let now = inner.time(now);
        let entry = inner.entries.get_mut(&id).ok_or(Error::Unknown)?;
        let result = entry.invitation.revoke(now);
        drop(inner);
        result.map_err(Into::into)
    }

    pub fn revoke_owned(&self, publication: &Publication, now: Instant) -> Result<(), Error> {
        if !publication.owner.ptr_eq(&Arc::downgrade(&self.inner)) {
            return Err(Error::Stale);
        }
        let mut inner = self.lock()?;
        let now = inner.time(now);
        let entry = inner
            .entries
            .get_mut(&publication.id)
            .ok_or(Error::Unknown)?;
        if entry.generation != publication.generation || entry.profile != publication.profile {
            return Err(Error::Stale);
        }
        let result = entry.invitation.revoke(now);
        drop(inner);
        result.map_err(Into::into)
    }

    pub fn check_accepted(&self, session: &Session, now: Instant) -> Result<(), Error> {
        self.with_session(session, now, |invite, now, attempt| {
            invite.check(now)?;
            match invite.state {
                State::Accepted {
                    session,
                    active: true,
                } if session == attempt => Ok(()),
                _ => Err(LifecycleError::WrongSession),
            }
        })
    }

    pub fn check_authenticated(&self, session: &Session, now: Instant) -> Result<(), Error> {
        self.with_session(session, now, |invite, now, attempt| {
            invite.check(now)?;
            match invite.state {
                State::Authenticated { session, .. } if session == attempt => Ok(()),
                _ => Err(LifecycleError::WrongSession),
            }
        })
    }

    pub fn reap(&self, now: Instant) -> Result<usize, Error> {
        let mut inner = self.lock()?;
        let now = inner.time(now);
        inner.trim_starts(now);
        Ok(inner.reap(now))
    }

    // Shutdown stops future admissions immediately. Running workers remain
    // accounted for until they return; shutdown is not a worker join.
    pub fn close(&self, now: Instant) -> Result<(), Error> {
        let mut inner = self.lock()?;
        let now = inner.time(now);
        inner.closed = true;
        for entry in inner.entries.values_mut() {
            let _ = entry.invitation.revoke(now);
        }
        drop(inner);
        Ok(())
    }
}

impl Permit {
    pub fn check_pending(&self, now: Instant) -> Result<(), Error> {
        let session = self.session.as_ref().ok_or(Error::Stale)?;
        let mut inner = self.inner.lock().map_err(|_| Error::Poisoned)?;
        let now = inner.time(now);
        let entry = inner.entry_for(session)?;
        entry.invitation.check(now)?;
        if entry.invitation.pending != Some(session.attempt) {
            return Err(LifecycleError::WrongSession.into());
        }
        drop(inner);
        Ok(())
    }

    pub fn finish(mut self, now: Instant, outcome: Authentication) -> Result<Session, Error> {
        let session = self.session.take().expect("unsettled permit");
        let mut inner = self.inner.lock().map_err(|_| Error::Poisoned)?;
        let now = inner.time(now);
        inner.release();
        let entry = inner.entry_for(&session)?;
        entry
            .invitation
            .finish_auth(now, session.attempt, outcome)?;
        drop(inner);
        Ok(session)
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        let Some(session) = self.session.take() else {
            return;
        };
        // Poison is fail-closed: subsequent operations also refuse access.
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        let now = inner.time(Instant::now());
        inner.release();
        // An abandoned admission consumes a failed attempt when still live.
        // A stale worker cannot change a replacement entry or revive a terminal.
        if let Ok(entry) = inner.entry_for(&session) {
            let _ = entry
                .invitation
                .finish_auth(now, session.attempt, Authentication::Failed);
        }
    }
}

#[cfg(test)]
mod tests;
