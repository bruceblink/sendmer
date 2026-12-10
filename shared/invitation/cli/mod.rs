//! Shared opt-in terminal interaction, independent of the binary entry point.
#![forbid(unsafe_code)]
#![warn(clippy::all, clippy::nursery)]
mod args;
mod recovery_status;
mod terminal;

use crate::invitation::{
    admission::AdmissionError,
    control::{ControlError, ControlOwner},
};
use args::{Command, ReceiveArgs, SendArgs};
use sendmer::{
    AddrInfoOptions, ReceiveCacheOptions, ReceiveOptions, ReceiveRetryPolicy, RelayModeOption,
    SendOptions,
};
use std::io;
use std::process::ExitCode;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

#[derive(Clone, Copy)]
enum Failure {
    Usage,
    Terminal,
    Denied,
    Failed,
    ResumeDisabled,
    Committed,
    Interrupted,
}

type Outcome = Result<(), Failure>;

impl From<ControlError> for Failure {
    fn from(error: ControlError) -> Self {
        match error {
            ControlError::Admission(AdmissionError::Rejected) => Self::Denied,
            ControlError::ResumeDisabled => Self::ResumeDisabled,
            _ => Self::Failed,
        }
    }
}

impl From<io::Error> for Failure {
    fn from(_: io::Error) -> Self {
        Self::Terminal
    }
}

impl Failure {
    const fn status(self) -> u8 {
        match self {
            Self::Usage => 2,
            Self::Terminal | Self::Denied => 3,
            Self::Failed | Self::ResumeDisabled => 4,
            Self::Committed => 5,
            Self::Interrupted => 130,
        }
    }

    const fn message(self) -> &'static str {
        match self {
            Self::Usage => "Invalid arguments. Use --help.",
            Self::Terminal => "Interactive terminal required; input or output unavailable.",
            Self::Denied => "Invitation rejected; no authorization.",
            Self::Failed => "Invitation failed or expired; completion not verified.",
            Self::ResumeDisabled => {
                "Signed recovery request refused by local policy; completion not verified."
            }
            Self::Committed => "File committed; receipt not sent. Sender completion is unverified.",
            Self::Interrupted => "Interrupted; invitation closed.",
        }
    }
}

const fn relay(direct: bool) -> RelayModeOption {
    if direct {
        RelayModeOption::Disabled
    } else {
        RelayModeOption::Default
    }
}

fn send(args: SendArgs, owner: &ControlOwner, stopped: &AtomicBool) -> Outcome {
    let metadata = std::fs::symlink_metadata(&args.source).map_err(|_| Failure::Failed)?;
    if !metadata.is_file() || metadata.len() > args.max_bytes.get() {
        return Err(Failure::Failed);
    }
    let publication = owner.listen(args.address, args.ttl_ms)?;
    terminal::message(&format!("Control address: {}", publication.local_addr()))?;
    terminal::message(&format!(
        "Trusted pin: {}",
        terminal::hex(&publication.offer().fingerprint())
    ))?;
    terminal::message("Verify this full pin through an independently trusted channel.")?;
    terminal::message(&format!(
        "Six-word code (secret; do not log): {}",
        publication.short_code().expose()
    ))?;
    terminal::message("Waiting for one authenticated peer...")?;
    let incoming = loop {
        if stopped.load(Ordering::Acquire) {
            return Err(Failure::Interrupted);
        }
        if let Some(incoming) = publication.poll()? {
            break incoming;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let prepared = incoming.authenticate()?.prepare_file(
        args.source,
        SendOptions {
            relay_mode: relay(args.direct),
            ticket_type: if args.direct {
                AddrInfoOptions::Addresses
            } else {
                AddrInfoOptions::RelayAndAddresses
            },
            max_total_size_bytes: Some(args.max_bytes),
            max_import_memory_bytes: Some(args.import_memory),
            max_upload_rate_bytes_per_sec: args.upload_rate,
            ..Default::default()
        },
        None,
    )?;
    let policy = if args.allow_resume {
        "Local policy: allow one signed recovery request for this approved file."
    } else {
        "Local policy: signed recovery disabled."
    };
    let reserved = prepared.confirm(|view| terminal::decide(view, stopped, policy))?;
    if args.allow_resume {
        reserved.deliver_with_resume()?;
    } else {
        reserved.deliver()?;
    }
    let _ = terminal::message("Verified signed receipt; sender completed.");
    Ok(())
}

fn receive(args: ReceiveArgs, owner: &ControlOwner, stopped: &AtomicBool) -> Outcome {
    // Validate local settings before asking for the code or opening a
    // connection. Never create the cache until an authorized Core receive.
    let mut options = ReceiveOptions {
        output_dir: Some(args.output),
        relay_mode: relay(args.direct),
        ..Default::default()
    };
    let recovery = args.resume.is_some();
    if let Some(resume) = args.resume {
        let cache = ReceiveCacheOptions::new(resume.cache);
        options.receive_cache = Some(cache);
        sendmer::validate_receive_recovery_paths(&options).map_err(|_| Failure::Usage)?;
        options.retry_policy = ReceiveRetryPolicy {
            download_retry_limit: 1,
            download_idle_timeout_ms: Some(resume.idle_timeout_ms),
            ..Default::default()
        };
    }
    let policy = if recovery {
        "Local policy: request at most one signed recovery. Verified partial data may remain in the selected cache after failure or cancellation."
    } else {
        "Local policy: signed recovery disabled."
    };
    let code = terminal::code(stopped).ok_or(Failure::Denied)?;
    let peer = owner.connect(args.address, &args.pin, &code)?;
    drop(code);
    let reservation = peer.confirm(args.max_bytes.get(), |view| {
        terminal::decide(view, stopped, policy)
    })?;
    let received = if recovery {
        reservation
            .receive_file_with_resume(options, Some(Arc::new(recovery_status::RecoveryStatus)))
    } else {
        reservation.receive_file(options, None)
    }?;
    // Successful export is authoritative even if the receipt fails.
    // Never print remote-controlled paths, Ticket or raw errors.
    if received.receipt.is_err() {
        return Err(Failure::Committed);
    }
    // An output failure cannot relabel an already committed file.
    let _ =
        terminal::message("File committed; signed receipt sent (remote settlement unverified).");
    Ok(())
}

fn run(command: Command, program: &str, heading: &str) -> Outcome {
    if matches!(command, Command::Help) {
        return terminal::message(&args::help(program, heading)).map_err(Into::into);
    }
    if !terminal::interactive() {
        return Err(Failure::Terminal);
    }
    let owner = Arc::new(ControlOwner::new()?);
    let stopped = Arc::new(AtomicBool::new(false));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Failure::Failed)?;
    let worker_owner = owner.clone();
    let worker_stop = stopped.clone();
    runtime.block_on(async {
        use std::{
            future::{Future, poll_fn},
            task::Poll,
        };
        let signal = tokio::signal::ctrl_c();
        tokio::pin!(signal);
        let initial = poll_fn(|cx| Poll::Ready(signal.as_mut().poll(cx))).await;
        match initial {
            Poll::Ready(Ok(())) => return Err(Failure::Interrupted),
            Poll::Ready(Err(_)) => return Err(Failure::Failed),
            Poll::Pending => {}
        }
        let mut worker = tokio::task::spawn_blocking(move || match command {
            Command::Send(args) => send(args, &worker_owner, &worker_stop),
            Command::Receive(args) => receive(args, &worker_owner, &worker_stop),
            Command::Help => unreachable!(),
        });
        tokio::select! {
            biased;
            signal = &mut signal => {
                stopped.store(true, Ordering::Release);
                let _ = owner.close();
                // Never detach a running Core operation or relabel committed output.
                match worker.await.map_err(|_| Failure::Failed)? {
                    Ok(()) => Ok(()),
                    Err(Failure::Committed) => Err(Failure::Committed),
                    Err(_) if signal.is_ok() => Err(Failure::Interrupted),
                    Err(_) => Err(Failure::Failed),
                }
            }
            result = &mut worker => result.map_err(|_| Failure::Failed)?,
        }
    })
}

pub fn entry(
    input: impl IntoIterator<Item = std::ffi::OsString>,
    program: &str,
    heading: &str,
) -> ExitCode {
    let input: Vec<_> = input.into_iter().collect();
    let result = args::parse(&input)
        .ok_or(Failure::Usage)
        .and_then(|command| run(command, program, heading));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = terminal::message(error.message());
            ExitCode::from(error.status())
        }
    }
}
