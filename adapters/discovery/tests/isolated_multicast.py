#!/usr/bin/env python3
"""Actual unprivileged Rust adapter across private Linux network namespaces."""

import argparse
import contextlib
import json
import os
from pathlib import Path
import select
import socket
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "adapters/invitation/tests"))
from quic_netns import NetPair, SENDER_IP, RECEIVER_IP, command, interfaces  # noqa: E402
from quic_network import unprivileged  # noqa: E402

GROUP = "239.255.83.77"
OTHER_GROUP = "239.255.83.78"
PORT = 53319
ALT_SENDER = "10.204.0.1"
ALT_RECEIVER = "10.204.0.2"
ALT_SEND_IF = "sm-disc-alt-a"
ALT_RECV_IF = "sm-disc-alt-b"


@contextlib.contextmanager
def secondary(pair):
    """The second interface is never selected by the adapter."""
    command("ip", "link", "add", ALT_SEND_IF, "type", "veth", "peer", "name", ALT_RECV_IF)
    try:
        command("ip", "link", "set", ALT_RECV_IF, "netns", str(pair.holder.pid))
        command("ip", "address", "add", f"{ALT_SENDER}/30", "dev", ALT_SEND_IF)
        command("ip", "link", "set", ALT_SEND_IF, "up")
        with pair.receiver():
            command("ip", "address", "add", f"{ALT_RECEIVER}/30", "dev", ALT_RECV_IF)
            command("ip", "link", "set", ALT_RECV_IF, "up")
        yield
    finally:
        command("ip", "link", "delete", ALT_SEND_IF)


def payload():
    data = {
        "schema_version": 1,
        "invitation_id": "b8a6e2d4-3f6b-4d84-b7d8-2c7b9f5a1e30",
        "expires_at_ms": time.time_ns() // 1_000_000 + 60_000,
        "sender_label": "Isolated fixture",
        "device_fingerprint": "a" * 64,
        "protocol": "sendmer-invite-v1",
        "control_port": 53318,
    }
    return json.dumps(data, separators=(",", ":")).encode()


def inject(address, data, destination=GROUP, count=1, port=PORT):
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
        sock.bind((address, 0))
        sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_IF, socket.inet_aton(address))
        sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 1)
        for _ in range(count):
            assert sock.sendto(data, (destination, port)) == len(data)


def child_args(args, mode, address):
    return unprivileged(
        [str(args.binary), mode, address, str(PORT), SENDER_IP],
        args.uid, args.gid,
    )


@contextlib.contextmanager
def listener(pair, args, mode):
    with pair.receiver():
        child = subprocess.Popen(
            child_args(args, mode, RECEIVER_IP),
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
    try:
        assert select.select([child.stdout], [], [], 5)[0], "receiver readiness timeout"
        assert child.stdout.readline() == b"READY\n", "receiver failed to start"
        yield child
    finally:
        if child.poll() is None:
            child.kill()
            child.wait(timeout=5)
        child.stdin.close()
        child.stdout.close()
        child.stderr.close()


def finish(child):
    stdout, stderr = child.communicate(timeout=12)
    assert child.returncode == 0, (child.returncode, stderr.decode(errors="replace"))
    assert b"CLEANUP reopened=true" in stdout
    return stdout.decode()


def excluded_datagrams(pair, valid):
    # Establish other real memberships and prove that the excluded traffic
    # reaches its own receiver. The discovery owner remains exclusive.
    with contextlib.ExitStack() as stack:
        with pair.receiver():
            unicast = stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
            unicast.bind((RECEIVER_IP, PORT))
            other = stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
            other.bind((OTHER_GROUP, PORT))
            other.setsockopt(socket.IPPROTO_IP, socket.IP_ADD_MEMBERSHIP,
                             socket.inet_aton(OTHER_GROUP) + socket.inet_aton(RECEIVER_IP))
            alternate = stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
            alternate.bind((GROUP, 0))
            alternate.setsockopt(socket.IPPROTO_IP, socket.IP_ADD_MEMBERSHIP,
                                 socket.inet_aton(GROUP) + socket.inet_aton(ALT_RECEIVER))
        for sink in (unicast, other, alternate):
            sink.settimeout(2)
        inject(SENDER_IP, valid, RECEIVER_IP)
        inject(SENDER_IP, valid, OTHER_GROUP)
        inject(ALT_SENDER, valid, port=alternate.getsockname()[1])
        # Same group/adapter port arriving on the unselected interface while
        # an independent socket has actually joined that interface.
        inject(ALT_SENDER, valid)
        for sink, source in ((unicast, SENDER_IP), (other, SENDER_IP),
                             (alternate, ALT_SENDER)):
            data, peer = sink.recvfrom(2048)
            assert data == valid and peer[0] == source, "negative control did not reach its sink"
    print("EXCLUDED_CONTROLS unicast=true other_group=true alternate_interface=true")


def exercise_publication(pair, args, cancel):
    mode = "receive-cancel" if cancel else "receive"
    with listener(pair, args, mode) as receiver:
        valid = payload()
        excluded_datagrams(pair, valid)
        inject(SENDER_IP, b"not-json")
        # Valid JSON prefix plus whitespace exceeds the raw 2048-byte limit.
        inject(SENDER_IP, valid.ljust(4096, b" "))
        publisher = subprocess.run(
            child_args(args, "cancel" if cancel else "publish", SENDER_IP),
            capture_output=True, timeout=8, check=True,
        )
        expected = f"PUBLISH sent={1 if cancel else 3} cancelled={str(cancel).lower()}"
        assert expected.encode() in publisher.stdout
        assert b"CLEANUP reopened=true" in publisher.stdout
        received = finish(receiver)
        assert f"RECEIVE valid={1 if cancel else 3} malformed=1 oversized=1" in received
        print(expected)
        print(received, end="")


def exercise_burst(pair, args):
    with listener(pair, args, "burst") as receiver:
        inject(SENDER_IP, b"not-json", count=80)
        receiver.stdin.write(b"GO\n")
        receiver.stdin.flush()
        received = finish(receiver)
        assert "RATE_LIMIT accepted_before_throttle=" in received
        print(received, end="")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--outer-netns", required=True)
    parser.add_argument("--uid", required=True, type=int)
    parser.add_argument("--gid", required=True, type=int)
    parser.add_argument("binary", type=Path)
    args = parser.parse_args()
    args.binary = args.binary.resolve(strict=True)
    assert args.uid > 0 and args.gid > 0 and os.geteuid() == 0
    with NetPair(args.outer_netns) as pair:
        with secondary(pair):
            exercise_publication(pair, args, False)
            exercise_publication(pair, args, True)
            exercise_burst(pair, args)
        assert interfaces() == {"lo", "sm-data-a"}
    assert interfaces() == {"lo"}
    print("PASS isolated multicast publication/cancellation/rate limit/interface filtering/cleanup")


if __name__ == "__main__":
    main()
