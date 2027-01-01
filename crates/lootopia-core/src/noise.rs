//! Value noise + fBm (deterministic, hash-based).
//!
//! Matches the TypeScript `valueNoise2D`/`fbm2D` semantics closely enough
//! that island layout, biome masks and flower drifts read identically.
//! Uses integer hashing, not a permutation table, so it is stateless and
//! safe to call from any thread.

/// Hash a 2D integer lattice point to `[0, 1)`.
pub fn hash_2d(ix: i32, iz: i32) -> f32 {
    let mut h = (ix as i64).wrapping_mul(374761393).wrapping_add((iz as i64).wrapping_mul(668265263));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    ((h as u32) as f32) / (u32::MAX as f32)
}

/// Smooth value noise at `(x, z)`.
pub fn value_noise_2d(x: f32, z: f32) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash_2d(ix, iz);
    let b = hash_2d(ix + 1, iz);
    let c = hash_2d(ix, iz + 1);
    let d = hash_2d(ix + 1, iz + 1);
    a + (b - a) * ux + (c - a) * uz + (a - b - c + d) * ux * uz
}

/// Fractal Brownian motion, `octaves` layers, ~`[0, 1)`.
pub fn fbm_2d(x: f32, z: f32, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.55;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for _ in 0..octaves {
        sum += value_noise_2d(x * freq, z * freq) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.13;
    }
    if norm > 1e-9 { sum / norm } else { sum }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_in_range() {
        for i in 0..100 {
            let v = value_noise_2d(i as f32 * 0.37, i as f32 * 0.11);
            assert!((0.0..=1.0).contains(&v), "noise {v} out of range");
        }
    }

    #[test]
    fn fbm_in_range() {
        for i in 0..100 {
            let v = fbm_2d(i as f32 * 0.13, i as f32 * 0.29, 4);
            assert!((0.0..=1.0).contains(&v), "fbm {v} out of range");
        }
    }

    #[test]
    fn deterministic() {
        assert_eq!(value_noise_2d(3.7, -2.1), value_noise_2d(3.7, -2.1));
    }
}
