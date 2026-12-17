//! Actual CandidateWorker receipt and joined settlement, without a Core retry.
//! This complements, but does not replace, the instrumented recovery fixture.
use super::*;

const RECEIPT_PAYLOAD: usize = 128 * 1024 + 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReceiptMode {
    Complete,
    RegistryRevoke,
    ControlClose,
}

pub(super) fn assert_single_terminal(events: &SenderEvents, complete: bool) {
    let events = events.0.lock().unwrap();
    let terminals: Vec<_> = events
        .iter()
        .filter(|event| event.event.is_terminal())
        .collect();
    assert_eq!(terminals.len(), 1);
    if complete {
        assert!(matches!(terminals[0].event, TransferEventData::Completed));
    } else {
        assert!(matches!(terminals[0].event, TransferEventData::Cancelled));
    }
    assert!(
        events
            .iter()
            .all(|event| event.session_id == terminals[0].session_id)
    );
    drop(events);
}

fn receive_directory(transport: &CandidateOwner, receiver: &WorkerReceiver<'_>, root: &Path) {
    let summary = receiver.summary;
    assert_eq!(summary.file_count, 2);
    assert_eq!(summary.total_size_bytes, (RECEIPT_PAYLOAD + 3) as u64);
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
        retry_policy: sendmer::ReceiveRetryPolicy {
            download_retry_limit: 1,
            ..Default::default()
        },
        ..Default::default()
    };
    let events = Arc::new(SenderEvents::default());
    let (cancel, signal) = tokio::sync::watch::channel(false);
    let lease = transport.share().unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    receiver.live.wire.boundary().unwrap();
    let result = rt
        .block_on(async {
            let transfer = sendmer::receive_expected_directory(
                &receiver.ticket,
                options,
                expected,
                Some(events.clone()),
                Some(signal),
            );
            tokio::pin!(transfer);
            loop {
                tokio::select! {
                    biased;
                    result = &mut transfer => return result,
                    () = tokio::time::sleep(Duration::from_millis(20)) => {
                        if let Err(error) = receiver.live.wire.boundary() {
                            cancel.send_replace(true);
                            let _ = transfer.await;
                            panic!("original control interrupted checked receive: {error:?}");
                        }
                    }
                }
            }
        })
        .unwrap();
    drop(lease);
    assert_eq!(result.file_path, root.join("output/directory"));
    assert_eq!(
        std::fs::read(result.file_path.join("one.bin")).unwrap(),
        vec![0x63; RECEIPT_PAYLOAD],
    );
    assert_eq!(
        std::fs::read(result.file_path.join("two.bin")).unwrap(),
        b"two"
    );
    assert_eq!(
        std::fs::read(root.join("output/keep.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(std::fs::read_dir(root.join("output")).unwrap().count(), 2);
    assert_eq!(std::fs::read_dir(root.join("cache/v1")).unwrap().count(), 0);
    assert_single_terminal(&events, true);
    assert_eq!(transport.shares(), 0);
    assert_eq!(transport.usage(), (1, 0));
}

#[test]
#[ignore = "child-only actual checked directory and original receipt"]
fn registry_worker_receipt_receiver_process() {
    with_worker_receiver(|transport, mut receiver, root| {
        receive_directory(transport, &receiver, root);
        mark(root, "received");
        wait_marker(root, "receipt-ready");
        let live = &mut receiver.live;
        live.wire.boundary().unwrap();
        let receipt = live
            ._negotiated
            .binding
            .sign_receipt(&live._negotiated.attempt.key)
            .unwrap();
        live.wire.send(Kind::DirectoryReceipt, &receipt).unwrap();
        live.wire.boundary().unwrap();
        if root.join("close-after-receipt").is_file() {
            // The sender has received and verified the original signature
            // while the connection is live. Only then close the real Wire.
            wait_marker(root, "receipt-verified");
            drop(receiver);
            assert_eq!(transport.usage(), (0, 0));
            assert_eq!(transport.shares(), 0);
            mark(root, "control-closed");
        } else {
            wait_marker(root, "settled");
        }
        // Receiver's committed result survives sender-side failure.
        assert_eq!(
            std::fs::read(root.join("output/directory/two.bin")).unwrap(),
            b"two"
        );
    });
}

fn close_before_completion(p: &RegisteredPublication, sender: &mut WorkerLive<'_>, root: &Path) {
    mark(root, "receipt-verified");
    wait_marker(root, "control-closed");
    let deadline = Instant::now() + WINDOW;
    loop {
        match sender.wire.boundary() {
            Err(ControlError::Closed) => break,
            Ok(()) => {
                assert!(Instant::now() < deadline, "original control never closed");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(other) => panic!("unexpected original control error: {other:?}"),
        }
    }
    // Closure alone does not mutate the Registry or stop the provider.
    sender
        .owner
        .check(&sender.negotiated.attempt.context)
        .unwrap();
    sender.worker.check_live().unwrap();
    assert_eq!(sender.check_live(), Err(ControlError::Closed));
    // Fail the accepted handoff rather than accepting a verified receipt
    // from a connection that is no longer live at the completion boundary.
    p.registry
        .fail_handoff(&sender.owner.session, Instant::now())
        .unwrap();
    sender.worker.settle().unwrap();
}

pub(super) fn settle_receipt(
    p: &RegisteredPublication,
    sender: &mut WorkerLive<'_>,
    root: &Path,
    mode: ReceiptMode,
) {
    sender.await_slot().unwrap();
    mark(root, "receipt-ready");
    let receipt = sender.wire.receive::<64>(Kind::DirectoryReceipt).unwrap();
    sender.negotiated.binding.verify_receipt(&receipt).unwrap();
    sender.check_live().unwrap();
    let terminal = if mode == ReceiptMode::RegistryRevoke {
        // Only the Registry changes; live control and provider exclude EOF.
        p.registry
            .revoke_owned(&p.publication, Instant::now())
            .unwrap();
        let revoked = RegistryError::Lifecycle(crate::invitation::lifecycle::Error::Revoked);
        assert_eq!(sender.check_live(), Err(registry_error(revoked)));
        assert_eq!(
            p.registry
                .complete_delivery(&sender.owner.session, Instant::now()),
            Err(revoked)
        );
        sender.wire.boundary().unwrap();
        sender.worker.check_live().unwrap();
        sender.worker.settle().unwrap();
        revoked
    } else if mode == ReceiptMode::ControlClose {
        close_before_completion(p, sender, root);
        RegistryError::Lifecycle(crate::invitation::lifecycle::Error::Used)
    } else {
        p.registry
            .complete_delivery(&sender.owner.session, Instant::now())
            .unwrap();
        sender.worker.finish_verified_receipt().unwrap();
        RegistryError::Lifecycle(crate::invitation::lifecycle::Error::Used)
    };
    assert_joined_terminal(p, sender, terminal);
}

// A malformed original receipt cannot complete a recovered Worker. Keep the
// real Wire open so the signature rejection, rather than EOF, determines the
// outcome, and fail the already accepted handoff before cancelling/joining.
#[cfg(all(unix, feature = "cli"))]
pub(super) fn settle_invalid_receipt(
    p: &RegisteredPublication,
    sender: &mut WorkerLive<'_>,
    root: &Path,
) {
    sender.await_slot().unwrap();
    mark(root, "receipt-ready");
    let receipt = sender.wire.receive::<64>(Kind::DirectoryReceipt).unwrap();
    assert_eq!(
        sender.negotiated.binding.verify_receipt(&receipt),
        Err(Error::Identity)
    );
    sender.check_live().unwrap();
    p.registry
        .check_accepted(&sender.owner.session, Instant::now())
        .unwrap();
    // The grant was already consumed by the genuine recovery.
    assert_eq!(
        p.registry
            .grant_resume(&sender.owner.session, Instant::now()),
        Err(RegistryError::Lifecycle(
            crate::invitation::lifecycle::Error::Used
        ))
    );
    p.registry
        .fail_handoff(&sender.owner.session, Instant::now())
        .unwrap();
    sender.worker.settle().unwrap();
    assert_joined_terminal(
        p,
        sender,
        RegistryError::Lifecycle(crate::invitation::lifecycle::Error::Used),
    );
    eprintln!(
        "directory candidate invalid original receipt rejected; live control; cancelled and joined"
    );
}

fn assert_joined_terminal(
    p: &RegisteredPublication,
    sender: &WorkerLive<'_>,
    terminal: RegistryError,
) {
    assert_eq!(
        p.registry
            .check_accepted(&sender.owner.session, Instant::now()),
        Err(terminal)
    );
    assert_eq!(
        p.registry
            .complete_delivery(&sender.owner.session, Instant::now()),
        Err(terminal)
    );
    assert_eq!(
        p.registry
            .grant_resume(&sender.owner.session, Instant::now()),
        Err(terminal)
    );
    // The original worker join completes before either original lease drops.
    assert_eq!(p.transport.shares(), 1);
    assert_eq!(p.transport.usage(), (1, 0));
}

fn scenario(mode: ReceiptMode) {
    let p = RegisteredPublication::new(Duration::from_secs(90));
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("directory");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    std::fs::write(root.path().join("output/keep.txt"), b"unrelated").unwrap();
    std::fs::write(source.join("one.bin"), vec![0x63; RECEIPT_PAYLOAD]).unwrap();
    std::fs::write(source.join("two.bin"), b"two").unwrap();
    if mode == ReceiptMode::ControlClose {
        mark(root.path(), "close-after-receipt");
    }
    let events = Arc::new(SenderEvents::default());
    let mut receiver = Process::spawn_named(
        &p,
        root.path(),
        "receipt::registry_worker_receipt_receiver_process",
    );
    let wire = accept_worker(&p, &mut receiver);
    let mut sender = prepare_worker_sender(&p, wire, source, Some(events.clone())).unwrap();
    receiver.wait_marker(root.path(), "received");
    // Receiver completion alone must not terminate the original sender.
    assert!(
        events
            .0
            .lock()
            .unwrap()
            .iter()
            .all(|event| !event.event.is_terminal())
    );
    settle_receipt(&p, &mut sender, root.path(), mode);
    assert_single_terminal(&events, mode == ReceiptMode::Complete);
    mark(root.path(), "settled");
    receiver.finish();
    drop(sender);
    assert_eq!(p.transport.shares(), 0);
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(
        std::fs::read(root.path().join("output/directory/one.bin")).unwrap(),
        vec![0x63; RECEIPT_PAYLOAD]
    );
    let terminal = if mode == ReceiptMode::RegistryRevoke {
        crate::invitation::lifecycle::Error::Revoked
    } else {
        crate::invitation::lifecycle::Error::Used
    };
    assert_eq!(
        p.registry
            .admit_owned(&p.publication, ([91; 32], [91; 16]), Instant::now())
            .err(),
        Some(RegistryError::Lifecycle(terminal))
    );
    eprintln!(
        "directory_candidate_worker verified_receipt=true registry_revoked={} worker_completed={} receiver_committed=true joined=true control_closed={}",
        mode == ReceiptMode::RegistryRevoke,
        mode == ReceiptMode::Complete,
        mode == ReceiptMode::ControlClose
    );
}

#[test]
fn registry_worker_verified_directory_receipt_completes_joined_worker() {
    scenario(ReceiptMode::Complete);
}

#[test]
fn registry_worker_verified_directory_receipt_revocation_cancels_joined_worker() {
    scenario(ReceiptMode::RegistryRevoke);
}

#[test]
fn registry_worker_verified_directory_receipt_control_close_cancels_joined_worker() {
    scenario(ReceiptMode::ControlClose);
}
