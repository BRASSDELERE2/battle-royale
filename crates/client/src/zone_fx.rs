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
//! the sky. The material's `base_color` multiplies those vertex colours: it
//! is neutral white (linear `[1.0, 1.0, 1.0]`, the same rendered colour the
//! old sRGB white produced) inside the zone, and an HDR warm orange-red
//! multiplier ([`ZONE_WALL_DANGER_TINT_RGB`]) outside the zone via
//! [`wall_tint_rgb`] / [`wall_base_color`], turning the electric-blue wall
//! into a danger glow. The material is unlit (pure emissive look, independent of sun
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
//! Danger pulse and warm danger tint: while the local player is outside the
//! zone cylinder ([`is_outside_zone`], horizontal XZ distance past the
//! radius, matching the server), the wall material's base-colour alpha is
//! modulated by [`wall_alpha_pulse`] between [`ZONE_WALL_PULSE_MIN_ALPHA`]
//! and 1.0 at [`ZONE_WALL_PULSE_RAD_PER_S`], and its base-colour rgb is
//! multiplied by [`ZONE_WALL_DANGER_TINT_RGB`] so the electric-blue vertex
//! colour shifts to a warm orange-red danger glow. Inside the zone the wall
//! breathes gently via [`wall_inside_pulse`] between
//! [`ZONE_WALL_INSIDE_MIN_ALPHA`] and 1.0 at
//! [`ZONE_WALL_INSIDE_RAD_PER_S`] (composed by [`wall_shimmer_alpha`]) and
//! stays electric blue; non-finite time stays steady at 1.0. The alpha
//! multiplier composes with the baked vertex-alpha fade, so the
//! top-to-ground gradient is preserved.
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

/// HDR linear RGB multiplier applied to the wall's white material
/// `base_color` while the local player is outside the zone, so the baked
/// electric-blue vertex colour [`ZONE_WALL_RGB`] renders as a warm
/// orange-red danger glow: `ZONE_WALL_RGB * TINT` = (0.90, 0.41, 0.28)
/// linear. Inside the zone the neutral multiplier `[1.0, 1.0, 1.0]` keeps
/// the wall electric blue.
pub const ZONE_WALL_DANGER_TINT_RGB: [f32; 3] = [3.6, 0.75, 0.28];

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

/// Lowest alpha multiplier of the outside-zone danger pulse (the wall
/// breathes between this and 1.0 while the local player is taking zone
/// damage, warning them without covering the view).
pub const ZONE_WALL_PULSE_MIN_ALPHA: f32 = 0.65;
/// Angular rate (rad/s) of the outside-zone pulse.
pub const ZONE_WALL_PULSE_RAD_PER_S: f32 = 5.0;

/// Lowest alpha multiplier of the subtle inside-zone breath (the wall
/// breathes gently between this and 1.0 while the local player is safe,
/// keeping the boundary readable without strobing or covering the view).
pub const ZONE_WALL_INSIDE_MIN_ALPHA: f32 = 0.88;
/// Angular rate (rad/s) of the gentle inside-zone breath.
pub const ZONE_WALL_INSIDE_RAD_PER_S: f32 = 0.9;

/// True when `pos` lies outside the zone cylinder centred at `centre`
/// with `radius`: horizontal XZ distance strictly greater than `radius`
/// (vertical offset ignored — the zone is an infinite cylinder, matching
/// `shared::zone::ZoneState::is_outside`). Non-finite inputs or a
/// non-positive radius answer false (never pulse on bad data).
pub fn is_outside_zone(pos: Vec3, centre: Vec3, radius: f32) -> bool {
    if !pos.is_finite() || !centre.is_finite() || !radius.is_finite() || radius <= 0.0 {
        return false;
    }
    let dx = pos.x - centre.x;
    let dz = pos.z - centre.z;
    (dx * dx + dz * dz).sqrt() > radius
}

/// Alpha multiplier applied to the wall material's base colour: 1.0
/// (steady) while the local player is inside the zone or the time is
/// non-finite; while outside, a smooth sine pulse between
/// [`ZONE_WALL_PULSE_MIN_ALPHA`] and 1.0 at [`ZONE_WALL_PULSE_RAD_PER_S`].
/// Multiplies the baked vertex alpha, so the wall fade toward its top
/// stays intact.
pub fn wall_alpha_pulse(t: f32, outside: bool) -> f32 {
    if !outside || !t.is_finite() {
        return 1.0;
    }
    let s = 0.5 + 0.5 * (t * ZONE_WALL_PULSE_RAD_PER_S).sin();
    ZONE_WALL_PULSE_MIN_ALPHA + (1.0 - ZONE_WALL_PULSE_MIN_ALPHA) * s
}

/// Alpha multiplier of the subtle inside-zone breath: 1.0 for non-finite
/// time, otherwise a slow smooth sine between [`ZONE_WALL_INSIDE_MIN_ALPHA`]
/// and 1.0 at [`ZONE_WALL_INSIDE_RAD_PER_S`]. Pure and deterministic.
pub fn wall_inside_pulse(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let s = 0.5 + 0.5 * (t * ZONE_WALL_INSIDE_RAD_PER_S).sin();
    ZONE_WALL_INSIDE_MIN_ALPHA + (1.0 - ZONE_WALL_INSIDE_MIN_ALPHA) * s
}

/// Composed wall alpha multiplier: 1.0 for non-finite time; while outside
/// the zone, the strong [`wall_alpha_pulse`] danger pulse; inside the zone,
/// the subtle [`wall_inside_pulse`] breath. Multiplies the baked vertex
/// alpha so the wall's top-to-ground fade stays intact.
pub fn wall_shimmer_alpha(t: f32, outside: bool) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    if outside {
        wall_alpha_pulse(t, true)
    } else {
        wall_inside_pulse(t)
    }
}

/// Linear RGB tint multiplier for the zone wall material: warm danger
/// tint [`ZONE_WALL_DANGER_TINT_RGB`] while `outside`, otherwise neutral
/// white `[1.0, 1.0, 1.0]` (keeps the baked electric-blue vertex colour).
/// Pure and deterministic.
pub fn wall_tint_rgb(outside: bool) -> [f32; 3] {
    if outside {
        ZONE_WALL_DANGER_TINT_RGB
    } else {
        [1.0, 1.0, 1.0]
    }
}

/// Material `base_color` for the zone wall: linear RGBA
/// `(tint.r, tint.g, tint.b, alpha)` using [`wall_tint_rgb`]. Non-finite
/// or out-of-range alpha is clamped to `0.0..=1.0` with non-finite falling
/// back to `1.0`, so the material can never receive NaN/inf alpha. Pure.
/// Uses `Color::linear_rgba`, so neutral white inside the zone renders
/// identically to the previous `Color::srgba(1.0, 1.0, 1.0, alpha)` (sRGB
/// 1.0 is linear 1.0, alpha unchanged) while allowing HDR rgb multipliers
/// above 1.0 for the outside danger tint.
pub fn wall_base_color(outside: bool, alpha: f32) -> Color {
    let tint = wall_tint_rgb(outside);
    let a = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    Color::linear_rgba(tint[0], tint[1], tint[2], a)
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
/// positioning the wall at the grid-centred zone origin and modulating its
/// material `base_color` via [`wall_base_color`]: while the local player is
/// inside the zone the wall stays electric blue and breathes gently; while
/// they are outside it pulses strongly in alpha and shifts to the warm
/// orange-red danger tint ([`ZONE_WALL_DANGER_TINT_RGB`]). Geometry, winding
/// and visibility rules are unchanged.
/// Uses `Option` resources so test/headless Apps without game resources
/// never panic, and does no per-frame allocation.
pub fn update_zone_wall(
    time: Res<Time>,
    world: Option<Res<LocalWorld>>,
    local: Option<Res<LocalPlayer>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut walls: Query<
        (
            &mut Transform,
            &mut Visibility,
            &MeshMaterial3d<StandardMaterial>,
        ),
        With<ZoneWall>,
    >,
) {
    let (lobby_state, radius) = match local.as_deref() {
        Some(local) => (local.lobby_state, local.zone_radius),
        None => (0, 0.0),
    };
    let centre = world
        .as_deref()
        .map(|world| zone_center_for_grid(world.grid.dims))
        .unwrap_or(Vec3::ZERO);
    let outside = local
        .as_deref()
        .is_some_and(|local| is_outside_zone(local.state.pos, centre, radius));
    let scale = if zone_wall_visible(lobby_state, radius) {
        zone_wall_scale(radius)
    } else {
        None
    };
    let alpha = if scale.is_some() {
        wall_shimmer_alpha(time.elapsed_secs(), outside)
    } else {
        1.0
    };
    // Loop-invariant: only tint/alpha the material while the wall is shown.
    let want = scale.map(|_| wall_base_color(outside, alpha));
    for (mut transform, mut visibility, material) in &mut walls {
        if let Some(scale) = scale {
            transform.translation = centre;
            transform.scale = scale;
            *visibility = Visibility::Inherited;
            if let (Some(want), Some(mut mat)) = (want, materials.get_mut(&material.0))
                && mat.base_color != want
            {
                mat.base_color = want;
            }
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

    #[test]
    fn is_outside_zone_matches_horizontal_cylinder() {
        let centre = Vec3::new(32.0, 0.0, 32.0);
        // Inside and at the origin: false.
        assert!(!is_outside_zone(Vec3::new(32.0, 1.0, 32.0), centre, 50.0));
        assert!(!is_outside_zone(Vec3::new(40.0, 2.0, 32.0), centre, 50.0));
        // Exactly on the boundary is still inside (strictly greater wins).
        assert!(!is_outside_zone(Vec3::new(82.0, 0.0, 32.0), centre, 50.0));
        // Just past the boundary: true.
        assert!(is_outside_zone(Vec3::new(82.5, 0.0, 32.0), centre, 50.0));
        // Vertical offset is ignored (infinite cylinder, like the server).
        assert!(!is_outside_zone(Vec3::new(32.0, 500.0, 32.0), centre, 50.0));
        assert!(is_outside_zone(Vec3::new(32.0, 0.0, -20.0), centre, 50.0));
        // Diagonal distance uses XZ radius, not per-axis bounds.
        assert!(is_outside_zone(Vec3::new(68.0, 0.0, 68.0), centre, 50.0));
        // Degenerate / non-finite inputs never report outside.
        assert!(!is_outside_zone(
            Vec3::new(f32::NAN, 0.0, 32.0),
            centre,
            50.0
        ));
        assert!(!is_outside_zone(Vec3::new(32.0, 0.0, 32.0), centre, 0.0));
        assert!(!is_outside_zone(Vec3::new(32.0, 0.0, 32.0), centre, -5.0));
        assert!(!is_outside_zone(
            Vec3::new(32.0, 0.0, 32.0),
            centre,
            f32::NAN
        ));
        assert!(!is_outside_zone(
            Vec3::new(32.0, 0.0, 32.0),
            Vec3::new(f32::INFINITY, 0.0, 0.0),
            50.0
        ));
    }

    #[test]
    fn wall_alpha_pulse_steady_inside_and_bounded_outside() {
        // Inside the zone: steady 1.0 regardless of time.
        for t in [0.0, 0.37, 1.0, 12.5, -3.0] {
            assert_eq!(wall_alpha_pulse(t, false), 1.0);
        }
        // Outside: bounded in [MIN, 1.0], deterministic, non-constant.
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for i in 0..200 {
            let t = i as f32 * 0.031;
            let a = wall_alpha_pulse(t, true);
            assert!(a.is_finite());
            assert!(
                ((ZONE_WALL_PULSE_MIN_ALPHA - 1e-5)..=(1.0 + 1e-5)).contains(&a),
                "pulse {a} out of range"
            );
            lo = lo.min(a);
            hi = hi.max(a);
        }
        assert!(
            lo < ZONE_WALL_PULSE_MIN_ALPHA + 0.02,
            "pulse never dips: {lo}"
        );
        assert!(hi > 1.0 - 0.02, "pulse never peaks: {hi}");
        // Exact trough and crest: sin = -1 at 3*PI/2, sin = 1 at PI/2.
        let w = ZONE_WALL_PULSE_RAD_PER_S;
        let trough = wall_alpha_pulse(1.5 * std::f32::consts::PI / w, true);
        let crest = wall_alpha_pulse(0.5 * std::f32::consts::PI / w, true);
        assert!((trough - ZONE_WALL_PULSE_MIN_ALPHA).abs() < 1e-4);
        assert!((crest - 1.0).abs() < 1e-4);
        // Non-finite time never pulses.
        assert_eq!(wall_alpha_pulse(f32::NAN, true), 1.0);
        assert_eq!(wall_alpha_pulse(f32::INFINITY, true), 1.0);
    }

    #[test]
    fn wall_inside_pulse_is_bounded_periodic_and_safe() {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let a = wall_inside_pulse(t);
            assert!(a.is_finite(), "non-finite breath at t={t}");
            assert!(
                ((ZONE_WALL_INSIDE_MIN_ALPHA - 1e-5)..=(1.0 + 1e-5)).contains(&a),
                "breath {a} out of range at t={t}"
            );
            // Deterministic.
            assert_eq!(a, wall_inside_pulse(t));
            lo = lo.min(a);
            hi = hi.max(a);
        }
        assert!(lo < 0.90, "breath never dips: {lo}");
        assert!(hi > 0.99, "breath never peaks: {hi}");
        assert!(hi - lo >= 0.1, "breath range too narrow: {lo}..{hi}");
        // Period TAU / RATE returns the same value.
        let period = std::f32::consts::TAU / ZONE_WALL_INSIDE_RAD_PER_S;
        for t in [0.0f32, 0.4, 1.7, 3.3] {
            assert!((wall_inside_pulse(t + period) - wall_inside_pulse(t)).abs() < 1e-4);
        }
        // Exact trough and crest: sin = -1 at 3*PI/2, sin = 1 at PI/2.
        let w = ZONE_WALL_INSIDE_RAD_PER_S;
        let trough = wall_inside_pulse(1.5 * std::f32::consts::PI / w);
        let crest = wall_inside_pulse(0.5 * std::f32::consts::PI / w);
        assert!((trough - ZONE_WALL_INSIDE_MIN_ALPHA).abs() < 1e-4);
        assert!((crest - 1.0).abs() < 1e-4);
        // Non-finite time never pulses.
        assert_eq!(wall_inside_pulse(f32::NAN), 1.0);
        assert_eq!(wall_inside_pulse(f32::INFINITY), 1.0);
        assert_eq!(wall_inside_pulse(f32::NEG_INFINITY), 1.0);
    }

    #[test]
    fn wall_shimmer_alpha_weak_inside_strong_outside() {
        // Non-finite time is steady 1.0 on both sides.
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wall_shimmer_alpha(t, false), 1.0);
            assert_eq!(wall_shimmer_alpha(t, true), 1.0);
        }
        // Inside delegates to the gentle breath, outside to the danger pulse.
        for t in [0.0, 0.3, 1.0, 2.7, 7.5] {
            let inside = wall_shimmer_alpha(t, false);
            let outside = wall_shimmer_alpha(t, true);
            assert_eq!(inside, wall_inside_pulse(t));
            assert_eq!(outside, wall_alpha_pulse(t, true));
            assert!(
                ((ZONE_WALL_INSIDE_MIN_ALPHA - 1e-5)..=(1.0 + 1e-5)).contains(&inside),
                "inside shimmer {inside} out of range at t={t}"
            );
            assert!(
                ((ZONE_WALL_PULSE_MIN_ALPHA - 1e-5)..=(1.0 + 1e-5)).contains(&outside),
                "outside shimmer {outside} out of range at t={t}"
            );
        }
        // 200-sample sweep: both bounded, neither constant, outside dips lower.
        let mut inside_lo = f32::INFINITY;
        let mut inside_hi = f32::NEG_INFINITY;
        let mut outside_lo = f32::INFINITY;
        let mut outside_hi = f32::NEG_INFINITY;
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let inside = wall_shimmer_alpha(t, false);
            let outside = wall_shimmer_alpha(t, true);
            assert!(inside.is_finite() && outside.is_finite());
            assert!(
                ((ZONE_WALL_INSIDE_MIN_ALPHA - 1e-5)..=(1.0 + 1e-5)).contains(&inside),
                "inside shimmer {inside} out of range at t={t}"
            );
            assert!(
                ((ZONE_WALL_PULSE_MIN_ALPHA - 1e-5)..=(1.0 + 1e-5)).contains(&outside),
                "outside shimmer {outside} out of range at t={t}"
            );
            inside_lo = inside_lo.min(inside);
            inside_hi = inside_hi.max(inside);
            outside_lo = outside_lo.min(outside);
            outside_hi = outside_hi.max(outside);
        }
        assert!(inside_hi - inside_lo > 0.05, "inside shimmer is constant");
        assert!(outside_hi - outside_lo > 0.1, "outside shimmer is constant");
        assert!(
            outside_lo < inside_lo,
            "outside trough {outside_lo} should dip below inside trough {inside_lo}"
        );
        assert!(outside_lo < ZONE_WALL_PULSE_MIN_ALPHA + 0.05);
        assert!(inside_lo < ZONE_WALL_INSIDE_MIN_ALPHA + 0.05);
    }

    #[test]
    fn wall_tint_rgb_neutral_inside_and_warm_outside() {
        // Inside: neutral white multiplier keeps the baked electric blue.
        assert_eq!(wall_tint_rgb(false), [1.0, 1.0, 1.0]);
        // Outside: the documented HDR danger multiplier.
        assert_eq!(wall_tint_rgb(true), ZONE_WALL_DANGER_TINT_RGB);
        assert_eq!(ZONE_WALL_DANGER_TINT_RGB, [3.6, 0.75, 0.28]);
        for outside in [false, true] {
            let tint = wall_tint_rgb(outside);
            for &c in &tint {
                assert!(c.is_finite(), "non-finite tint component {c}");
                assert!(c > 0.0, "tint component {c} must be positive");
            }
            // Deterministic.
            assert_eq!(tint, wall_tint_rgb(outside));
        }
        // Inside: product is exactly the original wall rgb.
        let inside = wall_tint_rgb(false);
        for ch in 0..3 {
            let p = ZONE_WALL_RGB[ch] * inside[ch];
            assert!(
                (p - ZONE_WALL_RGB[ch]).abs() < 1e-6,
                "inside product channel {ch} = {p} != {}",
                ZONE_WALL_RGB[ch]
            );
        }
        // Outside: finite product in range with warm r > g > b ordering.
        let outside = wall_tint_rgb(true);
        let product: Vec<f32> = (0..3).map(|ch| ZONE_WALL_RGB[ch] * outside[ch]).collect();
        for &p in &product {
            assert!(p.is_finite(), "non-finite tinted wall channel {p}");
            assert!(
                p > 0.0 && p < 1.5,
                "tinted wall channel {p} outside (0.0, 1.5)"
            );
        }
        assert!(
            product[0] > product[1] && product[1] > product[2],
            "outside product {product:?} not ordered r > g > b"
        );
        assert!(
            (product[0] - 0.90).abs() < 1e-5
                && (product[1] - 0.4125).abs() < 1e-5
                && (product[2] - 0.28).abs() < 1e-5,
            "unexpected outside product {product:?}"
        );
        // Danger hue shift: the outside product's red channel dominates its
        // blue channel (unlike the electric-blue inside product).
        assert!(product[0] > product[2]);
        // Deterministic helpers.
        for _ in 0..3 {
            assert_eq!(wall_tint_rgb(false), [1.0, 1.0, 1.0]);
            assert_eq!(wall_tint_rgb(true), ZONE_WALL_DANGER_TINT_RGB);
        }
    }

    #[test]
    fn wall_base_color_applies_tint_and_alpha_guards() {
        // Inside, half alpha: linear white rgb, alpha 0.5 (same render as the
        // previous sRGB white material).
        let inside_half = wall_base_color(false, 0.5).to_linear();
        for c in [inside_half.red, inside_half.green, inside_half.blue] {
            assert!((c - 1.0).abs() < 1e-5, "inside rgb {c} != 1.0");
            assert!(c.is_finite());
        }
        assert!((inside_half.alpha - 0.5).abs() < 1e-5);
        assert!(inside_half.alpha.is_finite());

        // Outside, full alpha: exact HDR danger tint in linear space.
        let outside_full = wall_base_color(true, 1.0).to_linear();
        assert!((outside_full.red - 3.6).abs() < 1e-4);
        assert!((outside_full.green - 0.75).abs() < 1e-4);
        assert!((outside_full.blue - 0.28).abs() < 1e-4);
        assert!((outside_full.alpha - 1.0).abs() < 1e-5);

        // Outside, quarter alpha: tint unchanged, alpha preserved.
        let outside_quarter = wall_base_color(true, 0.25).to_linear();
        assert!((outside_quarter.red - 3.6).abs() < 1e-4);
        assert!((outside_quarter.green - 0.75).abs() < 1e-4);
        assert!((outside_quarter.blue - 0.28).abs() < 1e-4);
        assert!((outside_quarter.alpha - 0.25).abs() < 1e-5);

        // Alpha guards: non-finite falls back to 1.0; out-of-range clamps.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for outside in [false, true] {
                let lin = wall_base_color(outside, bad).to_linear();
                assert!(
                    (lin.alpha - 1.0).abs() < 1e-5,
                    "non-finite alpha {bad} -> {} (expected 1.0)",
                    lin.alpha
                );
                assert!(lin.alpha.is_finite());
                assert!(lin.red.is_finite() && lin.green.is_finite() && lin.blue.is_finite());
            }
        }
        let neg = wall_base_color(true, -1.0).to_linear();
        assert_eq!(neg.alpha, 0.0);
        let over = wall_base_color(true, 2.0).to_linear();
        assert!((over.alpha - 1.0).abs() < 1e-5);
        let exact = wall_base_color(false, 0.42).to_linear();
        assert!((exact.alpha - 0.42).abs() < 1e-5);

        // Inside linear rgb is always 1.0 across the alpha range.
        for alpha in [0.0f32, 0.42, 1.0] {
            let lin = wall_base_color(false, alpha).to_linear();
            for c in [lin.red, lin.green, lin.blue] {
                assert!((c - 1.0).abs() < 1e-5, "inside rgb {c} at alpha {alpha}");
            }
            assert!((lin.alpha - alpha).abs() < 1e-5);
        }

        // Deterministic.
        for outside in [false, true] {
            for alpha in [0.0f32, 0.42, 1.0] {
                assert_eq!(
                    wall_base_color(outside, alpha),
                    wall_base_color(outside, alpha)
                );
            }
        }
    }
}
