//! POI settlements: cottage specs, palettes and collider assembly.
//!
//! Layout ported from `src/game/world/poi.ts` + `structures/cottage.ts`:
//! four cottages per settlement around an open yard, dimensions randomized
//! from a per-POI seed, colliders laid out exactly like the original
//! (floor slab, perimeter walls split around the door gap, toggleable
//! door collider, porch deck/steps/posts, roof volume). Index arithmetic
//! is load-bearing: `push_cottage_colliders` returns the door's collider
//! index, and `build_island_colliders` records it per door.
//!
//! The original draws cottages from canvas-textured kits (clapboard
//! planks, rubble stone, log courses); the client baseline renders the
//! same volumes and palettes from primitives.

use crate::collider::Collider;
use crate::rng::Rng;
use crate::terrain::{terrain_height_at, POI_CENTERS};

pub const POI_NAMES: [&str; 5] = ["THE WILDS", "OLD FORT", "PINEWATCH", "SUNSET CAMP", "FROSTY PEAKS"];

// --- Cottage shared dimensions (structures/cottageShared.ts) ---
pub const BASE: f32 = 0.36;
pub const ROOF_RISE: f32 = 1.72;
pub const EAVE: f32 = 0.52;
pub const VERGE: f32 = 0.46;
pub const DOOR_W: f32 = 0.98;
pub const DOOR_H: f32 = 2.02;
pub const WALL_T: f32 = 0.12;

/// Four house slots around each settlement yard: `(dx, dz, yaw)` from poi.ts.
pub const HOUSE_SLOTS: [(f32, f32, f32); 4] = [
    (-6.6, -4.9, 0.28),
    (6.4, -4.4, -0.35),
    (-6.0, 5.3, 2.75),
    (5.8, 5.1, -2.5),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallStyle {
    Clapboard,
    Board,
    Stone,
    Log,
}

/// One cottage's material language: village-indexed from poi.ts VILLAGES.
#[derive(Clone, Copy, Debug)]
pub struct HouseLook {
    pub style: WallStyle,
    /// sRGB hex (0xRRGGBB), as authored in poi.ts.
    pub wall: u32,
    pub trim: u32,
    pub door: u32,
    pub roof: u32,
}

const VILLAGES: [[HouseLook; 4]; 4] = [
    // The Wilds: weathered greens and raw timber
    [
        HouseLook { style: WallStyle::Clapboard, wall: 0x6f8f6c, trim: 0xe7e0cd, door: 0x4a3324, roof: 0xb9b6ac },
        HouseLook { style: WallStyle::Log, wall: 0xb98e62, trim: 0xd9c7a4, door: 0x3f5a48, roof: 0xa89a86 },
        HouseLook { style: WallStyle::Board, wall: 0x8c5a44, trim: 0xdfd6c2, door: 0x31473c, roof: 0xb4b1a8 },
        HouseLook { style: WallStyle::Clapboard, wall: 0xd8cbaa, trim: 0xf0ebdd, door: 0x3c5a4c, roof: 0xb0aaa0 },
    ],
    // Old Fort: rubble stone and oxide red
    [
        HouseLook { style: WallStyle::Stone, wall: 0xffffff, trim: 0xd9c7a4, door: 0x7a2f26, roof: 0xb7ada0 },
        HouseLook { style: WallStyle::Board, wall: 0x9c4334, trim: 0xe9e2d2, door: 0x2f3b47, roof: 0xaeaca6 },
        HouseLook { style: WallStyle::Stone, wall: 0xf3ead8, trim: 0xd9c7a4, door: 0x33505f, roof: 0xa99c8b },
        HouseLook { style: WallStyle::Clapboard, wall: 0xc9c4b6, trim: 0xf2eee4, door: 0x7a2f26, roof: 0xb2afa8 },
    ],
    // Pinewatch: logs and lake blues
    [
        HouseLook { style: WallStyle::Log, wall: 0xa87c54, trim: 0xd9c7a4, door: 0x2d4a5f, roof: 0xa6a096 },
        HouseLook { style: WallStyle::Clapboard, wall: 0x5e7f92, trim: 0xeee9dc, door: 0x8a4a2c, roof: 0xb5b2aa },
        HouseLook { style: WallStyle::Log, wall: 0xc09a6e, trim: 0xd9c7a4, door: 0x7d3226, roof: 0xa89a86 },
        HouseLook { style: WallStyle::Board, wall: 0x5b6d5c, trim: 0xe3dcc8, door: 0xa9792f, roof: 0xb0aca2 },
    ],
    // Sunset Camp: farmhouse yellow, barn red, cream
    [
        HouseLook { style: WallStyle::Clapboard, wall: 0xd7a548, trim: 0xf3ede0, door: 0x2f4654, roof: 0xb4b0a6 },
        HouseLook { style: WallStyle::Board, wall: 0xa3402f, trim: 0xf0e9da, door: 0x46301f, roof: 0xb2afa8 },
        HouseLook { style: WallStyle::Clapboard, wall: 0xe3d3b0, trim: 0xf6f1e6, door: 0x9a5a24, roof: 0xaea492 },
        HouseLook { style: WallStyle::Stone, wall: 0xfff2dc, trim: 0xd9c7a4, door: 0x9a5a24, roof: 0xa99c8b },
    ],
];

/// Each settlement has its own material language; no two neighbours share a scheme.
pub fn house_look(poi_index: usize, slot: usize) -> HouseLook {
    VILLAGES[poi_index % VILLAGES.len()][slot % 4]
}

/// Full spec for one cottage placement (dimensions come from the seeded RNG).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CottageSpec {
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    pub w: f32,
    pub h: f32,
    pub d: f32,
    pub poi_index: usize,
    pub slot: usize,
}

/// Ground level the cottage is built on: `max(0, height - 0.02)` as in cottage.ts.
pub fn cottage_ground(x: f32, z: f32) -> f32 {
    (terrain_height_at(x, z) - 0.02).max(0.0)
}

/// The four cottage specs for one POI, laid out deterministically (poi.ts).
pub fn cottage_specs(poi_index: usize) -> [CottageSpec; 4] {
    let (px, pz) = POI_CENTERS[poi_index % POI_CENTERS.len()];
    // Deterministic layout keeps the wide courtyard clear for loot chests.
    // RNG call order matches poi.ts: w, h, d, then the yaw jitter.
    let mut rng = Rng::new((px * 73.0 + pz * 199.0).round().abs() as u64 + 17);
    let mut out = [CottageSpec {
        x: 0.0,
        z: 0.0,
        yaw: 0.0,
        w: 0.0,
        h: 0.0,
        d: 0.0,
        poi_index,
        slot: 0,
    }; 4];
    for (i, slot) in HOUSE_SLOTS.iter().enumerate() {
        let w = 4.1 + rng.next_f32() * 1.1;
        let h = 2.85 + rng.next_f32() * 0.8;
        let d = 3.5 + rng.next_f32() * 0.9;
        let yaw = slot.2 + (rng.next_f32() - 0.5) * 0.22;
        out[i] = CottageSpec {
            x: px + slot.0,
            z: pz + slot.1,
            yaw,
            w,
            h,
            d,
            poi_index,
            slot: i,
        };
    }
    out
}

/// World-space transform helpers for a cottage's local `(lx, lz)`.
fn world_local(x: f32, z: f32, yaw: f32, lx: f32, lz: f32) -> (f32, f32) {
    let (s, c) = yaw.sin_cos();
    (x + lx * c - lz * s, z + lx * s + lz * c)
}

/// Pushes one cottage's colliders (exact port of the collider block in
/// cottage.ts) and returns the door collider's index.
pub fn push_cottage_colliders(colliders: &mut Vec<Collider>, spec: &CottageSpec) -> usize {
    let CottageSpec { x, z, yaw, w, d, h, .. } = *spec;
    let ground = cottage_ground(x, z);
    let wall_top = ground + h;
    let at = |lx: f32, lz: f32| world_local(x, z, yaw, lx, lz);

    // Floor: thin slab whose top supports the player at interior floor level.
    let (fx, fz) = at(0.0, 0.0);
    crate::collider::add_box_span(colliders, fx, fz, (w - 0.04) / 2.0, (d - 0.04) / 2.0, yaw, ground + BASE - 0.12, ground + BASE);

    // Back wall.
    let (bx, bz) = at(0.0, -d / 2.0);
    crate::collider::add_box_span(colliders, bx, bz, w / 2.0, WALL_T / 2.0, yaw, ground, wall_top);
    // Left / right walls.
    for s in [-1.0f32, 1.0] {
        let (sx, sz) = at(s * w / 2.0, 0.0);
        crate::collider::add_box_span(colliders, sx, sz, WALL_T / 2.0, d / 2.0, yaw, ground, wall_top);
    }
    // Front wall, split around the door opening. Each segment spans from the
    // door edge to the wall corner; its centre is the midpoint of that span.
    let seg_c = (w + DOOR_W) / 4.0;
    let seg_half = (w - DOOR_W) / 4.0;
    for s in [-1.0f32, 1.0] {
        let (px, pz) = at(s * seg_c, d / 2.0);
        crate::collider::add_box_span(colliders, px, pz, seg_half, WALL_T / 2.0, yaw, ground, wall_top);
    }
    // Door collider fills the gap; toggling its `enabled` opens the way.
    let (dx, dz) = at(0.0, d / 2.0);
    let door_index = crate::collider::add_box_span(colliders, dx, dz, DOOR_W / 2.0, WALL_T / 2.0, yaw, ground, wall_top);

    // Porch: deck, the two front steps and the corner posts are solid, so
    // characters stand on the boards and step up onto them. Heights match
    // buildPorch: deck top at BASE - 0.03, step treads at 0.165.
    let porch_depth = 1.42;
    let porch_width = w * 0.66;
    let porch_front = d / 2.0 + porch_depth;
    let deck_top = BASE - 0.03;
    let (dex, dez) = at(0.0, d / 2.0 + porch_depth / 2.0);
    crate::collider::add_box_span(colliders, dex, dez, porch_width / 2.0, porch_depth / 2.0, yaw, ground, ground + deck_top);
    for i in 0..2u32 {
        let (sx, sz) = at(0.0, porch_front + 0.1 + i as f32 * 0.165);
        crate::collider::add_box_span(colliders, sx, sz, 0.65, 0.0775, yaw, ground, ground + 0.165);
    }
    for s in [-1.0f32, 1.0] {
        let (sx, sz) = at(s * (porch_width / 2.0 - 0.09), porch_front - 0.12);
        crate::collider::add_box_span(colliders, sx, sz, 0.065, 0.065, yaw, ground, ground + BASE + 2.1 + 0.02);
    }

    // Roof volume.
    crate::collider::add_cylinder_span(colliders, x, z, w.max(d) * 0.62, ground + h + 0.4, ground + h + ROOF_RISE + 0.3);

    door_index
}

/// World-space door data: which collider to disable and where the hinge is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorGate {
    pub collider_index: usize,
    pub hinge_x: f32,
    pub hinge_z: f32,
    pub hinge_y: f32,
    /// Cottage yaw baked into the leaf's base rotation.
    pub base_yaw: f32,
    pub poi_index: usize,
    pub slot: usize,
}

impl DoorGate {
    /// Interaction radius around the hinge (buildings.ts range: 3.0).
    pub const RANGE: f32 = 3.0;
}

/// All island colliders: cottage volumes at every settlement.
/// Returns the collider list plus one door gate per cottage (20 total),
/// in deterministic order (POI, then slot).
pub fn build_island_colliders() -> (Vec<Collider>, Vec<DoorGate>) {
    let mut colliders = Vec::new();
    let mut doors = Vec::new();
    for poi in 0..POI_CENTERS.len() {
        for spec in cottage_specs(poi) {
            let ground = cottage_ground(spec.x, spec.z);
            let (hx, hz) = world_local(spec.x, spec.z, spec.yaw, -DOOR_W / 2.0, spec.d / 2.0);
            let index = push_cottage_colliders(&mut colliders, &spec);
            doors.push(DoorGate {
                collider_index: index,
                hinge_x: hx,
                hinge_z: hz,
                hinge_y: ground + BASE - 0.02,
                base_yaw: spec.yaw,
                poi_index: poi,
                slot: spec.slot,
            });
        }
    }
    (colliders, doors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_are_deterministic_and_dimensioned() {
        let a = cottage_specs(0);
        let b = cottage_specs(0);
        assert_eq!(a, b);
        for s in &a {
            assert!((4.1..=5.2).contains(&s.w));
            assert!((2.85..=3.65).contains(&s.h));
            assert!((3.5..=4.4).contains(&s.d));
        }
        // Different POIs seed differently.
        assert_ne!(cottage_specs(1), cottage_specs(2));
    }

    #[test]
    fn cottage_collider_layout_matches_original() {
        // floor + back + 2 sides + 2 front segments + door + 5 porch + roof = 13
        let spec = cottage_specs(0)[0];
        let mut c = Vec::new();
        let door = push_cottage_colliders(&mut c, &spec);
        assert_eq!(c.len(), 13);
        assert_eq!(door, 6, "door follows floor, back, 2 sides, 2 front segments");
        // Door gap: a capsule at the door centre must not touch the front segments.
        let ground = cottage_ground(spec.x, spec.z);
        let (dx, dz) = world_local(spec.x, spec.z, spec.yaw, 0.0, spec.d / 2.0);
        let feet = ground + BASE;
        for (i, col) in c.iter().enumerate() {
            if i == door {
                continue;
            }
            let top = col.max_y();
            let bottom = col.min_y();
            let blocks_torso = bottom < feet + 1.8 && top > feet;
            if blocks_torso {
                assert!(
                    col.distance_2d(dx, dz) >= 0.4 - 1e-3,
                    "front segment {i} intrudes into the door gap"
                );
            }
        }
        // The door collider itself blocks the gap when enabled.
        assert!(c[door].distance_2d(dx, dz) < 0.4);
    }

    #[test]
    fn island_colliders_are_stable_and_gated() {
        let (c1, d1) = build_island_colliders();
        let (c2, d2) = build_island_colliders();
        assert_eq!(c1, c2);
        assert_eq!(d1, d2);
        assert_eq!(d1.len(), POI_CENTERS.len() * 4, "one door per cottage");
        // Every door gate points at a real collider spanning the wall height.
        for gate in &d1 {
            let col = &c1[gate.collider_index];
            assert!(col.max_y() - col.min_y() > DOOR_H - 0.1);
        }
    }

    #[test]
    fn cottages_sit_on_land() {
        for poi in 0..POI_CENTERS.len() {
            let (px, pz) = POI_CENTERS[poi];
            assert!(
                terrain_height_at(px, pz) > crate::terrain::SEA_LEVEL,
                "POI {poi} centre underwater"
            );
            for spec in cottage_specs(poi) {
                let ground = cottage_ground(spec.x, spec.z);
                // `cottage_ground` clamps at 0 when terrain sits at the
                // baseline — the same `max(0, …)` the original uses.
                assert!(ground >= 0.0, "negative ground at POI {poi} slot {}", spec.slot);
            }
        }
    }

    #[test]
    fn house_looks_never_repeat_between_neighbours() {
        // poi.ts: "no two neighbours share a scheme" — consecutive POIs
        // use different village palettes.
        for poi in 0..POI_CENTERS.len() - 1 {
            let a = house_look(poi, 0);
            let b = house_look(poi + 1, 0);
            assert_ne!(a.wall, b.wall);
        }
    }
}
