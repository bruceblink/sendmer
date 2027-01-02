#!/usr/bin/env python3
"""Real invitation CLI with an isolated, independently impaired QUIC link.

Run inside a fresh Linux network namespace. The privileged fixture configures
only its private interfaces. Both application processes drop host privileges.
"""

import argparse
import hashlib
import os
import random
import re
import sys
import tempfile
import time
from pathlib import Path

from cli_pty import (
    ATTEMPT_COMPLETED, ATTEMPT_STARTED, ATTEMPT_TIMEOUT, CODE, CONFIRM,
    FAULT_BYTES, FAULT_IDLE_MS, FAULT_RATE, RECEIVER_RECOVERY, SENDER_RECOVERY,
    Terminal, fields, snapshot_record, snapshot_verified, verify_fault_outcome,
    wait_partial_cache,
)
from quic_netns import NetPair, check_namespace, self_test
from quic_failover import FailoverPair, failover_self_test


def prepare_root(root, uid, gid):
    content = random.Random(21).randbytes(FAULT_BYTES)
    (root / "payload.bin").write_bytes(content)
    for name in ("output", "sender-tmp", "receiver-tmp", "home"):
        path = root / name
        path.mkdir()
        os.chown(path, uid, gid)
    os.chown(root, uid, gid)
    return content


def child_env(root, side):
    # Do not pass runner credentials or ambient network configuration.
    return {
        "PATH": "/usr/local/bin:/usr/bin:/bin",
        "HOME": str(root / "home"),
        "TMPDIR": str(root / f"{side}-tmp"),
        "LANG": "C.UTF-8",
        "TERM": "xterm",
        "SENDMER_NO_UPDATE_CHECK": "1",
    }


def unprivileged(binary, uid, gid):
    assert uid > 0 and gid > 0, "application must not run as host root"
    return [
        "setpriv", f"--reuid={uid}", f"--regid={gid}", "--clear-groups",
        "--bounding-set=-all", "--no-new-privs", "--pdeathsig", "SIGKILL",
        "--", *binary,
    ]


def actual_outage(pair, root, sender, receiver, link):
    first = wait_partial_cache(root, sender, receiver)
    assert not list((root / "output").iterdir())
    initial = pair.evidence()
    initial_control = tuple(link.forwarded)
    # No application process is paused. Only the two private data interfaces
    # lose packets. The TCP control bridge uses their independent loopbacks.
    pair.configure("loss", "100%")
    try:
        time.sleep(2 * FAULT_IDLE_MS / 1000)
        blocked = pair.evidence()
        assert sum(row["drops"] for row in blocked) > 0, "no packet was dropped during outage"
        assert sender.process.poll() is None, "sender exited during data-only outage"
        assert not list((root / "output").iterdir()), "output visible during data outage"
    finally:
        pair.configure("delay", "25ms")
    return first, initial, blocked, initial_control


def failure_categories(events):
    # Do not echo arbitrary words from the PTY, even if they look like enums.
    pattern = (
        rb"Receive failure category: ("
        rb"(?:InvalidInput|ConnectionFailed|Timeout|RemoteRejected|TransferInterrupted|TargetConflict|Filesystem|Internal)/"
        rb"(?:Preparing|Connecting|Metadata|Transferring|Exporting|Finalizing)/retryable=(?:true|false))\."
    )
    return [value.decode("ascii") for value in re.findall(pattern, events)]


def check_failure_categories():
    good = b"Receive failure category: TransferInterrupted/Transferring/retryable=true."
    bad = b"Receive failure category: Private/Secret/retryable=true."
    assert failure_categories(good + bad) == ["TransferInterrupted/Transferring/retryable=true"]
    assert failure_categories(bad) == []


def safe_failure_evidence(pair, root, sender, receiver, link, initial_control, phase, started):
    # Print only known fixed markers, enum-shaped categories, counts, and
    # fixture counters. Never dump a PTY transcript, Ticket, code or raw error.
    for peer in (sender, receiver):
        peer.read(0)
    events = receiver.transcript
    categories = failure_categories(events)
    elapsed_ms = int((time.monotonic() - started) * 1000)
    record = snapshot_record(root / "cache")
    verified = snapshot_verified(record) if record is not None else None
    print(
        "QUIC_FAILURE"
        f" sender_exit={sender.process.poll()} receiver_exit={receiver.process.poll()}"
        f" starts={events.count(ATTEMPT_STARTED)} idle={events.count(ATTEMPT_TIMEOUT)}"
        f" completed={events.count(ATTEMPT_COMPLETED)}"
        f" categories={categories} scenario={phase} elapsed_ms={elapsed_ms}"
        f" terminal_recorded={record is not None and record['snapshot'].get('last_terminal_state') is not None}"
        f" verified_bytes={verified}"
        f" control_before={initial_control} control_now={tuple(link.forwarded)}"
        f" data_counters={pair.evidence()}",
        flush=True,
    )


def transfer(pair, root, binary, content, outage, historical, failover=False):
    with pair.control() as link:
        limit = str(len(content))
        send = [*binary, "send", f"127.0.0.1:{link.port}", str(root / "payload.bin"),
                limit, limit, "120", "--direct"]
        if not historical:
            send.extend(["--allow-resume", "--max-upload-rate", str(FAULT_RATE)])
        with Terminal(send, env=child_env(root, "sender")) as sender:
            address, pin, code = fields(sender)
            assert address == f"127.0.0.1:{link.port}"
            receive = [*binary, "receive", address, pin, str(root / "output"), limit,
                       "--direct"]
            if not historical:
                receive.extend(["--resume", "--cache-dir", str(root / "cache"),
                                "--download-idle-timeout-ms",
                                str(FAULT_IDLE_MS if outage else 10000)])
            # The child inherits only the receiver's isolated namespace.
            # The terminal manager returns to the sender namespace immediately.
            with pair.receiver():
                receiver_terminal = Terminal(receive, env=child_env(root, "receiver"))
            with receiver_terminal as receiver:
                receiver.expect(CODE)
                receiver.type(code + b"\r")
                sender.expect(CONFIRM)
                if not historical:
                    assert SENDER_RECOVERY in sender.transcript
                sender.type(b"ALLOW\r")
                receiver.expect(CONFIRM)
                if not historical:
                    assert RECEIVER_RECOVERY in receiver.transcript
                    assert not (root / "cache").exists()
                started = time.monotonic()
                receiver.type(b"ALLOW\r")
                if not historical:
                    receiver.expect(ATTEMPT_STARTED)
                first = initial = blocked = switched_at = None
                initial_control = tuple(link.forwarded)
                try:
                    if outage:
                        first, initial, blocked, initial_control = actual_outage(
                            pair, root, sender, receiver, link
                        )
                    if failover:
                        first = wait_partial_cache(root, sender, receiver)
                        assert not list((root / "output").iterdir())
                        initial_control = tuple(link.forwarded)
                        switched_at = time.monotonic()
                        initial = pair.switch()
                        assert sender.process.poll() is None and receiver.process.poll() is None
                    receiver.finish({0})
                    sender.finish({0})
                except AssertionError:
                    phase = "failover" if failover else "outage" if outage else "loss"
                    safe_failure_evidence(pair, root, sender, receiver, link,
                                          initial_control, phase, started)
                    raise
                link.check()
                assert code not in receiver.transcript
                assert b"Verified signed receipt; sender completed." in sender.transcript
                assert (root / "output" / "payload.bin").read_bytes() == content
                assert sorted(p.name for p in (root / "output").iterdir()) == ["payload.bin"]
                assert not list((root / "sender-tmp").iterdir())
                if outage:
                    verify_fault_outcome(root, sender, receiver, first, content, True)
                elif not historical:
                    assert receiver.transcript.count(ATTEMPT_STARTED) == 1
                    assert receiver.transcript.count(ATTEMPT_COMPLETED) == 1
                    assert ATTEMPT_TIMEOUT not in receiver.transcript
                    assert not list((root / "cache" / "v1").iterdir())
        final = pair.evidence()
        # Veth is the only cross-namespace data path. Require actual packet
        # and byte evidence, not just successful application exit codes.
        if failover:
            backup = pair.backup_since_cut()
            assert initial[0]["bytes"] >= 512 * 1024, "primary did not carry partial payload"
            assert backup[0]["bytes"] >= 256 * 1024, "backup did not carry substantial traffic"
            assert all(row["packets"] > 0 for row in backup)
            assert all(row["bytes"] == 0 for row in final), "primary forwarded after cut"
            delta = tuple(now - before for now, before in zip(link.forwarded, initial_control))
            # The same control connection carries only the final signed Receipt.
            # No new Core attempt or signed ResumeRequest/Grant is allowed here.
            assert delta == (73, 0), f"unexpected failover control byte counts: {delta}"
            print(
                f"DATA_PATH_FAILOVER verified_before={snapshot_verified(first)} "
                f"primary={initial} blocked_primary={final} backup_after_cut={backup} "
                f"payload_sha256={hashlib.sha256(content).hexdigest()} "
                f"control_delta={delta} switch_to_settlement_ms={int((time.monotonic() - switched_at) * 1000)}",
                flush=True,
            )
        elif outage:
            assert initial[0]["bytes"] + final[0]["bytes"] >= len(content)
            assert initial[0]["packets"] > 0 and final[0]["packets"] > 0
            # The only subsequent frames on the unchanged control stream
            # are one 73-byte ResumeRequest/Grant and the 73-byte Receipt.
            # Count bytes without decoding any secret or signature.
            delta = tuple(now - before for now, before in zip(link.forwarded, initial_control))
            assert delta == (146, 73), f"unexpected recovery control byte counts: {delta}"
            print(f"DATA_OUTAGE initial={initial} blocked={blocked} restored={final} control_delta={delta}", flush=True)
        else:
            assert final[0]["bytes"] >= len(content)
            assert final[0]["packets"] > 0 and final[1]["packets"] > 0
            assert sum(row["drops"] for row in final) > 0, "loss profile did not drop a packet"
            print(f"DATA_DELAY_LOSS counters={final}", flush=True)
        assert all(count > 0 for count in link.forwarded)


def scenario(args, binary, outage, failover=False):
    with tempfile.TemporaryDirectory(prefix="sendmer-quic-netem-") as tmp:
        root = Path(tmp).resolve()
        content = prepare_root(root, args.uid, args.gid)
        pair_type = FailoverPair if failover else NetPair
        with pair_type(args.outer_netns) as pair:
            if outage or failover:
                pair.configure("delay", "25ms")
            else:
                # Random kernel loss is measured, not inferred from settings.
                pair.configure("delay", "25ms", "loss", "5%")
            transfer(pair, root, binary, content, outage, args.historical_smoke, failover)
    print(
        f"PASS independent QUIC data network outage={outage} failover={failover} "
        f"historical={args.historical_smoke}", flush=True,
    )


def main():
    # Platform, isolation and outcome checks below rely on assert.
    if not __debug__:
        raise SystemExit("QUIC fixture requires Python assertions")
    parser = argparse.ArgumentParser()
    parser.add_argument("--outer-netns", required=True)
    parser.add_argument("--uid", type=int)
    parser.add_argument("--gid", type=int)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--self-test-only", action="store_true")
    mode.add_argument("--historical-smoke", action="store_true")
    parser.add_argument("binary", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    assert sys.platform == "linux" and hasattr(os, "setns")
    assert os.geteuid() == 0, "fixture requires isolated network privileges"
    check_failure_categories()
    check_namespace(args.outer_netns)
    self_test(args.outer_netns)
    failover_self_test(args.outer_netns)
    if args.self_test_only:
        return
    assert args.uid is not None and args.gid is not None and args.binary
    binary = [str(Path(args.binary[0]).resolve(strict=True)), *args.binary[1:]]
    binary = unprivileged(binary, args.uid, args.gid)
    scenario(args, binary, False)
    if not args.historical_smoke:
        scenario(args, binary, True)
        scenario(args, binary, False, failover=True)


if __name__ == "__main__":
    main()
