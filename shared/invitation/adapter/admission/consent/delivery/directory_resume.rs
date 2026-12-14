//! Test-only composition of real approved directory deliveries, signature
//! proof and the existing Registry one-grant transition. No control frame,
//! production policy, provider slot settlement or Core retry is wired here.

use super::*;
use crate::invitation::proof::directory_resume::{
    DirectoryResumeBinding, DirectoryResumeGrant, DirectoryResumeRequest,
};

impl Binding {
    fn directory_resume_candidate(
        &self,
        context: &Context,
        summary: DirectorySummary,
    ) -> Result<DirectoryResumeBinding, AdmissionError> {
        if summary.digest() != self.summary
            || summary.file_count > summary.entry_count
            || context.sender_id == context.receiver_id
            || self.approvals.iter().any(|approval| approval[0] != 1)
        {
            return Err(Error::Summary.into());
        }
        Ok(DirectoryResumeBinding::from_approved_delivery(
            context.clone(),
            summary,
            self.approvals,
            self.envelope,
        ))
    }
}

#[derive(Clone, Copy)]
enum LocalPolicy {
    Disabled,
    Enabled,
}

impl LocalPolicy {
    const fn check(self) -> Result<(), AdmissionError> {
        match self {
            Self::Enabled => Ok(()),
            Self::Disabled => Err(AdmissionError::State),
        }
    }
}

impl DirectorySenderDelivery<'_> {
    fn grant_directory_resume_candidate(
        &self,
        policy: LocalPolicy,
        request: &[u8],
    ) -> Result<DirectoryResumeGrant, AdmissionError> {
        policy.check()?;
        self.check_live()?;
        let auth = &self.authorized.confirmation.auth;
        let binding = self
            .binding
            .directory_resume_candidate(&auth.context, self.authorized.summary())?;
        // Invalid requests never spend the one grant. A verified request
        // does not prove the peer's actual failure or provider settlement.
        binding.verify_request(request)?;
        auth.publication
            .owner
            .registry
            .grant_resume(&auth.session, Instant::now())?;
        // Signing failure, revocation or a lost grant cannot restore it.
        let grant = auth
            .publication
            .offer
            .sign_directory_resume_candidate(&binding, request)?;
        self.check_live()?;
        Ok(grant)
    }
}

struct PendingDirectoryResume {
    opened: DirectoryOpenedTicket,
    binding: DirectoryResumeBinding,
    request: DirectoryResumeRequest,
}

struct VerifiedDirectoryResume {
    opened: DirectoryOpenedTicket,
}

impl DirectoryOpenedTicket {
    fn begin_directory_resume_candidate(
        self,
        policy: LocalPolicy,
    ) -> Result<PendingDirectoryResume, AdmissionError> {
        policy.check()?;
        check_deadline(self.deadline)?;
        let binding = self
            .binding
            .directory_resume_candidate(self.attempt.context(), self.summary)?;
        let request = self.attempt.sign_directory_resume_candidate(&binding)?;
        check_deadline(self.deadline)?;
        Ok(PendingDirectoryResume {
            opened: self,
            binding,
            request,
        })
    }
}

impl PendingDirectoryResume {
    fn request(&self) -> &[u8; 64] {
        self.request.bytes()
    }

    // Consume the pending state even on an invalid grant. There is no path
    // back to an opened object that could issue a second request.
    fn verify(self, grant: &[u8]) -> Result<VerifiedDirectoryResume, AdmissionError> {
        check_deadline(self.opened.deadline)?;
        self.binding.verify_grant(self.request.bytes(), grant)?;
        check_deadline(self.opened.deadline)?;
        Ok(VerifiedDirectoryResume {
            opened: self.opened,
        })
    }
}

impl VerifiedDirectoryResume {
    // Test the original receipt transcript, not a real Core completion.
    fn receipt(self) -> Result<[u8; 64], AdmissionError> {
        self.opened.receipt()
    }
}

mod tests;
