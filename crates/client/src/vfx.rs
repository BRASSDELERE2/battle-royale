//! Combat VFX juice: pooled voxel-chip particles, muzzle-flash quads on the
//! viewmodel pass, hit-confirm pop, death puff, sprint/slide dust, landing
//! dust, remote footstep dust, grapple attach sparks, ejected brass shell
//! casings on local fire (ejection velocity scaled per weapon via
//! [`casing_eject_for`] / [`casing_eject_scale`] so heavy guns throw brass
//! harder and the SMG kicks it out gentler, with the spawn offset unchanged;
//! the ejected shell's mesh size is also scaled per weapon via
//! [`casing_size_scale`] carried in [`VfxEvent::Casing`] so heavy guns eject
//! bigger brass and the SMG smaller ones, with the initial tumble spin
//! scaled by the same multiplier via [`casing_spin_scaled`] so heavy brass
//! tumbles faster and the SMG's gentler, and the casing lifetime scaled per
//! weapon via [`casing_life_scale`] carried in [`VfxEvent::Casing`] so heavy
//! guns' brass lingers a little longer and the SMG's clears faster; the
//! casing's cumulative tumble angle also eases off over its life via the
//! cubic cumulative helper [`casing_tumble_angle_scale_eased`]`(t01)`
//! (shedding [`CASING_TUMBLE_DECAY`] = 0.35 of its angular sweep by the end of
//! life along the `t^2 * (2 - t)` ease, so brass holds its spin early, sheds
//! more late and settles into a slower roll with zero rate slope at spawn and
//! expiry; the legacy linear [`casing_tumble_angle_scale`] stays for
//! compatibility and tests), while other particle kinds keep their
//! constant-rate tumble (muzzle smoke, chips and dust puffs ease separately
//! below); ejection and the one casing per shot are unchanged),
//! warm rising muzzle smoke on local fire (its own
//! [`ParticleKind::MuzzleSmoke`] kind and translucent material, distinct
//! from the pale terrain dust, with its initial size scaled per weapon via
//! [`muzzle_smoke_scale`] and its lifetime scaled per weapon via
//! [`muzzle_smoke_life_scale`] so heavy guns leave a bigger puff that lingers
//! longer and the SMG a smaller, quicker-clearing one; the plume's upward
//! rise and lateral drift also scale per weapon with the same smoke size
//! multiplier via [`muzzle_smoke_plume_velocity`], and the sampled tumble
//! spin also scales with the same sanitised size scale via
//! [`muzzle_smoke_spin_scaled`] so heavy guns roll a little more while the
//! SMG's tighter wisp rolls less and rifle/unknown ids stay unchanged; the
//! wisp's cumulative tumble angle also eases off over its life via the cubic
//! cumulative helper [`muzzle_smoke_tumble_angle_scale_eased`]`(t01)`, shedding
//! [`MUZZLE_SMOKE_TUMBLE_DECAY`] = 0.45 of its angular sweep by the end of
//! life (multiplier 1.0 -> 0.55, smoothstep spin rate from 1.0x through 0.55x
//! at mid-life to 0.1x at expiry with zero rate slope at both ends, so fresh
//! smoke rolls livelier out of the muzzle and settles into a gentler drift as
//! it rises; the legacy linear [`muzzle_smoke_tumble_angle_scale`] stays for
//! compatibility and tests), while casings keep their own easing, chips and
//! dust puffs ease separately, and sparks keep constant-rate tumble), and
//! pooled scorch
//! decals left where bullets strike
//! world geometry (lifted off the surface along the hit normal to avoid
//! z-fighting, round-robin recycled, never density-scaled). Each new decal gets
//! a random in-plane spin (0..TAU) and a +-15% size jitter from the VFX RNG so
//! repeated hits on the same wall do not look stamped, and its jittered base
//! size is multiplied by the per-weapon [`decal_weapon_scale`] carried in
//! [`VfxEvent::ImpactDecal`] so heavy guns leave bigger scorch marks and the
//! SMG smaller ones (legacy [`VfxQueue::impact_decal`] sends a neutral 1.0
//! scale). Scorch decals hold full
//! size for [`DECAL_HOLD_S`] (10 s), then melt away over [`DECAL_FADE_S`]
//! (2 s) on an ease-in curve `1.0 - t * t` and hide, so quiet battlefields
//! clean themselves up via pooled transforms alone (no per-decal materials).
//! During the fade tail the remaining scale is computed by the pure guarded
//! [`decal_fade_scale_scaled_eased`] helper: marks linger near full size right
//! after the hold, then vanish faster toward the end (always at or above the
//! legacy linear curve, which [`decal_fade_scale_scaled`] keeps unchanged for
//! compatibility and tests). The hold and fade windows scale together with
//! the per-weapon lifetime multiplier [`decal_life_scale`] carried in
//! [`VfxEvent::ImpactDecal`] (see [`decal_fade_scale_scaled_eased`]), so heavy
//! guns' scorch marks linger a little longer and the SMG's clear faster. Every freshly placed decal also
//! plays a brief one-shot spawn pop via the pure guarded
//! [`decal_spawn_pop_eased`]`(age)` helper: it appears at
//! `1.0 + DECAL_SPAWN_POP_AMP` (`1.25x`) its jittered full size at placement
//! and settles quadratically as `1.0 + AMP * (1 - t)^2` back to `1.0` over
//! [`DECAL_SPAWN_POP_S`] (0.08 s; non-finite age maps to `1.0`) with zero
//! slope at the window end, so the fresh mark pops out and settles smoothly
//! (faster initial settle than the legacy linear [`decal_spawn_pop`], which
//! stays unchanged for compatibility and tests). The runtime `update_vfx`
//! decal loop multiplies `base_scale * decal_fade_scale_scaled_eased(age,
//! life_scale) * decal_spawn_pop_eased(age)`, so each impact stamps in with a
//! quick pop before settling to its jittered full size.
//! In sync with that pop, each freshly placed decal also twists in-plane
//! about its surface normal: its residual in-plane spin offset is
//! [`decal_spawn_spin_eased`]`(age)`, which starts at
//! [`DECAL_SPAWN_SPIN_AMP_RAD`] (0.55 rad, about 31.5 degrees) at placement
//! and eases out as `AMP * (1 - s)` where `s = smoothstep(t)` is the cubic
//! smoothstep `t * t * (3 - 2 * t)` of `t = (age /
//! DECAL_SPAWN_POP_S).clamp(0, 1)`, reaching 0 by 0.08 s and staying 0
//! afterwards (non-finite age maps to 0.0). The residual has zero slope at
//! both placement and window end, so it holds the twist near full briefly,
//! sheds the least twist in the first half, and settles gently to rest. It
//! is post-multiplied around the
//! decal's local +Y (the surface normal) as `base_rot *
//! Quat::from_rotation_y(decal_spawn_spin_eased(age))` so the scorch quad
//! stays flush on the surface while bursting into its final spin angle. The
//! legacy quadratic [`decal_spawn_spin`] stays unchanged for compatibility
//! and tests.
//! Emission sites
//! live in `game.rs` (fire / impact / HitConfirm / Death / GrappleConfirm,
//! local landing, remote footstep and landing edges, remote-death edge,
//! local and remote shot world hits); this module owns all entities.
//!
//! Pooling contract (plan: no per-frame allocs): every entity is spawned
//! once at Startup into fixed-size pools and recycled round-robin. Runtime
//! code only mutates `Transform`/`Visibility`/`MeshMaterial3d` of pooled
//! entities — no `commands.spawn`/`despawn` after setup, so the entity
//! count is constant (see `VFX_ENTITY_CAP`) and cannot leak.
//!
//! Density: counts scale with `QualitySettings::table().vfx_density`
//! (0.5 Low / 0.75 Medium / 1.0 High from `shared::config`), floored so the
//! 50% preset still shows the effect. `BR_VFX_DENSITY=<0..1>` overrides the
//! preset for screenshots/benches. `BR_TEST_VFX=1` is a screenshot aid:
//! continuous demo bursts + muzzle flash + tracer in front of the camera
//! (the headless screenshot driver has no input to fire with).
//!
//! Muzzle-flash tint: the shared outer/core muzzle materials are recolorized
//! in place (no new assets, entities, or draw calls) whenever the equipped
//! weapon changes, so the flash matches that weapon's tracer tint
//! ([`crate::game::tracer_tint`]); see [`muzzle_flash_colors`]. The cross
//! flash quads also scale their base size per weapon via
//! [`muzzle_flash_scale`] / [`muzzle_flash_size_eased`], so sniper/shotgun/LMG
//! flashes read larger and SMG smaller. The runtime quad size follows the
//! eased quadratic curve [`muzzle_flash_size_eased`]`(t01, weapon_id)`
//! (`(MUZZLE_FLASH_BASE_SCALE + MUZZLE_FLASH_GROW_SCALE * t^2) * scale`):
//! it keeps the same peak at `t = 1` (`0.22` before the per-weapon scale) and
//! the same floor at `t = 0` (`0.13`) as the legacy linear
//! [`muzzle_flash_size`] (kept unchanged for compatibility and tests), but
//! shrinks faster right after the shot and feathers into the floor with zero
//! slope at expiry. The quad size is also multiplied by a fast flicker whose
//! runtime curve is the cubic-smoothstep-eased [`muzzle_flash_flicker_eased`]`(t)`
//! (`MUZZLE_FLASH_FLICKER_AMP = 0.08`, `MUZZLE_FLASH_FLICKER_RAD_PER_S = 47.0`,
//! bounded 0.92x..=1.08x, non-finite time maps to 1.0) in `update_muzzle`, so
//! each shot's flash crackles and shimmers while it grows, lingering at the
//! crest and trough with zero slope and snapping faster through the crossings.
//! The legacy raw sine helper [`muzzle_flash_flicker`] stays unchanged for
//! compatibility and tests. Both the light and the quads normalize their decay
//! over the per-weapon window [`crate::game::muzzle_flash_life_s`], so heavy
//! guns flash a little longer while the SMG's flash is snappier.
//!
//! Impact bursts: the pooled chip/dust burst left at a bullet hit carries a
//! per-weapon `size_scale` (see [`impact_burst_scale`]) through
//! [`VfxQueue::impact_burst_for`], so heavy guns throw larger, faster and more
//! chips while the SMG throws a smaller, softer, thinner burst. The chip count
//! follows the same sanitized per-weapon scale via [`impact_chip_count_for`]
//! (base 12 on players, 8 on world hits), still multiplied by `vfx_density`
//! at emit; rifle/unknown ids keep the historical base counts. The 3-cube
//! dust puff's size now follows the same per-weapon impact scale at half
//! strength via [`impact_dust_scale`] (sniper kicks up bigger dust, the SMG
//! smaller, rifle/unknown exactly 1.0), and its launch speed follows the same
//! damped scale via [`impact_dust_speed`] (base
//! [`IMPACT_DUST_BASE_SPEED`] = 0.8 m/s, sniper 0.96, SMG 0.72,
//! rifle/unknown exactly 0.8), while the dust count (3, density-scaled) and
//! the chip behavior stay as before. Impact and death voxel chips also ease
//! their cumulative tumble angle over life via the cubic cumulative helper
//! [`chip_tumble_angle_scale_eased`]`(t01)`, shedding [`CHIP_TUMBLE_DECAY`] =
//! 0.4 of their angular sweep by the end of life (multiplier 1.0 -> 0.6,
//! smoothstep instantaneous rate 1.0x -> 0.6x at mid-life -> 0.2x spin at
//! expiry with zero rate slope at spawn and expiry, still positive so the
//! tumble never reverses; the legacy linear [`chip_tumble_angle_scale`] stays
//! for compatibility and tests), so flying debris spins fastest right at impact
//! and settles into a calmer tumble as it falls, while casings and muzzle
//! smoke keep their own easing and sparks keep constant-rate tumble.
//!
//! Dust puff particles (impact dust, landing dust, sprint/slide/footstep dust)
//! also ease their cumulative tumble angle over life via the cubic cumulative
//! helper [`dust_tumble_angle_scale_eased`]`(t01)`, shedding
//! [`DUST_TUMBLE_DECAY`] = 0.45 of their angular sweep by the end of life
//! (multiplier 1.0 -> 0.55, smoothstep instantaneous rate 1.0x -> 0.55x at
//! mid-life -> 0.1x spin at expiry with zero rate slope at spawn and expiry,
//! still positive so the tumble never reverses; the legacy linear
//! [`dust_tumble_angle_scale`] stays for compatibility and tests), so fresh
//! dust puffs spin livelier when kicked up and settle into a calmer roll as
//! they swell and fade; casings, muzzle smoke and chips keep their own easing
//! helpers and sparks stay constant-rate.
//!
//! Footstep dust: local and remote stride puffs use [`footstep_dust_count`]
//! (4 cubes sprinting vs 2 walking) and [`footstep_dust_scale`] (sprint puffs
//! are also slightly larger, [`FOOTSTEP_SPRINT_DUST_SCALE`] 1.2 vs the neutral
//! walk 1.0) through [`VfxQueue::dust_puff_scaled`], so sprint strides kick up
//! visibly more and bigger cubes. Walk strides, slide dust and grapple/death
//! dust are unchanged.
//!
//! Fall-scaled landing dust size: local and remote landings carry a cube size
//! multiplier from the eased smoothstep runtime helper
//! [`landing_dust_scale_eased`], which shares guards, thresholds and
//! endpoints with the legacy linear [`landing_dust_scale`] (kept unchanged
//! for compatibility and tests): neutral 1.0 when gentler than
//! [`LANDING_DUST_MIN_VY`] or non-finite, 0.85 at -4 m/s, 1.15 at -8 m/s and
//! 1.45 at -12 m/s and beyond. Gentle landings stay near the small size
//! (0.94375 vs the legacy 1.0 at -6 m/s) while hard falls bloom to the full
//! size late (1.35625 vs the legacy 1.3 at -10 m/s), with zero slope at both
//! thresholds; landing dust counts, footstep dust, slide dust, camera dip and
//! emit positions stay unchanged.
//!
//! Hit pops: the pooled hit-confirm diamond pop and its spark burst also carry
//! a per-weapon `size_scale` (see [`hit_pop_weapon_scale`]), `life_scale`
//! (see [`hit_pop_life_weapon_scale`]) and `spin_scale` (see
//! [`hit_pop_spin_weapon_scale`]) through [`VfxQueue::hit_pop_for`]:
//! sniper/shotgun/LMG pop a larger diamond, throw faster, larger and more
//! sparks and linger a little longer, while the SMG pops smaller, softer,
//! sparser and snappier. The spark count follows the same sanitized per-weapon
//! size scale via [`hit_pop_spark_count_for`] (base 12 on kill, 5 on hit,
//! still multiplied by `vfx_density` at emit), so rifle/unknown ids keep the
//! historical counts. Heavy weapons' pop diamonds also tumble slower and
//! weightier while the SMG's spins faster (base rates and kill-vs-hit boost
//! stay unchanged); the legacy [`VfxQueue::hit_pop`] sends neutral 1.0 scales.
//! The pop diamond's cumulative tumble angle also eases over its life via the
//! cubic cumulative helper [`hit_pop_tumble_angle_scale_eased`]`(t01)`,
//! shedding [`HIT_POP_TUMBLE_DECAY`] = 0.35 of its angular sweep by the end of
//! life (multiplier 1.0 -> 0.65, smoothstep instantaneous rate 1.0x -> 0.65x
//! at mid-life -> 0.3x with zero rate slope at spawn and expiry, still
//! positive so the tumble never reverses), so fresh pops spin fastest as they
//! punch out and settle smoothly as they shrink; the legacy linear
//! [`hit_pop_tumble_angle_scale`] stays for compatibility and tests. The pop
//! diamond's scale also eases over its life via the pure guarded
//! [`hit_pop_scale_eased`]`(killed, t)` helper, which warps normalized age
//! through the cubic smoothstep `s = t * t * (3.0 - 2.0 * t)` before the
//! expand-and-shrink envelope: the pop grows in gently with zero slope at
//! placement (instead of jumping from `0.3 * base` with nonzero velocity),
//! peaks near mid-life (`base * 0.6375` at `t = 0.5`), and settles more
//! quickly into the `0.05` floor near expiry (`base * 0.06998` at `t = 0.99`,
//! already flooring by `t = 0.96`), while preserving the endpoints
//! (`base * 0.3` at `t = 0`, `base * 0.07` at `t = 1`), midpoint and kill
//! boost (`base` 1.0 killed vs 0.55 non-killed); the legacy linear
//! [`hit_pop_scale`] stays for compatibility and tests. Spin rates and
//! per-weapon spin/life scales are unchanged.
//!
//! Spark spawn pop: fresh [`ParticleKind::Spark`] particles also play a brief
//! one-shot spawn scale pop via the pure guarded [`spark_spawn_pop_eased`]
//! `(age)` helper: right at spawn they appear `1.0 + SPARK_SPAWN_POP_AMP`
//! (1.35x) their normal shrink-curve size and settle quadratically as
//! `1.0 + AMP * (1 - t)^2` back to 1.0x over [`SPARK_SPAWN_POP_S`] (0.06 s;
//! non-finite age maps to 1.0) with zero slope at the window end, so fresh
//! sparks flash bigger at birth and ease out smoothly (faster initial settle
//! than the legacy linear [`spark_spawn_pop`], which stays unchanged for
//! compatibility and tests). This multiplies the unchanged
//! `p.size * fade.powf(0.4).max(0.05)` shrink curve in `update_vfx` for
//! `ParticleKind::Spark` only; other particle kinds, tumble easing,
//! gravity/drag, pooling and emission stay unchanged.
//!
//! Casing spawn pop: fresh [`ParticleKind::Casing`] particles also play a brief
//! one-shot spawn scale pop via the pure guarded [`casing_spawn_pop_eased`]
//! `(age)` helper: right at ejection they appear `1.0 + CASING_SPAWN_POP_AMP`
//! (1.22x) their normal shrink-curve size and settle quadratically as
//! `1.0 + AMP * (1 - t)^2` back to 1.0x over [`CASING_SPAWN_POP_S`] (0.07 s;
//! non-finite age maps to 1.0) with zero slope at the window end, so freshly
//! ejected brass flashes slightly larger and eases out quickly (faster
//! initial settle than the legacy linear [`casing_spawn_pop`], which stays
//! unchanged for compatibility and tests). This multiplies the unchanged
//! `p.size * fade.powf(0.4).max(0.05)` shrink curve in `update_vfx` for
//! `ParticleKind::Casing` only; sparks use [`spark_spawn_pop_eased`] and every
//! other particle kind, tumble easing, gravity/drag, pooling and emission stay
//! unchanged.
//!
//! Chip spawn pop: fresh voxel chips ([`ParticleKind::ImpactChip`] impact
//! debris and [`ParticleKind::DeathChip`] death debris) also play a brief
//! one-shot spawn scale pop via the pure guarded [`chip_spawn_pop_eased`]
//! `(age)` helper: right at spawn they appear `1.0 + CHIP_SPAWN_POP_AMP`
//! (1.28x) their normal shrink-curve size and settle quadratically as
//! `1.0 + AMP * (1 - t)^2` back to 1.0x over [`CHIP_SPAWN_POP_S`] (0.05 s;
//! non-finite age maps to 1.0) with zero slope at the window end, so freshly
//! broken voxel debris flashes slightly larger and eases out quickly (faster
//! initial settle than the legacy linear [`chip_spawn_pop`], which stays
//! unchanged for compatibility and tests). This multiplies the unchanged
//! `p.size * fade.powf(0.4).max(0.05)` shrink curve in `update_vfx` for
//! `ParticleKind::ImpactChip | ParticleKind::DeathChip` only; sparks and
//! casings use [`spark_spawn_pop_eased`] / [`casing_spawn_pop_eased`], and
//! muzzle smoke, hit pops, decals, tumble easing, gravity/drag, pooling and
//! emission stay unchanged (dust puffs play their own pop below).
//!
//! Dust spawn pop: fresh [`ParticleKind::Dust`] puffs also play a brief
//! one-shot spawn scale pop via the pure guarded [`dust_spawn_pop_eased`]
//! `(age)` helper: right at spawn they appear `1.0 + DUST_SPAWN_POP_AMP`
//! (1.25x) their normal curve size and settle quadratically as
//! `1.0 + AMP * (1 - t)^2` back to 1.0x over [`DUST_SPAWN_POP_S`] (0.06 s;
//! non-finite age maps to 1.0) with zero slope at the window end, so fresh
//! puffs burst slightly larger as they are kicked up and ease into their
//! normal swell (faster initial settle than the legacy linear
//! [`dust_spawn_pop`], which stays unchanged for compatibility and tests).
//! This multiplies the eased swell-then-shrink curve
//! ([`particle_swell_size_eased`]) in `update_vfx` for `ParticleKind::Dust`
//! only; spark/casing/chip pops, muzzle smoke, hit pops, tumble easing,
//! gravity/drag, pooling and emission stay unchanged.
//!
//! Muzzle-smoke spawn pop: fresh [`ParticleKind::MuzzleSmoke`] wisps also play
//! a brief one-shot spawn scale pop via the pure guarded
//! [`muzzle_smoke_spawn_pop_eased`]`(age)` helper: right at emission they
//! appear `1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP` (1.20x) their normal size and
//! settle quadratically as `1.0 + AMP * (1 - t)^2` back to 1.0x over
//! [`MUZZLE_SMOKE_SPAWN_POP_S`] (0.05 s; non-finite age maps to 1.0) with
//! zero slope at the window end, so a fresh muzzle wisp blooms slightly larger
//! as it leaves the barrel and eases into its normal swell (faster initial
//! settle than the legacy linear [`muzzle_smoke_spawn_pop`], which stays
//! unchanged for compatibility and tests). This multiplies the eased
//! swell-then-shrink curve ([`particle_swell_size_eased`]) in `update_vfx`
//! for `ParticleKind::MuzzleSmoke` only; spark/casing/chip/dust pops, hit
//! pops, tumble easing, gravity/drag, pooling and emission stay unchanged.
//!
//! Dust/muzzle-smoke swell ramp: grow-then-shrink particles
//! ([`ParticleKind::Dust`] grow 2.0, [`ParticleKind::MuzzleSmoke`] grow 2.2)
//! ease their expansion over the first half of life via two pure guarded
//! helpers. [`particle_swell_progress_eased`]`(t01)` clamps normalized life
//! `t = t01.clamp(0.0, 1.0)` (non-finite `t01` -> 0.0), forms the legacy
//! linear swell progress `p = (t * 2.0).clamp(0.0, 1.0)` (which completes at
//! mid-life) and returns the cubic smoothstep `p * p * (3.0 - 2.0 * p)`.
//! [`particle_swell_size_eased`]`(base_size, t01, grow)` combines it with the
//! unchanged shrink/floor envelope as `base * (1.0 + (g - 1.0) * eased) *
//! fade.sqrt().max(0.05)` (non-finite `t01` -> `t = 0.0`, non-finite or
//! negative `base_size` -> 0.0, non-finite `grow` -> 1.0 and finite `grow`
//! clamped to at least 1.0). Endpoints, the midpoint (`t = 0.25`, `p = 0.5`
//! -> 0.5) and mid-life completion (`t >= 0.5` -> 1.0, holding full grow
//! through the shrink half) match the legacy inline linear ramp
//! `(t * 2.0).min(1.0)`, but the smoothstep has zero slope at spawn and at
//! the mid-life join, so dust puffs and muzzle smoke swell in softly
//! (`t = 0.125` -> progress 0.15625 vs legacy 0.25) and hand off smoothly
//! into the shrink half (`t = 0.375` -> 0.84375 vs legacy 0.75). Runtime
//! `update_vfx` uses [`particle_swell_size_eased`] for its `grow > 1.0`
//! branch, before layered spawn pops and the 0.004 scale floor.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::material::AlphaMode;
use bevy::mesh::Indices;
use bevy::prelude::*;
use bevy::render::render_resource::PrimitiveTopology;
use glam::Vec3;
use shared::movement::{GrapplePhase, MoveState};

use crate::game::{
    LocalPlayer, VIEWMODEL_LAYER, WorldCamera, muzzle_flash_life_s, tracer_life_scale, tracer_tint,
    tracer_width_scale,
};
use crate::render::QualitySettings;

/// Hard caps. Total VFX-owned entities = PARTICLE_POOL + tracer pool
/// (game.rs, 32) + HIT_POP_SLOTS + MUZZLE_ENTITIES + DECAL_POOL. All
/// pre-spawned.
pub const PARTICLE_POOL: usize = 192;
pub const HIT_POP_SLOTS: usize = 4;
pub const MUZZLE_ENTITIES: usize = 3;
/// Pooled scorch decals left on world geometry by bullet impacts.
pub const DECAL_POOL: usize = 48;
pub const VFX_ENTITY_CAP: usize = PARTICLE_POOL + HIT_POP_SLOTS + MUZZLE_ENTITIES + DECAL_POOL + 32;

/// Edge length (m) of the square scorch decal quad.
pub const DECAL_SIZE_M: f32 = 0.14;
/// Lift (m) along the surface normal to keep the decal off the voxel face
/// and avoid z-fighting.
pub const DECAL_SURFACE_OFFSET_M: f32 = 0.012;
/// Full-size hold time (s) of a pooled scorch decal before it starts to melt.
pub const DECAL_HOLD_S: f32 = 10.0;
/// Eased fade-out duration (s) of a pooled scorch decal after the hold.
pub const DECAL_FADE_S: f32 = 2.0;
/// Total pooled scorch decal lifetime (s): hold plus fade.
pub const DECAL_LIFETIME_S: f32 = DECAL_HOLD_S + DECAL_FADE_S;
/// Duration (seconds) of the one-shot spawn pop on a freshly placed scorch
/// decal: the pop factor starts at `1.0 + DECAL_SPAWN_POP_AMP` at placement
/// and settles quadratically back to `1.0` over this window with zero slope
/// at the end (see [`decal_spawn_pop_eased`]), then holds at full size.
pub const DECAL_SPAWN_POP_S: f32 = 0.08;
/// Fractional extra scale at the instant a scorch decal is placed: the pop
/// factor peaks at `1.0 + AMP` (1.25x) so each impact stamp visibly pops in
/// before settling to its jittered base size.
pub const DECAL_SPAWN_POP_AMP: f32 = 0.25;
/// Extra in-plane spawn-twist angle (radians) of a freshly placed scorch
/// decal at the moment of placement: the scorch quad starts rotated this
/// many radians about its surface normal and eases back to its resting
/// random spin over [`DECAL_SPAWN_POP_S`] via [`decal_spawn_spin_eased`]
/// in sync with the eased scale spawn pop ([`decal_spawn_pop_eased`]), so
/// fresh impacts snap into place. The residual follows a cubic smoothstep
/// with zero angular slope at both placement and window end, holding the
/// twist near full briefly, shedding the least twist in the first half,
/// and settling gently to rest. 0.55 rad is about 31.5 degrees; bounded
/// residual offset `0.0..=DECAL_SPAWN_SPIN_AMP_RAD`. The legacy quadratic
/// [`decal_spawn_spin`] stays unchanged for compatibility and tests.
pub const DECAL_SPAWN_SPIN_AMP_RAD: f32 = 0.55;

/// World placement for a scorch decal stuck to a surface hit at `point`
/// with outward `normal`.
///
/// - `normal` is normalized; zero, non-finite or sub-epsilon normals fall
///   back to `+Y`.
/// - `point` must be finite; otherwise it falls back to `Vec3::ZERO` so the
///   resulting transform is always finite.
/// - position = `point + n * DECAL_SURFACE_OFFSET_M`.
/// - rotation maps the quad's default `+Y` facing onto `n` with zero
///   in-plane spin (see [`decal_orientation`]); `place_decal` adds the
///   per-impact spin variation.
///
/// Pure and deterministic, so it is unit-tested directly.
pub fn decal_placement(point: Vec3, normal: Vec3) -> (Vec3, Quat) {
    let n = if normal.is_finite() && normal.length_squared() > 1e-12 {
        normal.normalize()
    } else {
        Vec3::Y
    };
    let base = if point.is_finite() { point } else { Vec3::ZERO };
    let pos = base + n * DECAL_SURFACE_OFFSET_M;
    let rot = decal_orientation(normal, 0.0);
    (pos, rot)
}

/// Orientation for a scorch decal stuck to a surface with outward `normal`,
/// spun by `spin` radians in the plane of the surface.
///
/// - `normal` is normalized with the same rule as [`decal_placement`]:
///   zero, non-finite or sub-epsilon normals fall back to `+Y`.
/// - `spin` rotates about the quad's local `+Y` axis, which after
///   `Quat::from_rotation_arc(Vec3::Y, n)` alignment IS the surface normal,
///   so the quad stays flush on the surface while rotating in-plane. A
///   non-finite `spin` falls back to `0.0`.
///
/// Pure and deterministic, so it is unit-tested directly.
pub fn decal_orientation(normal: Vec3, spin: f32) -> Quat {
    let n = if normal.is_finite() && normal.length_squared() > 1e-12 {
        normal.normalize()
    } else {
        Vec3::Y
    };
    let spin = if spin.is_finite() { spin } else { 0.0 };
    Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(spin)
}

/// Edge length (m) of a scorch decal for a uniform RNG draw `jitter01` in
/// `[0, 1]`: linear from `0.85x` to `1.15x` [`DECAL_SIZE_M`], with `0.5`
/// landing exactly on [`DECAL_SIZE_M`]. Out-of-range draws clamp to the
/// range and non-finite draws use the `0.5` midpoint, so the result is
/// always finite and within `[0.85x, 1.15x]`.
pub fn decal_size(jitter01: f32) -> f32 {
    let j = if jitter01.is_finite() {
        jitter01.clamp(0.0, 1.0)
    } else {
        0.5
    };
    DECAL_SIZE_M * (0.85 + 0.30 * j)
}

/// Next round-robin scorch decal slot: `(next + 1) % DECAL_POOL`. Wraps
/// from the last slot back to 0 so the fixed pool is recycled forever.
pub fn decal_next_slot(next: usize) -> usize {
    (next + 1) % DECAL_POOL
}

/// Scale multiplier over a scorch decal's life: 1.0 up to `DECAL_HOLD_S`,
/// then linearly to 0.0 across `DECAL_FADE_S`, and 0.0 at/after
/// `DECAL_LIFETIME_S`. Non-finite age returns 0.0 (hide); negative age
/// returns 1.0. Scale is the fade proxy because the decal material is
/// shared across the pool.
#[allow(dead_code)] // kept for back-compat and tests; runtime uses `decal_fade_scale_scaled_eased`
pub fn decal_fade_scale(age: f32) -> f32 {
    if !age.is_finite() {
        return 0.0;
    }
    if age <= DECAL_HOLD_S {
        return 1.0;
    }
    if age >= DECAL_LIFETIME_S {
        return 0.0;
    }
    1.0 - (age - DECAL_HOLD_S) / DECAL_FADE_S
}

/// Fade scale of a pooled scorch decal at `age` seconds since placement
/// for lifetime scale `life_scale` (sanitized through
/// [`sanitize_impact_scale`]: non-finite -> 1.0, finite clamp `[0.5, 1.5]`).
/// The hold window is `DECAL_HOLD_S * scale` and the fade window is
/// `DECAL_FADE_S * scale`, so at `life_scale == 1.0` this equals
/// [`decal_fade_scale`]`(age)` exactly. Non-finite `age` returns 0.0;
/// `age <= hold` returns 1.0; `age >= hold + fade` returns 0.0; otherwise
/// `1.0 - (age - hold) / fade`. Always finite in `0.0..=1.0`, deterministic.
/// Pure.
#[allow(dead_code)] // legacy linear curve kept for compatibility and tests; runtime uses decal_fade_scale_scaled_eased
pub fn decal_fade_scale_scaled(age: f32, life_scale: f32) -> f32 {
    if !age.is_finite() {
        return 0.0;
    }
    let b = sanitize_impact_scale(life_scale);
    let hold = DECAL_HOLD_S * b;
    let fade = DECAL_FADE_S * b;
    if age <= hold {
        return 1.0;
    }
    if age >= hold + fade {
        return 0.0;
    }
    1.0 - (age - hold) / fade
}

/// Eased fade scale of a pooled scorch decal at `age` seconds since placement
/// for lifetime scale `life_scale` (sanitized through
/// [`sanitize_impact_scale`]: non-finite -> 1.0, finite clamp `[0.5, 1.5]`).
/// Uses the same hold window `DECAL_HOLD_S * scale` and fade window
/// `DECAL_FADE_S * scale` as [`decal_fade_scale_scaled`], but during the fade
/// tail the remaining scale follows an ease-in melt `1.0 - t * t` with `t =
/// ((age - hold) / fade).clamp(0.0, 1.0)`: scorch marks linger near full size
/// right after the hold and then melt away quicker toward the end, staying at
/// or above the legacy linear curve throughout the fade. Non-finite `age`
/// returns 0.0; `age <= hold` returns 1.0; `age >= hold + fade` returns 0.0.
/// Always finite in `0.0..=1.0`, non-increasing with age, deterministic.
/// Pure. Runtime decal scale uses this; [`decal_fade_scale_scaled`] is kept
/// unchanged for compatibility and tests.
pub fn decal_fade_scale_scaled_eased(age: f32, life_scale: f32) -> f32 {
    if !age.is_finite() {
        return 0.0;
    }
    let b = sanitize_impact_scale(life_scale);
    let hold = DECAL_HOLD_S * b;
    let fade = DECAL_FADE_S * b;
    if age <= hold {
        return 1.0;
    }
    if age >= hold + fade {
        return 0.0;
    }
    let t = ((age - hold) / fade).clamp(0.0, 1.0);
    1.0 - t * t
}

/// One-shot spawn pop factor for a scorch decal at `age` seconds since
/// placement: `1.0` for non-finite `age` or once `age >= DECAL_SPAWN_POP_S`;
/// `1.0 + DECAL_SPAWN_POP_AMP` (1.25) at `age <= 0.0`; otherwise
/// `1.0 + AMP * (1.0 - (age / S).clamp(0.0, 1.0))`, decaying linearly back
/// to rest. Multiplied with [`decal_fade_scale_scaled_eased`] when driving the
/// pooled decal transform scale. Bounded `1.0..=1.25`, finite and
/// deterministic. Pure.
#[allow(dead_code)] // legacy linear spawn-pop curve kept for compatibility and tests; runtime uses decal_spawn_pop_eased
pub fn decal_spawn_pop(age: f32) -> f32 {
    if !age.is_finite() || age >= DECAL_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + DECAL_SPAWN_POP_AMP;
    }
    let t = (age / DECAL_SPAWN_POP_S).clamp(0.0, 1.0);
    1.0 + DECAL_SPAWN_POP_AMP * (1.0 - t)
}

/// Eased one-shot spawn scale-pop factor for a scorch decal at `age` seconds
/// since placement: `1.0` for non-finite `age` or once `age >=
/// DECAL_SPAWN_POP_S`; `1.0 + DECAL_SPAWN_POP_AMP` (1.25) at `age <= 0.0`;
/// otherwise `t = (age / DECAL_SPAWN_POP_S).clamp(0.0, 1.0)`, `rest = 1.0 -
/// t` and returns `1.0 + DECAL_SPAWN_POP_AMP * rest * rest` - a quadratic
/// ease-out settle from the full 1.25x pop at placement to 1.0x over
/// [`DECAL_SPAWN_POP_S`] (0.08 s) with zero slope at the window end, so the
/// fresh mark pops out and settles smoothly (faster initial settle than the
/// legacy linear [`decal_spawn_pop`], equal at the endpoints and bounded
/// between 1.0 and the linear curve inside the window). Multiplied with the
/// eased fade curve `decal_fade_scale_scaled_eased` when driving pooled decal
/// transforms; [`decal_spawn_pop`] stays unchanged for compatibility/tests.
/// Always finite, bounded `1.0..=1.0 + DECAL_SPAWN_POP_AMP` (1.0..=1.25),
/// non-increasing as `age` grows, deterministic. Pure.
pub fn decal_spawn_pop_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= DECAL_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + DECAL_SPAWN_POP_AMP;
    }
    let t = (age / DECAL_SPAWN_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    1.0 + DECAL_SPAWN_POP_AMP * rest * rest
}

/// Residual in-plane spawn-twist offset (radians) for a scorch decal at
/// `age` seconds since placement: 0.0 for non-finite `age` or once
/// `age >= DECAL_SPAWN_POP_S`; `DECAL_SPAWN_SPIN_AMP_RAD` (0.55 rad) at
/// `age <= 0.0`; otherwise `t = (age / DECAL_SPAWN_POP_S).clamp(0.0, 1.0)`
/// and returns `DECAL_SPAWN_SPIN_AMP_RAD * (1.0 - t) * (1.0 - t)` - an
/// ease-out quadratic decay from the full twist at placement to 0 by the
/// end of [`DECAL_SPAWN_POP_S`] (0.08 s), in sync with [`decal_spawn_pop`].
/// The instantaneous angular speed magnitude `2.0 * AMP * (1.0 - t) /
/// DECAL_SPAWN_POP_S` starts at ~13.75 rad/s and tapers linearly to 0, so
/// the twist settles smoothly without a snap/reversal and the cumulative
/// rotation stays continuous and monotonic. Always finite, bounded
/// `0.0..=DECAL_SPAWN_SPIN_AMP_RAD`, non-increasing as `age` grows,
/// deterministic. Pure.
#[allow(dead_code)] // legacy quadratic spawn-twist residual kept for compatibility and tests; runtime uses decal_spawn_spin_eased
pub fn decal_spawn_spin(age: f32) -> f32 {
    if !age.is_finite() || age >= DECAL_SPAWN_POP_S {
        return 0.0;
    }
    if age <= 0.0 {
        return DECAL_SPAWN_SPIN_AMP_RAD;
    }
    let t = (age / DECAL_SPAWN_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    DECAL_SPAWN_SPIN_AMP_RAD * rest * rest
}

/// Eased residual in-plane spawn-twist offset (radians) for a scorch decal
/// at `age` seconds since placement: 0.0 for non-finite `age` or once
/// `age >= DECAL_SPAWN_POP_S`; `DECAL_SPAWN_SPIN_AMP_RAD` (0.55 rad) at
/// `age <= 0.0`; otherwise `t = (age / DECAL_SPAWN_POP_S).clamp(0.0, 1.0)`,
/// `s = t * t * (3.0 - 2.0 * t)` (cubic smoothstep), and returns
/// `DECAL_SPAWN_SPIN_AMP_RAD * (1.0 - s)`. The instantaneous angular speed
/// magnitude `AMP * 6.0 * t * (1.0 - t) / DECAL_SPAWN_POP_S` is zero at both
/// placement and window end, so the twist holds near full briefly, sheds the
/// least twist in the first half of the window, and settles softly to rest
/// in sync with [`decal_spawn_pop_eased`]. Inside the window it stays at or
/// above the legacy quadratic [`decal_spawn_spin`] residual. Always finite,
/// bounded `0.0..=DECAL_SPAWN_SPIN_AMP_RAD`, non-increasing as `age` grows,
/// deterministic. Pure.
pub fn decal_spawn_spin_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= DECAL_SPAWN_POP_S {
        return 0.0;
    }
    if age <= 0.0 {
        return DECAL_SPAWN_SPIN_AMP_RAD;
    }
    let t = (age / DECAL_SPAWN_POP_S).clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    DECAL_SPAWN_SPIN_AMP_RAD * (1.0 - s)
}

/// Normalized swell progress for the grow-then-shrink particles
/// (`ParticleKind::Dust`, `ParticleKind::MuzzleSmoke`) at normalized life
/// `t01`: `0.0` for non-finite `t01`; otherwise `t = t01.clamp(0.0, 1.0)`,
/// `p = (t * 2.0).clamp(0.0, 1.0)` (the legacy linear swell completes at
/// mid-life) and returns the cubic smoothstep `p * p * (3.0 - 2.0 * p)`.
/// Returns `0.0` exactly for `t <= 0.0` (including `0.0` and `-0.5`), `0.5`
/// at `t = 0.25` (parity with the legacy linear `p`), `0.15625` at
/// `t = 0.125` (vs legacy 0.25), `0.84375` at `t = 0.375` (vs legacy 0.75)
/// and `1.0` exactly for `t >= 0.5` (the swell completes at mid-life as
/// before and holds full grow through the shrink half). The zero slope at
/// `p = 0` and `p = 1` makes the puff swell in softly near spawn (`t = 0.005`
/// -> about 0.000298) and join the shrink half smoothly near mid-life
/// (`t = 0.495` -> about 0.999702). Always finite in `0.0..=1.0`,
/// non-decreasing in `t`, deterministic. Pure.
pub fn particle_swell_progress_eased(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 0.0;
    }
    let t = t01.clamp(0.0, 1.0);
    let p = (t * 2.0).clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

/// Eased full grow-branch particle scale before spawn pop for a
/// grow-then-shrink particle (`ParticleKind::Dust`, `ParticleKind::MuzzleSmoke`)
/// at normalized life `t01`, base size `base_size` and grow factor `grow`;
/// replaces the old inline linear swell curve in `update_vfx`. Sanitizes:
/// non-finite `t01` -> `t = 0.0`, else `t = t01.clamp(0.0, 1.0)`; non-finite
/// `base_size` -> `0.0`, else `base = base_size.max(0.0)`; non-finite `grow`
/// -> `1.0`, else `g = grow.max(1.0)`. Then `fade = (1.0 - t).max(0.0)` and
/// returns `base * (1.0 + (g - 1.0) * particle_swell_progress_eased(t)) *
/// fade.sqrt().max(0.05)`. For `base_size = 0.06`, `grow = 2.0`: `0.06` at
/// `t = 0.0`, about 0.064894 at `t = 0.125` (vs legacy linear 0.070156),
/// 0.077942 at `t = 0.25` (parity), 0.087457 at `t = 0.375` (vs legacy
/// 0.083010), 0.084853 at `t = 0.5` (parity) and 0.006 at `t = 1.0` (parity,
/// 0.05 floor). Always finite and bounded `0.0..=base * g` for finite
/// inputs, continuous in `t01`, deterministic. Pure.
pub fn particle_swell_size_eased(base_size: f32, t01: f32, grow: f32) -> f32 {
    let t = if t01.is_finite() {
        t01.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let base = if base_size.is_finite() {
        base_size.max(0.0)
    } else {
        0.0
    };
    let g = if grow.is_finite() { grow.max(1.0) } else { 1.0 };
    let fade = (1.0 - t).max(0.0);
    base * (1.0 + (g - 1.0) * particle_swell_progress_eased(t)) * fade.sqrt().max(0.05)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleKind {
    /// Warm voxel chips flying off an impact point (gravity, tumble that
    /// eases off over life via the cubic cumulative
    /// [`chip_tumble_angle_scale_eased`] so debris spins fastest at impact,
    /// holds its spin early and settles smoothly as it falls). Fresh chips also play a
    /// brief one-shot spawn scale pop via [`chip_spawn_pop_eased`]`(age)`: they
    /// appear `1.0 + CHIP_SPAWN_POP_AMP` (1.28x) their shrink-curve size right
    /// at spawn and settle quadratically (ease-out with zero slope at the
    /// window end) back to 1.0x over [`CHIP_SPAWN_POP_S`] (0.05 s; non-finite
    /// age maps to 1.0), multiplied with the unchanged chip shrink curve
    /// `p.size * fade.powf(0.4).max(0.05)` in `update_vfx`.
    ImpactChip,
    /// Pale expanding cubes (gravity-less, drag, grow-then-shrink with the
    /// eased swell ramp [`particle_swell_size_eased`] / grow 2.0, tumble eased
    /// over life via the cubic cumulative [`dust_tumble_angle_scale_eased`]
    /// so fresh puffs hold their spin early, spin livelier when kicked up and
    /// settle smoothly as they swell and fade). Fresh dust
    /// puffs also play a brief one-shot spawn scale pop via
    /// [`dust_spawn_pop_eased`] `(age)`: they appear `1.0 + DUST_SPAWN_POP_AMP`
    /// (1.25x) their normal size right at spawn and settle quadratically
    /// (ease-out with zero slope at the window end) back to 1.0x over
    /// [`DUST_SPAWN_POP_S`] (0.06 s; non-finite age maps to 1.0), multiplying
    /// the eased swell-then-shrink curve ([`particle_swell_size_eased`]) in
    /// `update_vfx` for
    /// `ParticleKind::Dust` only; spark/casing/chip pops, muzzle smoke, hit
    /// pops, tumble easing, gravity/drag, pooling and emission stay unchanged.
    Dust,
    /// Small bright fast sparks (grapple attach); fresh sparks play a brief
    /// one-shot spawn scale pop via [`spark_spawn_pop_eased`] layered on their
    /// shrink curve.
    Spark,
    /// Red/dark chips for death puffs (bigger, mixed with dust, tumble eased
    /// over life via the cubic cumulative [`chip_tumble_angle_scale_eased`] like
    /// impact chips). Fresh
    /// death chips also play the same brief one-shot spawn scale pop via
    /// [`chip_spawn_pop_eased`]`(age)`: they appear `1.0 + CHIP_SPAWN_POP_AMP`
    /// (1.28x) their shrink-curve size right at spawn and settle quadratically
    /// (ease-out with zero slope at the window end) back to 1.0x over
    /// [`CHIP_SPAWN_POP_S`] (0.05 s; non-finite age maps to 1.0), multiplied
    /// with the unchanged chip shrink curve `p.size * fade.powf(0.4).max(0.05)`
    /// in `update_vfx`.
    DeathChip,
    /// Small brass shell casing ejected from the local gun on each shot
    /// (gravity, light drag, tumbling that eases off over its life via the
    /// cubic cumulative [`casing_tumble_angle_scale_eased`] so brass spins
    /// fastest off the muzzle, holds its spin early and eases smoothly into a
    /// weightier roll). Fresh casings also play a brief
    /// one-shot spawn scale pop via [`casing_spawn_pop_eased`]`(age)`: they
    /// appear `1.0 + CASING_SPAWN_POP_AMP` (1.22x) their shrink-curve size
    /// right at ejection and settle quadratically (ease-out with zero slope at
    /// the window end) back to 1.0x over [`CASING_SPAWN_POP_S`] (0.07 s;
    /// non-finite age maps to 1.0), multiplied with the unchanged casing shrink
    /// curve `p.size * fade.powf(0.4).max(0.05)` in `update_vfx` for
    /// `ParticleKind::Casing` only; spark, chip, dust, muzzle-smoke and
    /// hit-pop behaviour, tumble easing, gravity/drag, pooling and emission
    /// stay unchanged.
    Casing,
    /// Warm pale gun-smoke cube that rises and grows: negative gravity
    /// (upward drift), light drag, short growing-then-shrinking life eased by
    /// the eased swell ramp [`particle_swell_size_eased`] (grow 2.2), and a
    /// tumble that eases off over life via the cubic cumulative
    /// [`muzzle_smoke_tumble_angle_scale_eased`] so fresh smoke rolls livelier
    /// out of the barrel, holds its spin early and calms smoothly as it rises.
    /// Fresh wisps also play a brief one-shot spawn scale pop via
    /// [`muzzle_smoke_spawn_pop_eased`]`(age)`: they appear
    /// `1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP` (1.20x) their normal size at
    /// emission and settle quadratically (ease-out with zero slope at the
    /// window end) back to 1.0x over [`MUZZLE_SMOKE_SPAWN_POP_S`] (0.05 s;
    /// non-finite age maps to 1.0), multiplying the eased swell-then-shrink
    /// curve ([`particle_swell_size_eased`]) in `update_vfx` for
    /// `ParticleKind::MuzzleSmoke`
    /// only; spark/casing/chip/dust pops, hit pops, tumble easing,
    /// gravity/drag, pooling and emission stay unchanged.
    MuzzleSmoke,
}

impl ParticleKind {
    fn idx(self) -> usize {
        match self {
            ParticleKind::ImpactChip => 0,
            ParticleKind::Dust => 1,
            ParticleKind::Spark => 2,
            ParticleKind::DeathChip => 3,
            ParticleKind::Casing => 4,
            ParticleKind::MuzzleSmoke => 5,
        }
    }
    /// (gravity m/s^2, drag 1/s, grow factor, base size m)
    fn params(self) -> (f32, f32, f32, f32) {
        match self {
            ParticleKind::ImpactChip => (9.8, 0.6, 1.0, 0.055),
            ParticleKind::Dust => (-0.4, 2.2, 2.0, 0.06),
            ParticleKind::Spark => (4.0, 0.8, 1.0, 0.04),
            ParticleKind::DeathChip => (6.0, 1.2, 1.0, 0.08),
            ParticleKind::Casing => (9.8, 0.35, 1.0, 0.03),
            ParticleKind::MuzzleSmoke => (-1.0, 1.8, 2.2, 0.035),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Particle {
    pub entity: Entity,
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
    pub life: f32,
    pub size: f32,
    pub spin: Vec3,
    pub kind: ParticleKind,
    pub active: bool,
    pub active_count: u32,
}

impl Default for Particle {
    fn default() -> Self {
        Self {
            entity: Entity::PLACEHOLDER,
            pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            age: 0.0,
            life: 0.0,
            size: 0.0,
            spin: Vec3::ZERO,
            kind: ParticleKind::ImpactChip,
            active: false,
            active_count: 0,
        }
    }
}

#[derive(Resource, Default)]
pub struct VfxPool {
    pub particles: Vec<Particle>,
    pub next: usize,
    /// Pre-made materials per ParticleKind (shared, never cloned per emit).
    pub materials: Vec<Handle<StandardMaterial>>,
    pub muzzle: Vec<Entity>,
    /// Shared outer-quad muzzle-flash material (two of the three pooled
    /// muzzle entities), recolored in place on weapon change.
    pub muzzle_mat: Option<Handle<StandardMaterial>>,
    /// Shared hot-core muzzle-flash material (the third pooled entity),
    /// recolored in place on weapon change.
    pub core_mat: Option<Handle<StandardMaterial>>,
    pub hit_pops: Vec<HitPop>,
    /// Pre-spawned scorch decal slots (fixed `DECAL_POOL` size).
    pub decals: Vec<Decal>,
    /// Round-robin cursor into `decals`.
    pub next_decal: usize,
    pub spawned_totals: Vec<u32>,
}

/// Per-slot state for a pooled scorch decal: its pre-spawned entity, the
/// jittered full-size edge length, age since last placement and whether the
/// slot is currently showing. Scale is faded from `base_scale` via the eased
/// [`decal_fade_scale_scaled_eased`] curve and popped in on placement via
/// the eased [`decal_spawn_pop_eased`] curve because all decals share one
/// material: the transform scale is `base_scale *
/// decal_fade_scale_scaled_eased(age, life_scale) *
/// decal_spawn_pop_eased(age)`. In sync with that pop, each freshly placed decal
/// also twists in-plane about its surface normal: the transform rotation is
/// `base_rot * Quat::from_rotation_y(decal_spawn_spin_eased(age))`, where
/// [`decal_spawn_spin_eased`] starts at [`DECAL_SPAWN_SPIN_AMP_RAD`]
/// (0.55 rad, about 31.5 degrees) and eases out as `AMP * (1 - s)` with
/// cubic smoothstep `s = t * t * (3 - 2 * t)` to 0 by
/// [`DECAL_SPAWN_POP_S`] (0.08 s; non-finite age maps to 0.0). Zero angular
/// slope at both placement and window end holds the twist near full briefly,
/// sheds the least twist in the first half, and settles gently to rest,
/// post-multiplied
/// around local +Y (the surface normal) so the quad stays flush while bursting
/// into its resting spin angle. The legacy quadratic [`decal_spawn_spin`]
/// stays unchanged for compatibility and tests.
#[derive(Clone, Copy)]
pub struct Decal {
    pub entity: Entity,
    pub base_scale: f32,
    pub age: f32,
    pub active: bool,
    /// Per-weapon lifetime multiplier stored sanitized (non-finite falls back
    /// to 1.0, finite values clamp to `[0.5, 1.5]`; see [`decal_life_scale`]
    /// and [`sanitize_impact_scale`]). 1.0 is the legacy neutral lifetime.
    pub life_scale: f32,
    /// Resting placement orientation `decal_orientation(normal, spin)`
    /// (without the spawn twist), stored so the decal loop can post-multiply
    /// the eased residual in-plane offset about its local +Y surface normal.
    pub base_rot: Quat,
}

/// Per-slot state for a pooled hit-confirm pop.
#[derive(Clone, Copy)]
pub struct HitPop {
    pub entity: Entity,
    pub pos: Vec3,
    pub age: f32,
    pub killed: bool,
    pub active: bool,
    /// Per-weapon pop size multiplier stored sanitized (non-finite falls back
    /// to 1.0, finite values clamp to `[0.5, 1.5]`; see
    /// [`hit_pop_weapon_scale`] and [`sanitize_impact_scale`]). 1.0 is the
    /// legacy neutral pop.
    pub size_scale: f32,
    /// Per-weapon pop lifetime multiplier stored sanitized (non-finite falls
    /// back to 1.0, finite values clamp to `[0.5, 1.5]`; see
    /// [`hit_pop_life_weapon_scale`] and [`sanitize_hit_pop_life_scale`]).
    /// 1.0 is the legacy neutral lifetime.
    pub life_scale: f32,
    /// Per-weapon tumble-spin multiplier stored sanitized (non-finite falls
    /// back to 1.0, finite values clamp to `[0.5, 1.5]`; see
    /// [`hit_pop_spin_weapon_scale`] and [`sanitize_impact_scale`]). It
    /// multiplies both spin axes of [`hit_pop_spin_rates`]; 1.0 is the legacy
    /// neutral spin.
    pub spin_scale: f32,
}

/// Events queued by gameplay systems; drained once per frame by
/// `update_vfx`. `last_impact` remembers the most recent local shot end
/// point so a server HitConfirm (which carries no position) can pop there.
#[derive(Resource, Default)]
pub struct VfxQueue {
    pub events: Vec<VfxEvent>,
    pub last_impact: Option<Vec3>,
    pub frames_emitted: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum VfxEvent {
    /// Pooled impact chip + dust burst at `pos`. `size_scale` is the
    /// per-weapon chip size/speed/count multiplier (see
    /// [`impact_burst_scale`]); it is sanitized at emit (non-finite falls
    /// back to 1.0, finite values clamp to `[0.5, 1.5]`) and scales the
    /// chips only: size and speed directly, and the chip count through
    /// [`impact_chip_count_for`] before `vfx_density` scaling. The dust puff
    /// size is scaled by the dampened [`impact_dust_scale`]`(size_scale)`
    /// (bounded `[0.75, 1.25]`, rifle/unknown 1.0) and its launch speed by
    /// the same damped scale via [`impact_dust_speed`]`(size_scale)` (base
    /// [`IMPACT_DUST_BASE_SPEED`] 0.8 m/s, bounded `[0.6, 1.0]`,
    /// rifle/unknown exactly 0.8), while the dust count stays unchanged. The
    /// legacy [`VfxQueue::impact_burst`] API always sends 1.0.
    ImpactBurst {
        pos: Vec3,
        on_player: bool,
        size_scale: f32,
    },
    /// Pooled hit-confirm pop at `pos` plus its spark burst. `size_scale` is
    /// the per-weapon pop size/speed/count multiplier (see
    /// [`hit_pop_weapon_scale`]): it multiplies the diamond's
    /// [`hit_pop_scale_eased`] curve, the spark burst speed, the spark size and,
    /// via [`hit_pop_spark_count_for`], the spark count before `vfx_density`
    /// scaling. It is sanitized at emit (non-finite falls back to 1.0, finite
    /// values clamp to `[0.5, 1.5]`).
    /// `life_scale` is the per-weapon pop lifetime multiplier (see
    /// [`hit_pop_life_weapon_scale`]): it multiplies the base
    /// [`hit_pop_life`] of hit or kill pops and is sanitized at emit the same
    /// way. `spin_scale` is the per-weapon tumble-spin multiplier (see
    /// [`hit_pop_spin_weapon_scale`]): it multiplies both axes of
    /// [`hit_pop_spin_rates`], is sanitized at emit the same way and is stored
    /// on the slot to scale the diamond's tumble. The legacy
    /// [`VfxQueue::hit_pop`] API always sends 1.0 for all three scales.
    HitPop {
        pos: Vec3,
        killed: bool,
        size_scale: f32,
        life_scale: f32,
        spin_scale: f32,
    },
    DeathPuff {
        pos: Vec3,
    },
    /// Small ground-contact dust puff at `pos`. `count` is a base count
    /// scaled by `vfx_density` at emit. `size_scale` multiplies the cube
    /// size only (see [`landing_dust_scale_eased`], the runtime landing-dust
    /// size curve; the legacy linear [`landing_dust_scale`] stays for
    /// compatibility and tests): it is sanitized at emit (non-finite falls
    /// back to 1.0, finite values clamp to `[0.5, 1.5]`).
    /// The legacy [`VfxQueue::dust_puff`] API (walk strides, slides,
    /// grapple/death dust) always sends the neutral 1.0; fall-scaled landings
    /// and sprint strides use [`VfxQueue::dust_puff_scaled`].
    DustPuff {
        pos: Vec3,
        count: u32,
        size_scale: f32,
    },
    GrappleSpark {
        pos: Vec3,
    },
    /// One brass shell casing with an explicit initial velocity (already
    /// world-space; see [`casing_eject_for`] for the per-weapon scaled eject
    /// built on [`casing_eject`]). Not density-scaled. `size_scale` is the
    /// per-weapon casing size multiplier (see [`casing_size_scale`]): it
    /// multiplies [`ParticleKind::Casing`]'s base mesh size and is sanitized
    /// at emit (non-finite falls back to 1.0, finite values clamp to
    /// `[0.5, 1.5]`). 1.0 is the legacy neutral casing; [`VfxQueue::casing`]
    /// always sends 1.0. `life_scale` is the per-weapon casing lifetime
    /// multiplier (see [`casing_life_scale`]): it multiplies
    /// [`CASING_LIFETIME_S`] and is sanitized at emit the same way as the
    /// size scale (non-finite falls back to 1.0, finite values clamp to
    /// `[0.5, 1.5]`). 1.0 is the legacy neutral lifetime; [`VfxQueue::casing`]
    /// always sends 1.0.
    Casing {
        pos: Vec3,
        vel: Vec3,
        size_scale: f32,
        life_scale: f32,
    },
    /// One scorch decal aligned to the world surface hit at `pos` with
    /// outward `normal` (see [`decal_placement`]). Not density-scaled; the
    /// freshly placed mark plays the eased quadratic spawn pop
    /// ([`decal_spawn_pop_eased`]) from `1.25x` down to its resting size over
    /// [`DECAL_SPAWN_POP_S`].
    /// `size_scale` is the per-weapon scorch size multiplier (see
    /// [`decal_weapon_scale`]): it multiplies the jittered [`decal_size`]
    /// base edge length and is sanitized at emit (non-finite falls back to
    /// 1.0, finite values clamp to `[0.5, 1.5]`). 1.0 is the legacy neutral
    /// decal; [`VfxQueue::impact_decal`] always sends 1.0. `life_scale` is the
    /// per-weapon scorch lifetime multiplier (see [`decal_life_scale`]): it
    /// stretches both the full-size hold and the eased fade-out windows
    /// together and is sanitized at placement (non-finite falls back to 1.0,
    /// finite values clamp to `[0.5, 1.5]`). 1.0 is the legacy neutral lifetime;
    /// [`VfxQueue::impact_decal`] always sends 1.0.
    ImpactDecal {
        pos: Vec3,
        normal: Vec3,
        size_scale: f32,
        life_scale: f32,
    },
    /// One warm rising muzzle-smoke wisp spawned at `pos` (one per local
    /// shot, independent of `vfx_density`). `size_scale` is the per-weapon
    /// initial size multiplier (see [`muzzle_smoke_scale`]); it is clamped
    /// to `[0.5, 1.5]` at emit and non-finite values fall back to 1.0. It
    /// also scales the plume's sampled rise and lateral drift velocity via
    /// [`muzzle_smoke_plume_velocity`] (sanitised the same way), and the
    /// wisp's sampled tumble spin scales per weapon through
    /// [`muzzle_smoke_spin_scaled`] with the same sanitised size scale too.
    /// `life_scale` is the per-weapon lifetime multiplier (see
    /// [`muzzle_smoke_life_scale`]) that multiplies [`MUZZLE_SMOKE_LIFE_S`];
    /// it is sanitized the same way at emit (non-finite falls back to 1.0,
    /// finite values clamp to `[0.5, 1.5]`).
    /// The legacy [`VfxQueue::muzzle_smoke`] API always sends 1.0 for both.
    MuzzleSmoke {
        pos: Vec3,
        size_scale: f32,
        life_scale: f32,
    },
}

impl VfxQueue {
    /// Queue a pooled impact burst at `pos` with the legacy neutral
    /// `size_scale` of 1.0 (still density-scaled chips/dust). Prefer
    /// [`VfxQueue::impact_burst_for`] when the shooter's weapon id is known
    /// so heavy guns throw bigger, faster and more chips and the SMG a
    /// smaller, softer, thinner burst.
    pub fn impact_burst(&mut self, pos: Vec3, on_player: bool) {
        self.last_impact = Some(pos);
        self.events.push(VfxEvent::ImpactBurst {
            pos,
            on_player,
            size_scale: 1.0,
        });
    }
    /// Queue an impact burst at `pos` for `weapon_id`, carrying its
    /// [`impact_burst_scale`] in the event (still density-scaled chips/dust;
    /// the scale affects chip size, speed and, via [`impact_chip_count_for`],
    /// chip count, while the dust puff's size follows the same scale at half
    /// strength via [`impact_dust_scale`] and its launch speed follows that
    /// same damped scale via [`impact_dust_speed`] (base
    /// [`IMPACT_DUST_BASE_SPEED`] 0.8 m/s), keeping its count unchanged).
    pub fn impact_burst_for(&mut self, pos: Vec3, on_player: bool, weapon_id: &str) {
        self.last_impact = Some(pos);
        self.events.push(VfxEvent::ImpactBurst {
            pos,
            on_player,
            size_scale: impact_burst_scale(weapon_id),
        });
    }
    /// Queue a hit-confirm pop at the last local impact with the legacy
    /// neutral `size_scale`, `life_scale` and `spin_scale` of 1.0. Prefer
    /// [`VfxQueue::hit_pop_for`] when the shooter's weapon id is known so
    /// heavy guns pop a larger diamond with faster, larger and more sparks,
    /// linger a little longer and tumble slower and weightier, while the SMG
    /// pops smaller, softer, sparser, snappier and spins faster.
    #[allow(dead_code)] // legacy neutral-scale API kept for compatibility and tests
    pub fn hit_pop(&mut self, killed: bool) {
        let pos = self.last_impact.unwrap_or(Vec3::ZERO);
        self.events.push(VfxEvent::HitPop {
            pos,
            killed,
            size_scale: 1.0,
            life_scale: 1.0,
            spin_scale: 1.0,
        });
    }
    /// Queue a hit-confirm pop at the last local impact for `weapon_id`,
    /// carrying its [`hit_pop_weapon_scale`], [`hit_pop_life_weapon_scale`]
    /// and [`hit_pop_spin_weapon_scale`] in the event. The size scale drives
    /// the pop diamond size, spark burst speed, spark size and, via
    /// [`hit_pop_spark_count_for`], spark count (still density-scaled at
    /// emit); the lifetime scale scales the pop's base lifetime so heavy
    /// weapons linger and the SMG stays snappy; the spin scale multiplies
    /// both tumble-spin axes so heavy weapons' pop diamonds turn slower and
    /// weightier while the SMG's spins faster.
    pub fn hit_pop_for(&mut self, killed: bool, weapon_id: &str) {
        let pos = self.last_impact.unwrap_or(Vec3::ZERO);
        self.events.push(VfxEvent::HitPop {
            pos,
            killed,
            size_scale: hit_pop_weapon_scale(weapon_id),
            life_scale: hit_pop_life_weapon_scale(weapon_id),
            spin_scale: hit_pop_spin_weapon_scale(weapon_id),
        });
    }
    pub fn death_puff(&mut self, pos: Vec3) {
        self.events.push(VfxEvent::DeathPuff { pos });
    }
    /// Small ground-contact puff with the legacy neutral cube size
    /// (`size_scale` 1.0). `count` is a base count; `emit_event` scales it
    /// by `vfx_density` like every other burst. Walk strides, slide dust,
    /// grapple/death dust and landing dust without a size scale stay on this
    /// neutral API; sprint strides use [`VfxQueue::dust_puff_scaled`] with
    /// [`footstep_dust_scale`].
    pub fn dust_puff(&mut self, pos: Vec3, count: u32) {
        self.events.push(VfxEvent::DustPuff {
            pos,
            count,
            size_scale: 1.0,
        });
    }
    /// Small ground-contact puff with an explicit cube `size_scale`, used
    /// for fall-speed-scaled landing puffs (see [`landing_dust_scale_eased`],
    /// the eased smoothstep runtime helper; legacy linear
    /// [`landing_dust_scale`] stays for compatibility and tests) and sprint
    /// stride puffs (see [`footstep_dust_scale`]).
    /// The scale is stored raw here and sanitized at emit time by
    /// `emit_burst` via [`sanitize_impact_scale`] (non-finite falls back to
    /// 1.0, finite values clamp to `[0.5, 1.5]`).
    pub fn dust_puff_scaled(&mut self, pos: Vec3, count: u32, size_scale: f32) {
        self.events.push(VfxEvent::DustPuff {
            pos,
            count,
            size_scale,
        });
    }
    pub fn grapple_spark(&mut self, pos: Vec3) {
        self.events.push(VfxEvent::GrappleSpark { pos });
    }
    /// Queue one ejected brass casing at `pos` with world-space velocity
    /// `vel` using the legacy neutral `size_scale` of 1.0 and `life_scale` of
    /// 1.0 (one per trigger pull, independent of `vfx_density`). Prefer
    /// [`VfxQueue::casing_for`] when the shooter's weapon id is known so
    /// heavy guns eject bigger brass that lingers a little longer and the
    /// SMG smaller brass that clears faster.
    #[allow(dead_code)] // legacy neutral-scale API kept for compatibility and tests
    pub fn casing(&mut self, pos: Vec3, vel: Vec3) {
        self.events.push(VfxEvent::Casing {
            pos,
            vel,
            size_scale: 1.0,
            life_scale: 1.0,
        });
    }
    /// Queue one ejected brass casing at `pos` with world-space velocity
    /// `vel` (one per trigger pull, independent of `vfx_density`) for
    /// `weapon_id`, carrying its [`casing_size_scale`] (which drives mesh
    /// size and tumble spin) and its [`casing_life_scale`] (lifetime) in the
    /// event.
    pub fn casing_for(&mut self, pos: Vec3, vel: Vec3, weapon_id: &str) {
        self.events.push(VfxEvent::Casing {
            pos,
            vel,
            size_scale: casing_size_scale(weapon_id),
            life_scale: casing_life_scale(weapon_id),
        });
    }
    /// Queue one scorch decal at a world-surface hit `pos` with outward
    /// surface `normal` using the legacy neutral `size_scale` and
    /// `life_scale` of 1.0 (one per world hit, independent of `vfx_density`).
    /// Prefer [`VfxQueue::impact_decal_for`] when the shooter's weapon id is
    /// known so heavy guns leave bigger scorch marks that linger a little
    /// longer and the SMG smaller, quicker-clearing ones.
    pub fn impact_decal(&mut self, pos: Vec3, normal: Vec3) {
        self.events.push(VfxEvent::ImpactDecal {
            pos,
            normal,
            size_scale: 1.0,
            life_scale: 1.0,
        });
    }
    /// Queue one scorch decal at a world-surface hit `pos` with outward
    /// surface `normal` for `weapon_id`, carrying its [`decal_weapon_scale`]
    /// (size) and [`decal_life_scale`] (hold+fade lifetime) in the event (one
    /// per world hit, independent of `vfx_density`).
    pub fn impact_decal_for(&mut self, pos: Vec3, normal: Vec3, weapon_id: &str) {
        self.events.push(VfxEvent::ImpactDecal {
            pos,
            normal,
            size_scale: decal_weapon_scale(weapon_id),
            life_scale: decal_life_scale(weapon_id),
        });
    }
    /// Queue one warm rising muzzle-smoke wisp at `pos` with the legacy
    /// neutral `size_scale` and `life_scale` of 1.0 (one per local shot,
    /// independent of `vfx_density`). Prefer [`VfxQueue::muzzle_smoke_for`]
    /// when the weapon id is known so heavy guns leave a bigger puff that
    /// lingers longer and the SMG a smaller, quicker-clearing one.
    #[allow(dead_code)] // legacy neutral-scale API kept for compatibility and tests
    pub fn muzzle_smoke(&mut self, pos: Vec3) {
        self.events.push(VfxEvent::MuzzleSmoke {
            pos,
            size_scale: 1.0,
            life_scale: 1.0,
        });
    }
    /// Queue one warm rising muzzle-smoke wisp at `pos` for `weapon_id`,
    /// carrying its [`muzzle_smoke_scale`] and [`muzzle_smoke_life_scale`] in
    /// the event (one per local shot, independent of `vfx_density`) so heavy
    /// guns leave a bigger puff that lingers longer and billows higher and
    /// wider (via [`muzzle_smoke_plume_velocity`]) and roll a little more
    /// (via [`muzzle_smoke_spin_scaled`]) while the SMG's smaller wisp
    /// clears quicker, rises more gently and rolls less.
    pub fn muzzle_smoke_for(&mut self, pos: Vec3, weapon_id: &str) {
        self.events.push(VfxEvent::MuzzleSmoke {
            pos,
            size_scale: muzzle_smoke_scale(weapon_id),
            life_scale: muzzle_smoke_life_scale(weapon_id),
        });
    }
}

#[derive(Resource)]
pub struct VfxState {
    pub rng: u32,
    pub dust_timer: f32,
    pub frame: u32,
    pub test_vfx: bool,
    pub density_override: Option<f32>,
    pub was_grapple_attached: bool,
    /// Weapon id the shared muzzle-flash materials are currently tinted
    /// for. Seeded to `"rifle"` because `setup_vfx_pool` builds the
    /// materials from `muzzle_flash_colors("rifle")`.
    pub applied_muzzle_weapon: Option<String>,
}

impl Default for VfxState {
    fn default() -> Self {
        Self {
            rng: 0x9e37_79b9,
            dust_timer: 0.0,
            frame: 0,
            test_vfx: std::env::var("BR_TEST_VFX").is_ok(),
            density_override: std::env::var("BR_VFX_DENSITY")
                .ok()
                .and_then(|v| v.parse::<f32>().ok()),
            was_grapple_attached: false,
            applied_muzzle_weapon: Some("rifle".to_string()),
        }
    }
}

/// Base + emissive color triples (sRGB, HDR-ish emissive above 1.0 where it
/// matters) for the two shared muzzle-flash materials.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MuzzleFlashColors {
    /// Outer crossed-quad base color.
    pub outer_base: [f32; 3],
    /// Outer crossed-quad emissive.
    pub outer_emissive: [f32; 3],
    /// Hot-core base color (whiter than the outer flash).
    pub core_base: [f32; 3],
    /// Hot-core emissive (hotter than the outer flash).
    pub core_emissive: [f32; 3],
}

/// Muzzle-flash color table keyed by weapon id, derived from the same
/// [`crate::game::tracer_tint`] row the tracer uses so flash and tracer
/// match per weapon.
///
/// - `outer_base = tint.base`, `outer_emissive = tint.emissive`
/// - `core_base = lerp(tint.base, [1, 1, 1], 0.5)` per channel (whiter/hotter
///   center)
/// - `core_emissive = tint.emissive * 1.25` per channel (extra heat)
///
/// Unknown ids fall back to the rifle row, exactly like `tracer_tint`.
pub fn muzzle_flash_colors(weapon_id: &str) -> MuzzleFlashColors {
    let tint = tracer_tint(weapon_id);
    let mid = |c: f32| c + (1.0 - c) * 0.5;
    let hot = |c: f32| c * 1.25;
    MuzzleFlashColors {
        outer_base: tint.base,
        outer_emissive: tint.emissive,
        core_base: [mid(tint.base[0]), mid(tint.base[1]), mid(tint.base[2])],
        core_emissive: [
            hot(tint.emissive[0]),
            hot(tint.emissive[1]),
            hot(tint.emissive[2]),
        ],
    }
}

/// Base muzzle-flash quad scale at `t = 0` (flash just fired), before the
/// per-weapon [`muzzle_flash_scale`] multiplier.
pub const MUZZLE_FLASH_BASE_SCALE: f32 = 0.13;

/// Extra muzzle-flash quad scale added across the per-weapon flash lifetime
/// (`game::muzzle_flash_life_s`): the runtime eased curve
/// [`muzzle_flash_size_eased`] adds `GROW * t^2`, so the full span at `t = 1`
/// is still `BASE + GROW = 0.22` before the per-weapon multiplier while
/// mid-flash sizes stay below the legacy linear curve.
pub const MUZZLE_FLASH_GROW_SCALE: f32 = 0.09;

/// Fractional amplitude of the muzzle-flash flicker: the flash quads' size
/// is multiplied by the runtime eased `muzzle_flash_flicker_eased(t)` (the
/// legacy raw `muzzle_flash_flicker(t)` stays unchanged for compatibility and
/// tests) swinging between `1.0 - AMP` (0.92x) and `1.0 + AMP` (1.08x), so
/// each shot's flash crackles and shimmers while it burns instead of growing
/// at a perfectly smooth rate.
pub const MUZZLE_FLASH_FLICKER_AMP: f32 = 0.08;

/// Angular rate (radians per second) of the muzzle-flash flicker: a fast
/// ~7.5-cycle-per-second shimmer at 47 rad/s, shared by the runtime eased
/// `muzzle_flash_flicker_eased` helper and the legacy raw helper.
pub const MUZZLE_FLASH_FLICKER_RAD_PER_S: f32 = 47.0;

/// Per-weapon muzzle-flash size multiplier, keyed by weapon id: sniper 1.45,
/// shotgun 1.3, lmg 1.15, smg 0.75, rifle 1.0 (also fallback for unknown or
/// empty ids). Always finite and in [0.5, 1.5].
pub fn muzzle_flash_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.45,
        "shotgun" => 1.3,
        "lmg" => 1.15,
        "smg" => 0.75,
        _ => 1.0,
    }
}

/// Per-weapon initial smoke-wisp size multiplier for the pooled muzzle
/// smoke: sniper 1.35, shotgun 1.3, lmg 1.15, smg 0.8, rifle 1.0 and
/// fallback for unknown/empty ids. Always finite and in [0.5, 1.5].
pub fn muzzle_smoke_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.35,
        "shotgun" => 1.3,
        "lmg" => 1.15,
        "smg" => 0.8,
        _ => 1.0,
    }
}

/// Per-weapon lifespan scale for the muzzle-smoke wisp: sniper 1.25,
/// lmg 1.15, shotgun 1.1, smg 0.85, rifle and unknown/empty ids 1.0.
/// Heavy guns' smoke lingers a little longer while the SMG's clears
/// faster. Always finite and positive, bounded in [0.8, 1.3].
pub fn muzzle_smoke_life_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon impact burst intensity multiplier for the pooled chip
/// burst: sniper 1.4, shotgun 1.3, lmg 1.15, smg 0.8, rifle 1.0 and
/// fallback for unknown/empty ids. Always finite and in [0.5, 1.5].
pub fn impact_burst_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.4,
        "shotgun" => 1.3,
        "lmg" => 1.15,
        "smg" => 0.8,
        _ => 1.0,
    }
}

/// Per-weapon hit-pop size/speed multiplier for the pooled hit-confirm pop
/// and its spark burst: sniper 1.35, shotgun 1.25, lmg 1.15, smg 0.85,
/// rifle 1.0 and fallback for unknown/empty ids. Always finite and in
/// [0.5, 1.5]. Rifle is the 1.0 baseline; heavier guns pop a larger diamond
/// with faster, larger sparks and the SMG pops smaller and softer.
pub fn hit_pop_weapon_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.35,
        "shotgun" => 1.25,
        "lmg" => 1.15,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon lifespan scale for a hit-confirm pop: sniper 1.25, lmg 1.15,
/// shotgun 1.1, smg 0.85, rifle and unknown/empty ids 1.0. Heavy weapons
/// linger a little longer while the SMG stays snappy. Always finite and
/// positive, bounded in [0.8, 1.3].
pub fn hit_pop_life_weapon_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon scorch decal size multiplier: sniper 1.35, shotgun 1.3,
/// lmg 1.15, smg 0.85, rifle 1.0 and fallback for unknown/empty ids.
/// Multiplies the jittered [`decal_size`] base edge length of a pooled scorch
/// decal (`place_decal` sanitizes it through [`sanitize_impact_scale`]).
/// Always finite and in [0.5, 1.5]. The one-decal-per-hit count is unchanged;
/// the decal's hold and fade lifetime scale per weapon via [`decal_life_scale`].
pub fn decal_weapon_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.35,
        "shotgun" => 1.3,
        "lmg" => 1.15,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon lifespan scale for a scorch decal: sniper 1.25, lmg 1.15,
/// shotgun 1.1, smg 0.85, rifle and unknown/empty ids 1.0. Heavy weapons'
/// scorch marks linger a little longer while the SMG's clear faster. Both
/// the hold and fade windows scale with this multiplier. Always finite and
/// positive, bounded in [0.8, 1.3].
pub fn decal_life_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Sanitize an impact burst `size_scale` before it drives chip size and
/// speed: non-finite values fall back to 1.0 and finite values clamp to
/// `[0.5, 1.5]`. Always returns a finite value in `[0.5, 1.5]`.
pub fn sanitize_impact_scale(size_scale: f32) -> f32 {
    if size_scale.is_finite() {
        size_scale.clamp(0.5, 1.5)
    } else {
        1.0
    }
}

/// Legacy linear muzzle-flash quad base size at normalized lifetime `t01`
/// (0 = fire, 1 = end of the per-weapon muzzle-flash window,
/// `game::muzzle_flash_life_s`) for `weapon_id`. Kept unchanged for
/// compatibility and tests; the runtime uses [`muzzle_flash_size_eased`].
/// Non-finite `t01` yields 0.0; finite values clamp to `[0, 1]` and return
/// `(MUZZLE_FLASH_BASE_SCALE + MUZZLE_FLASH_GROW_SCALE * t) * muzzle_flash_scale(weapon_id)`.
/// Always finite and positive for finite `t01`, bounded by 0.0975 (SMG at
/// `t = 0`) to 0.319 (sniper at `t = 1`).
#[allow(dead_code)] // legacy linear muzzle-flash size curve kept for compatibility and tests; runtime uses muzzle_flash_size_eased
pub fn muzzle_flash_size(t01: f32, weapon_id: &str) -> f32 {
    if !t01.is_finite() {
        return 0.0;
    }
    let t = t01.clamp(0.0, 1.0);
    (MUZZLE_FLASH_BASE_SCALE + MUZZLE_FLASH_GROW_SCALE * t) * muzzle_flash_scale(weapon_id)
}

/// Runtime eased muzzle-flash quad base size at normalized lifetime `t01`
/// (0 = fire, 1 = end of the per-weapon muzzle-flash window,
/// `game::muzzle_flash_life_s`) for `weapon_id`. Non-finite `t01` yields 0.0;
/// finite values clamp to `[0, 1]` and return
/// `(MUZZLE_FLASH_BASE_SCALE + MUZZLE_FLASH_GROW_SCALE * t * t) * muzzle_flash_scale(weapon_id)`.
/// Matches the legacy linear [`muzzle_flash_size`] at both endpoints
/// (`t = 0` floor 0.13, `t = 1` peak 0.22 before the per-weapon scale) and
/// sits strictly below it in between, decaying faster right after the shot
/// and reaching zero slope at expiry. Always finite and positive for finite
/// `t01`, non-decreasing in `t`, bounded by 0.0975 (SMG at `t = 0`) to 0.319
/// (sniper at `t = 1`), deterministic and pure.
pub fn muzzle_flash_size_eased(t01: f32, weapon_id: &str) -> f32 {
    if !t01.is_finite() {
        return 0.0;
    }
    let t = t01.clamp(0.0, 1.0);
    (MUZZLE_FLASH_BASE_SCALE + MUZZLE_FLASH_GROW_SCALE * t * t) * muzzle_flash_scale(weapon_id)
}

/// Legacy raw muzzle-flash flicker multiplier at time `t` seconds: non-finite
/// `t` returns 1.0 (no flicker); otherwise `1.0 + MUZZLE_FLASH_FLICKER_AMP *
/// sin(t * MUZZLE_FLASH_FLICKER_RAD_PER_S)`. Bounded
/// `[1.0 - MUZZLE_FLASH_FLICKER_AMP, 1.0 + MUZZLE_FLASH_FLICKER_AMP]`
/// (0.92..=1.08), positive, periodic with period
/// `TAU / MUZZLE_FLASH_FLICKER_RAD_PER_S`, finite and deterministic. Pure.
/// Kept unchanged for compatibility and tests; the runtime visual system uses
/// the smoothstep-eased [`muzzle_flash_flicker_eased`] instead.
#[allow(dead_code)] // legacy raw flicker helper kept for compatibility and tests; runtime uses muzzle_flash_flicker_eased
pub fn muzzle_flash_flicker(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + MUZZLE_FLASH_FLICKER_AMP * (t * MUZZLE_FLASH_FLICKER_RAD_PER_S).sin()
}

/// Runtime eased muzzle-flash flicker multiplier at time `t` seconds.
/// Non-finite `t` returns 1.0 (no flicker); otherwise the sine wave is mapped
/// to `w = 0.5 + 0.5 * sin(t * MUZZLE_FLASH_FLICKER_RAD_PER_S)` clamped to
/// `[0, 1]`, eased with the cubic smoothstep `e = w * w * (3 - 2w)`, and
/// returned as `1.0 + MUZZLE_FLASH_FLICKER_AMP * (2e - 1)`. This has zero
/// slope at the crest and trough and a faster shoulder through the crossings,
/// while matching the legacy raw [`muzzle_flash_flicker`] at the crest, trough
/// and crossings (`t = 0` maps to 1.0). Bounded
/// `[1.0 - MUZZLE_FLASH_FLICKER_AMP, 1.0 + MUZZLE_FLASH_FLICKER_AMP]`
/// (0.92..=1.08), positive, periodic with period
/// `TAU / MUZZLE_FLASH_FLICKER_RAD_PER_S`, finite and deterministic. Pure.
pub fn muzzle_flash_flicker_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let w = (0.5 + 0.5 * (t * MUZZLE_FLASH_FLICKER_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    1.0 + MUZZLE_FLASH_FLICKER_AMP * (2.0 * e - 1.0)
}

impl VfxState {
    fn rand(&mut self) -> f32 {
        // xorshift32, [0,1). No alloc, deterministic per run.
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x as f32) / u32::MAX as f32
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.rand()
    }
    fn dir_sphere(&mut self) -> Vec3 {
        let z = self.range(-1.0, 1.0);
        let t = self.range(0.0, std::f32::consts::TAU);
        let r = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(r * t.cos(), z, r * t.sin())
    }
}

pub fn install(app: &mut App) {
    app.insert_resource(VfxPool::default())
        .insert_resource(VfxQueue::default())
        .insert_resource(VfxState::default())
        .add_systems(Startup, setup_vfx_pool)
        .add_systems(Update, update_vfx);
}

/// Effective density in [0,1]: env override (`BR_VFX_DENSITY`, for
/// screenshots/benches) wins, else the user's explicit Settings
/// "Effects density" choice (`user_override`, auto = None), else the
/// active quality preset table (render.rs `QualitySettings`), else 1.0
/// pre-install. Non-finite overrides are ignored at every layer.
fn density(
    settings: Option<&QualitySettings>,
    state: &VfxState,
    user_override: Option<f32>,
) -> f32 {
    if let Some(d) = state.density_override.filter(|d| d.is_finite()) {
        return d.clamp(0.0, 1.0);
    }
    if let Some(d) = user_override.filter(|d| d.is_finite()) {
        return d.clamp(0.0, 1.0);
    }
    settings
        .map(|s| s.table().vfx_density.clamp(0.0, 1.0))
        .unwrap_or(1.0)
}

fn scaled_count(base: u32, density: f32) -> u32 {
    // Floor of 1 keeps effects readable at the 50% Low preset.
    ((base as f32 * density).round() as u32).max(1)
}

/// Vertical speed (m/s, negative = falling) at which a landing starts to
/// raise dust. Walk-off step-downs land around 2 m/s (the audio `LandSoft`
/// threshold) and puffs on every stair would read as noise; -4 m/s sits
/// between the soft and hard landing sounds, so only real falls show. Shared
/// by [`landing_dust_count`], the legacy linear [`landing_dust_scale`] and
/// the runtime eased [`landing_dust_scale_eased`].
pub const LANDING_DUST_MIN_VY: f32 = -4.0;
/// Normal jump landings should stay subtle; hard falls top out at 10.
pub const LANDING_DUST_MIN_COUNT: u32 = 5;
pub const LANDING_DUST_MAX_COUNT: u32 = 10;

/// Fall speed (m/s) at which landing dust reaches its maximum cube size
/// ([`LANDING_DUST_MAX_SCALE`]). Faster impacts keep the max size; they do
/// not grow the cubes without bound. Both the legacy linear
/// [`landing_dust_scale`] and the runtime eased [`landing_dust_scale_eased`]
/// saturate here, with zero slope at this threshold on the eased curve.
pub const LANDING_DUST_FULL_SPEED_MPS: f32 = 12.0;
/// Cube size multiplier for landing dust right at [`LANDING_DUST_MIN_VY`]:
/// slightly smaller than the neutral 1.0 footstep/stride puff so soft
/// landings stay subtle. Start of both the legacy linear
/// [`landing_dust_scale`] and the runtime eased [`landing_dust_scale_eased`]
/// ramps (zero slope at the threshold on the eased curve).
pub const LANDING_DUST_MIN_SCALE: f32 = 0.85;
/// Cube size multiplier for landing dust at or above
/// [`LANDING_DUST_FULL_SPEED_MPS`]. Stays below 1.5 so
/// [`sanitize_impact_scale`] preserves the full range untouched. End of both
/// the legacy linear [`landing_dust_scale`] and the runtime eased
/// [`landing_dust_scale_eased`] ramps.
pub const LANDING_DUST_MAX_SCALE: f32 = 1.45;

/// Base dust count for a landing from `prev_vy` (the previous tick/frame's
/// vertical velocity, negative while falling). One cube per m/s of impact:
/// a typical jump landing (~5 m/s) gives 5, a long fall saturates at 10.
/// Rounded and clamped so harder falls never emit fewer cubes and dust
/// never turns into impact chips. Returns 0 when gentler than
/// [`LANDING_DUST_MIN_VY`] and for non-finite input.
pub fn landing_dust_count(prev_vy: f32) -> u32 {
    if !prev_vy.is_finite() || prev_vy > LANDING_DUST_MIN_VY {
        return 0;
    }
    ((-prev_vy).round() as u32).clamp(LANDING_DUST_MIN_COUNT, LANDING_DUST_MAX_COUNT)
}

/// Legacy linear cube size multiplier for landing dust from `prev_vy` (same
/// fall-speed semantics as [`landing_dust_count`]), kept unchanged for
/// compatibility and tests; the runtime uses [`landing_dust_scale_eased`].
/// Harder falls kick up visibly bigger cubes: linear from
/// [`LANDING_DUST_MIN_SCALE`] (0.85) at [`LANDING_DUST_MIN_VY`] (-4 m/s) up
/// to [`LANDING_DUST_MAX_SCALE`] (1.45) at [`LANDING_DUST_FULL_SPEED_MPS`]
/// (12 m/s), then saturating. Returns the neutral 1.0 when gentler than
/// [`LANDING_DUST_MIN_VY`] or for non-finite input, mirroring
/// [`landing_dust_count`]'s gating so no landing dust is scaled when none is
/// emitted. Always finite and within
/// `[LANDING_DUST_MIN_SCALE, LANDING_DUST_MAX_SCALE]` for real landings.
#[allow(dead_code)] // legacy linear landing-dust size curve kept for compatibility and tests; runtime uses landing_dust_scale_eased
pub fn landing_dust_scale(prev_vy: f32) -> f32 {
    if !prev_vy.is_finite() || prev_vy > LANDING_DUST_MIN_VY {
        return 1.0;
    }
    let speed = (-prev_vy).min(LANDING_DUST_FULL_SPEED_MPS);
    let lo = -LANDING_DUST_MIN_VY;
    let t = ((speed - lo) / (LANDING_DUST_FULL_SPEED_MPS - lo)).clamp(0.0, 1.0);
    LANDING_DUST_MIN_SCALE + (LANDING_DUST_MAX_SCALE - LANDING_DUST_MIN_SCALE) * t
}

/// Eased cube size multiplier for landing dust from `prev_vy`: the runtime
/// landing-dust size curve.
///
/// Same guards, thresholds and endpoints as the legacy linear
/// [`landing_dust_scale`] (non-finite input and speeds gentler than
/// [`LANDING_DUST_MIN_VY`] give the neutral 1.0, mirroring
/// [`landing_dust_count`]'s zero-dust gating; `prev_vy` at or below
/// [`LANDING_DUST_MIN_VY`] ramps from [`LANDING_DUST_MIN_SCALE`] 0.85 up to
/// [`LANDING_DUST_MAX_SCALE`] 1.45 at [`LANDING_DUST_FULL_SPEED_MPS`] and
/// saturates beyond), but the normalized ramp `t` is eased with the cubic
/// smoothstep `s = t * t * (3.0 - 2.0 * t)` instead of staying linear.
/// Endpoints and midpoint are preserved (0.85 at -4 m/s, 1.15 at -8 m/s,
/// 1.45 at -12 m/s and beyond), gentle landings stay near the small size
/// (0.87578125 vs the legacy 0.925 at -5 m/s; 0.94375 vs 1.0 at -6 m/s) and
/// hard falls bloom to the full size late (1.35625 vs 1.3 at -10 m/s); both
/// thresholds have zero slope, and the curve is non-decreasing as the fall
/// gets harder. Always finite, bounded
/// `[LANDING_DUST_MIN_SCALE, LANDING_DUST_MAX_SCALE]` for real landings,
/// deterministic. Pure.
pub fn landing_dust_scale_eased(prev_vy: f32) -> f32 {
    if !prev_vy.is_finite() || prev_vy > LANDING_DUST_MIN_VY {
        return 1.0;
    }
    let speed = (-prev_vy).min(LANDING_DUST_FULL_SPEED_MPS);
    let lo = -LANDING_DUST_MIN_VY;
    let t = ((speed - lo) / (LANDING_DUST_FULL_SPEED_MPS - lo)).clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    LANDING_DUST_MIN_SCALE + (LANDING_DUST_MAX_SCALE - LANDING_DUST_MIN_SCALE) * s
}

/// Base dust count for one remote footstep. Two cubes read the contact
/// without leaving a trail; a sprint step kicks up double.
pub fn footstep_dust_count(sprint: bool) -> u32 {
    if sprint { 4 } else { 2 }
}

/// Size multiplier applied to sprint stride dust puffs (walk strides use
/// the neutral 1.0): sprinting kicks up visibly larger cubes as well as
/// twice as many ([`footstep_dust_count`]). Within the `[0.5, 1.5]` range
/// preserved by [`sanitize_impact_scale`].
pub const FOOTSTEP_SPRINT_DUST_SCALE: f32 = 1.2;

/// Landing-consistent size scale for a footstep dust puff: `sprint` gives
/// [`FOOTSTEP_SPRINT_DUST_SCALE`] (1.2), walking gives the neutral 1.0.
/// Finite and deterministic. Pure.
pub fn footstep_dust_scale(sprint: bool) -> f32 {
    if sprint {
        FOOTSTEP_SPRINT_DUST_SCALE
    } else {
        1.0
    }
}

/// Duration (seconds) of a non-lethal hit-pop flash.
pub const HIT_POP_LIFE_S: f32 = 0.16;
/// Duration (seconds) of a killing-blow hit-pop flash: half again as long
/// as a normal hit so the final marker lingers and reads clearly.
pub const KILL_POP_LIFE_S: f32 = 0.24;

/// Sanitize a hit-pop lifetime scale before it drives `age / life`: non-finite
/// values fall back to 1.0 and finite values clamp to `[0.5, 1.5]`. Always
/// returns a finite value in `[0.5, 1.5]`.
pub fn sanitize_hit_pop_life_scale(life_scale: f32) -> f32 {
    if life_scale.is_finite() {
        life_scale.clamp(0.5, 1.5)
    } else {
        1.0
    }
}

/// Lifetime (seconds) for a hit pop, based on whether the hit killed.
pub fn hit_pop_life(killed: bool) -> f32 {
    if killed {
        KILL_POP_LIFE_S
    } else {
        HIT_POP_LIFE_S
    }
}

/// Total hit-pop lifetime in seconds for a `killed` outcome with a weapon's
/// [`hit_pop_life_weapon_scale`]: [`hit_pop_life`]`(killed) *
/// hit_pop_life_weapon_scale(weapon_id)`. Always finite and positive.
#[allow(dead_code)] // convenience helper for callers/tests; runtime uses the stored per-slot scale
pub fn hit_pop_life_for(killed: bool, weapon_id: &str) -> f32 {
    hit_pop_life(killed) * hit_pop_life_weapon_scale(weapon_id)
}

/// Per-weapon tumble-spin rate scale for a hit-confirm pop: sniper 0.75,
/// lmg 0.85, shotgun 0.9, smg 1.25, rifle and unknown/empty ids 1.0. Heavy
/// weapons' pop diamonds turn slower and weightier while the SMG's spins
/// faster. Always finite and positive, bounded in [0.7, 1.3].
pub fn hit_pop_spin_weapon_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.75,
        "lmg" => 0.85,
        "shotgun" => 0.9,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Peak-scale multiplier for a hit pop before the expansion/fade curve is
/// applied. Killing blows pop noticeably larger (1.0 vs 0.55).
pub fn hit_pop_base_scale(killed: bool) -> f32 {
    if killed { 1.0 } else { 0.55 }
}

/// Tumble rates `(yaw, pitch)` in rad/s multipliers (scaled by normalized
/// pop age `t`) for a hit pop. Killing blows spin faster than normal hits.
pub fn hit_pop_spin_rates(killed: bool) -> (f32, f32) {
    if killed { (2.2, 3.4) } else { (1.2, 2.0) }
}

/// Hit-pop tumble spin rates `(yaw, pitch)` in rad/s for a `killed` outcome
/// with a weapon's [`hit_pop_spin_weapon_scale`]: [`hit_pop_spin_rates`]
/// `(killed)` with both axes multiplied by the weapon's spin scale. Always
/// finite and positive.
#[allow(dead_code)] // convenience helper for callers/tests; runtime uses the stored per-slot spin scale
pub fn hit_pop_spin_rates_for(killed: bool, weapon_id: &str) -> (f32, f32) {
    let (yaw, pitch) = hit_pop_spin_rates(killed);
    let scale = hit_pop_spin_weapon_scale(weapon_id);
    (yaw * scale, pitch * scale)
}

/// Legacy linear scale of a hit pop at normalized age `t` in `0..=1`
/// (clamped; non-finite `t` is treated as `0.0`). The curve expands quickly
/// then shrinks out: `base * (0.3 + 1.1 * t) * max(1.0 - t * t, 0.05)`, where
/// `base` comes from [`hit_pop_base_scale`]. Kept for compatibility and
/// tests; the runtime uses [`hit_pop_scale_eased`].
#[allow(dead_code)] // legacy linear hit-pop scale curve kept for compatibility and tests; runtime uses hit_pop_scale_eased
pub fn hit_pop_scale(killed: bool, t: f32) -> f32 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    hit_pop_base_scale(killed) * (0.3 + 1.1 * t) * (1.0 - t * t).max(0.05)
}

/// Eased scale of a hit pop at normalized age `t` in `0..=1` (clamped;
/// non-finite `t` is treated as `0.0`). The normalized age is first warped
/// through the cubic smoothstep `s = t * t * (3.0 - 2.0 * t)`, then fed to
/// the same expand-and-shrink envelope as [`hit_pop_scale`]:
/// `base * (0.3 + 1.1 * s) * max(1.0 - s * s, 0.05)`, where `base` comes
/// from [`hit_pop_base_scale`]. Because `s(t)` has zero slope at both ends,
/// the diamond grows in gently from `base * 0.3` with no velocity jump at
/// placement, peaks near mid-life (`base * 0.6375` at `t = 0.5`), and settles
/// sooner into the `0.05` floor near expiry (`base * 0.07` at `t = 1.0`, the
/// floor already holding by `t = 0.96`). Endpoints, midpoint and kill boost
/// match the legacy curve; interior samples at `t = 0.25` (`base * 0.460355`)
/// and `t = 0.75` (`base * 0.353806`) sit below the legacy curve. Always
/// finite and positive.
pub fn hit_pop_scale_eased(killed: bool, t: f32) -> f32 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let s = t * t * (3.0 - 2.0 * t);
    hit_pop_base_scale(killed) * (0.3 + 1.1 * s) * (1.0 - s * s).max(0.05)
}

/// Base spark count for a hit pop before density scaling. Killing blows
/// throw a denser burst than normal hits.
pub fn hit_pop_spark_base(killed: bool) -> u32 {
    if killed { 12 } else { 5 }
}

/// Per-weapon hit-pop spark count before `vfx_density` scaling:
/// [`hit_pop_spark_base`]`(killed)` multiplied by
/// [`sanitize_impact_scale`]`(size_scale)` (non-finite -> 1.0, clamped
/// [0.5, 1.5]), rounded to nearest and floored at 1. Scale 1.0 (rifle and
/// unknown/empty ids) returns the base count exactly; the result is
/// bounded 1..=18. Pure.
pub fn hit_pop_spark_count_for(killed: bool, size_scale: f32) -> u32 {
    let scale = sanitize_impact_scale(size_scale);
    let base = hit_pop_spark_base(killed);
    ((base as f32 * scale).round() as u32).max(1)
}

/// Per-weapon impact chip count before `vfx_density` scaling: base 12
/// chips for a player hit (`on_player`) or 8 for a world hit, multiplied
/// by [`sanitize_impact_scale`]`(size_scale)` (non-finite -> 1.0, clamped
/// [0.5, 1.5]), rounded to nearest and floored at 1. Scale 1.0 returns
/// 12/8 exactly; the result is bounded 1..=18. Pure.
pub fn impact_chip_count_for(on_player: bool, size_scale: f32) -> u32 {
    let scale = sanitize_impact_scale(size_scale);
    let base = if on_player { 12 } else { 8 };
    ((base as f32 * scale).round() as u32).max(1)
}

/// Fraction of the per-weapon impact size deviation applied to the
/// impact dust puff: chips use the full `impact_burst_scale`, dust uses
/// half the deviation so heavy hits kick up slightly bigger dust without
/// matching the chip exaggeration.
pub const IMPACT_DUST_SCALE_DAMP: f32 = 0.5;

/// Per-weapon size multiplier for the pooled impact dust puff:
/// `1.0 + (sanitize_impact_scale(size_scale) - 1.0) * IMPACT_DUST_SCALE_DAMP`.
/// Scale 1.0 (rifle/unknown/empty ids) returns exactly 1.0; non-finite
/// input falls back to 1.0 via `sanitize_impact_scale`; finite values are
/// bounded [0.75, 1.25] (sniper 1.4 -> 1.2, smg 0.8 -> 0.9). Always
/// finite and positive, deterministic. Pure.
pub fn impact_dust_scale(size_scale: f32) -> f32 {
    let scale = sanitize_impact_scale(size_scale);
    1.0 + (scale - 1.0) * IMPACT_DUST_SCALE_DAMP
}

/// Base launch speed (m/s) of the pooled impact dust puff at impact size
/// scale 1.0 (rifle/unknown ids), before the damped per-weapon
/// [`impact_dust_scale`] multiplier.
pub const IMPACT_DUST_BASE_SPEED: f32 = 0.8;

/// Per-weapon launch speed (m/s) for the pooled impact dust puff:
/// `IMPACT_DUST_BASE_SPEED * impact_dust_scale(size_scale)`. Scale 1.0
/// (rifle/unknown/empty ids) gives exactly 0.8; non-finite input falls
/// back to 0.8 via `sanitize_impact_scale`; finite values are bounded
/// [0.6, 1.0] (sniper 1.4 -> 0.96, shotgun 1.3 -> 0.92, lmg 1.15 -> 0.86,
/// smg 0.8 -> 0.72). Always finite and positive, deterministic. Pure.
pub fn impact_dust_speed(size_scale: f32) -> f32 {
    IMPACT_DUST_BASE_SPEED * impact_dust_scale(size_scale)
}

/// Spark burst speed (m/s) for a hit pop. Killing blows spray sparks faster.
pub fn hit_pop_spark_speed(killed: bool) -> f32 {
    if killed { 2.8 } else { 1.8 }
}

/// Lifetime of an ejected brass casing in seconds. Long enough to see it
/// tumble out of view, short enough that the shared particle pool recycles
/// it quickly under sustained fire.
pub const CASING_LIFETIME_S: f32 = 0.9;

/// Total casing lifetime in seconds for `weapon_id`: [`CASING_LIFETIME_S`] *
/// [`casing_life_scale`]`(weapon_id)`. Always finite and positive. Pure.
#[allow(dead_code)] // documents the per-weapon lifetime; the emit path uses the stored sanitized scale
pub fn casing_lifetime_for(weapon_id: &str) -> f32 {
    CASING_LIFETIME_S * casing_life_scale(weapon_id)
}

/// Lifetime of one muzzle-smoke wisp in seconds. Shorter than terrain dust
/// (0.45-0.9 s) so gun smoke reads as a quick warm puff that swells and
/// clears between shots instead of lingering like a dust cloud.
pub const MUZZLE_SMOKE_LIFE_S: f32 = 0.7;

/// Total muzzle-smoke wisp lifetime in seconds for `weapon_id`:
/// [`MUZZLE_SMOKE_LIFE_S`] * [`muzzle_smoke_life_scale`]`(weapon_id)`.
/// Always finite and positive. Pure.
#[allow(dead_code)] // documents the per-weapon lifetime; the emit path uses the stored sanitized scale
pub fn muzzle_smoke_life_s(weapon_id: &str) -> f32 {
    MUZZLE_SMOKE_LIFE_S * muzzle_smoke_life_scale(weapon_id)
}

/// Scale a sampled muzzle-smoke plume velocity by the per-weapon
/// `size_scale`: sanitised via [`sanitize_impact_scale`] (non-finite ->
/// 1.0, finite clamped `[0.5, 1.5]`), multiplying all three components
/// (upward rise plus lateral drift/depth) so heavy guns' bigger puffs
/// billow higher and wider while the SMG's tighter wisp rises more
/// gently; scale 1.0 (rifle/unknown ids) returns `vel` exactly. Any
/// non-finite velocity component yields `Vec3::ZERO` so the result is
/// always finite. Pure and deterministic.
pub fn muzzle_smoke_plume_velocity(vel: Vec3, size_scale: f32) -> Vec3 {
    if !vel.is_finite() {
        return Vec3::ZERO;
    }
    vel * sanitize_impact_scale(size_scale)
}

/// Scale a sampled muzzle-smoke tumble spin vector by the per-weapon
/// `size_scale`: sanitised via [`sanitize_impact_scale`] (non-finite ->
/// 1.0, finite clamped `[0.5, 1.5]`), multiplying all three euler
/// components so heavy guns' bigger puffs roll a little more while the
/// SMG's tighter wisp rolls less; scale 1.0 (rifle/unknown ids) returns
/// `spin` exactly. Any non-finite spin component yields `Vec3::ZERO` so
/// the result is always finite. Pure and deterministic.
pub fn muzzle_smoke_spin_scaled(spin: Vec3, size_scale: f32) -> Vec3 {
    if !spin.is_finite() {
        return Vec3::ZERO;
    }
    spin * sanitize_impact_scale(size_scale)
}

/// Initial upward speed (m/s) of a muzzle-smoke wisp, plus the magnitude of
/// its random lateral drift per axis.
const MUZZLE_SMOKE_RISE: f32 = 0.55;
const MUZZLE_SMOKE_DRIFT: f32 = 0.25;

/// Initial size multiplier over [`ParticleKind::MuzzleSmoke`]'s base size so
/// the wisp starts visibly bigger than a dust grain at the muzzle.
const MUZZLE_SMOKE_INITIAL_SIZE_SCALE: f32 = 1.4;

/// Deterministic-ish tumble rate (rad/s, YXZ euler) range for a wisp; drawn
/// from the shared VFX RNG so each shot's smoke rolls slightly differently.
const MUZZLE_SMOKE_SPIN: f32 = 2.5;

/// Base deterministic tumble rate (rad/s, YXZ euler) applied to a casing
/// with neutral size scale 1.0 so ejected shells visibly spin without
/// consuming RNG (the ejection velocity stays exactly what the caller
/// passed in). Per-weapon casings scale this componentwise through
/// [`casing_spin_scaled`].
const CASING_SPIN: Vec3 = Vec3::new(5.5, 3.0, 7.5);

/// Fraction of its total tumble angle an ejected casing sheds by the end of
/// its life: the cumulative tumble multiplier eases along the cubic
/// `t^2 * (2 - t)` curve from 1.0 at spawn to `1.0 - CASING_TUMBLE_DECAY`
/// (0.65) at the end of life via [`casing_tumble_angle_scale_eased`], so brass
/// holds its spin early with zero rate slope at spawn and expiry and settles
/// into a slower roll before recycling (smoothstep instantaneous rate 1.0x
/// through 0.65x at mid-life to 0.3x; the legacy linear
/// [`casing_tumble_angle_scale`] stays for compatibility and tests).
pub const CASING_TUMBLE_DECAY: f32 = 0.35;

/// Fraction of its total tumble angle a muzzle-smoke wisp sheds by the end of
/// its life: the cumulative tumble multiplier eases along the cubic
/// `t^2 * (2 - t)` curve from 1.0 at spawn to `1.0 - MUZZLE_SMOKE_TUMBLE_DECAY`
/// (0.55) at the end of life via [`muzzle_smoke_tumble_angle_scale_eased`], so
/// fresh gun smoke rolls livelier out of the muzzle and calms into a gentler
/// drift as it rises. The smoothstep instantaneous rate starts at 1.0x spin
/// with zero rate slope, passes through `1.0 - MUZZLE_SMOKE_TUMBLE_DECAY` =
/// 0.55x at mid-life and ends at `1.0 - 2.0 * MUZZLE_SMOKE_TUMBLE_DECAY` = 0.1x
/// with zero rate slope (still positive so the tumble never reverses; legacy
/// linear [`muzzle_smoke_tumble_angle_scale`] stays for compatibility/tests).
pub const MUZZLE_SMOKE_TUMBLE_DECAY: f32 = 0.45;

/// Fraction of its total tumble angle an impact or death voxel chip sheds by
/// the end of its life: the cumulative tumble multiplier eases along the cubic
/// `t^2 * (2 - t)` curve from 1.0 at spawn to `1.0 - CHIP_TUMBLE_DECAY` (0.6)
/// at the end of life via [`chip_tumble_angle_scale_eased`], so flying debris
/// holds its spin early and settles into a calmer tumble as it falls. The
/// smoothstep instantaneous rate starts at 1.0x spin with zero rate slope,
/// passes through `1.0 - CHIP_TUMBLE_DECAY` = 0.6x at mid-life and ends at
/// `1.0 - 2.0 * CHIP_TUMBLE_DECAY` = 0.2x with zero rate slope (still positive
/// so the tumble never reverses; legacy linear [`chip_tumble_angle_scale`]
/// stays for compatibility/tests).
pub const CHIP_TUMBLE_DECAY: f32 = 0.4;

/// Fraction of its total tumble angle a hit-confirm pop diamond sheds by the
/// end of its life: the cumulative tumble multiplier eases along the cubic
/// `t^2 * (2 - t)` curve from 1.0 at spawn to `1.0 - HIT_POP_TUMBLE_DECAY`
/// (0.65) at the end of life via [`hit_pop_tumble_angle_scale_eased`], so a
/// fresh hit pop spins fastest as it punches out and its tumble eases smoothly
/// off as it shrinks away. The smoothstep instantaneous rate starts at 1.0x
/// spin with zero rate slope, passes through `1.0 - HIT_POP_TUMBLE_DECAY` =
/// 0.65x at mid-life and ends at `1.0 - 2.0 * HIT_POP_TUMBLE_DECAY` = 0.3x
/// with zero rate slope (still positive so the rotation never reverses; legacy
/// linear [`hit_pop_tumble_angle_scale`] stays for compatibility/tests).
pub const HIT_POP_TUMBLE_DECAY: f32 = 0.35;

/// Fraction of its total tumble angle a dust puff sheds by the end of its
/// life: the cumulative tumble multiplier eases along the cubic `t^2 * (2 - t)`
/// curve from 1.0 at spawn to `1.0 - DUST_TUMBLE_DECAY` (0.55) at the end of
/// life via [`dust_tumble_angle_scale_eased`], so fresh dust puffs hold their
/// spin early and settle into a calmer roll as they swell and fade. The
/// smoothstep instantaneous rate starts at 1.0x spin with zero rate slope,
/// passes through `1.0 - DUST_TUMBLE_DECAY` = 0.55x at mid-life and ends at
/// `1.0 - 2.0 * DUST_TUMBLE_DECAY` = 0.1x with zero rate slope (still positive
/// so the rotation never reverses; legacy linear [`dust_tumble_angle_scale`]
/// stays for compatibility/tests).
pub const DUST_TUMBLE_DECAY: f32 = 0.45;

/// Length (seconds of particle age) of the fresh-spark spawn scale pop:
/// sparks appear `1.0 + SPARK_SPAWN_POP_AMP` their normal size and settle
/// quadratically (ease-out with zero slope at the window end) back to 1.0x
/// over this window via [`spark_spawn_pop_eased`], in sync with the spark's
/// fade shrink. Legacy linear [`spark_spawn_pop`] stays for compatibility.
pub const SPARK_SPAWN_POP_S: f32 = 0.06;
/// Fractional start-size pop applied to fresh spark particles right at
/// spawn: peak factor `1.0 + SPARK_SPAWN_POP_AMP` (1.35x), eased
/// quadratically to 1.0 over [`SPARK_SPAWN_POP_S`] via
/// [`spark_spawn_pop_eased`].
pub const SPARK_SPAWN_POP_AMP: f32 = 0.35;

/// Length (seconds of particle age) of the fresh-casing spawn scale pop:
/// ejected brass appears `1.0 + CASING_SPAWN_POP_AMP` its normal size and
/// settles quadratically (ease-out with zero slope at the window end) back
/// to 1.0x over this window via [`casing_spawn_pop_eased`], in sync with the
/// casing's fade shrink. Legacy linear [`casing_spawn_pop`] stays for
/// compatibility.
pub const CASING_SPAWN_POP_S: f32 = 0.07;
/// Fractional start-size pop applied to fresh brass casing particles right
/// at ejection: peak factor `1.0 + CASING_SPAWN_POP_AMP` (1.22x), eased
/// quadratically to 1.0 over [`CASING_SPAWN_POP_S`] via
/// [`casing_spawn_pop_eased`].
pub const CASING_SPAWN_POP_AMP: f32 = 0.22;

/// Length (seconds of particle age) of the fresh voxel-chip spawn scale
/// pop: impact and death chips appear `1.0 + CHIP_SPAWN_POP_AMP` their
/// normal size and settle quadratically (ease-out with zero slope at the
/// window end) back to 1.0x over this window via [`chip_spawn_pop_eased`],
/// in sync with their fade shrink. Legacy linear [`chip_spawn_pop`] stays
/// for compatibility.
pub const CHIP_SPAWN_POP_S: f32 = 0.05;
/// Fractional start-size pop applied to fresh voxel chip particles right at
/// spawn: peak factor `1.0 + CHIP_SPAWN_POP_AMP` (1.28x), eased
/// quadratically to 1.0 over [`CHIP_SPAWN_POP_S`] via
/// [`chip_spawn_pop_eased`].
pub const CHIP_SPAWN_POP_AMP: f32 = 0.28;

/// Length (seconds of particle age) of the fresh dust-puff spawn scale pop:
/// kicked-up dust appears `1.0 + DUST_SPAWN_POP_AMP` its normal size and
/// settles quadratically (ease-out with zero slope at the window end) back
/// to 1.0x over this window via [`dust_spawn_pop_eased`], in sync with the
/// dust's fade shrink. Legacy linear [`dust_spawn_pop`] stays for
/// compatibility.
pub const DUST_SPAWN_POP_S: f32 = 0.06;
/// Fractional start-size pop applied to fresh dust puff particles right at
/// spawn: peak factor `1.0 + DUST_SPAWN_POP_AMP` (1.25x), eased
/// quadratically to 1.0 over [`DUST_SPAWN_POP_S`] via
/// [`dust_spawn_pop_eased`].
pub const DUST_SPAWN_POP_AMP: f32 = 0.25;

/// Length (seconds of particle age) of the fresh muzzle-smoke spawn scale
/// pop: a wisp appears `1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP` its normal size
/// and settles quadratically (ease-out with zero slope at the window end)
/// back to 1.0x over this window via [`muzzle_smoke_spawn_pop_eased`], in
/// sync with the smoke's fade shrink. Legacy linear
/// [`muzzle_smoke_spawn_pop`] stays for compatibility.
pub const MUZZLE_SMOKE_SPAWN_POP_S: f32 = 0.05;
/// Fractional start-size pop applied to fresh muzzle-smoke wisps right at
/// emission: peak factor `1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP` (1.20x), eased
/// quadratically to 1.0 over [`MUZZLE_SMOKE_SPAWN_POP_S`] via
/// [`muzzle_smoke_spawn_pop_eased`].
pub const MUZZLE_SMOKE_SPAWN_POP_AMP: f32 = 0.20;

/// Compute the world-space (local offset, initial velocity) for a brass
/// casing ejected by a shot fired along `aim_dir`.
///
/// The basis is derived from `aim_dir`: `right = aim x ref_up` and
/// `up = right x aim`, with `ref_up = +Y`, or `+Z` when `aim` is nearly
/// parallel to world up so the cross product never degenerates. Zero,
/// non-finite or near-zero aim directions fall back to `-Z` forward (which
/// yields `+X` right and `+Y` up). For `aim = -Z`:
///
/// - offset = right * 0.22 - up * 0.16 + aim * 0.45  (muzzle-right, below
///   the sight line and slightly ahead of the eye)
/// - velocity = right * 3.2 + up * 1.9 - aim * 0.5   (kicked right and up,
///   drifting slightly back toward the shooter)
///
/// Pure and deterministic, so it is unit-tested directly.
pub fn casing_eject(aim_dir: Vec3) -> (Vec3, Vec3) {
    let aim = if aim_dir.is_finite() && aim_dir.length_squared() > 1e-12 {
        aim_dir.normalize()
    } else {
        Vec3::NEG_Z
    };
    // Guard straight-up/down aim: aim x Y vanishes there, so use +Z as the
    // reference up axis instead and rebuild an orthonormal right/up pair.
    let ref_up = if aim.cross(Vec3::Y).length_squared() < 1e-6 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let right = aim.cross(ref_up).normalize();
    let up = right.cross(aim).normalize();
    let offset = right * 0.22 - up * 0.16 + aim * 0.45;
    let vel = right * 3.2 + up * 1.9 - aim * 0.5;
    (offset, vel)
}

/// Per-weapon casing ejection energy multiplier, keyed by weapon id:
/// sniper 1.35 (heavy bolt-action throws brass hardest), shotgun 1.25,
/// lmg 1.1, rifle 1.0 baseline (also fallback for unknown/empty/future ids),
/// smg 0.8 so rapid fire coughs casings out gentler. Only the ejection
/// velocity is scaled; the spawn offset is unchanged. Always finite and in
/// [0.5, 1.5].
pub fn casing_eject_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.35,
        "shotgun" => 1.25,
        "lmg" => 1.1,
        "smg" => 0.8,
        _ => 1.0,
    }
}

/// Per-weapon casing ejection: the exact `casing_eject` spawn offset plus
/// the ejection velocity scaled by `casing_eject_scale(weapon_id)` (heavier
/// guns throw casings harder, SMG gentler). Pure and deterministic.
pub fn casing_eject_for(weapon_id: &str, aim_dir: Vec3) -> (Vec3, Vec3) {
    let (offset, velocity) = casing_eject(aim_dir);
    (offset, velocity * casing_eject_scale(weapon_id))
}

/// Per-weapon ejected casing size multiplier: sniper 1.35, shotgun 1.3,
/// lmg 1.15, smg 0.85, rifle 1.0 baseline (also fallback for unknown/empty
/// ids). Multiplies [`ParticleKind::Casing`]'s base mesh size of 0.03 m so
/// heavy guns eject visibly bigger brass and the SMG smaller shells, and the
/// same multiplier also scales the initial tumble spin through
/// [`casing_spin_scaled`]; the casing lifetime scales per weapon separately
/// via [`casing_life_scale`] (one casing per shot is unchanged), and the
/// emitted scale is sanitized through [`sanitize_impact_scale`]. Always
/// finite and in [0.5, 1.5].
pub fn casing_size_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.35,
        "shotgun" => 1.3,
        "lmg" => 1.15,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon lifespan scale for an ejected brass casing: sniper 1.25,
/// lmg 1.15, shotgun 1.1, smg 0.85, rifle and unknown/empty ids 1.0.
/// Heavy guns' brass lingers a little longer while the SMG's clears
/// faster. Always finite and positive, bounded in [0.8, 1.3].
pub fn casing_life_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon casing tumble spin vector (rad/s per axis) for a casing
/// `size_scale` multiplier: [`CASING_SPIN`] scaled componentwise by
/// [`sanitize_impact_scale`]`(size_scale)` (non-finite falls back to 1.0,
/// finite clamped to 0.5..=1.5), so heavy guns' brass tumbles faster and
/// the SMG's slower while legacy scale 1.0 returns the exact base spin.
/// Always finite, positive and deterministic. Pure.
pub fn casing_spin_scaled(size_scale: f32) -> Vec3 {
    CASING_SPIN * sanitize_impact_scale(size_scale)
}

/// Legacy linear cumulative tumble-angle multiplier for an ejected casing at
/// normalized life `t01` (0.0 at spawn, 1.0 at end of life), kept unchanged
/// for compatibility and tests: runtime tumble uses
/// [`casing_tumble_angle_scale_eased`]. Non-finite input returns 1.0 (no
/// easing); otherwise `t = t01.clamp(0.0, 1.0)` and returns
/// `1.0 - CASING_TUMBLE_DECAY * t`, easing linearly from 1.0 at spawn down
/// to `1.0 - CASING_TUMBLE_DECAY` (0.65) at the end of life. Multiplying a
/// casing's `spin * age` rotation angles by this factor keeps the rotation
/// continuous and monotonic (instantaneous rate starts at 1.0x spin and ends
/// at `1.0 - 2.0 * CASING_TUMBLE_DECAY` = 0.3x at the end), so brass spins
/// fastest off the muzzle and slows into a weightier roll. Always finite and
/// in `[1.0 - CASING_TUMBLE_DECAY, 1.0]` = [0.65, 1.0]; deterministic. Pure.
#[allow(dead_code)] // legacy linear particle tumble curve kept for compatibility and tests; runtime uses casing_tumble_angle_scale_eased
pub fn casing_tumble_angle_scale(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    1.0 - CASING_TUMBLE_DECAY * t
}

/// Eased cubic cumulative tumble-angle multiplier for an ejected casing at
/// normalized life `t01` (0.0 at spawn, 1.0 at end of life), used by the
/// runtime casing tumble. Non-finite input returns 1.0 (no easing); otherwise
/// `t = t01.clamp(0.0, 1.0)` and returns
/// `1.0 - CASING_TUMBLE_DECAY * t * t * (2.0 - t)` (ease-in `t^2 * (2 - t)`).
/// Differentiating the cumulative angle `t * (1.0 - D * t^2 * (2 - t))` gives
/// the instantaneous angular rate factor
/// `1.0 - 2.0 * D * (3 t^2 - 2 t^3) = 1.0 - 2.0 * D * smoothstep(t)`: the rate
/// starts at 1.0x with zero rate slope at spawn, passes through `1.0 - D`
/// (= 0.65x) at the midpoint (same as the legacy rate at `t = 0.5`) and ends
/// at the same residual `1.0 - 2.0 * D` (= 0.3x) with zero rate slope at
/// expiry, so the tumble eases out instead of linearly winding down. The
/// cumulative endpoints match legacy [`casing_tumble_angle_scale`] (`1.0` at
/// `t = 0`, `1.0 - D` at `t = 1`) so the end orientation is unchanged, the
/// cumulative angle stays monotonic (rate >= `1.0 - 2.0 * D` > 0) and the
/// eased multiplier stays at or above the legacy linear curve inside the
/// window (holds spin speed early, sheds more late). Always finite and in
/// `[1.0 - CASING_TUMBLE_DECAY, 1.0]` = [0.65, 1.0]; deterministic. Pure.
pub fn casing_tumble_angle_scale_eased(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    1.0 - CASING_TUMBLE_DECAY * t * t * (2.0 - t)
}

/// Legacy linear cumulative tumble-angle multiplier for a muzzle-smoke wisp at
/// normalized life `t01` (0.0 at spawn, 1.0 at end of life), kept unchanged
/// for compatibility and tests: runtime tumble uses
/// [`muzzle_smoke_tumble_angle_scale_eased`]. Non-finite input returns 1.0 (no
/// easing); otherwise `t = t01.clamp(0.0, 1.0)` and returns
/// `1.0 - MUZZLE_SMOKE_TUMBLE_DECAY * t`, easing linearly from 1.0 at spawn
/// down to `1.0 - MUZZLE_SMOKE_TUMBLE_DECAY` (0.55) at the end of life.
/// Multiplying a wisp's `spin * age` rotation angles by this factor keeps
/// the rotation continuous and monotonic (instantaneous rate starts at 1.0x
/// spin and ends at `1.0 - 2.0 * MUZZLE_SMOKE_TUMBLE_DECAY` = 0.1x at the
/// end), so fresh smoke spins fastest off the muzzle and calms as it rises.
/// Always finite and in `[1.0 - MUZZLE_SMOKE_TUMBLE_DECAY, 1.0]` = [0.55, 1.0];
/// deterministic. Pure.
#[allow(dead_code)] // legacy linear particle tumble curve kept for compatibility and tests; runtime uses muzzle_smoke_tumble_angle_scale_eased
pub fn muzzle_smoke_tumble_angle_scale(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    1.0 - MUZZLE_SMOKE_TUMBLE_DECAY * t
}

/// Eased cubic cumulative tumble-angle multiplier for a muzzle-smoke wisp at
/// normalized life `t01` (0.0 at spawn, 1.0 at end of life), used by the
/// runtime muzzle-smoke tumble. Non-finite input returns 1.0 (no easing);
/// otherwise `t = t01.clamp(0.0, 1.0)` and returns
/// `1.0 - MUZZLE_SMOKE_TUMBLE_DECAY * t * t * (2.0 - t)` (ease-in
/// `t^2 * (2 - t)`). Differentiating the cumulative angle
/// `t * (1.0 - D * t^2 * (2 - t))` gives the instantaneous angular rate factor
/// `1.0 - 2.0 * D * (3 t^2 - 2 t^3) = 1.0 - 2.0 * D * smoothstep(t)`: the rate
/// starts at 1.0x with zero rate slope at spawn, passes through `1.0 - D`
/// (= 0.55x) at the midpoint (same as the legacy rate at `t = 0.5`) and ends
/// at the same residual `1.0 - 2.0 * D` (= 0.1x) with zero rate slope at
/// expiry, so the tumble eases out instead of linearly winding down. The
/// cumulative endpoints match legacy [`muzzle_smoke_tumble_angle_scale`]
/// (`1.0` at `t = 0`, `1.0 - D` at `t = 1`) so the end orientation is
/// unchanged, the cumulative angle stays monotonic (rate >= `1.0 - 2.0 * D` >
/// 0) and the eased multiplier stays at or above the legacy linear curve
/// inside the window (holds spin speed early, sheds more late). Always finite
/// and in `[1.0 - MUZZLE_SMOKE_TUMBLE_DECAY, 1.0]` = [0.55, 1.0];
/// deterministic. Pure.
pub fn muzzle_smoke_tumble_angle_scale_eased(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    1.0 - MUZZLE_SMOKE_TUMBLE_DECAY * t * t * (2.0 - t)
}

/// Legacy linear cumulative tumble-angle multiplier for an impact or death
/// voxel chip at normalized life `t01` (0.0 at spawn, 1.0 at end of life),
/// kept unchanged for compatibility and tests: runtime tumble uses
/// [`chip_tumble_angle_scale_eased`]. Non-finite input returns 1.0 (no
/// easing); otherwise `t = t01.clamp(0.0, 1.0)` and returns
/// `1.0 - CHIP_TUMBLE_DECAY * t`, easing linearly from 1.0 at spawn
/// down to `1.0 - CHIP_TUMBLE_DECAY` (0.6) at the end of life. Multiplying a
/// chip's `spin * age` rotation angles by this factor keeps the rotation
/// continuous and monotonic (instantaneous rate starts at 1.0x spin and ends
/// at `1.0 - 2.0 * CHIP_TUMBLE_DECAY` = 0.2x at the end), so debris spins
/// fastest at impact and settles into a calmer tumble as it falls. Always
/// finite and in `[1.0 - CHIP_TUMBLE_DECAY, 1.0]` = [0.6, 1.0];
/// deterministic. Pure.
#[allow(dead_code)] // legacy linear particle tumble curve kept for compatibility and tests; runtime uses chip_tumble_angle_scale_eased
pub fn chip_tumble_angle_scale(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    1.0 - CHIP_TUMBLE_DECAY * t
}

/// Eased cubic cumulative tumble-angle multiplier for an impact or death
/// voxel chip at normalized life `t01` (0.0 at spawn, 1.0 at end of life),
/// used by the runtime chip tumble. Non-finite input returns 1.0 (no easing);
/// otherwise `t = t01.clamp(0.0, 1.0)` and returns
/// `1.0 - CHIP_TUMBLE_DECAY * t * t * (2.0 - t)` (ease-in `t^2 * (2 - t)`).
/// Differentiating the cumulative angle `t * (1.0 - D * t^2 * (2 - t))` gives
/// the instantaneous angular rate factor
/// `1.0 - 2.0 * D * (3 t^2 - 2 t^3) = 1.0 - 2.0 * D * smoothstep(t)`: the rate
/// starts at 1.0x with zero rate slope at spawn, passes through `1.0 - D`
/// (= 0.6x) at the midpoint (same as the legacy rate at `t = 0.5`) and ends
/// at the same residual `1.0 - 2.0 * D` (= 0.2x) with zero rate slope at
/// expiry, so the tumble eases out instead of linearly winding down. The
/// cumulative endpoints match legacy [`chip_tumble_angle_scale`] (`1.0` at
/// `t = 0`, `1.0 - D` at `t = 1`) so the end orientation is unchanged, the
/// cumulative angle stays monotonic (rate >= `1.0 - 2.0 * D` > 0) and the
/// eased multiplier stays at or above the legacy linear curve inside the
/// window (holds spin speed early, sheds more late). Always finite and in
/// `[1.0 - CHIP_TUMBLE_DECAY, 1.0]` = [0.6, 1.0]; deterministic. Pure.
pub fn chip_tumble_angle_scale_eased(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    1.0 - CHIP_TUMBLE_DECAY * t * t * (2.0 - t)
}

/// Legacy linear cumulative tumble-angle multiplier for a hit-confirm pop
/// diamond at normalized life `t01` (0.0 at spawn, 1.0 at end of life), kept
/// unchanged for compatibility and tests: runtime tumble uses
/// [`hit_pop_tumble_angle_scale_eased`]. Non-finite input returns 1.0 (no
/// easing); otherwise `t = t01.clamp(0.0, 1.0)` and returns
/// `1.0 - HIT_POP_TUMBLE_DECAY * t`, easing linearly from 1.0 at
/// spawn down to `1.0 - HIT_POP_TUMBLE_DECAY` (0.65) at the end of life.
/// Multiplying a hit pop's `t * yaw/pitch * spin` rotation angles by this
/// factor keeps the rotation continuous and monotonic (instantaneous rate
/// starts at 1.0x spin and ends at `1.0 - 2.0 * HIT_POP_TUMBLE_DECAY` = 0.3x
/// at the end), so the pop spins fastest at hit confirm and settles as it
/// shrinks. Always finite and in `[1.0 - HIT_POP_TUMBLE_DECAY, 1.0]` =
/// [0.65, 1.0]; deterministic. Pure.
#[allow(dead_code)] // legacy linear particle tumble curve kept for compatibility and tests; runtime uses hit_pop_tumble_angle_scale_eased
pub fn hit_pop_tumble_angle_scale(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    1.0 - HIT_POP_TUMBLE_DECAY * t
}

/// Eased cubic cumulative tumble-angle multiplier for a hit-confirm pop
/// diamond at normalized life `t01` (0.0 at spawn, 1.0 at end of life), used
/// by the runtime hit-pop tumble. Non-finite input returns 1.0 (no easing);
/// otherwise `t = t01.clamp(0.0, 1.0)` and returns
/// `1.0 - HIT_POP_TUMBLE_DECAY * t * t * (2.0 - t)` (ease-in
/// `t^2 * (2 - t)`). Differentiating the cumulative angle
/// `t * (1.0 - D * t^2 * (2 - t))` gives the instantaneous angular rate factor
/// `1.0 - 2.0 * D * (3 t^2 - 2 t^3) = 1.0 - 2.0 * D * smoothstep(t)`: the rate
/// starts at 1.0x with zero rate slope at spawn, passes through `1.0 - D`
/// (= 0.65x) at the midpoint (same as the legacy rate at `t = 0.5`) and ends
/// at the same residual `1.0 - 2.0 * D` (= 0.3x) with zero rate slope at
/// expiry, so the tumble eases out instead of linearly winding down. The
/// cumulative endpoints match legacy [`hit_pop_tumble_angle_scale`] (`1.0` at
/// `t = 0`, `1.0 - D` at `t = 1`) so the end orientation is unchanged, the
/// cumulative angle stays monotonic (rate >= `1.0 - 2.0 * D` > 0) and the
/// eased multiplier stays at or above the legacy linear curve inside the
/// window (holds spin speed early, sheds more late). Always finite and in
/// `[1.0 - HIT_POP_TUMBLE_DECAY, 1.0]` = [0.65, 1.0]; deterministic. Pure.
pub fn hit_pop_tumble_angle_scale_eased(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    1.0 - HIT_POP_TUMBLE_DECAY * t * t * (2.0 - t)
}

/// Legacy linear cumulative tumble-angle multiplier for a dust puff at
/// normalized life `t01` (0.0 at spawn, 1.0 at end of life), kept unchanged
/// for compatibility and tests: runtime tumble uses
/// [`dust_tumble_angle_scale_eased`]. Non-finite input returns 1.0
/// (no easing); otherwise `t = t01.clamp(0.0, 1.0)` and returns
/// `1.0 - DUST_TUMBLE_DECAY * t`, easing linearly from 1.0 at spawn down to
/// `1.0 - DUST_TUMBLE_DECAY` (0.55) at the end of life. Multiplying a dust
/// puff's `spin * age` rotation angles by this factor keeps the rotation
/// continuous and monotonic (instantaneous rate starts at 1.0x spin and ends
/// at `1.0 - 2.0 * DUST_TUMBLE_DECAY` = 0.1x at the end), so dust settles
/// into a calmer roll as it swells and fades. Always finite and in
/// `[1.0 - DUST_TUMBLE_DECAY, 1.0]` = [0.55, 1.0]; deterministic. Pure.
#[allow(dead_code)] // legacy linear particle tumble curve kept for compatibility and tests; runtime uses dust_tumble_angle_scale_eased
pub fn dust_tumble_angle_scale(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    1.0 - DUST_TUMBLE_DECAY * t
}

/// Eased cubic cumulative tumble-angle multiplier for a dust puff at
/// normalized life `t01` (0.0 at spawn, 1.0 at end of life), used by the
/// runtime dust tumble. Non-finite input returns 1.0 (no easing); otherwise
/// `t = t01.clamp(0.0, 1.0)` and returns
/// `1.0 - DUST_TUMBLE_DECAY * t * t * (2.0 - t)` (ease-in `t^2 * (2 - t)`).
/// Differentiating the cumulative angle `t * (1.0 - D * t^2 * (2 - t))` gives
/// the instantaneous angular rate factor
/// `1.0 - 2.0 * D * (3 t^2 - 2 t^3) = 1.0 - 2.0 * D * smoothstep(t)`: the rate
/// starts at 1.0x with zero rate slope at spawn, passes through `1.0 - D`
/// (= 0.55x) at the midpoint (same as the legacy rate at `t = 0.5`) and ends
/// at the same residual `1.0 - 2.0 * D` (= 0.1x) with zero rate slope at
/// expiry, so the tumble eases out instead of linearly winding down. The
/// cumulative endpoints match legacy [`dust_tumble_angle_scale`] (`1.0` at
/// `t = 0`, `1.0 - D` at `t = 1`) so the end orientation is unchanged, the
/// cumulative angle stays monotonic (rate >= `1.0 - 2.0 * D` > 0) and the
/// eased multiplier stays at or above the legacy linear curve inside the
/// window (holds spin speed early, sheds more late). Always finite and in
/// `[1.0 - DUST_TUMBLE_DECAY, 1.0]` = [0.55, 1.0]; deterministic. Pure.
pub fn dust_tumble_angle_scale_eased(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    1.0 - DUST_TUMBLE_DECAY * t * t * (2.0 - t)
}

/// One-shot spawn scale-pop factor for a spark particle at `age` seconds
/// since emission: `1.0` for non-finite `age` or once `age >=
/// SPARK_SPAWN_POP_S`; `1.0 + SPARK_SPAWN_POP_AMP` (1.35) at `age <= 0.0`;
/// otherwise `1.0 + SPARK_SPAWN_POP_AMP * (1.0 - (age /
/// SPARK_SPAWN_POP_S).clamp(0.0, 1.0))`, decaying linearly back to rest
/// over 0.06 s in sync with the spark's fade shrink. Multiplied with the
/// unchanged spark shrink curve (`p.size * fade.powf(0.4).max(0.05)`) when
/// driving pooled spark transforms, so fresh sparks flash bigger at birth
/// and settle quickly; other particle kinds multiply by exactly 1.0.
/// Always finite, bounded `1.0..=1.0 + SPARK_SPAWN_POP_AMP` (1.0..=1.35),
/// non-increasing as `age` grows, deterministic. Pure.
#[allow(dead_code)] // legacy linear particle spawn-pop curve kept for compatibility and tests; runtime uses spark_spawn_pop_eased
pub fn spark_spawn_pop(age: f32) -> f32 {
    if !age.is_finite() || age >= SPARK_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + SPARK_SPAWN_POP_AMP;
    }
    let t = (age / SPARK_SPAWN_POP_S).clamp(0.0, 1.0);
    1.0 + SPARK_SPAWN_POP_AMP * (1.0 - t)
}

/// Eased one-shot spawn scale-pop factor for a spark particle at `age`
/// seconds since emission: `1.0` for non-finite `age` or once `age >=
/// SPARK_SPAWN_POP_S`; `1.0 + SPARK_SPAWN_POP_AMP` (1.35) at `age <= 0.0`;
/// otherwise `t = (age / SPARK_SPAWN_POP_S).clamp(0.0, 1.0)`, `rest = 1.0 -
/// t` and returns `1.0 + SPARK_SPAWN_POP_AMP * rest * rest` - a quadratic
/// ease-out settle from the full 1.35x pop at spawn to 1.0x over
/// [`SPARK_SPAWN_POP_S`] (0.06 s) with zero slope at the window end, so fresh
/// sparks flash bigger at birth and settle smoothly (faster initial settle
/// than the legacy linear [`spark_spawn_pop`], equal at the endpoints and
/// bounded between 1.0 and the linear curve inside the window). Multiplied
/// with the unchanged spark shrink curve (`p.size * fade.powf(0.4).max(0.05)`)
/// when driving pooled spark transforms; [`spark_spawn_pop`] stays unchanged
/// for compatibility/tests. Always finite, bounded
/// `1.0..=1.0 + SPARK_SPAWN_POP_AMP` (1.0..=1.35), non-increasing as `age`
/// grows, deterministic. Pure.
pub fn spark_spawn_pop_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= SPARK_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + SPARK_SPAWN_POP_AMP;
    }
    let t = (age / SPARK_SPAWN_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    1.0 + SPARK_SPAWN_POP_AMP * rest * rest
}

/// One-shot spawn scale-pop factor for a brass casing particle at `age`
/// seconds since ejection: `1.0` for non-finite `age` or once `age >=
/// CASING_SPAWN_POP_S`; `1.0 + CASING_SPAWN_POP_AMP` (1.22) at `age <= 0.0`;
/// otherwise `1.0 + CASING_SPAWN_POP_AMP * (1.0 - (age /
/// CASING_SPAWN_POP_S).clamp(0.0, 1.0))`, decaying linearly back to rest
/// over 0.07 s in sync with the casing's fade shrink. Multiplied with the
/// unchanged casing shrink curve (`p.size * fade.powf(0.4).max(0.05)`) when
/// driving pooled casing transforms, so freshly ejected brass flashes
/// slightly larger and settles quickly; sparks keep [`spark_spawn_pop`]
/// and every other particle kind multiplies by exactly 1.0. Always finite,
/// bounded `1.0..=1.0 + CASING_SPAWN_POP_AMP` (1.0..=1.22), non-increasing
/// as `age` grows, deterministic. Pure.
#[allow(dead_code)] // legacy linear particle spawn-pop curve kept for compatibility and tests; runtime uses casing_spawn_pop_eased
pub fn casing_spawn_pop(age: f32) -> f32 {
    if !age.is_finite() || age >= CASING_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + CASING_SPAWN_POP_AMP;
    }
    let t = (age / CASING_SPAWN_POP_S).clamp(0.0, 1.0);
    1.0 + CASING_SPAWN_POP_AMP * (1.0 - t)
}

/// Eased one-shot spawn scale-pop factor for a brass casing particle at
/// `age` seconds since ejection: `1.0` for non-finite `age` or once `age >=
/// CASING_SPAWN_POP_S`; `1.0 + CASING_SPAWN_POP_AMP` (1.22) at `age <= 0.0`;
/// otherwise `t = (age / CASING_SPAWN_POP_S).clamp(0.0, 1.0)`, `rest = 1.0 -
/// t` and returns `1.0 + CASING_SPAWN_POP_AMP * rest * rest` - a quadratic
/// ease-out settle from the full 1.22x pop at ejection to 1.0x over
/// [`CASING_SPAWN_POP_S`] (0.07 s) with zero slope at the window end, so
/// freshly ejected brass flashes slightly larger and settles smoothly (faster
/// initial settle than the legacy linear [`casing_spawn_pop`], equal at the
/// endpoints and bounded between 1.0 and the linear curve inside the
/// window). Multiplied with the unchanged casing shrink curve (`p.size *
/// fade.powf(0.4).max(0.05)`) when driving pooled casing transforms;
/// [`casing_spawn_pop`] stays unchanged for compatibility/tests. Always
/// finite, bounded `1.0..=1.0 + CASING_SPAWN_POP_AMP` (1.0..=1.22),
/// non-increasing as `age` grows, deterministic. Pure.
pub fn casing_spawn_pop_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= CASING_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + CASING_SPAWN_POP_AMP;
    }
    let t = (age / CASING_SPAWN_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    1.0 + CASING_SPAWN_POP_AMP * rest * rest
}

/// One-shot spawn scale-pop factor for a voxel chip particle (impact or
/// death debris) at `age` seconds since emission: `1.0` for non-finite
/// `age` or once `age >= CHIP_SPAWN_POP_S`; `1.0 + CHIP_SPAWN_POP_AMP`
/// (1.28) at `age <= 0.0`; otherwise `1.0 + CHIP_SPAWN_POP_AMP * (1.0 -
/// (age / CHIP_SPAWN_POP_S).clamp(0.0, 1.0))`, decaying linearly back to
/// rest over 0.05 s in sync with the chip's fade shrink. Multiplied with
/// the unchanged chip shrink curve (`p.size * fade.powf(0.4).max(0.05)`)
/// when driving pooled chip transforms, so freshly broken voxel debris
/// flashes slightly larger and settles quickly; sparks and casings keep
/// [`spark_spawn_pop`] / [`casing_spawn_pop`] and every other particle kind
/// multiplies by exactly 1.0. Always finite, bounded
/// `1.0..=1.0 + CHIP_SPAWN_POP_AMP` (1.0..=1.28), non-increasing as `age`
/// grows, deterministic. Pure.
#[allow(dead_code)] // legacy linear particle spawn-pop curve kept for compatibility and tests; runtime uses chip_spawn_pop_eased
pub fn chip_spawn_pop(age: f32) -> f32 {
    if !age.is_finite() || age >= CHIP_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + CHIP_SPAWN_POP_AMP;
    }
    let t = (age / CHIP_SPAWN_POP_S).clamp(0.0, 1.0);
    1.0 + CHIP_SPAWN_POP_AMP * (1.0 - t)
}

/// Eased one-shot spawn scale-pop factor for a voxel chip particle (impact
/// or death debris) at `age` seconds since emission: `1.0` for non-finite
/// `age` or once `age >= CHIP_SPAWN_POP_S`; `1.0 + CHIP_SPAWN_POP_AMP`
/// (1.28) at `age <= 0.0`; otherwise `t = (age / CHIP_SPAWN_POP_S).clamp(0.0,
/// 1.0)`, `rest = 1.0 - t` and returns `1.0 + CHIP_SPAWN_POP_AMP * rest *
/// rest` - a quadratic ease-out settle from the full 1.28x pop at spawn to
/// 1.0x over [`CHIP_SPAWN_POP_S`] (0.05 s) with zero slope at the window end,
/// so freshly broken voxel debris flashes slightly larger and settles
/// smoothly (faster initial settle than the legacy linear [`chip_spawn_pop`],
/// equal at the endpoints and bounded between 1.0 and the linear curve inside
/// the window). Multiplied with the unchanged chip shrink curve (`p.size *
/// fade.powf(0.4).max(0.05)`) when driving pooled chip transforms;
/// [`chip_spawn_pop`] stays unchanged for compatibility/tests. Always finite,
/// bounded `1.0..=1.0 + CHIP_SPAWN_POP_AMP` (1.0..=1.28), non-increasing as
/// `age` grows, deterministic. Pure.
pub fn chip_spawn_pop_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= CHIP_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + CHIP_SPAWN_POP_AMP;
    }
    let t = (age / CHIP_SPAWN_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    1.0 + CHIP_SPAWN_POP_AMP * rest * rest
}

/// One-shot spawn scale-pop factor for a dust puff particle at `age` seconds
/// since emission: `1.0` for non-finite `age` or once `age >=
/// DUST_SPAWN_POP_S`; `1.0 + DUST_SPAWN_POP_AMP` (1.25) at `age <= 0.0`;
/// otherwise `1.0 + DUST_SPAWN_POP_AMP * (1.0 - (age /
/// DUST_SPAWN_POP_S).clamp(0.0, 1.0))`, decaying linearly back to rest over
/// 0.06 s in sync with the dust's fade shrink. Multiplied with the eased
/// dust swell-then-shrink curve ([`particle_swell_size_eased`]) when driving
/// pooled dust transforms, so
/// fresh puffs burst slightly larger as they are kicked up and settle into
/// their normal swell; sparks, casings and chips keep [`spark_spawn_pop`] /
/// [`casing_spawn_pop`] / [`chip_spawn_pop`] and every other particle kind
/// multiplies by exactly 1.0. Always finite, bounded
/// `1.0..=1.0 + DUST_SPAWN_POP_AMP` (1.0..=1.25), non-increasing as `age`
/// grows, deterministic. Pure.
#[allow(dead_code)] // legacy linear particle spawn-pop curve kept for compatibility and tests; runtime uses dust_spawn_pop_eased
pub fn dust_spawn_pop(age: f32) -> f32 {
    if !age.is_finite() || age >= DUST_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + DUST_SPAWN_POP_AMP;
    }
    let t = (age / DUST_SPAWN_POP_S).clamp(0.0, 1.0);
    1.0 + DUST_SPAWN_POP_AMP * (1.0 - t)
}

/// Eased one-shot spawn scale-pop factor for a dust puff particle at `age`
/// seconds since emission: `1.0` for non-finite `age` or once `age >=
/// DUST_SPAWN_POP_S`; `1.0 + DUST_SPAWN_POP_AMP` (1.25) at `age <= 0.0`;
/// otherwise `t = (age / DUST_SPAWN_POP_S).clamp(0.0, 1.0)`, `rest = 1.0 -
/// t` and returns `1.0 + DUST_SPAWN_POP_AMP * rest * rest` - a quadratic
/// ease-out settle from the full 1.25x pop at spawn to 1.0x over
/// [`DUST_SPAWN_POP_S`] (0.06 s) with zero slope at the window end, so fresh
/// puffs burst slightly larger as they are kicked up and ease into their
/// normal swell (faster initial settle than the legacy linear
/// [`dust_spawn_pop`], equal at the endpoints and bounded between 1.0 and the
/// linear curve inside the window). Multiplied with the eased
/// swell-then-shrink curve ([`particle_swell_size_eased`]) when driving
/// pooled dust transforms;
/// [`dust_spawn_pop`] stays unchanged for compatibility/tests. Always finite,
/// bounded `1.0..=1.0 + DUST_SPAWN_POP_AMP` (1.0..=1.25), non-increasing as
/// `age` grows, deterministic. Pure.
pub fn dust_spawn_pop_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= DUST_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + DUST_SPAWN_POP_AMP;
    }
    let t = (age / DUST_SPAWN_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    1.0 + DUST_SPAWN_POP_AMP * rest * rest
}

/// One-shot spawn scale-pop factor for a muzzle-smoke wisp particle at `age`
/// seconds since emission: `1.0` for non-finite `age` or once `age >=
/// MUZZLE_SMOKE_SPAWN_POP_S`; `1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP` (1.20) at
/// `age <= 0.0`; otherwise `1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP * (1.0 - (age /
/// MUZZLE_SMOKE_SPAWN_POP_S).clamp(0.0, 1.0))`, decaying linearly back to
/// rest over 0.05 s in sync with the smoke's fade shrink. Multiplied with
/// the eased swell-then-shrink curve ([`particle_swell_size_eased`]) when
/// driving pooled wisp
/// transforms, so a fresh muzzle wisp blooms slightly larger as it leaves
/// the barrel and settles into its normal swell; sparks, casings, chips and
/// dust keep [`spark_spawn_pop`] / [`casing_spawn_pop`] / [`chip_spawn_pop`]
/// / [`dust_spawn_pop`] and every other particle kind multiplies by exactly
/// 1.0. Always finite, bounded `1.0..=1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP`
/// (1.0..=1.20), non-increasing as `age` grows, deterministic. Pure.
#[allow(dead_code)] // legacy linear particle spawn-pop curve kept for compatibility and tests; runtime uses muzzle_smoke_spawn_pop_eased
pub fn muzzle_smoke_spawn_pop(age: f32) -> f32 {
    if !age.is_finite() || age >= MUZZLE_SMOKE_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP;
    }
    let t = (age / MUZZLE_SMOKE_SPAWN_POP_S).clamp(0.0, 1.0);
    1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP * (1.0 - t)
}

/// Eased one-shot spawn scale-pop factor for a muzzle-smoke wisp particle at
/// `age` seconds since emission: `1.0` for non-finite `age` or once `age >=
/// MUZZLE_SMOKE_SPAWN_POP_S`; `1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP` (1.20) at
/// `age <= 0.0`; otherwise `t = (age / MUZZLE_SMOKE_SPAWN_POP_S).clamp(0.0,
/// 1.0)`, `rest = 1.0 - t` and returns `1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP *
/// rest * rest` - a quadratic ease-out settle from the full 1.20x pop at
/// emission to 1.0x over [`MUZZLE_SMOKE_SPAWN_POP_S`] (0.05 s) with zero
/// slope at the window end, so a fresh muzzle wisp blooms slightly larger as
/// it leaves the barrel and settles into its normal swell (faster initial
/// settle than the legacy linear [`muzzle_smoke_spawn_pop`], equal at the
/// endpoints and bounded between 1.0 and the linear curve inside the
/// window). Multiplied with the eased swell-then-shrink curve
/// ([`particle_swell_size_eased`]) when driving pooled wisp transforms;
/// [`muzzle_smoke_spawn_pop`] stays unchanged
/// for compatibility/tests. Always finite, bounded
/// `1.0..=1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP` (1.0..=1.20), non-increasing as
/// `age` grows, deterministic. Pure.
pub fn muzzle_smoke_spawn_pop_eased(age: f32) -> f32 {
    if !age.is_finite() || age >= MUZZLE_SMOKE_SPAWN_POP_S {
        return 1.0;
    }
    if age <= 0.0 {
        return 1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP;
    }
    let t = (age / MUZZLE_SMOKE_SPAWN_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP * rest * rest
}

fn setup_vfx_pool(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut pool: ResMut<VfxPool>,
) {
    let unit = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let mat = |materials: &mut Assets<StandardMaterial>,
               color: Color,
               emissive: Color,
               alpha: AlphaMode,
               base_alpha: f32|
     -> Handle<StandardMaterial> {
        let mut c = color;
        c.set_alpha(base_alpha);
        materials.add(StandardMaterial {
            base_color: c,
            emissive: emissive.into(),
            alpha_mode: alpha,
            unlit: emissive.to_srgba() != Color::BLACK.to_srgba(),
            ..default()
        })
    };
    // Index by ParticleKind::idx: impact chips (warm emissive), dust
    // (pale translucent), sparks (hot additive), death chips (dark red),
    // casings (brass, lit opaque so they glint under scene lights), muzzle
    // smoke (warm pale translucent, lit so it differs from the grey dust).
    pool.materials = vec![
        mat(
            &mut materials,
            Color::srgb(0.9, 0.62, 0.3),
            Color::srgb(1.2, 0.65, 0.25),
            AlphaMode::Opaque,
            1.0,
        ),
        mat(
            &mut materials,
            Color::srgb(0.78, 0.74, 0.68),
            Color::BLACK,
            AlphaMode::Blend,
            0.55,
        ),
        mat(
            &mut materials,
            Color::srgb(1.0, 0.8, 0.45),
            Color::srgb(1.6, 1.0, 0.4),
            AlphaMode::Add,
            0.9,
        ),
        mat(
            &mut materials,
            Color::srgb(0.55, 0.12, 0.1),
            Color::srgb(0.5, 0.08, 0.05),
            AlphaMode::Opaque,
            1.0,
        ),
        mat(
            &mut materials,
            Color::srgb(0.86, 0.68, 0.26),
            Color::BLACK,
            AlphaMode::Opaque,
            1.0,
        ),
        mat(
            &mut materials,
            Color::srgb(0.86, 0.82, 0.74),
            Color::BLACK,
            AlphaMode::Blend,
            0.38,
        ),
    ];
    for i in 0..PARTICLE_POOL {
        let e = commands
            .spawn((
                Mesh3d(unit.clone()),
                MeshMaterial3d(pool.materials[0].clone()),
                Transform::from_xyz(0.0, -100.0, 0.0),
                Visibility::Hidden,
                NotShadowCaster,
                Name::new(format!("VfxParticle{i}")),
            ))
            .id();
        pool.particles.push(Particle {
            entity: e,
            ..Default::default()
        });
    }
    // One counter per ParticleKind (same length as `pool.materials`).
    pool.spawned_totals = vec![0; pool.materials.len()];

    // Muzzle flash: two crossed thin quads + hot core, on the dedicated
    // viewmodel layer (FOV 55 pass) so it hugs the gun like the viewmodel
    // parts do. Unlit additive; positioned each frame in update_vfx from
    // the world camera eye (same anchor math as game::update_viewmodel).
    // Seeded with the rifle row of `muzzle_flash_colors`; `update_vfx`
    // recolors these two shared materials in place to the equipped weapon's
    // tracer tint whenever the weapon changes.
    let rifle_flash = muzzle_flash_colors("rifle");
    let muzzle_mat = mat(
        &mut materials,
        Color::srgb(
            rifle_flash.outer_base[0],
            rifle_flash.outer_base[1],
            rifle_flash.outer_base[2],
        ),
        Color::srgb(
            rifle_flash.outer_emissive[0],
            rifle_flash.outer_emissive[1],
            rifle_flash.outer_emissive[2],
        ),
        AlphaMode::Add,
        0.85,
    );
    let core_mat = mat(
        &mut materials,
        Color::srgb(
            rifle_flash.core_base[0],
            rifle_flash.core_base[1],
            rifle_flash.core_base[2],
        ),
        Color::srgb(
            rifle_flash.core_emissive[0],
            rifle_flash.core_emissive[1],
            rifle_flash.core_emissive[2],
        ),
        AlphaMode::Add,
        0.95,
    );
    pool.muzzle_mat = Some(muzzle_mat.clone());
    pool.core_mat = Some(core_mat.clone());
    for (i, m) in [&muzzle_mat, &muzzle_mat, &core_mat].iter().enumerate() {
        pool.muzzle.push(
            commands
                .spawn((
                    Mesh3d(unit.clone()),
                    MeshMaterial3d((*m).clone()),
                    Transform::from_xyz(0.0, -100.0, 0.0),
                    Visibility::Hidden,
                    RenderLayers::layer(VIEWMODEL_LAYER),
                    NotShadowCaster,
                    Name::new(format!("MuzzleFlashQuad{i}")),
                ))
                .id(),
        );
    }

    // Hit-confirm pop: expanding additive cube in world space.
    let pop_mat = mat(
        &mut materials,
        Color::srgb(1.0, 0.85, 0.3),
        Color::srgb(1.8, 1.3, 0.35),
        AlphaMode::Add,
        0.9,
    );
    for i in 0..HIT_POP_SLOTS {
        let e = commands
            .spawn((
                Mesh3d(unit.clone()),
                MeshMaterial3d(pop_mat.clone()),
                Transform::from_xyz(0.0, -100.0, 0.0),
                Visibility::Hidden,
                NotShadowCaster,
                Name::new(format!("HitPop{i}")),
            ))
            .id();
        pool.hit_pops.push(HitPop {
            entity: e,
            pos: Vec3::ZERO,
            age: 0.0,
            killed: false,
            active: false,
            size_scale: 1.0,
            life_scale: 1.0,
            spin_scale: 1.0,
        });
    }
    // Scorch decals: unit quad lying in the XZ plane facing +Y (positions
    // [-0.5, 0.5], indices wound CCW seen from +Y), scaled to DECAL_SIZE_M
    // via each decal's Transform. Dark unlit translucent material; hidden
    // until a bullet hits world geometry, then placed by `place_decal`.
    let decal_mesh = meshes.add({
        let positions: Vec<[f32; 3]> = vec![
            [-0.5, 0.0, -0.5],
            [0.5, 0.0, -0.5],
            [0.5, 0.0, 0.5],
            [-0.5, 0.0, 0.5],
        ];
        let normals: Vec<[f32; 3]> = vec![[0.0, 1.0, 0.0]; 4];
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(vec![0, 2, 1, 0, 3, 2]))
    });
    let decal_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.05, 0.04, 0.035, 0.55),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    for i in 0..DECAL_POOL {
        let e = commands
            .spawn((
                Mesh3d(decal_mesh.clone()),
                MeshMaterial3d(decal_mat.clone()),
                Transform::from_xyz(0.0, -100.0, 0.0),
                Visibility::Hidden,
                NotShadowCaster,
                NotShadowReceiver,
                Name::new(format!("Decal{i}")),
            ))
            .id();
        pool.decals.push(Decal {
            entity: e,
            base_scale: DECAL_SIZE_M,
            age: 0.0,
            active: false,
            life_scale: 1.0,
            base_rot: Quat::IDENTITY,
        });
    }

    eprintln!(
        "vfx: pooled entities particle={PARTICLE_POOL} muzzle={MUZZLE_ENTITIES} \
         hitpop={HIT_POP_SLOTS} decal={DECAL_POOL} tracer=32 cap={VFX_ENTITY_CAP} \
         (all pre-spawned, no runtime spawn)"
    );
}

#[allow(clippy::too_many_arguments)]
fn update_vfx(
    time: Res<Time>,
    settings: Option<Res<QualitySettings>>,
    // Settings "Effects density" row (menu.rs): explicit multiplier or
    // None for Auto (follow the quality preset). Absent in bare test apps.
    user_settings: Option<Res<crate::menu::UserSettings>>,
    mut local: ResMut<LocalPlayer>,
    mut queue: ResMut<VfxQueue>,
    mut pool: ResMut<VfxPool>,
    mut state: ResMut<VfxState>,
    // One Transform query carrying the WorldCamera marker: a separate
    // `Query<&Transform>` for the camera would conflict (B0001) with the
    // pooled `&mut Transform` query (same pattern as game::update_viewmodel).
    mut transforms: Query<(&mut Transform, Option<&WorldCamera>)>,
    mut visibility: Query<&mut Visibility>,
    mut mesh_mats: Query<&mut MeshMaterial3d<StandardMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let dt = time.delta_secs().min(0.05);
    state.frame = state.frame.wrapping_add(1);
    // Recolor the shared muzzle-flash materials in place when the equipped
    // weapon changes (one string compare per frame; alloc only on change).
    if state.applied_muzzle_weapon.as_deref() != Some(local.weapon.id.as_str()) {
        let c = muzzle_flash_colors(&local.weapon.id);
        // Clone handles out of the pool first so `pool` is not borrowed
        // across the material mutations.
        let outer = pool.muzzle_mat.clone();
        let core = pool.core_mat.clone();
        if let Some(h) = outer
            && let Some(mut m) = materials.get_mut(&h)
        {
            // Preserve each material's configured opacity (base alpha).
            let a = m.base_color.to_srgba().alpha;
            m.base_color = Color::srgba(c.outer_base[0], c.outer_base[1], c.outer_base[2], a);
            m.emissive = Color::srgb(
                c.outer_emissive[0],
                c.outer_emissive[1],
                c.outer_emissive[2],
            )
            .into();
        }
        if let Some(h) = core
            && let Some(mut m) = materials.get_mut(&h)
        {
            let a = m.base_color.to_srgba().alpha;
            m.base_color = Color::srgba(c.core_base[0], c.core_base[1], c.core_base[2], a);
            m.emissive =
                Color::srgb(c.core_emissive[0], c.core_emissive[1], c.core_emissive[2]).into();
        }
        state.applied_muzzle_weapon = Some(local.weapon.id.clone());
    }
    let user_density = user_settings
        .as_deref()
        .and_then(|u| u.persisted.vfx_density.to_multiplier());
    let density = density(settings.as_deref(), &state, user_density);
    let cam_tf = transforms
        .iter()
        .find_map(|(tf, world)| world.is_some().then_some(*tf));

    // --- drain queued events (emitted by gameplay systems) ---
    // Copy-iterate + clear (events are Copy): keeps the Vec capacity, so
    // the steady-state drain allocates nothing.
    let n_events = queue.events.len();
    for ev in queue.events.iter().copied().take(n_events) {
        emit_event(
            &ev,
            density,
            &mut pool,
            &mut state,
            &mut mesh_mats,
            &mut transforms,
            &mut visibility,
        );
    }
    queue.events.clear();
    queue.frames_emitted = queue.frames_emitted.wrapping_add(n_events as u64);

    // --- BR_TEST_VFX screenshot aid: continuous demo in front of camera ---
    if state.test_vfx
        && let Some(tf) = cam_tf
    {
        let fwd = tf.rotation.mul_vec3(Vec3::NEG_Z);
        let anchor = tf.translation + fwd * 5.0 - Vec3::Y * 0.3;
        // Throttled by frame count (not time) so high-refresh runs do
        // not saturate the pool with demo particles.
        if state.frame.is_multiple_of(2) {
            emit_burst(
                &mut pool,
                &mut state,
                &mut mesh_mats,
                anchor,
                ParticleKind::ImpactChip,
                3,
                2.8,
                1.0,
            );
        }
        if state.frame.is_multiple_of(6) {
            emit_burst(
                &mut pool,
                &mut state,
                &mut mesh_mats,
                anchor,
                ParticleKind::Dust,
                1,
                0.7,
                1.0,
            );
        }
        if state.frame.is_multiple_of(54) {
            fire_hit_pop(&mut pool, anchor + Vec3::Y * 0.4, true, 1.0, 1.0, 1.0);
        }
        // Keep the muzzle flash lit and stream tracers so a screenshot
        // at any frame catches muzzle + burst (+ usually a tracer).
        local.muzzle_timer = muzzle_flash_life_s(&local.weapon.id);
        let width_scale = tracer_width_scale(&local.weapon.id);
        let life_scale = tracer_life_scale(&local.weapon.id);
        local.pending_tracers.push((
            tf.translation + fwd * 0.8,
            anchor + Vec3::Y * 0.4,
            width_scale,
            life_scale,
        ));
    }

    // --- local footstep/slide dust (sprint or sliding, grounded) ---
    let hspeed = Vec3::new(local.state.vel.x, 0.0, local.state.vel.z).length();
    let sliding = local.state.move_state == MoveState::Sliding;
    if local.state.alive
        && local.state.grounded
        && (sliding || (local.state.move_state == MoveState::Sprint && hspeed > 4.5))
    {
        state.dust_timer -= dt;
        if state.dust_timer <= 0.0 {
            state.dust_timer = if sliding { 0.07 } else { 0.16 };
            let feet = local.state.pos + Vec3::Y * 0.08;
            let n = scaled_count(if sliding { 3 } else { 2 }, density);
            emit_burst(
                &mut pool,
                &mut state,
                &mut mesh_mats,
                feet,
                ParticleKind::Dust,
                n,
                0.55,
                1.0,
            );
        }
    } else {
        state.dust_timer = 0.0;
    }

    // --- grapple attach edge spark (also catches predicted attach) ---
    let attached = local.state.grapple.phase == GrapplePhase::Attached;
    if attached && !state.was_grapple_attached {
        emit_burst(
            &mut pool,
            &mut state,
            &mut mesh_mats,
            local.state.grapple.anchor,
            ParticleKind::Spark,
            scaled_count(8, density),
            2.6,
            1.0,
        );
    }
    state.was_grapple_attached = attached;

    // --- step particles (fixed pool, round-robin recycle) ---
    for p in pool.particles.iter_mut() {
        if !p.active {
            continue;
        }
        p.age += dt;
        if p.age >= p.life {
            p.active = false;
            if let Ok(mut v) = visibility.get_mut(p.entity) {
                *v = Visibility::Hidden;
            }
            continue;
        }
        let (grav, drag, grow, _) = p.kind.params();
        p.vel.y -= grav * dt;
        p.vel *= (-drag * dt).exp();
        p.pos += p.vel * dt;
        let t = p.age / p.life;
        let fade = (1.0 - t).clamp(0.0, 1.0);
        let s = if grow > 1.0 {
            // Dust and muzzle smoke: eased swell to grow x by mid-life
            // (cubic smoothstep with zero slope at spawn and at the mid-life
            // join), then shrink away.
            particle_swell_size_eased(p.size, t, grow)
        } else {
            p.size * fade.powf(0.4).max(0.05)
        };
        // Fresh sparks, ejected casings, flying voxel chips, kicked-up dust
        // puffs and muzzle-smoke wisps each layer a brief one-shot eased
        // quadratic spawn scale pop (ease-out with zero slope at the window
        // end) on top of their unchanged shrink (or swell-then-shrink) curve.
        let spawn_pop = match p.kind {
            ParticleKind::Spark => spark_spawn_pop_eased(p.age),
            ParticleKind::Casing => casing_spawn_pop_eased(p.age),
            ParticleKind::ImpactChip | ParticleKind::DeathChip => chip_spawn_pop_eased(p.age),
            ParticleKind::Dust => dust_spawn_pop_eased(p.age),
            ParticleKind::MuzzleSmoke => muzzle_smoke_spawn_pop_eased(p.age),
        };
        if let Ok((mut tf, _)) = transforms.get_mut(p.entity) {
            tf.translation = p.pos;
            // Ejected casings, muzzle-smoke wisps, impact/death voxel chips and
            // dust puffs ease off their tumble spin over life along the eased
            // cubic cumulative curves (`t^2 * (2 - t)` hold-early, shed-late)
            // with smoothstep instantaneous spin rates and zero rate slope at
            // spawn and expiry, so brass slows smoothly into a weightier roll,
            // fresh smoke calms as it rises, flying debris settles as it falls
            // and dust puffs settle as they swell and fade; fresh sparks',
            // casings', chips', dust puffs' and muzzle-smoke wisps' eased
            // quadratic spawn pops ride on their shrink (or swell-then-shrink)
            // curves, while sparks keep constant-rate tumble.
            let tumble_age = match p.kind {
                ParticleKind::Casing => p.age * casing_tumble_angle_scale_eased(p.age / p.life),
                ParticleKind::MuzzleSmoke => {
                    p.age * muzzle_smoke_tumble_angle_scale_eased(p.age / p.life)
                }
                ParticleKind::ImpactChip | ParticleKind::DeathChip => {
                    p.age * chip_tumble_angle_scale_eased(p.age / p.life)
                }
                ParticleKind::Dust => p.age * dust_tumble_angle_scale_eased(p.age / p.life),
                _ => p.age,
            };
            tf.rotation = Quat::from_euler(
                bevy::math::EulerRot::YXZ,
                p.spin.x * tumble_age,
                p.spin.y * tumble_age,
                p.spin.z * tumble_age,
            );
            tf.scale = Vec3::splat((s * spawn_pop).max(0.004));
        }
        if let Ok(mut v) = visibility.get_mut(p.entity) {
            *v = Visibility::Visible;
        }
    }

    // --- hit pops: expand gently, shrink out via the cubic smoothstep time
    // warp in hit_pop_scale_eased (zero slope at placement, peak centered near
    // mid-life, settles into the 0.05 floor near expiry; same endpoints,
    // midpoint and kill boost as the legacy linear curve) ---
    for hp in pool.hit_pops.iter_mut() {
        if !hp.active {
            continue;
        }
        hp.age += dt;
        let life = hit_pop_life(hp.killed) * sanitize_hit_pop_life_scale(hp.life_scale);
        if hp.age >= life {
            hp.active = false;
            if let Ok(mut v) = visibility.get_mut(hp.entity) {
                *v = Visibility::Hidden;
            }
            continue;
        }
        let t = hp.age / life;
        let pop_scale = sanitize_impact_scale(hp.size_scale);
        let s = hit_pop_scale_eased(hp.killed, t) * pop_scale;
        if let Ok((mut tf, _)) = transforms.get_mut(hp.entity) {
            tf.translation = hp.pos;
            let (yaw, pitch) = hit_pop_spin_rates(hp.killed);
            let spin = sanitize_impact_scale(hp.spin_scale);
            let angle_t = t * hit_pop_tumble_angle_scale_eased(t);
            tf.rotation = Quat::from_euler(
                bevy::math::EulerRot::YXZ,
                angle_t * yaw * spin,
                angle_t * pitch * spin,
                0.0,
            );
            tf.scale = Vec3::splat(s.max(0.01));
        }
        if let Ok(mut v) = visibility.get_mut(hp.entity) {
            *v = Visibility::Visible;
        }
    }

    // --- scorch decals: brief eased quadratic spawn pop settle plus an eased
    // in-plane spawn twist about the surface normal, hold full size, then
    // melt away on an eased curve and hide ---
    for d in pool.decals.iter_mut() {
        if !d.active {
            continue;
        }
        d.age += dt;
        let s = decal_fade_scale_scaled_eased(d.age, d.life_scale);
        if s <= 0.0 {
            d.active = false;
            if let Ok(mut v) = visibility.get_mut(d.entity) {
                *v = Visibility::Hidden;
            }
            continue;
        }
        if let Ok((mut tf, _)) = transforms.get_mut(d.entity) {
            tf.scale = Vec3::splat(d.base_scale * s * decal_spawn_pop_eased(d.age));
            tf.rotation = d.base_rot * Quat::from_rotation_y(decal_spawn_spin_eased(d.age));
        }
    }

    // --- muzzle flash quads on the viewmodel layer ---
    update_muzzle(
        &pool,
        &local,
        cam_tf,
        &mut transforms,
        &mut visibility,
        &state,
        time.elapsed_secs(),
    );
}

fn update_muzzle(
    pool: &VfxPool,
    local: &LocalPlayer,
    cam_tf: Option<Transform>,
    transforms: &mut Query<(&mut Transform, Option<&WorldCamera>)>,
    visibility: &mut Query<&mut Visibility>,
    state: &VfxState,
    now: f32,
) {
    let lit = local.muzzle_timer > 0.0 && local.state.alive;
    let Some(tf) = cam_tf else {
        for e in &pool.muzzle {
            if let Ok(mut v) = visibility.get_mut(*e) {
                *v = Visibility::Hidden;
            }
        }
        return;
    };
    let fwd = tf.rotation.mul_vec3(Vec3::NEG_Z);
    let right = tf.rotation.mul_vec3(Vec3::X);
    let up = tf.rotation.mul_vec3(Vec3::Y);
    // Same anchor family as game::update_viewmodel (right .28 / down .24 /
    // fwd .55) + barrel extension, so the quad sits at the barrel tip in
    // the FOV-55 pass. The PointLight stays in game.rs (layers 0+1).
    // Past the barrel end (~1.1 fwd in viewmodel space): at 0.98-1.05 the
    // quads sat inside the barrel cube and were depth-occluded (verified
    // by screenshot: visible at 0.98 when oversized, gone when shrunk).
    let tip = tf.translation + right * 0.28 - up * 0.16 + fwd * 1.32;
    let t = (local.muzzle_timer / muzzle_flash_life_s(&local.weapon.id)).clamp(0.0, 1.0);
    // Deterministic per-flash jitter from the frame counter at fire time:
    // spin the cross by an angle that varies with recent frames.
    let spin = (state.frame.wrapping_mul(37) % 360) as f32 * 0.01;
    // Eased flicker: cubic smoothstep curve lingers at crest/trough with zero
    // slope and snaps faster through crossings; legacy raw helper is unchanged.
    let flicker = muzzle_flash_flicker_eased(now);
    // Eased quadratic size settle: same shot-time peak and expiry floor as
    // the legacy linear curve, shrinking faster right after the shot and
    // feathering into the floor with zero slope at expiry.
    let s = muzzle_flash_size_eased(t, &local.weapon.id) * flicker * if lit { 1.0 } else { 0.0 };
    for (i, e) in pool.muzzle.iter().enumerate() {
        if let Ok(mut v) = visibility.get_mut(*e) {
            *v = if lit {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
        if !lit {
            continue;
        }
        if let Ok((mut m, _)) = transforms.get_mut(*e) {
            m.translation = tip + fwd * (i as f32 * 0.03);
            m.rotation = tf.rotation
                * Quat::from_euler(
                    bevy::math::EulerRot::ZXY,
                    0.0,
                    0.0,
                    spin + i as f32 * std::f32::consts::FRAC_PI_2,
                );
            m.scale = match i {
                0 => Vec3::new(s * 1.7, s * 0.6, 0.012),
                1 => Vec3::new(s * 0.6, s * 1.7, 0.012),
                _ => Vec3::splat(s * 0.6),
            };
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_event(
    ev: &VfxEvent,
    density: f32,
    pool: &mut VfxPool,
    state: &mut VfxState,
    mesh_mats: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
    transforms: &mut Query<(&mut Transform, Option<&WorldCamera>)>,
    visibility: &mut Query<&mut Visibility>,
) {
    match *ev {
        VfxEvent::ImpactBurst {
            pos,
            on_player,
            size_scale,
        } => {
            let scale = sanitize_impact_scale(size_scale);
            let chips = scaled_count(impact_chip_count_for(on_player, scale), density);
            emit_burst(
                pool,
                state,
                mesh_mats,
                pos,
                ParticleKind::ImpactChip,
                chips,
                2.6 * scale,
                scale,
            );
            let dust = scaled_count(3, density);
            emit_burst(
                pool,
                state,
                mesh_mats,
                pos,
                ParticleKind::Dust,
                dust,
                impact_dust_speed(size_scale),
                impact_dust_scale(size_scale),
            );
        }
        VfxEvent::HitPop {
            pos,
            killed,
            size_scale,
            life_scale,
            spin_scale,
        } => {
            let scale = sanitize_impact_scale(size_scale);
            if pos != Vec3::ZERO {
                fire_hit_pop(pool, pos, killed, scale, life_scale, spin_scale);
            }
            let sparks = scaled_count(hit_pop_spark_count_for(killed, scale), density);
            emit_burst(
                pool,
                state,
                mesh_mats,
                pos,
                ParticleKind::Spark,
                sparks,
                hit_pop_spark_speed(killed) * scale,
                scale,
            );
        }
        VfxEvent::DeathPuff { pos } => {
            let chips = scaled_count(12, density);
            emit_burst(
                pool,
                state,
                mesh_mats,
                pos,
                ParticleKind::DeathChip,
                chips,
                2.4,
                1.0,
            );
            let dust = scaled_count(10, density);
            emit_burst(
                pool,
                state,
                mesh_mats,
                pos,
                ParticleKind::Dust,
                dust,
                1.1,
                1.0,
            );
        }
        VfxEvent::DustPuff {
            pos,
            count,
            size_scale,
        } => {
            let n = scaled_count(count, density);
            emit_burst(
                pool,
                state,
                mesh_mats,
                pos,
                ParticleKind::Dust,
                n,
                0.6,
                size_scale,
            );
        }
        VfxEvent::GrappleSpark { pos } => {
            let n = scaled_count(8, density);
            emit_burst(
                pool,
                state,
                mesh_mats,
                pos,
                ParticleKind::Spark,
                n,
                2.6,
                1.0,
            );
        }
        VfxEvent::Casing {
            pos,
            vel,
            size_scale,
            life_scale,
        } => {
            // Exactly ONE casing per shot at every quality preset: casings
            // are deliberately NOT scaled by `vfx_density` (a missing shell
            // on Low would read as a bug, not as reduced juice). Only the
            // initial mesh size, tumble spin and lifetime follow the
            // per-weapon multipliers.
            let scale = sanitize_impact_scale(size_scale);
            emit_casing(pool, mesh_mats, pos, vel, scale, life_scale);
        }
        VfxEvent::ImpactDecal {
            pos,
            normal,
            size_scale,
            life_scale,
        } => {
            // Exactly ONE decal per world hit at every quality preset:
            // scorch marks are deliberately NOT scaled by `vfx_density`.
            // One RNG draw pair per decal: random in-plane spin (0..TAU) and
            // size jitter 0..1 (mapped by `decal_size` to 0.85x..1.15x), so
            // repeated hits on the same wall do not look stamped. The
            // per-weapon size scale multiplies that jittered base size, and
            // the per-weapon life scale stretches/shrinks its hold and fade
            // windows together.
            let spin = state.range(0.0, std::f32::consts::TAU);
            let jitter = state.rand();
            place_decal(
                pool, transforms, visibility, pos, normal, spin, jitter, size_scale, life_scale,
            );
        }
        VfxEvent::MuzzleSmoke {
            pos,
            size_scale,
            life_scale,
        } => {
            // Exactly ONE wisp per local shot at every quality preset, like
            // casings: the gun smoke is deliberately NOT scaled by
            // `vfx_density` (a missing wisp on Low would read as a bug).
            // Only its initial size, plume velocity (rise/drift) and
            // lifetime follow the per-weapon multipliers; spin stays uniform.
            emit_muzzle_smoke(pool, state, mesh_mats, pos, size_scale, life_scale);
        }
    }
}

/// Claim the next round-robin decal slot and place its pre-spawned entity
/// on the surface hit `(pos, normal)`, spun by `spin` radians in-plane and
/// sized by `decal_size(jitter01) * size_scale`. One decal per world hit,
/// never density-scaled; the per-weapon `size_scale` is sanitized at entry
/// (non-finite falls back to 1.0, finite values clamp to `[0.5, 1.5]`; see
/// [`sanitize_impact_scale`]) so direct callers cannot inject NaN into the
/// pooled slot's transform scale, and multiplies the jittered base size.
/// `life_scale` is the per-weapon lifetime multiplier, sanitized the same way
/// (see [`decal_life_scale`] / [`sanitize_impact_scale`]) and stored on the
/// slot so [`decal_fade_scale_scaled_eased`] stretches both the hold and fade
/// windows together. Fade still melts from the stored `base_scale`, and the
/// fresh mark plays the one-shot eased quadratic spawn pop via
/// [`decal_spawn_pop_eased`]`(age)` (peak `1.25x` at placement settling to
/// `1.0x` over [`DECAL_SPAWN_POP_S`]). The initial rotation starts at the
/// full in-plane spawn twist
/// (`rotation * Quat::from_rotation_y(decal_spawn_spin_eased(0.0))`) and the
/// resting `rotation` is stored as the slot's `base_rot` so the decal loop
/// can ease the twist back to rest via [`decal_spawn_spin_eased`] (cubic
/// smoothstep residual with zero slope at both placement and window end).
/// No
/// spawn/despawn: only mutates the pooled entity's Transform and Visibility.
#[allow(clippy::too_many_arguments)]
fn place_decal(
    pool: &mut VfxPool,
    transforms: &mut Query<(&mut Transform, Option<&WorldCamera>)>,
    visibility: &mut Query<&mut Visibility>,
    pos: Vec3,
    normal: Vec3,
    spin: f32,
    jitter01: f32,
    size_scale: f32,
    life_scale: f32,
) {
    if pool.decals.is_empty() {
        return;
    }
    let scale = sanitize_impact_scale(size_scale);
    let life_scale = sanitize_impact_scale(life_scale);
    let slot = pool.next_decal % pool.decals.len();
    pool.next_decal = decal_next_slot(slot);
    let Some(slot_decal) = pool.decals.get(slot).copied() else {
        return;
    };
    let entity = slot_decal.entity;
    let (translation, _) = decal_placement(pos, normal);
    let rotation = decal_orientation(normal, spin);
    let size = decal_size(jitter01) * scale;
    if let Ok((mut tf, _)) = transforms.get_mut(entity) {
        tf.translation = translation;
        tf.rotation = rotation * Quat::from_rotation_y(decal_spawn_spin_eased(0.0));
        tf.scale = Vec3::splat(size);
    }
    if let Ok(mut v) = visibility.get_mut(entity) {
        *v = Visibility::Visible;
    }
    pool.decals[slot] = Decal {
        entity,
        base_scale: size,
        age: 0.0,
        active: true,
        life_scale,
        base_rot: rotation,
    };
}

/// Activate a pooled hit-confirm pop at `pos`. `size_scale` is the per-weapon
/// pop multiplier and is sanitized here (non-finite falls back to 1.0, finite
/// values clamp to `[0.5, 1.5]`; see [`sanitize_impact_scale`]) so direct
/// callers cannot inject NaN into the pooled slot's transform scale.
/// `life_scale` is the per-weapon lifetime multiplier and is sanitized the
/// same way (see [`sanitize_hit_pop_life_scale`]) before it scales
/// [`hit_pop_life`] at use. `spin_scale` is the per-weapon tumble-spin
/// multiplier and is sanitized the same way (see [`sanitize_impact_scale`])
/// before it scales both axes of [`hit_pop_spin_rates`] at use. The
/// [`hit_pop_scale_eased`] curve is used by the runtime; the stored size
/// scale multiplies the diamond's final size.
fn fire_hit_pop(
    pool: &mut VfxPool,
    pos: Vec3,
    killed: bool,
    size_scale: f32,
    life_scale: f32,
    spin_scale: f32,
) {
    if pool.hit_pops.is_empty() {
        return;
    }
    let size_scale = sanitize_impact_scale(size_scale);
    let life_scale = sanitize_hit_pop_life_scale(life_scale);
    let spin_scale = sanitize_impact_scale(spin_scale);
    // Round-robin over the 4 slots: track via a static-ish scan for the
    // oldest inactive/first slot (cheap, 4 entries, no extra state).
    let idx = pool
        .hit_pops
        .iter()
        .position(|h| !h.active)
        .unwrap_or_else(|| {
            pool.hit_pops
                .iter()
                .enumerate()
                .max_by(|a, b| {
                    a.1.age
                        .partial_cmp(&b.1.age)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0)
        });
    pool.hit_pops[idx] = HitPop {
        entity: pool.hit_pops[idx].entity,
        pos,
        age: 0.0,
        killed,
        active: true,
        size_scale,
        life_scale,
        spin_scale,
    };
}

/// Claim the next round-robin particle slot, (re)initialise it and swap in
/// the pre-made material for `kind`. Shared by burst emission and the
/// single-casing path so both recycle the fixed pool identically.
#[allow(clippy::too_many_arguments)]
fn emit_particle(
    pool: &mut VfxPool,
    mesh_mats: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
    kind: ParticleKind,
    pos: Vec3,
    vel: Vec3,
    life: f32,
    size: f32,
    spin: Vec3,
) {
    if pool.particles.is_empty() || kind.idx() >= pool.materials.len() {
        return;
    }
    let idx = pool.next % pool.particles.len();
    pool.next = pool.next.wrapping_add(1);
    let entity = pool.particles[idx].entity;
    pool.particles[idx] = Particle {
        entity,
        pos,
        vel,
        age: 0.0,
        life,
        size,
        spin,
        kind,
        active: true,
        active_count: pool.particles[idx].active_count + 1,
    };
    if let Ok(mut m) = mesh_mats.get_mut(entity) {
        *m = MeshMaterial3d(pool.materials[kind.idx()].clone());
    }
    if let Some(total) = pool.spawned_totals.get_mut(kind.idx()) {
        *total = total.saturating_add(1);
    }
}

/// Emit one brass casing with the caller's exact eject velocity (no RNG
/// jitter) and a deterministic per-weapon tumble. One casing per shot, never
/// density-scaled: `size_scale` is the per-weapon casing multiplier
/// (sanitized at entry through [`sanitize_impact_scale`]: non-finite falls
/// back to 1.0, finite values clamp to `[0.5, 1.5]`) and scales both the
/// initial casing mesh size (`base_size * scale`) and the initial tumble
/// spin vector ([`casing_spin_scaled`]), so heavy brass is bigger and spins
/// faster while the SMG's is smaller and gentler; `life_scale` is the
/// per-weapon lifetime multiplier (sanitized the same way) applied to
/// [`CASING_LIFETIME_S`] so heavy guns' brass lingers a little longer and
/// the SMG's clears faster, while ejection stays identical across weapons.
fn emit_casing(
    pool: &mut VfxPool,
    mesh_mats: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
    pos: Vec3,
    vel: Vec3,
    size_scale: f32,
    life_scale: f32,
) {
    let (_, _, _, base_size) = ParticleKind::Casing.params();
    let scale = sanitize_impact_scale(size_scale);
    let life = CASING_LIFETIME_S * sanitize_impact_scale(life_scale);
    emit_particle(
        pool,
        mesh_mats,
        ParticleKind::Casing,
        pos,
        vel,
        life,
        base_size * scale,
        casing_spin_scaled(scale),
    );
}

/// Emit one warm muzzle-smoke wisp with a gentle upward rise, slight random
/// lateral drift, a short per-weapon life and a slightly oversized start so
/// it swells and clears faster than terrain dust. `size_scale` is the
/// per-weapon size multiplier (sanitized: non-finite falls back to 1.0 and
/// finite values clamp to `[0.5, 1.5]`) applied to the initial size and,
/// through [`muzzle_smoke_plume_velocity`], to the sampled rise and lateral
/// drift velocity; `life_scale` is the per-weapon lifetime multiplier
/// (sanitized the same way through [`sanitize_impact_scale`]) applied only
/// to [`MUZZLE_SMOKE_LIFE_S`]. The sampled tumble spin also scales per
/// weapon through [`muzzle_smoke_spin_scaled`] with the same sanitised
/// size scale (heavy guns roll a little more, SMG less, rifle/unknown
/// unchanged).
fn emit_muzzle_smoke(
    pool: &mut VfxPool,
    state: &mut VfxState,
    mesh_mats: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
    pos: Vec3,
    size_scale: f32,
    life_scale: f32,
) {
    let (_, _, _, base_size) = ParticleKind::MuzzleSmoke.params();
    let scale = if size_scale.is_finite() {
        size_scale.clamp(0.5, 1.5)
    } else {
        1.0
    };
    let life = MUZZLE_SMOKE_LIFE_S * sanitize_impact_scale(life_scale);
    let vel = Vec3::new(
        state.range(-MUZZLE_SMOKE_DRIFT, MUZZLE_SMOKE_DRIFT),
        MUZZLE_SMOKE_RISE,
        state.range(-MUZZLE_SMOKE_DRIFT, MUZZLE_SMOKE_DRIFT),
    );
    let vel = muzzle_smoke_plume_velocity(vel, size_scale);
    let spin = Vec3::new(
        state.range(-MUZZLE_SMOKE_SPIN, MUZZLE_SMOKE_SPIN),
        state.range(-MUZZLE_SMOKE_SPIN, MUZZLE_SMOKE_SPIN),
        state.range(-MUZZLE_SMOKE_SPIN, MUZZLE_SMOKE_SPIN),
    );
    let spin = muzzle_smoke_spin_scaled(spin, size_scale);
    emit_particle(
        pool,
        mesh_mats,
        ParticleKind::MuzzleSmoke,
        pos,
        vel,
        life,
        base_size * MUZZLE_SMOKE_INITIAL_SIZE_SCALE * scale,
        spin,
    );
}

/// Emit `count` pooled particles of `kind` around `center` at `speed`
/// (m/s, before per-particle jitter). `size_scale` multiplies the base
/// particle size only (sanitized via [`sanitize_impact_scale`]: non-finite
/// falls back to 1.0, finite clamps to `[0.5, 1.5]`); counts, lifetimes,
/// speed jitter and spin are unchanged, so callers that do not vary size
/// pass 1.0.
#[allow(clippy::too_many_arguments)] // flat burst params read clearly at every call site
fn emit_burst(
    pool: &mut VfxPool,
    state: &mut VfxState,
    mesh_mats: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
    center: Vec3,
    kind: ParticleKind,
    count: u32,
    speed: f32,
    size_scale: f32,
) {
    if pool.particles.is_empty() || pool.materials.is_empty() {
        return;
    }
    let scale = sanitize_impact_scale(size_scale);
    let (_, _, _, base_size) = kind.params();
    let life_range = match kind {
        ParticleKind::ImpactChip => (0.25, 0.5),
        ParticleKind::Dust => (0.45, 0.9),
        ParticleKind::Spark => (0.15, 0.35),
        ParticleKind::DeathChip => (0.4, 0.8),
        // Casings and muzzle smoke are emitted one-by-one via `emit_casing`
        // / `emit_muzzle_smoke`, never in bursts.
        ParticleKind::Casing | ParticleKind::MuzzleSmoke => {
            (MUZZLE_SMOKE_LIFE_S, MUZZLE_SMOKE_LIFE_S)
        }
    };
    for _ in 0..count {
        let dir = state.dir_sphere();
        let vel = dir * speed * state.range(0.35, 1.15)
            + match kind {
                ParticleKind::ImpactChip | ParticleKind::DeathChip => Vec3::Y * 0.8,
                ParticleKind::Dust => Vec3::Y * 0.35,
                ParticleKind::Spark | ParticleKind::Casing | ParticleKind::MuzzleSmoke => {
                    Vec3::ZERO
                }
            };
        let pos = center + dir * state.range(0.0, 0.08);
        let life = state.range(life_range.0, life_range.1);
        let size = base_size * scale * state.range(0.7, 1.5);
        let spin = Vec3::new(
            state.range(-6.0, 6.0),
            state.range(-6.0, 6.0),
            state.range(-6.0, 6.0),
        );
        emit_particle(pool, mesh_mats, kind, pos, vel, life, size, spin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn landing_dust_count_scales_from_fall_speed() {
        // Gentler than the threshold (walk-off steps, stairs) or rising.
        assert_eq!(landing_dust_count(0.0), 0);
        assert_eq!(landing_dust_count(3.0), 0);
        assert_eq!(landing_dust_count(-3.9), 0);
        // At the threshold, rounded up into the minimum count.
        assert_eq!(landing_dust_count(-4.0), 5);
        // Typical jump landing (~-5 m/s).
        assert_eq!(landing_dust_count(-5.0), 5);
        // Harder falls give strictly more dust, capped at 10.
        assert!(landing_dust_count(-7.0) > landing_dust_count(-5.0));
        assert!(landing_dust_count(-9.0) > landing_dust_count(-7.0));
        assert_eq!(landing_dust_count(-9.5), 10);
        assert_eq!(landing_dust_count(-40.0), 10);
        // Non-finite input never emits.
        assert_eq!(landing_dust_count(f32::NAN), 0);
        assert_eq!(landing_dust_count(f32::INFINITY), 0);
        assert_eq!(landing_dust_count(f32::NEG_INFINITY), 0);
    }

    #[test]
    fn footstep_dust_count_walk_and_sprint() {
        assert_eq!(footstep_dust_count(false), 2);
        assert_eq!(footstep_dust_count(true), 4);
    }

    #[test]
    fn footstep_dust_scale_lifts_sprint_puffs() {
        // Walk strides stay on the neutral 1.0 exactly.
        assert_eq!(footstep_dust_scale(false), 1.0);
        // Sprint strides get the documented 1.2 size bump.
        assert!((footstep_dust_scale(true) - FOOTSTEP_SPRINT_DUST_SCALE).abs() < 1e-6);
        assert!((footstep_dust_scale(true) - 1.2).abs() < 1e-6);
        let sprint = FOOTSTEP_SPRINT_DUST_SCALE;
        let walk = 1.0_f32;
        assert!(sprint.is_finite());
        assert!(walk.is_finite());
        assert!(sprint > 1.0 && sprint < 1.5);
        assert!(sprint <= 1.5);
        // Emit-time sanitization preserves both scales untouched.
        assert!(
            (sanitize_impact_scale(footstep_dust_scale(true)) - footstep_dust_scale(true)).abs()
                < 1e-6
        );
        assert_eq!(sanitize_impact_scale(footstep_dust_scale(false)), 1.0);
        // Counts are unchanged by the size bump: 4 sprint vs 2 walk.
        assert_eq!(footstep_dust_count(false), 2);
        assert_eq!(footstep_dust_count(true), 4);
        // Deterministic.
        assert_eq!(footstep_dust_scale(true), footstep_dust_scale(true));
        assert_eq!(footstep_dust_scale(false), footstep_dust_scale(false));
    }

    #[test]
    fn footstep_dust_scaled_puff_preserves_count_and_scale() {
        let pos = Vec3::new(0.75, 1.0, -2.5);
        let mut q = VfxQueue::default();
        q.dust_puff_scaled(pos, footstep_dust_count(true), footstep_dust_scale(true));
        q.dust_puff_scaled(pos, footstep_dust_count(false), footstep_dust_scale(false));
        assert_eq!(q.events.len(), 2);
        match q.events[0] {
            VfxEvent::DustPuff {
                pos: p,
                count,
                size_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(count, 4);
                assert!((size_scale - 1.2).abs() < 1e-6);
                assert!(size_scale.is_finite());
            }
            other => panic!("expected DustPuff, got {other:?}"),
        }
        match q.events[1] {
            VfxEvent::DustPuff {
                pos: p,
                count,
                size_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(count, 2);
                assert_eq!(size_scale, 1.0);
                assert!(size_scale.is_finite());
            }
            other => panic!("expected DustPuff, got {other:?}"),
        }
    }

    #[test]
    fn landing_dust_scale_scales_from_fall_speed() {
        // Gentler than the threshold (walk-off steps, stairs, rising): the
        // neutral 1.0, matching landing_dust_count's zero-dust gating.
        assert_eq!(landing_dust_scale(0.0), 1.0);
        assert_eq!(landing_dust_scale(3.0), 1.0);
        assert_eq!(landing_dust_scale(-3.9), 1.0);
        // Non-finite input falls back to the neutral 1.0.
        assert_eq!(landing_dust_scale(f32::NAN), 1.0);
        assert_eq!(landing_dust_scale(f32::INFINITY), 1.0);
        assert_eq!(landing_dust_scale(f32::NEG_INFINITY), 1.0);
        // At the threshold: the minimum size multiplier (0.85).
        assert!((landing_dust_scale(-4.0) - LANDING_DUST_MIN_SCALE).abs() < 1e-5);
        assert!((landing_dust_scale(-4.0) - 0.85).abs() < 1e-5);
        // Typical jump landing (~-5 m/s): halfway from 0.85 to 1.45 = 0.925.
        assert!((landing_dust_scale(-5.0) - 0.925).abs() < 1e-5);
        // Full fall speed (12 m/s) reaches the max, faster falls saturate.
        assert!((landing_dust_scale(-12.0) - LANDING_DUST_MAX_SCALE).abs() < 1e-5);
        assert!((landing_dust_scale(-12.0) - 1.45).abs() < 1e-5);
        assert!((landing_dust_scale(-40.0) - LANDING_DUST_MAX_SCALE).abs() < 1e-5);
        // Sweep from gently falling to well past terminal speed: always
        // finite and in range, monotonic (non-decreasing) as the fall gets
        // harder, deterministic, and gated exactly like landing_dust_count.
        let mut prev_scale: Option<f32> = None;
        for i in 0..=120 {
            let prev_vy = -3.0 - (i as f32) * 0.1;
            let s = landing_dust_scale(prev_vy);
            assert!(s.is_finite(), "non-finite scale at prev_vy={prev_vy}");
            assert!(s >= LANDING_DUST_MIN_SCALE - 1e-5);
            assert!(s <= LANDING_DUST_MAX_SCALE + 1e-5);
            assert_eq!(s, landing_dust_scale(prev_vy), "not deterministic");
            if landing_dust_count(prev_vy) == 0 {
                assert_eq!(s, 1.0);
                // The neutral 1.0 above the threshold steps down to
                // LANDING_DUST_MIN_SCALE right at it; monotonicity applies
                // once below the threshold.
                prev_scale = None;
            } else {
                if let Some(prev) = prev_scale {
                    assert!(s >= prev - 1e-7, "scale decreased at prev_vy={prev_vy}");
                }
                prev_scale = Some(s);
            }
        }
        // The max/min stay inside sanitize_impact_scale's [0.5, 1.5] clamp
        // with room to spare, so emit time preserves the full range.
        let max_scale = LANDING_DUST_MAX_SCALE;
        let min_scale = LANDING_DUST_MIN_SCALE;
        assert!(min_scale > 0.5);
        assert!(max_scale <= 1.5);
    }

    #[test]
    fn landing_dust_scale_eased_settles_smoothly() {
        let min_vy = LANDING_DUST_MIN_VY;
        let full = LANDING_DUST_FULL_SPEED_MPS;
        let min_scale = LANDING_DUST_MIN_SCALE;
        let max_scale = LANDING_DUST_MAX_SCALE;
        assert!((min_vy + 4.0).abs() < 1e-6);
        assert!((full - 12.0).abs() < 1e-6);
        assert!((min_scale - 0.85).abs() < 1e-5);
        assert!((max_scale - 1.45).abs() < 1e-5);
        // Gating unchanged: non-finite and gentler-than-threshold speeds give
        // the neutral 1.0 exactly, matching landing_dust_count == 0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(landing_dust_scale_eased(bad), 1.0, "vy {bad}");
        }
        for gentle in [min_vy + 0.5, 0.0, 5.0] {
            assert_eq!(landing_dust_scale_eased(gentle), 1.0, "vy {gentle}");
            assert_eq!(landing_dust_count(gentle), 0, "vy {gentle}");
        }
        // Endpoints and smoothstep interior values (0.85 at -4 m/s, 1.45 at
        // -12 m/s, span 0.6 over the 8 m/s ramp).
        assert!((landing_dust_scale_eased(min_vy) - min_scale).abs() < 1e-5);
        assert!((landing_dust_scale_eased(-5.0) - 0.87578125).abs() < 1e-5);
        assert!((landing_dust_scale_eased(-6.0) - 0.94375).abs() < 1e-5);
        assert!((landing_dust_scale_eased(-8.0) - 1.15).abs() < 1e-5);
        assert!((landing_dust_scale_eased(-10.0) - 1.35625).abs() < 1e-5);
        assert!((landing_dust_scale_eased(-full) - max_scale).abs() < 1e-5);
        assert!((landing_dust_scale_eased(-40.0) - max_scale).abs() < 1e-5);
        // Zero slope at both thresholds: just inside the ramp the eased curve
        // stays very close to the endpoint values.
        assert!((landing_dust_scale_eased(min_vy - 0.01) - min_scale).abs() < 1e-4);
        assert!((landing_dust_scale_eased(-full + 0.01) - max_scale).abs() < 1e-4);
        // Sweep from gently falling to well past terminal speed: finite,
        // exact neutral above the threshold, bounded and non-decreasing as
        // the fall gets harder below it, and bit-deterministic.
        let mut prev_below: Option<f32> = None;
        for i in 0..=99 {
            let prev_vy = -3.0 - (i as f32) * 0.2;
            let s = landing_dust_scale_eased(prev_vy);
            assert!(s.is_finite(), "non-finite scale at prev_vy={prev_vy}");
            assert_eq!(
                s.to_bits(),
                landing_dust_scale_eased(prev_vy).to_bits(),
                "not deterministic at prev_vy={prev_vy}"
            );
            if prev_vy > min_vy {
                assert_eq!(s, 1.0, "ungated neutral at prev_vy={prev_vy}");
                prev_below = None;
            } else {
                assert!(s >= min_scale - 1e-5, "below min at prev_vy={prev_vy}");
                assert!(s <= max_scale + 1e-5, "above max at prev_vy={prev_vy}");
                if let Some(prev) = prev_below {
                    assert!(s >= prev - 1e-7, "scale decreased at prev_vy={prev_vy}");
                }
                prev_below = Some(s);
            }
        }
    }

    #[test]
    fn landing_dust_scale_eased_matches_legacy_at_ends_and_smoothsteps_interior() {
        let min_vy = LANDING_DUST_MIN_VY;
        let full = LANDING_DUST_FULL_SPEED_MPS;
        let min_scale = LANDING_DUST_MIN_SCALE;
        let max_scale = LANDING_DUST_MAX_SCALE;
        // Endpoints and guards match the legacy linear curve.
        for vy in [3.0f32, 0.0, -3.9, min_vy, -full, -40.0] {
            let eased = landing_dust_scale_eased(vy);
            let legacy = landing_dust_scale(vy);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "endpoint mismatch at vy={vy}: eased={eased} legacy={legacy}"
            );
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(landing_dust_scale_eased(bad), 1.0, "vy {bad}");
            assert_eq!(landing_dust_scale(bad), 1.0, "vy {bad}");
        }
        // Midpoint preserved (-8 m/s, t=0.5, s=0.5).
        let mid_vy = 0.5 * (min_vy - full);
        assert!((mid_vy + 8.0).abs() < 1e-6);
        assert!((landing_dust_scale_eased(-8.0) - landing_dust_scale(-8.0)).abs() < 1e-5);
        // Gentle quarter (-6 m/s, t=0.25): eased softens below legacy.
        let quarter_vy = -6.0;
        let quarter_eased = landing_dust_scale_eased(quarter_vy);
        let quarter_legacy = landing_dust_scale(quarter_vy);
        assert!(quarter_eased <= quarter_legacy - 1e-3);
        assert!(quarter_eased >= min_scale - 1e-5);
        // Hard three-quarter (-10 m/s, t=0.75): eased ramps above legacy.
        let three_quarter_vy = -10.0;
        let three_quarter_eased = landing_dust_scale_eased(three_quarter_vy);
        let three_quarter_legacy = landing_dust_scale(three_quarter_vy);
        assert!(three_quarter_eased >= three_quarter_legacy + 1e-3);
        assert!(three_quarter_eased <= max_scale + 1e-5);
        // Deterministic.
        assert_eq!(
            landing_dust_scale_eased(-7.3).to_bits(),
            landing_dust_scale_eased(-7.3).to_bits()
        );
    }

    #[test]
    fn dust_puff_queues_one_event_with_pos_and_count() {
        let mut q = VfxQueue::default();
        let pos = Vec3::new(1.5, 2.0, -3.25);
        q.dust_puff(pos, 7);
        assert_eq!(q.events.len(), 1);
        match q.events[0] {
            VfxEvent::DustPuff {
                pos: p,
                count,
                size_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(count, 7);
                assert_eq!(size_scale, 1.0);
            }
            other => panic!("expected DustPuff, got {other:?}"),
        }
    }

    #[test]
    fn dust_puff_scaled_queues_size_scale_and_legacy_defaults_to_one() {
        let pos = Vec3::new(-0.5, 4.0, 2.25);
        let mut q = VfxQueue::default();
        q.dust_puff(pos, 7);
        q.dust_puff_scaled(pos, 5, 1.45);
        q.dust_puff_scaled(pos, 5, f32::NAN);
        assert_eq!(q.events.len(), 3);
        match q.events[0] {
            VfxEvent::DustPuff {
                pos: p,
                count,
                size_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(count, 7);
                assert_eq!(size_scale, 1.0);
            }
            other => panic!("expected DustPuff, got {other:?}"),
        }
        match q.events[1] {
            VfxEvent::DustPuff {
                pos: p,
                count,
                size_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(count, 5);
                assert_eq!(size_scale, 1.45);
            }
            other => panic!("expected DustPuff, got {other:?}"),
        }
        // The queue stores the raw scale; sanitization happens at emit time
        // in emit_burst via sanitize_impact_scale.
        match q.events[2] {
            VfxEvent::DustPuff {
                pos: p,
                count,
                size_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(count, 5);
                assert!(size_scale.is_nan());
            }
            other => panic!("expected DustPuff, got {other:?}"),
        }
        // Max landing-dust scale survives emit-time sanitization untouched.
        assert!(
            (sanitize_impact_scale(landing_dust_scale(-12.0)) - landing_dust_scale(-12.0)).abs()
                < 1e-6
        );
    }

    #[test]
    fn density_scaling_floors_at_one() {
        assert_eq!(scaled_count(8, 0.5), 4);
        assert_eq!(scaled_count(8, 0.75), 6);
        assert_eq!(scaled_count(8, 1.0), 8);
        assert_eq!(scaled_count(2, 0.5), 1);
        assert_eq!(scaled_count(1, 0.0), 1);
    }

    fn test_vfx_state(env_override: Option<f32>) -> VfxState {
        // Explicit override so the test never depends on BR_VFX_DENSITY.
        VfxState {
            density_override: env_override,
            ..Default::default()
        }
    }

    #[test]
    fn density_layers_user_choice_over_preset_and_under_env() {
        let state = test_vfx_state(None);
        // No preset and Auto (None): legacy 1.0 default.
        assert_eq!(density(None, &state, None), 1.0);
        // User Settings multiplier (50% / 75% / 100%) applies and clamps.
        assert_eq!(density(None, &state, Some(0.5)), 0.5);
        assert_eq!(density(None, &state, Some(0.75)), 0.75);
        assert_eq!(density(None, &state, Some(2.0)), 1.0);
        assert_eq!(density(None, &state, Some(-1.0)), 0.0);
        // Non-finite user multiplier falls back to the default path.
        assert_eq!(density(None, &state, Some(f32::NAN)), 1.0);
        assert_eq!(density(None, &state, Some(f32::INFINITY)), 1.0);
        // Auto (None) follows the active quality preset table.
        let low = QualitySettings {
            preset: shared::config::QualityPreset::Low,
            ..Default::default()
        };
        assert_eq!(density(Some(&low), &state, None), 0.5);
        // Explicit user choice overrides the preset.
        assert_eq!(density(Some(&low), &state, Some(1.0)), 1.0);
        assert_eq!(density(Some(&low), &state, Some(0.75)), 0.75);
        // Env override (screenshots/benches) wins over user + preset.
        let env_state = test_vfx_state(Some(0.25));
        assert_eq!(density(Some(&low), &env_state, Some(1.0)), 0.25);
        // Non-finite env override is ignored and the user choice applies.
        let bad_env = test_vfx_state(Some(f32::NAN));
        assert_eq!(density(None, &bad_env, Some(0.75)), 0.75);
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time VFX_ENTITY_CAP bound is the test's intent
    fn pool_cap_is_hard() {
        assert_eq!(VFX_ENTITY_CAP, 192 + 4 + 3 + 48 + 32);
        assert!(VFX_ENTITY_CAP < 320);
    }

    #[test]
    fn rng_is_deterministic_and_bounded() {
        let mut a = VfxState::default();
        let mut b = VfxState::default();
        for _ in 0..100 {
            let (x, y) = (a.rand(), b.rand());
            assert_eq!(x, y);
            assert!((0.0..=1.0).contains(&x));
        }
    }

    #[test]
    fn casing_kind_has_own_slot_and_sane_params() {
        assert_eq!(ParticleKind::Casing.idx(), 4);
        let others = [
            ParticleKind::ImpactChip,
            ParticleKind::Dust,
            ParticleKind::Spark,
            ParticleKind::DeathChip,
        ];
        for other in others {
            assert_ne!(ParticleKind::Casing, other);
            assert_ne!(ParticleKind::Casing.idx(), other.idx());
        }
        let (grav, drag, grow, size) = ParticleKind::Casing.params();
        assert!(grav.is_finite() && drag.is_finite() && grow.is_finite() && size.is_finite());
        assert!(grav > 0.0, "casings must fall under gravity");
        assert!(drag >= 0.0);
        assert!(
            (0.01..0.05).contains(&size),
            "base size {size} out of range"
        );
        assert!(CASING_LIFETIME_S.is_finite() && CASING_LIFETIME_S > 0.1);
    }

    #[test]
    fn casing_eject_forward_aim_kicks_right_up_and_slightly_back() {
        let (off, vel) = casing_eject(Vec3::NEG_Z);
        // Velocity: right-dominant (+X), positive up (+Y), slight backward (+Z).
        assert!(vel.x > 0.0 && vel.x > vel.y.abs() && vel.x > vel.z.abs());
        assert!(vel.y > 0.0);
        assert!(vel.z > 0.0 && vel.z < vel.x);
        // Offset sits muzzle-right, below the sight line, ahead of the eye.
        assert!(off.x > 0.0, "offset should be to the right: {off}");
        assert!(off.y < 0.0, "offset should be below the aim line: {off}");
        assert!(off.z < 0.0, "offset should be ahead (toward -Z): {off}");
        // Exact formula for the canonical -Z forward basis.
        assert!((off - Vec3::new(0.22, -0.16, -0.45)).length() < 1e-5);
        assert!((vel - Vec3::new(3.2, 1.9, 0.5)).length() < 1e-5);
    }

    #[test]
    fn casing_eject_is_finite_for_degenerate_and_arbitrary_aims() {
        let aims = [
            Vec3::ZERO,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::NAN,
            Vec3::new(f32::INFINITY, 0.0, 0.0),
            Vec3::new(f32::NEG_INFINITY, 1.0, 0.0),
            Vec3::new(1e-30, 0.0, 0.0),
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Z,
            Vec3::new(0.3, 0.8, -0.52),
            Vec3::new(-0.7, -0.2, 0.68),
            Vec3::new(0.0, 1e-7, -1.0),
            Vec3::new(0.0, -1.0, 1e-7),
        ];
        for aim in aims {
            let (off, vel) = casing_eject(aim);
            assert!(off.is_finite(), "offset not finite for aim {aim:?}: {off}");
            assert!(
                vel.is_finite(),
                "velocity not finite for aim {aim:?}: {vel}"
            );
            // Basis is orthonormal, so the eject speed magnitude is stable
            // regardless of aim: sqrt(3.2^2 + 1.9^2 + 0.5^2).
            let expected_speed = (3.2f32 * 3.2 + 1.9 * 1.9 + 0.5 * 0.5).sqrt();
            assert!(
                (vel.length() - expected_speed).abs() < 1e-3,
                "speed drift for aim {aim:?}: {}",
                vel.length()
            );
            let expected_offset = (0.22f32 * 0.22 + 0.16 * 0.16 + 0.45 * 0.45).sqrt();
            assert!(
                (off.length() - expected_offset).abs() < 1e-3,
                "offset drift for aim {aim:?}: {}",
                off.length()
            );
        }
        // Zero / NaN aim falls back to -Z forward.
        assert_eq!(casing_eject(Vec3::ZERO), casing_eject(Vec3::NEG_Z));
        assert_eq!(casing_eject(Vec3::NAN), casing_eject(Vec3::NEG_Z));
        // Straight-up and straight-down aims still produce distinct, valid
        // ejects (no degenerate cross-product zero vector).
        let (off_up, vel_up) = casing_eject(Vec3::Y);
        assert!(off_up.length() > 0.1 && vel_up.length() > 1.0);
        let (off_down, vel_down) = casing_eject(Vec3::NEG_Y);
        assert!(off_down.length() > 0.1 && vel_down.length() > 1.0);
        assert_ne!(vel_up, vel_down);
        // Scaling the aim does not change the normalized result.
        let a = casing_eject(Vec3::new(0.3, 0.8, -0.52));
        let b = casing_eject(Vec3::new(0.3, 0.8, -0.52) * 7.5);
        assert!((a.0 - b.0).length() < 1e-5);
        assert!((a.1 - b.1).length() < 1e-5);
    }

    #[test]
    fn casing_eject_is_deterministic() {
        for aim in [Vec3::NEG_Z, Vec3::Y, Vec3::new(0.3, 0.8, -0.52)] {
            assert_eq!(casing_eject(aim), casing_eject(aim));
        }
    }

    #[test]
    fn casing_eject_scale_per_weapon_and_catalog() {
        // Rifle baseline and unknown/empty fallbacks.
        assert_eq!(casing_eject_scale("rifle"), 1.0);
        assert_eq!(casing_eject_scale(""), 1.0);
        assert_eq!(casing_eject_scale("plasma-launcher"), 1.0);
        // Exact per-weapon multipliers (velocity only).
        assert!((casing_eject_scale("sniper") - 1.35).abs() < 1e-6);
        assert!((casing_eject_scale("shotgun") - 1.25).abs() < 1e-6);
        assert!((casing_eject_scale("lmg") - 1.1).abs() < 1e-6);
        assert!((casing_eject_scale("smg") - 0.8).abs() < 1e-6);
        // Heavy guns throw brass harder, SMG gentler.
        assert!(
            casing_eject_scale("smg") < casing_eject_scale("rifle")
                && casing_eject_scale("rifle") < casing_eject_scale("lmg")
                && casing_eject_scale("lmg") < casing_eject_scale("shotgun")
                && casing_eject_scale("shotgun") < casing_eject_scale("sniper")
        );
        // Every catalog weapon maps to a finite, positive in-range multiplier.
        for w in crate::game::weapon_catalog() {
            let s = casing_eject_scale(&w.id);
            assert!(s.is_finite(), "non-finite scale for {}", w.id);
            assert!(s > 0.0, "non-positive scale for {}", w.id);
            assert!(
                (0.5..=1.5).contains(&s),
                "scale {} out of range for {}",
                s,
                w.id
            );
        }
        // Deterministic.
        for id in ["smg", "rifle", "lmg", "shotgun", "sniper", "", "unknown"] {
            assert_eq!(casing_eject_scale(id), casing_eject_scale(id));
        }
    }

    #[test]
    fn casing_eject_for_scales_velocity_only() {
        let aim = Vec3::NEG_Z;
        let (base_off, base_vel) = casing_eject(aim);
        let base_off_len = base_off.length();
        let ordered = ["smg", "rifle", "lmg", "shotgun", "sniper"];
        let mut prev_len = 0.0f32;
        for id in ordered {
            let (off, vel) = casing_eject_for(id, aim);
            let scale = casing_eject_scale(id);
            // Spawn offset is byte-for-byte the unscaled helper's offset.
            assert_eq!(off, base_off, "offset drifted for {id}");
            assert_eq!(off.length(), base_off_len, "offset length drifted for {id}");
            // Velocity is the base velocity uniformly scaled.
            assert!(
                (vel - base_vel * scale).length() < 1e-5,
                "velocity scale mismatch for {id}: {vel:?} vs {:?}",
                base_vel * scale
            );
            // Velocity lengths strictly increase from SMG to sniper.
            let len = vel.length();
            assert!(
                len > prev_len,
                "expected ejection speed to increase at {id}: {len} <= {prev_len}"
            );
            prev_len = len;
            assert!(off.is_finite() && vel.is_finite(), "non-finite for {id}");
            // Deterministic: two calls are exactly equal.
            assert_eq!((off, vel), casing_eject_for(id, aim));
        }
        // Every catalog weapon produces finite offsets and velocities.
        for w in crate::game::weapon_catalog() {
            let (off, vel) = casing_eject_for(&w.id, aim);
            assert!(off.is_finite(), "non-finite offset for {}", w.id);
            assert!(vel.is_finite(), "non-finite velocity for {}", w.id);
            assert_eq!(off, base_off, "offset drifted for {}", w.id);
        }
        // Degenerate aims fall back to the same basis as casing_eject and
        // still scale only the velocity.
        for degenerate in [Vec3::ZERO, Vec3::NAN] {
            let (fb_off, fb_vel) = casing_eject(Vec3::NEG_Z);
            let (off, vel) = casing_eject_for("sniper", degenerate);
            assert_eq!(off, fb_off);
            assert!((vel - fb_vel * casing_eject_scale("sniper")).length() < 1e-5);
            let (off_smg, vel_smg) = casing_eject_for("smg", degenerate);
            assert_eq!(off_smg, fb_off);
            assert!((vel_smg - fb_vel * casing_eject_scale("smg")).length() < 1e-5);
        }
    }

    #[test]
    fn casing_event_queues_one_event_with_pos_and_vel() {
        let mut q = VfxQueue::default();
        let pos = Vec3::new(1.25, 2.5, -3.75);
        let vel = Vec3::new(3.2, 1.9, 0.5);
        q.casing(pos, vel);
        assert_eq!(q.events.len(), 1);
        match q.events[0] {
            VfxEvent::Casing {
                pos: p,
                vel: v,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(v, vel);
                assert_eq!(size_scale, 1.0);
                assert_eq!(life_scale, 1.0);
            }
            other => panic!("expected Casing, got {other:?}"),
        }
    }

    #[test]
    fn casing_size_scale_per_weapon_and_catalog() {
        assert_eq!(casing_size_scale("rifle"), 1.0);
        assert_eq!(casing_size_scale(""), 1.0);
        assert_eq!(casing_size_scale("plasma-launcher"), 1.0);
        assert!((casing_size_scale("sniper") - 1.35).abs() < 1e-6);
        assert!((casing_size_scale("shotgun") - 1.3).abs() < 1e-6);
        assert!((casing_size_scale("lmg") - 1.15).abs() < 1e-6);
        assert!((casing_size_scale("smg") - 0.85).abs() < 1e-6);
        assert!(
            casing_size_scale("smg") < casing_size_scale("rifle")
                && casing_size_scale("rifle") < casing_size_scale("lmg")
                && casing_size_scale("lmg") < casing_size_scale("shotgun")
                && casing_size_scale("shotgun") < casing_size_scale("sniper")
        );
        for w in crate::game::weapon_catalog() {
            let s = casing_size_scale(&w.id);
            assert!(s.is_finite(), "non-finite casing size scale for {}", w.id);
            assert!(
                s > 0.0 && (0.5..=1.5).contains(&s),
                "casing size scale {s} out of [0.5, 1.5] for {}",
                w.id
            );
        }
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "unknown"] {
            assert_eq!(casing_size_scale(id), casing_size_scale(id));
        }
    }

    #[test]
    fn casing_for_records_weapon_size_scale() {
        let pos = Vec3::new(1.0, 2.0, 3.0);
        let vel = Vec3::new(0.5, 1.0, -0.25);
        let mut q = VfxQueue::default();
        q.casing_for(pos, vel, "sniper");
        assert_eq!(q.events.len(), 1);
        match q.events[0] {
            VfxEvent::Casing {
                pos: p,
                vel: v,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(v, vel);
                assert!((size_scale - 1.35).abs() < 1e-6);
                assert!((life_scale - 1.25).abs() < 1e-6);
            }
            other => panic!("expected Casing, got {other:?}"),
        }
        // Legacy neutral API sends exact 1.0 scales.
        q.casing(Vec3::ZERO, Vec3::Y);
        assert_eq!(q.events.len(), 2);
        match q.events[1] {
            VfxEvent::Casing {
                pos: p,
                vel: v,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, Vec3::ZERO);
                assert_eq!(v, Vec3::Y);
                assert_eq!(size_scale, 1.0);
                assert_eq!(life_scale, 1.0);
            }
            other => panic!("expected Casing, got {other:?}"),
        }
        // Unknown ids fall back to the rifle baseline for both scales.
        q.casing_for(pos, vel, "plasma-launcher");
        assert_eq!(q.events.len(), 3);
        match q.events[2] {
            VfxEvent::Casing {
                pos: p,
                vel: v,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(v, vel);
                assert_eq!(size_scale, 1.0);
                assert_eq!(life_scale, 1.0);
            }
            other => panic!("expected Casing, got {other:?}"),
        }
        // Empty ids also fall back to the neutral baseline.
        q.casing_for(pos, vel, "");
        assert_eq!(q.events.len(), 4);
        match q.events[3] {
            VfxEvent::Casing {
                pos: p,
                vel: v,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(v, vel);
                assert_eq!(size_scale, 1.0);
                assert_eq!(life_scale, 1.0);
            }
            other => panic!("expected Casing, got {other:?}"),
        }
        // SMG brass is both smaller and shorter-lived.
        q.casing_for(pos, vel, "smg");
        assert_eq!(q.events.len(), 5);
        match q.events[4] {
            VfxEvent::Casing {
                pos: p,
                vel: v,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(v, vel);
                assert!((size_scale - 0.85).abs() < 1e-6);
                assert!((life_scale - 0.85).abs() < 1e-6);
            }
            other => panic!("expected Casing, got {other:?}"),
        }
        // Deterministic: identical queues produce identical events.
        let mut a = VfxQueue::default();
        let mut b = VfxQueue::default();
        a.casing_for(pos, vel, "lmg");
        b.casing_for(pos, vel, "lmg");
        assert_eq!(a.events.len(), 1);
        assert_eq!(b.events.len(), 1);
        match (&a.events[0], &b.events[0]) {
            (
                VfxEvent::Casing {
                    pos: pa,
                    vel: va,
                    size_scale: sa,
                    life_scale: la,
                },
                VfxEvent::Casing {
                    pos: pb,
                    vel: vb,
                    size_scale: sb,
                    life_scale: lb,
                },
            ) => {
                assert_eq!(pa, pb);
                assert_eq!(va, vb);
                assert_eq!(sa, sb);
                assert_eq!(la, lb);
                assert!((*sa - 1.15).abs() < 1e-6 && sa.is_finite());
                assert!((*la - 1.15).abs() < 1e-6 && la.is_finite());
            }
            other => panic!("expected two Casing events, got {other:?}"),
        }
    }

    #[test]
    fn casing_life_scale_biases_heavy_and_smg() {
        let sniper = casing_life_scale("sniper");
        let lmg = casing_life_scale("lmg");
        let shotgun = casing_life_scale("shotgun");
        let smg = casing_life_scale("smg");
        let rifle = casing_life_scale("rifle");
        let empty = casing_life_scale("");
        let unknown = casing_life_scale("railgun");
        assert!((sniper - 1.25).abs() < 1e-6);
        assert!((lmg - 1.15).abs() < 1e-6);
        assert!((shotgun - 1.1).abs() < 1e-6);
        assert!((smg - 0.85).abs() < 1e-6);
        assert_eq!(rifle, 1.0);
        assert_eq!(empty, 1.0);
        assert_eq!(unknown, 1.0);
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"] {
            let s = casing_life_scale(id);
            assert!(
                s.is_finite() && s > 0.0 && (0.8..=1.3).contains(&s),
                "weapon {id} mapped to bad casing life scale {s}"
            );
        }
        assert!(
            sniper > lmg && lmg > shotgun && shotgun > rifle && rifle > smg,
            "expected sniper > lmg > shotgun > rifle > smg"
        );
        assert_eq!(sniper, casing_life_scale("sniper"), "deterministic");
    }

    #[test]
    fn casing_lifetime_for_scales_base_lifetime() {
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle"] {
            let total = casing_lifetime_for(id);
            let expected = CASING_LIFETIME_S * casing_life_scale(id);
            assert!(
                (total - expected).abs() < 1e-6,
                "id={id} total={total} expected={expected}"
            );
            assert!(total.is_finite() && total > 0.0);
            let raw = casing_life_scale(id);
            assert!(
                (sanitize_impact_scale(raw) - raw).abs() < 1e-6,
                "id={id} life scale {raw} must survive emit sanitization"
            );
        }
        let sniper = casing_lifetime_for("sniper");
        let smg = casing_lifetime_for("smg");
        let rifle = casing_lifetime_for("rifle");
        assert!((sniper - 1.125).abs() < 1e-5);
        assert!((smg - 0.765).abs() < 1e-5);
        assert!((rifle - CASING_LIFETIME_S).abs() < 1e-6);
    }

    #[test]
    fn casing_size_scale_keeps_scaled_size_bounded() {
        let (_, _, _, base_size) = ParticleKind::Casing.params();
        let lo = base_size * 0.5;
        let hi = base_size * 1.5;
        for w in crate::game::weapon_catalog() {
            let scale = sanitize_impact_scale(casing_size_scale(&w.id));
            let s = base_size * scale;
            assert!(s.is_finite() && s > 0.0, "bad casing size {s} for {}", w.id);
            assert!(
                s >= lo - 1e-6 && s <= hi + 1e-6,
                "casing size {s} out of range [{lo}, {hi}] for {}",
                w.id
            );
        }
        let sniper = base_size * sanitize_impact_scale(casing_size_scale("sniper"));
        let smg = base_size * sanitize_impact_scale(casing_size_scale("smg"));
        assert!(
            sniper > smg,
            "sniper casing {sniper} should exceed smg casing {smg}"
        );
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -4.0, 99.0] {
            let scale = sanitize_impact_scale(bad);
            assert!(scale.is_finite() && (0.5..=1.5).contains(&scale));
            let s = base_size * scale;
            assert!(
                s.is_finite() && s > 0.0 && s >= lo - 1e-6 && s <= hi + 1e-6,
                "bad scale {bad} gave casing size {s}"
            );
        }
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle"] {
            let a = base_size * sanitize_impact_scale(casing_size_scale(id));
            let b = base_size * sanitize_impact_scale(casing_size_scale(id));
            assert_eq!(a, b);
        }
    }

    #[test]
    fn casing_spin_scaled_matches_base_and_per_weapon_scale() {
        // Neutral scale returns the exact base spin vector.
        assert_eq!(casing_spin_scaled(1.0), CASING_SPIN);
        // Per-weapon sizes scale the spin componentwise from the same vector.
        let check = |id: &str, expected_scale: f32| {
            let spin = casing_spin_scaled(casing_size_scale(id));
            let expected = CASING_SPIN * expected_scale;
            assert!(
                (spin - expected).length() < 1e-5,
                "spin {spin:?} for {id} != {expected:?}"
            );
        };
        check("sniper", 1.35);
        check("smg", 0.85);
        check("shotgun", 1.3);
        check("lmg", 1.15);
        check("rifle", 1.0);
        // Per-axis ordering (matching the size multipliers):
        // smg < rifle < lmg < shotgun < sniper.
        let ordered: Vec<(&str, Vec3)> = ["smg", "rifle", "lmg", "shotgun", "sniper"]
            .into_iter()
            .map(|id| (id, casing_spin_scaled(casing_size_scale(id))))
            .collect();
        for axis in 0..3 {
            for pair in ordered.windows(2) {
                let (lo_id, lo) = pair[0];
                let (hi_id, hi) = pair[1];
                assert!(
                    lo[axis] < hi[axis],
                    "axis {axis}: {lo_id} spin {} should be below {hi_id} spin {}",
                    lo[axis],
                    hi[axis]
                );
            }
        }
        // Every catalog weapon yields finite positive spin within the
        // sanitized [0.5, 1.5] band of the base spin on every axis.
        let lo = CASING_SPIN * 0.5;
        let hi = CASING_SPIN * 1.5;
        for w in crate::game::weapon_catalog() {
            let spin = casing_spin_scaled(casing_size_scale(&w.id));
            for axis in 0..3 {
                let c = spin[axis];
                assert!(
                    c.is_finite() && c > 0.0,
                    "bad casing spin component {c} (axis {axis}) for {}",
                    w.id
                );
                assert!(
                    c >= lo[axis] - 1e-5 && c <= hi[axis] + 1e-5,
                    "casing spin component {c} (axis {axis}) out of [{}, {}] for {}",
                    lo[axis],
                    hi[axis],
                    w.id
                );
            }
        }
        // Deterministic.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "unknown"] {
            let a = casing_spin_scaled(casing_size_scale(id));
            let b = casing_spin_scaled(casing_size_scale(id));
            assert_eq!(a, b);
        }
    }

    #[test]
    fn casing_spin_scaled_sanitizes_bad_scales() {
        let lo = CASING_SPIN * 0.5;
        let hi = CASING_SPIN * 1.5;
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -4.0, 99.0] {
            let spin = casing_spin_scaled(bad);
            let expected = CASING_SPIN * sanitize_impact_scale(bad);
            assert!(
                (spin - expected).length() < 1e-5,
                "spin {spin:?} for bad scale {bad} != {expected:?}"
            );
            for axis in 0..3 {
                let c = spin[axis];
                assert!(
                    c.is_finite() && c > 0.0,
                    "bad scale {bad} gave non-finite/non-positive spin component {c}"
                );
                assert!(
                    c >= lo[axis] - 1e-5 && c <= hi[axis] + 1e-5,
                    "bad scale {bad} gave spin component {c} out of [{}, {}]",
                    lo[axis],
                    hi[axis]
                );
            }
            if !bad.is_finite() {
                assert!(
                    (spin - CASING_SPIN).length() < 1e-6,
                    "non-finite scale {bad} should fall back to base spin, got {spin:?}"
                );
            }
            // Deterministic.
            assert_eq!(spin, casing_spin_scaled(bad));
        }
    }

    #[test]
    fn casing_tumble_angle_scale_eases_and_guards() {
        let decay = CASING_TUMBLE_DECAY;
        assert!((decay - 0.35).abs() < 1e-6, "decay was {decay}");
        let floor = 1.0 - decay;
        // Non-finite inputs fall back to no easing.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(casing_tumble_angle_scale(bad), 1.0, "bad input {bad}");
        }
        assert!((casing_tumble_angle_scale(0.0) - 1.0).abs() < 1e-6);
        assert!((casing_tumble_angle_scale(0.5) - (1.0 - decay * 0.5)).abs() < 1e-6);
        assert!((casing_tumble_angle_scale(0.5) - 0.825).abs() < 1e-6);
        assert!((casing_tumble_angle_scale(1.0) - floor).abs() < 1e-6);
        assert!((casing_tumble_angle_scale(1.0) - 0.65).abs() < 1e-6);
        // Out-of-range finite inputs clamp to [0, 1].
        assert!((casing_tumble_angle_scale(-0.5) - 1.0).abs() < 1e-6);
        assert!((casing_tumble_angle_scale(2.0) - floor).abs() < 1e-6);
        // Deterministic.
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            assert_eq!(casing_tumble_angle_scale(t), casing_tumble_angle_scale(t));
        }
        // Sweep: finite, bounded, non-increasing, and cumulative tumble
        // angle strictly increasing (continuous monotonic rotation).
        let samples = 100;
        let mut prev_scale = f32::INFINITY;
        let mut prev_angle = -1.0_f32;
        for i in 0..=samples {
            let t01 = i as f32 / samples as f32;
            let scale = casing_tumble_angle_scale(t01);
            assert!(scale.is_finite(), "non-finite scale at t01={t01}");
            assert!(
                scale >= floor - 1e-6 && scale <= 1.0 + 1e-6,
                "scale {scale} out of bounds at t01={t01}"
            );
            assert!(
                scale <= prev_scale,
                "scale increased at t01={t01}: {scale} > {prev_scale}"
            );
            prev_scale = scale;
            let angle = t01 * scale;
            assert!(
                angle > prev_angle,
                "cumulative angle did not increase at t01={t01}: {angle} <= {prev_angle}"
            );
            prev_angle = angle;
        }
    }

    #[test]
    fn casing_tumble_angle_scale_keeps_spawn_and_monotonic_rotation() {
        let decay = CASING_TUMBLE_DECAY;
        // Spawn scale is exactly 1.0 so a fresh casing's rotation equals the
        // old constant-rate formula.
        assert_eq!(casing_tumble_angle_scale(0.0), 1.0);
        let spin = casing_spin_scaled(casing_size_scale("sniper"));
        let age = 0.45;
        let eased_quat = |scale: f32| {
            Quat::from_euler(
                bevy::math::EulerRot::YXZ,
                spin.x * age * scale,
                spin.y * age * scale,
                spin.z * age * scale,
            )
        };
        let uneased = eased_quat(casing_tumble_angle_scale(0.0));
        let old_formula = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age,
            spin.y * age,
            spin.z * age,
        );
        let angle_from_identity = |q: Quat| 2.0 * q.w.abs().clamp(-1.0, 1.0).acos();
        // At t01 = 0.0 the eased quaternion matches the uneased one.
        assert!(
            (uneased.dot(old_formula) - 1.0).abs() < 1e-5,
            "spawn easing should not change rotation"
        );
        for q in [uneased, eased_quat(casing_tumble_angle_scale(1.0))] {
            assert!(
                q.is_finite(),
                "casing rotation quaternion should be finite: {q:?}"
            );
            assert!(
                (q.length_squared() - 1.0).abs() < 1e-5,
                "rotations should be unit length, got {}",
                q.length_squared()
            );
        }
        let end_scale = casing_tumble_angle_scale(1.0);
        let eased_end = eased_quat(end_scale);
        // Eased end-of-life angles equal the uneased formula at 0.65x the age.
        let shortened = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age * end_scale,
            spin.y * age * end_scale,
            spin.z * age * end_scale,
        );
        assert!(
            (eased_end.dot(shortened) - 1.0).abs() < 1e-5,
            "eased rotation should match the shorter-age constant-rate rotation"
        );
        // The full sniper spin sweeps past a half turn, where the geodesic
        // angle from identity wraps and stops being monotonic, so probe the
        // same spin direction at a non-wrapping magnitude to compare angles.
        let probe_spin = spin * 0.08;
        let probe_quat = |scale: f32| {
            Quat::from_euler(
                bevy::math::EulerRot::YXZ,
                probe_spin.x * age * scale,
                probe_spin.y * age * scale,
                probe_spin.z * age * scale,
            )
        };
        let probe_uneased = probe_quat(casing_tumble_angle_scale(0.0));
        let probe_eased_end = probe_quat(end_scale);
        let uneased_angle = angle_from_identity(probe_uneased);
        let eased_end_angle = angle_from_identity(probe_eased_end);
        assert!(
            probe_eased_end.is_finite() && uneased_angle.is_finite() && eased_end_angle.is_finite(),
            "angles should be finite: uneased={uneased_angle}, eased={eased_end_angle}"
        );
        assert!(
            eased_end_angle < uneased_angle,
            "eased end angle {eased_end_angle} should be smaller than uneased {uneased_angle}"
        );
        // The probe's end-of-life angle is positive (rotation keeps moving)
        // and the eased angle never exceeds the uneased one across life.
        assert!(eased_end_angle > 0.0);
        let mut prev_probe_angle = -1.0_f32;
        for i in 0..=20 {
            let t01 = i as f32 / 20.0;
            let sweep = age * t01 * casing_tumble_angle_scale(t01);
            let q = Quat::from_euler(
                bevy::math::EulerRot::YXZ,
                probe_spin.x * sweep,
                probe_spin.y * sweep,
                probe_spin.z * sweep,
            );
            assert!((q.length_squared() - 1.0).abs() < 1e-5);
            let angle = angle_from_identity(q);
            assert!(
                angle.is_finite() && angle > prev_probe_angle,
                "i={i} t01={t01} angle={angle} prev={prev_probe_angle} q={q:?}"
            );
            assert!(angle <= uneased_angle + 1e-5);
            prev_probe_angle = angle;
        }
        // Instantaneous angular rate at end of life stays positive so the
        // rotation never reverses: 1.0 - 2.0 * decay = 0.3.
        let end_rate = 1.0 - 2.0 * decay;
        assert!(end_rate > 0.0, "end rate {end_rate} should be positive");
        assert!((end_rate - 0.3).abs() < 1e-6, "end rate was {end_rate}");
        // Deterministic.
        assert_eq!(eased_end, eased_quat(casing_tumble_angle_scale(1.0)));
    }

    #[test]
    fn muzzle_smoke_tumble_angle_scale_eases_and_guards() {
        let decay = MUZZLE_SMOKE_TUMBLE_DECAY;
        assert!((decay - 0.45).abs() < 1e-6, "decay was {decay}");
        let floor = 1.0 - decay;
        assert!((floor - 0.55).abs() < 1e-6, "floor was {floor}");
        // Non-finite inputs fall back to no easing.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(muzzle_smoke_tumble_angle_scale(bad), 1.0, "bad input {bad}");
        }
        assert!((muzzle_smoke_tumble_angle_scale(0.0) - 1.0).abs() < 1e-6);
        assert!((muzzle_smoke_tumble_angle_scale(0.5) - (1.0 - decay * 0.5)).abs() < 1e-6);
        assert!((muzzle_smoke_tumble_angle_scale(0.5) - 0.775).abs() < 1e-6);
        assert!((muzzle_smoke_tumble_angle_scale(1.0) - floor).abs() < 1e-6);
        assert!((muzzle_smoke_tumble_angle_scale(1.0) - 0.55).abs() < 1e-6);
        // Out-of-range finite inputs clamp to [0, 1].
        assert!((muzzle_smoke_tumble_angle_scale(-0.5) - 1.0).abs() < 1e-6);
        assert!((muzzle_smoke_tumble_angle_scale(2.0) - floor).abs() < 1e-6);
        // Deterministic.
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            assert_eq!(
                muzzle_smoke_tumble_angle_scale(t),
                muzzle_smoke_tumble_angle_scale(t)
            );
        }
        // Sweep: finite, bounded, non-increasing, and cumulative tumble
        // angle strictly increasing (continuous monotonic rotation).
        let samples = 100;
        let mut prev_scale = f32::INFINITY;
        let mut prev_angle = -1.0_f32;
        for i in 0..=samples {
            let t01 = i as f32 / samples as f32;
            let scale = muzzle_smoke_tumble_angle_scale(t01);
            assert!(scale.is_finite(), "non-finite scale at t01={t01}");
            assert!(
                scale >= floor - 1e-6 && scale <= 1.0 + 1e-6,
                "scale {scale} out of bounds at t01={t01}"
            );
            assert!(
                scale <= prev_scale,
                "scale increased at t01={t01}: {scale} > {prev_scale}"
            );
            prev_scale = scale;
            let angle = t01 * scale;
            assert!(
                angle > prev_angle,
                "cumulative angle did not increase at t01={t01}: {angle} <= {prev_angle}"
            );
            prev_angle = angle;
        }
    }

    #[test]
    fn muzzle_smoke_tumble_angle_scale_keeps_spawn_and_monotonic_rotation() {
        let decay = MUZZLE_SMOKE_TUMBLE_DECAY;
        // Spawn scale is exactly 1.0 so a fresh wisp's rotation equals the
        // old constant-rate formula.
        assert_eq!(muzzle_smoke_tumble_angle_scale(0.0), 1.0);
        assert!((muzzle_smoke_tumble_angle_scale(1.0) - (1.0 - decay)).abs() < 1e-6);
        // Instantaneous angular rate at end of life stays positive so the
        // rotation never reverses: 1.0 - 2.0 * decay = 0.1.
        let end_rate = 1.0 - 2.0 * decay;
        assert!(end_rate > 0.0, "end rate {end_rate} should be positive");
        assert!((end_rate - 0.1).abs() < 1e-6, "end rate was {end_rate}");
        let spin = muzzle_smoke_spin_scaled(Vec3::new(1.6, 1.1, 1.4), muzzle_smoke_scale("sniper"));
        let age = 0.35;
        let uneased = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age,
            spin.y * age,
            spin.z * age,
        );
        let eased_end = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age * (1.0 - decay),
            spin.y * age * (1.0 - decay),
            spin.z * age * (1.0 - decay),
        );
        for q in [uneased, eased_end] {
            assert!(
                q.is_finite(),
                "smoke rotation quaternion should be finite: {q:?}"
            );
            assert!(
                (q.length_squared() - 1.0).abs() < 1e-5,
                "rotations should be unit length, got {}",
                q.length_squared()
            );
        }
        let scale_at_end = muzzle_smoke_tumble_angle_scale(1.0);
        let eased_end_via_helper = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age * scale_at_end,
            spin.y * age * scale_at_end,
            spin.z * age * scale_at_end,
        );
        assert!(
            (eased_end.dot(eased_end_via_helper) - 1.0).abs() < 1e-6,
            "eased end quaternion should match helper scale"
        );
        let angle_from_identity = |q: Quat| 2.0 * q.w.abs().clamp(-1.0, 1.0).acos();
        let uneased_angle = angle_from_identity(uneased);
        let eased_end_angle = angle_from_identity(eased_end);
        assert!(
            uneased_angle.is_finite() && eased_end_angle.is_finite(),
            "angles should be finite: uneased={uneased_angle}, eased={eased_end_angle}"
        );
        assert!(
            eased_end_angle < uneased_angle,
            "eased end angle {eased_end_angle} should be smaller than uneased {uneased_angle}"
        );
        assert!(
            uneased_angle - eased_end_angle > 1e-3,
            "wisp should visibly calm: uneased={uneased_angle}, eased={eased_end_angle}"
        );
        // Cumulative angle sweep strictly increasing over 100 samples.
        let mut prev_sweep = -1.0_f32;
        for i in 0..=100 {
            let t01 = i as f32 / 100.0;
            let sweep = age * t01 * muzzle_smoke_tumble_angle_scale(t01);
            assert!(
                sweep > prev_sweep,
                "cumulative angle did not increase at t01={t01}: {sweep} <= {prev_sweep}"
            );
            prev_sweep = sweep;
        }
        // Deterministic.
        assert_eq!(eased_end, eased_end_via_helper);
    }

    #[test]
    fn chip_tumble_angle_scale_eases_and_guards() {
        let decay = CHIP_TUMBLE_DECAY;
        assert!((decay - 0.4).abs() < 1e-6, "decay was {decay}");
        let floor = 1.0 - decay;
        assert!((floor - 0.6).abs() < 1e-6, "floor was {floor}");
        // Non-finite inputs fall back to no easing.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(chip_tumble_angle_scale(bad), 1.0, "bad input {bad}");
        }
        assert!((chip_tumble_angle_scale(0.0) - 1.0).abs() < 1e-6);
        assert!((chip_tumble_angle_scale(0.5) - (1.0 - decay * 0.5)).abs() < 1e-6);
        assert!((chip_tumble_angle_scale(0.5) - 0.8).abs() < 1e-6);
        assert!((chip_tumble_angle_scale(1.0) - floor).abs() < 1e-6);
        assert!((chip_tumble_angle_scale(1.0) - 0.6).abs() < 1e-6);
        // Out-of-range finite inputs clamp to [0, 1].
        assert!((chip_tumble_angle_scale(-0.5) - 1.0).abs() < 1e-6);
        assert!((chip_tumble_angle_scale(2.0) - floor).abs() < 1e-6);
        // Deterministic.
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            assert_eq!(chip_tumble_angle_scale(t), chip_tumble_angle_scale(t));
        }
        // Sweep: finite, bounded, non-increasing, and cumulative tumble
        // angle strictly increasing (continuous monotonic rotation).
        let samples = 100;
        let mut prev_scale = f32::INFINITY;
        let mut prev_angle = -1.0_f32;
        for i in 0..=samples {
            let t01 = i as f32 / samples as f32;
            let scale = chip_tumble_angle_scale(t01);
            assert!(scale.is_finite(), "non-finite scale at t01={t01}");
            assert!(
                scale >= floor - 1e-6 && scale <= 1.0 + 1e-6,
                "scale {scale} out of bounds at t01={t01}"
            );
            assert!(
                scale <= prev_scale,
                "scale increased at t01={t01}: {scale} > {prev_scale}"
            );
            prev_scale = scale;
            let angle = t01 * scale;
            assert!(
                angle > prev_angle,
                "cumulative angle did not increase at t01={t01}: {angle} <= {prev_angle}"
            );
            prev_angle = angle;
        }
    }

    #[test]
    fn chip_tumble_angle_scale_keeps_spawn_and_monotonic_rotation() {
        let decay = CHIP_TUMBLE_DECAY;
        let floor = 1.0 - decay;
        // Spawn scale is exactly 1.0 so a fresh chip's rotation equals the
        // old constant-rate formula.
        assert_eq!(chip_tumble_angle_scale(0.0), 1.0);
        assert!((chip_tumble_angle_scale(1.0) - (1.0 - decay)).abs() < 1e-6);
        assert!((chip_tumble_angle_scale(1.0) - 0.6).abs() < 1e-6);
        // Instantaneous angular rate at end of life stays positive so the
        // rotation never reverses: 1.0 - 2.0 * decay = 0.2.
        let end_rate = 1.0 - 2.0 * decay;
        assert!(end_rate > 0.0, "end rate {end_rate} should be positive");
        assert!((end_rate - 0.2).abs() < 1e-6, "end rate was {end_rate}");
        // Small non-wrapping probe spin: uneased axis angles <= 0.54 rad, well
        // below half a turn, so the geodesic angle from identity is monotonic.
        let spin = Vec3::new(3.0, 2.0, 2.5);
        let age = 0.18;
        let uneased = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age,
            spin.y * age,
            spin.z * age,
        );
        let eased_end = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age * floor,
            spin.y * age * floor,
            spin.z * age * floor,
        );
        for q in [uneased, eased_end] {
            assert!(
                q.is_finite(),
                "chip rotation quaternion should be finite: {q:?}"
            );
            assert!(
                (q.length_squared() - 1.0).abs() < 1e-5,
                "rotations should be unit length, got {}",
                q.length_squared()
            );
        }
        let scale_at_end = chip_tumble_angle_scale(1.0);
        let eased_end_via_helper = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age * scale_at_end,
            spin.y * age * scale_at_end,
            spin.z * age * scale_at_end,
        );
        assert!(
            (eased_end.dot(eased_end_via_helper) - 1.0).abs() < 1e-6,
            "eased end quaternion should match helper scale"
        );
        let angle_from_identity = |q: Quat| 2.0 * q.w.abs().clamp(-1.0, 1.0).acos();
        let uneased_angle = angle_from_identity(uneased);
        let eased_end_angle = angle_from_identity(eased_end);
        assert!(
            uneased_angle.is_finite() && eased_end_angle.is_finite(),
            "angles should be finite: uneased={uneased_angle}, eased={eased_end_angle}"
        );
        assert!(
            eased_end_angle < uneased_angle,
            "eased end angle {eased_end_angle} should be smaller than uneased {uneased_angle}"
        );
        assert!(
            uneased_angle - eased_end_angle > 1e-3,
            "chip should visibly settle: uneased={uneased_angle}, eased={eased_end_angle}"
        );
        // Cumulative angle sweep strictly increasing over 100 samples.
        let mut prev_sweep = -1.0_f32;
        for i in 0..=100 {
            let t01 = i as f32 / 100.0;
            let sweep = age * t01 * chip_tumble_angle_scale(t01);
            assert!(
                sweep > prev_sweep,
                "cumulative angle did not increase at t01={t01}: {sweep} <= {prev_sweep}"
            );
            prev_sweep = sweep;
        }
        // Deterministic.
        assert_eq!(eased_end, eased_end_via_helper);
    }

    #[test]
    fn hit_pop_tumble_angle_scale_eases_and_guards() {
        let decay = HIT_POP_TUMBLE_DECAY;
        assert!((decay - 0.35).abs() < 1e-6, "decay was {decay}");
        let floor = 1.0 - decay;
        assert!((floor - 0.65).abs() < 1e-6, "floor was {floor}");
        // Non-finite inputs fall back to no easing.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hit_pop_tumble_angle_scale(bad), 1.0, "bad input {bad}");
        }
        assert!((hit_pop_tumble_angle_scale(0.0) - 1.0).abs() < 1e-6);
        assert!((hit_pop_tumble_angle_scale(0.5) - (1.0 - decay * 0.5)).abs() < 1e-6);
        assert!((hit_pop_tumble_angle_scale(0.5) - 0.825).abs() < 1e-6);
        assert!((hit_pop_tumble_angle_scale(1.0) - floor).abs() < 1e-6);
        assert!((hit_pop_tumble_angle_scale(1.0) - 0.65).abs() < 1e-6);
        // Out-of-range finite inputs clamp to [0, 1].
        assert!((hit_pop_tumble_angle_scale(-0.5) - 1.0).abs() < 1e-6);
        assert!((hit_pop_tumble_angle_scale(2.0) - floor).abs() < 1e-6);
        // Deterministic.
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            assert_eq!(hit_pop_tumble_angle_scale(t), hit_pop_tumble_angle_scale(t));
        }
        // Sweep: finite, bounded, non-increasing, and cumulative tumble
        // angle strictly increasing (continuous monotonic rotation).
        let samples = 100;
        let mut prev_scale = f32::INFINITY;
        let mut prev_angle = -1.0_f32;
        for i in 0..=samples {
            let t01 = i as f32 / samples as f32;
            let scale = hit_pop_tumble_angle_scale(t01);
            assert!(scale.is_finite(), "non-finite scale at t01={t01}");
            assert!(
                scale >= floor - 1e-6 && scale <= 1.0 + 1e-6,
                "scale {scale} out of bounds at t01={t01}"
            );
            assert!(
                scale <= prev_scale,
                "scale increased at t01={t01}: {scale} > {prev_scale}"
            );
            prev_scale = scale;
            let angle = t01 * scale;
            assert!(
                angle > prev_angle,
                "cumulative angle did not increase at t01={t01}: {angle} <= {prev_angle}"
            );
            prev_angle = angle;
        }
    }

    #[test]
    fn hit_pop_tumble_angle_scale_keeps_spawn_and_monotonic_rotation() {
        let decay = HIT_POP_TUMBLE_DECAY;
        let floor = 1.0 - decay;
        // Spawn scale is exactly 1.0 so a fresh hit pop's rotation equals the
        // old constant-rate formula.
        assert_eq!(hit_pop_tumble_angle_scale(0.0), 1.0);
        assert!((hit_pop_tumble_angle_scale(1.0) - (1.0 - decay)).abs() < 1e-6);
        // Instantaneous angular rate at end of life stays positive so the
        // rotation never reverses: 1.0 - 2.0 * decay = 0.3.
        let end_rate = 1.0 - 2.0 * decay;
        assert!(end_rate > 0.0, "end rate {end_rate} should be positive");
        assert!((end_rate - 0.3).abs() < 1e-6, "end rate was {end_rate}");
        // Small non-wrapping probe spin: uneased yaw angle 0.6 rad and pitch
        // 1.0 rad, well below half a turn, so the geodesic angle from
        // identity is monotonic.
        let (yaw, pitch) = hit_pop_spin_rates(false);
        let spin = sanitize_impact_scale(0.5);
        let uneased = Quat::from_euler(bevy::math::EulerRot::YXZ, yaw * spin, pitch * spin, 0.0);
        let eased_end = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            floor * yaw * spin,
            floor * pitch * spin,
            0.0,
        );
        for q in [uneased, eased_end] {
            assert!(
                q.is_finite(),
                "hit pop rotation quaternion should be finite: {q:?}"
            );
            assert!(
                (q.length_squared() - 1.0).abs() < 1e-5,
                "rotations should be unit length, got {}",
                q.length_squared()
            );
        }
        let scale_at_end = hit_pop_tumble_angle_scale(1.0);
        let eased_end_via_helper = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            scale_at_end * yaw * spin,
            scale_at_end * pitch * spin,
            0.0,
        );
        assert!(
            (eased_end.dot(eased_end_via_helper) - 1.0).abs() < 1e-6,
            "eased end quaternion should match helper scale"
        );
        let angle_from_identity = |q: Quat| 2.0 * q.w.abs().clamp(-1.0, 1.0).acos();
        let uneased_angle = angle_from_identity(uneased);
        let eased_end_angle = angle_from_identity(eased_end);
        assert!(
            uneased_angle.is_finite() && eased_end_angle.is_finite(),
            "angles should be finite: uneased={uneased_angle}, eased={eased_end_angle}"
        );
        assert!(
            eased_end_angle < uneased_angle,
            "eased end angle {eased_end_angle} should be smaller than uneased {uneased_angle}"
        );
        assert!(
            uneased_angle - eased_end_angle > 1e-3,
            "hit pop should visibly settle: uneased={uneased_angle}, eased={eased_end_angle}"
        );
        // Cumulative angle sweep strictly increasing over 100 samples on both
        // spin axes.
        let mut prev_yaw_sweep = -1.0_f32;
        let mut prev_pitch_sweep = -1.0_f32;
        for i in 0..=100 {
            let t01 = i as f32 / 100.0;
            let eased_t = t01 * hit_pop_tumble_angle_scale(t01);
            let yaw_sweep = eased_t * yaw * spin;
            let pitch_sweep = eased_t * pitch * spin;
            assert!(
                yaw_sweep > prev_yaw_sweep,
                "cumulative yaw angle did not increase at t01={t01}: {yaw_sweep} <= {prev_yaw_sweep}"
            );
            assert!(
                pitch_sweep > prev_pitch_sweep,
                "cumulative pitch angle did not increase at t01={t01}: {pitch_sweep} <= {prev_pitch_sweep}"
            );
            prev_yaw_sweep = yaw_sweep;
            prev_pitch_sweep = pitch_sweep;
        }
        // Deterministic.
        assert_eq!(eased_end, eased_end_via_helper);
    }

    #[test]
    fn dust_tumble_angle_scale_eases_and_guards() {
        let decay = DUST_TUMBLE_DECAY;
        assert!((decay - 0.45).abs() < 1e-6, "decay was {decay}");
        let floor = 1.0 - decay;
        assert!((floor - 0.55).abs() < 1e-6, "floor was {floor}");
        // Non-finite inputs fall back to no easing.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(dust_tumble_angle_scale(bad), 1.0, "bad input {bad}");
        }
        assert!((dust_tumble_angle_scale(0.0) - 1.0).abs() < 1e-6);
        assert!((dust_tumble_angle_scale(0.5) - (1.0 - decay * 0.5)).abs() < 1e-6);
        assert!((dust_tumble_angle_scale(0.5) - 0.775).abs() < 1e-6);
        assert!((dust_tumble_angle_scale(1.0) - floor).abs() < 1e-6);
        assert!((dust_tumble_angle_scale(1.0) - 0.55).abs() < 1e-6);
        // Out-of-range finite inputs clamp to [0, 1].
        assert!((dust_tumble_angle_scale(-0.5) - 1.0).abs() < 1e-6);
        assert!((dust_tumble_angle_scale(2.0) - floor).abs() < 1e-6);
        // Deterministic.
        for i in 0..=10 {
            let t = i as f32 / 10.0;
            assert_eq!(dust_tumble_angle_scale(t), dust_tumble_angle_scale(t));
        }
        // Sweep: finite, bounded, non-increasing, and cumulative tumble
        // angle strictly increasing (continuous monotonic rotation).
        let samples = 100;
        let mut prev_scale = f32::INFINITY;
        let mut prev_angle = -1.0_f32;
        for i in 0..=samples {
            let t01 = i as f32 / samples as f32;
            let scale = dust_tumble_angle_scale(t01);
            assert!(scale.is_finite(), "non-finite scale at t01={t01}");
            assert!(
                scale >= floor - 1e-6 && scale <= 1.0 + 1e-6,
                "scale {scale} out of bounds at t01={t01}"
            );
            assert!(
                scale <= prev_scale,
                "scale increased at t01={t01}: {scale} > {prev_scale}"
            );
            prev_scale = scale;
            let angle = t01 * scale;
            assert!(
                angle > prev_angle,
                "cumulative angle did not increase at t01={t01}: {angle} <= {prev_angle}"
            );
            prev_angle = angle;
        }
    }

    #[test]
    fn dust_tumble_angle_scale_keeps_spawn_and_monotonic_rotation() {
        let decay = DUST_TUMBLE_DECAY;
        let floor = 1.0 - decay;
        // Spawn scale is exactly 1.0 so a fresh dust puff's rotation equals
        // the old constant-rate formula.
        assert_eq!(dust_tumble_angle_scale(0.0), 1.0);
        assert!((dust_tumble_angle_scale(1.0) - (1.0 - decay)).abs() < 1e-6);
        assert!((dust_tumble_angle_scale(1.0) - 0.55).abs() < 1e-6);
        // Instantaneous angular rate at end of life stays positive so the
        // rotation never reverses: 1.0 - 2.0 * decay = 0.1.
        let end_rate = 1.0 - 2.0 * decay;
        assert!(end_rate > 0.0, "end rate {end_rate} should be positive");
        assert!((end_rate - 0.1).abs() < 1e-6, "end rate was {end_rate}");
        // Small non-wrapping probe spin: uneased axis angles <= 0.6 rad, well
        // below half a turn, so the geodesic angle from identity is monotonic.
        let spin = Vec3::new(1.5, 1.0, 1.3);
        let age = 0.4;
        let uneased = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age,
            spin.y * age,
            spin.z * age,
        );
        let eased_end = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age * floor,
            spin.y * age * floor,
            spin.z * age * floor,
        );
        for q in [uneased, eased_end] {
            assert!(
                q.is_finite(),
                "dust rotation quaternion should be finite: {q:?}"
            );
            assert!(
                (q.length_squared() - 1.0).abs() < 1e-5,
                "rotations should be unit length, got {}",
                q.length_squared()
            );
        }
        let scale_at_end = dust_tumble_angle_scale(1.0);
        let eased_end_via_helper = Quat::from_euler(
            bevy::math::EulerRot::YXZ,
            spin.x * age * scale_at_end,
            spin.y * age * scale_at_end,
            spin.z * age * scale_at_end,
        );
        let quat_diff = |a: Quat, b: Quat| {
            (a.x - b.x)
                .abs()
                .max((a.y - b.y).abs())
                .max((a.z - b.z).abs())
                .max((a.w - b.w).abs())
        };
        assert!(
            quat_diff(eased_end, eased_end_via_helper) < 1e-6,
            "eased end quaternion should match helper scale"
        );
        let angle_from_identity = |q: Quat| 2.0 * q.w.abs().clamp(-1.0, 1.0).acos();
        let uneased_angle = angle_from_identity(uneased);
        let eased_end_angle = angle_from_identity(eased_end);
        assert!(
            uneased_angle.is_finite() && eased_end_angle.is_finite(),
            "angles should be finite: uneased={uneased_angle}, eased={eased_end_angle}"
        );
        assert!(
            eased_end_angle < uneased_angle,
            "eased end angle {eased_end_angle} should be smaller than uneased {uneased_angle}"
        );
        assert!(
            uneased_angle - eased_end_angle > 1e-3,
            "dust puff should visibly settle: uneased={uneased_angle}, eased={eased_end_angle}"
        );
        // Cumulative angle sweep strictly increasing over 100 samples.
        let mut prev_sweep = -1.0_f32;
        for i in 0..=100 {
            let t01 = i as f32 / 100.0;
            let sweep = age * t01 * dust_tumble_angle_scale(t01);
            assert!(
                sweep > prev_sweep,
                "cumulative angle did not increase at t01={t01}: {sweep} <= {prev_sweep}"
            );
            prev_sweep = sweep;
        }
        // Deterministic.
        assert_eq!(eased_end, eased_end_via_helper);
    }

    #[test]
    fn particle_tumble_angle_scales_eased_settle_smoothly() {
        type TumbleCurve = fn(f32) -> f32;
        let cases: [(TumbleCurve, f32, &str); 5] = [
            (
                casing_tumble_angle_scale_eased,
                CASING_TUMBLE_DECAY,
                "casing",
            ),
            (
                muzzle_smoke_tumble_angle_scale_eased,
                MUZZLE_SMOKE_TUMBLE_DECAY,
                "muzzle smoke",
            ),
            (chip_tumble_angle_scale_eased, CHIP_TUMBLE_DECAY, "chip"),
            (
                hit_pop_tumble_angle_scale_eased,
                HIT_POP_TUMBLE_DECAY,
                "hit pop",
            ),
            (dust_tumble_angle_scale_eased, DUST_TUMBLE_DECAY, "dust"),
        ];
        for (eased, d, label) in cases {
            // Non-finite inputs disable easing and leave the scale at 1.0.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(eased(bad), 1.0, "{label}: bad input {bad}");
            }
            // Clamped spawn side: 1.0 (no easing).
            for t01 in [-0.5_f32, 0.0] {
                assert!(
                    (eased(t01) - 1.0).abs() < 1e-6,
                    "{label}: spawn clamp at t01={t01} returned {}",
                    eased(t01)
                );
            }
            // Clamped expiry side: 1 - D.
            for t01 in [1.0_f32, 2.0] {
                let expected = 1.0 - d;
                assert!(
                    (eased(t01) - expected).abs() < 1e-6,
                    "{label}: expiry clamp at t01={t01} returned {}, expected {expected}",
                    eased(t01)
                );
            }
            // Cubic ease values at the interior sample points: g(t) = t^2 (2 - t).
            for (t01, g) in [(0.25_f32, 0.109375_f32), (0.5, 0.375), (0.75, 0.703125)] {
                let expected = 1.0 - d * g;
                assert!(
                    (eased(t01) - expected).abs() < 1e-6,
                    "{label}: eased({t01}) was {}, expected {expected}",
                    eased(t01)
                );
            }
            // 100-sample sweep: finite, bounded, non-increasing, deterministic,
            // and the cumulative rotation t01 * scale(t01) never moves backward
            // and advances from start to end (positive instantaneous rate).
            let mut prev_scale: Option<f32> = None;
            let mut prev_rotation = -1.0_f32;
            let mut first_rotation = 0.0_f32;
            for i in 0..=99 {
                let t01 = i as f32 / 99.0;
                let scale = eased(t01);
                assert!(scale.is_finite(), "{label}: non-finite scale at t01={t01}");
                assert!(
                    scale >= 1.0 - d - 1e-5 && scale <= 1.0 + 1e-5,
                    "{label}: scale {scale} out of bounds at t01={t01}"
                );
                if let Some(prev) = prev_scale {
                    assert!(
                        scale <= prev + 1e-5,
                        "{label}: scale increased at t01={t01}: {scale} then {prev}"
                    );
                }
                assert_eq!(
                    scale.to_bits(),
                    eased(t01).to_bits(),
                    "{label}: non-deterministic scale at t01={t01}"
                );
                let rotation = t01 * scale;
                if i == 0 {
                    first_rotation = rotation;
                }
                assert!(
                    rotation >= prev_rotation,
                    "{label}: cumulative rotation decreased at t01={t01}: {rotation} then {prev_rotation}"
                );
                prev_rotation = rotation;
                prev_scale = Some(scale);
            }
            assert!(
                prev_rotation > first_rotation,
                "{label}: cumulative rotation should advance from {first_rotation} to {prev_rotation}"
            );
        }
    }

    #[test]
    fn particle_tumble_angle_scales_eased_match_legacy_at_ends_and_ease_spin_rate() {
        type TumbleCurve = fn(f32) -> f32;
        let cases: [(TumbleCurve, TumbleCurve, f32, &str); 5] = [
            (
                casing_tumble_angle_scale_eased,
                casing_tumble_angle_scale,
                CASING_TUMBLE_DECAY,
                "casing",
            ),
            (
                muzzle_smoke_tumble_angle_scale_eased,
                muzzle_smoke_tumble_angle_scale,
                MUZZLE_SMOKE_TUMBLE_DECAY,
                "muzzle smoke",
            ),
            (
                chip_tumble_angle_scale_eased,
                chip_tumble_angle_scale,
                CHIP_TUMBLE_DECAY,
                "chip",
            ),
            (
                hit_pop_tumble_angle_scale_eased,
                hit_pop_tumble_angle_scale,
                HIT_POP_TUMBLE_DECAY,
                "hit pop",
            ),
            (
                dust_tumble_angle_scale_eased,
                dust_tumble_angle_scale,
                DUST_TUMBLE_DECAY,
                "dust",
            ),
        ];
        for (eased, legacy, d, label) in cases {
            // Endpoints and guards match the legacy curve exactly so spawn
            // orientation and end orientation are unchanged.
            for t01 in [0.0_f32, -0.5, 1.0, 2.0] {
                assert!(
                    (eased(t01) - legacy(t01)).abs() < 1e-6,
                    "{label}: endpoint mismatch at t01={t01}: eased {} vs legacy {}",
                    eased(t01),
                    legacy(t01)
                );
            }
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert!(
                    (eased(bad) - legacy(bad)).abs() < 1e-6,
                    "{label}: non-finite mismatch for {bad}: eased {} vs legacy {}",
                    eased(bad),
                    legacy(bad)
                );
            }
            // Interior: eased holds spin speed early, staying above legacy and
            // never exceeding 1.0.
            for t01 in [0.25_f32, 0.5, 0.75] {
                let e = eased(t01);
                let l = legacy(t01);
                assert!(
                    e >= l + 1e-3,
                    "{label}: eased {e} should stay above legacy {l} at t01={t01}"
                );
                assert!(
                    e <= 1.0 + 1e-5,
                    "{label}: eased {e} should not exceed 1.0 at t01={t01}"
                );
            }
            // Deterministic repeated evaluation.
            assert_eq!(
                eased(0.3).to_bits(),
                eased(0.3).to_bits(),
                "{label}: non-deterministic at 0.3"
            );
            // Instantaneous rate of the cumulative sweep s(t) = t * scale(t):
            // starts at 1.0, passes through 1 - d at mid-life, and ends at the
            // legacy residual 1 - 2d with zero slope (smoothstep rate).
            let eps = 1e-3_f32;
            let sweep = |t: f32| t * eased(t);
            let start_rate = (sweep(eps) - sweep(0.0)) / eps;
            let mid_rate = (sweep(0.5 + eps) - sweep(0.5 - eps)) / (2.0 * eps);
            let end_rate = (sweep(1.0) - sweep(1.0 - eps)) / eps;
            assert!(
                (start_rate - 1.0).abs() < 1e-3,
                "{label}: start rate {start_rate} should be ~1.0"
            );
            assert!(
                (mid_rate - (1.0 - d)).abs() < 1e-3,
                "{label}: mid rate {mid_rate} should be ~{}",
                1.0 - d
            );
            assert!(
                (end_rate - (1.0 - 2.0 * d)).abs() < 1e-3,
                "{label}: end rate {end_rate} should be ~{}",
                1.0 - 2.0 * d
            );
        }
    }

    #[test]
    fn spark_spawn_pop_pops_and_settles() {
        let s = SPARK_SPAWN_POP_S;
        assert!((s - 0.06).abs() < 1e-6, "window was {s}");
        let amp = SPARK_SPAWN_POP_AMP;
        assert!((amp - 0.35).abs() < 1e-6, "amp was {amp}");
        assert!(amp > 0.0 && amp <= 0.5, "amp {amp} out of sane range");
        assert!(s > 0.0, "window {s} must be positive");
        // Non-finite ages fall back to rest (1.0x).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(spark_spawn_pop(bad), 1.0, "bad input {bad}");
        }
        // Peak at and before spawn, then linear decay over the window.
        assert!((spark_spawn_pop(0.0) - (1.0 + amp)).abs() < 1e-6);
        assert!((spark_spawn_pop(-0.05) - (1.0 + amp)).abs() < 1e-6);
        assert!((spark_spawn_pop(0.0) - 1.35).abs() < 1e-6);
        assert!((spark_spawn_pop(s) - 1.0).abs() < 1e-6);
        assert!((spark_spawn_pop(s * 2.0) - 1.0).abs() < 1e-6);
        assert!((spark_spawn_pop(s * 0.25) - (1.0 + amp * 0.75)).abs() < 1e-5);
        assert!((spark_spawn_pop(s * 0.5) - (1.0 + amp * 0.5)).abs() < 1e-5);
        assert!((spark_spawn_pop(s * 0.75) - (1.0 + amp * 0.25)).abs() < 1e-5);
        // Just before the window closes the pop is nearly settled (continuous).
        assert!((spark_spawn_pop(s - 1e-4) - 1.0).abs() < 0.002);
        // Sweep: finite, bounded, non-increasing, deterministic.
        let samples = 100;
        let mut prev = f32::INFINITY;
        for i in 0..=samples {
            let age = s * i as f32 / samples as f32;
            let a = spark_spawn_pop(age);
            assert!(a.is_finite(), "non-finite pop at age={age}");
            assert!(
                a >= 1.0 - 1e-6 && a <= 1.0 + amp + 1e-5,
                "pop {a} out of bounds at age={age}"
            );
            assert!(prev >= a - 1e-6, "pop increased at age={age}: {a} > {prev}");
            prev = a;
            assert_eq!(a.to_bits(), spark_spawn_pop(age).to_bits());
        }
    }

    #[test]
    fn spark_spawn_pop_composes_with_fade_shrink() {
        let size = 0.04_f32;
        let life = 0.25_f32;
        let s = SPARK_SPAWN_POP_S;
        let amp = SPARK_SPAWN_POP_AMP;
        let baseline = |t: f32| size * (1.0 - t).clamp(0.0, 1.0).powf(0.4).max(0.05);
        for age in [0.0_f32, 0.015, 0.03, 0.045, 0.06, 0.1] {
            let t = (age / life).clamp(0.0, 1.0);
            let base = baseline(t);
            let pop = spark_spawn_pop(age);
            let scaled = base * pop;
            assert!(
                scaled.is_finite() && scaled > 0.0,
                "scaled size {scaled} invalid at age={age}"
            );
            if age == 0.0 {
                assert!((scaled - base * (1.0 + amp)).abs() < 1e-6);
                assert!(scaled > base);
            }
            if age >= s {
                assert_eq!(pop, 1.0);
                assert!((scaled - base).abs() < 1e-6);
            }
        }
        // Sweep across the whole pop window and past it.
        let samples = 79;
        for i in 0..=samples {
            let age = s * 3.5 * i as f32 / samples as f32;
            let t = (age / life).clamp(0.0, 1.0);
            let base = baseline(t);
            let pop = spark_spawn_pop(age);
            let scaled = base * pop;
            assert!(
                scaled.is_finite() && scaled > 0.0,
                "scaled size {scaled} invalid at age={age}"
            );
            assert!(scaled >= base - 1e-6, "scale shrank at age={age}");
            assert!(
                scaled <= base * (1.0 + amp) + 1e-5,
                "scale overshot at age={age}: {scaled}"
            );
            assert_eq!(scaled.to_bits(), (base * spark_spawn_pop(age)).to_bits());
        }
        // The fresh-spark pop is visibly bigger than the unpopped size.
        assert!(baseline(0.0) * amp > 0.01);
    }

    #[test]
    fn casing_spawn_pop_pops_and_settles() {
        let s = CASING_SPAWN_POP_S;
        assert!((s - 0.07).abs() < 1e-6, "window was {s}");
        let amp = CASING_SPAWN_POP_AMP;
        assert!((amp - 0.22).abs() < 1e-6, "amp was {amp}");
        assert!(amp > 0.0 && amp <= 0.5, "amp {amp} out of sane range");
        assert!(s > 0.0, "window {s} must be positive");
        // Non-finite ages fall back to rest (1.0x).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(casing_spawn_pop(bad), 1.0, "bad input {bad}");
        }
        // Peak at and before ejection, then linear decay over the window.
        assert!((casing_spawn_pop(0.0) - (1.0 + amp)).abs() < 1e-6);
        assert!((casing_spawn_pop(-0.05) - (1.0 + amp)).abs() < 1e-6);
        assert!((casing_spawn_pop(0.0) - 1.22).abs() < 1e-6);
        assert!((casing_spawn_pop(s) - 1.0).abs() < 1e-6);
        assert!((casing_spawn_pop(s * 2.0) - 1.0).abs() < 1e-6);
        assert!((casing_spawn_pop(s * 0.25) - (1.0 + amp * 0.75)).abs() < 1e-5);
        assert!((casing_spawn_pop(s * 0.5) - (1.0 + amp * 0.5)).abs() < 1e-5);
        assert!((casing_spawn_pop(s * 0.75) - (1.0 + amp * 0.25)).abs() < 1e-5);
        // Just before the window closes the pop is nearly settled (continuous).
        assert!((casing_spawn_pop(s - 1e-4) - 1.0).abs() < 0.002);
        // Sweep: finite, bounded, non-increasing, deterministic.
        let samples = 100;
        let mut prev = f32::INFINITY;
        for i in 0..=samples {
            let age = s * i as f32 / samples as f32;
            let a = casing_spawn_pop(age);
            assert!(a.is_finite(), "non-finite pop at age={age}");
            assert!(
                a >= 1.0 - 1e-6 && a <= 1.0 + amp + 1e-5,
                "pop {a} out of bounds at age={age}"
            );
            assert!(prev >= a - 1e-6, "pop increased at age={age}: {a} > {prev}");
            prev = a;
            assert_eq!(a.to_bits(), casing_spawn_pop(age).to_bits());
        }
    }

    #[test]
    fn casing_spawn_pop_composes_with_fade_shrink() {
        let size = 0.03_f32;
        let life = 0.8_f32;
        let s = CASING_SPAWN_POP_S;
        let amp = CASING_SPAWN_POP_AMP;
        let baseline = |t: f32| size * (1.0 - t).clamp(0.0, 1.0).powf(0.4).max(0.05);
        for age in [0.0_f32, 0.0175, 0.035, 0.0525, 0.07, 0.15] {
            let t = (age / life).clamp(0.0, 1.0);
            let base = baseline(t);
            let pop = casing_spawn_pop(age);
            let scaled = base * pop;
            assert!(
                scaled.is_finite() && scaled > 0.0,
                "scaled size {scaled} invalid at age={age}"
            );
            if age == 0.0 {
                assert!((scaled - base * (1.0 + amp)).abs() < 1e-6);
                assert!(scaled > base);
            }
            if age >= s {
                assert_eq!(pop, 1.0);
                assert!((scaled - base).abs() < 1e-6);
            }
        }
        // Sweep across the whole pop window and past it.
        let samples = 80 - 1;
        for i in 0..=samples {
            let age = s * 3.0 * i as f32 / samples as f32;
            let t = (age / life).clamp(0.0, 1.0);
            let base = baseline(t);
            let pop = casing_spawn_pop(age);
            let scaled = base * pop;
            assert!(
                scaled.is_finite() && scaled > 0.0,
                "scaled size {scaled} invalid at age={age}"
            );
            assert!(scaled >= base - 1e-6, "scale shrank at age={age}");
            assert!(
                scaled <= base * (1.0 + amp) + 1e-5,
                "scale overshot at age={age}: {scaled}"
            );
            assert_eq!(scaled.to_bits(), (base * casing_spawn_pop(age)).to_bits());
        }
        // The fresh-casing pop is noticeably bigger than the unpopped size.
        assert!(baseline(0.0) * amp > 0.005);
    }

    #[test]
    fn chip_spawn_pop_pops_and_settles() {
        let s = CHIP_SPAWN_POP_S;
        assert!((s - 0.05).abs() < 1e-6, "window was {s}");
        let amp = CHIP_SPAWN_POP_AMP;
        assert!((amp - 0.28).abs() < 1e-6, "amp was {amp}");
        assert!(amp > 0.0 && amp <= 0.5, "amp {amp} out of sane range");
        assert!(s > 0.0, "window {s} must be positive");
        // Non-finite ages fall back to rest (1.0x).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(chip_spawn_pop(bad), 1.0, "bad input {bad}");
        }
        // Peak at and before spawn, then linear decay over the window.
        assert!((chip_spawn_pop(0.0) - (1.0 + amp)).abs() < 1e-6);
        assert!((chip_spawn_pop(-0.05) - (1.0 + amp)).abs() < 1e-6);
        assert!((chip_spawn_pop(0.0) - 1.28).abs() < 1e-6);
        assert!((chip_spawn_pop(s) - 1.0).abs() < 1e-6);
        assert!((chip_spawn_pop(s * 2.0) - 1.0).abs() < 1e-6);
        assert!((chip_spawn_pop(s * 0.25) - (1.0 + amp * 0.75)).abs() < 1e-5);
        assert!((chip_spawn_pop(s * 0.5) - (1.0 + amp * 0.5)).abs() < 1e-5);
        assert!((chip_spawn_pop(s * 0.75) - (1.0 + amp * 0.25)).abs() < 1e-5);
        // Just before the window closes the pop is nearly settled (continuous).
        assert!((chip_spawn_pop(s - 1e-4) - 1.0).abs() < 0.003);
        // Sweep: finite, bounded, non-increasing, deterministic.
        let samples = 100;
        let mut prev = f32::INFINITY;
        for i in 0..=samples {
            let age = s * i as f32 / samples as f32;
            let a = chip_spawn_pop(age);
            assert!(a.is_finite(), "non-finite pop at age={age}");
            assert!(
                a >= 1.0 - 1e-6 && a <= 1.0 + amp + 1e-5,
                "pop {a} out of bounds at age={age}"
            );
            assert!(prev >= a - 1e-6, "pop increased at age={age}: {a} > {prev}");
            prev = a;
            assert_eq!(a.to_bits(), chip_spawn_pop(age).to_bits());
        }
    }

    #[test]
    fn chip_spawn_pop_composes_with_fade_shrink() {
        let s = CHIP_SPAWN_POP_S;
        let amp = CHIP_SPAWN_POP_AMP;
        for (size, name) in [(0.055_f32, "impact"), (0.08_f32, "death")] {
            let life = 0.4_f32;
            let baseline = |t: f32| size * (1.0 - t).clamp(0.0, 1.0).powf(0.4).max(0.05);
            for age in [0.0_f32, 0.0125, 0.025, 0.0375, 0.05, 0.1] {
                let t = (age / life).clamp(0.0, 1.0);
                let base = baseline(t);
                let pop = chip_spawn_pop(age);
                let scaled = base * pop;
                assert!(
                    scaled.is_finite() && scaled > 0.0,
                    "{name} scaled size {scaled} invalid at age={age}"
                );
                if age == 0.0 {
                    assert!(
                        (scaled - base * (1.0 + amp)).abs() < 1e-6,
                        "{name} peak mismatch at age={age}"
                    );
                    assert!(scaled > base, "{name} did not pop at age={age}");
                }
                if age >= s {
                    assert_eq!(pop, 1.0, "{name} pop did not settle at age={age}");
                    assert!(
                        (scaled - base).abs() < 1e-6,
                        "{name} settled size mismatch at age={age}"
                    );
                }
            }
            // The fresh-chip peak boost is visibly bigger than the unpopped
            // size.
            assert!(
                baseline(0.0) * amp > 0.01,
                "{name} chip pop boost too small"
            );
            // Sweep across the whole pop window and past it.
            let samples = 79;
            for i in 0..=samples {
                let age = s * 3.0 * i as f32 / samples as f32;
                let t = (age / life).clamp(0.0, 1.0);
                let base = baseline(t);
                let pop = chip_spawn_pop(age);
                let scaled = base * pop;
                assert!(
                    scaled.is_finite() && scaled > 0.0,
                    "{name} swept size {scaled} invalid at age={age}"
                );
                assert!(scaled >= base - 1e-6, "{name} scale shrank at age={age}");
                assert!(
                    scaled <= base * (1.0 + amp) + 1e-5,
                    "{name} scale overshot at age={age}: {scaled}"
                );
                assert_eq!(
                    scaled.to_bits(),
                    (base * chip_spawn_pop(age)).to_bits(),
                    "{name} scale not deterministic at age={age}"
                );
            }
        }
    }

    #[test]
    fn dust_spawn_pop_pops_and_settles() {
        let s = DUST_SPAWN_POP_S;
        assert!((s - 0.06).abs() < 1e-6, "window was {s}");
        let amp = DUST_SPAWN_POP_AMP;
        assert!((amp - 0.25).abs() < 1e-6, "amp was {amp}");
        assert!(amp > 0.0 && amp <= 0.5, "amp {amp} out of sane range");
        assert!(s > 0.0, "window {s} must be positive");
        // Non-finite ages fall back to rest (1.0x).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(dust_spawn_pop(bad), 1.0, "bad input {bad}");
        }
        // Peak at and before spawn, then linear decay over the window.
        assert!((dust_spawn_pop(0.0) - (1.0 + amp)).abs() < 1e-6);
        assert!((dust_spawn_pop(-0.05) - (1.0 + amp)).abs() < 1e-6);
        assert!((dust_spawn_pop(0.0) - 1.25).abs() < 1e-6);
        assert!((dust_spawn_pop(s) - 1.0).abs() < 1e-6);
        assert!((dust_spawn_pop(s * 2.0) - 1.0).abs() < 1e-6);
        assert!((dust_spawn_pop(s * 0.25) - (1.0 + amp * 0.75)).abs() < 1e-5);
        assert!((dust_spawn_pop(s * 0.5) - (1.0 + amp * 0.5)).abs() < 1e-5);
        assert!((dust_spawn_pop(s * 0.75) - (1.0 + amp * 0.25)).abs() < 1e-5);
        // Just before the window closes the pop is nearly settled (continuous).
        assert!((dust_spawn_pop(s - 1e-4) - 1.0).abs() < 0.003);
        // Sweep: finite, bounded, non-increasing, deterministic.
        let samples = 100;
        let mut prev = f32::INFINITY;
        for i in 0..=samples {
            let age = s * i as f32 / samples as f32;
            let a = dust_spawn_pop(age);
            assert!(a.is_finite(), "non-finite pop at age={age}");
            assert!(
                a >= 1.0 - 1e-6 && a <= 1.0 + amp + 1e-5,
                "pop {a} out of bounds at age={age}"
            );
            assert!(prev >= a - 1e-6, "pop increased at age={age}: {a} > {prev}");
            prev = a;
            assert_eq!(a.to_bits(), dust_spawn_pop(age).to_bits());
        }
    }

    #[test]
    fn dust_spawn_pop_composes_with_swell_shrink() {
        let s = DUST_SPAWN_POP_S;
        let amp = DUST_SPAWN_POP_AMP;
        let size = 0.06_f32;
        let grow = 2.0_f32;
        let life = 0.7_f32;
        let baseline = |t: f32| {
            let fade = (1.0 - t).clamp(0.0, 1.0);
            size * (1.0 + (grow - 1.0) * (t * 2.0).min(1.0)) * fade.sqrt().max(0.05)
        };
        for age in [0.0_f32, 0.015, 0.03, 0.045, 0.06, 0.1] {
            let t = (age / life).clamp(0.0, 1.0);
            let base = baseline(t);
            let pop = dust_spawn_pop(age);
            let scaled = base * pop;
            assert!(
                scaled.is_finite() && scaled > 0.0,
                "scaled size {scaled} invalid at age={age}"
            );
            if age == 0.0 {
                assert!((scaled - base * (1.0 + amp)).abs() < 1e-6);
                assert!(scaled > base);
            }
            if age >= s {
                assert_eq!(pop, 1.0);
                assert!((scaled - base).abs() < 1e-6);
            }
        }
        // The fresh-dust peak boost is visibly bigger than the unpopped size.
        assert!(baseline(0.0) * amp > 0.01);
        // Sweep across the whole pop window and past it.
        let samples = 79;
        for i in 0..=samples {
            let age = s * 3.0 * i as f32 / samples as f32;
            let t = (age / life).clamp(0.0, 1.0);
            let base = baseline(t);
            let scaled = base * dust_spawn_pop(age);
            assert!(
                scaled.is_finite() && scaled > 0.0,
                "swept size {scaled} invalid at age={age}"
            );
            assert!(scaled >= base - 1e-6, "scale shrank at age={age}");
            assert!(
                scaled <= base * (1.0 + amp) + 1e-5,
                "scale overshot at age={age}: {scaled}"
            );
            assert_eq!(
                scaled.to_bits(),
                (base * dust_spawn_pop(age)).to_bits(),
                "scale not deterministic at age={age}"
            );
        }
        // Mid-life the pop has settled, so the swell-then-shrink curve is
        // untouched bit-for-bit and peaks above the spawn size.
        let mid_age = 0.3_f32;
        let mid_t = (mid_age / life).clamp(0.0, 1.0);
        assert_eq!(dust_spawn_pop(mid_age), 1.0);
        let mid_base = baseline(mid_t);
        assert_eq!(
            mid_base.to_bits(),
            (mid_base * dust_spawn_pop(mid_age)).to_bits()
        );
        assert!(
            mid_base > baseline(0.0),
            "dust should swell past spawn size"
        );
    }

    #[test]
    fn muzzle_smoke_spawn_pop_pops_and_settles() {
        let s = MUZZLE_SMOKE_SPAWN_POP_S;
        assert!((s - 0.05).abs() < 1e-6, "window was {s}");
        let amp = MUZZLE_SMOKE_SPAWN_POP_AMP;
        assert!((amp - 0.20).abs() < 1e-6, "amp was {amp}");
        assert!(amp > 0.0 && amp <= 0.5, "amp {amp} out of sane range");
        assert!(s > 0.0, "window {s} must be positive");
        // Non-finite ages fall back to rest (1.0x).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(muzzle_smoke_spawn_pop(bad), 1.0, "bad input {bad}");
        }
        // Peak at and before spawn, then linear decay over the window.
        assert!((muzzle_smoke_spawn_pop(0.0) - (1.0 + amp)).abs() < 1e-6);
        assert!((muzzle_smoke_spawn_pop(-0.05) - (1.0 + amp)).abs() < 1e-6);
        assert!((muzzle_smoke_spawn_pop(0.0) - 1.20).abs() < 1e-6);
        assert!((muzzle_smoke_spawn_pop(s) - 1.0).abs() < 1e-6);
        assert!((muzzle_smoke_spawn_pop(s * 2.0) - 1.0).abs() < 1e-6);
        assert!((muzzle_smoke_spawn_pop(s * 0.25) - (1.0 + amp * 0.75)).abs() < 1e-5);
        assert!((muzzle_smoke_spawn_pop(s * 0.5) - (1.0 + amp * 0.5)).abs() < 1e-5);
        assert!((muzzle_smoke_spawn_pop(s * 0.75) - (1.0 + amp * 0.25)).abs() < 1e-5);
        // Just before the window closes the pop is nearly settled (continuous).
        assert!((muzzle_smoke_spawn_pop(s - 1e-4) - 1.0).abs() < 0.003);
        // Sweep: finite, bounded, non-increasing, deterministic.
        let samples = 100;
        let mut prev = f32::INFINITY;
        for i in 0..=samples {
            let age = s * i as f32 / samples as f32;
            let a = muzzle_smoke_spawn_pop(age);
            assert!(a.is_finite(), "non-finite pop at age={age}");
            assert!(
                a >= 1.0 - 1e-6 && a <= 1.0 + amp + 1e-5,
                "pop {a} out of bounds at age={age}"
            );
            assert!(prev >= a - 1e-6, "pop increased at age={age}: {a} > {prev}");
            prev = a;
            assert_eq!(a.to_bits(), muzzle_smoke_spawn_pop(age).to_bits());
        }
    }

    #[test]
    fn muzzle_smoke_spawn_pop_composes_with_swell_shrink() {
        let s = MUZZLE_SMOKE_SPAWN_POP_S;
        let amp = MUZZLE_SMOKE_SPAWN_POP_AMP;
        let size = 0.035_f32;
        let grow = 2.2_f32;
        let life = MUZZLE_SMOKE_LIFE_S;
        let baseline = |t: f32| {
            let fade = (1.0 - t).clamp(0.0, 1.0);
            size * (1.0 + (grow - 1.0) * (t * 2.0).min(1.0)) * fade.sqrt().max(0.05)
        };
        for age in [0.0_f32, 0.0125, 0.025, 0.0375, 0.05, 0.1] {
            let t = (age / life).clamp(0.0, 1.0);
            let base = baseline(t);
            let pop = muzzle_smoke_spawn_pop(age);
            let scaled = base * pop;
            assert!(
                scaled.is_finite() && scaled > 0.0,
                "scaled size {scaled} invalid at age={age}"
            );
            if age == 0.0 {
                assert!((scaled - base * (1.0 + amp)).abs() < 1e-6);
                assert!(scaled > base);
            }
            if age >= s {
                assert_eq!(pop, 1.0);
                assert!((scaled - base).abs() < 1e-6);
            }
        }
        // The fresh-wisp peak boost is visibly bigger than the unpopped size.
        assert!(baseline(0.0) * amp > 0.005);
        // Sweep across the whole pop window and past it.
        let samples = 79;
        for i in 0..=samples {
            let age = s * 3.0 * i as f32 / samples as f32;
            let t = (age / life).clamp(0.0, 1.0);
            let base = baseline(t);
            let scaled = base * muzzle_smoke_spawn_pop(age);
            assert!(
                scaled.is_finite() && scaled > 0.0,
                "swept size {scaled} invalid at age={age}"
            );
            assert!(scaled >= base - 1e-6, "scale shrank at age={age}");
            assert!(
                scaled <= base * (1.0 + amp) + 1e-5,
                "scale overshot at age={age}: {scaled}"
            );
            assert_eq!(
                scaled.to_bits(),
                (base * muzzle_smoke_spawn_pop(age)).to_bits(),
                "scale not deterministic at age={age}"
            );
        }
        // Mid-life the pop has settled, so the swell-then-shrink curve is
        // untouched bit-for-bit and peaks above the spawn size.
        let mid_age = 0.3_f32;
        let mid_t = (mid_age / life).clamp(0.0, 1.0);
        assert_eq!(muzzle_smoke_spawn_pop(mid_age), 1.0);
        let mid_base = baseline(mid_t);
        assert_eq!(
            mid_base.to_bits(),
            (mid_base * muzzle_smoke_spawn_pop(mid_age)).to_bits()
        );
        assert!(
            mid_base > baseline(0.0),
            "muzzle smoke should swell past spawn size"
        );
    }

    #[test]
    fn particle_spawn_pops_eased_settle_smoothly() {
        let spark_s = SPARK_SPAWN_POP_S;
        let spark_amp = SPARK_SPAWN_POP_AMP;
        let casing_s = CASING_SPAWN_POP_S;
        let casing_amp = CASING_SPAWN_POP_AMP;
        let chip_s = CHIP_SPAWN_POP_S;
        let chip_amp = CHIP_SPAWN_POP_AMP;
        let dust_s = DUST_SPAWN_POP_S;
        let dust_amp = DUST_SPAWN_POP_AMP;
        let smoke_s = MUZZLE_SMOKE_SPAWN_POP_S;
        let smoke_amp = MUZZLE_SMOKE_SPAWN_POP_AMP;
        assert!((spark_s - 0.06).abs() < 1e-6, "spark window {spark_s}");
        assert!((spark_amp - 0.35).abs() < 1e-6, "spark amp {spark_amp}");
        assert!((casing_s - 0.07).abs() < 1e-6, "casing window {casing_s}");
        assert!((casing_amp - 0.22).abs() < 1e-6, "casing amp {casing_amp}");
        assert!((chip_s - 0.05).abs() < 1e-6, "chip window {chip_s}");
        assert!((chip_amp - 0.28).abs() < 1e-6, "chip amp {chip_amp}");
        assert!((dust_s - 0.06).abs() < 1e-6, "dust window {dust_s}");
        assert!((dust_amp - 0.25).abs() < 1e-6, "dust amp {dust_amp}");
        assert!((smoke_s - 0.05).abs() < 1e-6, "smoke window {smoke_s}");
        assert!((smoke_amp - 0.20).abs() < 1e-6, "smoke amp {smoke_amp}");

        type PopFn = fn(f32) -> f32;
        let cases: [(&str, f32, f32, PopFn); 5] = [
            ("spark", spark_s, spark_amp, spark_spawn_pop_eased),
            ("casing", casing_s, casing_amp, casing_spawn_pop_eased),
            ("chip", chip_s, chip_amp, chip_spawn_pop_eased),
            ("dust", dust_s, dust_amp, dust_spawn_pop_eased),
            (
                "muzzle_smoke",
                smoke_s,
                smoke_amp,
                muzzle_smoke_spawn_pop_eased,
            ),
        ];
        for (name, s, amp, eased) in cases {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(eased(bad), 1.0, "{name}: bad input {bad}");
            }
            for age in [0.0_f32, -0.05] {
                let v = eased(age);
                assert!(
                    (v - (1.0 + amp)).abs() < 1e-6,
                    "{name}: expected full peak at age={age}, got {v}"
                );
            }
            for age in [s, s * 2.0] {
                let v = eased(age);
                assert!(
                    (v - 1.0).abs() < 1e-6,
                    "{name}: expected rest at age={age}, got {v}"
                );
            }
            let quarter = eased(s * 0.25);
            assert!(
                (quarter - (1.0 + amp * 0.5625)).abs() < 1e-5,
                "{name}: quarter-window pop {quarter}"
            );
            let half = eased(s * 0.5);
            assert!(
                (half - (1.0 + amp * 0.25)).abs() < 1e-5,
                "{name}: half-window pop {half}"
            );
            let three_quarter = eased(s * 0.75);
            assert!(
                (three_quarter - (1.0 + amp * 0.0625)).abs() < 1e-5,
                "{name}: three-quarter-window pop {three_quarter}"
            );
            let samples = 100;
            let mut prev = f32::INFINITY;
            for i in 0..=samples {
                let age = s * i as f32 / samples as f32;
                let v = eased(age);
                assert!(v.is_finite(), "{name}: non-finite pop at age={age}");
                assert!(
                    v >= 1.0 - 1e-5 && v <= 1.0 + amp + 1e-5,
                    "{name}: pop {v} out of bounds at age={age}"
                );
                assert!(
                    v <= prev + 1e-5,
                    "{name}: pop increased at age={age}: {v} > {prev}"
                );
                prev = v;
                assert_eq!(
                    v.to_bits(),
                    eased(age).to_bits(),
                    "{name}: nondeterministic"
                );
            }
        }
    }

    #[test]
    fn particle_spawn_pops_eased_match_legacy_and_settle_faster() {
        let spark_s = SPARK_SPAWN_POP_S;
        let spark_amp = SPARK_SPAWN_POP_AMP;
        let casing_s = CASING_SPAWN_POP_S;
        let casing_amp = CASING_SPAWN_POP_AMP;
        let chip_s = CHIP_SPAWN_POP_S;
        let chip_amp = CHIP_SPAWN_POP_AMP;
        let dust_s = DUST_SPAWN_POP_S;
        let dust_amp = DUST_SPAWN_POP_AMP;
        let smoke_s = MUZZLE_SMOKE_SPAWN_POP_S;
        let smoke_amp = MUZZLE_SMOKE_SPAWN_POP_AMP;

        type PopFn = fn(f32) -> f32;
        let cases: [(&str, f32, f32, PopFn, PopFn); 5] = [
            (
                "spark",
                spark_s,
                spark_amp,
                spark_spawn_pop_eased,
                spark_spawn_pop,
            ),
            (
                "casing",
                casing_s,
                casing_amp,
                casing_spawn_pop_eased,
                casing_spawn_pop,
            ),
            (
                "chip",
                chip_s,
                chip_amp,
                chip_spawn_pop_eased,
                chip_spawn_pop,
            ),
            (
                "dust",
                dust_s,
                dust_amp,
                dust_spawn_pop_eased,
                dust_spawn_pop,
            ),
            (
                "muzzle_smoke",
                smoke_s,
                smoke_amp,
                muzzle_smoke_spawn_pop_eased,
                muzzle_smoke_spawn_pop,
            ),
        ];
        for (name, s, amp, eased, legacy) in cases {
            for age in [0.0_f32, -0.05, s, s * 2.0] {
                let e = eased(age);
                let l = legacy(age);
                assert!(
                    (e - l).abs() < 1e-6,
                    "{name}: endpoint mismatch at age={age}: eased {e} legacy {l}"
                );
            }
            for age in [s * 0.25, s * 0.5, s * 0.75] {
                let e = eased(age);
                let l = legacy(age);
                assert!(
                    e <= l - 1e-3,
                    "{name}: eased {e} should settle faster than legacy {l} at age={age}"
                );
                assert!(
                    l <= 1.0 + amp + 1e-6,
                    "{name}: legacy {l} above peak at age={age}"
                );
                assert!(e >= 1.0 - 1e-5, "{name}: eased {e} below rest at age={age}");
            }
            let near_end = eased(s - 1e-4);
            assert!(
                (near_end - 1.0).abs() < 1e-4,
                "{name}: near-end pop {near_end} at age={}",
                s - 1e-4
            );
            let probe = s * 0.3;
            let eased_a = eased(probe);
            let eased_b = eased(probe);
            assert_eq!(
                eased_a.to_bits(),
                eased_b.to_bits(),
                "{name}: eased nondeterministic at probe age"
            );
            let legacy_a = legacy(probe);
            let legacy_b = legacy(probe);
            assert_eq!(
                legacy_a.to_bits(),
                legacy_b.to_bits(),
                "{name}: legacy nondeterministic at probe age"
            );
        }
    }

    #[test]
    fn particle_swell_progress_eased_settles_smoothly() {
        let small = 0.01_f32;
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                particle_swell_progress_eased(bad),
                0.0,
                "non-finite t01 {bad}"
            );
        }
        for t in [0.0_f32, -0.5] {
            assert_eq!(particle_swell_progress_eased(t), 0.0);
        }
        for (t, expected) in [(0.125_f32, 0.15625_f32), (0.25, 0.5), (0.375, 0.84375)] {
            let v = particle_swell_progress_eased(t);
            assert!(
                (v - expected).abs() < 1e-6,
                "progress at t={t}: {v} != {expected}"
            );
        }
        for t in [0.5_f32, 0.75, 1.0, 2.0] {
            assert_eq!(particle_swell_progress_eased(t), 1.0);
        }
        let near_start = particle_swell_progress_eased(0.005);
        assert!(
            near_start >= 0.0 && near_start <= small * 0.1,
            "near-start progress {near_start}"
        );
        let near_mid = particle_swell_progress_eased(0.495);
        assert!(
            (0.999..=1.0 + 1e-5).contains(&near_mid),
            "near-mid progress {near_mid}"
        );
        let samples = 100;
        let mut prev = f32::NEG_INFINITY;
        for i in 0..=samples {
            let t = i as f32 / 99.0;
            let v = particle_swell_progress_eased(t);
            assert!(v.is_finite(), "non-finite progress at t={t}");
            assert!(
                (-1e-5..=1.0 + 1e-5).contains(&v),
                "progress {v} out of bounds at t={t}"
            );
            assert!(
                v >= prev - 1e-5,
                "progress decreased at t={t}: {v} < {prev}"
            );
            prev = v;
        }
        let probe = 0.3_f32;
        let a = particle_swell_progress_eased(probe);
        let b = particle_swell_progress_eased(probe);
        assert_eq!(a.to_bits(), b.to_bits());

        // Size helper guards and values.
        let base = 0.06_f32;
        let grow = 2.0_f32;
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                particle_swell_size_eased(bad, 0.25, grow),
                0.0,
                "non-finite base {bad}"
            );
            assert_eq!(
                particle_swell_size_eased(bad, 0.5, 2.2),
                0.0,
                "non-finite base {bad}"
            );
        }
        assert_eq!(particle_swell_size_eased(-base, 0.25, grow), 0.0);
        for t in [-0.5_f32, 0.0] {
            assert!(
                (particle_swell_size_eased(base, t, grow) - base).abs() < 1e-6,
                "negative/zero t={t}"
            );
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                (particle_swell_size_eased(base, bad, grow) - base).abs() < 1e-6,
                "non-finite t={bad} swell"
            );
            assert!(
                (particle_swell_size_eased(base, bad, 1.0) - base).abs() < 1e-6,
                "non-finite t={bad} neutral"
            );
        }
        let expired = particle_swell_size_eased(base, 1.0, grow);
        assert!(
            (expired - base * grow * 0.05).abs() < 1e-6,
            "expired size {expired}"
        );
        assert!((expired - 0.006).abs() < 1e-6);
        let at_0125 = base * 1.15625 * 0.875_f32.sqrt();
        assert!((at_0125 - 0.064894).abs() < 1e-5);
        let v_0125 = particle_swell_size_eased(base, 0.125, grow);
        assert!(
            (v_0125 - at_0125).abs() < 1e-5,
            "t=0.125 size {v_0125} != {at_0125}"
        );
        let at_025 = base * 1.5 * 0.75_f32.sqrt();
        assert!((at_025 - 0.077942).abs() < 1e-5);
        let v_025 = particle_swell_size_eased(base, 0.25, grow);
        assert!(
            (v_025 - at_025).abs() < 1e-5,
            "t=0.25 size {v_025} != {at_025}"
        );
        let at_0375 = base * 1.84375 * 0.625_f32.sqrt();
        assert!((at_0375 - 0.087457).abs() < 1e-5);
        let v_0375 = particle_swell_size_eased(base, 0.375, grow);
        assert!(
            (v_0375 - at_0375).abs() < 1e-5,
            "t=0.375 size {v_0375} != {at_0375}"
        );
        let at_05 = base * 2.0 * 0.5_f32.sqrt();
        assert!((at_05 - 0.084853).abs() < 1e-5);
        let v_05 = particle_swell_size_eased(base, 0.5, grow);
        assert!((v_05 - at_05).abs() < 1e-5, "t=0.5 size {v_05} != {at_05}");
        let at_grow22 = base * 1.6 * 0.75_f32.sqrt();
        assert!((at_grow22 - 0.083138).abs() < 1e-5);
        let v_grow22 = particle_swell_size_eased(base, 0.25, 2.2);
        assert!(
            (v_grow22 - at_grow22).abs() < 1e-5,
            "grow 2.2 size {v_grow22} != {at_grow22}"
        );
        let neutral = base * 0.75_f32.sqrt();
        for neutral_grow in [1.0_f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5] {
            let v = particle_swell_size_eased(base, 0.25, neutral_grow);
            assert!(
                (v - neutral).abs() < 1e-6,
                "neutral grow {neutral_grow} size {v} != {neutral}"
            );
        }
        let mut prev = 0.0_f32;
        for i in 0..=samples {
            let t = i as f32 / 99.0;
            let v = particle_swell_size_eased(base, t, grow);
            assert!(v.is_finite(), "non-finite size at t={t}");
            assert!(
                v >= 0.0 && v <= base * grow + 1e-6,
                "size {v} out of bounds at t={t}"
            );
            prev = v;
        }
        assert!(prev > 0.0);
        let probe_size = particle_swell_size_eased(0.06, 0.423, 2.2);
        let probe_size_b = particle_swell_size_eased(0.06, 0.423, 2.2);
        assert_eq!(probe_size.to_bits(), probe_size_b.to_bits());
    }

    #[test]
    fn particle_swell_size_eased_matches_legacy_ramp_at_ends_and_midpoint() {
        let base = 0.06_f32;
        let small = 0.01_f32;
        for grow in [2.0_f32, 2.2] {
            let legacy = |t: f32| {
                base * (1.0 + (grow - 1.0) * (t * 2.0).min(1.0))
                    * (1.0 - t).max(0.0).sqrt().max(0.05)
            };
            for t in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
                let eased = particle_swell_size_eased(base, t, grow);
                let lin = legacy(t);
                assert!(
                    (eased - lin).abs() < 1e-6,
                    "grow {grow}: mismatch at t={t}: eased {eased} legacy {lin}"
                );
            }
            let early_eased = particle_swell_size_eased(base, 0.125, grow);
            let early_legacy = legacy(0.125);
            assert!(
                early_eased <= early_legacy - small * 0.1,
                "grow {grow}: eased {early_eased} not gentler than legacy {early_legacy} at t=0.125"
            );
            assert!(early_eased > 0.0);
            let late_eased = particle_swell_size_eased(base, 0.375, grow);
            let late_legacy = legacy(0.375);
            assert!(
                late_eased >= late_legacy + small * 0.1,
                "grow {grow}: eased {late_eased} not above legacy {late_legacy} at t=0.375"
            );
            assert!(late_eased <= base * grow + 1e-6);
            let samples = 200;
            for i in 0..=samples {
                let t = i as f32 / 199.0;
                let v = particle_swell_size_eased(base, t, grow);
                assert!(v.is_finite(), "grow {grow}: non-finite size at t={t}");
                assert!(v >= 0.0, "grow {grow}: negative size {v} at t={t}");
                assert!(
                    v <= base * grow + 1e-6,
                    "grow {grow}: size {v} overshot at t={t}"
                );
            }
            for t in [0.0_f32, 0.25, 0.5, 1.0] {
                let eased = particle_swell_size_eased(base, t, grow);
                let lin = legacy(t);
                assert!(
                    (eased - lin).abs() < 1e-6,
                    "grow {grow}: sweep parity at t={t}: eased {eased} legacy {lin}"
                );
            }
        }
        let a = particle_swell_size_eased(0.06, 0.31, 2.0);
        let b = particle_swell_size_eased(0.06, 0.31, 2.0);
        assert_eq!(a.to_bits(), b.to_bits());
    }

    #[test]
    fn decal_placement_up_normal_offsets_along_y() {
        let point = Vec3::new(2.0, 3.0, -4.0);
        let (pos, rot) = decal_placement(point, Vec3::Y);
        let expected = point + Vec3::new(0.0, DECAL_SURFACE_OFFSET_M, 0.0);
        assert!((pos - expected).length() < 1e-5);
        let mapped = rot.mul_vec3(Vec3::Y);
        assert!(
            (mapped - Vec3::Y).length() < 1e-5,
            "rotation should map +Y to +Y, got {mapped}"
        );
    }

    #[test]
    fn decal_placement_horizontal_and_oblique_normals_map_up_onto_normal() {
        for normal in [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::NEG_Z,
            Vec3::Z,
            Vec3::new(1.0, 1.0, 0.0).normalize(),
            Vec3::new(-0.3, 0.8, 0.52).normalize(),
        ] {
            let n = normal.normalize();
            let point = Vec3::new(1.0, -2.0, 0.5);
            let (pos, rot) = decal_placement(point, n);
            assert!(
                (pos - (point + n * DECAL_SURFACE_OFFSET_M)).length() < 1e-5,
                "offset wrong for normal {n}: {pos}"
            );
            let mapped = rot.mul_vec3(Vec3::Y);
            assert!(
                (mapped - n).length() < 1e-5,
                "rotation should map +Y onto {n}, got {mapped}"
            );
            assert!(
                pos.is_finite()
                    && rot.x.is_finite()
                    && rot.y.is_finite()
                    && rot.z.is_finite()
                    && rot.w.is_finite()
            );
        }
    }

    #[test]
    fn decal_placement_degenerate_normals_and_points_stay_finite() {
        let point = Vec3::new(4.0, 5.0, 6.0);
        for bad in [
            Vec3::ZERO,
            Vec3::NAN,
            Vec3::new(f32::INFINITY, 0.0, 0.0),
            Vec3::new(0.0, f32::NEG_INFINITY, 1.0),
        ] {
            let (pos, rot) = decal_placement(point, bad);
            let expected = point + Vec3::new(0.0, DECAL_SURFACE_OFFSET_M, 0.0);
            assert!(
                (pos - expected).length() < 1e-5,
                "bad normal {bad:?} should fall back to +Y, got {pos}"
            );
            let mapped = rot.mul_vec3(Vec3::Y);
            assert!((mapped - Vec3::Y).length() < 1e-5);
        }
        // Non-finite point falls back to ZERO, then offsets by +Y.
        for bad_point in [
            Vec3::NAN,
            Vec3::new(f32::INFINITY, 0.0, 0.0),
            Vec3::new(0.0, f32::NEG_INFINITY, 0.0),
        ] {
            let (pos, rot) = decal_placement(bad_point, Vec3::Y);
            assert!(pos.is_finite(), "non-finite pos for {bad_point:?}: {pos}");
            assert!(
                (pos - Vec3::new(0.0, DECAL_SURFACE_OFFSET_M, 0.0)).length() < 1e-5,
                "expected +Y offset from origin, got {pos}"
            );
            assert!(rot.is_finite());
        }
    }

    #[test]
    fn decal_next_slot_round_robins_and_wraps() {
        assert_eq!(decal_next_slot(0), 1);
        assert_eq!(decal_next_slot(1), 2);
        assert_eq!(decal_next_slot(DECAL_POOL - 1), 0);
        assert_eq!(decal_next_slot(DECAL_POOL), 1);
        // Deterministic cycle over the whole pool returns to the start.
        let mut slot = 0;
        for _ in 0..DECAL_POOL {
            slot = decal_next_slot(slot);
        }
        assert_eq!(slot, 0);
        assert_eq!(decal_next_slot(0), 1);
    }

    #[test]
    fn impact_decal_queues_one_event_with_pos_and_normal() {
        let mut q = VfxQueue::default();
        let pos = Vec3::new(1.5, 2.0, -3.25);
        let normal = Vec3::new(0.0, 0.0, -1.0);
        q.impact_decal(pos, normal);
        assert_eq!(q.events.len(), 1);
        match q.events[0] {
            VfxEvent::ImpactDecal {
                pos: p,
                normal: n,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(n, normal);
                assert_eq!(size_scale, 1.0);
                assert_eq!(life_scale, 1.0);
            }
            other => panic!("expected ImpactDecal, got {other:?}"),
        }
    }

    #[test]
    fn decal_weapon_scale_per_weapon_and_catalog() {
        // Rifle baseline and unknown/empty fallbacks.
        assert_eq!(decal_weapon_scale("rifle"), 1.0);
        assert_eq!(decal_weapon_scale(""), 1.0);
        assert_eq!(decal_weapon_scale("plasma-launcher"), 1.0);
        // Exact per-weapon multipliers.
        assert!((decal_weapon_scale("sniper") - 1.35).abs() < 1e-6);
        assert!((decal_weapon_scale("shotgun") - 1.3).abs() < 1e-6);
        assert!((decal_weapon_scale("lmg") - 1.15).abs() < 1e-6);
        assert!((decal_weapon_scale("smg") - 0.85).abs() < 1e-6);
        // Heavy guns leave bigger scorch marks, SMG smaller ones.
        assert!(
            decal_weapon_scale("smg") < decal_weapon_scale("rifle")
                && decal_weapon_scale("rifle") < decal_weapon_scale("lmg")
                && decal_weapon_scale("lmg") < decal_weapon_scale("shotgun")
                && decal_weapon_scale("shotgun") < decal_weapon_scale("sniper")
        );
        // Every catalog weapon maps to a finite, positive in-range multiplier.
        for w in crate::game::weapon_catalog() {
            let s = decal_weapon_scale(&w.id);
            assert!(s.is_finite(), "non-finite scale for {}", w.id);
            assert!(s > 0.0, "non-positive scale for {}", w.id);
            assert!(
                (0.5..=1.5).contains(&s),
                "scale {} out of range for {}",
                s,
                w.id
            );
        }
        // Deterministic.
        for id in ["smg", "rifle", "lmg", "shotgun", "sniper", "", "unknown"] {
            assert_eq!(decal_weapon_scale(id), decal_weapon_scale(id));
        }
    }

    #[test]
    fn impact_decal_for_records_weapon_scale() {
        let mut q = VfxQueue::default();
        let pos = Vec3::new(1.0, 2.0, 3.0);
        let normal = Vec3::new(0.0, 0.0, -1.0);
        q.impact_decal_for(pos, normal, "sniper");
        assert_eq!(q.events.len(), 1);
        match q.events[0] {
            VfxEvent::ImpactDecal {
                pos: p,
                normal: n,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(n, normal);
                assert!((size_scale - 1.35).abs() < 1e-6);
                assert!(size_scale.is_finite());
                assert!((life_scale - 1.25).abs() < 1e-6);
                assert!(life_scale.is_finite());
            }
            other => panic!("expected ImpactDecal, got {other:?}"),
        }
        // Legacy API keeps the neutral 1.0 size and life scales.
        q.impact_decal(Vec3::ZERO, Vec3::Y);
        assert_eq!(q.events.len(), 2);
        match q.events[1] {
            VfxEvent::ImpactDecal {
                pos: p,
                normal: n,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, Vec3::ZERO);
                assert_eq!(n, Vec3::Y);
                assert_eq!(size_scale, 1.0);
                assert_eq!(life_scale, 1.0);
            }
            other => panic!("expected ImpactDecal, got {other:?}"),
        }
        // SMG shrinks both scorch size and lifetime.
        q.impact_decal_for(pos, normal, "smg");
        assert_eq!(q.events.len(), 3);
        match q.events[2] {
            VfxEvent::ImpactDecal {
                pos: p,
                normal: n,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(n, normal);
                assert!((size_scale - 0.85).abs() < 1e-6);
                assert!((life_scale - 0.85).abs() < 1e-6);
            }
            other => panic!("expected ImpactDecal, got {other:?}"),
        }
        // Unknown and empty ids fall back to the rifle baseline.
        for (i, id) in ["plasma-launcher", ""].into_iter().enumerate() {
            q.impact_decal_for(pos, normal, id);
            assert_eq!(q.events.len(), 4 + i);
            match q.events[3 + i] {
                VfxEvent::ImpactDecal {
                    pos: p,
                    normal: n,
                    size_scale,
                    life_scale,
                } => {
                    assert_eq!(p, pos);
                    assert_eq!(n, normal);
                    assert_eq!(size_scale, 1.0);
                    assert_eq!(life_scale, 1.0);
                }
                other => panic!("expected ImpactDecal, got {other:?}"),
            }
        }
        // Deterministic: identical queues produce identical events.
        let mut a = VfxQueue::default();
        let mut b = VfxQueue::default();
        a.impact_decal_for(pos, normal, "lmg");
        b.impact_decal_for(pos, normal, "lmg");
        assert_eq!(a.events.len(), 1);
        assert_eq!(b.events.len(), 1);
        match (&a.events[0], &b.events[0]) {
            (
                VfxEvent::ImpactDecal {
                    pos: pa,
                    normal: na,
                    size_scale: sa,
                    life_scale: la,
                },
                VfxEvent::ImpactDecal {
                    pos: pb,
                    normal: nb,
                    size_scale: sb,
                    life_scale: lb,
                },
            ) => {
                assert_eq!(pa, pb);
                assert_eq!(na, nb);
                assert_eq!(sa, sb);
                assert_eq!(la, lb);
                assert!((*sa - 1.15).abs() < 1e-6 && sa.is_finite());
                assert!((*la - 1.15).abs() < 1e-6 && la.is_finite());
            }
            other => panic!("expected two ImpactDecal events, got {other:?}"),
        }
    }

    #[test]
    fn decal_weapon_scale_keeps_scaled_size_bounded() {
        let lo = DECAL_SIZE_M * 0.85 * 0.5;
        let hi = DECAL_SIZE_M * 1.15 * 1.5;
        let jitters = [0.0f32, 0.25, 0.5, 0.75, 1.0];
        for j in jitters {
            for w in crate::game::weapon_catalog() {
                let s = decal_size(j) * sanitize_impact_scale(decal_weapon_scale(&w.id));
                assert!(s.is_finite() && s > 0.0, "bad size {s} for {}", w.id);
                assert!(
                    s >= lo - 1e-6 && s <= hi + 1e-6,
                    "size {s} out of range [{lo}, {hi}] for {} j={j}",
                    w.id
                );
            }
            // Same jitter: snipers leave larger decals than the SMG.
            let sniper = decal_size(j) * sanitize_impact_scale(decal_weapon_scale("sniper"));
            let smg = decal_size(j) * sanitize_impact_scale(decal_weapon_scale("smg"));
            assert!(
                sniper > smg,
                "j={j}: sniper {sniper} should exceed smg {smg}"
            );
        }
        // Bad stored scales sanitize into range and still produce sane sizes.
        let bad_scales = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -4.0, 99.0];
        for bad in bad_scales {
            let scale = sanitize_impact_scale(bad);
            assert!(scale.is_finite(), "sanitized scale not finite for {bad}");
            assert!(
                (0.5..=1.5).contains(&scale),
                "sanitized scale {scale} out of range for {bad}"
            );
            for j in jitters {
                let s = decal_size(j) * scale;
                assert!(
                    s.is_finite() && s > 0.0 && s >= lo - 1e-6 && s <= hi + 1e-6,
                    "bad size {s} for bad scale {bad} j={j}"
                );
            }
        }
        // Deterministic.
        for j in jitters {
            for id in ["smg", "rifle", "lmg", "shotgun", "sniper", "", "unknown"] {
                let a = decal_size(j) * sanitize_impact_scale(decal_weapon_scale(id));
                let b = decal_size(j) * sanitize_impact_scale(decal_weapon_scale(id));
                assert_eq!(a, b);
            }
        }
    }

    #[test]
    fn decal_orientation_aligns_y_with_normal_for_any_spin() {
        for normal in [
            Vec3::Y,
            Vec3::X,
            Vec3::NEG_Z,
            Vec3::new(1.0, 1.0, 0.0).normalize(),
        ] {
            let n = normal.normalize();
            for spin in [0.0, 0.7, 2.5, -1.2] {
                let q = decal_orientation(normal, spin);
                assert!(q.is_finite(), "non-finite quat for {normal} spin {spin}");
                let mapped = q.mul_vec3(Vec3::Y);
                assert!(
                    (mapped - n).length() < 1e-4,
                    "spin {spin} should keep +Y on {n}, got {mapped}"
                );
            }
            let base = decal_orientation(normal, 0.0);
            for bad_spin in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let q = decal_orientation(normal, bad_spin);
                assert!((q.x - base.x).abs() < 1e-6, "bad spin x: {q:?}");
                assert!((q.y - base.y).abs() < 1e-6, "bad spin y: {q:?}");
                assert!((q.z - base.z).abs() < 1e-6, "bad spin z: {q:?}");
                assert!((q.w - base.w).abs() < 1e-6, "bad spin w: {q:?}");
            }
        }
        // Zero / NaN / infinite normals fall back to +Y, whatever the spin.
        for bad in [Vec3::ZERO, Vec3::NAN, Vec3::new(f32::INFINITY, 0.0, 0.0)] {
            for spin in [0.0, 0.9] {
                let q = decal_orientation(bad, spin);
                assert!(q.is_finite());
                let mapped = q.mul_vec3(Vec3::Y);
                assert!(
                    (mapped - Vec3::Y).length() < 1e-4,
                    "bad normal {bad:?} spin {spin} should fall back to +Y, got {mapped}"
                );
            }
        }
    }

    #[test]
    fn decal_orientation_spins_in_plane() {
        let q0 = decal_orientation(Vec3::Y, 0.0);
        let q90 = decal_orientation(Vec3::Y, std::f32::consts::FRAC_PI_2);
        let x0 = q0.mul_vec3(Vec3::X);
        let x90 = q90.mul_vec3(Vec3::X);
        assert!(
            x0.dot(x90).abs() < 1e-4,
            "expected ~90 deg in-plane spin, dot {}",
            x0.dot(x90)
        );
        for x in [x0, x90] {
            assert!((x.length() - 1.0).abs() < 1e-4, "not unit length: {x}");
            assert!(x.dot(Vec3::Y).abs() < 1e-4, "not perpendicular: {x}");
        }
        // On a wall normal the spin still stays perpendicular to the normal.
        let n = Vec3::NEG_Z;
        let a = decal_orientation(n, 0.0).mul_vec3(Vec3::X);
        let b = decal_orientation(n, std::f32::consts::FRAC_PI_2).mul_vec3(Vec3::X);
        assert!(a.dot(b).abs() < 1e-4, "wall spin dot {}", a.dot(b));
        assert!(a.dot(n).abs() < 1e-4, "wall a dot {a}");
        assert!(b.dot(n).abs() < 1e-4, "wall b dot {b}");
    }

    #[test]
    fn decal_size_jitters_and_clamps() {
        let lo = 0.85 * DECAL_SIZE_M;
        let hi = 1.15 * DECAL_SIZE_M;
        assert!((decal_size(0.0) - lo).abs() < 1e-5);
        assert!((decal_size(1.0) - hi).abs() < 1e-5);
        assert!((decal_size(0.5) - DECAL_SIZE_M).abs() < 1e-5);
        assert!((decal_size(-1.0) - lo).abs() < 1e-5);
        assert!((decal_size(2.0) - hi).abs() < 1e-5);
        let nan = decal_size(f32::NAN);
        assert!(
            nan.is_finite() && (nan - DECAL_SIZE_M).abs() < 1e-5,
            "NaN should map to DECAL_SIZE_M, got {nan}"
        );
        for i in 0..=100 {
            let s = decal_size(i as f32 / 100.0);
            assert!(s.is_finite(), "size not finite: {s}");
            assert!(
                s >= lo - 1e-6 && s <= hi + 1e-6,
                "size {s} out of range [{lo}, {hi}]"
            );
        }
        for raw in [f32::NEG_INFINITY, f32::INFINITY] {
            let s = decal_size(raw);
            assert!(s.is_finite() && s >= lo - 1e-6 && s <= hi + 1e-6);
        }
    }

    #[test]
    fn decal_fade_scale_holds_fades_and_guards() {
        assert_eq!(DECAL_HOLD_S, 10.0);
        assert_eq!(DECAL_FADE_S, 2.0);
        assert_eq!(DECAL_LIFETIME_S, 12.0);
        assert_eq!(DECAL_LIFETIME_S, DECAL_HOLD_S + DECAL_FADE_S);
        assert_eq!(decal_fade_scale(0.0), 1.0);
        assert_eq!(decal_fade_scale(5.0), 1.0);
        assert_eq!(decal_fade_scale(DECAL_HOLD_S), 1.0);
        assert!((decal_fade_scale(10.5) - 0.75).abs() < 1e-5);
        assert!((decal_fade_scale(11.0) - 0.5).abs() < 1e-5);
        assert!((decal_fade_scale(11.9) - 0.05).abs() < 1e-5);
        assert_eq!(decal_fade_scale(DECAL_LIFETIME_S), 0.0);
        assert_eq!(decal_fade_scale(13.0), 0.0);
        for neg in [-0.5, -1e6] {
            assert_eq!(decal_fade_scale(neg), 1.0, "negative age {neg}");
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(decal_fade_scale(bad), 0.0, "non-finite age {bad}");
        }
        let mut prev = f32::INFINITY;
        for i in 0..=185 {
            let t = i as f32 * 0.07;
            if t > 13.0 {
                break;
            }
            let s = decal_fade_scale(t);
            assert!(s.is_finite(), "scale not finite at {t}: {s}");
            assert!((0.0..=1.0).contains(&s), "scale {s} out of range at {t}");
            assert!(s <= prev + 1e-6, "scale increased at {t}: {prev} -> {s}");
            assert_eq!(s, decal_fade_scale(t), "not deterministic at {t}");
            prev = s;
        }
    }

    #[test]
    fn decal_fade_scale_linear_over_fade_window() {
        for k in 0..=10 {
            let age = DECAL_HOLD_S + DECAL_FADE_S * k as f32 / 10.0;
            let expected = 1.0 - k as f32 / 10.0;
            let s = decal_fade_scale(age);
            assert!(
                (s - expected).abs() < 1e-5,
                "k={k} age={age}: got {s}, expected {expected}"
            );
        }
        assert_eq!(decal_fade_scale(DECAL_HOLD_S), 1.0);
        assert_eq!(decal_fade_scale(DECAL_LIFETIME_S), 0.0);
    }

    #[test]
    fn decal_life_scale_biases_heavy_and_smg() {
        let sniper = decal_life_scale("sniper");
        let lmg = decal_life_scale("lmg");
        let shotgun = decal_life_scale("shotgun");
        let smg = decal_life_scale("smg");
        let rifle = decal_life_scale("rifle");
        let empty = decal_life_scale("");
        let unknown = decal_life_scale("railgun");
        // Exact per-weapon multipliers.
        assert!((sniper - 1.25).abs() < 1e-6, "sniper {sniper}");
        assert!((lmg - 1.15).abs() < 1e-6, "lmg {lmg}");
        assert!((shotgun - 1.1).abs() < 1e-6, "shotgun {shotgun}");
        assert!((smg - 0.85).abs() < 1e-6, "smg {smg}");
        assert_eq!(rifle, 1.0);
        assert_eq!(empty, 1.0);
        assert_eq!(unknown, 1.0);
        // Heavy weapons linger longer; the SMG clears faster.
        assert!(
            sniper > lmg && lmg > shotgun && shotgun > rifle && rifle > smg,
            "ordering sniper={sniper} lmg={lmg} shotgun={shotgun} rifle={rifle} smg={smg}"
        );
        // Every result is finite, positive and within the documented bounds.
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"] {
            let s = decal_life_scale(id);
            assert!(s.is_finite(), "non-finite life scale for {id}");
            assert!(s > 0.0, "non-positive life scale for {id}");
            assert!(
                (0.8..=1.3).contains(&s),
                "life scale {s} out of range for {id}"
            );
            assert_eq!(s, decal_life_scale(id), "not deterministic for {id}");
        }
        // Every catalog weapon maps to a finite, positive in-range multiplier.
        for w in crate::game::weapon_catalog() {
            let s = decal_life_scale(&w.id);
            assert!(s.is_finite(), "non-finite life scale for {}", w.id);
            assert!(s > 0.0, "non-positive life scale for {}", w.id);
            assert!(
                (0.8..=1.3).contains(&s),
                "life scale {s} out of range for {}",
                w.id
            );
        }
    }

    #[test]
    fn decal_fade_scale_scaled_matches_base_at_one() {
        let ages = [
            0.0,
            2.5,
            10.0,
            10.5,
            11.0,
            11.5,
            12.0,
            15.0,
            -1.0,
            f32::NAN,
            f32::INFINITY,
        ];
        for age in ages {
            let base = decal_fade_scale(age);
            let unit = decal_fade_scale_scaled(age, 1.0);
            assert!(
                (unit - base).abs() < 1e-6,
                "age {age}: scaled {unit} vs base {base}"
            );
            let nan_scale = decal_fade_scale_scaled(age, f32::NAN);
            assert!(
                (nan_scale - base).abs() < 1e-6,
                "age {age}: NaN scale {nan_scale} vs base {base}"
            );
            let inf_scale = decal_fade_scale_scaled(age, f32::INFINITY);
            assert!(
                (inf_scale - base).abs() < 1e-6,
                "age {age}: inf scale {inf_scale} vs base {base}"
            );
        }
        // NaN/infinity ages always hide regardless of scale.
        for scale in [0.5, 1.0, 1.25, 1.5] {
            assert_eq!(decal_fade_scale_scaled(f32::NAN, scale), 0.0);
            assert_eq!(decal_fade_scale_scaled(f32::INFINITY, scale), 0.0);
            assert_eq!(decal_fade_scale_scaled(f32::NEG_INFINITY, scale), 0.0);
        }
    }

    #[test]
    fn decal_fade_scale_scaled_scales_hold_and_fade() {
        let sniper = decal_life_scale("sniper");
        let smg = decal_life_scale("smg");
        let rifle = decal_life_scale("rifle");
        // Sniper: hold 12.5 s, fade 2.5 s, lifetime 15.0 s.
        let sniper_hold = DECAL_HOLD_S * sniper;
        let sniper_life = DECAL_LIFETIME_S * sniper;
        assert!((sniper_hold - 12.5).abs() < 1e-5);
        assert!((sniper_life - 15.0).abs() < 1e-5);
        assert_eq!(decal_fade_scale_scaled(12.5, sniper), 1.0);
        assert!((decal_fade_scale_scaled(13.75, sniper) - 0.5).abs() < 1e-4);
        assert_eq!(decal_fade_scale_scaled(15.0, sniper), 0.0);
        assert_eq!(decal_fade_scale_scaled(16.0, sniper), 0.0);
        // SMG: hold 8.5 s, fade 1.7 s, lifetime 10.2 s.
        let smg_hold = DECAL_HOLD_S * smg;
        let smg_life = DECAL_LIFETIME_S * smg;
        assert!((smg_hold - 8.5).abs() < 1e-5);
        assert!((smg_life - 10.2).abs() < 1e-5);
        assert_eq!(decal_fade_scale_scaled(8.5, smg), 1.0);
        assert!((decal_fade_scale_scaled(9.35, smg) - 0.5).abs() < 1e-4);
        assert_eq!(decal_fade_scale_scaled(10.2, smg), 0.0);
        // Clamp: 0.1 behaves like 0.5 (hold 5.0 s, lifetime 6.0 s).
        assert!((decal_fade_scale_scaled(5.0, 0.1) - 1.0).abs() < 1e-5);
        assert!((decal_fade_scale_scaled(5.5, 0.1) - 0.5).abs() < 1e-5);
        assert!((decal_fade_scale_scaled(6.0, 0.1) - 0.0).abs() < 1e-5);
        assert!((decal_fade_scale_scaled(5.5, 0.5) - 0.5).abs() < 1e-5);
        // Clamp: 5.0 behaves like 1.5 (hold 15.0 s, lifetime 18.0 s).
        assert!((decal_fade_scale_scaled(15.0, 5.0) - 1.0).abs() < 1e-5);
        assert!((decal_fade_scale_scaled(16.5, 5.0) - 0.5).abs() < 1e-5);
        assert!((decal_fade_scale_scaled(18.0, 5.0) - 0.0).abs() < 1e-5);
        assert!((decal_fade_scale_scaled(16.5, 1.5) - 0.5).abs() < 1e-5);
        // Positive scale lengthens the hold: sniper > rifle > smg.
        let rifle_hold = DECAL_HOLD_S * rifle;
        let sniper_hold_at = sniper_hold;
        let smg_hold_at = smg_hold;
        assert!(sniper_hold_at > rifle_hold && rifle_hold > smg_hold_at);
        assert_eq!(decal_fade_scale_scaled(rifle_hold, rifle), 1.0);
        // Sweep 200 samples for the sniper: finite, in range, monotone,
        // deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..200 {
            let age = i as f32 * 0.1;
            let s = decal_fade_scale_scaled(age, sniper);
            assert!(s.is_finite(), "not finite at {age}: {s}");
            assert!((0.0..=1.0).contains(&s), "out of range at {age}: {s}");
            assert!(s <= prev + 1e-6, "increased at {age}: {prev} -> {s}");
            assert_eq!(s, decal_fade_scale_scaled(age, sniper), "nondeterministic");
            prev = s;
        }
    }

    #[test]
    fn decal_fade_scale_scaled_eased_holds_then_melts_and_guards() {
        let hold = DECAL_HOLD_S;
        let fade = DECAL_FADE_S;
        let lifetime = DECAL_LIFETIME_S;
        assert!((hold - 10.0).abs() < 1e-6, "hold {hold}");
        assert!((fade - 2.0).abs() < 1e-6, "fade {fade}");
        // Non-finite ages always hide, regardless of lifetime scale.
        for life_scale in [1.0f32, 1.5] {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    decal_fade_scale_scaled_eased(bad, life_scale),
                    0.0,
                    "non-finite age {bad} at scale {life_scale}"
                );
            }
        }
        // Negative age, placement instant, and hold window stay at full size.
        assert_eq!(decal_fade_scale_scaled_eased(-1.0, 1.0), 1.0);
        for age in [0.0f32, 5.0, hold] {
            assert_eq!(
                decal_fade_scale_scaled_eased(age, 1.0),
                1.0,
                "hold at age {age}"
            );
        }
        // Ease-in melt tail: 1.0 - t * t.
        let quarter = decal_fade_scale_scaled_eased(hold + fade * 0.25, 1.0);
        assert!((quarter - 0.9375).abs() < 1e-5, "quarter {quarter}");
        assert!((quarter - (1.0 - 0.0625)).abs() < 1e-5);
        let half = decal_fade_scale_scaled_eased(hold + fade * 0.5, 1.0);
        assert!((half - 0.75).abs() < 1e-5, "half {half}");
        let three_quarter = decal_fade_scale_scaled_eased(hold + fade * 0.75, 1.0);
        assert!((three_quarter - 0.4375).abs() < 1e-5, "3/4 {three_quarter}");
        assert!((three_quarter - (1.0 - 0.5625)).abs() < 1e-5);
        assert_eq!(decal_fade_scale_scaled_eased(hold + fade, 1.0), 0.0);
        assert_eq!(decal_fade_scale_scaled_eased(hold + fade + 2.0, 1.0), 0.0);
        // Scaled windows with life_scale = 1.5: hold 15 s, fade 3 s.
        let b = 1.5f32;
        let h = hold * b;
        let f = fade * b;
        assert!(
            (decal_fade_scale_scaled_eased(h, b) - 1.0).abs() < 1e-6,
            "scaled hold"
        );
        let scaled_half = decal_fade_scale_scaled_eased(h + f * 0.5, b);
        assert!(
            (scaled_half - 0.75).abs() < 1e-5,
            "scaled half {scaled_half}"
        );
        assert!((decal_fade_scale_scaled_eased(h + f, b) - 0.0).abs() < 1e-6);
        // Tiny life_scale = 0.1 clamps to 0.5: hold 5 s, fade 1 s.
        let small_b = 0.5f32;
        let small_h = hold * small_b;
        let small_f = fade * small_b;
        assert!((decal_fade_scale_scaled_eased(small_h, 0.1) - 1.0).abs() < 1e-5);
        let small_half = decal_fade_scale_scaled_eased(small_h + small_f * 0.5, 0.1);
        assert!((small_half - 0.75).abs() < 1e-5, "small half {small_half}");
        assert!((decal_fade_scale_scaled_eased(small_h + small_f, 0.1) - 0.0).abs() < 1e-5);
        // Non-finite life_scale behaves like 1.0.
        for bad_scale in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mid = decal_fade_scale_scaled_eased(hold + fade * 0.5, bad_scale);
            assert!(
                (mid - 0.75).abs() < 1e-5,
                "bad scale {bad_scale}: mid {mid}"
            );
        }
        // Ascending sweep over the full lifetime: finite, bounded, monotone,
        // deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let age = lifetime * i as f32 / 99.0;
            let s = decal_fade_scale_scaled_eased(age, 1.0);
            assert!(s.is_finite(), "not finite at {age}: {s}");
            assert!(
                (-1e-6..=1.0 + 1e-5).contains(&s),
                "out of range at {age}: {s}"
            );
            assert!(prev >= s - 1e-6, "increased at {age}: {prev} -> {s}");
            assert_eq!(
                s.to_bits(),
                decal_fade_scale_scaled_eased(age, 1.0).to_bits(),
                "nondeterministic at {age}"
            );
            prev = s;
        }
    }

    #[test]
    fn decal_fade_scale_scaled_eased_stays_above_linear_and_melts_faster() {
        let hold = DECAL_HOLD_S;
        let fade = DECAL_FADE_S;
        // 100-sample sweep across the fade tail: eased stays at or above the
        // legacy linear curve and matches 1.0 - t * t.
        for i in 0..100 {
            let t = i as f32 / 99.0;
            let age = hold + fade * t;
            let eased = decal_fade_scale_scaled_eased(age, 1.0);
            let linear = decal_fade_scale_scaled(age, 1.0);
            assert!(
                eased >= linear - 1e-6,
                "t {t}: eased {eased} below linear {linear}"
            );
            assert!(
                (eased - (1.0 - t * t)).abs() < 1e-5,
                "t {t}: eased {eased} vs curve {}",
                1.0 - t * t
            );
        }
        // Endpoints match the legacy linear curve.
        let ease_start = decal_fade_scale_scaled_eased(hold, 1.0);
        let linear_start = decal_fade_scale_scaled(hold, 1.0);
        assert!((ease_start - 1.0).abs() < 1e-6);
        assert!((linear_start - 1.0).abs() < 1e-6);
        let ease_end = decal_fade_scale_scaled_eased(hold + fade, 1.0);
        let linear_end = decal_fade_scale_scaled(hold + fade, 1.0);
        assert!((ease_end - 0.0).abs() < 1e-6);
        assert!((linear_end - 0.0).abs() < 1e-6);
        // Interior points: eased lingers clearly above linear.
        for t in [0.25f32, 0.5, 0.75] {
            let age = hold + fade * t;
            let eased = decal_fade_scale_scaled_eased(age, 1.0);
            let linear = decal_fade_scale_scaled(age, 1.0);
            assert!(
                eased - linear >= 1e-3,
                "t {t}: eased {eased} vs linear {linear}"
            );
        }
        // Ease-in sharpness: the second-half drop (0.75) exceeds the
        // first-half drop (0.25) by at least 0.4.
        let at_start = decal_fade_scale_scaled_eased(hold, 1.0);
        let at_mid = decal_fade_scale_scaled_eased(hold + fade * 0.5, 1.0);
        let at_end = decal_fade_scale_scaled_eased(hold + fade, 1.0);
        let first_drop = at_start - at_mid;
        let second_drop = at_mid - at_end;
        assert!(
            second_drop - first_drop >= 0.4,
            "first {first_drop}, second {second_drop}"
        );
        // Scaled windows stay above linear and hit 0.75 at the fade midpoint.
        for life_scale in [0.5f32, 1.0, 1.5] {
            let mid_age = (hold + fade * 0.5) * life_scale;
            let eased = decal_fade_scale_scaled_eased(mid_age, life_scale);
            let linear = decal_fade_scale_scaled(mid_age, life_scale);
            assert!(
                eased >= linear - 1e-6,
                "scale {life_scale}: eased {eased} below linear {linear}"
            );
            assert!(
                (eased - 0.75).abs() < 1e-5,
                "scale {life_scale}: mid {eased}"
            );
        }
        // Deterministic bits at sampled ages.
        for age in [0.0f32, 5.0, hold, hold + fade * 0.5, hold + fade] {
            let a = decal_fade_scale_scaled_eased(age, 1.0).to_bits();
            let b = decal_fade_scale_scaled_eased(age, 1.0).to_bits();
            assert_eq!(a, b, "nondeterministic at {age}");
        }
    }

    #[test]
    fn decal_spawn_pop_pops_and_settles() {
        let s = DECAL_SPAWN_POP_S;
        let amp = DECAL_SPAWN_POP_AMP;
        assert!((s - 0.08).abs() < 1e-6, "pop duration {s}");
        assert!((amp - 0.25).abs() < 1e-6, "pop amp {amp}");
        assert!(s.is_finite() && s > 0.0, "pop duration {s}");
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0, "pop amp {amp}");
        // Placement instant and negative age both pop at full 1.25x.
        assert!((decal_spawn_pop(0.0) - (1.0 + amp)).abs() < 1e-6);
        assert!((decal_spawn_pop(0.0) - 1.25).abs() < 1e-6);
        assert!((decal_spawn_pop(-0.05) - (1.0 + amp)).abs() < 1e-6);
        // End of the window and beyond settle exactly at rest.
        assert!((decal_spawn_pop(s) - 1.0).abs() < 1e-6);
        assert!((decal_spawn_pop(s * 2.0) - 1.0).abs() < 1e-6);
        // Halfway through the window the pop has decayed halfway.
        assert!((decal_spawn_pop(s * 0.5) - (1.0 + amp * 0.5)).abs() < 1e-5);
        assert!((decal_spawn_pop(s * 0.5) - 1.125).abs() < 1e-5);
        // Non-finite ages map to rest exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(decal_spawn_pop(bad), 1.0, "non-finite age {bad}");
        }
        // Sweep 100 samples: finite, bounded, non-increasing, deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let age = -0.05 + (s * 1.5 + 0.05) * i as f32 / 99.0;
            let p = decal_spawn_pop(age);
            assert!(p.is_finite(), "not finite at {age}: {p}");
            assert!(
                p >= 1.0 - 1e-6 && p <= 1.0 + amp + 1e-6,
                "out of range at {age}: {p}"
            );
            assert!(p <= prev + 1e-6, "increased at {age}: {prev} -> {p}");
            assert_eq!(p, decal_spawn_pop(age), "not deterministic at {age}");
            prev = p;
        }
    }

    #[test]
    fn decal_spawn_pop_composes_with_fade_and_base_scale() {
        let base = DECAL_SIZE_M;
        let amp = DECAL_SPAWN_POP_AMP;
        for life_scale in [1.0f32, 1.15, 0.85] {
            let ages = [
                0.0f32,
                0.02,
                0.04,
                0.08,
                1.0,
                DECAL_HOLD_S * life_scale,
                DECAL_HOLD_S * life_scale + DECAL_FADE_S * life_scale * 0.5,
                DECAL_LIFETIME_S * life_scale,
                DECAL_LIFETIME_S * life_scale * 1.5,
            ];
            for age in ages {
                let composed =
                    base * decal_fade_scale_scaled(age, life_scale) * decal_spawn_pop(age);
                assert!(
                    composed.is_finite() && composed >= 0.0,
                    "life_scale {life_scale} age {age}: bad composed {composed}"
                );
                if age == 0.0 {
                    assert!(
                        (composed - base * (1.0 + amp)).abs() < 1e-5,
                        "life_scale {life_scale} age 0: {composed}"
                    );
                } else if age >= DECAL_SPAWN_POP_S {
                    let rest = base * decal_fade_scale_scaled(age, life_scale);
                    assert!(
                        (composed - rest).abs() < 1e-6,
                        "life_scale {life_scale} age {age}: {composed} vs {rest}"
                    );
                } else {
                    // Still inside the pop window: the decal is larger than
                    // its full size, decaying linearly toward it.
                    let expected = base
                        * decal_fade_scale_scaled(age, life_scale)
                        * (1.0 + amp * (1.0 - age / DECAL_SPAWN_POP_S));
                    assert!(
                        (composed - expected).abs() < 1e-5 && composed > base,
                        "life_scale {life_scale} age {age}: {composed} vs {expected}"
                    );
                }
                let end_of_fade = DECAL_HOLD_S * life_scale + DECAL_FADE_S * life_scale;
                if age >= DECAL_LIFETIME_S * life_scale {
                    assert!(
                        composed <= 1e-6,
                        "life_scale {life_scale} age {age}: should be hidden, got {composed}"
                    );
                }
                if age >= end_of_fade {
                    assert_eq!(
                        composed, 0.0,
                        "life_scale {life_scale} age {age}: should be hidden"
                    );
                }
                let again = base * decal_fade_scale_scaled(age, life_scale) * decal_spawn_pop(age);
                assert_eq!(composed, again, "nondeterministic at {age}");
            }
            // Right at the end of the pop window the pop no longer contributes.
            let at_pop_end = base
                * decal_fade_scale_scaled(DECAL_SPAWN_POP_S, life_scale)
                * decal_spawn_pop(DECAL_SPAWN_POP_S);
            let rest = base * decal_fade_scale_scaled(DECAL_SPAWN_POP_S, life_scale);
            assert!(
                (at_pop_end - rest).abs() < 1e-6,
                "life_scale {life_scale}: {at_pop_end} vs {rest}"
            );
        }
    }

    #[test]
    fn decal_spawn_pop_eased_pops_and_settles_quadratically() {
        let s = DECAL_SPAWN_POP_S;
        let amp = DECAL_SPAWN_POP_AMP;
        assert!((s - 0.08).abs() < 1e-6, "pop duration {s}");
        assert!((amp - 0.25).abs() < 1e-6, "pop amp {amp}");
        assert!(amp > 0.0 && amp <= 0.5, "pop amp {amp}");
        // Non-finite ages settle exactly at rest.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(decal_spawn_pop_eased(bad), 1.0, "non-finite age {bad}");
        }
        // Placement instant and negative age both pop at full 1.25x.
        assert!((decal_spawn_pop_eased(0.0) - (1.0 + amp)).abs() < 1e-6);
        assert!((decal_spawn_pop_eased(-0.05) - (1.0 + amp)).abs() < 1e-6);
        // End of the window and beyond settle exactly at rest.
        assert_eq!(decal_spawn_pop_eased(s), 1.0);
        assert_eq!(decal_spawn_pop_eased(s * 2.0), 1.0);
        // Quarter points follow 1 + amp * (1 - t)^2.
        assert!((decal_spawn_pop_eased(s * 0.25) - (1.0 + amp * 0.5625)).abs() < 1e-5);
        assert!((decal_spawn_pop_eased(s * 0.5) - (1.0 + amp * 0.25)).abs() < 1e-5);
        assert!((decal_spawn_pop_eased(s * 0.75) - (1.0 + amp * 0.0625)).abs() < 1e-5);
        // Just before the window end the quadratic settle flattens to rest.
        assert!((decal_spawn_pop_eased(s - 1e-4) - 1.0).abs() < 1e-5);
        // Endpoints match the legacy linear curve; interior stays below it.
        assert!((decal_spawn_pop_eased(0.0) - decal_spawn_pop(0.0)).abs() < 1e-6);
        assert!((decal_spawn_pop_eased(0.0) - 1.25).abs() < 1e-6);
        assert!((decal_spawn_pop_eased(s) - decal_spawn_pop(s)).abs() < 1e-6);
        assert!((decal_spawn_pop_eased(s) - 1.0).abs() < 1e-6);
        for f in [0.25f32, 0.5, 0.75] {
            let age = s * f;
            let eased = decal_spawn_pop_eased(age);
            let linear = decal_spawn_pop(age);
            assert!(
                eased <= linear - 1e-4,
                "eased {eased} not below linear {linear} at {age}"
            );
            assert!(eased >= 1.0 - 1e-6, "eased {eased} below rest at {age}");
        }
        // Sweep 100 samples across the pop window: finite, bounded,
        // non-increasing and deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let age = s * i as f32 / 99.0;
            let p = decal_spawn_pop_eased(age);
            assert!(p.is_finite(), "not finite at {age}: {p}");
            assert!(
                p >= 1.0 - 1e-6 && p <= 1.0 + amp + 1e-5,
                "out of range at {age}: {p}"
            );
            assert!(prev >= p - 1e-6, "increased at {age}: {prev} -> {p}");
            assert_eq!(
                p.to_bits(),
                decal_spawn_pop_eased(age).to_bits(),
                "not deterministic at {age}"
            );
            prev = p;
        }
    }

    #[test]
    fn decal_spawn_pop_eased_composes_with_fade_and_base_scale() {
        let base = 0.14f32;
        let s = DECAL_SPAWN_POP_S;
        let hold = DECAL_HOLD_S;
        let fade = DECAL_FADE_S;
        // At placement the eased pop peaks at 1.25x and the fade is neutral.
        let eased0 = decal_spawn_pop_eased(0.0);
        assert!((eased0 - 1.25).abs() < 1e-6);
        let composed0 = base * decal_fade_scale_scaled_eased(0.0, 1.0) * eased0;
        assert!((composed0 - base * 1.25).abs() < 1e-6);
        // Once the pop window has elapsed the pop contributes exactly 1.0.
        for age in [s, 5.0f32, hold] {
            assert_eq!(decal_spawn_pop_eased(age), 1.0, "pop at {age}");
            let fade_only = base * decal_fade_scale_scaled_eased(age, 1.0);
            let composed = fade_only * decal_spawn_pop_eased(age);
            assert!((composed - fade_only).abs() < 1e-6, "at {age}: {composed}");
        }
        // Halfway through the fade the eased fade curve leaves 0.75x.
        let mid_fade = hold + fade * 0.5;
        assert_eq!(decal_spawn_pop_eased(mid_fade), 1.0);
        let mid_scale =
            base * decal_fade_scale_scaled_eased(mid_fade, 1.0) * decal_spawn_pop_eased(mid_fade);
        assert!(
            (mid_scale - base * 0.75).abs() < 1e-5,
            "mid-fade {mid_scale}"
        );
        assert!((mid_scale - 0.105).abs() < 1e-5, "mid-fade {mid_scale}");
        // Full-lifetime sweep: finite, positive and deterministic.
        for i in 0..100 {
            let age = DECAL_LIFETIME_S * i as f32 / 99.0;
            let v = base * decal_fade_scale_scaled_eased(age, 1.0) * decal_spawn_pop_eased(age);
            // The final sample lands exactly on the lifetime end, where the
            // fade has fully melted to zero; every earlier sample stays
            // strictly positive.
            assert!(v.is_finite(), "non-finite scale at {age}: {v}");
            assert!(
                if age >= DECAL_LIFETIME_S {
                    v == 0.0
                } else {
                    v > 0.0
                },
                "bad scale at {age}: {v}"
            );
            let again = base * decal_fade_scale_scaled_eased(age, 1.0) * decal_spawn_pop_eased(age);
            assert_eq!(v.to_bits(), again.to_bits(), "not deterministic at {age}");
        }
    }

    #[test]
    fn decal_spawn_spin_twirls_and_guards() {
        let amp = DECAL_SPAWN_SPIN_AMP_RAD;
        let s = DECAL_SPAWN_POP_S;
        assert!((amp - 0.55).abs() < 1e-6, "spin amp {amp}");
        assert!((s - 0.08).abs() < 1e-6, "spin window {s}");
        assert!(amp > 0.0 && amp <= 1.0, "spin amp {amp}");
        assert!(s > 0.0, "spin window {s}");
        // Non-finite ages settle exactly at zero twist.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(decal_spawn_spin(bad), 0.0, "non-finite age {bad}");
        }
        // Placement instant and negative age both start at full twist.
        assert!((decal_spawn_spin(0.0) - amp).abs() < 1e-6);
        assert!((decal_spawn_spin(-0.05) - amp).abs() < 1e-6);
        // End of the window and beyond settle exactly at rest.
        assert!((decal_spawn_spin(s) - 0.0).abs() < 1e-6);
        assert!((decal_spawn_spin(s * 1.5) - 0.0).abs() < 1e-6);
        // Quarter points follow (1 - t)^2.
        assert!((decal_spawn_spin(s * 0.25) - amp * 0.5625).abs() < 1e-5);
        assert!((decal_spawn_spin(s * 0.5) - amp * 0.25).abs() < 1e-5);
        assert!((decal_spawn_spin(s * 0.75) - amp * 0.0625).abs() < 1e-5);
        // Sweep 100 ascending samples: finite, bounded, non-increasing,
        // deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let age = s * i as f32 / 99.0;
            let a = decal_spawn_spin(age);
            assert!(a.is_finite(), "not finite at {age}: {a}");
            assert!(
                (0.0..=amp + 1e-5).contains(&a),
                "out of range at {age}: {a}"
            );
            assert!(prev >= a - 1e-6, "increased at {age}: {prev} -> {a}");
            assert_eq!(
                a.to_bits(),
                decal_spawn_spin(age).to_bits(),
                "not deterministic at {age}"
            );
            prev = a;
        }
        // Ease-out: most of the twist sheds in the first half of the window.
        let first_half = decal_spawn_spin(0.0) - decal_spawn_spin(s * 0.5);
        let second_half = decal_spawn_spin(s * 0.5) - decal_spawn_spin(s);
        assert!(
            first_half - second_half >= 0.2,
            "ease-out drop first {first_half} second {second_half}"
        );
    }

    #[test]
    fn decal_spawn_spin_eased_settles_smoothly() {
        let amp = DECAL_SPAWN_SPIN_AMP_RAD;
        let s = DECAL_SPAWN_POP_S;
        assert!((amp - 0.55).abs() < 1e-6, "spin amp {amp}");
        assert!((s - 0.08).abs() < 1e-6, "spin window {s}");
        // Non-finite ages settle exactly at zero twist.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(decal_spawn_spin_eased(bad), 0.0, "non-finite age {bad}");
        }
        // End of the window and beyond settle exactly at rest.
        assert_eq!(decal_spawn_spin_eased(s), 0.0);
        assert_eq!(decal_spawn_spin_eased(s * 1.5), 0.0);
        // Placement instant and negative age both start at full twist.
        assert!((decal_spawn_spin_eased(0.0) - amp).abs() < 1e-6);
        assert!((decal_spawn_spin_eased(-0.05) - amp).abs() < 1e-6);
        // Quarter points follow amp * (1 - smoothstep(t)).
        assert!(
            (decal_spawn_spin_eased(s * 0.25) - amp * 0.84375).abs() < 1e-5,
            "quarter {}",
            decal_spawn_spin_eased(s * 0.25)
        );
        assert!(
            (decal_spawn_spin_eased(s * 0.5) - amp * 0.5).abs() < 1e-5,
            "half {}",
            decal_spawn_spin_eased(s * 0.5)
        );
        assert!(
            (decal_spawn_spin_eased(s * 0.75) - amp * 0.15625).abs() < 1e-5,
            "three-quarter {}",
            decal_spawn_spin_eased(s * 0.75)
        );
        // Near the start the twist is held near full; near the end it has
        // already settled almost completely.
        let start = decal_spawn_spin_eased(s * 0.01);
        assert!(
            start >= amp * 0.999 && start <= amp + 1e-6,
            "near start {start}"
        );
        let end = decal_spawn_spin_eased(s * 0.99);
        assert!(end >= 0.0 && end <= amp * 1e-3, "near end {end}");
        // Sweep 100 ascending samples: finite, bounded, non-increasing,
        // deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let age = s * i as f32 / 99.0;
            let a = decal_spawn_spin_eased(age);
            assert!(a.is_finite(), "not finite at {age}: {a}");
            assert!(
                (-1e-5..=amp + 1e-5).contains(&a),
                "out of range at {age}: {a}"
            );
            assert!(a <= prev + 1e-5, "increased at {age}: {prev} -> {a}");
            prev = a;
        }
        let probe = s * 0.37;
        assert_eq!(
            decal_spawn_spin_eased(probe).to_bits(),
            decal_spawn_spin_eased(probe).to_bits(),
            "not deterministic at {probe}"
        );
    }

    #[test]
    fn decal_spawn_spin_eased_matches_legacy_and_smoothsteps_interior() {
        let amp = DECAL_SPAWN_SPIN_AMP_RAD;
        let s = DECAL_SPAWN_POP_S;
        // Endpoint and guard parity with the legacy quadratic residual.
        for age in [
            -0.05f32,
            0.0,
            s,
            s * 1.5,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert!(
                (decal_spawn_spin_eased(age) - decal_spawn_spin(age)).abs() < 1e-6,
                "guard parity at {age}: {} vs {}",
                decal_spawn_spin_eased(age),
                decal_spawn_spin(age)
            );
        }
        // Interior: smoothstep residual stays clearly above the legacy
        // quadratic and matches the closed-form values.
        let expected = [(0.25f32, 0.84375f32), (0.5, 0.5), (0.75, 0.15625)];
        for (t, factor) in expected {
            let age = s * t;
            let eased = decal_spawn_spin_eased(age);
            let legacy = decal_spawn_spin(age);
            assert!(
                eased >= legacy + 0.01,
                "t {t}: eased {eased} not above legacy {legacy}"
            );
            assert!(
                (eased - amp * factor).abs() < 1e-5,
                "t {t}: eased {eased} vs {}",
                amp * factor
            );
        }
        // Sweep the whole window: eased dominates legacy, both finite,
        // bounded and non-increasing.
        let mut prev_eased = f32::INFINITY;
        for i in 0..=100 {
            let age = s * (i as f32 / 100.0);
            let eased = decal_spawn_spin_eased(age);
            let legacy = decal_spawn_spin(age);
            assert!(eased.is_finite(), "eased not finite at {age}: {eased}");
            assert!(legacy.is_finite(), "legacy not finite at {age}: {legacy}");
            assert!(
                (0.0..=amp + 1e-5).contains(&eased),
                "eased out of range at {age}: {eased}"
            );
            assert!(
                (0.0..=amp + 1e-5).contains(&legacy),
                "legacy out of range at {age}: {legacy}"
            );
            assert!(
                eased >= legacy - 1e-6,
                "eased {eased} below legacy {legacy} at {age}"
            );
            assert!(
                eased <= prev_eased + 1e-5,
                "eased increased at {age}: {prev_eased} -> {eased}"
            );
            prev_eased = eased;
        }
        let probe = s * 0.37;
        assert_eq!(
            decal_spawn_spin_eased(probe).to_bits(),
            decal_spawn_spin_eased(probe).to_bits(),
            "not deterministic at {probe}"
        );
    }

    #[test]
    fn decal_spawn_spin_twists_in_plane_and_settles() {
        let amp = DECAL_SPAWN_SPIN_AMP_RAD;
        let s = DECAL_SPAWN_POP_S;
        let floor = 0.0f32;
        let normal = Vec3::new(0.4, 1.0, -0.3);
        let n = normal.normalize();
        let base = decal_orientation(normal, 0.7);
        let q0 = base * Quat::from_rotation_y(decal_spawn_spin(0.0));
        assert!(
            (q0.length_squared() - 1.0).abs() < 1e-5,
            "placement quat not unit: {}",
            q0.length_squared()
        );
        assert!(
            (q0.mul_vec3(Vec3::Y) - n).length() < 1e-5,
            "placement quat not flush on surface"
        );
        assert!(
            q0.dot(base).abs() < 0.9999,
            "placement twist too small: {}",
            q0.dot(base).abs()
        );
        let q_end = base * Quat::from_rotation_y(decal_spawn_spin(s));
        let base_arr = base.to_array();
        let end_arr = q_end.to_array();
        for i in 0..4 {
            assert!(
                (end_arr[i] - base_arr[i]).abs() < 1e-6,
                "component {i} not at rest: {} vs {}",
                end_arr[i],
                base_arr[i]
            );
        }
        let fracs = [0.0f32, 0.25, 0.5, 0.75, 1.0];
        let mut prev_angle = f32::INFINITY;
        for (idx, f) in fracs.into_iter().enumerate() {
            let age = s * f;
            let q = base * Quat::from_rotation_y(decal_spawn_spin(age));
            assert!((q.length_squared() - 1.0).abs() < 1e-5, "f {f}: not unit");
            assert!(
                (q.mul_vec3(Vec3::Y) - n).length() < 1e-5,
                "f {f}: not flush on surface"
            );
            let angle = 2.0 * q.dot(base).abs().clamp(-1.0, 1.0).acos();
            assert!(angle.is_finite() && angle >= floor, "f {f}: angle {angle}");
            assert!(angle <= amp + 1e-4, "f {f}: angle {angle} above {amp}");
            assert!(
                prev_angle >= angle - 1e-5,
                "f {f}: angle grew {prev_angle} -> {angle}"
            );
            if idx == 0 {
                assert!((angle - amp).abs() < 1e-4, "f 0: angle {angle}");
            }
            if idx == 2 {
                assert!((angle - amp * 0.25).abs() < 1e-4, "f 0.5: angle {angle}");
            }
            if idx == 4 {
                assert!(angle < 1e-5, "f 1: angle {angle}");
            }
            let again = base * Quat::from_rotation_y(decal_spawn_spin(age));
            assert_eq!(
                q.to_array().map(f32::to_bits),
                again.to_array().map(f32::to_bits),
                "f {f}: nondeterministic"
            );
            prev_angle = angle;
        }
    }

    #[test]
    fn muzzle_flash_colors_match_tracer_tint_and_hot_core() {
        for id in ["rifle", "shotgun", "sniper", "smg", "lmg"] {
            let tint = tracer_tint(id);
            let c = muzzle_flash_colors(id);
            assert_eq!(c.outer_base, tint.base, "{id} outer_base");
            assert_eq!(c.outer_emissive, tint.emissive, "{id} outer_emissive");
            for ch in 0..3 {
                let mid = tint.base[ch] + (1.0 - tint.base[ch]) * 0.5;
                assert!(
                    (c.core_base[ch] - mid).abs() < 1e-5,
                    "{id} core_base[{ch}]: {} vs {mid}",
                    c.core_base[ch]
                );
                let hot = tint.emissive[ch] * 1.25;
                assert!(
                    (c.core_emissive[ch] - hot).abs() < 1e-4,
                    "{id} core_emissive[{ch}]: {} vs {hot}",
                    c.core_emissive[ch]
                );
            }
            for ch in c
                .outer_base
                .into_iter()
                .chain(c.outer_emissive)
                .chain(c.core_base)
                .chain(c.core_emissive)
            {
                assert!(ch.is_finite() && ch >= 0.0, "{id} bad channel {ch}");
            }
        }
        // Unknown ids fall back to the rifle row, like tracer_tint.
        assert_eq!(
            muzzle_flash_colors("plasma-launcher"),
            muzzle_flash_colors("rifle")
        );
    }

    #[test]
    fn muzzle_flash_colors_are_distinct_per_weapon() {
        let ids = ["rifle", "shotgun", "sniper", "smg", "lmg"];
        let colors: Vec<MuzzleFlashColors> = ids.iter().map(|id| muzzle_flash_colors(id)).collect();
        for i in 0..colors.len() {
            for j in (i + 1)..colors.len() {
                assert_ne!(
                    colors[i].outer_base, colors[j].outer_base,
                    "{} and {} share an outer_base tint",
                    ids[i], ids[j]
                );
            }
        }
        let sniper = muzzle_flash_colors("sniper");
        assert!(
            sniper.core_base[2] > sniper.core_base[0],
            "sniper core should read cold (blue > red)"
        );
        let shotgun = muzzle_flash_colors("shotgun");
        assert!(
            shotgun.outer_base[0] > shotgun.outer_base[2],
            "shotgun flash should read hot orange (red > blue)"
        );
    }

    #[test]
    fn muzzle_smoke_kind_has_own_slot_and_sane_params() {
        assert_eq!(ParticleKind::MuzzleSmoke.idx(), 5);
        let others = [
            ParticleKind::ImpactChip,
            ParticleKind::Dust,
            ParticleKind::Spark,
            ParticleKind::DeathChip,
            ParticleKind::Casing,
        ];
        for other in others {
            assert_ne!(ParticleKind::MuzzleSmoke, other);
            assert_ne!(ParticleKind::MuzzleSmoke.idx(), other.idx());
        }
        let (grav, drag, grow, size) = ParticleKind::MuzzleSmoke.params();
        assert!(grav.is_finite() && drag.is_finite() && grow.is_finite() && size.is_finite());
        assert!(grav < 0.0, "muzzle smoke must rise (negative gravity)");
        assert!(drag > 0.0, "muzzle smoke must be damped by drag");
        assert!(grow > 1.0, "muzzle smoke must swell before fading");
        assert!(
            (0.02..0.06).contains(&size),
            "base size {size} out of range"
        );
        // Compound with is_finite() so the checks are not linted as constant.
        assert!(
            MUZZLE_SMOKE_LIFE_S.is_finite()
                && MUZZLE_SMOKE_LIFE_S > 0.1
                && MUZZLE_SMOKE_LIFE_S < 0.9,
            "life must be finite and shorter than terrain dust"
        );
        assert!(MUZZLE_SMOKE_RISE.is_finite() && MUZZLE_SMOKE_RISE > 0.0);
    }

    #[test]
    fn muzzle_smoke_event_queues_one_wisp_with_pos() {
        let mut q = VfxQueue::default();
        let pos = Vec3::new(-0.75, 1.6, 2.25);
        q.muzzle_smoke(pos);
        assert_eq!(q.events.len(), 1);
        match q.events[0] {
            VfxEvent::MuzzleSmoke {
                pos: p,
                size_scale,
                life_scale,
            } => {
                assert_eq!(p, pos);
                assert_eq!(size_scale, 1.0);
                assert_eq!(life_scale, 1.0);
            }
            other => panic!("expected MuzzleSmoke, got {other:?}"),
        }
    }

    #[test]
    fn hit_pop_kill_profile_helpers() {
        assert_eq!(HIT_POP_LIFE_S, 0.16);
        assert_eq!(KILL_POP_LIFE_S, 0.24);
        assert_eq!(hit_pop_life(true), KILL_POP_LIFE_S);
        assert_eq!(hit_pop_life(false), HIT_POP_LIFE_S);
        assert!(hit_pop_life(true) > hit_pop_life(false));
        assert!(hit_pop_life(true).is_finite() && hit_pop_life(true) > 0.0);
        assert!(hit_pop_life(false).is_finite() && hit_pop_life(false) > 0.0);

        assert_eq!(hit_pop_base_scale(true), 1.0);
        assert_eq!(hit_pop_base_scale(false), 0.55);
        assert!(hit_pop_base_scale(true) > hit_pop_base_scale(false));
        assert!(hit_pop_base_scale(true).is_finite() && hit_pop_base_scale(true) > 0.0);
        assert!(hit_pop_base_scale(false).is_finite() && hit_pop_base_scale(false) > 0.0);

        assert_eq!(hit_pop_spin_rates(true), (2.2, 3.4));
        assert_eq!(hit_pop_spin_rates(false), (1.2, 2.0));
        let (kill_yaw, kill_pitch) = hit_pop_spin_rates(true);
        let (hit_yaw, hit_pitch) = hit_pop_spin_rates(false);
        assert!(kill_yaw > hit_yaw && kill_pitch > hit_pitch);
        assert!(kill_yaw.is_finite() && kill_yaw > 0.0);
        assert!(kill_pitch.is_finite() && kill_pitch > 0.0);
        assert!(hit_yaw.is_finite() && hit_yaw > 0.0);
        assert!(hit_pitch.is_finite() && hit_pitch > 0.0);

        assert_eq!(hit_pop_spark_base(true), 12);
        assert_eq!(hit_pop_spark_base(false), 5);
        assert!(hit_pop_spark_base(true) > hit_pop_spark_base(false));

        assert_eq!(hit_pop_spark_speed(true), 2.8);
        assert_eq!(hit_pop_spark_speed(false), 1.8);
        assert!(hit_pop_spark_speed(true) > hit_pop_spark_speed(false));
        assert!(hit_pop_spark_speed(true).is_finite() && hit_pop_spark_speed(true) > 0.0);
        assert!(hit_pop_spark_speed(false).is_finite() && hit_pop_spark_speed(false) > 0.0);
    }

    #[test]
    fn hit_pop_scale_curve_bounds_and_kill_boost() {
        for t in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let hit = hit_pop_scale(false, t);
            let kill = hit_pop_scale(true, t);
            assert!(hit.is_finite() && hit > 0.0, "normal scale at t={t}: {hit}");
            assert!(
                kill.is_finite() && kill > 0.0,
                "kill scale at t={t}: {kill}"
            );
            assert!(
                kill > hit,
                "kill scale {kill} should exceed hit {hit} at t={t}"
            );
        }

        // t = 0: base * 0.3; t = 1: base * 1.4 * 0.05 (floor kicks in).
        for (killed, base) in [(false, 0.55_f32), (true, 1.0_f32)] {
            assert!((hit_pop_scale(killed, 0.0) - base * 0.3).abs() < 1e-6);
            assert!((hit_pop_scale(killed, 1.0) - base * 1.4 * 0.05).abs() < 1e-6);
            // Out-of-range and non-finite t follow the clamp rules.
            assert!((hit_pop_scale(killed, -1.0) - hit_pop_scale(killed, 0.0)).abs() < 1e-6);
            assert!((hit_pop_scale(killed, 2.0) - hit_pop_scale(killed, 1.0)).abs() < 1e-6);
            assert!((hit_pop_scale(killed, f32::NAN) - hit_pop_scale(killed, 0.0)).abs() < 1e-6);
        }

        // Normal hit at mid-life matches the old inline formula exactly.
        let old_mid = 0.55 * (0.3 + 1.1 * 0.5) * (1.0 - 0.25);
        assert!((hit_pop_scale(false, 0.5) - old_mid).abs() < 1e-6);
    }

    #[test]
    fn hit_pop_scale_eased_settles_smoothly() {
        let hit_base = hit_pop_base_scale(false);
        let kill_base = hit_pop_base_scale(true);
        assert!((hit_base - 0.55).abs() < 1e-6);
        assert!((kill_base - 1.0).abs() < 1e-6);

        for killed in [false, true] {
            let base = if killed { kill_base } else { hit_base };
            // Non-finite t maps to t = 0.0 (legacy parity).
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let s = hit_pop_scale_eased(killed, bad);
                assert!((s - hit_pop_scale_eased(killed, 0.0)).abs() < 1e-6);
                assert!((s - base * 0.3).abs() < 1e-6);
            }
            assert!(
                (hit_pop_scale_eased(killed, -1.0) - hit_pop_scale_eased(killed, 0.0)).abs() < 1e-6
            );
            assert!(
                (hit_pop_scale_eased(killed, 2.0) - hit_pop_scale_eased(killed, 1.0)).abs() < 1e-6
            );
            assert!((hit_pop_scale_eased(killed, 0.0) - base * 0.3).abs() < 1e-6);
            assert!((hit_pop_scale_eased(killed, 1.0) - base * 0.07).abs() < 1e-6);
            assert!((hit_pop_scale_eased(killed, 0.5) - base * 0.6375).abs() < 1e-5);
            // Smoothstep warp pulls t = 0.25 -> s = 0.15625 and
            // t = 0.75 -> s = 0.84375 below the legacy curve.
            assert!((hit_pop_scale_eased(killed, 0.25) - base * 0.460355).abs() < 1e-4);
            assert!((hit_pop_scale_eased(killed, 0.75) - base * 0.353806).abs() < 1e-4);

            // Zero slope at placement: stays near the 0.3*base spawn size.
            let near_start = hit_pop_scale_eased(killed, 0.01);
            assert!(near_start >= base * 0.3);
            assert!(near_start <= base * 0.3 + 1e-3 * base);

            // Settled onto the 0.05 floor near expiry.
            let near_end = hit_pop_scale_eased(killed, 0.99);
            assert!(near_end >= base * 0.069);
            assert!(near_end <= base * 0.07 + 1e-6);

            // 100-sample sweep: finite, positive and bounded (the minimum is
            // at the 0.05 floor boundary s = sqrt(0.95): ~base * 0.068607,
            // just under base * 0.069; the floor holds from there to t = 1).
            for i in 0..100 {
                let t = i as f32 / 99.0;
                let s = hit_pop_scale_eased(killed, t);
                assert!(s.is_finite() && s > 0.0, "eased scale at t={t}: {s}");
                assert!(
                    s >= base * 0.068 && s <= base * 0.64 + 1e-6,
                    "eased scale out of bounds at t={t}: {s}"
                );
            }

            // Deterministic pure function.
            assert_eq!(
                hit_pop_scale_eased(killed, 0.37).to_bits(),
                hit_pop_scale_eased(killed, 0.37).to_bits()
            );
        }
    }

    #[test]
    fn hit_pop_scale_eased_matches_legacy_at_ends_and_smoothsteps_interior() {
        let hit_base = hit_pop_base_scale(false);
        let kill_base = hit_pop_base_scale(true);
        assert!((hit_base - 0.55).abs() < 1e-6);
        assert!((kill_base - 1.0).abs() < 1e-6);

        for killed in [false, true] {
            let base = if killed { kill_base } else { hit_base };
            // Endpoints, midpoint, clamp edges and non-finite inputs match legacy.
            for t in [0.0_f32, 0.5, 1.0, -1.0, 2.0, f32::NAN, f32::INFINITY] {
                let eased = hit_pop_scale_eased(killed, t);
                let legacy = hit_pop_scale(killed, t);
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "eased {eased} should match legacy {legacy} at t={t}"
                );
            }

            // Interior smoothstep samples dip below legacy.
            let q1 = hit_pop_scale_eased(killed, 0.25);
            let legacy_q1 = hit_pop_scale(killed, 0.25);
            assert!(q1 <= legacy_q1 - 1e-3);
            assert!((q1 - base * 0.460355).abs() < 1e-4);

            let q3 = hit_pop_scale_eased(killed, 0.75);
            let legacy_q3 = hit_pop_scale(killed, 0.75);
            assert!(q3 <= legacy_q3 - 1e-3);
            assert!((q3 - base * 0.353806).abs() < 1e-4);

            // Floor settled earlier near expiry.
            let late = hit_pop_scale_eased(killed, 0.96);
            let legacy_late = hit_pop_scale(killed, 0.96);
            assert!(late <= legacy_late - 1e-3 * base);
        }

        // Kill-boost ratio preserved across the curve.
        for t in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let ratio = hit_pop_scale_eased(true, t) / hit_pop_scale_eased(false, t);
            assert!(
                (ratio - kill_base / hit_base).abs() < 1e-5,
                "kill boost ratio at t={t}: {ratio}"
            );
        }

        // Bounds sweep across the full lifetime (floor-boundary minimum is
        // ~base * 0.068607, so the lower bound is base * 0.068).
        for i in 0..100 {
            let t = i as f32 / 99.0;
            let s = hit_pop_scale_eased(false, t);
            assert!(
                s >= hit_base * 0.068 - 1e-6 && s <= kill_base * 0.64 + 1e-6,
                "eased scale out of bounds at t={t}: {s}"
            );
        }

        // Deterministic pure function.
        assert_eq!(
            hit_pop_scale_eased(true, 0.37).to_bits(),
            hit_pop_scale_eased(true, 0.37).to_bits()
        );
    }

    #[test]
    fn muzzle_flash_scale_per_weapon_and_catalog() {
        assert_eq!(muzzle_flash_scale("rifle"), 1.0);
        assert_eq!(muzzle_flash_scale(""), 1.0);
        assert_eq!(muzzle_flash_scale("plasma-launcher"), 1.0);
        assert!((muzzle_flash_scale("sniper") - 1.45).abs() < 1e-6);
        assert!((muzzle_flash_scale("shotgun") - 1.3).abs() < 1e-6);
        assert!((muzzle_flash_scale("lmg") - 1.15).abs() < 1e-6);
        assert!((muzzle_flash_scale("smg") - 0.75).abs() < 1e-6);
        assert!(
            muzzle_flash_scale("smg") < muzzle_flash_scale("rifle")
                && muzzle_flash_scale("rifle") < muzzle_flash_scale("lmg")
                && muzzle_flash_scale("lmg") < muzzle_flash_scale("shotgun")
                && muzzle_flash_scale("shotgun") < muzzle_flash_scale("sniper"),
            "expected smg < rifle < lmg < shotgun < sniper"
        );
        for w in crate::game::weapon_catalog() {
            let s = muzzle_flash_scale(&w.id);
            assert!(
                s.is_finite() && (0.5..=1.5).contains(&s) && s > 0.0,
                "weapon {} mapped to bad scale {s}",
                w.id
            );
            assert_eq!(
                s,
                muzzle_flash_scale(&w.id),
                "non-deterministic for {}",
                w.id
            );
        }
        assert_eq!(
            muzzle_flash_scale("sniper"),
            muzzle_flash_scale("sniper"),
            "deterministic"
        );
        assert_eq!(MUZZLE_FLASH_BASE_SCALE, 0.13);
        assert_eq!(MUZZLE_FLASH_GROW_SCALE, 0.09);
        assert!(MUZZLE_FLASH_BASE_SCALE.is_finite() && MUZZLE_FLASH_BASE_SCALE > 0.0);
        assert!(MUZZLE_FLASH_GROW_SCALE.is_finite() && MUZZLE_FLASH_GROW_SCALE > 0.0);
    }

    #[test]
    fn muzzle_flash_size_scales_with_life_and_weapon() {
        assert!((muzzle_flash_size(0.0, "rifle") - 0.13).abs() < 1e-6);
        assert!((muzzle_flash_size(0.5, "rifle") - 0.175).abs() < 1e-6);
        assert!((muzzle_flash_size(1.0, "rifle") - 0.22).abs() < 1e-6);
        // Out-of-range t clamps to the nearest end of the flash.
        assert!((muzzle_flash_size(-1.0, "rifle") - muzzle_flash_size(0.0, "rifle")).abs() < 1e-6);
        assert!((muzzle_flash_size(2.0, "rifle") - muzzle_flash_size(1.0, "rifle")).abs() < 1e-6);
        // Non-finite t never produces a phantom flash.
        assert_eq!(muzzle_flash_size(f32::NAN, "rifle"), 0.0);
        assert_eq!(muzzle_flash_size(f32::INFINITY, "sniper"), 0.0);
        assert_eq!(muzzle_flash_size(f32::NEG_INFINITY, "smg"), 0.0);

        let sniper = muzzle_flash_size(1.0, "sniper");
        let shotgun = muzzle_flash_size(1.0, "shotgun");
        let lmg = muzzle_flash_size(1.0, "lmg");
        let rifle = muzzle_flash_size(1.0, "rifle");
        let smg = muzzle_flash_size(1.0, "smg");
        assert!(
            sniper > shotgun && shotgun > lmg && lmg > rifle && rifle > smg,
            "expected sniper {sniper} > shotgun {shotgun} > lmg {lmg} > rifle {rifle} > smg {smg}"
        );
        for v in [sniper, shotgun, lmg, rifle, smg] {
            assert!(v.is_finite() && v > 0.0, "bad size {v}");
        }
        for t in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let smg_t = muzzle_flash_size(t, "smg");
            let rifle_t = muzzle_flash_size(t, "rifle");
            let sniper_t = muzzle_flash_size(t, "sniper");
            assert!(
                smg_t < rifle_t && rifle_t < sniper_t,
                "t={t}: smg {smg_t} < rifle {rifle_t} < sniper {sniper_t}"
            );
        }
        assert_eq!(
            muzzle_flash_size(0.5, "shotgun"),
            muzzle_flash_size(0.5, "shotgun"),
            "deterministic"
        );
        // Sweep: monotonic non-decreasing and finite/positive across the flash.
        let mut prev = 0.0_f32;
        for i in 0..=20 {
            let t = i as f32 * 0.05;
            let s = muzzle_flash_size(t, "rifle");
            assert!(s.is_finite() && s > 0.0, "t={t}: bad size {s}");
            assert!(s >= prev, "t={t}: size {s} decreased from {prev}");
            prev = s;
        }
        for id in ["rifle", "shotgun", "sniper", "smg", "lmg"] {
            for i in 0..=20 {
                let t = i as f32 * 0.05;
                let s = muzzle_flash_size(t, id);
                assert!(
                    s.is_finite() && s > 0.0 && (0.0975 - 1e-6..=0.319 + 1e-6).contains(&s),
                    "{id} t={t}: size {s} out of bounds"
                );
            }
        }
    }

    #[test]
    fn muzzle_flash_size_eased_settles_quadratically() {
        let base = MUZZLE_FLASH_BASE_SCALE;
        let grow = MUZZLE_FLASH_GROW_SCALE;
        assert!((base - 0.13).abs() < 1e-6, "base {base}");
        assert!((grow - 0.09).abs() < 1e-6, "grow {grow}");
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", ""];
        for id in ids {
            for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    muzzle_flash_size_eased(t, id),
                    0.0,
                    "{id}: non-finite t={t} must return 0.0"
                );
            }
            let sc = muzzle_flash_scale(id);
            for t in [1.0_f32, 2.0] {
                let v = muzzle_flash_size_eased(t, id);
                assert!(
                    (v - (base + grow) * sc).abs() < 1e-6,
                    "{id} t={t}: {v} vs {}",
                    (base + grow) * sc
                );
            }
            for t in [0.0_f32, -1.0] {
                let v = muzzle_flash_size_eased(t, id);
                assert!(
                    (v - base * sc).abs() < 1e-6,
                    "{id} t={t}: {v} vs {}",
                    base * sc
                );
            }
            let half = muzzle_flash_size_eased(0.5, id);
            assert!(
                (half - (base + grow * 0.25) * sc).abs() < 1e-6,
                "{id} t=0.5: {half} vs {}",
                (base + grow * 0.25) * sc
            );
            let quarter = muzzle_flash_size_eased(0.25, id);
            assert!(
                (quarter - (base + grow * 0.0625) * sc).abs() < 1e-6,
                "{id} t=0.25: {quarter} vs {}",
                (base + grow * 0.0625) * sc
            );
            let three_quarter = muzzle_flash_size_eased(0.75, id);
            assert!(
                (three_quarter - (base + grow * 0.5625) * sc).abs() < 1e-6,
                "{id} t=0.75: {three_quarter} vs {}",
                (base + grow * 0.5625) * sc
            );
            let lo = base * sc - 1e-6;
            let hi = (base + grow) * sc + 1e-6;
            let mut prev = f32::NEG_INFINITY;
            for i in 0..100 {
                let t = i as f32 / 99.0;
                let v = muzzle_flash_size_eased(t, id);
                assert!(v.is_finite(), "{id} t={t}: non-finite {v}");
                assert!(
                    v >= prev - 1e-6,
                    "{id} t={t}: eased {v} decreased from {prev}"
                );
                assert!(v >= lo && v <= hi, "{id} t={t}: {v} outside {lo}..={hi}");
                let legacy = muzzle_flash_size(t, id);
                assert!(
                    v <= legacy + 1e-6,
                    "{id} t={t}: eased {v} exceeds legacy {legacy}"
                );
                assert_eq!(
                    v.to_bits(),
                    muzzle_flash_size_eased(t, id).to_bits(),
                    "{id} t={t}: non-deterministic"
                );
                prev = v;
            }
        }
        // Rifle spot values: 0.13 + 0.09 * t^2.
        assert!((muzzle_flash_size_eased(0.5, "rifle") - 0.1525).abs() < 1e-6);
    }

    #[test]
    fn muzzle_flash_size_eased_matches_legacy_at_ends_and_composes_with_flicker_and_scale() {
        let base = MUZZLE_FLASH_BASE_SCALE;
        let famp = MUZZLE_FLASH_FLICKER_AMP;
        assert!((famp - 0.08).abs() < 1e-6, "flicker amp {famp}");
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", ""];
        for id in ids {
            let sc = muzzle_flash_scale(id);
            let floor = base * sc;
            for t in [0.0_f32, 1.0, -1.0, 2.0] {
                let eased = muzzle_flash_size_eased(t, id);
                let legacy = muzzle_flash_size(t, id);
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "{id} t={t}: eased {eased} vs legacy {legacy}"
                );
            }
            for t in [0.25_f32, 0.5, 0.75] {
                let eased = muzzle_flash_size_eased(t, id);
                let legacy = muzzle_flash_size(t, id);
                assert!(
                    eased <= legacy - 1e-3,
                    "{id} t={t}: eased {eased} not strictly below legacy {legacy}"
                );
                assert!(
                    eased >= floor - 1e-6,
                    "{id} t={t}: eased {eased} below floor {floor}"
                );
            }
            let e = muzzle_flash_size_eased(0.5, id);
            let legacy_mid = muzzle_flash_size(0.5, id);
            for now in [0.0_f32, 0.013, 0.31, 1.7] {
                let v = e * muzzle_flash_flicker(now);
                assert!(v.is_finite(), "{id} now={now}: non-finite {v}");
                let lo = e * (1.0 - famp) - 1e-5;
                let hi = e * (1.0 + famp) + 1e-5;
                assert!(
                    v >= lo && v <= hi,
                    "{id} now={now}: {v} outside {lo}..={hi}"
                );
                assert!(
                    v <= legacy_mid * (1.0 + famp) + 1e-5,
                    "{id} now={now}: {v} exceeds legacy bound"
                );
                assert_eq!(
                    v.to_bits(),
                    (e * muzzle_flash_flicker(now)).to_bits(),
                    "{id} now={now}: non-deterministic"
                );
            }
        }
    }

    #[test]
    fn muzzle_flash_flicker_bounded_guards_and_periodic() {
        let amp = MUZZLE_FLASH_FLICKER_AMP;
        let rate = MUZZLE_FLASH_FLICKER_RAD_PER_S;
        assert!((amp - 0.08).abs() < 1e-6, "amp {amp}");
        assert!((rate - 47.0).abs() < 1e-6, "rate {rate}");
        assert!(amp > 0.0 && amp < 0.25, "amp {amp} out of range");
        assert!(rate > 0.0, "rate {rate} must be positive");
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                muzzle_flash_flicker(t),
                1.0,
                "non-finite t={t} must fall back to 1.0"
            );
        }
        assert!(
            (muzzle_flash_flicker(0.0) - 1.0).abs() < 1e-6,
            "t=0 must be neutral: {}",
            muzzle_flash_flicker(0.0)
        );
        let period = TAU / rate;
        let crest = period * 0.25;
        let trough = period * 0.75;
        assert!(
            (muzzle_flash_flicker(crest) - (1.0 + amp)).abs() < 1e-5,
            "crest {} vs {}",
            muzzle_flash_flicker(crest),
            1.0 + amp
        );
        assert!(
            (muzzle_flash_flicker(trough) - (1.0 - amp)).abs() < 1e-5,
            "trough {} vs {}",
            muzzle_flash_flicker(trough),
            1.0 - amp
        );
        let a = muzzle_flash_flicker(0.31);
        let b = muzzle_flash_flicker(0.31 + period);
        assert!((a - b).abs() < 1e-4, "periodic: {a} vs {b}");
        for i in 0..200 {
            let t = period * (i as f32 / 199.0);
            let f = muzzle_flash_flicker(t);
            assert!(f.is_finite(), "t={t}: non-finite {f}");
            assert!(f > 0.0, "t={t}: non-positive {f}");
            assert!(
                (1.0 - amp - 1e-6..=1.0 + amp + 1e-6).contains(&f),
                "t={t}: {f} outside 0.92..=1.08"
            );
            assert_eq!(f, muzzle_flash_flicker(t), "t={t}: non-deterministic");
        }
    }

    #[test]
    fn muzzle_flash_flicker_scales_flash_size_and_guards() {
        let amp = MUZZLE_FLASH_FLICKER_AMP;
        let crest = TAU / (4.0 * MUZZLE_FLASH_FLICKER_RAD_PER_S);
        let trough = 3.0 * crest;
        for id in ["rifle", "shotgun", "sniper", "smg", "lmg", "", "railgun"] {
            for t01 in [0.0_f32, 0.5, 1.0] {
                let base = muzzle_flash_size(t01, id);
                for now in [0.0_f32, 0.31, crest, trough] {
                    let composed = base * muzzle_flash_flicker(now);
                    assert!(
                        composed.is_finite() && composed > 0.0,
                        "{id} t01={t01} now={now}: bad composed {composed}"
                    );
                    if now == 0.0 {
                        assert!(
                            (composed - base).abs() < 1e-6,
                            "{id} t01={t01}: neutral flicker {composed} vs {base}"
                        );
                    } else if now == crest {
                        assert!(
                            (composed - base * (1.0 + amp)).abs() < 1e-6,
                            "{id} t01={t01}: crest {composed} vs {}",
                            base * (1.0 + amp)
                        );
                    } else if now == trough {
                        assert!(
                            (composed - base * (1.0 - amp)).abs() < 1e-6,
                            "{id} t01={t01}: trough {composed} vs {}",
                            base * (1.0 - amp)
                        );
                    }
                }
                for now in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                    let composed = base * muzzle_flash_flicker(now);
                    assert!(
                        (composed - muzzle_flash_size(t01, id)).abs() < 1e-6,
                        "{id} t01={t01} now={now}: fallback {composed} vs {base}"
                    );
                }
            }
        }
        let sniper_base = muzzle_flash_size(1.0, "sniper");
        let sniper_crest = sniper_base * muzzle_flash_flicker(crest);
        assert!(
            (sniper_crest - sniper_base * 1.08).abs() < 1e-5,
            "sniper crest {sniper_crest} vs {}",
            sniper_base * 1.08
        );
        assert!(
            sniper_crest > sniper_base,
            "sniper crest {sniper_crest} must exceed base {sniper_base}"
        );
        assert_eq!(
            sniper_crest,
            sniper_base * muzzle_flash_flicker(crest),
            "deterministic"
        );
    }

    #[test]
    fn muzzle_flash_flicker_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        let rate = MUZZLE_FLASH_FLICKER_RAD_PER_S;
        let amp = MUZZLE_FLASH_FLICKER_AMP;
        assert!((amp - 0.08).abs() < 1e-6, "amp {amp}");
        assert!((rate - 47.0).abs() < 1e-6, "rate {rate}");
        let crest = std::f32::consts::FRAC_PI_2 / rate;
        let trough = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crossing = std::f32::consts::PI / rate;
        for t in [crest, trough, 0.0_f32, crossing] {
            let eased = muzzle_flash_flicker_eased(t);
            let legacy = muzzle_flash_flicker(t);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "t={t}: eased {eased} vs legacy {legacy}"
            );
        }
        assert!(
            (muzzle_flash_flicker_eased(crest) - (1.0 + amp)).abs() < 1e-6,
            "crest {} vs {}",
            muzzle_flash_flicker_eased(crest),
            1.0 + amp
        );
        assert!(
            (muzzle_flash_flicker_eased(trough) - (1.0 - amp)).abs() < 1e-6,
            "trough {} vs {}",
            muzzle_flash_flicker_eased(trough),
            1.0 - amp
        );
        for t in [0.0_f32, crossing] {
            assert!(
                (muzzle_flash_flicker_eased(t) - 1.0).abs() < 1e-6,
                "crossing t={t}: {} vs 1.0",
                muzzle_flash_flicker_eased(t)
            );
        }
        // Shoulders: smoothstep pushes the curve outward past the raw sine
        // while staying inside the amplitude bounds.
        let upper = std::f32::consts::FRAC_PI_4 / rate;
        let lower = -std::f32::consts::FRAC_PI_4 / rate;
        let eased_upper = muzzle_flash_flicker_eased(upper);
        let legacy_upper = muzzle_flash_flicker(upper);
        assert!(
            eased_upper > legacy_upper && eased_upper <= 1.0 + amp + 1e-6,
            "upper shoulder eased {eased_upper} vs legacy {legacy_upper}"
        );
        let eased_lower = muzzle_flash_flicker_eased(lower);
        let legacy_lower = muzzle_flash_flicker(lower);
        assert!(
            eased_lower < legacy_lower && eased_lower >= 1.0 - amp - 1e-6,
            "lower shoulder eased {eased_lower} vs legacy {legacy_lower}"
        );
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                muzzle_flash_flicker_eased(t),
                1.0,
                "non-finite t={t} must fall back to 1.0"
            );
        }
        for i in 0..=2000 {
            let t = i as f32 * 0.05;
            let v = muzzle_flash_flicker_eased(t);
            assert!(v.is_finite(), "t={t}: non-finite {v}");
            assert!(v > 0.0, "t={t}: non-positive {v}");
            assert!(
                (1.0 - amp - 1e-6..=1.0 + amp + 1e-6).contains(&v),
                "t={t}: {v} outside 0.92..=1.08"
            );
            assert_eq!(v, muzzle_flash_flicker_eased(t), "t={t}: non-deterministic");
        }
    }

    #[test]
    fn muzzle_flash_flicker_eased_composes_with_size_eased_quads() {
        let rate = MUZZLE_FLASH_FLICKER_RAD_PER_S;
        let amp = MUZZLE_FLASH_FLICKER_AMP;
        let crest = std::f32::consts::FRAC_PI_2 / rate;
        let trough = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crossing = std::f32::consts::PI / rate;
        // Legacy raw helper still returns its original sine values.
        assert!(
            (muzzle_flash_flicker(crest) - (1.0 + amp)).abs() < 1e-5,
            "legacy crest {} vs {}",
            muzzle_flash_flicker(crest),
            1.0 + amp
        );
        assert!(
            (muzzle_flash_flicker(trough) - (1.0 - amp)).abs() < 1e-5,
            "legacy trough {} vs {}",
            muzzle_flash_flicker(trough),
            1.0 - amp
        );
        let ids = ["rifle", "sniper", "shotgun", "smg", "lmg", ""];
        for id in ids {
            for t01 in [0.0_f32, 0.25, 0.5, 1.0] {
                let size = muzzle_flash_size_eased(t01, id);
                for now in [crest, trough, crossing, 0.0_f32, 0.7] {
                    let s = size * muzzle_flash_flicker_eased(now);
                    assert!(
                        s.is_finite() && s > 0.0,
                        "{id} t01={t01} now={now}: bad composed {s}"
                    );
                    let lo = size * (1.0 - amp) - 1e-6;
                    let hi = size * (1.0 + amp) + 1e-6;
                    assert!(
                        s >= lo && s <= hi,
                        "{id} t01={t01} now={now}: {s} outside {lo}..={hi}"
                    );
                    if now == crest {
                        assert!(
                            (s - size * (1.0 + amp)).abs() < 1e-6,
                            "{id} t01={t01}: crest {s} vs {}",
                            size * (1.0 + amp)
                        );
                    } else if now == trough {
                        assert!(
                            (s - size * (1.0 - amp)).abs() < 1e-6,
                            "{id} t01={t01}: trough {s} vs {}",
                            size * (1.0 - amp)
                        );
                    } else if now == 0.0 {
                        assert!(
                            (s - size).abs() < 1e-6,
                            "{id} t01={t01}: neutral {s} vs {size}"
                        );
                    }
                    assert_eq!(
                        s.to_bits(),
                        (size * muzzle_flash_flicker_eased(now)).to_bits(),
                        "{id} t01={t01} now={now}: non-deterministic"
                    );
                }
            }
        }
    }

    #[test]
    fn muzzle_flash_flicker_eased_preserves_period_and_bounds() {
        let amp = MUZZLE_FLASH_FLICKER_AMP;
        let rate = MUZZLE_FLASH_FLICKER_RAD_PER_S;
        let period = TAU / rate;
        for t in [0.0_f32, 0.13, 0.7, 1.9] {
            let a = muzzle_flash_flicker_eased(t);
            let b = muzzle_flash_flicker_eased(t + period);
            assert!((a - b).abs() < 1e-4, "period t={t}: {a} vs {b}");
            for v in [a, b] {
                assert!(
                    (1.0 - amp - 1e-6..=1.0 + amp + 1e-6).contains(&v),
                    "t={t}: {v} outside 0.92..=1.08"
                );
            }
            // 1.3 periods equals 0.3 periods: an integer number of cycles
            // cancels out while 0.3 cycles remains.
            let c = muzzle_flash_flicker_eased(t + 1.3 * period);
            let d = muzzle_flash_flicker_eased(t + 0.3 * period);
            assert!((c - d).abs() < 1e-4, "1.3-period shift t={t}: {c} vs {d}");
        }
        for i in 0..=2000 {
            let t = i as f32 * 0.05;
            let v = muzzle_flash_flicker_eased(t);
            assert!(v.is_finite(), "t={t}: non-finite {v}");
            assert!(v > 0.0, "t={t}: non-positive {v}");
            assert!(
                (1.0 - amp - 1e-6..=1.0 + amp + 1e-6).contains(&v),
                "t={t}: {v} outside 0.92..=1.08"
            );
            assert_eq!(v, muzzle_flash_flicker_eased(t), "t={t}: non-deterministic");
        }
        let crest = std::f32::consts::FRAC_PI_2 / rate;
        let trough = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crossing = std::f32::consts::PI / rate;
        for t in [crest, trough, 0.0_f32, crossing] {
            assert!(
                (muzzle_flash_flicker_eased(t) - muzzle_flash_flicker(t)).abs() < 1e-6,
                "legacy parity t={t}: {} vs {}",
                muzzle_flash_flicker_eased(t),
                muzzle_flash_flicker(t)
            );
        }
    }

    #[test]
    fn muzzle_smoke_scale_per_weapon_and_catalog() {
        assert_eq!(muzzle_smoke_scale("rifle"), 1.0);
        assert_eq!(muzzle_smoke_scale(""), 1.0);
        assert_eq!(muzzle_smoke_scale("plasma-launcher"), 1.0);
        assert!((muzzle_smoke_scale("sniper") - 1.35).abs() < 1e-6);
        assert!((muzzle_smoke_scale("shotgun") - 1.3).abs() < 1e-6);
        assert!((muzzle_smoke_scale("lmg") - 1.15).abs() < 1e-6);
        assert!((muzzle_smoke_scale("smg") - 0.8).abs() < 1e-6);
        assert!(
            muzzle_smoke_scale("smg") < muzzle_smoke_scale("rifle")
                && muzzle_smoke_scale("rifle") < muzzle_smoke_scale("lmg")
                && muzzle_smoke_scale("lmg") < muzzle_smoke_scale("shotgun")
                && muzzle_smoke_scale("shotgun") < muzzle_smoke_scale("sniper"),
            "expected smg < rifle < lmg < shotgun < sniper"
        );
        for w in crate::game::weapon_catalog() {
            let s = muzzle_smoke_scale(&w.id);
            assert!(
                s.is_finite() && (0.5..=1.5).contains(&s) && s > 0.0,
                "weapon {} mapped to bad smoke scale {s}",
                w.id
            );
            assert_eq!(
                s,
                muzzle_smoke_scale(&w.id),
                "non-deterministic smoke scale for {}",
                w.id
            );
        }
        assert_eq!(
            muzzle_smoke_scale("sniper"),
            muzzle_smoke_scale("sniper"),
            "deterministic"
        );
    }

    #[test]
    fn muzzle_smoke_life_scale_biases_heavy_and_smg() {
        let sniper = muzzle_smoke_life_scale("sniper");
        let lmg = muzzle_smoke_life_scale("lmg");
        let shotgun = muzzle_smoke_life_scale("shotgun");
        let smg = muzzle_smoke_life_scale("smg");
        let rifle = muzzle_smoke_life_scale("rifle");
        let empty = muzzle_smoke_life_scale("");
        let unknown = muzzle_smoke_life_scale("railgun");
        assert!((sniper - 1.25).abs() < 1e-6);
        assert!((lmg - 1.15).abs() < 1e-6);
        assert!((shotgun - 1.1).abs() < 1e-6);
        assert!((smg - 0.85).abs() < 1e-6);
        assert_eq!(rifle, 1.0);
        assert_eq!(empty, 1.0);
        assert_eq!(unknown, 1.0);
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"] {
            let s = muzzle_smoke_life_scale(id);
            assert!(
                s.is_finite() && s > 0.0 && (0.8..=1.3).contains(&s),
                "weapon {id} mapped to bad muzzle smoke life scale {s}"
            );
        }
        assert!(
            sniper > lmg && lmg > shotgun && shotgun > rifle && rifle > smg,
            "expected sniper > lmg > shotgun > rifle > smg"
        );
        assert_eq!(sniper, muzzle_smoke_life_scale("sniper"), "deterministic");
    }

    #[test]
    fn muzzle_smoke_life_s_scales_base_lifetime() {
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle"] {
            let total = muzzle_smoke_life_s(id);
            let expected = MUZZLE_SMOKE_LIFE_S * muzzle_smoke_life_scale(id);
            assert!(
                (total - expected).abs() < 1e-6,
                "id={id} total={total} expected={expected}"
            );
            assert!(total.is_finite() && total > 0.0);
            let raw = muzzle_smoke_life_scale(id);
            assert!(
                (sanitize_impact_scale(raw) - raw).abs() < 1e-6,
                "id={id} life scale {raw} must survive emit sanitization"
            );
        }
        let sniper = muzzle_smoke_life_s("sniper");
        let smg = muzzle_smoke_life_s("smg");
        let rifle = muzzle_smoke_life_s("rifle");
        assert!((sniper - 0.875).abs() < 1e-5);
        assert!((smg - 0.595).abs() < 1e-5);
        assert!((rifle - MUZZLE_SMOKE_LIFE_S).abs() < 1e-6);
    }

    #[test]
    fn muzzle_smoke_for_records_weapon_scale() {
        let mut q = VfxQueue::default();
        q.muzzle_smoke_for(Vec3::new(1.0, 2.0, 3.0), "sniper");
        assert_eq!(q.events.len(), 1);
        match q.events[0] {
            VfxEvent::MuzzleSmoke {
                pos,
                size_scale,
                life_scale,
            } => {
                assert_eq!(pos, Vec3::new(1.0, 2.0, 3.0));
                assert!((size_scale - 1.35).abs() < 1e-6);
                assert!(size_scale.is_finite());
                assert!((life_scale - 1.25).abs() < 1e-6);
                assert!(life_scale.is_finite());
            }
            other => panic!("expected MuzzleSmoke, got {other:?}"),
        }
        q.muzzle_smoke(Vec3::ZERO);
        assert_eq!(q.events.len(), 2);
        match q.events[1] {
            VfxEvent::MuzzleSmoke {
                pos,
                size_scale,
                life_scale,
            } => {
                assert_eq!(pos, Vec3::ZERO);
                assert_eq!(size_scale, 1.0);
                assert_eq!(life_scale, 1.0);
            }
            other => panic!("expected MuzzleSmoke, got {other:?}"),
        }
        q.muzzle_smoke_for(Vec3::new(0.5, 1.5, -2.0), "unknown-blaster");
        assert_eq!(q.events.len(), 3);
        match q.events[2] {
            VfxEvent::MuzzleSmoke {
                pos,
                size_scale,
                life_scale,
            } => {
                assert_eq!(pos, Vec3::new(0.5, 1.5, -2.0));
                assert_eq!(size_scale, 1.0);
                assert!(size_scale.is_finite());
                assert_eq!(life_scale, 1.0);
                assert!(life_scale.is_finite());
            }
            other => panic!("expected MuzzleSmoke, got {other:?}"),
        }
        let mut a = VfxQueue::default();
        let mut b = VfxQueue::default();
        a.muzzle_smoke_for(Vec3::new(4.0, 5.0, 6.0), "smg");
        b.muzzle_smoke_for(Vec3::new(4.0, 5.0, 6.0), "smg");
        assert_eq!(a.events.len(), b.events.len());
        match (&a.events[0], &b.events[0]) {
            (
                VfxEvent::MuzzleSmoke {
                    pos: pa,
                    size_scale: sa,
                    life_scale: la,
                },
                VfxEvent::MuzzleSmoke {
                    pos: pb,
                    size_scale: sb,
                    life_scale: lb,
                },
            ) => {
                assert_eq!(pa, pb);
                assert_eq!(sa, sb);
                assert_eq!(la, lb);
                assert!((*sa - 0.8).abs() < 1e-6 && sa.is_finite());
                assert!((*la - 0.85).abs() < 1e-6 && la.is_finite());
            }
            other => panic!("expected two MuzzleSmoke events, got {other:?}"),
        }
    }

    #[test]
    fn muzzle_smoke_plume_velocity_scales_rise_and_drift() {
        let vels = [
            Vec3::new(0.25, 0.55, -0.25),
            Vec3::new(0.0, 0.55, 0.0),
            Vec3::new(-0.1, 0.55, 0.2),
        ];
        let scales = [0.5_f32, 0.8, 1.0, 1.15, 1.35, 1.5];
        for vel in vels {
            for s in scales {
                let got = muzzle_smoke_plume_velocity(vel, s);
                let expected = vel * s;
                for axis in 0..3 {
                    assert!(
                        (got[axis] - expected[axis]).abs() < 1e-6,
                        "vel={vel:?} scale={s} axis={axis} got={got:?} expected={expected:?}"
                    );
                }
            }
            // Scale 1.0 returns the sample bit-for-bit.
            assert_eq!(muzzle_smoke_plume_velocity(vel, 1.0), vel);
            // Non-finite scales sanitise to 1.0 and return the sample exactly.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(muzzle_smoke_plume_velocity(vel, bad), vel);
            }
            // Low scales clamp to 0.5.
            for low in [0.0_f32, -3.0] {
                let got = muzzle_smoke_plume_velocity(vel, low);
                let expected = vel * 0.5;
                for axis in 0..3 {
                    assert!(
                        (got[axis] - expected[axis]).abs() < 1e-6,
                        "vel={vel:?} low scale={low} axis={axis} got={got:?}"
                    );
                }
            }
            // High scales clamp to 1.5.
            let high = muzzle_smoke_plume_velocity(vel, 9.0);
            let expected_high = vel * 1.5;
            for axis in 0..3 {
                assert!(
                    (high[axis] - expected_high[axis]).abs() < 1e-6,
                    "vel={vel:?} high scale axis={axis} got={high:?}"
                );
            }
            assert_eq!(
                muzzle_smoke_plume_velocity(vel, 1.35),
                muzzle_smoke_plume_velocity(vel, 1.35),
                "deterministic"
            );
        }
        // Any non-finite velocity component yields Vec3::ZERO exactly.
        for bad_vel in [
            Vec3::new(f32::NAN, 0.55, 0.0),
            Vec3::new(0.0, f32::INFINITY, 0.0),
            Vec3::new(0.0, 0.55, f32::NEG_INFINITY),
            Vec3::new(f32::NAN, f32::NAN, f32::NAN),
        ] {
            for s in [0.5_f32, 1.0, 1.35] {
                assert_eq!(muzzle_smoke_plume_velocity(bad_vel, s), Vec3::ZERO);
            }
        }
    }

    #[test]
    fn muzzle_smoke_plume_velocity_biases_heavy_and_smg() {
        let base = Vec3::new(0.25, 0.55, -0.25);
        let rise = MUZZLE_SMOKE_RISE;
        let drift = MUZZLE_SMOKE_DRIFT;
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "", "railgun"] {
            let s = muzzle_smoke_scale(id);
            let got = muzzle_smoke_plume_velocity(base, s);
            let expected = base * s;
            for axis in 0..3 {
                assert!(
                    (got[axis] - expected[axis]).abs() < 1e-6,
                    "id={id} axis={axis} got={got:?} expected={expected:?}"
                );
            }
            assert!(got.is_finite(), "id={id} produced non-finite {got:?}");
            assert!(
                got.y.abs() <= rise * 1.5 + 1e-5,
                "id={id} rise {} out of bounds",
                got.y
            );
            assert!(
                got.x.abs() <= drift * 1.5 + 1e-5,
                "id={id} x drift {} out of bounds",
                got.x
            );
            assert!(
                got.z.abs() <= drift * 1.5 + 1e-5,
                "id={id} z drift {} out of bounds",
                got.z
            );
            assert_eq!(
                got,
                muzzle_smoke_plume_velocity(base, s),
                "id={id} deterministic"
            );
        }
        for id in ["rifle", "", "railgun"] {
            let got = muzzle_smoke_plume_velocity(base, muzzle_smoke_scale(id));
            for axis in 0..3 {
                assert!(
                    (got[axis] - base[axis]).abs() < 1e-6,
                    "id={id} axis={axis} must equal base, got {got:?}"
                );
            }
        }
        let sniper = muzzle_smoke_plume_velocity(base, muzzle_smoke_scale("sniper"));
        let rifle = muzzle_smoke_plume_velocity(base, muzzle_smoke_scale("rifle"));
        let smg = muzzle_smoke_plume_velocity(base, muzzle_smoke_scale("smg"));
        assert!(
            sniper.y > rifle.y && rifle.y > smg.y,
            "expected sniper {} > rifle {} > smg {} rise",
            sniper.y,
            rifle.y,
            smg.y
        );
        assert!(
            sniper.x.abs() > rifle.x.abs() && rifle.x.abs() > smg.x.abs(),
            "expected sniper {} > rifle {} > smg {} x drift",
            sniper.x.abs(),
            rifle.x.abs(),
            smg.x.abs()
        );
        assert!(
            sniper.z.abs() > rifle.z.abs() && rifle.z.abs() > smg.z.abs(),
            "expected sniper {} > rifle {} > smg {} z drift",
            sniper.z.abs(),
            rifle.z.abs(),
            smg.z.abs()
        );
    }

    #[test]
    fn muzzle_smoke_spin_scaled_follows_size_scale_and_guards() {
        let spins = [
            Vec3::new(2.5, -2.5, 1.25),
            Vec3::new(0.0, 2.5, 0.0),
            Vec3::new(-1.0, 0.5, 2.0),
        ];
        let scales = [0.5_f32, 0.8, 1.0, 1.15, 1.35, 1.5];
        for spin in spins {
            for s in scales {
                let got = muzzle_smoke_spin_scaled(spin, s);
                let expected = spin * s;
                for axis in 0..3 {
                    assert!(
                        (got[axis] - expected[axis]).abs() < 1e-6,
                        "spin={spin:?} scale={s} axis={axis} got={got:?} expected={expected:?}"
                    );
                }
            }
            // Scale 1.0 returns the sample bit-for-bit.
            assert_eq!(muzzle_smoke_spin_scaled(spin, 1.0), spin);
            // Non-finite scales sanitise to 1.0 and return the sample exactly.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(muzzle_smoke_spin_scaled(spin, bad), spin);
            }
            // Low scales clamp to 0.5.
            for low in [0.0_f32, -3.0] {
                let got = muzzle_smoke_spin_scaled(spin, low);
                let expected = spin * 0.5;
                for axis in 0..3 {
                    assert!(
                        (got[axis] - expected[axis]).abs() < 1e-6,
                        "spin={spin:?} low scale={low} axis={axis} got={got:?}"
                    );
                }
            }
            // High scales clamp to 1.5.
            let high = muzzle_smoke_spin_scaled(spin, 9.0);
            let expected_high = spin * 1.5;
            for axis in 0..3 {
                assert!(
                    (high[axis] - expected_high[axis]).abs() < 1e-6,
                    "spin={spin:?} high scale axis={axis} got={high:?}"
                );
            }
            assert_eq!(
                muzzle_smoke_spin_scaled(spin, 1.35),
                muzzle_smoke_spin_scaled(spin, 1.35),
                "deterministic"
            );
        }
        // Any non-finite spin component yields Vec3::ZERO exactly.
        for bad_spin in [
            Vec3::new(f32::NAN, 2.5, 0.0),
            Vec3::new(0.0, f32::INFINITY, 0.0),
            Vec3::new(0.0, 2.5, f32::NEG_INFINITY),
            Vec3::new(f32::NAN, f32::NAN, f32::NAN),
        ] {
            for s in [0.5_f32, 1.0, 1.35] {
                assert_eq!(muzzle_smoke_spin_scaled(bad_spin, s), Vec3::ZERO);
            }
        }
    }

    #[test]
    fn muzzle_smoke_spin_scaled_biases_heavy_and_smg() {
        let base = Vec3::new(2.5, -2.5, 1.25);
        let max_spin = MUZZLE_SMOKE_SPIN;
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "", "railgun"] {
            let s = muzzle_smoke_scale(id);
            let got = muzzle_smoke_spin_scaled(base, s);
            let expected = base * s;
            for axis in 0..3 {
                assert!(
                    (got[axis] - expected[axis]).abs() < 1e-6,
                    "id={id} axis={axis} got={got:?} expected={expected:?}"
                );
            }
            assert!(got.is_finite(), "id={id} produced non-finite {got:?}");
            for axis in 0..3 {
                assert!(
                    got[axis].abs() <= max_spin * 1.5 + 1e-5,
                    "id={id} axis={axis} spin {} out of bounds",
                    got[axis]
                );
            }
            assert_eq!(
                got,
                muzzle_smoke_spin_scaled(base, s),
                "id={id} deterministic"
            );
        }
        for id in ["rifle", "", "railgun"] {
            let got = muzzle_smoke_spin_scaled(base, muzzle_smoke_scale(id));
            for axis in 0..3 {
                assert!(
                    (got[axis] - base[axis]).abs() < 1e-6,
                    "id={id} axis={axis} must equal base, got {got:?}"
                );
            }
        }
        let sniper = muzzle_smoke_spin_scaled(base, muzzle_smoke_scale("sniper"));
        let rifle = muzzle_smoke_spin_scaled(base, muzzle_smoke_scale("rifle"));
        let smg = muzzle_smoke_spin_scaled(base, muzzle_smoke_scale("smg"));
        let sniper_max = sniper.x.abs().max(sniper.y.abs()).max(sniper.z.abs());
        let rifle_max = rifle.x.abs().max(rifle.y.abs()).max(rifle.z.abs());
        let smg_max = smg.x.abs().max(smg.y.abs()).max(smg.z.abs());
        assert!(
            sniper_max > rifle_max && rifle_max > smg_max,
            "expected sniper max {sniper_max} > rifle max {rifle_max} > smg max {smg_max}"
        );
    }

    #[test]
    fn impact_burst_scale_per_weapon_and_catalog() {
        assert_eq!(impact_burst_scale("rifle"), 1.0);
        assert_eq!(impact_burst_scale(""), 1.0);
        assert_eq!(impact_burst_scale("plasma-launcher"), 1.0);
        assert!((impact_burst_scale("sniper") - 1.4).abs() < 1e-6);
        assert!((impact_burst_scale("shotgun") - 1.3).abs() < 1e-6);
        assert!((impact_burst_scale("lmg") - 1.15).abs() < 1e-6);
        assert!((impact_burst_scale("smg") - 0.8).abs() < 1e-6);
        assert!(
            impact_burst_scale("smg") < impact_burst_scale("rifle")
                && impact_burst_scale("rifle") < impact_burst_scale("lmg")
                && impact_burst_scale("lmg") < impact_burst_scale("shotgun")
                && impact_burst_scale("shotgun") < impact_burst_scale("sniper"),
            "expected smg < rifle < lmg < shotgun < sniper"
        );
        for w in crate::game::weapon_catalog() {
            let s = impact_burst_scale(&w.id);
            assert!(
                s.is_finite() && (0.5..=1.5).contains(&s) && s > 0.0,
                "weapon {} mapped to bad impact burst scale {s}",
                w.id
            );
            assert_eq!(
                s,
                impact_burst_scale(&w.id),
                "non-deterministic impact burst scale for {}",
                w.id
            );
        }
        assert_eq!(
            impact_burst_scale("sniper"),
            impact_burst_scale("sniper"),
            "deterministic"
        );
    }

    #[test]
    fn impact_burst_for_records_weapon_scale() {
        let mut q = VfxQueue::default();
        let pos = Vec3::new(1.0, 2.0, 3.0);
        q.impact_burst_for(pos, true, "sniper");
        assert_eq!(q.events.len(), 1);
        assert_eq!(q.last_impact, Some(pos));
        match q.events[0] {
            VfxEvent::ImpactBurst {
                pos: p,
                on_player,
                size_scale,
            } => {
                assert_eq!(p, pos);
                assert!(on_player);
                assert!((size_scale - 1.4).abs() < 1e-6);
                assert!(size_scale.is_finite());
            }
            other => panic!("expected ImpactBurst, got {other:?}"),
        }
        q.impact_burst(Vec3::ZERO, false);
        assert_eq!(q.events.len(), 2);
        assert_eq!(q.last_impact, Some(Vec3::ZERO));
        match q.events[1] {
            VfxEvent::ImpactBurst {
                pos: p,
                on_player,
                size_scale,
            } => {
                assert_eq!(p, Vec3::ZERO);
                assert!(!on_player);
                assert_eq!(size_scale, 1.0);
            }
            other => panic!("expected ImpactBurst, got {other:?}"),
        }
        q.impact_burst_for(Vec3::new(0.5, 1.5, -2.0), false, "unknown-blaster");
        assert_eq!(q.events.len(), 3);
        assert_eq!(q.last_impact, Some(Vec3::new(0.5, 1.5, -2.0)));
        match q.events[2] {
            VfxEvent::ImpactBurst {
                pos: p,
                on_player,
                size_scale,
            } => {
                assert_eq!(p, Vec3::new(0.5, 1.5, -2.0));
                assert!(!on_player);
                assert_eq!(size_scale, 1.0);
                assert!(size_scale.is_finite());
            }
            other => panic!("expected ImpactBurst, got {other:?}"),
        }
        let mut a = VfxQueue::default();
        let mut b = VfxQueue::default();
        a.impact_burst_for(Vec3::new(4.0, 5.0, 6.0), true, "smg");
        b.impact_burst_for(Vec3::new(4.0, 5.0, 6.0), true, "smg");
        assert_eq!(a.events.len(), b.events.len());
        assert_eq!(a.last_impact, b.last_impact);
        match (&a.events[0], &b.events[0]) {
            (
                VfxEvent::ImpactBurst {
                    pos: pa,
                    on_player: oa,
                    size_scale: sa,
                },
                VfxEvent::ImpactBurst {
                    pos: pb,
                    on_player: ob,
                    size_scale: sb,
                },
            ) => {
                assert_eq!(pa, pb);
                assert_eq!(oa, ob);
                assert_eq!(sa, sb);
                assert!((*sa - 0.8).abs() < 1e-6 && sa.is_finite());
            }
            other => panic!("expected two ImpactBurst events, got {other:?}"),
        }
    }

    #[test]
    fn sanitize_impact_scale_clamps_and_falls_back() {
        assert_eq!(sanitize_impact_scale(f32::NAN), 1.0);
        assert_eq!(sanitize_impact_scale(f32::INFINITY), 1.0);
        assert_eq!(sanitize_impact_scale(f32::NEG_INFINITY), 1.0);
        assert_eq!(sanitize_impact_scale(0.0), 0.5);
        assert_eq!(sanitize_impact_scale(-3.0), 0.5);
        assert_eq!(sanitize_impact_scale(0.5), 0.5);
        assert_eq!(sanitize_impact_scale(1.5), 1.5);
        assert_eq!(sanitize_impact_scale(9.0), 1.5);
        assert_eq!(sanitize_impact_scale(1.0), 1.0);
        assert_eq!(sanitize_impact_scale(1.15), 1.15);
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "unknown"] {
            let s = sanitize_impact_scale(impact_burst_scale(id));
            assert_eq!(s, impact_burst_scale(id));
            assert!(s.is_finite() && (0.5..=1.5).contains(&s));
        }
    }

    #[test]
    fn hit_pop_spark_count_for_scales_base_and_guards() {
        for killed in [true, false] {
            let base = hit_pop_spark_base(killed);
            // Scale 1.0 keeps the historical base count exactly.
            assert_eq!(hit_pop_spark_count_for(killed, 1.0), base);
            // Per-weapon style scales, rounded to nearest.
            if killed {
                let sniper = 15;
                let smg = 10;
                let floor_scale = 6;
                let cap_scale = 18;
                assert_eq!(hit_pop_spark_count_for(true, 1.25), sniper);
                assert_eq!(hit_pop_spark_count_for(true, 0.85), smg);
                assert_eq!(hit_pop_spark_count_for(true, 0.5), floor_scale);
                assert_eq!(hit_pop_spark_count_for(true, 1.5), cap_scale);
            } else {
                // 5 * 1.25 = 6.25 rounds to 6; 5 * 0.85 = 4.25 -> 4;
                // 5 * 0.5 = 2.5 rounds to 3; 5 * 1.5 = 7.5 rounds to 8.
                let shotgun = 6;
                let smg = 4;
                let floor_scale = 3;
                let cap_scale = 8;
                assert_eq!(hit_pop_spark_count_for(false, 1.25), shotgun);
                assert_eq!(hit_pop_spark_count_for(false, 0.85), smg);
                assert_eq!(hit_pop_spark_count_for(false, 0.5), floor_scale);
                assert_eq!(hit_pop_spark_count_for(false, 1.5), cap_scale);
            }
            // Non-finite scales fall back to 1.0 -> base counts.
            assert_eq!(hit_pop_spark_count_for(killed, f32::NAN), base);
            assert_eq!(hit_pop_spark_count_for(killed, f32::INFINITY), base);
            assert_eq!(hit_pop_spark_count_for(killed, f32::NEG_INFINITY), base);
            // Finite out-of-range scales clamp to [0.5, 1.5].
            let at_half = hit_pop_spark_count_for(killed, 0.5);
            let at_cap = hit_pop_spark_count_for(killed, 1.5);
            assert_eq!(hit_pop_spark_count_for(killed, 0.0), at_half);
            assert_eq!(hit_pop_spark_count_for(killed, -3.0), at_half);
            assert_eq!(hit_pop_spark_count_for(killed, 9.0), at_cap);
            // 100-sample sweep over [0.5, 1.5]: bounded 1..=18,
            // non-decreasing, deterministic.
            let mut prev = 0u32;
            for i in 0..100 {
                let scale = 0.5 + (i as f32 / 99.0);
                assert!((0.5..=1.5).contains(&scale));
                let n = hit_pop_spark_count_for(killed, scale);
                assert!((1..=18).contains(&n), "scale {scale} gave {n}");
                assert!(n >= prev, "non-monotonic at scale {scale}: {n} < {prev}");
                assert_eq!(n, hit_pop_spark_count_for(killed, scale), "deterministic");
                prev = n;
            }
        }
        // Per-weapon: sniper/shotgun/lmg throw more sparks than rifle,
        // smg fewer; rifle/unknown/empty keep the base counts exactly.
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        let scales: Vec<f32> = ids.iter().map(|id| hit_pop_weapon_scale(id)).collect();
        let sniper_scale = scales[0];
        let shotgun_scale = scales[1];
        let lmg_scale = scales[2];
        let rifle_scale = scales[3];
        let smg_scale = scales[4];
        let empty_scale = scales[5];
        let unknown_scale = scales[6];
        let kill_base = hit_pop_spark_base(true);
        let hit_base = hit_pop_spark_base(false);
        assert!(sniper_scale > rifle_scale && shotgun_scale > rifle_scale);
        assert!(lmg_scale > rifle_scale && smg_scale < rifle_scale);
        let sniper_kill = hit_pop_spark_count_for(true, sniper_scale);
        let rifle_kill = hit_pop_spark_count_for(true, rifle_scale);
        let smg_kill = hit_pop_spark_count_for(true, smg_scale);
        assert_eq!(rifle_kill, kill_base);
        assert!(sniper_kill > rifle_kill && rifle_kill > smg_kill);
        assert!(sniper_kill >= hit_pop_spark_count_for(true, shotgun_scale));
        assert!(
            hit_pop_spark_count_for(true, shotgun_scale)
                >= hit_pop_spark_count_for(true, lmg_scale)
        );
        assert_eq!(hit_pop_spark_count_for(true, empty_scale), kill_base);
        assert_eq!(hit_pop_spark_count_for(true, unknown_scale), kill_base);
        let rifle_hit = hit_pop_spark_count_for(false, rifle_scale);
        let smg_hit = hit_pop_spark_count_for(false, smg_scale);
        assert_eq!(rifle_hit, hit_base);
        assert!(hit_pop_spark_count_for(false, sniper_scale) > rifle_hit);
        assert!(rifle_hit > smg_hit);
        assert_eq!(hit_pop_spark_count_for(false, empty_scale), hit_base);
        assert_eq!(hit_pop_spark_count_for(false, unknown_scale), hit_base);
        for id in ids {
            let s = hit_pop_weapon_scale(id);
            for killed in [true, false] {
                let n = hit_pop_spark_count_for(killed, s);
                assert!(
                    (1..=18).contains(&n),
                    "{id} killed={killed} scale={s} gave bad count {n}"
                );
            }
        }
    }

    #[test]
    fn impact_chip_count_for_scales_base_and_guards() {
        let player_base = 12u32;
        let world_base = 8u32;
        for on_player in [true, false] {
            let base = if on_player { player_base } else { world_base };
            // Scale 1.0 keeps the historical base count exactly.
            assert_eq!(impact_chip_count_for(on_player, 1.0), base);
            if on_player {
                let cap_scale = 18;
                let floor_scale = 6;
                let sniper = 15;
                assert_eq!(impact_chip_count_for(true, 1.5), cap_scale);
                assert_eq!(impact_chip_count_for(true, 0.5), floor_scale);
                assert_eq!(impact_chip_count_for(true, 1.25), sniper);
            } else {
                let cap_scale = 12;
                let floor_scale = 4;
                let shotgun = 10;
                assert_eq!(impact_chip_count_for(false, 1.5), cap_scale);
                assert_eq!(impact_chip_count_for(false, 0.5), floor_scale);
                assert_eq!(impact_chip_count_for(false, 1.25), shotgun);
            }
            // Non-finite scales fall back to 1.0 -> base counts.
            assert_eq!(impact_chip_count_for(on_player, f32::NAN), base);
            assert_eq!(impact_chip_count_for(on_player, f32::INFINITY), base);
            assert_eq!(impact_chip_count_for(on_player, f32::NEG_INFINITY), base);
            // Finite out-of-range scales clamp to [0.5, 1.5].
            let at_half = impact_chip_count_for(on_player, 0.5);
            let at_cap = impact_chip_count_for(on_player, 1.5);
            assert_eq!(impact_chip_count_for(on_player, 0.0), at_half);
            assert_eq!(impact_chip_count_for(on_player, -1.0), at_half);
            assert_eq!(impact_chip_count_for(on_player, 3.0), at_cap);
            // 100-sample sweep over [0.5, 1.5]: bounded 1..=18,
            // non-decreasing, deterministic.
            let mut prev = 0u32;
            for i in 0..100 {
                let scale = 0.5 + (i as f32 / 99.0);
                assert!((0.5..=1.5).contains(&scale));
                let n = impact_chip_count_for(on_player, scale);
                assert!((1..=18).contains(&n), "scale {scale} gave {n}");
                assert!(n >= prev, "non-monotonic at scale {scale}: {n} < {prev}");
                assert_eq!(n, impact_chip_count_for(on_player, scale), "deterministic");
                prev = n;
            }
        }
        // Per-weapon: sniper/shotgun/lmg throw more chips than rifle,
        // smg fewer; rifle/unknown/empty keep the base counts exactly.
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        let scales: Vec<f32> = ids.iter().map(|id| impact_burst_scale(id)).collect();
        let sniper_scale = scales[0];
        let shotgun_scale = scales[1];
        let lmg_scale = scales[2];
        let rifle_scale = scales[3];
        let smg_scale = scales[4];
        let empty_scale = scales[5];
        let unknown_scale = scales[6];
        assert!(sniper_scale > rifle_scale && shotgun_scale > rifle_scale);
        assert!(lmg_scale > rifle_scale && smg_scale < rifle_scale);
        let sniper_player = impact_chip_count_for(true, sniper_scale);
        let rifle_player = impact_chip_count_for(true, rifle_scale);
        let smg_player = impact_chip_count_for(true, smg_scale);
        assert_eq!(rifle_player, player_base);
        assert!(sniper_player > rifle_player && rifle_player > smg_player);
        assert_eq!(impact_chip_count_for(true, empty_scale), player_base);
        assert_eq!(impact_chip_count_for(true, unknown_scale), player_base);
        let rifle_world = impact_chip_count_for(false, rifle_scale);
        let smg_world = impact_chip_count_for(false, smg_scale);
        assert_eq!(rifle_world, world_base);
        assert!(impact_chip_count_for(false, sniper_scale) > rifle_world);
        assert!(rifle_world > smg_world);
        assert_eq!(impact_chip_count_for(false, empty_scale), world_base);
        assert_eq!(impact_chip_count_for(false, unknown_scale), world_base);
        for id in ids {
            let s = impact_burst_scale(id);
            for on_player in [true, false] {
                let n = impact_chip_count_for(on_player, s);
                assert!(
                    (1..=18).contains(&n),
                    "{id} on_player={on_player} scale={s} gave bad count {n}"
                );
            }
        }
    }

    #[test]
    fn impact_dust_scale_dampens_weapon_scale_and_guards() {
        let damp = IMPACT_DUST_SCALE_DAMP;
        assert!(damp.is_finite() && damp > 0.0 && damp < 1.0);
        assert!((damp - 0.5).abs() < 1e-6);
        // Scale 1.0 (rifle/unknown/empty) stays exactly 1.0.
        assert_eq!(impact_dust_scale(1.0), 1.0);
        // Damped per-weapon deviations.
        assert!((impact_dust_scale(1.4) - 1.2).abs() < 1e-6);
        assert!((impact_dust_scale(1.3) - 1.15).abs() < 1e-6);
        assert!((impact_dust_scale(1.15) - 1.075).abs() < 1e-6);
        assert!((impact_dust_scale(0.8) - 0.9).abs() < 1e-6);
        assert!((impact_dust_scale(0.5) - 0.75).abs() < 1e-6);
        assert!((impact_dust_scale(1.5) - 1.25).abs() < 1e-6);
        // Non-finite scales fall back to 1.0 exactly.
        assert_eq!(impact_dust_scale(f32::NAN), 1.0);
        assert_eq!(impact_dust_scale(f32::INFINITY), 1.0);
        assert_eq!(impact_dust_scale(f32::NEG_INFINITY), 1.0);
        // Finite out-of-range scales clamp to [0.5, 1.5] -> [0.75, 1.25].
        assert!((impact_dust_scale(0.0) - 0.75).abs() < 1e-6);
        assert!((impact_dust_scale(-3.0) - 0.75).abs() < 1e-6);
        assert!((impact_dust_scale(9.0) - 1.25).abs() < 1e-6);
        // 100-sample sweep over [0.5, 1.5]: finite, bounded, non-decreasing,
        // deterministic.
        let mut prev = 0.0f32;
        for i in 0..100 {
            let scale = 0.5 + (i as f32 / 99.0);
            assert!((0.5..=1.5).contains(&scale));
            let s = impact_dust_scale(scale);
            assert!(s.is_finite(), "scale {scale} gave non-finite dust {s}");
            assert!(
                (0.75 - 1e-6..=1.25 + 1e-6).contains(&s),
                "scale {scale} gave out-of-range dust {s}"
            );
            assert!(s >= prev, "non-monotonic at scale {scale}: {s} < {prev}");
            assert_eq!(s, impact_dust_scale(scale), "deterministic");
            prev = s;
        }
        // Per-weapon: rifle/empty/unknown stay 1.0, sniper bigger, smg
        // smaller, all finite and within [0.75, 1.25].
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        for id in ids {
            let chip = impact_burst_scale(id);
            let dust = impact_dust_scale(chip);
            assert!(
                dust.is_finite() && (0.75..=1.25).contains(&dust),
                "{id} scale {chip} gave bad dust scale {dust}"
            );
            match id {
                "rifle" | "" | "unknown" => assert!((dust - 1.0).abs() < 1e-6, "{id} gave {dust}"),
                "sniper" => assert!(dust > 1.0 && (dust - 1.2).abs() < 1e-6),
                "smg" => assert!(dust < 1.0 && (dust - 0.9).abs() < 1e-6),
                _ => {}
            }
        }
    }

    #[test]
    fn impact_dust_speed_scales_with_damped_scale_and_guards() {
        let base = IMPACT_DUST_BASE_SPEED;
        assert!(base.is_finite() && base > 0.0);
        assert!((base - 0.8).abs() < 1e-6);
        // Scale 1.0 (rifle/unknown/empty) stays at the 0.8 base speed.
        assert!((impact_dust_speed(1.0) - 0.8).abs() < 1e-6);
        // Damped per-weapon speeds.
        assert!((impact_dust_speed(1.4) - 0.96).abs() < 1e-6);
        assert!((impact_dust_speed(1.3) - 0.92).abs() < 1e-6);
        assert!((impact_dust_speed(1.15) - 0.86).abs() < 1e-6);
        assert!((impact_dust_speed(0.8) - 0.72).abs() < 1e-6);
        assert!((impact_dust_speed(0.5) - 0.6).abs() < 1e-6);
        assert!((impact_dust_speed(1.5) - 1.0).abs() < 1e-6);
        // Non-finite scales fall back to 1.0 -> 0.8.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let speed = impact_dust_speed(bad);
            assert!(
                speed.is_finite() && (speed - 0.8).abs() < 1e-6,
                "scale {bad} gave bad dust speed {speed}"
            );
        }
        // Finite out-of-range scales clamp to [0.5, 1.5] -> [0.6, 1.0].
        assert!((impact_dust_speed(0.0) - 0.6).abs() < 1e-6);
        assert!((impact_dust_speed(-3.0) - 0.6).abs() < 1e-6);
        assert!((impact_dust_speed(9.0) - 1.0).abs() < 1e-6);
        // 100-sample sweep over [0.5, 1.5]: finite, bounded
        // [0.6, 1.0], non-decreasing, deterministic.
        let mut prev = 0.0f32;
        for i in 0..100 {
            let scale = 0.5 + (i as f32 / 99.0);
            assert!((0.5..=1.5).contains(&scale));
            let speed = impact_dust_speed(scale);
            assert!(
                speed.is_finite(),
                "scale {scale} gave non-finite dust speed {speed}"
            );
            assert!(
                (0.6 - 1e-6..=1.0 + 1e-6).contains(&speed),
                "scale {scale} gave out-of-range dust speed {speed}"
            );
            assert!(
                speed >= prev,
                "non-monotonic at scale {scale}: {speed} < {prev}"
            );
            assert_eq!(speed, impact_dust_speed(scale), "deterministic");
            prev = speed;
        }
        // Per-weapon: speed is base * damped dust size scale; rifle/empty/
        // unknown stay at 0.8, sniper > rifle > smg.
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        for id in ids {
            let chip = impact_burst_scale(id);
            let size = impact_dust_scale(chip);
            let speed = impact_dust_speed(chip);
            assert!(
                (speed - 0.8 * size).abs() < 1e-6,
                "{id} chip {chip} gave dust speed {speed} vs 0.8 * {size}"
            );
            match id {
                "rifle" | "" | "unknown" => {
                    assert!((speed - 0.8).abs() < 1e-6, "{id} gave {speed}")
                }
                _ => {}
            }
        }
        let sniper = impact_dust_speed(impact_burst_scale("sniper"));
        let rifle = impact_dust_speed(impact_burst_scale("rifle"));
        let smg = impact_dust_speed(impact_burst_scale("smg"));
        assert!(
            sniper > rifle && rifle > smg,
            "expected sniper > rifle > smg"
        );
    }

    #[test]
    fn impact_dust_speed_tracks_dust_size_scale() {
        let base = IMPACT_DUST_BASE_SPEED;
        for s in [0.5_f32, 0.8, 1.0, 1.15, 1.3, 1.4, 1.5] {
            let speed = impact_dust_speed(s);
            let size = impact_dust_scale(s);
            assert!(
                (speed - 0.8 * size).abs() < 1e-6,
                "scale {s}: speed {speed} != 0.8 * size {size}"
            );
            assert!(
                (speed / base - size).abs() < 1e-6,
                "scale {s}: speed/base {} != size {size}",
                speed / base
            );
            assert_eq!(speed, impact_dust_speed(s), "deterministic");
        }
    }

    #[test]
    fn impact_dust_scale_deviation_is_half_the_chip_scale() {
        for id in ["sniper", "shotgun", "lmg", "smg"] {
            let chip = impact_burst_scale(id);
            let dust = impact_dust_scale(chip);
            if chip > 1.0 {
                assert!(
                    dust > 1.0 && dust < chip,
                    "{id}: expected 1.0 < dust {dust} < chip {chip}"
                );
            } else {
                assert!(
                    chip < 1.0 && dust > chip && dust < 1.0,
                    "{id}: expected chip {chip} < dust {dust} < 1.0"
                );
            }
            assert!(
                ((dust - 1.0) - (chip - 1.0) * 0.5).abs() < 1e-6,
                "{id}: dust {dust} deviation is not half of chip {chip}"
            );
        }
    }

    #[test]
    fn hit_pop_weapon_scale_per_weapon_and_catalog() {
        assert_eq!(hit_pop_weapon_scale("rifle"), 1.0);
        assert_eq!(hit_pop_weapon_scale(""), 1.0);
        assert_eq!(hit_pop_weapon_scale("plasma-launcher"), 1.0);
        assert!((hit_pop_weapon_scale("sniper") - 1.35).abs() < 1e-6);
        assert!((hit_pop_weapon_scale("shotgun") - 1.25).abs() < 1e-6);
        assert!((hit_pop_weapon_scale("lmg") - 1.15).abs() < 1e-6);
        assert!((hit_pop_weapon_scale("smg") - 0.85).abs() < 1e-6);
        assert!(
            hit_pop_weapon_scale("smg") < hit_pop_weapon_scale("rifle")
                && hit_pop_weapon_scale("rifle") < hit_pop_weapon_scale("lmg")
                && hit_pop_weapon_scale("lmg") < hit_pop_weapon_scale("shotgun")
                && hit_pop_weapon_scale("shotgun") < hit_pop_weapon_scale("sniper"),
            "expected smg < rifle < lmg < shotgun < sniper"
        );
        for w in crate::game::weapon_catalog() {
            let s = hit_pop_weapon_scale(&w.id);
            assert!(
                s.is_finite() && (0.5..=1.5).contains(&s) && s > 0.0,
                "weapon {} mapped to bad hit pop scale {s}",
                w.id
            );
            assert_eq!(
                s,
                hit_pop_weapon_scale(&w.id),
                "non-deterministic hit pop scale for {}",
                w.id
            );
        }
        assert_eq!(
            hit_pop_weapon_scale("sniper"),
            hit_pop_weapon_scale("sniper"),
            "deterministic"
        );
    }

    #[test]
    fn hit_pop_for_records_weapon_scale() {
        let mut q = VfxQueue::default();
        let pos = Vec3::new(1.0, 2.0, 3.0);
        q.last_impact = Some(pos);
        q.hit_pop_for(true, "sniper");
        assert_eq!(q.events.len(), 1);
        match q.events[0] {
            VfxEvent::HitPop {
                pos: p,
                killed,
                size_scale,
                life_scale,
                spin_scale,
            } => {
                assert_eq!(p, pos);
                assert!(killed);
                assert!((size_scale - 1.35).abs() < 1e-6);
                assert!(size_scale.is_finite());
                assert!((life_scale - 1.25).abs() < 1e-6);
                assert!(life_scale.is_finite());
                assert!((spin_scale - 0.75).abs() < 1e-6);
                assert!(spin_scale.is_finite());
            }
            other => panic!("expected HitPop, got {other:?}"),
        }
        // Legacy API keeps the neutral 1.0 scales and still reads last_impact.
        q.hit_pop(false);
        assert_eq!(q.events.len(), 2);
        match q.events[1] {
            VfxEvent::HitPop {
                pos: p,
                killed,
                size_scale,
                life_scale,
                spin_scale,
            } => {
                assert_eq!(p, pos);
                assert!(!killed);
                assert_eq!(size_scale, 1.0);
                assert_eq!(life_scale, 1.0);
                assert_eq!(spin_scale, 1.0);
            }
            other => panic!("expected HitPop, got {other:?}"),
        }
        // Fresh queue with no recorded impact falls back to the origin.
        let mut fresh = VfxQueue::default();
        assert_eq!(fresh.last_impact, None);
        fresh.hit_pop_for(false, "smg");
        assert_eq!(fresh.events.len(), 1);
        match fresh.events[0] {
            VfxEvent::HitPop {
                pos: p,
                killed,
                size_scale,
                life_scale,
                spin_scale,
            } => {
                assert_eq!(p, Vec3::ZERO);
                assert!(!killed);
                assert!((size_scale - 0.85).abs() < 1e-6);
                assert!(size_scale.is_finite());
                assert!((life_scale - 0.85).abs() < 1e-6);
                assert!(life_scale.is_finite());
                assert!((spin_scale - 1.25).abs() < 1e-6);
                assert!(spin_scale.is_finite());
            }
            other => panic!("expected HitPop, got {other:?}"),
        }
        // Unknown ids fall back to the rifle baseline.
        fresh.last_impact = Some(Vec3::new(0.5, 1.5, -2.0));
        fresh.hit_pop_for(false, "unknown-blaster");
        assert_eq!(fresh.events.len(), 2);
        match fresh.events[1] {
            VfxEvent::HitPop {
                pos: p,
                killed,
                size_scale,
                life_scale,
                spin_scale,
            } => {
                assert_eq!(p, Vec3::new(0.5, 1.5, -2.0));
                assert!(!killed);
                assert_eq!(size_scale, 1.0);
                assert_eq!(life_scale, 1.0);
                assert_eq!(spin_scale, 1.0);
            }
            other => panic!("expected HitPop, got {other:?}"),
        }
        // Deterministic: identical queues produce identical events.
        let mut a = VfxQueue::default();
        let mut b = VfxQueue::default();
        a.last_impact = Some(pos);
        b.last_impact = Some(pos);
        a.hit_pop_for(true, "lmg");
        b.hit_pop_for(true, "lmg");
        assert_eq!(a.events.len(), b.events.len());
        match (&a.events[0], &b.events[0]) {
            (
                VfxEvent::HitPop {
                    pos: pa,
                    killed: ka,
                    size_scale: sa,
                    life_scale: la,
                    spin_scale: spa,
                },
                VfxEvent::HitPop {
                    pos: pb,
                    killed: kb,
                    size_scale: sb,
                    life_scale: lb,
                    spin_scale: spb,
                },
            ) => {
                assert_eq!(pa, pb);
                assert_eq!(ka, kb);
                assert_eq!(sa, sb);
                assert_eq!(la, lb);
                assert_eq!(spa, spb);
                assert!((*sa - 1.15).abs() < 1e-6 && sa.is_finite());
                assert!((*la - 1.15).abs() < 1e-6 && la.is_finite());
                assert!((*spa - 0.85).abs() < 1e-6 && spa.is_finite());
            }
            other => panic!("expected two HitPop events, got {other:?}"),
        }
    }

    #[test]
    fn hit_pop_spin_weapon_scale_biases_light_and_heavy() {
        let sniper = hit_pop_spin_weapon_scale("sniper");
        let lmg = hit_pop_spin_weapon_scale("lmg");
        let shotgun = hit_pop_spin_weapon_scale("shotgun");
        let smg = hit_pop_spin_weapon_scale("smg");
        let rifle = hit_pop_spin_weapon_scale("rifle");
        let empty = hit_pop_spin_weapon_scale("");
        let unknown = hit_pop_spin_weapon_scale("railgun");
        assert!((sniper - 0.75).abs() < 1e-6);
        assert!((lmg - 0.85).abs() < 1e-6);
        assert!((shotgun - 0.9).abs() < 1e-6);
        assert!((smg - 1.25).abs() < 1e-6);
        assert_eq!(rifle, 1.0);
        assert_eq!(empty, 1.0);
        assert_eq!(unknown, 1.0);
        for (id, s) in [
            ("sniper", sniper),
            ("lmg", lmg),
            ("shotgun", shotgun),
            ("smg", smg),
            ("rifle", rifle),
            ("", empty),
            ("railgun", unknown),
        ] {
            assert!(
                s.is_finite() && s > 0.0 && (0.7..=1.3).contains(&s),
                "weapon {id} mapped to bad hit pop spin scale {s}"
            );
        }
        assert!(
            smg > rifle && rifle > shotgun && shotgun > lmg && lmg > sniper,
            "expected smg > rifle > shotgun > lmg > sniper"
        );
        assert_eq!(sniper, hit_pop_spin_weapon_scale("sniper"), "deterministic");
    }

    #[test]
    fn hit_pop_spin_rates_for_scales_base_rates() {
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle"] {
            let scale = hit_pop_spin_weapon_scale(id);
            for killed in [false, true] {
                let (base_yaw, base_pitch) = hit_pop_spin_rates(killed);
                let (yaw, pitch) = hit_pop_spin_rates_for(killed, id);
                assert!((yaw - base_yaw * scale).abs() < 1e-6);
                assert!((pitch - base_pitch * scale).abs() < 1e-6);
                assert!(yaw.is_finite() && yaw > 0.0);
                assert!(pitch.is_finite() && pitch > 0.0);
            }
            let (hit_yaw, hit_pitch) = hit_pop_spin_rates_for(false, id);
            let (kill_yaw, kill_pitch) = hit_pop_spin_rates_for(true, id);
            assert!(
                kill_yaw > hit_yaw && kill_pitch > hit_pitch,
                "kill pop should spin faster than hit pop for {id}"
            );
        }
        for killed in [false, true] {
            let (base_yaw, base_pitch) = hit_pop_spin_rates(killed);
            let (rifle_yaw, rifle_pitch) = hit_pop_spin_rates_for(killed, "rifle");
            assert!((rifle_yaw - base_yaw).abs() < 1e-6);
            assert!((rifle_pitch - base_pitch).abs() < 1e-6);
        }
        let (sniper_kill_yaw, sniper_kill_pitch) = hit_pop_spin_rates_for(true, "sniper");
        assert!((sniper_kill_yaw - 1.65).abs() < 1e-5);
        assert!((sniper_kill_pitch - 2.55).abs() < 1e-5);
        let (smg_hit_yaw, smg_hit_pitch) = hit_pop_spin_rates_for(false, "smg");
        assert!((smg_hit_yaw - 1.5).abs() < 1e-5);
        assert!((smg_hit_pitch - 2.5).abs() < 1e-5);
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"] {
            let raw = hit_pop_spin_weapon_scale(id);
            assert!((sanitize_impact_scale(raw) - raw).abs() < 1e-6);
        }
    }

    #[test]
    fn hit_pop_life_weapon_scale_scales_heavy_and_smg() {
        let sniper = hit_pop_life_weapon_scale("sniper");
        let lmg = hit_pop_life_weapon_scale("lmg");
        let shotgun = hit_pop_life_weapon_scale("shotgun");
        let smg = hit_pop_life_weapon_scale("smg");
        let rifle = hit_pop_life_weapon_scale("rifle");
        let empty = hit_pop_life_weapon_scale("");
        let unknown = hit_pop_life_weapon_scale("railgun");
        assert!((sniper - 1.25).abs() < 1e-6);
        assert!((lmg - 1.15).abs() < 1e-6);
        assert!((shotgun - 1.1).abs() < 1e-6);
        assert!((smg - 0.85).abs() < 1e-6);
        assert_eq!(rifle, 1.0);
        assert_eq!(empty, 1.0);
        assert_eq!(unknown, 1.0);
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"] {
            let s = hit_pop_life_weapon_scale(id);
            assert!(
                s.is_finite() && s > 0.0 && (0.8..=1.3).contains(&s),
                "weapon {id} mapped to bad hit pop life scale {s}"
            );
        }
        assert!(
            smg < rifle && rifle < shotgun && shotgun < lmg && lmg < sniper,
            "expected smg < rifle < shotgun < lmg < sniper"
        );
        assert_eq!(sniper, hit_pop_life_weapon_scale("sniper"), "deterministic");
    }

    #[test]
    fn hit_pop_life_for_scales_base_life_by_weapon() {
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle"] {
            for killed in [false, true] {
                let total = hit_pop_life_for(killed, id);
                let expected = hit_pop_life(killed) * hit_pop_life_weapon_scale(id);
                assert!(
                    (total - expected).abs() < 1e-6,
                    "killed={killed} id={id} total={total} expected={expected}"
                );
                assert!(total.is_finite() && total > 0.0);
            }
            assert!(
                hit_pop_life_for(true, id) > hit_pop_life_for(false, id),
                "kill pop should outlast hit pop for {id}"
            );
        }
        let sniper_kill = hit_pop_life_for(true, "sniper");
        let smg_hit = hit_pop_life_for(false, "smg");
        assert!((sniper_kill - 0.30).abs() < 1e-5);
        assert!((smg_hit - 0.136).abs() < 1e-5);
        for killed in [false, true] {
            let rifle = hit_pop_life_for(killed, "rifle");
            let base = hit_pop_life(killed);
            assert!((rifle - base).abs() < 1e-6);
        }
    }

    #[test]
    fn sanitize_hit_pop_life_scale_guards() {
        assert_eq!(sanitize_hit_pop_life_scale(f32::NAN), 1.0);
        assert_eq!(sanitize_hit_pop_life_scale(f32::INFINITY), 1.0);
        assert_eq!(sanitize_hit_pop_life_scale(f32::NEG_INFINITY), 1.0);
        let low = sanitize_hit_pop_life_scale(0.1);
        let high = sanitize_hit_pop_life_scale(3.0);
        let sniper = sanitize_hit_pop_life_scale(1.25);
        let smg = sanitize_hit_pop_life_scale(0.85);
        let low_edge = sanitize_hit_pop_life_scale(0.5);
        let high_edge = sanitize_hit_pop_life_scale(1.5);
        assert_eq!(low, 0.5);
        assert_eq!(high, 1.5);
        assert_eq!(sniper, 1.25);
        assert_eq!(smg, 0.85);
        assert_eq!(low_edge, 0.5);
        assert_eq!(high_edge, 1.5);
        for bad in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -100.0,
            0.0,
            0.1,
            3.0,
            1e9,
            0.5,
            0.85,
            1.25,
            1.5,
        ] {
            let s = sanitize_hit_pop_life_scale(bad);
            assert!(
                s.is_finite() && (0.5..=1.5).contains(&s),
                "bad {bad} gave {s}"
            );
        }
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"] {
            let raw = hit_pop_life_weapon_scale(id);
            assert!((sanitize_hit_pop_life_scale(raw) - raw).abs() < 1e-6);
        }
    }

    #[test]
    fn hit_pop_scaled_curve_stays_finite_and_bounded_for_bad_scales() {
        for killed in [false, true] {
            for t in [0.0, 0.25, 0.5, 0.75, 1.0, -0.5, 2.0, f32::NAN] {
                let base = hit_pop_scale(killed, t);
                for bad in [
                    f32::NAN,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    -100.0,
                    0.0,
                    1e9,
                    hit_pop_weapon_scale("sniper"),
                ] {
                    let s = base * sanitize_impact_scale(bad);
                    assert!(
                        s.is_finite() && s >= 0.0 && s <= hit_pop_base_scale(killed) * 1.4 * 1.5,
                        "killed={killed} t={t} bad={bad} gave {s}"
                    );
                }
            }
            for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "unknown"] {
                let raw = hit_pop_weapon_scale(id);
                assert_eq!(sanitize_impact_scale(raw), raw);
                let s = hit_pop_scale(killed, 0.5) * sanitize_impact_scale(raw);
                assert!(s.is_finite() && s > 0.0);
            }
        }
    }
}
