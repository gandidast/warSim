use serde::{Deserialize, Serialize};

/// Deterministic SplitMix64 PRNG for reproducible maps and headless simulation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimRng {
    state: u64,
}

impl SimRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn state(&self) -> u64 {
        self.state
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Returns a uniform f32 in `[0.0, 1.0)`.
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        // Use top 24 bits for exact IEEE 754 precision.
        let bits = self.next_u64() >> 40;
        (bits as f32) * (1.0 / (1u64 << 24) as f32)
    }

    /// Returns a uniform f32 in `[min, max)`.
    #[inline]
    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        min + self.next_f32() * (max - min)
    }

    /// Returns a uniform usize in `[0, upper)`. Returns 0 if `upper == 0`.
    #[inline]
    pub fn range_usize(&mut self, upper: usize) -> usize {
        if upper == 0 {
            return 0;
        }
        (self.next_u64() as usize) % upper
    }

    /// Returns true with probability `p` clamped to `[0.0, 1.0]`.
    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.next_f32() < p.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_sequence() {
        let mut a = SimRng::new(42);
        let mut b = SimRng::new(42);
        let mut c = SimRng::new(43);

        for _ in 0..64 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        let seq_a: Vec<u64> = (0..8).map(|_| a.next_u64()).collect();
        let seq_c: Vec<u64> = (0..8).map(|_| c.next_u64()).collect();
        assert_ne!(seq_a, seq_c);
    }

    #[test]
    fn float_and_range_bounds() {
        let mut rng = SimRng::new(1337);
        for _ in 0..1000 {
            let v = rng.next_f32();
            assert!((0.0..1.0).contains(&v));
            let r = rng.range_f32(-5.0, 12.5);
            assert!((-5.0..12.5).contains(&r));
            let i = rng.range_usize(17);
            assert!(i < 17);
        }
        assert_eq!(rng.range_usize(0), 0);
    }
}
