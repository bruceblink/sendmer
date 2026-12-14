#!/usr/bin/env python3
"""Independent deterministic directory-resume vectors; optional cryptography package.

These are synthetic test keys, not live credentials. No Rust code is imported.
"""
from hashlib import sha256
from struct import pack

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat


def public(key):
    return key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)


def main():
    receiver = Ed25519PrivateKey.from_private_bytes(bytes([0x11]) * 32)
    sender = Ed25519PrivateKey.from_private_bytes(bytes([0x22]) * 32)
    context = (
        b"sendmer/invitation-context/v1\0"
        + pack(">HHB", 1, 1, 1)
        + bytes([1]) * 16
        + bytes([2]) * 16
        + pack(">Q", 123456789)
        + public(receiver)
        + public(sender)
        + bytes([5]) * 32
    )
    summary = (
        bytes([1, 1, 2])
        + pack(">QQQQ", 3, 2, 12345, 512)
        + bytes([6]) * 32
        + bytes([7]) * 32
    )
    transcript = bytes([8]) * 65 + bytes([9]) * 65 + bytes([10]) * 32 + bytes([11]) * 32
    approval_parts = context + transcript + sha256(summary).digest() + bytes([1])
    proof_domain = b"sendmer/invitation-identity-proof/v1\0"
    sender_approval = bytes([1]) + sender.sign(proof_domain + bytes([4]) + approval_parts)
    receiver_approval = bytes([1]) + receiver.sign(
        proof_domain + bytes([5]) + approval_parts + sender_approval
    )
    domain = b"sendmer/invitation-directory-resume/v1\0"
    binding = (
        context + summary + sender_approval + receiver_approval
        + sha256(bytes([12]) * 64).digest() + bytes([1])
    )
    request_message = domain + bytes([1]) + binding
    request = receiver.sign(request_message)
    grant_message = domain + bytes([2]) + binding + request
    grant = sender.sign(grant_message)
    assert (len(context), len(summary), len(request_message), len(grant_message)) == (171, 99, 473, 537)
    receiver.public_key().verify(request, request_message)
    sender.public_key().verify(grant, grant_message)
    expected = (
        "39c885e2583fe268f5c320c399ef1b49f97590172450d55f3632ad31b28e16cc",
        "6e3eb167ce337300b344daae571642d2c6e9ef3c92cef8dc68d2caa8c4a974f3",
        "f2783c355b1077b43f219d909bb29a5f5ef67e2bada484653b9c28c24f2368f31"
        "f598ddb2d53fc11d788432476b67b318ef4f37bdbadfd8a9bbaea7e95d2e808",
        "13aeeb571465c9bae6f8ddeb3ce817bbe3c0b9b6d840f08c3e6249a8627c858c5"
        "c2711d37b74e14a7890dbc3e0a477fa9407960ef461d8719a2001b2df073f05",
    )
    actual = (
        sha256(request_message).hexdigest(),
        sha256(grant_message).hexdigest(),
        request.hex(),
        grant.hex(),
    )
    assert actual == expected, actual
    print("directory resume vectors: 4/4 match; strict Rust verification tested separately")


if __name__ == "__main__":
    main()
