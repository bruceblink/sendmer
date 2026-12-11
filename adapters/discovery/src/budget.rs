//! Monotonic per-owner budgets. No per-source allocation or catch-up bursts.

use std::time::{Duration, Instant};

const RATE: u128 = 32;
const COST: u128 = 1_000_000_000;
const CAPACITY: u128 = RATE * COST;
pub(super) const REFRESH_INTERVAL: Duration = Duration::from_secs(5);
pub(super) const SEND_INTERVAL: Duration = Duration::from_secs(1);
pub(super) const SEND_COUNT: u8 = 3;

pub(super) struct ReceiveBudget {
    last: Instant,
    credit: u128,
}

impl ReceiveBudget {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            last: now,
            credit: CAPACITY,
        }
    }

    pub(super) fn ready(&mut self, now: Instant) -> bool {
        if let Some(elapsed) = now.checked_duration_since(self.last) {
            self.credit = self
                .credit
                .saturating_add(elapsed.as_nanos().saturating_mul(RATE))
                .min(CAPACITY);
            self.last = now;
        }
        self.credit >= COST
    }

    pub(super) fn consume(&mut self) {
        assert!(self.credit >= COST);
        self.credit -= COST;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exactly_32_initial_credits_then_monotonic_refill() {
        let start = Instant::now();
        let mut budget = ReceiveBudget::new(start);
        for _ in 0..32 {
            assert!(budget.ready(start));
            budget.consume();
        }
        assert!(!budget.ready(start));
        assert!(!budget.ready(start + Duration::from_millis(31)));
        assert!(budget.ready(start + Duration::from_micros(31_250)));
        budget.consume();
        assert!(!budget.ready(start + Duration::from_micros(31_250)));
    }

    #[test]
    fn idle_or_clock_regression_cannot_create_unbounded_credit() {
        let start = Instant::now();
        let mut budget = ReceiveBudget::new(start);
        let later = start + Duration::from_secs(3600);
        for _ in 0..32 {
            assert!(budget.ready(later));
            budget.consume();
        }
        assert!(!budget.ready(start));
        assert!(!budget.ready(later));
        assert!(budget.ready(later + Duration::from_secs(1)));
        for _ in 0..32 {
            assert!(budget.ready(later + Duration::from_secs(1)));
            budget.consume();
        }
        assert!(!budget.ready(later + Duration::from_secs(1)));
    }
}
