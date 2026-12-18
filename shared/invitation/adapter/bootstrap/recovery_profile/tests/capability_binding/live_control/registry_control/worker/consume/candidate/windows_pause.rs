//! Test-only process-wide pause implemented by a child PowerShell debugger.
//! Rust remains safe-code-only under the invitation adapter lint policy.
//! The debugger attaches only to the sender child owned by this fixture.

use super::{Process, WINDOW};
use std::{
    fs, io,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const ATTACH_WINDOW: Duration = Duration::from_secs(15);
const SCRIPT: &str = include_str!("windows_pause.ps1");

pub(super) struct Pause {
    debugger: Option<Process>,
    release: std::path::PathBuf,
    error: std::path::PathBuf,
}

impl Pause {
    pub(super) fn attach(sender: &mut Process, root: &Path) -> Self {
        assert!(
            sender.0.try_wait().unwrap().is_none(),
            "test-owned sender exited"
        );
        let dir = root.join("windows-debugger");
        fs::create_dir_all(&dir).unwrap();
        let script_path = dir.join("pause.ps1");
        let ready = dir.join("ready");
        let release = dir.join("release");
        let error = dir.join("error");
        fs::write(&script_path, SCRIPT).unwrap();
        let debugger = Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script_path)
            .args([
                "-ProcessId",
                &sender.0.id().to_string(),
                "-ReadyPath",
                ready.to_str().unwrap(),
                "-ReleasePath",
                release.to_str().unwrap(),
                "-ErrorPath",
                error.to_str().unwrap(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|error| panic!("spawn test-owned PowerShell debugger: {error}"));
        // Child does not reap on Drop. Own the debugger before checking
        // readiness so launch failures and unwinding cannot strand it.
        let mut debugger = Process(debugger);
        wait_ready(&mut debugger, &ready, &error, ATTACH_WINDOW)
            .unwrap_or_else(|error| panic!("Windows sender debugger attach failed: {error}"));
        Self {
            debugger: Some(debugger),
            release,
            error,
        }
    }

    pub(super) fn resume(mut self) {
        self.finish()
            .expect("continue and detach test-owned sender");
    }

    fn finish(&mut self) -> io::Result<()> {
        let Some(mut debugger) = self.debugger.take() else {
            return Ok(());
        };
        fs::write(&self.release, b"continue")?;
        let deadline = Instant::now() + WINDOW;
        loop {
            if let Some(status) = debugger.0.try_wait()? {
                if status.success() {
                    return Ok(());
                }
                let detail = fs::read_to_string(&self.error)
                    .unwrap_or_else(|_| format!("debugger exited with {status}"));
                return Err(io::Error::other(detail));
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Windows sender debugger did not detach",
                ));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Pause {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

fn wait_ready(
    debugger: &mut Process,
    ready: &Path,
    error: &Path,
    timeout: Duration,
) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    while !ready.is_file() {
        if let Some(status) = debugger.0.try_wait()? {
            let detail = fs::read_to_string(error).unwrap_or_else(|_| format!("exit {status}"));
            return Err(io::Error::other(detail));
        }
        if Instant::now() >= deadline {
            // A test-owned debugger may already have attached to the sender.
            // Kill and join it before reporting the failed barrier.
            let _ = debugger.0.kill();
            debugger.0.wait()?;
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Windows sender debugger attach timed out",
            ));
        }
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

#[test]
fn attach_timeout_joins_owned_helper() {
    let root = tempfile::tempdir().unwrap();
    let mut helper = Process(
        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Sleep -Seconds 60",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let result = wait_ready(
        &mut helper,
        &root.path().join("never-ready"),
        &root.path().join("error"),
        Duration::from_millis(100),
    );
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert!(helper.0.try_wait().unwrap().is_some());
}
