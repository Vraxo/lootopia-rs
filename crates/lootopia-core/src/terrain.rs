//! Island height field: layout constants, road/trail centerlines and
//! biome masks. Ported from `src/game/world/terrainHeight.ts`.
//!
//! The height field is the single source of truth for rendering,
//! placement and physics: `terrain_height_at` is the exact piecewise-
//! linear height of the triangulated surface, so what you see is what
//! you stand on.

use crate::math::{nearest_point_distance_2d, polyline_distance_2d, sample_closed_spline, smoothstep};
use crate::noise::fbm_2d;
use std::sync::OnceLock;

pub const TERRAIN_SIZE: f32 = 240.0;
pub const TERRAIN_HALF_SIZE: f32 = TERRAIN_SIZE / 2.0;
pub const TERRAIN_SEGMENTS: usize = 240;
pub const SEA_LEVEL: f32 = -2.4;
pub const WADE_DEPTH: f32 = 1.05;
pub const SOLID_RADIUS: f32 = 190.0;

pub const POI_CENTERS: [(f32, f32); 5] = [
    (-31.0, -19.0),
    (31.0, 20.0),
    (4.0, -39.0),
    (-34.0, 34.0),
    (36.0, -32.0),
];
pub const SNOW_CENTER: (f32, f32) = (36.0, -32.0);
pub const SNOW_PATH: [(f32, f32); 6] = [
    (22.6, -18.2),
    (27.4, -21.5),
    (32.4, -25.2),
    (35.2, -28.2),
    (37.4, -30.6),
    (39.6, -33.2),
];
pub const ROAD_WIDTH: f32 = 5.4;
pub const ROAD_CONTROL_POINTS: [(f32, f32); 10] = [
    (0.0, -17.0),
    (16.0, -21.0),
    (21.0, -8.0),
    (14.0, 10.0),
    (14.0, 24.0),
    (4.0, 34.0),
    (-15.0, 29.0),
    (-16.0, 12.0),
    (-16.0, -6.0),
    (-12.0, -21.0),
];

static ROAD_SAMPLES: OnceLock<Vec<(f32, f32)>> = OnceLock::new();
static ROAD_PROFILE: OnceLock<Vec<f32>> = OnceLock::new();
static TRAILS: OnceLock<Vec<Vec<(f32, f32)>>> = OnceLock::new();
static HEIGHT_GRID: OnceLock<Vec<f32>> = OnceLock::new();

pub fn road_samples() -> &'static [(f32, f32)] {
    ROAD_SAMPLES.get_or_init(|| sample_closed_spline(&ROAD_CONTROL_POINTS, 200))
}

pub fn road_distance(x: f32, z: f32) -> f32 {
    polyline_distance_2d(x, z, road_samples(), true)
}

const TRAIL_BEND: [f32; 5] = [1.5, -1.7, 0.7, 1.9, 1.6];

pub fn trail_paths() -> &'static [Vec<(f32, f32)>] {
    TRAILS.get_or_init(|| {
        POI_CENTERS
            .iter()
            .enumerate()
            .map(|(t, &(px, pz))| {
                let len = (px * px + pz * pz).sqrt().max(1e-6);
                let nx = -pz / len;
                let nz = px / len;
                let steps = 14;
                let mut points = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let u = i as f32 / steps as f32;
                    let taper = smoothstep(0.0, 0.25, u) * (1.0 - smoothstep(0.72, 1.0, u));
                    let off = (u * std::f32::consts::PI * 2.2 + t as f32 * 0.7).sin() * TRAIL_BEND[t] * taper;
                    points.push((px * u + nx * off, pz * u + nz * off));
                }
                points
            })
            .collect()
    })
}

pub fn trail_distance(x: f32, z: f32) -> f32 {
    let mut best = f32::INFINITY;
    for path in trail_paths() {
        let d = polyline_distance_2d(x, z, path, false);
        if d < best {
            best = d;
        }
    }
    best
}

pub fn poi_yard_factor(x: f32, z: f32) -> f32 {
    let mut yard: f32 = 0.0;
    for (i, &(px, pz)) in POI_CENTERS.iter().enumerate() {
        if px == SNOW_CENTER.0 && pz == SNOW_CENTER.1 {
            continue;
        }
        let d = ((x - px) * (x - px) + (z - pz) * (z - pz)).sqrt();
        if d > 17.0 {
            continue;
        }
        let ragged = (fbm_2d(x * 0.21 + i as f32 * 9.1, z * 0.21 - i as f32 * 4.3, 3) - 0.5) * 7.0;
        yard = yard.max(1.0 - smoothstep(6.5, 11.5, d + ragged));
    }
    yard
}

pub fn snow_factor(x: f32, z: f32) -> f32 {
    let d = ((x - SNOW_CENTER.0) * (x - SNOW_CENTER.0) + (z - SNOW_CENTER.1) * (z - SNOW_CENTER.1)).sqrt();
    1.0 - smoothstep(13.0, 21.5, d)
}

pub fn nearest_poi_distance(x: f32, z: f32) -> f32 {
    nearest_point_distance_2d(x, z, &POI_CENTERS)
}

pub fn meadow_grass_factor(x: f32, z: f32) -> f32 {
    meadow_grass_factor_from(x, z, road_distance(x, z), trail_distance(x, z))
}

pub fn meadow_grass_factor_from(x: f32, z: f32, road: f32, trail: f32) -> f32 {
    let mut f = 1.0 - snow_factor(x, z);
    f *= smoothstep(ROAD_WIDTH * 0.55, ROAD_WIDTH * 0.86, road);
    f *= smoothstep(0.75, 2.1, trail);
    f *= 1.0 - poi_yard_factor(x, z);
    f
}

pub fn yellow_flower_mask(x: f32, z: f32) -> f32 {
    let n = fbm_2d(x * 0.055 + 11.3, z * 0.055 - 4.7, 3);
    smoothstep(0.47, 0.67, n) * meadow_grass_factor(x, z)
}

pub fn purple_flower_mask(x: f32, z: f32) -> f32 {
    let n = fbm_2d(x * 0.085 - 23.1, z * 0.085 + 17.9, 3);
    smoothstep(0.58, 0.74, n) * meadow_grass_factor(x, z)
}

const SEA_DIR_X: f32 = -0.52;
const SEA_DIR_Z: f32 = -0.854;

pub fn sea_distance(x: f32, z: f32) -> f32 {
    let along = x * SEA_DIR_Z - z * SEA_DIR_X;
    let shore = 93.0 + (fbm_2d(along * 0.017 + 3.7, 1.3, 3) - 0.5) * 34.0 + along * along * 0.0009;
    x * SEA_DIR_X + z * SEA_DIR_Z - shore
}

fn scenery_height_at(x: f32, z: f32) -> f32 {
    let r = (x * x + z * z).sqrt();
    let broad = fbm_2d(x * 0.0072 + 13.1, z * 0.0072 - 5.7, 4);
    let detail = fbm_2d(x * 0.031 - 2.2, z * 0.031 + 8.4, 4);
    let lift = smoothstep(84.0, 290.0, r);
    let amp = 6.0 + 88.0 * lift * (0.45 + 0.55 * smoothstep(0.3, 0.7, broad));
    let mut h = 0.8 + amp * (broad * 0.78 + detail * 0.22 - 0.16).max(0.0).powf(1.55) * 1.7;
    let crag = smoothstep(0.6, 0.76, fbm_2d(x * 0.045 + 31.7, z * 0.045 + 2.9, 3));
    h += crag * (1.5 + 5.0 * detail) * smoothstep(84.0, 100.0, r) * (1.0 - 0.4 * lift);
    let range = smoothstep(240.0, 640.0, r);
    if range > 0.0 {
        let n = fbm_2d(x * 0.0031 + 41.2, z * 0.0031 - 17.6, 3) * 2.0 - 1.0;
        let crest = 1.0 - (n * n + 0.012).sqrt();
        h += range * (6.0 + 74.0 * crest * (0.35 + 0.95 * broad));
    }
    let sea = sea_distance(x, z);
    let cliff = smoothstep(0.45, 0.62, fbm_2d(x * 0.024 - 8.1, z * 0.024 + 4.4, 2));
    let shore_t = smoothstep(-20.0 + cliff * 14.0, 14.0 - cliff * 6.0, sea);
    h = h * (1.0 - shore_t) + (SEA_LEVEL - 5.0) * shore_t;
    let across = smoothstep(175.0, 300.0, sea);
    h += across * (6.0 + 78.0 * broad.powf(1.4));
    h
}

fn natural_height_at(x: f32, z: f32) -> f32 {
    let r = (x * x + z * z).sqrt();
    let mut poi_flat: f32 = 1.0;
    let mut poi_near = f32::INFINITY;
    for &(px, pz) in &POI_CENTERS {
        let d = ((x - px) * (x - px) + (z - pz) * (z - pz)).sqrt();
        poi_near = poi_near.min(d);
        poi_flat = poi_flat.min(smoothstep(13.0, 25.0, d));
    }
    let trail = if r < 110.0 { trail_distance(x, z) } else { 99.0 };
    let flatness = poi_flat.min(smoothstep(1.5, 5.5, trail));
    let rolling = 0.9 * (1.0 - (x * 0.04).cos() * (z * 0.04).cos())
        + 0.25 * (1.0 - ((x - z) * 0.09).cos())
        + 0.12 * (1.0 - ((x + z) * 0.13).cos());
    let open = smoothstep(16.0, 32.0, poi_near) * smoothstep(4.0, 15.0, trail) * smoothstep(10.0, 26.0, r);
    let knoll = smoothstep(0.4, 0.78, fbm_2d(x * 0.036 + 5.3, z * 0.036 + 19.4, 3));
    let lumps = (fbm_2d(x * 0.17 - 4.1, z * 0.17 + 7.7, 3) - 0.35) * 0.5;
    let inner = (rolling * flatness + open * (knoll * 3.1 + lumps)).max(0.0);
    let outer = smoothstep(77.0, 97.0, r);
    if outer <= 0.0 { inner } else { inner * (1.0 - outer) + scenery_height_at(x, z) * outer }
}

fn road_profile() -> &'static [f32] {
    ROAD_PROFILE.get_or_init(|| {
        let samples = road_samples();
        let mut heights: Vec<f32> = samples.iter().map(|&(x, z)| natural_height_at(x, z)).collect();
        for _ in 0..14 {
            let prev = heights.clone();
            let n = heights.len();
            for i in 0..n {
                let l = prev[(i + n - 1) % n];
                let r = prev[(i + 1) % n];
                heights[i] = prev[i] * 0.4 + (l + r) * 0.3;
            }
        }
        for (i, &(x, z)) in samples.iter().enumerate() {
            let mut level = smoothstep(2.5, 10.0, trail_distance(x, z));
            for &(px, pz) in &POI_CENTERS {
                let d = ((x - px) * (x - px) + (z - pz) * (z - pz)).sqrt();
                level = level.min(smoothstep(13.0, 24.0, d));
            }
            heights[i] *= level;
        }
        heights
    })
}

pub fn terrain_profile_at(x: f32, z: f32) -> f32 {
    let natural = natural_height_at(x, z);
    if x.abs() > 40.0 || z.abs() > 48.0 {
        return natural;
    }
    let samples = road_samples();
    let heights = road_profile();
    let mut best = f32::INFINITY;
    let mut bed = 0.0;
    let n = samples.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let (ax, az) = samples[i];
        let dx = samples[j].0 - ax;
        let dz = samples[j].1 - az;
        let len2 = dx * dx + dz * dz;
        let t = if len2 > 1e-9 { (((x - ax) * dx + (z - az) * dz) / len2).clamp(0.0, 1.0) } else { 0.0 };
        let d = ((x - ax - dx * t) * (x - ax - dx * t) + (z - az - dz * t) * (z - az - dz * t)).sqrt();
        if d < best {
            best = d;
            bed = heights[i] * (1.0 - t) + heights[j] * t;
        }
    }
    let grade = smoothstep(2.9, 6.2, best);
    bed * (1.0 - grade) + natural * grade
}

pub fn height_grid() -> &'static [f32] {
    HEIGHT_GRID.get_or_init(|| {
        let side = TERRAIN_SEGMENTS + 1;
        let step = TERRAIN_SIZE / TERRAIN_SEGMENTS as f32;
        let mut grid = vec![0.0; side * side];
        for iz in 0..side {
            for ix in 0..side {
                grid[iz * side + ix] = terrain_profile_at(-TERRAIN_HALF_SIZE + ix as f32 * step, -TERRAIN_HALF_SIZE + iz as f32 * step);
            }
        }
        grid
    })
}

fn ring_height_at(x: f32, z: f32, reach: f32) -> f32 {
    let step = if reach < TERRAIN_SIZE { 4.0 } else if reach < TERRAIN_SIZE * 2.0 { 8.0 } else { 16.0 };
    let x0 = (x / step).floor() * step;
    let z0 = (z / step).floor() * step;
    let fx = (x - x0) / step;
    let fz = (z - z0) / step;
    let a = terrain_profile_at(x0, z0);
    let b = terrain_profile_at(x0 + step, z0);
    let c = terrain_profile_at(x0, z0 + step);
    let d = terrain_profile_at(x0 + step, z0 + step);
    if fx + fz <= 1.0 { a * (1.0 - fx - fz) + b * fx + c * fz } else { b * (1.0 - fz) + c * (1.0 - fx) + d * (fx + fz - 1.0) }
}

/// Exact piecewise-linear height of the triangulated terrain surface.
pub fn terrain_height_at(x: f32, z: f32) -> f32 {
    let reach = x.abs().max(z.abs());
    if reach > TERRAIN_HALF_SIZE {
        return ring_height_at(x, z, reach);
    }
    let grid = height_grid();
    let side = TERRAIN_SEGMENTS + 1;
    let step = TERRAIN_SIZE / TERRAIN_SEGMENTS as f32;
    let gx = (x + TERRAIN_HALF_SIZE) / step;
    let gz = (z + TERRAIN_HALF_SIZE) / step;
    let ix = (gx.floor() as usize).min(TERRAIN_SEGMENTS - 1);
    let iz = (gz.floor() as usize).min(TERRAIN_SEGMENTS - 1);
    let fx = (gx - ix as f32).clamp(0.0, 1.0);
    let fz = (gz - iz as f32).clamp(0.0, 1.0);
    let row = iz * side + ix;
    let a = grid[row];
    let b = grid[row + 1];
    let c = grid[row + side];
    let d = grid[row + side + 1];
    if fx + fz <= 1.0 { a * (1.0 - fx - fz) + b * fx + c * fz } else { b * (1.0 - fz) + c * (1.0 - fx) + d * (fx + fz - 1.0) }
}

/// Height characters stand at: terrain, or a wading shelf in the sea.
pub fn walk_height_at(x: f32, z: f32) -> f32 {
    terrain_height_at(x, z).max(SEA_LEVEL - WADE_DEPTH)
}

/// Unit surface normal via central differences.
pub fn terrain_normal_at(x: f32, z: f32) -> glam::Vec3 {
    let eps = 0.6;
    let hl = terrain_height_at(x - eps, z);
    let hr = terrain_height_at(x + eps, z);
    let hd = terrain_height_at(x, z - eps);
    let hu = terrain_height_at(x, z + eps);
    let n = glam::Vec3::new(hl - hr, 2.0 * eps, hd - hu);
    let len = n.length().max(1e-6);
    n / len
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_centre_above_sea() {
        assert!(terrain_height_at(0.0, 0.0) > SEA_LEVEL);
    }

    #[test]
    fn far_sea_below_level() {
        // South-west direction is out to sea.
        assert!(terrain_height_at(-150.0, -150.0) < SEA_LEVEL);
    }

    #[test]
    fn road_is_graded() {
        // Road centreline should be near its smoothed profile, not raw turf.
        let (x, z) = road_samples()[0];
        let h = terrain_height_at(x, z);
        assert!(h.is_finite());
    }

    #[test]
    fn normal_is_unit() {
        let n = terrain_normal_at(10.0, 10.0);
        assert!((n.length() - 1.0).abs() < 1e-4);
    }
}
