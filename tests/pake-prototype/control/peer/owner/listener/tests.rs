use super::*;
use crate::control::peer::{Wire, receiver_protocol};
use crate::sample_context;
use std::net::{Shutdown, TcpStream};
use std::thread;
use std::time::Duration;

fn fixture(n: u8) -> (Context, SigningKey, SigningKey) {
    let sender = SigningKey::from_bytes(&[n; 32]);
    let receiver = SigningKey::from_bytes(&[n + 32; 32]);
    let mut context = sample_context();
    context.invitation_id = [n; 16];
    context.attempt_id = [n + 16; 16];
    context.sender_id = sender.verifying_key().to_bytes();
    context.receiver_id = receiver.verifying_key().to_bytes();
    (context, sender, receiver)
}

fn route(owner: &mut ListenerOwner, n: u8) -> (SocketAddr, Context, SigningKey) {
    let (context, sender, receiver) = fixture(n);
    let addr = owner.bind_route(context.clone(), sender, None).unwrap();
    assert!(addr.is_ipv4() && addr.ip().is_loopback());
    (addr, context, receiver)
}

fn connect(addr: SocketAddr) -> TcpStream {
    TcpStream::connect_timeout(&addr, DEADLINE).unwrap()
}

fn assert_closed(socket: TcpStream) {
    let mut wire = Wire::new(socket, Instant::now() + DEADLINE).unwrap();
    assert_eq!(wire.expect_closed(), Ok(()));
}

// Connect once, then wait for the bounded nonblocking listener to observe
// that same socket. Client connect completion does not guarantee that the
// very next accept tick is ready on every OS.
fn assert_replay_denied(owner: &mut ListenerOwner, addr: SocketAddr, deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    assert!(!remaining.is_zero(), "replay deadline before connect");
    let replay = TcpStream::connect_timeout(&addr, remaining).unwrap();
    wait_admissions(owner, &[Err(Fault::Authorization)], deadline);
    let mut wire = Wire::new(replay, deadline).unwrap();
    assert_eq!(wire.expect_closed(), Ok(()));
}

// Client connect completion is not an accept-readiness barrier. Poll the
// original sockets until exactly the expected admissions are observed.
// Never reconnect, ignore a wrong outcome, or discard a completed worker.
fn wait_admissions(owner: &mut ListenerOwner, expected: &[Result<(), Fault>], deadline: Instant) {
    assert!(!expected.is_empty());
    let mut seen = 0;
    while seen < expected.len() {
        assert!(Instant::now() < deadline, "listener admission deadline");
        let report = owner.poll().unwrap();
        assert!(report.completed.is_empty());
        let end = seen + report.admissions.len();
        assert!(end <= expected.len(), "unexpected extra admission");
        assert_eq!(report.admissions.as_slice(), &expected[seen..end]);
        seen = end;
        if seen < expected.len() {
            thread::sleep(Duration::from_millis(1));
        }
    }
}

fn receive_fixture(socket: TcpStream, context: &Context, key: &SigningKey) -> Result<(), Fault> {
    let mut wire = Wire::new(socket, Instant::now() + DEADLINE)?;
    receiver_protocol(&mut wire, context, key, PASSWORD, Policy::Allow, None)
}

fn wait_completed(owner: &mut ListenerOwner, expected: usize) -> Vec<Result<(), Fault>> {
    let deadline = Instant::now() + DEADLINE;
    let mut completed = Vec::new();
    while completed.len() < expected {
        let report = owner.poll().unwrap();
        assert!(report.admissions.is_empty());
        completed.extend(report.completed);
        assert!(Instant::now() < deadline, "listener completion deadline");
        if completed.len() < expected {
            thread::sleep(Duration::from_millis(1));
        }
    }
    assert_eq!(completed.len(), expected);
    completed
}

#[test]
fn listener_only_binds_bounded_trusted_routes() {
    let mut owner = ListenerOwner::new(4).unwrap();
    let (_, context, _) = route(&mut owner, 1);
    let (_, sender, _) = fixture(1);
    assert_eq!(
        owner.bind_route(context, sender, None),
        Err(Fault::Authorization)
    );

    let (context, _, _) = fixture(2);
    let (_, wrong_key, _) = fixture(3);
    assert_eq!(
        owner.bind_route(context, wrong_key, None),
        Err(Fault::Identity)
    );

    let mut addresses = std::collections::BTreeSet::new();
    addresses.insert(owner.routes[0].listener.local_addr().unwrap());
    for n in 2..=4 {
        let (addr, _, _) = route(&mut owner, n);
        assert!(addresses.insert(addr));
    }
    let (context, sender, _) = fixture(5);
    assert_eq!(
        owner.bind_route(context, sender, None),
        Err(Fault::Authorization)
    );
    assert_eq!(owner.routes.len(), MAX_ROUTES);
    assert!(owner.close().unwrap().is_empty());
    assert!(owner.routes.is_empty());
    let (context, sender, _) = fixture(6);
    assert_eq!(
        owner.bind_route(context, sender, None),
        Err(Fault::Authorization)
    );
    assert!(matches!(owner.poll(), Err(Fault::Authorization)));
}

#[test]
fn listener_bounds_accept_bursts_and_reaps_before_readmission() {
    let mut owner = ListenerOwner::new(1).unwrap();
    let (a, _, _) = route(&mut owner, 1);
    let (b, _, _) = route(&mut owner, 2);
    let parked = connect(a);
    wait_admissions(&mut owner, &[Ok(())], Instant::now() + DEADLINE);

    // More connections are queued by the OS on the second port. A tick
    // accepts at most one per route and never queues denied sockets in memory.
    let burst: Vec<_> = (0..3).map(|_| connect(b)).collect();
    // One route may contribute at most one admission per tick. Wait for
    // each original queued socket; the same deadline bounds the whole burst.
    let deadline = Instant::now() + DEADLINE;
    for _ in 0..burst.len() {
        wait_admissions(&mut owner, &[Err(Fault::Authorization)], deadline);
        assert_eq!(owner.sender.workers.len(), 1);
    }
    for socket in burst {
        assert_closed(socket);
    }
    assert!(owner.poll().unwrap().admissions.is_empty());

    parked.shutdown(Shutdown::Both).unwrap();
    assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Closed)]);
    assert!(owner.sender.workers.is_empty());

    // The rejected connections never consumed Registry admission for b.
    let admitted = connect(b);
    wait_admissions(&mut owner, &[Ok(())], Instant::now() + DEADLINE);
    admitted.shutdown(Shutdown::Both).unwrap();
    assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Closed)]);
}

#[test]
fn listener_shares_ksf_budget_and_joins_on_close() {
    let mut owner = ListenerOwner::new(4).unwrap();
    let (a, _, _) = route(&mut owner, 1);
    let (b, _, _) = route(&mut owner, 2);
    let (c, _, _) = route(&mut owner, 3);
    let parked = [connect(a), connect(b)];
    wait_admissions(&mut owner, &[Ok(()), Ok(())], Instant::now() + DEADLINE);
    let denied = connect(c);
    wait_admissions(
        &mut owner,
        &[Err(Fault::Authorization)],
        Instant::now() + DEADLINE,
    );
    assert_closed(denied);
    assert_eq!(owner.sender.workers.len(), 2);

    assert_eq!(owner.close().unwrap(), vec![Err(Fault::Revoked); 2]);
    assert!(owner.routes.is_empty());
    assert!(owner.sender.workers.is_empty());
    for socket in parked {
        assert_closed(socket);
    }
    assert!(owner.close().unwrap().is_empty());
}

#[test]
fn listener_preserves_pinned_context_and_one_shot_across_ports() {
    let mut owner = ListenerOwner::new(4).unwrap();
    let (a, _, _) = route(&mut owner, 1);
    let (b, context_b, receiver_b) = route(&mut owner, 2);
    let (c, context_c, receiver_c) = route(&mut owner, 3);

    // Connecting to a different port does not select the receiver's claimed
    // invitation. The existing signed context check fails on route a.
    let wrong = connect(a);
    wait_admissions(&mut owner, &[Ok(())], Instant::now() + DEADLINE);
    assert_eq!(
        receive_fixture(wrong, &context_b, &receiver_b),
        Err(Fault::Closed)
    );
    assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Identity)]);

    let peer_b = connect(b);
    let peer_c = connect(c);
    wait_admissions(&mut owner, &[Ok(()), Ok(())], Instant::now() + DEADLINE);
    thread::scope(|scope| {
        let b = scope.spawn(|| receive_fixture(peer_b, &context_b, &receiver_b));
        let c = scope.spawn(|| receive_fixture(peer_c, &context_c, &receiver_c));
        assert_eq!(b.join().unwrap(), Ok(()));
        assert_eq!(c.join().unwrap(), Ok(()));
    });
    assert_eq!(wait_completed(&mut owner, 2), vec![Ok(()), Ok(())]);

    assert_replay_denied(&mut owner, b, Instant::now() + DEADLINE);
    assert!(owner.sender.workers.is_empty());
}

// The actual Core peers must use independent process endpoint identities.
// The parent owns the sender/listener; the child receives only through SMI3.
fn live_core_cancellation(manifest: bool, local_cancel: bool) {
    use crate::control::{Process, Role};
    let share = live::Fixture::new_cancellation(manifest, local_cancel);
    let mut owner = ListenerOwner::new(4).unwrap();
    let (context, sender, receiver) = fixture(1);
    let addr = owner
        .bind_route(context.clone(), sender, Some(share.config()))
        .unwrap();
    let deadline = Instant::now() + DEADLINE;
    let mut child = Process::spawn(
        addr,
        Role::Receiver,
        &context,
        &receiver.to_bytes(),
        false,
        Policy::Allow,
        Some(&share),
    );
    loop {
        let report = owner.poll().unwrap();
        assert!(report.completed.is_empty());
        if !report.admissions.is_empty() {
            assert_eq!(report.admissions, vec![Ok(())]);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "receiver connection admission deadline"
        );
        thread::sleep(Duration::from_millis(10));
    }
    share.wait_partial(deadline);
    if local_cancel {
        // The child requested cooperative cancellation on real partial progress.
        assert_eq!(child.finish(deadline), "Err(Cancelled)");
        assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Closed)]);
    } else {
        // No receiver cancellation is requested in this case.
        assert_eq!(owner.close().unwrap(), vec![Err(Fault::Revoked)]);
        assert_eq!(child.finish(deadline), "Err(Core)");
    }

    share.verify_interrupted(local_cancel);
    assert!(owner.sender.workers.is_empty());
    if local_cancel {
        assert_replay_denied(&mut owner, addr, deadline);
    }
    assert!(owner.close().unwrap().is_empty());
}

#[test]
fn listener_live_core_receiver_cancellation_preserves_partial_store() {
    for manifest in [false, true] {
        live_core_cancellation(manifest, true);
    }
}

#[test]
fn listener_live_core_owner_close_stops_actual_provider() {
    for manifest in [false, true] {
        live_core_cancellation(manifest, false);
    }
}

mod revocation;

mod resume;
