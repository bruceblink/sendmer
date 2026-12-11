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
    """A second private path, excluded by B and explicitly selected by C."""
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


def payload(index=0xb8a6e2d4, lifetime_ms=60_000):
    data = {
        "schema_version": 1,
        "invitation_id": f"{index:08x}-3f6b-4d84-b7d8-2c7b9f5a1e30",
        "expires_at_ms": time.time_ns() // 1_000_000 + lifetime_ms,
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


def child_args(args, mode, address, expected=SENDER_IP):
    return unprivileged(
        [str(args.binary), mode, address, str(PORT), expected],
        args.uid, args.gid,
    )


@contextlib.contextmanager
def listener(pair, args, mode, expected=SENDER_IP):
    with pair.receiver():
        child = subprocess.Popen(
            child_args(args, mode, RECEIVER_IP, expected),
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, bufsize=0,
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


def session_command(child, command, expected):
    child.stdin.write(command.encode() + b"\n")
    child.stdin.flush()
    assert select.select([child.stdout], [], [], 7)[0], "session response timeout"
    actual = child.stdout.readline().decode().strip()
    assert actual == expected, (actual, expected)
    # Keep phase evidence compact without printing any announcement fields.
    if not actual.startswith("OBS Observed(Added)") or actual.endswith("active=1") or actual.endswith("active=2"):
        print(actual, flush=True)


def finish_session(child):
    stdout, stderr = child.communicate(timeout=12)
    assert child.returncode == 0, (child.returncode, stderr.decode(errors="replace"))
    assert b"SESSION_CLEANUP reopened=true registry_empty=true sockets_restored=true" in stdout
    print(stdout.decode(), end="")


def exercise_registry(pair, args):
    with listener(pair, args, "registry", ALT_RECEIVER) as child:
        first = payload(1, 4000)
        inject(SENDER_IP, first)
        session_command(child, "NEXT", "OBS Observed(Added) active=1")
        inject(SENDER_IP, first)
        session_command(child, "NEXT", "OBS Observed(Duplicate) active=1")
        inject(ALT_SENDER, first)
        session_command(child, "NEXT", "OBS Observed(Conflict) active=1")
        inject(ALT_SENDER, payload(2))
        session_command(child, "NEXT", "OBS Observed(Added) active=2")
        with pair.receiver():
            inject(ALT_RECEIVER, payload(3))
        session_command(child, "NEXT", "OBS Rejected(SelfSource) active=2")
        # The first invitation expires without additional datagrams.
        expiry = json.loads(first)["expires_at_ms"]
        time.sleep(max(0, (expiry - time.time_ns() // 1_000_000) / 1000) + 0.15)
        session_command(child, "SNAPSHOT", "SNAPSHOT active=1")
        inject(SENDER_IP, payload(1))  # A modified future expiry must not revive an old ID.
        session_command(child, "NEXT", "OBS Observed(Retired) active=1")
        # Two IDs have already occupied slots. Fill the remaining 62 via
        # both actual interfaces; the expired ID still consumes one slot.
        for index in range(3, 65):
            inject(SENDER_IP if index % 2 else ALT_SENDER, payload(index))
            session_command(child, "NEXT", f"OBS Observed(Added) active={index - 1}")
        inject(ALT_SENDER, payload(65))
        session_command(child, "NEXT", "OBS Observed(Capacity) active=63")
        child.stdin.write(b"STOP\n")
        child.stdin.flush()
        finish_session(child)
    print("PASS registry dedup/conflict/self/expiry/replay/capacity")


def exercise_shared_burst(pair, args):
    with listener(pair, args, "shared-burst", ALT_RECEIVER) as child:
        inject(SENDER_IP, b"not-json", count=20)
        inject(ALT_SENDER, b"not-json", count=20)
        child.stdin.write(b"GO\n")
        child.stdin.flush()
        finish_session(child)


def exercise_shared_publication(pair, args):
    with pair.receiver():
        sink = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sink.bind((GROUP, PORT))
        for interface in (RECEIVER_IP, ALT_RECEIVER):
            sink.setsockopt(socket.IPPROTO_IP, socket.IP_ADD_MEMBERSHIP,
                            socket.inet_aton(GROUP) + socket.inet_aton(interface))
    with sink:
        sink.settimeout(5)
        published = subprocess.run(
            child_args(args, "shared-publish", SENDER_IP, ALT_SENDER),
            capture_output=True, timeout=8, check=True,
        )
        message, source = sink.recvfrom(2049)
        assert source[0] == ALT_SENDER
        assert json.loads(message)["sender_label"] == "Session fixture"
        assert not select.select([sink], [], [], 0.25)[0]
        assert b"SHARED_PUBLICATION sent=1 cross_interface_busy=true cross_interface_cooldown=true" in published.stdout
        assert b"SESSION_CLEANUP reopened=true registry_empty=true sockets_restored=true" in published.stdout
        print(published.stdout.decode(), end="")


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
            exercise_registry(pair, args)
            exercise_shared_burst(pair, args)
            exercise_shared_publication(pair, args)
        assert interfaces() == {"lo", "sm-data-a"}
    assert interfaces() == {"lo"}
    print("PASS isolated multicast publication/cancellation/rate limit/interface filtering/cleanup")
    print("PASS isolated multi-interface discovery session registry and shared budgets")


if __name__ == "__main__":
    main()
