//! 目录摘要的双方确认和一次性授权状态。
//!
//! 单文件确认路径保留在 consent.rs。此模块只增加目录摘要的独立状态类型。
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DirectoryConfirmationView {
    pub invitation_id: [u8; 16],
    pub attempt_id: [u8; 16],
    pub peer_fingerprint: [u8; 32],
    pub summary: DirectorySummary,
}

fn view(
    context: &Context,
    peer: &[u8; 32],
    summary: DirectorySummary,
) -> DirectoryConfirmationView {
    DirectoryConfirmationView {
        invitation_id: context.invitation_id,
        attempt_id: context.attempt_id,
        peer_fingerprint: fingerprint(&context.invitation_id, peer),
        summary,
    }
}

pub struct DirectorySenderConfirmation<'a> {
    pub(crate) auth: Authenticated<'a>,
    pub(crate) summary: DirectorySummary,
}

impl<'a> Authenticated<'a> {
    /// 使用同一次认证会话加密目录摘要，摘要内容不由接收端提供。
    pub fn prepare_directory_summary(
        mut self,
        summary: DirectorySummary,
    ) -> Result<(Sealed, DirectorySenderConfirmation<'a>), AdmissionError> {
        self.context()?;
        let encrypted = self
            .sender
            .as_mut()
            .ok_or(Error::Key)?
            .seal_summary(&summary.encode())?;
        self.context()?;
        Ok((
            encrypted,
            DirectorySenderConfirmation {
                auth: self,
                summary,
            },
        ))
    }
}

impl<'a> DirectorySenderConfirmation<'a> {
    pub fn view(&self) -> Result<DirectoryConfirmationView, AdmissionError> {
        Ok(view(
            self.auth.context()?,
            &self.auth.context.receiver_id,
            self.summary,
        ))
    }

    /// 发送方决定后才生成可验证的接收方确认状态。
    pub fn decide(
        self,
        local: impl FnOnce(&DirectoryConfirmationView) -> Decision,
    ) -> Result<([u8; 65], Option<AwaitingDirectoryReceiverDecision<'a>>), AdmissionError> {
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
                Some(AwaitingDirectoryReceiverDecision {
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

pub struct AwaitingDirectoryReceiverDecision<'a> {
    confirmation: DirectorySenderConfirmation<'a>,
    approval: [u8; 65],
}

impl<'a> AwaitingDirectoryReceiverDecision<'a> {
    /// 只有验证了同一目录摘要的接收方签名才会消耗授权记录。
    pub fn authorize(
        self,
        receiver_approval: &[u8],
    ) -> Result<DirectoryAuthorized<'a>, AdmissionError> {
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
        Ok(DirectoryAuthorized {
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

/// 已完成双方确认的目录授权状态，不直接暴露 Ticket。
pub struct DirectoryAuthorized<'a> {
    pub(crate) confirmation: DirectorySenderConfirmation<'a>,
    #[cfg(feature = "invitation")]
    /// 保留双方签名，后续 Ticket 交付切片会将其加入传输绑定。
    #[allow(dead_code)]
    pub(crate) approvals: [[u8; 65]; 2],
}

impl DirectoryAuthorized<'_> {
    pub fn check_live(&self) -> Result<(), AdmissionError> {
        let auth = &self.confirmation.auth;
        auth.publication
            .owner
            .registry
            .check_accepted(&auth.session, Instant::now())
            .map_err(Into::into)
    }

    pub const fn summary(&self) -> DirectorySummary {
        self.confirmation.summary
    }

    pub fn abandon(self) -> Result<(), AdmissionError> {
        let auth = &self.confirmation.auth;
        auth.publication
            .owner
            .registry
            .fail_handoff(&auth.session, Instant::now())
            .map_err(Into::into)
    }
}

impl Drop for DirectoryAuthorized<'_> {
    fn drop(&mut self) {
        let auth = &self.confirmation.auth;
        let _ = auth
            .publication
            .owner
            .registry
            .fail_handoff(&auth.session, Instant::now());
    }
}

pub struct DirectoryReceiverConfirmation {
    pub(crate) auth: ReceiverAuthenticated,
    pub(crate) summary: DirectorySummary,
}

impl ReceiverAuthenticated {
    pub fn receive_directory_summary(
        mut self,
        sealed: Sealed,
        max_entries: u64,
        max_files: u64,
        max_total_size_bytes: u64,
        max_manifest_bytes: u64,
    ) -> Result<DirectoryReceiverConfirmation, AdmissionError> {
        check_deadline(self.deadline)?;
        if sealed.ciphertext.len() != DIRECTORY_SUMMARY_BYTES + crate::invitation::TAG_BYTES {
            return Err(Error::Summary.into());
        }
        let plaintext = self.receiver.open_summary(sealed)?;
        let summary = DirectorySummary::decode(
            &plaintext,
            max_entries,
            max_files,
            max_total_size_bytes,
            max_manifest_bytes,
        )?;
        check_deadline(self.deadline)?;
        Ok(DirectoryReceiverConfirmation {
            auth: self,
            summary,
        })
    }
}

impl DirectoryReceiverConfirmation {
    pub fn view(&self) -> Result<DirectoryConfirmationView, AdmissionError> {
        check_deadline(self.auth.deadline)?;
        let context = self.auth.attempt.context();
        Ok(view(context, &context.sender_id, self.summary))
    }

    pub fn decide(
        self,
        sender_approval: &[u8],
        local: impl FnOnce(&DirectoryConfirmationView) -> Decision,
    ) -> Result<([u8; 65], Option<DirectoryReceiverAuthorized>), AdmissionError> {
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
            allow.then_some(DirectoryReceiverAuthorized {
                confirmation: self,
                #[cfg(feature = "invitation")]
                approvals: [previous, frame],
            }),
        ))
    }
}

pub struct DirectoryReceiverAuthorized {
    pub(crate) confirmation: DirectoryReceiverConfirmation,
    #[cfg(feature = "invitation")]
    /// 保留双方签名，后续接收交付切片会使用同一授权记录。
    #[allow(dead_code)]
    pub(crate) approvals: [[u8; 65]; 2],
}

impl DirectoryReceiverAuthorized {
    pub fn view(&self) -> Result<DirectoryConfirmationView, AdmissionError> {
        self.confirmation.view()
    }
}
