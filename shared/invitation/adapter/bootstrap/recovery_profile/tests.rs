use super::*;
use crate::invitation::Sender;
use std::{
    io::Cursor,
    net::{TcpListener, TcpStream},
    time::Duration,
};

const NOW: u64 = 1_790_000_000_000;
const V1: ExpectedProfile = ExpectedProfile::RecoveryV1;

fn published() -> RecoveryPublisher {
    RecoveryPublisher::new(NOW, 600_000, 53318).unwrap()
}

fn receiver(p: &RecoveryPublisher) -> ReceiverAttempt {
    RecoveryOffer::parse(V1, &p.offer.encode(), &p.offer.0.fingerprint(), NOW)
        .unwrap()
        .begin(NOW)
        .unwrap()
}

#[test]
fn recovery_profile_strict_pin_version_and_legacy_isolation() {
    let p = published();
    let bytes = p.offer.encode();
    let mut legacy_offer = p.offer.0.clone();
    legacy_offer.profile = BootstrapProfile::Legacy;
    let legacy = legacy_offer.encode();
    let pin = p.offer.0.fingerprint();
    assert_eq!(bytes.len(), legacy.len());

    let profile_start = OFFER_DOMAIN.len();
    let profile_end = profile_start + 5;
    assert_eq!(&bytes[..profile_start], &legacy[..profile_start]);
    assert_eq!(&bytes[profile_start..profile_end], &[0, 3, 0, 1, 1]);
    assert_eq!(&legacy[profile_start..profile_end], &[0, 2, 0, 1, 1]);
    assert_ne!(
        &bytes[profile_start..profile_end],
        &legacy[profile_start..profile_end]
    );
    assert_eq!(&bytes[profile_end..], &legacy[profile_end..]);

    let recovery_sha256: [u8; 32] = Sha256Hash::digest(&bytes).try_into().unwrap();
    let legacy_sha256: [u8; 32] = Sha256Hash::digest(&legacy).try_into().unwrap();
    assert_eq!(p.offer.digest(), recovery_sha256);
    assert_eq!(p.offer.0.digest(), recovery_sha256);
    assert_eq!(legacy_offer.digest(), legacy_sha256);
    assert_ne!(recovery_sha256, legacy_sha256);

    assert!(Offer::parse(&bytes).is_err());
    assert!(PinnedOffer::parse(&bytes, &pin, NOW).is_err());
    assert!(RecoveryOffer::parse(V1, &legacy, &pin, NOW).is_err());
    assert!(RecoveryOffer::parse(ExpectedProfile::Legacy, &bytes, &pin, NOW).is_err());
    assert!(matches!(
        RecoveryOffer::parse(V1, &bytes, &[0; 32], NOW),
        Err(Error::Identity)
    ));
    assert!(matches!(
        RecoveryOffer::parse(V1, &bytes, &pin, NOW + 600_000),
        Err(Error::Expired)
    ));
    for n in 0..bytes.len() {
        assert!(RecoveryOffer::parse(V1, &bytes[..n], &pin, NOW).is_err());
    }
    let mut extra = bytes.to_vec();
    extra.push(0);
    assert!(RecoveryOffer::parse(V1, &extra, &pin, NOW).is_err());
    for offset in [
        0,
        OFFER_DOMAIN.len() + 1,
        OFFER_DOMAIN.len() + 3,
        OFFER_DOMAIN.len() + 4,
        OFFER_BYTES - 1,
    ] {
        let mut bad = bytes;
        bad[offset] ^= 1;
        assert!(RecoveryOffer::parse(V1, &bad, &pin, NOW).is_err());
    }
    let mut weak = bytes;
    weak[OFFER_DOMAIN.len() + 29..OFFER_DOMAIN.len() + 61].fill(0);
    assert!(RecoveryOffer::parse(V1, &weak, &pin, NOW).is_err());
}

#[test]
fn recovery_profile_binds_exact_offer_and_rejects_legacy_hello() {
    let p = published();
    let r = receiver(&p);
    let s = p.bind(&r.hello(), NOW).unwrap();
    assert_eq!(s.context.bytes(), r.context.bytes());
    assert_eq!(s.context.envelope_digest, p.offer.digest());
    assert_eq!(r.context.envelope_digest, p.offer.0.digest());

    let mut legacy_offer = p.offer.0.clone();
    legacy_offer.profile = BootstrapProfile::Legacy;
    assert_ne!(s.context.envelope_digest, legacy_offer.digest());
    assert_ne!(r.context.envelope_digest, legacy_offer.digest());

    // Same invitation/identity fingerprint, different endpoint in the
    // actual recovery offer: the original publisher must reject its hello.
    let mut changed = p.offer.encode();
    changed[OFFER_DOMAIN.len() + 62] ^= 1;
    let changed = RecoveryOffer::parse(V1, &changed, &p.offer.0.fingerprint(), NOW)
        .unwrap()
        .begin(NOW)
        .unwrap();
    assert!(matches!(p.bind(&changed.hello(), NOW), Err(Error::Offer)));
    let legacy = PinnedOffer::parse(&legacy_offer.encode(), &p.offer.0.fingerprint(), NOW)
        .unwrap()
        .begin(NOW)
        .unwrap();
    assert!(matches!(p.bind(&legacy.hello(), NOW), Err(Error::Offer)));
    let mut hello = r.hello();
    hello[48..].copy_from_slice(&legacy_offer.digest());
    assert!(matches!(p.bind(&hello, NOW), Err(Error::Offer)));
    assert!(matches!(
        p.bind(&r.hello(), NOW + 600_000),
        Err(Error::Expired)
    ));
    assert!(matches!(p.bind(&r.hello()[..79], NOW), Err(Error::Offer)));
}

#[test]
fn recovery_profile_actual_pake_rejects_context_substitution() {
    let p = published();
    let r = receiver(&p);
    let s = p.bind(&r.hello(), NOW).unwrap();
    let mut legacy_offer = p.offer.0.clone();
    legacy_offer.profile = BootstrapProfile::Legacy;
    let legacy_context = Context {
        envelope_digest: legacy_offer.digest(),
        ..r.context
    };
    let code = ShortCode::generate().unwrap();
    let (pa, a) = r.start_pake(&code).unwrap();
    let old_signature = sign_proof(&r.key, &legacy_context, 1, &[&pa]);
    assert_eq!(
        s.verify_receiver_share(&pa, &old_signature),
        Err(Error::Identity)
    );
    let w = code.scalar(&legacy_context).unwrap();
    let (pb, b) = crate::invitation::start_sender(&legacy_context, &w).unwrap();
    let old_signature = sign_proof(&p.key, &legacy_context, 2, &[&pa, &pb]);
    assert_eq!(
        r.verify_sender_share(&pa, &pb, &old_signature),
        Err(Error::Identity)
    );
    let a = a.finish(&pb).unwrap();
    let b = b.finish(&pa).unwrap();
    let ca = a.confirmation().to_vec();
    let cb = b.confirmation().to_vec();
    assert!(matches!(a.confirm(&cb), Err(Error::Confirmation)));
    assert!(matches!(b.confirm(&ca), Err(Error::Confirmation)));
}

struct ConfirmedSender<'a> {
    attempt: SenderAttempt<'a>,
    crypto: Sender,
    transcript: ApprovalTranscript,
}

struct ConfirmedReceiver {
    attempt: ReceiverAttempt,
    crypto: Receiver,
    transcript: ApprovalTranscript,
}

use crate::invitation::control::{ControlError, recovery_candidate::CandidateWire};

trait HandshakeWire {
    fn receive<const N: usize>(&mut self, kind: Kind) -> Result<[u8; N], ControlError>;
    fn send(&mut self, kind: Kind, body: &[u8]) -> Result<(), ControlError>;
}

fn frame_error(error: &io::Error) -> ControlError {
    match error.kind() {
        io::ErrorKind::InvalidData => ControlError::Frame,
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => ControlError::Timeout,
        io::ErrorKind::UnexpectedEof
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::BrokenPipe => ControlError::Closed,
        _ => ControlError::Io,
    }
}

impl HandshakeWire for TcpStream {
    fn receive<const N: usize>(&mut self, kind: Kind) -> Result<[u8; N], ControlError> {
        read_frame(self, kind).map_err(|e| frame_error(&e))
    }
    fn send(&mut self, kind: Kind, body: &[u8]) -> Result<(), ControlError> {
        write_frame(self, kind, body).map_err(|e| frame_error(&e))
    }
}

impl HandshakeWire for CandidateWire<'_> {
    fn receive<const N: usize>(&mut self, kind: Kind) -> Result<[u8; N], ControlError> {
        self.read_fixed(kind.header())
    }
    fn send(&mut self, kind: Kind, body: &[u8]) -> Result<(), ControlError> {
        self.write_fixed(kind.header(), body)
    }
}

fn sender_handshake<'a>(
    p: &'a RecoveryPublisher,
    socket: &mut impl HandshakeWire,
    code: &ShortCode,
) -> Result<ConfirmedSender<'a>, ControlError> {
    let (confirmed, ()) = sender_handshake_with(p, socket, code, NOW, |_| Ok(()), |_| Ok(()))?;
    Ok(confirmed)
}

// The registered candidate admits only the actual verified hello/share,
// before KSF; it retains the unique permit until Ready has been verified.
// Older isolated crypto tests supply a unit guard, not Registry authority.
fn sender_handshake_with<'a, G>(
    p: &'a RecoveryPublisher,
    socket: &mut impl HandshakeWire,
    code: &ShortCode,
    now_ms: u64,
    admit: impl FnOnce(&Context) -> Result<G, ControlError>,
    check: impl Fn(&G) -> Result<(), ControlError>,
) -> Result<(ConfirmedSender<'a>, G), ControlError> {
    socket.send(Kind::Offer, &p.offer.encode())?;
    let hello = socket.receive::<HELLO_BYTES>(Kind::Hello)?;
    let attempt = p.bind(&hello, now_ms)?;
    let share = socket.receive::<129>(Kind::ReceiverShare)?;
    let pa = &share[..65];
    attempt.verify_receiver_share(pa, &share[65..])?;
    let guard = admit(&attempt.context)?;
    check(&guard)?;
    let (pb, pending) = attempt.start_pake(code)?;
    let signature = attempt.sign_share(pa, &pb)?;
    check(&guard)?;
    socket.send(Kind::SenderShare, &[pb.as_slice(), &signature].concat())?;
    let pending = pending.finish(pa)?;
    let ca = socket.receive::<32>(Kind::ReceiverMac)?;
    check(&guard)?;
    let cb = pending.confirmation().to_vec();
    let confirmed = pending.confirm(&ca)?;
    check(&guard)?;
    socket.send(Kind::SenderMac, &cb)?;
    let ready = socket.receive::<64>(Kind::Ready)?;
    check(&guard)?;
    verify_proof(
        &attempt.context.receiver_id,
        &attempt.context,
        3,
        &[pa, &pb, &ca, &cb],
        &ready,
    )?;
    let transcript = ApprovalTranscript::from_parts(pa, &pb, &ca, &cb)?;
    check(&guard)?;
    Ok((
        ConfirmedSender {
            attempt,
            crypto: confirmed,
            transcript,
        },
        guard,
    ))
}

fn receiver_handshake(
    socket: &mut impl HandshakeWire,
    pin: &[u8; 32],
    code: &ShortCode,
) -> Result<ConfirmedReceiver, ControlError> {
    receiver_handshake_at(socket, pin, code, NOW)
}

fn receiver_handshake_at(
    socket: &mut impl HandshakeWire,
    pin: &[u8; 32],
    code: &ShortCode,
    now_ms: u64,
) -> Result<ConfirmedReceiver, ControlError> {
    let offer = socket.receive::<OFFER_BYTES>(Kind::Offer)?;
    let attempt = RecoveryOffer::parse(V1, &offer, pin, now_ms)?.begin(now_ms)?;
    socket.send(Kind::Hello, &attempt.hello())?;
    let (pa, pending) = attempt.start_pake(code)?;
    let signature = attempt.sign_share(&pa)?;
    socket.send(Kind::ReceiverShare, &[pa.as_slice(), &signature].concat())?;
    let share = socket.receive::<129>(Kind::SenderShare)?;
    let pb = &share[..65];
    attempt.verify_sender_share(&pa, pb, &share[65..])?;
    let pending = pending.finish(pb)?;
    let ca = pending.confirmation().to_vec();
    socket.send(Kind::ReceiverMac, &ca)?;
    let cb = socket.receive::<32>(Kind::SenderMac)?;
    let confirmed = pending.confirm(&cb)?;
    let ready = attempt.sign_ready(&confirmed, &pa, pb, &ca, &cb)?;
    socket.send(Kind::Ready, &ready)?;
    Ok(ConfirmedReceiver {
        attempt,
        crypto: confirmed,
        transcript: ApprovalTranscript::from_parts(&pa, pb, &ca, &cb)?,
    })
}

#[test]
fn recovery_profile_real_tcp_authenticated_handshake() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let mut client = TcpStream::connect_timeout(&address, Duration::from_secs(10)).unwrap();
    let (mut server, _) = listener.accept().unwrap();
    for socket in [&client, &server] {
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        socket
            .set_write_timeout(Some(Duration::from_secs(10)))
            .unwrap();
    }
    let p = RecoveryPublisher::new(NOW, 600_000, address.port()).unwrap();
    let pin = p.offer.0.fingerprint();
    let code = ShortCode::generate().unwrap();
    let (sender, receiver) = std::thread::scope(|scope| {
        let sender = scope.spawn(|| sender_handshake(&p, &mut server, &code));
        let receiver = receiver_handshake(&mut client, &pin, &code);
        (sender.join().unwrap().unwrap(), receiver.unwrap())
    });
    // Actual mutually confirmed AEAD, with synthetic payload only; not
    // directory approval, Registry admission, or a Core transfer.
    assert_eq!(
        sender.attempt.context.bytes(),
        receiver.attempt.context.bytes()
    );
    assert_eq!(sender.transcript.ca, receiver.transcript.ca);
    let sealed = sender.crypto.seal(b"test-only-payload").unwrap();
    assert_eq!(
        &*receiver.crypto.open(sealed).unwrap(),
        b"test-only-payload"
    );
}

#[test]
fn recovery_profile_frame_parser_rejects_legacy_unknown_order_and_lengths() {
    let p = published();
    let mut good = Vec::new();
    write_frame(&mut good, Kind::Offer, &p.offer.encode()).unwrap();
    assert_eq!(
        read_frame::<OFFER_BYTES>(&mut Cursor::new(&good), Kind::Offer).unwrap(),
        p.offer.encode()
    );
    for n in 0..good.len() {
        assert!(read_frame::<OFFER_BYTES>(&mut Cursor::new(&good[..n]), Kind::Offer).is_err());
    }
    let mut legacy_header = Kind::Offer.header();
    legacy_header[..4].copy_from_slice(b"SMI3");
    for header in [
        legacy_header,
        Kind::Hello.header(),
        [b'S', b'M', b'I', b'4', 255, 0, 0, 0, 0],
        [b'S', b'M', b'I', b'4', 13, 255, 255, 255, 255],
    ] {
        let mut bad = good.clone();
        bad[..9].copy_from_slice(&header);
        let mut input = Cursor::new(&bad);
        assert_eq!(
            read_frame::<OFFER_BYTES>(&mut input, Kind::Offer)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(input.position(), 9);
    }
    let mut wrong = Cursor::new(&good);
    assert!(read_frame::<1>(&mut wrong, Kind::Offer).is_err());
    assert_eq!(wrong.position(), 0);
    let mut output = Vec::new();
    assert!(write_frame(&mut output, Kind::Offer, &[0]).is_err());
    assert!(output.is_empty());
}

#[cfg(feature = "invitation")]
#[test]
fn recovery_profile_receipt_frame_is_fixed_and_phase_specific() {
    let receipt = [0x63; 64];
    let mut frame = Vec::new();
    write_frame(&mut frame, Kind::DirectoryReceipt, &receipt).unwrap();
    assert_eq!(&frame[..9], b"SMI4\x14\x00\x00\x00\x40");
    assert_eq!(
        read_frame::<64>(&mut Cursor::new(&frame), Kind::DirectoryReceipt).unwrap(),
        receipt
    );
    for size in 0..frame.len() {
        assert!(
            read_frame::<64>(&mut Cursor::new(&frame[..size]), Kind::DirectoryReceipt).is_err()
        );
    }
    for kind in [Kind::DirectoryResumeRequest, Kind::DirectoryResumeGrant] {
        assert!(read_frame::<64>(&mut Cursor::new(&frame), kind).is_err());
        let mut wrong = frame.clone();
        wrong[..9].copy_from_slice(&kind.header());
        assert!(read_frame::<64>(&mut Cursor::new(&wrong), Kind::DirectoryReceipt).is_err());
    }
    let mut old = frame.clone();
    old[..4].copy_from_slice(b"SMI3");
    assert!(read_frame::<64>(&mut Cursor::new(&old), Kind::DirectoryReceipt).is_err());
    let mut wrong_length = frame;
    wrong_length[8] = 65;
    assert!(read_frame::<64>(&mut Cursor::new(&wrong_length), Kind::DirectoryReceipt).is_err());
    let mut output = Vec::new();
    assert!(write_frame(&mut output, Kind::DirectoryReceipt, &receipt[..63]).is_err());
    assert!(output.is_empty());
}

mod capability_binding;
