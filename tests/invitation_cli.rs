//! Process-level routing and secret-redaction contract for the actual CLI.
#![cfg(feature = "cli")]

use std::process::{Command, Output, Stdio};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sendmer"))
        .args(args)
        .stdin(Stdio::null())
        .env("SENDMER_NO_UPDATE_CHECK", "1")
        .env_remove("IROH_SECRET")
        .output()
        .expect("root sendmer process")
}

#[test]
fn legacy_commands_keep_their_help() {
    for args in [
        &["--help"][..],
        &["send", "--help"],
        &["receive", "--help"],
        &["recv", "--help"],
        &["cache", "--help"],
    ] {
        let output = run(args);
        assert!(output.status.success(), "legacy help failed");
        assert!(!output.stdout.is_empty());
    }
}

#[cfg(not(feature = "invitation"))]
#[test]
fn disabled_invitation_rejects_without_echoing_arguments() {
    let output = run(&["invite", "--code", "synthetic-invalid-secret"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("requires the invitation Cargo feature"));
    assert!(!error.contains("synthetic-invalid-secret"));
    let help = run(&["--help"]);
    assert!(!String::from_utf8_lossy(&help.stdout).contains("sendmer invite"));
}

#[cfg(feature = "invitation")]
#[test]
fn invitation_is_discoverable_and_help_retains_attribution() {
    let root = run(&["--help"]);
    assert!(root.status.success());
    assert!(String::from_utf8_lossy(&root.stdout).contains("sendmer invite --help"));
    let output = run(&["invite", "--help"]);
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stderr);
    assert!(help.contains("sendmer invite send"));
    assert!(help.contains("sendmer invite receive"));
    assert!(help.contains("--allow-resume"));
    assert!(help.contains("--max-upload-rate"));
    assert!(help.contains("--resume --cache-dir"));
    assert!(help.contains("--download-idle-timeout-ms"));
    assert!(help.contains("Electronic Frontier Foundation"));
    assert!(help.contains("https://creativecommons.org/licenses/by/4.0/"));
    assert!(!help.contains("sendmer-invitation-candidate"));
}

#[cfg(feature = "invitation")]
#[test]
fn invitation_never_echoes_invalid_secret_arguments() {
    let output = run(&["invite", "receive", "--code", "synthetic-invalid-secret"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("synthetic-invalid-secret"));
}

#[cfg(feature = "invitation")]
#[test]
fn both_invitation_roles_require_interactive_terminal_before_side_effects() {
    let output = run(&["invite", "send", "127.0.0.1:0", "missing", "1", "1", "1"]);
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("Six-word code"));

    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("not-created");
    let pin = "12".repeat(32);
    let output = run(&[
        "invite",
        "receive",
        "127.0.0.1:1",
        &pin,
        target.to_str().unwrap(),
        "1",
    ]);
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&output.stderr).contains(&pin));
    assert!(!target.exists());
}

#[cfg(feature = "invitation")]
#[test]
fn recovery_arguments_fail_closed_before_network_or_cache_creation() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("not-created-output");
    let cache = dir.path().join("not-created-cache");
    let pin = "12".repeat(32);
    let base = [
        "invite",
        "receive",
        "127.0.0.1:1",
        &pin,
        target.to_str().unwrap(),
        "1",
    ];
    for flags in [
        &["--resume"][..],
        &["--allow-resume"],
        &["--cache-dir", cache.to_str().unwrap()],
        &[
            "--resume",
            "--cache-dir",
            cache.to_str().unwrap(),
            "--download-idle-timeout-ms",
            "999",
        ],
    ] {
        let output = run(&[base.as_slice(), flags].concat());
        assert_eq!(output.status.code(), Some(2));
        assert!(!String::from_utf8_lossy(&output.stderr).contains(&pin));
    }
    let flags = [
        "--resume",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--download-idle-timeout-ms",
        "1000",
        "--direct",
    ];
    let output = run(&[base.as_slice(), &flags].concat());
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&output.stderr).contains(&pin));
    assert!(!target.exists());
    assert!(!cache.exists());

    let output = run(&[
        "invite",
        "send",
        "127.0.0.1:0",
        "missing",
        "1",
        "1",
        "10",
        "--allow-resume",
    ]);
    assert_eq!(output.status.code(), Some(3));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("Six-word code"));
}

#[cfg(feature = "invitation")]
#[test]
fn invitation_upload_limit_rejects_zero_and_requires_a_terminal() {
    let base = ["invite", "send", "127.0.0.1:0", "missing", "1", "1", "10"];
    let bad = [base.as_slice(), &["--max-upload-rate", "0"]].concat();
    assert_eq!(run(&bad).status.code(), Some(2));
    let good = [base.as_slice(), &["--max-upload-rate", "524288"]].concat();
    let output = run(&good);
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("Six-word code"));
}
