//! Candidate fixed binary offer and attempt binding for manually located
//! short-code invitations.
//!
//! No discovery, user-consent or admission policy.
//! The explicit pin must come from a trusted local source; the network's
//! self-reported fingerprint alone is never a trusted pin.
use crate::invitation::short_code::{ShortCode, profile_bytes};
use crate::invitation::{
    ApprovalTranscript, Context, Error, Receiver, ReceiverStart, SenderStart, entropy, sign_proof,
    validate_share, verify_proof,
};
use ed25519_dalek::{SigningKey, VerifyingKey};
use pakery_core::crypto::Hash;
use pakery_crypto::Sha256Hash;

const OFFER_DOMAIN: &[u8] = b"sendmer/invitation-offer/v1\0";
const FINGERPRINT_DOMAIN: &[u8] = b"sendmer/invitation-fingerprint/v1";
const LEGACY_PROFILE: [u8; 5] = [0, 2, 0, 1, 1]; // schema, P-256 suite, short-code mode
#[cfg(test)]
const RECOVERY_PROFILE: [u8; 5] = [0, 3, 0, 1, 1];
#[cfg(test)]
const DIRECTORY_PROFILE: [u8; 5] = [0, 4, 0, 1, 1];
const MAX_TTL_MS: u64 = 1_800_000;
pub const OFFER_BYTES: usize = OFFER_DOMAIN.len() + 5 + 16 + 8 + 32 + 2 + 37;
pub const HELLO_BYTES: usize = 16 + 32 + 32;

pub(super) use crate::invitation::lifecycle::BootstrapProfile;

impl BootstrapProfile {
    pub(super) const fn bytes(self) -> [u8; 5] {
        match self {
            Self::Legacy => LEGACY_PROFILE,
            #[cfg(test)]
            Self::DirectoryV1 => DIRECTORY_PROFILE,
            #[cfg(test)]
            Self::RecoveryV1 => RECOVERY_PROFILE,
        }
    }
}

const fn uuid_v4(mut id: [u8; 16]) -> [u8; 16] {
    id[6] = (id[6] & 0x0f) | 0x40;
    id[8] = (id[8] & 0x3f) | 0x80;
    id
}

const fn is_uuid_v4(id: &[u8; 16]) -> bool {
    id[6] >> 4 == 4 && id[8] >> 6 == 2
}

fn public_key(bytes: &[u8; 32]) -> Result<VerifyingKey, Error> {
    let key = VerifyingKey::from_bytes(bytes).map_err(|_| Error::Identity)?;
    if key.is_weak() {
        return Err(Error::Identity);
    }
    Ok(key)
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256Hash::digest(bytes)
        .try_into()
        .expect("SHA-256 digest size")
}

/// Original v1 fingerprint encoding. This computes a label, not a trust
/// decision. Full fingerprint comparison is done by PinnedOffer.
pub fn fingerprint(invitation_id: &[u8; 16], public: &[u8; 32]) -> [u8; 32] {
    sha256(&[FINGERPRINT_DOMAIN, invitation_id, public].concat())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    profile: BootstrapProfile,
    invitation_id: [u8; 16],
    expires_at_ms: u64,
    sender_id: [u8; 32],
    control_port: u16,
}

impl Offer {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        Self::parse_profile(BootstrapProfile::Legacy, bytes)
    }

    pub(super) fn parse_profile(profile: BootstrapProfile, bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() != OFFER_BYTES {
            return Err(Error::Offer);
        }
        let fields = bytes.strip_prefix(OFFER_DOMAIN).ok_or(Error::Offer)?;
        if fields[..5] != profile.bytes() || fields[63..] != profile_bytes() {
            return Err(Error::Offer);
        }
        let offer = Self {
            profile,
            invitation_id: fields[5..21].try_into().expect("fixed field"),
            expires_at_ms: u64::from_be_bytes(fields[21..29].try_into().expect("fixed field")),
            sender_id: fields[29..61].try_into().expect("fixed field"),
            control_port: u16::from_be_bytes(fields[61..63].try_into().expect("fixed field")),
        };
        if !is_uuid_v4(&offer.invitation_id) || offer.expires_at_ms == 0 || offer.control_port == 0
        {
            return Err(Error::Offer);
        }
        public_key(&offer.sender_id)?;
        Ok(offer)
    }

    fn parse_pinned(
        profile: BootstrapProfile,
        bytes: &[u8],
        trusted_pin: &[u8; 32],
        now_ms: u64,
    ) -> Result<Self, Error> {
        let offer = Self::parse_profile(profile, bytes)?;
        if &offer.fingerprint() != trusted_pin {
            return Err(Error::Identity);
        }
        offer.check_time(now_ms)?;
        Ok(offer)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(OFFER_BYTES);
        out.extend_from_slice(OFFER_DOMAIN);
        out.extend_from_slice(&self.profile.bytes());
        out.extend_from_slice(&self.invitation_id);
        out.extend_from_slice(&self.expires_at_ms.to_be_bytes());
        out.extend_from_slice(&self.sender_id);
        out.extend_from_slice(&self.control_port.to_be_bytes());
        out.extend_from_slice(&profile_bytes());
        out
    }

    pub fn fingerprint(&self) -> [u8; 32] {
        fingerprint(&self.invitation_id, &self.sender_id)
    }

    pub(super) const fn profile(&self) -> BootstrapProfile {
        self.profile
    }

    pub fn digest(&self) -> [u8; 32] {
        sha256(&self.encode())
    }

    pub const fn invitation_id(&self) -> &[u8; 16] {
        &self.invitation_id
    }
    pub const fn expires_at_ms(&self) -> u64 {
        self.expires_at_ms
    }
    pub const fn control_port(&self) -> u16 {
        self.control_port
    }

    // Wall-clock preflight only. The authoritative sender monotonic deadline
    // must be enforced by the future Registry owner before every transition.
    const fn check_time(&self, now_ms: u64) -> Result<(), Error> {
        if now_ms >= self.expires_at_ms {
            return Err(Error::Expired);
        }
        Ok(())
    }

    fn context(&self, attempt_id: [u8; 16], receiver_id: [u8; 32]) -> Context {
        Context {
            invitation_id: self.invitation_id,
            attempt_id,
            expires_at_ms: self.expires_at_ms,
            receiver_id,
            sender_id: self.sender_id,
            envelope_digest: self.digest(),
        }
    }

    fn begin_attempt_with(
        &self,
        now_ms: u64,
        fill: impl FnOnce(&mut [u8]) -> Result<(), Error>,
    ) -> Result<ReceiverAttempt, Error> {
        self.check_time(now_ms)?;
        let bytes = entropy::random::<48>(fill)?;
        let id = uuid_v4(bytes[..16].try_into().expect("fixed field"));
        let key = SigningKey::from_bytes(bytes[16..].try_into().expect("fixed field"));
        let receiver_id = key.verifying_key().to_bytes();
        if receiver_id == self.sender_id {
            return Err(Error::Identity);
        }
        Ok(ReceiverAttempt {
            context: self.context(id, receiver_id),
            key,
        })
    }

    fn bind_attempt<'a>(
        &self,
        hello: &[u8],
        now_ms: u64,
        key: &'a SigningKey,
    ) -> Result<SenderAttempt<'a>, Error> {
        self.check_time(now_ms)?;
        self.bind_hello(hello, key)
    }

    fn bind_hello<'a>(
        &self,
        hello: &[u8],
        key: &'a SigningKey,
    ) -> Result<SenderAttempt<'a>, Error> {
        if hello.len() != HELLO_BYTES {
            return Err(Error::Offer);
        }
        let id = hello[..16].try_into().expect("fixed field");
        let receiver = hello[16..48].try_into().expect("fixed field");
        if !is_uuid_v4(&id) || hello[48..] != self.digest() || receiver == self.sender_id {
            return Err(Error::Offer);
        }
        public_key(&receiver)?;
        Ok(SenderAttempt {
            context: self.context(id, receiver),
            key,
        })
    }
}

/// The trusted local publisher owns the ephemeral signing key. No Clone,
/// Debug, private-key serialization or remote creation path is provided.
pub struct PublishedOffer {
    offer: Offer,
    key: SigningKey,
}

impl PublishedOffer {
    pub(crate) fn approval(
        &self,
        context: &Context,
        transcript: &ApprovalTranscript,
        summary: &[u8; 32],
        allow: bool,
    ) -> [u8; 65] {
        transcript.sign_approval(&self.key, context, 4, summary, allow, &[])
    }

    // Only the original accepted delivery can invoke this after Registry
    // has atomically consumed its one resume permit.
    #[cfg(feature = "invitation")]
    pub(crate) fn sign_resume_grant(&self, context: &Context, parts: &[&[u8]]) -> [u8; 64] {
        sign_proof(&self.key, context, 8, parts)
    }

    #[cfg(all(test, feature = "invitation"))]
    pub(crate) fn sign_directory_resume_candidate(
        &self,
        binding: &crate::invitation::proof::directory_resume::DirectoryResumeBinding,
        request: &[u8],
    ) -> Result<crate::invitation::proof::directory_resume::DirectoryResumeGrant, Error> {
        binding.sign_grant(&self.key, request)
    }

    pub fn new(now_ms: u64, ttl_ms: u64, port: u16) -> Result<Self, Error> {
        Self::new_with(now_ms, ttl_ms, port, entropy::os_fill)
    }

    pub(super) fn new_for_profile(
        now_ms: u64,
        ttl_ms: u64,
        port: u16,
        profile: BootstrapProfile,
    ) -> Result<Self, Error> {
        Self::new_with_profile(now_ms, ttl_ms, port, profile, entropy::os_fill)
    }

    fn new_with(
        now_ms: u64,
        ttl_ms: u64,
        port: u16,
        fill: impl FnOnce(&mut [u8]) -> Result<(), Error>,
    ) -> Result<Self, Error> {
        Self::new_with_profile(now_ms, ttl_ms, port, BootstrapProfile::Legacy, fill)
    }

    fn new_with_profile(
        now_ms: u64,
        ttl_ms: u64,
        port: u16,
        profile: BootstrapProfile,
        fill: impl FnOnce(&mut [u8]) -> Result<(), Error>,
    ) -> Result<Self, Error> {
        if ttl_ms == 0 || ttl_ms > MAX_TTL_MS || port == 0 {
            return Err(Error::Offer);
        }
        let expires_at_ms = now_ms.checked_add(ttl_ms).ok_or(Error::Offer)?;
        let bytes = entropy::random::<48>(fill)?;
        let id = uuid_v4(bytes[..16].try_into().expect("fixed field"));
        let key = SigningKey::from_bytes(bytes[16..].try_into().expect("fixed field"));
        Ok(Self {
            offer: Offer {
                profile,
                invitation_id: id,
                expires_at_ms,
                sender_id: key.verifying_key().to_bytes(),
                control_port: port,
            },
            key,
        })
    }

    pub const fn offer(&self) -> &Offer {
        &self.offer
    }

    /// Reconstruct only from the locally published offer. A hello is
    /// untrusted; matching its digest is not proof of key possession,
    /// admission, freshness of a replayed attempt, or user authorization.
    pub fn bind_attempt(&self, hello: &[u8], now_ms: u64) -> Result<SenderAttempt<'_>, Error> {
        self.offer.bind_attempt(hello, now_ms, &self.key)
    }

    // Only the local admission owner uses this parser without a wall clock.
    // Its Registry supplies the authoritative monotonic deadline.
    pub(crate) fn bind_hello(&self, hello: &[u8]) -> Result<SenderAttempt<'_>, Error> {
        self.offer.bind_hello(hello, &self.key)
    }
}

pub struct PinnedOffer(Offer);

impl PinnedOffer {
    /// Require a caller-supplied full pin from outside this untrusted offer.
    /// Wall-clock preflight is deliberately not the authoritative TTL check.
    pub fn parse(bytes: &[u8], trusted_pin: &[u8; 32], now_ms: u64) -> Result<Self, Error> {
        Self::parse_for_profile(BootstrapProfile::Legacy, bytes, trusted_pin, now_ms)
    }

    pub(super) fn parse_for_profile(
        profile: BootstrapProfile,
        bytes: &[u8],
        trusted_pin: &[u8; 32],
        now_ms: u64,
    ) -> Result<Self, Error> {
        Ok(Self(Offer::parse_pinned(
            profile,
            bytes,
            trusted_pin,
            now_ms,
        )?))
    }

    pub fn begin(self, now_ms: u64) -> Result<ReceiverAttempt, Error> {
        self.begin_with(now_ms, entropy::os_fill)
    }

    fn begin_with(
        self,
        now_ms: u64,
        fill: impl FnOnce(&mut [u8]) -> Result<(), Error>,
    ) -> Result<ReceiverAttempt, Error> {
        self.0.begin_attempt_with(now_ms, fill)
    }
}

pub struct ReceiverAttempt {
    context: Context,
    key: SigningKey,
}

impl ReceiverAttempt {
    pub(crate) fn approval(
        &self,
        transcript: &ApprovalTranscript,
        summary: &[u8; 32],
        allow: bool,
        previous: &[u8; 65],
    ) -> [u8; 65] {
        transcript.sign_approval(&self.key, &self.context, 5, summary, allow, previous)
    }

    /// Caller must hold the KSF admission permit; this is not authorization.
    pub fn start_pake(&self, code: &ShortCode) -> Result<(Vec<u8>, ReceiverStart), Error> {
        let w = code.scalar(&self.context)?;
        crate::invitation::start_receiver(&self.context, &w)
    }

    pub const fn context(&self) -> &Context {
        &self.context
    }

    pub fn hello(&self) -> [u8; HELLO_BYTES] {
        let mut bytes = [0; HELLO_BYTES];
        bytes[..16].copy_from_slice(&self.context.attempt_id);
        bytes[16..48].copy_from_slice(&self.context.receiver_id);
        bytes[48..].copy_from_slice(&self.context.envelope_digest);
        bytes
    }

    pub fn sign_share(&self, pa: &[u8]) -> Result<[u8; 64], Error> {
        validate_share(pa)?;
        Ok(sign_proof(&self.key, &self.context, 1, &[pa]))
    }

    pub fn sign_ready(
        &self,
        confirmed: &Receiver,
        pa: &[u8],
        pb: &[u8],
        ca: &[u8],
        cb: &[u8],
    ) -> Result<[u8; 64], Error> {
        validate_share(pa)?;
        validate_share(pb)?;
        if ca.len() != 32 || cb.len() != 32 || !confirmed.matches_context(&self.context) {
            return Err(Error::Identity);
        }
        Ok(sign_proof(&self.key, &self.context, 3, &[pa, pb, ca, cb]))
    }

    #[cfg(feature = "invitation")]
    pub(crate) fn sign_receipt(&self, parts: &[&[u8]]) -> [u8; 64] {
        sign_proof(&self.key, &self.context, 6, parts)
    }

    // No raw signing key or arbitrary signing service crosses the adapter.
    // Only the original opened delivery uses this fixed-purpose signature.
    #[cfg(feature = "invitation")]
    pub(crate) fn sign_resume_request(&self, parts: &[&[u8]]) -> [u8; 64] {
        sign_proof(&self.key, &self.context, 7, parts)
    }

    #[cfg(all(test, feature = "invitation"))]
    pub(crate) fn sign_directory_resume_candidate(
        &self,
        binding: &crate::invitation::proof::directory_resume::DirectoryResumeBinding,
    ) -> Result<crate::invitation::proof::directory_resume::DirectoryResumeRequest, Error> {
        binding.sign_request(&self.key)
    }

    pub fn verify_sender_share(&self, pa: &[u8], pb: &[u8], signature: &[u8]) -> Result<(), Error> {
        validate_share(pa)?;
        validate_share(pb)?;
        verify_proof(
            &self.context.sender_id,
            &self.context,
            2,
            &[pa, pb],
            signature,
        )
    }
}

pub struct SenderAttempt<'a> {
    context: Context,
    key: &'a SigningKey,
}

impl SenderAttempt<'_> {
    /// Caller must hold the KSF admission permit; this is not authorization.
    pub fn start_pake(&self, code: &ShortCode) -> Result<(Vec<u8>, SenderStart), Error> {
        let w = code.scalar(&self.context)?;
        crate::invitation::start_sender(&self.context, &w)
    }

    pub const fn context(&self) -> &Context {
        &self.context
    }

    pub fn verify_receiver_share(&self, pa: &[u8], signature: &[u8]) -> Result<(), Error> {
        validate_share(pa)?;
        verify_proof(
            &self.context.receiver_id,
            &self.context,
            1,
            &[pa],
            signature,
        )
    }

    pub fn sign_share(&self, pa: &[u8], pb: &[u8]) -> Result<[u8; 64], Error> {
        validate_share(pa)?;
        validate_share(pb)?;
        Ok(sign_proof(self.key, &self.context, 2, &[pa, pb]))
    }
}

#[cfg(test)]
pub(crate) fn production_offer_for_test(now_ms: u64, ttl_ms: u64, port: u16) -> Offer {
    const INVITATION_ID: [u8; 16] = [
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x46, 0x07, 0x88, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e,
        0x0f,
    ];
    let mut sender_entropy = [0x22; 48];
    sender_entropy[..16].copy_from_slice(&INVITATION_ID);
    let published = PublishedOffer::new_with_profile(
        now_ms,
        ttl_ms,
        port,
        BootstrapProfile::DirectoryV1,
        |output| {
            output.copy_from_slice(&sender_entropy);
            Ok(())
        },
    )
    .unwrap();

    published.offer().clone()
}

#[cfg(test)]
pub(crate) fn production_context_vector() -> (Offer, Context) {
    const ATTEMPT_ID: [u8; 16] = [
        0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x46, 0x17, 0x98, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e,
        0x1f,
    ];
    const EXPIRES_AT_MS: u64 = 0x0102_0304_0506_0708;
    let now_ms = EXPIRES_AT_MS - 8;
    let offer = production_offer_for_test(now_ms, 8, 0xd02e);
    let mut receiver_entropy = [0x11; 48];
    receiver_entropy[..16].copy_from_slice(&ATTEMPT_ID);
    let receiver = offer
        .begin_attempt_with(now_ms, |output| {
            output.copy_from_slice(&receiver_entropy);
            Ok(())
        })
        .unwrap();
    (offer, receiver.context)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod recovery_profile;

#[cfg(test)]
pub(super) mod production_profile;
