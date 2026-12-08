//! Bind the existing lifecycle contract to the actual test peer context.
//! Trusted local policy inputs stand in for user actions. Network messages
//! cannot select a local policy or advance the sender's monotonic clock.
use super::super::Context;
use super::wire::Fault;
use crate::lifecycle::{
    Authentication, DEFAULT_TTL, Error, Party,
    registry::{Error as RegistryError, Limits, Permit, Registry, Session},
};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Policy {
    Allow,
    Reject,
    Expire,
    Revoke,
    FailDelivery,
    MismatchSummary,
}

impl Policy {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Reject => "reject",
            Self::Expire => "expire",
            Self::Revoke => "revoke",
            Self::FailDelivery => "fail-delivery",
            Self::MismatchSummary => "mismatch-summary",
        }
    }

    pub(super) fn from_local_input(input: &str) -> Result<Self, Fault> {
        match input {
            "allow" => Ok(Self::Allow),
            "reject" => Ok(Self::Reject),
            "expire" => Ok(Self::Expire),
            "revoke" => Ok(Self::Revoke),
            "fail-delivery" => Ok(Self::FailDelivery),
            "mismatch-summary" => Ok(Self::MismatchSummary),
            _ => Err(Fault::Setup),
        }
    }

    pub(super) fn allows(self) -> bool {
        self != Self::Reject
    }
}

fn fault(error: RegistryError) -> Fault {
    match error {
        RegistryError::Lifecycle(Error::UserRejected) => Fault::Rejected,
        RegistryError::Lifecycle(Error::Expired) => Fault::Expired,
        RegistryError::Lifecycle(Error::Revoked) => Fault::Revoked,
        RegistryError::Lifecycle(Error::AuthenticationFailed) => Fault::Authentication,
        _ => Fault::Authorization,
    }
}

pub(super) struct Gate {
    registry: Registry,
    permit: Option<Permit>,
    session: Option<Session>,
    id: [u8; 16],
    created: Instant,
}

impl Gate {
    pub(super) fn admit(context: &Context) -> Result<Self, Fault> {
        let now = Instant::now();
        let registry = Registry::new(now, Limits::default()).map_err(fault)?;
        registry
            .register(context.invitation_id, now, DEFAULT_TTL)
            .map_err(fault)?;
        Self::admit_registered(registry, context, now)
    }

    fn admit_registered(
        registry: Registry,
        context: &Context,
        now: Instant,
    ) -> Result<Self, Fault> {
        let permit = registry
            .admit(
                context.invitation_id,
                (context.receiver_id, context.attempt_id),
                now,
            )
            .map_err(fault)?;
        Ok(Self {
            registry,
            permit: Some(permit),
            session: None,
            id: context.invitation_id,
            created: now,
        })
    }

    pub(super) fn authenticated(&mut self) -> Result<(), Fault> {
        let permit = self.permit.take().ok_or(Fault::Authorization)?;
        self.session = Some(
            permit
                .finish(Instant::now(), Authentication::Verified)
                .map_err(fault)?,
        );
        Ok(())
    }

    pub(super) fn failed_authentication(&mut self) {
        let permit = self.permit.take().expect("admitted authentication");
        let result = permit.finish(Instant::now(), Authentication::Failed);
        assert!(matches!(
            result,
            Err(RegistryError::Lifecycle(
                Error::AuthenticationFailed | Error::Expired
            ))
        ));
    }

    pub(super) fn decision(&mut self, party: Party, allow: bool) -> Result<(), Fault> {
        let session = self.session.as_ref().ok_or(Fault::Authorization)?;
        self.registry
            .confirm(session, Instant::now(), party, allow)
            .map_err(fault)
    }

    pub(super) fn authorize(&mut self, policy: Policy) -> Result<(), Fault> {
        let session = self.session.as_ref().ok_or(Fault::Authorization)?;
        let now = if policy == Policy::Expire {
            self.created + DEFAULT_TTL
        } else {
            Instant::now()
        };
        if policy == Policy::Revoke {
            self.registry.revoke(self.id, now).map_err(fault)?;
        }
        self.registry.accept(session, now).map_err(fault)
    }

    pub(super) fn failed_delivery(&mut self) -> Result<(), Fault> {
        let session = self.session.as_ref().ok_or(Fault::Authorization)?;
        self.registry
            .fail_handoff(session, Instant::now())
            .map_err(fault)?;
        assert_eq!(
            self.registry.accept(session, Instant::now()),
            Err(RegistryError::Lifecycle(Error::Used))
        );
        Ok(())
    }
}

#[test]
fn authorization_requires_both_decisions_and_is_one_shot() {
    let mut gate = Gate::admit(&super::super::sample_context()).unwrap();
    assert_eq!(gate.authorize(Policy::Allow), Err(Fault::Authorization));
    gate.authenticated().unwrap();
    assert_eq!(
        gate.decision(Party::Receiver, true),
        Err(Fault::Authorization)
    );
    gate.decision(Party::Sender, true).unwrap();
    assert_eq!(gate.authorize(Policy::Allow), Err(Fault::Authorization));
    gate.decision(Party::Receiver, true).unwrap();
    gate.authorize(Policy::Allow).unwrap();
    assert_eq!(gate.authorize(Policy::Allow), Err(Fault::Authorization));
    gate.failed_delivery().unwrap();
    assert_eq!(gate.authorize(Policy::Allow), Err(Fault::Authorization));
}

// Real KSF calls in independently admitted worker threads share a registry.
// The barriers assert reservation pressure, not a measured process RSS cap.
#[test]
fn shared_registry_bounds_real_ksf_workers_before_execution() {
    use std::sync::Barrier;
    let now = Instant::now();
    let registry = Registry::new(now, Limits::default()).unwrap();
    let mut contexts = Vec::new();
    for n in 1..=3 {
        let mut context = super::super::sample_context();
        context.invitation_id = [n; 16];
        registry
            .register(context.invitation_id, now, DEFAULT_TTL)
            .unwrap();
        contexts.push(context);
    }
    let barrier = Barrier::new(3);
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for context in &contexts[..2] {
            let registry = registry.clone();
            let barrier = &barrier;
            workers.push(scope.spawn(move || {
                let admitted = Gate::admit_registered(registry, context, now);
                barrier.wait();
                // Do not panic before all workers have left the barriers.
                barrier.wait();
                let mut gate = admitted.unwrap();
                let scalar =
                    super::super::password_scalar(b"synthetic test words", context).unwrap();
                drop(scalar);
                gate.failed_authentication();
            }));
        }
        barrier.wait();
        let denied = Gate::admit_registered(registry.clone(), &contexts[2], now);
        barrier.wait();
        assert!(matches!(denied, Err(Fault::Authorization)));
        for worker in workers {
            worker.join().unwrap();
        }
    });
    let mut gate = Gate::admit_registered(registry, &contexts[2], Instant::now()).unwrap();
    let scalar = super::super::password_scalar(b"synthetic test words", &contexts[2]).unwrap();
    drop(scalar);
    gate.failed_authentication();
}
