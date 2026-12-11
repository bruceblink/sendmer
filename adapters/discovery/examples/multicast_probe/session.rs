//! Actual multi-interface session probe. Commands are fixture-only.

use sendmer_discovery::{
    AdapterError, Announcement, DiscoveryError, DiscoverySession, MAX_SESSION_INVITATIONS,
    Rejection, SendOutcome, SessionOutcome, wall_ms,
};
use std::{
    io,
    net::Ipv4Addr,
    num::NonZeroU16,
    thread,
    time::{Duration, Instant},
};

fn sample() -> Announcement {
    let now = wall_ms().unwrap();
    Announcement::new(
        "b8a6e2d4-3f6b-4d84-b7d8-2c7b9f5a1e30".into(),
        now + 60_000,
        "Session fixture".into(),
        "b".repeat(64),
        53318,
        now,
    )
    .unwrap()
}

fn command() -> String {
    let mut value = String::new();
    assert!(io::stdin().read_line(&mut value).unwrap() > 0);
    value.trim().to_owned()
}

fn next_observation(owner: &mut DiscoverySession) -> SessionOutcome {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        let outcome = owner.poll_receive().unwrap();
        if outcome == SessionOutcome::Idle || outcome == SessionOutcome::RateLimited {
            thread::sleep(Duration::from_millis(2));
        } else {
            return outcome;
        }
    }
    panic!("expected actual session datagram");
}

fn register(owner: &mut DiscoverySession) {
    loop {
        match command().as_str() {
            "NEXT" => {
                let outcome = next_observation(owner);
                let count = owner.active_candidates().unwrap().count();
                println!("OBS {outcome:?} active={count}");
            }
            "SNAPSHOT" => {
                let count = owner.active_candidates().unwrap().count();
                println!("SNAPSHOT active={count}");
            }
            "STOP" => break,
            _ => panic!("invalid fixture command"),
        }
    }
}

fn burst(owner: &mut DiscoverySession) {
    assert_eq!(command(), "GO");
    for accepted in 0..40 {
        match owner.poll_receive().unwrap() {
            SessionOutcome::Rejected(Rejection::Announcement(DiscoveryError::Malformed)) => (),
            SessionOutcome::RateLimited => {
                // The injected burst contains only 20 datagrams per interface.
                assert!((32..40).contains(&accepted));
                println!("SHARED_RATE_LIMIT processed={accepted}");
                return;
            }
            _ => panic!("shared queue did not receive the injected burst"),
        }
    }
    panic!("combined interface burst did not exercise the budget");
}

fn publish(owner: &mut DiscoverySession, interfaces: [Ipv4Addr; 2]) {
    assert_eq!(owner.poll_send().unwrap(), SendOutcome::Idle);
    assert_eq!(
        owner.request_refresh_on(Ipv4Addr::LOCALHOST, sample()),
        Err(AdapterError::InvalidInterface),
    );
    owner.request_refresh_on(interfaces[1], sample()).unwrap();
    assert_eq!(
        owner.request_refresh_on(interfaces[0], sample()),
        Err(AdapterError::Busy),
    );
    assert_eq!(
        owner.poll_send().unwrap(),
        SendOutcome::Sent { remaining: 2 }
    );
    owner.cancel_refresh();
    assert_eq!(owner.poll_send().unwrap(), SendOutcome::Idle);
    assert_eq!(
        owner.request_refresh_on(interfaces[0], sample()),
        Err(AdapterError::Cooldown),
    );
    println!("SHARED_PUBLICATION sent=1 cross_interface_busy=true cross_interface_cooldown=true");
}

fn socket_count() -> usize {
    std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            std::fs::read_link(path)
                .is_ok_and(|target| target.to_string_lossy().starts_with("socket:["))
        })
        .count()
}

pub(super) fn run(mode: &str, interfaces: [Ipv4Addr; 2], port: NonZeroU16) {
    let initial_sockets = socket_count();
    // The fixture namespaces contain only the two selected IPv4 addresses.
    // Fail after the first transmit socket was created, then verify a clean open.
    assert!(matches!(
        DiscoverySession::open(&[interfaces[0], Ipv4Addr::new(192, 0, 2, 1)], port),
        Err(AdapterError::SocketOpen)
    ));
    assert_eq!(
        socket_count(),
        initial_sockets,
        "partial open leaked a socket"
    );
    let mut owner = DiscoverySession::open(&interfaces, port).unwrap();
    assert_eq!(socket_count(), initial_sockets + 3);
    assert!(matches!(
        DiscoverySession::open(&interfaces, port),
        Err(AdapterError::SocketOpen)
    ));
    assert_eq!(
        socket_count(),
        initial_sockets + 3,
        "duplicate open leaked a socket"
    );
    assert_eq!(MAX_SESSION_INVITATIONS, 64);
    println!("READY");
    match mode {
        "registry" => register(&mut owner),
        "shared-burst" => burst(&mut owner),
        "shared-publish" => publish(&mut owner, interfaces),
        _ => panic!("invalid session fixture mode"),
    }
    drop(owner);
    assert_eq!(
        socket_count(),
        initial_sockets,
        "session drop leaked a socket"
    );
    let mut reopened = DiscoverySession::open(&interfaces, port).unwrap();
    assert_eq!(reopened.poll_send().unwrap(), SendOutcome::Idle);
    assert_eq!(reopened.active_candidates().unwrap().count(), 0);
    drop(reopened);
    assert_eq!(socket_count(), initial_sockets);
    println!("SESSION_CLEANUP reopened=true registry_empty=true sockets_restored=true");
}
