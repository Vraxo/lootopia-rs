//! Deterministic vegetation placement.
//!
//! Pure data: the client renders these instances, the server ignores
//! them. Placement is a seeded jittered grid filtered by the shared
//! ecology masks (`crate::biome`), so groves, glades and the conifer
//! mix match the original's `biomes.ts`/`foliage.ts` behaviour without
//! shipping any assets.

use crate::biome::{conifer_factor, woodland_factor};
use crate::rng::Rng;
use crate::terrain::{
    poi_yard_factor, road_distance, terrain_height_at, terrain_normal_at, trail_distance,
    ROAD_WIDTH, SEA_LEVEL,
};
use std::f32::consts::TAU;

/// Default worldgen seed. Any seed yields valid placement; this one is fixed
/// so every build dresses the same island.
pub const DEFAULT_SEED: u64 = 0x1057_0FA1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VegetationKind {
    Pine,
    Broadleaf,
    Rock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VegetationInstance {
    pub kind: VegetationKind,
    pub x: f32,
    pub z: f32,
    /// Ground height at `(x, z)` — the client anchors meshes here.
    pub y: f32,
    pub scale: f32,
    pub yaw: f32,
}

const TREE_GRID_STEP: f32 = 6.5;
const ROCK_GRID_STEP: f32 = 10.0;
/// Keep world dressing inside the 240 m playfield with a shoreline margin.
const WORLD_LIMIT: f32 = 106.0;

/// All vegetation instances for the island, in deterministic order.
pub fn vegetation_instances(seed: u64) -> Vec<VegetationInstance> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::new();

    let mut z = -WORLD_LIMIT;
    while z <= WORLD_LIMIT {
        let mut x = -WORLD_LIMIT;
        while x <= WORLD_LIMIT {
            x += TREE_GRID_STEP;
            let px = (x + rng.range(-2.6, 2.6)).clamp(-WORLD_LIMIT, WORLD_LIMIT);
            let pz = (z + rng.range(-2.6, 2.6)).clamp(-WORLD_LIMIT, WORLD_LIMIT);
            if let Some(inst) = tree_at(px, pz, &mut rng) {
                out.push(inst);
            }
        }
        z += TREE_GRID_STEP;
    }

    let mut z = -WORLD_LIMIT;
    while z <= WORLD_LIMIT {
        let mut x = -WORLD_LIMIT;
        while x <= WORLD_LIMIT {
            x += ROCK_GRID_STEP;
            let px = (x + rng.range(-3.5, 3.5)).clamp(-WORLD_LIMIT, WORLD_LIMIT);
            let pz = (z + rng.range(-3.5, 3.5)).clamp(-WORLD_LIMIT, WORLD_LIMIT);
            if let Some(inst) = rock_at(px, pz, &mut rng) {
                out.push(inst);
            }
        }
        z += ROCK_GRID_STEP;
    }

    out
}

fn tree_at(x: f32, z: f32, rng: &mut Rng) -> Option<VegetationInstance> {
    let h = terrain_height_at(x, z);
    if h < SEA_LEVEL + 0.8 || h > 34.0 {
        return None; // beaches, sea and bare peaks stay clear
    }
    if terrain_normal_at(x, z).y < 0.66 {
        return None; // too steep to root
    }
    if road_distance(x, z) < ROAD_WIDTH * 0.5 + 2.6 {
        return None; // keep the ring road drivable
    }
    if trail_distance(x, z) < 2.2 {
        return None; // trails stay walkable corridors
    }
    if poi_yard_factor(x, z) > 0.25 {
        return None; // village yards stay clear
    }
    // Grove density: organic clumps with open glades.
    if rng.next_f32() > woodland_factor(x, z) {
        return None;
    }
    let kind = if conifer_factor(x, z) > 0.55 {
        VegetationKind::Pine
    } else {
        VegetationKind::Broadleaf
    };
    Some(VegetationInstance {
        kind,
        x,
        z,
        y: h,
        scale: rng.range(0.8, 1.35),
        yaw: rng.range(0.0, TAU),
    })
}

fn rock_at(x: f32, z: f32, rng: &mut Rng) -> Option<VegetationInstance> {
    let h = terrain_height_at(x, z);
    if h < SEA_LEVEL + 0.15 {
        return None;
    }
    if road_distance(x, z) < ROAD_WIDTH * 0.5 + 1.4 {
        return None;
    }
    if poi_yard_factor(x, z) > 0.5 {
        return None;
    }
    let n = terrain_normal_at(x, z);
    let shoreline = h < SEA_LEVEL + 1.4;
    let steep = n.y < 0.90;
    if !(shoreline || steep) {
        return None;
    }
    if rng.next_f32() < 0.55 {
        return None;
    }
    Some(VegetationInstance {
        kind: VegetationKind::Rock,
        x,
        z,
        y: h,
        scale: rng.range(0.5, 1.6),
        yaw: rng.range(0.0, TAU),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instances() -> Vec<VegetationInstance> {
        vegetation_instances(DEFAULT_SEED)
    }

    #[test]
    fn deterministic() {
        assert_eq!(instances(), vegetation_instances(DEFAULT_SEED));
    }

    #[test]
    fn seeds_differ() {
        let a = instances();
        let b = vegetation_instances(DEFAULT_SEED + 1);
        assert_ne!(a, b, "a different seed should dress the island differently");
    }

    #[test]
    fn plausible_counts() {
        let v = instances();
        let trees = v.iter().filter(|i| i.kind != VegetationKind::Rock).count();
        let rocks = v.iter().filter(|i| i.kind == VegetationKind::Rock).count();
        assert!(trees > 60 && trees < 900, "tree count {trees} out of band");
        assert!(rocks > 5 && rocks < 400, "rock count {rocks} out of band");
    }

    #[test]
    fn above_the_waterline() {
        for i in instances() {
            assert!(i.y >= SEA_LEVEL + 0.1, "instance below sea at ({},{})", i.x, i.z);
            assert!(i.x.abs() <= WORLD_LIMIT && i.z.abs() <= WORLD_LIMIT);
        }
    }

    #[test]
    fn trees_clear_the_paths() {
        for i in instances().iter().filter(|i| i.kind != VegetationKind::Rock) {
            assert!(
                road_distance(i.x, i.z) >= ROAD_WIDTH * 0.5 + 2.5,
                "tree on road at ({},{})",
                i.x,
                i.z
            );
            assert!(trail_distance(i.x, i.z) >= 2.1, "tree on trail at ({},{})", i.x, i.z);
            assert!(poi_yard_factor(i.x, i.z) <= 0.26, "tree in yard at ({},{})", i.x, i.z);
            assert!(
                terrain_normal_at(i.x, i.z).y >= 0.65,
                "tree on cliff at ({},{})",
                i.x,
                i.z
            );
        }
    }

    #[test]
    fn groves_have_glades() {
        // Woodland is clumpy, so tree density over land must sit well below
        // saturation: the filter has to actually reject candidates.
        let trees = instances()
            .iter()
            .filter(|i| i.kind != VegetationKind::Rock)
            .count() as f32;
        let land_cells = ((WORLD_LIMIT * 2.0 / TREE_GRID_STEP).powi(2)) as f32;
        assert!(trees / land_cells < 0.5, "groves saturated: {trees} trees");
    }
}
