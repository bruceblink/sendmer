//! Per-service transport budget. Leases remain held until their actual
//! owner drops, including after cancellation or a deadline.
use super::ControlError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const MAX_CONNECTIONS: usize = 4;
#[cfg(feature = "core-transfer")]
pub const MAX_SHARES: usize = 1;
pub const KSF_BUDGET_KIB: u32 = 128 * 1024;
pub const MAX_KSF_WORK: usize = (KSF_BUDGET_KIB / crate::invitation::KSF_MEMORY_KIB) as usize;

#[derive(Default)]
struct Counts {
    connections: usize,
    ksf: usize,
    #[cfg(feature = "core-transfer")]
    shares: usize,
}

#[derive(Default)]
pub(super) struct Budget {
    counts: Mutex<Counts>,
    closed: Arc<AtomicBool>,
}

#[derive(Clone, Copy)]
pub(super) enum Resource {
    Connection,
    Ksf,
    #[cfg(feature = "core-transfer")]
    Share,
}

impl Budget {
    #[cfg(feature = "core-transfer")]
    pub(super) fn stop_flag(&self) -> Arc<AtomicBool> {
        self.closed.clone()
    }

    #[cfg(all(test, feature = "core-transfer"))]
    pub(super) fn shares(&self) -> usize {
        self.counts.lock().unwrap().shares
    }

    pub(super) fn check(&self) -> Result<(), ControlError> {
        if self.closed.load(Ordering::Acquire) {
            Err(ControlError::Closed)
        } else {
            Ok(())
        }
    }

    pub(super) fn close(&self) {
        // Serialize with acquisition. Poisoning also prevents new leases.
        let guard = self.counts.lock();
        self.closed.store(true, Ordering::Release);
        drop(guard);
    }

    pub(super) fn acquire(&self, resource: Resource) -> Result<Lease<'_>, ControlError> {
        let mut counts = self.counts.lock().map_err(|_| ControlError::State)?;
        self.check()?;
        let (count, max) = match resource {
            Resource::Connection => (&mut counts.connections, MAX_CONNECTIONS),
            Resource::Ksf => (&mut counts.ksf, MAX_KSF_WORK),
            #[cfg(feature = "core-transfer")]
            Resource::Share => (&mut counts.shares, MAX_SHARES),
        };
        if *count >= max {
            return Err(ControlError::Capacity);
        }
        *count += 1;
        drop(counts);
        Ok(Lease {
            budget: self,
            resource,
        })
    }

    #[cfg(test)]
    pub(super) fn usage(&self) -> (usize, usize) {
        let counts = self.counts.lock().unwrap();
        (counts.connections, counts.ksf)
    }
}

pub(super) struct Lease<'a> {
    budget: &'a Budget,
    resource: Resource,
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        if let Ok(mut counts) = self.budget.counts.lock() {
            match self.resource {
                Resource::Connection => counts.connections -= 1,
                Resource::Ksf => counts.ksf -= 1,
                #[cfg(feature = "core-transfer")]
                Resource::Share => counts.shares -= 1,
            }
        }
    }
}
