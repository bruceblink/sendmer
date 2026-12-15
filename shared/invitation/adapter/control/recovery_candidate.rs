//! Test-only adapter to the actual connection/KSF budget and bounded Wire.
//! Not a production listener or Registry admission path.
use super::*;
use crate::invitation::{MAX_TICKET_PAYLOAD, TAG_BYTES};

#[cfg(feature = "invitation")]
pub use super::prepare::recovery_candidate::CandidateWorker;

const MIN_ENVELOPE: usize = 12 + 1 + TAG_BYTES;
const MAX_ENVELOPE: usize = 12 + MAX_TICKET_PAYLOAD + TAG_BYTES;

#[derive(Default)]
pub struct CandidateOwner {
    budget: Budget,
    revoked: Arc<AtomicBool>,
}

impl CandidateOwner {
    pub fn wire(
        &self,
        socket: TcpStream,
        started: Instant,
        deadline: Instant,
    ) -> Result<CandidateWire<'_>, ControlError> {
        let lease = self.budget.acquire(Resource::Connection)?;
        Wire::new(
            socket,
            &self.budget,
            Some(&self.revoked),
            lease,
            deadline,
            started,
        )
        .map(CandidateWire)
    }

    pub fn ksf(&self) -> Result<impl Drop + '_, ControlError> {
        self.budget.acquire(Resource::Ksf)
    }

    pub fn usage(&self) -> (usize, usize) {
        self.budget.usage()
    }

    #[cfg(feature = "invitation")]
    pub fn shares(&self) -> usize {
        self.budget.shares()
    }

    #[cfg(feature = "invitation")]
    pub fn share(&self) -> Result<impl Drop + '_, ControlError> {
        self.budget.acquire(Resource::Share)
    }

    pub fn close(&self) {
        self.budget.close();
    }

    pub fn revoke(&self) {
        self.revoked.store(true, Ordering::Release);
    }
}

pub struct CandidateWire<'a>(Wire<'a>);

impl CandidateWire<'_> {
    pub fn check(&self) -> Result<(), ControlError> {
        self.0.check()
    }

    pub fn boundary(&self) -> Result<(), ControlError> {
        self.0.boundary()
    }

    pub fn authenticated(&mut self) -> Result<(), ControlError> {
        self.0.authenticated()
    }

    pub fn tighten(&mut self, deadline: Instant) {
        self.0.tighten(deadline);
    }

    pub fn read_fixed<const N: usize>(
        &mut self,
        expected: [u8; 9],
    ) -> Result<[u8; N], ControlError> {
        if &expected[..4] != b"SMI4" || expected[5..] != (N as u32).to_be_bytes() {
            return Err(ControlError::Frame);
        }
        let mut header = [0; 9];
        self.0.candidate_read(&mut header)?;
        if header != expected {
            return Err(ControlError::Frame);
        }
        let mut body = [0; N];
        self.0.candidate_read(&mut body)?;
        Ok(body)
    }

    pub fn write_fixed(&mut self, header: [u8; 9], body: &[u8]) -> Result<(), ControlError> {
        if &header[..4] != b"SMI4" || header[5..] != (body.len() as u32).to_be_bytes() {
            return Err(ControlError::Frame);
        }
        self.0.candidate_write(&header)?;
        self.0.candidate_write(body)
    }

    pub fn read_envelope(&mut self) -> Result<Vec<u8>, ControlError> {
        let mut header = [0; 9];
        self.0.candidate_read(&mut header)?;
        let len = u32::from_be_bytes(header[5..].try_into().expect("fixed length")) as usize;
        if &header[..5] != b"SMI4\x06" || !(MIN_ENVELOPE..=MAX_ENVELOPE).contains(&len) {
            return Err(ControlError::Frame);
        }
        let mut body = vec![0; len];
        self.0.candidate_read(&mut body)?;
        Ok(body)
    }

    pub fn write_envelope(&mut self, body: &[u8]) -> Result<(), ControlError> {
        if !(MIN_ENVELOPE..=MAX_ENVELOPE).contains(&body.len()) {
            return Err(ControlError::Frame);
        }
        let mut header = [0; 9];
        header[..5].copy_from_slice(b"SMI4\x06");
        header[5..].copy_from_slice(&(body.len() as u32).to_be_bytes());
        self.0.candidate_write(&header)?;
        self.0.candidate_write(body)
    }

    // Only negative test peers may use this to send malformed/truncated
    // headers. Still uses the actual bounded I/O and original lease.
    pub fn write_raw(&mut self, bytes: &[u8]) -> Result<(), ControlError> {
        self.0.candidate_write(bytes)
    }
}

#[cfg(feature = "invitation")]
impl<'a> CandidateWire<'a> {
    pub fn prepare_worker(
        &self,
        path: std::path::PathBuf,
        options: sendmer::SendOptions,
        events: sendmer::AppHandle,
        check_registry: impl Fn() -> Result<(), ControlError>,
    ) -> Result<(CandidateWorker<'a>, DirectorySummary), ControlError> {
        CandidateWorker::start(&self.0, path, options, events, check_registry)
    }

    pub fn issue_worker_ticket(
        &self,
        worker: &CandidateWorker<'a>,
    ) -> Result<zeroize::Zeroizing<Vec<u8>>, ControlError> {
        worker.issue(&self.0)
    }

    pub fn await_worker_slot(&self, worker: &CandidateWorker<'a>) -> Result<(), ControlError> {
        worker.await_slot(&self.0)
    }
}
