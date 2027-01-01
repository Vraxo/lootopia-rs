//! Minimal Bevy UI HUD: vitals, ammo, match state. The full HUD
//! (minimap, portraits, prompts) lands with the gameplay phase; this
//! baseline already proves the UI bridge from simulation state.

use bevy::prelude::*;
use lootopia_core::weapons::WEAPON_DEFS;

use crate::game_state::{GameState, Sim};

#[derive(Component)]
struct HudStats;

#[derive(Component)]
struct HudHints;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_hud).add_systems(Update, update_hud);
    }
}

fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        HudStats,
        Text::new("LOOTOPIA"),
        TextFont { font_size: 22.0, ..default() },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            left: Val::Px(16.0),
            ..default()
        },
    ));
    commands.spawn((
        HudHints,
        Text::new("Enter: start match · WASD move · Shift sprint · Ctrl tap crouch / hold slide · Space jump · 1/2/3 weapons · R reload · LMB fire · RMB aim · Esc lobby"),
        TextFont { font_size: 15.0, ..default() },
        TextColor(Color::srgb(0.88, 0.92, 1.0)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(10.0),
            left: Val::Px(16.0),
            ..default()
        },
    ));
}

fn update_hud(sim: Res<Sim>, state: Res<State<GameState>>, mut stats: Query<&mut Text, With<HudStats>>) {
    let Ok(mut text) = stats.single_mut() else { return };
    let world = &sim.0;
    let line = if state.get() == &GameState::InMatch {
        let weapon = world.actors.first().map(|a| a.weapon).unwrap_or(0);
        let def = &WEAPON_DEFS[weapon];
        match world.actors.first() {
            Some(player) => format!(
                "HP {} | Shield {} | {} {} / {} | Alive {} | Storm {:.0} m | {:01}:{:02}",
                player.health.hp.round() as i32,
                player.health.shield.round() as i32,
                def.name,
                player.ammo.ammo_of(weapon),
                player.ammo.reserve_of(weapon),
                world.alive_count(),
                world.storm_radius(),
                (world.elapsed / 60.0) as i32,
                (world.elapsed % 60.0) as i32,
            ),
            None => "In match…".to_string(),
        }
    } else {
        "LOBBY — press Enter to drop".to_string()
    };
    *text = Text::new(line);
}
