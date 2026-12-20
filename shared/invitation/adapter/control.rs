//! Bounded manual-address TCP control for the independent invitation adapter.
//!
//! The caller owns scheduling and must use one service owner. No detached
//! workers, implicit listener or default approval.
//! Optional Core composition owns preparation, one-shot delivery and receive.
mod budget;
#[cfg(feature = "invitation")]
pub mod prepare;
mod wire;

use crate::invitation::{
    Error, Sealed,
    admission::{
        AdmissionError, AdmissionOwner, Authenticated, PublishedInvitation,
        consent::{
            Authorized, ConfirmationView, DIRECTORY_SUMMARY_BYTES, Decision, DirectoryAuthorized,
            DirectoryConfirmationView, DirectoryReceiverAuthorized, DirectorySummary, FileSummary,
            ReceiverAuthenticated, ReceiverAuthorized, SUMMARY_BYTES,
        },
    },
    bootstrap::{BootstrapProfile, HELLO_BYTES, OFFER_BYTES, Offer, PinnedOffer},
    short_code::ShortCode,
};
#[cfg(feature = "invitation")]
pub use budget::MAX_SHARES;
use budget::{Budget, Resource};
pub use budget::{KSF_BUDGET_KIB, MAX_CONNECTIONS, MAX_KSF_WORK};
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wire::{Kind, Wire, io_error};

pub(crate) fn fixed_header(magic: &[u8; 4], kind: u8, body_len: u32) -> [u8; 9] {
    let mut header = [0; 9];
    header[..4].copy_from_slice(magic);
    header[4] = kind;
    header[5..].copy_from_slice(&body_len.to_be_bytes());
    header
}

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_SESSION: Duration = Duration::from_secs(1800);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlError {
    Admission(AdmissionError),
    Capacity,
    Closed,
    Revoked,
    Timeout,
    Frame,
    Io,
    State,
    #[cfg(feature = "invitation")]
    ResumeDisabled,
    #[cfg(feature = "invitation")]
    Core,
    #[cfg(feature = "invitation")]
    Cleanup,
    #[cfg(feature = "invitation")]
    InvalidSource,
}

impl From<AdmissionError> for ControlError {
    fn from(error: AdmissionError) -> Self {
        Self::Admission(error)
    }
}

impl From<Error> for ControlError {
    fn from(error: Error) -> Self {
        Self::Admission(error.into())
    }
}

pub struct ControlOwner {
    admission: AdmissionOwner,
    budget: Budget,
}

impl ControlOwner {
    pub fn new() -> Result<Self, ControlError> {
        Ok(Self {
            admission: AdmissionOwner::new()?,
            budget: Budget::default(),
        })
    }

    // A test-only observation of the real resource counters. No lease
    // can be created or released through this fixture.
    #[cfg(all(test, feature = "invitation", unix))]
    pub fn fixture_usage(&self) -> (usize, usize, usize) {
        let (connections, ksf) = self.budget.usage();
        (connections, ksf, self.budget.shares())
    }

    /// Bind only the explicitly chosen local address. Port zero requests
    /// an OS-selected port; the offer always contains the actual port.
    pub fn listen(
        &self,
        address: SocketAddr,
        ttl_ms: u64,
    ) -> Result<PublishedControl<'_>, ControlError> {
        self.listen_for_profile(address, ttl_ms, BootstrapProfile::Legacy)
    }

    /// Publish through a trusted local profile choice. This internal entry
    /// does not add a user-facing profile selector.
    pub(super) fn listen_for_profile(
        &self,
        address: SocketAddr,
        ttl_ms: u64,
        profile: BootstrapProfile,
    ) -> Result<PublishedControl<'_>, ControlError> {
        self.budget.check()?;
        let listener = TcpListener::bind(address).map_err(|e| io_error(&e))?;
        listener.set_nonblocking(true).map_err(|e| io_error(&e))?;
        let address = listener.local_addr().map_err(|e| io_error(&e))?;
        let publication = self
            .admission
            .publish_for_profile(address.port(), ttl_ms, profile)?;
        self.budget.check()?;
        Ok(PublishedControl {
            owner: self,
            listener,
            publication,
            address,
            stopped: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Connect to a manually selected endpoint using an independently
    /// trusted full pin. No automatic trust of a network-reported pin.
    pub fn connect(
        &self,
        address: SocketAddr,
        pin: &[u8; 32],
        code: &ShortCode,
    ) -> Result<ReceiverControl<'_>, ControlError> {
        self.connect_for_profile(address, pin, code, BootstrapProfile::Legacy)
    }

    /// Connect using the profile selected by trusted local input. The peer's
    /// Offer cannot select or change this parser.
    pub(super) fn connect_for_profile(
        &self,
        address: SocketAddr,
        pin: &[u8; 32],
        code: &ShortCode,
        profile: BootstrapProfile,
    ) -> Result<ReceiverControl<'_>, ControlError> {
        let started = Instant::now();
        let absolute = started
            .checked_add(MAX_SESSION)
            .ok_or(ControlError::Timeout)?;
        let lease = self.budget.acquire(Resource::Connection)?;
        let socket =
            TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(|e| io_error(&e))?;
        let mut wire = Wire::new_for_profile(
            socket,
            &self.budget,
            None,
            lease,
            absolute,
            started,
            profile,
        )?;
        let offer_bytes = wire.read::<OFFER_BYTES>(Kind::Offer)?;
        let offer = Offer::parse_profile(profile, &offer_bytes)?;
        if offer.control_port() != address.port() {
            return Err(Error::Offer.into());
        }
        let observed = Instant::now();
        let now = wall_ms()?;
        let remaining = offer
            .expires_at_ms()
            .checked_sub(now)
            .ok_or(ControlError::Timeout)?;
        if remaining == 0 || remaining > MAX_SESSION.as_millis() as u64 {
            return Err(ControlError::Timeout);
        }
        wire.tighten(
            observed
                .checked_add(Duration::from_millis(remaining))
                .ok_or(ControlError::Timeout)?,
        );
        let attempt =
            PinnedOffer::parse_for_profile(profile, &offer_bytes, pin, now)?.begin(now)?;
        let ksf = self.budget.acquire(Resource::Ksf)?;
        wire.check()?;
        let (request, handshake) = attempt.start_confirmation(code)?;
        wire.write(Kind::Hello, &request.hello)?;
        wire.write(
            Kind::ReceiverShare,
            &share_frame(&request.share, &request.signature),
        )?;
        let peer = wire.read::<129>(Kind::SenderShare)?;
        let (ca, awaiting) = handshake.finish(&peer[..65], &peer[65..])?;
        wire.write(Kind::ReceiverMac, &ca)?;
        let cb = wire.read::<32>(Kind::SenderMac)?;
        let (ready, auth) = awaiting.confirm(&cb)?;
        wire.write(Kind::Ready, &ready)?;
        wire.authenticated()?;
        drop(ksf);
        wire.require_profile_delivery()?;
        Ok(ReceiverControl { auth, wire })
    }

    /// Cooperative stop. Active operations observe it on their next I/O
    /// or state boundary; their leases are not released by this call.
    pub fn close(&self) -> Result<(), ControlError> {
        self.budget.close();
        self.admission.close().map_err(Into::into)
    }
}

fn wall_ms() -> Result<u64, ControlError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| ControlError::State)?
        .as_millis()
        .try_into()
        .map_err(|_| ControlError::State)
}

fn share_frame(share: &[u8; 65], signature: &[u8; 64]) -> [u8; 129] {
    let mut bytes = [0; 129];
    bytes[..65].copy_from_slice(share);
    bytes[65..].copy_from_slice(signature);
    bytes
}

pub struct PublishedControl<'a> {
    owner: &'a ControlOwner,
    listener: TcpListener,
    publication: PublishedInvitation<'a>,
    address: SocketAddr,
    stopped: Arc<AtomicBool>,
}

impl PublishedControl<'_> {
    pub const fn local_addr(&self) -> SocketAddr {
        self.address
    }
    pub const fn offer(&self) -> &Offer {
        self.publication.offer()
    }
    pub const fn short_code(&self) -> &ShortCode {
        self.publication.short_code()
    }

    pub fn revoke(&self) -> Result<(), ControlError> {
        // Linearize revocation in the Registry before stopping the Wire
        // and Worker. Otherwise their cleanup can consume the accepted
        // authorization as Used before the revoke transition gets its lock.
        let result = self.publication.revoke();
        // A late, unsuccessful revoke must not cancel a share whose
        // authenticated receipt has already consumed its authorization.
        if result != Err(AdmissionError::Used) {
            self.stopped.store(true, Ordering::Release);
        }
        result.map_err(Into::into)
    }

    /// One nonblocking accept tick. Reserve before accept, never spawn a
    /// worker or accept an extra socket when the service budget is full.
    pub fn poll(&self) -> Result<Option<Incoming<'_>>, ControlError> {
        self.owner.budget.check()?;
        if self.stopped.load(Ordering::Acquire) {
            return Err(ControlError::Revoked);
        }
        let started = Instant::now();
        let deadline = self.publication.deadline();
        if started >= deadline {
            return Err(ControlError::Timeout);
        }
        let lease = self.owner.budget.acquire(Resource::Connection)?;
        match self.listener.accept() {
            Ok((socket, _)) => {
                let wire = Wire::new_for_profile(
                    socket,
                    &self.owner.budget,
                    Some(&self.stopped),
                    lease,
                    deadline,
                    started,
                    self.publication.profile(),
                )?;
                Ok(Some(Incoming {
                    publication: &self.publication,
                    budget: &self.owner.budget,
                    wire,
                }))
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(io_error(&e)),
        }
    }
}

pub struct Incoming<'a> {
    publication: &'a PublishedInvitation<'a>,
    budget: &'a Budget,
    wire: Wire<'a>,
}

impl<'a> Incoming<'a> {
    pub fn authenticate(mut self) -> Result<SenderControl<'a>, ControlError> {
        self.wire
            .write(Kind::Offer, &self.publication.offer().encode())?;
        let hello = self.wire.read::<HELLO_BYTES>(Kind::Hello)?;
        let peer = self.wire.read::<129>(Kind::ReceiverShare)?;
        // Shared transport KSF budget includes both local roles. The
        // original sender Registry additionally enforces per-invite rates.
        let ksf = self.budget.acquire(Resource::Ksf)?;
        self.wire.check()?;
        let admitted = self.publication.admit(&hello, &peer[..65], &peer[65..])?;
        let (pb, signature, awaiting) = admitted.start()?;
        self.wire
            .write(Kind::SenderShare, &share_frame(&pb, &signature))?;
        let ca = self.wire.read::<32>(Kind::ReceiverMac)?;
        let (cb, ready) = awaiting.confirm(&ca)?;
        self.wire.write(Kind::SenderMac, &cb)?;
        let proof = self.wire.read::<64>(Kind::Ready)?;
        let auth = ready.verify(&proof)?;
        self.wire.authenticated()?;
        drop(ksf);
        self.wire.require_profile_delivery()?;
        Ok(SenderControl {
            auth,
            wire: self.wire,
        })
    }
}

pub struct SenderControl<'a> {
    auth: Authenticated<'a>,
    wire: Wire<'a>,
}

impl<'a> SenderControl<'a> {
    pub fn check_live(&self) -> Result<(), ControlError> {
        self.wire.require_profile_delivery()?;
        self.wire.boundary()?;
        self.auth.context()?;
        Ok(())
    }

    /// Summary must come from trusted local preparation. The actual
    /// SendHandle binding is the next release slice.
    pub fn confirm(
        mut self,
        summary: FileSummary,
        local: impl FnOnce(&ConfirmationView) -> Decision,
    ) -> Result<SenderReservation<'a>, ControlError> {
        self.check_live()?;
        let (sealed, sender) = self.auth.prepare_summary(summary)?;
        let mut body = [0; 12 + SUMMARY_BYTES + crate::invitation::TAG_BYTES];
        body[..12].copy_from_slice(&sealed.nonce);
        if sealed.ciphertext.len() != body.len() - 12 {
            return Err(ControlError::Frame);
        }
        body[12..].copy_from_slice(&sealed.ciphertext);
        self.wire.write(Kind::Summary, &body)?;
        let (approval, next) = sender.decide(local)?;
        self.wire.write(Kind::SenderApproval, &approval)?;
        let next = next.ok_or(AdmissionError::Rejected)?;
        let response = self.wire.read::<65>(Kind::ReceiverApproval)?;
        let authorization = next.authorize(&response)?;
        self.wire.boundary()?;
        authorization.check_live()?;
        Ok(SenderReservation {
            authorization,
            wire: self.wire,
        })
    }

    /// 使用真实 TM1 目录摘要完成独立的双方确认流程。
    pub fn confirm_directory(
        mut self,
        summary: DirectorySummary,
        local: impl FnOnce(&DirectoryConfirmationView) -> Decision,
    ) -> Result<SenderDirectoryReservation<'a>, ControlError> {
        self.check_live()?;
        let (sealed, sender) = self.auth.prepare_directory_summary(summary)?;
        let mut body = [0; 12 + DIRECTORY_SUMMARY_BYTES + crate::invitation::TAG_BYTES];
        body[..12].copy_from_slice(&sealed.nonce);
        if sealed.ciphertext.len() != body.len() - 12 {
            return Err(ControlError::Frame);
        }
        body[12..].copy_from_slice(&sealed.ciphertext);
        self.wire.write(Kind::DirectorySummary, &body)?;
        let (approval, next) = sender.decide(local)?;
        self.wire.write(Kind::SenderApproval, &approval)?;
        let next = next.ok_or(AdmissionError::Rejected)?;
        let response = self.wire.read::<65>(Kind::ReceiverApproval)?;
        let authorization = next.authorize(&response)?;
        self.wire.boundary()?;
        authorization.check_live()?;
        Ok(SenderDirectoryReservation {
            authorization,
            wire: self.wire,
        })
    }
}

pub struct ReceiverControl<'a> {
    auth: ReceiverAuthenticated,
    wire: Wire<'a>,
}

impl<'a> ReceiverControl<'a> {
    pub fn confirm(
        mut self,
        max_bytes: u64,
        local: impl FnOnce(&ConfirmationView) -> Decision,
    ) -> Result<ReceiverReservation<'a>, ControlError> {
        self.wire.require_profile_delivery()?;
        let body = self
            .wire
            .read::<{ 12 + SUMMARY_BYTES + crate::invitation::TAG_BYTES }>(Kind::Summary)?;
        let sealed = Sealed {
            nonce: body[..12].try_into().map_err(|_| ControlError::Frame)?,
            ciphertext: body[12..].to_vec(),
        };
        let receiver = self.auth.receive_summary(sealed, max_bytes)?;
        let approval = self.wire.read::<65>(Kind::SenderApproval)?;
        self.wire.check()?;
        let (response, next) = receiver.decide(&approval, local)?;
        self.wire.write(Kind::ReceiverApproval, &response)?;
        let authorization = next.ok_or(AdmissionError::Rejected)?;
        Ok(ReceiverReservation {
            authorization,
            wire: self.wire,
        })
    }

    /// 接收目录摘要并按本地条目、文件、字节和清单配额完成确认。
    pub fn confirm_directory(
        mut self,
        max_entries: u64,
        max_files: u64,
        max_total_size_bytes: u64,
        max_manifest_bytes: u64,
        local: impl FnOnce(&DirectoryConfirmationView) -> Decision,
    ) -> Result<ReceiverDirectoryReservation<'a>, ControlError> {
        self.wire.require_profile_delivery()?;
        let body = self
            .wire
            .read::<{ 12 + DIRECTORY_SUMMARY_BYTES + crate::invitation::TAG_BYTES }>(
                Kind::DirectorySummary,
            )?;
        let sealed = Sealed {
            nonce: body[..12].try_into().map_err(|_| ControlError::Frame)?,
            ciphertext: body[12..].to_vec(),
        };
        let receiver = self.auth.receive_directory_summary(
            sealed,
            max_entries,
            max_files,
            max_total_size_bytes,
            max_manifest_bytes,
        )?;
        let approval = self.wire.read::<65>(Kind::SenderApproval)?;
        self.wire.check()?;
        let (response, next) = receiver.decide(&approval, local)?;
        self.wire.write(Kind::ReceiverApproval, &response)?;
        let authorization = next.ok_or(AdmissionError::Rejected)?;
        Ok(ReceiverDirectoryReservation {
            authorization,
            wire: self.wire,
        })
    }
}

/// The original control connection and authorization remain owned together.
/// The lower-level reservation exposes no bearer Ticket. Only the prepared
/// Core composition can execute the consuming handoff.
pub struct SenderReservation<'a> {
    authorization: Authorized<'a>,
    wire: Wire<'a>,
}

impl SenderReservation<'_> {
    pub const fn summary(&self) -> FileSummary {
        self.authorization.summary()
    }
    pub fn check_live(&self) -> Result<(), ControlError> {
        self.wire.boundary()?;
        self.authorization.check_live().map_err(Into::into)
    }
}

/// 已确认的目录摘要和原始控制连接，仍不暴露 Ticket。
pub struct SenderDirectoryReservation<'a> {
    authorization: DirectoryAuthorized<'a>,
    wire: Wire<'a>,
}

impl SenderDirectoryReservation<'_> {
    pub const fn summary(&self) -> DirectorySummary {
        self.authorization.summary()
    }

    pub fn check_live(&self) -> Result<(), ControlError> {
        self.wire.boundary()?;
        self.authorization.check_live().map_err(Into::into)
    }
}

pub struct ReceiverReservation<'a> {
    authorization: ReceiverAuthorized,
    wire: Wire<'a>,
}

impl ReceiverReservation<'_> {
    /// Local decision only; not evidence of sender acceptance or delivery.
    pub fn view(&self) -> Result<ConfirmationView, ControlError> {
        self.wire.boundary()?;
        self.authorization.view().map_err(Into::into)
    }
}

pub struct ReceiverDirectoryReservation<'a> {
    authorization: DirectoryReceiverAuthorized,
    wire: Wire<'a>,
}

impl ReceiverDirectoryReservation<'_> {
    pub fn view(&self) -> Result<DirectoryConfirmationView, ControlError> {
        self.wire.boundary()?;
        self.authorization.view().map_err(Into::into)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub mod recovery_candidate;
