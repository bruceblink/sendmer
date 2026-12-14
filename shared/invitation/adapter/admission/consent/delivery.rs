//! Private one-shot delivery and original signed receipt binding.
//! Only the typed Core composition may use these capabilities.
use super::{
    AdmissionError, Authorized, DirectoryAuthorized, DirectoryReceiverAuthorized, DirectorySummary,
    FileSummary, ReceiverAuthorized, check_deadline,
};
use crate::invitation::{
    Context, Error, MAX_TICKET_PAYLOAD, Sealed, TAG_BYTES, bootstrap::ReceiverAttempt, verify_proof,
};
use pakery_core::crypto::Hash;
use pakery_crypto::Sha256Hash;
use std::time::Instant;
use zeroize::Zeroizing;

pub const MAX_ENVELOPE: usize = 12 + MAX_TICKET_PAYLOAD + TAG_BYTES;
pub const MIN_ENVELOPE: usize = 12 + 1 + TAG_BYTES;

struct Binding {
    summary: [u8; 32],
    approvals: [[u8; 65]; 2],
    envelope: [u8; 32],
}

impl Binding {
    fn new(summary: [u8; 32], approvals: [[u8; 65]; 2], envelope: &[u8]) -> Self {
        Self {
            summary,
            approvals,
            envelope: Sha256Hash::digest(envelope)
                .try_into()
                .expect("SHA-256 size"),
        }
    }

    const fn parts(&self) -> [&[u8]; 4] {
        [
            &self.summary,
            &self.approvals[0],
            &self.approvals[1],
            &self.envelope,
        ]
    }

    // Match the isolated candidate's purpose 7/8 transcript exactly.
    // The fixed sequence byte is 1; a grant additionally binds the original
    // 64-byte receiver signature. Receipt purpose 6 remains unchanged.
    const fn resume_parts<'a>(&'a self, request: &'a [u8]) -> [&'a [u8]; 6] {
        [
            &self.summary,
            &self.approvals[0],
            &self.approvals[1],
            &self.envelope,
            &[1],
            request,
        ]
    }

    fn verify(&self, context: &Context, receipt: &[u8]) -> Result<(), Error> {
        verify_proof(&context.receiver_id, context, 6, &self.parts(), receipt)
    }
}

pub struct SenderDelivery<'a> {
    authorized: Authorized<'a>,
    binding: Binding,
}

impl<'a> Authorized<'a> {
    pub(crate) fn seal_ticket(
        mut self,
        ticket: &[u8],
    ) -> Result<(Vec<u8>, SenderDelivery<'a>), AdmissionError> {
        self.check_live()?;
        let sealed = self
            .confirmation
            .auth
            .sender
            .take()
            .ok_or(Error::Key)?
            .seal(ticket)?;
        let mut envelope = Vec::with_capacity(12 + sealed.ciphertext.len());
        envelope.extend_from_slice(&sealed.nonce);
        envelope.extend_from_slice(&sealed.ciphertext);
        let binding = Binding::new(self.summary().digest(), self.approvals, &envelope);
        self.check_live()?;
        Ok((
            envelope,
            SenderDelivery {
                authorized: self,
                binding,
            },
        ))
    }
}

pub struct DirectorySenderDelivery<'a> {
    authorized: DirectoryAuthorized<'a>,
    binding: Binding,
}

impl<'a> DirectoryAuthorized<'a> {
    pub(crate) fn seal_ticket(
        mut self,
        ticket: &[u8],
    ) -> Result<(Vec<u8>, DirectorySenderDelivery<'a>), AdmissionError> {
        self.check_live()?;
        let sealed = self
            .confirmation
            .auth
            .sender
            .take()
            .ok_or(Error::Key)?
            .seal(ticket)?;
        let mut envelope = Vec::with_capacity(12 + sealed.ciphertext.len());
        envelope.extend_from_slice(&sealed.nonce);
        envelope.extend_from_slice(&sealed.ciphertext);
        let binding = Binding::new(self.summary().digest(), self.approvals, &envelope);
        self.check_live()?;
        Ok((
            envelope,
            DirectorySenderDelivery {
                authorized: self,
                binding,
            },
        ))
    }
}

impl DirectorySenderDelivery<'_> {
    pub(crate) fn check_live(&self) -> Result<(), AdmissionError> {
        self.authorized.check_live()
    }

    pub(crate) fn complete(self, receipt: &[u8]) -> Result<(), AdmissionError> {
        self.check_live()?;
        let auth = &self.authorized.confirmation.auth;
        self.binding.verify(&auth.context, receipt)?;
        auth.publication
            .owner
            .registry
            .fail_handoff(&auth.session, Instant::now())?;
        Ok(())
    }
}

impl SenderDelivery<'_> {
    pub(crate) fn check_live(&self) -> Result<(), AdmissionError> {
        self.authorized.check_live()
    }

    /// The receiver's signed request is not evidence of a Core failure.
    /// Only the trusted sender policy and original live accepted Registry
    /// entry permit one grant; a failed write never restores it.
    pub(crate) fn grant_resume(&self, request: &[u8; 64]) -> Result<[u8; 64], AdmissionError> {
        self.check_live()?;
        let auth = &self.authorized.confirmation.auth;
        verify_proof(
            &auth.context.receiver_id,
            &auth.context,
            7,
            &self.binding.resume_parts(&[]),
            request,
        )?;
        auth.publication
            .owner
            .registry
            .grant_resume(&auth.session, Instant::now())?;
        let grant = auth
            .publication
            .offer
            .sign_resume_grant(&auth.context, &self.binding.resume_parts(request));
        self.check_live()?;
        Ok(grant)
    }

    pub(crate) fn complete(self, receipt: &[u8]) -> Result<(), AdmissionError> {
        self.check_live()?;
        let auth = &self.authorized.confirmation.auth;
        self.binding.verify(&auth.context, receipt)?;
        auth.publication
            .owner
            .registry
            .fail_handoff(&auth.session, Instant::now())?;
        Ok(())
    }
}

pub struct OpenedTicket {
    ticket: Zeroizing<Vec<u8>>,
    attempt: ReceiverAttempt,
    binding: Binding,
    deadline: Instant,
    summary: FileSummary,
}

impl ReceiverAuthorized {
    pub(crate) fn open_ticket(self, envelope: Vec<u8>) -> Result<OpenedTicket, AdmissionError> {
        if !(MIN_ENVELOPE..=MAX_ENVELOPE).contains(&envelope.len()) {
            return Err(Error::PayloadSize.into());
        }
        let summary = self.confirmation.summary;
        let auth = self.confirmation.auth;
        check_deadline(auth.deadline)?;
        let binding = Binding::new(summary.digest(), self.approvals, &envelope);
        let sealed = Sealed {
            nonce: envelope[..12].try_into().map_err(|_| Error::PayloadSize)?,
            ciphertext: envelope[12..].to_vec(),
        };
        let ticket = auth.receiver.open(sealed)?;
        check_deadline(auth.deadline)?;
        Ok(OpenedTicket {
            ticket,
            attempt: auth.attempt,
            binding,
            deadline: auth.deadline,
            summary,
        })
    }
}

pub struct DirectoryOpenedTicket {
    ticket: Zeroizing<Vec<u8>>,
    attempt: ReceiverAttempt,
    binding: Binding,
    deadline: Instant,
    summary: DirectorySummary,
}

impl DirectoryReceiverAuthorized {
    pub(crate) fn open_ticket(
        self,
        envelope: Vec<u8>,
    ) -> Result<DirectoryOpenedTicket, AdmissionError> {
        if !(MIN_ENVELOPE..=MAX_ENVELOPE).contains(&envelope.len()) {
            return Err(Error::PayloadSize.into());
        }
        let summary = self.confirmation.summary;
        let auth = self.confirmation.auth;
        check_deadline(auth.deadline)?;
        let binding = Binding::new(summary.digest(), self.approvals, &envelope);
        let sealed = Sealed {
            nonce: envelope[..12].try_into().map_err(|_| Error::PayloadSize)?,
            ciphertext: envelope[12..].to_vec(),
        };
        let ticket = auth.receiver.open(sealed)?;
        let ticket_text = std::str::from_utf8(&ticket).map_err(|_| Error::PayloadSize)?;
        let ticket_hash = sendmer::ticket_root_hash(ticket_text).map_err(|_| Error::PayloadSize)?;
        if ticket_hash != summary.payload_root_digest {
            return Err(Error::Summary.into());
        }
        check_deadline(auth.deadline)?;
        Ok(DirectoryOpenedTicket {
            ticket,
            attempt: auth.attempt,
            binding,
            deadline: auth.deadline,
            summary,
        })
    }
}

impl DirectoryOpenedTicket {
    pub(crate) fn ticket(&self) -> Result<&str, AdmissionError> {
        check_deadline(self.deadline)?;
        std::str::from_utf8(&self.ticket).map_err(|_| Error::PayloadSize.into())
    }

    pub(crate) const fn summary(&self) -> DirectorySummary {
        self.summary
    }

    pub(crate) fn receipt(self) -> Result<[u8; 64], AdmissionError> {
        check_deadline(self.deadline)?;
        Ok(self.attempt.sign_receipt(&self.binding.parts()))
    }
}

impl OpenedTicket {
    pub(crate) fn ticket(&self) -> Result<&str, AdmissionError> {
        check_deadline(self.deadline)?;
        std::str::from_utf8(&self.ticket).map_err(|_| Error::PayloadSize.into())
    }

    pub(crate) const fn summary(&self) -> FileSummary {
        self.summary
    }

    pub(crate) fn resume_request(&self) -> Result<[u8; 64], AdmissionError> {
        check_deadline(self.deadline)?;
        Ok(self
            .attempt
            .sign_resume_request(&self.binding.resume_parts(&[])))
    }

    pub(crate) fn verify_resume_grant(
        &self,
        request: &[u8; 64],
        grant: &[u8; 64],
    ) -> Result<(), AdmissionError> {
        check_deadline(self.deadline)?;
        verify_proof(
            &self.attempt.context().sender_id,
            self.attempt.context(),
            8,
            &self.binding.resume_parts(request),
            grant,
        )?;
        Ok(())
    }

    // Called only after the real checked receive has completed.
    pub(crate) fn receipt(self) -> Result<[u8; 64], AdmissionError> {
        check_deadline(self.deadline)?;
        Ok(self.attempt.sign_receipt(&self.binding.parts()))
    }
}

#[cfg(test)]
mod directory_resume;
