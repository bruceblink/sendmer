//! Test-only process-wide pause. Holding the debugger attach breakpoint
//! suspends all threads, without modifying the child or its protocol.
//! The debugger thread owns the attachment and exits on error; Windows
//! then terminates only its attached, test-owned child (kill-on-exit).
use super::{Process, WINDOW};
use std::{
    io,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, DBG_CONTINUE, DBG_EXCEPTION_NOT_HANDLED, EXCEPTION_BREAKPOINT},
    System::Diagnostics::Debug::{
        CREATE_PROCESS_DEBUG_EVENT, ContinueDebugEvent, DEBUG_EVENT, DebugActiveProcess,
        DebugActiveProcessStop, DebugSetProcessKillOnExit, EXCEPTION_DEBUG_EVENT,
        EXIT_PROCESS_DEBUG_EVENT, LOAD_DLL_DEBUG_EVENT, WaitForDebugEvent,
    },
};

const ATTACH_WINDOW: Duration = Duration::from_secs(10);

pub(super) struct Pause {
    release: Option<Sender<()>>,
    debugger: Option<JoinHandle<io::Result<()>>>,
}

impl Pause {
    pub(super) fn attach(sender: &mut Process) -> Self {
        assert!(
            sender.0.try_wait().unwrap().is_none(),
            "test-owned sender exited"
        );
        let pid = sender.0.id();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let debugger = thread::spawn(move || hold_breakpoint(pid, ready_tx, release_rx));
        let mut pause = Self {
            release: Some(release),
            debugger: Some(debugger),
        };
        if let Err(error) = ready_rx.recv_timeout(ATTACH_WINDOW + Duration::from_secs(1)) {
            let outcome = pause.finish();
            panic!(
                "test-owned Windows sender did not reach attach breakpoint: {error}; {outcome:?}"
            );
        }
        pause
    }

    pub(super) fn resume(mut self) {
        self.finish()
            .expect("continue and detach test-owned sender");
    }

    fn finish(&mut self) -> io::Result<()> {
        // Closing the only sender releases the pending event, on success
        // and during unwinding. The debugger always joins before Child drop.
        drop(self.release.take());
        if let Some(debugger) = self.debugger.take() {
            debugger
                .join()
                .map_err(|_| io::Error::other("test debugger panicked"))?
        } else {
            Ok(())
        }
    }
}

impl Drop for Pause {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

fn checked(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn hold_breakpoint(pid: u32, ready: Sender<()>, release: Receiver<()>) -> io::Result<()> {
    // SAFETY: pid belongs to the live child spawned by this fixture. All
    // debugger operations run on this same helper thread. No other process
    // is attached. No child memory or thread context is read or modified.
    unsafe {
        checked(DebugActiveProcess(pid))?;
        checked(DebugSetProcessKillOnExit(1))?;
    }
    let deadline = Instant::now() + ATTACH_WINDOW;
    let event = loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "attach breakpoint"));
        }
        let mut event = DEBUG_EVENT::default();
        // SAFETY: writable initialized DEBUG_EVENT, finite wait, and the
        // active debug attachment is owned by this thread.
        unsafe {
            checked(WaitForDebugEvent(
                &mut event,
                remaining.as_millis().max(1) as u32,
            ))?;
            if event.dwProcessId != pid {
                return Err(io::Error::other("unexpected debug process"));
            }
            let mut status = DBG_CONTINUE;
            match event.dwDebugEventCode {
                CREATE_PROCESS_DEBUG_EVENT => {
                    let file = event.u.CreateProcessInfo.hFile;
                    if !file.is_null() {
                        checked(CloseHandle(file))?;
                    }
                }
                LOAD_DLL_DEBUG_EVENT => {
                    let file = event.u.LoadDll.hFile;
                    if !file.is_null() {
                        checked(CloseHandle(file))?;
                    }
                }
                EXCEPTION_DEBUG_EVENT => {
                    let exception = event.u.Exception;
                    if exception.dwFirstChance != 0
                        && exception.ExceptionRecord.ExceptionCode == EXCEPTION_BREAKPOINT
                    {
                        break event;
                    }
                    // Never swallow a different exception from the child.
                    status = DBG_EXCEPTION_NOT_HANDLED;
                }
                _ => {}
            }
            checked(ContinueDebugEvent(pid, event.dwThreadId, status))?;
            if event.dwDebugEventCode == EXIT_PROCESS_DEBUG_EVENT {
                return Err(io::Error::other("test-owned sender exited during attach"));
            }
        }
    };

    // All child threads are suspended while this event is pending. Only
    // now may the parent start the receiver's genuine idle-timeout wait.
    let _ = ready.send(());
    let released = release.recv_timeout(WINDOW);
    // SAFETY: event is this thread's outstanding attach breakpoint.
    unsafe {
        checked(ContinueDebugEvent(pid, event.dwThreadId, DBG_CONTINUE))?;
        checked(DebugActiveProcessStop(pid))?;
    }
    if released == Err(RecvTimeoutError::Timeout) {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "test pause release",
        ));
    }
    Ok(())
}
