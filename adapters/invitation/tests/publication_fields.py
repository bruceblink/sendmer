"""Parse the complete synthetic sender publication without logging secrets."""
import re

WAIT = b"Waiting for one authenticated peer..."
CODE_PREFIX = rb"Six-word code \(secret; do not log\): "
# The canonical generator joins six dictionary words with ASCII spaces.
# A dictionary word may contain one internal hyphen; it is NOT a separator
# in the generated publication. Match the complete code and the next marker.
WORD = rb"[a-z]+(?:-[a-z]+)?"
SIX_WORDS = rb"(" + WORD + rb"(?: " + WORD + rb"){5})"
ADDRESS = rb"Control address: ((?:127\.0\.0\.1|\[::1\]):[0-9]+)"
PIN = rb"Trusted pin: ([0-9a-f]{64})"


def parse_fields(transcript, *, windows):
    if windows:
        address = re.search(ADDRESS, transcript)
        pin = re.search(PIN + rb"(?![0-9a-f])", transcript)
        # ConPTY presentation escapes are removed before parsing, so the
        # next line may be adjacent or separated by CR/LF and padding.
        code_end = rb"[ \r\n]*" + re.escape(WAIT)
    else:
        address = re.search(ADDRESS + rb"\r?\n", transcript)
        pin = re.search(PIN + rb"\r?\n", transcript)
        code_end = rb"\r?\n" + re.escape(WAIT)
    code = re.search(CODE_PREFIX + SIX_WORDS + code_end, transcript)
    if address is None or pin is None or code is None:
        raise AssertionError("candidate publication fields unavailable")
    return address[1].decode(), pin[1].decode(), code[1]


def fixture(code, separator, *, waiting=WAIT):
    # Fixed artificial transcript only. Do not capture or print a real code.
    return separator.join((
        b"Control address: 127.0.0.1:12345",
        b"Trusted pin: " + b"0" * 64,
        b"Six-word code (secret; do not log): " + code,
        waiting,
    ))


def self_test():
    # All four hyphenated words in the frozen EFF large v1 dictionary,
    # at every position in the canonical six-space-delimited-word format.
    cases = [b"abacus " * 5 + b"abacus"]
    for word in (b"drop-down", b"felt-tip", b"t-shirt", b"yo-yo"):
        for position in range(6):
            words = [b"abacus"] * 6
            words[position] = word
            cases.append(b" ".join(words))
    cases.append(b"drop-down felt-tip t-shirt yo-yo abacus abacus")
    layouts = ((True, b""), (True, b"\r\n"), (True, b" \r\n  "),
               (False, b"\n"), (False, b"\r\n"))
    count = 0
    for code in cases:
        for windows, separator in layouts:
            actual = parse_fields(fixture(code, separator), windows=windows)
            assert actual == ("127.0.0.1:12345", "0" * 64, code), (
                "complete publication code was not preserved"
            )
            count += 1

    invalid = (
        b"abacus " * 4 + b"abacus",
        b"abacus " * 6 + b"abacus",
        b"abacus abacus abacus abacus abacus drop-",
        b"abacus abacus abacus abacus abacus drop--down",
        b"abacus abacus abacus abacus abacus abacus!",
        b"abacus abacus abacus abacus abacus abacus-abacus-extra",
    )
    for windows, separator in layouts:
        for code in invalid:
            assert_rejected(fixture(code, separator), windows=windows)
        assert_rejected(fixture(cases[0], separator, waiting=b""), windows=windows)
    print(f"PASS complete publication parser ({count} positive, "
          f"{len(layouts) * (len(invalid) + 1)} negative fixtures)", flush=True)


def assert_rejected(transcript, *, windows):
    try:
        parse_fields(transcript, windows=windows)
    except AssertionError:
        return
    raise AssertionError("incomplete or malformed publication was accepted")


if __name__ == "__main__":
    self_test()
