//! A13.1-A reference-contract acceptance; not a socket or trust test.

#[path = "../shared/discovery/announcement.rs"]
mod discovery_contract;

use discovery_contract::{Announcement, DiscoveryError, MAX_ANNOUNCEMENT_BYTES, MAX_TTL_MS};
use serde_json::{Value, json};

const FIXTURE: &[u8] = include_bytes!("fixtures/invitation_discovery_v1.json");
const EXPIRY: u64 = 1_790_000_000_000;
const NOW: u64 = EXPIRY - 1_000;

fn changed(field: &str, value: Value) -> Vec<u8> {
    let mut object: Value = serde_json::from_slice(FIXTURE).unwrap();
    object[field] = value;
    serde_json::to_vec(&object).unwrap()
}

fn rejects(bytes: &[u8], now_ms: u64, expected: DiscoveryError) {
    // Do not print received message fields or serde's raw error text.
    assert!(matches!(Announcement::decode(bytes, now_ms), Err(error) if error == expected));
}

#[test]
fn existing_fixture_round_trips_without_new_wire_fields() {
    let announcement = Announcement::decode(FIXTURE, NOW).unwrap();
    let bytes = announcement.encode(NOW).unwrap();
    assert!(bytes.len() <= MAX_ANNOUNCEMENT_BYTES);
    let expected: Value = serde_json::from_slice(FIXTURE).unwrap();
    let actual: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(expected == actual);
    assert!(Announcement::decode(&bytes, NOW).unwrap() == announcement);
}

#[test]
fn raw_datagram_limit_is_checked_before_json() {
    let mut padded = FIXTURE.to_vec();
    padded.resize(MAX_ANNOUNCEMENT_BYTES, b' ');
    assert!(Announcement::decode(&padded, NOW).is_ok());
    padded.push(b' ');
    rejects(&padded, NOW, DiscoveryError::TooLarge);
    rejects(
        &vec![0xff; MAX_ANNOUNCEMENT_BYTES + 1],
        NOW,
        DiscoveryError::TooLarge,
    );
}

#[test]
fn malformed_unknown_missing_and_duplicate_fields_are_rejected() {
    for bytes in [b"[]".as_slice(), b"{}", b"{", b"\xff", b"null"] {
        rejects(bytes, NOW, DiscoveryError::Malformed);
    }
    for field in [
        "ticket",
        "qr_secret",
        "short_code",
        "content_hash",
        "filename",
        "address",
        "private_key",
        "unexpected",
    ] {
        rejects(
            &changed(field, json!("synthetic")),
            NOW,
            DiscoveryError::Malformed,
        );
    }
    let object: Value = serde_json::from_slice(FIXTURE).unwrap();
    let positional = [
        "schema_version",
        "invitation_id",
        "expires_at_ms",
        "sender_label",
        "device_fingerprint",
        "protocol",
        "control_port",
    ]
    .map(|field| object[field].clone());
    rejects(
        &serde_json::to_vec(&positional).unwrap(),
        NOW,
        DiscoveryError::Malformed,
    );
    let mut concatenated = FIXTURE.to_vec();
    concatenated.extend_from_slice(FIXTURE);
    rejects(&concatenated, NOW, DiscoveryError::Malformed);
    let mut missing: Value = serde_json::from_slice(FIXTURE).unwrap();
    missing.as_object_mut().unwrap().remove("control_port");
    rejects(
        &serde_json::to_vec(&missing).unwrap(),
        NOW,
        DiscoveryError::Malformed,
    );
    let original = std::str::from_utf8(FIXTURE).unwrap();
    let duplicate = original.replacen(
        "\"schema_version\": 1",
        "\"schema_version\": 1, \"schema_version\": 1",
        1,
    );
    assert_ne!(original, duplicate);
    rejects(duplicate.as_bytes(), NOW, DiscoveryError::Malformed);
    for field in [
        "schema_version",
        "expires_at_ms",
        "control_port",
        "sender_label",
        "invitation_id",
        "device_fingerprint",
        "protocol",
    ] {
        rejects(&changed(field, Value::Null), NOW, DiscoveryError::Malformed);
    }
    for field in ["schema_version", "expires_at_ms", "control_port"] {
        for value in [json!("1"), json!(1.5), json!(-1), json!(true)] {
            rejects(&changed(field, value), NOW, DiscoveryError::Malformed);
        }
    }
}

#[test]
fn schema_protocol_id_and_fingerprint_are_exact() {
    rejects(
        &changed("schema_version", json!(2)),
        NOW,
        DiscoveryError::UnsupportedSchema,
    );
    rejects(
        &changed("protocol", json!("localsend")),
        NOW,
        DiscoveryError::UnsupportedProtocol,
    );
    for id in [
        "b8a6e2d4-3f6b-5d84-b7d8-2c7b9f5a1e30",
        "b8a6e2d4-3f6b-4d84-77d8-2c7b9f5a1e30",
        "B8A6E2D4-3F6B-4D84-B7D8-2C7B9F5A1E30",
        "b8a6e2d43f6b4d84b7d82c7b9f5a1e30",
        "b8a6e2d4-3f6b-4d84-b7d8-2c7b9f5a1e3g",
    ] {
        rejects(
            &changed("invitation_id", json!(id)),
            NOW,
            DiscoveryError::InvalidId,
        );
    }
    for pin in [
        "a".repeat(12),
        "a".repeat(63),
        "a".repeat(65),
        "A".repeat(64),
        "g".repeat(64),
    ] {
        rejects(
            &changed("device_fingerprint", json!(pin)),
            NOW,
            DiscoveryError::InvalidFingerprint,
        );
    }
    assert!(
        Announcement::decode(&changed("device_fingerprint", json!("a".repeat(64))), NOW).is_ok()
    );
}

#[test]
fn label_limit_counts_unicode_scalars_and_rejects_unsafe_controls() {
    for label in ["设备".repeat(16), "😀".repeat(32), "Office Mac".to_owned()] {
        assert!(Announcement::decode(&changed("sender_label", json!(label)), NOW).is_ok());
    }
    for label in [
        "".to_owned(),
        "  ".to_owned(),
        "设".repeat(33),
        "a\nb".to_owned(),
        "a\u{001b}b".to_owned(),
        "a\u{202e}b".to_owned(),
        "a\u{2066}b".to_owned(),
        "a\u{2028}b".to_owned(),
    ] {
        rejects(
            &changed("sender_label", json!(label)),
            NOW,
            DiscoveryError::InvalidLabel,
        );
    }
}

#[test]
fn advertised_port_is_nonzero_and_within_u16() {
    rejects(
        &changed("control_port", json!(0)),
        NOW,
        DiscoveryError::InvalidPort,
    );
    rejects(
        &changed("control_port", json!(65536)),
        NOW,
        DiscoveryError::Malformed,
    );
    for port in [1, 65535] {
        assert!(Announcement::decode(&changed("control_port", json!(port)), NOW).is_ok());
    }
}

#[test]
fn expiry_uses_explicit_time_and_bounded_remaining_lifetime() {
    for now in [EXPIRY, EXPIRY + 1, u64::MAX] {
        rejects(FIXTURE, now, DiscoveryError::Expired);
    }
    rejects(
        &changed("expires_at_ms", json!(0)),
        NOW,
        DiscoveryError::Expired,
    );
    assert!(Announcement::decode(FIXTURE, EXPIRY - MAX_TTL_MS).is_ok());
    rejects(
        FIXTURE,
        EXPIRY - MAX_TTL_MS - 1,
        DiscoveryError::InvalidExpiry,
    );
    rejects(
        &changed("expires_at_ms", json!(u64::MAX)),
        NOW,
        DiscoveryError::InvalidExpiry,
    );
    let announcement = Announcement::decode(FIXTURE, NOW).unwrap();
    assert!(matches!(
        announcement.encode(EXPIRY),
        Err(DiscoveryError::Expired)
    ));
}

#[test]
fn explicit_public_fields_use_the_same_validation() {
    let decoded = Announcement::decode(FIXTURE, NOW).unwrap();
    let explicit = Announcement::new(
        decoded.invitation_id().to_owned(),
        decoded.expires_at_ms(),
        decoded.sender_label().to_owned(),
        decoded.device_fingerprint().to_owned(),
        decoded.control_port(),
        NOW,
    )
    .unwrap();
    assert!(decoded == explicit);
    assert!(matches!(
        Announcement::new(
            decoded.invitation_id().to_owned(),
            decoded.expires_at_ms(),
            decoded.sender_label().to_owned(),
            decoded.device_fingerprint().to_owned(),
            0,
            NOW,
        ),
        Err(DiscoveryError::InvalidPort)
    ));
}
