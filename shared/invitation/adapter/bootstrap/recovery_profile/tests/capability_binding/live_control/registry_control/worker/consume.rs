//! Honest directory recovery on the original candidate socket. Only the
//! actual Core attempt can produce evidence. No production protocol path.
use super::*;
use sendmer::{ReceiveRetryPolicy, TransferErrorCode};
use std::future::Future;
use tokio::sync::watch;

mod assertions;
mod provider;
mod receipt;
mod running;

use assertions::{assert_completed, assert_not_resumed};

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
            // Give the stalled recovery fixtures time for their deliberately
            // paced second transfer. The first GET still really times out.
            download_idle_timeout_ms: Some(if Mode::from_root(root).stalls_resume() {
                5000
            } else {
                2000
            }),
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

#[derive(Clone, Copy, Eq, PartialEq)]
enum Mode {
    Complete,
    CompleteReceipt,
    InvalidReceipt,
    RevokeBeforeGrant,
    RevokeAfterGrant,
    DenyGrant,
    InvalidGrant,
    RevokeDuringRecovery,
    SecondTimeout,
}

impl Mode {
    const fn completes(self) -> bool {
        matches!(
            self,
            Self::Complete | Self::CompleteReceipt | Self::InvalidReceipt
        )
    }

    const fn stalls_resume(self) -> bool {
        matches!(self, Self::RevokeDuringRecovery | Self::SecondTimeout)
    }

    const fn marker(self) -> Option<&'static str> {
        match self {
            Self::Complete => None,
            Self::CompleteReceipt => Some("complete-receipt"),
            Self::InvalidReceipt => Some("invalid-receipt"),
            Self::RevokeBeforeGrant => Some("revoke-before-grant"),
            Self::RevokeAfterGrant => Some("revoke-after-grant"),
            Self::DenyGrant => Some("deny-grant"),
            Self::InvalidGrant => Some("invalid-grant"),
            Self::RevokeDuringRecovery => Some("revoke-during-recovery"),
            Self::SecondTimeout => Some("second-timeout"),
        }
    }

    fn from_root(root: &Path) -> Self {
        [
            Self::CompleteReceipt,
            Self::InvalidReceipt,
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

// Capture the evidence together with the original receiver: the request
// constructor cannot accept an externally supplied or swapped capability.
struct EvidencedReceiver<'a> {
    receiver: WorkerReceiver<'a>,
    evidence: sendmer::DirectoryRecoveryEvidence,
}

impl<'a> EvidencedReceiver<'a> {
    fn capture(
        receiver: WorkerReceiver<'a>,
        rt: &tokio::runtime::Runtime,
        root: &Path,
        events: Arc<SenderEvents>,
    ) -> Self {
        let evidence = first_attempt(&receiver, rt, root, events);
        Self { receiver, evidence }
    }

    fn authorize(self) -> Result<GrantedReceiver<'a>, ControlError> {
        let Self {
            mut receiver,
            evidence,
        } = self;
        let live = &mut receiver.live;
        live.wire.boundary()?;
        let binding = &live._negotiated.binding;
        let request = binding.sign_request(&live._negotiated.attempt.key)?;
        live.wire.send(Kind::DirectoryResumeRequest, &request)?;
        let grant = live.wire.receive::<64>(Kind::DirectoryResumeGrant)?;
        binding.verify_grant(&request, &grant)?;
        live.wire.boundary()?;
        Ok(GrantedReceiver { receiver, evidence })
    }
}

// A verified grant still owns the exact original receiver and the
// single-use Core evidence. Any failure drops both together.
struct GrantedReceiver<'a> {
    receiver: WorkerReceiver<'a>,
    evidence: sendmer::DirectoryRecoveryEvidence,
}

impl<'a> GrantedReceiver<'a> {
    fn consume(
        self,
        rt: &tokio::runtime::Runtime,
        events: Arc<dyn EventEmitter>,
    ) -> Result<(WorkerReceiver<'a>, sendmer::ReceiveResult), ControlError> {
        // Check the actual original socket immediately before constructing
        // the second Core future. An already observed disconnect cannot
        // turn a valid prior grant into a new transfer.
        let Self { receiver, evidence } = self;
        receiver.live.wire.boundary()?;
        let (cancel, signal) = watch::channel(false);
        let (result, interruption) = rt.block_on(monitor(
            &receiver.live.wire,
            cancel,
            sendmer::resume_expected_directory(
                &receiver.ticket,
                evidence,
                Some(events),
                Some(signal),
            ),
        ));
        if let Some(error) = interruption {
            return Err(error);
        }
        receiver.live.wire.boundary()?;
        Ok((receiver, result.map_err(|_| ControlError::Core)?))
    }
}

// Test-only barrier: after the sender closes its actual socket, wait for
// the receiver to observe EOF. A file marker alone is never authorization
// or proof of revocation. No claim about an invisible remote Registry change.
fn wait_closed(wire: &CandidateWire<'_>) {
    let deadline = Instant::now() + WINDOW;
    loop {
        match wire.boundary() {
            Ok(()) => {
                assert!(
                    Instant::now() < deadline,
                    "remote control closure not observed"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                assert_eq!(error, ControlError::Closed);
                return;
            }
        }
    }
}

fn receive_and_resume(transport: &CandidateOwner, receiver: WorkerReceiver<'_>, root: &Path) {
    let share = transport.share().unwrap();
    let rt = runtime();
    let mode = Mode::from_root(root);
    let events = Arc::new(SenderEvents::default());
    let evidenced = EvidencedReceiver::capture(receiver, &rt, root, events.clone());
    mark(root, "first-settled");
    wait_marker(root, "cache-inspected");
    let granted = evidenced.authorize();
    let rejection = match mode {
        Mode::RevokeBeforeGrant | Mode::DenyGrant => Some(ControlError::Closed),
        Mode::InvalidGrant => Some(Error::Identity.into()),
        _ => None,
    };
    if let Some(expected) = rejection {
        match granted {
            Err(error) => assert_eq!(error, expected),
            Ok(_) => panic!("unexpected authorization before Core consumption"),
        }
        assert_not_resumed(root, &events);
        drop(share);
        return;
    }
    let granted =
        granted.unwrap_or_else(|error| panic!("original grant verification failed: {error:?}"));
    if mode == Mode::RevokeAfterGrant {
        mark(root, "grant-verified");
        wait_marker(root, "grant-revoked");
        wait_closed(&granted.receiver.live.wire);
        // Exercise exactly the same consuming entry as the positive case;
        // it must reject before creating the second Core future.
        assert!(matches!(
            granted.consume(&rt, events.clone()),
            Err(ControlError::Closed)
        ));
        assert_not_resumed(root, &events);
        drop(share);
        return;
    }
    if mode.stalls_resume() {
        running::receive(granted, &rt, root, events, mode);
        drop(share);
        return;
    }
    let (mut receiver, result) = granted.consume(&rt, events.clone()).unwrap();
    assert_completed(root, &events, &result);
    mark(root, "second-settled");
    if matches!(mode, Mode::CompleteReceipt | Mode::InvalidReceipt) {
        receipt::send(&mut receiver, root, mode == Mode::InvalidReceipt);
    }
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

fn negotiate_fixture<'a>(
    p: &'a RegisteredPublication,
    wire: &mut CandidateWire<'a>,
    provider: &provider::Fixture,
) -> (SessionOwner<'a>, SenderNegotiated<'a>) {
    let (auth, mut owner) = authenticate_registered_session(p, wire).unwrap();
    let delivery = send_directory_with(
        auth,
        wire,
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
    (owner, negotiated)
}

fn registry_used(p: &RegisteredPublication, owner: &SessionOwner<'_>) {
    assert_eq!(
        p.registry.grant_resume(&owner.session, Instant::now()),
        Err(RegistryError::Lifecycle(
            crate::invitation::lifecycle::Error::Used
        ))
    );
}

fn issue_grant(
    mode: Mode,
    p: &RegisteredPublication,
    owner: &SessionOwner<'_>,
    negotiated: &SenderNegotiated<'_>,
    wire: &mut CandidateWire<'_>,
    provider: &provider::Fixture,
) -> Result<(), ControlError> {
    if mode == Mode::InvalidGrant {
        return grant::grant_on_original_with_delivery(
            owner,
            negotiated,
            wire,
            || provider.check_live(),
            |wire| provider.await_slot(wire),
            |wire, mut grant| {
                grant[0] ^= 1;
                wire.send(Kind::DirectoryResumeGrant, &grant)
            },
        );
    }
    grant::grant_on_original(
        owner,
        negotiated,
        wire,
        || provider.check_live(),
        |wire| {
            provider.await_slot(wire)?;
            // Local policy acts only after the real request was verified
            // and the provider slot is idle, before the Registry grant.
            match mode {
                Mode::RevokeBeforeGrant => p.revoke(),
                Mode::DenyGrant => Err(ControlError::ResumeDisabled),
                _ => Ok(()),
            }
        },
    )
}

fn settle_rejected(
    mode: Mode,
    p: &RegisteredPublication,
    owner: SessionOwner<'_>,
    wire: CandidateWire<'_>,
    receiver: &mut Process,
    root: &Path,
    result: Result<(), ControlError>,
) {
    match mode {
        Mode::RevokeBeforeGrant => assert_eq!(
            result,
            Err(registry_error(RegistryError::Lifecycle(
                crate::invitation::lifecycle::Error::Revoked,
            ))),
        ),
        Mode::RevokeAfterGrant => {
            result.unwrap();
            receiver.wait_marker(root, "grant-verified");
            registry_used(p, &owner);
            p.revoke().unwrap();
        }
        Mode::DenyGrant => {
            assert_eq!(result, Err(ControlError::ResumeDisabled));
            // No grant was sent. Terminate the accepted handoff before EOF.
            p.registry
                .fail_handoff(&owner.session, Instant::now())
                .unwrap();
            registry_used(p, &owner);
        }
        Mode::InvalidGrant => {
            result.unwrap();
            registry_used(p, &owner);
            // Wait for actual signature rejection while the original
            // sender socket is still held open; EOF cannot explain it.
            receiver.finish();
            p.registry
                .fail_handoff(&owner.session, Instant::now())
                .unwrap();
            registry_used(p, &owner);
        }
        Mode::Complete
        | Mode::CompleteReceipt
        | Mode::InvalidReceipt
        | Mode::RevokeDuringRecovery
        | Mode::SecondTimeout => unreachable!(),
    }
    if matches!(mode, Mode::RevokeBeforeGrant | Mode::RevokeAfterGrant) {
        assert_eq!(
            p.registry.grant_resume(&owner.session, Instant::now()),
            Err(RegistryError::Lifecycle(
                crate::invitation::lifecycle::Error::Revoked
            ))
        );
    }
    assert_eq!(p.transport.shares(), 1);
    drop(owner);
    drop(wire);
    if mode == Mode::RevokeAfterGrant {
        mark(root, "grant-revoked");
    }
    if mode != Mode::InvalidGrant {
        receiver.finish();
    }
}

fn exercise(mode: Mode) {
    let p = RegisteredPublication::new(Duration::from_secs(90));
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("output")).unwrap();
    std::fs::write(root.path().join("output/keep.txt"), b"unrelated").unwrap();
    if let Some(marker) = mode.marker() {
        mark(root.path(), marker);
    }
    let rt = runtime();
    let provider = rt.block_on(provider::Fixture::new(root.path()));
    let share = p.transport.share().unwrap();
    let mut receiver = Process::spawn_named(
        &p,
        root.path(),
        "consume::registry_directory_honest_receiver_process",
    );
    let mut wire = accept_worker(&p, &mut receiver);
    let (owner, negotiated) = negotiate_fixture(&p, &mut wire, &provider);
    receiver.wait_marker(root.path(), "first-settled");
    provider.await_slot(&wire).unwrap();
    let cache = rt.block_on(provider.inspect(root.path()));
    if mode.stalls_resume() {
        // Numeric cache baseline is test coordination, never authority.
        std::fs::write(
            root.path().join("cache-baseline"),
            cache.verified.to_string(),
        )
        .unwrap();
    }
    mark(root.path(), "cache-inspected");
    let result = issue_grant(mode, &p, &owner, &negotiated, &mut wire, &provider);
    if mode.completes() {
        result.unwrap();
        receiver.wait_marker(root.path(), "second-settled");
        provider.assert_resumed(&cache.missing);
        assert_eq!(p.transport.usage(), (1, 0));
        assert_eq!(p.transport.shares(), 1);
        registry_used(&p, &owner);
        if matches!(mode, Mode::CompleteReceipt | Mode::InvalidReceipt) {
            receipt::settle(
                &p,
                &owner,
                &negotiated,
                &mut wire,
                &provider,
                root.path(),
                mode == Mode::InvalidReceipt,
            );
            provider.assert_resumed(&cache.missing);
        }
        rt.block_on(provider.close());
        mark(root.path(), "settled");
        receiver.finish();
        // The legacy positive case deliberately has no verified receipt.
        // The receipt case has already terminally completed the original session.
        drop(owner);
        drop(wire);
        eprintln!(
            "directory_signed_recovery actual_timeout=true original_grant=true exact_missing_get=true cache_removed=true"
        );
    } else if mode.stalls_resume() {
        result.unwrap();
        running::settle(
            &p,
            owner,
            wire,
            &mut receiver,
            root.path(),
            &provider,
            &cache,
        );
        provider.await_released().unwrap();
        rt.block_on(provider.inspect_interrupted(root.path(), &cache));
        rt.block_on(provider.close());
        eprintln!(
            "directory_signed_recovery actual_timeout=true second_failure={} exact_missing_get=true cache_advanced=true no_third_get=true",
            mode.marker().unwrap()
        );
    } else {
        settle_rejected(mode, &p, owner, wire, &mut receiver, root.path(), result);
        // The data provider remains live after rejection, so an unchanged
        // actual GET trace cannot be explained by provider shutdown.
        provider.check_live().unwrap();
        assert_eq!(rt.block_on(provider.inspect(root.path())), cache);
        rt.block_on(provider.close());
        eprintln!(
            "directory_signed_recovery actual_timeout=true rejection={} no_second_get=true cache_preserved=true",
            mode.marker().unwrap()
        );
    }
    drop(share);
    assert_eq!(p.transport.usage(), (0, 0));
    assert_eq!(p.transport.shares(), 0);
}

#[test]
fn registry_directory_real_timeout_consumes_original_signed_grant() {
    exercise(Mode::Complete);
}

#[test]
fn registry_directory_real_timeout_revoked_before_grant_never_downloads_again() {
    exercise(Mode::RevokeBeforeGrant);
}

#[test]
fn registry_directory_real_timeout_revoked_after_verified_grant_never_downloads_again() {
    exercise(Mode::RevokeAfterGrant);
}

#[test]
fn registry_directory_real_timeout_denied_grant_never_downloads_again() {
    exercise(Mode::DenyGrant);
}

#[test]
fn registry_directory_real_timeout_invalid_grant_never_downloads_again() {
    exercise(Mode::InvalidGrant);
}

#[test]
fn registry_directory_real_timeout_revoked_during_recovery_cancels_second_transfer() {
    exercise(Mode::RevokeDuringRecovery);
}

#[test]
fn registry_directory_real_second_timeout_exhausts_original_signed_grant() {
    exercise(Mode::SecondTimeout);
}

#[test]
fn registry_directory_real_timeout_completes_original_signed_receipt() {
    exercise(Mode::CompleteReceipt);
}
