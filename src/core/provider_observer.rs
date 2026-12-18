//! Test-only observation of provider requests after Wire decoding.
//!
//! The observer is unset in default send options. It records data only and cannot
//! accept, reject, delay, or mutate a provider request.

use iroh_blobs::{protocol::GetRequest, provider::events::ProviderMessage};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderRequestObservation {
    pub connection_id: u64,
    pub connection_generation: Option<u64>,
    pub request_id: u64,
    pub request: GetRequest,
}

#[derive(Debug, Clone, Default)]
pub struct ProviderRequestObserver {
    state: Arc<Mutex<ObserverState>>,
}

#[derive(Debug, Default)]
struct ObserverState {
    records: Vec<ProviderRequestObservation>,
    active: HashMap<u64, u64>,
    next_generation: u64,
}

impl ProviderRequestObserver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self) -> Vec<ProviderRequestObservation> {
        self.state
            .lock()
            .expect("provider observer lock")
            .records
            .clone()
    }

    pub(crate) fn observe(&self, message: &ProviderMessage) {
        match message {
            ProviderMessage::ClientConnected(message) => self.connected(message.connection_id),
            ProviderMessage::ClientConnectedNotify(message) => {
                self.connected(message.connection_id);
            }
            ProviderMessage::ConnectionClosed(message) => self.closed(message.connection_id),
            ProviderMessage::GetRequestReceivedNotify(message) => {
                self.record(message.connection_id, message.request_id, &message.request);
            }
            _ => {}
        }
    }

    fn connected(&self, connection_id: u64) {
        let mut state = self.state.lock().expect("provider observer lock");
        state.next_generation += 1;
        let generation = state.next_generation;
        let _ = state.active.insert(connection_id, generation);
    }

    fn closed(&self, connection_id: u64) {
        let _ = self
            .state
            .lock()
            .expect("provider observer lock")
            .active
            .remove(&connection_id);
    }

    fn record(&self, connection_id: u64, request_id: u64, request: &GetRequest) {
        let mut state = self.state.lock().expect("provider observer lock");
        let connection_generation = state.active.get(&connection_id).copied();
        state.records.push(ProviderRequestObservation {
            connection_id,
            connection_generation,
            request_id,
            request: request.clone(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh_blobs::Hash;

    #[test]
    fn snapshot_preserves_order_across_recycled_identifiers() {
        let observer = ProviderRequestObserver::new();
        let first = ProviderRequestObservation {
            connection_id: 7,
            connection_generation: Some(1),
            request_id: 11,
            request: GetRequest::blob(Hash::from_bytes([1; 32])),
        };
        let second = ProviderRequestObservation {
            connection_id: 7,
            connection_generation: Some(2),
            request_id: 11,
            request: GetRequest::blob(Hash::from_bytes([2; 32])),
        };
        observer.connected(first.connection_id);
        observer.record(first.connection_id, first.request_id, &first.request);
        observer.closed(first.connection_id);
        observer.connected(second.connection_id);
        observer.record(second.connection_id, second.request_id, &second.request);
        assert_eq!(observer.snapshot(), vec![first, second]);
    }
}
