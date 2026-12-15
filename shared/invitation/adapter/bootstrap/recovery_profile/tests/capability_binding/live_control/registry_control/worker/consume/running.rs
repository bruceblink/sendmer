//! Real second Core transfer revoked while the original provider is busy.
//! All coordination is test-only. Only the actual Wire can cancel the Core.
use super::assertions::{assert_cancelled, assert_uncommitted};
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
    assert!(matches!(
        granted.consume(rt, gate.clone()),
        Err(ControlError::Closed)
    ));
    assert!(gate.observed.load(Ordering::Acquire));
    assert_cancelled(&events, baseline);
    assert_uncommitted(root);
    mark(root, "second-settled");
}

pub(super) fn revoke(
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
    p.revoke().unwrap();
    assert_eq!(
        p.registry.grant_resume(&owner.session, Instant::now()),
        Err(RegistryError::Lifecycle(
            crate::invitation::lifecycle::Error::Revoked
        ))
    );
    // Close original control while leaving the actual provider available.
    // Child must observe actual EOF and cancel the active Core.
    drop(owner);
    drop(wire);
    receiver.finish();
}
