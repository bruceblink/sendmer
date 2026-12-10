#!/usr/bin/env python3
"""Inspect and run an actual packaged binary without publishing anything."""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile


def validator():
    spec = importlib.util.spec_from_file_location(
        "release_sbom", Path(__file__).with_name("validate-release-sbom.py")
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def inspect_archive(archive: Path, version: str, target: str, commit: str):
    checks = validator()
    digest = checks.checksum_for(archive)
    checks.validate_checksum(archive, Path(str(archive) + ".sha256"), digest)
    binary = "sendmer.exe" if "windows" in target else "sendmer"
    extension = "zip" if "windows" in target else "tar.gz"
    assert archive.name == f"sendmer-{version}-{target}.{extension}"
    members = checks.read_archive(archive)
    assert set(members) == {binary, "BUILD-METADATA.txt"}
    notice_path = Path(__file__).resolve().parents[1] / "shared/invitation/data/NOTICE.md"
    notice = notice_path.read_text(encoding="utf-8").replace("\n", " ")
    expected_metadata = (
        f"sendmer_version={version}\nrust_target={target}\nsource_commit={commit}\n"
        f"wordlist_notice={notice}\n"
    ).encode("utf-8")
    assert members["BUILD-METADATA.txt"] == expected_metadata, "noncanonical or incomplete build metadata"
    sbom = Path(str(archive) + ".spdx.json")
    document = json.loads(sbom.read_text(encoding="utf-8"))
    assert document["spdxVersion"].startswith("SPDX-2.")
    files = {entry["fileName"]: entry for entry in document["files"]}
    assert set(files) == set(members) and len(files) == len(document["files"])
    for name, content in members.items():
        hashes = {item["algorithm"]: item["checksumValue"] for item in files[name]["checksums"]}
        assert hashes["SHA256"] == hashlib.sha256(content).hexdigest()
        assert hashes["SHA1"] == hashlib.sha1(content).hexdigest()
    root_ids = {rel["relatedSpdxElement"] for rel in document["relationships"]
                if rel["relationshipType"] == "DESCRIBES"}
    root, = [pkg for pkg in document["packages"] if pkg["SPDXID"] in root_ids]
    assert root["checksums"] == [{"algorithm": "SHA256", "checksumValue": digest}]
    assert root["filesAnalyzed"] is True
    return binary, members[binary], digest


def smoke(binary: str, content: bytes, version: str, emulate: bool):
    # Never install into a real user's PATH. Only extract the expected binary
    # from the inspected archive into this fixture-owned temporary directory.
    with tempfile.TemporaryDirectory(prefix="sendmer-release-smoke-") as temp:
        path = Path(temp) / binary
        path.write_bytes(content)
        path.chmod(0o700)
        command = ["qemu-aarch64", str(path)] if emulate else [str(path)]
        env = os.environ.copy()
        env["SENDMER_NO_UPDATE_CHECK"] = "1"
        env.pop("IROH_SECRET", None)
        result = subprocess.run([*command, "--version"], env=env, check=True,
                                capture_output=True, timeout=30)
        actual = result.stdout.decode("utf-8").strip()
        assert actual == f"sendmer {version.removeprefix('v')}", "packaged version mismatch"
        help_result = subprocess.run([*command, "invite", "--help"], env=env,
                                     check=True, capture_output=True, timeout=30)
        help_text = help_result.stdout + help_result.stderr
        for marker in (b"sendmer invite send", b"sendmer invite receive",
                       b"--allow-resume", b"--resume --cache-dir", b"Electronic Frontier Foundation"):
            assert marker in help_text, "packaged invitation feature missing"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--version", required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--qemu-aarch64", action="store_true")
    args = parser.parse_args()
    assert re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", args.version)
    assert re.fullmatch(r"[0-9a-f]{40}", args.commit)
    if args.qemu_aarch64:
        assert args.target == "aarch64-unknown-linux-musl"
    binary, content, digest = inspect_archive(args.archive, args.version, args.target, args.commit)
    smoke(binary, content, args.version, args.qemu_aarch64)
    print(f"REHEARSAL_ASSET target={args.target} sha256={digest} source={args.commit} "
          f"binary_sha256={hashlib.sha256(content).hexdigest()} execution={'qemu' if args.qemu_aarch64 else 'native'}")


if __name__ == "__main__":
    main()
