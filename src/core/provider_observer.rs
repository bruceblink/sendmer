//! Test-only observation of provider requests after Wire decoding.
//!
//! The observer is disabled in default builds. It records data only and cannot
//! accept, reject, delay, or mutate a provider request.

use iroh_blobs::protocol::GetRequest;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderRequestObservation {
    pub connection_id: u64,
    pub request_id: u64,
    pub request: GetRequest,
}

#[derive(Debug, Clone, Default)]
pub struct ProviderRequestObserver {
    records: Arc<Mutex<Vec<ProviderRequestObservation>>>,
}

impl ProviderRequestObserver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> Vec<ProviderRequestObservation> {
        self.records.lock().expect("provider observer lock").clone()
    }

    pub(crate) fn record(&self, observation: ProviderRequestObservation) {
        self.records
            .lock()
            .expect("provider observer lock")
            .push(observation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh_blobs::Hash;

    #[test]
    fn snapshot_preserves_request_order_and_identity() {
        let observer = ProviderRequestObserver::new();
        let first = ProviderRequestObservation {
            connection_id: 7,
            request_id: 11,
            request: GetRequest::blob(Hash::from_bytes([1; 32])),
        };
        let second = ProviderRequestObservation {
            connection_id: 8,
            request_id: 12,
            request: GetRequest::blob(Hash::from_bytes([2; 32])),
        };
        observer.record(first.clone());
        observer.record(second.clone());
        assert_eq!(observer.snapshot(), vec![first, second]);
    }
}
