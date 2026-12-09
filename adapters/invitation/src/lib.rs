//! Independent invitation candidate facade over the shared implementation.
#![forbid(unsafe_code)]
#![warn(clippy::all, clippy::nursery)]

#[path = "../../../shared/invitation/adapter/mod.rs"]
mod invitation;

pub use invitation::*;
