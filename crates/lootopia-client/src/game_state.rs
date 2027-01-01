//! Lobby/match states and the authoritative simulation resource.

use bevy::prelude::*;
use lootopia_sim::match_flow::{Playlist, World as SimWorld};

#[derive(States, Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum GameState {
    #[default]
    Lobby,
    InMatch,
}

/// The authoritative gameplay world. Rendering observes this; it never
/// owns gameplay rules. In this baseline slice the client is also the
/// authority for solo/bot play — online matches hand the same `World`
/// to the dedicated server (see crates/lootopia-server).
#[derive(Resource)]
pub struct Sim(pub SimWorld);

pub struct GameStatePlugin;

impl Plugin for GameStatePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .insert_resource(Sim(SimWorld::new(Playlist::Solo)));
    }
}
