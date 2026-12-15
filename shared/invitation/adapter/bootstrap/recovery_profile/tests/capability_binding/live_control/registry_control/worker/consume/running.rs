//! Real second Core transfer interrupted while the original provider is busy.
//! All coordination is test-only. Only the actual Wire can cancel the Core;
//! otherwise the stalled transfer must reach its actual idle timeout.
use super::assertions::{assert_interrupted, assert_uncommitted};
use super::*;

struct RunningEvents {
    events: Arc<SenderEvents>,
    root: PathBuf,
    baseline: u64,
    observed: AtomicBool,
}

impl EventEmitter for RunningEvents {
    fn emit(&self, event: &TransferEventEnvelope) {
        self.events.emit(event);
        if let TransferEventData::Progress {
            processed, total, ..
        } = event.event
            && event.phase == TransferPhase::Transferring
            && processed >= self.baseline + 128 * 1024
            && processed < total
            && !self.observed.swap(true, Ordering::AcqRel)
        {
            // This barrier proves new transfer progress beyond the
            // independently inspected initial cache, not an authorization.
            mark(&self.root, "resume-progress");
        }
    }
}

pub(super) fn receive(
    granted: GrantedReceiver<'_>,
    rt: &tokio::runtime::Runtime,
    root: &Path,
    events: Arc<SenderEvents>,
    mode: Mode,
) {
    let baseline = std::fs::read_to_string(root.join("cache-baseline"))
        .unwrap()
        .parse::<u64>()
        .unwrap();
    let gate = Arc::new(RunningEvents {
        events: events.clone(),
        root: root.to_owned(),
        baseline,
        observed: AtomicBool::new(false),
    });
    // Same consuming entry as successful recovery. Original Wire monitoring
    // sends cancellation and awaits actual Core settlement; no marker cancels.
    let expected = if mode == Mode::SecondTimeout {
        ControlError::Core
    } else {
        ControlError::Closed
    };
    match granted.consume(rt, gate.clone()) {
        Err(error) => assert_eq!(error, expected),
        Ok(_) => panic!("unexpected successful second transfer"),
    }
    assert!(gate.observed.load(Ordering::Acquire));
    assert_interrupted(&events, baseline, mode);
    assert_uncommitted(root);
    mark(root, "second-settled");
}

pub(super) fn settle(
    p: &RegisteredPublication,
    owner: SessionOwner<'_>,
    wire: CandidateWire<'_>,
    receiver: &mut Process,
    root: &Path,
    provider: &provider::Fixture,
    cache: &provider::CacheSnapshot,
) {
    receiver.wait_marker(root, "resume-progress");
    receiver.wait_marker(root, "resume-provider-stalled");
    wire.boundary().unwrap();
    provider.check_live().unwrap();
    provider.assert_resumed(&cache.missing);
    provider.assert_busy();
    registry_used(p, &owner);
    assert_eq!(p.transport.usage(), (1, 0));
    assert_eq!(p.transport.shares(), 1);
    if Mode::from_root(root) == Mode::SecondTimeout {
        // Keep sender control and the actual provider alive through the
        // second idle timeout; only the Core error can end consumption.
        receiver.finish();
        registry_used(p, &owner);
        p.registry
            .fail_handoff(&owner.session, Instant::now())
            .unwrap();
        registry_used(p, &owner);
        drop(owner);
        drop(wire);
    } else {
        p.revoke().unwrap();
        assert_eq!(
            p.registry.grant_resume(&owner.session, Instant::now()),
            Err(RegistryError::Lifecycle(
                crate::invitation::lifecycle::Error::Revoked
            ))
        );
        // Close original control while leaving the actual provider alive.
        // Child must observe actual EOF and cancel the active Core.
        drop(owner);
        drop(wire);
        receiver.finish();
    }
}
