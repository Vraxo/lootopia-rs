//! Capsule movement against the height field + analytic colliders.
//!
//! Substepped integration with wall sliding, step-up/ground support and
//! gravity. The island has no edge to bump into: the storm is what keeps
//! players in.

use crate::actor::Actor;
use lootopia_core::collider::Collider;
use lootopia_core::movement::{GRAVITY, JUMP_VELOCITY};
use lootopia_core::terrain::{terrain_height_at, walk_height_at};

pub const CAPSULE_RADIUS: f32 = 0.4;

#[derive(Debug, Clone, Copy)]
pub struct MoveResult {
    pub vel_x: f32,
    pub vel_z: f32,
    pub actual_vel_x: f32,
    pub actual_vel_z: f32,
}

/// Move `actor` by `(vx, vz) * dt`, resolving against colliders + terrain.
/// `height` is the capsule height (slide 1.05, crouch 1.3, stand 1.8).
pub fn move_body(actor: &mut Actor, vx: f32, vz: f32, dt: f32, colliders: &[Collider], _height: f32) -> MoveResult {
    let substeps = 4;
    let sdt = dt / substeps as f32;
    let mut pos = actor.position;
    let mut cur_vx = vx;
    let mut cur_vz = vz;

    for _ in 0..substeps {
        let mut nx = pos.x + cur_vx * sdt;
        let mut nz = pos.z + cur_vz * sdt;
        // Resolve against colliders: push out along the contact normal.
        for col in colliders {
            if col.blocks(nx, nz, CAPSULE_RADIUS) {
                let d = col.distance_2d(nx, nz).max(1e-6);
                // Approximate normal from collider centre.
                let (cx, cz) = match *col {
                    Collider::Cylinder { x, z, .. } => (x, z),
                    Collider::Box { x, z, .. } => (x, z),
                };
                let mut px = nx - cx;
                let mut pz = nz - cz;
                let len = (px * px + pz * pz).sqrt().max(1e-6);
                px /= len;
                pz /= len;
                nx = cx + px * (d + CAPSULE_RADIUS);
                nz = cz + pz * (d + CAPSULE_RADIUS);
                // Slide: remove velocity into the wall.
                let into = cur_vx * px + cur_vz * pz;
                if into < 0.0 {
                    cur_vx -= into * px;
                    cur_vz -= into * pz;
                }
            }
        }
        pos.x = nx;
        pos.z = nz;
    }

    // Vertical: gravity + ground support.
    let ground = walk_height_at(pos.x, pos.z);
    if actor.grounded {
        // Snap to ground when close (step-down), else fall.
        if pos.y > ground + 0.5 {
            actor.grounded = false;
            actor.motion.vy = 0.0;
        } else {
            pos.y = ground;
        }
    }
    if !actor.grounded {
        actor.motion.vy -= GRAVITY * dt;
        pos.y += actor.motion.vy * dt;
        if pos.y <= ground {
            pos.y = ground;
            actor.motion.vy = 0.0;
            actor.grounded = true;
        }
    }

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

    #[test]
    fn falls_to_ground() {
        let mut a = Actor::new(1, "a", Team(0), glam::Vec3::new(0.0, 20.0, 0.0));
        a.grounded = false;
        for _ in 0..240 {
            move_body(&mut a, 0.0, 0.0, 1.0 / 60.0, &[], 1.8);
        }
        assert!(a.grounded);
        assert!((a.position.y - walk_height_at(0.0, 0.0)).abs() < 0.1);
    }
}
