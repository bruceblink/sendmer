//! Explicit, local-only settings. Invalid arguments are never echoed.
use std::ffi::OsString;
use std::net::SocketAddr;
use std::num::NonZeroU64;
use std::path::PathBuf;
use std::str::FromStr;

pub const HELP: &str = "Unfrozen interactive invitation candidate (not the released sendmer CLI).
Usage:
  sendmer-invitation-candidate send <LISTEN_IP:PORT> <FILE> <MAX_BYTES> <IMPORT_MEMORY_BYTES> <TTL_SECONDS> [--direct]
  sendmer-invitation-candidate receive <REMOTE_IP:PORT> <TRUSTED_PIN_HEX> <OUTPUT_DIR> <MAX_BYTES> [--direct]
  sendmer-invitation-candidate --help

Use a numeric, specific IP address. Port 0 is allowed only for send.
Pin: 64 hexadecimal digits obtained through an independently trusted channel.
TTL: 1..1800 seconds; byte limits must be nonzero.
--direct disables relays; both peers should select the same transport policy.
The six-word code and both decisions are entered locally in a terminal.
No code, approval bypass, or Ticket parameter is accepted.";

pub struct SendArgs {
    pub address: SocketAddr,
    pub source: PathBuf,
    pub max_bytes: NonZeroU64,
    pub import_memory: NonZeroU64,
    pub ttl_ms: u64,
    pub direct: bool,
}

pub struct ReceiveArgs {
    pub address: SocketAddr,
    pub pin: [u8; 32],
    pub output: PathBuf,
    pub max_bytes: NonZeroU64,
    pub direct: bool,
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

pub fn parse(args: &[OsString]) -> Option<Command> {
    if matches!(args, [arg] if arg == "--help" || arg == "-h") {
        return Some(Command::Help);
    }
    let (args, direct) = match args.split_last() {
        Some((last, rest)) if last == "--direct" => (rest, true),
        _ => (args, false),
    };
    match args {
        [verb, addr, source, max, memory, ttl] if verb == "send" => {
            let ttl: u64 = parse_value(ttl)?;
            if !(1..=1800).contains(&ttl) || source.is_empty() {
                return None;
            }
            Some(Command::Send(SendArgs {
                address: address(addr, true)?,
                source: source.into(),
                max_bytes: parse_value(max)?,
                import_memory: parse_value(memory)?,
                ttl_ms: ttl * 1000,
                direct,
            }))
        }
        [verb, addr, trusted, output, max] if verb == "receive" => {
            if output.is_empty() {
                return None;
            }
            Some(Command::Receive(ReceiveArgs {
                address: address(addr, false)?,
                pin: pin(trusted.to_str()?)?,
                output: output.into(),
                max_bytes: parse_value(max)?,
                direct,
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
}
