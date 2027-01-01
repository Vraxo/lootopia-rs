//! Players, bots and the simulation bridge.
//!
//! Input feeds the pure `lootopia-sim` world; a visual sync pass copies
//! actor state onto placeholder capsule meshes. Movement tiers, slide
//! physics, storm damage and combat all live in `lootopia-core` /
//! `lootopia-sim`, shared with the dedicated server.

use bevy::prelude::*;
use lootopia_core::movement::{
    slide_entry_velocity, step_ground, step_slide, MoveInput, SlideState, SLIDE_HOLD_TIME,
    SLIDE_MIN_ENTRY_SPEED,
};
use lootopia_core::terrain::terrain_height_at;
use lootopia_core::weapons::{WeaponKind, WEAPON_DEFS};
use lootopia_sim::actor::{ActorId, Team};
use lootopia_sim::combat::{apply_shot, Shot};
use lootopia_sim::match_flow::MatchPhase;
use lootopia_sim::physics::{jump, move_body, slope_at};

use crate::camera::CameraRig;
use crate::game_state::{GameState, Sim};
use crate::island::character_mesh;

/// Visual placeholder for one actor.
#[derive(Component)]
pub struct CharacterVisual {
    pub actor: ActorId,
}

/// Entity handles for the actors currently in the match.
#[derive(Resource, Default)]
pub struct ActorEntities {
    pub map: Vec<(ActorId, Entity)>,
    pub player: Option<ActorId>,
}

/// Player input state carried between frames.
#[derive(Resource)]
pub struct PlayerFlags {
    /// Seconds Ctrl has been held since the press that may start a slide;
    /// -1 when idle (mirrors the original's trigger).
    pub crouch_held_time: f32,
    /// Crouch toggle state.
    pub crouch_toggled: bool,
}

impl Default for PlayerFlags {
    fn default() -> Self {
        Self { crouch_held_time: -1.0, crouch_toggled: false }
    }
}

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActorEntities>()
            .init_resource::<PlayerFlags>()
            .add_systems(OnEnter(GameState::InMatch), enter_match)
            .add_systems(OnExit(GameState::InMatch), exit_match)
            .add_systems(
                Update,
                (
                    sim_tick,
                    player_step,
                    bots_step,
                    sync_visuals,
                    check_match_end,
                )
                    .chain()
                    .run_if(in_state(GameState::InMatch)),
            )
            .add_systems(Update, lobby_transitions);
    }
}

/// Spawn the player + bots, scatter spawns, and build capsule visuals.
fn enter_match(
    mut commands: Commands,
    mut sim: ResMut<Sim>,
    mut actors: ResMut<ActorEntities>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let world = &mut sim.0;
    // Fresh roster for this match.
    world.actors.clear();
    let spawn_pos = glam::Vec3::new(0.0, terrain_height_at(0.0, 6.0), 6.0);
    let player_id = world.spawn_actor("Player", Team(0), spawn_pos);
    for i in 0..4u64 {
        let a = i as f32 * 1.7;
        let pos = glam::Vec3::new(a.cos() * 25.0, 0.0, a.sin() * 25.0);
        let id = world.spawn_actor(format!("Bot {}", i + 1), Team((i + 1) as u8), pos);
        if let Some(bot) = world.actor_mut(id) {
            bot.is_bot = true;
        }
    }
    world.start_match();

    let mesh = meshes.add(character_mesh());
    let player_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.50, 0.90),
        perceptual_roughness: 0.6,
        ..default()
    });
    let bot_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.30, 0.25),
        perceptual_roughness: 0.6,
        ..default()
    });

    actors.map.clear();
    for actor in &world.actors {
        let mat = if actor.is_bot { bot_mat.clone() } else { player_mat.clone() };
        let entity = commands
            .spawn((
                CharacterVisual { actor: actor.id },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(actor.position),
            ))
            .id();
        actors.map.push((actor.id, entity));
    }
    actors.player = Some(player_id);
    println!("[match] started — {} actors", world.actors.len());
}

fn exit_match(mut commands: Commands, mut actors: ResMut<ActorEntities>) {
    for (_, entity) in actors.map.drain(..) {
        commands.entity(entity).despawn();
    }
    actors.player = None;
}

/// Advance the match clock: storm closing + storm damage.
fn sim_tick(mut sim: ResMut<Sim>, time: Res<Time>) {
    let dt = time.delta_secs().clamp(1e-5, 1.0 / 20.0);
    sim.0.tick_storm(dt);
}

/// Keyboard/mouse → simulation input for the local player.
fn player_step(
    mut sim: ResMut<Sim>,
    mut flags: ResMut<PlayerFlags>,
    rig: Res<CameraRig>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
) {
    let world = &mut sim.0;
    let dt = time.delta_secs().clamp(1e-5, 1.0 / 20.0);

    // --- Input ---
    let x = (keys.pressed(KeyCode::KeyD) as i32 - keys.pressed(KeyCode::KeyA) as i32) as f32;
    let z = (keys.pressed(KeyCode::KeyW) as i32 - keys.pressed(KeyCode::KeyS) as i32) as f32;
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);

    // A shot to resolve after the mutable phase ends (avoids borrowing
    // the actor list twice).
    let mut pending_shot: Option<Shot> = None;

    {
        let player = world.actors.first_mut().expect("player exists");
        player.yaw = rig.yaw;
        player.pitch = rig.pitch;

    // Slide trigger: hold Ctrl while sprinting on the ground; a quick tap
    // toggles crouch instead (original `updateSlideTrigger`).
    if keys.just_pressed(KeyCode::ControlLeft) || keys.just_pressed(KeyCode::ControlRight) {
        flags.crouch_held_time = 0.0;
    }
    if !ctrl && flags.crouch_held_time >= 0.0 {
        // Released before the slide threshold: a plain crouch toggle.
        if flags.crouch_held_time < SLIDE_HOLD_TIME {
            flags.crouch_toggled = !flags.crouch_toggled;
        }
        flags.crouch_held_time = -1.0;
    }
    if flags.crouch_held_time >= 0.0 {
        flags.crouch_held_time += dt;
        if flags.crouch_held_time >= SLIDE_HOLD_TIME {
            flags.crouch_held_time = -1.0;
            let speed = (player.motion.vx * player.motion.vx + player.motion.vz * player.motion.vz).sqrt();
            let eligible = player.grounded
                && !player.aiming
                && shift
                && (x != 0.0 || z != 0.0)
                && speed >= SLIDE_MIN_ENTRY_SPEED;
            if eligible {
                let (ex, ez) = slide_entry_velocity(player.motion.vx, player.motion.vz);
                player.motion.vx = ex;
                player.motion.vz = ez;
                player.slide = Some(SlideState { vx: ex, vz: ez, time: 0.0 });
                player.sliding = true;
            } else {
                flags.crouch_toggled = !flags.crouch_toggled;
            }
        }
    }

        let sliding = player.slide.is_some();
        let crouched = flags.crouch_toggled || sliding;
        // ADS needs a firearm, a grounded player and no reload in progress.
        player.aiming = mouse.pressed(MouseButton::Right)
            && player.weapon < 2
            && player.reload_remaining <= 0.0
            && player.grounded
            && !sliding;
        player.sprinting = shift && (x != 0.0 || z != 0.0) && !crouched && !player.aiming;
        player.crouched = crouched;

        let wading = lootopia_core::movement::wading_factor(player.position.y);
        let input = MoveInput {
            x,
            z,
            sprint: player.sprinting,
            crouched,
            aiming: player.aiming,
            sliding,
            wading,
        };

        // Direction in the camera frame: forward = (sin yaw, cos yaw),
        // screen-right = (-cos yaw, sin yaw) — matches the original.
        let (fx, fz) = (rig.yaw.sin(), rig.yaw.cos());
        let (rx, rz) = (-rig.yaw.cos(), rig.yaw.sin());
        let move_dir = glam::Vec2::new(rx * x + fx * z, rz * x + fz * z).normalize_or_zero();

        if let Some(slide) = &mut player.slide {
            let steer = if x != 0.0 || z != 0.0 { Some(move_dir) } else { None };
            let slope = slope_at(player.position.x, player.position.z);
            if step_slide(slide, steer, slope, dt).is_none() || !player.grounded {
                player.slide = None;
                player.sliding = false;
            } else {
                player.motion.vx = slide.vx;
                player.motion.vz = slide.vz;
            }
        } else {
            step_ground(&mut player.motion, move_dir, &input, dt);
        }

        // Jump / dodge.
        if keys.just_pressed(KeyCode::Space) {
            jump(player);
        }

        // Capsule physics: substepped integration with wall sliding.
        let capsule_h = if sliding { 1.05 } else if crouched { 1.3 } else { 1.8 };
        let (vx, vz) = (player.motion.vx, player.motion.vz);
        let res = move_body(player, vx, vz, dt, &world.colliders, capsule_h);
        player.motion.vx = res.vel_x;
        player.motion.vz = res.vel_z;
        player.move_speed = (res.actual_vel_x * res.actual_vel_x + res.actual_vel_z * res.actual_vel_z).sqrt();
        player.face = rig.yaw;

        // Weapons.
        if keys.just_pressed(KeyCode::Digit1) {
            player.weapon = 0;
        }
        if keys.just_pressed(KeyCode::Digit2) {
            player.weapon = 1;
        }
        if keys.just_pressed(KeyCode::Digit3) {
            player.weapon = 2;
        }
        let weapon = player.weapon;
        let def = WEAPON_DEFS[weapon];
        if player.reload_remaining > 0.0 {
            player.reload_remaining -= dt;
            if player.reload_remaining <= 0.0 {
                let need = def.mag_size.saturating_sub(player.ammo.ammo_of(weapon));
                let take = need.min(player.ammo.reserve_of(weapon));
                player.ammo.set_ammo(weapon, player.ammo.ammo_of(weapon) + take);
                player.ammo.set_reserve(weapon, player.ammo.reserve_of(weapon) - take);
            }
        }
        if keys.just_pressed(KeyCode::KeyR)
            && player.reload_remaining <= 0.0
            && def.kind != WeaponKind::ShieldPotion
            && player.ammo.ammo_of(weapon) < def.mag_size
            && player.ammo.reserve_of(weapon) > 0
        {
            player.reload_remaining = def.reload_time;
        }
        player.fire_cooldown = (player.fire_cooldown - dt).max(0.0);
        if mouse.pressed(MouseButton::Left) && player.fire_cooldown <= 0.0 {
            if def.kind == WeaponKind::ShieldPotion {
                // Consumable: refill shield.
                player.health.shield = 50.0;
                player.fire_cooldown = 1.0;
            } else if player.ammo.ammo_of(weapon) > 0 {
                player.ammo.set_ammo(weapon, player.ammo.ammo_of(weapon) - 1);
                player.fire_cooldown = 1.0 / def.fire_rate;
                let pitch = rig.pitch;
                let dir = glam::Vec3::new(
                    rig.yaw.sin() * pitch.cos(),
                    pitch.sin(),
                    rig.yaw.cos() * pitch.cos(),
                );
                let origin = player.position + glam::Vec3::new(0.0, 1.5, 0.0);
                pending_shot = Some(Shot { origin, direction: dir, weapon, shooter: player.id });
            } else if player.ammo.reserve_of(weapon) > 0 {
                player.reload_remaining = def.reload_time;
            }
        }
    }

    if let Some(shot) = pending_shot {
        if let Some((target, killed)) = apply_shot(&shot, &mut world.actors, &world.colliders) {
            println!("[combat] hit actor {target}{}", if killed { ", killed" } else { "" });
        }
    }
}

/// Bots: decide + integrate one step each.
fn bots_step(mut sim: ResMut<Sim>, time: Res<Time>) {
    let world = &mut sim.0;
    let dt = time.delta_secs().clamp(1e-5, 1.0 / 20.0);
    let bot_ids: Vec<ActorId> = world.actors.iter().filter(|a| a.is_bot).map(|a| a.id).collect();
    for id in bot_ids {
        let input = lootopia_sim::bots::decide_bot_input(world, id, world.elapsed);
        // Movement + stance first; collect a shot to resolve afterwards.
        let mut pending: Option<(Shot, String)> = None;
        {
            // Index access (not `actor_mut`) so the actors borrow stays
            // disjoint from the colliders borrow in `move_body` below.
            let Some(index) = world.actors.iter().position(|a| a.id == id) else { continue };
            let bot = &mut world.actors[index];
            bot.yaw = input.aim_yaw;
            bot.pitch = input.aim_pitch;
            let wading = lootopia_core::movement::wading_factor(bot.position.y);
            let move_input = MoveInput {
                x: 0.0,
                z: 1.0,
                sprint: input.sprint,
                crouched: bot.crouched,
                aiming: input.fire,
                sliding: false,
                wading,
            };
            step_ground(&mut bot.motion, input.move_dir, &move_input, dt);
            let (vx, vz) = (bot.motion.vx, bot.motion.vz);
            let res = move_body(bot, vx, vz, dt, &world.colliders, 1.8);
            bot.motion.vx = res.vel_x;
            bot.motion.vz = res.vel_z;
            bot.move_speed = (res.actual_vel_x * res.actual_vel_x + res.actual_vel_z * res.actual_vel_z).sqrt();
            bot.face = input.aim_yaw;
            bot.fire_cooldown = (bot.fire_cooldown - dt).max(0.0);

            // Bots fire with aim jitter (gameplay jitter — unseeded is fine).
            if input.fire && bot.fire_cooldown <= 0.0 && bot.ammo.ammo_of(bot.weapon) > 0 {
                bot.ammo.set_ammo(bot.weapon, bot.ammo.ammo_of(bot.weapon) - 1);
                bot.fire_cooldown = 2.0 / WEAPON_DEFS[bot.weapon].fire_rate;
                let jitter = |v: f32| v + (rand::random::<f32>() - 0.5) * 0.06;
                let yaw = jitter(bot.yaw);
                let pitch = jitter(bot.pitch);
                let dir = glam::Vec3::new(yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos());
                let origin = bot.position + glam::Vec3::new(0.0, 1.5, 0.0);
                let shot = Shot { origin, direction: dir, weapon: bot.weapon, shooter: bot.id };
                pending = Some((shot, bot.name.clone()));
            }
        }
        if let Some((shot, name)) = pending {
            if apply_shot(&shot, &mut world.actors, &world.colliders).is_some() {
                println!("[combat] bot {name} landed a hit");
            }
        }
    }
}

/// Copy simulation state onto the placeholder meshes.
fn sync_visuals(sim: Res<Sim>, mut visuals: Query<(&CharacterVisual, &mut Transform)>) {
    for (visual, mut transform) in &mut visuals {
        let Some(actor) = sim.0.actor(visual.actor) else { continue };
        transform.translation = actor.position;
        transform.rotation = Quat::from_rotation_y(actor.face);
        transform.scale.y = if actor.crouched { 0.78 } else { 1.0 };
    }
}

fn check_match_end(sim: Res<Sim>, mut next_state: ResMut<NextState<GameState>>) {
    if sim.0.phase == MatchPhase::Ended {
        let survivors: Vec<String> = sim
            .0
            .actors
            .iter()
            .filter(|a| a.health.is_alive())
            .map(|a| a.name.clone())
            .collect();
        println!("[match] ended — survivors: {}", survivors.join(", "));
        next_state.set(GameState::Lobby);
    }
}

/// Enter starts a match from the lobby; Escape returns to the lobby.
fn lobby_transitions(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if keys.just_pressed(KeyCode::Enter) && state.get() == &GameState::Lobby {
        next_state.set(GameState::InMatch);
    }
    if keys.just_pressed(KeyCode::Escape) && state.get() == &GameState::InMatch {
        next_state.set(GameState::Lobby);
    }
}
