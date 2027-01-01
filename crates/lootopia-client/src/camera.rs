//! Third-person camera rig.
//!
//! Ported from `src/game/cameraRig.ts`: fixed vertical FOV model
//! (base 50.6° ≈ 80° horizontal at 16:9), ADS pulls the boom over the
//! shoulder instead of zooming, sprint widens the view, the boom pulls
//! in against terrain, and the camera never dips below the ground.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};
use lootopia_core::math::exp_damp;
use lootopia_core::terrain::{terrain_height_at, SEA_LEVEL};

use crate::game_state::{GameState, Sim};
use crate::player::ActorEntities;

/// Base vertical FOV (°): 80° horizontal at 16:9.
const BASE_FOV: f32 = 50.6;
const SPRINT_FOV: f32 = 62.0;
const SLIDE_FOV: f32 = 56.0;
const HIP_BOOM: f32 = 4.6;
const ADS_BOOM: f32 = 2.35;
const ADS_RATE: f32 = 12.0;
const PULL_IN_RATE: f32 = 30.0;
const PULL_OUT_RATE: f32 = 3.0;
const MIN_BOOM: f32 = 0.6;
const BOOM_MARGIN: f32 = 0.2;

#[derive(Resource)]
pub struct CameraRig {
    pub yaw: f32,
    pub pitch: f32,
    pub boom_scale: f32,
    pub ads: f32,
    pub fov: f32,
    pub orbit_yaw: f32,
    pub initialized: bool,
}

impl Default for CameraRig {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: -0.08,
            boom_scale: 1.0,
            ads: 0.0,
            fov: BASE_FOV,
            orbit_yaw: 0.0,
            initialized: false,
        }
    }
}

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(CameraRig::default())
            .add_systems(Startup, spawn_camera)
            .add_systems(
                Update,
                (
                    mouse_look.run_if(in_state(GameState::InMatch)),
                    orbit_lobby.run_if(in_state(GameState::Lobby)),
                    camera_follow,
                    cursor_grab,
                )
                    .chain(),
            )
            .add_systems(OnEnter(GameState::InMatch), reset_rig);
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        Name::new("camera"),
        Camera3d::default(),
        Transform::from_xyz(0.0, 30.0, 70.0),
        // Distance haze: the far rings dissolve into the clear colour, so
        // the playfield edge never reads as a mesh boundary.
        DistanceFog {
            color: crate::island::HAZE_COLOR,
            directional_light_color: Color::NONE,
            directional_light_exponent: 4.0,
            falloff: FogFalloff::Linear {
                start: 150.0,
                end: 540.0,
            },
        },
    ));
}

fn reset_rig(mut rig: ResMut<CameraRig>) {
    rig.initialized = false;
    rig.ads = 0.0;
    rig.boom_scale = 1.0;
    rig.pitch = -0.08;
}

/// Mouse-driven orbit. Sensitivity scales with FOV like the original.
fn mouse_look(mut rig: ResMut<CameraRig>, motion: Res<AccumulatedMouseMotion>) {
    let fov_scale = rig.fov / BASE_FOV;
    let sens = 0.0022 * fov_scale;
    rig.yaw += motion.delta.x * sens;
    rig.pitch -= motion.delta.y * sens;
    rig.pitch = rig.pitch.clamp(-1.3, 1.3);
}

/// Slow showcase orbit while in the lobby.
fn orbit_lobby(mut rig: ResMut<CameraRig>, time: Res<Time>) {
    rig.orbit_yaw += time.delta_secs() * 0.08;
}

fn cursor_grab(
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    state: Res<State<GameState>>,
) {
    let Ok(mut window) = windows.single_mut() else { return };
    let (grab, visible) = match state.get() {
        GameState::InMatch => (CursorGrabMode::Locked, false),
        GameState::Lobby => (CursorGrabMode::None, true),
    };
    if window.cursor_options.grab_mode != grab {
        window.cursor_options.grab_mode = grab;
    }
    if window.cursor_options.visible != visible {
        window.cursor_options.visible = visible;
    }
}

fn camera_follow(
    mut rig: ResMut<CameraRig>,
    sim: Res<Sim>,
    actors: Res<ActorEntities>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<Camera3d>>,
    time: Res<Time>,
) {
    let dt = time.delta_secs().clamp(1e-5, 1.0 / 20.0);
    let Ok((mut transform, mut projection)) = cameras.single_mut() else {
        return;
    };

    // Lobby: cinematic orbit above the island centre.
    if sim.0.phase != lootopia_sim::match_flow::MatchPhase::InMatch {
        let r = 70.0;
        let y = 34.0;
        let yaw = rig.orbit_yaw;
        transform.translation = Vec3::new(yaw.sin() * r, y, yaw.cos() * r);
        transform.look_at(Vec3::new(0.0, 4.0, 0.0), Vec3::Y);
        if let Projection::Perspective(persp) = &mut *projection {
            persp.fov = BASE_FOV.to_radians();
        }
        rig.fov = BASE_FOV;
        return;
    }

    let Some(player_id) = actors.player else { return };
    let Some(player) = sim.0.actor(player_id) else { return };

    // ADS eases between hip and aimed framings.
    let ads_target = if player.aiming { 1.0 } else { 0.0 };
    rig.ads += (ads_target - rig.ads) * exp_damp(ADS_RATE, dt);

    // FOV: slide widens a little, sprint widens more; ADS never zooms.
    let target_fov = if player.sliding {
        SLIDE_FOV
    } else if player.sprinting && !player.aiming {
        SPRINT_FOV
    } else {
        BASE_FOV
    };
    rig.fov += (target_fov - rig.fov) * exp_damp(10.0, dt);
    if let Projection::Perspective(persp) = &mut *projection {
        persp.fov = rig.fov.to_radians();
    }

    let pivot = Vec3::new(
        player.position.x,
        player.position.y + if player.crouched { 1.12 } else { 1.52 },
        player.position.z,
    );
    let direction = Vec3::new(
        rig.yaw.sin() * rig.pitch.cos(),
        rig.pitch.sin(),
        rig.yaw.cos() * rig.pitch.cos(),
    );
    // Screen-right in this yaw convention (forward is +Z at yaw 0).
    let right = Vec3::new(-rig.yaw.cos(), 0.0, rig.yaw.sin());
    let distance = HIP_BOOM + (ADS_BOOM - HIP_BOOM) * rig.ads;
    let shoulder = -0.78 + (-0.9 - -0.78) * rig.ads;
    let boom = direction * -distance + right * shoulder;
    let boom_len = boom.length();

    // Pull the boom in short of terrain that blocks it.
    let mut want_scale = 1.0;
    let dir_norm = boom / boom_len;
    let mut t = 0.5f32;
    while t <= boom_len {
        let p = pivot + dir_norm * t;
        if p.y < terrain_height_at(p.x, p.z) + 0.15 {
            want_scale = ((t - BOOM_MARGIN) / boom_len).clamp(MIN_BOOM / boom_len, 1.0);
            break;
        }
        t += 0.5;
    }
    if want_scale < rig.boom_scale {
        rig.boom_scale += (want_scale - rig.boom_scale) * exp_damp(PULL_IN_RATE, dt);
        rig.boom_scale = rig.boom_scale.min(want_scale);
    } else {
        rig.boom_scale += (want_scale - rig.boom_scale) * exp_damp(PULL_OUT_RATE, dt);
    }

    let mut camera_pos = pivot + boom * rig.boom_scale;
    camera_pos.y = camera_pos
        .y
        .max(player.position.y + 0.35)
        .max(terrain_height_at(camera_pos.x, camera_pos.z) + 0.3)
        .max(SEA_LEVEL + 0.35);
    transform.translation = camera_pos;
    let look_target = pivot + direction * 20.0;
    transform.look_at(look_target, Vec3::Y);
}
