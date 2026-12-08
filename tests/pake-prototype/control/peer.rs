//! Each worker owns its own ephemeral key and PAKE state. The harness pins
//! the two public keys out of band; no discovery or trust bootstrap is claimed.
use super::super::{
    CONTEXT_DOMAIN, Context, PartyA, PartyB, Pending, Receiver, Sealed, Sender, Spake2P256,
    password_scalar, validate_share,
};
use super::wire::{Fault, Kind, Wire};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use std::io::{self, Read};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

pub(super) const DEADLINE: Duration = Duration::from_secs(30);
pub(super) const CONTEXT_BYTES: usize = 171;
const PROOF_DOMAIN: &[u8] = b"sendmer/invitation-identity-proof/v1\0";
const FIXTURE: &[u8] = include_bytes!("../../fixtures/invitation_ticket_payload_v1.json");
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

fn sender_protocol(
    wire: &mut Wire,
    context: &Context,
    key: &SigningKey,
    password: &[u8],
) -> Result<(), Fault> {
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

    // Ready proves the pinned receiver signed this attempt's transcript. It
    // is not human consent and must not authorize a live Ticket in production.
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
) -> Result<(), Fault> {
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
        Role::Receiver => receiver_protocol(&mut wire, &context, &key, password),
        Role::Sender => sender_protocol(&mut wire, &context, &key, password),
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
