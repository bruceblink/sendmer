#!/usr/bin/env python3
"""验证 E13.1 邀请样例、字段绑定和脱敏边界。"""

from __future__ import annotations

import json
import base64
import hashlib
import re
import uuid
from pathlib import Path


ROOT = Path(__file__).resolve().parent
FIXTURE_DIR = ROOT / "fixtures"
UUID_V4 = re.compile(
    r"^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$"
)
HEX_64 = re.compile(r"^[0-9a-f]{64}$")
DIRECTORY_SUMMARY_BYTES = 99


def read_fixture(name: str) -> dict[str, object]:
    """读取设计样例，并确保样例是 JSON 对象。"""
    value = json.loads((FIXTURE_DIR / name).read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise AssertionError(f"{name} must contain a JSON object")
    return value


def compact_size(value: dict[str, object]) -> int:
    """按网络传输形式估算 JSON 字节数，不依赖格式化空白。"""
    encoded = json.dumps(value, ensure_ascii=False, separators=(",", ":"))
    return len(encoded.encode("utf-8"))


def encode_directory_summary(value: dict[str, object]) -> bytes:
    """Encode the E13.2-B candidate without changing the production protocol."""
    fields = (
        "schema_version",
        "manifest_schema_version",
        "root_kind",
        "entry_count",
        "file_count",
        "total_size_bytes",
        "manifest_bytes",
        "manifest_digest",
        "payload_root_digest",
    )
    assert set(value) == set(fields)
    assert value["schema_version"] == 1
    assert value["manifest_schema_version"] == 1
    assert value["root_kind"] == "directory"
    integers = [
        value["entry_count"],
        value["file_count"],
        value["total_size_bytes"],
        value["manifest_bytes"],
    ]
    assert all(isinstance(item, int) and 0 <= item < 2**64 for item in integers)
    assert HEX_64.fullmatch(str(value["manifest_digest"]))
    assert HEX_64.fullmatch(str(value["payload_root_digest"]))
    encoded = bytearray([1, 1, 2])
    for item in integers:
        encoded.extend(item.to_bytes(8, "big"))
    encoded.extend(bytes.fromhex(str(value["manifest_digest"])))
    encoded.extend(bytes.fromhex(str(value["payload_root_digest"])))
    assert len(encoded) == DIRECTORY_SUMMARY_BYTES
    return bytes(encoded)


def check_common(value: dict[str, object]) -> None:
    """检查邀请信封的共同绑定字段和固定值。"""
    assert value["schema_version"] == 1
    assert UUID_V4.fullmatch(str(value["invitation_id"]))
    assert isinstance(value["expires_at_ms"], int)
    assert 1 <= len(str(value["sender_label"])) <= 32
    assert HEX_64.fullmatch(str(value["device_fingerprint"]))


def main() -> None:
    discovery = read_fixture("invitation_discovery_v1.json")
    qr = read_fixture("invitation_qr_v1.json")
    ticket_payload = read_fixture("invitation_ticket_payload_v1.json")
    fingerprint_vector = read_fixture("invitation_fingerprint_vector_v1.json")
    summary = read_fixture("invitation_summary_v1.json")
    directory_summary = read_fixture("directory_summary_candidate_v1.json")

    check_common(discovery)
    check_common(qr)
    assert compact_size(discovery) <= 2048
    assert compact_size(qr) <= 8192
    assert len(str(qr["pake_offer"])) <= 4096
    assert len(qr["control_endpoints"]) <= 4
    assert "ticket" not in discovery
    assert "qr_secret" not in discovery
    assert "ticket" not in qr
    assert qr["secret_mode"] == "qr"
    assert isinstance(qr["qr_secret"], str) and qr["qr_secret"]

    assert ticket_payload["schema_version"] == 1
    assert ticket_payload["invitation_id"] == discovery["invitation_id"]
    assert ticket_payload["root_kind"] in {"file", "directory"}
    assert isinstance(ticket_payload["file_count"], int)
    assert isinstance(ticket_payload["total_size_bytes"], int)
    assert HEX_64.fullmatch(str(ticket_payload["content_hash"]))
    assert isinstance(ticket_payload["ticket"], str) and ticket_payload["ticket"]

    # The pre-known synthetic consent summary must bind precisely the
    # displayed content fields, never the bearer Ticket or sample invitation ID.
    fields = {"schema_version", "root_kind", "file_count", "total_size_bytes", "content_hash"}
    assert set(summary) == fields
    assert summary == {field: ticket_payload[field] for field in fields}

    encoded = encode_directory_summary(directory_summary)
    changed = dict(directory_summary)
    changed["total_size_bytes"] += 1
    assert encode_directory_summary(changed) != encoded

    assert fingerprint_vector["schema_version"] == 1
    assert fingerprint_vector["domain"] == "sendmer/invitation-fingerprint/v1"
    invitation_id = uuid.UUID(str(fingerprint_vector["invitation_id"]))
    public_key = base64.urlsafe_b64decode(
        str(fingerprint_vector["sender_ephemeral_public_key"]) + "=="
    )
    material = (
        str(fingerprint_vector["domain"]).encode("utf-8")
        + invitation_id.bytes
        + public_key
    )
    expected = hashlib.sha256(material).hexdigest()
    assert expected == fingerprint_vector["fingerprint"]
    assert len(expected) == 64

    print("invitation design fixtures: 4 samples and 1 fingerprint vector passed")


if __name__ == "__main__":
    main()
