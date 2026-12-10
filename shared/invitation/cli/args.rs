//! Explicit, local-only settings. Invalid arguments are never echoed.
use std::ffi::OsString;
use std::net::SocketAddr;
use std::num::NonZeroU64;
use std::path::PathBuf;
use std::str::FromStr;

pub fn help(program: &str, heading: &str) -> String {
    format!(
        "{heading}
Usage:
  {program} send <LISTEN_IP:PORT> <FILE> <MAX_BYTES> <IMPORT_MEMORY_BYTES> <TTL_SECONDS> [--direct] [--allow-resume] [--max-upload-rate <BYTES_PER_SECOND>]
  {program} receive <REMOTE_IP:PORT> <TRUSTED_PIN_HEX> <OUTPUT_DIR> <MAX_BYTES> [--direct]
      [--resume --cache-dir <ABSOLUTE_DIR> --download-idle-timeout-ms <MS>]
  {program} --help

Use a numeric, specific IP address. Port 0 is allowed only for send.
Pin: 64 hexadecimal digits obtained through an independently trusted channel.
TTL: 1..1800 seconds; byte limits must be nonzero.
--direct disables relays; both peers should select the same transport policy.
--max-upload-rate is an optional nonzero sender payload-byte/second limit.
Signed recovery is off by default. The sender may allow one signed resume.
The receiver must explicitly enable recovery, specify separate absolute output/cache
directories (neither may contain the other), and select an idle timeout of 1000..60000 ms. Each checked receive has one data
attempt in this mode. Recovery requires an eligible failure, verified partial
cache and the original sender's signed grant within the original invitation TTL.
Failed or cancelled receives can retain verified file data in the local cache.
The six-word code and both decisions are entered locally in a terminal.
No code, approval bypass, or Ticket parameter is accepted.

{notice}",
        notice = include_str!("../data/NOTICE.md")
    )
}

pub struct SendArgs {
    pub address: SocketAddr,
    pub source: PathBuf,
    pub max_bytes: NonZeroU64,
    pub import_memory: NonZeroU64,
    pub ttl_ms: u64,
    pub direct: bool,
    pub allow_resume: bool,
    pub upload_rate: Option<NonZeroU64>,
}

pub struct ReceiveArgs {
    pub address: SocketAddr,
    pub pin: [u8; 32],
    pub output: PathBuf,
    pub max_bytes: NonZeroU64,
    pub direct: bool,
    pub resume: Option<ResumeArgs>,
}

pub struct ResumeArgs {
    pub cache: PathBuf,
    pub idle_timeout_ms: u64,
}

pub enum Command {
    Help,
    Send(SendArgs),
    Receive(ReceiveArgs),
}

fn parse_value<T: FromStr>(arg: &OsString) -> Option<T> {
    arg.to_str()?.parse().ok()
}

fn address(arg: &OsString, listen: bool) -> Option<SocketAddr> {
    let address: SocketAddr = parse_value(arg)?;
    if address.ip().is_unspecified()
        || address.ip().is_multicast()
        || (!listen && address.port() == 0)
    {
        return None;
    }
    Some(address)
}

pub fn pin(input: &str) -> Option<[u8; 32]> {
    if input.len() != 64 || !input.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut result = [0; 32];
    for (index, byte) in result.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&input[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(result)
}

// The positional contract is unchanged. Only trailing explicit options
// are accepted; duplicates, misplaced options and unknown switches fail closed.
#[derive(Default)]
struct SendFlags {
    direct: bool,
    allow_resume: bool,
    upload_rate: Option<NonZeroU64>,
}

fn send_flags(args: &[OsString]) -> Option<SendFlags> {
    let mut flags = SendFlags::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.to_str()? {
            "--direct" if !flags.direct => flags.direct = true,
            "--allow-resume" if !flags.allow_resume => flags.allow_resume = true,
            "--max-upload-rate" if flags.upload_rate.is_none() => {
                flags.upload_rate = Some(parse_value(args.next()?)?);
            }
            _ => return None,
        }
    }
    Some(flags)
}

fn receive_flags(args: &[OsString]) -> Option<(bool, Option<ResumeArgs>)> {
    let (mut direct, mut resume) = (false, false);
    let mut cache = None;
    let mut idle = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.to_str()? {
            "--direct" if !direct => direct = true,
            "--resume" if !resume => resume = true,
            "--cache-dir" if cache.is_none() => {
                let path = PathBuf::from(args.next()?);
                if !path.is_absolute() {
                    return None;
                }
                cache = Some(path);
            }
            "--download-idle-timeout-ms" if idle.is_none() => {
                let value: u64 = parse_value(args.next()?)?;
                if !(1000..=60_000).contains(&value) {
                    return None;
                }
                idle = Some(value);
            }
            _ => return None,
        }
    }
    match (resume, cache, idle) {
        (false, None, None) => Some((direct, None)),
        (true, Some(cache), Some(idle_timeout_ms)) => Some((
            direct,
            Some(ResumeArgs {
                cache,
                idle_timeout_ms,
            }),
        )),
        _ => None,
    }
}

pub fn parse(args: &[OsString]) -> Option<Command> {
    if matches!(args, [arg] if arg == "--help" || arg == "-h") {
        return Some(Command::Help);
    }
    match args {
        [verb, addr, source, max, memory, ttl, flags @ ..] if verb == "send" => {
            let ttl: u64 = parse_value(ttl)?;
            if !(1..=1800).contains(&ttl) || source.is_empty() {
                return None;
            }
            let flags = send_flags(flags)?;
            Some(Command::Send(SendArgs {
                address: address(addr, true)?,
                source: source.into(),
                max_bytes: parse_value(max)?,
                import_memory: parse_value(memory)?,
                ttl_ms: ttl * 1000,
                direct: flags.direct,
                allow_resume: flags.allow_resume,
                upload_rate: flags.upload_rate,
            }))
        }
        [verb, addr, trusted, output, max, flags @ ..] if verb == "receive" => {
            let (direct, resume) = receive_flags(flags)?;
            let output = PathBuf::from(output);
            if output.as_os_str().is_empty() || (resume.is_some() && !output.is_absolute()) {
                return None;
            }
            Some(Command::Receive(ReceiveArgs {
                address: address(addr, false)?,
                pin: pin(trusted.to_str()?)?,
                output,
                max_bytes: parse_value(max)?,
                direct,
                resume,
            }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(input: &[&str]) -> Option<Command> {
        parse(&input.iter().map(OsString::from).collect::<Vec<_>>())
    }

    #[test]
    fn requires_explicit_limits_addresses_and_no_secret_parameters() {
        assert!(matches!(
            command(&["send", "127.0.0.1:0", "a", "1", "2", "1800", "--direct"]),
            Some(Command::Send(SendArgs {
                ttl_ms: 1_800_000,
                direct: true,
                ..
            }))
        ));
        for address in ["localhost:0", "0.0.0.0:0", "[::]:0", "224.0.0.1:9"] {
            assert!(command(&["send", address, "a", "1", "2", "1"]).is_none());
        }
        for limit in ["0", "-1", "18446744073709551616"] {
            assert!(command(&["send", "127.0.0.1:0", "a", limit, "2", "1"]).is_none());
        }
        for ttl in ["0", "1801", "18446744073709551615"] {
            assert!(command(&["send", "127.0.0.1:0", "a", "1", "2", ttl]).is_none());
        }
        assert!(command(&["send", "127.0.0.1:0", "a", "1", "2", "1", "--yes"]).is_none());
        assert!(
            command(&[
                "send",
                "127.0.0.1:0",
                "a",
                "1",
                "2",
                "1",
                "--code",
                "secret"
            ])
            .is_none()
        );
    }

    #[test]
    fn receive_requires_full_pin_and_nonzero_port() {
        let trusted = "aB".repeat(32);
        assert_eq!(pin(&trusted), Some([0xab; 32]));
        assert!(matches!(
            command(&["receive", "[::1]:1234", &trusted, "output", "1"]),
            Some(Command::Receive(ReceiveArgs { pin: value, .. })) if value == [0xab; 32]
        ));
        assert!(command(&["receive", "127.0.0.1:0", &trusted, "output", "1"]).is_none());
        assert!(command(&["receive", "127.0.0.1:1", "abcd", "output", "1"]).is_none());
        assert!(pin(&"g".repeat(64)).is_none());
        assert!(pin(&"é".repeat(32)).is_none());
    }

    #[test]
    fn recovery_requires_explicit_role_specific_options() {
        let send = ["send", "127.0.0.1:0", "a", "1", "2", "10"];
        assert!(matches!(
            command(&send),
            Some(Command::Send(SendArgs {
                allow_resume: false,
                ..
            }))
        ));
        for flags in [
            ["--allow-resume", "--direct"],
            ["--direct", "--allow-resume"],
        ] {
            let args = [send.as_slice(), &flags].concat();
            assert!(matches!(
                command(&args),
                Some(Command::Send(SendArgs {
                    allow_resume: true,
                    direct: true,
                    ..
                }))
            ));
        }
        for flags in [
            &["--resume"][..],
            &["--allow-resume", "--allow-resume"],
            &["--direct", "--direct"],
            &["--cache-dir", "cache"],
        ] {
            assert!(command(&[send.as_slice(), flags].concat()).is_none());
        }
    }

    #[test]
    fn receive_recovery_requires_complete_bounded_configuration() {
        let pin = "12".repeat(32);
        let output = std::env::temp_dir().join("sendmer-output");
        let cache = std::env::temp_dir().join("sendmer-cache");
        let output = output.to_str().unwrap();
        let cache = cache.to_str().unwrap();
        let recv = ["receive", "127.0.0.1:1", &pin, output, "1"];
        assert!(matches!(
            command(&recv),
            Some(Command::Receive(ReceiveArgs { resume: None, .. }))
        ));
        for timeout in ["1000", "60000"] {
            let flags = [
                "--cache-dir",
                cache,
                "--direct",
                "--download-idle-timeout-ms",
                timeout,
                "--resume",
            ];
            assert!(matches!(command(&[recv.as_slice(), &flags].concat()),
                Some(Command::Receive(ReceiveArgs { direct: true, resume: Some(ResumeArgs { idle_timeout_ms, .. }), .. })) if idle_timeout_ms == timeout.parse::<u64>().unwrap()));
        }
        for flags in [
            &["--resume"][..],
            &["--cache-dir", cache],
            &["--download-idle-timeout-ms", "1000"],
            &["--allow-resume"],
            &["--resume", "--cache-dir", cache],
            &[
                "--resume",
                "--cache-dir",
                cache,
                "--download-idle-timeout-ms",
                "0",
            ],
            &[
                "--resume",
                "--cache-dir",
                cache,
                "--download-idle-timeout-ms",
                "999",
            ],
            &[
                "--resume",
                "--cache-dir",
                cache,
                "--download-idle-timeout-ms",
                "60001",
            ],
            &[
                "--resume",
                "--cache-dir",
                cache,
                "--download-idle-timeout-ms",
                "18446744073709551616",
            ],
            &[
                "--resume",
                "--cache-dir",
                "relative",
                "--download-idle-timeout-ms",
                "1000",
            ],
            &[
                "--resume",
                "--resume",
                "--cache-dir",
                cache,
                "--download-idle-timeout-ms",
                "1000",
            ],
            &[
                "--resume",
                "--cache-dir",
                cache,
                "--cache-dir",
                cache,
                "--download-idle-timeout-ms",
                "1000",
            ],
            &[
                "--resume",
                "--cache-dir",
                cache,
                "--download-idle-timeout-ms",
                "1000",
                "--download-idle-timeout-ms",
                "1000",
            ],
        ] {
            assert!(command(&[recv.as_slice(), flags].concat()).is_none());
        }
        let relative = [
            "receive",
            "127.0.0.1:1",
            &pin,
            "relative",
            "1",
            "--resume",
            "--cache-dir",
            cache,
            "--download-idle-timeout-ms",
            "1000",
        ];
        assert!(command(&relative).is_none());
    }

    #[test]
    fn sender_upload_rate_reuses_nonzero_payload_limit() {
        let base = ["send", "127.0.0.1:0", "file", "1", "2", "120"];
        assert!(matches!(
            command(&base),
            Some(Command::Send(SendArgs {
                upload_rate: None,
                ..
            }))
        ));
        let flags = ["--max-upload-rate", "524288", "--allow-resume", "--direct"];
        assert!(matches!(
            command(&[base.as_slice(), &flags].concat()),
            Some(Command::Send(SendArgs { upload_rate: Some(rate), direct: true, allow_resume: true, .. }))
                if rate.get() == 524288
        ));
        for flags in [
            &["--max-upload-rate"][..],
            &["--max-upload-rate", "0"],
            &["--max-upload-rate", "18446744073709551616"],
            &["--max-upload-rate", "1", "--max-upload-rate", "2"],
        ] {
            assert!(command(&[base.as_slice(), flags].concat()).is_none());
        }
        let pin = "12".repeat(32);
        assert!(
            command(&[
                "receive",
                "127.0.0.1:1",
                &pin,
                "out",
                "1",
                "--max-upload-rate",
                "1"
            ])
            .is_none()
        );
    }
}
