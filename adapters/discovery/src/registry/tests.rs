use super::*;
use crate::Announcement;
use std::net::Ipv4Addr;

const WALL: u64 = 10_000;
const SOURCE: Ipv4Addr = Ipv4Addr::new(10, 0, 0, 1);

fn sample(index: u32, expiry: u64, now: u64) -> Candidate {
    Candidate {
        source: SOURCE,
        announcement: Announcement::new(
            format!("{index:08x}-3f6b-4d84-b7d8-2c7b9f5a1e30"),
            expiry,
            "Fixture".into(),
            "a".repeat(64),
            53318,
            now,
        )
        .unwrap(),
    }
}

#[test]
fn duplicate_does_not_extend_monotonic_expiry_or_revive_retired_id() {
    let now = Instant::now();
    let mut registry = Registry::default();
    assert_eq!(
        registry.observe(sample(1, WALL + 100, WALL), now, WALL),
        RegistryUpdate::Added
    );
    assert_eq!(
        registry.observe(
            sample(1, WALL + 100, WALL),
            now + Duration::from_millis(99),
            WALL
        ),
        RegistryUpdate::Duplicate
    );
    assert_eq!(registry.active().count(), 1);
    assert_eq!(
        registry.observe(
            sample(1, WALL + 200, WALL),
            now + Duration::from_millis(100),
            WALL
        ),
        RegistryUpdate::Retired
    );
    assert_eq!(registry.active().count(), 0);
    assert_eq!(
        registry.observe(
            sample(1, WALL + 300, WALL - 1),
            now + Duration::from_millis(101),
            WALL - 1
        ),
        RegistryUpdate::Retired
    );
}

#[test]
fn changed_source_fingerprint_label_port_or_deadline_cannot_replace_first() {
    let now = Instant::now();
    let mut registry = Registry::default();
    let expiry = WALL + 1000;
    assert_eq!(
        registry.observe(sample(1, expiry, WALL), now, WALL),
        RegistryUpdate::Added
    );
    let mut changed = sample(1, expiry, WALL);
    changed.source = Ipv4Addr::new(10, 0, 0, 2);
    assert_eq!(
        registry.observe(changed, now, WALL),
        RegistryUpdate::Conflict
    );
    for (pin, label, port, expires) in [
        ("b".repeat(64), "Fixture", 53318, expiry),
        ("a".repeat(64), "Other", 53318, expiry),
        ("a".repeat(64), "Fixture", 53319, expiry),
        ("a".repeat(64), "Fixture", 53318, expiry + 1),
    ] {
        let mut changed = sample(1, expiry, WALL);
        changed.announcement = Announcement::new(
            changed.announcement.invitation_id().to_owned(),
            expires,
            label.into(),
            pin,
            port,
            WALL,
        )
        .unwrap();
        assert_eq!(
            registry.observe(changed, now, WALL),
            RegistryUpdate::Conflict
        );
    }
    let first = registry.active().next().unwrap();
    assert_eq!(first.source, SOURCE);
    assert!(first.announcement == sample(1, expiry, WALL).announcement);
    assert_eq!(registry.records.len(), 1);
}

#[test]
fn active_and_retired_ids_share_one_fixed_capacity_without_eviction() {
    let now = Instant::now();
    let mut registry = Registry::default();
    for index in 0..MAX_SESSION_INVITATIONS as u32 {
        assert_eq!(
            registry.observe(sample(index, WALL + 100, WALL), now, WALL),
            RegistryUpdate::Added
        );
    }
    assert_eq!(registry.active().count(), MAX_SESSION_INVITATIONS);
    assert_eq!(
        registry.observe(sample(99, WALL + 100, WALL), now, WALL),
        RegistryUpdate::Capacity
    );
    assert_eq!(
        registry.observe(sample(0, WALL + 100, WALL), now, WALL),
        RegistryUpdate::Duplicate
    );
    registry.expire(now + Duration::from_millis(100), WALL);
    assert_eq!(registry.active().count(), 0);
    assert_eq!(registry.records.len(), MAX_SESSION_INVITATIONS);
    assert_eq!(
        registry.observe(
            sample(99, WALL + 1000, WALL),
            now + Duration::from_millis(100),
            WALL
        ),
        RegistryUpdate::Capacity
    );
    assert_eq!(
        registry.observe(
            sample(0, WALL + 1000, WALL),
            now + Duration::from_millis(100),
            WALL
        ),
        RegistryUpdate::Retired
    );
}

#[test]
fn forward_wall_jump_retires_and_backward_wall_cannot_revive() {
    let now = Instant::now();
    let mut registry = Registry::default();
    assert_eq!(
        registry.observe(sample(1, WALL + 100, WALL), now, WALL),
        RegistryUpdate::Added
    );
    registry.expire(now + Duration::from_millis(1), WALL + 100);
    assert_eq!(registry.active().count(), 0);
    assert_eq!(
        registry.observe(
            sample(1, WALL + 1000, WALL),
            now + Duration::from_millis(2),
            WALL
        ),
        RegistryUpdate::Retired
    );
    assert_eq!(
        registry.observe(
            sample(2, WALL + 99, WALL),
            now + Duration::from_millis(2),
            WALL
        ),
        RegistryUpdate::InvalidExpiry
    );
    assert_eq!(registry.records.len(), 1);
}

#[test]
fn first_seen_deadline_uses_remaining_lifetime_at_observation() {
    let now = Instant::now();
    let mut registry = Registry::default();
    let candidate = sample(1, WALL + 1000, WALL);
    assert_eq!(
        registry.observe(candidate, now, WALL + 900),
        RegistryUpdate::Added
    );
    registry.expire(now + Duration::from_millis(99), WALL + 900);
    assert_eq!(registry.active().count(), 1);
    registry.expire(now + Duration::from_millis(100), WALL + 900);
    assert_eq!(registry.active().count(), 0);
}
