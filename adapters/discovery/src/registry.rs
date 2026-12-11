//! Bounded first-observation registry. Records never authorize a transfer.
//! An expired ID occupies its original slot until this explicit session ends.

use crate::{Candidate, MAX_TTL_MS};
use std::time::{Duration, Instant};

pub const MAX_SESSION_INVITATIONS: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryUpdate {
    Added,
    Duplicate,
    Conflict,
    Retired,
    Capacity,
    InvalidExpiry,
}

enum Record {
    Active {
        candidate: Candidate,
        deadline: Instant,
    },
    Retired {
        invitation_id: String,
    },
}

impl Record {
    fn id(&self) -> &str {
        match self {
            Self::Active { candidate, .. } => candidate.announcement.invitation_id(),
            Self::Retired { invitation_id } => invitation_id,
        }
    }
}

#[derive(Default)]
pub(super) struct Registry {
    records: Vec<Record>,
    wall_high_water: u64,
}

impl Registry {
    pub(super) fn expire(&mut self, now: Instant, wall_ms: u64) {
        self.wall_high_water = self.wall_high_water.max(wall_ms);
        for record in &mut self.records {
            if let Record::Active {
                candidate,
                deadline,
            } = record
                && (now >= *deadline
                    || self.wall_high_water >= candidate.announcement.expires_at_ms())
            {
                *record = Record::Retired {
                    invitation_id: candidate.announcement.invitation_id().to_owned(),
                };
            }
        }
    }

    pub(super) fn observe(
        &mut self,
        candidate: Candidate,
        now: Instant,
        wall_ms: u64,
    ) -> RegistryUpdate {
        self.expire(now, wall_ms);
        if let Some(record) = self
            .records
            .iter()
            .find(|record| record.id() == candidate.announcement.invitation_id())
        {
            return match record {
                Record::Retired { .. } => RegistryUpdate::Retired,
                Record::Active {
                    candidate: first, ..
                } => {
                    if first.source == candidate.source
                        && first.announcement == candidate.announcement
                    {
                        RegistryUpdate::Duplicate
                    } else {
                        RegistryUpdate::Conflict
                    }
                }
            };
        }
        let remaining = candidate
            .announcement
            .expires_at_ms()
            .checked_sub(self.wall_high_water)
            .filter(|remaining| (1..=MAX_TTL_MS).contains(remaining));
        let Some(deadline) =
            remaining.and_then(|remaining| now.checked_add(Duration::from_millis(remaining)))
        else {
            return RegistryUpdate::InvalidExpiry;
        };
        if self.records.len() == MAX_SESSION_INVITATIONS {
            return RegistryUpdate::Capacity;
        }
        self.records.push(Record::Active {
            candidate,
            deadline,
        });
        RegistryUpdate::Added
    }

    pub(super) fn active(&self) -> impl Iterator<Item = &Candidate> {
        self.records.iter().filter_map(|record| match record {
            Record::Active { candidate, .. } => Some(candidate),
            Record::Retired { .. } => None,
        })
    }
}

#[cfg(test)]
#[path = "registry/tests.rs"]
mod tests;
