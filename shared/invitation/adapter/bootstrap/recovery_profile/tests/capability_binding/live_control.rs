//! Actual candidate control exchange over the original authenticated socket.
//! Uses the existing bounded Wire and connection/KSF budget; no Registry
//! grant, provider settlement, Core retry or production protocol change.
use super::*;
use crate::invitation::{Sealed, control::recovery_candidate::CandidateOwner};
use std::time::Instant;

struct SenderReady<'a, 'w> {
    delivery: SenderDelivery<'a>,
    wire: CandidateWire<'w>,
}

struct ReceiverReady<'w> {
    delivery: ReceiverDelivery,
    wire: CandidateWire<'w>,
}

struct SenderOffered<'a, 'w> {
    offered: Offered<'a>,
    wire: CandidateWire<'w>,
}

struct LiveSender<'a, 'w> {
    _negotiated: SenderNegotiated<'a>,
    wire: CandidateWire<'w>,
}

struct LiveReceiver<'w> {
    _negotiated: ReceiverNegotiated,
    wire: CandidateWire<'w>,
}

struct ReadyPair<'a, 'w> {
    sender: SenderReady<'a, 'w>,
    receiver: ReceiverReady<'w>,
}

fn envelope(sealed: &Sealed) -> Vec<u8> {
    [sealed.nonce.as_slice(), &sealed.ciphertext].concat()
}

#[derive(Clone, Copy)]
enum ApprovalStep {
    Authenticated,
    Sender(bool),
    Receiver(bool),
    Accepted,
}

fn send_directory<'a>(
    s: ConfirmedSender<'a>,
    wire: &mut CandidateWire<'_>,
    summary: DirectorySummary,
    ticket: &[u8],
    allow: bool,
) -> Result<SenderDelivery<'a>, ControlError> {
    send_directory_with(s, wire, summary, ticket, allow, |_, _| Ok(()))
}

fn send_directory_with<'a>(
    s: ConfirmedSender<'a>,
    wire: &mut CandidateWire<'_>,
    summary: DirectorySummary,
    ticket: &[u8],
    allow: bool,
    authorize: impl FnMut(&Context, ApprovalStep) -> Result<(), ControlError>,
) -> Result<SenderDelivery<'a>, ControlError> {
    send_directory_from(s, wire, summary, allow, authorize, |_| {
        Ok(zeroize::Zeroizing::new(ticket.to_vec()))
    })
}

fn send_directory_from<'a, 'w>(
    mut s: ConfirmedSender<'a>,
    wire: &mut CandidateWire<'w>,
    summary: DirectorySummary,
    allow: bool,
    mut authorize: impl FnMut(&Context, ApprovalStep) -> Result<(), ControlError>,
    issue: impl FnOnce(&CandidateWire<'w>) -> Result<zeroize::Zeroizing<Vec<u8>>, ControlError>,
) -> Result<SenderDelivery<'a>, ControlError> {
    wire.check()?;
    authorize(&s.attempt.context, ApprovalStep::Authenticated)?;
    let encrypted = s.crypto.seal_summary(&summary.encode())?;
    wire.send(Kind::DirectorySummary, &envelope(&encrypted))?;
    let digest = summary.digest();
    let a = s
        .transcript
        .sign_approval(s.attempt.key, &s.attempt.context, 4, &digest, allow, &[]);
    authorize(&s.attempt.context, ApprovalStep::Sender(allow))?;
    wire.send(Kind::SenderApproval, &a)?;
    if !allow {
        return Err(Error::ApprovalFrame.into());
    }
    let b = wire.receive::<65>(Kind::ReceiverApproval)?;
    let allowed = s
        .transcript
        .verify_approval(&s.attempt.context, 5, &digest, &b, &a)?;
    authorize(&s.attempt.context, ApprovalStep::Receiver(allowed))?;
    if !allowed {
        return Err(Error::ApprovalFrame.into());
    }
    wire.check()?;
    authorize(&s.attempt.context, ApprovalStep::Accepted)?;
    let ticket = issue(wire)?;
    authorize(&s.attempt.context, ApprovalStep::Accepted)?;
    let encrypted = envelope(&s.crypto.seal(&ticket)?);
    drop(ticket);
    let binding = DirectoryResumeBinding::new(
        s.attempt.context.clone(),
        summary,
        &s.transcript,
        [a, b],
        &encrypted,
    )?;
    authorize(&s.attempt.context, ApprovalStep::Accepted)?;
    wire.write_envelope(&encrypted)?;
    wire.check()?;
    authorize(&s.attempt.context, ApprovalStep::Accepted)?;
    Ok(SenderDelivery {
        attempt: s.attempt,
        binding,
    })
}

fn receive_directory(
    r: ConfirmedReceiver,
    wire: &mut CandidateWire<'_>,
    allow: bool,
    root: impl FnOnce(&[u8]) -> Result<[u8; 32], Error>,
) -> Result<ReceiverDelivery, ControlError> {
    receive_directory_with_summary(r, wire, allow, 1024, |ticket, _| root(ticket))
}

fn receive_directory_with_summary(
    mut r: ConfirmedReceiver,
    wire: &mut CandidateWire<'_>,
    allow: bool,
    max_total_size_bytes: u64,
    root: impl FnOnce(&[u8], DirectorySummary) -> Result<[u8; 32], Error>,
) -> Result<ReceiverDelivery, ControlError> {
    let encrypted = wire.receive::<127>(Kind::DirectorySummary)?;
    let plaintext = r.crypto.open_summary(Sealed {
        nonce: encrypted[..12].try_into().expect("fixed nonce"),
        ciphertext: encrypted[12..].to_vec(),
    })?;
    let observed =
        DirectorySummary::decode(&plaintext, 8, 4, max_total_size_bytes, 8 * 1024 * 1024)?;
    let digest = observed.digest();
    let a = wire.receive::<65>(Kind::SenderApproval)?;
    if !r
        .transcript
        .verify_approval(&r.attempt.context, 4, &digest, &a, &[])?
    {
        return Err(Error::ApprovalFrame.into());
    }
    let b = r
        .transcript
        .sign_approval(&r.attempt.key, &r.attempt.context, 5, &digest, allow, &a);
    wire.send(Kind::ReceiverApproval, &b)?;
    if !allow {
        return Err(Error::ApprovalFrame.into());
    }
    let encrypted = wire.read_envelope()?;
    let ticket = r.crypto.open(Sealed {
        nonce: encrypted[..12].try_into().expect("bounded nonce"),
        ciphertext: encrypted[12..].to_vec(),
    })?;
    if root(&ticket, observed)? != observed.payload_root_digest {
        return Err(Error::Summary.into());
    }
    let binding = DirectoryResumeBinding::new(
        r.attempt.context.clone(),
        observed,
        &r.transcript,
        [a, b],
        &encrypted,
    )?;
    wire.check()?;
    Ok(ReceiverDelivery {
        attempt: r.attempt,
        binding,
    })
}

impl<'a, 'w> SenderReady<'a, 'w> {
    fn offer(mut self, enabled: bool) -> Result<SenderOffered<'a, 'w>, ControlError> {
        self.wire.check()?;
        let offered = self.delivery.offer(enabled)?;
        self.wire.send(Kind::CapabilityOffer, &offered.record)?;
        Ok(SenderOffered {
            offered,
            wire: self.wire,
        })
    }
}

impl<'a, 'w> SenderOffered<'a, 'w> {
    fn finish(mut self) -> Result<Option<LiveSender<'a, 'w>>, ControlError> {
        let reply = self.wire.receive::<RECORD_BYTES>(Kind::CapabilityReply)?;
        let negotiated = self.offered.accept(&reply)?;
        self.wire.check()?;
        // A verified reply is only a local candidate state. In particular,
        // neither this nor the boundary check is a Registry grant.
        if negotiated.is_some() {
            self.wire.boundary()?;
        }
        Ok(negotiated.map(|negotiated| LiveSender {
            _negotiated: negotiated,
            wire: self.wire,
        }))
    }
}

impl<'w> ReceiverReady<'w> {
    fn negotiate(mut self, enabled: bool) -> Result<Option<LiveReceiver<'w>>, ControlError> {
        let offer = self.wire.receive::<RECORD_BYTES>(Kind::CapabilityOffer)?;
        let (reply, negotiated) = self.delivery.respond(enabled, &offer)?;
        self.wire.send(Kind::CapabilityReply, &reply)?;
        self.wire.check()?;
        // Receiver knows it sent the reply, not that sender accepted it.
        Ok(negotiated.map(|negotiated| LiveReceiver {
            _negotiated: negotiated,
            wire: self.wire,
        }))
    }
}

fn authenticate_sender<'a, 'w>(
    p: &'a Fixture,
    owner: &'w CandidateOwner,
    mut wire: CandidateWire<'w>,
    code: &ShortCode,
    summary: DirectorySummary,
    ticket: &[u8],
) -> Result<SenderReady<'a, 'w>, ControlError> {
    let permit = owner.ksf()?;
    assert_eq!(owner.usage(), (1, 1));
    let auth = sender_handshake(&p.publisher, &mut wire, code)?;
    wire.authenticated()?;
    drop(permit);
    let delivery = send_directory(auth, &mut wire, summary, ticket, true)?;
    Ok(SenderReady { delivery, wire })
}

fn authenticate_receiver<'w>(
    pin: &[u8; 32],
    owner: &'w CandidateOwner,
    mut wire: CandidateWire<'w>,
    code: &ShortCode,
    root: impl FnOnce(&[u8]) -> Result<[u8; 32], Error>,
) -> Result<ReceiverReady<'w>, ControlError> {
    let permit = owner.ksf()?;
    assert_eq!(owner.usage(), (1, 1));
    let auth = receiver_handshake(&mut wire, pin, code)?;
    wire.authenticated()?;
    drop(permit);
    let delivery = receive_directory(auth, &mut wire, true, root)?;
    Ok(ReceiverReady { delivery, wire })
}

fn delivered_pair<'a, 'w>(
    p: &'a Fixture,
    sender_owner: &'w CandidateOwner,
    receiver_owner: &'w CandidateOwner,
    summary: DirectorySummary,
    ticket: &[u8],
    root: impl FnOnce(&[u8]) -> Result<[u8; 32], Error>,
) -> ReadyPair<'a, 'w> {
    let address = p.listener.local_addr().unwrap();
    let client = TcpStream::connect_timeout(&address, Duration::from_secs(10)).unwrap();
    let (server, _) = p.listener.accept().unwrap();
    let started = Instant::now();
    let deadline = started + Duration::from_secs(30);
    let sw = sender_owner.wire(server, started, deadline).unwrap();
    let rw = receiver_owner.wire(client, started, deadline).unwrap();
    let code = ShortCode::generate().unwrap();
    let pin = p.publisher.offer.0.fingerprint();
    std::thread::scope(|scope| {
        let code = &code;
        let worker =
            scope.spawn(move || authenticate_sender(p, sender_owner, sw, code, summary, ticket));
        let receiver = authenticate_receiver(&pin, receiver_owner, rw, code, root).unwrap();
        let sender = worker.join().unwrap().unwrap();
        ReadyPair { sender, receiver }
    })
}

fn synthetic_pair<'a, 'w>(
    p: &'a Fixture,
    s: &'w CandidateOwner,
    r: &'w CandidateOwner,
) -> ReadyPair<'a, 'w> {
    delivered_pair(
        p,
        s,
        r,
        SUMMARY,
        &SUMMARY.payload_root_digest,
        synthetic_root,
    )
}

mod tests;

mod registry_control;
