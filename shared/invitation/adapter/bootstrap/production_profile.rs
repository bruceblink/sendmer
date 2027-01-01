//! Test-only SMI5 encoding checks for the frozen schema 4 profile.
//!
//! These helpers describe fixed headers and reject input against the caller's
//! expected phase. They do not select a profile from network input.

use super::*;
use std::io::{self, Read, Write};

const MAGIC: &[u8; 4] = b"SMI5";
const HEADER_BYTES: usize = 9;
const ENVELOPE_MIN_BYTES: usize = 29;
const ENVELOPE_MAX_BYTES: usize = 4_124;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub(in crate::invitation) enum ProductionKind {
    ReceiverShare = 1,
    SenderShare = 2,
    ReceiverMac = 3,
    SenderMac = 4,
    Ready = 5,
    TicketEnvelope = 6,
    SenderApproval = 7,
    ReceiverApproval = 8,
    Offer = 13,
    Hello = 14,
    DirectorySummary = 15,
    CapabilityOffer = 16,
    CapabilityReply = 17,
    DirectoryResumeRequest = 18,
    DirectoryResumeGrant = 19,
    DirectoryReceipt = 20,
}

impl ProductionKind {
    const fn fixed_body_len(self) -> Option<usize> {
        match self {
            Self::ReceiverShare | Self::SenderShare => Some(129),
            Self::ReceiverMac | Self::SenderMac => Some(32),
            Self::Ready
            | Self::DirectoryResumeRequest
            | Self::DirectoryResumeGrant
            | Self::DirectoryReceipt => Some(64),
            Self::SenderApproval | Self::ReceiverApproval => Some(65),
            Self::Offer => Some(OFFER_BYTES),
            Self::Hello => Some(80),
            Self::DirectorySummary => Some(127),
            Self::CapabilityOffer | Self::CapabilityReply => Some(67),
            Self::TicketEnvelope => None,
        }
    }

    fn header(self, body_len: usize) -> Option<[u8; HEADER_BYTES]> {
        let valid_length = match self {
            Self::TicketEnvelope => (ENVELOPE_MIN_BYTES..=ENVELOPE_MAX_BYTES).contains(&body_len),
            _ => self.fixed_body_len() == Some(body_len),
        };
        if !valid_length {
            return None;
        }
        let body_len = u32::try_from(body_len).ok()?;
        Some(crate::invitation::control::fixed_header(
            MAGIC, self as u8, body_len,
        ))
    }
}

fn invalid_frame() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}

fn read_fixed<const N: usize>(
    input: &mut impl Read,
    expected: ProductionKind,
) -> io::Result<[u8; N]> {
    let expected_header = expected.header(N).ok_or_else(invalid_frame)?;
    let mut header = [0; HEADER_BYTES];
    input.read_exact(&mut header)?;
    if header != expected_header {
        return Err(invalid_frame());
    }
    let mut body = [0; N];
    input.read_exact(&mut body)?;
    Ok(body)
}

fn read_ticket_envelope(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut header = [0; HEADER_BYTES];
    input.read_exact(&mut header)?;
    if &header[..4] != MAGIC || header[4] != ProductionKind::TicketEnvelope as u8 {
        return Err(invalid_frame());
    }
    let body_len =
        u32::from_be_bytes(header[5..].try_into().map_err(|_| invalid_frame())?) as usize;
    if ProductionKind::TicketEnvelope.header(body_len) != Some(header) {
        return Err(invalid_frame());
    }
    let mut body = vec![0; body_len];
    input.read_exact(&mut body)?;
    Ok(body)
}

pub(in crate::invitation) fn write_frame(
    output: &mut impl Write,
    kind: ProductionKind,
    body: &[u8],
) -> io::Result<()> {
    let header = kind.header(body.len()).ok_or_else(invalid_frame)?;
    output.write_all(&header)?;
    output.write_all(body)
}

fn read_offer(input: &mut impl Read) -> io::Result<Offer> {
    let bytes = read_fixed::<OFFER_BYTES>(input, ProductionKind::Offer)?;
    Offer::parse_profile(BootstrapProfile::DirectoryV1, &bytes).map_err(|_| invalid_frame())
}

pub(in crate::invitation) fn read_next(
    input: &mut impl Read,
    kind: ProductionKind,
) -> io::Result<Vec<u8>> {
    macro_rules! fixed {
        ($length:literal) => {
            read_fixed::<$length>(input, kind).map(|body| body.to_vec())
        };
    }

    match kind {
        ProductionKind::ReceiverShare | ProductionKind::SenderShare => fixed!(129),
        ProductionKind::ReceiverMac | ProductionKind::SenderMac => fixed!(32),
        ProductionKind::Ready
        | ProductionKind::DirectoryResumeRequest
        | ProductionKind::DirectoryResumeGrant
        | ProductionKind::DirectoryReceipt => fixed!(64),
        ProductionKind::TicketEnvelope => read_ticket_envelope(input),
        ProductionKind::SenderApproval | ProductionKind::ReceiverApproval => fixed!(65),
        ProductionKind::Offer => read_fixed::<OFFER_BYTES>(input, kind).map(|body| body.to_vec()),
        ProductionKind::Hello => fixed!(80),
        ProductionKind::DirectorySummary => fixed!(127),
        ProductionKind::CapabilityOffer | ProductionKind::CapabilityReply => fixed!(67),
    }
}

fn fixed_hex<const N: usize>(value: &str) -> [u8; N] {
    assert_eq!(value.len(), N * 2);
    std::array::from_fn(|index| u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).unwrap())
}

#[test]
fn production_profile_smi5_headers_match_independent_vectors() {
    let vectors = [
        (ProductionKind::ReceiverShare, 129, "534d49350100000081"),
        (ProductionKind::SenderShare, 129, "534d49350200000081"),
        (ProductionKind::ReceiverMac, 32, "534d49350300000020"),
        (ProductionKind::SenderMac, 32, "534d49350400000020"),
        (ProductionKind::Ready, 64, "534d49350500000040"),
        (ProductionKind::TicketEnvelope, 29, "534d4935060000001d"),
        (ProductionKind::TicketEnvelope, 4_124, "534d4935060000101c"),
        (ProductionKind::SenderApproval, 65, "534d49350700000041"),
        (ProductionKind::ReceiverApproval, 65, "534d49350800000041"),
        (ProductionKind::Offer, 128, "534d49350d00000080"),
        (ProductionKind::Hello, 80, "534d49350e00000050"),
        (ProductionKind::DirectorySummary, 127, "534d49350f0000007f"),
        (ProductionKind::CapabilityOffer, 67, "534d49351000000043"),
        (ProductionKind::CapabilityReply, 67, "534d49351100000043"),
        (
            ProductionKind::DirectoryResumeRequest,
            64,
            "534d49351200000040",
        ),
        (
            ProductionKind::DirectoryResumeGrant,
            64,
            "534d49351300000040",
        ),
        (ProductionKind::DirectoryReceipt, 64, "534d49351400000040"),
    ];

    for (kind, body_len, expected) in vectors {
        assert_eq!(kind.header(body_len), Some(fixed_hex(expected)));
    }

    assert_eq!(ProductionKind::TicketEnvelope.header(28), None);
    assert_eq!(ProductionKind::TicketEnvelope.header(4_125), None);
    for reserved in 9..=12 {
        let header = crate::invitation::control::fixed_header(MAGIC, reserved, 64);
        let mut input = std::io::Cursor::new(header);
        assert!(read_fixed::<64>(&mut input, ProductionKind::Ready).is_err());
        assert_eq!(input.position(), HEADER_BYTES as u64);
    }
    for unknown in [0, 21, u8::MAX] {
        let header = crate::invitation::control::fixed_header(MAGIC, unknown, 64);
        let mut input = std::io::Cursor::new(header);
        assert!(read_fixed::<64>(&mut input, ProductionKind::Ready).is_err());
        assert_eq!(input.position(), HEADER_BYTES as u64);
    }
}

#[test]
fn production_profile_smi5_reader_rejects_legacy_and_wrong_phase_before_body() {
    let expected_offer = ProductionKind::Offer.header(128).unwrap();
    let mut legacy = expected_offer;
    legacy[..4].copy_from_slice(b"SMI3");
    let mut recovery = expected_offer;
    recovery[..4].copy_from_slice(b"SMI4");
    let wrong_length = crate::invitation::control::fixed_header(MAGIC, 13, 127);
    for header in [
        legacy,
        recovery,
        ProductionKind::Hello.header(80).unwrap(),
        wrong_length,
    ] {
        let mut input = std::io::Cursor::new(header);
        assert_eq!(
            read_fixed::<128>(&mut input, ProductionKind::Offer)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(input.position(), HEADER_BYTES as u64);
    }
}

#[test]
fn production_profile_smi5_offer_parser_accepts_only_schema_four() {
    let (offer, _) = production_context_vector();
    let encoded = offer.encode();
    let mut frame = Vec::new();
    write_frame(&mut frame, ProductionKind::Offer, &encoded).unwrap();
    assert_eq!(
        read_offer(&mut std::io::Cursor::new(&frame)).unwrap(),
        offer
    );

    for schema in [[0, 2, 0, 1, 1], [0, 3, 0, 1, 1], [0, 5, 0, 1, 1]] {
        let mut unsupported = encoded.clone();
        let start = OFFER_DOMAIN.len();
        unsupported[start..start + 5].copy_from_slice(&schema);
        let mut frame = Vec::new();
        write_frame(&mut frame, ProductionKind::Offer, &unsupported).unwrap();
        let mut input = std::io::Cursor::new(frame);
        assert_eq!(
            read_offer(&mut input).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(input.position(), (HEADER_BYTES + OFFER_BYTES) as u64);
    }
}

#[test]
fn production_profile_smi5_reader_rejects_truncated_headers_and_bodies() {
    let offer_header = ProductionKind::Offer.header(128).unwrap();
    for length in 0..HEADER_BYTES {
        let mut input = std::io::Cursor::new(&offer_header[..length]);
        assert!(read_fixed::<128>(&mut input, ProductionKind::Offer).is_err());
    }
    let mut truncated_body = offer_header.to_vec();
    truncated_body.extend_from_slice(&[0; 127]);
    assert!(
        read_fixed::<128>(
            &mut std::io::Cursor::new(truncated_body),
            ProductionKind::Offer
        )
        .is_err()
    );

    for length in [ENVELOPE_MIN_BYTES - 1, ENVELOPE_MAX_BYTES + 1] {
        let header = crate::invitation::control::fixed_header(MAGIC, 6, length as u32);
        let mut input = std::io::Cursor::new(header);
        assert_eq!(
            read_ticket_envelope(&mut input).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(input.position(), HEADER_BYTES as u64);
    }
    let mut short_envelope = ProductionKind::TicketEnvelope
        .header(ENVELOPE_MIN_BYTES)
        .unwrap()
        .to_vec();
    short_envelope.extend_from_slice(&[0; ENVELOPE_MIN_BYTES - 1]);
    assert!(read_ticket_envelope(&mut std::io::Cursor::new(short_envelope)).is_err());
}

#[test]
fn production_profile_smi5_reads_the_frozen_phase_sequences() {
    const NORMAL: [ProductionKind; 14] = [
        ProductionKind::Offer,
        ProductionKind::Hello,
        ProductionKind::ReceiverShare,
        ProductionKind::SenderShare,
        ProductionKind::ReceiverMac,
        ProductionKind::SenderMac,
        ProductionKind::Ready,
        ProductionKind::DirectorySummary,
        ProductionKind::SenderApproval,
        ProductionKind::ReceiverApproval,
        ProductionKind::TicketEnvelope,
        ProductionKind::CapabilityOffer,
        ProductionKind::CapabilityReply,
        ProductionKind::DirectoryReceipt,
    ];
    const RECOVERY: [ProductionKind; 16] = [
        ProductionKind::Offer,
        ProductionKind::Hello,
        ProductionKind::ReceiverShare,
        ProductionKind::SenderShare,
        ProductionKind::ReceiverMac,
        ProductionKind::SenderMac,
        ProductionKind::Ready,
        ProductionKind::DirectorySummary,
        ProductionKind::SenderApproval,
        ProductionKind::ReceiverApproval,
        ProductionKind::TicketEnvelope,
        ProductionKind::CapabilityOffer,
        ProductionKind::CapabilityReply,
        ProductionKind::DirectoryResumeRequest,
        ProductionKind::DirectoryResumeGrant,
        ProductionKind::DirectoryReceipt,
    ];

    let (offer, _) = production_context_vector();
    for sequence in [&NORMAL[..], &RECOVERY[..]] {
        let mut stream = Vec::new();
        for kind in sequence {
            let body_len = match kind {
                ProductionKind::TicketEnvelope => ENVELOPE_MIN_BYTES,
                _ => kind.fixed_body_len().unwrap(),
            };
            let body = if *kind == ProductionKind::Offer {
                offer.encode()
            } else {
                vec![*kind as u8; body_len]
            };
            write_frame(&mut stream, *kind, &body).unwrap();
        }

        let mut input = std::io::Cursor::new(stream);
        for kind in sequence {
            let body = read_next(&mut input, *kind).unwrap();
            if *kind == ProductionKind::Offer {
                assert_eq!(
                    Offer::parse_profile(BootstrapProfile::DirectoryV1, &body).unwrap(),
                    offer
                );
            } else {
                assert_eq!(
                    body.len(),
                    match kind {
                        ProductionKind::TicketEnvelope => ENVELOPE_MIN_BYTES,
                        _ => kind.fixed_body_len().unwrap(),
                    }
                );
            }
        }
        assert_eq!(input.position(), input.get_ref().len() as u64);
    }
}

#[test]
fn production_profile_smi5_reader_rejects_repeated_and_out_of_order_frames() {
    let (offer, _) = production_context_vector();
    for unexpected in [ProductionKind::Offer, ProductionKind::ReceiverShare] {
        let mut stream = Vec::new();
        write_frame(&mut stream, ProductionKind::Offer, &offer.encode()).unwrap();
        write_frame(
            &mut stream,
            unexpected,
            &vec![0; unexpected.fixed_body_len().unwrap()],
        )
        .unwrap();
        let mut input = std::io::Cursor::new(stream);
        assert_eq!(read_offer(&mut input).unwrap(), offer);
        assert_eq!(
            read_next(&mut input, ProductionKind::Hello)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            input.position(),
            (HEADER_BYTES + OFFER_BYTES + HEADER_BYTES) as u64
        );
    }
}

#[test]
fn production_profile_smi5_capability_frames_survive_every_split_but_not_eof() {
    use ProductionKind::{CapabilityOffer, CapabilityReply};

    // A short read may split either header or body. A permanent EOF at the
    // same offset must never be treated as a complete capability record.
    for kind in [CapabilityOffer, CapabilityReply] {
        let body: [u8; 67] = std::array::from_fn(|i| i as u8);
        let mut frame = Vec::new();
        write_frame(&mut frame, kind, &body).unwrap();
        assert_eq!(frame.len(), HEADER_BYTES + body.len());

        for offset in 0..frame.len() {
            let (prefix, suffix) = frame.split_at(offset);
            let mut truncated = prefix;
            assert_eq!(
                read_next(&mut truncated, kind).unwrap_err().kind(),
                io::ErrorKind::UnexpectedEof,
                "{kind:?} at {offset}"
            );

            let mut fragmented = prefix.chain(suffix).chain(&b"next"[..]);
            assert_eq!(read_next(&mut fragmented, kind).unwrap(), body);
            let mut tail = Vec::new();
            fragmented.read_to_end(&mut tail).unwrap();
            assert_eq!(tail, b"next");
        }
    }
}

#[test]
fn production_profile_smi5_capability_writes_require_space_for_the_complete_frame() {
    use ProductionKind::{CapabilityOffer, CapabilityReply};

    for kind in [CapabilityOffer, CapabilityReply] {
        let body: [u8; 67] = std::array::from_fn(|i| i as u8);
        let mut storage = [0xff; HEADER_BYTES + 67];
        // Reject invalid input before publishing even the header.
        assert_eq!(
            write_frame(&mut storage.as_mut_slice(), kind, &body[..66])
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert!(storage.iter().all(|&byte| byte == 0xff));

        // Exercise a short write on both sides of the header/body boundary.
        for capacity in 0..storage.len() {
            let mut sink = &mut storage[..capacity];
            assert_eq!(
                write_frame(&mut sink, kind, &body).unwrap_err().kind(),
                io::ErrorKind::WriteZero,
                "{kind:?} with {capacity} bytes"
            );
            assert!(sink.is_empty());
            assert_eq!(storage[capacity], 0xff);
        }

        let mut sink = storage.as_mut_slice();
        write_frame(&mut sink, kind, &body).unwrap();
        assert!(sink.is_empty());
        assert_eq!(read_next(&mut storage.as_slice(), kind).unwrap(), body);
    }
}
