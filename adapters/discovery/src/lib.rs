//! Local discovery does not authenticate peers or authorize transfers.
//! The Linux transport is explicit, bounded and caller-polled.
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
mod registry;
#[cfg(target_os = "linux")]
mod session;
#[cfg(target_os = "linux")]
pub use multicast::{
    AdapterError, Candidate, Discovery, MAX_INTERFACES, MULTICAST_GROUP, ReceiveOutcome, Rejection,
    SendOutcome, wall_ms,
};

#[cfg(target_os = "linux")]
pub use registry::{MAX_SESSION_INVITATIONS, RegistryUpdate};
#[cfg(target_os = "linux")]
pub use session::{DiscoverySession, SessionOutcome};
