//! Storm timing and damage rules.
//!
//! Shared by client, bots and server so the wall on screen is the line
//! that hurts. The storm is the island's only boundary: nothing blocks
//! movement, but damage climbs with distance, so running outwards is
//! always fatal in the end.

pub const STORM_START_RADIUS: f32 = 56.0;
pub const STORM_MIN_RADIUS: f32 = 12.0;
/// Seconds before the eye starts to close.
pub const STORM_HOLD: f32 = 65.0;
const STORM_CLOSE_SPEED: f32 = 0.18;
const STORM_DAMAGE: f32 = 5.0;
const STORM_DAMAGE_GROWTH: f32 = 0.5;
const STORM_SHALLOW: f32 = 10.0;

/// Radius of the safe eye `elapsed` seconds into a match, centred on the island.
pub fn storm_radius_at(elapsed: f32) -> f32 {
    let closing = (elapsed - STORM_HOLD).max(0.0) * STORM_CLOSE_SPEED;
    (STORM_START_RADIUS - closing).max(STORM_MIN_RADIUS)
}

/// Whole damage points for one second spent `depth` metres beyond the wall.
pub fn storm_damage_at(depth: f32) -> i32 {
    if depth <= 0.0 {
        return 0;
    }
    (STORM_DAMAGE + (depth - STORM_SHALLOW).max(0.0) * STORM_DAMAGE_GROWTH).round() as i32
}

/// Damage per second for a position at distance `r` from the centre.
pub fn storm_damage_for_radius(r: f32, elapsed: f32) -> i32 {
    storm_damage_at(r - storm_radius_at(elapsed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eye_holds_then_closes() {
        assert_eq!(storm_radius_at(0.0), STORM_START_RADIUS);
        assert_eq!(storm_radius_at(STORM_HOLD), STORM_START_RADIUS);
        assert!(storm_radius_at(STORM_HOLD + 100.0) < STORM_START_RADIUS);
        assert_eq!(storm_radius_at(10_000.0), STORM_MIN_RADIUS);
    }

    #[test]
    fn damage_grows_with_depth() {
        assert_eq!(storm_damage_at(0.0), 0);
        assert_eq!(storm_damage_at(5.0), 5);
        assert!(storm_damage_at(50.0) > storm_damage_at(20.0));
    }
}
