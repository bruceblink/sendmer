//! Isolated owner of admitted sender sockets and worker lifetimes.
//! Trusted fixture bootstrap supplies contexts and keys; no wire routing.
use super::{Context, Fault, Gate, Policy, Wire, live, sender_protocol};
use crate::lifecycle::{
    DEFAULT_TTL,
    registry::{Limits, Registry},
};
use ed25519_dalek::SigningKey;
use std::net::{Shutdown, TcpStream};
use std::thread::{self, JoinHandle};
use std::time::Instant;
use tokio::sync::watch;

// Candidate, not a frozen production connection limit.
pub(super) const MAX_CONNECTIONS: usize = 4;

pub(super) struct SenderJob {
    pub(super) context: Context,
    pub(super) key: SigningKey,
    pub(super) password: &'static [u8],
    pub(super) policy: Policy,
    pub(super) config: Option<live::Config>,
}

struct Worker {
    invitation_id: [u8; 16],
    cancel: TcpStream,
    stop: watch::Sender<bool>,
    handle: JoinHandle<Result<(), Fault>>,
}

impl Worker {
    fn join(self) -> Result<(), Fault> {
        let Self {
            cancel,
            stop,
            handle,
            ..
        } = self;
        let result = handle.join().unwrap_or(Err(Fault::Core));
        drop(cancel);
        drop(stop);
        result
    }
}

pub(super) struct SenderOwner {
    registry: Registry,
    workers: Vec<Worker>,
    limit: usize,
    closed: bool,
}

impl SenderOwner {
    pub(super) fn new(limit: usize) -> Result<Self, Fault> {
        if limit == 0 || limit > MAX_CONNECTIONS {
            return Err(Fault::Setup);
        }
        let registry =
            Registry::new(Instant::now(), Limits::default()).map_err(|_| Fault::Setup)?;
        Ok(Self {
            registry,
            workers: Vec::with_capacity(limit),
            limit,
            closed: false,
        })
    }

    // Only trusted local bootstrap may publish an invitation.
    pub(super) fn register(&self, context: &Context) -> Result<(), Fault> {
        // An expired record may be reaped by the Registry, but a still-owned
        // worker must not share its routing ID with a replacement generation.
        if self
            .workers
            .iter()
            .any(|worker| worker.invitation_id == context.invitation_id)
        {
            return Err(Fault::Authorization);
        }
        self.registry
            .register(context.invitation_id, Instant::now(), DEFAULT_TTL)
            .map_err(|_| Fault::Authorization)
    }

    pub(super) fn start(
        &mut self,
        socket: TcpStream,
        job: SenderJob,
        deadline: Instant,
    ) -> Result<(), Fault> {
        // A finished but unjoined worker still occupies its connection slot.
        if self.closed || self.workers.len() >= self.limit {
            return Err(Fault::Authorization);
        }
        if deadline <= Instant::now() {
            return Err(Fault::Timeout);
        }
        let addr = socket.peer_addr().map_err(|_| Fault::Setup)?;
        if !addr.is_ipv4() || !addr.ip().is_loopback() {
            return Err(Fault::Setup);
        }
        if job.key.verifying_key().to_bytes() != job.context.sender_id {
            return Err(Fault::Identity);
        }
        let cancel = socket.try_clone().map_err(|_| Fault::Setup)?;
        let (stop, signal) = watch::channel(false);
        let mut wire = Wire::new(socket, deadline)?.with_stop(signal);
        // Admit before spawning. The non-cloneable permit moves into the
        // worker; a failed spawn drops it rather than leaking a reservation.
        let gate = Gate::admit(&self.registry, &job.context, Instant::now())?;
        let invitation_id = job.context.invitation_id;
        let handle = thread::Builder::new()
            .spawn(move || {
                let result = sender_protocol(
                    &mut wire,
                    &job.context,
                    &job.key,
                    job.password,
                    job.policy,
                    job.config.as_ref(),
                    gate,
                );
                // The owner holds a cloned socket for cancellation. Explicitly
                // close the write side even if the owner has not joined yet.
                let _ = wire.finish_write();
                result
            })
            .map_err(|_| Fault::Setup)?;
        self.workers.push(Worker {
            invitation_id,
            cancel,
            stop,
            handle,
        });
        Ok(())
    }

    // Blocking join is intentional. The exclusive owner cannot admit another
    // connection during join, and retains the cancellation handle until then.
    pub(super) fn join_next(&mut self) -> Option<Result<(), Fault>> {
        self.workers.pop().map(Worker::join)
    }

    // Return only joined outcomes. A running worker is never joined by a poll
    // of the listener, and a finished worker's slot is reused only after join.
    fn reap_finished(&mut self) -> Vec<Result<(), Fault>> {
        let mut outcomes = Vec::with_capacity(self.workers.len());
        let mut index = 0;
        while index < self.workers.len() {
            if self.workers[index].handle.is_finished() {
                outcomes.push(self.workers.swap_remove(index).join());
            } else {
                index += 1;
            }
        }
        outcomes
    }

    // Only the trusted, non-reusable listener route calls this. Disable its
    // Registry entry before signalling matching workers. Even on an entry
    // error, stop the known route's old workers; do not report registry success.
    fn revoke(&mut self, invitation_id: [u8; 16]) -> Result<(), Fault> {
        if self.closed {
            return Err(Fault::Authorization);
        }
        let result = self
            .registry
            .revoke(invitation_id, Instant::now())
            .map_err(|_| Fault::Authorization);
        for worker in self
            .workers
            .iter()
            .filter(|w| w.invitation_id == invitation_id)
        {
            worker.stop.send_replace(true);
        }
        for worker in self
            .workers
            .iter()
            .filter(|w| w.invitation_id == invitation_id)
        {
            let _ = worker.cancel.shutdown(Shutdown::Both);
        }
        // No early join or slot release. The ordinary reaper owns those.
        result
    }

    // Close the registry first, interrupt control I/O, then drain every join,
    // even if registry closure fails. KSF and Core are not forcibly interrupted.
    fn close(&mut self) -> Result<Vec<Result<(), Fault>>, Fault> {
        self.closed = true;
        let closed = self
            .registry
            .close(Instant::now())
            .map_err(|_| Fault::Authorization);
        // Signal every Core owner before touching any blocking socket.
        // The actual provider can begin cancellation independently of TCP I/O.
        for worker in &self.workers {
            worker.stop.send_replace(true);
        }
        for worker in &self.workers {
            let _ = worker.cancel.shutdown(Shutdown::Both);
        }
        let mut outcomes = Vec::with_capacity(self.workers.len());
        while let Some(outcome) = self.join_next() {
            outcomes.push(outcome);
        }
        closed.map(|()| outcomes)
    }
}

impl Drop for SenderOwner {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod listener;

#[cfg(test)]
mod tests;
