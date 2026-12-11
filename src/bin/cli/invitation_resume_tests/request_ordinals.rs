//! Bind throttle events to the latest intercepted request, not a historical
//! connection/stream identifier. Quinn's stable_id is only lifetime-stable.

use std::collections::HashMap;

type RequestKey = (u64, u64);

#[derive(Default)]
pub(super) struct RequestOrdinals {
    active: HashMap<RequestKey, Option<usize>>,
    next_data: usize,
}

impl RequestOrdinals {
    /// Return the data request ordinal and whether this key was seen before.
    /// Non-data GETs must also replace old associations.
    pub(super) fn register(&mut self, key: RequestKey, is_data: bool) -> (Option<usize>, bool) {
        let ordinal = is_data.then(|| {
            let index = self.next_data;
            self.next_data += 1;
            index
        });
        let reused = self.active.insert(key, ordinal).is_some();
        (ordinal, reused)
    }

    pub(super) fn lookup(&self, key: RequestKey) -> Option<usize> {
        self.active.get(&key).copied().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recycled_connection_and_stream_use_new_data_ordinal() {
        let mut requests = RequestOrdinals::default();
        let key = (17, 4);
        assert_eq!(requests.register(key, true), (Some(0), false));
        assert_eq!(requests.lookup(key), Some(0));
        assert_eq!(requests.register(key, true), (Some(1), true));
        assert_eq!(requests.lookup(key), Some(1));
    }

    #[test]
    fn metadata_request_replaces_stale_data_association_without_consuming_ordinal() {
        let mut requests = RequestOrdinals::default();
        let key = (17, 4);
        let other = (18, 4);
        assert_eq!(requests.register(key, true), (Some(0), false));
        assert_eq!(requests.register(key, false), (None, true));
        assert_eq!(requests.lookup(key), None);
        assert_eq!(requests.lookup(other), None);
        assert_eq!(requests.register(other, true), (Some(1), false));
        assert_eq!(requests.lookup(other), Some(1));
        assert_eq!(requests.lookup(key), None);
    }

    #[test]
    fn distinct_live_request_keys_keep_independent_ordinals() {
        let mut requests = RequestOrdinals::default();
        let first = (17, 4);
        let second = (17, 8);
        assert_eq!(requests.register(first, true), (Some(0), false));
        assert_eq!(requests.register(second, true), (Some(1), false));
        assert_eq!(requests.lookup(first), Some(0));
        assert_eq!(requests.lookup(second), Some(1));
    }
}
