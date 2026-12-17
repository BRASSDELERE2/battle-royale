//! Gradient sky dome: one inverted sphere, vertex-colour gradient,
//! sun glow baked into the vertex colours. No custom shader, no
//! post-process pass, exactly one extra draw call on every preset
//! (including Low), so it is preset-independent by construction.
//!
//! Why not the Bevy 0.20 built-in `Skybox` component
//! (`bevy_light::Skybox`, rendered by `bevy_core_pipeline`'s
//! `SkyboxPlugin`, verified in the pinned 0.20.1 registry sources)?
//! It needs a cubemap `Image` asset; generating 6 correctly-oriented
//! faces CPU-side is more code and more failure modes (face seam /
//! rotation mistakes, mipmap/filter setup) for the same pixels. The
//! plan also forbids atmosphere/volumetrics, so `AtmospherePlugin`
//! (LUT passes, fog+scattering integration) is out of scope. A
//! vertex-colour dome gives the identical horizon/zenith colours
//! with one opaque mesh draw and zero extra passes.
//!
//! Colour source of truth: the horizon stop is NOT a copy of the fog
//! colour. [`spawn_sky_when_fog_ready`] reads `DistanceFog.color`
//! off the world camera (inserted by `render::apply_quality_to_cameras`,
//! the single place that defines it) the first frame it exists, and
//! bakes that colour into the dome's horizon band. If the fog colour
//! changes in render.rs, the sky follows on the next launch.
//!
//! Silhouette separation: above the horizon the gradient starts
//! exactly at the fog colour (fully-fogged distant geometry melts
//! into the sky), while just *below* the horizon the dome darkens
//! to 0.82x the fog colour, so the 64 m map edge — seen against the
//! lower hemisphere when looking slightly down past it — keeps a
//! subtle value step instead of hard-clipping into a flat clear
//! colour.
//!
//! `fog_enabled: false` on the material is load-bearing: at dome
//! distance (~90 m) the per-preset linear fog (Low 50..130 m,
//! `render::QualitySettings::fog_falloff`) would wash ~50% of the
//! gradient back to the fog colour.
//!
//! Sun/mid-sky sources of truth (X1 lighting, #16): the baked sun
//! glow aims along `render::SUN_POSITION`, and the mid-sky stop is
//! `render::ambient_color()` (the cool sky-fill tint), so the dome
//! tracks the lighting rig instead of mirroring constants. The
//! pinned EV100 9.7 / TonyMcMapface tonemapping applies to the
//! unlit vertex colours like every other surface.
//!
//! Sun disc: the baked glow alone is a broad halo (the dome's 7.5 deg
//! tessellation cannot resolve a crisp edge), so a small additive
//! triangle-list disc draws the actual sun on top of it. The disc lies
//! in the plane perpendicular to `render::SUN_POSITION` at 0.94 x
//! [`DOME_RADIUS_M`] (84.6 m), is 4 m in radius there (~5.4 deg angular
//! diameter, a deliberate game exaggeration of the real 0.53 deg sun)
//! and faces the arena centre. Vertex colours are linear HDR RGBA:
//! white-hot core (2.2, 2.0, 1.7), warm-gold shoulders, alpha 0.0 at
//! the rim, blended with `AlphaMode::Add` and `fog_enabled: false`.
//! The baked halo in [`sky_color`] stays unchanged: the alpha-0 rim is
//! what makes the crisp disc melt into it without a hard edge.
//!
//! Sun pulse: the sun-disc entity ([`SunDisc`]) is scaled uniformly every
//! frame in [`pulse_sun_disc`] — a gentle +/-1.5% breathing at 0.8 rad/s
//! ([`SUN_PULSE_AMP`], [`SUN_PULSE_RATE`]) around its resting scale of
//! 1.0. The runtime visual path uses the cubic-smoothstep-eased slow
//! breath: [`sun_breath_weight_eased`] maps the raw slow sine weight
//! through `w * w * (3.0 - 2.0 * w)` (zero slope at crest and trough,
//! symmetric `e(0.5) = 0.5`, equal to the raw weight at crest, trough and
//! zero crossings), driving [`sun_pulse_scale_eased`] and
//! [`sun_pulse_tint_eased`]. The legacy raw helpers [`sun_pulse_scale`]
//! and [`sun_pulse_tint`] stay unchanged for compatibility and tests. In
//! sync with the same phase, the eased tint breathes the shared sun
//! material's `base_color` from neutral white ([`SUN_TINT_NEUTRAL_RGB`],
//! trough) to a subtle warm tint ([`SUN_TINT_WARM_RGB`], crest) — red
//! rises and blue drops slightly, so the additive glare swells and warms
//! at the crest while multiplying the baked vertex core/halo colours
//! (which stay untouched). A secondary quick glare flicker from the pure
//! guarded [`sun_glare_flicker`] helper (`1.0 + SUN_GLARE_FLICKER_AMP *
//! sin(t * SUN_GLARE_FLICKER_RAD_PER_S)`, `SUN_GLARE_FLICKER_AMP` =
//! 0.035, `SUN_GLARE_FLICKER_RAD_PER_S` = 4.3, bounded 0.965..=1.035;
//! non-finite `t` -> 1.0) is layered onto both the scale and the warm
//! tint. The composed runtime helpers are [`sun_pulse_scale_at_eased`]
//! (eased slow scale times flicker) and [`sun_glare_warm_tint_at_eased`]
//! (eased slow tint times flicker plus the additive warm shift); the
//! legacy composed wrappers [`sun_pulse_scale_at`], [`sun_pulse_tint_at`]
//! and [`sun_glare_warm_tint_at`] multiply the unchanged raw base values
//! by the same flicker and stay unchanged. `pulse_sun_disc` uses the
//! eased `_at` helpers so the glare glints like a hot light source with a
//! softened breath. The disc's translation and orientation (and the cloud
//! layers) stay untouched, so the glare subtly shimmers and warms without
//! visibly moving the sun; the dome is untouched by the sun pulse and
//! instead breathes independently via [`breathe_sky_dome`]; a non-finite
//! clock still falls back to neutral tint and resting scale.
//!
//! Warm glare crest: the live sun-disc tint is warmed at each fast
//! glare-flicker crest. The runtime path uses the pure guarded
//! [`sun_glare_warm_tint_at_eased`] helper, which mirrors the unchanged
//! legacy [`sun_glare_warm_tint_at`] on the eased slow pulse: starting
//! from [`sun_pulse_tint_eased`]`(t)` multiplied by the uniform glare
//! flicker brightness, each channel gets an additive warm boost
//! `SUN_GLARE_WARM_AMP * s * [1.0, 0.5, 0.15]` (red most, green half,
//! blue almost none; `s = 0.5 + 0.5 * sin(t *
//! SUN_GLARE_FLICKER_RAD_PER_S)`, 0 at flicker trough, 1 at crest;
//! `SUN_GLARE_WARM_AMP` = 0.12), so the disc flares warmer as it glints
//! brighter. Non-finite `t` returns exact neutral
//! [`SUN_TINT_NEUTRAL_RGB`] (mirroring the legacy neutral fallback);
//! bounded, with the additive warm shift periodic at the flicker period,
//! deterministic; the legacy helpers [`sun_pulse_scale_at`],
//! [`sun_pulse_tint_at`] and [`sun_glare_warm_tint_at`] are unchanged.
//!
//! Clouds: two drifting vertex-coloured box layers share the dome
//! centre and the same `unlit` / `fog_enabled: false` material
//! settings. The low layer (~14 clusters at 28-38 m) is solid and
//! sun-shaded: tops stay brightest, bottoms darkest, and each vertical
//! face colour comes from [`cloud_face_color`], which lerps between a
//! cool shaded tint and a warm sunlit tint by `normal . sun_dir`
//! (clamped to 0..1, sun direction from `render::SUN_POSITION`). The
//! high layer (`build_high_cloud_mesh`, ~10 sparse wide thin clusters
//! at 46-58 m) uses pale translucent vertex colours (alpha 0.55-0.72,
//! `AlphaMode::Blend`) and drifts faster (0.75 m/s vs 0.4 m/s), so the
//! layers slide past each other for a cheap parallax cue. Both layers
//! now ride a gentle sinusoidal wind gust contributed by
//! [`cloud_drift_offset`]: linear drift plus
//! `gust_amp * sin(elapsed * gust_rate)`. The low layer's gust has
//! amplitude 0.8 m at 0.25 rad/s ([`LOW_CLOUD_GUST_AMP_M`],
//! [`LOW_CLOUD_GUST_RAD_PER_S`], instantaneous speed 0.2..0.6 m/s) and
//! the high layer's has amplitude 1.2 m at 0.3 rad/s
//! ([`HIGH_CLOUD_GUST_AMP_M`], [`HIGH_CLOUD_GUST_RAD_PER_S`],
//! 0.39..1.11 m/s), so the clouds subtly speed up and slow down while
//! always drifting forward. Offsets are wrapped over the same 320 m span
//! via [`cloud_drift_x`]; mesh data, breath/tint phases, wrap span and
//! the elapsed-0 offset (-160 m) stay unchanged.
//!
//! Cloud float and depth sway: both layers also float gently up and down
//! around their resting height (y = 2.0) via the pure guarded
//! [`cloud_float_y`]`(t, amp, rate)` helper, which returns `amp * sin(t *
//! rate)` (non-finite `t`/`amp`/`rate` -> 0.0, bounded `[-|amp|, |amp|]`,
//! periodic `TAU / |rate|`). The low layer floats +/- [`LOW_CLOUD_FLOAT_AMP_M`]
//! (0.5 m) at [`LOW_CLOUD_FLOAT_RAD_PER_S`] (0.22 rad/s, ~28.6 s cycle)
//! and the high layer +/- [`HIGH_CLOUD_FLOAT_AMP_M`] (0.85 m) at
//! [`HIGH_CLOUD_FLOAT_RAD_PER_S`] (0.18 rad/s, ~34.9 s cycle), written in
//! [`drift_clouds`] as `translation.y = 2.0 + float` alongside the
//! existing x drift/gust offsets, so the layers float out of step with
//! each other and with the drift. The same [`drift_clouds`] pass also
//! sways each layer's z gently around its spawn baseline (`centre.z`) via
//! the pure guarded [`cloud_sway_z`]`(t, amp, rate)` helper, which returns
//! `amp * cos(t * rate)` (non-finite `t`/`amp`/`rate` -> 0.0, bounded
//! `[-|amp|, |amp|]`, periodic `TAU / |rate|`). The low layer sways +/-
//! [`LOW_CLOUD_SWAY_AMP_M`] (0.35 m) at [`LOW_CLOUD_SWAY_RAD_PER_S`]
//! (0.17 rad/s, ~37.0 s cycle) and the high layer +/- [`HIGH_CLOUD_SWAY_AMP_M`]
//! (0.55 m) at [`HIGH_CLOUD_SWAY_RAD_PER_S`] (0.21 rad/s, ~29.9 s cycle),
//! so z sway is out of step with each other, the y float (0.22/0.18 rad/s)
//! and the drift; because cosine is quarter-cycle out of phase with the
//! sine of [`cloud_float_y`], the layers trace a soft ellipse in y/z.
//! Spawn transforms, breath/tints and wrap stay untouched.
//!
//! High cloud breathing: the high layer's shared `StandardMaterial`
//! base colour is pulsed every frame by [`breathe_high_clouds`] using
//! the cubic-smoothstep-eased [`high_cloud_alpha_eased`] — a subtle
//! 72%..100% breathing at 0.6 rad/s ([`HIGH_CLOUD_BREATH_MIN_ALPHA`],
//! [`HIGH_CLOUD_BREATH_RAD_PER_S`]) — and [`high_cloud_tint_eased`],
//! which warms the RGB channels in sync from neutral white at the trough
//! to a subtle sunlit tint at the crest ([`HIGH_CLOUD_TINT_NEUTRAL_RGB`],
//! [`HIGH_CLOUD_TINT_WARM_RGB`]). The easing maps the raw sine weight
//! `w` through `w * w * (3.0 - 2.0 * w)` (zero slope at crest and trough,
//! faster shoulders, equal to the raw weight at crest, trough and zero
//! crossings); the legacy raw helpers [`high_cloud_alpha`] and
//! [`high_cloud_tint`] stay unchanged for compatibility and tests.
//! Because the mesh vertex alpha (0.55-0.72) multiplies the material
//! base alpha, the wispy layer's effective opacity gently waxes and
//! wanes independently of the low layer, while the dome and sun disc stay
//! untouched; the vertex colours themselves are not modified.
//!
//! Low cloud breathing: the low layer's shared `StandardMaterial` base
//! colour is gently tinted and breathed every frame by
//! [`breathe_low_clouds`] using the cubic-smoothstep-eased
//! [`low_cloud_tint_eased`] — a slower, slightly stronger warm breath at
//! 0.45 rad/s ([`LOW_CLOUD_TINT_RAD_PER_S`], ~13.96 s per cycle) from
//! neutral white at the trough to a subtle sunlit warm at the crest
//! ([`LOW_CLOUD_TINT_NEUTRAL_RGB`], [`LOW_CLOUD_TINT_WARM_RGB`]) — and
//! [`low_cloud_alpha_eased`], which breathes the material alpha in the
//! same slow phase between [`LOW_CLOUD_BREATH_MIN_ALPHA`] (0.90) at the
//! neutral/cool trough and 1.0 at the warm crest, so the solid clouds
//! read as sun-warmed at sunset, thin slightly when neutral and
//! thicken/warm at the crest without ever vanishing. Both eased helpers
//! apply the same cubic-smoothstep weight easing as the high layer (zero
//! slope at crest and trough, faster shoulders, matching the raw weight
//! at crest, trough and zero crossings); the legacy raw helpers
//! [`low_cloud_tint`] and [`low_cloud_alpha`] stay unchanged for
//! compatibility and tests. Non-finite time returns neutral white at
//! alpha 1.0. Drift, mesh data, the high layer, dome and sun disc stay
//! untouched.
//!
//! Sky-dome breathing: the gradient dome entity ([`SkyDome`]) has its
//! shared `StandardMaterial` `base_color` gently tinted every frame by
//! [`breathe_sky_dome`] using the pure guarded cubic-smoothstep-eased
//! [`sky_dome_tint_eased`] helper at [`SKY_DOME_BREATH_RAD_PER_S`] (0.23
//! rad/s, ~27.3 s per cycle, incommensurate with the cloud
//! float/sway/tint rates so the dome breathes independently of the
//! clouds); the legacy raw [`sky_dome_tint`] stays unchanged for
//! compatibility and tests. The tint is a subtle linear-HDR
//! multiplier around neutral white: it drifts from a slightly dimmer,
//! cooler trough ([`SKY_DOME_TINT_COOL_RGB`], about -1.5% red and -0.8%
//! green with blue fixed at 1.0) to a slightly brighter, warmer crest
//! ([`SKY_DOME_TINT_WARM_RGB`], about +1.5% red and +0.8% green with blue
//! fixed at 1.0); the midpoint of cool and warm is exactly neutral white
//! `[1.0, 1.0, 1.0]`, matching the static `Color::WHITE` spawn base
//! colour so the dome returns to neutral at the sine zero crossings.
//! Zero preset dependence: one material base-colour write on the single
//! dome entity, no extra pass, shader or uniform. The dome vertex colours
//! still carry the horizon/zenith/sun-glow gradient and are only
//! multiplied by this subtle tint, so the warm/cool drift stays synced
//! conceptually with the sun pulse, the cloud/cloud-layer breaths and the
//! fog tint layers of the atmosphere while nothing moves. Non-finite
//! time returns exact neutral `[1.0, 1.0, 1.0]`; mesh, transform, sun
//! disc, clouds, fog and vertex colours stay untouched.
//!
//! Wiring (see `render::install`): `crate::sky::install(&mut app);`
//! registers the spawn system plus the per-frame cloud drift, sun pulse
//! and dome/cloud breath systems.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::log::info;
use bevy::material::AlphaMode;
use bevy::mesh::Indices;
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;

/// Dome radius in metres. Must stay inside the Low preset's far
/// plane (150 m, `shared::config::quality_preset(Low).view_distance_m`)
/// from any camera position on the 64 m map: worst case is a corner
/// camera (45.3 m from the arena centre) looking at the far wall,
/// 45.3 + 90 = 135.3 m < 150 m. Higher presets have larger far
/// planes, and the gradient is direction-based, so the radius is
/// invisible in the image.
pub const DOME_RADIUS_M: f32 = 90.0;

/// Azimuth segments around the dome (48 -> 7.5 deg steps).
pub const DOME_AZIMUTH_SEGMENTS: usize = 48;
/// Latitude bands pole-to-pole (24 -> 7.5 deg steps). Vertex-colour
/// interpolation smooths the gradient between rings; the sun glow
/// is a broad halo at this tessellation, which is the intent.
pub const DOME_LATITUDE_BANDS: usize = 24;

/// Distance of the sun disc's centre from the dome centre, as a
/// fraction of [`DOME_RADIUS_M`]. Inside the dome so the additive
/// disc is depth-tested against the dome instead of z-fighting it.
pub const SUN_DISC_DISTANCE_FACTOR: f32 = 0.94;
/// Sun disc radius in metres at that distance (4 m at 84.6 m ->
/// ~5.4 deg angular diameter, a deliberate game exaggeration of the
/// real 0.53 deg sun; the baked halo in [`sky_color`] spreads wider).
pub const SUN_DISC_RADIUS_M: f32 = 4.0;
/// Segments around the disc (32 -> 11.25 deg steps: reads as round
/// at 4 m, and 7 * 32 = 224 triangles is one cheap additive draw).
pub const SUN_DISC_SEGMENTS: usize = 32;
/// Fractional amplitude of the sun disc's breathing pulse: uniform
/// scale oscillates +/-1.5% around 1.0 ([`sun_pulse_scale`]).
pub const SUN_PULSE_AMP: f32 = 0.015;
/// Angular rate of the sun disc's breathing pulse in radians/second
/// (one full cycle is `TAU / SUN_PULSE_RATE` ~ 7.85 s).
pub const SUN_PULSE_RATE: f32 = 0.8;
/// Linear RGB multiplier on the sun-disc material at the resting/trough
/// pulse phase: neutral white, so the baked vertex core/halo colours
/// render unchanged ([`sun_pulse_tint`]).
pub const SUN_TINT_NEUTRAL_RGB: [f32; 3] = [1.0, 1.0, 1.0];
/// Linear RGB multiplier on the sun-disc material at the warm pulse
/// crest: red rises and blue drops slightly, so the additive glow warms
/// as the disc swells ([`sun_pulse_tint`]).
pub const SUN_TINT_WARM_RGB: [f32; 3] = [1.06, 1.0, 0.86];
/// Fractional amplitude of the secondary quick glare flicker layered onto the
/// sun disc's slow breathing pulse: the flicker multiplier swings between
/// `1.0 - SUN_GLARE_FLICKER_AMP` (0.965x) and `1.0 + SUN_GLARE_FLICKER_AMP`
/// (1.035x) via [`sun_glare_flicker`], giving the additive solar glare a
/// lively hot-light glint on top of the gentle 0.8 rad/s pulse.
pub const SUN_GLARE_FLICKER_AMP: f32 = 0.035;
/// Angular rate (radians per second) of the secondary sun glare flicker
/// (~1.46 s per full cycle at 4.3 rad/s, much quicker than the 0.8 rad/s
/// base sun pulse).
pub const SUN_GLARE_FLICKER_RAD_PER_S: f32 = 4.3;
/// Peak additive warm-glare boost (linear RGB, red channel) added to the
/// sun-disc tint at the crest of its fast glare flicker via
/// [`sun_glare_warm_tint_at`]: the red channel gains `SUN_GLARE_WARM_AMP`
/// (0.12), green half that (0.06) and blue 15% (0.018), so the glint warms
/// toward hot flare light instead of only scaling uniformly.
pub const SUN_GLARE_WARM_AMP: f32 = 0.12;

/// White-hot disc centre (linear HDR RGBA; channels above 1.0 tonemap
/// to a white core like the rest of the scene).
const SUN_DISC_CORE_RGBA: [f32; 4] = [2.2, 2.0, 1.7, 1.0];
/// Radial rings from core to rim as (radius fraction, linear RGBA):
/// warm-gold shoulders falling to alpha 0.0 at the rim so the additive
/// blend melts into the dome's baked glow with no hard edge.
const SUN_DISC_RINGS: [(f32, [f32; 4]); 4] = [
    (0.45, [1.80, 1.45, 0.90, 0.90]),
    (0.70, [1.20, 0.85, 0.45, 0.55]),
    (0.85, [0.75, 0.50, 0.25, 0.22]),
    (1.00, [0.0, 0.0, 0.0, 0.0]),
];

/// Multiplier on the fog colour just below the horizon (map-edge
/// silhouette separation, see module docs).
const BELOW_HORIZON_DARKENING: f32 = 0.82;
/// Elevation (dir.y) where the below-horizon darkening saturates.
const BELOW_HORIZON_FULL_Y: f32 = -0.18;
/// Elevation where the mid-sky stop sits.
const MID_SKY_Y: f32 = 0.35;

/// Mid-sky stop: render.rs's ambient sky-fill tint (`ambient_color()`,
/// X1 #16), between the fog-colour horizon and the zenith.
fn mid_sky_linear() -> [f32; 3] {
    let c = crate::render::ambient_color().to_linear();
    [c.red, c.green, c.blue]
}

/// Zenith stop (sRGB).
fn zenith_linear() -> [f32; 3] {
    srgb_to_linear(0.13, 0.30, 0.68)
}

/// Warm sun-glow tint (sRGB) added toward the sun direction.
fn sun_tint_linear() -> [f32; 3] {
    srgb_to_linear(1.0, 0.82, 0.55)
}

fn srgb_to_linear(r: f32, g: f32, b: f32) -> [f32; 3] {
    let c = Color::srgb(r, g, b).to_linear();
    [c.red, c.green, c.blue]
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Sky colour (linear RGB) for a unit view direction: vertical
/// gradient with the horizon stop at `horizon` (the fog colour,
/// linear RGB), plus a baked warm glow toward `sun_dir`.
/// Channels may exceed 1.0 near the sun (HDR vertex colour, tonemapped
/// like the rest of the scene).
pub fn sky_color(dir: Vec3, sun_dir: Vec3, horizon: [f32; 3]) -> [f32; 4] {
    let y = dir.y.clamp(-1.0, 1.0);
    let base = if y >= 0.0 {
        if y < MID_SKY_Y {
            mix3(horizon, mid_sky_linear(), smoothstep(y / MID_SKY_Y))
        } else {
            mix3(
                mid_sky_linear(),
                zenith_linear(),
                smoothstep((y - MID_SKY_Y) / (1.0 - MID_SKY_Y)),
            )
        }
    } else {
        let dark = [
            horizon[0] * BELOW_HORIZON_DARKENING,
            horizon[1] * BELOW_HORIZON_DARKENING,
            horizon[2] * BELOW_HORIZON_DARKENING,
        ];
        mix3(horizon, dark, smoothstep(y / BELOW_HORIZON_FULL_Y))
    };

    // Baked sun glow: broad halo + tighter core. Suppressed below the
    // horizon so the below-horizon band stays a clean darkening step.
    let sun_amount = dir
        .normalize_or_zero()
        .dot(sun_dir.normalize_or_zero())
        .max(0.0);
    let horizon_fade = smoothstep((y + 0.05) / 0.20);
    let glow = (sun_amount.powf(6.0) * 0.16 + sun_amount.powf(48.0) * 0.30) * horizon_fade;
    let tint = sun_tint_linear();
    [
        base[0] + tint[0] * glow,
        base[1] + tint[1] * glow,
        base[2] + tint[2] * glow,
        1.0,
    ]
}

/// Build the inverted dome mesh: `radius`-metre sphere around the
/// origin, normals outward (lighting is off, so they are inert),
/// colours from [`sky_color`]. Callers translate it to the arena
/// centre.
pub fn build_sky_dome_mesh(radius: f32, sun_dir: Vec3, horizon: [f32; 3]) -> Mesh {
    let cols = DOME_AZIMUTH_SEGMENTS + 1; // duplicated seam column
    let rows = DOME_LATITUDE_BANDS + 1;
    let mut positions = Vec::with_capacity(cols * rows);
    let mut normals = Vec::with_capacity(cols * rows);
    let mut colors = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        // Latitude from +90deg (north pole) to -90deg.
        let lat =
            std::f32::consts::FRAC_PI_2 * (1.0 - 2.0 * (r as f32) / (DOME_LATITUDE_BANDS as f32));
        let (sin_lat, cos_lat) = lat.sin_cos();
        for c in 0..cols {
            let az = std::f32::consts::TAU * (c as f32) / (DOME_AZIMUTH_SEGMENTS as f32);
            let (sin_az, cos_az) = az.sin_cos();
            let dir = Vec3::new(cos_lat * cos_az, sin_lat, cos_lat * sin_az);
            positions.push((dir * radius).to_array());
            normals.push(dir.to_array());
            colors.push(sky_color(dir, sun_dir, horizon));
        }
    }
    let mut indices = Vec::with_capacity(DOME_AZIMUTH_SEGMENTS * DOME_LATITUDE_BANDS * 6);
    for r in 0..DOME_LATITUDE_BANDS {
        for c in 0..DOME_AZIMUTH_SEGMENTS {
            let a = (r * cols + c) as u32;
            let b = a + 1;
            let d = ((r + 1) * cols + c) as u32;
            let e = d + 1;
            // Reversed winding vs an outward sphere (viewed from inside);
            // the material also sets cull_mode None, so this is belt+braces.
            indices.extend([a, d, b, b, d, e]);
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

/// Build the additive sun disc: a triangle-list disc of concentric
/// rings lying in the plane perpendicular to `sun_dir`, centred at
/// `sun_dir.normalize_or_zero() * radius` metres from the origin and
/// facing the arena centre (normals point back down the sun ray).
/// Vertex colours are linear HDR RGBA: white-hot core, warm-gold
/// shoulders, alpha 0.0 at the rim (see the disc ring table below).
///
/// `radius` is the distance from the origin to the disc centre, not the
/// disc's own size: [`SUN_DISC_RADIUS_M`] sets the angular size. A
/// zero/non-finite `sun_dir` falls back to `Vec3::Y`; a non-positive or
/// non-finite `radius` yields an empty-but-valid mesh, so degenerate
/// inputs can never put NaNs in the vertex buffers. Callers translate
/// the entity to the dome centre; the positions already encode the
/// direction and distance.
pub fn build_sun_disc_mesh(radius: f32, sun_dir: Vec3) -> Mesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    if radius.is_finite() && radius > 0.0 {
        // Production passes render::SUN_POSITION.normalize_or_zero();
        // the fallback only guards tests and future call sites.
        let dir = if sun_dir.is_finite() && sun_dir.length_squared() > 0.0 {
            sun_dir.normalize()
        } else {
            Vec3::Y
        };
        let centre = dir * radius;
        let normal = -dir;
        // Orthonormal basis in the disc plane. Switching the helper axis
        // keeps the cross product far from zero for every direction.
        let helper = if dir.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        let u = dir.cross(helper).normalize();
        let v = dir.cross(u);

        let segments = SUN_DISC_SEGMENTS;
        positions.push(centre.to_array());
        normals.push(normal.to_array());
        colors.push(SUN_DISC_CORE_RGBA);
        for &(frac, colour) in &SUN_DISC_RINGS {
            let ring_radius = SUN_DISC_RADIUS_M * frac;
            for i in 0..segments {
                let angle = std::f32::consts::TAU * (i as f32) / (segments as f32);
                let (sin_a, cos_a) = angle.sin_cos();
                let p = centre + (u * cos_a + v * sin_a) * ring_radius;
                positions.push(p.to_array());
                normals.push(normal.to_array());
                colors.push(colour);
            }
        }

        let ring_start = |ring: usize| 1 + ring * segments;
        // Core fan, wound so the front face points back at the arena
        // centre (the material also sets cull_mode None, belt+braces).
        for i in 0..segments {
            let a = ring_start(0) + i;
            let b = ring_start(0) + (i + 1) % segments;
            indices.extend([0, b as u32, a as u32]);
        }
        for ring in 0..SUN_DISC_RINGS.len() - 1 {
            let inner = ring_start(ring);
            let outer = ring_start(ring + 1);
            for i in 0..segments {
                let next = (i + 1) % segments;
                let a = (inner + i) as u32;
                let b = (inner + next) as u32;
                let c = (outer + i) as u32;
                let d = (outer + next) as u32;
                indices.extend([a, b, c, b, d, c]);
            }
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

/// Spawn the dome on the first frame a Camera3d carries a
/// `DistanceFog` (render.rs inserts it in its first Update), so the
/// baked horizon colour is read from the fog source of truth rather
/// than duplicated here. No-ops cheaply after spawning.
fn spawn_sky_when_fog_ready(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    fog_cameras: Query<&DistanceFog, With<Camera3d>>,
    grid: Option<Res<crate::render::WorldGrid>>,
    mut spawned: Local<bool>,
) {
    if *spawned {
        return;
    }
    let Some(fog) = fog_cameras.iter().next() else {
        return;
    };
    let fog_lin = fog.color.to_linear();
    let horizon = [fog_lin.red, fog_lin.green, fog_lin.blue];
    // Sun apparent direction from render.rs's SUN_POSITION anchor (X1
    // #16 sets the DirectionalLight transform from it every preset
    // application, so the glow can never drift from the cast shadows).
    let sun_dir = crate::render::SUN_POSITION.normalize_or_zero();

    let material = materials.add(StandardMaterial {
        // Vertex colours carry the gradient; this neutral base colour is
        // gently tinted every frame by `breathe_sky_dome`.
        base_color: Color::WHITE,
        unlit: true,
        fog_enabled: false, // load-bearing, see module docs
        cull_mode: None,    // rendered from inside
        ..default()
    });
    let mesh = build_sky_dome_mesh(DOME_RADIUS_M, sun_dir, horizon);
    // Centre on the active grid (64 m maps: ARENA_CENTER; large400:
    // (200,200) — a dome centred at (32,32) would leave the 400 m
    // map's playable centre outside the sky).
    let centre = grid
        .as_deref()
        .map(|g| {
            Vec3::new(
                g.0.dims.x as f32 * shared::VOXEL_SIZE * 0.5,
                0.0,
                g.0.dims.z as f32 * shared::VOXEL_SIZE * 0.5,
            )
        })
        .unwrap_or(crate::render::ARENA_CENTER);
    commands.spawn((
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(material),
        Transform::from_translation(Vec3::new(centre.x, 2.0, centre.z)),
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
        SkyDome,
        Name::new("SkyDome"),
    ));
    // Crisp sun disc + warm halo on top of the dome's baked glow. The
    // mesh positions already encode sun_dir * distance, so the entity
    // only needs the dome's translation; the additive alpha-0 rim melts
    // the disc into the baked halo (see module docs).
    let sun_distance = DOME_RADIUS_M * SUN_DISC_DISTANCE_FACTOR;
    let sun_material = materials.add(StandardMaterial {
        base_color: Color::linear_rgba(1.0, 1.0, 1.0, 1.0), // neutral rest; pulse_sun_disc warms at crest, vertex colours carry core/halo
        unlit: true,
        fog_enabled: false, // same dome distance, same reason
        alpha_mode: AlphaMode::Add,
        cull_mode: None, // visible from every camera in the arena
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(build_sun_disc_mesh(sun_distance, sun_dir))),
        MeshMaterial3d(sun_material),
        Transform::from_translation(Vec3::new(centre.x, 2.0, centre.z)),
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
        SunDisc,
        Name::new("SunDisc"),
    ));
    // Voxel clouds alongside the dome (one merged mesh, render-only).
    let cloud_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        fog_enabled: false,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(build_cloud_mesh())),
        MeshMaterial3d(cloud_material),
        Transform::from_translation(Vec3::new(centre.x, 2.0, centre.z)),
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
        CloudLayer,
        Name::new("VoxelClouds"),
    ));
    // High wispy layer: same centre, blended vertex alpha so the thin
    // wide boxes read as translucent haze above the solid low clouds.
    let high_cloud_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        fog_enabled: false,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(build_high_cloud_mesh())),
        MeshMaterial3d(high_cloud_material),
        Transform::from_translation(Vec3::new(centre.x, 2.0, centre.z)),
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
        CloudLayerHigh,
        Name::new("VoxelCloudsHigh"),
    ));
    *spawned = true;
    info!(
        "sky spawned: dome radius={:.0}m horizon=fog({:.2},{:.2},{:.2} lin) sun_dir=({:.2},{:.2},{:.2}) sun_disc={:.1}m radius at {:.1}m clouds=low({:.2}m/s)+high({:.2}m/s, blend)",
        DOME_RADIUS_M,
        horizon[0],
        horizon[1],
        horizon[2],
        sun_dir.x,
        sun_dir.y,
        sun_dir.z,
        SUN_DISC_RADIUS_M,
        sun_distance,
        LOW_CLOUD_DRIFT_MPS,
        HIGH_CLOUD_DRIFT_MPS
    );
}

/// Marker for the drifting low (solid) cloud layer mesh.
#[derive(Component)]
pub struct CloudLayer;

/// Marker for the drifting high (translucent, wispy) cloud layer mesh.
#[derive(Component)]
pub struct CloudLayerHigh;

/// Marker on the single additive sun-disc entity (pulsed gently by
/// [`pulse_sun_disc`]).
#[derive(Component)]
pub struct SunDisc;

/// Marker for the gradient sky-dome mesh (gently tinted by
/// [`breathe_sky_dome`]).
#[derive(Component)]
pub struct SkyDome;

/// Uniform scale for the sun-disc entity at time `t` (seconds):
/// `1.0 + SUN_PULSE_AMP * sin(t * SUN_PULSE_RATE)`, bounded
/// `0.985..=1.015`. Non-finite `t` returns 1.0 (resting scale).
#[allow(dead_code)] // legacy raw slow-pulse curve kept for compatibility and tests; runtime uses sun_pulse_scale_eased
pub fn sun_pulse_scale(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + SUN_PULSE_AMP * (t * SUN_PULSE_RATE).sin()
}

/// Linear RGB tint multiplier for the sun-disc material at time `t`
/// (seconds): `s = 0.5 + 0.5 * sin(t * SUN_PULSE_RATE)` interpolates each
/// channel from [`SUN_TINT_NEUTRAL_RGB`] (s = 0, trough) to
/// [`SUN_TINT_WARM_RGB`] (s = 1, crest), in sync with [`sun_pulse_scale`]'s
/// phase. Non-finite `t` returns the neutral tint. Always finite, with
/// components bounded between neutral and warm and `r >= g >= b`. Pure.
#[allow(dead_code)] // legacy raw slow-pulse tint kept for compatibility and tests; runtime uses sun_pulse_tint_eased
pub fn sun_pulse_tint(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return SUN_TINT_NEUTRAL_RGB;
    }
    let s = 0.5 + 0.5 * (t * SUN_PULSE_RATE).sin();
    [
        SUN_TINT_NEUTRAL_RGB[0] + (SUN_TINT_WARM_RGB[0] - SUN_TINT_NEUTRAL_RGB[0]) * s,
        SUN_TINT_NEUTRAL_RGB[1] + (SUN_TINT_WARM_RGB[1] - SUN_TINT_NEUTRAL_RGB[1]) * s,
        SUN_TINT_NEUTRAL_RGB[2] + (SUN_TINT_WARM_RGB[2] - SUN_TINT_NEUTRAL_RGB[2]) * s,
    ]
}

/// Quick secondary sun glare flicker multiplier at time `t` seconds:
/// non-finite `t` returns 1.0 (no flicker); otherwise `1.0 +
/// SUN_GLARE_FLICKER_AMP * sin(t * SUN_GLARE_FLICKER_RAD_PER_S)`. Bounded
/// `[1.0 - SUN_GLARE_FLICKER_AMP, 1.0 + SUN_GLARE_FLICKER_AMP]`
/// (0.965..=1.035), positive, periodic with period
/// `TAU / SUN_GLARE_FLICKER_RAD_PER_S`, finite and deterministic. Pure.
pub fn sun_glare_flicker(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + SUN_GLARE_FLICKER_AMP * (t * SUN_GLARE_FLICKER_RAD_PER_S).sin()
}

/// Eased breathing weight in `0..=1` for the slow sun-disc pulse at time
/// `t` seconds. Non-finite `t` returns the neutral midpoint `0.5` (so the
/// eased scale parity is 1.0 and the eased tint parity is the neutral/warm
/// midpoint, consistent with the clamped raw weight). Otherwise the raw
/// weight `w = 0.5 + 0.5 * sin(t * SUN_PULSE_RATE)` (clamped to `0..=1`
/// defensively) is mapped through the cubic smoothstep
/// `e = w * w * (3.0 - 2.0 * w)`. That easing has zero slope at the crest
/// (`w = 1` -> `e = 1`) and trough (`w = 0` -> `e = 0`), is symmetric with
/// `e(0.5) = 0.5`, and equals the raw weight at crest, trough and both zero
/// crossings, softening the shoulders of the breath. The legacy raw weight
/// and sine helpers ([`sun_pulse_scale`], [`sun_pulse_tint`]) stay
/// unchanged; this is the new runtime easing used by
/// [`sun_pulse_scale_eased`] and [`sun_pulse_tint_eased`]. Bounded
/// `0..=1`, always finite and deterministic. Pure.
pub fn sun_breath_weight_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.5;
    }
    let w = (0.5 + 0.5 * (t * SUN_PULSE_RATE).sin()).clamp(0.0, 1.0);
    w * w * (3.0 - 2.0 * w)
}

/// Eased uniform scale for the sun-disc entity at time `t` seconds:
/// non-finite `t` returns exactly 1.0 (resting scale); otherwise `1.0 +
/// SUN_PULSE_AMP * (2.0 * sun_breath_weight_eased(t) - 1.0)`. Because the
/// cubic-smoothstep easing has zero slope at crest and trough and equals the
/// raw weight there and at the zero crossings, this equals the unchanged
/// legacy [`sun_pulse_scale`]`(t)` at those points while easing the
/// shoulders for a softer breath. Bounded `0.985..=1.015`, always finite and
/// deterministic. Pure.
pub fn sun_pulse_scale_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + SUN_PULSE_AMP * (2.0 * sun_breath_weight_eased(t) - 1.0)
}

/// Eased linear RGB tint multiplier for the sun-disc material at time `t`
/// seconds: non-finite `t` returns [`SUN_TINT_NEUTRAL_RGB`] exactly;
/// otherwise `s = sun_breath_weight_eased(t)` interpolates each channel from
/// [`SUN_TINT_NEUTRAL_RGB`] (`s = 0`, trough) to [`SUN_TINT_WARM_RGB`]
/// (`s = 1`, crest), matching [`sun_pulse_tint`]'s neutral-to-warm lerp but
/// on the smoothed-breath weight. Always finite, each channel bounded
/// between neutral and warm, `r >= g >= b`, deterministic. Pure.
pub fn sun_pulse_tint_eased(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return SUN_TINT_NEUTRAL_RGB;
    }
    let s = sun_breath_weight_eased(t);
    [
        SUN_TINT_NEUTRAL_RGB[0] + (SUN_TINT_WARM_RGB[0] - SUN_TINT_NEUTRAL_RGB[0]) * s,
        SUN_TINT_NEUTRAL_RGB[1] + (SUN_TINT_WARM_RGB[1] - SUN_TINT_NEUTRAL_RGB[1]) * s,
        SUN_TINT_NEUTRAL_RGB[2] + (SUN_TINT_WARM_RGB[2] - SUN_TINT_NEUTRAL_RGB[2]) * s,
    ]
}

/// Final sun-disc uniform scale at time `t` seconds: the unchanged
/// [`sun_pulse_scale`]`(t)` multiplied by [`sun_glare_flicker`]`(t)` so the
/// slow breathing pulse carries the quick glare glint. Non-finite `t`
/// returns exactly 1.0 (resting scale, same as the base helper); otherwise
/// always finite positive and bounded in `[(1.0 - SUN_PULSE_AMP) * (1.0 -
/// SUN_GLARE_FLICKER_AMP), (1.0 + SUN_PULSE_AMP) * (1.0 +
/// SUN_GLARE_FLICKER_AMP)]` (about 0.9505..=1.0505). Pure.
#[allow(dead_code)] // legacy raw composed scale kept for compatibility and tests; runtime uses sun_pulse_scale_at_eased
pub fn sun_pulse_scale_at(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    sun_pulse_scale(t) * sun_glare_flicker(t)
}

/// Final linear RGB sun-disc material tint at time `t` seconds: each channel
/// of the unchanged [`sun_pulse_tint`]`(t)` multiplied by
/// [`sun_glare_flicker`]`(t)` so the warming pulse also glints brighter and
/// dimmer at the fast flicker rate. Non-finite `t` returns
/// [`SUN_TINT_NEUTRAL_RGB`] exactly (same fallback as the base helper);
/// otherwise always finite and positive, each channel bounded between
/// `min(neutral, warm) * (1.0 - AMP)` and `max(neutral, warm) * (1.0 + AMP)`
/// (roughly 0.830..=1.097). Pure.
#[allow(dead_code)] // legacy raw composed tint kept for compatibility and tests; runtime uses eased warm tint
pub fn sun_pulse_tint_at(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return SUN_TINT_NEUTRAL_RGB;
    }
    let base = sun_pulse_tint(t);
    let f = sun_glare_flicker(t);
    [base[0] * f, base[1] * f, base[2] * f]
}

/// Final linear RGB sun-disc material tint at time `t` seconds with a
/// chromatic warm shift at the fast glare-flicker crest: starts from the
/// unchanged [`sun_pulse_tint_at`]`(t)` (which layers the slow warm pulse
/// and uniform flicker brightness) and adds a warm boost
/// `k = SUN_GLARE_WARM_AMP * s` with `s = 0.5 + 0.5 * sin(t *
/// SUN_GLARE_FLICKER_RAD_PER_S)` (0 at flicker trough, 1 at crest), giving
/// red `+k`, green `+k * 0.5` and blue `+k * 0.15` - so the sun disc flares
/// warmer as its glint peaks. Non-finite `t` returns the exact
/// [`sun_pulse_tint_at`]`(t)` fallback (`SUN_TINT_NEUTRAL_RGB`, no warm
/// boost). Otherwise always finite and positive: each channel is bounded
/// between [`sun_pulse_tint_at`]`(t)` and that base plus
/// `SUN_GLARE_WARM_AMP * [1.0, 0.5, 0.15]` (roughly up to 1.228 red, 1.157
/// green, 1.115 blue at crest). The additive warm shift is periodic with
/// period `TAU / SUN_GLARE_FLICKER_RAD_PER_S` (the full tint also carries
/// the slower base pulse), deterministic. Pure.
#[allow(dead_code)] // legacy raw warm glare tint kept for compatibility and tests; runtime uses sun_glare_warm_tint_at_eased
pub fn sun_glare_warm_tint_at(t: f32) -> [f32; 3] {
    let base = sun_pulse_tint_at(t);
    if !t.is_finite() {
        return base;
    }
    let s = 0.5 + 0.5 * (t * SUN_GLARE_FLICKER_RAD_PER_S).sin();
    let k = SUN_GLARE_WARM_AMP * s;
    [base[0] + k, base[1] + k * 0.5, base[2] + k * 0.15]
}

/// Final sun-disc uniform scale at time `t` seconds for the eased runtime
/// path: non-finite `t` returns exactly 1.0; otherwise
/// [`sun_pulse_scale_eased`]`(t)` (the cubic-smoothstep-eased slow breath)
/// multiplied by [`sun_glare_flicker`]`(t)` (the same quick glare glint as
/// the legacy [`sun_pulse_scale_at`], which stays unchanged for
/// compatibility and tests). Always finite positive and bounded in
/// `[(1.0 - SUN_PULSE_AMP) * (1.0 - SUN_GLARE_FLICKER_AMP), (1.0 +
/// SUN_PULSE_AMP) * (1.0 + SUN_GLARE_FLICKER_AMP)]` (about
/// 0.9505..=1.0505). Pure.
pub fn sun_pulse_scale_at_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    sun_pulse_scale_eased(t) * sun_glare_flicker(t)
}

/// Final linear RGB sun-disc material tint at time `t` seconds for the eased
/// runtime path: mirrors [`sun_glare_warm_tint_at`] but starts from the
/// eased slow pulse tint [`sun_pulse_tint_eased`]`(t)` multiplied by
/// [`sun_glare_flicker`]`(t)` (the same uniform flicker brightness), then
/// adds the same additive warm boost `k = SUN_GLARE_WARM_AMP * s` with
/// `s = 0.5 + 0.5 * sin(t * SUN_GLARE_FLICKER_RAD_PER_S)` (0 at flicker
/// trough, 1 at crest), giving red `+k`, green `+k * 0.5` and blue
/// `+k * 0.15`. Non-finite `t` returns exactly [`SUN_TINT_NEUTRAL_RGB`]
/// (mirroring the legacy fallback). This is what [`pulse_sun_disc`] now
/// uses; the legacy [`sun_glare_warm_tint_at`] remains unchanged for
/// compatibility and tests. Otherwise always finite and positive,
/// deterministic. Pure.
pub fn sun_glare_warm_tint_at_eased(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return SUN_TINT_NEUTRAL_RGB;
    }
    let base = sun_pulse_tint_eased(t);
    let f = sun_glare_flicker(t);
    let s = 0.5 + 0.5 * (t * SUN_GLARE_FLICKER_RAD_PER_S).sin();
    let k = SUN_GLARE_WARM_AMP * s;
    [
        base[0] * f + k,
        base[1] * f + k * 0.5,
        base[2] * f + k * 0.15,
    ]
}

/// Raw sine breath weight for a slow sky breath at time `t` seconds and
/// angular `rate` radians/second, mapped through cubic smoothstep:
/// `w = 0.5 + 0.5 * sin(t * rate)` (clamped to 0..=1 defensively) and
/// `e = w * w * (3.0 - 2.0 * w)`. Zero slope at crest (`w = 1`) and trough
/// (`w = 0`), symmetric `e(0.5) = 0.5`, equal to `w` at crest, trough and
/// the sine zero crossings, with faster shoulders than the raw weight.
/// Callers guard non-finite `t`.
fn smoothstep_breath_weight(t: f32, rate: f32) -> f32 {
    let w = (0.5 + 0.5 * (t * rate).sin()).clamp(0.0, 1.0);
    w * w * (3.0 - 2.0 * w)
}

/// Base-alpha multiplier for the high wispy cloud layer at time `t`
/// (seconds): `s = 0.5 + 0.5 * sin(t * HIGH_CLOUD_BREATH_RAD_PER_S)`,
/// returned as `HIGH_CLOUD_BREATH_MIN_ALPHA + (1.0 - MIN) * s` (bounded
/// 0.72..=1.0). Non-finite `t` returns 1.0 (resting full opacity). Pure.
/// Legacy raw helper kept unchanged for compatibility and tests; runtime
/// uses [`high_cloud_alpha_eased`].
#[allow(dead_code)] // legacy raw sky breath helper kept for compatibility and tests
pub fn high_cloud_alpha(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let s = 0.5 + 0.5 * (t * HIGH_CLOUD_BREATH_RAD_PER_S).sin();
    HIGH_CLOUD_BREATH_MIN_ALPHA + (1.0 - HIGH_CLOUD_BREATH_MIN_ALPHA) * s
}

/// Eased base-alpha multiplier for the high wispy cloud layer at time `t`
/// seconds for the runtime path: non-finite `t` returns 1.0 (resting full
/// opacity); otherwise the raw sine weight `w = 0.5 + 0.5 * sin(t *
/// HIGH_CLOUD_BREATH_RAD_PER_S)` is clamped to 0..=1 and mapped through
/// cubic smoothstep `e = w * w * (3.0 - 2.0 * w)`, returning
/// `HIGH_CLOUD_BREATH_MIN_ALPHA + (1.0 - MIN) * e` (bounded 0.72..=1.0).
/// Zero slope at crest and trough, faster shoulders, and equal to the raw
/// weight at crest, trough and zero crossings, so it matches the unchanged
/// legacy [`high_cloud_alpha`] at those points while softening the breath.
/// Always finite and deterministic. Pure.
pub fn high_cloud_alpha_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let e = smoothstep_breath_weight(t, HIGH_CLOUD_BREATH_RAD_PER_S);
    HIGH_CLOUD_BREATH_MIN_ALPHA + (1.0 - HIGH_CLOUD_BREATH_MIN_ALPHA) * e
}

/// Linear RGB tint multiplier for the high wispy cloud layer at time `t`
/// (seconds): `s = 0.5 + 0.5 * sin(t * HIGH_CLOUD_BREATH_RAD_PER_S)`
/// interpolates each channel from [`HIGH_CLOUD_TINT_NEUTRAL_RGB`] (s = 0,
/// trough) to [`HIGH_CLOUD_TINT_WARM_RGB`] (s = 1, crest), in sync with
/// [`high_cloud_alpha`]'s breath. Non-finite `t` returns the neutral tint.
/// Always finite, bounded between neutral and warm per channel, and
/// `r >= g >= b`. Pure. Legacy raw helper kept unchanged for compatibility
/// and tests; runtime uses [`high_cloud_tint_eased`].
#[allow(dead_code)] // legacy raw sky breath helper kept for compatibility and tests
pub fn high_cloud_tint(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return HIGH_CLOUD_TINT_NEUTRAL_RGB;
    }
    let s = 0.5 + 0.5 * (t * HIGH_CLOUD_BREATH_RAD_PER_S).sin();
    [
        HIGH_CLOUD_TINT_NEUTRAL_RGB[0]
            + (HIGH_CLOUD_TINT_WARM_RGB[0] - HIGH_CLOUD_TINT_NEUTRAL_RGB[0]) * s,
        HIGH_CLOUD_TINT_NEUTRAL_RGB[1]
            + (HIGH_CLOUD_TINT_WARM_RGB[1] - HIGH_CLOUD_TINT_NEUTRAL_RGB[1]) * s,
        HIGH_CLOUD_TINT_NEUTRAL_RGB[2]
            + (HIGH_CLOUD_TINT_WARM_RGB[2] - HIGH_CLOUD_TINT_NEUTRAL_RGB[2]) * s,
    ]
}

/// Eased linear RGB tint multiplier for the high wispy cloud layer at time
/// `t` seconds for the runtime path: non-finite `t` returns
/// [`HIGH_CLOUD_TINT_NEUTRAL_RGB`]; otherwise `e` is the cubic-smoothstep
/// eased breath weight (same phase as [`high_cloud_alpha_eased`]) and
/// interpolates each channel from neutral (e = 0, trough) to warm (e = 1,
/// crest). Zero slope at crest and trough, faster shoulders, and matches
/// the unchanged legacy [`high_cloud_tint`] at crest, trough and zero
/// crossings while softening the breath. Always finite, bounded between
/// neutral and warm per channel, `r >= g >= b`, deterministic. Pure.
pub fn high_cloud_tint_eased(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return HIGH_CLOUD_TINT_NEUTRAL_RGB;
    }
    let e = smoothstep_breath_weight(t, HIGH_CLOUD_BREATH_RAD_PER_S);
    [
        HIGH_CLOUD_TINT_NEUTRAL_RGB[0]
            + (HIGH_CLOUD_TINT_WARM_RGB[0] - HIGH_CLOUD_TINT_NEUTRAL_RGB[0]) * e,
        HIGH_CLOUD_TINT_NEUTRAL_RGB[1]
            + (HIGH_CLOUD_TINT_WARM_RGB[1] - HIGH_CLOUD_TINT_NEUTRAL_RGB[1]) * e,
        HIGH_CLOUD_TINT_NEUTRAL_RGB[2]
            + (HIGH_CLOUD_TINT_WARM_RGB[2] - HIGH_CLOUD_TINT_NEUTRAL_RGB[2]) * e,
    ]
}

/// Linear RGB tint multiplier for the solid low cloud layer at time `t`
/// (seconds): `s = 0.5 + 0.5 * sin(t * LOW_CLOUD_TINT_RAD_PER_S)`
/// interpolates each channel from [`LOW_CLOUD_TINT_NEUTRAL_RGB`] (s = 0,
/// trough) to [`LOW_CLOUD_TINT_WARM_RGB`] (s = 1, crest). Non-finite `t`
/// returns the neutral tint. Always finite, with components bounded
/// between neutral and warm and `r >= g >= b`. Pure. Legacy raw helper
/// kept unchanged for compatibility and tests; runtime uses
/// [`low_cloud_tint_eased`].
#[allow(dead_code)] // legacy raw sky breath helper kept for compatibility and tests
pub fn low_cloud_tint(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return LOW_CLOUD_TINT_NEUTRAL_RGB;
    }
    let s = 0.5 + 0.5 * (t * LOW_CLOUD_TINT_RAD_PER_S).sin();
    [
        LOW_CLOUD_TINT_NEUTRAL_RGB[0]
            + (LOW_CLOUD_TINT_WARM_RGB[0] - LOW_CLOUD_TINT_NEUTRAL_RGB[0]) * s,
        LOW_CLOUD_TINT_NEUTRAL_RGB[1]
            + (LOW_CLOUD_TINT_WARM_RGB[1] - LOW_CLOUD_TINT_NEUTRAL_RGB[1]) * s,
        LOW_CLOUD_TINT_NEUTRAL_RGB[2]
            + (LOW_CLOUD_TINT_WARM_RGB[2] - LOW_CLOUD_TINT_NEUTRAL_RGB[2]) * s,
    ]
}

/// Eased linear RGB tint multiplier for the solid low cloud layer at time
/// `t` seconds for the runtime path: non-finite `t` returns
/// [`LOW_CLOUD_TINT_NEUTRAL_RGB`]; otherwise `e` is the cubic-smoothstep
/// eased breath weight from `sin(t * LOW_CLOUD_TINT_RAD_PER_S)` (same
/// phase as [`low_cloud_alpha_eased`]) and interpolates each channel from
/// neutral (e = 0, trough) to warm (e = 1, crest). Zero slope at crest and
/// trough, faster shoulders, and matches the unchanged legacy
/// [`low_cloud_tint`] at crest, trough and zero crossings while softening
/// the breath. Always finite, bounded between neutral and warm per
/// channel, `r >= g >= b`, deterministic. Pure.
pub fn low_cloud_tint_eased(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return LOW_CLOUD_TINT_NEUTRAL_RGB;
    }
    let e = smoothstep_breath_weight(t, LOW_CLOUD_TINT_RAD_PER_S);
    [
        LOW_CLOUD_TINT_NEUTRAL_RGB[0]
            + (LOW_CLOUD_TINT_WARM_RGB[0] - LOW_CLOUD_TINT_NEUTRAL_RGB[0]) * e,
        LOW_CLOUD_TINT_NEUTRAL_RGB[1]
            + (LOW_CLOUD_TINT_WARM_RGB[1] - LOW_CLOUD_TINT_NEUTRAL_RGB[1]) * e,
        LOW_CLOUD_TINT_NEUTRAL_RGB[2]
            + (LOW_CLOUD_TINT_WARM_RGB[2] - LOW_CLOUD_TINT_NEUTRAL_RGB[2]) * e,
    ]
}

/// Base-alpha multiplier for the low cloud layer at time `t` (seconds):
/// non-finite `t` returns 1.0 (resting full opacity); otherwise `s = 0.5 +
/// 0.5 * sin(t * LOW_CLOUD_TINT_RAD_PER_S)` (same phase as
/// [`low_cloud_tint`], 0 at the trough, 1 at the crest) and returns
/// `LOW_CLOUD_BREATH_MIN_ALPHA + (1.0 - LOW_CLOUD_BREATH_MIN_ALPHA) * s`,
/// i.e. 0.90 at the cool neutral trough rising to 1.0 at the warm crest.
/// Always finite and positive, bounded `[LOW_CLOUD_BREATH_MIN_ALPHA, 1.0]`
/// (0.90..=1.0), periodic with `TAU / LOW_CLOUD_TINT_RAD_PER_S` (~13.96 s),
/// deterministic. Pure. Legacy raw helper kept unchanged for compatibility
/// and tests; runtime uses [`low_cloud_alpha_eased`].
#[allow(dead_code)] // legacy raw sky breath helper kept for compatibility and tests
pub fn low_cloud_alpha(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let s = 0.5 + 0.5 * (t * LOW_CLOUD_TINT_RAD_PER_S).sin();
    LOW_CLOUD_BREATH_MIN_ALPHA + (1.0 - LOW_CLOUD_BREATH_MIN_ALPHA) * s
}

/// Eased base-alpha multiplier for the low cloud layer at time `t` seconds
/// for the runtime path: non-finite `t` returns 1.0 (resting full opacity);
/// otherwise the raw sine weight `w = 0.5 + 0.5 * sin(t *
/// LOW_CLOUD_TINT_RAD_PER_S)` is clamped to 0..=1 and mapped through cubic
/// smoothstep `e = w * w * (3.0 - 2.0 * w)`, returning
/// `LOW_CLOUD_BREATH_MIN_ALPHA + (1.0 - MIN) * e` (bounded 0.90..=1.0 in
/// the same phase as [`low_cloud_tint_eased`]). Zero slope at crest and
/// trough, faster shoulders, and matches the unchanged legacy
/// [`low_cloud_alpha`] at crest, trough and zero crossings while softening
/// the breath. Always finite, positive and deterministic. Pure.
pub fn low_cloud_alpha_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let e = smoothstep_breath_weight(t, LOW_CLOUD_TINT_RAD_PER_S);
    LOW_CLOUD_BREATH_MIN_ALPHA + (1.0 - LOW_CLOUD_BREATH_MIN_ALPHA) * e
}

/// Eastward drift speed of the low cloud layer in m/s.
pub const LOW_CLOUD_DRIFT_MPS: f32 = 0.4;
/// Eastward drift speed of the high wispy layer in m/s; faster than
/// the low layer so the two layers slide past each other.
pub const HIGH_CLOUD_DRIFT_MPS: f32 = 0.75;
/// Amplitude (m) of the sinusoidal wind gust added to the low cloud
/// layer's drift: with [`LOW_CLOUD_GUST_RAD_PER_S`] (0.25 rad/s) the
/// instantaneous drift speed varies between 0.2 and 0.6 m/s around the
/// 0.4 m/s base, staying positive so the layer never stalls or reverses.
pub const LOW_CLOUD_GUST_AMP_M: f32 = 0.8;
/// Angular rate (rad/s) of the low cloud layer's wind gust.
pub const LOW_CLOUD_GUST_RAD_PER_S: f32 = 0.25;
/// Amplitude (m) of the sinusoidal wind gust added to the high cloud
/// layer's drift: with [`HIGH_CLOUD_GUST_RAD_PER_S`] (0.3 rad/s) the
/// instantaneous drift speed varies between 0.39 and 1.11 m/s around
/// the 0.75 m/s base, staying positive so the layer never stalls.
pub const HIGH_CLOUD_GUST_AMP_M: f32 = 1.2;
/// Angular rate (rad/s) of the high cloud layer's wind gust.
pub const HIGH_CLOUD_GUST_RAD_PER_S: f32 = 0.3;
/// Vertical float amplitude (metres) of the low cloud layer: the low clouds
/// drift and gust horizontally while gently floating up and down by this many
/// metres around their resting height (y = 2.0) at
/// [`LOW_CLOUD_FLOAT_RAD_PER_S`] via [`cloud_float_y`].
pub const LOW_CLOUD_FLOAT_AMP_M: f32 = 0.5;
/// Angular rate (radians per second) of the low cloud layer's vertical
/// float (~28.6 s per cycle at 0.22 rad/s).
pub const LOW_CLOUD_FLOAT_RAD_PER_S: f32 = 0.22;
/// Vertical float amplitude (metres) of the high cloud layer: the high
/// wispy clouds float gently up and down by this many metres around their
/// resting height (y = 2.0) at [`HIGH_CLOUD_FLOAT_RAD_PER_S`] via
/// [`cloud_float_y`], a little higher and slower than the low layer so the
/// layers float out of step.
pub const HIGH_CLOUD_FLOAT_AMP_M: f32 = 0.85;
/// Angular rate (radians per second) of the high cloud layer's vertical
/// float (~34.9 s per cycle at 0.18 rad/s).
pub const HIGH_CLOUD_FLOAT_RAD_PER_S: f32 = 0.18;
/// Depth-sway amplitude (metres) of the low cloud layer: the low clouds
/// also sway gently in z by this many metres around their spawn baseline
/// (`centre.z`) at [`LOW_CLOUD_SWAY_RAD_PER_S`] via [`cloud_sway_z`].
pub const LOW_CLOUD_SWAY_AMP_M: f32 = 0.35;
/// Angular rate (radians per second) of the low cloud layer's depth sway
/// (~37.0 s per cycle at 0.17 rad/s).
pub const LOW_CLOUD_SWAY_RAD_PER_S: f32 = 0.17;
/// Depth-sway amplitude (metres) of the high cloud layer: the high wispy
/// clouds sway in z by this many metres around their spawn baseline
/// (`centre.z`) at [`HIGH_CLOUD_SWAY_RAD_PER_S`] via [`cloud_sway_z`].
pub const HIGH_CLOUD_SWAY_AMP_M: f32 = 0.55;
/// Angular rate (radians per second) of the high cloud layer's depth sway
/// (~29.9 s per cycle at 0.21 rad/s).
pub const HIGH_CLOUD_SWAY_RAD_PER_S: f32 = 0.21;
/// Trough multiplier on the high wispy cloud layer's material base
/// alpha: the breath pulses between this 72% and the 100% peak
/// ([`high_cloud_alpha`]).
pub const HIGH_CLOUD_BREATH_MIN_ALPHA: f32 = 0.72;
/// Angular rate of the high wispy cloud layer's alpha breathing in
/// radians/second (one full cycle is
/// `TAU / HIGH_CLOUD_BREATH_RAD_PER_S` ~ 10.47 s).
pub const HIGH_CLOUD_BREATH_RAD_PER_S: f32 = 0.6;
/// High-cloud material RGB tint at the breath trough (s = 0): neutral
/// white, so no tint is applied to the vertex colours.
pub const HIGH_CLOUD_TINT_NEUTRAL_RGB: [f32; 3] = [1.0, 1.0, 1.0];
/// High-cloud material RGB tint at the breath crest (s = 1): a subtle
/// warm sunlit tint (`r > g > b`) that brightens and warms the layer.
pub const HIGH_CLOUD_TINT_WARM_RGB: [f32; 3] = [1.06, 1.01, 0.94];
/// Linear RGB tint multiplier for the solid low cloud layer at the
/// trough of its slow warm breath (neutral white, the original flat
/// spawn colour).
pub const LOW_CLOUD_TINT_NEUTRAL_RGB: [f32; 3] = [1.0, 1.0, 1.0];
/// Linear RGB tint multiplier for the solid low cloud layer at the
/// crest of its slow warm breath: a slightly warmer, stronger sunlit
/// tint than the high layer's ([`HIGH_CLOUD_TINT_WARM_RGB`]) so the
/// solid low clouds read as sun-warmed at sunset.
pub const LOW_CLOUD_TINT_WARM_RGB: [f32; 3] = [1.05, 0.99, 0.90];
/// Angular rate (radians per second) of the low cloud layer's warm tint
/// breath: one full neutral -> warm -> neutral cycle takes
/// `TAU / LOW_CLOUD_TINT_RAD_PER_S` (~13.96 s at 0.45 rad/s), slower
/// than the high layer's 0.6 rad/s breath so the two layers drift out
/// of phase.
pub const LOW_CLOUD_TINT_RAD_PER_S: f32 = 0.45;
/// Trough multiplier on the low cloud layer's material base alpha: the
/// gentle breath pulses between this 90% at the neutral/cool tint trough and
/// the 100% peak at the warm tint crest via [`low_cloud_alpha`], in sync
/// with [`low_cloud_tint`]'s 0.45 rad/s cycle, so the solid low clouds thin
/// slightly when neutral and thicken as they warm.
pub const LOW_CLOUD_BREATH_MIN_ALPHA: f32 = 0.90;
/// Angular rate (radians per second) of the sky dome's subtle breathing
/// tint: one full cool -> warm -> cool cycle takes
/// `TAU / SKY_DOME_BREATH_RAD_PER_S` (~27.3 s at 0.23 rad/s),
/// incommensurate with the cloud float/sway/tint rates so the dome
/// breathes independently.
pub const SKY_DOME_BREATH_RAD_PER_S: f32 = 0.23;
/// Linear-HDR RGB multiplier on the sky-dome material at the breath
/// trough (s = 0): slightly dimmer and cooler than neutral white, with
/// the blue channel fixed at 1.0 ([`sky_dome_tint`]). Its midpoint with
/// [`SKY_DOME_TINT_WARM_RGB`] is exactly `[1.0, 1.0, 1.0]`.
pub const SKY_DOME_TINT_COOL_RGB: [f32; 3] = [0.985, 0.992, 1.0];
/// Linear-HDR RGB multiplier on the sky-dome material at the breath
/// crest (s = 1): slightly brighter and warmer than neutral white, with
/// the blue channel fixed at 1.0 ([`sky_dome_tint`]). Its midpoint with
/// [`SKY_DOME_TINT_COOL_RGB`] is exactly `[1.0, 1.0, 1.0]`, matching
/// the static `Color::WHITE` dome material base colour.
pub const SKY_DOME_TINT_WARM_RGB: [f32; 3] = [1.015, 1.008, 1.0];
/// Width of the drift wrap band around the arena centre in metres
/// (the offset wraps into -160..160 m).
pub const CLOUD_DRIFT_WRAP_SPAN_M: f32 = 320.0;

/// Deterministic tiny PRNG for cloud placement (fixed seed: same sky
/// every launch, zero asset/crate cost).
struct Lcg(u64);
impl Lcg {
    fn next_f32(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / (1u64 << 24) as f32
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

/// Vertex-buffer accumulator for the merged cloud mesh.
struct CloudBuffers<'a> {
    positions: &'a mut Vec<[f32; 3]>,
    normals: &'a mut Vec<[f32; 3]>,
    colors: &'a mut Vec<[f32; 4]>,
    indices: &'a mut Vec<u32>,
}

/// Linear RGBA lerp (alpha included).
fn mix4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

/// Per-face colours for a cloud box: bright top, shaded bottom, and
/// vertical faces lerped from cool shade (away from the sun) to warm
/// sunlight (facing the sun). `side` is the neutral fallback used when
/// the sun direction or the face normal is degenerate.
#[derive(Clone, Copy)]
struct CloudPalette {
    top: [f32; 4],
    side: [f32; 4],
    side_sun: [f32; 4],
    side_shade: [f32; 4],
    bottom: [f32; 4],
}

/// Colour of a cloud face with outward `normal` under `sun_dir`.
/// Tops and bottoms are fixed (always the brightest / darkest, whatever
/// the sun does). Vertical faces lerp from `palette.side_shade` to
/// `palette.side_sun` by the clamped dot of the face normal with the
/// sun direction: sun-facing sides get a warm-bright tint, sides facing
/// away get the cool shade. A zero, NaN or infinite `sun_dir` (or
/// normal) falls back to `palette.side`, so degenerate inputs can never
/// leak NaNs into the mesh.
fn cloud_face_color(normal: Vec3, sun_dir: Vec3, palette: &CloudPalette) -> [f32; 4] {
    let n = normal.normalize_or_zero();
    if !n.is_finite() || n.length_squared() == 0.0 {
        return palette.side;
    }
    if n.y > 0.5 {
        return palette.top;
    }
    if n.y < -0.5 {
        return palette.bottom;
    }
    let s = sun_dir.normalize_or_zero();
    if !s.is_finite() || s.length_squared() == 0.0 {
        return palette.side;
    }
    let lit = n.dot(s).clamp(0.0, 1.0);
    mix4(palette.side_shade, palette.side_sun, lit)
}

fn push_box(
    buffers: &mut CloudBuffers<'_>,
    centre: Vec3,
    half: Vec3,
    palette: CloudPalette,
    sun_dir: Vec3,
) {
    // 6 faces, outward normals/winding; colours sun-shaded per face.
    let normals = [
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Z,
        Vec3::NEG_Z,
    ];
    for n in normals {
        let col = cloud_face_color(n, sun_dir, &palette);
        let base = buffers.positions.len() as u32;
        let axis = if n.x.abs() > 0.5 {
            0
        } else if n.y.abs() > 0.5 {
            1
        } else {
            2
        };
        let (u, v) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let sign = n[axis];
        let mut corner = |su: f32, sv: f32| {
            let mut p = centre;
            p[axis] += sign * half[axis];
            p[u] += su * half[u];
            p[v] += sv * half[v];
            buffers.positions.push(p.to_array());
            buffers.normals.push(n.to_array());
            buffers.colors.push(col);
        };
        corner(-1.0, -1.0);
        corner(1.0, -1.0);
        corner(1.0, 1.0);
        corner(-1.0, 1.0);
        if sign > 0.0 {
            buffers
                .indices
                .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            buffers
                .indices
                .extend([base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
}

/// Low opaque cloud palette: neutral-bright top, cool shaded bottom,
/// neutral fallback side, and the warm sunlit / cool shaded side tints.
fn low_cloud_palette() -> CloudPalette {
    CloudPalette {
        top: [1.12, 1.12, 1.15, 1.0],
        side: [0.94, 0.96, 1.0, 1.0],
        side_sun: [1.10, 1.04, 0.93, 1.0],
        side_shade: [0.82, 0.86, 0.95, 1.0],
        bottom: [0.70, 0.74, 0.82, 1.0],
    }
}

/// High wispy cloud palette: paler than the low layer and translucent
/// (vertex alpha 0.55-0.72, read as wisps via `AlphaMode::Blend`).
fn high_cloud_palette() -> CloudPalette {
    CloudPalette {
        top: [1.10, 1.10, 1.16, 0.70],
        side: [0.98, 0.99, 1.06, 0.64],
        side_sun: [1.09, 1.05, 0.96, 0.72],
        side_shade: [0.86, 0.90, 0.99, 0.58],
        bottom: [0.84, 0.87, 0.95, 0.55],
    }
}

/// Fixed LCG seed for the low cloud layer placement.
const LOW_CLOUD_SEED: u64 = 0xC10D5;
/// Different fixed LCG seed for the high layer so the two layers never
/// line up in plan view.
const HIGH_CLOUD_SEED: u64 = 0x5C10D5;

/// Merged voxel-cloud mesh: ~14 deterministic flat-bottomed box clusters
/// at 28-38 m, one draw call, unlit vertex colours (bright tops, shaded
/// bottoms, and sun-shaded vertical sides via [`cloud_face_color`] with
/// `render::SUN_POSITION` as the light direction). Render-only: no
/// collision, never shadow-cast/received.
pub fn build_cloud_mesh() -> Mesh {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let palette = low_cloud_palette();
    let sun_dir = crate::render::SUN_POSITION.normalize_or_zero();
    let mut buffers = CloudBuffers {
        positions: &mut positions,
        normals: &mut normals,
        colors: &mut colors,
        indices: &mut indices,
    };
    let mut rng = Lcg(LOW_CLOUD_SEED);
    for _ in 0..14 {
        let cx = rng.range(-130.0, 130.0);
        let cz = rng.range(-90.0, 90.0);
        let cy = rng.range(28.0, 36.0);
        let boxes = 3 + (rng.next_f32() * 4.0) as i32;
        for _ in 0..boxes {
            let centre = Vec3::new(
                cx + rng.range(-7.0, 7.0),
                cy + rng.range(-0.6, 0.6),
                cz + rng.range(-2.5, 2.5),
            );
            let half = Vec3::new(
                rng.range(3.0, 9.0),
                rng.range(0.6, 1.0),
                rng.range(1.5, 3.5),
            );
            push_box(&mut buffers, centre, half, palette, sun_dir);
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

/// Merged high wispy cloud mesh: ~10 deterministic sparse clusters of
/// wide, thin, shallow boxes at 46-58 m (2-3 boxes per cluster, half
/// extents x 5-12, y 0.4-0.7, z 1.2-2.5 m), one draw call. Vertex
/// colours are pale and translucent (alpha 0.55-0.72) and sun-shaded
/// like the low layer; the caller draws it with `AlphaMode::Blend`.
/// Render-only: no collision, never shadow-cast/received.
pub fn build_high_cloud_mesh() -> Mesh {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let palette = high_cloud_palette();
    let sun_dir = crate::render::SUN_POSITION.normalize_or_zero();
    let mut buffers = CloudBuffers {
        positions: &mut positions,
        normals: &mut normals,
        colors: &mut colors,
        indices: &mut indices,
    };
    let mut rng = Lcg(HIGH_CLOUD_SEED);
    for _ in 0..10 {
        let cx = rng.range(-140.0, 140.0);
        let cz = rng.range(-100.0, 100.0);
        let cy = rng.range(47.0, 57.0);
        let boxes = 2 + (rng.next_f32() * 2.0) as i32;
        for _ in 0..boxes {
            let centre = Vec3::new(
                cx + rng.range(-9.0, 9.0),
                cy + rng.range(-0.5, 0.5),
                cz + rng.range(-1.5, 1.5),
            );
            let half = Vec3::new(
                rng.range(5.0, 12.0),
                rng.range(0.4, 0.7),
                rng.range(1.2, 2.5),
            );
            push_box(&mut buffers, centre, half, palette, sun_dir);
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

/// Eastward drift offset (m) before wrapping at `elapsed` seconds: linear
/// drift at `base_speed_mps` plus a gentle wind gust
/// `gust_amp_m * sin(elapsed * gust_rate_rad_per_s)`. A non-finite
/// `elapsed` or any non-finite parameter returns `0.0`; negative elapsed
/// clamps to `0.0` (so the offset starts at 0 and the instantaneous speed
/// is `base_speed_mps + gust_amp_m * gust_rate_rad_per_s *
/// cos(elapsed * gust_rate_rad_per_s)`, positive whenever `gust_amp_m *
/// gust_rate_rad_per_s < base_speed_mps`). Finite and deterministic. Pure.
pub fn cloud_drift_offset(
    elapsed: f32,
    base_speed_mps: f32,
    gust_amp_m: f32,
    gust_rate_rad_per_s: f32,
) -> f32 {
    if !elapsed.is_finite()
        || !base_speed_mps.is_finite()
        || !gust_amp_m.is_finite()
        || !gust_rate_rad_per_s.is_finite()
    {
        return 0.0;
    }
    let e = elapsed.max(0.0);
    e * base_speed_mps + gust_amp_m * (e * gust_rate_rad_per_s).sin()
}

/// Wrapped cloud layer X offset (m) around the arena centre at `elapsed`
/// seconds: [`cloud_drift_offset`]`(elapsed, base_speed_mps, gust_amp_m,
/// gust_rate_rad_per_s) % wrap_span_m - wrap_span_m * 0.5`, mapping into
/// -wrap_span_m/2 .. wrap_span_m/2 so the layer wraps ~160 m from the
/// grid centre inside linear fog. Any non-finite input, or a non-finite
/// or non-positive `wrap_span_m`, returns `0.0` (layer centred). At
/// `elapsed == 0.0` with a positive span this returns exactly
/// `-wrap_span_m * 0.5` (-160 m for the 320 m span), matching the
/// pre-gust initial offset. Finite and deterministic. Pure.
pub fn cloud_drift_x(
    elapsed: f32,
    base_speed_mps: f32,
    gust_amp_m: f32,
    gust_rate_rad_per_s: f32,
    wrap_span_m: f32,
) -> f32 {
    if !elapsed.is_finite()
        || !base_speed_mps.is_finite()
        || !gust_amp_m.is_finite()
        || !gust_rate_rad_per_s.is_finite()
        || !wrap_span_m.is_finite()
        || wrap_span_m <= 0.0
    {
        return 0.0;
    }
    cloud_drift_offset(elapsed, base_speed_mps, gust_amp_m, gust_rate_rad_per_s) % wrap_span_m
        - wrap_span_m * 0.5
}

/// Vertical cloud-layer float offset (metres) at time `t` seconds: non-finite
/// `t`, `amp` or `rate` returns 0.0 (no float); otherwise `amp * sin(t *
/// rate)`, so a layer rises to `+amp` at the crest and sinks to `-amp` at the
/// trough around its resting height. Always finite, bounded `[-|amp|,
/// |amp|]`, periodic with period `TAU / |rate|` (constant 0 when `rate` is
/// 0), deterministic. Pure.
pub fn cloud_float_y(t: f32, amp: f32, rate: f32) -> f32 {
    if !t.is_finite() || !amp.is_finite() || !rate.is_finite() {
        return 0.0;
    }
    amp * (t * rate).sin()
}

/// Horizontal depth (z) sway offset (metres) for a cloud layer at time `t`
/// seconds: non-finite `t`, `amp` or `rate` returns 0.0 (no sway); otherwise
/// `amp * (t * rate).cos()`, so the layer starts at `+amp` (crest in +z) at
/// `t = 0`, reaches `-amp` a half cycle later at `PI / |rate|`, and crosses
/// zero at the quarter-cycle points. Because cosine is quarter-cycle out of
/// phase with [`cloud_float_y`]'s sine, y float and z sway trace a soft
/// ellipse. Always finite, bounded `[-|amp|, |amp|]`, periodic with period
/// `TAU / |rate|` (constant `amp` when `rate` is 0), deterministic. Pure.
pub fn cloud_sway_z(t: f32, amp: f32, rate: f32) -> f32 {
    if !t.is_finite() || !amp.is_finite() || !rate.is_finite() {
        return 0.0;
    }
    amp * (t * rate).cos()
}

/// Linear-HDR RGB tint multiplier for the gradient sky-dome material at
/// time `t` seconds: non-finite `t` returns the exact neutral rest tint
/// `[1.0, 1.0, 1.0]`; otherwise `s = 0.5 + 0.5 * sin(t *
/// SKY_DOME_BREATH_RAD_PER_S)` interpolates each channel from
/// [`SKY_DOME_TINT_COOL_RGB`] (s = 0, trough) to
/// [`SKY_DOME_TINT_WARM_RGB`] (s = 1, crest). Always finite, positive
/// and bounded per channel between cool and warm (about +/-1.5% red and
/// +/-0.8% green; the blue channel stays fixed at 1.0), exactly neutral
/// at `t = 0` and the sine zero crossings, periodic with period
/// `TAU / SKY_DOME_BREATH_RAD_PER_S` (~27.3 s), deterministic. Pure.
/// Legacy raw helper kept unchanged for compatibility and tests; runtime
/// uses [`sky_dome_tint_eased`].
#[allow(dead_code)] // legacy raw sky breath helper kept for compatibility and tests
pub fn sky_dome_tint(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return [1.0, 1.0, 1.0];
    }
    let s = 0.5 + 0.5 * (t * SKY_DOME_BREATH_RAD_PER_S).sin();
    [
        SKY_DOME_TINT_COOL_RGB[0] + (SKY_DOME_TINT_WARM_RGB[0] - SKY_DOME_TINT_COOL_RGB[0]) * s,
        SKY_DOME_TINT_COOL_RGB[1] + (SKY_DOME_TINT_WARM_RGB[1] - SKY_DOME_TINT_COOL_RGB[1]) * s,
        SKY_DOME_TINT_COOL_RGB[2] + (SKY_DOME_TINT_WARM_RGB[2] - SKY_DOME_TINT_COOL_RGB[2]) * s,
    ]
}

/// Eased linear-HDR RGB tint multiplier for the gradient sky-dome material
/// at time `t` seconds for the runtime path: non-finite `t` returns exact
/// neutral `[1.0, 1.0, 1.0]`; otherwise the raw sine weight
/// `w = 0.5 + 0.5 * sin(t * SKY_DOME_BREATH_RAD_PER_S)` is clamped to 0..=1
/// and mapped through cubic smoothstep `e = w * w * (3.0 - 2.0 * w)`,
/// interpolating
/// each channel from [`SKY_DOME_TINT_COOL_RGB`] (e = 0, trough) to
/// [`SKY_DOME_TINT_WARM_RGB`] (e = 1, crest). Zero slope at crest and
/// trough, faster shoulders, and matches the unchanged legacy
/// [`sky_dome_tint`] at crest, trough and zero crossings (`t = 0` is
/// exactly neutral `[1.0, 1.0, 1.0]`). Always finite, positive and bounded
/// per channel between cool and warm; the blue channel stays exactly 1.0,
/// deterministic. Pure.
pub fn sky_dome_tint_eased(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return [1.0, 1.0, 1.0];
    }
    let e = smoothstep_breath_weight(t, SKY_DOME_BREATH_RAD_PER_S);
    [
        SKY_DOME_TINT_COOL_RGB[0] + (SKY_DOME_TINT_WARM_RGB[0] - SKY_DOME_TINT_COOL_RGB[0]) * e,
        SKY_DOME_TINT_COOL_RGB[1] + (SKY_DOME_TINT_WARM_RGB[1] - SKY_DOME_TINT_COOL_RGB[1]) * e,
        SKY_DOME_TINT_COOL_RGB[2] + (SKY_DOME_TINT_WARM_RGB[2] - SKY_DOME_TINT_COOL_RGB[2]) * e,
    ]
}

/// Eastward drift with a gentle wind gust, wrapped over a 320 m span
/// around the arena centre: the low layer drifts at
/// [`LOW_CLOUD_DRIFT_MPS`] (0.4 m/s) with a gust of amplitude
/// [`LOW_CLOUD_GUST_AMP_M`] (0.8 m) at [`LOW_CLOUD_GUST_RAD_PER_S`]
/// (0.25 rad/s), and the high layer drifts at [`HIGH_CLOUD_DRIFT_MPS`]
/// (0.75 m/s) with a gust of amplitude [`HIGH_CLOUD_GUST_AMP_M`] (1.2 m)
/// at [`HIGH_CLOUD_GUST_RAD_PER_S`] (0.3 rad/s), so the layers slide
/// past each other and subtly speed up and slow down. Both layers'
/// instantaneous speeds stay positive (0.2..0.6 m/s low, 0.39..1.11 m/s
/// high), so neither stalls or reverses. The wrap formula is unchanged
/// (`(linear drift + gust) % 320 - 160`) and computed via
/// [`cloud_drift_x`], mapping the offset into -160..160 m around the
/// grid centre; the wrap pop happens ~150 m away inside linear fog. Both
/// layers also float gently up and down around their resting height
/// (y = 2.0) via [`cloud_float_y`]: the low layer +/- 0.5 m at 0.22 rad/s
/// ([`LOW_CLOUD_FLOAT_AMP_M`], [`LOW_CLOUD_FLOAT_RAD_PER_S`]) and the
/// high layer +/- 0.85 m at 0.18 rad/s ([`HIGH_CLOUD_FLOAT_AMP_M`],
/// [`HIGH_CLOUD_FLOAT_RAD_PER_S`]), written as `translation.y = 2.0 +
/// float` alongside the x drift so the layers float out of step. The same
/// pass also sways each layer gently in z around its spawn baseline
/// (`centre.z`) via [`cloud_sway_z`], which returns `amp * cos(t * rate)`:
/// the low layer +/- 0.35 m at 0.17 rad/s ([`LOW_CLOUD_SWAY_AMP_M`],
/// [`LOW_CLOUD_SWAY_RAD_PER_S`]) and the high layer +/- 0.55 m at 0.21
/// rad/s ([`HIGH_CLOUD_SWAY_AMP_M`], [`HIGH_CLOUD_SWAY_RAD_PER_S`]),
/// written as `translation.z = centre_z + sway`. Because cosine is
/// quarter-cycle out of phase with the sine of [`cloud_float_y`], the
/// layers trace a soft ellipse in y/z while remaining out of step with
/// each other, the y float and the x drift. Spawn transforms, breath/tints
/// and wrap stay untouched. The marker
/// components are distinct, so the two `&mut Transform` queries are
/// disjoint.
fn drift_clouds(
    time: Res<Time>,
    grid: Option<Res<crate::render::WorldGrid>>,
    mut low_clouds: Query<&mut Transform, With<CloudLayer>>,
    mut high_clouds: Query<&mut Transform, With<CloudLayerHigh>>,
) {
    let centre_x = grid
        .as_deref()
        .map(|g| g.0.dims.x as f32 * shared::VOXEL_SIZE * 0.5)
        .unwrap_or(crate::render::ARENA_CENTER.x);
    let centre_z = grid
        .as_deref()
        .map(|g| g.0.dims.z as f32 * shared::VOXEL_SIZE * 0.5)
        .unwrap_or(crate::render::ARENA_CENTER.z);
    let elapsed = time.elapsed_secs();
    let low_offset = cloud_drift_x(
        elapsed,
        LOW_CLOUD_DRIFT_MPS,
        LOW_CLOUD_GUST_AMP_M,
        LOW_CLOUD_GUST_RAD_PER_S,
        CLOUD_DRIFT_WRAP_SPAN_M,
    );
    let high_offset = cloud_drift_x(
        elapsed,
        HIGH_CLOUD_DRIFT_MPS,
        HIGH_CLOUD_GUST_AMP_M,
        HIGH_CLOUD_GUST_RAD_PER_S,
        CLOUD_DRIFT_WRAP_SPAN_M,
    );
    let low_float = cloud_float_y(elapsed, LOW_CLOUD_FLOAT_AMP_M, LOW_CLOUD_FLOAT_RAD_PER_S);
    let high_float = cloud_float_y(elapsed, HIGH_CLOUD_FLOAT_AMP_M, HIGH_CLOUD_FLOAT_RAD_PER_S);
    let low_sway = cloud_sway_z(elapsed, LOW_CLOUD_SWAY_AMP_M, LOW_CLOUD_SWAY_RAD_PER_S);
    let high_sway = cloud_sway_z(elapsed, HIGH_CLOUD_SWAY_AMP_M, HIGH_CLOUD_SWAY_RAD_PER_S);
    for mut t in &mut low_clouds {
        t.translation.x = centre_x + low_offset;
        t.translation.y = 2.0 + low_float;
        t.translation.z = centre_z + low_sway;
    }
    for mut t in &mut high_clouds {
        t.translation.x = centre_x + high_offset;
        t.translation.y = 2.0 + high_float;
        t.translation.z = centre_z + high_sway;
    }
}

/// Gently breathe the sun disc: scale every [`SunDisc`] entity
/// uniformly by [`sun_pulse_scale_at_eased`] and tint its shared material's
/// `base_color` by [`sun_glare_warm_tint_at_eased`] at the current elapsed
/// time. The slow breathing pulse uses the cubic-smoothstep-eased curve
/// ([`sun_breath_weight_eased`], zero slope at crest and trough) so the
/// additive glare subtly shimmers (+/-1.5% at 0.8 rad/s) with softened
/// shoulders and warms at the crest (neutral white at the trough,
/// multiplying the baked vertex core/halo colours), with the same quick
/// glare flicker from [`sun_glare_flicker`] layered onto both the eased
/// scale path and the warm tint, plus the same additive hot chromatic warm
/// shift at each fast glare-flicker crest. The legacy raw helpers
/// [`sun_pulse_scale_at`] and [`sun_glare_warm_tint_at`] remain unchanged
/// for compatibility and tests. Translation and rotation are left untouched,
/// so the sun never visibly moves; the computed scale is always finite and
/// a non-finite clock falls back to neutral tint. Uses
/// `Option<ResMut<Assets<StandardMaterial>>>` so headless/test Apps
/// without an asset plugin never panic; the material base colour is
/// only written when it actually changed.
fn pulse_sun_disc(
    time: Res<Time>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut suns: Query<(&mut Transform, &MeshMaterial3d<StandardMaterial>), With<SunDisc>>,
) {
    let t = time.elapsed_secs();
    let scale = Vec3::splat(sun_pulse_scale_at_eased(t));
    let tint = sun_glare_warm_tint_at_eased(t);
    let want = Color::linear_rgba(tint[0], tint[1], tint[2], 1.0);
    for (mut transform, mat_handle) in &mut suns {
        transform.scale = scale;
        if let Some(mats) = materials.as_deref_mut()
            && let Some(mut mat) = mats.get_mut(&mat_handle.0)
            && mat.base_color != want
        {
            mat.base_color = want;
        }
    }
}

/// Gently breathe the gradient sky dome: tint the shared
/// [`StandardMaterial`] `base_color` of every [`SkyDome`] entity by the
/// cubic-smoothstep-eased [`sky_dome_tint_eased`] at the current elapsed
/// time — a subtle linear-HDR multiplier around neutral white drifting
/// between the slightly dimmer/cooler trough and the slightly
/// brighter/warmer crest at 0.23 rad/s (~27.3 s per cycle) with zero
/// slope at crest and trough and faster shoulders; the legacy raw
/// [`sky_dome_tint`] stays unchanged for compatibility and tests.
/// Non-finite time yields exact neutral `[1.0, 1.0, 1.0]`. Only the
/// material base colour is written, and only when it actually changed;
/// the dome mesh/vertex colours, transform, sun disc, clouds and fog stay
/// untouched. Uses `Option<ResMut<Assets<StandardMaterial>>>` so
/// headless/test Apps without an asset plugin never panic.
fn breathe_sky_dome(
    time: Res<Time>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    domes: Query<&MeshMaterial3d<StandardMaterial>, With<SkyDome>>,
) {
    let t = time.elapsed_secs();
    let tint = sky_dome_tint_eased(t);
    let want = Color::linear_rgba(tint[0], tint[1], tint[2], 1.0);
    if let Some(mats) = materials.as_deref_mut() {
        for mat_handle in &domes {
            if let Some(mut mat) = mats.get_mut(&mat_handle.0)
                && mat.base_color != want
            {
                mat.base_color = want;
            }
        }
    }
}

/// Gently breathe the high wispy cloud layer: pulse the shared
/// [`StandardMaterial`] base colour of every [`CloudLayerHigh`] entity by
/// the cubic-smoothstep-eased [`high_cloud_alpha_eased`] at the current
/// elapsed time (72%..100% at 0.6 rad/s), together with
/// [`high_cloud_tint_eased`], which warms the RGB channels in sync from
/// neutral white at the trough to a subtle sunlit tint at the crest; both
/// ease the raw sine weight with zero slope at crest and trough and faster
/// shoulders while the legacy raw [`high_cloud_alpha`] and
/// [`high_cloud_tint`] stay unchanged for compatibility and tests.
/// Non-finite time yields the neutral white tint at alpha 1.0, identical
/// to the previous behaviour for invalid time. The mesh vertex colours
/// already carry alpha 0.55-0.72, so the effective opacity scales with
/// this multiplier. Only the material base colour is written, and only
/// when it actually changed; mesh data, the low layer's own breath, dome
/// and sun disc stay untouched.
fn breathe_high_clouds(
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    high: Query<&MeshMaterial3d<StandardMaterial>, With<CloudLayerHigh>>,
) {
    let t = time.elapsed_secs();
    let alpha = high_cloud_alpha_eased(t);
    let tint = high_cloud_tint_eased(t);
    let want = Color::srgba(tint[0], tint[1], tint[2], alpha);
    for mat_handle in &high {
        if let Some(mut mat) = materials.get_mut(&mat_handle.0)
            && mat.base_color != want
        {
            mat.base_color = want;
        }
    }
}

/// Gently breathe the low cloud layer: tint and breathe the shared
/// [`StandardMaterial`] base colour of every [`CloudLayer`] entity by the
/// cubic-smoothstep-eased [`low_cloud_tint_eased`] at the current elapsed
/// time (neutral white at the trough to a subtle sunlit warm at the
/// crest, 0.45 rad/s) together with [`low_cloud_alpha_eased`], which
/// pulses the material alpha in the same phase between 90% at the neutral
/// trough and 100% at the warm crest so the solid clouds thin slightly
/// when neutral and thicken as they warm. Both ease the raw sine weight
/// with zero slope at crest and trough and faster shoulders; the legacy
/// raw [`low_cloud_tint`] and [`low_cloud_alpha`] stay unchanged for
/// compatibility and tests. Non-finite time yields the neutral white tint
/// at alpha 1.0, identical to the previous behaviour for invalid time.
/// Only the material base colour is written, and only when it actually
/// changed; mesh data, drift, the high layer, dome and sun disc stay
/// untouched. Uses `Option<ResMut<Assets<StandardMaterial>>>` so
/// headless/test Apps without an asset plugin never panic.
fn breathe_low_clouds(
    time: Res<Time>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    low: Query<&MeshMaterial3d<StandardMaterial>, With<CloudLayer>>,
) {
    let t = time.elapsed_secs();
    let tint = low_cloud_tint_eased(t);
    let alpha = low_cloud_alpha_eased(t);
    let want = Color::srgba(tint[0], tint[1], tint[2], alpha);
    if let Some(mats) = materials.as_deref_mut() {
        for mat_handle in &low {
            if let Some(mut mat) = mats.get_mut(&mat_handle.0)
                && mat.base_color != want
            {
                mat.base_color = want;
            }
        }
    }
}

pub fn install(app: &mut App) {
    app.add_systems(Update, spawn_sky_when_fog_ready);
    app.add_systems(
        Update,
        (
            drift_clouds,
            pulse_sun_disc,
            breathe_sky_dome,
            breathe_high_clouds,
            breathe_low_clouds,
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{PI, TAU};

    const HORIZON: [f32; 3] = [0.48, 0.61, 0.79]; // approx linear fog (0.72,0.80,0.90) srgb

    fn luminance(c: [f32; 4]) -> f32 {
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }

    #[test]
    fn horizon_matches_fog_when_facing_away_from_sun() {
        // Sun overhead; view horizontally away from its azimuth.
        let sun = Vec3::Y;
        let c = sky_color(Vec3::NEG_Z, sun, HORIZON);
        for i in 0..3 {
            assert!(
                (c[i] - HORIZON[i]).abs() < 1e-5,
                "channel {i}: {} vs {}",
                c[i],
                HORIZON[i]
            );
        }
    }

    #[test]
    fn gradient_darkens_monotonically_toward_zenith() {
        let sun = Vec3::new(0.0, 0.0, 1.0); // opposite azimuth: dot<0 for all samples, zero glow
        let mut prev = f32::INFINITY;
        for y in [0.0f32, 0.15, 0.35, 0.6, 0.85, 1.0] {
            let dir = Vec3::new(0.0, y, -(1.0 - y * y).sqrt());
            let l = luminance(sky_color(dir, sun, HORIZON));
            assert!(l < prev, "y={y} luminance {l} not below previous {prev}");
            prev = l;
        }
    }

    #[test]
    fn below_horizon_is_darker_than_horizon() {
        let sun = Vec3::Y;
        let at = sky_color(Vec3::NEG_Z, sun, HORIZON);
        let below = sky_color(Vec3::new(0.0, -0.5, -0.866), sun, HORIZON);
        assert!(luminance(below) < luminance(at) * 0.9);
        // Saturates at the 0.82x step.
        let deep = sky_color(Vec3::new(0.0, -1.0, 0.0), sun, HORIZON);
        assert!((luminance(deep) - luminance(at) * BELOW_HORIZON_DARKENING).abs() < 1e-5);
    }

    #[test]
    fn sun_glow_brightens_toward_sun() {
        let sun = Vec3::new(0.4, 0.8, 0.45).normalize();
        // Same elevation (same gradient base), sun azimuth vs opposite.
        let toward = sky_color(sun, sun, HORIZON);
        let mirrored = Vec3::new(-sun.x, sun.y, -sun.z);
        let away_same_elev = sky_color(mirrored, sun, HORIZON);
        assert!(luminance(toward) > luminance(away_same_elev));
        // At the horizon the base is identical too.
        let horiz = Vec3::new(sun.x, 0.0, sun.z).normalize();
        assert!(
            luminance(sky_color(horiz, sun, HORIZON)) > luminance(sky_color(-horiz, sun, HORIZON))
        );
    }

    #[test]
    fn dome_mesh_is_single_sphere_at_radius_with_finite_colors() {
        let mesh = build_sky_dome_mesh(DOME_RADIUS_M, Vec3::Y, HORIZON);
        let pos = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
        let col = mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap();
        let idx = mesh.indices().unwrap();
        let (
            bevy::mesh::VertexAttributeValues::Float32x3(p),
            bevy::mesh::VertexAttributeValues::Float32x4(c),
        ) = (pos, col)
        else {
            panic!("unexpected attribute formats");
        };
        assert_eq!(
            p.len(),
            (DOME_AZIMUTH_SEGMENTS + 1) * (DOME_LATITUDE_BANDS + 1)
        );
        assert_eq!(idx.len(), DOME_AZIMUTH_SEGMENTS * DOME_LATITUDE_BANDS * 6);
        for v in p {
            let len = Vec3::from_array(*v).length();
            assert!((len - DOME_RADIUS_M).abs() < 1e-3, "vertex at {len}m");
        }
        for v in c {
            assert!(v.iter().all(|x| x.is_finite() && *x >= 0.0));
            assert_eq!(v[3], 1.0);
        }
    }

    #[test]
    fn cloud_mesh_is_deterministic_boxes_in_height_band() {
        let m1 = build_cloud_mesh();
        let m2 = build_cloud_mesh();
        let pos = m1.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
        let idx = m1.indices().unwrap();
        let bevy::mesh::VertexAttributeValues::Float32x3(p) = pos else {
            panic!("unexpected attribute format");
        };
        assert!(!p.is_empty() && idx.len().is_multiple_of(6));
        assert_eq!(
            p.len(),
            m2.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().len()
        );
        for v in p {
            assert!(
                (26.0..=38.0).contains(&v[1]),
                "cloud vertex y {} outside band",
                v[1]
            );
            assert!(v.iter().all(|c| c.is_finite()));
        }
    }

    #[test]
    fn dome_radius_stays_inside_low_far_plane_from_map_corners() {
        // Low far plane 150m; worst camera offset from centre is the
        // 64m-map corner diagonal half-length.
        let worst = (32.0f32 * std::f32::consts::SQRT_2) + DOME_RADIUS_M;
        assert!(
            worst < 150.0,
            "worst dome distance {worst}m must be < Low far 150m"
        );
    }

    /// Sun-disc attribute arrays (positions, normals, colours, indices).
    type SunDiscArrays = (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 4]>, Vec<u32>);

    /// Sun-disc attribute arrays (panics on unexpected formats).
    fn sun_disc_parts(mesh: &Mesh) -> SunDiscArrays {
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

    fn sun_disc_dir() -> Vec3 {
        crate::render::SUN_POSITION.normalize_or_zero()
    }

    fn sun_disc_distance() -> f32 {
        DOME_RADIUS_M * SUN_DISC_DISTANCE_FACTOR
    }

    #[test]
    fn sun_disc_mesh_attributes_are_consistent_and_indexed() {
        let (positions, normals, colors, indices) =
            sun_disc_parts(&build_sun_disc_mesh(sun_disc_distance(), sun_disc_dir()));
        assert_eq!(
            positions.len(),
            1 + SUN_DISC_RINGS.len() * SUN_DISC_SEGMENTS
        );
        assert_eq!(normals.len(), positions.len());
        assert_eq!(colors.len(), positions.len());
        // 1 core-fan triangle + 3 two-triangle bands per segment.
        assert_eq!(indices.len() % 3, 0);
        assert_eq!(indices.len(), 3 * 7 * SUN_DISC_SEGMENTS);
        assert_eq!(indices.len() / 3, 7 * SUN_DISC_SEGMENTS);
        assert!(indices.iter().all(|i| (*i as usize) < positions.len()));
    }

    #[test]
    fn sun_disc_vertices_lie_on_the_facing_plane_and_fit_the_dome() {
        let dir = sun_disc_dir();
        let distance = sun_disc_distance();
        let (positions, normals, colors, _) =
            sun_disc_parts(&build_sun_disc_mesh(distance, sun_disc_dir()));
        let centre = dir * distance;
        for (position, normal) in positions.iter().zip(&normals) {
            let position = Vec3::from_array(*position);
            assert!(position.is_finite());
            assert!(
                (position - centre).dot(dir).abs() < 1e-3,
                "off-plane vertex {position:?}"
            );
            let from_origin = position.length();
            assert!(from_origin >= distance - SUN_DISC_RADIUS_M - 1e-3);
            assert!(from_origin <= distance + SUN_DISC_RADIUS_M + 1e-3);
            let normal = Vec3::from_array(*normal);
            assert!(normal.is_finite());
            assert!(
                (normal + dir).length() < 1e-5,
                "normal does not face the arena"
            );
        }
        assert!(colors.iter().flatten().all(|c| c.is_finite()));
        // The whole disc sits inside the dome (no clipping / z-fighting).
        assert!(distance + SUN_DISC_RADIUS_M < DOME_RADIUS_M);
    }

    #[test]
    fn sun_disc_core_is_bright_and_fades_monotonically_to_zero_alpha() {
        let dir = sun_disc_dir();
        let distance = sun_disc_distance();
        let (positions, _, colors, _) =
            sun_disc_parts(&build_sun_disc_mesh(distance, sun_disc_dir()));
        // Vertex 0 is the disc centre, so it points exactly at the sun.
        let core_pos = Vec3::from_array(positions[0]);
        assert!((core_pos - dir * distance).length() < 1e-4);
        assert!((core_pos.normalize().dot(dir) - 1.0).abs() < 1e-5);
        let core = colors[0];
        assert_eq!(core, SUN_DISC_CORE_RGBA);
        assert!(core[0] > 1.0 && core[1] > 1.0 && core[2] > 1.0);
        assert_eq!(core[3], 1.0);

        let mut prev_alpha = core[3];
        let mut prev_brightness = luminance(core);
        for (ring, &(_, ring_color)) in SUN_DISC_RINGS.iter().enumerate() {
            let color = colors[1 + ring * SUN_DISC_SEGMENTS];
            assert_eq!(color, ring_color);
            assert!(color[3] <= prev_alpha, "alpha rises at ring {ring}");
            let brightness = luminance(color);
            assert!(
                brightness <= prev_brightness,
                "brightness rises at ring {ring}"
            );
            prev_alpha = color[3];
            prev_brightness = brightness;
        }
        assert_eq!(prev_alpha, 0.0);
    }

    #[test]
    fn sun_disc_degenerate_inputs_stay_finite() {
        let distance = sun_disc_distance();
        let bad_dirs = [
            Vec3::ZERO,
            Vec3::new(f32::NAN, 0.0, 1.0),
            Vec3::new(f32::INFINITY, 0.0, 0.0),
            Vec3::new(0.0, f32::NEG_INFINITY, 0.0),
        ];
        for bad in bad_dirs {
            let (positions, normals, colors, indices) =
                sun_disc_parts(&build_sun_disc_mesh(distance, bad));
            assert!(!positions.is_empty());
            assert_eq!(normals.len(), positions.len());
            assert_eq!(colors.len(), positions.len());
            assert!(positions.iter().flatten().all(|v| v.is_finite()));
            assert!(normals.iter().flatten().all(|v| v.is_finite()));
            assert!(colors.iter().flatten().all(|v| v.is_finite()));
            assert!(indices.iter().all(|i| (*i as usize) < positions.len()));
            // Fallback direction: the disc plane sits at y == distance.
            for position in &positions {
                assert!((position[1] - distance).abs() < 1e-3);
            }
        }
        // Invalid placement radius: empty but valid, no panic / no NaNs.
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let (positions, normals, colors, indices) =
                sun_disc_parts(&build_sun_disc_mesh(bad, Vec3::Y));
            assert!(positions.is_empty());
            assert!(normals.is_empty());
            assert!(colors.is_empty());
            assert!(indices.is_empty());
        }
    }

    #[test]
    fn sun_disc_mesh_is_deterministic() {
        let distance = sun_disc_distance();
        let first = build_sun_disc_mesh(distance, sun_disc_dir());
        let second = build_sun_disc_mesh(distance, sun_disc_dir());
        let (p1, n1, c1, i1) = sun_disc_parts(&first);
        let (p2, n2, c2, i2) = sun_disc_parts(&second);
        assert_eq!(p1, p2);
        assert_eq!(n1, n2);
        assert_eq!(c1, c2);
        assert_eq!(i1, i2);
    }

    /// Cloud-mesh attribute arrays (positions, normals, colours, indices).
    type CloudMeshParts = (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 4]>, Vec<u32>);

    /// Cloud-mesh attribute arrays (panics on unexpected formats).
    fn cloud_mesh_parts(mesh: &Mesh) -> CloudMeshParts {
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
    fn cloud_face_color_keeps_top_and_bottom_independent_of_sun() {
        let low = low_cloud_palette();
        let high = high_cloud_palette();
        for sun in [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::new(0.4, 0.8, 0.45).normalize(),
            Vec3::ZERO,
            Vec3::NAN,
        ] {
            for palette in [low, high] {
                assert_eq!(cloud_face_color(Vec3::Y, sun, &palette), palette.top);
                assert_eq!(cloud_face_color(Vec3::NEG_Y, sun, &palette), palette.bottom);
            }
        }
    }

    #[test]
    fn cloud_face_color_shades_sides_toward_the_sun() {
        let sun = Vec3::X;
        for palette in [low_cloud_palette(), high_cloud_palette()] {
            let lit = cloud_face_color(Vec3::X, sun, &palette);
            let shaded = cloud_face_color(Vec3::NEG_X, sun, &palette);
            // +X faces the sun exactly -> side_sun; -X faces away -> side_shade.
            assert_eq!(lit, palette.side_sun);
            assert_eq!(shaded, palette.side_shade);
            // Sun-facing side is brighter and warmer (higher R relative to B).
            assert!(luminance(lit) > luminance(shaded));
            assert!(lit[0] / lit[2] > shaded[0] / shaded[2]);
            assert!(lit[0] > lit[2], "sun-facing side should be warm");
            assert!(shaded[2] > shaded[0], "shaded side should be cool");
            // Top stays the brightest and bottom the darkest for every
            // sun azimuth, and every output is finite and in range.
            for sun in [
                Vec3::X,
                Vec3::NEG_X,
                Vec3::Z,
                Vec3::NEG_Z,
                Vec3::new(0.4, 0.8, 0.45).normalize(),
                Vec3::new(21.7, 25.7, 21.7).normalize(),
            ] {
                let top = luminance(cloud_face_color(Vec3::Y, sun, &palette));
                let bottom = luminance(cloud_face_color(Vec3::NEG_Y, sun, &palette));
                for normal in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                    let c = cloud_face_color(normal, sun, &palette);
                    assert!(c.iter().all(|v| v.is_finite()));
                    assert!(c.iter().all(|v| (0.0..=1.2).contains(v)), "{c:?}");
                    assert!(c[3] > 0.0 && c[3] <= 1.0);
                    let l = luminance(c);
                    assert!(l < top, "side {normal:?} not darker than top");
                    assert!(l > bottom, "side {normal:?} not brighter than bottom");
                }
            }
        }
    }

    #[test]
    fn cloud_face_color_partial_sun_lerps_and_degenerate_falls_back() {
        let palette = low_cloud_palette();
        // 45 deg between the normal and the sun: strictly between the two
        // side tints, lerped by the clamped dot.
        let sun = Vec3::new(1.0, 0.0, 1.0).normalize();
        let side = cloud_face_color(Vec3::X, sun, &palette);
        let expected = mix4(palette.side_shade, palette.side_sun, 0.5_f32.sqrt());
        for i in 0..4 {
            assert!((side[i] - expected[i]).abs() < 1e-5);
        }
        assert_ne!(side, palette.side_sun);
        assert_ne!(side, palette.side_shade);
        // Negative dot clamps to the full cool shade.
        assert_eq!(
            cloud_face_color(Vec3::NEG_X, sun, &palette),
            palette.side_shade
        );
        // Zero / NaN / infinite sun directions fall back to the base side
        // colour on vertical faces; top and bottom stay fixed.
        for bad in [
            Vec3::ZERO,
            Vec3::new(f32::NAN, 0.0, 1.0),
            Vec3::NAN,
            Vec3::new(f32::INFINITY, 0.0, 0.0),
            Vec3::new(0.0, f32::NEG_INFINITY, 0.0),
        ] {
            for normal in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                assert_eq!(
                    cloud_face_color(normal, bad, &palette),
                    palette.side,
                    "bad sun {bad:?} normal {normal:?}"
                );
            }
            assert_eq!(cloud_face_color(Vec3::Y, bad, &palette), palette.top);
            assert_eq!(cloud_face_color(Vec3::NEG_Y, bad, &palette), palette.bottom);
        }
        // Degenerate normals also fall back to the base side colour.
        for bad in [Vec3::ZERO, Vec3::NAN, Vec3::INFINITY] {
            assert_eq!(cloud_face_color(bad, Vec3::X, &palette), palette.side);
        }
    }

    #[test]
    fn low_cloud_mesh_uses_sun_shaded_sides() {
        // Production low mesh: SUN_POSITION has positive x and z, so +X
        // faces get the warm lit tint and -X / -Z the cool shaded tint.
        let (_, normals, colors, _) = cloud_mesh_parts(&build_cloud_mesh());
        let palette = low_cloud_palette();
        let sun = crate::render::SUN_POSITION.normalize_or_zero();
        let expected_lit = cloud_face_color(Vec3::X, sun, &palette);
        let expected_shade = cloud_face_color(Vec3::NEG_X, sun, &palette);
        assert_ne!(expected_lit, expected_shade);
        let mut saw_lit = false;
        let mut saw_shade = false;
        for (n, c) in normals.iter().zip(&colors) {
            let n = Vec3::from_array(*n);
            if n == Vec3::X {
                assert_eq!(*c, expected_lit);
                saw_lit = true;
            } else if n == Vec3::NEG_X || n == Vec3::NEG_Z {
                assert_eq!(*c, expected_shade);
                saw_shade = true;
            }
        }
        assert!(saw_lit && saw_shade);
    }

    #[test]
    fn high_cloud_mesh_is_thin_wispy_and_deterministic() {
        let first = build_high_cloud_mesh();
        let second = build_high_cloud_mesh();
        let (p1, n1, c1, i1) = cloud_mesh_parts(&first);
        let (p2, n2, c2, i2) = cloud_mesh_parts(&second);
        // Non-empty, parallel attributes, valid indices.
        assert!(!p1.is_empty());
        assert_eq!(n1.len(), p1.len());
        assert_eq!(c1.len(), p1.len());
        assert!(!i1.is_empty() && i1.len().is_multiple_of(6));
        assert!(i1.iter().all(|i| (*i as usize) < p1.len()));
        // Deterministic: two calls produce identical buffers.
        assert_eq!(p1, p2);
        assert_eq!(n1, n2);
        assert_eq!(c1, c2);
        assert_eq!(i1, i2);
        // Height band 46-58 m (+/- centre jitter and box half height).
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        for v in &p1 {
            assert!(v.iter().all(|x| x.is_finite()));
            assert!(
                (45.0..=60.0).contains(&v[1]),
                "high cloud vertex y {} outside band",
                v[1]
            );
            min_x = min_x.min(v[0]);
            max_x = max_x.max(v[0]);
            min_y = min_y.min(v[1]);
            max_y = max_y.max(v[1]);
        }
        // The whole layer is a thin sheet: total height far below width.
        let x_extent = max_x - min_x;
        let y_extent = max_y - min_y;
        assert!(y_extent > 0.0 && x_extent > 0.0);
        assert!(
            y_extent * 10.0 < x_extent,
            "high cloud layer not thin: y {y_extent}m vs x {x_extent}m"
        );
        assert!(y_extent < 20.0, "high cloud y extent {y_extent}m too tall");
        // Translucent vertex colours: positive alpha never above 1.0, and
        // at least some vertices are clearly wispy (alpha below 0.9).
        let mut wispy_vertices = 0usize;
        for c in &c1 {
            assert!(c.iter().all(|x| x.is_finite()));
            assert!(c.iter().all(|x| (0.0..=1.2).contains(x)), "{c:?}");
            assert!(c[3] > 0.0 && c[3] <= 1.0, "bad alpha {}", c[3]);
            if c[3] < 0.9 {
                wispy_vertices += 1;
            }
        }
        assert!(wispy_vertices > 0);
        assert!(wispy_vertices * 2 >= c1.len());
        // Normals are unit axis directions.
        assert!(n1.iter().all(|n| {
            let n = Vec3::from_array(*n);
            n.is_finite() && (n.length() - 1.0).abs() < 1e-5
        }));
    }

    #[test]
    fn sun_pulse_scale_is_bounded_periodic_and_safe() {
        assert_eq!(sun_pulse_scale(0.0), 1.0);
        let lo = 1.0 - SUN_PULSE_AMP - 1e-5;
        let hi = 1.0 + SUN_PULSE_AMP + 1e-5;
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let s = sun_pulse_scale(t);
            assert!(s.is_finite(), "non-finite scale {s} at t={t}");
            assert!((lo..=hi).contains(&s), "scale {s} out of bounds at t={t}");
            min = min.min(s);
            max = max.max(s);
            // Deterministic: repeated evaluation is bit-identical.
            assert_eq!(s, sun_pulse_scale(t));
        }
        assert!(min < 1.0, "pulse never dips below rest: min={min}");
        assert!(max > 1.0, "pulse never rises above rest: max={max}");
        // One full period returns the same scale.
        let period = std::f32::consts::TAU / SUN_PULSE_RATE;
        assert!((sun_pulse_scale(period) - 1.0).abs() < 1e-4);
        assert!(
            (sun_pulse_scale(1.3 * period) - sun_pulse_scale(1.3 * period + period)).abs() < 1e-4
        );
        // Crest and trough of the sine.
        let crest = 0.5 * std::f32::consts::PI / SUN_PULSE_RATE;
        let trough = 1.5 * std::f32::consts::PI / SUN_PULSE_RATE;
        assert!((sun_pulse_scale(crest) - (1.0 + SUN_PULSE_AMP)).abs() < 1e-4);
        assert!((sun_pulse_scale(trough) - (1.0 - SUN_PULSE_AMP)).abs() < 1e-4);
        // Non-finite time falls back to the resting scale exactly.
        assert_eq!(sun_pulse_scale(f32::NAN), 1.0);
        assert_eq!(sun_pulse_scale(f32::INFINITY), 1.0);
        assert_eq!(sun_pulse_scale(f32::NEG_INFINITY), 1.0);
    }

    #[test]
    fn sun_pulse_tint_warms_at_crest_and_cools_at_trough() {
        let tau = std::f32::consts::TAU;
        let crest = 0.5 * std::f32::consts::PI / SUN_PULSE_RATE;
        let trough = 1.5 * std::f32::consts::PI / SUN_PULSE_RATE;
        // Crest hits the warm tint within 1e-4 per channel.
        let warm = sun_pulse_tint(crest);
        for i in 0..3 {
            assert!(
                (warm[i] - SUN_TINT_WARM_RGB[i]).abs() < 1e-4,
                "crest channel {i}: {} vs {}",
                warm[i],
                SUN_TINT_WARM_RGB[i]
            );
        }
        // Trough returns to neutral [1, 1, 1] within 1e-5 per channel.
        let cool = sun_pulse_tint(trough);
        for (i, c) in cool.iter().enumerate() {
            assert!((c - 1.0).abs() < 1e-5, "trough channel {i}: {c} vs 1.0");
        }
        // t = 0 is the midpoint (sin = 0 -> s = 0.5).
        let mid = sun_pulse_tint(0.0);
        for i in 0..3 {
            let want = (SUN_TINT_NEUTRAL_RGB[i] + SUN_TINT_WARM_RGB[i]) * 0.5;
            assert!(
                (mid[i] - want).abs() < 1e-4,
                "midpoint channel {i}: {} vs {want}",
                mid[i]
            );
        }
        // Periodic with period = TAU / SUN_PULSE_RATE.
        let period = tau / SUN_PULSE_RATE;
        for t in [0.0f32, 0.7, 1.9, 4.2, 7.5] {
            let a = sun_pulse_tint(t);
            let b = sun_pulse_tint(t + period);
            for i in 0..3 {
                assert!(
                    (a[i] - b[i]).abs() < 1e-4,
                    "not periodic at t={t} channel {i}: {} vs {}",
                    a[i],
                    b[i]
                );
            }
        }
        // Non-finite times fall back to neutral exactly.
        assert_eq!(sun_pulse_tint(f32::NAN), SUN_TINT_NEUTRAL_RGB);
        assert_eq!(sun_pulse_tint(f32::INFINITY), SUN_TINT_NEUTRAL_RGB);
        assert_eq!(sun_pulse_tint(f32::NEG_INFINITY), SUN_TINT_NEUTRAL_RGB);
        // Constants are finite.
        for c in SUN_TINT_NEUTRAL_RGB.iter().chain(SUN_TINT_WARM_RGB.iter()) {
            assert!(c.is_finite(), "non-finite tint constant {c}");
        }
        // Bounded warm-gold sweep, deterministic, r >= g >= b.
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let tint = sun_pulse_tint(t);
            for (ch, v) in tint.iter().enumerate() {
                assert!(v.is_finite(), "non-finite tint {v} at t={t}");
                let lo = SUN_TINT_NEUTRAL_RGB[ch].min(SUN_TINT_WARM_RGB[ch]);
                let hi = SUN_TINT_NEUTRAL_RGB[ch].max(SUN_TINT_WARM_RGB[ch]);
                assert!(
                    (lo..=hi).contains(v),
                    "channel {ch} value {v} out of bounds at t={t}"
                );
            }
            assert!(
                tint[0] + 1e-6 >= tint[1] && tint[1] + 1e-6 >= tint[2],
                "ordering r >= g >= b violated at t={t}: {tint:?}"
            );
            assert!(tint[0] >= 1.0, "red dipped below 1.0 at t={t}: {tint:?}");
            assert!(tint[2] <= 1.0, "blue rose above 1.0 at t={t}: {tint:?}");
            assert!(tint[2] >= 0.85, "blue fell below 0.85 at t={t}: {tint:?}");
            // Deterministic: repeated evaluation is bit-identical.
            assert_eq!(tint, sun_pulse_tint(t));
        }
    }

    #[test]
    fn sun_pulse_tint_syncs_with_scale_pulse() {
        let crest = 0.5 * std::f32::consts::PI / SUN_PULSE_RATE;
        let trough = 1.5 * std::f32::consts::PI / SUN_PULSE_RATE;
        // Scale crest coincides with the warm tint, which leans red-over-blue
        // by at least 0.15 and is warmer than neutral in the red channel.
        assert!(sun_pulse_scale(crest) > 1.0);
        let warm = sun_pulse_tint(crest);
        assert!(
            warm[0] - warm[2] >= 0.15,
            "warm tint not red-shifted enough: {warm:?}"
        );
        assert!(warm[0] > SUN_TINT_NEUTRAL_RGB[0]);
        for i in 0..3 {
            assert!((warm[i] - SUN_TINT_WARM_RGB[i]).abs() < 1e-4);
        }
        // Scale trough coincides with neutral tint.
        assert!(sun_pulse_scale(trough) < 1.0);
        let neutral = sun_pulse_tint(trough);
        for c in &neutral {
            assert!((c - 1.0).abs() < 1e-5);
        }
        // Both pulses share the same period.
        let period = std::f32::consts::TAU / SUN_PULSE_RATE;
        for t in [0.0f32, 1.1, 3.4, 6.0] {
            assert!((sun_pulse_scale(t) - sun_pulse_scale(t + period)).abs() < 1e-4);
            let a = sun_pulse_tint(t);
            let b = sun_pulse_tint(t + period);
            for i in 0..3 {
                assert!((a[i] - b[i]).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn sun_glare_flicker_bounded_guards_and_periodic() {
        let amp = SUN_GLARE_FLICKER_AMP;
        let rate = SUN_GLARE_FLICKER_RAD_PER_S;
        assert!((amp - 0.035).abs() < 1e-6, "amp {amp}");
        assert!((rate - 4.3).abs() < 1e-6, "rate {rate}");
        assert!(amp > 0.0 && amp < 0.1, "amp out of range: {amp}");
        assert!(rate > SUN_PULSE_RATE, "flicker rate {rate} not quicker");
        // Non-finite time disables the flicker exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(sun_glare_flicker(bad), 1.0);
        }
        // t = 0 is the midpoint of the flicker range.
        assert!((sun_glare_flicker(0.0) - 1.0).abs() < 1e-6);
        // Crest and trough of the sine.
        let t_crest = std::f32::consts::TAU / (4.0 * rate);
        let t_trough = 3.0 * std::f32::consts::TAU / (4.0 * rate);
        assert!(
            (sun_glare_flicker(t_crest) - (1.0 + amp)).abs() < 1e-5,
            "crest {} vs {}",
            sun_glare_flicker(t_crest),
            1.0 + amp
        );
        assert!(
            (sun_glare_flicker(t_trough) - (1.0 - amp)).abs() < 1e-5,
            "trough {} vs {}",
            sun_glare_flicker(t_trough),
            1.0 - amp
        );
        // Periodic with period TAU / rate.
        let period = std::f32::consts::TAU / rate;
        assert!(
            (sun_glare_flicker(0.31 + period) - sun_glare_flicker(0.31)).abs() < 1e-4,
            "flicker not periodic"
        );
        // Bounded, positive, finite and deterministic across a full cycle.
        let lo = 1.0 - amp - 1e-6;
        let hi = 1.0 + amp + 1e-6;
        for i in 0..200 {
            let t = i as f32 * period / 200.0;
            let f = sun_glare_flicker(t);
            assert!(f.is_finite(), "non-finite flicker {f} at t={t}");
            assert!((lo..=hi).contains(&f), "flicker {f} out of bounds at t={t}");
            assert!(f > 0.0, "non-positive flicker {f} at t={t}");
            assert_eq!(f, sun_glare_flicker(t));
        }
    }

    #[test]
    fn sun_pulse_layers_flicker_onto_base_pulse() {
        let tau = std::f32::consts::TAU;
        let amp = SUN_GLARE_FLICKER_AMP;
        let rate = SUN_GLARE_FLICKER_RAD_PER_S;
        let crest = tau / (4.0 * rate);
        for t in [0.0f32, 0.31, 1.2, crest, 3.0 * crest, 7.5] {
            let f = sun_glare_flicker(t);
            assert!(
                (sun_pulse_scale_at(t) - sun_pulse_scale(t) * f).abs() < 1e-6,
                "scale_at mismatch at t={t}"
            );
            let base = sun_pulse_tint(t);
            let tint = sun_pulse_tint_at(t);
            for ch in 0..3 {
                assert!(
                    (tint[ch] - base[ch] * f).abs() < 1e-6,
                    "tint_at mismatch at t={t} channel {ch}"
                );
                assert!(tint[ch].is_finite() && tint[ch] > 0.0);
            }
        }
        // Sweep 1.5 base cycles: bounded, positive, finite, deterministic.
        let scale_lo = (1.0 - SUN_PULSE_AMP) * (1.0 - amp) - 1e-5;
        let scale_hi = (1.0 + SUN_PULSE_AMP) * (1.0 + amp) + 1e-5;
        for i in 0..150 {
            let t = i as f32 * tau * 1.5 / 150.0;
            let s = sun_pulse_scale_at(t);
            assert!(s.is_finite() && s > 0.0, "bad scale_at {s} at t={t}");
            assert!(
                (scale_lo..=scale_hi).contains(&s),
                "scale_at {s} out of bounds at t={t}"
            );
            let tint = sun_pulse_tint_at(t);
            for ch in 0..3 {
                let lo = SUN_TINT_NEUTRAL_RGB[ch].min(SUN_TINT_WARM_RGB[ch]) * (1.0 - amp) - 1e-5;
                let hi = SUN_TINT_NEUTRAL_RGB[ch].max(SUN_TINT_WARM_RGB[ch]) * (1.0 + amp) + 1e-5;
                assert!(
                    tint[ch].is_finite() && tint[ch] > 0.0,
                    "bad tint_at channel {ch} at t={t}"
                );
                assert!(
                    (lo..=hi).contains(&tint[ch]),
                    "tint_at channel {ch} value {} out of bounds at t={t}",
                    tint[ch]
                );
            }
            assert_eq!(s, sun_pulse_scale_at(t));
            assert_eq!(tint, sun_pulse_tint_at(t));
        }
        // Non-finite time falls back to rest scale and neutral tint.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(sun_pulse_scale_at(bad), 1.0);
            let tint = sun_pulse_tint_at(bad);
            for ch in 0..3 {
                assert!((tint[ch] - SUN_TINT_NEUTRAL_RGB[ch]).abs() < 1e-6);
            }
        }
        // At t = 0 both sines vanish, so the wrappers match the base pulse:
        // resting scale 1.0 and the base midpoint tint (neutral-to-warm lerp
        // at s = 0.5), not the trough neutral.
        assert!((sun_pulse_scale_at(0.0) - 1.0).abs() < 1e-6);
        let rest_tint = sun_pulse_tint_at(0.0);
        let base_mid = sun_pulse_tint(0.0);
        for ch in 0..3 {
            assert!(
                (rest_tint[ch] - base_mid[ch]).abs() < 1e-6,
                "tint_at(0) channel {ch} {} vs base {}",
                rest_tint[ch],
                base_mid[ch]
            );
        }
        // The quick flicker swings further from 1.0 than the slow base pulse
        // at the flicker's crest.
        assert!(
            (sun_glare_flicker(crest) - 1.0).abs() > (sun_pulse_scale(crest) - 1.0).abs(),
            "flicker contribution is not larger than the base pulse"
        );
    }

    #[test]
    fn sun_glare_warm_tint_at_warms_crest_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let amp = SUN_GLARE_WARM_AMP;
        let rate = SUN_GLARE_FLICKER_RAD_PER_S;
        assert!((amp - 0.12).abs() < 1e-6, "amp {amp}");
        assert!((rate - 4.3).abs() < 1e-6, "rate {rate}");
        assert!(amp > 0.0 && amp <= 0.5, "amp out of range: {amp}");
        assert!(rate > 0.0, "rate must be positive: {rate}");
        let weights = [1.0f32, 0.5, 0.15];
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        // Non-finite time returns the exact sun_pulse_tint_at fallback.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = sun_glare_warm_tint_at(bad);
            let fallback = sun_pulse_tint_at(bad);
            for c in 0..3 {
                assert!(
                    (got[c] - fallback[c]).abs() < 1e-6,
                    "non-finite t channel {c}: {} vs {}",
                    got[c],
                    fallback[c]
                );
            }
        }
        // Trough: no warm boost, matches the base tint.
        let at_trough = sun_glare_warm_tint_at(trough_t);
        let trough_base = sun_pulse_tint_at(trough_t);
        for c in 0..3 {
            assert!(
                (at_trough[c] - trough_base[c]).abs() < 1e-5,
                "trough channel {c}: {} vs {}",
                at_trough[c],
                trough_base[c]
            );
        }
        // Crest: red gains amp, green half, blue 15%.
        let base = sun_pulse_tint_at(crest_t);
        let got = sun_glare_warm_tint_at(crest_t);
        for c in 0..3 {
            let want = base[c] + amp * weights[c];
            assert!(
                (got[c] - want).abs() < 1e-5,
                "crest channel {c}: {} vs {want}",
                got[c]
            );
        }
        assert!(
            got[0] - base[0] > got[1] - base[1],
            "red increment must exceed green"
        );
        assert!(
            got[1] - base[1] > got[2] - base[2],
            "green increment must exceed blue"
        );
        // t = 0: s = 0.5, half of the warm boost.
        let base0 = sun_pulse_tint_at(0.0);
        let got0 = sun_glare_warm_tint_at(0.0);
        for c in 0..3 {
            let want = base0[c] + amp * 0.5 * weights[c];
            assert!(
                (got0[c] - want).abs() < 1e-5,
                "t=0 channel {c}: {} vs {want}",
                got0[c]
            );
        }
        // Full-period sweep: bounded between base and base + boost, finite,
        // positive, deterministic.
        for i in 0..120 {
            let t = (TAU / rate) * i as f32 / 119.0;
            let tint = sun_glare_warm_tint_at(t);
            let repeat = sun_glare_warm_tint_at(t);
            let base = sun_pulse_tint_at(t);
            for c in 0..3 {
                assert!(
                    tint[c].is_finite() && tint[c] > 0.0,
                    "bad channel {c} at t={t}: {}",
                    tint[c]
                );
                assert!(
                    tint[c] >= base[c] - 1e-5,
                    "channel {c} below base at t={t}: {} vs {}",
                    tint[c],
                    base[c]
                );
                assert!(
                    tint[c] <= base[c] + amp * weights[c] + 1e-5,
                    "channel {c} above bound at t={t}: {}",
                    tint[c]
                );
                assert_eq!(tint[c].to_bits(), repeat[c].to_bits());
            }
        }
    }

    #[test]
    fn sun_glare_warm_tint_at_periodic_and_deterministic() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let amp = SUN_GLARE_WARM_AMP;
        let rate = SUN_GLARE_FLICKER_RAD_PER_S;
        let period = TAU / rate;
        // The full tint also carries the slower base pulse, so the additive
        // warm shift itself is what repeats with the flicker period.
        for t in [0.0f32, 0.31, 0.77, 1.5] {
            let got = sun_glare_warm_tint_at(t);
            let repeat = sun_glare_warm_tint_at(t);
            let shifted = sun_glare_warm_tint_at(t + period);
            let base = sun_pulse_tint_at(t);
            let base_shifted = sun_pulse_tint_at(t + period);
            for c in 0..3 {
                let inc = got[c] - base[c];
                let inc_shifted = shifted[c] - base_shifted[c];
                assert!(
                    (inc - inc_shifted).abs() < 1e-4,
                    "warm shift not periodic at t={t} channel {c}: {inc} vs {inc_shifted}"
                );
                assert!(
                    inc >= -1e-6,
                    "negative increment at t={t} channel {c}: {inc}"
                );
                assert_eq!(got[c].to_bits(), repeat[c].to_bits());
            }
            let red_inc = got[0] - base[0];
            assert!(
                red_inc <= amp + 1e-5,
                "red increment {red_inc} exceeds amp {amp} at t={t}"
            );
        }
        // The warm shift itself is periodic.
        let shift_a = sun_glare_warm_tint_at(0.31)[0] - sun_pulse_tint_at(0.31)[0];
        let shift_b =
            sun_glare_warm_tint_at(0.31 + period)[0] - sun_pulse_tint_at(0.31 + period)[0];
        assert!(
            (shift_a - shift_b).abs() < 1e-4,
            "warm shift not periodic: {shift_a} vs {shift_b}"
        );
        // Two crests one full period apart carry the same warm shift.
        let crest_a = sun_glare_warm_tint_at(FRAC_PI_2 / rate);
        let crest_base_a = sun_pulse_tint_at(FRAC_PI_2 / rate);
        let crest_b = sun_glare_warm_tint_at(FRAC_PI_2 / rate + period);
        let crest_base_b = sun_pulse_tint_at(FRAC_PI_2 / rate + period);
        for c in 0..3 {
            let shift_crest_a = crest_a[c] - crest_base_a[c];
            let shift_crest_b = crest_b[c] - crest_base_b[c];
            assert!(
                (shift_crest_a - shift_crest_b).abs() < 1e-4,
                "crest channel {c} shift not periodic: {shift_crest_a} vs {shift_crest_b}"
            );
        }
        // Sweep two full periods: finite, deterministic, bounded.
        let mut max_red = f32::MIN;
        let mut min_red = f32::MAX;
        for i in 0..60 {
            let t = (2.0 * TAU / rate) * i as f32 / 59.0;
            let tint = sun_glare_warm_tint_at(t);
            let repeat = sun_glare_warm_tint_at(t);
            let base = sun_pulse_tint_at(t);
            for c in 0..3 {
                assert!(tint[c].is_finite(), "non-finite channel {c} at t={t}");
                assert_eq!(tint[c].to_bits(), repeat[c].to_bits());
            }
            let red_inc = tint[0] - base[0];
            max_red = max_red.max(red_inc);
            min_red = min_red.min(red_inc);
        }
        // Exact trough and crest are reachable within the period.
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let crest_inc = sun_glare_warm_tint_at(crest_t)[0] - sun_pulse_tint_at(crest_t)[0];
        let trough_inc = sun_glare_warm_tint_at(trough_t)[0] - sun_pulse_tint_at(trough_t)[0];
        max_red = max_red.max(crest_inc);
        min_red = min_red.min(trough_inc);
        assert!(
            (max_red - amp).abs() < 1e-4,
            "max red increment {max_red} vs amp {amp}"
        );
        assert!(
            min_red.abs() < 1e-4,
            "min red increment {min_red} not near zero"
        );
    }

    #[test]
    fn sun_pulse_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};
        let t_crest = FRAC_PI_2 / SUN_PULSE_RATE;
        let t_trough = 3.0 * FRAC_PI_2 / SUN_PULSE_RATE;
        let t_cross = PI / SUN_PULSE_RATE;
        // Eased weight stays in 0..=1 and hits 1/0/0.5 at the legacy peaks
        // and zero crossings.
        for (t, want) in [
            (t_crest, 1.0f32),
            (t_trough, 0.0f32),
            (0.0f32, 0.5f32),
            (t_cross, 0.5f32),
        ] {
            let e = sun_breath_weight_eased(t);
            assert!(
                e.is_finite() && (0.0..=1.0).contains(&e),
                "weight {e} at t={t}"
            );
            assert!((e - want).abs() < 1e-5, "weight {e} vs {want} at t={t}");
        }
        // Scale parity at crest, trough and t = 0 (resting scale 1.0).
        for t in [t_crest, t_trough, 0.0] {
            let eased = sun_pulse_scale_eased(t);
            let raw = sun_pulse_scale(t);
            assert!(
                (eased - raw).abs() < 1e-6,
                "scale parity at t={t}: {eased} vs {raw}"
            );
        }
        assert!((sun_pulse_scale_eased(0.0) - 1.0).abs() < 1e-6);
        // Tint parity at crest, trough and both zero crossings.
        for t in [t_crest, t_trough, 0.0, t_cross] {
            let eased = sun_pulse_tint_eased(t);
            let raw = sun_pulse_tint(t);
            for c in 0..3 {
                assert!(
                    (eased[c] - raw[c]).abs() < 1e-6,
                    "tint parity at t={t} channel {c}: {} vs {}",
                    eased[c],
                    raw[c]
                );
            }
        }
        // Shoulder: smoothstep pushes the weight above the raw sine weight, so
        // the eased scale and tint red move strictly closer to the crest.
        let t_shoulder = FRAC_PI_2 * 0.5 / SUN_PULSE_RATE;
        let raw_scale = sun_pulse_scale(t_shoulder);
        let eased_scale = sun_pulse_scale_eased(t_shoulder);
        let crest_scale = sun_pulse_scale_eased(t_crest);
        assert!(
            eased_scale > raw_scale,
            "eased shoulder {eased_scale} not above raw {raw_scale}"
        );
        assert!(
            (crest_scale - eased_scale) < (crest_scale - raw_scale),
            "eased shoulder not closer to crest"
        );
        let raw_tint = sun_pulse_tint(t_shoulder);
        let eased_tint = sun_pulse_tint_eased(t_shoulder);
        assert!(
            eased_tint[0] > raw_tint[0],
            "eased tint red {} not above raw {}",
            eased_tint[0],
            raw_tint[0]
        );
        assert!(
            eased_tint[0] <= SUN_TINT_WARM_RGB[0] + 1e-6,
            "eased tint red {} above warm {}",
            eased_tint[0],
            SUN_TINT_WARM_RGB[0]
        );
        // Non-finite time falls back to midpoint weight, rest scale and
        // exact neutral tint.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(sun_breath_weight_eased(bad), 0.5);
            assert_eq!(sun_pulse_scale_eased(bad), 1.0);
            assert_eq!(sun_pulse_tint_eased(bad), SUN_TINT_NEUTRAL_RGB);
            assert_eq!(sun_pulse_scale_at_eased(bad), 1.0);
            assert_eq!(sun_glare_warm_tint_at_eased(bad), SUN_TINT_NEUTRAL_RGB);
        }
        // Sweep: bounded, finite, ordered, deterministic.
        let lo = 1.0 - SUN_PULSE_AMP - 1e-6;
        let hi = 1.0 + SUN_PULSE_AMP + 1e-6;
        let period = TAU / SUN_PULSE_RATE;
        for i in 0..=200 {
            let t = period * i as f32 / 50.0;
            assert!((0.0..=1.0).contains(&sun_breath_weight_eased(t)));
            let s = sun_pulse_scale_eased(t);
            assert!(s.is_finite(), "non-finite scale {s} at t={t}");
            assert!((lo..=hi).contains(&s), "scale {s} out of bounds at t={t}");
            let tint = sun_pulse_tint_eased(t);
            for c in 0..3 {
                let ch_lo = SUN_TINT_NEUTRAL_RGB[c].min(SUN_TINT_WARM_RGB[c]) - 1e-6;
                let ch_hi = SUN_TINT_NEUTRAL_RGB[c].max(SUN_TINT_WARM_RGB[c]) + 1e-6;
                assert!(tint[c].is_finite(), "non-finite tint channel {c} at t={t}");
                assert!(
                    (ch_lo..=ch_hi).contains(&tint[c]),
                    "tint channel {c} {} out of bounds at t={t}",
                    tint[c]
                );
            }
            assert!(
                tint[0] >= tint[1] && tint[1] >= tint[2],
                "tint not r>=g>=b at t={t}"
            );
            assert_eq!(s, sun_pulse_scale_eased(t));
            assert_eq!(tint, sun_pulse_tint_eased(t));
        }
    }

    #[test]
    fn sun_glare_warm_tint_at_eased_layers_flicker_and_warm_shift() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        // t = 0: eased slow weight 0.5 -> tint [1.03, 1.0, 0.93]; flicker
        // 1.0; warm boost k = 0.06 -> [1.03 + 0.06, 1.0 + 0.03, 0.93 + 0.009].
        let got0 = sun_glare_warm_tint_at_eased(0.0);
        let want0 = [1.09f32, 1.03, 0.939];
        for c in 0..3 {
            assert!(
                (got0[c] - want0[c]).abs() < 1e-5,
                "t=0 channel {c}: {} vs {}",
                got0[c],
                want0[c]
            );
        }
        // Flicker crest: warm boost is at max, additive deltas match
        // SUN_GLARE_WARM_AMP * [1.0, 0.5, 0.15].
        let t_flick_crest = FRAC_PI_2 / SUN_GLARE_FLICKER_RAD_PER_S;
        let f_crest = sun_glare_flicker(t_flick_crest);
        let base_crest = sun_pulse_tint_eased(t_flick_crest);
        let got_crest = sun_glare_warm_tint_at_eased(t_flick_crest);
        assert!(
            got_crest[0] > base_crest[0] * f_crest,
            "warm boost missing at flicker crest"
        );
        let weights = [1.0f32, 0.5, 0.15];
        for c in 0..3 {
            let delta = got_crest[c] - base_crest[c] * f_crest;
            let want = SUN_GLARE_WARM_AMP * weights[c];
            assert!(
                (delta - want).abs() < 1e-5,
                "crest delta channel {c}: {delta} vs {want}"
            );
        }
        // Flicker trough: warm delta is ~0, channels equal eased base * flicker.
        let t_flick_trough = 3.0 * FRAC_PI_2 / SUN_GLARE_FLICKER_RAD_PER_S;
        let f_trough = sun_glare_flicker(t_flick_trough);
        let base_trough = sun_pulse_tint_eased(t_flick_trough);
        let got_trough = sun_glare_warm_tint_at_eased(t_flick_trough);
        for c in 0..3 {
            assert!(
                (got_trough[c] - base_trough[c] * f_trough).abs() < 1e-5,
                "trough channel {c}: {} vs {}",
                got_trough[c],
                base_trough[c] * f_trough
            );
        }
        // Sweep: finite positive, ordered, deterministic.
        let period = TAU / SUN_GLARE_FLICKER_RAD_PER_S;
        for i in 0..=50 {
            let t = period * 3.0 * i as f32 / 50.0;
            let got = sun_glare_warm_tint_at_eased(t);
            let repeat = sun_glare_warm_tint_at_eased(t);
            for c in 0..3 {
                assert!(
                    got[c].is_finite() && got[c] > 0.0,
                    "bad channel {c} at t={t}"
                );
                assert_eq!(got[c].to_bits(), repeat[c].to_bits());
            }
            assert!(got[0] >= got[1] && got[1] >= got[2], "not r>=g>=b at t={t}");
        }
    }

    #[test]
    fn sun_pulse_eased_composed_scale_stays_in_bounds() {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};
        let lo = (1.0 - SUN_PULSE_AMP) * (1.0 - SUN_GLARE_FLICKER_AMP) - 1e-5;
        let hi = (1.0 + SUN_PULSE_AMP) * (1.0 + SUN_GLARE_FLICKER_AMP) + 1e-5;
        let period = TAU / SUN_PULSE_RATE;
        for i in 0..=120 {
            let t = period * i as f32 / 30.0;
            let s = sun_pulse_scale_at_eased(t);
            assert!(s.is_finite() && s > 0.0, "bad composed scale {s} at t={t}");
            assert!(
                (lo..=hi).contains(&s),
                "composed scale {s} out of bounds at t={t}"
            );
            assert_eq!(s, sun_pulse_scale_at_eased(t));
        }
        // t = 0: both sines vanish, resting scale 1.0.
        assert!(
            (sun_pulse_scale_at_eased(0.0) - sun_glare_flicker(0.0) * sun_pulse_scale_eased(0.0))
                .abs()
                < 1e-6
        );
        assert!((sun_pulse_scale_at_eased(0.0) - 1.0).abs() < 1e-6);
        // Crest and trough of the slow pulse: eased and legacy amplitudes agree.
        let t_crest = FRAC_PI_2 / SUN_PULSE_RATE;
        let t_trough = 3.0 * FRAC_PI_2 / SUN_PULSE_RATE;
        for t in [t_crest, t_trough] {
            assert!(
                (sun_pulse_scale_at_eased(t) - sun_pulse_scale_at(t)).abs() < 1e-6,
                "composed parity at t={t}"
            );
        }
        // Shoulder with positive flicker: eased composed scale exceeds legacy.
        let t_shoulder = (PI * 0.25) / SUN_PULSE_RATE;
        assert!(sun_glare_flicker(t_shoulder) > 0.0);
        assert!(
            sun_pulse_scale_at_eased(t_shoulder) > sun_pulse_scale_at(t_shoulder),
            "eased composed shoulder not above legacy"
        );
    }

    #[test]
    fn high_cloud_alpha_is_bounded_periodic_and_safe() {
        assert_eq!(HIGH_CLOUD_BREATH_MIN_ALPHA, 0.72);
        assert_eq!(HIGH_CLOUD_BREATH_RAD_PER_S, 0.6);
        assert!(HIGH_CLOUD_BREATH_RAD_PER_S > 0.0 && HIGH_CLOUD_BREATH_RAD_PER_S.is_finite());
        // Non-finite time falls back to resting full opacity exactly.
        assert_eq!(high_cloud_alpha(f32::NAN), 1.0);
        assert_eq!(high_cloud_alpha(f32::INFINITY), 1.0);
        assert_eq!(high_cloud_alpha(f32::NEG_INFINITY), 1.0);
        // Crest and trough of the sine.
        let crest = std::f32::consts::FRAC_PI_2 / HIGH_CLOUD_BREATH_RAD_PER_S;
        let trough = 1.5 * std::f32::consts::PI / HIGH_CLOUD_BREATH_RAD_PER_S;
        assert!((high_cloud_alpha(crest) - 1.0).abs() < 1e-5);
        assert!((high_cloud_alpha(trough) - HIGH_CLOUD_BREATH_MIN_ALPHA).abs() < 1e-5);
        // t = 0 sits at the midpoint of the breath range.
        let mid = (HIGH_CLOUD_BREATH_MIN_ALPHA + 1.0) * 0.5;
        assert!((high_cloud_alpha(0.0) - mid).abs() < 1e-5);
        // One full period returns the same alpha.
        let period = std::f32::consts::TAU / HIGH_CLOUD_BREATH_RAD_PER_S;
        assert!((high_cloud_alpha(period) - high_cloud_alpha(0.0)).abs() < 1e-4);
        assert!(
            (high_cloud_alpha(1.3 * period) - high_cloud_alpha(1.3 * period + period)).abs() < 1e-4
        );
        // Sweep: finite, bounded, deterministic, and actually varies.
        let lo = HIGH_CLOUD_BREATH_MIN_ALPHA - 1e-5;
        let hi = 1.0 + 1e-5;
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let a = high_cloud_alpha(t);
            assert!(a.is_finite(), "non-finite alpha {a} at t={t}");
            assert!((lo..=hi).contains(&a), "alpha {a} out of bounds at t={t}");
            min = min.min(a);
            max = max.max(a);
            assert_eq!(a, high_cloud_alpha(t));
        }
        assert!(
            min < HIGH_CLOUD_BREATH_MIN_ALPHA + 0.05,
            "breath never dips: min={min}"
        );
        assert!(max > 0.99, "breath never rises to full opacity: max={max}");
    }

    #[test]
    fn high_cloud_tint_breathes_warm_with_alpha() {
        let neutral = HIGH_CLOUD_TINT_NEUTRAL_RGB;
        let warm = HIGH_CLOUD_TINT_WARM_RGB;
        // Non-finite time returns the neutral tint exactly.
        assert_eq!(high_cloud_tint(f32::NAN), neutral);
        assert_eq!(high_cloud_tint(f32::INFINITY), neutral);
        assert_eq!(high_cloud_tint(f32::NEG_INFINITY), neutral);
        // Crest and trough of the sine.
        let crest = std::f32::consts::FRAC_PI_2 / HIGH_CLOUD_BREATH_RAD_PER_S;
        let trough = 3.0 * std::f32::consts::FRAC_PI_2 / HIGH_CLOUD_BREATH_RAD_PER_S;
        for i in 0..3 {
            assert!((high_cloud_tint(crest)[i] - warm[i]).abs() < 1e-4);
            assert!((high_cloud_tint(trough)[i] - neutral[i]).abs() < 1e-4);
        }
        // Sweep: finite, bounded, warm-ordered, synced with the alpha
        // breath, deterministic, and monotone in brightness with alpha.
        let mut samples = Vec::with_capacity(200);
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let tint = high_cloud_tint(t);
            let s = (high_cloud_alpha(t) - HIGH_CLOUD_BREATH_MIN_ALPHA)
                / (1.0 - HIGH_CLOUD_BREATH_MIN_ALPHA);
            for c in 0..3 {
                let lo = neutral[c].min(warm[c]) - 1e-5;
                let hi = neutral[c].max(warm[c]) + 1e-5;
                assert!(tint[c].is_finite(), "non-finite tint at t={t}");
                assert!(
                    (lo..=hi).contains(&tint[c]),
                    "tint channel {c} out of bounds at t={t}: {}",
                    tint[c]
                );
                let expected = neutral[c] + (warm[c] - neutral[c]) * s;
                assert!(
                    (tint[c] - expected).abs() < 1e-4,
                    "tint channel {c} out of sync with alpha at t={t}: {} vs {expected}",
                    tint[c]
                );
            }
            assert!(tint[0] >= tint[1] - 1e-6 && tint[1] >= tint[2] - 1e-6);
            assert_eq!(tint, high_cloud_tint(t));
            samples.push((high_cloud_alpha(t), tint[0]));
        }
        let mut ordered_pairs = 0usize;
        for &(a_alpha, a_red) in &samples {
            for &(b_alpha, b_red) in &samples {
                if a_alpha > b_alpha + 1e-4 {
                    assert!(
                        a_red > b_red,
                        "red tint not monotone with alpha: {a_red} vs {b_red}"
                    );
                    ordered_pairs += 1;
                }
            }
        }
        assert!(ordered_pairs > 0, "sweep produced no ordered alpha pairs");
    }

    #[test]
    fn high_cloud_tint_constants_and_periodicity() {
        let neutral = HIGH_CLOUD_TINT_NEUTRAL_RGB;
        let warm = HIGH_CLOUD_TINT_WARM_RGB;
        assert_eq!(neutral, [1.0, 1.0, 1.0]);
        for c in warm {
            assert!(c.is_finite() && c > 0.0);
        }
        assert!(warm[0] > warm[1] && warm[1] > warm[2]);
        assert!(warm[0] > 1.0, "warm tint should brighten red");
        assert!(warm[2] >= 0.9, "blue tint should stay subtle");
        let period = std::f32::consts::TAU / HIGH_CLOUD_BREATH_RAD_PER_S;
        for t in [0.0, 0.4, 1.7, 4.2] {
            let a = high_cloud_tint(t);
            let b = high_cloud_tint(t + period);
            for i in 0..3 {
                assert!(
                    (a[i] - b[i]).abs() < 1e-4,
                    "tint not periodic at t={t}, channel {i}: {} vs {}",
                    a[i],
                    b[i]
                );
            }
            assert_eq!(a, high_cloud_tint(t));
        }
    }

    #[test]
    fn low_cloud_tint_breathes_warm_bounded_and_safe() {
        let neutral = LOW_CLOUD_TINT_NEUTRAL_RGB;
        let warm = LOW_CLOUD_TINT_WARM_RGB;
        let high_warm = HIGH_CLOUD_TINT_WARM_RGB;
        // Non-finite time returns the neutral tint.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let tint = low_cloud_tint(bad);
            for i in 0..3 {
                assert!(
                    (tint[i] - neutral[i]).abs() < 1e-6,
                    "non-finite t={bad} should give neutral tint, got {tint:?}"
                );
            }
        }
        // Trough, crest and t = 0 of the sine.
        let trough = 1.5 * std::f32::consts::PI / LOW_CLOUD_TINT_RAD_PER_S;
        let crest = 0.5 * std::f32::consts::PI / LOW_CLOUD_TINT_RAD_PER_S;
        for i in 0..3 {
            assert!((low_cloud_tint(trough)[i] - neutral[i]).abs() < 1e-4);
            assert!((low_cloud_tint(crest)[i] - warm[i]).abs() < 1e-4);
            let mid = (neutral[i] + warm[i]) * 0.5;
            assert!(
                (low_cloud_tint(0.0)[i] - mid).abs() < 1e-4,
                "t=0 should sit at the per-channel midpoint for channel {i}"
            );
        }
        // Sweep two full cycles: finite, bounded, warm-ordered and
        // deterministic.
        for i in 0..120 {
            let t = i as f32 * (4.0 * std::f32::consts::PI / LOW_CLOUD_TINT_RAD_PER_S) / 120.0;
            let tint = low_cloud_tint(t);
            for c in 0..3 {
                let lo = neutral[c].min(warm[c]) - 1e-5;
                let hi = neutral[c].max(warm[c]) + 1e-5;
                assert!(tint[c].is_finite(), "non-finite tint at t={t}");
                assert!(
                    (lo..=hi).contains(&tint[c]),
                    "tint channel {c} out of bounds at t={t}: {}",
                    tint[c]
                );
            }
            assert!(
                tint[0] >= tint[1] - 1e-6 && tint[1] >= tint[2] - 1e-6,
                "tint not r >= g >= b at t={t}: {tint:?}"
            );
            assert_eq!(tint, low_cloud_tint(t));
        }
        // Periodic with the low-layer breath period.
        let period = std::f32::consts::TAU / LOW_CLOUD_TINT_RAD_PER_S;
        for t in [0.0f32, 0.4, 1.7, 3.9] {
            let a = low_cloud_tint(t);
            let b = low_cloud_tint(t + period);
            for i in 0..3 {
                assert!(
                    (a[i] - b[i]).abs() < 1e-3,
                    "tint not periodic at t={t}, channel {i}: {} vs {}",
                    a[i],
                    b[i]
                );
            }
        }
        // The warm crest is warmer and stronger than neutral, and
        // distinct from the high layer's warm tint.
        assert!(warm[0] > neutral[0], "warm tint should brighten red");
        assert!(warm[2] < neutral[2], "warm tint should cool blue");
        assert!(
            (warm[0] - high_warm[0]).abs() > 1e-6 || (warm[2] - high_warm[2]).abs() > 1e-6,
            "low warm tint should differ from high warm tint"
        );
    }

    #[test]
    fn low_cloud_tint_constants_and_periodicity() {
        let neutral = LOW_CLOUD_TINT_NEUTRAL_RGB;
        let warm = LOW_CLOUD_TINT_WARM_RGB;
        let high_warm = HIGH_CLOUD_TINT_WARM_RGB;
        let rate = LOW_CLOUD_TINT_RAD_PER_S;
        for i in 0..3 {
            assert!((neutral[i] - [1.0f32, 1.0, 1.0][i]).abs() < 1e-6);
            assert!((warm[i] - [1.05f32, 0.99, 0.90][i]).abs() < 1e-6);
        }
        assert!(warm[0] > warm[1] && warm[1] > warm[2]);
        assert!((rate - 0.45).abs() < 1e-6);
        let low_period = std::f32::consts::TAU / rate;
        let high_period = std::f32::consts::TAU / HIGH_CLOUD_BREATH_RAD_PER_S;
        assert!(
            low_period > high_period,
            "low cloud breath should be slower than high clouds: {low_period} vs {high_period}"
        );
        assert!(warm[0] > neutral[0]);
        assert!(warm[2] < neutral[2]);
        assert!(
            (warm[0] - high_warm[0]).abs() > 1e-6 || (warm[2] - high_warm[2]).abs() > 1e-6,
            "low warm tint should differ from high warm tint"
        );
        // Sweep 1.5 periods: finite, bounded, warm-ordered.
        for i in 0..90 {
            let t = i as f32 * (1.5 * low_period) / 90.0;
            let tint = low_cloud_tint(t);
            for c in 0..3 {
                let lo = neutral[c].min(warm[c]) - 1e-5;
                let hi = neutral[c].max(warm[c]) + 1e-5;
                assert!(tint[c].is_finite(), "non-finite tint at t={t}");
                assert!(
                    (lo..=hi).contains(&tint[c]),
                    "tint channel {c} out of bounds at t={t}: {}",
                    tint[c]
                );
            }
            assert!(tint[0] >= tint[1] - 1e-6 && tint[1] >= tint[2] - 1e-6);
        }
    }

    #[test]
    fn low_cloud_alpha_breathes_bounded_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let min_a = LOW_CLOUD_BREATH_MIN_ALPHA;
        let rate = LOW_CLOUD_TINT_RAD_PER_S;
        let neutral = LOW_CLOUD_TINT_NEUTRAL_RGB;
        let warm = LOW_CLOUD_TINT_WARM_RGB;
        assert!(
            (min_a - 0.90).abs() < 1e-6,
            "trough alpha should be 0.90, got {min_a}"
        );
        assert!(
            (rate - 0.45).abs() < 1e-6,
            "breath rate should be 0.45 rad/s, got {rate}"
        );
        assert!(min_a > 0.5 && min_a < 1.0);
        assert!(rate > 0.0);
        // Non-finite time rests at full opacity.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                low_cloud_alpha(bad),
                1.0,
                "non-finite t={bad} should rest at alpha 1.0"
            );
        }
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let at_crest = low_cloud_alpha(crest_t);
        let at_trough = low_cloud_alpha(trough_t);
        let at_zero = low_cloud_alpha(0.0);
        assert!(
            (at_crest - 1.0).abs() < 1e-5,
            "crest alpha should be 1.0, got {at_crest}"
        );
        assert!(
            (at_trough - min_a).abs() < 1e-5,
            "trough alpha should be {min_a}, got {at_trough}"
        );
        assert!(
            (at_zero - (min_a + (1.0 - min_a) * 0.5)).abs() < 1e-5,
            "t=0 alpha should be the midpoint, got {at_zero}"
        );
        // Alpha breath shares the tint breath's phase.
        let crest_tint = low_cloud_tint(crest_t);
        let trough_tint = low_cloud_tint(trough_t);
        for c in 0..3 {
            assert!(
                (crest_tint[c] - warm[c]).abs() < 1e-5,
                "crest tint channel {c} should be warm: {}",
                crest_tint[c]
            );
            assert!(
                (trough_tint[c] - neutral[c]).abs() < 1e-5,
                "trough tint channel {c} should be neutral: {}",
                trough_tint[c]
            );
        }
        assert!((low_cloud_alpha(crest_t) - 1.0).abs() < 1e-5);
        assert!((low_cloud_alpha(trough_t) - min_a).abs() < 1e-5);
        // Sweep one full period: finite, bounded, positive, deterministic.
        let lo = min_a - 1e-5;
        let hi = 1.0 + 1e-5;
        for i in 0..120 {
            let t = (TAU / rate) * i as f32 / 119.0;
            let a = low_cloud_alpha(t);
            assert!(a.is_finite(), "non-finite alpha at t={t}: {a}");
            assert!((lo..=hi).contains(&a), "alpha out of bounds at t={t}: {a}");
            assert!(a > 0.0, "alpha must stay positive at t={t}: {a}");
            assert_eq!(a.to_bits(), low_cloud_alpha(t).to_bits());
        }
    }

    #[test]
    fn low_cloud_alpha_periodic_and_never_vanishes() {
        use std::f32::consts::TAU;
        let rate = LOW_CLOUD_TINT_RAD_PER_S;
        let min_a = LOW_CLOUD_BREATH_MIN_ALPHA;
        let period = TAU / rate;
        for t in [0.0f32, 0.31, 1.2, 2.7] {
            let a = low_cloud_alpha(t);
            let b = low_cloud_alpha(t + period);
            assert!(
                (a - b).abs() < 1e-4,
                "alpha not periodic at t={t}: {a} vs {b}"
            );
            assert_eq!(a.to_bits(), low_cloud_alpha(t).to_bits());
            assert_eq!(b.to_bits(), low_cloud_alpha(t + period).to_bits());
        }
        // Sweep two full periods: reaches both extremes, never vanishes.
        let mut max_a = f32::NEG_INFINITY;
        let mut min_seen = f32::INFINITY;
        for i in 0..100 {
            let t = (2.0 * TAU / rate) * i as f32 / 99.0;
            let a = low_cloud_alpha(t);
            assert!(a.is_finite(), "non-finite alpha at t={t}: {a}");
            assert!(a >= min_a - 1e-5, "alpha below trough at t={t}: {a}");
            assert!(a <= 1.0 + 1e-5, "alpha above peak at t={t}: {a}");
            assert!(a >= 0.89, "alpha must never drop below 0.89 at t={t}: {a}");
            assert_eq!(a.to_bits(), low_cloud_alpha(t).to_bits());
            max_a = max_a.max(a);
            min_seen = min_seen.min(a);
        }
        assert!(
            max_a >= 1.0 - 1e-3,
            "sweep should reach near the peak, max was {max_a}"
        );
        assert!(
            min_seen <= min_a + 1e-3,
            "sweep should reach near the trough, min was {min_seen}"
        );
        assert!(min_seen >= 0.89);
    }

    #[test]
    fn sky_dome_tint_bounded_periodic_and_guards() {
        let rate = SKY_DOME_BREATH_RAD_PER_S;
        let cool = SKY_DOME_TINT_COOL_RGB;
        let warm = SKY_DOME_TINT_WARM_RGB;
        assert!(
            (rate - 0.23).abs() < 1e-6,
            "dome breath rate should be 0.23 rad/s, got {rate}"
        );
        for i in 0..3 {
            let mid = (cool[i] + warm[i]) * 0.5;
            assert!(
                (mid - 1.0).abs() < 1e-6,
                "cool/warm midpoint channel {i} should be 1.0, got {mid}"
            );
        }
        // Non-finite time returns the exact neutral rest tint.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                sky_dome_tint(bad),
                [1.0, 1.0, 1.0],
                "non-finite t={bad} should rest at neutral white"
            );
        }
        // t = 0 sits at the neutral midpoint of the sine.
        let at_zero = sky_dome_tint(0.0);
        for (i, &v) in at_zero.iter().enumerate() {
            assert!(
                (v - 1.0).abs() < 1e-6,
                "t=0 channel {i} should be 1.0, got {v}"
            );
        }
        // Crest and trough of the sine.
        let crest_t = PI / (2.0 * rate);
        let trough_t = 3.0 * PI / (2.0 * rate);
        let at_crest = sky_dome_tint(crest_t);
        let at_trough = sky_dome_tint(trough_t);
        for i in 0..3 {
            assert!(
                (at_crest[i] - warm[i]).abs() < 1e-6,
                "crest channel {i} should be warm {}, got {}",
                warm[i],
                at_crest[i]
            );
            assert!(
                (at_trough[i] - cool[i]).abs() < 1e-6,
                "trough channel {i} should be cool {}, got {}",
                cool[i],
                at_trough[i]
            );
        }
        // Periodic with period TAU / rate.
        let period = TAU / rate;
        let shifted = sky_dome_tint(1.7 + period);
        let base = sky_dome_tint(1.7);
        for i in 0..3 {
            assert!(
                (shifted[i] - base[i]).abs() < 1e-5,
                "tint not periodic, channel {i}: {} vs {}",
                shifted[i],
                base[i]
            );
        }
        // 100-sample sweep: finite, bounded per channel, blue fixed at 1.0.
        for i in 0..100 {
            let t = i as f32 * 0.1;
            let tint = sky_dome_tint(t);
            for (c, &v) in tint.iter().enumerate() {
                let lo = cool[c].min(warm[c]) - 1e-5;
                let hi = cool[c].max(warm[c]) + 1e-5;
                assert!(v.is_finite(), "non-finite tint at t={t}");
                assert!(
                    (lo..=hi).contains(&v),
                    "tint channel {c} out of bounds at t={t}: {v}"
                );
            }
            assert!(
                (tint[2] - 1.0).abs() < 1e-6,
                "blue channel should stay 1.0 at t={t}: {}",
                tint[2]
            );
        }
        // Deterministic: repeated calls are bit-identical.
        assert_eq!(
            sky_dome_tint(0.73).map(f32::to_bits),
            sky_dome_tint(0.73).map(f32::to_bits)
        );
    }

    #[test]
    fn sky_dome_tint_midpoint_and_formula_match() {
        let rate = SKY_DOME_BREATH_RAD_PER_S;
        let cool = SKY_DOME_TINT_COOL_RGB;
        let warm = SKY_DOME_TINT_WARM_RGB;
        for t in [-2.0f32, -0.4, 0.0, 0.5, 1.7, 4.2, 9.0] {
            let s = 0.5 + 0.5 * (t * rate).sin();
            let tint = sky_dome_tint(t);
            for i in 0..3 {
                let expected = cool[i] + (warm[i] - cool[i]) * s;
                assert!(
                    (tint[i] - expected).abs() < 1e-6,
                    "channel {i} at t={t}: {} vs expected {expected}",
                    tint[i]
                );
            }
        }
        // 200-sample sweep: channels positive, in (0, 2), and each channel's
        // deviation from neutral bounded by the configured amplitudes.
        for i in 0..200 {
            let t = i as f32 * 0.15;
            let tint = sky_dome_tint(t);
            for (c, &v) in tint.iter().enumerate() {
                assert!(
                    v.is_finite() && v > 0.0,
                    "non-finite or non-positive channel {c} at t={t}: {v}"
                );
                assert!(
                    (0.0..=2.0).contains(&v),
                    "channel {c} out of [0, 2] at t={t}: {v}"
                );
            }
            assert!(
                (tint[0] - 1.0).abs() <= 0.015 + 1e-6,
                "red deviation too large at t={t}: {}",
                tint[0]
            );
            assert!(
                (tint[1] - 1.0).abs() <= 0.008 + 1e-6,
                "green deviation too large at t={t}: {}",
                tint[1]
            );
            assert!(
                (tint[2] - 1.0).abs() <= 1e-6,
                "blue deviation too large at t={t}: {}",
                tint[2]
            );
        }
        // Determinism at an arbitrary sample time.
        assert_eq!(
            sky_dome_tint(2.1).map(f32::to_bits),
            sky_dome_tint(2.1).map(f32::to_bits)
        );
    }

    #[test]
    fn high_cloud_breath_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        let rate = HIGH_CLOUD_BREATH_RAD_PER_S;
        let neutral = HIGH_CLOUD_TINT_NEUTRAL_RGB;
        let warm = HIGH_CLOUD_TINT_WARM_RGB;
        let min_a = HIGH_CLOUD_BREATH_MIN_ALPHA;
        let crest = PI / 2.0 / rate;
        let trough = 3.0 * PI / 2.0 / rate;
        let crossings = [0.0f32, PI / rate];

        // Parity with the legacy raw helpers at crest, trough and crossings.
        for t in [crest, trough, crossings[0], crossings[1]] {
            let alpha = high_cloud_alpha_eased(t);
            let raw_alpha = high_cloud_alpha(t);
            assert!(
                (alpha - raw_alpha).abs() < 1e-5,
                "alpha parity at t={t}: {alpha} vs {raw_alpha}"
            );
            let tint = high_cloud_tint_eased(t);
            let raw_tint = high_cloud_tint(t);
            for c in 0..3 {
                assert!(
                    (tint[c] - raw_tint[c]).abs() < 1e-5,
                    "tint parity at t={t} channel {c}: {} vs {}",
                    tint[c],
                    raw_tint[c]
                );
            }
            assert_eq!(alpha, high_cloud_alpha_eased(t));
            assert_eq!(tint, high_cloud_tint_eased(t));
        }

        // Crest is full opacity and warm; trough is trough alpha and neutral:
        // alpha and tint breathe in phase (both at max/min together).
        let crest_alpha = high_cloud_alpha_eased(crest);
        let trough_alpha = high_cloud_alpha_eased(trough);
        assert!(
            (crest_alpha - 1.0).abs() < 1e-5,
            "crest alpha {crest_alpha}"
        );
        assert!(
            (trough_alpha - min_a).abs() < 1e-5,
            "trough alpha {trough_alpha}"
        );
        let crest_tint = high_cloud_tint_eased(crest);
        let trough_tint = high_cloud_tint_eased(trough);
        for c in 0..3 {
            assert!(
                (crest_tint[c] - warm[c]).abs() < 1e-5,
                "crest tint channel {c} should be warm: {}",
                crest_tint[c]
            );
            assert!(
                (trough_tint[c] - neutral[c]).abs() < 1e-5,
                "trough tint channel {c} should be neutral: {}",
                trough_tint[c]
            );
        }

        // t = 0 sits at the midpoint of the breath range.
        let mid = (min_a + 1.0) * 0.5;
        assert!((high_cloud_alpha_eased(0.0) - mid).abs() < 1e-5);
        let zero_tint = high_cloud_tint_eased(0.0);
        let mid_tint = [1.03f32, 1.005, 0.97];
        for c in 0..3 {
            assert!(
                (zero_tint[c] - mid_tint[c]).abs() < 1e-5,
                "t=0 tint channel {c} midpoint mismatch: {} vs {}",
                zero_tint[c],
                mid_tint[c]
            );
        }

        // Upper shoulder: eased weight is above the raw weight, so alpha is
        // brighter and each tint channel moves closer to warm without
        // overshooting it.
        let upper = PI / 4.0 / rate;
        let eased_upper = high_cloud_alpha_eased(upper);
        let raw_upper = high_cloud_alpha(upper);
        assert!(
            eased_upper > raw_upper,
            "eased upper shoulder {eased_upper} not above raw {raw_upper}"
        );
        let eased_upper_tint = high_cloud_tint_eased(upper);
        let raw_upper_tint = high_cloud_tint(upper);
        for c in 0..3 {
            assert!(
                (eased_upper_tint[c] - warm[c]).abs() <= (raw_upper_tint[c] - warm[c]).abs(),
                "upper shoulder channel {c} not closer to warm"
            );
            let lo = raw_upper_tint[c].min(warm[c]) - 1e-6;
            let hi = raw_upper_tint[c].max(warm[c]) + 1e-6;
            assert!(
                (lo..=hi).contains(&eased_upper_tint[c]),
                "upper shoulder channel {c} overshoots: {}",
                eased_upper_tint[c]
            );
        }

        // Lower shoulder: eased weight is below the raw weight, so alpha is
        // dimmer and each tint channel moves closer to neutral without
        // overshooting it.
        let lower = 5.0 * PI / 4.0 / rate;
        let eased_lower = high_cloud_alpha_eased(lower);
        let raw_lower = high_cloud_alpha(lower);
        assert!(
            eased_lower < raw_lower,
            "eased lower shoulder {eased_lower} not below raw {raw_lower}"
        );
        let eased_lower_tint = high_cloud_tint_eased(lower);
        let raw_lower_tint = high_cloud_tint(lower);
        for c in 0..3 {
            assert!(
                (eased_lower_tint[c] - neutral[c]).abs() <= (raw_lower_tint[c] - neutral[c]).abs(),
                "lower shoulder channel {c} not closer to neutral"
            );
            let lo = raw_lower_tint[c].min(neutral[c]) - 1e-6;
            let hi = raw_lower_tint[c].max(neutral[c]) + 1e-6;
            assert!(
                (lo..=hi).contains(&eased_lower_tint[c]),
                "lower shoulder channel {c} overshoots: {}",
                eased_lower_tint[c]
            );
        }

        // Non-finite time falls back to resting full opacity and neutral tint.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(high_cloud_alpha_eased(bad), 1.0);
            assert_eq!(high_cloud_tint_eased(bad), neutral);
        }

        // Sweep 0..=200 s: finite, bounded, warm-ordered, deterministic.
        for i in 0..=200 {
            let t = i as f32;
            let alpha = high_cloud_alpha_eased(t);
            let tint = high_cloud_tint_eased(t);
            assert!(alpha.is_finite(), "non-finite alpha at t={t}: {alpha}");
            assert!(
                (min_a - 1e-5..=1.0 + 1e-5).contains(&alpha),
                "alpha out of bounds at t={t}: {alpha}"
            );
            for c in 0..3 {
                let lo = neutral[c].min(warm[c]) - 1e-5;
                let hi = neutral[c].max(warm[c]) + 1e-5;
                assert!(tint[c].is_finite(), "non-finite tint at t={t}");
                assert!(
                    (lo..=hi).contains(&tint[c]),
                    "tint channel {c} out of bounds at t={t}: {}",
                    tint[c]
                );
            }
            assert!(
                tint[0] >= tint[1] - 1e-6 && tint[1] >= tint[2] - 1e-6,
                "tint not r >= g >= b at t={t}: {tint:?}"
            );
            assert_eq!(alpha, high_cloud_alpha_eased(t));
            assert_eq!(tint, high_cloud_tint_eased(t));
        }
    }

    #[test]
    fn low_cloud_breath_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        let rate = LOW_CLOUD_TINT_RAD_PER_S;
        let neutral = LOW_CLOUD_TINT_NEUTRAL_RGB;
        let warm = LOW_CLOUD_TINT_WARM_RGB;
        let min_a = LOW_CLOUD_BREATH_MIN_ALPHA;
        let crest = PI / 2.0 / rate;
        let trough = 3.0 * PI / 2.0 / rate;
        let crossings = [0.0f32, PI / rate];

        // Parity with the legacy raw helpers at crest, trough and crossings.
        for t in [crest, trough, crossings[0], crossings[1]] {
            let alpha = low_cloud_alpha_eased(t);
            let raw_alpha = low_cloud_alpha(t);
            assert!(
                (alpha - raw_alpha).abs() < 1e-5,
                "alpha parity at t={t}: {alpha} vs {raw_alpha}"
            );
            let tint = low_cloud_tint_eased(t);
            let raw_tint = low_cloud_tint(t);
            for c in 0..3 {
                assert!(
                    (tint[c] - raw_tint[c]).abs() < 1e-5,
                    "tint parity at t={t} channel {c}: {} vs {}",
                    tint[c],
                    raw_tint[c]
                );
            }
            assert_eq!(alpha, low_cloud_alpha_eased(t));
            assert_eq!(tint, low_cloud_tint_eased(t));
        }

        // Crest is full opacity and warm; trough is trough alpha and neutral.
        let crest_alpha = low_cloud_alpha_eased(crest);
        let trough_alpha = low_cloud_alpha_eased(trough);
        assert!(
            (crest_alpha - 1.0).abs() < 1e-5,
            "crest alpha {crest_alpha}"
        );
        assert!(
            (trough_alpha - min_a).abs() < 1e-5,
            "trough alpha {trough_alpha}"
        );
        let crest_tint = low_cloud_tint_eased(crest);
        let trough_tint = low_cloud_tint_eased(trough);
        for c in 0..3 {
            assert!(
                (crest_tint[c] - warm[c]).abs() < 1e-5,
                "crest tint channel {c} should be warm: {}",
                crest_tint[c]
            );
            assert!(
                (trough_tint[c] - neutral[c]).abs() < 1e-5,
                "trough tint channel {c} should be neutral: {}",
                trough_tint[c]
            );
        }

        // t = 0 sits at the midpoint of the breath range.
        let mid = (min_a + 1.0) * 0.5;
        assert!((low_cloud_alpha_eased(0.0) - mid).abs() < 1e-5);
        let zero_tint = low_cloud_tint_eased(0.0);
        let mid_tint = [1.025f32, 0.995, 0.95];
        for c in 0..3 {
            assert!(
                (zero_tint[c] - mid_tint[c]).abs() < 1e-5,
                "t=0 tint channel {c} midpoint mismatch: {} vs {}",
                zero_tint[c],
                mid_tint[c]
            );
        }

        // Upper shoulder: eased weight above raw weight -> brighter alpha and
        // tint closer to warm (without overshooting) per channel.
        let upper = PI / 4.0 / rate;
        let eased_upper = low_cloud_alpha_eased(upper);
        let raw_upper = low_cloud_alpha(upper);
        assert!(
            eased_upper > raw_upper,
            "eased upper shoulder {eased_upper} not above raw {raw_upper}"
        );
        let eased_upper_tint = low_cloud_tint_eased(upper);
        let raw_upper_tint = low_cloud_tint(upper);
        for c in 0..3 {
            assert!(
                (eased_upper_tint[c] - warm[c]).abs() <= (raw_upper_tint[c] - warm[c]).abs(),
                "upper shoulder channel {c} not closer to warm"
            );
            let lo = raw_upper_tint[c].min(warm[c]) - 1e-6;
            let hi = raw_upper_tint[c].max(warm[c]) + 1e-6;
            assert!(
                (lo..=hi).contains(&eased_upper_tint[c]),
                "upper shoulder channel {c} overshoots: {}",
                eased_upper_tint[c]
            );
        }

        // Lower shoulder: eased weight below raw weight -> dimmer alpha and
        // tint closer to neutral (without overshooting) per channel.
        let lower = 5.0 * PI / 4.0 / rate;
        let eased_lower = low_cloud_alpha_eased(lower);
        let raw_lower = low_cloud_alpha(lower);
        assert!(
            eased_lower < raw_lower,
            "eased lower shoulder {eased_lower} not below raw {raw_lower}"
        );
        let eased_lower_tint = low_cloud_tint_eased(lower);
        let raw_lower_tint = low_cloud_tint(lower);
        for c in 0..3 {
            assert!(
                (eased_lower_tint[c] - neutral[c]).abs() <= (raw_lower_tint[c] - neutral[c]).abs(),
                "lower shoulder channel {c} not closer to neutral"
            );
            let lo = raw_lower_tint[c].min(neutral[c]) - 1e-6;
            let hi = raw_lower_tint[c].max(neutral[c]) + 1e-6;
            assert!(
                (lo..=hi).contains(&eased_lower_tint[c]),
                "lower shoulder channel {c} overshoots: {}",
                eased_lower_tint[c]
            );
        }

        // Non-finite time falls back to resting full opacity and neutral tint.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(low_cloud_alpha_eased(bad), 1.0);
            assert_eq!(low_cloud_tint_eased(bad), neutral);
        }

        // Sweep 0..=200 s: finite, bounded, warm-ordered, deterministic.
        for i in 0..=200 {
            let t = i as f32;
            let alpha = low_cloud_alpha_eased(t);
            let tint = low_cloud_tint_eased(t);
            assert!(alpha.is_finite(), "non-finite alpha at t={t}: {alpha}");
            assert!(
                (min_a - 1e-5..=1.0 + 1e-5).contains(&alpha),
                "alpha out of bounds at t={t}: {alpha}"
            );
            for c in 0..3 {
                let lo = neutral[c].min(warm[c]) - 1e-5;
                let hi = neutral[c].max(warm[c]) + 1e-5;
                assert!(tint[c].is_finite(), "non-finite tint at t={t}");
                assert!(
                    (lo..=hi).contains(&tint[c]),
                    "tint channel {c} out of bounds at t={t}: {}",
                    tint[c]
                );
            }
            assert!(
                tint[0] >= tint[1] - 1e-6 && tint[1] >= tint[2] - 1e-6,
                "tint not r >= g >= b at t={t}: {tint:?}"
            );
            assert_eq!(alpha, low_cloud_alpha_eased(t));
            assert_eq!(tint, low_cloud_tint_eased(t));
        }
    }

    #[test]
    fn sky_dome_breath_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        let rate = SKY_DOME_BREATH_RAD_PER_S;
        let cool = SKY_DOME_TINT_COOL_RGB;
        let warm = SKY_DOME_TINT_WARM_RGB;
        let crest = PI / (2.0 * rate);
        let trough = 3.0 * PI / (2.0 * rate);
        let crossings = [0.0f32, PI / rate];

        // Parity with the legacy raw helper at crest, trough and crossings.
        for t in [crest, trough, crossings[0], crossings[1]] {
            let tint = sky_dome_tint_eased(t);
            let raw = sky_dome_tint(t);
            for c in 0..3 {
                assert!(
                    (tint[c] - raw[c]).abs() < 1e-6,
                    "tint parity at t={t} channel {c}: {} vs {}",
                    tint[c],
                    raw[c]
                );
            }
            assert_eq!(tint, sky_dome_tint_eased(t));
        }

        // Crest is warm, trough is cool, and t = 0 is exactly neutral.
        let crest_tint = sky_dome_tint_eased(crest);
        let trough_tint = sky_dome_tint_eased(trough);
        for c in 0..3 {
            assert!(
                (crest_tint[c] - warm[c]).abs() < 1e-6,
                "crest channel {c} should be warm {}, got {}",
                warm[c],
                crest_tint[c]
            );
            assert!(
                (trough_tint[c] - cool[c]).abs() < 1e-6,
                "trough channel {c} should be cool {}, got {}",
                cool[c],
                trough_tint[c]
            );
        }
        assert_eq!(sky_dome_tint_eased(0.0), [1.0, 1.0, 1.0]);
        assert_eq!(crest_tint[2], 1.0);
        assert_eq!(trough_tint[2], 1.0);

        // Upper shoulder: eased r/g above raw r/g and not past warm; blue
        // stays exactly 1.0.
        let upper = PI / 4.0 / rate;
        let eased_upper = sky_dome_tint_eased(upper);
        let raw_upper = sky_dome_tint(upper);
        for c in 0..2 {
            assert!(
                eased_upper[c] > raw_upper[c],
                "eased upper shoulder channel {c} {} not above raw {}",
                eased_upper[c],
                raw_upper[c]
            );
            assert!(
                eased_upper[c] <= warm[c] + 1e-6,
                "eased upper shoulder channel {c} overshoots warm: {}",
                eased_upper[c]
            );
        }
        assert_eq!(eased_upper[2], 1.0);

        // Lower shoulder: eased r/g below raw r/g and not past cool; blue
        // stays exactly 1.0.
        let lower = 5.0 * PI / 4.0 / rate;
        let eased_lower = sky_dome_tint_eased(lower);
        let raw_lower = sky_dome_tint(lower);
        for c in 0..2 {
            assert!(
                eased_lower[c] < raw_lower[c],
                "eased lower shoulder channel {c} {} not below raw {}",
                eased_lower[c],
                raw_lower[c]
            );
            assert!(
                eased_lower[c] >= cool[c] - 1e-6,
                "eased lower shoulder channel {c} undershoots cool: {}",
                eased_lower[c]
            );
        }
        assert_eq!(eased_lower[2], 1.0);

        // Non-finite time returns the exact neutral rest tint.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(sky_dome_tint_eased(bad), [1.0, 1.0, 1.0]);
        }

        // Sweep 0..=300 s: finite, bounded per channel, blue fixed, deterministic.
        for i in 0..=300 {
            let t = i as f32;
            let tint = sky_dome_tint_eased(t);
            for (c, &v) in tint.iter().enumerate() {
                let lo = cool[c].min(warm[c]) - 1e-5;
                let hi = cool[c].max(warm[c]) + 1e-5;
                assert!(v.is_finite(), "non-finite tint at t={t}");
                assert!(
                    (lo..=hi).contains(&v),
                    "tint channel {c} out of bounds at t={t}: {v}"
                );
            }
            assert_eq!(tint[2], 1.0);
            assert_eq!(tint, sky_dome_tint_eased(t));
        }
        assert_eq!(
            sky_dome_tint_eased(2.1).map(f32::to_bits),
            sky_dome_tint_eased(2.1).map(f32::to_bits)
        );

        // Composed runtime consistency: at crest/trough the eased tint
        // equals the endpoint the dome material is driven toward.
        for (t, endpoint) in [(crest, warm), (trough, cool)] {
            let tint = sky_dome_tint_eased(t);
            for c in 0..3 {
                assert!(
                    (tint[c] - endpoint[c]).abs() < 1e-6,
                    "runtime endpoint mismatch at t={t} channel {c}: {} vs {}",
                    tint[c],
                    endpoint[c]
                );
            }
            let got = Color::linear_rgba(tint[0], tint[1], tint[2], 1.0).to_linear();
            let want = Color::linear_rgba(endpoint[0], endpoint[1], endpoint[2], 1.0).to_linear();
            assert!((got.red - want.red).abs() < 1e-6);
            assert!((got.green - want.green).abs() < 1e-6);
            assert!((got.blue - want.blue).abs() < 1e-6);
            assert_eq!(got.alpha, 1.0);
        }
    }

    #[test]
    fn cloud_drift_offset_gust_and_guards() {
        let low_base = LOW_CLOUD_DRIFT_MPS;
        let low_amp = LOW_CLOUD_GUST_AMP_M;
        let low_rate = LOW_CLOUD_GUST_RAD_PER_S;
        let high_base = HIGH_CLOUD_DRIFT_MPS;
        let high_amp = HIGH_CLOUD_GUST_AMP_M;
        let high_rate = HIGH_CLOUD_GUST_RAD_PER_S;
        assert!((low_base - 0.4).abs() < 1e-6);
        assert!((low_amp - 0.8).abs() < 1e-6);
        assert!((low_rate - 0.25).abs() < 1e-6);
        assert!((high_base - 0.75).abs() < 1e-6);
        assert!((high_amp - 1.2).abs() < 1e-6);
        assert!((high_rate - 0.3).abs() < 1e-6);

        // Starts at zero offset and stays negative-safe for negative time.
        assert_eq!(cloud_drift_offset(0.0, low_base, low_amp, low_rate), 0.0);
        assert_eq!(cloud_drift_offset(0.0, high_base, high_amp, high_rate), 0.0);
        assert_eq!(cloud_drift_offset(-5.0, low_base, low_amp, low_rate), 0.0);
        assert_eq!(
            cloud_drift_offset(-5.0, low_base, low_amp, low_rate),
            cloud_drift_offset(0.0, low_base, low_amp, low_rate)
        );

        // Linear drift plus gust at t = 10 s.
        let at_ten = cloud_drift_offset(10.0, low_base, low_amp, low_rate);
        let expected_ten = 10.0 * low_base + low_amp * (10.0 * low_rate).sin();
        assert!(
            (at_ten - expected_ten).abs() < 1e-5,
            "t=10: {at_ten} vs {expected_ten}"
        );

        // Gust crest and trough at the low rate.
        let crest_t = std::f32::consts::FRAC_PI_2 / low_rate;
        let crest = cloud_drift_offset(crest_t, low_base, low_amp, low_rate);
        let crest_want = crest_t * low_base + low_amp;
        assert!(
            (crest - crest_want).abs() < 1e-4,
            "crest: {crest} vs {crest_want}"
        );
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / low_rate;
        let trough = cloud_drift_offset(trough_t, low_base, low_amp, low_rate);
        let trough_want = trough_t * low_base - low_amp;
        assert!(
            (trough - trough_want).abs() < 1e-4,
            "trough: {trough} vs {trough_want}"
        );

        // Zero gust amplitude or rate leaves pure linear drift.
        let linear = 10.0 * low_base;
        assert!((cloud_drift_offset(10.0, low_base, 0.0, low_rate) - linear).abs() < 1e-6);
        assert!((cloud_drift_offset(10.0, low_base, low_amp, 0.0) - linear).abs() < 1e-6);

        // Non-finite elapsed or any non-finite parameter returns 0.0.
        let good = [10.0f32, low_base, low_amp, low_rate];
        for slot in 0..4 {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut args = good;
                args[slot] = bad;
                let got = cloud_drift_offset(args[0], args[1], args[2], args[3]);
                assert_eq!(got, 0.0, "slot {slot} with {bad} returned {got}");
            }
        }

        // Sweep both layers: finite, deterministic, always drifting forward.
        for (base, amp, rate, min_speed) in [
            (low_base, low_amp, low_rate, 0.15f32),
            (high_base, high_amp, high_rate, 0.3f32),
        ] {
            for i in 0..200 {
                let t = i as f32 * 100.0 / 199.0;
                let a = cloud_drift_offset(t, base, amp, rate);
                let b = cloud_drift_offset(t, base, amp, rate);
                assert!(a.is_finite(), "non-finite offset at t={t}");
                assert_eq!(a, b, "non-deterministic offset at t={t}");
                let dt = 1e-3;
                let next = cloud_drift_offset(t + dt, base, amp, rate);
                let speed = (next - a) / dt;
                assert!(speed.is_finite(), "non-finite speed at t={t}");
                assert!(
                    speed > min_speed,
                    "drift stalled or reversed at t={t}: speed {speed} <= {min_speed}"
                );
            }
        }
    }

    #[test]
    fn cloud_drift_x_wraps_bounds_and_guards() {
        let low_base = LOW_CLOUD_DRIFT_MPS;
        let low_amp = LOW_CLOUD_GUST_AMP_M;
        let low_rate = LOW_CLOUD_GUST_RAD_PER_S;
        let high_base = HIGH_CLOUD_DRIFT_MPS;
        let high_amp = HIGH_CLOUD_GUST_AMP_M;
        let high_rate = HIGH_CLOUD_GUST_RAD_PER_S;
        let span = CLOUD_DRIFT_WRAP_SPAN_M;
        assert!((span - 320.0).abs() < 1e-6);

        // Pre-gust initial offset: exactly -160 m at t = 0.
        let low_start = cloud_drift_x(0.0, low_base, low_amp, low_rate, span);
        let high_start = cloud_drift_x(0.0, high_base, high_amp, high_rate, span);
        assert!(
            (low_start - (-160.0)).abs() < 1e-4,
            "low start: {low_start}"
        );
        assert!(
            (high_start - (-160.0)).abs() < 1e-4,
            "high start: {high_start}"
        );

        // Wrapped offset matches (offset % 320) - 160 and stays in bounds.
        for (base, amp, rate) in [
            (low_base, low_amp, low_rate),
            (high_base, high_amp, high_rate),
        ] {
            for t in [1.0f32, 10.0, 50.0, 500.0, 5000.0] {
                let x = cloud_drift_x(t, base, amp, rate, span);
                let want = cloud_drift_offset(t, base, amp, rate) % span - span * 0.5;
                assert!(
                    x.is_finite() && want.is_finite(),
                    "non-finite drift at t={t}: {x} / {want}"
                );
                assert!(
                    (x - want).abs() < 1e-4,
                    "t={t}: {x} vs {want} (offset {})",
                    cloud_drift_offset(t, base, amp, rate)
                );
                assert!(
                    (-160.0 - 1e-4..=160.0 + 1e-4).contains(&x),
                    "out of wrap bounds at t={t}: {x}"
                );
                let again = cloud_drift_x(t, base, amp, rate, span);
                assert_eq!(x, again, "non-deterministic wrapped drift at t={t}");
            }
        }

        // Gust crests are visible before the first wrap.
        let low_crest_t = std::f32::consts::FRAC_PI_2 / low_rate;
        let low_crest = cloud_drift_x(low_crest_t, low_base, low_amp, low_rate, span);
        let low_crest_want = low_crest_t * low_base + low_amp - 160.0;
        assert!(
            (low_crest - low_crest_want).abs() < 1e-4,
            "low crest: {low_crest} vs {low_crest_want}"
        );
        let high_crest_t = std::f32::consts::FRAC_PI_2 / high_rate;
        let high_crest = cloud_drift_x(high_crest_t, high_base, high_amp, high_rate, span);
        let high_crest_want = high_crest_t * high_base + high_amp - 160.0;
        assert!(
            (high_crest - high_crest_want).abs() < 1e-4,
            "high crest: {high_crest} vs {high_crest_want}"
        );

        // Guards: non-finite inputs and non-finite / non-positive spans.
        let good = [10.0f32, low_base, low_amp, low_rate, span];
        for slot in 0..4 {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut args = good;
                args[slot] = bad;
                let got = cloud_drift_x(args[0], args[1], args[2], args[3], args[4]);
                assert_eq!(got, 0.0, "arg slot {slot} with {bad} returned {got}");
            }
        }
        for bad_span in [0.0f32, -320.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = cloud_drift_x(10.0, low_base, low_amp, low_rate, bad_span);
            assert_eq!(got, 0.0, "span {bad_span} returned {got}");
        }
    }

    #[test]
    fn cloud_float_y_bounded_periodic_and_guards() {
        let low_amp = LOW_CLOUD_FLOAT_AMP_M;
        let low_rate = LOW_CLOUD_FLOAT_RAD_PER_S;
        let high_amp = HIGH_CLOUD_FLOAT_AMP_M;
        let high_rate = HIGH_CLOUD_FLOAT_RAD_PER_S;
        assert!((low_amp - 0.5).abs() < 1e-6);
        assert!((low_rate - 0.22).abs() < 1e-6);
        assert!((high_amp - 0.85).abs() < 1e-6);
        assert!((high_rate - 0.18).abs() < 1e-6);
        for v in [low_amp, low_rate, high_amp, high_rate] {
            assert!(v.is_finite() && v > 0.0, "non-finite or non-positive {v}");
        }
        assert!(high_amp > low_amp);
        assert!(low_rate > high_rate);

        // Non-finite t, amp or rate returns 0.0 exactly.
        let good = [1.3f32, low_amp, low_rate];
        for slot in 0..3 {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut args = good;
                args[slot] = bad;
                let got = cloud_float_y(args[0], args[1], args[2]);
                assert_eq!(got, 0.0, "slot {slot} with {bad} returned {got}");
            }
        }

        // t = 0 returns 0.0; rate 0 returns 0.0 for any finite t.
        assert!(cloud_float_y(0.0, low_amp, low_rate).abs() < 1e-6);
        assert!(cloud_float_y(0.0, high_amp, high_rate).abs() < 1e-6);
        for t in [0.0f32, 0.5, 1.3, 7.7, 100.0] {
            assert!(cloud_float_y(t, low_amp, 0.0).abs() < 1e-6);
            assert!(cloud_float_y(t, high_amp, 0.0).abs() < 1e-6);
        }

        // Crest at TAU / (4 * rate) reaches +amp, trough at 3 * TAU / (4 * rate)
        // reaches -amp, for both layers.
        for (amp, rate) in [(low_amp, low_rate), (high_amp, high_rate)] {
            let crest = cloud_float_y(TAU / (4.0 * rate), amp, rate);
            assert!((crest - amp).abs() < 1e-5, "crest {crest} vs {amp}");
            let trough = cloud_float_y(3.0 * TAU / (4.0 * rate), amp, rate);
            assert!((trough + amp).abs() < 1e-5, "trough {trough} vs {}", -amp);
        }
        let period_low = cloud_float_y(1.3 + TAU / low_rate, low_amp, low_rate);
        let base_low = cloud_float_y(1.3, low_amp, low_rate);
        assert!((period_low - base_low).abs() < 1e-4);

        // 200-sample sweep per layer: finite, bounded, deterministic.
        for (amp, rate) in [(low_amp, low_rate), (high_amp, high_rate)] {
            let span = TAU / rate;
            for i in 0..200 {
                let t = i as f32 * span / 199.0;
                let a = cloud_float_y(t, amp, rate);
                let b = cloud_float_y(t, amp, rate);
                assert!(a.is_finite(), "non-finite float at t={t}");
                assert!(
                    (-amp - 1e-5..=amp + 1e-5).contains(&a),
                    "out of bounds at t={t}: {a} (amp {amp})"
                );
                assert_eq!(a, b, "non-deterministic float at t={t}");
            }
        }
    }

    #[test]
    fn cloud_float_y_layers_out_of_step() {
        let low_amp = LOW_CLOUD_FLOAT_AMP_M;
        let low_rate = LOW_CLOUD_FLOAT_RAD_PER_S;
        let high_amp = HIGH_CLOUD_FLOAT_AMP_M;
        let high_rate = HIGH_CLOUD_FLOAT_RAD_PER_S;
        for t in [0.5f32, 1.3, 2.7, 5.0] {
            let low = cloud_float_y(t, low_amp, low_rate);
            let high = cloud_float_y(t, high_amp, high_rate);
            assert!(low.is_finite(), "non-finite low float at t={t}");
            assert!(high.is_finite(), "non-finite high float at t={t}");
            assert!(
                (-low_amp - 1e-5..=low_amp + 1e-5).contains(&low),
                "low out of bounds at t={t}: {low}"
            );
            assert!(
                (-high_amp - 1e-5..=high_amp + 1e-5).contains(&high),
                "high out of bounds at t={t}: {high}"
            );
            assert!(
                (low - high).abs() > 1e-3,
                "layers in step at t={t}: low {low}, high {high}"
            );
            let low_again = cloud_float_y(t, low_amp, low_rate);
            let high_again = cloud_float_y(t, high_amp, high_rate);
            assert_eq!(low, low_again);
            assert_eq!(high, high_again);
        }

        // High crest reaches high_amp and exceeds the low layer's amplitude.
        let high_crest = cloud_float_y(TAU / (4.0 * high_rate), high_amp, high_rate);
        assert!((high_crest - high_amp).abs() < 1e-5);
        assert!(high_crest > low_amp);
    }

    #[test]
    fn cloud_sway_z_bounded_periodic_and_guards() {
        let low_amp = LOW_CLOUD_SWAY_AMP_M;
        let low_rate = LOW_CLOUD_SWAY_RAD_PER_S;
        let high_amp = HIGH_CLOUD_SWAY_AMP_M;
        let high_rate = HIGH_CLOUD_SWAY_RAD_PER_S;
        assert!((low_amp - 0.35).abs() < 1e-6);
        assert!((low_rate - 0.17).abs() < 1e-6);
        assert!((high_amp - 0.55).abs() < 1e-6);
        assert!((high_rate - 0.21).abs() < 1e-6);
        for v in [low_amp, low_rate, high_amp, high_rate] {
            assert!(v.is_finite() && v > 0.0, "non-finite or non-positive {v}");
        }

        // Non-finite t, amp or rate returns 0.0 exactly.
        let bad_cases = [
            (f32::NAN, 0.5, 0.2),
            (f32::INFINITY, 0.5, 0.2),
            (f32::NEG_INFINITY, 0.5, 0.2),
            (1.0, f32::NAN, 0.2),
            (1.0, f32::INFINITY, 0.2),
            (1.0, 0.5, f32::NAN),
            (1.0, 0.5, f32::INFINITY),
            (1.0, 0.5, f32::NEG_INFINITY),
        ];
        for (t, amp, rate) in bad_cases {
            let got = cloud_sway_z(t, amp, rate);
            assert_eq!(
                got, 0.0,
                "non-finite args ({t}, {amp}, {rate}) returned {got}"
            );
        }

        // t = 0 sits at the +amp crest; half cycle later sits at the -amp trough.
        for (amp, rate) in [(low_amp, low_rate), (high_amp, high_rate)] {
            let crest = cloud_sway_z(0.0, amp, rate);
            assert!((crest - amp).abs() < 1e-6, "crest {crest} vs {amp}");
            let trough = cloud_sway_z(PI / rate, amp, rate);
            assert!((trough + amp).abs() < 1e-5, "trough {trough} vs {}", -amp);
            let quarter = cloud_sway_z(PI / (2.0 * rate), amp, rate);
            assert!(quarter.abs() < 1e-5, "quarter {quarter}");
        }

        // rate 0 returns constant amp for finite t.
        assert!((cloud_sway_z(3.0, low_amp, 0.0) - low_amp).abs() < 1e-6);
        assert!((cloud_sway_z(3.0, high_amp, 0.0) - high_amp).abs() < 1e-6);

        // Periodicity TAU / rate and odd symmetry in amp.
        for (amp, rate) in [(low_amp, low_rate), (high_amp, high_rate)] {
            let period = cloud_sway_z(1.3 + TAU / rate, amp, rate);
            let base = cloud_sway_z(1.3, amp, rate);
            assert!((period - base).abs() < 1e-4);
            let t = 1.3;
            let neg = cloud_sway_z(t, -amp, rate);
            let pos = cloud_sway_z(t, amp, rate);
            assert!((neg + pos).abs() < 1e-5);
        }

        // 100-sample sweep per layer: finite, bounded, deterministic.
        for (amp, rate) in [(low_amp, low_rate), (high_amp, high_rate)] {
            let span = TAU / rate;
            for i in 0..100 {
                let t = span * i as f32 / 99.0;
                let a = cloud_sway_z(t, amp, rate);
                let b = cloud_sway_z(t, amp, rate);
                assert!(a.is_finite(), "non-finite sway at t={t}");
                assert!(
                    (-amp - 1e-5..=amp + 1e-5).contains(&a),
                    "out of bounds at t={t}: {a} (amp {amp})"
                );
                assert_eq!(a.to_bits(), b.to_bits(), "non-deterministic sway at t={t}");
            }
        }
    }

    #[test]
    fn cloud_sway_z_layers_out_of_step_from_each_other_and_float() {
        let low_amp = LOW_CLOUD_SWAY_AMP_M;
        let low_rate = LOW_CLOUD_SWAY_RAD_PER_S;
        let high_amp = HIGH_CLOUD_SWAY_AMP_M;
        let high_rate = HIGH_CLOUD_SWAY_RAD_PER_S;
        let low_float_amp = LOW_CLOUD_FLOAT_AMP_M;
        let low_float_rate = LOW_CLOUD_FLOAT_RAD_PER_S;
        let high_float_amp = HIGH_CLOUD_FLOAT_AMP_M;
        let high_float_rate = HIGH_CLOUD_FLOAT_RAD_PER_S;

        for t in [0.0f32, 1.0, 3.5, 9.0, 17.0] {
            let low = cloud_sway_z(t, low_amp, low_rate);
            let high = cloud_sway_z(t, high_amp, high_rate);
            assert!(low.is_finite(), "non-finite low sway at t={t}");
            assert!(high.is_finite(), "non-finite high sway at t={t}");
            assert!(
                (-low_amp - 1e-5..=low_amp + 1e-5).contains(&low),
                "low sway out of bounds at t={t}: {low}"
            );
            assert!(
                (-high_amp - 1e-5..=high_amp + 1e-5).contains(&high),
                "high sway out of bounds at t={t}: {high}"
            );
            assert_eq!(low.to_bits(), cloud_sway_z(t, low_amp, low_rate).to_bits());
            assert_eq!(
                high.to_bits(),
                cloud_sway_z(t, high_amp, high_rate).to_bits()
            );
        }

        // Quarter-cycle out of phase with the sine float: at t = 0 sway is at
        // its +amp crest while float is zero; at the sway quarter point sway
        // crosses zero while float is still far from its own zero, and the
        // float reaches its own crest a quarter of its cycle in.
        for (sway_amp, sway_rate, float_amp, float_rate) in [
            (low_amp, low_rate, low_float_amp, low_float_rate),
            (high_amp, high_rate, high_float_amp, high_float_rate),
        ] {
            let sway0 = cloud_sway_z(0.0, sway_amp, sway_rate);
            assert!((sway0 - sway_amp).abs() < 1e-6);
            let float0 = cloud_float_y(0.0, float_amp, float_rate);
            assert!(float0.abs() < 1e-6);

            let t = PI / (2.0 * sway_rate);
            let sway_quarter = cloud_sway_z(t, sway_amp, sway_rate);
            assert!(sway_quarter.abs() < 1e-5);
            let float_at_sway_quarter = cloud_float_y(t, float_amp, float_rate);
            assert!(
                float_at_sway_quarter.abs() > 1e-2
                    && float_at_sway_quarter.abs() <= float_amp + 1e-5
            );

            let float_crest = cloud_float_y(TAU / (4.0 * float_rate), float_amp, float_rate);
            assert!((float_crest - float_amp).abs() < 1e-5);
            let sway_at_float_crest = cloud_sway_z(TAU / (4.0 * float_rate), sway_amp, sway_rate);
            assert!((sway_at_float_crest - sway_amp).abs() > 1e-3);
        }

        // The two layers' sway are out of step at t = 1.0.
        let low_at_one = cloud_sway_z(1.0, low_amp, low_rate);
        let high_at_one = cloud_sway_z(1.0, high_amp, high_rate);
        assert!(
            (low_at_one - high_at_one).abs() > 1e-3,
            "layers in step at t=1.0: low {low_at_one}, high {high_at_one}"
        );

        // Low sway changes sign across a half cycle.
        let low_positive = cloud_sway_z(0.0, low_amp, low_rate);
        let low_negative = cloud_sway_z(PI / low_rate, low_amp, low_rate);
        assert!(low_positive > 0.0);
        assert!(low_negative < 0.0);
    }
}
