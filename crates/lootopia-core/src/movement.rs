//! Movement integrator + slide physics.
//!
//! Ported from `src/game/movement.ts` and `src/game/slide.ts`.
//! The ground integrator follows Unreal Engine CharacterMovementComponent
//! constants (MaxAcceleration 20.48 m/s², GroundFriction 8.0, BrakingDecel
//! 20.0, BrakingFrictionFactor 2.0). Speed tiers match Fortnite:
//! run 5.5, sprint 7.4, crouch 3.0, ADS 3.2 m/s, with directional
//! modifiers forward 1.0×, strafe 0.88×, backward 0.78×.

use crate::math::clamp;

pub const SPEED_RUN: f32 = 5.5;
pub const SPEED_SPRINT: f32 = 7.4;
pub const SPEED_CROUCH: f32 = 3.0;
pub const SPEED_ADS: f32 = 3.2;
pub const DIR_SCALE_FORWARD: f32 = 1.0;
pub const DIR_SCALE_STRAFE: f32 = 0.88;
pub const DIR_SCALE_BACKWARD: f32 = 0.78;

pub const MAX_ACCEL: f32 = 20.48;
pub const MAX_ACCEL_SPRINT: f32 = 28.0;
pub const GROUND_FRICTION: f32 = 8.0;
pub const BRAKING_DECEL: f32 = 20.0;
pub const BRAKING_FRICTION_FACTOR: f32 = 2.0;

pub const GRAVITY: f32 = 22.0;
pub const JUMP_VELOCITY: f32 = 8.5;

#[derive(Debug, Clone, Copy, Default)]
pub struct MoveInput {
    pub x: f32,
    pub z: f32,
    pub sprint: bool,
    pub crouched: bool,
    pub aiming: bool,
    pub sliding: bool,
    pub wading: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MoveState {
    pub vx: f32,
    pub vz: f32,
    pub vy: f32,
    pub grounded: bool,
}

pub fn target_speed(input: &MoveInput) -> f32 {
    let base = if input.crouched {
        SPEED_CROUCH
    } else if input.sprint {
        SPEED_SPRINT
    } else if input.aiming {
        SPEED_ADS
    } else {
        SPEED_RUN
    };
    let dir_scale = if input.sliding {
        1.0
    } else if input.z < 0.0 {
        DIR_SCALE_BACKWARD
    } else if input.z == 0.0 && input.x != 0.0 {
        DIR_SCALE_STRAFE
    } else {
        DIR_SCALE_FORWARD
    };
    base * dir_scale * input.wading
}

/// One ground-integration step. `move_dir` is the normalized world-space
/// input direction (zero when no input). Returns the new horizontal velocity.
pub fn step_ground(state: &mut MoveState, move_dir: glam::Vec2, input: &MoveInput, dt: f32) {
    let speed = target_speed(input);
    let has_input = move_dir.length_squared() > 1e-9;
    if has_input {
        let max_accel = if input.sprint { MAX_ACCEL_SPRINT } else { MAX_ACCEL };
        let cur_speed = (state.vx * state.vx + state.vz * state.vz).sqrt();
        if cur_speed > 0.001 {
            let blend = (GROUND_FRICTION * dt).min(1.0);
            state.vx += (move_dir.x * cur_speed - state.vx) * blend;
            state.vz += (move_dir.y * cur_speed - state.vz) * blend;
        }
        state.vx += move_dir.x * max_accel * dt;
        state.vz += move_dir.y * max_accel * dt;
        let new_speed = (state.vx * state.vx + state.vz * state.vz).sqrt();
        if new_speed > speed && new_speed > 1e-9 {
            let s = speed / new_speed;
            state.vx *= s;
            state.vz *= s;
        }
    } else {
        let cur_speed = (state.vx * state.vx + state.vz * state.vz).sqrt();
        if cur_speed < 0.05 {
            state.vx = 0.0;
            state.vz = 0.0;
        } else {
            let drag = (GROUND_FRICTION * BRAKING_FRICTION_FACTOR * cur_speed + BRAKING_DECEL) * dt;
            let next = (cur_speed - drag).max(0.0);
            let s = next / cur_speed;
            state.vx *= s;
            state.vz *= s;
        }
    }
}

// --- Slide ---

pub const SLIDE_HOLD_TIME: f32 = 0.12;
pub const SLIDE_MIN_ENTRY_SPEED: f32 = 5.0;
pub const SLIDE_ENTRY_BOOST: f32 = 1.15;
pub const SLIDE_FRICTION: f32 = 1.8;
pub const SLIDE_STEER: f32 = 2.2;
pub const SLIDE_MAX_TIME: f32 = 2.2;

#[derive(Debug, Clone, Copy)]
pub struct SlideState {
    pub vx: f32,
    pub vz: f32,
    pub time: f32,
}

pub fn slide_entry_velocity(vx: f32, vz: f32) -> (f32, f32) {
    (vx * SLIDE_ENTRY_BOOST, vz * SLIDE_ENTRY_BOOST)
}

/// One slide step. `steer` is an optional world-space steering direction.
/// `slope` is the terrain gradient (rise over run). Returns `None` when
/// the slide ends.
pub fn step_slide(state: &mut SlideState, steer: Option<glam::Vec2>, slope: glam::Vec2, dt: f32) -> Option<()> {
    state.time += dt;
    if state.time > SLIDE_MAX_TIME {
        return None;
    }
    let speed = (state.vx * state.vx + state.vz * state.vz).sqrt();
    if speed < 1.2 {
        return None;
    }
    // Slope accelerates downhill, bleeds uphill.
    let along = (state.vx * slope.x + state.vz * slope.y) / speed.max(1e-6);
    let accel = -along * 9.8;
    let new_speed = (speed + accel * dt - SLIDE_FRICTION * dt).max(0.0);
    let s = if speed > 1e-9 { new_speed / speed } else { 0.0 };
    state.vx *= s;
    state.vz *= s;
    if let Some(dir) = steer {
        let blend = (SLIDE_STEER * dt).min(1.0);
        state.vx += (dir.x * new_speed - state.vx) * blend;
        state.vz += (dir.y * new_speed - state.vz) * blend;
    }
    Some(())
}

/// Wading drag factor: 1.0 on dry land, down to 0.45 knee-deep.
pub fn wading_factor(feet_y: f32) -> f32 {
    let depth = (crate::terrain::SEA_LEVEL - 0.35 - feet_y) / (crate::terrain::WADE_DEPTH - 0.35);
    1.0 - 0.55 * clamp(depth, 0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerates_to_target() {
        let mut st = MoveState::default();
        let input = MoveInput { x: 0.0, z: 1.0, wading: 1.0, ..Default::default() };
        for _ in 0..120 {
            step_ground(&mut st, glam::Vec2::new(0.0, 1.0), &input, 1.0 / 60.0);
        }
        let speed = (st.vx * st.vx + st.vz * st.vz).sqrt();
        assert!((speed - SPEED_RUN).abs() < 0.3, "speed {speed}");
    }

    #[test]
    fn brakes_to_stop() {
        let mut st = MoveState { vx: 5.0, vz: 0.0, ..Default::default() };
        let input = MoveInput::default();
        for _ in 0..120 {
            step_ground(&mut st, glam::Vec2::ZERO, &input, 1.0 / 60.0);
        }
        assert!(st.vx.abs() < 0.1);
    }

    #[test]
    fn slide_decays() {
        let mut s = SlideState { vx: 7.0, vz: 0.0, time: 0.0 };
        let mut ended = false;
        for _ in 0..600 {
            if step_slide(&mut s, None, glam::Vec2::ZERO, 1.0 / 60.0).is_none() {
                ended = true;
                break;
            }
        }
        assert!(ended);
    }
}
