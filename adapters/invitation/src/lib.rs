//! Unfrozen invitation candidate. Cryptographic primitives and local
//! bootstrap, local consent, bounded TCP control and opt-in Core preparation.
//! Not part of the default sendmer build and not a stable public API.
#![forbid(unsafe_code)]
#![warn(clippy::all, clippy::nursery)]

pub mod admission;
pub mod bootstrap;
pub mod control;
mod crypto;
mod entropy;
#[path = "../../../shared/invitation/lifecycle/mod.rs"]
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
