#!/usr/bin/env python3
"""Independent fixed vectors for the production bootstrap profile candidate."""

from hashlib import sha256
from struct import pack

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat


OFFER_DOMAIN = b"sendmer/invitation-offer/v1\0"
FINGERPRINT_DOMAIN = b"sendmer/invitation-fingerprint/v1"
CONTEXT_DOMAIN = b"sendmer/invitation-context/v1\0"
PROOF_DOMAIN = b"sendmer/invitation-identity-proof/v1\0"
DIRECTORY_RESUME_V1_DOMAIN = b"sendmer/invitation-directory-resume/v1\0"
CAPABILITY_V2_DOMAIN = b"sendmer/invitation-directory-resume-capability/v2\0"
NEGOTIATED_V2_DOMAIN = b"sendmer/invitation-directory-resume-negotiated/v2\0"

OFFER_PROFILE = bytes.fromhex("0004000101")
INVITATION_ID = bytes.fromhex("000102030405460788090a0b0c0d0e0f")
ATTEMPT_ID = bytes.fromhex("101112131415461798191a1b1c1d1e1f")
EXPIRES_AT_MS = 0x0102030405060708
CONTROL_PORT = 0xD02E
SENDER_SEED = bytes([0x22]) * 32
RECEIVER_SEED = bytes([0x11]) * 32
SHORT_CODE_PROFILE = bytes.fromhex(
    "0001000106"
    "addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e"
)

MAGIC = b"SMI5"
ENVELOPE_MIN_BYTES = 29
ENVELOPE_MAX_BYTES = 4124

# Fixed 9-byte SMI5 headers. Kind values 9..12 remain reserved for the
# existing single-file SMI3 protocol and are not assigned in this profile.
EXPECTED_HEADERS = {
    (1, 129): bytes.fromhex("534d49350100000081"),
    (2, 129): bytes.fromhex("534d49350200000081"),
    (3, 32): bytes.fromhex("534d49350300000020"),
    (4, 32): bytes.fromhex("534d49350400000020"),
    (5, 64): bytes.fromhex("534d49350500000040"),
    (6, ENVELOPE_MIN_BYTES): bytes.fromhex("534d4935060000001d"),
    (6, ENVELOPE_MAX_BYTES): bytes.fromhex("534d4935060000101c"),
    (7, 65): bytes.fromhex("534d49350700000041"),
    (8, 65): bytes.fromhex("534d49350800000041"),
    (13, 128): bytes.fromhex("534d49350d00000080"),
    (14, 80): bytes.fromhex("534d49350e00000050"),
    (15, 127): bytes.fromhex("534d49350f0000007f"),
    (16, 67): bytes.fromhex("534d49351000000043"),
    (17, 67): bytes.fromhex("534d49351100000043"),
    (18, 64): bytes.fromhex("534d49351200000040"),
    (19, 64): bytes.fromhex("534d49351300000040"),
    (20, 64): bytes.fromhex("534d49351400000040"),
}

EXPECTED_SENDER_ID = bytes.fromhex(
    "a09aa5f47a6759802ff955f8dc2d2a14"
    "a5c99d23be97f864127ff9383455a4f0"
)
EXPECTED_RECEIVER_ID = bytes.fromhex(
    "d04ab232742bb4ab3a1368bd4615e4e6"
    "d0224ab71a016baf8520a332c9778737"
)
EXPECTED_OFFER = bytes.fromhex(
    "73656e646d65722f696e7669746174696f6e2d6f666665722f763100"
    "0004000101000102030405460788090a0b0c0d0e0f"
    "0102030405060708"
    "a09aa5f47a6759802ff955f8dc2d2a14a5c99d23be97f864127ff9383455a4f0"
    "d02e"
    "0001000106addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e"
)
EXPECTED_OFFER_DIGEST = bytes.fromhex(
    "4300e31133a78c80ae625d685a9c6cc20239bb673bc4b9b7f6c394971af5ba9d"
)
EXPECTED_FINGERPRINT = bytes.fromhex(
    "fde725a1ca7deaf918edab2db0f1f9b26f017687f877e7daf13908dc68eb783c"
)
EXPECTED_CONTEXT = bytes.fromhex(
    "73656e646d65722f696e7669746174696f6e2d636f6e746578742f763100"
    "0001000101"
    "000102030405460788090a0b0c0d0e0f"
    "101112131415461798191a1b1c1d1e1f"
    "0102030405060708"
    "d04ab232742bb4ab3a1368bd4615e4e6d0224ab71a016baf8520a332c9778737"
    "a09aa5f47a6759802ff955f8dc2d2a14a5c99d23be97f864127ff9383455a4f0"
    "4300e31133a78c80ae625d685a9c6cc20239bb673bc4b9b7f6c394971af5ba9d"
)
EXPECTED_CONTEXT_DIGEST = bytes.fromhex(
    "72f5b693973c79869703c6209a3b31843f9163c43702523ac29fe3386727f556"
)
EXPECTED_RESUME_REQUEST_V1_DIGEST = bytes.fromhex(
    "b0c1fafe04a94c99907134637ce6b3c411097150f83df95f2d7ff8c29ccd7a82"
)
EXPECTED_CAPABILITY_V2_OFFER_MESSAGE_DIGEST = bytes.fromhex(
    "78c196811da2bc5d5a838819a38468c89d286445f0ee59d74b0ed88d48dd8b35"
)
EXPECTED_CAPABILITY_V2_OFFER_RECORD = bytes.fromhex(
    "000101bae6ccbbb332744387ffc891986eaeea03e4f70eadf1d624cb4b329b963ce1f8c95886722df746184b710f3e681f7e683f714f2e4117d5232668013d6c3d1305"
)
EXPECTED_CAPABILITY_V2_REPLY_MESSAGE_DIGEST = bytes.fromhex(
    "976dfbc39f8a13dc526c966843c5ecd9a2df99f1faefd40bc83b8c5b16e7dd00"
)
EXPECTED_CAPABILITY_V2_REPLY_RECORD = bytes.fromhex(
    "0001011d5e2bd38d64613c6ef63db5d2916a71326548c47be339c3fd92e7dc2e6805b0ba3dd048947a173cd11ea24e6ef8a7f94d333cbf6306049b1adb9ee2752caa0e"
)
EXPECTED_NEGOTIATED_V2_REQUEST_MESSAGE_DIGEST = bytes.fromhex(
    "678bd9b4837da652ce445ec44b7b5bc27cd85779bd3d33a0ad35202a5f9036f5"
)
EXPECTED_NEGOTIATED_V2_REQUEST_SIGNATURE = bytes.fromhex(
    "79ab7b9ee5a1086eb0089142ed6e9275ce357eadbcf5ef4e2b76219735942165"
    "4f75389f97e05f97d927e42f5fa0237d71ae62b6f5b83a4fe386dafe77dcd203"
)
EXPECTED_NEGOTIATED_V2_GRANT_MESSAGE_DIGEST = bytes.fromhex(
    "d5c4c8adc63d2d4de55c60c57002f747746a3a959bb49f0fed8c682316d249dc"
)
EXPECTED_NEGOTIATED_V2_GRANT_SIGNATURE = bytes.fromhex(
    "998ee20796ef7679454f38bef2f439336e78ccfe415a3aff82ad5d6eaa61be9c"
    "6e89f79e95c4f53179f085f5ea4f8e1ed75ff7dec92ecda1552eb64f905f2d02"
)


def public_key(seed: bytes) -> bytes:
    private_key = Ed25519PrivateKey.from_private_bytes(seed)
    return private_key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)


def offer_bytes(sender_id: bytes) -> bytes:
    return b"".join(
        (
            OFFER_DOMAIN,
            OFFER_PROFILE,
            INVITATION_ID,
            pack(">Q", EXPIRES_AT_MS),
            sender_id,
            pack(">H", CONTROL_PORT),
            SHORT_CODE_PROFILE,
        )
    )


def context_bytes(receiver_id: bytes, sender_id: bytes, offer_digest: bytes) -> bytes:
    return b"".join(
        (
            CONTEXT_DOMAIN,
            pack(">HHB", 1, 1, 1),
            INVITATION_ID,
            ATTEMPT_ID,
            pack(">Q", EXPIRES_AT_MS),
            receiver_id,
            sender_id,
            offer_digest,
        )
    )


def frame_header(kind: int, body_len: int) -> bytes:
    return MAGIC + bytes([kind]) + pack(">I", body_len)


def directory_resume_v1_request_message(
    context: bytes, sender_key, receiver_key
) -> bytes:
    assert len(context) == 171
    summary = (
        bytes([1, 1, 2])
        + pack(">QQQQ", 3, 2, 12345, 512)
        + bytes([6]) * 32
        + bytes([7]) * 32
    )
    transcript = bytes([8]) * 65 + bytes([9]) * 65 + bytes([10]) * 32 + bytes([11]) * 32
    approval_parts = context + transcript + sha256(summary).digest() + b"\x01"
    sender_approval = b"\x01" + sender_key.sign(
        PROOF_DOMAIN + b"\x04" + approval_parts
    )
    receiver_approval = b"\x01" + receiver_key.sign(
        PROOF_DOMAIN + b"\x05" + approval_parts + sender_approval
    )
    binding = (
        context
        + summary
        + sender_approval
        + receiver_approval
        + sha256(bytes([12]) * 64).digest()
        + b"\x01"
    )
    return DIRECTORY_RESUME_V1_DOMAIN + b"\x01" + binding


def main() -> None:
    sender_key = Ed25519PrivateKey.from_private_bytes(SENDER_SEED)
    receiver_key = Ed25519PrivateKey.from_private_bytes(RECEIVER_SEED)
    sender_id = public_key(SENDER_SEED)
    receiver_id = public_key(RECEIVER_SEED)
    offer = offer_bytes(sender_id)
    offer_digest = sha256(offer).digest()
    fingerprint = sha256(FINGERPRINT_DOMAIN + INVITATION_ID + sender_id).digest()
    context = context_bytes(receiver_id, sender_id, offer_digest)
    context_digest = sha256(context).digest()

    assert sender_id == EXPECTED_SENDER_ID
    assert receiver_id == EXPECTED_RECEIVER_ID
    assert len(offer) == 128
    assert offer == EXPECTED_OFFER
    assert offer_digest == EXPECTED_OFFER_DIGEST
    assert fingerprint == EXPECTED_FINGERPRINT
    assert len(context) == 171
    assert context == EXPECTED_CONTEXT
    assert context_digest == EXPECTED_CONTEXT_DIGEST

    for (kind, body_len), expected_header in EXPECTED_HEADERS.items():
        actual_header = frame_header(kind, body_len)
        assert actual_header == expected_header, (kind, body_len, actual_header.hex())
    assert not any(9 <= kind <= 12 for kind, _ in EXPECTED_HEADERS)

    resume_request_v1 = directory_resume_v1_request_message(
        context, sender_key, receiver_key
    )
    assert len(resume_request_v1) == 473

    record_header = pack(">HB", 1, 1)
    capability_offer_message = (
        CAPABILITY_V2_DOMAIN
        + b"\x01"
        + OFFER_PROFILE
        + resume_request_v1
        + record_header
    )
    capability_offer_record = record_header + sender_key.sign(capability_offer_message)
    capability_reply_message = (
        CAPABILITY_V2_DOMAIN
        + b"\x02"
        + OFFER_PROFILE
        + resume_request_v1
        + record_header
        + capability_offer_record
    )
    capability_reply_record = record_header + receiver_key.sign(capability_reply_message)

    negotiated_common = (
        OFFER_PROFILE
        + resume_request_v1
        + capability_offer_record
        + capability_reply_record
    )
    negotiated_request_message = NEGOTIATED_V2_DOMAIN + b"\x01" + negotiated_common
    negotiated_request_signature = receiver_key.sign(negotiated_request_message)
    negotiated_grant_message = (
        NEGOTIATED_V2_DOMAIN
        + b"\x02"
        + negotiated_common
        + negotiated_request_signature
    )
    negotiated_grant_signature = sender_key.sign(negotiated_grant_message)

    assert len(capability_offer_message) == 532
    assert len(capability_reply_message) == 599
    assert len(capability_offer_record) == 67
    assert len(capability_reply_record) == 67
    assert len(negotiated_request_message) == 663
    assert len(negotiated_grant_message) == 727
    assert sha256(resume_request_v1).digest() == EXPECTED_RESUME_REQUEST_V1_DIGEST
    assert (
        sha256(capability_offer_message).digest()
        == EXPECTED_CAPABILITY_V2_OFFER_MESSAGE_DIGEST
    )
    assert capability_offer_record == EXPECTED_CAPABILITY_V2_OFFER_RECORD
    assert (
        sha256(capability_reply_message).digest()
        == EXPECTED_CAPABILITY_V2_REPLY_MESSAGE_DIGEST
    )
    assert capability_reply_record == EXPECTED_CAPABILITY_V2_REPLY_RECORD
    assert (
        sha256(negotiated_request_message).digest()
        == EXPECTED_NEGOTIATED_V2_REQUEST_MESSAGE_DIGEST
    )
    assert negotiated_request_signature == EXPECTED_NEGOTIATED_V2_REQUEST_SIGNATURE
    assert (
        sha256(negotiated_grant_message).digest()
        == EXPECTED_NEGOTIATED_V2_GRANT_MESSAGE_DIGEST
    )
    assert negotiated_grant_signature == EXPECTED_NEGOTIATED_V2_GRANT_SIGNATURE
    sender_key.public_key().verify(capability_offer_record[3:], capability_offer_message)
    receiver_key.public_key().verify(capability_reply_record[3:], capability_reply_message)
    receiver_key.public_key().verify(
        negotiated_request_signature, negotiated_request_message
    )
    sender_key.public_key().verify(negotiated_grant_signature, negotiated_grant_message)

    print(f"production Offer bytes ({len(offer)}): {offer.hex()}")
    print(f"production Offer SHA-256: {offer_digest.hex()}")
    print(f"v1 fingerprint: {fingerprint.hex()}")
    print(f"Context bytes ({len(context)}): {context.hex()}")
    print(f"Context SHA-256: {context_digest.hex()}")
    print(f"SMI5 fixed frame headers: {len(EXPECTED_HEADERS)}/{len(EXPECTED_HEADERS)} match")
    print(f"directory resume v1 request transcript SHA-256: {sha256(resume_request_v1).hexdigest()}")
    print(f"capability v2 offer message SHA-256: {sha256(capability_offer_message).hexdigest()}")
    print(f"capability v2 offer record: {capability_offer_record.hex()}")
    print(f"capability v2 reply message SHA-256: {sha256(capability_reply_message).hexdigest()}")
    print(f"capability v2 reply record: {capability_reply_record.hex()}")
    print(f"negotiated v2 request message SHA-256: {sha256(negotiated_request_message).hexdigest()}")
    print(f"negotiated v2 request signature: {negotiated_request_signature.hex()}")
    print(f"negotiated v2 grant message SHA-256: {sha256(negotiated_grant_message).hexdigest()}")
    print(f"negotiated v2 grant signature: {negotiated_grant_signature.hex()}")


if __name__ == "__main__":
    main()
