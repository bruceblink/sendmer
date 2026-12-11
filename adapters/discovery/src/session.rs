//! One bounded multi-interface discovery session. No trust or auto-connect.

use crate::registry::{Registry, RegistryUpdate};
use crate::{
    AdapterError, Announcement, Candidate, Discovery, ReceiveOutcome, Rejection, SendOutcome,
    wall_ms,
};
use std::{net::Ipv4Addr, num::NonZeroU16, time::Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionOutcome {
    Idle,
    RateLimited,
    Rejected(Rejection),
    Observed(RegistryUpdate),
}

/// Exclusive group/port owner for at most four explicitly selected interfaces.
/// One receive queue/budget, one refresh schedule and one bounded registry.
/// There is no ingress-interface attribution or durable replay protection.
pub struct DiscoverySession {
    transport: Discovery,
    registry: Registry,
}

impl DiscoverySession {
    pub fn open(interfaces: &[Ipv4Addr], port: NonZeroU16) -> Result<Self, AdapterError> {
        Ok(Self {
            transport: Discovery::open_interfaces(interfaces, port)?,
            registry: Registry::default(),
        })
    }

    /// An explicit selected interface for each refresh; budgets are shared.
    pub fn request_refresh_on(
        &mut self,
        interface: Ipv4Addr,
        announcement: Announcement,
    ) -> Result<(), AdapterError> {
        self.transport.request_refresh_on(interface, announcement)
    }

    pub fn poll_send(&mut self) -> Result<SendOutcome, AdapterError> {
        self.transport.poll_send()
    }

    pub fn cancel_refresh(&mut self) {
        self.transport.cancel_refresh();
    }

    pub fn poll_receive(&mut self) -> Result<SessionOutcome, AdapterError> {
        self.registry.expire(Instant::now(), wall_ms()?);
        let result = match self.transport.poll_receive()? {
            ReceiveOutcome::Idle => SessionOutcome::Idle,
            ReceiveOutcome::RateLimited => SessionOutcome::RateLimited,
            ReceiveOutcome::Rejected(reason) => SessionOutcome::Rejected(reason),
            ReceiveOutcome::Candidate(candidate) => SessionOutcome::Observed(
                self.registry.observe(candidate, Instant::now(), wall_ms()?),
            ),
        };
        Ok(result)
    }

    /// Snapshot at access time, never a promise of current reachability.
    /// Expiration can retire records even without receiving any datagram.
    pub fn active_candidates(&mut self) -> Result<impl Iterator<Item = &Candidate>, AdapterError> {
        self.registry.expire(Instant::now(), wall_ms()?);
        Ok(self.registry.active())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_INTERFACES;

    #[test]
    fn invalid_interface_sets_fail_before_socket_creation() {
        let ip = Ipv4Addr::new(10, 0, 0, 1);
        let port = NonZeroU16::new(53319).unwrap();
        for interfaces in [
            vec![],
            vec![ip, ip],
            vec![ip; MAX_INTERFACES + 1],
            vec![ip, Ipv4Addr::LOCALHOST],
        ] {
            assert!(matches!(
                DiscoverySession::open(&interfaces, port),
                Err(AdapterError::InvalidInterface)
            ));
        }
    }
}
