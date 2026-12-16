//! Test-only binding of actual provider throttle messages to current GETs.
//! Connection/stream identifiers can be recycled across connections.
use std::collections::HashMap;

type RequestKey = (u64, u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Probe {
    First,
    Resume,
}

#[derive(Default)]
pub(super) struct RequestProbes {
    current: HashMap<RequestKey, Probe>,
}

impl RequestProbes {
    pub(super) fn register(
        &mut self,
        key: RequestKey,
        first_data: bool,
        matches_missing: bool,
    ) -> Option<Probe> {
        assert!(!(first_data && matches_missing));
        let probe = if first_data {
            Some(Probe::First)
        } else if matches_missing {
            Some(Probe::Resume)
        } else {
            None
        };
        if let Some(probe) = probe {
            let _ = self.current.insert(key, probe);
        } else {
            // A later metadata GET must not inherit a stale data gate.
            let _ = self.current.remove(&key);
        }
        probe
    }

    pub(super) fn lookup(&self, key: RequestKey) -> Option<Probe> {
        self.current.get(&key).copied()
    }

    pub(super) fn release_connection(&mut self, connection: u64) {
        self.current.retain(|key, _| key.0 != connection);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_on_reused_key_clears_previous_data_gate() {
        let mut probes = RequestProbes::default();
        let key = (17, 4);
        assert_eq!(probes.register(key, true, false), Some(Probe::First));
        assert_eq!(probes.lookup(key), Some(Probe::First));
        assert_eq!(probes.register(key, false, false), None);
        assert_eq!(probes.lookup(key), None);
        assert_eq!(probes.register(key, false, true), Some(Probe::Resume));
        assert_eq!(probes.lookup(key), Some(Probe::Resume));
    }

    #[test]
    fn resume_gate_depends_on_independent_missing_match_not_request_position() {
        let mut probes = RequestProbes::default();
        for stream in [4, 8, 12, 16, 20, 24, 28, 32] {
            assert_eq!(probes.register((5, stream), false, false), None);
        }
        assert_eq!(probes.lookup((5, 32)), None);
        assert_eq!(probes.register((5, 36), false, true), Some(Probe::Resume));
        assert_eq!(probes.lookup((5, 36)), Some(Probe::Resume));
    }

    #[test]
    fn closing_connection_removes_only_its_request_gates() {
        let mut probes = RequestProbes::default();
        assert_eq!(probes.register((5, 4), true, false), Some(Probe::First));
        assert_eq!(probes.register((6, 4), false, true), Some(Probe::Resume));
        probes.release_connection(5);
        assert_eq!(probes.lookup((5, 4)), None);
        assert_eq!(probes.lookup((6, 4)), Some(Probe::Resume));
        probes.release_connection(6);
        assert_eq!(probes.lookup((6, 4)), None);
    }
}
