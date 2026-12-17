//! Test-only process-wide pause implemented by a child PowerShell debugger.
//! Rust remains safe-code-only under the invitation adapter lint policy.
//! The debugger attaches only to the sender child owned by this fixture.

use super::{Process, WINDOW};
use std::{
    fs, io,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const ATTACH_WINDOW: Duration = Duration::from_secs(15);
const SCRIPT: &str = include_str!("windows_pause.ps1");

pub(super) struct Pause {
    debugger: Option<Child>,
    ready: std::path::PathBuf,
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
        let mut debugger = Command::new("powershell.exe")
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
        let deadline = Instant::now() + ATTACH_WINDOW;
        while !ready.is_file() {
            if let Ok(Some(status)) = debugger.try_wait() {
                let detail =
                    fs::read_to_string(&error).unwrap_or_else(|_| format!("exit {status}"));
                panic!("Windows sender debugger exited before attach: {detail}");
            }
            assert!(
                Instant::now() < deadline,
                "Windows sender debugger attach timed out"
            );
            thread::sleep(Duration::from_millis(20));
        }
        Self {
            debugger: Some(debugger),
            ready,
            release,
            error,
        }
    }

    pub(super) fn resume(mut self) {
        self.finish()
            .expect("continue and detach test-owned sender");
    }

    fn finish(&mut self) -> io::Result<()> {
        fs::write(&self.release, b"continue")?;
        let Some(mut debugger) = self.debugger.take() else {
            return Ok(());
        };
        let deadline = Instant::now() + WINDOW;
        loop {
            if let Some(status) = debugger.try_wait()? {
                if status.success() {
                    return Ok(());
                }
                let detail = fs::read_to_string(&self.error)
                    .unwrap_or_else(|_| format!("debugger exited with {status}"));
                return Err(io::Error::other(detail));
            }
            if Instant::now() >= deadline {
                let _ = debugger.kill();
                let _ = debugger.wait();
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
