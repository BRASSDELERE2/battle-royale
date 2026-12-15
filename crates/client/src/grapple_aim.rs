//! Grapple aim marker: a small pulsing additive marker drawn in the world at
//! the exact surface point the grapple would attach to for the current aim.
//!
//! What it shows: while the local player is alive with
//! [`shared::movement::GrapplePhase::Ready`] and the current crosshair aim
//! hits a grappleable surface within range, the marker sits on that surface
//! point, lifted slightly toward the eye so it never z-fights the voxel face.
//! It is hidden whenever nothing is in range, the aim hits a non-grappleable
//! surface, the grapple is attached or on cooldown, the player is dead, or a
//! menu is open (`LocalPlayer::grapple_aim` is `None` in all of those cases).
//! It is also hidden outside a live match: the marker only shows during a live
//! match (`lobby_state == 2`) while the local player is alive and the aim
//! anchor is finite (see [`grapple_aim_visible`]), even though
//! `LocalPlayer::grapple_aim` can still be `Some` in the lobby, countdown or
//! ended states while inputs are frozen.
//!
//! Why it reuses `validate_grapple`: `game::fixed_tick` fills
//! `LocalPlayer::grapple_aim` from `shared::movement::validate_grapple` with
//! the exact same predicted state, aim direction, voxel grid and config the
//! server uses to accept or reject a grapple. The marker therefore agrees
//! with the server-identical attach rule instead of a separate client raycast
//! that could drift from it.
//!
//! Why offset toward the eye: the raycast hit point lies exactly on the
//! surface; drawing a mesh centred there would intersect the voxel face and
//! shimmer. Lifting the marker centre along `(eye - anchor)` by
//! [`GRAPPLE_AIM_OFFSET_M`] keeps it clear of the face at any viewing angle.
//!
//! Look: a small unit-scale octahedron (6 vertices, 8 triangles, outward
//! winding) with a warm gold additive, unlit, double-sided material that is
//! excluded from fog (`fog_enabled: false`) so the glow stays crisp at range.
//! It pulses in size via [`grapple_aim_marker_scale`] at
//! [`GRAPPLE_AIM_PULSE_RATE`] with amplitude [`GRAPPLE_AIM_PULSE_AMP`] and
//! slowly spins about Y for readability. It never casts or receives shadows
//! (`NotShadowCaster`, `NotShadowReceiver`) and is never frustum-culled
//! (`NoFrustumCulling`) because its scale changes every frame.
//!
//! Pooling: a single entity ([`GrappleAimMarker`]) is spawned once at Startup
//! hidden; the Update system only mutates its `Transform` and `Visibility`,
//! so the entity count is constant and cannot leak.
//!
//! Wiring (see `main.rs`, after `game::install`): `crate::grapple_aim::install(&mut app);`

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::material::AlphaMode;
use bevy::mesh::Indices;
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;

use crate::game::{LocalPlayer, WorldCamera};

/// Uniform marker size in metres at zero pulse.
pub const GRAPPLE_AIM_MARKER_SIZE_M: f32 = 0.11;
/// Offset (metres) from the surface hit point toward the eye so the marker
/// never z-fights the surface it marks.
pub const GRAPPLE_AIM_OFFSET_M: f32 = 0.03;
/// Angular pulse rate (rad/s) of the marker scale.
pub const GRAPPLE_AIM_PULSE_RATE: f32 = 6.0;
/// Fractional pulse amplitude: scale swings between
/// `GRAPPLE_AIM_MARKER_SIZE_M * (1 - AMP)` and `* (1 + AMP)`.
pub const GRAPPLE_AIM_PULSE_AMP: f32 = 0.18;
/// Y-axis spin rate (rad/s).
const GRAPPLE_AIM_SPIN_RATE: f32 = 1.8;

/// Marker component on the single grapple aim marker entity.
#[derive(Component)]
pub struct GrappleAimMarker;

/// World position of the marker for a surface `anchor` viewed from `eye`:
/// the anchor lifted toward the eye by `offset` metres. Non-finite anchor or
/// offset fall back to `Vec3::ZERO`; non-finite eye or a zero-length
/// `(eye - anchor)` (including `eye == anchor`) leaves the marker at
/// `anchor`, so the output is always finite.
pub fn grapple_aim_marker_pos(anchor: Vec3, eye: Vec3, offset: f32) -> Vec3 {
    if !anchor.is_finite() || !offset.is_finite() {
        return Vec3::ZERO;
    }
    if !eye.is_finite() {
        return anchor;
    }
    anchor + (eye - anchor).normalize_or_zero() * offset
}

/// Whether the grapple aim marker may be shown: only during a live match
/// (`lobby_state == 2`) while the local player is `alive` and `marker` holds a
/// finite aim anchor. Lobby (0), countdown (1) and ended (3) states keep the
/// marker hidden.
pub fn grapple_aim_visible(lobby_state: u8, alive: bool, marker: Option<Vec3>) -> bool {
    lobby_state == 2 && alive && marker.is_some_and(|a| a.is_finite())
}

/// Marker uniform scale at time `t` seconds: a sine pulse around
/// [`GRAPPLE_AIM_MARKER_SIZE_M`] with amplitude [`GRAPPLE_AIM_PULSE_AMP`] at
/// [`GRAPPLE_AIM_PULSE_RATE`]. Non-finite `t` returns the base size.
pub fn grapple_aim_marker_scale(t: f32) -> f32 {
    if !t.is_finite() {
        return GRAPPLE_AIM_MARKER_SIZE_M;
    }
    GRAPPLE_AIM_MARKER_SIZE_M * (1.0 + GRAPPLE_AIM_PULSE_AMP * (t * GRAPPLE_AIM_PULSE_RATE).sin())
}

/// Build the marker mesh: a unit-scale octahedron with vertices on the +-axes
/// and 8 outward-wound triangles (triangle list). Fully deterministic.
pub fn build_grapple_aim_marker_mesh() -> Mesh {
    let positions: [[f32; 3]; 6] = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let normals: Vec<[f32; 3]> = positions
        .iter()
        .map(|p| Vec3::from_array(*p).normalize().to_array())
        .collect();
    let mut indices: Vec<u32> = Vec::with_capacity(8 * 3);
    for sx in [1.0f32, -1.0] {
        for sy in [1.0f32, -1.0] {
            for sz in [1.0f32, -1.0] {
                let x = if sx > 0.0 { 0 } else { 1 };
                let y = if sy > 0.0 { 2 } else { 3 };
                let z = if sz > 0.0 { 4 } else { 5 };
                // (x, y, z) winds outward when sx * sy * sz > 0; otherwise
                // swap y and z so every face normal points away from origin.
                if sx * sy * sz > 0.0 {
                    indices.extend([x, y, z]);
                } else {
                    indices.extend([x, z, y]);
                }
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions.to_vec())
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

/// Startup system: spawn the single marker entity hidden at the origin.
pub fn spawn_grapple_aim_marker(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.85, 0.35),
        emissive: Color::srgb(1.6, 1.2, 0.4).into(),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    commands.spawn((
        GrappleAimMarker,
        Mesh3d(meshes.add(build_grapple_aim_marker_mesh())),
        MeshMaterial3d(material),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
        Name::new("GrappleAimMarker"),
    ));
}

/// Update system: place, pulse and show the marker at the world grapple
/// anchor for the current aim, or hide it when there is no valid target.
/// The marker only shows during a live match with an alive local player and a
/// finite aim anchor ([`grapple_aim_visible`]), so it stays hidden in the
/// lobby, countdown and ended states. Uses `Option<Res<LocalPlayer>>` so
/// headless/test Apps without game resources never panic, and does no
/// per-frame allocation.
pub fn update_grapple_aim(
    time: Res<Time>,
    local: Option<Res<LocalPlayer>>,
    camera: Query<&Transform, With<WorldCamera>>,
    mut marker: Query<(&mut Transform, &mut Visibility), With<GrappleAimMarker>>,
) {
    let target = local.as_deref().and_then(|l| {
        let marker = l.grapple_aim.filter(|a| a.is_finite());
        grapple_aim_visible(l.lobby_state, l.state.alive, marker)
            .then_some(marker)
            .flatten()
    });
    let eye = camera.iter().next().map(|t| t.translation);
    if let (Some(anchor), Some(eye)) = (target, eye) {
        let t = time.elapsed_secs();
        for (mut tf, mut vis) in &mut marker {
            tf.translation = grapple_aim_marker_pos(anchor, eye, GRAPPLE_AIM_OFFSET_M);
            tf.rotation = Quat::from_rotation_y(t * GRAPPLE_AIM_SPIN_RATE);
            tf.scale = Vec3::splat(grapple_aim_marker_scale(t));
            *vis = Visibility::Inherited;
        }
    } else {
        for (_, mut vis) in &mut marker {
            *vis = Visibility::Hidden;
        }
    }
}

pub fn install(app: &mut App) {
    app.add_systems(Startup, spawn_grapple_aim_marker);
    app.add_systems(Update, update_grapple_aim);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn grapple_aim_visible_only_live_with_finite_anchor() {
        assert!(grapple_aim_visible(2, true, Some(Vec3::ONE)));
        assert!(!grapple_aim_visible(2, false, Some(Vec3::ONE)));
        assert!(!grapple_aim_visible(1, true, Some(Vec3::ONE)));
        assert!(!grapple_aim_visible(0, true, Some(Vec3::ONE)));
        assert!(!grapple_aim_visible(3, true, Some(Vec3::ONE)));
        assert!(!grapple_aim_visible(2, true, None));
        assert!(!grapple_aim_visible(
            2,
            true,
            Some(Vec3::new(f32::NAN, 0.0, 0.0))
        ));
        assert!(!grapple_aim_visible(
            2,
            true,
            Some(Vec3::splat(f32::INFINITY))
        ));
    }

    #[test]
    fn marker_pos_lifts_anchor_toward_eye() {
        // Anchor at the origin, eye on +Z: lifted toward the eye (+Z).
        let p = grapple_aim_marker_pos(Vec3::ZERO, Vec3::new(0.0, 0.0, 5.0), 0.03);
        assert!((p - Vec3::new(0.0, 0.0, 0.03)).length() < 1e-6, "got {p:?}");
        // Anchor at the origin, eye on -Z: lifted toward the eye (-Z).
        let p = grapple_aim_marker_pos(Vec3::ZERO, Vec3::new(0.0, 0.0, -5.0), 0.03);
        assert!(
            (p - Vec3::new(0.0, 0.0, -0.03)).length() < 1e-6,
            "got {p:?}"
        );
        let anchor = Vec3::new(10.0, 2.0, -3.0);
        let eye = anchor + Vec3::new(0.0, 4.0, 0.0);
        let p = grapple_aim_marker_pos(anchor, eye, 0.5);
        assert!(
            (p - Vec3::new(10.0, 2.5, -3.0)).length() < 1e-5,
            "got {p:?}"
        );
        // Offset is respected at an arbitrary diagonal angle.
        let dir = Vec3::new(1.0, 2.0, 2.0).normalize();
        let eye = anchor + dir * 10.0;
        let p = grapple_aim_marker_pos(anchor, eye, 0.03);
        assert!((p - (anchor + dir * 0.03)).length() < 1e-5, "got {p:?}");
    }

    #[test]
    fn marker_pos_eye_equal_anchor_stays_at_anchor() {
        let anchor = Vec3::new(1.0, 2.0, 3.0);
        assert_eq!(grapple_aim_marker_pos(anchor, anchor, 0.03), anchor);
    }

    #[test]
    fn marker_pos_is_finite_for_non_finite_inputs() {
        let anchor = Vec3::new(1.0, 2.0, 3.0);
        let bad = [
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::new(0.0, f32::INFINITY, 0.0),
            Vec3::new(0.0, 0.0, f32::NEG_INFINITY),
        ];
        for b in bad {
            let pa = grapple_aim_marker_pos(b, anchor, 0.03);
            assert!(pa.is_finite(), "non-finite {pa:?}");
            assert_eq!(pa, Vec3::ZERO);
            let pe = grapple_aim_marker_pos(anchor, b, 0.03);
            assert!(pe.is_finite(), "non-finite {pe:?}");
            assert_eq!(pe, anchor);
        }
        for off in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let po = grapple_aim_marker_pos(anchor, Vec3::ZERO, off);
            assert!(po.is_finite(), "non-finite {po:?}");
            assert_eq!(po, Vec3::ZERO);
        }
    }

    #[test]
    fn marker_scale_is_bounded_and_peaks_at_sin_one() {
        let lo = GRAPPLE_AIM_MARKER_SIZE_M * (1.0 - GRAPPLE_AIM_PULSE_AMP);
        let hi = GRAPPLE_AIM_MARKER_SIZE_M * (1.0 + GRAPPLE_AIM_PULSE_AMP);
        assert!((grapple_aim_marker_scale(0.0) - GRAPPLE_AIM_MARKER_SIZE_M).abs() < 1e-6);
        let peak_t = FRAC_PI_2 / GRAPPLE_AIM_PULSE_RATE;
        let peak = grapple_aim_marker_scale(peak_t);
        assert!((peak - hi).abs() < 1e-5, "peak {peak} vs {hi}");
        let trough_t = 3.0 * FRAC_PI_2 / GRAPPLE_AIM_PULSE_RATE;
        let trough = grapple_aim_marker_scale(trough_t);
        assert!((trough - lo).abs() < 1e-5, "trough {trough} vs {lo}");
        for i in 0..=2000 {
            let t = i as f32 * 0.013;
            let s = grapple_aim_marker_scale(t);
            assert!(s.is_finite());
            assert!(
                s >= lo - 1e-6 && s <= hi + 1e-6,
                "scale {s} out of bounds at t={t}"
            );
        }
        assert_eq!(
            grapple_aim_marker_scale(f32::NAN),
            GRAPPLE_AIM_MARKER_SIZE_M
        );
        assert_eq!(
            grapple_aim_marker_scale(f32::INFINITY),
            GRAPPLE_AIM_MARKER_SIZE_M
        );
        assert_eq!(
            grapple_aim_marker_scale(f32::NEG_INFINITY),
            GRAPPLE_AIM_MARKER_SIZE_M
        );
        // Deterministic.
        assert_eq!(
            grapple_aim_marker_scale(1.234),
            grapple_aim_marker_scale(1.234)
        );
    }

    #[test]
    fn marker_mesh_is_octahedron_with_outward_winding() {
        let mesh = build_grapple_aim_marker_mesh();
        let bevy::mesh::VertexAttributeValues::Float32x3(positions) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!("unexpected position format");
        };
        assert_eq!(positions.len(), 6);
        let Indices::U32(indices) = mesh.indices().unwrap() else {
            panic!("unexpected index format");
        };
        assert_eq!(indices.len(), 24);
        for tri in indices.as_chunks::<3>().0 {
            let a = Vec3::from_array(positions[tri[0] as usize]);
            let b = Vec3::from_array(positions[tri[1] as usize]);
            let c = Vec3::from_array(positions[tri[2] as usize]);
            let n = (b - a).cross(c - a);
            assert!(n.length() > 1e-5, "degenerate triangle {tri:?}");
            let centroid = (a + b + c) / 3.0;
            assert!(n.dot(centroid) > 0.0, "triangle {tri:?} wound inward");
        }
    }
}
