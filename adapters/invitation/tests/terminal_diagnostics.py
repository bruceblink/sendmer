"""Failure-only terminal observations; never emit captured terminal text."""

import json

MARKERS = {
    "code_prompt": b"Enter the six-word code locally (hidden), then Enter:",
    "confirmation": b"Type ALLOW then Enter to authorize; any other input rejects:",
    "waiting": b"Waiting for one authenticated peer...",
    "denied": b"Invitation rejected; no authorization.",
    "failed": b"Invitation failed or expired; completion not verified.",
    "terminal_unavailable": b"Interactive terminal required; input or output unavailable.",
    "receipt": b"Verified signed receipt; sender completed.",
}


def snapshot(terminal):
    # A bounded additional nonblocking read can expose an already queued
    # terminal marker. Absence means not observed, not that it never occurred.
    read_failed = False
    try:
        terminal.read(0)
    except Exception:
        read_failed = True
    try:
        status = terminal.process.poll()
        poll_failed = False
    except Exception:
        status = None
        poll_failed = True
    return {
        "status": status,
        "poll_failed": poll_failed,
        "read_failed": read_failed,
        "observed_bytes": len(terminal.transcript),
        "eof": bool(getattr(terminal, "eof", False)),
        "overflow": bool(getattr(terminal, "overflow", False)),
        "transport_error": getattr(terminal, "read_error", None) is not None,
        "observed": {name: marker in terminal.transcript for name, marker in MARKERS.items()},
    }


def expect_confirmation(target, sender, receiver, role, marker):
    try:
        target.expect(marker)
    except AssertionError:
        # No raw output, error chain, endpoint, pin, code or arguments.
        # Preserve the original failure, timeout, and authorization checks.
        print("invitation_console_diagnostic " + json.dumps({
            "waiting_for": role,
            "sender": snapshot(sender),
            "receiver": snapshot(receiver),
        }, sort_keys=True), flush=True)
        raise


def self_test():
    class Fake:
        def __init__(self):
            self.transcript = MARKERS["code_prompt"] + b" synthetic-secret-not-for-logs"
            self.process = self

        def read(self, timeout):
            assert timeout == 0

        def poll(self):
            return 4

    observation = snapshot(Fake())
    assert observation["status"] == 4
    assert observation["observed"]["code_prompt"] is True
    assert observation["observed"]["confirmation"] is False
    assert observation["read_failed"] is False
    assert "synthetic-secret-not-for-logs" not in json.dumps(observation)
    print("PASS terminal diagnostic redaction", flush=True)


if __name__ == "__main__":
    self_test()
