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
    let addr = owner.bind_route(context.clone(), sender).unwrap();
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
    assert_eq!(owner.bind_route(context, sender), Err(Fault::Authorization));

    let (context, _, _) = fixture(2);
    let (_, wrong_key, _) = fixture(3);
    assert_eq!(owner.bind_route(context, wrong_key), Err(Fault::Identity));

    let mut addresses = std::collections::BTreeSet::new();
    addresses.insert(owner.routes[0].listener.local_addr().unwrap());
    for n in 2..=4 {
        let (addr, _, _) = route(&mut owner, n);
        assert!(addresses.insert(addr));
    }
    let (context, sender, _) = fixture(5);
    assert_eq!(owner.bind_route(context, sender), Err(Fault::Authorization));
    assert_eq!(owner.routes.len(), MAX_ROUTES);
    assert!(owner.close().unwrap().is_empty());
    assert!(owner.routes.is_empty());
    let (context, sender, _) = fixture(6);
    assert_eq!(owner.bind_route(context, sender), Err(Fault::Authorization));
    assert!(matches!(owner.poll(), Err(Fault::Authorization)));
}

#[test]
fn listener_bounds_accept_bursts_and_reaps_before_readmission() {
    let mut owner = ListenerOwner::new(1).unwrap();
    let (a, _, _) = route(&mut owner, 1);
    let (b, _, _) = route(&mut owner, 2);
    let parked = connect(a);
    assert_eq!(owner.poll().unwrap().admissions, vec![Ok(())]);

    // More connections are queued by the OS on the second port. A tick
    // accepts at most one per route and never queues denied sockets in memory.
    let burst: Vec<_> = (0..3).map(|_| connect(b)).collect();
    for _ in 0..burst.len() {
        let report = owner.poll().unwrap();
        assert_eq!(report.admissions, vec![Err(Fault::Authorization)]);
        assert!(report.completed.is_empty());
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
    assert_eq!(owner.poll().unwrap().admissions, vec![Ok(())]);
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
    assert_eq!(owner.poll().unwrap().admissions, vec![Ok(()), Ok(())]);
    let denied = connect(c);
    assert_eq!(
        owner.poll().unwrap().admissions,
        vec![Err(Fault::Authorization)]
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
    assert_eq!(owner.poll().unwrap().admissions, vec![Ok(())]);
    assert_eq!(
        receive_fixture(wrong, &context_b, &receiver_b),
        Err(Fault::Closed)
    );
    assert_eq!(wait_completed(&mut owner, 1), vec![Err(Fault::Identity)]);

    let peer_b = connect(b);
    let peer_c = connect(c);
    assert_eq!(owner.poll().unwrap().admissions, vec![Ok(()), Ok(())]);
    thread::scope(|scope| {
        let b = scope.spawn(|| receive_fixture(peer_b, &context_b, &receiver_b));
        let c = scope.spawn(|| receive_fixture(peer_c, &context_c, &receiver_c));
        assert_eq!(b.join().unwrap(), Ok(()));
        assert_eq!(c.join().unwrap(), Ok(()));
    });
    assert_eq!(wait_completed(&mut owner, 2), vec![Ok(()), Ok(())]);

    let replay = connect(b);
    assert_eq!(
        owner.poll().unwrap().admissions,
        vec![Err(Fault::Authorization)]
    );
    assert_closed(replay);
    assert!(owner.sender.workers.is_empty());
}
