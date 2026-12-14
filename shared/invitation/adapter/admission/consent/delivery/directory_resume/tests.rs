use super::*;
use crate::invitation::{
    admission::{AdmissionOwner, PublishedInvitation, consent::Decision},
    lifecycle::DEFAULT_TTL,
};
use sendmer::{EntryType, RelayModeOption, SendHandle, SendOptions};
use std::time::Duration;

async fn prepared_directory(root: &tempfile::TempDir) -> SendHandle {
    let source = root.path().join("directory");
    std::fs::create_dir_all(source.join("empty")).unwrap();
    std::fs::write(source.join("one.bin"), b"one").unwrap();
    std::fs::write(source.join("two.bin"), b"two").unwrap();
    sendmer::send_handle(
        source,
        SendOptions {
            relay_mode: RelayModeOption::Disabled,
            manifest_mode: true,
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

fn approved_directory<'a>(
    publication: &'a PublishedInvitation<'_>,
    handle: &SendHandle,
) -> (DirectorySenderDelivery<'a>, DirectoryOpenedTicket) {
    use crate::invitation::admission::consent::tests::authenticate;
    let prepared = handle.manifest_summary().unwrap();
    assert_eq!(prepared.root_kind, EntryType::Directory);
    assert_eq!(prepared.file_count, handle.file_count());
    assert_eq!(prepared.total_size_bytes, handle.size());
    let summary = DirectorySummary {
        entry_count: prepared.entry_count,
        file_count: prepared.file_count,
        total_size_bytes: prepared.total_size_bytes,
        manifest_bytes: prepared.manifest_bytes,
        manifest_digest: prepared.manifest_digest,
        payload_root_digest: *handle.hash().as_bytes(),
    };
    let (sender, receiver) = authenticate(publication);
    let (sealed, sender) = sender.prepare_directory_summary(summary).unwrap();
    let receiver = receiver
        .receive_directory_summary(sealed, 8, 4, 1024, 8 * 1024 * 1024)
        .unwrap();
    let (a, sender) = sender
        .decide(|view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();
    let (b, receiver) = receiver
        .decide(&a, |view| {
            assert_eq!(view.summary, summary);
            Decision::Allow
        })
        .unwrap();
    let authorization = sender.unwrap().authorize(&b).unwrap();
    let ticket = Zeroizing::new(handle.ticket().to_string());
    let (envelope, sender) = authorization.seal_ticket(ticket.as_bytes()).unwrap();
    let opened = receiver.unwrap().open_ticket(envelope).unwrap();
    assert_eq!(opened.summary(), summary);
    assert!(opened.ticket().unwrap() == ticket.as_str());
    (sender, opened)
}

#[tokio::test]
async fn directory_resume_authorization_original_session_and_one_grant() {
    let root = tempfile::tempdir().unwrap();
    let handle = prepared_directory(&root).await;
    let owner = AdmissionOwner::new().unwrap();
    let publication = owner.publish(53318).unwrap();
    let (sender, opened) = approved_directory(&publication, &handle);
    // Even a valid old-purpose signature from this exact receiver and
    // original approved transcript is not a directory resume request.
    let old_request = opened
        .attempt
        .sign_resume_request(&opened.binding.resume_parts(&[]));
    let pending = opened
        .begin_directory_resume_candidate(LocalPolicy::Enabled)
        .unwrap();

    let other = owner.publish(53319).unwrap();
    let (other_sender, other_opened) = approved_directory(&other, &handle);
    let other_pending = other_opened
        .begin_directory_resume_candidate(LocalPolicy::Enabled)
        .unwrap();

    let request = *pending.request();
    assert!(matches!(
        sender.grant_directory_resume_candidate(LocalPolicy::Disabled, &request),
        Err(AdmissionError::State)
    ));
    let mut forged = request;
    forged[0] ^= 1;
    for invalid in [
        &forged[..],
        &other_pending.request()[..],
        &request[..63],
        &old_request[..],
    ] {
        assert!(matches!(
            sender.grant_directory_resume_candidate(LocalPolicy::Enabled, invalid),
            Err(AdmissionError::Crypto(Error::Identity))
        ));
    }
    let barrier = std::sync::Barrier::new(2);
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            barrier.wait();
            sender.grant_directory_resume_candidate(LocalPolicy::Enabled, &request)
        });
        let b = scope.spawn(|| {
            barrier.wait();
            sender.grant_directory_resume_candidate(LocalPolicy::Enabled, &request)
        });
        (a.join().unwrap(), b.join().unwrap())
    });
    let grant = match (a, b) {
        (Ok(grant), Err(AdmissionError::Used)) | (Err(AdmissionError::Used), Ok(grant)) => grant,
        _ => panic!("exactly one original-session grant must succeed"),
    };
    assert!(matches!(
        sender.grant_directory_resume_candidate(LocalPolicy::Enabled, &request),
        Err(AdmissionError::Used)
    ));
    assert_eq!(sender.check_live(), Ok(()));
    assert!(matches!(
        other_pending.verify(grant.bytes()),
        Err(AdmissionError::Crypto(Error::Identity))
    ));
    drop(other_sender);
    assert_eq!(other.revoke(), Err(AdmissionError::Used));

    let verified = pending.verify(grant.bytes()).unwrap();
    sender.complete(&verified.receipt().unwrap()).unwrap();
    assert_eq!(publication.revoke(), Err(AdmissionError::Used));
    handle.cancel().await.unwrap();
}

#[tokio::test]
async fn directory_resume_authorization_rejects_revoked_and_expired_sessions() {
    let root = tempfile::tempdir().unwrap();
    let handle = prepared_directory(&root).await;
    for expire in [false, true] {
        let owner = AdmissionOwner::new().unwrap();
        let publication = owner.publish(53318).unwrap();
        let (sender, opened) = approved_directory(&publication, &handle);
        let pending = opened
            .begin_directory_resume_candidate(LocalPolicy::Enabled)
            .unwrap();
        let expected = if expire {
            let error = publication
                .owner
                .registry
                .revoke_owned(
                    &publication.publication,
                    Instant::now() + DEFAULT_TTL + Duration::from_secs(1),
                )
                .unwrap_err();
            assert_eq!(AdmissionError::from(error), AdmissionError::Expired);
            AdmissionError::Expired
        } else {
            publication.revoke().unwrap();
            AdmissionError::Revoked
        };
        assert!(
            matches!(sender.grant_directory_resume_candidate(LocalPolicy::Enabled, pending.request()),
            Err(error) if error == expected)
        );
        assert_eq!(sender.check_live(), Err(expected));
    }
    handle.cancel().await.unwrap();
}

#[tokio::test]
async fn directory_resume_authorization_failed_or_expired_grant_cannot_reissue() {
    let root = tempfile::tempdir().unwrap();
    let handle = prepared_directory(&root).await;
    for expire in [false, true] {
        let owner = AdmissionOwner::new().unwrap();
        let publication = owner.publish(53318).unwrap();
        let (sender, opened) = approved_directory(&publication, &handle);
        let mut pending = opened
            .begin_directory_resume_candidate(LocalPolicy::Enabled)
            .unwrap();
        let request = *pending.request();
        let grant = sender
            .grant_directory_resume_candidate(LocalPolicy::Enabled, &request)
            .unwrap();
        let mut bytes = *grant.bytes();
        let expected = if expire {
            // Only the test owner can move the receiver's local deadline.
            pending.opened.deadline = Instant::now();
            AdmissionError::Expired
        } else {
            bytes[0] ^= 1;
            AdmissionError::Crypto(Error::Identity)
        };
        assert!(matches!(pending.verify(&bytes), Err(error) if error == expected));
        assert!(matches!(
            sender.grant_directory_resume_candidate(LocalPolicy::Enabled, &request),
            Err(AdmissionError::Used)
        ));
        drop(sender);
        assert_eq!(publication.revoke(), Err(AdmissionError::Used));
    }
    handle.cancel().await.unwrap();
}

#[tokio::test]
async fn directory_resume_authorization_receiver_opt_in_and_post_grant_revocation() {
    let root = tempfile::tempdir().unwrap();
    let handle = prepared_directory(&root).await;
    let owner = AdmissionOwner::new().unwrap();
    let denied = owner.publish(53318).unwrap();
    let (sender, opened) = approved_directory(&denied, &handle);
    assert!(matches!(
        opened.begin_directory_resume_candidate(LocalPolicy::Disabled),
        Err(AdmissionError::State)
    ));
    drop(sender);
    assert_eq!(denied.revoke(), Err(AdmissionError::Used));

    let publication = owner.publish(53319).unwrap();
    let (sender, opened) = approved_directory(&publication, &handle);
    let pending = opened
        .begin_directory_resume_candidate(LocalPolicy::Enabled)
        .unwrap();
    let request = *pending.request();
    let grant = sender
        .grant_directory_resume_candidate(LocalPolicy::Enabled, &request)
        .unwrap();
    publication.revoke().unwrap();
    assert!(matches!(
        sender.grant_directory_resume_candidate(LocalPolicy::Enabled, &request),
        Err(AdmissionError::Revoked)
    ));
    // Offline cryptographic verification cannot observe a remote revocation.
    // Real control/worker liveness will be a separate prerequisite to Core.
    let verified = pending.verify(grant.bytes()).unwrap();
    assert_eq!(
        sender.complete(&verified.receipt().unwrap()),
        Err(AdmissionError::Revoked)
    );
    handle.cancel().await.unwrap();
}
