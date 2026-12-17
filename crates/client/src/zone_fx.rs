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
//! Height breath: the wall height also breathes gently. In `update_zone_wall`
//! `transform.scale.y` is multiplied by the pure guarded smoothstep-eased
//! [`zone_wall_height_breath_eased`]`(t)` factor oscillating `1.0 +-`
//! [`ZONE_WALL_HEIGHT_BREATH_AMP`] (0.012, i.e. +-0.48 m over the 40 m wall)
//! at [`ZONE_WALL_HEIGHT_BREATH_RAD_PER_S`] (1.7 rad/s, ~3.7 s cycle,
//! non-finite time -> 1.0): the raw sine phase is mapped through cubic
//! smoothstep `w * w * (3.0 - 2.0 * w)` so the top edge has zero slope at its
//! crest and trough and moves faster along the shoulders. The legacy raw
//! [`zone_wall_height_breath`] stays unchanged for compatibility and tests.
//! While the wall breathes the horizontal x/z radius scale stays exact to the
//! server boundary, so the gameplay boundary is unchanged. Colour, flash,
//! alpha and tint behaviour are otherwise unchanged.
//!
//! Look: vertex colours are linear RGBA with the wall rgb at every ring and
//! alpha fading from [`ZONE_WALL_BASE_ALPHA`] at the ground to 0.0 at the
//! top, so the wall reads as a bright ground-anchored glow that thins into
//! the sky. The material's `base_color` multiplies those vertex colours: it
//! is neutral white (linear `[1.0, 1.0, 1.0]`, the same rendered colour the
//! old sRGB white produced) inside the zone, and an HDR warm orange-red
//! multiplier ([`ZONE_WALL_DANGER_TINT_RGB`]) outside the zone via
//! [`wall_tint_rgb`] / [`wall_base_color`], turning the electric-blue wall
//! into a danger glow. Crossing the zone boundary does not snap the tint:
//! `update_zone_wall` keeps a per-system raw danger blend in `0.0..=1.0`
//! stepped toward 1.0 while outside / 0.0 while inside by
//! [`wall_danger_blend_step`] at [`ZONE_WALL_DANGER_FADE_PER_S`] (4.0/s, a
//! full 0.25 s cross-fade), then maps that stepped raw blend through the
//! smoothstep-eased [`wall_danger_blend_eased`] at runtime and renders the
//! eased value through [`wall_tint_rgb_blend`] / [`wall_base_color_blend`]
//! so the wall eases smoothly between electric blue and the warm orange-red
//! danger glow with zero slope at the neutral and full-danger ends; the
//! linear helpers themselves stay unchanged for compatibility and tests.
//! The material is unlit (pure emissive look, independent of sun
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
//! modulated at runtime by [`wall_alpha_pulse_eased`] between
//! [`ZONE_WALL_PULSE_MIN_ALPHA`] and 1.0 at [`ZONE_WALL_PULSE_RAD_PER_S`],
//! and its base-colour rgb is multiplied by [`ZONE_WALL_DANGER_TINT_RGB`] so
//! the electric-blue vertex colour shifts to a warm orange-red danger glow.
//! Both the rgb shift and the alpha pulse strength are driven by the same raw
//! danger blend over [`ZONE_WALL_DANGER_FADE_PER_S`] (full 0.25 s cross-fade)
//! instead of snapping at the boundary, mapped through the smoothstep
//! [`wall_danger_blend_eased`] at runtime so the transition eases in and out
//! with zero slope at both ends: the pulse strength interpolates from the
//! gentle inside breath toward the strong outside pulse via
//! [`wall_shimmer_alpha_blend_eased`] in sync with the tint (boolean
//! [`wall_shimmer_alpha`] keeps the unblended legacy endpoints); the raw
//! blend step ignores non-finite or non-positive `dt` and clamps
//! non-finite/out-of-range blend state so the tint and alpha can never
//! receive NaN or inf. Inside the zone the wall breathes gently via
//! [`wall_inside_pulse_eased`] between [`ZONE_WALL_INSIDE_MIN_ALPHA`] and 1.0
//! at [`ZONE_WALL_INSIDE_RAD_PER_S`] and the blend eases back to electric
//! blue; non-finite time stays steady at 1.0. The runtime alpha display
//! curves apply cubic smoothstep easing (`s * s * (3.0 - 2.0 * s)`) to the
//! raw sine phase so the pulses have zero slope at their crest and trough,
//! while the legacy raw helpers [`wall_alpha_pulse`], [`wall_inside_pulse`]
//! and [`wall_shimmer_alpha_blend`] stay unchanged for compatibility and
//! tests. The alpha multiplier composes with the baked vertex-alpha fade, so
//! the top-to-ground gradient is preserved.
//!
//! Danger tint breath: while the local player is outside the zone the linear
//! RGB tint multiplier from [`wall_tint_rgb_flash`] also breathes per channel.
//! The runtime helper [`wall_tint_breath_scale_eased`]`(t, blend)` clamps the
//! eased danger blend `b` into `0.0..=1.0` (non-finite -> 0.0), maps the raw
//! sine phase `w = 0.5 + 0.5 * sin(t * ZONE_WALL_PULSE_RAD_PER_S)` through
//! cubic smoothstep `e = w * w * (3.0 - 2.0 * w)`, and returns `1.0 +
//! ZONE_WALL_DANGER_TINT_BREATH_AMP * b * (2.0 * e - 1.0)`: 0.92x..=1.08x at
//! blend 1.0 at the outside pulse rate, exactly 1.0 at blend 0.0, with zero
//! slope at the tint crest and trough and faster shoulders. Non-finite time
//! returns 1.0; non-finite blend falls back to 0.0 so the multiplier stays
//! 1.0. The eased breath is composed with the flash by
//! [`wall_tint_rgb_flash_breath_eased`] / [`wall_base_color_flash_breath_eased`]
//! and wired in `update_zone_wall`, which passes the smoothstep-mapped
//! [`wall_danger_blend_eased`] value as the runtime blend; at blend 0.0
//! (inside the zone) the multiplier is exactly 1.0 so the safe wall is
//! unchanged, and alpha stays the smoothstep-eased shimmer pulse from
//! [`wall_shimmer_alpha_blend_eased`]. The legacy raw helpers
//! [`wall_tint_breath_scale`], [`wall_tint_rgb_flash_breath`] and
//! [`wall_base_color_flash_breath`] stay unchanged for compatibility and
//! tests.
//!
//! Closing flash: when the zone radius shrinks while the wall is shown,
//! `update_zone_wall` tops up a `ZONE_WALL_CLOSE_FLASH_S` (0.6 s) countdown;
//! the runtime flash brightness is driven through the smoothstep-eased
//! [`wall_close_flash_eased`], which returns a `0.0..=`
//! [`ZONE_WALL_CLOSE_FLASH_AMP`] (0.45) brightness boost with the same peak
//! and window but maps the remaining timer through `t * t * (3.0 - 2.0 * t)`
//! so the flash holds near its peak briefly and eases smoothly to zero with
//! zero slope at both ends. [`wall_tint_rgb_flash`] /
//! [`wall_base_color_flash`] multiply the linear RGB tint by `1.0 + flash`
//! (composing with the neutral/danger blend) while alpha stays the
//! smoothstep-eased shimmer pulse. The flash stays at peak while the radius keeps shrinking and
//! decays after it stops; hidden walls reset the tracking; all guards fall
//! back to no flash. The legacy linear [`wall_close_flash`] stays unchanged
//! for compatibility and tests.
//!
//! Breach flash: when the local player crosses from inside the zone to
//! outside it while the wall is shown, `update_zone_wall` tops up a
//! `ZONE_WALL_BREACH_FLASH_S` (0.45 s) countdown; the runtime brightness is
//! driven through the smoothstep-eased [`wall_breach_flash_eased`], which
//! has the same peak (`0.0..=` [`ZONE_WALL_BREACH_FLASH_AMP`], 0.35, below
//! the closing-flash peak) and window as the legacy linear curve but maps
//! the remaining timer through `t * t * (3.0 - 2.0 * t)` so the flash holds
//! near peak briefly and eases smoothly to zero with zero slope at both
//! ends, flaring briefly to warn the player they just stepped into the
//! damage zone. The legacy linear [`wall_breach_flash`] stays unchanged for
//! compatibility and tests. [`wall_breach_edge`] fires only on an
//! inside-to-outside transition
//! (never on the first shown frame or on every outside frame), and the two
//! flash timers stay independent: [`wall_flash_combined`] feeds the larger
//! of the closing and breach flashes to [`wall_tint_rgb_flash`] /
//! [`wall_base_color_flash`] (keeping its clamp at `ZONE_WALL_CLOSE_FLASH_AMP`
//! intact). Hidden walls and first shown frames reset the tracking so only
//! a genuine inside-to-outside transition fires it.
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

/// Linear blend-units per second of the zone wall's eased danger-tint
/// transition between electric blue (blend 0.0) and the warm danger tint
/// (blend 1.0): 4.0/s gives a full 0.25 s cross-fade when crossing the zone
/// boundary.
pub const ZONE_WALL_DANGER_FADE_PER_S: f32 = 4.0;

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

/// Legacy raw vertical height-breath scale factor for the zone boundary wall
/// at time `t` seconds: non-finite `t` returns 1.0 (resting height); otherwise
/// `1.0 + ZONE_WALL_HEIGHT_BREATH_AMP * sin(t *
/// ZONE_WALL_HEIGHT_BREATH_RAD_PER_S)`, a slow height breath oscillating
/// between 0.988 and 1.012 (~±0.48 m over the 40 m wall). Always finite and
/// positive, bounded `[1.0 - ZONE_WALL_HEIGHT_BREATH_AMP, 1.0 +
/// ZONE_WALL_HEIGHT_BREATH_AMP]`, periodic with `TAU /
/// ZONE_WALL_HEIGHT_BREATH_RAD_PER_S` (~3.7 s), deterministic. Pure. Kept
/// unchanged for compatibility and tests; `update_zone_wall` uses the
/// smoothstep-eased [`zone_wall_height_breath_eased`] runtime helper instead.
#[allow(dead_code)] // legacy raw zone-wall helper kept for compatibility and tests
pub fn zone_wall_height_breath(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + ZONE_WALL_HEIGHT_BREATH_AMP * (t * ZONE_WALL_HEIGHT_BREATH_RAD_PER_S).sin()
}

/// Smoothstep-eased vertical height-breath scale factor for the zone boundary
/// wall at time `t` seconds: non-finite `t` returns 1.0 (resting height);
/// otherwise the raw sine phase `r = sin(t * ZONE_WALL_HEIGHT_BREATH_RAD_PER_S)`
/// is mapped from `-1.0..=1.0` to `w = 0.5 + 0.5 * r` (clamped into
/// `0.0..=1.0`), eased through the cubic smoothstep `e = w * w * (3.0 - 2.0 *
/// w)`, and scaled as `1.0 + ZONE_WALL_HEIGHT_BREATH_AMP * (2.0 * e - 1.0)`.
/// Easing the phase gives the height breath zero slope at its crest and trough
/// so the wall's top edge lingers briefly at its tallest and shortest, and
/// rises/falls faster along the shoulders than the legacy sine curve. Matches
/// [`zone_wall_height_breath`] at the crest (`+AMP`), trough (`-AMP`) and
/// midpoint crossings (including `t = 0` -> `1.0`), and is always finite and
/// positive, bounded `[1.0 - ZONE_WALL_HEIGHT_BREATH_AMP, 1.0 +
/// ZONE_WALL_HEIGHT_BREATH_AMP]`, periodic with `TAU /
/// ZONE_WALL_HEIGHT_BREATH_RAD_PER_S`, deterministic. Pure. Multiplied onto
/// `transform.scale.y` in `update_zone_wall` (leaving `scale.x`/`scale.z`
/// exactly at the radius), so the wall's top edge gently breathes while its
/// horizontal boundary never moves.
pub fn zone_wall_height_breath_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let r = (t * ZONE_WALL_HEIGHT_BREATH_RAD_PER_S).sin();
    let w = (0.5 + 0.5 * r).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    1.0 + ZONE_WALL_HEIGHT_BREATH_AMP * (2.0 * e - 1.0)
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

/// Fractional vertical height-breath amplitude of the zone boundary wall:
/// `transform.scale.y` oscillates between `1.0 - ZONE_WALL_HEIGHT_BREATH_AMP`
/// (0.988) and `1.0 + ZONE_WALL_HEIGHT_BREATH_AMP` (1.012, ±0.48 m over the
/// 40 m wall) via the smoothstep-eased [`zone_wall_height_breath_eased`] at
/// runtime (the legacy raw [`zone_wall_height_breath`] stays unchanged for
/// compatibility and tests), while the x/z radius scale stays exact to the
/// server boundary so gameplay is unaffected.
pub const ZONE_WALL_HEIGHT_BREATH_AMP: f32 = 0.012;
/// Angular rate (radians per second) of the zone wall's vertical height
/// breath: ~3.7 s per cycle at 1.7 rad/s (`TAU / 1.7`).
pub const ZONE_WALL_HEIGHT_BREATH_RAD_PER_S: f32 = 1.7;

/// Duration (seconds) of the zone-wall closing flash: while the zone
/// radius shrinks, a countdown timer is topped up to this window and
/// decays linearly back to zero once shrinking stops.
pub const ZONE_WALL_CLOSE_FLASH_S: f32 = 0.6;
/// Peak fractional RGB brightening of the zone-wall closing flash: at a
/// fresh top-up the linear tint is multiplied by `1.0 + AMP` (1.45x).
pub const ZONE_WALL_CLOSE_FLASH_AMP: f32 = 0.45;
/// Minimum radius decrease (metres) between shown frames that counts as
/// the zone shrinking and tops up the closing-flash timer (guards
/// against sub-millimetre float jitter).
pub const ZONE_WALL_CLOSE_EPS_M: f32 = 1e-4;

/// Duration (seconds) of the zone-wall boundary-breach flash: when the
/// local player crosses from inside the zone to outside it while the wall
/// is shown, a countdown timer is armed to this window and decays linearly
/// back to zero.
pub const ZONE_WALL_BREACH_FLASH_S: f32 = 0.45;
/// Peak fractional RGB brightening of the zone-wall breach flash: at the
/// transition frame the linear tint is multiplied by `1.0 + AMP` (1.35x).
/// Kept below [`ZONE_WALL_CLOSE_FLASH_AMP`] so the existing flash clamp in
/// [`wall_tint_rgb_flash`] never truncates it.
pub const ZONE_WALL_BREACH_FLASH_AMP: f32 = 0.35;

/// Fractional RGB brightness swing of the zone-wall danger-tint breath:
/// while the local player is outside the zone, the linear tint multiplier
/// breathes between `1.0 - AMP` (0.92x) and `1.0 + AMP` (1.08x) at the
/// outside pulse rate [`ZONE_WALL_PULSE_RAD_PER_S`] via the smoothstep-eased
/// [`wall_tint_breath_scale_eased`] at runtime (the legacy raw
/// [`wall_tint_breath_scale`] stays unchanged for compatibility and tests),
/// scaled by the eased danger blend and with zero slope at crest and trough,
/// so the warm orange-red glow feels alive while the safe inside wall is
/// untouched.
/// Kept well below [`ZONE_WALL_CLOSE_FLASH_AMP`] so the closing-flash peak
/// still reads brighter than the breath crest.
pub const ZONE_WALL_DANGER_TINT_BREATH_AMP: f32 = 0.08;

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

/// Blended wall alpha multiplier at time `t` for danger blend `blend` in
/// `0.0..=1.0`: `1.0` for non-finite `t`; non-finite `blend` falls back to
/// `0.0` (inside breath) and finite values clamp. At blend `0.0` returns
/// [`wall_inside_pulse`]`(t)`, at `1.0` returns [`wall_alpha_pulse`]`(t,
/// true)`, and linearly interpolates the two multipliers in between, so
/// the pulse strength eases in sync with the danger tint. Always finite
/// and in `[min(inside, outside), max(inside, outside)]`; deterministic. Pure.
pub fn wall_shimmer_alpha_blend(t: f32, blend: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let b = if blend.is_finite() {
        blend.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let inside = wall_inside_pulse(t);
    if b <= 0.0 {
        return inside;
    }
    let outside = wall_alpha_pulse(t, true);
    if b >= 1.0 {
        return outside;
    }
    inside + (outside - inside) * b
}

/// Smoothstep-eased outside-zone danger pulse for the wall material alpha:
/// `1.0` while the local player is inside the zone (`outside == false`) or
/// when `t` is non-finite; otherwise the raw sine phase `s = 0.5 + 0.5 *
/// sin(t * ZONE_WALL_PULSE_RAD_PER_S)` (clamped into `0.0..=1.0`) is mapped
/// through the cubic smoothstep `e = s * s * (3.0 - 2.0 * s)` and scaled
/// between [`ZONE_WALL_PULSE_MIN_ALPHA`] and 1.0. Easing the phase gives the
/// pulse zero slope at its crest and trough so the wall lingers briefly at
/// full brightness and at its dimmest instead of snapping through them, and
/// makes it rise faster along the upper shoulder than the legacy sine curve.
/// Matches [`wall_alpha_pulse`] exactly at the crest (`s = 1`), trough
/// (`s = 0`) and midpoint crossings (`s = 0.5`), where smoothstep equals the
/// identity, and is bounded `[ZONE_WALL_PULSE_MIN_ALPHA, 1.0]`, finite,
/// periodic with `TAU / ZONE_WALL_PULSE_RAD_PER_S`, deterministic, and pure.
/// The legacy [`wall_alpha_pulse`] stays unchanged for compatibility and
/// tests; `update_zone_wall` uses this eased runtime helper.
pub fn wall_alpha_pulse_eased(t: f32, outside: bool) -> f32 {
    if !outside || !t.is_finite() {
        return 1.0;
    }
    let s = (0.5 + 0.5 * (t * ZONE_WALL_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = s * s * (3.0 - 2.0 * s);
    ZONE_WALL_PULSE_MIN_ALPHA + (1.0 - ZONE_WALL_PULSE_MIN_ALPHA) * e
}

/// Smoothstep-eased subtle inside-zone breath for the wall material alpha:
/// `1.0` for non-finite `t`; otherwise the raw sine phase `s = 0.5 + 0.5 *
/// sin(t * ZONE_WALL_INSIDE_RAD_PER_S)` (clamped into `0.0..=1.0`) is mapped
/// through the cubic smoothstep `e = s * s * (3.0 - 2.0 * s)` and scaled
/// between [`ZONE_WALL_INSIDE_MIN_ALPHA`] and 1.0. Just like the eased
/// danger pulse, the smoothstep gives the gentle safe-zone breath zero slope
/// at its crest and trough so it eases in and out softly instead of turning
/// sharply. Matches [`wall_inside_pulse`] exactly at the crest, trough and
/// midpoint crossings (`s` = 1, 0, 0.5, where smoothstep equals the
/// identity), and is bounded `[ZONE_WALL_INSIDE_MIN_ALPHA, 1.0]`, finite,
/// periodic with `TAU / ZONE_WALL_INSIDE_RAD_PER_S`, deterministic, and pure.
/// The legacy [`wall_inside_pulse`] stays unchanged for compatibility and
/// tests; `update_zone_wall` uses this eased runtime helper.
pub fn wall_inside_pulse_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let s = (0.5 + 0.5 * (t * ZONE_WALL_INSIDE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = s * s * (3.0 - 2.0 * s);
    ZONE_WALL_INSIDE_MIN_ALPHA + (1.0 - ZONE_WALL_INSIDE_MIN_ALPHA) * e
}

/// Smoothstep-eased blended wall alpha multiplier at time `t` for danger
/// blend `blend`: same guards and blend semantics as
/// [`wall_shimmer_alpha_blend`], but interpolating the eased pulses
/// [`wall_inside_pulse_eased`] and [`wall_alpha_pulse_eased`] instead of the
/// legacy sines. Non-finite `t` returns `1.0`; non-finite `blend` falls back
/// to `0.0` (inside eased breath) and finite values clamp into `0.0..=1.0`.
/// At blend `0.0` returns [`wall_inside_pulse_eased`]`(t)`, at `1.0` returns
/// [`wall_alpha_pulse_eased`]`(t, true)`, and linearly interpolates the two
/// eased multipliers in between. Always finite, bounded
/// `[min(ZONE_WALL_PULSE_MIN_ALPHA, ZONE_WALL_INSIDE_MIN_ALPHA), 1.0]`,
/// deterministic, and pure. The legacy [`wall_shimmer_alpha_blend`] stays
/// unchanged for compatibility and tests; `update_zone_wall` uses this eased
/// runtime helper.
pub fn wall_shimmer_alpha_blend_eased(t: f32, blend: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let b = if blend.is_finite() {
        blend.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let inside = wall_inside_pulse_eased(t);
    if b <= 0.0 {
        return inside;
    }
    let outside = wall_alpha_pulse_eased(t, true);
    if b >= 1.0 {
        return outside;
    }
    inside + (outside - inside) * b
}

/// Brightness boost of the zone-wall closing flash for remaining
/// `timer` seconds: `0.0` for non-positive or non-finite `timer`;
/// otherwise `ZONE_WALL_CLOSE_FLASH_AMP * (timer /
/// ZONE_WALL_CLOSE_FLASH_S).clamp(0.0, 1.0)` - full peak
/// [`ZONE_WALL_CLOSE_FLASH_AMP`] (0.45) at `timer >=
/// ZONE_WALL_CLOSE_FLASH_S`, decaying linearly to 0 at `timer == 0`.
/// Bounded `0.0..=AMP`, finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear curve kept for compatibility and tests; runtime uses wall_close_flash_eased
pub fn wall_close_flash(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    let t = (timer / ZONE_WALL_CLOSE_FLASH_S).clamp(0.0, 1.0);
    ZONE_WALL_CLOSE_FLASH_AMP * t
}

/// Brightness boost of the zone-wall boundary-breach flash for remaining
/// `timer` seconds: `0.0` for non-positive or non-finite `timer`; otherwise
/// `ZONE_WALL_BREACH_FLASH_AMP * (timer / ZONE_WALL_BREACH_FLASH_S).clamp(0.0,
/// 1.0)` - full peak [`ZONE_WALL_BREACH_FLASH_AMP`] (0.35) at `timer >=
/// ZONE_WALL_BREACH_FLASH_S`, decaying linearly to 0 at `timer == 0`.
/// Bounded `0.0..=AMP`, finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear curve kept for compatibility and tests; runtime uses wall_breach_flash_eased
pub fn wall_breach_flash(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    let t = (timer / ZONE_WALL_BREACH_FLASH_S).clamp(0.0, 1.0);
    ZONE_WALL_BREACH_FLASH_AMP * t
}

/// Eased brightness boost of the zone-wall closing flash for remaining
/// `timer` seconds: `0.0` for non-positive or non-finite `timer`; otherwise
/// `t = (timer / ZONE_WALL_CLOSE_FLASH_S).clamp(0.0, 1.0)` mapped through the
/// smoothstep `t * t * (3.0 - 2.0 * t)` and scaled by
/// `ZONE_WALL_CLOSE_FLASH_AMP` (0.45): full peak at `timer >=
/// ZONE_WALL_CLOSE_FLASH_S`, easing to 0 with zero slope at both ends so the
/// closing flash holds near its peak briefly and then fades smoothly (below
/// the linear curve in the lower half, equal at the midpoint, above it in
/// the upper half). Bounded `0.0..=AMP`, non-decreasing with `timer`, finite
/// and deterministic. Pure.
pub fn wall_close_flash_eased(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    let t = (timer / ZONE_WALL_CLOSE_FLASH_S).clamp(0.0, 1.0);
    ZONE_WALL_CLOSE_FLASH_AMP * t * t * (3.0 - 2.0 * t)
}

/// Eased brightness boost of the zone-wall boundary-breach flash for
/// remaining `timer` seconds: `0.0` for non-positive or non-finite `timer`;
/// otherwise `t = (timer / ZONE_WALL_BREACH_FLASH_S).clamp(0.0, 1.0)` mapped
/// through the smoothstep `t * t * (3.0 - 2.0 * t)` and scaled by
/// `ZONE_WALL_BREACH_FLASH_AMP` (0.35): full peak at `timer >=
/// ZONE_WALL_BREACH_FLASH_S`, easing to 0 with zero slope at both ends so
/// the breach flash holds near its peak briefly and then fades smoothly.
/// Bounded `0.0..=AMP`, non-decreasing with `timer`, finite and
/// deterministic. Pure.
pub fn wall_breach_flash_eased(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    let t = (timer / ZONE_WALL_BREACH_FLASH_S).clamp(0.0, 1.0);
    ZONE_WALL_BREACH_FLASH_AMP * t * t * (3.0 - 2.0 * t)
}

/// True only on an inside-to-outside transition while the wall is shown:
/// `prev_outside == Some(false) && outside`. A `None` previous state (first
/// shown frame, or after the wall was hidden) never fires, so the flash
/// triggers once per crossing rather than on every outside frame. Pure.
pub fn wall_breach_edge(prev_outside: Option<bool>, outside: bool) -> bool {
    prev_outside == Some(false) && outside
}

/// Combined flash strength fed to [`wall_tint_rgb_flash`] /
/// [`wall_base_color_flash`]: the larger of the closing flash and breach
/// flash, with each value clamped to `0.0..=ZONE_WALL_CLOSE_FLASH_AMP` and
/// any non-finite input treated as `0.0` (so NaN/inf can never brighten or
/// dim the wall). Bounded `0.0..=ZONE_WALL_CLOSE_FLASH_AMP`, finite and
/// deterministic. Pure.
pub fn wall_flash_combined(close_flash: f32, breach_flash: f32) -> f32 {
    let clamp = |f: f32| {
        if f.is_finite() {
            f.clamp(0.0, ZONE_WALL_CLOSE_FLASH_AMP)
        } else {
            0.0
        }
    };
    clamp(close_flash).max(clamp(breach_flash))
}

/// Composed wall alpha multiplier: 1.0 for non-finite time; while outside
/// the zone, the strong [`wall_alpha_pulse`] danger pulse; inside the zone,
/// the subtle [`wall_inside_pulse`] breath. Multiplies the baked vertex
/// alpha so the wall's top-to-ground fade stays intact. Delegates to
/// [`wall_shimmer_alpha_blend`] at blend 1.0 / 0.0.
#[allow(dead_code)] // boolean endpoint API kept for compatibility and tests; update uses the blend form
pub fn wall_shimmer_alpha(t: f32, outside: bool) -> f32 {
    wall_shimmer_alpha_blend(t, if outside { 1.0 } else { 0.0 })
}

/// Step the zone-wall danger tint blend toward its target: `1.0` while
/// `outside`, `0.0` while inside, moving linearly by at most
/// `dt * ZONE_WALL_DANGER_FADE_PER_S`, never overshooting. Non-finite or
/// out-of-range `current` clamps into `0.0..=1.0` (non-finite -> 0.0);
/// non-finite or non-positive `dt` returns the clamped current unchanged.
/// Always finite and in `0.0..=1.0`; deterministic. Pure.
pub fn wall_danger_blend_step(current: f32, outside: bool, dt: f32) -> f32 {
    let cur = if current.is_finite() {
        current.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if !dt.is_finite() || dt <= 0.0 {
        return cur;
    }
    let target = if outside { 1.0 } else { 0.0 };
    let step = (dt * ZONE_WALL_DANGER_FADE_PER_S).max(0.0);
    if cur < target {
        (cur + step).min(target)
    } else {
        (cur - step).max(target)
    }
}

/// Next raw zone-wall danger blend for one frame: while `visible` is true,
/// steps `current` toward `1.0` while `outside` / `0.0` while inside exactly
/// like [`wall_danger_blend_step`]; while `visible` is false, returns exactly
/// `0.0` without stepping. The hidden-wall reset prevents a stale danger
/// blend from accumulating while the wall is hidden (`lobby_state != 2` or an
/// invalid radius): `outside` is derived from the local player position and
/// `zone_radius`, which can remain stale after a match ends, so stepping the
/// blend during hidden frames could ramp it to `1.0` in the background and
/// leak a spurious warm danger tint and strong pulse into the first shown
/// frames of the next match. `update_zone_wall` feeds this result to
/// [`wall_danger_blend_eased`]; hidden frames always yield `0.0` and shown
/// frames match `wall_danger_blend_step`, so the result is always finite and
/// in `0.0..=1.0`, deterministic and pure.
pub fn zone_wall_danger_blend_next(current: f32, outside: bool, dt: f32, visible: bool) -> f32 {
    if visible {
        wall_danger_blend_step(current, outside, dt)
    } else {
        0.0
    }
}

/// Eased danger blend for the wall's runtime tint and pulse strength: maps
/// the linearly stepped raw blend in `0.0..=1.0` through smoothstep
/// `b * b * (3.0 - 2.0 * b)` so the transition between the safe inside look
/// and the danger tint/pulse eases in and out with zero slope at both ends
/// instead of moving linearly. Non-finite `blend` falls back to `0.0`;
/// finite values clamp into `0.0..=1.0` before mapping, so `0.0` or below
/// returns exactly `0.0` and `1.0` or above returns exactly `1.0`. The curve
/// matches the identity at `0.0`, `0.5` and `1.0`, stays below the blend in
/// the lower half (`0.25` -> `0.15625`) and above it in the upper half
/// (`0.75` -> `0.84375`), and is symmetric about `0.5`. Monotone
/// non-decreasing, bounded `0.0..=1.0`, finite and deterministic. Pure.
/// `update_zone_wall` maps the raw stepped blend from
/// [`wall_danger_blend_step`] through this helper and feeds the result to the
/// smoothstep-eased runtime pulse helper [`wall_shimmer_alpha_blend_eased`]
/// and [`wall_base_color_flash_breath_eased`]; the linear helpers and the
/// legacy raw pulse/breath helpers themselves stay unchanged for compatibility
/// and tests.
pub fn wall_danger_blend_eased(blend: f32) -> f32 {
    if !blend.is_finite() {
        return 0.0;
    }
    let b = blend.clamp(0.0, 1.0);
    b * b * (3.0 - 2.0 * b)
}

/// Linear RGB tint multiplier for danger blend `blend` in `0.0..=1.0`:
/// per-channel lerp from neutral white `[1.0, 1.0, 1.0]` (blend 0.0) to
/// [`ZONE_WALL_DANGER_TINT_RGB`] (blend 1.0). Non-finite `blend` falls back
/// to 0.0; finite values clamp. Always finite; deterministic. Pure.
pub fn wall_tint_rgb_blend(blend: f32) -> [f32; 3] {
    let b = if blend.is_finite() {
        blend.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if b >= 1.0 {
        return ZONE_WALL_DANGER_TINT_RGB;
    }
    [
        1.0 + (ZONE_WALL_DANGER_TINT_RGB[0] - 1.0) * b,
        1.0 + (ZONE_WALL_DANGER_TINT_RGB[1] - 1.0) * b,
        1.0 + (ZONE_WALL_DANGER_TINT_RGB[2] - 1.0) * b,
    ]
}

/// Material `base_color` for danger blend `blend` and `alpha`: linear RGBA
/// `(tint.r, tint.g, tint.b, alpha)` using [`wall_tint_rgb_blend`]. Alpha
/// guards match [`wall_base_color`]: non-finite -> 1.0, finite clamped to
/// `0.0..=1.0`. Pure.
pub fn wall_base_color_blend(blend: f32, alpha: f32) -> Color {
    let tint = wall_tint_rgb_blend(blend);
    let a = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    Color::linear_rgba(tint[0], tint[1], tint[2], a)
}

/// Linear RGB tint multiplier for danger blend `blend` with closing
/// flash strength `flash`: [`wall_tint_rgb_blend`]`(blend)` scaled
/// per channel by `1.0 + flash.clamp(0.0, ZONE_WALL_CLOSE_FLASH_AMP)`
/// (non-finite `flash` -> 0.0 so the result equals the unflashed
/// blend). Composes the neutral/danger blend with the HDR closing
/// brightening; always finite and deterministic. Pure.
pub fn wall_tint_rgb_flash(blend: f32, flash: f32) -> [f32; 3] {
    let tint = wall_tint_rgb_blend(blend);
    let f = if flash.is_finite() {
        flash.clamp(0.0, ZONE_WALL_CLOSE_FLASH_AMP)
    } else {
        0.0
    };
    let m = 1.0 + f;
    [tint[0] * m, tint[1] * m, tint[2] * m]
}

/// Material `base_color` for danger blend `blend`, shimmer `alpha` and
/// closing `flash`: linear RGBA `(tint.r, tint.g, tint.b, alpha)` using
/// [`wall_tint_rgb_flash`]. Alpha guards match [`wall_base_color_blend`]
/// (non-finite -> 1.0, finite clamped to `0.0..=1.0`), so alpha and the
/// shimmer pulse are untouched by the flash; with `flash == 0.0` the
/// result equals [`wall_base_color_blend`]`(blend, alpha)`. Pure.
#[allow(dead_code)] // unbreathing API kept for compatibility and tests; update uses the breath form
pub fn wall_base_color_flash(blend: f32, alpha: f32, flash: f32) -> Color {
    let tint = wall_tint_rgb_flash(blend, flash);
    let a = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    Color::linear_rgba(tint[0], tint[1], tint[2], a)
}

/// Legacy raw RGB brightness multiplier for the zone-wall danger-tint breath
/// at time `t` seconds and eased danger `blend`: non-finite `t` returns 1.0 (no
/// breath); otherwise `b = blend.clamp(0.0, 1.0)` (non-finite `blend` ->
/// 0.0) and returns `1.0 + ZONE_WALL_DANGER_TINT_BREATH_AMP * b * sin(t *
/// ZONE_WALL_PULSE_RAD_PER_S)`, breathing between 0.92x and 1.08x at full
/// danger (blend 1.0) at the same angular rate as the outside alpha pulse,
/// and exactly 1.0 at blend 0.0 so the safe inside wall never shimmers in
/// colour. Always finite, bounded `[1.0 - AMP, 1.0 + AMP]`, periodic with
/// `TAU / ZONE_WALL_PULSE_RAD_PER_S`, deterministic. Pure. Kept unchanged for
/// compatibility and tests; `update_zone_wall` uses the smoothstep-eased
/// [`wall_tint_breath_scale_eased`] runtime helper instead.
#[allow(dead_code)] // legacy raw zone-wall helper kept for compatibility and tests
pub fn wall_tint_breath_scale(t: f32, blend: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let b = if blend.is_finite() {
        blend.clamp(0.0, 1.0)
    } else {
        0.0
    };
    1.0 + ZONE_WALL_DANGER_TINT_BREATH_AMP * b * (t * ZONE_WALL_PULSE_RAD_PER_S).sin()
}

/// Smoothstep-eased RGB brightness multiplier for the zone-wall danger-tint
/// breath at time `t` seconds and eased danger `blend`: non-finite `t` returns
/// 1.0 (no breath); otherwise `b = blend.clamp(0.0, 1.0)` (non-finite `blend`
/// -> 0.0). At `b <= 0.0` returns exactly 1.0 so the safe inside wall never
/// shimmers in colour; otherwise the raw sine phase `w = 0.5 + 0.5 * sin(t *
/// ZONE_WALL_PULSE_RAD_PER_S)` (clamped into `0.0..=1.0`) is eased through the
/// cubic smoothstep `e = w * w * (3.0 - 2.0 * w)` and scaled as `1.0 +
/// ZONE_WALL_DANGER_TINT_BREATH_AMP * b * (2.0 * e - 1.0)`. Easing the phase
/// gives the tint breath zero slope at its crest and trough so the warm glow
/// lingers briefly at its brightest and dimmest, and swings faster along the
/// shoulders than the legacy sine curve. Matches [`wall_tint_breath_scale`] at
/// the crest, trough and midpoint crossings (including `t = 0` -> `1.0`),
/// breathes between 0.92x and 1.08x at full danger (blend 1.0) at
/// [`ZONE_WALL_PULSE_RAD_PER_S`], and is always finite, bounded `[1.0 - AMP,
/// 1.0 + AMP]`, periodic with `TAU / ZONE_WALL_PULSE_RAD_PER_S`,
/// deterministic. Pure. `update_zone_wall` uses this eased runtime helper via
/// [`wall_base_color_flash_breath_eased`].
pub fn wall_tint_breath_scale_eased(t: f32, blend: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let b = if blend.is_finite() {
        blend.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if b <= 0.0 {
        return 1.0;
    }
    let w = (0.5 + 0.5 * (t * ZONE_WALL_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    1.0 + ZONE_WALL_DANGER_TINT_BREATH_AMP * b * (2.0 * e - 1.0)
}

/// Legacy raw linear RGB tint multiplier for danger `blend` with
/// closing/breach `flash` and the danger-tint breath at time `t`: the
/// unchanged [`wall_tint_rgb_flash`]`(blend, flash)` tint scaled per channel
/// by [`wall_tint_breath_scale`]`(t, blend)`. With non-finite `t` or blend 0.0
/// the result equals [`wall_tint_rgb_flash`]`(blend, flash)` exactly; always
/// finite and deterministic. Pure. Kept unchanged for compatibility and tests;
/// `update_zone_wall` uses [`wall_tint_rgb_flash_breath_eased`] instead.
#[allow(dead_code)] // legacy raw zone-wall helper kept for compatibility and tests
pub fn wall_tint_rgb_flash_breath(blend: f32, flash: f32, t: f32) -> [f32; 3] {
    let tint = wall_tint_rgb_flash(blend, flash);
    let m = wall_tint_breath_scale(t, blend);
    [tint[0] * m, tint[1] * m, tint[2] * m]
}

/// Linear RGB tint multiplier for danger `blend` with closing/breach
/// `flash` and the smoothstep-eased danger-tint breath at time `t`: the
/// unchanged [`wall_tint_rgb_flash`]`(blend, flash)` tint scaled per channel
/// by [`wall_tint_breath_scale_eased`]`(t, blend)`. Matches
/// [`wall_tint_rgb_flash_breath`] at the breath crest, trough and midpoint
/// crossings; with non-finite `t` or blend 0.0 the result equals
/// [`wall_tint_rgb_flash`]`(blend, flash)` exactly. Always finite and
/// deterministic. Pure. `update_zone_wall` composes the runtime colour through
/// [`wall_base_color_flash_breath_eased`].
pub fn wall_tint_rgb_flash_breath_eased(blend: f32, flash: f32, t: f32) -> [f32; 3] {
    let tint = wall_tint_rgb_flash(blend, flash);
    let m = wall_tint_breath_scale_eased(t, blend);
    [tint[0] * m, tint[1] * m, tint[2] * m]
}

/// Legacy raw material `base_color` for danger `blend`, shimmer `alpha`,
/// closing/breach `flash` and the danger-tint breath at time `t`: linear RGBA
/// `(tint.r, tint.g, tint.b, alpha)` using [`wall_tint_rgb_flash_breath`].
/// Alpha guards match [`wall_base_color_flash`] exactly (non-finite -> 1.0,
/// finite clamped to `0.0..=1.0`), so the breath touches only rgb and the
/// shimmer pulse is untouched; with non-finite `t` or blend 0.0 the result
/// equals [`wall_base_color_flash`]`(blend, alpha, flash)` exactly. Pure. Kept
/// unchanged for compatibility and tests; `update_zone_wall` uses
/// [`wall_base_color_flash_breath_eased`] instead.
#[allow(dead_code)] // legacy raw zone-wall helper kept for compatibility and tests
pub fn wall_base_color_flash_breath(blend: f32, alpha: f32, flash: f32, t: f32) -> Color {
    let tint = wall_tint_rgb_flash_breath(blend, flash, t);
    let a = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    Color::linear_rgba(tint[0], tint[1], tint[2], a)
}

/// Material `base_color` for danger `blend`, shimmer `alpha`, closing/breach
/// `flash` and the smoothstep-eased danger-tint breath at time `t`: linear
/// RGBA `(tint.r, tint.g, tint.b, alpha)` using
/// [`wall_tint_rgb_flash_breath_eased`]. Alpha guards match
/// [`wall_base_color_flash`] exactly (non-finite -> 1.0, finite clamped to
/// `0.0..=1.0`), so the breath touches only rgb and the shimmer pulse is
/// untouched; with non-finite `t` or blend 0.0 the result equals
/// [`wall_base_color_flash`]`(blend, alpha, flash)` exactly. Pure. Runtime
/// helper used by `update_zone_wall`.
pub fn wall_base_color_flash_breath_eased(blend: f32, alpha: f32, flash: f32, t: f32) -> Color {
    let tint = wall_tint_rgb_flash_breath_eased(blend, flash, t);
    let a = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    Color::linear_rgba(tint[0], tint[1], tint[2], a)
}

/// Linear RGB tint multiplier for the zone wall material: warm danger
/// tint [`ZONE_WALL_DANGER_TINT_RGB`] while `outside`, otherwise neutral
/// white `[1.0, 1.0, 1.0]` (keeps the baked electric-blue vertex colour).
/// Delegates to [`wall_tint_rgb_blend`] at blend 1.0 / 0.0. Pure and
/// deterministic.
#[allow(dead_code)] // boolean endpoint API kept for compatibility and tests; update uses the blend form
pub fn wall_tint_rgb(outside: bool) -> [f32; 3] {
    wall_tint_rgb_blend(if outside { 1.0 } else { 0.0 })
}

/// Material `base_color` for the zone wall: linear RGBA
/// `(tint.r, tint.g, tint.b, alpha)` using [`wall_tint_rgb`]. Non-finite
/// or out-of-range alpha is clamped to `0.0..=1.0` with non-finite falling
/// back to `1.0`, so the material can never receive NaN/inf alpha. Pure.
/// Uses `Color::linear_rgba`, so neutral white inside the zone renders
/// identically to the previous `Color::srgba(1.0, 1.0, 1.0, alpha)` (sRGB
/// 1.0 is linear 1.0, alpha unchanged) while allowing HDR rgb multipliers
/// above 1.0 for the outside danger tint. Delegates to
/// [`wall_base_color_blend`] at blend 1.0 / 0.0.
#[allow(dead_code)] // boolean endpoint API kept for compatibility and tests; update uses the blend form
pub fn wall_base_color(outside: bool, alpha: f32) -> Color {
    wall_base_color_blend(if outside { 1.0 } else { 0.0 }, alpha)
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
/// material `base_color` via [`wall_base_color_blend`]: while the local
/// player is inside the zone the wall stays electric blue and breathes
/// gently; while they are outside it pulses strongly in alpha and shifts to
/// the warm orange-red danger tint ([`ZONE_WALL_DANGER_TINT_RGB`]). Both the
/// tint and the alpha pulse strength cross-fade instead of snapping: a
/// per-system `Local<f32>` raw danger blend in `0.0..=1.0` is stepped toward
/// 1.0 while outside / 0.0 while inside by [`wall_danger_blend_step`] using
/// the frame delta at [`ZONE_WALL_DANGER_FADE_PER_S`] (full 0.25 s
/// transition; non-finite or non-positive `dt` leaves the blend unchanged,
/// non-finite/out-of-range state is clamped), then mapped through the
/// smoothstep [`wall_danger_blend_eased`] so the transition eases in and out
/// with zero slope at both ends. The eased tint and pulse are rendered
/// through [`wall_base_color_flash_breath_eased`] and the smoothstep-eased
/// [`wall_shimmer_alpha_blend_eased`] with that smoothstep-mapped danger
/// value, so entering and leaving the zone transitions tint and pulse in sync
/// while the raw `Local<f32>` keeps the original linear step timing and
/// target. While the wall is hidden (`lobby_state != 2` or an invalid radius)
/// the raw blend is reset to `0.0` every frame via
/// [`zone_wall_danger_blend_next`] instead of being stepped, so stale danger
/// state from hidden frames cannot accumulate and the next shown match starts
/// neutral with no leaked warm danger tint; while shown the linear step plus
/// eased map are unchanged. The runtime pulse helpers [`wall_alpha_pulse_eased`] and
/// [`wall_inside_pulse_eased`], the runtime danger-tint breath
/// [`wall_tint_breath_scale_eased`] (via the composed
/// [`wall_tint_rgb_flash_breath_eased`] /
/// [`wall_base_color_flash_breath_eased`] helpers) and the runtime height
/// breath [`zone_wall_height_breath_eased`] ease the raw sine phase through
/// cubic smoothstep so the breathing has zero slope at crest and trough and
/// moves faster along the shoulders; the legacy raw helpers
/// [`wall_alpha_pulse`], [`wall_inside_pulse`], [`wall_shimmer_alpha_blend`],
/// [`zone_wall_height_breath`], [`wall_tint_breath_scale`],
/// [`wall_tint_rgb_flash_breath`] and [`wall_base_color_flash_breath`] stay
/// unchanged for compatibility and tests.
/// While the wall is shown and the zone radius decreases between shown
/// frames (by more than [`ZONE_WALL_CLOSE_EPS_M`]), a per-system countdown
/// `Local<f32>` is topped up to [`ZONE_WALL_CLOSE_FLASH_S`] and decays
/// each frame; [`wall_close_flash_eased`] maps the remaining timer through
/// the smoothstep `t * t * (3.0 - 2.0 * t)` into a brightness boost applied
/// with [`wall_base_color_flash`], so the linear RGB tint is multiplied by
/// `1.0 + flash` on top of the neutral/danger blend while alpha stays the
/// smoothstep-eased shimmer pulse. The eased flash holds near peak briefly while the radius
/// keeps shrinking and eases smoothly out over 0.6 s after it stops; hidden
/// walls reset the radius tracking and timer. Separately, an independent
/// breach flash tracks the local player's previous outside state in a
/// `Local<Option<bool>>` (`None` while hidden / on the first shown frame so
/// no stale edge fires) and tops up a `Local<f32>` timer to
/// [`ZONE_WALL_BREACH_FLASH_S`] only when [`wall_breach_edge`] reports a
/// genuine inside-to-outside transition while the wall is shown; it decays
/// each frame and [`wall_breach_flash_eased`] turns it into a shorter,
/// dimmer smoothstep-eased warning boost with zero slope at both ends.
/// [`wall_flash_combined`] takes the larger of the two
/// flashes (still clamped to [`ZONE_WALL_CLOSE_FLASH_AMP`]) while the two
/// timers stay independent. Geometry, winding and visibility rules are
/// unchanged.
/// Uses `Option` resources so test/headless Apps without game resources
/// never panic, and does no per-frame allocation.
#[allow(clippy::too_many_arguments)] // Bevy system params (resources, Locals, query)
pub fn update_zone_wall(
    time: Res<Time>,
    world: Option<Res<LocalWorld>>,
    local: Option<Res<LocalPlayer>>,
    mut blend: Local<f32>,
    mut last_radius: Local<Option<f32>>,
    mut close_timer: Local<f32>,
    mut last_outside: Local<Option<bool>>,
    mut breach_timer: Local<f32>,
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
    // Ease the danger tint and pulse strength toward the current side of the boundary:
    // step the raw blend linearly while shown, reset it to 0.0 while hidden so stale
    // danger state cannot leak into the next shown match, then map through smoothstep.
    let dt = time.delta_secs();
    *blend = zone_wall_danger_blend_next(*blend, outside, dt, scale.is_some());
    let danger = wall_danger_blend_eased(*blend);
    // Top up the closing-flash timer while the shown zone keeps shrinking.
    if scale.is_some() {
        let shrinking = last_radius.is_some_and(|prev| radius < prev - ZONE_WALL_CLOSE_EPS_M);
        if shrinking {
            *close_timer = ZONE_WALL_CLOSE_FLASH_S;
        } else if dt.is_finite() && dt > 0.0 {
            *close_timer = (*close_timer - dt).max(0.0);
        }
        *last_radius = Some(radius);
    } else {
        *last_radius = None;
        *close_timer = 0.0;
    }
    // Top up the breach flash timer on an inside->outside crossing while the
    // wall is shown; decay it otherwise. Hidden walls reset tracking so the
    // next shown frame never fires a stale edge.
    if scale.is_some() {
        if wall_breach_edge(*last_outside, outside) {
            *breach_timer = ZONE_WALL_BREACH_FLASH_S;
        } else if dt.is_finite() && dt > 0.0 {
            *breach_timer = (*breach_timer - dt).max(0.0);
        } else if !breach_timer.is_finite() {
            *breach_timer = 0.0;
        }
        *last_outside = Some(outside);
    } else {
        *last_outside = None;
        *breach_timer = 0.0;
    }
    // Runtime flash decay uses the smoothstep-eased curves so both flashes
    // hold near peak briefly and ease smoothly to zero.
    let flash = wall_flash_combined(
        wall_close_flash_eased(*close_timer),
        wall_breach_flash_eased(*breach_timer),
    );
    // Runtime alpha uses the smoothstep-eased pulses so crest and trough have
    // zero slope; the legacy raw pulse helpers stay unchanged for tests.
    let alpha = if scale.is_some() {
        wall_shimmer_alpha_blend_eased(time.elapsed_secs(), danger)
    } else {
        1.0
    };
    // Runtime height and tint breaths use the smoothstep-eased curves so
    // crest and trough have zero slope; the legacy raw helpers stay unchanged.
    let height_breath = if scale.is_some() {
        zone_wall_height_breath_eased(time.elapsed_secs())
    } else {
        1.0
    };
    // Loop-invariant: only tint/alpha the material while the wall is shown.
    let want = scale
        .map(|_| wall_base_color_flash_breath_eased(danger, alpha, flash, time.elapsed_secs()));
    for (mut transform, mut visibility, material) in &mut walls {
        if let Some(scale) = scale {
            transform.translation = centre;
            // Height-only breath: x/z stay bit-exact to the server radius.
            transform.scale = Vec3::new(scale.x, scale.y * height_breath, scale.z);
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
    use std::f32::consts::{FRAC_PI_2, TAU};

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
    fn zone_wall_height_breath_breathes_bounded_and_guards() {
        let amp = ZONE_WALL_HEIGHT_BREATH_AMP;
        let rate = ZONE_WALL_HEIGHT_BREATH_RAD_PER_S;
        assert!((amp - 0.012).abs() < 1e-6);
        assert!((rate - 1.7).abs() < 1e-6);
        assert!(amp > 0.0 && amp < 0.1);
        assert!(rate > 0.0);
        // Non-finite time rests at exactly 1.0.
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(zone_wall_height_breath(t), 1.0);
        }
        // Zero time starts at the resting height (sin(0) = 0).
        assert!((zone_wall_height_breath(0.0) - 1.0).abs() < 1e-6);
        // Exact crest and trough: sin = 1 at PI/2, sin = -1 at 3*PI/2.
        let crest_t = FRAC_PI_2 / rate;
        assert!((zone_wall_height_breath(crest_t) - (1.0 + amp)).abs() < 1e-5);
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        assert!((zone_wall_height_breath(trough_t) - (1.0 - amp)).abs() < 1e-5);
        // One-period sweep: finite, positive, bounded, deterministic.
        let lo = 1.0 - amp - 1e-5;
        let hi = 1.0 + amp + 1e-5;
        for i in 0..120 {
            let t = (TAU / rate) * i as f32 / 119.0;
            let b = zone_wall_height_breath(t);
            assert!(b.is_finite() && b > 0.0, "bad breath {b} at t={t}");
            assert!(
                (lo..=hi).contains(&b),
                "height breath {b} out of range at t={t}"
            );
            assert_eq!(b.to_bits(), zone_wall_height_breath(t).to_bits());
        }
    }

    #[test]
    fn zone_wall_height_breath_scales_only_height_and_keeps_radius() {
        let amp = ZONE_WALL_HEIGHT_BREATH_AMP;
        let rate = ZONE_WALL_HEIGHT_BREATH_RAD_PER_S;
        let height = ZONE_WALL_HEIGHT_M;
        let scale = zone_wall_scale(25.0).expect("valid radius");
        assert!((scale - Vec3::new(25.0, height, 25.0)).length() < 1e-5);
        for t in [0.0f32, 0.31, 0.77, 1.5] {
            let breath = zone_wall_height_breath(t);
            let scaled = Vec3::new(scale.x, scale.y * breath, scale.z);
            // Horizontal radius stays bit-exact to the server boundary.
            assert_eq!(scaled.x.to_bits(), scale.x.to_bits());
            assert_eq!(scaled.z.to_bits(), scale.z.to_bits());
            assert!((scaled.y - height * breath).abs() < 1e-4);
            assert!(
                (height * (1.0 - amp) - 1e-4..=height * (1.0 + amp) + 1e-4).contains(&scaled.y)
            );
        }
        // Peak vertical displacement is about 0.48 m over the 40 m wall.
        let max_dy = height * amp;
        assert!(max_dy <= 0.5, "height breath too strong: {max_dy} m");
        assert!(max_dy > 0.4, "height breath too weak: {max_dy} m");
        // Periodic with TAU / rate.
        let period = TAU / rate;
        let a = zone_wall_height_breath(0.31);
        let b = zone_wall_height_breath(0.31 + period);
        assert!((a - b).abs() < 1e-4, "not periodic: {a} vs {b}");
        // Deterministic across repeated calls.
        assert_eq!(a.to_bits(), zone_wall_height_breath(0.31).to_bits());
        // Two-period sweep reaches both the crest and the trough.
        let mut max = f32::NEG_INFINITY;
        let mut min = f32::INFINITY;
        for i in 0..80 {
            let t = (2.0 * TAU / rate) * i as f32 / 79.0;
            let v = zone_wall_height_breath(t);
            assert!(v.is_finite(), "non-finite breath at t={t}");
            assert_eq!(v.to_bits(), zone_wall_height_breath(t).to_bits());
            max = max.max(v);
            min = min.min(v);
        }
        assert!(max >= 1.0 + amp - 1e-3, "crest never reached: {max}");
        assert!(min <= 1.0 - amp + 1e-3, "trough never reached: {min}");
    }

    #[test]
    fn zone_wall_height_breath_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        let amp = ZONE_WALL_HEIGHT_BREATH_AMP;
        let rate = ZONE_WALL_HEIGHT_BREATH_RAD_PER_S;
        let pi = std::f32::consts::PI;
        let crest = FRAC_PI_2 / rate;
        let trough = 3.0 * FRAC_PI_2 / rate;
        // Crest, trough and midpoint crossings match the legacy raw curve.
        for (t, expect) in [
            (crest, 1.0 + amp),
            (trough, 1.0 - amp),
            (0.0, 1.0),
            (pi / rate, 1.0),
        ] {
            let eased = zone_wall_height_breath_eased(t);
            let legacy = zone_wall_height_breath(t);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "eased {eased} != legacy {legacy} at t={t}"
            );
            assert!(
                (eased - expect).abs() < 1e-5,
                "eased {eased} != expected {expect} at t={t}"
            );
        }
        let crest_v = zone_wall_height_breath_eased(crest);
        assert!((crest_v - (1.0 + amp)).abs() < 1e-5);
        let trough_v = zone_wall_height_breath_eased(trough);
        assert!((trough_v - (1.0 - amp)).abs() < 1e-5);
        // Smoothstep shoulders: faster rise/fall than raw sine, still bounded.
        let upper_t = FRAC_PI_2 * 0.5 / rate;
        let upper_eased = zone_wall_height_breath_eased(upper_t);
        let upper_legacy = zone_wall_height_breath(upper_t);
        assert!(
            upper_eased > upper_legacy,
            "upper shoulder {upper_eased} not above legacy {upper_legacy}"
        );
        assert!(upper_eased <= 1.0 + amp + 1e-6);
        assert!(upper_eased <= 1.0 + amp);
        let lower_t = -FRAC_PI_2 * 0.5 / rate;
        let lower_eased = zone_wall_height_breath_eased(lower_t);
        let lower_legacy = zone_wall_height_breath(lower_t);
        assert!(
            lower_eased < lower_legacy,
            "lower shoulder {lower_eased} not below legacy {lower_legacy}"
        );
        assert!(lower_eased >= 1.0 - amp - 1e-6);
        assert!(lower_eased >= 1.0 - amp);
        // Non-finite time rests at exactly 1.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(zone_wall_height_breath_eased(bad), 1.0);
        }
        // Sweep 0..=150: bounded, finite, deterministic.
        for i in 0..=150 {
            let t = i as f32;
            let b = zone_wall_height_breath_eased(t);
            assert!(b.is_finite(), "non-finite height breath at t={t}");
            assert!(
                (1.0 - amp - 1e-6..=1.0 + amp + 1e-6).contains(&b),
                "eased height breath {b} out of range at t={t}"
            );
            assert_eq!(
                b.to_bits(),
                zone_wall_height_breath_eased(t).to_bits(),
                "non-deterministic height breath at t={t}"
            );
        }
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
    fn wall_shimmer_alpha_blend_eases_between_pulses() {
        for t in [0.0, 0.3, 1.0, 2.7] {
            let inside = wall_inside_pulse(t);
            let outside = wall_alpha_pulse(t, true);
            // Endpoints reproduce the two unblended pulses.
            assert!((wall_shimmer_alpha_blend(t, 0.0) - inside).abs() < 1e-6);
            assert!((wall_shimmer_alpha_blend(t, 1.0) - outside).abs() < 1e-6);
            // Midpoint is a linear interpolation of the two multipliers.
            let mid = 0.5 * (inside + outside);
            assert!((wall_shimmer_alpha_blend(t, 0.5) - mid).abs() < 1e-5);
            // Out-of-range blends clamp to the endpoints.
            assert_eq!(wall_shimmer_alpha_blend(t, -0.5), inside);
            assert_eq!(wall_shimmer_alpha_blend(t, 2.0), outside);
            // Non-finite blend falls back to the inside breath.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(wall_shimmer_alpha_blend(t, bad), inside);
            }
            // Non-finite time returns exactly 1.0 for any blend.
            for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                for blend in [-0.5, 0.0, 0.25, 0.5, 1.0, 2.0] {
                    assert_eq!(wall_shimmer_alpha_blend(bad_t, blend), 1.0);
                }
            }
            // Boolean endpoint API still matches the blend endpoints and stays
            // within the documented alpha range on both sides.
            for outside_side in [false, true] {
                let a = wall_shimmer_alpha(t, outside_side);
                let e = wall_shimmer_alpha_blend(t, if outside_side { 1.0 } else { 0.0 });
                assert!((a - e).abs() < 1e-6);
                assert!(
                    ((ZONE_WALL_PULSE_MIN_ALPHA - 1e-5)..=(1.0 + 1e-5)).contains(&a),
                    "shimmer {a} out of range at t={t}"
                );
            }
        }
        // Sweep 101 blends at a fixed time: finite, bounded between the two
        // endpoints, monotone in the blend direction, and deterministic.
        let t = 0.7;
        let inside = wall_inside_pulse(t);
        let outside = wall_alpha_pulse(t, true);
        let lo = inside.min(outside) - 1e-5;
        let hi = inside.max(outside) + 1e-5;
        let rising = outside >= inside;
        let mut prev = wall_shimmer_alpha_blend(t, 0.0);
        for i in 0..=100 {
            let b = i as f32 / 100.0;
            let a = wall_shimmer_alpha_blend(t, b);
            assert!(a.is_finite(), "non-finite blended alpha at b={b}");
            assert!((lo..=hi).contains(&a), "blended alpha {a} at b={b}");
            if i == 0 {
                assert!((a - inside).abs() < 1e-6);
            } else if rising {
                assert!(
                    a >= prev - 1e-6,
                    "blended alpha fell at b={b}: {prev} -> {a}"
                );
            } else {
                assert!(
                    a <= prev + 1e-6,
                    "blended alpha rose at b={b}: {prev} -> {a}"
                );
            }
            assert_eq!(a, wall_shimmer_alpha_blend(t, b));
            prev = a;
        }
        assert!((prev - outside).abs() < 1e-6);
    }

    #[test]
    fn wall_shimmer_alpha_blend_tracks_eased_danger_blend() {
        let t = 0.7;
        let inside = wall_inside_pulse(t);
        let outside = wall_alpha_pulse(t, true);
        let lo = inside.min(outside) - 1e-5;
        let hi = inside.max(outside) + 1e-5;
        let dt = 1.0 / 60.0;
        // Leaving the zone: blend eases 0.0 -> 1.0 over ~0.25 s.
        let mut blend = 0.0;
        let mut prev = blend;
        for frame in 0..60 {
            blend = wall_danger_blend_step(blend, true, dt);
            assert!(blend >= prev - 1e-6, "blend fell at frame {frame}");
            let alpha = wall_shimmer_alpha_blend(t, blend);
            assert!(alpha.is_finite());
            assert!((lo..=hi).contains(&alpha), "alpha {alpha} at frame {frame}");
            if blend >= 1.0 - 1e-4 {
                assert!(
                    (alpha - outside).abs() < 1e-6,
                    "outside alpha {alpha} != {outside} at frame {frame}"
                );
            }
            prev = blend;
        }
        assert!(
            (blend - 1.0).abs() < 1e-4,
            "blend did not reach 1.0: {blend}"
        );
        // Returning inside: blend eases back to 0.0 and alpha to the breath.
        for frame in 0..60 {
            blend = wall_danger_blend_step(blend, false, dt);
            let alpha = wall_shimmer_alpha_blend(t, blend);
            assert!(alpha.is_finite());
            assert!(
                (lo..=hi).contains(&alpha),
                "alpha {alpha} at return {frame}"
            );
            if blend <= 1e-4 {
                assert!((alpha - inside).abs() < 1e-6);
            }
        }
        assert!(
            (blend - 0.0).abs() < 1e-4,
            "blend did not return to 0.0: {blend}"
        );
        let alpha = wall_shimmer_alpha_blend(t, blend);
        assert!((alpha - inside).abs() < 1e-6);
        // Non-finite dt leaves the blend unchanged.
        for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wall_danger_blend_step(0.4, true, bad_dt), 0.4);
            assert_eq!(wall_danger_blend_step(0.4, false, bad_dt), 0.4);
        }
        // Deterministic replay.
        let mut b1 = 0.0;
        let mut b2 = 0.0;
        for _ in 0..30 {
            b1 = wall_danger_blend_step(b1, true, dt);
            b2 = wall_danger_blend_step(b2, true, dt);
            assert_eq!(b1, b2);
            assert_eq!(
                wall_shimmer_alpha_blend(t, b1),
                wall_shimmer_alpha_blend(t, b2)
            );
        }
    }

    #[test]
    fn wall_alpha_pulse_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        let w = ZONE_WALL_PULSE_RAD_PER_S;
        let t_crest = FRAC_PI_2 / w;
        let t_trough = 3.0 * FRAC_PI_2 / w;
        let t_cross0 = 0.0f32;
        let t_cross_half = std::f32::consts::PI / w;
        // Smoothstep equals the identity at s = 1, 0 and 0.5, so the eased
        // curve matches the legacy sine at crest, trough and crossings.
        for &t in &[t_crest, t_trough, t_cross0, t_cross_half] {
            let eased = wall_alpha_pulse_eased(t, true);
            let legacy = wall_alpha_pulse(t, true);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "eased {eased} != legacy {legacy} at t={t}"
            );
        }
        assert!((wall_alpha_pulse_eased(t_crest, true) - 1.0).abs() < 1e-6);
        assert!((wall_alpha_pulse_eased(t_trough, true) - ZONE_WALL_PULSE_MIN_ALPHA).abs() < 1e-6);
        // Upper shoulder (sin(PI/4) ~ 0.7071, raw s ~ 0.8536, eased e ~ 0.942):
        // eased pulse rises faster than the legacy sine yet stays <= 1.0.
        let t_shoulder = std::f32::consts::FRAC_PI_4 / w;
        let eased_shoulder = wall_alpha_pulse_eased(t_shoulder, true);
        let legacy_shoulder = wall_alpha_pulse(t_shoulder, true);
        assert!(
            eased_shoulder > legacy_shoulder,
            "eased {eased_shoulder} should exceed legacy {legacy_shoulder} on the upper shoulder"
        );
        assert!(eased_shoulder <= 1.0);
        // Inside the zone the wall stays steady at 1.0 for any time.
        for t in [0.0, 0.37, 1.0, 12.5, -3.0, t_crest, t_trough] {
            assert_eq!(wall_alpha_pulse_eased(t, false), 1.0);
        }
        // Non-finite time is steady 1.0 on both sides.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wall_alpha_pulse_eased(bad, true), 1.0);
            assert_eq!(wall_alpha_pulse_eased(bad, false), 1.0);
        }
        // Sweep 0..=100: finite, bounded, deterministic.
        for i in 0..=100 {
            let t = i as f32;
            let a = wall_alpha_pulse_eased(t, true);
            assert!(a.is_finite(), "non-finite eased pulse at t={t}");
            assert!(
                (ZONE_WALL_PULSE_MIN_ALPHA..=1.0).contains(&a),
                "eased pulse {a} out of range at t={t}"
            );
            assert_eq!(a, wall_alpha_pulse_eased(t, true));
        }
    }

    #[test]
    fn wall_inside_pulse_eased_bounds_and_guards() {
        let w = ZONE_WALL_INSIDE_RAD_PER_S;
        let t_crest = FRAC_PI_2 / w;
        let t_trough = 3.0 * FRAC_PI_2 / w;
        let t_cross0 = 0.0f32;
        let t_cross_half = std::f32::consts::PI / w;
        for &t in &[t_crest, t_trough, t_cross0, t_cross_half] {
            let eased = wall_inside_pulse_eased(t);
            let legacy = wall_inside_pulse(t);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "eased {eased} != legacy {legacy} at t={t}"
            );
        }
        assert!((wall_inside_pulse_eased(t_crest) - 1.0).abs() < 1e-6);
        assert!((wall_inside_pulse_eased(t_trough) - ZONE_WALL_INSIDE_MIN_ALPHA).abs() < 1e-6);
        // Upper shoulder: eased breath exceeds the legacy sine, capped at 1.0.
        let t_shoulder = std::f32::consts::FRAC_PI_4 / w;
        let eased_shoulder = wall_inside_pulse_eased(t_shoulder);
        let legacy_shoulder = wall_inside_pulse(t_shoulder);
        assert!(
            eased_shoulder > legacy_shoulder,
            "eased {eased_shoulder} should exceed legacy {legacy_shoulder} on the upper shoulder"
        );
        assert!(eased_shoulder <= 1.0);
        // Non-finite time is steady 1.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wall_inside_pulse_eased(bad), 1.0);
        }
        // Sweep 0..=200: finite, bounded, deterministic.
        for i in 0..=200 {
            let t = i as f32;
            let a = wall_inside_pulse_eased(t);
            assert!(a.is_finite(), "non-finite eased breath at t={t}");
            assert!(
                (ZONE_WALL_INSIDE_MIN_ALPHA..=1.0).contains(&a),
                "eased breath {a} out of range at t={t}"
            );
            assert_eq!(a, wall_inside_pulse_eased(t));
        }
    }

    #[test]
    fn wall_shimmer_alpha_blend_eased_blends_bounds_and_guards() {
        let t = 0.7f32;
        let inside = wall_inside_pulse_eased(t);
        let outside = wall_alpha_pulse_eased(t, true);
        // Non-finite time returns exactly 1.0 for any blend, including NaN.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for blend in [0.0f32, 0.5, 1.0, f32::NAN] {
                assert_eq!(wall_shimmer_alpha_blend_eased(bad_t, blend), 1.0);
            }
        }
        // Non-finite blend falls back to the eased inside breath.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wall_shimmer_alpha_blend_eased(t, bad), inside);
        }
        // Endpoints and midpoint interpolation of the eased pulses.
        assert_eq!(wall_shimmer_alpha_blend_eased(t, 0.0), inside);
        assert_eq!(wall_shimmer_alpha_blend_eased(t, 1.0), outside);
        let mid = 0.5 * (inside + outside);
        assert!((wall_shimmer_alpha_blend_eased(t, 0.5) - mid).abs() < 1e-6);
        // Out-of-range blends clamp to the endpoint multipliers.
        assert_eq!(wall_shimmer_alpha_blend_eased(t, -1.0), inside);
        assert_eq!(wall_shimmer_alpha_blend_eased(t, 2.0), outside);
        // Parity with the legacy blend helper at pulse crest/trough/crossings of
        // whichever pulse the endpoint selects (both pulses coincide at t = 0).
        let ow = ZONE_WALL_PULSE_RAD_PER_S;
        let iw = ZONE_WALL_INSIDE_RAD_PER_S;
        let outside_parity = [
            FRAC_PI_2 / ow,
            3.0 * FRAC_PI_2 / ow,
            0.0,
            std::f32::consts::PI / ow,
        ];
        for &tp in &outside_parity {
            let eased = wall_shimmer_alpha_blend_eased(tp, 1.0);
            let legacy = wall_shimmer_alpha_blend(tp, 1.0);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "outside parity at t={tp}: eased {eased} legacy {legacy}"
            );
        }
        let inside_parity = [
            FRAC_PI_2 / iw,
            3.0 * FRAC_PI_2 / iw,
            0.0,
            std::f32::consts::PI / iw,
        ];
        for &tp in &inside_parity {
            let eased = wall_shimmer_alpha_blend_eased(tp, 0.0);
            let legacy = wall_shimmer_alpha_blend(tp, 0.0);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "inside parity at t={tp}: eased {eased} legacy {legacy}"
            );
        }
        // Sweep time and blend: finite, bounded in [0.65, 1.0], deterministic.
        for i in 0..=100 {
            let ts = i as f32;
            for blend in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
                let a = wall_shimmer_alpha_blend_eased(ts, blend);
                assert!(a.is_finite(), "non-finite eased blend at t={ts} b={blend}");
                assert!(
                    (ZONE_WALL_PULSE_MIN_ALPHA..=1.0).contains(&a),
                    "eased blend {a} out of range at t={ts} b={blend}"
                );
                assert_eq!(a, wall_shimmer_alpha_blend_eased(ts, blend));
            }
        }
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

    #[test]
    fn wall_danger_blend_step_eases_between_neutral_and_danger() {
        // Inside at neutral stays neutral; zero dt never moves the blend.
        assert_eq!(wall_danger_blend_step(0.0, false, 0.125), 0.0);
        assert_eq!(wall_danger_blend_step(0.0, true, 0.0), 0.0);
        // 0.125 s * 4.0/s = 0.5 blend units both ways.
        assert!((wall_danger_blend_step(0.0, true, 0.125) - 0.5).abs() < 1e-6);
        assert_eq!(wall_danger_blend_step(0.0, true, 1.0), 1.0);
        assert!((wall_danger_blend_step(1.0, false, 0.125) - 0.5).abs() < 1e-6);
        assert_eq!(wall_danger_blend_step(1.0, false, 10.0), 0.0);
        // Non-finite or non-positive dt returns the clamped current unchanged.
        assert!((wall_danger_blend_step(0.3, true, f32::NAN) - 0.3).abs() < 1e-6);
        assert_eq!(wall_danger_blend_step(0.3, true, -1.0), 0.3);
        assert_eq!(wall_danger_blend_step(0.3, true, f32::INFINITY), 0.3);
        assert_eq!(wall_danger_blend_step(0.3, true, f32::NEG_INFINITY), 0.3);
        // Non-finite current starts from 0.0 before stepping.
        assert!((wall_danger_blend_step(f32::NAN, false, 0.125) - 0.0).abs() < 1e-6);
        assert!((wall_danger_blend_step(f32::NAN, true, 0.0125) - 0.05).abs() < 1e-6);
        assert!((wall_danger_blend_step(f32::INFINITY, false, 0.125) - 0.0).abs() < 1e-6);
        // Out-of-range current clamps before stepping toward the target.
        assert_eq!(wall_danger_blend_step(2.0, true, 0.125), 1.0);
        assert!((wall_danger_blend_step(2.0, false, 0.125) - 0.5).abs() < 1e-6);
        assert_eq!(wall_danger_blend_step(-1.0, false, 0.125), 0.0);
        assert!((wall_danger_blend_step(-1.0, true, 0.125) - 0.5).abs() < 1e-6);
        // 4 steps of 0.0625 s (0.25 s) cross the full range and never overshoot.
        let mut b = 0.0;
        for step in 1..=4 {
            b = wall_danger_blend_step(b, true, 0.0625);
            assert!(
                b <= 1.0 && b.is_finite(),
                "blend {b} overshot at step {step}"
            );
        }
        assert_eq!(b, 1.0, "outside blend should reach exactly 1.0 in 0.25 s");
        for step in 1..=4 {
            b = wall_danger_blend_step(b, false, 0.0625);
            assert!(
                b >= 0.0 && b.is_finite(),
                "blend {b} undershot at step {step}"
            );
        }
        assert_eq!(b, 0.0, "inside blend should reach exactly 0.0 in 0.25 s");
        // 200-step sweep across alternating sides stays finite and bounded.
        let mut sweep = 0.37;
        for i in 0..200 {
            let outside = i % 3 == 0;
            let dt = (i % 5) as f32 * 0.013;
            sweep = wall_danger_blend_step(sweep, outside, dt);
            assert!(
                sweep.is_finite() && (0.0..=1.0).contains(&sweep),
                "sweep blend {sweep} out of range at step {i}"
            );
        }
        // Constant sanity + determinism.
        assert!(ZONE_WALL_DANGER_FADE_PER_S.is_finite() && ZONE_WALL_DANGER_FADE_PER_S > 0.0);
        assert_eq!(ZONE_WALL_DANGER_FADE_PER_S, 4.0);
        for _ in 0..3 {
            assert_eq!(
                wall_danger_blend_step(0.0, true, 0.125),
                wall_danger_blend_step(0.0, true, 0.125)
            );
            assert_eq!(
                wall_danger_blend_step(0.8, false, 0.05),
                wall_danger_blend_step(0.8, false, 0.05)
            );
        }
    }

    #[test]
    fn zone_wall_danger_blend_next_resets_while_hidden_and_steps_while_visible() {
        let currents = [0.0f32, 0.25, 0.5, 1.0, -1.0, 2.0, f32::NAN, f32::INFINITY];
        let dts = [0.0f32, 0.5, 1.0 / 60.0, f32::NAN, -1.0];
        for &current in &currents {
            for outside in [false, true] {
                for &dt in &dts {
                    // Hidden wall: clears the raw blend to exactly 0.0 for every
                    // current/outside/dt combination, even non-finite inputs.
                    let hidden = zone_wall_danger_blend_next(current, outside, dt, false);
                    assert_eq!(
                        hidden.to_bits(),
                        0.0f32.to_bits(),
                        "hidden blend {hidden} for current {current} outside {outside} dt {dt}"
                    );
                    // Shown wall: matches the legacy linear step bit-exactly.
                    let shown = zone_wall_danger_blend_next(current, outside, dt, true);
                    let legacy = wall_danger_blend_step(current, outside, dt);
                    assert_eq!(
                        shown.to_bits(),
                        legacy.to_bits(),
                        "shown blend {shown} != legacy {legacy} for current {current} outside {outside} dt {dt}"
                    );
                    // Determinism: repeated calls are bit-identical.
                    assert_eq!(
                        zone_wall_danger_blend_next(current, outside, dt, false).to_bits(),
                        hidden.to_bits()
                    );
                    assert_eq!(
                        zone_wall_danger_blend_next(current, outside, dt, true).to_bits(),
                        shown.to_bits()
                    );
                }
            }
        }
    }

    #[test]
    fn zone_wall_hidden_frames_cannot_accumulate_stale_danger() {
        let dt = 1.0f32 / 60.0;
        // Hidden frames while "outside" (stale zone radius after a match ends)
        // must never accumulate danger in the raw blend.
        let mut blend = 0.0f32;
        for frame in 0..60 {
            blend = zone_wall_danger_blend_next(blend, true, dt, false);
            assert_eq!(
                blend.to_bits(),
                0.0f32.to_bits(),
                "hidden frame {frame} accumulated blend {blend}"
            );
        }
        // The next shown match starts neutral inside the zone: no stale warm tint.
        let first_shown = zone_wall_danger_blend_next(0.0, false, dt, true);
        assert_eq!(first_shown.to_bits(), 0.0f32.to_bits());
        let first_danger = wall_danger_blend_eased(first_shown);
        assert_eq!(first_danger.to_bits(), 0.0f32.to_bits());
        let mut still_inside = first_shown;
        for _ in 0..10 {
            still_inside = zone_wall_danger_blend_next(still_inside, false, dt, true);
            assert_eq!(still_inside.to_bits(), 0.0f32.to_bits());
            assert_eq!(
                wall_danger_blend_eased(still_inside).to_bits(),
                0.0f32.to_bits()
            );
        }
        // Contrast legacy behavior (the bug fixed): stepping the blend on the
        // hidden frames ramps it to ~1.0, and reusing that stale blend on the
        // first shown inside frame would bleed a strong warm danger tint.
        let mut legacy_blend = 0.0f32;
        for _ in 0..60 {
            legacy_blend = wall_danger_blend_step(legacy_blend, true, dt);
        }
        assert!((legacy_blend - 1.0).abs() < 1e-6);
        let stale_danger = wall_danger_blend_eased(wall_danger_blend_step(legacy_blend, false, dt));
        assert!(
            stale_danger > 0.5,
            "stale legacy danger {stale_danger} should bleed into the first shown frame"
        );
        // Live outside ramp reaches full danger in one second of shown frames.
        let mut ramp = 0.0f32;
        for _ in 0..60 {
            ramp = zone_wall_danger_blend_next(ramp, true, dt, true);
        }
        assert!((ramp - 1.0).abs() < 1e-6);
        // A single hidden frame clears the blend to exactly 0.0 regardless of
        // the outside flag; the next shown inside frame stays neutral and a
        // shown outside frame restarts the ramp from 0.
        for outside in [false, true] {
            let reset = zone_wall_danger_blend_next(ramp, outside, dt, false);
            assert_eq!(reset.to_bits(), 0.0f32.to_bits());
        }
        let after_hidden = zone_wall_danger_blend_next(ramp, true, dt, false);
        let next_inside = zone_wall_danger_blend_next(after_hidden, false, dt, true);
        assert_eq!(next_inside.to_bits(), 0.0f32.to_bits());
        let next_outside = zone_wall_danger_blend_next(after_hidden, true, dt, true);
        assert!(
            (next_outside - 4.0 * dt).abs() < 1e-5,
            "outside ramp restarted from 0: got {next_outside}, expected ~{}",
            4.0 * dt
        );
    }

    #[test]
    fn zone_wall_danger_blend_next_composes_with_eased_bounds() {
        let currents = [0.0f32, 0.1, 0.5, 0.9, 1.0, f32::NAN];
        let dts = [0.0f32, 0.016, 0.1, 1.0, f32::NAN];
        for &current in &currents {
            for &dt in &dts {
                for outside in [false, true] {
                    for visible in [false, true] {
                        let result = zone_wall_danger_blend_next(current, outside, dt, visible);
                        assert!(
                            result.is_finite() && (0.0..=1.0).contains(&result),
                            "blend {result} out of range for current {current} outside {outside} dt {dt} visible {visible}"
                        );
                        let eased = wall_danger_blend_eased(result);
                        assert!(
                            eased.is_finite() && (0.0..=1.0).contains(&eased),
                            "eased {eased} out of range for current {current} outside {outside} dt {dt} visible {visible}"
                        );
                        if !visible {
                            assert_eq!(
                                result.to_bits(),
                                0.0f32.to_bits(),
                                "hidden result {result} not exactly 0.0"
                            );
                            assert_eq!(
                                eased.to_bits(),
                                0.0f32.to_bits(),
                                "hidden eased {eased} not exactly 0.0"
                            );
                        } else {
                            let legacy = wall_danger_blend_step(current, outside, dt);
                            assert_eq!(
                                result.to_bits(),
                                legacy.to_bits(),
                                "shown result {result} != legacy {legacy}"
                            );
                        }
                        // Determinism: repeated calls are bit-identical.
                        assert_eq!(
                            zone_wall_danger_blend_next(current, outside, dt, visible).to_bits(),
                            result.to_bits()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn wall_danger_blend_eased_smoothsteps_and_guards() {
        // Non-finite inputs fall back to neutral exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wall_danger_blend_eased(bad), 0.0);
        }
        // Clamped endpoints: 0 or below -> 0, 1 or above -> 1.
        for low in [0.0f32, -0.2] {
            assert!((wall_danger_blend_eased(low) - 0.0).abs() <= 1e-6);
        }
        for high in [1.0f32, 2.0, 0.5 + 10.0] {
            assert!((wall_danger_blend_eased(high) - 1.0).abs() <= 1e-6);
        }
        // Key values of the smoothstep curve.
        assert!((wall_danger_blend_eased(0.25) - 0.15625).abs() < 1e-5);
        assert!((wall_danger_blend_eased(0.5) - 0.5).abs() < 1e-6);
        assert!((wall_danger_blend_eased(0.75) - 0.84375).abs() < 1e-5);
        // Symmetric about 0.5: eased(b) + eased(1 - b) == 1.
        let sym = wall_danger_blend_eased(0.25) + wall_danger_blend_eased(0.75);
        assert!((sym - 1.0).abs() < 1e-5);
        // 100-sample sweep: finite, bounded, non-decreasing, deterministic.
        let mut prev = 0.0f32;
        for i in 0..100 {
            let b = i as f32 / 99.0;
            let v = wall_danger_blend_eased(b);
            assert!(v.is_finite(), "non-finite eased blend at b={b}");
            assert!(
                (-1e-5..=1.0 + 1e-5).contains(&v),
                "eased blend {v} out of range at b={b}"
            );
            assert!(
                v >= prev - 1e-5,
                "eased blend decreased at b={b}: {prev} -> {v}"
            );
            assert_eq!(v.to_bits(), wall_danger_blend_eased(b).to_bits());
            prev = v;
        }
        // Slope near the endpoints is much gentler than the identity.
        assert!(wall_danger_blend_eased(0.01) <= 0.01 - 1e-4);
        assert!(wall_danger_blend_eased(0.99) >= 0.99 + 1e-4);
    }

    #[test]
    fn wall_danger_blend_eased_matches_identity_at_ends_and_smoothsteps_interior() {
        // Endpoints match the clamped identity: 0 / negative -> 0, 1 / over -> 1.
        for blend in [0.0f32, -0.1, 1.0, 1.1] {
            let eased = wall_danger_blend_eased(blend);
            let identity = blend.clamp(0.0, 1.0);
            assert!(
                (eased - identity).abs() < 1e-6,
                "endpoint eased({blend}) = {eased} != {identity}"
            );
        }
        // Midpoint matches the identity.
        assert!((wall_danger_blend_eased(0.5) - 0.5).abs() < 1e-6);
        // Interior: below the identity in the lower half, above it in the upper half.
        let low = wall_danger_blend_eased(0.25);
        assert!(low <= 0.25 - 1e-3);
        assert!(low >= 0.0);
        let high = wall_danger_blend_eased(0.75);
        assert!(high >= 0.75 + 1e-3);
        assert!(high <= 1.0);
        // Composition with the unchanged linear runtime helpers.
        let t = 1.3f32;
        let eased = wall_danger_blend_eased(0.25);
        let blended = wall_shimmer_alpha_blend(t, eased);
        assert_eq!(
            blended.to_bits(),
            wall_shimmer_alpha_blend(t, eased).to_bits()
        );
        let inside = wall_shimmer_alpha_blend(t, 0.0);
        let outside = wall_shimmer_alpha_blend(t, 1.0);
        let lo = inside.min(outside);
        let hi = inside.max(outside);
        assert!(
            (lo..=hi).contains(&blended),
            "blended alpha {blended} outside [{lo}, {hi}]"
        );
        let alpha = 0.42f32;
        let flash = 0.2f32;
        let color = wall_base_color_flash_breath(eased, alpha, flash, t).to_linear();
        assert!(
            color.red.is_finite()
                && color.green.is_finite()
                && color.blue.is_finite()
                && color.alpha.is_finite()
        );
        // Deterministic repeated to_bits equality at an interior point.
        let a = wall_danger_blend_eased(0.3);
        let b = wall_danger_blend_eased(0.3);
        assert_eq!(a.to_bits(), b.to_bits());
    }

    #[test]
    fn wall_tint_rgb_blend_interpolates_neutral_to_danger() {
        assert_eq!(wall_tint_rgb_blend(0.0), [1.0, 1.0, 1.0]);
        assert_eq!(wall_tint_rgb_blend(1.0), ZONE_WALL_DANGER_TINT_RGB);
        let mid = wall_tint_rgb_blend(0.5);
        for ch in 0..3 {
            let expect = 1.0 + (ZONE_WALL_DANGER_TINT_RGB[ch] - 1.0) * 0.5;
            assert!(
                (mid[ch] - expect).abs() < 1e-6,
                "mid channel {ch} = {}",
                mid[ch]
            );
        }
        // Non-finite blend falls back to neutral; out-of-range clamps.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wall_tint_rgb_blend(bad), [1.0, 1.0, 1.0]);
        }
        assert_eq!(wall_tint_rgb_blend(-1.0), [1.0, 1.0, 1.0]);
        assert_eq!(wall_tint_rgb_blend(2.0), ZONE_WALL_DANGER_TINT_RGB);
        // Sweep 0.0..=1.0: finite, bounded between neutral and danger, and
        // each channel monotonic (red rises, green and blue fall).
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for i in 0..=100 {
            let b = i as f32 / 100.0;
            let tint = wall_tint_rgb_blend(b);
            for ch in 0..3 {
                assert!(tint[ch].is_finite(), "non-finite blend tint at b={b}");
                let a = 1.0f32.min(ZONE_WALL_DANGER_TINT_RGB[ch]);
                let c = 1.0f32.max(ZONE_WALL_DANGER_TINT_RGB[ch]);
                assert!(
                    (a - 1e-5..=c + 1e-5).contains(&tint[ch]),
                    "blend tint channel {ch} = {} out of [{a}, {c}] at b={b}",
                    tint[ch]
                );
                lo[ch] = lo[ch].min(tint[ch]);
                hi[ch] = hi[ch].max(tint[ch]);
            }
        }
        assert!((lo[0] - 1.0).abs() < 1e-6 && (hi[0] - 3.6).abs() < 1e-6);
        assert!((hi[1] - 1.0).abs() < 1e-6 && (lo[1] - 0.75).abs() < 1e-6);
        assert!((hi[2] - 1.0).abs() < 1e-6 && (lo[2] - 0.28).abs() < 1e-6);
        let tau = ZONE_WALL_DANGER_FADE_PER_S;
        assert!(tau > 0.0 && tau.is_finite());
        // Endpoints delegate: boolean helpers equal blend 0.0 / 1.0.
        for ch in 0..3 {
            assert!((wall_tint_rgb(false)[ch] - wall_tint_rgb_blend(0.0)[ch]).abs() < 1e-6);
            assert!((wall_tint_rgb(true)[ch] - wall_tint_rgb_blend(1.0)[ch]).abs() < 1e-6);
        }
        // Deterministic.
        for i in 0..=10 {
            let b = i as f32 / 10.0;
            assert_eq!(wall_tint_rgb_blend(b), wall_tint_rgb_blend(b));
        }
    }

    #[test]
    fn wall_base_color_blend_guards_and_delegates() {
        for alpha in [0.0f32, 0.42, 1.0] {
            // Blend 0.0 matches wall_base_color(false, alpha) in linear space.
            let neutral = wall_base_color_blend(0.0, alpha).to_linear();
            let inside = wall_base_color(false, alpha).to_linear();
            for (a, b) in [
                (neutral.red, inside.red),
                (neutral.green, inside.green),
                (neutral.blue, inside.blue),
                (neutral.alpha, inside.alpha),
            ] {
                assert!(
                    (a - b).abs() < 1e-5,
                    "blend 0 mismatch {a} != {b} at alpha {alpha}"
                );
            }
            // Blend 1.0 matches wall_base_color(true, alpha).
            let danger = wall_base_color_blend(1.0, alpha).to_linear();
            let outside = wall_base_color(true, alpha).to_linear();
            for (a, b) in [
                (danger.red, outside.red),
                (danger.green, outside.green),
                (danger.blue, outside.blue),
                (danger.alpha, outside.alpha),
            ] {
                assert!(
                    (a - b).abs() < 1e-5,
                    "blend 1 mismatch {a} != {b} at alpha {alpha}"
                );
            }
        }
        // Blend 0.5: midpoint tint with alpha preserved.
        let mid = wall_base_color_blend(0.5, 0.42).to_linear();
        let tint = wall_tint_rgb_blend(0.5);
        assert!((mid.red - tint[0]).abs() < 1e-5);
        assert!((mid.green - tint[1]).abs() < 1e-5);
        assert!((mid.blue - tint[2]).abs() < 1e-5);
        assert!((mid.alpha - 0.42).abs() < 1e-5);
        for ch in 0..3 {
            let expect = 0.5 * (1.0 + ZONE_WALL_DANGER_TINT_RGB[ch]);
            assert!((tint[ch] - expect).abs() < 1e-6);
        }
        // Alpha guards: non-finite -> 1.0, negative -> 0.0, 2.0 -> 1.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for blend in [0.0f32, 0.5, 1.0] {
                let lin = wall_base_color_blend(blend, bad).to_linear();
                assert!(
                    (lin.alpha - 1.0).abs() < 1e-5,
                    "non-finite alpha {bad} -> {}",
                    lin.alpha
                );
                assert!(
                    lin.red.is_finite()
                        && lin.green.is_finite()
                        && lin.blue.is_finite()
                        && lin.alpha.is_finite()
                );
            }
        }
        let neg = wall_base_color_blend(0.5, -1.0).to_linear();
        assert_eq!(neg.alpha, 0.0);
        let over = wall_base_color_blend(0.5, 2.0).to_linear();
        assert!((over.alpha - 1.0).abs() < 1e-5);
        for blend in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let lin = wall_base_color_blend(blend, 0.42).to_linear();
            for c in [lin.red, lin.green, lin.blue, lin.alpha] {
                assert!(c.is_finite(), "non-finite channel {c} at blend {blend}");
            }
            assert!((lin.alpha - 0.42).abs() < 1e-5);
        }
        // Deterministic.
        assert_eq!(
            wall_base_color_blend(0.5, 0.42),
            wall_base_color_blend(0.5, 0.42)
        );
    }

    #[test]
    fn wall_close_flash_decays_from_peak_and_guards() {
        let amp = ZONE_WALL_CLOSE_FLASH_AMP;
        let window = ZONE_WALL_CLOSE_FLASH_S;
        let eps = ZONE_WALL_CLOSE_EPS_M;
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0);
        assert!((amp - 0.45).abs() < 1e-6);
        assert!(window.is_finite() && window > 0.0);
        assert!((window - 0.6).abs() < 1e-6);
        assert!(eps.is_finite() && eps > 0.0);
        // Non-finite and non-positive timers produce no flash.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1, 0.0, -0.0] {
            assert_eq!(wall_close_flash(bad), 0.0);
        }
        // Peak at or above the window, half at half the window.
        assert!((wall_close_flash(window) - amp).abs() < 1e-6);
        assert!((wall_close_flash(window * 2.0) - amp).abs() < 1e-6);
        assert!((wall_close_flash(window * 0.5) - amp * 0.5).abs() < 1e-6);
        // Linear decay sweep from the window down to zero: finite, bounded,
        // non-increasing as the timer decreases, and deterministic.
        let mut prev = amp;
        for i in 0..=100 {
            let timer = window * (1.0 - i as f32 / 100.0);
            let f = wall_close_flash(timer);
            assert!(f.is_finite(), "non-finite flash at timer={timer}");
            assert!(
                (0.0..=amp + 1e-6).contains(&f),
                "flash {f} out of range at timer={timer}"
            );
            assert!(
                f <= prev + 1e-6,
                "flash rose as timer decayed at timer={timer}: {prev} -> {f}"
            );
            assert_eq!(f, wall_close_flash(timer));
            prev = f;
        }
        assert!(prev <= 1e-6, "flash did not decay to zero: {prev}");
    }

    #[test]
    fn wall_breach_flash_decays_from_peak_and_guards() {
        let s = ZONE_WALL_BREACH_FLASH_S;
        let amp = ZONE_WALL_BREACH_FLASH_AMP;
        let close_amp = ZONE_WALL_CLOSE_FLASH_AMP;
        assert!(s.is_finite() && s > 0.0);
        assert!((s - 0.45).abs() < 1e-6);
        assert!(amp.is_finite() && amp > 0.0);
        assert!((amp - 0.35).abs() < 1e-6);
        assert!(amp < close_amp, "breach amp {amp} !< close amp {close_amp}");
        // Non-finite and non-positive timers produce no flash.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1, 0.0, -0.0] {
            assert_eq!(wall_breach_flash(bad), 0.0);
        }
        // Peak at or above the window, half at half the window.
        assert!((wall_breach_flash(s * 2.0) - amp).abs() < 1e-6);
        assert!((wall_breach_flash(s) - amp).abs() < 1e-6);
        assert!((wall_breach_flash(s * 0.5) - amp * 0.5).abs() < 1e-5);
        assert!((wall_breach_flash(s * 0.5) - 0.175).abs() < 1e-5);
        // 100-sample sweep over 0.0..=s * 1.5: finite, bounded, monotone in
        // the timer (non-decreasing as the timer grows) and deterministic.
        let mut prev = 0.0f32;
        for i in 0..=100 {
            let timer = s * 1.5 * (i as f32 / 100.0);
            let f = wall_breach_flash(timer);
            assert!(f.is_finite(), "non-finite breach flash at timer={timer}");
            assert!(
                (-1e-6..=amp + 1e-6).contains(&f),
                "breach flash {f} out of range at timer={timer}"
            );
            assert!(
                f >= prev - 1e-6,
                "breach flash fell as timer grew at timer={timer}: {prev} -> {f}"
            );
            assert_eq!(f, wall_breach_flash(timer));
            prev = f;
        }
        assert!(
            (prev - amp).abs() < 1e-6,
            "breach flash never reached peak: {prev}"
        );
    }

    #[test]
    fn wall_close_flash_eased_holds_peak_and_eases_to_zero() {
        let s = ZONE_WALL_CLOSE_FLASH_S;
        let amp = ZONE_WALL_CLOSE_FLASH_AMP;
        assert!(s.is_finite() && s > 0.0);
        assert!((s - 0.6).abs() < 1e-6);
        assert!(amp.is_finite() && amp > 0.0);
        assert!((amp - 0.45).abs() < 1e-6);
        // Non-finite and non-positive timers produce no flash.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wall_close_flash_eased(bad), 0.0);
        }
        for bad in [0.0f32, -0.3] {
            assert_eq!(wall_close_flash_eased(bad), 0.0);
        }
        // Full peak at or above the window.
        assert!((wall_close_flash_eased(s) - amp).abs() < 1e-6);
        assert!((wall_close_flash_eased(s * 2.0) - amp).abs() < 1e-6);
        // Smoothstep midpoint equals the linear 0.5 fraction.
        assert!((wall_close_flash_eased(s * 0.5) - amp * 0.5).abs() < 1e-5);
        // Quarter point: smoothstep is below linear, above at three quarters.
        let low = wall_close_flash_eased(s * 0.25);
        assert!((low - amp * 0.15625).abs() < 1e-5);
        assert!(
            (amp * 0.25 - low) >= 0.03,
            "eased quarter {low} not below linear by 0.03"
        );
        let high = wall_close_flash_eased(s * 0.75);
        assert!((high - amp * 0.84375).abs() < 1e-5);
        assert!(
            (high - amp * 0.75) >= 0.03,
            "eased three-quarter {high} not above linear by 0.03"
        );
        // 100-sample ascending sweep over 0.0..=s: finite, bounded,
        // non-decreasing in the timer and deterministic.
        let mut prev = 0.0f32;
        for i in 0..=100 {
            let timer = s * (i as f32 / 100.0);
            let v = wall_close_flash_eased(timer);
            assert!(
                v.is_finite(),
                "non-finite eased close flash at timer={timer}"
            );
            assert!(
                (-1e-6..=amp + 1e-5).contains(&v),
                "eased close flash {v} out of range at timer={timer}"
            );
            assert!(
                prev <= v + 1e-6,
                "eased close flash fell as timer grew at timer={timer}: {prev} -> {v}"
            );
            assert_eq!(v.to_bits(), wall_close_flash_eased(timer).to_bits());
            prev = v;
        }
        // Smoothstep endpoints: full peak at s, exactly zero at 0.0.
        assert!((wall_close_flash_eased(s) - amp).abs() < 1e-6);
        assert_eq!(wall_close_flash_eased(0.0), 0.0);
    }

    #[test]
    fn wall_breach_flash_eased_holds_peak_and_eases_to_zero() {
        let s = ZONE_WALL_BREACH_FLASH_S;
        let amp = ZONE_WALL_BREACH_FLASH_AMP;
        let close_amp = ZONE_WALL_CLOSE_FLASH_AMP;
        assert!(s.is_finite() && s > 0.0);
        assert!((s - 0.45).abs() < 1e-6);
        assert!(amp.is_finite() && amp > 0.0);
        assert!((amp - 0.35).abs() < 1e-6);
        // Non-finite and non-positive timers produce no flash.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wall_breach_flash_eased(bad), 0.0);
        }
        for bad in [0.0f32, -0.2] {
            assert_eq!(wall_breach_flash_eased(bad), 0.0);
        }
        // Full peak at or above the window.
        assert!((wall_breach_flash_eased(s) - amp).abs() < 1e-6);
        assert!((wall_breach_flash_eased(s * 2.0) - amp).abs() < 1e-6);
        // Smoothstep midpoint, quarter (below linear) and three-quarter
        // (above linear) fractions.
        assert!((wall_breach_flash_eased(s * 0.5) - amp * 0.5).abs() < 1e-5);
        let low = wall_breach_flash_eased(s * 0.25);
        assert!((low - amp * 0.15625).abs() < 1e-5);
        assert!((amp * 0.25 - low) >= 0.03);
        let high = wall_breach_flash_eased(s * 0.75);
        assert!((high - amp * 0.84375).abs() < 1e-5);
        assert!((high - amp * 0.75) >= 0.03);
        // 100-sample ascending sweep over 0.0..=s: finite, bounded,
        // non-decreasing in the timer and deterministic.
        let mut prev = 0.0f32;
        for i in 0..=100 {
            let timer = s * (i as f32 / 100.0);
            let v = wall_breach_flash_eased(timer);
            assert!(
                v.is_finite(),
                "non-finite eased breach flash at timer={timer}"
            );
            assert!(
                (-1e-6..=amp + 1e-5).contains(&v),
                "eased breach flash {v} out of range at timer={timer}"
            );
            assert!(
                prev <= v + 1e-6,
                "eased breach flash fell as timer grew at timer={timer}: {prev} -> {v}"
            );
            assert_eq!(v.to_bits(), wall_breach_flash_eased(timer).to_bits());
            prev = v;
        }
        // Combining with the unchanged cap: full close peak wins over the
        // breach peak; a zero close flash passes the eased breach midpoint
        // through.
        assert!(
            (wall_flash_combined(
                wall_close_flash_eased(ZONE_WALL_CLOSE_FLASH_S),
                wall_breach_flash_eased(s)
            ) - close_amp)
                .abs()
                < 1e-6
        );
        assert!(
            (wall_flash_combined(
                wall_close_flash_eased(0.0),
                wall_breach_flash_eased(s * 0.5)
            ) - amp * 0.5)
                .abs()
                < 1e-5
        );
    }

    #[test]
    fn wall_breach_edge_only_fires_on_inside_to_outside() {
        assert!(wall_breach_edge(Some(false), true));
        assert!(!wall_breach_edge(Some(false), false));
        assert!(!wall_breach_edge(Some(true), true));
        assert!(!wall_breach_edge(Some(true), false));
        assert!(!wall_breach_edge(None, true));
        assert!(!wall_breach_edge(None, false));
    }

    #[test]
    fn wall_flash_combined_caps_takes_max_and_guards() {
        let amp = ZONE_WALL_BREACH_FLASH_AMP;
        let close_amp = ZONE_WALL_CLOSE_FLASH_AMP;
        let samples = [0.0f32, 0.175, 0.35, 0.45];
        for &close in &samples {
            for &breach in &samples {
                let got = wall_flash_combined(close, breach);
                let expect = close.max(breach);
                assert!(
                    (got - expect).abs() < 1e-6,
                    "combined({close}, {breach}) = {got} != {expect}"
                );
            }
        }
        // Values above the closing-flash amplitude clamp to it.
        assert!((wall_flash_combined(0.9, 0.9) - close_amp).abs() < 1e-6);
        assert!((wall_flash_combined(0.9, 0.1) - close_amp).abs() < 1e-6);
        assert!((wall_flash_combined(0.1, 0.9) - close_amp).abs() < 1e-6);
        // Negatives clamp to zero.
        assert_eq!(wall_flash_combined(-0.5, -0.2), 0.0);
        assert_eq!(wall_flash_combined(-1.0, 0.0), 0.0);
        // Any non-finite argument counts as zero in that slot.
        assert!((wall_flash_combined(f32::NAN, 0.2) - 0.2).abs() < 1e-6);
        assert!((wall_flash_combined(0.2, f32::INFINITY) - 0.2).abs() < 1e-6);
        assert_eq!(wall_flash_combined(f32::NAN, f32::NAN), 0.0);
        assert_eq!(wall_flash_combined(f32::NEG_INFINITY, f32::INFINITY), 0.0);
        assert!((wall_flash_combined(f32::INFINITY, 0.3) - 0.3).abs() < 1e-6);
        // 100-sample sweep over pairs: finite, bounded, deterministic.
        for i in 0..=100 {
            let a = -0.2 + 0.8 * (i as f32 / 100.0);
            for j in 0..=10 {
                let b = 0.8 * (j as f32 / 10.0);
                let got = wall_flash_combined(a, b);
                assert!(got.is_finite(), "non-finite combined at ({a}, {b})");
                assert!(
                    (0.0..=close_amp).contains(&got),
                    "combined {got} out of range at ({a}, {b})"
                );
                assert_eq!(got, wall_flash_combined(a, b));
            }
        }
        // Wiring composition: the combined breach peak reaches the tint with
        // the breach amplitude and leaves alpha untouched.
        let combined = wall_flash_combined(0.0, amp);
        let tint = wall_tint_rgb_flash(1.0, combined);
        let base = wall_tint_rgb_blend(1.0);
        for ch in 0..3 {
            let expect = base[ch] * (1.0 + amp);
            assert!(
                (tint[ch] - expect).abs() < 1e-5,
                "combined breach tint channel {ch}: {} != {expect}",
                tint[ch]
            );
        }
        let color = wall_base_color_flash(1.0, 0.8, combined).to_linear();
        assert!(
            (color.alpha - 0.8).abs() < 1e-6,
            "combined breach flash changed alpha: {}",
            color.alpha
        );
    }

    #[test]
    fn wall_tint_rgb_flash_brightens_tint_and_guards() {
        let amp = ZONE_WALL_CLOSE_FLASH_AMP;
        for blend in [0.0f32, 0.35, 1.0] {
            let base = wall_tint_rgb_blend(blend);
            let unflashed = wall_tint_rgb_flash(blend, 0.0);
            let flashed = wall_tint_rgb_flash(blend, amp);
            for ch in 0..3 {
                assert!(
                    (unflashed[ch] - base[ch]).abs() < 1e-6,
                    "zero flash changed channel {ch} at blend {blend}"
                );
                assert!(
                    (flashed[ch] - base[ch] * (1.0 + amp)).abs() < 1e-5,
                    "peak flash channel {ch} at blend {blend}: {} != {}",
                    flashed[ch],
                    base[ch] * (1.0 + amp)
                );
            }
            // Non-finite flash falls back to the unflashed blend.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let t = wall_tint_rgb_flash(blend, bad);
                for ch in 0..3 {
                    assert!(
                        (t[ch] - base[ch]).abs() < 1e-6,
                        "non-finite flash {bad} changed channel {ch} at blend {blend}"
                    );
                }
            }
            // Negative flash clamps to zero.
            let neg = wall_tint_rgb_flash(blend, -0.3);
            for ch in 0..3 {
                assert!(
                    (neg[ch] - base[ch]).abs() < 1e-6,
                    "negative flash changed channel {ch} at blend {blend}"
                );
            }
            // Flash above the amplitude clamps to the peak.
            let over = wall_tint_rgb_flash(blend, amp * 3.0);
            for ch in 0..3 {
                assert!(
                    (over[ch] - flashed[ch]).abs() < 1e-6,
                    "over-range flash channel {ch} at blend {blend}: {} != {}",
                    over[ch],
                    flashed[ch]
                );
            }
        }
        // Neutral tint at peak flash is 1.0 + amp on every channel.
        let neutral = wall_tint_rgb_flash(0.0, amp);
        for (ch, &c) in neutral.iter().enumerate() {
            assert!(
                (c - (1.0 + amp)).abs() < 1e-5,
                "neutral flashed channel {ch} = {c}"
            );
        }
        // Danger tint at peak flash is the documented HDR tint * (1 + amp).
        let danger = wall_tint_rgb_flash(1.0, amp);
        for ch in 0..3 {
            let expect = ZONE_WALL_DANGER_TINT_RGB[ch] * (1.0 + amp);
            assert!(
                (danger[ch] - expect).abs() < 1e-4,
                "danger flashed channel {ch} = {} != {expect}",
                danger[ch]
            );
        }
        // Non-finite blend with finite flash behaves like blend 0.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let t = wall_tint_rgb_flash(bad, amp * 0.5);
            for (ch, &c) in t.iter().enumerate() {
                assert!(
                    (c - (1.0 + amp * 0.5)).abs() < 1e-5,
                    "non-finite blend {bad} channel {ch} = {c}"
                );
            }
        }
        // Sweep blend and flash across their full ranges: finite and bounded
        // between the unflashed tint and the peak-flashed tint.
        for i in 0..=50 {
            let blend = i as f32 / 50.0;
            let base = wall_tint_rgb_blend(blend);
            for j in 0..=50 {
                let flash = amp * (j as f32 / 50.0);
                let t = wall_tint_rgb_flash(blend, flash);
                let again = wall_tint_rgb_flash(blend, flash);
                for (ch, ((&c, &b), &a)) in t.iter().zip(base.iter()).zip(again.iter()).enumerate()
                {
                    assert!(c.is_finite(), "non-finite channel {ch} at blend {blend}");
                    assert!(
                        c >= b - 1e-6,
                        "channel {ch} dimmed at blend {blend}, flash {flash}"
                    );
                    assert!(
                        c <= b * (1.0 + amp) + 1e-5,
                        "channel {ch} over-brightened at blend {blend}, flash {flash}"
                    );
                    assert_eq!(c, a);
                }
            }
        }
    }

    #[test]
    fn wall_base_color_flash_matches_blend_at_zero_and_keeps_alpha() {
        let amp = ZONE_WALL_CLOSE_FLASH_AMP;
        for blend in [0.0f32, 0.4, 1.0] {
            for alpha in [0.0f32, 0.42, 0.9, 1.0] {
                let unflashed = wall_base_color_blend(blend, alpha).to_linear();
                let zero = wall_base_color_flash(blend, alpha, 0.0).to_linear();
                for (a, b) in [
                    (zero.red, unflashed.red),
                    (zero.green, unflashed.green),
                    (zero.blue, unflashed.blue),
                    (zero.alpha, unflashed.alpha),
                ] {
                    assert!(
                        (a - b).abs() < 1e-6,
                        "zero flash mismatch {a} != {b} at blend {blend}, alpha {alpha}"
                    );
                }
                let flashed = wall_base_color_flash(blend, alpha, amp).to_linear();
                assert!(
                    (flashed.alpha - unflashed.alpha).abs() < 1e-6,
                    "flash changed alpha at blend {blend}, alpha {alpha}"
                );
                for (a, b) in [
                    (flashed.red, unflashed.red * (1.0 + amp)),
                    (flashed.green, unflashed.green * (1.0 + amp)),
                    (flashed.blue, unflashed.blue * (1.0 + amp)),
                ] {
                    assert!(
                        (a - b).abs() < 1e-5,
                        "flashed rgb mismatch {a} != {b} at blend {blend}, alpha {alpha}"
                    );
                }
                // Non-finite flash yields the unflashed colour.
                for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                    let lin = wall_base_color_flash(blend, alpha, bad).to_linear();
                    for (a, b) in [
                        (lin.red, unflashed.red),
                        (lin.green, unflashed.green),
                        (lin.blue, unflashed.blue),
                        (lin.alpha, unflashed.alpha),
                    ] {
                        assert!(
                            (a - b).abs() < 1e-6,
                            "non-finite flash {bad} changed {a} != {b}"
                        );
                    }
                }
                // Deterministic.
                assert_eq!(
                    wall_base_color_flash(blend, alpha, amp),
                    wall_base_color_flash(blend, alpha, amp)
                );
            }
            // Alpha guards match wall_base_color_blend: non-finite -> 1.0.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let lin = wall_base_color_flash(blend, bad, amp).to_linear();
                let reference = wall_base_color_blend(blend, bad).to_linear();
                assert!(
                    (lin.alpha - 1.0).abs() < 1e-5,
                    "non-finite alpha {bad} -> {} (expected 1.0)",
                    lin.alpha
                );
                assert!((lin.alpha - reference.alpha).abs() < 1e-6);
                assert!(lin.red.is_finite() && lin.green.is_finite() && lin.blue.is_finite());
            }
            // Out-of-range alpha clamps the same way.
            let neg = wall_base_color_flash(blend, -1.0, amp).to_linear();
            assert_eq!(neg.alpha, 0.0);
            let over = wall_base_color_flash(blend, 2.0, amp).to_linear();
            assert!((over.alpha - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn wall_tint_breath_scale_breathes_and_guards() {
        let amp = ZONE_WALL_DANGER_TINT_BREATH_AMP;
        let close_amp = ZONE_WALL_CLOSE_FLASH_AMP;
        let rate = ZONE_WALL_PULSE_RAD_PER_S;
        let tau = std::f32::consts::TAU;
        assert!((amp - 0.08).abs() < 1e-6, "breath amp {amp}");
        assert!(amp > 0.0 && amp < close_amp);
        let crest = tau / (4.0 * rate);
        let trough = 3.0 * tau / (4.0 * rate);
        // Non-finite time produces no breath at any blend.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for blend in [0.0f32, 0.5, 1.0] {
                let m = wall_tint_breath_scale(bad, blend);
                assert!((m - 1.0).abs() < 1e-6, "non-finite time {bad} -> {m}");
            }
        }
        // Blend 0.0 (inside the zone) is exactly neutral at any time.
        for t in [crest, trough, 0.37f32] {
            let m = wall_tint_breath_scale(t, 0.0);
            assert!((m - 1.0).abs() < 1e-6, "blend 0.0 at t={t} -> {m}");
        }
        // Non-finite and negative blends fall back to 0.0 (neutral).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5] {
            let m = wall_tint_breath_scale(crest, bad);
            assert!((m - 1.0).abs() < 1e-6, "blend {bad} at crest -> {m}");
        }
        // Out-of-range blend clamps to 1.0.
        let over = wall_tint_breath_scale(crest, 2.0);
        assert!((over - (1.0 + amp)).abs() < 1e-5, "over blend -> {over}");
        // Full danger breathes +amp at the crest, -amp at the trough, 1.0 at t=0.
        let high = wall_tint_breath_scale(crest, 1.0);
        assert!((high - (1.0 + amp)).abs() < 1e-5);
        assert!((high - 1.08).abs() < 1e-5, "crest {high}");
        let low = wall_tint_breath_scale(trough, 1.0);
        assert!((low - (1.0 - amp)).abs() < 1e-5);
        assert!((low - 0.92).abs() < 1e-5, "trough {low}");
        let zero = wall_tint_breath_scale(0.0, 1.0);
        assert!((zero - 1.0).abs() < 1e-6, "t=0 -> {zero}");
        // Half danger breathes at half amplitude.
        let half = wall_tint_breath_scale(crest, 0.5);
        assert!((half - (1.0 + amp * 0.5)).abs() < 1e-5);
        assert!((half - 1.04).abs() < 1e-5, "half crest {half}");
        // Period sweep: finite, bounded and deterministic.
        let period = tau / rate;
        for i in 0..=100 {
            let t = period * (i as f32 / 100.0);
            let m = wall_tint_breath_scale(t, 1.0);
            assert!(m.is_finite(), "non-finite breath at t={t}");
            assert!(
                (1.0 - amp - 1e-6..=1.0 + amp + 1e-6).contains(&m),
                "breath {m} out of range at t={t}"
            );
            assert_eq!(m, wall_tint_breath_scale(t, 1.0));
        }
    }

    #[test]
    fn wall_tint_rgb_flash_breath_composes_and_guards() {
        let amp = ZONE_WALL_DANGER_TINT_BREATH_AMP;
        let close_amp = ZONE_WALL_CLOSE_FLASH_AMP;
        let crest = std::f32::consts::TAU / (4.0 * ZONE_WALL_PULSE_RAD_PER_S);
        for blend in [0.0f32, 0.35, 1.0] {
            for flash in [0.0f32, close_amp] {
                for t in [0.0f32, crest, 3.0 * crest] {
                    let base = wall_tint_rgb_flash(blend, flash);
                    let got = wall_tint_rgb_flash_breath(blend, flash, t);
                    let m = wall_tint_breath_scale(t, blend);
                    for ch in 0..3 {
                        assert!(
                            (got[ch] - base[ch] * m).abs() < 1e-5,
                            "breath tint channel {ch} at blend {blend}, flash {flash}, t {t}: {} != {}",
                            got[ch],
                            base[ch] * m
                        );
                        assert!(got[ch].is_finite());
                    }
                }
                // Non-finite time equals the unbreathing flashed tint.
                let base = wall_tint_rgb_flash(blend, flash);
                for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                    let got = wall_tint_rgb_flash_breath(blend, flash, bad);
                    for ch in 0..3 {
                        assert!(
                            (got[ch] - base[ch]).abs() < 1e-6,
                            "bad time {bad} changed channel {ch} at blend {blend}, flash {flash}"
                        );
                    }
                }
            }
        }
        // Blend 0.0 at the crest equals the unbreathing tint.
        for flash in [0.0f32, close_amp] {
            let base = wall_tint_rgb_flash(0.0, flash);
            let got = wall_tint_rgb_flash_breath(0.0, flash, crest);
            for ch in 0..3 {
                assert!(
                    (got[ch] - base[ch]).abs() < 1e-6,
                    "blend 0.0 crest channel {ch}: {} != {}",
                    got[ch],
                    base[ch]
                );
            }
        }
        // Full danger at peak flash and the breath crest multiplies the
        // flashed tint by 1 + breath amp.
        let flash = close_amp;
        let base = wall_tint_rgb_flash(1.0, flash);
        let got = wall_tint_rgb_flash_breath(1.0, flash, crest);
        for ch in 0..3 {
            let expect = base[ch] * (1.0 + amp);
            assert!(
                (got[ch] - expect).abs() < 1e-4,
                "danger crest channel {ch}: {} != {expect}",
                got[ch]
            );
            assert!(got[ch].is_finite());
        }
        // Deterministic.
        assert_eq!(
            wall_tint_rgb_flash_breath(1.0, flash, crest),
            wall_tint_rgb_flash_breath(1.0, flash, crest)
        );
    }

    #[test]
    fn wall_base_color_flash_breath_keeps_alpha_and_base_shape() {
        let close_amp = ZONE_WALL_CLOSE_FLASH_AMP;
        let crest = std::f32::consts::TAU / (4.0 * ZONE_WALL_PULSE_RAD_PER_S);
        // Alpha guards are unchanged: rgb breathes, alpha still follows the
        // shimmer guards exactly.
        let flash = close_amp;
        for alpha in [0.42f32, 0.0, 1.0, 2.0, -1.0, f32::NAN, f32::INFINITY] {
            let breathed = wall_base_color_flash_breath(1.0, alpha, flash, crest).to_linear();
            let base = wall_base_color_flash(1.0, alpha, flash).to_linear();
            assert!(
                (breathed.alpha - base.alpha).abs() < 1e-6,
                "breath changed alpha at alpha {alpha}: {} != {}",
                breathed.alpha,
                base.alpha
            );
            let tint = wall_tint_rgb_flash_breath(1.0, flash, crest);
            for (got, want) in [
                (breathed.red, tint[0]),
                (breathed.green, tint[1]),
                (breathed.blue, tint[2]),
            ] {
                assert!(
                    (got - want).abs() < 1e-5,
                    "breath rgb mismatch at alpha {alpha}: {got} != {want}"
                );
            }
        }
        // Non-finite time leaves the linear RGBA equal to the unbreathing base.
        for blend in [0.0f32, 0.6] {
            for flash in [0.0f32, close_amp] {
                let base = wall_base_color_flash(blend, 0.5, flash).to_linear();
                for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                    let got = wall_base_color_flash_breath(blend, 0.5, flash, bad).to_linear();
                    for (a, b) in [
                        (got.red, base.red),
                        (got.green, base.green),
                        (got.blue, base.blue),
                        (got.alpha, base.alpha),
                    ] {
                        assert!(
                            (a - b).abs() < 1e-6,
                            "bad time {bad} changed RGBA at blend {blend}: {a} != {b}"
                        );
                    }
                }
            }
        }
        // Blend 0.0 at the crest equals the unbreathing base colour.
        for flash in [0.0f32, close_amp] {
            let base = wall_base_color_flash(0.0, 0.5, flash).to_linear();
            let got = wall_base_color_flash_breath(0.0, 0.5, flash, crest).to_linear();
            for (a, b) in [
                (got.red, base.red),
                (got.green, base.green),
                (got.blue, base.blue),
                (got.alpha, base.alpha),
            ] {
                assert!(
                    (a - b).abs() < 1e-6,
                    "blend 0.0 crest changed RGBA: {a} != {b}"
                );
            }
        }
        // Deterministic.
        assert_eq!(
            wall_base_color_flash_breath(1.0, 0.5, close_amp, crest),
            wall_base_color_flash_breath(1.0, 0.5, close_amp, crest)
        );
    }

    #[test]
    fn wall_tint_breath_scale_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        let amp = ZONE_WALL_DANGER_TINT_BREATH_AMP;
        let rate = ZONE_WALL_PULSE_RAD_PER_S;
        let pi = std::f32::consts::PI;
        let crest = TAU / (4.0 * rate);
        let trough = 3.0 * TAU / (4.0 * rate);
        let crossing = pi / rate;
        // Blend 0.0 (inside the zone) is exactly neutral at every time.
        for t in [crest, trough, 0.0f32, crossing, 0.37] {
            assert_eq!(
                wall_tint_breath_scale_eased(t, 0.0),
                1.0,
                "blend 0.0 at t={t} must be exactly 1.0"
            );
        }
        // Blend 1.0 matches the legacy raw curve at peaks and crossings.
        for (t, expect) in [
            (crest, 1.0 + amp),
            (trough, 1.0 - amp),
            (0.0, 1.0),
            (crossing, 1.0),
        ] {
            let eased = wall_tint_breath_scale_eased(t, 1.0);
            let legacy = wall_tint_breath_scale(t, 1.0);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "eased {eased} != legacy {legacy} at t={t}"
            );
            assert!(
                (eased - expect).abs() < 1e-5,
                "eased {eased} != expected {expect} at t={t}"
            );
        }
        assert!((wall_tint_breath_scale_eased(crest, 1.0) - 1.08).abs() < 1e-5);
        assert!((wall_tint_breath_scale_eased(trough, 1.0) - 0.92).abs() < 1e-5);
        // Smoothstep shoulders: faster swing than raw sine, still bounded.
        let upper_t = TAU / (8.0 * rate);
        let upper_eased = wall_tint_breath_scale_eased(upper_t, 1.0);
        let upper_legacy = wall_tint_breath_scale(upper_t, 1.0);
        assert!(
            upper_eased > upper_legacy,
            "upper shoulder {upper_eased} not above legacy {upper_legacy}"
        );
        assert!(upper_eased <= 1.0 + amp + 1e-6);
        assert!(upper_eased <= 1.0 + amp);
        let lower_t = -TAU / (8.0 * rate);
        let lower_eased = wall_tint_breath_scale_eased(lower_t, 1.0);
        let lower_legacy = wall_tint_breath_scale(lower_t, 1.0);
        assert!(
            lower_eased < lower_legacy,
            "lower shoulder {lower_eased} not below legacy {lower_legacy}"
        );
        assert!(lower_eased >= 1.0 - amp - 1e-6);
        assert!(lower_eased >= 1.0 - amp);
        // Blend 0.5 matches at peaks/crossings and breathes at half amplitude.
        for t in [crest, trough, 0.0f32, crossing] {
            let eased = wall_tint_breath_scale_eased(t, 0.5);
            let legacy = wall_tint_breath_scale(t, 0.5);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "half blend eased {eased} != legacy {legacy} at t={t}"
            );
            assert!(
                (1.0 - amp * 0.5 - 1e-6..=1.0 + amp * 0.5 + 1e-6).contains(&eased),
                "half blend {eased} out of range at t={t}"
            );
        }
        // Out-of-range blend clamps to 1.0; negative/non-finite falls back to 0.0.
        assert_eq!(
            wall_tint_breath_scale_eased(crest, 2.0).to_bits(),
            wall_tint_breath_scale_eased(crest, 1.0).to_bits()
        );
        assert_eq!(wall_tint_breath_scale_eased(crest, -1.0), 1.0);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(wall_tint_breath_scale_eased(crest, bad), 1.0);
            for blend in [0.0f32, 0.5, 1.0] {
                assert_eq!(wall_tint_breath_scale_eased(bad, blend), 1.0);
            }
        }
        // Sweep 0..=100 across blends including NaN: bounded, deterministic.
        for i in 0..=100 {
            let t = i as f32;
            for blend in [0.0f32, 0.25, 0.5, 0.75, 1.0, f32::NAN] {
                let m = wall_tint_breath_scale_eased(t, blend);
                assert!(
                    m.is_finite(),
                    "non-finite tint breath at t={t}, blend={blend}"
                );
                assert!(
                    (1.0 - amp - 1e-6..=1.0 + amp + 1e-6).contains(&m),
                    "tint breath {m} out of range at t={t}, blend={blend}"
                );
                assert_eq!(
                    m.to_bits(),
                    wall_tint_breath_scale_eased(t, blend).to_bits(),
                    "non-deterministic tint breath at t={t}, blend={blend}"
                );
            }
        }
    }

    #[test]
    fn zone_wall_flash_breath_eased_parity_bounds_and_alpha_guard() {
        let rate = ZONE_WALL_PULSE_RAD_PER_S;
        let pi = std::f32::consts::PI;
        let crest = TAU / (4.0 * rate);
        let trough = 3.0 * TAU / (4.0 * rate);
        let crossing = pi / rate;
        let peaks = [0.0f32, crest, trough, crossing];
        let upper = TAU / (8.0 * rate);
        let lower = -TAU / (8.0 * rate);
        // Composed tint: parity with legacy at peaks/crossings.
        for blend in [0.0f32, 0.5, 1.0] {
            for flash in [0.0f32, 0.2, 0.45] {
                for t in peaks {
                    let eased = wall_tint_rgb_flash_breath_eased(blend, flash, t);
                    let legacy = wall_tint_rgb_flash_breath(blend, flash, t);
                    for ch in 0..3 {
                        assert!(
                            (eased[ch] - legacy[ch]).abs() < 1e-5,
                            "channel {ch} eased {} != legacy {} at blend {blend}, flash {flash}, t {t}",
                            eased[ch],
                            legacy[ch]
                        );
                    }
                }
                // Blend 0.0 equals the unbreathing flashed tint exactly.
                let base = wall_tint_rgb_flash(blend, flash);
                if blend == 0.0 {
                    for t in peaks {
                        assert_eq!(wall_tint_rgb_flash_breath_eased(blend, flash, t), base);
                    }
                }
                // Non-finite time equals the unbreathing flashed tint exactly.
                for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                    assert_eq!(
                        wall_tint_rgb_flash_breath_eased(blend, flash, bad),
                        base,
                        "bad time {bad} at blend {blend}, flash {flash}"
                    );
                }
                // Always finite and positive over a sweep.
                for i in 0..=60 {
                    let t = i as f32 * 0.05;
                    let got = wall_tint_rgb_flash_breath_eased(blend, flash, t);
                    for (ch, &value) in got.iter().enumerate() {
                        assert!(
                            value.is_finite() && value > 0.0,
                            "bad tint channel {ch} = {value} at t={t}"
                        );
                    }
                    assert_eq!(
                        got,
                        wall_tint_rgb_flash_breath_eased(blend, flash, t),
                        "non-deterministic tint at t={t}"
                    );
                }
            }
        }
        // Upper shoulder brightens above legacy, lower shoulder dims below it.
        let flash = 0.0f32;
        let up_eased = wall_tint_rgb_flash_breath_eased(1.0, flash, upper);
        let up_legacy = wall_tint_rgb_flash_breath(1.0, flash, upper);
        let down_eased = wall_tint_rgb_flash_breath_eased(1.0, flash, lower);
        let down_legacy = wall_tint_rgb_flash_breath(1.0, flash, lower);
        for ch in 0..3 {
            assert!(
                up_eased[ch] > up_legacy[ch],
                "upper shoulder channel {ch}: {} <= {}",
                up_eased[ch],
                up_legacy[ch]
            );
            assert!(
                down_eased[ch] < down_legacy[ch],
                "lower shoulder channel {ch}: {} >= {}",
                down_eased[ch],
                down_legacy[ch]
            );
        }
        // Base colour: rgb equals the eased tint, alpha guards match legacy.
        for t in peaks {
            let tint = wall_tint_rgb_flash_breath_eased(1.0, 0.2, t);
            let col = wall_base_color_flash_breath_eased(1.0, 0.5, 0.2, t).to_linear();
            for (got, want) in [
                (col.red, tint[0]),
                (col.green, tint[1]),
                (col.blue, tint[2]),
            ] {
                assert!(
                    (got - want).abs() < 1e-6,
                    "base colour rgb {got} != eased tint {want} at t={t}"
                );
            }
            let legacy = wall_base_color_flash_breath(1.0, 0.5, 0.2, t).to_linear();
            for (a, b) in [
                (col.red, legacy.red),
                (col.green, legacy.green),
                (col.blue, legacy.blue),
                (col.alpha, legacy.alpha),
            ] {
                assert!(
                    (a - b).abs() < 1e-5,
                    "base colour parity failed at t={t}: {a} != {b}"
                );
            }
        }
        for alpha in [-1.0f32, 0.0, 0.5, 1.0, 2.0, f32::NAN] {
            let eased = wall_base_color_flash_breath_eased(1.0, alpha, 0.2, crest).to_linear();
            let legacy = wall_base_color_flash_breath(1.0, alpha, 0.2, crest).to_linear();
            assert!(
                (eased.alpha - legacy.alpha).abs() < 1e-6,
                "alpha guard mismatch at alpha {alpha}: {} != {}",
                eased.alpha,
                legacy.alpha
            );
            let expect_alpha = if alpha.is_finite() {
                alpha.clamp(0.0, 1.0)
            } else {
                1.0
            };
            assert!(
                (eased.alpha - expect_alpha).abs() < 1e-6,
                "alpha {alpha} -> {} expected {expect_alpha}",
                eased.alpha
            );
        }
        // Non-finite time with blend 0 equals the unbreathing base colour.
        for alpha in [0.5f32, f32::NAN, -1.0, 2.0] {
            let base = wall_base_color_flash(0.0, alpha, 0.2).to_linear();
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let got = wall_base_color_flash_breath_eased(0.0, alpha, 0.2, bad).to_linear();
                for (a, b) in [
                    (got.red, base.red),
                    (got.green, base.green),
                    (got.blue, base.blue),
                    (got.alpha, base.alpha),
                ] {
                    assert!(
                        (a - b).abs() < 1e-6,
                        "bad time {bad} changed RGBA at alpha {alpha}: {a} != {b}"
                    );
                }
            }
        }
        // Deterministic.
        assert_eq!(
            wall_base_color_flash_breath_eased(1.0, 0.5, 0.2, crest),
            wall_base_color_flash_breath_eased(1.0, 0.5, 0.2, crest)
        );
        assert_eq!(
            wall_tint_rgb_flash_breath_eased(1.0, 0.2, crest),
            wall_tint_rgb_flash_breath_eased(1.0, 0.2, crest)
        );
    }
}
