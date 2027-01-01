//! Independent schema 4 capability and negotiated-signature vectors.
//! Test-only encoding evidence. This module does not define a production route.

use super::*;

const PROFILE: [u8; 5] = [0, 4, 0, 1, 1];
const CAPABILITY_V2_DOMAIN: &[u8] = b"sendmer/invitation-directory-resume-capability/v2\0";
const NEGOTIATED_V2_DOMAIN: &[u8] = b"sendmer/invitation-directory-resume-negotiated/v2\0";

pub const CAPABILITY_RECORD_BYTES_V2: usize = 67;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CapabilityOfferV2([u8; CAPABILITY_RECORD_BYTES_V2]);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CapabilityReplyV2([u8; CAPABILITY_RECORD_BYTES_V2]);

impl CapabilityOfferV2 {
    pub fn sign(
        binding: &DirectoryResumeBinding,
        enabled: bool,
        key: &SigningKey,
    ) -> Result<Self, Error> {
        let identity = binding.context.sender_id;
        if key.verifying_key().to_bytes() != identity
            || binding.context.sender_id == binding.context.receiver_id
        {
            return Err(Error::Identity);
        }
        let mut record = [0; CAPABILITY_RECORD_BYTES_V2];
        record[..3].copy_from_slice(&[0, 1, u8::from(enabled)]);
        let message = capability_message_v2(1, binding, &record[..3], &[]);
        record[3..].copy_from_slice(&key.sign(&message).to_bytes());
        Ok(Self(record))
    }

    pub fn parse(binding: &DirectoryResumeBinding, bytes: &[u8]) -> Result<Self, Error> {
        let record: [u8; CAPABILITY_RECORD_BYTES_V2] =
            bytes.try_into().map_err(|_| Error::Offer)?;
        validate_v2_record(binding, 1, &record, &[])?;
        Ok(Self(record))
    }

    pub const fn bytes(&self) -> &[u8; CAPABILITY_RECORD_BYTES_V2] {
        &self.0
    }

    pub const fn enabled(&self) -> bool {
        self.0[2] == 1
    }
}

impl CapabilityReplyV2 {
    pub fn sign(
        binding: &DirectoryResumeBinding,
        enabled: bool,
        offer: &CapabilityOfferV2,
        key: &SigningKey,
    ) -> Result<Self, Error> {
        let identity = binding.context.receiver_id;
        if key.verifying_key().to_bytes() != identity
            || binding.context.sender_id == binding.context.receiver_id
        {
            return Err(Error::Identity);
        }
        CapabilityOfferV2::parse(binding, offer.bytes())?;
        let mut record = [0; CAPABILITY_RECORD_BYTES_V2];
        record[..3].copy_from_slice(&[0, 1, u8::from(enabled)]);
        let message = capability_message_v2(2, binding, &record[..3], offer.bytes());
        record[3..].copy_from_slice(&key.sign(&message).to_bytes());
        Ok(Self(record))
    }

    pub fn parse(
        binding: &DirectoryResumeBinding,
        offer: &CapabilityOfferV2,
        bytes: &[u8],
    ) -> Result<Self, Error> {
        let record: [u8; CAPABILITY_RECORD_BYTES_V2] =
            bytes.try_into().map_err(|_| Error::Offer)?;
        CapabilityOfferV2::parse(binding, offer.bytes())?;
        validate_v2_record(binding, 2, &record, offer.bytes())?;
        Ok(Self(record))
    }

    pub const fn bytes(&self) -> &[u8; CAPABILITY_RECORD_BYTES_V2] {
        &self.0
    }

    pub const fn enabled(&self) -> bool {
        self.0[2] == 1
    }
}

fn capability_message_v2(
    role: u8,
    binding: &DirectoryResumeBinding,
    header: &[u8],
    offer: &[u8],
) -> Vec<u8> {
    [
        CAPABILITY_V2_DOMAIN,
        &[role],
        &PROFILE,
        &binding.request_message(),
        header,
        offer,
    ]
    .concat()
}

fn validate_v2_record(
    binding: &DirectoryResumeBinding,
    role: u8,
    record: &[u8; CAPABILITY_RECORD_BYTES_V2],
    offer: &[u8],
) -> Result<bool, Error> {
    if record[..2] != [0, 1] || record[2] > 1 {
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
    let message = capability_message_v2(role, binding, &record[..3], offer);
    verify(identity, &message, &record[3..])?;
    Ok(record[2] == 1)
}

#[test]
fn typed_schema4_capability_api_requires_bilateral_opt_in() {
    let fixture = Fixture::new();
    let binding = schema4_binding(&fixture);
    for sender_enabled in [false, true] {
        for receiver_enabled in [false, true] {
            let offer = CapabilityOfferV2::sign(&binding, sender_enabled, &fixture.sender).unwrap();
            let offer = CapabilityOfferV2::parse(&binding, offer.bytes()).unwrap();
            let reply =
                CapabilityReplyV2::sign(&binding, receiver_enabled, &offer, &fixture.receiver)
                    .unwrap();
            let reply = CapabilityReplyV2::parse(&binding, &offer, reply.bytes()).unwrap();
            assert_eq!(offer.enabled(), sender_enabled);
            assert_eq!(reply.enabled(), receiver_enabled);
            assert_eq!(
                offer.enabled() && reply.enabled(),
                sender_enabled && receiver_enabled
            );
        }
    }
}

#[test]
fn typed_schema4_capability_api_rejects_bad_records_and_old_v1_signatures() {
    let fixture = Fixture::new();
    let binding = schema4_binding(&fixture);
    let offer = CapabilityOfferV2::sign(&binding, true, &fixture.sender).unwrap();
    let reply = CapabilityReplyV2::sign(&binding, true, &offer, &fixture.receiver).unwrap();

    let mut bad_version = *offer.bytes();
    bad_version[..2].copy_from_slice(&[0, 2]);
    assert_eq!(
        CapabilityOfferV2::parse(&binding, &bad_version),
        Err(Error::Offer)
    );
    let mut bad_intent = *offer.bytes();
    bad_intent[2] = 2;
    assert_eq!(
        CapabilityOfferV2::parse(&binding, &bad_intent),
        Err(Error::Offer)
    );
    assert_eq!(
        CapabilityOfferV2::parse(&binding, &offer.bytes()[..66]),
        Err(Error::Offer)
    );

    let mut bad_reply = *reply.bytes();
    bad_reply[66] ^= 1;
    assert!(CapabilityReplyV2::parse(&binding, &offer, &bad_reply).is_err());
    let mut bad_reply_intent = *reply.bytes();
    bad_reply_intent[2] = 2;
    assert_eq!(
        CapabilityReplyV2::parse(&binding, &offer, &bad_reply_intent),
        Err(Error::Offer)
    );

    let old_offer = sender_offer(V1, &binding, true, &fixture.sender).unwrap();
    assert!(CapabilityOfferV2::parse(&binding, &old_offer).is_err());

    assert_eq!(
        CapabilityOfferV2::sign(&binding, true, &fixture.receiver),
        Err(Error::Identity)
    );
    assert_eq!(
        CapabilityReplyV2::sign(&binding, true, &offer, &fixture.sender),
        Err(Error::Identity)
    );
}

#[test]
fn typed_schema4_capability_api_binds_exact_context_and_offer() {
    let fixture = Fixture::new();
    let binding = schema4_binding(&fixture);
    let offer = CapabilityOfferV2::sign(&binding, true, &fixture.sender).unwrap();
    let reply = CapabilityReplyV2::sign(&binding, true, &offer, &fixture.receiver).unwrap();

    let mut changed_context = binding.context.clone();
    changed_context.attempt_id = [42; 16];
    let changed = fixture.binding(changed_context, binding.summary, &ENVELOPE);
    assert!(CapabilityOfferV2::parse(&changed, offer.bytes()).is_err());
    assert!(CapabilityReplyV2::parse(&changed, &offer, reply.bytes()).is_err());

    let other_binding = fixture.binding(binding.context.clone(), binding.summary, &[42; 64]);
    assert!(CapabilityOfferV2::parse(&other_binding, offer.bytes()).is_err());

    let altered_offer = CapabilityOfferV2::sign(&binding, false, &fixture.sender).unwrap();
    assert!(CapabilityReplyV2::parse(&binding, &altered_offer, reply.bytes()).is_err());
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256Hash::digest(bytes).try_into().expect("SHA-256 size")
}

fn schema4_binding(fixture: &Fixture) -> DirectoryResumeBinding {
    let (offer, context) = crate::invitation::bootstrap::production_context_vector();
    let offer_digest = offer.digest();
    assert_eq!(
        offer_digest,
        hex::<32>("4300e31133a78c80ae625d685a9c6cc20239bb673bc4b9b7f6c394971af5ba9d")
    );
    assert_eq!(context.sender_id, fixture.sender.verifying_key().to_bytes());
    assert_eq!(
        context.receiver_id,
        fixture.receiver.verifying_key().to_bytes()
    );
    assert_eq!(
        digest(&context.bytes()),
        hex::<32>("72f5b693973c79869703c6209a3b31843f9163c43702523ac29fe3386727f556")
    );
    fixture.binding(context, fixture.summary, &ENVELOPE)
}

fn capability_message(
    domain: &[u8],
    role: u8,
    binding: &DirectoryResumeBinding,
    record_header: &[u8; 3],
    offer: &[u8],
) -> Vec<u8> {
    [
        domain,
        &[role],
        &PROFILE,
        &binding.request_message(),
        record_header,
        offer,
    ]
    .concat()
}

fn negotiated_message(
    purpose: u8,
    binding: &DirectoryResumeBinding,
    offer: &[u8; RECORD_BYTES],
    reply: &[u8; RECORD_BYTES],
    request: &[u8],
) -> Vec<u8> {
    [
        NEGOTIATED_V2_DOMAIN,
        &[purpose],
        &PROFILE,
        &binding.request_message(),
        offer,
        reply,
        request,
    ]
    .concat()
}

struct CapabilityRecords {
    offer_message: Vec<u8>,
    offer: [u8; RECORD_BYTES],
    reply_message: Vec<u8>,
    reply: [u8; RECORD_BYTES],
}

fn capability_records(fixture: &Fixture, binding: &DirectoryResumeBinding) -> CapabilityRecords {
    let header = hex::<3>("000101");
    let offer_message = capability_message(CAPABILITY_V2_DOMAIN, 1, binding, &header, &[]);
    let mut offer = [0; RECORD_BYTES];
    offer[..3].copy_from_slice(&header);
    offer[3..].copy_from_slice(&fixture.sender.sign(&offer_message).to_bytes());

    let reply_message = capability_message(CAPABILITY_V2_DOMAIN, 2, binding, &header, &offer);
    let mut reply = [0; RECORD_BYTES];
    reply[..3].copy_from_slice(&header);
    reply[3..].copy_from_slice(&fixture.receiver.sign(&reply_message).to_bytes());
    CapabilityRecords {
        offer_message,
        offer,
        reply_message,
        reply,
    }
}

#[test]
fn schema4_capability_v2_matches_independent_vectors_and_rejects_v1_records() {
    let fixture = Fixture::new();
    let binding = schema4_binding(&fixture);
    let v1_request_message = binding.request_message();
    assert_eq!(v1_request_message.len(), 473);
    assert_eq!(
        digest(&v1_request_message),
        hex::<32>("b0c1fafe04a94c99907134637ce6b3c411097150f83df95f2d7ff8c29ccd7a82")
    );

    let records = capability_records(&fixture, &binding);
    let typed_offer = CapabilityOfferV2::sign(&binding, true, &fixture.sender).unwrap();
    assert_eq!(typed_offer.bytes(), &records.offer);
    let typed_reply =
        CapabilityReplyV2::sign(&binding, true, &typed_offer, &fixture.receiver).unwrap();
    assert_eq!(typed_reply.bytes(), &records.reply);
    assert_eq!(records.offer_message.len(), 532);
    assert_eq!(records.reply_message.len(), 599);
    assert_eq!(
        digest(&records.offer_message),
        hex::<32>("78c196811da2bc5d5a838819a38468c89d286445f0ee59d74b0ed88d48dd8b35")
    );
    assert_eq!(
        records.offer,
        hex::<67>(
            "000101bae6ccbbb332744387ffc891986eaeea03e4f70eadf1d624cb4b329b963ce1f8c95886722df746184b710f3e681f7e683f714f2e4117d5232668013d6c3d1305"
        )
    );
    assert_eq!(
        digest(&records.reply_message),
        hex::<32>("976dfbc39f8a13dc526c966843c5ecd9a2df99f1faefd40bc83b8c5b16e7dd00")
    );
    assert_eq!(
        records.reply,
        hex::<67>(
            "0001011d5e2bd38d64613c6ef63db5d2916a71326548c47be339c3fd92e7dc2e6805b0ba3dd048947a173cd11ea24e6ef8a7f94d333cbf6306049b1adb9ee2752caa0e"
        )
    );
    verify(
        &binding.context.sender_id,
        &records.offer_message,
        &records.offer[3..],
    )
    .unwrap();
    verify(
        &binding.context.receiver_id,
        &records.reply_message,
        &records.reply[3..],
    )
    .unwrap();

    let old_offer = sender_offer(V1, &binding, true, &fixture.sender).unwrap();
    let old_reply = receiver_reply(V1, &binding, true, &old_offer, &fixture.receiver).unwrap();
    assert!(
        verify(
            &binding.context.sender_id,
            &records.offer_message,
            &old_offer[3..],
        )
        .is_err()
    );
    assert!(
        verify(
            &binding.context.receiver_id,
            &records.reply_message,
            &old_reply[3..],
        )
        .is_err()
    );
    assert!(both_opted_in(V1, &binding, &records.offer, &records.reply).is_err());
}

#[test]
fn schema4_negotiated_v2_matches_independent_vectors_and_rejects_v1() {
    let fixture = Fixture::new();
    let binding = schema4_binding(&fixture);
    let records = capability_records(&fixture, &binding);
    let request_message = negotiated_message(1, &binding, &records.offer, &records.reply, &[]);
    let request = fixture.receiver.sign(&request_message).to_bytes();
    let grant_message = negotiated_message(2, &binding, &records.offer, &records.reply, &request);
    let grant = fixture.sender.sign(&grant_message).to_bytes();

    assert_eq!(request_message.len(), 663);
    assert_eq!(grant_message.len(), 727);
    assert_eq!(
        digest(&request_message),
        hex::<32>("678bd9b4837da652ce445ec44b7b5bc27cd85779bd3d33a0ad35202a5f9036f5")
    );
    assert_eq!(
        request,
        hex::<64>(
            "79ab7b9ee5a1086eb0089142ed6e9275ce357eadbcf5ef4e2b762197359421654f75389f97e05f97d927e42f5fa0237d71ae62b6f5b83a4fe386dafe77dcd203"
        )
    );
    assert_eq!(
        digest(&grant_message),
        hex::<32>("d5c4c8adc63d2d4de55c60c57002f747746a3a959bb49f0fed8c682316d249dc")
    );
    assert_eq!(
        grant,
        hex::<64>(
            "998ee20796ef7679454f38bef2f439336e78ccfe415a3aff82ad5d6eaa61be9c6e89f79e95c4f53179f085f5ea4f8e1ed75ff7dec92ecda1552eb64f905f2d02"
        )
    );
    verify(&binding.context.receiver_id, &request_message, &request).unwrap();
    verify(&binding.context.sender_id, &grant_message, &grant).unwrap();

    let (v1_request, v1_grant) = fixture.signatures(&binding);
    assert!(binding.verify_request(&request).is_err());
    assert!(binding.verify_grant(&v1_request.0, &grant).is_err());
    assert!(
        verify(
            &binding.context.receiver_id,
            &request_message,
            &v1_request.0
        )
        .is_err()
    );
    assert!(verify(&binding.context.sender_id, &grant_message, &v1_grant.0).is_err());
    assert!(verify(&binding.context.receiver_id, &request_message, &grant).is_err());
}

#[test]
fn schema4_receipt_keeps_purpose_six_and_rejects_another_context() {
    let fixture = Fixture::new();
    let binding = schema4_binding(&fixture);
    let summary_digest = binding.summary.digest();
    let receipt_parts: [&[u8]; 4] = [
        &summary_digest,
        &binding.approvals[0],
        &binding.approvals[1],
        &binding.envelope_digest,
    ];
    let receipt = sign_proof(&fixture.receiver, &binding.context, 6, &receipt_parts);
    verify_proof(
        &binding.context.receiver_id,
        &binding.context,
        6,
        &receipt_parts,
        &receipt,
    )
    .unwrap();
    assert!(binding.verify_request(&receipt).is_err());

    let changed_context = Context {
        envelope_digest: [0x13; 32],
        ..binding.context.clone()
    };
    let changed = fixture.binding(changed_context, binding.summary, &ENVELOPE);
    let changed_summary_digest = changed.summary.digest();
    let changed_parts: [&[u8]; 4] = [
        &changed_summary_digest,
        &changed.approvals[0],
        &changed.approvals[1],
        &changed.envelope_digest,
    ];
    assert!(
        verify_proof(
            &changed.context.receiver_id,
            &changed.context,
            6,
            &changed_parts,
            &receipt,
        )
        .is_err()
    );
}

#[test]
fn typed_schema4_loopback_checks_phase_before_accepting_a_reply() {
    use crate::invitation::bootstrap::production_profile::{
        ProductionKind, read_next, write_frame,
    };
    use ProductionKind::{CapabilityOffer, CapabilityReply};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    // Synthetic endpoints on this host only. Neither side can issue a ticket.
    let fixture = Fixture::new();
    let binding = schema4_binding(&fixture);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let limit = Duration::from_secs(3);
    let mut sender = TcpStream::connect_timeout(&listener.local_addr().unwrap(), limit).unwrap();
    listener.set_nonblocking(true).unwrap();
    let start = std::time::Instant::now();
    let mut receiver = loop {
        match listener.accept() {
            Ok((stream, peer)) => {
                assert_eq!(peer, sender.local_addr().unwrap());
                break stream;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && start.elapsed() < limit => {
                std::thread::sleep(Duration::from_millis(1))
            }
            Err(e) => panic!("loopback accept failed: {e}"),
        }
    };
    receiver.set_nonblocking(false).unwrap();
    for socket in [&sender, &receiver] {
        socket.set_read_timeout(Some(limit)).unwrap();
        socket.set_write_timeout(Some(limit)).unwrap();
    }
    // A sender opting out is independent of the receiver's preference.
    for (offered, enabled) in [(false, true), (false, false), (true, false), (true, true)] {
        let offer = CapabilityOfferV2::sign(&binding, offered, &fixture.sender).unwrap();
        write_frame(&mut sender, CapabilityOffer, offer.bytes()).unwrap();
        let received = read_next(&mut receiver, CapabilityOffer).unwrap();
        let parsed = CapabilityOfferV2::parse(&binding, &received).unwrap();
        assert_eq!(parsed, offer);
        assert_eq!(parsed.enabled(), offered);
        let reply = CapabilityReplyV2::sign(&binding, enabled, &parsed, &fixture.receiver).unwrap();
        write_frame(&mut receiver, CapabilityReply, reply.bytes()).unwrap();
        let received = read_next(&mut sender, CapabilityReply).unwrap();
        let parsed = CapabilityReplyV2::parse(&binding, &offer, &received).unwrap();
        assert_eq!(parsed, reply);
        assert_eq!(parsed.enabled(), enabled);
    }
    // After a complete reply, a half-closed next reply is not a repeat
    // of the previous result. Keep the reverse direction open.
    let offer = CapabilityOfferV2::sign(&binding, false, &fixture.sender).unwrap();
    write_frame(&mut sender, CapabilityOffer, offer.bytes()).unwrap();
    let received = read_next(&mut receiver, CapabilityOffer).unwrap();
    let parsed = CapabilityOfferV2::parse(&binding, &received).unwrap();
    let reply = CapabilityReplyV2::sign(&binding, false, &parsed, &fixture.receiver).unwrap();
    let mut frame = Vec::new();
    write_frame(&mut frame, CapabilityReply, reply.bytes()).unwrap();
    frame.pop().unwrap();
    std::io::Write::write_all(&mut receiver, &frame).unwrap();
    receiver.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(
        read_next(&mut sender, CapabilityReply).unwrap_err().kind(),
        std::io::ErrorKind::UnexpectedEof
    );
    let offer = CapabilityOfferV2::sign(&binding, true, &fixture.sender).unwrap();
    write_frame(&mut sender, CapabilityOffer, offer.bytes()).unwrap();
    assert_eq!(
        read_next(&mut receiver, CapabilityReply)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidData
    );
}
