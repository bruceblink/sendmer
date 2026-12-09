//! Manual resource sample of the actual admitted KSF. No user inputs,
//! passwords or network credentials are accepted or reported.
use super::{DEFAULT_TTL, Fault, Gate, Registry};
use crate::lifecycle::registry::{KSF_MEMORY_KIB, Limits};
use std::sync::Barrier;
use std::time::Instant;

#[test]
#[ignore = "manual isolated KSF resource characterization"]
fn ksf_resource_sample() {
    let workers = std::env::var("SENDMER_PAKE_RESOURCE_WORKERS")
        .unwrap_or_default()
        .parse::<usize>()
        .expect("choose 0, 1 or 2 workers");
    assert!(workers <= 2);
    let now = Instant::now();
    let registry = Registry::new(now, Limits::default()).unwrap();
    let contexts: Vec<_> = (1..=3)
        .map(|n| {
            let mut context = crate::sample_context();
            context.invitation_id = [n; 16];
            registry
                .register(context.invitation_id, now, DEFAULT_TTL)
                .unwrap();
            context
        })
        .collect();

    // Reserve capacity before releasing any KSF work. A rejected third
    // admission does not compute a scalar. The idle sample allocates none.
    let admitted: Vec<_> = contexts[..workers]
        .iter()
        .map(|context| (context, Gate::admit(&registry, context, now).unwrap()))
        .collect();
    if workers == 2 {
        assert!(matches!(
            Gate::admit(&registry, &contexts[2], now),
            Err(Fault::Authorization)
        ));
    }
    let barrier = Barrier::new(workers + 1);
    let (wall_us, worker_us) = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for (context, mut gate) in admitted {
            let barrier = &barrier;
            handles.push(scope.spawn(move || {
                barrier.wait();
                let start = Instant::now();
                let scalar = crate::password_scalar(b"synthetic test words", context).unwrap();
                let elapsed = start.elapsed().as_micros();
                drop(scalar);
                gate.failed_authentication().unwrap();
                elapsed
            }));
        }
        let start = Instant::now();
        barrier.wait();
        let elapsed: Vec<_> = handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect();
        (start.elapsed().as_micros(), elapsed)
    });
    // All worker reservations must have settled before this admission.
    let mut fresh = Gate::admit(&registry, &contexts[2], Instant::now()).unwrap();
    fresh.failed_authentication().unwrap();
    let times = worker_us.iter().map(u128::to_string).collect::<Vec<_>>();
    println!(
        "ksf_sample workers={workers} reserved_kib={} wall_us={wall_us} worker_us={}",
        workers * KSF_MEMORY_KIB as usize,
        if times.is_empty() {
            "-".to_owned()
        } else {
            times.join(",")
        },
    );
}
