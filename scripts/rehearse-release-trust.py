#!/usr/bin/env python3
"""Local-only signature and provenance exercise; never an official trust root.

No OIDC identity, Rekor entry, TSA, registry, GitHub attestation or asset upload.
The ephemeral key and trust files exist only in a fixture temporary directory.
Production installers must continue to require the official tagged identity.
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

BUILDER = "https://github.com/bruceblink/sendmer/.github/workflows/release-rehearsal.yml"


def run(tool, root, *args, expect_success=True):
    env = os.environ.copy()
    # Never consume CI signing credentials. Local key operations use only the
    # explicitly supplied empty service config and local trusted root.
    for key in list(env):
        if key.startswith(("ACTIONS_ID_TOKEN_", "SIGSTORE_", "COSIGN_")):
            env.pop(key)
    env["COSIGN_PASSWORD"] = ""
    result = subprocess.run([tool, *map(str, args)], cwd=root, env=env,
                            capture_output=True, timeout=60)
    if (result.returncode == 0) != expect_success:
        raise AssertionError(f"local Cosign {args[0]} returned {result.returncode}")


def sign_and_verify(tool, root, artifact):
    bundle = root / (artifact.name + ".sigstore.json")
    run(tool, root, "sign-blob", "--key", "cosign.key", "--signing-config",
        "signing-config.json", "--trusted-root", "trusted-root.json",
        "--bundle", bundle, "--yes", artifact)
    verify = ["verify-blob", "--key", "cosign.pub", "--trusted-root",
              "trusted-root.json", "--insecure-ignore-tlog", "--bundle", bundle]
    run(tool, root, *verify, artifact)
    tampered = root / "tampered.bin"
    tampered.write_bytes(artifact.read_bytes() + b"rehearsal tamper")
    run(tool, root, *verify, tampered, expect_success=False)
    material = json.loads(bundle.read_text(encoding="utf-8"))["verificationMaterial"]
    assert not material.get("tlogEntries") and not material.get("timestampVerificationData")
    assert "certificate" not in material and "x509CertificateChain" not in material


def attest_and_verify(tool, root, archive, target, commit):
    predicate = {
        "buildDefinition": {
            "buildType": BUILDER,
            "externalParameters": {"target": target, "rehearsal": True},
            "internalParameters": {},
            "resolvedDependencies": [{
                "uri": "git+https://github.com/bruceblink/sendmer",
                "digest": {"gitCommit": commit},
            }],
        },
        "runDetails": {"builder": {"id": BUILDER}, "metadata": {}},
    }
    (root / "predicate.json").write_text(json.dumps(predicate), encoding="utf-8")
    bundle = root / (archive.name + ".attestation.json")
    run(tool, root, "attest-blob", "--key", "cosign.key", "--signing-config",
        "signing-config.json", "--trusted-root", "trusted-root.json",
        "--bundle", bundle, "--predicate", "predicate.json",
        "--type", "slsaprovenance1", "--yes", archive)
    verify = ["verify-blob-attestation", "--key", "cosign.pub", "--trusted-root",
              "trusted-root.json", "--insecure-ignore-tlog", "--bundle", bundle,
              "--type", "slsaprovenance1"]
    run(tool, root, *verify, archive)
    tampered = root / "tampered.bin"
    tampered.write_bytes(archive.read_bytes() + b"rehearsal tamper")
    run(tool, root, *verify, tampered, expect_success=False)
    data = json.loads(bundle.read_text(encoding="utf-8"))
    material = data["verificationMaterial"]
    assert not material.get("tlogEntries") and not material.get("timestampVerificationData")
    statement = json.loads(base64.b64decode(data["dsseEnvelope"]["payload"], validate=True))
    assert statement["predicateType"] == "https://slsa.dev/provenance/v1"
    subject, = statement["subject"]
    assert subject["digest"]["sha256"] == hashlib.sha256(archive.read_bytes()).hexdigest()
    actual = statement["predicate"]
    assert actual["buildDefinition"]["externalParameters"] == {"target": target, "rehearsal": True}
    dep, = actual["buildDefinition"]["resolvedDependencies"]
    assert dep["digest"]["gitCommit"] == commit
    assert actual["runDetails"]["builder"]["id"] == BUILDER


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--target", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--cosign", default="cosign")
    args = parser.parse_args()
    assert re.fullmatch(r"[0-9a-f]{40}", args.commit)
    archive = args.archive.resolve(strict=True)
    sbom = Path(str(archive) + ".spdx.json").resolve(strict=True)
    tool = args.cosign
    if Path(tool).is_file():
        tool = str(Path(tool).resolve())
    with tempfile.TemporaryDirectory(prefix="sendmer-local-trust-") as temp:
        root = Path(temp)
        run(tool, root, "generate-key-pair")
        run(tool, root, "signing-config", "create", "--out", "signing-config.json")
        run(tool, root, "trusted-root", "create", "--out", "trusted-root.json")
        config = json.loads((root / "signing-config.json").read_text(encoding="utf-8"))
        assert set(config) <= {"mediaType", "rekorTlogConfig", "tsaConfig"}
        assert not config.get("rekorTlogConfig") and not config.get("tsaConfig")
        trusted = json.loads((root / "trusted-root.json").read_text(encoding="utf-8"))
        assert set(trusted) == {"mediaType"}
        sign_and_verify(tool, root, archive)
        sign_and_verify(tool, root, sbom)
        attest_and_verify(tool, root, archive, args.target, args.commit)
    print(f"REHEARSAL_LOCAL_TRUST target={args.target} source={args.commit} "
          "archive=verified sbom=verified provenance=verified tamper=rejected "
          "identity=ephemeral-key no-transparency-log no-publication")


if __name__ == "__main__":
    main()
