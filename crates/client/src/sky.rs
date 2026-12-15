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
//! Wiring (see `render::install`): `crate::sky::install(&mut app);`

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
        base_color: Color::WHITE, // vertex colours carry the gradient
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
        Name::new("SkyDome"),
    ));
    // Crisp sun disc + warm halo on top of the dome's baked glow. The
    // mesh positions already encode sun_dir * distance, so the entity
    // only needs the dome's translation; the additive alpha-0 rim melts
    // the disc into the baked halo (see module docs).
    let sun_distance = DOME_RADIUS_M * SUN_DISC_DISTANCE_FACTOR;
    let sun_material = materials.add(StandardMaterial {
        base_color: Color::WHITE, // vertex colours carry core/halo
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
    *spawned = true;
    info!(
        "sky spawned: dome radius={:.0}m horizon=fog({:.2},{:.2},{:.2} lin) sun_dir=({:.2},{:.2},{:.2}) sun_disc={:.1}m radius at {:.1}m",
        DOME_RADIUS_M,
        horizon[0],
        horizon[1],
        horizon[2],
        sun_dir.x,
        sun_dir.y,
        sun_dir.z,
        SUN_DISC_RADIUS_M,
        sun_distance
    );
}

/// Marker for the drifting cloud layer mesh.
#[derive(Component)]
pub struct CloudLayer;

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

/// Per-face colours for a cloud box (bright top, shaded bottom).
#[derive(Clone, Copy)]
struct CloudPalette {
    top: [f32; 4],
    side: [f32; 4],
    bottom: [f32; 4],
}

fn push_box(buffers: &mut CloudBuffers<'_>, centre: Vec3, half: Vec3, palette: CloudPalette) {
    // 6 faces, outward normals/winding.
    let faces: [(Vec3, [f32; 4]); 6] = [
        (Vec3::Y, palette.top),
        (Vec3::NEG_Y, palette.bottom),
        (Vec3::X, palette.side),
        (Vec3::NEG_X, palette.side),
        (Vec3::Z, palette.side),
        (Vec3::NEG_Z, palette.side),
    ];
    for (n, col) in faces {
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

/// Merged voxel-cloud mesh: ~14 deterministic flat-bottomed box clusters
/// at 28-38 m, one draw call, unlit vertex colours (bright tops, shaded
/// bottoms). Render-only: no collision, never shadow-cast/received.
pub fn build_cloud_mesh() -> Mesh {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let palette = CloudPalette {
        top: [1.12, 1.12, 1.15, 1.0],
        side: [0.94, 0.96, 1.0, 1.0],
        bottom: [0.70, 0.74, 0.82, 1.0],
    };
    let mut buffers = CloudBuffers {
        positions: &mut positions,
        normals: &mut normals,
        colors: &mut colors,
        indices: &mut indices,
    };
    let mut rng = Lcg(0xC10D5);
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
            push_box(&mut buffers, centre, half, palette);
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

/// Slow eastward drift with wrap over a 320 m span around the arena
/// centre; the wrap pop happens ~150 m away inside linear fog.
fn drift_clouds(
    time: Res<Time>,
    grid: Option<Res<crate::render::WorldGrid>>,
    mut clouds: Query<&mut Transform, With<CloudLayer>>,
) {
    let centre_x = grid
        .as_deref()
        .map(|g| g.0.dims.x as f32 * shared::VOXEL_SIZE * 0.5)
        .unwrap_or(crate::render::ARENA_CENTER.x);
    let offset = (time.elapsed_secs() * 0.4) % 320.0 - 160.0;
    for mut t in &mut clouds {
        t.translation.x = centre_x + offset;
    }
}

pub fn install(app: &mut App) {
    app.add_systems(Update, spawn_sky_when_fog_ready);
    app.add_systems(Update, drift_clouds);
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
