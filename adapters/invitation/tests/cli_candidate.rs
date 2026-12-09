//! Portable process-level negative tests for the opt-in candidate.
#![cfg(feature = "cli-candidate")]

use std::process::{Command, Stdio};

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sendmer-invitation-candidate"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("candidate process")
}

#[test]
fn help_and_invalid_arguments_do_not_echo_secrets() {
    let help = run(&["--help"]);
    assert!(help.status.success());
    assert!(
        String::from_utf8_lossy(&help.stderr).contains("Unfrozen interactive invitation candidate")
    );
    let secret = "synthetic-invalid-secret";
    let invalid = run(&["send", "--code", secret]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&invalid.stderr).contains(secret));
}

#[test]
fn both_roles_reject_redirected_terminal_before_network_or_file_access() {
    let send = run(&["send", "127.0.0.1:0", "missing", "1", "1", "1"]);
    assert_eq!(send.status.code(), Some(3));
    assert!(send.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&send.stderr).contains("Six-word code"));
    let pin = "12".repeat(32);
    let receive = run(&["receive", "127.0.0.1:1", &pin, "missing", "1"]);
    assert_eq!(receive.status.code(), Some(3));
    assert!(receive.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&receive.stderr).contains(&pin));
}
