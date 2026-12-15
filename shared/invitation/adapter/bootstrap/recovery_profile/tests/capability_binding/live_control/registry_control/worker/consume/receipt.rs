//! Original purpose-6 receipt on the same test candidate control socket.
//! The root-only real provider fixture is not CandidateWorker.

use super::*;

pub(super) fn send(receiver: &mut WorkerReceiver<'_>, root: &Path, invalid: bool) {
    // Called only after the real consuming Core call and output checks.
    // Let the sender observe the idle slot and original control boundary
    // before sending a frame; the marker is coordination, not authority.
    wait_marker(root, "receipt-ready");
    let live = &mut receiver.live;
    live.wire.boundary().unwrap();
    let mut receipt = live
        ._negotiated
        .binding
        .sign_receipt(&live._negotiated.attempt.key)
        .unwrap();
    if invalid {
        receipt[0] ^= 1;
    }
    live.wire.send(Kind::DirectoryReceipt, &receipt).unwrap();
    live.wire.boundary().unwrap();
}

pub(super) fn settle(
    p: &RegisteredPublication,
    owner: &SessionOwner<'_>,
    negotiated: &SenderNegotiated<'_>,
    wire: &mut CandidateWire<'_>,
    provider: &provider::Fixture,
    root: &Path,
    invalid: bool,
) {
    provider.await_slot(wire).unwrap();
    owner.check(&negotiated.attempt.context).unwrap();
    wire.boundary().unwrap();
    registry_used(p, owner);
    mark(root, "receipt-ready");
    let receipt = wire.receive::<64>(Kind::DirectoryReceipt).unwrap();
    let verified = negotiated.binding.verify_receipt(&receipt);
    if invalid {
        assert_eq!(verified, Err(Error::Identity));
        // A signature rejection, not EOF, decides the sender outcome.
        owner.check(&negotiated.attempt.context).unwrap();
        wire.boundary().unwrap();
        provider.check_live().unwrap();
        p.registry
            .check_accepted(&owner.session, Instant::now())
            .unwrap();
        p.registry
            .fail_handoff(&owner.session, Instant::now())
            .unwrap();
        assert_terminal(p, owner);
        eprintln!(
            "directory_signed_receipt invalid_signature=true original_control_live=true handoff_failed=true"
        );
        return;
    }
    verified.unwrap();
    owner.check(&negotiated.attempt.context).unwrap();
    wire.boundary().unwrap();
    provider.check_live().unwrap();
    p.registry
        .complete_delivery(&owner.session, Instant::now())
        .unwrap();
    assert_terminal(p, owner);
    eprintln!(
        "directory_signed_receipt original_purpose=true provider_idle=true registry_completed=true repeat_completion_rejected=true"
    );
}

fn assert_terminal(p: &RegisteredPublication, owner: &SessionOwner<'_>) {
    let used = Err(RegistryError::Lifecycle(
        crate::invitation::lifecycle::Error::Used,
    ));
    assert_eq!(
        p.registry.check_accepted(&owner.session, Instant::now()),
        used
    );
    assert_eq!(
        p.registry.complete_delivery(&owner.session, Instant::now()),
        used
    );
    registry_used(p, owner);
}

#[test]
fn registry_directory_real_timeout_rejects_invalid_original_receipt() {
    exercise(Mode::InvalidReceipt);
}
