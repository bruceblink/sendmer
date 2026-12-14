//! Candidate fixed directory resume signature encoding.
//! Test-only proof encoding. No wire, key exposure or production retry authorization.

use super::*;
use crate::invitation::{MAX_TICKET_PAYLOAD, TAG_BYTES, admission::consent::DirectorySummary};
use pakery_core::crypto::Hash;
use pakery_crypto::Sha256Hash;

const DOMAIN: &[u8] = b"sendmer/invitation-directory-resume/v1\0";
const REQUEST: u8 = 1;
const GRANT: u8 = 2;
const SEQUENCE: u8 = 1;
const CONTEXT_BYTES: usize = 171;
const REQUEST_BYTES: usize = 473;
const GRANT_BYTES: usize = 537;

pub struct DirectoryResumeRequest([u8; 64]);
pub struct DirectoryResumeGrant([u8; 64]);

pub struct DirectoryResumeBinding {
    context: Context,
    summary: DirectorySummary,
    approvals: [[u8; 65]; 2],
    envelope_digest: [u8; 32],
}

#[cfg(feature = "invitation")]
impl DirectoryResumeRequest {
    pub(crate) const fn bytes(&self) -> &[u8; 64] {
        &self.0
    }
}

#[cfg(feature = "invitation")]
impl DirectoryResumeGrant {
    pub(crate) const fn bytes(&self) -> &[u8; 64] {
        &self.0
    }
}

impl DirectoryResumeBinding {
    // Only called by the test bridge on an existing typed approved delivery.
    // The approval and AEAD checks are performed by that original delivery.
    #[cfg(feature = "invitation")]
    pub(crate) const fn from_approved_delivery(
        context: Context,
        summary: DirectorySummary,
        approvals: [[u8; 65]; 2],
        envelope_digest: [u8; 32],
    ) -> Self {
        Self {
            context,
            summary,
            approvals,
            envelope_digest,
        }
    }

    // Test-only construction from checked bilateral approvals. Actual live
    // construction must consume the original typed approved delivery.
    pub(crate) fn new(
        context: Context,
        summary: DirectorySummary,
        transcript: &ApprovalTranscript,
        approvals: [[u8; 65]; 2],
        envelope: &[u8],
    ) -> Result<Self, Error> {
        if context.sender_id == context.receiver_id {
            return Err(Error::Identity);
        }
        if summary.file_count > summary.entry_count {
            return Err(Error::Summary);
        }
        if !(12 + 1 + TAG_BYTES..=12 + MAX_TICKET_PAYLOAD + TAG_BYTES).contains(&envelope.len()) {
            return Err(Error::PayloadSize);
        }
        let digest = summary.digest();
        if !transcript.verify_approval(&context, 4, &digest, &approvals[0], &[])?
            || !transcript.verify_approval(&context, 5, &digest, &approvals[1], &approvals[0])?
        {
            return Err(Error::ApprovalFrame);
        }
        Ok(Self {
            context,
            summary,
            approvals,
            envelope_digest: Sha256Hash::digest(envelope)
                .try_into()
                .expect("SHA-256 size"),
        })
    }

    fn request_message(&self) -> [u8; REQUEST_BYTES] {
        self.message::<REQUEST_BYTES>(REQUEST, &[])
    }

    fn grant_message(&self, request: &DirectoryResumeRequest) -> [u8; GRANT_BYTES] {
        self.message::<GRANT_BYTES>(GRANT, &request.0)
    }

    fn message<const N: usize>(&self, purpose: u8, request: &[u8]) -> [u8; N] {
        let context = self.context.bytes();
        assert_eq!(context.len(), CONTEXT_BYTES);
        [
            DOMAIN,
            &[purpose],
            context.as_slice(),
            &self.summary.encode(),
            &self.approvals[0],
            &self.approvals[1],
            &self.envelope_digest,
            &[SEQUENCE],
            request,
        ]
        .concat()
        .try_into()
        .expect("fixed candidate transcript")
    }

    pub(crate) fn sign_request(&self, key: &SigningKey) -> Result<DirectoryResumeRequest, Error> {
        if key.verifying_key().to_bytes() != self.context.receiver_id {
            return Err(Error::Identity);
        }
        Ok(DirectoryResumeRequest(
            key.sign(&self.request_message()).to_bytes(),
        ))
    }

    pub(crate) fn verify_request(&self, request: &[u8]) -> Result<DirectoryResumeRequest, Error> {
        verify(&self.context.receiver_id, &self.request_message(), request)?;
        Ok(DirectoryResumeRequest(
            request.try_into().map_err(|_| Error::Identity)?,
        ))
    }

    pub(crate) fn sign_grant(
        &self,
        key: &SigningKey,
        request: &[u8],
    ) -> Result<DirectoryResumeGrant, Error> {
        if key.verifying_key().to_bytes() != self.context.sender_id {
            return Err(Error::Identity);
        }
        let request = self.verify_request(request)?;
        Ok(DirectoryResumeGrant(
            key.sign(&self.grant_message(&request)).to_bytes(),
        ))
    }

    pub(crate) fn verify_grant(&self, request: &[u8], grant: &[u8]) -> Result<(), Error> {
        let request = self.verify_request(request)?;
        verify(
            &self.context.sender_id,
            &self.grant_message(&request),
            grant,
        )
    }
}

fn verify(public: &[u8; 32], message: &[u8], signature: &[u8]) -> Result<(), Error> {
    let key = VerifyingKey::from_bytes(public).map_err(|_| Error::Identity)?;
    let signature = Signature::from_slice(signature).map_err(|_| Error::Identity)?;
    key.verify_strict(message, &signature)
        .map_err(|_| Error::Identity)
}

const ENVELOPE: [u8; 64] = [12; 64];

struct Fixture {
    receiver: SigningKey,
    sender: SigningKey,
    context: Context,
    summary: DirectorySummary,
    transcript: ApprovalTranscript,
}

impl Fixture {
    fn new() -> Self {
        let receiver = SigningKey::from_bytes(&[0x11; 32]);
        let sender = SigningKey::from_bytes(&[0x22; 32]);
        let context = Context {
            invitation_id: [1; 16],
            attempt_id: [2; 16],
            expires_at_ms: 123456789,
            receiver_id: receiver.verifying_key().to_bytes(),
            sender_id: sender.verifying_key().to_bytes(),
            envelope_digest: [5; 32],
        };
        let summary = DirectorySummary {
            entry_count: 3,
            file_count: 2,
            total_size_bytes: 12345,
            manifest_bytes: 512,
            manifest_digest: [6; 32],
            payload_root_digest: [7; 32],
        };
        let transcript = ApprovalTranscript {
            pa: [8; 65],
            pb: [9; 65],
            ca: [10; 32],
            cb: [11; 32],
        };
        Self {
            receiver,
            sender,
            context,
            summary,
            transcript,
        }
    }

    fn approvals(&self, context: &Context, summary: DirectorySummary) -> [[u8; 65]; 2] {
        let digest = summary.digest();
        let sender = self
            .transcript
            .sign_approval(&self.sender, context, 4, &digest, true, &[]);
        let receiver =
            self.transcript
                .sign_approval(&self.receiver, context, 5, &digest, true, &sender);
        [sender, receiver]
    }

    fn binding(
        &self,
        context: Context,
        summary: DirectorySummary,
        envelope: &[u8],
    ) -> DirectoryResumeBinding {
        let approvals = self.approvals(&context, summary);
        DirectoryResumeBinding::new(context, summary, &self.transcript, approvals, envelope)
            .unwrap()
    }

    fn original(&self) -> DirectoryResumeBinding {
        self.binding(self.context.clone(), self.summary, &ENVELOPE)
    }

    fn signatures(
        &self,
        binding: &DirectoryResumeBinding,
    ) -> (DirectoryResumeRequest, DirectoryResumeGrant) {
        let request = binding.sign_request(&self.receiver).unwrap();
        let grant = binding.sign_grant(&self.sender, &request.0).unwrap();
        (request, grant)
    }
}

fn hex<const N: usize>(s: &str) -> [u8; N] {
    assert_eq!(s.len(), N * 2);
    std::array::from_fn(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
}

#[test]
fn directory_resume_fixed_vectors_match_independent_ed25519() {
    let f = Fixture::new();
    let b = f.original();
    let (request, grant) = f.signatures(&b);
    // Independent Python struct/hashlib/cryptography vectors, not derived
    // by the Rust implementation under test.
    assert_eq!(
        Sha256Hash::digest(&b.request_message()).as_slice(),
        hex::<32>("39c885e2583fe268f5c320c399ef1b49f97590172450d55f3632ad31b28e16cc")
    );
    assert_eq!(
        Sha256Hash::digest(&b.grant_message(&request)).as_slice(),
        hex::<32>("6e3eb167ce337300b344daae571642d2c6e9ef3c92cef8dc68d2caa8c4a974f3")
    );
    assert_eq!(
        request.0,
        hex::<64>(concat!(
            "f2783c355b1077b43f219d909bb29a5f5ef67e2bada484653b9c28c24f2368f31",
            "f598ddb2d53fc11d788432476b67b318ef4f37bdbadfd8a9bbaea7e95d2e808"
        ))
    );
    assert_eq!(
        grant.0,
        hex::<64>(concat!(
            "13aeeb571465c9bae6f8ddeb3ce817bbe3c0b9b6d840f08c3e6249a8627c858c5",
            "c2711d37b74e14a7890dbc3e0a477fa9407960ef461d8719a2001b2df073f05"
        ))
    );
    b.verify_request(&request.0).unwrap();
    b.verify_grant(&request.0, &grant.0).unwrap();
    // A cryptographic verification is deliberately stateless. Only a live
    // Registry transition can reject replay and consume a permit.
    b.verify_grant(&request.0, &grant.0).unwrap();
}

#[test]
fn directory_resume_rejects_changed_session_and_summary() {
    let f = Fixture::new();
    let (request, grant) = f.signatures(&f.original());
    for changed in [
        Context {
            invitation_id: [13; 16],
            ..f.context
        },
        Context {
            attempt_id: [13; 16],
            ..f.context
        },
        Context {
            expires_at_ms: f.context.expires_at_ms + 1,
            ..f.context
        },
        Context {
            envelope_digest: [13; 32],
            ..f.context
        },
    ] {
        let b = f.binding(changed, f.summary, &ENVELOPE);
        assert!(b.verify_request(&request.0).is_err());
        let next = b.sign_request(&f.receiver).unwrap();
        assert!(b.verify_grant(&next.0, &grant.0).is_err());
    }
    for changed in [
        DirectorySummary {
            entry_count: 4,
            ..f.summary
        },
        DirectorySummary {
            file_count: 1,
            ..f.summary
        },
        DirectorySummary {
            total_size_bytes: 12346,
            ..f.summary
        },
        DirectorySummary {
            manifest_bytes: 513,
            ..f.summary
        },
        DirectorySummary {
            manifest_digest: [13; 32],
            ..f.summary
        },
        DirectorySummary {
            payload_root_digest: [13; 32],
            ..f.summary
        },
    ] {
        let b = f.binding(f.context.clone(), changed, &ENVELOPE);
        assert!(b.verify_request(&request.0).is_err());
        let next = b.sign_request(&f.receiver).unwrap();
        assert!(b.verify_grant(&next.0, &grant.0).is_err());
    }
    let b = f.binding(f.context.clone(), f.summary, &[13; 64]);
    assert!(b.verify_request(&request.0).is_err());
    let next = b.sign_request(&f.receiver).unwrap();
    assert!(b.verify_grant(&next.0, &grant.0).is_err());
}

#[test]
fn directory_resume_rejects_approval_and_identity_substitution() {
    let f = Fixture::new();
    let approvals = f.approvals(&f.context, f.summary);
    for i in 0..2 {
        let mut bad = approvals;
        bad[i][1] ^= 1;
        assert!(
            DirectoryResumeBinding::new(
                f.context.clone(),
                f.summary,
                &f.transcript,
                bad,
                &ENVELOPE
            )
            .is_err()
        );
    }
    let reject =
        f.transcript
            .sign_approval(&f.sender, &f.context, 4, &f.summary.digest(), false, &[]);
    assert!(
        DirectoryResumeBinding::new(
            f.context.clone(),
            f.summary,
            &f.transcript,
            [reject, approvals[1]],
            &ENVELOPE
        )
        .is_err()
    );
    let b = f.original();
    let (request, grant) = f.signatures(&b);
    assert!(b.sign_request(&f.sender).is_err());
    assert!(b.sign_grant(&f.receiver, &request.0).is_err());
    let mut wrong = request.0;
    wrong[0] ^= 1;
    assert!(b.sign_grant(&f.sender, &wrong).is_err());
    assert!(b.verify_grant(&wrong, &grant.0).is_err());
    let mut wrong = grant.0;
    wrong[63] ^= 1;
    assert!(b.verify_grant(&request.0, &wrong).is_err());
    assert!(b.verify_request(&request.0[..63]).is_err());
    assert!(b.verify_grant(&request.0, &grant.0[..63]).is_err());
    assert!(b.verify_request(&[0; 65]).is_err());
    assert!(b.verify_grant(&request.0, &[0; 65]).is_err());
    assert!(b.verify_request(&grant.0).is_err());
    assert!(b.verify_grant(&request.0, &request.0).is_err());
    let mut swapped = f.context.clone();
    std::mem::swap(&mut swapped.sender_id, &mut swapped.receiver_id);
    assert!(
        DirectoryResumeBinding::new(swapped, f.summary, &f.transcript, approvals, &ENVELOPE)
            .is_err()
    );
}

#[test]
fn directory_resume_domain_isolated_from_existing_file_receipt_and_resume() {
    let f = Fixture::new();
    let b = f.original();
    let (request, grant) = f.signatures(&b);
    let summary = f.summary.digest();
    let parts: [&[u8]; 5] = [
        &summary,
        &b.approvals[0],
        &b.approvals[1],
        &b.envelope_digest,
        &[1],
    ];
    let old_request = sign_proof(&f.receiver, &f.context, 7, &parts);
    let old_grant = sign_proof(
        &f.sender,
        &f.context,
        8,
        &[
            parts[0],
            parts[1],
            parts[2],
            parts[3],
            parts[4],
            &old_request,
        ],
    );
    let receipt = sign_proof(&f.receiver, &f.context, 6, &parts[..4]);
    assert!(b.verify_request(&old_request).is_err());
    assert!(b.verify_request(&receipt).is_err());
    assert!(b.verify_grant(&request.0, &old_grant).is_err());
    assert!(verify_proof(&f.context.receiver_id, &f.context, 7, &parts, &request.0).is_err());
    assert!(
        verify_proof(
            &f.context.receiver_id,
            &f.context,
            6,
            &parts[..4],
            &request.0
        )
        .is_err()
    );
    assert!(
        verify_proof(
            &f.context.sender_id,
            &f.context,
            8,
            &[parts[0], parts[1], parts[2], parts[3], parts[4], &request.0,],
            &grant.0
        )
        .is_err()
    );
    // The old format remains internally valid and unchanged.
    verify_proof(&f.context.receiver_id, &f.context, 7, &parts, &old_request).unwrap();
    verify_proof(&f.context.receiver_id, &f.context, 6, &parts[..4], &receipt).unwrap();
    verify_proof(
        &f.context.sender_id,
        &f.context,
        8,
        &[
            parts[0],
            parts[1],
            parts[2],
            parts[3],
            parts[4],
            &old_request,
        ],
        &old_grant,
    )
    .unwrap();
}

#[test]
fn directory_resume_rejects_other_valid_approvals_and_identities() {
    let mut f = Fixture::new();
    let original = f.original();
    let (request, grant) = f.signatures(&original);
    // A second valid approval transcript with all other fields identical.
    f.transcript.ca[0] ^= 1;
    let other = f.original();
    assert_ne!(other.approvals, original.approvals);
    assert!(other.verify_request(&request.0).is_err());
    let next = other.sign_request(&f.receiver).unwrap();
    assert!(other.verify_grant(&next.0, &grant.0).is_err());

    // Each replacement identity has its own valid bilateral approvals.
    for receiver in [true, false] {
        let mut changed = Fixture::new();
        let new_key = SigningKey::from_bytes(&[0x33; 32]);
        if receiver {
            changed.context.receiver_id = new_key.verifying_key().to_bytes();
            changed.receiver = new_key;
        } else {
            changed.context.sender_id = new_key.verifying_key().to_bytes();
            changed.sender = new_key;
        }
        let binding = changed.original();
        let (next, next_grant) = changed.signatures(&binding);
        binding.verify_grant(&next.0, &next_grant.0).unwrap();
        assert!(binding.verify_request(&request.0).is_err());
        assert!(binding.verify_grant(&next.0, &grant.0).is_err());
    }
}

#[test]
fn directory_resume_binding_rejects_denial_and_invalid_envelope() {
    let f = Fixture::new();
    let approvals = f.approvals(&f.context, f.summary);
    let denied = f.transcript.sign_approval(
        &f.receiver,
        &f.context,
        5,
        &f.summary.digest(),
        false,
        &approvals[0],
    );
    assert!(
        DirectoryResumeBinding::new(
            f.context.clone(),
            f.summary,
            &f.transcript,
            [approvals[0], denied],
            &ENVELOPE,
        )
        .is_err()
    );
    for envelope in [
        vec![0; 12 + TAG_BYTES],
        vec![0; 12 + MAX_TICKET_PAYLOAD + TAG_BYTES + 1],
    ] {
        assert!(
            DirectoryResumeBinding::new(
                f.context.clone(),
                f.summary,
                &f.transcript,
                approvals,
                &envelope,
            )
            .is_err()
        );
    }
}

#[test]
fn directory_resume_rejects_impossible_summary_and_shared_identity() {
    let f = Fixture::new();
    let summary = DirectorySummary {
        file_count: f.summary.entry_count + 1,
        ..f.summary
    };
    assert!(matches!(
        DirectoryResumeBinding::new(
            f.context.clone(),
            summary,
            &f.transcript,
            f.approvals(&f.context, summary),
            &ENVELOPE,
        ),
        Err(Error::Summary)
    ));

    let mut shared = Fixture::new();
    shared.sender = SigningKey::from_bytes(&[0x11; 32]);
    shared.context.sender_id = shared.context.receiver_id;
    assert!(matches!(
        DirectoryResumeBinding::new(
            shared.context.clone(),
            shared.summary,
            &shared.transcript,
            shared.approvals(&shared.context, shared.summary),
            &ENVELOPE,
        ),
        Err(Error::Identity)
    ));
}

#[test]
fn directory_resume_accepts_envelope_length_boundaries_only_as_binding() {
    let f = Fixture::new();
    for size in [12 + 1 + TAG_BYTES, 12 + MAX_TICKET_PAYLOAD + TAG_BYTES] {
        let envelope = vec![0; size];
        let binding = f.binding(f.context.clone(), f.summary, &envelope);
        let (request, grant) = f.signatures(&binding);
        binding.verify_grant(&request.0, &grant.0).unwrap();
    }
}

pub mod capability;
