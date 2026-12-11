//! Unfrozen invitation protocol and controlled Core composition.
//!
//! Shared implementation for the independent candidate and the root executable.
//! This is not a stable public library API.
#![forbid(unsafe_code)]
#![warn(clippy::all, clippy::nursery)]

pub mod admission;
pub mod bootstrap;
pub mod control;
mod crypto;
pub mod directory_summary;
mod entropy;
#[path = "../lifecycle/mod.rs"]
mod lifecycle;
mod proof;
pub mod short_code;

pub use crypto::{
    CONTEXT_DOMAIN, Context, Error, MAX_SUMMARY_PAYLOAD, MAX_TICKET_PAYLOAD, Receiver,
    ReceiverPending, ReceiverStart, Scalar, Sealed, Sender, SenderPending, SenderStart, TAG_BYTES,
    password_scalar, start_receiver, start_sender, validate_share,
};
pub use lifecycle::registry::KSF_MEMORY_KIB;
pub use proof::{ApprovalTranscript, sign_proof, verify_proof};
