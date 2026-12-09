//! Test-only bounded listener with trusted, local endpoint-to-invitation routing.
//! Each route owns a separate IPv4 loopback port. No new SMI3 frame or wire
//! registration is introduced. All ports share one SenderOwner and Registry.
use super::{Context, Fault, SenderJob, SenderOwner, live};
use crate::control::peer::{DEADLINE, PASSWORD, Policy};
use ed25519_dalek::SigningKey;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::time::Instant;

// Separate candidate bound on locally provisioned listening endpoints.
// The Registry retains its existing, independent invitation-record limit.
const MAX_ROUTES: usize = 4;

struct Route {
    listener: TcpListener,
    context: Context,
    key: SigningKey,
    config: Option<live::Config>,
    // Retain the trusted route as a bounded tombstone until owner close.
    // Repeated local revocation returns its original Registry outcome.
    revocation: Option<Result<(), Fault>>,
}

impl Route {
    fn job(&self) -> SenderJob {
        SenderJob {
            context: self.context.clone(),
            key: self.key.clone(),
            password: PASSWORD,
            policy: Policy::Allow,
            config: self.config.clone(),
        }
    }
}

struct PollReport {
    admissions: Vec<Result<(), Fault>>,
    completed: Vec<Result<(), Fault>>,
}

struct ListenerOwner {
    routes: Vec<Route>,
    sender: SenderOwner,
}

impl ListenerOwner {
    fn new(connection_limit: usize) -> Result<Self, Fault> {
        Ok(Self {
            routes: Vec::with_capacity(MAX_ROUTES),
            sender: SenderOwner::new(connection_limit)?,
        })
    }

    // Trusted fixture provisioning only. Network peers cannot add a route,
    // choose a replacement context, or publish a new invitation.
    fn bind_route(
        &mut self,
        context: Context,
        key: SigningKey,
        config: Option<live::Config>,
    ) -> Result<SocketAddr, Fault> {
        if self.sender.closed
            || self.routes.len() >= MAX_ROUTES
            || self
                .routes
                .iter()
                .any(|route| route.context.invitation_id == context.invitation_id)
        {
            return Err(Fault::Authorization);
        }
        if key.verifying_key().to_bytes() != context.sender_id {
            return Err(Fault::Identity);
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| Fault::Setup)?;
        listener.set_nonblocking(true).map_err(|_| Fault::Setup)?;
        let addr = listener.local_addr().map_err(|_| Fault::Setup)?;
        self.sender.register(&context)?;
        self.routes.push(Route {
            listener,
            context,
            key,
            config,
            revocation: None,
        });
        Ok(addr)
    }

    // Trusted local action, never selected by a network message. Keep the
    // port bound so an old endpoint cannot be remapped to another invitation.
    fn revoke(&mut self, invitation_id: [u8; 16]) -> Result<(), Fault> {
        if self.sender.closed {
            return Err(Fault::Authorization);
        }
        let route = self
            .routes
            .iter_mut()
            .find(|route| route.context.invitation_id == invitation_id)
            .ok_or(Fault::Authorization)?;
        if let Some(previous) = route.revocation {
            return previous;
        }
        let result = self.sender.revoke(invitation_id);
        route.revocation = Some(result);
        result
    }

    // A tick is bounded: one accept per registered port and at most the
    // configured number of joined outcomes. There is no userspace queue of
    // pending sockets, per-peer state, or accumulated outcomes.
    fn poll(&mut self) -> Result<PollReport, Fault> {
        if self.sender.closed {
            return Err(Fault::Authorization);
        }
        let completed = self.sender.reap_finished();
        let mut admissions = Vec::with_capacity(self.routes.len());
        for route in &self.routes {
            match route.listener.accept() {
                Ok((socket, _)) => {
                    let deadline = Instant::now() + DEADLINE;
                    let result = if route.revocation.is_some()
                        || self.sender.workers.len() >= self.sender.limit
                    {
                        Err(Fault::Authorization)
                    } else {
                        socket
                            .set_nonblocking(false)
                            .map_err(|_| Fault::Setup)
                            .and_then(|()| self.sender.start(socket, route.job(), deadline))
                    };
                    admissions.push(result);
                }
                Err(error)
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => admissions.push(Err(Fault::Io)),
            }
        }
        Ok(PollReport {
            admissions,
            completed,
        })
    }

    fn close(&mut self) -> Result<Vec<Result<(), Fault>>, Fault> {
        // Stop accepting on every port before closing the shared Registry,
        // interrupting control I/O and joining all remaining workers.
        self.routes.clear();
        self.sender.close()
    }
}

impl Drop for ListenerOwner {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

mod tests;
