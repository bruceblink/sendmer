"""Bounded, byte-transparent loopback TCP fault fixture.

The actual sender normally listens on IPv6 loopback at the same numeric
port as this IPv4 listener. A separate network namespace also permits
an IPv4 target at that port. No offer, fingerprint, envelope, or data
Ticket is rewritten. The fixture never logs the transferred bytes.
"""
import select
import socket
import threading

CHUNK_BYTES = 7
CHUNK_DELAY = 0.004
MAX_DIRECTION_BYTES = 16384


class ControlLink:
    def __init__(self, target_host="::1"):
        self.target_host = target_host
        self.listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        try:
            self.listener.bind(("127.0.0.1", 0))
            self.listener.listen(1)
        except BaseException:
            self.listener.close()
            raise
        self.port = self.listener.getsockname()[1]
        self.listener.settimeout(0.1)
        self.stopped = threading.Event()
        self.paused = threading.Event()
        self.pause_observed = threading.Event()
        self.error = None
        self.forwarded = [0, 0]
        self.fragments = [0, 0]
        self.reads = [0, 0]
        self.worker = threading.Thread(target=self._run, daemon=True)

    def __enter__(self):
        self.worker.start()
        return self

    def __exit__(self, exc_type, *_):
        self.stop()
        if exc_type is None:
            self.check()

    def check(self):
        if self.error is not None:
            raise AssertionError(f"control link failed: {type(self.error).__name__}")

    def pause_client(self):
        self.paused.set()
        if not self.pause_observed.wait(timeout=5):
            self.check()
            raise AssertionError("control link did not pause client forwarding")

    def resume_client(self):
        self.paused.clear()

    def stop(self):
        self.stopped.set()
        if self.worker.ident is not None:
            self.worker.join(timeout=6)
            if self.worker.is_alive():
                raise AssertionError("control link did not settle")
        self.listener.close()

    def _run(self):
        try:
            while not self.stopped.is_set():
                try:
                    client, address = self.listener.accept()
                except socket.timeout:
                    continue
                with client:
                    assert address[0] == "127.0.0.1"
                    with socket.create_connection((self.target_host, self.port), timeout=5) as sender:
                        self._forward(client, sender)
                return
        except (ConnectionResetError, BrokenPipeError):
            # A peer may close while we forward the final frame. The caller
            # must independently verify both real processes' outcomes.
            return
        except BaseException as error:
            self.error = error

    def _forward(self, client, sender):
        sockets = [client, sender]
        for peer in sockets:
            peer.settimeout(1)
            peer.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        try:
            while not self.stopped.is_set():
                if self.paused.is_set():
                    self.pause_observed.set()
                    readable = [sender]
                else:
                    self.pause_observed.clear()
                    readable = sockets
                ready, _, _ = select.select(readable, [], [], 0.05)
                for source in ready:
                    direction = sockets.index(source)
                    if direction == 0 and self.paused.is_set():
                        continue
                    data = source.recv(512)
                    if not data:
                        return
                    self.reads[direction] += 1
                    assert self.forwarded[direction] + len(data) <= MAX_DIRECTION_BYTES
                    for offset in range(0, len(data), CHUNK_BYTES):
                        if self.stopped.wait(CHUNK_DELAY):
                            return
                        fragment = data[offset:offset + CHUNK_BYTES]
                        sockets[1 - direction].sendall(fragment)
                        self.forwarded[direction] += len(fragment)
                        self.fragments[direction] += 1
        finally:
            # Closing only the proxy's sockets generates actual TCP EOF.
            # Neither application process is signalled or suspended.
            for peer in sockets:
                try:
                    peer.shutdown(socket.SHUT_RDWR)
                except OSError:
                    pass


def read_exact(peer, count):
    result = bytearray()
    while len(result) < count:
        data = peer.recv(count - len(result))
        if not data:
            raise AssertionError("unexpected fixture EOF")
        result.extend(data)
    return bytes(result)


def self_test():
    """Exercise the actual loopback forwarder without any Rust dependency."""
    payload = bytes(range(128))
    with ControlLink() as link:
        with socket.socket(socket.AF_INET6, socket.SOCK_STREAM) as listener:
            listener.bind(("::1", link.port))
            listener.listen(1)
            listener.settimeout(5)
            with socket.create_connection(("127.0.0.1", link.port), timeout=5) as client:
                server, _ = listener.accept()
                with server:
                    server.settimeout(5)
                    client.sendall(payload)
                    assert read_exact(server, len(payload)) == payload
                    server.sendall(payload[::-1])
                    assert read_exact(client, len(payload)) == payload[::-1]
                    link.pause_client()
                    client.sendall(b"held")
                    assert not select.select([server], [], [], 0.15)[0]
                    link.resume_client()
                    assert read_exact(server, 4) == b"held"
                    link.stop()
                    assert client.recv(1) == b""
                    assert server.recv(1) == b""
        link.check()
        assert link.forwarded == [132, 128]
        assert all(a > b for a, b in zip(link.fragments, link.reads))
    print("PASS loopback control link fragmentation, pause and EOF")


if __name__ == "__main__":
    self_test()
