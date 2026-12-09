//! Bounded candidate control framing for the isolated loopback fixture.
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};
use tokio::sync::watch;

const CANCEL_POLL: Duration = Duration::from_millis(100);

pub(super) const HEADER_BYTES: usize = 9;
pub(super) const MAX_BODY: usize = 12 + super::super::MAX_TICKET_PAYLOAD + 16;
const MAGIC: &[u8; 4] = b"SMI3";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Fault {
    Setup,
    Closed,
    Timeout,
    Io,
    Frame,
    Identity,
    Authentication,
    Payload,
    Rejected,
    Expired,
    Revoked,
    Authorization,
    Delivery,
    Cancelled,
    Evidence,
    Core,
}

impl Fault {
    fn io(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Self::Timeout,
            io::ErrorKind::UnexpectedEof
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::NotConnected => Self::Closed,
            _ => {
                // Retain the unknown I/O classification, but record bounded
                // platform diagnostics without an address or frame content.
                eprintln!(
                    "pake_live_core_evidence wire_io_error kind={:?} os={:?}",
                    error.kind(),
                    error.raw_os_error()
                );
                Self::Io
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub(super) enum Kind {
    ReceiverShare = 1,
    SenderShare = 2,
    ReceiverMac = 3,
    SenderMac = 4,
    Ready = 5,
    Envelope = 6,
    SenderApproval = 7,
    ReceiverApproval = 8,
    Summary = 9,
    Receipt = 10,
    ResumeRequest = 11,
    ResumeGrant = 12,
}

impl Kind {
    fn valid_length(self, len: usize) -> bool {
        match self {
            Self::ReceiverShare | Self::SenderShare => len == 65 + 64,
            Self::ReceiverMac | Self::SenderMac => len == 32,
            Self::Ready | Self::Receipt | Self::ResumeRequest | Self::ResumeGrant => len == 64,
            Self::Summary => (29..=12 + super::super::MAX_SUMMARY_PAYLOAD + 16).contains(&len),
            Self::SenderApproval | Self::ReceiverApproval => len == 65,
            Self::Envelope => (12 + 16 + 1..=MAX_BODY).contains(&len),
        }
    }
}

pub(super) fn header(kind: Kind, len: u32) -> [u8; HEADER_BYTES] {
    let mut value = [0; HEADER_BYTES];
    value[..4].copy_from_slice(MAGIC);
    value[4] = kind as u8;
    value[5..].copy_from_slice(&len.to_be_bytes());
    value
}

fn validate_header(expected: Kind, value: &[u8; HEADER_BYTES]) -> Result<usize, Fault> {
    if &value[..4] != MAGIC || value[4] != expected as u8 {
        return Err(Fault::Frame);
    }
    let len = u32::from_be_bytes(value[5..].try_into().unwrap()) as usize;
    if !expected.valid_length(len) {
        return Err(Fault::Frame);
    }
    Ok(len)
}

pub(super) struct Wire {
    socket: TcpStream,
    deadline: Instant,
    stop: Option<watch::Receiver<bool>>,
}

impl Wire {
    pub(super) fn new(socket: TcpStream, deadline: Instant) -> Result<Self, Fault> {
        socket.set_nodelay(true).map_err(Fault::io)?;
        Ok(Self {
            socket,
            deadline,
            stop: None,
        })
    }

    pub(super) fn with_stop(mut self, stop: watch::Receiver<bool>) -> Self {
        self.stop = Some(stop);
        self
    }

    pub(super) fn stop_signal(&self) -> Result<watch::Receiver<bool>, Fault> {
        self.stop.clone().ok_or(Fault::Setup)
    }

    fn check_stop(&self) -> Result<(), Fault> {
        if self.stop.as_ref().is_some_and(|stop| *stop.borrow()) {
            Err(Fault::Closed)
        } else {
            Ok(())
        }
    }

    pub(super) fn deadline(&self) -> Instant {
        self.deadline
    }

    pub(super) fn tighten_deadline(&mut self, deadline: Instant) {
        self.deadline = self.deadline.min(deadline);
    }

    // A local retry boundary, not an authenticated assertion of remote
    // Registry state. EOF or unexpected bytes fail closed. WouldBlock
    // only means the existing control socket has no queued input.
    pub(super) fn resume_boundary(&self) -> Result<(), Fault> {
        self.remaining()?;
        self.socket.set_nonblocking(true).map_err(Fault::io)?;
        let observed = self.socket.peek(&mut [0u8; 1]);
        self.socket.set_nonblocking(false).map_err(Fault::io)?;
        match observed {
            Ok(0) => Err(Fault::Closed),
            Ok(_) => Err(Fault::Frame),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),
            Err(error) => Err(Fault::io(error)),
        }
    }

    fn remaining(&self) -> Result<Duration, Fault> {
        self.check_stop()?;
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(Fault::Timeout)
        } else {
            Ok(left)
        }
    }

    fn io_wait(&self) -> Result<Duration, Fault> {
        let left = self.remaining()?;
        // Owner-managed I/O must not depend on shutdown waking a cloned
        // socket's blocking call on a particular operating system.
        Ok(if self.stop.is_some() {
            left.min(CANCEL_POLL)
        } else {
            left
        })
    }

    fn retry_io(&self, error: &io::Error) -> bool {
        error.kind() == io::ErrorKind::Interrupted
            || (self.stop.is_some()
                && matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ))
    }

    fn read_exact(&mut self, mut bytes: &mut [u8]) -> Result<(), Fault> {
        while !bytes.is_empty() {
            // Recompute the remaining time for every partial read: a trickle
            // of bytes cannot renew the absolute exchange deadline.
            self.socket
                .set_read_timeout(Some(self.io_wait()?))
                .map_err(Fault::io)?;
            match self.socket.read(bytes) {
                Ok(0) => return Err(Fault::Closed),
                Ok(count) => bytes = &mut bytes[count..],
                Err(error) if self.retry_io(&error) => continue,
                Err(error) => return Err(Fault::io(error)),
            }
        }
        self.check_stop()
    }

    // Used by the fault-injection relay to exercise actual malformed frames.
    pub(super) fn wire_bytes(&mut self, mut bytes: &[u8]) -> Result<(), Fault> {
        while !bytes.is_empty() {
            self.socket
                .set_write_timeout(Some(self.io_wait()?))
                .map_err(Fault::io)?;
            match self.socket.write(bytes) {
                Ok(0) => return Err(Fault::Closed),
                Ok(count) => bytes = &bytes[count..],
                Err(error) if self.retry_io(&error) => continue,
                Err(error) => return Err(Fault::io(error)),
            }
        }
        self.check_stop()
    }

    pub(super) fn read(&mut self, kind: Kind) -> Result<Vec<u8>, Fault> {
        let mut wire_bytes = [0; HEADER_BYTES];
        self.read_exact(&mut wire_bytes)?;
        // Validate message order and size before allocating the body.
        let len = validate_header(kind, &wire_bytes)?;
        let mut body = vec![0; len];
        self.read_exact(&mut body)?;
        Ok(body)
    }

    pub(super) fn write(&mut self, kind: Kind, body: &[u8]) -> Result<(), Fault> {
        if !kind.valid_length(body.len()) {
            return Err(Fault::Frame);
        }
        self.wire_bytes(&header(kind, body.len() as u32))?;
        self.wire_bytes(body)
    }

    pub(super) fn finish_write(&mut self) -> Result<(), Fault> {
        self.socket.shutdown(Shutdown::Write).map_err(Fault::io)
    }

    pub(super) fn expect_closed(&mut self) -> Result<(), Fault> {
        let mut extra = [0; 1];
        match self.read_exact(&mut extra) {
            Err(Fault::Closed) => Ok(()),
            Ok(()) => Err(Fault::Frame),
            Err(error) => Err(error),
        }
    }
}

#[test]
fn frame_header_rejects_version_order_and_size_before_allocation() {
    assert_eq!(
        validate_header(Kind::ReceiverShare, &header(Kind::ReceiverShare, 129)),
        Ok(129)
    );
    for size in [0, 128, 130, u32::MAX] {
        assert_eq!(
            validate_header(Kind::ReceiverShare, &header(Kind::ReceiverShare, size)),
            Err(Fault::Frame)
        );
    }
    assert_eq!(
        validate_header(Kind::ReceiverShare, &header(Kind::ReceiverMac, 32)),
        Err(Fault::Frame)
    );
    let mut old = header(Kind::ReceiverShare, 129);
    old[3] = b'2';
    assert_eq!(
        validate_header(Kind::ReceiverShare, &old),
        Err(Fault::Frame)
    );
    for size in [28, MAX_BODY as u32 + 1, u32::MAX] {
        assert_eq!(
            validate_header(Kind::Envelope, &header(Kind::Envelope, size)),
            Err(Fault::Frame)
        );
    }
    for size in [29, MAX_BODY as u32] {
        assert_eq!(
            validate_header(Kind::Envelope, &header(Kind::Envelope, size)),
            Ok(size as usize)
        );
    }
}

#[test]
fn absolute_deadline_is_not_extended_by_buffered_bytes() {
    use std::net::{Ipv4Addr, TcpListener};
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, _) = listener.accept().unwrap();
    client.write_all(&header(Kind::ReceiverMac, 32)).unwrap();
    let mut expired = Wire::new(server, Instant::now()).unwrap();
    assert!(matches!(
        expired.read(Kind::ReceiverMac),
        Err(Fault::Timeout)
    ));
}

#[test]
fn owner_stop_interrupts_control_read_without_socket_shutdown() {
    use std::net::{Ipv4Addr, TcpListener};
    use std::thread;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, _) = listener.accept().unwrap();
    let (stop, signal) = watch::channel(false);
    let mut wire = Wire::new(server, Instant::now() + Duration::from_secs(5))
        .unwrap()
        .with_stop(signal);
    thread::scope(|scope| {
        let worker = scope.spawn(move || wire.read(Kind::ReceiverMac));
        // Keep both sockets open; only the watch request can interrupt the read.
        thread::sleep(Duration::from_millis(150));
        let start = Instant::now();
        stop.send_replace(true);
        assert_eq!(worker.join().unwrap(), Err(Fault::Closed));
        assert!(start.elapsed() < Duration::from_secs(3));
    });
    drop(client);
}

#[test]
fn resume_frame_order_and_length_are_checked() {
    for kind in [Kind::ResumeRequest, Kind::ResumeGrant] {
        assert_eq!(validate_header(kind, &header(kind, 64)), Ok(64));
        for len in [0, 63, 65, u32::MAX] {
            assert_eq!(validate_header(kind, &header(kind, len)), Err(Fault::Frame));
        }
    }
    assert_eq!(
        validate_header(Kind::ResumeGrant, &header(Kind::ResumeRequest, 64)),
        Err(Fault::Frame)
    );
    assert_eq!(
        validate_header(Kind::Receipt, &header(Kind::ResumeGrant, 64)),
        Err(Fault::Frame)
    );
}
