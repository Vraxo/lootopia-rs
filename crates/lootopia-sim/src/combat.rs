//! Combat: hitscan resolution shared by client prediction and server
//! authority. Bullets are blocked by the same analytic colliders that
//! block movement.

use crate::actor::Actor;
use lootopia_core::collider::Collider;
use lootopia_core::weapons::{WEAPON_DEFS, WeaponKind};

#[derive(Debug, Clone, Copy)]
pub struct Shot {
    pub origin: glam::Vec3,
    pub direction: glam::Vec3,
    pub weapon: usize,
    pub shooter: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShotResult {
    HitActor { target: u64, distance: f32, damage: f32 },
    HitWorld { distance: f32 },
    Miss,
}

fn ray_vs_cylinder(origin: glam::Vec3, dir: glam::Vec3, cx: f32, cz: f32, radius: f32, base_y: f32, height: f32) -> Option<f32> {
    let ox = origin.x - cx;
    let oz = origin.z - cz;
    let a = dir.x * dir.x + dir.z * dir.z;
    if a < 1e-9 {
        return None;
    }
    let b = 2.0 * (ox * dir.x + oz * dir.z);
    let c = ox * ox + oz * oz - radius * radius;
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()) / (2.0 * a);
    if t < 0.0 {
        return None;
    }
    let y = origin.y + dir.y * t;
    if y < base_y || y > base_y + height {
        return None;
    }
    Some(t)
}

fn ray_vs_box(origin: glam::Vec3, dir: glam::Vec3, cx: f32, cz: f32, hx: f32, hz: f32, base_y: f32, height: f32, yaw: f32) -> Option<f32> {
    // Transform ray into box-local space.
    let (s, c) = yaw.sin_cos();
    let ox = origin.x - cx;
    let oz = origin.z - cz;
    let lox = ox * c - oz * s;
    let loz = ox * s + oz * c;
    let ldx = dir.x * c - dir.z * s;
    let ldz = dir.x * s + dir.z * c;
    let mut t_min = 0.0f32;
    let mut t_max = f32::INFINITY;
    for (o, d, h) in [(lox, ldx, hx), (loz, ldz, hz)] {
        if d.abs() < 1e-9 {
            if o.abs() > h {
                return None;
            }
        } else {
            let mut t1 = (-h - o) / d;
            let mut t2 = (h - o) / d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_min > t_max {
                return None;
            }
        }
    }
    if t_max < 0.0 {
        return None;
    }
    let t = if t_min >= 0.0 { t_min } else { 0.0 };
    let y = origin.y + dir.y * t;
    if y < base_y || y > base_y + height {
        return None;
    }
    Some(t)
}

/// Resolve a shot against actors + world colliders. Returns the nearest hit.
pub fn resolve_shot(shot: &Shot, actors: &[Actor], colliders: &[Collider]) -> ShotResult {
    let def = &WEAPON_DEFS[shot.weapon];
    if def.kind == WeaponKind::ShieldPotion {
        return ShotResult::Miss;
    }
    let mut best_t = def.range;
    let mut best: Option<ShotResult> = None;

    // Actors: capsule approximated as cylinder (r=0.4, h=1.8).
    for actor in actors {
        if actor.id == shot.shooter || !actor.health.is_alive() {
            continue;
        }
        let h = if actor.crouched { 1.3 } else { 1.8 };
        if let Some(t) = ray_vs_cylinder(shot.origin, shot.direction, actor.position.x, actor.position.z, 0.4, actor.position.y, h) {
            if t < best_t {
                best_t = t;
                best = Some(ShotResult::HitActor { target: actor.id, distance: t, damage: def.damage });
            }
        }
    }

    for col in colliders {
        if !col.is_enabled() {
            continue; // open doors don't stop bullets either
        }
        let t = match *col {
            Collider::Cylinder { x, z, radius, height, base_y, .. } => ray_vs_cylinder(shot.origin, shot.direction, x, z, radius, base_y, height),
            Collider::Box { x, z, half_x, half_z, height, base_y, yaw, .. } => ray_vs_box(shot.origin, shot.direction, x, z, half_x, half_z, base_y, height, yaw),
        };
        if let Some(t) = t {
            if t < best_t {
                best_t = t;
                best = Some(ShotResult::HitWorld { distance: t });
            }
        }
    }

    best.unwrap_or(ShotResult::Miss)
}

/// Apply a shot to the actor list. Returns `(target, killed)`.
pub fn apply_shot(shot: &Shot, actors: &mut [Actor], colliders: &[Collider]) -> Option<(u64, bool)> {
    match resolve_shot(shot, actors, colliders) {
        ShotResult::HitActor { target, damage, .. } => {
            let actor = actors.iter_mut().find(|a| a.id == target)?;
            let killed = actor.health.damage(damage);
            Some((target, killed))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Team;

    #[test]
    fn hits_actor_in_front() {
        let shooter = Actor::new(1, "a", Team(0), glam::Vec3::new(0.0, 0.0, 0.0));
        let target = Actor::new(2, "b", Team(1), glam::Vec3::new(0.0, 0.0, 10.0));
        let shot = Shot { origin: glam::Vec3::new(0.0, 1.5, 0.0), direction: glam::Vec3::new(0.0, 0.0, 1.0), weapon: 0, shooter: 1 };
        match resolve_shot(&shot, &[shooter, target], &[]) {
            ShotResult::HitActor { target, .. } => assert_eq!(target, 2),
            other => panic!("expected hit, got {other:?}"),
        }
    }

    #[test]
    fn misses_behind() {
        let shooter = Actor::new(1, "a", Team(0), glam::Vec3::new(0.0, 0.0, 0.0));
        let target = Actor::new(2, "b", Team(1), glam::Vec3::new(0.0, 0.0, -10.0));
        let shot = Shot { origin: glam::Vec3::new(0.0, 1.5, 0.0), direction: glam::Vec3::new(0.0, 0.0, 1.0), weapon: 0, shooter: 1 };
        assert_eq!(resolve_shot(&shot, &[shooter, target], &[]), ShotResult::Miss);
    }
}
