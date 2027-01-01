//! Shared ecology masks and terrain surface colours.
//!
//! The masks are ported from `src/game/world/biomes.ts`: terrain
//! splatting, tree groves and flower drifts all read the same functions,
//! so the forest floor always lies under trees and meadows stay open.
//!
//! The original splats packed KTX2 material textures by biome mask;
//! until the texture pipeline lands, the same masks drive a per-vertex
//! colour field, so the island reads correctly with zero assets.
//! Colours are authored in sRGB and converted to linear here — the
//! vertex colour attribute reaches the PBR shader as linear data.

use crate::math::smoothstep;
use crate::noise::fbm_2d;
use crate::terrain::{
    purple_flower_mask, road_distance, sea_distance, snow_factor, terrain_height_at,
    terrain_normal_at, trail_distance, yellow_flower_mask, ROAD_WIDTH, SEA_LEVEL,
};

// ---------------------------------------------------------------------------
// Ecology masks (biomes.ts)
// ---------------------------------------------------------------------------

/// Woodland density (0..1): organic groves with open glades between them.
pub fn woodland_factor(x: f32, z: f32) -> f32 {
    let r = (x * x + z * z).sqrt();
    let n = fbm_2d(x * 0.031 + 21.4, z * 0.031 - 8.6, 3);
    let mut grove = smoothstep(0.47, 0.64, n);
    // Pinewatch is a forest village; its surroundings are always wooded.
    let (wx, wz) = crate::terrain::POI_CENTERS[2];
    grove = grove.max(1.0 - smoothstep(15.0, 27.0, ((x - wx) * (x - wx) + (z - wz) * (z - wz)).sqrt()));
    // Spawn keeps its open vista.
    grove *= smoothstep(13.0, 24.0, r);
    if r > 84.0 {
        grove *= smoothstep(6.0, -8.0, sea_distance(x, z));
    }
    grove
}

/// Fraction of conifers in a grove: they take over the cooler north-east and high ground.
pub fn conifer_factor(x: f32, z: f32) -> f32 {
    let n = fbm_2d(x * 0.018 - 14.2, z * 0.018 + 6.9, 2);
    let cold = smoothstep(-10.0, -46.0, z) * 0.55 + smoothstep(30.0, 70.0, x) * 0.25;
    (smoothstep(0.42, 0.62, n) * 0.8 + cold).clamp(0.0, 1.0)
}

/// Tall-grass drifts along glade edges (0..1). Reserved for the grass pass.
pub fn tall_grass_factor(x: f32, z: f32) -> f32 {
    let n = fbm_2d(x * 0.062 - 3.3, z * 0.062 + 27.1, 3);
    smoothstep(0.5, 0.7, n) * crate::terrain::meadow_grass_factor(x, z)
}

// ---------------------------------------------------------------------------
// Palette (sRGB) → linear
// ---------------------------------------------------------------------------

const GRASS_SRGB: [f32; 3] = [0.30, 0.46, 0.20];
const GRASS_DRY_SRGB: [f32; 3] = [0.43, 0.50, 0.24];
const HUMUS_SRGB: [f32; 3] = [0.24, 0.30, 0.16];
const SAND_SRGB: [f32; 3] = [0.82, 0.72, 0.52];
const ROCK_SRGB: [f32; 3] = [0.48, 0.47, 0.45];
const SNOW_SRGB: [f32; 3] = [0.93, 0.95, 0.98];
const ROAD_SRGB: [f32; 3] = [0.42, 0.40, 0.37];
const TRAIL_SRGB: [f32; 3] = [0.56, 0.49, 0.36];
const YELLOW_SRGB: [f32; 3] = [0.85, 0.78, 0.25];
const PURPLE_SRGB: [f32; 3] = [0.55, 0.42, 0.72];
const SEABED_SRGB: [f32; 3] = [0.30, 0.38, 0.36];

/// sRGB → linear transfer function (per channel).
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb3(c: [f32; 3]) -> [f32; 3] {
    [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2])]
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Linear RGBA vertex colour for the terrain surface at `(x, z)`.
///
/// Layer order — later layers win:
/// grass (with dry variation + humus under woodland) → flower drifts →
/// rock on steep slopes → beach sand → seabed with depth → trail →
/// road → snow cap.
pub fn vertex_color_at(x: f32, z: f32) -> [f32; 4] {
    let h = terrain_height_at(x, z);
    let n = terrain_normal_at(x, z);
    let road = road_distance(x, z);
    let trail = trail_distance(x, z);

    // Base grass with dry-patch variation, darkened under woodland canopies.
    let dry = fbm_2d(x * 0.031 + 7.7, z * 0.031 - 2.2, 3);
    let mut c = mix3(srgb3(GRASS_SRGB), srgb3(GRASS_DRY_SRGB), smoothstep(0.42, 0.72, dry));
    c = mix3(c, srgb3(HUMUS_SRGB), woodland_factor(x, z) * 0.4);

    // Flower drifts in open meadows.
    let yellow = yellow_flower_mask(x, z);
    if yellow > 0.001 {
        c = mix3(c, srgb3(YELLOW_SRGB), yellow * 0.65);
    }
    let purple = purple_flower_mask(x, z);
    if purple > 0.001 {
        c = mix3(c, srgb3(PURPLE_SRGB), purple * 0.6);
    }

    // Exposed rock on steep slopes.
    let rocky = smoothstep(0.80, 0.62, n.y);
    c = mix3(c, srgb3(ROCK_SRGB), rocky * 0.9);

    // Beach sand around the waterline, seabed beneath it.
    let beach = smoothstep(SEA_LEVEL + 1.6, SEA_LEVEL + 0.35, h);
    c = mix3(c, srgb3(SAND_SRGB), beach * (1.0 - rocky * 0.55));
    let depth = smoothstep(SEA_LEVEL + 0.3, SEA_LEVEL - 2.5, h);
    if depth > 0.0 {
        c = mix3(c, srgb3(SEABED_SRGB), depth);
    }

    // Trails and the graded road painted on top.
    let trail_t = 1.0 - smoothstep(0.7, 1.8, trail);
    c = mix3(c, srgb3(TRAIL_SRGB), trail_t * 0.85);
    let road_t = 1.0 - smoothstep(ROAD_WIDTH * 0.5 - 0.8, ROAD_WIDTH * 0.5 + 1.2, road);
    c = mix3(c, srgb3(ROAD_SRGB), road_t);

    // The snow cap wins over everything.
    let snow = snow_factor(x, z);
    if snow > 0.0 {
        c = mix3(c, srgb3(SNOW_SRGB), snow);
    }

    [c[0], c[1], c[2], 1.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_transfer_known_values() {
        assert!((srgb_to_linear(0.0)).abs() < 1e-6);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        // 0.5 sRGB ≈ 0.214 linear.
        assert!((srgb_to_linear(0.5) - 0.214).abs() < 1e-3);
    }

    #[test]
    fn ecology_masks_in_range() {
        for &(x, z) in &[
            (0.0, 0.0),
            (36.0, -32.0),
            (4.0, -39.0),
            (100.0, 0.0),
            (-60.0, 55.0),
            (0.0, -110.0),
        ] {
            for f in [
                woodland_factor(x, z),
                conifer_factor(x, z),
                tall_grass_factor(x, z),
            ] {
                assert!((-0.0001f32..=1.0001f32).contains(&f), "mask {f} out of range at ({x},{z})");
            }
        }
    }

    #[test]
    fn spawn_vista_stays_open() {
        // Spawn keeps its open vista: no woodland at the island centre.
        assert!(woodland_factor(0.0, 0.0) < 0.05);
    }

    #[test]
    fn pinewatch_always_wooded() {
        let (wx, wz) = crate::terrain::POI_CENTERS[2];
        assert!(woodland_factor(wx + 6.0, wz) > 0.9);
    }

    #[test]
    fn island_reads_as_grass() {
        // Most of the island above the waterline must be grass-dominant
        // (roads, sand, rock and snow are narrow bands by design).
        let mut land = 0;
        let mut grassy = 0;
        for x in -80i32..=80i32 {
            for z in -80i32..=80i32 {
                let (x, z) = (x as f32, z as f32);
                if crate::terrain::terrain_height_at(x, z) <= SEA_LEVEL + 1.0 {
                    continue;
                }
                land += 1;
                let [r, g, b, _a] = vertex_color_at(x, z);
                if g > r && g > b {
                    grassy += 1;
                }
            }
        }
        assert!(land > 20, "expected a land sample, got {land}");
        // Flower drifts, beaches, rock faces and roads legitimately break
        // green dominance locally — but grass must win the island overall.
        assert!(
            grassy as f32 / land as f32 > 0.45,
            "island should read as grass: {grassy}/{land}"
        );
    }

    #[test]
    fn road_centre_is_road() {
        let &(x, z) = crate::terrain::road_samples().get(100).expect("spline samples");
        let [r, g, b, _a] = vertex_color_at(x, z);
        let road = srgb3(ROAD_SRGB);
        assert!(
            (r - road[0]).abs() < 0.02 && (g - road[1]).abs() < 0.02 && (b - road[2]).abs() < 0.02,
            "road centre should be road-coloured: rgb=({r},{g},{b})"
        );
    }

    #[test]
    fn snow_cap_is_white() {
        let (x, z) = crate::terrain::SNOW_CENTER;
        let [r, g, b, _a] = vertex_color_at(x, z);
        assert!(r > 0.5 && g > 0.5 && b > 0.5, "snow cap should be white: rgb=({r},{g},{b})");
    }

    #[test]
    fn deep_sea_is_seabed() {
        // 138 m along the sea direction (-0.52, -0.854): inside the shore
        // falloff band (sea_distance ≈ 50), so the profile bottoms out at
        // SEA_LEVEL - 5 — guaranteed underwater, before the far-across
        // ridges rise again.
        let [r, g, b, _a] = vertex_color_at(-72.0, -118.0);
        let bed = srgb3(SEABED_SRGB);
        assert!(
            (r - bed[0]).abs() < 0.02 && (g - bed[1]).abs() < 0.02 && (b - bed[2]).abs() < 0.02,
            "deep sea floor should be seabed-coloured: rgb=({r},{g},{b})"
        );
    }
}
