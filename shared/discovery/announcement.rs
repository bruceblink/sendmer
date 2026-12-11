//! Bounded v1 discovery announcement codec. This module performs no network I/O
//! and grants no trust or transfer authorization.

use serde::{Deserialize, Serialize};

pub const MAX_ANNOUNCEMENT_BYTES: usize = 2048;
pub const MAX_TTL_MS: u64 = 1_800_000;
const MAX_LABEL_SCALARS: usize = 32;
const PROTOCOL: &str = "sendmer-invite-v1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiscoveryError {
    TooLarge,
    Malformed,
    UnsupportedSchema,
    UnsupportedProtocol,
    InvalidId,
    InvalidFingerprint,
    InvalidLabel,
    InvalidPort,
    Expired,
    InvalidExpiry,
}

/// Validated, but never authenticated, discovery announcement. The wrapper
/// intentionally implements neither Deserialize nor Debug.
#[derive(Clone, Eq, PartialEq)]
pub struct Announcement(WireAnnouncement);

#[derive(Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireAnnouncement {
    schema_version: u64,
    invitation_id: String,
    expires_at_ms: u64,
    sender_label: String,
    device_fingerprint: String,
    protocol: String,
    control_port: u16,
}

impl Announcement {
    /// Construct an untrusted announcement from explicitly supplied public fields.
    pub fn new(
        invitation_id: String,
        expires_at_ms: u64,
        sender_label: String,
        device_fingerprint: String,
        control_port: u16,
        now_ms: u64,
    ) -> Result<Self, DiscoveryError> {
        let value = WireAnnouncement {
            schema_version: 1,
            invitation_id,
            expires_at_ms,
            sender_label,
            device_fingerprint,
            protocol: PROTOCOL.to_owned(),
            control_port,
        };
        value.validate(now_ms)?;
        Ok(Self(value))
    }

    pub fn invitation_id(&self) -> &str {
        &self.0.invitation_id
    }

    pub const fn expires_at_ms(&self) -> u64 {
        self.0.expires_at_ms
    }

    pub fn sender_label(&self) -> &str {
        &self.0.sender_label
    }

    pub fn device_fingerprint(&self) -> &str {
        &self.0.device_fingerprint
    }

    pub const fn control_port(&self) -> u16 {
        self.0.control_port
    }

    pub fn decode(bytes: &[u8], now_ms: u64) -> Result<Self, DiscoveryError> {
        if bytes.len() > MAX_ANNOUNCEMENT_BYTES {
            return Err(DiscoveryError::TooLarge);
        }
        // Serde's struct visitor can also deserialize a positional JSON
        // array. The discovery wire contract only permits a JSON object.
        if bytes
            .iter()
            .copied()
            .find(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
            != Some(b'{')
        {
            return Err(DiscoveryError::Malformed);
        }
        let value: WireAnnouncement =
            serde_json::from_slice(bytes).map_err(|_| DiscoveryError::Malformed)?;
        value.validate(now_ms)?;
        Ok(Self(value))
    }

    pub fn encode(&self, now_ms: u64) -> Result<Vec<u8>, DiscoveryError> {
        self.0.validate(now_ms)?;
        let bytes = serde_json::to_vec(&self.0).map_err(|_| DiscoveryError::Malformed)?;
        if bytes.len() > MAX_ANNOUNCEMENT_BYTES {
            return Err(DiscoveryError::TooLarge);
        }
        Ok(bytes)
    }
}

impl WireAnnouncement {
    fn validate(&self, now_ms: u64) -> Result<(), DiscoveryError> {
        if self.schema_version != 1 {
            return Err(DiscoveryError::UnsupportedSchema);
        }
        if self.protocol != PROTOCOL {
            return Err(DiscoveryError::UnsupportedProtocol);
        }
        if !is_uuid_v4(&self.invitation_id) {
            return Err(DiscoveryError::InvalidId);
        }
        if self.device_fingerprint.len() != 64 || !self.device_fingerprint.bytes().all(is_lower_hex)
        {
            return Err(DiscoveryError::InvalidFingerprint);
        }
        if !valid_label(&self.sender_label) {
            return Err(DiscoveryError::InvalidLabel);
        }
        if self.control_port == 0 {
            return Err(DiscoveryError::InvalidPort);
        }
        let remaining = self
            .expires_at_ms
            .checked_sub(now_ms)
            .filter(|value| *value > 0)
            .ok_or(DiscoveryError::Expired)?;
        if remaining > MAX_TTL_MS {
            return Err(DiscoveryError::InvalidExpiry);
        }
        Ok(())
    }
}

fn is_lower_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
}

fn is_uuid_v4(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && bytes.iter().copied().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                is_lower_hex(byte)
            }
        })
        && bytes[14] == b'4'
        && matches!(bytes[19], b'8' | b'9' | b'a' | b'b')
}

fn valid_label(value: &str) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= MAX_LABEL_SCALARS
        && !value.chars().any(|ch| {
            ch.is_control()
                || matches!(
                    ch,
                    '\u{061c}'
                        | '\u{200e}'..='\u{200f}'
                        | '\u{2028}'..='\u{202e}'
                        | '\u{2066}'..='\u{2069}'
                )
        })
}
