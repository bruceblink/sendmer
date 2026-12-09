//! Independent candidate entry point; never installed by the root release.
#![forbid(unsafe_code)]
#![warn(clippy::all, clippy::nursery)]

use sendmer_invitation as invitation;
#[path = "../../../../shared/invitation/cli/mod.rs"]
mod invitation_cli;

fn main() -> std::process::ExitCode {
    invitation_cli::entry(
        std::env::args_os().skip(1),
        "sendmer-invitation-candidate",
        "Unfrozen interactive invitation candidate (not the released sendmer CLI).",
    )
}
