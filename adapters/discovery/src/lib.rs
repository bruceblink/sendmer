//! Local discovery does not authenticate peers or authorize transfers.
//! The Linux transport is explicit, single-interface and caller-polled.
//! Other platforms currently expose only the portable announcement codec.
#![forbid(unsafe_code)]

#[path = "../../../shared/discovery/announcement.rs"]
mod announcement;
pub use announcement::{Announcement, DiscoveryError, MAX_ANNOUNCEMENT_BYTES, MAX_TTL_MS};

#[cfg(target_os = "linux")]
mod budget;
#[cfg(target_os = "linux")]
mod multicast;
#[cfg(target_os = "linux")]
pub use multicast::{
    AdapterError, Candidate, Discovery, MULTICAST_GROUP, ReceiveOutcome, Rejection, SendOutcome,
    wall_ms,
};
