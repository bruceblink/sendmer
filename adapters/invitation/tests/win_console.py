"""Native ConPTY transport and an in-console mode restoration observer."""
import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import Path
import queue
import re
import signal
import sys
import threading
import time

import win_console_api as api

WINDOW = 60
MAX_OUTPUT = 32 * 1024
RESTORED = b"SENDMER_CONSOLE_MODES_RESTORED"
# Strip transport presentation escapes, not application text. Reparse the
# bounded complete byte buffer so sequences split by pipe reads are handled.
VT = re.compile(rb"\x1b(?:\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\))")


def observe(argv):
    # The actual binary inherits the same native console. The observer stays
    # attached so that the original modes can be checked after child exit.
    # A handler (not SIG_IGN) avoids propagating ignored Ctrl+C to the child.
    signal.signal(signal.SIGINT, lambda *_: None)
    # The observer is a dedicated process. Never pass the runner's inherited
    # redirected stdio to the application, even if a ConPTY is attached.
    for key in ("IROH_SECRET", "RUST_LOG", "SENDMER_DISABLE_RECOVERY_SNAPSHOT"):
        os.environ.pop(key, None)
    with api.bind_console_handles() as handles:
        original = api.console_modes()
        status = api.run_console_child(argv, handles)
        if api.console_modes() != original:
            api.console_message(handles[1], "SENDMER_CONSOLE_MODE_RESTORE_FAILED")
            return 125
        api.console_message(handles[1], RESTORED.decode("ascii"))
        return status


class Terminal:
    def __init__(self, argv):
        self.input = self.output = self.console = self.job = self.handle = None
        self.reader = None
        self.chunks = queue.Queue()
        self.raw = bytearray()
        self.transcript = b""
        self.process = self
        self.returncode = None
        self.eof = False
        self.read_error = None
        self.overflow = False
        try:
            self.start(argv)
        except BaseException:
            self.close()
            raise

    def start(self, argv):
        # Pipes have no inheritable handles; only the pseudoconsole owns the
        # two ends transferred to it.
        input_read = output_write = None
        try:
            input_read, self.input = api.pipe()
            self.output, output_write = api.pipe()
            console = w.HANDLE()
            hr = api.create_console(api.COORD(240, 100), input_read,
                                    output_write, 0, c.byref(console))
            if hr != 0:
                raise AssertionError(f"CreatePseudoConsole HRESULT {hr & 0xffffffff:08x}")
            self.console = console.value
        finally:
            for handle in (input_read, output_write):
                if handle:
                    api.close_handle(handle)
        self.reader = threading.Thread(target=self.drain, daemon=True)
        self.reader.start()
        self.job = api.job()
        observer = [sys.executable, "-B", str(Path(__file__).resolve()), "--observe", *argv]
        self.handle = api.spawn(self.console, observer, self.job)

    def drain(self):
        # Keep draining on overflow, so closing the pseudoconsole cannot
        # deadlock on its output pipe. Never print captured terminal bytes.
        buffer = c.create_string_buffer(4096)
        total = 0
        try:
            while True:
                size = w.DWORD()
                if not api.read_file(self.output, buffer, len(buffer), c.byref(size), None):
                    error = c.get_last_error()
                    if error not in (109, 232, 233):  # pipe EOF / closing
                        self.read_error = error
                    return
                if not size.value:
                    return
                total += size.value
                if total > MAX_OUTPUT:
                    self.overflow = True
                else:
                    self.chunks.put(buffer.raw[:size.value])
        finally:
            self.chunks.put(None)

    def read(self, timeout=0.1):
        try:
            item = self.chunks.get(timeout=timeout)
        except queue.Empty:
            item = b""
        if item is None:
            self.eof = True
        else:
            self.raw.extend(item)
            self.transcript = VT.sub(b"", self.raw)
        if self.overflow or self.read_error is not None:
            raise AssertionError("native terminal output transport failed or exceeded its limit")

    def poll(self):
        if self.returncode is not None:
            return self.returncode
        if not self.handle:
            return None
        result = api.wait_process(self.handle, 0)
        if result == api.WAIT_TIMEOUT:
            return None
        if result != api.WAIT_OBJECT_0:
            raise AssertionError("native process wait failed")
        status = w.DWORD()
        api.require(api.exit_code(self.handle, c.byref(status)), "GetExitCodeProcess")
        self.returncode = status.value
        return self.returncode

    def expect(self, marker):
        deadline = time.monotonic() + WINDOW
        while marker not in self.transcript:
            self.read()
            if marker in self.transcript:
                return
            if self.poll() is not None:
                # Drain any trailing console output, then fail promptly.
                self.close()
                if marker in self.transcript:
                    return
                raise AssertionError(f"native terminal exited before prompt (status {self.returncode})")
            if self.eof or time.monotonic() >= deadline:
                raise AssertionError("native terminal prompt unavailable")

    def type(self, text):
        # ConPTY input is a UTF-8 byte stream; synthetic input is ASCII.
        buffer = c.create_string_buffer(text)
        written = w.DWORD()
        api.require(api.write_file(self.input, buffer, len(text), c.byref(written), None),
                    "WriteFile")
        if written.value != len(text):
            raise AssertionError("incomplete native terminal input")

    def finish(self, expected):
        deadline = time.monotonic() + WINDOW
        while self.poll() is None:
            self.read()
            if time.monotonic() >= deadline:
                raise AssertionError("native terminal settlement deadline expired")
        self.close()
        if RESTORED not in self.transcript:
            raise AssertionError(f"native console mode restoration not observed (status {self.returncode})")
        if self.returncode not in expected:
            raise AssertionError(f"unexpected native terminal exit status {self.returncode}")

    def close(self):
        # Close the fixture-owned job first (kills any remaining child);
        # keep the output reader active across ClosePseudoConsole.
        if self.job:
            api.close_handle(self.job)
            self.job = None
        if self.handle:
            api.wait_process(self.handle, 5000)
            api.close_handle(self.handle)
            self.handle = None
        if self.input:
            api.close_handle(self.input)
            self.input = None
        if self.console:
            api.close_console(self.console)
            self.console = None
        try:
            if self.reader:
                self.reader.join(timeout=10)
                if self.reader.is_alive():
                    raise AssertionError("native output reader did not settle")
                self.reader = None
                while not self.chunks.empty():
                    self.read(0)
        finally:
            if self.output:
                api.close_handle(self.output)
                self.output = None

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()


if __name__ == "__main__":
    assert len(sys.argv) >= 3 and sys.argv[1] == "--observe"
    sys.exit(observe(sys.argv[2:]))
