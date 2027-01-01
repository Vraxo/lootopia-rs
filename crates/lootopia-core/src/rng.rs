//! Seeded RNG for deterministic worldgen.
//!
//! World geometry must never use unseeded randomness: the same seed must
//! produce the same island on client, server and bots. Gameplay jitter
//! (bot aim, audio variation) may use `rand::thread_rng` elsewhere.

use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

/// Deterministic RNG wrapper around ChaCha8.
pub struct Rng {
    inner: ChaCha8Rng,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self { inner: ChaCha8Rng::seed_from_u64(seed) }
    }

    pub fn next_f32(&mut self) -> f32 {
        use rand::RngCore;
        let mut bytes = [0u8; 4];
        self.inner.fill_bytes(&mut bytes);
        let v = u32::from_le_bytes(bytes);
        (v as f32) / (u32::MAX as f32)
    }

    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + self.next_f32() * (max - min)
    }

    pub fn range_usize(&mut self, min: usize, max: usize) -> usize {
        if max <= min {
            return min;
        }
        (min as f32 + self.next_f32() * (max - min) as f32) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_f32(), b.next_f32());
        }
    }

    #[test]
    fn different_seeds_differ() {
        let mut a = Rng::new(1);
        let mut b = Rng::new(2);
        assert_ne!(a.next_f32(), b.next_f32());
    }
}
