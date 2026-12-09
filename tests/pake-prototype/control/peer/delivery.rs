//! Delivery and receipt handling for the isolated control prototype.
use super::*;

pub(super) struct ConsentInput<'a> {
    pub(super) context: &'a Context,
    pub(super) transcript: Transcript,
    pub(super) gate: &'a mut Gate,
    pub(super) policy: Policy,
    pub(super) share: Option<&'a live::Share>,
    pub(super) resume_enabled: bool,
}

pub(super) fn approve_and_deliver(
    wire: &mut Wire,
    key: &SigningKey,
    mut sender: Sender,
    input: ConsentInput<'_>,
) -> Result<(), Fault> {
    let ConsentInput {
        context,
        transcript,
        gate,
        policy,
        share,
        resume_enabled,
    } = input;
    let mut summary = share.map_or_else(|| SUMMARY.to_vec(), |s| s.summary().to_vec());
    if policy == Policy::MismatchSummary {
        // Trusted fixture injection: a valid encrypted and signed summary
        // that deliberately describes a different root than the live Ticket.
        let last = summary.last_mut().ok_or(Fault::Setup)?;
        *last ^= 1;
    }
    wire.write(
        Kind::Summary,
        &pack(sender.seal_summary(&summary).map_err(|_| Fault::Payload)?),
    )?;
    let consent = Consent::new(context, transcript, &summary);
    let approval = consent.signed(key, 4, policy.allows(), &[]);
    let local = gate.decision(Party::Sender, policy.allows());
    match local {
        Ok(()) | Err(Fault::Rejected) => wire.write(Kind::SenderApproval, &approval)?,
        Err(error) => return Err(error),
    }
    local?;
    let remote = wire.read(Kind::ReceiverApproval)?;
    let allowed = consent.verify(&context.receiver_id, 5, &remote, &approval)?;
    gate.decision(Party::Receiver, allowed)?;
    gate.authorize(policy)?;

    let result = deliver(
        wire,
        sender,
        key,
        Delivery {
            consent: &consent,
            approval: &approval,
            remote: &remote,
            share,
            policy,
            gate,
            resume_enabled,
        },
    );
    if result.is_ok() {
        // A verified receipt consumes the invitation even if later local
        // provider cleanup fails.
        gate.completed_delivery()?;
    } else {
        // Missing/invalid receipts are ambiguous. Conservatively consume
        // the handoff, never infer a retryable remote result from EOF.
        gate.failed_delivery()?;
    }
    result
}

struct Delivery<'a, 'c> {
    consent: &'a Consent<'c>,
    approval: &'a [u8],
    remote: &'a [u8],
    share: Option<&'a live::Share>,
    policy: Policy,
    gate: &'a Gate,
    resume_enabled: bool,
}

fn deliver(
    wire: &mut Wire,
    sender: Sender,
    key: &SigningKey,
    input: Delivery<'_, '_>,
) -> Result<(), Fault> {
    let Delivery {
        consent,
        approval,
        remote,
        share,
        policy,
        gate,
        resume_enabled,
    } = input;
    if policy == Policy::FailDelivery {
        return Err(Fault::Delivery);
    }
    // The live bearer Ticket exists only within the sender-owned handle
    // until the authorization has been consumed. Never log it.
    let plaintext = match share {
        Some(share) => share.ticket()?,
        None => Zeroizing::new(FIXTURE.to_vec()),
    };
    let envelope = pack(sender.seal(&plaintext).map_err(|_| Fault::Payload)?);
    drop(plaintext);
    let digest = Sha256Hash::digest(&envelope);
    wire.write(Kind::Envelope, &envelope)?;
    if resume_enabled {
        let binding = ResumeBinding {
            consent,
            approval,
            remote,
            digest: &digest,
        };
        binding.grant(wire, key, gate)?;
    }
    let receipt = wire.read(Kind::Receipt)?;
    verify(
        &consent.context.receiver_id,
        consent.context,
        6,
        &receipt_parts(consent, approval, remote, &digest),
        &receipt,
    )
}

pub(super) fn receiver_protocol(
    wire: &mut Wire,
    context: &Context,
    key: &SigningKey,
    password: &[u8],
    policy: Policy,
    config: Option<&live::Config>,
) -> Result<(), Fault> {
    let (mut receiver, transcript) = authenticate_receiver(wire, context, key, password)?;
    let summary_frame = wire.read(Kind::Summary)?;
    let summary = receiver
        .open_summary(unpack(&summary_frame))
        .map_err(|_| Fault::Payload)?;
    let live_summary = if let Some(config) = config {
        Some(config.check_summary(&summary)?)
    } else {
        if summary.as_slice() != SUMMARY {
            return Err(Fault::Payload);
        }
        None
    };
    let consent = Consent::new(context, transcript, &summary);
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
    let decoded = receiver
        .open(unpack(&envelope))
        .map_err(|_| Fault::Payload)?;
    let digest = Sha256Hash::digest(&envelope);
    if let (Some(config), Some(summary)) = (config, live_summary) {
        let binding = ResumeBinding {
            consent: &consent,
            approval: &sender_approval,
            remote: &response,
            digest: &digest,
        };
        config.receive(summary, &decoded, wire, |wire| binding.request(wire, key))?;
    } else if decoded.as_slice() != FIXTURE {
        return Err(Fault::Payload);
    }
    drop(decoded);
    let receipt = sign(
        key,
        context,
        6,
        &receipt_parts(&consent, &sender_approval, &response, &digest),
    );
    wire.write(Kind::Receipt, &receipt)
}

// Fixed-length signatures bind the request to this exact approved envelope,
// original context and PAKE transcript (via the signed approvals). A grant
// additionally binds the exact request. Neither carries a Ticket or a second
// handoff authorization. Only the locally selected resume fixture accepts it.
struct ResumeBinding<'a, 'c> {
    consent: &'a Consent<'c>,
    approval: &'a [u8],
    remote: &'a [u8],
    digest: &'a [u8],
}

impl ResumeBinding<'_, '_> {
    fn parts<'a>(&'a self, request: &'a [u8]) -> [&'a [u8]; 6] {
        [
            &self.consent.summary,
            self.approval,
            self.remote,
            self.digest,
            &[1],
            request,
        ]
    }

    fn request_signature(&self, key: &SigningKey) -> [u8; 64] {
        sign(key, self.consent.context, 7, &self.parts(&[]))
    }

    fn verify_request(&self, signature: &[u8]) -> Result<(), Fault> {
        verify(
            &self.consent.context.receiver_id,
            self.consent.context,
            7,
            &self.parts(&[]),
            signature,
        )
    }

    fn grant_signature(&self, key: &SigningKey, request: &[u8]) -> [u8; 64] {
        sign(key, self.consent.context, 8, &self.parts(request))
    }

    fn verify_grant(&self, request: &[u8], grant: &[u8]) -> Result<(), Fault> {
        verify(
            &self.consent.context.sender_id,
            self.consent.context,
            8,
            &self.parts(request),
            grant,
        )
    }

    fn grant(&self, wire: &mut Wire, key: &SigningKey, gate: &Gate) -> Result<(), Fault> {
        let request = wire.read(Kind::ResumeRequest)?;
        self.verify_request(&request)?;
        // Linearization point: Registry serializes the one grant against
        // revoke and expiry. A later stop can still cancel the provider;
        // the signed grant is not a promise that bytes cannot be in flight.
        gate.grant_resume()?;
        wire.write(Kind::ResumeGrant, &self.grant_signature(key, &request))
    }

    fn request(&self, wire: &mut Wire, key: &SigningKey) -> Result<(), Fault> {
        // Reject an already observable EOF before trying to write a request.
        // In particular, a half-closed TCP socket can still be writable.
        // A live socket is not permission: the verified grant is mandatory.
        wire.resume_boundary()?;
        let request = self.request_signature(key);
        wire.write(Kind::ResumeRequest, &request)?;
        let grant = wire.read(Kind::ResumeGrant)?;
        self.verify_grant(&request, &grant)
    }
}

#[test]
fn resume_signatures_bind_original_context_approvals_and_envelope() {
    let sender = SigningKey::from_bytes(&[11; 32]);
    let receiver = SigningKey::from_bytes(&[12; 32]);
    let mut context = crate::sample_context();
    context.sender_id = sender.verifying_key().to_bytes();
    context.receiver_id = receiver.verifying_key().to_bytes();
    let transcript = || Transcript {
        pa: vec![1; 65],
        pb: vec![2; 65],
        ca: vec![3; 32],
        cb: vec![4; 32],
    };
    let consent = Consent::new(&context, transcript(), b"synthetic summary");
    let approval = consent.signed(&sender, 4, true, &[]);
    let remote = consent.signed(&receiver, 5, true, &approval);
    let digest = [3u8; 32];
    let binding = ResumeBinding {
        consent: &consent,
        approval: &approval,
        remote: &remote,
        digest: &digest,
    };
    let request = binding.request_signature(&receiver);
    let grant = binding.grant_signature(&sender, &request);
    assert_eq!(binding.verify_request(&request), Ok(()));
    assert_eq!(binding.verify_grant(&request, &grant), Ok(()));
    let mut altered = request;
    altered[0] ^= 1;
    assert_eq!(binding.verify_request(&altered), Err(Fault::Identity));
    assert_eq!(binding.verify_grant(&altered, &grant), Err(Fault::Identity));
    assert_eq!(binding.verify_request(&grant), Err(Fault::Identity));
    assert_eq!(
        binding.verify_grant(&request, &request),
        Err(Fault::Identity)
    );
    let mut changed_approval = approval;
    changed_approval[1] ^= 1;
    let changed = ResumeBinding {
        approval: &changed_approval,
        ..binding
    };
    assert_eq!(changed.verify_request(&request), Err(Fault::Identity));
    assert_eq!(changed.verify_grant(&request, &grant), Err(Fault::Identity));
    let changed_digest = [4u8; 32];
    let changed = ResumeBinding {
        digest: &changed_digest,
        ..binding
    };
    assert_eq!(changed.verify_request(&request), Err(Fault::Identity));
    assert_eq!(changed.verify_grant(&request, &grant), Err(Fault::Identity));
    let mut changed_context = context.clone();
    changed_context.attempt_id[0] ^= 1;
    let changed_consent = Consent::new(&changed_context, transcript(), b"synthetic summary");
    let changed = ResumeBinding {
        consent: &changed_consent,
        ..changed
    };
    assert_eq!(changed.verify_request(&request), Err(Fault::Identity));
    assert_eq!(changed.verify_grant(&request, &grant), Err(Fault::Identity));
}

// An observed remote write shutdown must stop the resume request before
// any bytes are sent. Keep the remote read side open to distinguish the
// preflight check from an attempted write followed by EOF on grant read.
#[test]
fn resume_request_does_not_write_after_observed_peer_eof() {
    use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
    let sender = SigningKey::from_bytes(&[11; 32]);
    let receiver = SigningKey::from_bytes(&[12; 32]);
    let mut context = crate::sample_context();
    context.sender_id = sender.verifying_key().to_bytes();
    context.receiver_id = receiver.verifying_key().to_bytes();
    let consent = Consent::new(
        &context,
        Transcript {
            pa: vec![1; 65],
            pb: vec![2; 65],
            ca: vec![3; 32],
            cb: vec![4; 32],
        },
        b"synthetic summary",
    );
    let approval = consent.signed(&sender, 4, true, &[]);
    let remote = consent.signed(&receiver, 5, true, &approval);
    let binding = ResumeBinding {
        consent: &consent,
        approval: &approval,
        remote: &remote,
        digest: &[3; 32],
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (mut server, _) = listener.accept().unwrap();
    // Configure timeouts while both sockets are connected. Darwin may reject
    // SO_RCVTIMEO once the peer has closed and TCP is no longer connected.
    server.set_read_timeout(Some(DEADLINE)).unwrap();
    client.set_read_timeout(Some(DEADLINE)).unwrap();
    server.shutdown(Shutdown::Write).unwrap();
    // Synchronize on a real observed EOF; do not depend on FIN arrival timing.
    assert_eq!(client.peek(&mut [0u8; 1]).unwrap(), 0);
    let mut wire = Wire::new(client, Instant::now() + DEADLINE).unwrap();
    assert_eq!(binding.request(&mut wire, &receiver), Err(Fault::Closed));
    // Close the client write side, then drain the peer read side to EOF.
    // Any request transmitted before observing closure would be visible here.
    drop(wire);
    let mut unexpected = [0u8; 1];
    assert_eq!(server.read(&mut unexpected).unwrap(), 0);
}
