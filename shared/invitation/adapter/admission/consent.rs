//! Explicit local decision and one-shot authorization reservation.
//!
//! The trusted host supplies the actual UI decision. No default approval,
//! network policy selector, application key, Ticket or Core handle is exposed.
use super::{AdmissionError, Authenticated};
use crate::invitation::{
    ApprovalTranscript, Context, Error, Receiver, ReceiverPending, ReceiverStart, Sealed,
    bootstrap::{HELLO_BYTES, ReceiverAttempt, fingerprint},
    lifecycle::Party,
    short_code::ShortCode,
};
use pakery_core::crypto::Hash;
use pakery_crypto::Sha256Hash;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const SUMMARY_BYTES: usize = 50;
pub const DIRECTORY_SUMMARY_BYTES: usize = 99;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FileSummary {
    pub size: u64,
    pub root_hash: [u8; 32],
}

impl FileSummary {
    pub fn encode(self) -> [u8; SUMMARY_BYTES] {
        let mut bytes = [0; SUMMARY_BYTES];
        bytes[..2].copy_from_slice(&[1, 1]);
        bytes[2..10].copy_from_slice(&1_u64.to_be_bytes());
        bytes[10..18].copy_from_slice(&self.size.to_be_bytes());
        bytes[18..].copy_from_slice(&self.root_hash);
        bytes
    }

    pub fn decode(bytes: &[u8], local_max_bytes: u64) -> Result<Self, AdmissionError> {
        if bytes.len() != SUMMARY_BYTES
            || bytes[..2] != [1, 1]
            || bytes[2..10] != 1_u64.to_be_bytes()
        {
            return Err(Error::Summary.into());
        }
        let size = u64::from_be_bytes(bytes[10..18].try_into().map_err(|_| Error::Summary)?);
        if size > local_max_bytes {
            return Err(Error::Summary.into());
        }
        Ok(Self {
            size,
            root_hash: bytes[18..].try_into().map_err(|_| Error::Summary)?,
        })
    }

    fn digest(self) -> [u8; 32] {
        Sha256Hash::digest(&self.encode())
            .try_into()
            .expect("SHA-256 size")
    }
}

/// 目录邀请使用的固定长度摘要。字段全部来自已验证的 TM1 清单和 Core 根身份。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DirectorySummary {
    pub entry_count: u64,
    pub file_count: u64,
    pub total_size_bytes: u64,
    pub manifest_bytes: u64,
    pub manifest_digest: [u8; 32],
    pub payload_root_digest: [u8; 32],
}

impl DirectorySummary {
    pub fn encode(self) -> [u8; DIRECTORY_SUMMARY_BYTES] {
        let mut output = [0_u8; DIRECTORY_SUMMARY_BYTES];
        output[..3].copy_from_slice(&[1, 1, 2]);
        for (index, value) in [
            self.entry_count,
            self.file_count,
            self.total_size_bytes,
            self.manifest_bytes,
        ]
        .into_iter()
        .enumerate()
        {
            let start = 3 + index * 8;
            output[start..start + 8].copy_from_slice(&value.to_be_bytes());
        }
        output[35..67].copy_from_slice(&self.manifest_digest);
        output[67..].copy_from_slice(&self.payload_root_digest);
        output
    }

    /// 按接收端配额解码目录摘要，所有超限输入都在网络副作用前拒绝。
    pub fn decode(
        bytes: &[u8],
        max_entries: u64,
        max_files: u64,
        max_total_size_bytes: u64,
        max_manifest_bytes: u64,
    ) -> Result<Self, AdmissionError> {
        if bytes.len() != DIRECTORY_SUMMARY_BYTES || bytes[..3] != [1, 1, 2] {
            return Err(Error::Summary.into());
        }
        let entry_count = u64::from_be_bytes(bytes[3..11].try_into().map_err(|_| Error::Summary)?);
        let file_count = u64::from_be_bytes(bytes[11..19].try_into().map_err(|_| Error::Summary)?);
        let total_size_bytes =
            u64::from_be_bytes(bytes[19..27].try_into().map_err(|_| Error::Summary)?);
        let manifest_bytes =
            u64::from_be_bytes(bytes[27..35].try_into().map_err(|_| Error::Summary)?);
        if file_count > entry_count
            || entry_count > max_entries
            || file_count > max_files
            || total_size_bytes > max_total_size_bytes
            || manifest_bytes > max_manifest_bytes
        {
            return Err(Error::Summary.into());
        }
        Ok(Self {
            entry_count,
            file_count,
            total_size_bytes,
            manifest_bytes,
            manifest_digest: bytes[35..67].try_into().map_err(|_| Error::Summary)?,
            payload_root_digest: bytes[67..].try_into().map_err(|_| Error::Summary)?,
        })
    }

    /// 返回完整 99 字节摘要的 SHA-256，用于双方批准和 Ticket 绑定。
    pub fn digest(self) -> [u8; 32] {
        Sha256Hash::digest(&self.encode())
            .try_into()
            .expect("SHA-256 size")
    }
}

#[path = "directory_consent.rs"]
mod directory_consent;
pub use directory_consent::{
    AwaitingDirectoryReceiverDecision, DirectoryAuthorized, DirectoryConfirmationView,
    DirectoryReceiverAuthorized, DirectoryReceiverConfirmation, DirectorySenderConfirmation,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Allow,
    Reject,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConfirmationView {
    pub invitation_id: [u8; 16],
    pub attempt_id: [u8; 16],
    pub peer_fingerprint: [u8; 32],
    pub summary: FileSummary,
}

fn view(context: &Context, peer: &[u8; 32], summary: FileSummary) -> ConfirmationView {
    ConfirmationView {
        invitation_id: context.invitation_id,
        attempt_id: context.attempt_id,
        peer_fingerprint: fingerprint(&context.invitation_id, peer),
        summary,
    }
}

pub struct SenderConfirmation<'a> {
    auth: Authenticated<'a>,
    summary: FileSummary,
}

impl<'a> Authenticated<'a> {
    /// The summary must originate from trusted local preparation. Actual
    /// binding to a live imported Core snapshot is a later adapter slice.
    pub fn prepare_summary(
        mut self,
        summary: FileSummary,
    ) -> Result<(Sealed, SenderConfirmation<'a>), AdmissionError> {
        self.context()?;
        let encrypted = self
            .sender
            .as_mut()
            .ok_or(Error::Key)?
            .seal_summary(&summary.encode())?;
        self.context()?;
        Ok((
            encrypted,
            SenderConfirmation {
                auth: self,
                summary,
            },
        ))
    }
}

impl<'a> SenderConfirmation<'a> {
    pub fn view(&self) -> Result<ConfirmationView, AdmissionError> {
        Ok(view(
            self.auth.context()?,
            &self.auth.context.receiver_id,
            self.summary,
        ))
    }

    /// Called only from a trusted local confirmation path. The callback
    /// executes outside the Registry lock; a late decision is rechecked.
    pub fn decide(
        self,
        local: impl FnOnce(&ConfirmationView) -> Decision,
    ) -> Result<([u8; 65], Option<AwaitingReceiverDecision<'a>>), AdmissionError> {
        let view = self.view()?;
        let allow = local(&view) == Decision::Allow;
        let frame = self.auth.publication.offer.approval(
            &self.auth.context,
            &self.auth.transcript,
            &self.summary.digest(),
            allow,
        );
        let result = self.auth.publication.owner.registry.confirm(
            &self.auth.session,
            Instant::now(),
            Party::Sender,
            allow,
        );
        match result {
            Ok(()) if allow => Ok((
                frame,
                Some(AwaitingReceiverDecision {
                    confirmation: self,
                    approval: frame,
                }),
            )),
            Err(error) if AdmissionError::from(error) == AdmissionError::Rejected && !allow => {
                Ok((frame, None))
            }
            Err(error) => Err(error.into()),
            Ok(()) => Err(AdmissionError::State),
        }
    }
}

pub struct AwaitingReceiverDecision<'a> {
    confirmation: SenderConfirmation<'a>,
    approval: [u8; 65],
}

impl<'a> AwaitingReceiverDecision<'a> {
    /// Only a verified receiver decision over the exact original summary,
    /// transcript and sender decision can reach the Registry reservation.
    pub fn authorize(self, receiver_approval: &[u8]) -> Result<Authorized<'a>, AdmissionError> {
        let auth = &self.confirmation.auth;
        auth.context()?;
        let allowed = auth.transcript.verify_approval(
            &auth.context,
            5,
            &self.confirmation.summary.digest(),
            receiver_approval,
            &self.approval,
        )?;
        let registry = &auth.publication.owner.registry;
        registry.confirm(&auth.session, Instant::now(), Party::Receiver, allowed)?;
        registry.accept(&auth.session, Instant::now())?;
        Ok(Authorized {
            confirmation: self.confirmation,
            #[cfg(feature = "invitation")]
            approvals: [
                self.approval,
                receiver_approval
                    .try_into()
                    .map_err(|_| Error::ApprovalFrame)?,
            ],
        })
    }
}

/// One consumed invitation authorization. No delivery capability is exposed
/// until a future Core owner can bind the actual Ticket to the approved file.
pub struct Authorized<'a> {
    confirmation: SenderConfirmation<'a>,
    #[cfg(feature = "invitation")]
    approvals: [[u8; 65]; 2],
}

impl Authorized<'_> {
    pub fn check_live(&self) -> Result<(), AdmissionError> {
        let auth = &self.confirmation.auth;
        auth.publication
            .owner
            .registry
            .check_accepted(&auth.session, Instant::now())
            .map_err(Into::into)
    }

    pub const fn summary(&self) -> FileSummary {
        self.confirmation.summary
    }

    /// An unfulfilled reservation is consumed, never returned to Published.
    pub fn abandon(self) -> Result<(), AdmissionError> {
        let auth = &self.confirmation.auth;
        auth.publication
            .owner
            .registry
            .fail_handoff(&auth.session, Instant::now())
            .map_err(Into::into)
    }
}

impl Drop for Authorized<'_> {
    fn drop(&mut self) {
        let auth = &self.confirmation.auth;
        let _ = auth
            .publication
            .owner
            .registry
            .fail_handoff(&auth.session, Instant::now());
    }
}

pub struct ReceiverRequest {
    pub hello: [u8; HELLO_BYTES],
    pub share: [u8; 65],
    pub signature: [u8; 64],
}

pub struct ReceiverHandshake {
    attempt: ReceiverAttempt,
    pa: [u8; 65],
    start: ReceiverStart,
    deadline: Instant,
}

fn receiver_deadline(context: &Context) -> Result<Instant, AdmissionError> {
    let start = Instant::now();
    let now_ms: u64 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| AdmissionError::State)?
        .as_millis()
        .try_into()
        .map_err(|_| AdmissionError::State)?;
    let remaining = context
        .expires_at_ms
        .checked_sub(now_ms)
        .ok_or(AdmissionError::Expired)?;
    if remaining == 0 || remaining > 1_800_000 {
        return Err(AdmissionError::Expired);
    }
    start
        .checked_add(Duration::from_millis(remaining))
        .ok_or(AdmissionError::Expired)
}

fn check_deadline(deadline: Instant) -> Result<(), AdmissionError> {
    if Instant::now() >= deadline {
        Err(AdmissionError::Expired)
    } else {
        Ok(())
    }
}

impl ReceiverAttempt {
    /// Consume the original attempt and retain the actual transcript and
    /// key state. The sender Registry remains authoritative for expiration.
    /// Receiver-side KSF resource ownership is not introduced in this slice.
    pub fn start_confirmation(
        self,
        code: &ShortCode,
    ) -> Result<(ReceiverRequest, ReceiverHandshake), AdmissionError> {
        let deadline = receiver_deadline(self.context())?;
        let (pa, start) = self.start_pake(code)?;
        let pa: [u8; 65] = pa.try_into().map_err(|_| Error::InvalidShare)?;
        let request = ReceiverRequest {
            hello: self.hello(),
            share: pa,
            signature: self.sign_share(&pa)?,
        };
        check_deadline(deadline)?;
        Ok((
            request,
            ReceiverHandshake {
                attempt: self,
                pa,
                start,
                deadline,
            },
        ))
    }
}

pub struct AwaitingSenderMac {
    attempt: ReceiverAttempt,
    pa: [u8; 65],
    pb: [u8; 65],
    ca: [u8; 32],
    pending: ReceiverPending,
    deadline: Instant,
}

impl ReceiverHandshake {
    pub fn finish(
        self,
        pb: &[u8],
        signature: &[u8],
    ) -> Result<([u8; 32], AwaitingSenderMac), AdmissionError> {
        check_deadline(self.deadline)?;
        self.attempt.verify_sender_share(&self.pa, pb, signature)?;
        let pending = self.start.finish(pb)?;
        let ca: [u8; 32] = pending
            .confirmation()
            .try_into()
            .map_err(|_| Error::Confirmation)?;
        let pb = pb.try_into().map_err(|_| Error::InvalidShare)?;
        check_deadline(self.deadline)?;
        Ok((
            ca,
            AwaitingSenderMac {
                attempt: self.attempt,
                pa: self.pa,
                pb,
                ca,
                pending,
                deadline: self.deadline,
            },
        ))
    }
}

pub struct ReceiverAuthenticated {
    attempt: ReceiverAttempt,
    receiver: Receiver,
    transcript: ApprovalTranscript,
    deadline: Instant,
}

impl AwaitingSenderMac {
    pub fn confirm(self, cb: &[u8]) -> Result<([u8; 64], ReceiverAuthenticated), AdmissionError> {
        check_deadline(self.deadline)?;
        let cb: [u8; 32] = cb.try_into().map_err(|_| Error::Confirmation)?;
        let receiver = self.pending.confirm(&cb)?;
        let ready = self
            .attempt
            .sign_ready(&receiver, &self.pa, &self.pb, &self.ca, &cb)?;
        check_deadline(self.deadline)?;
        Ok((
            ready,
            ReceiverAuthenticated {
                attempt: self.attempt,
                receiver,
                transcript: ApprovalTranscript {
                    pa: self.pa,
                    pb: self.pb,
                    ca: self.ca,
                    cb,
                },
                deadline: self.deadline,
            },
        ))
    }
}

pub struct ReceiverConfirmation {
    auth: ReceiverAuthenticated,
    summary: FileSummary,
}

impl ReceiverAuthenticated {
    pub fn receive_summary(
        mut self,
        sealed: Sealed,
        local_max_bytes: u64,
    ) -> Result<ReceiverConfirmation, AdmissionError> {
        check_deadline(self.deadline)?;
        if sealed.ciphertext.len() != SUMMARY_BYTES + crate::invitation::TAG_BYTES {
            return Err(Error::Summary.into());
        }
        let plaintext = self.receiver.open_summary(sealed)?;
        let summary = FileSummary::decode(&plaintext, local_max_bytes)?;
        check_deadline(self.deadline)?;
        Ok(ReceiverConfirmation {
            auth: self,
            summary,
        })
    }
}

impl ReceiverConfirmation {
    pub fn view(&self) -> Result<ConfirmationView, AdmissionError> {
        check_deadline(self.auth.deadline)?;
        let context = self.auth.attempt.context();
        Ok(view(context, &context.sender_id, self.summary))
    }

    /// The local host is called only after the authenticated sender allowed
    /// this exact summary. A network decision cannot substitute for it.
    pub fn decide(
        self,
        sender_approval: &[u8],
        local: impl FnOnce(&ConfirmationView) -> Decision,
    ) -> Result<([u8; 65], Option<ReceiverAuthorized>), AdmissionError> {
        let view = self.view()?;
        let context = self.auth.attempt.context();
        let digest = self.summary.digest();
        if !self
            .auth
            .transcript
            .verify_approval(context, 4, &digest, sender_approval, &[])?
        {
            return Err(AdmissionError::Rejected);
        }
        let previous: [u8; 65] = sender_approval
            .try_into()
            .map_err(|_| Error::ApprovalFrame)?;
        let allow = local(&view) == Decision::Allow;
        check_deadline(self.auth.deadline)?;
        let frame = self
            .auth
            .attempt
            .approval(&self.auth.transcript, &digest, allow, &previous);
        check_deadline(self.auth.deadline)?;
        Ok((
            frame,
            allow.then_some(ReceiverAuthorized {
                confirmation: self,
                #[cfg(feature = "invitation")]
                approvals: [previous, frame],
            }),
        ))
    }
}

/// Local approval only. It does not establish that the sender accepted
/// the response. No decryption or Core access is exposed.
pub struct ReceiverAuthorized {
    confirmation: ReceiverConfirmation,
    #[cfg(feature = "invitation")]
    approvals: [[u8; 65]; 2],
}

impl ReceiverAuthorized {
    pub fn view(&self) -> Result<ConfirmationView, AdmissionError> {
        self.confirmation.view()
    }
}

#[cfg(feature = "invitation")]
pub(crate) mod delivery;

#[cfg(test)]
mod tests;
