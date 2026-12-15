//! Isolated test candidate for an explicitly selected recovery bootstrap.
//! No production schema/Kind allocation, listener, negotiation, or authority.

use super::*;
use std::io::{self, Read, Write};

const RECOVERY_PROFILE: [u8; 5] = [0, 3, 0, 1, 1];
const MAGIC: &[u8; 4] = b"SMI4";

#[derive(Clone, Copy)]
enum ExpectedProfile {
    Legacy,
    RecoveryV1,
}

// These values model a separate future profile; they are not accepted by
// the production parser or wire. No network-driven fallback is permitted.
struct RecoveryOffer(Offer);

impl RecoveryOffer {
    fn encode(&self) -> [u8; OFFER_BYTES] {
        let mut bytes: [u8; OFFER_BYTES] = self.0.encode().try_into().expect("fixed offer");
        bytes[OFFER_DOMAIN.len()..OFFER_DOMAIN.len() + 5].copy_from_slice(&RECOVERY_PROFILE);
        bytes
    }

    fn parse(
        expected: ExpectedProfile,
        bytes: &[u8],
        pin: &[u8; 32],
        now_ms: u64,
    ) -> Result<Self, Error> {
        if !matches!(expected, ExpectedProfile::RecoveryV1) || bytes.len() != OFFER_BYTES {
            return Err(Error::Offer);
        }
        let profile = OFFER_DOMAIN.len()..OFFER_DOMAIN.len() + 5;
        if &bytes[..OFFER_DOMAIN.len()] != OFFER_DOMAIN
            || bytes[profile.clone()] != RECOVERY_PROFILE
        {
            return Err(Error::Offer);
        }
        // Reuse the original exact-length field validator. Normalize only
        // in this scratch copy; authenticate the actual recovery bytes.
        let mut canonical: [u8; OFFER_BYTES] = bytes.try_into().expect("fixed offer");
        canonical[profile].copy_from_slice(&PROFILE);
        let offer = Offer::parse(&canonical)?;
        if &offer.fingerprint() != pin {
            return Err(Error::Identity);
        }
        offer.check_time(now_ms)?;
        Ok(Self(offer))
    }

    fn digest(&self) -> [u8; 32] {
        sha256(&self.encode())
    }

    fn context(&self, attempt_id: [u8; 16], receiver_id: [u8; 32]) -> Context {
        let mut context = self.0.context(attempt_id, receiver_id);
        context.envelope_digest = self.digest();
        context
    }

    fn begin(self, now_ms: u64) -> Result<ReceiverAttempt, Error> {
        self.0.check_time(now_ms)?;
        let bytes = entropy::random::<48>(entropy::os_fill)?;
        let id = uuid_v4(bytes[..16].try_into().expect("fixed field"));
        let key = SigningKey::from_bytes(bytes[16..].try_into().expect("fixed field"));
        let receiver = key.verifying_key().to_bytes();
        if receiver == self.0.sender_id {
            return Err(Error::Identity);
        }
        Ok(ReceiverAttempt {
            context: self.context(id, receiver),
            key,
        })
    }
}

struct RecoveryPublisher {
    offer: RecoveryOffer,
    key: SigningKey,
}

impl RecoveryPublisher {
    fn new(now_ms: u64, ttl_ms: u64, port: u16) -> Result<Self, Error> {
        let PublishedOffer { offer, key } = PublishedOffer::new(now_ms, ttl_ms, port)?;
        Ok(Self {
            offer: RecoveryOffer(offer),
            key,
        })
    }

    fn bind(&self, hello: &[u8], now_ms: u64) -> Result<SenderAttempt<'_>, Error> {
        self.offer.0.check_time(now_ms)?;
        if hello.len() != HELLO_BYTES {
            return Err(Error::Offer);
        }
        let id = hello[..16].try_into().expect("fixed field");
        let receiver = hello[16..48].try_into().expect("fixed field");
        if !is_uuid_v4(&id)
            || hello[48..] != self.offer.digest()
            || receiver == self.offer.0.sender_id
        {
            return Err(Error::Offer);
        }
        public_key(&receiver)?;
        Ok(SenderAttempt {
            context: self.offer.context(id, receiver),
            key: &self.key,
        })
    }
}

#[derive(Clone, Copy)]
#[repr(u8)]
enum Kind {
    ReceiverShare = 1,
    SenderShare = 2,
    ReceiverMac = 3,
    SenderMac = 4,
    Ready = 5,
    SenderApproval = 7,
    ReceiverApproval = 8,
    Offer = 13,
    Hello = 14,
    DirectorySummary = 15,
    CapabilityOffer = 16,
    CapabilityReply = 17,
    #[cfg(feature = "invitation")]
    DirectoryResumeRequest = 18,
    #[cfg(feature = "invitation")]
    DirectoryResumeGrant = 19,
    #[cfg(feature = "invitation")]
    DirectoryReceipt = 20,
}

impl Kind {
    const fn len(self) -> usize {
        match self {
            Self::ReceiverShare | Self::SenderShare => 129,
            Self::ReceiverMac | Self::SenderMac => 32,
            Self::Ready => 64,
            Self::SenderApproval | Self::ReceiverApproval => 65,
            Self::DirectorySummary => 12 + 99 + crate::invitation::TAG_BYTES,
            Self::CapabilityOffer | Self::CapabilityReply => 67,
            #[cfg(feature = "invitation")]
            Self::DirectoryResumeRequest | Self::DirectoryResumeGrant | Self::DirectoryReceipt => {
                64
            }
            Self::Offer => OFFER_BYTES,
            Self::Hello => HELLO_BYTES,
        }
    }

    fn header(self) -> [u8; 9] {
        let mut header = [0; 9];
        header[..4].copy_from_slice(MAGIC);
        header[4] = self as u8;
        header[5..].copy_from_slice(&(self.len() as u32).to_be_bytes());
        header
    }
}

fn invalid_frame() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}

// The caller selects one exact expected phase and stack buffer length.
// Neither header length nor unknown kind can allocate or select a parser.
fn read_frame<const N: usize>(input: &mut impl Read, kind: Kind) -> io::Result<[u8; N]> {
    if N != kind.len() {
        return Err(invalid_frame());
    }
    let mut header = [0; 9];
    input.read_exact(&mut header)?;
    if header != kind.header() {
        return Err(invalid_frame());
    }
    let mut body = [0; N];
    input.read_exact(&mut body)?;
    Ok(body)
}

fn write_frame(output: &mut impl Write, kind: Kind, body: &[u8]) -> io::Result<()> {
    if body.len() != kind.len() {
        return Err(invalid_frame());
    }
    output.write_all(&kind.header())?;
    output.write_all(body)
}

mod tests;
