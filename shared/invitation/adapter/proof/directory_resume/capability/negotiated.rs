//! Test-only new signature purpose bound to the exact selected profile
//! and both verified capability records. Not Registry or Core authority.

use super::*;

const NEGOTIATED_DOMAIN: &[u8] = b"sendmer/invitation-directory-resume-negotiated/v1\0";
const BOOTSTRAP_PROFILE: [u8; 5] = [0, 3, 0, 1, 1];

pub struct NegotiatedBinding {
    binding: DirectoryResumeBinding,
    offer: [u8; RECORD_BYTES],
    reply: [u8; RECORD_BYTES],
}

impl NegotiatedBinding {
    pub fn offer(
        binding: &DirectoryResumeBinding,
        enabled: bool,
        key: &SigningKey,
    ) -> Result<[u8; RECORD_BYTES], Error> {
        sender_offer(V1, binding, enabled, key)
    }

    pub fn reply(
        binding: &DirectoryResumeBinding,
        enabled: bool,
        offer: &[u8],
        key: &SigningKey,
    ) -> Result<[u8; RECORD_BYTES], Error> {
        receiver_reply(V1, binding, enabled, offer, key)
    }

    // Only the test-only typed delivery path supplies the binding and
    // original locally signed record. A proof does not establish liveness.
    pub fn accept(
        binding: DirectoryResumeBinding,
        offer: &[u8],
        reply: &[u8],
    ) -> Result<Option<Self>, Error> {
        if !both_opted_in(V1, &binding, offer, reply)? {
            return Ok(None);
        }
        Ok(Some(Self {
            binding,
            offer: offer.try_into().map_err(|_| Error::Offer)?,
            reply: reply.try_into().map_err(|_| Error::Offer)?,
        }))
    }

    fn message(&self, purpose: u8, request: &[u8]) -> Vec<u8> {
        [
            NEGOTIATED_DOMAIN,
            &[purpose],
            &BOOTSTRAP_PROFILE,
            &self.binding.request_message(),
            &self.offer,
            &self.reply,
            request,
        ]
        .concat()
    }

    pub fn sign_request(&self, key: &SigningKey) -> Result<[u8; 64], Error> {
        if key.verifying_key().to_bytes() != self.binding.context.receiver_id {
            return Err(Error::Identity);
        }
        Ok(key.sign(&self.message(1, &[])).to_bytes())
    }

    pub fn verify_request(&self, request: &[u8]) -> Result<(), Error> {
        verify(
            &self.binding.context.receiver_id,
            &self.message(1, &[]),
            request,
        )
    }

    pub fn sign_grant(&self, key: &SigningKey, request: &[u8]) -> Result<[u8; 64], Error> {
        if key.verifying_key().to_bytes() != self.binding.context.sender_id {
            return Err(Error::Identity);
        }
        self.verify_request(request)?;
        Ok(key.sign(&self.message(2, request)).to_bytes())
    }

    // The original signed receipt is not a new recovery signature.
    // Retain purpose 6 and the exact original approved delivery binding.
    pub fn sign_receipt(&self, key: &SigningKey) -> Result<[u8; 64], Error> {
        let binding = &self.binding;
        if key.verifying_key().to_bytes() != binding.context.receiver_id {
            return Err(Error::Identity);
        }
        Ok(sign_proof(
            key,
            &binding.context,
            6,
            &[
                &binding.summary.digest(),
                &binding.approvals[0],
                &binding.approvals[1],
                &binding.envelope_digest,
            ],
        ))
    }

    pub fn verify_receipt(&self, receipt: &[u8]) -> Result<(), Error> {
        let binding = &self.binding;
        verify_proof(
            &binding.context.receiver_id,
            &binding.context,
            6,
            &[
                &binding.summary.digest(),
                &binding.approvals[0],
                &binding.approvals[1],
                &binding.envelope_digest,
            ],
            receipt,
        )
    }

    pub fn verify_grant(&self, request: &[u8], grant: &[u8]) -> Result<(), Error> {
        self.verify_request(request)?;
        verify(
            &self.binding.context.sender_id,
            &self.message(2, request),
            grant,
        )
    }
}

#[test]
fn negotiated_resume_purpose_is_isolated_from_old_directory_signatures() {
    let f = Fixture::new();
    let binding = f.original();
    let offer = NegotiatedBinding::offer(&binding, true, &f.sender).unwrap();
    let reply = NegotiatedBinding::reply(&binding, true, &offer, &f.receiver).unwrap();
    let negotiated = NegotiatedBinding::accept(binding, &offer, &reply)
        .unwrap()
        .unwrap();
    let request = negotiated.sign_request(&f.receiver).unwrap();
    let grant = negotiated.sign_grant(&f.sender, &request).unwrap();
    negotiated.verify_grant(&request, &grant).unwrap();
    let (old_request, old_grant) = f.signatures(&f.original());
    assert!(negotiated.verify_request(&old_request.0).is_err());
    assert!(negotiated.verify_grant(&request, &old_grant.0).is_err());
    assert!(f.original().verify_request(&request).is_err());
    assert!(f.original().verify_grant(&old_request.0, &grant).is_err());
    assert!(negotiated.sign_request(&f.sender).is_err());
    assert!(negotiated.sign_grant(&f.receiver, &request).is_err());

    // A valid signature for another profile or a modified exact record
    // must not be accepted, even under the original identity.
    let mut wrong_profile = negotiated.message(1, &[]);
    wrong_profile[NEGOTIATED_DOMAIN.len() + 2] ^= 1;
    let signature = f.receiver.sign(&wrong_profile).to_bytes();
    assert!(negotiated.verify_request(&signature).is_err());
    let mut changed = negotiated.message(1, &[]);
    let last = changed.len() - 1;
    changed[last] ^= 1;
    let signature = f.receiver.sign(&changed).to_bytes();
    assert!(negotiated.verify_request(&signature).is_err());
}

#[test]
fn negotiated_resume_requires_verified_bilateral_records() {
    let f = Fixture::new();
    for sender in [false, true] {
        for receiver in [false, true] {
            let binding = f.original();
            let offer = NegotiatedBinding::offer(&binding, sender, &f.sender).unwrap();
            let reply = NegotiatedBinding::reply(&binding, receiver, &offer, &f.receiver).unwrap();
            assert_eq!(
                NegotiatedBinding::accept(binding, &offer, &reply)
                    .unwrap()
                    .is_some(),
                sender && receiver
            );
        }
    }
    let binding = f.original();
    let offer = NegotiatedBinding::offer(&binding, true, &f.sender).unwrap();
    let mut reply = NegotiatedBinding::reply(&binding, true, &offer, &f.receiver).unwrap();
    reply[66] ^= 1;
    assert!(NegotiatedBinding::accept(binding, &offer, &reply).is_err());
}

#[test]
fn negotiated_resume_fixed_vectors_match_independent_ed25519() {
    let f = Fixture::new();
    let binding = f.original();
    let offer = NegotiatedBinding::offer(&binding, true, &f.sender).unwrap();
    let reply = NegotiatedBinding::reply(&binding, true, &offer, &f.receiver).unwrap();
    let binding = NegotiatedBinding::accept(binding, &offer, &reply)
        .unwrap()
        .unwrap();
    let request = binding.sign_request(&f.receiver).unwrap();
    let grant = binding.sign_grant(&f.sender, &request).unwrap();
    let a = binding.message(1, &[]);
    let b = binding.message(2, &request);
    assert_eq!((a.len(), b.len()), (663, 727));
    assert_eq!(
        Sha256Hash::digest(&a).as_slice(),
        hex::<32>("9de03fbadf31efa03573a6a12d39c117f8f5b10b1174e35fdeec425c7e78bd03")
    );
    assert_eq!(
        Sha256Hash::digest(&b).as_slice(),
        hex::<32>("60044917a3c79b3470a45e7d4d6ebb4cc0a3c6bb8a94a96ebf7b6f0cf96b17c6")
    );
    assert_eq!(
        request,
        hex::<64>(concat!(
            "b3aa6f7aa8d38a201e06f1f8e765af9ac3d5571ea2e4386b8ee9aa817848569f",
            "055beca4311ba763f88280d314229e9c5d132bf4f40c2c815746277cff308701"
        ))
    );
    assert_eq!(
        grant,
        hex::<64>(concat!(
            "83a51e495ca0093dd7f99a354457526ae59e83987fd9f90b453e9f9c76fc39f1e",
            "aa3468d8e69d42ad60d298acb1d68f6143c01a72e9c9069055a3864f188390b"
        ))
    );
    binding.verify_grant(&request, &grant).unwrap();
}

#[test]
fn negotiated_receipt_retains_original_purpose_and_delivery_binding() {
    let f = Fixture::new();
    let original = f.original();
    let expected = sign_proof(
        &f.receiver,
        &original.context,
        6,
        &[
            &original.summary.digest(),
            &original.approvals[0],
            &original.approvals[1],
            &original.envelope_digest,
        ],
    );
    let offer = NegotiatedBinding::offer(&original, true, &f.sender).unwrap();
    let reply = NegotiatedBinding::reply(&original, true, &offer, &f.receiver).unwrap();
    let negotiated = NegotiatedBinding::accept(original, &offer, &reply)
        .unwrap()
        .unwrap();
    let receipt = negotiated.sign_receipt(&f.receiver).unwrap();
    assert_eq!(receipt, expected);
    negotiated.verify_receipt(&receipt).unwrap();
    assert!(negotiated.sign_receipt(&f.sender).is_err());
    let request = negotiated.sign_request(&f.receiver).unwrap();
    let grant = negotiated.sign_grant(&f.sender, &request).unwrap();
    assert!(negotiated.verify_receipt(&request).is_err());
    assert!(negotiated.verify_receipt(&grant).is_err());
    let mut corrupt = receipt;
    corrupt[0] ^= 1;
    assert!(negotiated.verify_receipt(&corrupt).is_err());
    let other = f.binding(f.context.clone(), f.summary, &[13; 64]);
    let offer = NegotiatedBinding::offer(&other, true, &f.sender).unwrap();
    let reply = NegotiatedBinding::reply(&other, true, &offer, &f.receiver).unwrap();
    let other = NegotiatedBinding::accept(other, &offer, &reply)
        .unwrap()
        .unwrap();
    assert!(other.verify_receipt(&receipt).is_err());
}
