#!/usr/bin/env python3
"""No-publication contract and archive integrity regressions."""
from __future__ import annotations
import hashlib
import importlib.util
import json
import os
import subprocess
from pathlib import Path
import re
import tarfile
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
COMMIT = "0" * 40
VERSION = "v" + tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
TARGETS = {
    "x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl",
    "aarch64-apple-darwin", "x86_64-pc-windows-msvc", "x86_64-pc-windows-gnu",
}


def workflow_contract():
    release = (ROOT / ".github/workflows/release.yml").read_text()
    rehearsal = (ROOT / ".github/workflows/release-rehearsal.yml").read_text()
    matrix_pattern = r"^          - os: (\S+)\n            target: (\S+)$"
    formal_matrix = re.findall(matrix_pattern, release, re.M)
    rehearsal_matrix = re.findall(matrix_pattern, rehearsal, re.M)
    assert {target for _, target in rehearsal_matrix} == TARGETS
    assert len(formal_matrix) == len(rehearsal_matrix) == len(TARGETS)
    assert formal_matrix == rehearsal_matrix, "rehearsal runner matrix diverged from formal release"
    gate = release[release.index("  quality-gate:"):release.index("  create-release:")]
    for command in ("bash tests/release-version.sh", "bash tests/release-assets.sh",
                    "python3 -B tests/release-notes.py", "python3 -B tests/release-rehearsal.py"):
        assert command in gate, f"formal quality gate omitted {command}"
    start = release.index("      - name: Build binary\n", release.index("  build-release:"))
    end = release.index("      - name: Install Cosign\n", start)
    expected = release[start:end].replace("needs.create-release.outputs.release_version",
                                          "needs.context.outputs.version")
    assert expected in rehearsal, "rehearsal packaging diverged from formal release"
    assert re.findall(r"^permissions:\n((?:  .*\n)+)", rehearsal, re.M) == ["  contents: read\n"]
    assert rehearsal.count("persist-credentials: false") == 3
    assert rehearsal.count("cargo publish --dry-run --locked --all-features") == 1
    assert "upload-artifact: false" in rehearsal and "upload-release-assets: false" in rehearsal
    for forbidden in ("id-token: write", "contents: write", "attestations: write",
                      "artifact-metadata: write", "actions/upload-artifact",
                      "actions/attest@", "gh release ", "git push", "git tag ",
                      "secrets.", "pull_request_target:", "upload-artifact: true",
                      "upload-release-assets: true", "uses: ./.github/workflows/release.yml"):
        assert forbidden not in rehearsal, f"forbidden publication capability: {forbidden}"
    assert not re.search(r"cargo publish (?!--dry-run)", rehearsal)
    assert "refs/tags/$VERSION" in rehearsal
    assert "EXPECTED_SHA" in rehearsal and "needs.context.outputs.source" in rehearsal
    assert "insecure-ignore-tlog" not in release
    for installer in ("install.sh", "install.ps1"):
        assert "insecure-ignore-tlog" not in (ROOT / installer).read_text()
    print("release rehearsal workflow parity and read-only contract passed")


def preflight_contract():
    workflow = (ROOT / ".github/workflows/release-preflight.yml").read_text()
    assert "branches: [main]" in workflow
    assert "if: github.ref == 'refs/heads/main'" in workflow
    assert "  contents: read" in workflow and "persist-credentials: false" in workflow
    for forbidden in ("pull_request", "contents: write", "id-token: write",
                      "attestations: write", "git push", "git tag", "cargo publish",
                      "gh release", "actions/upload-artifact"):
        assert forbidden not in workflow
    script = ROOT / "scripts/check-release-config.sh"
    with tempfile.TemporaryDirectory(prefix="sendmer-config-preflight-") as tmp:
        gh = Path(tmp) / "gh"
        gh.write_text(
            '#!/bin/bash\n'
            'test "$*" = "api --method GET repos/bruceblink/sendmer/immutable-releases" || exit 9\n'
            'test "$GH_TOKEN" = "$EXPECTED_TOKEN" || exit 10\n'
            'test "$MOCK_SETTINGS" != error || exit 11\n'
            'printf "%s" "$MOCK_SETTINGS"\n'
        )
        gh.chmod(0o700)
        base = os.environ | {
            "PATH": f"{tmp}:{os.environ['PATH']}",
            "GITHUB_REPOSITORY": "bruceblink/sendmer",
            "GITHUB_TOKEN": "fixture-default",
            "RELEASE_ADMIN_TOKEN": "fixture-admin",
            "CARGO_REGISTRY_TOKEN": "fixture-crate",
            "EXPECTED_TOKEN": "fixture-admin",
            "MOCK_SETTINGS": '{"enabled":true}',
        }
        for overrides, success in (
            ({}, True),
            ({"RELEASE_ADMIN_TOKEN": "", "EXPECTED_TOKEN": "fixture-default"}, True),
            ({"RELEASE_ADMIN_TOKEN": "", "GITHUB_TOKEN": ""}, False),
            ({"MOCK_SETTINGS": '{"enabled":false}'}, False),
            ({"MOCK_SETTINGS": "error"}, False),
            ({"MOCK_SETTINGS": "invalid-json"}, False),
            ({"CARGO_REGISTRY_TOKEN": ""}, False),
        ):
            result = subprocess.run(["bash", str(script)], env=base | overrides,
                                    capture_output=True, text=True)
            assert (result.returncode == 0) == success, overrides
            for secret in ("fixture-default", "fixture-admin", "fixture-crate"):
                assert secret not in result.stdout + result.stderr
    print("trusted-main read-only release configuration contract passed")


def load_asset_checker():
    spec = importlib.util.spec_from_file_location(
        "asset_rehearsal", ROOT / "scripts/rehearse-release-asset.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def expected_metadata(target):
    notice = (ROOT / "shared/invitation/data/NOTICE.md").read_text(encoding="utf-8").replace("\n", " ")
    return (f"sendmer_version={VERSION}\nrust_target={target}\nsource_commit={COMMIT}\n"
            f"wordlist_notice={notice}\n").encode("utf-8")


def metadata_line_endings_contract():
    """Execute the actual packaging commands with both checkout line endings."""
    notice = (ROOT / "shared/invitation/data/NOTICE.md").read_text(encoding="utf-8")
    target = "x86_64-pc-windows-msvc"
    with tempfile.TemporaryDirectory(prefix="sendmer-metadata-eol-") as tmp:
        root = Path(tmp)
        source = root / "shared/invitation/data/NOTICE.md"
        source.parent.mkdir(parents=True)
        (root / "package").mkdir()
        env = os.environ | {"NAME": "package", "VERSION": VERSION,
                            "RUST_TARGET": target, "SOURCE_COMMIT": COMMIT}
        for name in ("release.yml", "release-rehearsal.yml"):
            workflow = (ROOT / ".github/workflows" / name).read_text()
            start = workflow.index("          printf 'sendmer_version=")
            end = workflow.index("\n", workflow.index("          grep -Eq '^wordlist_notice=", start))
            command = workflow[start:end]
            for eol in ("\n", "\r\n"):
                source.write_bytes(notice.replace("\n", eol).encode("utf-8"))
                subprocess.run(["bash", "-euo", "pipefail", "-c", command],
                               cwd=root, env=env, check=True)
                metadata = (root / "package/BUILD-METADATA.txt").read_bytes()
                assert metadata == expected_metadata(target), (name, repr(eol))
                assert b"\r" not in metadata and metadata.count(b"\n") == 4
    print("formal/rehearsal packaging LF and CRLF attribution contract passed")


def fixture(root, target, *, complete_notice=True):
    windows = "windows" in target
    binary = "sendmer.exe" if windows else "sendmer"
    extension = "zip" if windows else "tar.gz"
    archive = root / f"sendmer-{VERSION}-{target}.{extension}"
    content = {
        binary: b"synthetic binary bytes",
        "BUILD-METADATA.txt": expected_metadata(target) if complete_notice else (
            f"sendmer_version={VERSION}\nrust_target={target}\nsource_commit={COMMIT}\n"
            "wordlist_notice=Electronic Frontier Foundation\n"
        ).encode(),
    }
    if windows:
        with zipfile.ZipFile(archive, "w") as output:
            for name, data in content.items():
                output.writestr(name, data)
    else:
        import io
        with tarfile.open(archive, "w:gz") as output:
            for name, data in content.items():
                member = tarfile.TarInfo(name)
                member.size = len(data)
                output.addfile(member, io.BytesIO(data))
    checksum = Path(str(archive) + ".sha256")
    checksum.write_text(f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n")
    sbom = Path(str(archive) + ".spdx.json")
    sbom.write_text(json.dumps({
        "spdxVersion": "SPDX-2.3",
        "packages": [{"SPDXID": "SPDXRef-Package", "name": "sendmer"}],
        "files": [],
        "relationships": [{"spdxElementId": "SPDXRef-DOCUMENT",
                           "relatedSpdxElement": "SPDXRef-Package", "relationshipType": "DESCRIBES"}],
    }))
    return archive, checksum, sbom


def reject(action):
    try:
        action()
    except (AssertionError, ValueError):
        return
    raise AssertionError("tampered rehearsal asset was accepted")


def archive_contract():
    checker = load_asset_checker()
    with tempfile.TemporaryDirectory(prefix="sendmer-rehearsal-contract-") as tmp:
        root = Path(tmp)
        for target in sorted(TARGETS):
            archive, checksum, sbom = fixture(root, target)
            checker.validator().validate_and_enrich(archive, checksum, sbom,
                                                   "bruceblink/sendmer", VERSION)
            _, content, _ = checker.inspect_archive(archive, VERSION, target, COMMIT)
            assert content == b"synthetic binary bytes"
            reject(lambda: checker.inspect_archive(archive, VERSION, target, "1" * 40))
            original = checksum.read_text()
            checksum.write_text(f"{'1' * 64}  {archive.name}\n")
            reject(lambda: checker.inspect_archive(archive, VERSION, target, COMMIT))
            checksum.write_text(original)
            document = json.loads(sbom.read_text())
            document["files"][0]["checksums"][1]["checksumValue"] = "2" * 64
            sbom.write_text(json.dumps(document))
            reject(lambda: checker.inspect_archive(archive, VERSION, target, COMMIT))
            # Even a self-consistent archive/checksum/SBOM cannot substitute
            # just the copyright holder for the complete attribution.
            archive, checksum, sbom = fixture(root, target, complete_notice=False)
            checker.validator().validate_and_enrich(archive, checksum, sbom,
                                                   "bruceblink/sendmer", VERSION)
            reject(lambda: checker.inspect_archive(archive, VERSION, target, COMMIT))
    print("five-target archive metadata, full attribution, checksum and SBOM negative cases passed")


if __name__ == "__main__":
    workflow_contract()
    preflight_contract()
    metadata_line_endings_contract()
    archive_contract()
