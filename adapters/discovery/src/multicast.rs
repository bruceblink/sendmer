//! Linux-only, explicitly opened multicast transport. No worker, callback,
//! DNS, HTTP, PAKE, trust store or Core connection.

use crate::budget::{REFRESH_INTERVAL, ReceiveBudget, SEND_COUNT, SEND_INTERVAL};
use crate::{Announcement, DiscoveryError, MAX_ANNOUNCEMENT_BYTES};
use socket2::{Domain, Protocol, Socket, Type};
use std::{
    io,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    num::NonZeroU16,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

/// Candidate administratively scoped group; not a registered public service.
pub const MULTICAST_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 83, 77);
pub const MAX_INTERFACES: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdapterError {
    InvalidInterface,
    SocketOpen,
    SocketIo,
    Clock,
    InvalidAnnouncement(DiscoveryError),
    Busy,
    Cooldown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SendOutcome {
    Idle,
    Waiting,
    Sent { remaining: u8 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rejection {
    InvalidSource,
    SelfSource,
    Announcement(DiscoveryError),
}

/// A validated but unauthenticated observation, not a trusted endpoint.
pub struct Candidate {
    pub source: Ipv4Addr,
    pub announcement: Announcement,
}

pub enum ReceiveOutcome {
    Idle,
    RateLimited,
    Rejected(Rejection),
    Candidate(Candidate),
}

struct Refresh {
    interface_index: usize,
    announcement: Announcement,
    next: Instant,
    remaining: u8,
}

/// Explicit interface selection with one finite receive queue and shared
/// budgets per owner. Drop closes every socket and pending publication.
pub struct Discovery {
    interfaces: Vec<Ipv4Addr>,
    destination: SocketAddrV4,
    tx: Vec<UdpSocket>,
    rx: UdpSocket,
    receive_budget: ReceiveBudget,
    refresh: Option<Refresh>,
    last_refresh: Option<Instant>,
    last_sent: Option<Instant>,
}

pub fn wall_ms() -> Result<u64, AdapterError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| AdapterError::Clock)?
        .as_millis()
        .try_into()
        .map_err(|_| AdapterError::Clock)
}

pub(super) fn unicast(ip: Ipv4Addr) -> bool {
    let first = ip.octets()[0];
    first != 0 && first != 127 && first < 224
}

fn open_tx(interface: Ipv4Addr) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.bind(&SocketAddrV4::new(interface, 0).into())?;
    socket.set_multicast_if_v4(&interface)?;
    socket.set_multicast_ttl_v4(1)?;
    socket.set_multicast_loop_v4(false)?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

fn open_rx(interfaces: &[Ipv4Addr], port: NonZeroU16) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    // Exclusive group-address binding rejects ordinary unicast to the port.
    // Linux's default IP_MULTICAST_ALL would accept unrelated memberships.
    socket.set_multicast_all_v4(false)?;
    socket.set_recv_buffer_size(64 * MAX_ANNOUNCEMENT_BYTES)?;
    socket.bind(&SocketAddrV4::new(MULTICAST_GROUP, port.get()).into())?;
    for interface in interfaces {
        socket.join_multicast_v4(&MULTICAST_GROUP, interface)?;
    }
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

impl Discovery {
    /// No wildcard/default interface selection or implicit port fallback.
    pub fn open(interface: Ipv4Addr, port: NonZeroU16) -> Result<Self, AdapterError> {
        Self::open_interfaces(&[interface], port)
    }

    // The session owner is the only public multi-interface entry.
    pub(super) fn open_interfaces(
        interfaces: &[Ipv4Addr],
        port: NonZeroU16,
    ) -> Result<Self, AdapterError> {
        if interfaces.is_empty()
            || interfaces.len() > MAX_INTERFACES
            || interfaces
                .iter()
                .enumerate()
                .any(|(index, ip)| !unicast(*ip) || interfaces[..index].contains(ip))
        {
            return Err(AdapterError::InvalidInterface);
        }
        let tx = interfaces
            .iter()
            .copied()
            .map(open_tx)
            .collect::<io::Result<Vec<_>>>()
            .map_err(|_| AdapterError::SocketOpen)?;
        let rx = open_rx(interfaces, port).map_err(|_| AdapterError::SocketOpen)?;
        Ok(Self {
            interfaces: interfaces.to_vec(),
            destination: SocketAddrV4::new(MULTICAST_GROUP, port.get()),
            tx,
            rx,
            receive_budget: ReceiveBudget::new(Instant::now()),
            refresh: None,
            last_refresh: None,
            last_sent: None,
        })
    }

    /// Explicit request only. Neither open nor request sends a packet.
    pub fn request_refresh(&mut self, announcement: Announcement) -> Result<(), AdapterError> {
        if self.interfaces.len() != 1 {
            return Err(AdapterError::InvalidInterface);
        }
        self.request_refresh_on(self.interfaces[0], announcement)
    }

    pub(super) fn request_refresh_on(
        &mut self,
        interface: Ipv4Addr,
        announcement: Announcement,
    ) -> Result<(), AdapterError> {
        let interface_index = self
            .interfaces
            .iter()
            .position(|ip| *ip == interface)
            .ok_or(AdapterError::InvalidInterface)?;
        let now = Instant::now();
        if self.refresh.is_some() {
            return Err(AdapterError::Busy);
        }
        if self
            .last_refresh
            .is_some_and(|previous| now.duration_since(previous) < REFRESH_INTERVAL)
        {
            return Err(AdapterError::Cooldown);
        }
        announcement
            .encode(wall_ms()?)
            .map_err(AdapterError::InvalidAnnouncement)?;
        self.last_refresh = Some(now);
        self.refresh = Some(Refresh {
            interface_index,
            announcement,
            next: self
                .last_sent
                .map_or(now, |last| now.max(last + SEND_INTERVAL)),
            remaining: SEND_COUNT,
        });
        Ok(())
    }

    /// At most one send per poll, separated by at least one second.
    /// No retry or catch-up burst after an error or delayed poll.
    pub fn poll_send(&mut self) -> Result<SendOutcome, AdapterError> {
        let Some(mut refresh) = self.refresh.take() else {
            return Ok(SendOutcome::Idle);
        };
        if Instant::now() < refresh.next {
            self.refresh = Some(refresh);
            return Ok(SendOutcome::Waiting);
        }
        let bytes = refresh
            .announcement
            .encode(wall_ms()?)
            .map_err(AdapterError::InvalidAnnouncement)?;
        let sent = self.tx[refresh.interface_index]
            .send_to(&bytes, self.destination)
            .map_err(|_| AdapterError::SocketIo)?;
        if sent != bytes.len() {
            return Err(AdapterError::SocketIo);
        }
        let sent_at = Instant::now();
        self.last_sent = Some(sent_at);
        refresh.remaining -= 1;
        let remaining = refresh.remaining;
        if remaining != 0 {
            refresh.next = sent_at + SEND_INTERVAL;
            self.refresh = Some(refresh);
        }
        Ok(SendOutcome::Sent { remaining })
    }

    /// Cancels pending packets without resetting the refresh cooldown.
    pub fn cancel_refresh(&mut self) {
        self.refresh = None;
    }

    /// At most one datagram per call. Consume credit for rejected packets
    /// too. At zero credit leave data in the finite kernel queue.
    pub fn poll_receive(&mut self) -> Result<ReceiveOutcome, AdapterError> {
        if !self.receive_budget.ready(Instant::now()) {
            return Ok(ReceiveOutcome::RateLimited);
        }
        let mut bytes = [0_u8; MAX_ANNOUNCEMENT_BYTES + 1];
        let (len, source) = match self.rx.recv_from(&mut bytes) {
            Ok(result) => result,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                return Ok(ReceiveOutcome::Idle);
            }
            Err(_) => return Err(AdapterError::SocketIo),
        };
        self.receive_budget.consume();
        let SocketAddr::V4(source) = source else {
            return Ok(ReceiveOutcome::Rejected(Rejection::InvalidSource));
        };
        if !unicast(*source.ip()) || source.port() == 0 {
            return Ok(ReceiveOutcome::Rejected(Rejection::InvalidSource));
        }
        if self.interfaces.contains(source.ip()) {
            return Ok(ReceiveOutcome::Rejected(Rejection::SelfSource));
        }
        match Announcement::decode(&bytes[..len], wall_ms()?) {
            Ok(announcement) => Ok(ReceiveOutcome::Candidate(Candidate {
                source: *source.ip(),
                announcement,
            })),
            Err(error) => Ok(ReceiveOutcome::Rejected(Rejection::Announcement(error))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_interface_does_not_open_sockets() {
        let port = NonZeroU16::new(53319).unwrap();
        for ip in [
            Ipv4Addr::UNSPECIFIED,
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::BROADCAST,
            MULTICAST_GROUP,
            Ipv4Addr::new(0, 1, 2, 3),
            Ipv4Addr::new(240, 1, 2, 3),
        ] {
            assert!(matches!(
                Discovery::open(ip, port),
                Err(AdapterError::InvalidInterface)
            ));
        }
    }
}
