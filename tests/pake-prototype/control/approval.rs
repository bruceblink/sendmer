//! Bind the existing lifecycle contract to the actual test peer context.
//! Trusted local policy inputs stand in for user actions. Network messages
//! cannot select a local policy or advance the sender's monotonic clock.
use super::super::Context;
use super::wire::Fault;
use crate::lifecycle::{
    Authentication, DEFAULT_TTL, Error, Party,
    registry::{Error as RegistryError, Permit, Registry, Session},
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
    // Ownership of an accepted handoff obligation, not a second authority
    // for invitation state. The Registry still decides every transition.
    pending_settlement: bool,
    id: [u8; 16],
    created: Instant,
}

impl Gate {
    // The sender owner registers invitations and supplies the shared registry.
    // Admission must never create a registry or publish a new invitation.
    pub(super) fn admit(
        registry: &Registry,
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
            registry: registry.clone(),
            permit: Some(permit),
            session: None,
            pending_settlement: false,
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

    pub(super) fn failed_authentication(&mut self) -> Result<(), Fault> {
        let permit = self.permit.take().ok_or(Fault::Authorization)?;
        match permit.finish(Instant::now(), Authentication::Failed) {
            Err(RegistryError::Lifecycle(Error::AuthenticationFailed | Error::Expired)) => Ok(()),
            Err(error) => Err(fault(error)),
            Ok(_) => Err(Fault::Authorization),
        }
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
        self.registry.accept(session, now).map_err(fault)?;
        self.pending_settlement = true;
        Ok(())
    }

    // Only the locally selected recovery fixture invokes this after
    // authenticating the request on the original control exchange.
    pub(super) fn grant_resume(&self) -> Result<(), Fault> {
        if !self.pending_settlement {
            return Err(Fault::Authorization);
        }
        let session = self.session.as_ref().ok_or(Fault::Authorization)?;
        self.registry
            .grant_resume(session, Instant::now())
            .map_err(fault)
    }

    // Called only after the existing receipt signature has verified. Receipt
    // verification is not evidence of a retryable remote Core error.
    pub(super) fn completed_delivery(&mut self) -> Result<(), Fault> {
        self.settle(true)
    }

    pub(super) fn failed_delivery(&mut self) -> Result<(), Fault> {
        self.settle(false)
    }

    fn settle(&mut self, completed: bool) -> Result<(), Fault> {
        if !self.pending_settlement {
            return Err(Fault::Authorization);
        }
        let session = self.session.as_ref().ok_or(Fault::Authorization)?;
        let result = if completed {
            self.registry.complete_delivery(session, Instant::now())
        } else {
            self.registry.fail_handoff(session, Instant::now())
        };
        if result.is_ok() {
            self.pending_settlement = false;
        }
        // A revoked, expired, removed or replacement generation stays
        // fail-closed. Never convert a failed transition into success.
        result.map_err(fault)
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        if self.pending_settlement {
            // If a worker unwinds or exits before settlement, never leave
            // an accepted active record without its original owner.
            // Generation and terminal checks remain in the Registry.
            let _ = self.failed_delivery();
        }
    }
}

#[test]
fn authorization_requires_both_decisions_and_is_one_shot() {
    use crate::lifecycle::registry::Limits;
    let now = Instant::now();
    let context = super::super::sample_context();
    let registry = Registry::new(now, Limits::default()).unwrap();
    registry
        .register(context.invitation_id, now, DEFAULT_TTL)
        .unwrap();
    let mut gate = Gate::admit(&registry, &context, now).unwrap();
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
    assert!(matches!(
        Gate::admit(&registry, &context, Instant::now()),
        Err(Fault::Authorization)
    ));
}

#[test]
fn gate_requires_registration_and_preserves_revocation() {
    use crate::lifecycle::registry::Limits;
    let now = Instant::now();
    let context = super::super::sample_context();
    let registry = Registry::new(now, Limits::default()).unwrap();
    assert!(matches!(
        Gate::admit(&registry, &context, now),
        Err(Fault::Authorization)
    ));
    registry
        .register(context.invitation_id, now, DEFAULT_TTL)
        .unwrap();
    let mut gate = Gate::admit(&registry, &context, now).unwrap();
    assert!(matches!(
        Gate::admit(&registry, &context, now),
        Err(Fault::Authorization)
    ));
    registry.revoke(context.invitation_id, now).unwrap();
    assert_eq!(gate.failed_authentication(), Err(Fault::Revoked));
    assert!(matches!(
        Gate::admit(&registry, &context, Instant::now()),
        Err(Fault::Revoked)
    ));
}

// Real KSF calls in independently admitted worker threads share a registry.
// The barriers assert reservation pressure, not a measured process RSS cap.
#[test]
fn shared_registry_bounds_real_ksf_workers_before_execution() {
    use crate::lifecycle::registry::Limits;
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
                let admitted = Gate::admit(&registry, context, now);
                barrier.wait();
                // Do not panic before all workers have left the barriers.
                barrier.wait();
                let mut gate = admitted.unwrap();
                let scalar =
                    super::super::password_scalar(b"synthetic test words", context).unwrap();
                drop(scalar);
                gate.failed_authentication().unwrap();
            }));
        }
        barrier.wait();
        let denied = Gate::admit(&registry, &contexts[2], now);
        barrier.wait();
        assert!(matches!(denied, Err(Fault::Authorization)));
        for worker in workers {
            worker.join().unwrap();
        }
    });
    let mut gate = Gate::admit(&registry, &contexts[2], Instant::now()).unwrap();
    let scalar = super::super::password_scalar(b"synthetic test words", &contexts[2]).unwrap();
    drop(scalar);
    gate.failed_authentication().unwrap();
}

// All test inputs are local; the actual SMI3 adapter calls completion only
// after a signed receipt. Check the authoritative Registry state directly.
fn accepted_gate(registry: &Registry, context: &Context, now: Instant) -> Gate {
    registry
        .register(context.invitation_id, now, DEFAULT_TTL)
        .unwrap();
    let mut gate = Gate::admit(registry, context, now).unwrap();
    assert_eq!(gate.completed_delivery(), Err(Fault::Authorization));
    gate.authenticated().unwrap();
    gate.decision(Party::Sender, true).unwrap();
    gate.decision(Party::Receiver, true).unwrap();
    gate.authorize(Policy::Allow).unwrap();
    gate
}

#[test]
fn completed_receipt_settles_used_once() {
    use crate::lifecycle::registry::Limits;
    let now = Instant::now();
    let context = super::super::sample_context();
    let registry = Registry::new(now, Limits::default()).unwrap();
    let mut gate = accepted_gate(&registry, &context, now);
    assert_eq!(gate.completed_delivery(), Ok(()));
    assert_eq!(gate.completed_delivery(), Err(Fault::Authorization));
    assert_eq!(gate.failed_delivery(), Err(Fault::Authorization));
    assert_eq!(
        registry.revoke(context.invitation_id, Instant::now()),
        Err(RegistryError::Lifecycle(Error::Used))
    );
    assert!(matches!(
        Gate::admit(&registry, &context, Instant::now()),
        Err(Fault::Authorization)
    ));
}

#[test]
fn abandoned_accepted_gate_consumes_handoff() {
    use crate::lifecycle::registry::Limits;
    let now = Instant::now();
    let context = super::super::sample_context();
    let registry = Registry::new(now, Limits::default()).unwrap();
    drop(accepted_gate(&registry, &context, now));
    assert_eq!(
        registry.revoke(context.invitation_id, Instant::now()),
        Err(RegistryError::Lifecycle(Error::Used))
    );
    assert!(matches!(
        Gate::admit(&registry, &context, Instant::now()),
        Err(Fault::Authorization)
    ));
}

#[test]
fn late_receipt_cannot_resurrect_revoked_or_expired_invitation() {
    use crate::lifecycle::registry::Limits;
    for expires in [false, true] {
        let now = Instant::now();
        let context = super::super::sample_context();
        let registry = Registry::new(now, Limits::default()).unwrap();
        let mut gate = accepted_gate(&registry, &context, now);
        let expected = if expires {
            // Advance only this isolated Registry's trusted clock.
            assert_eq!(
                registry.revoke(context.invitation_id, now + DEFAULT_TTL),
                Err(RegistryError::Lifecycle(Error::Expired))
            );
            Fault::Expired
        } else {
            registry
                .revoke(context.invitation_id, Instant::now())
                .unwrap();
            Fault::Revoked
        };
        assert_eq!(gate.completed_delivery(), Err(expected));
        drop(gate);
        assert!(matches!(Gate::admit(&registry, &context, Instant::now()),
            Err(error) if error == expected));
    }
}

// Opt-in resource characterization; never part of normal PAKE CI timing.
mod resource_probe;
