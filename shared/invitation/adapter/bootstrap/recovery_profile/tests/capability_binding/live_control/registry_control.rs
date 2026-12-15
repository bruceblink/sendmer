//! Test-only real Registry ownership around the original SMI4 control
//! connection. No grant, provider settlement or production entry point.
use super::*;
use crate::invitation::{
    admission::AdmissionError,
    lifecycle::{
        Authentication, Party,
        registry::{Error as RegistryError, Limits, Publication, Registry, Session},
    },
};
use std::time::{SystemTime, UNIX_EPOCH};

fn registry_error(error: RegistryError) -> ControlError {
    AdmissionError::from(error).into()
}

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
        .try_into()
        .unwrap()
}

// One owner for the original publication, signing identity, short code,
// Registry and sender transport. The receiver never holds the Registry.
struct RegisteredPublication {
    publisher: RecoveryPublisher,
    registry: Registry,
    publication: Publication,
    transport: CandidateOwner,
    listener: TcpListener,
    code: ShortCode,
    deadline: Instant,
}

impl RegisteredPublication {
    fn new(ttl: Duration) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let start = Instant::now();
        let publisher = RecoveryPublisher::new(
            wall_ms(),
            ttl.as_millis().try_into().unwrap(),
            listener.local_addr().unwrap().port(),
        )
        .unwrap();
        let registry = Registry::new_live(Limits::default()).unwrap();
        let publication = registry
            .register_owned(
                *publisher.offer.0.invitation_id(),
                start,
                ttl,
                Instant::now(),
            )
            .unwrap();
        Self {
            publisher,
            registry,
            publication,
            transport: CandidateOwner::default(),
            listener,
            code: ShortCode::generate().unwrap(),
            deadline: start + ttl,
        }
    }

    fn revoke(&self) -> Result<(), ControlError> {
        // Revoke Registry first; interrupt in-flight Wire I/O even if
        // the record has already become terminal.
        let result = self
            .registry
            .revoke_owned(&self.publication, Instant::now())
            .map_err(registry_error);
        self.transport.revoke();
        result
    }

    fn wires<'a>(&'a self, receiver: &'a CandidateOwner) -> (CandidateWire<'a>, CandidateWire<'a>) {
        let start = Instant::now();
        let client = TcpStream::connect_timeout(
            &self.listener.local_addr().unwrap(),
            Duration::from_secs(10),
        )
        .unwrap();
        let (server, _) = self.listener.accept().unwrap();
        // Receiver uses a test-local bound, not the sender's Registry.
        (
            self.transport.wire(server, start, self.deadline).unwrap(),
            receiver
                .wire(client, start, start + Duration::from_secs(30))
                .unwrap(),
        )
    }
}

impl Drop for RegisteredPublication {
    fn drop(&mut self) {
        let _ = self.revoke();
    }
}

struct SessionOwner<'a> {
    original: &'a RegisteredPublication,
    session: Session,
    context: Context,
    accepted: bool,
}

impl SessionOwner<'_> {
    fn matches(&self, context: &Context) -> Result<(), ControlError> {
        if context.bytes() != self.context.bytes() {
            return Err(Error::Identity.into());
        }
        Ok(())
    }

    fn check(&self, context: &Context) -> Result<(), ControlError> {
        self.matches(context)?;
        let registry = &self.original.registry;
        if self.accepted {
            registry.check_accepted(&self.session, Instant::now())
        } else {
            registry.check_authenticated(&self.session, Instant::now())
        }
        .map_err(registry_error)
    }

    fn transition(&mut self, context: &Context, step: ApprovalStep) -> Result<(), ControlError> {
        self.check(context)?;
        let registry = &self.original.registry;
        match step {
            ApprovalStep::Authenticated if !self.accepted => Ok(()),
            ApprovalStep::Sender(allow) if !self.accepted => registry
                .confirm(&self.session, Instant::now(), Party::Sender, allow)
                .map_err(registry_error),
            ApprovalStep::Receiver(allow) if !self.accepted => {
                registry
                    .confirm(&self.session, Instant::now(), Party::Receiver, allow)
                    .map_err(registry_error)?;
                registry
                    .accept(&self.session, Instant::now())
                    .map_err(registry_error)?;
                self.accepted = true;
                self.check(context)
            }
            ApprovalStep::Accepted if self.accepted => self.check(context),
            _ => Err(ControlError::State),
        }
    }
}

impl Drop for SessionOwner<'_> {
    fn drop(&mut self) {
        if self.accepted {
            // An abandoned active handoff is terminal, never a fresh
            // grant or retry. A verified completed handoff is already Used.
            let _ = self
                .original
                .registry
                .fail_handoff(&self.session, Instant::now());
        } else {
            let _ = self
                .original
                .registry
                .revoke_owned(&self.original.publication, Instant::now());
        }
    }
}

struct RegisteredReady<'a> {
    owner: SessionOwner<'a>,
    inner: SenderReady<'a, 'a>,
}

struct RegisteredOffered<'a> {
    owner: SessionOwner<'a>,
    inner: SenderOffered<'a, 'a>,
}

struct RegisteredLive<'a> {
    owner: SessionOwner<'a>,
    inner: LiveSender<'a, 'a>,
}

fn authenticate_registered<'a>(
    p: &'a RegisteredPublication,
    mut wire: CandidateWire<'a>,
    summary: DirectorySummary,
    ticket: &[u8],
    allow: bool,
) -> Result<RegisteredReady<'a>, ControlError> {
    let (auth, mut owner) = authenticate_registered_session(p, &mut wire)?;
    let delivery =
        send_directory_with(auth, &mut wire, summary, ticket, allow, |context, step| {
            owner.transition(context, step)
        })?;
    Ok(RegisteredReady {
        owner,
        inner: SenderReady { delivery, wire },
    })
}

fn authenticate_registered_session<'a>(
    p: &'a RegisteredPublication,
    wire: &mut CandidateWire<'a>,
) -> Result<(ConfirmedSender<'a>, SessionOwner<'a>), ControlError> {
    let (auth, (permit, ksf)) = sender_handshake_with(
        &p.publisher,
        wire,
        &p.code,
        wall_ms(),
        |context| {
            let permit = p
                .registry
                .admit_owned(
                    &p.publication,
                    (context.receiver_id, context.attempt_id),
                    Instant::now(),
                )
                .map_err(registry_error)?;
            let ksf = p.transport.ksf()?;
            Ok((permit, ksf))
        },
        |(permit, _)| permit.check_pending(Instant::now()).map_err(registry_error),
    )?;
    let session = permit
        .finish(Instant::now(), Authentication::Verified)
        .map_err(registry_error)?;
    let owner = SessionOwner {
        original: p,
        session,
        context: auth.attempt.context.clone(),
        accepted: false,
    };
    drop(ksf);
    wire.authenticated()?;
    Ok((auth, owner))
}

fn authenticate_registered_receiver<'a>(
    p: &RegisteredPublication,
    transport: &'a CandidateOwner,
    mut wire: CandidateWire<'a>,
    allow: bool,
) -> Result<ReceiverReady<'a>, ControlError> {
    let ksf = transport.ksf()?;
    let auth = receiver_handshake_at(
        &mut wire,
        &p.publisher.offer.0.fingerprint(),
        &p.code,
        wall_ms(),
    )?;
    wire.authenticated()?;
    drop(ksf);
    let delivery = receive_directory(auth, &mut wire, allow, synthetic_root)?;
    Ok(ReceiverReady { delivery, wire })
}

impl<'a> RegisteredReady<'a> {
    fn offer(self, enabled: bool) -> Result<RegisteredOffered<'a>, ControlError> {
        self.owner.check(&self.inner.delivery.attempt.context)?;
        let inner = self.inner.offer(enabled)?;
        self.owner.check(&inner.offered.delivery.attempt.context)?;
        Ok(RegisteredOffered {
            owner: self.owner,
            inner,
        })
    }
}

impl<'a> RegisteredOffered<'a> {
    fn finish(self) -> Result<Option<RegisteredLive<'a>>, ControlError> {
        self.finish_with(|| {})
    }

    // The hook only synchronizes negative tests at the boundary between
    // the initial Registry check and the actual bounded reply read.
    fn finish_with(
        self,
        before_read: impl FnOnce(),
    ) -> Result<Option<RegisteredLive<'a>>, ControlError> {
        self.owner
            .check(&self.inner.offered.delivery.attempt.context)?;
        before_read();
        let inner = self.inner.finish()?;
        if let Some(inner) = inner {
            self.owner.check(&inner._negotiated.attempt.context)?;
            Ok(Some(RegisteredLive {
                owner: self.owner,
                inner,
            }))
        } else {
            self.owner.check(&self.owner.context)?;
            Ok(None)
        }
    }
}

impl RegisteredLive<'_> {
    fn check_live(&self) -> Result<(), ControlError> {
        self.owner.check(&self.inner._negotiated.attempt.context)?;
        self.inner.wire.boundary()?;
        self.owner.check(&self.inner._negotiated.attempt.context)
    }
}

mod tests;

#[cfg(feature = "invitation")]
mod worker;
