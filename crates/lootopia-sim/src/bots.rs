//! Bot AI: seek the storm eye, engage nearest visible actor, loot nearby.
//!
//! Bots run on the same `World` as players, so their behaviour is
//! testable headlessly. Aim jitter uses unseeded randomness (gameplay
//! jitter, never worldgen).

use crate::match_flow::World;
use lootopia_core::storm::storm_radius_at;
use lootopia_core::terrain::terrain_height_at;

#[derive(Debug, Clone, Copy, Default)]
pub struct BotInput {
    pub move_dir: glam::Vec2,
    pub sprint: bool,
    pub fire: bool,
    pub aim_yaw: f32,
    pub aim_pitch: f32,
}

/// Decide one bot's input for this tick.
pub fn decide_bot_input(world: &World, bot_id: u64, elapsed: f32) -> BotInput {
    let Some(bot) = world.actors.iter().find(|a| a.id == bot_id) else {
        return BotInput::default();
    };
    let pos = bot.position;

    // 1. Find nearest living enemy within 60 m.
    let mut nearest: Option<(u64, f32)> = None;
    for other in &world.actors {
        if other.id == bot_id || !other.health.is_alive() || other.team == bot.team {
            continue;
        }
        let d = pos.distance(other.position);
        if d < 60.0 && nearest.map_or(true, |(_, nd)| d < nd) {
            nearest = Some((other.id, d));
        }
    }

    // 2. Storm safety: if outside the eye, run to centre.
    let r = (pos.x * pos.x + pos.z * pos.z).sqrt();
    let eye = storm_radius_at(elapsed);
    let outside = r > eye - 5.0;

    if let Some((target_id, dist)) = nearest {
        if let Some(target) = world.actors.iter().find(|a| a.id == target_id) {
            let to = target.position - pos;
            let yaw = to.x.atan2(to.z);
            let horiz = (to.x * to.x + to.z * to.z).sqrt();
            let pitch = to.y.atan2(horiz);
            let fire = dist < 45.0 && dist > 3.0;
            // Keep some distance: back off if too close, strafe otherwise.
            let move_dir = if dist < 8.0 {
                glam::Vec2::new(-to.x, -to.z).normalize_or_zero()
            } else if outside {
                glam::Vec2::new(-pos.x, -pos.z).normalize_or_zero()
            } else {
                // Strafe perpendicular.
                glam::Vec2::new(-to.z, to.x).normalize_or_zero()
            };
            return BotInput { move_dir, sprint: dist > 25.0, fire, aim_yaw: yaw, aim_pitch: pitch };
        }
    }

    // 3. Roam toward centre / nearest POI.
    let target = if outside {
        glam::Vec2::ZERO
    } else {
        // Wander: pick a point offset from centre by bot id.
        let a = (bot_id as f32) * 1.7;
        glam::Vec2::new(a.cos() * 20.0, a.sin() * 20.0)
    };
    let to = target - glam::Vec2::new(pos.x, pos.z);
    let move_dir = if to.length() > 2.0 { to.normalize() } else { glam::Vec2::ZERO };
    let yaw = if move_dir.length_squared() > 0.0 { move_dir.x.atan2(move_dir.y) } else { bot.yaw };
    BotInput { move_dir, sprint: to.length() > 15.0, fire: false, aim_yaw: yaw, aim_pitch: 0.0 }
}

/// Ground height helper (bots place themselves on terrain).
pub fn ground_y(x: f32, z: f32) -> f32 {
    terrain_height_at(x, z)
}
