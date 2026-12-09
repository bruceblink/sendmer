//! Existing candidate identity-proof encoding. Callers must enforce role and phase.
use crate::{Context, Error};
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
