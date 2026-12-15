//! Test-only scenarios for the honest recovery fixture.
use std::path::Path;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Mode {
    Complete,
    CompleteReceipt,
    InvalidReceipt,
    RevokeAfterReceipt,
    RevokeBeforeGrant,
    RevokeAfterGrant,
    DenyGrant,
    InvalidGrant,
    RevokeDuringRecovery,
    SecondTimeout,
}

impl Mode {
    pub(super) const fn completes(self) -> bool {
        matches!(self, Self::Complete) || self.has_receipt()
    }

    pub(super) const fn has_receipt(self) -> bool {
        matches!(
            self,
            Self::CompleteReceipt | Self::InvalidReceipt | Self::RevokeAfterReceipt
        )
    }

    pub(super) const fn stalls_resume(self) -> bool {
        matches!(self, Self::RevokeDuringRecovery | Self::SecondTimeout)
    }

    pub(super) const fn marker(self) -> Option<&'static str> {
        match self {
            Self::Complete => None,
            Self::CompleteReceipt => Some("complete-receipt"),
            Self::InvalidReceipt => Some("invalid-receipt"),
            Self::RevokeAfterReceipt => Some("revoke-after-receipt"),
            Self::RevokeBeforeGrant => Some("revoke-before-grant"),
            Self::RevokeAfterGrant => Some("revoke-after-grant"),
            Self::DenyGrant => Some("deny-grant"),
            Self::InvalidGrant => Some("invalid-grant"),
            Self::RevokeDuringRecovery => Some("revoke-during-recovery"),
            Self::SecondTimeout => Some("second-timeout"),
        }
    }

    pub(super) fn from_root(root: &Path) -> Self {
        [
            Self::CompleteReceipt,
            Self::InvalidReceipt,
            Self::RevokeAfterReceipt,
            Self::RevokeBeforeGrant,
            Self::RevokeAfterGrant,
            Self::DenyGrant,
            Self::InvalidGrant,
            Self::RevokeDuringRecovery,
            Self::SecondTimeout,
        ]
        .into_iter()
        .find(|mode| {
            mode.marker()
                .is_some_and(|marker| root.join(marker).is_file())
        })
        .unwrap_or(Self::Complete)
    }
}
