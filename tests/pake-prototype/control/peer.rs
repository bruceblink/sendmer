//! Each worker owns its own ephemeral key and PAKE state. The harness pins
//! the two public keys out of band; no discovery or trust bootstrap is claimed.
use super::super::{
    CONTEXT_DOMAIN, Context, PartyA, PartyB, Pending, Receiver, Sealed, Sender, Spake2P256,
    password_scalar, validate_share,
};
use super::approval::{Gate, Policy};
use super::wire::{Fault, Kind, Wire};
use crate::lifecycle::Party;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use pakery_core::crypto::Hash;
use pakery_crypto::Sha256Hash;
use std::io::{self, Read};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

pub(super) const DEADLINE: Duration = Duration::from_secs(30);
pub(super) const CONTEXT_BYTES: usize = 171;
const PROOF_DOMAIN: &[u8] = b"sendmer/invitation-identity-proof/v1\0";
const FIXTURE: &[u8] = include_bytes!("../../fixtures/invitation_ticket_payload_v1.json");
const SUMMARY: &[u8] = include_bytes!("../../fixtures/invitation_summary_v1.json");
const PASSWORD: &[u8] = b"alpha bravo charlie delta echo foxtrot";
const WRONG_PASSWORD: &[u8] = b"alpha bravo charlie delta echo wrong";

#[derive(Clone, Copy)]
pub(super) enum Role {
    Receiver,
    Sender,
}

impl Role {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Receiver => "receiver",
            Self::Sender => "sender",
        }
    }
}

fn parse_context(bytes: &[u8; CONTEXT_BYTES]) -> Result<Context, Fault> {
    let fields = bytes.strip_prefix(CONTEXT_DOMAIN).ok_or(Fault::Setup)?;
    if fields.len() != 141 || fields[..5] != [0, 1, 0, 1, 1] {
        return Err(Fault::Setup);
    }
    Ok(Context {
        invitation_id: fields[5..21].try_into().unwrap(),
        attempt_id: fields[21..37].try_into().unwrap(),
        expires_at_ms: u64::from_be_bytes(fields[37..45].try_into().unwrap()),
        receiver_id: fields[45..77].try_into().unwrap(),
        sender_id: fields[77..109].try_into().unwrap(),
        envelope_digest: fields[109..141].try_into().unwrap(),
    })
}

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

fn sign(key: &SigningKey, context: &Context, purpose: u8, parts: &[&[u8]]) -> [u8; 64] {
    key.sign(&proof_bytes(context, purpose, parts)).to_bytes()
}

fn verify(
    public: &[u8; 32],
    context: &Context,
    purpose: u8,
    parts: &[&[u8]],
    signature: &[u8],
) -> Result<(), Fault> {
    let key = VerifyingKey::from_bytes(public).map_err(|_| Fault::Identity)?;
    let signature = Signature::from_slice(signature).map_err(|_| Fault::Identity)?;
    key.verify_strict(&proof_bytes(context, purpose, parts), &signature)
        .map_err(|_| Fault::Identity)
}

fn authenticate_sender(
    wire: &mut Wire,
    context: &Context,
    key: &SigningKey,
    password: &[u8],
) -> Result<(Sender, Transcript), Fault> {
    let signed_a = wire.read(Kind::ReceiverShare)?;
    let (pa, signature) = signed_a.split_at(65);
    validate_share(pa).map_err(|_| Fault::Frame)?;
    verify(&context.receiver_id, context, 1, &[pa], signature)?;
    // Reject unpinned identities before doing the candidate KSF work.
    let w = password_scalar(password, context).map_err(|_| Fault::Authentication)?;
    let (a, b) = context.identities();
    let mut rng = rand_core::UnwrapErr(getrandom::SysRng);
    let (pb, state) = PartyB::<Spake2P256>::start(&w, &a, &b, &context.bytes(), &mut rng)
        .map_err(|_| Fault::Authentication)?;
    validate_share(&pb).map_err(|_| Fault::Authentication)?;
    let output = state.finish(pa).map_err(|_| Fault::Authentication)?;
    let signature = sign(key, context, 2, &[pa, &pb]);
    wire.write(Kind::SenderShare, &[pb.as_slice(), &signature].concat())?;

    let pending = Pending {
        output,
        context: context.clone(),
    };
    let ca = wire.read(Kind::ReceiverMac)?;
    let cb = pending.confirmation().to_vec();
    let sender = Sender(pending.confirm(&ca).map_err(|_| Fault::Authentication)?);
    // Never emit cB or an envelope on an unverified cA.
    wire.write(Kind::SenderMac, &cb)?;
    let ready = wire.read(Kind::Ready)?;
    verify(
        &context.receiver_id,
        context,
        3,
        &[pa, &pb, &ca, &cb],
        &ready,
    )?;

    // Ready is proof of the pinned key and transcript, not user consent.
    Ok((
        sender,
        Transcript {
            pa: pa.to_vec(),
            pb,
            ca,
            cb,
        },
    ))
}

fn authenticate_receiver(
    wire: &mut Wire,
    context: &Context,
    key: &SigningKey,
    password: &[u8],
) -> Result<(Receiver, Transcript), Fault> {
    let w = password_scalar(password, context).map_err(|_| Fault::Authentication)?;
    let (a, b) = context.identities();
    let mut rng = rand_core::UnwrapErr(getrandom::SysRng);
    let (pa, state) = PartyA::<Spake2P256>::start(&w, &a, &b, &context.bytes(), &mut rng)
        .map_err(|_| Fault::Authentication)?;
    validate_share(&pa).map_err(|_| Fault::Authentication)?;
    let signature = sign(key, context, 1, &[&pa]);
    wire.write(Kind::ReceiverShare, &[pa.as_slice(), &signature].concat())?;
    let signed_b = wire.read(Kind::SenderShare)?;
    let (pb, signature) = signed_b.split_at(65);
    validate_share(pb).map_err(|_| Fault::Frame)?;
    verify(&context.sender_id, context, 2, &[&pa, pb], signature)?;

    let output = state.finish(pb).map_err(|_| Fault::Authentication)?;
    let pending = Pending {
        output,
        context: context.clone(),
    };
    let ca = pending.confirmation().to_vec();
    wire.write(Kind::ReceiverMac, &ca)?;
    let cb = wire.read(Kind::SenderMac)?;
    let receiver = Receiver(pending.confirm(&cb).map_err(|_| Fault::Authentication)?);
    let ready = sign(key, context, 3, &[&pa, pb, &ca, &cb]);
    wire.write(Kind::Ready, &ready)?;
    Ok((
        receiver,
        Transcript {
            pa,
            pb: pb.to_vec(),
            ca,
            cb,
        },
    ))
}

// Both approvals are signed over the same PAKE transcript and the fixed,
// ticket-free synthetic summary digest. There is no UI or summary transport
// in this fixture. Bind the receiver approval to the actual sender decision.
struct Transcript {
    pa: Vec<u8>,
    pb: Vec<u8>,
    ca: Vec<u8>,
    cb: Vec<u8>,
}

struct Consent<'a> {
    context: &'a Context,
    transcript: Transcript,
    summary: Vec<u8>,
}

impl<'a> Consent<'a> {
    fn new(context: &'a Context, transcript: Transcript) -> Self {
        Self {
            context,
            transcript,
            summary: Sha256Hash::digest(SUMMARY),
        }
    }

    fn parts<'b>(&'b self, decision: &'b [u8], previous: &'b [u8]) -> [&'b [u8]; 7] {
        let t = &self.transcript;
        [
            &t.pa,
            &t.pb,
            &t.ca,
            &t.cb,
            &self.summary,
            decision,
            previous,
        ]
    }

    fn signed(&self, key: &SigningKey, purpose: u8, allow: bool, previous: &[u8]) -> [u8; 65] {
        let mut frame = [0; 65];
        frame[0] = u8::from(allow);
        let signature = sign(
            key,
            self.context,
            purpose,
            &self.parts(&frame[..1], previous),
        );
        frame[1..].copy_from_slice(&signature);
        frame
    }

    fn verify(
        &self,
        public: &[u8; 32],
        purpose: u8,
        frame: &[u8],
        previous: &[u8],
    ) -> Result<bool, Fault> {
        if frame.len() != 65 || frame[0] > 1 {
            return Err(Fault::Frame);
        }
        verify(
            public,
            self.context,
            purpose,
            &self.parts(&frame[..1], previous),
            &frame[1..],
        )?;
        Ok(frame[0] == 1)
    }
}

fn sender_protocol(
    wire: &mut Wire,
    context: &Context,
    key: &SigningKey,
    password: &[u8],
    policy: Policy,
) -> Result<(), Fault> {
    // One admitted attempt, with the complete pinned receiver key and attempt
    // ID, before expensive KSF or SPAKE2 work.
    let mut gate = Gate::admit(context)?;
    let (sender, transcript) = match authenticate_sender(wire, context, key, password) {
        Ok(value) => value,
        Err(error) => {
            gate.failed_authentication();
            return Err(error);
        }
    };
    gate.authenticated()?;
    let consent = Consent::new(context, transcript);
    let approval = consent.signed(key, 4, policy.allows(), &[]);
    let local = gate.decision(Party::Sender, policy.allows());
    // Only a valid local decision can produce an approval/denial frame.
    match local {
        Ok(()) | Err(Fault::Rejected) => wire.write(Kind::SenderApproval, &approval)?,
        Err(error) => return Err(error),
    }
    local?;
    let remote = wire.read(Kind::ReceiverApproval)?;
    let allowed = consent.verify(&context.receiver_id, 5, &remote, &approval)?;
    gate.decision(Party::Receiver, allowed)?;
    gate.authorize(policy)?;

    let result = deliver_fixture(wire, sender, policy);
    if result.is_err() {
        gate.failed_delivery()?;
    }
    result
}

fn deliver_fixture(wire: &mut Wire, sender: Sender, policy: Policy) -> Result<(), Fault> {
    // An injected write failure after authorization tests irreversible
    // consumption. This does not claim an OS-induced socket write failure.
    if policy == Policy::FailDelivery {
        return Err(Fault::Delivery);
    }
    let sealed = sender.seal(FIXTURE).map_err(|_| Fault::Payload)?;
    wire.write(
        Kind::Envelope,
        &[sealed.nonce.as_slice(), &sealed.ciphertext].concat(),
    )
}

fn receiver_protocol(
    wire: &mut Wire,
    context: &Context,
    key: &SigningKey,
    password: &[u8],
    policy: Policy,
) -> Result<(), Fault> {
    let (receiver, transcript) = authenticate_receiver(wire, context, key, password)?;
    let consent = Consent::new(context, transcript);
    let sender_approval = wire.read(Kind::SenderApproval)?;
    if !consent.verify(&context.sender_id, 4, &sender_approval, &[])? {
        return Err(Fault::Rejected);
    }
    let response = consent.signed(key, 5, policy.allows(), &sender_approval);
    wire.write(Kind::ReceiverApproval, &response)?;
    if !policy.allows() {
        return Err(Fault::Rejected);
    }
    let envelope = wire.read(Kind::Envelope)?;
    let sealed = Sealed {
        nonce: envelope[..12].try_into().unwrap(),
        ciphertext: envelope[12..].to_vec(),
    };
    let decoded = receiver.open(sealed).map_err(|_| Fault::Payload)?;
    if decoded.as_slice() != FIXTURE {
        return Err(Fault::Payload);
    }
    Ok(())
}

pub(super) fn worker() -> Result<(), Fault> {
    let role = match std::env::var("SENDMER_PAKE_TEST_PEER").as_deref() {
        Ok("receiver") => Role::Receiver,
        Ok("sender") => Role::Sender,
        _ => return Err(Fault::Setup),
    };
    let addr: SocketAddr = std::env::var("SENDMER_PAKE_TEST_ADDRESS")
        .map_err(|_| Fault::Setup)?
        .parse()
        .map_err(|_| Fault::Setup)?;
    if !addr.is_ipv4() || !addr.ip().is_loopback() {
        return Err(Fault::Setup);
    }
    let password = match std::env::var("SENDMER_PAKE_TEST_WRONG_PASSWORD").as_deref() {
        Ok("0") => PASSWORD,
        Ok("1") => WRONG_PASSWORD,
        _ => return Err(Fault::Setup),
    };
    let policy = Policy::from_local_input(
        &std::env::var("SENDMER_PAKE_TEST_LOCAL_POLICY").map_err(|_| Fault::Setup)?,
    )?;
    if matches!(role, Role::Receiver) && !matches!(policy, Policy::Allow | Policy::Reject) {
        return Err(Fault::Setup);
    }
    // Only synthetic per-run key seeds are provisioned through private pipes.
    // Neither secret keys nor passwords are sent in command arguments or TCP.
    let mut seed = Zeroizing::new([0; 32]);
    let mut binding = [0; CONTEXT_BYTES];
    let mut input = io::stdin().lock();
    input.read_exact(&mut *seed).map_err(|_| Fault::Setup)?;
    input.read_exact(&mut binding).map_err(|_| Fault::Setup)?;
    if input.read(&mut [0; 1]).map_err(|_| Fault::Setup)? != 0 {
        return Err(Fault::Setup);
    }
    drop(input);
    let context = parse_context(&binding)?;
    let key = SigningKey::from_bytes(&seed);
    drop(seed);
    let expected = match role {
        Role::Receiver => context.receiver_id,
        Role::Sender => context.sender_id,
    };
    if key.verifying_key().to_bytes() != expected {
        return Err(Fault::Identity);
    }
    let deadline = Instant::now() + DEADLINE;
    let socket = TcpStream::connect_timeout(&addr, DEADLINE).map_err(|_| Fault::Setup)?;
    let mut wire = Wire::new(socket, deadline)?;
    match role {
        Role::Receiver => receiver_protocol(&mut wire, &context, &key, password, policy),
        Role::Sender => sender_protocol(&mut wire, &context, &key, password, policy),
    }
}

#[test]
fn bootstrap_context_round_trips_exact_candidate_encoding() {
    let context = super::super::sample_context();
    let bytes: [u8; CONTEXT_BYTES] = context.bytes().try_into().unwrap();
    assert_eq!(parse_context(&bytes).unwrap().bytes(), bytes);
    let mut invalid = bytes;
    invalid[CONTEXT_DOMAIN.len() + 3] ^= 1;
    assert!(matches!(parse_context(&invalid), Err(Fault::Setup)));
}

#[test]
fn approval_binds_summary_role_and_actual_sender_decision() {
    let mut context = super::super::sample_context();
    let sender = SigningKey::from_bytes(&[7; 32]);
    let receiver = SigningKey::from_bytes(&[8; 32]);
    context.sender_id = sender.verifying_key().to_bytes();
    context.receiver_id = receiver.verifying_key().to_bytes();
    let transcript = Transcript {
        pa: vec![4; 65],
        pb: vec![5; 65],
        ca: vec![6; 32],
        cb: vec![7; 32],
    };
    let mut consent = Consent::new(&context, transcript);
    let approved = consent.signed(&sender, 4, true, &[]);
    let denied = consent.signed(&sender, 4, false, &[]);
    let reply = consent.signed(&receiver, 5, true, &approved);
    assert_eq!(
        consent.verify(&context.sender_id, 4, &approved, &[]),
        Ok(true)
    );
    assert_eq!(
        consent.verify(&context.sender_id, 4, &denied, &[]),
        Ok(false)
    );
    assert_eq!(
        consent.verify(&context.receiver_id, 5, &reply, &approved),
        Ok(true)
    );
    assert_eq!(
        consent.verify(&context.receiver_id, 5, &reply, &denied),
        Err(Fault::Identity)
    );
    assert_eq!(
        consent.verify(&context.sender_id, 5, &approved, &[]),
        Err(Fault::Identity)
    );
    let mut bad = approved;
    bad[0] = 2;
    assert_eq!(
        consent.verify(&context.sender_id, 4, &bad, &[]),
        Err(Fault::Frame)
    );
    consent.summary[0] ^= 1;
    assert_eq!(
        consent.verify(&context.sender_id, 4, &approved, &[]),
        Err(Fault::Identity)
    );
    assert_eq!(
        consent.verify(&context.receiver_id, 5, &reply, &approved),
        Err(Fault::Identity)
    );
}
