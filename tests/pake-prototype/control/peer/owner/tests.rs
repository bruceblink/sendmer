use super::*;
use crate::control::peer::{DEADLINE, PASSWORD, receiver_protocol};
use crate::sample_context;
use std::net::{Ipv4Addr, TcpListener};
use std::time::Duration;

fn pair(listener: &TcpListener) -> (TcpStream, TcpStream) {
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, _) = listener.accept().unwrap();
    (server, client)
}

fn fixture(n: u8) -> (SenderJob, SigningKey) {
    let key = SigningKey::from_bytes(&[n; 32]);
    let receiver = SigningKey::from_bytes(&[n + 32; 32]);
    let mut context = sample_context();
    context.invitation_id = [n; 16];
    context.attempt_id = [n + 16; 16];
    context.sender_id = key.verifying_key().to_bytes();
    context.receiver_id = receiver.verifying_key().to_bytes();
    (
        SenderJob {
            context,
            key,
            password: PASSWORD,
            policy: Policy::Allow,
            config: None,
        },
        receiver,
    )
}

fn assert_closed(socket: TcpStream) {
    let mut wire = Wire::new(socket, Instant::now() + DEADLINE).unwrap();
    assert_eq!(wire.expect_closed(), Ok(()));
}

#[test]
fn sender_owner_connection_limit_is_independent_of_ksf_and_timeout_joins() {
    assert!(matches!(SenderOwner::new(0), Err(Fault::Setup)));
    assert!(matches!(
        SenderOwner::new(MAX_CONNECTIONS + 1),
        Err(Fault::Setup)
    ));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut owner = SenderOwner::new(1).unwrap();
    let (first, _) = fixture(1);
    let (second, _) = fixture(2);
    owner.register(&first.context).unwrap();
    owner.register(&second.context).unwrap();

    let (server, parked) = pair(&listener);
    let deadline = Instant::now() + Duration::from_secs(2);
    owner.start(server, first, deadline).unwrap();
    let (server, denied) = pair(&listener);
    assert_eq!(
        owner.start(server, second, Instant::now() + DEADLINE),
        Err(Fault::Authorization)
    );
    assert_closed(denied);
    assert_eq!(owner.workers.len(), 1);

    // No traffic from the parked peer: real control I/O must time out.
    assert_eq!(owner.join_next(), Some(Err(Fault::Timeout)));
    assert!(owner.workers.is_empty());
    drop(parked);
    // Reuse the invitation rejected at the connection gate. It was never
    // admitted to the Registry, and the joined worker freed its slot.
    let (second, _) = fixture(2);
    let (server, client) = pair(&listener);
    owner
        .start(server, second, Instant::now() + DEADLINE)
        .unwrap();
    client.shutdown(Shutdown::Both).unwrap();
    assert_eq!(owner.join_next(), Some(Err(Fault::Closed)));
    assert!(owner.join_next().is_none());
}

#[test]
fn sender_owner_shared_budget_and_shutdown_join_all_workers() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut owner = SenderOwner::new(MAX_CONNECTIONS).unwrap();
    let mut parked = Vec::new();
    for n in 1..=2 {
        let (job, _) = fixture(n);
        owner.register(&job.context).unwrap();
        let (server, client) = pair(&listener);
        owner.start(server, job, Instant::now() + DEADLINE).unwrap();
        parked.push(client);
    }
    let (third, _) = fixture(3);
    owner.register(&third.context).unwrap();
    let (server, denied) = pair(&listener);
    // Two authentication permits reserve all 128 MiB, although two more
    // connection slots would otherwise be available.
    assert_eq!(
        owner.start(server, third, Instant::now() + DEADLINE),
        Err(Fault::Authorization)
    );
    assert_closed(denied);
    assert_eq!(owner.workers.len(), 2);

    // Keep the remote sockets open until close returns: cancellation must
    // interrupt server reads and join both workers, not detach them.
    let outcomes = owner.close().unwrap();
    assert_eq!(outcomes, vec![Err(Fault::Revoked); 2]);
    assert!(owner.workers.is_empty());
    for socket in parked {
        assert_closed(socket);
    }
    let (third, _) = fixture(3);
    let (server, denied) = pair(&listener);
    assert_eq!(
        owner.start(server, third, Instant::now() + DEADLINE),
        Err(Fault::Authorization)
    );
    assert_closed(denied);
    let (fourth, _) = fixture(4);
    assert_eq!(owner.register(&fourth.context), Err(Fault::Authorization));
    assert!(owner.close().unwrap().is_empty());
}

#[test]
fn sender_owner_delivers_two_concurrent_approved_fixtures() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut owner = SenderOwner::new(MAX_CONNECTIONS).unwrap();
    let mut peers = Vec::new();
    for n in 1..=2 {
        let (job, key) = fixture(n);
        let context = job.context.clone();
        owner.register(&context).unwrap();
        let (server, client) = pair(&listener);
        owner.start(server, job, Instant::now() + DEADLINE).unwrap();
        peers.push((client, context, key));
    }
    thread::scope(|scope| {
        let receivers: Vec<_> = peers
            .into_iter()
            .map(|(socket, context, key)| {
                scope.spawn(move || {
                    let mut wire = Wire::new(socket, Instant::now() + DEADLINE)?;
                    receiver_protocol(&mut wire, &context, &key, PASSWORD, Policy::Allow, None)
                })
            })
            .collect();
        for receiver in receivers {
            assert_eq!(receiver.join().unwrap(), Ok(()));
        }
    });
    assert_eq!(owner.join_next(), Some(Ok(())));
    assert_eq!(owner.join_next(), Some(Ok(())));
    assert!(owner.join_next().is_none());

    let (mut reused, _) = fixture(1);
    reused.context.attempt_id = [99; 16];
    let (server, denied) = pair(&listener);
    assert_eq!(
        owner.start(server, reused, Instant::now() + DEADLINE),
        Err(Fault::Authorization)
    );
    assert_closed(denied);
}

// Actual PAKE and bilateral approval followed by a trusted failure before
// envelope delivery. It must settle the original invitation as Used.
#[test]
fn failed_handoff_settles_registry_without_reopening_admission() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut owner = SenderOwner::new(1).unwrap();
    let (mut job, receiver) = fixture(1);
    let context = job.context.clone();
    job.policy = Policy::FailDelivery;
    owner.register(&context).unwrap();
    let (server, client) = pair(&listener);
    owner.start(server, job, Instant::now() + DEADLINE).unwrap();
    let mut wire = Wire::new(client, Instant::now() + DEADLINE).unwrap();
    assert_eq!(
        receiver_protocol(
            &mut wire,
            &context,
            &receiver,
            PASSWORD,
            Policy::Allow,
            None
        ),
        Err(Fault::Closed)
    );
    assert_eq!(owner.join_next(), Some(Err(Fault::Delivery)));
    assert_eq!(
        owner.registry.revoke(context.invitation_id, Instant::now()),
        Err(crate::lifecycle::registry::Error::Lifecycle(
            crate::lifecycle::Error::Used
        ))
    );
    let (job, _) = fixture(1);
    let (server, client) = pair(&listener);
    assert_eq!(
        owner.start(server, job, Instant::now() + DEADLINE),
        Err(Fault::Authorization)
    );
    assert_closed(client);
}
