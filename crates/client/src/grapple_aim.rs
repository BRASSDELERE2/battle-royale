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
//! It pulses in size at runtime via the cubic smoothstep-eased
//! [`grapple_aim_marker_scale_eased`] at [`GRAPPLE_AIM_PULSE_RATE`] with
//! amplitude [`GRAPPLE_AIM_PULSE_AMP`] (zero slope at the crest and trough,
//! matching the legacy raw sine [`grapple_aim_marker_scale`] at the peaks and
//! zero crossings; the legacy helper stays unchanged for compatibility and
//! tests) and slowly spins about Y for readability. In sync with that scale
//! pulse, the
//! additive base and emissive colours breathe from warm gold toward a
//! brighter warm-white peak via the cubic smoothstep-eased
//! [`grapple_aim_glow_eased`] at runtime (both driven by the same sine phase,
//! with zero slope at the crest and trough, faster shoulders, and parity with
//! the legacy raw [`grapple_aim_glow`] at the crest, trough and zero
//! crossings; the legacy raw helper stays unchanged for compatibility and
//! tests), so the marker shimmers more readably against grappleable
//! surfaces. On the first frame it appears for a new aim anchor it also plays
//! a brief one-shot scale pop ([`grapple_aim_appear_pop_eased`]): 1.30x
//! settling quadratically (`1.0 + AMP * (1 - t)^2`) back to rest over
//! [`GRAPPLE_AIM_APPEAR_POP_S`] (0.16 s), multiplied into the pulse scale,
//! restarted when the aim moves to a different anchor or after the marker was
//! hidden and reappears. In sync with that scale pop, the marker's additive
//! base and emissive colours also flash by up to 1.35x via
//! [`grapple_aim_appear_glow_eased`] (fractional amplitude
//! [`GRAPPLE_AIM_APPEAR_GLOW_AMP`] = 0.35), settling on the same quadratic
//! `rest * rest` curve to 1.0 over the same [`GRAPPLE_AIM_APPEAR_POP_S`]
//! window. The legacy linear helpers [`grapple_aim_appear_pop`] and
//! [`grapple_aim_appear_glow`] stay unchanged for compatibility and tests,
//! while the runtime uses the eased ones. On first appearing for a new aim
//! anchor it also twirls in with a brief spin-in boost: the steady Y spin
//! receives an extra cumulative angle from the pure guarded
//! [`grapple_aim_appear_spin_boost_eased`] helper rising with the cubic
//! smoothstep `s = u * u * (3 - 2 * u)` (u =
//! `(age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0, 1.0)`) from 0.0 to
//! [`GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD`] (1.2 rad) over the same
//! [`GRAPPLE_AIM_APPEAR_POP_S`] (0.16 s) window — zero extra angular speed at
//! both the start and the window end so the twirl blends smoothly into the
//! steady Y spin, with the 0.5 midpoint giving half the total extra angle —
//! then keeps that phase offset; non-finite age returns 0.0 and the angle
//! stays bounded 0.0..=1.2 rad. The legacy ease-out quadratic helper
//! [`grapple_aim_appear_spin_boost`] stays unchanged for compatibility and
//! tests, while the runtime uses the eased one. It never casts or receives shadows
//! (`NotShadowCaster`, `NotShadowReceiver`) and is never frustum-culled
//! (`NoFrustumCulling`) because its scale changes every frame.
//!
//! Pooling: a single entity ([`GrappleAimMarker`]) is spawned once at Startup
//! hidden; the Update system only mutates its `Transform`, `Visibility` and
//! the shared material's base/emissive colour, so the entity count is
//! constant and cannot leak.
//!
//! Attached anchor marker: while the grapple is actually attached (rope out,
//! player being pulled) the aim marker is hidden, so a second pooled
//! octahedron ([`GrappleAnchorMarker`], spawned once at Startup hidden) marks
//! `local.state.grapple.anchor` in the world. It is visible only during a
//! live match (`lobby_state == 2`) with an alive local player, while
//! `local.state.grapple.phase == GrapplePhase::Attached` and the anchor is
//! finite (see [`grapple_anchor_visible`]), and hidden otherwise. It reuses
//! the same unit octahedron mesh and is lifted toward the eye by
//! [`GRAPPLE_AIM_OFFSET_M`] with [`grapple_aim_marker_pos`] so it never
//! z-fights the anchor surface. To read distinctly from the warm-gold aim
//! marker and the warm-orange rope, it uses a cool cyan/ice-blue glow
//! (the cubic smoothstep-eased [`grapple_anchor_glow_eased`] at runtime, with
//! zero slope at the crest and trough, faster shoulders, and parity with the
//! legacy raw [`grapple_anchor_glow`] at the crest, trough and zero crossings;
//! the legacy raw helper stays unchanged for compatibility and tests) with a
//! slower, calmer size pulse
//! ([`grapple_anchor_marker_scale_eased`] at runtime, a cubic smoothstep-eased
//! curve with zero slope at the crest and trough, matching the legacy raw sine
//! [`grapple_anchor_marker_scale`] at the peaks and zero crossings while the
//! legacy helper stays unchanged for compatibility and tests; larger at rest
//! via [`GRAPPLE_ANCHOR_MARKER_SIZE_M`]) and a slow reverse spin about Y. When it
//! first appears for a new anchor it pops in larger (1.35x via
//! [`grapple_anchor_attach_pop_eased`]) and settles quadratically
//! (`1.0 + AMP * (1 - t)^2`) back to rest over
//! [`GRAPPLE_ANCHOR_ATTACH_POP_S`], multiplied into the pulse scale, so a
//! fresh attach reads clearly even mid-pulse. In sync with that scale pop,
//! the cyan additive base and emissive colours also flash by up to 1.35x via
//! [`grapple_anchor_attach_glow_eased`] (fractional amplitude
//! [`GRAPPLE_ANCHOR_ATTACH_GLOW_AMP`] = 0.35), settling on the same quadratic
//! `rest * rest` curve to 1.0 over the same [`GRAPPLE_ANCHOR_ATTACH_POP_S`]
//! window. The legacy linear helpers [`grapple_anchor_attach_pop`] and
//! [`grapple_anchor_attach_glow`] stay unchanged for compatibility and tests,
//! while the runtime uses the eased ones. The fresh attach also
//! plays a brief damped wobble tilt via the pure guarded
//! [`grapple_anchor_attach_wobble_eased`] helper returning `(tilt_x, tilt_z)`
//! radians with X amplitude [`GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD`] (0.35
//! rad) and Z amplitude that times [`GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE`]
//! (0.6) at [`GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S`] (22 rad/s). The
//! runtime uses the eased quadratic envelope `decay = (1 - t)^2` over
//! [`GRAPPLE_ANCHOR_ATTACH_POP_S`] with the same phase, amplitudes and window:
//! it rings down faster right after attach and feathers to rest with zero
//! slope at the window end. The legacy linear helper
//! [`grapple_anchor_attach_wobble`] (envelope `1 - t`) stays unchanged for
//! compatibility and tests. The tilt is layered as extra X/Z rotation on top
//! of the reverse Y spin in `update_grapple_anchor` so the anchor rocks and
//! rings down as it pops in; non-finite or expired ages return (0.0, 0.0) so
//! the resting rotation equals the plain Y spin.
//! A fresh attach also twirls the marker in with a spin-in boost: the steady
//! reverse Y spin receives an extra cumulative angle from the pure guarded
//! [`grapple_anchor_attach_spin_boost_eased`] helper rising with the cubic
//! smoothstep `s = u * u * (3 - 2 * u)` (u =
//! `(age / GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0)`) from 0.0 to
//! [`GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD`] (1.2 rad) over the same
//! [`GRAPPLE_ANCHOR_ATTACH_POP_S`] (0.22 s) window — zero extra angular speed
//! at both the start and the window end so the twirl blends smoothly into the
//! steady reverse Y spin, with the 0.5 midpoint giving half the total extra
//! angle — then keeps that phase offset; non-finite age returns 0.0 and the
//! angle stays bounded 0.0..=1.2 rad. The legacy ease-out quadratic helper
//! [`grapple_anchor_attach_spin_boost`] stays unchanged for compatibility and
//! tests, while the runtime uses the eased one.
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
use shared::movement::GrapplePhase;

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
/// Base sRGB colour of the marker material at the trough of the glow pulse.
const GRAPPLE_AIM_BASE_RGB: [f32; 3] = [1.0, 0.85, 0.35];
/// Bright warm-white sRGB peak colour of the marker material at the crest of
/// the glow pulse.
const GRAPPLE_AIM_GLOW_RGB: [f32; 3] = [1.0, 0.96, 0.68];
/// Base emissive sRGB colour of the marker material at the trough.
const GRAPPLE_AIM_BASE_EMISSIVE: [f32; 3] = [1.6, 1.2, 0.4];
/// Bright warm-white emissive sRGB peak colour at the crest.
const GRAPPLE_AIM_GLOW_EMISSIVE: [f32; 3] = [2.2, 1.75, 0.8];

/// Duration (seconds) of the one-shot appearance scale pop on the grapple
/// aim marker: the pop factor starts at `1.0 + GRAPPLE_AIM_APPEAR_POP_AMP`
/// and decays linearly back to `1.0` over this window (snappier than the
/// attached-anchor pop window [`GRAPPLE_ANCHOR_ATTACH_POP_S`]).
pub const GRAPPLE_AIM_APPEAR_POP_S: f32 = 0.16;
/// Fractional extra scale at the instant the aim marker appears for a new
/// aim anchor: peak pop factor is `1.0 + AMP` (1.30, slightly subtler than
/// the attached-anchor pop [`GRAPPLE_ANCHOR_ATTACH_POP_AMP`]).
pub const GRAPPLE_AIM_APPEAR_POP_AMP: f32 = 0.30;
/// Fractional extra glow brightness at the instant the grapple aim marker
/// appears for a new aim anchor: the glow boost factor is `1.0 + AMP`
/// (1.35x on the additive base and emissive colours), decaying linearly
/// back to 1.0 over [`GRAPPLE_AIM_APPEAR_POP_S`] in sync with the scale pop.
pub const GRAPPLE_AIM_APPEAR_GLOW_AMP: f32 = 0.35;
/// Extra cumulative spin angle (radians) the grapple aim marker accrues
/// while it twirls in on first appearing for a new aim anchor: the steady Y
/// spin gets a cubic smoothstep boost from 0 up to this many radians over
/// [`GRAPPLE_AIM_APPEAR_POP_S`] via [`grapple_aim_appear_spin_boost_eased`]
/// (zero extra angular speed at the start and the window end, so the twirl
/// blends smoothly into the steady Y spin; the 0.5 midpoint gives half the
/// total extra angle), then keeps that phase offset. The legacy ease-out
/// quadratic [`grapple_aim_appear_spin_boost`] stays for compatibility and
/// tests.
pub const GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD: f32 = 1.2;

/// Uniform attached-anchor marker size in metres at zero pulse (slightly
/// larger than the aim marker).
pub const GRAPPLE_ANCHOR_MARKER_SIZE_M: f32 = 0.15;
/// Angular pulse rate (rad/s) of the attached-anchor marker scale: slower and
/// calmer than [`GRAPPLE_AIM_PULSE_RATE`].
pub const GRAPPLE_ANCHOR_PULSE_RATE: f32 = 3.2;
/// Fractional pulse amplitude of the attached-anchor marker: scale swings
/// between `GRAPPLE_ANCHOR_MARKER_SIZE_M * (1 - AMP)` and `* (1 + AMP)`.
pub const GRAPPLE_ANCHOR_PULSE_AMP: f32 = 0.12;
/// Duration (seconds) of the fresh-attach scale pop on the attached-anchor
/// marker: the pop factor starts at `1.0 + GRAPPLE_ANCHOR_ATTACH_POP_AMP` and
/// decays linearly back to `1.0` over this window.
pub const GRAPPLE_ANCHOR_ATTACH_POP_S: f32 = 0.22;
/// Fractional extra scale at the instant the attached-anchor marker appears
/// for a new anchor: peak pop factor is `1.0 + AMP` (1.35).
pub const GRAPPLE_ANCHOR_ATTACH_POP_AMP: f32 = 0.35;
/// Fractional extra glow brightness at the instant the attached-anchor marker
/// appears for a new anchor: the glow boost factor is `1.0 + AMP` (1.35x on
/// the additive base and emissive colours), decaying linearly back to 1.0
/// over [`GRAPPLE_ANCHOR_ATTACH_POP_S`] in sync with the attach scale pop.
pub const GRAPPLE_ANCHOR_ATTACH_GLOW_AMP: f32 = 0.35;
/// Extra cumulative spin angle (radians) the attached-anchor marker accrues
/// while it twirls in on a fresh attach: the steady reverse Y spin gets a
/// cubic smoothstep boost from 0 up to this many radians over
/// [`GRAPPLE_ANCHOR_ATTACH_POP_S`] via
/// [`grapple_anchor_attach_spin_boost_eased`] (zero extra angular speed at the
/// start and the window end, so the twirl blends smoothly into the steady
/// reverse Y spin; the 0.5 midpoint gives half the total extra angle), then
/// keeps that phase offset. The legacy ease-out quadratic
/// [`grapple_anchor_attach_spin_boost`] stays for compatibility and tests.
pub const GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD: f32 = 1.2;
/// Peak tilt amplitude (radians) of the brief damped attach wobble played by
/// the attached-anchor marker right after a fresh grapple attach: the X-axis
/// tilt swings up to this amplitude and the Z-axis tilt up to
/// `GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE` times it. The runtime uses the
/// eased quadratic envelope of [`grapple_anchor_attach_wobble_eased`]
/// (`decay = (1 - t)^2`, zero slope at the window end) over
/// [`GRAPPLE_ANCHOR_ATTACH_POP_S`]; the legacy linear
/// [`grapple_anchor_attach_wobble`] stays for compatibility and tests.
pub const GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD: f32 = 0.35;
/// Fraction of [`GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD`] used by the Z-axis
/// attach wobble tilt so the two axes rock out of phase by different
/// amounts.
pub const GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE: f32 = 0.6;
/// Angular rate (radians per second) of the damped attach wobble oscillation
/// (~0.29 s per full cycle at 22 rad/s, much quicker than the 0.22 s attach
/// pop window so the anchor visibly rocks and rings down as it pops in).
/// Shared by both [`grapple_anchor_attach_wobble_eased`] (used at runtime)
/// and the legacy linear [`grapple_anchor_attach_wobble`].
pub const GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S: f32 = 22.0;
/// Y-axis spin rate (rad/s) of the attached-anchor marker: slow reverse spin
/// to distinguish it from [`GRAPPLE_AIM_SPIN_RATE`].
const GRAPPLE_ANCHOR_SPIN_RATE: f32 = -1.2;
/// Base sRGB colour of the attached-anchor marker at the trough: cool cyan.
/// Contrasts with the warm-gold aim marker and the warm-orange rope.
const GRAPPLE_ANCHOR_BASE_RGB: [f32; 3] = [0.45, 0.85, 1.0];
/// Bright ice-blue sRGB peak colour of the attached-anchor marker at the
/// crest of the glow pulse.
const GRAPPLE_ANCHOR_GLOW_RGB: [f32; 3] = [0.78, 0.96, 1.0];
/// Base emissive sRGB colour of the attached-anchor marker at the trough:
/// cool cyan/ice-blue glow so the anchor reads distinctly from the warm
/// effects.
const GRAPPLE_ANCHOR_BASE_EMISSIVE: [f32; 3] = [0.45, 1.1, 1.6];
/// Bright ice-blue emissive sRGB peak colour at the crest.
const GRAPPLE_ANCHOR_GLOW_EMISSIVE: [f32; 3] = [0.9, 1.7, 2.3];

/// Marker component on the single grapple aim marker entity.
#[derive(Component)]
pub struct GrappleAimMarker;

/// Marker component on the single pooled attached-anchor marker entity.
#[derive(Component)]
pub struct GrappleAnchorMarker;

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
#[allow(dead_code)] // legacy raw pulse helper kept for compatibility and tests; runtime uses grapple_aim_marker_scale_eased
pub fn grapple_aim_marker_scale(t: f32) -> f32 {
    if !t.is_finite() {
        return GRAPPLE_AIM_MARKER_SIZE_M;
    }
    GRAPPLE_AIM_MARKER_SIZE_M * (1.0 + GRAPPLE_AIM_PULSE_AMP * (t * GRAPPLE_AIM_PULSE_RATE).sin())
}

/// Eased marker uniform scale at time `t` seconds, used by
/// `update_grapple_aim` for the runtime idle breathing pulse: non-finite `t`
/// returns [`GRAPPLE_AIM_MARKER_SIZE_M`] exactly; otherwise
/// `r = sin(t * GRAPPLE_AIM_PULSE_RATE)`, `w = (0.5 + 0.5 * r).clamp(0.0,
/// 1.0)`, cubic smoothstep `e = w * w * (3.0 - 2.0 * w)`, signed eased
/// `s_e = 2.0 * e - 1.0`, returning `GRAPPLE_AIM_MARKER_SIZE_M * (1.0 +
/// GRAPPLE_AIM_PULSE_AMP * s_e)`. Smoothstep easing flattens the sine
/// shoulders so the pulse settles into the crest and trough with zero slope
/// (zero first derivative at both extremes) while matching the legacy raw
/// sine helper [`grapple_aim_marker_scale`] at the crest (`r = 1` ->
/// `SIZE * (1 + AMP)`), trough (`r = -1` -> `SIZE * (1 - AMP)`) and zero
/// crossings (`r = 0` -> `SIZE`); the upper shoulder is pulled toward the
/// crest and the lower shoulder toward the trough. The legacy raw helper
/// stays unchanged for compatibility and tests while the runtime uses this
/// eased one. Always finite and positive, bounded `SIZE * (1 - AMP)..=SIZE *
/// (1 + AMP)` (about 0.0902..=0.1298), periodic with period `TAU /
/// GRAPPLE_AIM_PULSE_RATE`, deterministic. Pure.
pub fn grapple_aim_marker_scale_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return GRAPPLE_AIM_MARKER_SIZE_M;
    }
    let r = (t * GRAPPLE_AIM_PULSE_RATE).sin();
    let w = (0.5 + 0.5 * r).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    let s_e = 2.0 * e - 1.0;
    GRAPPLE_AIM_MARKER_SIZE_M * (1.0 + GRAPPLE_AIM_PULSE_AMP * s_e)
}

/// Appearance scale factor for the grapple aim marker at `age` seconds
/// since the marker first appeared for the current aim anchor: `1.0` for
/// non-finite `age` or once `age >= GRAPPLE_AIM_APPEAR_POP_S`;
/// `1.0 + GRAPPLE_AIM_APPEAR_POP_AMP` (1.30) at `age <= 0.0`; otherwise
/// `1.0 + AMP * (1.0 - (age / S).clamp(0.0, 1.0))`, decaying linearly back
/// to rest. Bounded `1.0..=1.30`, finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear pop curve kept for compatibility and tests; runtime uses grapple_aim_appear_pop_eased
pub fn grapple_aim_appear_pop(age: f32) -> f32 {
    if !age.is_finite() || age >= GRAPPLE_AIM_APPEAR_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + GRAPPLE_AIM_APPEAR_POP_AMP;
    }
    let t = (age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0, 1.0);
    1.0 + GRAPPLE_AIM_APPEAR_POP_AMP * (1.0 - t)
}

/// Eased appearance scale factor for the grapple aim marker at `age` seconds
/// since the marker first appeared for the current aim anchor, used by the
/// runtime: `1.0` for non-finite `age` or once `age >=
/// GRAPPLE_AIM_APPEAR_POP_S` (0.16 s); `1.0 + GRAPPLE_AIM_APPEAR_POP_AMP`
/// (1.30) at `age <= 0.0`; otherwise `t = (age / S).clamp(0.0, 1.0)`,
/// `rest = 1.0 - t`, returning `1.0 + AMP * rest * rest` — a quadratic
/// ease-out settle from 1.30x back to 1.0 with zero slope at the window end.
/// Settles faster than the legacy linear [`grapple_aim_appear_pop`] inside
/// the window with equal endpoints (samples: t=0.25 -> 1.16875, t=0.5 ->
/// 1.075, t=0.75 -> 1.01875). Bounded `1.0..=1.30`, finite, non-increasing
/// with `age`, deterministic; pop and glow settle in lockstep via the shared
/// `rest * rest` shape. Pure.
pub fn grapple_aim_appear_pop_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= GRAPPLE_AIM_APPEAR_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + GRAPPLE_AIM_APPEAR_POP_AMP;
    }
    let t = (age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    1.0 + GRAPPLE_AIM_APPEAR_POP_AMP * rest * rest
}

/// Appearance glow multiplier for the grapple aim marker at `age` seconds
/// since the marker first appeared for the current aim anchor: `1.0` for
/// non-finite `age` or once `age >= GRAPPLE_AIM_APPEAR_POP_S`;
/// `1.0 + GRAPPLE_AIM_APPEAR_GLOW_AMP` (1.35) at `age <= 0.0`; otherwise
/// `1.0 + AMP * (1.0 - (age / S).clamp(0.0, 1.0))`, decaying linearly back
/// to rest in sync with [`grapple_aim_appear_pop`]. Bounded `1.0..=1.35`,
/// finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear glow curve kept for compatibility and tests; runtime uses grapple_aim_appear_glow_eased
pub fn grapple_aim_appear_glow(age: f32) -> f32 {
    if !age.is_finite() || age >= GRAPPLE_AIM_APPEAR_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + GRAPPLE_AIM_APPEAR_GLOW_AMP;
    }
    let t = (age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0, 1.0);
    1.0 + GRAPPLE_AIM_APPEAR_GLOW_AMP * (1.0 - t)
}

/// Eased appearance glow multiplier for the grapple aim marker at `age`
/// seconds since the marker first appeared for the current aim anchor, used
/// by the runtime: `1.0` for non-finite `age` or once `age >=
/// GRAPPLE_AIM_APPEAR_POP_S` (0.16 s); `1.0 + GRAPPLE_AIM_APPEAR_GLOW_AMP`
/// (1.35) at `age <= 0.0`; otherwise `t = (age / S).clamp(0.0, 1.0)`,
/// `rest = 1.0 - t`, returning `1.0 + AMP * rest * rest` — a quadratic
/// ease-out settle from 1.35x back to 1.0 with zero slope at the window end.
/// Settles faster than the legacy linear [`grapple_aim_appear_glow`] inside
/// the window with equal endpoints (samples: t=0.25 -> 1.196875, t=0.5 ->
/// 1.0875, t=0.75 -> 1.021875) and stays in lockstep with
/// [`grapple_aim_appear_pop_eased`] via the shared `rest * rest` shape.
/// Bounded `1.0..=1.35`, finite, non-increasing with `age`, deterministic.
/// Pure.
pub fn grapple_aim_appear_glow_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= GRAPPLE_AIM_APPEAR_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + GRAPPLE_AIM_APPEAR_GLOW_AMP;
    }
    let t = (age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    1.0 + GRAPPLE_AIM_APPEAR_GLOW_AMP * rest * rest
}

/// Cumulative extra spin angle (radians) accrued by the grapple aim marker
/// `age` seconds after it first appeared for the current aim anchor: exactly
/// 0.0 for non-finite `age` (safe fallback); otherwise
/// `u = (age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0, 1.0)` and returns
/// `GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD * u * (2.0 - u)`, an ease-out curve that
/// rises from 0.0 at age 0 (or younger) to `GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD`
/// (1.2 rad) at the end of [`GRAPPLE_AIM_APPEAR_POP_S`] (0.16 s) and stays
/// clamped at that phase offset for older ages. Its derivative
/// `2.0 * AMP * (1.0 - u) / S` starts at 15 rad/s of extra spin right at
/// appearance and tapers linearly to 0 at the window end, so the twirl joins
/// the steady Y spin smoothly. Always finite, bounded
/// `0.0..=GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD`, non-decreasing with `age`,
/// deterministic. Pure.
#[allow(dead_code)] // legacy quadratic grapple aim appear spin-boost curve kept for compatibility and tests; runtime uses grapple_aim_appear_spin_boost_eased
pub fn grapple_aim_appear_spin_boost(age: f32) -> f32 {
    if !age.is_finite() {
        return 0.0;
    }
    let u = (age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0, 1.0);
    GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD * u * (2.0 - u)
}

/// Eased cumulative extra spin angle (radians) accrued by the grapple aim
/// marker `age` seconds after it first appeared for the current aim anchor,
/// used by `update_grapple_aim`: exactly 0.0 for non-finite `age` (safe
/// fallback); otherwise `u = (age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0, 1.0)`,
/// `s = u * u * (3.0 - 2.0 * u)` (cubic smoothstep) and returns
/// `GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD * s`. Rises from 0.0 at age 0 (or younger)
/// to `GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD` (1.2 rad) at the end of
/// [`GRAPPLE_AIM_APPEAR_POP_S`] (0.16 s) and stays clamped at that phase
/// offset for older ages. Its derivative `6.0 * AMP * u * (1.0 - u) / S` is
/// zero at both the start and the window end, so the twirl blends smoothly
/// into the steady Y spin instead of kicking in abruptly; the 0.5 midpoint
/// gives half the total extra angle (samples: t=0.25 -> 0.15625 * AMP,
/// t=0.5 -> 0.5 * AMP, t=0.75 -> 0.84375 * AMP). Settles slower than the
/// legacy ease-out quadratic [`grapple_aim_appear_spin_boost`] inside the
/// window with equal endpoints. Always finite, bounded
/// `0.0..=GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD`, non-decreasing with `age`,
/// deterministic. Pure.
pub fn grapple_aim_appear_spin_boost_eased(age: f32) -> f32 {
    if !age.is_finite() {
        return 0.0;
    }
    let u = (age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0, 1.0);
    let s = u * u * (3.0 - 2.0 * u);
    GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD * s
}

/// Pulsing glow colours `(base_rgb, emissive_rgb)` for the grapple aim
/// marker at time `t`: `s = 0.5 + 0.5 * sin(t * GRAPPLE_AIM_PULSE_RATE)`
/// interpolates each channel from `GRAPPLE_AIM_BASE_*` (at s=0) to
/// `GRAPPLE_AIM_GLOW_*` (at s=1), in sync with the scale pulse. Non-finite
/// `t` returns the base colours (s = 0). Always finite; base and glow
/// components are positive.
#[allow(dead_code)] // legacy raw grapple glow helper kept for compatibility and tests; runtime uses grapple_aim_glow_eased
pub fn grapple_aim_glow(t: f32) -> ([f32; 3], [f32; 3]) {
    if !t.is_finite() {
        return (GRAPPLE_AIM_BASE_RGB, GRAPPLE_AIM_BASE_EMISSIVE);
    }
    let s = 0.5 + 0.5 * (t * GRAPPLE_AIM_PULSE_RATE).sin();
    let lerp = |base: [f32; 3], glow: [f32; 3]| {
        [
            base[0] + (glow[0] - base[0]) * s,
            base[1] + (glow[1] - base[1]) * s,
            base[2] + (glow[2] - base[2]) * s,
        ]
    };
    (
        lerp(GRAPPLE_AIM_BASE_RGB, GRAPPLE_AIM_GLOW_RGB),
        lerp(GRAPPLE_AIM_BASE_EMISSIVE, GRAPPLE_AIM_GLOW_EMISSIVE),
    )
}

/// Eased pulsing glow colours `(base_rgb, emissive_rgb)` for the grapple aim
/// marker at time `t`, used by `update_grapple_aim` for the runtime glow
/// pulse: non-finite `t` returns `(GRAPPLE_AIM_BASE_RGB,
/// GRAPPLE_AIM_BASE_EMISSIVE)` exactly; otherwise
/// `w = (0.5 + 0.5 * sin(t * GRAPPLE_AIM_PULSE_RATE)).clamp(0.0, 1.0)`,
/// cubic smoothstep `e = w * w * (3.0 - 2.0 * w)`, and each channel is
/// interpolated from `GRAPPLE_AIM_BASE_*` to `GRAPPLE_AIM_GLOW_*` by `e` for
/// both the base and emissive tuples. Smoothstep easing flattens the sine
/// shoulders so the glow settles into the crest and trough with zero slope
/// while matching the legacy raw sine helper [`grapple_aim_glow`] at the
/// crest (`e = 1` -> glow tuples), trough (`e = 0` -> base tuples) and zero
/// crossings (`e = 0.5` -> midpoint, including t = 0); the upper shoulder is
/// pulled toward the glow target and the lower shoulder toward the base. The
/// legacy raw helper stays unchanged for compatibility and tests while the
/// runtime uses this eased one. Always finite and positive, bounded per
/// channel between the base and glow values, periodic with period `TAU /
/// GRAPPLE_AIM_PULSE_RATE`, deterministic. Pure.
pub fn grapple_aim_glow_eased(t: f32) -> ([f32; 3], [f32; 3]) {
    if !t.is_finite() {
        return (GRAPPLE_AIM_BASE_RGB, GRAPPLE_AIM_BASE_EMISSIVE);
    }
    let w = (0.5 + 0.5 * (t * GRAPPLE_AIM_PULSE_RATE).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    let lerp = |base: [f32; 3], glow: [f32; 3]| {
        [
            base[0] + (glow[0] - base[0]) * e,
            base[1] + (glow[1] - base[1]) * e,
            base[2] + (glow[2] - base[2]) * e,
        ]
    };
    (
        lerp(GRAPPLE_AIM_BASE_RGB, GRAPPLE_AIM_GLOW_RGB),
        lerp(GRAPPLE_AIM_BASE_EMISSIVE, GRAPPLE_AIM_GLOW_EMISSIVE),
    )
}

/// Whether the attached-anchor marker may be shown: only during a live
/// match (`lobby_state == 2`), while the local player is `alive`, the
/// grapple `phase` is `GrapplePhase::Attached`, and `anchor` is finite.
pub fn grapple_anchor_visible(
    lobby_state: u8,
    alive: bool,
    phase: GrapplePhase,
    anchor: Vec3,
) -> bool {
    lobby_state == 2 && alive && phase == GrapplePhase::Attached && anchor.is_finite()
}

/// Attached-anchor marker uniform scale at time `t` seconds: a sine pulse
/// around [`GRAPPLE_ANCHOR_MARKER_SIZE_M`] with amplitude
/// [`GRAPPLE_ANCHOR_PULSE_AMP`] at [`GRAPPLE_ANCHOR_PULSE_RATE`].
/// Non-finite `t` returns the base size. Always finite and positive.
#[allow(dead_code)] // legacy raw pulse helper kept for compatibility and tests; runtime uses grapple_anchor_marker_scale_eased
pub fn grapple_anchor_marker_scale(t: f32) -> f32 {
    if !t.is_finite() {
        return GRAPPLE_ANCHOR_MARKER_SIZE_M;
    }
    GRAPPLE_ANCHOR_MARKER_SIZE_M
        * (1.0 + GRAPPLE_ANCHOR_PULSE_AMP * (t * GRAPPLE_ANCHOR_PULSE_RATE).sin())
}

/// Eased attached-anchor marker uniform scale at time `t` seconds, used by
/// `update_grapple_anchor` for the runtime idle breathing pulse: non-finite
/// `t` returns [`GRAPPLE_ANCHOR_MARKER_SIZE_M`] exactly; otherwise
/// `r = sin(t * GRAPPLE_ANCHOR_PULSE_RATE)`, `w = (0.5 + 0.5 * r).clamp(0.0,
/// 1.0)`, cubic smoothstep `e = w * w * (3.0 - 2.0 * w)`, signed eased
/// `s_e = 2.0 * e - 1.0`, returning `GRAPPLE_ANCHOR_MARKER_SIZE_M * (1.0 +
/// GRAPPLE_ANCHOR_PULSE_AMP * s_e)`. Smoothstep easing flattens the sine
/// shoulders so the pulse settles into the crest and trough with zero slope
/// (zero first derivative at both extremes) while matching the legacy raw
/// sine helper [`grapple_anchor_marker_scale`] at the crest (`r = 1` ->
/// `SIZE * (1 + AMP)`), trough (`r = -1` -> `SIZE * (1 - AMP)`) and zero
/// crossings (`r = 0` -> `SIZE`); the upper shoulder is pulled toward the
/// crest and the lower shoulder toward the trough. The legacy raw helper
/// stays unchanged for compatibility and tests while the runtime uses this
/// eased one. Always finite and positive, bounded `SIZE * (1 - AMP)..=SIZE *
/// (1 + AMP)` (0.132..=0.168), periodic with period `TAU /
/// GRAPPLE_ANCHOR_PULSE_RATE`, deterministic. Pure.
pub fn grapple_anchor_marker_scale_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return GRAPPLE_ANCHOR_MARKER_SIZE_M;
    }
    let r = (t * GRAPPLE_ANCHOR_PULSE_RATE).sin();
    let w = (0.5 + 0.5 * r).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    let s_e = 2.0 * e - 1.0;
    GRAPPLE_ANCHOR_MARKER_SIZE_M * (1.0 + GRAPPLE_ANCHOR_PULSE_AMP * s_e)
}

/// Fresh-attach scale factor for the attached-anchor marker at `age`
/// seconds since the current anchor appeared: `1.0` for non-finite `age`
/// or once `age >= GRAPPLE_ANCHOR_ATTACH_POP_S`; `1.0 +
/// GRAPPLE_ANCHOR_ATTACH_POP_AMP` (1.35) at `age <= 0.0`; otherwise
/// `1.0 + AMP * (1.0 - (age / S).clamp(0.0, 1.0))`, decaying linearly
/// back to rest. Bounded `1.0..=1.35`, finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear pop curve kept for compatibility and tests; runtime uses grapple_anchor_attach_pop_eased
pub fn grapple_anchor_attach_pop(age: f32) -> f32 {
    if !age.is_finite() || age >= GRAPPLE_ANCHOR_ATTACH_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + GRAPPLE_ANCHOR_ATTACH_POP_AMP;
    }
    let t = (age / GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0);
    1.0 + GRAPPLE_ANCHOR_ATTACH_POP_AMP * (1.0 - t)
}

/// Eased fresh-attach scale factor for the attached-anchor marker at `age`
/// seconds since the current anchor appeared, used by the runtime: `1.0` for
/// non-finite `age` or once `age >= GRAPPLE_ANCHOR_ATTACH_POP_S` (0.22 s);
/// `1.0 + GRAPPLE_ANCHOR_ATTACH_POP_AMP` (1.35) at `age <= 0.0`; otherwise
/// `t = (age / S).clamp(0.0, 1.0)`, `rest = 1.0 - t`, returning
/// `1.0 + AMP * rest * rest` — a quadratic ease-out settle from 1.35x back
/// to 1.0 with zero slope at the window end. Settles faster than the legacy
/// linear [`grapple_anchor_attach_pop`] inside the window with equal
/// endpoints (samples: t=0.25 -> 1.196875, t=0.5 -> 1.0875, t=0.75 ->
/// 1.021875). Bounded `1.0..=1.35`, finite, non-increasing with `age`,
/// deterministic; pop and glow settle in lockstep via the shared
/// `rest * rest` shape. Pure.
pub fn grapple_anchor_attach_pop_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= GRAPPLE_ANCHOR_ATTACH_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + GRAPPLE_ANCHOR_ATTACH_POP_AMP;
    }
    let t = (age / GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    1.0 + GRAPPLE_ANCHOR_ATTACH_POP_AMP * rest * rest
}

/// Attach glow multiplier for the attached-anchor marker at `age` seconds
/// since the current anchor appeared: `1.0` for non-finite `age` or once
/// `age >= GRAPPLE_ANCHOR_ATTACH_POP_S`; `1.0 + GRAPPLE_ANCHOR_ATTACH_GLOW_AMP`
/// (1.35) at `age <= 0.0`; otherwise `1.0 + AMP * (1.0 - (age /
/// S).clamp(0.0, 1.0))`, decaying linearly back to rest in sync with
/// [`grapple_anchor_attach_pop`]. Bounded `1.0..=1.35`, finite and
/// deterministic. Pure.
#[allow(dead_code)] // legacy linear glow curve kept for compatibility and tests; runtime uses grapple_anchor_attach_glow_eased
pub fn grapple_anchor_attach_glow(age: f32) -> f32 {
    if !age.is_finite() || age >= GRAPPLE_ANCHOR_ATTACH_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + GRAPPLE_ANCHOR_ATTACH_GLOW_AMP;
    }
    let t = (age / GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0);
    1.0 + GRAPPLE_ANCHOR_ATTACH_GLOW_AMP * (1.0 - t)
}

/// Eased attach glow multiplier for the attached-anchor marker at `age`
/// seconds since the current anchor appeared, used by the runtime: `1.0` for
/// non-finite `age` or once `age >= GRAPPLE_ANCHOR_ATTACH_POP_S` (0.22 s);
/// `1.0 + GRAPPLE_ANCHOR_ATTACH_GLOW_AMP` (1.35) at `age <= 0.0`; otherwise
/// `t = (age / S).clamp(0.0, 1.0)`, `rest = 1.0 - t`, returning
/// `1.0 + AMP * rest * rest` — a quadratic ease-out settle from 1.35x back
/// to 1.0 with zero slope at the window end. Settles faster than the legacy
/// linear [`grapple_anchor_attach_glow`] inside the window with equal
/// endpoints (samples: t=0.25 -> 1.196875, t=0.5 -> 1.0875, t=0.75 ->
/// 1.021875) and stays in lockstep with [`grapple_anchor_attach_pop_eased`]
/// via the shared `rest * rest` shape. Bounded `1.0..=1.35`, finite,
/// non-increasing with `age`, deterministic. Pure.
pub fn grapple_anchor_attach_glow_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= GRAPPLE_ANCHOR_ATTACH_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + GRAPPLE_ANCHOR_ATTACH_GLOW_AMP;
    }
    let t = (age / GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    1.0 + GRAPPLE_ANCHOR_ATTACH_GLOW_AMP * rest * rest
}

/// Damped attach-wobble tilt `(tilt_x, tilt_z)` in radians for the
/// attached-anchor marker at `age` seconds since the current anchor appeared:
/// exactly `(0.0, 0.0)` for non-finite `age`, `age <= 0.0`, or once
/// `age >= GRAPPLE_ANCHOR_ATTACH_POP_S`; otherwise `decay = 1.0 - (age /
/// GRAPPLE_ANCHOR_ATTACH_POP_S)` and `phase = age *
/// GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S`, returning X tilt
/// `GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD * decay * sin(phase)` and Z tilt
/// `GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD *
/// GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE * decay * sin(phase * 1.3)`, so the
/// anchor rocks quickly as it pops in and rings down to the plain Y-spin
/// rest orientation. Always finite; `|tilt_x| <= AMP` (0.35 rad) and
/// `|tilt_z| <= AMP * Z_SCALE` (0.21 rad), both shrinking linearly inside
/// the decay envelope `AMP * decay`; deterministic. Pure.
#[allow(dead_code)] // legacy linear wobble envelope kept for compatibility and tests; runtime uses grapple_anchor_attach_wobble_eased
pub fn grapple_anchor_attach_wobble(age: f32) -> (f32, f32) {
    if !age.is_finite() || age <= 0.0 || age >= GRAPPLE_ANCHOR_ATTACH_POP_S {
        return (0.0, 0.0);
    }
    let t = (age / GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0);
    let decay = 1.0 - t;
    let phase = age * GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S;
    (
        GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD * decay * phase.sin(),
        GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD
            * GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE
            * decay
            * (phase * 1.3).sin(),
    )
}

/// Eased damped attach-wobble tilt `(tilt_x, tilt_z)` in radians for the
/// attached-anchor marker at `age` seconds since the current anchor appeared,
/// used by `update_grapple_anchor`. Exactly `(0.0, 0.0)` for non-finite
/// `age`, `age <= 0.0`, or once `age >= GRAPPLE_ANCHOR_ATTACH_POP_S`;
/// otherwise `t = (age / GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0)`,
/// `rest = 1.0 - t`, `decay = rest * rest` (the quadratic envelope) and
/// `phase = age * GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S`, returning X
/// tilt `GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD * decay * sin(phase)` and Z
/// tilt `GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD *
/// GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE * decay * sin(phase * 1.3)`. Shares
/// the phase, amplitudes and window of the legacy linear
/// [`grapple_anchor_attach_wobble`], so inside the window it equals the
/// legacy result multiplied componentwise by `rest` (same oscillation, faster
/// initial ring-down, equal at the window endpoints); the envelope has zero
/// slope at the window end so the rock feathers smoothly into the plain
/// Y-spin rest orientation. Always finite and bounded `|tilt_x| <= AMP *
/// rest * rest <= AMP` (0.35 rad) and `|tilt_z| <= AMP * Z_SCALE * rest *
/// rest <= AMP * Z_SCALE` (0.21 rad). Deterministic. Pure.
pub fn grapple_anchor_attach_wobble_eased(age: f32) -> (f32, f32) {
    if !age.is_finite() || age <= 0.0 || age >= GRAPPLE_ANCHOR_ATTACH_POP_S {
        return (0.0, 0.0);
    }
    let t = (age / GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    let decay = rest * rest;
    let phase = age * GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S;
    (
        GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD * decay * phase.sin(),
        GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD
            * GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE
            * decay
            * (phase * 1.3).sin(),
    )
}

/// Cumulative extra spin angle (radians) accrued by the attached-anchor
/// marker `age` seconds after a fresh attach: exactly 0.0 for non-finite
/// `age` (safe fallback); otherwise `u = (age /
/// GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0)` and returns
/// `GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD * u * (2.0 - u)`, an ease-out curve
/// that rises from 0.0 at age 0 (or younger) to
/// `GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD` (1.2 rad) at the end of
/// [`GRAPPLE_ANCHOR_ATTACH_POP_S`] (0.22 s) and stays clamped at that phase
/// offset for older ages. Its derivative `2.0 * AMP * (1.0 - u) / S` starts
/// at about 10.9 rad/s of extra spin right at attach and tapers linearly to
/// 0 at the window end, so the twirl joins the steady Y spin smoothly.
/// Always finite, bounded `0.0..=GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD`,
/// non-decreasing with `age`, deterministic. Pure.
#[allow(dead_code)] // legacy quadratic grapple anchor attach spin-boost curve kept for compatibility and tests; runtime uses grapple_anchor_attach_spin_boost_eased
pub fn grapple_anchor_attach_spin_boost(age: f32) -> f32 {
    if !age.is_finite() {
        return 0.0;
    }
    let u = (age / GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0);
    GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD * u * (2.0 - u)
}

/// Eased cumulative extra spin angle (radians) accrued by the attached-anchor
/// marker `age` seconds after a fresh attach, used by `update_grapple_anchor`:
/// exactly 0.0 for non-finite `age` (safe fallback); otherwise `u = (age /
/// GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0)`,
/// `s = u * u * (3.0 - 2.0 * u)` (cubic smoothstep) and returns
/// `GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD * s`. Rises from 0.0 at age 0 (or
/// younger) to `GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD` (1.2 rad) at the end of
/// [`GRAPPLE_ANCHOR_ATTACH_POP_S`] (0.22 s) and stays clamped at that phase
/// offset for older ages. Its derivative `6.0 * AMP * u * (1.0 - u) / S` is
/// zero at both the start and the window end, so the twirl blends smoothly
/// into the steady reverse Y spin instead of kicking in abruptly; the 0.5
/// midpoint gives half the total extra angle (samples: t=0.25 -> 0.15625 *
/// AMP, t=0.5 -> 0.5 * AMP, t=0.75 -> 0.84375 * AMP). Settles slower than the
/// legacy ease-out quadratic [`grapple_anchor_attach_spin_boost`] inside the
/// window with equal endpoints. Always finite, bounded
/// `0.0..=GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD`, non-decreasing with `age`,
/// deterministic. Pure.
pub fn grapple_anchor_attach_spin_boost_eased(age: f32) -> f32 {
    if !age.is_finite() {
        return 0.0;
    }
    let u = (age / GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0);
    let s = u * u * (3.0 - 2.0 * u);
    GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD * s
}

/// Pulsing glow colours `(base_rgb, emissive_rgb)` for the attached-anchor
/// marker at time `t`: `s = 0.5 + 0.5 * sin(t * GRAPPLE_ANCHOR_PULSE_RATE)`
/// interpolates each channel from `GRAPPLE_ANCHOR_BASE_*` (s=0) to
/// `GRAPPLE_ANCHOR_GLOW_*` (s=1). Non-finite `t` returns the base colours.
/// Always finite; base and glow components are positive.
#[allow(dead_code)] // legacy raw grapple glow helper kept for compatibility and tests; runtime uses grapple_anchor_glow_eased
pub fn grapple_anchor_glow(t: f32) -> ([f32; 3], [f32; 3]) {
    if !t.is_finite() {
        return (GRAPPLE_ANCHOR_BASE_RGB, GRAPPLE_ANCHOR_BASE_EMISSIVE);
    }
    let s = 0.5 + 0.5 * (t * GRAPPLE_ANCHOR_PULSE_RATE).sin();
    let lerp = |base: [f32; 3], glow: [f32; 3]| {
        [
            base[0] + (glow[0] - base[0]) * s,
            base[1] + (glow[1] - base[1]) * s,
            base[2] + (glow[2] - base[2]) * s,
        ]
    };
    (
        lerp(GRAPPLE_ANCHOR_BASE_RGB, GRAPPLE_ANCHOR_GLOW_RGB),
        lerp(GRAPPLE_ANCHOR_BASE_EMISSIVE, GRAPPLE_ANCHOR_GLOW_EMISSIVE),
    )
}

/// Eased pulsing glow colours `(base_rgb, emissive_rgb)` for the
/// attached-anchor marker at time `t`, used by `update_grapple_anchor` for the
/// runtime glow pulse: non-finite `t` returns `(GRAPPLE_ANCHOR_BASE_RGB,
/// GRAPPLE_ANCHOR_BASE_EMISSIVE)` exactly; otherwise
/// `w = (0.5 + 0.5 * sin(t * GRAPPLE_ANCHOR_PULSE_RATE)).clamp(0.0, 1.0)`,
/// cubic smoothstep `e = w * w * (3.0 - 2.0 * w)`, and each channel is
/// interpolated from `GRAPPLE_ANCHOR_BASE_*` to `GRAPPLE_ANCHOR_GLOW_*` by
/// `e` for both the base and emissive tuples. Smoothstep easing flattens the
/// sine shoulders so the glow settles into the crest and trough with zero
/// slope while matching the legacy raw sine helper [`grapple_anchor_glow`] at
/// the crest (`e = 1` -> glow tuples), trough (`e = 0` -> base tuples) and
/// zero crossings (`e = 0.5` -> midpoint, including t = 0); the upper shoulder
/// is pulled toward the glow target and the lower shoulder toward the base.
/// The legacy raw helper stays unchanged for compatibility and tests while
/// the runtime uses this eased one. Always finite and positive, bounded per
/// channel between the base and glow values, periodic with period `TAU /
/// GRAPPLE_ANCHOR_PULSE_RATE`, deterministic. Pure.
pub fn grapple_anchor_glow_eased(t: f32) -> ([f32; 3], [f32; 3]) {
    if !t.is_finite() {
        return (GRAPPLE_ANCHOR_BASE_RGB, GRAPPLE_ANCHOR_BASE_EMISSIVE);
    }
    let w = (0.5 + 0.5 * (t * GRAPPLE_ANCHOR_PULSE_RATE).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    let lerp = |base: [f32; 3], glow: [f32; 3]| {
        [
            base[0] + (glow[0] - base[0]) * e,
            base[1] + (glow[1] - base[1]) * e,
            base[2] + (glow[2] - base[2]) * e,
        ]
    };
    (
        lerp(GRAPPLE_ANCHOR_BASE_RGB, GRAPPLE_ANCHOR_GLOW_RGB),
        lerp(GRAPPLE_ANCHOR_BASE_EMISSIVE, GRAPPLE_ANCHOR_GLOW_EMISSIVE),
    )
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
        base_color: Color::srgb(
            GRAPPLE_AIM_BASE_RGB[0],
            GRAPPLE_AIM_BASE_RGB[1],
            GRAPPLE_AIM_BASE_RGB[2],
        ),
        emissive: Color::srgb(
            GRAPPLE_AIM_BASE_EMISSIVE[0],
            GRAPPLE_AIM_BASE_EMISSIVE[1],
            GRAPPLE_AIM_BASE_EMISSIVE[2],
        )
        .into(),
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
/// lobby, countdown and ended states. The idle breathing scale pulse uses the
/// cubic smoothstep-eased [`grapple_aim_marker_scale_eased`] (zero slope at
/// crest and trough; the legacy raw sine [`grapple_aim_marker_scale`] stays
/// unchanged for compatibility and tests). In sync with the scale pulse it
/// spins about Y and pulses its material glow from warm gold toward a brighter
/// warm-white peak via the cubic smoothstep-eased [`grapple_aim_glow_eased`]
/// (zero slope at crest and trough, faster shoulders, matching the legacy raw
/// sine [`grapple_aim_glow`] at the crest, trough and zero crossings; the
/// legacy raw helper stays unchanged for compatibility and tests). On the first frame the marker appears
/// for a new aim anchor it also plays a one-shot appearance scale pop: the
/// scale is multiplied by [`grapple_aim_appear_pop_eased`], starting at 1.30x
/// and settling quadratically (`1.0 + AMP * (1 - t)^2`) back to 1.0 over
/// [`GRAPPLE_AIM_APPEAR_POP_S`] (0.16 s), and in sync the base and emissive
/// colours are scaled by [`grapple_aim_appear_glow_eased`], flashing 1.35x
/// brighter at appearance and settling on the same quadratic curve back to
/// 1.0 over the same window, with a synced spin-in
/// boost from [`grapple_aim_appear_spin_boost_eased`] added to the steady Y
/// spin angle so the marker twirls in with a cubic smoothstep cumulative spin
/// (zero extra angular speed at the start and window end, blending smoothly
/// into the steady Y spin; the 0.5 midpoint gives half the total extra angle)
/// and keeps that phase offset; moving the aim
/// to a different anchor or reappearing after being hidden restarts the pop,
/// glow flash and spin-in boost (tracked with `Local` state). Uses optional
/// resources
/// (`Option<Res<LocalPlayer>>`, `Option<ResMut<Assets<StandardMaterial>>>`)
/// so headless/test Apps without game resources or an asset plugin never
/// panic, and does no per-frame allocation.
pub fn update_grapple_aim(
    time: Res<Time>,
    mut last_target: Local<Option<Vec3>>,
    mut appear_age: Local<f32>,
    local: Option<Res<LocalPlayer>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    camera: Query<&Transform, With<WorldCamera>>,
    mut marker: Query<
        (
            &mut Transform,
            &mut Visibility,
            &MeshMaterial3d<StandardMaterial>,
        ),
        With<GrappleAimMarker>,
    >,
) {
    let target = local.as_deref().and_then(|l| {
        let marker = l.grapple_aim.filter(|a| a.is_finite());
        grapple_aim_visible(l.lobby_state, l.state.alive, marker)
            .then_some(marker)
            .flatten()
    });
    let eye = camera.iter().next().map(|t| t.translation);
    if let (Some(anchor), Some(eye)) = (target, eye) {
        if *last_target != Some(anchor) {
            *last_target = Some(anchor);
            *appear_age = 0.0;
        } else {
            let dt = time.delta_secs();
            if dt.is_finite() && dt > 0.0 {
                *appear_age = (*appear_age + dt).min(GRAPPLE_AIM_APPEAR_POP_S);
            }
        }
        let pop = grapple_aim_appear_pop_eased(*appear_age);
        let glow_boost = grapple_aim_appear_glow_eased(*appear_age);
        let spin_boost = grapple_aim_appear_spin_boost_eased(*appear_age);
        let t = time.elapsed_secs();
        let (rgb, em) = grapple_aim_glow_eased(t);
        for (mut tf, mut vis, mat_handle) in &mut marker {
            tf.translation = grapple_aim_marker_pos(anchor, eye, GRAPPLE_AIM_OFFSET_M);
            tf.rotation = Quat::from_rotation_y(t * GRAPPLE_AIM_SPIN_RATE + spin_boost);
            tf.scale = Vec3::splat(grapple_aim_marker_scale_eased(t) * pop);
            *vis = Visibility::Inherited;
            if let Some(mats) = materials.as_deref_mut()
                && let Some(mut mat) = mats.get_mut(&mat_handle.0)
            {
                mat.base_color = Color::srgb(
                    rgb[0] * glow_boost,
                    rgb[1] * glow_boost,
                    rgb[2] * glow_boost,
                );
                mat.emissive =
                    Color::srgb(em[0] * glow_boost, em[1] * glow_boost, em[2] * glow_boost).into();
            }
        }
    } else {
        *last_target = None;
        *appear_age = 0.0;
        for (_, mut vis, _) in &mut marker {
            *vis = Visibility::Hidden;
        }
    }
}

/// Startup system: spawn the single attached-anchor marker entity hidden at
/// the origin, with the same octahedron mesh and a cool cyan additive unlit
/// material.
pub fn spawn_grapple_anchor_marker(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color: Color::srgb(
            GRAPPLE_ANCHOR_BASE_RGB[0],
            GRAPPLE_ANCHOR_BASE_RGB[1],
            GRAPPLE_ANCHOR_BASE_RGB[2],
        ),
        emissive: Color::srgb(
            GRAPPLE_ANCHOR_BASE_EMISSIVE[0],
            GRAPPLE_ANCHOR_BASE_EMISSIVE[1],
            GRAPPLE_ANCHOR_BASE_EMISSIVE[2],
        )
        .into(),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    commands.spawn((
        GrappleAnchorMarker,
        Mesh3d(meshes.add(build_grapple_aim_marker_mesh())),
        MeshMaterial3d(material),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
        Name::new("GrappleAnchorMarker"),
    ));
}

/// Update system: place, pulse and show the attached-anchor marker at
/// `local.state.grapple.anchor` while the grapple is `Attached` in a live
/// match with an alive local player and a finite anchor
/// ([`grapple_anchor_visible`]), or hide it otherwise. The marker sits at
/// [`grapple_aim_marker_pos`] lifted toward the camera eye by
/// [`GRAPPLE_AIM_OFFSET_M`] so it never z-fights the anchor surface, spins
/// slowly in reverse about Y, and pulses its scale
/// ([`grapple_anchor_marker_scale_eased`], the cubic smoothstep-eased idle
/// breathing pulse with zero slope at crest and trough; the legacy raw sine
/// [`grapple_anchor_marker_scale`] stays unchanged for compatibility and
/// tests) and cyan/ice-blue glow via the cubic smoothstep-eased
/// [`grapple_anchor_glow_eased`] (zero slope at crest and trough, faster
/// shoulders, matching the legacy raw sine [`grapple_anchor_glow`] at the
/// crest, trough and zero crossings; the legacy raw helper stays unchanged for
/// compatibility and tests). On a fresh attach (first
/// frame for a new anchor) it also plays a one-shot scale pop: the scale is
/// multiplied by [`grapple_anchor_attach_pop_eased`], starting at 1.35x and
/// settling quadratically (`1.0 + AMP * (1 - t)^2`) back to 1.0 over
/// [`GRAPPLE_ANCHOR_ATTACH_POP_S`] (0.22 s); in sync with that scale pop the
/// additive base and emissive glow colours flash by 1.35x via
/// [`grapple_anchor_attach_glow_eased`] and settle on the same quadratic
/// curve back to 1.0 over the same window. In sync it also rocks the marker
/// with a brief damped
/// attach wobble tilt ([`grapple_anchor_attach_wobble_eased`]) layered as
/// extra X/Z rotation on top of the reverse Y spin, decaying on the eased
/// quadratic `(1 - t)^2` envelope to zero with zero slope at the end of the
/// same window so the resting rotation equals the plain Y spin. In sync it
/// also twirls the marker in with a spin-in boost from
/// [`grapple_anchor_attach_spin_boost_eased`] added to the steady reverse Y
/// spin angle, rising with a cubic smoothstep cumulative spin (zero extra
/// angular speed at the start and window end, blending smoothly into the
/// steady reverse Y spin; the 0.5 midpoint gives half the total extra angle)
/// to [`GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD`] over the same window and keeping
/// that phase offset afterwards. Changing the anchor or
/// re-attaching after being hidden restarts all of these. Uses optional
/// resources so headless/test Apps without game resources or an asset plugin
/// never panic, and does no per-frame allocation.
pub fn update_grapple_anchor(
    time: Res<Time>,
    mut last_anchor: Local<Option<Vec3>>,
    mut attach_age: Local<f32>,
    local: Option<Res<LocalPlayer>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    camera: Query<&Transform, With<WorldCamera>>,
    mut markers: Query<
        (
            &mut Transform,
            &mut Visibility,
            &MeshMaterial3d<StandardMaterial>,
        ),
        With<GrappleAnchorMarker>,
    >,
) {
    let target = local.as_deref().and_then(|l| {
        let g = &l.state.grapple;
        grapple_anchor_visible(l.lobby_state, l.state.alive, g.phase, g.anchor).then_some(g.anchor)
    });
    let eye = camera.iter().next().map(|t| t.translation);
    if let (Some(anchor), Some(eye)) = (target, eye) {
        if *last_anchor != Some(anchor) {
            *last_anchor = Some(anchor);
            *attach_age = 0.0;
        } else {
            let dt = time.delta_secs();
            if dt.is_finite() && dt > 0.0 {
                *attach_age = (*attach_age + dt).min(GRAPPLE_ANCHOR_ATTACH_POP_S);
            }
        }
        let pop = grapple_anchor_attach_pop_eased(*attach_age);
        let (wobble_x, wobble_z) = grapple_anchor_attach_wobble_eased(*attach_age);
        let spin_boost = grapple_anchor_attach_spin_boost_eased(*attach_age);
        let t = time.elapsed_secs();
        let (rgb, em) = grapple_anchor_glow_eased(t);
        let glow_boost = grapple_anchor_attach_glow_eased(*attach_age);
        for (mut tf, mut vis, mat_handle) in &mut markers {
            tf.translation = grapple_aim_marker_pos(anchor, eye, GRAPPLE_AIM_OFFSET_M);
            tf.rotation = Quat::from_rotation_y(t * GRAPPLE_ANCHOR_SPIN_RATE + spin_boost)
                * Quat::from_rotation_x(wobble_x)
                * Quat::from_rotation_z(wobble_z);
            tf.scale = Vec3::splat(grapple_anchor_marker_scale_eased(t) * pop);
            *vis = Visibility::Inherited;
            if let Some(mats) = materials.as_deref_mut()
                && let Some(mut mat) = mats.get_mut(&mat_handle.0)
            {
                mat.base_color = Color::srgb(
                    rgb[0] * glow_boost,
                    rgb[1] * glow_boost,
                    rgb[2] * glow_boost,
                );
                mat.emissive =
                    Color::srgb(em[0] * glow_boost, em[1] * glow_boost, em[2] * glow_boost).into();
            }
        }
    } else {
        *last_anchor = None;
        *attach_age = 0.0;
        for (_, mut vis, _) in &mut markers {
            *vis = Visibility::Hidden;
        }
    }
}

pub fn install(app: &mut App) {
    app.add_systems(
        Startup,
        (spawn_grapple_aim_marker, spawn_grapple_anchor_marker),
    );
    app.add_systems(Update, (update_grapple_aim, update_grapple_anchor));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI, TAU};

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
    fn grapple_aim_marker_scale_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        let size = GRAPPLE_AIM_MARKER_SIZE_M;
        let amp = GRAPPLE_AIM_PULSE_AMP;
        let rate = GRAPPLE_AIM_PULSE_RATE;
        let lo = size * (1.0 - amp);
        let hi = size * (1.0 + amp);
        let t_crest = FRAC_PI_2 / rate;
        let t_trough = 1.5 * PI / rate;
        let t_cross = PI / rate;
        let t_zero = 0.0f32;

        // Parity with the legacy raw pulse at crest, trough, crossing and zero.
        for t in [t_crest, t_trough, t_cross, t_zero] {
            let eased = grapple_aim_marker_scale_eased(t);
            let legacy = grapple_aim_marker_scale(t);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "t={t} eased {eased} vs legacy {legacy}"
            );
        }
        let crest = grapple_aim_marker_scale_eased(t_crest);
        assert!((crest - hi).abs() < 1e-5, "crest {crest} vs {hi}");
        let trough = grapple_aim_marker_scale_eased(t_trough);
        assert!((trough - lo).abs() < 1e-5, "trough {trough} vs {lo}");
        for t in [t_cross, t_zero] {
            let mid = grapple_aim_marker_scale_eased(t);
            assert!((mid - size).abs() < 1e-6, "t={t} mid {mid} vs {size}");
        }

        // Upper shoulder (sin ~ +0.707): smoothstep pulls toward the crest.
        let t_up = PI / 4.0 / rate;
        let up_eased = grapple_aim_marker_scale_eased(t_up);
        let up_legacy = grapple_aim_marker_scale(t_up);
        assert!(
            up_eased > up_legacy,
            "upper shoulder eased {up_eased} not above legacy {up_legacy}"
        );
        assert!(up_eased <= hi + 1e-6, "upper shoulder {up_eased} vs {hi}");
        // Lower shoulder (sin ~ -0.707): smoothstep pulls toward the trough.
        let t_down = -PI / 4.0 / rate;
        let down_eased = grapple_aim_marker_scale_eased(t_down);
        let down_legacy = grapple_aim_marker_scale(t_down);
        assert!(
            down_eased < down_legacy,
            "lower shoulder eased {down_eased} not below legacy {down_legacy}"
        );
        assert!(
            down_eased >= lo - 1e-6,
            "lower shoulder {down_eased} vs {lo}"
        );

        // Non-finite time returns the base marker size exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                grapple_aim_marker_scale_eased(bad),
                GRAPPLE_AIM_MARKER_SIZE_M
            );
        }

        // Sweep: finite, positive, bounded, deterministic.
        for i in 0..=100 {
            let t = i as f32;
            let s = grapple_aim_marker_scale_eased(t);
            assert!(s.is_finite() && s > 0.0, "bad scale {s} at t={t}");
            assert!(
                s >= lo - 1e-6 && s <= hi + 1e-6,
                "scale {s} out of bounds at t={t}"
            );
            assert_eq!(s, grapple_aim_marker_scale_eased(t));
        }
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

    #[test]
    fn grapple_aim_glow_is_bounded_periodic_and_safe() {
        // Base constants match the historical static material colours.
        let historical_base = [1.0, 0.85, 0.35];
        let historical_em = [1.6, 1.2, 0.4];
        for i in 0..3 {
            assert!((GRAPPLE_AIM_BASE_RGB[i] - historical_base[i]).abs() < 1e-6);
            assert!((GRAPPLE_AIM_BASE_EMISSIVE[i] - historical_em[i]).abs() < 1e-6);
            // Glow peak is never dimmer per channel; the emissive peak is
            // strictly brighter on every channel.
            assert!(GRAPPLE_AIM_GLOW_RGB[i] >= GRAPPLE_AIM_BASE_RGB[i]);
            assert!(GRAPPLE_AIM_GLOW_EMISSIVE[i] > GRAPPLE_AIM_BASE_EMISSIVE[i]);
        }
        let base_sum: f32 = GRAPPLE_AIM_BASE_RGB.iter().sum();
        let glow_sum: f32 = GRAPPLE_AIM_GLOW_RGB.iter().sum();
        assert!(glow_sum > base_sum, "glow {glow_sum} vs base {base_sum}");

        // t = 0 gives the midpoint of base and glow per channel.
        let (rgb0, em0) = grapple_aim_glow(0.0);
        for i in 0..3 {
            let mid_rgb = 0.5 * (GRAPPLE_AIM_BASE_RGB[i] + GRAPPLE_AIM_GLOW_RGB[i]);
            let mid_em = 0.5 * (GRAPPLE_AIM_BASE_EMISSIVE[i] + GRAPPLE_AIM_GLOW_EMISSIVE[i]);
            assert!((rgb0[i] - mid_rgb).abs() < 1e-5, "rgb0 {rgb0:?}");
            assert!((em0[i] - mid_em).abs() < 1e-5, "em0 {em0:?}");
        }

        // Crest of sin at pi/2: equals the glow arrays.
        let crest_t = FRAC_PI_2 / GRAPPLE_AIM_PULSE_RATE;
        let (rgb_hi, em_hi) = grapple_aim_glow(crest_t);
        for i in 0..3 {
            assert!((rgb_hi[i] - GRAPPLE_AIM_GLOW_RGB[i]).abs() < 1e-5);
            assert!((em_hi[i] - GRAPPLE_AIM_GLOW_EMISSIVE[i]).abs() < 1e-5);
        }

        // Trough of sin at 3*pi/2: equals the base arrays.
        let trough_t = 1.5 * PI / GRAPPLE_AIM_PULSE_RATE;
        let (rgb_lo, em_lo) = grapple_aim_glow(trough_t);
        for i in 0..3 {
            assert!((rgb_lo[i] - GRAPPLE_AIM_BASE_RGB[i]).abs() < 1e-5);
            assert!((em_lo[i] - GRAPPLE_AIM_BASE_EMISSIVE[i]).abs() < 1e-5);
        }

        // Periodic with period TAU / GRAPPLE_AIM_PULSE_RATE.
        let period = TAU / GRAPPLE_AIM_PULSE_RATE;
        let (rgb_a, em_a) = grapple_aim_glow(0.73);
        let (rgb_b, em_b) = grapple_aim_glow(0.73 + period);
        for i in 0..3 {
            assert!((rgb_a[i] - rgb_b[i]).abs() < 1e-4);
            assert!((em_a[i] - em_b[i]).abs() < 1e-4);
        }

        // Non-finite time returns the base arrays exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let (rgb, em) = grapple_aim_glow(bad);
            assert_eq!(rgb, GRAPPLE_AIM_BASE_RGB);
            assert_eq!(em, GRAPPLE_AIM_BASE_EMISSIVE);
        }

        // Sweep: every component is finite and stays within the base/glow
        // bounds.
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let (rgb, em) = grapple_aim_glow(t);
            let mut all = [0.0f32; 6];
            all[..3].copy_from_slice(&rgb);
            all[3..].copy_from_slice(&em);
            for (c, v) in all.into_iter().enumerate() {
                let (base, glow) = if c < 3 {
                    (GRAPPLE_AIM_BASE_RGB[c], GRAPPLE_AIM_GLOW_RGB[c])
                } else {
                    (
                        GRAPPLE_AIM_BASE_EMISSIVE[c - 3],
                        GRAPPLE_AIM_GLOW_EMISSIVE[c - 3],
                    )
                };
                let lo = base.min(glow) - 1e-5;
                let hi = base.max(glow) + 1e-5;
                assert!(v.is_finite(), "non-finite component at t={t}");
                assert!(v >= lo && v <= hi, "component {c}={v} out of [{lo}, {hi}]");
            }
        }

        // Deterministic.
        assert_eq!(grapple_aim_glow(1.234), grapple_aim_glow(1.234));
    }

    #[test]
    fn grapple_aim_glow_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        let rate = GRAPPLE_AIM_PULSE_RATE;
        let t_crest = FRAC_PI_2 / rate;
        let t_trough = 1.5 * PI / rate;
        let t_cross = PI / rate;
        let t_zero = 0.0f32;

        // Parity with the legacy raw glow at crest, trough, crossing and zero.
        for t in [t_crest, t_trough, t_cross, t_zero] {
            let (e_rgb, e_em) = grapple_aim_glow_eased(t);
            let (l_rgb, l_em) = grapple_aim_glow(t);
            for c in 0..3 {
                assert!(
                    (e_rgb[c] - l_rgb[c]).abs() < 1e-5,
                    "t={t} rgb[{c}] eased {} vs legacy {}",
                    e_rgb[c],
                    l_rgb[c]
                );
                assert!(
                    (e_em[c] - l_em[c]).abs() < 1e-5,
                    "t={t} em[{c}] eased {} vs legacy {}",
                    e_em[c],
                    l_em[c]
                );
            }
        }

        // Crest equals the glow tuples, trough equals the base tuples, and
        // t = 0 sits at the midpoint of base and glow.
        let (rgb_hi, em_hi) = grapple_aim_glow_eased(t_crest);
        let (rgb_lo, em_lo) = grapple_aim_glow_eased(t_trough);
        let (rgb_mid, em_mid) = grapple_aim_glow_eased(t_zero);
        for c in 0..3 {
            assert!((rgb_hi[c] - GRAPPLE_AIM_GLOW_RGB[c]).abs() < 1e-5);
            assert!((em_hi[c] - GRAPPLE_AIM_GLOW_EMISSIVE[c]).abs() < 1e-5);
            assert!((rgb_lo[c] - GRAPPLE_AIM_BASE_RGB[c]).abs() < 1e-5);
            assert!((em_lo[c] - GRAPPLE_AIM_BASE_EMISSIVE[c]).abs() < 1e-5);
            let mid_rgb = 0.5 * (GRAPPLE_AIM_BASE_RGB[c] + GRAPPLE_AIM_GLOW_RGB[c]);
            let mid_em = 0.5 * (GRAPPLE_AIM_BASE_EMISSIVE[c] + GRAPPLE_AIM_GLOW_EMISSIVE[c]);
            assert!((rgb_mid[c] - mid_rgb).abs() < 1e-5, "rgb_mid {rgb_mid:?}");
            assert!((em_mid[c] - mid_em).abs() < 1e-5, "em_mid {em_mid:?}");
        }

        let flatten = |rgb: [f32; 3], em: [f32; 3]| [rgb[0], rgb[1], rgb[2], em[0], em[1], em[2]];
        let base = flatten(GRAPPLE_AIM_BASE_RGB, GRAPPLE_AIM_BASE_EMISSIVE);
        let glow = flatten(GRAPPLE_AIM_GLOW_RGB, GRAPPLE_AIM_GLOW_EMISSIVE);

        // Upper shoulder (sin ~ +0.707): smoothstep pulls toward the glow
        // target per channel and stays bounded between base and glow.
        let t_up = PI / 4.0 / rate;
        let (ur, ue) = grapple_aim_glow_eased(t_up);
        let (lr, le) = grapple_aim_glow(t_up);
        let up_eased = flatten(ur, ue);
        let up_legacy = flatten(lr, le);
        for c in 0..6 {
            let toward_glow = if glow[c] >= base[c] {
                up_eased[c] >= up_legacy[c]
            } else {
                up_eased[c] <= up_legacy[c]
            };
            assert!(
                toward_glow,
                "upper shoulder c={c} eased {} vs legacy {}",
                up_eased[c], up_legacy[c]
            );
            let lo = base[c].min(glow[c]) - 1e-5;
            let hi = base[c].max(glow[c]) + 1e-5;
            assert!(
                up_eased[c] >= lo && up_eased[c] <= hi,
                "upper shoulder c={c} {} out of [{lo}, {hi}]",
                up_eased[c]
            );
        }

        // Lower shoulder (sin ~ -0.707): smoothstep pulls the opposite way,
        // toward the base, and stays bounded between base and glow.
        let t_down = -PI / 4.0 / rate;
        let (dr, de) = grapple_aim_glow_eased(t_down);
        let (lr, le) = grapple_aim_glow(t_down);
        let down_eased = flatten(dr, de);
        let down_legacy = flatten(lr, le);
        for c in 0..6 {
            let toward_base = if glow[c] >= base[c] {
                down_eased[c] <= down_legacy[c]
            } else {
                down_eased[c] >= down_legacy[c]
            };
            assert!(
                toward_base,
                "lower shoulder c={c} eased {} vs legacy {}",
                down_eased[c], down_legacy[c]
            );
            let lo = base[c].min(glow[c]) - 1e-5;
            let hi = base[c].max(glow[c]) + 1e-5;
            assert!(
                down_eased[c] >= lo && down_eased[c] <= hi,
                "lower shoulder c={c} {} out of [{lo}, {hi}]",
                down_eased[c]
            );
        }

        // Non-finite time returns the base tuples exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let (rgb, em) = grapple_aim_glow_eased(bad);
            assert_eq!(rgb, GRAPPLE_AIM_BASE_RGB);
            assert_eq!(em, GRAPPLE_AIM_BASE_EMISSIVE);
        }

        // Periodic with period TAU / rate.
        let period = TAU / rate;
        let (pr, pe) = grapple_aim_glow_eased(0.73);
        let (qr, qe) = grapple_aim_glow_eased(0.73 + period);
        for c in 0..3 {
            assert!((pr[c] - qr[c]).abs() < 1e-4);
            assert!((pe[c] - qe[c]).abs() < 1e-4);
        }

        // Sweep t 0..=100: finite positive, bounded per channel, deterministic.
        for i in 0..=1000 {
            let t = i as f32 * 0.1;
            let (rgb, em) = grapple_aim_glow_eased(t);
            let all = flatten(rgb, em);
            for (c, v) in all.into_iter().enumerate() {
                assert!(v.is_finite() && v > 0.0, "bad component {c}={v} at t={t}");
                let lo = base[c].min(glow[c]) - 1e-5;
                let hi = base[c].max(glow[c]) + 1e-5;
                assert!(
                    v >= lo && v <= hi,
                    "component {c}={v} out of [{lo}, {hi}] at t={t}"
                );
            }
            assert_eq!((rgb, em), grapple_aim_glow_eased(t));
        }
    }

    #[test]
    fn grapple_anchor_visible_only_live_alive_attached_finite() {
        assert!(grapple_anchor_visible(
            2,
            true,
            GrapplePhase::Attached,
            Vec3::ONE
        ));
        for lobby in [0u8, 1, 3, 4, 255] {
            assert!(!grapple_anchor_visible(
                lobby,
                true,
                GrapplePhase::Attached,
                Vec3::ONE
            ));
        }
        assert!(!grapple_anchor_visible(
            2,
            false,
            GrapplePhase::Attached,
            Vec3::ONE
        ));
        for phase in [GrapplePhase::Ready, GrapplePhase::Cooldown] {
            assert!(!grapple_anchor_visible(2, true, phase, Vec3::ONE));
        }
        for bad in [
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::new(0.0, f32::INFINITY, 0.0),
            Vec3::new(0.0, 0.0, f32::NEG_INFINITY),
            Vec3::splat(f32::NAN),
        ] {
            assert!(!grapple_anchor_visible(
                2,
                true,
                GrapplePhase::Attached,
                bad
            ));
        }
        // Deterministic.
        assert_eq!(
            grapple_anchor_visible(2, true, GrapplePhase::Attached, Vec3::ONE),
            grapple_anchor_visible(2, true, GrapplePhase::Attached, Vec3::ONE)
        );
    }

    #[test]
    fn grapple_anchor_marker_scale_pulses_bounded_and_guards() {
        let lo = GRAPPLE_ANCHOR_MARKER_SIZE_M * (1.0 - GRAPPLE_ANCHOR_PULSE_AMP);
        let hi = GRAPPLE_ANCHOR_MARKER_SIZE_M * (1.0 + GRAPPLE_ANCHOR_PULSE_AMP);
        assert!((grapple_anchor_marker_scale(0.0) - GRAPPLE_ANCHOR_MARKER_SIZE_M).abs() < 1e-6);
        let peak_t = FRAC_PI_2 / GRAPPLE_ANCHOR_PULSE_RATE;
        let peak = grapple_anchor_marker_scale(peak_t);
        assert!((peak - hi).abs() < 1e-5, "peak {peak} vs {hi}");
        let trough_t = 3.0 * FRAC_PI_2 / GRAPPLE_ANCHOR_PULSE_RATE;
        let trough = grapple_anchor_marker_scale(trough_t);
        assert!((trough - lo).abs() < 1e-5, "trough {trough} vs {lo}");
        // Periodic with period TAU / GRAPPLE_ANCHOR_PULSE_RATE.
        let period = TAU / GRAPPLE_ANCHOR_PULSE_RATE;
        let a = grapple_anchor_marker_scale(0.73);
        let b = grapple_anchor_marker_scale(0.73 + period);
        assert!((a - b).abs() < 1e-4, "a {a} vs b {b}");
        for i in 0..=2000 {
            let t = i as f32 * 0.013;
            let s = grapple_anchor_marker_scale(t);
            assert!(s.is_finite());
            assert!(s > 0.0, "non-positive scale {s} at t={t}");
            assert!(
                s >= lo - 1e-6 && s <= hi + 1e-6,
                "scale {s} out of bounds at t={t}"
            );
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                grapple_anchor_marker_scale(bad),
                GRAPPLE_ANCHOR_MARKER_SIZE_M
            );
        }
        // Calmer and larger than the warm-gold aim marker.
        const {
            assert!(GRAPPLE_ANCHOR_PULSE_RATE < GRAPPLE_AIM_PULSE_RATE);
            assert!(GRAPPLE_ANCHOR_MARKER_SIZE_M > GRAPPLE_AIM_MARKER_SIZE_M);
            assert!(GRAPPLE_ANCHOR_SPIN_RATE < 0.0);
        }
        // Deterministic.
        assert_eq!(
            grapple_anchor_marker_scale(1.234),
            grapple_anchor_marker_scale(1.234)
        );
    }

    #[test]
    fn grapple_anchor_marker_scale_eased_parity_bounds_and_non_finite() {
        let size = GRAPPLE_ANCHOR_MARKER_SIZE_M;
        let amp = GRAPPLE_ANCHOR_PULSE_AMP;
        let rate = GRAPPLE_ANCHOR_PULSE_RATE;
        let lo = size * (1.0 - amp);
        let hi = size * (1.0 + amp);
        assert!((lo - 0.132).abs() < 1e-6, "lo {lo}");
        assert!((hi - 0.168).abs() < 1e-6, "hi {hi}");
        let t_crest = FRAC_PI_2 / rate;
        let t_trough = 1.5 * PI / rate;
        let t_cross = PI / rate;
        let t_zero = 0.0f32;

        // Parity with the legacy raw pulse at crest, trough, crossing and zero.
        for t in [t_crest, t_trough, t_cross, t_zero] {
            let eased = grapple_anchor_marker_scale_eased(t);
            let legacy = grapple_anchor_marker_scale(t);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "t={t} eased {eased} vs legacy {legacy}"
            );
        }
        let crest = grapple_anchor_marker_scale_eased(t_crest);
        assert!((crest - hi).abs() < 1e-5, "crest {crest} vs {hi}");
        let trough = grapple_anchor_marker_scale_eased(t_trough);
        assert!((trough - lo).abs() < 1e-5, "trough {trough} vs {lo}");
        for t in [t_cross, t_zero] {
            let mid = grapple_anchor_marker_scale_eased(t);
            assert!((mid - size).abs() < 1e-6, "t={t} mid {mid} vs {size}");
        }

        // Upper shoulder (sin ~ +0.707): smoothstep pulls toward the crest.
        let t_up = PI / 4.0 / rate;
        let up_eased = grapple_anchor_marker_scale_eased(t_up);
        let up_legacy = grapple_anchor_marker_scale(t_up);
        assert!(
            up_eased > up_legacy,
            "upper shoulder eased {up_eased} not above legacy {up_legacy}"
        );
        assert!(up_eased <= hi + 1e-6, "upper shoulder {up_eased} vs {hi}");
        // Lower shoulder (sin ~ -0.707): smoothstep pulls toward the trough.
        let t_down = -PI / 4.0 / rate;
        let down_eased = grapple_anchor_marker_scale_eased(t_down);
        let down_legacy = grapple_anchor_marker_scale(t_down);
        assert!(
            down_eased < down_legacy,
            "lower shoulder eased {down_eased} not below legacy {down_legacy}"
        );
        assert!(
            down_eased >= lo - 1e-6,
            "lower shoulder {down_eased} vs {lo}"
        );

        // Non-finite time returns the base marker size exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                grapple_anchor_marker_scale_eased(bad),
                GRAPPLE_ANCHOR_MARKER_SIZE_M
            );
        }

        // Sweep: finite, positive, within [0.132, 0.168], deterministic.
        for i in 0..=150 {
            let t = i as f32;
            let s = grapple_anchor_marker_scale_eased(t);
            assert!(s.is_finite() && s > 0.0, "bad scale {s} at t={t}");
            assert!(
                (0.132 - 1e-6..=0.168 + 1e-6).contains(&s),
                "scale {s} out of bounds at t={t}"
            );
            assert!(
                s >= lo - 1e-6 && s <= hi + 1e-6,
                "scale {s} out of bounds at t={t}"
            );
            assert_eq!(s, grapple_anchor_marker_scale_eased(t));
        }
    }

    #[test]
    fn grapple_marker_pulse_eased_runtime_composes_with_eased_pop() {
        // Aim marker: eased breathing pulse times the fresh-appear pop.
        let aim_lo = GRAPPLE_AIM_MARKER_SIZE_M * (1.0 - GRAPPLE_AIM_PULSE_AMP);
        let aim_hi = GRAPPLE_AIM_MARKER_SIZE_M * (1.0 + GRAPPLE_AIM_PULSE_AMP);
        let aim_pop_peak = GRAPPLE_AIM_APPEAR_POP_AMP;
        let aim_pop = grapple_aim_appear_pop_eased(0.0);
        assert!(
            (aim_pop - (1.0 + aim_pop_peak)).abs() < 1e-6,
            "aim pop {aim_pop}"
        );
        let aim_pop_settled = grapple_aim_appear_pop_eased(GRAPPLE_AIM_APPEAR_POP_S);
        assert_eq!(aim_pop_settled, 1.0);
        for i in 0..=80 {
            let t = i as f32;
            let scale = grapple_aim_marker_scale_eased(t);
            let fresh = scale * aim_pop;
            assert!(fresh.is_finite(), "non-finite fresh aim scale at t={t}");
            assert!(
                fresh >= aim_lo - 1e-6 && fresh <= aim_hi * (1.0 + aim_pop_peak) + 1e-6,
                "fresh aim scale {fresh} out of bounds at t={t}"
            );
            // Settled pop is exactly 1.0, so the product equals the eased
            // scale bit-for-bit.
            assert_eq!(scale * aim_pop_settled, scale, "settled aim at t={t}");
            assert_eq!(
                fresh,
                grapple_aim_marker_scale_eased(t) * aim_pop,
                "aim determinism at t={t}"
            );
        }

        // Anchor marker: eased breathing pulse times the fresh-attach pop.
        let anchor_lo = GRAPPLE_ANCHOR_MARKER_SIZE_M * (1.0 - GRAPPLE_ANCHOR_PULSE_AMP);
        let anchor_hi = GRAPPLE_ANCHOR_MARKER_SIZE_M * (1.0 + GRAPPLE_ANCHOR_PULSE_AMP);
        let anchor_pop_peak = GRAPPLE_ANCHOR_ATTACH_POP_AMP;
        let anchor_pop = grapple_anchor_attach_pop_eased(0.0);
        assert!(
            (anchor_pop - (1.0 + anchor_pop_peak)).abs() < 1e-6,
            "anchor pop {anchor_pop}"
        );
        let anchor_pop_settled = grapple_anchor_attach_pop_eased(GRAPPLE_ANCHOR_ATTACH_POP_S);
        assert_eq!(anchor_pop_settled, 1.0);
        for i in 0..=80 {
            let t = i as f32;
            let scale = grapple_anchor_marker_scale_eased(t);
            let fresh = scale * anchor_pop;
            assert!(fresh.is_finite(), "non-finite fresh anchor scale at t={t}");
            assert!(
                fresh >= anchor_lo - 1e-6 && fresh <= anchor_hi * (1.0 + anchor_pop_peak) + 1e-6,
                "fresh anchor scale {fresh} out of bounds at t={t}"
            );
            assert_eq!(scale * anchor_pop_settled, scale, "settled anchor at t={t}");
            assert_eq!(
                fresh,
                grapple_anchor_marker_scale_eased(t) * anchor_pop,
                "anchor determinism at t={t}"
            );
        }

        // Legacy scale helpers still return legacy crest/trough values at the
        // peak times.
        let aim_crest_t = FRAC_PI_2 / GRAPPLE_AIM_PULSE_RATE;
        assert!((grapple_aim_marker_scale(aim_crest_t) - aim_hi).abs() < 1e-5);
        let aim_trough_t = 1.5 * PI / GRAPPLE_AIM_PULSE_RATE;
        assert!((grapple_aim_marker_scale(aim_trough_t) - aim_lo).abs() < 1e-5);
        let anchor_crest_t = FRAC_PI_2 / GRAPPLE_ANCHOR_PULSE_RATE;
        assert!((grapple_anchor_marker_scale(anchor_crest_t) - anchor_hi).abs() < 1e-5);
        let anchor_trough_t = 1.5 * PI / GRAPPLE_ANCHOR_PULSE_RATE;
        assert!((grapple_anchor_marker_scale(anchor_trough_t) - anchor_lo).abs() < 1e-5);
    }

    #[test]
    fn grapple_anchor_attach_pop_decays_to_rest() {
        let window = GRAPPLE_ANCHOR_ATTACH_POP_S;
        let amp = GRAPPLE_ANCHOR_ATTACH_POP_AMP;
        assert!(window.is_finite() && window > 0.0, "window {window}");
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0, "amp {amp}");
        let peak_factor = 1.0 + amp;
        let size = GRAPPLE_ANCHOR_MARKER_SIZE_M;
        let pulse_amp = GRAPPLE_ANCHOR_PULSE_AMP;
        let peak_size = size * (1.0 + pulse_amp) * peak_factor;
        assert!(
            peak_size.is_finite() && peak_size > 0.0 && peak_size < 0.5,
            "peak marker size {peak_size} out of bounds"
        );

        // Non-finite age rests at exactly 1.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(grapple_anchor_attach_pop(bad), 1.0);
        }
        // Fresh attach and negative age clamp to the peak factor (1.35).
        assert!((grapple_anchor_attach_pop(0.0) - peak_factor).abs() < 1e-5);
        assert!((grapple_anchor_attach_pop(0.0) - 1.35).abs() < 1e-5);
        assert!((grapple_anchor_attach_pop(-0.05) - 1.35).abs() < 1e-5);
        assert!((grapple_anchor_attach_pop(-0.05) - peak_factor).abs() < 1e-5);
        // End of the window and beyond rest at 1.0.
        assert!((grapple_anchor_attach_pop(window) - 1.0).abs() < 1e-5);
        assert_eq!(grapple_anchor_attach_pop(window * 2.0), 1.0);
        // Halfway through the window: linear midpoint (1.175).
        let mid = grapple_anchor_attach_pop(window * 0.5);
        assert!((mid - 1.175).abs() < 1e-5, "mid {mid}");
        assert!((mid - (1.0 + 0.5 * amp)).abs() < 1e-5, "mid {mid}");

        // Sweep: finite, bounded, non-increasing in age, deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let age = window * i as f32 / 100.0;
            let p = grapple_anchor_attach_pop(age);
            assert!(p.is_finite(), "non-finite pop at age {age}");
            assert!(
                p >= 1.0 - 1e-5 && p <= peak_factor + 1e-5,
                "pop {p} out of bounds at age {age}"
            );
            assert!(
                p <= prev + 1e-6,
                "pop increased at age {age}: {p} vs {prev}"
            );
            assert_eq!(p, grapple_anchor_attach_pop(age));
            prev = p;
        }
    }

    #[test]
    fn grapple_anchor_attach_pop_multiplies_marker_scale() {
        let window = GRAPPLE_ANCHOR_ATTACH_POP_S;
        let fresh = grapple_anchor_attach_pop(0.0);
        assert!((fresh - 1.35).abs() < 1e-5);
        for t in [0.0f32, 0.4, 1.234] {
            let rest = grapple_anchor_marker_scale(t);
            let popped = rest * fresh;
            let expected = rest * 1.35;
            assert!(
                (popped - expected).abs() < 1e-5,
                "t={t} popped {popped} vs expected {expected}"
            );
            assert!(popped > rest, "t={t} pop {popped} not above rest {rest}");
            // At the end of the window the pop factor is exactly 1.0, so the
            // product equals the resting pulse scale bit-for-bit.
            let settled = rest * grapple_anchor_attach_pop(window);
            assert_eq!(settled, rest, "t={t} settled {settled} vs rest {rest}");
            // Halfway through the window the product sits strictly between
            // the resting pulse scale and the fresh-attach peak.
            let half = rest * grapple_anchor_attach_pop(window * 0.5);
            assert!(
                half > rest && half < popped,
                "t={t} half {half} not strictly between {rest} and {popped}"
            );
            // Deterministic.
            assert_eq!(
                rest * grapple_anchor_attach_pop(0.0),
                rest * grapple_anchor_attach_pop(0.0)
            );
        }
    }

    #[test]
    fn grapple_anchor_attach_glow_flashes_and_guards() {
        let amp = GRAPPLE_ANCHOR_ATTACH_GLOW_AMP;
        assert!((amp - 0.35).abs() < 1e-6, "amp {amp}");
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0, "amp {amp}");
        let s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        assert!((s - 0.22).abs() < 1e-6, "s {s}");
        assert!((grapple_anchor_attach_glow(s * 2.0) - 1.0).abs() < 1e-6);
        assert!((grapple_anchor_attach_glow(s) - 1.0).abs() < 1e-6);
        assert!((grapple_anchor_attach_glow(0.0) - (1.0 + amp)).abs() < 1e-6);
        assert!((grapple_anchor_attach_glow(-0.05) - (1.0 + amp)).abs() < 1e-6);
        let half = grapple_anchor_attach_glow(s * 0.5);
        assert!((half - (1.0 + amp * 0.5)).abs() < 1e-5, "half {half}");
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(grapple_anchor_attach_glow(bad), 1.0);
        }
        // Sweep: finite, bounded, non-increasing in age, deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let age = -0.05 + (s * 1.55) * i as f32 / 100.0;
            let g = grapple_anchor_attach_glow(age);
            assert!(g.is_finite(), "non-finite glow at age {age}");
            assert!(
                g >= 1.0 - 1e-6 && g <= 1.0 + amp + 1e-6,
                "glow {g} out of bounds at age {age}"
            );
            assert!(
                g <= prev + 1e-6,
                "glow increased at age {age}: {g} vs {prev}"
            );
            assert_eq!(g, grapple_anchor_attach_glow(age));
            prev = g;
        }
    }

    #[test]
    fn grapple_anchor_attach_glow_scales_glow_colors() {
        let amp = GRAPPLE_ANCHOR_ATTACH_GLOW_AMP;
        let s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        let rest_age = s * 2.0;
        for t in [0.0f32, 0.4, 1.3, 2.7] {
            let (rgb, em) = grapple_anchor_glow(t);
            let rest_boost = grapple_anchor_attach_glow(rest_age);
            for c in 0..3 {
                assert!((rgb[c] * rest_boost - rgb[c]).abs() < 1e-6);
                assert!((em[c] * rest_boost - em[c]).abs() < 1e-6);
            }
            let fresh_boost = grapple_anchor_attach_glow(0.0);
            let fresh_peak = 1.0 + amp;
            for c in 0..3 {
                let base = rgb[c] * fresh_boost;
                let emissive = em[c] * fresh_boost;
                assert!((base - rgb[c] * fresh_peak).abs() < 1e-5);
                assert!((emissive - em[c] * fresh_peak).abs() < 1e-5);
                assert!(base.is_finite() && base > 0.0, "t={t} base {base}");
                assert!(
                    emissive.is_finite() && emissive > 0.0,
                    "t={t} em {emissive}"
                );
                assert_eq!(base, rgb[c] * grapple_anchor_attach_glow(0.0));
                assert_eq!(emissive, em[c] * grapple_anchor_attach_glow(0.0));
            }
            let half_boost = grapple_anchor_attach_glow(s * 0.5);
            let half_peak = 1.0 + amp * 0.5;
            for c in 0..3 {
                let base = rgb[c] * half_boost;
                let emissive = em[c] * half_boost;
                assert!((base - rgb[c] * half_peak).abs() < 1e-5);
                assert!((emissive - em[c] * half_peak).abs() < 1e-5);
                assert!(base.is_finite() && base > 0.0, "t={t} half base {base}");
                assert!(
                    emissive.is_finite() && emissive > 0.0,
                    "t={t} half em {emissive}"
                );
            }
        }
    }

    #[test]
    fn grapple_anchor_attach_wobble_tilts_decays_and_guards() {
        let amp = GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD;
        let zscale = GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE;
        let rate = GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S;
        let s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        assert!((amp - 0.35).abs() < 1e-6, "amp {amp}");
        assert!((zscale - 0.6).abs() < 1e-6, "zscale {zscale}");
        assert!((rate - 22.0).abs() < 1e-6, "rate {rate}");
        assert!(amp > 0.0, "amp {amp}");
        assert!(zscale > 0.0 && zscale < 1.0, "zscale {zscale}");
        assert!(rate > 0.0, "rate {rate}");
        // Non-finite, negative, zero and expired ages rest exactly at zero.
        for bad in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            0.0,
            -0.5,
            s,
            s + 0.1,
            5.0,
        ] {
            assert_eq!(
                grapple_anchor_attach_wobble(bad),
                (0.0, 0.0),
                "age {bad} should rest at zero tilt"
            );
        }
        // Early age follows the documented damped two-axis formula.
        let age = 0.03f32;
        let t = age / s;
        let decay = 1.0 - t;
        let phase = age * rate;
        let expected_x = amp * decay * phase.sin();
        let expected_z = amp * zscale * decay * (phase * 1.3).sin();
        let (x, z) = grapple_anchor_attach_wobble(age);
        assert!(x.is_finite() && z.is_finite(), "non-finite ({x}, {z})");
        assert!((x - expected_x).abs() < 1e-5, "x {x} vs {expected_x}");
        assert!((z - expected_z).abs() < 1e-5, "z {z} vs {expected_z}");
        assert!(x.abs() > 0.01, "early x tilt {x} too small");
        assert!(z.abs() > 0.001, "early z tilt {z} too small");

        // Sweep: finite, inside the linear decay envelope and global bounds,
        // deterministic, with a visible early pluck.
        let mut max_x_abs = 0.0f32;
        for i in 0..=200 {
            let age = s * i as f32 / 200.0;
            let (x, z) = grapple_anchor_attach_wobble(age);
            assert!(x.is_finite() && z.is_finite(), "non-finite at age {age}");
            let env = 1.0 - age / s;
            assert!(
                x.abs() <= amp * env + 1e-4,
                "x {x} outside envelope at age {age}"
            );
            assert!(
                z.abs() <= amp * zscale * env + 1e-4,
                "z {z} outside envelope at age {age}"
            );
            assert!(x.abs() <= amp + 1e-5, "x {x} above amp at age {age}");
            assert!(
                z.abs() <= amp * zscale + 1e-5,
                "z {z} above z amp at age {age}"
            );
            assert_eq!(
                (x, z),
                grapple_anchor_attach_wobble(age),
                "non-deterministic at age {age}"
            );
            max_x_abs = max_x_abs.max(x.abs());
        }
        assert!(
            max_x_abs > 0.05,
            "no visible pluck: max |x| {max_x_abs} rad"
        );

        // Tail of the window is already nearly settled.
        let (tail_x, tail_z) = grapple_anchor_attach_wobble(s * 0.9);
        assert!(
            tail_x.abs() <= amp * 0.1 + 1e-4,
            "tail x {tail_x} above 10% envelope"
        );
        assert!(
            tail_z.abs() <= amp * zscale * 0.1 + 1e-4,
            "tail z {tail_z} above 10% envelope"
        );
    }

    #[test]
    fn grapple_anchor_attach_wobble_keeps_rest_rotation() {
        let s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        for age in [s, s + 0.5, f32::NAN, f32::INFINITY, -1.0, 0.0] {
            assert_eq!(
                grapple_anchor_attach_wobble(age),
                (0.0, 0.0),
                "age {age} should add no tilt"
            );
        }
        let y = 1.7f32;
        let plain = Quat::from_rotation_y(y);
        let rested =
            Quat::from_rotation_y(y) * Quat::from_rotation_x(0.0) * Quat::from_rotation_z(0.0);
        assert!((plain.x - rested.x).abs() < 1e-6);
        assert!((plain.y - rested.y).abs() < 1e-6);
        assert!((plain.z - rested.z).abs() < 1e-6);
        assert!((plain.w - rested.w).abs() < 1e-6);

        // Early in the pop window the wobble visibly changes orientation while
        // remaining a valid unit rotation.
        let age = 0.03f32;
        let (x, z) = grapple_anchor_attach_wobble(age);
        let tilted = Quat::from_rotation_y(y) * Quat::from_rotation_x(x) * Quat::from_rotation_z(z);
        assert!(
            (tilted.length_squared() - 1.0).abs() < 1e-5,
            "non-unit tilted rotation: {}",
            tilted.length_squared()
        );
        assert!(
            tilted.dot(plain).abs() < 0.9999,
            "wobble did not visibly change orientation: dot {}",
            tilted.dot(plain)
        );
        let (x2, z2) = grapple_anchor_attach_wobble(age);
        assert_eq!((x, z), (x2, z2));
    }

    #[test]
    fn grapple_anchor_attach_wobble_eased_rings_down_quadratically() {
        let s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        let amp = GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD;
        let zscale = GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE;
        let rate = GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S;
        assert!((s - 0.22).abs() < 1e-6, "s {s}");
        assert!((amp - 0.35).abs() < 1e-6, "amp {amp}");
        assert!((zscale - 0.6).abs() < 1e-6, "zscale {zscale}");
        assert!((rate - 22.0).abs() < 1e-6, "rate {rate}");
        assert!(s > 0.0 && amp > 0.0 && zscale > 0.0 && rate > 0.0);

        // Non-finite ages and non-positive/expired ages rest exactly at zero.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for age in [0.0, -0.05, s, s * 2.0] {
                assert_eq!(
                    grapple_anchor_attach_wobble_eased(bad),
                    (0.0, 0.0),
                    "bad age {bad} with {age} should rest at zero"
                );
            }
        }
        for age in [0.0, -0.05, s, s * 2.0] {
            assert_eq!(
                grapple_anchor_attach_wobble_eased(age),
                (0.0, 0.0),
                "age {age} should rest at zero tilt"
            );
        }

        // Interior ages follow the documented quadratic envelope formula.
        for frac in [0.1f32, 0.25, 0.5, 0.75, 0.9] {
            let age = s * frac;
            let rest = 1.0 - frac;
            let phase = age * rate;
            let expected_x = amp * rest * rest * phase.sin();
            let expected_z = amp * zscale * rest * rest * (phase * 1.3).sin();
            let (x, z) = grapple_anchor_attach_wobble_eased(age);
            assert!(x.is_finite() && z.is_finite(), "non-finite ({x}, {z})");
            assert!(
                (x - expected_x).abs() < 1e-5,
                "frac {frac} x {x} vs {expected_x}"
            );
            assert!(
                (z - expected_z).abs() < 1e-5,
                "frac {frac} z {z} vs {expected_z}"
            );
            assert!(x.abs() <= amp + 1e-5, "frac {frac} x {x} above amp");
            assert!(
                z.abs() <= amp * zscale + 1e-5,
                "frac {frac} z {z} above z amp"
            );
            assert!(
                x.abs() <= amp * rest * rest + 1e-5,
                "frac {frac} x {x} above quadratic envelope"
            );
            assert!(
                z.abs() <= amp * zscale * rest * rest + 1e-5,
                "frac {frac} z {z} above quadratic envelope"
            );
            let (x2, z2) = grapple_anchor_attach_wobble_eased(age);
            assert_eq!(x.to_bits(), x2.to_bits(), "non-deterministic x at {frac}");
            assert_eq!(z.to_bits(), z2.to_bits(), "non-deterministic z at {frac}");
        }

        // Sweep across the whole window: finite, bounded and inside the
        // non-increasing quadratic envelope.
        let mut prev_env = f32::INFINITY;
        for i in 0..100 {
            let age = s * i as f32 / 99.0;
            let (x, z) = grapple_anchor_attach_wobble_eased(age);
            assert!(x.is_finite() && z.is_finite(), "non-finite at age {age}");
            assert!(x.abs() <= amp + 1e-5, "x {x} above amp at age {age}");
            assert!(
                z.abs() <= amp * zscale + 1e-5,
                "z {z} above z amp at age {age}"
            );
            let t = (age / s).clamp(0.0, 1.0);
            let rest = 1.0 - t;
            let env = amp * rest * rest;
            assert!(
                x.abs() <= env + 1e-5,
                "x {x} outside quadratic envelope at age {age}"
            );
            assert!(
                z.abs() <= zscale * env + 1e-5,
                "z {z} outside quadratic envelope at age {age}"
            );
            assert!(
                env <= prev_env + 1e-6,
                "envelope grew at age {age}: {env} vs {prev_env}"
            );
            prev_env = env;
        }

        // Tail of the window is nearly settled (quadratic: ~1e-4 of peak).
        let (tail_x, tail_z) = grapple_anchor_attach_wobble_eased(s * 0.99);
        assert!(
            tail_x.abs() <= amp * 1e-4 + 1e-4,
            "tail x {tail_x} above eased tail envelope"
        );
        assert!(
            tail_z.abs() <= amp * zscale * 1e-4 + 1e-4,
            "tail z {tail_z} above eased tail envelope"
        );
    }

    #[test]
    fn grapple_anchor_attach_wobble_eased_matches_legacy_at_ends_and_settles_faster() {
        let s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        for frac in [0.05f32, 0.2, 0.4, 0.6, 0.8] {
            let age = s * frac;
            let rest = 1.0 - frac;
            let (lx, lz) = grapple_anchor_attach_wobble(age);
            let (ex, ez) = grapple_anchor_attach_wobble_eased(age);
            // Same phase and amplitudes: eased equals legacy times `rest`.
            assert!(
                (ex - lx * rest).abs() < 1e-5,
                "frac {frac} x {ex} vs legacy*rest {}",
                lx * rest
            );
            assert!(
                (ez - lz * rest).abs() < 1e-5,
                "frac {frac} z {ez} vs legacy*rest {}",
                lz * rest
            );
            // Quadratic envelope is smaller in magnitude inside the window.
            if lx.abs() > 1e-4 {
                assert!(
                    ex.abs() <= lx.abs() + 1e-6,
                    "frac {frac} eased x {ex} exceeds legacy x {lx}"
                );
            }
            if lz.abs() > 1e-4 {
                assert!(
                    ez.abs() <= lz.abs() + 1e-6,
                    "frac {frac} eased z {ez} exceeds legacy z {lz}"
                );
            }
            if (frac - 0.2).abs() < f32::EPSILON {
                let legacy_max = lx.abs().max(lz.abs());
                let eased_max = ex.abs().max(ez.abs());
                assert!(
                    eased_max < legacy_max - 1e-3,
                    "eased {eased_max} did not settle clearly faster than legacy {legacy_max}"
                );
            }
        }

        // Endpoints agree exactly with the legacy helper's rest value.
        assert_eq!(grapple_anchor_attach_wobble_eased(0.0), (0.0, 0.0));
        assert_eq!(
            grapple_anchor_attach_wobble_eased(0.0),
            grapple_anchor_attach_wobble(0.0)
        );
        assert_eq!(grapple_anchor_attach_wobble_eased(s), (0.0, 0.0));
        assert_eq!(
            grapple_anchor_attach_wobble_eased(s),
            grapple_anchor_attach_wobble(s)
        );

        // Deterministic bit-for-bit at repeated calls.
        let age = s * 0.3;
        let (x, z) = grapple_anchor_attach_wobble_eased(age);
        let (x2, z2) = grapple_anchor_attach_wobble_eased(age);
        assert_eq!(x.to_bits(), x2.to_bits());
        assert_eq!(z.to_bits(), z2.to_bits());
    }

    #[test]
    fn grapple_aim_appear_pop_decays_to_rest() {
        let window = GRAPPLE_AIM_APPEAR_POP_S;
        let amp = GRAPPLE_AIM_APPEAR_POP_AMP;
        assert!(window.is_finite() && window > 0.0, "window {window}");
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0, "amp {amp}");
        let peak_factor = 1.0 + amp;
        assert!((peak_factor - 1.30).abs() < 1e-5, "peak {peak_factor}");
        let size = GRAPPLE_AIM_MARKER_SIZE_M;
        let pulse_amp = GRAPPLE_AIM_PULSE_AMP;
        let peak_size = size * (1.0 + pulse_amp) * peak_factor;
        assert!(
            peak_size.is_finite() && peak_size > 0.0 && peak_size < 0.5,
            "peak marker size {peak_size} out of bounds"
        );

        // Non-finite age rests at exactly 1.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(grapple_aim_appear_pop(bad), 1.0);
        }
        // Fresh appearance and negative age clamp to the peak factor (1.30).
        assert!((grapple_aim_appear_pop(0.0) - peak_factor).abs() < 1e-5);
        assert!((grapple_aim_appear_pop(0.0) - 1.30).abs() < 1e-5);
        assert!((grapple_aim_appear_pop(-0.05) - 1.30).abs() < 1e-5);
        assert!((grapple_aim_appear_pop(-0.05) - peak_factor).abs() < 1e-5);
        // End of the window and beyond rest at 1.0.
        assert!((grapple_aim_appear_pop(window) - 1.0).abs() < 1e-5);
        assert_eq!(grapple_aim_appear_pop(window * 2.0), 1.0);
        // Halfway through the window: linear midpoint (1.15).
        let mid = grapple_aim_appear_pop(window * 0.5);
        assert!((mid - 1.15).abs() < 1e-5, "mid {mid}");
        assert!((mid - (1.0 + 0.5 * amp)).abs() < 1e-5, "mid {mid}");

        // Sweep: finite, bounded, non-increasing in age, deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let age = window * i as f32 / 100.0;
            let p = grapple_aim_appear_pop(age);
            assert!(p.is_finite(), "non-finite pop at age {age}");
            assert!(
                p >= 1.0 - 1e-5 && p <= peak_factor + 1e-5,
                "pop {p} out of bounds at age {age}"
            );
            assert!(
                p <= prev + 1e-6,
                "pop increased at age {age}: {p} vs {prev}"
            );
            assert_eq!(p, grapple_aim_appear_pop(age));
            prev = p;
        }
    }

    #[test]
    fn grapple_aim_appear_glow_flashes_and_guards() {
        let amp = GRAPPLE_AIM_APPEAR_GLOW_AMP;
        assert!((amp - 0.35).abs() < 1e-6, "amp {amp}");
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0, "amp {amp}");
        let s = GRAPPLE_AIM_APPEAR_POP_S;
        assert!((s - 0.16).abs() < 1e-6, "window {s}");
        assert!((grapple_aim_appear_glow(s * 2.0) - 1.0).abs() < 1e-6);
        assert!((grapple_aim_appear_glow(s) - 1.0).abs() < 1e-6);
        assert!((grapple_aim_appear_glow(0.0) - (1.0 + amp)).abs() < 1e-6);
        assert!((grapple_aim_appear_glow(-0.05) - (1.0 + amp)).abs() < 1e-6);
        let half = grapple_aim_appear_glow(s * 0.5);
        assert!((half - (1.0 + amp * 0.5)).abs() < 1e-5, "half {half}");
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(grapple_aim_appear_glow(bad), 1.0);
        }
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let age = -0.05 + (s * 1.5 + 0.05) * i as f32 / 100.0;
            let g = grapple_aim_appear_glow(age);
            assert!(g.is_finite(), "non-finite glow at age {age}");
            assert!(
                g >= 1.0 - 1e-6 && g <= 1.0 + amp + 1e-6,
                "glow {g} out of bounds at age {age}"
            );
            assert!(
                g <= prev + 1e-6,
                "glow increased at age {age}: {g} vs {prev}"
            );
            assert_eq!(g, grapple_aim_appear_glow(age));
            prev = g;
        }
    }

    #[test]
    fn grapple_aim_appear_glow_scales_glow_colors() {
        let amp = GRAPPLE_AIM_APPEAR_GLOW_AMP;
        let s = GRAPPLE_AIM_APPEAR_POP_S;
        let rest_age = s * 2.0;
        for t in [0.0f32, 0.4, 1.3, 2.7] {
            let (rgb, em) = grapple_aim_glow(t);
            let rest_boost = grapple_aim_appear_glow(rest_age);
            for c in 0..3 {
                assert!((rgb[c] * rest_boost - rgb[c]).abs() < 1e-6);
                assert!((em[c] * rest_boost - em[c]).abs() < 1e-6);
            }
            let fresh_boost = grapple_aim_appear_glow(0.0);
            let fresh_peak = 1.0 + amp;
            for c in 0..3 {
                let base = rgb[c] * fresh_boost;
                let emissive = em[c] * fresh_boost;
                assert!((base - rgb[c] * fresh_peak).abs() < 1e-5);
                assert!((emissive - em[c] * fresh_peak).abs() < 1e-5);
                assert!(base.is_finite() && base > 0.0, "t={t} base {base}");
                assert!(
                    emissive.is_finite() && emissive > 0.0,
                    "t={t} em {emissive}"
                );
                assert_eq!(base, rgb[c] * grapple_aim_appear_glow(0.0));
            }
            let half_boost = grapple_aim_appear_glow(s * 0.5);
            let half_peak = 1.0 + amp * 0.5;
            for c in 0..3 {
                assert!((rgb[c] * half_boost - rgb[c] * half_peak).abs() < 1e-5);
                assert!((em[c] * half_boost - em[c] * half_peak).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn grapple_aim_appear_pop_multiplies_marker_scale() {
        let window = GRAPPLE_AIM_APPEAR_POP_S;
        let fresh = grapple_aim_appear_pop(0.0);
        assert!((fresh - 1.30).abs() < 1e-5);
        for t in [0.0f32, 0.4, 1.234] {
            let rest = grapple_aim_marker_scale(t);
            let popped = rest * fresh;
            let expected = rest * 1.30;
            assert!(
                (popped - expected).abs() < 1e-5,
                "t={t} popped {popped} vs expected {expected}"
            );
            assert!(popped > rest, "t={t} pop {popped} not above rest {rest}");
            // At the end of the window the pop factor is exactly 1.0, so the
            // product equals the resting pulse scale bit-for-bit.
            let settled = rest * grapple_aim_appear_pop(window);
            assert_eq!(settled, rest, "t={t} settled {settled} vs rest {rest}");
            // Halfway through the window the product sits strictly between
            // the resting pulse scale and the fresh-appearance peak.
            let half = rest * grapple_aim_appear_pop(window * 0.5);
            assert!(
                half > rest && half < popped,
                "t={t} half {half} not strictly between {rest} and {popped}"
            );
            // Deterministic.
            assert_eq!(
                rest * grapple_aim_appear_pop(0.0),
                rest * grapple_aim_appear_pop(0.0)
            );
        }
    }

    #[test]
    fn grapple_eased_pop_glow_helpers_settle_quadratically() {
        let aim_s = GRAPPLE_AIM_APPEAR_POP_S;
        let aim_pop_amp = GRAPPLE_AIM_APPEAR_POP_AMP;
        let aim_glow_amp = GRAPPLE_AIM_APPEAR_GLOW_AMP;
        let anchor_s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        let anchor_pop_amp = GRAPPLE_ANCHOR_ATTACH_POP_AMP;
        let anchor_glow_amp = GRAPPLE_ANCHOR_ATTACH_GLOW_AMP;
        assert!((aim_s - 0.16).abs() < 1e-6, "aim window {aim_s}");
        assert!(
            (aim_pop_amp - 0.30).abs() < 1e-6,
            "aim pop amp {aim_pop_amp}"
        );
        assert!(
            (aim_glow_amp - 0.35).abs() < 1e-6,
            "aim glow amp {aim_glow_amp}"
        );
        assert!((anchor_s - 0.22).abs() < 1e-6, "anchor window {anchor_s}");
        assert!(
            (anchor_pop_amp - 0.35).abs() < 1e-6,
            "anchor pop amp {anchor_pop_amp}"
        );
        assert!(
            (anchor_glow_amp - 0.35).abs() < 1e-6,
            "anchor glow amp {anchor_glow_amp}"
        );
        assert!(aim_pop_amp > 0.0 && aim_glow_amp > 0.0);
        assert!(anchor_pop_amp > 0.0 && anchor_glow_amp > 0.0);

        type Curve = (fn(f32) -> f32, f32, f32);
        let pairs: [Curve; 4] = [
            (grapple_aim_appear_pop_eased, aim_s, aim_pop_amp),
            (grapple_aim_appear_glow_eased, aim_s, aim_glow_amp),
            (grapple_anchor_attach_pop_eased, anchor_s, anchor_pop_amp),
            (grapple_anchor_attach_glow_eased, anchor_s, anchor_glow_amp),
        ];
        for (helper, s, amp) in pairs {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(helper(bad), 1.0, "non-finite age {bad}");
            }
            for age in [0.0f32, -0.05] {
                let v = helper(age);
                assert!(
                    (v - (1.0 + amp)).abs() < 1e-6,
                    "age {age}: {v} vs peak {}",
                    1.0 + amp
                );
            }
            for age in [s, s * 2.0] {
                assert_eq!(helper(age), 1.0, "expired age {age}");
            }
            let q1 = helper(s * 0.25);
            assert!((q1 - (1.0 + amp * 0.5625)).abs() < 1e-5, "quarter {q1}");
            let q2 = helper(s * 0.5);
            assert!((q2 - (1.0 + amp * 0.25)).abs() < 1e-5, "half {q2}");
            let q3 = helper(s * 0.75);
            assert!(
                (q3 - (1.0 + amp * 0.0625)).abs() < 1e-5,
                "three-quarter {q3}"
            );
            let late = helper(s - 1e-4);
            assert!((late - 1.0).abs() < 1e-5, "late {late}");

            let mut prev = f32::INFINITY;
            for i in 0..100 {
                let age = s * i as f32 / 99.0;
                let v = helper(age);
                assert!(v.is_finite(), "non-finite at age {age}");
                assert!(
                    v >= 1.0 - 1e-6 && v <= 1.0 + amp + 1e-5,
                    "value {v} out of bounds at age {age}"
                );
                assert!(prev >= v - 1e-6, "increased at age {age}: {v} vs {prev}");
                assert_eq!(
                    v.to_bits(),
                    helper(age).to_bits(),
                    "nondeterministic at {age}"
                );
                prev = v;
            }
        }
    }

    #[test]
    fn grapple_eased_pop_glow_match_legacy_and_settle_faster_inside() {
        let aim_s = GRAPPLE_AIM_APPEAR_POP_S;
        let aim_pop_amp = GRAPPLE_AIM_APPEAR_POP_AMP;
        let aim_glow_amp = GRAPPLE_AIM_APPEAR_GLOW_AMP;
        let anchor_s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        let anchor_pop_amp = GRAPPLE_ANCHOR_ATTACH_POP_AMP;
        let anchor_glow_amp = GRAPPLE_ANCHOR_ATTACH_GLOW_AMP;

        type CurvePair = (fn(f32) -> f32, fn(f32) -> f32, f32, f32);
        let pairs: [CurvePair; 4] = [
            (
                grapple_aim_appear_pop_eased,
                grapple_aim_appear_pop,
                aim_s,
                aim_pop_amp,
            ),
            (
                grapple_aim_appear_glow_eased,
                grapple_aim_appear_glow,
                aim_s,
                aim_glow_amp,
            ),
            (
                grapple_anchor_attach_pop_eased,
                grapple_anchor_attach_pop,
                anchor_s,
                anchor_pop_amp,
            ),
            (
                grapple_anchor_attach_glow_eased,
                grapple_anchor_attach_glow,
                anchor_s,
                anchor_glow_amp,
            ),
        ];
        for (eased, legacy, s, _amp) in pairs {
            for age in [0.0f32, s] {
                let e = eased(age);
                let l = legacy(age);
                assert!(
                    (e - l).abs() < 1e-6,
                    "endpoint mismatch at age {age}: eased {e} vs legacy {l}"
                );
            }
            for frac in [0.25f32, 0.5, 0.75] {
                let age = s * frac;
                let e = eased(age);
                let l = legacy(age);
                assert!(
                    e <= l - 1e-4,
                    "eased {e} not faster than legacy {l} at t={frac}"
                );
                assert!(e >= 1.0 - 1e-6, "eased {e} below rest at t={frac}");
            }
            assert_eq!(
                eased(s * 0.3).to_bits(),
                eased(s * 0.3).to_bits(),
                "nondeterministic eased value"
            );
        }

        // Pop and glow settle in lockstep via the shared `rest * rest` shape.
        for frac in [0.1f32, 0.5, 0.9] {
            let a = aim_s * frac;
            let pop_n = (grapple_aim_appear_pop_eased(a) - 1.0) / aim_pop_amp;
            let glow_n = (grapple_aim_appear_glow_eased(a) - 1.0) / aim_glow_amp;
            assert!(
                (pop_n - glow_n).abs() < 1e-5,
                "aim lockstep t={frac}: pop {pop_n} vs glow {glow_n}"
            );
            let b = anchor_s * frac;
            let apop_n = (grapple_anchor_attach_pop_eased(b) - 1.0) / anchor_pop_amp;
            let aglow_n = (grapple_anchor_attach_glow_eased(b) - 1.0) / anchor_glow_amp;
            assert!(
                (apop_n - aglow_n).abs() < 1e-5,
                "anchor lockstep t={frac}: pop {apop_n} vs glow {aglow_n}"
            );
        }
    }

    #[test]
    fn grapple_aim_appear_spin_boost_twirls_and_guards() {
        let amp = GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD;
        assert!((amp - 1.2).abs() < 1e-6, "amp {amp}");
        let s = GRAPPLE_AIM_APPEAR_POP_S;
        assert!((s - 0.16).abs() < 1e-6, "window {s}");
        // Non-finite ages rest at exactly 0.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(grapple_aim_appear_spin_boost(bad), 0.0);
        }
        // Appearance and negative ages start at 0.0.
        assert!((grapple_aim_appear_spin_boost(0.0) - 0.0).abs() < 1e-6);
        assert!((grapple_aim_appear_spin_boost(-0.1) - 0.0).abs() < 1e-6);
        // End of the window and older ages hold the full phase offset.
        assert!((grapple_aim_appear_spin_boost(s) - amp).abs() < 1e-5);
        for older in [0.5f32, 2.0] {
            let b = grapple_aim_appear_spin_boost(older);
            assert!((b - amp).abs() < 1e-5, "older age {older}: {b} vs {amp}");
        }
        // Ease-out samples: u * (2 - u).
        let q1 = grapple_aim_appear_spin_boost(s * 0.25);
        assert!((q1 - amp * 0.4375).abs() < 1e-5, "q1 {q1}");
        assert!((q1 - 0.525).abs() < 1e-5, "q1 {q1}");
        let q2 = grapple_aim_appear_spin_boost(s * 0.5);
        assert!((q2 - amp * 0.75).abs() < 1e-5, "q2 {q2}");
        assert!((q2 - 0.9).abs() < 1e-5, "q2 {q2}");
        let q3 = grapple_aim_appear_spin_boost(s * 0.75);
        assert!((q3 - amp * 0.9375).abs() < 1e-5, "q3 {q3}");
        assert!((q3 - 1.125).abs() < 1e-5, "q3 {q3}");

        // 100-sample ascending sweep: finite, bounded, non-decreasing,
        // deterministic.
        let mut prev = -1.0f32;
        for i in 0..100 {
            let age = s * i as f32 / 99.0;
            let b = grapple_aim_appear_spin_boost(age);
            assert!(b.is_finite(), "non-finite boost at age {age}");
            assert!(
                b >= 0.0 && b <= amp + 1e-5,
                "boost {b} out of bounds at age {age}"
            );
            assert!(
                b >= prev - 1e-6,
                "boost decreased at age {age}: {b} vs {prev}"
            );
            assert_eq!(b, grapple_aim_appear_spin_boost(age));
            prev = b;
        }

        // Ease-out: the first half of the window gains much more angle than
        // the second half.
        let first_half =
            grapple_aim_appear_spin_boost(s * 0.5) - grapple_aim_appear_spin_boost(0.0);
        let second_half = grapple_aim_appear_spin_boost(s) - grapple_aim_appear_spin_boost(s * 0.5);
        assert!(
            first_half - second_half >= 0.5,
            "first half {first_half} vs second half {second_half}"
        );
    }

    #[test]
    fn grapple_aim_appear_spin_boost_keeps_rest_and_settles() {
        let amp = GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD;
        let s = GRAPPLE_AIM_APPEAR_POP_S;
        assert_eq!(grapple_aim_appear_spin_boost(0.0), 0.0);
        let fresh = Quat::from_rotation_y(0.0 + grapple_aim_appear_spin_boost(0.0));
        assert!((fresh.x - Quat::IDENTITY.x).abs() < 1e-6);
        assert!((fresh.y - Quat::IDENTITY.y).abs() < 1e-6);
        assert!((fresh.z - Quat::IDENTITY.z).abs() < 1e-6);
        assert!((fresh.w - Quat::IDENTITY.w).abs() < 1e-6);

        let base = 1.7f32;
        for age in [0.0f32, 0.04, 0.08, 0.16, 0.5] {
            let q = Quat::from_rotation_y(base + grapple_aim_appear_spin_boost(age));
            assert!(q.is_finite(), "non-finite quat at age {age}: {q:?}");
            assert!(
                (q.length_squared() - 1.0).abs() < 1e-5,
                "non-unit quat at age {age}: {}",
                q.length_squared()
            );
        }
        // Settled age keeps the full phase offset constant.
        let settled_age = 0.5f32;
        let settled_boost = grapple_aim_appear_spin_boost(settled_age);
        assert!((settled_boost - amp).abs() < 1e-5);
        let settled = Quat::from_rotation_y(base + settled_boost);
        let expected = Quat::from_rotation_y(base + amp);
        assert!((settled.x - expected.x).abs() < 1e-6);
        assert!((settled.y - expected.y).abs() < 1e-6);
        assert!((settled.z - expected.z).abs() < 1e-6);
        assert!((settled.w - expected.w).abs() < 1e-6);

        // Mid-window the boosted orientation visibly differs from unboosted.
        let boosted = Quat::from_rotation_y(base + 0.9);
        let unboosted = Quat::from_rotation_y(base);
        assert!(
            boosted.dot(unboosted).abs() < 0.9999,
            "boost did not visibly change orientation: dot {}",
            boosted.dot(unboosted)
        );
        let mid = Quat::from_rotation_y(base + grapple_aim_appear_spin_boost(s * 0.5));
        assert!((mid.x - boosted.x).abs() < 1e-6);
        assert!((mid.y - boosted.y).abs() < 1e-6);
        assert!((mid.z - boosted.z).abs() < 1e-6);
        assert!((mid.w - boosted.w).abs() < 1e-6);

        // Deterministic.
        assert_eq!(
            grapple_aim_appear_spin_boost(0.07),
            grapple_aim_appear_spin_boost(0.07)
        );
    }

    #[test]
    fn grapple_anchor_attach_spin_boost_twirls_and_guards() {
        let amp = GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD;
        assert!((amp - 1.2).abs() < 1e-6, "amp {amp}");
        let s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        assert!((s - 0.22).abs() < 1e-6, "window {s}");
        // Non-finite ages rest at exactly 0.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(grapple_anchor_attach_spin_boost(bad), 0.0);
        }
        // Attach and negative ages start at 0.0.
        assert!((grapple_anchor_attach_spin_boost(0.0) - 0.0).abs() < 1e-6);
        assert!((grapple_anchor_attach_spin_boost(-0.1) - 0.0).abs() < 1e-6);
        // End of the window and older ages hold the full phase offset.
        assert!((grapple_anchor_attach_spin_boost(s) - amp).abs() < 1e-5);
        for older in [0.5f32, 2.0] {
            let b = grapple_anchor_attach_spin_boost(older);
            assert!((b - amp).abs() < 1e-5, "older age {older}: {b} vs {amp}");
        }
        // Ease-out samples: u * (2 - u).
        let q1 = grapple_anchor_attach_spin_boost(s * 0.25);
        assert!((q1 - amp * 0.4375).abs() < 1e-5, "q1 {q1}");
        assert!((q1 - 0.525).abs() < 1e-5, "q1 {q1}");
        let q2 = grapple_anchor_attach_spin_boost(s * 0.5);
        assert!((q2 - amp * 0.75).abs() < 1e-5, "q2 {q2}");
        assert!((q2 - 0.9).abs() < 1e-5, "q2 {q2}");
        let q3 = grapple_anchor_attach_spin_boost(s * 0.75);
        assert!((q3 - amp * 0.9375).abs() < 1e-5, "q3 {q3}");
        assert!((q3 - 1.125).abs() < 1e-5, "q3 {q3}");

        // 100-sample ascending sweep: finite, bounded, non-decreasing,
        // deterministic.
        let mut prev = -1.0f32;
        for i in 0..100 {
            let age = s * i as f32 / 99.0;
            let b = grapple_anchor_attach_spin_boost(age);
            assert!(b.is_finite(), "non-finite boost at age {age}");
            assert!(
                b >= 0.0 && b <= amp + 1e-5,
                "boost {b} out of bounds at age {age}"
            );
            assert!(
                b >= prev - 1e-6,
                "boost decreased at age {age}: {b} vs {prev}"
            );
            assert_eq!(b, grapple_anchor_attach_spin_boost(age));
            prev = b;
        }

        // Ease-out: the first half of the window gains much more angle than
        // the second half.
        let first_half =
            grapple_anchor_attach_spin_boost(s * 0.5) - grapple_anchor_attach_spin_boost(0.0);
        let second_half =
            grapple_anchor_attach_spin_boost(s) - grapple_anchor_attach_spin_boost(s * 0.5);
        assert!(
            first_half - second_half >= 0.5,
            "first half {first_half} vs second half {second_half}"
        );
    }

    #[test]
    fn grapple_anchor_attach_spin_boost_keeps_rest_and_settles() {
        let amp = GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD;
        let s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        assert_eq!(grapple_anchor_attach_spin_boost(0.0), 0.0);
        let fresh = Quat::from_rotation_y(0.0 + grapple_anchor_attach_spin_boost(0.0));
        assert!((fresh.x - Quat::IDENTITY.x).abs() < 1e-6);
        assert!((fresh.y - Quat::IDENTITY.y).abs() < 1e-6);
        assert!((fresh.z - Quat::IDENTITY.z).abs() < 1e-6);
        assert!((fresh.w - Quat::IDENTITY.w).abs() < 1e-6);

        let base = -1.7f32;
        for age in [0.0f32, 0.055, 0.11, 0.22, 0.5] {
            let q = Quat::from_rotation_y(base + grapple_anchor_attach_spin_boost(age));
            assert!(q.is_finite(), "non-finite quat at age {age}: {q:?}");
            assert!(
                (q.length_squared() - 1.0).abs() < 1e-5,
                "non-unit quat at age {age}: {}",
                q.length_squared()
            );
        }
        // Settled age keeps the full phase offset constant.
        let settled_age = 0.5f32;
        let settled_boost = grapple_anchor_attach_spin_boost(settled_age);
        assert!((settled_boost - amp).abs() < 1e-5);
        let settled = Quat::from_rotation_y(base + settled_boost);
        let expected = Quat::from_rotation_y(base + amp);
        assert!((settled.x - expected.x).abs() < 1e-6);
        assert!((settled.y - expected.y).abs() < 1e-6);
        assert!((settled.z - expected.z).abs() < 1e-6);
        assert!((settled.w - expected.w).abs() < 1e-6);

        // Mid-window the boosted orientation visibly differs from unboosted.
        let boosted = Quat::from_rotation_y(base + 0.9);
        let unboosted = Quat::from_rotation_y(base);
        assert!(
            boosted.dot(unboosted).abs() < 0.9999,
            "boost did not visibly change orientation: dot {}",
            boosted.dot(unboosted)
        );
        let mid = Quat::from_rotation_y(base + grapple_anchor_attach_spin_boost(s * 0.5));
        assert!((mid.x - boosted.x).abs() < 1e-6);
        assert!((mid.y - boosted.y).abs() < 1e-6);
        assert!((mid.z - boosted.z).abs() < 1e-6);
        assert!((mid.w - boosted.w).abs() < 1e-6);

        // Deterministic.
        assert_eq!(
            grapple_anchor_attach_spin_boost(0.07),
            grapple_anchor_attach_spin_boost(0.07)
        );
    }

    #[test]
    fn grapple_spin_boost_eased_settles_smoothly() {
        let aim_amp = GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD;
        let aim_s = GRAPPLE_AIM_APPEAR_POP_S;
        let anchor_amp = GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD;
        let anchor_s = GRAPPLE_ANCHOR_ATTACH_POP_S;
        assert!((aim_amp - 1.2).abs() < 1e-6, "aim amp {aim_amp}");
        assert!((aim_s - 0.16).abs() < 1e-6, "aim window {aim_s}");
        assert!((anchor_amp - 1.2).abs() < 1e-6, "anchor amp {anchor_amp}");
        assert!((anchor_s - 0.22).abs() < 1e-6, "anchor window {anchor_s}");

        type Curve = (fn(f32) -> f32, f32, f32);
        let pairs: [Curve; 2] = [
            (grapple_aim_appear_spin_boost_eased, aim_amp, aim_s),
            (grapple_anchor_attach_spin_boost_eased, anchor_amp, anchor_s),
        ];
        for (helper, amp, s) in pairs {
            // Non-finite ages rest at exactly 0.0.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(helper(bad), 0.0, "non-finite age {bad}");
            }
            // Appearance and negative ages start at exactly 0.0.
            for age in [0.0f32, -0.05] {
                assert_eq!(helper(age), 0.0, "start age {age}");
            }
            // End of the window and older ages hold the full phase offset.
            for age in [s, s * 2.0] {
                let v = helper(age);
                assert!((v - amp).abs() < 1e-5, "expired age {age}: {v} vs {amp}");
            }
            // Cubic smoothstep samples: u * u * (3 - 2u).
            let q1 = helper(s * 0.25);
            assert!(
                (q1 - amp * 0.15625).abs() < 1e-5,
                "quarter {q1} vs {}",
                amp * 0.15625
            );
            let q2 = helper(s * 0.5);
            assert!((q2 - amp * 0.5).abs() < 1e-5, "half {q2} vs {}", amp * 0.5);
            let q3 = helper(s * 0.75);
            assert!(
                (q3 - amp * 0.84375).abs() < 1e-5,
                "three-quarter {q3} vs {}",
                amp * 0.84375
            );
            // Zero extra angular speed at both ends of the window.
            let near_start = helper(s * 0.01);
            assert!(
                near_start >= 0.0 && near_start <= 1e-3 * amp,
                "near start {near_start} vs {}",
                1e-3 * amp
            );
            let near_end = helper(s * 0.99);
            assert!(
                near_end >= 0.999 * amp && near_end <= amp + 1e-6,
                "near end {near_end} vs {}",
                0.999 * amp
            );

            // 100-sample ascending sweep: finite, bounded, non-decreasing,
            // deterministic.
            let mut prev = -1.0f32;
            for i in 0..100 {
                let age = s * i as f32 / 99.0;
                let v = helper(age);
                assert!(v.is_finite(), "non-finite boost at age {age}");
                assert!(
                    v >= -1e-5 && v <= amp + 1e-5,
                    "boost {v} out of bounds at age {age}"
                );
                assert!(
                    v >= prev - 1e-5,
                    "boost decreased at age {age}: {v} vs {prev}"
                );
                prev = v;
            }
            let probe = s * 0.37;
            assert_eq!(
                helper(probe).to_bits(),
                helper(probe).to_bits(),
                "nondeterministic eased spin boost at {probe}"
            );
        }
    }

    #[test]
    fn grapple_spin_boost_eased_matches_legacy_and_smoothsteps_interior() {
        let aim_amp = GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD;
        let aim_s = GRAPPLE_AIM_APPEAR_POP_S;
        let anchor_amp = GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD;
        let anchor_s = GRAPPLE_ANCHOR_ATTACH_POP_S;

        type CurvePair = (fn(f32) -> f32, fn(f32) -> f32, f32, f32);
        let pairs: [CurvePair; 2] = [
            (
                grapple_aim_appear_spin_boost_eased,
                grapple_aim_appear_spin_boost,
                aim_s,
                aim_amp,
            ),
            (
                grapple_anchor_attach_spin_boost_eased,
                grapple_anchor_attach_spin_boost,
                anchor_s,
                anchor_amp,
            ),
        ];
        for (eased, legacy, s, amp) in pairs {
            for age in [
                -0.05f32,
                0.0,
                s,
                s * 2.0,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                let e = eased(age);
                let l = legacy(age);
                assert!(
                    (e - l).abs() < 1e-6,
                    "endpoint mismatch at age {age}: eased {e} vs legacy {l}"
                );
            }
            let q1_age = s * 0.25;
            let q1 = eased(q1_age);
            assert!(
                q1 <= legacy(q1_age) - 1e-2,
                "quarter eased {q1} not slower than legacy {}",
                legacy(q1_age)
            );
            assert!(
                (q1 - amp * 0.15625).abs() < 1e-5,
                "quarter {q1} vs {}",
                amp * 0.15625
            );
            let q2_age = s * 0.5;
            let q2 = eased(q2_age);
            assert!(
                q2 <= legacy(q2_age) - 1e-2,
                "half eased {q2} not slower than legacy {}",
                legacy(q2_age)
            );
            assert!((q2 - amp * 0.5).abs() < 1e-5, "half {q2} vs {}", amp * 0.5);
            let q3_age = s * 0.75;
            let q3 = eased(q3_age);
            assert!(
                q3 <= legacy(q3_age) - 1e-2,
                "three-quarter eased {q3} not slower than legacy {}",
                legacy(q3_age)
            );
            assert!(
                (q3 - amp * 0.84375).abs() < 1e-5,
                "three-quarter {q3} vs {}",
                amp * 0.84375
            );

            let mut prev = -1.0f32;
            for i in 0..100 {
                let age = s * (i as f32 / 100.0);
                let e = eased(age);
                let l = legacy(age);
                assert!(e <= l + 1e-6, "eased {e} exceeds legacy {l} at age {age}");
                assert!(e.is_finite(), "non-finite eased value at age {age}");
                assert!(
                    e >= 0.0 && e <= amp + 1e-5,
                    "eased {e} out of bounds at age {age}"
                );
                assert!(
                    e >= prev - 1e-5,
                    "eased decreased at age {age}: {e} vs {prev}"
                );
                prev = e;
            }
            let probe = s * 0.37;
            assert_eq!(
                eased(probe).to_bits(),
                eased(probe).to_bits(),
                "nondeterministic eased spin boost at {probe}"
            );
        }
    }

    #[test]
    fn grapple_aim_appear_pop_is_snappier_than_anchor_attach_pop() {
        let aim_window = GRAPPLE_AIM_APPEAR_POP_S;
        let anchor_window = GRAPPLE_ANCHOR_ATTACH_POP_S;
        let aim_amp = GRAPPLE_AIM_APPEAR_POP_AMP;
        let anchor_amp = GRAPPLE_ANCHOR_ATTACH_POP_AMP;
        assert!(
            aim_window < anchor_window,
            "{aim_window} vs {anchor_window}"
        );
        assert!(aim_amp < anchor_amp, "{aim_amp} vs {anchor_amp}");
        let aim_peak = 1.0 + aim_amp;
        let anchor_peak = 1.0 + anchor_amp;
        assert!((aim_peak - anchor_peak).abs() > 1e-5);
        // Both rest at exactly 1.0 at their own window and beyond.
        assert!((grapple_aim_appear_pop(aim_window) - 1.0).abs() < 1e-5);
        assert!((grapple_anchor_attach_pop(anchor_window) - 1.0).abs() < 1e-5);
        assert_eq!(
            grapple_aim_appear_pop(anchor_window * 2.0),
            1.0,
            "aim pop should rest beyond its window"
        );
        assert_eq!(
            grapple_anchor_attach_pop(anchor_window * 2.0),
            1.0,
            "anchor pop should rest beyond its window"
        );
        // At age 0.08 the aim pop is already half decayed (1.15), while the
        // slower, deeper anchor pop is still strictly above it.
        let age = 0.08f32;
        let aim = grapple_aim_appear_pop(age);
        let anchor = grapple_anchor_attach_pop(age);
        assert!((aim - 1.15).abs() < 1e-5, "aim pop at {age}: {aim}");
        assert!(anchor > aim, "anchor {anchor} vs aim {aim}");
        let expected_anchor = 1.0 + anchor_amp * (1.0 - age / anchor_window);
        assert!(
            (anchor - expected_anchor).abs() < 1e-5,
            "anchor {anchor} vs expected {expected_anchor}"
        );
        // The aim pop has fully settled by the anchor's longer window.
        assert_eq!(grapple_aim_appear_pop(anchor_window), 1.0);
    }

    #[test]
    fn grapple_anchor_glow_pulses_cyan_and_guards() {
        // Crest of sin at pi/2: equals the glow arrays.
        let crest_t = FRAC_PI_2 / GRAPPLE_ANCHOR_PULSE_RATE;
        let (rgb_hi, em_hi) = grapple_anchor_glow(crest_t);
        for i in 0..3 {
            assert!((rgb_hi[i] - GRAPPLE_ANCHOR_GLOW_RGB[i]).abs() < 1e-4);
            assert!((em_hi[i] - GRAPPLE_ANCHOR_GLOW_EMISSIVE[i]).abs() < 1e-4);
        }
        // Trough of sin at 3*pi/2: equals the base arrays.
        let trough_t = 3.0 * FRAC_PI_2 / GRAPPLE_ANCHOR_PULSE_RATE;
        let (rgb_lo, em_lo) = grapple_anchor_glow(trough_t);
        for i in 0..3 {
            assert!((rgb_lo[i] - GRAPPLE_ANCHOR_BASE_RGB[i]).abs() < 1e-4);
            assert!((em_lo[i] - GRAPPLE_ANCHOR_BASE_EMISSIVE[i]).abs() < 1e-4);
            assert!(GRAPPLE_ANCHOR_BASE_RGB[i] > 0.0);
            assert!(GRAPPLE_ANCHOR_GLOW_RGB[i] > 0.0);
            assert!(GRAPPLE_ANCHOR_BASE_EMISSIVE[i] > 0.0);
            assert!(GRAPPLE_ANCHOR_GLOW_EMISSIVE[i] > 0.0);
        }
        // Non-finite time returns the base arrays exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let (rgb, em) = grapple_anchor_glow(bad);
            assert_eq!(rgb, GRAPPLE_ANCHOR_BASE_RGB);
            assert_eq!(em, GRAPPLE_ANCHOR_BASE_EMISSIVE);
        }
        // Sweep: every component is finite and stays within the base/glow
        // bounds; emissive stays positive.
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let (rgb, em) = grapple_anchor_glow(t);
            let mut all = [0.0f32; 6];
            all[..3].copy_from_slice(&rgb);
            all[3..].copy_from_slice(&em);
            for (c, v) in all.into_iter().enumerate() {
                let (base, glow) = if c < 3 {
                    (GRAPPLE_ANCHOR_BASE_RGB[c], GRAPPLE_ANCHOR_GLOW_RGB[c])
                } else {
                    (
                        GRAPPLE_ANCHOR_BASE_EMISSIVE[c - 3],
                        GRAPPLE_ANCHOR_GLOW_EMISSIVE[c - 3],
                    )
                };
                let lo = base.min(glow) - 1e-5;
                let hi = base.max(glow) + 1e-5;
                assert!(v.is_finite(), "non-finite component at t={t}");
                assert!(v >= lo && v <= hi, "component {c}={v} out of [{lo}, {hi}]");
                if c >= 3 {
                    assert!(v > 0.0, "emissive component {c}={v} not positive");
                }
            }
        }
        // Cyan hue: blue >= green > red at both ends of the pulse.
        for c in [GRAPPLE_ANCHOR_BASE_RGB, GRAPPLE_ANCHOR_GLOW_RGB] {
            assert!(c[2] >= c[1] && c[1] > c[0], "not cyan: {c:?}");
        }
        // Distinct from the warm-gold aim marker palette.
        assert_ne!(GRAPPLE_ANCHOR_BASE_RGB, GRAPPLE_AIM_BASE_RGB);
        assert_ne!(GRAPPLE_ANCHOR_GLOW_RGB, GRAPPLE_AIM_GLOW_RGB);
        const {
            assert!(GRAPPLE_ANCHOR_BASE_RGB[2] > GRAPPLE_ANCHOR_BASE_RGB[0]);
            assert!(GRAPPLE_AIM_BASE_RGB[0] > GRAPPLE_AIM_BASE_RGB[2]);
        }
        // Deterministic.
        assert_eq!(grapple_anchor_glow(1.234), grapple_anchor_glow(1.234));
    }

    #[test]
    fn grapple_anchor_glow_eased_matches_legacy_and_bounds() {
        let rate = GRAPPLE_ANCHOR_PULSE_RATE;
        let t_crest = FRAC_PI_2 / rate;
        let t_trough = 1.5 * PI / rate;
        let t_cross = PI / rate;
        let t_zero = 0.0f32;

        // Parity with the legacy raw glow at crest, trough, crossing and zero.
        for t in [t_crest, t_trough, t_cross, t_zero] {
            let (e_rgb, e_em) = grapple_anchor_glow_eased(t);
            let (l_rgb, l_em) = grapple_anchor_glow(t);
            for c in 0..3 {
                assert!(
                    (e_rgb[c] - l_rgb[c]).abs() < 1e-5,
                    "t={t} rgb[{c}] eased {} vs legacy {}",
                    e_rgb[c],
                    l_rgb[c]
                );
                assert!(
                    (e_em[c] - l_em[c]).abs() < 1e-5,
                    "t={t} em[{c}] eased {} vs legacy {}",
                    e_em[c],
                    l_em[c]
                );
            }
        }

        // Crest equals the glow tuples, trough equals the base tuples, and
        // t = 0 sits at the midpoint of base and glow.
        let (rgb_hi, em_hi) = grapple_anchor_glow_eased(t_crest);
        let (rgb_lo, em_lo) = grapple_anchor_glow_eased(t_trough);
        let (rgb_mid, em_mid) = grapple_anchor_glow_eased(t_zero);
        for c in 0..3 {
            assert!((rgb_hi[c] - GRAPPLE_ANCHOR_GLOW_RGB[c]).abs() < 1e-5);
            assert!((em_hi[c] - GRAPPLE_ANCHOR_GLOW_EMISSIVE[c]).abs() < 1e-5);
            assert!((rgb_lo[c] - GRAPPLE_ANCHOR_BASE_RGB[c]).abs() < 1e-5);
            assert!((em_lo[c] - GRAPPLE_ANCHOR_BASE_EMISSIVE[c]).abs() < 1e-5);
            let mid_rgb = 0.5 * (GRAPPLE_ANCHOR_BASE_RGB[c] + GRAPPLE_ANCHOR_GLOW_RGB[c]);
            let mid_em = 0.5 * (GRAPPLE_ANCHOR_BASE_EMISSIVE[c] + GRAPPLE_ANCHOR_GLOW_EMISSIVE[c]);
            assert!((rgb_mid[c] - mid_rgb).abs() < 1e-5, "rgb_mid {rgb_mid:?}");
            assert!((em_mid[c] - mid_em).abs() < 1e-5, "em_mid {em_mid:?}");
        }

        let flatten = |rgb: [f32; 3], em: [f32; 3]| [rgb[0], rgb[1], rgb[2], em[0], em[1], em[2]];
        let base = flatten(GRAPPLE_ANCHOR_BASE_RGB, GRAPPLE_ANCHOR_BASE_EMISSIVE);
        let glow = flatten(GRAPPLE_ANCHOR_GLOW_RGB, GRAPPLE_ANCHOR_GLOW_EMISSIVE);

        // Upper shoulder (sin ~ +0.707): smoothstep pulls toward the glow
        // target per channel and stays bounded between base and glow.
        let t_up = PI / 4.0 / rate;
        let (ur, ue) = grapple_anchor_glow_eased(t_up);
        let (lr, le) = grapple_anchor_glow(t_up);
        let up_eased = flatten(ur, ue);
        let up_legacy = flatten(lr, le);
        for c in 0..6 {
            let toward_glow = if glow[c] >= base[c] {
                up_eased[c] >= up_legacy[c]
            } else {
                up_eased[c] <= up_legacy[c]
            };
            assert!(
                toward_glow,
                "upper shoulder c={c} eased {} vs legacy {}",
                up_eased[c], up_legacy[c]
            );
            let lo = base[c].min(glow[c]) - 1e-5;
            let hi = base[c].max(glow[c]) + 1e-5;
            assert!(
                up_eased[c] >= lo && up_eased[c] <= hi,
                "upper shoulder c={c} {} out of [{lo}, {hi}]",
                up_eased[c]
            );
        }

        // Lower shoulder (sin ~ -0.707): smoothstep pulls the opposite way,
        // toward the base, and stays bounded between base and glow.
        let t_down = -PI / 4.0 / rate;
        let (dr, de) = grapple_anchor_glow_eased(t_down);
        let (lr, le) = grapple_anchor_glow(t_down);
        let down_eased = flatten(dr, de);
        let down_legacy = flatten(lr, le);
        for c in 0..6 {
            let toward_base = if glow[c] >= base[c] {
                down_eased[c] <= down_legacy[c]
            } else {
                down_eased[c] >= down_legacy[c]
            };
            assert!(
                toward_base,
                "lower shoulder c={c} eased {} vs legacy {}",
                down_eased[c], down_legacy[c]
            );
            let lo = base[c].min(glow[c]) - 1e-5;
            let hi = base[c].max(glow[c]) + 1e-5;
            assert!(
                down_eased[c] >= lo && down_eased[c] <= hi,
                "lower shoulder c={c} {} out of [{lo}, {hi}]",
                down_eased[c]
            );
        }

        // Non-finite time returns the base tuples exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let (rgb, em) = grapple_anchor_glow_eased(bad);
            assert_eq!(rgb, GRAPPLE_ANCHOR_BASE_RGB);
            assert_eq!(em, GRAPPLE_ANCHOR_BASE_EMISSIVE);
        }

        // Periodic with period TAU / rate.
        let period = TAU / rate;
        let (pr, pe) = grapple_anchor_glow_eased(0.73);
        let (qr, qe) = grapple_anchor_glow_eased(0.73 + period);
        for c in 0..3 {
            assert!((pr[c] - qr[c]).abs() < 1e-4);
            assert!((pe[c] - qe[c]).abs() < 1e-4);
        }

        // Sweep t 0..=120: finite positive, bounded per channel, deterministic.
        for i in 0..=1200 {
            let t = i as f32 * 0.1;
            let (rgb, em) = grapple_anchor_glow_eased(t);
            let all = flatten(rgb, em);
            for (c, v) in all.into_iter().enumerate() {
                assert!(v.is_finite() && v > 0.0, "bad component {c}={v} at t={t}");
                let lo = base[c].min(glow[c]) - 1e-5;
                let hi = base[c].max(glow[c]) + 1e-5;
                assert!(
                    v >= lo && v <= hi,
                    "component {c}={v} out of [{lo}, {hi}] at t={t}"
                );
            }
            assert_eq!((rgb, em), grapple_anchor_glow_eased(t));
        }
    }

    #[test]
    fn grapple_glow_eased_runtime_composes_with_eased_glow_boost() {
        let aim_peak = 1.0 + GRAPPLE_AIM_APPEAR_GLOW_AMP;
        let anchor_peak = 1.0 + GRAPPLE_ANCHOR_ATTACH_GLOW_AMP;
        assert!((grapple_aim_appear_glow_eased(0.0) - aim_peak).abs() < 1e-5);
        assert_eq!(grapple_aim_appear_glow_eased(GRAPPLE_AIM_APPEAR_POP_S), 1.0);
        assert!((grapple_anchor_attach_glow_eased(0.0) - anchor_peak).abs() < 1e-5);
        assert_eq!(
            grapple_anchor_attach_glow_eased(GRAPPLE_ANCHOR_ATTACH_POP_S),
            1.0
        );

        let aim_settled_boost = grapple_aim_appear_glow_eased(GRAPPLE_AIM_APPEAR_POP_S * 1.5);
        let aim_peak_boost = grapple_aim_appear_glow_eased(0.0);
        let anchor_settled_boost =
            grapple_anchor_attach_glow_eased(GRAPPLE_ANCHOR_ATTACH_POP_S * 1.5);
        let anchor_peak_boost = grapple_anchor_attach_glow_eased(0.0);
        assert_eq!(aim_settled_boost, 1.0);
        assert_eq!(anchor_settled_boost, 1.0);

        for i in 0..=800 {
            let t = i as f32 * 0.1;
            let (aim_rgb, aim_em) = grapple_aim_glow_eased(t);
            let (anchor_rgb, anchor_em) = grapple_anchor_glow_eased(t);
            for c in 0..3 {
                // Settled boost is exactly 1.0: composed channels equal the
                // eased glow channels exactly.
                let settled_aim_rgb = aim_rgb[c] * aim_settled_boost;
                let settled_aim_em = aim_em[c] * aim_settled_boost;
                assert_eq!(settled_aim_rgb, aim_rgb[c]);
                assert_eq!(settled_aim_em, aim_em[c]);
                let settled_anchor_rgb = anchor_rgb[c] * anchor_settled_boost;
                let settled_anchor_em = anchor_em[c] * anchor_settled_boost;
                assert_eq!(settled_anchor_rgb, anchor_rgb[c]);
                assert_eq!(settled_anchor_em, anchor_em[c]);

                // Peak boost equals 1 + AMP: composed channels equal eased
                // glow * (1 + AMP) within 1e-5.
                let peak_aim_rgb = aim_rgb[c] * aim_peak_boost;
                let peak_aim_em = aim_em[c] * aim_peak_boost;
                assert!((peak_aim_rgb - aim_rgb[c] * aim_peak).abs() < 1e-5);
                assert!((peak_aim_em - aim_em[c] * aim_peak).abs() < 1e-5);
                let peak_anchor_rgb = anchor_rgb[c] * anchor_peak_boost;
                let peak_anchor_em = anchor_em[c] * anchor_peak_boost;
                assert!((peak_anchor_rgb - anchor_rgb[c] * anchor_peak).abs() < 1e-5);
                assert!((peak_anchor_em - anchor_em[c] * anchor_peak).abs() < 1e-5);

                for v in [
                    settled_aim_rgb,
                    settled_aim_em,
                    peak_aim_rgb,
                    peak_aim_em,
                    settled_anchor_rgb,
                    settled_anchor_em,
                    peak_anchor_rgb,
                    peak_anchor_em,
                ] {
                    assert!(
                        v.is_finite() && v > 0.0,
                        "bad composed channel {v} at t={t} c={c}"
                    );
                }
            }
            // Determinism.
            assert_eq!((aim_rgb, aim_em), grapple_aim_glow_eased(t));
            assert_eq!((anchor_rgb, anchor_em), grapple_anchor_glow_eased(t));
        }

        // Legacy raw glow helpers still return legacy crest/trough values.
        let (lr, le) = grapple_aim_glow(FRAC_PI_2 / GRAPPLE_AIM_PULSE_RATE);
        for c in 0..3 {
            assert!((lr[c] - GRAPPLE_AIM_GLOW_RGB[c]).abs() < 1e-5);
            assert!((le[c] - GRAPPLE_AIM_GLOW_EMISSIVE[c]).abs() < 1e-5);
        }
        let (lr, le) = grapple_aim_glow(1.5 * PI / GRAPPLE_AIM_PULSE_RATE);
        for c in 0..3 {
            assert!((lr[c] - GRAPPLE_AIM_BASE_RGB[c]).abs() < 1e-5);
            assert!((le[c] - GRAPPLE_AIM_BASE_EMISSIVE[c]).abs() < 1e-5);
        }
        let (lr, le) = grapple_anchor_glow(FRAC_PI_2 / GRAPPLE_ANCHOR_PULSE_RATE);
        for c in 0..3 {
            assert!((lr[c] - GRAPPLE_ANCHOR_GLOW_RGB[c]).abs() < 1e-5);
            assert!((le[c] - GRAPPLE_ANCHOR_GLOW_EMISSIVE[c]).abs() < 1e-5);
        }
        let (lr, le) = grapple_anchor_glow(1.5 * PI / GRAPPLE_ANCHOR_PULSE_RATE);
        for c in 0..3 {
            assert!((lr[c] - GRAPPLE_ANCHOR_BASE_RGB[c]).abs() < 1e-5);
            assert!((le[c] - GRAPPLE_ANCHOR_BASE_EMISSIVE[c]).abs() < 1e-5);
        }
    }

    #[test]
    fn grapple_aim_marker_pos_reused_for_anchor_lift() {
        let anchor = Vec3::new(-4.0, 7.0, 2.5);
        let eye = anchor + Vec3::new(3.0, 1.5, 0.0);
        let p = grapple_aim_marker_pos(anchor, eye, GRAPPLE_AIM_OFFSET_M);
        assert!(p.is_finite());
        let dir = Vec3::new(3.0, 1.5, 0.0).normalize();
        assert!((p - (anchor + dir * GRAPPLE_AIM_OFFSET_M)).length() < 1e-5);
        assert!((p - anchor).length() > 0.0);
        // Lifted toward the eye: strictly closer to it than the raw anchor.
        assert!((eye - p).length() < (eye - anchor).length());
    }
}
