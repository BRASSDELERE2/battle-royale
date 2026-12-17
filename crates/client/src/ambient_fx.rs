//! Ambient sunlit dust motes: a single merged mesh of tiny warm additive
//! cubes drifting slowly around the camera during live matches.
//!
//! Purpose: the arena air was visually empty in bright daylight. A faint
//! volume of drifting motes catches the sun, so the space between the player
//! and the geometry reads as air rather than a vacuum, and small camera
//! movements produce parallax that sells depth. The motes are deliberately
//! small (a couple of centimetres), warm-biased and low-alpha: they should be
//! noticed only in aggregate, never read as particles or gameplay cues.
//!
//! One entity, one mesh, one draw call: all [`MOTE_COUNT`] cubes live in a
//! single merged [`Mesh`] spawned once at Startup. Every frame the Update
//! system rewrites the mesh's `POSITION` and `COLOR` attributes in place
//! (`Assets<Mesh>::get_mut` + `try_attribute_mut`) — 288 vertices, a trivial
//! CPU cost — instead of spawning per-mote entities or per-mote transforms.
//! Because the vertex positions are world-space and rewritten concurrently,
//! the mesh's cached AABB (computed once at Startup around the origin) never
//! tracks them, so the entity carries [`NoFrustumCulling`]: Bevy's culling
//! sphere would otherwise drop the whole cloud whenever the origin leaves the
//! view frustum. The motes also never cast or receive shadows.
//!
//! Wrap + fade: each mote drifts along [`MOTE_DRIFT_MPS`] from a deterministic
//! offset inside a box of half-extents [`MOTE_BOX_HALF`] centred on the
//! camera. When an axis leaves the box it wraps to the opposite side
//! ([`wrap_axis`]) so a finite pool of motes always surrounds the camera as it
//! moves. A wrap teleports a mote from one edge to the other, which would
//! read as a visible pop, so [`mote_alpha`] fades motes out between
//! [`MOTE_FADE_NEAR_M`] and [`MOTE_FADE_FAR_M`]: the box diagonal is longer
//! than the fade distance, so every mote is already fully transparent by the
//! time it reaches a wrap boundary and the teleport is invisible.
//!
//! Gentle twinkle: each mote's fade alpha is additionally multiplied by a
//! deterministic per-mote shimmer factor in `0.65..=1.0`
//! ([`MOTE_TWINKLE_MIN`] to 1.0) oscillating at [`MOTE_TWINKLE_RATE`] rad/s
//! with a fixed per-index phase ([`mote_twinkle`]), so neighbouring motes
//! brighten and dim out of step and the sunlit air subtly shimmers instead of
//! reading as a static field of dots. In step with that alpha twinkle, each
//! mote's cube edge also twinkles gently between [`MOTE_SIZE_TWINKLE_MIN`]
//! (80% of [`MOTE_SIZE_M`] at the twinkle trough) and 100% at the crest
//! ([`mote_size_scale`]), so dimmer motes read as slightly smaller specks.
//!
//! Per-mote twinkle tempo: on top of the fixed per-index phase, each mote also
//! gets a deterministic twinkle tempo multiplier in
//! [`MOTE_TWINKLE_RATE_SCALE_MIN`, `MOTE_TWINKLE_RATE_SCALE_MAX`]
//! (0.75x..=1.3x of [`MOTE_TWINKLE_RATE`], i.e. ~1.275..=2.21 rad/s) from
//! [`mote_twinkle_rate_scale`]`(index)`, so neighbouring motes shimmer at
//! slightly different tempos as well as phases. The live path uses the
//! smoothstep-eased [`mote_twinkle_tempo_eased`],
//! [`mote_size_scale_tempo_eased`] and [`mote_tint_tempo_eased`] to keep
//! alpha, cube size and warm/cool tint in step per mote, at that mote's own
//! tempo, with a cubic smoothstep over the raw normalized twinkle phase so
//! the curve has zero slope at the crest and trough (motes linger gently at
//! their dimmest and brightest breaths, with a faster upper shoulder) while
//! still matching the raw crest, trough and midpoint values. The raw tempo
//! helpers ([`mote_twinkle_tempo`], [`mote_size_scale_tempo`],
//! [`mote_tint_tempo`]) and the legacy base-tempo helpers ([`mote_twinkle`],
//! [`mote_size_scale`], [`mote_tint_at`]) are unchanged for compatibility and
//! tests.
//!
//! Gentle sway: on top of the shared linear drift, each mote layers a slow,
//! bounded Lissajous offset from [`mote_sway`]: amplitude [`MOTE_SWAY_AMP_M`]
//! (0.12 m) on X and Z, 60% of that on Y via [`MOTE_SWAY_Y_SCALE`] (0.6),
//! oscillating at [`MOTE_SWAY_RATE_RAD_PER_S`] (0.5 rad/s). Per-index phases
//! come from SplitMix64 `hash_unit` salts, like the other per-mote variation,
//! and the sway is added before wrapping, so the dust cloud meanders softly
//! rather than sliding in straight parallel lines. Non-finite time contributes
//! no sway.
//!
//! Per-mote sway tempo: every mote also sways at its own deterministic tempo.
//! Pure [`mote_sway_rate_scale`]`(index)` hashes salt 0x53_57_41_59 into
//! [`MOTE_SWAY_RATE_SCALE_MIN`, `MOTE_SWAY_RATE_SCALE_MAX`] (0.75..=1.3), and
//! [`mote_sway_tempo`]`(index, t)` evaluates the same Lissajous sway as
//! [`mote_sway`] with angular rate `MOTE_SWAY_RATE_RAD_PER_S * scale`, so
//! neighbouring motes meander at staggered rates instead of one shared tempo.
//! The live runtime path [`mote_position_tempo_eased`]`(index, camera, t)`
//! layers [`mote_drift_scale`] drift, the smoothstep-eased per-mote tempo sway
//! from [`mote_sway_tempo_eased`] and the smoothstep-eased shared
//! [`mote_gust_eased`] before wrapping and fading. Easing each motion harmonic
//! through a cubic smoothstep over its normalized value keeps zero slope at
//! the peaks and troughs (motes linger at each turn) while sweeping faster
//! through the middle, still matching the raw motion at every peak, trough and
//! zero crossing. Legacy raw [`mote_position_tempo`], constant-sway
//! [`mote_position_at`], [`mote_sway_tempo`], [`mote_sway`] and [`mote_gust`]
//! stay unchanged for compatibility and tests.
//!
//! Per-mote drift pace: each mote's linear drift term `MOTE_DRIFT_MPS * t` is
//! scaled uniformly along the drift vector by a deterministic per-index factor
//! from [`mote_drift_scale`] in [`MOTE_DRIFT_SCALE_MIN`, `MOTE_DRIFT_SCALE_MAX`]
//! (0.75..=1.25, hashed from the index with SplitMix64 `hash_unit`), so
//! neighbouring motes slide past one another gradually instead of holding
//! formation. The live path layers this drift with the eased per-mote tempo
//! sway and eased shared gust in [`mote_position_tempo_eased`], while the base
//! [`mote_position`] keeps the constant 1.0 drift, [`mote_position_at`] keeps
//! the legacy constant-tempo sway and [`mote_position_tempo`] keeps the raw
//! motion phases for compatibility and tests. Wrap, fade and
//! twinkle/size/tint stay unchanged; non-finite inputs are guarded exactly as
//! before.
//!
//! Shared gust: all motes also share one slow wind-gust offset from
//! [`mote_gust`]`(t)`: amplitude [`MOTE_GUST_AMP_M`] (0.22 m) on X with
//! smaller bounded Y (25%, [`MOTE_GUST_Y_FACTOR`]) and Z (35%,
//! [`MOTE_GUST_Z_FACTOR`]) harmonics at [`MOTE_GUST_RAD_PER_S`] (0.32 rad/s,
//! ~19.6 s cycle). The live runtime uses the smoothstep-eased
//! [`mote_gust_eased`]`(t)`, which shares the raw gust's bounds, period and
//! peak/trough/crossing values but eases with zero slope at each harmonic's
//! extremes. The gust is added before wrapping so the whole cloud surges
//! gently together while the per-mote sway keeps motes out of phase;
//! non-finite time contributes zero gust.
//!
//! Colour-temperature variation: each mote also gets a fixed per-index tint
//! from [`mote_color`], interpolated between [`MOTE_COOL_RGB`] (pale
//! blue-white) and [`MOTE_WARM_RGB`] (sunlit gold, close to the [`MOTE_RGB`]
//! reference). Some motes read slightly cooler like pale dust, others warmer
//! and more golden, so the cloud gains depth and variety while staying
//! subtle and warm-biased overall. On live frames the tint also breathes
//! gently in step with the twinkle via [`mote_tint_at`]`(index, t)`: dimmer
//! motes pull slightly toward [`MOTE_COOL_RGB`] and brighter ones slightly
//! toward [`MOTE_WARM_RGB`] (fractions [`MOTE_TINT_COOL_PULL`] and
//! [`MOTE_TINT_WARM_PULL`]), keeping each mote's base variation; non-finite
//! time returns the base [`mote_color`] tint. The initial [`build_motes_mesh`]
//! keeps using the fixed [`mote_color`] tint as its rest starting point,
//! while the per-frame rewrite in `update_motes` writes the breathing tints;
//! only the alpha channel fades and twinkles.
//!
//! Visibility: hidden outside a live match (`LocalPlayer::lobby_state != 2`,
//! i.e. lobby, countdown, match over), so menus and the lobby stay clean and
//! the motes never hang around a stationary lobby camera. Hidden too before
//! the game resources exist or before the world camera has spawned; test
//! Apps that install this module without game resources never panic
//! (`Option<Res<LocalPlayer>>`, missing camera handled).
//!
//! Wiring (see `main.rs`): `crate::ambient_fx::install(&mut app);`

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::material::AlphaMode;
use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;

use crate::game::{LocalPlayer, WorldCamera};

/// Number of dust motes in the cloud. Each is one small cube in the merged
/// mesh; 36 keeps the air alive without ever looking like a particle system.
pub const MOTE_COUNT: usize = 36;
/// Half-extents (metres) of the wrap box centred on the camera. Motes live in
/// `camera +/- MOTE_BOX_HALF` per axis and wrap when they drift past an edge.
/// The box is wider than it is tall, matching how the eye scans a room.
pub const MOTE_BOX_HALF: Vec3 = Vec3::new(7.0, 4.0, 7.0);
/// Cube edge length (metres). Dust, not debris.
pub const MOTE_SIZE_M: f32 = 0.022;
/// Drift velocity (m/s) shared by every mote. Slow and slightly upward so the
/// cloud feels suspended in warming air rather than falling.
pub const MOTE_DRIFT_MPS: Vec3 = Vec3::new(0.10, 0.04, 0.06);
/// Minimum and maximum per-mote drift speed multipliers: each mote's linear
/// drift velocity is [`MOTE_DRIFT_MPS`] scaled uniformly (all axes) by a
/// deterministic per-index factor in this range from [`mote_drift_scale`], so
/// neighbouring motes slide past one another gradually instead of holding
/// formation. 1.0 is the neutral pace (the bounds are symmetric around it).
pub const MOTE_DRIFT_SCALE_MIN: f32 = 0.75;
pub const MOTE_DRIFT_SCALE_MAX: f32 = 1.25;
/// Lower bound of the per-mote sway tempo multiplier: the slowest motes sway
/// at 0.75x the base [`MOTE_SWAY_RATE_RAD_PER_S`] (0.375 rad/s), via
/// [`mote_sway_rate_scale`].
pub const MOTE_SWAY_RATE_SCALE_MIN: f32 = 0.75;
/// Upper bound of the per-mote sway tempo multiplier: the quickest motes sway
/// at 1.3x the base [`MOTE_SWAY_RATE_RAD_PER_S`] (0.65 rad/s), via
/// [`mote_sway_rate_scale`].
pub const MOTE_SWAY_RATE_SCALE_MAX: f32 = 1.3;
/// Amplitude (metres) of the gentle per-mote Lissajous sway layered on top
/// of the linear drift: X and Z each swing `+/- MOTE_SWAY_AMP_M` and Y
/// swings `+/- MOTE_SWAY_AMP_M * MOTE_SWAY_Y_SCALE`.
pub const MOTE_SWAY_AMP_M: f32 = 0.12;
/// Vertical fraction of [`MOTE_SWAY_AMP_M`] used for the Y sway component
/// (motes bob less vertically than they wander horizontally).
pub const MOTE_SWAY_Y_SCALE: f32 = 0.6;
/// Angular rate (radians per second) of the per-mote sway: slow (~12.6 s
/// per full sine cycle at 0.5 rad/s) so the sway reads as suspended air
/// rather than jitter.
pub const MOTE_SWAY_RATE_RAD_PER_S: f32 = 0.5;
/// Amplitude (metres) of the shared wind gust layered onto every mote: the
/// X component swings `+/- MOTE_GUST_AMP_M`, Y swings
/// `+/- MOTE_GUST_AMP_M * MOTE_GUST_Y_FACTOR` and Z swings
/// `+/- MOTE_GUST_AMP_M * MOTE_GUST_Z_FACTOR`.
pub const MOTE_GUST_AMP_M: f32 = 0.22;
/// Vertical fraction of [`MOTE_GUST_AMP_M`] used for the shared gust's Y
/// component (the gust is mostly horizontal).
pub const MOTE_GUST_Y_FACTOR: f32 = 0.25;
/// Z fraction of [`MOTE_GUST_AMP_M`] used for the shared gust's Z
/// component (a gentle cross-breeze).
pub const MOTE_GUST_Z_FACTOR: f32 = 0.35;
/// Angular rate (radians per second) of the shared wind gust: slow (~19.6 s
/// per full cycle at 0.32 rad/s) so the cloud surge reads as a breeze, not
/// jitter.
pub const MOTE_GUST_RAD_PER_S: f32 = 0.32;
/// Distance (metres) from the camera at which a mote reaches full opacity.
pub const MOTE_FADE_NEAR_M: f32 = 1.0;
/// Distance (metres) from the camera at which a mote is fully transparent.
/// Shorter than the wrap-box diagonal so motes vanish before wrapping.
pub const MOTE_FADE_FAR_M: f32 = 7.0;
/// Reference mote colour (linear RGB): warm white, the tint of a sunlit dust
/// speck and close to the warm end of the per-mote variation. Multiplied by
/// the per-vertex alpha in the additive material; the actual per-mote RGB is
/// [`mote_color`], which varies between [`MOTE_COOL_RGB`] and
/// [`MOTE_WARM_RGB`].
#[allow(dead_code)] // warm reference anchor checked by tests; per-mote RGB comes from mote_color
pub const MOTE_RGB: [f32; 3] = [1.0, 0.95, 0.80];
/// Cool end of the per-mote colour-temperature variation (pale blue-white)
/// for [`mote_color`].
pub const MOTE_COOL_RGB: [f32; 3] = [0.82, 0.93, 1.0];
/// Warm end of the per-mote colour-temperature variation (sunlit gold);
/// close to [`MOTE_RGB`] so the cloud stays warm-biased overall.
pub const MOTE_WARM_RGB: [f32; 3] = [1.0, 0.95, 0.78];
/// Angular rate (rad/s) of the gentle per-mote twinkle, about one cycle every
/// 3.7 seconds. Slow enough to read as a shimmer, never as a flicker.
pub const MOTE_TWINKLE_RATE: f32 = 1.7;
/// Minimum twinkle opacity factor. A mote's fade alpha is scaled between this
/// floor and 1.0 (peak), so it dims subtly without ever vanishing.
pub const MOTE_TWINKLE_MIN: f32 = 0.65;
/// Minimum cube-edge scale of the subtle size twinkle: a mote's cube shrinks
/// to 80% of [`MOTE_SIZE_M`] at the twinkle trough and returns to full size
/// (1.0) at the crest, in step with its alpha twinkle. Deliberately gentler
/// than the alpha range so the motes still read as dust, not pulsing sprites.
pub const MOTE_SIZE_TWINKLE_MIN: f32 = 0.8;
/// Lower bound of the per-mote twinkle tempo multiplier: the slowest motes
/// shimmer at 0.75x the base [`MOTE_TWINKLE_RATE`] (~1.275 rad/s), via
/// [`mote_twinkle_rate_scale`].
pub const MOTE_TWINKLE_RATE_SCALE_MIN: f32 = 0.75;
/// Upper bound of the per-mote twinkle tempo multiplier: the quickest motes
/// shimmer at 1.3x the base [`MOTE_TWINKLE_RATE`] (~2.21 rad/s), via
/// [`mote_twinkle_rate_scale`].
pub const MOTE_TWINKLE_RATE_SCALE_MAX: f32 = 1.3;
/// Fractional pull of a mote's colour toward [`MOTE_COOL_RGB`] at the
/// trough of its twinkle (dimmest / smallest phase): 0.30.
pub const MOTE_TINT_COOL_PULL: f32 = 0.30;
/// Fractional pull of a mote's colour toward [`MOTE_WARM_RGB`] at the
/// crest of its twinkle (brightest / largest phase): 0.25.
pub const MOTE_TINT_WARM_PULL: f32 = 0.25;

/// Vertices per cube in the merged mesh.
const VERTS_PER_MOTE: usize = 8;
/// Indices per cube (12 triangles).
const INDICES_PER_MOTE: usize = 36;
/// Hash salt for the per-mote twinkle tempo multiplier (distinct from the
/// 0x54_00 twinkle-phase salt and all other per-mote salt domains).
const MOTE_TWINKLE_RATE_SALT: u64 = 0x54_01;

/// Corner signs of a unit cube, indexed by bit pattern
/// (`bit0 = x`, `bit1 = y`, `bit2 = z`; set bit means `+0.5`). Scale by
/// [`MOTE_SIZE_M`] to get corner offsets; [`CUBE_INDICES`] is written against
/// this exact order and the Update system reuses it, so the two must stay in
/// lockstep.
const CUBE_CORNER_SIGNS: [[f32; 3]; VERTS_PER_MOTE] = [
    [-1.0, -1.0, -1.0],
    [1.0, -1.0, -1.0],
    [-1.0, 1.0, -1.0],
    [1.0, 1.0, -1.0],
    [-1.0, -1.0, 1.0],
    [1.0, -1.0, 1.0],
    [-1.0, 1.0, 1.0],
    [1.0, 1.0, 1.0],
];

/// Cube triangle index template, outward (counter-clockwise) winding for the
/// [`CUBE_CORNER_SIGNS`] order: -Z, +Z, -X, +X, -Y, +Y. The material is
/// double-sided (`cull_mode: None`) so winding is belt-and-braces, but keeping
/// it correct means normals, lighting and any future lit variant agree.
const CUBE_INDICES: [u32; INDICES_PER_MOTE] = [
    0, 2, 1, 1, 2, 3, // -Z
    4, 5, 6, 5, 7, 6, // +Z
    0, 6, 2, 0, 4, 6, // -X
    1, 3, 7, 1, 7, 5, // +X
    0, 1, 5, 0, 5, 4, // -Y
    2, 6, 3, 3, 6, 7, // +Y
];

/// Marker on the single merged dust-mote entity.
#[derive(Component)]
pub struct AmbientMotes;

/// One step of the SplitMix64 integer hash. Used only to derive the fixed,
/// per-mote pseudo-random offsets; a hash (rather than an RNG) keeps
/// [`mote_offset`] pure and reproducible across runs and sides.
fn splitmix64(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Deterministic value in `[0, 1)` for a mote index and axis salt: a hashed
/// integer's top 24 bits mapped into the unit interval (24 bits is exactly
/// representable in an `f32`, so the result is stable and never reaches 1.0).
fn hash_unit(index: usize, salt: u64) -> f32 {
    let h = splitmix64((index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt);
    ((h >> 40) as u32 as f32) / 16_777_216.0
}

/// Wrap `v` into `[center - half, center + half)` by adding or removing whole
/// periods of `2 * half`.
///
/// Any non-finite input, or a non-positive `half`, returns `center` (or 0.0
/// when `center` itself is non-finite) instead of producing a NaN. Purity
/// means the wrap can be unit-tested without an App.
pub fn wrap_axis(v: f32, center: f32, half: f32) -> f32 {
    if !center.is_finite() {
        return 0.0;
    }
    if !v.is_finite() || !half.is_finite() || half <= 0.0 {
        return center;
    }
    center + (v - center + half).rem_euclid(2.0 * half) - half
}

/// Fixed base position of mote `index` inside `[-MOTE_BOX_HALF, +MOTE_BOX_HALF)`,
/// in camera-relative space. Derived from the index with a SplitMix64 hash per
/// axis, so the cloud layout is deterministic, finite, spread over the box and
/// completely distinct from frame to frame only through drift, not randomness.
pub fn mote_offset(index: usize) -> Vec3 {
    Vec3::new(
        (hash_unit(index, 0x51_00) * 2.0 - 1.0) * MOTE_BOX_HALF.x,
        (hash_unit(index, 0x52_00) * 2.0 - 1.0) * MOTE_BOX_HALF.y,
        (hash_unit(index, 0x53_00) * 2.0 - 1.0) * MOTE_BOX_HALF.z,
    )
}

/// Deterministic per-mote linear drift speed multiplier in
/// [`MOTE_DRIFT_SCALE_MIN`, `MOTE_DRIFT_SCALE_MAX`] (0.75..=1.25):
/// `s = hash_unit(index, 0x44_52_49_46)` interpolates linearly from the min
/// to the max, so some motes drift a little slower and some a little faster
/// than the shared [`MOTE_DRIFT_MPS`] baseline while every mote still moves
/// forward along the same direction. Always finite and positive, bounded
/// 0.75..=1.25, deterministic in `index`. Pure.
pub fn mote_drift_scale(index: usize) -> f32 {
    let s = hash_unit(index, 0x44_52_49_46);
    MOTE_DRIFT_SCALE_MIN + (MOTE_DRIFT_SCALE_MAX - MOTE_DRIFT_SCALE_MIN) * s
}

/// Gentle per-mote Lissajous sway offset (metres) at time `t` (seconds):
/// zero for non-finite `t`; otherwise `rate = t * MOTE_SWAY_RATE_RAD_PER_S`
/// and per-axis phases from `hash_unit(index, salt) * TAU` (X/Y/Z salts,
/// e.g. 0x55_00 / 0x56_00 / 0x57_00), returning
/// `Vec3::new((rate + px).sin(), (rate * 0.8 + py).sin() * MOTE_SWAY_Y_SCALE, (rate * 1.1 + pz).cos()) * MOTE_SWAY_AMP_M`.
/// Bounded `|x|, |z| <= MOTE_SWAY_AMP_M` and
/// `|y| <= MOTE_SWAY_AMP_M * MOTE_SWAY_Y_SCALE`, finite, deterministic and
/// distinct per index. Pure.
pub fn mote_sway(index: usize, t: f32) -> Vec3 {
    if !t.is_finite() {
        return Vec3::ZERO;
    }
    let rate = t * MOTE_SWAY_RATE_RAD_PER_S;
    let px = hash_unit(index, 0x55_00) * std::f32::consts::TAU;
    let py = hash_unit(index, 0x56_00) * std::f32::consts::TAU;
    let pz = hash_unit(index, 0x57_00) * std::f32::consts::TAU;
    Vec3::new(
        (rate + px).sin(),
        (rate * 0.8 + py).sin() * MOTE_SWAY_Y_SCALE,
        (rate * 1.1 + pz).cos(),
    ) * MOTE_SWAY_AMP_M
}

/// Deterministic per-mote sway tempo multiplier in
/// [`MOTE_SWAY_RATE_SCALE_MIN`, `MOTE_SWAY_RATE_SCALE_MAX`] (0.75..=1.3):
/// `s = hash_unit(index, 0x53_57_41_59)` interpolates linearly from the min
/// to the max, so neighbouring motes sway at staggered rates instead of one
/// shared tempo. Always finite and bounded 0.75..=1.3, deterministic and
/// distinct per index. Pure.
pub fn mote_sway_rate_scale(index: usize) -> f32 {
    let s = hash_unit(index, 0x53_57_41_59);
    MOTE_SWAY_RATE_SCALE_MIN + (MOTE_SWAY_RATE_SCALE_MAX - MOTE_SWAY_RATE_SCALE_MIN) * s
}

/// Per-mote tempo-aware sway offset (metres) at time `t` (seconds): zero for
/// non-finite `t`; otherwise identical to [`mote_sway`] but oscillating at
/// `rate = t * MOTE_SWAY_RATE_RAD_PER_S * mote_sway_rate_scale(index)` with
/// the same per-axis phases (`hash_unit(index, 0x55_00 / 0x56_00 / 0x57_00) *
/// TAU`) and axis factors, returning
/// `Vec3::new((rate + px).sin(), (rate * 0.8 + py).sin() * MOTE_SWAY_Y_SCALE, (rate * 1.1 + pz).cos()) * MOTE_SWAY_AMP_M`.
/// Equivalently `mote_sway_tempo(index, t) == mote_sway(index, t *
/// mote_sway_rate_scale(index))`. Bounded `|x|, |z| <= MOTE_SWAY_AMP_M` and
/// `|y| <= MOTE_SWAY_AMP_M * MOTE_SWAY_Y_SCALE`, finite, deterministic and
/// pure. The X harmonic repeats with the per-mote period
/// `TAU / (MOTE_SWAY_RATE_RAD_PER_S * scale)`; because the Y and Z harmonics
/// run at 0.8x and 1.1x that rate (4/5 and 11/10), the full vector repeats
/// every ten X periods. The live runtime uses the smoothstep-eased
/// [`mote_sway_tempo_eased`] instead (zero slope at each harmonic's extremes,
/// faster sweeps through the middle); the raw [`mote_sway_tempo`] stays
/// unchanged for compatibility and tests.
pub fn mote_sway_tempo(index: usize, t: f32) -> Vec3 {
    if !t.is_finite() {
        return Vec3::ZERO;
    }
    let rate = t * MOTE_SWAY_RATE_RAD_PER_S * mote_sway_rate_scale(index);
    let px = hash_unit(index, 0x55_00) * std::f32::consts::TAU;
    let py = hash_unit(index, 0x56_00) * std::f32::consts::TAU;
    let pz = hash_unit(index, 0x57_00) * std::f32::consts::TAU;
    Vec3::new(
        (rate + px).sin(),
        (rate * 0.8 + py).sin() * MOTE_SWAY_Y_SCALE,
        (rate * 1.1 + pz).cos(),
    ) * MOTE_SWAY_AMP_M
}

/// Smoothstep-eased per-mote tempo sway offset (metres) at time `t` (seconds),
/// used by the live runtime through [`mote_position_tempo_eased`]. Zero for
/// non-finite `t`; otherwise uses the same rate
/// `t * MOTE_SWAY_RATE_RAD_PER_S * mote_sway_rate_scale(index)` and the same
/// per-axis phases and axis factors as [`mote_sway_tempo`], but maps each raw
/// harmonic value `r` (the X/Y sines and the Z cosine) through
/// `w = (0.5 + 0.5 * r).clamp(0.0, 1.0)`, `e = smoothstep01(w)`, `s = 2.0 * e -
/// 1.0`, returning `Vec3::new(s_x, s_y * MOTE_SWAY_Y_SCALE, s_z) *
/// MOTE_SWAY_AMP_M`. The cubic smoothstep gives each harmonic zero slope at
/// its peaks and troughs (motes linger there) while sweeping faster through
/// the middle; the eased values still match [`mote_sway_tempo`] at every raw
/// extreme (`r = +/-1` maps to `s = +/-1`) and zero crossing (`r = 0` maps to
/// `s = 0`). Bounded `|x|, |z| <= MOTE_SWAY_AMP_M` and
/// `|y| <= MOTE_SWAY_AMP_M * MOTE_SWAY_Y_SCALE`, periodic per per-mote sway
/// rate, finite, deterministic and pure. The legacy raw [`mote_sway_tempo`]
/// stays unchanged for compatibility and tests.
pub fn mote_sway_tempo_eased(index: usize, t: f32) -> Vec3 {
    if !t.is_finite() {
        return Vec3::ZERO;
    }
    let rate = t * MOTE_SWAY_RATE_RAD_PER_S * mote_sway_rate_scale(index);
    let px = hash_unit(index, 0x55_00) * std::f32::consts::TAU;
    let py = hash_unit(index, 0x56_00) * std::f32::consts::TAU;
    let pz = hash_unit(index, 0x57_00) * std::f32::consts::TAU;
    Vec3::new(
        eased_harmonic((rate + px).sin()),
        eased_harmonic((rate * 0.8 + py).sin()) * MOTE_SWAY_Y_SCALE,
        eased_harmonic((rate * 1.1 + pz).cos()),
    ) * MOTE_SWAY_AMP_M
}

/// Shared wind-gust offset (metres) at time `t` (seconds), identical for
/// every mote: zero for non-finite `t`; otherwise with `p = t *
/// MOTE_GUST_RAD_PER_S`, returns `Vec3::new(p.sin(), (p * 2.0 + 0.7).sin() *
/// MOTE_GUST_Y_FACTOR, (p * 3.0 + 1.9).sin() * MOTE_GUST_Z_FACTOR) *
/// MOTE_GUST_AMP_M`. Bounded `|x| <= MOTE_GUST_AMP_M`, `|y| <=
/// MOTE_GUST_AMP_M * MOTE_GUST_Y_FACTOR`, and
/// `|z| <= MOTE_GUST_AMP_M * MOTE_GUST_Z_FACTOR`, periodic with period
/// `TAU / MOTE_GUST_RAD_PER_S`, finite and deterministic. Pure. The live
/// runtime uses the smoothstep-eased [`mote_gust_eased`] instead; the raw
/// [`mote_gust`] stays unchanged for compatibility and tests.
pub fn mote_gust(t: f32) -> Vec3 {
    if !t.is_finite() {
        return Vec3::ZERO;
    }
    let p = t * MOTE_GUST_RAD_PER_S;
    Vec3::new(
        p.sin(),
        (p * 2.0 + 0.7).sin() * MOTE_GUST_Y_FACTOR,
        (p * 3.0 + 1.9).sin() * MOTE_GUST_Z_FACTOR,
    ) * MOTE_GUST_AMP_M
}

/// Smoothstep-eased shared wind-gust offset (metres) at time `t` (seconds),
/// identical for every mote and used by the live runtime through
/// [`mote_position_tempo_eased`]. Zero for non-finite `t`; otherwise with `p =
/// t * MOTE_GUST_RAD_PER_S` applies the same harmonic easing as
/// [`mote_sway_tempo_eased`] (raw `r` maps through `w = (0.5 + 0.5 * r)`,
/// cubic `smoothstep01(w)` and `s = 2.0 * e - 1.0`) to each of `p.sin()`,
/// `(p * 2.0 + 0.7).sin()` and `(p * 3.0 + 1.9).sin()`, then returns
/// `Vec3::new(s_x, s_y * MOTE_GUST_Y_FACTOR, s_z * MOTE_GUST_Z_FACTOR) *
/// MOTE_GUST_AMP_M`. The gust therefore eases with zero slope into and out of
/// each harmonic's peaks and troughs and sweeps faster through the middle
/// while matching [`mote_gust`] at every peak, trough and zero crossing.
/// Bounded `|x| <= MOTE_GUST_AMP_M`, `|y| <= MOTE_GUST_AMP_M *
/// MOTE_GUST_Y_FACTOR`, `|z| <= MOTE_GUST_AMP_M * MOTE_GUST_Z_FACTOR`,
/// periodic with period `TAU / MOTE_GUST_RAD_PER_S`, finite, deterministic and
/// pure. The legacy raw [`mote_gust`] stays unchanged for compatibility and
/// tests.
pub fn mote_gust_eased(t: f32) -> Vec3 {
    if !t.is_finite() {
        return Vec3::ZERO;
    }
    let p = t * MOTE_GUST_RAD_PER_S;
    Vec3::new(
        eased_harmonic(p.sin()),
        eased_harmonic((p * 2.0 + 0.7).sin()) * MOTE_GUST_Y_FACTOR,
        eased_harmonic((p * 3.0 + 1.9).sin()) * MOTE_GUST_Z_FACTOR,
    ) * MOTE_GUST_AMP_M
}

/// Smoothstep on `[0, 1]` (clamped input), used for the distance fade.
fn smoothstep01(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Cubic-smoothstep easing of a raw harmonic value `r` (nominally in
/// `-1..=1`): normalizes `w = (0.5 + 0.5 * r).clamp(0.0, 1.0)`, applies
/// [`smoothstep01`] to get `e`, and maps back to `s = 2.0 * e - 1.0`. Shared
/// by [`mote_sway_tempo_eased`] and [`mote_gust_eased`] so every eased motion
/// harmonic has zero slope at its extremes and matches the raw value at
/// `-1`, `0` and `+1`.
fn eased_harmonic(r: f32) -> f32 {
    let w = (0.5 + 0.5 * r).clamp(0.0, 1.0);
    2.0 * smoothstep01(w) - 1.0
}

/// Opacity of a mote `dist` metres from the camera: 1.0 at or inside
/// [`MOTE_FADE_NEAR_M`], 0.0 at or beyond [`MOTE_FADE_FAR_M`] (and for any
/// non-finite distance), smoothstepped in between so the fade has no visible
/// start or end step. The fade hides the wrap teleport at the box edges.
pub fn mote_alpha(dist: f32) -> f32 {
    if !dist.is_finite() || dist >= MOTE_FADE_FAR_M {
        return 0.0;
    }
    if dist <= MOTE_FADE_NEAR_M {
        return 1.0;
    }
    let t = (dist - MOTE_FADE_NEAR_M) / (MOTE_FADE_FAR_M - MOTE_FADE_NEAR_M);
    1.0 - smoothstep01(t)
}

/// Deterministic per-mote colour temperature in `[MOTE_COOL_RGB,
/// MOTE_WARM_RGB]`: `s = hash_unit(index, 0xC0_1D_7A_11)` interpolates each
/// channel linearly from cool (`s = 0`, pale blue-white) to warm (`s = 1`,
/// sunlit gold). Fixed per index, always finite, every channel bounded by the
/// two endpoint colours, and pure in `index`. The warm endpoint dominates the
/// cloud's overall warmth while a spread of cooler motes adds depth.
pub fn mote_color(index: usize) -> [f32; 3] {
    const MOTE_TINT_SALT: u64 = 0xC0_1D_7A_11;
    let s = hash_unit(index, MOTE_TINT_SALT);
    [
        MOTE_COOL_RGB[0] + (MOTE_WARM_RGB[0] - MOTE_COOL_RGB[0]) * s,
        MOTE_COOL_RGB[1] + (MOTE_WARM_RGB[1] - MOTE_COOL_RGB[1]) * s,
        MOTE_COOL_RGB[2] + (MOTE_WARM_RGB[2] - MOTE_COOL_RGB[2]) * s,
    ]
}

/// Deterministic per-mote twinkle factor in `[MOTE_TWINKLE_MIN, 1.0]` at time
/// `t` (seconds): `MOTE_TWINKLE_MIN + (1 - MOTE_TWINKLE_MIN) * (0.5 + 0.5 *
/// sin(t * MOTE_TWINKLE_RATE + phase))`, where `phase = hash_unit(index,
/// 0x54_00) * TAU` so neighbouring motes shimmer out of phase. Non-finite
/// `t` returns 1.0 (no shimmer; full base alpha).
#[allow(dead_code)] // legacy base-tempo API kept for compatibility and tests
pub fn mote_twinkle(index: usize, t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let phase = hash_unit(index, 0x54_00) * std::f32::consts::TAU;
    let s = 0.5 + 0.5 * (t * MOTE_TWINKLE_RATE + phase).sin();
    MOTE_TWINKLE_MIN + (1.0 - MOTE_TWINKLE_MIN) * s
}

/// Per-mote cube-edge scale at time `t`: maps the alpha twinkle
/// [`mote_twinkle`]`(index, t)` linearly from its trough
/// (`MOTE_TWINKLE_MIN`) to its crest (1.0) onto
/// [`MOTE_SIZE_TWINKLE_MIN`, 1.0], so dimmer motes are also slightly
/// smaller cubes (80% edge at trough, 100% at crest) in step with their
/// brightness. Non-finite `t` returns 1.0 (rest size, matching
/// `mote_twinkle`). Always finite, in
/// `[MOTE_SIZE_TWINKLE_MIN, 1.0]`, deterministic. Pure.
#[allow(dead_code)] // legacy base-tempo API kept for compatibility and tests
pub fn mote_size_scale(index: usize, t: f32) -> f32 {
    let w = mote_twinkle(index, t);
    let span = 1.0 - MOTE_TWINKLE_MIN;
    if span <= 0.0 {
        return 1.0;
    }
    let s = ((w - MOTE_TWINKLE_MIN) / span).clamp(0.0, 1.0);
    MOTE_SIZE_TWINKLE_MIN + (1.0 - MOTE_SIZE_TWINKLE_MIN) * s
}

/// Per-mote colour at time `t` (seconds): the fixed [`mote_color`]`(index)`
/// base tint with a gentle warm/cool breath tied to the same twinkle phase
/// as [`mote_twinkle`]. Non-finite `t` returns the base tint exactly.
/// Otherwise `s = ((mote_twinkle(index, t) - MOTE_TWINKLE_MIN) / (1.0 -
/// MOTE_TWINKLE_MIN)).clamp(0.0, 1.0)` (0 at twinkle trough, 1 at crest)
/// and each channel is `base + (cool - base) * MOTE_TINT_COOL_PULL * (1 - s) +
/// (warm - base) * MOTE_TINT_WARM_PULL * s`: dimmer motes drift toward pale
/// blue-white while brighter motes warm toward sunlit gold, keeping the
/// per-index base variation. Always finite, every channel in 0.0..=1.0. Pure
/// and deterministic.
#[allow(dead_code)] // legacy base-tempo API kept for compatibility and tests
pub fn mote_tint_at(index: usize, t: f32) -> [f32; 3] {
    let base = mote_color(index);
    if !t.is_finite() {
        return base;
    }
    let span = 1.0 - MOTE_TWINKLE_MIN;
    if span <= 0.0 {
        return base;
    }
    let w = mote_twinkle(index, t);
    let s = ((w - MOTE_TWINKLE_MIN) / span).clamp(0.0, 1.0);
    let cool_k = MOTE_TINT_COOL_PULL * (1.0 - s);
    let warm_k = MOTE_TINT_WARM_PULL * s;
    [
        base[0] + (MOTE_COOL_RGB[0] - base[0]) * cool_k + (MOTE_WARM_RGB[0] - base[0]) * warm_k,
        base[1] + (MOTE_COOL_RGB[1] - base[1]) * cool_k + (MOTE_WARM_RGB[1] - base[1]) * warm_k,
        base[2] + (MOTE_COOL_RGB[2] - base[2]) * cool_k + (MOTE_WARM_RGB[2] - base[2]) * warm_k,
    ]
}

/// Deterministic per-mote twinkle tempo multiplier in
/// `[MOTE_TWINKLE_RATE_SCALE_MIN, MOTE_TWINKLE_RATE_SCALE_MAX]`
/// (0.75..=1.3): `MIN + (MAX - MIN) * hash_unit(index, MOTE_TWINKLE_RATE_SALT)`,
/// so neighbouring motes shimmer at slightly different tempos as well as
/// phases. Always finite and bounded, deterministic. Pure.
pub fn mote_twinkle_rate_scale(index: usize) -> f32 {
    let s = hash_unit(index, MOTE_TWINKLE_RATE_SALT);
    MOTE_TWINKLE_RATE_SCALE_MIN + (MOTE_TWINKLE_RATE_SCALE_MAX - MOTE_TWINKLE_RATE_SCALE_MIN) * s
}

/// Per-mote tempo-aware twinkle factor in `[MOTE_TWINKLE_MIN, 1.0]` at time
/// `t` (seconds), identical in shape to [`mote_twinkle`] but oscillating at
/// `MOTE_TWINKLE_RATE * mote_twinkle_rate_scale(index)` (~1.275..=2.21 rad/s)
/// with the same per-index phase `hash_unit(index, 0x54_00) * TAU`. Non-finite
/// `t` returns 1.0 (no shimmer; full base alpha). Periodic with per-mote
/// period `TAU / (MOTE_TWINKLE_RATE * scale)`, finite and deterministic. Pure.
#[allow(dead_code)] // legacy raw tempo helpers kept for compatibility and tests
pub fn mote_twinkle_tempo(index: usize, t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let phase = hash_unit(index, 0x54_00) * std::f32::consts::TAU;
    let rate = MOTE_TWINKLE_RATE * mote_twinkle_rate_scale(index);
    let s = 0.5 + 0.5 * (t * rate + phase).sin();
    MOTE_TWINKLE_MIN + (1.0 - MOTE_TWINKLE_MIN) * s
}

/// Per-mote tempo-aware cube-edge scale at time `t`: maps
/// [`mote_twinkle_tempo`]`(index, t)` from its trough (`MOTE_TWINKLE_MIN`) to
/// its crest (1.0) linearly onto `[MOTE_SIZE_TWINKLE_MIN, 1.0]`, mirroring
/// [`mote_size_scale`] but in step with the per-mote tempo twinkle so dimmer
/// motes shrink and brighten at their own pace. Non-finite `t` returns 1.0.
/// Always finite, in `[MOTE_SIZE_TWINKLE_MIN, 1.0]`, deterministic. Pure.
#[allow(dead_code)] // legacy raw tempo helpers kept for compatibility and tests
pub fn mote_size_scale_tempo(index: usize, t: f32) -> f32 {
    let w = mote_twinkle_tempo(index, t);
    let span = 1.0 - MOTE_TWINKLE_MIN;
    if span <= 0.0 {
        return 1.0;
    }
    let s = ((w - MOTE_TWINKLE_MIN) / span).clamp(0.0, 1.0);
    MOTE_SIZE_TWINKLE_MIN + (1.0 - MOTE_SIZE_TWINKLE_MIN) * s
}

/// Per-mote tempo-aware colour at time `t`: the fixed [`mote_color`]`(index)`
/// base tint with the same gentle warm/cool breath as [`mote_tint_at`] but
/// driven by [`mote_twinkle_tempo`]`(index, t)` so tint stays in step with
/// the mote's own twinkle tempo. Non-finite `t` returns the base tint
/// exactly. Always finite, every channel in 0.0..=1.0. Pure and
/// deterministic.
#[allow(dead_code)] // legacy raw tempo helpers kept for compatibility and tests
pub fn mote_tint_tempo(index: usize, t: f32) -> [f32; 3] {
    let base = mote_color(index);
    if !t.is_finite() {
        return base;
    }
    let span = 1.0 - MOTE_TWINKLE_MIN;
    if span <= 0.0 {
        return base;
    }
    let w = mote_twinkle_tempo(index, t);
    let s = ((w - MOTE_TWINKLE_MIN) / span).clamp(0.0, 1.0);
    let cool_k = MOTE_TINT_COOL_PULL * (1.0 - s);
    let warm_k = MOTE_TINT_WARM_PULL * s;
    [
        base[0] + (MOTE_COOL_RGB[0] - base[0]) * cool_k + (MOTE_WARM_RGB[0] - base[0]) * warm_k,
        base[1] + (MOTE_COOL_RGB[1] - base[1]) * cool_k + (MOTE_WARM_RGB[1] - base[1]) * warm_k,
        base[2] + (MOTE_COOL_RGB[2] - base[2]) * cool_k + (MOTE_WARM_RGB[2] - base[2]) * warm_k,
    ]
}

/// Raw normalized twinkle phase in `[0, 1]` for mote `index` at finite time
/// `t`: `0.5 + 0.5 * sin(t * rate + phase)` clamped to `[0, 1]`, where
/// `phase = hash_unit(index, 0x54_00) * TAU` and
/// `rate = MOTE_TWINKLE_RATE * mote_twinkle_rate_scale(index)`. Shared by the
/// smoothstep-eased tempo helpers so their eased curves stay in lockstep with
/// the legacy raw tempo helpers.
fn mote_twinkle_phase_tempo(index: usize, t: f32) -> f32 {
    let phase = hash_unit(index, 0x54_00) * std::f32::consts::TAU;
    let rate = MOTE_TWINKLE_RATE * mote_twinkle_rate_scale(index);
    (0.5 + 0.5 * (t * rate + phase).sin()).clamp(0.0, 1.0)
}

/// Smoothstep-eased per-mote tempo twinkle factor in
/// `[MOTE_TWINKLE_MIN, 1.0]` at time `t` (seconds), used by the live runtime.
/// Identical to [`mote_twinkle_tempo`] except the raw normalized sine phase
/// `s = 0.5 + 0.5 * sin(t * rate + phase)` is passed through the cubic
/// smoothstep `e = s * s * (3.0 - 2.0 * s)` before mapping onto
/// `MOTE_TWINKLE_MIN + (1.0 - MOTE_TWINKLE_MIN) * e`. That keeps the crest
/// and trough values unchanged while flattening the curve to zero slope at
/// both turning points and quickening the upper shoulder, so motes linger
/// softly at their dimmest and brightest breaths instead of snapping through
/// them. Non-finite `t` returns 1.0 (rest full alpha, matching
/// [`mote_twinkle_tempo`]). Periodic with per-mote period `TAU / rate`,
/// bounded, finite, deterministic. Pure. The legacy
/// [`mote_twinkle_tempo`] stays unchanged for compatibility and tests.
pub fn mote_twinkle_tempo_eased(index: usize, t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let e = smoothstep01(mote_twinkle_phase_tempo(index, t));
    MOTE_TWINKLE_MIN + (1.0 - MOTE_TWINKLE_MIN) * e
}

/// Smoothstep-eased per-mote tempo cube-edge scale at time `t`, used by the
/// live runtime: maps the eased normalized phase
/// `e = smoothstep(s)` of [`mote_twinkle_tempo_eased`] linearly from
/// [`MOTE_TWINKLE_MIN`] to 1.0 onto `[MOTE_SIZE_TWINKLE_MIN, 1.0]`.
/// Non-finite `t` returns 1.0 (rest full size, matching
/// [`mote_size_scale_tempo`]). Agrees with [`mote_size_scale_tempo`] at the
/// crest (1.0), trough (`MOTE_SIZE_TWINKLE_MIN`) and midpoint crossings (0.9)
/// but eases into and out of both extremes with zero slope. Always finite,
/// bounded in `[MOTE_SIZE_TWINKLE_MIN, 1.0]`, deterministic. Pure. The legacy
/// [`mote_size_scale_tempo`] stays unchanged for compatibility and tests.
pub fn mote_size_scale_tempo_eased(index: usize, t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let e = smoothstep01(mote_twinkle_phase_tempo(index, t));
    MOTE_SIZE_TWINKLE_MIN + (1.0 - MOTE_SIZE_TWINKLE_MIN) * e
}

/// Smoothstep-eased per-mote tempo colour at time `t`, used by the live
/// runtime: the fixed [`mote_color`]`(index)` base tint with the same
/// warm/cool breath as [`mote_tint_tempo`], but driven by the eased normalized
/// phase `e = smoothstep(s)` so the tint settles gently at the twinkle crest
/// and trough. Non-finite `t` returns the base tint exactly. Channels are
/// `base + (cool - base) * MOTE_TINT_COOL_PULL * (1 - e) + (warm - base) *
/// MOTE_TINT_WARM_PULL * e`, each always finite in `0.0..=1.0`. Pure and
/// deterministic. Agrees with [`mote_tint_tempo`] at crests, troughs and
/// crossings; the legacy [`mote_tint_tempo`] stays unchanged for compatibility
/// and tests.
pub fn mote_tint_tempo_eased(index: usize, t: f32) -> [f32; 3] {
    let base = mote_color(index);
    if !t.is_finite() {
        return base;
    }
    let e = smoothstep01(mote_twinkle_phase_tempo(index, t));
    let cool_k = MOTE_TINT_COOL_PULL * (1.0 - e);
    let warm_k = MOTE_TINT_WARM_PULL * e;
    [
        base[0] + (MOTE_COOL_RGB[0] - base[0]) * cool_k + (MOTE_WARM_RGB[0] - base[0]) * warm_k,
        base[1] + (MOTE_COOL_RGB[1] - base[1]) * cool_k + (MOTE_WARM_RGB[1] - base[1]) * warm_k,
        base[2] + (MOTE_COOL_RGB[2] - base[2]) * cool_k + (MOTE_WARM_RGB[2] - base[2]) * warm_k,
    ]
}

/// Shared wrapping/fade math for [`mote_position_with_drift`] and
/// [`mote_position_tempo`]: sums the fixed offset, the drift term scaled by
/// `drift_scale`, the supplied `sway` offset and the shared raw [`mote_gust`],
/// then wraps each axis into the camera-centred box and fades by distance.
/// Legacy raw motion path kept unchanged for compatibility and tests; the
/// live runtime uses [`mote_position_with_sway_eased`].
#[allow(dead_code)] // legacy raw mote motion helper kept for compatibility and tests
fn mote_position_with_sway(
    index: usize,
    camera: Vec3,
    t: f32,
    drift_scale: f32,
    sway: Vec3,
) -> (Vec3, f32) {
    let camera = if camera.is_finite() {
        camera
    } else {
        Vec3::ZERO
    };
    let t = if t.is_finite() { t.max(0.0) } else { 0.0 };
    let raw = mote_offset(index) + MOTE_DRIFT_MPS * (t * drift_scale) + sway + mote_gust(t);
    let pos = Vec3::new(
        wrap_axis(raw.x, camera.x, MOTE_BOX_HALF.x),
        wrap_axis(raw.y, camera.y, MOTE_BOX_HALF.y),
        wrap_axis(raw.z, camera.z, MOTE_BOX_HALF.z),
    );
    let dist = (pos - camera).length();
    (pos, mote_alpha(dist))
}

/// Eased counterpart to [`mote_position_with_sway`]: identical offset, drift,
/// wrap and fade math, but layers the smoothstep-eased [`mote_gust_eased`]
/// instead of the raw [`mote_gust`]. The supplied `sway` is expected to be
/// already eased by the caller (see [`mote_position_tempo_eased`]).
fn mote_position_with_sway_eased(
    index: usize,
    camera: Vec3,
    t: f32,
    drift_scale: f32,
    sway: Vec3,
) -> (Vec3, f32) {
    let camera = if camera.is_finite() {
        camera
    } else {
        Vec3::ZERO
    };
    let t = if t.is_finite() { t.max(0.0) } else { 0.0 };
    let raw = mote_offset(index) + MOTE_DRIFT_MPS * (t * drift_scale) + sway + mote_gust_eased(t);
    let pos = Vec3::new(
        wrap_axis(raw.x, camera.x, MOTE_BOX_HALF.x),
        wrap_axis(raw.y, camera.y, MOTE_BOX_HALF.y),
        wrap_axis(raw.z, camera.z, MOTE_BOX_HALF.z),
    );
    let dist = (pos - camera).length();
    (pos, mote_alpha(dist))
}

/// Shared position/opacity math for [`mote_position`] and
/// [`mote_position_at`]: drift term scaled by `drift_scale` and the baseline
/// constant-tempo [`mote_sway`].
fn mote_position_with_drift(index: usize, camera: Vec3, t: f32, drift_scale: f32) -> (Vec3, f32) {
    let t_s = if t.is_finite() { t.max(0.0) } else { 0.0 };
    mote_position_with_sway(index, camera, t, drift_scale, mote_sway(index, t_s))
}

/// World position and opacity of mote `index` at time `t` (seconds) for a
/// camera at `camera`: the constant-drift baseline used by compatibility
/// callers and tests (the live path uses [`mote_position_tempo_eased`]).
///
/// The mote drifts from its fixed offset along [`MOTE_DRIFT_MPS`], layers the
/// gentle per-mote [`mote_sway`] offset and the shared [`mote_gust`] offset on
/// top of that linear drift, then each axis is wrapped into the camera-centred
/// box with [`wrap_axis`], so the pool
/// always surrounds the camera no matter how far it travels. Non-finite `t`
/// is treated as 0.0 (drift start) and a non-finite `camera` as
/// `Vec3::ZERO`, so the result is always finite. Deterministic in
/// `(index, camera, t)`.
#[allow(dead_code)] // constant-drift API kept for compatibility and tests; the live path uses mote_position_tempo
pub fn mote_position(index: usize, camera: Vec3, t: f32) -> (Vec3, f32) {
    mote_position_with_drift(index, camera, t, 1.0)
}

/// Legacy per-mote world position and opacity at time `t` for a camera at
/// `camera`, identical to [`mote_position`] except the linear drift term is
/// scaled uniformly by [`mote_drift_scale`]`(index)` so each mote drifts at
/// its own deterministic pace while still wrapping around the camera-centred
/// box and fading before the wrap edges. Uses the constant-tempo
/// [`mote_sway`]; the live path uses [`mote_position_tempo_eased`]. Non-finite `t`
/// is treated as 0.0 and a non-finite `camera` as `Vec3::ZERO`; always finite
/// and deterministic in `(index, camera, t)`. Pure.
#[allow(dead_code)] // constant-sway live API kept for compatibility and tests; runtime uses mote_position_tempo
pub fn mote_position_at(index: usize, camera: Vec3, t: f32) -> (Vec3, f32) {
    mote_position_with_drift(index, camera, t, mote_drift_scale(index))
}

/// Live per-mote world position and opacity at time `t` for a camera at
/// `camera`, identical to [`mote_position_at`] except it layers the per-mote
/// tempo sway from [`mote_sway_tempo`]`(index, t)` instead of the
/// constant-tempo [`mote_sway`]: linear drift is scaled by
/// [`mote_drift_scale`]`(index)` and sway oscillates at
/// [`mote_sway_rate_scale`]`(index)` times
/// [`MOTE_SWAY_RATE_RAD_PER_S`], then the offset-plus-drift-plus-sway-plus-
/// gust sum is wrapped per axis into the camera-centred [`MOTE_BOX_HALF`] box
/// with [`wrap_axis`] and faded by [`mote_alpha`] of the distance from
/// `camera`. Non-finite `t` is treated as 0.0 and a non-finite `camera` as
/// `Vec3::ZERO`; always finite and deterministic in `(index, camera, t)`.
/// Pure. The live runtime uses the smoothstep-eased
/// [`mote_position_tempo_eased`] instead; this raw-phase helper stays
/// unchanged for compatibility and tests.
#[allow(dead_code)] // legacy raw mote motion helper kept for compatibility and tests
pub fn mote_position_tempo(index: usize, camera: Vec3, t: f32) -> (Vec3, f32) {
    let t_s = if t.is_finite() { t.max(0.0) } else { 0.0 };
    mote_position_with_sway(
        index,
        camera,
        t,
        mote_drift_scale(index),
        mote_sway_tempo(index, t_s),
    )
}

/// Live per-mote world position and opacity at time `t` for a camera at
/// `camera`, the smoothstep-eased counterpart to [`mote_position_tempo`]:
/// drift is scaled by [`mote_drift_scale`]`(index)` as before, sway comes
/// from the smoothstep-eased [`mote_sway_tempo_eased`]`(index, t)` and the
/// shared gust from [`mote_gust_eased`]`(t)`, so both motion harmonics ease
/// with zero slope into and out of their extremes and sweep faster through the
/// middle (matching the raw values at peaks, troughs and zero crossings). The
/// offset-plus-drift-plus-sway-plus-gust sum is wrapped per axis into the
/// camera-centred [`MOTE_BOX_HALF`] box with [`wrap_axis`] and faded by
/// [`mote_alpha`] of the distance from `camera`. Non-finite `t` is treated as
/// 0.0 and a non-finite `camera` as `Vec3::ZERO`; always finite and
/// deterministic in `(index, camera, t)`. Pure. The legacy raw
/// [`mote_position_tempo`] stays unchanged for compatibility and tests.
pub fn mote_position_tempo_eased(index: usize, camera: Vec3, t: f32) -> (Vec3, f32) {
    let t_s = if t.is_finite() { t.max(0.0) } else { 0.0 };
    mote_position_with_sway_eased(
        index,
        camera,
        t,
        mote_drift_scale(index),
        mote_sway_tempo_eased(index, t_s),
    )
}

/// Build the initial merged mote mesh: [`MOTE_COUNT`] axis-aligned cubes of
/// edge [`MOTE_SIZE_M`] centred at their [`mote_offset`], with upward normals
/// (the material is unlit, so they are inert) and RGBA vertex colours: RGB is
/// the mote's fixed base colour temperature from [`mote_color`] (warm gold to
/// pale cool, varying per mote) and alpha is [`mote_alpha`] of the offset's
/// distance from the camera origin. Deterministic: two calls produce identical
/// buffers.
///
/// The Update system overwrites every position (including the per-mote
/// twinkling cube size from [`mote_size_scale`]) and colour (the breathing
/// tint from [`mote_tint_at`]) each frame; this build only needs to be a valid
/// starting point of rest full-size ([`MOTE_SIZE_M`]) cubes with the fixed
/// base [`mote_color`] tint so the mesh exists (and is testable) before the
/// first live frame.
pub fn build_motes_mesh() -> Mesh {
    let half = MOTE_SIZE_M * 0.5;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(MOTE_COUNT * VERTS_PER_MOTE);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(MOTE_COUNT * VERTS_PER_MOTE);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(MOTE_COUNT * VERTS_PER_MOTE);
    let mut indices: Vec<u32> = Vec::with_capacity(MOTE_COUNT * INDICES_PER_MOTE);
    for index in 0..MOTE_COUNT {
        let centre = mote_offset(index);
        let alpha = mote_alpha(centre.length());
        let c = mote_color(index);
        for sign in CUBE_CORNER_SIGNS {
            positions.push((centre + Vec3::new(sign[0], sign[1], sign[2]) * half).to_array());
            normals.push([0.0, 1.0, 0.0]);
            colors.push([c[0], c[1], c[2], alpha]);
        }
        let base = (index * VERTS_PER_MOTE) as u32;
        indices.extend(CUBE_INDICES.iter().map(|v| base + v));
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

pub fn install(app: &mut App) {
    app.add_systems(Startup, spawn_motes)
        .add_systems(Update, update_motes);
}

/// Startup system: add the merged mote mesh and spawn one hidden entity for
/// it. Unlit, additive, double-sided (the cubes are only 2 cm and may be seen
/// from any angle) and out of the fog (motes are already faded by distance;
/// fog would push them towards the horizon colour and grey out the warm tint).
fn spawn_motes(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE, // vertex colours carry rgb + alpha fade
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    commands.spawn((
        AmbientMotes,
        Mesh3d(meshes.add(build_motes_mesh())),
        MeshMaterial3d(material),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
        Name::new("AmbientMotes"),
    ));
}

/// Update system: while a live match is running, rewrite the merged mesh's
/// world-space corner positions and per-vertex colours so the cloud drifts
/// with the camera. Each mote's RGB is its smoothstep-eased breathing colour
/// temperature from [`mote_tint_tempo_eased`] (the fixed [`mote_color`] base
/// tint pulled gently toward [`MOTE_COOL_RGB`] at the twinkle trough and
/// [`MOTE_WARM_RGB`] at the crest, precomputed once per frame), and its alpha
/// is the distance fade multiplied by its smoothstep-eased tempo-aware
/// per-mote twinkle ([`mote_twinkle_tempo_eased`]: 0.65..=1.0 opacity at
/// `MOTE_TWINKLE_RATE` scaled per index by [`mote_twinkle_rate_scale`] in
/// `[MOTE_TWINKLE_RATE_SCALE_MIN, MOTE_TWINKLE_RATE_SCALE_MAX]` (~1.275..=2.21
/// rad/s) with a fixed per-index phase, then passed through a cubic
/// smoothstep so the breath eases into and out of its crest and trough). In
/// step with that alpha and tint breath, each cube's half-edge is scaled by
/// [`mote_size_scale_tempo_eased`] (`MOTE_SIZE_TWINKLE_MIN`..=1.0), so a
/// dimmer mote is also a slightly smaller, cooler speck shimmering at its own
/// tempo. Each mote's centre comes from the smoothstep-eased
/// [`mote_position_tempo_eased`] (drift scaled by [`mote_drift_scale`] plus
/// the eased per-mote tempo sway [`mote_sway_tempo_eased`] and eased shared
/// gust [`mote_gust_eased`], wrapped and faded), so the sway and gust
/// harmonics ease with zero slope into and out of their extremes. The legacy
/// raw helpers [`mote_twinkle_tempo`], [`mote_size_scale_tempo`],
/// [`mote_tint_tempo`], [`mote_position_tempo`], [`mote_sway_tempo`] and
/// [`mote_gust`] remain unchanged for compatibility and tests. Hidden in the
/// lobby/countdown/match-over, before
/// the game resources exist, and before the world camera spawns.
///
/// `Option<Res<LocalPlayer>>` and an empty camera query are handled without
/// panicking so bare test Apps can install the module. Attribute shape
/// mismatches are skipped, never asserted: a rewritten mesh must not be able
/// to crash a running match.
fn update_motes(
    time: Res<Time>,
    local: Option<Res<LocalPlayer>>,
    mut meshes: ResMut<Assets<Mesh>>,
    cameras: Query<&Transform, With<WorldCamera>>,
    mut motes: Query<(&Mesh3d, &mut Visibility), With<AmbientMotes>>,
) {
    let live = local.as_deref().is_some_and(|l| l.lobby_state == 2);
    let camera = if live {
        cameras
            .iter()
            .next()
            .map(|t| t.translation)
            .filter(|t| t.is_finite())
    } else {
        None
    };
    let Some(camera) = camera else {
        for (_, mut vis) in &mut motes {
            *vis = Visibility::Hidden;
        }
        return;
    };

    let t = time.elapsed_secs();
    let mut centres = [Vec3::ZERO; MOTE_COUNT];
    let mut alphas = [0.0f32; MOTE_COUNT];
    let mut sizes = [1.0f32; MOTE_COUNT];
    for (index, ((centre, alpha), size)) in centres
        .iter_mut()
        .zip(alphas.iter_mut())
        .zip(sizes.iter_mut())
        .enumerate()
    {
        let (pos, a) = mote_position_tempo_eased(index, camera, t);
        *centre = pos;
        *alpha = a * mote_twinkle_tempo_eased(index, t);
        *size = mote_size_scale_tempo_eased(index, t);
    }

    let base_half = MOTE_SIZE_M * 0.5;
    let tints: [[f32; 3]; MOTE_COUNT] =
        std::array::from_fn(|index| mote_tint_tempo_eased(index, t));
    for (mesh3d, mut vis) in &mut motes {
        *vis = Visibility::Inherited;
        let Some(mut mesh) = meshes.get_mut(&mesh3d.0) else {
            continue;
        };
        if let Ok(VertexAttributeValues::Float32x3(positions)) =
            mesh.try_attribute_mut(Mesh::ATTRIBUTE_POSITION)
        {
            for (index, centre) in centres.iter().enumerate() {
                let half = base_half * sizes[index];
                let base = index * VERTS_PER_MOTE;
                for (corner, sign) in CUBE_CORNER_SIGNS.iter().enumerate() {
                    if let Some(slot) = positions.get_mut(base + corner) {
                        *slot = (*centre + Vec3::new(sign[0], sign[1], sign[2]) * half).to_array();
                    }
                }
            }
        }
        if let Ok(VertexAttributeValues::Float32x4(colors)) =
            mesh.try_attribute_mut(Mesh::ATTRIBUTE_COLOR)
        {
            for (index, alpha) in alphas.iter().enumerate() {
                let base = index * VERTS_PER_MOTE;
                for corner in 0..VERTS_PER_MOTE {
                    if let Some(slot) = colors.get_mut(base + corner) {
                        *slot = [tints[index][0], tints[index][1], tints[index][2], *alpha];
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, TAU};

    fn positions(mesh: &Mesh) -> &Vec<[f32; 3]> {
        match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(p)) => p,
            _ => panic!("mesh has no Float32x3 position attribute"),
        }
    }

    fn normals(mesh: &Mesh) -> &Vec<[f32; 3]> {
        match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(n)) => n,
            _ => panic!("mesh has no Float32x3 normal attribute"),
        }
    }

    fn colors(mesh: &Mesh) -> &Vec<[f32; 4]> {
        match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(c)) => c,
            _ => panic!("mesh has no Float32x4 colour attribute"),
        }
    }

    #[test]
    fn wrap_axis_wraps_into_the_centred_box() {
        // Centre 0, half 5: the box is [-5, 5).
        assert_eq!(wrap_axis(0.0, 0.0, 5.0), 0.0);
        assert_eq!(wrap_axis(3.0, 0.0, 5.0), 3.0);
        assert_eq!(wrap_axis(-4.999, 0.0, 5.0), -4.999);
        // One period past the upper edge lands one period below it.
        assert_eq!(wrap_axis(7.0, 0.0, 5.0), -3.0);
        assert_eq!(wrap_axis(-7.0, 0.0, 5.0), 3.0);
        // The upper edge itself wraps to the lower edge (half-open range).
        assert_eq!(wrap_axis(5.0, 0.0, 5.0), -5.0);

        // Centre 10, half 4: the box is [6, 14).
        assert_eq!(wrap_axis(10.0, 10.0, 4.0), 10.0);
        assert_eq!(wrap_axis(15.0, 10.0, 4.0), 7.0);
        // 5 is one metre below the lower edge 6, so it reappears one metre
        // below the upper edge 14, at 13 (same image as 5 + 2 * half).
        assert_eq!(wrap_axis(5.0, 10.0, 4.0), 13.0);

        // General invariant: in range, and a whole number of periods away.
        for centre in [-3.0, 0.0, 10.0] {
            let half = 4.0;
            for i in 0..97 {
                let v = centre - 13.0 + i as f32 * 0.37;
                let out = wrap_axis(v, centre, half);
                assert!(
                    out >= centre - half - 1e-4 && out < centre + half + 1e-4,
                    "wrap_axis({v}, {centre}, {half}) = {out} out of range"
                );
                let periods = (out - v) / (2.0 * half);
                assert!(
                    (periods - periods.round()).abs() < 1e-4,
                    "wrap_axis({v}) moved by {periods} periods"
                );
            }
        }

        // Periodicity: shifting by a whole period is a no-op.
        for i in 0..50 {
            let v = -9.0 + i as f32 * 0.41;
            assert!(
                (wrap_axis(v, 2.0, 3.0) - wrap_axis(v + 6.0, 2.0, 3.0)).abs() < 1e-4,
                "wrap_axis is not periodic at v = {v}"
            );
        }
    }

    #[test]
    fn wrap_axis_falls_back_to_centre_on_bad_input() {
        assert_eq!(wrap_axis(f32::NAN, 4.0, 2.0), 4.0);
        assert_eq!(wrap_axis(f32::INFINITY, 4.0, 2.0), 4.0);
        assert_eq!(wrap_axis(f32::NEG_INFINITY, 4.0, 2.0), 4.0);
        assert_eq!(wrap_axis(1.0, 4.0, f32::NAN), 4.0);
        assert_eq!(wrap_axis(1.0, 4.0, f32::INFINITY), 4.0);
        assert_eq!(wrap_axis(1.0, 4.0, 0.0), 4.0);
        assert_eq!(wrap_axis(1.0, 4.0, -2.0), 4.0);
        // Non-finite centres cannot be returned safely: fall back to 0.
        assert_eq!(wrap_axis(1.0, f32::NAN, 2.0), 0.0);
    }

    #[test]
    fn mote_offset_is_finite_in_bounds_and_deterministic() {
        for i in 0..MOTE_COUNT {
            let p = mote_offset(i);
            assert!(p.is_finite(), "mote {i} offset {p:?} not finite");
            assert!(p.x >= -MOTE_BOX_HALF.x && p.x < MOTE_BOX_HALF.x);
            assert!(p.y >= -MOTE_BOX_HALF.y && p.y < MOTE_BOX_HALF.y);
            assert!(p.z >= -MOTE_BOX_HALF.z && p.z < MOTE_BOX_HALF.z);
            assert_eq!(p, mote_offset(i), "mote {i} offset is not deterministic");
        }
        // The hash must actually spread the motes: at least half the cloud
        // sits at distinct offsets.
        let mut distinct: Vec<[i32; 3]> = (0..MOTE_COUNT)
            .map(|i| {
                let p = mote_offset(i) * 1000.0;
                [p.x as i32, p.y as i32, p.z as i32]
            })
            .collect();
        distinct.sort_unstable();
        distinct.dedup();
        assert!(
            distinct.len() >= MOTE_COUNT / 2,
            "only {} distinct offsets",
            distinct.len()
        );
    }

    #[test]
    fn mote_alpha_fades_smoothly_with_distance() {
        assert_eq!(mote_alpha(0.0), 1.0);
        assert_eq!(mote_alpha(MOTE_FADE_NEAR_M), 1.0);
        assert_eq!(mote_alpha(-2.0), 1.0);
        assert_eq!(mote_alpha(MOTE_FADE_FAR_M), 0.0);
        assert_eq!(mote_alpha(MOTE_FADE_FAR_M + 10.0), 0.0);
        assert_eq!(mote_alpha(f32::NAN), 0.0);
        assert_eq!(mote_alpha(f32::INFINITY), 0.0);

        let mid = (MOTE_FADE_NEAR_M + MOTE_FADE_FAR_M) * 0.5;
        assert!(
            (mote_alpha(mid) - 0.5).abs() < 1e-4,
            "midpoint alpha {} should be 0.5",
            mote_alpha(mid)
        );

        // Bounded and monotonic non-increasing across the whole fade.
        let mut prev = 1.0;
        for i in 0..=100 {
            let d = i as f32 * 0.1;
            let a = mote_alpha(d);
            assert!((0.0..=1.0).contains(&a), "alpha {a} out of range at {d}");
            assert!(a <= prev + 1e-6, "alpha rose at {d}: {prev} -> {a}");
            prev = a;
        }
    }

    #[test]
    fn mote_position_stays_in_box_and_transparent_before_wrapping() {
        let camera = Vec3::new(11.0, -2.5, 40.0);
        for t in [0.0f32, 1.0, 17.5, 600.0] {
            for i in 0..MOTE_COUNT {
                let (p, a) = mote_position(i, camera, t);
                assert!(p.is_finite(), "mote {i} at t={t} not finite: {p:?}");
                assert!((0.0..=1.0).contains(&a), "alpha {a} out of range");
                assert!(
                    (p.x - camera.x).abs() <= MOTE_BOX_HALF.x + 1e-3,
                    "x off box: {p:?}"
                );
                assert!(
                    (p.y - camera.y).abs() <= MOTE_BOX_HALF.y + 1e-3,
                    "y off box: {p:?}"
                );
                assert!(
                    (p.z - camera.z).abs() <= MOTE_BOX_HALF.z + 1e-3,
                    "z off box: {p:?}"
                );
                let expected = mote_alpha((p - camera).length());
                assert!(
                    (a - expected).abs() < 1e-5,
                    "alpha {a} != mote_alpha(distance) {expected}"
                );
                assert_eq!((p, a), mote_position(i, camera, t));
            }
        }
    }

    #[test]
    fn mote_position_survives_non_finite_inputs() {
        let (p, a) = mote_position(3, Vec3::NAN, f32::NAN);
        assert!(p.is_finite(), "position {p:?} not finite");
        assert!(a.is_finite() && (0.0..=1.0).contains(&a));
        // A non-finite camera is treated as the origin.
        let (p_nan, a_nan) = mote_position(3, Vec3::NAN, 0.0);
        let (p_zero, a_zero) = mote_position(3, Vec3::ZERO, 0.0);
        assert_eq!(p_nan, p_zero);
        assert_eq!(a_nan, a_zero);
        // A non-finite time is treated as 0 (drift start).
        let (p_inf, _) = mote_position(3, Vec3::ZERO, f32::INFINITY);
        assert_eq!(p_inf, p_zero);
    }

    #[test]
    fn mote_sway_is_bounded_guarded_and_per_index() {
        let amp = MOTE_SWAY_AMP_M;
        let y_scale = MOTE_SWAY_Y_SCALE;
        let rate = MOTE_SWAY_RATE_RAD_PER_S;
        assert!(amp.is_finite() && amp > 0.0 && amp < 0.3, "amp {amp}");
        assert!(y_scale > 0.0 && y_scale <= 1.0, "y_scale {y_scale}");
        assert!(rate.is_finite() && rate > 0.0 && rate < 2.0, "rate {rate}");

        let indices = [0usize, 1, 5, 17, MOTE_COUNT - 1];
        for i in indices {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    mote_sway(i, bad),
                    Vec3::ZERO,
                    "mote {i} sway at bad t={bad} should be zero"
                );
            }
        }

        let samples = [0.0f32, 0.4, 1.3, 7.7, 20.0];
        for i in indices {
            let mut max_len = 0.0f32;
            for t in samples {
                let s = mote_sway(i, t);
                assert!(s.is_finite(), "mote {i} sway at t={t} not finite: {s:?}");
                assert!(s.x.abs() <= amp + 1e-5, "mote {i} x {} at t={t}", s.x);
                assert!(s.z.abs() <= amp + 1e-5, "mote {i} z {} at t={t}", s.z);
                assert!(
                    s.y.abs() <= amp * y_scale + 1e-5,
                    "mote {i} y {} at t={t}",
                    s.y
                );
                assert_eq!(s, mote_sway(i, t), "mote {i} sway not deterministic");
                if i == 0 {
                    max_len = max_len.max(s.length());
                }
            }
            if i == 0 {
                assert!(
                    max_len > amp * 0.25,
                    "index 0 sway barely moves: max length {max_len}"
                );
            }
        }

        assert_ne!(
            mote_sway(0, 1.3),
            mote_sway(1, 1.3),
            "indices 0 and 1 share sway"
        );
        assert_ne!(
            mote_sway(0, 1.3),
            mote_sway(2, 1.3),
            "indices 0 and 2 share sway"
        );

        for n in 0..200 {
            let t = n as f32 * (12.0 / 199.0);
            let s = mote_sway(3, t);
            assert!(s.is_finite(), "sweep sway not finite at t={t}: {s:?}");
            assert!(s.x.abs() <= amp + 1e-5, "sweep x {} at t={t}", s.x);
            assert!(s.z.abs() <= amp + 1e-5, "sweep z {} at t={t}", s.z);
            assert!(
                s.y.abs() <= amp * y_scale + 1e-5,
                "sweep y {} at t={t}",
                s.y
            );
        }
    }

    #[test]
    fn mote_sway_layers_onto_drift_in_mote_position() {
        let t = 0.4f32;
        for i in 0..MOTE_COUNT {
            let raw = mote_offset(i) + MOTE_DRIFT_MPS * t + mote_sway(i, t) + mote_gust(t);
            let expected = Vec3::new(
                wrap_axis(raw.x, 0.0, MOTE_BOX_HALF.x),
                wrap_axis(raw.y, 0.0, MOTE_BOX_HALF.y),
                wrap_axis(raw.z, 0.0, MOTE_BOX_HALF.z),
            );
            let (p, a) = mote_position(i, Vec3::ZERO, t);
            assert!(
                (p - expected).length() < 1e-5,
                "mote {i} at t={t}: {p:?} != expected {expected:?}"
            );
            let expected_alpha = mote_alpha((p - Vec3::ZERO).length());
            assert!(
                (a - expected_alpha).abs() < 1e-5,
                "mote {i} alpha {a} != expected {expected_alpha}"
            );
        }

        let camera = Vec3::new(11.0, -2.5, 40.0);
        let t = 1.7f32;
        let mut any_sway_moved = false;
        for i in 0..MOTE_COUNT {
            let drift_raw = mote_offset(i) + MOTE_DRIFT_MPS * t;
            let drift_only = Vec3::new(
                wrap_axis(drift_raw.x, camera.x, MOTE_BOX_HALF.x),
                wrap_axis(drift_raw.y, camera.y, MOTE_BOX_HALF.y),
                wrap_axis(drift_raw.z, camera.z, MOTE_BOX_HALF.z),
            );
            let (p, a) = mote_position(i, camera, t);
            assert!(p.is_finite(), "mote {i} at t={t} not finite: {p:?}");
            assert!((0.0..=1.0).contains(&a), "alpha {a} out of range");
            assert!(
                (p.x - camera.x).abs() <= MOTE_BOX_HALF.x + 1e-3,
                "x off box: {p:?}"
            );
            assert!(
                (p.y - camera.y).abs() <= MOTE_BOX_HALF.y + 1e-3,
                "y off box: {p:?}"
            );
            assert!(
                (p.z - camera.z).abs() <= MOTE_BOX_HALF.z + 1e-3,
                "z off box: {p:?}"
            );
            let dist = (p - camera).length();
            assert!(
                (a - mote_alpha(dist)).abs() < 1e-5,
                "mote {i} alpha {a} != mote_alpha({dist})"
            );
            if (p - drift_only).length() > 1e-4 {
                any_sway_moved = true;
            }
        }
        assert!(any_sway_moved, "sway did not visibly move any mote");
    }

    #[test]
    fn mote_sway_tempo_scales_rate_per_mote_and_guards() {
        let lo = MOTE_SWAY_RATE_SCALE_MIN;
        let hi = MOTE_SWAY_RATE_SCALE_MAX;
        assert!((lo - 0.75).abs() < 1e-6, "tempo floor {lo} should be 0.75");
        assert!((hi - 1.3).abs() < 1e-6, "tempo ceiling {hi} should be 1.3");
        assert!(lo > 0.0 && lo < 1.0, "lo {lo}");
        assert!(hi > lo, "hi {hi} must exceed lo {lo}");

        let mut distinct: Vec<i32> = Vec::with_capacity(MOTE_COUNT);
        for index in 0..MOTE_COUNT {
            let scale = mote_sway_rate_scale(index);
            assert!(
                scale.is_finite(),
                "mote {index} tempo scale {scale} not finite"
            );
            assert!(
                (lo - 1e-6..=hi + 1e-6).contains(&scale),
                "mote {index} tempo scale {scale} outside [{lo}, {hi}]"
            );
            assert_eq!(
                scale.to_bits(),
                mote_sway_rate_scale(index).to_bits(),
                "mote {index} tempo scale not deterministic"
            );
            distinct.push((scale * 1000.0).round() as i32);
        }
        distinct.sort_unstable();
        distinct.dedup();
        assert!(
            distinct.len() >= 8,
            "only {} distinct sway tempo scales across the pool",
            distinct.len()
        );

        let amp = MOTE_SWAY_AMP_M;
        let y_scale = MOTE_SWAY_Y_SCALE;
        let rate = MOTE_SWAY_RATE_RAD_PER_S;
        for index in 0..8 {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    mote_sway_tempo(index, bad),
                    Vec3::ZERO,
                    "mote {index} tempo sway at bad t={bad} should be zero"
                );
            }
            let at_zero_tempo = mote_sway_tempo(index, 0.0);
            let at_zero_base = mote_sway(index, 0.0);
            assert!(
                (at_zero_tempo - at_zero_base).length() < 1e-6,
                "mote {index} tempo sway at t=0 {at_zero_tempo:?} != base {at_zero_base:?}"
            );
            let scale = mote_sway_rate_scale(index);
            for t in [0.7f32, 2.3, 9.1] {
                let sway = mote_sway_tempo(index, t);
                let expected = mote_sway(index, t * scale);
                let sway_arr = sway.to_array();
                let expected_arr = expected.to_array();
                for axis in 0..3 {
                    assert!(
                        (sway_arr[axis] - expected_arr[axis]).abs() < 1e-5,
                        "mote {index} tempo sway axis {axis} at t={t}: {} != {}",
                        sway_arr[axis],
                        expected_arr[axis]
                    );
                }
                assert!(
                    sway.is_finite(),
                    "mote {index} tempo sway at t={t} not finite"
                );
                assert!(
                    sway.x.abs() <= amp + 1e-5,
                    "mote {index} x {} at t={t}",
                    sway.x
                );
                assert!(
                    sway.z.abs() <= amp + 1e-5,
                    "mote {index} z {} at t={t}",
                    sway.z
                );
                assert!(
                    sway.y.abs() <= amp * y_scale + 1e-5,
                    "mote {index} y {} at t={t}",
                    sway.y
                );
                let again = mote_sway_tempo(index, t);
                assert_eq!(sway.x.to_bits(), again.x.to_bits());
                assert_eq!(sway.y.to_bits(), again.y.to_bits());
                assert_eq!(sway.z.to_bits(), again.z.to_bits());
            }
            let period = TAU / (rate * scale);
            let here = mote_sway_tempo(index, 0.7);
            let shifted_x = mote_sway_tempo(index, 0.7 + period);
            assert!(
                (here.x - shifted_x.x).abs() < 1e-4,
                "mote {index} tempo sway x not periodic: {} vs {}",
                here.x,
                shifted_x.x
            );
            // Y and Z harmonics run at 0.8x (4/5) and 1.1x (11/10) the X
            // rate, so the full vector returns after ten X periods.
            let shifted = mote_sway_tempo(index, 0.7 + 10.0 * period);
            let here_arr = here.to_array();
            let shifted_arr = shifted.to_array();
            for axis in 0..3 {
                assert!(
                    (here_arr[axis] - shifted_arr[axis]).abs() < 1e-4,
                    "mote {index} tempo sway axis {axis} not periodic: {} vs {}",
                    here_arr[axis],
                    shifted_arr[axis]
                );
            }
        }

        let any_off_uniform = (0..MOTE_COUNT)
            .any(|index| (mote_sway_tempo(index, 3.0) - mote_sway(index, 3.0)).length() > 1e-4);
        assert!(
            any_off_uniform,
            "tempo sway matches the uniform-rate baseline for every mote at t=3.0"
        );
    }

    #[test]
    fn mote_position_tempo_wraps_fades_and_matches_legacy_at_zero() {
        let camera = Vec3::new(1.0, 2.0, -3.0);
        for index in [0usize, 3, 11] {
            for t in [0.0f32, 1.7, 8.2] {
                let (p, a) = mote_position_tempo(index, camera, t);
                assert!(
                    p.is_finite() && a.is_finite(),
                    "mote {index} at t={t} not finite: {p:?}, {a}"
                );
                assert!(
                    (0.0..=1.0).contains(&a),
                    "mote {index} alpha {a} out of range"
                );
                let expected_alpha = mote_alpha((p - camera).length());
                assert!(
                    (a - expected_alpha).abs() < 1e-6,
                    "mote {index} alpha {a} != mote_alpha {expected_alpha}"
                );
                let (p_again, a_again) = mote_position_tempo(index, camera, t);
                assert_eq!(p.x.to_bits(), p_again.x.to_bits());
                assert_eq!(p.y.to_bits(), p_again.y.to_bits());
                assert_eq!(p.z.to_bits(), p_again.z.to_bits());
                assert_eq!(a.to_bits(), a_again.to_bits());

                let t_s = t.max(0.0);
                let raw = mote_offset(index)
                    + MOTE_DRIFT_MPS * (t_s * mote_drift_scale(index))
                    + mote_sway_tempo(index, t_s)
                    + mote_gust(t_s);
                let expected = Vec3::new(
                    wrap_axis(raw.x, camera.x, MOTE_BOX_HALF.x),
                    wrap_axis(raw.y, camera.y, MOTE_BOX_HALF.y),
                    wrap_axis(raw.z, camera.z, MOTE_BOX_HALF.z),
                );
                assert!(
                    (p - expected).length() < 1e-4,
                    "mote {index} at t={t}: {p:?} != expected {expected:?}"
                );

                let (p_legacy, _) = mote_position_at(index, camera, 0.0);
                let (p_zero, _) = mote_position_tempo(index, camera, 0.0);
                assert!(
                    (p_zero - p_legacy).length() < 1e-5,
                    "mote {index} tempo at t=0 {p_zero:?} != legacy {p_legacy:?}"
                );
            }

            let (p_nan, a_nan) = mote_position_tempo(index, Vec3::NAN, f32::NAN);
            let (p_inf, a_inf) = mote_position_tempo(index, Vec3::INFINITY, f32::INFINITY);
            let (p_ref, a_ref) = mote_position_at(index, Vec3::ZERO, 0.0);
            assert!(p_nan.is_finite() && a_nan.is_finite());
            assert!(p_inf.is_finite() && a_inf.is_finite());
            assert!(
                (p_nan - p_ref).length() < 1e-5,
                "mote {index} NaN tempo {p_nan:?} != reference {p_ref:?}"
            );
            assert!((a_nan - a_ref).abs() < 1e-5);
            assert!((p_inf - p_ref).length() < 1e-5);
            assert!((a_inf - a_ref).abs() < 1e-5);
        }

        let any_tempo_moved = (0..MOTE_COUNT).any(|index| {
            let tempo = mote_position_tempo(index, Vec3::ZERO, 5.0).0;
            let legacy = mote_position_at(index, Vec3::ZERO, 5.0).0;
            (tempo - legacy).length() > 1e-3
        });
        assert!(
            any_tempo_moved,
            "tempo sway did not move any mote away from legacy at t=5.0"
        );
    }

    #[test]
    fn mote_gust_is_shared_bounded_periodic_and_guarded() {
        let amp = MOTE_GUST_AMP_M;
        let rate = MOTE_GUST_RAD_PER_S;
        let yf = MOTE_GUST_Y_FACTOR;
        let zf = MOTE_GUST_Z_FACTOR;
        assert!((amp - 0.22).abs() < 1e-6, "amp {amp}");
        assert!((rate - 0.32).abs() < 1e-6, "rate {rate}");
        assert!((yf - 0.25).abs() < 1e-6, "yf {yf}");
        assert!((zf - 0.35).abs() < 1e-6, "zf {zf}");
        assert!(amp.is_finite() && amp > 0.0, "amp {amp}");
        assert!(rate.is_finite() && rate > 0.0, "rate {rate}");
        assert!(yf.is_finite() && yf > 0.0 && yf < 1.0, "yf {yf}");
        assert!(zf.is_finite() && zf > 0.0 && zf < 1.0, "zf {zf}");

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                mote_gust(bad),
                Vec3::ZERO,
                "gust at bad t={bad} should be zero"
            );
        }

        for n in 0..200 {
            let t = n as f32 * (120.0 / 199.0);
            let g = mote_gust(t);
            assert!(g.is_finite(), "gust not finite at t={t}: {g:?}");
            assert!(g.x.abs() <= amp + 1e-5, "x {} at t={t}", g.x);
            assert!(g.y.abs() <= amp * yf + 1e-5, "y {} at t={t}", g.y);
            assert!(g.z.abs() <= amp * zf + 1e-5, "z {} at t={t}", g.z);
            assert_eq!(g, mote_gust(t), "gust not deterministic at t={t}");
        }

        let period = std::f32::consts::TAU / rate;
        for t in [0.0f32, 0.7, 3.3, 11.1] {
            let shifted = mote_gust(t + period);
            assert!(
                (shifted - mote_gust(t)).length() < 1e-4,
                "gust not periodic at t={t}: {shifted:?} vs {:?}",
                mote_gust(t)
            );
        }

        assert!(
            mote_gust(1.5).length() > 0.05,
            "gust at t=1.5 barely moves: {:?}",
            mote_gust(1.5)
        );

        let g0 = mote_gust(0.0);
        assert_eq!(g0.x, 0.0, "gust x at t=0 should be exactly zero");
        let expected_y = (0.7f32).sin() * yf * amp;
        let expected_z = (1.9f32).sin() * zf * amp;
        assert!(
            (g0.y - expected_y).abs() < 1e-6,
            "y {} vs {expected_y}",
            g0.y
        );
        assert!(
            (g0.z - expected_z).abs() < 1e-6,
            "z {} vs {expected_z}",
            g0.z
        );
    }

    #[test]
    fn mote_position_includes_shared_gust_before_wrap() {
        let camera = Vec3::new(1.5, 2.0, -3.0);
        let indices = [0usize, 5, 17, MOTE_COUNT - 1];
        let times = [0.0f32, 0.5, 2.0, 7.5, 30.0];
        for i in indices {
            for t in times {
                let raw = mote_offset(i) + MOTE_DRIFT_MPS * t + mote_sway(i, t) + mote_gust(t);
                let expected = Vec3::new(
                    wrap_axis(raw.x, camera.x, MOTE_BOX_HALF.x),
                    wrap_axis(raw.y, camera.y, MOTE_BOX_HALF.y),
                    wrap_axis(raw.z, camera.z, MOTE_BOX_HALF.z),
                );
                let (p, a) = mote_position(i, camera, t);
                assert!(
                    p.is_finite() && a.is_finite(),
                    "mote {i} at t={t} not finite: {p:?}, {a}"
                );
                assert!(
                    (p - expected).length() < 1e-4,
                    "mote {i} at t={t}: {p:?} != expected {expected:?}"
                );
                let expected_alpha = mote_alpha((p - camera).length());
                assert!(
                    (a - expected_alpha).abs() < 1e-5,
                    "mote {i} at t={t} alpha {a} != expected {expected_alpha}"
                );
                assert_eq!(
                    (p, a),
                    mote_position(i, camera, t),
                    "mote {i} at t={t} not deterministic"
                );
            }
        }

        // Wiring check: the gust alone visibly moves index 0 at t=2.0.
        let t = 2.0f32;
        let no_gust_raw = mote_offset(0) + MOTE_DRIFT_MPS * t + mote_sway(0, t);
        let no_gust_pos = Vec3::new(
            wrap_axis(no_gust_raw.x, camera.x, MOTE_BOX_HALF.x),
            wrap_axis(no_gust_raw.y, camera.y, MOTE_BOX_HALF.y),
            wrap_axis(no_gust_raw.z, camera.z, MOTE_BOX_HALF.z),
        );
        let (p, _) = mote_position(0, camera, t);
        assert!(
            (p - no_gust_pos).length() > 0.01,
            "gust did not move mote 0 at t={t}: {p:?} vs {no_gust_pos:?}"
        );
    }

    #[test]
    fn mote_drift_scale_is_bounded_varied_and_deterministic() {
        let lo = MOTE_DRIFT_SCALE_MIN;
        let hi = MOTE_DRIFT_SCALE_MAX;
        assert!((lo - 0.75).abs() < 1e-6, "lo {lo}");
        assert!((hi - 1.25).abs() < 1e-6, "hi {hi}");
        assert!(lo > 0.0 && lo < 1.0, "lo {lo}");
        assert!(hi > 1.0, "hi {hi}");

        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        let mut below_one = false;
        let mut above_one = false;
        for index in 0..MOTE_COUNT {
            let s = mote_drift_scale(index);
            assert!(s.is_finite() && s > 0.0, "mote {index} scale {s}");
            assert!(
                s >= lo - 1e-6 && s <= hi + 1e-6,
                "mote {index} scale {s} outside [{lo}, {hi}]"
            );
            assert_eq!(s, mote_drift_scale(index), "mote {index} scale unstable");
            min = min.min(s);
            max = max.max(s);
            if s < 1.0 {
                below_one = true;
            }
            if s > 1.0 {
                above_one = true;
            }
        }
        assert!(max - min > 0.05, "drift scales barely vary: {min}..{max}");
        assert!(below_one, "no mote drifts slower than the baseline");
        assert!(above_one, "no mote drifts faster than the baseline");

        let expected0 = lo + (hi - lo) * hash_unit(0, 0x44_52_49_46);
        assert!(
            (mote_drift_scale(0) - expected0).abs() < 1e-6,
            "mote 0 scale {} != {expected0}",
            mote_drift_scale(0)
        );
    }

    #[test]
    fn mote_position_at_scales_drift_per_mote() {
        let t = 3.0f32;
        let camera = Vec3::new(1.0, 0.5, -2.0);
        for i in 0..MOTE_COUNT {
            let raw = mote_offset(i)
                + MOTE_DRIFT_MPS * (t * mote_drift_scale(i))
                + mote_sway(i, t)
                + mote_gust(t);
            let expected_pos = Vec3::new(
                wrap_axis(raw.x, camera.x, MOTE_BOX_HALF.x),
                wrap_axis(raw.y, camera.y, MOTE_BOX_HALF.y),
                wrap_axis(raw.z, camera.z, MOTE_BOX_HALF.z),
            );
            let dist = (expected_pos - camera).length();
            let expected_alpha = mote_alpha(dist);
            let (p, a) = mote_position_at(i, camera, t);
            assert!(p.is_finite() && a.is_finite(), "mote {i} not finite");
            assert!(
                (p - expected_pos).length() < 1e-4,
                "mote {i}: {p:?} != expected {expected_pos:?}"
            );
            assert!(
                (a - expected_alpha).abs() < 1e-5,
                "mote {i} alpha {a} != expected {expected_alpha}"
            );
            assert!((-1e-6..=1.0 + 1e-6).contains(&a), "mote {i} alpha {a}");

            let (p0, a0) = mote_position_at(i, camera, 0.0);
            let (p_base0, a_base0) = mote_position(i, camera, 0.0);
            assert!(
                (p0 - p_base0).length() < 1e-6 && (a0 - a_base0).abs() < 1e-6,
                "mote {i} at t=0 differs from constant baseline"
            );
            assert_eq!(
                (p, a),
                mote_position_at(i, camera, t),
                "mote {i} at t={t} not deterministic"
            );
        }

        let (p_nan, a_nan) = mote_position_at(3, Vec3::NAN, f32::NAN);
        let (p_zero, a_zero) = mote_position(3, Vec3::ZERO, 0.0);
        assert!(p_nan.is_finite() && a_nan.is_finite());
        assert!(
            (p_nan - p_zero).length() < 1e-6 && (a_nan - a_zero).abs() < 1e-6,
            "non-finite camera/time mismatch"
        );
        let (p_inf, a_inf) = mote_position_at(3, Vec3::ZERO, f32::INFINITY);
        assert!(p_inf.is_finite() && a_inf.is_finite());
        assert!(
            (p_inf - p_zero).length() < 1e-6 && (a_inf - a_zero).abs() < 1e-6,
            "non-finite time mismatch"
        );

        let mut found = None;
        for i in 0..MOTE_COUNT {
            let off = mote_offset(i);
            if (mote_drift_scale(i) - 1.0).abs() > 0.1
                && off.x.abs() < 6.0
                && off.y.abs() < 3.0
                && off.z.abs() < 6.0
            {
                found = Some(i);
                break;
            }
        }
        let i = found.expect("no interior mote with drift scale far enough from 1.0");
        let (p_at, _) = mote_position_at(i, Vec3::ZERO, 1.0);
        let (p_base, _) = mote_position(i, Vec3::ZERO, 1.0);
        assert!(
            (p_at - p_base).length() > 1e-4,
            "per-mote drift scale did not move mote {i}: {p_at:?} vs {p_base:?}"
        );
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time fade/geometry bounds is the test's intent
    fn motes_fade_out_before_the_wrap_box_corner() {
        // The fade must finish inside the box, otherwise a corner mote could
        // still be visible when its axis wraps (a visible teleport).
        assert!(MOTE_FADE_NEAR_M > 0.0);
        assert!(MOTE_FADE_NEAR_M < MOTE_FADE_FAR_M);
        assert!(
            MOTE_FADE_FAR_M < MOTE_BOX_HALF.length(),
            "fade {} must end before the box diagonal {}",
            MOTE_FADE_FAR_M,
            MOTE_BOX_HALF.length()
        );
        // Sanity: the motes are dust-sized and the drift is slow and finite.
        assert!(MOTE_SIZE_M > 0.0 && MOTE_SIZE_M < 0.1);
        assert!(MOTE_DRIFT_MPS.is_finite());
        assert!(MOTE_DRIFT_MPS.length() < 1.0);
        for c in MOTE_RGB {
            assert!((0.0..=1.0).contains(&c));
        }
        assert_eq!(CUBE_INDICES.len(), INDICES_PER_MOTE);
        assert_eq!(CUBE_CORNER_SIGNS.len(), VERTS_PER_MOTE);
    }

    #[test]
    fn build_motes_mesh_has_expected_geometry() {
        let mesh = build_motes_mesh();
        assert_eq!(positions(&mesh).len(), MOTE_COUNT * VERTS_PER_MOTE);
        assert_eq!(normals(&mesh).len(), MOTE_COUNT * VERTS_PER_MOTE);
        assert_eq!(colors(&mesh).len(), MOTE_COUNT * VERTS_PER_MOTE);

        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("mesh has no u32 indices");
        };
        assert_eq!(indices.len(), MOTE_COUNT * INDICES_PER_MOTE);
        assert_eq!(indices.len() % 3, 0);
        let vertex_count = (MOTE_COUNT * VERTS_PER_MOTE) as u32;
        assert!(
            indices.iter().all(|i| *i < vertex_count),
            "index out of vertex range"
        );

        // Every index appears exactly once per cube corner across the mesh.
        let mut used = vec![0u32; vertex_count as usize];
        for i in indices {
            used[*i as usize] += 1;
        }
        assert!(used.iter().all(|n| *n > 0), "some vertices are unused");
    }

    #[test]
    fn build_motes_mesh_is_finite_and_deterministic() {
        let a = build_motes_mesh();
        let b = build_motes_mesh();
        assert_eq!(positions(&a), positions(&b));
        assert_eq!(normals(&a), normals(&b));
        assert_eq!(colors(&a), colors(&b));
        for p in positions(&a) {
            assert!(p.iter().all(|c| c.is_finite()), "position {p:?} not finite");
        }
        for n in normals(&a) {
            assert_eq!(*n, [0.0, 1.0, 0.0]);
        }
        let cols = colors(&a);
        for index in 0..MOTE_COUNT {
            let tint = mote_color(index);
            let expected_alpha = mote_alpha(mote_offset(index).length());
            let verts = &cols[index * VERTS_PER_MOTE..(index + 1) * VERTS_PER_MOTE];
            for c in verts {
                assert!(c.iter().all(|v| v.is_finite()), "colour {c:?} not finite");
                assert!((0.0..=1.0).contains(&c[3]), "alpha {} out of range", c[3]);
                assert_eq!(
                    [c[0], c[1], c[2]],
                    tint,
                    "mote {index} rgb does not match mote_color"
                );
                assert!(
                    (c[3] - expected_alpha).abs() < 1e-6,
                    "mote {index} alpha {} != expected {expected_alpha}",
                    c[3]
                );
            }
        }
    }

    #[test]
    fn mote_color_is_bounded_varied_and_deterministic() {
        let indices = (0..MOTE_COUNT).chain([1000usize, 12_345, usize::MAX]);
        let mut min_r = f32::INFINITY;
        let mut max_r = f32::NEG_INFINITY;
        let mut below_mid = 0usize;
        let mut above_mid = 0usize;
        for i in indices {
            let c = mote_color(i);
            assert!(
                c.iter().all(|v| v.is_finite()),
                "mote {i} colour {c:?} not finite"
            );
            let expected = [
                (MOTE_COOL_RGB[0].min(MOTE_WARM_RGB[0]) - 1e-6)
                    ..=(MOTE_COOL_RGB[0].max(MOTE_WARM_RGB[0]) + 1e-6),
                (MOTE_COOL_RGB[1].min(MOTE_WARM_RGB[1]) - 1e-6)
                    ..=(MOTE_COOL_RGB[1].max(MOTE_WARM_RGB[1]) + 1e-6),
                (MOTE_COOL_RGB[2].min(MOTE_WARM_RGB[2]) - 1e-6)
                    ..=(MOTE_COOL_RGB[2].max(MOTE_WARM_RGB[2]) + 1e-6),
            ];
            for ch in 0..3 {
                assert!(
                    expected[ch].contains(&c[ch]),
                    "mote {i} channel {ch} = {} out of bounds",
                    c[ch]
                );
            }
            assert!(
                (0.82 - 1e-6..=1.0 + 1e-6).contains(&c[0]),
                "r out of range: {}",
                c[0]
            );
            assert!(
                (0.93 - 1e-6..=0.95 + 1e-6).contains(&c[1]),
                "g out of range: {}",
                c[1]
            );
            assert!(
                (0.78 - 1e-6..=1.0 + 1e-6).contains(&c[2]),
                "b out of range: {}",
                c[2]
            );
            // Deterministic: same index gives bit-identical colour.
            assert_eq!(c, mote_color(i), "mote {i} colour not deterministic");
        }
        for i in 0..MOTE_COUNT {
            let c = mote_color(i);
            min_r = min_r.min(c[0]);
            max_r = max_r.max(c[0]);
            let s = (c[0] - MOTE_COOL_RGB[0]) / (MOTE_WARM_RGB[0] - MOTE_COOL_RGB[0]);
            if s < 0.5 {
                below_mid += 1;
            } else {
                above_mid += 1;
            }
        }
        assert!(
            max_r - min_r > 0.02,
            "mote colours barely vary: red span {}",
            max_r - min_r
        );
        assert!(
            below_mid > 0 && above_mid > 0,
            "colour temperature not spread around the midpoint: {below_mid} below, {above_mid} above"
        );
        // At least two distinct colours across the cloud.
        let first = mote_color(0);
        assert!(
            (1..MOTE_COUNT).any(|i| {
                let c = mote_color(i);
                (c[0] - first[0]).abs() > 1e-4
                    || (c[1] - first[1]).abs() > 1e-4
                    || (c[2] - first[2]).abs() > 1e-4
            }),
            "all motes share the same colour"
        );
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time tint endpoints is the test's intent
    fn mote_color_endpoints_match_constants() {
        for c in [MOTE_COOL_RGB, MOTE_WARM_RGB, MOTE_RGB] {
            assert!(c.iter().all(|v| v.is_finite() && *v > 0.0), "{c:?}");
            assert!(c.iter().all(|v| *v <= 1.0), "{c:?}");
        }
        // Cool end is pale blue-white: blue > green > red.
        assert!(MOTE_COOL_RGB[2] > MOTE_COOL_RGB[1]);
        assert!(MOTE_COOL_RGB[1] > MOTE_COOL_RGB[0]);
        // Warm end is sunlit gold: red > green > blue.
        assert!(MOTE_WARM_RGB[0] > MOTE_WARM_RGB[1]);
        assert!(MOTE_WARM_RGB[1] > MOTE_WARM_RGB[2]);
        // MOTE_RGB remains the warm reference colour.
        assert!(MOTE_RGB[0] >= MOTE_RGB[1] && MOTE_RGB[1] > MOTE_RGB[2]);

        // Across the cloud, the red channel spans a noticeable range.
        let (mut min_r, mut max_r) = (f32::INFINITY, f32::NEG_INFINITY);
        for i in 0..MOTE_COUNT {
            let r = mote_color(i)[0];
            min_r = min_r.min(r);
            max_r = max_r.max(r);
        }
        assert!(
            max_r - min_r > 0.05,
            "red channel span {} too small",
            max_r - min_r
        );
    }

    #[test]
    fn build_motes_mesh_cubes_have_the_configured_edge_length() {
        let mesh = build_motes_mesh();
        let p = positions(&mesh);
        for cube in 0..MOTE_COUNT {
            let corners = &p[cube * VERTS_PER_MOTE..(cube + 1) * VERTS_PER_MOTE];
            let mut min = [f32::INFINITY; 3];
            let mut max = [f32::NEG_INFINITY; 3];
            for c in corners {
                for axis in 0..3 {
                    min[axis] = min[axis].min(c[axis]);
                    max[axis] = max[axis].max(c[axis]);
                }
            }
            for axis in 0..3 {
                assert!(
                    (max[axis] - min[axis] - MOTE_SIZE_M).abs() < 1e-5,
                    "cube {cube} axis {axis} spans {} not {MOTE_SIZE_M}",
                    max[axis] - min[axis]
                );
            }
            // Centred on the deterministic mote offset.
            let centre = mote_offset(cube);
            assert!(((min[0] + max[0]) * 0.5 - centre.x).abs() < 1e-5);
            assert!(((min[1] + max[1]) * 0.5 - centre.y).abs() < 1e-5);
            assert!(((min[2] + max[2]) * 0.5 - centre.z).abs() < 1e-5);
        }
    }

    #[test]
    fn mote_twinkle_is_bounded_periodic_and_safe() {
        let period = std::f32::consts::TAU / MOTE_TWINKLE_RATE;
        for index in [0usize, 1, 7, 35] {
            let mut min = f32::INFINITY;
            let mut max = f32::NEG_INFINITY;
            for i in 0..200 {
                let t = i as f32 * 0.037;
                let w = mote_twinkle(index, t);
                assert!(w.is_finite(), "twinkle {index} at t={t} not finite");
                assert!(
                    (MOTE_TWINKLE_MIN - 1e-5..=1.0 + 1e-5).contains(&w),
                    "twinkle {index} at t={t} out of bounds: {w}"
                );
                // Same arguments give exactly the same factor.
                assert_eq!(w, mote_twinkle(index, t));
                // Shifting by one full period changes nothing.
                let shifted = mote_twinkle(index, t + period);
                assert!(
                    (shifted - w).abs() < 1e-4,
                    "twinkle {index} not periodic at t={t}: {w} vs {shifted}"
                );
                min = min.min(w);
                max = max.max(w);
            }
            assert!(
                min <= 0.70 && max >= 0.95,
                "twinkle {index} barely moves: min {min}, max {max}"
            );
            if index == 0 {
                assert!(min <= 0.70, "index 0 min {min}");
                assert!(max >= 0.95, "index 0 max {max}");
            }
        }
        // Non-finite time disables the shimmer: full base alpha.
        for index in 0..MOTE_COUNT {
            assert_eq!(mote_twinkle(index, f32::NAN), 1.0);
            assert_eq!(mote_twinkle(index, f32::INFINITY), 1.0);
            assert_eq!(mote_twinkle(index, f32::NEG_INFINITY), 1.0);
            assert!(mote_twinkle(index, 12.5).is_finite());
        }
    }

    #[test]
    fn mote_twinkle_differs_across_indices() {
        let factors: Vec<f32> = (0..MOTE_COUNT).map(|i| mote_twinkle(i, 1.0)).collect();
        let first = factors[0];
        assert!(
            factors.iter().any(|w| (*w - first).abs() > 1e-4),
            "all motes twinkle in lockstep at t=1.0: {factors:?}"
        );
        let mut distinct = factors.clone();
        distinct.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!(
            distinct.windows(2).any(|w| (w[1] - w[0]).abs() > 1e-4),
            "fewer than two distinct twinkle factors at t=1.0"
        );
        assert_ne!(
            mote_twinkle(0, 0.0),
            mote_twinkle(1, 0.0),
            "neighbouring motes share a phase at t=0"
        );
    }

    #[test]
    fn mote_size_scale_twinkles_with_brightness() {
        // Non-finite time falls back to rest size (1.0) exactly.
        for index in [0usize, 7, MOTE_COUNT - 1] {
            assert_eq!(mote_size_scale(index, f32::NAN), 1.0);
            assert_eq!(mote_size_scale(index, f32::INFINITY), 1.0);
            assert_eq!(mote_size_scale(index, f32::NEG_INFINITY), 1.0);
        }

        // Crest and trough align with the alpha twinkle's crest and trough.
        for index in [0usize, 7, 35] {
            let phase = hash_unit(index, 0x54_00) * std::f32::consts::TAU;
            let crest_t = (std::f32::consts::FRAC_PI_2 - phase) / MOTE_TWINKLE_RATE;
            let trough_t = (3.0 * std::f32::consts::FRAC_PI_2 - phase) / MOTE_TWINKLE_RATE;
            let crest = mote_size_scale(index, crest_t);
            let trough = mote_size_scale(index, trough_t);
            assert!(
                (crest - 1.0).abs() < 1e-4,
                "mote {index} crest scale {crest} should be 1.0"
            );
            assert!(
                (trough - MOTE_SIZE_TWINKLE_MIN).abs() < 1e-4,
                "mote {index} trough scale {trough} should be {MOTE_SIZE_TWINKLE_MIN}"
            );
        }

        // Sweep: finite, bounded, deterministic, and an exact linear remap of
        // the alpha twinkle onto [MOTE_SIZE_TWINKLE_MIN, 1.0].
        for i in 0..=100 {
            let t = i as f32 * 0.137;
            let scale = mote_size_scale(0, t);
            assert!(scale.is_finite(), "size scale not finite at t={t}");
            assert!(
                (MOTE_SIZE_TWINKLE_MIN - 1e-5..=1.0 + 1e-5).contains(&scale),
                "size scale {scale} out of range at t={t}"
            );
            let expected = MOTE_SIZE_TWINKLE_MIN
                + (1.0 - MOTE_SIZE_TWINKLE_MIN)
                    * ((mote_twinkle(0, t) - MOTE_TWINKLE_MIN) / (1.0 - MOTE_TWINKLE_MIN));
            assert!(
                (scale - expected).abs() < 1e-5,
                "size scale {scale} != expected {expected} at t={t}"
            );
            assert_eq!(scale, mote_size_scale(0, t), "size scale not deterministic");
        }

        // Monotone in brightness: a brighter sample gets a larger cube.
        let phase0 = hash_unit(0, 0x54_00) * std::f32::consts::TAU;
        let t_lo = (3.0 * std::f32::consts::FRAC_PI_2 - phase0) / MOTE_TWINKLE_RATE;
        let t_hi = (std::f32::consts::FRAC_PI_2 - phase0) / MOTE_TWINKLE_RATE;
        assert!(mote_twinkle(0, t_lo) < mote_twinkle(0, t_hi));
        assert!(mote_size_scale(0, t_lo) < mote_size_scale(0, t_hi));
    }

    #[test]
    fn mote_size_scale_constants_and_periodicity() {
        let size_min = MOTE_SIZE_TWINKLE_MIN;
        let twinkle_min = MOTE_TWINKLE_MIN;
        assert!(size_min.is_finite());
        assert!(size_min > 0.0 && size_min < 1.0);
        assert!(
            size_min > twinkle_min,
            "size floor {size_min} should be gentler than alpha floor {twinkle_min}"
        );

        let period = std::f32::consts::TAU / MOTE_TWINKLE_RATE;
        for index in [0usize, 5, MOTE_COUNT - 1] {
            for t in [0.0f32, 0.4, 1.7] {
                let s = mote_size_scale(index, t);
                let shifted = mote_size_scale(index, t + period);
                assert!(
                    (shifted - s).abs() < 1e-4,
                    "size scale {index} not periodic at t={t}: {s} vs {shifted}"
                );
                assert_eq!(s, mote_size_scale(index, t));
            }
        }
    }

    #[test]
    fn mote_tint_at_breathes_warm_cool_and_guards() {
        let cool_pull = MOTE_TINT_COOL_PULL;
        let warm_pull = MOTE_TINT_WARM_PULL;
        assert!(cool_pull.is_finite() && cool_pull > 0.0 && cool_pull < 0.5);
        assert!(warm_pull.is_finite() && warm_pull > 0.0 && warm_pull < 0.5);

        for index in [0usize, 1, 3, 12, 17, MOTE_COUNT - 1] {
            let base = mote_color(index);

            // Non-finite time returns the fixed base tint bit-for-bit.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let tint = mote_tint_at(index, bad);
                assert_eq!(
                    tint, base,
                    "mote {index} tint at bad t={bad} should be base {base:?}"
                );
                for ch in 0..3 {
                    assert_eq!(tint[ch].to_bits(), base[ch].to_bits());
                }
            }

            let phase = hash_unit(index, 0x54_00) * std::f32::consts::TAU;
            let t_crest = (std::f32::consts::FRAC_PI_2 - phase) / MOTE_TWINKLE_RATE;
            let t_trough = (3.0 * std::f32::consts::FRAC_PI_2 - phase) / MOTE_TWINKLE_RATE;
            let w_crest = mote_twinkle(index, t_crest);
            let w_trough = mote_twinkle(index, t_trough);
            assert!(
                (w_crest - 1.0).abs() < 1e-5,
                "mote {index} twinkle at crest {w_crest} should be 1.0"
            );
            assert!(
                (w_trough - MOTE_TWINKLE_MIN).abs() < 1e-5,
                "mote {index} twinkle at trough {w_trough} should be {MOTE_TWINKLE_MIN}"
            );

            let crest = mote_tint_at(index, t_crest);
            let trough = mote_tint_at(index, t_trough);
            for ch in 0..3 {
                let expected_crest = base[ch] + (MOTE_WARM_RGB[ch] - base[ch]) * warm_pull;
                let expected_trough = base[ch] + (MOTE_COOL_RGB[ch] - base[ch]) * cool_pull;
                assert!(
                    (crest[ch] - expected_crest).abs() < 1e-5,
                    "mote {index} ch {ch} crest tint {} != expected {expected_crest}",
                    crest[ch]
                );
                assert!(
                    (trough[ch] - expected_trough).abs() < 1e-5,
                    "mote {index} ch {ch} trough tint {} != expected {expected_trough}",
                    trough[ch]
                );
            }
            assert!(
                (0..3).any(|ch| (crest[ch] - trough[ch]).abs() > 1e-4),
                "mote {index} crest tint {crest:?} matches trough tint {trough:?}"
            );
        }
    }

    #[test]
    fn mote_tint_at_is_bounded_periodic_and_keeps_base_variation() {
        let period = std::f32::consts::TAU / MOTE_TWINKLE_RATE;
        let indices = [0usize, 2, 7, 17, MOTE_COUNT - 1];
        let samples = [0.0f32, 0.4, 1.3, 7.7, 20.0];

        for index in indices {
            for t in samples {
                let tint = mote_tint_at(index, t);
                assert!(
                    tint.iter().all(|c| c.is_finite()),
                    "mote {index} tint at t={t} not finite: {tint:?}"
                );
                for (ch, value) in tint.iter().enumerate() {
                    assert!(
                        (0.0..=1.0).contains(value),
                        "mote {index} ch {ch} at t={t} out of range: {value}"
                    );
                }
                assert_eq!(
                    tint,
                    mote_tint_at(index, t),
                    "mote {index} tint at t={t} not deterministic"
                );
            }

            let base = mote_color(index);
            let phase = hash_unit(index, 0x54_00) * std::f32::consts::TAU;
            let t_crest = (std::f32::consts::FRAC_PI_2 - phase) / MOTE_TWINKLE_RATE;
            let t_trough = (3.0 * std::f32::consts::FRAC_PI_2 - phase) / MOTE_TWINKLE_RATE;
            let crest = mote_tint_at(index, t_crest);
            let trough = mote_tint_at(index, t_trough);
            for ch in 0..3 {
                let warm_lo = base[ch].min(MOTE_WARM_RGB[ch]) - 1e-5;
                let warm_hi = base[ch].max(MOTE_WARM_RGB[ch]) + 1e-5;
                assert!(
                    (warm_lo..=warm_hi).contains(&crest[ch]),
                    "mote {index} ch {ch} crest {} outside base/warm",
                    crest[ch]
                );
                let cool_lo = base[ch].min(MOTE_COOL_RGB[ch]) - 1e-5;
                let cool_hi = base[ch].max(MOTE_COOL_RGB[ch]) + 1e-5;
                assert!(
                    (cool_lo..=cool_hi).contains(&trough[ch]),
                    "mote {index} ch {ch} trough {} outside base/cool",
                    trough[ch]
                );
            }

            for t in [0.0f32, 0.37, 1.2, 2.9] {
                let here = mote_tint_at(index, t);
                let shifted = mote_tint_at(index, t + period);
                for ch in 0..3 {
                    assert!(
                        (here[ch] - shifted[ch]).abs() < 1e-4,
                        "mote {index} ch {ch} not periodic at t={t}: {} vs {}",
                        here[ch],
                        shifted[ch]
                    );
                }
            }
        }

        // Distinct indices keep distinct tints at their own crest moments:
        // the per-index base variation survives the warm pull.
        let phase0 = hash_unit(0, 0x54_00) * std::f32::consts::TAU;
        let phase1 = hash_unit(1, 0x54_00) * std::f32::consts::TAU;
        let crest0 = mote_tint_at(
            0,
            (std::f32::consts::FRAC_PI_2 - phase0) / MOTE_TWINKLE_RATE,
        );
        let crest1 = mote_tint_at(
            1,
            (std::f32::consts::FRAC_PI_2 - phase1) / MOTE_TWINKLE_RATE,
        );
        assert!(
            (0..3).any(|ch| crest0[ch].to_bits() != crest1[ch].to_bits()),
            "indices 0 and 1 share a crest tint: {crest0:?} vs {crest1:?}"
        );
    }

    #[test]
    fn mote_twinkle_rate_scale_varies_bounded_and_deterministic() {
        let lo = MOTE_TWINKLE_RATE_SCALE_MIN;
        let hi = MOTE_TWINKLE_RATE_SCALE_MAX;
        assert!((lo - 0.75).abs() < 1e-6, "tempo floor {lo} should be 0.75");
        assert!((hi - 1.3).abs() < 1e-6, "tempo ceiling {hi} should be 1.3");
        assert!(lo > 0.0 && lo < 1.0);
        assert!(hi > 1.0 && hi <= 2.0);

        let mut min_scale = f32::INFINITY;
        let mut max_scale = f32::NEG_INFINITY;
        let mut saw_slow = false;
        let mut saw_quick = false;
        let mut saw_off_neutral = false;
        for index in 0..MOTE_COUNT {
            let scale = mote_twinkle_rate_scale(index);
            assert!(scale.is_finite(), "tempo scale {index} not finite");
            assert!(
                (lo - 1e-6..=hi + 1e-6).contains(&scale),
                "tempo scale {index} = {scale} outside [{lo}, {hi}]"
            );
            assert_eq!(
                scale.to_bits(),
                mote_twinkle_rate_scale(index).to_bits(),
                "tempo scale {index} not deterministic"
            );
            let expected = lo + (hi - lo) * hash_unit(index, MOTE_TWINKLE_RATE_SALT);
            assert!(
                (scale - expected).abs() < 1e-6,
                "tempo scale {index} = {scale} != expected {expected}"
            );
            min_scale = min_scale.min(scale);
            max_scale = max_scale.max(scale);
            if scale < 1.0 {
                saw_slow = true;
            }
            if scale > 1.0 {
                saw_quick = true;
            }
            if (scale - 1.0).abs() > 0.05 {
                saw_off_neutral = true;
            }
        }
        assert!(
            max_scale - min_scale > 0.1,
            "tempo scales barely vary: {min_scale}..{max_scale}"
        );
        assert!(saw_slow, "no mote shimmers slower than the base rate");
        assert!(saw_quick, "no mote shimmers quicker than the base rate");
        assert!(saw_off_neutral, "all motes hover near the base rate");

        for index in 0..200 {
            let scale = mote_twinkle_rate_scale(index);
            assert!(scale.is_finite(), "extended tempo scale {index} not finite");
            assert!(
                (lo - 1e-6..=hi + 1e-6).contains(&scale),
                "extended tempo scale {index} = {scale} outside [{lo}, {hi}]"
            );
        }
    }

    #[test]
    fn mote_tempo_helpers_keep_phase_vary_rate_and_sync() {
        let twinkle_min = MOTE_TWINKLE_MIN;
        let size_min = MOTE_SIZE_TWINKLE_MIN;
        for index in [0usize, 1, 7, 35] {
            let scale = mote_twinkle_rate_scale(index);
            let rate = MOTE_TWINKLE_RATE * scale;
            let phase = hash_unit(index, 0x54_00) * TAU;
            let crest_t = (FRAC_PI_2 - phase) / rate;
            let trough_t = (3.0 * FRAC_PI_2 - phase) / rate;
            let crest = mote_twinkle_tempo(index, crest_t);
            let trough = mote_twinkle_tempo(index, trough_t);
            assert!(
                (crest - 1.0).abs() < 1e-4,
                "mote {index} tempo crest {crest} should be 1.0"
            );
            assert!(
                (trough - twinkle_min).abs() < 1e-4,
                "mote {index} tempo trough {trough} should be {twinkle_min}"
            );
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(mote_twinkle_tempo(index, bad), 1.0);
                assert_eq!(mote_size_scale_tempo(index, bad), 1.0);
                assert_eq!(mote_tint_tempo(index, bad), mote_color(index));
            }
            let base = mote_twinkle_tempo(index, 0.31);
            let shifted = mote_twinkle_tempo(index, 0.31 + TAU / rate);
            assert!(
                (shifted - base).abs() < 1e-3,
                "mote {index} tempo not periodic: {base} vs {shifted}"
            );
            for i in 0..120 {
                let t = (TAU / rate) * i as f32 / 119.0;
                let w = mote_twinkle_tempo(index, t);
                assert!(w.is_finite(), "mote {index} tempo at t={t} not finite");
                assert!(
                    (twinkle_min - 1e-5..=1.0 + 1e-5).contains(&w),
                    "mote {index} tempo {w} out of bounds at t={t}"
                );
                assert_eq!(w.to_bits(), mote_twinkle_tempo(index, t).to_bits());
                let size = mote_size_scale_tempo(index, t);
                assert!(
                    size.is_finite(),
                    "mote {index} size tempo at t={t} not finite"
                );
                assert!(
                    (size_min - 1e-5..=1.0 + 1e-5).contains(&size),
                    "mote {index} size tempo {size} out of bounds at t={t}"
                );
                assert_eq!(size.to_bits(), mote_size_scale_tempo(index, t).to_bits());
                let tint = mote_tint_tempo(index, t);
                let tint_again = mote_tint_tempo(index, t);
                assert!(
                    tint.iter().all(|c| c.is_finite()),
                    "mote {index} tint tempo at t={t} not finite: {tint:?}"
                );
                for (ch, value) in tint.iter().enumerate() {
                    assert!(
                        (-1e-6..=1.0 + 1e-6).contains(value),
                        "mote {index} tint tempo ch {ch} at t={t} out of range: {value}"
                    );
                    assert_eq!(
                        value.to_bits(),
                        tint_again[ch].to_bits(),
                        "mote {index} tint tempo ch {ch} at t={t} not deterministic"
                    );
                }
            }
            for t in [0.0f32, 0.4, 1.3, 2.6] {
                let w = mote_twinkle_tempo(index, t);
                let s = ((w - twinkle_min) / (1.0 - twinkle_min)).clamp(0.0, 1.0);
                let expected_size = size_min + (1.0 - size_min) * s;
                let size = mote_size_scale_tempo(index, t);
                assert!(
                    (size - expected_size).abs() < 1e-5,
                    "mote {index} size tempo {size} != expected {expected_size} at t={t}"
                );
                let base = mote_color(index);
                let cool_k = MOTE_TINT_COOL_PULL * (1.0 - s);
                let warm_k = MOTE_TINT_WARM_PULL * s;
                let expected_tint = [
                    base[0]
                        + (MOTE_COOL_RGB[0] - base[0]) * cool_k
                        + (MOTE_WARM_RGB[0] - base[0]) * warm_k,
                    base[1]
                        + (MOTE_COOL_RGB[1] - base[1]) * cool_k
                        + (MOTE_WARM_RGB[1] - base[1]) * warm_k,
                    base[2]
                        + (MOTE_COOL_RGB[2] - base[2]) * cool_k
                        + (MOTE_WARM_RGB[2] - base[2]) * warm_k,
                ];
                let tint = mote_tint_tempo(index, t);
                for ch in 0..3 {
                    assert!(
                        (tint[ch] - expected_tint[ch]).abs() < 1e-5,
                        "mote {index} tint tempo ch {ch} {} != expected {} at t={t}",
                        tint[ch],
                        expected_tint[ch]
                    );
                }
            }
        }
        assert!(
            (0..MOTE_COUNT)
                .any(|i| (mote_twinkle_tempo(i, 0.7) - mote_twinkle(i, 0.7)).abs() > 1e-3),
            "tempo twinkle matches the base twinkle for every mote at t=0.7"
        );
    }

    #[test]
    fn mote_twinkle_tempo_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        let min = MOTE_TWINKLE_MIN;
        let span = 1.0 - MOTE_TWINKLE_MIN;
        let midpoint = min + span * 0.5;
        let shoulder_t =
            |phase: f32, rate: f32, k: f32| ((2.0f32 * 0.85 - 1.0).asin() + TAU * k - phase) / rate;
        for index in [0usize, 1, 7, MOTE_COUNT - 1] {
            let rate = MOTE_TWINKLE_RATE * mote_twinkle_rate_scale(index);
            let phase = hash_unit(index, 0x54_00) * TAU;
            for k in [0.0f32, 1.0] {
                let crest_t = (FRAC_PI_2 + TAU * k - phase) / rate;
                let trough_t = (3.0 * FRAC_PI_2 + TAU * k - phase) / rate;
                let cross_t = (std::f32::consts::PI + TAU * k - phase) / rate;

                let crest = mote_twinkle_tempo_eased(index, crest_t);
                let legacy_crest = mote_twinkle_tempo(index, crest_t);
                assert!(
                    (crest - legacy_crest).abs() < 1e-5,
                    "mote {index} k={k} eased crest {crest} != legacy {legacy_crest}"
                );
                assert!(
                    (crest - 1.0).abs() < 1e-5,
                    "mote {index} k={k} eased crest {crest} should be 1.0"
                );

                let trough = mote_twinkle_tempo_eased(index, trough_t);
                let legacy_trough = mote_twinkle_tempo(index, trough_t);
                assert!(
                    (trough - legacy_trough).abs() < 1e-5,
                    "mote {index} k={k} eased trough {trough} != legacy {legacy_trough}"
                );
                assert!(
                    (trough - min).abs() < 1e-5,
                    "mote {index} k={k} eased trough {trough} should be {min}"
                );

                let crossing = mote_twinkle_tempo_eased(index, cross_t);
                let legacy_crossing = mote_twinkle_tempo(index, cross_t);
                assert!(
                    (crossing - legacy_crossing).abs() < 1e-5,
                    "mote {index} k={k} eased crossing {crossing} != legacy {legacy_crossing}"
                );
                assert!(
                    (crossing - midpoint).abs() < 1e-5,
                    "mote {index} k={k} eased crossing {crossing} should be {midpoint}"
                );

                let shoulder_t = shoulder_t(phase, rate, k);
                let shoulder = mote_twinkle_tempo_eased(index, shoulder_t);
                let legacy_shoulder = mote_twinkle_tempo(index, shoulder_t);
                assert!(
                    shoulder > legacy_shoulder,
                    "mote {index} k={k} eased shoulder {shoulder} should exceed legacy {legacy_shoulder}"
                );
                assert!(
                    shoulder <= 1.0 + 1e-5,
                    "mote {index} k={k} eased shoulder {shoulder} exceeds 1.0"
                );
            }
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    mote_twinkle_tempo_eased(index, bad),
                    1.0,
                    "mote {index} eased twinkle on non-finite t should rest at 1.0"
                );
            }
            for step in 0..=800 {
                let t = 80.0 * step as f32 / 800.0;
                let w = mote_twinkle_tempo_eased(index, t);
                assert!(
                    w.is_finite(),
                    "mote {index} eased twinkle at t={t} not finite"
                );
                assert!(
                    (min - 1e-5..=1.0 + 1e-5).contains(&w),
                    "mote {index} eased twinkle {w} out of bounds at t={t}"
                );
                assert_eq!(
                    w.to_bits(),
                    mote_twinkle_tempo_eased(index, t).to_bits(),
                    "mote {index} eased twinkle at t={t} not deterministic"
                );
            }
        }
        for index in 0..MOTE_COUNT {
            for step in 0..=160 {
                let t = 80.0 * step as f32 / 160.0;
                let w = mote_twinkle_tempo_eased(index, t);
                assert!(
                    (min - 1e-5..=1.0 + 1e-5).contains(&w),
                    "mote {index} eased twinkle {w} out of bounds at t={t}"
                );
                assert_eq!(w.to_bits(), mote_twinkle_tempo_eased(index, t).to_bits());
            }
        }
    }

    #[test]
    fn mote_size_and_tint_tempo_eased_match_legacy_at_peaks_and_guard_bounds() {
        let size_min = MOTE_SIZE_TWINKLE_MIN;
        let size_mid = size_min + (1.0 - size_min) * 0.5;
        for index in [0usize, 7] {
            let rate = MOTE_TWINKLE_RATE * mote_twinkle_rate_scale(index);
            let phase = hash_unit(index, 0x54_00) * TAU;
            for k in [0.0f32, 1.0] {
                let crest_t = (FRAC_PI_2 + TAU * k - phase) / rate;
                let trough_t = (3.0 * FRAC_PI_2 + TAU * k - phase) / rate;
                let cross_t = (std::f32::consts::PI + TAU * k - phase) / rate;

                for (label, t, expected_size) in [
                    ("crest", crest_t, 1.0),
                    ("trough", trough_t, size_min),
                    ("crossing", cross_t, size_mid),
                ] {
                    let size = mote_size_scale_tempo_eased(index, t);
                    let legacy_size = mote_size_scale_tempo(index, t);
                    assert!(
                        (size - legacy_size).abs() < 1e-5,
                        "mote {index} {label} k={k} eased size {size} != legacy {legacy_size}"
                    );
                    assert!(
                        (size - expected_size).abs() < 1e-5,
                        "mote {index} {label} k={k} eased size {size} should be {expected_size}"
                    );

                    let tint = mote_tint_tempo_eased(index, t);
                    let legacy_tint = mote_tint_tempo(index, t);
                    for ch in 0..3 {
                        assert!(
                            (tint[ch] - legacy_tint[ch]).abs() < 1e-5,
                            "mote {index} {label} k={k} ch {ch} eased tint {} != legacy {}",
                            tint[ch],
                            legacy_tint[ch]
                        );
                    }
                }

                let shoulder_t = (0.7f32.asin() + TAU * k - phase) / rate;
                let eased_shoulder = mote_size_scale_tempo_eased(index, shoulder_t);
                let legacy_shoulder = mote_size_scale_tempo(index, shoulder_t);
                assert!(
                    eased_shoulder > legacy_shoulder,
                    "mote {index} k={k} eased shoulder size {eased_shoulder} should exceed legacy {legacy_shoulder}"
                );
            }

            let base = mote_color(index);
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    mote_size_scale_tempo_eased(index, bad),
                    1.0,
                    "mote {index} eased size on non-finite t should rest at 1.0"
                );
                assert_eq!(
                    mote_tint_tempo_eased(index, bad),
                    base,
                    "mote {index} eased tint on non-finite t should equal base tint"
                );
            }
        }

        for index in 0..MOTE_COUNT {
            for step in 0..=160 {
                let t = 80.0 * step as f32 / 160.0;
                let size = mote_size_scale_tempo_eased(index, t);
                assert!(
                    size.is_finite(),
                    "mote {index} eased size at t={t} not finite"
                );
                assert!(
                    (size_min - 1e-5..=1.0 + 1e-5).contains(&size),
                    "mote {index} eased size {size} out of bounds at t={t}"
                );
                assert_eq!(
                    size.to_bits(),
                    mote_size_scale_tempo_eased(index, t).to_bits(),
                    "mote {index} eased size at t={t} not deterministic"
                );
                let tint = mote_tint_tempo_eased(index, t);
                let tint_again = mote_tint_tempo_eased(index, t);
                for (ch, value) in tint.iter().enumerate() {
                    assert!(
                        value.is_finite(),
                        "mote {index} eased tint ch {ch} at t={t} not finite"
                    );
                    assert!(
                        (-1e-6..=1.0 + 1e-6).contains(value),
                        "mote {index} eased tint ch {ch} {value} out of bounds at t={t}"
                    );
                    assert_eq!(
                        value.to_bits(),
                        tint_again[ch].to_bits(),
                        "mote {index} eased tint ch {ch} at t={t} not deterministic"
                    );
                }
            }
        }
    }

    #[test]
    fn mote_tempo_eased_runtime_stays_in_legacy_bounds() {
        let min = MOTE_TWINKLE_MIN;
        let size_min = MOTE_SIZE_TWINKLE_MIN;
        for index in 0..MOTE_COUNT {
            let phase = hash_unit(index, 0x54_00) * TAU;
            let raw_s = (0.5 + 0.5 * phase.sin()).clamp(0.0, 1.0);
            let e = raw_s * raw_s * (3.0 - 2.0 * raw_s);
            let expected_twinkle = min + (1.0 - min) * e;
            let expected_size = size_min + (1.0 - size_min) * e;
            let base = mote_color(index);
            let cool_k = MOTE_TINT_COOL_PULL * (1.0 - e);
            let warm_k = MOTE_TINT_WARM_PULL * e;
            let expected_tint = [
                base[0]
                    + (MOTE_COOL_RGB[0] - base[0]) * cool_k
                    + (MOTE_WARM_RGB[0] - base[0]) * warm_k,
                base[1]
                    + (MOTE_COOL_RGB[1] - base[1]) * cool_k
                    + (MOTE_WARM_RGB[1] - base[1]) * warm_k,
                base[2]
                    + (MOTE_COOL_RGB[2] - base[2]) * cool_k
                    + (MOTE_WARM_RGB[2] - base[2]) * warm_k,
            ];
            assert!(
                (mote_twinkle_tempo_eased(index, 0.0) - expected_twinkle).abs() < 1e-6,
                "mote {index} eased twinkle at t=0 {} != expected {expected_twinkle}",
                mote_twinkle_tempo_eased(index, 0.0)
            );
            assert!(
                (mote_size_scale_tempo_eased(index, 0.0) - expected_size).abs() < 1e-6,
                "mote {index} eased size at t=0 {} != expected {expected_size}",
                mote_size_scale_tempo_eased(index, 0.0)
            );
            let tint0 = mote_tint_tempo_eased(index, 0.0);
            for ch in 0..3 {
                assert!(
                    (tint0[ch] - expected_tint[ch]).abs() < 1e-6,
                    "mote {index} eased tint ch {ch} at t=0 {} != expected {}",
                    tint0[ch],
                    expected_tint[ch]
                );
            }

            for step in 0..=400 {
                let t = 120.0 * step as f32 / 400.0;
                let eased = mote_twinkle_tempo_eased(index, t);
                let eased_size = mote_size_scale_tempo_eased(index, t);
                let eased_tint = mote_tint_tempo_eased(index, t);
                assert!(
                    (min - 1e-5..=1.0 + 1e-5).contains(&eased),
                    "mote {index} eased twinkle {eased} out of bounds at t={t}"
                );
                assert!(
                    eased >= min,
                    "mote {index} eased twinkle {eased} below floor {min} at t={t}"
                );
                assert!(
                    (size_min - 1e-5..=1.0 + 1e-5).contains(&eased_size),
                    "mote {index} eased size {eased_size} out of bounds at t={t}"
                );
                for (ch, value) in eased_tint.iter().enumerate() {
                    assert!(
                        value.is_finite() && (-1e-6..=1.0 + 1e-6).contains(value),
                        "mote {index} eased tint ch {ch} {value} out of bounds at t={t}"
                    );
                }
                let legacy = mote_twinkle_tempo(index, t);
                let legacy_size = mote_size_scale_tempo(index, t);
                let legacy_tint = mote_tint_tempo(index, t);
                assert!(
                    (min - 1e-5..=1.0 + 1e-5).contains(&legacy),
                    "mote {index} legacy twinkle {legacy} out of bounds at t={t}"
                );
                assert!(
                    (size_min - 1e-5..=1.0 + 1e-5).contains(&legacy_size),
                    "mote {index} legacy size {legacy_size} out of bounds at t={t}"
                );
                for (ch, value) in legacy_tint.iter().enumerate() {
                    assert!(
                        value.is_finite() && (-1e-6..=1.0 + 1e-6).contains(value),
                        "mote {index} legacy tint ch {ch} {value} out of bounds at t={t}"
                    );
                }
            }
        }
    }

    #[test]
    fn mote_sway_tempo_eased_matches_legacy_at_harmonic_peaks_and_guards_non_finite() {
        let amp = MOTE_SWAY_AMP_M;
        let y_max = amp * MOTE_SWAY_Y_SCALE;
        let pi = std::f32::consts::PI;
        for index in [0usize, 7] {
            let scale = mote_sway_rate_scale(index);
            let base = MOTE_SWAY_RATE_RAD_PER_S * scale;
            let px = hash_unit(index, 0x55_00) * TAU;
            let py = hash_unit(index, 0x56_00) * TAU;
            let pz = hash_unit(index, 0x57_00) * TAU;
            for k in [0.0f32, 1.0] {
                // X harmonic: sin(base * t + px).
                for (label, angle, expected) in [
                    ("peak", FRAC_PI_2, amp),
                    ("trough", 3.0 * FRAC_PI_2, -amp),
                    ("root0", 0.0, 0.0),
                    ("root1", pi, 0.0),
                ] {
                    let t = (angle + TAU * k - px) / base;
                    let eased = mote_sway_tempo_eased(index, t);
                    let legacy = mote_sway_tempo(index, t);
                    assert!(
                        (eased.x - legacy.x).abs() < 1e-5,
                        "mote {index} x {label} k={k} eased {} != legacy {}",
                        eased.x,
                        legacy.x
                    );
                    assert!(
                        (eased.x - expected).abs() < 1e-5,
                        "mote {index} x {label} k={k} eased {} should be {expected}",
                        eased.x
                    );
                }
                // Y harmonic: sin(0.8 * base * t + py) * MOTE_SWAY_Y_SCALE.
                let y_rate = 0.8 * base;
                for (label, angle, expected) in [
                    ("peak", FRAC_PI_2, y_max),
                    ("trough", 3.0 * FRAC_PI_2, -y_max),
                    ("root0", 0.0, 0.0),
                    ("root1", pi, 0.0),
                ] {
                    let t = (angle + TAU * k - py) / y_rate;
                    let eased = mote_sway_tempo_eased(index, t);
                    let legacy = mote_sway_tempo(index, t);
                    assert!(
                        (eased.y - legacy.y).abs() < 1e-5,
                        "mote {index} y {label} k={k} eased {} != legacy {}",
                        eased.y,
                        legacy.y
                    );
                    assert!(
                        (eased.y - expected).abs() < 1e-5,
                        "mote {index} y {label} k={k} eased {} should be {expected}",
                        eased.y
                    );
                }
                // Z harmonic: cos(1.1 * base * t + pz).
                let z_rate = 1.1 * base;
                for (label, angle, expected) in [
                    ("peak", 0.0, amp),
                    ("trough", pi, -amp),
                    ("root0", FRAC_PI_2, 0.0),
                    ("root1", 3.0 * FRAC_PI_2, 0.0),
                ] {
                    let t = (angle + TAU * k - pz) / z_rate;
                    let eased = mote_sway_tempo_eased(index, t);
                    let legacy = mote_sway_tempo(index, t);
                    assert!(
                        (eased.z - legacy.z).abs() < 1e-5,
                        "mote {index} z {label} k={k} eased {} != legacy {}",
                        eased.z,
                        legacy.z
                    );
                    assert!(
                        (eased.z - expected).abs() < 1e-5,
                        "mote {index} z {label} k={k} eased {} should be {expected}",
                        eased.z
                    );
                }
                // Shoulder: easing overtakes the raw sine on the upper half
                // of the rise while staying inside the amplitude bound.
                let shoulder_t = (pi * 0.25 + TAU * k - px) / base;
                let eased = mote_sway_tempo_eased(index, shoulder_t);
                let legacy = mote_sway_tempo(index, shoulder_t);
                assert!(
                    eased.x > legacy.x,
                    "mote {index} k={k} eased shoulder x {} should exceed legacy {}",
                    eased.x,
                    legacy.x
                );
                assert!(
                    eased.x <= amp + 1e-5,
                    "mote {index} k={k} eased shoulder x {} exceeds {amp}",
                    eased.x
                );
            }
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    mote_sway_tempo_eased(index, bad),
                    Vec3::ZERO,
                    "mote {index} eased sway at bad t={bad} should be zero"
                );
            }
        }

        for index in [0usize, 3, 7, 17, MOTE_COUNT - 1] {
            for step in 0..=600 {
                let t = 120.0 * step as f32 / 600.0;
                let s = mote_sway_tempo_eased(index, t);
                assert!(
                    s.is_finite(),
                    "mote {index} eased sway at t={t} not finite: {s:?}"
                );
                assert!(
                    s.x.abs() <= amp + 1e-6,
                    "mote {index} eased sway x {} at t={t}",
                    s.x
                );
                assert!(
                    s.z.abs() <= amp + 1e-6,
                    "mote {index} eased sway z {} at t={t}",
                    s.z
                );
                assert!(
                    s.y.abs() <= y_max + 1e-6,
                    "mote {index} eased sway y {} at t={t}",
                    s.y
                );
                let again = mote_sway_tempo_eased(index, t);
                assert_eq!(s.x.to_bits(), again.x.to_bits());
                assert_eq!(s.y.to_bits(), again.y.to_bits());
                assert_eq!(s.z.to_bits(), again.z.to_bits());
            }
        }
    }

    #[test]
    fn mote_gust_eased_matches_legacy_at_harmonic_peaks_and_guards_non_finite() {
        let amp = MOTE_GUST_AMP_M;
        let y_max = amp * MOTE_GUST_Y_FACTOR;
        let z_max = amp * MOTE_GUST_Z_FACTOR;
        let rate = MOTE_GUST_RAD_PER_S;
        let pi = std::f32::consts::PI;
        for k in [0.0f32, 1.0] {
            // X harmonic: sin(p).
            for (label, angle, expected) in [
                ("peak", FRAC_PI_2, amp),
                ("trough", 3.0 * FRAC_PI_2, -amp),
                ("root0", 0.0, 0.0),
                ("root1", pi, 0.0),
            ] {
                let t = (angle + TAU * k) / rate;
                let eased = mote_gust_eased(t);
                let legacy = mote_gust(t);
                assert!(
                    (eased.x - legacy.x).abs() < 1e-5,
                    "gust x {label} k={k} eased {} != legacy {}",
                    eased.x,
                    legacy.x
                );
                assert!(
                    (eased.x - expected).abs() < 1e-5,
                    "gust x {label} k={k} eased {} should be {expected}",
                    eased.x
                );
            }
            // Y harmonic: sin(2p + 0.7) * MOTE_GUST_Y_FACTOR.
            for (label, angle, expected) in [
                ("peak", FRAC_PI_2, y_max),
                ("trough", 3.0 * FRAC_PI_2, -y_max),
                ("root0", 0.0, 0.0),
                ("root1", pi, 0.0),
            ] {
                let t = ((angle + TAU * k - 0.7) * 0.5) / rate;
                let eased = mote_gust_eased(t);
                let legacy = mote_gust(t);
                assert!(
                    (eased.y - legacy.y).abs() < 1e-5,
                    "gust y {label} k={k} eased {} != legacy {}",
                    eased.y,
                    legacy.y
                );
                assert!(
                    (eased.y - expected).abs() < 1e-5,
                    "gust y {label} k={k} eased {} should be {expected}",
                    eased.y
                );
            }
            // Z harmonic: sin(3p + 1.9) * MOTE_GUST_Z_FACTOR.
            for (label, angle, expected) in [
                ("peak", FRAC_PI_2, z_max),
                ("trough", 3.0 * FRAC_PI_2, -z_max),
                ("root0", 0.0, 0.0),
                ("root1", pi, 0.0),
            ] {
                let t = ((angle + TAU * k - 1.9) / 3.0) / rate;
                let eased = mote_gust_eased(t);
                let legacy = mote_gust(t);
                assert!(
                    (eased.z - legacy.z).abs() < 1e-5,
                    "gust z {label} k={k} eased {} != legacy {}",
                    eased.z,
                    legacy.z
                );
                assert!(
                    (eased.z - expected).abs() < 1e-5,
                    "gust z {label} k={k} eased {} should be {expected}",
                    eased.z
                );
            }
            // Shoulder: eased gust x overtakes the raw sine at p = PI/4.
            let shoulder_t = (pi * 0.25 + TAU * k) / rate;
            let eased = mote_gust_eased(shoulder_t);
            let legacy = mote_gust(shoulder_t);
            assert!(
                eased.x > legacy.x,
                "gust k={k} eased shoulder x {} should exceed legacy {}",
                eased.x,
                legacy.x
            );
            assert!(
                eased.x <= amp + 1e-5,
                "gust k={k} eased shoulder x {} exceeds {amp}",
                eased.x
            );
        }

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                mote_gust_eased(bad),
                Vec3::ZERO,
                "eased gust at bad t={bad} should be zero"
            );
        }

        let period = TAU / rate;
        for t in [0.0f32, 0.7, 3.3, 11.1] {
            let shifted = mote_gust_eased(t + period);
            assert!(
                (shifted - mote_gust_eased(t)).length() < 1e-4,
                "eased gust not periodic at t={t}: {shifted:?} vs {:?}",
                mote_gust_eased(t)
            );
        }

        for step in 0..=1000 {
            let t = 200.0 * step as f32 / 1000.0;
            let g = mote_gust_eased(t);
            assert!(g.is_finite(), "eased gust not finite at t={t}: {g:?}");
            assert!(g.x.abs() <= amp + 1e-6, "eased gust x {} at t={t}", g.x);
            assert!(g.y.abs() <= y_max + 1e-6, "eased gust y {} at t={t}", g.y);
            assert!(g.z.abs() <= z_max + 1e-6, "eased gust z {} at t={t}", g.z);
            let again = mote_gust_eased(t);
            assert_eq!(g.x.to_bits(), again.x.to_bits());
            assert_eq!(g.y.to_bits(), again.y.to_bits());
            assert_eq!(g.z.to_bits(), again.z.to_bits());
        }
    }

    #[test]
    fn mote_position_tempo_eased_wraps_fades_and_matches_formula() {
        let indices = [0usize, 5, 17, MOTE_COUNT - 1];
        let cameras = [Vec3::ZERO, Vec3::new(3.0, -1.0, 2.5), Vec3::NAN];
        let times = [0.0f32, 0.7, 5.0, f32::NAN, -2.0];
        for index in indices {
            for camera in cameras {
                let cam = if camera.is_finite() {
                    camera
                } else {
                    Vec3::ZERO
                };
                for t in times {
                    let t_s = if t.is_finite() { t.max(0.0) } else { 0.0 };
                    let raw = mote_offset(index)
                        + MOTE_DRIFT_MPS * (t_s * mote_drift_scale(index))
                        + mote_sway_tempo_eased(index, t_s)
                        + mote_gust_eased(t_s);
                    let expected = Vec3::new(
                        wrap_axis(raw.x, cam.x, MOTE_BOX_HALF.x),
                        wrap_axis(raw.y, cam.y, MOTE_BOX_HALF.y),
                        wrap_axis(raw.z, cam.z, MOTE_BOX_HALF.z),
                    );
                    let expected_alpha = mote_alpha((expected - cam).length());
                    let (p, a) = mote_position_tempo_eased(index, camera, t);
                    assert!(
                        p.is_finite() && a.is_finite(),
                        "mote {index} camera {camera:?} t={t} not finite: {p:?}, {a}"
                    );
                    assert!(
                        (0.0..=1.0).contains(&a),
                        "mote {index} camera {camera:?} t={t} alpha {a} out of range"
                    );
                    assert!(
                        (p - expected).length() < 1e-4,
                        "mote {index} camera {camera:?} t={t}: {p:?} != expected {expected:?}"
                    );
                    assert!(
                        (a - expected_alpha).abs() < 1e-5,
                        "mote {index} camera {camera:?} t={t} alpha {a} != expected {expected_alpha}"
                    );
                    assert!(
                        (p.x - cam.x).abs() <= MOTE_BOX_HALF.x + 1e-3,
                        "mote {index} t={t} x off box: {p:?} vs cam {cam:?}"
                    );
                    assert!(
                        (p.y - cam.y).abs() <= MOTE_BOX_HALF.y + 1e-3,
                        "mote {index} t={t} y off box: {p:?} vs cam {cam:?}"
                    );
                    assert!(
                        (p.z - cam.z).abs() <= MOTE_BOX_HALF.z + 1e-3,
                        "mote {index} t={t} z off box: {p:?} vs cam {cam:?}"
                    );
                    let (p_again, a_again) = mote_position_tempo_eased(index, camera, t);
                    assert_eq!(p.x.to_bits(), p_again.x.to_bits());
                    assert_eq!(p.y.to_bits(), p_again.y.to_bits());
                    assert_eq!(p.z.to_bits(), p_again.z.to_bits());
                    assert_eq!(a.to_bits(), a_again.to_bits());
                }
                // Non-finite and negative times both clamp to t = 0.
                let (p0, a0) = mote_position_tempo_eased(index, camera, 0.0);
                let (p_nan, a_nan) = mote_position_tempo_eased(index, camera, f32::NAN);
                let (p_neg, a_neg) = mote_position_tempo_eased(index, camera, -2.0);
                assert_eq!(p_nan.x.to_bits(), p0.x.to_bits());
                assert_eq!(p_nan.y.to_bits(), p0.y.to_bits());
                assert_eq!(p_nan.z.to_bits(), p0.z.to_bits());
                assert_eq!(a_nan.to_bits(), a0.to_bits());
                assert_eq!(p_neg.x.to_bits(), p0.x.to_bits());
                assert_eq!(p_neg.y.to_bits(), p0.y.to_bits());
                assert_eq!(p_neg.z.to_bits(), p0.z.to_bits());
                assert_eq!(a_neg.to_bits(), a0.to_bits());
            }
        }

        // Legacy raw helper still returns its raw-phase result at t = 0.7.
        let camera = Vec3::new(1.0, 2.0, -3.0);
        let t = 0.7f32;
        for index in [0usize, 5, 17] {
            let raw = mote_offset(index)
                + MOTE_DRIFT_MPS * (t * mote_drift_scale(index))
                + mote_sway_tempo(index, t)
                + mote_gust(t);
            let expected = Vec3::new(
                wrap_axis(raw.x, camera.x, MOTE_BOX_HALF.x),
                wrap_axis(raw.y, camera.y, MOTE_BOX_HALF.y),
                wrap_axis(raw.z, camera.z, MOTE_BOX_HALF.z),
            );
            let (p, a) = mote_position_tempo(index, camera, t);
            assert!(
                (p - expected).length() < 1e-4,
                "legacy mote {index} at t={t}: {p:?} != expected {expected:?}"
            );
            let expected_alpha = mote_alpha((p - camera).length());
            assert!(
                (a - expected_alpha).abs() < 1e-5,
                "legacy mote {index} alpha {a} != expected {expected_alpha}"
            );
        }

        // Determinism and bounds sweep over the whole pool.
        for index in 0..MOTE_COUNT {
            for step in 0..=160 {
                let t = 80.0 * step as f32 / 160.0;
                let (p, a) = mote_position_tempo_eased(index, camera, t);
                assert!(
                    p.is_finite() && a.is_finite(),
                    "mote {index} at t={t} not finite: {p:?}, {a}"
                );
                assert!(
                    (0.0..=1.0).contains(&a),
                    "mote {index} at t={t} alpha {a} out of range"
                );
                assert!(
                    (p.x - camera.x).abs() <= MOTE_BOX_HALF.x + 1e-3,
                    "mote {index} at t={t} x off box: {p:?}"
                );
                assert!(
                    (p.y - camera.y).abs() <= MOTE_BOX_HALF.y + 1e-3,
                    "mote {index} at t={t} y off box: {p:?}"
                );
                assert!(
                    (p.z - camera.z).abs() <= MOTE_BOX_HALF.z + 1e-3,
                    "mote {index} at t={t} z off box: {p:?}"
                );
                let (p_again, a_again) = mote_position_tempo_eased(index, camera, t);
                assert_eq!(p.x.to_bits(), p_again.x.to_bits());
                assert_eq!(p.y.to_bits(), p_again.y.to_bits());
                assert_eq!(p.z.to_bits(), p_again.z.to_bits());
                assert_eq!(a.to_bits(), a_again.to_bits());
            }
        }
    }
}
