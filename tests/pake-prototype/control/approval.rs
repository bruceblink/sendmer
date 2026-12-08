//! Bind the existing lifecycle contract to the actual test peer context.
//! Trusted local policy inputs stand in for user actions. Network messages
//! cannot select a local policy or advance the sender's monotonic clock.
use super::super::Context;
use super::wire::Fault;
use crate::lifecycle::{Attempt, Authentication, DEFAULT_TTL, Error, Invitation, Party};
use std::time::Instant;

type Peer = ([u8; 32], [u8; 16]);
type Session = Attempt<[u8; 16], Peer>;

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

fn fault(error: Error) -> Fault {
    match error {
        Error::UserRejected => Fault::Rejected,
        Error::Expired => Fault::Expired,
        Error::Revoked => Fault::Revoked,
        Error::AuthenticationFailed => Fault::Authentication,
        _ => Fault::Authorization,
    }
}

pub(super) struct Gate {
    invitation: Invitation<[u8; 16], Peer>,
    session: Session,
    created: Instant,
}

impl Gate {
    pub(super) fn admit(context: &Context) -> Result<Self, Fault> {
        let now = Instant::now();
        let mut invitation =
            Invitation::new(context.invitation_id, now, DEFAULT_TTL).map_err(fault)?;
        invitation.publish(now).map_err(fault)?;
        let session = invitation
            .begin_auth(now, (context.receiver_id, context.attempt_id))
            .map_err(fault)?;
        Ok(Self {
            invitation,
            session,
            created: now,
        })
    }

    pub(super) fn authenticated(&mut self) -> Result<(), Fault> {
        self.invitation
            .finish_auth(Instant::now(), self.session, Authentication::Verified)
            .map_err(fault)
    }

    pub(super) fn failed_authentication(&mut self) {
        // Settle an admitted attempt before returning its original wire error.
        // The expected failure is not an authorization to issue another invite.
        let result =
            self.invitation
                .finish_auth(Instant::now(), self.session, Authentication::Failed);
        assert!(matches!(
            result,
            Err(Error::AuthenticationFailed | Error::Expired)
        ));
    }

    pub(super) fn decision(&mut self, party: Party, allow: bool) -> Result<(), Fault> {
        self.invitation
            .confirm(Instant::now(), self.session, party, allow)
            .map_err(fault)
    }

    pub(super) fn authorize(&mut self, policy: Policy) -> Result<(), Fault> {
        // Expire is a deterministic local-clock fixture, not a wall clock
        // supplied by the peer. No sleep or production TTL change is needed.
        let now = if policy == Policy::Expire {
            self.created + DEFAULT_TTL
        } else {
            Instant::now()
        };
        if policy == Policy::Revoke {
            self.invitation.revoke(now).map_err(fault)?;
        }
        self.invitation.accept(now, self.session).map_err(fault)
    }

    pub(super) fn failed_delivery(&mut self) -> Result<(), Fault> {
        self.invitation
            .fail_handoff(Instant::now(), self.session)
            .map_err(fault)?;
        // A delivery attempt permanently consumed this invitation, including
        // a failure before any complete frame reaches the other process.
        assert_eq!(
            self.invitation.accept(Instant::now(), self.session),
            Err(Error::Used)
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
