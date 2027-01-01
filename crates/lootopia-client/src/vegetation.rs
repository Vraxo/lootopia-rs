//! Static world dressing: trees and rocks from `lootopia_core::vegetation`.
//!
//! Four shared meshes and four shared materials; every instance is a
//! parented group of primitives scaled from the placement data. No
//! assets, no per-instance geometry — the GPU sees ~4 unique meshes.
//! Vegetation is pure dressing (no colliders), matching the original
//! where buildings block movement and trees do not.

use bevy::math::primitives::{Cone, Cylinder};
use bevy::pbr::StandardMaterial;
use bevy::prelude::*;
use bevy::render::mesh::{MeshBuilder, SphereKind, SphereMeshBuilder};
use lootopia_core::vegetation::{vegetation_instances, VegetationKind, DEFAULT_SEED};

pub struct VegetationPlugin;

impl Plugin for VegetationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (setup_vegetation_assets, spawn_vegetation).chain());
    }
}

/// Shared meshes + materials for every instance.
#[derive(Resource)]
struct VegetationAssets {
    trunk: Handle<Mesh>,
    cone: Handle<Mesh>,
    canopy: Handle<Mesh>,
    rock: Handle<Mesh>,
    trunk_mat: Handle<StandardMaterial>,
    pine_mat: Handle<StandardMaterial>,
    leaf_mat: Handle<StandardMaterial>,
    rock_mat: Handle<StandardMaterial>,
}

fn setup_vegetation_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Unit primitives, scaled per part: one cone, one trunk, one ball, one rock.
    let cone = meshes.add(Mesh::from(Cone::new(1.0, 1.0)));
    let trunk = meshes.add(Mesh::from(Cylinder::new(1.0, 1.0)));
    let canopy = meshes.add(SphereMeshBuilder::new(1.0, SphereKind::Ico { subdivisions: 1 }).build());
    let rock = meshes.add(SphereMeshBuilder::new(1.0, SphereKind::Ico { subdivisions: 1 }).build());

    let trunk_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.35, 0.25, 0.17),
        perceptual_roughness: 0.95,
        ..default()
    });
    let pine_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.30, 0.16),
        perceptual_roughness: 0.95,
        ..default()
    });
    let leaf_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.44, 0.18),
        perceptual_roughness: 0.95,
        ..default()
    });
    let rock_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.44, 0.42),
        perceptual_roughness: 1.0,
        ..default()
    });

    commands.insert_resource(VegetationAssets {
        trunk,
        cone,
        canopy,
        rock,
        trunk_mat,
        pine_mat,
        leaf_mat,
        rock_mat,
    });
}

fn spawn_vegetation(mut commands: Commands, assets: Res<VegetationAssets>) {
    for inst in vegetation_instances(DEFAULT_SEED) {
        let anchor = Transform::from_xyz(inst.x, inst.y, inst.z)
            .with_rotation(Quat::from_rotation_y(inst.yaw))
            .with_scale(Vec3::splat(inst.scale));
        match inst.kind {
            VegetationKind::Pine => {
                commands
                    .spawn((Name::new("pine"), anchor))
                    .with_children(|parent| {
                        parent.spawn((
                            Mesh3d(assets.trunk.clone()),
                            MeshMaterial3d(assets.trunk_mat.clone()),
                            Transform::from_xyz(0.0, 0.95, 0.0).with_scale(Vec3::new(0.16, 1.9, 0.16)),
                        ));
                        parent.spawn((
                            Mesh3d(assets.cone.clone()),
                            MeshMaterial3d(assets.pine_mat.clone()),
                            Transform::from_xyz(0.0, 2.55, 0.0).with_scale(Vec3::new(1.45, 3.0, 1.45)),
                        ));
                        parent.spawn((
                            Mesh3d(assets.cone.clone()),
                            MeshMaterial3d(assets.pine_mat.clone()),
                            Transform::from_xyz(0.0, 4.15, 0.0).with_scale(Vec3::new(0.92, 2.2, 0.92)),
                        ));
                    });
            }
            VegetationKind::Broadleaf => {
                commands
                    .spawn((Name::new("tree"), anchor))
                    .with_children(|parent| {
                        parent.spawn((
                            Mesh3d(assets.trunk.clone()),
                            MeshMaterial3d(assets.trunk_mat.clone()),
                            Transform::from_xyz(0.0, 1.2, 0.0).with_scale(Vec3::new(0.20, 2.4, 0.20)),
                        ));
                        parent.spawn((
                            Mesh3d(assets.canopy.clone()),
                            MeshMaterial3d(assets.leaf_mat.clone()),
                            Transform::from_xyz(0.0, 3.3, 0.0).with_scale(Vec3::new(1.9, 1.55, 1.9)),
                        ));
                    });
            }
            VegetationKind::Rock => {
                commands
                    .spawn((Name::new("rock"), anchor))
                    .with_children(|parent| {
                        parent.spawn((
                            Mesh3d(assets.rock.clone()),
                            MeshMaterial3d(assets.rock_mat.clone()),
                            Transform::from_xyz(0.0, 0.30, 0.0).with_scale(Vec3::new(1.05, 0.65, 0.8)),
                        ));
                    });
            }
        }
    }
}
