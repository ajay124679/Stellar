//! Exponential backoff with jitter, for "Steam isn't up yet" and reconnects.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Backoff {
    initial: Duration,
    max: Duration,
    factor: f64,
    jitter: f64,
    current: Duration,
    seed: u64,
}

impl Backoff {
    pub fn new(initial: Duration, max: Duration) -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            | 1;
        Self {
            initial,
            max,
            factor: 2.0,
            jitter: 0.2,
            current: initial,
            seed,
        }
    }

    /// The next delay; grows geometrically up to `max`, ±20 % jitter so that
    /// several Stellar instances (or a restart loop) never synchronise.
    pub fn next_delay(&mut self) -> Duration {
        let base = self.current;
        self.current =
            Duration::from_secs_f64((base.as_secs_f64() * self.factor).min(self.max.as_secs_f64()));
        let r = self.rand_unit() * 2.0 - 1.0; // [-1, 1)
        Duration::from_secs_f64((base.as_secs_f64() * (1.0 + r * self.jitter)).max(0.0))
    }

    /// Call after a healthy connection so the next outage retries quickly.
    pub fn reset(&mut self) {
        self.current = self.initial;
    }

    fn rand_unit(&mut self) -> f64 {
        // xorshift64*: plenty for jitter, avoids a `rand` dependency.
        self.seed ^= self.seed >> 12;
        self.seed ^= self.seed << 25;
        self.seed ^= self.seed >> 27;
        (self.seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new(Duration::from_millis(250), Duration::from_secs(10))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_caps_and_resets() {
        let mut b = Backoff::new(Duration::from_millis(100), Duration::from_millis(1000));
        let delays: Vec<u128> = (0..8).map(|_| b.next_delay().as_millis()).collect();
        assert!((80..=120).contains(&delays[0]), "{delays:?}");
        assert!((160..=240).contains(&delays[1]), "{delays:?}");
        assert!(
            delays[6] <= 1200 && delays[7] >= 800,
            "capped at max ± jitter: {delays:?}"
        );
        b.reset();
        assert!(b.next_delay() <= Duration::from_millis(120));
    }
}
