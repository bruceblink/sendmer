#!/usr/bin/env python3
"""Real two-process terminal smoke. Never emit the synthetic secret/transcript."""
import errno
import json
import os
import re
import select
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from control_link import ControlLink, self_test as control_link_self_test
from terminal_diagnostics import expect_confirmation, self_test as diagnostic_self_test

if os.name == "nt":
    from win_console import Terminal as WindowsTerminal
else:
    import pty
    import termios

WINDOW = 60
CONFIRM = b"Type ALLOW then Enter to authorize; any other input rejects:"
CODE = b"Enter the six-word code locally (hidden), then Enter:"
WAIT = b"Waiting for one authenticated peer..."
PAYLOAD = b"sendmer interactive candidate terminal smoke"
RECOVERY_DISABLED = b"Local policy: signed recovery disabled."
SENDER_RECOVERY = b"Local policy: allow one signed recovery request"
RECEIVER_RECOVERY = b"Local policy: request at most one signed recovery."
ATTEMPT_STARTED = b"Receive attempt started."
ATTEMPT_TIMEOUT = b"Receive attempt failed: transfer idle timeout."
ATTEMPT_COMPLETED = b"Receive attempt completed."
RESUME_REFUSED = b"Signed recovery request refused by local policy; completion not verified."
FAULT_BYTES = 4 * 1024 * 1024 + 13
FAULT_RATE = 512 * 1024
FAULT_IDLE_MS = 2000


class PosixTerminal:
    def __init__(self, argv, env=None):
        self.master, self.slave = pty.openpty()
        self.initial = termios.tcgetattr(self.slave)
        self.transcript = bytearray()
        try:
            self.process = subprocess.Popen(
                argv, stdin=self.slave, stdout=self.slave, stderr=self.slave,
                start_new_session=True, env=env,
            )
        except BaseException:
            os.close(self.master)
            os.close(self.slave)
            raise

    def __enter__(self):
        return self

    def __exit__(self, *_):
        try:
            if self.process.poll() is None:
                self.process.kill()
            self.process.wait(timeout=10)
        finally:
            os.close(self.master)
            os.close(self.slave)

    def read(self, timeout=0.1):
        if select.select([self.master], [], [], timeout)[0]:
            try:
                self.transcript.extend(os.read(self.master, 4096))
            except OSError as error:
                if error.errno != errno.EIO:
                    raise
            if len(self.transcript) > 16_384:
                raise AssertionError("unexpected terminal output volume")

    def expect(self, marker):
        until = time.monotonic() + WINDOW
        while marker not in self.transcript:
            self.read()
            if marker in self.transcript:
                break
            if self.process.poll() is not None:
                raise AssertionError("candidate exited before expected prompt")
            if time.monotonic() >= until:
                raise AssertionError("candidate prompt deadline expired")

    def type(self, text):
        if os.write(self.master, text) != len(text):
            raise AssertionError("incomplete fixture input")

    def finish(self, expected):
        until = time.monotonic() + WINDOW
        while self.process.poll() is None:
            self.read()
            if time.monotonic() >= until:
                raise AssertionError("candidate settlement deadline expired")
        while select.select([self.master], [], [], 0)[0]:
            self.read(0)
        if self.process.returncode not in expected:
            raise AssertionError(
                f"unexpected candidate exit status {self.process.returncode}"
            )
        if termios.tcgetattr(self.slave) != self.initial:
            raise AssertionError("terminal attributes not restored")


Terminal = WindowsTerminal if os.name == "nt" else PosixTerminal


def fields(sender):
    sender.expect(WAIT)
    transcript = sender.transcript
    if os.name == "nt":
        address = re.search(rb"Control address: ((?:127\.0\.0\.1|\[::1\]):[0-9]+)", transcript)
        pin = re.search(rb"Trusted pin: ([0-9a-f]{64})(?![0-9a-f])", transcript)
        code = re.search(rb"Six-word code \(secret; do not log\): ([a-z]+(?:[ -][a-z]+){5})(?![a-z])", transcript)
    else:
        address = re.search(rb"Control address: ((?:127\.0\.0\.1|\[::1\]):[0-9]+)\r?\n", transcript)
        pin = re.search(rb"Trusted pin: ([0-9a-f]{64})\r?\n", transcript)
        code = re.search(rb"Six-word code \(secret; do not log\): ([a-z -]+)\r?\n", transcript)
    if address is None or pin is None or code is None:
        raise AssertionError("candidate publication fields unavailable")
    return address[1].decode(), pin[1].decode(), code[1]


def sender_command(binary, root, ttl="120", resume=False):
    args = [*binary, "send", "127.0.0.1:0", str(root / "payload.bin"),
            "1024", "1024", ttl, "--direct"]
    if resume:
        args.append("--allow-resume")
    return args


def receiver_command(binary, address, pin, root, resume=False):
    args = [*binary, "receive", address, pin, str(root / "output"),
            "1024", "--direct"]
    if resume:
        args.extend(["--resume", "--cache-dir", str(root / "cache"),
                     "--download-idle-timeout-ms", "10000"])
    return args


def reject_stale_sender_input(sender, receiver, sender_resume):
    """A pre-prompt ALLOW must never advance the receiver to consent."""
    deadline = time.monotonic() + WINDOW
    rejected = False
    while sender.process.poll() is None:
        sender.read(0.05)
        receiver.read(0.05)
        assert CONFIRM not in receiver.transcript, "stale sender input advanced receiver consent"
        if CONFIRM in sender.transcript and not rejected:
            expected_policy = SENDER_RECOVERY if sender_resume else RECOVERY_DISABLED
            assert expected_policy in sender.transcript
            # Supply only a fresh rejection, never a fresh approval.
            sender.type(b"\r")
            rejected = True
        assert time.monotonic() < deadline, "stale sender input did not settle"
    sender.finish({3})
    receiver.finish({3, 4})
    # A console may reject stale/ambiguous input before printing the prompt;
    # that is a safe refusal, not permission to accept an unseen summary.
    assert b"Invitation rejected; no authorization." in sender.transcript
    assert CONFIRM not in receiver.transcript
    assert b"Verified signed receipt; sender completed." not in sender.transcript


def exchange(binary, mode, sender_resume=False, receiver_resume=False):
    with tempfile.TemporaryDirectory(prefix="sendmer-invite-cli-") as tmp:
        root = Path(tmp).resolve()
        source = root / "payload.bin"
        content = b"" if mode == "empty" else PAYLOAD
        source.write_bytes(content)
        output = root / "output"
        output.mkdir()
        with Terminal(sender_command(binary, root, resume=sender_resume)) as sender:
            address, pin, code = fields(sender)
            if mode == "sender-stale":
                # This is deliberately before the peer even authenticates.
                sender.type(b"ALLOW\r")
            if mode == "wrong-pin":
                pin = ("0" if pin[0] != "0" else "1") + pin[1:]
            with Terminal(receiver_command(binary, address, pin, root,
                                           receiver_resume)) as receiver:
                receiver.expect(CODE)
                assert not (root / "cache").exists(), "cache created before authentication"
                entered = code
                if mode == "wrong-code":
                    entered = b"abacus abacus abacus abacus abacus abacus"
                    if entered == code:
                        entered = b"abdomen abdomen abdomen abdomen abdomen abdomen"
                receiver.type(entered + b"\r")
                if mode in {"wrong-pin", "wrong-code"}:
                    receiver.finish({4})
                    sender.finish({4})
                elif mode == "sender-stale":
                    reject_stale_sender_input(sender, receiver, sender_resume)
                else:
                    expect_confirmation(sender, sender, receiver, "sender-confirmation", CONFIRM)
                    expected_policy = SENDER_RECOVERY if sender_resume else RECOVERY_DISABLED
                    assert expected_policy in sender.transcript, "incorrect sender policy"
                    sender.type(b"\r" if mode == "sender-deny" else b"ALLOW\r")
                    if mode == "sender-deny":
                        sender.finish({3})
                        receiver.finish({3, 4})
                    else:
                        expect_confirmation(receiver, sender, receiver, "receiver-confirmation", CONFIRM)
                        expected_policy = RECEIVER_RECOVERY if receiver_resume else RECOVERY_DISABLED
                        assert expected_policy in receiver.transcript, "incorrect receiver policy"
                        assert not (root / "cache").exists(), "cache created before consent"
                        receiver.type(b"\r" if mode == "receiver-deny" else b"ALLOW\r")
                        if mode == "receiver-deny":
                            receiver.finish({3})
                            sender.finish({3, 4})
                        else:
                            receiver.finish({0})
                            sender.finish({0})
                            if (output / source.name).read_bytes() != content:
                                raise AssertionError("exported file content differs")
                if entered in receiver.transcript:
                    raise AssertionError("short code echoed by receiver terminal")
                expected = [source.name] if mode in {"success", "empty"} else []
                if sorted(path.name for path in output.iterdir()) != expected:
                    raise AssertionError("unexpected exported files")
                if receiver_resume and expected:
                    cache = root / "cache" / "v1"
                    assert cache.is_dir(), "recovery mode did not use persistent cache"
                    assert not list(cache.iterdir()), "completed cache entry retained"
                else:
                    assert not (root / "cache").exists(), "unexpected cache creation"



def snapshot_record(cache):
    records = list((cache / "v1").glob("*/recovery.json"))
    assert len(records) <= 1, "unexpected number of cache snapshots"
    if not records:
        return None
    try:
        return json.loads(records[0].read_text(encoding="utf-8"))
    except (FileNotFoundError, json.JSONDecodeError):
        # The cache may be replacing its advisory checkpoint.
        return None


def snapshot_verified(record):
    return sum(item["end"] - item["start"]
               for item in record["snapshot"]["verified_ranges"])


def wait_partial_cache(root, sender, receiver):
    deadline = time.monotonic() + WINDOW
    while time.monotonic() < deadline:
        receiver.read(0.05)
        assert sender.process.poll() is None, "sender exited before fault injection"
        assert receiver.process.poll() is None, "receiver exited before fault injection"
        record = snapshot_record(root / "cache")
        if record is None:
            continue
        snapshot = record["snapshot"]
        verified = snapshot_verified(record)
        if (snapshot["last_terminal_state"] is None
                and verified >= 512 * 1024
                and record["transfer_total"] - verified >= 1024 * 1024):
            # The advisory checkpoint schedules the fault only. It is not
            # proof of eligibility or permission to start a new Core receive.
            return record
    raise AssertionError("partial cache checkpoint was not observed")


def fault_environment(root):
    env = os.environ.copy()
    for key in ("IROH_SECRET", "SENDMER_DISABLE_RECOVERY_SNAPSHOT", "RUST_LOG"):
        env.pop(key, None)
    sender_env = env.copy()
    sender_env["TMPDIR"] = str(root / "sender-tmp")
    return sender_env, env


def verify_fault_outcome(root, sender, receiver, first, content, allow_resume):
    assert receiver.transcript.count(ATTEMPT_TIMEOUT) == 1, "actual idle timeout required"
    expected_attempts = 2 if allow_resume else 1
    assert receiver.transcript.count(ATTEMPT_STARTED) == expected_attempts
    assert receiver.transcript.count(ATTEMPT_COMPLETED) == int(allow_resume)
    started = receiver.transcript.index(ATTEMPT_STARTED)
    failed = receiver.transcript.index(ATTEMPT_TIMEOUT)
    assert started < failed, "incorrect attempt/timeout ordering"
    if allow_resume:
        resumed = receiver.transcript.index(ATTEMPT_STARTED, failed)
        completed = receiver.transcript.index(ATTEMPT_COMPLETED)
        assert failed < resumed < completed, "second Core did not follow first failure"
        assert b"Verified signed receipt; sender completed." in sender.transcript
        assert RESUME_REFUSED not in sender.transcript
        assert (root / "output" / "payload.bin").read_bytes() == content
        assert sorted(p.name for p in (root / "output").iterdir()) == ["payload.bin"]
        assert not list((root / "cache" / "v1").iterdir()), "completed cache entry retained"
    else:
        assert RESUME_REFUSED in sender.transcript, "sender did not refuse a recovery header"
        assert b"Verified signed receipt; sender completed." not in sender.transcript
        assert not list((root / "output").iterdir()), "refused recovery exported output"
        retained = snapshot_record(root / "cache")
        assert retained is not None, "refused recovery lost partial cache"
        assert retained["snapshot"]["last_terminal_state"] == "failed"
        assert retained["snapshot"]["session_id"] == first["snapshot"]["session_id"]
        assert snapshot_verified(retained) >= snapshot_verified(first)
        assert snapshot_verified(retained) < retained["transfer_total"]
    assert not list((root / "sender-tmp").iterdir()), "sender temp resources retained"


def fault_recovery(binary, allow_resume):
    with tempfile.TemporaryDirectory(prefix="sendmer-invite-fault-") as tmp:
        root = Path(tmp).resolve()
        content = b"q" * FAULT_BYTES
        (root / "payload.bin").write_bytes(content)
        (root / "output").mkdir()
        (root / "sender-tmp").mkdir()
        sender_env, receiver_env = fault_environment(root)
        limit = str(FAULT_BYTES)
        args = [*binary, "send", "127.0.0.1:0", str(root / "payload.bin"),
                limit, limit, "120", "--direct", "--max-upload-rate", str(FAULT_RATE)]
        if allow_resume:
            args.append("--allow-resume")
        with Terminal(args, env=sender_env) as sender:
            address, pin, code = fields(sender)
            args = [*binary, "receive", address, pin, str(root / "output"), limit,
                    "--direct", "--resume", "--cache-dir", str(root / "cache"),
                    "--download-idle-timeout-ms", str(FAULT_IDLE_MS)]
            with Terminal(args, env=receiver_env) as receiver:
                receiver.expect(CODE)
                receiver.type(code + b"\r")
                sender.expect(CONFIRM)
                policy = SENDER_RECOVERY if allow_resume else RECOVERY_DISABLED
                assert policy in sender.transcript
                sender.type(b"ALLOW\r")
                receiver.expect(CONFIRM)
                assert RECEIVER_RECOVERY in receiver.transcript
                assert not (root / "cache").exists()
                receiver.type(b"ALLOW\r")
                receiver.expect(ATTEMPT_STARTED)
                first = wait_partial_cache(root, sender, receiver)
                # Stop the real rate-limited sender, not a mock provider.
                # Resume well before the existing Core shutdown deadline.
                os.kill(sender.process.pid, signal.SIGSTOP)
                try:
                    time.sleep(2 * FAULT_IDLE_MS / 1000)
                finally:
                    os.kill(sender.process.pid, signal.SIGCONT)
                expected = {0} if allow_resume else {4}
                receiver.finish(expected)
                sender.finish(expected)
                assert code not in receiver.transcript, "short code echoed by receiver"
                verify_fault_outcome(root, sender, receiver, first, content, allow_resume)


def control_network(binary, cut_connection):
    """Actual control TCP only; the original encrypted QUIC Ticket is untouched."""
    with tempfile.TemporaryDirectory(prefix="sendmer-control-link-") as tmp:
        root = Path(tmp).resolve()
        content = b"c" * FAULT_BYTES
        (root / "payload.bin").write_bytes(content)
        (root / "output").mkdir()
        (root / "sender-tmp").mkdir()
        sender_env, receiver_env = fault_environment(root)
        limit = str(FAULT_BYTES)
        with ControlLink() as link:
            # Matching numeric ports preserve the signed Offer's port field.
            # The proxy sees only control bytes, never redirects data packets.
            args = [*binary, "send", f"[::1]:{link.port}", str(root / "payload.bin"),
                    limit, limit, "120", "--direct", "--allow-resume",
                    "--max-upload-rate", str(FAULT_RATE)]
            with Terminal(args, env=sender_env) as sender:
                address, pin, code = fields(sender)
                assert address == f"[::1]:{link.port}"
                args = [*binary, "receive", f"127.0.0.1:{link.port}", pin,
                        str(root / "output"), limit, "--direct", "--resume",
                        "--cache-dir", str(root / "cache"),
                        "--download-idle-timeout-ms", "10000"]
                with Terminal(args, env=receiver_env) as receiver:
                    receiver.expect(CODE)
                    receiver.type(code + b"\r")
                    sender.expect(CONFIRM)
                    assert SENDER_RECOVERY in sender.transcript
                    sender.type(b"ALLOW\r")
                    receiver.expect(CONFIRM)
                    assert RECEIVER_RECOVERY in receiver.transcript
                    assert not (root / "cache").exists()
                    receiver.type(b"ALLOW\r")
                    receiver.expect(ATTEMPT_STARTED)
                    first = wait_partial_cache(root, sender, receiver)
                    assert not list((root / "output").iterdir())
                    link.pause_client()
                    if cut_connection:
                        link.stop()
                        link.check()
                        receiver.finish({4})
                        sender.finish({4})
                        assert receiver.transcript.count(ATTEMPT_STARTED) == 1
                        assert ATTEMPT_TIMEOUT not in receiver.transcript
                        assert ATTEMPT_COMPLETED not in receiver.transcript
                        assert (b"Receive attempt cancelled." in receiver.transcript
                                or b"Receive attempt failed." in receiver.transcript)
                        assert b"Verified signed receipt; sender completed." not in sender.transcript
                        assert not list((root / "output").iterdir())
                        retained = snapshot_record(root / "cache")
                        assert retained is not None
                        assert retained["snapshot"]["last_terminal_state"] in {"cancelled", "failed"}
                        assert retained["snapshot"]["session_id"] == first["snapshot"]["session_id"]
                        assert snapshot_verified(retained) >= snapshot_verified(first)
                        assert snapshot_verified(retained) < retained["transfer_total"]
                    else:
                        # The receiver completes over QUIC and sends its
                        # receipt locally while the TCP uplink is blocked.
                        # Local write success is not remote receipt verification.
                        receiver.finish({0})
                        assert receiver.transcript.count(ATTEMPT_STARTED) == 1
                        assert receiver.transcript.count(ATTEMPT_COMPLETED) == 1
                        assert ATTEMPT_TIMEOUT not in receiver.transcript
                        assert sender.process.poll() is None, "sender completed before receipt forwarding"
                        assert (root / "output" / "payload.bin").read_bytes() == content
                        assert not list((root / "cache" / "v1").iterdir())
                        sender.read(0)
                        assert b"Verified signed receipt; sender completed." not in sender.transcript
                        before = link.forwarded[0]
                        link.resume_client()
                        sender.finish({0})
                        assert b"Verified signed receipt; sender completed." in sender.transcript
                        link.stop()
                        link.check()
                        assert link.forwarded[0] > before, "held receipt was never forwarded"
                    assert code not in receiver.transcript
                    assert not list((root / "sender-tmp").iterdir())
            assert all(count > 0 for count in link.forwarded)
            assert all(a > b for a, b in zip(link.fragments, link.reads))


def invalid_recovery_cache(binary):
    with tempfile.TemporaryDirectory(prefix="sendmer-invalid-recovery-cache-") as tmp:
        root = Path(tmp).resolve()
        (root / "cache").write_bytes(b"fixture-sentinel")
        with Terminal(receiver_command(binary, "127.0.0.1:1", "12" * 32,
                                       root, True)) as receiver:
            receiver.finish({2})
            assert CODE not in receiver.transcript, "invalid cache reached code prompt"
        assert (root / "cache").read_bytes() == b"fixture-sentinel"
        assert not (root / "output").exists()


def overlapping_recovery_paths(binary):
    with tempfile.TemporaryDirectory(prefix="sendmer-overlap-cache-") as tmp:
        root = Path(tmp).resolve()
        cache = root / "cache"
        cache.mkdir()
        (cache / "sentinel").write_bytes(b"fixture-sentinel")
        alias = root / "alias"
        alias.symlink_to(cache, target_is_directory=True)
        for output, cache_arg in [
            (cache, cache),
            (cache / "v1" / "entry" / "output", cache),
            (root / "output", root / "output" / "cache"),
            (alias / "output", cache),
        ]:
            args = [*binary, "receive", "127.0.0.1:1", "12" * 32,
                    str(output), "1024", "--resume", "--cache-dir",
                    str(cache_arg), "--download-idle-timeout-ms", "10000"]
            with Terminal(args) as receiver:
                receiver.finish({2})
                assert CODE not in receiver.transcript, "overlapping paths reached authentication"
        assert (cache / "sentinel").read_bytes() == b"fixture-sentinel"
        assert sorted(path.name for path in cache.iterdir()) == ["sentinel"]
        assert not (root / "output").exists()


def windows_overlapping_paths(binary):
    # Windows CI does not assume developer mode or symlink privileges.
    # Exercise native same-directory, ancestor and case alias rejection.
    with tempfile.TemporaryDirectory(prefix="sendmer-win-overlap-") as tmp:
        root = Path(tmp).resolve()
        cache = root / "cache"
        cache.mkdir()
        (cache / "sentinel").write_bytes(b"fixture-sentinel")
        for output, cache_arg in [
            (cache, cache),
            (cache / "v1" / "entry" / "output", cache),
            (root / "output", root / "output" / "cache"),
            (root / "CACHE" / "output", cache),
        ]:
            args = [*binary, "receive", "127.0.0.1:1", "12" * 32,
                    str(output), "1024", "--resume", "--cache-dir",
                    str(cache_arg), "--download-idle-timeout-ms", "10000"]
            with Terminal(args) as receiver:
                receiver.finish({2})
                assert CODE not in receiver.transcript
        assert (cache / "sentinel").read_bytes() == b"fixture-sentinel"
        assert sorted(path.name for path in cache.iterdir()) == ["sentinel"]
        assert not (root / "output").exists()


def cancelled_and_expired(binary):
    with tempfile.TemporaryDirectory(prefix="sendmer-invite-cli-stop-") as tmp:
        root = Path(tmp)
        (root / "payload.bin").write_bytes(PAYLOAD)
        with Terminal(sender_command(binary, root)) as sender:
            sender.expect(WAIT)
            if os.name == "nt":
                # Processed native console input generates Ctrl+C for the
                # actual CLI; the in-console observer remains attached.
                sender.type(b"\x03")
            else:
                os.kill(sender.process.pid, signal.SIGINT)
            sender.finish({130})
        with Terminal(sender_command(binary, root, "1")) as sender:
            sender.expect(WAIT)
            sender.finish({4})


def main():
    binary = [str(Path(sys.argv[1]).resolve()), *sys.argv[2:]]
    diagnostic_self_test()
    if os.name != "nt":
        control_link_self_test()
    for mode in ["success", "empty", "sender-deny", "sender-stale", "receiver-deny", "wrong-pin", "wrong-code"]:
        exchange(binary, mode)
        print(f"PASS {mode}", flush=True)
    for mode, sender_resume, receiver_resume in [
        ("success", True, True),
        ("empty", True, True),
        ("success", True, False),
        ("success", False, True),
        ("sender-deny", True, True),
        ("sender-stale", True, True),
        ("receiver-deny", True, True),
    ]:
        exchange(binary, mode, sender_resume, receiver_resume)
        print(f"PASS {mode} recovery sender={sender_resume} receiver={receiver_resume}", flush=True)
    invalid_recovery_cache(binary)
    print("PASS invalid recovery cache before authentication", flush=True)
    if os.name == "nt":
        windows_overlapping_paths(binary)
        print("PASS native Windows overlapping recovery paths before authentication", flush=True)
    else:
        overlapping_recovery_paths(binary)
        print("PASS overlapping recovery paths before authentication", flush=True)
        for allow_resume in (True, False):
            fault_recovery(binary, allow_resume)
            print(f"PASS real CLI idle fault recovery allowed={allow_resume}", flush=True)
        for cut in (False, True):
            control_network(binary, cut)
            print(f"PASS independent control TCP network cut={cut}", flush=True)
    cancelled_and_expired(binary)
    with tempfile.TemporaryDirectory(prefix="sendmer-invite-cli-input-") as tmp:
        with Terminal([*binary, "receive", "127.0.0.1:1", "12" * 32,
                       tmp, "1024"]) as receiver:
            receiver.expect(CODE)
            receiver.type(b"\x03")
            receiver.finish({3})
    print("PASS interrupt, expiry and hidden-input cancellation", flush=True)


if __name__ == "__main__":
    main()
