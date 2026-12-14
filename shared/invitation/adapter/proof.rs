//! Existing candidate identity-proof encoding. Callers must enforce role and phase.
use crate::invitation::{Context, Error};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
const PROOF_DOMAIN: &[u8] = b"sendmer/invitation-identity-proof/v1\0";

// The fixed lengths of each signed field are determined by its purpose.
// Distinct role/purpose labels prevent using a share signature as a ready proof.
fn proof_bytes(context: &Context, purpose: u8, parts: &[&[u8]]) -> Vec<u8> {
    let mut message = PROOF_DOMAIN.to_vec();
    message.push(purpose);
    message.extend_from_slice(&context.bytes());
    for part in parts {
        message.extend_from_slice(part);
    }
    message
}

pub fn sign_proof(key: &SigningKey, context: &Context, purpose: u8, parts: &[&[u8]]) -> [u8; 64] {
    key.sign(&proof_bytes(context, purpose, parts)).to_bytes()
}

pub fn verify_proof(
    public: &[u8; 32],
    context: &Context,
    purpose: u8,
    parts: &[&[u8]],
    signature: &[u8],
) -> Result<(), Error> {
    let key = VerifyingKey::from_bytes(public).map_err(|_| Error::Identity)?;
    let signature = Signature::from_slice(signature).map_err(|_| Error::Identity)?;
    key.verify_strict(&proof_bytes(context, purpose, parts), &signature)
        .map_err(|_| Error::Identity)
}

/// Exact PAKE transcript fields used by both the isolated fixture and the
/// typed consent candidate. This is proof encoding, not a consent decision.
#[derive(Clone, Copy)]
pub struct ApprovalTranscript {
    pub pa: [u8; 65],
    pub pb: [u8; 65],
    pub ca: [u8; 32],
    pub cb: [u8; 32],
}

impl ApprovalTranscript {
    pub fn from_parts(pa: &[u8], pb: &[u8], ca: &[u8], cb: &[u8]) -> Result<Self, Error> {
        Ok(Self {
            pa: pa.try_into().map_err(|_| Error::InvalidShare)?,
            pb: pb.try_into().map_err(|_| Error::InvalidShare)?,
            ca: ca.try_into().map_err(|_| Error::Confirmation)?,
            cb: cb.try_into().map_err(|_| Error::Confirmation)?,
        })
    }

    const fn parts<'a>(
        &'a self,
        summary: &'a [u8; 32],
        decision: &'a [u8],
        previous: &'a [u8],
    ) -> [&'a [u8]; 7] {
        [
            &self.pa, &self.pb, &self.ca, &self.cb, summary, decision, previous,
        ]
    }

    pub fn sign_approval(
        &self,
        key: &SigningKey,
        context: &Context,
        purpose: u8,
        summary: &[u8; 32],
        allow: bool,
        previous: &[u8],
    ) -> [u8; 65] {
        let mut frame = [0; 65];
        frame[0] = u8::from(allow);
        let signature = sign_proof(
            key,
            context,
            purpose,
            &self.parts(summary, &frame[..1], previous),
        );
        frame[1..].copy_from_slice(&signature);
        frame
    }

    pub fn verify_approval(
        &self,
        context: &Context,
        purpose: u8,
        summary: &[u8; 32],
        frame: &[u8],
        previous: &[u8],
    ) -> Result<bool, Error> {
        if frame.len() != 65 || frame[0] > 1 {
            return Err(Error::ApprovalFrame);
        }
        let public = match purpose {
            4 if previous.is_empty() => &context.sender_id,
            5 if previous.len() == 65 && previous[0] == 1 => &context.receiver_id,
            _ => return Err(Error::Identity),
        };
        verify_proof(
            public,
            context,
            purpose,
            &self.parts(summary, &frame[..1], previous),
            &frame[1..],
        )?;
        Ok(frame[0] == 1)
    }
}

// Directory recovery message contract is intentionally test-only until the
// separate lifecycle and wire review is accepted.
#[cfg(test)]
pub mod directory_resume;
