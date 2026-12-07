//! 验证 E13.1 设计样例的字段绑定、脱敏边界和长度限制。

use serde_json::Value;

const DISCOVERY: &str = include_str!("fixtures/invitation_discovery_v1.json");
const QR: &str = include_str!("fixtures/invitation_qr_v1.json");
const TICKET_PAYLOAD: &str = include_str!("fixtures/invitation_ticket_payload_v1.json");

fn fixture(source: &str) -> Value {
    serde_json::from_str(source).expect("invitation fixture must be valid JSON")
}

fn string<'a>(value: &'a Value, field: &str) -> &'a str {
    value
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("invitation field {field} must be a string"))
}

fn compact_size(value: &Value) -> usize {
    serde_json::to_vec(value)
        .expect("invitation fixture must serialize")
        .len()
}

fn assert_common_fields(value: &Value) {
    assert_eq!(value["schema_version"], 1);
    let invitation_id = string(value, "invitation_id");
    assert_eq!(invitation_id.len(), 36);
    assert_eq!(invitation_id.as_bytes()[14], b'4');
    assert!(string(value, "sender_label").len() <= 32);
    assert_eq!(string(value, "device_fingerprint").len(), 64);
    assert!(
        string(value, "device_fingerprint")
            .bytes()
            .all(|byte| { byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte) })
    );
}

#[test]
fn invitation_fixtures_enforce_redaction_and_size_limits() {
    let discovery = fixture(DISCOVERY);
    let qr = fixture(QR);
    let ticket_payload = fixture(TICKET_PAYLOAD);

    assert_common_fields(&discovery);
    assert_common_fields(&qr);
    assert!(compact_size(&discovery) <= 2048);
    assert!(compact_size(&qr) <= 8192);
    assert!(discovery.get("ticket").is_none());
    assert!(discovery.get("qr_secret").is_none());
    assert!(qr.get("ticket").is_none());
    assert_eq!(string(&qr, "secret_mode"), "qr");
    assert!(!string(&qr, "qr_secret").is_empty());
    assert!(string(&qr, "pake_offer").len() <= 4096);
    assert!(qr["control_endpoints"].as_array().unwrap().len() <= 4);

    assert_eq!(ticket_payload["schema_version"], 1);
    assert_eq!(
        string(&ticket_payload, "invitation_id"),
        string(&discovery, "invitation_id")
    );
    assert!(matches!(
        string(&ticket_payload, "root_kind"),
        "file" | "directory"
    ));
    assert!(ticket_payload["file_count"].as_u64().unwrap() > 0);
    assert!(ticket_payload["total_size_bytes"].as_u64().is_some());
    assert_eq!(string(&ticket_payload, "content_hash").len(), 64);
    assert!(!string(&ticket_payload, "ticket").is_empty());
}
