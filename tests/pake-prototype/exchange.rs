//! Isolated cryptographic proof of concept, not a production invitation adapter.
//! Local test peers and synthetic fixture shares only; no production entry point.
//! SPAKE2 arithmetic and confirmation are provided by the RFC 9382 library.

#![forbid(unsafe_code)]

#[path = "control/mod.rs"]
mod control;
#[path = "../../shared/invitation/lifecycle/mod.rs"]
mod lifecycle;

use pakery_core::crypto::{CpaceGroup, Hash};
use pakery_crypto::{P256Group, Sha256Hash, Spake2P256};
use pakery_spake2::{PartyA, PartyB};
use sendmer_invitation::{
    CONTEXT_DOMAIN, Context, Error, MAX_SUMMARY_PAYLOAD, MAX_TICKET_PAYLOAD, Receiver,
    ReceiverPending, Scalar, Sealed, Sender, SenderPending, TAG_BYTES, password_scalar,
    start_receiver, start_sender, validate_share,
};

fn sample_context() -> Context {
    Context {
        invitation_id: [0x11; 16],
        attempt_id: [0x22; 16],
        expires_at_ms: 1_790_000_000_000,
        receiver_id: [0x33; 32],
        sender_id: [0x44; 32],
        envelope_digest: [0x55; 32],
    }
}

// The orchestration and deterministic RFC vector stay test-only.
fn exchange(
    receiver: &Context,
    sender: &Context,
    receiver_w: &Scalar,
    sender_w: &Scalar,
) -> Result<(ReceiverPending, SenderPending), Error> {
    let (pa, a) = start_receiver(receiver, receiver_w)?;
    let (pb, b) = start_sender(sender, sender_w)?;
    Ok((a.finish(&pb)?, b.finish(&pa)?))
}

fn confirm_pair(a: ReceiverPending, b: SenderPending) -> Result<(Receiver, Sender), Error> {
    let ca = a.confirmation().to_vec();
    let cb = b.confirmation().to_vec();
    let sender = b.confirm(&ca)?;
    let receiver = a.confirm(&cb)?;
    Ok((receiver, sender))
}

// Public RFC 9382 Appendix B, first vector. The deterministic constructors
// are deliberately confined to this independent unpublished test package.
fn vector_scalar(value: &str) -> Scalar {
    let bytes = hex::decode(value).unwrap();
    assert_eq!(bytes.len(), 32);
    let mut wide = [0_u8; 64];
    wide[32..].copy_from_slice(&bytes);
    P256Group::scalar_from_wide_bytes(&wide).unwrap()
}

fn vector_w() -> Scalar {
    vector_scalar("2ee57912099d31560b3a44b1184b9b4866e904c49d12ac5042c97dca461b1a5f")
}

#[test]
fn rfc9382_appendix_b_p256_known_answer() {
    let w = vector_w();
    let x = vector_scalar("43dd0fd7215bdcb482879fca3220c6a968e66d70b1356cac18bb26c84a78d729");
    let y = vector_scalar("dcb60106f276b02606d8ef0a328c02e4b629f84f89786af5befb0bc75b6e66be");
    let (pa, a) =
        PartyA::<Spake2P256>::start_with_scalar(&w, &x, b"server", b"client", b"").unwrap();
    let (pb, b) =
        PartyB::<Spake2P256>::start_with_scalar(&w, &y, b"server", b"client", b"").unwrap();
    assert_eq!(
        hex::encode(&pa),
        concat!(
            "04a56fa807caaa53a4d28dbb9853b9815c61a411118a6fe516a8798434751470",
            "f9010153ac33d0d5f2047ffdb1a3e42c9b4e6be662766e1eeb4116988ede5f912c"
        )
    );
    assert_eq!(
        hex::encode(&pb),
        concat!(
            "0406557e482bd03097ad0cbaa5df82115460d951e3451962f1eaf4367a420676",
            "d09857ccbc522686c83d1852abfa8ed6e4a1155cf8f1543ceca528afb591a1e0b7"
        )
    );
    let oa = a.finish(&pb).unwrap();
    let ob = b.finish(&pa).unwrap();
    assert_eq!(
        hex::encode(oa.session_key.as_bytes()),
        "0e0672dc86f8e45565d338b0540abe69"
    );
    assert_eq!(oa.session_key.as_bytes(), ob.session_key.as_bytes());
    assert_eq!(
        hex::encode(&oa.confirmation_mac),
        concat!(
            "58ad4aa88e0b60d5061eb6b5dd93e80d9c4f00d127c65b3b35b1b5281f",
            "ee38f0"
        )
    );
    assert_eq!(
        hex::encode(&ob.confirmation_mac),
        concat!(
            "d3e2e547f1ae04f2dbdbf0fc4b79f8ecff2dff314b5d32fe9fcef2fb26",
            "dc459b"
        )
    );
    oa.verify_peer_confirmation(&ob.confirmation_mac).unwrap();
    ob.verify_peer_confirmation(&oa.confirmation_mac).unwrap();
}

#[test]
fn application_binding_has_independent_fixed_vector() {
    let context = sample_context();
    assert_eq!(
        hex::encode(Sha256Hash::digest(&context.bytes())),
        "593d8574e01dac37c8881a71118eaaf0859f290bc7b0ab9d77e8e4d998963876"
    );
    let (a, b) = context.identities();
    assert_ne!(a, b);
}

#[test]
fn same_password_confirms_and_encrypts_ticket_fixture() {
    let context = sample_context();
    let a_w = password_scalar(b"alpha bravo charlie delta echo foxtrot", &context).unwrap();
    let b_w = password_scalar(b"alpha bravo charlie delta echo foxtrot", &context).unwrap();
    let (a, b) = exchange(&context, &context, &a_w, &b_w).unwrap();
    let (receiver, sender) = confirm_pair(a, b).unwrap();
    // The existing design fixture is synthetic; this is not a live bearer Ticket.
    let payload = include_bytes!("../fixtures/invitation_ticket_payload_v1.json");
    let sealed = sender.seal(payload).unwrap();
    assert_ne!(sealed.ciphertext.as_slice(), payload);
    assert_eq!(&*receiver.open(sealed).unwrap(), payload);
}

#[test]
fn different_passwords_cannot_confirm() {
    let context = sample_context();
    let a_w = password_scalar(b"alpha bravo charlie delta echo foxtrot", &context).unwrap();
    let b_w = password_scalar(b"alpha bravo charlie delta echo wrong", &context).unwrap();
    let (a, b) = exchange(&context, &context, &a_w, &b_w).unwrap();
    assert!(matches!(confirm_pair(a, b), Err(Error::Confirmation)));
}

#[test]
fn changed_public_context_cannot_confirm() {
    let context = sample_context();
    let w = vector_w();
    for change in 0..6 {
        let mut changed = context.clone();
        match change {
            0 => changed.invitation_id[0] ^= 1,
            1 => changed.attempt_id[0] ^= 1,
            2 => changed.expires_at_ms += 1,
            3 => changed.receiver_id[0] ^= 1,
            4 => changed.sender_id[0] ^= 1,
            _ => changed.envelope_digest[0] ^= 1,
        }
        let (a, b) = exchange(&context, &changed, &w, &w).unwrap();
        assert!(matches!(confirm_pair(a, b), Err(Error::Confirmation)));
    }
}

#[test]
fn previous_confirmation_is_rejected_by_fresh_exchange() {
    let context = sample_context();
    let w = vector_w();
    let (_, old_b) = exchange(&context, &context, &w, &w).unwrap();
    let (new_a, _) = exchange(&context, &context, &w, &w).unwrap();
    assert!(matches!(
        new_a.confirm(old_b.confirmation()),
        Err(Error::Confirmation)
    ));
}

#[test]
fn malformed_share_is_rejected() {
    assert_eq!(validate_share(&[]), Err(Error::InvalidShare));
    assert_eq!(validate_share(&[0x02; 33]), Err(Error::InvalidShare));
    assert_eq!(validate_share(&[0x04; 64]), Err(Error::InvalidShare));
    let context = sample_context();
    let w = vector_w();
    let (_, state) = start_receiver(&context, &w).unwrap();
    let mut invalid = [0xff; 65];
    invalid[0] = 4;
    assert!(validate_share(&invalid).is_ok());
    assert!(state.finish(&invalid).is_err());
}

fn test_pair() -> (Receiver, Sender) {
    let context = sample_context();
    let w = vector_w();
    let (a, b) = exchange(&context, &context, &w, &w).unwrap();
    confirm_pair(a, b).unwrap()
}

// The exact same-key modified-AAD assertion now lives in the normal
// candidate library's private tests; do not expose mutable session keys.
#[test]
fn modified_ciphertext_nonce_or_binding_is_rejected() {
    for change in 0..3 {
        let (receiver, sender) = test_pair();
        let mut sealed = sender.seal(b"synthetic-ticket").unwrap();
        match change {
            0 => sealed.ciphertext[0] ^= 1,
            1 => sealed.nonce[0] ^= 1,
            _ => {
                // Wrong authenticated context/key is also rejected through
                // the public role-specific API.
                let mut changed = sample_context();
                changed.attempt_id[0] ^= 1;
                let w = vector_w();
                let (a, b) = exchange(&changed, &changed, &w, &w).unwrap();
                let (receiver, _) = confirm_pair(a, b).unwrap();
                assert!(matches!(receiver.open(sealed), Err(Error::Ciphertext)));
                continue;
            }
        }
        assert!(matches!(receiver.open(sealed), Err(Error::Ciphertext)));
    }
}

#[test]
fn payload_limits_fail_closed() {
    let (_, sender) = test_pair();
    assert!(matches!(sender.seal(b""), Err(Error::PayloadSize)));
    let (_, sender) = test_pair();
    assert!(matches!(
        sender.seal(&vec![0; MAX_TICKET_PAYLOAD + 1]),
        Err(Error::PayloadSize)
    ));
    let (receiver, sender) = test_pair();
    let payload = vec![1; MAX_TICKET_PAYLOAD];
    assert_eq!(
        &*receiver.open(sender.seal(&payload).unwrap()).unwrap(),
        &payload
    );
    let (receiver, _) = test_pair();
    let oversized = Sealed {
        nonce: [0; 12],
        ciphertext: vec![0; MAX_TICKET_PAYLOAD + TAG_BYTES + 1],
    };
    assert!(matches!(receiver.open(oversized), Err(Error::PayloadSize)));
}

#[test]
fn summary_key_is_distinct_and_one_shot() {
    let (mut receiver, mut sender) = test_pair();
    let sealed = sender.seal_summary(b"approved summary").unwrap();
    assert_eq!(
        &*receiver.open_summary(sealed).unwrap(),
        b"approved summary"
    );
    assert!(matches!(sender.seal_summary(b"again"), Err(Error::Key)));
    assert!(matches!(
        receiver.open_summary(Sealed {
            nonce: [0; 12],
            ciphertext: vec![0; 29]
        }),
        Err(Error::Key)
    ));
    assert_eq!(
        &*receiver.open(sender.seal(b"ticket").unwrap()).unwrap(),
        b"ticket"
    );
    let (mut receiver, sender) = test_pair();
    assert!(matches!(
        receiver.open_summary(sender.seal(b"wrong key").unwrap()),
        Err(Error::Ciphertext)
    ));
}
