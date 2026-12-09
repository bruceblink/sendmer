//! Shared candidate crypto; no user approval or transport authorization.
use crate::invitation::{KSF_MEMORY_KIB, entropy};
use aes_gcm::{
    Aes128Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use argon2::{Algorithm, Argon2, Params, Version};
use pakery_core::crypto::{CpaceGroup, Kdf};
use pakery_crypto::{HkdfSha256, P256Group, Spake2P256};
use pakery_spake2::{PartyA, PartyAState, PartyB, PartyBState, Spake2Output};
use zeroize::Zeroizing;

pub const CONTEXT_DOMAIN: &[u8] = b"sendmer/invitation-context/v1\0";
const KEY_DOMAIN: &[u8] = b"sendmer/invitation-ticket-key/v1\0";
const SUMMARY_KEY_DOMAIN: &[u8] = b"sendmer/invitation-summary-key/v1\0";
pub const MAX_SUMMARY_PAYLOAD: usize = 512;
const SALT_DOMAIN: &[u8] = b"sendmer/invitation-password/v1\0";
pub const MAX_TICKET_PAYLOAD: usize = 4096;
pub const TAG_BYTES: usize = 16;
pub type Scalar = <P256Group as CpaceGroup>::Scalar;

// Public, fixed-size application binding. Fingerprint/identity ownership,
// envelope parsing and actual expiry validation are outside this proof.
#[derive(Clone)]
pub struct Context {
    pub invitation_id: [u8; 16],
    pub attempt_id: [u8; 16],
    pub expires_at_ms: u64,
    pub receiver_id: [u8; 32],
    pub sender_id: [u8; 32],
    pub envelope_digest: [u8; 32],
}

impl Context {
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = CONTEXT_DOMAIN.to_vec();
        bytes.extend_from_slice(&1_u16.to_be_bytes()); // schema
        bytes.extend_from_slice(&1_u16.to_be_bytes()); // candidate P-256 suite
        bytes.push(1); // short-code mode only
        bytes.extend_from_slice(&self.invitation_id);
        bytes.extend_from_slice(&self.attempt_id);
        bytes.extend_from_slice(&self.expires_at_ms.to_be_bytes());
        bytes.extend_from_slice(&self.receiver_id);
        bytes.extend_from_slice(&self.sender_id);
        bytes.extend_from_slice(&self.envelope_digest);
        bytes
    }

    pub fn identities(&self) -> (Vec<u8>, Vec<u8>) {
        (
            [b"receiver\0".as_slice(), &self.receiver_id].concat(),
            [b"sender\0".as_slice(), &self.sender_id].concat(),
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Password,
    InvalidShare,
    Exchange,
    Confirmation,
    Key,
    PayloadSize,
    Random,
    Ciphertext,
    Offer,
    Identity,
    Expired,
    ApprovalFrame,
    Summary,
}

// Candidate KSF parameters, not a finalized production profile. The input
// represents already-normalized bytes. Use ShortCode with the typed bootstrap
// entry for the wordlist-bound candidate; this primitive preserves old fixture
// vectors. Use the library's reduction, not custom curve math.
pub fn password_scalar(password: &[u8], context: &Context) -> Result<Zeroizing<Scalar>, Error> {
    if password.is_empty() || password.len() > 256 {
        return Err(Error::Password);
    }
    let salt = [SALT_DOMAIN, &context.invitation_id].concat();
    let params = Params::new(KSF_MEMORY_KIB, 3, 1, Some(64)).map_err(|_| Error::Password)?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut wide = Zeroizing::new([0_u8; 64]);
    argon
        .hash_password_into(password, &salt, &mut *wide)
        .map_err(|_| Error::Password)?;
    let scalar =
        Zeroizing::new(P256Group::scalar_from_wide_bytes(&*wide).map_err(|_| Error::Password)?);
    let encoded = Zeroizing::new(P256Group::scalar_to_bytes(&scalar));
    if encoded.iter().all(|&byte| byte == 0) {
        return Err(Error::Password);
    }
    Ok(scalar)
}

pub const fn validate_share(share: &[u8]) -> Result<(), Error> {
    // Exactly one wire encoding. Point validity and identity checks remain
    // inside the SPAKE2 library.
    if share.len() == 65 && share[0] == 0x04 {
        Ok(())
    } else {
        Err(Error::InvalidShare)
    }
}

pub struct ReceiverStart {
    state: PartyAState<Spake2P256>,
    context: Context,
}

pub struct SenderStart {
    state: PartyBState<Spake2P256>,
    context: Context,
}

pub struct ReceiverPending(Pending);
pub struct SenderPending(Pending);

pub fn start_receiver(context: &Context, w: &Scalar) -> Result<(Vec<u8>, ReceiverStart), Error> {
    start_receiver_with(context, w, entropy::os_fill)
}

fn start_receiver_with(
    context: &Context,
    w: &Scalar,
    fill: impl FnOnce(&mut [u8]) -> Result<(), Error>,
) -> Result<(Vec<u8>, ReceiverStart), Error> {
    let mut rng = entropy::rng(fill)?;
    let (a, b) = context.identities();
    let (share, state) = PartyA::<Spake2P256>::start(w, &a, &b, &context.bytes(), &mut rng)
        .map_err(|_| Error::Exchange)?;
    validate_share(&share)?;
    Ok((
        share,
        ReceiverStart {
            state,
            context: context.clone(),
        },
    ))
}

pub fn start_sender(context: &Context, w: &Scalar) -> Result<(Vec<u8>, SenderStart), Error> {
    start_sender_with(context, w, entropy::os_fill)
}

fn start_sender_with(
    context: &Context,
    w: &Scalar,
    fill: impl FnOnce(&mut [u8]) -> Result<(), Error>,
) -> Result<(Vec<u8>, SenderStart), Error> {
    let mut rng = entropy::rng(fill)?;
    let (a, b) = context.identities();
    let (share, state) = PartyB::<Spake2P256>::start(w, &a, &b, &context.bytes(), &mut rng)
        .map_err(|_| Error::Exchange)?;
    validate_share(&share)?;
    Ok((
        share,
        SenderStart {
            state,
            context: context.clone(),
        },
    ))
}

impl ReceiverStart {
    pub fn finish(self, share: &[u8]) -> Result<ReceiverPending, Error> {
        validate_share(share)?;
        let output = self.state.finish(share).map_err(|_| Error::Exchange)?;
        Ok(ReceiverPending(Pending {
            output,
            context: self.context,
        }))
    }
}

impl SenderStart {
    pub fn finish(self, share: &[u8]) -> Result<SenderPending, Error> {
        validate_share(share)?;
        let output = self.state.finish(share).map_err(|_| Error::Exchange)?;
        Ok(SenderPending(Pending {
            output,
            context: self.context,
        }))
    }
}

impl ReceiverPending {
    pub fn confirmation(&self) -> &[u8] {
        self.0.confirmation()
    }
    pub fn confirm(self, mac: &[u8]) -> Result<Receiver, Error> {
        self.0.confirm(mac).map(Receiver)
    }
}

impl SenderPending {
    pub fn confirmation(&self) -> &[u8] {
        self.0.confirmation()
    }
    pub fn confirm(self, mac: &[u8]) -> Result<Sender, Error> {
        self.0.confirm(mac).map(Sender)
    }
}

struct Pending {
    output: Spake2Output,
    context: Context,
}

impl Pending {
    fn confirmation(&self) -> &[u8] {
        &self.output.confirmation_mac
    }

    // No application key is exposed before verifying the peer's MAC.
    fn confirm(self, peer_mac: &[u8]) -> Result<Confirmed, Error> {
        self.output
            .verify_peer_confirmation(peer_mac)
            .map_err(|_| Error::Confirmation)?;
        let binding = self.context.bytes();
        let prk = HkdfSha256::extract(&binding, self.output.session_key.as_bytes());
        let key = HkdfSha256::expand(&prk, KEY_DOMAIN, 16).map_err(|_| Error::Key)?;
        let summary_key =
            HkdfSha256::expand(&prk, SUMMARY_KEY_DOMAIN, 16).map_err(|_| Error::Key)?;
        Ok(Confirmed {
            key,
            summary_key: Some(summary_key),
            binding,
        })
    }
}

struct Confirmed {
    key: Zeroizing<Vec<u8>>,
    summary_key: Option<Zeroizing<Vec<u8>>>,
    binding: Vec<u8>,
}

pub struct Sender(Confirmed);
pub struct Receiver(Confirmed);

pub struct Sealed {
    pub nonce: [u8; 12],
    pub ciphertext: Vec<u8>,
}

fn seal_payload(key: &[u8], binding: &[u8], plaintext: &[u8], max: usize) -> Result<Sealed, Error> {
    seal_payload_with(key, binding, plaintext, max, entropy::os_fill)
}

fn seal_payload_with(
    key: &[u8],
    binding: &[u8],
    plaintext: &[u8],
    max: usize,
    fill: impl FnOnce(&mut [u8]) -> Result<(), Error>,
) -> Result<Sealed, Error> {
    if plaintext.is_empty() || plaintext.len() > max {
        return Err(Error::PayloadSize);
    }
    let cipher = Aes128Gcm::new_from_slice(key).map_err(|_| Error::Key)?;
    let mut nonce = [0_u8; 12];
    fill(&mut nonce)?;
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad: binding,
            },
        )
        .map_err(|_| Error::Ciphertext)?;
    Ok(Sealed { nonce, ciphertext })
}

fn open_payload(
    key: &[u8],
    binding: &[u8],
    sealed: Sealed,
    max: usize,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    if sealed.ciphertext.len() <= TAG_BYTES || sealed.ciphertext.len() > max + TAG_BYTES {
        return Err(Error::PayloadSize);
    }
    let cipher = Aes128Gcm::new_from_slice(key).map_err(|_| Error::Key)?;
    cipher
        .decrypt(
            Nonce::from_slice(&sealed.nonce),
            Payload {
                msg: &sealed.ciphertext,
                aad: binding,
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| Error::Ciphertext)
}

impl Sender {
    // Separate purpose-derived keys, each consumed even on failure.
    pub fn seal_summary(&mut self, plaintext: &[u8]) -> Result<Sealed, Error> {
        self.seal_summary_with(plaintext, entropy::os_fill)
    }

    fn seal_summary_with(
        &mut self,
        plaintext: &[u8],
        fill: impl FnOnce(&mut [u8]) -> Result<(), Error>,
    ) -> Result<Sealed, Error> {
        let key = self.0.summary_key.take().ok_or(Error::Key)?;
        seal_payload_with(&key, &self.0.binding, plaintext, MAX_SUMMARY_PAYLOAD, fill)
    }

    pub fn seal(self, plaintext: &[u8]) -> Result<Sealed, Error> {
        seal_payload(&self.0.key, &self.0.binding, plaintext, MAX_TICKET_PAYLOAD)
    }
}

impl Receiver {
    pub(crate) fn matches_context(&self, context: &Context) -> bool {
        self.0.binding == context.bytes()
    }

    pub fn open_summary(&mut self, sealed: Sealed) -> Result<Zeroizing<Vec<u8>>, Error> {
        let key = self.0.summary_key.take().ok_or(Error::Key)?;
        open_payload(&key, &self.0.binding, sealed, MAX_SUMMARY_PAYLOAD)
    }

    // Consume the authenticated delivery capability, including on failure.
    pub fn open(self, sealed: Sealed) -> Result<Zeroizing<Vec<u8>>, Error> {
        open_payload(&self.0.key, &self.0.binding, sealed, MAX_TICKET_PAYLOAD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> Context {
        Context {
            invitation_id: [1; 16],
            attempt_id: [2; 16],
            expires_at_ms: 1,
            receiver_id: [3; 32],
            sender_id: [4; 32],
            envelope_digest: [5; 32],
        }
    }

    #[test]
    fn entropy_failure_returns_before_share_creation() {
        let context = context();
        let w = password_scalar(b"synthetic test words", &context).unwrap();
        let fail = |bytes: &mut [u8]| {
            bytes[0] = 0x42;
            Err(Error::Random)
        };
        assert!(matches!(
            start_receiver_with(&context, &w, fail),
            Err(Error::Random)
        ));
        assert!(matches!(
            start_sender_with(&context, &w, fail),
            Err(Error::Random)
        ));
    }

    #[test]
    fn nonce_entropy_failure_consumes_summary_key_without_ciphertext() {
        let context = context();
        let w = password_scalar(b"synthetic test words", &context).unwrap();
        let (a, receiver) = start_receiver(&context, &w).unwrap();
        let (b, sender) = start_sender(&context, &w).unwrap();
        let receiver = receiver.finish(&b).unwrap();
        let mut sender = sender
            .finish(&a)
            .unwrap()
            .confirm(receiver.confirmation())
            .unwrap();
        let fail = |bytes: &mut [u8]| {
            bytes[0] = 0x42;
            Err(Error::Random)
        };
        assert!(matches!(
            sender.seal_summary_with(b"summary", fail),
            Err(Error::Random)
        ));
        assert!(matches!(sender.seal_summary(b"retry"), Err(Error::Key)));
        assert!(matches!(
            seal_payload_with(
                &sender.0.key,
                &sender.0.binding,
                b"ticket",
                MAX_TICKET_PAYLOAD,
                fail
            ),
            Err(Error::Random)
        ));
    }

    #[test]
    fn authenticated_payload_rejects_modified_aad_with_same_key() {
        let context = context();
        let w = password_scalar(b"synthetic test words", &context).unwrap();
        let (a, receiver) = start_receiver(&context, &w).unwrap();
        let (b, sender) = start_sender(&context, &w).unwrap();
        let receiver = receiver.finish(&b).unwrap();
        let sender = sender.finish(&a).unwrap();
        let ca = receiver.confirmation().to_vec();
        let cb = sender.confirmation().to_vec();
        let sender = sender.confirm(&ca).unwrap();
        let mut receiver = receiver.confirm(&cb).unwrap();
        let sealed = sender.seal(b"synthetic-ticket").unwrap();
        receiver.0.binding[0] ^= 1;
        assert!(matches!(receiver.open(sealed), Err(Error::Ciphertext)));
    }
}
