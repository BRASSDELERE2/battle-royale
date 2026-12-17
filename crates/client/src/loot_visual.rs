//! Floor-loot visuals: glowing, slowly spinning weapon crates hovering over
//! every floor-loot item the server has spawned (`LocalPlayer::loot_items`,
//! fed by `LootSpawn` / `LootDespawn`). Before this module the loot was only
//! reachable through the proximity prompt — nothing was drawn in the world.
//! Each hovering crate spins around Y ([`LOOT_SPIN_RATE`] rad/s, rate scaled
//! per weapon by [`loot_spin_weapon_scale`] via [`loot_spin_y_for`] so heavy
//! weapons turn slowly and deliberately while the SMG spins noticeably
//! faster — spin stays a constant-rate rotation), bobs vertically
//! ([`LOOT_BOB_AMP_M`] at [`LOOT_BOB_RATE`] rad/s, amplitude scaled per
//! weapon by [`loot_bob_weapon_scale`] via [`loot_bob_for_eased`] so heavy
//! weapons bob a little higher and the SMG lower) and wobbles gently on two
//! phase-shifted local axes (up to ~4 degrees per axis, [`LOOT_WOBBLE_AMP_RAD`]
//! at [`LOOT_WOBBLE_RATE`] rad/s), with the wobble amplitude scaled per weapon
//! by [`loot_wobble_weapon_scale`] via [`loot_wobble_for_eased`] so heavy
//! weapons rock calmer and the SMG livelier, so it feels buoyant instead of
//! rigidly spinning. The runtime bob and wobble motions use cubic
//! smoothstep-shaped harmonic curves: each raw sine is normalized to
//! `0..=1`, passed through the smoothstep `e = w * w * (3 - 2 * w)`, and
//! re-centred to `2 * e - 1`, which flattens the slope at every crest and
//! trough (zero vertical velocity at the extremes) while sweeping faster
//! through the middle and crossing zero at the same times as the raw sine.
//! The legacy raw helpers [`loot_bob`], [`loot_bob_for`], [`loot_wobble`] and
//! [`loot_wobble_for`] remain unchanged for compatibility and tests.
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
//!
//! Marker beams: each hovering crate is paired with a thin, tall additive
//! unlit light pillar ([`LootBeam`]) rising from just above the crate top,
//! tinted by the same per-weapon barrel colour (brighter than the crate
//! emissive) so dropped weapons read from across the map like a
//! battle-royale loot beacon. Beams are spawned in the same fixed slot order
//! as crates, stay centred on their steady beacon height while the crate bobs
//! beneath, stay out of the fog (`fog_enabled: false`) so distant beacons are
//! not washed out, and never cast or receive shadows. Each weapon class scales its
//! beam's base height and cross-section ([`loot_beam_weapon_scale`],
//! [`loot_beam_center_y_for`]): sniper beacons are the tallest and widest,
//! LMG next, shotgun slightly wider than the rifle baseline, and SMG the
//! shortest and narrowest, so beacon silhouette reads at a distance. Every
//! visible beacon's scale is multiplied by the pure guarded per-weapon helpers
//! [`loot_beam_shimmer_rate_scale`] and [`loot_beam_shimmer_for`](weapon_id, t,
//! phase) where `phase = slot_index * 0.9`, a gentle +/- [`LOOT_BEAM_SHIMMER_AMP`]
//! (6%) sine at [`LOOT_BEAM_SHIMMER_RATE_RAD_PER_S`] (2.6 rad/s) so
//! neighbouring beacons shimmer out of phase. Each weapon class scales the
//! shimmer tempo: sniper 0.8, shotgun 0.85, lmg 0.9, smg 1.3, rifle/unknown/
//! empty 1.0, so heavy beacons shimmer a little slower and the SMG's quicker
//! while rifle/unknown/empty ids reproduce [`loot_beam_shimmer`] exactly;
//! non-finite time/phase still leaves the scale at 1.0 and the multiplier
//! stays bounded 0.94x..=1.06x. The shimmer is uniform across X/Y/Z and layers
//! on top of the per-weapon base beacon scale and the highlighted-slot
//! highlight breathing, while beam position/height centring, crate transforms
//! and highlight pulse helpers stay unchanged. On top of its steady centre and
//! any highlighted lift, every visible beacon also drifts gently up and down
//! around that placement via the cubic-smoothstep-eased pure guarded helper
//! [`loot_beam_float_eased`]`(t, phase)` and its per-weapon form
//! [`loot_beam_float_for_eased`]`(t, phase, weapon_id)`, which scales the
//! float by the weapon's beacon height multiplier
//! [`loot_beam_weapon_scale`]`(weapon_id).y` so tall heavy beacons drift a
//! little more and the SMG less while slots bob out of phase; the eased wave
//! has zero slope at its crest/trough and sweeps faster through the middle,
//! keeps the legacy amplitude and zero-crossing times, and is layered on in
//! `update_loot_visuals` (non-finite time/phase yields 0.0). The legacy raw
//! float helpers [`loot_beam_float`] and [`loot_beam_float_for`] remain
//! unchanged for compatibility and tests, and the shimmer/highlight
//! behaviour is unchanged.
//!
//! Pickup highlight: the nearest floor-loot crate within
//! [`LOOT_PICKUP_RANGE_M`] (the same 3D distance from the local player's feet
//! to the loot anchor that the `[E]` pickup prompt uses) is scaled up by
//! [`LOOT_HIGHLIGHT_SCALE`] so the player can see at a glance which crate the
//! prompt refers to, and gently breathes around that size
//! (+/- [`LOOT_HIGHLIGHT_PULSE_AMP`] at [`LOOT_HIGHLIGHT_PULSE_RATE`] rad/s,
//! a 0.92x..1.08x multiplier) to draw the eye to the focused pickup. Every
//! other crate stays at scale 1.0. Beams are unit-scale stretches of their
//! mesh scaled by the weapon's base beacon scale
//! ([`loot_beam_weapon_scale`]), and the highlighted slot's beam widens to
//! 1.6x in X/Z (and is 1.05x taller) on top of that base and pulses with
//! the same gentle breath ([`loot_beam_scale_for`]), so the beacon points at
//! the focused crate. In sync with that breath the highlighted crate AND its
//! marker beam rise together by a subtle upward hover lift
//! ([`loot_highlight_lift`], 0..2 * [`LOOT_HIGHLIGHT_LIFT_M`], peaking at the
//! top of the scale pulse), drawing the pickup target toward the player;
//! non-highlighted slots have exactly 0.0 lift, so their crate and beam
//! get no highlight lift, and the beam keeps its steady centre plus its
//! gentle beacon float while sharing only the highlight lift. The highlighted
//! slot is picked per frame with an allocation-free iterator. The highlight
//! breath itself is per-weapon ([`loot_highlight_rate_scale`],
//! [`loot_highlight_amp_scale`]): heavy weapons (sniper, LMG) breathe slower
//! and deeper while the SMG breathes quicker and shallower, matching the
//! per-weapon bob/spin/beam feel series, and the rifle (plus unknown/empty
//! ids) keeps the uniform baseline breath exactly. The crate scale/lift and
//! beam scale of the highlighted slot at runtime use the cubic
//! smoothstep-eased helpers [`loot_highlight_scale_for_eased`],
//! [`loot_highlight_lift_for_eased`] and
//! [`loot_highlight_beam_scale_for_eased`] driven by
//! [`loot_highlight_pulse_for_eased`], which flatten the breath's slope at
//! crest/trough while rising faster through the shoulders. The legacy raw
//! per-weapon helpers [`loot_highlight_pulse_for`],
//! [`loot_highlight_lift_for`], [`loot_highlight_scale_for`] and
//! [`loot_highlight_beam_scale_for`] remain unchanged for compatibility and
//! tests.
//! The highlighted crate's hover wobble tilt amplitude is also boosted by
//! [`LOOT_HIGHLIGHT_WOBBLE_SCALE`] (1.35x) via the pure guarded helper
//! [`loot_highlight_wobble_scale`]`(highlighted)`, so the crate the player
//! can pick up rocks noticeably livelier while every other slot stays at
//! 1.0x; the per-weapon wobble scale composes underneath and spin, bob,
//! scale, lift and beam behaviour are unchanged.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use glam::Vec3;
use shared::protocol::{LOOT_PICKUP_RANGE_M, LootItem, dequantize_cm};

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
/// Max hover tilt per local axis (radians, ~4 degrees) for the gentle
/// two-axis wobble layered on top of the Y spin.
pub const LOOT_WOBBLE_AMP_RAD: f32 = 0.07;
/// Base angular rate (rad/s) of the hover wobble; the Z tilt axis runs at
/// 1.7x this rate so the two axes drift out of phase.
pub const LOOT_WOBBLE_RATE: f32 = 1.3;
/// Loot-marker beam height and cross-section width (metres).
pub const LOOT_BEAM_HEIGHT_M: f32 = 2.6;
pub const LOOT_BEAM_WIDTH_M: f32 = 0.035;
/// Clearance (metres) between the crate's hover centre and the bottom of
/// the beam, so the beam sits above the 0.08 m half-height crate top.
pub const LOOT_BEAM_BASE_ABOVE_HOVER_M: f32 = 0.22;
/// Fractional amplitude of the gentle scale shimmer every visible loot
/// beacon breathes at: the shimmer multiplier swings between
/// `1.0 - LOOT_BEAM_SHIMMER_AMP` (0.94x) and `1.0 + LOOT_BEAM_SHIMMER_AMP`
/// (1.06x), subtle enough to read as living energy rather than a pulse.
pub const LOOT_BEAM_SHIMMER_AMP: f32 = 0.06;
/// Angular rate (radians per second) of the loot beacon shimmer: ~2.4 s per
/// cycle at 2.6 rad/s, with a per-slot phase offset so neighbouring beams
/// shimmer out of step.
pub const LOOT_BEAM_SHIMMER_RATE_RAD_PER_S: f32 = 2.6;
/// Bounds of the per-weapon loot beacon shimmer rate scale (slowest heavy
/// weapon to quickest SMG).
#[allow(dead_code)] // documented bounds asserted by tests, mirroring the helper docs
pub const LOOT_BEAM_SHIMMER_RATE_SCALE_MIN: f32 = 0.8;
#[allow(dead_code)] // documented bounds asserted by tests, mirroring the helper docs
pub const LOOT_BEAM_SHIMMER_RATE_SCALE_MAX: f32 = 1.3;
/// Peak vertical displacement (metres) of the gentle steady beacon float:
/// each visible marker beam drifts up and down around its steady centre by
/// up to this many metres (scaled up for taller per-weapon beacons via
/// [`loot_beam_float_for_eased`]), so beacons feel like living markers.
pub const LOOT_BEAM_FLOAT_AMP_M: f32 = 0.04;
/// Angular rate (radians per second) of the beacon float: a slow ~7 s
/// cycle at 0.9 rad/s, phase-shifted per slot so neighbouring beacons do
/// not rise and fall in lockstep.
pub const LOOT_BEAM_FLOAT_RATE_RAD_PER_S: f32 = 0.9;
/// Uniform scale applied to the nearest in-range loot crate so the crate the
/// `[E]` prompt would pick up stands out from the rest of the loot field.
pub const LOOT_HIGHLIGHT_SCALE: f32 = 1.18;
/// Scale applied to the highlighted slot's marker beam: 1.6x wider in X/Z
/// around the beam centre and 1.05x taller in Y.
pub const LOOT_HIGHLIGHT_BEAM_SCALE: Vec3 = Vec3::new(1.6, 1.05, 1.6);
/// Amplitude multiplier applied to the nearest in-range (highlighted) loot
/// crate's hover wobble tilt: its X/Z rock amplitudes multiply by this
/// (1.35x), so the crate the `[E]` prompt would pick up rocks noticeably
/// livelier than the rest of the field while all other slots stay at 1.0x.
/// Composes on top of the per-weapon wobble scale (`loot_wobble_weapon_scale`).
pub const LOOT_HIGHLIGHT_WOBBLE_SCALE: f32 = 1.35;
/// Angular rate (rad/s) of the highlighted crate/beam highlight breath.
pub const LOOT_HIGHLIGHT_PULSE_RATE: f32 = 4.0;
/// Fractional +/- amplitude of the highlight breath: the highlighted scale
/// oscillates between 0.92x and 1.08x of its static base value.
pub const LOOT_HIGHLIGHT_PULSE_AMP: f32 = 0.08;
/// Base half-amplitude (metres) of the highlighted slot's upward hover
/// lift: the highlighted crate AND its marker beam rise together by
/// `LOOT_HIGHLIGHT_LIFT_M * (1.0 + sin(t * LOOT_HIGHLIGHT_PULSE_RATE))`,
/// i.e. 0..2*LOOT_HIGHLIGHT_LIFT_M (0..0.08 m), in sync with the highlight
/// scale pulse. Non-highlighted slots never lift.
pub const LOOT_HIGHLIGHT_LIFT_M: f32 = 0.04;
/// Bounds of the per-weapon highlight pulse rate scale (slowest heavy
/// weapon to quickest SMG).
#[allow(dead_code)] // documented bounds asserted by tests, mirroring the helper docs
pub const LOOT_HIGHLIGHT_RATE_SCALE_MIN: f32 = 0.6;
#[allow(dead_code)]
pub const LOOT_HIGHLIGHT_RATE_SCALE_MAX: f32 = 1.4;
/// Bounds of the per-weapon highlight pulse amplitude scale.
#[allow(dead_code)]
pub const LOOT_HIGHLIGHT_AMP_SCALE_MIN: f32 = 0.7;
#[allow(dead_code)]
pub const LOOT_HIGHLIGHT_AMP_SCALE_MAX: f32 = 1.3;

/// Weapon ids with a dedicated crate material, in `LootVisualAssets::materials`
/// order. Mirrors the viewmodel finish table; unknown ids fall back to slot 0
/// (rifle charcoal), matching `weapon_finish`'s fallback.
const LOOT_FINISH_IDS: [&str; 5] = ["rifle", "shotgun", "sniper", "smg", "lmg"];

/// Marker on every pooled crate entity.
#[derive(Component)]
pub struct LootVisual;

/// Marker on every pooled marker-beam entity.
#[derive(Component)]
pub struct LootBeam;

/// Shared handles created once at Startup (crate mesh + five materials, beam
/// mesh + five additive materials).
#[derive(Resource, Default)]
pub struct LootVisualAssets {
    pub mesh: Option<Handle<Mesh>>,
    pub materials: Vec<Handle<StandardMaterial>>,
    pub beam_mesh: Option<Handle<Mesh>>,
    pub beam_materials: Vec<Handle<StandardMaterial>>,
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
/// This is the weapon-agnostic base bob; the crate visuals use the
/// smoothstep-eased [`loot_bob_for_eased`], which scales
/// [`loot_bob_eased`] by the weapon's amplitude scale. Legacy raw helper kept
/// unchanged for compatibility and tests.
#[allow(dead_code)] // legacy raw loot motion helper kept for compatibility and tests
pub fn loot_bob(t: f32, phase: f32) -> f32 {
    if !t.is_finite() || !phase.is_finite() {
        return 0.0;
    }
    (t * LOOT_BOB_RATE + phase).sin() * LOOT_BOB_AMP_M
}

/// Cubic-smoothstep-eased hover bob for a loot crate at time `t` and slot
/// `phase`: the raw harmonic
/// `r = sin(t * LOOT_BOB_RATE + phase)` is normalized to
/// `w = 0.5 + 0.5 * r` in `0..=1`, shaped by the cubic smoothstep
/// `e = w * w * (3 - 2 * w)`, and re-centred to the signed curve
/// `s = 2 * e - 1`, returning `s * LOOT_BOB_AMP_M`. The curve has zero slope
/// at its crest and trough (crates ease to a soft stop at the top and bottom
/// of each bob instead of snapping direction) and sweeps faster through the
/// shoulders, while staying bounded in `[-LOOT_BOB_AMP_M, LOOT_BOB_AMP_M]`
/// and matching the legacy raw [`loot_bob`] at every peak (crest
/// `+LOOT_BOB_AMP_M`, trough `-LOOT_BOB_AMP_M`) and zero crossing (`0.0`).
/// Non-finite `t` or `phase` returns 0.0 (crate rests at anchor), matching
/// [`loot_bob`]. Periodic, finite, deterministic, pure; the crate visuals use
/// [`loot_bob_for_eased`] to scale it per weapon.
pub fn loot_bob_eased(t: f32, phase: f32) -> f32 {
    if !t.is_finite() || !phase.is_finite() {
        return 0.0;
    }
    let r = (t * LOOT_BOB_RATE + phase).sin();
    let w = (0.5 + 0.5 * r).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    (2.0 * e - 1.0) * LOOT_BOB_AMP_M
}

/// Weapon-scaled eased hover bob for a loot crate at time `t` and slot
/// `phase`: [`loot_bob_eased`]`(t, phase) * loot_bob_weapon_scale(weapon_id)`.
/// Non-finite `t` or `phase` returns 0.0 (crate rests at anchor), matching
/// [`loot_bob_eased`]; rifle and unknown/empty ids reproduce
/// [`loot_bob_eased`] exactly. Bounded by `LOOT_BOB_AMP_M * scale`, finite,
/// deterministic, pure. This is the runtime crate bob in `update_loot_visuals`;
/// the legacy raw [`loot_bob_for`] is kept unchanged for compatibility and
/// tests.
pub fn loot_bob_for_eased(t: f32, phase: f32, weapon_id: &str) -> f32 {
    loot_bob_eased(t, phase) * loot_bob_weapon_scale(weapon_id)
}

/// Weapon-scaled hover bob for a loot crate at time `t` and slot `phase`:
/// [`loot_bob`]`(t, phase) * loot_bob_weapon_scale(weapon_id)`. Non-finite
/// `t` or `phase` returns 0.0 (crate rests at anchor), matching [`loot_bob`].
/// Finite and deterministic. Pure legacy raw helper kept unchanged for
/// compatibility and tests; runtime uses [`loot_bob_for_eased`].
#[allow(dead_code)] // legacy raw loot motion helper kept for compatibility and tests
pub fn loot_bob_for(t: f32, phase: f32, weapon_id: &str) -> f32 {
    loot_bob(t, phase) * loot_bob_weapon_scale(weapon_id)
}

/// Y rotation (radians) for a slot at time `t`, phase-shifted per slot.
/// Non-finite inputs return 0.0. This is the weapon-agnostic base spin; the
/// crate visuals use [`loot_spin_y_for`], which scales this rate per weapon.
#[allow(dead_code)] // weapon-agnostic base API kept for compatibility and tests
pub fn loot_spin_y(t: f32, phase: f32) -> f32 {
    if !t.is_finite() || !phase.is_finite() {
        return 0.0;
    }
    t * LOOT_SPIN_RATE + phase
}

/// Weapon-scaled Y rotation (radians) for a loot slot at time `t` and slot
/// `phase`: `t * LOOT_SPIN_RATE * loot_spin_weapon_scale(weapon_id) + phase`,
/// i.e. [`loot_spin_y`] with its rate scaled per weapon. Non-finite `t` or
/// `phase` returns 0.0, matching [`loot_spin_y`]. Finite, deterministic,
/// and identical to `loot_spin_y(t, phase)` for the rifle (scale 1.0).
/// Pure.
pub fn loot_spin_y_for(t: f32, phase: f32, weapon_id: &str) -> f32 {
    if !t.is_finite() || !phase.is_finite() {
        return 0.0;
    }
    t * LOOT_SPIN_RATE * loot_spin_weapon_scale(weapon_id) + phase
}

/// Small hover tilt `(tilt_x, tilt_z)` in radians for a slot at time `t`,
/// phase-shifted per slot. `tilt_x = sin(t * RATE + phase) * AMP`,
/// `tilt_z = sin(t * RATE * 1.7 + phase * 1.3 + 0.9) * AMP * 0.7`, so the
/// two axes are out of phase and the crate never tips the same way twice.
/// Non-finite `t` or `phase` returns `(0.0, 0.0)`. Legacy raw helper kept
/// unchanged for compatibility and tests; the crate visuals use the
/// cubic-smoothstep-eased [`loot_wobble_eased`] and
/// [`loot_wobble_for_eased`].
#[allow(dead_code)] // legacy raw loot motion helper kept for compatibility and tests
pub fn loot_wobble(t: f32, phase: f32) -> (f32, f32) {
    if !t.is_finite() || !phase.is_finite() {
        return (0.0, 0.0);
    }
    let tilt_x = (t * LOOT_WOBBLE_RATE + phase).sin() * LOOT_WOBBLE_AMP_RAD;
    let tilt_z = (t * LOOT_WOBBLE_RATE * 1.7 + phase * 1.3 + 0.9).sin() * LOOT_WOBBLE_AMP_RAD * 0.7;
    (tilt_x, tilt_z)
}

/// Cubic-smoothstep-eased hover tilt `(tilt_x, tilt_z)` in radians for a
/// slot at time `t`, phase-shifted per slot. Each axis takes its raw
/// harmonic sine (`t * LOOT_WOBBLE_RATE + phase` on X and
/// `t * LOOT_WOBBLE_RATE * 1.7 + phase * 1.3 + 0.9` on Z), normalizes it to
/// `w = 0.5 + 0.5 * r` in `0..=1`, shapes it through the cubic smoothstep
/// `e = w * w * (3 - 2 * w)`, re-centres to the signed curve `2 * e - 1`,
/// and scales by `LOOT_WOBBLE_AMP_RAD` on X and `LOOT_WOBBLE_AMP_RAD * 0.7`
/// on Z. Each axis therefore eases to a soft stop at its crest and trough
/// (zero slope) and sweeps faster through the shoulders, while preserving
/// the legacy amplitude bounds and matching the raw [`loot_wobble`] at every
/// harmonic peak (crest/trough) and zero crossing. Non-finite `t` or `phase`
/// returns `(0.0, 0.0)`, matching [`loot_wobble`]. Bounded, finite,
/// deterministic, pure; the crate visuals use [`loot_wobble_for_eased`] to
/// scale it per weapon.
pub fn loot_wobble_eased(t: f32, phase: f32) -> (f32, f32) {
    if !t.is_finite() || !phase.is_finite() {
        return (0.0, 0.0);
    }
    let rx = (t * LOOT_WOBBLE_RATE + phase).sin();
    let wx = (0.5 + 0.5 * rx).clamp(0.0, 1.0);
    let ex = wx * wx * (3.0 - 2.0 * wx);
    let tilt_x = (2.0 * ex - 1.0) * LOOT_WOBBLE_AMP_RAD;
    let rz = (t * LOOT_WOBBLE_RATE * 1.7 + phase * 1.3 + 0.9).sin();
    let wz = (0.5 + 0.5 * rz).clamp(0.0, 1.0);
    let ez = wz * wz * (3.0 - 2.0 * wz);
    let tilt_z = (2.0 * ez - 1.0) * LOOT_WOBBLE_AMP_RAD * 0.7;
    (tilt_x, tilt_z)
}

/// Per-weapon amplitude multiplier for the hover wobble: sniper 0.8,
/// lmg 0.9, shotgun 0.95, smg 1.25, rifle and unknown/empty ids 1.0.
/// Heavy weapons wobble calmer while the SMG's crate rocks livelier,
/// matching the per-weapon spin/highlight tempo series. Always finite
/// and positive, bounded [0.7, 1.3]. Pure.
pub fn loot_wobble_weapon_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.8,
        "lmg" => 0.9,
        "shotgun" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon eased hover tilt `(tilt_x, tilt_z)` in radians for a slot at
/// time `t`: [`loot_wobble_eased`]`(t, phase)` scaled component-wise by
/// [`loot_wobble_weapon_scale`]`(weapon_id)`. Non-finite `t` or `phase`
/// still returns `(0.0, 0.0)`; rifle and unknown/empty ids reproduce
/// [`loot_wobble_eased`] exactly. Bounded by `LOOT_WOBBLE_AMP_RAD * scale` on
/// X and `LOOT_WOBBLE_AMP_RAD * 0.7 * scale` on Z, finite and deterministic.
/// Pure. This is the runtime hover wobble in `update_loot_visuals`; the
/// legacy raw [`loot_wobble_for`] is kept unchanged for compatibility and
/// tests.
pub fn loot_wobble_for_eased(t: f32, phase: f32, weapon_id: &str) -> (f32, f32) {
    let (x, z) = loot_wobble_eased(t, phase);
    let scale = loot_wobble_weapon_scale(weapon_id);
    (x * scale, z * scale)
}

/// Per-weapon hover tilt `(tilt_x, tilt_z)` in radians for a slot at time
/// `t`: [`loot_wobble`]`(t, phase)` scaled component-wise by
/// [`loot_wobble_weapon_scale`]`(weapon_id)`. Non-finite `t` or `phase`
/// still returns `(0.0, 0.0)`; rifle and unknown/empty ids reproduce
/// [`loot_wobble`] exactly. Bounded by `LOOT_WOBBLE_AMP_RAD * scale` on X
/// and `LOOT_WOBBLE_AMP_RAD * 0.7 * scale` on Z, finite and
/// deterministic. Pure legacy raw helper kept unchanged for compatibility
/// and tests; runtime uses [`loot_wobble_for_eased`].
#[allow(dead_code)] // legacy raw loot motion helper kept for compatibility and tests
pub fn loot_wobble_for(t: f32, phase: f32, weapon_id: &str) -> (f32, f32) {
    let (x, z) = loot_wobble(t, phase);
    let scale = loot_wobble_weapon_scale(weapon_id);
    (x * scale, z * scale)
}

/// Per-weapon loot beacon base scale relative to the pooled beam mesh
/// (`LOOT_BEAM_WIDTH_M` x `LOOT_BEAM_HEIGHT_M`): x/z widen the beam
/// cross-section and y stretches its height. Sniper 1.35 tall / 1.15 wide,
/// lmg 1.2 tall / 1.1 wide, shotgun 1.1 tall / 1.15 wide, smg 0.85 tall /
/// 0.9 wide, rifle and unknown/empty ids 1.0. Always finite and each
/// component in [0.8, 1.4].
pub fn loot_beam_weapon_scale(weapon_id: &str) -> Vec3 {
    match weapon_id {
        "sniper" => Vec3::new(1.15, 1.35, 1.15),
        "lmg" => Vec3::new(1.1, 1.2, 1.1),
        "shotgun" => Vec3::new(1.15, 1.1, 1.15),
        "smg" => Vec3::new(0.9, 0.85, 0.9),
        _ => Vec3::ONE,
    }
}

/// Per-weapon hover-bob amplitude scale for loot crates: sniper 1.25,
/// lmg 1.15, shotgun 1.1, smg 0.85, rifle and unknown/empty ids 1.0.
/// Heavy weapons bob a little higher and the SMG lower, matching the
/// per-weapon beacon feel series (`loot_beam_weapon_scale`). The largest
/// scale still keeps the crate clear of the floor at the bob trough and
/// below the marker beam at the bob crest. Always finite and positive,
/// bounded in [0.8, 1.3].
pub fn loot_bob_weapon_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon spin-rate scale for loot crates: sniper 0.8, lmg 0.9,
/// shotgun 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy weapons
/// turn slowly and deliberately while the SMG spins noticeably faster.
/// Always finite and positive, bounded in [0.75, 1.3].
pub fn loot_spin_weapon_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.8,
        "lmg" => 0.9,
        "shotgun" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Y centre of the marker beam box placed above a loot anchor at `anchor_y`
/// for a weapon's base beacon height: hover height, plus clearance, plus
/// half the beam height scaled by `loot_beam_weapon_scale(weapon_id).y`, so
/// taller beacons stay anchored at the same bottom edge just above the crate.
///
/// This returns the steady centre only: the update system adds a gentle
/// cubic-smoothstep-eased vertical float on top
/// ([`loot_beam_float_for_eased`]) in addition to the highlighted slot's
/// shared hover lift ([`loot_highlight_lift`]), so the highlighted beam
/// rises in sync with its crate while every beacon drifts softly around its
/// placement; non-highlighted slots add exactly 0.0 lift.
/// A non-finite `anchor_y` is treated as 0, returning the offset-only part.
pub fn loot_beam_center_y_for(anchor_y: f32, weapon_id: &str) -> f32 {
    let anchor_y = if anchor_y.is_finite() { anchor_y } else { 0.0 };
    let beam_height = LOOT_BEAM_HEIGHT_M * loot_beam_weapon_scale(weapon_id).y;
    anchor_y + LOOT_HOVER_Y + LOOT_BEAM_BASE_ABOVE_HOVER_M + beam_height * 0.5
}

/// Y centre of the marker beam box placed above a loot anchor at `anchor_y`,
/// using the rifle baseline beacon height (legacy fixed-height semantics).
///
/// This returns the steady centre only: the update system adds a gentle
/// cubic-smoothstep-eased vertical float on top
/// ([`loot_beam_float_for_eased`]) in addition to the highlighted lift. A
/// non-finite `anchor_y` is treated as 0, returning the offset-only part
/// `LOOT_HOVER_Y + LOOT_BEAM_BASE_ABOVE_HOVER_M +
/// LOOT_BEAM_HEIGHT_M * 0.5`.
#[allow(dead_code)] // legacy fixed-height (rifle baseline) API kept for compatibility and tests
pub fn loot_beam_center_y(anchor_y: f32) -> f32 {
    loot_beam_center_y_for(anchor_y, "rifle")
}

/// Gentle vertical float (metres) of a marker beam at time `t` (seconds)
/// and per-slot `phase`: non-finite `t` or `phase` returns 0.0 (beam at its
/// steady centre); otherwise `(t * LOOT_BEAM_FLOAT_RATE_RAD_PER_S + phase).sin()`
/// times `LOOT_BEAM_FLOAT_AMP_M`, a slow breathing drift bounded
/// `[-LOOT_BEAM_FLOAT_AMP_M, LOOT_BEAM_FLOAT_AMP_M]` (±0.04 m), periodic with
/// period `TAU / LOOT_BEAM_FLOAT_RATE_RAD_PER_S` (~7 s), finite and
/// deterministic. This is the weapon-agnostic base float; the beam visuals
/// use the smoothstep-eased [`loot_beam_float_for_eased`], which scales
/// [`loot_beam_float_eased`] by the weapon's beacon height multiplier.
/// Legacy raw helper kept unchanged for compatibility and tests.
#[allow(dead_code)] // legacy raw loot motion helper kept for compatibility and tests
pub fn loot_beam_float(t: f32, phase: f32) -> f32 {
    if !t.is_finite() || !phase.is_finite() {
        return 0.0;
    }
    (t * LOOT_BEAM_FLOAT_RATE_RAD_PER_S + phase).sin() * LOOT_BEAM_FLOAT_AMP_M
}

/// Cubic-smoothstep-eased gentle vertical float (metres) of a marker beam at
/// time `t` (seconds) and per-slot `phase`. The raw harmonic
/// `r = sin(t * LOOT_BEAM_FLOAT_RATE_RAD_PER_S + phase)` is normalized to
/// `w = 0.5 + 0.5 * r` in `0..=1`, shaped by the cubic smoothstep
/// `e = w * w * (3 - 2 * w)`, re-centred to the signed curve `s = 2 * e - 1`,
/// and scaled by `LOOT_BEAM_FLOAT_AMP_M`. Beacons therefore hang with zero
/// slope at the top and bottom of each drift (a soft, weightless turnaround)
/// and sweep faster through the middle, while staying bounded
/// `[-LOOT_BEAM_FLOAT_AMP_M, LOOT_BEAM_FLOAT_AMP_M]` (±0.04 m), periodic with
/// period `TAU / LOOT_BEAM_FLOAT_RATE_RAD_PER_S` (~7 s), and matching the
/// legacy raw [`loot_beam_float`] at every crest (`+LOOT_BEAM_FLOAT_AMP_M`),
/// trough (`-LOOT_BEAM_FLOAT_AMP_M`) and zero crossing (`0.0`). Non-finite
/// `t` or `phase` returns 0.0 (beam at its steady centre), matching
/// [`loot_beam_float`]. Finite, deterministic, pure; the beam visuals use
/// [`loot_beam_float_for_eased`] to scale it per weapon beacon height.
pub fn loot_beam_float_eased(t: f32, phase: f32) -> f32 {
    if !t.is_finite() || !phase.is_finite() {
        return 0.0;
    }
    let r = (t * LOOT_BEAM_FLOAT_RATE_RAD_PER_S + phase).sin();
    let w = (0.5 + 0.5 * r).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    (2.0 * e - 1.0) * LOOT_BEAM_FLOAT_AMP_M
}

/// Weapon-scaled eased gentle vertical float for a marker beam at time `t`
/// and slot `phase`: [`loot_beam_float_eased`]`(t, phase) *
/// loot_beam_weapon_scale(weapon_id).y` (the weapon's beacon height
/// multiplier, e.g. sniper 1.35, lmg 1.2, shotgun 1.1, smg 0.85, rifle and
/// unknown/empty ids 1.0), so taller heavy beacons drift a little more and
/// the SMG less. Non-finite `t` or `phase` returns 0.0; rifle and
/// unknown/empty ids reproduce [`loot_beam_float_eased`] exactly. Bounded by
/// `LOOT_BEAM_FLOAT_AMP_M * 1.35` (±0.054 m), finite and deterministic.
/// Pure. This is the runtime beacon float layered on the steady beam centre
/// in `update_loot_visuals`; the legacy raw [`loot_beam_float_for`] is kept
/// unchanged for compatibility and tests.
pub fn loot_beam_float_for_eased(t: f32, phase: f32, weapon_id: &str) -> f32 {
    loot_beam_float_eased(t, phase) * loot_beam_weapon_scale(weapon_id).y
}

/// Weapon-scaled gentle vertical float for a marker beam at time `t` and
/// slot `phase`: [`loot_beam_float`]`(t, phase) *
/// loot_beam_weapon_scale(weapon_id).y` (the weapon's beacon height
/// multiplier, e.g. sniper 1.35, lmg 1.2, shotgun 1.1, smg 0.85, rifle and
/// unknown/empty ids 1.0), so taller heavy beacons drift a little more and
/// the SMG less. Non-finite `t` or `phase` returns 0.0; rifle and
/// unknown/empty ids reproduce [`loot_beam_float`] exactly. Bounded by
/// `LOOT_BEAM_FLOAT_AMP_M * 1.35` (±0.054 m), finite and deterministic.
/// Pure legacy raw helper kept unchanged for compatibility and tests; runtime
/// uses [`loot_beam_float_for_eased`].
#[allow(dead_code)] // legacy raw loot motion helper kept for compatibility and tests
pub fn loot_beam_float_for(t: f32, phase: f32, weapon_id: &str) -> f32 {
    loot_beam_float(t, phase) * loot_beam_weapon_scale(weapon_id).y
}

/// Pick the slot index with the smallest finite distance `<= range` from
/// `(index, distance)` entries, keeping the FIRST encountered entry on ties
/// (strict `<` while scanning). Returns `None` when `range` is non-finite or
/// non-positive, or when no entry qualifies; non-finite distances are ignored.
pub fn nearest_in_range(
    distances: impl Iterator<Item = (usize, f32)>,
    range: f32,
) -> Option<usize> {
    if !range.is_finite() || range <= 0.0 {
        return None;
    }
    let mut best: Option<(usize, f32)> = None;
    for (index, dist) in distances {
        if !dist.is_finite() || dist > range {
            continue;
        }
        if best.is_none_or(|(_, best_dist)| dist < best_dist) {
            best = Some((index, dist));
        }
    }
    best.map(|(index, _)| index)
}

/// Uniform crate scale for a slot: [`LOOT_HIGHLIGHT_SCALE`] when highlighted,
/// otherwise `1.0` (the crate's normal size).
pub fn loot_highlight_scale(highlighted: bool) -> f32 {
    if highlighted {
        LOOT_HIGHLIGHT_SCALE
    } else {
        1.0
    }
}

/// Marker-beam scale for a slot: [`LOOT_HIGHLIGHT_BEAM_SCALE`] when
/// highlighted, otherwise `Vec3::ONE` (the beam's normal width/height).
pub fn loot_highlight_beam_scale(highlighted: bool) -> Vec3 {
    if highlighted {
        LOOT_HIGHLIGHT_BEAM_SCALE
    } else {
        Vec3::ONE
    }
}

/// Hover-wobble amplitude multiplier for a loot crate: `highlighted` slots
/// (the nearest one inside pickup range) return `LOOT_HIGHLIGHT_WOBBLE_SCALE`
/// (1.35x) so the crate the `[E]` prompt would pick up rocks livelier, while
/// every other slot returns exactly 1.0x. Always finite and positive, bounded
/// `[1.0, LOOT_HIGHLIGHT_WOBBLE_SCALE]`, deterministic. Pure.
pub fn loot_highlight_wobble_scale(highlighted: bool) -> f32 {
    if highlighted {
        LOOT_HIGHLIGHT_WOBBLE_SCALE
    } else {
        1.0
    }
}

/// Smooth highlight breath at time `t`: a sine of angular rate
/// [`LOOT_HIGHLIGHT_PULSE_RATE`] scaled to `+/-` [`LOOT_HIGHLIGHT_PULSE_AMP`],
/// so the result is bounded in `[-AMP, AMP]`. Non-finite `t` returns 0.0
/// (no pulse, caller falls back to the static highlight scale).
#[allow(dead_code)] // weapon-agnostic baseline API kept for compatibility and tests
pub fn loot_highlight_pulse(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    (t * LOOT_HIGHLIGHT_PULSE_RATE).sin() * LOOT_HIGHLIGHT_PULSE_AMP
}

/// Upward hover lift (metres) for a slot at time `t`: non-highlighted slots
/// return exactly 0.0; the highlighted slot returns
/// `LOOT_HIGHLIGHT_LIFT_M * (1.0 + loot_highlight_pulse(t) / LOOT_HIGHLIGHT_PULSE_AMP)`
/// (0..=2*LOOT_HIGHLIGHT_LIFT_M, same sine phase as the scale pulse).
/// Non-finite `t` drops the pulse and yields the static `LOOT_HIGHLIGHT_LIFT_M`.
/// Always finite, non-negative and deterministic. Pure.
#[allow(dead_code)] // weapon-agnostic baseline API kept for compatibility and tests
pub fn loot_highlight_lift(highlighted: bool, t: f32) -> f32 {
    if !highlighted {
        return 0.0;
    }
    LOOT_HIGHLIGHT_LIFT_M * (1.0 + loot_highlight_pulse(t) / LOOT_HIGHLIGHT_PULSE_AMP)
}

/// Time-varying crate scale for a slot: non-highlighted slots stay at exactly
/// `1.0`; the highlighted slot breathes around [`LOOT_HIGHLIGHT_SCALE`] by
/// `1.0 + loot_highlight_pulse(t)` (0.92x..1.08x, always positive). Non-finite
/// `t` drops the pulse and yields the static highlighted base. Pairs with
/// [`loot_highlight_lift`], which shares this pulse's phase so the
/// highlighted crate and beam rise as they grow.
#[allow(dead_code)] // weapon-agnostic baseline API kept for compatibility and tests
pub fn loot_highlight_scale_at(highlighted: bool, t: f32) -> f32 {
    if !highlighted {
        return 1.0;
    }
    loot_highlight_scale(true) * (1.0 + loot_highlight_pulse(t))
}

/// Time-varying marker-beam scale for a slot: non-highlighted slots stay at
/// exactly `Vec3::ONE`; the highlighted slot's whole scale vector
/// ([`LOOT_HIGHLIGHT_BEAM_SCALE`]) breathes by `1.0 + loot_highlight_pulse(t)`.
/// Because the multiply applies to all components, the beam's Y (base 1.05)
/// also modulates slightly in height along with its X/Z width; this keeps
/// the pulse uniform and simple. Non-finite `t` drops the pulse and yields
/// the static highlighted base.
#[allow(dead_code)] // weapon-agnostic baseline API kept for compatibility and tests
pub fn loot_highlight_beam_scale_at(highlighted: bool, t: f32) -> Vec3 {
    if !highlighted {
        return Vec3::ONE;
    }
    loot_highlight_beam_scale(true) * (1.0 + loot_highlight_pulse(t))
}

/// Final marker-beam scale for a slot: the per-weapon highlight breathing
/// scale [`loot_highlight_beam_scale_for`] multiplied componentwise by the
/// weapon's base beacon scale [`loot_beam_weapon_scale`]. Pure. Legacy raw
/// helper kept unchanged for compatibility and tests; runtime uses the eased
/// highlight scale composed with the same per-weapon base.
#[allow(dead_code)] // legacy raw highlight helper kept for compatibility and tests
pub fn loot_beam_scale_for(weapon_id: &str, highlighted: bool, t: f32) -> Vec3 {
    loot_highlight_beam_scale_for(weapon_id, highlighted, t) * loot_beam_weapon_scale(weapon_id)
}

/// Per-slot shimmer multiplier for a loot beacon's scale at time `t` seconds
/// and slot `phase` (radians, the same `slot_index * 0.9` phase the bob and
/// wobble use): `1.0` for non-finite `t` or `phase`; otherwise `1.0 +
/// LOOT_BEAM_SHIMMER_AMP * (t * LOOT_BEAM_SHIMMER_RATE_RAD_PER_S + phase).sin()`.
/// Bounded `[1.0 - LOOT_BEAM_SHIMMER_AMP, 1.0 + LOOT_BEAM_SHIMMER_AMP]`
/// (0.94..=1.06), positive, periodic with period `TAU /
/// LOOT_BEAM_SHIMMER_RATE_RAD_PER_S`, finite and deterministic. Pure.
pub fn loot_beam_shimmer(t: f32, phase: f32) -> f32 {
    if !t.is_finite() || !phase.is_finite() {
        return 1.0;
    }
    let amp = LOOT_BEAM_SHIMMER_AMP;
    1.0 + amp * (t * LOOT_BEAM_SHIMMER_RATE_RAD_PER_S + phase).sin()
}

/// Per-weapon rate multiplier for the loot beacon shimmer: sniper 0.8,
/// shotgun 0.85, lmg 0.9, smg 1.3, rifle and unknown/empty ids 1.0. Heavy
/// weapons' beacons shimmer a little slower and the SMG's quicker, while
/// the rifle baseline stays at the shared [`LOOT_BEAM_SHIMMER_RATE_RAD_PER_S`]
/// tempo. Always finite and positive, bounded in
/// [`LOOT_BEAM_SHIMMER_RATE_SCALE_MIN`]..=[`LOOT_BEAM_SHIMMER_RATE_SCALE_MAX`]
/// (0.8..=1.3). Pure.
pub fn loot_beam_shimmer_rate_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.8,
        "shotgun" => 0.85,
        "lmg" => 0.9,
        "smg" => 1.3,
        _ => 1.0,
    }
}

/// Per-weapon loot beacon shimmer multiplier at time `t` seconds and slot
/// `phase` (radians): [`loot_beam_shimmer`] evaluated at `t *
/// loot_beam_shimmer_rate_scale(weapon_id)` so each weapon class scales the
/// shimmer tempo while keeping the same per-slot phase offset; rifle and
/// unknown/empty ids (rate 1.0) reproduce [`loot_beam_shimmer`]`(t, phase)`
/// exactly. Non-finite `t` or `phase` returns 1.0, the multiplier stays
/// bounded `[1.0 - LOOT_BEAM_SHIMMER_AMP, 1.0 + LOOT_BEAM_SHIMMER_AMP]`
/// (0.94..=1.06), positive, finite and deterministic. Pure.
pub fn loot_beam_shimmer_for(weapon_id: &str, t: f32, phase: f32) -> f32 {
    loot_beam_shimmer(t * loot_beam_shimmer_rate_scale(weapon_id), phase)
}

/// Per-weapon rate multiplier for the highlighted-loot breath: sniper
/// 0.7, lmg 0.85, shotgun 0.9, smg 1.3, rifle and unknown/empty ids 1.0.
/// Heavy weapons breathe slower and the SMG quicker. Always finite and
/// positive, bounded in [`LOOT_HIGHLIGHT_RATE_SCALE_MIN`]..=
/// [`LOOT_HIGHLIGHT_RATE_SCALE_MAX`]. Pure.
pub fn loot_highlight_rate_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.7,
        "lmg" => 0.85,
        "shotgun" => 0.9,
        "smg" => 1.3,
        _ => 1.0,
    }
}

/// Per-weapon amplitude multiplier for the highlighted-loot breath:
/// sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.8, rifle and unknown/empty
/// ids 1.0. Heavy weapons breathe deeper and the SMG shallower. Always
/// finite and positive, bounded in [`LOOT_HIGHLIGHT_AMP_SCALE_MIN`]..=
/// [`LOOT_HIGHLIGHT_AMP_SCALE_MAX`]. Pure.
pub fn loot_highlight_amp_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "shotgun" => 1.15,
        "lmg" => 1.1,
        "smg" => 0.8,
        _ => 1.0,
    }
}

/// Per-weapon highlight breath at time `t`: non-finite `t` returns 0.0;
/// otherwise `(t * LOOT_HIGHLIGHT_PULSE_RATE * loot_highlight_rate_scale(weapon_id)).sin()
/// * LOOT_HIGHLIGHT_PULSE_AMP * loot_highlight_amp_scale(weapon_id)`. Bounded
/// in `[-(AMP * amp), AMP * amp]`; rifle/unknown/empty ids reproduce
/// [`loot_highlight_pulse`] exactly. Pure. Legacy raw helper kept unchanged
/// for compatibility and tests; runtime uses [`loot_highlight_pulse_for_eased`].
#[allow(dead_code)] // legacy raw highlight helper kept for compatibility and tests
pub fn loot_highlight_pulse_for(weapon_id: &str, t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    (t * LOOT_HIGHLIGHT_PULSE_RATE * loot_highlight_rate_scale(weapon_id)).sin()
        * LOOT_HIGHLIGHT_PULSE_AMP
        * loot_highlight_amp_scale(weapon_id)
}

/// Per-weapon upward hover lift (metres): non-highlighted slots return
/// exactly 0.0; highlighted slots return
/// `LOOT_HIGHLIGHT_LIFT_M * (1.0 + loot_highlight_pulse_for(weapon_id, t) / (LOOT_HIGHLIGHT_PULSE_AMP * loot_highlight_amp_scale(weapon_id)))`
/// (0..=2*LOOT_HIGHLIGHT_LIFT_M, crest/trough at the weapon's own tempo).
/// Non-finite `t` yields the static `LOOT_HIGHLIGHT_LIFT_M`. Always finite,
/// non-negative, deterministic. Pure. Legacy raw helper kept unchanged for
/// compatibility and tests; runtime uses [`loot_highlight_lift_for_eased`].
#[allow(dead_code)] // legacy raw highlight helper kept for compatibility and tests
pub fn loot_highlight_lift_for(weapon_id: &str, highlighted: bool, t: f32) -> f32 {
    if !highlighted {
        return 0.0;
    }
    let amp = LOOT_HIGHLIGHT_PULSE_AMP * loot_highlight_amp_scale(weapon_id);
    LOOT_HIGHLIGHT_LIFT_M * (1.0 + loot_highlight_pulse_for(weapon_id, t) / amp)
}

/// Per-weapon time-varying crate scale: non-highlighted slots stay at
/// exactly `1.0`; highlighted slots breathe around [`LOOT_HIGHLIGHT_SCALE`]
/// by `1.0 + loot_highlight_pulse_for(weapon_id, t)`. Non-finite `t`
/// yields the static highlighted base. Pure. Legacy raw helper kept unchanged
/// for compatibility and tests; runtime uses [`loot_highlight_scale_for_eased`].
#[allow(dead_code)] // legacy raw highlight helper kept for compatibility and tests
pub fn loot_highlight_scale_for(weapon_id: &str, highlighted: bool, t: f32) -> f32 {
    if !highlighted {
        return 1.0;
    }
    loot_highlight_scale(true) * (1.0 + loot_highlight_pulse_for(weapon_id, t))
}

/// Per-weapon time-varying marker-beam scale: non-highlighted slots stay
/// at exactly `Vec3::ONE`; highlighted slots breathe
/// [`LOOT_HIGHLIGHT_BEAM_SCALE`] by `1.0 + loot_highlight_pulse_for(weapon_id, t)`.
/// Non-finite `t` yields the static highlighted base. Pure. Legacy raw helper
/// kept unchanged for compatibility and tests; runtime uses
/// [`loot_highlight_beam_scale_for_eased`].
#[allow(dead_code)] // legacy raw highlight helper kept for compatibility and tests
pub fn loot_highlight_beam_scale_for(weapon_id: &str, highlighted: bool, t: f32) -> Vec3 {
    if !highlighted {
        return Vec3::ONE;
    }
    loot_highlight_beam_scale(true) * (1.0 + loot_highlight_pulse_for(weapon_id, t))
}

/// Per-weapon cubic-smoothstep-eased highlight breath at time `t`: non-finite
/// `t` returns 0.0 (the same resting fallback as the legacy raw helper).
/// Otherwise the raw sine
/// `r = sin(t * LOOT_HIGHLIGHT_PULSE_RATE * loot_highlight_rate_scale(weapon_id))`
/// is normalized to `w = 0.5 + 0.5 * r` in `0..=1`, mapped through the cubic
/// smoothstep `e = w * w * (3 - 2 * w)`, and re-centred to
/// `(2 * e - 1) * LOOT_HIGHLIGHT_PULSE_AMP * loot_highlight_amp_scale(weapon_id)`.
/// Bounded in `[-(AMP * amp), AMP * amp]`, matches the legacy raw pulse at
/// crest (`+AMP * amp`), trough (`-AMP * amp`) and zero crossings (`0.0`),
/// has zero slope at crest and trough and faster shoulders, and is periodic,
/// finite and deterministic. Pure.
pub fn loot_highlight_pulse_for_eased(weapon_id: &str, t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let r = (t * LOOT_HIGHLIGHT_PULSE_RATE * loot_highlight_rate_scale(weapon_id)).sin();
    let w = (0.5 + 0.5 * r).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    (2.0 * e - 1.0) * LOOT_HIGHLIGHT_PULSE_AMP * loot_highlight_amp_scale(weapon_id)
}

/// Per-weapon upward hover lift (metres) using the eased highlight breath:
/// non-highlighted slots return exactly 0.0; highlighted slots return
/// `LOOT_HIGHLIGHT_LIFT_M * (1.0 + loot_highlight_pulse_for_eased(weapon_id, t) / (LOOT_HIGHLIGHT_PULSE_AMP * loot_highlight_amp_scale(weapon_id)))`
/// (bounded `0..=2*LOOT_HIGHLIGHT_LIFT_M`). Non-finite `t` yields the static
/// `LOOT_HIGHLIGHT_LIFT_M`. Always finite, non-negative, deterministic. Pure.
pub fn loot_highlight_lift_for_eased(weapon_id: &str, highlighted: bool, t: f32) -> f32 {
    if !highlighted {
        return 0.0;
    }
    let amp = LOOT_HIGHLIGHT_PULSE_AMP * loot_highlight_amp_scale(weapon_id);
    LOOT_HIGHLIGHT_LIFT_M * (1.0 + loot_highlight_pulse_for_eased(weapon_id, t) / amp)
}

/// Per-weapon time-varying crate scale using the eased highlight breath:
/// non-highlighted slots stay at exactly `1.0`; highlighted slots return
/// `loot_highlight_scale(true) * (1.0 + loot_highlight_pulse_for_eased(weapon_id, t))`.
/// Non-finite `t` yields the static `loot_highlight_scale(true)`. Pure.
pub fn loot_highlight_scale_for_eased(weapon_id: &str, highlighted: bool, t: f32) -> f32 {
    if !highlighted {
        return 1.0;
    }
    loot_highlight_scale(true) * (1.0 + loot_highlight_pulse_for_eased(weapon_id, t))
}

/// Per-weapon time-varying marker-beam scale using the eased highlight
/// breath: non-highlighted slots stay at exactly `Vec3::ONE`; highlighted
/// slots return
/// `loot_highlight_beam_scale(true) * (1.0 + loot_highlight_pulse_for_eased(weapon_id, t))`.
/// Non-finite `t` yields the static `loot_highlight_beam_scale(true)`. Pure.
pub fn loot_highlight_beam_scale_for_eased(weapon_id: &str, highlighted: bool, t: f32) -> Vec3 {
    if !highlighted {
        return Vec3::ONE;
    }
    loot_highlight_beam_scale(true) * (1.0 + loot_highlight_pulse_for_eased(weapon_id, t))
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

    let beam_mesh = meshes.add(Cuboid::new(
        LOOT_BEAM_WIDTH_M,
        LOOT_BEAM_HEIGHT_M,
        LOOT_BEAM_WIDTH_M,
    ));
    let beam_mats: Vec<Handle<StandardMaterial>> = LOOT_FINISH_IDS
        .iter()
        .map(|id| {
            let b = weapon_finish(id).barrel;
            materials.add(StandardMaterial {
                base_color: Color::srgb(b[0] * 0.9, b[1] * 0.9, b[2] * 0.9),
                emissive: Color::srgb(b[0] * 1.8, b[1] * 1.8, b[2] * 1.8).into(),
                alpha_mode: bevy::material::AlphaMode::Add,
                unlit: true,
                // Fog would wash out distant beacons; keep them readable
                // across the map so loot locations can be seen from afar.
                fog_enabled: false,
                ..default()
            })
        })
        .collect();
    for i in 0..LOOT_VISUAL_SLOTS {
        commands.spawn((
            Mesh3d(beam_mesh.clone()),
            MeshMaterial3d(beam_mats[0].clone()),
            Transform::from_xyz(0.0, -100.0, 0.0),
            Visibility::Hidden,
            LootBeam,
            NotShadowCaster,
            NotShadowReceiver,
            Name::new(format!("LootBeam{i}")),
        ));
    }
    assets.mesh = Some(mesh);
    assets.materials = mats;
    assets.beam_mesh = Some(beam_mesh);
    assets.beam_materials = beam_mats;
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
        (With<LootVisual>, Without<LootBeam>),
    >,
    mut beams: Query<
        (
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (With<LootBeam>, Without<LootVisual>),
    >,
) {
    if assets.materials.is_empty() || assets.beam_materials.is_empty() {
        return; // Startup has not run yet (bare test apps).
    }
    let t = time.elapsed_secs();
    let items: &[LootItem] = local
        .as_deref()
        .map(|l| l.loot_items.as_slice())
        .unwrap_or(&[]);
    // Highlight the nearest crate inside pickup range. The distance is
    // `local.state.pos.distance(loot_world_pos(item.pos_cm))` against
    // `LOOT_PICKUP_RANGE_M` — exactly the rule the pickup prompt in game.rs
    // uses — so the scaled crate is the one `[E]` would pick up. The iterator
    // form allocates nothing; slot index == item index because the pool is
    // filled in item order.
    let nearest = local.as_deref().and_then(|l| {
        nearest_in_range(
            l.loot_items
                .iter()
                .enumerate()
                .map(|(i, item)| (i, l.state.pos.distance(loot_world_pos(item.pos_cm)))),
            LOOT_PICKUP_RANGE_M,
        )
    });
    // Both pools are spawned in the same slot order at Startup and never
    // change archetypes, so the i-th crate entity always pairs with the
    // i-th beam entity in a deterministic iteration order.
    let paired = crates.iter_mut().zip(beams.iter_mut());
    for (i, ((mut tf, mut vis, mut mat), (mut btf, mut bvis, mut bmat))) in paired.enumerate() {
        if let Some(item) = items.get(i) {
            let phase = i as f32 * 0.9;
            let anchor = loot_world_pos(item.pos_cm);
            let highlighted = nearest == Some(i);
            // The highlighted slot's crate, lift and beam breathe together at
            // the weapon's own highlight tempo and depth through the
            // smoothstep-eased highlight helpers (zero slope at crest/trough,
            // faster shoulders); all other slots get exactly zero lift and
            // unit highlight scales.
            let lift = loot_highlight_lift_for_eased(&item.weapon_id, highlighted, t);
            // Crate hover bob: smoothstep-eased per-weapon vertical bob so the
            // crate eases to a soft stop at the crest/trough and sweeps faster
            // through the middle (legacy raw `loot_bob_for` stays unchanged).
            tf.translation = anchor
                + Vec3::Y * (LOOT_HOVER_Y + loot_bob_for_eased(t, phase, &item.weapon_id) + lift);
            // Hover wobble amplitude scales per weapon: heavy crates rock
            // calmer while the SMG tips livelier (rifle stays on baseline).
            // The highlighted nearest-in-range crate rocks 35% livelier on
            // top of that per-weapon scale; all other slots stay at 1.0x.
            // Tilt uses the smoothstep-eased two-axis wobble so each axis
            // eases to a soft stop at its extremes and sweeps faster through
            // the shoulders (legacy raw `loot_wobble_for` stays unchanged),
            // while the Y spin stays constant-rate via `loot_spin_y_for`.
            let wobble_scale = loot_highlight_wobble_scale(highlighted);
            let (tilt_x, tilt_z) = loot_wobble_for_eased(t, phase, &item.weapon_id);
            let tilt_x = tilt_x * wobble_scale;
            let tilt_z = tilt_z * wobble_scale;
            tf.rotation = Quat::from_rotation_y(loot_spin_y_for(t, phase, &item.weapon_id))
                * Quat::from_rotation_x(tilt_x)
                * Quat::from_rotation_z(tilt_z);
            tf.scale = Vec3::splat(loot_highlight_scale_for_eased(
                &item.weapon_id,
                highlighted,
                t,
            ));
            *vis = Visibility::Inherited;
            // Each beacon sits at its steady centre plus the highlight lift
            // (shared with the crate) and a gentle per-weapon vertical float
            // layered on top so neighbouring beacons drift out of phase. The
            // float uses the smoothstep-eased beacon curve so each beacon
            // eases to a soft stop at the top/bottom of its drift and sweeps
            // faster through the middle (legacy raw `loot_beam_float_for`
            // stays unchanged).
            btf.translation = Vec3::new(
                anchor.x,
                loot_beam_center_y_for(anchor.y, &item.weapon_id)
                    + lift
                    + loot_beam_float_for_eased(t, phase, &item.weapon_id),
                anchor.z,
            );
            btf.rotation = Quat::IDENTITY;
            // The gentle per-slot shimmer layers uniformly on top of the
            // per-weapon base beacon scale and the eased highlighted-slot
            // breathing (`loot_highlight_beam_scale_for_eased` composed with
            // `loot_beam_weapon_scale`, matching legacy `loot_beam_scale_for`
            // semantics apart from the eased breath), with each weapon class's
            // own shimmer tempo via `loot_beam_shimmer_for` (heavy beacons
            // slower, SMG quicker).
            btf.scale = loot_highlight_beam_scale_for_eased(&item.weapon_id, highlighted, t)
                * loot_beam_weapon_scale(&item.weapon_id)
                * Vec3::splat(loot_beam_shimmer_for(&item.weapon_id, t, phase));
            *bvis = Visibility::Inherited;
            let idx = loot_material_index(&item.weapon_id);
            if let Some(handle) = assets.materials.get(idx)
                && mat.0 != *handle
            {
                mat.0 = handle.clone();
            }
            if let Some(handle) = assets.beam_materials.get(idx)
                && bmat.0 != *handle
            {
                bmat.0 = handle.clone();
            }
        } else {
            *vis = Visibility::Hidden;
            *bvis = Visibility::Hidden;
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
    fn loot_bob_weapon_scale_biases_heavy_and_smg() {
        let sniper = loot_bob_weapon_scale("sniper");
        let lmg = loot_bob_weapon_scale("lmg");
        let shotgun = loot_bob_weapon_scale("shotgun");
        let smg = loot_bob_weapon_scale("smg");
        let rifle = loot_bob_weapon_scale("rifle");
        let empty = loot_bob_weapon_scale("");
        let unknown = loot_bob_weapon_scale("railgun");
        assert_eq!(sniper, 1.25);
        assert_eq!(lmg, 1.15);
        assert_eq!(shotgun, 1.1);
        assert_eq!(smg, 0.85);
        assert_eq!(rifle, 1.0);
        assert_eq!(empty, 1.0);
        assert_eq!(unknown, 1.0);
        // Heavy weapons bob higher than the rifle baseline, SMG lower.
        assert!(sniper > lmg);
        assert!(lmg > shotgun);
        assert!(shotgun > rifle);
        assert!(rifle > smg);
        // Finite and bounded for every weapon id and the whole catalog.
        let lo = 0.8_f32;
        let hi = 1.3_f32;
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"] {
            let s = loot_bob_weapon_scale(id);
            assert!(s.is_finite(), "{id} scale {s} not finite");
            assert!(s > 0.0, "{id} scale {s} not positive");
            assert!((lo..=hi).contains(&s), "{id} scale {s} out of [{lo}, {hi}]");
            assert_eq!(s, loot_bob_weapon_scale(id), "{id} not deterministic");
        }
        for w in crate::game::weapon_catalog() {
            let s = loot_bob_weapon_scale(&w.id);
            assert!(s.is_finite(), "{} scale {s} not finite", w.id);
            assert!(
                (lo..=hi).contains(&s),
                "{} scale {s} out of [{lo}, {hi}]",
                w.id
            );
        }
    }

    #[test]
    fn loot_bob_for_scales_rest_bob_by_weapon() {
        let phase = 0.7_f32;
        let period = std::f32::consts::TAU / LOOT_BOB_RATE;
        let crest_t = std::f32::consts::FRAC_PI_2 / LOOT_BOB_RATE;
        let ids = ["sniper", "lmg", "shotgun", "smg", "rifle"];
        for id in ids {
            let scale = loot_bob_weapon_scale(id);
            let bound = LOOT_BOB_AMP_M * scale + 1e-5;
            for i in 0..50 {
                let t = i as f32 * 0.13;
                let base = loot_bob(t, phase);
                let got = loot_bob_for(t, phase, id);
                let expected = base * scale;
                assert!(got.is_finite(), "{id} bob {got} not finite at t={t}");
                assert!(
                    (got - expected).abs() < 1e-6,
                    "{id} bob {got} != base*scale {expected} at t={t}"
                );
                assert!(
                    got.abs() <= bound,
                    "{id} bob {got} exceeds amplitude {bound} at t={t}"
                );
                assert_eq!(got, loot_bob_for(t, phase, id), "{id} not deterministic");
                if id == "rifle" {
                    assert_eq!(
                        got.to_bits(),
                        base.to_bits(),
                        "rifle bob must match unscaled loot_bob exactly at t={t}"
                    );
                }
            }
            // At the sine crest the scale sets the peak amplitude.
            let crest = loot_bob_for(crest_t, 0.0, id);
            let expected_crest = LOOT_BOB_AMP_M * scale;
            assert!(
                (crest - expected_crest).abs() < 1e-5,
                "{id} crest {crest} != {expected_crest}"
            );
            // Non-finite time or phase rests at zero for every weapon.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(loot_bob_for(bad, 0.0, id), 0.0, "{id} bad t={bad}");
                assert_eq!(loot_bob_for(1.0, bad, id), 0.0, "{id} bad phase={bad}");
            }
            // Periodic in t with the base bob period.
            for t in [0.0, 0.4, 1.3, 7.7] {
                let a = loot_bob_for(t, phase, id);
                let b = loot_bob_for(t + period, phase, id);
                assert!(
                    (a - b).abs() < 1e-4,
                    "{id} not periodic at t={t}: {a} vs {b}"
                );
            }
        }
    }

    #[test]
    fn loot_bob_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let amp = LOOT_BOB_AMP_M;
        let rate = LOOT_BOB_RATE;
        let ids = ["rifle", "sniper", "lmg", "shotgun", "smg", "", "railgun"];
        for phase in [0.0_f32, 0.9] {
            let t_at = |angle: f32| (angle - phase) / rate;
            let t_crest = t_at(FRAC_PI_2);
            let t_trough = t_at(3.0 * FRAC_PI_2);
            let t_zero = t_at(0.0);
            let t_half = t_at(PI);

            // Legacy raw helper stays a plain sine at the harmonic peaks.
            assert!(
                (loot_bob(t_crest, phase) - amp).abs() < 1e-5,
                "phase={phase}: legacy crest {} != {amp}",
                loot_bob(t_crest, phase)
            );
            assert!(
                (loot_bob(t_trough, phase) + amp).abs() < 1e-5,
                "phase={phase}: legacy trough {} != -{amp}",
                loot_bob(t_trough, phase)
            );

            // Eased curve matches the legacy raw bob at crest, trough and
            // both zero crossings of the harmonic.
            for (t, want, label) in [
                (t_crest, amp, "crest"),
                (t_trough, -amp, "trough"),
                (t_zero, 0.0, "zero"),
                (t_half, 0.0, "half"),
            ] {
                let eased = loot_bob_eased(t, phase);
                let legacy = loot_bob(t, phase);
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "phase={phase} {label}: eased {eased} != legacy {legacy}"
                );
                assert!(
                    (eased - want).abs() < 1e-5,
                    "phase={phase} {label}: eased {eased} != {want}"
                );
            }

            // Shoulders: faster sweep through the middle makes the upper
            // shoulder more positive and the lower shoulder more negative
            // than the raw sine while staying inside the amplitude bound.
            let raw_upper = loot_bob(t_at(FRAC_PI_4), phase);
            let eased_upper = loot_bob_eased(t_at(FRAC_PI_4), phase);
            assert!(
                eased_upper > raw_upper && eased_upper <= amp + 1e-5,
                "phase={phase}: eased upper {eased_upper} not in ({raw_upper}, {amp}]"
            );
            let raw_lower = loot_bob(t_at(-FRAC_PI_4), phase);
            let eased_lower = loot_bob_eased(t_at(-FRAC_PI_4), phase);
            assert!(
                eased_lower < raw_lower && eased_lower >= -amp - 1e-5,
                "phase={phase}: eased lower {eased_lower} not in [-{amp}, {raw_lower})"
            );

            // Non-finite time or phase rests exactly at zero.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(loot_bob_eased(bad, phase), 0.0, "phase={phase} bad t={bad}");
                assert_eq!(
                    loot_bob_eased(1.0, bad),
                    0.0,
                    "phase={phase} bad phase={bad}"
                );
                assert_eq!(
                    loot_bob_eased(bad, bad),
                    0.0,
                    "phase={phase} bad both={bad}"
                );
            }

            // Bounded, finite, deterministic sweep over t in 0..=100.
            for step in 0..=400 {
                let t = step as f32 * 0.25;
                let b = loot_bob_eased(t, phase);
                assert!(b.is_finite(), "phase={phase} t={t}: {b} not finite");
                assert!(
                    b.abs() <= amp + 1e-5,
                    "phase={phase} t={t}: bob {b} exceeds {amp}"
                );
                assert_eq!(
                    b,
                    loot_bob_eased(t, phase),
                    "phase={phase} t={t}: not deterministic"
                );
            }

            // Per-weapon composition and legacy parity at peaks/crossings.
            for id in ids {
                let scale = loot_bob_weapon_scale(id);
                for t in [t_zero, t_crest, t_trough, t_half, 0.37_f32, 7.3] {
                    let base = loot_bob_eased(t, phase);
                    let got = loot_bob_for_eased(t, phase, id);
                    assert!(
                        (got - base * scale).abs() < 1e-6,
                        "{id} phase={phase} t={t}: {got} != base*scale {}",
                        base * scale
                    );
                    assert_eq!(
                        got,
                        loot_bob_for_eased(t, phase, id),
                        "{id} phase={phase} t={t}: not deterministic"
                    );
                    if matches!(id, "rifle" | "" | "railgun") {
                        assert_eq!(
                            got, base,
                            "{id} phase={phase} t={t}: baseline must equal eased base"
                        );
                    }
                }
                for t in [t_zero, t_crest, t_trough, t_half] {
                    let eased = loot_bob_for_eased(t, phase, id);
                    let legacy = loot_bob_for(t, phase, id);
                    assert!(
                        (eased - legacy).abs() < 1e-6,
                        "{id} phase={phase} t={t}: eased {eased} != legacy {legacy}"
                    );
                }
                for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                    assert_eq!(
                        loot_bob_for_eased(bad, phase, id),
                        0.0,
                        "{id}: non-finite t={bad}"
                    );
                    assert_eq!(
                        loot_bob_for_eased(1.0, bad, id),
                        0.0,
                        "{id}: non-finite phase={bad}"
                    );
                }
            }
        }
    }

    #[test]
    fn loot_spin_weapon_scale_biases_light_and_heavy() {
        let sniper = loot_spin_weapon_scale("sniper");
        let lmg = loot_spin_weapon_scale("lmg");
        let shotgun = loot_spin_weapon_scale("shotgun");
        let smg = loot_spin_weapon_scale("smg");
        let rifle = loot_spin_weapon_scale("rifle");
        let empty = loot_spin_weapon_scale("");
        let unknown = loot_spin_weapon_scale("railgun");
        assert_eq!(sniper, 0.8);
        assert_eq!(lmg, 0.9);
        assert_eq!(shotgun, 0.95);
        assert_eq!(smg, 1.25);
        assert_eq!(rifle, 1.0);
        assert_eq!(empty, 1.0);
        assert_eq!(unknown, 1.0);
        // Light, fast SMG outpaces rifle, which outpaces the heavier classes.
        assert!(smg > rifle);
        assert!(rifle > shotgun);
        assert!(shotgun > lmg);
        assert!(lmg > sniper);
        // Finite and bounded for every weapon id and the whole catalog.
        let lo = 0.75_f32;
        let hi = 1.3_f32;
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"] {
            let s = loot_spin_weapon_scale(id);
            assert!(s.is_finite(), "{id} scale {s} not finite");
            assert!(s > 0.0, "{id} scale {s} not positive");
            assert!((lo..=hi).contains(&s), "{id} scale {s} out of [{lo}, {hi}]");
            assert_eq!(s, loot_spin_weapon_scale(id), "{id} not deterministic");
        }
        for w in crate::game::weapon_catalog() {
            let s = loot_spin_weapon_scale(&w.id);
            assert!(s.is_finite(), "{} scale {s} not finite", w.id);
            assert!(
                (lo..=hi).contains(&s),
                "{} scale {s} out of [{lo}, {hi}]",
                w.id
            );
        }
    }

    #[test]
    fn loot_spin_y_for_scales_rate_by_weapon() {
        let phase = 0.7_f32;
        let ids = ["sniper", "lmg", "shotgun", "smg", "rifle"];
        for id in ids {
            let scale = loot_spin_weapon_scale(id);
            // At t = 0 only the slot phase remains.
            let at_zero = loot_spin_y_for(0.0, phase, id);
            assert!(
                (at_zero - phase).abs() < 1e-6,
                "{id} at t=0: {at_zero} != phase {phase}"
            );
            // Per-second delta equals the weapon-scaled spin rate.
            let expected_rate = LOOT_SPIN_RATE * scale;
            for t in [0.0_f32, 0.5, 2.3] {
                let y0 = loot_spin_y_for(t, phase, id);
                let y1 = loot_spin_y_for(t + 1.0, phase, id);
                let delta = y1 - y0;
                assert!(
                    (delta - expected_rate).abs() < 1e-4,
                    "{id} delta {delta} != rate {expected_rate} at t={t}"
                );
                let expected = t * LOOT_SPIN_RATE * scale + phase;
                assert!(
                    (y0 - expected).abs() < 1e-5,
                    "{id} angle {y0} != {expected} at t={t}"
                );
            }
            // One full turn period adds exactly TAU.
            let period = std::f32::consts::TAU / expected_rate;
            let y0 = loot_spin_y_for(0.4, phase, id);
            let y1 = loot_spin_y_for(0.4 + period, phase, id);
            assert!(
                (y1 - y0 - std::f32::consts::TAU).abs() < 1e-4,
                "{id} period {period}: not a full turn"
            );
            // Rifle matches the unscaled base spin exactly.
            if id == "rifle" {
                for t in [0.0_f32, 0.13, 0.5, 2.3, 7.7] {
                    assert_eq!(
                        loot_spin_y_for(t, phase, id),
                        loot_spin_y(t, phase),
                        "rifle spin must match loot_spin_y exactly at t={t}"
                    );
                }
            }
            // Non-finite time or phase returns 0.0 for every weapon.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(loot_spin_y_for(bad, phase, id), 0.0, "{id} bad t={bad}");
                assert_eq!(loot_spin_y_for(1.0, bad, id), 0.0, "{id} bad phase={bad}");
            }
            // Finite, deterministic sweep.
            for i in 0..50 {
                let t = i as f32 * 0.13;
                let y = loot_spin_y_for(t, phase, id);
                assert!(y.is_finite(), "{id} angle {y} not finite at t={t}");
                assert_eq!(y, loot_spin_y_for(t, phase, id), "{id} not deterministic");
            }
        }
        // At a fixed positive time the spin angle grows with the scale:
        // smg (fastest) > rifle > sniper (slowest).
        let t = 1.0_f32;
        let smg = loot_spin_y_for(t, phase, "smg");
        let rifle = loot_spin_y_for(t, phase, "rifle");
        let sniper = loot_spin_y_for(t, phase, "sniper");
        assert!(smg > rifle, "smg {smg} should lead rifle {rifle}");
        assert!(rifle > sniper, "rifle {rifle} should lead sniper {sniper}");
    }

    #[test]
    fn loot_bob_weapon_scale_keeps_crate_clear_of_floor_and_beam() {
        let mut max_scale = 0.0_f32;
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle"] {
            max_scale = max_scale.max(loot_bob_weapon_scale(id));
        }
        assert!(max_scale <= 1.3, "max bob scale {max_scale} exceeds 1.3");
        let hover = LOOT_HOVER_Y;
        let half_y = LOOT_CRATE_HALF.y;
        let peak_bob = LOOT_BOB_AMP_M * max_scale;
        // Floor clearance at the bob trough (crate bottom above anchor).
        let trough_bottom = hover - peak_bob - half_y;
        assert!(
            hover - peak_bob > half_y,
            "trough crate bottom {trough_bottom} must stay above the anchor"
        );
        assert!(hover - peak_bob > 0.0);
        // Beam bottom clears the crate top at the bob crest for the largest
        // weapon scale: 0.52 > 0.30 + 0.08 + 0.075 = 0.455.
        let beam_bottom = hover + LOOT_BEAM_BASE_ABOVE_HOVER_M;
        let crest_top = hover + half_y + peak_bob;
        assert!(
            beam_bottom > crest_top,
            "beam bottom {beam_bottom} must clear crest crate top {crest_top}"
        );
        assert!((beam_bottom - 0.52).abs() < 1e-5);
        assert!((crest_top - 0.455).abs() < 1e-5);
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

    #[test]
    fn loot_beam_center_y_places_beam_above_anchor() {
        let expected = 1.5 + LOOT_HOVER_Y + LOOT_BEAM_BASE_ABOVE_HOVER_M + LOOT_BEAM_HEIGHT_M * 0.5;
        assert!((loot_beam_center_y(1.5) - expected).abs() < 1e-5);
        // Non-finite anchor falls back to the offset-only value.
        let offset_only = LOOT_HOVER_Y + LOOT_BEAM_BASE_ABOVE_HOVER_M + LOOT_BEAM_HEIGHT_M * 0.5;
        assert!((loot_beam_center_y(f32::NAN) - offset_only).abs() < 1e-5);
        assert!((loot_beam_center_y(f32::INFINITY) - offset_only).abs() < 1e-5);
        assert!((loot_beam_center_y(f32::NEG_INFINITY) - offset_only).abs() < 1e-5);
        // Deterministic and finite.
        assert_eq!(loot_beam_center_y(2.25), loot_beam_center_y(2.25));
        assert!(loot_beam_center_y(1.5).is_finite());
        assert!(loot_beam_center_y(-3.0).is_finite());
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time geometry bounds is the test's intent
    fn loot_beam_geometry_clears_crate_and_is_a_thin_tall_pillar() {
        let beam_bottom = LOOT_HOVER_Y + LOOT_BEAM_BASE_ABOVE_HOVER_M;
        let crate_top_at_rest = LOOT_HOVER_Y + LOOT_CRATE_HALF.y;
        assert!(
            beam_bottom > crate_top_at_rest,
            "beam bottom {beam_bottom} must sit above crate top {crate_top_at_rest}"
        );
        // Also clears the crate at the top of its bob.
        assert!(beam_bottom > crate_top_at_rest + LOOT_BOB_AMP_M);
        assert!(LOOT_BEAM_HEIGHT_M > 1.0);
        assert!(LOOT_BEAM_WIDTH_M > 0.0);
        assert!(LOOT_BEAM_WIDTH_M < LOOT_CRATE_HALF.x * 0.5);
        assert!(LOOT_BEAM_WIDTH_M < LOOT_CRATE_HALF.z * 0.5);
        assert_eq!(LOOT_FINISH_IDS.len(), 5);
    }

    #[test]
    fn nearest_in_range_empty_and_all_beyond_return_none() {
        assert_eq!(nearest_in_range([].into_iter(), 3.0), None);
        assert_eq!(
            nearest_in_range([(0, 3.01), (1, 9.0), (2, 100.0)].into_iter(), 3.0),
            None
        );
    }

    #[test]
    fn nearest_in_range_picks_minimum_of_unsorted_entries() {
        assert_eq!(
            nearest_in_range([(0, 2.5), (1, 0.4), (2, 1.9)].into_iter(), 3.0),
            Some(1)
        );
    }

    #[test]
    fn nearest_in_range_tie_keeps_first_encountered() {
        assert_eq!(
            nearest_in_range([(0, 1.0), (1, 1.0)].into_iter(), 3.0),
            Some(0)
        );
        assert_eq!(
            nearest_in_range([(7, 1.0), (2, 1.0), (4, 0.5)].into_iter(), 3.0),
            Some(4)
        );
    }

    #[test]
    fn nearest_in_range_includes_exact_boundary_and_single_entry() {
        assert_eq!(nearest_in_range([(3, 3.0)].into_iter(), 3.0), Some(3));
        assert_eq!(nearest_in_range([(5, 1.25)].into_iter(), 3.0), Some(5));
        assert_eq!(
            nearest_in_range([(5, 2.99), (6, 3.0)].into_iter(), 3.0),
            Some(5)
        );
    }

    #[test]
    fn nearest_in_range_ignores_non_finite_distances() {
        assert_eq!(
            nearest_in_range(
                [(0, f32::NAN), (1, f32::INFINITY), (2, 0.5)].into_iter(),
                3.0
            ),
            Some(2)
        );
        assert_eq!(
            nearest_in_range(
                [(0, f32::NAN), (1, f32::NEG_INFINITY), (2, f32::INFINITY)].into_iter(),
                3.0
            ),
            None
        );
    }

    #[test]
    fn nearest_in_range_invalid_range_returns_none() {
        let entries = [(0, 0.0), (1, 0.5)];
        assert_eq!(nearest_in_range(entries.into_iter(), 0.0), None);
        assert_eq!(nearest_in_range(entries.into_iter(), -1.0), None);
        assert_eq!(nearest_in_range(entries.into_iter(), f32::NAN), None);
        assert_eq!(nearest_in_range(entries.into_iter(), f32::INFINITY), None);
        assert_eq!(
            nearest_in_range(entries.into_iter(), f32::NEG_INFINITY),
            None
        );
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time highlight scale bounds is the test's intent
    fn loot_highlight_scale_boosts_only_the_highlighted_crate() {
        assert_eq!(loot_highlight_scale(true), LOOT_HIGHLIGHT_SCALE);
        assert_eq!(loot_highlight_scale(false), 1.0);
        assert!(LOOT_HIGHLIGHT_SCALE.is_finite());
        assert!(LOOT_HIGHLIGHT_SCALE > 1.0);
        assert!(LOOT_HIGHLIGHT_SCALE <= 1.5);
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time beam scale bounds is the test's intent
    fn loot_highlight_beam_scale_boosts_only_the_highlighted_beam() {
        let normal = loot_highlight_beam_scale(false);
        let boosted = loot_highlight_beam_scale(true);
        assert_eq!(normal, Vec3::ONE);
        assert_eq!(boosted, LOOT_HIGHLIGHT_BEAM_SCALE);
        for c in [boosted.x, boosted.y, boosted.z] {
            assert!(c.is_finite());
        }
        assert_eq!(boosted.x, boosted.z);
        assert!(boosted.x > 1.0);
        assert!(boosted.y >= 1.0);
        assert!(boosted.y <= 1.2);
        assert!(boosted.x > normal.x);
        assert!(boosted.z > normal.z);
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time pulse bounds is the test's intent
    fn loot_highlight_pulse_is_bounded_periodic_and_safe() {
        assert_eq!(loot_highlight_pulse(0.0), 0.0);
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let p = loot_highlight_pulse(t);
            assert!(p.is_finite(), "pulse {p} at t={t} not finite");
            assert!(
                p.abs() <= LOOT_HIGHLIGHT_PULSE_AMP + 1e-5,
                "pulse {p} out of range at t={t}"
            );
        }
        // One full period returns to the same pulse (within float tolerance).
        let period = std::f32::consts::TAU / LOOT_HIGHLIGHT_PULSE_RATE;
        let a = loot_highlight_pulse(0.4);
        let b = loot_highlight_pulse(0.4 + period);
        assert!((a - b).abs() < 1e-4);
        // Peak amplitude is actually reachable (not a constant zero).
        let peak = loot_highlight_pulse(std::f32::consts::FRAC_PI_2 / LOOT_HIGHLIGHT_PULSE_RATE);
        assert!((peak - LOOT_HIGHLIGHT_PULSE_AMP).abs() < 1e-5);
        // Non-finite inputs yield no pulse.
        assert_eq!(loot_highlight_pulse(f32::NAN), 0.0);
        assert_eq!(loot_highlight_pulse(f32::INFINITY), 0.0);
        assert_eq!(loot_highlight_pulse(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time pulse amplitude is the test's intent
    fn loot_highlight_pulse_scales_only_highlighted_slot() {
        let peak_t = std::f32::consts::FRAC_PI_2 / LOOT_HIGHLIGHT_PULSE_RATE;
        let min_mult = 1.0 - LOOT_HIGHLIGHT_PULSE_AMP;
        let max_mult = 1.0 + LOOT_HIGHLIGHT_PULSE_AMP;
        let beam_min = LOOT_HIGHLIGHT_BEAM_SCALE * min_mult;
        let beam_max = LOOT_HIGHLIGHT_BEAM_SCALE * max_mult;
        for t in [0.0, 0.2, 0.7, 1.3, 2.6] {
            assert_eq!(loot_highlight_scale_at(false, t), 1.0);
            assert_eq!(loot_highlight_beam_scale_at(false, t), Vec3::ONE);
            let s = loot_highlight_scale_at(true, t);
            assert!(s.is_finite() && s > 0.0, "scale {s} invalid at t={t}");
            assert!(
                s >= LOOT_HIGHLIGHT_SCALE * min_mult - 1e-4
                    && s <= LOOT_HIGHLIGHT_SCALE * max_mult + 1e-4,
                "scale {s} out of bounds at t={t}"
            );
            let b = loot_highlight_beam_scale_at(true, t);
            for (c, lo, hi) in [
                (b.x, beam_min.x, beam_max.x),
                (b.y, beam_min.y, beam_max.y),
                (b.z, beam_min.z, beam_max.z),
            ] {
                assert!(c.is_finite(), "beam component {c} not finite at t={t}");
                assert!(
                    c >= lo - 1e-4 && c <= hi + 1e-4,
                    "beam component {c} out of [{lo}, {hi}] at t={t}"
                );
            }
        }
        // At the pulse peak both highlighted scales equal base * 1.08.
        let peak_scale = loot_highlight_scale_at(true, peak_t);
        assert!((peak_scale - LOOT_HIGHLIGHT_SCALE * max_mult).abs() < 1e-4);
        let peak_beam = loot_highlight_beam_scale_at(true, peak_t);
        let expected_beam = LOOT_HIGHLIGHT_BEAM_SCALE * max_mult;
        assert!((peak_beam - expected_beam).length() < 1e-4);
        // Non-finite time drops the pulse but keeps the static highlight base.
        assert_eq!(
            loot_highlight_scale_at(true, f32::NAN),
            loot_highlight_scale(true)
        );
        assert_eq!(
            loot_highlight_beam_scale_at(true, f32::NAN),
            loot_highlight_beam_scale(true)
        );
        assert_eq!(loot_highlight_scale_at(false, f32::NAN), 1.0);
        assert_eq!(loot_highlight_beam_scale_at(false, f32::NAN), Vec3::ONE);
        assert_eq!(loot_highlight_scale_at(false, f32::INFINITY), 1.0);
        assert_eq!(
            loot_highlight_beam_scale_at(false, f32::INFINITY),
            Vec3::ONE
        );
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time lift bounds is the test's intent
    fn loot_highlight_lift_rises_only_for_highlighted_slot() {
        let pi = std::f32::consts::PI;
        let period = std::f32::consts::TAU / LOOT_HIGHLIGHT_PULSE_RATE;
        let crest = 0.5 * pi / LOOT_HIGHLIGHT_PULSE_RATE;
        let trough = 1.5 * pi / LOOT_HIGHLIGHT_PULSE_RATE;
        assert!(LOOT_HIGHLIGHT_LIFT_M > 0.0);
        assert!(LOOT_HIGHLIGHT_LIFT_M.is_finite());
        assert!(LOOT_HIGHLIGHT_LIFT_M <= 0.1);

        // Non-highlighted slots never lift, exactly, for any time input.
        assert_eq!(loot_highlight_lift(false, 0.0), 0.0);
        for t in [0.0, 0.7, 100.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                loot_highlight_lift(false, t),
                0.0,
                "non-highlighted lift must be exactly 0.0 at t={t}"
            );
        }

        // Highlighted slot: static mid-point at t = 0.0, crest and trough
        // reach 2*LIFT and 0.0 respectively.
        assert!((loot_highlight_lift(true, 0.0) - LOOT_HIGHLIGHT_LIFT_M).abs() < 1e-6);
        assert!(
            (loot_highlight_lift(true, crest) - 2.0 * LOOT_HIGHLIGHT_LIFT_M).abs() < 1e-5,
            "crest lift {} != {}",
            loot_highlight_lift(true, crest),
            2.0 * LOOT_HIGHLIGHT_LIFT_M
        );
        assert!(
            loot_highlight_lift(true, trough).abs() < 1e-5,
            "trough lift {} != 0.0",
            loot_highlight_lift(true, trough)
        );

        // Non-finite time drops the pulse and yields the static lift.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                (loot_highlight_lift(true, bad) - LOOT_HIGHLIGHT_LIFT_M).abs() < 1e-5,
                "non-finite t={bad} lift {} != {}",
                loot_highlight_lift(true, bad),
                LOOT_HIGHLIGHT_LIFT_M
            );
        }

        // Periodic with the highlight pulse period.
        for t in [0.0, 0.4, 1.3, 7.7] {
            let a = loot_highlight_lift(true, t);
            let b = loot_highlight_lift(true, t + period);
            assert!(
                (a - b).abs() < 1e-4,
                "lift not periodic at t={t}: {a} vs {b}"
            );
        }

        // Sweep: always finite, non-negative, bounded, deterministic.
        let max_lift = 2.0 * LOOT_HIGHLIGHT_LIFT_M;
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let lift = loot_highlight_lift(true, t);
            assert!(lift.is_finite(), "lift {lift} not finite at t={t}");
            assert!(
                lift >= 0.0 && lift <= max_lift + 1e-5,
                "lift {lift} out of [0, {max_lift}] at t={t}"
            );
            assert_eq!(lift, loot_highlight_lift(true, t), "lift not deterministic");
        }
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time pulse/lift bounds is the test's intent
    fn loot_highlight_lift_syncs_with_scale_pulse() {
        let pi = std::f32::consts::PI;
        let period = std::f32::consts::TAU / LOOT_HIGHLIGHT_PULSE_RATE;
        let crest = 0.5 * pi / LOOT_HIGHLIGHT_PULSE_RATE;
        let trough = 1.5 * pi / LOOT_HIGHLIGHT_PULSE_RATE;

        // At the sine crest the scale pulse and lift peak together.
        let scale_crest = loot_highlight_scale_at(true, crest);
        let expected_scale_crest = LOOT_HIGHLIGHT_SCALE * (1.0 + LOOT_HIGHLIGHT_PULSE_AMP);
        assert!(
            (scale_crest - expected_scale_crest).abs() < 1e-5,
            "crest scale {scale_crest} != {expected_scale_crest}"
        );
        let lift_crest = loot_highlight_lift(true, crest);
        assert!(
            (lift_crest - 2.0 * LOOT_HIGHLIGHT_LIFT_M).abs() < 1e-5,
            "crest lift {lift_crest} != {}",
            2.0 * LOOT_HIGHLIGHT_LIFT_M
        );

        // At the trough both are at their minimums.
        let scale_trough = loot_highlight_scale_at(true, trough);
        let expected_scale_trough = LOOT_HIGHLIGHT_SCALE * (1.0 - LOOT_HIGHLIGHT_PULSE_AMP);
        assert!(
            (scale_trough - expected_scale_trough).abs() < 1e-5,
            "trough scale {scale_trough} != {expected_scale_trough}"
        );
        let lift_trough = loot_highlight_lift(true, trough);
        assert!(lift_trough.abs() < 1e-5, "trough lift {lift_trough} != 0.0");

        // Both share the same period.
        for t in [0.0, 0.4, 1.3, 7.7] {
            let s0 = loot_highlight_scale_at(true, t);
            let s1 = loot_highlight_scale_at(true, t + period);
            let l0 = loot_highlight_lift(true, t);
            let l1 = loot_highlight_lift(true, t + period);
            assert!((s0 - s1).abs() < 1e-4, "scale not periodic at t={t}");
            assert!((l0 - l1).abs() < 1e-4, "lift not periodic at t={t}");
        }

        // Non-highlighted slots stay at scale 1.0 and lift 0.0 in every phase.
        for t in [0.0, crest, trough, 0.4, 1.3, f32::NAN, f32::INFINITY] {
            assert_eq!(loot_highlight_scale_at(false, t), 1.0);
            assert_eq!(loot_highlight_lift(false, t), 0.0);
        }
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time wobble bounds is the test's intent
    fn loot_wobble_is_bounded_deterministic_and_safe() {
        let amp = LOOT_WOBBLE_AMP_RAD;
        let z_amp = LOOT_WOBBLE_AMP_RAD * 0.7;
        // Bounded, finite and deterministic across phases and a time sweep.
        for phase in [0.0, 0.9, 2.3, 5.1] {
            for i in 0..200 {
                let t = i as f32 * 0.037;
                let (x, z) = loot_wobble(t, phase);
                assert!(x.is_finite() && z.is_finite(), "non-finite wobble at t={t}");
                assert!(x.abs() <= amp + 1e-5, "tilt_x {x} out of range at t={t}");
                assert!(z.abs() <= z_amp + 1e-5, "tilt_z {z} out of range at t={t}");
                assert_eq!(loot_wobble(t, phase), (x, z));
            }
        }
        // Non-constant: both axes actually swing across a sweep (phase 0).
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_z, mut max_z) = (f32::INFINITY, f32::NEG_INFINITY);
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let (x, z) = loot_wobble(t, 0.0);
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_z = min_z.min(z);
            max_z = max_z.max(z);
        }
        assert!(max_x - min_x > 0.5 * amp, "tilt_x sweep too flat");
        assert!(max_z - min_z > 0.3 * amp, "tilt_z sweep too flat");
        // The X axis repeats after TAU / LOOT_WOBBLE_RATE.
        let period = std::f32::consts::TAU / LOOT_WOBBLE_RATE;
        let a = loot_wobble(0.4, 1.3);
        let b = loot_wobble(0.4 + period, 1.3);
        assert!(
            (a.0 - b.0).abs() < 1e-4,
            "tilt_x not periodic: {a:?} vs {b:?}"
        );
        // Non-finite time or phase falls back to no tilt.
        assert_eq!(loot_wobble(f32::NAN, 0.0), (0.0, 0.0));
        assert_eq!(loot_wobble(f32::INFINITY, 0.0), (0.0, 0.0));
        assert_eq!(loot_wobble(f32::NEG_INFINITY, 0.0), (0.0, 0.0));
        assert_eq!(loot_wobble(1.0, f32::NAN), (0.0, 0.0));
        assert_eq!(loot_wobble(1.0, f32::INFINITY), (0.0, 0.0));
        assert_eq!(loot_wobble(1.0, f32::NEG_INFINITY), (0.0, 0.0));
        // Exact values at the origin.
        let (x0, z0) = loot_wobble(0.0, 0.0);
        assert_eq!(x0, 0.0);
        assert!((z0 - 0.9_f32.sin() * amp * 0.7).abs() < 1e-5);
        // Phase shift actually changes the output.
        assert_ne!(loot_wobble(1.0, 0.0), loot_wobble(1.0, 0.9));
    }

    #[test]
    fn loot_wobble_quaternion_is_finite_unit_length() {
        for (t, phase) in [(0.0, 0.0), (0.4, 0.9), (1.7, 2.3), (5.2, 5.1), (12.5, 3.6)] {
            let (x, z) = loot_wobble(t, phase);
            let q = Quat::from_rotation_y(loot_spin_y(t, phase))
                * Quat::from_rotation_x(x)
                * Quat::from_rotation_z(z);
            for c in [q.x, q.y, q.z, q.w] {
                assert!(c.is_finite(), "non-finite quaternion component at t={t}");
            }
            assert!(
                (q.length() - 1.0).abs() < 1e-4,
                "quaternion length {} at t={t}",
                q.length()
            );
        }
        // Non-finite time collapses to spin 0 and zero tilt => identity.
        let t = f32::NAN;
        let (x, z) = loot_wobble(t, 0.0);
        let q = Quat::from_rotation_y(loot_spin_y(t, 0.0))
            * Quat::from_rotation_x(x)
            * Quat::from_rotation_z(z);
        assert!((q.length() - 1.0).abs() < 1e-4);
        assert!(q.is_near_identity(), "expected identity, got {q:?}");
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time scale bounds is the test's intent
    fn loot_wobble_weapon_scale_biases_heavy_and_smg() {
        let scale_min = 0.7;
        let scale_max = 1.3;
        let cases = [
            ("sniper", 0.8),
            ("lmg", 0.9),
            ("shotgun", 0.95),
            ("rifle", 1.0),
            ("smg", 1.25),
            ("", 1.0),
            ("railgun", 1.0),
        ];
        for (id, expected) in cases {
            let scale = loot_wobble_weapon_scale(id);
            assert!(
                (scale - expected).abs() < 1e-6,
                "{id}: expected {expected}, got {scale}"
            );
            assert!(scale.is_finite() && scale > 0.0, "{id}: scale {scale}");
            assert!(
                (scale_min..=scale_max).contains(&scale),
                "{id}: scale {scale} out of [{scale_min}, {scale_max}]"
            );
            assert_eq!(
                scale,
                loot_wobble_weapon_scale(id),
                "{id}: scale not deterministic"
            );
        }
        let sniper = loot_wobble_weapon_scale("sniper");
        let lmg = loot_wobble_weapon_scale("lmg");
        let shotgun = loot_wobble_weapon_scale("shotgun");
        let rifle = loot_wobble_weapon_scale("rifle");
        let smg = loot_wobble_weapon_scale("smg");
        assert!(smg > rifle);
        assert!(rifle > shotgun);
        assert!(shotgun > lmg);
        assert!(lmg > sniper);
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time wobble bounds is the test's intent
    fn loot_wobble_for_scales_tilt_by_weapon() {
        let amp = LOOT_WOBBLE_AMP_RAD;
        let z_amp = LOOT_WOBBLE_AMP_RAD * 0.7;
        let ids = ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"];
        let samples = [(0.4_f32, 1.3_f32), (1.1, 0.0), (7.7, 2.5)];
        for id in ids {
            let scale = loot_wobble_weapon_scale(id);
            for (t, phase) in samples {
                let (bx, bz) = loot_wobble(t, phase);
                let (x, z) = loot_wobble_for(t, phase, id);
                assert!(
                    (x - bx * scale).abs() < 1e-6,
                    "{id}: tilt_x {x} != {} at t={t} phase={phase}",
                    bx * scale
                );
                assert!(
                    (z - bz * scale).abs() < 1e-6,
                    "{id}: tilt_z {z} != {} at t={t} phase={phase}",
                    bz * scale
                );
                if matches!(id, "rifle" | "" | "railgun") {
                    assert!(
                        (x - bx).abs() < 1e-6 && (z - bz).abs() < 1e-6,
                        "{id}: baseline mismatch at t={t} phase={phase}"
                    );
                }
            }
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    loot_wobble_for(bad, 0.5, id),
                    (0.0, 0.0),
                    "{id}: non-finite t={bad}"
                );
                assert_eq!(
                    loot_wobble_for(0.5, bad, id),
                    (0.0, 0.0),
                    "{id}: non-finite phase={bad}"
                );
            }
        }
        // Sniper bounds: the calmest wobble never exceeds its scaled envelope.
        let sniper_scale = loot_wobble_weapon_scale("sniper");
        let sniper_x_max = amp * sniper_scale + 1e-5;
        let sniper_z_max = z_amp * sniper_scale + 1e-5;
        for i in 0..100 {
            let t = i as f32 * 0.04;
            let (x, z) = loot_wobble_for(t, 0.7, "sniper");
            assert!(x.abs() <= sniper_x_max, "sniper tilt_x {x} at t={t}");
            assert!(z.abs() <= sniper_z_max, "sniper tilt_z {z} at t={t}");
        }
        // 100-sample sweep for sniper and smg: bounded, finite, deterministic.
        for id in ["sniper", "smg"] {
            let scale = loot_wobble_weapon_scale(id);
            let x_max = amp * scale + 1e-5;
            let z_max = z_amp * scale + 1e-5;
            for i in 0..100 {
                let t = i as f32 * (4.0 / 99.0);
                let (x, z) = loot_wobble_for(t, 0.7, id);
                assert!(x.is_finite() && z.is_finite(), "{id}: non-finite at t={t}");
                assert!(x.abs() <= x_max, "{id}: tilt_x {x} out of {x_max} at t={t}");
                assert!(z.abs() <= z_max, "{id}: tilt_z {z} out of {z_max} at t={t}");
                assert_eq!(
                    loot_wobble_for(t, 0.7, id),
                    (x, z),
                    "{id}: not deterministic at t={t}"
                );
            }
        }
    }

    #[test]
    fn loot_wobble_eased_matches_legacy_at_harmonic_peaks_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let x_amp = LOOT_WOBBLE_AMP_RAD;
        let z_amp = LOOT_WOBBLE_AMP_RAD * 0.7;
        let rate = LOOT_WOBBLE_RATE;
        let ids = ["rifle", "sniper", "lmg", "shotgun", "smg", "", "railgun"];
        for phase in [0.0_f32, 0.9] {
            let tx_at = |angle: f32| (angle - phase) / rate;
            let tz_at = |angle: f32| (angle - phase * 1.3 - 0.9) / (rate * 1.7);
            let x_crest = tx_at(FRAC_PI_2);
            let x_trough = tx_at(3.0 * FRAC_PI_2);
            let x_zero = tx_at(0.0);
            let x_half = tx_at(PI);
            let z_crest = tz_at(FRAC_PI_2);
            let z_trough = tz_at(3.0 * FRAC_PI_2);
            let z_zero = tz_at(0.0);
            let z_half = tz_at(PI);

            // Legacy raw helper stays a plain sine on each axis at its peaks.
            assert!(
                (loot_wobble(x_crest, phase).0 - x_amp).abs() < 1e-5,
                "phase={phase}: legacy x crest {} != {x_amp}",
                loot_wobble(x_crest, phase).0
            );
            assert!(
                (loot_wobble(z_crest, phase).1 - z_amp).abs() < 1e-5,
                "phase={phase}: legacy z crest {} != {z_amp}",
                loot_wobble(z_crest, phase).1
            );

            // X axis matches the legacy raw tilt at its crest, trough and
            // zero crossings.
            for (t, want, label) in [
                (x_crest, x_amp, "crest"),
                (x_trough, -x_amp, "trough"),
                (x_zero, 0.0, "zero"),
                (x_half, 0.0, "half"),
            ] {
                let eased = loot_wobble_eased(t, phase).0;
                let legacy = loot_wobble(t, phase).0;
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "phase={phase} x {label}: eased {eased} != legacy {legacy}"
                );
                assert!(
                    (eased - want).abs() < 1e-5,
                    "phase={phase} x {label}: eased {eased} != {want}"
                );
            }

            // Z axis matches the legacy raw tilt at its crest, trough and
            // zero crossings.
            for (t, want, label) in [
                (z_crest, z_amp, "crest"),
                (z_trough, -z_amp, "trough"),
                (z_zero, 0.0, "zero"),
                (z_half, 0.0, "half"),
            ] {
                let eased = loot_wobble_eased(t, phase).1;
                let legacy = loot_wobble(t, phase).1;
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "phase={phase} z {label}: eased {eased} != legacy {legacy}"
                );
                assert!(
                    (eased - want).abs() < 1e-5,
                    "phase={phase} z {label}: eased {eased} != {want}"
                );
            }

            // Shoulders: faster sweeps through the middle make the upper
            // shoulder more extreme and the lower shoulder more negative
            // than the raw sine on each axis, within the amplitude bounds.
            let raw_x_upper = loot_wobble(tx_at(FRAC_PI_4), phase).0;
            let eased_x_upper = loot_wobble_eased(tx_at(FRAC_PI_4), phase).0;
            assert!(
                eased_x_upper > raw_x_upper && eased_x_upper <= x_amp + 1e-5,
                "phase={phase}: eased x upper {eased_x_upper} not in ({raw_x_upper}, {x_amp}]"
            );
            let raw_x_lower = loot_wobble(tx_at(-FRAC_PI_4), phase).0;
            let eased_x_lower = loot_wobble_eased(tx_at(-FRAC_PI_4), phase).0;
            assert!(
                eased_x_lower < raw_x_lower && eased_x_lower >= -x_amp - 1e-5,
                "phase={phase}: eased x lower {eased_x_lower} not in [-{x_amp}, {raw_x_lower})"
            );
            let raw_z_upper = loot_wobble(tz_at(FRAC_PI_4), phase).1;
            let eased_z_upper = loot_wobble_eased(tz_at(FRAC_PI_4), phase).1;
            assert!(
                eased_z_upper > raw_z_upper && eased_z_upper <= z_amp + 1e-5,
                "phase={phase}: eased z upper {eased_z_upper} not in ({raw_z_upper}, {z_amp}]"
            );
            let raw_z_lower = loot_wobble(tz_at(-FRAC_PI_4), phase).1;
            let eased_z_lower = loot_wobble_eased(tz_at(-FRAC_PI_4), phase).1;
            assert!(
                eased_z_lower < raw_z_lower && eased_z_lower >= -z_amp - 1e-5,
                "phase={phase}: eased z lower {eased_z_lower} not in [-{z_amp}, {raw_z_lower})"
            );

            // Non-finite time or phase falls back to no tilt.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    loot_wobble_eased(bad, phase),
                    (0.0, 0.0),
                    "phase={phase} bad t={bad}"
                );
                assert_eq!(
                    loot_wobble_eased(1.0, bad),
                    (0.0, 0.0),
                    "phase={phase} bad phase={bad}"
                );
                assert_eq!(
                    loot_wobble_eased(bad, bad),
                    (0.0, 0.0),
                    "phase={phase} bad both={bad}"
                );
            }

            // Bounded, finite, deterministic sweep over t in 0..=100.
            for step in 0..=400 {
                let t = step as f32 * 0.25;
                let (x, z) = loot_wobble_eased(t, phase);
                assert!(
                    x.is_finite() && z.is_finite(),
                    "phase={phase} t={t}: non-finite"
                );
                assert!(
                    x.abs() <= x_amp + 1e-5,
                    "phase={phase} t={t}: tilt_x {x} exceeds {x_amp}"
                );
                assert!(
                    z.abs() <= z_amp + 1e-5,
                    "phase={phase} t={t}: tilt_z {z} exceeds {z_amp}"
                );
                assert_eq!(
                    loot_wobble_eased(t, phase),
                    (x, z),
                    "phase={phase} t={t}: not deterministic"
                );
            }

            // Per-weapon composition and legacy parity per axis at that axis's
            // peaks/crossings.
            for id in ids {
                let scale = loot_wobble_weapon_scale(id);
                for t in [
                    x_zero, x_crest, x_trough, z_zero, z_crest, z_trough, 0.37_f32, 7.3,
                ] {
                    let (bx, bz) = loot_wobble_eased(t, phase);
                    let (gx, gz) = loot_wobble_for_eased(t, phase, id);
                    assert!(
                        (gx - bx * scale).abs() < 1e-6,
                        "{id} phase={phase} t={t}: tilt_x {gx} != {}",
                        bx * scale
                    );
                    assert!(
                        (gz - bz * scale).abs() < 1e-6,
                        "{id} phase={phase} t={t}: tilt_z {gz} != {}",
                        bz * scale
                    );
                    if matches!(id, "rifle" | "" | "railgun") {
                        assert_eq!(
                            (gx, gz),
                            (bx, bz),
                            "{id} phase={phase} t={t}: baseline must equal eased base"
                        );
                    }
                    assert_eq!(
                        (gx, gz),
                        loot_wobble_for_eased(t, phase, id),
                        "{id} phase={phase} t={t}: not deterministic"
                    );
                }
                for t in [x_zero, x_crest, x_trough, x_half] {
                    let eased = loot_wobble_for_eased(t, phase, id);
                    let legacy = loot_wobble_for(t, phase, id);
                    assert!(
                        (eased.0 - legacy.0).abs() < 1e-6,
                        "{id} phase={phase} t={t}: x eased {} != legacy {}",
                        eased.0,
                        legacy.0
                    );
                }
                for t in [z_zero, z_crest, z_trough, z_half] {
                    let eased = loot_wobble_for_eased(t, phase, id);
                    let legacy = loot_wobble_for(t, phase, id);
                    assert!(
                        (eased.1 - legacy.1).abs() < 1e-6,
                        "{id} phase={phase} t={t}: z eased {} != legacy {}",
                        eased.1,
                        legacy.1
                    );
                }
                for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                    assert_eq!(
                        loot_wobble_for_eased(bad, phase, id),
                        (0.0, 0.0),
                        "{id}: non-finite t={bad}"
                    );
                    assert_eq!(
                        loot_wobble_for_eased(1.0, bad, id),
                        (0.0, 0.0),
                        "{id}: non-finite phase={bad}"
                    );
                }
            }
        }
    }

    #[test]
    fn loot_highlight_wobble_scale_boosts_only_highlighted() {
        let boost = LOOT_HIGHLIGHT_WOBBLE_SCALE;
        assert!((boost - 1.35).abs() < 1e-6);
        assert!(boost > 1.0 && boost <= 1.5);
        let un = loot_highlight_wobble_scale(false);
        assert_eq!(un, 1.0);
        let hi = loot_highlight_wobble_scale(true);
        assert!((hi - boost).abs() < 1e-6);
        assert_eq!(
            loot_highlight_wobble_scale(true).to_bits(),
            loot_highlight_wobble_scale(true).to_bits()
        );
        assert_eq!(
            loot_highlight_wobble_scale(false).to_bits(),
            loot_highlight_wobble_scale(false).to_bits()
        );
        for id in [
            "rifle",
            "shotgun",
            "sniper",
            "smg",
            "lmg",
            "",
            "plasma-launcher",
        ] {
            let hi = loot_highlight_wobble_scale(true);
            let un = loot_highlight_wobble_scale(false);
            assert!(hi.is_finite() && un.is_finite(), "{id}: non-finite scale");
            assert!(hi > un, "{id}: highlighted scale {hi} not above {un}");
            assert!(
                hi <= boost + 1e-6,
                "{id}: highlighted scale {hi} above {boost}"
            );
            assert!(un >= 1.0, "{id}: unhighlighted scale {un} below 1.0");
        }
    }

    #[test]
    fn loot_highlight_wobble_scale_composes_with_wobble() {
        let boost = LOOT_HIGHLIGHT_WOBBLE_SCALE;
        let amp = LOOT_WOBBLE_AMP_RAD;
        for id in [
            "rifle",
            "shotgun",
            "sniper",
            "smg",
            "lmg",
            "",
            "plasma-launcher",
        ] {
            let scale = loot_wobble_weapon_scale(id);
            let x_max = amp * scale * boost + 1e-5;
            let z_max = amp * 0.7 * scale * boost + 1e-5;
            for t in [0.0_f32, 0.37, 1.1, 2.7, 4.3] {
                let (bx, bz) = loot_wobble_for(t, 0.9, id);
                let hx = bx * loot_highlight_wobble_scale(true);
                let hz = bz * loot_highlight_wobble_scale(true);
                let nx = bx * loot_highlight_wobble_scale(false);
                let nz = bz * loot_highlight_wobble_scale(false);
                assert!(
                    (hx - bx * boost).abs() < 1e-6,
                    "{id}: boosted tilt_x {hx} != {} at t={t}",
                    bx * boost
                );
                assert!(
                    (hz - bz * boost).abs() < 1e-6,
                    "{id}: boosted tilt_z {hz} != {} at t={t}",
                    bz * boost
                );
                assert_eq!(
                    nx.to_bits(),
                    bx.to_bits(),
                    "{id}: unhighlighted tilt_x changed at t={t}"
                );
                assert_eq!(
                    nz.to_bits(),
                    bz.to_bits(),
                    "{id}: unhighlighted tilt_z changed at t={t}"
                );
                assert!(
                    hx.is_finite() && hz.is_finite(),
                    "{id}: non-finite at t={t}"
                );

                assert!(
                    hx.abs() <= x_max,
                    "{id}: tilt_x {hx} out of {x_max} at t={t}"
                );
                assert!(
                    hz.abs() <= z_max,
                    "{id}: tilt_z {hz} out of {z_max} at t={t}"
                );
                assert_eq!(
                    (bx * loot_highlight_wobble_scale(true)).to_bits(),
                    hx.to_bits(),
                    "{id}: boost not deterministic at t={t}"
                );
                assert_eq!(
                    (bz * loot_highlight_wobble_scale(true)).to_bits(),
                    hz.to_bits(),
                    "{id}: boost not deterministic at t={t}"
                );
            }
        }
        // Peak sweep for the rifle at phase 0.0 over one wobble period.
        let mut max_base = 0.0_f32;
        let mut max_boost = 0.0_f32;
        let mut peak_t = 0.0_f32;
        for i in 0..200 {
            let t = (std::f32::consts::TAU / LOOT_WOBBLE_RATE) * i as f32 / 199.0;
            let base = loot_wobble_for(t, 0.0, "rifle").0.abs();
            let boosted = base * loot_highlight_wobble_scale(true);
            if base > max_base {
                max_base = base;
                peak_t = t;
            }
            max_boost = max_boost.max(boosted);
        }
        assert!(
            (max_base - amp).abs() < 1e-3,
            "max_base {max_base} != {amp}"
        );
        assert!(
            (max_boost - amp * boost).abs() < 1e-3,
            "max_boost {max_boost} != {}",
            amp * boost
        );
        assert!(
            max_boost > max_base + 0.01,
            "max_boost {max_boost} not clearly above max_base {max_base}"
        );
        let peak_unboosted = loot_wobble_for(peak_t, 0.0, "rifle").0.abs();
        let peak_boosted =
            (loot_wobble_for(peak_t, 0.0, "rifle").0 * loot_highlight_wobble_scale(true)).abs();
        assert!(
            peak_boosted >= peak_unboosted + 0.01,
            "peak tilt boost too small: {peak_boosted} vs {peak_unboosted}"
        );
    }

    #[test]
    fn loot_beam_weapon_scale_per_weapon_and_catalog() {
        assert_eq!(loot_beam_weapon_scale("rifle"), Vec3::ONE);
        assert_eq!(loot_beam_weapon_scale(""), Vec3::ONE);
        assert_eq!(loot_beam_weapon_scale("plasma-launcher"), Vec3::ONE);
        let cases = [
            ("sniper", Vec3::new(1.15, 1.35, 1.15)),
            ("lmg", Vec3::new(1.1, 1.2, 1.1)),
            ("shotgun", Vec3::new(1.15, 1.1, 1.15)),
            ("smg", Vec3::new(0.9, 0.85, 0.9)),
            ("rifle", Vec3::ONE),
            ("", Vec3::ONE),
            ("plasma-launcher", Vec3::ONE),
        ];
        for (id, expected) in cases {
            let s = loot_beam_weapon_scale(id);
            assert!(
                (s - expected).length() < 1e-6,
                "{id}: expected {expected:?}, got {s:?}"
            );
            assert_eq!(s, loot_beam_weapon_scale(id), "{id} not deterministic");
        }
        // Height ordering: smg shortest, then rifle baseline, up to sniper.
        let smg = loot_beam_weapon_scale("smg");
        let rifle = loot_beam_weapon_scale("rifle");
        let shotgun = loot_beam_weapon_scale("shotgun");
        let lmg = loot_beam_weapon_scale("lmg");
        let sniper = loot_beam_weapon_scale("sniper");
        assert!(smg.y < rifle.y);
        assert!(rifle.y < shotgun.y);
        assert!(shotgun.y < lmg.y);
        assert!(lmg.y < sniper.y);
        // Width ordering: smg narrowest, then rifle, lmg, and shotgun/sniper
        // tie for widest (monotone non-decreasing).
        assert!(smg.x < rifle.x);
        assert!(rifle.x < lmg.x);
        assert!(lmg.x < sniper.x);
        assert!(sniper.x >= shotgun.x);
        assert!((sniper.x - shotgun.x).abs() < 1e-6);
        // Square cross-section for every case.
        for (id, _) in cases {
            let s = loot_beam_weapon_scale(id);
            assert_eq!(s.x, s.z, "{id} cross-section not square");
        }
        // Every catalog weapon maps to a finite in-bounds scale.
        for w in crate::game::weapon_catalog() {
            let s = loot_beam_weapon_scale(&w.id);
            for c in [s.x, s.y, s.z] {
                assert!(c.is_finite(), "{} component {c} not finite", w.id);
                assert!(
                    (0.8..=1.4).contains(&c),
                    "{} component {c} out of [0.8, 1.4]",
                    w.id
                );
            }
        }
    }

    #[test]
    fn loot_beam_center_y_for_scales_with_weapon_height() {
        let anchor = 1.5;
        let rifle = loot_beam_center_y_for(anchor, "rifle");
        assert!(
            (rifle - loot_beam_center_y(anchor)).abs() < 1e-5,
            "rifle {rifle} should match legacy {}",
            loot_beam_center_y(anchor)
        );
        let smg = loot_beam_center_y_for(anchor, "smg");
        let shotgun = loot_beam_center_y_for(anchor, "shotgun");
        let lmg = loot_beam_center_y_for(anchor, "lmg");
        let sniper = loot_beam_center_y_for(anchor, "sniper");
        assert!(
            sniper > lmg,
            "sniper {sniper} should sit higher than lmg {lmg}"
        );
        assert!(
            lmg > rifle,
            "lmg {lmg} should sit higher than rifle {rifle}"
        );
        assert!(
            shotgun > rifle,
            "shotgun {shotgun} should sit higher than rifle {rifle}"
        );
        assert!(
            rifle > smg,
            "rifle {rifle} should sit higher than smg {smg}"
        );
        // The sniper centre includes half the beam height scaled by 1.35.
        let sniper_offset = sniper - anchor;
        let expected_offset =
            LOOT_HOVER_Y + LOOT_BEAM_BASE_ABOVE_HOVER_M + LOOT_BEAM_HEIGHT_M * 0.5 * 1.35;
        assert!(
            (sniper_offset - expected_offset).abs() < 1e-5,
            "sniper offset {sniper_offset} != {expected_offset}"
        );
        // Non-finite anchors fall back to the offset-only centre for every
        // catalog weapon, matching firing at anchor 0.0.
        for w in crate::game::weapon_catalog() {
            let at_zero = loot_beam_center_y_for(0.0, &w.id);
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let got = loot_beam_center_y_for(bad, &w.id);
                assert!(
                    (got - at_zero).abs() < 1e-5,
                    "{} bad anchor {bad} -> {got}, expected {at_zero}",
                    w.id
                );
                assert!(got.is_finite(), "{} centre {got} not finite", w.id);
            }
            let a = loot_beam_center_y_for(anchor, &w.id);
            assert_eq!(
                a,
                loot_beam_center_y_for(anchor, &w.id),
                "{} not deterministic",
                w.id
            );
            assert!(a.is_finite(), "{} centre {a} not finite", w.id);
        }
    }

    #[test]
    fn loot_beam_scale_for_combines_weapon_and_highlight() {
        for id in [
            "rifle",
            "shotgun",
            "sniper",
            "smg",
            "lmg",
            "",
            "plasma-launcher",
        ] {
            let weapon = loot_beam_weapon_scale(id);
            for t in [0.0, 0.2, 0.4, 0.7, 1.3, 2.6, 100.0] {
                assert_eq!(
                    loot_beam_scale_for(id, false, t),
                    weapon,
                    "{id} non-highlighted should equal base weapon scale at t={t}"
                );
                assert_eq!(
                    loot_beam_scale_for(id, true, t),
                    loot_highlight_beam_scale_for(id, true, t) * weapon,
                    "{id} highlighted mismatch at t={t}"
                );
                if id == "rifle" {
                    // The rifle keeps the uniform (weapon-agnostic) breath
                    // exactly, so the old highlight factor still reproduces it.
                    assert_eq!(
                        loot_beam_scale_for(id, true, t),
                        loot_highlight_beam_scale_at(true, t) * weapon,
                        "rifle should reproduce the uniform highlight breath at t={t}"
                    );
                }
            }
            // Non-finite t drops the pulse, keeping the static highlight base.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(loot_beam_scale_for(id, false, bad), weapon);
                assert_eq!(
                    loot_beam_scale_for(id, true, bad),
                    loot_highlight_beam_scale(true) * weapon
                );
            }
            for t in [0.0, 0.4, 100.0] {
                for highlighted in [false, true] {
                    let s = loot_beam_scale_for(id, highlighted, t);
                    for c in [s.x, s.y, s.z] {
                        assert!(
                            c.is_finite() && c > 0.0,
                            "{id} component {c} invalid at t={t}"
                        );
                    }
                    assert_eq!(
                        s,
                        loot_beam_scale_for(id, highlighted, t),
                        "{id} not deterministic"
                    );
                }
            }
        }
        // Sniper highlighted beacon is larger than rifle's on every axis at
        // the shared baseline and at both weapons' own pulse crests. (At an
        // arbitrary time the per-weapon breath can put the sniper in its
        // deeper trough while the rifle is at its shallower crest.)
        let sniper_crest_t = std::f32::consts::FRAC_PI_2 / (LOOT_HIGHLIGHT_PULSE_RATE * 0.7);
        let rifle_crest_t = std::f32::consts::FRAC_PI_2 / LOOT_HIGHLIGHT_PULSE_RATE;
        for t in [0.0, 0.4, sniper_crest_t, rifle_crest_t] {
            let sniper = loot_beam_scale_for("sniper", true, t);
            let rifle = loot_beam_scale_for("rifle", true, t);
            assert!(
                sniper.x > rifle.x,
                "sniper x {sniper:?} <= rifle {rifle:?} at t={t}"
            );
            assert!(
                sniper.y > rifle.y,
                "sniper y {sniper:?} <= rifle {rifle:?} at t={t}"
            );
            assert!(
                sniper.z > rifle.z,
                "sniper z {sniper:?} <= rifle {rifle:?} at t={t}"
            );
        }
        // Non-finite t falls back to static highlight base times weapon scale.
        let sniper = loot_beam_weapon_scale("sniper");
        assert_eq!(
            loot_beam_scale_for("sniper", true, f32::NAN),
            loot_highlight_beam_scale(true) * sniper
        );
        assert_eq!(loot_beam_scale_for("sniper", false, f32::NAN), sniper);
    }

    #[test]
    fn loot_beam_shimmer_bounded_guarded_and_periodic() {
        let amp = LOOT_BEAM_SHIMMER_AMP;
        let rate = LOOT_BEAM_SHIMMER_RATE_RAD_PER_S;
        assert!((amp - 0.06).abs() < 1e-6, "amp {amp} != 0.06");
        assert!((rate - 2.6).abs() < 1e-6, "rate {rate} != 2.6");
        assert!(amp.is_finite() && amp > 0.0 && amp < 0.2);
        assert!(rate.is_finite() && rate > 0.0);

        // Non-finite time or phase falls back to exactly 1.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(loot_beam_shimmer(bad, 0.5), 1.0);
            assert_eq!(loot_beam_shimmer(0.5, bad), 1.0);
            assert_eq!(loot_beam_shimmer(bad, bad), 1.0);
        }
        // Zero time and phase sits at the sine's zero crossing.
        assert_eq!(loot_beam_shimmer(0.0, 0.0), 1.0);

        // Crest and trough of the sine wave.
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crest = loot_beam_shimmer(crest_t, 0.0);
        let trough = loot_beam_shimmer(trough_t, 0.0);
        assert!(
            (crest - (1.0 + amp)).abs() < 1e-5,
            "crest {crest} != {}",
            1.0 + amp
        );
        assert!(
            (trough - (1.0 - amp)).abs() < 1e-5,
            "trough {trough} != {}",
            1.0 - amp
        );

        // Sweep across a minute of time for several slot phases.
        for phase in [0.0f32, 0.9, 1.8, 5.4] {
            for step in 0..=200 {
                let t = step as f32 * 60.0 / 200.0;
                let s = loot_beam_shimmer(t, phase);
                assert!(s.is_finite() && s > 0.0, "t={t} phase={phase} -> {s}");
                assert!(
                    s >= 1.0 - amp - 1e-5 && s <= 1.0 + amp + 1e-5,
                    "t={t} phase={phase} -> {s} out of bounds"
                );
                assert_eq!(s, loot_beam_shimmer(t, phase), "not deterministic");
            }
        }

        // Periodic with period TAU / rate.
        let period = std::f32::consts::TAU / rate;
        for t in [0.0f32, 0.3, 1.7, 4.2] {
            for phase in [0.0f32, 0.9, 4.5] {
                let diff =
                    (loot_beam_shimmer(t + period, phase) - loot_beam_shimmer(t, phase)).abs();
                assert!(diff < 1e-4, "period drift {diff} at t={t} phase={phase}");
            }
        }

        // Neighbouring slots shimmer out of phase, and adding TAU to the
        // phase is a no-op.
        let shift = (loot_beam_shimmer(0.5, 0.0) - loot_beam_shimmer(0.5, 0.9)).abs();
        assert!(shift > 1e-3, "neighbouring slots in phase: diff {shift}");
        for t in [0.5f32, 2.1] {
            for phase in [0.0f32, 0.9] {
                let diff = (loot_beam_shimmer(t, phase + std::f32::consts::TAU)
                    - loot_beam_shimmer(t, phase))
                .abs();
                assert!(
                    diff < 1e-4,
                    "phase wrap drift {diff} at t={t} phase={phase}"
                );
            }
        }
    }

    #[test]
    fn loot_beam_shimmer_layers_onto_beam_scale() {
        let amp = LOOT_BEAM_SHIMMER_AMP;
        let rate = LOOT_BEAM_SHIMMER_RATE_RAD_PER_S;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;

        for id in ["sniper", "lmg", "shotgun", "rifle", "smg", "", "unknown"] {
            for highlighted in [false, true] {
                for t in [0.0f32, 0.5, 1.7] {
                    for phase in [0.0f32, 0.9, 2.7] {
                        let base = loot_beam_scale_for(id, highlighted, t);
                        let shimmer = loot_beam_shimmer(t, phase);
                        let comp = base * Vec3::splat(shimmer);
                        for (c, b) in [(comp.x, base.x), (comp.y, base.y), (comp.z, base.z)] {
                            assert!(c > 0.0 && c.is_finite());
                            assert!(
                                (c - b * shimmer).abs() < 1e-6,
                                "{id} highlighted={highlighted} t={t} phase={phase}: {c} != {}",
                                b * shimmer
                            );
                        }
                        // Uniform shimmer preserves the silhouette aspect ratio.
                        let aspect = comp.x / comp.z;
                        let base_aspect = base.x / base.z;
                        assert!(
                            (aspect - base_aspect).abs() < 1e-5,
                            "{id} highlighted={highlighted}: aspect {aspect} != {base_aspect}"
                        );
                    }
                }
            }
        }

        // At t = 0 with phase 0 the shimmer multiplier is exactly 1.0, so the
        // composed scale equals the base scale.
        for id in ["sniper", "lmg", "shotgun", "rifle", "smg", "", "unknown"] {
            for highlighted in [false, true] {
                let base = loot_beam_scale_for(id, highlighted, 0.0);
                let comp = base * Vec3::splat(loot_beam_shimmer(0.0, 0.0));
                assert_eq!(comp, base, "{id} highlighted={highlighted}");
            }
        }

        // Non-highlighted slots pick up the shimmer crest and trough on top of
        // the weapon's static base beam scale.
        let base = loot_beam_scale_for("rifle", false, crest_t);
        let comp = base * Vec3::splat(loot_beam_shimmer(crest_t, 0.0));
        for (c, b) in [(comp.x, base.x), (comp.y, base.y), (comp.z, base.z)] {
            assert!(
                (c - b * (1.0 + amp)).abs() < 1e-5,
                "crest component {c} != {}",
                b * (1.0 + amp)
            );
        }
        let rifle_base = loot_beam_weapon_scale("rifle");
        let trough = loot_beam_scale_for("rifle", false, trough_t)
            * Vec3::splat(loot_beam_shimmer(trough_t, 0.0));
        for (c, b) in [
            (trough.x, rifle_base.x),
            (trough.y, rifle_base.y),
            (trough.z, rifle_base.z),
        ] {
            assert!(
                (c - b * (1.0 - amp)).abs() < 1e-5,
                "trough component {c} != {}",
                b * (1.0 - amp)
            );
        }
    }

    #[test]
    fn loot_beam_shimmer_rate_scale_per_weapon_and_catalog() {
        let min = LOOT_BEAM_SHIMMER_RATE_SCALE_MIN;
        let max = LOOT_BEAM_SHIMMER_RATE_SCALE_MAX;
        assert!((min - 0.8).abs() < 1e-6, "min {min} != 0.8");
        assert!((max - 1.3).abs() < 1e-6, "max {max} != 1.3");

        let cases = [
            ("sniper", 0.8),
            ("shotgun", 0.85),
            ("lmg", 0.9),
            ("smg", 1.3),
            ("rifle", 1.0),
            ("", 1.0),
            ("railgun", 1.0),
        ];
        for (id, expected) in cases {
            let scale = loot_beam_shimmer_rate_scale(id);
            assert!(
                (scale - expected).abs() < 1e-6,
                "{id}: rate scale {scale} != {expected}"
            );
            assert!(scale.is_finite() && scale > 0.0, "{id}: invalid {scale}");
            assert!(
                (0.8..=1.3).contains(&scale),
                "{id}: rate scale {scale} out of [0.8, 1.3]"
            );
            assert_eq!(
                scale,
                loot_beam_shimmer_rate_scale(id),
                "{id}: not deterministic"
            );
        }

        // Heavy weapons shimmer slower than the rifle baseline, SMG quicker.
        let sniper = loot_beam_shimmer_rate_scale("sniper");
        let shotgun = loot_beam_shimmer_rate_scale("shotgun");
        let lmg = loot_beam_shimmer_rate_scale("lmg");
        let rifle = loot_beam_shimmer_rate_scale("rifle");
        let smg = loot_beam_shimmer_rate_scale("smg");
        assert!(sniper < shotgun);
        assert!(shotgun < lmg);
        assert!(lmg < rifle);
        assert!(rifle < smg);

        // Every sample id is finite and positive inside the documented bounds.
        for id in [
            "sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun", "unknown",
        ] {
            let scale = loot_beam_shimmer_rate_scale(id);
            assert!(scale.is_finite() && scale > 0.0, "{id}: invalid {scale}");
            assert!(
                (min..=max).contains(&scale),
                "{id}: rate scale {scale} out of [{min}, {max}]"
            );
        }

        // The weapon catalog maps every entry into the documented bounds and
        // leaves the rifle at the 1.0 baseline.
        for w in crate::game::weapon_catalog() {
            let scale = loot_beam_shimmer_rate_scale(&w.id);
            assert!(
                scale.is_finite() && scale > 0.0,
                "{}: invalid scale {scale}",
                w.id
            );
            assert!(
                (min..=max).contains(&scale),
                "{}: scale {scale} out of [{min}, {max}]",
                w.id
            );
            if w.id == "rifle" {
                assert!((scale - 1.0).abs() < 1e-6, "rifle scale {scale} != 1.0");
            }
        }
    }

    #[test]
    fn loot_beam_shimmer_for_scales_tempo_and_guards() {
        let amp = LOOT_BEAM_SHIMMER_AMP;
        let rate = LOOT_BEAM_SHIMMER_RATE_RAD_PER_S;
        let samples = [(0.37_f32, 0.2_f32), (1.1, 0.9), (2.5, 0.0)];

        // Rifle and unknown/empty ids reproduce the baseline shimmer exactly.
        for id in ["rifle", "", "railgun", "unknown"] {
            for (t, phase) in samples {
                let got = loot_beam_shimmer_for(id, t, phase);
                let base = loot_beam_shimmer(t, phase);
                assert!(
                    (got - base).abs() < 1e-6,
                    "{id} t={t} phase={phase}: {got} != {base}"
                );
                if id == "rifle" {
                    assert_eq!(got, base, "rifle must reproduce baseline exactly");
                }
            }
        }

        // Heavy weapons and the SMG evaluate the baseline at a scaled time.
        for id in ["sniper", "shotgun", "lmg", "smg"] {
            let scale = loot_beam_shimmer_rate_scale(id);
            for (t, phase) in samples {
                let got = loot_beam_shimmer_for(id, t, phase);
                let expected = loot_beam_shimmer(t * scale, phase);
                assert!(
                    (got - expected).abs() < 1e-5,
                    "{id} t={t} phase={phase}: {got} != {expected}"
                );
            }
        }

        // Bounded, finite, positive and deterministic over a time sweep.
        let lo = 1.0 - amp - 1e-6;
        let hi = 1.0 + amp + 1e-6;
        for id in ["sniper", "lmg", "smg", "rifle"] {
            for step in 0..=150 {
                let t = step as f32 * (std::f32::consts::TAU * 2.0) / 150.0;
                for phase in [0.0_f32, 0.9] {
                    let s = loot_beam_shimmer_for(id, t, phase);
                    assert!(s.is_finite() && s > 0.0, "{id} t={t} phase={phase}: {s}");
                    assert!(
                        s >= lo && s <= hi,
                        "{id} t={t} phase={phase}: {s} out of [{lo}, {hi}]"
                    );
                    assert_eq!(
                        s,
                        loot_beam_shimmer_for(id, t, phase),
                        "{id}: not deterministic"
                    );
                }
            }
        }

        // Non-finite time or phase falls back to exactly 1.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(loot_beam_shimmer_for("smg", bad, 0.5), 1.0);
            assert_eq!(loot_beam_shimmer_for("smg", 0.5, bad), 1.0);
            assert_eq!(loot_beam_shimmer_for("smg", bad, bad), 1.0);
        }

        // Zero time and phase sits on the sine zero crossing for every id.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "unknown"] {
            let s = loot_beam_shimmer_for(id, 0.0, 0.0);
            assert!((s - 1.0).abs() < 1e-6, "{id}: {s} != 1.0 at t=0 phase=0");
        }

        // Crest timing: the SMG reaches its shimmer crest strictly earlier than
        // the sniper, and both reach the full crest amplitude at phase 0.
        let crest_amp = 1.0 + amp;
        let sniper_crest_t =
            (std::f32::consts::TAU / 4.0) / (rate * loot_beam_shimmer_rate_scale("sniper"));
        let smg_crest_t =
            (std::f32::consts::TAU / 4.0) / (rate * loot_beam_shimmer_rate_scale("smg"));
        assert!(
            smg_crest_t < sniper_crest_t,
            "smg crest {smg_crest_t} not earlier than sniper crest {sniper_crest_t}"
        );
        let sniper_crest = loot_beam_shimmer_for("sniper", sniper_crest_t, 0.0);
        assert!(
            (sniper_crest - crest_amp).abs() < 1e-5,
            "sniper crest {sniper_crest} != {crest_amp}"
        );
        let smg_crest = loot_beam_shimmer_for("smg", smg_crest_t, 0.0);
        assert!(
            (smg_crest - crest_amp).abs() < 1e-5,
            "smg crest {smg_crest} != {crest_amp}"
        );

        // At a fixed moment the tempo-scaled ids are visibly out of step.
        let smg = loot_beam_shimmer_for("smg", 0.6, 0.0);
        let sniper = loot_beam_shimmer_for("sniper", 0.6, 0.0);
        assert!(
            (smg - sniper).abs() > 1e-4,
            "smg {smg} and sniper {sniper} shimmer in step at t=0.6"
        );
    }

    #[test]
    fn loot_beam_float_is_bounded_periodic_and_safe() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let amp = LOOT_BEAM_FLOAT_AMP_M;
        let rate = LOOT_BEAM_FLOAT_RATE_RAD_PER_S;
        assert!((amp - 0.04).abs() < 1e-6, "amp {amp} != 0.04");
        assert!((rate - 0.9).abs() < 1e-6, "rate {rate} != 0.9");
        assert!(amp > 0.0 && amp <= 0.1, "amp {amp} out of range");
        assert!(rate > 0.0, "rate {rate} must be positive");

        // Non-finite time or phase rests exactly at the steady centre.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(loot_beam_float(bad, 0.0), 0.0);
            assert_eq!(loot_beam_float(1.0, bad), 0.0);
            assert_eq!(loot_beam_float(bad, bad), 0.0);
        }

        // Zero time and phase sits on the sine zero crossing.
        assert!(loot_beam_float(0.0, 0.0).abs() < 1e-6);

        // Crest and trough reach the full amplitude.
        let crest = loot_beam_float(FRAC_PI_2 / rate, 0.0);
        assert!((crest - amp).abs() < 1e-5, "crest {crest} != {amp}");
        let trough = loot_beam_float(3.0 * FRAC_PI_2 / rate, 0.0);
        assert!((trough + amp).abs() < 1e-5, "trough {trough} != -{amp}");

        // One full period returns to the same offset.
        let a = loot_beam_float(0.31, 0.7);
        let b = loot_beam_float(0.31 + TAU / rate, 0.7);
        assert!((a - b).abs() < 1e-4, "not periodic: {a} vs {b}");

        // Finite, bounded, deterministic sweep across phases.
        for phase in [0.0_f32, 1.7] {
            for step in 0..=200 {
                let t = step as f32 * 2.0 / 200.0;
                let f = loot_beam_float(t, phase);
                assert!(f.is_finite(), "t={t} phase={phase}: {f} not finite");
                assert!(
                    f >= -amp - 1e-5 && f <= amp + 1e-5,
                    "t={t} phase={phase}: {f} out of [-{amp}, {amp}]"
                );
                assert_eq!(f, loot_beam_float(t, phase), "not deterministic");
            }
        }

        // Distinct phases are out of step at the same time.
        let d = (loot_beam_float(0.5, 0.0) - loot_beam_float(0.5, 1.0)).abs();
        assert!(d > 1e-4, "distinct phases differ by only {d}");
    }

    #[test]
    fn loot_beam_float_for_scales_with_beacon_height_and_guards() {
        use std::f32::consts::FRAC_PI_2;
        let amp = LOOT_BEAM_FLOAT_AMP_M;
        let rate = LOOT_BEAM_FLOAT_RATE_RAD_PER_S;
        let ids = [
            "rifle",
            "shotgun",
            "sniper",
            "smg",
            "lmg",
            "",
            "plasma-launcher",
        ];
        let times = [0.0_f32, 0.4, 1.1, 2.7, 6.0];
        let phase = 0.9_f32;
        let bound = amp * 1.4 + 1e-5;

        for id in ids {
            let height = loot_beam_weapon_scale(id).y;
            for t in times {
                let base = loot_beam_float(t, phase);
                let got = loot_beam_float_for(t, phase, id);
                let expected = base * height;
                assert!(
                    (got - expected).abs() < 1e-6,
                    "{id} t={t}: {got} != {expected}"
                );
                assert!(got.is_finite(), "{id} t={t}: {got} not finite");
                assert!(
                    got.abs() <= bound,
                    "{id} t={t}: {got} exceeds bound {bound}"
                );
                assert_eq!(
                    got,
                    loot_beam_float_for(t, phase, id),
                    "{id} not deterministic"
                );
                if id == "rifle" || id.is_empty() {
                    assert_eq!(
                        got, base,
                        "{id} must reproduce loot_beam_float exactly at t={t}"
                    );
                }
            }
            // Non-finite time or phase returns exactly 0.0 for every id.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(loot_beam_float_for(bad, phase, id), 0.0, "{id} bad t={bad}");
                assert_eq!(
                    loot_beam_float_for(1.0, bad, id),
                    0.0,
                    "{id} bad phase={bad}"
                );
            }
        }

        // At the sine crest each weapon scales the amplitude by its beacon height.
        let crest_t = FRAC_PI_2 / rate;
        let sniper = loot_beam_float_for(crest_t, 0.0, "sniper");
        assert!(
            (sniper - amp * 1.35).abs() < 1e-5,
            "sniper crest {sniper} != {}",
            amp * 1.35
        );
        let smg = loot_beam_float_for(crest_t, 0.0, "smg");
        assert!(
            (smg - amp * 0.85).abs() < 1e-5,
            "smg crest {smg} != {}",
            amp * 0.85
        );
    }

    #[test]
    fn loot_beam_float_eased_matches_legacy_and_runtime_composition() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let amp = LOOT_BEAM_FLOAT_AMP_M;
        let rate = LOOT_BEAM_FLOAT_RATE_RAD_PER_S;
        let ids = ["rifle", "sniper", "lmg", "shotgun", "smg", "", "railgun"];
        let sample_times = [0.0_f32, 0.37, 1.9, 7.3, 42.0];
        let sample_phases = [0.0_f32, 0.9, 2.7];
        for phase in [0.0_f32, 0.9] {
            let t_at = |angle: f32| (angle - phase) / rate;
            let t_crest = t_at(FRAC_PI_2);
            let t_trough = t_at(3.0 * FRAC_PI_2);
            let t_zero = t_at(0.0);
            let t_half = t_at(PI);

            // Legacy raw helper stays a plain sine at the harmonic peaks.
            assert!(
                (loot_beam_float(t_crest, phase) - amp).abs() < 1e-5,
                "phase={phase}: legacy crest {} != {amp}",
                loot_beam_float(t_crest, phase)
            );
            assert!(
                (loot_beam_float(t_trough, phase) + amp).abs() < 1e-5,
                "phase={phase}: legacy trough {} != -{amp}",
                loot_beam_float(t_trough, phase)
            );

            // Eased float matches the legacy raw float at crest, trough and
            // both zero crossings of the harmonic.
            for (t, want, label) in [
                (t_crest, amp, "crest"),
                (t_trough, -amp, "trough"),
                (t_zero, 0.0, "zero"),
                (t_half, 0.0, "half"),
            ] {
                let eased = loot_beam_float_eased(t, phase);
                let legacy = loot_beam_float(t, phase);
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "phase={phase} {label}: eased {eased} != legacy {legacy}"
                );
                assert!(
                    (eased - want).abs() < 1e-5,
                    "phase={phase} {label}: eased {eased} != {want}"
                );
            }

            // Shoulders: faster sweep through the middle makes the upper
            // shoulder more positive and the lower shoulder more negative
            // than the raw sine while staying inside the amplitude bound.
            let raw_upper = loot_beam_float(t_at(FRAC_PI_4), phase);
            let eased_upper = loot_beam_float_eased(t_at(FRAC_PI_4), phase);
            assert!(
                eased_upper > raw_upper && eased_upper <= amp + 1e-5,
                "phase={phase}: eased upper {eased_upper} not in ({raw_upper}, {amp}]"
            );
            let raw_lower = loot_beam_float(t_at(-FRAC_PI_4), phase);
            let eased_lower = loot_beam_float_eased(t_at(-FRAC_PI_4), phase);
            assert!(
                eased_lower < raw_lower && eased_lower >= -amp - 1e-5,
                "phase={phase}: eased lower {eased_lower} not in [-{amp}, {raw_lower})"
            );

            // Non-finite time or phase rests exactly at the steady centre.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(loot_beam_float_eased(bad, phase), 0.0, "bad t={bad}");
                assert_eq!(loot_beam_float_eased(1.0, bad), 0.0, "bad phase={bad}");
                assert_eq!(loot_beam_float_eased(bad, bad), 0.0, "bad both={bad}");
            }

            // Bounded, finite, deterministic sweep over t in 0..=150.
            for step in 0..=300 {
                let t = step as f32 * 0.5;
                let f = loot_beam_float_eased(t, phase);
                assert!(f.is_finite(), "phase={phase} t={t}: {f} not finite");
                assert!(
                    f.abs() <= amp + 1e-5,
                    "phase={phase} t={t}: float {f} exceeds {amp}"
                );
                assert_eq!(
                    f,
                    loot_beam_float_eased(t, phase),
                    "phase={phase} t={t}: not deterministic"
                );
            }

            // Per-weapon composition and legacy raw parity at peaks/crossings.
            for id in ids {
                let height = loot_beam_weapon_scale(id).y;
                for t in [t_zero, t_crest, t_trough, t_half, 0.37_f32, 7.3] {
                    let base = loot_beam_float_eased(t, phase);
                    let got = loot_beam_float_for_eased(t, phase, id);
                    assert!(
                        (got - base * height).abs() < 1e-6,
                        "{id} phase={phase} t={t}: {got} != base*height {}",
                        base * height
                    );
                    if matches!(id, "rifle" | "" | "railgun") {
                        assert_eq!(
                            got, base,
                            "{id} phase={phase} t={t}: baseline must equal eased base"
                        );
                    }
                    assert_eq!(
                        got,
                        loot_beam_float_for_eased(t, phase, id),
                        "{id} phase={phase} t={t}: not deterministic"
                    );
                }
                for t in [t_zero, t_crest, t_trough, t_half] {
                    let eased = loot_beam_float_for_eased(t, phase, id);
                    let legacy = loot_beam_float_for(t, phase, id);
                    assert!(
                        (eased - legacy).abs() < 1e-6,
                        "{id} phase={phase} t={t}: eased {eased} != legacy {legacy}"
                    );
                }
                // Legacy raw per-weapon helper still returns the raw harmonic peak.
                let legacy_crest = loot_beam_float_for(t_crest, phase, id);
                assert!(
                    (legacy_crest - amp * height).abs() < 1e-5,
                    "{id} phase={phase}: legacy crest {legacy_crest} != {}",
                    amp * height
                );
                for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                    assert_eq!(
                        loot_beam_float_for_eased(bad, phase, id),
                        0.0,
                        "{id}: non-finite t={bad}"
                    );
                    assert_eq!(
                        loot_beam_float_for_eased(1.0, bad, id),
                        0.0,
                        "{id}: non-finite phase={bad}"
                    );
                }
            }
        }

        // Runtime column composition sanity: at sampled times, phases and
        // weapons the crate hover offset and the beacon y stay finite and
        // deterministic, with the beacon well above the hovering crate.
        for id in ids {
            for phase in sample_phases {
                for t in sample_times {
                    let crate_offset = LOOT_HOVER_Y + loot_bob_for_eased(t, phase, id);
                    let beam_y =
                        loot_beam_center_y_for(0.3, id) + loot_beam_float_for_eased(t, phase, id);
                    assert!(
                        crate_offset.is_finite(),
                        "{id} phase={phase} t={t}: crate offset {crate_offset} not finite"
                    );
                    assert!(
                        beam_y.is_finite(),
                        "{id} phase={phase} t={t}: beam y {beam_y} not finite"
                    );
                    assert!(
                        beam_y > crate_offset,
                        "{id} phase={phase} t={t}: beam y {beam_y} not above crate {crate_offset}"
                    );
                    assert_eq!(
                        crate_offset,
                        LOOT_HOVER_Y + loot_bob_for_eased(t, phase, id),
                        "{id} phase={phase} t={t}: crate offset not deterministic"
                    );
                    assert_eq!(
                        beam_y,
                        loot_beam_center_y_for(0.3, id) + loot_beam_float_for_eased(t, phase, id),
                        "{id} phase={phase} t={t}: beam y not deterministic"
                    );
                }
            }
        }
    }

    #[test]
    fn loot_highlight_weapon_scales_bias_heavy_and_smg() {
        let rate_min = LOOT_HIGHLIGHT_RATE_SCALE_MIN;
        let rate_max = LOOT_HIGHLIGHT_RATE_SCALE_MAX;
        let amp_min = LOOT_HIGHLIGHT_AMP_SCALE_MIN;
        let amp_max = LOOT_HIGHLIGHT_AMP_SCALE_MAX;

        let rate_cases = [
            ("sniper", 0.7),
            ("lmg", 0.85),
            ("shotgun", 0.9),
            ("rifle", 1.0),
            ("smg", 1.3),
            ("", 1.0),
            ("railgun", 1.0),
        ];
        for (id, expected) in rate_cases {
            let rate = loot_highlight_rate_scale(id);
            assert!(
                (rate - expected).abs() < 1e-6,
                "{id}: rate scale {rate} != {expected}"
            );
            assert!(rate.is_finite() && rate > 0.0, "{id}: rate {rate} invalid");
            assert!(
                (rate_min..=rate_max).contains(&rate),
                "{id}: rate {rate} out of [{rate_min}, {rate_max}]"
            );
            assert_eq!(
                rate,
                loot_highlight_rate_scale(id),
                "{id} not deterministic"
            );
        }

        let amp_cases = [
            ("sniper", 1.25),
            ("shotgun", 1.15),
            ("lmg", 1.1),
            ("rifle", 1.0),
            ("smg", 0.8),
            ("", 1.0),
            ("railgun", 1.0),
        ];
        for (id, expected) in amp_cases {
            let amp = loot_highlight_amp_scale(id);
            assert!(
                (amp - expected).abs() < 1e-6,
                "{id}: amp scale {amp} != {expected}"
            );
            assert!(amp.is_finite() && amp > 0.0, "{id}: amp {amp} invalid");
            assert!(
                (amp_min..=amp_max).contains(&amp),
                "{id}: amp {amp} out of [{amp_min}, {amp_max}]"
            );
            assert_eq!(amp, loot_highlight_amp_scale(id), "{id} not deterministic");
        }

        // Depth ordering: heavy weapons breathe deeper, SMG shallower.
        assert!(
            loot_highlight_amp_scale("sniper") > loot_highlight_amp_scale("shotgun")
                && loot_highlight_amp_scale("shotgun") > loot_highlight_amp_scale("lmg")
                && loot_highlight_amp_scale("lmg") > loot_highlight_amp_scale("rifle")
                && loot_highlight_amp_scale("rifle") > loot_highlight_amp_scale("smg")
        );
        // Tempo ordering: SMG quickest, heavy weapons slowest.
        assert!(
            loot_highlight_rate_scale("smg") > loot_highlight_rate_scale("rifle")
                && loot_highlight_rate_scale("rifle") > loot_highlight_rate_scale("shotgun")
                && loot_highlight_rate_scale("shotgun") > loot_highlight_rate_scale("lmg")
                && loot_highlight_rate_scale("lmg") > loot_highlight_rate_scale("sniper")
        );
    }

    #[test]
    fn loot_highlight_pulse_for_respects_weapon_tempo_and_amp() {
        let rate = LOOT_HIGHLIGHT_PULSE_RATE;
        let amp = LOOT_HIGHLIGHT_PULSE_AMP;
        let amp_max_scale = LOOT_HIGHLIGHT_AMP_SCALE_MAX;
        let ids = ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"];
        for id in ids {
            for t in [0.0, 0.15, 0.4, 0.9, 2.7] {
                let expected = (t * rate * loot_highlight_rate_scale(id)).sin()
                    * amp
                    * loot_highlight_amp_scale(id);
                let got = loot_highlight_pulse_for(id, t);
                assert!(
                    (got - expected).abs() < 1e-6,
                    "{id} t={t}: pulse {got} != {expected}"
                );
                if matches!(id, "rifle" | "" | "railgun") {
                    assert!(
                        (got - loot_highlight_pulse(t)).abs() < 1e-6,
                        "{id} t={t}: pulse {got} != uniform {}",
                        loot_highlight_pulse(t)
                    );
                }
            }
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    loot_highlight_pulse_for(id, bad),
                    0.0,
                    "{id}: non-finite t {bad} must drop the pulse"
                );
            }
            // 200-sample sweep over four seconds: bounded by the deepest
            // per-weapon amplitude and deterministic.
            for i in 0..200 {
                let t = i as f32 * (4.0 / 199.0);
                let p = loot_highlight_pulse_for(id, t);
                assert!(p.is_finite(), "{id} t={t}: pulse {p} not finite");
                assert!(
                    p.abs() <= amp * amp_max_scale + 1e-6,
                    "{id} t={t}: pulse {p} exceeds bound {}",
                    amp * amp_max_scale
                );
                assert_eq!(p, loot_highlight_pulse_for(id, t), "{id} not deterministic");
            }
        }
        // Each weapon peaks at its own tempo with its own depth.
        let sniper_peak_t = std::f32::consts::FRAC_PI_2 / (rate * 0.7);
        let sniper_peak = loot_highlight_pulse_for("sniper", sniper_peak_t);
        assert!(
            (sniper_peak - amp * 1.25).abs() < 1e-4,
            "sniper peak {sniper_peak} != {}",
            amp * 1.25
        );
        let smg_peak_t = std::f32::consts::FRAC_PI_2 / (rate * 1.3);
        let smg_peak = loot_highlight_pulse_for("smg", smg_peak_t);
        assert!(
            (smg_peak - amp * 0.8).abs() < 1e-4,
            "smg peak {smg_peak} != {}",
            amp * 0.8
        );
        assert!(sniper_peak > smg_peak);
    }

    #[test]
    fn loot_highlight_for_helpers_scale_beam_and_lift_per_weapon() {
        let rate = LOOT_HIGHLIGHT_PULSE_RATE;
        let amp = LOOT_HIGHLIGHT_PULSE_AMP;
        let ids = ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"];
        for id in ids {
            for t in [0.0, 0.15, 0.4, 0.9, 2.7] {
                // Non-highlighted slots are untouched regardless of weapon.
                assert_eq!(loot_highlight_scale_for(id, false, t), 1.0);
                assert_eq!(loot_highlight_beam_scale_for(id, false, t), Vec3::ONE);
                assert_eq!(loot_highlight_lift_for(id, false, t), 0.0);
                // Highlighted outputs are finite, positive and deterministic.
                let scale = loot_highlight_scale_for(id, true, t);
                let beam = loot_highlight_beam_scale_for(id, true, t);
                let lift = loot_highlight_lift_for(id, true, t);
                assert!(scale.is_finite() && scale > 0.0, "{id} scale {scale}");
                for c in [beam.x, beam.y, beam.z] {
                    assert!(c.is_finite() && c > 0.0, "{id} beam component {c}");
                }
                assert!(lift.is_finite() && lift >= 0.0, "{id} lift {lift}");
                assert_eq!(scale, loot_highlight_scale_for(id, true, t));
                assert_eq!(beam, loot_highlight_beam_scale_for(id, true, t));
                assert_eq!(lift, loot_highlight_lift_for(id, true, t));
                if matches!(id, "rifle" | "" | "railgun") {
                    assert!(
                        (scale - loot_highlight_scale_at(true, t)).abs() < 1e-6,
                        "{id} t={t}: scale {scale} != uniform"
                    );
                    assert!(
                        (beam - loot_highlight_beam_scale_at(true, t)).length() < 1e-6,
                        "{id} t={t}: beam {beam:?} != uniform"
                    );
                    assert!(
                        (lift - loot_highlight_lift(true, t)).abs() < 1e-6,
                        "{id} t={t}: lift {lift} != uniform"
                    );
                }
            }
            // Non-finite t for the highlighted slot yields the static bases.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    loot_highlight_scale_for(id, true, bad),
                    LOOT_HIGHLIGHT_SCALE
                );
                assert_eq!(
                    loot_highlight_beam_scale_for(id, true, bad),
                    LOOT_HIGHLIGHT_BEAM_SCALE
                );
                assert_eq!(
                    loot_highlight_lift_for(id, true, bad),
                    LOOT_HIGHLIGHT_LIFT_M
                );
                assert_eq!(loot_highlight_scale_for(id, false, bad), 1.0);
                assert_eq!(loot_highlight_beam_scale_for(id, false, bad), Vec3::ONE);
                assert_eq!(loot_highlight_lift_for(id, false, bad), 0.0);
            }
        }

        // Sniper crest: slowest, deepest breath (amp 1.25) hits +10%.
        let sniper_crest_t = std::f32::consts::FRAC_PI_2 / (rate * 0.7);
        let crest_amp = amp * 1.25;
        let sniper_crest_scale = loot_highlight_scale_for("sniper", true, sniper_crest_t);
        assert!(
            (sniper_crest_scale - LOOT_HIGHLIGHT_SCALE * (1.0 + crest_amp)).abs() < 1e-4,
            "sniper crest scale {sniper_crest_scale}"
        );
        let sniper_crest_beam = loot_highlight_beam_scale_for("sniper", true, sniper_crest_t);
        assert!(
            (sniper_crest_beam - LOOT_HIGHLIGHT_BEAM_SCALE * (1.0 + crest_amp)).length() < 1e-4,
            "sniper crest beam {sniper_crest_beam:?}"
        );
        let sniper_crest_lift = loot_highlight_lift_for("sniper", true, sniper_crest_t);
        assert!(
            (sniper_crest_lift - 2.0 * LOOT_HIGHLIGHT_LIFT_M).abs() < 1e-4,
            "sniper crest lift {sniper_crest_lift}"
        );
        // Sniper trough (3*pi/2 at its own slow tempo): lift collapses to ~0
        // and scale dips by the same depth.
        let sniper_trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / (rate * 0.7);
        let sniper_trough_lift = loot_highlight_lift_for("sniper", true, sniper_trough_t);
        assert!(
            sniper_trough_lift.abs() < 1e-4,
            "sniper trough lift {sniper_trough_lift}"
        );
        let sniper_trough_scale = loot_highlight_scale_for("sniper", true, sniper_trough_t);
        assert!(
            (sniper_trough_scale - LOOT_HIGHLIGHT_SCALE * (1.0 - crest_amp)).abs() < 1e-4,
            "sniper trough scale {sniper_trough_scale}"
        );
        // SMG crest: quickest, shallowest breath (amp 0.8) hits +6.4%.
        let smg_crest_t = std::f32::consts::FRAC_PI_2 / (rate * 1.3);
        let smg_crest_scale = loot_highlight_scale_for("smg", true, smg_crest_t);
        assert!(
            (smg_crest_scale - LOOT_HIGHLIGHT_SCALE * (1.0 + amp * 0.8)).abs() < 1e-4,
            "smg crest scale {smg_crest_scale}"
        );
        let rifle_crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let rifle_crest_scale = loot_highlight_scale_for("rifle", true, rifle_crest_t);
        // Peak glow ordering: sniper (deepest, +10%) > rifle baseline (+8%)
        // > SMG (quickest but shallowest, +6.4%).
        assert!(
            sniper_crest_scale > rifle_crest_scale,
            "sniper crest {sniper_crest_scale} should be deeper than rifle {rifle_crest_scale}"
        );
        assert!(
            smg_crest_scale < sniper_crest_scale,
            "smg crest {smg_crest_scale} should be shallower than sniper {sniper_crest_scale}"
        );
        assert!(
            smg_crest_scale < rifle_crest_scale,
            "smg crest {smg_crest_scale} should be shallower than rifle {rifle_crest_scale}"
        );
    }

    #[test]
    fn loot_highlight_pulse_for_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::PI;
        let rate_base = LOOT_HIGHLIGHT_PULSE_RATE;
        let amp_base = LOOT_HIGHLIGHT_PULSE_AMP;
        let ids = ["sniper", "shotgun", "lmg", "smg", "rifle", ""];
        for id in ids {
            let rate = rate_base * loot_highlight_rate_scale(id);
            let amp = amp_base * loot_highlight_amp_scale(id);
            let t_crest = PI / 2.0 / rate;
            let t_trough = 3.0 * PI / 2.0 / rate;
            let t_cross = PI / rate;
            let crest = loot_highlight_pulse_for_eased(id, t_crest);
            let trough = loot_highlight_pulse_for_eased(id, t_trough);
            let cross = loot_highlight_pulse_for_eased(id, t_cross);
            // Exact values match legacy at crest/trough/crossing.
            assert!(
                (crest - loot_highlight_pulse_for(id, t_crest)).abs() < 1e-5,
                "{id}: eased crest {crest} != legacy {}",
                loot_highlight_pulse_for(id, t_crest)
            );
            assert!(
                (crest - amp).abs() < 1e-5,
                "{id}: eased crest {crest} != {amp}"
            );
            assert!(
                (trough - loot_highlight_pulse_for(id, t_trough)).abs() < 1e-5,
                "{id}: eased trough {trough} != legacy {}",
                loot_highlight_pulse_for(id, t_trough)
            );
            assert!(
                (trough + amp).abs() < 1e-5,
                "{id}: eased trough {trough} != -{amp}"
            );
            assert!(
                (cross - loot_highlight_pulse_for(id, t_cross)).abs() < 1e-5,
                "{id}: eased crossing {cross} != legacy {}",
                loot_highlight_pulse_for(id, t_cross)
            );
            assert!(cross.abs() < 1e-6, "{id}: eased crossing {cross} != 0.0");
            // Upper shoulder: faster rise makes the eased pulse more extreme
            // than the raw sine, still bounded by the amplitude.
            let t_upper = PI / 4.0 / rate;
            let eased_upper = loot_highlight_pulse_for_eased(id, t_upper);
            let raw_upper = loot_highlight_pulse_for(id, t_upper);
            assert!(
                eased_upper > raw_upper && eased_upper <= amp,
                "{id}: eased upper {eased_upper} not in ({raw_upper}, {amp}]"
            );
            // Lower shoulder: faster fall makes the eased pulse more negative
            // than the raw sine, still bounded below by -amp.
            let t_lower = 7.0 * PI / 4.0 / rate;
            let eased_lower = loot_highlight_pulse_for_eased(id, t_lower);
            let raw_lower = loot_highlight_pulse_for(id, t_lower);
            assert!(
                eased_lower < raw_lower && eased_lower >= -amp,
                "{id}: eased lower {eased_lower} not in [-{amp}, {raw_lower})"
            );
            // Non-finite time yields the resting 0.0 fallback.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    loot_highlight_pulse_for_eased(id, bad),
                    0.0,
                    "{id}: non-finite t {bad} must yield 0.0"
                );
            }
            // Sweep 0..=100: finite, bounded by the per-weapon amplitude and
            // deterministic.
            for i in 0..=100 {
                let t = i as f32;
                let p = loot_highlight_pulse_for_eased(id, t);
                assert!(p.is_finite(), "{id} t={t}: eased pulse {p} not finite");
                assert!(
                    p.abs() <= amp + 1e-5,
                    "{id} t={t}: eased pulse {p} exceeds bound {amp}"
                );
                assert_eq!(
                    p,
                    loot_highlight_pulse_for_eased(id, t),
                    "{id} t={t}: not deterministic"
                );
            }
            // Weapon-agnostic parity: rifle and empty ids reproduce a direct
            // smoothstep transform of the uniform legacy phase.
            if matches!(id, "rifle" | "") {
                for i in 0..=40 {
                    let t = i as f32 * 0.137;
                    let raw_unit = (t * rate_base).sin();
                    let w = (0.5 + 0.5 * raw_unit).clamp(0.0, 1.0);
                    let e = w * w * (3.0 - 2.0 * w);
                    let expected = (2.0 * e - 1.0) * amp_base;
                    let got = loot_highlight_pulse_for_eased(id, t);
                    assert!(
                        (got - expected).abs() < 1e-6,
                        "{id} t={t}: eased {got} != direct smoothstep {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn loot_highlight_lift_scale_beam_eased_bounds_and_guards() {
        use std::f32::consts::PI;
        let rate_base = LOOT_HIGHLIGHT_PULSE_RATE;
        let amp_base = LOOT_HIGHLIGHT_PULSE_AMP;
        let lift_base = LOOT_HIGHLIGHT_LIFT_M;
        let ids = ["sniper", "shotgun", "lmg", "smg", "rifle", ""];
        for id in ids {
            let rate = rate_base * loot_highlight_rate_scale(id);
            let amp = amp_base * loot_highlight_amp_scale(id);
            let scale_base = loot_highlight_scale(true);
            let beam_base = loot_highlight_beam_scale(true);
            // Non-highlighted slots never move, scale or widen, even for
            // non-finite times.
            for t in [0.0, 0.3, 1.7, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    loot_highlight_lift_for_eased(id, false, t),
                    0.0,
                    "{id} t={t}: non-highlighted eased lift must be 0.0"
                );
                assert_eq!(
                    loot_highlight_scale_for_eased(id, false, t),
                    1.0,
                    "{id} t={t}: non-highlighted eased scale must be 1.0"
                );
                assert_eq!(
                    loot_highlight_beam_scale_for_eased(id, false, t),
                    Vec3::ONE,
                    "{id} t={t}: non-highlighted eased beam must be Vec3::ONE"
                );
            }
            let t_crest = PI / 2.0 / rate;
            let t_trough = 3.0 * PI / 2.0 / rate;
            let t_cross = PI / rate;
            // Crest: lift 2*LIFT, scale/beam at +amp.
            assert!(
                (loot_highlight_lift_for_eased(id, true, t_crest) - 2.0 * lift_base).abs() < 1e-5,
                "{id}: eased crest lift != 2*LIFT"
            );
            assert!(
                (loot_highlight_scale_for_eased(id, true, t_crest) - scale_base * (1.0 + amp))
                    .abs()
                    < 1e-5,
                "{id}: eased crest scale != base*(1+amp)"
            );
            let beam_crest = loot_highlight_beam_scale_for_eased(id, true, t_crest);
            let beam_crest_expected = beam_base * (1.0 + amp);
            for (got, want) in [
                (beam_crest.x, beam_crest_expected.x),
                (beam_crest.y, beam_crest_expected.y),
                (beam_crest.z, beam_crest_expected.z),
            ] {
                assert!(
                    (got - want).abs() < 1e-5,
                    "{id}: eased crest beam {got} != {want}"
                );
            }
            // Trough: lift ~0, scale/beam at -amp.
            assert!(
                loot_highlight_lift_for_eased(id, true, t_trough).abs() < 1e-5,
                "{id}: eased trough lift != 0"
            );
            assert!(
                (loot_highlight_scale_for_eased(id, true, t_trough) - scale_base * (1.0 - amp))
                    .abs()
                    < 1e-5,
                "{id}: eased trough scale != base*(1-amp)"
            );
            let beam_trough = loot_highlight_beam_scale_for_eased(id, true, t_trough);
            let beam_trough_expected = beam_base * (1.0 - amp);
            for (got, want) in [
                (beam_trough.x, beam_trough_expected.x),
                (beam_trough.y, beam_trough_expected.y),
                (beam_trough.z, beam_trough_expected.z),
            ] {
                assert!(
                    (got - want).abs() < 1e-5,
                    "{id}: eased trough beam {got} != {want}"
                );
            }
            // Zero crossing: static bases.
            assert!(
                (loot_highlight_lift_for_eased(id, true, t_cross) - lift_base).abs() < 1e-5,
                "{id}: eased crossing lift != LIFT"
            );
            assert!(
                (loot_highlight_scale_for_eased(id, true, t_cross) - scale_base).abs() < 1e-5,
                "{id}: eased crossing scale != base"
            );
            let beam_cross = loot_highlight_beam_scale_for_eased(id, true, t_cross);
            for (got, want) in [
                (beam_cross.x, beam_base.x),
                (beam_cross.y, beam_base.y),
                (beam_cross.z, beam_base.z),
            ] {
                assert!(
                    (got - want).abs() < 1e-5,
                    "{id}: eased crossing beam {got} != {want}"
                );
            }
            // Non-finite t for highlighted slots yields the static bases.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    loot_highlight_lift_for_eased(id, true, bad),
                    LOOT_HIGHLIGHT_LIFT_M
                );
                assert_eq!(
                    loot_highlight_scale_for_eased(id, true, bad),
                    loot_highlight_scale(true)
                );
                assert_eq!(
                    loot_highlight_beam_scale_for_eased(id, true, bad),
                    loot_highlight_beam_scale(true)
                );
            }
            // Shoulders: eased values are more extreme than legacy ones while
            // staying inside the same bounds.
            let t_upper = PI / 4.0 / rate;
            assert!(
                loot_highlight_lift_for_eased(id, true, t_upper)
                    > loot_highlight_lift_for(id, true, t_upper),
                "{id}: eased upper lift not above legacy"
            );
            assert!(
                loot_highlight_scale_for_eased(id, true, t_upper)
                    > loot_highlight_scale_for(id, true, t_upper),
                "{id}: eased upper scale not above legacy"
            );
            let beam_upper_eased = loot_highlight_beam_scale_for_eased(id, true, t_upper);
            let beam_upper_legacy = loot_highlight_beam_scale_for(id, true, t_upper);
            assert!(
                beam_upper_eased.x > beam_upper_legacy.x
                    && beam_upper_eased.y > beam_upper_legacy.y
                    && beam_upper_eased.z > beam_upper_legacy.z,
                "{id}: eased upper beam {beam_upper_eased:?} not above legacy {beam_upper_legacy:?}"
            );
            let t_lower = 7.0 * PI / 4.0 / rate;
            assert!(
                loot_highlight_lift_for_eased(id, true, t_lower)
                    < loot_highlight_lift_for(id, true, t_lower),
                "{id}: eased lower lift not below legacy"
            );
            assert!(
                loot_highlight_scale_for_eased(id, true, t_lower)
                    < loot_highlight_scale_for(id, true, t_lower),
                "{id}: eased lower scale not below legacy"
            );
            let beam_lower_eased = loot_highlight_beam_scale_for_eased(id, true, t_lower);
            let beam_lower_legacy = loot_highlight_beam_scale_for(id, true, t_lower);
            assert!(
                beam_lower_eased.x < beam_lower_legacy.x
                    && beam_lower_eased.y < beam_lower_legacy.y
                    && beam_lower_eased.z < beam_lower_legacy.z,
                "{id}: eased lower beam {beam_lower_eased:?} not below legacy {beam_lower_legacy:?}"
            );
            // Sweep 0..=100: bounded, componentwise positive and deterministic.
            let scale_min = scale_base * (1.0 - amp);
            let scale_max = scale_base * (1.0 + amp);
            let beam_min = beam_base * (1.0 - amp);
            let beam_max = beam_base * (1.0 + amp);
            for i in 0..=100 {
                let t = i as f32;
                let lift = loot_highlight_lift_for_eased(id, true, t);
                assert!(
                    lift.is_finite() && (0.0..=2.0 * lift_base).contains(&lift),
                    "{id} t={t}: eased lift {lift} out of [0, 2*LIFT]"
                );
                assert_eq!(lift, loot_highlight_lift_for_eased(id, true, t));
                let scale = loot_highlight_scale_for_eased(id, true, t);
                assert!(
                    scale.is_finite()
                        && scale > 0.0
                        && (scale_min - 1e-5..=scale_max + 1e-5).contains(&scale),
                    "{id} t={t}: eased scale {scale} out of [{scale_min}, {scale_max}]"
                );
                assert_eq!(scale, loot_highlight_scale_for_eased(id, true, t));
                let beam = loot_highlight_beam_scale_for_eased(id, true, t);
                for ((c, lo), hi) in [
                    (beam.x, beam_min.x),
                    (beam.y, beam_min.y),
                    (beam.z, beam_min.z),
                ]
                .into_iter()
                .zip([beam_max.x, beam_max.y, beam_max.z])
                {
                    assert!(
                        c.is_finite() && c > 0.0 && (lo - 1e-5..=hi + 1e-5).contains(&c),
                        "{id} t={t}: eased beam component {c} out of [{lo}, {hi}]"
                    );
                }
                assert_eq!(beam, loot_highlight_beam_scale_for_eased(id, true, t));
            }
        }
    }

    #[test]
    fn loot_highlight_eased_parity_and_shimmer_unchanged() {
        use std::f32::consts::PI;
        let rate_base = LOOT_HIGHLIGHT_PULSE_RATE;
        let amp_base = LOOT_HIGHLIGHT_PULSE_AMP;
        let ids = ["sniper", "shotgun", "lmg", "smg", "rifle"];
        for id in ids {
            let rate = rate_base * loot_highlight_rate_scale(id);
            let amp = amp_base * loot_highlight_amp_scale(id);
            for k in 0..=8 {
                // Crest / trough / crossing across successive periods.
                let period = 2.0 * PI / rate;
                let offset = k as f32 * period;
                let t_crest = offset + PI / 2.0 / rate;
                let t_trough = offset + 3.0 * PI / 2.0 / rate;
                let t_cross = offset + PI / rate;
                for t in [t_crest, t_trough, t_cross] {
                    let eased = loot_highlight_pulse_for_eased(id, t);
                    let legacy = loot_highlight_pulse_for(id, t);
                    assert!(
                        (eased - legacy).abs() < 1e-4,
                        "{id} t={t}: eased pulse {eased} != legacy {legacy}"
                    );
                    assert!(eased.is_finite() && eased.abs() <= amp + 1e-5);
                }
                assert!((loot_highlight_pulse_for_eased(id, t_crest) - amp).abs() < 1e-4);
                assert!((loot_highlight_pulse_for_eased(id, t_trough) + amp).abs() < 1e-4);
                assert!(loot_highlight_pulse_for_eased(id, t_cross).abs() < 1e-4);
            }
            // Legacy `loot_beam_scale_for` composition stays untouched and the
            // per-weapon shimmer values remain in their documented bounds.
            let weapon = loot_beam_weapon_scale(id);
            for t in [0.0, 0.2, 0.55, 1.3, 3.9] {
                for highlighted in [false, true] {
                    let legacy_beam = loot_beam_scale_for(id, highlighted, t);
                    let expected = loot_highlight_beam_scale_for(id, highlighted, t) * weapon;
                    assert_eq!(
                        legacy_beam, expected,
                        "{id} t={t}: legacy beam composition changed"
                    );
                }
                for phase in [0.0, 0.5, 1.8] {
                    let s = loot_beam_shimmer_for(id, t, phase);
                    assert!(
                        s.is_finite()
                            && (1.0 - LOOT_BEAM_SHIMMER_AMP - 1e-6
                                ..=1.0 + LOOT_BEAM_SHIMMER_AMP + 1e-6)
                                .contains(&s),
                        "{id} t={t} phase={phase}: shimmer {s} out of bounds"
                    );
                    assert_eq!(
                        s,
                        loot_beam_shimmer_for(id, t, phase),
                        "{id}: shimmer not deterministic"
                    );
                }
            }
        }
    }
}
