"""Private two-link, make-before-break route failover, not physical roaming.

Preserve the original endpoint addresses and control TCP. Add an independent
veth path after the application has started, steer the original peer /32 over
it, then apply 100% netem loss on the original link. No Ticket rewriting.
"""

import json
import socket

from quic_netns import NetPair, SEND_IF, RECV_IF, SENDER_IP, RECEIVER_IP, command, interfaces

BACKUP_SEND_IF = "sm-backup-a"
BACKUP_RECV_IF = "sm-backup-b"
BACKUP_SENDER_IP = "10.204.0.1"
BACKUP_RECEIVER_IP = "10.204.0.2"


class FailoverPair(NetPair):
    def __init__(self, outer):
        super().__init__(outer)
        self.backup_created = False
        self.switched = False
        self.backup_at_cut = None

    def close(self):
        try:
            if self.backup_created:
                command("ip", "link", "delete", BACKUP_SEND_IF)
                self.backup_created = False
        finally:
            super().close()

    @staticmethod
    def prepare_backup(device, address):
        command("ip", "address", "add", f"{address}/30", "dev", device)
        command("tc", "qdisc", "add", "dev", device, "root",
                "handle", "10:", "netem", "limit", "1024", "delay", "25ms")
        command("ip", "link", "set", device, "up")

    @staticmethod
    def steer(peer, gateway, device, source):
        command("ip", "route", "replace", f"{peer}/32", "via", gateway,
                "dev", device, "src", source)
        route, = json.loads(command("ip", "-j", "route", "get", peer, "from", source))
        assert route["dev"] == device, "original address did not select backup link"
        assert route["gateway"] == gateway, "unexpected backup next hop"

    def switch(self):
        assert not self.backup_created and not self.switched
        assert interfaces() == {"lo", SEND_IF}
        with self.receiver():
            assert interfaces() == {"lo", RECV_IF}
        command("ip", "link", "add", BACKUP_SEND_IF, "type", "veth",
                "peer", "name", BACKUP_RECV_IF)
        self.backup_created = True
        command("ip", "link", "set", BACKUP_RECV_IF, "netns", str(self.holder.pid))
        self.prepare_backup(BACKUP_SEND_IF, BACKUP_SENDER_IP)
        with self.receiver():
            self.prepare_backup(BACKUP_RECV_IF, BACKUP_RECEIVER_IP)
            self.steer(SENDER_IP, BACKUP_SENDER_IP, BACKUP_RECV_IF, RECEIVER_IP)
            assert interfaces() == {"lo", RECV_IF, BACKUP_RECV_IF}
        self.steer(RECEIVER_IP, BACKUP_RECEIVER_IP, BACKUP_SEND_IF, SENDER_IP)
        assert interfaces() == {"lo", SEND_IF, BACKUP_SEND_IF}
        # Save the old phase counters before replacing both primary qdiscs.
        primary = self.evidence()
        self.configure("loss", "100%")
        self.switched = True
        self.backup_at_cut = self.backup_evidence()
        return primary

    def backup_evidence(self):
        assert self.switched
        sender = self.stats(BACKUP_SEND_IF)
        with self.receiver():
            receiver = self.stats(BACKUP_RECV_IF)
        return sender, receiver

    def backup_since_cut(self):
        # Exclude all overlap traffic while the new route was being installed.
        assert self.backup_at_cut is not None
        final = self.backup_evidence()
        delta = tuple(
            {key: after[key] - before[key] for key in after}
            for before, after in zip(self.backup_at_cut, final, strict=True)
        )
        assert all(value >= 0 for row in delta for value in row.values())
        return delta


def failover_self_test(outer):
    """Real UDP round trips using the same bound socket addresses on both paths."""
    with FailoverPair(outer) as pair:
        pair.configure("delay", "25ms")
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sender:
            sender.bind((SENDER_IP, 0))
            sender.settimeout(3)
            with pair.receiver():
                receiver = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                receiver.bind((RECEIVER_IP, 0))
            with receiver:
                receiver.settimeout(3)
                original = (sender.getsockname(), receiver.getsockname())
                for marker in (b"primary", b"backup"):
                    sender.sendto(marker, original[1])
                    received, peer = receiver.recvfrom(64)
                    assert received == marker and peer == original[0]
                    receiver.sendto(marker, original[0])
                    received, peer = sender.recvfrom(64)
                    assert received == marker and peer == original[1]
                    if marker == b"primary":
                        primary = pair.switch()
                        assert all(row["packets"] > 0 for row in primary)
                assert (sender.getsockname(), receiver.getsockname()) == original
                backup = pair.backup_since_cut()
                assert all(row["packets"] > 0 for row in backup)
                assert all(row["bytes"] == 0 for row in pair.evidence()), "primary forwarded after cut"
    print(f"PASS isolated route failover primary={primary} backup={backup}", flush=True)
