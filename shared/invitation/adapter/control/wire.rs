//! Fixed-size, ordered candidate TCP frames. No peer-sized allocation.
//! A single owner controls the socket and its connection lease.
use super::{
    ControlError,
    budget::{Budget, Lease},
    fixed_header,
};
use crate::invitation::bootstrap::{BootstrapProfile, HELLO_BYTES, OFFER_BYTES};
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const LEGACY_MAGIC: &[u8; 4] = b"SMI3";
#[cfg(test)]
const DIRECTORY_MAGIC: &[u8; 4] = b"SMI5";
#[cfg(test)]
const RECOVERY_MAGIC: &[u8; 4] = b"SMI4";
const HEADER_BYTES: usize = 9;
const POLL: Duration = Duration::from_millis(10);
pub(super) const AUTH_WINDOW: Duration = Duration::from_secs(30);

#[derive(Clone, Copy)]
#[repr(u8)]
pub(super) enum Kind {
    ReceiverShare = 1,
    SenderShare = 2,
    ReceiverMac = 3,
    SenderMac = 4,
    Ready = 5,
    SenderApproval = 7,
    ReceiverApproval = 8,
    Summary = 9,
    #[cfg(feature = "invitation")]
    Receipt = 10,
    #[cfg(feature = "invitation")]
    ResumeRequest = 11,
    #[cfg(feature = "invitation")]
    ResumeGrant = 12,
    Offer = 13,
    Hello = 14,
    DirectorySummary = 15,
}

impl Kind {
    const fn len(self) -> usize {
        match self {
            Self::ReceiverShare | Self::SenderShare => 129,
            Self::ReceiverMac | Self::SenderMac => 32,
            Self::Ready => 64,
            #[cfg(feature = "invitation")]
            Self::Receipt | Self::ResumeRequest | Self::ResumeGrant => 64,
            Self::SenderApproval | Self::ReceiverApproval => 65,
            Self::Summary => {
                12 + crate::invitation::admission::consent::SUMMARY_BYTES
                    + crate::invitation::TAG_BYTES
            }
            Self::DirectorySummary => {
                12 + crate::invitation::admission::consent::DIRECTORY_SUMMARY_BYTES
                    + crate::invitation::TAG_BYTES
            }
            Self::Offer => OFFER_BYTES,
            Self::Hello => HELLO_BYTES,
        }
    }

    const fn len_for_profile(self, profile: BootstrapProfile) -> Option<usize> {
        match profile {
            BootstrapProfile::Legacy => Some(self.len()),
            #[cfg(test)]
            BootstrapProfile::DirectoryV1 => match self {
                Self::Summary => None,
                #[cfg(feature = "invitation")]
                Self::Receipt | Self::ResumeRequest | Self::ResumeGrant => None,
                _ => Some(self.len()),
            },
            #[cfg(test)]
            BootstrapProfile::RecoveryV1 => Some(self.len()),
        }
    }

    pub(super) fn header_for_profile(
        self,
        profile: BootstrapProfile,
    ) -> Option<[u8; HEADER_BYTES]> {
        let magic = match profile {
            BootstrapProfile::Legacy => LEGACY_MAGIC,
            #[cfg(test)]
            BootstrapProfile::DirectoryV1 => DIRECTORY_MAGIC,
            #[cfg(test)]
            BootstrapProfile::RecoveryV1 => RECOVERY_MAGIC,
        };
        let length = self.len_for_profile(profile)?;
        Some(fixed_header(magic, self as u8, length as u32))
    }

    #[cfg(any(test, feature = "invitation"))]
    pub(super) fn header(self) -> [u8; HEADER_BYTES] {
        self.header_for_profile(BootstrapProfile::Legacy)
            .expect("every legacy kind has a fixed header")
    }
}

#[cfg(feature = "invitation")]
pub(super) enum DeliveryReply {
    Receipt([u8; 64]),
    Resume([u8; 64]),
}

pub(super) fn io_error(error: &io::Error) -> ControlError {
    match error.kind() {
        io::ErrorKind::TimedOut => ControlError::Timeout,
        io::ErrorKind::UnexpectedEof
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::BrokenPipe
        | io::ErrorKind::NotConnected => ControlError::Closed,
        _ => ControlError::Io,
    }
}

pub(super) struct Wire<'a> {
    socket: TcpStream,
    profile: BootstrapProfile,
    budget: &'a Budget,
    publication_stop: Option<&'a Arc<AtomicBool>>,
    absolute: Instant,
    phase: Instant,
    _lease: Lease<'a>,
}

impl<'a> Wire<'a> {
    #[cfg(test)]
    pub(super) fn new(
        socket: TcpStream,
        budget: &'a Budget,
        publication_stop: Option<&'a Arc<AtomicBool>>,
        lease: Lease<'a>,
        absolute: Instant,
        started: Instant,
    ) -> Result<Self, ControlError> {
        Self::new_for_profile(
            socket,
            budget,
            publication_stop,
            lease,
            absolute,
            started,
            BootstrapProfile::Legacy,
        )
    }

    pub(super) fn new_for_profile(
        socket: TcpStream,
        budget: &'a Budget,
        publication_stop: Option<&'a Arc<AtomicBool>>,
        lease: Lease<'a>,
        absolute: Instant,
        started: Instant,
        profile: BootstrapProfile,
    ) -> Result<Self, ControlError> {
        socket.set_nonblocking(true).map_err(|e| io_error(&e))?;
        socket.set_nodelay(true).map_err(|e| io_error(&e))?;
        let phase = absolute.min(
            started
                .checked_add(AUTH_WINDOW)
                .ok_or(ControlError::Timeout)?,
        );
        let wire = Self {
            socket,
            profile,
            budget,
            publication_stop,
            absolute,
            phase,
            _lease: lease,
        };
        wire.check()?;
        Ok(wire)
    }

    pub(super) const fn require_profile_delivery(&self) -> Result<(), ControlError> {
        if self.profile.permits_legacy_resume() {
            Ok(())
        } else {
            Err(ControlError::State)
        }
    }

    #[cfg(feature = "invitation")]
    pub(super) const fn budget(&self) -> &'a Budget {
        self.budget
    }

    #[cfg(feature = "invitation")]
    pub(super) fn share_stop(&self) -> super::prepare::Stop {
        super::prepare::Stop::new(
            self.budget.stop_flag(),
            self.publication_stop.cloned(),
            self.absolute,
        )
    }

    pub(super) fn tighten(&mut self, deadline: Instant) {
        self.absolute = self.absolute.min(deadline);
        self.phase = self.phase.min(self.absolute);
    }

    pub(super) fn authenticated(&mut self) -> Result<(), ControlError> {
        self.check()?;
        self.phase = self.absolute;
        Ok(())
    }

    fn remaining(&self) -> Result<Duration, ControlError> {
        self.budget.check()?;
        if self
            .publication_stop
            .is_some_and(|s| s.load(Ordering::Acquire))
        {
            return Err(ControlError::Revoked);
        }
        let left = self.phase.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(ControlError::Timeout)
        } else {
            Ok(left)
        }
    }

    pub(super) fn check(&self) -> Result<(), ControlError> {
        self.remaining().map(|_| ())
    }

    fn wait(&self) -> Result<(), ControlError> {
        std::thread::sleep(self.remaining()?.min(POLL));
        Ok(())
    }

    fn read_exact(&mut self, mut out: &mut [u8]) -> Result<(), ControlError> {
        while !out.is_empty() {
            self.check()?;
            match self.socket.read(out) {
                Ok(0) => return Err(ControlError::Closed),
                Ok(n) => out = &mut out[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.wait()?,
                Err(e) => return Err(io_error(&e)),
            }
        }
        self.check()
    }

    fn write_all(&mut self, mut data: &[u8]) -> Result<(), ControlError> {
        while !data.is_empty() {
            self.check()?;
            match self.socket.write(data) {
                Ok(0) => return Err(ControlError::Closed),
                Ok(n) => data = &data[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.wait()?,
                Err(e) => return Err(io_error(&e)),
            }
        }
        self.check()
    }

    // Test-only access to the original bounded socket I/O. The isolated
    // candidate supplies its own exact frame header, never the legacy parser.
    #[cfg(test)]
    pub(super) fn candidate_read(&mut self, out: &mut [u8]) -> Result<(), ControlError> {
        self.read_exact(out)
    }

    #[cfg(test)]
    pub(super) fn candidate_write(&mut self, bytes: &[u8]) -> Result<(), ControlError> {
        self.write_all(bytes)
    }

    pub(super) fn read<const N: usize>(&mut self, kind: Kind) -> Result<[u8; N], ControlError> {
        let expected_len = kind
            .len_for_profile(self.profile)
            .ok_or(ControlError::State)?;
        if N != expected_len {
            return Err(ControlError::Frame);
        }
        let expected_header = kind
            .header_for_profile(self.profile)
            .ok_or(ControlError::State)?;
        let mut header = [0; HEADER_BYTES];
        self.read_exact(&mut header)?;
        if header != expected_header {
            return Err(ControlError::Frame);
        }
        let mut body = [0; N];
        self.read_exact(&mut body)?;
        Ok(body)
    }

    #[cfg(feature = "invitation")]
    pub(super) fn read_delivery_reply(
        &mut self,
        allow_resume: bool,
    ) -> Result<DeliveryReply, ControlError> {
        self.require_profile_delivery()?;
        let mut header = [0; HEADER_BYTES];
        self.read_exact(&mut header)?;
        let resume = if header == Kind::Receipt.header() {
            false
        } else if header == Kind::ResumeRequest.header() {
            if !allow_resume {
                // Reject at the same header boundary. No body is read and
                // no signature is treated as verified by this local refusal.
                return Err(ControlError::ResumeDisabled);
            }
            true
        } else {
            return Err(ControlError::Frame);
        };
        let mut body = [0; 64];
        self.read_exact(&mut body)?;
        Ok(if resume {
            DeliveryReply::Resume(body)
        } else {
            DeliveryReply::Receipt(body)
        })
    }

    #[cfg(feature = "invitation")]
    pub(super) fn read_envelope(&mut self) -> Result<Vec<u8>, ControlError> {
        self.require_profile_delivery()?;
        use crate::invitation::admission::consent::delivery::{MAX_ENVELOPE, MIN_ENVELOPE};
        let mut header = [0; HEADER_BYTES];
        self.read_exact(&mut header)?;
        let len =
            u32::from_be_bytes(header[5..].try_into().map_err(|_| ControlError::Frame)?) as usize;
        if &header[..4] != LEGACY_MAGIC
            || header[4] != 6
            || !(MIN_ENVELOPE..=MAX_ENVELOPE).contains(&len)
        {
            return Err(ControlError::Frame);
        }
        let mut body = vec![0; len];
        self.read_exact(&mut body)?;
        Ok(body)
    }

    #[cfg(feature = "invitation")]
    pub(super) fn write_envelope(&mut self, body: &[u8]) -> Result<(), ControlError> {
        self.require_profile_delivery()?;
        use crate::invitation::admission::consent::delivery::{MAX_ENVELOPE, MIN_ENVELOPE};
        if !(MIN_ENVELOPE..=MAX_ENVELOPE).contains(&body.len()) {
            return Err(ControlError::Frame);
        }
        let mut header = [0; HEADER_BYTES];
        header[..4].copy_from_slice(LEGACY_MAGIC);
        header[4] = 6;
        header[5..].copy_from_slice(&(body.len() as u32).to_be_bytes());
        self.write_all(&header)?;
        self.write_all(body)
    }

    pub(super) fn write(&mut self, kind: Kind, body: &[u8]) -> Result<(), ControlError> {
        let header = kind
            .header_for_profile(self.profile)
            .ok_or(ControlError::State)?;
        if body.len()
            != kind
                .len_for_profile(self.profile)
                .ok_or(ControlError::State)?
        {
            return Err(ControlError::Frame);
        }
        self.write_all(&header)?;
        self.write_all(body)
    }

    // Observe a disconnected peer or an unexpected next frame before
    // returning a capability. No assertion about remote Registry state.
    pub(super) fn boundary(&self) -> Result<(), ControlError> {
        self.check()?;
        loop {
            match self.socket.peek(&mut [0; 1]) {
                Ok(0) => return Err(ControlError::Closed),
                Ok(_) => return Err(ControlError::Frame),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return self.check(),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => self.check()?,
                Err(e) => return Err(io_error(&e)),
            }
        }
    }
}

impl Drop for Wire<'_> {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
        // Socket field is dropped before the connection lease.
    }
}
