//! Storm wall visual: an unlit translucent cylinder scaled to the
//! authoritative radius from `lootopia-core::storm`. The shader work
//! (churn, ceiling, fog integration) lands with the rendering phase.

use bevy::math::primitives::Cylinder3d;
use bevy::pbr::StandardMaterial;
use bevy::prelude::*;

use crate::game_state::{GameState, Sim};

#[derive(Component)]
struct StormWall;

#[derive(Resource)]
struct StormVisual {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

pub struct StormPlugin;

impl Plugin for StormPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(OnEnter(GameState::InMatch), spawn_wall)
            .add_systems(OnExit(GameState::InMatch), despawn_wall)
            .add_systems(Update, update_wall.run_if(in_state(GameState::InMatch)));
    }
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let mesh = meshes.add(Mesh::from(Cylinder3d::new(1.0, 1.0)));
    let material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.55, 0.28, 0.65, 0.30),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.insert_resource(StormVisual { mesh, material });
}

fn spawn_wall(mut commands: Commands, visual: Res<StormVisual>) {
    commands.spawn((
        StormWall,
        Mesh3d(visual.mesh.clone()),
        MeshMaterial3d(visual.material.clone()),
        Transform::from_xyz(0.0, 40.0, 0.0),
    ));
}

fn despawn_wall(mut commands: Commands, walls: Query<(Entity, &StormWall)>) {
    for (entity, _) in &walls {
        commands.entity(entity).despawn();
    }
}

fn update_wall(sim: Res<Sim>, mut walls: Query<&mut Transform, With<StormWall>>) {
    let Ok(mut transform) = walls.single_mut() else { return };
    let radius = sim.0.storm_radius();
    transform.scale = Vec3::new(radius, 120.0, radius);
}
