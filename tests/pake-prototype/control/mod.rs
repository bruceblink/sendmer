//! Real loopback and independent peer-process verification, with a fixture relay
//! that can alter public control frames. Never run with actual user secrets.
mod approval;
mod peer;
mod wire;

use super::{Context, sample_context};
use approval::Policy;
use ed25519_dalek::SigningKey;
use peer::{DEADLINE, Role};
use std::io::Write;
use std::net::{Ipv4Addr, TcpListener};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use wire::{Fault, Kind, Wire, header};
use zeroize::Zeroizing;

const WORKER: &str = "control::loopback_peer_worker";

#[test]
#[ignore = "child-only fixture; launched by loopback_control_exchange_matrix"]
fn loopback_peer_worker() {
    let result = peer::worker();
    println!("pake_control_peer result={result:?}");
}

struct Process(Option<Child>);

impl Drop for Process {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Process {
    fn spawn(
        listener: &TcpListener,
        role: Role,
        context: &Context,
        seed: &[u8; 32],
        wrong_password: bool,
        policy: Policy,
    ) -> Self {
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                WORKER,
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("SENDMER_PAKE_TEST_PEER", role.name())
            .env(
                "SENDMER_PAKE_TEST_ADDRESS",
                listener.local_addr().unwrap().to_string(),
            )
            .env(
                "SENDMER_PAKE_TEST_WRONG_PASSWORD",
                if wrong_password { "1" } else { "0" },
            )
            .env("SENDMER_PAKE_TEST_LOCAL_POLICY", policy.name())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn isolated PAKE worker");
        // Establish the guard before any fallible bootstrap I/O.
        let mut process = Self(Some(child));
        let mut input = process.0.as_mut().unwrap().stdin.take().unwrap();
        input.write_all(seed).expect("write synthetic key seed");
        input
            .write_all(&context.bytes())
            .expect("write pinned public context");
        drop(input);
        process
    }

    fn finish(&mut self, deadline: Instant) -> String {
        loop {
            let status = self.0.as_mut().unwrap().try_wait().expect("poll worker");
            if let Some(status) = status {
                assert!(status.success(), "worker did not exit cleanly");
                let output = self
                    .0
                    .take()
                    .unwrap()
                    .wait_with_output()
                    .expect("collect worker");
                let stdout = String::from_utf8(output.stdout).expect("worker output encoding");
                let records: Vec<_> = stdout
                    .lines()
                    .filter_map(|line| {
                        line.split_once("pake_control_peer result=")
                            .map(|(_, v)| v.trim())
                    })
                    .collect();
                assert_eq!(records.len(), 1, "expected one controlled outcome");
                return records[0].to_owned();
            }
            assert!(Instant::now() < deadline, "worker termination deadline");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn accept(listener: &TcpListener, deadline: Instant) -> Wire {
    listener.set_nonblocking(true).unwrap();
    loop {
        match listener.accept() {
            Ok((socket, addr)) => {
                assert!(addr.ip().is_loopback());
                socket.set_nonblocking(false).unwrap();
                return Wire::new(socket, deadline).unwrap();
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "worker connection deadline");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => panic!("loopback accept failed"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Clean,
    WrongPassword,
    WrongContext,
    ReceiverSignature,
    SenderSignature,
    WrongOrder,
    WrongVersion,
    Oversized,
    Truncated,
    ReceiverMac,
    SenderMac,
    Ready,
    Ciphertext,
    ReplayMac,
    SenderRejected,
    ReceiverRejected,
    SenderApproval,
    ReceiverApproval,
    ReplayApproval,
    MissingApproval,
    WrongApprovalOrder,
    Expired,
    Revoked,
    FailedDelivery,
}

impl Case {
    fn expected_rejection(self) -> Option<(Role, Fault)> {
        match self {
            Self::Clean => None,
            Self::WrongPassword | Self::ReceiverMac | Self::ReplayMac => {
                Some((Role::Sender, Fault::Authentication))
            }
            Self::WrongContext | Self::ReceiverSignature | Self::Ready => {
                Some((Role::Sender, Fault::Identity))
            }
            Self::SenderSignature => Some((Role::Receiver, Fault::Identity)),
            Self::WrongOrder | Self::WrongVersion | Self::Oversized => {
                Some((Role::Sender, Fault::Frame))
            }
            Self::Truncated => Some((Role::Sender, Fault::Closed)),
            Self::SenderMac => Some((Role::Receiver, Fault::Authentication)),
            Self::Ciphertext => Some((Role::Receiver, Fault::Payload)),
            Self::SenderRejected => Some((Role::Sender, Fault::Rejected)),
            Self::ReceiverRejected => Some((Role::Receiver, Fault::Rejected)),
            Self::SenderApproval => Some((Role::Receiver, Fault::Identity)),
            Self::ReceiverApproval | Self::ReplayApproval => Some((Role::Sender, Fault::Identity)),
            Self::MissingApproval => Some((Role::Sender, Fault::Closed)),
            Self::WrongApprovalOrder => Some((Role::Sender, Fault::Frame)),
            Self::Expired => Some((Role::Sender, Fault::Expired)),
            Self::Revoked => Some((Role::Sender, Fault::Revoked)),
            Self::FailedDelivery => Some((Role::Sender, Fault::Delivery)),
        }
    }
}

// Stop at the first rejected frame. A rejection is only accepted if the
// destination actually closes without sending another byte, then reports the
// expected typed failure. This prevents counting an arbitrary crash as success.
fn relay_initial(a: &mut Wire, b: &mut Wire, case: Case) -> bool {
    let mut share = a.read(Kind::ReceiverShare).unwrap();
    match case {
        Case::WrongOrder => b.write(Kind::ReceiverMac, &[0; 32]).unwrap(),
        Case::WrongVersion => {
            let mut wire_bytes = header(Kind::ReceiverShare, 129);
            wire_bytes[3] = b'1';
            b.wire_bytes(&wire_bytes).unwrap();
        }
        Case::Oversized => b
            .wire_bytes(&header(Kind::ReceiverShare, u32::MAX))
            .unwrap(),
        Case::Truncated => {
            b.wire_bytes(&header(Kind::ReceiverShare, 129)).unwrap();
            b.wire_bytes(&share[..12]).unwrap();
            b.finish_write().unwrap();
        }
        Case::ReceiverSignature => {
            share[65] ^= 1;
            b.write(Kind::ReceiverShare, &share).unwrap();
        }
        _ => b.write(Kind::ReceiverShare, &share).unwrap(),
    }
    let rejected = matches!(
        case,
        Case::WrongOrder
            | Case::WrongVersion
            | Case::Oversized
            | Case::Truncated
            | Case::ReceiverSignature
            | Case::WrongContext
    );
    if rejected {
        b.expect_closed().unwrap();
    }
    rejected
}

fn relay_confirmations(
    a: &mut Wire,
    b: &mut Wire,
    case: Case,
    old_mac: Option<&[u8]>,
) -> Option<Vec<u8>> {
    let mut share = b.read(Kind::SenderShare).unwrap();
    if case == Case::SenderSignature {
        share[65] ^= 1;
    }
    a.write(Kind::SenderShare, &share).unwrap();
    if case == Case::SenderSignature {
        a.expect_closed().unwrap();
        return None;
    }
    let mut ca = a.read(Kind::ReceiverMac).unwrap();
    let captured = ca.clone();
    if case == Case::ReceiverMac {
        ca[0] ^= 1;
    } else if case == Case::ReplayMac {
        ca.copy_from_slice(old_mac.expect("previous session MAC"));
    }
    b.write(Kind::ReceiverMac, &ca).unwrap();
    if matches!(
        case,
        Case::WrongPassword | Case::ReceiverMac | Case::ReplayMac
    ) {
        b.expect_closed().unwrap();
        return None;
    }
    let mut cb = b.read(Kind::SenderMac).unwrap();
    if case == Case::SenderMac {
        cb[0] ^= 1;
    }
    a.write(Kind::SenderMac, &cb).unwrap();
    if case == Case::SenderMac {
        a.expect_closed().unwrap();
        return None;
    }
    let mut ready = a.read(Kind::Ready).unwrap();
    if case == Case::Ready {
        ready[0] ^= 1;
    }
    b.write(Kind::Ready, &ready).unwrap();
    if case == Case::Ready {
        b.expect_closed().unwrap();
        return None;
    }
    Some(captured)
}

struct Evidence {
    mac: Vec<u8>,
    approval: Vec<u8>,
}

fn relay_approvals(
    a: &mut Wire,
    b: &mut Wire,
    case: Case,
    previous: Option<&Evidence>,
) -> Option<Vec<u8>> {
    let mut sender = b.read(Kind::SenderApproval).unwrap();
    if case == Case::SenderApproval {
        // Change the decision while retaining its original signature.
        sender[0] ^= 1;
    }
    a.write(Kind::SenderApproval, &sender).unwrap();
    if matches!(case, Case::SenderRejected | Case::SenderApproval) {
        a.expect_closed().unwrap();
        if case == Case::SenderRejected {
            b.expect_closed().unwrap();
        }
        return None;
    }
    let mut receiver = a.read(Kind::ReceiverApproval).unwrap();
    let captured = receiver.clone();
    match case {
        Case::ReceiverApproval => receiver[0] ^= 1,
        Case::ReplayApproval => receiver.clone_from(&previous.expect("old approval").approval),
        Case::MissingApproval => {
            b.finish_write().unwrap();
            b.expect_closed().unwrap();
            return None;
        }
        Case::WrongApprovalOrder => {
            b.write(Kind::Ready, &[0; 64]).unwrap();
            b.expect_closed().unwrap();
            return None;
        }
        _ => {}
    }
    b.write(Kind::ReceiverApproval, &receiver).unwrap();
    if matches!(
        case,
        Case::ReceiverRejected
            | Case::ReceiverApproval
            | Case::ReplayApproval
            | Case::Expired
            | Case::Revoked
            | Case::FailedDelivery
    ) {
        b.expect_closed().unwrap();
        if case == Case::ReceiverRejected {
            a.expect_closed().unwrap();
        }
        return None;
    }
    Some(captured)
}

fn run_case(case: Case, previous: Option<&Evidence>) -> Option<Evidence> {
    let deadline = Instant::now() + DEADLINE;
    let sender_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let receiver_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut a_seed = Zeroizing::new([0; 32]);
    let mut b_seed = Zeroizing::new([0; 32]);
    getrandom::fill(&mut *a_seed).unwrap();
    getrandom::fill(&mut *b_seed).unwrap();
    let mut context = sample_context();
    getrandom::fill(&mut context.invitation_id).unwrap();
    getrandom::fill(&mut context.attempt_id).unwrap();
    context.receiver_id = SigningKey::from_bytes(&a_seed).verifying_key().to_bytes();
    context.sender_id = SigningKey::from_bytes(&b_seed).verifying_key().to_bytes();
    assert_ne!(context.receiver_id, context.sender_id);
    let mut receiver_context = context.clone();
    if case == Case::WrongContext {
        receiver_context.envelope_digest[0] ^= 1;
    }
    let sender_policy = match case {
        Case::SenderRejected => Policy::Reject,
        Case::Expired => Policy::Expire,
        Case::Revoked => Policy::Revoke,
        Case::FailedDelivery => Policy::FailDelivery,
        _ => Policy::Allow,
    };
    let receiver_policy = if case == Case::ReceiverRejected {
        Policy::Reject
    } else {
        Policy::Allow
    };
    let mut sender = Process::spawn(
        &sender_listener,
        Role::Sender,
        &context,
        &b_seed,
        false,
        sender_policy,
    );
    let mut receiver = Process::spawn(
        &receiver_listener,
        Role::Receiver,
        &receiver_context,
        &a_seed,
        case == Case::WrongPassword,
        receiver_policy,
    );
    drop(a_seed);
    drop(b_seed);
    let mut a = accept(&receiver_listener, deadline);
    let mut b = accept(&sender_listener, deadline);
    // Keep both listener addresses reserved for the duration of the case.
    let captured = if relay_initial(&mut a, &mut b, case) {
        None
    } else {
        relay_confirmations(&mut a, &mut b, case, previous.map(|old| old.mac.as_slice())).and_then(
            |mac| {
                relay_approvals(&mut a, &mut b, case, previous)
                    .map(|approval| Evidence { mac, approval })
            },
        )
    };
    if captured.is_some() {
        let mut envelope = b.read(Kind::Envelope).unwrap();
        if case == Case::Ciphertext {
            envelope[12] ^= 1;
        }
        a.write(Kind::Envelope, &envelope).unwrap();
        a.expect_closed().unwrap();
        b.expect_closed().unwrap();
    }
    drop(a);
    drop(b);
    let a_result = receiver.finish(deadline);
    let b_result = sender.finish(deadline);
    match case.expected_rejection() {
        None => {
            assert_eq!(a_result, "Ok(())");
            assert_eq!(b_result, "Ok(())");
            assert!(
                captured.is_some(),
                "complete handshake and fixture handoff required"
            );
        }
        Some((role, fault)) => {
            let expected = format!("Err({fault:?})");
            let (rejected, other) = match role {
                Role::Receiver => (&a_result, &b_result),
                Role::Sender => (&b_result, &a_result),
            };
            assert_eq!(rejected, &expected, "unexpected rejection: {case:?}");
            if case == Case::Ciphertext {
                assert_eq!(other, "Ok(())");
            } else if matches!(case, Case::SenderRejected | Case::ReceiverRejected) {
                assert_eq!(other, "Err(Rejected)");
                assert!(captured.is_none());
            } else {
                assert!(
                    matches!(other.as_str(), "Err(Closed)"),
                    "peer must not complete"
                );
                assert!(
                    captured.is_none(),
                    "rejected exchange must not reach handoff"
                );
            }
        }
    }
    println!("pake_control_evidence case={case:?} receiver={a_result} sender={b_result}");
    captured
}

#[test]
fn loopback_control_exchange_matrix() {
    let previous = run_case(Case::Clean, None).unwrap();
    for case in [
        Case::WrongPassword,
        Case::WrongContext,
        Case::ReceiverSignature,
        Case::SenderSignature,
        Case::WrongOrder,
        Case::WrongVersion,
        Case::Oversized,
        Case::Truncated,
        Case::ReceiverMac,
        Case::SenderMac,
        Case::Ready,
        Case::Ciphertext,
        Case::ReplayMac,
        Case::SenderRejected,
        Case::ReceiverRejected,
        Case::SenderApproval,
        Case::ReceiverApproval,
        Case::ReplayApproval,
        Case::MissingApproval,
        Case::WrongApprovalOrder,
        Case::Expired,
        Case::Revoked,
        Case::FailedDelivery,
    ] {
        run_case(case, Some(&previous));
    }
}
