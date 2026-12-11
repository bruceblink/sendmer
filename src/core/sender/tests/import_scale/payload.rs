//! Deterministic file content with an explicit deduplication contract.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pattern {
    Repeated,
    Unique,
}

impl Pattern {
    pub(super) fn parse(value: &str) -> Option<Self> {
        match value {
            "repeated-v1" => Some(Self::Repeated),
            "unique-v1" => Some(Self::Unique),
            _ => None,
        }
    }

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Repeated => "repeated-v1",
            Self::Unique => "unique-v1",
        }
    }

    pub(super) fn fill(self, index: u64, bytes: usize) -> Vec<u8> {
        assert!(bytes >= 8, "payload needs an eight-byte ordinal prefix");
        let mut payload = vec![0x5a; bytes];
        if self == Self::Unique {
            payload[..8].copy_from_slice(&index.to_le_bytes());
        }
        payload
    }
}

#[test]
fn independent_payloads_have_equal_lengths_and_distinct_ordinals() {
    let pattern = Pattern::parse("unique-v1").unwrap();
    assert_eq!(pattern.name(), "unique-v1");
    let mut values = std::collections::BTreeSet::new();
    for index in 0..100_000 {
        let payload = pattern.fill(index, 8);
        assert_eq!(payload.len(), 8);
        assert!(values.insert(payload));
    }
    assert_eq!(values.len(), 100_000);
}

#[test]
fn repeated_payloads_have_identical_contents() {
    let pattern = Pattern::parse("repeated-v1").unwrap();
    assert_eq!(pattern.name(), "repeated-v1");
    assert_eq!(pattern.fill(0, 32), pattern.fill(99_999, 32));
    assert_eq!(pattern.fill(0, 32), vec![0x5a; 32]);
    assert!(Pattern::parse("unknown").is_none());
}
