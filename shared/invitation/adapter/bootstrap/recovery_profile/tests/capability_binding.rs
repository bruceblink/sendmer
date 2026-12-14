//! Test-only typed delivery and negotiation using the actual authenticated
//! recovery bootstrap. After TCP PAKE, records are passed locally in the
//! test; no live Registry, control frame or Core retry is implemented.

use super::*;
use crate::invitation::{
    admission::consent::DirectorySummary,
    proof::directory_resume::{
        DirectoryResumeBinding,
        capability::{NegotiatedBinding, RECORD_BYTES},
    },
};

struct SenderDelivery<'a> {
    attempt: SenderAttempt<'a>,
    binding: DirectoryResumeBinding,
}

struct ReceiverDelivery {
    attempt: ReceiverAttempt,
    binding: DirectoryResumeBinding,
}

struct Offered<'a> {
    delivery: SenderDelivery<'a>,
    record: [u8; RECORD_BYTES],
}

struct SenderNegotiated<'a> {
    attempt: SenderAttempt<'a>,
    binding: NegotiatedBinding,
}

struct ReceiverNegotiated {
    attempt: ReceiverAttempt,
    binding: NegotiatedBinding,
}

struct Pending {
    binding: NegotiatedBinding,
    request: [u8; 64],
}

fn deliver<'a>(
    mut s: ConfirmedSender<'a>,
    mut r: ConfirmedReceiver,
    summary: DirectorySummary,
    ticket: &[u8],
    allow: [bool; 2],
    root: impl FnOnce(&[u8]) -> Result<[u8; 32], Error>,
) -> Result<(SenderDelivery<'a>, ReceiverDelivery), Error> {
    let encrypted = s.crypto.seal_summary(&summary.encode())?;
    let plaintext = r.crypto.open_summary(encrypted)?;
    let observed = DirectorySummary::decode(&plaintext, 8, 4, 1024, 8 * 1024 * 1024)
        .map_err(|_| Error::Summary)?;
    if observed != summary {
        return Err(Error::Summary);
    }
    let digest = summary.digest();
    let a =
        s.transcript
            .sign_approval(s.attempt.key, &s.attempt.context, 4, &digest, allow[0], &[]);
    if !r
        .transcript
        .verify_approval(&r.attempt.context, 4, &observed.digest(), &a, &[])?
    {
        return Err(Error::ApprovalFrame);
    }
    let b = r.transcript.sign_approval(
        &r.attempt.key,
        &r.attempt.context,
        5,
        &observed.digest(),
        allow[1],
        &a,
    );
    if !s
        .transcript
        .verify_approval(&s.attempt.context, 5, &digest, &b, &a)?
    {
        return Err(Error::ApprovalFrame);
    }
    let sealed = s.crypto.seal(ticket)?;
    let envelope = [sealed.nonce.as_slice(), &sealed.ciphertext].concat();
    let opened = r.crypto.open(sealed)?;
    if root(&opened)? != observed.payload_root_digest {
        return Err(Error::Summary);
    }
    let sender_binding = DirectoryResumeBinding::new(
        s.attempt.context.clone(),
        summary,
        &s.transcript,
        [a, b],
        &envelope,
    )?;
    let receiver_binding = DirectoryResumeBinding::new(
        r.attempt.context.clone(),
        observed,
        &r.transcript,
        [a, b],
        &envelope,
    )?;
    Ok((
        SenderDelivery {
            attempt: s.attempt,
            binding: sender_binding,
        },
        ReceiverDelivery {
            attempt: r.attempt,
            binding: receiver_binding,
        },
    ))
}

impl<'a> SenderDelivery<'a> {
    fn offer(self, enabled: bool) -> Result<Offered<'a>, Error> {
        let record = NegotiatedBinding::offer(&self.binding, enabled, self.attempt.key)?;
        Ok(Offered {
            delivery: self,
            record,
        })
    }
}

impl<'a> Offered<'a> {
    fn accept(self, reply: &[u8]) -> Result<Option<SenderNegotiated<'a>>, Error> {
        let binding = NegotiatedBinding::accept(self.delivery.binding, &self.record, reply)?;
        Ok(binding.map(|binding| SenderNegotiated {
            attempt: self.delivery.attempt,
            binding,
        }))
    }
}

impl ReceiverDelivery {
    fn respond(
        self,
        enabled: bool,
        offer: &[u8],
    ) -> Result<([u8; RECORD_BYTES], Option<ReceiverNegotiated>), Error> {
        let reply = NegotiatedBinding::reply(&self.binding, enabled, offer, &self.attempt.key)?;
        let binding = NegotiatedBinding::accept(self.binding, offer, &reply)?;
        Ok((
            reply,
            binding.map(|binding| ReceiverNegotiated {
                attempt: self.attempt,
                binding,
            }),
        ))
    }
}

impl ReceiverNegotiated {
    fn begin(self) -> Result<Pending, Error> {
        let request = self.binding.sign_request(&self.attempt.key)?;
        Ok(Pending {
            binding: self.binding,
            request,
        })
    }
}

impl SenderNegotiated<'_> {
    // Local test object is consumed, not a Registry grant. The real grant
    // must check provider settlement and original live Registry state.
    fn grant(self, request: &[u8]) -> Result<[u8; 64], Error> {
        self.binding.sign_grant(self.attempt.key, request)
    }
}

impl Pending {
    fn verify(self, grant: &[u8]) -> Result<(), Error> {
        self.binding.verify_grant(&self.request, grant)
    }
}

const SUMMARY: DirectorySummary = DirectorySummary {
    entry_count: 3,
    file_count: 2,
    total_size_bytes: 6,
    manifest_bytes: 128,
    manifest_digest: [7; 32],
    payload_root_digest: [8; 32],
};

fn synthetic_root(ticket: &[u8]) -> Result<[u8; 32], Error> {
    ticket.try_into().map_err(|_| Error::PayloadSize)
}

struct Fixture {
    listener: TcpListener,
    publisher: RecoveryPublisher,
}

fn fixture() -> Fixture {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let publisher =
        RecoveryPublisher::new(NOW, 600_000, listener.local_addr().unwrap().port()).unwrap();
    Fixture {
        listener,
        publisher,
    }
}

fn authenticate(p: &Fixture) -> (ConfirmedSender<'_>, ConfirmedReceiver) {
    let address = p.listener.local_addr().unwrap();
    let mut client = TcpStream::connect_timeout(&address, Duration::from_secs(10)).unwrap();
    let (mut server, _) = p.listener.accept().unwrap();
    for socket in [&client, &server] {
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        socket
            .set_write_timeout(Some(Duration::from_secs(10)))
            .unwrap();
    }
    let pin = p.publisher.offer.0.fingerprint();
    let code = ShortCode::generate().unwrap();
    std::thread::scope(|scope| {
        let sender = scope.spawn(|| sender_handshake(&p.publisher, &mut server, &code));
        let receiver = receiver_handshake(&mut client, &pin, &code);
        (sender.join().unwrap().unwrap(), receiver.unwrap())
    })
}

fn synthetic_delivery(p: &Fixture) -> (SenderDelivery<'_>, ReceiverDelivery) {
    let (s, r) = authenticate(p);
    deliver(
        s,
        r,
        SUMMARY,
        &SUMMARY.payload_root_digest,
        [true; 2],
        synthetic_root,
    )
    .unwrap()
}

fn negotiate<'a>(
    s: SenderDelivery<'a>,
    r: ReceiverDelivery,
    opt_in: [bool; 2],
) -> Result<(Option<SenderNegotiated<'a>>, Option<ReceiverNegotiated>), Error> {
    let offer = s.offer(opt_in[0])?;
    let (reply, receiver) = r.respond(opt_in[1], &offer.record)?;
    Ok((offer.accept(&reply)?, receiver))
}

#[test]
fn authenticated_capability_requires_both_opt_ins_after_real_pake() {
    let p = fixture();
    for a in [false, true] {
        for b in [false, true] {
            let (s, r) = synthetic_delivery(&p);
            let (sender, receiver) = negotiate(s, r, [a, b]).unwrap();
            assert_eq!(sender.is_some(), a && b);
            assert_eq!(receiver.is_some(), a && b);
            if let (Some(sender), Some(receiver)) = (sender, receiver) {
                let pending = receiver.begin().unwrap();
                let grant = sender.grant(&pending.request).unwrap();
                pending.verify(&grant).unwrap();
            }
        }
    }
}

#[test]
fn authenticated_capability_rejects_denial_and_wrong_ticket_root() {
    let p = fixture();
    for allow in [[false, true], [true, false]] {
        let (s, r) = authenticate(&p);
        assert!(matches!(
            deliver(
                s,
                r,
                SUMMARY,
                &SUMMARY.payload_root_digest,
                allow,
                synthetic_root
            ),
            Err(Error::ApprovalFrame)
        ));
    }
    let (s, r) = authenticate(&p);
    assert!(matches!(
        deliver(s, r, SUMMARY, &[9; 32], [true; 2], synthetic_root),
        Err(Error::Summary)
    ));
}

#[test]
fn authenticated_capability_rejects_cross_session_and_tampered_reply() {
    let p = fixture();
    let (s, r) = synthetic_delivery(&p);
    let (_, other) = synthetic_delivery(&p);
    let offer = s.offer(true).unwrap();
    assert!(other.respond(true, &offer.record).is_err());
    let (mut reply, _) = r.respond(true, &offer.record).unwrap();
    reply[66] ^= 1;
    assert!(offer.accept(&reply).is_err());
}

#[test]
fn authenticated_capability_new_grant_rejects_other_session_and_corruption() {
    let p = fixture();
    let (s, r) = synthetic_delivery(&p);
    let (other_s, other_r) = synthetic_delivery(&p);
    let (s, r) = negotiate(s, r, [true; 2]).unwrap();
    let (other_s, other_r) = negotiate(other_s, other_r, [true; 2]).unwrap();
    let pending = r.unwrap().begin().unwrap();
    let other_pending = other_r.unwrap().begin().unwrap();
    assert!(other_s.unwrap().grant(&pending.request).is_err());
    let mut grant = s.unwrap().grant(&pending.request).unwrap();
    assert!(other_pending.verify(&grant).is_err());
    grant[0] ^= 1;
    assert!(pending.verify(&grant).is_err());
}

#[cfg(feature = "invitation")]
#[tokio::test]
async fn authenticated_capability_binds_real_tm1_ticket_and_root() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("directory");
    std::fs::create_dir_all(source.join("empty")).unwrap();
    std::fs::write(source.join("one.bin"), b"one").unwrap();
    std::fs::write(source.join("two.bin"), b"two").unwrap();
    let handle = sendmer::send_handle(
        source,
        sendmer::SendOptions {
            relay_mode: sendmer::RelayModeOption::Disabled,
            manifest_mode: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let prepared = handle.manifest_summary().unwrap();
    let summary = DirectorySummary {
        entry_count: prepared.entry_count,
        file_count: prepared.file_count,
        total_size_bytes: prepared.total_size_bytes,
        manifest_bytes: prepared.manifest_bytes,
        manifest_digest: prepared.manifest_digest,
        payload_root_digest: *handle.hash().as_bytes(),
    };
    let ticket = zeroize::Zeroizing::new(handle.ticket().to_string());
    let p = fixture();
    let (s, r) = authenticate(&p);
    let (s, r) = deliver(s, r, summary, ticket.as_bytes(), [true; 2], |bytes| {
        let text = std::str::from_utf8(bytes).map_err(|_| Error::PayloadSize)?;
        sendmer::ticket_root_hash(text).map_err(|_| Error::PayloadSize)
    })
    .unwrap();
    let (sender, receiver) = negotiate(s, r, [true; 2]).unwrap();
    let pending = receiver.unwrap().begin().unwrap();
    let grant = sender.unwrap().grant(&pending.request).unwrap();
    pending.verify(&grant).unwrap();
    handle.cancel().await.unwrap();
}

mod live_control;
