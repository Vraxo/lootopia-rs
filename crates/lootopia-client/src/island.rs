//! Island: terrain meshes, lighting, sea.
//!
//! The height field in `lootopia-core::terrain` is the single source of
//! truth: this module only triangulates it. The 1 m gameplay lattice is
//! wrapped by three coarser rings that carry the same profile out to the
//! far ridgelines, exactly like the original's chunked terrain (chunks
//! are merged here for a smaller baseline; per-tile culling returns with
//! the vegetation pass).

use bevy::math::primitives::{Capsule3d, Cylinder, Plane3d};
use bevy::pbr::StandardMaterial;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, Mesh, Meshable};
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::PrimitiveTopology;
use lootopia_core::biome::vertex_color_at;
use lootopia_core::terrain::{height_grid, terrain_profile_at, SEA_LEVEL, TERRAIN_HALF_SIZE, TERRAIN_SEGMENTS, TERRAIN_SIZE};

/// Sun position relative to the island, matching the original's sky rig.
pub const SUN_POS: Vec3 = Vec3::new(32.0, 52.0, 25.0);
/// Haze colour at the horizon.
pub const HAZE_COLOR: Color = Color::srgb(0.612, 0.769, 0.894);

pub struct IslandPlugin;

impl Plugin for IslandPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (setup_lighting, build_island).chain());
    }
}

fn setup_lighting(mut commands: Commands) {
    commands.insert_resource(ClearColor(HAZE_COLOR));
    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.62, 0.72, 0.95),
        brightness: 200.0,
        ..default()
    });
    // Warm afternoon sun: the fallback rig (superseded by cascaded shadow
    // maps in the rendering phase; Bevy's directional shadow maps cover
    // the baseline).
    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(SUN_POS.x, SUN_POS.y, SUN_POS.z).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn build_island(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    // The terrain carries its colours per vertex (see `lootopia_core::biome`);
    // white here so the attribute shades alone.
    let terrain_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 1.0,
        metallic: 0.0,
        ..default()
    });

    // Inner lattice: the shared 1 m gameplay grid, re-read from the cache.
    let grid = height_grid();
    let grid_side = (TERRAIN_SEGMENTS + 1) as i64;
    let inner = |x: f32, z: f32| -> f32 {
        let ix = (x + TERRAIN_HALF_SIZE).round() as i64;
        let iz = (z + TERRAIN_HALF_SIZE).round() as i64;
        if (0..grid_side).contains(&ix) && (0..grid_side).contains(&iz) {
            grid[(iz * grid_side + ix) as usize]
        } else {
            terrain_profile_at(x, z)
        }
    };
    spawn_patch(
        &mut commands,
        &mut meshes,
        &terrain_mat,
        -TERRAIN_HALF_SIZE,
        -TERRAIN_HALF_SIZE,
        TERRAIN_SEGMENTS,
        1.0,
        inner,
    );

    // Rings: 120-240 m at 4 m, 240-480 m at 8 m, 480-960 m at 16 m.
    let mut reach = TERRAIN_HALF_SIZE;
    for step in [4.0f32, 8.0, 16.0] {
        let cells = (reach / step) as usize;
        for tz in -2i32..2 {
            for tx in -2i32..2 {
                if (-1..1).contains(&tx) && (-1..1).contains(&tz) {
                    continue;
                }
                spawn_patch(
                    &mut commands,
                    &mut meshes,
                    &terrain_mat,
                    tx as f32 * reach,
                    tz as f32 * reach,
                    cells,
                    step,
                    terrain_profile_at,
                );
            }
        }
        reach *= 2.0;
    }

    // The sea: a flat plane at mean sea level. Waves and shore foam return
    // with the backdrop system.
    let sea_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.33, 0.42),
        perceptual_roughness: 0.25,
        metallic: 0.1,
        ..default()
    });
    commands.spawn((
        Name::new("sea"),
        Mesh3d(meshes.add(Mesh::from(Plane3d::default().mesh().size(2400.0, 2400.0)))),
        MeshMaterial3d(sea_mat),
        Transform::from_xyz(0.0, SEA_LEVEL, 0.0),
    ));

    // Placeholder POI markers: cylinders at each POI centre until the
    // village kit is ported.
    let poi_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.75, 0.62, 0.35),
        perceptual_roughness: 0.9,
        ..default()
    });
    for (i, &(x, z)) in lootopia_core::terrain::POI_CENTERS.iter().enumerate() {
        let y = lootopia_core::terrain::terrain_height_at(x, z);
        commands.spawn((
            Name::new(format!("poi-{i}")),
            Mesh3d(meshes.add(Mesh::from(Cylinder::new(0.4, 3.0)))),
            MeshMaterial3d(poi_mat.clone()),
            Transform::from_xyz(x, y + 1.5, z),
        ));
    }
}

/// Regular height-field patch; normals come from a padded height sample
/// ring so neighbouring patches never seam (same approach as the original).
fn spawn_patch(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    material: &Handle<StandardMaterial>,
    x0: f32,
    z0: f32,
    cells: usize,
    step: f32,
    height_at: impl Fn(f32, f32) -> f32,
) {
    let side = cells + 1;
    let pad = side + 2;
    let mut heights = vec![0.0f32; pad * pad];
    for iz in 0..pad {
        for ix in 0..pad {
            heights[iz * pad + ix] = height_at(x0 + (ix as f32 - 1.0) * step, z0 + (iz as f32 - 1.0) * step);
        }
    }
    let mut positions = Vec::with_capacity(side * side);
    let mut normals = Vec::with_capacity(side * side);
    let mut uvs = Vec::with_capacity(side * side);
    let mut colors = Vec::with_capacity(side * side);
    for iz in 0..side {
        for ix in 0..side {
            let at = (iz + 1) * pad + ix + 1;
            let x = x0 + ix as f32 * step;
            let z = z0 + iz as f32 * step;
            positions.push([x, heights[at], z]);
            uvs.push([ix as f32 * step / TERRAIN_SIZE, iz as f32 * step / TERRAIN_SIZE]);
            let nx = heights[at - 1] - heights[at + 1];
            let nz = heights[at - pad] - heights[at + pad];
            let inv = 1.0 / (nx * nx + (2.0 * step) * (2.0 * step) + nz * nz).sqrt();
            normals.push([nx * inv, 2.0 * step * inv, nz * inv]);
            colors.push(vertex_color_at(x, z));
        }
    }
    let mut indices = Vec::with_capacity(cells * cells * 6);
    for iz in 0..cells {
        for ix in 0..cells {
            let a = (iz * side + ix) as u32;
            let s = side as u32;
            indices.extend_from_slice(&[a, a + s, a + 1, a + 1, a + s, a + s + 1]);
        }
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    commands.spawn((
        Name::new("terrain"),
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(material.clone()),
    ));
}

/// Placeholder capsule for actors until the skinned glTF character lands.
/// Full length 1.0 + two caps of 0.4 ⇒ the 1.8 m capsule the physics uses.
pub fn character_mesh() -> Mesh {
    Mesh::from(Capsule3d::new(0.4, 1.0))
}
