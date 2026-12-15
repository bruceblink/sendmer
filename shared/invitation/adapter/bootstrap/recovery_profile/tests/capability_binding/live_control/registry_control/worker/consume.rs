//! Honest directory recovery on the original candidate socket. Only the
//! actual Core attempt can produce evidence. No production protocol path.
use super::*;
use sendmer::{ReceiveRetryPolicy, TransferErrorCode};
use std::future::Future;
use tokio::sync::watch;

mod provider;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

// Keep the original control lease alive throughout both calls and await
// actual Core cleanup even if the socket is revoked, closed or expires.
async fn monitor<F: Future>(
    wire: &CandidateWire<'_>,
    cancel: watch::Sender<bool>,
    transfer: F,
) -> (F::Output, Option<ControlError>) {
    tokio::pin!(transfer);
    loop {
        tokio::select! {
            biased;
            result = &mut transfer => return (result, None),
            () = tokio::time::sleep(Duration::from_millis(20)) => {
                if let Err(error) = wire.boundary() {
                    cancel.send_replace(true);
                    return (transfer.await, Some(error));
                }
            }
        }
    }
}

fn first_attempt(
    receiver: &WorkerReceiver<'_>,
    rt: &tokio::runtime::Runtime,
    root: &Path,
    events: Arc<SenderEvents>,
) -> sendmer::DirectoryRecoveryEvidence {
    let summary = receiver.summary;
    let expected = ReceiveDirectoryExpectation {
        root_hash: summary.payload_root_digest,
        entry_count: summary.entry_count,
        file_count: summary.file_count,
        total_size_bytes: summary.total_size_bytes,
        manifest_bytes: summary.manifest_bytes,
        manifest_digest: summary.manifest_digest,
    };
    let options = ReceiveOptions {
        output_dir: Some(root.join("output")),
        receive_cache: Some(ReceiveCacheOptions::new(root.join("cache"))),
        relay_mode: RelayModeOption::Disabled,
        magic_ipv4_addr: Some("127.0.0.1:0".parse().unwrap()),
        retry_policy: ReceiveRetryPolicy {
            download_retry_limit: 1,
            download_idle_timeout_ms: Some(2000),
            metadata_timeout_ms: Some(15000),
            connect_timeout_ms: Some(10000),
            ..Default::default()
        },
        ..Default::default()
    };
    let (cancel, signal) = watch::channel(false);
    receiver.live.wire.boundary().unwrap();
    let ((result, evidence), interrupted) = rt.block_on(monitor(
        &receiver.live.wire,
        cancel,
        sendmer::receive_expected_directory_recoverable(
            &receiver.ticket,
            options,
            expected,
            Some(events.clone()),
            Some(signal),
        ),
    ));
    assert!(interrupted.is_none(), "interrupted control cannot recover");
    assert!(result.is_err(), "must fail before saving");
    receiver.live.wire.boundary().unwrap();
    let events = events.0.lock().unwrap();
    let terminals: Vec<_> = events
        .iter()
        .filter(|event| event.event.is_terminal())
        .collect();
    assert_eq!(terminals.len(), 1);
    assert!(
        matches!(&terminals[0].event, TransferEventData::Failed { error }
        if error.code == TransferErrorCode::Timeout && error.phase == TransferPhase::Transferring && error.retryable)
    );
    drop(events);
    assert!(!root.join("output/directory").exists());
    evidence.expect("actual strictly settled Core idle-timeout evidence")
}

fn receive_and_resume(transport: &CandidateOwner, mut receiver: WorkerReceiver<'_>, root: &Path) {
    let share = transport.share().unwrap();
    let rt = runtime();
    let events = Arc::new(SenderEvents::default());
    // Obtain the non-cloneable capability only from this original Core call.
    let evidence = first_attempt(&receiver, &rt, root, events.clone());
    mark(root, "first-settled");
    // Parent independently opens the actual released cache and reads missing GET.
    wait_marker(root, "cache-inspected");
    let live = &mut receiver.live;
    live.wire.boundary().unwrap();
    let binding = &live._negotiated.binding;
    let request = binding.sign_request(&live._negotiated.attempt.key).unwrap();
    live.wire
        .send(Kind::DirectoryResumeRequest, &request)
        .unwrap();
    let grant = live.wire.receive::<64>(Kind::DirectoryResumeGrant).unwrap();
    binding.verify_grant(&request, &grant).unwrap();
    live.wire.boundary().unwrap();
    let (cancel, signal) = watch::channel(false);
    let (result, interruption) = rt.block_on(monitor(
        &live.wire,
        cancel,
        sendmer::resume_expected_directory(
            &receiver.ticket,
            evidence,
            Some(events.clone()),
            Some(signal),
        ),
    ));
    assert!(interruption.is_none());
    live.wire.boundary().unwrap();
    let result = result.unwrap();
    assert_eq!(result.file_path, root.join("output/directory"));
    assert_eq!(
        std::fs::read(root.join("output/directory/first.bin")).unwrap(),
        b"two"
    );
    assert_eq!(
        std::fs::read(root.join("output/directory/nested/second.bin")).unwrap(),
        vec![0x63; PAYLOAD]
    );
    assert_eq!(
        std::fs::read(root.join("output/keep.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(std::fs::read_dir(root.join("cache/v1")).unwrap().count(), 0);
    {
        let events = events.0.lock().unwrap();
        let terminals: Vec<_> = events
            .iter()
            .filter(|event| event.event.is_terminal())
            .collect();
        assert_eq!(terminals.len(), 2);
        assert_ne!(terminals[0].session_id, terminals[1].session_id);
        assert!(matches!(terminals[1].event, TransferEventData::Completed));
        drop(events);
    }
    // This marker coordinates tests; it is not a network receipt.
    mark(root, "second-settled");
    wait_marker(root, "settled");
    assert_eq!(transport.usage(), (1, 0));
    assert_eq!(transport.shares(), 1);
    drop(share);
    drop(receiver);
}

#[test]
#[ignore = "child-only independent honest directory receiver"]
fn registry_directory_honest_receiver_process() {
    with_worker_receiver(receive_and_resume);
}

#[test]
fn registry_directory_real_timeout_consumes_original_signed_grant() {
    let p = RegisteredPublication::new(Duration::from_secs(90));
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    std::fs::write(root.path().join("output/keep.txt"), b"unrelated").unwrap();
    let rt = runtime();
    let provider = rt.block_on(provider::Fixture::new(root.path()));
    let share = p.transport.share().unwrap();
    let mut receiver = Process::spawn_named(
        &p,
        root.path(),
        "consume::registry_directory_honest_receiver_process",
    );
    let mut wire = accept_worker(&p, &mut receiver);
    let (auth, mut owner) = authenticate_registered_session(&p, &mut wire).unwrap();
    let delivery = send_directory_with(
        auth,
        &mut wire,
        provider.summary,
        provider.ticket.to_string().as_bytes(),
        true,
        |context, step| owner.transition(context, step),
    )
    .unwrap();
    let offered = delivery.offer(true).unwrap();
    wire.send(Kind::CapabilityOffer, &offered.record).unwrap();
    let reply = wire.receive::<RECORD_BYTES>(Kind::CapabilityReply).unwrap();
    let negotiated = offered.accept(&reply).unwrap().unwrap();
    owner.check(&negotiated.attempt.context).unwrap();
    wire.boundary().unwrap();
    receiver.wait_marker(root.path(), "first-settled");
    provider.await_slot(&wire).unwrap();
    let missing = rt.block_on(provider.inspect(root.path()));
    mark(root.path(), "cache-inspected");
    grant::grant_on_original(
        &owner,
        &negotiated,
        &mut wire,
        || provider.check_live(),
        |wire| provider.await_slot(wire),
    )
    .unwrap();
    receiver.wait_marker(root.path(), "second-settled");
    provider.assert_resumed(&missing);
    assert_eq!(p.transport.usage(), (1, 0));
    assert_eq!(p.transport.shares(), 1);
    assert_eq!(
        p.registry.grant_resume(&owner.session, Instant::now()),
        Err(RegistryError::Lifecycle(
            crate::invitation::lifecycle::Error::Used
        ))
    );
    rt.block_on(provider.close());
    mark(root.path(), "settled");
    receiver.finish();
    // No verified receipt in this test-only slice; do NOT mark delivery complete.
    drop(owner);
    drop(wire);
    drop(share);
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(p.transport.shares(), 0);
    eprintln!(
        "directory_signed_recovery actual_timeout=true original_grant=true exact_missing_get=true cache_removed=true"
    );
}
