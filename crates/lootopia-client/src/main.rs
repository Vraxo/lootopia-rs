//! Lootopia — native Bevy client.
//!
//! Plugins: `island` (terrain, lighting, sea), `player` (simulation
//! bridge, input, bots, visuals), `camera` (third-person rig),
//! `storm` (storm wall), `hud` (Bevy UI), `game_state` (lobby/match
//! states and the authoritative `sim::World` resource).

use bevy::prelude::*;
use bevy::window::{ExitCondition, Window, WindowPlugin, WindowResolution};

mod buildings;
mod camera;
mod game_state;
mod hud;
mod island;
mod player;
mod storm;
mod vegetation;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Lootopia".into(),
                    resolution: WindowResolution::new(1280.0, 720.0),
                    ..default()
                }),
                exit_condition: ExitCondition::OnPrimaryClosed,
                close_when_requested: true,
            }),
            game_state::GameStatePlugin,
            island::IslandPlugin,
            vegetation::VegetationPlugin,
            buildings::BuildingsPlugin,
            player::PlayerPlugin,
            camera::CameraPlugin,
            storm::StormPlugin,
            hud::HudPlugin,
        ))
        .run();
}
