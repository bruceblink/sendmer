//! Local publication and authentication ownership candidate.
//!
//! No listener, Ticket handoff or Core access.
//! A KSF permit stays in the actual authentication state until settlement.
use crate::invitation::{
    ApprovalTranscript, Context, Error, Sender, SenderPending,
    bootstrap::{BootstrapProfile, Offer, PublishedOffer, SenderAttempt},
    lifecycle::{
        Authentication, DEFAULT_TTL, Error as LifecycleError,
        registry::{Error as RegistryError, Limits, Permit, Publication, Registry, Session},
    },
    short_code::ShortCode,
    verify_proof,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdmissionError {
    Crypto(Error),
    Capacity,
    RateLimited,
    Expired,
    Revoked,
    Rejected,
    Used,
    Closed,
    State,
}

impl From<Error> for AdmissionError {
    fn from(error: Error) -> Self {
        Self::Crypto(error)
    }
}

impl From<RegistryError> for AdmissionError {
    fn from(error: RegistryError) -> Self {
        match error {
            RegistryError::Full
            | RegistryError::Busy
            | RegistryError::Lifecycle(LifecycleError::Busy) => Self::Capacity,
            RegistryError::GlobalRateLimited
            | RegistryError::Lifecycle(LifecycleError::RateLimited) => Self::RateLimited,
            RegistryError::Lifecycle(LifecycleError::Expired) => Self::Expired,
            RegistryError::Lifecycle(LifecycleError::Revoked) => Self::Revoked,
            RegistryError::Lifecycle(LifecycleError::UserRejected) => Self::Rejected,
            RegistryError::Lifecycle(LifecycleError::Used) => Self::Used,
            RegistryError::Closed => Self::Closed,
            RegistryError::ProfileUnavailable => Self::State,
            _ => Self::State,
        }
    }
}

pub struct AdmissionOwner {
    registry: Registry,
}

impl AdmissionOwner {
    pub fn new() -> Result<Self, AdmissionError> {
        Ok(Self {
            registry: Registry::new_live(Limits::default())?,
        })
    }

    pub fn publish(&self, port: u16) -> Result<PublishedInvitation<'_>, AdmissionError> {
        self.publish_for(port, DEFAULT_TTL.as_millis() as u64)
    }

    pub fn publish_for(
        &self,
        port: u16,
        ttl_ms: u64,
    ) -> Result<PublishedInvitation<'_>, AdmissionError> {
        self.publish_for_profile(port, ttl_ms, BootstrapProfile::Legacy)
    }

    pub(super) fn publish_for_profile(
        &self,
        port: u16,
        ttl_ms: u64,
        profile: BootstrapProfile,
    ) -> Result<PublishedInvitation<'_>, AdmissionError> {
        let start = Instant::now();
        let wall_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| AdmissionError::State)?
            .as_millis()
            .try_into()
            .map_err(|_| AdmissionError::State)?;
        self.publish_at_for_profile(port, ttl_ms, start, wall_ms, profile)
    }

    #[cfg(test)]
    fn publish_at(
        &self,
        port: u16,
        ttl_ms: u64,
        start: Instant,
        wall_ms: u64,
    ) -> Result<PublishedInvitation<'_>, AdmissionError> {
        self.publish_at_for_profile(port, ttl_ms, start, wall_ms, BootstrapProfile::Legacy)
    }

    fn publish_at_for_profile(
        &self,
        port: u16,
        ttl_ms: u64,
        start: Instant,
        wall_ms: u64,
        profile: BootstrapProfile,
    ) -> Result<PublishedInvitation<'_>, AdmissionError> {
        let offer = PublishedOffer::new_for_profile(wall_ms, ttl_ms, port, profile)?;
        let deadline = start
            .checked_add(Duration::from_millis(ttl_ms))
            .ok_or(AdmissionError::Expired)?;
        let code = ShortCode::generate()?;
        let publication = self.registry.register_owned_for_profile(
            *offer.offer().invitation_id(),
            start,
            Duration::from_millis(ttl_ms),
            Instant::now(),
            profile,
        )?;
        Ok(PublishedInvitation {
            owner: self,
            publication,
            offer,
            code,
            deadline,
        })
    }

    /// Stop admissions and revoke live records; not a worker join.
    pub fn close(&self) -> Result<(), AdmissionError> {
        self.registry.close(Instant::now()).map_err(Into::into)
    }

    pub fn reap_expired(&self) -> Result<usize, AdmissionError> {
        self.registry.reap(Instant::now()).map_err(Into::into)
    }
}

impl Drop for AdmissionOwner {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

pub struct PublishedInvitation<'a> {
    owner: &'a AdmissionOwner,
    publication: Publication,
    offer: PublishedOffer,
    code: ShortCode,
    deadline: Instant,
}

impl PublishedInvitation<'_> {
    pub(crate) const fn deadline(&self) -> Instant {
        self.deadline
    }

    pub const fn offer(&self) -> &Offer {
        self.offer.offer()
    }

    pub(super) const fn profile(&self) -> BootstrapProfile {
        self.offer.offer().profile()
    }

    /// Explicit trusted local presentation; never part of public offer bytes.
    pub const fn short_code(&self) -> &ShortCode {
        &self.code
    }

    pub fn revoke(&self) -> Result<(), AdmissionError> {
        self.owner
            .registry
            .revoke_owned(&self.publication, Instant::now())
            .map_err(Into::into)
    }

    /// The bounded hello and signature prove possession of the proposed
    /// receiver key, not user consent. Admission precedes expensive KSF.
    pub fn admit(
        &self,
        hello: &[u8],
        pa: &[u8],
        signature: &[u8],
    ) -> Result<Admitted<'_>, AdmissionError> {
        let attempt = self.offer.bind_hello(hello)?;
        attempt.verify_receiver_share(pa, signature)?;
        let ctx = attempt.context();
        let permit = self.owner.registry.admit_owned(
            &self.publication,
            (ctx.receiver_id, ctx.attempt_id),
            Instant::now(),
        )?;
        Ok(Admitted {
            publication: self,
            attempt,
            permit,
            pa: pa.try_into().map_err(|_| Error::InvalidShare)?,
        })
    }
}

impl Drop for PublishedInvitation<'_> {
    fn drop(&mut self) {
        let _ = self.revoke();
    }
}

/// Unique permit owner. Moving this state moves the reservation.
pub struct Admitted<'a> {
    publication: &'a PublishedInvitation<'a>,
    attempt: SenderAttempt<'a>,
    permit: Permit,
    pa: [u8; 65],
}

impl<'a> Admitted<'a> {
    /// Recheck the monotonic state before and after the actual KSF. Stop
    /// requests cannot preempt Argon2 or release its running reservation.
    pub fn start(self) -> Result<([u8; 65], [u8; 64], AwaitingMac<'a>), AdmissionError> {
        self.permit.check_pending(Instant::now())?;
        let (pb, sender) = self.attempt.start_pake(&self.publication.code)?;
        let pb: [u8; 65] = pb.try_into().map_err(|_| Error::InvalidShare)?;
        let pending = sender.finish(&self.pa)?;
        let signature = self.attempt.sign_share(&self.pa, &pb)?;
        self.permit.check_pending(Instant::now())?;
        Ok((
            pb,
            signature,
            AwaitingMac {
                admitted: self,
                pb,
                pending,
            },
        ))
    }
}

pub struct AwaitingMac<'a> {
    admitted: Admitted<'a>,
    pb: [u8; 65],
    pending: SenderPending,
}

impl<'a> AwaitingMac<'a> {
    pub fn confirm(self, ca: &[u8]) -> Result<([u8; 32], AwaitingReady<'a>), AdmissionError> {
        self.admitted.permit.check_pending(Instant::now())?;
        let ca: [u8; 32] = ca.try_into().map_err(|_| Error::Confirmation)?;
        let cb: [u8; 32] = self
            .pending
            .confirmation()
            .try_into()
            .map_err(|_| Error::Confirmation)?;
        let sender = self.pending.confirm(&ca)?;
        self.admitted.permit.check_pending(Instant::now())?;
        Ok((
            cb,
            AwaitingReady {
                admitted: self.admitted,
                pb: self.pb,
                ca,
                cb,
                sender,
            },
        ))
    }
}

pub struct AwaitingReady<'a> {
    admitted: Admitted<'a>,
    pb: [u8; 65],
    ca: [u8; 32],
    cb: [u8; 32],
    sender: Sender,
}

impl<'a> AwaitingReady<'a> {
    pub fn verify(self, ready: &[u8]) -> Result<Authenticated<'a>, AdmissionError> {
        let context = self.admitted.attempt.context();
        self.admitted.permit.check_pending(Instant::now())?;
        verify_proof(
            &context.receiver_id,
            context,
            3,
            &[&self.admitted.pa, &self.pb, &self.ca, &self.cb],
            ready,
        )?;
        let session = self
            .admitted
            .permit
            .finish(Instant::now(), Authentication::Verified)?;
        Ok(Authenticated {
            publication: self.admitted.publication,
            context: context.clone(),
            session,
            sender: Some(self.sender),
            transcript: ApprovalTranscript {
                pa: self.admitted.pa,
                pb: self.pb,
                ca: self.ca,
                cb: self.cb,
            },
        })
    }
}

/// Authenticated, not authorized. No application key or Ticket access.
/// Dropping this unfinished session conservatively revokes the publication.
pub struct Authenticated<'a> {
    publication: &'a PublishedInvitation<'a>,
    context: Context,
    session: Session,
    sender: Option<Sender>,
    transcript: ApprovalTranscript,
}

impl Authenticated<'_> {
    pub fn context(&self) -> Result<&Context, AdmissionError> {
        self.publication
            .owner
            .registry
            .check_authenticated(&self.session, Instant::now())?;
        Ok(&self.context)
    }
}

impl Drop for Authenticated<'_> {
    fn drop(&mut self) {
        let _ = self.publication.revoke();
    }
}

pub mod consent;

#[cfg(test)]
mod tests;
