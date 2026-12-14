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
    capability_domain = b"sendmer/invitation-directory-resume-capability/v1\0"
    header = pack(">HB", 1, 1)
    offer_message = capability_domain + bytes([1]) + request_message + header
    offer = header + sender.sign(offer_message)
    reply_message = capability_domain + bytes([2]) + request_message + header + offer
    reply = header + receiver.sign(reply_message)
    assert (len(offer_message), len(reply_message), len(offer), len(reply)) == (527, 594, 67, 67)
    sender.public_key().verify(offer[3:], offer_message)
    receiver.public_key().verify(reply[3:], reply_message)
    capability_expected = (
        "ae1f4fe3ae9557f058e88214a5c552d54ee66770f5d83a095143cc2e3437022b",
        "bea4f298a179d8babe13242a3cdc4e271eafa96066b9dd239229d28cb2d13812",
        "000101295874de195ebd85a9c4429d62f3b7ae8189b0a9acfbe6622f708b06ec05c9"
        "f19050db4547c0246cb7286cba6b9b0edf3a5e678636230d9c76a3dd603b903d0d",
        "000101d84a3550ad97cd553795cf343bfe00e67c47bf5046ac652635496e34653c7"
        "134f8036be1c91c018404941cef65b85e7ff1f8b4877cd3e8ceb15a39c7db1e0408",
    )
    capability_actual = (
        sha256(offer_message).hexdigest(), sha256(reply_message).hexdigest(),
        offer.hex(), reply.hex(),
    )
    assert capability_actual == capability_expected, capability_actual
    print("directory capability vectors: 4/4 match; no wire profile allocated")
    negotiated_domain = b"sendmer/invitation-directory-resume-negotiated/v1\0"
    bootstrap_profile = bytes([0, 3, 0, 1, 1])
    common = bootstrap_profile + request_message + offer + reply
    negotiated_request_message = negotiated_domain + bytes([1]) + common
    negotiated_request = receiver.sign(negotiated_request_message)
    negotiated_grant_message = negotiated_domain + bytes([2]) + common + negotiated_request
    negotiated_grant = sender.sign(negotiated_grant_message)
    receiver.public_key().verify(negotiated_request, negotiated_request_message)
    sender.public_key().verify(negotiated_grant, negotiated_grant_message)
    assert (len(negotiated_request_message), len(negotiated_grant_message)) == (663, 727)
    negotiated_expected = (
        "9de03fbadf31efa03573a6a12d39c117f8f5b10b1174e35fdeec425c7e78bd03",
        "60044917a3c79b3470a45e7d4d6ebb4cc0a3c6bb8a94a96ebf7b6f0cf96b17c6",
        "b3aa6f7aa8d38a201e06f1f8e765af9ac3d5571ea2e4386b8ee9aa817848569f"
        "055beca4311ba763f88280d314229e9c5d132bf4f40c2c815746277cff308701",
        "83a51e495ca0093dd7f99a354457526ae59e83987fd9f90b453e9f9c76fc39f1e"
        "aa3468d8e69d42ad60d298acb1d68f6143c01a72e9c9069055a3864f188390b",
    )
    negotiated_actual = (
        sha256(negotiated_request_message).hexdigest(),
        sha256(negotiated_grant_message).hexdigest(),
        negotiated_request.hex(),
        negotiated_grant.hex(),
    )
    assert negotiated_actual == negotiated_expected, negotiated_actual
    print("directory negotiated resume vectors: 4/4 match; test-only purpose")


if __name__ == "__main__":
    main()
