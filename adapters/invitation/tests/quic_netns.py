"""Linux-only isolated network pair; actual netem, no Ticket rewriting."""

import contextlib
import json
import os
import select
import socket
import subprocess
import sys
import time

from control_link import ControlLink, read_exact

SENDER_IP = "10.203.0.1"
RECEIVER_IP = "10.203.0.2"
SEND_IF = "sm-data-a"
RECV_IF = "sm-data-b"


def command(*args):
    return subprocess.check_output(args, text=True, timeout=10)


def interfaces():
    return {link["ifname"] for link in json.loads(command("ip", "-j", "link", "show"))}


def check_namespace(outer):
    # Never modify the caller's network. Both namespaces must be dedicated
    # to this test and have no host or external interfaces.
    assert os.readlink("/proc/self/ns/net") != outer, "refusing caller network namespace"
    assert interfaces() == {"lo"}, "expected a fresh loopback-only network namespace"


class NetPair:
    def __init__(self, outer):
        self.outer = outer
        self.own = None
        self.other = None
        self.holder = None
        self.link_created = False
        self.netem_installed = False

    def __enter__(self):
        check_namespace(self.outer)
        self.own = os.open("/proc/self/ns/net", os.O_RDONLY)
        try:
            command("ip", "link", "set", "lo", "up")
            self.holder = subprocess.Popen(
                ["unshare", "--net", "--", sys.executable, "-c",
                 "import sys; print('ready', flush=True); sys.stdin.read()"],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            )
            assert select.select([self.holder.stdout], [], [], 5)[0], "namespace startup timed out"
            assert self.holder.stdout.readline() == b"ready\n", "namespace startup failed"
            self.other = os.open(f"/proc/{self.holder.pid}/ns/net", os.O_RDONLY)
            with self.receiver():
                check_namespace(self.outer)
                command("ip", "link", "set", "lo", "up")
            command("ip", "link", "add", SEND_IF, "type", "veth", "peer", "name", RECV_IF)
            self.link_created = True
            command("ip", "link", "set", RECV_IF, "netns", str(self.holder.pid))
            command("ip", "address", "add", f"{SENDER_IP}/30", "dev", SEND_IF)
            command("ip", "link", "set", SEND_IF, "up")
            with self.receiver():
                command("ip", "address", "add", f"{RECEIVER_IP}/30", "dev", RECV_IF)
                command("ip", "link", "set", RECV_IF, "up")
                assert interfaces() == {"lo", RECV_IF}
            assert interfaces() == {"lo", SEND_IF}
            return self
        except BaseException:
            self.close()
            raise

    def __exit__(self, *_):
        self.close()

    @contextlib.contextmanager
    def receiver(self):
        # setns changes only this calling thread. Restore before creating
        # the proxy's thread; accepted sockets retain their own namespace.
        os.setns(self.other, os.CLONE_NEWNET)
        try:
            yield
        finally:
            os.setns(self.own, os.CLONE_NEWNET)

    def close(self):
        try:
            if self.link_created:
                command("ip", "link", "delete", SEND_IF)
                self.link_created = False
        finally:
            if self.other is not None:
                os.close(self.other)
                self.other = None
            if self.holder is not None:
                self.holder.stdin.close()
                try:
                    self.holder.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    self.holder.kill()
                    self.holder.wait(timeout=5)
                self.holder.stdout.close()
                self.holder = None
            if self.own is not None:
                os.close(self.own)
                self.own = None

    def control(self):
        # Receiver's localhost listener and sender's localhost socket have
        # the same port, but live in different namespaces. The TCP bridge
        # never traverses either veth device or touches protocol bytes.
        with self.receiver():
            return ControlLink(target_host="127.0.0.1")

    def configure(self, *netem):
        # A fresh qdisc per phase has independent counters. Both devices
        # belong only to this test; the brief reconfiguration interval is
        # not included in the measured impairment phase.
        def install(device):
            if self.netem_installed:
                command("tc", "qdisc", "delete", "dev", device, "root")
            command("tc", "qdisc", "add", "dev", device, "root",
                    "handle", "10:", "netem", "limit", "1024", *netem)
        install(SEND_IF)
        with self.receiver():
            install(RECV_IF)
        self.netem_installed = True

    @staticmethod
    def stats(device):
        rows = json.loads(command("tc", "-j", "-s", "qdisc", "show", "dev", device))
        row, = [entry for entry in rows if entry["kind"] == "netem"]
        return {key: int(row[key]) for key in ("packets", "bytes", "drops")}

    def evidence(self):
        sender = self.stats(SEND_IF)
        with self.receiver():
            receiver = self.stats(RECV_IF)
        return sender, receiver


def self_test(outer):
    with NetPair(outer) as pair:
        pair.configure("delay", "25ms")
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as source:
            with pair.receiver():
                sink = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                sink.bind((RECEIVER_IP, 0))
            with sink:
                sink.settimeout(2)
                start = time.monotonic()
                source.sendto(b"delay-probe", sink.getsockname())
                assert sink.recv(64) == b"delay-probe"
                assert time.monotonic() - start >= 0.02
                sender, _ = pair.evidence()
                assert sender["packets"] > 0

                with pair.control() as link:
                    with socket.socket() as listener:
                        listener.bind(("127.0.0.1", link.port))
                        listener.listen(1)
                        listener.settimeout(5)
                        with pair.receiver():
                            client = socket.create_connection(("127.0.0.1", link.port), timeout=5)
                        with client:
                            server, _ = listener.accept()
                            with server:
                                server.settimeout(5)
                                pair.configure("loss", "100%")
                                source.sendto(b"blocked", sink.getsockname())
                                assert not select.select([sink], [], [], 0.25)[0]
                                client.sendall(b"tcp-still-live")
                                assert read_exact(server, 14) == b"tcp-still-live"
                                server.sendall(b"reply")
                                assert read_exact(client, 5) == b"reply"
                                sender, _ = pair.evidence()
                                assert sender["drops"] > 0
                                pair.configure("delay", "25ms")
                                source.sendto(b"restored", sink.getsockname())
                                assert sink.recv(64) == b"restored"
    print("PASS isolated netem UDP delay/outage and independent real TCP bridge", flush=True)
