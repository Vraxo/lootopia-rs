//! POI settlements: the cottage kit, rendered from `lootopia_core::poi`.
//!
//! Every cottage is a parented group of primitive parts placed in the
//! cottage's local frame (origin at the ground centre, yaw applied by the
//! parent), mirroring the TS `body` matrix. Colliders are not created
//! here — they come from `World::new` via the same `poi` module, so what
//! blocks movement is exactly what you see. Doors are parented pivots at
//! the hinge; the interaction key (E) toggles the sim's gap collider and
//! the leaf swings like the original (`buildings.ts`).

use bevy::math::primitives::Cuboid;
use bevy::pbr::StandardMaterial;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, Mesh, RenderAssetUsages};
use bevy::render::render_resource::PrimitiveTopology;
use lootopia_core::poi::{
    cottage_ground, cottage_specs, house_look, DoorGate, BASE, DOOR_H, DOOR_W, EAVE, POI_NAMES,
    ROOF_RISE, VERGE, WALL_T,
};
use lootopia_core::rng::Rng;
use lootopia_core::terrain::{terrain_height_at, POI_CENTERS};

use crate::game_state::{GameState, Sim};
use crate::player::ActorEntities;

/// A cottage door pivot: local origin at the hinge, plank extending +X.
#[derive(Component)]
struct DoorLeafPivot {
    gate: usize,
    angle: f32,
}

/// World-facing POI name labels.
#[derive(Component)]
struct BillboardLabel;

/// Fully-closed door swing of the original (buildings.ts maxOpen).
const DOOR_MAX_OPEN: f32 = 1.4;
/// Door animation rate (buildings.ts: diff * min(1, dt * 5.5)).
const DOOR_RATE: f32 = 5.5;

pub struct BuildingsPlugin;

impl Plugin for BuildingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (setup_villages, spawn_labels).chain())
            .add_systems(
                Update,
                (
                    door_interact.run_if(in_state(GameState::InMatch)),
                    animate_doors,
                    billboard_labels,
                ),
            );
    }
}

fn hex_color(hex: u32) -> Color {
    Color::srgb_u8((hex >> 16) as u8, ((hex >> 8) & 0xff) as u8, (hex & 0xff) as u8)
}

fn setup_villages(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for poi in 0..POI_CENTERS.len() {
        for spec in cottage_specs(poi) {
            let ground = cottage_ground(spec.x, spec.z);
            let gate = poi * 4 + spec.slot;
            let look = house_look(poi, spec.slot);
            commands
                .spawn((
                    Name::new(format!("{}-{}", POI_NAMES[poi], spec.slot)),
                    Transform::from_xyz(spec.x, ground, spec.z)
                        .with_rotation(Quat::from_rotation_y(spec.yaw)),
                ))
                .with_children(|parent| {
                    build_cottage(parent, &mut meshes, &mut materials, &spec, gate, look);
                });
        }
    }
}

fn spawn_labels(mut commands: Commands) {
    for (i, &(x, z)) in POI_CENTERS.iter().enumerate() {
        let y = terrain_height_at(x, z) + 10.4;
        commands.spawn((
            Name::new(format!("label-{}", POI_NAMES[i])),
            Text2d(POI_NAMES[i].to_string()),
            TextFont {
                font_size: 44.0,
                ..default()
            },
            TextColor(Color::srgb_u8(0xff, 0xe5, 0x66)),
            Transform::from_xyz(x, y, z),
            BillboardLabel,
        ));
    }
}

// ---------------------------------------------------------------------------
// Part builders
// ---------------------------------------------------------------------------

fn box_part(
    parent: &mut ChildSpawner,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    size: (f32, f32, f32),
    at: (f32, f32, f32),
    material: &Handle<StandardMaterial>,
    rotation: Option<Quat>,
) {
    let mut t = Transform::from_xyz(at.0, at.1, at.2);
    if let Some(r) = rotation {
        t.rotation = r;
    }
    parent.spawn((
        Mesh3d(meshes.add(Mesh::from(Cuboid::new(size.0 / 2.0, size.1 / 2.0, size.2 / 2.0)))),
        MeshMaterial3d(material.clone()),
        t,
    ));
}

fn solid(
    materials: &mut Assets<StandardMaterial>,
    hex: u32,
    roughness: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: hex_color(hex),
        perceptual_roughness: roughness,
        ..default()
    })
}

/// One window: dark glass proud of the wall, trim board behind it.
#[allow(clippy::too_many_arguments)]
fn window(
    parent: &mut ChildSpawner,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    px: f32,
    pz: f32,
    ry: f32,
    ww: f32,
    wh: f32,
    y: f32,
    glass: &Handle<StandardMaterial>,
    trim: &Handle<StandardMaterial>,
) {
    let rot = Some(Quat::from_rotation_y(ry));
    box_part(parent, meshes, materials, (ww, wh, 0.035), (px, y, pz), glass, rot);
    box_part(parent, meshes, materials, (ww + 0.14, wh + 0.14, 0.05), (px, y, pz), trim, rot);
}

/// Vertical triangular prism closing a gable wall (flat-shaded).
fn gable_mesh(thickness: f32, half_width: f32, rise: f32) -> Mesh {
    let t = thickness / 2.0;
    let mut positions = Vec::with_capacity(6);
    positions.push([-t, 0.0, -half_width]);
    positions.push([-t, 0.0, half_width]);
    positions.push([-t, rise, 0.0]);
    positions.push([t, 0.0, -half_width]);
    positions.push([t, 0.0, half_width]);
    positions.push([t, rise, 0.0]);
    // Outward-facing triangles: +x face, -x face, two slopes, bottom.
    let indices: Vec<u32> = vec![
        3, 5, 4, // +x
        1, 2, 0, // -x
        0, 2, 5, 0, 5, 3, // slope -z→ridge
        1, 4, 5, 1, 5, 2, // slope +z→ridge
        0, 3, 4, 0, 4, 1, // underside
    ];
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_indices(Indices::U32(indices));
    mesh.compute_flat_normals();
    mesh
}

fn build_cottage(
    parent: &mut ChildSpawner,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    spec: &lootopia_core::poi::CottageSpec,
    gate: usize,
    look: lootopia_core::poi::HouseLook,
) {
    let w = spec.w;
    let h = spec.h;
    let d = spec.d;
    let mut rng = Rng::new(1000 + spec.poi_index as u64 * 40 + spec.slot as u64 * 7);

    let wall = solid(materials, look.wall, 0.95);
    let trim = solid(materials, look.trim, 0.9);
    let door_mat = solid(materials, look.door, 0.85);
    let roof_mat = solid(materials, look.roof, 0.95);
    let timber = solid(materials, 0x857160, 0.95);
    let stone = solid(materials, 0x8e8b86, 1.0);
    let brick = solid(materials, 0x8c544a, 1.0);
    let glass = materials.add(StandardMaterial {
        base_color: Color::srgb(0.16, 0.24, 0.30),
        perceptual_roughness: 0.15,
        metallic: 0.35,
        ..default()
    });
    let lamp = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(0xff, 0xd9, 0x8f),
        emissive: LinearRgba::rgb(3.0, 2.0, 0.9),
        ..default()
    });

    // Foundation slab: top at BASE.
    box_part(parent, meshes, materials, (w + 0.2, 0.95, d + 0.2), (0.0, BASE - 0.475, 0.0), &stone, None);

    // Interior floor boards, visible through the door.
    box_part(parent, meshes, materials, (w - 0.08, 0.05, d - 0.08), (0.0, BASE - 0.025, 0.0), &timber, None);
    // Table + lamp on it (cottageInterior.ts).
    box_part(parent, meshes, materials, (1.15, 0.06, 0.7), (0.0, BASE + 0.75, d * 0.1), &timber, None);
    box_part(parent, meshes, materials, (0.12, 0.12, 0.12), (0.0, BASE + 1.08, d * 0.1), &lamp, None);

    // Walls: front split around the doorway, back, two sides.
    let panel_w = (w - DOOR_W) / 2.0;
    let panel_x = DOOR_W / 2.0 + panel_w / 2.0;
    for s in [-1.0f32, 1.0] {
        box_part(parent, meshes, materials, (panel_w, h, WALL_T), (s * panel_x, BASE + h / 2.0, d / 2.0), &wall, None);
    }
    box_part(parent, meshes, materials, (w, h, WALL_T), (0.0, BASE + h / 2.0, -d / 2.0), &wall, None);
    for s in [-1.0f32, 1.0] {
        box_part(parent, meshes, materials, (WALL_T, h, d), (s * w / 2.0, BASE + h / 2.0, 0.0), &wall, None);
    }

    // Gables closing the roof at each side wall.
    let run = d / 2.0 + EAVE;
    let rise = ROOF_RISE - ROOF_RISE * EAVE / run;
    let gable_mesh = meshes.add(gable_mesh(WALL_T, d / 2.0 + 0.02, rise));
    for s in [-1.0f32, 1.0] {
        parent.spawn((
            Mesh3d(gable_mesh.clone()),
            MeshMaterial3d(wall.clone()),
            Transform::from_xyz(s * w / 2.0, BASE + h, 0.0),
        ));
    }

    // Roof slopes: pivoted at the ridge, pitched down to the eaves.
    let ridge_y = BASE + h + rise + 0.08;
    let angle = ROOF_RISE.atan2(run);
    let length = (run * run + ROOF_RISE * ROOF_RISE).sqrt() + 0.02;
    let roof_size = (w + VERGE * 2.0, 0.09, length);
    for s in [-1.0f32, 1.0] {
        parent
            .spawn((
                Transform::from_xyz(0.0, ridge_y, 0.0)
                    .with_rotation(Quat::from_rotation_y(if s > 0.0 { 0.0 } else { std::f32::consts::PI })
                        * Quat::from_rotation_x(angle)),
            ))
            .with_children(|slope| {
                slope.spawn((
                    Mesh3d(meshes.add(Mesh::from(Cuboid::new(roof_size.0 / 2.0, roof_size.1 / 2.0, roof_size.2 / 2.0)))),
                    MeshMaterial3d(roof_mat.clone()),
                    Transform::from_xyz(0.0, -0.045, length / 2.0),
                ));
            });
    }

    // Chimney stack with corbelled crown (side picked by the cottage RNG).
    let cx = (if rng.next_f32() < 0.5 { 1.0 } else { -1.0 }) * w * 0.27;
    let cz = -d * 0.2;
    let top_y = ridge_y + 0.72;
    let bot_y = BASE + h - 0.2;
    box_part(parent, meshes, materials, (0.66, top_y - bot_y, 0.56), (cx, (top_y + bot_y) / 2.0, cz), &brick, None);
    box_part(parent, meshes, materials, (0.76, 0.1, 0.66), (cx, top_y - 0.12, cz), &brick, None);
    box_part(parent, meshes, materials, (0.84, 0.1, 0.74), (cx, top_y - 0.02, cz), &brick, None);
    box_part(parent, meshes, materials, (0.9, 0.07, 0.8), (cx, top_y + 0.065, cz), &stone, None);

    // Windows: two on the front facade (wide cottages), two on the back,
    // one per side, an attic light in each gable.
    let win_y = BASE + h * 0.54;
    if w >= 4.2 {
        let slot = w / 2.0 - 0.92;
        for s in [-1.0f32, 1.0] {
            window(parent, meshes, materials, s * slot, d / 2.0 + 0.02, 0.0, 0.62, 1.06, win_y, &glass, &trim);
        }
    }
    for s in [-1.0f32, 1.0] {
        window(parent, meshes, materials, s * w * 0.24, -d / 2.0 - 0.02, std::f32::consts::PI, 0.78, 1.06, win_y, &glass, &trim);
    }
    window(parent, meshes, materials, w / 2.0 + 0.02, 0.0, std::f32::consts::FRAC_PI_2, 0.78, 1.06, win_y, &glass, &trim);
    window(parent, meshes, materials, -w / 2.0 - 0.02, 0.0, -std::f32::consts::FRAC_PI_2, 0.78, 1.06, win_y, &glass, &trim);
    // Attic lights sit above the wall top, in the gable face.
    for s in [-1.0f32, 1.0] {
        window(parent, meshes, materials, s * w / 2.0, 0.0, s * std::f32::consts::FRAC_PI_2, 0.42, 0.52, BASE + h + 0.42, &glass, &trim);
    }

    // Door frame (static) + leaf pivot at the hinge.
    box_part(parent, meshes, materials, (0.09, DOOR_H + 0.09, 0.06), (-DOOR_W / 2.0 - 0.045, BASE + DOOR_H / 2.0, d / 2.0 + 0.02), &trim, None);
    box_part(parent, meshes, materials, (0.09, DOOR_H + 0.09, 0.06), (DOOR_W / 2.0 + 0.045, BASE + DOOR_H / 2.0, d / 2.0 + 0.02), &trim, None);
    box_part(parent, meshes, materials, (DOOR_W + 0.18, 0.09, 0.06), (0.0, BASE + DOOR_H + 0.045, d / 2.0 + 0.02), &trim, None);
    parent
        .spawn((
            Name::new("door"),
            DoorLeafPivot { gate, angle: 0.0 },
            Transform::from_xyz(-DOOR_W / 2.0, BASE - 0.02, d / 2.0),
        ))
        .with_children(|leaf| {
            box_part(leaf, meshes, materials, (DOOR_W - 0.04, DOOR_H - 0.02, 0.05), (DOOR_W / 2.0, DOOR_H / 2.0, 0.0), &door_mat, None);
            box_part(leaf, meshes, materials, (0.05, 0.12, 0.06), (DOOR_W - 0.13, DOOR_H / 2.0, -0.03), &timber, None);
        });

    // Porch: deck, two steps, corner posts.
    let porch_depth = 1.42;
    let porch_width = w * 0.66;
    let porch_front = d / 2.0 + porch_depth;
    box_part(parent, meshes, materials, (porch_width, 0.12, porch_depth), (0.0, BASE - 0.03 - 0.06, d / 2.0 + porch_depth / 2.0), &timber, None);
    for i in 0..2u32 {
        box_part(parent, meshes, materials, (1.3, 0.08, 0.155), (0.0, 0.04 + i as f32 * 0.08, porch_front + 0.1 + i as f32 * 0.165), &timber, None);
    }
    for s in [-1.0f32, 1.0] {
        box_part(parent, meshes, materials, (0.13, 2.12, 0.13), (s * (porch_width / 2.0 - 0.09), BASE + 1.05, porch_front - 0.12), &timber, None);
    }
}

// ---------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------

/// E toggles the nearest door within its interaction range.
fn door_interact(
    mut sim: ResMut<Sim>,
    actors: Res<ActorEntities>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    if !keys.just_pressed(KeyCode::KeyE) {
        return;
    }
    let world = &mut sim.0;
    let (px, pz) = {
        let Some(player) = actors.player.and_then(|id| world.actor(id)) else {
            return;
        };
        (player.position.x, player.position.z)
    };
    let mut best: Option<(usize, f32)> = None;
    for (gate, door) in world.doors.iter().enumerate() {
        let dx = px - door.hinge_x;
        let dz = pz - door.hinge_z;
        let d = (dx * dx + dz * dz).sqrt();
        if d < DoorGate::RANGE && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((gate, d));
        }
    }
    if let Some((gate, _)) = best {
        let open = world.door_is_open(gate);
        world.set_door_open(gate, !open);
    }
}

/// Swing every door leaf toward its desired state (buildings.ts update).
fn animate_doors(time: Res<Time>, sim: Res<Sim>, mut leaves: Query<(&mut DoorLeafPivot, &mut Transform)>) {
    let dt = time.delta_secs();
    for (mut leaf, mut transform) in &mut leaves {
        let target = if sim.0.door_is_open(leaf.gate) { DOOR_MAX_OPEN } else { 0.0 };
        let diff = target - leaf.angle;
        if diff.abs() < 1e-4 {
            leaf.angle = target;
        } else {
            leaf.angle += diff * (dt * DOOR_RATE).min(1.0);
        }
        // The cottage parent carries the yaw; the leaf swings outward.
        transform.rotation = Quat::from_rotation_y(-leaf.angle);
    }
}

/// Yaw-only billboarding so labels always face the camera.
fn billboard_labels(cameras: Query<&Transform, With<Camera>>, mut labels: Query<&mut Transform, With<BillboardLabel>>) {
    let Ok(cam) = cameras.single() else { return };
    for mut transform in &mut labels {
        let dx = cam.translation.x - transform.translation.x;
        let dz = cam.translation.z - transform.translation.z;
        transform.rotation = Quat::from_rotation_y(dx.atan2(dz));
    }
}
