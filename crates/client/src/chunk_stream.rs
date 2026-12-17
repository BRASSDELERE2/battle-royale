//! Chunk streaming / culling / LOD management (plan.md RENDERING:
//! VisibilityRange LOD, preset view distances Low 150 m / Medium
//! 250 m / High 400 m).
//!
//! # What upstream `render.rs` already does (rebased onto upstream main)
//!
//! `render::install` builds the static `WorldGrid`, creates ONE shared
//! `ChunkMaterial`, and at Startup `spawn_voxel_world` greedy-meshes
//! (`render::mesh_chunk(grid, min, max)`, chunk-local positions plus a
//! `Transform` at the chunk's world minimum) every non-empty chunk
//! whose centre is within the preset view distance of the FIXED
//! `ARENA_CENTER`, naming entities `chunk_<x>_<y>_<z>`. The grid is
//! `shared::voxel::build_active_map()` (the fixed test map, or the
//! live procedural `BR_MAP=procedural` map), so this streamer reads
//! chunk bounds from `WorldGrid` dims dynamically and covers either
//! map source without change.
//!
//! # The gap this module fills
//!
//! Nothing upstream follows the camera: no chunk streaming, no
//! despawn/respawn as the player moves, no `VisibilityRange` LOD
//! bands, no hysteresis, and no `ChunkCoord` bookkeeping. This module
//! adds exactly that layer, in `chunk_stream.rs` only (no edits to
//! upstream `render.rs`):
//!
//! - **Pure core** ([`ChunkStreamConfig`], [`chunk_coord_of`],
//!   [`desired_chunks`], [`LodBand`], …): no Bevy types, unit-tested.
//!   [`config_for_view_distance`] derives a config from a preset view
//!   distance in metres (load radius = ceil(view / 8 m chunk),
//!   unload = load + 2 chunks of hysteresis, LOD boundaries at
//!   view/3, 2·view/3, view rounded to whole metres). At the Low
//!   preset's 150 m that reproduces the original defaults exactly:
//!   19 chunks, LOD 50/100/150 m, hysteresis 16 m, checks every
//!   0.25 s. Non-finite, zero, or negative input falls back to
//!   those 150 m Low defaults.
//! - **Bevy layer** ([`install`]): a throttled `Update` system that
//!   finds the world camera, computes its chunk, adopts the
//!   statically-spawned upstream chunk entities (recognised by their
//!   `chunk_<x>_<y>_<z>` names, see [`parse_chunk_name`]) by inserting
//!   [`ChunkCoord`] + `VisibilityRange`, spawns missing desired
//!   chunks for real via upstream `render::mesh_chunk` on the shared
//!   `WorldGrid` with the shared `ChunkMaterial` (Far/Beyond chunks
//!   instead mesh a 2x-decimated grid — see [`decimate_chunk`]),
//!   despawns chunks beyond the unload radius, and updates each
//!   managed chunk's `VisibilityRange` (Bevy 0.20.1 `VisibilityRange::abrupt`,
//!   `bevy_camera::visibility`, plugin provided by `CameraPlugin`
//!   in DefaultPlugins — verified in the 0.20.1 crate sources).
//!
//! Streaming is column-based: the desired set is an XZ disc of chunk
//! columns around the camera chunk, and every Y layer of a desired
//! column inside the grid is spawned (upstream `mesh_chunk` returns
//! empty for air layers, which are cached in the system state so
//! they are not re-meshed every tick). Entities spawned here are
//! named `chunk_<x>,<y>,<z>` per the slice brief; the adoption
//! parser accepts both that and upstream's underscore form.
//!
//! The streaming config follows the active quality preset (see
//! [`install`]): it is initialised from
//! `render::QualitySettings::view_distance()` and kept in sync by a
//! small observer system in this module whenever that resource's
//! preset changes (adapter probe, F2 key, or the settings menu —
//! upstream emits no preset-change signal, so the observer polls
//! and compares). A preset switch therefore takes effect on the
//! next throttled streaming pass (≤0.25 s).
//!
//! LOD meshes: Near/Mid use the full-resolution mesh; Far uses a
//! 2x-decimated mesh (see [`decimate_chunk`]) meshed from a temporary
//! 16^3 grid and scaled 2.0 about the chunk origin, so it covers the
//! same 8 m chunk. Beyond shares the decimated category (it is culled
//! by its empty `VisibilityRange` regardless) so Far<->Beyond moves
//! never remesh; Near/Mid<->Far/Beyond category changes despawn and
//! respawn the chunk entity in the same pass — for an adopted
//! upstream chunk that means replacing its full mesh. Cull ranges
//! still apply per band exactly as before. Decimation is
//! render-only: collision/simulation always query the full-res
//! `WorldGrid` (`WorldQuery`); the decimated grid is a throwaway
//! meshing input, never stored or swapped in. Decimated meshes
//! carry downward border skirts ([`add_border_skirts`], applied in
//! [`chunk_mesh_data`]): every qualifying edge on a vertical chunk
//! boundary plane (`x`/`z` min/max) is extruded one decimated voxel
//! down (0.25 m pre-scale, 0.5 m world at [`FAR_LOD_SCALE`]) with
//! darkened colours, mitigating vertical cracks at Far band
//! boundaries. Honest limits: no cross-fade yet, edges on the
//! chunk's top/bottom (`y`) planes are not skirted in v1, and the
//! horizontal surface offset between a decimated chunk and a
//! full-res neighbour (its surface sits at decimated-voxel steps)
//! remains — skirts cover the vertical gap below a boundary edge,
//! they do not align the two surfaces.

use std::collections::{HashMap, HashSet};

use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;
use glam::{IVec3, Vec3};
use shared::WorldQuery;
use shared::voxel::{CHUNK_SIZE, VOXEL_SIZE, VoxelGrid};

use crate::render::{
    ChunkMaterial, ChunkMeshData, QualitySettings, RenderStats, WorldGrid, mesh_chunk,
};

// ---------------------------------------------------------------------------
// Pure core (no Bevy types)
// ---------------------------------------------------------------------------

/// World size of one chunk edge in metres: 32 voxels * 0.25 m = 8 m.
pub const CHUNK_WORLD_SIZE: f32 = CHUNK_SIZE as f32 * VOXEL_SIZE;

/// Edge length (voxels) of a 2x-decimated chunk: 32 / 2 = 16.
#[allow(dead_code)] // documented decimation size; used by tests/callers
pub const DECIMATED_CHUNK_SIZE: i32 = CHUNK_SIZE / 2;

/// Transform scale applied to a decimated chunk entity: each
/// decimated voxel is 2 source voxels wide (0.5 m), so scaling the
/// 16^3 local mesh by 2.0 about the chunk origin covers the full
/// 8 m chunk exactly. Verified against `render::mesh_chunk`, whose
/// positions are chunk-local metres (`(pos - chunk_lo) * VOXEL_SIZE`)
/// under a `Transform` at the chunk's world minimum.
pub const FAR_LOD_SCALE: f32 = 2.0;

/// Skirt depth for decimated (Far/Beyond) meshes, in pre-scale
/// local metres: one decimated voxel edge (`VOXEL_SIZE` = 0.25 m in
/// the decimated grid's own mesh coordinates), which the entity's
/// [`FAR_LOD_SCALE`] stretches to 0.5 m world — one decimated voxel
/// tall, enough to cover the surface step a 2x decimation introduces
/// against a full-res neighbour.
pub const SKIRT_DEPTH_M: f32 = VOXEL_SIZE;

/// Colour multiplier for skirt bottom vertices: source vertex
/// colours darkened by this factor (RGB only; alpha copied) so the
/// curtain reads as shadowed gap-filler, not lit surface.
pub const SKIRT_DARKEN_FACTOR: f32 = 0.7;

/// Streaming configuration. All radii/boundaries are in chunk units
/// or metres as named; see field docs. Held as a [`Resource`] so the
/// preset observer ([`sync_config_from_preset`]) can update it at
/// runtime when the active quality preset changes.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct ChunkStreamConfig {
    /// Spawn chunks in columns within this XZ radius (chunk units)
    /// of the camera chunk. Default 19 (= 152 m at the chunk edge,
    /// covering the Low preset's 150 m view distance).
    pub load_radius_chunks: i32,
    /// Despawn managed chunks beyond this XZ radius (chunk units).
    /// Must exceed `load_radius_chunks`; the gap is the hysteresis
    /// band where chunks are neither newly loaded nor unloaded.
    pub unload_radius_chunks: i32,
    /// LOD band boundaries in metres, ascending:
    /// `[near_end, mid_end, far_end]`. Distances at/after `far_end`
    /// are [`LodBand::Beyond`] (culled by visibility range).
    pub lod_distances_m: [f32; 3],
    /// Load/unload hysteresis in metres. Informational: kept in sync
    /// with `(unload_radius_chunks - load_radius_chunks) *
    /// CHUNK_WORLD_SIZE` by default; the radius fields are the
    /// authoritative values used by the load/unload predicates.
    pub hysteresis_m: f32,
    /// Seconds between streaming checks (throttled system).
    pub check_interval_s: f32,
}

/// View distance (m) of the Low quality preset
/// (`shared::config::PresetTable::view_distance_m` for
/// `QualityPreset::Low`); the fallback for invalid input and the
/// [`ChunkStreamConfig::default`] derivation point.
pub const LOW_VIEW_DISTANCE_M: f32 = 150.0;

/// Load→unload hysteresis in chunks (× [`CHUNK_WORLD_SIZE`] = 16 m).
const HYSTERESIS_CHUNKS: i32 = 2;

/// Derive a streaming config from a preset view distance in metres
/// (plan.md quality preset table: Low 150 m / Medium 250 m /
/// High 400 m — the values of
/// `render::QualitySettings::view_distance()`):
///
/// | view (m) | load | unload | LOD boundaries (m) |
/// |---|---|---|---|
/// | 150 | 19 | 21 | [50, 100, 150] |
/// | 250 | 32 | 34 | [83, 167, 250] |
/// | 400 | 50 | 52 | [133, 267, 400] |
///
/// Load radius is `ceil(view / CHUNK_WORLD_SIZE)` chunks, unload is
/// load + [`HYSTERESIS_CHUNKS`], and LOD boundaries are
/// `[round(view/3), round(2·view/3), view]`. At 150 m this
/// reproduces the original Low defaults exactly.
///
/// Non-finite (NaN/±∞), zero, or negative input falls back to the
/// 150 m Low defaults ([`LOW_VIEW_DISTANCE_M`]) rather than
/// producing a degenerate (zero/negative-radius) config.
pub fn config_for_view_distance(view_distance_m: f32) -> ChunkStreamConfig {
    let view = if view_distance_m.is_finite() && view_distance_m > 0.0 {
        view_distance_m
    } else {
        LOW_VIEW_DISTANCE_M
    };
    let load_radius_chunks = ((view / CHUNK_WORLD_SIZE).ceil() as i32).max(1);
    ChunkStreamConfig {
        load_radius_chunks,
        unload_radius_chunks: load_radius_chunks + HYSTERESIS_CHUNKS,
        lod_distances_m: [(view / 3.0).round(), (2.0 * view / 3.0).round(), view],
        hysteresis_m: HYSTERESIS_CHUNKS as f32 * CHUNK_WORLD_SIZE, // 16 m
        check_interval_s: 0.25,
    }
}

impl Default for ChunkStreamConfig {
    fn default() -> Self {
        // Plan-derived Low-preset defaults: 150 m view distance.
        config_for_view_distance(LOW_VIEW_DISTANCE_M)
    }
}

/// LOD distance band for a chunk, from camera distance in metres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LodBand {
    /// Closer than the first boundary.
    Near,
    /// Between the first and second boundaries.
    Mid,
    /// Between the second boundary and the view distance.
    Far,
    /// At or beyond the view distance. Documented behaviour: chunks
    /// in this band are kept spawned while inside the unload radius
    /// (hysteresis), but their `VisibilityRange` is the empty range
    /// `[view, view)`, so Bevy culls them until the camera comes
    /// back within view distance. They are not newly spawned from
    /// beyond the load radius. Mesh-wise they share Far's
    /// decimated category (see [`LodBand::uses_decimated_mesh`]).
    Beyond,
}

impl LodBand {
    /// Mesh category for this band: Far (and Beyond, which shares
    /// the category so Far<->Beyond moves never remesh — it is
    /// culled by its empty `VisibilityRange` either way) render the
    /// 2x-decimated mesh; Near/Mid render the full-resolution mesh.
    /// A change in this category is what forces a despawn+respawn
    /// when a chunk crosses the Mid/Far boundary.
    pub fn uses_decimated_mesh(self) -> bool {
        matches!(self, LodBand::Far | LodBand::Beyond)
    }
    /// Distance range (metres) covered by this band, given the
    /// ascending `[near, mid, far]` boundaries.
    pub fn range_m(self, lod_distances_m: [f32; 3]) -> (f32, f32) {
        let [a, b, c] = lod_distances_m;
        match self {
            LodBand::Near => (0.0, a),
            LodBand::Mid => (a, b),
            LodBand::Far => (b, c),
            LodBand::Beyond => (c, c),
        }
    }
}

/// Band for a camera distance (metres) under explicit boundaries.
/// Boundaries are inclusive at the low edge of each band:
/// `d < a` → Near, `a <= d < b` → Mid, `b <= d < c` → Far,
/// `d >= c` → [`LodBand::Beyond`].
pub fn lod_for_distance(distance_m: f32, lod_distances_m: [f32; 3]) -> LodBand {
    let [a, b, c] = lod_distances_m;
    if distance_m < a {
        LodBand::Near
    } else if distance_m < b {
        LodBand::Mid
    } else if distance_m < c {
        LodBand::Far
    } else {
        LodBand::Beyond
    }
}

impl ChunkStreamConfig {
    /// Band for a camera distance using this config's boundaries.
    pub fn lod_for_distance(&self, distance_m: f32) -> LodBand {
        lod_for_distance(distance_m, self.lod_distances_m)
    }

    /// Should a chunk at XZ distance `dist_chunks` (chunk units from
    /// the camera chunk) be loaded? Inclusive of the load radius.
    /// Pure-core predicate (the spawn loop encodes the same radius
    /// via the desired disc); exercised by unit tests.
    #[allow(dead_code)]
    pub fn should_load(&self, dist_chunks: f32) -> bool {
        dist_chunks <= self.load_radius_chunks as f32
    }

    /// Should a managed chunk at XZ distance `dist_chunks` be
    /// unloaded? Strictly beyond the unload radius. Between the
    /// load and unload radii neither predicate fires — that gap is
    /// the hysteresis band that prevents load/unload thrash when
    /// the camera hovers near the load boundary.
    pub fn should_unload(&self, dist_chunks: f32) -> bool {
        dist_chunks > self.unload_radius_chunks as f32
    }

    /// True when `dist_chunks` is inside the hysteresis band:
    /// too far to load, too near to unload.
    #[allow(dead_code)]
    pub fn in_hysteresis_band(&self, dist_chunks: f32) -> bool {
        !self.should_load(dist_chunks) && !self.should_unload(dist_chunks)
    }

    /// Desired chunk columns (XZ disc) around `center` under this
    /// config's load radius. See [`desired_chunks`].
    pub fn desired_chunks(&self, center: IVec3) -> Vec<IVec3> {
        desired_chunks(center, self.load_radius_chunks)
    }
}

/// Chunk coordinate containing a world position, using floor
/// division by the chunk world size so negative coordinates are
/// correct: x in `[-8, 0)` is chunk `-1`, x in `[0, 8)` is chunk `0`.
pub fn chunk_coord_of(world_pos: Vec3) -> IVec3 {
    let cell = CHUNK_WORLD_SIZE;
    IVec3::new(
        (world_pos.x / cell).floor() as i32,
        (world_pos.y / cell).floor() as i32,
        (world_pos.z / cell).floor() as i32,
    )
}

/// XZ disc of chunk coordinates around `center` with radius
/// `radius_chunks`: all `(dx, dz)` with `dx*dx + dz*dz <= r*r`, at
/// `y = center.y`. Counts: r=0 → 1, r=1 → 5, r=2 → 13.
/// Enumeration order is deterministic (z outer, x inner, ascending).
pub fn desired_chunks(center: IVec3, radius_chunks: i32) -> Vec<IVec3> {
    let r = radius_chunks.max(0);
    let r2 = r * r;
    let mut out = Vec::new();
    for dz in -r..=r {
        for dx in -r..=r {
            if dx * dx + dz * dz <= r2 {
                out.push(IVec3::new(center.x + dx, center.y, center.z + dz));
            }
        }
    }
    out
}

/// XZ (column) distance between two chunk coordinates, in chunk
/// units. Y is ignored: streaming is column-based (see module docs).
pub fn chunk_distance_xz(a: IVec3, b: IVec3) -> f32 {
    let dx = (a.x - b.x) as f32;
    let dz = (a.z - b.z) as f32;
    (dx * dx + dz * dz).sqrt()
}

/// World-space centre of a chunk.
pub fn chunk_center_world(coord: IVec3) -> Vec3 {
    (coord.as_vec3() * CHUNK_SIZE as f32 + (CHUNK_SIZE as f32 * 0.5)) * VOXEL_SIZE
}

/// Parse a chunk entity name into its chunk coordinate.
/// Accepts upstream's `chunk_<x>_<y>_<z>` and this module's spawned
/// form `chunk_<x>,<y>,<z>`; anything else returns `None`.
pub fn parse_chunk_name(name: &str) -> Option<IVec3> {
    let rest = name.strip_prefix("chunk_")?;
    let normalized: String = rest
        .chars()
        .map(|c| if c == ',' { '_' } else { c })
        .collect();
    let mut parts = normalized.split('_');
    let x: i32 = parts.next()?.parse().ok()?;
    let y: i32 = parts.next()?.parse().ok()?;
    let z: i32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(IVec3::new(x, y, z))
}

/// 2x-decimate one chunk of `grid` for the Far LOD band: builds a
/// fresh [`VoxelGrid`] of `ceil(extent / 2)` voxels per axis, where
/// `extent` is the chunk's [`VoxelGrid::chunk_bounds_clamped`]
/// range — 16^3 for an interior chunk, shorter at the grid edges
/// (e.g. an 18-voxel remainder decimate to 9), and 0 on any axis
/// for a chunk entirely outside the grid.
///
/// Each output voxel covers the 2x2x2 source block aligned to the
/// chunk origin (chunk origins are multiples of 32, hence even, so
/// this also aligns to global even coordinates) and is **solid iff
/// any source voxel in its block is solid**, where solid means
/// palette `!= 0` — the same test `render::mesh_chunk` uses (note
/// this deliberately differs from `WorldQuery::is_solid`, which
/// excludes water: the decimated grid exists only to be meshed).
/// Source voxels past a partial edge block are treated as
/// empty/unflagged.
///
/// Palette/flag choices (documented, deterministic):
/// - **Palette = first solid id in scan order**, scanning `dz`
///   outermost, then `dy`, with `dx` fastest (the same x-fastest
///   order as [`VoxelGrid::chunk_voxels`]). A mixed block therefore
///   takes the solid nearest the block's low-x/low-y/low-z corner.
/// - **`no_grapple` = any source flag set** in the block, OR'd over
///   all 8 sources (including flags sitting on empty sources, and
///   preserved even when the output voxel itself is empty).
///
/// Visual only: the result must never feed collision or queries —
/// `WorldQuery` always reads the full-res source grid. The caller
/// meshes this grid and scales the entity by [`FAR_LOD_SCALE`].
pub fn decimate_chunk(grid: &VoxelGrid, chunk: IVec3) -> VoxelGrid {
    let (min, max_exclusive) = grid.chunk_bounds_clamped(chunk);
    let extent = (max_exclusive - min).max(IVec3::ZERO);
    let out_dims = IVec3::new((extent.x + 1) / 2, (extent.y + 1) / 2, (extent.z + 1) / 2);
    let mut out = VoxelGrid::empty(out_dims);
    for oz in 0..out_dims.z {
        for oy in 0..out_dims.y {
            for ox in 0..out_dims.x {
                let base = min + IVec3::new(ox * 2, oy * 2, oz * 2);
                let mut palette: u8 = 0;
                let mut no_grapple = false;
                // Scan order: dz outer, dy, dx fastest (x-fastest,
                // matching chunk_voxels); first solid wins palette.
                for dz in 0..2 {
                    for dy in 0..2 {
                        for dx in 0..2 {
                            let src = base + IVec3::new(dx, dy, dz);
                            if src.x >= max_exclusive.x
                                || src.y >= max_exclusive.y
                                || src.z >= max_exclusive.z
                            {
                                continue;
                            }
                            let pal = grid.get(src);
                            if palette == 0 && pal != 0 {
                                palette = pal;
                            }
                            if grid.is_no_grapple(src) {
                                no_grapple = true;
                            }
                        }
                    }
                }
                let dst = IVec3::new(ox, oy, oz);
                if palette != 0 {
                    out.set(dst, palette);
                }
                if no_grapple {
                    out.set_no_grapple(dst, true);
                }
            }
        }
    }
    out
}

/// Plane-match tolerance (metres) for skirt boundary detection.
/// `render::mesh_chunk` positions are exact multiples of
/// `VOXEL_SIZE` (0.25), so this only absorbs float representation
/// noise in synthetic/hand-built meshes.
const SKIRT_PLANE_EPSILON_M: f32 = 1e-4;

fn skirt_on_plane(value: f32, plane: f32) -> bool {
    (value - plane).abs() <= SKIRT_PLANE_EPSILON_M
}

/// Outward horizontal normal for an edge lying on a vertical
/// chunk-boundary plane, or `None` when the endpoints share no such
/// plane. `extent_m` is the chunk-local extent per axis (positions
/// run `0..extent_m` per axis). X planes win over Z planes when an
/// edge qualifies for both (only possible for a degenerate corner
/// edge, which the caller's non-parallel filter then drops).
fn skirt_plane_normal(a: [f32; 3], b: [f32; 3], extent_m: Vec3) -> Option<[f32; 3]> {
    if skirt_on_plane(a[0], 0.0) && skirt_on_plane(b[0], 0.0) {
        Some([-1.0, 0.0, 0.0])
    } else if skirt_on_plane(a[0], extent_m.x) && skirt_on_plane(b[0], extent_m.x) {
        Some([1.0, 0.0, 0.0])
    } else if skirt_on_plane(a[2], 0.0) && skirt_on_plane(b[2], 0.0) {
        Some([0.0, 0.0, -1.0])
    } else if skirt_on_plane(a[2], extent_m.z) && skirt_on_plane(b[2], extent_m.z) {
        Some([0.0, 0.0, 1.0])
    } else {
        None
    }
}

/// Quantized position key for positional edge deduplication.
type SkirtPositionKey = (i64, i64, i64);

/// Undirected positional edge key: a pair of quantized positions.
type SkirtPositionalEdgeKey = (SkirtPositionKey, SkirtPositionKey);

/// Dominant-axis triangle normal, as a signed axis tuple.
type SkirtTriangleNormalKey = (i32, i32, i32);

/// Per-positional-edge info: triangle use count plus the distinct
/// dominant-axis face normals seen on that edge.
type SkirtPositionalEdgeInfo = (usize, HashSet<SkirtTriangleNormalKey>);

/// Quantized position key for positional edge deduplication.
/// `mesh_chunk` duplicates corner positions across quads with
/// bit-identical floats; quantization at 1e-4 m also absorbs
/// hand-built synthetic duplicates.
fn skirt_position_key(p: [f32; 3]) -> SkirtPositionKey {
    (
        (p[0] * 10_000.0).round() as i64,
        (p[1] * 10_000.0).round() as i64,
        (p[2] * 10_000.0).round() as i64,
    )
}

/// Dominant-axis unit normal of a triangle, as signed axis tuple
/// (greedy voxel faces are axis-aligned). Degenerate triangles map
/// to `(0, 0, 0)`.
fn skirt_triangle_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> SkirtTriangleNormalKey {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let axis = (0..3)
        .max_by(|&i, &j| {
            n[i as usize]
                .abs()
                .partial_cmp(&n[j as usize].abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(0);
    if n[axis as usize].abs() <= SKIRT_PLANE_EPSILON_M {
        return (0, 0, 0);
    }
    let s = n[axis as usize].signum() as i32;
    match axis {
        0 => (s, 0, 0),
        1 => (0, s, 0),
        _ => (0, 0, s),
    }
}

/// Append downward border skirts to a chunk-local mesh in place.
///
/// A skirt is a vertical curtain extruded `depth_m` straight down
/// from one boundary edge: two new bottom vertices at
/// `(x, y - depth_m, z)` of the edge endpoints, carrying the
/// outward horizontal normal of the boundary plane (away from the
/// chunk centre) and the source endpoint colours darkened by
/// [`SKIRT_DARKEN_FACTOR`] (RGB only). The top corners reuse the
/// source vertices, so each skirt adds exactly 2 vertices and
/// 2 triangles. Winding is chosen so the geometric normal matches
/// the outward normal (front-facing from outside the chunk).
///
/// # Which edges get skirts
///
/// Adapted to `render::mesh_chunk`'s actual output — *unwelded*
/// quads (4 fresh vertices per quad, positions duplicated at
/// shared corners):
///
/// 1. The undirected edge **by vertex index** is used by exactly
///    one triangle. On greedy output that is every quad perimeter
///    edge (the quad diagonal is used twice); on a welded mesh it
///    is exactly the open-boundary edges.
/// 2. Both endpoints lie on the same vertical chunk-boundary plane
///    (`x ≈ 0`, `x ≈ extent_m.x`, `z ≈ 0`, or `z ≈ extent_m.z`
///    within [`SKIRT_PLANE_EPSILON_M`]).
/// 3. The edge is not parallel to the down direction (no vertical
///    edges — extruding those would be zero-area) and not lying in
///    a horizontal chunk-boundary plane (`y ≈ 0` or
///    `y ≈ extent_m.y` both endpoints): top/bottom layer edges are
///    untouched in v1 (documented limit).
/// 4. Silhouette check on the *positional* edge: it is used by a
///    single triangle, or by triangles with more than one dominant
///    face normal (e.g. the top face meeting a border side face).
///    This drops horizontal seams between stacked coplanar border
///    quads, which would otherwise paint a spurious curtain strip
///    across a flat border face.
/// 5. Deduplicated by *positional* undirected edge: where a top
///    face and a side face share a boundary edge with distinct
///    vertex indices, only the first-encountered skirt is appended.
///
/// Interior edges never qualify (rule 2). Empty meshes, non-finite
/// or non-positive `extent_m`/`depth_m`, out-of-range indices, and
/// trailing partial triangles are skipped without panicking; a
/// mesh with no qualifying edge is left unchanged.
///
/// Only the original triangles are considered — appended skirt
/// triangles are never themselves skirted.
pub fn add_border_skirts(data: &mut ChunkMeshData, extent_m: Vec3, depth_m: f32) {
    if data.positions.is_empty()
        || data.indices.is_empty()
        || !depth_m.is_finite()
        || depth_m <= 0.0
        || !extent_m.x.is_finite()
        || !extent_m.y.is_finite()
        || !extent_m.z.is_finite()
        || extent_m.x <= 0.0
        || extent_m.y <= 0.0
        || extent_m.z <= 0.0
    {
        return;
    }
    let pos_of = |data: &ChunkMeshData, idx: u32| data.positions.get(idx as usize).copied();

    // Pass 1: index-edge triangle counts + positional edge info.
    let mut index_counts: HashMap<(u32, u32), usize> = HashMap::new();
    let mut positional: HashMap<SkirtPositionalEdgeKey, SkirtPositionalEdgeInfo> = HashMap::new();
    // Manual index stepping over complete triangles only (a trailing
    // partial triangle is ignored), mirroring `decode_rle_runs` in
    // `shared::map_format`; `tri_start` advances before any
    // `continue`, so skipped triangles are not revisited.
    let mut tri_start = 0;
    while tri_start + 3 <= data.indices.len() {
        let tri = &data.indices[tri_start..tri_start + 3];
        tri_start += 3;
        let (Some(pa), Some(pb), Some(pc)) = (
            pos_of(data, tri[0]),
            pos_of(data, tri[1]),
            pos_of(data, tri[2]),
        ) else {
            continue;
        };
        let normal = skirt_triangle_normal(pa, pb, pc);
        let tri_pos = [pa, pb, pc];
        for e in 0..3 {
            let (i, j) = (tri[e], tri[(e + 1) % 3]);
            if i != j {
                *index_counts.entry((i.min(j), i.max(j))).or_default() += 1;
            }
            let (ka, kb) = (
                skirt_position_key(tri_pos[e]),
                skirt_position_key(tri_pos[(e + 1) % 3]),
            );
            let key = if ka <= kb { (ka, kb) } else { (kb, ka) };
            let entry = positional.entry(key).or_insert_with(|| (0, HashSet::new()));
            entry.0 += 1;
            entry.1.insert(normal);
        }
    }

    // Pass 2: collect qualifying edges (first occurrence wins after
    // positional dedup) in triangle scan order, oriented so that
    // `down x edge` points along the outward normal — that makes
    // both skirt triangles front-facing outward.
    let mut candidates: Vec<(u32, u32, [f32; 3])> = Vec::new();
    let mut seen_positional: HashSet<SkirtPositionalEdgeKey> = HashSet::new();
    // Same manual triangle stepping as pass 1.
    let mut tri_start = 0;
    while tri_start + 3 <= data.indices.len() {
        let tri = &data.indices[tri_start..tri_start + 3];
        tri_start += 3;
        for e in 0..3 {
            let (i, j) = (tri[e], tri[(e + 1) % 3]);
            if i == j || index_counts.get(&(i.min(j), i.max(j))).copied() != Some(1) {
                continue;
            }
            let (Some(pa), Some(pb)) = (pos_of(data, i), pos_of(data, j)) else {
                continue;
            };
            // Horizontal component must be non-trivial (rule 3).
            if (pb[0] - pa[0]).abs() <= SKIRT_PLANE_EPSILON_M
                && (pb[2] - pa[2]).abs() <= SKIRT_PLANE_EPSILON_M
            {
                continue;
            }
            // Edges lying in the chunk's y planes are untouched (v1).
            if (skirt_on_plane(pa[1], 0.0) && skirt_on_plane(pb[1], 0.0))
                || (skirt_on_plane(pa[1], extent_m.y) && skirt_on_plane(pb[1], extent_m.y))
            {
                continue;
            }
            let Some(normal) = skirt_plane_normal(pa, pb, extent_m) else {
                continue;
            };
            let (ka, kb) = (skirt_position_key(pa), skirt_position_key(pb));
            let pos_key = if ka <= kb { (ka, kb) } else { (kb, ka) };
            // Rule 4: single-triangle positional edge, or a
            // silhouette between differently-oriented faces.
            match positional.get(&pos_key) {
                Some((1, _)) => {}
                Some((_, normals)) if normals.len() > 1 => {}
                _ => continue,
            }
            if !seen_positional.insert(pos_key) {
                continue;
            }
            // down x edge = (-(bz-az), 0, bx-ax) for down = (0,-1,0).
            let cross = [-(pb[2] - pa[2]), 0.0, pb[0] - pa[0]];
            let dot = cross[0] * normal[0] + cross[2] * normal[2];
            if dot.abs() <= SKIRT_PLANE_EPSILON_M {
                continue;
            }
            candidates.push(if dot < 0.0 {
                (j, i, normal)
            } else {
                (i, j, normal)
            });
        }
    }

    // Pass 3: append one skirt quad per candidate. Top corners
    // reuse the source vertex indices; bottom corners are new.
    for (a_idx, b_idx, normal) in candidates {
        let (Some(pa), Some(pb)) = (pos_of(data, a_idx), pos_of(data, b_idx)) else {
            continue;
        };
        if data.positions.len() > u32::MAX as usize - 1 {
            break;
        }
        let darkened = |idx: u32| {
            let c = data
                .colors
                .get(idx as usize)
                .copied()
                .unwrap_or([0.0, 0.0, 0.0, 1.0]);
            [
                c[0] * SKIRT_DARKEN_FACTOR,
                c[1] * SKIRT_DARKEN_FACTOR,
                c[2] * SKIRT_DARKEN_FACTOR,
                c[3],
            ]
        };
        let (ca, cb) = (darkened(a_idx), darkened(b_idx));
        let base = data.positions.len() as u32;
        data.positions.push([pa[0], pa[1] - depth_m, pa[2]]);
        data.positions.push([pb[0], pb[1] - depth_m, pb[2]]);
        data.normals.push(normal);
        data.normals.push(normal);
        data.colors.push(ca);
        data.colors.push(cb);
        // (a, a', b) and (a', b', b): geometric normal = down x edge.
        data.indices
            .extend_from_slice(&[a_idx, base, b_idx, base, base + 1, b_idx]);
    }
}

// ---------------------------------------------------------------------------
// Bevy layer
// ---------------------------------------------------------------------------

/// Bookkeeping on every streaming-managed chunk entity: its chunk
/// coordinate and the LOD band it was last assigned.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkCoord {
    pub coord: IVec3,
    pub lod: LodBand,
}

fn visibility_range_for_band(band: LodBand, cfg: &ChunkStreamConfig) -> VisibilityRange {
    let (start, end) = band.range_m(cfg.lod_distances_m);
    let mut range = VisibilityRange::abrupt(start, end);
    // Measure distance to the chunk AABB centre, matching the
    // centre-based band computation in the streaming system (the
    // entity origin is the chunk's world-minimum corner).
    range.use_aabb = true;
    range
}

/// Mesh data for one chunk in the mesh category `band` calls for:
/// decimated bands mesh a throwaway [`decimate_chunk`] grid over
/// its own `[0, dims)` range (positions stay chunk-local, 0..4 m
/// for an interior chunk, and the entity scale of
/// [`FAR_LOD_SCALE`] stretches them over the chunk) and append
/// border skirts ([`add_border_skirts`]); full bands mesh the
/// shared grid directly. The decimated grid is never stored —
/// collision/queries always read the full-res `WorldGrid`.
fn chunk_mesh_data(grid: &VoxelGrid, coord: IVec3, band: LodBand) -> ChunkMeshData {
    if band.uses_decimated_mesh() {
        let decimated = decimate_chunk(grid, coord);
        let mut data = mesh_chunk(&decimated, IVec3::ZERO, decimated.dims);
        // Skirt constants, derived from `mesh_chunk`'s output
        // convention (chunk-local metres, `(pos - chunk_lo) *
        // VOXEL_SIZE`, here with `chunk_lo = IVec3::ZERO` on the
        // decimated grid): the local extent per axis is
        // `dims * VOXEL_SIZE` — 16 * 0.25 = 4.0 m for an interior
        // chunk, shorter on grid-edge chunks, which is why the
        // extent is per-axis rather than a fixed 4.0. Depth is
        // [`SKIRT_DEPTH_M`] pre-scale: the entity scale of 2.0
        // stretches the 0.25 m local skirt to 0.5 m world, matching
        // `FAR_LOD_SCALE`'s stretch of one decimated voxel. Skirt
        // vertices only move `y` down, so the 0..4 m local bounds
        // the `FAR_LOD_SCALE` transform relies on are preserved.
        let extent_m = decimated.dims.as_vec3() * VOXEL_SIZE;
        add_border_skirts(&mut data, extent_m, SKIRT_DEPTH_M);
        data
    } else {
        let (min, max) = VoxelGrid::chunk_bounds(coord);
        mesh_chunk(grid, min, max)
    }
}

/// Spawn one managed chunk entity (managed name convention,
/// [`ChunkCoord`], band `VisibilityRange`); decimated bands get
/// the [`FAR_LOD_SCALE`] transform scale about the chunk origin.
/// Updates `stats` like the inline spawn it replaces. Assumes
/// `data` is non-empty (callers check [`ChunkMeshData::is_empty`]
/// first and cache empties instead).
#[allow(clippy::too_many_arguments)]
fn spawn_managed_chunk(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    material: &Handle<StandardMaterial>,
    coord: IVec3,
    band: LodBand,
    cfg: &ChunkStreamConfig,
    data: ChunkMeshData,
    stats: Option<&mut RenderStats>,
) {
    let vertices = data.positions.len() as u32;
    let indices = data.indices.len() as u32;
    let world_min = (coord * CHUNK_SIZE).as_vec3() * VOXEL_SIZE;
    let mut transform = Transform::from_translation(world_min);
    if band.uses_decimated_mesh() {
        transform.scale = Vec3::splat(FAR_LOD_SCALE);
    }
    commands.spawn((
        Mesh3d(meshes.add(data.to_mesh())),
        MeshMaterial3d(material.clone()),
        transform,
        ChunkCoord { coord, lod: band },
        visibility_range_for_band(band, cfg),
        Name::new(format!("chunk_{},{},{}", coord.x, coord.y, coord.z)),
    ));
    if let Some(stats) = stats {
        stats.chunks_spawned += 1;
        stats.total_vertices += vertices;
        stats.total_indices += indices;
    }
}

struct StreamState {
    /// Time since the last completed streaming pass. Starts at
    /// `f32::MAX` (overdue) so the first Update pass runs immediately
    /// and adopts upstream's Startup chunks; resets to `0.0` after
    /// each completed pass, then accumulates `dt` until
    /// `check_interval_s` elapses.
    elapsed_s: f32,
    /// Chunks that meshed empty at full resolution (air layers of
    /// the static grid); caching them avoids re-meshing air every
    /// tick. The world grid is static in v1, so this never needs
    /// invalidation. Kept separate from the decimated cache below:
    /// a fully-buried solid chunk meshes empty at full res (all
    /// faces culled against solid neighbours) but non-empty when
    /// decimated (its isolated grid's border faces show), so one
    /// band's emptiness must not suppress the other's spawn.
    empty_chunks: HashSet<IVec3>,
    /// As `empty_chunks`, for the decimated mesh category: a chunk
    /// decimate-meshes empty iff it has no solid source voxel.
    empty_decimated_chunks: HashSet<IVec3>,
    /// Config the last completed pass ran with. A preset-driven
    /// config change forces every managed chunk's `VisibilityRange`
    /// to be refreshed on the next pass, even when its `LodBand`
    /// enum is unchanged (the band's metre range moved).
    last_config: Option<ChunkStreamConfig>,
}

impl Default for StreamState {
    fn default() -> Self {
        Self {
            // Overdue sentinel: the first Update pass runs
            // immediately to adopt upstream's Startup chunks.
            elapsed_s: f32::MAX,
            empty_chunks: HashSet::new(),
            empty_decimated_chunks: HashSet::new(),
            last_config: None,
        }
    }
}

/// Advance the chunk-streaming throttle clock by `dt` seconds.
///
/// Pure and deterministic: the streaming system previously overloaded
/// `0.0` as both "just completed a pass" and "first run, overdue", so
/// every completed pass immediately fired the overdue sentinel on the
/// next frame and `stream_chunks` ran every frame. Overdue is now an
/// explicit initial value (`f32::MAX`), and this helper guards the
/// accumulation:
/// - a non-finite `elapsed_s` (including `NaN` and infinities) is
///   treated as overdue and normalized to exactly `f32::MAX`;
/// - a non-finite or non-positive `dt` leaves `elapsed_s` unchanged
///   (a zero-length or bogus frame never consumes the throttle);
/// - otherwise `elapsed_s + dt` saturates to `f32::MAX` instead of
///   overflowing to infinity.
pub fn stream_throttle_elapsed(elapsed_s: f32, dt: f32) -> f32 {
    if !elapsed_s.is_finite() {
        return f32::MAX;
    }
    if !dt.is_finite() || dt <= 0.0 {
        return elapsed_s;
    }
    let next = elapsed_s + dt;
    if next.is_finite() { next } else { f32::MAX }
}

/// Whether a throttled chunk-streaming pass is due this frame.
///
/// Pure and deterministic. `elapsed_s` is the time accumulated since
/// the last completed pass (or the `f32::MAX` overdue sentinel on the
/// very first Update). Returns `true` when:
/// - `elapsed_s` is non-finite (overdue); or
/// - `check_interval_s` is non-finite or non-positive (a disabled or
///   bogus interval never throttles); or
/// - `elapsed_s >= check_interval_s`.
///
/// The old code checked `if elapsed_s == 0.0 { elapsed_s = f32::MAX }`
/// at the top of `stream_chunks` and reset `elapsed_s = 0.0` after
/// each completed pass. That sentinel collision re-armed "overdue" on
/// the very next frame, so the streaming pass ran every frame instead
/// of once per `check_interval_s` (0.25 s by default). With the
/// explicit `f32::MAX` initial value, the first pass is still
/// immediate and later passes only run once the interval elapses.
pub fn stream_pass_due(elapsed_s: f32, check_interval_s: f32) -> bool {
    if !elapsed_s.is_finite() {
        return true;
    }
    if !check_interval_s.is_finite() || check_interval_s <= 0.0 {
        return true;
    }
    elapsed_s >= check_interval_s
}

#[allow(clippy::too_many_arguments)]
fn stream_chunks(
    time: Res<Time>,
    cfg: Option<Res<ChunkStreamConfig>>,
    mut state: Local<StreamState>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    grid: Option<Res<WorldGrid>>,
    mat: Option<Res<ChunkMaterial>>,
    mut stats: Option<ResMut<RenderStats>>,
    world_cameras: Query<&GlobalTransform, With<crate::game::WorldCamera>>,
    any_cameras: Query<&GlobalTransform, With<Camera3d>>,
    managed: Query<(Entity, &ChunkCoord, Option<&VisibilityRange>)>,
    unadopted: Query<(Entity, &Name), Without<ChunkCoord>>,
) {
    // Config resource (kept in sync with the active quality preset
    // by `sync_config_from_preset`); fall back to the Low defaults
    // if `install` somehow has not run yet.
    let cfg = cfg.as_deref().cloned().unwrap_or_default();
    // `StreamState::default()` starts `elapsed_s` at `f32::MAX`
    // (overdue), so the first pass runs immediately; afterwards each
    // completed pass resets it to `0.0` and this accumulates `dt`
    // until `check_interval_s` elapses.
    state.elapsed_s = stream_throttle_elapsed(state.elapsed_s, time.delta_secs());
    if !stream_pass_due(state.elapsed_s, cfg.check_interval_s) {
        return;
    }
    // Resources/camera are required; if any is missing (e.g. this
    // system somehow runs before render::install/Startup), retry
    // next frame instead of consuming the throttle window.
    let Some(grid) = grid else { return };
    let Some(mat) = mat else { return };
    // Prefer game's WorldCamera; fall back to any Camera3d (the
    // viewmodel camera sits at the player, so its chunk agrees).
    let camera_pos = world_cameras
        .iter()
        .next()
        .or_else(|| any_cameras.iter().next())
        .map(|t| t.translation());
    let Some(camera_pos) = camera_pos else { return };
    state.elapsed_s = 0.0;
    // Preset-driven config change since the last completed pass?
    // Forces a VisibilityRange refresh below even where a chunk's
    // LodBand enum is unchanged but its metre range moved.
    let config_changed = state.last_config.as_ref() != Some(&cfg);

    let center = chunk_coord_of(camera_pos);
    let mut loaded: HashSet<IVec3> = HashSet::new();

    // 1) Existing managed chunks: despawn beyond unload radius,
    //    refresh VisibilityRange when the LOD band changes (or the
    //    whole config changed with the preset since the last pass).
    //    A mesh-category change (full <-> decimated) instead
    //    despawns and respawns the entity in the same pass, so no
    //    duplicate ever coexists (commands are deferred and the
    //    coord is marked loaded below, keeping step 3 out).
    for (entity, cc, range) in managed.iter() {
        let coord = cc.coord;
        let dist_chunks = chunk_distance_xz(coord, center);
        if cfg.should_unload(dist_chunks) {
            commands.entity(entity).despawn();
            if let Some(stats) = stats.as_deref_mut() {
                stats.chunks_spawned = stats.chunks_spawned.saturating_sub(1);
            }
            continue;
        }
        let dist_m = (chunk_center_world(coord) - camera_pos).length();
        let band = cfg.lod_for_distance(dist_m);
        if band.uses_decimated_mesh() != cc.lod.uses_decimated_mesh() {
            commands.entity(entity).despawn();
            if let Some(stats) = stats.as_deref_mut() {
                stats.chunks_spawned = stats.chunks_spawned.saturating_sub(1);
            }
            let data = chunk_mesh_data(grid.get(), coord, band);
            if data.is_empty() {
                // Reachable leaving Far for a fully-buried chunk
                // (decimated shell exists, full mesh has no exposed
                // face): cache per category and spawn nothing.
                if band.uses_decimated_mesh() {
                    state.empty_decimated_chunks.insert(coord);
                } else {
                    state.empty_chunks.insert(coord);
                }
                if let Some(stats) = stats.as_deref_mut() {
                    stats.chunks_empty += 1;
                }
                continue;
            }
            spawn_managed_chunk(
                &mut commands,
                &mut meshes,
                &mat.0,
                coord,
                band,
                &cfg,
                data,
                stats.as_deref_mut(),
            );
            loaded.insert(coord);
            continue;
        }
        loaded.insert(coord);
        if band != cc.lod || range.is_none() || config_changed {
            commands.entity(entity).insert((
                ChunkCoord { coord, lod: band },
                visibility_range_for_band(band, &cfg),
            ));
        }
    }

    // 2) Adopt upstream's statically spawned chunks (named
    //    `chunk_x_y_z`, no ChunkCoord yet) so they become
    //    streaming-managed without duplicating geometry. Upstream
    //    entities always carry the full mesh, so adoption in place
    //    only works for full bands (Near/Mid); a Far/Beyond chunk
    //    replaces the adopted entity with a decimated respawn.
    for (entity, name) in unadopted.iter() {
        let Some(coord) = parse_chunk_name(name.as_str()) else {
            continue;
        };
        if loaded.contains(&coord) {
            continue;
        }
        let dist_chunks = chunk_distance_xz(coord, center);
        if cfg.should_unload(dist_chunks) {
            commands.entity(entity).despawn();
            if let Some(stats) = stats.as_deref_mut() {
                stats.chunks_spawned = stats.chunks_spawned.saturating_sub(1);
            }
            continue;
        }
        let dist_m = (chunk_center_world(coord) - camera_pos).length();
        let band = cfg.lod_for_distance(dist_m);
        if band.uses_decimated_mesh() {
            commands.entity(entity).despawn();
            if let Some(stats) = stats.as_deref_mut() {
                stats.chunks_spawned = stats.chunks_spawned.saturating_sub(1);
            }
            let data = chunk_mesh_data(grid.get(), coord, band);
            if data.is_empty() {
                state.empty_decimated_chunks.insert(coord);
                if let Some(stats) = stats.as_deref_mut() {
                    stats.chunks_empty += 1;
                }
                continue;
            }
            spawn_managed_chunk(
                &mut commands,
                &mut meshes,
                &mat.0,
                coord,
                band,
                &cfg,
                data,
                stats.as_deref_mut(),
            );
            loaded.insert(coord);
            continue;
        }
        loaded.insert(coord);
        commands.entity(entity).insert((
            ChunkCoord { coord, lod: band },
            visibility_range_for_band(band, &cfg),
        ));
    }

    // 3) Spawn missing chunks for desired columns (all Y layers in
    //    bounds), meshing real geometry from the shared WorldGrid —
    //    decimated for Far/Beyond, full for Near/Mid.
    let dims = grid.get().dims;
    let n_chunks = IVec3::new(
        (dims.x + CHUNK_SIZE - 1) / CHUNK_SIZE,
        (dims.y + CHUNK_SIZE - 1) / CHUNK_SIZE,
        (dims.z + CHUNK_SIZE - 1) / CHUNK_SIZE,
    );
    for column in cfg.desired_chunks(center) {
        for cy in 0..n_chunks.y {
            let coord = IVec3::new(column.x, cy, column.z);
            if coord.x < 0
                || coord.z < 0
                || coord.x >= n_chunks.x
                || coord.z >= n_chunks.z
                || loaded.contains(&coord)
            {
                continue;
            }
            let dist_m = (chunk_center_world(coord) - camera_pos).length();
            let band = cfg.lod_for_distance(dist_m);
            let empty_cache = if band.uses_decimated_mesh() {
                &state.empty_decimated_chunks
            } else {
                &state.empty_chunks
            };
            if empty_cache.contains(&coord) {
                continue;
            }
            let data = chunk_mesh_data(grid.get(), coord, band);
            if data.is_empty() {
                if band.uses_decimated_mesh() {
                    state.empty_decimated_chunks.insert(coord);
                } else {
                    state.empty_chunks.insert(coord);
                }
                if let Some(stats) = stats.as_deref_mut() {
                    stats.chunks_empty += 1;
                }
                continue;
            }
            spawn_managed_chunk(
                &mut commands,
                &mut meshes,
                &mat.0,
                coord,
                band,
                &cfg,
                data,
                stats.as_deref_mut(),
            );
            loaded.insert(coord);
        }
    }
    state.last_config = Some(cfg);
}

/// Keep the [`ChunkStreamConfig`] resource in step with the active
/// quality preset. Upstream emits no preset-change signal: the
/// preset is mutated in place on the `QualitySettings` resource by
/// render's adapter probe and F2 handler and by the settings menu,
/// so this observer polls it every frame (chained before
/// [`stream_chunks`]) and rewrites the config only when the derived
/// value actually changes. The throttle interval is preserved
/// across preset switches. Effect latency: the observer updates
/// the resource within a frame; `stream_chunks` applies it on its
/// next throttled pass (≤ `check_interval_s`).
fn sync_config_from_preset(
    quality: Option<Res<QualitySettings>>,
    cfg: Option<ResMut<ChunkStreamConfig>>,
) {
    let Some(quality) = quality else { return };
    let Some(mut cfg) = cfg else { return };
    let view_distance_m = quality.view_distance();
    let mut next = config_for_view_distance(view_distance_m);
    next.check_interval_s = cfg.check_interval_s;
    if *cfg != next {
        info!(
            "chunk_stream: preset view_distance={:.0}m -> load_radius {}->{} chunks, unload_radius {}->{} chunks, lod {:?} m",
            view_distance_m,
            cfg.load_radius_chunks,
            next.load_radius_chunks,
            cfg.unload_radius_chunks,
            next.unload_radius_chunks,
            next.lod_distances_m,
        );
        *cfg = next;
    }
}

/// Wiring entry point (see docs/CONTRACTS.md):
/// `chunk_stream::install(&mut app);` — call after
/// `render::install(&mut app)` so `WorldGrid` exists.
///
/// The `ChunkStreamConfig` resource is initialised from the
/// currently active preset when `QualitySettings` is already
/// inserted (the `main.rs` wiring order: render before
/// chunk_stream); otherwise it falls back to the Low defaults.
/// That initial value is provisional — `render::install` inserts
/// the Medium default, after which the adapter probe, the menu's
/// persisted-settings apply (menu installs after this module in
/// `main.rs`), F2, or the settings menu can all change the preset
/// — so [`sync_config_from_preset`] re-derives it from
/// `QualitySettings::view_distance()` every frame, chained before
/// [`stream_chunks`]. No `render.rs` accessor was needed:
/// `QualitySettings::view_distance()` already exists.
pub fn install(app: &mut App) {
    let initial_view_distance_m = app
        .world_mut()
        .get_resource_mut::<QualitySettings>()
        .map(|q| q.view_distance());
    let cfg = initial_view_distance_m
        .map(config_for_view_distance)
        .unwrap_or_default();
    app.insert_resource(cfg.clone());
    app.add_systems(Update, (sync_config_from_preset, stream_chunks).chain());
    info!(
        "chunk_stream: preset view_distance={:.0} m, load_radius={} chunks ({} m), unload_radius={} chunks, hysteresis={:.0} m, lod={:?} m, check={:.2} s",
        cfg.lod_distances_m[2],
        cfg.load_radius_chunks,
        cfg.load_radius_chunks * CHUNK_WORLD_SIZE as i32,
        cfg.unload_radius_chunks,
        cfg.hysteresis_m,
        cfg.lod_distances_m,
        cfg.check_interval_s,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_coord_of_positive_boundaries() {
        assert_eq!(chunk_coord_of(Vec3::ZERO), IVec3::new(0, 0, 0));
        assert_eq!(
            chunk_coord_of(Vec3::new(7.99, 0.0, 0.0)),
            IVec3::new(0, 0, 0)
        );
        assert_eq!(
            chunk_coord_of(Vec3::new(8.0, 0.0, 0.0)),
            IVec3::new(1, 0, 0)
        );
        assert_eq!(
            chunk_coord_of(Vec3::new(15.99, 8.0, 23.99)),
            IVec3::new(1, 1, 2)
        );
        assert_eq!(
            chunk_coord_of(Vec3::new(200.0, 0.0, -1.0)),
            IVec3::new(25, 0, -1)
        );
    }

    #[test]
    fn chunk_coord_of_negatives_floor_division() {
        assert_eq!(
            chunk_coord_of(Vec3::new(-0.1, 0.0, 0.0)),
            IVec3::new(-1, 0, 0)
        );
        assert_eq!(
            chunk_coord_of(Vec3::new(-8.0, 0.0, 0.0)),
            IVec3::new(-1, 0, 0)
        );
        assert_eq!(
            chunk_coord_of(Vec3::new(-8.1, -8.1, -16.0)),
            IVec3::new(-2, -2, -2)
        );
        assert_eq!(
            chunk_coord_of(Vec3::new(-0.1, -0.1, -0.1)),
            IVec3::new(-1, -1, -1)
        );
    }

    #[test]
    fn desired_chunks_disc_counts() {
        let c = IVec3::new(10, 3, -5);
        assert_eq!(desired_chunks(c, 0), vec![c]);
        // r=1: centre + 4 neighbours (diagonals are sqrt2 > 1).
        let r1 = desired_chunks(c, 1);
        assert_eq!(r1.len(), 5);
        assert!(r1.iter().all(|v| v.y == 3));
        assert!(r1.contains(&IVec3::new(11, 3, -5)));
        assert!(r1.contains(&IVec3::new(10, 3, -6)));
        assert!(
            !r1.contains(&IVec3::new(11, 3, -6)),
            "diagonal outside r=1 disc"
        );
        // r=2: 13-cell disc.
        let r2 = desired_chunks(c, 2);
        assert_eq!(r2.len(), 13);
        assert!(r2.contains(&IVec3::new(12, 3, -5)));
        assert!(r2.contains(&IVec3::new(11, 3, -6)));
        assert!(!r2.contains(&IVec3::new(12, 3, -7)));
        // Negative radius clamps to the centre cell.
        assert_eq!(desired_chunks(c, -3), vec![c]);
    }

    #[test]
    fn desired_chunks_via_config_uses_load_radius() {
        let cfg = ChunkStreamConfig::default();
        let center = IVec3::new(0, 1, 0);
        let got = cfg.desired_chunks(center);
        assert_eq!(got, desired_chunks(center, cfg.load_radius_chunks));
    }

    #[test]
    fn lod_for_distance_boundaries() {
        let d = [50.0, 100.0, 150.0];
        assert_eq!(lod_for_distance(0.0, d), LodBand::Near);
        assert_eq!(lod_for_distance(49.99, d), LodBand::Near);
        assert_eq!(lod_for_distance(50.0, d), LodBand::Mid);
        assert_eq!(lod_for_distance(99.99, d), LodBand::Mid);
        assert_eq!(lod_for_distance(100.0, d), LodBand::Far);
        assert_eq!(lod_for_distance(149.99, d), LodBand::Far);
        assert_eq!(lod_for_distance(150.0, d), LodBand::Beyond);
        assert_eq!(lod_for_distance(10_000.0, d), LodBand::Beyond);
        // Method agrees with the free function.
        let cfg = ChunkStreamConfig::default();
        assert_eq!(cfg.lod_for_distance(75.0), LodBand::Mid);
        // Beyond range is the empty visibility range [far, far).
        assert_eq!(LodBand::Beyond.range_m(d), (150.0, 150.0));
        assert_eq!(LodBand::Near.range_m(d), (0.0, 50.0));
    }

    #[test]
    fn hysteresis_between_radii_neither_loads_nor_unloads() {
        let cfg = ChunkStreamConfig::default();
        assert!(cfg.unload_radius_chunks > cfg.load_radius_chunks);
        // At/within load radius: loads, never unloads.
        assert!(cfg.should_load(cfg.load_radius_chunks as f32));
        assert!(!cfg.should_unload(cfg.load_radius_chunks as f32));
        // Between radii (exclusive of load, inclusive of unload):
        // neither newly loads nor unloads.
        let between = (cfg.load_radius_chunks + cfg.unload_radius_chunks) as f32 / 2.0;
        assert!(!cfg.should_load(between), "between radii must not load");
        assert!(!cfg.should_unload(between), "between radii must not unload");
        assert!(cfg.in_hysteresis_band(between));
        assert!(cfg.in_hysteresis_band(cfg.unload_radius_chunks as f32));
        // Beyond unload radius: unloads.
        assert!(cfg.should_unload(cfg.unload_radius_chunks as f32 + 0.01));
        assert!(!cfg.should_load(cfg.unload_radius_chunks as f32 + 0.01));
        // Documented metres agree with the chunk gap.
        assert_eq!(
            (cfg.unload_radius_chunks - cfg.load_radius_chunks) as f32 * CHUNK_WORLD_SIZE,
            cfg.hysteresis_m
        );
        // Plan-derived Low defaults.
        assert_eq!(cfg.load_radius_chunks, 19); // ceil(150/8)
        assert_eq!(cfg.lod_distances_m, [50.0, 100.0, 150.0]);
    }

    #[test]
    fn config_for_view_distance_150_reproduces_low_defaults_exactly() {
        let cfg = config_for_view_distance(150.0);
        assert_eq!(cfg, ChunkStreamConfig::default());
        assert_eq!(cfg.load_radius_chunks, 19); // ceil(150/8)
        assert_eq!(cfg.unload_radius_chunks, 21);
        assert_eq!(cfg.lod_distances_m, [50.0, 100.0, 150.0]);
        assert_eq!(cfg.hysteresis_m, 16.0);
        assert_eq!(cfg.check_interval_s, 0.25);
    }

    #[test]
    fn config_for_view_distance_250_medium() {
        let cfg = config_for_view_distance(250.0);
        assert_eq!(cfg.load_radius_chunks, 32); // ceil(250/8)
        assert_eq!(cfg.unload_radius_chunks, 34);
        // round(250/3)=83, round(2*250/3)=167, far = view.
        assert_eq!(cfg.lod_distances_m, [83.0, 167.0, 250.0]);
        assert_eq!(cfg.hysteresis_m, 16.0);
        assert_eq!(cfg.check_interval_s, 0.25);
    }

    #[test]
    fn config_for_view_distance_400_high() {
        let cfg = config_for_view_distance(400.0);
        assert_eq!(cfg.load_radius_chunks, 50); // ceil(400/8)
        assert_eq!(cfg.unload_radius_chunks, 52);
        // round(400/3)=133, round(2*400/3)=267, far = view.
        assert_eq!(cfg.lod_distances_m, [133.0, 267.0, 400.0]);
        assert_eq!(cfg.hysteresis_m, 16.0);
        assert_eq!(cfg.check_interval_s, 0.25);
    }

    #[test]
    fn config_for_view_distance_invalid_falls_back_to_low() {
        let low = ChunkStreamConfig::default();
        for view in [
            0.0,
            -1.0,
            -250.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(
                config_for_view_distance(view),
                low,
                "invalid view {view} must fall back to Low defaults"
            );
        }
    }

    #[test]
    fn chunk_distance_xz_ignores_y() {
        assert_eq!(
            chunk_distance_xz(IVec3::new(0, 0, 0), IVec3::new(3, 99, 4)),
            5.0
        );
        assert_eq!(
            chunk_distance_xz(IVec3::new(2, 0, 2), IVec3::new(2, 7, 2)),
            0.0
        );
    }

    #[test]
    fn parse_chunk_name_accepts_upstream_and_streamed_forms() {
        assert_eq!(parse_chunk_name("chunk_1_2_3"), Some(IVec3::new(1, 2, 3)));
        assert_eq!(parse_chunk_name("chunk_1,2,3"), Some(IVec3::new(1, 2, 3)));
        assert_eq!(
            parse_chunk_name("chunk_-1_0_12"),
            Some(IVec3::new(-1, 0, 12))
        );
        assert_eq!(
            parse_chunk_name("chunk_-1,-2,-3"),
            Some(IVec3::new(-1, -2, -3))
        );
        assert_eq!(parse_chunk_name("PLACEHOLDER_cube"), None);
        assert_eq!(parse_chunk_name("chunk_foo"), None);
        assert_eq!(parse_chunk_name("chunk_1_2"), None);
        assert_eq!(parse_chunk_name("chunk_1_2_3_4"), None);
        assert_eq!(parse_chunk_name("VoxelChunk_0_0_0"), None);
    }

    #[test]
    fn chunk_center_world_is_chunk_midpoint() {
        assert_eq!(chunk_center_world(IVec3::ZERO), Vec3::new(4.0, 4.0, 4.0));
        assert_eq!(
            chunk_center_world(IVec3::new(1, 0, -1)),
            Vec3::new(12.0, 4.0, -4.0)
        );
        // Round-trip: centre maps back to its own chunk.
        for coord in [IVec3::ZERO, IVec3::new(3, 1, -2), IVec3::new(-5, 0, 7)] {
            assert_eq!(chunk_coord_of(chunk_center_world(coord)), coord);
        }
    }

    #[test]
    fn decimate_empty_chunk_is_empty_16_cube() {
        let grid = VoxelGrid::empty(IVec3::new(64, 64, 64));
        let out = decimate_chunk(&grid, IVec3::new(1, 1, 1));
        assert_eq!(out.dims, IVec3::splat(DECIMATED_CHUNK_SIZE));
        assert_eq!(out.solid_count(), 0);
        assert_eq!(out.count_palette(0), 16 * 16 * 16);
    }

    #[test]
    fn decimate_single_solid_lands_at_halved_coords() {
        let mut grid = VoxelGrid::empty(IVec3::new(96, 96, 96));
        // Chunk (1,0,2), chunk-local (5,3,7) -> global (37,3,71).
        grid.set(IVec3::new(37, 3, 71), 7);
        let out = decimate_chunk(&grid, IVec3::new(1, 0, 2));
        assert_eq!(out.dims, IVec3::splat(16));
        assert_eq!(out.solid_count(), 1);
        // Halved (floor) chunk-local coords: (5/2, 3/2, 7/2).
        assert_eq!(out.get(IVec3::new(2, 1, 3)), 7);
    }

    #[test]
    fn decimate_solid_2x2x2_block_collapses_to_one_voxel() {
        // Dims must contain chunk (1,0,2) (z in [64, 96)): with a
        // 64^3 grid that chunk is entirely out of bounds, decimation
        // correctly clamps it to empty, and the fill below is clipped.
        let mut grid = VoxelGrid::empty(IVec3::new(96, 96, 96));
        // The whole 2x2x2 source block of output (0,0,0), chunk (1,0,2).
        grid.fill_box(IVec3::new(32, 0, 64), IVec3::new(33, 1, 65), 5);
        let out = decimate_chunk(&grid, IVec3::new(1, 0, 2));
        assert_eq!(out.solid_count(), 1);
        assert_eq!(out.get(IVec3::ZERO), 5);
    }

    #[test]
    fn decimate_edge_chunk_dims_clamped_and_partial_block() {
        // Grid 50x33x17: chunk (1,1,0) extent (18,1,17) -> (9,1,9);
        // far corner voxel (49,32,16) is a partial 1-wide block.
        let mut grid = VoxelGrid::empty(IVec3::new(50, 33, 17));
        grid.set(IVec3::new(49, 32, 16), 9);
        grid.set(IVec3::new(32, 32, 0), 4);
        let out = decimate_chunk(&grid, IVec3::new(1, 1, 0));
        assert_eq!(out.dims, IVec3::new(9, 1, 9));
        assert_eq!(out.solid_count(), 2);
        assert_eq!(out.get(IVec3::new(8, 0, 8)), 9);
        assert_eq!(out.get(IVec3::new(0, 0, 0)), 4);
        // Chunks entirely outside the grid decimate to a 0 axis.
        for chunk in [IVec3::new(-1, 0, 0), IVec3::new(2, 0, 0)] {
            let out = decimate_chunk(&grid, chunk);
            assert_eq!(out.dims.x, 0, "chunk {chunk:?} must have no x extent");
            assert_eq!(out.solid_count(), 0);
        }
    }

    #[test]
    fn decimate_palette_first_solid_scan_order_and_no_grapple_any() {
        // One chunk exactly (dims 32^3): output cells are the
        // aligned 2x2x2 blocks of chunk (0,0,0).
        let mut grid = VoxelGrid::empty(IVec3::new(32, 32, 32));
        // Block (0,0,0): first solid in x-fastest scan order is
        // (1,0,0)=7 (before (0,1,0)=3 and (0,0,1)=11); the flag on
        // (0,0,1) propagates.
        grid.set(IVec3::new(1, 0, 0), 7);
        grid.set(IVec3::new(0, 1, 0), 3);
        grid.set(IVec3::new(0, 0, 1), 11);
        grid.set_no_grapple(IVec3::new(0, 0, 1), true);
        // Block (1,0,0): (2,0,0)=4 unflagged scans before flagged
        // (3,0,0)=9: palette 4, flag = any = true.
        grid.set(IVec3::new(2, 0, 0), 4);
        grid.set(IVec3::new(3, 0, 0), 9);
        grid.set_no_grapple(IVec3::new(3, 0, 0), true);
        // Block (2,0,0): single unflagged solid: flag stays false.
        grid.set(IVec3::new(4, 0, 0), 6);
        // Block (3,0,0): flag on an EMPTY source only: output stays
        // empty but the flag is preserved (documented any-choice).
        grid.set_no_grapple(IVec3::new(7, 0, 0), true);

        let out = decimate_chunk(&grid, IVec3::ZERO);
        assert_eq!(out.get(IVec3::new(0, 0, 0)), 7);
        assert!(out.is_no_grapple(IVec3::new(0, 0, 0)));
        assert_eq!(out.get(IVec3::new(1, 0, 0)), 4);
        assert!(out.is_no_grapple(IVec3::new(1, 0, 0)));
        assert_eq!(out.get(IVec3::new(2, 0, 0)), 6);
        assert!(!out.is_no_grapple(IVec3::new(2, 0, 0)));
        assert_eq!(out.get(IVec3::new(3, 0, 0)), 0);
        assert!(out.is_no_grapple(IVec3::new(3, 0, 0)));
    }

    #[test]
    fn far_and_beyond_share_the_decimated_mesh_category() {
        assert!(!LodBand::Near.uses_decimated_mesh());
        assert!(!LodBand::Mid.uses_decimated_mesh());
        assert!(LodBand::Far.uses_decimated_mesh());
        assert!(LodBand::Beyond.uses_decimated_mesh());
    }

    #[test]
    fn decimated_mesh_positions_fit_half_chunk_local_bounds() {
        // The Far entity scales this mesh by FAR_LOD_SCALE about
        // the chunk origin, so local positions must span the
        // 16-voxel half-chunk: 0..16 * VOXEL_SIZE = 0..4 m.
        let mut grid = VoxelGrid::empty(IVec3::new(32, 32, 32));
        grid.set(IVec3::new(5, 3, 7), 7);
        let decimated = decimate_chunk(&grid, IVec3::ZERO);
        let data = mesh_chunk(&decimated, IVec3::ZERO, decimated.dims);
        assert!(!data.is_empty(), "single solid must mesh");
        for p in &data.positions {
            for c in p {
                assert!((0.0..=4.0).contains(c), "position {p:?} outside 0..4 m");
            }
        }
        // And the full-res mesh of the same chunk spans 0..8 m —
        // the factor the FAR_LOD_SCALE transform compensates.
        let full = mesh_chunk(&grid, IVec3::ZERO, IVec3::splat(CHUNK_SIZE));
        assert!(!full.is_empty());
        assert!(
            full.positions
                .iter()
                .flatten()
                .all(|c| (0.0..=8.0).contains(c)),
            "full mesh must stay within 0..8 m"
        );
    }

    // --- Border skirt tests (pure, synthetic meshes) ---------------------
    //
    // Synthetic quads mirror `render::mesh_chunk`'s greedy output:
    // unwelded, 4 fresh vertices per quad, two triangles per quad.

    fn push_quad(
        data: &mut ChunkMeshData,
        corners: [[f32; 3]; 4],
        colors: [[f32; 4]; 4],
        normal: [f32; 3],
    ) {
        let base = data.positions.len() as u32;
        for (p, c) in corners.iter().zip(colors.iter()) {
            data.positions.push(*p);
            data.normals.push(normal);
            data.colors.push(*c);
        }
        data.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn white_quad(data: &mut ChunkMeshData, corners: [[f32; 3]; 4], normal: [f32; 3]) {
        push_quad(data, corners, [[1.0, 1.0, 1.0, 1.0]; 4], normal);
    }

    #[test]
    fn skirt_single_boundary_quad_on_x0_gets_one_outward_skirt() {
        // One vertical quad on the x=0 plane (y 0..2, z 1..3) in a
        // 4 m chunk. Its top edge (y=2, along z) is the only skirt
        // candidate: the bottom edge sits on the y=0 plane
        // (untouched in v1) and both side edges are vertical
        // (extruding them down would be zero-area).
        let mut data = ChunkMeshData::default();
        push_quad(
            &mut data,
            [
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 3.0],
                [0.0, 2.0, 3.0],
                [0.0, 2.0, 1.0],
            ],
            [
                [1.0, 0.0, 0.0, 1.0],
                [0.0, 1.0, 0.0, 0.5],
                [0.0, 0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0, 0.25],
            ],
            [-1.0, 0.0, 0.0],
        );
        add_border_skirts(&mut data, Vec3::splat(4.0), 0.25);

        assert_eq!(data.positions.len(), 6, "+2 skirt bottom verts");
        assert_eq!(data.indices.len(), 12, "original 2 tris + 2 skirt tris");
        // Bottom verts hang 0.25 below the top edge endpoints...
        let at = |pos: [f32; 3]| {
            data.positions
                .iter()
                .zip(data.colors.iter())
                .zip(data.normals.iter())
                .find_map(|((p, c), n)| (*p == pos).then_some((*c, *n)))
                .unwrap_or_else(|| panic!("no vertex at {pos:?}"))
        };
        // ...at z=1 (source colour white, alpha preserved) and
        // z=3 (source colour blue), darkened by SKIRT_DARKEN_FACTOR.
        let (c1, n1) = at([0.0, 1.75, 1.0]);
        let (c3, n3) = at([0.0, 1.75, 3.0]);
        assert_eq!(c1, [0.7, 0.7, 0.7, 0.25]);
        assert_eq!(c3, [0.0, 0.0, 0.7, 1.0]);
        assert_eq!(n1, [-1.0, 0.0, 0.0], "skirt normal faces -x (outward)");
        assert_eq!(n3, [-1.0, 0.0, 0.0]);
        // Skirt winding is front-facing outward (geometric normal -x).
        let tri = &data.indices[6..9];
        let (pa, pb, pc) = (
            data.positions[tri[0] as usize],
            data.positions[tri[1] as usize],
            data.positions[tri[2] as usize],
        );
        let u = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let v = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
        let gx = u[1] * v[2] - u[2] * v[1];
        assert!(
            gx < 0.0,
            "skirt triangle geometric normal x must be negative, got {gx}"
        );
    }

    #[test]
    fn skirt_interior_quad_is_unchanged() {
        // Horizontal quad floating mid-chunk: no edge has both
        // endpoints on a vertical boundary plane.
        let mut data = ChunkMeshData::default();
        white_quad(
            &mut data,
            [
                [1.0, 2.0, 1.0],
                [3.0, 2.0, 1.0],
                [3.0, 2.0, 3.0],
                [1.0, 2.0, 3.0],
            ],
            [0.0, 1.0, 0.0],
        );
        let before = (
            data.positions.clone(),
            data.normals.clone(),
            data.colors.clone(),
            data.indices.clone(),
        );
        add_border_skirts(&mut data, Vec3::splat(4.0), 0.25);
        assert_eq!(data.positions, before.0);
        assert_eq!(data.normals, before.1);
        assert_eq!(data.colors, before.2);
        assert_eq!(data.indices, before.3);
    }

    #[test]
    fn skirt_unwelded_cube_skirts_only_chunk_plane_edges() {
        // Closed cube (unwelded like greedy output) spanning
        // x 0..2, y 1..3, z 0..2 inside a 4 m chunk: only its west
        // (x=0) and south (z=0) edges lie on chunk boundary planes.
        // Top/bottom perimeter edges on those planes qualify (2
        // each); east/north cube edges at 2.0 do not; vertical
        // corner edges are parallel to down. Top/side faces share
        // positional perimeter edges with distinct indices, so
        // positional dedup keeps exactly one skirt per edge: 4
        // skirts total, not 8.
        let mut data = ChunkMeshData::default();
        white_quad(
            &mut data,
            [
                [0.0, 3.0, 0.0],
                [0.0, 3.0, 2.0],
                [2.0, 3.0, 2.0],
                [2.0, 3.0, 0.0],
            ],
            [0.0, 1.0, 0.0],
        ); // top
        white_quad(
            &mut data,
            [
                [0.0, 1.0, 0.0],
                [2.0, 1.0, 0.0],
                [2.0, 1.0, 2.0],
                [0.0, 1.0, 2.0],
            ],
            [0.0, -1.0, 0.0],
        ); // bottom
        white_quad(
            &mut data,
            [
                [0.0, 1.0, 0.0],
                [0.0, 1.0, 2.0],
                [0.0, 3.0, 2.0],
                [0.0, 3.0, 0.0],
            ],
            [-1.0, 0.0, 0.0],
        ); // west
        white_quad(
            &mut data,
            [
                [2.0, 1.0, 0.0],
                [2.0, 3.0, 0.0],
                [2.0, 3.0, 2.0],
                [2.0, 1.0, 2.0],
            ],
            [1.0, 0.0, 0.0],
        ); // east
        white_quad(
            &mut data,
            [
                [0.0, 1.0, 0.0],
                [0.0, 3.0, 0.0],
                [2.0, 3.0, 0.0],
                [2.0, 1.0, 0.0],
            ],
            [0.0, 0.0, -1.0],
        ); // south
        white_quad(
            &mut data,
            [
                [0.0, 1.0, 2.0],
                [2.0, 1.0, 2.0],
                [2.0, 3.0, 2.0],
                [0.0, 3.0, 2.0],
            ],
            [0.0, 0.0, 1.0],
        ); // north
        assert_eq!(data.positions.len(), 24);
        add_border_skirts(&mut data, Vec3::splat(4.0), 0.25);

        assert_eq!(data.positions.len(), 24 + 8, "4 skirts x 2 bottom verts");
        assert_eq!(data.indices.len(), 36 + 24, "4 skirts x 2 tris x 3");
        for normal in &data.normals[24..] {
            assert!(
                *normal == [-1.0, 0.0, 0.0] || *normal == [0.0, 0.0, -1.0],
                "only west/south plane normals expected, got {normal:?}"
            );
        }
        // Bottom verts hang below the cube's top (y=2.75) and bottom
        // (y=0.75) west/south edges respectively.
        let ys: Vec<f32> = data.positions[24..].iter().map(|p| p[1]).collect();
        assert_eq!(ys.iter().filter(|&&y| y == 2.75).count(), 4);
        assert_eq!(ys.iter().filter(|&&y| y == 0.75).count(), 4);
    }

    #[test]
    fn skirt_stacked_coplanar_seam_gets_no_skirt() {
        // Two stacked quads on x=0 (y 0..1 and 1..2) share the
        // horizontal seam edge at y=1. Both triangles there face
        // -x, so the seam is not a silhouette and gets no skirt;
        // the top edge (y=2) gets the only skirt, the y=0 bottom
        // edge is on the y plane (untouched in v1).
        let mut data = ChunkMeshData::default();
        white_quad(
            &mut data,
            [
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 3.0],
                [0.0, 1.0, 3.0],
                [0.0, 1.0, 1.0],
            ],
            [-1.0, 0.0, 0.0],
        );
        white_quad(
            &mut data,
            [
                [0.0, 1.0, 1.0],
                [0.0, 1.0, 3.0],
                [0.0, 2.0, 3.0],
                [0.0, 2.0, 1.0],
            ],
            [-1.0, 0.0, 0.0],
        );
        add_border_skirts(&mut data, Vec3::splat(4.0), 0.25);
        assert_eq!(data.positions.len(), 8 + 2, "exactly one skirt (top edge)");
        assert_eq!(data.indices.len(), 12 + 6);
        assert!(data.positions[8..].iter().all(|p| p[1] == 1.75));
    }

    #[test]
    fn skirt_empty_and_degenerate_meshes_are_noops() {
        let mut empty = ChunkMeshData::default();
        add_border_skirts(&mut empty, Vec3::splat(4.0), 0.25);
        assert!(empty.is_empty() && empty.positions.is_empty());

        // Trailing partial triangle / out-of-range index: skipped,
        // no panic, nothing appended.
        let mut junk = ChunkMeshData {
            positions: vec![[0.0, 2.0, 1.0]],
            normals: vec![[0.0, 1.0, 0.0]],
            colors: vec![[1.0, 1.0, 1.0, 1.0]],
            indices: vec![0, 99],
        };
        add_border_skirts(&mut junk, Vec3::splat(4.0), 0.25);
        assert_eq!(junk.positions.len(), 1);
        assert_eq!(junk.indices, vec![0, 99]);

        // Non-positive depth / extent are no-ops.
        let mut quad = ChunkMeshData::default();
        white_quad(
            &mut quad,
            [
                [0.0, 2.0, 1.0],
                [0.0, 2.0, 3.0],
                [2.0, 2.0, 3.0],
                [2.0, 2.0, 1.0],
            ],
            [0.0, 1.0, 0.0],
        );
        for (extent, depth) in [(Vec3::splat(4.0), 0.0), (Vec3::ZERO, 0.25)] {
            let mut copy = ChunkMeshData {
                positions: quad.positions.clone(),
                normals: quad.normals.clone(),
                colors: quad.colors.clone(),
                indices: quad.indices.clone(),
            };
            add_border_skirts(&mut copy, extent, depth);
            assert_eq!(copy.positions.len(), quad.positions.len());
            assert_eq!(copy.indices.len(), quad.indices.len());
        }
    }

    #[test]
    fn far_chunk_mesh_data_appends_border_skirts_at_call_site() {
        // Origin voxel: decimates to one voxel at the decimated
        // grid origin (local 0..0.25 m). Its top face's west/south
        // edges lie on the x=0/z=0 planes => exactly 2 skirts.
        let mut grid = VoxelGrid::empty(IVec3::splat(32));
        grid.set(IVec3::ZERO, 7);
        let decimated = decimate_chunk(&grid, IVec3::ZERO);
        let raw = mesh_chunk(&decimated, IVec3::ZERO, decimated.dims);
        let skirted = chunk_mesh_data(&grid, IVec3::ZERO, LodBand::Far);
        assert_eq!(skirted.positions.len(), raw.positions.len() + 4);
        assert_eq!(skirted.indices.len(), raw.indices.len() + 12);
        assert!(
            skirted.positions[raw.positions.len()..]
                .iter()
                .all(|p| p[1] == 0.0)
        );
        // Near bands never skirt: identical vertex/index counts to
        // the full-res mesh.
        let full = mesh_chunk(&grid, IVec3::ZERO, IVec3::splat(CHUNK_SIZE));
        let near = chunk_mesh_data(&grid, IVec3::ZERO, LodBand::Near);
        assert_eq!(near.positions.len(), full.positions.len());
        assert_eq!(near.indices.len(), full.indices.len());

        // Far-corner voxel (31,0,31) -> decimated (15,0,15), local
        // x/z reaching extent 4.0: east/north top edges skirt.
        let mut grid = VoxelGrid::empty(IVec3::splat(32));
        grid.set(IVec3::new(31, 0, 31), 7);
        let decimated = decimate_chunk(&grid, IVec3::ZERO);
        let raw = mesh_chunk(&decimated, IVec3::ZERO, decimated.dims);
        let skirted = chunk_mesh_data(&grid, IVec3::ZERO, LodBand::Far);
        assert_eq!(skirted.positions.len(), raw.positions.len() + 4);
        let appended = &skirted.positions[raw.positions.len()..];
        assert!(appended.iter().any(|p| p[0] == 4.0 && p[1] == 0.0));
        assert!(appended.iter().any(|p| p[2] == 4.0 && p[1] == 0.0));

        // Partial edge chunk (grid 50 wide, chunk x=1 extent 18
        // source voxels -> decimated dims x=9 -> local extent
        // 2.25 m, not 4.0): a voxel at the chunk's max-x face must
        // still skirt, proving the per-axis extent derivation.
        let mut grid = VoxelGrid::empty(IVec3::new(50, 32, 32));
        grid.set(IVec3::new(49, 0, 0), 7);
        let coord = IVec3::new(1, 0, 0);
        let decimated = decimate_chunk(&grid, coord);
        assert_eq!(decimated.dims, IVec3::new(9, 16, 16));
        let raw = mesh_chunk(&decimated, IVec3::ZERO, decimated.dims);
        let skirted = chunk_mesh_data(&grid, coord, LodBand::Far);
        assert!(skirted.positions.len() > raw.positions.len());
        assert!(
            skirted.positions[raw.positions.len()..]
                .iter()
                .any(|p| p[0] == 2.25 && p[1] == 0.0)
        );
    }

    // --- Runtime preset-sync tests (headless Bevy App) -------------------
    //
    // `sync_config_from_preset` is registered standalone here: both of
    // its parameters are `Option<...>` (`Option<Res<QualitySettings>>`,
    // `Option<ResMut<ChunkStreamConfig>>`), so it needs no plugin, no
    // `Time`, no `Assets<Mesh>`, no `WorldGrid`, no camera, and no
    // window/GPU — a bare `App::new()` suffices. (`install` also
    // registers `stream_chunks`, whose hard `ResMut<Assets<Mesh>>`
    // requirement is irrelevant to preset sync and deliberately not
    // pulled in.) Presets are switched the way `render.rs` switches
    // them: by mutating the public `QualitySettings::preset` field,
    // which `view_distance()` reads via the shared preset table.

    fn quality_with_preset(preset: shared::config::QualityPreset) -> QualitySettings {
        QualitySettings {
            preset,
            ..Default::default()
        }
    }

    fn preset_sync_app(preset: shared::config::QualityPreset, cfg: ChunkStreamConfig) -> App {
        let mut app = App::new();
        app.insert_resource(quality_with_preset(preset));
        app.insert_resource(cfg);
        app.add_systems(Update, sync_config_from_preset);
        app
    }

    fn set_preset(app: &mut App, preset: shared::config::QualityPreset) {
        app.world_mut()
            .get_resource_mut::<QualitySettings>()
            .expect("QualitySettings inserted")
            .preset = preset;
    }

    fn current_config(app: &mut App) -> ChunkStreamConfig {
        app.world_mut()
            .get_resource::<ChunkStreamConfig>()
            .expect("ChunkStreamConfig inserted")
            .clone()
    }

    #[test]
    fn preset_sync_reacts_to_runtime_preset_changes() {
        use shared::config::QualityPreset;

        // Start from a deliberately stale config (the Medium/250 m
        // derivation) so the first update can only pass if the sync
        // system actually ran and rewrote it for Low.
        let mut app = preset_sync_app(QualityPreset::Low, config_for_view_distance(250.0));
        app.update();
        assert_eq!(current_config(&mut app), config_for_view_distance(150.0));
        assert_eq!(current_config(&mut app).load_radius_chunks, 19);

        // Switch preset at runtime exactly as F2/menu do: mutate the
        // resource in place, then run another frame.
        set_preset(&mut app, QualityPreset::High);
        app.update();
        let high = current_config(&mut app);
        assert_eq!(high, config_for_view_distance(400.0));
        assert_eq!(high.load_radius_chunks, 50); // load 50 at High
        assert_eq!(high.unload_radius_chunks, 52);
        assert_eq!(high.lod_distances_m, [133.0, 267.0, 400.0]);

        // And back down: sync is a per-frame poll, not a one-shot.
        set_preset(&mut app, QualityPreset::Medium);
        app.update();
        assert_eq!(current_config(&mut app), config_for_view_distance(250.0));
    }

    #[test]
    fn preset_sync_preserves_check_interval_across_switches() {
        use shared::config::QualityPreset;

        let mut stale = config_for_view_distance(400.0);
        stale.check_interval_s = 0.5;
        let mut app = preset_sync_app(QualityPreset::Low, stale);
        app.update();
        let low = current_config(&mut app);
        assert_eq!(low.load_radius_chunks, 19);
        assert_eq!(low.check_interval_s, 0.5);

        set_preset(&mut app, QualityPreset::High);
        app.update();
        let high = current_config(&mut app);
        assert_eq!(high.load_radius_chunks, 50);
        assert_eq!(
            high.check_interval_s, 0.5,
            "throttle interval must survive preset switches"
        );
    }

    // --- Runtime streaming tests (headless Bevy App, real `install`) -----
    //
    // Scaffolding decisions (verified against the code above and the
    // Bevy 0.20.1 sources, not guessed):
    // - `install` only inserts `ChunkStreamConfig` and registers
    //   `(sync_config_from_preset, stream_chunks).chain()` in Update; it
    //   needs no plugin. These tests therefore call the REAL `install`,
    //   not a hand-rolled subset. The hard system requirements inside
    //   `stream_chunks` are `Res<Time>` and `ResMut<Assets<Mesh>>`;
    //   `WorldGrid` / `ChunkMaterial` / `RenderStats` are `Option<...>`
    //   parameters and are inserted exactly as `render::install` /
    //   `render::create_chunk_material` insert them.
    // - No DefaultPlugins / AssetPlugin / RenderPlugin / window / GPU:
    //   a bare `App::new()` plus `Time::default()` advanced by 300 ms
    //   (past the 0.25 s throttle; the first pass is overdue by design)
    //   before every `app.update()`, so throttling is deterministic.
    //   `Assets::<Mesh>::default()` is self-contained (`add` allocates
    //   from its own handle provider), and the `ChunkMaterial` handle
    //   comes from a standalone `Assets<StandardMaterial>` using the same
    //   material literal `create_chunk_material` uses — CPU data only.
    // - Camera: `stream_chunks` queries `&GlobalTransform` with
    //   `crate::game::WorldCamera` (falling back to `Camera3d`). These
    //   tests spawn `WorldCamera` + `Transform` + an explicit
    //   `GlobalTransform` (a bare App has no transform propagation) and
    //   teleport by setting BOTH transforms.
    // - Grid: preset configs are large (Low load 19 / unload 21 chunks,
    //   High 50 / 52), so a 128^3 grid (4 chunks/axis) cannot express
    //   "beyond the unload radius". The grid is a long X strip,
    //   2048x32x128 voxels = 64x1x4 chunks, with a y=0..=3 floor slab in
    //   every chunk column (every chunk meshes non-empty) and air above.
    //   One Y chunk layer keeps mesh counts small.

    fn streaming_test_grid() -> VoxelGrid {
        let mut grid = VoxelGrid::empty(IVec3::new(2048, 32, 128));
        grid.fill_box(IVec3::ZERO, IVec3::new(2047, 3, 127), 1);
        grid
    }

    fn streaming_app(preset: shared::config::QualityPreset, camera_pos: Vec3) -> (App, Entity) {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(Assets::<Mesh>::default());
        let mut materials = Assets::<StandardMaterial>::default();
        let material = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 1.0,
            metallic: 0.0,
            ..default()
        });
        app.insert_resource(materials);
        app.insert_resource(ChunkMaterial(material));
        app.insert_resource(WorldGrid(std::sync::Arc::new(streaming_test_grid())));
        app.insert_resource(quality_with_preset(preset));
        app.insert_resource(RenderStats::default());
        let camera = app
            .world_mut()
            .spawn((
                crate::game::WorldCamera,
                Transform::from_translation(camera_pos),
                GlobalTransform::from(Transform::from_translation(camera_pos)),
            ))
            .id();
        install(&mut app);
        (app, camera)
    }

    fn run_streaming_frames(app: &mut App, frames: usize) {
        for _ in 0..frames {
            {
                let mut time = app.world_mut().resource_mut::<Time>();
                time.advance_by(std::time::Duration::from_millis(300));
            }
            app.update();
        }
    }

    fn teleport_camera(app: &mut App, camera: Entity, pos: Vec3) {
        let world = app.world_mut();
        {
            let mut transform = world
                .get_mut::<Transform>(camera)
                .expect("camera Transform");
            transform.translation = pos;
        }
        let mut global = world
            .get_mut::<GlobalTransform>(camera)
            .expect("camera GlobalTransform");
        *global = GlobalTransform::from(Transform::from_translation(pos));
    }

    struct ManagedChunkSnapshot {
        entity: Entity,
        coord: IVec3,
        lod: LodBand,
        range: Option<VisibilityRange>,
        scale: Vec3,
        name: String,
        mesh: Handle<Mesh>,
    }

    fn managed_chunk_snapshots(app: &mut App) -> Vec<ManagedChunkSnapshot> {
        let mut query = app.world_mut().query::<(
            Entity,
            &ChunkCoord,
            &Transform,
            &Name,
            &Mesh3d,
            Option<&VisibilityRange>,
        )>();
        query
            .iter(app.world())
            .map(
                |(entity, cc, transform, name, mesh, range)| ManagedChunkSnapshot {
                    entity,
                    coord: cc.coord,
                    lod: cc.lod,
                    range: range.cloned(),
                    scale: transform.scale,
                    name: name.as_str().to_owned(),
                    mesh: mesh.0.clone(),
                },
            )
            .collect()
    }

    fn snapshot_at(rows: &[ManagedChunkSnapshot], coord: IVec3) -> Option<&ManagedChunkSnapshot> {
        rows.iter().find(|row| row.coord == coord)
    }

    fn assert_chunk_present(rows: &[ManagedChunkSnapshot], coord: IVec3) -> &ManagedChunkSnapshot {
        snapshot_at(rows, coord)
            .unwrap_or_else(|| panic!("managed chunk {coord:?} must be spawned"))
    }

    fn assert_chunk_absent(rows: &[ManagedChunkSnapshot], coord: IVec3) {
        assert!(
            snapshot_at(rows, coord).is_none(),
            "managed chunk {coord:?} must not be spawned"
        );
    }

    fn assert_no_duplicate_coords(rows: &[ManagedChunkSnapshot]) {
        let mut seen = HashSet::new();
        for row in rows {
            assert!(
                seen.insert(row.coord),
                "duplicate managed chunk for {:?}",
                row.coord
            );
        }
    }

    fn mesh_max_position_coord(app: &mut App, handle: &Handle<Mesh>) -> f32 {
        let meshes = app.world().resource::<Assets<Mesh>>();
        let mesh = meshes
            .get(handle.id())
            .expect("streamed chunk mesh asset must exist in Assets<Mesh>");
        let Some(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("streamed chunk mesh must have a position attribute");
        };
        let bevy::mesh::VertexAttributeValues::Float32x3(p) = positions else {
            panic!("position attribute must be Float32x3");
        };
        p.iter()
            .flatten()
            .fold(f32::NEG_INFINITY, |acc, c| acc.max(*c))
    }

    /// Float32x3 mesh attribute values (positions / normals).
    type ChunkMeshFloat32x3s = Vec<[f32; 3]>;

    /// Float32x4 mesh attribute values (colours).
    type ChunkMeshFloat32x4s = Vec<[f32; 4]>;

    fn chunk_mesh_attributes(
        app: &mut App,
        handle: &Handle<Mesh>,
    ) -> (
        ChunkMeshFloat32x3s,
        ChunkMeshFloat32x3s,
        ChunkMeshFloat32x4s,
    ) {
        let meshes = app.world().resource::<Assets<Mesh>>();
        let mesh = meshes
            .get(handle.id())
            .expect("streamed chunk mesh asset must exist in Assets<Mesh>");
        let positions = match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) => p.clone(),
            _ => panic!("position attribute must be Float32x3"),
        };
        let normals = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(bevy::mesh::VertexAttributeValues::Float32x3(n)) => n.clone(),
            _ => panic!("normal attribute must be Float32x3"),
        };
        // `ChunkMeshData::to_mesh` inserts ATTRIBUTE_COLOR
        // unconditionally (render.rs), and the spawn path only ever
        // adds `to_mesh()` assets, so the colour assertions in
        // Scenario D always have data to check.
        let colors = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(bevy::mesh::VertexAttributeValues::Float32x4(c)) => c.clone(),
            _ => panic!("colour attribute must be Float32x4"),
        };
        (positions, normals, colors)
    }

    /// Scenario D skirt evidence for one Far chunk asset, against a
    /// raw control: the decimated mesh `chunk_mesh_data` builds
    /// *before* `add_border_skirts` (same grid, `decimate_chunk` +
    /// `mesh_chunk`). For the `streaming_test_grid` floor, the
    /// decimated slab is solid layers y=0,1, so its top surface —
    /// the boundary edge skirts hang from — sits at local
    /// `y = 2 * VOXEL_SIZE = 0.5` and skirt bottoms land at
    /// `0.5 - SKIRT_DEPTH_M (0.25) = 0.25` on the x/z boundary
    /// planes. (Not `y = -depth`: skirts extrude *down from an
    /// edge*, and edges lying on the `y = 0` plane are excluded in
    /// v1, so `-0.25` never occurs in `mesh_chunk` output. The raw
    /// mesh has vertices only at y=0 and y=0.5, so y=0.25 verts on
    /// boundary planes can only be skirt bottoms.)
    fn assert_far_asset_carries_border_skirts(app: &mut App, handle: &Handle<Mesh>, coord: IVec3) {
        let (positions, normals, colors) = chunk_mesh_attributes(app, handle);
        assert_eq!(normals.len(), positions.len(), "normal count");
        assert_eq!(colors.len(), positions.len(), "colour count");

        let grid = streaming_test_grid();
        let decimated = decimate_chunk(&grid, coord);
        let raw = mesh_chunk(&decimated, IVec3::ZERO, decimated.dims);
        let extent_m = decimated.dims.as_vec3() * VOXEL_SIZE;
        assert_eq!(
            decimated.dims,
            IVec3::splat(DECIMATED_CHUNK_SIZE),
            "interior chunk decimation"
        );
        let slab_top_y = 2.0 * VOXEL_SIZE; // top of decimated layers 0,1
        let skirt_bottom_y = slab_top_y - SKIRT_DEPTH_M;
        assert!(
            raw.positions
                .iter()
                .all(|p| (p[1] - skirt_bottom_y).abs() > SKIRT_PLANE_EPSILON_M),
            "raw decimated mesh must have no vertices at skirt-bottom level {skirt_bottom_y}"
        );
        assert!(
            positions.len() > raw.positions.len(),
            "Far asset ({} verts) must carry skirt verts beyond raw mesh ({} verts)",
            positions.len(),
            raw.positions.len()
        );
        assert_eq!(
            (positions.len() - raw.positions.len()) % 2,
            0,
            "skirts append vertex pairs"
        );

        let skirt_verts: Vec<usize> = positions
            .iter()
            .enumerate()
            .filter(|(_, p)| (p[1] - skirt_bottom_y).abs() <= SKIRT_PLANE_EPSILON_M)
            .map(|(i, _)| i)
            .collect();
        assert!(
            skirt_verts.len() >= 8,
            "expected >= 8 skirt bottom verts (4 slab-top edges x 2) at local \
             y={skirt_bottom_y} (edge {slab_top_y} - SKIRT_DEPTH_M {SKIRT_DEPTH_M}), \
             got {}",
            skirt_verts.len()
        );
        assert!(
            positions.iter().all(|p| p[1] >= -SKIRT_PLANE_EPSILON_M),
            "no vertex below local y=0 in this geometry (skirt bottoms at {skirt_bottom_y})"
        );

        for &i in &skirt_verts {
            let p = positions[i];
            let on_x_min = skirt_on_plane(p[0], 0.0);
            let on_x_max = skirt_on_plane(p[0], extent_m.x);
            let on_z_min = skirt_on_plane(p[2], 0.0);
            let on_z_max = skirt_on_plane(p[2], extent_m.z);
            assert!(
                on_x_min || on_x_max || on_z_min || on_z_max,
                "skirt bottom {p:?} must lie on a vertical boundary plane (extent {extent_m:?})"
            );
            let n = normals[i];
            let outward = (on_x_min && n == [-1.0, 0.0, 0.0])
                || (on_x_max && n == [1.0, 0.0, 0.0])
                || (on_z_min && n == [0.0, 0.0, -1.0])
                || (on_z_max && n == [0.0, 0.0, 1.0]);
            assert!(
                outward,
                "skirt bottom at {p:?} must carry the outward horizontal normal, got {n:?}"
            );
            // Darkened colour: some raw top-edge vertex directly
            // above this bottom vertex, RGB scaled by
            // SKIRT_DARKEN_FACTOR, alpha copied. (Several raw verts
            // share the top-edge position — top/side faces — and
            // the skirt source is one of them.)
            let c = colors[i];
            let darkened = raw.positions.iter().zip(raw.colors.iter()).any(|(rp, rc)| {
                skirt_on_plane(rp[0], p[0])
                    && skirt_on_plane(rp[2], p[2])
                    && skirt_on_plane(rp[1], slab_top_y)
                    && (rc[0] * SKIRT_DARKEN_FACTOR - c[0]).abs() <= 1e-6
                    && (rc[1] * SKIRT_DARKEN_FACTOR - c[1]).abs() <= 1e-6
                    && (rc[2] * SKIRT_DARKEN_FACTOR - c[2]).abs() <= 1e-6
                    && (rc[3] - c[3]).abs() <= 1e-6
            });
            assert!(
                darkened,
                "skirt bottom at {p:?} colour {c:?} must be a raw top-edge colour \
                 darkened by SKIRT_DARKEN_FACTOR={SKIRT_DARKEN_FACTOR}"
            );
        }
    }

    /// Full-res (Near/Mid) control for Scenario D: no vertices below
    /// local y=0, and no intermediate skirt level — the source
    /// floor's top sits at local `y = 4 * VOXEL_SIZE = 1.0`, so
    /// full-res verts lie only at y=0 and y=1.0.
    fn assert_full_asset_has_no_skirt_level(app: &mut App, handle: &Handle<Mesh>) {
        let (positions, _normals, _colors) = chunk_mesh_attributes(app, handle);
        let floor_top_y = 4.0 * VOXEL_SIZE;
        assert!(
            positions.iter().all(|p| p[1] >= -SKIRT_PLANE_EPSILON_M),
            "full-res mesh must have no vertices below local y=0"
        );
        assert!(
            positions
                .iter()
                .all(|p| skirt_on_plane(p[1], 0.0) || skirt_on_plane(p[1], floor_top_y)),
            "full-res mesh must have no intermediate (skirt) vertex level"
        );
    }

    #[test]
    fn streaming_spawns_near_camera_and_despawns_after_teleport() {
        use shared::config::QualityPreset;

        let cam_start = IVec3::new(2, 0, 1);
        let (mut app, camera) = streaming_app(QualityPreset::Low, chunk_center_world(cam_start));
        run_streaming_frames(&mut app, 2);

        let rows = managed_chunk_snapshots(&mut app);
        assert!(
            !rows.is_empty(),
            "streamer must spawn managed chunks on the first passes"
        );
        assert_no_duplicate_coords(&rows);
        let cam_chunk = assert_chunk_present(&rows, IVec3::new(2, 0, 1));
        assert_eq!(cam_chunk.name, "chunk_2,0,1");
        assert_chunk_present(&rows, IVec3::new(3, 0, 1));
        // dx=18 is inside the Low load radius (19).
        assert_chunk_present(&rows, IVec3::new(20, 0, 1));
        // dx=25 is beyond the Low unload radius (21): the floor there is
        // solid, so absence proves distance culling, not an empty chunk.
        assert_chunk_absent(&rows, IVec3::new(27, 0, 1));
        for row in &rows {
            assert!(
                chunk_distance_xz(row.coord, cam_start)
                    <= current_config(&mut app).load_radius_chunks as f32,
                "freshly spawned chunk {:?} beyond load radius of {cam_start:?}",
                row.coord
            );
        }

        // Teleport 28 chunks along +X (past the 21-chunk unload radius).
        let cam_far = IVec3::new(30, 0, 1);
        teleport_camera(&mut app, camera, chunk_center_world(cam_far));
        run_streaming_frames(&mut app, 2);

        let rows = managed_chunk_snapshots(&mut app);
        assert_no_duplicate_coords(&rows);
        // Old area beyond unload radius (28 and 22 chunks away) is gone.
        assert_chunk_absent(&rows, IVec3::new(2, 0, 1));
        assert_chunk_absent(&rows, IVec3::new(8, 0, 1));
        // Exactly at unload radius (21): hysteresis survivor, still managed
        // (respawned in its new Beyond/decimated category in the same pass).
        assert_chunk_present(&rows, IVec3::new(9, 0, 1));
        // New area spawned, including the dx=19 edge of the load disc.
        let new_cam = assert_chunk_present(&rows, IVec3::new(30, 0, 1));
        assert_eq!(new_cam.name, "chunk_30,0,1");
        assert_chunk_present(&rows, IVec3::new(49, 0, 1));
        assert_chunk_absent(&rows, IVec3::new(52, 0, 1));
        for row in &rows {
            assert!(
                chunk_distance_xz(row.coord, cam_far)
                    <= current_config(&mut app).unload_radius_chunks as f32,
                "managed chunk {:?} beyond unload radius of {cam_far:?} after teleport",
                row.coord
            );
        }
    }

    #[test]
    fn streaming_preset_shrink_despawns_beyond_new_unload_radius() {
        use shared::config::QualityPreset;

        let cam_chunk = IVec3::new(2, 0, 1);
        let (mut app, _camera) = streaming_app(QualityPreset::High, chunk_center_world(cam_chunk));
        run_streaming_frames(&mut app, 2);

        let high = current_config(&mut app);
        assert_eq!(high, config_for_view_distance(400.0));
        let rows = managed_chunk_snapshots(&mut app);
        assert_no_duplicate_coords(&rows);
        assert_chunk_present(&rows, cam_chunk);
        // dx=30 and dx=48 are inside High's load radius (50)...
        assert_chunk_present(&rows, IVec3::new(32, 0, 1));
        assert_chunk_present(&rows, IVec3::new(50, 0, 1));
        // ...dx=53 is beyond High's unload radius (52).
        assert_chunk_absent(&rows, IVec3::new(55, 0, 1));

        // Shrink the preset exactly as F2/the menu do: mutate the public
        // `QualitySettings::preset` field, then let sync + stream run.
        set_preset(&mut app, QualityPreset::Low);
        run_streaming_frames(&mut app, 2);

        assert_eq!(current_config(&mut app), config_for_view_distance(150.0));
        let rows = managed_chunk_snapshots(&mut app);
        assert_no_duplicate_coords(&rows);
        assert_chunk_present(&rows, cam_chunk);
        // Beyond Low's unload radius (21): despawned by the shrink.
        assert_chunk_absent(&rows, IVec3::new(32, 0, 1));
        assert_chunk_absent(&rows, IVec3::new(50, 0, 1));
        assert_chunk_absent(&rows, IVec3::new(25, 0, 1));
        // dx=21 sits exactly on the new unload radius: hysteresis keeps it.
        assert_chunk_present(&rows, IVec3::new(23, 0, 1));
        for row in &rows {
            assert!(
                chunk_distance_xz(row.coord, cam_chunk)
                    <= current_config(&mut app).unload_radius_chunks as f32,
                "managed chunk {:?} beyond Low unload radius after shrink",
                row.coord
            );
        }
    }

    #[test]
    fn streaming_far_chunk_uses_decimated_scaled_mesh() {
        use shared::config::QualityPreset;

        let cam_chunk = IVec3::new(2, 0, 1);
        let (mut app, _camera) = streaming_app(QualityPreset::Low, chunk_center_world(cam_chunk));
        run_streaming_frames(&mut app, 2);

        let rows = managed_chunk_snapshots(&mut app);
        let near = assert_chunk_present(&rows, IVec3::new(2, 0, 1));
        assert_eq!(near.lod, LodBand::Near);
        assert_eq!(near.scale, Vec3::ONE);
        let near_max = mesh_max_position_coord(&mut app, &near.mesh);
        assert!(
            (7.9..=8.0 + 1e-4).contains(&near_max),
            "full-res chunk mesh must span the 8 m chunk, max coord {near_max}"
        );

        // Chunk centre 120 m from the camera: Far band under Low
        // ([100, 150) m), inside the load radius (15 chunks).
        let far = assert_chunk_present(&rows, IVec3::new(17, 0, 1));
        assert_eq!(far.lod, LodBand::Far);
        assert_eq!(far.scale, Vec3::splat(FAR_LOD_SCALE));
        assert_ne!(
            far.mesh, near.mesh,
            "Far chunk must not share the full mesh asset"
        );
        let far_max = mesh_max_position_coord(&mut app, &far.mesh);
        assert!(
            (3.9..=4.0 + 1e-4).contains(&far_max),
            "decimated mesh must span the half-chunk local bounds (0..4 m) \
             that FAR_LOD_SCALE stretches over 8 m, max coord {far_max}"
        );
    }

    // --- Runtime Scenario D: Far asset actually carries skirts ----------
    //
    // Scenario C above proves a Far chunk's mesh is decimated/scaled
    // and distinct from Near; this scenario goes one step further
    // and inspects the spawned Far mesh *asset* for skirt geometry
    // (the #136 pure-transform tests never touch the spawn path).
    // Same `streaming_app` floor grid and camera-at-(2,0,1) setup as
    // Scenario C, so chunk (17,0,1) (120 m out, Low Far band) is the
    // subject and the camera chunk (2,0,1) is the Near control. Both
    // decimated spawn paths are exercised: phase 1 spawns Far via
    // the desired-column spawn, phase 3 respawns it via the
    // mesh-category-change branch after teleporting back.

    #[test]
    fn streaming_far_chunk_mesh_asset_carries_border_skirts() {
        use shared::config::QualityPreset;

        let far_coord = IVec3::new(17, 0, 1);
        let (mut app, camera) =
            streaming_app(QualityPreset::Low, chunk_center_world(IVec3::new(2, 0, 1)));
        run_streaming_frames(&mut app, 2);

        // Phase 1: Far chunk spawned in the Far band; camera chunk
        // is the Near/full control (no y<0, no skirt level).
        let rows = managed_chunk_snapshots(&mut app);
        let near = assert_chunk_present(&rows, IVec3::new(2, 0, 1));
        assert_eq!(near.lod, LodBand::Near);
        assert_eq!(near.scale, Vec3::ONE);
        let near_handle = near.mesh.clone();
        assert_full_asset_has_no_skirt_level(&mut app, &near_handle);

        let far = assert_chunk_present(&rows, far_coord);
        assert_eq!(far.lod, LodBand::Far);
        assert_eq!(far.scale, Vec3::splat(FAR_LOD_SCALE));
        assert_ne!(far.mesh, near_handle, "Far must not share Near's asset");
        let far_handle = far.mesh.clone();
        assert_far_asset_carries_border_skirts(&mut app, &far_handle, far_coord);

        // Phase 2: teleport onto the same chunk — it respawns in
        // the full-res category and must lose the skirt level.
        teleport_camera(&mut app, camera, chunk_center_world(far_coord));
        run_streaming_frames(&mut app, 2);
        let rows = managed_chunk_snapshots(&mut app);
        let same = assert_chunk_present(&rows, far_coord);
        assert_eq!(same.lod, LodBand::Near);
        assert_eq!(same.scale, Vec3::ONE);
        let same_handle = same.mesh.clone();
        assert_full_asset_has_no_skirt_level(&mut app, &same_handle);

        // Phase 3: teleport back — the category-change respawn back
        // to Far must carry skirts again.
        teleport_camera(&mut app, camera, chunk_center_world(IVec3::new(2, 0, 1)));
        run_streaming_frames(&mut app, 2);
        let rows = managed_chunk_snapshots(&mut app);
        let far_again = assert_chunk_present(&rows, far_coord);
        assert_eq!(far_again.lod, LodBand::Far);
        assert_eq!(far_again.scale, Vec3::splat(FAR_LOD_SCALE));
        let far_again_handle = far_again.mesh.clone();
        assert_far_asset_carries_border_skirts(&mut app, &far_again_handle, far_coord);
    }

    // --- Runtime Scenario E: Beyond band + full band cycle ---------------
    //
    // Beyond was the one band path Scenarios A-D never asserted at
    // runtime: it shares Far's decimated mesh category
    // (`LodBand::uses_decimated_mesh`, chunk_stream.rs:238-240), so
    // `chunk_mesh_data` (chunk_stream.rs:736-753) meshes it
    // decimated and appends border skirts, but its
    // `VisibilityRange` is the empty range: `LodBand::range_m`
    // returns `(far, far)` for Beyond (chunk_stream.rs:249) and
    // `visibility_range_for_band` (chunk_stream.rs:717-725) wraps
    // that in `VisibilityRange::abrupt(start, end)` with
    // `use_aabb = true`. In bevy_camera 0.20.1
    // (`bevy_camera::visibility::range::VisibilityRange`, fields
    // `start_margin`/`end_margin: Range<f32>` + `use_aabb: bool`;
    // `abrupt` sets `start..start`/`end..end`) that stores
    // `150.0..150.0` / `150.0..150.0`, and `is_visible_at_all(d)`
    // (`d >= start_margin.start && d < end_margin.end`) is false
    // for every `d` — culled at all distances, which is exactly
    // the documented Beyond behaviour (chunk_stream.rs:221-227).
    //
    // Geometry (Low preset: load 19 / unload 21 chunks, LOD
    // [50, 100, 150] m; chunk centres are 8 m apart on the same
    // row, so centre distance = 8 * dx): subject chunk (30,0,1).
    //   Near   camera (30,0,1):    0 m
    //   Mid    camera (23,0,1):   56 m  (dx 7)
    //   Far    camera (15,0,1):  120 m  (dx 15)
    //   Beyond camera (10,0,1):  160 m  (dx 20: > load 19, <= unload
    //                                   21 — hysteresis retention,
    //                                   never a fresh spawn there)

    fn expected_visibility_range(band: LodBand, cfg: &ChunkStreamConfig) -> VisibilityRange {
        let (start, end) = band.range_m(cfg.lod_distances_m);
        let mut range = VisibilityRange::abrupt(start, end);
        range.use_aabb = true;
        range
    }

    fn assert_exactly_one_managed_at<'a>(
        rows: &'a [ManagedChunkSnapshot],
        coord: IVec3,
        phase: &str,
    ) -> &'a ManagedChunkSnapshot {
        let count = rows.iter().filter(|row| row.coord == coord).count();
        assert_eq!(
            count, 1,
            "{phase}: expected exactly one managed entity for subject {coord:?} \
             at phase end, got {count} (0 = lost/desynced, >1 = duplicate)"
        );
        rows.iter()
            .find(|row| row.coord == coord)
            .expect("exactly-one count already asserted")
    }

    /// One phase-end assertion bundle for the subject chunk: no
    /// duplicate coords anywhere, exactly one subject entity, the
    /// expected band for the exact centre distance, the expected
    /// mesh-category scale (1.0 full / `FAR_LOD_SCALE` decimated),
    /// the managed name, and the stored `VisibilityRange` equal to
    /// what `visibility_range_for_band` sets for the band.
    fn assert_subject_phase<'a>(
        rows: &'a [ManagedChunkSnapshot],
        subject: IVec3,
        expected_band: LodBand,
        camera_pos: Vec3,
        expected_dist_m: f32,
        cfg: &ChunkStreamConfig,
        phase: &str,
    ) -> &'a ManagedChunkSnapshot {
        assert_no_duplicate_coords(rows);
        let snap = assert_exactly_one_managed_at(rows, subject, phase);

        let dist_m = (chunk_center_world(subject) - camera_pos).length();
        assert!(
            (dist_m - expected_dist_m).abs() <= 1e-3,
            "{phase}: subject centre distance {dist_m} m != expected {expected_dist_m} m \
             (camera placement arithmetic drifted)"
        );
        assert_eq!(
            cfg.lod_for_distance(dist_m),
            expected_band,
            "{phase}: distance {dist_m} m must classify as {expected_band:?} \
             under LOD {:?} m",
            cfg.lod_distances_m
        );
        assert_eq!(
            snap.lod, expected_band,
            "{phase}: stored ChunkCoord lod must be {expected_band:?}"
        );

        let xz = chunk_distance_xz(subject, chunk_coord_of(camera_pos));
        assert!(
            xz <= cfg.unload_radius_chunks as f32,
            "{phase}: subject XZ distance {xz} chunks exceeds unload radius {} \
             — placement would despawn it, test geometry invalid",
            cfg.unload_radius_chunks
        );
        if expected_band == LodBand::Beyond {
            assert!(
                xz > cfg.load_radius_chunks as f32,
                "{phase}: Beyond subject at XZ distance {xz} chunks must sit in the \
                 hysteresis band (>{} load, <= {} unload) so its presence proves \
                 retention within unload radius, not a fresh spawn",
                cfg.load_radius_chunks,
                cfg.unload_radius_chunks
            );
            assert!(
                dist_m >= cfg.lod_distances_m[2],
                "{phase}: Beyond distance {dist_m} m must be >= view distance {} m",
                cfg.lod_distances_m[2]
            );
        }

        let expected_scale = if expected_band.uses_decimated_mesh() {
            Vec3::splat(FAR_LOD_SCALE)
        } else {
            Vec3::ONE
        };
        assert_eq!(
            snap.scale, expected_scale,
            "{phase}: {expected_band:?} entity scale must be {expected_scale:?} \
             (full 1.0 vs decimated FAR_LOD_SCALE)"
        );
        assert_eq!(
            snap.name,
            format!("chunk_{},{},{}", subject.x, subject.y, subject.z),
            "{phase}: managed name must follow chunk_<x>,<y>,<z>"
        );

        let range = snap
            .range
            .as_ref()
            .unwrap_or_else(|| panic!("{phase}: subject must carry a VisibilityRange"));
        let expected = expected_visibility_range(expected_band, cfg);
        assert_eq!(
            range.start_margin, expected.start_margin,
            "{phase}: VisibilityRange start_margin for {expected_band:?}"
        );
        assert_eq!(
            range.end_margin, expected.end_margin,
            "{phase}: VisibilityRange end_margin for {expected_band:?}"
        );
        assert!(
            range.use_aabb,
            "{phase}: production sets use_aabb=true (centre-based bands)"
        );
        // `VisibilityRange` has no `Debug` impl in bevy 0.20.1, so
        // `assert_eq!` cannot be used on it; field-wise equality
        // above plus this whole-struct `PartialEq` check suffice.
        assert!(
            *range == expected,
            "{phase}: stored VisibilityRange must equal abrupt(band range) + use_aabb"
        );
        assert!(
            range.is_abrupt(),
            "{phase}: ranges are abrupt (no crossfade)"
        );
        if expected_band == LodBand::Beyond {
            let view = cfg.lod_distances_m[2];
            assert_eq!(
                range.start_margin,
                view..view,
                "{phase}: Beyond start_margin must be the empty range [view, view)"
            );
            assert_eq!(
                range.end_margin,
                view..view,
                "{phase}: Beyond end_margin must be the empty range [view, view)"
            );
            for d in [
                0.0,
                cfg.lod_distances_m[0],
                cfg.lod_distances_m[1],
                view - 0.01,
                view,
                dist_m,
                1000.0,
            ] {
                assert!(
                    !range.is_visible_at_all(d) && range.is_culled(d),
                    "{phase}: Beyond empty range must cull at every distance, \
                     but is_visible_at_all({d}) returned true"
                );
            }
        } else {
            assert!(
                range.is_visible_at_all(dist_m),
                "{phase}: {expected_band:?} range must be visible at its phase \
                 distance {dist_m} m"
            );
        }
        snap
    }

    #[test]
    fn streaming_beyond_chunk_keeps_skirted_decimated_mesh_and_empty_range() {
        use shared::config::QualityPreset;

        let subject = IVec3::new(30, 0, 1);
        let near_cam_pos = chunk_center_world(subject);
        let (mut app, camera) = streaming_app(QualityPreset::Low, near_cam_pos);
        run_streaming_frames(&mut app, 2);

        let cfg = current_config(&mut app);
        assert_eq!(cfg.lod_distances_m, [50.0, 100.0, 150.0]);
        assert_eq!(cfg.load_radius_chunks, 19);
        assert_eq!(cfg.unload_radius_chunks, 21);

        // Phase 1: Near control — full mesh, no skirt level.
        let rows = managed_chunk_snapshots(&mut app);
        let (near_entity, near_handle) = {
            let snap = assert_subject_phase(
                &rows,
                subject,
                LodBand::Near,
                near_cam_pos,
                0.0,
                &cfg,
                "Scenario E phase 1 (Near control)",
            );
            (snap.entity, snap.mesh.clone())
        };
        assert_full_asset_has_no_skirt_level(&mut app, &near_handle);

        // Phase 2: teleport so the subject centre is 160 m out
        // (Beyond, >= 150 m view distance) at XZ distance 20
        // chunks — inside the unload radius (21) but outside the
        // load radius (19), so only hysteresis retention can keep
        // it managed. Direct Near->Beyond jump, so the category
        // change must despawn+respawn a decimated, skirted entity
        // in the same pass (assert_subject_phase checks empty
        // VisibilityRange). Scenario D's extractor applies
        // unchanged: Beyond shares the decimated category.
        let beyond_cam_pos = chunk_center_world(IVec3::new(10, 0, 1));
        teleport_camera(&mut app, camera, beyond_cam_pos);
        run_streaming_frames(&mut app, 2);

        let rows = managed_chunk_snapshots(&mut app);
        let (beyond_entity, beyond_handle) = {
            let snap = assert_subject_phase(
                &rows,
                subject,
                LodBand::Beyond,
                beyond_cam_pos,
                160.0,
                &cfg,
                "Scenario E phase 2 (Beyond, hysteresis retention)",
            );
            (snap.entity, snap.mesh.clone())
        };
        assert_ne!(
            beyond_entity, near_entity,
            "Near->Beyond crosses the mesh category: entity must be respawned"
        );
        assert_ne!(
            beyond_handle, near_handle,
            "Beyond must not share the Near full-res mesh asset"
        );
        assert_far_asset_carries_border_skirts(&mut app, &beyond_handle, subject);
    }

    #[test]
    fn streaming_subject_cycles_near_mid_far_beyond_near_without_duplicates() {
        use shared::config::QualityPreset;

        let subject = IVec3::new(30, 0, 1);
        // (phase label, camera chunk, expected band, centre distance m)
        let phases: [(&str, IVec3, LodBand, f32); 5] = [
            (
                "cycle Near (initial)",
                IVec3::new(30, 0, 1),
                LodBand::Near,
                0.0,
            ),
            ("cycle Mid", IVec3::new(23, 0, 1), LodBand::Mid, 56.0),
            ("cycle Far", IVec3::new(15, 0, 1), LodBand::Far, 120.0),
            ("cycle Beyond", IVec3::new(10, 0, 1), LodBand::Beyond, 160.0),
            (
                "cycle Near (return)",
                IVec3::new(30, 0, 1),
                LodBand::Near,
                0.0,
            ),
        ];
        let (mut app, camera) = streaming_app(QualityPreset::Low, chunk_center_world(phases[0].1));
        let cfg = current_config(&mut app);
        assert_eq!(cfg.lod_distances_m, [50.0, 100.0, 150.0]);

        let mut previous: Option<(Entity, LodBand)> = None;
        for (phase, cam_chunk, band, expected_dist_m) in phases {
            let camera_pos = chunk_center_world(cam_chunk);
            teleport_camera(&mut app, camera, camera_pos);
            run_streaming_frames(&mut app, 2);

            let rows = managed_chunk_snapshots(&mut app);
            let (entity, handle) = {
                let snap = assert_subject_phase(
                    &rows,
                    subject,
                    band,
                    camera_pos,
                    expected_dist_m,
                    &cfg,
                    phase,
                );
                (snap.entity, snap.mesh.clone())
            };
            // Exactly-one was asserted above; now pin entity
            // identity to the production transition rules:
            // same-category moves (Near<->Mid, Far<->Beyond)
            // update VisibilityRange in place on the same
            // entity, category-crossing moves despawn+respawn.
            if let Some((prev_entity, prev_band)) = previous {
                if prev_band.uses_decimated_mesh() == band.uses_decimated_mesh() {
                    assert_eq!(
                        entity, prev_entity,
                        "{phase}: same-category transition {prev_band:?}->{band:?} \
                         must keep the entity (in-place range update, no remesh)"
                    );
                } else {
                    assert_ne!(
                        entity, prev_entity,
                        "{phase}: category-changing transition {prev_band:?}->{band:?} \
                         must despawn+respawn the entity in the same pass"
                    );
                }
            }
            if band.uses_decimated_mesh() {
                // Far and Beyond alike: decimated asset must
                // carry skirt verts at local y = slab_top -
                // SKIRT_DEPTH_M on the boundary planes.
                assert_far_asset_carries_border_skirts(&mut app, &handle, subject);
            } else {
                assert_full_asset_has_no_skirt_level(&mut app, &handle);
            }
            previous = Some((entity, band));
        }
    }

    #[test]
    fn stream_throttle_elapsed_advances_guards_and_saturates() {
        let close = |a: f32, b: f32| (a - b).abs() <= 1e-6;
        assert!(close(stream_throttle_elapsed(0.0, 0.1), 0.1));
        assert!(close(stream_throttle_elapsed(0.1, 0.15), 0.25));
        assert!(close(stream_throttle_elapsed(0.25, 0.05), 0.30));
        assert_eq!(stream_throttle_elapsed(f32::MAX, 0.016), f32::MAX);

        for dt in [0.0, -0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                stream_throttle_elapsed(0.2, dt).to_bits(),
                0.2_f32.to_bits(),
                "dt {dt:?} must leave finite elapsed unchanged"
            );
        }
        for elapsed in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                stream_throttle_elapsed(elapsed, 0.016),
                f32::MAX,
                "non-finite elapsed {elapsed:?} normalizes to overdue"
            );
            assert_eq!(stream_throttle_elapsed(elapsed, 0.0), f32::MAX);
        }
        let saturated = stream_throttle_elapsed(3.0e38, 3.0e38);
        assert_eq!(saturated, f32::MAX);
        assert!(saturated.is_finite());

        let first = stream_throttle_elapsed(0.1, 0.016);
        let second = stream_throttle_elapsed(0.1, 0.016);
        assert_eq!(first.to_bits(), second.to_bits());
        assert_eq!(
            stream_throttle_elapsed(f32::NAN, 0.016).to_bits(),
            f32::MAX.to_bits()
        );
    }

    #[test]
    fn stream_pass_due_first_pass_overdue_and_throttles_cadence() {
        assert!(stream_pass_due(f32::MAX, 0.25));
        assert!(!stream_pass_due(0.0, 0.25));
        assert!(!stream_pass_due(0.2499, 0.25));
        assert!(stream_pass_due(0.25, 0.25));
        assert!(stream_pass_due(0.30, 0.25));
        assert!(!stream_pass_due(0.49, 0.5));
        assert!(stream_pass_due(0.5, 0.5));

        // Degenerate intervals never throttle.
        assert!(stream_pass_due(0.0, 0.0));
        assert!(stream_pass_due(0.0, -0.25));
        assert!(stream_pass_due(0.0, f32::NAN));
        // Non-finite elapsed is always overdue.
        assert!(stream_pass_due(f32::NAN, 0.25));
        assert!(stream_pass_due(f32::INFINITY, 0.25));
        assert!(stream_pass_due(f32::NEG_INFINITY, 0.25));

        // 60 fps cadence: the initial overdue pass runs immediately,
        // then one pass every 15 frames (15/60 = 0.25 s).
        let interval = 0.25_f32;
        let dt = 1.0_f32 / 60.0_f32;
        let mut elapsed = f32::MAX;
        let mut passes = 0_u32;
        let mut due_frames: Vec<u32> = Vec::new();
        elapsed = stream_throttle_elapsed(elapsed, 0.0);
        assert!(stream_pass_due(elapsed, interval), "first frame overdue");
        passes += 1;
        elapsed = 0.0;
        for frame in 1..=60 {
            elapsed = stream_throttle_elapsed(elapsed, dt);
            let due = stream_pass_due(elapsed, interval);
            if frame < 15 {
                assert!(!due, "frame {frame} must stay throttled");
            }
            if due {
                passes += 1;
                elapsed = 0.0;
                due_frames.push(frame);
            }
            if frame == 15 {
                assert_eq!(passes, 2, "initial pass plus the frame-15 pass");
            }
        }
        assert_eq!(due_frames, vec![15, 30, 45, 60]);
        assert_eq!(passes, 5, "1 initial pass plus 4 interval passes");

        // Regression: the old `elapsed == 0.0` sentinel turned the
        // frame right after a reset into an immediate overdue pass.
        let mut old_elapsed = 0.0_f32;
        if old_elapsed == 0.0 {
            old_elapsed = f32::MAX;
        }
        old_elapsed += dt;
        assert!(
            old_elapsed >= interval,
            "old sentinel made the frame after reset due immediately"
        );
        assert!(!stream_pass_due(0.0, interval));

        assert_eq!(
            stream_pass_due(0.25, interval),
            stream_pass_due(0.25, interval)
        );
    }

    #[test]
    fn stream_chunks_throttles_passes_until_interval_elapses() {
        use shared::config::QualityPreset;

        let sorted_keys = |app: &mut App| -> Vec<(IVec3, LodBand)> {
            let rows = managed_chunk_snapshots(app);
            let mut keys: Vec<(IVec3, LodBand)> = rows.iter().map(|r| (r.coord, r.lod)).collect();
            keys.sort_by_key(|(coord, _)| (coord.x, coord.y, coord.z));
            keys
        };

        // Fresh app, zero elapsed time: the first pass is overdue
        // (StreamState::default() uses f32::MAX) and spawns chunks
        // around the camera immediately.
        let (mut app, camera) = streaming_app(QualityPreset::Low, Vec3::ZERO);
        assert_eq!(current_config(&mut app).check_interval_s, 0.25);
        app.update();
        let initial = {
            let rows = managed_chunk_snapshots(&mut app);
            assert!(!rows.is_empty(), "first 0 ms update must spawn chunks");
            assert_chunk_present(&rows, IVec3::new(0, 0, 0));
            sorted_keys(&mut app)
        };

        // Teleport 6 chunks along +X (6 * CHUNK_WORLD_SIZE m): a pass
        // now would spawn chunks near the new camera position.
        let shift_chunks = 6;
        teleport_camera(
            &mut app,
            camera,
            Vec3::new(shift_chunks as f32 * CHUNK_WORLD_SIZE, 0.0, 0.0),
        );

        // 2 x 50 ms = 0.10 s < 0.25 s: throttled, snapshot unchanged.
        for step in 0..2 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(50));
            app.update();
            assert_eq!(
                sorted_keys(&mut app),
                initial,
                "throttled frame {step} must not restream"
            );
        }

        // +200 ms -> 0.30 s >= 0.25 s: the pass runs and adopts the
        // new camera position.
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(200));
        app.update();
        let rows = managed_chunk_snapshots(&mut app);
        assert_ne!(
            sorted_keys(&mut app),
            initial,
            "pass due after the interval must restream"
        );
        assert_chunk_present(&rows, IVec3::new(6, 0, 0));
        assert_chunk_present(&rows, IVec3::new(25, 0, 0));

        // A separate fresh app also spawns on its very first 0 ms update.
        let (mut fresh, _fresh_cam) =
            streaming_app(QualityPreset::Low, chunk_center_world(IVec3::new(2, 0, 1)));
        fresh.update();
        let fresh_rows = managed_chunk_snapshots(&mut fresh);
        assert!(!fresh_rows.is_empty());
        assert_chunk_present(&fresh_rows, IVec3::new(2, 0, 1));
    }
}
