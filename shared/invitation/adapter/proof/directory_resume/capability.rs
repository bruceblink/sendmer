//! Test-only capability transcript candidate, not a wire profile or grant.
//! The selected profile must originate from trusted local input; these
//! helpers do not negotiate it on the network or prove peer liveness.

use super::*;

const CAPABILITY_DOMAIN: &[u8] = b"sendmer/invitation-directory-resume-capability/v1\0";
const PROFILE_V1: [u8; 2] = 1_u16.to_be_bytes();
pub const RECORD_BYTES: usize = 67;

#[derive(Clone, Copy)]
enum ExpectedProfile {
    Legacy,
    RecoveryV1,
}

impl ExpectedProfile {
    const fn check(self) -> Result<(), Error> {
        match self {
            Self::Legacy => Err(Error::Offer),
            Self::RecoveryV1 => Ok(()),
        }
    }
}

// The exact authenticated delivery is already bound by the 473-byte v1
// directory request message. This independent domain binds role, profile,
// explicit local intent and, for the reply, the exact signed sender record.
fn message(binding: &DirectoryResumeBinding, role: u8, header: &[u8], offer: &[u8]) -> Vec<u8> {
    [
        CAPABILITY_DOMAIN,
        &[role],
        &binding.request_message(),
        header,
        offer,
    ]
    .concat()
}

fn sign_record(
    binding: &DirectoryResumeBinding,
    role: u8,
    enabled: bool,
    offer: &[u8],
    key: &SigningKey,
) -> Result<[u8; RECORD_BYTES], Error> {
    let identity = match role {
        1 => binding.context.sender_id,
        2 => binding.context.receiver_id,
        _ => return Err(Error::Identity),
    };
    if key.verifying_key().to_bytes() != identity
        || binding.context.sender_id == binding.context.receiver_id
    {
        return Err(Error::Identity);
    }
    let mut record = [0; RECORD_BYTES];
    record[..2].copy_from_slice(&PROFILE_V1);
    record[2] = u8::from(enabled);
    let sig = key.sign(&message(binding, role, &record[..3], offer));
    record[3..].copy_from_slice(&sig.to_bytes());
    Ok(record)
}

fn verify_record(
    binding: &DirectoryResumeBinding,
    role: u8,
    record: &[u8],
    offer: &[u8],
) -> Result<bool, Error> {
    if record.len() != RECORD_BYTES || record[..2] != PROFILE_V1 || record[2] > 1 {
        return Err(Error::Offer);
    }
    if binding.context.sender_id == binding.context.receiver_id {
        return Err(Error::Identity);
    }
    let identity = match role {
        1 => &binding.context.sender_id,
        2 => &binding.context.receiver_id,
        _ => return Err(Error::Identity),
    };
    verify(
        identity,
        &message(binding, role, &record[..3], offer),
        &record[3..],
    )?;
    Ok(record[2] == 1)
}

fn sender_offer(
    profile: ExpectedProfile,
    binding: &DirectoryResumeBinding,
    enabled: bool,
    key: &SigningKey,
) -> Result<[u8; RECORD_BYTES], Error> {
    profile.check()?;
    sign_record(binding, 1, enabled, &[], key)
}

fn receiver_reply(
    profile: ExpectedProfile,
    binding: &DirectoryResumeBinding,
    enabled: bool,
    offer: &[u8],
    key: &SigningKey,
) -> Result<[u8; RECORD_BYTES], Error> {
    profile.check()?;
    verify_record(binding, 1, offer, &[])?;
    sign_record(binding, 2, enabled, offer, key)
}

// A verified pair is only a cryptographic compatibility observation.
// It neither spends the Registry grant nor permits any Core operation.
fn both_opted_in(
    profile: ExpectedProfile,
    binding: &DirectoryResumeBinding,
    offer: &[u8],
    reply: &[u8],
) -> Result<bool, Error> {
    profile.check()?;
    let sender = verify_record(binding, 1, offer, &[])?;
    let receiver = verify_record(binding, 2, reply, offer)?;
    Ok(sender && receiver)
}

const V1: ExpectedProfile = ExpectedProfile::RecoveryV1;

#[test]
fn capability_requires_bilateral_explicit_opt_in() {
    let f = Fixture::new();
    let binding = f.original();
    for sender in [false, true] {
        for receiver in [false, true] {
            let offer = sender_offer(V1, &binding, sender, &f.sender).unwrap();
            let reply = receiver_reply(V1, &binding, receiver, &offer, &f.receiver).unwrap();
            assert_eq!(
                both_opted_in(V1, &binding, &offer, &reply),
                Ok(sender && receiver)
            );
        }
    }
}

#[test]
fn capability_legacy_and_absent_records_fail_closed() {
    let f = Fixture::new();
    let binding = f.original();
    let offer = sender_offer(V1, &binding, true, &f.sender).unwrap();
    let reply = receiver_reply(V1, &binding, true, &offer, &f.receiver).unwrap();
    assert_eq!(
        sender_offer(ExpectedProfile::Legacy, &binding, true, &f.sender),
        Err(Error::Offer)
    );
    assert_eq!(
        receiver_reply(ExpectedProfile::Legacy, &binding, true, &offer, &f.receiver),
        Err(Error::Offer)
    );
    assert_eq!(
        both_opted_in(ExpectedProfile::Legacy, &binding, &offer, &reply),
        Err(Error::Offer)
    );
    for (a, b) in [(&[][..], &reply[..]), (&offer[..], &[][..])] {
        assert_eq!(both_opted_in(V1, &binding, a, b), Err(Error::Offer));
    }
}

#[test]
fn capability_rejects_unknown_profile_and_malformed_or_tampered_records() {
    let f = Fixture::new();
    let binding = f.original();
    let offer = sender_offer(V1, &binding, true, &f.sender).unwrap();
    let reply = receiver_reply(V1, &binding, true, &offer, &f.receiver).unwrap();
    for index in [0, 1, 2, 3, 66] {
        let mut bad = offer;
        bad[index] ^= 1;
        assert!(receiver_reply(V1, &binding, true, &bad, &f.receiver).is_err());
        assert!(both_opted_in(V1, &binding, &bad, &reply).is_err());
        let mut bad = reply;
        bad[index] ^= 1;
        assert!(both_opted_in(V1, &binding, &offer, &bad).is_err());
    }
    let mut bad = reply;
    bad[2] = 2;
    assert_eq!(both_opted_in(V1, &binding, &offer, &bad), Err(Error::Offer));
    assert!(both_opted_in(V1, &binding, &offer[..66], &reply).is_err());
    assert!(both_opted_in(V1, &binding, &offer, &[0; 68]).is_err());
    // An unsupported profile is rejected even with a valid signature over it.
    let mut bad = offer;
    bad[..2].copy_from_slice(&2_u16.to_be_bytes());
    let sig = f.sender.sign(&message(&binding, 1, &bad[..3], &[]));
    bad[3..].copy_from_slice(&sig.to_bytes());
    assert_eq!(
        receiver_reply(V1, &binding, true, &bad, &f.receiver),
        Err(Error::Offer)
    );
}

#[test]
fn capability_binds_original_session_summary_approvals_and_ticket() {
    let f = Fixture::new();
    let binding = f.original();
    let offer = sender_offer(V1, &binding, true, &f.sender).unwrap();
    let reply = receiver_reply(V1, &binding, true, &offer, &f.receiver).unwrap();
    for changed in [
        f.binding(
            Context {
                attempt_id: [42; 16],
                ..f.context
            },
            f.summary,
            &ENVELOPE,
        ),
        f.binding(
            Context {
                envelope_digest: [42; 32],
                ..f.context
            },
            f.summary,
            &ENVELOPE,
        ),
        f.binding(
            f.context.clone(),
            DirectorySummary {
                total_size_bytes: 42,
                ..f.summary
            },
            &ENVELOPE,
        ),
        f.binding(f.context.clone(), f.summary, &[42; 64]),
    ] {
        assert!(receiver_reply(V1, &changed, true, &offer, &f.receiver).is_err());
        assert!(both_opted_in(V1, &changed, &offer, &reply).is_err());
    }
    // Another valid approval transcript of the same content and identities.
    let mut transcript = f.transcript;
    transcript.ca[0] ^= 1;
    let digest = f.summary.digest();
    let a = transcript.sign_approval(&f.sender, &f.context, 4, &digest, true, &[]);
    let b = transcript.sign_approval(&f.receiver, &f.context, 5, &digest, true, &a);
    let changed =
        DirectoryResumeBinding::new(f.context.clone(), f.summary, &transcript, [a, b], &ENVELOPE)
            .unwrap();
    assert!(both_opted_in(V1, &changed, &offer, &reply).is_err());
}

#[test]
fn capability_reply_binds_exact_offer_and_separates_roles_and_domains() {
    let f = Fixture::new();
    let binding = f.original();
    let offer = sender_offer(V1, &binding, true, &f.sender).unwrap();
    let denied = sender_offer(V1, &binding, false, &f.sender).unwrap();
    let reply = receiver_reply(V1, &binding, true, &offer, &f.receiver).unwrap();
    assert!(both_opted_in(V1, &binding, &denied, &reply).is_err());
    assert!(sender_offer(V1, &binding, true, &f.receiver).is_err());
    assert!(receiver_reply(V1, &binding, true, &offer, &f.sender).is_err());
    assert!(both_opted_in(V1, &binding, &reply, &offer).is_err());

    let (request, grant) = f.signatures(&binding);
    let mut wrong = reply;
    wrong[3..].copy_from_slice(&request.0);
    assert!(both_opted_in(V1, &binding, &offer, &wrong).is_err());
    let mut wrong = offer;
    wrong[3..].copy_from_slice(&grant.0);
    assert!(both_opted_in(V1, &binding, &wrong, &reply).is_err());
    assert!(binding.verify_request(&reply[3..]).is_err());
    assert!(binding.verify_grant(&request.0, &offer[3..]).is_err());
}

#[test]
fn capability_fixed_vectors_match_independent_ed25519() {
    let f = Fixture::new();
    let binding = f.original();
    let offer = sender_offer(V1, &binding, true, &f.sender).unwrap();
    let reply = receiver_reply(V1, &binding, true, &offer, &f.receiver).unwrap();
    let a = message(&binding, 1, &offer[..3], &[]);
    let b = message(&binding, 2, &reply[..3], &offer);
    assert_eq!((a.len(), b.len()), (527, 594));
    assert_eq!(
        Sha256Hash::digest(&a).as_slice(),
        hex::<32>("ae1f4fe3ae9557f058e88214a5c552d54ee66770f5d83a095143cc2e3437022b")
    );
    assert_eq!(
        Sha256Hash::digest(&b).as_slice(),
        hex::<32>("bea4f298a179d8babe13242a3cdc4e271eafa96066b9dd239229d28cb2d13812")
    );
    assert_eq!(
        offer,
        hex::<67>(concat!(
            "000101295874de195ebd85a9c4429d62f3b7ae8189b0a9acfbe6622f708b06ec05c9",
            "f19050db4547c0246cb7286cba6b9b0edf3a5e678636230d9c76a3dd603b903d0d"
        ))
    );
    assert_eq!(
        reply,
        hex::<67>(concat!(
            "000101d84a3550ad97cd553795cf343bfe00e67c47bf5046ac652635496e34653c7",
            "134f8036be1c91c018404941cef65b85e7ff1f8b4877cd3e8ceb15a39c7db1e0408"
        ))
    );
    assert_eq!(both_opted_in(V1, &binding, &offer, &reply), Ok(true));
    // Offline verification is stateless, not replay prevention.
    assert_eq!(both_opted_in(V1, &binding, &offer, &reply), Ok(true));
}

mod negotiated;
pub use negotiated::NegotiatedBinding;

#[cfg(test)]
mod production_v2;
