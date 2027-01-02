#!/usr/bin/env python3
"""Check the explicit CI profiles and path boundaries without extra dependencies.

This checks the checked-in policy, not GitHub's live event scheduler.
actionlint validates the actual workflow expressions and glob syntax.
"""
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS = ROOT / ".github/workflows"
FULL = (
    "github.event_name == 'workflow_dispatch' || "
    "(github.event_name == 'pull_request' && "
    "github.event.pull_request.head.repo.full_name == github.repository && "
    "(startsWith(github.head_ref, 'release/') || startsWith(github.head_ref, 'ci/full-')))"
)


def read(name):
    return (WORKFLOWS / name).read_text(encoding="utf-8")


def matrix_profiles(workflow, field):
    pattern = re.escape(field) + r": >-\n\s*\$\{\{ fromJSON\(\("
    pattern += re.escape(FULL) + r"\) && '([^']+)' \|\| '([^']+)'\) \}\}"
    match = re.search(pattern, workflow)
    assert match, f"Missing full/daily selector: {field}"
    return tuple(json.loads(item) for item in match.groups())


def trigger_paths(workflow, event):
    block = re.search(
        rf"(?m)^  {event}:\n(?P<body>(?:    [^\n]*\n|      [^\n]*\n)+)",
        workflow,
    )
    assert block, f"Missing {event} trigger"
    return re.findall(r"(?m)^      - '([^']+)'$", block["body"])


def path_matches(path, pattern):
    """Model only the literal, *, ** and **/ patterns used by this policy."""
    regex = ""
    while pattern:
        if pattern.startswith("**/"):
            regex += "(?:.*/)?"
            pattern = pattern[3:]
        elif pattern.startswith("**"):
            regex += ".*"
            pattern = pattern[2:]
        elif pattern.startswith("*"):
            regex += "[^/]*"
            pattern = pattern[1:]
        else:
            regex += re.escape(pattern[0])
            pattern = pattern[1:]
    return re.fullmatch(regex, path) is not None


def triggered(paths, path):
    result = False
    for pattern in paths:
        exclude = pattern.startswith("!")
        if path_matches(path, pattern[1:] if exclude else pattern):
            result = not exclude
    return result


def require_paths(paths, positive, negative):
    for path in positive:
        assert triggered(paths, path), f"Missing trigger: {path}"
    for path in negative:
        assert not triggered(paths, path), f"Unexpected trigger: {path}"


def check_cargo_test_steps(ci):
    # Bound the full cargo invocation without filtering tests or masking failures.
    cargo_step = ci.split("      - name: cargo test\n", 1)[1].split("      - ", 1)[0]
    if cargo_step.strip().splitlines() != [
        "timeout-minutes: 45",
        "        run: cargo test --locked --workspace --all-features --bins --tests --examples",
    ]:
        raise AssertionError("Expected bounded, mandatory workspace tests")

    export_cancellation = re.search(
        r"(?m)^      - name: Repeat export cancellation cleanup on affected nightly platforms\n"
        r"        if: (?P<condition>[^\n]+)", ci,
    )
    assert export_cancellation
    assert "matrix.channel == 'nightly'" in export_cancellation["condition"]
    assert "aarch64-unknown-linux-gnu" in export_cancellation["condition"]
    assert "x86_64-pc-windows-msvc" in export_cancellation["condition"]
    assert "windows-gnu" not in export_cancellation["condition"]


def main():
    ci = read("ci.yml")
    pake = read("pake-prototype.yml")
    release = read("release-rehearsal.yml")
    preflight = read("release-preflight.yml")
    targets, daily_targets = matrix_profiles(ci, "target")
    channels, daily_channels = matrix_profiles(ci, "channel")
    adapters, daily_adapters = matrix_profiles(pake, "include")
    full_targets = {
        "x86_64-unknown-linux-gnu": "ubuntu-latest",
        "aarch64-unknown-linux-gnu": "ubuntu-24.04-arm",
        "aarch64-apple-darwin": "macos-15",
        "x86_64-pc-windows-msvc": "windows-latest",
    }
    assert {target["toolchain"]: target["os"] for target in targets} == full_targets
    assert {target["toolchain"]: target["os"] for target in daily_targets} == {
        key: full_targets[key] for key in (
            "x86_64-unknown-linux-gnu", "aarch64-apple-darwin", "x86_64-pc-windows-msvc",
        )
    }
    assert all(target in targets for target in daily_targets)
    assert "x86_64-pc-windows-gnu" not in ci
    assert channels == ["stable", "beta", "nightly"]
    assert daily_channels == ["stable"]
    assert {(item["os"], item["rust"]) for item in adapters} == {
        ("ubuntu-latest", "1.91.0"), ("ubuntu-latest", "stable"),
        ("macos-15", "stable"), ("windows-latest", "stable"),
    }
    assert daily_adapters == [{"os": "ubuntu-latest", "rust": "stable"}]
    jobs = re.findall(r'(?m)^  ([a-z][a-z-]*):$', ci.split('jobs:\n', 1)[1])
    assert set(jobs) == {'workflow-lint', 'installer-test', 'lint', 'msrv', 'test', 'check-deps'}
    full_ordinary_jobs = len(targets) * len(channels) + len(jobs) - 1
    daily_ordinary_jobs = len(daily_targets) * len(daily_channels) + len(jobs) - 1
    assert full_ordinary_jobs == 17
    assert daily_ordinary_jobs == 8
    assert full_ordinary_jobs + len(adapters) == 21
    assert daily_ordinary_jobs + len(daily_adapters) == 9

    check_cargo_test_steps(ci)

    ordinary = trigger_paths(ci, "pull_request")
    independent = trigger_paths(pake, "pull_request")
    assert ordinary == trigger_paths(ci, "push")
    assert independent == trigger_paths(pake, "push")
    require_paths(ordinary, (
        "Cargo.toml", "Cargo.lock", "src/core/receiver/tests/directory.rs",
        "src/core/receiver/download.rs", "src/bin/sendmer.rs",
        "shared/invitation/cli/terminal.rs", "shared/discovery/mod.rs",
        "adapters/invitation/tests/cli_pty.py", "adapters/discovery/Cargo.lock",
        "tests/fixtures/invitation_summary_v1.json", "tests/ci-policy.py",
        ".github/workflows/ci.yml", ".github/workflows/release.yml",
        "scripts/check-code-size.py", "clippy.toml", "install.ps1", "install.sh",
    ), ("README.md", "README_ZH.md", "CHANGELOG.md", "docs/MAINLINE.md",
        ".vscode/settings.json", "LICENSE", ".gitignore", "unrelated.txt"))
    require_paths(independent, (
        "Cargo.toml", "Cargo.lock", "clippy.toml", "src/lib.rs",
        "src/core/receiver/download.rs", "src/core/filesystem/export.rs",
        "shared/invitation/cli/terminal.rs", "adapters/invitation/Cargo.lock",
        "adapters/invitation/tests/cli_pty.py",
        "tests/pake-prototype/exchange.rs",
        "tests/fixtures/invitation_summary_v1.json",
        ".github/workflows/pake-prototype.yml",
    ), ("docs/07-invitation-pake-prototype.md",
        "src/core/receiver/tests/directory/save_failure.rs",
        "src/core/manifest/tests.rs", "src/core/events/schema_tests.rs",
        "src/bin/cli/invitation_resume_tests.rs",
        "shared/discovery/mod.rs", "adapters/discovery/Cargo.toml",
        "README.md", "install.sh", "tests/cli.rs"))
    require_paths(trigger_paths(release, "pull_request"), (
        "Cargo.toml", "Cargo.lock", "adapters/invitation/Cargo.lock",
        "tests/pake-prototype/Cargo.lock", "docs/RELEASE_NOTES_V0.15.0.md",
        ".github/workflows/release.yml", "scripts/validate-release-sbom.py",
        "install.ps1", "tests/release-version.sh",
    ), ("src/core/receiver/download.rs", "src/core/receiver/tests/directory.rs",
        "README.md", "docs/MAINLINE.md", "adapters/discovery/Cargo.toml",
        "tests/cli.rs"))
    require_paths(trigger_paths(preflight, "push"), (
        ".github/workflows/release-preflight.yml",
        ".github/workflows/release.yml", "scripts/check-release-config.sh",
    ), ("Cargo.toml", "Cargo.lock", "README.md", "src/lib.rs"))
    for workflow in (ci, pake, release, preflight):
        assert "  workflow_dispatch:" in workflow
    for name in (
        "Repeat signed-resume revocation on Linux GNU",
        "Native missing-range recovery evidence",
        "native release binary version smoke",
    ):
        assert f"- name: {name}\n        if: env.FULL_CI == 'true' && " in ci
    for name in (
        "Native interactive invitation CLI smoke",
        "Native Windows interactive invitation console smoke",
        "Isolated native invitation QUIC data-plane evidence",
        "Isolated native IPv4 multicast discovery evidence",
    ):
        assert f"- name: {name}\n" in ci
        assert f"- name: {name}\n        if: env.FULL_CI" not in ci
    release_policy = (ROOT / "docs/RELEASE.md").read_text(encoding="utf-8")
    for command in (
        "gh workflow run ci.yml --ref main",
        "gh workflow run pake-prototype.yml --ref main",
        'verify_run "$CI_RUN" ci.yml workflow_dispatch',
        'verify_run "$PAKE_RUN" pake-prototype.yml workflow_dispatch',
        'verify_full_jobs "$CI_RUN" 17',
        'verify_full_jobs "$PAKE_RUN" 4',
    ):
        assert command in release_policy, f"Missing release acceptance: {command}"
    print("CI policy: daily 8 ordinary + 1 applicable PAKE; full 17 + 4")
    print("CI policy: trigger and full-only step contracts passed")


if __name__ == "__main__":
    main()
