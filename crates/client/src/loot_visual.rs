//! Floor-loot visuals: glowing, slowly spinning weapon crates hovering over
//! every floor-loot item the server has spawned (`LocalPlayer::loot_items`,
//! fed by `LootSpawn` / `LootDespawn`). Before this module the loot was only
//! reachable through the proximity prompt — nothing was drawn in the world.
//!
//! Pooling contract (same as vfx.rs): every crate entity is spawned once at
//! Startup into a fixed [`LOOT_VISUAL_SLOTS`] pool and recycled by slot
//! index; runtime code only mutates `Transform`/`Visibility`/
//! `MeshMaterial3d`, so the entity count is constant and cannot leak.
//!
//! Colour scheme: crate materials are keyed by `game::weapon_finish`, the
//! same per-weapon palette the first-person viewmodel uses, so a pickup on
//! the floor reads as the same gun the player raises when equipping it.
//! Emissive is a dim fraction of the finish barrel colour so crates stay
//! readable in shadow without blowing out the bloom pass.

use bevy::prelude::*;
use glam::Vec3;
use shared::protocol::{LootItem, dequantize_cm};

use crate::game::{LocalPlayer, weapon_finish};

/// Pre-spawned crate entities. The default test map has 6 loot points and
/// BRMP maps a handful; 64 leaves headroom without a runtime spawn path.
pub const LOOT_VISUAL_SLOTS: usize = 64;
/// Crate dimensions (metres): a small flat weapon case.
pub const LOOT_CRATE_HALF: Vec3 = Vec3::new(0.18, 0.08, 0.11);
/// Hover height above the loot anchor (metres). The server anchor sits
/// ~0.5 m above the floor, so the crate floats around chest height of a
/// crouching player and is visible past small terrain bumps.
pub const LOOT_HOVER_Y: f32 = 0.30;
/// Vertical bob amplitude (metres) and angular rate (rad/s).
pub const LOOT_BOB_AMP_M: f32 = 0.06;
pub const LOOT_BOB_RATE: f32 = 2.4;
/// Y-axis spin rate (rad/s).
pub const LOOT_SPIN_RATE: f32 = 1.6;

/// Weapon ids with a dedicated crate material, in `LootVisualAssets::materials`
/// order. Mirrors the viewmodel finish table; unknown ids fall back to slot 0
/// (rifle charcoal), matching `weapon_finish`'s fallback.
const LOOT_FINISH_IDS: [&str; 5] = ["rifle", "shotgun", "sniper", "smg", "lmg"];

/// Marker on every pooled crate entity.
#[derive(Component)]
pub struct LootVisual;

/// Shared handles created once at Startup (one mesh, five materials).
#[derive(Resource, Default)]
pub struct LootVisualAssets {
    pub mesh: Option<Handle<Mesh>>,
    pub materials: Vec<Handle<StandardMaterial>>,
}

/// Material slot for a loot item's weapon id: index into
/// [`LootVisualAssets::materials`], falling back to slot 0 (rifle) for
/// unknown/empty ids exactly like `game::weapon_finish`.
pub fn loot_material_index(weapon_id: &str) -> usize {
    LOOT_FINISH_IDS
        .iter()
        .position(|id| *id == weapon_id)
        .unwrap_or(0)
}

/// World-space anchor of a floor-loot item from its quantized centimetres
/// (`shared::protocol::dequantize_cm`, the same decoding the pickup prompt
/// uses), so the visual and the interact range agree on one point.
pub fn loot_world_pos(pos_cm: [i32; 3]) -> Vec3 {
    Vec3::new(
        dequantize_cm(pos_cm[0]),
        dequantize_cm(pos_cm[1]),
        dequantize_cm(pos_cm[2]),
    )
}

/// Hover offset above the loot anchor: a gentle sine bob in
/// `[-LOOT_BOB_AMP_M, LOOT_BOB_AMP_M]`, phase-shifted per slot so crates do
/// not bob in lockstep. Non-finite inputs return 0.0 (crate rests at anchor).
pub fn loot_bob(t: f32, phase: f32) -> f32 {
    if !t.is_finite() || !phase.is_finite() {
        return 0.0;
    }
    (t * LOOT_BOB_RATE + phase).sin() * LOOT_BOB_AMP_M
}

/// Y rotation (radians) for a slot at time `t`, phase-shifted per slot.
/// Non-finite inputs return 0.0.
pub fn loot_spin_y(t: f32, phase: f32) -> f32 {
    if !t.is_finite() || !phase.is_finite() {
        return 0.0;
    }
    t * LOOT_SPIN_RATE + phase
}

pub fn install(app: &mut App) {
    app.init_resource::<LootVisualAssets>()
        .add_systems(Startup, setup_loot_visuals)
        .add_systems(Update, update_loot_visuals);
}

fn setup_loot_visuals(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: ResMut<LootVisualAssets>,
) {
    let mesh = meshes.add(Cuboid::new(
        LOOT_CRATE_HALF.x * 2.0,
        LOOT_CRATE_HALF.y * 2.0,
        LOOT_CRATE_HALF.z * 2.0,
    ));
    let mats: Vec<Handle<StandardMaterial>> = LOOT_FINISH_IDS
        .iter()
        .map(|id| {
            let finish = weapon_finish(id);
            // Dim self-glow from the barrel colour keeps crates readable
            // in shadow without competing with the impact/tracer VFX.
            let emit = [
                finish.barrel[0] * 0.35,
                finish.barrel[1] * 0.35,
                finish.barrel[2] * 0.35,
            ];
            materials.add(StandardMaterial {
                base_color: Color::srgb(finish.body[0], finish.body[1], finish.body[2]),
                emissive: Color::srgb(emit[0], emit[1], emit[2]).into(),
                ..default()
            })
        })
        .collect();
    for i in 0..LOOT_VISUAL_SLOTS {
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mats[0].clone()),
            Transform::from_xyz(0.0, -100.0, 0.0),
            Visibility::Hidden,
            LootVisual,
            Name::new(format!("LootVisual{i}")),
        ));
    }
    assets.mesh = Some(mesh);
    assets.materials = mats;
}

#[allow(clippy::type_complexity)] // Bevy system Query tuple (ECS-injected params)
fn update_loot_visuals(
    time: Res<Time>,
    local: Option<Res<LocalPlayer>>,
    assets: Res<LootVisualAssets>,
    mut crates: Query<
        (
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        With<LootVisual>,
    >,
) {
    if assets.materials.is_empty() {
        return; // Startup has not run yet (bare test apps).
    }
    let t = time.elapsed_secs();
    let items: &[LootItem] = local
        .as_deref()
        .map(|l| l.loot_items.as_slice())
        .unwrap_or(&[]);
    for (i, (mut tf, mut vis, mut mat)) in crates.iter_mut().enumerate() {
        if let Some(item) = items.get(i) {
            let phase = i as f32 * 0.9;
            let anchor = loot_world_pos(item.pos_cm);
            tf.translation = anchor + Vec3::Y * (LOOT_HOVER_Y + loot_bob(t, phase));
            tf.rotation = Quat::from_rotation_y(loot_spin_y(t, phase));
            *vis = Visibility::Inherited;
            let idx = loot_material_index(&item.weapon_id);
            if let Some(handle) = assets.materials.get(idx)
                && mat.0 != *handle
            {
                mat.0 = handle.clone();
            }
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loot_material_index_maps_catalog_and_falls_back() {
        assert_eq!(loot_material_index("rifle"), 0);
        assert_eq!(loot_material_index("shotgun"), 1);
        assert_eq!(loot_material_index("sniper"), 2);
        assert_eq!(loot_material_index("smg"), 3);
        assert_eq!(loot_material_index("lmg"), 4);
        // Unknown / empty ids fall back to the rifle slot (slot 0), the
        // same material weapon_finish falls back to.
        assert_eq!(loot_material_index(""), 0);
        assert_eq!(loot_material_index("plasma-launcher"), 0);
        // Every catalog weapon maps inside the material table.
        for w in crate::game::weapon_catalog() {
            assert!(
                loot_material_index(&w.id) < LOOT_FINISH_IDS.len(),
                "{} index out of range",
                w.id
            );
        }
    }

    #[test]
    fn loot_world_pos_decodes_quantized_centimetres() {
        assert_eq!(loot_world_pos([150, -250, 0]), Vec3::new(1.5, -2.5, 0.0));
        assert_eq!(loot_world_pos([0, 0, 0]), Vec3::ZERO);
        let p = loot_world_pos([2350, 300, 1550]);
        assert_eq!(p, Vec3::new(23.5, 3.0, 15.5));
        for c in [p.x, p.y, p.z] {
            assert!(c.is_finite());
        }
    }

    #[test]
    fn loot_bob_is_bounded_periodic_and_safe() {
        assert_eq!(loot_bob(0.0, 0.0), 0.0);
        let period = std::f32::consts::TAU / LOOT_BOB_RATE;
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let b = loot_bob(t, 0.7);
            assert!(b.is_finite());
            assert!(b.abs() <= LOOT_BOB_AMP_M + 1e-5, "bob {b} out of range");
        }
        // One full period returns to the same offset (within float tolerance).
        let a = loot_bob(0.4, 1.3);
        let b = loot_bob(0.4 + period, 1.3);
        assert!((a - b).abs() < 1e-4);
        // Peak amplitude is actually reachable (not a constant zero).
        let peak = loot_bob(std::f32::consts::FRAC_PI_2 / LOOT_BOB_RATE, 0.0);
        assert!((peak - LOOT_BOB_AMP_M).abs() < 1e-5);
        // Non-finite inputs rest at zero.
        assert_eq!(loot_bob(f32::NAN, 0.0), 0.0);
        assert_eq!(loot_bob(1.0, f32::INFINITY), 0.0);
    }

    #[test]
    fn loot_spin_advances_at_constant_rate() {
        let y0 = loot_spin_y(1.0, 0.5);
        let y1 = loot_spin_y(2.0, 0.5);
        assert!((y1 - y0 - LOOT_SPIN_RATE).abs() < 1e-4);
        assert_eq!(loot_spin_y(0.0, 0.25), 0.25);
        assert_eq!(loot_spin_y(f32::NAN, 0.25), 0.0);
        assert_eq!(loot_spin_y(1.0, f32::NAN), 0.0);
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time pool/geometry bounds is the test's intent
    fn pool_covers_default_loot_and_constants_are_sane() {
        assert!(LOOT_VISUAL_SLOTS >= 6, "default map spawns 6 loot items");
        assert_eq!(LOOT_FINISH_IDS.len(), 5);
        assert!(LOOT_CRATE_HALF.x > 0.0 && LOOT_CRATE_HALF.y > 0.0 && LOOT_CRATE_HALF.z > 0.0);
        assert!(LOOT_HOVER_Y > 0.0 && LOOT_BOB_AMP_M > 0.0);
        // Crate stays clear of the floor at the bottom of its bob.
        assert!(LOOT_HOVER_Y - LOOT_BOB_AMP_M > LOOT_CRATE_HALF.y);
    }
}
