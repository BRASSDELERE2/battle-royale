//! Shrinking-zone boundary wall: a tall, glowing, translucent electric-blue
//! cylinder drawn at the server-authoritative zone radius.
//!
//! The server's `ZoneState` is a vertical cylinder in XZ space (`is_outside`
//! ignores Y and compares horizontal distance from `ZoneState::center`
//! against `current_radius`). This module mirrors that shape visually:
//! a unit open-ended cylinder mesh (radius 1, height 1) scaled per frame to
//! `(radius, ZONE_WALL_HEIGHT_M, radius)` and translated to the zone centre.
//! The server currently centres the zone on the grid centre
//! (`zone_centre_for(grid)`), so the client recomputes the exact same
//! formula in [`zone_center_for_grid`]. If that ever drifts (e.g. the server
//! starts moving the zone centre), the wall would no longer match the
//! damage boundary, so the two formulas must stay in lockstep.
//!
//! Look: vertex colours are linear RGBA with the wall rgb at every ring and
//! alpha fading from [`ZONE_WALL_BASE_ALPHA`] at the ground to 0.0 at the
//! top, so the wall reads as a bright ground-anchored glow that thins into
//! the sky. The material is unlit (pure emissive look, independent of sun
//! and shadows), blended (`AlphaMode::Blend`) so the alpha fade works, and
//! `fog_enabled: false` so scene fog does not wash out or brighten the far
//! side of the wall. `cull_mode: None` because the whole match happens
//! inside the cylinder: the camera almost always sees the back faces of the
//! wall, and the far side must stay visible through the near side. The wall
//! must never cast or receive shadows (`NotShadowCaster`,
//! `NotShadowReceiver`) and is never frustum-culled (`NoFrustumCulling`)
//! because its source mesh is a unit cylinder scaled up via `Transform`,
//! which Bevy's culling sphere would not track unless recomputed.
//!
//! Visibility: hidden in the lobby and countdown (`lobby_state != 2`) and
//! whenever the radius is missing or invalid; shown only during the live
//! match (`lobby_state == 2`) with a finite positive radius.
//!
//! Wiring (see `main.rs`, after `game::install`): `crate::zone_fx::install(&mut app);`

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::material::AlphaMode;
use bevy::mesh::Indices;
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;

use crate::game::{LocalPlayer, LocalWorld};

/// Height of the zone wall in metres. Tall enough that a grounded or
/// airborne player cannot see over it from inside the safe zone.
pub const ZONE_WALL_HEIGHT_M: f32 = 40.0;

/// Azimuth segments around the cylinder (64 -> 5.625 degree steps, smooth
/// silhouette at zone radii up to hundreds of metres).
pub const ZONE_WALL_SEGMENTS: usize = 64;

/// Linear RGB wall colour (electric blue), constant across every ring;
/// the fade to the top is carried purely by vertex alpha.
pub const ZONE_WALL_RGB: [f32; 3] = [0.25, 0.55, 1.0];

/// Vertex alpha at the bottom ring of the wall.
pub const ZONE_WALL_BASE_ALPHA: f32 = 0.42;

/// Vertical ring table as (unit height fraction in 0..=1, linear alpha):
/// bright at the ground, a softer mid ring, fully transparent at the top.
const ZONE_WALL_RINGS: [(f32, f32); 3] = [(0.0, ZONE_WALL_BASE_ALPHA), (0.35, 0.20), (1.0, 0.0)];

/// Marker component for the single zone-wall entity.
#[derive(Component)]
pub struct ZoneWall;

/// Build the zone wall mesh: an open-ended unit cylinder side wall.
///
/// Radius 1.0 in XZ around the origin (`x = cos(angle)`, `z = sin(angle)`),
/// height from `y = 0.0` to `y = 1.0`; callers scale it via `Transform` to
/// the live zone radius and [`ZONE_WALL_HEIGHT_M`]. Normals point radially
/// outward (`(cos, 0, sin)`). Vertex colours are linear RGBA with
/// [`ZONE_WALL_RGB`] on every vertex and alpha highest at the bottom ring
/// (see [`ZONE_WALL_RINGS`]). Triangle-list `u32` indices are wound so the
/// front faces point outward; the material is double-sided anyway. The
/// output is fully deterministic (no randomness, no time input).
pub fn build_zone_wall_mesh() -> Mesh {
    let rings = ZONE_WALL_RINGS.len();
    let cols = ZONE_WALL_SEGMENTS;
    let vertex_count = rings * cols;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(vertex_count);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(vertex_count);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(vertex_count);

    for &(y, alpha) in &ZONE_WALL_RINGS {
        for c in 0..cols {
            let angle = std::f32::consts::TAU * (c as f32) / (cols as f32);
            let (sin_a, cos_a) = angle.sin_cos();
            positions.push([cos_a, y, sin_a]);
            normals.push([cos_a, 0.0, sin_a]);
            colors.push([ZONE_WALL_RGB[0], ZONE_WALL_RGB[1], ZONE_WALL_RGB[2], alpha]);
        }
    }

    let mut indices: Vec<u32> = Vec::with_capacity((rings - 1) * cols * 6);
    for r in 0..rings - 1 {
        let lower = r * cols;
        let upper = (r + 1) * cols;
        for c in 0..cols {
            let next = (c + 1) % cols;
            let a = (lower + c) as u32;
            let b = (lower + next) as u32;
            let c_top = (upper + c) as u32;
            let d = (upper + next) as u32;
            // (lower_i, upper_i, lower_next): Cross(up, tangent) points
            // radially outward, so both triangles are CCW from outside.
            indices.extend([a, c_top, b, b, c_top, d]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

/// Zone centre for a grid, identical to the server's `zone_centre_for`:
/// the horizontal centre of the map in metres at `y = 0`.
pub fn zone_center_for_grid(dims: IVec3) -> Vec3 {
    Vec3::new(
        dims.x as f32 * shared::VOXEL_SIZE * 0.5,
        0.0,
        dims.z as f32 * shared::VOXEL_SIZE * 0.5,
    )
}

/// Transform scale for a zone radius: `(radius, height, radius)`, or
/// `None` for a non-finite or non-positive radius (the wall stays hidden).
pub fn zone_wall_scale(radius: f32) -> Option<Vec3> {
    if radius.is_finite() && radius > 0.0 {
        Some(Vec3::new(radius, ZONE_WALL_HEIGHT_M, radius))
    } else {
        None
    }
}

/// Whether the wall should be drawn: only during a live match
/// (`lobby_state == 2`) with a finite, positive radius.
pub fn zone_wall_visible(lobby_state: u8, radius: f32) -> bool {
    lobby_state == 2 && radius.is_finite() && radius > 0.0
}

/// Startup system: spawn the single zone-wall entity hidden at the origin.
/// `update_zone_wall` positions, scales and reveals it once a live match
/// radius arrives.
pub fn spawn_zone_wall(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE, // vertex colours carry rgb + alpha fade
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,    // camera is inside the cylinder: back faces visible
        fog_enabled: false, // keep the glow crisp at any distance
        ..default()
    });
    commands.spawn((
        ZoneWall,
        Mesh3d(meshes.add(build_zone_wall_mesh())),
        MeshMaterial3d(material),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
        Name::new("ZoneWall"),
    ));
}

/// Update system: follow the local player's zone radius and lobby state,
/// positioning the wall at the grid-centred zone origin. Uses `Option`
/// resources so test/headless Apps without game resources never panic, and
/// does no per-frame allocation.
pub fn update_zone_wall(
    world: Option<Res<LocalWorld>>,
    local: Option<Res<LocalPlayer>>,
    mut walls: Query<(&mut Transform, &mut Visibility), With<ZoneWall>>,
) {
    let (lobby_state, radius) = match local.as_deref() {
        Some(local) => (local.lobby_state, local.zone_radius),
        None => (0, 0.0),
    };
    let centre = world
        .as_deref()
        .map(|world| zone_center_for_grid(world.grid.dims))
        .unwrap_or(Vec3::ZERO);
    let scale = if zone_wall_visible(lobby_state, radius) {
        zone_wall_scale(radius)
    } else {
        None
    };
    for (mut transform, mut visibility) in &mut walls {
        if let Some(scale) = scale {
            transform.translation = centre;
            transform.scale = scale;
            *visibility = Visibility::Inherited;
        } else {
            *visibility = Visibility::Hidden;
        }
    }
}

pub fn install(app: &mut App) {
    app.add_systems(Startup, spawn_zone_wall);
    app.add_systems(Update, update_zone_wall);
}

#[cfg(test)]
mod tests {
    use super::*;

    type WallArrays = (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 4]>, Vec<u32>);

    fn wall_mesh_parts(mesh: &Mesh) -> WallArrays {
        let bevy::mesh::VertexAttributeValues::Float32x3(positions) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!("unexpected position format");
        };
        let bevy::mesh::VertexAttributeValues::Float32x3(normals) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
        else {
            panic!("unexpected normal format");
        };
        let bevy::mesh::VertexAttributeValues::Float32x4(colors) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
        else {
            panic!("unexpected color format");
        };
        let Indices::U32(indices) = mesh.indices().unwrap() else {
            panic!("unexpected index format");
        };
        (
            positions.clone(),
            normals.clone(),
            colors.clone(),
            indices.clone(),
        )
    }

    #[test]
    fn wall_mesh_geometry_is_unit_cylinder_with_outward_winding() {
        let mesh = build_zone_wall_mesh();
        let (positions, normals, colors, indices) = wall_mesh_parts(&mesh);
        assert_eq!(positions.len(), normals.len());
        assert_eq!(positions.len(), colors.len());
        assert_eq!(positions.len(), ZONE_WALL_RINGS.len() * ZONE_WALL_SEGMENTS);
        assert!(!positions.is_empty());
        assert_eq!(indices.len() % 3, 0);
        assert_eq!(
            indices.len(),
            2 * ZONE_WALL_SEGMENTS * (ZONE_WALL_RINGS.len() - 1) * 3
        );
        let vertex_count = positions.len() as u32;
        for &i in &indices {
            assert!(i < vertex_count, "index {i} out of range {vertex_count}");
        }
        for (p, n) in positions.iter().zip(normals.iter()) {
            assert!(p.iter().all(|v| v.is_finite()), "non-finite position {p:?}");
            let r2 = p[0] * p[0] + p[2] * p[2];
            assert!((r2 - 1.0).abs() < 1e-4, "vertex {p:?} radius^2 {r2}");
            assert!(
                (0.0..=1.0).contains(&p[1]),
                "vertex y {} out of range",
                p[1]
            );
            // Normals are radial, horizontal and unit length.
            assert!(n.iter().all(|v| v.is_finite()));
            assert!(
                (n[0] - p[0]).abs() < 1e-5 && (n[1]).abs() < 1e-6 && (n[2] - p[2]).abs() < 1e-5
            );
            let n_len = Vec3::from_array(*n).length();
            assert!((n_len - 1.0).abs() < 1e-4, "normal {n:?} length {n_len}");
        }
        // Front faces point outward (CCW seen from outside the cylinder).
        for tri in indices.as_chunks::<3>().0 {
            let a = Vec3::from_array(positions[tri[0] as usize]);
            let b = Vec3::from_array(positions[tri[1] as usize]);
            let c = Vec3::from_array(positions[tri[2] as usize]);
            let face_n = (b - a).cross(c - a);
            let avg_n = (Vec3::from_array(normals[tri[0] as usize])
                + Vec3::from_array(normals[tri[1] as usize])
                + Vec3::from_array(normals[tri[2] as usize]))
                / 3.0;
            assert!(face_n.dot(avg_n) > 0.0, "triangle {tri:?} wound inward");
        }
    }

    #[test]
    fn wall_mesh_colors_match_wall_rgb_and_alpha_fades_with_height() {
        let mesh = build_zone_wall_mesh();
        let (positions, _, colors, _) = wall_mesh_parts(&mesh);
        for c in &colors {
            assert!(c.iter().all(|v| v.is_finite()), "non-finite color {c:?}");
            assert!((0.0..=1.0).contains(&c[3]), "alpha {} out of range", c[3]);
            for ch in 0..3 {
                assert!(
                    (c[ch] - ZONE_WALL_RGB[ch]).abs() < 1e-6,
                    "color {c:?} rgb channel {ch} != wall rgb"
                );
            }
        }
        let mut by_height: Vec<(f32, f32)> = positions
            .iter()
            .zip(colors.iter())
            .map(|(p, c)| (p[1], c[3]))
            .collect();
        by_height.sort_by(|a, b| a.0.total_cmp(&b.0));
        let bottom_alpha = by_height.first().unwrap().1;
        let top_alpha = by_height.last().unwrap().1;
        assert_eq!(by_height.first().unwrap().0, 0.0);
        assert_eq!(by_height.last().unwrap().0, 1.0);
        assert_eq!(bottom_alpha, ZONE_WALL_BASE_ALPHA);
        assert_eq!(top_alpha, 0.0);
        for pair in by_height.windows(2) {
            assert!(
                pair[1].1 <= pair[0].1 + 1e-7,
                "alpha rose with height: y={} alpha={} -> y={} alpha={}",
                pair[0].0,
                pair[0].1,
                pair[1].0,
                pair[1].1
            );
            if pair[0].0 == pair[1].0 {
                assert_eq!(pair[0].1, pair[1].1, "same-height vertices differ in alpha");
            }
        }
    }

    #[test]
    fn wall_mesh_is_deterministic() {
        let (p1, n1, c1, i1) = wall_mesh_parts(&build_zone_wall_mesh());
        let (p2, n2, c2, i2) = wall_mesh_parts(&build_zone_wall_mesh());
        assert_eq!(p1, p2);
        assert_eq!(n1, n2);
        assert_eq!(c1, c2);
        assert_eq!(i1, i2);
    }

    #[test]
    fn zone_center_matches_server_formula() {
        assert_eq!(
            zone_center_for_grid(IVec3::new(256, 40, 256)),
            Vec3::new(32.0, 0.0, 32.0)
        );
        assert_eq!(
            zone_center_for_grid(IVec3::new(160, 32, 160)),
            Vec3::new(20.0, 0.0, 20.0)
        );
        // Odd dims: mirror the server's zone_centre_for byte for byte.
        let dims = IVec3::new(101, 3, 77);
        let server = Vec3::new(
            dims.x as f32 * shared::VOXEL_SIZE * 0.5,
            0.0,
            dims.z as f32 * shared::VOXEL_SIZE * 0.5,
        );
        assert_eq!(zone_center_for_grid(dims), server);
        assert_eq!(zone_center_for_grid(dims), Vec3::new(12.625, 0.0, 9.625));
    }

    #[test]
    fn zone_wall_scale_rules() {
        assert_eq!(
            zone_wall_scale(50.0),
            Some(Vec3::new(50.0, ZONE_WALL_HEIGHT_M, 50.0))
        );
        assert_eq!(zone_wall_scale(0.0), None);
        assert_eq!(zone_wall_scale(-5.0), None);
        assert_eq!(zone_wall_scale(f32::NAN), None);
        assert_eq!(zone_wall_scale(f32::INFINITY), None);
        assert_eq!(zone_wall_scale(f32::NEG_INFINITY), None);
        assert!(ZONE_WALL_HEIGHT_M > 0.0 && ZONE_WALL_HEIGHT_M.is_finite());
    }

    #[test]
    fn zone_wall_visible_rules() {
        assert!(zone_wall_visible(2, 50.0));
        assert!(!zone_wall_visible(0, 50.0));
        assert!(!zone_wall_visible(1, 50.0));
        assert!(!zone_wall_visible(2, 0.0));
        assert!(!zone_wall_visible(2, -1.0));
        assert!(!zone_wall_visible(2, f32::NAN));
        assert!(!zone_wall_visible(2, f32::INFINITY));
    }
}
