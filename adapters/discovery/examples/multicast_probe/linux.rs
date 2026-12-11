#[path = "session.rs"]
mod session;

use sendmer_discovery::{
    AdapterError, Announcement, Discovery, DiscoveryError, ReceiveOutcome, Rejection, SendOutcome,
    wall_ms,
};
use std::{
    io,
    net::Ipv4Addr,
    num::NonZeroU16,
    thread,
    time::{Duration, Instant},
};

const ID: &str = "b8a6e2d4-3f6b-4d84-b7d8-2c7b9f5a1e30";
const LABEL: &str = "Isolated fixture";
const PIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn sample() -> Announcement {
    let now = wall_ms().unwrap();
    Announcement::new(
        ID.into(),
        now + 60_000,
        LABEL.into(),
        PIN.into(),
        53318,
        now,
    )
    .unwrap()
}

fn publish(owner: &mut Discovery, cancel: bool) {
    assert_eq!(owner.poll_send().unwrap(), SendOutcome::Idle);
    let announcement = sample();
    owner.request_refresh(announcement.clone()).unwrap();
    assert_eq!(
        owner.request_refresh(announcement.clone()),
        Err(AdapterError::Busy)
    );
    let started = Instant::now();
    let mut sent = 0;
    let mut previous_poll: Option<Instant> = None;
    loop {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "publication deadline"
        );
        let before_poll = Instant::now();
        match owner.poll_send().unwrap() {
            SendOutcome::Sent { remaining } => {
                if let Some(previous) = previous_poll {
                    assert!(
                        previous.elapsed() >= Duration::from_secs(1),
                        "adjacent sends too close"
                    );
                }
                previous_poll = Some(before_poll);
                sent += 1;
                assert_eq!(remaining, 3 - sent);
                assert!(started.elapsed() >= Duration::from_secs(u64::from(sent - 1)));
                if cancel {
                    owner.cancel_refresh();
                    break;
                }
                if remaining == 0 {
                    break;
                }
            }
            SendOutcome::Waiting => thread::sleep(Duration::from_millis(5)),
            SendOutcome::Idle => panic!("publication stopped early"),
        }
    }
    assert_eq!(owner.poll_send().unwrap(), SendOutcome::Idle);
    assert_eq!(
        owner.request_refresh(announcement),
        Err(AdapterError::Cooldown)
    );
    if cancel {
        thread::sleep(Duration::from_millis(1100));
        assert_eq!(owner.poll_send().unwrap(), SendOutcome::Idle);
    }
    println!("PUBLISH sent={sent} cancelled={cancel}");
}

fn receive(owner: &mut Discovery, expected: Ipv4Addr, count: u32) {
    let end = Instant::now() + Duration::from_secs(6);
    let (mut valid, mut malformed, mut oversized) = (0, 0, 0);
    while Instant::now() < end {
        match owner.poll_receive().unwrap() {
            ReceiveOutcome::Candidate(candidate) => {
                assert_eq!(candidate.source, expected, "unexpected interface source");
                assert!(candidate.announcement.invitation_id() == ID);
                assert!(candidate.announcement.sender_label() == LABEL);
                assert!(candidate.announcement.device_fingerprint() == PIN);
                assert_eq!(candidate.announcement.control_port(), 53318);
                valid += 1;
            }
            ReceiveOutcome::Rejected(Rejection::Announcement(DiscoveryError::Malformed)) => {
                malformed += 1;
            }
            ReceiveOutcome::Rejected(Rejection::Announcement(DiscoveryError::TooLarge)) => {
                oversized += 1;
            }
            ReceiveOutcome::Idle => thread::sleep(Duration::from_millis(5)),
            _ => panic!("unexpected receive outcome"),
        }
    }
    assert_eq!((valid, malformed, oversized), (count, 1, 1));
    println!("RECEIVE valid={valid} malformed={malformed} oversized={oversized}");
}

fn receive_burst(owner: &mut Discovery) {
    // Parent fills the finite queue before signaling the unprivileged child.
    let mut signal = String::new();
    io::stdin().read_line(&mut signal).unwrap();
    assert_eq!(signal.trim(), "GO");
    for accepted in 0..80 {
        match owner.poll_receive().unwrap() {
            ReceiveOutcome::Rejected(Rejection::Announcement(DiscoveryError::Malformed)) => (),
            ReceiveOutcome::RateLimited => {
                assert!(accepted >= 32, "unexpected initial token budget");
                println!("RATE_LIMIT accepted_before_throttle={accepted}");
                return;
            }
            _ => panic!("expected malformed burst packet"),
        }
    }
    panic!("burst did not exercise the receive budget");
}

pub fn run() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(
        args.len(),
        5,
        "probe requires mode, interface, port, expected source"
    );
    let ip = args[2].parse::<Ipv4Addr>().expect("interface address");
    let port = args[3].parse::<NonZeroU16>().expect("port");
    let expected = args[4].parse::<Ipv4Addr>().expect("source address");
    if matches!(
        args[1].as_str(),
        "registry" | "shared-burst" | "shared-publish"
    ) {
        session::run(&args[1], [ip, expected], port);
        return;
    }
    let mut owner = Discovery::open(ip, port).expect("open explicit interface");
    // A second owner cannot silently join this same group/port in this namespace.
    assert!(matches!(
        Discovery::open(ip, port),
        Err(AdapterError::SocketOpen)
    ));
    match args[1].as_str() {
        "publish" => publish(&mut owner, false),
        "cancel" => publish(&mut owner, true),
        "receive" | "receive-cancel" | "burst" => {
            println!("READY");
            if args[1] == "burst" {
                receive_burst(&mut owner);
            } else {
                receive(
                    &mut owner,
                    expected,
                    if args[1] == "receive" { 3 } else { 1 },
                );
            }
        }
        _ => panic!("unknown probe mode"),
    }
    drop(owner);
    let mut reopened = Discovery::open(ip, port).expect("reopen released socket");
    assert_eq!(reopened.poll_send().unwrap(), SendOutcome::Idle);
    println!("CLEANUP reopened=true");
}
