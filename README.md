# Sendmer [![][img_crates]][crates] [![][img_doc]][doc]

English | [中文](README_ZH.md)

Sendmer is a small CLI and reusable Rust library for sending files and directories over the internet with [iroh](https://crates.io/crates/iroh) and [iroh-blobs](https://crates.io/crates/iroh-blobs).

It is based on [n0-computer/sendme v0.31.0](https://github.com/n0-computer/sendme/commit/6e50167a8a4d45736179cce3d8d5fd803c87c24e), with a codebase that has been gradually reorganized into a clearer library + CLI structure.

## Features

- Send a file or an entire directory with a single command
- NAT traversal and hole punching via iroh, with relay fallback when needed
- Verified streaming with blake3 through `iroh-blobs`
- Reusable Rust API via canonical `send_handle(path, options)` and `receive(ticket, options)` entry points
- Optional event and cancellation adapters remain available for GUI and service integrations
- Versioned transfer events with ordered sessions and structured errors
- Optional shared sender upload limit, CLI progress output, and clipboard helper
- Optional TM1 transfer manifest for empty directories and portable file metadata
- Optional interactive single-file invitations with a six-word code, an independently trusted fingerprint, explicit consent, and opt-in signed recovery

sendmer uses 256-bit node IDs, so tickets remain valid even if IP addresses change during a session. Connections are encrypted with TLS.

## Installation

The pinned examples below target the [published immutable v0.14.1 release](https://github.com/bruceblink/sendmer/releases/tag/v0.14.1). A development branch is not a release. Directory invitations and discovery adapters under development are not released capabilities. See the [deployment and installation handbook](docs/DEPLOYMENT.md) for supported targets, verification and rollback.

### Windows (PowerShell)

```powershell
# Pin both the installer and the release version
$env:SENDMER_VERSION="v0.14.1"
iwr https://raw.githubusercontent.com/bruceblink/sendmer/v0.14.1/install.ps1 -useb | iex
```

For Git Bash, MSYS2, or Cygwin, use the shell installer instead. It requires `unzip` and installs the same Windows x86_64 MSVC asset as PowerShell. The GNU target is a separate verified manual-download asset:

```bash
export SENDMER_VERSION=v0.14.1
curl -fsSL https://raw.githubusercontent.com/bruceblink/sendmer/v0.14.1/install.sh | bash
```

The installer verifies the archive, SBOM, and SLSA provenance with Sigstore
before extraction. It downloads the pinned Cosign verifier and verifies its
SHA-256. `SENDMER_VERSION` is required. Set `SENDMER_ALLOW_LATEST=1` only when
following the latest release is intentional.

Default install path:

```powershell
C:\Users\<username>\.sendmer\bin\sendmer.exe
```

After installation:

- Add `$InstallDir` to `PATH` if needed
- Restart your terminal
- Run `sendmer --help`

### Linux / macOS

The prebuilt macOS release supports Apple Silicon (ARM64) only. Run the installer in a native ARM64 shell; Intel and Rosetta x86_64 targets are unsupported.

```bash
export SENDMER_VERSION=v0.14.1
curl -fsSL https://raw.githubusercontent.com/bruceblink/sendmer/v0.14.1/install.sh | bash
```

The installer verifies the archive, SBOM, and SLSA provenance before
installation. It downloads the pinned Cosign verifier and verifies its
SHA-256. `SENDMER_VERSION` is required. Set `SENDMER_ALLOW_LATEST=1` only when
following the latest release is intentional.

Default install path:

```bash
~/.sendmer/bin/sendmer
```

If needed, add it to your shell profile:

```bash
export PATH="$HOME/.sendmer/bin:$PATH"
```

Then verify:

```bash
sendmer --help
```

### Cargo

```bash
cargo install sendmer --version 0.14.1 --locked --all-features
```

## Usage

The usual commands need only a path or a ticket. Use `sendmer send -h` or
`sendmer receive -h` for the short help. Use `--help` instead of `-h` to see all
advanced options. Existing options and their defaults remain unchanged.

### Interactive single-file invitations (v0.14.1)

The release build includes the optional `invitation` Cargo feature. For a source build:

```bash
cargo build --locked --features invitation --bin sendmer
sendmer invite --help
```

Both peers need interactive terminals. This is a single regular file transfer,
not directory sharing, automatic discovery or a password-only remote access service.
The following example uses IPv4 loopback for two terminals on one host.
For two hosts, replace the listen address with a specific reachable local IP
and give the receiver the reachable control address printed by the sender.

```bash
sendmer invite send 127.0.0.1:0 ./payload.bin 1048576 1048576 300 --direct
```

The last three positional values are the maximum file bytes, import memory
bytes and invitation lifetime (seconds). Port 0 lets the sender choose a port.
Use the printed address, and verify the full 64-hex-digit sender fingerprint
via an independently trusted channel. Do not trust a fingerprint merely
because it arrived together with the short code. Share the generated six-word
code privately; enter it only at the receiver's hidden prompt.

```bash
sendmer invite receive '<REMOTE_IP:PORT>' '<TRUSTED_PIN_HEX>' ./output 1048576 --direct
```

Review the authenticated peer, file size and TM1 root on both terminals.
Each peer must enter a fresh `ALLOW` after its own confirmation prompt.
The sender succeeds only after verifying the signed receipt and settling its
resources. A receiver's successful local export does not prove remote receipt
verification. Direct Ticket commands and their defaults remain available.

**Optional signed recovery.** Disabled by default. Add `--allow-resume` to the
sender and `--resume --cache-dir <ABS_CACHE_DIR> --download-idle-timeout-ms 10000`
to the receiver, with an absolute output path. Output and cache directories
must be separate, neither containing the other, and controlled by the receiver.
Only an eligible real idle timeout, verified partial cache, clean settlement
and the original sender's signed grant can authorize one additional checked
receive within the original lifetime. It is not an unattended resume service.
Verified partial data may remain after failure or cancellation; the cache
is not an encrypted vault. Revocation cannot recall a bearer Ticket already
delivered to a peer.

Use `--direct` on both peers when relays are intentionally disabled;
this does not make the TCP control listener reachable through NAT.
No discovery, directory invitation, desktop/browser UI or batch transfer
is provided by this invitation command.

### Updates

When an interactive `send` or `receive` command starts, sendmer checks the latest stable GitHub Release. If a newer version exists, it asks whether to update. The update is optional. Answer `n` or press Enter to continue without updating. Answer `y` to run the pinned release installer after the current process exits.

Use `--no-update-check` to skip the check for one invocation, or set `SENDMER_NO_UPDATE_CHECK=1` for scripts and local policy. Update checks are skipped automatically for non-interactive and `--json-events` invocations.

### Send

```bash
sendmer send <file-or-directory>
```

This starts a temporary iroh provider, imports the selected file or directory, and prints a receive command with a ticket.

Example:

```bash
sendmer send ./my-folder
```

Typical output:

```text
imported directory my-folder, 12.3 MiB, hash <hash>
to get this data, use
sendmer receive blob:...
```

The sender keeps running until you stop it with `Ctrl+C`. When it stops, it shuts down the temporary provider and removes its temporary blob store under the system temp directory.

### Receive

```bash
sendmer receive <ticket>
```

This downloads the data and writes it into the current working directory by default.
Use `--output-dir <path>` to choose a different destination.
Relative paths are resolved from the receiver's current working directory.

Example:

```bash
sendmer receive <ticket>
```

Receive-side data uses a temporary iroh store by default. Final files or directories are published only after every export reports completion; a failed receive cleans its temporary data without replacing an existing target. To keep verified ranges after a failure or cancellation, opt in with `--cache-dir <path>`; a later receive for the same content can reopen that store, while a successful export removes the completed cache entry.

In the default legacy collection mode, directories must contain regular files. sendmer rejects empty
directories, directories with empty subdirectories, and symbolic links because that collection format
cannot preserve them safely. Use `sendmer send --manifest <file-or-directory>` to opt into the v0.10
TM1 transfer manifest, which preserves empty directories and supported file metadata; symbolic links
and paths that cannot be materialized safely are still rejected.

## Advanced Options Reference

Common options are available on both `send` and `receive`:

- `--no-progress`: disable CLI progress output
- `--json-events`: emit versioned transfer event envelopes as flushed JSON Lines on stdout instead of a progress bar; logs and human-readable command output remain on stderr
- `-v` / `-vv`: increase log verbosity
- `--relay <default|disabled|url>`: control relay usage
- `--magic-ipv4-addr <addr>`: bind a fixed IPv4 address
- `--magic-ipv6-addr <addr>`: bind a fixed IPv6 address
- `--show-secret`: print the secret key used for the current process
- `--format <hex|cid>`: choose the hash format; it affects the hash printed by `send` and is ignored by `receive`

Receive-specific options:

- `--output-dir <path>`: set where received files are written (default: current working directory)
- `--max-files <count>`: reject transfers that contain more regular files than this receiver limit
- `--max-total-size <bytes>`: reject transfers whose regular-file payload total exceeds this receiver limit
- `--retry-limit <count>`: maximum attempts for the blob download phase (default: `3`)
- `--retry-backoff-ms <milliseconds>`: delay between blob download attempts (default: `250`)
- `--connect-timeout-ms <milliseconds>`: optional timeout for each sender connection attempt
- `--metadata-timeout-ms <milliseconds>`: optional timeout for a collection metadata request
- `--download-idle-timeout-ms <milliseconds>`: optional timeout while the download stream produces no updates
- `--cache-dir <path>`: opt into a persistent, content-addressed receive cache for cross-process resume
- `--cache-ttl-seconds <seconds>`: record the cache entry lifetime for pruning (default: `604800`, minimum `1`; requires `--cache-dir` to take effect)

### Receive Safety

The only conflict policy in this release is **fail**. If the destination root already exists as a file, directory, or symbolic link, receive fails and leaves it unchanged; sendmer never merges into, renames, skips, or overwrites an existing target. Collections with multiple top-level roots are also rejected because they cannot be committed as one atomic destination.

Retry reuses data already obtained by the current receive process. Cross-process resume is opt-in: configure the same private `--cache-dir` for a later receive of the same content. Failed or cancelled receives preserve verified ranges, successful receives remove their completed cache entry, and the sender must still be reachable if any data is missing.

Persistent entries also keep a bounded advisory recovery checkpoint in `recovery.json`.
It records validated byte ranges and the recorded receive session's terminal outcome. The
iroh store is still the sole authority for missing data: a missing, stale, corrupt, or
unsupported checkpoint cannot cause any unverified data to be skipped. Set
`SENDMER_DISABLE_RECOVERY_SNAPSHOT=1` to disable checkpoint reads and writes without disabling
the original cache/resume behavior. TTL pruning and completed-entry cleanup still apply.

Expired entries are pruned automatically when a persistent cache is opened. You can run the same maintenance explicitly:

```bash
sendmer cache prune --cache-dir <path>
```

Pruning uses each entry's recorded TTL, skips active entries, and preserves malformed or future-schema data instead of guessing. The cache format, privacy boundary, and interruption/restart E2E are defined in the [mainline design and development plan](docs/MAINLINE.md).

The persistent cache has a 64 GiB hard capacity and requires at least 512 MiB of free space when it is opened. If either check fails, the receive stops before creating the store and keeps existing cache entries.

The same ticket can serve multiple downloads while the sender is running. Receiving a copy
leaves the share open. Press Ctrl+C to stop sharing, or set `--session-lifetime-seconds` to
close the share automatically after a fixed time. Share the ticket through a trusted channel.

Send-specific options:

- `--ticket-type <id|RelayAndAddresses|relay|addresses>`: control how much addressing information is embedded in the ticket; the combined mode currently uses the exact `RelayAndAddresses` spelling
- `--max-upload-rate <bytes-per-second>`: optionally cap the sender's total payload upload rate shared by all receivers; protocol overhead is not included
- `--max-receivers <count>`: optionally cap the number of receiver connections active at the same time; a disconnected receiver releases its slot
- `--max-files <count>`: optionally reject a share before startup when it contains more regular files than the configured limit
- `--max-total-size <bytes>`: optionally reject a share before startup when regular files exceed the configured total payload size
- `--max-import-memory <bytes>`: optionally bound estimated regular-file bytes held by concurrent sender imports; this is an import working-set budget, not a process RSS limit
- `--session-lifetime-seconds <seconds>`: optionally close the sender after a fixed lifetime once the share is ready; zero is rejected and receiver activity does not extend it
- `--manifest`: opt into the v0.10 TM1 transfer manifest for empty directories and portable file metadata; legacy collection mode remains the default
- `--clipboard`: copy the generated `sendmer receive ...` command to the clipboard (available in builds with the `clipboard` feature, including official releases)

## Build features

Official release binaries enable all features, preserving clipboard, TM1 and persistent recovery.
A default source build includes only the basic CLI. For library-only use set
`default-features = false`; enable `manifest` and/or `persistent-recovery` explicitly when needed.
`clipboard` also enables `cli`. JSON Lines, terminal diagnostics and self-update are CLI
implementation details, not core dependencies. Disabled TM1 or persistent-cache requests fail
explicitly, never silently downgrade or skip validation.

## Library Usage

The crate also exposes a small library API. New integrations should use `SendHandle` so the
temporary provider is closed explicitly without depending on iroh internals:

```rust
use std::path::PathBuf;
use sendmer::{send_handle, SendOptions};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let handle = send_handle(PathBuf::from("./my-file"), SendOptions::default()).await?;
    println!("sendmer receive {}", handle.ticket());
    handle.close().await?;
    Ok(())
}
```

The legacy crate-root `send` function and `SendResult::shutdown` remain available for a
compatibility cycle. Starting with v0.13.0 (C12.5), `core` is private; use crate-root imports
such as `ReceiveRetryPolicy`, `EntryType` and `ParseTransferSessionIdError`, or
`sendmer::manifest` for the existing manifest model. `SendResult` retains public transfer
metadata but no longer exposes router, store, tag, task or temporary-directory handles.
This is a Rust source-compatibility change, not a wire-format change.
The canonical receiver entry point is `receive(ticket, options)`. GUI and service integrations can
use `receive_with_events` or `receive_with_events_and_cancellation`. Use `receive_with_limits_and_cancellation` when a receiver must enforce file-count and
payload-size quotas without changing `ReceiveOptions`; pass `None` when no cancellation is needed.

Set `SendOptions::session_lifetime` when an embedding needs a bounded sender lifetime. On expiry,
the router closes, the sender emits one non-retryable timeout event, and
`SenderTransferStatus::Expired` lets the owner enter its normal cleanup path.

Set `SendOptions::manifest_mode` when an embedding needs empty-directory preservation or the v0.10
portable metadata contract. The default remains the legacy file-only collection format for
compatibility.

Call `SendHandle::cancel` to actively revoke a share. It stops the provider before closing the router,
so the existing ticket cannot establish new receives after cancellation. A ticket is only a bearer
capability while its sender router is alive; it is not an account, persistent ACL, or revocation list.

`TransferEvent` is now the versioned `TransferEventEnvelope` alias. Each send or receive session has
one random `session_id`, strictly increasing `sequence` values, an explicit phase, and at most one of
completed, failed, or cancelled. Failed events contain `TransferErrorCode`, failure phase,
retryability, and a safe message. Consumers should match `event.event` and must not parse error text.
Use `TransferEventStreamValidator` to reject role changes, duplicate or missing sequences, cross-session
events, invalid phase transitions, events after termination, and invalid progress before updating UI or history. The first event fixes the session's sender/receiver
role. The validator is stateful for one session stream and should be
reset when a new transfer starts. The shared lifecycle rules allow metadata after progress and
retry failures at an earlier operation phase. Schema 1 remains unchanged. The v0.13.0 C12.3
validator adds `TransferEventStreamError::InvalidPhase`; exhaustive Rust matches need a new arm.
Failure and cleanup diagnostics in core tracing keep stable error categories, phases, retryability, and
attempt counts; they do not include source/destination paths, tickets, or lower-level connection text.
See the [v0.8.0 migration guide](docs/V0_8_MIGRATION.md) and the buildable
[`event_consumer` example](examples/event_consumer.rs).

The library re-exports:

- argument and option types
- transfer event types, `EventEmitter`, and `TransferEventStreamValidator`
- `send_handle`, `send_handle_with_events`, `receive`, `receive_with_events`, and
  `receive_with_events_and_cancellation`
- quota-aware `receive_with_limits_and_cancellation`
- deprecated compatibility entries `send`, `receive_with_cancellation`, and `receive_with_limits`
- preferred `SendHandle`, plus legacy `SendResult` and `ReceiveResult`

## Feature status and ToDo

The published feature baseline is [v0.14.1](https://github.com/bruceblink/sendmer/releases/tag/v0.14.1).
This list summarizes product scope and the current development status; the [mainline plan](docs/MAINLINE.md) defines the authoritative execution order and acceptance criteria.
A completed development slice does not mean a feature has been released.

### Published capabilities (v0.14.1)

- [x] Direct Ticket transfer for files and directories; iroh direct connections, NAT traversal and relay fallback; BLAKE3 verification.
- [x] Optional TM1 manifest: empty directories, portable metadata, safe paths and atomic no-replace export.
- [x] Optional persistent receive cache and verified missing-range recovery; bounded resource options and structured transfer events.
- [x] E13.1 interactive single-file invitations: trusted full fingerprint, short code, explicit bilateral approval, encrypted Ticket, signed receipt and opt-in signed recovery.

### Mainline engineering milestones (not a new release)

- [x] R13.1-DualPath and P13.1: isolated failover/recovery evidence and independent import/resource benchmarks.
- [x] A13.1-A/B: discovery announcement contract and isolated Linux IPv4 multicast adapter; no public discovery CLI.
- [x] E13.2-A/B: directory-invitation design, authentic TM1 summary and approval binding, receive preflight and provider request boundary.
- [x] E13.2-C sender-side source checks: root/nested symlinks refused without authorization; static invalid TM1 sources rejected before endpoint/storage setup, with import rechecks. Candidate and mainline CI verified ([PR #65](https://github.com/bruceblink/sendmer/pull/65), [PR #66](https://github.com/bruceblink/sendmer/pull/66)).

- [x] E13.2-C: Directory receiving and saving improvements. Verified nested/empty directories, file contents, portable metadata, existing-target protection, invalid-manifest rejection, mid-save failure cleanup and complete-cache reopening. Candidate and independent mainline acceptance complete; not released. See [acceptance and recovery plan](docs/62-e132c-exit-e132d-plan.md).

### Outstanding features and acceptance gates

- [ ] **E13.2-D (current): Directory transfer cancellation and recovery.** Real transfer cancellation, retained partial-cache inspection and explicit checked Core missing-range reuse passed cross-platform acceptance ([PR #73](https://github.com/bruceblink/sendmer/pull/73)). Authenticated directory control close and sender revocation passed cross-platform acceptance ([PR #74](https://github.com/bruceblink/sendmer/pull/74)). Duplicate authentication and disabled directory recovery passed cross-platform acceptance ([PR #75](https://github.com/bruceblink/sendmer/pull/75)). The directory cache observation prototype passed cross-platform acceptance ([PR #76](https://github.com/bruceblink/sendmer/pull/76)). The separately typed Core directory recovery evidence and consuming retry seam passed candidate and independent mainline CI ([PR #77](https://github.com/bruceblink/sendmer/pull/77)). The test-only directory-specific signature encoding and listener synchronization passed candidate and independent mainline CI ([PR #78](https://github.com/bruceblink/sendmer/pull/78)). The original approved directory delivery and one-shot grant test composition passed candidate and independent mainline CI ([PR #79](https://github.com/bruceblink/sendmer/pull/79)). The test-only capability contract passed full candidate and independent mainline CI ([PR #80](https://github.com/bruceblink/sendmer/pull/80)). The isolated bootstrap candidate passed full candidate and independent mainline CI ([PR #81](https://github.com/bruceblink/sendmer/pull/81)). The authenticated capability binding test composition passed full candidate CI and was merged ([PR #82](https://github.com/bruceblink/sendmer/pull/82)). The test-only live control exchange passed full candidate and independent mainline CI ([PR #83](https://github.com/bruceblink/sendmer/pull/83)). The test-only Registry ownership composition passed full candidate and independent mainline CI ([PR #84](https://github.com/bruceblink/sendmer/pull/84)). The test-only Worker/provider-slot composition passed full candidate and independent mainline CI ([PR #85](https://github.com/bruceblink/sendmer/pull/85)). The original signed grant and cancellation evidence rejection passed full candidate and independent mainline CI ([PR #86](https://github.com/bruceblink/sendmer/pull/86)). The root-only actual idle-timeout Core recovery capability, original signed grant and independently observed missing-range GET passed candidate and independent mainline CI ([PR #87](https://github.com/bruceblink/sendmer/pull/87)). Honest receiver revocation before grant and after verified grant but before Core consumption passed full candidate and independent mainline CI ([PR #88](https://github.com/bruceblink/sendmer/pull/88)). Locally denied and wire-corrupted signed grants after actual Core timeout passed full candidate and independent mainline CI ([PR #89](https://github.com/bruceblink/sendmer/pull/89)). Original control revocation during the second real missing-range GET passed full candidate and independent mainline CI ([PR #90](https://github.com/bruceblink/sendmer/pull/90)). The second actual idle timeout with the original control alive, retained cache, and no third GET or grant passed full candidate and independent mainline CI ([PR #91](https://github.com/bruceblink/sendmer/pull/91)). The original signed receipt and final Registry completion after actual directory recovery passed candidate and independent mainline CI ([PR #92](https://github.com/bruceblink/sendmer/pull/92)). Rejection of a corrupted original receipt and failed delivery settlement after actual recovery passed candidate and independent mainline CI ([PR #93](https://github.com/bruceblink/sendmer/pull/93)). Original Registry revocation after verifying a valid receipt but before delivery completion passed full candidate and independent mainline CI ([PR #94](https://github.com/bruceblink/sendmer/pull/94)). Actual CandidateWorker verified receipt completion and Registry-only revocation cancellation after a checked directory receive without Core retry passed full candidate and independent mainline CI ([PR #95](https://github.com/bruceblink/sendmer/pull/95)). Original control closure after receipt verification but before delivery completion passed candidate and independent mainline CI ([PR #96](https://github.com/bruceblink/sendmer/pull/96)); the initial macOS intermittent failure and rerun are recorded in [86](docs/86-e132d-worker-receipt-control-close.md). The root directory recovery stall binding to the independently inspected missing-range request passed full candidate and independent mainline CI ([PR #97](https://github.com/bruceblink/sendmer/pull/97)). PR #98 merged after candidate acceptance for actual POSIX CandidateWorker directory timeout, signed grant, checked recovery and receipt settlement ([88](docs/88-e132d-posix-candidate-worker-recovery.md)); independent main acceptance passed. PR #100 exact BAO export ranges passed candidate and independent mainline acceptance ([90](docs/90-e132d-candidate-worker-resume-bao-ranges.md)). PR #101 Windows native CandidateWorker timeout and recovery tests, including positive and invalid receipts, passed candidate 20/20 plus PAKE 4/4 and independent mainline 8/8 plus PAKE 1/1 ([91](docs/91-e132d-windows-candidate-worker-recovery.md)). PR #105 verified both decoded CandidateWorker GetRequest sequences and connection generations against independent cache observations; full candidate CI 20/20 and PAKE 4/4, independent mainline 8/8 and PAKE 1/1 passed (Windows GNU nightly passed on a failed-job rerun). See [93](docs/93-e132d-candidate-wire-sequence.md). Windows test process cleanup, typed GET settlement snapshots, and scoped, sanitized Core recovery diagnostics passed full candidate and independent mainline acceptance ([PR #106](https://github.com/bruceblink/sendmer/pull/106), [PR #107](https://github.com/bruceblink/sendmer/pull/107), [PR #108](https://github.com/bruceblink/sendmer/pull/108), [PR #109](https://github.com/bruceblink/sendmer/pull/109)). See [97](docs/97-e132d-core-diagnostic-regression.md). Raw serialized Wire frame evidence and production adapter integration remain pending. Production directory recovery remains disabled.
- [x] E13.2-D, item 3: trusted local profile selection and Registry binding passed local Windows MSVC acceptance with Rust 1.100.1. The root workspace passed 588 tests with 12 ignored, and its formatting, all-features check and strict Clippy passed. The independent invitation configurations and PAKE prototype also passed their local tests and strict checks. Legacy entry points still default to schema 2 / `SMI3`. `DirectoryV1` is test-only and fails closed after PAKE, before directory summary, Ticket or Core access; it cannot use the legacy recovery grant. Directory invitations and production directory recovery remain unavailable. Cross-platform production integration and remote CI have not been verified. See [acceptance record 100](docs/100-e132d-trusted-profile-registry.md).
- [ ] E13.2-E/F: protected invitation QR and adapter integration evaluation, complete cross-platform directory invitation acceptance.
- [ ] A13.1-C–F and D13.1: bounded discovery session registry, fallback, invitation integration and end-to-end acceptance; subsequent work requires its own approved scope. See [discovery plan](docs/plan/05-local-discovery.md).
- [ ] T13.1: text, links as text, and batch file/directory input, subject to [design and acceptance](docs/plan/07-text-and-batch-input.md).
- [ ] I13.1: library integration, interoperability and mobile client evaluation. See [integration plan](docs/plan/08-interoperability-and-mobile.md).
- [ ] W13.1 / O13.1: browser receive and connectivity/relay feasibility; not committed production features. See [web and connectivity plan](docs/plan/09-web-and-connectivity.md).

Physical-network, real-device and power-loss experiments remain explicitly unverified where evidence is unavailable. See [external validation and risks](docs/plan/10-external-validation-and-risks.md).
Release only after the [Release standard](docs/RELEASE.md) gates pass; the roadmap does not promise a version number or date.

## Development

- [DEVELOPMENT.md](DEVELOPMENT.md)
- [Mainline Design and Development Plan](docs/MAINLINE.md)
- [Changelog — released and unreleased changes](CHANGELOG.md)
- [Release standard](docs/RELEASE.md)
- [Deployment and installation handbook](docs/DEPLOYMENT.md)
- [v0.8.0 Migration Guide](docs/V0_8_MIGRATION.md)

## License

[GNU Affero General Public License v3.0 only (AGPL-3.0-only)](LICENSE)

[![Sponsor](https://img.shields.io/badge/sponsor-30363D?style=for-the-badge&logo=GitHub-Sponsors&logoColor=#EA4AAA)](https://github.com/sponsors/bruceblink) [![Buy Me Coffee](https://img.shields.io/badge/Buy%20Me%20Coffee-FF5A5F?style=for-the-badge&logo=coffee&logoColor=FFFFFF)](https://buymeacoffee.com/bruceblink)

## Contributors

<a href="https://github.com/bruceblink/sendmer/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=bruceblink/sendmer" alt="bruceblink/sendmer"/>
</a>

[img_crates]: https://img.shields.io/crates/v/sendmer.svg
[img_doc]: https://img.shields.io/badge/rust-documentation-blue.svg

[crates]: https://crates.io/crates/sendmer
[doc]: https://docs.rs/sendmer/
