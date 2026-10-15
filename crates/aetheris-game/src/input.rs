//! Crédito finito por tempo monotônico: um burst não ganha novo orçamento por pacote.
use std::time::Instant;
pub(crate) struct TokenBucket {
    credit: f64,
    capacity: f64,
    rate: f64,
    updated: Instant,
}
impl TokenBucket {
    pub fn new(rate: f64, capacity: f64, now: Instant) -> Self {
        Self {
            credit: capacity,
            capacity,
            rate,
            updated: now,
        }
    }
    pub fn refill(&mut self, now: Instant) {
        self.credit = (self.credit
            + now.saturating_duration_since(self.updated).as_secs_f64() * self.rate)
            .min(self.capacity);
        self.updated = self.updated.max(now);
    }
    pub fn permits(&self, amount: f64) -> bool {
        amount.is_finite() && amount >= 0.0 && amount <= self.credit
    }
    pub fn spend(&mut self, amount: f64) -> bool {
        if !self.permits(amount) {
            return false;
        }
        self.credit -= amount;
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn burst_credit_is_shared_and_refills_from_wall_time_not_packet_count() {
        let now = Instant::now();
        let mut bucket = TokenBucket::new(24.0, 6.0, now);
        for _ in 0..4 {
            assert!(bucket.spend(1.5));
        }
        assert!(!bucket.spend(0.1));
        bucket.refill(now + Duration::from_millis(50));
        assert!(bucket.spend(1.0));
        assert!(!bucket.spend(0.3));
        bucket.refill(now + Duration::from_secs(10));
        assert!(!bucket.spend(6.1));
        assert!(bucket.spend(6.0));
        assert!(!bucket.spend(f64::NAN));
        assert!(!bucket.spend(-1.0));
    }
}
