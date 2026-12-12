use super::*;
use crate::invitation::admission::consent::DirectorySummary;
use crate::invitation::control::prepare::{Decision, FileSummary};
use crate::invitation::control::{ControlOwner, PublishedControl, SenderControl};
use crate::invitation::short_code::ShortCode;
use sendmer::{
    AddrInfoOptions, EventEmitter, ReceiveCacheOptions, RelayModeOption, SendOptions,
    TransferEventData, TransferEventEnvelope,
};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const WINDOW: Duration = Duration::from_secs(45);
const CONTENT: &[u8] = b"sendmer actual invitation handoff fixture";
const WORKER: &str = concat!(module_path!(), "::receiver_worker");

fn listen(owner: &ControlOwner) -> PublishedControl<'_> {
    owner
        .listen(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)), 60_000)
        .unwrap()
}

fn authenticate<'a>(published: &'a PublishedControl<'_>) -> SenderControl<'a> {
    let deadline = Instant::now() + WINDOW;
    loop {
        assert!(Instant::now() < deadline);
        if let Some(incoming) = published.poll().unwrap() {
            return incoming.authenticate().unwrap();
        }
        thread::sleep(Duration::from_millis(1));
    }
}

fn options() -> SendOptions {
    SendOptions {
        relay_mode: RelayModeOption::Disabled,
        ticket_type: AddrInfoOptions::Addresses,
        magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
        max_total_size_bytes: NonZeroU64::new(1024),
        max_import_memory_bytes: NonZeroU64::new(1024),
        ..Default::default()
    }
}

fn directory_options() -> SendOptions {
    SendOptions {
        max_files: NonZeroU64::new(4),
        ..options()
    }
}

fn receive_options(root: &Path) -> ReceiveOptions {
    ReceiveOptions {
        output_dir: Some(root.join("output")),
        relay_mode: RelayModeOption::Disabled,
        magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
        receive_cache: Some(ReceiveCacheOptions::new(root.join("cache"))),
        ..Default::default()
    }
}

#[derive(Default)]
struct Events(Mutex<Vec<TransferEventEnvelope>>);

impl EventEmitter for Events {
    fn emit(&self, event: &TransferEventEnvelope) {
        self.0.lock().unwrap().push(event.clone());
    }
}

impl Events {
    fn terminal(&self, completed: bool) {
        let events = self.0.lock().unwrap();
        let terminals: Vec<_> = events
            .iter()
            .filter(|event| event.event.is_terminal())
            .collect();
        assert_eq!(terminals.len(), 1);
        assert!(
            events
                .iter()
                .all(|event| event.session_id == events[0].session_id)
        );
        if completed {
            assert!(matches!(terminals[0].event, TransferEventData::Completed));
        } else {
            assert!(matches!(terminals[0].event, TransferEventData::Cancelled));
        }
        drop(events);
    }
}

struct CloseOnCompleted(Arc<ControlOwner>);

impl EventEmitter for CloseOnCompleted {
    fn emit(&self, event: &TransferEventEnvelope) {
        if matches!(event.event, TransferEventData::Completed) {
            self.0.close().unwrap();
        }
    }
}

fn verify_output(root: &Path, empty: bool) {
    let output = root.join("output");
    let content = if empty { &[][..] } else { CONTENT };
    assert_eq!(std::fs::read(output.join("payload.bin")).unwrap(), content);
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 1);
    assert_eq!(std::fs::read_dir(root.join("cache/v1")).unwrap().count(), 0);
}

fn verify_directory_output(root: &Path) {
    let output = root.join("output").join("directory");
    assert_eq!(std::fs::read(output.join("one.bin")).unwrap(), b"one");
    assert_eq!(std::fs::read(output.join("two.bin")).unwrap(), b"two");
    assert!(output.join("empty").is_dir());
    assert_eq!(std::fs::read_dir(root.join("cache/v1")).unwrap().count(), 0);
}

fn verify_empty_directory_output(root: &Path) {
    let output = root.join("output").join("directory");
    assert!(output.is_dir());
    assert_eq!(std::fs::read_dir(output).unwrap().count(), 0);
    assert_eq!(std::fs::read_dir(root.join("cache/v1")).unwrap().count(), 0);
}

fn verify_directory_conflict_output(root: &Path) {
    let sentinel = root.join("output").join("directory").join("keep.txt");
    assert_eq!(std::fs::read(sentinel).unwrap(), b"existing");
}

// Only the parent fixture supplies public control location, a trusted pin
// and the synthetic local code via stdin. No Ticket crosses this boundary
// other than the actual encrypted invitation connection.
#[test]
#[ignore = "child-only independent Core identity fixture"]
fn receiver_worker() {
    let address: SocketAddr = std::env::var("SENDMER_INVITE_TEST_ADDRESS")
        .unwrap()
        .parse()
        .unwrap();
    assert!(address.ip().is_loopback());
    let root = PathBuf::from(std::env::var_os("SENDMER_INVITE_TEST_ROOT").unwrap());
    let mode = std::env::var("SENDMER_INVITE_TEST_MODE").unwrap();
    assert!(
        matches!(
            mode.as_str(),
            "directory-conflict"
                | "directory-empty"
                | "directory-success"
                | "success"
                | "empty"
                | "wrong-size"
                | "wrong-root"
                | "bad-receipt"
                | "late-close"
                | "grant-success"
                | "resume-enabled-success"
                | "grant-replay"
                | "grant-forged"
                | "grant-disabled"
        ) || slot_wait::is_mode(&mode)
    );
    let mut input = Zeroizing::new(Vec::new());
    std::io::stdin().take(289).read_to_end(&mut input).unwrap();
    assert!((33..=288).contains(&input.len()));
    let pin: [u8; 32] = input[..32].try_into().unwrap();
    let code = ShortCode::parse(std::str::from_utf8(&input[32..]).unwrap()).unwrap();
    drop(input);
    let owner = Arc::new(ControlOwner::new().unwrap());
    let max_bytes = if slot_wait::is_mode(&mode) {
        slot_wait::SLOT_BYTES as u64
    } else {
        1024
    };
    if matches!(
        mode.as_str(),
        "directory-conflict" | "directory-empty" | "directory-success"
    ) {
        if mode == "directory-conflict" {
            let target = root.join("output").join("directory");
            std::fs::create_dir_all(&target).unwrap();
            std::fs::write(target.join("keep.txt"), b"existing").unwrap();
        }
        let reservation = owner
            .connect(address, &pin, &code)
            .unwrap()
            .confirm_directory(8, 4, 1024, 8 * 1024 * 1024, |_| Decision::Allow)
            .unwrap();
        let received = reservation.receive_directory(receive_options(&root), None);
        if mode == "directory-conflict" {
            assert!(received.is_err());
            verify_directory_conflict_output(&root);
            return;
        }
        let received = received.unwrap();
        assert!(received.result.file_path.ends_with("directory"));
        assert_eq!(received.receipt, Ok(()));
        if mode == "directory-empty" {
            verify_empty_directory_output(&root);
        } else {
            verify_directory_output(&root);
        }
        return;
    }
    let reservation = owner
        .connect(address, &pin, &code)
        .unwrap()
        .confirm(max_bytes, |_| Decision::Allow)
        .unwrap();
    if slot_wait::is_mode(&mode) {
        slot_wait::receive_worker(reservation, &root, &owner, &mode);
        return;
    }
    if matches!(
        mode.as_str(),
        "success" | "empty" | "late-close" | "resume-enabled-success"
    ) {
        let emitter: AppHandle = (mode == "late-close")
            .then(|| Arc::new(CloseOnCompleted(owner.clone())) as Arc<dyn EventEmitter>);
        let received = if mode == "resume-enabled-success" {
            reservation.receive_file_with_resume(receive_options(&root), emitter)
        } else {
            reservation.receive_file(receive_options(&root), emitter)
        }
        .unwrap();
        assert_eq!(received.result.file_path, root.join("output/payload.bin"));
        if mode == "late-close" {
            assert_eq!(received.receipt, Err(ControlError::Closed));
        } else {
            assert_eq!(received.receipt, Ok(()));
        }
        verify_output(&root, mode == "empty");
    } else if mode.starts_with("grant-") {
        grant_receive(reservation, &root, &mode);
    } else {
        negative_receive(reservation, &root, &mode);
    }
}

// Exercise the new live sender path with the original authenticated receiver
// and encrypted Ticket. This is NOT a resumed receive: the receiver fixture
// requests a grant before its first checked Core call. Production receiver
// recovery eligibility remains gated in the next slice.
fn grant_receive(reservation: ReceiverReservation<'_>, root: &Path, mode: &str) {
    let ReceiverReservation {
        authorization,
        mut wire,
    } = reservation;
    let opened = authorization
        .open_ticket(wire.read_envelope().unwrap())
        .unwrap();
    let mut request = opened.resume_request().unwrap();
    if mode == "grant-forged" {
        request[0] ^= 1;
    }
    wire.boundary().unwrap();
    wire.write(Kind::ResumeRequest, &request).unwrap();
    let grant = wire.read::<64>(Kind::ResumeGrant);
    if matches!(mode, "grant-forged" | "grant-disabled") {
        assert!(grant.is_err());
        assert_eq!(std::fs::read_dir(root.join("output")).unwrap().count(), 0);
        return;
    }
    opened
        .verify_resume_grant(&request, &grant.unwrap())
        .unwrap();
    wire.boundary().unwrap();
    if mode == "grant-replay" {
        wire.write(Kind::ResumeRequest, &request).unwrap();
        assert!(wire.read::<64>(Kind::ResumeGrant).is_err());
        assert_eq!(std::fs::read_dir(root.join("output")).unwrap().count(), 0);
        return;
    }
    let summary = opened.summary();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(sendmer::receive_expected_file(
        opened.ticket().unwrap(),
        receive_options(root),
        ReceiveFileExpectation {
            root_hash: summary.root_hash,
            size: summary.size,
        },
        None,
        None,
    ))
    .unwrap();
    verify_output(root, false);
    wire.write(Kind::Receipt, &opened.receipt().unwrap())
        .unwrap();
}

fn negative_receive(reservation: ReceiverReservation<'_>, root: &Path, mode: &str) {
    let ReceiverReservation {
        authorization,
        mut wire,
    } = reservation;
    let opened = authorization
        .open_ticket(wire.read_envelope().unwrap())
        .unwrap();
    let mut expected = ReceiveFileExpectation {
        root_hash: opened.summary().root_hash,
        size: opened.summary().size,
    };
    if mode == "wrong-size" {
        expected.size += 1;
    } else if mode == "wrong-root" {
        expected.root_hash[0] ^= 1;
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let result = rt.block_on(sendmer::receive_expected_file(
        opened.ticket().unwrap(),
        receive_options(root),
        expected,
        None,
        None,
    ));
    if mode == "bad-receipt" {
        assert!(result.is_ok());
        verify_output(root, false);
        wire.write(Kind::Receipt, &[0; 64]).unwrap();
    } else {
        assert!(result.is_err());
        assert_eq!(std::fs::read_dir(root.join("output")).unwrap().count(), 0);
    }
}

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Process {
    fn spawn(published: &PublishedControl<'_>, root: &Path, mode: &str) -> Self {
        let mut child = Self(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    // libtest omits the crate-name prefix from module_path!().
                    WORKER.split_once("::").unwrap().1,
                    "--ignored",
                    "--test-threads=1",
                    "--quiet",
                ])
                .env_remove("IROH_SECRET")
                .env(
                    "SENDMER_INVITE_TEST_ADDRESS",
                    published.local_addr().to_string(),
                )
                .env("SENDMER_INVITE_TEST_ROOT", root)
                .env("SENDMER_INVITE_TEST_MODE", mode)
                .stdin(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut stdin = child.0.stdin.take().unwrap();
        stdin.write_all(&published.offer().fingerprint()).unwrap();
        stdin
            .write_all(published.short_code().expose().as_bytes())
            .unwrap();
        drop(stdin);
        child
    }

    fn finish(&mut self) {
        let deadline = Instant::now() + WINDOW;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert!(status.success(), "independent receiver failed");
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn scenario(mode: &str) {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("payload.bin");
    std::fs::write(&path, if mode == "empty" { &[][..] } else { CONTENT }).unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), mode);
    let prepared = authenticate(&published)
        .prepare_file(path, options(), Some(events.clone()))
        .unwrap();
    let summary: FileSummary = prepared.summary();
    assert_eq!(
        summary.size,
        if mode == "empty" {
            0
        } else {
            CONTENT.len() as u64
        }
    );
    let reservation = prepared
        .confirm(|view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();
    let result = if (mode.starts_with("grant-") && mode != "grant-disabled")
        || mode == "resume-enabled-success"
    {
        reservation.deliver_with_resume()
    } else {
        reservation.deliver()
    };
    receiver.finish();
    let complete = matches!(
        mode,
        "success" | "empty" | "grant-success" | "resume-enabled-success"
    );
    if complete {
        assert_eq!(result, Ok(()));
    } else if matches!(mode, "bad-receipt" | "grant-forged") {
        assert_eq!(
            result,
            Err(ControlError::Admission(
                crate::invitation::admission::AdmissionError::Crypto(
                    crate::invitation::Error::Identity
                )
            ))
        );
    } else if mode == "grant-disabled" {
        assert_eq!(result, Err(ControlError::ResumeDisabled));
    } else if mode == "grant-replay" {
        assert_eq!(result, Err(ControlError::Frame));
    } else {
        assert_eq!(result, Err(ControlError::Closed));
    }
    events.terminal(complete);
    assert_eq!(owner.budget.shares(), 0);
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(
            crate::invitation::admission::AdmissionError::Used
        ))
    );
    if matches!(
        mode,
        "success"
            | "empty"
            | "late-close"
            | "bad-receipt"
            | "grant-success"
            | "resume-enabled-success"
    ) {
        verify_output(root.path(), mode == "empty");
    }
}

fn scenario_directory() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("directory");
    std::fs::create_dir(&path).unwrap();
    std::fs::create_dir(path.join("empty")).unwrap();
    std::fs::write(path.join("one.bin"), b"one").unwrap();
    std::fs::write(path.join("two.bin"), b"two").unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), "directory-success");
    let prepared = authenticate(&published)
        .prepare_directory(path, directory_options(), Some(events.clone()))
        .unwrap();
    let summary: DirectorySummary = prepared.directory_summary();
    assert_eq!(summary.entry_count, 3);
    assert_eq!(summary.file_count, 2);
    assert_eq!(summary.total_size_bytes, 6);
    let reservation = prepared
        .confirm_directory(|view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();
    let result = reservation.deliver();
    receiver.finish();
    assert_eq!(result, Ok(()));
    events.terminal(true);
    assert_eq!(owner.budget.shares(), 0);
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(
            crate::invitation::admission::AdmissionError::Used
        ))
    );
    verify_directory_output(root.path());
}

fn scenario_empty_directory() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("directory");
    std::fs::create_dir(&path).unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), "directory-empty");
    let prepared = authenticate(&published)
        .prepare_directory(path, directory_options(), Some(events.clone()))
        .unwrap();
    let summary: DirectorySummary = prepared.directory_summary();
    assert_eq!(summary.entry_count, 0);
    assert_eq!(summary.file_count, 0);
    assert_eq!(summary.total_size_bytes, 0);
    let reservation = prepared
        .confirm_directory(|view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();
    let result = reservation.deliver();
    receiver.finish();
    assert_eq!(result, Ok(()));
    events.terminal(true);
    assert_eq!(owner.budget.shares(), 0);
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(
            crate::invitation::admission::AdmissionError::Used
        ))
    );
    verify_empty_directory_output(root.path());
}

fn scenario_directory_conflict() {
    let owner = ControlOwner::new().unwrap();
    let published = listen(&owner);
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("directory");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("one.bin"), b"one").unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    let events = Arc::new(Events::default());
    let mut receiver = Process::spawn(&published, root.path(), "directory-conflict");
    let prepared = authenticate(&published)
        .prepare_directory(path, directory_options(), Some(events.clone()))
        .unwrap();
    let summary: DirectorySummary = prepared.directory_summary();
    let reservation = prepared
        .confirm_directory(|view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();
    let result = reservation.deliver();
    receiver.finish();
    assert!(result.is_err());
    events.terminal(false);
    assert_eq!(owner.budget.shares(), 0);
    assert_eq!(owner.budget.usage(), (0, 0));
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(
            crate::invitation::admission::AdmissionError::Used
        ))
    );
    verify_directory_conflict_output(root.path());
}

#[test]
fn real_independent_file_handoff_and_signed_receipt() {
    scenario("success");
    scenario("empty");
}

#[test]
fn real_independent_directory_handoff_and_signed_receipt() {
    scenario_directory();
}

#[test]
fn real_independent_empty_directory_handoff_and_signed_receipt() {
    scenario_empty_directory();
}

#[test]
fn existing_directory_target_rejects_without_replacing_contents() {
    scenario_directory_conflict();
}

#[test]
fn approved_root_and_exact_size_reject_before_export() {
    scenario("wrong-root");
    scenario("wrong-size");
}

#[test]
fn bad_or_unsent_receipt_preserves_committed_output() {
    scenario("bad-receipt");
    scenario("late-close");
}

#[test]
fn live_opt_in_signed_grant_retains_original_share_and_receipt() {
    scenario("grant-success");
}

#[test]
fn live_signed_grant_rejects_replay_forgery_and_disabled_policy() {
    scenario("grant-replay");
    scenario("grant-forged");
    scenario("grant-disabled");
}

#[test]
fn opted_in_receive_success_does_not_require_resume_grant() {
    scenario("resume-enabled-success");
}

mod slot_wait;
