//! Capsule movement against the height field + analytic colliders.
//!
//! Substepped integration with wall sliding, autostep onto collider tops
//! (porch decks, floors, stairs), ceiling caps, and gravity — the analytic
//! subset of the original's `PhysicsWorld.moveBody`/`AnalyticColliders`
//! (`game/physics.ts` + `game/analyticColliders.ts`). The island has no
//! edge to bump into: the storm is what keeps players in.

use crate::actor::Actor;
use lootopia_core::collider::Collider;
use lootopia_core::movement::{GRAVITY, JUMP_VELOCITY};
use lootopia_core::terrain::{terrain_height_at, walk_height_at};

pub const CAPSULE_RADIUS: f32 = 0.4;
/// Tallest ledge autostep climbs (physics.ts STEP_HEIGHT).
pub const STEP_HEIGHT: f32 = 0.6;
/// Ground contact skin (physics.ts SKIN_OFFSET).
const SKIN_OFFSET: f32 = 0.01;
/// Support lookahead above the feet, so ledges up to autostep height are
/// found while walking (physics.ts uses feetBefore + 0.62).
const SUPPORT_LOOKAHEAD: f32 = 0.62;

#[derive(Debug, Clone, Copy)]
pub struct MoveResult {
    pub vel_x: f32,
    pub vel_z: f32,
    pub actual_vel_x: f32,
    pub actual_vel_z: f32,
}

/// Highest support surface at `(x, z)` at or below `max_top`: the analytic
/// equivalent of `AnalyticColliders.analyticSupport`. Terrain always
/// supports; collider tops count when their footprint contains the point.
pub fn support_at(x: f32, z: f32, max_top: f32, colliders: &[Collider]) -> f32 {
    let mut best = walk_height_at(x, z);
    for col in colliders {
        if !col.is_enabled() {
            continue;
        }
        let top = col.max_y();
        if top <= best || top > max_top {
            continue;
        }
        if col.contains_2d(x, z) {
            best = top;
        }
    }
    best
}

/// Push a capsule at `(x, z)` with `radius` out of one collider.
/// Returns the corrected position and the 2-D contact normal (pointing
/// away from the collider), or `None` when there is no overlap.
/// Boxes resolve along their least-penetrated local axis, cylinders
/// radially — so long walls eject correctly instead of trapping.
fn push_out(col: &Collider, x: f32, z: f32, radius: f32) -> Option<(f32, f32, f32, f32)> {
    match *col {
        Collider::Cylinder { x: cx, z: cz, radius: r, .. } => {
            let (dx, dz) = (x - cx, z - cz);
            let len = (dx * dx + dz * dz).sqrt();
            if len >= r + radius {
                return None;
            }
            let (nx, nz) = if len > 1e-6 {
                (dx / len, dz / len)
            } else {
                (1.0, 0.0)
            };
            Some((cx + nx * (r + radius), cz + nz * (r + radius), nx, nz))
        }
        Collider::Box { x: cx, z: cz, half_x, half_z, yaw, .. } => {
            let (dx, dz) = (x - cx, z - cz);
            let (s, c) = yaw.sin_cos();
            // World → local (same convention as `Collider::contains_2d`).
            let (lx, lz) = (dx * c - dz * s, dx * s + dz * c);
            let ox = half_x + radius - lx.abs();
            let oz = half_z + radius - lz.abs();
            if ox <= 0.0 || oz <= 0.0 {
                return None;
            }
            // Push along the least-penetrated axis.
            let (nlx, nlz, nx_l, nz_l) = if ox < oz {
                let sign = if lx < 0.0 { -1.0 } else { 1.0 };
                (sign * (half_x + radius), lz, sign, 0.0)
            } else {
                let sign = if lz < 0.0 { -1.0 } else { 1.0 };
                (lx, sign * (half_z + radius), 0.0, sign)
            };
            // Local → world.
            let wx = cx + nlx * c + nlz * s;
            let wz = cz - nlx * s + nlz * c;
            // Rotate the normal back to world space.
            let wnx = nx_l * c + nz_l * s;
            let wnz = -nx_l * s + nz_l * c;
            Some((wx, wz, wnx, wnz))
        }
    }
}

/// Lowest ceiling bottom above the head within `max_dist`, or None
/// (`AnalyticColliders.analyticCeiling`).
fn ceiling_above(x: f32, z: f32, head_y: f32, max_dist: f32, colliders: &[Collider]) -> Option<f32> {
    let mut room: Option<f32> = None;
    for col in colliders {
        if !col.is_enabled() || col.max_y() < head_y || col.min_y() > head_y + max_dist {
            continue;
        }
        if !col.contains_2d(x, z) {
            continue;
        }
        let gap = col.min_y() - head_y;
        if gap >= 0.0 && gap <= max_dist && room.is_none_or(|r| gap < r) {
            room = Some(gap);
        }
    }
    room
}

/// Move `actor` by `(vx, vz) * dt`, resolving against colliders + terrain.
/// `height` is the capsule height (slide 1.05, crouch 1.3, stand 1.8).
pub fn move_body(actor: &mut Actor, vx: f32, vz: f32, dt: f32, colliders: &[Collider], height: f32) -> MoveResult {
    let substeps = 4;
    let sdt = dt / substeps as f32;
    let mut pos = actor.position;
    let mut cur_vx = vx;
    let mut cur_vz = vz;

    for _ in 0..substeps {
        let mut nx = pos.x + cur_vx * sdt;
        let mut nz = pos.z + cur_vz * sdt;
        let feet = pos.y;
        // Resolve against colliders, but only those that are real walls for
        // this stance: shorter than autostep height means "step onto it"
        // (support lifts the feet), fully overhead means no contact.
        for col in colliders {
            if !col.is_enabled() || col.max_y() <= feet + STEP_HEIGHT || col.min_y() >= feet + height {
                continue;
            }
            if let Some((rx, rz, nx_n, nz_n)) = push_out(col, nx, nz, CAPSULE_RADIUS) {
                nx = rx;
                nz = rz;
                // Slide: remove velocity into the wall.
                let into = cur_vx * nx_n + cur_vz * nz_n;
                if into < 0.0 {
                    cur_vx -= into * nx_n;
                    cur_vz -= into * nz_n;
                }
            }
        }
        pos.x = nx;
        pos.z = nz;
    }

    // Vertical: gravity, ceiling cap, then support grounding.
    let was_grounded = actor.grounded;
    let feet_before = pos.y;
    actor.motion.vy -= GRAVITY * dt;

    let mut feet_y = feet_before + actor.motion.vy * dt;
    if actor.motion.vy > 0.0 {
        let rise = actor.motion.vy * dt;
        if let Some(gap) = ceiling_above(pos.x, pos.z, feet_before + height, rise + SKIN_OFFSET, colliders) {
            if gap - SKIN_OFFSET < rise {
                feet_y = feet_before + (gap - SKIN_OFFSET).max(0.0);
                actor.motion.vy = 0.0;
            }
        }
    }

    // Support lookahead above the feet finds ledges up to autostep height.
    let support = support_at(pos.x, pos.z, feet_before + SUPPORT_LOOKAHEAD, colliders);
    let step_up = support > feet_before + 1e-9;
    let gentle_step_down = was_grounded
        && actor.motion.vy <= 0.0
        && support < feet_before
        && feet_before - support <= 0.08;
    let mut grounded = false;
    if (feet_y <= support + SKIN_OFFSET || gentle_step_down) && (!step_up || actor.motion.vy <= 0.0) {
        feet_y = support;
        grounded = true;
        if actor.motion.vy < 0.0 {
            actor.motion.vy = 0.0;
        }
    }
    actor.grounded = grounded;
    pos.y = feet_y;

    let actual_vx = if dt > 1e-9 { (pos.x - actor.position.x) / dt } else { 0.0 };
    let actual_vz = if dt > 1e-9 { (pos.z - actor.position.z) / dt } else { 0.0 };
    actor.position = pos;
    MoveResult { vel_x: cur_vx, vel_z: cur_vz, actual_vel_x: actual_vx, actual_vel_z: actual_vz }
}

pub fn jump(actor: &mut Actor) {
    if actor.grounded {
        actor.grounded = false;
        actor.motion.vy = JUMP_VELOCITY;
    }
}

/// Terrain gradient (rise over run) via central differences.
pub fn slope_at(x: f32, z: f32) -> glam::Vec2 {
    let e = 0.5;
    glam::Vec2::new(
        (terrain_height_at(x + e, z) - terrain_height_at(x - e, z)) / (2.0 * e),
        (terrain_height_at(x, z + e) - terrain_height_at(x, z - e)) / (2.0 * e),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Team;
    use lootopia_core::collider::{add_box_span, Collider};
    use lootopia_core::movement::SPEED_RUN;

    fn spawn(x: f32, y: f32, z: f32) -> Actor {
        let mut a = Actor::new(1, "a", Team(0), glam::Vec3::new(x, y, z));
        a.grounded = false;
        a
    }

    #[test]
    fn falls_to_ground() {
        let mut a = spawn(0.0, 20.0, 0.0);
        for _ in 0..240 {
            move_body(&mut a, 0.0, 0.0, 1.0 / 60.0, &[], 1.8);
        }
        assert!(a.grounded);
        assert!((a.position.y - walk_height_at(0.0, 0.0)).abs() < 0.1);
    }

    #[test]
    fn wall_blocks_but_step_allows() {
        let ground = walk_height_at(0.0, 0.0);
        // A wall across the path: thin in x, long in z, too tall to step.
        let wall = Collider::box_(0.0, 0.0, 0.1, 2.0, 3.0, ground - 0.5, 0.0);
        let mut a = spawn(-1.0, walk_height_at(-1.0, 0.0), 0.0);
        a.grounded = true;
        for _ in 0..30 {
            move_body(&mut a, SPEED_RUN, 0.0, 1.0 / 60.0, &[wall], 1.8);
        }
        assert!(a.position.x < -0.49, "walked through a wall: x={}", a.position.x);
        assert!(!wall.blocks(a.position.x, a.position.z, CAPSULE_RADIUS), "stuck inside the wall");

        // A 0.3 m step is traversed and stood upon (box long enough that the
        // 60-frame walk stays on top of it).
        let step = Collider::box_(0.0, 0.0, 4.0, 0.5, 0.3, ground, 0.0);
        let mut b = spawn(-2.0, walk_height_at(-2.0, 0.0), 0.0);
        b.grounded = true;
        for _ in 0..60 {
            move_body(&mut b, SPEED_RUN, 0.0, 1.0 / 60.0, &[step], 1.8);
        }
        assert!(b.position.x > 0.0, "did not traverse a 0.3 m step: x={}", b.position.x);
        assert!(
            (b.position.y - (ground + 0.3)).abs() < 0.06,
            "did not stand on the step: y={} vs {}",
            b.position.y,
            ground + 0.3
        );
    }

    #[test]
    fn disabled_collider_passes() {
        let ground = walk_height_at(0.0, 0.0);
        let mut door = Collider::box_(0.0, 0.0, 0.49, 0.06, 2.9, ground, 0.0);
        let mut a = spawn(-2.0, walk_height_at(-2.0, 0.0), 0.0);
        a.grounded = true;
        for _ in 0..60 {
            move_body(&mut a, SPEED_RUN, 0.0, 1.0 / 60.0, std::slice::from_ref(&door), 1.8);
        }
        assert!(a.position.x < -0.85, "closed door must block: x={}", a.position.x);
        door.set_enabled(false);
        let mut b = spawn(-2.0, walk_height_at(-2.0, 0.0), 0.0);
        b.grounded = true;
        for _ in 0..90 {
            move_body(&mut b, SPEED_RUN, 0.0, 1.0 / 60.0, std::slice::from_ref(&door), 1.8);
        }
        assert!(b.position.x > 0.49, "disabled door should pass: x={}", b.position.x);
    }

    #[test]
    fn interior_floor_and_roof() {
        // A cottage interior: floor slab 0.12 thick with its top 0.36 above
        // ground, roof volume 3.25 above ground.
        let ground = walk_height_at(0.0, 0.0);
        let floor = Collider::box_(0.0, 0.0, 2.0, 1.7, 0.12, ground + 0.24, 0.0);
        let roof = Collider::cylinder(0.0, 0.0, 2.6, 1.7, ground + 3.25);
        let colliders = [floor, roof];
        // Drop from under the roof volume (head starts below its base so
        // the roof never ejects the capsule): lands on the floor slab.
        let mut a = spawn(0.0, ground + 1.4, 0.0);
        for _ in 0..120 {
            move_body(&mut a, 0.0, 0.0, 1.0 / 60.0, &colliders, 1.8);
        }
        assert!(a.grounded);
        assert!(
            (a.position.y - (ground + 0.36)).abs() < 0.05,
            "should stand on the floor slab: y={} vs {}",
            a.position.y,
            ground + 0.36
        );
        // Jumping inside stops under the roof volume.
        jump(&mut a);
        for _ in 0..60 {
            move_body(&mut a, 0.0, 0.0, 1.0 / 60.0, &colliders, 1.8);
        }
        assert!(
            a.position.y + 1.8 <= ground + 3.3,
            "head passed through the roof: y={}",
            a.position.y
        );
    }

    #[test]
    fn walk_through_door_gap() {
        // Front wall split around the door: closed door blocks, open passes.
        let ground = walk_height_at(0.0, 0.0);
        let wall_h = 2.9;
        let left = Collider::box_(-1.51, 0.0, 1.01, 0.06, wall_h, ground, 0.0);
        let right = Collider::box_(1.51, 0.0, 1.01, 0.06, wall_h, ground, 0.0);
        let door = Collider::box_(0.0, 0.0, 0.49, 0.06, wall_h, ground, 0.0);
        let colliders = [left, right, door];
        let mut a = spawn(0.0, walk_height_at(0.0, -2.0), -2.0);
        a.grounded = true;
        for _ in 0..60 {
            move_body(&mut a, 0.0, SPEED_RUN, 1.0 / 60.0, &colliders, 1.8);
        }
        assert!(a.position.z < -0.34, "closed door must block: z={}", a.position.z);

        let open = [left, right, { let mut d = door; d.set_enabled(false); d }];
        let mut b = spawn(0.0, walk_height_at(0.0, -2.0), -2.0);
        b.grounded = true;
        for _ in 0..60 {
            move_body(&mut b, 0.0, SPEED_RUN, 1.0 / 60.0, &open, 1.8);
        }
        assert!(b.position.z > 0.5, "open door must pass: z={}", b.position.z);
        // And the walls hold even with the door open.
        let mut c = spawn(-1.51, walk_height_at(-1.51, -2.0), -2.0);
        c.grounded = true;
        for _ in 0..60 {
            move_body(&mut c, 0.0, SPEED_RUN, 1.0 / 60.0, &open, 1.8);
        }
        assert!(c.position.z < 0.5, "shouldered the wall through a doorway: z={}", c.position.z);
    }

    #[test]
    fn support_respects_lookahead() {
        // A high shelf is not mistaken for floor while walking under it.
        let shelf = Collider::box_(0.0, 0.0, 2.0, 2.0, 0.1, 2.5, 0.0);
        let s = support_at(0.0, 0.0, walk_height_at(0.0, 0.0) + SUPPORT_LOOKAHEAD, &[shelf]);
        assert!((s - walk_height_at(0.0, 0.0)).abs() < 1e-4, "shelf became floor: {s}");
        // But it supports once the feet are up near it (top must be within
        // the lookahead: feet 2.0 + 0.62 ≥ shelf top 2.6).
        let s2 = support_at(0.0, 0.0, 2.62, &[shelf]);
        assert!((s2 - 2.6).abs() < 1e-4, "shelf top missed: {s2}");
        assert_eq!(add_box_span(&mut Vec::new(), 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 2.0), 0);
    }
}
