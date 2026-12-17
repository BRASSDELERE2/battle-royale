//! Voxel world rendering: deterministic map, greedy meshing with baked
//! per-vertex AO, quality presets, built-in AA modes (SMAA/TAA/FXAA/CAS).
//!
//! Wiring (see the module wiring block in `main.rs`): `render::install(&mut app);`
//!
//! Public surface for other client modules:
//! - [`WorldGrid`] resource (`Arc<VoxelGrid>`) — inserted by [`install`],
//!   available immediately. **Gameplay agent: look for `WorldGrid`.**
//!   SWAP POINT: when the merged shared map lands, replace
//!   `build_render_map()` with the shared loader; `WorldGrid` and the
//!   mesher signature stay the same.
//! - [`ChunkMaterial`] resource (`Handle<StandardMaterial>`, one shared
//!   material, roughness 1 / metallic 0) — inserted at Startup.
//! - [`QualitySettings`] resource: `{ preset, aa_mode, render_scale, .. }`.
//! - [`RenderStats`] resource: chunk / vertex / index totals (logged).
//! - [`AaMode`] enum: `Off | Smaa | Taa | Fxaa`.
//! - Palette constants `PAL_*` / [`PALETTE_NAMES`] (index 0 = empty).
//!
//! Keys: F2 cycle quality preset, F3 cycle AA mode, F4 toggle CAS
//! sharpening, F5 toggle wireframe, F6 cycle fog density. Each press also
//! shows a brief pooled bottom-centre [`RenderToast`] confirmation line
//! (e.g. `QUALITY HIGH`, `AA TAA`, `CAS ON`, `WIREFRAME ON`, `FOG DENSE`)
//! for [`RENDER_TOAST_S`] seconds, stacked above the audio and screenshot
//! toasts. Each setting kind has its own readable text tint
//! ([`render_toast_tint_rgb`]: gold quality, cyan AA, green CAS, magenta
//! wireframe, pale-blue fog; unknown/empty text stays white). The toast fades
//! out over its last [`RENDER_TOAST_FADE_S`] seconds along a cubic smoothstep
//! via the pure guarded runtime helpers [`render_toast_alpha_eased`] and
//! [`render_toast_pulse_alpha_breath_eased`] (zero velocity at the start and
//! end of the fade tail, same hold/midpoint/endpoints as the legacy linear
//! [`render_toast_alpha`] / [`render_toast_pulse_alpha`], which stay
//! unchanged for compatibility/tests) with a gentle breathing alpha pulse
//! ([`render_toast_pulse_alpha_breath_eased`]: its `sin` breathing phase is
//! shaped by a cubic smoothstep with zero slope at crest and trough, easing
//! between [`RENDER_TOAST_PULSE_MIN`] and `1.0` at
//! [`RENDER_TOAST_PULSE_RAD_PER_S`]; the legacy raw-phase
//! [`render_toast_pulse_alpha_eased`] also stays unchanged for
//! compatibility/tests).
//! The tint also gently brightens toward white in sync with the pulse via
//! [`render_toast_tint_at_eased`] ([`RENDER_TOAST_TINT_CREST_PULL`] = 0.35:
//! base kind colour unchanged at the trough, 35% lighter toward white at the
//! crest, smoothstep-eased so the tint settles at crest and trough with zero
//! slope; the raw-phase [`render_toast_tint_at`] stays unchanged for
//! compatibility/tests; non-finite time returns the base tint).
//! Its font size also pops at arm time, from the 18 px base
//! ([`RENDER_TOAST_BASE_FONT_PX`]) up to 21.96 px (factor 1.22,
//! [`RENDER_TOAST_POP_SCALE_AMP`]), settling back to 18 px over
//! [`RENDER_TOAST_POP_S`]. The live toast system uses the pure guarded eased
//! quadratic helper [`render_toast_font_size_eased`] (`18 * (1 + 0.22 * t^2)`
//! for normalized remaining pop `t`): same arm peak and resting size as
//! [`render_toast_font_size`], but a faster initial settle and zero slope at
//! the end of the pop window (strictly below the legacy linear curve inside
//! it). The legacy linear helper stays unchanged for compatibility/tests.
//! The toast also slides up into place at arm time via the pure guarded
//! eased helper [`render_toast_slide_px_eased`]: at arm
//! (`timer = RENDER_TOAST_S`) it starts [`RENDER_TOAST_SLIDE_PX`] (8 px)
//! below its resting position and settles quadratically up to 0 over
//! [`RENDER_TOAST_POP_S`] (0.24 s, `8 * (1 - t)^2`), written to the node's
//! `UiTransform.translation` y as `+slide` (positive = downward because
//! screen Y grows downward); non-finite or settled timers return 0 px,
//! bounded `0.0..=RENDER_TOAST_SLIDE_PX`, matching arm/rest endpoints of the
//! unchanged legacy [`render_toast_slide_px`] while sitting strictly inside
//! it (smaller slide) mid-window. During the final fade tail
//! the toast also drifts upward by up to [`RENDER_TOAST_EXIT_PX`] (6 px) as
//! it fades out via the pure guarded cubic smoothstep helper
//! [`render_toast_exit_px_eased`] (0 while `timer >= RENDER_TOAST_FADE_S`,
//! eased to 6 px at `timer <= 0` with zero slope at both ends of the tail,
//! composed with the arm slide as `slide - exit` so positive Y stays
//! downward). During those final [`RENDER_TOAST_FADE_S`] seconds its font
//! size also recedes by up to [`RENDER_TOAST_EXIT_SHRINK_FRAC`] (12%, so
//! 18 px becomes 15.84 px) along the same cubic smoothstep via the pure
//! guarded [`render_toast_exit_shrink_scale_eased`] multiplier composed with
//! the unchanged [`render_toast_font_size_eased`] pop, in sync with the
//! upward exit float and fade. The legacy linear [`render_toast_exit_px`]
//! and [`render_toast_exit_shrink_scale`] helpers stay unchanged for
//! compatibility/tests.
//! Env `AA_TEST=1` adds the AA test geometry (see `spawn_aa_test_geometry`).
//!
//! Bevy 0.20.1 APIs used here were verified against the local registry
//! sources (bevy_anti_alias-0.20.1 smaa/taa/fxaa/CAS `mod.rs`, the
//! `examples/3d/anti_aliasing.rs` example, bevy_render `settings.rs`
//! `unpack_into` (RenderAdapterInfo is inserted into the *main* world),
//! bevy_light `DirectionalLightShadowMap` (dynamic resource) and
//! `CascadeShadowConfigBuilder`, bevy_window `WindowResolution`
//! scale-factor override, bevy_pbr `wireframe::{WireframePlugin,
//! WireframeConfig}`, `fog::{DistanceFog, FogFalloff}`).
//!
//! Limits (plan 7B follow-ups, DECISIONS.md + docs/FSR_SPIKE.md): FSR
//! temporal upscaling, CMAA2 and frame generation are NOT implemented —
//! built-in SMAA/TAA/FXAA/CAS only. Render scale uses
//! `MainPassResolutionOverride` with the TAA resolve as the temporal
//! upscaler (see `apply_preset_side_effects`). TAA history reset is
//! internal to Bevy (`TemporalAntiAliasing::reset`, auto-cleared).
//!
//! Post (graphics #4, applied in `apply_quality_to_cameras`): plan rule
//! Low/Medium = no optional post FX, High = Bloom only (HDR-thresholded,
//! see `bloom_for_preset`) plus a subtle built-in vignette; CAS strength
//! scales with render-scale through the eased runtime helper
//! `cas_strength_for_render_scale_eased` (F4 opt-in, default off; the
//! legacy linear `cas_strength_for_render_scale` stays for
//! compatibility/tests); X1's tonemapping/exposure pin (TonyMcMapface, EV100
//! 9.7) is kept as-is and built on with 1.10 post-saturation grading
//! (same pass, no extra cost). `BR_PRESET=low|medium|high` forces the
//! preset for screenshot/bench captures, `BR_AA=` still overrides AA.
//!
//! Breathing daylight (graphics polish): the runtime sun and ambient sky-fill
//! tints drift slowly through pure guarded smoothstep-eased helpers
//! [`sun_color_at_eased`] and [`ambient_color_at_eased`] (rates
//! [`SUN_LIGHT_BREATH_RAD_PER_S`] ~17 s and
//! [`AMBIENT_LIGHT_BREATH_RAD_PER_S`] ~23 s, incommensurate so warmth drifts
//! against the sky fill); the legacy raw [`sun_color_at`] /
//! [`ambient_color_at`] helpers stay unchanged for compatibility/tests. The
//! cubic smoothstep gives zero slope at the warm/cool extremes and faster
//! movement through the shoulders while matching legacy at crest/trough/zero
//! crossings. Amplitudes are subtle and the midpoint of each cool/warm pair
//! equals the legacy static tint ([`sun_color`] / [`ambient_color`]);
//! non-finite time falls back to the base tint. The `breathe_daylight` Update
//! system writes only the colours every frame (after
//! `apply_preset_side_effects`), never illuminance, shadows, brightness, or
//! transforms. Zero preset dependence (identical on Low/Medium/High so F2
//! does not pop) and negligible frame cost; the sky dome keeps its
//! startup-baked static base tint.
//!
//! Breathing fog span (graphics polish): the linear distance-fog range drifts
//! slowly through pure guarded smoothstep-eased helpers
//! [`fog_breath_scale_eased`] and [`fog_breath_span_eased`] at
//! [`FOG_BREATH_RAD_PER_S`] (~20 s period, distinct from the daylight
//! sun/ambient rates), scaling both endpoints together by a subtle plus/minus
//! [`FOG_BREATH_AMP`] (1.5%) around the base span so the fog gently clears
//! and pulls in; the legacy raw [`fog_breath_scale`] / [`fog_breath_span`]
//! helpers stay unchanged for compatibility/tests. The cubic smoothstep gives
//! zero slope at the clear/dense extremes and faster movement through the
//! shoulders while matching legacy at crest/trough/zero crossings. Non-finite
//! time, start, or end falls back to the sanitised base span. Synced to the
//! same tempo, [`fog_color_at_eased`] breathes a subtle haze tint between
//! [`FOG_TINT_COOL_RGB`] (trough: denser and cooler/bluer) and
//! [`FOG_TINT_WARM_RGB`] (crest: clearer and slightly warmer); the legacy raw
//! [`fog_color_at`] stays unchanged for compatibility/tests. The midpoint of
//! the two equals the legacy static base fog colour (0.72, 0.80, 0.90), and
//! non-finite time falls back to that base tint. The `breathe_fog` Update
//! system overlays both the linear fog span and the synced subtle fog tint
//! every frame (after `apply_quality_to_cameras`), writing only the linear
//! falloff span and fog colour while leaving all other camera/fog settings
//! untouched and leaving non-linear falloffs unchanged. Zero preset dependence
//! (F6 base spans come from `QualitySettings::fog_falloff` and are never
//! modified by the breath).

use std::sync::Arc;

use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::anti_alias::fxaa::Fxaa;
use bevy::anti_alias::smaa::Smaa;
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::asset::RenderAssetUsages;
use bevy::camera::{ClearColorConfig, Exposure, MainPassResolutionOverride};
use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass};
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, GlobalAmbientLight};
use bevy::log::{info, warn};
use bevy::mesh::Indices;
use bevy::pbr::wireframe::{WireframeConfig, WireframePlugin};
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::post_process::effect_stack::Vignette;
use bevy::prelude::*;
use bevy::render::camera::{MipBias, TemporalJitter};
use bevy::render::render_resource::PrimitiveTopology;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::view::{ColorGrading, Tonemapping};
use bevy::window::PrimaryWindow;
use glam::{IVec3, Vec3};
use shared::config::QualityPreset;
use shared::{CHUNK_SIZE, VOXEL_SIZE, VoxelGrid};

// ---------------------------------------------------------------------------
// Palette (32 entries, index 0 = empty). Code constants, not assets.
// Rules: ids are shared gameplay/surface ids (see shared::voxel::build_test_map:
// 1 floor, 2 plateau, 3 cover, 4 stairs, 5 tower, 6 platform, 7 ruins, 8 pillar);
// RGB here is the ONLY visual source (shared carries no colours) and is tuned
// for that reading. Neighbouring structural ids must differ in luminance or
// hue far enough to read at distance/fog: stone mid blue-grey vs stone_dark
// dark; sandstone saturated warm vs sand pale; wood_plank light warm vs
// wood_dark dark brown; dirt red-brown vs grass green. Per-voxel richness is
// baked vertex colour only (see `detail_multiplier`) — no texture assets.
// ---------------------------------------------------------------------------

#[allow(dead_code)] // public palette API for other client modules (gameplay agent)
pub const PALETTE_NAMES: [&str; 32] = [
    "empty",         // 0
    "grass",         // 1
    "dirt",          // 2
    "stone",         // 3
    "stone_dark",    // 4
    "sandstone",     // 5
    "sand",          // 6
    "wood_plank",    // 7
    "wood_dark",     // 8
    "trunk",         // 9
    "leaf",          // 10
    "brick",         // 11
    "roof_red",      // 12
    "roof_blue",     // 13
    "concrete",      // 14
    "arena_floor",   // 15
    "arena_line",    // 16
    "hazard_yellow", // 17
    "metal",         // 18
    "ice",           // 19
    "snow",          // 20
    "black",         // 21
    "white",         // 22
    "red",           // 23
    "orange",        // 24
    "yellow",        // 25
    "green",         // 26
    "cyan",          // 27
    "blue",          // 28
    "purple",        // 29
    "pink",          // 30
    "brown",         // 31
];

/// sRGB bytes per palette index (index 0 unused).
pub const PALETTE_RGB: [[u8; 3]; 32] = [
    [0, 0, 0],
    [94, 164, 62],   // grass: deep ground green, well below dirt in G/R balance
    [126, 86, 54],   // dirt: red-brown (spawn plateau reads as a dirt patch)
    [124, 128, 136], // stone: mid blue-grey cover
    [72, 78, 90],    // stone_dark: clearly darker stairs/ramp than stone
    [200, 166, 106], // sandstone: saturated warm towers, vs pale sand below
    [228, 212, 162], // sand: pale platforms/step tops, vs sandstone above
    [178, 136, 82],  // wood_plank: light warm ruins, vs dirt and wood_dark
    [94, 64, 38],    // wood_dark: dark pillars/trims
    [84, 58, 36],    // trunk
    [56, 118, 44],   // leaf: darker than grass so canopies read above ground
    [156, 76, 64],   // brick
    [168, 52, 52],   // roof_red
    [58, 82, 160],   // roof_blue
    [176, 178, 180], // concrete: light neutral, vs blue-grey stone/metal
    [90, 92, 104],   // arena_floor
    [238, 238, 238], // arena_line
    [240, 196, 40],  // hazard_yellow
    [166, 176, 194], // metal: brighter cool steel (hue separates it from concrete)
    [156, 214, 242], // ice: saturated pale cyan; opaque in the single chunk material (no map uses it yet — see create_chunk_material)
    [242, 245, 248], // snow
    [24, 24, 28],    // black
    [245, 245, 245], // white
    [205, 52, 52],   // red
    [232, 130, 44],  // orange
    [242, 205, 52],  // yellow
    [62, 168, 80],   // green
    [64, 196, 216],  // cyan
    [70, 130, 215],  // blue: procedural-map water (only id-28 user)
    [140, 84, 200],  // purple
    [238, 140, 190], // pink
    [122, 84, 58],   // brown
];

pub const PAL_GRASS: u8 = 1;
pub const PAL_DIRT: u8 = 2;
pub const PAL_STONE: u8 = 3;
pub const PAL_STONE_DARK: u8 = 4;
pub const PAL_SANDSTONE: u8 = 5;
pub const PAL_SAND: u8 = 6;
pub const PAL_WOOD_PLANK: u8 = 7;
pub const PAL_WOOD_DARK: u8 = 8;
pub const PAL_TRUNK: u8 = 9;
pub const PAL_LEAF: u8 = 10;
pub const PAL_BRICK: u8 = 11;
pub const PAL_ROOF_RED: u8 = 12;
pub const PAL_ROOF_BLUE: u8 = 13;
pub const PAL_CONCRETE: u8 = 14;
pub const PAL_ARENA_FLOOR: u8 = 15;
pub const PAL_ARENA_LINE: u8 = 16;
pub const PAL_HAZARD: u8 = 17;
#[allow(dead_code)] // public palette API for other client modules
pub const PAL_METAL: u8 = 18;
#[allow(dead_code)]
pub const PAL_ICE: u8 = 19;
#[allow(dead_code)]
pub const PAL_SNOW: u8 = 20;
pub const PAL_BLACK: u8 = 21;
pub const PAL_WHITE: u8 = 22;
#[allow(dead_code)]
pub const PAL_RED: u8 = 23;
pub const PAL_CYAN: u8 = 27;
#[allow(dead_code)]
pub const PAL_MAGENTA: u8 = 30; // pink doubles as respawn-cut marker

fn palette_linear(idx: u8) -> [f32; 3] {
    let rgb = PALETTE_RGB[(idx as usize).min(31)];
    [
        (rgb[0] as f32 / 255.0).powf(2.2),
        (rgb[1] as f32 / 255.0).powf(2.2),
        (rgb[2] as f32 / 255.0).powf(2.2),
    ]
}

/// Deterministic integer hash to `[0, 1)`: stable across runs/platforms (no
/// RNG state, no clock), salted per use so value/chroma fields decorrelate.
fn hash01(x: i32, y: i32, z: i32, salt: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31b)
        ^ salt.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 13)).wrapping_mul(0x1656_67b1);
    h ^= h >> 16;
    ((h >> 8) as f32) / 16_777_216.0
}

/// `(value amplitude, chroma amplitude)` of baked detail per palette class.
/// Organic surfaces get the strongest mottling; stone/concrete less; accents,
/// lines and near-black/white palettes least (avoids sparkle/clown noise).
fn variation_strengths(pal: u8) -> (f32, f32) {
    match pal {
        PAL_GRASS | PAL_DIRT | PAL_SANDSTONE | PAL_SAND | PAL_LEAF => (0.30, 0.14),
        PAL_WOOD_PLANK | PAL_WOOD_DARK | PAL_TRUNK | PAL_BRICK | PAL_ROOF_RED | PAL_ROOF_BLUE
        | 31 => (0.20, 0.09), // 31 = brown (no PAL_* constant)
        PAL_STONE | PAL_STONE_DARK | PAL_CONCRETE | PAL_ARENA_FLOOR => (0.14, 0.04),
        _ => (0.07, 0.03),
    }
}

/// Per-vertex baked detail multiplier (around 1.0) for a face corner at
/// global voxel-grid position `pos` (the geometric corner point, not the
/// corner voxel). Hashing the shared corner *point* makes adjacent quads —
/// and adjacent chunks — agree at shared points, so there are no colour
/// seams. The coarse field is constant over 4-voxel (1 m) blocks, the fine
/// field is per point; both interpolate across a greedy quad, so large
/// merged faces get soft mottling (never TV static at distance) while small
/// faces resolve per-voxel/per-face. Amplitudes are sized for that worst
/// case: a 32-voxel ground quad still shows a clear corner-to-corner
/// gradient at the spawn view. Baked once at mesh time: zero per-frame
/// GPU/CPU cost and greedy quad/index counts are unchanged.
fn detail_multiplier(pos: IVec3, pal: u8) -> [f32; 3] {
    let (value_amp, chroma_amp) = variation_strengths(pal);
    // Coarse salt tuned so the 20-32 voxel spawn-area quads do not land on
    // near-equal corner pairs (the salt-0x51ab draw left the spawn dirt
    // foreground flat); the field distribution itself is salt-invariant.
    let coarse = hash01(
        pos.x.div_euclid(4),
        pos.y.div_euclid(4),
        pos.z.div_euclid(4),
        0xb797,
    );
    let fine = hash01(pos.x, pos.y, pos.z, 0x37c5);
    let v = 1.0 + (coarse - 0.5) * value_amp + (fine - 0.5) * value_amp * 0.55;
    let r = v * (1.0 + (hash01(pos.x, pos.y, pos.z, 0x9e37) - 0.5) * chroma_amp);
    let b = v * (1.0 + (hash01(pos.x, pos.y, pos.z, 0x85eb) - 0.5) * chroma_amp);
    [
        r.clamp(0.80, 1.20),
        v.clamp(0.80, 1.20),
        b.clamp(0.80, 1.20),
    ]
}

// ---------------------------------------------------------------------------
// Resources
// ---------------------------------------------------------------------------

/// The static voxel world. Gameplay/collision code should read the grid
/// from here (`WorldGrid(pub Arc<VoxelGrid>)`).
#[derive(Resource, Clone)]
pub struct WorldGrid(pub Arc<VoxelGrid>);

impl WorldGrid {
    pub fn get(&self) -> &VoxelGrid {
        &self.0
    }
}

/// Handle to the ONE shared chunk material (roughness 1, metallic 0,
/// vertex colours carry palette * AO * face shade).
#[derive(Resource, Clone)]
pub struct ChunkMaterial(pub Handle<StandardMaterial>);

/// Anti-aliasing mode applied to Camera3d entities. Only one at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AaMode {
    #[default]
    Off,
    /// AMD FSR1 EASU spatial upscale (fsr1.rs; gated, non-temporal).
    Fsr1,
    Smaa,
    Taa,
    Fxaa,
}

impl AaMode {
    pub fn next(self) -> Self {
        match self {
            AaMode::Off => AaMode::Fsr1,
            AaMode::Fsr1 => AaMode::Smaa,
            AaMode::Smaa => AaMode::Taa,
            AaMode::Taa => AaMode::Fxaa,
            AaMode::Fxaa => AaMode::Off,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            AaMode::Off => "Off",
            AaMode::Fsr1 => "Fsr1",
            AaMode::Smaa => "Smaa",
            AaMode::Taa => "Taa",
            AaMode::Fxaa => "Fxaa",
        }
    }
}

/// Default AA mode per preset (task spec): Low=Smaa, Medium=Taa, High=Taa.
pub fn default_aa_for_preset(p: QualityPreset) -> AaMode {
    match p {
        QualityPreset::Low => AaMode::Smaa,
        QualityPreset::Medium | QualityPreset::High => AaMode::Taa,
    }
}

/// Post-processing per preset (graphics #4; plan post-FX rule: Low/Medium
/// get NO optional post FX, High gets Bloom only, plus the subtle built-in
/// vignette below on High). Tonemapping/exposure are NOT optional post FX:
/// X1 (#16) already pins TonyMcMapface + EV100 9.7 in
/// `apply_quality_to_cameras` on every preset (no extra pass) — this module
/// builds on that pin and only adds the saturation grading below.
///
/// Bloom (High only): HDR-thresholded so sunlit diffuse voxels and sky do
/// not glow. Threshold is in pre-tonemap HDR units (exposure-scaled
/// lighting, see bevy_pbr `pbr_functions.wesl`); sunlit snow/white top
/// faces sit around ~1-2, so 2.0 keeps ordinary terrain out and only
/// genuine HDR emitters (muzzle flash, tracers, emissive markers) bloom.
/// Additive composite is required by Bevy docs when a prefilter is used.
/// Low-frequency boost is cut from `Bloom::NATURAL`'s 0.7 to shrink the
/// wide halo that would otherwise wash the sky.
pub fn bloom_for_preset(p: QualityPreset) -> Option<Bloom> {
    match p {
        QualityPreset::High => Some(Bloom {
            intensity: 0.10,
            low_frequency_boost: 0.35,
            low_frequency_boost_curvature: 0.7,
            high_pass_frequency: 1.0,
            prefilter: BloomPrefilter {
                threshold: 2.0,
                threshold_softness: 0.25,
            },
            composite_mode: BloomCompositeMode::Additive,
            max_mip_dimension: 512,
            scale: Vec2::ONE,
        }),
        QualityPreset::Low | QualityPreset::Medium => None,
    }
}

/// Subtle vignette, High only (same gate as bloom). `Vignette` is the
/// built-in effect-stack component in bevy_post_process 0.20.1
/// (`effect_stack/vignette.rs`): one fullscreen pass in
/// `Core3dSystems::PostProcess` after bloom, before tonemapping, skipped
/// entirely when the component is absent — so Low/Medium pay nothing.
/// Intensity 0.20 / radius 0.90 keeps corners barely shaded; Bevy's
/// default (1.0 / 0.75) would blacken them.
pub fn vignette_for_preset(p: QualityPreset) -> Option<Vignette> {
    match p {
        QualityPreset::High => Some(Vignette {
            intensity: 0.20,
            radius: 0.90,
            smoothness: 1.5,
            ..default()
        }),
        QualityPreset::Low | QualityPreset::Medium => None,
    }
}

/// Post-tonemap saturation boost countering TonyMcMapface's bright-end
/// desaturation on the (typically dimmer/washed) integrated-GPU displays
/// that land on Low. Applied inside the existing tonemapping pass via
/// `ColorGrading.global.post_saturation` — no extra pass on any preset.
/// Uniform across presets so F2 preset cycling does not pop saturation.
pub const POST_SATURATION: f32 = 1.10;

/// CAS sharpening strength tied to render scale: upscaling blur grows as
/// scale drops, so compensation should too. 0.70 -> 0.72 (strong),
/// 0.85 -> 0.36 (moderate), 1.00 -> 0.0 (off: no upscale blur to undo,
/// and CAS extraction also skips strength 0). Only applies when the user
/// enables CAS (F4, default off — see `QualitySettings::cas_enabled`), so
/// Low's default frame cost is unchanged.
#[allow(dead_code)] // legacy linear CAS strength curve kept for compatibility and tests; runtime uses cas_strength_for_render_scale_eased
pub fn cas_strength_for_render_scale(render_scale: f32) -> f32 {
    ((1.0 - render_scale.clamp(0.5, 1.0)) * 2.4).clamp(0.0, 0.85)
}

/// CAS sharpening strength tied to render scale, eased with a cubic
/// smoothstep of the normalized legacy strength. Non-finite scales return
/// exactly 0.0 (safe no-sharpening fallback instead of NaN). At native
/// resolution (1.0) the curve has zero slope, so sharpening stays off and
/// grows softly just below 1.0; at aggressive downscales it approaches the
/// same 0.85 cap as the legacy linear `cas_strength_for_render_scale`
/// (0.70 -> ~0.796 vs legacy 0.72, 0.85 -> ~0.328 vs legacy 0.36, 0.95 ->
/// ~0.046 vs legacy 0.12). Bounded to 0.0..=0.85, continuous and
/// non-increasing in `render_scale`. Only applies when the user enables CAS
/// (F4, default off — see `QualitySettings::cas_enabled`), so Low's default
/// frame cost is unchanged.
pub fn cas_strength_for_render_scale_eased(render_scale: f32) -> f32 {
    if !render_scale.is_finite() {
        return 0.0;
    }
    let s = render_scale.clamp(0.5, 1.0);
    let raw = ((1.0 - s) * 2.4).clamp(0.0, 0.85);
    let w = (raw / 0.85).clamp(0.0, 1.0);
    0.85 * w * w * (3.0 - 2.0 * w)
}

pub fn next_preset(p: QualityPreset) -> QualityPreset {
    match p {
        QualityPreset::Low => QualityPreset::Medium,
        QualityPreset::Medium => QualityPreset::High,
        QualityPreset::High => QualityPreset::Low,
    }
}

pub fn preset_name(p: QualityPreset) -> &'static str {
    match p {
        QualityPreset::Low => "Low",
        QualityPreset::Medium => "Medium",
        QualityPreset::High => "High",
    }
}

/// Fog cycle for F6: 0 = preset linear fog, 1 = clearer (pushed out to the
/// far plane), 2 = denser (pulled in). Per-preset spans live in
/// `shared::config::PresetTable` (`fog_start_m`/`fog_end_m`). These base
/// spans are unchanged by the subtle breathing overlay applied per frame by
/// `breathe_fog` via the eased [`fog_breath_span_eased`] (legacy raw
/// [`fog_breath_span`] unchanged), and the synced tint breath (eased
/// [`fog_color_at_eased`], legacy raw [`fog_color_at`] unchanged) never
/// alters them either.
pub const FOG_CYCLE_LEN: usize = 3;

/// Angular rate of the slow breathing fog in radians per second; the shared
/// tempo drives both the span scale and the synced haze tint breath. The
/// legacy raw span breath uses `k = 1 + FOG_BREATH_AMP * sin(t *
/// FOG_BREATH_RAD_PER_S)` and the raw tint breath uses
/// `s = 0.5 + 0.5 * sin(t * FOG_BREATH_RAD_PER_S)`, giving one full cycle
/// roughly every 20.3 seconds (distinct from the daylight sun/ambient rates
/// so the atmosphere drifts independently). Runtime `breathe_fog` uses the
/// cubic-smoothstep-eased helpers built on the same tempo (zero slope at
/// crest/trough); the legacy raw helpers stay unchanged for
/// compatibility/tests.
pub const FOG_BREATH_RAD_PER_S: f32 = 0.31;

/// Fractional amplitude of the breathing fog span: the linear fog range
/// scales by plus/minus 1.5% around its base, subtly clearing (crest) and
/// pulling in (trough) the distance fog.
pub const FOG_BREATH_AMP: f32 = 0.015;

/// Cool trough of the synced fog haze-tint breath (sRGB): at the denser end
/// of the breath the fog reads slightly cooler/bluer.
pub const FOG_TINT_COOL_RGB: [f32; 3] = [0.70, 0.79, 0.92];
/// Warm crest of the synced fog haze-tint breath (sRGB): at the clearer end
/// of the breath the fog reads slightly warmer. Midpoint of cool and warm
/// equals the legacy static base fog colour (0.72, 0.80, 0.90) exactly.
pub const FOG_TINT_WARM_RGB: [f32; 3] = [0.74, 0.81, 0.88];

/// Breathing scale factor for the linear fog span at elapsed time `t`.
/// Legacy raw helper kept unchanged for compatibility/tests; runtime
/// `breathe_fog` uses [`fog_breath_scale_eased`]. Non-finite `t` returns
/// exactly `1.0` (no breath, base span); otherwise
/// `1.0 + FOG_BREATH_AMP * (t * FOG_BREATH_RAD_PER_S).sin()`, bounded in
/// `[1 - FOG_BREATH_AMP, 1 + FOG_BREATH_AMP]` and periodic with period
/// `TAU / FOG_BREATH_RAD_PER_S` (~20.3 s).
#[allow(dead_code)] // legacy raw fog atmosphere helper kept for compatibility and tests; runtime uses fog_breath_scale_eased
pub fn fog_breath_scale(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + FOG_BREATH_AMP * (t * FOG_BREATH_RAD_PER_S).sin()
}

/// Breathing linear fog span derived from `(start, end)` at elapsed time `t`.
/// Legacy raw helper kept unchanged for compatibility/tests; runtime
/// `breathe_fog` uses [`fog_breath_span_eased`]. The base span is sanitised
/// first: non-finite or negative `start` clamps to `0.0`, non-finite or
/// below-start `end` clamps to the sanitised start, so the output is always
/// finite, non-negative, and ordered `start <= end`. Both endpoints then
/// scale together by [`fog_breath_scale`]`(t)`, keeping their ratio and
/// ordering; non-finite `t` returns the sanitised base span unchanged.
#[allow(dead_code)] // legacy raw fog atmosphere helper kept for compatibility and tests; runtime uses fog_breath_span_eased
pub fn fog_breath_span(start: f32, end: f32, t: f32) -> (f32, f32) {
    let base_start = if start.is_finite() {
        start.max(0.0)
    } else {
        0.0
    };
    let base_end = if end.is_finite() {
        end.max(base_start)
    } else {
        base_start
    };
    let k = fog_breath_scale(t);
    (base_start * k, base_end * k)
}

/// Synced breathing fog haze tint at elapsed time `t` seconds: per-channel
/// sRGB lerp between [`FOG_TINT_COOL_RGB`] (trough) and
/// [`FOG_TINT_WARM_RGB`] (crest) driven by the same tempo as the span breath,
/// `s = 0.5 + 0.5 * sin(t * FOG_BREATH_RAD_PER_S)`, so the crest is both
/// clearer (span pushed out) and slightly warmer while the trough is denser
/// and cooler. At `t = 0` this is the midpoint `(cool + warm) * 0.5` per
/// channel, which equals the legacy static base fog colour (0.72, 0.80,
/// 0.90); non-finite `t` returns that same static base tint exactly. Periodic
/// with period `TAU / FOG_BREATH_RAD_PER_S` (~20.3 s), bounded per channel
/// between cool and warm, finite and deterministic. Legacy raw helper kept
/// unchanged for compatibility/tests; runtime `breathe_fog` uses
/// [`fog_color_at_eased`].
#[allow(dead_code)] // legacy raw fog atmosphere helper kept for compatibility and tests; runtime uses fog_color_at_eased
pub fn fog_color_at(t: f32) -> Color {
    if !t.is_finite() {
        return Color::srgb(
            (FOG_TINT_COOL_RGB[0] + FOG_TINT_WARM_RGB[0]) * 0.5,
            (FOG_TINT_COOL_RGB[1] + FOG_TINT_WARM_RGB[1]) * 0.5,
            (FOG_TINT_COOL_RGB[2] + FOG_TINT_WARM_RGB[2]) * 0.5,
        );
    }
    let s = 0.5 + 0.5 * (t * FOG_BREATH_RAD_PER_S).sin();
    Color::srgb(
        FOG_TINT_COOL_RGB[0] + (FOG_TINT_WARM_RGB[0] - FOG_TINT_COOL_RGB[0]) * s,
        FOG_TINT_COOL_RGB[1] + (FOG_TINT_WARM_RGB[1] - FOG_TINT_COOL_RGB[1]) * s,
        FOG_TINT_COOL_RGB[2] + (FOG_TINT_WARM_RGB[2] - FOG_TINT_COOL_RGB[2]) * s,
    )
}

/// Eased (cubic smoothstep) variant of [`fog_breath_scale`] driving the live
/// fog span breath in `breathe_fog`: non-finite `t` returns exactly `1.0`;
/// otherwise the raw sine `r = sin(t * FOG_BREATH_RAD_PER_S)` is mapped to
/// `w = (0.5 + 0.5 * r).clamp(0.0, 1.0)`, smoothstepped as
/// `e = w * w * (3.0 - 2.0 * w)`, and returned as
/// `1.0 + FOG_BREATH_AMP * (2.0 * e - 1.0)`. Bounded in
/// `[1 - FOG_BREATH_AMP, 1 + FOG_BREATH_AMP]`, periodic with period
/// `TAU / FOG_BREATH_RAD_PER_S` (~20.3 s), finite and deterministic. Matches
/// the legacy raw [`fog_breath_scale`] at the crest, trough, and zero
/// crossings, but flattens with zero slope at both extremes (dwelling at the
/// clear/dense ends) and moves faster through the shoulders in between. The
/// legacy raw helper stays unchanged for compatibility/tests.
pub fn fog_breath_scale_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let r = (t * FOG_BREATH_RAD_PER_S).sin();
    let w = (0.5 + 0.5 * r).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    1.0 + FOG_BREATH_AMP * (2.0 * e - 1.0)
}

/// Eased (cubic smoothstep) variant of [`fog_breath_span`] used by the live
/// `breathe_fog` system. The base span is sanitised exactly like the legacy
/// helper (non-finite or negative `start` clamps to `0.0`, non-finite or
/// below-start `end` clamps to the sanitised start, so output is always
/// finite, non-negative, and ordered `start <= end`), then both endpoints
/// scale together by [`fog_breath_scale_eased`]`(t)`, preserving their ratio
/// and ordering. Non-finite `t` returns the sanitised base span unchanged
/// (the eased scale is exactly `1.0`). Matches the legacy raw
/// [`fog_breath_span`] at crest, trough, and crossings while easing smoothly
/// into and out of the extremes. Pure and deterministic.
pub fn fog_breath_span_eased(start: f32, end: f32, t: f32) -> (f32, f32) {
    let base_start = if start.is_finite() {
        start.max(0.0)
    } else {
        0.0
    };
    let base_end = if end.is_finite() {
        end.max(base_start)
    } else {
        base_start
    };
    let k = fog_breath_scale_eased(t);
    (base_start * k, base_end * k)
}

/// Eased (cubic smoothstep) variant of [`fog_color_at`] driving the live fog
/// haze-tint breath in `breathe_fog`. Non-finite `t` returns the static base
/// midpoint colour `(cool + warm) * 0.5` per channel (0.72, 0.80, 0.90)
/// exactly, matching the legacy fallback; otherwise the breathing weight
/// `w = (0.5 + 0.5 * sin(t * FOG_BREATH_RAD_PER_S)).clamp(0.0, 1.0)` is
/// smoothstepped as `e = w * w * (3.0 - 2.0 * w)` and each sRGB channel is
/// lerped from [`FOG_TINT_COOL_RGB`] (`e = 0`) to [`FOG_TINT_WARM_RGB`]
/// (`e = 1`). At `t = 0` the weight is `e = 0.5`, the unchanged midpoint.
/// Matches the legacy raw [`fog_color_at`] at crest, trough, and crossings
/// while flattening with zero slope at both ends of the breath so the tint
/// dwells at cool/warm and sweeps faster through the shoulders. Bounded per
/// channel between cool and warm, opaque, periodic with period
/// `TAU / FOG_BREATH_RAD_PER_S`, finite and deterministic. Pure. The legacy
/// raw helper stays unchanged for compatibility/tests.
pub fn fog_color_at_eased(t: f32) -> Color {
    if !t.is_finite() {
        return Color::srgb(
            (FOG_TINT_COOL_RGB[0] + FOG_TINT_WARM_RGB[0]) * 0.5,
            (FOG_TINT_COOL_RGB[1] + FOG_TINT_WARM_RGB[1]) * 0.5,
            (FOG_TINT_COOL_RGB[2] + FOG_TINT_WARM_RGB[2]) * 0.5,
        );
    }
    let w = (0.5 + 0.5 * (t * FOG_BREATH_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    Color::srgb(
        FOG_TINT_COOL_RGB[0] + (FOG_TINT_WARM_RGB[0] - FOG_TINT_COOL_RGB[0]) * e,
        FOG_TINT_COOL_RGB[1] + (FOG_TINT_WARM_RGB[1] - FOG_TINT_COOL_RGB[1]) * e,
        FOG_TINT_COOL_RGB[2] + (FOG_TINT_WARM_RGB[2] - FOG_TINT_COOL_RGB[2]) * e,
    )
}

/// Total lifetime of the bottom-centre graphics hotkey confirmation toast,
/// in seconds, counted down from the frame F2-F6 is pressed.
pub const RENDER_TOAST_S: f32 = 1.2;

/// Length of the final fade-out tail of the graphics hotkey toast, in
/// seconds. The toast is fully opaque while its timer is at or above this
/// value and fades out over the last [`RENDER_TOAST_FADE_S`] seconds along a
/// cubic smoothstep via [`render_toast_alpha_eased`] /
/// [`render_toast_pulse_alpha_eased`] (the legacy linear
/// [`render_toast_alpha`] / [`render_toast_pulse_alpha`] stay unchanged for
/// compatibility/tests).
pub const RENDER_TOAST_FADE_S: f32 = 0.4;

/// Trough opacity factor of the render toast breathing pulse: the animated
/// alpha oscillates between `RENDER_TOAST_PULSE_MIN` times and `1.0` times
/// the fade envelope [`render_toast_alpha`], so the toast never drops below
/// 78% of its current fade opacity while breathing.
pub const RENDER_TOAST_PULSE_MIN: f32 = 0.78;

/// Angular rate of the render toast breathing pulse in radians per second.
/// The pulse uses `s = 0.5 + 0.5 * sin(t * RENDER_TOAST_PULSE_RAD_PER_S)`,
/// so it breathes through one full cycle roughly every 1.05 seconds.
pub const RENDER_TOAST_PULSE_RAD_PER_S: f32 = 6.0;

/// Base font size (px) of the graphics hotkey confirmation toast; also the
/// resting size after its arm-time pop has decayed.
pub const RENDER_TOAST_BASE_FONT_PX: f32 = 18.0;

/// Fractional start-size pop applied to [`RENDER_TOAST_BASE_FONT_PX`] right
/// when the toast arms: peak size is `BASE * (1.0 + AMP)` (21.96 px).
pub const RENDER_TOAST_POP_SCALE_AMP: f32 = 0.22;

/// Duration (seconds) of the render-toast arm-time font-size pop: the
/// size settles from the peak back to [`RENDER_TOAST_BASE_FONT_PX`] over
/// this window and rests there for the remainder of the toast. The runtime
/// eases this quadratically via [`render_toast_font_size_eased`]; the legacy
/// linear [`render_toast_font_size`] stays for compatibility/tests.
pub const RENDER_TOAST_POP_S: f32 = 0.24;

/// Vertical settle-slide distance (HUD px) of the render toast: right when
/// it arms the text sits this far below its resting position and settles
/// up to rest over [`RENDER_TOAST_POP_S`] via the eased
/// [`render_toast_slide_px_eased`] helper, in sync with the arm-time
/// font-size pop. The legacy linear [`render_toast_slide_px`] stays for
/// compatibility/tests.
pub const RENDER_TOAST_SLIDE_PX: f32 = 8.0;

/// Upward exit-float distance (HUD px) of the render toast during its final
/// fade-out tail: as the toast fades over [`RENDER_TOAST_FADE_S`] it also
/// drifts up by this many pixels from rest via the cubic smoothstep runtime
/// helper [`render_toast_exit_px_eased`], so it lifts away as it vanishes
/// with zero velocity at the start and end of the tail. The legacy linear
/// [`render_toast_exit_px`] stays unchanged for compatibility/tests.
pub const RENDER_TOAST_EXIT_PX: f32 = 6.0;

/// Fractional font-size recede of the render-settings toast during its final
/// fade-out tail: as the toast fades over [`RENDER_TOAST_FADE_S`] its font
/// size also shrinks by up to this fraction (12%, so 18 px becomes 15.84 px)
/// along the cubic smoothstep runtime helper
/// [`render_toast_exit_shrink_scale_eased`], so it recedes softly as it
/// lifts away. The legacy linear [`render_toast_exit_shrink_scale`] stays
/// unchanged for compatibility/tests.
pub const RENDER_TOAST_EXIT_SHRINK_FRAC: f32 = 0.12;

/// Vertical offset from the bottom of the screen for the render toast, in
/// pixels. Stacked above the audio toast (104 px) and the F12 screenshot
/// toast (72 px) so the three never overlap.
pub const RENDER_TOAST_BOTTOM_PX: f32 = 136.0;

/// Gold text tint for the F2 quality-preset toast (`QUALITY ...` lines).
pub const RENDER_TOAST_QUALITY_RGB: [f32; 3] = [1.0, 0.86, 0.45];

/// Cyan text tint for the F3 anti-aliasing toast (`AA ...` lines).
pub const RENDER_TOAST_AA_RGB: [f32; 3] = [0.55, 0.90, 1.0];

/// Green text tint for the F4 CAS sharpening toast (`CAS ON|OFF` lines).
pub const RENDER_TOAST_CAS_RGB: [f32; 3] = [0.62, 1.0, 0.68];

/// Magenta text tint for the F5 wireframe toast (`WIREFRAME ON|OFF` lines).
pub const RENDER_TOAST_WIREFRAME_RGB: [f32; 3] = [1.0, 0.62, 0.95];

/// Pale-blue text tint for the F6 fog-density toast (`FOG ...` lines).
pub const RENDER_TOAST_FOG_RGB: [f32; 3] = [0.78, 0.88, 1.0];

/// White fallback text tint for unknown or empty render toast text.
pub const RENDER_TOAST_DEFAULT_RGB: [f32; 3] = [1.0, 1.0, 1.0];

/// Fractional pull of each render-toast channel toward white at the crest of
/// its breathing pulse: the tint lightens by 35% toward `[1.0, 1.0, 1.0]` in
/// sync with [`render_toast_pulse_alpha`] via [`render_toast_tint_at`].
pub const RENDER_TOAST_TINT_CREST_PULL: f32 = 0.35;

/// Text shown in the render toast after F2 changes the quality preset.
pub fn quality_toast_line(preset: QualityPreset) -> String {
    format!("QUALITY {}", preset_name(preset).to_uppercase())
}

/// Text shown in the render toast after F3 cycles the anti-aliasing mode.
pub fn aa_toast_line(mode: AaMode) -> String {
    format!("AA {}", mode.name().to_uppercase())
}

/// Text shown in the render toast after F4 toggles CAS sharpening.
pub fn cas_toast_line(on: bool) -> String {
    if on {
        "CAS ON".to_string()
    } else {
        "CAS OFF".to_string()
    }
}

/// Text shown in the render toast after F5 toggles wireframe drawing.
pub fn wireframe_toast_line(on: bool) -> String {
    if on {
        "WIREFRAME ON".to_string()
    } else {
        "WIREFRAME OFF".to_string()
    }
}

/// Text shown in the render toast after F6 advances the fog density cycle
/// (wraps modulo [`FOG_CYCLE_LEN`], matching `QualitySettings::fog_falloff`).
pub fn fog_toast_line(fog_density_idx: usize) -> String {
    match fog_density_idx % FOG_CYCLE_LEN {
        0 => "FOG PRESET".to_string(),
        1 => "FOG CLEAR".to_string(),
        _ => "FOG DENSE".to_string(),
    }
}

/// Opacity of the render hotkey toast for the remaining `timer` seconds (as
/// a value in `[0.0, 1.0]`). Non-finite or non-positive timers yield `0.0`.
/// While `timer` is at or above [`RENDER_TOAST_FADE_S`] the toast is fully
/// opaque; below that it fades linearly to zero at `timer == 0.0`. The
/// runtime drives the live node with the eased smoothstep
/// [`render_toast_alpha_eased`] instead; this legacy linear helper stays
/// unchanged for compatibility/tests.
#[allow(dead_code)] // legacy linear render-toast fade curve kept for compatibility and tests; runtime uses render_toast_alpha_eased
pub fn render_toast_alpha(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    (timer / RENDER_TOAST_FADE_S).clamp(0.0, 1.0)
}

/// Animated alpha for the graphics hotkey confirmation toast: the fade
/// envelope [`render_toast_alpha`]`(timer)` multiplied by a breathing
/// factor in [`RENDER_TOAST_PULSE_MIN`, 1.0] driven by
/// `s = 0.5 + 0.5 * sin(t * RENDER_TOAST_PULSE_RAD_PER_S)` (non-finite `t`
/// uses `0.0` -> midpoint factor). Returns `0.0` when the envelope is zero
/// (hidden/expired/invalid), so it always respects the fade tail and is
/// bounded `0.0..=1.0`. Finite and deterministic. Pure. The runtime drives
/// the live node with the eased smoothstep [`render_toast_pulse_alpha_eased`]
/// instead; this legacy linear helper stays unchanged for
/// compatibility/tests.
#[allow(dead_code)] // legacy linear render-toast fade curve kept for compatibility and tests; runtime uses render_toast_alpha_eased
pub fn render_toast_pulse_alpha(timer: f32, t: f32) -> f32 {
    let base = render_toast_alpha(timer);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * RENDER_TOAST_PULSE_RAD_PER_S).sin();
    base * (RENDER_TOAST_PULSE_MIN + (1.0 - RENDER_TOAST_PULSE_MIN) * s)
}

/// Eased (cubic smoothstep) variant of [`render_toast_alpha`] driving the
/// live render toast node's fade-out tail: non-finite or non-positive
/// `timer` returns `0.0`; otherwise normalized fade progress
/// `f = (timer / RENDER_TOAST_FADE_S).clamp(0.0, 1.0)`, smoothstep
/// `s = f * f * (3.0 - 2.0 * f)`, returning `s`. Matches the legacy
/// helper's hold and endpoints (fully opaque at `timer >=
/// RENDER_TOAST_FADE_S`, `0.0` at `timer <= 0.0`, midpoint exactly unchanged
/// at `f = 0.5`, `s = 0.5`) while easing in and out of the fade tail with
/// zero velocity at the start of the tail and at expiry: it stays brighter
/// early in the tail (`f = 0.75`, `s = 0.84375` vs legacy `0.75`) and fades
/// gently near expiry (`f = 0.25`, `s = 0.15625` vs legacy `0.25`). Always
/// finite, bounded `0.0..=1.0`, non-decreasing as `timer` grows,
/// deterministic. Pure.
pub fn render_toast_alpha_eased(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    let f = (timer / RENDER_TOAST_FADE_S).clamp(0.0, 1.0);
    f * f * (3.0 - 2.0 * f)
}

/// Eased animated alpha for the graphics hotkey confirmation toast with a
/// smoothstep-shaped breathing phase (the runtime helper): the smoothstep
/// fade envelope [`render_toast_alpha_eased`]`(timer)` multiplied by a
/// breathing factor in [`RENDER_TOAST_PULSE_MIN`, 1.0] driven by the raw
/// breath wave `w = (0.5 + 0.5 * sin(t * RENDER_TOAST_PULSE_RAD_PER_S))
/// .clamp(0.0, 1.0)` shaped through the cubic smoothstep
/// `e = w * w * (3.0 - 2.0 * w)`, yielding
/// `base * (MIN + (1.0 - MIN) * e)` (non-finite `t` uses `0.0`, i.e.
/// `w = 0.5` -> `e = 0.5` midpoint factor, matching the raw helper). Zero
/// slope at crest and trough, faster shoulders between; matches
/// [`render_toast_pulse_alpha_eased`] exactly at crest, trough and crossings.
/// Returns `0.0` when the envelope is zero (hidden/expired/invalid), so it
/// always respects the fade tail and is bounded `0.0..=1.0` (within
/// `[base * MIN, base]`). Periodic with `TAU / RENDER_TOAST_PULSE_RAD_PER_S`,
/// finite and deterministic. Pure.
pub fn render_toast_pulse_alpha_breath_eased(timer: f32, t: f32) -> f32 {
    let base = render_toast_alpha_eased(timer);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let w = (0.5 + 0.5 * (tt * RENDER_TOAST_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    base * (RENDER_TOAST_PULSE_MIN + (1.0 - RENDER_TOAST_PULSE_MIN) * e)
}

/// Eased animated alpha for the graphics hotkey confirmation toast: the
/// smoothstep fade envelope [`render_toast_alpha_eased`]`(timer)`
/// multiplied by a breathing factor in [`RENDER_TOAST_PULSE_MIN`, 1.0]
/// driven by `s = 0.5 + 0.5 * sin(t * RENDER_TOAST_PULSE_RAD_PER_S)`
/// (non-finite `t` uses `0.0` -> midpoint factor). Returns `0.0` when the
/// envelope is zero (hidden/expired/invalid), so it always respects the
/// fade tail and is bounded `0.0..=1.0`. Finite and deterministic. Pure.
/// This raw-phase helper stays unchanged for compatibility/tests; the
/// runtime drives the live node with [`render_toast_pulse_alpha_breath_eased`]
/// instead.
#[allow(dead_code)] // legacy raw-phase render-toast helper kept for compatibility and tests
pub fn render_toast_pulse_alpha_eased(timer: f32, t: f32) -> f32 {
    let base = render_toast_alpha_eased(timer);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * RENDER_TOAST_PULSE_RAD_PER_S).sin();
    base * (RENDER_TOAST_PULSE_MIN + (1.0 - RENDER_TOAST_PULSE_MIN) * s)
}

/// Font size (px) for the graphics hotkey toast at remaining `timer`
/// seconds: non-positive or non-finite timers return
/// [`RENDER_TOAST_BASE_FONT_PX`] (18 px). Otherwise the toast age is
/// `elapsed = (RENDER_TOAST_S - timer).max(0.0)` and
/// `t = (1.0 - elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0)`, returning
/// `RENDER_TOAST_BASE_FONT_PX * (1.0 + RENDER_TOAST_POP_SCALE_AMP * t)` -
/// peak ~21.96 px right when the toast arms (timer == RENDER_TOAST_S),
/// decaying linearly to 18 px over [`RENDER_TOAST_POP_S`] and resting
/// there afterwards. Bounded `18.0..=21.96`, finite and deterministic.
/// Pure.
#[allow(dead_code)] // Legacy linear helper kept for compatibility/tests.
pub fn render_toast_font_size(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return RENDER_TOAST_BASE_FONT_PX;
    }
    let elapsed = (RENDER_TOAST_S - timer).max(0.0);
    let t = (1.0 - elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0);
    RENDER_TOAST_BASE_FONT_PX * (1.0 + RENDER_TOAST_POP_SCALE_AMP * t)
}

/// Eased (quadratic settle) variant of [`render_toast_font_size`] driving
/// the live render toast node: same guards, age
/// `elapsed = (RENDER_TOAST_S - timer).max(0.0)` and normalized pop
/// `t = (1.0 - elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0)`, but with
/// `s = t * t` returning
/// `RENDER_TOAST_BASE_FONT_PX * (1.0 + RENDER_TOAST_POP_SCALE_AMP * s)`.
/// Matches the legacy helper's endpoints exactly (21.96 px peak at arm,
/// 18 px once `timer <= RENDER_TOAST_S - RENDER_TOAST_POP_S`) and sits
/// strictly below it inside the pop window, giving a faster initial settle
/// and zero slope at the end of the window. Over-armed timers clamp to the
/// peak; non-positive or non-finite timers return
/// [`RENDER_TOAST_BASE_FONT_PX`]. Always finite, bounded `18.0..=21.96`,
/// non-increasing as elapsed grows (non-decreasing as `timer` grows toward
/// arm), deterministic. Pure.
pub fn render_toast_font_size_eased(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return RENDER_TOAST_BASE_FONT_PX;
    }
    let elapsed = (RENDER_TOAST_S - timer).max(0.0);
    let t = (1.0 - elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    RENDER_TOAST_BASE_FONT_PX * (1.0 + RENDER_TOAST_POP_SCALE_AMP * s)
}

/// Vertical settle-slide offset (HUD px, positive = downward / below rest)
/// of the render toast at remaining `timer` seconds: non-finite timers
/// return 0.0 (settled); otherwise `elapsed = (RENDER_TOAST_S -
/// timer).max(0.0)` and `t = (elapsed / RENDER_TOAST_POP_S).clamp(0.0,
/// 1.0)`, returning `RENDER_TOAST_SLIDE_PX * (1.0 - t)`. At arm
/// (`timer = RENDER_TOAST_S`) the toast starts `RENDER_TOAST_SLIDE_PX`
/// (8 px) below rest and slides linearly up to 0 by the end of
/// [`RENDER_TOAST_POP_S`] (timer `RENDER_TOAST_S - RENDER_TOAST_POP_S`, or
/// 0.96 s); timers longer than the total clamp at the full 8 px offset
/// (already-armed frames) and settled/negative timers return 0.0. Always
/// finite, bounded `0.0..=RENDER_TOAST_SLIDE_PX`, non-decreasing as `timer`
/// grows toward arm time, deterministic. Pure.
#[allow(dead_code)] // Legacy linear helper kept for compatibility/tests.
pub fn render_toast_slide_px(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let elapsed = (RENDER_TOAST_S - timer).max(0.0);
    let t = (elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0);
    RENDER_TOAST_SLIDE_PX * (1.0 - t)
}

/// Eased (quadratic settle) variant of [`render_toast_slide_px`] driving
/// the live render toast node: non-finite timers return 0.0 (settled);
/// otherwise same age `elapsed = (RENDER_TOAST_S - timer).max(0.0)` and
/// normalized pop `t = (elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0)`, with
/// `rest = 1.0 - t` returning `RENDER_TOAST_SLIDE_PX * rest * rest`. Matches
/// the legacy helper's endpoints (full `RENDER_TOAST_SLIDE_PX` = 8 px below
/// rest at arm `timer = RENDER_TOAST_S`, 0 px once `timer <=
/// RENDER_TOAST_S - RENDER_TOAST_POP_S`) and sits strictly below it inside
/// the window, so the slide settles faster initially and has zero slope at
/// the end of the pop window. Over-armed timers clamp to the full slide;
/// negative or settled timers return 0.0. Always finite, bounded
/// `0.0..=RENDER_TOAST_SLIDE_PX`, non-increasing as elapsed grows
/// (non-decreasing as `timer` grows toward arm), deterministic. Pure.
pub fn render_toast_slide_px_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let elapsed = (RENDER_TOAST_S - timer).max(0.0);
    let t = (elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    RENDER_TOAST_SLIDE_PX * rest * rest
}

/// Upward exit-float offset (HUD px, positive = upward drift, applied by
/// subtracting from `UiTransform.translation` y because negative Y is upward
/// on screen) of the render toast during its fade-out tail at remaining
/// `timer` seconds: non-finite `timer` returns 0.0 (no drift); otherwise
/// `remaining = timer.clamp(0.0, RENDER_TOAST_FADE_S)` and returns
/// `RENDER_TOAST_EXIT_PX * (1.0 - remaining / RENDER_TOAST_FADE_S)`, so the
/// toast holds its resting height while `timer >= RENDER_TOAST_FADE_S` and
/// drifts linearly upward from 0 to `RENDER_TOAST_EXIT_PX` (6 px) as the
/// timer runs from the start of the fade tail down to 0 (clamping at 6 px
/// for negative timers). Always finite, bounded `0.0..=RENDER_TOAST_EXIT_PX`,
/// non-increasing as `timer` grows, deterministic. Pure. The runtime drives
/// the live node with the eased smoothstep [`render_toast_exit_px_eased`]
/// instead; this legacy linear helper stays unchanged for
/// compatibility/tests.
#[allow(dead_code)] // legacy linear render-toast exit curve kept for compatibility and tests; runtime uses render_toast_exit_px_eased
pub fn render_toast_exit_px(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, RENDER_TOAST_FADE_S);
    RENDER_TOAST_EXIT_PX * (1.0 - remaining / RENDER_TOAST_FADE_S)
}

/// Eased (cubic smoothstep) variant of [`render_toast_exit_px`] driving the
/// live render toast node's fade-tail upward drift: non-finite `timer`
/// returns 0.0 (no drift); otherwise `remaining = timer.clamp(0.0,
/// RENDER_TOAST_FADE_S)`, normalized exit progress `f = (1.0 - remaining /
/// RENDER_TOAST_FADE_S).clamp(0.0, 1.0)`, and smoothstep `s = f * f * (3.0 -
/// 2.0 * f)`, returning `RENDER_TOAST_EXIT_PX * s`. Matches the legacy
/// helper's hold and endpoints (0 px while `timer >= RENDER_TOAST_FADE_S`,
/// full `RENDER_TOAST_EXIT_PX` = 6 px at `timer <= 0`, midpoint exactly
/// unchanged at `f = 0.5`, `s = 0.5`, 3 px) while easing in and out of the
/// tail with zero velocity at both ends: it trails the linear ramp in the
/// first half (`f = 0.25`, `s = 0.15625`, 0.9375 px) and leads it in the
/// third quarter (`f = 0.75`, `s = 0.84375`, 5.0625 px). Always finite,
/// bounded `0.0..=RENDER_TOAST_EXIT_PX`, non-increasing as `timer` grows,
/// deterministic. Pure.
pub fn render_toast_exit_px_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, RENDER_TOAST_FADE_S);
    let f = (1.0 - remaining / RENDER_TOAST_FADE_S).clamp(0.0, 1.0);
    let s = f * f * (3.0 - 2.0 * f);
    RENDER_TOAST_EXIT_PX * s
}

/// Font-size recede multiplier of the render-settings toast during its
/// fade-out tail at remaining `timer` seconds: non-finite `timer` returns 1.0
/// (no shrink); otherwise `remaining = timer.clamp(0.0, RENDER_TOAST_FADE_S)`
/// and returns `1.0 - RENDER_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining /
/// RENDER_TOAST_FADE_S)`, so the toast keeps full size while `timer >=
/// RENDER_TOAST_FADE_S` and recedes linearly to `1.0 -
/// RENDER_TOAST_EXIT_SHRINK_FRAC` (0.88) as the timer runs from the start of
/// the fade tail down to 0 (clamping at 0.88 for negative timers). The
/// runtime drives the pooled node's `FontSize` with the eased smoothstep
/// [`render_toast_exit_shrink_scale_eased`] composed with
/// [`render_toast_font_size_eased`]; this legacy linear helper stays
/// unchanged for compatibility/tests. Always finite, bounded
/// `[1.0 - RENDER_TOAST_EXIT_SHRINK_FRAC, 1.0]` (0.88..=1.0), positive,
/// non-decreasing as `timer` grows, deterministic. Pure.
#[allow(dead_code)] // legacy linear render-toast exit shrink kept for compatibility and tests; runtime uses render_toast_exit_shrink_scale_eased
pub fn render_toast_exit_shrink_scale(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, RENDER_TOAST_FADE_S);
    1.0 - RENDER_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining / RENDER_TOAST_FADE_S)
}

/// Eased (cubic smoothstep) variant of
/// [`render_toast_exit_shrink_scale`] driving the live render toast node's
/// fade-tail font-size recede: non-finite `timer` returns 1.0 (no shrink);
/// otherwise same `remaining = timer.clamp(0.0, RENDER_TOAST_FADE_S)`,
/// normalized exit progress `f = (1.0 - remaining / RENDER_TOAST_FADE_S)`
/// clamped to `0.0..=1.0`, and smoothstep `s = f * f * (3.0 - 2.0 * f)`,
/// returning `1.0 - RENDER_TOAST_EXIT_SHRINK_FRAC * s`. Matches the legacy
/// helper's hold and endpoints (1.0 while `timer >= RENDER_TOAST_FADE_S`,
/// `1.0 - RENDER_TOAST_EXIT_SHRINK_FRAC` = 0.88 at `timer <= 0`, midpoint
/// exactly unchanged at `f = 0.5`, `s = 0.5`, 0.94) while easing in and out
/// of the tail with zero velocity at both ends: it trails the linear ramp
/// in the first half (`f = 0.25`, `s = 0.15625`, 0.98125) and leads it in
/// the third quarter (`f = 0.75`, `s = 0.84375`, 0.89875). Always finite,
/// bounded `[1.0 - RENDER_TOAST_EXIT_SHRINK_FRAC, 1.0]` (0.88..=1.0),
/// positive, non-decreasing as `timer` grows, deterministic. Pure.
pub fn render_toast_exit_shrink_scale_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, RENDER_TOAST_FADE_S);
    let f = (1.0 - remaining / RENDER_TOAST_FADE_S).clamp(0.0, 1.0);
    let s = f * f * (3.0 - 2.0 * f);
    1.0 - RENDER_TOAST_EXIT_SHRINK_FRAC * s
}

/// Text tint RGB for the graphics hotkey toast line `text`: picks the
/// setting-kind colour from the line prefix - `QUALITY ` ->
/// [`RENDER_TOAST_QUALITY_RGB`], `AA ` -> [`RENDER_TOAST_AA_RGB`], `CAS ` ->
/// [`RENDER_TOAST_CAS_RGB`], `WIREFRAME ` -> [`RENDER_TOAST_WIREFRAME_RGB`],
/// `FOG ` -> [`RENDER_TOAST_FOG_RGB`]; empty or unrecognised text falls
/// back to white [`RENDER_TOAST_DEFAULT_RGB`]. Every component is finite
/// and in `0.0..=1.0`; deterministic. Pure.
pub fn render_toast_tint_rgb(text: &str) -> [f32; 3] {
    if text.starts_with("QUALITY ") {
        RENDER_TOAST_QUALITY_RGB
    } else if text.starts_with("AA ") {
        RENDER_TOAST_AA_RGB
    } else if text.starts_with("CAS ") {
        RENDER_TOAST_CAS_RGB
    } else if text.starts_with("WIREFRAME ") {
        RENDER_TOAST_WIREFRAME_RGB
    } else if text.starts_with("FOG ") {
        RENDER_TOAST_FOG_RGB
    } else {
        RENDER_TOAST_DEFAULT_RGB
    }
}

/// Text tint RGB for the graphics hotkey toast line `text` at time `t`
/// seconds with a smoothstep-shaped breathing phase (the runtime helper):
/// the setting-kind base tint [`render_toast_tint_rgb`]`(text)` gently
/// brightens toward white `[1.0, 1.0, 1.0]` in sync with
/// [`render_toast_pulse_alpha_breath_eased`]. The raw breath wave
/// `w = (0.5 + 0.5 * sin(t * RENDER_TOAST_PULSE_RAD_PER_S)).clamp(0.0, 1.0)`
/// is shaped through the cubic smoothstep `e = w * w * (3.0 - 2.0 * w)`, and
/// each channel is `base + (1.0 - base) * RENDER_TOAST_TINT_CREST_PULL * e`,
/// so at the pulse trough the base kind colour is unchanged and at the crest
/// it is 35% lighter, with zero slope at crest and trough and faster
/// shoulders; crest, trough, t=0 midpoint and crossings match
/// [`render_toast_tint_at`]. Non-finite `t` returns the base tint exactly.
/// Always finite, every channel in `0.0..=1.0`, periodic with
/// `TAU / RENDER_TOAST_PULSE_RAD_PER_S`, deterministic. Pure.
pub fn render_toast_tint_at_eased(text: &str, t: f32) -> [f32; 3] {
    let base = render_toast_tint_rgb(text);
    if !t.is_finite() {
        return base;
    }
    let w = (0.5 + 0.5 * (t * RENDER_TOAST_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    let k = RENDER_TOAST_TINT_CREST_PULL * e;
    [
        base[0] + (1.0 - base[0]) * k,
        base[1] + (1.0 - base[1]) * k,
        base[2] + (1.0 - base[2]) * k,
    ]
}

/// Text tint RGB for the graphics hotkey toast line `text` at time `t`
/// seconds: the setting-kind base tint [`render_toast_tint_rgb`]`(text)`
/// gently brightens toward white `[1.0, 1.0, 1.0]` in sync with
/// [`render_toast_pulse_alpha`] via `s = 0.5 + 0.5 * sin(t *
/// RENDER_TOAST_PULSE_RAD_PER_S)`: each channel is `base + (1.0 - base) *
/// RENDER_TOAST_TINT_CREST_PULL * s`, so at the pulse trough the base kind
/// colour is unchanged and at the crest it is 35% lighter. Non-finite `t`
/// returns the base tint exactly. Always finite, every channel in `0.0..=1.0`,
/// periodic with `TAU / RENDER_TOAST_PULSE_RAD_PER_S`, deterministic. Pure.
/// This raw-phase helper stays unchanged for compatibility/tests; the
/// runtime drives the live node with [`render_toast_tint_at_eased`] instead.
#[allow(dead_code)] // legacy raw-phase render-toast helper kept for compatibility and tests
pub fn render_toast_tint_at(text: &str, t: f32) -> [f32; 3] {
    let base = render_toast_tint_rgb(text);
    if !t.is_finite() {
        return base;
    }
    let s = 0.5 + 0.5 * (t * RENDER_TOAST_PULSE_RAD_PER_S).sin();
    let k = RENDER_TOAST_TINT_CREST_PULL * s;
    [
        base[0] + (1.0 - base[0]) * k,
        base[1] + (1.0 - base[1]) * k,
        base[2] + (1.0 - base[2]) * k,
    ]
}

/// State of the bottom-centre graphics hotkey confirmation toast. `timer` is
/// the remaining lifetime in seconds (0 means hidden); `text` is the line to
/// show when visible.
#[derive(Resource, Default)]
pub struct RenderToast {
    pub timer: f32,
    pub text: String,
}

/// Marker for the single pooled UI text node that renders [`RenderToast`].
#[derive(Component)]
struct RenderToastText;

/// Startup: spawn the single pooled, initially hidden bottom-centre render
/// toast text node, stacked above the audio toast (104 px) and the F12
/// screenshot toast (72 px). It is reused for every F2-F6 press (no runtime
/// spawn/despawn).
fn spawn_render_toast(mut commands: Commands) {
    commands.spawn((
        Name::new("RenderToast"),
        RenderToastText,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(RENDER_TOAST_BASE_FONT_PX),
            ..default()
        },
        TextColor(Color::WHITE),
        TextShadow {
            offset: Vec2::splat(2.0),
            color: Color::srgba(0.0, 0.0, 0.0, 0.8),
        },
        TextLayout::justify(Justify::Center),
        UiTransform::IDENTITY,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(RENDER_TOAST_BOTTOM_PX),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Visibility::Hidden,
    ));
}

/// Update: count down the render toast timer, show the pooled text node with
/// the armed line while visible, tint it per setting kind
/// ([`render_toast_tint_rgb`]) with a gentle tint breath synced to the pulse
/// ([`render_toast_tint_at_eased`], smoothstep-eased breath phase), and fade
/// its alpha out over the final [`RENDER_TOAST_FADE_S`] seconds along a cubic
/// smoothstep with a gentle breathing alpha pulse
/// ([`render_toast_pulse_alpha_breath_eased`], eased over
/// [`render_toast_alpha_eased`]) driven by elapsed time (the raw-phase
/// helper [`render_toast_pulse_alpha_eased`] and [`render_toast_tint_at`]
/// stay unchanged for compatibility/tests). Its font size also
/// pops at arm time via the eased quadratic
/// [`render_toast_font_size_eased`] (18 px up to ~22 px settling back
/// quadratically over [`RENDER_TOAST_POP_S`], matching the arm peak/rest of
/// the legacy linear [`render_toast_font_size`] while settling faster).
/// Drives the synced eased vertical settle slide
/// ([`render_toast_slide_px_eased`]) through `UiTransform.translation` y
/// over the same pop window, starting 8 px below rest at arm and settling
/// quadratically up to 0 (matching the endpoints of the legacy linear
/// [`render_toast_slide_px`]), and during the final fade tail drifts the
/// text gently upward by up to 6 px ([`render_toast_exit_px_eased`]) along a
/// cubic smoothstep so it lifts away as it fades out with zero velocity at
/// the start and end of the tail (the legacy linear
/// [`render_toast_exit_px`] stays unchanged for compatibility/tests). In
/// sync with that exit float and fade, the font size also recedes by up to
/// 12% via the cubic smoothstep
/// [`render_toast_exit_shrink_scale_eased`] composed with the eased pop
/// (the legacy linear [`render_toast_exit_shrink_scale`] stays unchanged
/// for compatibility/tests).
/// Hidden whenever the timer is zero.
fn update_render_toast(
    time: Res<Time>,
    mut toast: ResMut<RenderToast>,
    mut nodes: Query<
        (
            &mut Text,
            &mut Visibility,
            &mut TextColor,
            &mut TextFont,
            &mut UiTransform,
        ),
        With<RenderToastText>,
    >,
) {
    let dt = time.delta_secs();
    if dt.is_finite() && dt > 0.0 {
        toast.timer = (toast.timer - dt).max(0.0);
    } else if !toast.timer.is_finite() {
        toast.timer = 0.0;
    }
    let t = time.elapsed_secs();
    let alpha = render_toast_pulse_alpha_breath_eased(toast.timer, t);
    if alpha <= 0.0 {
        for (_, mut vis, _, _, _) in &mut nodes {
            *vis = Visibility::Hidden;
        }
        return;
    }
    // Smoothstep-eased breathing tint synced to the eased alpha breath; the
    // raw-phase render_toast_tint_at stays unchanged for compatibility/tests.
    let tint = render_toast_tint_at_eased(&toast.text, t);
    let next_size = FontSize::Px(
        render_toast_font_size_eased(toast.timer)
            * render_toast_exit_shrink_scale_eased(toast.timer),
    );
    let slide = render_toast_slide_px_eased(toast.timer);
    let exit = render_toast_exit_px_eased(toast.timer);
    for (mut text, mut vis, mut color, mut font, mut tr) in &mut nodes {
        if **text != toast.text {
            **text = toast.text.clone();
        }
        color.0 = Color::srgba(tint[0], tint[1], tint[2], alpha);
        if font.font_size != next_size {
            font.font_size = next_size;
        }
        // Arm settle slide (downward at arm) minus the fade-tail exit float
        // (upward as the toast fades), since positive Y is downward on screen.
        let target = Val2::new(Val::Px(0.0), Val::Px(slide - exit));
        if tr.translation != target {
            tr.translation = target;
        }
        *vis = Visibility::Inherited;
    }
}

/// Sun direction anchor: ~40 deg elevation, 45 deg azimuth (+x/+z quadrant),
/// 40 m out (distance is irrelevant for a directional light; only the
/// looking-at direction matters). Lower than the old spawn (~55 deg) so
/// cast shadows from voxel structures read at a glance.
pub const SUN_POSITION: Vec3 = Vec3::new(21.7, 25.7, 21.7);
/// Direct daylight (`bevy_light::light_consts::lux::AMBIENT_DAYLIGHT`).
pub const SUN_ILLUMINANCE_LUX: f32 = 10_000.0;
/// Warm-white sun tint (slightly warm so shaded/ambient side stays cool).
/// Static base tint used by sky setup/tests; runtime lights use the
/// smoothstep-eased [`sun_color_at_eased`] via the `breathe_daylight` system
/// (legacy raw [`sun_color_at`] unchanged for compatibility/tests).
pub fn sun_color() -> Color {
    Color::srgb(1.0, 0.95, 0.87)
}
/// Angular rate of the slow sun-tint breath (~17 s period). Runtime
/// `breathe_daylight` uses the cubic-smoothstep-eased helper
/// [`sun_color_at_eased`] on this tempo; legacy raw [`sun_color_at`] stays
/// unchanged for compatibility/tests.
pub const SUN_LIGHT_BREATH_RAD_PER_S: f32 = 0.37;
/// Cool trough of the sun-tint breath (sRGB).
pub const SUN_LIGHT_COOL_RGB: [f32; 3] = [1.0, 0.96, 0.90];
/// Warm crest of the sun-tint breath (sRGB). Midpoint of cool and warm
/// equals the static [`sun_color`] tint exactly.
pub const SUN_LIGHT_WARM_RGB: [f32; 3] = [1.0, 0.94, 0.84];
/// Pure breathing sun tint at elapsed time `t` seconds: per-channel sRGB lerp
/// between [`SUN_LIGHT_COOL_RGB`] and [`SUN_LIGHT_WARM_RGB`] driven by
/// `0.5 + 0.5 * sin(t * SUN_LIGHT_BREATH_RAD_PER_S)`. At `t = 0` this is the
/// [`sun_color`] midpoint; non-finite `t` returns `sun_color()` exactly.
/// Periodic with period `TAU / SUN_LIGHT_BREATH_RAD_PER_S`, bounded per
/// channel between cool and warm, finite and deterministic. Legacy raw helper
/// kept unchanged for compatibility/tests; runtime `breathe_daylight` uses
/// [`sun_color_at_eased`].
#[allow(dead_code)] // legacy raw daylight atmosphere helper kept for compatibility and tests; runtime uses sun_color_at_eased
pub fn sun_color_at(t: f32) -> Color {
    if !t.is_finite() {
        return sun_color();
    }
    let s = 0.5 + 0.5 * (t * SUN_LIGHT_BREATH_RAD_PER_S).sin();
    Color::srgb(
        SUN_LIGHT_COOL_RGB[0] + (SUN_LIGHT_WARM_RGB[0] - SUN_LIGHT_COOL_RGB[0]) * s,
        SUN_LIGHT_COOL_RGB[1] + (SUN_LIGHT_WARM_RGB[1] - SUN_LIGHT_COOL_RGB[1]) * s,
        SUN_LIGHT_COOL_RGB[2] + (SUN_LIGHT_WARM_RGB[2] - SUN_LIGHT_COOL_RGB[2]) * s,
    )
}
/// Cool sky-fill ambient: lifts shadowed faces so baked vertex AO still
/// reads instead of crushing to black next to a 10k-lux sun. Same on every
/// preset (ambient light is free; there is no budget reason to starve Low).
pub const AMBIENT_BRIGHTNESS: f32 = 850.0;
/// Static base ambient sky-fill tint used by sky setup/tests; runtime
/// ambient light uses the smoothstep-eased [`ambient_color_at_eased`] via the
/// `breathe_daylight` system (legacy raw [`ambient_color_at`] unchanged for
/// compatibility/tests).
pub fn ambient_color() -> Color {
    Color::srgb(0.60, 0.72, 0.95)
}
/// Angular rate of the slow ambient sky-fill breath (~23 s period,
/// incommensurate with the sun rate so dawn/dusk warmth drifts against the
/// sky fill). Runtime `breathe_daylight` uses the cubic-smoothstep-eased
/// helper [`ambient_color_at_eased`] on this tempo; legacy raw
/// [`ambient_color_at`] stays unchanged for compatibility/tests.
pub const AMBIENT_LIGHT_BREATH_RAD_PER_S: f32 = 0.27;
/// Cool trough of the ambient sky-fill breath (sRGB).
pub const AMBIENT_LIGHT_COOL_RGB: [f32; 3] = [0.58, 0.70, 0.96];
/// Warm crest of the ambient sky-fill breath (sRGB). Midpoint of cool and
/// warm equals the static [`ambient_color`] tint exactly.
pub const AMBIENT_LIGHT_WARM_RGB: [f32; 3] = [0.62, 0.74, 0.94];
/// Pure breathing ambient sky-fill tint at elapsed time `t` seconds:
/// per-channel sRGB lerp between [`AMBIENT_LIGHT_COOL_RGB`] and
/// [`AMBIENT_LIGHT_WARM_RGB`] driven by
/// `0.5 + 0.5 * sin(t * AMBIENT_LIGHT_BREATH_RAD_PER_S)`. At `t = 0` this is
/// the [`ambient_color`] midpoint; non-finite `t` returns `ambient_color()`
/// exactly. Periodic with period `TAU / AMBIENT_LIGHT_BREATH_RAD_PER_S`,
/// bounded per channel between cool and warm, finite and deterministic.
/// Legacy raw helper kept unchanged for compatibility/tests; runtime
/// `breathe_daylight` uses [`ambient_color_at_eased`].
#[allow(dead_code)] // legacy raw daylight atmosphere helper kept for compatibility and tests; runtime uses ambient_color_at_eased
pub fn ambient_color_at(t: f32) -> Color {
    if !t.is_finite() {
        return ambient_color();
    }
    let s = 0.5 + 0.5 * (t * AMBIENT_LIGHT_BREATH_RAD_PER_S).sin();
    Color::srgb(
        AMBIENT_LIGHT_COOL_RGB[0] + (AMBIENT_LIGHT_WARM_RGB[0] - AMBIENT_LIGHT_COOL_RGB[0]) * s,
        AMBIENT_LIGHT_COOL_RGB[1] + (AMBIENT_LIGHT_WARM_RGB[1] - AMBIENT_LIGHT_COOL_RGB[1]) * s,
        AMBIENT_LIGHT_COOL_RGB[2] + (AMBIENT_LIGHT_WARM_RGB[2] - AMBIENT_LIGHT_COOL_RGB[2]) * s,
    )
}
/// Eased (cubic smoothstep) variant of [`sun_color_at`] driving the live sun
/// tint breath in `breathe_daylight`. Non-finite `t` returns [`sun_color`]
/// exactly; otherwise the raw weight
/// `w = (0.5 + 0.5 * sin(t * SUN_LIGHT_BREATH_RAD_PER_S)).clamp(0.0, 1.0)` is
/// smoothstepped as `e = w * w * (3.0 - 2.0 * w)` and each sRGB channel is
/// lerped from [`SUN_LIGHT_COOL_RGB`] (`e = 0`) to [`SUN_LIGHT_WARM_RGB`]
/// (`e = 1`). At `t = 0` the weight is `e = 0.5`, the unchanged [`sun_color`]
/// midpoint. Matches the legacy raw [`sun_color_at`] at crest, trough, and
/// zero crossings while flattening with zero slope at both extremes, periodic
/// with period `TAU / SUN_LIGHT_BREATH_RAD_PER_S`, bounded per channel
/// between cool and warm, finite and deterministic. Pure. The legacy raw
/// helper stays unchanged for compatibility/tests.
pub fn sun_color_at_eased(t: f32) -> Color {
    if !t.is_finite() {
        return sun_color();
    }
    let w = (0.5 + 0.5 * (t * SUN_LIGHT_BREATH_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    Color::srgb(
        SUN_LIGHT_COOL_RGB[0] + (SUN_LIGHT_WARM_RGB[0] - SUN_LIGHT_COOL_RGB[0]) * e,
        SUN_LIGHT_COOL_RGB[1] + (SUN_LIGHT_WARM_RGB[1] - SUN_LIGHT_COOL_RGB[1]) * e,
        SUN_LIGHT_COOL_RGB[2] + (SUN_LIGHT_WARM_RGB[2] - SUN_LIGHT_COOL_RGB[2]) * e,
    )
}
/// Eased (cubic smoothstep) variant of [`ambient_color_at`] driving the live
/// ambient sky-fill tint breath in `breathe_daylight`. Non-finite `t` returns
/// [`ambient_color`] exactly; otherwise the raw weight
/// `w = (0.5 + 0.5 * sin(t * AMBIENT_LIGHT_BREATH_RAD_PER_S)).clamp(0.0, 1.0)`
/// is smoothstepped as `e = w * w * (3.0 - 2.0 * w)` and each sRGB channel is
/// lerped from [`AMBIENT_LIGHT_COOL_RGB`] (`e = 0`) to
/// [`AMBIENT_LIGHT_WARM_RGB`] (`e = 1`). At `t = 0` the weight is `e = 0.5`,
/// the unchanged [`ambient_color`] midpoint. Matches the legacy raw
/// [`ambient_color_at`] at crest, trough, and zero crossings while flattening
/// with zero slope at both extremes, periodic with period
/// `TAU / AMBIENT_LIGHT_BREATH_RAD_PER_S`, bounded per channel between cool
/// and warm, finite and deterministic. Pure. The legacy raw helper stays
/// unchanged for compatibility/tests.
pub fn ambient_color_at_eased(t: f32) -> Color {
    if !t.is_finite() {
        return ambient_color();
    }
    let w = (0.5 + 0.5 * (t * AMBIENT_LIGHT_BREATH_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    Color::srgb(
        AMBIENT_LIGHT_COOL_RGB[0] + (AMBIENT_LIGHT_WARM_RGB[0] - AMBIENT_LIGHT_COOL_RGB[0]) * e,
        AMBIENT_LIGHT_COOL_RGB[1] + (AMBIENT_LIGHT_WARM_RGB[1] - AMBIENT_LIGHT_COOL_RGB[1]) * e,
        AMBIENT_LIGHT_COOL_RGB[2] + (AMBIENT_LIGHT_WARM_RGB[2] - AMBIENT_LIGHT_COOL_RGB[2]) * e,
    )
}
/// Explicit exposure for every preset: EV100 9.7 = Bevy's calibrated
/// `Exposure::BLENDER` default. Kept identical across presets (exposure
/// costs nothing on an iGPU and differing values would pop on F2), but
/// pinned here so sky/post work cannot silently drift it.
pub const EXPOSURE_EV100: f32 = 9.7;
/// Arena centre in world metres (centre of the 64 m map).
pub const ARENA_CENTER: Vec3 = Vec3::new(32.0, 0.0, 32.0);

#[derive(Resource, Clone, Debug)]
pub struct QualitySettings {
    pub preset: QualityPreset,
    pub aa_mode: AaMode,
    pub render_scale: f32,
    pub cas_enabled: bool,
    pub wireframe: bool,
    pub fog_density_idx: usize,
    /// True once the adapter probe has run (or timed out to Medium).
    pub adapter_resolved: bool,
    pub adapter_probe_frames: u32,
    /// Last preset whose side effects (shadows/window) were applied.
    pub applied_preset: Option<QualityPreset>,
    pub applied_render_scale: f32,
}

impl Default for QualitySettings {
    fn default() -> Self {
        // Fallback until the adapter probe resolves: Medium (per task).
        let preset = QualityPreset::Medium;
        Self {
            preset,
            aa_mode: default_aa_for_preset(preset),
            render_scale: shared::quality_preset(preset).render_scale,
            cas_enabled: false,
            wireframe: false,
            fog_density_idx: 0,
            adapter_resolved: false,
            adapter_probe_frames: 0,
            applied_preset: None,
            applied_render_scale: -1.0,
        }
    }
}

impl QualitySettings {
    pub fn table(&self) -> shared::config::PresetTable {
        shared::quality_preset(self.preset)
    }
    pub fn view_distance(&self) -> f32 {
        self.table().view_distance_m
    }
    /// Linear fog for the current preset + F6 cycle position.
    pub fn fog_falloff(&self) -> FogFalloff {
        let t = self.table();
        let (start, end) = match self.fog_density_idx % FOG_CYCLE_LEN {
            1 => (t.fog_start_m * 1.7, t.view_distance_m),
            2 => (t.fog_start_m * 0.45, t.fog_end_m * 0.6),
            _ => (t.fog_start_m, t.fog_end_m),
        };
        FogFalloff::Linear { start, end }
    }
}

#[derive(Resource, Default, Clone, Debug)]
pub struct RenderStats {
    pub chunks_spawned: u32,
    pub chunks_skipped_view_distance: u32,
    pub chunks_empty: u32,
    pub total_vertices: u32,
    pub total_indices: u32,
}

impl RenderStats {
    pub fn total_tris(&self) -> u32 {
        self.total_indices / 3
    }
    /// One draw call per spawned chunk (unique mesh, shared material).
    pub fn draw_calls(&self) -> u32 {
        self.chunks_spawned
    }
}

#[derive(Resource, Default)]
struct WarmupState {
    entity: Option<Entity>,
    frames_alive: u32,
    done: bool,
}

#[derive(Resource, Clone, Copy)]
pub struct AaTestEnabled(pub bool);

// ---------------------------------------------------------------------------
// Deterministic map builder (256 x 40 x 256 voxels = 64 m x 10 m x 64 m)
// ---------------------------------------------------------------------------

pub const MAP_DIMS: IVec3 = IVec3::new(256, 40, 256);
const GROUND_TOP: i32 = 3; // top solid ground voxel layer

#[allow(clippy::too_many_arguments)] // box-corner scalars read clearly at ~30 call sites
fn bx(g: &mut VoxelGrid, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, pal: u8) {
    g.fill_box(IVec3::new(x0, y0, z0), IVec3::new(x1, y1, z1), pal);
}

fn hash2(x: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (z as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

/// Simple deterministic LCG for layout variation (no RNG crate).
struct Lcg(u32);
impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n.max(1)
    }
}

#[allow(clippy::too_many_arguments)] // dimensions/palette scalars; 6 literal call sites
fn build_house(
    g: &mut VoxelGrid,
    cx: i32,
    cz: i32,
    w: i32,
    d: i32,
    wall_h: i32,
    wall: u8,
    roof: u8,
) {
    let y0 = GROUND_TOP + 1;
    let y_top = y0 + wall_h - 1;
    let (x0, x1) = (cx - w / 2, cx + w / 2 - 1);
    let (z0, z1) = (cz - d / 2, cz + d / 2 - 1);
    // Floor.
    bx(g, x0, y0, z0, x1, y0, z1, PAL_WOOD_PLANK);
    // Perimeter walls.
    for x in x0..=x1 {
        for y in y0..=y_top {
            g.set(IVec3::new(x, y, z0), wall);
            g.set(IVec3::new(x, y, z1), wall);
        }
    }
    for z in z0..=z1 {
        for y in y0..=y_top {
            g.set(IVec3::new(x0, y, z), wall);
            g.set(IVec3::new(x1, y, z), wall);
        }
    }
    // Door gap on +z face (2 wide, 6 tall) and window holes.
    for x in (cx - 1)..=cx {
        for y in y0..=(y0 + 5) {
            g.set(IVec3::new(x, y, z1), 0);
        }
    }
    let wy = y0 + wall_h / 2;
    for wx in [x0 + 2, x1 - 2] {
        g.set(IVec3::new(wx, wy, z0), 0);
        g.set(IVec3::new(wx, wy, z1), 0);
    }
    for wz in [z0 + 2, z1 - 2] {
        g.set(IVec3::new(x0, wy, wz), 0);
        g.set(IVec3::new(x1, wy, wz), 0);
    }
    // Stepped roof: 3 shrinking layers.
    for (inset, layer) in (-1..).zip(0..3) {
        let y = y_top + 1 + layer;
        bx(
            g,
            x0 + inset,
            y,
            z0 + inset,
            x1 - inset,
            y,
            z1 - inset,
            if layer == 2 { PAL_STONE_DARK } else { roof },
        );
    }
    // Chimney.
    bx(
        g,
        x1 - 1,
        y_top + 2,
        z0 + 1,
        x1 - 1,
        y_top + 5,
        z0 + 1,
        PAL_STONE,
    );
}

fn build_tower(g: &mut VoxelGrid, cx: i32, cz: i32) {
    let y0 = GROUND_TOP + 1;
    let h = 26;
    let y_top = y0 + h - 1;
    let r = 10;
    // Perimeter walls (stone), hollow interior.
    for x in (cx - r)..=(cx + r) {
        for y in y0..=y_top {
            g.set(IVec3::new(x, y, cz - r), PAL_STONE);
            g.set(IVec3::new(x, y, cz + r), PAL_STONE);
        }
    }
    for z in (cz - r)..=(cz + r) {
        for y in y0..=y_top {
            g.set(IVec3::new(cx - r, y, z), PAL_STONE);
            g.set(IVec3::new(cx + r, y, z), PAL_STONE);
        }
    }
    // Top platform + battlement teeth.
    bx(
        g,
        cx - r,
        y_top + 1,
        cz - r,
        cx + r,
        y_top + 1,
        cz + r,
        PAL_STONE_DARK,
    );
    for x in (cx - r)..=(cx + r) {
        if (x - cx) % 2 == 0 {
            g.set(IVec3::new(x, y_top + 2, cz - r), PAL_STONE);
            g.set(IVec3::new(x, y_top + 2, cz + r), PAL_STONE);
        }
    }
    for z in (cz - r)..=(cz + r) {
        if (z - cz) % 2 == 0 {
            g.set(IVec3::new(cx - r, y_top + 2, z), PAL_STONE);
            g.set(IVec3::new(cx + r, y_top + 2, z), PAL_STONE);
        }
    }
    // Interior straight stair flight along the -x wall (solid steps).
    for s in 0..(h - 4) {
        bx(
            g,
            cx - r + 1,
            y0,
            cz - r + 1 + s % 3,
            cx - r + 3,
            y0 + s,
            cz - r + 3 + s % 3,
            PAL_WOOD_PLANK,
        );
    }
    // Door gap.
    for y in y0..=(y0 + 6) {
        g.set(IVec3::new(cx - 1, y, cz + r), 0);
        g.set(IVec3::new(cx, y, cz + r), 0);
    }
}

fn build_tree(g: &mut VoxelGrid, x: i32, z: i32, h: i32) {
    let y0 = GROUND_TOP + 1;
    bx(g, x, y0, z, x, y0 + h - 1, z, PAL_TRUNK);
    let top = y0 + h;
    for (dy, r) in [(0, 3), (1, 3), (2, 2), (3, 1)] {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx * dx + dz * dz <= r * r + 1
                    && !hash2(x + dx * 7, z + dz * 7 + dy).is_multiple_of(11)
                {
                    g.set(IVec3::new(x + dx, top + dy, z + dz), PAL_LEAF);
                }
            }
        }
    }
}

fn fence_run(
    g: &mut VoxelGrid,
    mut x: i32,
    mut z: i32,
    dx: i32,
    dz: i32,
    len: i32,
    gap_at: Option<i32>,
) {
    let y0 = GROUND_TOP + 1;
    for i in 0..len {
        if gap_at.is_some_and(|gp| (i - gp).abs() < 3) {
            x += dx;
            z += dz;
            continue;
        }
        g.set(IVec3::new(x, y0, z), PAL_WOOD_DARK);
        g.set(IVec3::new(x, y0 + 1, z), PAL_WOOD_DARK);
        if i % 8 == 0 {
            g.set(IVec3::new(x, y0 + 2, z), PAL_TRUNK); // post
        }
        x += dx;
        z += dz;
    }
}

fn build_map_inner(aa_test: bool) -> VoxelGrid {
    let mut g = VoxelGrid::empty(MAP_DIMS);
    let mut rng = Lcg(0x5eed_1234);

    // Ground slab: dirt body, varied top layer, cross roads.
    bx(&mut g, 0, 0, 0, 255, GROUND_TOP - 1, 255, PAL_DIRT);
    for x in 0..256 {
        for z in 0..256 {
            let on_road_x = (124..=131).contains(&x);
            let on_road_z = (124..=131).contains(&z);
            let h = hash2(x, z) % 100;
            let pal = if on_road_x || on_road_z {
                PAL_SANDSTONE
            } else if h < 6 {
                PAL_DIRT
            } else if h < 9 {
                PAL_SAND
            } else {
                PAL_GRASS
            };
            g.set(IVec3::new(x, GROUND_TOP, z), pal);
        }
    }

    // Arena centre: disc floor, low ring wall with 4 gaps, centre lines + pillar.
    let (acx, acz) = (128, 128);
    for x in 80..=176 {
        for z in 80..=176 {
            let dx = x - acx;
            let dz = z - acz;
            let d2 = dx * dx + dz * dz;
            if d2 <= 44 * 44 {
                g.set(IVec3::new(x, GROUND_TOP + 1, z), PAL_ARENA_FLOOR);
            } else if d2 <= 49 * 49 {
                let gap = dx.abs() < 5 || dz.abs() < 5;
                if !gap {
                    bx(
                        &mut g,
                        x,
                        GROUND_TOP + 1,
                        z,
                        x,
                        GROUND_TOP + 2,
                        z,
                        PAL_CONCRETE,
                    );
                }
            }
        }
    }
    for x in 88..=168 {
        bx(
            &mut g,
            x,
            GROUND_TOP + 2,
            acz - 1,
            x,
            GROUND_TOP + 2,
            acz,
            PAL_ARENA_LINE,
        );
    }
    for z in 88..=168 {
        bx(
            &mut g,
            acx - 1,
            GROUND_TOP + 2,
            z,
            acx,
            GROUND_TOP + 2,
            z,
            PAL_ARENA_LINE,
        );
    }
    bx(
        &mut g,
        acx - 1,
        GROUND_TOP + 1,
        acz - 1,
        acx + 1,
        GROUND_TOP + 8,
        acz + 1,
        PAL_STONE,
    );
    g.set(IVec3::new(acx, GROUND_TOP + 9, acz), PAL_CYAN);

    // Houses (varied walls/roofs, stepped roofs).
    build_house(&mut g, 48, 48, 40, 32, 14, PAL_BRICK, PAL_ROOF_RED);
    build_house(&mut g, 204, 52, 36, 30, 12, PAL_WOOD_PLANK, PAL_ROOF_BLUE);
    build_house(&mut g, 52, 204, 36, 30, 13, PAL_SANDSTONE, PAL_ROOF_RED);
    build_house(&mut g, 204, 204, 44, 34, 16, PAL_CONCRETE, PAL_ROOF_BLUE);
    build_house(&mut g, 128, 36, 30, 24, 11, PAL_BRICK, PAL_ROOF_BLUE);
    build_house(&mut g, 36, 128, 28, 24, 11, PAL_WOOD_PLANK, PAL_ROOF_RED);

    // External stair flight up to a roof terrace beside the east house.
    for s in 0..16 {
        bx(
            &mut g,
            168 + s,
            GROUND_TOP + 1,
            96,
            168 + s,
            GROUND_TOP + 1 + s,
            99,
            PAL_STONE,
        );
    }
    bx(
        &mut g,
        184,
        GROUND_TOP + 16,
        94,
        196,
        GROUND_TOP + 16,
        101,
        PAL_WOOD_PLANK,
    );

    // Towers.
    build_tower(&mut g, 28, 220);
    build_tower(&mut g, 224, 32);

    // Pillars + pergola slab north of the arena.
    for px in [96, 112, 128, 144, 160] {
        bx(
            &mut g,
            px - 1,
            GROUND_TOP + 1,
            64,
            px + 1,
            GROUND_TOP + 13,
            66,
            PAL_STONE,
        );
    }
    bx(
        &mut g,
        92,
        GROUND_TOP + 14,
        62,
        164,
        GROUND_TOP + 14,
        68,
        PAL_WOOD_DARK,
    );

    // Fences (thin, 1 voxel) around two garden plots.
    fence_run(&mut g, 24, 80, 1, 0, 56, Some(28));
    fence_run(&mut g, 24, 80, 0, 1, 40, None);
    fence_run(&mut g, 176, 150, 1, 0, 56, Some(20));
    fence_run(&mut g, 176, 150, 0, 1, 44, None);

    // Trees + rock clusters (deterministic).
    for _ in 0..26 {
        let x = 12 + rng.below(232) as i32;
        let z = 12 + rng.below(232) as i32;
        if (x - acx).abs() < 56 && (z - acz).abs() < 56 {
            continue;
        }
        if hash2(x, z).is_multiple_of(3) {
            build_tree(&mut g, x, z, 10 + (rng.below(6) as i32));
        } else {
            let s = 2 + (rng.below(4) as i32);
            bx(
                &mut g,
                x,
                GROUND_TOP + 1,
                z,
                x + s,
                GROUND_TOP + 1 + s / 2,
                z + s,
                PAL_STONE,
            );
        }
    }

    // Perimeter boundary wall (1 voxel thick, with taller corner posts).
    for x in 0..256 {
        bx(
            &mut g,
            x,
            GROUND_TOP + 1,
            0,
            x,
            GROUND_TOP + 6,
            0,
            PAL_STONE_DARK,
        );
        bx(
            &mut g,
            x,
            GROUND_TOP + 1,
            255,
            x,
            GROUND_TOP + 6,
            255,
            PAL_STONE_DARK,
        );
    }
    for z in 0..256 {
        bx(
            &mut g,
            0,
            GROUND_TOP + 1,
            z,
            0,
            GROUND_TOP + 6,
            z,
            PAL_STONE_DARK,
        );
        bx(
            &mut g,
            255,
            GROUND_TOP + 1,
            z,
            255,
            GROUND_TOP + 6,
            z,
            PAL_STONE_DARK,
        );
    }

    if aa_test {
        add_aa_test_voxels(&mut g);
    }
    g
}

/// AA test voxel geometry (also spawn cube burst entities; see
/// `spawn_aa_test_geometry`). Distances are scaled to this 64 m map:
/// "80 m" from the plan becomes the far edge (~28 m from arena centre).
fn add_aa_test_voxels(g: &mut VoxelGrid) {
    let (acx, acz) = (128, 128);
    let y0 = GROUND_TOP + 1;
    // Thin poles at 5 m / 15 m / 28 m equivalents south of arena centre.
    for (dist_vox, pal) in [(20, PAL_WHITE), (60, PAL_BLACK), (112, PAL_WHITE)] {
        let z = acz + dist_vox;
        if z < 255 {
            bx(g, acx, y0, z, acx, y0 + 17, z, pal);
        }
    }
    // Thin fence segments at the same distances (horizontal runs).
    for (dist_vox, pal) in [(20, PAL_BLACK), (60, PAL_WHITE), (112, PAL_BLACK)] {
        let z = acz + dist_vox;
        if z < 255 {
            for x in (acx - 20)..=(acx + 20) {
                g.set(IVec3::new(x, y0, z), pal);
                g.set(IVec3::new(x, y0 + 1, z), pal);
            }
        }
    }
    // Stair-step diagonal silhouette against the sky.
    for s in 0..28 {
        bx(g, 84 + s, y0, 176, 84 + s, y0 + s, 179, PAL_HAZARD);
    }
    // High-contrast rooftop: white slab on black trim, flat-top block.
    bx(g, 186, y0, 176, 214, y0 + 12, 204, PAL_BRICK);
    bx(g, 185, y0 + 13, 175, 215, y0 + 13, 205, PAL_BLACK);
    bx(g, 185, y0 + 14, 175, 215, y0 + 14, 205, PAL_WHITE);
}

/// Deterministic voxel map (256x40x256). SWAP POINT for the merged shared
/// map: gameplay/world integration should replace this body's producer.
#[allow(dead_code)] // documented swap-point API; used by tests + future shared-map loader
pub fn build_render_map() -> VoxelGrid {
    // Unified at integration with server + prediction grids.
    // BR_MAP=procedural swaps in the remapped procedural map everywhere.
    shared::voxel::build_active_map()
}

// ---------------------------------------------------------------------------
// Greedy meshing with baked per-vertex AO
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct ChunkMeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl ChunkMeshData {
    #[allow(dead_code)]
    pub fn tris(&self) -> usize {
        self.indices.len() / 3
    }
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
    pub fn to_mesh(&self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors.clone())
        .with_inserted_indices(Indices::U32(self.indices.clone()))
    }
}

#[derive(Clone, Copy)]
struct FaceDir {
    axis: usize,
    sign: i32,
    shade: f32,
}

const FACES: [FaceDir; 6] = [
    FaceDir {
        axis: 0,
        sign: 1,
        shade: 0.80,
    },
    FaceDir {
        axis: 0,
        sign: -1,
        shade: 0.80,
    },
    FaceDir {
        axis: 1,
        sign: 1,
        shade: 1.00,
    },
    FaceDir {
        axis: 1,
        sign: -1,
        shade: 0.52,
    },
    FaceDir {
        axis: 2,
        sign: 1,
        shade: 0.68,
    },
    FaceDir {
        axis: 2,
        sign: -1,
        shade: 0.68,
    },
];

/// Baked AO multipliers for levels 0..=3. Floor raised 0.45 -> 0.52 (and
/// mid levels lifted slightly): fully-occluded corners stay grounded but no
/// longer render as muddy near-black blotches on close geometry.
const AO_FACTORS: [f32; 4] = [0.52, 0.68, 0.86, 1.0];

fn axis_comp(v: IVec3, axis: usize) -> i32 {
    [v.x, v.y, v.z][axis]
}
fn from_axes(axis: usize, a: i32, u_axis: usize, u: i32, v_axis: usize, v: i32) -> IVec3 {
    let mut c = [0; 3];
    c[axis] = a;
    c[u_axis] = u;
    c[v_axis] = v;
    IVec3::new(c[0], c[1], c[2])
}
fn step_vec(axis: usize, amt: i32) -> IVec3 {
    match axis {
        0 => IVec3::new(amt, 0, 0),
        1 => IVec3::new(0, amt, 0),
        _ => IVec3::new(0, 0, amt),
    }
}
fn solid(g: &VoxelGrid, v: IVec3) -> bool {
    g.get(v) != 0
}

/// Vertex AO level 0 (fully occluded) .. 3 (open) at one face corner.
/// `du`/`dv` are -1/+1 tangential directions from the corner voxel.
fn ao_level(
    g: &VoxelGrid,
    voxel: IVec3,
    face: FaceDir,
    u_axis: usize,
    v_axis: usize,
    du: i32,
    dv: i32,
) -> u8 {
    let base = voxel + step_vec(face.axis, face.sign);
    let s1 = solid(g, base + step_vec(u_axis, du));
    let s2 = solid(g, base + step_vec(v_axis, dv));
    let corner = solid(g, base + step_vec(u_axis, du) + step_vec(v_axis, dv));
    if s1 && s2 {
        0
    } else {
        3 - (s1 as u8 + s2 as u8 + corner as u8)
    }
}

/// Greedy-mesh one chunk of `grid` covering voxels `[min, max)` (global
/// voxel coords, clamped to grid). Hidden faces are culled against the
/// *global* grid, so chunk borders stay correct. Positions are chunk-local
/// metres (subtract `min`).
pub fn mesh_chunk(grid: &VoxelGrid, min: IVec3, max: IVec3) -> ChunkMeshData {
    let mut out = ChunkMeshData::default();
    let lo = IVec3::new(min.x.max(0), min.y.max(0), min.z.max(0));
    let hi = IVec3::new(
        max.x.min(grid.dims.x),
        max.y.min(grid.dims.y),
        max.z.min(grid.dims.z),
    );
    if (hi.x <= lo.x) || (hi.y <= lo.y) || (hi.z <= lo.z) {
        return out;
    }

    for face in FACES {
        let u_axis = (face.axis + 1) % 3;
        let v_axis = (face.axis + 2) % 3;
        let a0 = axis_comp(lo, face.axis);
        let a1 = axis_comp(hi, face.axis);
        let u0g = axis_comp(lo, u_axis);
        let u1g = axis_comp(hi, u_axis);
        let v0g = axis_comp(lo, v_axis);
        let v1g = axis_comp(hi, v_axis);
        let ulen = (u1g - u0g) as usize;
        let vlen = (v1g - v0g) as usize;
        if ulen == 0 || vlen == 0 {
            continue;
        }
        let mut mask = vec![0u8; ulen * vlen];
        let mut used = vec![false; ulen * vlen];

        for slice in a0..a1 {
            // Build the visible-face mask for this slice.
            for iv in 0..vlen {
                for iu in 0..ulen {
                    let voxel = from_axes(
                        face.axis,
                        slice,
                        u_axis,
                        u0g + iu as i32,
                        v_axis,
                        v0g + iv as i32,
                    );
                    let pal = grid.get(voxel);
                    let idx = iv * ulen + iu;
                    mask[idx] = if pal != 0 && grid.get(voxel + step_vec(face.axis, face.sign)) == 0
                    {
                        pal
                    } else {
                        0
                    };
                }
            }
            used.iter_mut().for_each(|u| *u = false);

            // Greedy rectangle expansion per palette.
            for iv in 0..vlen {
                for iu in 0..ulen {
                    let idx = iv * ulen + iu;
                    let pal = mask[idx];
                    if pal == 0 || used[idx] {
                        continue;
                    }
                    let mut w = 1usize;
                    while iu + w < ulen && !used[idx + w] && mask[idx + w] == pal {
                        w += 1;
                    }
                    let mut h = 1usize;
                    'grow: while iv + h < vlen {
                        for du in 0..w {
                            let j = (iv + h) * ulen + iu + du;
                            if used[j] || mask[j] != pal {
                                break 'grow;
                            }
                        }
                        h += 1;
                    }
                    for dvv in 0..h {
                        for duu in 0..w {
                            used[(iv + dvv) * ulen + iu + duu] = true;
                        }
                    }
                    emit_quad(
                        &mut out,
                        grid,
                        lo,
                        face,
                        u_axis,
                        v_axis,
                        slice,
                        u0g + iu as i32,
                        u0g + (iu + w) as i32,
                        v0g + iv as i32,
                        v0g + (iv + h) as i32,
                        pal,
                    );
                }
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn emit_quad(
    out: &mut ChunkMeshData,
    grid: &VoxelGrid,
    chunk_lo: IVec3,
    face: FaceDir,
    u_axis: usize,
    v_axis: usize,
    slice: i32,
    u0: i32,
    u1: i32,
    v0: i32,
    v1: i32,
    pal: u8,
) {
    let plane = slice + if face.sign > 0 { 1 } else { 0 };
    // Corner voxels (for AO sampling) and (u,v) positions of the 4 corners.
    let corner_uv = [(u0, v0), (u1 - 1, v0), (u1 - 1, v1 - 1), (u0, v1 - 1)];
    let corner_dirs = [(-1, -1), (1, -1), (1, 1), (-1, 1)]; // (du, dv)
    let normal = step_vec(face.axis, face.sign).as_vec3();
    let lin = palette_linear(pal);
    let base = out.positions.len() as u32;

    let mut aos = [3u8; 4];
    for (i, &(cu, cv)) in corner_uv.iter().enumerate() {
        let voxel = from_axes(face.axis, slice, u_axis, cu, v_axis, cv);
        let pos = from_axes(
            face.axis,
            plane,
            u_axis,
            corner_uv_pos(u0, u1, i, true),
            v_axis,
            corner_uv_pos(v0, v1, i, false),
        );
        let local = (pos - chunk_lo).as_vec3() * VOXEL_SIZE;
        let ao = ao_level(
            grid,
            voxel,
            face,
            u_axis,
            v_axis,
            corner_dirs[i].0,
            corner_dirs[i].1,
        );
        aos[i] = ao;
        // Small baked height tint on top of face shade + AO.
        let height_tint = 0.92 + 0.08 * (voxel.y.max(0) as f32 / grid.dims.y.max(1) as f32);
        let f = face.shade * height_tint * AO_FACTORS[ao as usize];
        // Deterministic coarse+fine detail at this corner point (mean ~1.0,
        // so overall luminance is preserved; see `detail_multiplier`).
        let detail = detail_multiplier(pos, pal);
        out.positions.push(local.to_array());
        out.normals.push(normal.to_array());
        out.colors.push([
            lin[0] * f * detail[0],
            lin[1] * f * detail[1],
            lin[2] * f * detail[2],
            1.0,
        ]);
    }

    // Flip-quad heuristic: choose the diagonal that avoids interpolating
    // across the brighter pair (standard voxel-AO anisotropy fix).
    let flip = aos[0] as i32 + aos[2] as i32 > aos[1] as i32 + aos[3] as i32;
    let tris: [[u32; 3]; 2] = if face.sign > 0 {
        if flip {
            [[0, 1, 3], [1, 2, 3]]
        } else {
            [[0, 1, 2], [0, 2, 3]]
        }
    } else if flip {
        [[0, 3, 1], [1, 3, 2]]
    } else {
        [[0, 2, 1], [0, 3, 2]]
    };
    for t in tris {
        for v in t {
            out.indices.push(base + v);
        }
    }
}

fn corner_uv_pos(lo: i32, hi: i32, corner: usize, is_u: bool) -> i32 {
    // corners: 0=(u0,v0) 1=(u1,v0) 2=(u1,v1) 3=(u0,v1)
    match (is_u, corner) {
        (true, 0) | (true, 3) => lo,
        (true, _) => hi,
        (false, 0) | (false, 1) => lo,
        (false, _) => hi,
    }
}

// ---------------------------------------------------------------------------
// Install + systems
// ---------------------------------------------------------------------------

pub fn install(app: &mut App) {
    let aa_test = std::env::var("AA_TEST").map(|v| v == "1").unwrap_or(false);

    // Build the grid synchronously so `WorldGrid` exists before Startup.
    let grid = Arc::new(if aa_test {
        // Dedicated AA test scene keeps its bespoke geometry.
        build_map_inner(true)
    } else {
        build_render_map()
    });
    app.insert_resource(WorldGrid(grid.clone()));
    app.insert_resource(QualitySettings::default());
    app.insert_resource(RenderStats::default());
    app.init_resource::<RenderToast>();
    app.insert_resource(WarmupState::default());
    app.insert_resource(AaTestEnabled(aa_test));
    // AntiAliasPlugin (SMAA/TAA/FXAA/CAS) already comes from DefaultPlugins
    // via bevy's "3d" feature (verified in bevy_internal default_plugins.rs);
    // WireframePlugin is NOT in DefaultPlugins, so add it for F5.
    app.add_plugins(WireframePlugin::default());
    // Gradient sky dome (sky.rs): +1 draw call, horizon baked from this
    // module's DistanceFog colour, sun glow aligned to SUN_POSITION.
    crate::sky::install(app);

    app.add_systems(
        Startup,
        (
            create_chunk_material,
            spawn_voxel_world,
            spawn_warmup_cube,
            spawn_aa_test_geometry,
            spawn_render_toast,
        )
            .chain(),
    );
    app.add_systems(
        Update,
        (
            handle_keys,
            probe_adapter,
            // Apply preset side effects after the probe/keys so the
            // adapter-resolved preset is the first one ever applied.
            apply_preset_side_effects
                .after(probe_adapter)
                .after(handle_keys),
            apply_quality_to_cameras.after(probe_adapter),
            warmup_tick,
        ),
    );
    app.add_systems(Update, update_render_toast.after(handle_keys));
    // Subtle breathing daylight tints run after the preset side effects so
    // the per-frame tint overrides the static base colour set on preset change.
    app.add_systems(Update, breathe_daylight.after(apply_preset_side_effects));
    // Subtle breathing linear-fog span runs after `apply_quality_to_cameras`
    // resets the base fog each frame, overlaying only the distance span.
    app.add_systems(Update, breathe_fog.after(apply_quality_to_cameras));

    info!(
        "render: WorldGrid ready {}x{}x{} voxels ({} m), AA_TEST={}, keys F2 preset / F3 AA / F4 CAS / F5 wireframe / F6 fog",
        grid.dims.x,
        grid.dims.y,
        grid.dims.z,
        grid.dims.x as f32 * VOXEL_SIZE,
        aa_test
    );
    if aa_test {
        info!(
            "AA_TEST=1: thin poles/fences at 5m/15m/28m(scaled 80m) south of arena centre, stair diagonal, \
             white/black rooftop, cube burst + pink respawn-cut marker at arena centre. \
             Cycle F3 (AA), F2 (preset), F4 (CAS); teleport the camera to the marker to check TAA history reset."
        );
    }
}

// Ice (PAL_ICE) deliberately stays opaque: neither shipped map places any
// ice/glass voxel, and flipping this single shared material to a blend
// alpha mode would move EVERY chunk into the transparent pass (per-chunk
// sorting artefacts, changed draw structure) for zero visible voxels.
// Revisit with a split transparent chunk mesh if a map ever ships glass.
fn create_chunk_material(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let handle = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 1.0,
        metallic: 0.0,
        ..default()
    });
    commands.insert_resource(ChunkMaterial(handle));
}

fn spawn_voxel_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    grid: Res<WorldGrid>,
    settings: Res<QualitySettings>,
    mat: Res<ChunkMaterial>,
    mut stats: ResMut<RenderStats>,
) {
    let view_distance = settings.view_distance();
    let dims = grid.get().dims;
    // Chunk-spawn culling centre = ARENA_CENTER, the 64 m maps' centre
    // (large400's centre is (200,200)).
    let n_chunks = (
        (dims.x + CHUNK_SIZE - 1) / CHUNK_SIZE,
        (dims.y + CHUNK_SIZE - 1) / CHUNK_SIZE,
        (dims.z + CHUNK_SIZE - 1) / CHUNK_SIZE,
    );
    for cz in 0..n_chunks.2 {
        for cy in 0..n_chunks.1 {
            for cx in 0..n_chunks.0 {
                let min = IVec3::new(cx * CHUNK_SIZE, cy * CHUNK_SIZE, cz * CHUNK_SIZE);
                let max = min + IVec3::splat(CHUNK_SIZE);
                let center = ((min + max) / 2).as_vec3() * VOXEL_SIZE;
                let dist = (center - ARENA_CENTER).length();
                if dist > view_distance {
                    stats.chunks_skipped_view_distance += 1;
                    continue;
                }
                let data = mesh_chunk(grid.get(), min, max);
                if data.is_empty() {
                    stats.chunks_empty += 1;
                    continue;
                }
                stats.total_vertices += data.positions.len() as u32;
                stats.total_indices += data.indices.len() as u32;
                stats.chunks_spawned += 1;
                let world_min = min.as_vec3() * VOXEL_SIZE;
                commands.spawn((
                    Mesh3d(meshes.add(data.to_mesh())),
                    MeshMaterial3d(mat.0.clone()),
                    Transform::from_translation(world_min),
                    Name::new(format!("chunk_{cx}_{cy}_{cz}")),
                ));
            }
        }
    }
    info!(
        "voxel chunks: spawned={} skipped_view_distance={} empty={} vertices={} indices={} tris={} draw_calls~={} view_distance={:.0}m",
        stats.chunks_spawned,
        stats.chunks_skipped_view_distance,
        stats.chunks_empty,
        stats.total_vertices,
        stats.total_indices,
        stats.total_tris(),
        stats.draw_calls(),
        view_distance
    );
}

fn spawn_warmup_cube(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mat: Res<ChunkMaterial>,
    mut warmup: ResMut<WarmupState>,
) {
    let e = commands
        .spawn((
            Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))),
            MeshMaterial3d(mat.0.clone()),
            Transform::from_xyz(ARENA_CENTER.x, 2.0, ARENA_CENTER.z),
            Name::new("WarmupCube"),
        ))
        .id();
    warmup.entity = Some(e);
    warmup.frames_alive = 0;
}

fn warmup_tick(mut commands: Commands, mut warmup: ResMut<WarmupState>) {
    if warmup.done {
        return;
    }
    if let Some(e) = warmup.entity {
        warmup.frames_alive += 1;
        if warmup.frames_alive >= 2 {
            commands.entity(e).despawn();
            warmup.entity = None;
            warmup.done = true;
            info!(
                "render warm-up: cube despawned after {} frames (pipeline warm)",
                warmup.frames_alive
            );
        }
    }
}

fn spawn_aa_test_geometry(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    aa_test: Res<AaTestEnabled>,
) {
    if !aa_test.0 {
        return;
    }
    let white = materials.add(Color::srgb(0.95, 0.95, 0.95));
    let black = materials.add(Color::srgb(0.05, 0.05, 0.05));
    let pink = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.2, 0.8),
        emissive: LinearRgba::new(1.5, 0.2, 1.2, 1.0),
        ..default()
    });
    // Deterministic mini-cube "particle burst" ring around arena centre.
    let mut rng = Lcg(0xaa17_0001);
    for i in 0..28 {
        let ang = (rng.below(628) as f32) / 100.0;
        let rad = 3.0 + (rng.below(700) as f32) / 100.0;
        let y = 1.2 + (rng.below(300) as f32) / 100.0;
        let s = 0.18 + (rng.below(20) as f32) / 100.0;
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(s, s, s))),
            MeshMaterial3d(if i % 2 == 0 {
                white.clone()
            } else {
                black.clone()
            }),
            Transform::from_xyz(
                ARENA_CENTER.x + ang.cos() * rad,
                y,
                ARENA_CENTER.z + ang.sin() * rad,
            ),
            Name::new(format!("AA_TEST_burst_cube_{i}")),
        ));
    }
    // Respawn/teleport cut marker: a tall emissive pillar at arena centre.
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.8, 4.0, 0.8))),
        MeshMaterial3d(pink),
        Transform::from_xyz(ARENA_CENTER.x + 6.0, 3.0, ARENA_CENTER.z),
        Name::new("AA_TEST_RESPAWN_MARKER"),
    ));
    info!(
        "AA_TEST geometry spawned (burst cubes + respawn marker; voxel poles/fences/stairs/rooftop are in the grid)"
    );
}

/// Adapter probe. `RenderAdapterInfo` IS inserted into the main world by
/// bevy_render's `RenderResources::unpack_into` (verified in
/// registry bevy_render-0.20.1/src/settings.rs), so `Option<Res<...>>`
/// here resolves once the renderer exists; we retry for a few frames and
/// fall back to Medium. `wgpu::DeviceType` is not re-exported by
/// bevy_render 0.20.1, so match its Debug name instead of adding a dep.
fn probe_adapter(mut settings: ResMut<QualitySettings>, adapter: Option<Res<RenderAdapterInfo>>) {
    if settings.adapter_resolved {
        return;
    }
    if let Some(info) = adapter {
        let kind = format!("{:?}", info.device_type);
        let mut preset = match kind.as_str() {
            "DiscreteGpu" => QualityPreset::High,
            "IntegratedGpu" | "Cpu" | "VirtualGpu" => QualityPreset::Low,
            _ => QualityPreset::Medium,
        };
        // BR_PRESET=low|medium|high overrides the adapter-derived preset
        // (screenshot/bench forcing, e.g. High bloom capture on an
        // integrated-GPU dev box that would otherwise probe Low).
        // BR_AA below still wins over the preset's default AA mode.
        if let Ok(v) = std::env::var("BR_PRESET") {
            preset = match v.to_ascii_lowercase().as_str() {
                "low" => QualityPreset::Low,
                "high" => QualityPreset::High,
                "medium" => QualityPreset::Medium,
                _ => preset,
            };
        }
        settings.preset = preset;
        settings.aa_mode = default_aa_for_preset(preset);
        // BR_AA=fsr1|smaa|taa|fxaa|off overrides the preset default
        // (screenshot/bench verification of AA modes).
        if let Ok(v) = std::env::var("BR_AA") {
            settings.aa_mode = match v.to_ascii_lowercase().as_str() {
                "fsr1" => AaMode::Fsr1,
                "smaa" => AaMode::Smaa,
                "taa" => AaMode::Taa,
                "fxaa" => AaMode::Fxaa,
                _ => AaMode::Off,
            };
        }
        settings.render_scale = shared::quality_preset(preset).render_scale;
        settings.adapter_resolved = true;
        info!(
            "adapter: name={:?} device_type={} backend={:?} -> preset {} (aa={}, render_scale={})",
            info.name,
            kind,
            info.backend,
            preset_name(preset),
            settings.aa_mode.name(),
            settings.render_scale
        );
    } else {
        settings.adapter_probe_frames += 1;
        if settings.adapter_probe_frames > 180 {
            settings.adapter_resolved = true;
            warn!(
                "adapter: RenderAdapterInfo not seen after 180 frames, falling back to Medium preset"
            );
        }
    }
}

/// Update: F2 cycles the quality preset, F3 the AA mode, F4 toggles CAS,
/// F5 toggles wireframe and F6 cycles fog density. Each press also arms
/// [`RenderToast`] with a confirmation line for [`RENDER_TOAST_S`] seconds;
/// the toast resource is optional so bare tests without it still work.
fn handle_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut settings: ResMut<QualitySettings>,
    mut wireframe_cfg: Option<ResMut<WireframeConfig>>,
    mut toast: Option<ResMut<RenderToast>>,
) {
    if keys.just_pressed(KeyCode::F2) {
        settings.preset = next_preset(settings.preset);
        settings.aa_mode = default_aa_for_preset(settings.preset);
        settings.render_scale = settings.table().render_scale;
        info!(
            "quality preset -> {} (aa={}, render_scale={}, view_distance={:.0}m, shadow_map={})",
            preset_name(settings.preset),
            settings.aa_mode.name(),
            settings.render_scale,
            settings.view_distance(),
            settings.table().shadow_map_size
        );
        if let Some(t) = toast.as_deref_mut() {
            t.text = quality_toast_line(settings.preset);
            t.timer = RENDER_TOAST_S;
        }
    }
    if keys.just_pressed(KeyCode::F3) {
        settings.aa_mode = settings.aa_mode.next();
        info!("AA mode -> {}", settings.aa_mode.name());
        if let Some(t) = toast.as_deref_mut() {
            t.text = aa_toast_line(settings.aa_mode);
            t.timer = RENDER_TOAST_S;
        }
    }
    if keys.just_pressed(KeyCode::F4) {
        settings.cas_enabled = !settings.cas_enabled;
        info!(
            "CAS sharpening -> {} (strength {:.2} at render_scale {:.2})",
            if settings.cas_enabled { "on" } else { "off" },
            cas_strength_for_render_scale_eased(settings.render_scale),
            settings.render_scale
        );
        if let Some(t) = toast.as_deref_mut() {
            t.text = cas_toast_line(settings.cas_enabled);
            t.timer = RENDER_TOAST_S;
        }
    }
    if keys.just_pressed(KeyCode::F5) {
        settings.wireframe = !settings.wireframe;
        if let Some(cfg) = wireframe_cfg.as_deref_mut() {
            cfg.global = settings.wireframe;
        }
        info!(
            "wireframe -> {}",
            if settings.wireframe { "on" } else { "off" }
        );
        if let Some(t) = toast.as_deref_mut() {
            t.text = wireframe_toast_line(settings.wireframe);
            t.timer = RENDER_TOAST_S;
        }
    }
    if keys.just_pressed(KeyCode::F6) {
        settings.fog_density_idx = (settings.fog_density_idx + 1) % FOG_CYCLE_LEN;
        if let FogFalloff::Linear { start, end } = settings.fog_falloff() {
            info!(
                "fog -> linear {:.0}m..{:.0}m (preset fog cycle)",
                start, end
            );
        }
        if let Some(t) = toast.as_deref_mut() {
            t.text = fog_toast_line(settings.fog_density_idx);
            t.timer = RENDER_TOAST_S;
        }
    }
}

/// Side effects that only run when the preset / render scale changes:
/// directional shadow map size (dynamic `DirectionalLightShadowMap`
/// resource), cascade distances, window render-scale fallback, and
/// (indirectly) camera far plane via `apply_quality_to_cameras`.
///
/// Render scale: `MainPassResolutionOverride` renders the main pass at
/// `window_physical * render_scale`; the TAA resolve (or the final
/// composite blit for non-temporal modes) upscales into the full-size
/// destination. Low preset therefore gets temporal upscaling at 0.70x
/// without shrinking the window. FSR-style spatial upscaling would slot
/// into the same override (see docs/FSR_SPIKE.md).
#[allow(clippy::too_many_arguments)] // Bevy system params (ECS-injected; grouping needs a SystemParam refactor)
fn apply_preset_side_effects(
    mut settings: ResMut<QualitySettings>,
    mut shadow_map: Option<ResMut<DirectionalLightShadowMap>>,
    mut ambient: Option<ResMut<GlobalAmbientLight>>,
    mut lights: Query<(Entity, &mut DirectionalLight, &mut Transform), With<DirectionalLight>>,
    mut commands: Commands,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut cameras: Query<(Entity, &Camera), With<Camera3d>>,
    mut fsr1s: Query<&mut crate::fsr1::Fsr1Easu>,
) {
    let preset_changed = settings.applied_preset != Some(settings.preset);
    let scale_changed =
        (settings.applied_render_scale - settings.render_scale).abs() > f32::EPSILON;
    if !preset_changed && !scale_changed {
        return;
    }
    let table = settings.table();

    if preset_changed {
        if let Some(sm) = shadow_map.as_deref_mut() {
            sm.size = table.shadow_map_size as usize;
        }
        let cascades = table.shadow_cascades as usize;
        let cfg = CascadeShadowConfigBuilder {
            num_cascades: cascades,
            minimum_distance: 0.0,
            maximum_distance: table.shadow_distance_m,
            first_cascade_far_bound: (table.shadow_distance_m * 0.35).max(1.0),
            overlap_proportion: 0.1,
        }
        .build();
        // `DirectionalLight::default()` has `shadow_maps_enabled: false`, so
        // cascade config alone never cast a shadow. Enable + tune the sun
        // here (sun spawn stays in main.rs). Biases stay at Bevy defaults:
        // at 1024px/40m a texel is ~4 cm, well under the 25 cm voxel, so
        // the default normal bias (~1.8 texels) does not detach shadows.
        for (e, mut light, mut transform) in lights.iter_mut() {
            light.shadow_maps_enabled = true;
            light.contact_shadows_enabled = false;
            light.color = sun_color();
            light.illuminance = SUN_ILLUMINANCE_LUX;
            light.shadow_depth_bias = DirectionalLight::DEFAULT_SHADOW_DEPTH_BIAS;
            light.shadow_normal_bias = DirectionalLight::DEFAULT_SHADOW_NORMAL_BIAS;
            transform.translation = SUN_POSITION;
            transform.look_at(Vec3::ZERO, Vec3::Y);
            commands.entity(e).insert(cfg.clone());
        }
        if let Some(a) = ambient.as_deref_mut() {
            a.color = ambient_color();
            a.brightness = AMBIENT_BRIGHTNESS;
        }
        info!(
            "preset applied: shadow_map_size={} cascades={} shadow_distance={:.0}m view_distance={:.0}m fog=linear {:.0}..{:.0}m exposure_ev100={} ambient={}",
            table.shadow_map_size,
            cascades,
            table.shadow_distance_m,
            table.view_distance_m,
            table.fog_start_m,
            table.fog_end_m,
            EXPOSURE_EV100,
            AMBIENT_BRIGHTNESS
        );
    }

    if scale_changed {
        // Undo the old window-shrink fallback if it was ever applied.
        for mut window in windows.iter_mut() {
            window.resolution.set_scale_factor_override(None);
        }
        let physical = windows
            .iter()
            .next()
            .map(|w| w.resolution.physical_size())
            .unwrap_or(UVec2::new(1280, 720));
        for (entity, _camera) in cameras.iter_mut() {
            if settings.render_scale >= 0.999 {
                commands
                    .entity(entity)
                    .remove::<MainPassResolutionOverride>();
            } else {
                let scaled = UVec2::new(
                    ((physical.x as f32 * settings.render_scale) as u32).max(1),
                    ((physical.y as f32 * settings.render_scale) as u32).max(1),
                );
                commands
                    .entity(entity)
                    .insert(MainPassResolutionOverride(scaled));
            }
        }
        for mut f in fsr1s.iter_mut() {
            f.scale = settings.render_scale.clamp(0.5, 1.0);
        }
        info!(
            "render scale -> {:.2} via MainPassResolutionOverride ({}x{} -> {}x{}); upscaled by {} resolve",
            settings.render_scale,
            physical.x,
            physical.y,
            (physical.x as f32 * settings.render_scale) as u32,
            (physical.y as f32 * settings.render_scale) as u32,
            match settings.aa_mode {
                AaMode::Taa => "TAA temporal",
                _ => "composite blit (non-temporal AA; TAA recommended below 1.0x)",
            }
        );
    }

    settings.applied_preset = Some(settings.preset);
    settings.applied_render_scale = settings.render_scale;
}

/// Slow breathing daylight tints: writes only the sun and ambient sky-fill
/// colours from the smoothstep-eased [`sun_color_at_eased`] /
/// [`ambient_color_at_eased`] helpers at elapsed time every frame (after
/// `apply_preset_side_effects`); the legacy raw [`sun_color_at`] /
/// [`ambient_color_at`] stay unchanged for compatibility/tests. Illuminance,
/// shadows, ambient brightness, and light transforms are untouched; zero
/// preset dependence so F2 does not pop.
fn breathe_daylight(
    time: Res<Time>,
    mut lights: Query<&mut DirectionalLight>,
    mut ambient: Option<ResMut<GlobalAmbientLight>>,
) {
    let t = time.elapsed_secs();
    let sun = sun_color_at_eased(t);
    for mut light in &mut lights {
        light.color = sun;
    }
    if let Some(a) = ambient.as_deref_mut() {
        a.color = ambient_color_at_eased(t);
    }
}

/// Slow breathing fog: overlays both the linear span breath
/// ([`fog_breath_span_eased`]) and the synced subtle haze-tint breath
/// ([`fog_color_at_eased`]) on every camera's [`DistanceFog`] at elapsed time
/// every frame (after `apply_quality_to_cameras`, which resets the base fog);
/// the legacy raw [`fog_breath_span`] / [`fog_color_at`] helpers stay
/// unchanged for compatibility/tests. Only the linear falloff span and the
/// fog colour are written; all other camera/fog settings are untouched, and
/// non-linear base falloffs are left unchanged.
fn breathe_fog(time: Res<Time>, settings: Res<QualitySettings>, mut fogs: Query<&mut DistanceFog>) {
    let t = time.elapsed_secs();
    if let FogFalloff::Linear { start, end } = settings.fog_falloff() {
        let (s, e) = fog_breath_span_eased(start, end, t);
        let color = fog_color_at_eased(t);
        for mut fog in &mut fogs {
            fog.falloff = FogFalloff::Linear { start: s, end: e };
            fog.color = color;
        }
    }
}

/// Enforce preset/AA state on every Camera3d each frame (cheap; usually
/// one camera). Inserts/removes AA components only on mismatch — notably
/// it never re-inserts TAA while active, and Bevy resets TAA history
/// internally via `TemporalAntiAliasing::reset` when a fresh TAA
/// component is inserted (mode change / camera cut by gameplay code).
/// MSAA is forced Off (plan: no MSAA; TAA requires it).
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy system params / Query tuple
fn apply_quality_to_cameras(
    mut commands: Commands,
    settings: Res<QualitySettings>,
    mut cameras: Query<
        (
            Entity,
            Option<&mut Msaa>,
            Option<&mut Projection>,
            Option<&mut DistanceFog>,
            Option<&Fxaa>,
            Option<&Smaa>,
            Option<&TemporalAntiAliasing>,
            Option<&crate::fsr1::Fsr1Easu>,
            Option<&mut ContrastAdaptiveSharpening>,
            Option<&mut Exposure>,
            Option<&mut Tonemapping>,
            Option<&mut ColorGrading>,
            Option<&Bloom>,
            Option<&Vignette>,
            Option<&Camera>,
        ),
        With<Camera3d>,
    >,
) {
    let table = settings.table();
    let fog = settings.fog_falloff();
    let cas_strength = cas_strength_for_render_scale_eased(settings.render_scale);
    let cas_effective = settings.cas_enabled && cas_strength > 0.0;
    for (
        entity,
        msaa,
        projection,
        fog_q,
        fxaa,
        smaa,
        taa,
        fsr1,
        cas,
        exposure,
        tonemapping,
        grading_q,
        bloom_q,
        vignette_q,
        camera_q,
    ) in cameras.iter_mut()
    {
        if let Some(mut m) = msaa
            && *m != Msaa::Off
        {
            *m = Msaa::Off;
        }
        if let Some(mut proj) = projection
            && let Projection::Perspective(p) = &mut *proj
        {
            p.far = table.view_distance_m;
        }
        // Base fog span and static base tint; the `breathe_fog` system runs
        // after this system each frame and overlays the slow +/-1.5% breath on
        // the linear falloff plus the synced breathing fog tint (whose
        // midpoint equals the legacy Color::srgb(0.72, 0.80, 0.90) base above).
        match fog_q {
            Some(mut f) => {
                f.falloff = fog.clone();
            }
            None => {
                commands.entity(entity).insert(DistanceFog {
                    color: Color::srgb(0.72, 0.80, 0.90),
                    falloff: fog.clone(),
                    ..default()
                });
            }
        }
        // Pin exposure + tonemapper (TonyMcMapface = Bevy's neutral default,
        // plan RENDERING filmic) on every preset: costs nothing on iGPUs and
        // stops other systems from drifting the image. Only writes on
        // mismatch, so this is not a per-frame mutation.
        match exposure {
            Some(mut e) => {
                if e.ev100 != EXPOSURE_EV100 {
                    e.ev100 = EXPOSURE_EV100;
                }
            }
            None => {
                commands.entity(entity).insert(Exposure {
                    ev100: EXPOSURE_EV100,
                });
            }
        }
        match tonemapping {
            Some(mut t) => {
                if *t != Tonemapping::TonyMcMapface {
                    *t = Tonemapping::TonyMcMapface;
                }
            }
            None => {
                commands.entity(entity).insert(Tonemapping::TonyMcMapface);
            }
        }

        let aa_ok = match settings.aa_mode {
            AaMode::Off => fxaa.is_none() && smaa.is_none() && taa.is_none() && fsr1.is_none(),
            AaMode::Fsr1 => fsr1.is_some() && fxaa.is_none() && smaa.is_none() && taa.is_none(),
            AaMode::Smaa => smaa.is_some() && fxaa.is_none() && taa.is_none() && fsr1.is_none(),
            AaMode::Taa => taa.is_some() && fxaa.is_none() && smaa.is_none() && fsr1.is_none(),
            AaMode::Fxaa => fxaa.is_some() && smaa.is_none() && taa.is_none() && fsr1.is_none(),
        };
        if !aa_ok {
            let mut ent = commands.entity(entity);
            ent.remove::<(
                Fxaa,
                Smaa,
                crate::fsr1::Fsr1Easu,
                TemporalAntiAliasing,
                TemporalJitter,
                MipBias,
                DepthPrepass,
                MotionVectorPrepass,
            )>()
            .insert(Msaa::Off);
            match settings.aa_mode {
                AaMode::Off => {}
                AaMode::Fsr1 => {
                    ent.insert(crate::fsr1::Fsr1Easu {
                        scale: settings.render_scale.clamp(0.5, 1.0),
                    });
                }
                AaMode::Smaa => {
                    ent.insert(Smaa::default());
                }
                AaMode::Taa => {
                    // reset:true by default -> history cleared on (re)insert.
                    ent.insert(TemporalAntiAliasing::default());
                }
                AaMode::Fxaa => {
                    ent.insert(Fxaa::default());
                }
            }
            info!("camera {}: AA mode -> {}", entity, settings.aa_mode.name());
        }

        match cas {
            Some(mut c) => {
                if c.enabled != cas_effective {
                    c.enabled = cas_effective;
                }
                if (c.sharpening_strength - cas_strength).abs() > f32::EPSILON {
                    c.sharpening_strength = cas_strength;
                }
                if c.denoise {
                    c.denoise = false;
                }
            }
            None => {
                commands.entity(entity).insert(ContrastAdaptiveSharpening {
                    enabled: cas_effective,
                    sharpening_strength: cas_strength,
                    denoise: false,
                });
            }
        }

        // Grading builds on X1's tonemapping/exposure pin above:
        // ColorGrading is a required Camera3d component applied inside
        // that same tonemapping pass (no extra pass on any preset).
        match grading_q {
            Some(mut g) => {
                if (g.global.post_saturation - POST_SATURATION).abs() > f32::EPSILON {
                    g.global.post_saturation = POST_SATURATION;
                }
            }
            None => {
                let mut g = ColorGrading::default();
                g.global.post_saturation = POST_SATURATION;
                commands.entity(entity).insert(g);
            }
        }

        // Bloom/vignette (High only, world cameras only). Overlay
        // cameras with no clear colour (the viewmodel camera) are
        // excluded: a second bloom/vignette pass over the viewmodel
        // would double-apply the effect and waste a mip chain.
        let is_overlay = camera_q.is_some_and(|c| matches!(c.clear_color, ClearColorConfig::None));
        let want_bloom = if is_overlay {
            None
        } else {
            bloom_for_preset(settings.preset)
        };
        match (want_bloom, bloom_q) {
            (Some(want), Some(existing)) => {
                let stale = (existing.intensity - want.intensity).abs() > f32::EPSILON
                    || (existing.prefilter.threshold - want.prefilter.threshold).abs()
                        > f32::EPSILON
                    || existing.composite_mode != want.composite_mode;
                if stale {
                    commands.entity(entity).insert(want);
                }
            }
            (Some(want), None) => {
                commands.entity(entity).insert(want);
            }
            (None, Some(_)) => {
                commands.entity(entity).remove::<Bloom>();
            }
            (None, None) => {}
        }
        let want_vignette = if is_overlay {
            None
        } else {
            vignette_for_preset(settings.preset)
        };
        match (want_vignette, vignette_q) {
            (Some(want), Some(existing)) => {
                if (existing.intensity - want.intensity).abs() > f32::EPSILON
                    || (existing.radius - want.radius).abs() > f32::EPSILON
                {
                    commands.entity(entity).insert(want);
                }
            }
            (Some(want), None) => {
                commands.entity(entity).insert(want);
            }
            (None, Some(_)) => {
                commands.entity(entity).remove::<Vignette>();
            }
            (None, None) => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Tests (pure: map builder + mesher + preset logic, no Bevy app needed)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_shape() {
        assert_eq!(PALETTE_NAMES.len(), 32);
        assert_eq!(PALETTE_NAMES[0], "empty");
        assert_eq!(PALETTE_RGB[0], [0, 0, 0]);
    }

    #[test]
    fn detail_multiplier_is_deterministic_bounded_and_centred() {
        let p = IVec3::new(7, 3, 11);
        assert_eq!(
            detail_multiplier(p, PAL_GRASS),
            detail_multiplier(p, PAL_GRASS)
        );
        // Mean ~1.0 (luminance preserved), bounded, and actually varying;
        // organic surfaces must vary more than accent/metal palettes.
        let spread = |pal: u8| -> (f32, f32, f32, f32) {
            let (mut sum, mut sumsq, mut lo, mut hi) = (0.0f32, 0.0f32, f32::MAX, 0.0f32);
            let mut n = 0u32;
            for x in 0..16 {
                for y in 0..16 {
                    for z in 0..16 {
                        let m = detail_multiplier(IVec3::new(x, y, z), pal);
                        for c in m {
                            assert!(
                                (0.80..=1.20).contains(&c),
                                "pal {pal} multiplier {c} out of bounds"
                            );
                            sum += c;
                            sumsq += c * c;
                            lo = lo.min(c);
                            hi = hi.max(c);
                            n += 1;
                        }
                    }
                }
            }
            let mean = sum / n as f32;
            let var = (sumsq / n as f32 - mean * mean).max(0.0);
            (mean, var.sqrt(), lo, hi)
        };
        let (mean, std_grass, lo, hi) = spread(PAL_GRASS);
        assert!(
            (0.96..=1.04).contains(&mean),
            "grass detail mean {mean} must stay centred on 1.0"
        );
        assert!(
            hi > lo + 0.05,
            "grass detail must actually vary: {lo}..{hi}"
        );
        let (_, std_metal, _, _) = spread(PAL_METAL);
        assert!(
            std_grass > std_metal * 1.5,
            "organic {std_grass} should exceed metal {std_metal}"
        );
    }

    #[test]
    fn palette_separation_for_structural_ids() {
        let lum = |pal: u8| -> f32 {
            let c = PALETTE_RGB[pal as usize];
            0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32
        };
        let sat = |pal: u8| -> i32 {
            let c = PALETTE_RGB[pal as usize];
            *c.iter().max().unwrap() as i32 - *c.iter().min().unwrap() as i32
        };
        // Ground vs plateau dirt vs wood: hue and luminance all separated.
        assert!(PALETTE_RGB[PAL_GRASS as usize][1] > PALETTE_RGB[PAL_GRASS as usize][0] + 40);
        assert!(PALETTE_RGB[PAL_DIRT as usize][0] > PALETTE_RGB[PAL_DIRT as usize][1]);
        assert!(lum(PAL_WOOD_PLANK) > lum(PAL_DIRT) + 30.0);
        assert!(lum(PAL_WOOD_PLANK) > lum(PAL_WOOD_DARK) + 40.0);
        // Stone family: stairs clearly darker than cover stone.
        assert!(lum(PAL_STONE) > lum(PAL_STONE_DARK) + 30.0);
        // Sandstone (saturated, towers) vs sand (pale, platforms).
        assert!(lum(PAL_SAND) > lum(PAL_SANDSTONE) + 25.0);
        assert!(sat(PAL_SANDSTONE) > sat(PAL_SAND) + 10);
        // Canopy darker than ground; metal cool vs concrete neutral.
        assert!(lum(PAL_GRASS) > lum(PAL_LEAF) + 20.0);
        let metal = PALETTE_RGB[PAL_METAL as usize];
        let concrete = PALETTE_RGB[PAL_CONCRETE as usize];
        assert!(metal[2] as i32 - metal[0] as i32 > 20);
        assert!((concrete[2] as i32 - concrete[0] as i32).abs() < 10);
    }

    #[test]
    fn meshing_with_detail_is_deterministic() {
        let mut g = VoxelGrid::empty(IVec3::new(4, 4, 4));
        g.set(IVec3::new(1, 1, 1), PAL_GRASS);
        let a = mesh_chunk(&g, IVec3::ZERO, IVec3::new(4, 4, 4));
        let b = mesh_chunk(&g, IVec3::ZERO, IVec3::new(4, 4, 4));
        assert_eq!(a.colors, b.colors);
        assert_eq!(a.indices, b.indices);
        assert!(
            a.colors.iter().all(|c| c[3] == 1.0),
            "chunk alpha stays opaque"
        );
        // Detail must be visible somewhere on the cube's 24 corners.
        assert!(a.colors.windows(2).any(|w| w[0] != w[1]));
    }

    #[test]
    fn map_is_deterministic_and_sized() {
        let a = build_render_map();
        let b = build_render_map();
        assert_eq!(a.dims, MAP_DIMS);
        assert_eq!(a.dims, IVec3::new(256, 40, 256));
        assert_eq!(a.voxels, b.voxels);
        assert!(a.voxels.iter().any(|&v| v != 0));
        // Tower A column exists (shared map feature at voxels 32..40^3).
        assert_ne!(a.get(IVec3::new(36, 10, 36)), 0);
        assert_eq!(a.get(IVec3::new(128, 20, 128)), 0); // open sky over plateau
    }

    #[test]
    fn single_voxel_cube_has_12_tris() {
        let mut g = VoxelGrid::empty(IVec3::new(4, 4, 4));
        g.set(IVec3::new(1, 1, 1), PAL_WOOD_PLANK);
        let data = mesh_chunk(&g, IVec3::ZERO, IVec3::new(4, 4, 4));
        assert_eq!(data.positions.len(), 24);
        assert_eq!(data.indices.len(), 36);
        assert_eq!(data.tris(), 12);
    }

    #[test]
    fn greedy_merges_solid_block_to_6_quads() {
        let mut g = VoxelGrid::empty(IVec3::new(8, 8, 8));
        // 8x2x8 solid slab: greedy should emit exactly 6 quads = 12 tris.
        g.fill_box(IVec3::new(0, 3, 0), IVec3::new(7, 4, 7), PAL_STONE);
        let data = mesh_chunk(&g, IVec3::ZERO, IVec3::new(8, 8, 8));
        assert_eq!(
            data.tris(),
            12,
            "expected fully merged block, got {} tris",
            data.tris()
        );
        assert_eq!(data.positions.len(), 24);
    }

    #[test]
    fn greedy_respects_palette_boundaries() {
        // Two adjacent voxels of different palettes along x: top faces must
        // stay separate (2 top quads instead of 1 merged).
        let mut g = VoxelGrid::empty(IVec3::new(4, 4, 4));
        g.set(IVec3::new(1, 1, 1), PAL_STONE);
        g.set(IVec3::new(2, 1, 1), PAL_WOOD_PLANK);
        let data = mesh_chunk(&g, IVec3::ZERO, IVec3::new(4, 4, 4));
        // Shared side face culled; total quads = 12 - 2 (shared pair counted
        // once each way) ... compute: each voxel 6 faces, shared face of each
        // removed => 10 quads = 20 tris, no merging across palettes.
        assert_eq!(data.tris(), 20);
    }

    #[test]
    fn ao_darkens_occluded_corner() {
        let mut g = VoxelGrid::empty(IVec3::new(6, 6, 6));
        let face = FACES[2]; // +y
        let v = IVec3::new(2, 2, 2);
        g.set(v, PAL_STONE);
        // Open corner -> level 3.
        assert_eq!(ao_level(&g, v, face, 2, 0, -1, -1), 3);
        // One side + corner occluder -> 3-(1+0+1)=1.
        g.set(IVec3::new(1, 3, 2), PAL_STONE); // side1 (-u)
        g.set(IVec3::new(1, 3, 1), PAL_STONE); // corner (-u,-v)
        assert_eq!(ao_level(&g, v, face, 2, 0, -1, -1), 1);
        // Both sides -> 0.
        g.set(IVec3::new(2, 3, 1), PAL_STONE); // side2 (-v)
        assert_eq!(ao_level(&g, v, face, 2, 0, -1, -1), 0);
    }

    #[test]
    fn preset_and_aa_cycles() {
        assert_eq!(next_preset(QualityPreset::Low), QualityPreset::Medium);
        assert_eq!(next_preset(QualityPreset::High), QualityPreset::Low);
        assert_eq!(default_aa_for_preset(QualityPreset::Low), AaMode::Smaa);
        assert_eq!(default_aa_for_preset(QualityPreset::Medium), AaMode::Taa);
        assert_eq!(default_aa_for_preset(QualityPreset::High), AaMode::Taa);
        assert_eq!(AaMode::Off.next(), AaMode::Fsr1);
        assert_eq!(AaMode::Fsr1.next(), AaMode::Smaa);
        assert_eq!(AaMode::Fxaa.next(), AaMode::Off);
        // quality_preset table sanity (shared contract).
        assert!(shared::quality_preset(QualityPreset::Low).view_distance_m >= 150.0);
        assert_eq!(FOG_CYCLE_LEN, 3);
        // Fog spans follow the preset table; F6 cycle positions rescale.
        // (FogFalloff has no PartialEq in Bevy 0.20, so match it out.)
        fn linear(f: FogFalloff) -> (f32, f32) {
            match f {
                FogFalloff::Linear { start, end } => (start, end),
                other => panic!("expected linear fog, got {other:?}"),
            }
        }
        let mut s = QualitySettings {
            preset: QualityPreset::Low,
            fog_density_idx: 0,
            ..Default::default()
        };
        assert_eq!(linear(s.fog_falloff()), (50.0, 130.0));
        s.fog_density_idx = 1;
        assert_eq!(linear(s.fog_falloff()), (85.0, 150.0));
        s.fog_density_idx = 2;
        assert_eq!(linear(s.fog_falloff()), (22.5, 78.0));
        s.preset = QualityPreset::High;
        s.fog_density_idx = 0;
        assert_eq!(linear(s.fog_falloff()), (140.0, 340.0));
    }

    #[test]
    fn fog_breath_scale_bounded_periodic_and_guards() {
        let amp = FOG_BREATH_AMP;
        let rate = FOG_BREATH_RAD_PER_S;
        assert!((amp - 0.015).abs() < 1e-6, "amp = {amp}");
        assert!((rate - 0.31).abs() < 1e-6, "rate = {rate}");
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(fog_breath_scale(t), 1.0, "non-finite t = {t}");
        }
        assert!((fog_breath_scale(0.0) - 1.0).abs() < 1e-6);
        let crest = std::f32::consts::PI / (2.0 * rate);
        assert!((fog_breath_scale(crest) - (1.0 + amp)).abs() < 1e-6);
        let trough = 3.0 * std::f32::consts::PI / (2.0 * rate);
        assert!((fog_breath_scale(trough) - (1.0 - amp)).abs() < 1e-6);
        let period = std::f32::consts::TAU / rate;
        assert!((fog_breath_scale(1.7 + period) - fog_breath_scale(1.7)).abs() < 1e-5);
        for i in 0..100 {
            let t = i as f32 * 0.1;
            let k = fog_breath_scale(t);
            assert!(k.is_finite(), "k finite at t = {t}");
            assert!(
                k >= 1.0 - amp - 1e-5 && k <= 1.0 + amp + 1e-5,
                "k = {k} bounded at t = {t}"
            );
            assert!(k > 0.0, "k positive at t = {t}");
        }
        let a = fog_breath_scale(0.73);
        let b = fog_breath_scale(0.73);
        assert_eq!(a.to_bits(), b.to_bits());
    }

    #[test]
    fn fog_breath_span_scales_base_and_guards() {
        let amp = FOG_BREATH_AMP;
        let rate = FOG_BREATH_RAD_PER_S;
        let bases: [(f32, f32); 4] = [(50.0, 130.0), (140.0, 340.0), (22.5, 78.0), (85.0, 150.0)];
        let crest = std::f32::consts::PI / (2.0 * rate);
        let trough = 3.0 * std::f32::consts::PI / (2.0 * rate);
        let period = std::f32::consts::TAU / rate;
        for (s, e) in bases {
            let (s0, e0) = fog_breath_span(s, e, 0.0);
            assert!((s0 - s).abs() < 1e-4 && (e0 - e).abs() < 1e-4);
            let (sc, ec) = fog_breath_span(s, e, crest);
            assert!((sc - s * (1.0 + amp)).abs() < 1e-3, "crest start {sc}");
            assert!((ec - e * (1.0 + amp)).abs() < 1e-3, "crest end {ec}");
            let (st, et) = fog_breath_span(s, e, trough);
            assert!((st - s * (1.0 - amp)).abs() < 1e-3, "trough start {st}");
            assert!((et - e * (1.0 - amp)).abs() < 1e-3, "trough end {et}");
            let (s1, e1) = fog_breath_span(s, e, 1.7);
            let (s2, e2) = fog_breath_span(s, e, 1.7 + period);
            assert!((s1 - s2).abs() < 1e-3 && (e1 - e2).abs() < 1e-3);
        }
        let (base_start, base_end) = (50.0f32, 130.0f32);
        for i in 0..100 {
            let t = i as f32 * 0.1;
            let (s, e) = fog_breath_span(base_start, base_end, t);
            assert!(s.is_finite() && e.is_finite(), "finite at t = {t}");
            assert!(s <= e, "ordered at t = {t}: {s} <= {e}");
            assert!(
                s >= base_start * (1.0 - amp) - 1e-3 && s <= base_start * (1.0 + amp) + 1e-3,
                "start bounded at t = {t}: {s}"
            );
            assert!(
                e >= base_end * (1.0 - amp) - 1e-3 && e <= base_end * (1.0 + amp) + 1e-3,
                "end bounded at t = {t}: {e}"
            );
        }
        let (a, b) = fog_breath_span(f32::NAN, 100.0, 0.0);
        assert!((a - 0.0).abs() < 1e-6 && (b - 100.0).abs() < 1e-6);
        let (a, b) = fog_breath_span(50.0, f32::INFINITY, 0.0);
        assert!((a - 50.0).abs() < 1e-6 && (b - 50.0).abs() < 1e-6);
        let (a, b) = fog_breath_span(-10.0, 50.0, 0.0);
        assert!((a - 0.0).abs() < 1e-6 && (b - 50.0).abs() < 1e-6);
        let (a, b) = fog_breath_span(80.0, 20.0, 0.0);
        assert!((a - 80.0).abs() < 1e-6 && (b - 80.0).abs() < 1e-6);
        assert_eq!(fog_breath_span(f32::NAN, f32::NAN, 0.0), (0.0, 0.0));
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let (s, e) = fog_breath_span(50.0, 130.0, t);
            assert!((s - 50.0).abs() < 1e-6 && (e - 130.0).abs() < 1e-6);
        }
        let p = fog_breath_span(50.0, 130.0, 0.73);
        let q = fog_breath_span(50.0, 130.0, 0.73);
        assert_eq!(p.0.to_bits(), q.0.to_bits());
        assert_eq!(p.1.to_bits(), q.1.to_bits());
    }

    #[test]
    fn fog_color_breath_bounded_periodic_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};

        fn ch(c: Color) -> [f32; 3] {
            let s = c.to_srgba();
            [s.red, s.green, s.blue]
        }

        let cool = FOG_TINT_COOL_RGB;
        let warm = FOG_TINT_WARM_RGB;
        let rate = FOG_BREATH_RAD_PER_S;
        let base = [0.72f32, 0.80, 0.90];
        // Midpoint of cool and warm equals the legacy static base fog tint.
        for i in 0..3 {
            let mid = (cool[i] + warm[i]) * 0.5;
            assert!(
                (mid - base[i]).abs() < 1e-6,
                "fog midpoint channel {i}: {mid} vs {}",
                base[i]
            );
        }
        // Red < green < blue ordering preserved at both ends (cool haze).
        assert!(cool[0] < cool[1] && cool[1] < cool[2]);
        assert!(warm[0] < warm[1] && warm[1] < warm[2]);
        // Non-finite guards fall back to the static base tint.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = ch(fog_color_at(bad_t));
            for i in 0..3 {
                assert!(
                    (got[i] - base[i]).abs() < 1e-6,
                    "fog bad_t={bad_t} channel {i}: {} vs {}",
                    got[i],
                    base[i]
                );
            }
        }
        // t = 0 -> midpoint, crest -> warm, trough -> cool.
        let zero = ch(fog_color_at(0.0));
        let crest = ch(fog_color_at(FRAC_PI_2 / rate));
        let trough = ch(fog_color_at(3.0 * FRAC_PI_2 / rate));
        for i in 0..3 {
            assert!(
                (zero[i] - base[i]).abs() < 1e-6,
                "fog t=0 channel {i}: {} vs {}",
                zero[i],
                base[i]
            );
            assert!(
                (crest[i] - warm[i]).abs() < 1e-6,
                "fog crest channel {i}: {} vs {}",
                crest[i],
                warm[i]
            );
            assert!(
                (trough[i] - cool[i]).abs() < 1e-6,
                "fog trough channel {i}: {} vs {}",
                trough[i],
                cool[i]
            );
        }
        // Periodic in t with TAU / rate.
        let a = ch(fog_color_at(1.7));
        let b = ch(fog_color_at(1.7 + TAU / rate));
        for i in 0..3 {
            assert!(
                (a[i] - b[i]).abs() < 1e-5,
                "fog period channel {i}: {} vs {}",
                a[i],
                b[i]
            );
        }
        // 100-sample sweep: finite, bounded between cool and warm, deterministic.
        let lo: [f32; 3] = [
            cool[0].min(warm[0]),
            cool[1].min(warm[1]),
            cool[2].min(warm[2]),
        ];
        let hi: [f32; 3] = [
            cool[0].max(warm[0]),
            cool[1].max(warm[1]),
            cool[2].max(warm[2]),
        ];
        for i in 0..100 {
            let t = i as f32 * 0.1;
            let c = ch(fog_color_at(t));
            for k in 0..3 {
                assert!(c[k].is_finite(), "fog non-finite at t={t} channel {k}");
                assert!(
                    (lo[k] - 1e-5..=hi[k] + 1e-5).contains(&c[k]),
                    "fog out of bounds at t={t} channel {k}: {}",
                    c[k]
                );
            }
            assert!(c[0] < c[1] && c[1] < c[2], "fog ordering at t={t}: {c:?}");
            let again = ch(fog_color_at(t));
            assert_eq!(c, again, "fog nondeterministic at t={t}");
        }
        let d1 = ch(fog_color_at(0.73));
        let d2 = ch(fog_color_at(0.73));
        assert_eq!(d1, d2);
    }

    #[test]
    fn fog_color_breath_midpoint_and_formula_match() {
        use std::f32::consts::TAU;

        fn ch(c: Color) -> [f32; 3] {
            let s = c.to_srgba();
            [s.red, s.green, s.blue]
        }

        let cool = FOG_TINT_COOL_RGB;
        let warm = FOG_TINT_WARM_RGB;
        let rate = FOG_BREATH_RAD_PER_S;
        let base = [0.72f32, 0.80, 0.90];
        // Exact lerp formula at sample times (including negative and t = 0).
        for t in [-2.0f32, -0.4, 0.0, 0.5, 1.7, 4.2, 9.0] {
            let s = 0.5 + 0.5 * (t * rate).sin();
            let got = ch(fog_color_at(t));
            for i in 0..3 {
                let expected = cool[i] + (warm[i] - cool[i]) * s;
                assert!(
                    (got[i] - expected).abs() < 1e-6,
                    "fog formula t={t} channel {i}: {} vs {expected}",
                    got[i]
                );
            }
            let srgb = fog_color_at(t).to_srgba();
            assert!(
                (srgb.alpha - 1.0).abs() < 1e-6,
                "fog alpha t={t}: {}",
                srgb.alpha
            );
        }
        let zero = ch(fog_color_at(0.0));
        for i in 0..3 {
            assert!(
                (zero[i] - base[i]).abs() < 1e-6,
                "fog t=0 base channel {i}: {} vs {}",
                zero[i],
                base[i]
            );
        }
        // 200-sample sweep: channels stay in 0..=1 and strictly positive.
        for i in 0..200 {
            let t = i as f32 * 0.15;
            let c = ch(fog_color_at(t));
            for (k, v) in c.iter().enumerate() {
                assert!(v.is_finite(), "fog non-finite at t={t} channel {k}");
                assert!(
                    (-1e-5..=1.0 + 1e-5).contains(v),
                    "fog out of unit range at t={t} channel {k}: {v}"
                );
                assert!(*v > 0.0, "fog non-positive at t={t} channel {k}: {v}");
            }
        }
        let d1 = ch(fog_color_at(2.1));
        let d2 = ch(fog_color_at(2.1));
        assert_eq!(d1, d2);
        // Period ~20.3 s.
        let period = TAU / rate;
        assert!(period > 20.0 && period < 20.5, "period = {period}");
    }

    #[test]
    fn fog_breath_eased_scale_and_span_match_legacy_at_peaks_and_guard_non_finite() {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};

        let amp = FOG_BREATH_AMP;
        let rate = FOG_BREATH_RAD_PER_S;
        let crest = FRAC_PI_2 / rate;
        let trough = 3.0 * FRAC_PI_2 / rate;
        let crossing = PI / rate;
        // Zero crossings and the crest/trough match the legacy raw curve.
        for t in [0.0, crossing] {
            assert!(
                (fog_breath_scale_eased(t) - 1.0).abs() < 1e-6,
                "eased crossing t={t}"
            );
        }
        assert!((fog_breath_scale_eased(crest) - (1.0 + amp)).abs() < 1e-6);
        assert!((fog_breath_scale_eased(trough) - (1.0 - amp)).abs() < 1e-6);
        for t in [crest, trough, 0.0, crossing] {
            assert!(
                (fog_breath_scale_eased(t) - fog_breath_scale(t)).abs() < 1e-6,
                "scale parity t={t}"
            );
        }
        // Smoothstep shoulders move faster than the raw sine.
        let upper = FRAC_PI_2 / 2.0 / rate;
        let lower = -upper;
        let upper_eased = fog_breath_scale_eased(upper);
        let upper_legacy = fog_breath_scale(upper);
        assert!(
            upper_eased > upper_legacy,
            "upper shoulder {upper_eased} vs {upper_legacy}"
        );
        assert!(upper_eased <= 1.0 + amp + 1e-6);
        let lower_eased = fog_breath_scale_eased(lower);
        let lower_legacy = fog_breath_scale(lower);
        assert!(
            lower_eased < lower_legacy,
            "lower shoulder {lower_eased} vs {lower_legacy}"
        );
        assert!(lower_eased >= 1.0 - amp - 1e-6);
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(fog_breath_scale_eased(bad_t), 1.0, "bad t={bad_t}");
        }
        let period = TAU / rate;
        assert!(
            (fog_breath_scale_eased(1.3 + period) - fog_breath_scale_eased(1.3)).abs() < 1e-5,
            "eased scale periodic"
        );
        // Span parity at peaks/crossings, sanitised base for non-finite t.
        let bases: [(f32, f32); 4] = [(20.0, 80.0), (0.0, 50.0), (-5.0, 10.0), (50.0, 10.0)];
        let sanitised: [(f32, f32); 4] = [(20.0, 80.0), (0.0, 50.0), (0.0, 10.0), (50.0, 50.0)];
        for (idx, (s, e)) in bases.iter().enumerate() {
            for t in [crest, trough, 0.0, crossing] {
                let (es, ee) = fog_breath_span_eased(*s, *e, t);
                let (ls, le) = fog_breath_span(*s, *e, t);
                assert!((es - ls).abs() < 1e-5, "span start parity {es} vs {ls}");
                assert!((ee - le).abs() < 1e-5, "span end parity {ee} vs {le}");
            }
            for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    fog_breath_span_eased(*s, *e, bad_t),
                    sanitised[idx],
                    "non-finite t={bad_t} base={s},{e}"
                );
            }
            let (ue_s, ue_e) = fog_breath_span_eased(*s, *e, upper);
            let (ul_s, ul_e) = fog_breath_span(*s, *e, upper);
            assert!(ue_e > ul_e, "eased shoulder end {ue_e} vs {ul_e}");
            assert!(ue_s >= ul_s - 1e-6);
            let (bs, be) = sanitised[idx];
            for i in 0..=1000 {
                let t = i as f32 * 0.1;
                let (a, b) = fog_breath_span_eased(*s, *e, t);
                let (c, d) = fog_breath_span_eased(*s, *e, t);
                assert!(a.is_finite() && b.is_finite(), "finite at t={t}");
                assert!(a >= 0.0 && b >= 0.0, "non-negative at t={t}");
                assert!(a <= b, "ordered at t={t}: {a} <= {b}");
                assert!(
                    a >= bs * (1.0 - amp) - 1e-3 && a <= bs * (1.0 + amp) + 1e-3,
                    "start bounded at t={t}: {a}"
                );
                assert!(
                    b >= be * (1.0 - amp) - 1e-3 && b <= be * (1.0 + amp) + 1e-3,
                    "end bounded at t={t}: {b}"
                );
                if bs > 0.0 && be > 0.0 {
                    let ratio_out = b / a;
                    let ratio_base = be / bs;
                    assert!(
                        (ratio_out - ratio_base).abs() < 1e-3,
                        "ratio at t={t}: {ratio_out} vs {ratio_base}"
                    );
                }
                assert_eq!(a.to_bits(), c.to_bits());
                assert_eq!(b.to_bits(), d.to_bits());
            }
        }
    }

    #[test]
    fn fog_color_at_eased_parity_bounds_and_non_finite() {
        use std::f32::consts::{FRAC_PI_2, PI};

        fn ch(c: Color) -> [f32; 3] {
            let s = c.to_srgba();
            [s.red, s.green, s.blue]
        }

        let cool = FOG_TINT_COOL_RGB;
        let warm = FOG_TINT_WARM_RGB;
        let rate = FOG_BREATH_RAD_PER_S;
        let base = [0.72f32, 0.80, 0.90];
        let crest = FRAC_PI_2 / rate;
        let trough = 3.0 * FRAC_PI_2 / rate;
        let crossing = PI / rate;
        for t in [crest, trough, 0.0, crossing] {
            let e = ch(fog_color_at_eased(t));
            let l = ch(fog_color_at(t));
            for i in 0..3 {
                assert!(
                    (e[i] - l[i]).abs() < 1e-5,
                    "fog eased parity t={t} ch={i}: {} vs {}",
                    e[i],
                    l[i]
                );
            }
        }
        let zero = ch(fog_color_at_eased(0.0));
        let crest_c = ch(fog_color_at_eased(crest));
        let trough_c = ch(fog_color_at_eased(trough));
        for i in 0..3 {
            assert!((zero[i] - base[i]).abs() < 1e-6, "t=0 ch={i}");
            assert!((crest_c[i] - warm[i]).abs() < 1e-6, "crest ch={i}");
            assert!((trough_c[i] - cool[i]).abs() < 1e-6, "trough ch={i}");
        }
        let upper = FRAC_PI_2 / 2.0 / rate;
        let lower = -upper;
        let ue = ch(fog_color_at_eased(upper));
        let ul = ch(fog_color_at(upper));
        let le = ch(fog_color_at_eased(lower));
        let ll = ch(fog_color_at(lower));
        for i in 0..3 {
            // Each shoulder channel sits between the legacy raw value and the
            // endpoint it moves toward (fog blue runs opposite red/green).
            if warm[i] >= cool[i] {
                assert!(ue[i] >= ul[i] - 1e-6 && ue[i] <= warm[i] + 1e-6);
                assert!(le[i] <= ll[i] + 1e-6 && le[i] >= cool[i] - 1e-6);
            } else {
                assert!(ue[i] <= ul[i] + 1e-6 && ue[i] >= warm[i] - 1e-6);
                assert!(le[i] >= ll[i] - 1e-6 && le[i] <= cool[i] + 1e-6);
            }
        }
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = ch(fog_color_at_eased(bad_t));
            let srgba = fog_color_at_eased(bad_t).to_srgba();
            for i in 0..3 {
                assert!(
                    (got[i] - base[i]).abs() < 1e-6,
                    "non-finite t={bad_t} ch={i}: {} vs {}",
                    got[i],
                    base[i]
                );
            }
            assert!((srgba.alpha - 1.0).abs() < 1e-6);
        }
        for i in 0..=1000 {
            let t = i as f32 * 0.1;
            let c = ch(fog_color_at_eased(t));
            let again = ch(fog_color_at_eased(t));
            let srgba = fog_color_at_eased(t).to_srgba();
            for k in 0..3 {
                let lo = cool[k].min(warm[k]);
                let hi = cool[k].max(warm[k]);
                assert!(c[k].is_finite(), "finite t={t} ch={k}");
                assert!(
                    (lo - 1e-5..=hi + 1e-5).contains(&c[k]),
                    "bounded t={t} ch={k}: {} not in {lo}..={hi}",
                    c[k]
                );
            }
            assert!(c[0] < c[1] && c[1] < c[2], "ordering t={t}: {c:?}");
            assert!((srgba.alpha - 1.0).abs() < 1e-6);
            assert_eq!(c, again, "deterministic t={t}");
        }
    }

    #[test]
    fn post_fx_gated_to_high_preset() {
        // Plan post-FX rule: Low/Medium get no optional post FX.
        assert!(bloom_for_preset(QualityPreset::Low).is_none());
        assert!(bloom_for_preset(QualityPreset::Medium).is_none());
        assert!(vignette_for_preset(QualityPreset::Low).is_none());
        assert!(vignette_for_preset(QualityPreset::Medium).is_none());
        let bloom = bloom_for_preset(QualityPreset::High).expect("High bloom");
        assert!(bloom.intensity > 0.0 && bloom.intensity <= 0.15);
        // HDR threshold above sunlit diffuse voxels/sky (~1-2 HDR units).
        assert!(bloom.prefilter.threshold >= 1.5);
        assert_eq!(bloom.composite_mode, BloomCompositeMode::Additive);
        let vig = vignette_for_preset(QualityPreset::High).expect("High vignette");
        assert!(vig.intensity > 0.0 && vig.intensity <= 0.25);
        assert!(vig.radius >= 0.85);
    }

    #[test]
    fn cas_strength_tied_to_render_scale() {
        let s070 = cas_strength_for_render_scale(0.70);
        let s085 = cas_strength_for_render_scale(0.85);
        let s100 = cas_strength_for_render_scale(1.0);
        assert!((s070 - 0.72).abs() < 1e-5, "0.70 -> {s070}");
        assert!((s085 - 0.36).abs() < 1e-5, "0.85 -> {s085}");
        assert_eq!(s100, 0.0, "native res: CAS off");
        assert!(s070 > s085 && s085 > s100);
        // Clamped outside the preset range.
        assert_eq!(cas_strength_for_render_scale(2.0), 0.0);
        assert!(cas_strength_for_render_scale(0.1) <= 0.85);
    }

    #[test]
    fn cas_strength_eased_settles_smoothly() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(cas_strength_for_render_scale_eased(bad), 0.0);
        }
        for scale in [1.0f32, 1.5, 2.0] {
            assert_eq!(cas_strength_for_render_scale_eased(scale), 0.0);
        }
        for scale in [0.5f32, 0.1, 0.0, -1.0] {
            let v = cas_strength_for_render_scale_eased(scale);
            assert!((v - 0.85).abs() < 1e-5, "{scale} -> {v}");
        }
        let mid_scale = 1.0 - 0.425 / 2.4;
        let mid = cas_strength_for_render_scale_eased(mid_scale);
        assert!((mid - cas_strength_for_render_scale(mid_scale)).abs() < 1e-5);
        assert!((mid - 0.425).abs() < 1e-5, "mid -> {mid}");
        let q_scale = 1.0 - 0.2125 / 2.4;
        let q = cas_strength_for_render_scale_eased(q_scale);
        assert!((q - 0.1328125).abs() < 1e-5, "quarter -> {q}");
        let t_scale = 1.0 - 0.6375 / 2.4;
        let t = cas_strength_for_render_scale_eased(t_scale);
        assert!((t - 0.7171875).abs() < 1e-5, "three-quarter -> {t}");
        let near = cas_strength_for_render_scale_eased(0.99);
        assert!(near > 0.0 && near <= 0.01, "near native -> {near}");
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let s = 0.5 + 0.5 * i as f32 / 99.0;
            let v = cas_strength_for_render_scale_eased(s);
            assert!(v.is_finite(), "non-finite at {s}");
            assert!(
                (-1e-5..=0.85 + 1e-5).contains(&v),
                "out of range at {s}: {v}"
            );
            assert!(v <= prev + 1e-5, "not non-increasing at {s}: {v} > {prev}");
            prev = v;
        }
        let a = cas_strength_for_render_scale_eased(0.83);
        let b = cas_strength_for_render_scale_eased(0.83);
        assert_eq!(a.to_bits(), b.to_bits());
    }

    #[test]
    fn cas_strength_eased_matches_legacy_and_smoothsteps_near_native() {
        let legacy070 = cas_strength_for_render_scale(0.70);
        assert!((legacy070 - 0.72).abs() < 1e-5);
        let eased070 = cas_strength_for_render_scale_eased(0.70);
        assert!(
            eased070 >= legacy070 + 1e-3,
            "eased 0.70 {eased070} vs legacy {legacy070}"
        );
        assert!(eased070 <= 0.85 + 1e-5);

        let legacy085 = cas_strength_for_render_scale(0.85);
        let eased085 = cas_strength_for_render_scale_eased(0.85);
        assert!(
            eased085 <= legacy085 - 1e-3,
            "eased 0.85 {eased085} vs legacy {legacy085}"
        );
        assert!(eased085 > 0.0);

        let legacy095 = cas_strength_for_render_scale(0.95);
        let eased095 = cas_strength_for_render_scale_eased(0.95);
        assert!(
            eased095 <= legacy095 - 1e-3,
            "eased 0.95 {eased095} vs legacy {legacy095}"
        );
        assert!(eased095 > 0.0 && eased095 <= 0.05, "eased 0.95 {eased095}");

        let legacy100 = cas_strength_for_render_scale(1.0);
        let eased100 = cas_strength_for_render_scale_eased(1.0);
        assert!((eased100 - legacy100).abs() < 1e-6);

        let legacy050 = cas_strength_for_render_scale(0.5);
        let eased050 = cas_strength_for_render_scale_eased(0.5);
        assert!((eased050 - legacy050).abs() < 1e-6);

        let legacy090 = cas_strength_for_render_scale(0.9);
        let eased090 = cas_strength_for_render_scale_eased(0.9);
        assert!(
            eased090 < legacy090 - 1e-3 && eased090 > 0.0,
            "eased 0.9 {eased090} vs legacy {legacy090}"
        );

        let legacy075 = cas_strength_for_render_scale(0.75);
        let eased075 = cas_strength_for_render_scale_eased(0.75);
        assert!(
            eased075 > legacy075 + 1e-3 && eased075 <= 0.85,
            "eased 0.75 {eased075} vs legacy {legacy075}"
        );

        for scale in [
            0.4f32, 0.5, 0.6, 0.645833, 0.7, 0.734375, 0.75, 0.8, 0.8229167, 0.85, 0.9, 0.95, 0.99,
            1.0, 1.1,
        ] {
            let eased = cas_strength_for_render_scale_eased(scale);
            let legacy = cas_strength_for_render_scale(scale);
            assert!(eased.is_finite(), "non-finite at {scale}");
            assert!(
                (-1e-5..=0.85 + 1e-5).contains(&eased),
                "out of range at {scale}: {eased}"
            );
            let weight = (legacy / 0.85).clamp(0.0, 1.0);
            if weight == 0.0 || weight == 1.0 || (weight - 0.5).abs() < 1e-6 {
                assert!(
                    (eased - legacy).abs() < 1e-5,
                    "parity at {scale}: {eased} vs {legacy}"
                );
            }
        }
        let a = cas_strength_for_render_scale_eased(0.83);
        let b = cas_strength_for_render_scale_eased(0.83);
        assert_eq!(a.to_bits(), b.to_bits());
        assert_eq!(a.to_bits(), a.to_bits());
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning compile-time constants is the test's intent
    fn saturation_builds_on_x1_tonemapping_pin() {
        // X1 (#16) pin kept untouched: EV100 9.7 on every preset.
        assert_eq!(EXPOSURE_EV100, 9.7);
        assert_eq!(EXPOSURE_EV100, Exposure::EV100_BLENDER);
        assert!(POST_SATURATION > 1.0 && POST_SATURATION <= 1.15);
    }

    #[test]
    fn daylight_breath_colors_bounded_periodic_and_guarded() {
        use std::f32::consts::{FRAC_PI_2, TAU};

        fn ch(c: Color) -> [f32; 3] {
            let s = c.to_srgba();
            [s.red, s.green, s.blue]
        }

        let sun_rate = SUN_LIGHT_BREATH_RAD_PER_S;
        let amb_rate = AMBIENT_LIGHT_BREATH_RAD_PER_S;
        assert!((sun_rate - 0.37).abs() < 1e-6, "sun_rate={sun_rate}");
        assert!((amb_rate - 0.27).abs() < 1e-6, "amb_rate={amb_rate}");
        let sun_cool = SUN_LIGHT_COOL_RGB;
        let sun_warm = SUN_LIGHT_WARM_RGB;
        let amb_cool = AMBIENT_LIGHT_COOL_RGB;
        let amb_warm = AMBIENT_LIGHT_WARM_RGB;
        assert_eq!(sun_cool, [1.0, 0.96, 0.90]);
        assert_eq!(sun_warm, [1.0, 0.94, 0.84]);
        assert_eq!(amb_cool, [0.58, 0.70, 0.96]);
        assert_eq!(amb_warm, [0.62, 0.74, 0.94]);

        // Midpoint of each cool/warm pair equals the legacy static tint.
        let sun_base = ch(sun_color());
        let amb_base = ch(ambient_color());
        for i in 0..3 {
            let sun_mid = (sun_cool[i] + sun_warm[i]) * 0.5;
            assert!(
                (sun_mid - sun_base[i]).abs() < 1e-6,
                "sun midpoint channel {i}: {sun_mid} vs {}",
                sun_base[i]
            );
            let amb_mid = (amb_cool[i] + amb_warm[i]) * 0.5;
            assert!(
                (amb_mid - amb_base[i]).abs() < 1e-6,
                "ambient midpoint channel {i}: {amb_mid} vs {}",
                amb_base[i]
            );
        }

        // Sun guards: non-finite falls back to the static tint exactly.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = ch(sun_color_at(bad_t));
            for i in 0..3 {
                assert!(
                    (got[i] - sun_base[i]).abs() < 1e-6,
                    "sun bad_t={bad_t} channel {i}: {} vs {}",
                    got[i],
                    sun_base[i]
                );
            }
        }
        // t = 0 -> midpoint, crest -> warm, trough -> cool.
        let sun_zero = ch(sun_color_at(0.0));
        let sun_crest = ch(sun_color_at(FRAC_PI_2 / sun_rate));
        let sun_trough = ch(sun_color_at(3.0 * FRAC_PI_2 / sun_rate));
        for i in 0..3 {
            assert!(
                (sun_zero[i] - sun_base[i]).abs() < 1e-6,
                "sun t=0 channel {i}: {} vs {}",
                sun_zero[i],
                sun_base[i]
            );
            assert!(
                (sun_crest[i] - sun_warm[i]).abs() < 1e-6,
                "sun crest channel {i}: {} vs {}",
                sun_crest[i],
                sun_warm[i]
            );
            assert!(
                (sun_trough[i] - sun_cool[i]).abs() < 1e-6,
                "sun trough channel {i}: {} vs {}",
                sun_trough[i],
                sun_cool[i]
            );
        }
        // Periodic in t with TAU / sun_rate.
        let sun_t = 1.3f32;
        let sun_a = ch(sun_color_at(sun_t));
        let sun_b = ch(sun_color_at(sun_t + TAU / sun_rate));
        for i in 0..3 {
            assert!(
                (sun_a[i] - sun_b[i]).abs() < 1e-5,
                "sun period channel {i}: {} vs {}",
                sun_a[i],
                sun_b[i]
            );
        }
        // 100-sample sweep: finite, bounded between cool and warm, red 1.0,
        // green at least blue, deterministic.
        let sun_lo: [f32; 3] = [
            sun_cool[0].min(sun_warm[0]),
            sun_cool[1].min(sun_warm[1]),
            sun_cool[2].min(sun_warm[2]),
        ];
        let sun_hi: [f32; 3] = [
            sun_cool[0].max(sun_warm[0]),
            sun_cool[1].max(sun_warm[1]),
            sun_cool[2].max(sun_warm[2]),
        ];
        for i in 0..100 {
            let t = i as f32 * 0.1;
            let c = ch(sun_color_at(t));
            for k in 0..3 {
                assert!(c[k].is_finite(), "sun non-finite at t={t} channel {k}");
                assert!(
                    (sun_lo[k] - 1e-5..=sun_hi[k] + 1e-5).contains(&c[k]),
                    "sun out of bounds at t={t} channel {k}: {}",
                    c[k]
                );
            }
            assert!((c[0] - 1.0).abs() < 1e-6, "sun red at t={t}: {}", c[0]);
            assert!(
                c[1] >= c[2] - 1e-6,
                "sun green/blue at t={t}: {} vs {}",
                c[1],
                c[2]
            );
            let again = ch(sun_color_at(t));
            assert_eq!(c, again, "sun nondeterministic at t={t}");
        }
        let sun_d1 = ch(sun_color_at(0.73));
        let sun_d2 = ch(sun_color_at(0.73));
        assert_eq!(sun_d1, sun_d2);

        // Ambient guards: non-finite falls back to the static tint exactly.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = ch(ambient_color_at(bad_t));
            for i in 0..3 {
                assert!(
                    (got[i] - amb_base[i]).abs() < 1e-6,
                    "ambient bad_t={bad_t} channel {i}: {} vs {}",
                    got[i],
                    amb_base[i]
                );
            }
        }
        let amb_zero = ch(ambient_color_at(0.0));
        let amb_crest = ch(ambient_color_at(FRAC_PI_2 / amb_rate));
        let amb_trough = ch(ambient_color_at(3.0 * FRAC_PI_2 / amb_rate));
        for i in 0..3 {
            assert!(
                (amb_zero[i] - amb_base[i]).abs() < 1e-6,
                "ambient t=0 channel {i}: {} vs {}",
                amb_zero[i],
                amb_base[i]
            );
            assert!(
                (amb_crest[i] - amb_warm[i]).abs() < 1e-6,
                "ambient crest channel {i}: {} vs {}",
                amb_crest[i],
                amb_warm[i]
            );
            assert!(
                (amb_trough[i] - amb_cool[i]).abs() < 1e-6,
                "ambient trough channel {i}: {} vs {}",
                amb_trough[i],
                amb_cool[i]
            );
        }
        // Periodic in t with TAU / amb_rate.
        let amb_a = ch(ambient_color_at(sun_t));
        let amb_b = ch(ambient_color_at(sun_t + TAU / amb_rate));
        for i in 0..3 {
            assert!(
                (amb_a[i] - amb_b[i]).abs() < 1e-5,
                "ambient period channel {i}: {} vs {}",
                amb_a[i],
                amb_b[i]
            );
        }
        // 100-sample sweep: finite, bounded between cool and warm, deterministic.
        let amb_lo: [f32; 3] = [
            amb_cool[0].min(amb_warm[0]),
            amb_cool[1].min(amb_warm[1]),
            amb_cool[2].min(amb_warm[2]),
        ];
        let amb_hi: [f32; 3] = [
            amb_cool[0].max(amb_warm[0]),
            amb_cool[1].max(amb_warm[1]),
            amb_cool[2].max(amb_warm[2]),
        ];
        for i in 0..100 {
            let t = i as f32 * 0.1;
            let c = ch(ambient_color_at(t));
            for k in 0..3 {
                assert!(c[k].is_finite(), "ambient non-finite at t={t} channel {k}");
                assert!(
                    (amb_lo[k] - 1e-5..=amb_hi[k] + 1e-5).contains(&c[k]),
                    "ambient out of bounds at t={t} channel {k}: {}",
                    c[k]
                );
            }
            let again = ch(ambient_color_at(t));
            assert_eq!(c, again, "ambient nondeterministic at t={t}");
        }
        let amb_d1 = ch(ambient_color_at(0.73));
        let amb_d2 = ch(ambient_color_at(0.73));
        assert_eq!(amb_d1, amb_d2);

        // Rates are incommensurate so warmth drifts against the sky fill.
        assert!((sun_rate - amb_rate).abs() > 0.05);
    }

    #[test]
    fn daylight_breath_matches_base_at_t0_and_stays_subtle() {
        use std::f32::consts::TAU;

        fn ch(c: Color) -> [f32; 3] {
            let s = c.to_srgba();
            [s.red, s.green, s.blue]
        }

        let sun_rate = SUN_LIGHT_BREATH_RAD_PER_S;
        let amb_rate = AMBIENT_LIGHT_BREATH_RAD_PER_S;
        let sun_cool = SUN_LIGHT_COOL_RGB;
        let sun_warm = SUN_LIGHT_WARM_RGB;
        let amb_cool = AMBIENT_LIGHT_COOL_RGB;
        let amb_warm = AMBIENT_LIGHT_WARM_RGB;
        let sun_base = ch(sun_color());
        let amb_base = ch(ambient_color());

        // Exact lerp formula at sample times (including negative and t = 0).
        for t in [-2.0f32, -0.4, 0.0, 0.5, 1.7, 4.2, 9.0] {
            let s_sun = 0.5 + 0.5 * (t * sun_rate).sin();
            let got_sun = ch(sun_color_at(t));
            let s_amb = 0.5 + 0.5 * (t * amb_rate).sin();
            let got_amb = ch(ambient_color_at(t));
            for i in 0..3 {
                let exp_sun = sun_cool[i] + (sun_warm[i] - sun_cool[i]) * s_sun;
                assert!(
                    (got_sun[i] - exp_sun).abs() < 1e-6,
                    "sun lerp at t={t} channel {i}: {} vs {}",
                    got_sun[i],
                    exp_sun
                );
                let exp_amb = amb_cool[i] + (amb_warm[i] - amb_cool[i]) * s_amb;
                assert!(
                    (got_amb[i] - exp_amb).abs() < 1e-6,
                    "ambient lerp at t={t} channel {i}: {} vs {}",
                    got_amb[i],
                    exp_amb
                );
            }
        }

        // Subtle amplitude bounds and 0..=1 range across a 200-sample sweep.
        for i in 0..200 {
            let t = i as f32 * 0.15;
            let sun = ch(sun_color_at(t));
            let amb = ch(ambient_color_at(t));
            assert!((sun[0] - sun_base[0]).abs() <= 1e-6, "sun red at t={t}");
            assert!(
                (sun[1] - sun_base[1]).abs() <= 0.01 + 1e-6,
                "sun green at t={t}: {} vs {}",
                sun[1],
                sun_base[1]
            );
            assert!(
                (sun[2] - sun_base[2]).abs() <= 0.03 + 1e-6,
                "sun blue at t={t}: {} vs {}",
                sun[2],
                sun_base[2]
            );
            assert!(
                (amb[0] - amb_base[0]).abs() <= 0.02 + 1e-6,
                "ambient red at t={t}: {} vs {}",
                amb[0],
                amb_base[0]
            );
            assert!(
                (amb[1] - amb_base[1]).abs() <= 0.02 + 1e-6,
                "ambient green at t={t}: {} vs {}",
                amb[1],
                amb_base[1]
            );
            assert!(
                (amb[2] - amb_base[2]).abs() <= 0.01 + 1e-6,
                "ambient blue at t={t}: {} vs {}",
                amb[2],
                amb_base[2]
            );
            for k in 0..3 {
                assert!(
                    (0.0..=1.0 + 1e-5).contains(&sun[k]),
                    "sun range at t={t} channel {k}: {}",
                    sun[k]
                );
                assert!(
                    (0.0..=1.0 + 1e-5).contains(&amb[k]),
                    "ambient range at t={t} channel {k}: {}",
                    amb[k]
                );
                assert!(sun[k] > 0.0 && amb[k] > 0.0, "non-positive at t={t}");
            }
        }

        // Determinism at sample 2.1.
        let sun_21 = ch(sun_color_at(2.1));
        let amb_21 = ch(ambient_color_at(2.1));
        assert_eq!(sun_21, ch(sun_color_at(2.1)));
        assert_eq!(amb_21, ch(ambient_color_at(2.1)));

        // Periodic wrap at sample 2.1.
        let sun_wrap = ch(sun_color_at(2.1 + TAU / sun_rate));
        let amb_wrap = ch(ambient_color_at(2.1 + TAU / amb_rate));
        for k in 0..3 {
            assert!(
                (sun_wrap[k] - sun_21[k]).abs() < 1e-5,
                "sun wrap channel {k}: {} vs {}",
                sun_wrap[k],
                sun_21[k]
            );
            assert!(
                (amb_wrap[k] - amb_21[k]).abs() < 1e-5,
                "ambient wrap channel {k}: {} vs {}",
                amb_wrap[k],
                amb_21[k]
            );
        }
    }

    #[test]
    fn daylight_colors_eased_match_legacy_at_peaks_and_guard_non_finite() {
        use std::f32::consts::{FRAC_PI_2, PI};

        fn ch(c: Color) -> [f32; 3] {
            let s = c.to_srgba();
            [s.red, s.green, s.blue]
        }

        fn check(
            name: &str,
            rate: f32,
            cool: [f32; 3],
            warm: [f32; 3],
            eased: fn(f32) -> Color,
            legacy: fn(f32) -> Color,
            base: [f32; 3],
        ) {
            let crest = FRAC_PI_2 / rate;
            let trough = 3.0 * FRAC_PI_2 / rate;
            let crossing = PI / rate;
            for t in [crest, trough, 0.0, crossing] {
                let e = ch(eased(t));
                let l = ch(legacy(t));
                for i in 0..3 {
                    assert!(
                        (e[i] - l[i]).abs() < 1e-5,
                        "{name} parity t={t} ch={i}: {} vs {}",
                        e[i],
                        l[i]
                    );
                }
            }
            let zero = ch(eased(0.0));
            let crest_c = ch(eased(crest));
            let trough_c = ch(eased(trough));
            for i in 0..3 {
                assert!((zero[i] - base[i]).abs() < 1e-6, "{name} t=0 ch={i}");
                assert!((crest_c[i] - warm[i]).abs() < 1e-6, "{name} crest ch={i}");
                assert!((trough_c[i] - cool[i]).abs() < 1e-6, "{name} trough ch={i}");
            }
            let upper = FRAC_PI_2 / 2.0 / rate;
            let lower = -upper;
            let ue = ch(eased(upper));
            let ul = ch(legacy(upper));
            let le = ch(eased(lower));
            let ll = ch(legacy(lower));
            for i in 0..3 {
                // Shoulder weight moves toward the crest/trough endpoint ahead
                // of the raw sine; channels whose warm value is lower run the
                // opposite direction (sun blue, ambient blue).
                if warm[i] >= cool[i] {
                    assert!(ue[i] >= ul[i] - 1e-6 && ue[i] <= warm[i] + 1e-6);
                    assert!(le[i] <= ll[i] + 1e-6 && le[i] >= cool[i] - 1e-6);
                } else {
                    assert!(ue[i] <= ul[i] + 1e-6 && ue[i] >= warm[i] - 1e-6);
                    assert!(le[i] >= ll[i] - 1e-6 && le[i] <= cool[i] + 1e-6);
                }
            }
            for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let got = ch(eased(bad_t));
                for i in 0..3 {
                    assert!(
                        (got[i] - base[i]).abs() < 1e-6,
                        "{name} bad t={bad_t} ch={i}: {} vs {}",
                        got[i],
                        base[i]
                    );
                }
            }
            for i in 0..=1500 {
                let t = i as f32 * 0.1;
                let c = ch(eased(t));
                let again = ch(eased(t));
                let srgba = eased(t).to_srgba();
                for k in 0..3 {
                    let lo = cool[k].min(warm[k]);
                    let hi = cool[k].max(warm[k]);
                    assert!(c[k].is_finite(), "{name} finite t={t} ch={k}");
                    assert!(
                        (lo - 1e-5..=hi + 1e-5).contains(&c[k]),
                        "{name} bounded t={t} ch={k}: {} not in {lo}..={hi}",
                        c[k]
                    );
                }
                assert!((srgba.alpha - 1.0).abs() < 1e-6);
                assert_eq!(c, again, "{name} deterministic t={t}");
            }
        }

        check(
            "sun",
            SUN_LIGHT_BREATH_RAD_PER_S,
            SUN_LIGHT_COOL_RGB,
            SUN_LIGHT_WARM_RGB,
            sun_color_at_eased,
            sun_color_at,
            ch(sun_color()),
        );
        check(
            "ambient",
            AMBIENT_LIGHT_BREATH_RAD_PER_S,
            AMBIENT_LIGHT_COOL_RGB,
            AMBIENT_LIGHT_WARM_RGB,
            ambient_color_at_eased,
            ambient_color_at,
            ch(ambient_color()),
        );
    }

    #[test]
    fn render_toast_line_helpers_format_all_values() {
        assert_eq!(quality_toast_line(QualityPreset::Low), "QUALITY LOW");
        assert_eq!(quality_toast_line(QualityPreset::Medium), "QUALITY MEDIUM");
        assert_eq!(quality_toast_line(QualityPreset::High), "QUALITY HIGH");

        assert_eq!(aa_toast_line(AaMode::Off), "AA OFF");
        assert_eq!(aa_toast_line(AaMode::Fsr1), "AA FSR1");
        assert_eq!(aa_toast_line(AaMode::Smaa), "AA SMAA");
        assert_eq!(aa_toast_line(AaMode::Taa), "AA TAA");
        assert_eq!(aa_toast_line(AaMode::Fxaa), "AA FXAA");

        assert_eq!(cas_toast_line(true), "CAS ON");
        assert_eq!(cas_toast_line(false), "CAS OFF");

        assert_eq!(wireframe_toast_line(true), "WIREFRAME ON");
        assert_eq!(wireframe_toast_line(false), "WIREFRAME OFF");

        assert_eq!(fog_toast_line(0), "FOG PRESET");
        assert_eq!(fog_toast_line(1), "FOG CLEAR");
        assert_eq!(fog_toast_line(2), "FOG DENSE");
        // Wraps modulo FOG_CYCLE_LEN like the fog cycle itself.
        assert_eq!(fog_toast_line(3), "FOG PRESET");
        assert_eq!(fog_toast_line(4), "FOG CLEAR");
        assert_eq!(fog_toast_line(5), "FOG DENSE");
        assert_eq!(fog_toast_line(FOG_CYCLE_LEN * 2), "FOG PRESET");

        for line in [
            quality_toast_line(QualityPreset::Low),
            quality_toast_line(QualityPreset::Medium),
            quality_toast_line(QualityPreset::High),
            aa_toast_line(AaMode::Off),
            aa_toast_line(AaMode::Fsr1),
            aa_toast_line(AaMode::Smaa),
            aa_toast_line(AaMode::Taa),
            aa_toast_line(AaMode::Fxaa),
            cas_toast_line(true),
            cas_toast_line(false),
            wireframe_toast_line(true),
            wireframe_toast_line(false),
            fog_toast_line(0),
            fog_toast_line(1),
            fog_toast_line(2),
        ] {
            assert!(!line.is_empty());
            assert!(line.is_ascii(), "non-ASCII toast line: {line}");
            assert!(!line.contains('\n') && !line.contains('\r'));
            assert_eq!(line, line.clone());
        }
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning compile-time constants is the test's intent
    fn render_toast_alpha_fades_and_guards() {
        assert_eq!(RENDER_TOAST_S, 1.2);
        assert_eq!(RENDER_TOAST_FADE_S, 0.4);
        assert_eq!(RENDER_TOAST_BOTTOM_PX, 136.0);
        assert!(RENDER_TOAST_S.is_finite() && RENDER_TOAST_S > 0.0);
        assert!(RENDER_TOAST_FADE_S.is_finite() && RENDER_TOAST_FADE_S > 0.0);
        assert!(RENDER_TOAST_FADE_S < RENDER_TOAST_S);
        // Stacked above the audio toast at 104 px (and screenshot toast at 72).
        assert!(RENDER_TOAST_BOTTOM_PX > 104.0);

        // Guards: zero, negative, NaN and infinities all hide the toast.
        assert_eq!(render_toast_alpha(0.0), 0.0);
        assert_eq!(render_toast_alpha(-0.1), 0.0);
        assert_eq!(render_toast_alpha(f32::NAN), 0.0);
        assert_eq!(render_toast_alpha(f32::INFINITY), 0.0);
        assert_eq!(render_toast_alpha(f32::NEG_INFINITY), 0.0);

        // Full opacity at and above the fade tail.
        assert_eq!(render_toast_alpha(1.2), 1.0);
        assert_eq!(render_toast_alpha(0.4), 1.0);

        // Linear fade below the fade tail.
        assert!((render_toast_alpha(0.2) - 0.5).abs() < 1e-4);
        assert!((render_toast_alpha(0.04) - 0.1).abs() < 1e-4);
        assert_eq!(render_toast_alpha(0.0), 0.0);

        // Sweep: finite, within [0, 1], non-decreasing as the timer rises.
        let mut previous = 0.0_f32;
        for i in 0..=120 {
            let timer = i as f32 * 0.01;
            let alpha = render_toast_alpha(timer);
            assert!(alpha.is_finite());
            assert!((0.0..=1.0).contains(&alpha));
            assert!(alpha >= previous, "alpha decreased at timer {timer}");
            assert_eq!(alpha, render_toast_alpha(timer));
            previous = alpha;
        }
    }

    #[test]
    fn render_toast_pulse_alpha_breathes_within_fade_envelope() {
        use std::f32::consts::{PI, TAU};

        // Pulse constants are sane (bound to locals to avoid const assertions).
        let pulse_min = RENDER_TOAST_PULSE_MIN;
        let pulse_rate = RENDER_TOAST_PULSE_RAD_PER_S;
        assert!(pulse_min > 0.0 && pulse_min < 1.0);
        assert!(pulse_rate.is_finite() && pulse_rate > 0.0);

        // Invalid or expired timers always hide the toast, for any t.
        for bad_timer in [0.0, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for t in [0.0, 0.3, 1.0, f32::NAN, f32::INFINITY] {
                assert_eq!(render_toast_pulse_alpha(bad_timer, t), 0.0);
            }
        }

        // Crest and trough at timer = RENDER_TOAST_S match the envelope.
        let base = render_toast_alpha(RENDER_TOAST_S);
        assert_eq!(base, 1.0);
        let crest_t = 0.5 * PI / pulse_rate;
        let trough_t = 1.5 * PI / pulse_rate;
        let crest = render_toast_pulse_alpha(RENDER_TOAST_S, crest_t);
        let trough = render_toast_pulse_alpha(RENDER_TOAST_S, trough_t);
        assert!((crest - base).abs() < 1e-5, "crest {crest}");
        assert!((trough - base * pulse_min).abs() < 1e-5, "trough {trough}");

        // Non-finite t falls back to the midpoint factor.
        let mid = base * (pulse_min + (1.0 - pulse_min) * 0.5);
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let alpha = render_toast_pulse_alpha(RENDER_TOAST_S, bad_t);
            assert!((alpha - mid).abs() < 1e-5, "bad t {bad_t}: {alpha}");
        }

        // Periodic in t with TAU / RATE.
        let period = TAU / pulse_rate;
        for i in 0..20 {
            let t = i as f32 * 0.17;
            let a = render_toast_pulse_alpha(RENDER_TOAST_S, t);
            let b = render_toast_pulse_alpha(RENDER_TOAST_S, t + period);
            assert!((a - b).abs() < 1e-4, "period drift at t {t}: {a} vs {b}");
        }

        // Sweep: finite, within [base * MIN, base], deterministic.
        let lower = base * pulse_min - 1e-5;
        let upper = base + 1e-5;
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let alpha = render_toast_pulse_alpha(RENDER_TOAST_S, t);
            assert!(alpha.is_finite());
            assert!(alpha >= lower && alpha <= upper, "alpha {alpha} at t {t}");
            assert_eq!(alpha, render_toast_pulse_alpha(RENDER_TOAST_S, t));
        }

        // Fade tail respected: half-way through the fade the pulse never
        // exceeds the 0.5 fade envelope.
        let fade_timer = RENDER_TOAST_FADE_S * 0.5;
        assert!((render_toast_alpha(fade_timer) - 0.5).abs() < 1e-5);
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let alpha = render_toast_pulse_alpha(fade_timer, t);
            assert!(alpha.is_finite());
            assert!(
                (0.0..=0.5 + 1e-5).contains(&alpha),
                "alpha {alpha} at t {t}"
            );
            assert_eq!(alpha, render_toast_pulse_alpha(fade_timer, t));
        }
    }

    #[test]
    fn render_toast_pulse_alpha_keeps_fade_envelope_bounds() {
        use std::f32::consts::PI;

        let pulse_min = RENDER_TOAST_PULSE_MIN;
        let pulse_rate = RENDER_TOAST_PULSE_RAD_PER_S;
        let timers = [1.2, 0.8, 0.4, 0.2, 0.05, 0.0, -0.1, f32::NAN];
        let ts = [0.0, 0.3, 1.0, 2.7];
        for timer in timers {
            let base = render_toast_alpha(timer);
            for t in ts {
                let alpha = render_toast_pulse_alpha(timer, t);
                assert!(alpha.is_finite(), "non-finite at timer {timer}, t {t}");
                assert!(alpha >= 0.0, "negative at timer {timer}, t {t}: {alpha}");
                assert!(
                    alpha <= base + 1e-5,
                    "exceeds envelope at timer {timer}, t {t}: {alpha} > {base}"
                );
                assert_eq!(alpha, render_toast_pulse_alpha(timer, t));
            }
        }

        // At and above the fade tail the crest still reaches full opacity.
        let crest_t = 0.5 * PI / pulse_rate;
        for timer in [RENDER_TOAST_FADE_S, 0.8, RENDER_TOAST_S] {
            let alpha = render_toast_pulse_alpha(timer, crest_t);
            assert!(
                (alpha - 1.0).abs() < 1e-5,
                "crest at timer {timer}: {alpha}"
            );
        }
        assert!(pulse_min > 0.0 && pulse_min < 1.0);
        assert!(pulse_rate.is_finite() && pulse_rate > 0.0);
    }

    #[test]
    fn render_toast_eased_alpha_settles_smoothly() {
        use std::f32::consts::{PI, TAU};

        let fade = RENDER_TOAST_FADE_S;
        let pmin = RENDER_TOAST_PULSE_MIN;
        let rate = RENDER_TOAST_PULSE_RAD_PER_S;
        assert!((fade - 0.4).abs() < 1e-6, "fade={fade}");
        assert!((pmin - 0.78).abs() < 1e-6, "pmin={pmin}");
        assert!((rate - 6.0).abs() < 1e-6, "rate={rate}");

        // Guards: non-finite and non-positive timers hide the toast exactly.
        for bad_timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.1] {
            assert_eq!(
                render_toast_alpha_eased(bad_timer),
                0.0,
                "bad timer {bad_timer}"
            );
        }

        // Hold: full opacity at and above the fade tail.
        for timer in [fade, 0.8, 1.2] {
            let alpha = render_toast_alpha_eased(timer);
            assert!((alpha - 1.0).abs() < 1e-6, "hold timer {timer}: {alpha}");
        }

        // Smoothstep interior: midpoint preserved, brighter early, gentler late.
        let mid = render_toast_alpha_eased(fade * 0.5);
        assert!((mid - 0.5).abs() < 1e-5, "midpoint {mid}");
        let early = render_toast_alpha_eased(fade * 0.75);
        assert!((early - 0.84375).abs() < 1e-5, "early {early}");
        let late = render_toast_alpha_eased(fade * 0.25);
        assert!((late - 0.15625).abs() < 1e-5, "late {late}");

        // Sweep: finite, bounded, non-decreasing as the timer rises, deterministic.
        let mut prev = -1.0_f32;
        for i in 0..100 {
            let timer = fade * i as f32 / 99.0;
            let v = render_toast_alpha_eased(timer);
            assert!(v.is_finite(), "non-finite at timer {timer}");
            assert!(
                (-1e-5..=1.0 + 1e-5).contains(&v),
                "out of bounds at timer {timer}: {v}"
            );
            assert!(v >= prev - 1e-5, "decreased at timer {timer}: {v} < {prev}");
            assert_eq!(
                v.to_bits(),
                render_toast_alpha_eased(timer).to_bits(),
                "nondeterministic at timer {timer}"
            );
            prev = v;
        }

        // Pulse: base 0.5 halfway through the fade tail.
        let timer = fade * 0.5;
        let base = 0.5_f32;
        assert!((render_toast_alpha_eased(timer) - base).abs() < 1e-5);
        let mid_factor = pmin + (1.0 - pmin) * 0.5;
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let alpha = render_toast_pulse_alpha_eased(timer, bad_t);
            let expected = base * mid_factor;
            assert!(
                (alpha - expected).abs() < 1e-5,
                "bad t {bad_t}: {alpha} vs {expected}"
            );
        }
        let crest_t = PI / (2.0 * rate);
        let crest = render_toast_pulse_alpha_eased(timer, crest_t);
        assert!((crest - base).abs() < 1e-5, "crest {crest}");
        let trough_t = 3.0 * PI / (2.0 * rate);
        let trough = render_toast_pulse_alpha_eased(timer, trough_t);
        assert!((trough - base * pmin).abs() < 1e-5, "trough {trough}");

        // Periodic in t with TAU / rate.
        let period = TAU / rate;
        let a = render_toast_pulse_alpha_eased(0.2, 0.13);
        let b = render_toast_pulse_alpha_eased(0.2, 0.13 + period);
        assert!((a - b).abs() < 1e-4, "period drift: {a} vs {b}");

        // Sweep: finite, within the faded envelope, deterministic.
        let lower = base * pmin - 1e-5;
        let upper = base + 1e-5;
        for i in 0..100 {
            let t = period * i as f32 / 99.0;
            let alpha = render_toast_pulse_alpha_eased(timer, t);
            assert!(alpha.is_finite(), "non-finite at t {t}");
            assert!(
                (lower..=upper).contains(&alpha),
                "out of bounds at t {t}: {alpha}"
            );
            assert_eq!(
                alpha.to_bits(),
                render_toast_pulse_alpha_eased(timer, t).to_bits(),
                "nondeterministic at t {t}"
            );
        }

        // Zero alpha for guarded timers, for any t.
        for bad_timer in [0.0, -0.1, f32::NAN] {
            for t in [0.0, 0.13, 0.31, 1.7, f32::NAN] {
                assert_eq!(render_toast_pulse_alpha_eased(bad_timer, t), 0.0);
            }
        }
    }

    #[test]
    fn render_toast_eased_alpha_matches_legacy_at_ends_and_smoothsteps_interior() {
        let fade = RENDER_TOAST_FADE_S;
        let pmin = RENDER_TOAST_PULSE_MIN;
        let rate = RENDER_TOAST_PULSE_RAD_PER_S;
        assert!(fade.is_finite() && fade > 0.0);
        assert!(pmin > 0.0 && pmin < 1.0);
        assert!(rate.is_finite() && rate > 0.0);

        // Hold and expiry endpoints match the legacy linear helper.
        for timer in [0.0_f32, -0.1, fade, 1.2] {
            let eased = render_toast_alpha_eased(timer);
            let legacy = render_toast_alpha(timer);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "endpoint timer {timer}: eased {eased} vs legacy {legacy}"
            );
        }

        // Midpoint is unchanged.
        let mid = fade * 0.5;
        assert!(
            (render_toast_alpha_eased(mid) - render_toast_alpha(mid)).abs() < 1e-5,
            "midpoint differs"
        );

        // Eased stays brighter early in the tail, dimmer near expiry.
        let early = fade * 0.75;
        assert!(
            render_toast_alpha_eased(early) >= render_toast_alpha(early) + 1e-3,
            "eased not brighter early"
        );
        let late = fade * 0.25;
        assert!(
            render_toast_alpha_eased(late) <= render_toast_alpha(late) - 1e-3,
            "eased not dimmer late"
        );

        // Pulse composition uses the eased envelope and stays within it.
        for timer in [0.1_f32, 0.2, 0.3] {
            let env = render_toast_alpha_eased(timer);
            let lower = env * pmin - 1e-5;
            let upper = env + 1e-5;
            for t in [0.0_f32, 0.13, 0.31, 1.7] {
                let s = 0.5 + 0.5 * (t * rate).sin();
                let expected = env * (pmin + (1.0 - pmin) * s);
                let alpha = render_toast_pulse_alpha_eased(timer, t);
                assert!(
                    (alpha - expected).abs() < 1e-5,
                    "pulse at timer {timer}, t {t}: {alpha} vs {expected}"
                );
                assert!(
                    (lower..=upper).contains(&alpha),
                    "pulse out of envelope at timer {timer}, t {t}: {alpha}"
                );
            }
        }

        // Deterministic across repeated calls.
        let a = render_toast_pulse_alpha_eased(0.3, 0.31);
        let b = render_toast_pulse_alpha_eased(0.3, 0.31);
        assert_eq!(a.to_bits(), b.to_bits());
    }

    #[test]
    fn render_toast_pulse_breath_eased_matches_legacy_and_bounds() {
        use std::f32::consts::PI;

        let rate = RENDER_TOAST_PULSE_RAD_PER_S;
        let pmin = RENDER_TOAST_PULSE_MIN;
        assert!(rate.is_finite() && rate > 0.0);
        assert!(pmin > 0.0 && pmin < 1.0);

        let crest_t = PI / 2.0 / rate;
        let trough_t = 3.0 * PI / 2.0 / rate;
        let crossings = [0.0_f32, PI / rate];
        let upper_t = PI / 4.0 / rate;
        let lower_t = 5.0 * PI / 4.0 / rate;

        for timer in [RENDER_TOAST_S, 0.5, 0.1, 0.0, f32::NAN] {
            let base = render_toast_alpha_eased(timer);
            if base <= 0.0 {
                for t in [0.0, crest_t, trough_t, upper_t, lower_t, f32::NAN] {
                    assert_eq!(render_toast_pulse_alpha_breath_eased(timer, t), 0.0);
                    assert_eq!(render_toast_pulse_alpha_eased(timer, t), 0.0);
                }
                continue;
            }

            // Matches the raw-phase legacy helper at crest, trough and crossings.
            for t in [crest_t, trough_t, crossings[0], crossings[1]] {
                let eased = render_toast_pulse_alpha_breath_eased(timer, t);
                let legacy = render_toast_pulse_alpha_eased(timer, t);
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "timer {timer} t {t}: eased {eased} vs legacy {legacy}"
                );
            }

            // Smoothstep shoulders: brighter than raw sine on the upper
            // shoulder, dimmer on the lower shoulder, always within bounds.
            let upper_legacy = render_toast_pulse_alpha_eased(timer, upper_t);
            let upper_eased = render_toast_pulse_alpha_breath_eased(timer, upper_t);
            assert!(
                upper_eased > upper_legacy && upper_eased <= base,
                "timer {timer}: upper {upper_eased} vs {upper_legacy}, base {base}"
            );
            let lower_legacy = render_toast_pulse_alpha_eased(timer, lower_t);
            let lower_eased = render_toast_pulse_alpha_breath_eased(timer, lower_t);
            assert!(
                lower_eased < lower_legacy && lower_eased >= base * pmin,
                "timer {timer}: lower {lower_eased} vs {lower_legacy}, floor {}",
                base * pmin
            );

            // Non-finite t falls back to tt = 0 (midpoint), matching legacy.
            let mid = base * (pmin + (1.0 - pmin) * 0.5);
            for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let eased = render_toast_pulse_alpha_breath_eased(timer, bad_t);
                let legacy = render_toast_pulse_alpha_eased(timer, bad_t);
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "bad t {bad_t}: {eased} vs {legacy}"
                );
                assert!(
                    (eased - mid).abs() < 1e-6,
                    "bad t {bad_t}: {eased} vs mid {mid}"
                );
            }
        }

        // Sweep t 0..=100: finite, bounded [base * MIN, base], deterministic.
        let base = render_toast_alpha_eased(RENDER_TOAST_S);
        let lower = base * pmin - 1e-6;
        let upper = base + 1e-6;
        for i in 0..=2000 {
            let t = i as f32 * 0.05;
            let alpha = render_toast_pulse_alpha_breath_eased(RENDER_TOAST_S, t);
            assert!(alpha.is_finite(), "non-finite at t {t}");
            assert!(
                (lower..=upper).contains(&alpha),
                "out of bounds at t {t}: {alpha}"
            );
            assert_eq!(
                alpha.to_bits(),
                render_toast_pulse_alpha_breath_eased(RENDER_TOAST_S, t).to_bits(),
                "nondeterministic at t {t}"
            );
        }
    }

    #[test]
    fn render_toast_font_size_matches_spawn_base() {
        let base = RENDER_TOAST_BASE_FONT_PX;
        let amp = RENDER_TOAST_POP_SCALE_AMP;
        let pop_s = RENDER_TOAST_POP_S;

        // Base matches the original hard-coded spawn size of 18 px.
        assert!((base - 18.0).abs() < 1e-6, "base={base}");
        assert!(amp.is_finite() && amp > 0.0 && amp < 0.5, "amp={amp}");
        assert!(
            pop_s.is_finite() && pop_s > 0.0 && pop_s < RENDER_TOAST_S,
            "pop_s={pop_s}"
        );

        let peak = base * (1.0 + amp);
        assert!(peak.is_finite());
        assert!(peak > base);
        assert!(peak < 30.0, "peak={peak}");
        assert!((peak - 21.96).abs() < 1e-4, "peak={peak}");

        // Non-positive or non-finite timers return the base size exactly.
        for timer in [
            0.0f32,
            -0.0,
            -0.5,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(render_toast_font_size(timer), base, "timer={timer}");
        }

        // A timer past the full lifetime clamps elapsed to 0 -> peak.
        let over = render_toast_font_size(3.0);
        assert!((over - peak).abs() < 1e-5, "over={over} peak={peak}");

        // Deterministic across repeated calls.
        for timer in [0.0, 0.1, 0.5, RENDER_TOAST_S - 0.12, RENDER_TOAST_S, 3.0] {
            assert_eq!(
                render_toast_font_size(timer).to_bits(),
                render_toast_font_size(timer).to_bits(),
                "timer={timer}"
            );
        }
    }

    #[test]
    fn render_toast_font_size_pops_and_decays() {
        let base = RENDER_TOAST_BASE_FONT_PX;
        let amp = RENDER_TOAST_POP_SCALE_AMP;
        let pop_s = RENDER_TOAST_POP_S;
        let duration = RENDER_TOAST_S;
        let peak = base * (1.0 + amp);

        // Arm: peak 18 * 1.22 = 21.96 px.
        let at_start = render_toast_font_size(duration);
        assert!(
            (at_start - peak).abs() < 1e-5,
            "at_start={at_start} peak={peak}"
        );
        assert!((at_start - 21.96).abs() < 1e-4, "at_start={at_start}");

        // Halfway through the pop window: factor 1 + amp * 0.5.
        let half = render_toast_font_size(duration - pop_s * 0.5);
        assert!(
            (half - base * (1.0 + amp * 0.5)).abs() < 1e-5,
            "half={half}"
        );

        // End of the pop window and later: resting base size.
        let done = render_toast_font_size(duration - pop_s);
        assert!((done - base).abs() < 1e-5, "done={done}");
        let tail = render_toast_font_size(0.2);
        assert!((tail - base).abs() < 1e-6, "tail={tail}");

        // Sweep toast age 0..=RENDER_TOAST_S: finite, bounded, non-increasing.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let age = duration * i as f32 / 100.0;
            let timer = duration - age;
            let size = render_toast_font_size(timer);
            assert!(size.is_finite(), "i={i} size={size}");
            assert!(
                (base - 1e-5..=peak + 1e-5).contains(&size),
                "i={i} size={size}"
            );
            assert!(size <= prev + 1e-6, "i={i} prev={prev} size={size}");
            prev = size;
            assert_eq!(
                size.to_bits(),
                render_toast_font_size(timer).to_bits(),
                "i={i}"
            );
        }

        // Re-arming at RENDER_TOAST_S reproduces the exact same peak bits.
        let first = render_toast_font_size(RENDER_TOAST_S).to_bits();
        let second = render_toast_font_size(RENDER_TOAST_S).to_bits();
        assert_eq!(first, second);
    }

    #[test]
    fn render_toast_slide_px_settles_and_guards() {
        let slide = RENDER_TOAST_SLIDE_PX;
        let total = RENDER_TOAST_S;
        let pop = RENDER_TOAST_POP_S;

        // Pinned slide distance, lifetime, and pop window.
        assert!((slide - 8.0).abs() < 1e-6, "slide={slide}");
        assert!((total - 1.2).abs() < 1e-6, "total={total}");
        assert!((pop - 0.24).abs() < 1e-6, "pop={pop}");

        // At arm: full slide below rest; halfway: half; end of window: rest.
        let at_arm = render_toast_slide_px(total);
        assert!((at_arm - slide).abs() < 1e-5, "at_arm={at_arm}");
        let half = render_toast_slide_px(total - pop * 0.5);
        assert!((half - slide * 0.5).abs() < 1e-5, "half={half}");
        let done = render_toast_slide_px(total - pop);
        assert!(done.abs() < 1e-5, "done={done}");

        // Settled, negative, and non-finite timers all return zero offset.
        for timer in [
            0.0f32,
            0.5,
            total - pop,
            total - pop - 0.5,
            -0.3,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let s = render_toast_slide_px(timer);
            assert!(s.abs() < 1e-6, "timer={timer} s={s}");
        }

        // Timers past the full lifetime clamp at the full slide offset.
        let over = render_toast_slide_px(total + 1.0);
        assert!((over - slide).abs() < 1e-5, "over={over}");

        // Sweep timer 0..=total: finite, bounded, deterministic, non-decreasing.
        let mut prev = 0.0f32;
        for i in 0..=100 {
            let timer = total * i as f32 / 100.0;
            let s = render_toast_slide_px(timer);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!((0.0..=slide + 1e-5).contains(&s), "i={i} s={s}");
            assert!(prev <= s + 1e-6, "i={i} prev={prev} s={s}");
            assert_eq!(s.to_bits(), render_toast_slide_px(timer).to_bits(), "i={i}");
            prev = s;
        }
    }

    #[test]
    fn render_toast_slide_px_syncs_with_pop_window() {
        let slide = RENDER_TOAST_SLIDE_PX;
        let pop = RENDER_TOAST_POP_S;
        let base = RENDER_TOAST_BASE_FONT_PX;
        let amp = RENDER_TOAST_POP_SCALE_AMP;
        let peak = base * (1.0 + amp);

        for f in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let timer = RENDER_TOAST_S - pop * f;
            let s = render_toast_slide_px(timer);
            assert!((s - slide * (1.0 - f)).abs() < 1e-5, "f={f} s={s}");
            assert_eq!(s.to_bits(), render_toast_slide_px(timer).to_bits(), "f={f}");
        }

        // f = 0.0: peak font size and full slide at arm.
        let arm_timer = RENDER_TOAST_S;
        let arm_slide = render_toast_slide_px(arm_timer);
        let arm_size = render_toast_font_size(arm_timer);
        assert!((arm_slide - slide).abs() < 1e-5, "arm_slide={arm_slide}");
        assert!((arm_size - peak).abs() < 1e-4, "arm_size={arm_size}");
        assert!((arm_size - 21.96).abs() < 1e-4, "arm_size={arm_size}");

        // f = 0.5: half slide and mid-pop font size.
        let mid_timer = RENDER_TOAST_S - pop * 0.5;
        let mid_slide = render_toast_slide_px(mid_timer);
        let mid_size = render_toast_font_size(mid_timer);
        assert!((mid_slide - 4.0).abs() < 1e-5, "mid_slide={mid_slide}");
        assert!((mid_size - 19.98).abs() < 1e-4, "mid_size={mid_size}");

        // f = 1.0: pop and slide settle together at the end of RENDER_TOAST_POP_S.
        let end_timer = RENDER_TOAST_S - pop;
        let end_slide = render_toast_slide_px(end_timer);
        let end_size = render_toast_font_size(end_timer);
        assert!(end_slide.abs() < 1e-5, "end_slide={end_slide}");
        assert!((end_size - base).abs() < 1e-5, "end_size={end_size}");
    }

    #[test]
    fn render_toast_eased_pop_and_slide_settle_quadratically() {
        let total = RENDER_TOAST_S;
        let pop = RENDER_TOAST_POP_S;
        let base = RENDER_TOAST_BASE_FONT_PX;
        let amp = RENDER_TOAST_POP_SCALE_AMP;
        let slide_px = RENDER_TOAST_SLIDE_PX;
        assert!((total - 1.2).abs() < 1e-4, "total={total}");
        assert!((pop - 0.24).abs() < 1e-4, "pop={pop}");
        assert!((base - 18.0).abs() < 1e-4, "base={base}");
        assert!((amp - 0.22).abs() < 1e-6, "amp={amp}");
        assert!((slide_px - 8.0).abs() < 1e-4, "slide_px={slide_px}");

        let peak = base * (1.0 + amp);

        // Guards: non-positive or non-finite timers settle at base / zero.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.05] {
            assert_eq!(render_toast_font_size_eased(timer), base, "timer={timer}");
            assert_eq!(render_toast_slide_px_eased(timer), 0.0, "timer={timer}");
        }

        // Arm: same 21.96 px peak and full 8 px slide below rest.
        let arm_size = render_toast_font_size_eased(total);
        assert!(
            (arm_size - peak).abs() < 1e-4,
            "arm_size={arm_size} peak={peak}"
        );
        assert!((arm_size - 21.96).abs() < 1e-4, "arm_size={arm_size}");
        let arm_slide = render_toast_slide_px_eased(total);
        assert!((arm_slide - slide_px).abs() < 1e-4, "arm_slide={arm_slide}");

        // Half the pop window elapsed (t = 0.5 -> quadratic factor 0.25).
        let half_timer = total - pop * 0.5;
        let half_size = render_toast_font_size_eased(half_timer);
        assert!(
            (half_size - base * (1.0 + amp * 0.25)).abs() < 1e-3,
            "half_size={half_size}"
        );
        assert!((half_size - 18.99).abs() < 1e-3, "half_size={half_size}");
        let half_slide = render_toast_slide_px_eased(half_timer);
        assert!(
            (half_slide - slide_px * 0.25).abs() < 1e-4,
            "half_slide={half_slide}"
        );
        assert!((half_slide - 2.0).abs() < 1e-4, "half_slide={half_slide}");

        // Quarter elapsed (t = 0.75 -> quadratic factor 0.5625).
        let q_timer = total - pop * 0.25;
        let q_size = render_toast_font_size_eased(q_timer);
        assert!(
            (q_size - base * (1.0 + amp * 0.5625)).abs() < 1e-3,
            "q_size={q_size}"
        );
        assert!((q_size - 20.2275).abs() < 1e-3, "q_size={q_size}");
        let q_slide = render_toast_slide_px_eased(q_timer);
        assert!(
            (q_slide - slide_px * 0.5625).abs() < 1e-4,
            "q_slide={q_slide}"
        );
        assert!((q_slide - 4.5).abs() < 1e-4, "q_slide={q_slide}");

        // Three quarters elapsed (t = 0.25 -> quadratic factor 0.0625).
        let tq_timer = total - pop * 0.75;
        let tq_size = render_toast_font_size_eased(tq_timer);
        assert!(
            (tq_size - base * (1.0 + amp * 0.0625)).abs() < 1e-3,
            "tq_size={tq_size}"
        );
        assert!((tq_size - 18.2475).abs() < 1e-3, "tq_size={tq_size}");
        let tq_slide = render_toast_slide_px_eased(tq_timer);
        assert!(
            (tq_slide - slide_px * 0.0625).abs() < 1e-4,
            "tq_slide={tq_slide}"
        );
        assert!((tq_slide - 0.5).abs() < 1e-4, "tq_slide={tq_slide}");

        // Settled pop end and fade tail rest at base size and zero slide.
        for timer in [total - pop, 0.2] {
            let settled_size = render_toast_font_size_eased(timer);
            assert!(
                (settled_size - base).abs() < 1e-4,
                "timer={timer} settled_size={settled_size}"
            );
            let settled_slide = render_toast_slide_px_eased(timer);
            assert!(
                settled_slide.abs() < 1e-6,
                "timer={timer} settled_slide={settled_slide}"
            );
        }

        // Over-armed timers clamp to the arm peak and full slide.
        let over = total + 1.0;
        let over_size = render_toast_font_size_eased(over);
        assert!(
            (over_size - peak).abs() < 1e-4,
            "over_size={over_size} peak={peak}"
        );
        let over_slide = render_toast_slide_px_eased(over);
        assert!(
            (over_slide - slide_px).abs() < 1e-4,
            "over_slide={over_slide}"
        );

        // 100-sample sweep from arm down to expiry: finite, bounded,
        // non-increasing as timer descends, never above the legacy linear
        // helper, and bit-deterministic.
        let mut prev_size = f32::INFINITY;
        let mut prev_slide = f32::INFINITY;
        for i in 0..100 {
            let timer = total * (1.0 - i as f32 / 99.0);

            let size = render_toast_font_size_eased(timer);
            assert!(size.is_finite(), "i={i} size={size}");
            assert!(
                (base - 1e-4..=peak + 1e-3).contains(&size),
                "i={i} size={size}"
            );
            assert!(
                size <= prev_size + 1e-4,
                "i={i} prev_size={prev_size} size={size}"
            );
            assert!(
                size <= render_toast_font_size(timer) + 1e-4,
                "i={i} timer={timer} size={size}"
            );
            assert_eq!(
                size.to_bits(),
                render_toast_font_size_eased(timer).to_bits(),
                "i={i}"
            );
            prev_size = size;

            let slide = render_toast_slide_px_eased(timer);
            assert!(slide.is_finite(), "i={i} slide={slide}");
            assert!(
                (-1e-4..=slide_px + 1e-4).contains(&slide),
                "i={i} slide={slide}"
            );
            assert!(
                slide <= prev_slide + 1e-4,
                "i={i} prev_slide={prev_slide} slide={slide}"
            );
            assert!(
                slide <= render_toast_slide_px(timer) + 1e-4,
                "i={i} timer={timer} slide={slide}"
            );
            assert_eq!(
                slide.to_bits(),
                render_toast_slide_px_eased(timer).to_bits(),
                "i={i}"
            );
            prev_slide = slide;
        }
    }

    #[test]
    fn render_toast_eased_matches_legacy_at_ends_and_settles_faster() {
        let total = RENDER_TOAST_S;
        let pop = RENDER_TOAST_POP_S;

        // Endpoints and settled timers match the legacy linear helpers.
        for timer in [total, total - pop, 0.2f32, 0.0, total + 1.0] {
            let eased_size = render_toast_font_size_eased(timer);
            let legacy_size = render_toast_font_size(timer);
            assert!(
                (eased_size - legacy_size).abs() < 1e-4,
                "timer={timer} eased={eased_size} legacy={legacy_size}"
            );
            let eased_slide = render_toast_slide_px_eased(timer);
            let legacy_slide = render_toast_slide_px(timer);
            assert!(
                (eased_slide - legacy_slide).abs() < 1e-4,
                "timer={timer} eased={eased_slide} legacy={legacy_slide}"
            );
        }

        // Inside the pop window the eased curves sit strictly below legacy
        // (font lower, slide smaller) and never below the resting floor.
        let rest_size = render_toast_font_size(total - pop);
        for frac in [0.25f32, 0.5, 0.75] {
            let timer = total - pop * frac;
            let eased_size = render_toast_font_size_eased(timer);
            let legacy_size = render_toast_font_size(timer);
            assert!(
                eased_size <= legacy_size - 1e-3,
                "frac={frac} eased={eased_size} legacy={legacy_size}"
            );
            assert!(
                eased_size >= rest_size - 1e-4,
                "frac={frac} eased={eased_size} rest={rest_size}"
            );
            let eased_slide = render_toast_slide_px_eased(timer);
            let legacy_slide = render_toast_slide_px(timer);
            assert!(
                eased_slide <= legacy_slide - 1e-3,
                "frac={frac} eased={eased_slide} legacy={legacy_slide}"
            );
            assert!(eased_slide >= -1e-4, "frac={frac} eased={eased_slide}");
        }

        // Runtime composition with the fade-tail shrink at half-pop: the
        // shrunk half-pop is 18.99 px (shrink scale is 1.0 this early).
        let half_timer = total - pop * 0.5;
        let composed =
            render_toast_font_size_eased(half_timer) * render_toast_exit_shrink_scale(half_timer);
        assert!((composed - 18.99).abs() < 1e-3, "composed={composed}");

        // Deterministic at an interior sample.
        let probe = total - pop * 0.3;
        assert_eq!(
            render_toast_font_size_eased(probe).to_bits(),
            render_toast_font_size_eased(probe).to_bits()
        );
        assert_eq!(
            render_toast_slide_px_eased(probe).to_bits(),
            render_toast_slide_px_eased(probe).to_bits()
        );
    }

    #[test]
    fn render_toast_exit_px_floats_during_fade_and_guards() {
        let exit = RENDER_TOAST_EXIT_PX;
        let fade = RENDER_TOAST_FADE_S;
        let total = RENDER_TOAST_S;

        // Pinned exit-float distance, fade window, and lifetime.
        assert!((exit - 6.0).abs() < 1e-6, "exit={exit}");
        assert!((fade - 0.4).abs() < 1e-6, "fade={fade}");
        assert!((total - 1.2).abs() < 1e-6, "total={total}");

        // At or above the fade window the toast holds its resting height.
        for timer in [fade, 0.6f32, total, total + 1.0] {
            let e = render_toast_exit_px(timer);
            assert!(e.abs() < 1e-6, "timer={timer} e={e}");
        }

        // Through the fade tail: linear float from 0 to the full 6 px.
        let half = render_toast_exit_px(fade * 0.5);
        assert!((half - exit * 0.5).abs() < 1e-5, "half={half}");
        let quarter = render_toast_exit_px(fade * 0.25);
        assert!((quarter - exit * 0.75).abs() < 1e-5, "quarter={quarter}");
        let expiry = render_toast_exit_px(0.0);
        assert!((expiry - exit).abs() < 1e-5, "expiry={expiry}");
        let negative = render_toast_exit_px(-0.2);
        assert!((negative - exit).abs() < 1e-5, "negative={negative}");

        // Non-finite timers return exactly zero drift.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let e = render_toast_exit_px(timer);
            assert_eq!(e, 0.0, "timer={timer} e={e}");
        }

        // Sweep timer 0..=total: finite, bounded, deterministic, non-increasing.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let timer = total * i as f32 / 100.0;
            let e = render_toast_exit_px(timer);
            assert!(e.is_finite(), "i={i} e={e}");
            assert!((0.0..=exit + 1e-5).contains(&e), "i={i} e={e}");
            assert!(e <= prev + 1e-6, "i={i} prev={prev} e={e}");
            prev = e;
            assert_eq!(e.to_bits(), render_toast_exit_px(timer).to_bits(), "i={i}");
        }
    }

    #[test]
    fn render_toast_exit_px_composes_with_slide_settle() {
        let total = RENDER_TOAST_S;
        let pop = RENDER_TOAST_POP_S;
        let fade = RENDER_TOAST_FADE_S;
        let slide = RENDER_TOAST_SLIDE_PX;
        let exit = RENDER_TOAST_EXIT_PX;

        // At arm: full settle slide below rest, no exit drift yet.
        let arm_slide = render_toast_slide_px(total);
        let arm_exit = render_toast_exit_px(total);
        let arm_combined = arm_slide - arm_exit;
        assert!((arm_slide - slide).abs() < 1e-5, "arm_slide={arm_slide}");
        assert!((slide - 8.0).abs() < 1e-6, "slide={slide}");
        assert!(arm_exit.abs() < 1e-6, "arm_exit={arm_exit}");
        assert!(
            (arm_combined - slide).abs() < 1e-5,
            "arm_combined={arm_combined}"
        );

        // End of the pop window: settled at rest, still no exit drift.
        let settled_slide = render_toast_slide_px(total - pop);
        let settled_exit = render_toast_exit_px(total - pop);
        let settled_combined = settled_slide - settled_exit;
        assert!(settled_slide.abs() < 1e-5, "settled_slide={settled_slide}");
        assert!(settled_exit.abs() < 1e-6, "settled_exit={settled_exit}");
        assert!(
            settled_combined.abs() < 1e-5,
            "settled_combined={settled_combined}"
        );

        // Fade start: still resting at 0, exit float about to begin.
        let fade_slide = render_toast_slide_px(fade);
        let fade_exit = render_toast_exit_px(fade);
        let fade_combined = fade_slide - fade_exit;
        assert!(fade_slide.abs() < 1e-5, "fade_slide={fade_slide}");
        assert!(fade_exit.abs() < 1e-6, "fade_exit={fade_exit}");
        assert!(fade_combined.abs() < 1e-5, "fade_combined={fade_combined}");

        // Mid-fade: half the exit float, upward (negative translation y).
        let mid_slide = render_toast_slide_px(fade * 0.5);
        let mid_exit = render_toast_exit_px(fade * 0.5);
        let mid_combined = mid_slide - mid_exit;
        assert!(mid_slide.abs() < 1e-5, "mid_slide={mid_slide}");
        assert!((mid_exit - exit * 0.5).abs() < 1e-5, "mid_exit={mid_exit}");
        assert!(
            (mid_combined - (-3.0)).abs() < 1e-5,
            "mid_combined={mid_combined}"
        );

        // Expiry: full 6 px upward exit float.
        let expiry_slide = render_toast_slide_px(0.0);
        let expiry_exit = render_toast_exit_px(0.0);
        let expiry_combined = expiry_slide - expiry_exit;
        assert!(expiry_slide.abs() < 1e-5, "expiry_slide={expiry_slide}");
        assert!(
            (expiry_exit - 6.0).abs() < 1e-5,
            "expiry_exit={expiry_exit}"
        );
        assert!((exit - 6.0).abs() < 1e-6, "exit={exit}");
        assert!(
            (expiry_combined - (-6.0)).abs() < 1e-5,
            "expiry_combined={expiry_combined}"
        );

        // Deterministic across repeated evaluation at every sampled timer.
        for timer in [total, total - pop, fade, fade * 0.5, 0.0] {
            let first = render_toast_slide_px(timer) - render_toast_exit_px(timer);
            let second = render_toast_slide_px(timer) - render_toast_exit_px(timer);
            assert_eq!(first.to_bits(), second.to_bits(), "timer={timer}");
        }
    }

    #[test]
    fn render_toast_exit_shrink_scale_shrinks_in_fade_and_guards() {
        let frac = RENDER_TOAST_EXIT_SHRINK_FRAC;
        let fade = RENDER_TOAST_FADE_S;
        let ttl = RENDER_TOAST_S;

        // Pinned recede fraction, fade window, and lifetime.
        assert!((frac - 0.12).abs() < 1e-6, "frac={frac}");
        assert!((fade - 0.4).abs() < 1e-6, "fade={fade}");
        assert!((ttl - 1.2).abs() < 1e-6, "ttl={ttl}");
        assert!(frac > 0.0 && frac < 0.5, "frac={frac}");
        assert!(fade > 0.0 && fade < ttl, "fade={fade} ttl={ttl}");

        // Non-finite timers return an exact no-shrink multiplier.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let s = render_toast_exit_shrink_scale(timer);
            assert_eq!(s, 1.0, "timer={timer} s={s}");
        }

        // Rest while alive and at the fade start.
        for timer in [ttl, 1.0f32, fade + 0.2, fade] {
            let s = render_toast_exit_shrink_scale(timer);
            assert!((s - 1.0).abs() < 1e-6, "timer={timer} s={s}");
        }

        // Through the fade tail: linear recede down to 1 - frac at expiry.
        let expiry = render_toast_exit_shrink_scale(0.0);
        assert!((expiry - (1.0 - frac)).abs() < 1e-5, "expiry={expiry}");
        let negative = render_toast_exit_shrink_scale(-0.3);
        assert!(
            (negative - (1.0 - frac)).abs() < 1e-5,
            "negative={negative}"
        );
        let quarter_elapsed = render_toast_exit_shrink_scale(fade * 0.75);
        assert!(
            (quarter_elapsed - (1.0 - frac * 0.25)).abs() < 1e-5,
            "quarter_elapsed={quarter_elapsed}"
        );
        let half = render_toast_exit_shrink_scale(fade * 0.5);
        assert!((half - (1.0 - frac * 0.5)).abs() < 1e-5, "half={half}");
        let three_quarters = render_toast_exit_shrink_scale(fade * 0.25);
        assert!(
            (three_quarters - (1.0 - frac * 0.75)).abs() < 1e-5,
            "three_quarters={three_quarters}"
        );

        // Sweep timer 0..=ttl: finite, bounded, deterministic, non-decreasing.
        let mut prev = f32::NEG_INFINITY;
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let s = render_toast_exit_shrink_scale(timer);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!((1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&s), "i={i} s={s}");
            assert!(prev <= s + 1e-6, "i={i} prev={prev} s={s}");
            prev = s;
            assert_eq!(
                s.to_bits(),
                render_toast_exit_shrink_scale(timer).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn render_toast_eased_exit_float_and_shrink_settle_smoothly() {
        let fade = RENDER_TOAST_FADE_S;
        let exit = RENDER_TOAST_EXIT_PX;
        let frac = RENDER_TOAST_EXIT_SHRINK_FRAC;

        // Non-finite timers return exact no-drift / no-shrink values.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(render_toast_exit_px_eased(timer), 0.0, "exit timer={timer}");
            assert_eq!(
                render_toast_exit_shrink_scale_eased(timer),
                1.0,
                "shrink timer={timer}"
            );
        }

        // Hold at or above the fade tail: resting height and full size.
        for timer in [fade, 1.2f32, 3.0] {
            let e = render_toast_exit_px_eased(timer);
            let s = render_toast_exit_shrink_scale_eased(timer);
            assert!(e.abs() < 1e-6, "hold timer={timer} e={e}");
            assert!((s - 1.0).abs() < 1e-6, "hold timer={timer} s={s}");
        }

        // Expiry clamps at the full exit float and recede.
        for timer in [0.0f32, -0.2] {
            let e = render_toast_exit_px_eased(timer);
            let s = render_toast_exit_shrink_scale_eased(timer);
            assert!((e - exit).abs() < 1e-6, "expiry timer={timer} e={e}");
            assert!(
                (s - (1.0 - frac)).abs() < 1e-6,
                "expiry timer={timer} s={s}"
            );
        }

        // Quarter progress (f = 0.25, smoothstep s = 0.15625): trails the
        // linear ramp.
        let quarter_timer = fade * 0.75;
        let quarter_exit = render_toast_exit_px_eased(quarter_timer);
        let quarter_shrink = render_toast_exit_shrink_scale_eased(quarter_timer);
        assert!(
            (quarter_exit - exit * 0.15625).abs() < 1e-4,
            "quarter_exit={quarter_exit}"
        );
        assert!(
            (quarter_shrink - (1.0 - frac * 0.15625)).abs() < 1e-5,
            "quarter_shrink={quarter_shrink}"
        );

        // Halfway (f = 0.5, s = 0.5): midpoint preserved.
        let half_timer = fade * 0.5;
        let half_exit = render_toast_exit_px_eased(half_timer);
        let half_shrink = render_toast_exit_shrink_scale_eased(half_timer);
        assert!(
            (half_exit - exit * 0.5).abs() < 1e-4,
            "half_exit={half_exit}"
        );
        assert!(
            (half_shrink - (1.0 - frac * 0.5)).abs() < 1e-5,
            "half_shrink={half_shrink}"
        );

        // Three-quarter progress (f = 0.75, s = 0.84375): leads the linear
        // ramp and approaches the endpoints with zero velocity.
        let three_quarter_timer = fade * 0.25;
        let three_quarter_exit = render_toast_exit_px_eased(three_quarter_timer);
        let three_quarter_shrink = render_toast_exit_shrink_scale_eased(three_quarter_timer);
        assert!(
            (three_quarter_exit - exit * 0.84375).abs() < 1e-4,
            "three_quarter_exit={three_quarter_exit}"
        );
        assert!(
            (three_quarter_shrink - (1.0 - frac * 0.84375)).abs() < 1e-5,
            "three_quarter_shrink={three_quarter_shrink}"
        );

        // 100-sample ascending sweep over the fade tail: finite, bounded,
        // monotonic in timer, and deterministic.
        let mut prev_exit = f32::INFINITY;
        let mut prev_shrink = f32::NEG_INFINITY;
        for i in 0..=99 {
            let timer = fade * i as f32 / 99.0;
            let e = render_toast_exit_px_eased(timer);
            let s = render_toast_exit_shrink_scale_eased(timer);
            assert!(e.is_finite(), "i={i} e={e}");
            assert!((-1e-5..=exit + 1e-5).contains(&e), "i={i} e={e}");
            assert!(e <= prev_exit + 1e-5, "i={i} prev={prev_exit} e={e}");
            prev_exit = e;
            assert!(s.is_finite(), "i={i} s={s}");
            assert!((1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&s), "i={i} s={s}");
            assert!(s >= prev_shrink - 1e-5, "i={i} prev={prev_shrink} s={s}");
            prev_shrink = s;
            assert_eq!(
                e.to_bits(),
                render_toast_exit_px_eased(timer).to_bits(),
                "i={i}"
            );
            assert_eq!(
                s.to_bits(),
                render_toast_exit_shrink_scale_eased(timer).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn render_toast_eased_exit_matches_legacy_at_ends_and_smoothsteps_interior() {
        let fade = RENDER_TOAST_FADE_S;
        let exit = RENDER_TOAST_EXIT_PX;
        let frac = RENDER_TOAST_EXIT_SHRINK_FRAC;

        // Hold and expiry endpoints match the legacy linear helpers.
        for timer in [0.0f32, -0.2, fade, 1.2] {
            let eased_exit = render_toast_exit_px_eased(timer);
            let legacy_exit = render_toast_exit_px(timer);
            let eased_shrink = render_toast_exit_shrink_scale_eased(timer);
            let legacy_shrink = render_toast_exit_shrink_scale(timer);
            assert!(
                (eased_exit - legacy_exit).abs() < 1e-5,
                "timer={timer} eased={eased_exit} legacy={legacy_exit}"
            );
            assert!(
                (eased_shrink - legacy_shrink).abs() < 1e-5,
                "timer={timer} eased={eased_shrink} legacy={legacy_shrink}"
            );
        }

        // Midpoint of the tail is preserved by the smoothstep.
        let mid = fade * 0.5;
        assert!(
            (render_toast_exit_px_eased(mid) - render_toast_exit_px(mid)).abs() < 1e-5,
            "mid exit"
        );
        assert!(
            (render_toast_exit_px_eased(mid) - exit * 0.5).abs() < 1e-5,
            "mid exit amount"
        );
        assert!(
            (render_toast_exit_shrink_scale_eased(mid) - render_toast_exit_shrink_scale(mid)).abs()
                < 1e-5,
            "mid shrink"
        );
        assert!(
            (render_toast_exit_shrink_scale_eased(mid) - (1.0 - frac * 0.5)).abs() < 1e-5,
            "mid shrink amount"
        );

        // First half of the exit (f = 0.25): eased offset and shrink trail
        // the linear ramp.
        let early = fade * 0.75;
        let eased_early_exit = render_toast_exit_px_eased(early);
        let legacy_early_exit = render_toast_exit_px(early);
        assert!(
            eased_early_exit <= legacy_early_exit - 1e-3,
            "eased={eased_early_exit} legacy={legacy_early_exit}"
        );
        let eased_early_shrink = render_toast_exit_shrink_scale_eased(early);
        let legacy_early_shrink = render_toast_exit_shrink_scale(early);
        assert!(
            eased_early_shrink >= legacy_early_shrink + 1e-4,
            "eased={eased_early_shrink} legacy={legacy_early_shrink}"
        );

        // Third quarter of the exit (f = 0.75): eased offset and shrink lead
        // the linear ramp.
        let late = fade * 0.25;
        let eased_late_exit = render_toast_exit_px_eased(late);
        let legacy_late_exit = render_toast_exit_px(late);
        assert!(
            eased_late_exit >= legacy_late_exit + 1e-3,
            "eased={eased_late_exit} legacy={legacy_late_exit}"
        );
        let eased_late_shrink = render_toast_exit_shrink_scale_eased(late);
        let legacy_late_shrink = render_toast_exit_shrink_scale(late);
        assert!(
            eased_late_shrink <= legacy_late_shrink - 1e-4,
            "eased={eased_late_shrink} legacy={legacy_late_shrink}"
        );

        // Deterministic at an interior sample.
        let probe = fade * 0.3;
        assert_eq!(
            render_toast_exit_px_eased(probe).to_bits(),
            render_toast_exit_px_eased(probe).to_bits()
        );
        assert_eq!(
            render_toast_exit_shrink_scale_eased(probe).to_bits(),
            render_toast_exit_shrink_scale_eased(probe).to_bits()
        );
    }

    #[test]
    fn render_toast_exit_shrink_scale_composes_with_font_pop() {
        let base = RENDER_TOAST_BASE_FONT_PX;
        let amp = RENDER_TOAST_POP_SCALE_AMP;
        let frac = RENDER_TOAST_EXIT_SHRINK_FRAC;
        let fade = RENDER_TOAST_FADE_S;
        let ttl = RENDER_TOAST_S;
        let pop = RENDER_TOAST_POP_S;

        // The arm-time pop settles well before the fade tail begins.
        assert!(ttl - pop > fade, "ttl={ttl} pop={pop} fade={fade}");

        let size =
            |timer: f32| render_toast_font_size(timer) * render_toast_exit_shrink_scale(timer);

        // At arm: full pop peak, no shrink yet.
        let arm = size(ttl);
        assert!((arm - base * (1.0 + amp)).abs() < 1e-4, "arm={arm}");

        // Pop end and fade start: resting base size, still no shrink.
        let settled = size(ttl - pop);
        assert!((settled - base).abs() < 1e-4, "settled={settled}");
        let fade_start = size(fade);
        assert!((fade_start - base).abs() < 1e-4, "fade_start={fade_start}");

        // Mid-fade and expiry: base size recedes linearly by frac.
        let mid = size(fade * 0.5);
        assert!((mid - base * (1.0 - frac * 0.5)).abs() < 1e-4, "mid={mid}");
        let expiry = size(0.0);
        assert!(
            (expiry - base * (1.0 - frac)).abs() < 1e-4,
            "expiry={expiry}"
        );
        assert!((expiry - 15.84).abs() < 1e-4, "expiry={expiry}");

        // Sweep timer 0..=ttl: finite, bounded, deterministic; non-decreasing
        // through the fade tail.
        let mut prev_fade = f32::NEG_INFINITY;
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let s = size(timer);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!(
                (base * (1.0 - frac) - 1e-4..=base * (1.0 + amp) + 1e-4).contains(&s),
                "i={i} s={s}"
            );
            assert_eq!(s.to_bits(), size(timer).to_bits(), "i={i}");
            if timer <= fade {
                assert!(prev_fade <= s + 1e-6, "i={i} prev={prev_fade} s={s}");
                prev_fade = s;
            }
        }
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning compile-time constants is the test's intent
    fn render_toast_tint_maps_each_setting() {
        // Every helper line maps to its setting-kind constant.
        for preset in [
            QualityPreset::Low,
            QualityPreset::Medium,
            QualityPreset::High,
        ] {
            assert_eq!(
                render_toast_tint_rgb(&quality_toast_line(preset)),
                RENDER_TOAST_QUALITY_RGB,
                "quality preset {preset:?}"
            );
        }
        for mode in [
            AaMode::Off,
            AaMode::Fsr1,
            AaMode::Smaa,
            AaMode::Taa,
            AaMode::Fxaa,
        ] {
            assert_eq!(
                render_toast_tint_rgb(&aa_toast_line(mode)),
                RENDER_TOAST_AA_RGB,
                "aa mode {mode:?}"
            );
        }
        for on in [true, false] {
            assert_eq!(
                render_toast_tint_rgb(&cas_toast_line(on)),
                RENDER_TOAST_CAS_RGB
            );
            assert_eq!(
                render_toast_tint_rgb(&wireframe_toast_line(on)),
                RENDER_TOAST_WIREFRAME_RGB
            );
        }
        for idx in [0, 1, 2] {
            assert_eq!(
                render_toast_tint_rgb(&fog_toast_line(idx)),
                RENDER_TOAST_FOG_RGB,
                "fog idx {idx}"
            );
        }

        // Unknown, empty, prefix-without-space and lowercase text stay white.
        for text in [
            "",
            "SOMETHING",
            "QUALITY",
            "AA",
            "CAS",
            "WIREFRAME",
            "FOG",
            "aa low",
            "quality low",
            " QUALITY LOW",
        ] {
            assert_eq!(
                render_toast_tint_rgb(text),
                RENDER_TOAST_DEFAULT_RGB,
                "fallback for {text:?}"
            );
        }

        // All six constants are finite, in [0, 1], and deterministic.
        let tints = [
            RENDER_TOAST_QUALITY_RGB,
            RENDER_TOAST_AA_RGB,
            RENDER_TOAST_CAS_RGB,
            RENDER_TOAST_WIREFRAME_RGB,
            RENDER_TOAST_FOG_RGB,
            RENDER_TOAST_DEFAULT_RGB,
        ];
        for tint in tints {
            for c in tint {
                assert!(c.is_finite(), "non-finite tint component {c}");
                assert!((0.0..=1.0).contains(&c), "out-of-range tint component {c}");
            }
        }
        assert_eq!(RENDER_TOAST_DEFAULT_RGB, [1.0, 1.0, 1.0]);

        // Each setting tint is distinct from white and from every other tint.
        let setting_tints = [
            ("quality", RENDER_TOAST_QUALITY_RGB),
            ("aa", RENDER_TOAST_AA_RGB),
            ("cas", RENDER_TOAST_CAS_RGB),
            ("wireframe", RENDER_TOAST_WIREFRAME_RGB),
            ("fog", RENDER_TOAST_FOG_RGB),
        ];
        for (i, (name_a, a)) in setting_tints.iter().enumerate() {
            assert_ne!(*a, RENDER_TOAST_DEFAULT_RGB, "{name_a} matches default");
            for (name_b, b) in &setting_tints[i + 1..] {
                assert_ne!(a, b, "{name_a} tint matches {name_b}");
            }
        }

        // Pure and deterministic across repeated calls.
        for line in [
            quality_toast_line(QualityPreset::High),
            aa_toast_line(AaMode::Taa),
            cas_toast_line(true),
            wireframe_toast_line(false),
            fog_toast_line(2),
            String::new(),
        ] {
            assert_eq!(render_toast_tint_rgb(&line), render_toast_tint_rgb(&line));
        }
    }

    #[test]
    fn render_toast_tint_keeps_pulse_alpha() {
        let pulse_min = RENDER_TOAST_PULSE_MIN;
        let pulse_rate = RENDER_TOAST_PULSE_RAD_PER_S;
        let timer = RENDER_TOAST_S;
        let t = 0.3;

        // Independent pulse factor at full opacity (timer >= fade tail).
        let base = render_toast_alpha(timer);
        assert!((base - 1.0).abs() < 1e-6);
        let s = 0.5 + 0.5 * (t * pulse_rate).sin();
        let expected = base * (pulse_min + (1.0 - pulse_min) * s);
        let alpha = render_toast_pulse_alpha(timer, t);
        assert!(
            (alpha - expected).abs() < 1e-6,
            "pulse alpha {alpha} vs expected {expected}"
        );
        assert!(alpha.is_finite() && (pulse_min - 1e-5..=1.0 + 1e-5).contains(&alpha));

        // The tinted colour keeps the tint RGB and carries only the pulse
        // alpha.
        for tint in [RENDER_TOAST_QUALITY_RGB, RENDER_TOAST_FOG_RGB] {
            let c = Color::srgba(tint[0], tint[1], tint[2], alpha).to_srgba();
            assert!(
                (c.red - tint[0]).abs() < 1e-5,
                "red {} vs {}",
                c.red,
                tint[0]
            );
            assert!(
                (c.green - tint[1]).abs() < 1e-5,
                "green {} vs {}",
                c.green,
                tint[1]
            );
            assert!(
                (c.blue - tint[2]).abs() < 1e-5,
                "blue {} vs {}",
                c.blue,
                tint[2]
            );
            assert!(
                (c.alpha - alpha).abs() < 1e-5,
                "alpha {} vs {alpha}",
                c.alpha
            );
        }

        // In the fade tail the pulse stays within the faded envelope.
        let fade_timer = RENDER_TOAST_FADE_S * 0.25;
        for t in [0.0, 0.3, 1.0, 2.7] {
            let fade_alpha = render_toast_pulse_alpha(fade_timer, t);
            assert!(
                fade_alpha <= 0.25 + 1e-5,
                "fade alpha {fade_alpha} at t {t} exceeds 0.25 envelope"
            );
        }
    }

    #[test]
    fn render_toast_tint_at_breathes_toward_white_and_guards() {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};

        // Constants are pinned and sane (bound to locals).
        let pull = RENDER_TOAST_TINT_CREST_PULL;
        assert!((pull - 0.35).abs() < 1e-6, "pull={pull}");
        assert!(pull.is_finite() && pull > 0.0 && pull < 1.0);
        let rate = RENDER_TOAST_PULSE_RAD_PER_S;
        assert!((rate - 6.0).abs() < 1e-6, "rate={rate}");

        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let half_t = PI / rate;
        let period = TAU / rate;

        for text in [
            "QUALITY HIGH",
            "AA TAA",
            "CAS ON",
            "WIREFRAME OFF",
            "FOG DENSE",
            "",
            "junk",
        ] {
            let base = render_toast_tint_rgb(text);
            let midpoint: [f32; 3] = [
                base[0] + (1.0 - base[0]) * 0.35 * 0.5,
                base[1] + (1.0 - base[1]) * 0.35 * 0.5,
                base[2] + (1.0 - base[2]) * 0.35 * 0.5,
            ];
            let crest: [f32; 3] = [
                base[0] + (1.0 - base[0]) * 0.35,
                base[1] + (1.0 - base[1]) * 0.35,
                base[2] + (1.0 - base[2]) * 0.35,
            ];

            // Non-finite time returns the base tint exactly.
            for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let got = render_toast_tint_at(text, bad_t);
                for c in 0..3 {
                    assert_eq!(
                        got[c].to_bits(),
                        base[c].to_bits(),
                        "text={text:?} bad_t={bad_t} c={c}"
                    );
                }
            }

            let at_zero = render_toast_tint_at(text, 0.0);
            let at_crest = render_toast_tint_at(text, crest_t);
            let at_trough = render_toast_tint_at(text, trough_t);
            let at_half = render_toast_tint_at(text, half_t);
            for c in 0..3 {
                assert!(
                    (at_zero[c] - midpoint[c]).abs() < 1e-5,
                    "t=0 text={text:?} c={c}: {} vs {}",
                    at_zero[c],
                    midpoint[c]
                );
                assert!(
                    (at_half[c] - midpoint[c]).abs() < 1e-5,
                    "half text={text:?} c={c}: {} vs {}",
                    at_half[c],
                    midpoint[c]
                );
                assert!(
                    (at_crest[c] - crest[c]).abs() < 1e-5,
                    "crest text={text:?} c={c}: {} vs {}",
                    at_crest[c],
                    crest[c]
                );
                assert!(
                    (at_trough[c] - base[c]).abs() < 1e-5,
                    "trough text={text:?} c={c}: {} vs {}",
                    at_trough[c],
                    base[c]
                );
            }

            // Periodic in t with TAU / RATE.
            for t in [0.05f32, 0.2] {
                let a = render_toast_tint_at(text, t);
                let b = render_toast_tint_at(text, t + period);
                for c in 0..3 {
                    assert!(
                        (b[c] - a[c]).abs() < 1e-4,
                        "period drift text={text:?} t={t} c={c}: {} vs {}",
                        a[c],
                        b[c]
                    );
                }
            }

            // Sweep one full period: finite, bounded, deterministic.
            for i in 0..100 {
                let t = period * i as f32 / 99.0;
                let rgb = render_toast_tint_at(text, t);
                let again = render_toast_tint_at(text, t);
                for c in 0..3 {
                    let v = rgb[c];
                    assert!(v.is_finite(), "non-finite text={text:?} t={t} c={c}: {v}");
                    assert!(
                        v >= base[c] - 1e-5 && v <= 1.0 + 1e-5,
                        "out of range text={text:?} t={t} c={c}: {v} base={}",
                        base[c]
                    );
                    assert_eq!(v.to_bits(), again[c].to_bits(), "text={text:?} t={t} c={c}");
                }
            }

            // White default text stays white at every t.
            if text.is_empty() {
                for i in 0..100 {
                    let t = period * i as f32 / 99.0;
                    let rgb = render_toast_tint_at(text, t);
                    for (c, value) in rgb.iter().enumerate() {
                        assert!(
                            (value - 1.0).abs() < 1e-6,
                            "white drift c={c} t={t}: {value}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn render_toast_tint_at_keeps_setting_kinds_distinct() {
        use std::f32::consts::FRAC_PI_2;

        let crest_t = FRAC_PI_2 / RENDER_TOAST_PULSE_RAD_PER_S;
        let quality = render_toast_tint_at("QUALITY HIGH", crest_t);
        let aa = render_toast_tint_at("AA TAA", crest_t);
        let cas = render_toast_tint_at("CAS ON", crest_t);
        let wireframe = render_toast_tint_at("WIREFRAME OFF", crest_t);
        let fog = render_toast_tint_at("FOG DENSE", crest_t);

        // Setting-kind tints stay clearly distinguishable at the crest.
        assert!(
            (quality[0] - aa[0]).abs() > 0.1,
            "quality/aa red: {} vs {}",
            quality[0],
            aa[0]
        );
        assert!(
            (cas[1] - wireframe[1]).abs() > 0.1,
            "cas/wireframe green: {} vs {}",
            cas[1],
            wireframe[1]
        );
        assert!(
            (fog[2] - quality[2]).abs() > 0.1,
            "fog/quality blue: {} vs {}",
            fog[2],
            quality[2]
        );

        // Crest channels are finite, in range, and deterministic.
        for (name, rgb) in [
            ("quality", quality),
            ("aa", aa),
            ("cas", cas),
            ("wireframe", wireframe),
            ("fog", fog),
        ] {
            for c in rgb {
                assert!(c.is_finite(), "{name} non-finite channel {c}");
                assert!((0.0..=1.0).contains(&c), "{name} out-of-range channel {c}");
            }
        }
        assert_eq!(
            render_toast_tint_at("QUALITY HIGH", crest_t).map(f32::to_bits),
            quality.map(f32::to_bits)
        );
        assert_eq!(
            render_toast_tint_at("FOG DENSE", crest_t).map(f32::to_bits),
            fog.map(f32::to_bits)
        );
    }

    #[test]
    fn render_toast_tint_eased_matches_legacy_and_bounds() {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};

        let pull = RENDER_TOAST_TINT_CREST_PULL;
        let rate = RENDER_TOAST_PULSE_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let upper_t = PI / 4.0 / rate;
        let lower_t = 5.0 * PI / 4.0 / rate;
        let period = TAU / rate;

        for text in [
            "QUALITY HIGH",
            "AA TAA",
            "CAS ON",
            "WIREFRAME OFF",
            "FOG DENSE",
            "",
            "junk",
        ] {
            let base = render_toast_tint_rgb(text);
            let crest: [f32; 3] = [
                base[0] + (1.0 - base[0]) * pull,
                base[1] + (1.0 - base[1]) * pull,
                base[2] + (1.0 - base[2]) * pull,
            ];
            let midpoint: [f32; 3] = [
                base[0] + (1.0 - base[0]) * pull * 0.5,
                base[1] + (1.0 - base[1]) * pull * 0.5,
                base[2] + (1.0 - base[2]) * pull * 0.5,
            ];

            // Non-finite time returns the base tint exactly.
            for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let got = render_toast_tint_at_eased(text, bad_t);
                for c in 0..3 {
                    assert_eq!(
                        got[c].to_bits(),
                        base[c].to_bits(),
                        "text={text:?} bad_t={bad_t} c={c}"
                    );
                }
            }

            // Crest, trough, crossings and t=0 match legacy within 1e-6.
            for t in [crest_t, trough_t, 0.0, PI / rate] {
                let eased = render_toast_tint_at_eased(text, t);
                let legacy = render_toast_tint_at(text, t);
                for c in 0..3 {
                    assert!(
                        (eased[c] - legacy[c]).abs() < 1e-6,
                        "text={text:?} t={t} c={c}: eased {} vs legacy {}",
                        eased[c],
                        legacy[c]
                    );
                }
            }

            // Explicit endpoints: trough is base, crest is base + (1-base)*pull,
            // t=0 is the midpoint.
            for c in 0..3 {
                let trough = render_toast_tint_at_eased(text, trough_t)[c];
                let at_crest = render_toast_tint_at_eased(text, crest_t)[c];
                let at_zero = render_toast_tint_at_eased(text, 0.0)[c];
                assert!(
                    (trough - base[c]).abs() < 1e-6,
                    "text={text:?} c={c} trough {trough}"
                );
                assert!(
                    (at_crest - crest[c]).abs() < 1e-6,
                    "text={text:?} c={c} crest {at_crest} vs {}",
                    crest[c]
                );
                assert!(
                    (at_zero - midpoint[c]).abs() < 1e-6,
                    "text={text:?} c={c} midpoint {at_zero} vs {}",
                    midpoint[c]
                );
            }

            // Upper shoulder channels >= legacy and <= crest; lower shoulder
            // channels <= legacy and >= base.
            let upper_eased = render_toast_tint_at_eased(text, upper_t);
            let upper_legacy = render_toast_tint_at(text, upper_t);
            let lower_eased = render_toast_tint_at_eased(text, lower_t);
            let lower_legacy = render_toast_tint_at(text, lower_t);
            for c in 0..3 {
                assert!(
                    upper_eased[c] >= upper_legacy[c] - 1e-6 && upper_eased[c] <= crest[c] + 1e-6,
                    "text={text:?} c={c} upper {} legacy {} crest {}",
                    upper_eased[c],
                    upper_legacy[c],
                    crest[c]
                );
                assert!(
                    lower_eased[c] <= lower_legacy[c] + 1e-6 && lower_eased[c] >= base[c] - 1e-6,
                    "text={text:?} c={c} lower {} legacy {} base {}",
                    lower_eased[c],
                    lower_legacy[c],
                    base[c]
                );
            }

            // Sweep t 0..=100: finite, within [base, crest] subset 0..=1,
            // deterministic, periodic.
            for i in 0..=2000 {
                let t = i as f32 * 0.05;
                let rgb = render_toast_tint_at_eased(text, t);
                let again = render_toast_tint_at_eased(text, t);
                for c in 0..3 {
                    let v = rgb[c];
                    assert!(v.is_finite(), "non-finite text={text:?} t={t} c={c}: {v}");
                    assert!(
                        v >= base[c] - 1e-6 && v <= crest[c] + 1e-6,
                        "out of range text={text:?} t={t} c={c}: {v}"
                    );
                    assert!(
                        (0.0..=1.0).contains(&v),
                        "outside 0..=1 text={text:?} t={t} c={c}: {v}"
                    );
                    assert_eq!(v.to_bits(), again[c].to_bits(), "text={text:?} t={t} c={c}");
                }
            }
            for t in [0.05_f32, 0.2] {
                let a = render_toast_tint_at_eased(text, t);
                let b = render_toast_tint_at_eased(text, t + period);
                for c in 0..3 {
                    assert!(
                        (a[c] - b[c]).abs() < 1e-4,
                        "period drift text={text:?} t={t} c={c}: {} vs {}",
                        a[c],
                        b[c]
                    );
                }
            }
        }
    }

    #[test]
    fn render_toast_breath_eased_runtime_composition() {
        use std::f32::consts::{FRAC_PI_2, PI};

        let rate = RENDER_TOAST_PULSE_RAD_PER_S;
        let pmin = RENDER_TOAST_PULSE_MIN;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let key_times = [crest_t, trough_t, 0.0, PI / rate];
        let texts = ["QUALITY HIGH", "AA TAA", "FOG DENSE", ""];

        for timer in [RENDER_TOAST_S, 0.5, 0.1] {
            let base = render_toast_alpha_eased(timer);
            let lower = base * pmin - 1e-6;
            let upper = base + 1e-6;
            for text in texts {
                // Sweep: alpha within [base * MIN, base]; composed sRGBA colour
                // carries the eased tint RGB and the eased pulse alpha.
                for i in 0..100 {
                    let t = i as f32 * 0.05;
                    let alpha = render_toast_pulse_alpha_breath_eased(timer, t);
                    let tint = render_toast_tint_at_eased(text, t);
                    assert!(alpha.is_finite(), "alpha non-finite timer {timer} t {t}");
                    assert!(
                        (lower..=upper).contains(&alpha),
                        "alpha out of bounds timer {timer} t {t}: {alpha}"
                    );
                    let color = Color::srgba(tint[0], tint[1], tint[2], alpha).to_srgba();
                    assert!((color.red - tint[0]).abs() < 1e-5);
                    assert!((color.green - tint[1]).abs() < 1e-5);
                    assert!((color.blue - tint[2]).abs() < 1e-5);
                    assert!((color.alpha - alpha).abs() < 1e-5);
                    // Determinism.
                    assert_eq!(
                        alpha.to_bits(),
                        render_toast_pulse_alpha_breath_eased(timer, t).to_bits()
                    );
                    assert_eq!(
                        tint.map(f32::to_bits),
                        render_toast_tint_at_eased(text, t).map(f32::to_bits)
                    );
                }

                // Parity with the legacy raw-phase composition at crest,
                // trough, crossings and t=0.
                for t in key_times {
                    let alpha = render_toast_pulse_alpha_breath_eased(timer, t);
                    let tint = render_toast_tint_at_eased(text, t);
                    let legacy_alpha = render_toast_pulse_alpha_eased(timer, t);
                    let legacy_tint = render_toast_tint_at(text, t);
                    let color = Color::srgba(tint[0], tint[1], tint[2], alpha).to_srgba();
                    let legacy =
                        Color::srgba(legacy_tint[0], legacy_tint[1], legacy_tint[2], legacy_alpha)
                            .to_srgba();
                    assert!((color.red - legacy.red).abs() < 1e-5);
                    assert!((color.green - legacy.green).abs() < 1e-5);
                    assert!((color.blue - legacy.blue).abs() < 1e-5);
                    assert!((color.alpha - legacy.alpha).abs() < 1e-5);
                }
            }
        }

        // Zero timer hides the toast regardless of t.
        for t in [0.0, crest_t, trough_t, 0.37] {
            assert_eq!(render_toast_pulse_alpha_breath_eased(0.0, t), 0.0);
        }

        // Legacy raw-phase helpers still return their raw values at crest and
        // trough (unchanged behavior); eased differs from them on the shoulder.
        let upper_t = PI / 4.0 / rate;
        let raw_crest = render_toast_pulse_alpha_eased(RENDER_TOAST_S, crest_t);
        let raw_trough = render_toast_pulse_alpha_eased(RENDER_TOAST_S, trough_t);
        assert!((raw_crest - 1.0).abs() < 1e-5, "raw crest {raw_crest}");
        assert!((raw_trough - pmin).abs() < 1e-5, "raw trough {raw_trough}");
        assert!(
            render_toast_pulse_alpha_breath_eased(RENDER_TOAST_S, upper_t)
                > render_toast_pulse_alpha_eased(RENDER_TOAST_S, upper_t)
        );
        let raw_tint_crest = render_toast_tint_at("QUALITY HIGH", crest_t);
        let raw_tint_trough = render_toast_tint_at("QUALITY HIGH", trough_t);
        let base_rgb = render_toast_tint_rgb("QUALITY HIGH");
        for c in 0..3 {
            assert!((raw_tint_trough[c] - base_rgb[c]).abs() < 1e-6);
            assert!(
                (raw_tint_crest[c]
                    - (base_rgb[c] + (1.0 - base_rgb[c]) * RENDER_TOAST_TINT_CREST_PULL))
                    .abs()
                    < 1e-6
            );
        }
    }

    fn handle_keys_app(keys: &[KeyCode], with_toast: bool) -> App {
        let mut app = App::new();
        let mut input = ButtonInput::<KeyCode>::default();
        for key in keys {
            input.press(*key);
        }
        app.insert_resource(input);
        app.init_resource::<QualitySettings>();
        if with_toast {
            app.init_resource::<RenderToast>();
        }
        app.add_systems(Update, handle_keys);
        app.update();
        app
    }

    #[test]
    fn handle_keys_arms_render_toast_and_keeps_settings() {
        let default = QualitySettings::default();

        // F2: preset advances and arms the quality toast.
        let app = handle_keys_app(&[KeyCode::F2], true);
        let settings = app.world().resource::<QualitySettings>();
        assert_eq!(settings.preset, next_preset(default.preset));
        assert_eq!(settings.aa_mode, default_aa_for_preset(settings.preset));
        let toast = app.world().resource::<RenderToast>();
        assert_eq!(toast.text, quality_toast_line(settings.preset));
        assert_eq!(toast.timer, RENDER_TOAST_S);

        // F3: AA mode advances and arms the AA toast.
        let app = handle_keys_app(&[KeyCode::F3], true);
        let settings = app.world().resource::<QualitySettings>();
        assert_eq!(settings.aa_mode, default.aa_mode.next());
        let toast = app.world().resource::<RenderToast>();
        assert_eq!(toast.text, aa_toast_line(settings.aa_mode));
        assert_eq!(toast.timer, RENDER_TOAST_S);

        // F4: CAS flips and arms the CAS toast.
        let app = handle_keys_app(&[KeyCode::F4], true);
        let settings = app.world().resource::<QualitySettings>();
        assert_eq!(settings.cas_enabled, !default.cas_enabled);
        let toast = app.world().resource::<RenderToast>();
        assert_eq!(toast.text, cas_toast_line(settings.cas_enabled));
        assert_eq!(toast.timer, RENDER_TOAST_S);

        // F5: wireframe flips and arms the wireframe toast.
        let app = handle_keys_app(&[KeyCode::F5], true);
        let settings = app.world().resource::<QualitySettings>();
        assert_eq!(settings.wireframe, !default.wireframe);
        let toast = app.world().resource::<RenderToast>();
        assert_eq!(toast.text, wireframe_toast_line(settings.wireframe));
        assert_eq!(toast.timer, RENDER_TOAST_S);

        // F6: fog index cycles and arms the fog toast.
        let app = handle_keys_app(&[KeyCode::F6], true);
        let settings = app.world().resource::<QualitySettings>();
        assert_eq!(
            settings.fog_density_idx,
            (default.fog_density_idx + 1) % FOG_CYCLE_LEN
        );
        let toast = app.world().resource::<RenderToast>();
        assert_eq!(toast.text, fog_toast_line(settings.fog_density_idx));
        assert_eq!(toast.timer, RENDER_TOAST_S);

        // No keys: defaults untouched, toast stays empty and disarmed.
        let app = handle_keys_app(&[], true);
        let settings = app.world().resource::<QualitySettings>();
        assert_eq!(settings.preset, default.preset);
        assert_eq!(settings.aa_mode, default.aa_mode);
        assert_eq!(settings.cas_enabled, default.cas_enabled);
        assert_eq!(settings.wireframe, default.wireframe);
        assert_eq!(settings.fog_density_idx, default.fog_density_idx);
        let toast = app.world().resource::<RenderToast>();
        assert_eq!(toast.timer, 0.0);
        assert!(toast.text.is_empty());

        // Works without a RenderToast resource (Option param).
        let app = handle_keys_app(&[KeyCode::F4], false);
        assert!(app.world().resource::<QualitySettings>().cas_enabled);
        assert!(app.world().get_resource::<RenderToast>().is_none());
    }

    #[test]
    fn real_map_chunk_meshes_nonempty() {
        let g = build_render_map();
        let data = mesh_chunk(&g, IVec3::ZERO, IVec3::splat(CHUNK_SIZE));
        assert!(!data.is_empty());
        assert_eq!(data.indices.len() % 6, 0, "quads emit 6 indices each");
        assert!(data.positions.len() * 4 >= data.indices.len());
    }
}
