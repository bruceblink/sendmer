//! Actual signed invitation recovery across independent processes.
//! The provider is a test-owned iroh router with controlled throttling, not
//! a substitute for the production prepared sender or an injected Core result.

use crate::invitation::admission::consent::{Decision, FileSummary};
use crate::invitation::control::{ControlError, ControlOwner, PublishedControl, SenderControl};
use crate::invitation::short_code::ShortCode;
#[path = "invitation_resume_tests/provider.rs"]
mod provider;

#[cfg(unix)]
#[path = "invitation_resume_tests/worker.rs"]
mod worker;

use provider::{Requests, fixture_provider, missing};
use sendmer::{
    EventEmitter, ReceiveCacheOptions, ReceiveOptions, ReceiveRetryPolicy, RelayModeOption,
    TransferErrorCode, TransferEventData, TransferEventEnvelope, TransferPhase,
};
use std::{
    io::{Read, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const BYTES: usize = 4 * 1024 * 1024 + 13;
const WINDOW: Duration = Duration::from_secs(35);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Success,
    RevokeBefore,
    RevokeAfterGrant,
    RevokeRunning,
    RevokeCommitted,
}

impl Mode {
    const fn name(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::RevokeBefore => "revoke-before",
            Self::RevokeAfterGrant => "revoke-after-grant",
            Self::RevokeRunning => "revoke-running",
            Self::RevokeCommitted => "revoke-committed",
        }
    }

    const fn blocks_second(self) -> bool {
        matches!(self, Self::RevokeBefore | Self::RevokeAfterGrant)
    }

    fn parse(value: &str) -> Self {
        [
            Self::Success,
            Self::RevokeBefore,
            Self::RevokeAfterGrant,
            Self::RevokeRunning,
            Self::RevokeCommitted,
        ]
        .into_iter()
        .find(|mode| mode.name() == value)
        .expect("known fixture mode")
    }
}

fn mark(root: &Path, name: &str) {
    std::fs::write(root.join(name), []).expect("fixture barrier");
}

fn wait(root: &Path, name: &str) {
    let deadline = Instant::now() + WINDOW;
    while !root.join(name).exists() {
        assert!(
            Instant::now() < deadline,
            "fixture barrier not reached: {name}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

// Markers are private fixture barriers only. They do not enter the protocol,
// grant eligibility, the Core return value or the verified ranges.
struct Events {
    root: PathBuf,
    mode: Mode,
    starts: AtomicUsize,
    terminals: Mutex<Vec<TransferEventEnvelope>>,
}

impl EventEmitter for Events {
    fn emit(&self, event: &TransferEventEnvelope) {
        if matches!(event.event, TransferEventData::Started) {
            let count = self.starts.fetch_add(1, Ordering::Relaxed) + 1;
            eprintln!("signed-resume mode={} core-start={count}", self.mode.name());
        }
        if !event.event.is_terminal() {
            return;
        }
        let mut terminals = self.terminals.lock().unwrap();
        terminals.push(event.clone());
        let count = terminals.len();
        drop(terminals);
        match &event.event {
            TransferEventData::Failed { error } => eprintln!(
                "signed-resume mode={} core-terminal={count} failed code={:?} phase={:?} retryable={}",
                self.mode.name(),
                error.code,
                error.phase,
                error.retryable
            ),
            TransferEventData::Completed => eprintln!(
                "signed-resume mode={} core-terminal={count} completed",
                self.mode.name()
            ),
            TransferEventData::Cancelled => eprintln!(
                "signed-resume mode={} core-terminal={count} cancelled",
                self.mode.name()
            ),
            _ => unreachable!("only terminal events are recorded"),
        }
        if count == 1 {
            assert!(matches!(&event.event, TransferEventData::Failed { error }
                if error.code == TransferErrorCode::Timeout
                && error.phase == TransferPhase::Transferring && error.retryable));
            mark(&self.root, "first-settled");
            // The parent independently reopens the actual cache after
            // cleanup and before the evidence-producing Core call returns.
            wait(&self.root, "continue-first");
        } else if count == 2 {
            mark(&self.root, "second-settled");
            if self.mode == Mode::RevokeCommitted {
                assert!(matches!(event.event, TransferEventData::Completed));
                wait(&self.root, "continue-second");
            }
        }
    }
}

#[test]
#[ignore = "child-only signed recovery fixture"]
fn resume_receiver_worker() {
    let root = PathBuf::from(std::env::var_os("SENDMER_RESUME_TEST_ROOT").unwrap());
    let mode = Mode::parse(&std::env::var("SENDMER_RESUME_TEST_MODE").unwrap());
    let address: SocketAddr = std::env::var("SENDMER_RESUME_TEST_ADDRESS")
        .unwrap()
        .parse()
        .unwrap();
    assert!(address.ip().is_loopback());
    let mut input = Zeroizing::new(Vec::new());
    std::io::stdin().take(289).read_to_end(&mut input).unwrap();
    assert!((33..=288).contains(&input.len()));
    let pin: [u8; 32] = input[..32].try_into().unwrap();
    let code = ShortCode::parse(std::str::from_utf8(&input[32..]).unwrap()).unwrap();
    drop(input);
    let owner = ControlOwner::new().unwrap();
    let reservation = owner
        .connect(address, &pin, &code)
        .unwrap()
        .confirm(BYTES as u64, |view| {
            assert_eq!(view.summary.size, BYTES as u64);
            Decision::Allow
        })
        .unwrap();
    let events = Arc::new(Events {
        root: root.clone(),
        mode,
        starts: AtomicUsize::new(0),
        terminals: Mutex::new(Vec::new()),
    });
    let options = ReceiveOptions {
        output_dir: Some(root.join("output")),
        receive_cache: Some(ReceiveCacheOptions::new(root.join("cache"))),
        relay_mode: RelayModeOption::Disabled,
        magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
        retry_policy: ReceiveRetryPolicy {
            download_retry_limit: 1,
            download_idle_timeout_ms: Some(2000),
            metadata_timeout_ms: Some(15000),
            connect_timeout_ms: Some(10000),
            ..Default::default()
        },
        ..Default::default()
    };
    let result = if mode == Mode::RevokeAfterGrant {
        reservation.receive_fixture_with_resume(options, Some(events.clone()), || {
            eprintln!("signed-resume mode={} grant-verified", mode.name());
            mark(&root, "grant-verified");
            wait(&root, "continue-grant");
        })
    } else {
        reservation.receive_file_with_resume(options, Some(events.clone()))
    };
    // Never format ReceivedFile, Ticket, error chains, or paths here.
    eprintln!(
        "signed-resume mode={} result-error={:?} starts={} terminals={}",
        mode.name(),
        result.as_ref().err(),
        events.starts.load(Ordering::Relaxed),
        events.terminals.lock().unwrap().len()
    );
    match mode {
        Mode::Success | Mode::RevokeCommitted => {
            let received = result.unwrap();
            assert_eq!(received.result.file_path, root.join("output/payload.bin"));
            assert_eq!(
                received.receipt,
                if mode == Mode::Success {
                    Ok(())
                } else {
                    Err(ControlError::Closed)
                }
            );
            assert_eq!(
                std::fs::read(received.result.file_path).unwrap(),
                vec![0x71; BYTES]
            );
            assert_eq!(std::fs::read_dir(root.join("cache/v1")).unwrap().count(), 0);
        }
        Mode::RevokeBefore => {
            assert!(matches!(
                result,
                Err(ControlError::Closed | ControlError::Core)
            ));
            assert!(!root.join("output/payload.bin").exists());
        }
        Mode::RevokeAfterGrant => {
            assert!(matches!(result, Err(ControlError::Closed)));
            assert!(!root.join("output/payload.bin").exists());
        }
        Mode::RevokeRunning => {
            assert!(matches!(result, Err(ControlError::Core)));
            assert!(!root.join("output/payload.bin").exists());
        }
    }
    let starts = events.starts.load(Ordering::Relaxed);
    assert_eq!(starts, if mode.blocks_second() { 1 } else { 2 });
    let terminals = events.terminals.lock().unwrap();
    if mode.blocks_second() {
        assert_eq!(terminals.len(), 1);
    } else {
        assert_eq!(terminals.len(), 2);
        assert_ne!(terminals[0].session_id, terminals[1].session_id);
        if mode == Mode::RevokeRunning {
            assert!(
                matches!(&terminals[1].event, TransferEventData::Cancelled)
                    || matches!(&terminals[1].event, TransferEventData::Failed { error }
                    if error.retryable && matches!(error.code, TransferErrorCode::TransferInterrupted | TransferErrorCode::ConnectionFailed))
            );
        } else {
            assert!(matches!(terminals[1].event, TransferEventData::Completed));
        }
    }
    drop(terminals);
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Process {
    fn spawn(published: &PublishedControl<'_>, root: &Path, mode: Mode) -> Self {
        let worker = concat!(module_path!(), "::resume_receiver_worker");
        let mut child = Self(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    worker.split_once("::").unwrap().1,
                    "--ignored",
                    "--test-threads=1",
                    "--quiet",
                    "--nocapture",
                ])
                .env_remove("IROH_SECRET")
                .env_remove("SENDMER_DISABLE_RECOVERY_SNAPSHOT")
                .env("SENDMER_RESUME_TEST_ROOT", root)
                .env("SENDMER_RESUME_TEST_MODE", mode.name())
                .env(
                    "SENDMER_RESUME_TEST_ADDRESS",
                    published.local_addr().to_string(),
                )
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

    // A child that already exited cannot reach another barrier. Report the
    // actual exit status instead of masking it behind the parent deadline.
    fn wait_barrier(&mut self, root: &Path, name: &str) {
        let deadline = Instant::now() + WINDOW;
        while !root.join(name).exists() {
            if let Some(status) = self.0.try_wait().unwrap() {
                // Check again: the child may have marked it just before exit.
                assert!(
                    root.join(name).exists(),
                    "receiver exited before fixture barrier {name}: {status}"
                );
                return;
            }
            assert!(
                Instant::now() < deadline,
                "fixture barrier not reached: {name}"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn finish(&mut self) {
        let deadline = Instant::now() + WINDOW;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert!(status.success(), "independent recovery receiver failed");
                return;
            }
            assert!(Instant::now() < deadline, "receiver did not settle");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn authenticate<'a>(published: &'a PublishedControl<'_>) -> SenderControl<'a> {
    let deadline = Instant::now() + WINDOW;
    loop {
        assert!(Instant::now() < deadline);
        if let Some(incoming) = published.poll().unwrap() {
            return incoming.authenticate().unwrap();
        }
        thread::sleep(Duration::from_millis(10));
    }
}

struct RevokeOnPanic<'a, 'b>(&'a PublishedControl<'b>);

impl Drop for RevokeOnPanic<'_, '_> {
    fn drop(&mut self) {
        if thread::panicking() {
            let _ = self.0.revoke();
        }
    }
}

fn advance_or_revoke(
    published: &PublishedControl<'_>,
    root: &Path,
    mode: Mode,
    child: &mut Process,
) {
    if mode == Mode::RevokeBefore {
        published.revoke().unwrap();
        return;
    }
    mark(root, "continue-first");
    match mode {
        Mode::RevokeAfterGrant => {
            child.wait_barrier(root, "grant-verified");
            assert!(!root.join("second-settled").exists());
            published.revoke().unwrap();
        }
        Mode::RevokeRunning => {
            child.wait_barrier(root, "second-stalled");
            assert!(!root.join("second-settled").exists());
            published.revoke().unwrap();
        }
        Mode::RevokeCommitted => {
            child.wait_barrier(root, "second-settled");
            published.revoke().unwrap();
        }
        _ => {}
    }
}

fn scenario(mode: Mode) {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    std::fs::create_dir(root.path().join("provider")).unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let records = Requests::default();
    let (router, ticket, observer) =
        rt.block_on(fixture_provider(root.path(), mode, records.clone()));
    let owner = ControlOwner::new().unwrap();
    let published = owner
        .listen("127.0.0.1:0".parse().unwrap(), 120_000)
        .unwrap();
    let mut child = Process::spawn(&published, root.path(), mode);
    let reservation = authenticate(&published)
        .confirm(
            FileSummary {
                root_hash: *ticket.hash().as_bytes(),
                size: BYTES as u64,
            },
            |_| Decision::Allow,
        )
        .unwrap();

    let (verified, expected) = thread::scope(|scope| {
        let _guard = RevokeOnPanic(&published);
        let router_ref = &router;
        let ticket_text = Zeroizing::new(ticket.to_string().into_bytes());
        let delivery = scope.spawn(move || {
            reservation.deliver_fixture_with_resume(ticket_text, || {
                if router_ref.is_shutdown() {
                    Err(ControlError::Closed)
                } else {
                    Ok(())
                }
            })
        });
        child.wait_barrier(root.path(), "first-settled");
        // The child is paused at a trusted local test barrier after the real
        // first cleanup. No child store is open while we inspect this cache.
        let (verified, expected) = rt.block_on(missing(root.path(), &ticket));
        eprintln!(
            "signed-resume mode={} first-reopened-bytes={verified}",
            mode.name()
        );
        assert!(verified >= 512 * 1024);
        assert!(!root.path().join("output/payload.bin").exists());
        advance_or_revoke(&published, root.path(), mode, &mut child);
        let result = delivery.join().unwrap();
        assert_eq!(
            result,
            if mode == Mode::Success {
                Ok(())
            } else {
                Err(ControlError::Revoked)
            }
        );
        rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(10), router.shutdown())
                .await
                .unwrap()
                .unwrap();
        });
        mark(root.path(), "continue-first");
        mark(root.path(), "continue-grant");
        mark(root.path(), "continue-second");
        (verified, expected)
    });
    child.finish();
    let requests = records.lock().unwrap();
    if mode.blocks_second() {
        assert_eq!(
            requests.len(),
            1,
            "observed revocation must prevent a second data request"
        );
    } else {
        assert_eq!(
            requests.len(),
            2,
            "one original and one resumed data request"
        );
        assert!(
            requests[1] == expected,
            "resumed request must equal actual reopened missing ranges"
        );
    }
    drop(requests);
    if matches!(
        mode,
        Mode::RevokeBefore | Mode::RevokeAfterGrant | Mode::RevokeRunning
    ) {
        let (retained, _) = rt.block_on(missing(root.path(), &ticket));
        assert!(retained >= verified);
        assert!(!root.path().join("output/payload.bin").exists());
    }
    assert_eq!(
        published.revoke(),
        Err(ControlError::Admission(if mode == Mode::Success {
            crate::invitation::admission::AdmissionError::Used
        } else {
            crate::invitation::admission::AdmissionError::Revoked
        }))
    );
    observer.abort();
    let _ = rt.block_on(observer);
}

#[test]
fn real_signed_resume_recovers_exact_missing_ranges() {
    scenario(Mode::Success);
}

#[test]
fn real_signed_resume_revoke_before_grant_blocks_second_core() {
    scenario(Mode::RevokeBefore);
}

#[test]
fn real_signed_resume_revoked_after_verified_grant_blocks_second_core() {
    scenario(Mode::RevokeAfterGrant);
}

#[test]
fn real_signed_resume_revoke_running_preserves_partial_cache() {
    scenario(Mode::RevokeRunning);
}

#[test]
fn real_signed_resume_revoke_after_commit_preserves_output() {
    scenario(Mode::RevokeCommitted);
}
