# Decisions & assumptions (plan.md v4)

## Pinned versions (verified 2026-12-10 via crates.io / docs.rs)
- Bevy **0.20.1** (latest 0.20 patch; plan targets 0.20). Rust 1.97.1 MSRV, we use 1.100.
- `bevy_seedling` **0.9.0** — its compatibility table lists Bevy 0.20 → 0.9.
  Features enabled: `hrtf`, `effects`. Bevy's own `audio` feature stays OFF.
- `glam` **0.33** (same major Bevy 0.20 uses, so `glam::Vec3` == Bevy's).
- `serde` 1, `ron` 0.12, `postcard` 1 (alloc). `rusqlite` latest stable *at
  implementation time* — economy subagent must verify before pinning.
- Networking: **thin custom UDP layer** (std sockets + postcard packets),
  NOT lightyear/bevy_renet. Why: plan allows it when a crate fights custom
  prediction; our design (input batches every 2 ticks, manual ack/replay,
  100 ms interp buffer, lag-comp rewind) is hand-rolled anyway. Lightyear
  0.31 does support Bevy 0.20 (verified) and remains the fallback if the
  custom layer proves insufficient. ASSUMPTION: single unreliable UDP
  socket + reliable-event resend queue is enough for 20 players, <1200 B.
  Decode stays deliberately lax at the boundary (tag check plus
  postcard, trailing bytes ignored per PR #250; oversized client
  packets decode per PR #261): size discipline lives in encode's
  debug assert, server snapshot construction (worst case 687 B at
  max players, PR #233), and validate_client_msg field caps, not
  in a decode length check.

## Gameplay defaults (plan bracketed items)
- **ASSUMPTION: first-person** (plan says "[or third-person]"). Change:
  client camera only; sim is view-agnostic.
- **ASSUMPTION: token name "VOX TOKEN"** ([TOKEN NAME] in plan). One place:
  `Config::token_display_name` + `data/config.ron`.
- **ASSUMPTION: SQLite via rusqlite bundled**, behind a `Store` trait in
  server crate. Verify crate version resolves with rustc 1.100 before use.

## Deviations / honest limits (skeleton state)
- `movement::step` takes `cfg: &Config` in addition to the plan signature —
  tunables must live somewhere; passing Config keeps step pure.
- Voxel rendering v1 (client render subagent): greedy meshing + baked AO
  into vertex colours on ONE shared `StandardMaterial`, not a custom
  packed-vertex shader. Plan asks ≤8 B/vertex unpacked in shader; vertex
  colour path is the safer compile-first step. Revisit if profiling demands.
- FSR1 EASU spatial upscale: implemented gated (`fsr1.rs`, AMD MIT port;
  measured slower than SMAA on dev 780M, Low default stays SMAA).
  FSR2 temporal + CMAA2 ports: sized in FSR_SPIKE.md, not implemented.
  Frame generation: NO-GO (FRAME_GEN_FEASIBILITY.md).
- Downloaded assets (plan ASSETS: download, never create): 395 files
  with manifest+hashes (Kenney CC0 packs; Tabasco gunshots CC-BY 3.0 per
  in-zip license over the page's CC0 tag; round-3 CC0/CC-BY ambience,
  whiz-by, footstep, viewmodel and archetype candidates). Remaining gaps
  (skin archetypes, weapon viewmodel, small-room/large-hall ambience) stay
  `PLACEHOLDER_*` in `assets/MISSING.md`; whiz-by and outdoor
  ambience/menu loops are mapped and emitted, and dedicated grapple
  recordings are still RPG-Audio candidates. No fabricated URLs anywhere.
- Performance targets (60 FPS @720p Low on UHD 620 class) are **targets to
  measure**, not claims. Each PR reports frame time before/after where it
  can measure; the 400×400 m map test needs real target hardware.

## Map pipeline decisions (2026-12-11)

- **Active-map selection precedence**: `BR_MAP_FILE=<path.brmp>` >
  `BR_MAP=large400` > `BR_MAP=procedural` > fixed test map, all behind
  the single `shared::build_active_map()` seam so server/client/prediction
  cannot drift onto different grids. A bad `BR_MAP_FILE` panics loudly
  at startup (fail-loud beats silent per-consumer fallback).
- **Spawns have one shared source**: the `shared::voxel` spawn seam
  (`spawn_points_on_grid` / `active_spawn_points`, PR #66) is consumed
  by server, client and tools alike — fixed spawn #0 `(32, 1, 32)`
  preserved verbatim, procedural uses the mapgen points, large400 the
  snapped centre spiral, and BRMP-file mode the file's embedded
  spawns (PR #94). No consumer rebuilds the active grid to re-derive
  spawns.
- **BRMP v1**: canonical encoding (magic + u16 version, maximal RLE,
  LSB-packed no-grapple, cm-quantized points; byte layout in
  `map_format.rs` module docs). `encode_map` is infallible, `save_map`/
  `validate` gate invariants — including finite spawn/loot points
  (in-memory NaN/inf rejected; decoded file points are quantized ints).
  Exact byte layout is pinned by golden tests (#221), so format
  changes break tests before they break saved maps.
- **Exposedness semantics**: `VoxelGrid::is_exposed` /
  `exposed_face_count` treat out-of-grid neighbours as empty
  (`get()==0` on every side), deliberately unlike `WorldQuery::is_solid`'s
  implicit solid floor at `y < 0` — geometry vs. physics. Malformed
  storage (length != dims product) counts 0 faces, never panics.
- **Validation is warn-only at startup by default, with opt-in strict
  gating (server and client)**: `Sim::build` logs `mapcheck` issues
  for the active map + `cfg.max_players` snapped spawns, and client
  install logs the same check over the full snapped spawn set, both via the shared
  `summarize_map_issues` helper — but by default neither aborts,
  because the fixed dev map intentionally fails `BorderOpen`
  (jumpable lip; zone containment). Shipped maps opt into fail-fast
  boot with `BR_MAP_STRICT` truthy (`1`/`true`/`yes`/`on`,
  case-insensitive; everything else incl. unset/empty is false — pure
  helpers in `tools::mapcheck`): both log fns (the single env-read
  seam; `validate_startup_map` stays non-panicking) log every issue,
  then panic `[server]/[client] strict map validation failed:
  {summary}` on any error-severity issue (warnings alone never
  fail). CI hard gating remains `mapcheck` exit codes / `--json` /
  `--active`.
- **Grapple coverage is a straight-line count**: exposed grappleable
  solids within the 25 m grapple range per spawn (default min 100)
  that a DDA raycast from eye height (feet + 1.62 m) reaches first;
  grapple arcs/pull dynamics are not modelled.
- **Tool JSON is hand-rolled**: `mapcheck`, `mapbench`, `vox`,
  `credits` and `replay` `--json` modes emit fixed-shape objects with
  small local escapers (one per module by design); no serde_json
  dependency added. Exit codes unchanged; usage/IO errors stay text
  on stderr.
- **Clippy is zero workspace-wide**: `cargo clippy -p client` reports
  no warnings (PRs #147/#150/#165: mechanical fixes, type aliases for
  complex Bevy signatures, manual loops where `array_chunks` is
  unavailable in this toolchain); shared/tools/server were cleared
  earlier (PRs #73–#75, #135). The test-inclusive `--all-targets`
  pass is likewise clean on shared (#173; re-cleared #247 after a
  test-only regression), tools (#172) and server (#174); the client
  `--all-targets` pass is clean everywhere
  (#203 outside chunk_stream, #244 within it). Formatting is
  likewise canonical: `cargo fmt --all
  -- --check` exits clean workspace-wide (PR #215). New warnings
  in these crates should be fixed in the introducing PR, not
  suppressed wholesale.
- **Allocation caps on untrusted dims**: `VoxelGrid::empty` caps at
  `MAX_GRID_CELLS` (256M cells; above → empty storage, and the
  length-safe accessors read empty), BRMP decode rejects dims above
  the same cap before allocating, and the `.vox` importer caps at
  `MAX_VOXEL_IMPORT_CELLS` (128M, still covering large400 at 122.88M).
  Tiny crafted files cannot force multi-GB allocations or i32 product
  overflow on any decode/import path.
- **Map/dump writes are atomic**: `save_map` and the tools dump writer
  write a sibling `.tmp` file and rename over the destination (temp
  cleaned up on rename failure), so an interrupted write cannot
  truncate a previously saved map/dump. Validation runs before the
  temp file is touched in `save_map`.
- **Streaming config follows the quality preset**: `ChunkStreamConfig`
  derives from `QualitySettings::view_distance()` (150/250/400 m →
  load radii 19/32/50 chunks, unload +2 hysteresis, LOD boundaries
  [v/3, 2v/3, v]); invalid distances fall back to the Low defaults.
  Runtime preset switches are picked up by polling the settings
  resource (no change signal exists upstream). The Far band renders
  2x-decimated meshes (PR #108, plus border skirts from PR #136;
  visual only — collision always uses the full grid); Beyond is culled via the empty
  `VisibilityRange`.
- **Headless stream-sim mirrors the client formulas**: `mapbench
  --stream-sim` reimplements chunk_stream's disc/LOD/hysteresis math
  in tools (documented mirror with file citations; tools cannot import
  the client binary crate). It reports both the positional upper
  bound and, where truth is available (built grids, or the voxel_at
  scan for large400), the nonempty-aware bound the client actually
  spawns toward; the pinned disc counts (r=1→5, r=2→13) cross-check
  the mirror on both sides. Camera paths cover the straight centre
  walk (default, unchanged), a circular patrol (PR #163), and a
  corner-to-corner diagonal (PR #170); PERF.md records the large400
  headlines for each.
- **Draw-call estimates are spawn counts, not per-frame**: `mapbench`
  est. draw calls = nonempty chunks (one mesh per spawned chunk).
  large400 spawns 2,759 chunks — over the <1500 budget without
  streaming, which has since landed (PR #76/#95/#108); per-frame
  counts with streaming remain UNKNOWN until measured on target
  hardware (see `docs/PERF.md`).

## Client feature/graphics pass (2026-12-15, PRs #394-#1185)

- **Viewmodel vs. world camera stay separate**: the world camera FOV is
  `user_base_fov` (persisted `world_fov_deg`, 60..=110 deg, default 75,
  #399) plus a smoothstep sprint kick of up to +6 deg between walk and
  sprint speed, capped there so slide boosts do not widen further (#394).
  The viewmodel camera keeps its fixed 55 deg FOV so the weapon never
  distorts. Camera recoil punch (#412, per-weapon scale, 7.5/s decay)
  and the punch rotation are applied to BOTH cameras from the single
  shared `update_camera` rotation so the eye and gun stay aligned;
  landing dip (#426: `landing_dip_scale` ramps 0 at -4 m/s to 1 at
  -12 m/s on the same landing edge as the dust puff, max eye drop
  0.07 m, decay 6.5/s) offsets the shared eye downward on both cameras;
  the shared roll also adds the slide lean (#441): `LocalPlayer.slide_tilt`
  eases each fixed tick toward `slide_tilt_target` (1.0 only for
  `MoveState::Sliding`, else 0.0) via `slide_tilt_step` at
  `SLIDE_TILT_RESPONSE_PER_S = 9.0`, clamped 0..=1 with non-finite guards,
  and `slide_camera_roll` scales it by `SLIDE_ROLL_RAD = -0.06` rad
  (about -3.4 deg) next to `camera_punch_roll`; at tilt 0 the rotation is
  exactly the old one;
  look sway (#408), reload dip/roll (#397), switch raise (#405) and
  idle breathing sway (#435: `idle_sway(t, moving_amt)` sines at 1.3 and
  1.9 rad/s with amplitude 0.004 m right and 0.004 x 0.6 m up, scaled by
  `1 - bob_amt` so it is exactly zero at full movement and for
  non-finite inputs) only offset the viewmodel `base`/rotation and sum
  additively. When every timer is zero the viewmodel pose is exactly the
  historical rest pose.
- **Grapple vertical-speed FOV kick (#523)**: pure
  `pub fn fov_speed_with_grapple(hspeed: f32, vertical_speed: f32,
  attached: bool) -> f32` next to `speed_fov`: returns `hspeed` unchanged
  when not attached or if either input is non-finite; when attached and
  both finite it returns `sqrt(hspeed^2 + vertical_speed^2)`, falling back
  to `hspeed` if the squared sum overflows to non-finite. `update_camera`
  computes `fov_speed = fov_speed_with_grapple(hspeed,
  local.state.vel.y, local.state.grapple.phase ==
  GrapplePhase::Attached)` and passes it to the existing `speed_fov(base_fov,
  fov_speed, world.cfg.walk_speed, world.cfg.sprint_speed)`, so straight-up
  and diagonal grapple pulls widen the world camera while normal
  walking/sprinting/jumping stays horizontal-only; `speed_fov`, `fov_step`,
  camera rotation/eye/bob/flinch logic and the fixed viewmodel FOV are
  untouched. Tests `fov_speed_with_grapple_includes_vertical_only_when_attached`
  and `fov_speed_with_grapple_feeds_speed_fov`.
- **Dry-fire viewmodel dip (#495)**: `DRY_FIRE_KICK_DECAY_PER_S = 7.0`,
  `DRY_FIRE_DIP_M = 0.018`, `DRY_FIRE_BACK_M = 0.012`.
  `dry_fire_kick_decay(kick, dt)` linearly decays the weight at 7/s floored
  at 0 (non-finite kick -> 0.0, clamped 0..=1, non-finite or non-positive
  dt returns the clamped kick), and `dry_fire_kick_offset(kick)` returns
  `(down_m, back_m)` scaled by the clamped weight (non-finite ->
  `(0.0, 0.0)`), so a full kick settles in ~143 ms and 0.0 is exactly
  `(0.0, 0.0)`. `LocalPlayer.dry_fire_kick: f32` (init 0.0) is set to 1.0
  in `fixed_tick`'s dry-fire block next to `SfxEvent::DryFire`, decayed in
  `update_viewmodel` after the recoil/land dip, and folded into the
  viewmodel `base` as `- up * dry_down - fwd * dry_back` (no camera, FOV,
  hitmarker or rotation change). Tests `dry_fire_kick_decay_and_offset_guards`
  and `dry_fire_kick_simulation_settles`.
- **HUD reload hint (#496)**: `ammo_reload_hint(live, reloading, low_ammo,
  alive)` returns `" | R: RELOAD"` only when `live && alive && !reloading
  && low_ammo`, else `""`. In `update_hud`'s `ammo_sub` closure it is
  appended after the RELOADING / `/ mag MAG | WEAPON` subline and before
  the interact-prompt newline, called with `local.lobby_state == 2`,
  `local.reloading > 0.0`, the existing `low_ammo` rule (`mag_size > 0 &&
  ammo <= (mag_size / 4).max(1)`) and `local.state.alive`. Test
  `ammo_reload_hint_only_live_alive_low_not_reloading` covers all 16 flag
  combinations plus explicit negatives.
- **Camera hit flinch (#497)**: `HIT_FLINCH_PITCH_RAD = 0.012` rad
  (~0.69 deg), `HIT_FLINCH_ROLL_RAD = 0.008` rad (~0.46 deg),
  `HIT_FLINCH_DECAY_PER_S = 6.0` (full flinch settles in ~167 ms).
  `hit_flinch_pitch(flinch)` returns `-flinch.clamp(0.0, 1.0) *
  HIT_FLINCH_PITCH_RAD` (negative = downward kick) and `hit_flinch_roll`
  returns `flinch.clamp(0.0, 1.0) * HIT_FLINCH_ROLL_RAD`, both exactly
  0.0 for non-finite input and at flinch 0.0; `hit_flinch_decay(flinch,
  dt)` mirrors `punch_decay` (non-finite flinch -> 0.0, clamped
  0.0..=1.0, non-finite or non-positive dt returns the clamped weight,
  else `(f - dt * 6.0).max(0.0)`). `LocalPlayer.hit_flinch: f32` (init
  0.0) is set to 1.0 in the local ack block only inside the
  `health_damage_drop(prev_hp, local.state.health)` branch next to
  `SfxEvent::HealthDamage` and the HUD damage flash, so shield-only
  damage does not flinch. `update_camera` decays `hit_flinch` right
  after `dt` and adds `hit_flinch_pitch(...)` to pitch and
  `hit_flinch_roll(...)` to the shared Z roll used by both the world and
  viewmodel cameras (exactly the old rotation at 0.0). Tests
  `hit_flinch_helpers_guard_and_sign` and
  `hit_flinch_simulation_60hz_settles_to_zero`.
- **Per-weapon viewmodel finishes (#401, #423)**: three shared unlit
  `StandardMaterial` handles (body, barrel, grip) recolored in place by
  `apply_weapon_finish` when the equipped weapon id changes (one string
  compare per frame, allocation only on change). `weapon_finish` keys on
  `data/weapons.ron` ids (rifle/shotgun/sniper/smg/lmg) with the rifle
  charcoal as fallback for unknown ids; no extra meshes or draw calls.
  The same palette is reused by floor-loot crates (#407). The shared
  additive tracer material is recolored in the same call via
  `tracer_tint` / `tint_tracer`: rifle keeps the historical warm-amber
  values (also the fallback), shotgun hot orange, sniper cold cyan-white,
  smg pale lime, lmg red-orange, each with at least one emissive channel
  above 1.0 so tracers still bloom on High; the startup material is
  seeded from `tracer_tint("rifle")` so default colors are unchanged.
  Muzzle flash tints (#429): `muzzle_flash_colors(weapon_id)` reuses
  `tracer_tint` for the outer quads (`outer_base`/`outer_emissive`
  equal the tint) and derives a hotter core (`core_base` = per-channel
  midpoint toward white, `core_emissive` = emissive x 1.25); the two
  shared muzzle materials are recolored in place in `update_vfx` when
  `local.weapon.id` differs from `VfxState::applied_muzzle_weapon`,
  seeded from the rifle row at setup. No new entities or materials;
  `VFX_ENTITY_CAP` stays 279. The muzzle PointLight follows the same
  palette (#437): `muzzle_light_color(weapon_id)` is `tracer_tint.base`,
  seeded for the rifle in `setup_visuals` and recolored in place in the
  `update_viewmodel` finish-change branch alongside the materials.
  Muzzle flash size (#517): `MUZZLE_FLASH_BASE_SCALE = 0.13`,
  `MUZZLE_FLASH_GROW_SCALE = 0.09`; pure `muzzle_flash_scale(weapon_id)`
  = sniper 1.45, shotgun 1.3, lmg 1.15, smg 0.75, rifle 1.0 (also the
  fallback for unknown or empty ids); pure `muzzle_flash_size(t01,
  weapon_id)` returns 0.0 for non-finite `t01`, else `(BASE + GROW *
  t01.clamp(0, 1)) * muzzle_flash_scale(weapon_id)` (finite and positive,
  bounded 0.0975..=0.319). `update_muzzle` uses `muzzle_flash_size(t,
  &local.weapon.id) * if lit { 1.0 } else { 0.0 }` for the flash quad
  scale; all other muzzle/tip/spin logic is unchanged. Tests
  `muzzle_flash_scale_per_weapon_and_catalog`,
  `muzzle_flash_size_scales_with_life_and_weapon`.
- **Fixed pools, no runtime spawn/despawn**: every client world-visual
  entity is spawned once at Startup and mutated per frame — VFX
  particles/muzzle/hit-pop/tracer pools in `vfx.rs` plus the 48-slot
  bullet-impact decal pool (#416; `VFX_ENTITY_CAP` is 192 + 4 + 3 + 48
  + 32 = 279; decals are `RayHit.point/normal`-aligned unit quads lifted
  12 mm off the surface, emitted only when a world surface was hit and
  no remote intercepted), loot crates and their glowing marker beams
  (`LOOT_VISUAL_SLOTS = 64` each, #407/#418) keyed to
  `LocalPlayer.loot_items` via `dequantize_cm` — crates hover at 0.30 m
  with a phase-shifted sine bob and spin; beams are 0.035 x 2.6 m
  additive unlit `fog_enabled: false` pillars coloured by the weapon's
  barrel finish that start 0.22 m above the hover centre and do NOT
  bob (steady beacon); the highlighted slot also scales its beam via
  `loot_highlight_beam_scale(highlighted)` (`LOOT_HIGHLIGHT_BEAM_SCALE =
  Vec3::new(1.6, 1.05, 1.6)`: 1.6x wider in X/Z, 1.05x taller in Y; #465),
  while every other beam stays at `Vec3::ONE` (1.0) and the crates
  themselves are unchanged; crate i and beam i share slot order via disjoint
  `With/Without` queries. VFX polish (#421) reuses only existing pooled
  events: `LootDespawn` emits `grapple_spark` + `dust_puff(3)` at
  `loot_vanish_pos` (dequantized anchor + 0.30 m, matching crate hover)
  and each local shot emits one `muzzle_smoke` wisp at `muzzle_smoke_pos` =
  origin + casing offset + normalized aim * 0.35 m (zero/NaN aim falls
  back to -Z). Muzzle smoke has its own `ParticleKind::MuzzleSmoke` (idx 5,
  params -1.0/1.8/2.2/0.035: rises, drag, grows, 0.7 s life) and sixth
  translucent warm material (0.86, 0.82, 0.74, alpha 0.38), separate from
  the pale terrain dust (#444): `VfxEvent::MuzzleSmoke { pos }` via
  `VfxQueue::muzzle_smoke(pos)` emits one wisp per shot, not
  density-scaled, `MUZZLE_SMOKE_LIFE_S = 0.7`, velocity (+-0.25, 0.55,
  +-0.25) m/s, start size 1.4x base; the fire site calls
  `vfx_q.muzzle_smoke(muzzle_smoke_pos(...))` and `VFX_ENTITY_CAP`
  stays 279. Nameplates (`NAMEPLATE_SLOTS = 8`, #409) and the single
  Tab scoreboard panel (#413) live in `hud.rs`, plus one zone wall
  entity (#406). Ambient dust motes (#431, `ambient_fx.rs`) are a single
  merged mesh of `MOTE_COUNT = 36` tiny additive unlit cubes (288 verts,
  1296 indices) whose POSITION/COLOR attributes are rewritten per frame
  via `try_attribute_mut` around the `WorldCamera` translation, wrapped
  per axis in +-`MOTE_BOX_HALF` (7, 4, 7) m and faded out
  smoothstep between 1 m and 7 m so a mote is transparent before its
  axis wraps; hidden unless `lobby_state == 2` and a camera exists; no
  shadows, `NoFrustumCulling`, `fog_enabled: false`, one draw call.
  Twinkle (#487): `MOTE_TWINKLE_RATE = 1.7` rad/s, `MOTE_TWINKLE_MIN =
  0.65`; `mote_twinkle(index, t)` = `MOTE_TWINKLE_MIN + (1 -
  MOTE_TWINKLE_MIN) * (0.5 + 0.5 * sin(t * RATE + phase))` with `phase =
  hash_unit(index, 0x54_00) * TAU`, and non-finite `t` returns 1.0;
  `update_motes` multiplies the fade alpha by `mote_twinkle(index, t)`
  (`build_motes_mesh` is unchanged). Tests
  `mote_twinkle_is_bounded_periodic_and_safe` and
  `mote_twinkle_differs_across_indices`.
- **Strafe camera bank (#486)**: `STRAFE_ROLL_RAD = 0.02` rad (~1.15 deg),
  `STRAFE_REF_SPEED_MPS = 5.0`, `STRAFE_LEAN_RESPONSE_PER_S = 9.0`;
  `strafe_lateral_speed(vel, yaw)` = `vel.x * yaw.cos() - vel.z *
  yaw.sin()` (positive = moving right relative to the view; non-finite
  velocity or yaw -> 0.0); `strafe_lean_target(lateral_speed)` =
  `(lateral / 5.0).clamp(-1.0, 1.0) * 0.02` (non-finite -> 0.0);
  `strafe_lean_step(current, target, dt)` mirrors `slide_tilt_step`
  (factor `(dt * 9.0).clamp(0.0, 1.0)`, clamped to -0.02..=0.02, bad
  `current` snaps to the clamped `target`, bad `target`/`dt` or
  `dt <= 0` leaves `current` clamped and unchanged). `LocalPlayer`
  gained `strafe_lean: f32` (initialized 0.0); `update_camera` computes
  lateral speed from `local.state.vel` and `cam.yaw`, targets 0 when not
  alive, steps `strafe_lean`, and adds it to the shared world/viewmodel
  camera roll next to `slide_camera_roll` (exact old rotation at rest).
  Tests `strafe_lateral_speed_uses_yaw_right_vector`,
  `strafe_lean_target_clamps_and_scales`, `strafe_lean_step_eases_and_guards`.
- **Camera walk bob (#501)**: `CAMERA_BOB_AMP_M = 0.008` (8 mm); pure
  `camera_bob_offset(bob_phase, speed, sprint_speed, alive)` returns 0.0
  when not alive, for any non-finite input, or when `sprint_speed <= 0`,
  else `(bob_phase * 2.0).sin() * CAMERA_BOB_AMP_M *
  (speed.max(0.0) / sprint_speed).clamp(0.0, 1.0)` (the same
  `(bob_phase * 2.0).sin()` phase as the viewmodel bob, period PI in
  `bob_phase`). `update_camera` computes `hspeed` before the eye, evaluates
  the helper with `local.bob_phase`, `hspeed`, `world.cfg.sprint_speed` and
  `local.state.alive`, and sets the shared eye to `eye_pos() +
  visual_offset - Vec3::Y * landing_dip_offset(land_dip) + Vec3::Y * bob`;
  both world and viewmodel cameras use that eye, rotation/FOV are unchanged,
  and the offset is exactly 0.0 at rest or when dead. `LocalPlayer.bob_phase`
  doc notes the camera bob. Tests `camera_bob_offset_bounds_guards_and_phase`,
  `camera_bob_offset_scales_monotonically_with_speed`.
- **Per-weapon viewmodel kick scale (#502)**: `pub fn
  viewmodel_kick_scale(weapon_id: &str) -> f32` near `cam_punch_scale`:
  sniper 1.35, shotgun 1.25, rifle 1.0 (also the fallback for unknown or
  empty ids), lmg 0.8, smg 0.55. The shot block sets `local.recoil =
  viewmodel_kick_scale(&local.weapon.id)` instead of 1.0; the
  `LocalPlayer.recoil` field doc explains the per-weapon weight and
  `update_viewmodel` keeps the existing 5/s decay and pose constants (0.06 m
  fwd / 0.02 m up unchanged). Tests
  `viewmodel_kick_scale_heavy_guns_kick_harder_than_light`,
  `viewmodel_kick_scale_changes_decay_window`.
- **Per-weapon viewmodel recoil recovery (#746)**: `pub const
  RECOIL_DECAY_PER_S: f32 = 5.0` and pure `viewmodel_kick_recovery_scale(weapon_id:
  &str) -> f32` — sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle and
  unknown/empty ids 1.0 (heavy weapons settle a little slower, the SMG
  snaps back quicker; bounded [0.8, 1.3]). Pure `viewmodel_kick_decay(recoil,
  dt, weapon_id) -> f32` clamps `recoil` to `0.0..=1.5` (non-finite -> 0.0),
  returns the clamped weight unchanged for non-finite or non-positive `dt`,
  and otherwise decays linearly at `RECOIL_DECAY_PER_S *
  viewmodel_kick_recovery_scale(weapon_id)` per second floored at 0.0.
  `update_viewmodel` now sets `local.recoil = viewmodel_kick_decay(local.recoil,
  dt, &local.weapon.id)` (was `(local.recoil - dt * 5.0).max(0.0)`); the
  `LocalPlayer::recoil` field doc and module docs gained a viewmodel recoil
  kick paragraph, while `viewmodel_kick_scale` and the recoil pose offsets
  stay unchanged. `viewmodel_kick_scale_changes_decay_window` now decays via
  `viewmodel_kick_decay` (60 Hz settle frames: smg 6, lmg 11, rifle 13,
  shotgun 17, sniper 20); tests `viewmodel_kick_recovery_scale_per_weapon_and_catalog`
  and `viewmodel_kick_decay_scales_rate_and_guards` added. 664 tests at
  merge.
- **Per-weapon camera punch recovery (#748)**: pure `cam_punch_recovery_scale(weapon_id:
  &str) -> f32` — sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle and
  unknown/empty ids 1.0 (bounded [0.8, 1.3], finite and positive; mirrors
  `viewmodel_kick_recovery_scale`). Pure `cam_punch_decay(punch, dt,
  weapon_id) -> f32` scales positive finite `dt` by
  `cam_punch_recovery_scale(weapon_id)` and delegates to the unchanged
  `punch_decay`, preserving all its guards (non-finite `punch` -> 0.0,
  clamped `0.0..=1.0`, non-finite or non-positive `dt` returns the clamped
  punch unchanged) so decay runs at `CAM_PUNCH_DECAY_PER_S = 7.5` per second
  scaled by the weapon factor, floored at 0.0. `update_viewmodel` now sets
  `local.cam_punch = cam_punch_decay(local.cam_punch, dt, &local.weapon.id)`
  (was `punch_decay(local.cam_punch, dt)`); module docs and the
  `LocalPlayer::cam_punch` field doc describe the per-weapon recovery while
  `punch_decay`, the initial punch weight `cam_punch_scale` and the
  pitch/roll amplitudes (`CAM_PUNCH_PITCH_RAD = 0.014`,
  `CAM_PUNCH_ROLL_RAD = 0.006`) stay unchanged. Tests
  `cam_punch_recovery_scale_per_weapon_and_catalog` and
  `cam_punch_decay_scales_rate_and_guards` added. 669 tests at merge.
- **Per-weapon hitmarker font pop (#750)**: pure
  `hitmarker_font_size_for(hitmarker_timer, weapon_id) -> f32` and
  `hit_sub_font_size_for(hitmarker_timer, weapon_id) -> f32` reuse
  `crosshair_hit_pop_weapon_scale(weapon_id)` (sniper 1.25, shotgun 1.15,
  lmg 1.1, smg 0.85, rifle/unknown/empty 1.0). Non-finite or non-positive
  timers return the bases (`HITMARKER_BASE_FONT_PX` 34 px /
  `HIT_SUB_BASE_FONT_PX` 16 px) for every weapon; otherwise
  `t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)` and size =
  `base * (1.0 + AMP * scale * t)` with
  `HITMARKER_POP_SCALE_AMP = HIT_SUB_POP_SCALE_AMP = 0.35`. Peaks: sniper
  48.875 px (X) / 23.0 px (subline), SMG 44.115 px / 20.76 px; the
  `w == 1.0` path delegates to the unchanged `hitmarker_font_size` /
  `hit_sub_font_size`, so rifle/unknown/empty ids reproduce the original
  45.9 px / 21.6 px peaks exactly; bounded 34.0..=48.875 and 16.0..=23.0.
  `update_hud`'s row branches now pass `&local.weapon.id` to both wrappers;
  module docs and nearby comments updated, while the original base
  helpers, hitmarker colours, kill/hit tints and crosshair tick pop stay
  unchanged. Tests `hitmarker_font_size_for_scales_pop_amplitude_by_weapon`
  and `hit_sub_font_size_for_scales_pop_amplitude_by_weapon` added (existing
  tests unchanged). 671 tests at merge.
- **Per-weapon dry-fire kick recovery (#752)**: pure
  `dry_fire_recovery_scale(weapon_id: &str) -> f32` — sniper 0.85, shotgun
  0.9, lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0 (bounded
  [0.8, 1.3], finite and positive; mirrors `viewmodel_kick_recovery_scale`
  and `cam_punch_recovery_scale`). Pure `dry_fire_kick_decay_for(kick, dt,
  weapon_id) -> f32` scales positive finite `dt` by
  `dry_fire_recovery_scale(weapon_id)` and delegates to the unchanged
  `dry_fire_kick_decay`, preserving all its guards (non-finite `kick` ->
  0.0; clamped `0.0..=1.0`; non-finite or non-positive `dt` returns the
  clamped kick unchanged) so decay runs at `DRY_FIRE_KICK_DECAY_PER_S = 7.0`
  per second scaled by the weapon factor, floored at 0.0. `update_viewmodel`
  now sets `local.dry_fire_kick = dry_fire_kick_decay_for(local.dry_fire_kick,
  dt, &local.weapon.id)` (was `dry_fire_kick_decay(local.dry_fire_kick, dt)`);
  the `LocalPlayer::dry_fire_kick` field doc and module dry-fire paragraph
  updated, while `dry_fire_kick_decay` body/tests, `viewmodel_dry_fire_scale`
  (sniper 1.25, lmg 1.15, shotgun 1.1, smg 0.85, rifle 1.0),
  `dry_fire_kick_offset`, `viewmodel_dry_fire_offset`, `DRY_FIRE_DIP_M =
  0.018` and `DRY_FIRE_BACK_M = 0.012` stay unchanged. Tests
  `dry_fire_recovery_scale_per_weapon_and_catalog` and
  `dry_fire_kick_decay_for_scales_rate_and_guards` added (existing tests
  unchanged). 673 tests at merge.
- **Per-weapon crosshair rest gap (#754)**: pure
  `crosshair_rest_scale(weapon_id: &str) -> f32` — sniper 1.2, shotgun 1.15,
  lmg 1.1, smg 0.85, rifle and unknown/empty ids 1.0 (bounded [0.8, 1.3],
  finite and positive). Pure `crosshair_gap_for(speed, sprint_speed, recoil,
  muzzle_timer, airborne, reloading, weapon_id) -> f32` uses the same
  guarded spread terms (move, recoil, muzzle heat, airtime) and reload add
  as `crosshair_gap` but scales the resting base to
  `rest = CROSS_BASE_PX * crosshair_rest_scale(weapon_id)` (idle: sniper
  7.2 px, shotgun 6.9 px, lmg 6.6 px, rifle 6.0 px, smg 5.1 px) and clamps
  to `rest..=CROSS_CAP_PX` (26.0 px), so idle reload gaps become 15.2 px
  (sniper), 14.0 px (rifle) and 13.1 px (smg). When the rest scale is 1.0
  (rifle/unknown/empty ids) it delegates directly to `crosshair_gap`,
  preserving exact parity and keeping the base helper live at runtime.
  `update_hud` now computes `gap` via `crosshair_gap_for(..., &local.weapon.id)`
  inside the existing per-weapon hit-pop clamp
  (`.min(CROSS_CAP_PX + CROSS_HIT_POP_PX * hit_pop_scale)`); `crosshair_gap`,
  `hit_pop_scale`/`hit_pop`, tick placement/colour and the per-weapon
  hit-pop/tick pop stay unchanged. Module docs crosshair bullet and nearby
  comment updated. Tests `crosshair_rest_scale_per_weapon_and_catalog` and
  `crosshair_gap_for_scales_rest_gap_and_matches_base` added (existing tests
  unchanged). 675 tests at merge.
- **Main-menu splash rotation sway (#756)**: `menu.rs` (right after
  `SPLASH_TINT_BASE_RGB` / `SPLASH_TINT_CREST_RGB`) gains
  `pub const SPLASH_BASE_ROT_DEG: f32 = -14.0` (resting tilt) and
  `pub const SPLASH_ROT_AMP_DEG: f32 = 2.5` (sway amplitude), plus pure
  `pub fn splash_pulse_rotation_deg(t: f32) -> f32` right after
  `splash_pulse_tint`: non-finite `t` returns `SPLASH_BASE_ROT_DEG`;
  otherwise `SPLASH_BASE_ROT_DEG + SPLASH_ROT_AMP_DEG * (t *
  SPLASH_PULSE_RAD_PER_S).sin()` (same sine phase as `splash_pulse_scale`
  and `splash_pulse_tint`, so the tilt is most upright at -11.5 deg on the
  scale crest and flattest at -16.5 deg on the trough, base -14.0 deg at
  `t = 0` and `t = PI / SPLASH_PULSE_RAD_PER_S` where scale is 1.0, bounded
  -16.5..=-11.5 deg, finite, deterministic, period
  `TAU / SPLASH_PULSE_RAD_PER_S`). `pulse_splash` now also computes
  `rot_deg = splash_pulse_rotation_deg(t)` and sets `tr.rotation =
  Rot2::degrees(rot_deg)` alongside `tr.scale` and the
  write-only-if-changed `TextColor` tint; the splash spawn in
  `spawn_menu` uses `rotation: Rot2::degrees(SPLASH_BASE_ROT_DEG)` so the
  rest tilt is preserved. Module docs splash paragraph and `pulse_splash`
  doc updated; splash text, re-roll logic (`reroll_splash_on_main_open` /
  `next_splash`), scale pulse, tint breath, font, shadow and all
  buttons/screens stay unchanged. Tests
  `splash_pulse_rotation_deg_syncs_with_scale_pulse` and
  `splash_pulse_rotation_deg_constants_and_spawn_tilt` added (existing
  tests unchanged). 677 tests at merge.
- **Per-weapon muzzle-smoke spin scaling (#758)**: `vfx.rs` adds pure
  `pub fn muzzle_smoke_spin_scaled(spin: Vec3, size_scale: f32) -> Vec3`
  right after `muzzle_smoke_plume_velocity`: any non-finite spin component
  returns `Vec3::ZERO`, otherwise `spin * sanitize_impact_scale(size_scale)`
  (non-finite scale -> 1.0, finite clamped 0.5..1.5; scale 1.0 returns `spin`
  exactly, so results are always finite). `emit_muzzle_smoke` now passes the
  sampled tumble spin through `muzzle_smoke_spin_scaled(spin, size_scale)`
  before `emit_particle` so heavy guns' bigger puffs tumble a little more
  while the SMG's tighter wisp rolls less; rifle/unknown ids (1.0) keep the
  original spin exactly. Plume velocity (`muzzle_smoke_plume_velocity`),
  lifetime, initial size formula, particle params, `muzzle_smoke_scale`
  (sniper 1.35, shotgun 1.3, lmg 1.15, smg 0.8, rifle 1.0) and all other
  emitters are unchanged. Module docs (muzzle-smoke paragraph),
  `VfxEvent::MuzzleSmoke`, `VfxQueue::muzzle_smoke_for`, the match-arm
  comment and `emit_muzzle_smoke` doc updated (the old "Spin stays identical
  across weapons" wording removed). Tests
  `muzzle_smoke_spin_scaled_follows_size_scale_and_guards` and
  `muzzle_smoke_spin_scaled_biases_heavy_and_smg` added (no existing tests
  changed; 679 tests at merge).
- **Hitmarker kill-confirm pop boost (#760)**: `hud.rs` adds
  `pub const HIT_KILL_POP_BOOST: f32 = 1.25` right after
  `HIT_SUB_POP_SCALE_AMP`, plus pure
  `hitmarker_font_size_event(hitmarker_timer, weapon_id, killed) -> f32`
  and `hit_sub_font_size_event(hitmarker_timer, weapon_id, killed) -> f32`
  right after `hit_sub_font_size_for`: `killed == false` delegates exactly
  to `hitmarker_font_size_for` / `hit_sub_font_size_for` (body hits
  unchanged); `killed == true` boosts the pop amplitude by
  `HIT_KILL_POP_BOOST`, returning the bases (`HITMARKER_BASE_FONT_PX`
  34 px / `HIT_SUB_BASE_FONT_PX` 16 px) for non-finite or non-positive
  timers and otherwise `base * (1.0 + AMP * scale * 1.25 * t)` with
  `t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)` and
  `HITMARKER_POP_SCALE_AMP = HIT_SUB_POP_SCALE_AMP = 0.35`. Kill-confirm
  peaks: X rifle 48.875 px, sniper 52.59375 px, SMG 46.64375 px; subline
  rifle 23.0 px, sniper 24.75 px, SMG 21.95 px; bounded 34.0..=53.3375 px
  (X) and 16.0..=25.1 px (subline). `update_hud`'s hitmarker and hit-sub
  row branches now call the event wrappers with `&local.weapon.id` and
  `local.last_hit_killed`; hitmarker colours, crosshair tick pop, subline
  text building and the existing `hitmarker_font_size_for` /
  `hit_sub_font_size_for` / base helpers stay unchanged. Module docs
  hitmarker bullet updated; tests
  `hit_kill_pop_boost_constant_and_body_parity`,
  `hitmarker_font_size_event_boosts_kill_confirms` and
  `hit_sub_font_size_event_boosts_kill_confirms` added (existing tests
  unchanged). 682 tests at merge.
- **Per-weapon impact dust puff speed scaling (#762)**: `vfx.rs` adds
  `pub const IMPACT_DUST_BASE_SPEED: f32 = 0.8` and pure
  `pub fn impact_dust_speed(size_scale: f32) -> f32` right after
  `impact_dust_scale`: `IMPACT_DUST_BASE_SPEED * impact_dust_scale(size_scale)`
  (the dust size scale damped at `IMPACT_DUST_SCALE_DAMP = 0.5`). Scale 1.0
  (rifle/unknown/empty ids) gives exactly 0.8 m/s; non-finite input falls
  back to 0.8 via `sanitize_impact_scale`; finite values are bounded
  [0.6, 1.0] (sniper 1.4 -> 0.96, shotgun 1.3 -> 0.92, lmg 1.15 -> 0.86,
  smg 0.8 -> 0.72). The `VfxEvent::ImpactBurst` arm now passes
  `impact_dust_speed(size_scale)` as the dust puff speed (was fixed 0.8)
  while keeping `impact_dust_scale(size_scale)` as dust size and dust
  count `scaled_count(3, density)`; chips, hit pops and all other arms are
  unchanged. Module docs impact paragraph, `VfxEvent::ImpactBurst` and
  `VfxQueue::impact_burst_for` docs updated. Tests
  `impact_dust_speed_scales_with_damped_scale_and_guards` and
  `impact_dust_speed_tracks_dust_size_scale` added (no existing tests
  changed). 684 tests at merge.
- **Auto-reload server sync (#428)**: `should_auto_reload(ammo,
  reloading, alive)` = `alive && ammo == 0 && reloading <= 0.0` (NaN is
  false). At that edge `fixed_tick` starts the local timer AND sends
  `ReliableClientEvent::Reload` once per empty magazine; the server
  mirrors it (`handle_reload` accepts ammo below mag, and an empty
  trigger pull auto-starts the same reload replying HitRetract +
  `AmmoUpdate { ammo_left: 0, reloading: true }`), so the authoritative
  timer no longer waits for the next trigger pull. The stale INTEGRATOR
  note was removed; manual R still sends Reload once per press.
- **Weapon switching (#434)**: 1/2/3, Q and the mouse wheel share
  `equip_weapon_locally(local, target)`. `camera_input` reads
  `MessageReader<MouseWheel>` only while pointer-locked with no menu
  open and accumulates `wheel_notches(y, line_unit)` into
  `WeaponScroll::pending` (clamped +-8; 40 px per notch for Pixel
  units). `fixed_tick` consumes the pending count under the same guard
  as the number keys and steps ONE slot per tick via
  `cycle_weapon_index(len, cur, dir)` (wraps with `rem_euclid`, None for
  len <= 1 / dir 0), sending `SwitchWeapon { weapon_id }` like the
  slot keys (Q still sends `SwitchWeaponPrevious`).
- **Effects density layering (#404)**: `BR_VFX_DENSITY` env override
  (screenshots/benches) > user Settings "Effects density"
  (`FxDensityChoice`: Auto follows the quality preset, or 50/75/100%) >
  `QualitySettings::table().vfx_density` > 1.0, clamped 0..=1 with
  non-finite values ignored at every layer. One-casing-per-shot and the
  per-shot dust counts use base counts scaled only where documented.
- **Sky (#395, #403, #493, #555)**: the additive HDR sun disc sits at 0.94 x
  `DOME_RADIUS_M` in the plane perpendicular to `render::SUN_POSITION`
  (the same anchor the directional light uses), with linear HDR RGBA
  vertex colours fading to alpha 0 at the rim. Low clouds shade their
  vertical faces by `normal.dot(SUN_POSITION.normalize())` and a second
  high translucent wispy layer drifts at its own speed; both are merged
  unlit meshes with `fog_enabled: false`. Sun pulse (#493): the disc
  entity carries the `SunDisc` marker and is scaled uniformly every frame
  by `pulse_sun_disc` (registered in `sky::install` alongside
  `drift_clouds`) using pure `sun_pulse_scale(t)` =
  `1.0 + SUN_PULSE_AMP * sin(t * SUN_PULSE_RATE)` with
  `SUN_PULSE_AMP = 0.015` and `SUN_PULSE_RATE = 0.8`; bounded
  0.985..=1.015, non-finite `t` -> 1.0, translation and rotation
  untouched. Test `sun_pulse_scale_is_bounded_periodic_and_safe`.
  High-cloud breathing (#555): `HIGH_CLOUD_BREATH_MIN_ALPHA = 0.72` and
  `HIGH_CLOUD_BREATH_RAD_PER_S = 0.6`; pure `high_cloud_alpha(t) -> f32`
  returns 1.0 for non-finite `t`, else `MIN + (1.0 - MIN) * (0.5 + 0.5 *
  sin(t * RATE))` bounded 0.72..=1.0. Update system
  `breathe_high_clouds` writes `Color::srgba(1.0, 1.0, 1.0, alpha)` to
  the shared `CloudLayerHigh` material's `base_color` only when it
  changed (mesh vertex alpha 0.55-0.72 still multiplies it), and is
  registered in `sky::install` Update alongside `drift_clouds` and
  `pulse_sun_disc`; the low layer, dome and sun disc are untouched.
  Module docs updated; test `high_cloud_alpha_is_bounded_periodic_and_safe`.
- **Zone boundary wall (#406, #411, #491)**: one unit cylinder scaled to the
  authoritative `LocalPlayer.zone_radius` at the client mirror of the
  server's `zone_centre_for(grid)`. The two formulas must stay in
  lockstep. Hidden unless `lobby_state == 2` with a finite positive
  radius. While the local player is outside the cylinder
  (`is_outside_zone`: horizontal XZ distance strictly past the radius,
  matching `ZoneState::is_outside`), the material's base-colour alpha
  pulses between 0.65 and 1.0 at 5 rad/s on top of the baked vertex
  alpha fade. Inside-zone breath (#491): `ZONE_WALL_INSIDE_MIN_ALPHA =
  0.88`, `ZONE_WALL_INSIDE_RAD_PER_S = 0.9`; pure `wall_inside_pulse(t)`
  = `MIN + (1 - MIN) * (0.5 + 0.5 * sin(t * RATE))`, bounded 0.88..1.0
  with non-finite `t` -> 1.0; `wall_shimmer_alpha(t, outside)` returns
  that gentle breath while inside the zone and still delegates to the
  strong `wall_alpha_pulse(t, true)` while outside (non-finite `t` ->
  1.0 on both sides). `update_zone_wall` now calls
  `wall_shimmer_alpha(time.elapsed_secs(), outside)` instead of
  `wall_alpha_pulse`; `wall_alpha_pulse` and its tests are unchanged.
  Tests `wall_inside_pulse_is_bounded_periodic_and_safe` and
  `wall_shimmer_alpha_weak_inside_strong_outside`.
- **HUD additions**: 4-tick dynamic spread crosshair (#396: gap grows
  with speed, recoil, muzzle heat, airborne and reload, capped at
  26 px) plus a hit pop (#415: confirmed hits add up to 5 px extra gap
  decaying linearly over the 0.1 s `HITMARKER_S` window, under an
  extended cap of 31 px, and flash the ticks white — or red-orange on
  a kill — with reload dimming taking precedence); shield hit feedback
  (#400: shield ghost trail, bright shield bar tint and a blue vignette
  pulse that health-red outranks); projected remote nameplates (#409:
  `Camera::world_to_viewport` already returns logical pixels in
  Bevy 0.20, so no scale-factor division; 8 pooled labels, hidden with
  menus; line-of-sight gated in #468 so they no longer show through
  walls: after the on-screen `nameplate_visible` gate, `update_nameplates`
  casts a voxel DDA ray from the camera to the nameplate anchor via
  `world.grid.raycast(cam_pos, dir, dist)` — so rays only run for
  on-screen candidates — and skips the slot when
  `nameplate_line_blocked(hit_dist, target_dist)` is true; that helper is
  false for non-finite or `<= NAMEPLATE_LOS_MARGIN_M` targets and for a
  None or non-finite hit, and true when a finite hit is closer than
  `target_dist - NAMEPLATE_LOS_MARGIN_M`, the 0.05 m
  `NAMEPLATE_LOS_MARGIN_M` slack keeping the target's own head voxels
  from hiding the plate; test `nameplate_line_blocked_cases`);
  distance labels (#471): `nameplate_label(id, hp, bucket)` formats
  "#id  hp  {bucket}m" from `nameplate_distance_bucket(dist)`, the
  nearest 5 m via `((dist / 5).round() as u32) * 5` capped at 80 m
  (`NAMEPLATE_MAX_DIST_M`), with non-finite or `<= 0` distances mapping
  to 0; `NameplatePlacement` and `NameplateTextCache` carry `bucket` so
  the label string only rewrites when the rounded bucket changes (no
  per-frame `format!`); `NAMEPLATE_WIDTH_PX` widened 96 -> 120 so the
  longer label fits on one line; tests
  `nameplate_distance_bucket_rounds_to_five_and_caps` and
  `nameplate_label_formats_distance`);
  distance fade (#475): `nameplate_far_alpha(dist)` returns 1.0 at or
  inside `NAMEPLATE_FADE_NEAR_M = 40.0` m (and for non-finite distances),
  falls linearly from 1.0 down to `NAMEPLATE_FAR_MIN_ALPHA = 0.55` between
  40 m and `NAMEPLATE_MAX_DIST_M` (80 m), and stays capped at 0.55 beyond;
  `nameplate_with_alpha(color, alpha)` keeps the sRGB RGB of `color`,
  clamps finite alpha to 0..=1 and maps non-finite alpha to 1.0;
  `update_nameplates` builds the placement colour as
  `nameplate_with_alpha(nameplate_color(hp_frac), nameplate_far_alpha(dist))`
  and writes it to the slot every frame (`color.0 = p.color`); tests
  `nameplate_far_alpha_fades_from_40_to_80` and
  `nameplate_with_alpha_keeps_rgb_and_clamps_alpha`;
  live gating (#481): `nameplate_live_visible(lobby_state, local_alive)`
  is `lobby_state == 2 && local_alive`; `update_nameplates` gained
  `local: Option<Res<LocalPlayer>>` and computes
  `let live = local.as_deref().is_some_and(|l| nameplate_live_visible(l.lobby_state, l.state.alive));`
  (false when LocalPlayer is absent); the main placement projection block
  is gated on `hud_visible(!menu_open, hud_hidden) && live`, so remote
  nameplates are hidden in lobby (0), countdown (1), ended (3) and while
  the local player is dead; when the gate is false the placement array
  stays empty and all slots hide via the existing pool loop; test
  `nameplate_live_visible_only_live_and_local_alive` covers 9 combos
  including (255, true) false;
  Tab-held scoreboard (#413) built only while visible on the
  0.1 s refresh tick, rows sorted by ascending player id; colour-coded
  kill feed (#422, #462) rebuilt as `FEED_MAX = 5` pooled `FeedRow(i)` text
  nodes stacked top-right at 18 px steps (no single joined text node),
  entries carry `FeedKind` (`OwnKill` gold srgb(1.0, 0.84, 0.35),
  `Elimination` muted red srgb(0.90, 0.62, 0.58), `Pickup` cyan
  srgb(0.55, 0.85, 1.0)) and are driven from
  the ParamSet's fifth arm so the queries stay disjoint; the pooled row
  loop writes the colour every frame via `feed_row_color(kind, age)` so
  rows fade out over their last second before the 6 s TTL pops them
  (#454): `FEED_FADE_S = 1.0`, `feed_fade_alpha(age, ttl)` is opaque
  through `max(ttl - 1, 0)` then falls linearly to 0 at `ttl`
  (non-finite age/ttl or `ttl <= 0` -> 0), and `feed_row_color` keeps
  `feed_color`'s RGB and applies that fade as alpha. Brief intro fade-in
  (#516): `FEED_FADE_IN_S = 0.15`; pure `feed_fade_in_alpha(age)` returns
  0.0 for non-finite or non-positive age, else `(age / FEED_FADE_IN_S)
  .clamp(0.0, 1.0)`; `feed_row_color(kind, age)` alpha is now
  `feed_fade_alpha(age, FEED_TTL_S) * feed_fade_in_alpha(age)` with the
  kind hue RGB untouched (`feed_fade_alpha`, `feed_color`, `feed_push`,
  `FEED_TTL_S` and aging unchanged). Tests
  `feed_fade_in_alpha_ramps_linearly_and_guards` and updated
  `feed_row_color_applies_fade_and_keeps_kind_hue` (age 0.0 alpha 0,
  0.15 alpha 1, 0.075 and 5.5 alpha 0.5, 6.0 alpha 0, hue constant, kinds
  distinct).
  Local pickup feed lines (#462): on `LootPickupResult { ok: true }`
  game.rs looks the picked item up in `local.loot_items` by loot_id,
  resolves its display name via `pickup_display_name(catalog, weapon_id)`
  (catalog name, else raw id), and bumps the monotonic wrapping
  `LocalPlayer.pickup_notice`; `update_hud` compares it with
  `HudState.last_pickup_notice` (default 0, so the first frame's 0 == 0
  pushes nothing) via `pickup_feed_line(notice, last_seen, name) ->
  Option<(u32, String)>`, which returns `Some((notice, "Picked up
  {name}"))` only when the counter changed and the name is non-empty,
  and pushes one cyan row that fades like the others. Nothing new is
  pooled: the feed stays at `FEED_MAX = 5` rows and `VFX_ENTITY_CAP`
  stays 279. Own-kill weapon name (#554): pure `pub fn
  own_kill_feed_line(weapon_name: &str) -> String` next to
  `pickup_feed_line` / `kills_delta` trims the name; an empty trimmed
  name returns the historical `You > kill confirmed`, otherwise
  `You > {NAME} > kill confirmed` with the name uppercased (e.g.
  `You > RIPPER SMG > kill confirmed`, `You > RIFLE > kill confirmed`).
  `update_hud`'s `KillsDelta::Kill` arm now pushes
  `own_kill_feed_line(&local.weapon.name)` with `FeedKind::OwnKill`
  instead of the hardcoded string; module and `kills_delta` docs updated.
  Test `own_kill_feed_line_formats_weapon_and_falls_back` (Rifle, Ripper
  SMG, trimmed Sniper, lowercase smg, empty/whitespace/tab-newline
  fallbacks, determinism, single-line ASCII). The help
  overlay text mentions "hold Tab: scoreboard" (#420). Zone shrink
  banner (#427): `zone_radius_dropped(prev, cur)` (finite and
  `cur < prev - 0.5`) during live matches restarts a 2.5 s timer;
  pooled `ZoneBannerText` upper-centre shows "ZONE SHRINKING | R{n}m" in
  `srgba(1.0, 0.55, 0.22, alpha)` fading over the last 0.6 s. Equip
  toast (#430): `weapon_changed(prev, now)` ignores the first observed
  frame; a change restarts a 1.8 s timer showing "EQUIPPED  NAME"
  bottom-centre in `srgba(1.0, 0.90, 0.60, alpha)` fading over 0.5 s.
  Outside-zone status (#433): in live matches `zone_fx::is_outside_zone`
  drives `zone_status_warning` (appends " | OUTSIDE ZONE" once) and
  `status_color` (warning red-orange srgb(1.0, 0.35, 0.25) vs pale blue
  srgb(0.75, 0.90, 1.0)). Debug gfx line (#432):
  `debug_gfx_line(preset, aa, cas, scale, fog_idx)` formats
  "gfx {p} aa {a} cas {on|off} scale {s:.2} fog {preset|clear|dense}"
  (scale clamped 0.25..=4.0, non-finite 1.0, fog index wraps
  `render::FOG_CYCLE_LEN`) and is appended when `QualitySettings` is
  present. Match-start banner (#436): `match_started(prev, cur)` is true
  only for the 1 -> 2 (countdown -> live) transition; it arms a 0.9 s
  timer showing a pooled 84 px gold "FIGHT!" node at the old countdown
  spot (`srgba(1.0, 0.85, 0.30, alpha)`, fading over the last 0.35 s).
  All of these are pooled nodes driven through separate ParamSet arms
  (p5 ZoneBannerText, p6 EquipToastText, p7 FightBannerText) so they
  never collide with `HudTextRow`. Ammo pulse (#443):
  `ammo_color(reloading, low_ammo, alive, t)` returns
  `AMMO_RELOAD_COLOR` srgb(0.95, 0.75, 0.30) while reloading; when low
  (ammo at or below `max(mag/4, 1)`) and alive it lerps per channel from
  `AMMO_LOW_COLOR` srgb(0.92, 0.28, 0.20) to `AMMO_LOW_PULSE_COLOR`
  srgb(1.0, 0.48, 0.36) with `s = 0.5 + 0.5*sin(t * 7.0)`
  (`AMMO_PULSE_RAD_PER_S = 7.0`, non-finite `t` -> 0.0 resting at the
  midpoint); otherwise white. It is evaluated every frame in the ammo
  row colour arm so the digits stay on the ~0.1 s text refresh while the
  colour animates smoothly. F10 HUD toggle (#448):
  `hud_visible(menu_open, hud_hidden) = !(menu_open || hud_hidden)`;
  `HudState.hud_hidden` toggles on `keys.just_pressed(KeyCode::F10)` and
  every former `menu_open` gate in `update_hud` now uses `hide_hud`
  (scoreboard, the panels Visibility loop, feed rows, zone banner, equip
  toast, FIGHT banner, vignette alpha, crosshair show, HudTextRow show);
  `update_nameplates` takes `Option<Res<HudState>>` and hides with the
  same rule; the help overlay lists "F12: screenshot  F10: HUD"
  (#549: now "F10: HUD  F11: fullscreen  F12: screenshot").
  Zone bearing hint (#489): `relative_zone_direction(yaw, dx, dz)`
  projects the world offset toward the zone centre onto the camera
  forward `(-sin yaw, -cos yaw)` and right `(cos yaw, -sin yaw)` axes and
  quantises it into eight 45-degree sectors: `AHEAD`, `AHEAD-R`, `RIGHT`,
  `BACK-R`, `BEHIND`, `BACK-L`, `LEFT`, `AHEAD-L` (non-finite inputs ->
  `AHEAD`). `zone_bearing_hint(yaw, pos, centre, radius)` returns
  `ZONE ?` for non-finite inputs or `radius <= 0`, `ZONE IN` when the
  horizontal distance to the centre is at most `radius`, and otherwise
  `ZONE {DIRECTION} {metres}m` where metres is the horizontal overshoot
  `(dist - radius).ceil()` clamped to 1..=9999 (vertical offset ignored,
  matching `is_outside_zone`). `update_hud` hoists `zone_centre`,
  computes `outside_zone` as before, and in live matches
  (`lobby_state == 2`) appends `" | "` plus the hint to the
  `format_status` text before `zone_status_warning`; non-live states,
  `format_status` and `zone_status_warning` are unchanged. Tests
  `relative_zone_direction_sectors` and
  `zone_bearing_hint_inside_outside_and_safe`.
- **Audio cue wiring (#446, #447)**: `dry_fire_edge(fire_edge, locked,
  alive, cooldown, reloading, ammo)` = edge && locked && alive &&
  cooldown <= 0 && (reloading > 0 || ammo == 0) plays `SfxEvent::DryFire`
  on the click edge, mutually exclusive with fire. `reload_transition(was_reloading,
  reloading) -> Option<bool>` drives `ReloadStart`/`ReloadEnd` through
  `LocalPlayer.was_reloading` each fixed tick (covers auto-reload, manual
  R, cancel by switch and server syncs; NaN counts as not reloading).
  `match_end_is_victory`, `lobby_countdown_started` and
  `weapon_equip_changed` are the pure edge helpers: `Equip` plays at the
  three local switch sites (digit, Q, wheel) and from the server
  `WeaponState` only when the equipped id actually changed (optimistic
  equip updates the id, so the confirming state does not double-play);
  `ZoneWarning` plays on each `ZoneWarning`; `Countdown` on the
  `LobbyUpdate` edge into state 1 (`prev != 1 && new == 1`);
  `VictoryStinger`/`DefeatStinger` on `MatchEnd` by
  `net.player_id == Some(winner_id)`. Movement and grapple edge cues (#449):
  `entered_move_state(prev, cur, wanted)` = `cur == wanted && prev != wanted`
  plays `Mantle` on entering `MoveState::Mantling`, and `SlideEnd` plays on
  leaving `MoveState::Sliding` (alive-gated through `slide_end_cue` by
  #1161, see the #1161 bullet); `grapple_fire_edge(prev_held, held, phase)`
  = `!prev_held && held && phase == GrapplePhase::Ready` plays
  `GrappleFire` on the rising local grapple input edge while ready;
  `grapple_released(prev, now)` = `prev == Attached && now != Attached`
  plays `GrappleRelease`, and `grapple_ready(prev, now)` = `Cooldown` ->
  `Ready` plays `GrappleCooldownReady`, driven through
  `LocalPlayer.prev_grapple_phase` and `LocalPlayer.was_grapple_held` in
  `fixed_tick`. Rope-travel cue (#470): `grapple_attached(prev, now)` =
  `prev != Attached && now == Attached` plays `SfxEvent::GrappleRopeTravel`
  once per attach transition in the same `fixed_tick` block (layers with
  `GrappleAttach` from the server `GrappleConfirm` arm; test
  `grapple_attached_cases`). Candidate asset mapping (#472):
  `ProcessedCue::asset_path` resolves `SlideEnd` ->
  `sfx/rpg_cloth{1..4}.ogg` (`v % 4 + 1`), `GrappleRopeTravel` ->
  `sfx/rpg_knifeSlice{1..2}.ogg` (`v % 2 + 1`) and
  `GrappleCooldownReady` -> `sfx/tick_001.ogg`, all audition pending and
  removed from the `return None` arm; `SlideLoop`, `GrapplePullLoop`,
  `ZoneShrinkLoop` and the unmapped small-room/large-hall ambience areas
  still return `None`; test `newly_wired_cues_resolve_asset_paths`.
  Damage cues (#450): `ShieldCue::{Damage, Break}` from
  `shield_drop_cue(prev, now)` (positive shield to zero or below is
  `Break`; any other drop larger than 0.5 is `Damage`; tiny drops and
  regen are ignored) play `ShieldBreak`/`ShieldDamage`;
  `health_damage_drop(prev, now)` (health drop larger than 0.5) plays
  `HealthDamage`; `crossed_into_low_health(prev, now, max_health)` fires
  at `LOW_HEALTH_FRAC = 0.30` of max health while still alive (`now > 0`)
  and plays `LowHealth`. The previous health and shield are captured
  before and compared after the `Ack` health/shield writes in `net_recv`,
  so a shield break does not also play shield damage and the hit thud can
  layer with the low-health warning on the same ack. UI hover tick: menu
  buttons on the currently visible screen play `SfxEvent::UiHover` once
  per pointer entry via `HoverTracker` (a `HashSet<Entity>` rebuilt each
  frame so entities on hidden screens are dropped) and the pure helper
  `hover_sound_edge(was_hovered, now_hovered, active_screen)` =
  `!was_hovered && now_hovered && active_screen`; pointer hover only,
  keyboard selection navigation stays silent. Loot sounds (#455):
  `LootDespawn` plays spatial `AudioCue::at(SfxEvent::LootDrop, pos)` at
  `loot_vanish_pos` (local and remote pickups), and `LootPickupResult
  { ok: true }` plays `SfxEvent::Pickup { rarity: Rarity::Common }` for
  the picker (loot items are weapons with no protocol rarity, so Common
  is the neutral pluck).
- **Loot pickup highlight (#445, #484)**: `LOOT_HIGHLIGHT_SCALE = 1.18`;
  `nearest_in_range(iterator, range)` picks the smallest finite distance
  at or below `LOOT_PICKUP_RANGE_M` (first wins ties, non-finite
  distances ignored, `None` for non-finite or non-positive range).
  `update_loot_visuals` finds the highlighted slot allocation-free from
  `local.state.pos.distance(loot_world_pos(...))` (the same rule and
  distance as the pickup prompt) and scales only that crate; other
  marker beams stay at 1.0 (the highlighted slot's beam now widens too,
  #465 — see fixed pools above). Highlight pulse (#484):
  `LOOT_HIGHLIGHT_PULSE_RATE = 4.0`, `LOOT_HIGHLIGHT_PULSE_AMP = 0.08`;
  `loot_highlight_pulse(t)` = `(t * RATE).sin() * AMP` (non-finite `t` ->
  0.0); `loot_highlight_scale_at(highlighted, t)` returns 1.0 for
  non-highlighted slots and `LOOT_HIGHLIGHT_SCALE * (1 + pulse)` for the
  highlighted one; `loot_highlight_beam_scale_at(highlighted, t)` returns
  `Vec3::ONE` or `LOOT_HIGHLIGHT_BEAM_SCALE * (1 + pulse)`, so the nearest
  in-range crate and its beam pulse gently between 0.92x and 1.08x of
  their static highlight scale. The static helpers are unchanged;
  `update_loot_visuals` calls the time-aware helpers; tests
  `loot_highlight_pulse_is_bounded_periodic_and_safe` and
  `loot_highlight_pulse_scales_only_highlighted_slot`.
- **Loot hover wobble (#500)**: `LOOT_WOBBLE_AMP_RAD = 0.07` rad (~4 deg),
  `LOOT_WOBBLE_RATE = 1.3` rad/s; pure `loot_wobble(t, phase) ->
  (tilt_x, tilt_z)` = `(sin(t * RATE + phase) * AMP, sin(t * RATE * 1.7 +
  phase * 1.3 + 0.9) * AMP * 0.7)`, with non-finite `t` or `phase` ->
  `(0.0, 0.0)`. `update_loot_visuals` sets crate rotation to
  `Quat::from_rotation_y(loot_spin_y(t, phase)) *
  Quat::from_rotation_x(tilt_x) * Quat::from_rotation_z(tilt_z)`; beam,
  hover, highlight and materials are untouched. Tests
  `loot_wobble_is_bounded_deterministic_and_safe`,
  `loot_wobble_quaternion_is_finite_unit_length`.
- **HUD low-shield pulse (#506)**: `pub const SHIELD_LOW_FRAC = 0.25`,
  `SHIELD_LOW_COLOR = srgb(0.20, 0.50, 0.95)`,
  `SHIELD_LOW_PULSE_COLOR = srgb(0.55, 0.84, 1.0)`,
  `SHIELD_PULSE_RAD_PER_S = 6.0`. Pure `shield_fill_color(shield_frac,
  shield_flash, t)` lets a fresh flash (`shield_flash >
  SHIELD_FLASH_TINT_MIN` 0.05, non-finite flash -> 0.0) win with
  `SHIELD_FLASH_COLOR`; otherwise low shield (0 < f <= 0.25, non-finite
  frac -> 1.0, finite clamped 0..=1) lerps per sRGB channel from deep blue
  to bright cyan with `s = 0.5 + 0.5 * sin(t * 6.0)` (non-finite t -> 0.0,
  starting at the midpoint and periodic at 6 rad/s); everything else
  (including empty 0.0) returns `SHIELD_COLOR`. `update_hud` calls it for
  the shield bar fill every frame; tests
  `shield_fill_color_flash_wins_and_normal_cases`,
  `shield_fill_color_low_shield_pulses_bounded_and_safe`.
- **HUD low-health pulse (#511)**: `HEALTH_FLASH_TINT_MIN = 0.05`,
  `HEALTH_FLASH_COLOR = srgb(0.92, 0.28, 0.20)`,
  `HEALTH_LOW_COLOR = srgb(0.70, 0.14, 0.10)`,
  `HEALTH_LOW_PULSE_COLOR = srgb(1.0, 0.45, 0.30)`,
  `HEALTH_PULSE_RAD_PER_S = 6.0`, `HEALTH_NORMAL_COLOR =
  srgb(0.25, 0.85, 0.35)`. Pure `health_fill_color(hp_frac, hp_flash, t)`
  lets a fresh flash (`hp_flash > 0.05`, non-finite flash -> 0.0) win with
  `HEALTH_FLASH_COLOR`; an empty or negative bar (`f <= 0`) returns
  `HEALTH_LOW_COLOR`; low health (`0 < f < LOW_HP_FRAC` 0.30, non-finite
  frac -> 1.0, finite clamped 0..=1) lerps per sRGB channel from
  `HEALTH_LOW_COLOR` to `HEALTH_LOW_PULSE_COLOR` with `s = 0.5 + 0.5 *
  sin(t * 6.0)` (non-finite `t` -> 0.0, starting at the midpoint); anything
  else (including exactly 0.30) returns `HEALTH_NORMAL_COLOR`. Output is
  always opaque and finite. `update_hud` calls it for `hp_color` every
  frame; tests `health_fill_color_flash_wins_and_normal_cases`,
  `health_fill_color_low_health_pulses_bounded_and_safe`.
- **HUD low-zone-timer status pulse (#520)**: `pub const
  ZONE_TIMER_WARN_S: f32 = 10.0`, `ZONE_TIMER_WARN_COLOR =
  srgb(1.0, 0.72, 0.25)`, `ZONE_TIMER_WARN_PULSE_COLOR = srgb(1.0, 0.42,
  0.20)`, `ZONE_TIMER_PULSE_RAD_PER_S = 6.0`. Pure `status_color_at(outside,
  live, zone_remain, t) -> Color`: `outside` wins with `status_color(true)`
  red-orange; otherwise only live matches with finite `zone_remain` in
  `(0.0, 10.0]` pulse per sRGB channel between warn amber and pulse orange
  with `s = 0.5 + 0.5 * sin(t * 6.0)` (non-finite `t` -> 0.0, starting at
  the midpoint); everything else returns `status_color(false)` pale blue.
  Always opaque and finite; `status_color` and its test are unchanged.
  `update_hud` hoists `zone_remain = zone_remaining(hud.live_elapsed,
  cfg.zone_shrink_interval_s)` above the status line, keeps using it for
  the `format_status` text, and writes `c.0 = status_color_at(outside_zone,
  local.lobby_state == 2, zone_remain, t)` every frame. Module docs
  updated; tests `status_color_at_precedence_and_plain_cases`,
  `status_color_at_warns_amber_in_last_ten_seconds`.
- **Viewmodel strafe inertia lag (#512)**:
  `VIEWMODEL_STRAFE_LAG_MAX_M = 0.012`,
  `VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S = 10.0`. Pure
  `viewmodel_strafe_lag_target(lateral_speed)` = `-(lateral_speed /
  STRAFE_REF_SPEED_MPS).clamp(-1.0, 1.0) * MAX` (non-finite -> 0.0;
  positive lateral = moving right, so the weapon lags left/negative).
  `viewmodel_strafe_lag_step(current, target, dt)` mirrors
  `strafe_lean_step` guards (bad `current` snaps to the clamped finite
  target, else 0.0; bad `target`/`dt` or `dt <= 0` leaves clamped
  `current`),
  eases with `k = (dt * 10.0).clamp(0.0, 1.0)`, clamps to +-MAX, and snaps
  to exact 0.0 within `1e-6 * MAX` when easing to zero so the resting pose
  stays bit-identical. `Viewmodel.strafe_lag: f32` (derived Default 0.0);
  `update_viewmodel` computes lateral via
  `strafe_lateral_speed(local.state.vel, cam.yaw)`, targets 0.0 when dead,
  steps `strafe_lag`, and adds `+ right * viewmodel.strafe_lag` to the
  weapon base pose. Tests `viewmodel_strafe_lag_target_signs_and_guards`,
  `viewmodel_strafe_lag_step_eases_and_guards`,
  `viewmodel_strafe_lag_simulation_60hz`.
- **Sprint viewmodel pose (#513)**: `SPRINT_POSE_DOWN_M = 0.025`,
  `SPRINT_POSE_BACK_M = 0.010`, `SPRINT_POSE_ROLL_RAD = 0.08`,
  `SPRINT_POSE_RESPONSE_PER_S = 8.0`. Pure `sprint_pose_target(move_state)`
  is 1.0 only for `MoveState::Sprint`, else 0.0; pure
  `sprint_pose_step(current, target, dt)` eases with `k = (dt *
  8.0).clamp(0.0, 1.0)` (same guards as above, bad `current` snaps to the
  clamped finite target, else 0.0), clamps 0..=1 and snaps to the clamped
  goal within 1e-6 (at 60 Hz the 1e-6 band is reached after ~97 frames).
  `Viewmodel.sprint_pose: f32` (derived Default 0.0); `update_viewmodel`
  eases it from `sprint_pose_target(local.state.move_state)`, adds
  `- up * sp * SPRINT_POSE_DOWN_M - fwd * sp * SPRINT_POSE_BACK_M` to the
  base pose and `sp * SPRINT_POSE_ROLL_RAD` to `view_roll`, and gates the
  rotation branch on `dip > 0.0 || sw > 0.0 || sp > 0.0` so zero weight
  leaves the rest pose bit-identical. Tests
  `sprint_pose_target_only_sprint_is_one`,
  `sprint_pose_step_eases_clamps_and_snaps`,
  `sprint_pose_offset_terms_scale_with_weight`.
- **Viewmodel air inertia lag (#518)**: `VIEWMODEL_AIR_LAG_MAX_M = 0.010`,
  `VIEWMODEL_AIR_LAG_REF_SPEED_MPS = 8.0`,
  `VIEWMODEL_AIR_LAG_RESPONSE_PER_S = 9.0`. Pure
  `viewmodel_air_lag_target(vertical_speed, grounded)` returns 0.0 when
  grounded or for non-finite vertical speed, else `-(vertical_speed /
  8.0).clamp(-1.0, 1.0) * 0.010` (jumping up -> gun lags down, falling ->
  lags up). `viewmodel_air_lag_step(current, target, dt)` mirrors
  `viewmodel_strafe_lag_step` guards (bad `current` snaps to the clamped
  finite target, else 0.0; bad `target`/`dt` or `dt <= 0` leaves clamped
  `current`), eases with `k = (dt * 9.0).clamp(0.0, 1.0)`, clamps to
  +-MAX, and snaps to exact 0.0 within `1e-6 * MAX` when easing to zero so
  the resting pose stays bit-identical. `Viewmodel.air_lag: f32` (derived
  Default 0.0); `update_viewmodel` computes the target after the sprint
  pose (0.0 when dead), steps `air_lag`, and adds `+ up * viewmodel.air_lag`
  to the weapon base pose. Tests
  `viewmodel_air_lag_target_signs_and_guards`,
  `viewmodel_air_lag_step_eases_and_guards`,
  `viewmodel_air_lag_simulation_60hz`.
- **Per-weapon tracer width (#507)**: `TRACER_BASE_WIDTH_M = 0.05` (the
  old constant width before the taper curve and weapon factor); pure
  `tracer_width_scale(weapon_id)` = sniper 1.5, lmg 1.2, shotgun 0.85,
  smg 0.75, rifle 1.0 (also the fallback for unknown or empty ids).
  `LocalPlayer.pending_tracers` is now `Vec<(Vec3, Vec3, f32)>` carrying
  the width scale, `Tracer.width_scale` initializes to 1.0, local shots
  queue `tracer_width_scale(&local.weapon.id)`, remote shots queue
  `tracer_width_scale(&weapon_id)` from the `RemoteShot`, and the
  `BR_TEST_VFX` demo push in `vfx.rs` uses the local weapon id.
  `update_tracers` sanitizes the queued scale (finite clamped 0.5..=2.0,
  else 1.0) and computes `thick = TRACER_BASE_WIDTH_M * tr.width_scale *
  (1.0 - t01).powf(1.5).max(0.12)`. Tests
  `tracer_width_scale_per_weapon_and_catalog`,
  `tracer_width_scale_keeps_widths_positive_across_life`.
- **HUD compass safe-zone marker (#503)**: private
  `compass_line_marked(yaw, marker_off: Option<i32>)` is byte-identical to
  `compass_line(yaw)` for `None` and replaces the tick at signed offset
  `marker_off` (-4..=4, 0 = centre) with `Z`. Pure `compass_line_with_zone(
  yaw, pos, centre, radius)` returns plain `compass_line(yaw)` for
  non-finite inputs, `radius <= 0`, inside/on the boundary or horizontal
  distance `<= 1e-6`; otherwise target bearing `dx.atan2(-dz).to_degrees()
  .rem_euclid(360.0)` against the heading gives signed shortest delta
  `(target - heading + 540.0).rem_euclid(360.0) - 180.0`, `|delta| > 60.0`
  returns the plain strip, else marker offset `(delta / 15.0).round()
  .clamp(-4, 4)` replaces that tick symbol with `Z`. `update_hud` hoists
  `zone_centre` above the compass and uses `compass_line_with_zone` only
  for live matches (`lobby_state == 2`), else `compass_line`; module docs
  updated. Tests `compass_line_marked_none_matches_compass_line`,
  `compass_line_with_zone_marks_in_view_and_handles_edges`.
  HUD grapple anchor range (#509): `pub fn grapple_hud_line(phase,
  rejected_timer, cooldown_timer, aim, eye) -> String` next to
  `ammo_reload_hint`: a finite `rejected_timer > 0.0` returns
  `GRAPPLE REJECTED` first (NaN, negative or non-finite timers are not
  rejected), then `Attached` -> `GRAPPLE ATTACHED`, `Cooldown` ->
  `GRAPPLE CD {cd:.1}s` (non-finite/negative cd clamped to 0.0), and
  `Ready` -> `GRAPPLE READY {metres:.0}m` when `aim` is `Some` finite,
  `eye` is finite and `|aim - eye|` is finite (whole metres via `{:.0}`),
  else plain `GRAPPLE READY`. `update_hud` calls it with
  `local.state.grapple.phase`, `local.grapple_rejected_timer`,
  `local.state.grapple.cooldown_timer`, `local.grapple_aim` and
  `local.state.eye_pos()`; refresh cadence and text apply are unchanged.
  Module docs updated; test
  `grapple_hud_line_reports_phase_rejection_and_range` covers rejection
  precedence, non-rejected timers, Attached ignoring aim, cooldown
  rounding/clamps, ready fallbacks (None/non-finite aim/eye/overflow),
  range samples (16m/13m/15.6 -> 16m/0m), determinism and single-line ASCII.
  Scoreboard zone countdown (#456):
  `scoreboard_rows` gained `zone_next_s: f32` and its header is now
  `SCOREBOARD  ALIVE {alive}/{total}  ZONE R{radius:.0}m  NEXT {mm}:{ss:02}`;
  non-finite or negative input -> `0:00`, and seconds are truncated like
  `format_status` (75 -> 1:15, 59.9 -> 0:59). `update_hud` passes
  `zone_remaining(hud.live_elapsed, cfg.zone_shrink_interval_s)`.
- **Persisted settings backward compatibility (#399, #404, #419)**:
  `PersistedSettings` uses struct-level serde defaults, so files
  written before the FOV and effects density rows parse with the new
  fields at their defaults; `describe()` logs include
  `fov=NNdeg fx=...`. Settings now has 13 rows: rows 11 is "Reset to
  defaults" (#419) and Back is the last row at index 12 (15 rows since
  #1140, which inserts UI volume at 11 and Ambience volume at 12 before
  Reset at 13 and Back at 14). Reset restores
  `PersistedSettings::default()`, applies live audio/window settings,
  frees the quality probe (`adapter_resolved = false`,
  `RuntimeSync.snapshot = None`, `settle_pending = true`) so Auto/AA
  re-settle, and saves via the shared `changed` path.
- **Main menu Controls screen (#424, #438)**: `MenuScreen::Controls` is
  the 4th Main row (0 Play, 1 Settings, 2 Credits, 3 Controls),
  `controls_lines` formats the live `KeyBindings` (falling back to
  defaults when the resource is absent) with `{:?}` key names, Back row
  0 and Esc both return to Main; the screen parser hook also accepts
  `"controls"`. The list now also states "Wheel: cycle" on the weapons
  line and adds "In-game keys: F2 quality / F3 AA / F4 CAS / F6 fog"
  (#438), extended to "/ F10 HUD" so the F10 toggle is discoverable from
  the Controls screen; `SPLASHES` grew to 18 entries with the original
  15 kept in order and `pick_splash` unchanged. A gamepad line after the
  Mouse line (#466) reads `"Gamepad: LeftStick move / RightStick look /
  RB fire (tap) / LB grapple / LT sprint / A jump / B slide"`. Bevy 0.20
  `GamepadButton` naming (verified in bevy_input/bevy_gilrs): LeftTrigger
  = LB, LeftTrigger2 = LT (analog, sprint when pressed or > 0.3),
  RightTrigger = RB, RightTrigger2 = RT; `game.rs` maps fixed_tick move to
  LeftStick, jump South (A), slide East (B), sprint LeftTrigger2 (LT),
  grapple LeftTrigger (LB), fire edge RightTrigger (RB, `just_pressed`
  only — a tap per shot, since held auto-fire checks mouse LMB only) and
  camera look to RightStick. `controls_lines_lists_every_binding` now
  checks the gamepad tokens and `controls_lines_document_gamepad_mapping`
  pins the exact line. (The Bevy/gilrs names above were later corrected in
  #1157/#1159: RightTrigger = RT fire, LeftTrigger = LT grapple,
  LeftTrigger2 = LB sprint; the Controls line now reads `Gamepad:
  LeftStick move / RightStick look / RT fire / LT grapple / LB sprint /
  A jump / B slide`.)
- **F12 screenshot key (#440)**: `screenshot_key.rs` captures the primary
  window to `screenshots/shot_NNNN.png` (four-digit minimum, wider for
  larger indices) on each F12 press; `just_pressed` limits it to one shot
  per press, and it runs in `Update` on every screen independently of
  `BR_SCREENSHOT` (no env var required or consumed). `ScreenshotCounter`
  is seeded at `Startup` by scanning the existing files in `screenshots/`
  with `next_index_from_names` (one past the highest `shot_NNNN.png`, or
  1 when none), so earlier captures are never overwritten. The help
  overlay (H) and the main-menu Controls screen now list "F12:
  screenshot", and `screenshots/` is git-ignored. The F10 HUD toggle
  (#448) pairs with it for clean captures: the help overlay lists
  "F10: HUD" and the Controls line covers it as well.
- **Main menu footer hint (#461)**: `menu::footer_hint_text(protocol)`
  returns the single-line `MenuFooter` label
  `protocol v{protocol} | Up/Down navigate | Left/Right adjust | Enter
  select | Esc back | F12 screenshot`; `spawn_menu` calls it with
  `shared::PROTOCOL_VERSION`, so the main menu footer keeps the protocol
  version and now advertises the F12 screenshot key
  (`footer_hint_text_includes_navigation_and_screenshot`); it also lists
  `F11 fullscreen` before `F12 screenshot` since #548.
- **Cross-module consistency pins (#452)**: five constant pairs shared
  across modules are pinned by tests so independent modules cannot drift:
  `hud::CROSS_HIT_POP_S` == `game::HITMARKER_S` (both `pub`, 0.1 s;
  `cross_hit_pop_window_matches_hitmarker_duration`), `game::LOW_HEALTH_FRAC`
  == `hud::LOW_HP_FRAC` (0.30, `LOW_HP_FRAC` made `pub`;
  `low_health_threshold_matches_hud`), `game::LAND_DIP_MIN_VY` ==
  `vfx::LANDING_DUST_MIN_VY` (-4.0; `landing_thresholds_match_dust`),
  `game::LOOT_VANISH_LIFT_Y` == `loot_visual::LOOT_HOVER_Y` (0.30;
  `loot_vanish_lift_matches_crate_hover`), and
  `menu::WORLD_FOV_DEFAULT_DEG` (75) converting to `game::WORLD_FOV_RAD`
  within 1e-6 (`default_fov_matches_menu_setting`).
- **Main-menu splash re-roll (#514)**: `MenuState` gains
  `pub splash_seed: u64` (default fixed non-zero constant
  `0x9E37_79B9_7F4A_7C15`; startup spawn keeps its own `SystemTime` seed
  and leaves the startup splash unchanged) and `pub splash_screen:
  MenuScreen` (default `Main`; `install`'s `BR_MENU_SCREEN` block syncs it
  to the initial screen so startup never counts as a transition). Pure
  `pub fn next_splash(seed: u64) -> (u64, &'static str)` advances the
  shared LCG (`audio::lcg_next`) and returns `(next_seed,
  pick_splash(next_seed))`. System `reroll_splash_on_main_open` runs in
  the `menu::install` Update chain right after `handle_menu_action`: when
  `menu.screen` differs from `splash_screen` it records the new screen
  and, only if that is `MenuScreen::Main` entered from a non-Main screen,
  advances `splash_seed` via `next_splash` and rewrites every
  `SplashText` node with the new line; startup and intra-Main frames and
  transitions between non-Main screens leave seed and text untouched.
  Tests `next_splash_advances_seed_and_picks_in_list`,
  `splash_rerolls_only_when_entering_main`.
- **Decal variation (#458)**: `decal_orientation(normal, spin)` =
  `Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(spin)`
  with the same `+Y` fallback as `decal_placement` (zero, non-finite or
  sub-epsilon normal) and non-finite `spin` -> 0; `decal_size(jitter01)`
  = `DECAL_SIZE_M * (0.85 + 0.30 * clamp(jitter01, 0, 1))`, non-finite
  -> the 0.5 midpoint (`DECAL_SIZE_M`). `place_decal` takes `spin` and
  `jitter01`, sets rotation via `decal_orientation(normal, spin)` and
  scale via `decal_size(jitter01)`; the `ImpactDecal` emission draws
  `state.range(0.0, TAU)` for spin and `state.rand()` for jitter — one
  RNG pair per decal, still not density-scaled. `decal_placement` is
  pinned to `decal_orientation(normal, 0.0)`; `VFX_ENTITY_CAP` unchanged
  (279). Decal fade (#505): `DECAL_HOLD_S = 10.0`, `DECAL_FADE_S = 2.0`,
  `DECAL_LIFETIME_S = DECAL_HOLD_S + DECAL_FADE_S` (12.0 s); pure
  `decal_fade_scale(age)` returns 0.0 for non-finite ages, 1.0 through
  `DECAL_HOLD_S` (negative ages too), falls linearly 1.0 -> 0.0 across
  10..12 s and is 0.0 at/after `DECAL_LIFETIME_S`. `pub struct Decal {
  entity, base_scale, age, active }` slots live in `VfxPool.decals`
  (pushed inactive at setup, pool size/cap unchanged); `place_decal`
  records the jittered `base_scale = decal_size(jitter01)`, resets age to
  0 and sets active true on the same round-robin slot. `update_vfx`
  advances active ages and sets `Transform.scale =
  Vec3::splat(base_scale * decal_fade_scale(age))`, marking the slot
  inactive and hiding the entity once scale reaches 0. Tests
  `decal_fade_scale_holds_fades_and_guards`,
  `decal_fade_scale_linear_over_fade_window`.
- **Grapple aim marker (#459, #474, #521)**: `LocalPlayer.grapple_aim: Option<Vec3>`
  is recomputed each fixed tick when no menu is open and
  `state.grapple.phase == GrapplePhase::Ready` via
  `shared::movement::validate_grapple(&local.state, &input, &*world.grid,
  &world.cfg)` (the same rule the server uses), mapped through
  `grapple_aim_anchor(verdict, anchor)` -> `Some(anchor)` only for
  `GrappleVerdict::Ok` with a finite anchor. `grapple_aim.rs` spawns a
  single pooled `GrappleAimMarker` entity (octahedron mesh, warm-gold
  additive unlit material with `fog_enabled: false`, `NotShadowCaster`,
  `NotShadowReceiver`, `NoFrustumCulling`), hidden until the aim is
  valid, and registered in `main.rs` after `game::install`.
  `grapple_aim_marker_pos(anchor, eye, 0.03)` lifts the marker 3 cm
  toward the eye to avoid z-fighting (`normalize_or_zero` guards
  eye == anchor and non-finite inputs; `GRAPPLE_AIM_OFFSET_M = 0.03`);
  `grapple_aim_marker_scale(t)` = 0.11 m * (1 + 0.18 * sin(6 t))
  (`GRAPPLE_AIM_MARKER_SIZE_M = 0.11`, `GRAPPLE_AIM_PULSE_RATE = 6.0`,
  `GRAPPLE_AIM_PULSE_AMP = 0.18`) with a slow Y spin in
  `update_grapple_aim`. No extra gameplay authority: a purely predictive
  visual of the server's own rule. Live-match gating (#474):
  `grapple_aim_visible(lobby_state, alive, marker)` is true only when
  `lobby_state == 2`, the local player is `alive`, and `marker` is
  `Some` with a finite anchor; `update_grapple_aim` filters its target
  through it, so the marker stays hidden in the lobby (0), countdown (1)
  and ended (3) states, while dead, and for a non-finite anchor even
  when `LocalPlayer.grapple_aim` is populated; test
  `grapple_aim_visible_only_live_with_finite_anchor`. Glow pulse (#521):
  `GRAPPLE_AIM_BASE_RGB = [1.0, 0.85, 0.35]`, `GRAPPLE_AIM_GLOW_RGB =
  [1.0, 0.96, 0.68]`, `GRAPPLE_AIM_BASE_EMISSIVE = [1.6, 1.2, 0.4]`,
  `GRAPPLE_AIM_GLOW_EMISSIVE = [2.2, 1.75, 0.8]`; pure
  `grapple_aim_glow(t) -> ([f32; 3], [f32; 3])` interpolates each channel
  from base to glow with `s = 0.5 + 0.5 * sin(t * GRAPPLE_AIM_PULSE_RATE)`
  (same 6.0 rad/s phase as the scale pulse), with non-finite `t` returning
  the base colours. `spawn_grapple_aim_marker` builds its initial material
  from the base constants; `update_grapple_aim` takes
  `Option<ResMut<Assets<StandardMaterial>>>`, queries
  `&MeshMaterial3d<StandardMaterial>`, and each visible frame writes
  `base_color`/`emissive` from `grapple_aim_glow(t)` in sync with scale
  and spin (the hidden branch destructures `(_, mut vis, _)`, and hidden
  gating is unchanged). Module and system docs updated; test
  `grapple_aim_glow_is_bounded_periodic_and_safe`.
- **Stale scaffolding comment cleanup (#463)**: removed the unreachable
  reliable-event wildcard arm in `game::net_recv` so the match on
  `ReliableServerEvent` is exhaustive again, and replaced pre-merge integrator
  notes with accurate docs in `game.rs`, `main.rs`, `menu.rs` and
  `render.rs` (shared active map via `BR_MAP`, local median-of-5 clock
  offset, handled `HitConfirm`/`LootPickupResult` arms).
- **Kill-feed counter resync across matches (#478)**: `pub enum KillsDelta
  { None, Resync, Kill }` and pure `pub fn kills_delta(prev: u32, cur:
  u32) -> KillsDelta` classify a change in the local kill count (`cur <
  prev` -> `Resync`, `cur > prev` -> `Kill`, equal -> `None`). In
  `update_hud` the kill-feed block now matches on
  `kills_delta(hud.prev_kills, local.kills)`: `Resync` sets
  `prev_kills = local.kills` with no feed line, because `game.rs`
  `ReliableServerEvent::MatchStart` resets `local.kills = 0`; `Kill` sets
  `prev_kills` and pushes the gold `FeedKind::OwnKill` row (now
  weapon-named via `own_kill_feed_line`, #554); `None` is a no-op.
  Fixes the bug where after an N-kill
  match `prev_kills` stayed at N, suppressing the next match's kills 1..N
  (and their confirmations) until the old count was passed. Tests
  `kills_delta_rules` and `kills_delta_resync_then_first_kill_feeds`.
- **Main-menu Quit row (#479)**: `MenuScreen::Main` now has 5 rows (0
  Play, 1 Settings, 2 Credits, 3 Controls, 4 Quit; `row_count(Main) ==
  5`). The "Quit" button is spawned after Controls with
  `observe_action(..., MenuAction::Quit)`; `action_for(Main, 4, dir)`
  returns `Some(MenuAction::Quit)` for both directions and index 5 stays
  `None`. The new `MenuAction::Quit` arm only sets
  `MenuState.quit_requested = true` (no screen change, settings untouched);
  `quit_on_request` runs in the `menu::install` Update chain immediately
  after `handle_menu_action`, clears the flag and writes
  `AppExit::Success`. Tests: `action_map_covers_every_row` updated to 5
  Main rows, new `quit_action_requests_exit_and_system_sends_app_exit`.
- **Kill-confirm hit-pop polish (#483)**: killing blows use a longer,
  larger, faster hit pop than normal hits: `KILL_POP_LIFE_S = 0.24` vs
  `HIT_POP_LIFE_S = 0.16` (`hit_pop_life`), base scale 1.0 vs 0.55
  (`hit_pop_base_scale`), spin rates `(yaw, pitch)` `(2.2, 3.4)` vs
  `(1.2, 2.0)` rad/s (`hit_pop_spin_rates`), spark base 12 vs 5
  (`hit_pop_spark_base`) at speed 2.8 vs 1.8 m/s
  (`hit_pop_spark_speed`). `hit_pop_scale(killed, t)` clamps `t` to
  0..=1 (non-finite `t` -> 0.0) and evaluates
  `base * (0.3 + 1.1 t) * max(1 - t*t, 0.05)`, matching the old normal
  curve. The update loop and the `VfxEvent::HitPop` emit arm use these
  helpers (`scaled_count` density scaling preserved); `fire_hit_pop` and
  the 4-slot pool are unchanged. Tests `hit_pop_kill_profile_helpers` and
  `hit_pop_scale_curve_bounds_and_kill_boost`.
- **Menu button scale feedback (#525)**: `MENU_BTN_SCALE_HOVER = 1.04` and
  `MENU_BTN_SCALE_PRESSED = 0.97` next to `btn_color`; pure
  `pub fn menu_button_scale(active, selected, hovered, pressed) -> f32`
  returns 1.0 on inactive screens or at rest, `MENU_BTN_SCALE_PRESSED`
  when active and pressed (pressed wins over hover/selection), and
  `MENU_BTN_SCALE_HOVER` when active and hovered or keyboard-selected;
  always finite in 0.9..=1.1. `menu_button_sized` spawns
  `UiTransform::IDENTITY`; `style_menu_buttons` queries `&mut UiTransform`
  and writes `Vec2::splat(scale)` only on change, leaving hover colour
  and sound logic untouched. Module docs updated; test
  `menu_button_scale_tracks_active_pressed_and_hover` (16-row truth
  table, constant sanity, determinism, range).
- **Zone banner alpha pulse (#526)**: `ZONE_BANNER_PULSE_MIN = 0.78` and
  `ZONE_BANNER_PULSE_RAD_PER_S = 6.0` next to `zone_banner_alpha`; pure
  `pub fn zone_banner_pulse_alpha(timer, duration, t) -> f32` returns 0.0
  when `zone_banner_alpha(timer, duration) <= 0.0`, else multiplies the
  base envelope by the breathing factor `ZONE_BANNER_PULSE_MIN + (1.0 -
  ZONE_BANNER_PULSE_MIN) * s` with `s = 0.5 + 0.5 * sin(t * 6.0)`
  (non-finite `t` treated as 0.0, the midpoint start); never exceeds the
  fade envelope, always finite in 0..=1. `update_hud` banner `Color::srgba`
  alpha now calls `zone_banner_pulse_alpha(hud.zone_banner_timer,
  ZONE_BANNER_S, t)`; text, visibility and fade timing are unchanged, and
  `zone_banner_alpha` plus its tests are untouched. Module docs and banner
  render comment updated; tests
  `zone_banner_pulse_alpha_breathes_within_fade_envelope`,
  `zone_banner_pulse_alpha_respects_fade_tail`.
- **Slide dust trail (#527)**: `SLIDE_DUST_INTERVAL_S = 0.08`,
  `SLIDE_DUST_COUNT = 2` and `SLIDE_DUST_BEHIND_M = 0.25` next to pure
  `pub fn slide_dust_step(timer, dt, sliding) -> (f32, bool)`: not sliding
  returns `(0.0, false)` (resets the timer); non-finite timer treated as
  0.0, finite timer clamped `0.0..=SLIDE_DUST_INTERVAL_S`; non-finite or
  non-positive `dt` returns `(clamped_timer, false)`; otherwise accumulates
  `dt`, and when the sum reaches the interval emits once and keeps the
  remainder modulo the interval (non-finite sum -> `(0.0, true)`); always
  returns a finite timer in `0.0..=SLIDE_DUST_INTERVAL_S` and emits at
  most once per call. `LocalPlayer.slide_dust_timer` starts at 0.0;
  `fixed_tick` (after the landing dust block, before the prev updates)
  treats the player as sliding when `predicted.move_state ==
  MoveState::Sliding && predicted.grounded && predicted.alive`, steps the
  timer, and on emit builds `hs = (vel.x, 0, vel.z)`, offsets `behind =
  hs.normalize() * SLIDE_DUST_BEHIND_M` only when `hs.length_squared() >
  1e-6` (else zero), and queues `vfx_q.dust_puff(predicted.pos - behind +
  Vec3::Y * 0.05, SLIDE_DUST_COUNT)` through the pooled particles (still
  scaled by effects density in `vfx.rs`). Tests
  `slide_dust_step_cadence_and_guards` and
  `slide_dust_step_emits_periodically_at_60hz`.
- **F12 screenshot confirmation toast (#530)**: `SCREENSHOT_TOAST_S = 1.4`
  and `SCREENSHOT_TOAST_FADE_S = 0.4` in `screenshot_key.rs`, with pure
  `pub fn screenshot_toast_line(file_name) -> String` returning
  `Screenshot saved: {file_name}` and
  `pub fn screenshot_toast_alpha(timer) -> f32` returning 0.0 for
  non-finite or non-positive timers and
  `(timer / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0)` otherwise (full
  opacity until the 0.4 s tail, then linear fade). `ScreenshotToast
  { timer, text }` resource plus private `ScreenshotToastText` marker;
  Startup `spawn_screenshot_toast` spawns one pooled, initially hidden
  bottom-centre text node (18 px white with shadow, centred, absolute
  bottom 72 px, `Name` "ScreenshotToast"). `screenshot_hotkey` arms the
  toast text and timer after queueing the capture; the chained
  `update_screenshot_toast` ages the timer (finite positive `dt` guard,
  non-finite timer -> 0.0), updates text, applies alpha via `TextColor`
  and hides at zero. `install` adds the resource, Startup
  `(init_screenshot_counter, spawn_screenshot_toast)` and Update
  `(screenshot_hotkey, update_screenshot_toast).chain()`. Module docs
  updated; tests `screenshot_toast_line_formats_file_name` and
  `screenshot_toast_alpha_fades_tail_and_guards`.
- **Grapple rope glow pulse (#531)**: `GRAPPLE_ROPE_BASE_COLOR =
  srgb(1.0, 0.62, 0.2)`, `GRAPPLE_ROPE_GLOW_COLOR = srgb(1.0, 0.86,
  0.48)` and `GRAPPLE_ROPE_PULSE_RAD_PER_S = 6.0` next to pure
  `pub fn grapple_rope_color(t) -> Color`: non-finite `t` returns the
  base colour, else per-channel sRGB interpolation from base to glow with
  `s = 0.5 + 0.5 * sin(t * 6.0)`. `draw_grapple` now takes `time:
  Res<Time>` and passes `grapple_rope_color(time.elapsed_secs())` to
  `gizmos.line` (early return, camera picking, tip and anchor math
  unchanged). Top module docs updated; test
  `grapple_rope_color_pulses_base_to_glow_and_guards`.
- **Per-weapon muzzle light intensity (#533)**: `MUZZLE_LIGHT_BASE_INTENSITY =
  4000.0` in `game.rs`, pure `pub fn muzzle_light_scale(weapon_id) -> f32`
  (sniper 1.4, shotgun 1.25, lmg 1.1, smg 0.75, rifle 1.0 and fallback for
  unknown/empty ids) and `pub fn muzzle_light_intensity(weapon_id, timer) ->
  f32` returning 0.0 for non-finite or non-positive timers, else
  `MUZZLE_LIGHT_BASE_INTENSITY * muzzle_light_scale(weapon_id) *
  (timer / 0.08).clamp(0.0, 1.0)`. `update_viewmodel` replaces the inline
  4000.0 block with
  `pl.intensity = muzzle_light_intensity(&local.weapon.id,
  local.muzzle_timer);`. Module docs updated; tests
  `muzzle_light_scale_per_weapon_and_catalog` and
  `muzzle_light_intensity_scales_with_timer_and_weapon`.
- **HUD cursor-unlocked resume hint (#535)**: pure
  `pub fn resume_hint_visible(menu_open, hud_hidden, locked, live, alive) ->
  bool` right after `hud_visible` returns `!menu_open && !hud_hidden &&
  !locked && live && alive`. Private marker `ResumeHint` (not part of
  `HudTextRow`); Startup `spawn_hud` spawns one pooled root text node
  `CLICK TO CAPTURE MOUSE` (`text_node`, absolute left 38% / top 60%,
  18 px font, warm gold `Color::srgb(1.0, 0.88, 0.45)`), tagged `ResumeHint`
  and `Visibility::Hidden`. `update_resume_hint` reads
  `Option<Res<CameraState>>`, `Option<Res<LocalPlayer>>`,
  `Option<Res<crate::menu::MenuState>>` and `Option<Res<HudState>>`
  (missing camera counts as locked; missing local player is neither live
  nor alive), derives menu_open (`screen != Hidden`), hud_hidden, locked,
  live (`lobby_state == 2`) and alive, and sets `Visibility::Inherited` or
  `Hidden` from the helper. `install` Update tuple is
  `(update_hud, update_nameplates.after(update_hud),
  update_resume_hint.after(update_hud))`. Module docs updated; test
  `resume_hint_visible_only_unlocked_live_alive_with_hud_shown` covers all
  32 combinations plus single-blocker negatives.
- **Keyboard menu navigation tick (#537)**: pure
  `pub fn menu_nav_tick_needed(before, after) -> bool` in `menu.rs`
  returns `before != after`. `menu_keyboard` takes
  `mut audio_q: Option<ResMut<crate::audio::AudioEventQueue>>`, records
  `let before = menu.selected;` after the screen-change reset and the
  `count == 0` guard, and after the ArrowUp/ArrowDown handling pushes one
  `SfxEvent::UiHover` when `menu_nav_tick_needed(before, menu.selected)`
  and the queue exists. Silent on Hidden, single-row screens, screen-change
  resets, cancelling arrows (both pressed netting out) and
  Enter/Space/Escape/Left/Right. Module docs updated; tests
  `menu_keyboard_nav_ticks_on_selection_change` and
  `menu_nav_tick_needed_only_when_selection_changes`.
- **Per-weapon muzzle light range (#538)**: `MUZZLE_LIGHT_BASE_RANGE_M =
  8.0` in `game.rs` and pure `pub fn muzzle_light_range(weapon_id) -> f32`
  (sniper 10.0, shotgun 9.0, lmg 8.8, smg 6.5, rifle 8.0 and fallback for
  unknown/empty ids). The muzzle `PointLight` spawn uses
  `range: MUZZLE_LIGHT_BASE_RANGE_M`, and the `update_viewmodel`
  weapon-change block sets `pl.range = muzzle_light_range(&local.weapon.id);`
  right after `pl.color`. Module docs updated; tests
  `muzzle_light_range_per_weapon_and_catalog` and
  `muzzle_light_range_aligns_with_intensity_weights`.
- **Keyboard menu activation click (#539)**: `menu_keyboard` tracks
  `let mut clicked = false;` across the Enter/Space, ArrowRight and
  ArrowLeft branches; each computes `action_for(...)`, sets `clicked = true`
  only when the result is `Some`, and assigns `pending.0 = action` exactly
  as before (including `None`). After the branches, at most one
  `SfxEvent::UiClick` is pushed via `audio_q` when `clicked`. ArrowUp/Down
  stay UiHover-only, Escape/Back early-returns silently, and Hidden,
  screen-change resets and `None` actions stay silent; several activation
  keys in one frame still yield one click. Module docs updated; tests
  `menu_keyboard_activation_plays_ui_click` and the updated
  `menu_keyboard_nav_ticks_on_selection_change` (Enter now expects a
  single UiClick while Escape still asserts an empty queue).
- **Nearest visible remote nameplates (#540)**: pure
  `pub fn nearest_nameplate_ids(candidates: &[(u16, f32)], limit: usize) ->
  Vec<u16>` in `hud.rs` filters finite non-negative distances, sorts by
  distance ascending (`total_cmp`) then id ascending, and truncates to
  `limit` (empty for `limit == 0` or no valid candidates). `update_nameplates`
  now collects every remote that passes the alive, sample, finite-distance,
  projection, `nameplate_visible` and LOS checks into `NameplateCandidate
  { id, hp, dist, left, top }` (no early id-sorted break at
  `NAMEPLATE_SLOTS`), picks the nearest up to 8 with the helper, and fills
  the pooled slots nearest-first. Rationale: previously the lowest-id
  visible candidates filled the pool, so far / occluded low-id remotes could
  starve nearer high-id players; the cap is applied only after
  visibility/LOS. Module docs updated; tests
  `nearest_nameplate_ids_sorts_caps_and_tiebreaks` and
  `nearest_nameplate_ids_prefers_near_high_ids_over_slots`.
- **Scoreboard local shield readout (#542)**: `scoreboard_rows` in `hud.rs`
  signature is now `(remotes, local_hp, local_shield, local_alive,
  local_kills, max_health, max_shield, zone_radius, zone_next_s, alive,
  total)`, with `local_shield` after `local_hp` and `max_shield` after
  `max_health`. The alive local row formats as
  `YOU  HP {hp:.0}/{max_hp:.0}  SH {sh:.0}/{max_sh:.0}  KILLS {local_kills}`
  where `hp`, `sh`, `max_hp` and `max_sh` are all sanitized/rounded via
  `safe_nonneg(...).round()`; the dead local row stays `YOU  OUT`, and the
  header and remote rows are unchanged. `update_hud` passes
  `local.state.shield` after `local.state.health` and `cfg.max_shield`
  after `cfg.max_health`. Module docs updated; new test
  `scoreboard_rows_local_shield_rounds_and_sanitizes` plus updated existing
  scoreboard tests.
- **F11 fullscreen toggle (#544)**: private pure `window_mode_for(fullscreen:
  bool) -> WindowMode` in `menu.rs` returns
  `WindowMode::BorderlessFullscreen(MonitorSelection::Primary)` for true and
  `WindowMode::Windowed` for false; `apply_window` now sets
  `window.mode = window_mode_for(p.fullscreen)` (resolution line unchanged).
  The Update system `fullscreen_hotkey(keys, mut user, mut windows)` on
  `keys.just_pressed(KeyCode::F11)` flips `user.persisted.fullscreen`,
  reapplies `apply_window` to all primary windows and calls `user.save()`;
  it is registered in `menu::install`'s Update chain right after
  `quit_on_request` and works on every screen including
  `MenuScreen::Hidden`. `controls_lines` in-game keys line now reads
  `In-game keys: F2 quality / F3 AA / F4 CAS / F6 fog / F10 HUD / F11
  fullscreen`; module docs mention F11 and the immediate save. Tests
  `window_mode_for_maps_fullscreen_and_windowed`,
  `fullscreen_hotkey_toggles_window_and_persists` (temp-backed settings,
  windowed to fullscreen, fullscreen to windowed, no-key untouched) and the
  updated `controls_lines_lists_every_binding` /
  `controls_lines_document_wheel_and_graphics_hotkeys`.
- **Scoreboard remote shield readout (#546)**: `RemotePlayers` in
  `game.rs` gained `pub shield: HashMap<u16, u8>` with docs mirroring
  `health`; `ServerMsg::Snapshot` handling inserts `p.shield` into
  `remotes.shield` right after health and stale remote despawn cleanup
  removes `remotes.shield` alongside `remotes.health`. In `hud.rs`,
  `scoreboard_rows`'s remote slice is now `&[(u16, u8, u8)]` as
  `(id, hp, shield)`, sorted by id ascending: alive rows format
  `#{id}  {hp}/{max_hp:.0}  SH {shield}/{max_sh:.0}` (`max_sh` from
  `safe_nonneg(max_shield).round()`), dead remotes stay `#{id}  OUT`
  with shield ignored; the local row and header are unchanged.
  `update_hud` builds the remote rows from `remotes.health` with
  `remotes.shield.get(id).copied().unwrap_or(0)`. Module header and
  `scoreboard_rows` docs updated; tests
  `remote_players_default_has_empty_shield_map` and
  `scoreboard_rows_remote_shield_formats_and_sanitizes` plus updated
  existing scoreboard tests.
- **Per-weapon casing ejection energy scaling (#551)**: `vfx.rs` gains
  pure `pub fn casing_eject_scale(weapon_id: &str) -> f32` mapping sniper
  1.35, shotgun 1.25, lmg 1.1, smg 0.8, and rifle 1.0 (also the fallback
  for unknown/empty ids), always finite in [0.5, 1.5]; and
  `pub fn casing_eject_for(weapon_id: &str, aim_dir: Vec3) -> (Vec3, Vec3)`
  calls the unchanged `casing_eject(aim_dir)` and returns `(offset,
  velocity * casing_eject_scale(weapon_id))`, so only the ejection
  velocity scales and the spawn offset stays identical. The local fire
  path in `game.rs` now calls `casing_eject_for(&local.weapon.id, dir)`
  (import switched from `casing_eject` to `casing_eject_for`);
  `casing_off` still feeds both `vfx_q.casing(origin + casing_off,
  casing_vel)` and `muzzle_smoke_pos(origin, casing_off, dir)`.
  `casing_eject` and its tests are untouched; module docs and the
  `VfxEvent::Casing` doc updated. Tests
  `casing_eject_scale_per_weapon_and_catalog` and
  `casing_eject_for_scales_velocity_only`.
- **Nameplate remote shield pool (#552)**: pure
  `pub fn nameplate_label_with_shield(id: u16, hp: u8, shield: u8, bucket:
  u32) -> String` in `hud.rs` returns `#{id}  {hp}+{shield}  {bucket}m`
  (e.g. `#3  87+50  25m`) when `shield > 0`, and with shield 0 returns the
  exact existing `nameplate_label(id, hp, bucket)` string
  (`#{id}  {hp}  {bucket}m`); `nameplate_label` and its tests are
  unchanged. `NAMEPLATE_WIDTH_PX` widened 120 -> 136 so the longer
  shielded label still fits on one line. `NameplateCandidate`,
  `NameplatePlacement` and `NameplateTextCache` gained `shield: u8`;
  `update_nameplates` reads `remotes.shield.get(&id).copied().unwrap_or(0)`,
  adds `shield != p.shield` to the text-cache invalidation (no per-frame
  `format!` unless id/health/shield/bucket changed), renders via
  `nameplate_label_with_shield`, and stores `shield` back into the cache.
  Module and function docs updated; test
  `nameplate_label_with_shield_formats_sum_only_when_positive`.
- **Controls F5 wireframe line (#557)**: `controls_lines` in `menu.rs`
  in-game keys line now reads `In-game keys: F2 quality / F3 AA / F4 CAS /
  F5 wireframe / F6 fog / F10 HUD / F11 fullscreen` (F5 wireframe added
  between F4 CAS and F6 fog); the doc comment lists F5 wireframe among the
  fixed in-game hotkeys. `controls_lines_lists_every_binding` adds the
  F5/wireframe tokens; `controls_lines_document_wheel_and_graphics_hotkeys`
  pins the exact line and the F4 CAS < F5 wireframe < F6 fog order while
  keeping the F2/F3/F4/F6/F10/F11 tokens; other controls tests unchanged.
- **HUD help overlay graphics/audio line (#558)**: `help_overlay_text` in
  `hud.rs` now returns five lines (seven since #1124, which adds two fixed
  gamepad lines before the still-final gfx line; line 3's pointer prefix
  notes `(or pad A)` since #1139); the appended fifth line is exactly
  `gfx: F2 quality  F3 AA  F4 CAS  F5 wireframe  F6 fog  F7 mute  F8 audio
  debug` (double spaces between entries, matching the utility-key line).
  The existing four lines, rebindable placeholders and the
  `F10: HUD  F11: fullscreen  F12: screenshot` order are unchanged;
  module and function docs mention the F2-F8 graphics/audio hotkeys. Test
  `help_text_mentions_fullscreen_key` extended: five lines, no `\r`, final
  line starts with `gfx: F2 quality` and lists F2-F8 in order, the
  F10/F11/F12 line does not contain `F2 quality`, custom bindings keep the
  five-line layout and exact `gfx:` suffix, and existing tokens (F1 debug,
  H help, hold Tab, F10/F11/F12) stay intact.
- **Controls F7 mute / F8 audio debug line (#559)**: `controls_lines` in
  `menu.rs` in-game keys line now reads `In-game keys: F2 quality / F3 AA /
  F4 CAS / F5 wireframe / F6 fog / F7 mute / F8 audio debug / F10 HUD /
  F11 fullscreen` (F7 mute and F8 audio debug added between F6 fog and
  F10 HUD); the doc comment lists F7 mute and F8 audio debug among the
  fixed in-game hotkeys. `controls_lines_lists_every_binding` adds the
  F7/mute/F8/audio debug tokens; `controls_lines_document_wheel_and_graphics_hotkeys`
  pins the exact line and the order F4 CAS < F5 wireframe < F6 fog <
  F7 mute < F8 audio debug < F10 HUD < F11 fullscreen while keeping the
  F2/F3/F4/F5/F6/F10/F11 assertions; other controls tests unchanged.
- **Loot pickup prompt weapon stats (#562)**: new pure
  `pub fn loot_pickup_prompt(def: &shared::data::WeaponDef) -> String` in
  `game.rs` returns `[E] Pick up {name} ({mag} mag, {dmg:.0} dmg)` where
  total damage per shot is `damage * pellets.max(1)`; the name is trimmed
  with the trimmed weapon id as fallback when empty, non-finite,
  non-positive (including -0.0) damage becomes 0, and an overflowing
  product falls back to 0 so the prompt never prints `inf`/`NaN`.
  Single-line, ASCII, deterministic. The local interact prompt builder in
  `fixed_tick` now calls `loot_pickup_prompt(&local.weapon_def(wid))`
  (nearest-loot selection, distance check and `can_interact` unchanged);
  module docs updated. Test `loot_pickup_prompt_formats_mag_and_total_damage`
  covers rounding, pellet products, trimmed/blank names, zero pellets,
  negative/NaN/infinite/overflow damage and every catalog weapon.
- **Settings hotkey hints F2-F8 (#563)**: public
  `settings_hotkeys_hint() -> &'static str` in `menu.rs` returns
  `F2 preset / F3 AA / F4 CAS / F5 wireframe / F6 fog / F7 mute / F8 audio
  debug` in key order. New pure `settings_header_line(quality, persisted)`
  used by `update_menu_texts` makes all three header branches testable:
  `(Some(q), None)` shows the state line plus a second line
  `({settings_hotkeys_hint()} also work in game)`; `(None, _)` shows
  `Quality: F2 cycle preset, F3 cycle AA` plus the same hotkey second line;
  `(Some(q), Some(p))` keeps the unchanged live-state header. The static
  Settings footer label becomes `Changes save automatically | In-game:
  {settings_hotkeys_hint()}`. Module docs mention the F2-F8 graphics/audio
  hotkeys. Tests `settings_hotkeys_hint_lists_f2_to_f8_in_order` and
  `settings_header_hint_lists_f2_to_f8_in_each_fallback_branch` pin the
  hint string, key order, single-line ASCII output and each header branch.
- **F7/F8 audio toggle toast (#565)**: `AUDIO_TOAST_S = 1.2` and
  `AUDIO_TOAST_FADE_S = 0.4` in `audio.rs`, with pure
  `pub fn mute_toast_line(muted: bool) -> String` returning `AUDIO MUTED`
  / `AUDIO ON`, `pub fn gizmos_toast_line(on: bool) -> String` returning
  `AUDIO DEBUG ON` / `AUDIO DEBUG OFF`, and
  `pub fn audio_toast_alpha(timer) -> f32` returning 0.0 for non-finite or
  non-positive timers and `(timer / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0)`
  otherwise (full opacity until the 0.4 s tail, then linear fade).
  `AudioToast { timer, text }` resource plus private `AudioToastText`
  marker; Startup `spawn_audio_toast` spawns one pooled, initially hidden
  bottom-centre text node (18 px white with `TextShadow`, centred,
  absolute bottom 104 px above the 72 px screenshot toast, `Name`
  "AudioToast"). `audio_keys` takes `mut toast: Option<ResMut<AudioToast>>`
  and each F7/F8 press still toggles mute/gizmo debug unchanged and arms
  the toast text and `AUDIO_TOAST_S` timer. The chained
  `update_audio_toast` ages the timer (finite positive `dt` guard,
  non-finite timer -> 0.0), applies alpha via `TextColor`, updates text
  only when changed and hides at zero. `install` adds the resource,
  Startup `(spawn_audio_listener, spawn_audio_toast)` and Update
  `(audio_keys, update_audio_toast).chain()`. Module docs updated; tests
  `audio_toast_lines_and_alpha` and `audio_keys_toggles_and_arms_toast`.
- **Per-weapon muzzle smoke size scaling (#567)**: `vfx.rs` gains pure
  `pub fn muzzle_smoke_scale(weapon_id: &str) -> f32` mapping sniper 1.35,
  shotgun 1.3, lmg 1.15, smg 0.8, and rifle 1.0 (also the fallback for
  unknown/empty ids), always finite in [0.5, 1.5]. `VfxEvent::MuzzleSmoke`
  gains `size_scale: f32`; legacy `VfxQueue::muzzle_smoke(pos)` still
  pushes `size_scale: 1.0` (kept for compatibility and tests, with
  `#[allow(dead_code)]`), while new
  `VfxQueue::muzzle_smoke_for(pos, weapon_id)` pushes
  `muzzle_smoke_scale(weapon_id)`. `emit_muzzle_smoke` sanitizes
  non-finite values to 1.0 and clamps finite values to [0.5, 1.5], then
  emits `base_size * MUZZLE_SMOKE_INITIAL_SIZE_SCALE * scale`; life, rise,
  drift and spin are unchanged, and it is still exactly one wisp per local
  shot, never density-scaled. The local fire path in `game.rs` now calls
  `vfx_q.muzzle_smoke_for(muzzle_smoke_pos(origin, casing_off, dir),
  &local.weapon.id)`. Module and event docs updated; tests
  `muzzle_smoke_scale_per_weapon_and_catalog`,
  `muzzle_smoke_for_records_weapon_scale` and updated
  `muzzle_smoke_event_queues_one_wisp_with_pos`.
- **Debug overlay audio state line (#569)**: `hud.rs` gains pure
  `pub fn debug_audio_line(muted: bool, debug_gizmos: bool) -> String`
  returning `audio mute {on|off} gizmos {on|off}` (`mute on` = F7 master
  mute active/all buses silent, `gizmos on` = F8 audio debug rings drawn),
  and pure
  `pub fn debug_audio_status(muted: Option<bool>, debug_gizmos: Option<bool>) -> Option<String>`
  returning `None` when both are `None`, otherwise
  `Some(debug_audio_line(muted.unwrap_or(false), debug_gizmos.unwrap_or(false)))`.
  `update_hud` gains optional `Res<audio::AudioSettings>` /
  `Res<audio::AudioStats>` params (existing `allow` for too many
  arguments/type complexity covers them) and appends the status line after
  the gfx line in the debug text builder; all existing debug lines are
  unchanged. Module docs updated; tests
  `debug_audio_line_formats_all_fields`,
  `debug_audio_status_handles_missing_resources` and
  `debug_overlay_lines_are_single_line_and_non_empty`.
- **Per-weapon impact burst scaling (#570)**: `vfx.rs` gains pure
  `pub fn impact_burst_scale(weapon_id: &str) -> f32` (placed after
  `muzzle_smoke_scale`) mapping sniper 1.4, shotgun 1.3, lmg 1.15, smg 0.8
  and 1.0 for rifle/unknown/empty ids, always finite in [0.5, 1.5]; and
  pure `pub fn sanitize_impact_scale(size_scale: f32) -> f32` returning 1.0
  for non-finite input and `size_scale.clamp(0.5, 1.5)` otherwise.
  `VfxEvent::ImpactBurst` gains `size_scale: f32`; legacy
  `VfxQueue::impact_burst(pos, on_player)` still pushes `size_scale: 1.0`
  and sets `last_impact` (kept for the unchanged remote-fire call
  `vfx_q.impact_burst(end, false)`, so no `dead_code` allow is needed),
  while new `VfxQueue::impact_burst_for(pos, on_player, weapon_id)` pushes
  `impact_burst_scale(weapon_id)` and sets `last_impact`. `emit_event`'s
  ImpactBurst arm sanitizes the scale and emits the impact chips with
  speed `2.6 * scale` and chip size scaled by `scale`; the dust puff is
  unchanged (count 3, speed 0.8, size scale 1.0) and chip/dust counts stay
  `vfx_density`-scaled via `scaled_count`. `emit_burst` gains a trailing
  `size_scale: f32` param (sanitized inside, size
  `base_size * scale * state.range(0.7, 1.5)`) with
  `#[allow(clippy::too_many_arguments)]`; every other call site passes
  1.0. The local fire path in `game.rs` now calls
  `vfx_q.impact_burst_for(end, remote_hit, &local.weapon.id)`. Module
  header gains an "Impact bursts" paragraph and event docs are updated;
  tests `impact_burst_scale_per_weapon_and_catalog`,
  `impact_burst_for_records_weapon_scale` and
  `sanitize_impact_scale_clamps_and_falls_back`.
- **Per-weapon loot beacon beam scaling (#573)**: `loot_visual.rs` gains
  pure `pub fn loot_beam_weapon_scale(weapon_id: &str) -> Vec3`: sniper
  (1.15, 1.35, 1.15), lmg (1.1, 1.2, 1.1), shotgun (1.15, 1.1, 1.15),
  smg (0.9, 0.85, 0.9), rifle/unknown/empty `Vec3::ONE`; x/z widen the
  beam cross-section and y stretches height, each component finite in
  [0.8, 1.4]. `pub fn loot_beam_center_y_for(anchor_y, weapon_id)` treats
  a non-finite anchor as 0.0 and returns `anchor + LOOT_HOVER_Y +
  LOOT_BEAM_BASE_ABOVE_HOVER_M + LOOT_BEAM_HEIGHT_M * 0.5 *
  scale.y`, keeping the beam base just above the crate; legacy
  `loot_beam_center_y(anchor_y)` delegates with "rifle" and is marked
  `#[allow(dead_code)]` (kept for compatibility/tests).
  `pub fn loot_beam_scale_for(weapon_id, highlighted, t)` returns
  `loot_highlight_beam_scale_at(highlighted, t) *
  loot_beam_weapon_scale(weapon_id)`, so the highlight widening (1.6x)
  and breathe multiply on top of the weapon base scale.
  `update_loot_visuals` uses `loot_beam_center_y_for(anchor.y,
  &item.weapon_id)` for beam translation and `loot_beam_scale_for(
  &item.weapon_id, nearest == Some(i), t)` for beam scale; rotation and
  material swap are unchanged. Module docs and `loot_beam_center_y` docs
  updated; tests `loot_beam_weapon_scale_per_weapon_and_catalog`,
  `loot_beam_center_y_for_scales_with_weapon_height`,
  `loot_beam_scale_for_combines_weapon_and_highlight`.
- **Zone wall warm danger tint outside (#575)**: `zone_fx.rs` gains
  `pub const ZONE_WALL_DANGER_TINT_RGB: [f32; 3] = [3.6, 0.75, 0.28]`,
  an HDR linear RGB multiplier on the wall material base colour while
  outside (`ZONE_WALL_RGB * tint` = (0.90, 0.41, 0.28) linear), plus pure
  `pub fn wall_tint_rgb(outside: bool) -> [f32; 3]` (tint outside,
  `[1.0, 1.0, 1.0]` inside) and pure
  `pub fn wall_base_color(outside: bool, alpha: f32) -> Color`
  (`Color::linear_rgba(tint.r, tint.g, tint.b, alpha)`; non-finite alpha
  -> 1.0, finite clamped `0.0..=1.0`). `update_zone_wall` computes
  `want = scale.map(|_| wall_base_color(outside, alpha))` once before the
  loop and updates `mat.base_color` only when shown and different; the old
  `Color::srgba(1.0, 1.0, 1.0, alpha)` is gone. Inside neutral white
  renders identically to the previous colour; alpha pulse/breath
  (`wall_shimmer_alpha`), geometry, winding, material flags and visibility
  are unchanged. Module "Look"/"Danger pulse" docs and `update_zone_wall`
  docs updated; tests `wall_tint_rgb_neutral_inside_and_warm_outside` and
  `wall_base_color_applies_tint_and_alpha_guards`.
- **Enemy-target crosshair tint (#576)**: `hud.rs` gains
  `pub const CROSSHAIR_TARGET_RADIUS_M: f32 = 0.55`, private
  `CROSS_TARGET_COLOR = Color::srgba(1.0, 0.28, 0.22, 0.95)`, pure
  `pub fn aim_direction(yaw, pitch) -> Vec3` mirroring `game::aim_dir`
  (non-finite -> `Vec3::NEG_Z`, finite -> finite unit vector), pure
  `pub fn crosshair_hits_target(origin, aim_dir, range, world_clip,
  center) -> bool` (normalizes aim, rejects non-finite/zero aim,
  non-positive/non-finite range, requires `0 < along < range` and
  `along <= world_clip` with finite `world_clip` clamped `0..=range` and
  non-finite `world_clip` treated as no world hit, perpendicular distance
  below 0.55 m), and pure
  `pub fn crosshair_color(reloading, hit, killed, on_enemy) -> Color`
  with precedence reload dim > hit white / kill red-orange flash >
  enemy-target red `CROSS_TARGET_COLOR` > normal white `CROSS_COLOR`.
  `update_hud` computes `on_enemy` only when `cross_show &&
  local.reloading <= 0.0 && !show_hit` (no allocation), using
  `local.state.eye_pos()`, `aim_direction(cam.yaw, cam.pitch)`,
  `local.weapon.range_m`, world clip via
  `world.grid.raycast(...).map(|h| origin.distance(h.point)).unwrap_or(range)`,
  `net.server_now_estimate()`, `crate::game::INTERP_DELAY_S`, skipping own
  `net.player_id` and dead/unsampled remotes, target centre
  `p + Vec3::new(0.0, 0.9, 0.0)`. Module docs and crosshair comment
  updated; tests `crosshair_hits_target_detects_centered_and_edge_enemies`,
  `crosshair_hits_target_respects_world_occlusion`,
  `crosshair_hits_target_guards_non_finite_and_degenerate`,
  `aim_direction_matches_fire_path_and_guards` and
  `crosshair_color_priority_reload_hit_target_normal`.
- **Attached grapple anchor marker (#578)**: `grapple_aim.rs` gains a
  second pooled entity `pub struct GrappleAnchorMarker` (named
  `GrappleAnchorMarker`) shown while the grapple is attached.
  `pub const GRAPPLE_ANCHOR_MARKER_SIZE_M: f32 = 0.15`,
  `pub const GRAPPLE_ANCHOR_PULSE_RATE: f32 = 3.2`, `pub const
  GRAPPLE_ANCHOR_PULSE_AMP: f32 = 0.12`, private
  `GRAPPLE_ANCHOR_SPIN_RATE = -1.2`, and cyan/ice-blue palette
  `GRAPPLE_ANCHOR_BASE_RGB = [0.45, 0.85, 1.0]`, `GRAPPLE_ANCHOR_GLOW_RGB
  = [0.78, 0.96, 1.0]`, `GRAPPLE_ANCHOR_BASE_EMISSIVE = [0.45, 1.1, 1.6]`,
  `GRAPPLE_ANCHOR_GLOW_EMISSIVE = [0.9, 1.7, 2.3]`. Pure helpers:
  `grapple_anchor_visible(lobby_state, alive, phase, anchor)` (live
  `lobby_state == 2`, alive, `GrapplePhase::Attached`, finite anchor),
  `grapple_anchor_marker_scale(t)` (sine pulse around the base size at the
  anchor rate/amp; non-finite `t` -> base size), and
  `grapple_anchor_glow(t)` (per-channel lerp base -> glow with
  `s = 0.5 + 0.5 * sin(t * GRAPPLE_ANCHOR_PULSE_RATE)`; non-finite `t` ->
  base colours). `spawn_grapple_anchor_marker` spawns one hidden
  octahedron using `build_grapple_aim_marker_mesh()`, with an additive
  unlit material from the base colours (`cull_mode: None`,
  `fog_enabled: false`, `NotShadowCaster`, `NotShadowReceiver`,
  `NoFrustumCulling`). `update_grapple_anchor` shows it at
  `grapple_aim_marker_pos(anchor, eye, GRAPPLE_AIM_OFFSET_M)` when
  `grapple_anchor_visible` holds and a camera exists, with reverse Y spin
  (`t * GRAPPLE_ANCHOR_SPIN_RATE`), scale pulse and cyan glow material
  interpolation, and hides it otherwise; it takes optional
  `LocalPlayer` and `Assets<StandardMaterial>`. `install` adds Startup
  `(spawn_grapple_aim_marker, spawn_grapple_anchor_marker)` and Update
  `(update_grapple_aim, update_grapple_anchor)`; existing aim marker
  behaviour is unchanged. Module header gains an "Attached anchor marker"
  paragraph; tests `grapple_anchor_visible_only_live_alive_attached_finite`,
  `grapple_anchor_marker_scale_pulses_bounded_and_guards`,
  `grapple_anchor_glow_pulses_cyan_and_guards` and
  `grapple_aim_marker_pos_reused_for_anchor_lift`.
- **Crosshair reload progress bar (#580)**: `hud.rs` gains
  `pub const RELOAD_BAR_WIDTH_PX: f32 = 46.0`, private
  `RELOAD_BAR_HEIGHT_PX = 4.0`, private `RELOAD_BAR_OFFSET_Y_PX = 24.0`,
  amber fill `pub const RELOAD_BAR_COLOR: Color = Color::srgba(1.0, 0.78,
  0.32, 0.95)` and private dark backdrop
  `RELOAD_BAR_BACKDROP_COLOR: Color = Color::srgba(0.04, 0.05, 0.07,
  0.55)`. Components `ReloadBarRoot`/`ReloadBarFill` back one pre-spawned
  pooled bar: entity `HudReloadBar` (hidden root child of `HudCrosshair`,
  dark backdrop) and entity `HudReloadBarFill` (amber fill child). Pure
  `pub fn reload_progress(reloading, reload_s) -> f32` returns 0.0 when
  `reloading <= 0` or non-finite, 1.0 when reloading with non-finite or
  non-positive `reload_s`, else `(1.0 - reloading / reload_s).clamp(0.0,
  1.0)`; pure `pub fn reload_bar_visible(live, alive, reloading, reload_s,
  menu_open, hud_hidden) -> bool` requires live, alive, no open menu, HUD
  not hidden and finite positive `reloading` and `reload_s`. The
  `update_reload_bar` Update system (optional `Res<LocalPlayer>`,
  `MenuState` and `HudState`; disjoint `With<ReloadBarRoot>,
  Without<ReloadBarFill>` / inverse queries) toggles root visibility and
  sets fill width to `Val::Percent(progress * 100.0)`; `install` registers
  it as `update_reload_bar.after(update_hud)` alongside `update_hud`,
  `update_nameplates` and `update_resume_hint`. Module docs gain a reload
  progress bar bullet; tests `reload_progress_reports_fraction_and_guards`,
  `reload_bar_visible_gates_and_guards` and
  `reload_bar_constants_and_colors`.
- **Per-mote ambient colour temperature (#582)**: `ambient_fx.rs` gains
  `pub const MOTE_COOL_RGB: [f32; 3] = [0.82, 0.93, 1.0]` (pale
  blue-white) and `pub const MOTE_WARM_RGB: [f32; 3] = [1.0, 0.95, 0.78]`
  (sunlit gold); `MOTE_RGB = [1.0, 0.95, 0.80]` is unchanged as the warm
  reference anchor (annotated `#[allow(dead_code)]`, checked by tests).
  Pure `pub fn mote_color(index: usize) -> [f32; 3]` computes
  `s = hash_unit(index, 0xC0_1D_7A_11)` (salt const inside the fn) and
  linearly interpolates each channel from cool to warm, so every mote has
  a fixed, deterministic, finite tint bounded by the endpoints.
  `build_motes_mesh` writes `mote_color(index)` RGB per cube vertex with
  the existing `mote_alpha`; `update_motes` precomputes
  `let tints: [[f32; 3]; MOTE_COUNT] = std::array::from_fn(mote_color);`
  once per frame and writes per-mote RGB with the existing fade x twinkle
  alpha (position/alpha/twinkle logic unchanged). Module docs and
  build/update comments updated; tests
  `mote_color_is_bounded_varied_and_deterministic`,
  `mote_color_endpoints_match_constants` and the updated
  `build_motes_mesh_is_finite_and_deterministic`.
- **Per-weapon hit-pop scale (#583)**: `vfx.rs` gains pure
  `pub fn hit_pop_weapon_scale(weapon_id: &str) -> f32` (sniper 1.35,
  shotgun 1.25, lmg 1.15, smg 0.85, rifle/unknown/empty 1.0; always
  finite in `[0.5, 1.5]`). `HitPop` gains `pub size_scale: f32`, and
  `VfxEvent::HitPop { pos, killed, size_scale }` carries it. The legacy
  `VfxQueue::hit_pop(killed)` now pushes `size_scale: 1.0` (kept with
  `#[allow(dead_code)]`); new `VfxQueue::hit_pop_for(killed, weapon_id)`
  pushes `hit_pop_weapon_scale(weapon_id)`, both still reading
  `last_impact`. The scale is sanitized through the existing
  `sanitize_impact_scale` (non-finite -> 1.0, clamp `0.5..=1.5`) in
  `emit_event`, stored sanitized by `fire_hit_pop(pool, pos, killed,
  size_scale)` into the 4-slot pool (setup seeds 1.0), and the update loop
  multiplies `hit_pop_scale(killed, t)` by the sanitized pool scale; the
  emit arm scales spark speed to `hit_pop_spark_speed(killed) * scale` and
  spark size through `emit_burst`'s trailing `size_scale` parameter.
  Hit/kill curve helpers, lifetimes, spin rates and density-scaled counts
  are unchanged; `game.rs` HitConfirm handling calls
  `vfx_q.hit_pop_for(killed, &local.weapon.id)`. Module header and
  `fire_hit_pop` docs updated; tests
  `hit_pop_weapon_scale_per_weapon_and_catalog`,
  `hit_pop_for_records_weapon_scale` and
  `hit_pop_scaled_curve_stays_finite_and_bounded_for_bad_scales`.
- **Per-weapon scorch decal scale (#585)**: `vfx.rs` gains pure
  `pub fn decal_weapon_scale(weapon_id: &str) -> f32` (sniper 1.35,
  shotgun 1.3, lmg 1.15, smg 0.85, rifle/unknown/empty 1.0; always finite
  in `[0.5, 1.5]`). `VfxEvent::ImpactDecal { pos, normal, size_scale }`
  carries the scale. The legacy `VfxQueue::impact_decal(pos, normal)` keeps
  its signature and pushes `size_scale: 1.0`; new
  `VfxQueue::impact_decal_for(pos, normal, weapon_id)` pushes
  `decal_weapon_scale(weapon_id)`. `emit_event` destructures `size_scale`
  and passes it to `place_decal`, which sanitizes it through
  `sanitize_impact_scale` (non-finite -> 1.0, clamp `0.5..=1.5`) and uses
  `size = decal_size(jitter01) * scale`, storing `base_scale = size`; fade
  shrink, spin, jitter, draw order, one decal per world hit and
  non-density scaling are unchanged. `game.rs` local fire world-hit path
  calls `vfx_q.impact_decal_for(hit.point, hit.normal, &local.weapon.id)`
  while the remote-fire legacy `impact_decal` call stays unchanged
  (neutral 1.0). Module docs updated; tests
  `decal_weapon_scale_per_weapon_and_catalog`,
  `impact_decal_for_records_weapon_scale`,
  `decal_weapon_scale_keeps_scaled_size_bounded` and the updated
  `impact_decal_queues_one_event_with_pos_and_normal`.
- **Graphics hotkey confirmation toast (#586)**: `render.rs` gains
  `pub const RENDER_TOAST_S: f32 = 1.2`, `pub const RENDER_TOAST_FADE_S:
  f32 = 0.4` and `pub const RENDER_TOAST_BOTTOM_PX: f32 = 136.0`, plus pure
  helpers `quality_toast_line(preset)` (`QUALITY LOW`/`MEDIUM`/`HIGH`),
  `aa_toast_line(mode)` (`AA OFF`/`FSR1`/`SMAA`/`TAA`/`FXAA`),
  `cas_toast_line(on)` (`CAS ON`/`CAS OFF`), `wireframe_toast_line(on)`
  (`WIREFRAME ON`/`WIREFRAME OFF`), `fog_toast_line(idx)` (`FOG PRESET`/
  `FOG CLEAR`/`FOG DENSE`, wrapping modulo `FOG_CYCLE_LEN`) and
  `render_toast_alpha(timer)` (non-finite or `<= 0` -> 0, else
  `(timer / RENDER_TOAST_FADE_S).clamp(0.0, 1.0)`). Resource
  `RenderToast { timer, text }` and marker `RenderToastText` back one
  pooled node: Startup `spawn_render_toast` spawns a single hidden
  bottom-centre UI text node named `RenderToast` at bottom
  `RENDER_TOAST_BOTTOM_PX` (above the audio toast at 104 px and the
  screenshot toast at 72 px), 18 px white with a `TextShadow`.
  `update_render_toast` mirrors `update_audio_toast` (fades alpha, hides
  and clears the timer at zero). `handle_keys` takes
  `mut toast: Option<ResMut<RenderToast>>` and arms the toast text/timer
  after each F2-F6 mutation and log; `install` calls
  `init_resource::<RenderToast>()`, adds `spawn_render_toast` to the
  chained Startup tuple and registers
  `update_render_toast.after(handle_keys)` in Update. Module docs updated;
  tests `render_toast_line_helpers_format_all_values`,
  `render_toast_alpha_fades_and_guards` and
  `handle_keys_arms_render_toast_and_keeps_settings`.
- **Sun-disc warm tint pulse (#587)**: `sky.rs` gains
  `pub const SUN_TINT_NEUTRAL_RGB: [f32; 3] = [1.0, 1.0, 1.0]` and
  `pub const SUN_TINT_WARM_RGB: [f32; 3] = [1.06, 1.0, 0.86]`, plus pure
  `pub fn sun_pulse_tint(t: f32) -> [f32; 3]`: with
  `s = 0.5 + 0.5 * sin(t * SUN_PULSE_RATE)` it lerps each channel from
  neutral to warm in sync with `sun_pulse_scale`; non-finite `t` returns
  neutral, and finite results stay bounded with `r >= g >= b`.
  `pulse_sun_disc` now also writes the sun material `base_color` as
  `Color::linear_rgba(tint[0], tint[1], tint[2], 1.0)` via
  `Option<ResMut<Assets<StandardMaterial>>>` and a
  `MeshMaterial3d<StandardMaterial>` query (only when changed). The sun
  material spawns with an explicit neutral rest colour (visually identical
  to the previous white) and baked vertex core/halo colours are untouched.
  `pulse_sun_disc` doc and module docs updated; tests
  `sun_pulse_tint_warms_at_crest_and_cools_at_trough` and
  `sun_pulse_tint_syncs_with_scale_pulse`.
- **Reload bar completion fill colour (#588)**: `hud.rs` gains
  `pub const RELOAD_BAR_DONE_COLOR: Color = Color::srgba(1.0, 0.95, 0.72,
  1.0);` next to `RELOAD_BAR_COLOR`, plus pure
  `pub fn reload_bar_fill_color(progress: f32) -> Color` that per-channel
  sRGB-lerps from `RELOAD_BAR_COLOR` (progress 0) to
  `RELOAD_BAR_DONE_COLOR` (progress 1); non-finite `progress` -> start
  colour, finite progress clamped `0..=1`. `update_reload_bar` queries
  `(&mut Node, &mut BackgroundColor)` on the fill (via the documented
  `ReloadBarFillQuery` type alias) and sets
  `bg.0 = reload_bar_fill_color(progress)`; hidden frames reset progress
  to 0.0 (start amber). Module docs, component doc and spawn comment
  updated; tests `reload_bar_fill_color_brightens_toward_completion` and
  `reload_bar_done_color_is_finite_and_distinct`.
- **Equip toast weapon tint (#589)**: `hud.rs` gains pure
  `pub fn equip_toast_color(weapon_id: &str, alpha: f32) -> Color`: it
  takes the sRGB base triple from `crate::game::tracer_tint(weapon_id).base`
  and returns `Color::srgba(base[0], base[1], base[2], a)` where non-finite
  `alpha` collapses to 0.0 and finite `alpha` clamps `0.0..=1.0` (output
  always finite). Unknown/empty ids fall back to the rifle amber tint
  (`[1.0, 0.85, 0.40]`): sniper pale cyan, shotgun orange, SMG yellow,
  LMG red-orange. The `update_hud` equip-toast loop now sets the text
  colour through
  `equip_toast_color(&local.weapon.id, equip_toast_alpha(hud.equip_toast_timer, EQUIP_TOAST_S))`
  instead of a fixed warm gold, with the same timer, fade, line text and
  pooling; module docs and the update comment updated; tests
  `equip_toast_color_matches_weapon_tracer_tint_and_alpha_guards` and
  `equip_toast_color_fades_with_equip_toast_alpha`.
- **Per-weapon casing size scale (#591)**: `vfx.rs` gains pure
  `pub fn casing_size_scale(weapon_id: &str) -> f32` next to
  `casing_eject_for` (sniper 1.35, shotgun 1.3, lmg 1.15, smg 0.85,
  rifle/unknown/empty 1.0; always finite in `[0.5, 1.5]`).
  `VfxEvent::Casing { pos, vel, size_scale }` carries the per-weapon casing
  mesh-size multiplier (sanitized at emit, 1.0 legacy neutral). The legacy
  `VfxQueue::casing(pos, vel)` keeps its signature and pushes
  `size_scale: 1.0` (kept with `#[allow(dead_code)]`, matching `hit_pop`/
  `muzzle_smoke`); new `VfxQueue::casing_for(pos, vel, weapon_id)` pushes
  `casing_size_scale(weapon_id)`. `emit_event` destructures `size_scale`,
  sanitizes it through `sanitize_impact_scale` (non-finite -> 1.0, clamp
  `0.5..=1.5`) and passes it to `emit_casing(..., size_scale)`, which
  sanitizes at entry and emits `base_size * scale` (0.03 m base);
  `CASING_LIFETIME_S`, `CASING_SPIN`, one casing per shot and
  non-density scaling are unchanged. `game.rs` local fire path calls
  `vfx_q.casing_for(origin + casing_off, casing_vel, &local.weapon.id)`.
  Module docs updated; tests `casing_size_scale_per_weapon_and_catalog`,
  `casing_for_records_weapon_size_scale`,
  `casing_size_scale_keeps_scaled_size_bounded` and the updated
  `casing_event_queues_one_event_with_pos_and_vel`.
- **Settings live-state header (#593)**: `menu.rs` gains pure
  `pub fn settings_live_hotkey_line(q: &QualitySettings) -> String`
  returning `CAS {on|off} | wireframe {on|off} | fog {preset|clear|dense}`,
  with `q.fog_density_idx` wrapping modulo `crate::render::FOG_CYCLE_LEN`
  (0 preset, 1 clear, else dense). `settings_header_line`'s live branch
  `(Some(q), Some(p))` appends ` | {settings_live_hotkey_line(q)}` after
  the `Quality {..} | AA {..} | scale {:.2} | {w}x{h}
  {fullscreen|windowed}` prefix so the header stays single-line; both
  fallback branches `(Some(q), None)` and `(None, _)` are byte-identical
  (hotkey hint on a second line). Module docs and the
  `settings_header_line` doc comment updated; tests
  `settings_live_hotkey_line_reflects_toggles_and_fog_wrap` and
  `settings_header_line_live_branch_includes_hotkey_state`.
- **Loot highlight hover lift (#595)**: `loot_visual.rs` gains
  `pub const LOOT_HIGHLIGHT_LIFT_M: f32 = 0.04` and pure
  `pub fn loot_highlight_lift(highlighted: bool, t: f32) -> f32`:
  non-highlighted slots return exactly 0.0; the highlighted slot returns
  `LOOT_HIGHLIGHT_LIFT_M * (1.0 + loot_highlight_pulse(t) / LOOT_HIGHLIGHT_PULSE_AMP)`
  (0..=2 * LIFT, i.e. 0..0.08 m, same sine phase as the highlight scale
  pulse); non-finite `t` drops the pulse and yields the static
  `LOOT_HIGHLIGHT_LIFT_M` (always finite, non-negative, deterministic).
  `update_loot_visuals` derives a shared `highlighted = nearest == Some(i)`
  and `lift = loot_highlight_lift(highlighted, t)` per slot, adds `lift`
  to the crate translation Y and to the beam centre Y from
  `loot_beam_center_y_for(...)`, and passes `highlighted` to
  `loot_highlight_scale_at` and `loot_beam_scale_for`. Non-highlighted
  slots keep lift 0.0 (translations bit-identical); the beam still
  ignores the crate's `loot_bob` (only the shared highlight lift moves
  both together). Module docs and the `loot_beam_center_y_for` /
  `loot_highlight_scale_at` doc comments updated; tests
  `loot_highlight_lift_rises_only_for_highlighted_slot` and
  `loot_highlight_lift_syncs_with_scale_pulse`.
- **Per-weapon viewmodel walk-bob scale (#597)**: `game.rs` gains pure
  `pub fn viewmodel_bob_scale(weapon_id: &str) -> f32`: sniper 0.75
  (steadiest), lmg 0.85, shotgun 0.9, smg 1.15 (liveliest), rifle 1.0 and
  fallback for unknown/empty ids, always finite in `[0.5, 1.5]`. Pure
  `pub fn viewmodel_bob_offsets(bob_phase: f32, speed: f32, weapon_id: &str)
  -> (f32, f32)` returns `(0.0, 0.0)` for non-finite phase, treats
  non-finite speed as 0.0, computes `amt = (speed / 7.0).clamp(0.0, 1.0)`
  and `scale = viewmodel_bob_scale(weapon_id)`, and returns
  `(sin(bob_phase) * 0.008 * amt * scale, sin(bob_phase * 2.0) * 0.012 *
  amt * scale)` (always finite and bounded). `update_viewmodel` calls
  `viewmodel_bob_offsets(local.bob_phase, speed, &local.weapon.id)` in
  place of the inline bob_x/bob_y lines, keeping `bob_amt` for `idle_sway`
  and the remaining camera bob, sprint pose, reload/switch/dry-fire and
  sway/lag terms; the rest of the base expression is otherwise unchanged,
  so idle sway, sprint pose and the shared camera bob stay weapon-neutral.
  Module docs updated; tests
  `viewmodel_bob_scale_per_weapon_and_catalog` and
  `viewmodel_bob_offsets_scale_with_weapon_and_guard`.
- **Reload-complete bar flash (#599)**: `hud.rs` gains
  `pub const RELOAD_COMPLETE_FLASH_S: f32 = 0.18` next to
  `RELOAD_BAR_DONE_COLOR`, plus three pure helpers: `pub fn
  reload_completed_edge(was_visible, live, alive, reloading, menu_open,
  hud_hidden) -> bool` = `was_visible && live && alive && !menu_open &&
  !hud_hidden && (!reloading.is_finite() || reloading <= 0.0)`; `pub fn
  reload_flash_alpha(timer) -> f32` returns 0.0 for non-finite or
  non-positive timers, else `(timer / RELOAD_COMPLETE_FLASH_S).clamp(0.0,
  1.0)`; `pub fn reload_flash_color(timer) -> Color` keeps the
  `RELOAD_BAR_DONE_COLOR` RGB with alpha scaled by `reload_flash_alpha`.
  `HudState` gained private `reload_flash_timer: f32` (default 0.0) and
  `reload_was_visible: bool` (default false). `update_reload_bar` now
  takes `time: Res<Time>` first and `mut hud: Option<ResMut<HudState>>`,
  reads `hud_hidden` before the mutable borrow, arms the timer on the
  completion edge, decays it by `time.delta_secs()` with finite guards,
  stores the previous visibility, shows the bar while `visible || flash >
  0.0`, snaps the fill to 100% during the flash and uses the fading done
  colour on flash-only frames while live progress lerp still takes
  precedence during reloading; hidden frames reset to 0% start amber.
  Menus, F10, death and non-live clear `reload_was_visible` so they never
  arm a flash. Module and `update_reload_bar` docs updated; tests
  `reload_completed_edge_gates_and_guards`,
  `reload_flash_alpha_fades_and_guards` and
  `reload_flash_color_uses_done_colour_and_fades`.
- **Per-weapon tracer lifetime scaling (#600)**: `game.rs` gains pure
  `pub fn sanitize_tracer_life_scale(scale: f32) -> f32` (non-finite ->
  1.0, finite clamped 0.5..=1.5) and `pub fn tracer_life_scale(weapon_id:
  &str) -> f32` (sniper 1.4, lmg 1.15, shotgun 0.9, smg 0.8, rifle and
  fallback 1.0; always finite in 0.5..=1.5), plus test-pinned
  `#[allow(dead_code)] pub fn tracer_life_s(weapon_id: &str) -> f32` =
  `TRACER_LIFE_S * tracer_life_scale(weapon_id)`. `Tracer` gained
  `pub life_scale: f32` (pool init 1.0); `LocalPlayer.pending_tracers` is
  now `Vec<(Vec3, Vec3, f32, f32)>` as `(from, to, width_scale,
  life_scale)`, and the local fire path, the remote fire path and the
  `vfx.rs` `BR_TEST_VFX` demo/screenshot tracer stream all queue the
  shooter's `tracer_life_scale`. `update_tracers` stores the sanitised
  scale and computes `life = (TRACER_LIFE_S * tr.life_scale.max(0.5))
  .max(1e-3)` for expiry and `t01`; tint, thickness, taper and pool
  contract are unchanged. Module docs updated; tests
  `tracer_life_scale_per_weapon_and_catalog`,
  `tracer_life_s_scales_base_and_stays_positive` and
  `tracer_pool_entries_carry_life_scale`.
- **Local footstep dust parity (#601)**: `game.rs` gains
  `pub const FOOTSTEP_SPRINT_SPEED_MPS: f32 = 6.0` and pure `pub fn
  footstep_sprinting(horizontal_speed: f32) -> bool` (finite and strictly
  greater than 6.0; NaN, +-inf, negative and exactly 6.0 -> false). The
  local stride block in `fixed_tick` now emits
  `vfx_q.dust_puff(predicted.pos + Vec3::Y * 0.05,
  footstep_dust_count(sprint))` alongside `audio_q.push(cue)`, using the
  horizontal speed from `predicted.vel`; the remote footstep block now
  calls `footstep_sprinting(Vec3::new(vel.x, 0.0, vel.z).length())`
  instead of the inline `> 6.0` test (remote dust call unchanged).
  Footstep audio, landing dust and slide dust are untouched. Module docs
  updated with a footstep-dust parity paragraph; tests
  `footstep_sprinting_threshold_and_guards` and
  `footstep_dust_matches_sprint_state`.
- **HUD owned weapon slot strip (#603)**: `hud.rs` gains pure
  `pub fn weapon_slots_line(slots: &[(&str, &str, u32)], current_id:
  &str) -> String`: one segment per owned weapon in slot order, 1-based
  slot number + trimmed upper-cased weapon name (blank name falls back to
  the trimmed upper-cased id) + cached magazine `ammo`, the slot whose id
  exactly equals `current_id` wrapped in square brackets, segments joined
  by two spaces (e.g. `[1 RIFLE 30]  2 SMG 18`); an empty slice yields an
  empty string, output is single-line and deterministic. New
  `WeaponSlotsText` marker component; `HudTextRow` gained `weapon_slots:
  Option<&'w WeaponSlotsText>`; pooled `HudWeaponSlots` text node spawned
  via `child_text` (14 px, pale bluish-white) in the bottom-right
  `HudPanel` right after `AmmoSubText`, sharing panel/menu hide logic and
  the row `show = !hide_hud`. `update_hud` builds the strip only on the
  ~0.1 s refresh tick from `local.owned_weapons` + `local.ammo_by_weapon`
  (falling back to `mag_size`) and the row loop writes it only when
  changed. Module docs updated with an owned-weapon slot strip bullet;
  tests `weapon_slots_line_formats_slots_and_marks_active`,
  `weapon_slots_line_trims_names_and_falls_back_to_id` and
  `weapon_slots_line_handles_many_slots`.
- **Ammo panel reload bar heating (#605)**: `hud.rs` gains
  `AMMO_BAR_LOW_COLOR = Color::srgb(0.92, 0.28, 0.20)` and
  `AMMO_BAR_IDLE_COLOR = Color::srgb(0.55, 0.62, 0.72)` next to the reload
  bar constants, plus pure
  `pub fn ammo_bar_progress(reloading: f32, reload_s: f32, ammo: u32,
  mag_size: u32) -> f32`: when both reloading and reload_s are finite and
  positive it returns `reload_progress(reloading, reload_s)`, else the
  magazine fraction via `frac` (0.0 when `mag_size == 0`). Pure
  `pub fn ammo_bar_color(reloading: f32, reload_s: f32, low_ammo: bool,
  alive: bool, progress: f32) -> Color` returns
  `reload_bar_fill_color(progress)` during a valid active reload (warm
  amber heating to bright pale gold in sync with the crosshair bar), else
  `AMMO_BAR_LOW_COLOR` when `low_ammo && alive`, else `AMMO_BAR_IDLE_COLOR`;
  invalid/non-finite reload durations take the low/idle branch. `update_hud`
  now calls `ammo_bar_progress(...)` and `ammo_bar_color(...)` instead of
  the inline reload fraction and fixed amber colour; the fills loop and
  `ReloadFill` spawn/marker stay untouched. Module docs updated; tests
  `ammo_bar_progress_uses_reload_or_mag_fraction` and
  `ammo_bar_color_heats_during_reload_and_keeps_low_idle`.
- **Per-weapon viewmodel reload dip/roll scale (#607)**: `game.rs` gains pure
  `pub fn viewmodel_reload_scale(weapon_id: &str) -> f32`: sniper 1.25, lmg
  1.15, shotgun 1.1, smg 0.85, rifle/unknown/empty 1.0 (finite, in
  `[0.5, 1.5]`). Pure `pub fn viewmodel_reload_pose(reloading: f32,
  reload_s: f32, weapon_id: &str) -> (f32, f32)` returns
  `(reload_dip(reloading, reload_s) * scale, reload_roll(reloading,
  reload_s) * scale)` with `scale = viewmodel_reload_scale(weapon_id)`; it
  is exactly `(0.0, 0.0)` at rest or for invalid/non-finite reload values
  (dip in `0.0..=1.5`, roll in `0.0..=1.5 * RELOAD_ROLL_RAD`). `update_viewmodel`
  derives `(dip, roll)` from `viewmodel_reload_pose(local.reloading,
  local.weapon.reload_s, &local.weapon.id)` replacing the inline
  `reload_dip`/`reload_roll` calls; downstream uses and constants
  (`RELOAD_DIP_DOWN_M`, `RELOAD_DIP_BACK_M`, `RELOAD_ROLL_RAD`,
  `RELOAD_PITCH_RAD`) are unchanged. Module docs gain a viewmodel reload
  animation section; tests `viewmodel_reload_scale_per_weapon_and_catalog`
  and `viewmodel_reload_pose_scales_dip_and_roll_per_weapon`.
- **Per-weapon viewmodel switch dip/roll scale (#609)**: `game.rs` gains pure
  `pub fn viewmodel_switch_scale(weapon_id: &str) -> f32`: sniper 1.2, lmg
  1.15, shotgun 1.1, smg 0.85, rifle/unknown/empty 1.0 (finite, in
  `[0.5, 1.5]`). Pure `pub fn viewmodel_switch_pose(switch_timer: f32,
  duration: f32, weapon_id: &str) -> f32` returns `switch_dip(switch_timer,
  duration) * viewmodel_switch_scale(weapon_id)`; it is exactly `0.0` at
  rest or for invalid/non-finite timer/duration inputs, otherwise bounded
  `0.0..=1.5`. `update_viewmodel` replaces the inline
  `switch_dip(switch_timer, SWITCH_ANIM_S)` call with
  `viewmodel_switch_pose(switch_timer, SWITCH_ANIM_S, &local.weapon.id)`
  (newly equipped weapon id); downstream uses and constants
  (`SWITCH_DIP_M`, `SWITCH_BACK_M`, `SWITCH_ROLL_RAD`) are unchanged.
  Module docs gain a viewmodel switch-scaling paragraph; tests
  `viewmodel_switch_scale_per_weapon_and_catalog` and
  `viewmodel_switch_pose_scales_weight_per_weapon`.
- **Per-weapon casing tumble spin scale (#610)**: `vfx.rs` keeps
  `CASING_SPIN = Vec3::new(5.5, 3.0, 7.5)` (rad/s per axis) as the base for
  pure `pub fn casing_spin_scaled(size_scale: f32) -> Vec3`, returning
  `CASING_SPIN * sanitize_impact_scale(size_scale)` (non-finite falls back
  to 1.0, finite clamps to 0.5..=1.5, so legacy scale 1.0 returns the exact
  base spin). `emit_casing` now passes `casing_spin_scaled(scale)` as the
  spin argument of `emit_particle` (`scale` is the sanitized per-weapon
  casing `size_scale` from `casing_size_scale`: sniper 1.35, shotgun 1.3,
  lmg 1.15, smg 0.85, rifle/fallback 1.0); casing mesh size scaling,
  lifetime, ejection velocity/offset and pool recycling are unchanged. Docs
  updated on `emit_casing`, `casing_size_scale`, `CASING_SPIN` and module
  docs; tests `casing_spin_scaled_matches_base_and_per_weapon_scale`
  (per-axis ordering smg < rifle < lmg < shotgun < sniper) and
  `casing_spin_scaled_sanitizes_bad_scales`.
- **Equip toast weapon stats (#612)**: `hud.rs` gains pure
  `pub fn equip_toast_stats_line(def: &shared::data::WeaponDef) -> String`
  right after `equip_toast_line`: it formats
  `EQUIPPED  {NAME}  ({mag} MAG, {dmg:.0} DMG)`, e.g. for the catalog
  Rifle `EQUIPPED  RIFLE  (30 MAG, 25 DMG)`. The name is trimmed with the
  trimmed weapon id as fallback when blank, then upper-cased through
  `equip_toast_line`; total damage per shot is `damage * pellets.max(1)`,
  non-finite or non-positive damage becomes 0, and an overflowing product
  collapses to 0 so the line never prints NaN/inf. Single-line ASCII,
  deterministic. `update_hud`'s pooled equip-toast loop now calls
  `equip_toast_stats_line(&local.weapon)` instead of
  `equip_toast_line(&local.weapon.name)`; `equip_toast_line`,
  `equip_toast_color`, `equip_toast_alpha`, the fade timer and the
  hide/visibility logic are unchanged. Loop comment and module docs
  updated; tests `equip_toast_stats_line_formats_mag_and_total_damage` and
  `equip_toast_stats_line_matches_catalog_weapons`.
- **Per-weapon viewmodel idle sway scale (#614)**: `game.rs` gains pure
  `pub fn viewmodel_idle_scale(weapon_id: &str) -> f32`: sniper 0.75
  (steadiest), lmg 0.85, shotgun 0.9, smg 1.15 (liveliest), rifle/unknown/
  empty 1.0 (finite, in `[0.5, 1.5]`). Pure
  `pub fn viewmodel_idle_sway(t: f32, moving_amt: f32, weapon_id: &str) ->
  (f32, f32)` returns `idle_sway(t, moving_amt)` multiplied componentwise by
  `viewmodel_idle_scale(weapon_id)`
  and preserves every guard: non-finite `t` or `moving_amt` gives `(0.0,
  0.0)`, exactly zero at `t == 0.0` and at `moving_amt >= 1.0`, else bounded
  `|right_m| <= IDLE_SWAY_AMP_M * 1.5` and `|up_m| <= IDLE_SWAY_AMP_M *
  IDLE_SWAY_UP_FACTOR * 1.5`. `update_viewmodel` now calls
  `viewmodel_idle_sway(time.elapsed_secs(), bob_amt, &local.weapon.id)`
  replacing the inline `idle_sway` call; sprint poses, camera bob and sway
  constants are unchanged. Call-site comment and module docs updated; tests
  `viewmodel_idle_scale_per_weapon_and_catalog` and
  `viewmodel_idle_sway_scales_amplitude_per_weapon`.
- **Per-weapon viewmodel sprint pose scale (#616)**: `game.rs` gains pure
  `pub fn viewmodel_sprint_scale(weapon_id: &str) -> f32`: sniper 1.2
  (deepest), lmg 1.15, shotgun 1.1, smg 0.85 (shallowest), rifle/unknown/
  empty 1.0 (finite, in `[0.5, 1.5]`). Pure
  `pub fn viewmodel_sprint_pose(weight: f32, weapon_id: &str) -> f32`
  returns exactly 0.0 for non-finite `weight`, else
  `weight.clamp(0.0, 1.0) * viewmodel_sprint_scale(weapon_id)` (exact 0.0
  at rest, bounded `0.0..=1.5`). `update_viewmodel` now calls
  `viewmodel_sprint_pose(viewmodel.sprint_pose, &local.weapon.id)`
  replacing `let sp = viewmodel.sprint_pose;`; the carry dip/pull-back/cant/
  rotation branch, constants (`SPRINT_POSE_DOWN_M`, `SPRINT_POSE_BACK_M`,
  `SPRINT_POSE_ROLL_RAD`, `SPRINT_POSE_RESPONSE_PER_S`) and easing
  (`sprint_pose_target`/`sprint_pose_step`) are unchanged. Call-site
  comment and module docs updated; tests
  `viewmodel_sprint_scale_per_weapon_and_catalog` and
  `viewmodel_sprint_pose_scales_weight_per_weapon`.
- **Per-weapon viewmodel dry-fire kick scale (#618)**: `game.rs` gains pure
  `pub fn viewmodel_dry_fire_scale(weapon_id: &str) -> f32`: sniper 1.25
  (deepest), lmg 1.15, shotgun 1.1, smg 0.85 (shallowest), rifle/unknown/
  empty 1.0 (finite, in `[0.5, 1.5]`). Pure
  `pub fn viewmodel_dry_fire_offset(kick: f32, weapon_id: &str) -> (f32,
  f32)` returns `dry_fire_kick_offset(kick)` multiplied componentwise by
  `viewmodel_dry_fire_scale(weapon_id)`
  and preserves every guard: non-finite `kick` gives `(0.0, 0.0)`, `kick <=
  0` gives `(0.0, 0.0)`, `kick` clamps to `0.0..=1.0` (exact zero at rest),
  else bounded `down_m <= DRY_FIRE_DIP_M * 1.5` and `back_m <=
  DRY_FIRE_BACK_M * 1.5`. `update_viewmodel` now calls
  `viewmodel_dry_fire_offset(local.dry_fire_kick, &local.weapon.id)`
  replacing `dry_fire_kick_offset(local.dry_fire_kick)`; downstream dip/back
  terms and constants (`DRY_FIRE_DIP_M`, `DRY_FIRE_BACK_M`,
  `DRY_FIRE_KICK_DECAY_PER_S`) are unchanged. Call-site comment and module
  docs updated; tests `viewmodel_dry_fire_scale_per_weapon_and_catalog` and
  `viewmodel_dry_fire_offset_scales_per_weapon_and_guards`.
- **Per-weapon viewmodel inertia/lag scale (#620)**: `game.rs` gains pure
  `pub fn viewmodel_lag_scale(weapon_id: &str) -> f32`: sniper 1.2 (most
  trailing), lmg 1.15, shotgun 1.1, smg 0.85 (snappiest), rifle/unknown/
  empty 1.0 (finite, in `[0.5, 1.5]`). Pure
  `pub fn viewmodel_lag_offset(offset: f32, weapon_id: &str) -> f32` returns
  `0.0` for non-finite `offset`, else `offset * viewmodel_lag_scale(weapon_id)`
  (exact `0.0` at rest). Pure
  `pub fn viewmodel_sway_offsets(sway_x: f32, sway_y: f32, weapon_id: &str) ->
  (f32, f32)` passes both axes through `viewmodel_lag_offset`. `update_viewmodel`
  now scales the look-sway offsets via
  `viewmodel_sway_offsets(sway_x, sway_y, &local.weapon.id)` and the eased
  strafe/air lag offsets via `viewmodel_lag_offset` after easing; stored
  state (`sway_x`, `sway_y`, `strafe_lag`, `air_lag`), easing/target helpers
  (`sway_target`, `sway_step`, `viewmodel_strafe_lag_target`/`_step`,
  `viewmodel_air_lag_target`/`_step`) and constants are unchanged, and the
  base pose uses the scaled offsets. Call-site comment and module docs
  updated; tests `viewmodel_lag_scale_per_weapon_and_catalog`,
  `viewmodel_lag_offset_scales_and_guards`,
  `viewmodel_sway_offsets_scale_both_axes_per_weapon`.
- **Per-weapon viewmodel switch duration scale (#622)**: `game.rs` gains pure
  `pub fn viewmodel_switch_duration_scale(weapon_id: &str) -> f32`: sniper
  1.15 (slowest raise), lmg 1.1, shotgun 1.05, smg 0.85 (snappiest),
  rifle/unknown/empty 1.0 (finite, in `[0.5, 1.5]`). Pure
  `pub fn viewmodel_switch_duration(weapon_id: &str) -> f32` returns
  `SWITCH_ANIM_S * viewmodel_switch_duration_scale(weapon_id)` (rifle
  baseline 0.22 s, sniper 0.253 s, smg 0.187 s; always finite and positive).
  `next_switch_timer(current_timer, prev_weapon, now_weapon, dt)` keeps its
  signature and guards (`prev_weapon == None` initializes to 0.0, non-finite
  `dt` returns the clamped current timer, `dt.max(0.0)` decay) but now clamps
  incoming timers to and restarts on a weapon change at
  `viewmodel_switch_duration(now_weapon)` instead of `SWITCH_ANIM_S`.
  `update_viewmodel` passes `viewmodel_switch_duration(&local.weapon.id)` to
  `viewmodel_switch_pose` in place of `SWITCH_ANIM_S`; switch constants
  (`SWITCH_ANIM_S`, `SWITCH_DIP_M`, `SWITCH_BACK_M`, `SWITCH_ROLL_RAD`),
  `switch_dip` and `viewmodel_switch_scale` are unchanged. Module docs
  updated; tests `viewmodel_switch_duration_scale_per_weapon_and_catalog`,
  `viewmodel_switch_duration_scales_base_and_stays_positive`,
  `next_switch_timer_uses_weapon_duration` and the updated
  `next_switch_timer_change_restarts_full_animation`.
- **HUD resume hint alpha pulse (#624)**: `hud.rs` gains
  `pub const RESUME_HINT_RGB: [f32; 3] = [1.0, 0.88, 0.45]`,
  `pub const RESUME_HINT_PULSE_RATE: f32 = 3.0` and
  `pub const RESUME_HINT_PULSE_MIN_ALPHA: f32 = 0.65` next to
  `resume_hint_visible`, plus pure `pub fn resume_hint_alpha(t: f32) -> f32`
  (non-finite `t` -> 1.0, else `MIN + (1 - MIN) * (0.5 + 0.5 * sin(t *
  RATE))`, bounded 0.65..=1.0) and pure
  `pub fn resume_hint_color(t: f32) -> Color` =
  `Color::srgba(RESUME_HINT_RGB[0], [1], [2], resume_hint_alpha(t))`.
  `spawn_hud` now colours the pooled `ResumeHint` text node
  (`CLICK TO CAPTURE MOUSE`, 18 px) with `resume_hint_color(0.0)`.
  `update_resume_hint` gained `time: Res<Time>` and
  `Query<(&mut Visibility, &mut TextColor), With<ResumeHint>>`, computes
  `resume_hint_color(time.elapsed_secs())` once and writes it alongside the
  unchanged `resume_hint_visible` visibility rule. Module docs and the
  function doc updated; tests `resume_hint_alpha_pulses_bounded_and_guards`
  and `resume_hint_color_uses_pulse_alpha`.
- **HUD hit-confirm subline outcome colour (#626)**: `hud.rs` gains
  `pub const HIT_SUB_HIT_COLOR: Color = Color::srgb(1.0, 0.85, 0.5)` (pale
  warm gold for body-hit damage numbers) and
  `pub const HIT_SUB_KILL_COLOR: Color = Color::srgb(1.0, 0.84, 0.35)`
  (own-kill gold matching `feed_color(FeedKind::OwnKill)`), plus pure
  `pub fn hit_sub_color(killed: bool) -> Color` returning
  `HIT_SUB_KILL_COLOR` when `killed`, else `HIT_SUB_HIT_COLOR`.
  `spawn_hud` now colours the pooled `HitSubText` node with
  `hit_sub_color(false)` and `update_hud`'s `hit_sub_m.is_some()` row
  branch sets `c.0 = hit_sub_color(local.last_hit_killed)`; the centre `X`
  hit/kill colours and all other HUD logic are unchanged. Module docs
  hitmarker bullet updated; tests `hit_sub_color_splits_kill_and_hit` and
  `hit_sub_constants_are_distinct_and_finite`.
- **HUD FIGHT banner alpha pulse (#628)**: `hud.rs` gains
  `pub const FIGHT_BANNER_PULSE_MIN: f32 = 0.78` and
  `pub const FIGHT_BANNER_PULSE_RAD_PER_S: f32 = 8.0` next to
  `FIGHT_BANNER_S` / `FIGHT_BANNER_FADE_S`, plus pure
  `pub fn fight_banner_pulse_alpha(timer: f32, duration: f32, t: f32) -> f32`:
  it takes `base = fight_banner_alpha(timer, duration)`, returns 0.0 when
  `base <= 0.0` (hidden/expired/invalid), treats non-finite `t` as 0.0,
  computes `s = 0.5 + 0.5 * sin(tt * FIGHT_BANNER_PULSE_RAD_PER_S)` and
  returns `base * (FIGHT_BANNER_PULSE_MIN + (1.0 - FIGHT_BANNER_PULSE_MIN)
  * s)`, i.e. a 0.78..=1.0 breathing multiplier that never exceeds the fade
  envelope. `update_hud`'s p7 `FightBannerText` loop now passes
  `fight_banner_pulse_alpha(hud.fight_banner_timer, FIGHT_BANNER_S, t)` as
  the banner alpha instead of `fight_banner_alpha(...)`; visibility, fade
  rules, text, colour RGB and pooling are unchanged. Module docs and loop
  comment updated; tests
  `fight_banner_pulse_alpha_breathes_within_fade_envelope` and
  `fight_banner_pulse_alpha_keeps_fade_envelope_bounds`.
- **Zone wall danger tint easing (#630)**: `zone_fx.rs` gains
  `pub const ZONE_WALL_DANGER_FADE_PER_S: f32 = 4.0` next to
  `ZONE_WALL_DANGER_TINT_RGB`, plus pure
  `pub fn wall_danger_blend_step(current: f32, outside: bool, dt: f32) -> f32`
  (non-finite `current` -> 0.0, finite clamped `0.0..=1.0`; non-finite or
  non-positive `dt` returns the clamped current; target 1.0 outside else
  0.0; linear step `dt * ZONE_WALL_DANGER_FADE_PER_S`, no overshoot),
  pure `pub fn wall_tint_rgb_blend(blend: f32) -> [f32; 3]` (per-channel
  lerp from neutral white `[1.0, 1.0, 1.0]` at 0.0 to
  `ZONE_WALL_DANGER_TINT_RGB` at 1.0; non-finite -> neutral, finite
  clamped, exact endpoints) and pure
  `pub fn wall_base_color_blend(blend: f32, alpha: f32) -> Color`
  (`Color::linear_rgba` of the blended tint; non-finite alpha -> 1.0,
  finite clamped `0.0..=1.0`). `wall_tint_rgb(outside)` and
  `wall_base_color(outside, alpha)` now delegate at blend 1.0 / 0.0
  (signatures and behaviour unchanged, marked `#[allow(dead_code)]`).
  `update_zone_wall` gains `mut blend: Local<f32>`, steps
  `*blend = wall_danger_blend_step(*blend, outside, dt)` each frame from
  `time.delta_secs()` and renders via `wall_base_color_blend(*blend, alpha)`;
  alpha pulse/breath (`wall_shimmer_alpha`), visibility and geometry are
  unchanged. Module and system docs updated; tests
  `wall_danger_blend_step_eases_between_neutral_and_danger`,
  `wall_tint_rgb_blend_interpolates_neutral_to_danger` and
  `wall_base_color_blend_guards_and_delegates`.
- **Settings live-state header FOV segment (#632)**: `menu.rs` gains pure
  `pub fn settings_live_fov_text(fov_deg: f32) -> String` near
  `settings_live_hotkey_line`: finite values are clamped to
  `WORLD_FOV_MIN_DEG..=WORLD_FOV_MAX_DEG` (60..=110 deg), non-finite
  values fall back to `WORLD_FOV_DEFAULT_DEG` (75), and it returns
  `FOV {:.0} deg` (e.g. 75.0 -> `FOV 75 deg`, 72.6 -> `FOV 73 deg`).
  `settings_header_line`'s live branch `(Some(q), Some(p))` now renders
  `Quality {..} | AA {..} | scale {:.2} | {w}x{h} {fullscreen|windowed} |
  FOV N deg | CAS {on|off} | wireframe {on|off} | fog {preset|clear|dense}`,
  inserting the FOV segment between the resolution/windowed segment and
  the hotkey-state suffix; both fallback branches `(Some(q), None)` and
  `(None, _)` are byte-identical. Module docs and the
  `settings_header_line` doc comment updated; tests
  `settings_live_fov_text_clamps_and_formats` and
  `settings_header_line_live_branch_includes_fov`.
- **Equip toast alpha pulse (#634)**: `hud.rs` gains
  `pub const EQUIP_TOAST_PULSE_MIN: f32 = 0.78` and
  `pub const EQUIP_TOAST_PULSE_RAD_PER_S: f32 = 6.0` right after
  `EQUIP_TOAST_FADE_S`, plus pure
  `pub fn equip_toast_pulse_alpha(timer: f32, duration: f32, t: f32) -> f32`
  right after `equip_toast_alpha`: it takes
  `base = equip_toast_alpha(timer, duration)`, returns `0.0` when
  `base <= 0.0` (hidden/expired/invalid), treats non-finite `t` as 0.0
  (`tt`), computes `s = 0.5 + 0.5 * sin(tt * EQUIP_TOAST_PULSE_RAD_PER_S)`
  and returns `base * (EQUIP_TOAST_PULSE_MIN + (1.0 -
  EQUIP_TOAST_PULSE_MIN) * s)`, i.e. a 0.78..=1.0 breathing multiplier
  that never exceeds the fade envelope. `update_hud`'s p6 equip-toast loop
  now passes `equip_toast_pulse_alpha(hud.equip_toast_timer, EQUIP_TOAST_S,
  t)` to `equip_toast_color` in place of `equip_toast_alpha(...)`;
  visibility, hide/expiry rules, fade envelope, weapon-tinted colour, stats
  suffix text and pooling are unchanged. Module docs and loop comment
  updated; tests `equip_toast_pulse_alpha_breathes_within_fade_envelope`
  and `equip_toast_pulse_alpha_keeps_fade_envelope_bounds`.
- **HUD hitmarker font-size pop (#636)**: `hud.rs` gains
  `pub const HITMARKER_BASE_FONT_PX: f32 = 34.0` and
  `pub const HITMARKER_POP_SCALE_AMP: f32 = 0.35` next to
  `CROSS_HIT_POP_S`, plus pure
  `pub fn hitmarker_font_size(hitmarker_timer: f32) -> f32`: non-finite or
  non-positive timers return `HITMARKER_BASE_FONT_PX` (34 px); otherwise
  `t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)` and it returns
  `HITMARKER_BASE_FONT_PX * (1.0 + HITMARKER_POP_SCALE_AMP * t)` - peak
  45.9 px right at hit confirm, decaying linearly back to 34 px over the
  0.1 s hitmarker window. `HudTextRow` gained `font: Option<&'w mut
  TextFont>`; the `hit.is_some()` row branch now sets `TextFont.font_size`
  to `FontSize::Px(hitmarker_font_size(local.hitmarker_timer))` only when
  it changed, after the existing colour update, while visibility, subline
  colour and the crosshair tick pop are unchanged. `spawn_hud` now spawns
  the pooled `HitmarkerText` `X` at `HITMARKER_BASE_FONT_PX`; module docs
  hitmarker bullet updated; tests `hitmarker_font_size_pops_and_decays`
  and `hitmarker_font_size_matches_spawn_base`.
- **HUD ammo-panel low-ammo bar pulse (#638)**: `hud.rs` gains
  `pub const AMMO_BAR_LOW_PULSE_COLOR: Color = Color::srgb(1.0, 0.48, 0.36)`
  (bright red-orange crest, matching `AMMO_LOW_PULSE_COLOR` on the counter)
  next to `AMMO_BAR_LOW_COLOR` (deep red `[0.92, 0.28, 0.20]`, now the
  resting end), `AMMO_BAR_IDLE_COLOR` (`[0.55, 0.62, 0.72]`) and the shared
  `AMMO_PULSE_RAD_PER_S` (7.0), plus pure
  `pub fn ammo_bar_low_color(t: f32) -> Color`: non-finite `t` is treated
  as 0.0, `s = 0.5 + 0.5 * sin(t * AMMO_PULSE_RAD_PER_S)`, and it returns
  a per-channel sRGB lerp from `AMMO_BAR_LOW_COLOR` to
  `AMMO_BAR_LOW_PULSE_COLOR` (t = 0 sits at the channel midpoint; same
  phase, rate and shape as `ammo_color` on the big ammo counter).
  `ammo_bar_color` gained a trailing `t: f32` parameter: valid finite
  positive reload durations still return `reload_bar_fill_color(progress)`
  (reload wins over the pulse), else `low_ammo && alive` returns
  `ammo_bar_low_color(t)`, else `AMMO_BAR_IDLE_COLOR`, so not-low and dead
  low-ammo bars never pulse. `update_hud` passes the frame elapsed time
  `t` to `ammo_bar_color`; module docs ammo-panel bullet and the constant
  / function doc comments updated; tests
  `ammo_bar_low_color_pulses_in_sync_with_ammo_counter`,
  `ammo_bar_color_low_ammo_uses_pulse` and updated
  `ammo_bar_color_heats_during_reload_and_keeps_low_idle`.
- **HUD hit-confirm subline font-size pop (#640)**: `hud.rs` gains
  `pub const HIT_SUB_BASE_FONT_PX: f32 = 16.0` and
  `pub const HIT_SUB_POP_SCALE_AMP: f32 = 0.35` right after
  `HITMARKER_POP_SCALE_AMP`, plus pure
  `pub fn hit_sub_font_size(hitmarker_timer: f32) -> f32` right after
  `hit_sub_color`: non-finite or non-positive timers return
  `HIT_SUB_BASE_FONT_PX` (16 px); otherwise
  `t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)` and it returns
  `HIT_SUB_BASE_FONT_PX * (1.0 + HIT_SUB_POP_SCALE_AMP * t)` - peak
  21.6 px right at hit confirm, decaying linearly back to 16 px over the
  same 0.1 s `CROSS_HIT_POP_S` window (same normalised shape as
  `hitmarker_font_size`). `update_hud`'s `hit_sub_m.is_some()` row branch
  now updates `TextFont.font_size` to
  `FontSize::Px(hit_sub_font_size(local.hitmarker_timer))` only when
  changed, after the existing `hit_sub_color(local.last_hit_killed)`
  colour update; visibility (`show = show && show_hit`), text refresh and
  hit/kill colour logic are unchanged. `spawn_hud` spawns the pooled
  `HitSubText` subline at `HIT_SUB_BASE_FONT_PX`; module docs hitmarker
  bullet updated; tests `hit_sub_font_size_pops_and_decays` and
  `hit_sub_font_size_matches_spawn_base`.
- **Render hotkey toast alpha pulse (#641)**: `render.rs` gains
  `pub const RENDER_TOAST_PULSE_MIN: f32 = 0.78` and
  `pub const RENDER_TOAST_PULSE_RAD_PER_S: f32 = 6.0` after
  `RENDER_TOAST_FADE_S`, plus pure
  `pub fn render_toast_pulse_alpha(timer: f32, t: f32) -> f32` right after
  `render_toast_alpha`: it takes `base = render_toast_alpha(timer)`,
  returns `0.0` when `base <= 0.0` (hidden/expired/invalid), treats
  non-finite `t` as `0.0` (`tt`), computes
  `s = 0.5 + 0.5 * sin(tt * RENDER_TOAST_PULSE_RAD_PER_S)` and returns
  `base * (RENDER_TOAST_PULSE_MIN + (1.0 - RENDER_TOAST_PULSE_MIN) * s)`,
  i.e. a 0.78..=1.0 breathing multiplier that never exceeds the fade
  envelope. `render_toast_alpha` itself is unchanged (1.0 until the last
  0.4 s, linear fade to 0). `update_render_toast` now computes
  `let t = time.elapsed_secs();` and
  `let alpha = render_toast_pulse_alpha(toast.timer, t);`; the hide gate
  (`alpha <= 0.0`) and `Color::srgba(1.0, 1.0, 1.0, alpha)` write are
  unchanged, so the toast hides exactly when the fade envelope is zero.
  Line text, colour RGB, stacking position (`RENDER_TOAST_BOTTOM_PX`) and
  pooling are unchanged. Module docs and system doc comment updated; tests
  `render_toast_pulse_alpha_breathes_within_fade_envelope` and
  `render_toast_pulse_alpha_keeps_fade_envelope_bounds`.
- **Per-weapon loot crate hover-bob amplitude (#643)**: `loot_visual.rs`
  gains pure `pub fn loot_bob_weapon_scale(weapon_id: &str) -> f32` right
  after `loot_beam_weapon_scale`: sniper 1.25, lmg 1.15, shotgun 1.1,
  smg 0.85, rifle/unknown/empty 1.0 (always finite and positive, bounded
  in `[0.8, 1.3]`), plus pure
  `pub fn loot_bob_for(t: f32, phase: f32, weapon_id: &str) -> f32` right
  after `loot_bob`, returning
  `loot_bob(t, phase) * loot_bob_weapon_scale(weapon_id)` with non-finite
  `t` or `phase` yielding 0.0 (crate rests at anchor), matching
  `loot_bob`. `update_loot_visuals` now translates crates by
  `loot_bob_for(t, phase, &item.weapon_id)` instead of
  `loot_bob(t, phase)`; `loot_bob` itself, beam scaling, highlight
  lift/scale/pulse, spin, wobble, materials, pooling and visibility are
  unchanged. The 0.06 m base bob peaks at 0.075 m for the sniper
  (0.06 * 1.25); the crate top at the crest stays below the beam bottom
  (0.455 vs 0.52) and the crate stays clear of the floor at the trough
  (0.225 > 0.08 half height). Module docs and the `loot_bob` doc comment
  updated; tests `loot_bob_weapon_scale_biases_heavy_and_smg`,
  `loot_bob_for_scales_rest_bob_by_weapon` and
  `loot_bob_weapon_scale_keeps_crate_clear_of_floor_and_beam`.
- **Landing dust fall-speed size scale (#645)**: `vfx.rs` gains
  `pub const LANDING_DUST_FULL_SPEED_MPS: f32 = 12.0`,
  `pub const LANDING_DUST_MIN_SCALE: f32 = 0.85` and
  `pub const LANDING_DUST_MAX_SCALE: f32 = 1.45` next to
  `LANDING_DUST_MIN_VY` (-4.0) and `landing_dust_count`, plus pure
  `pub fn landing_dust_scale(prev_vy: f32) -> f32` right after
  `landing_dust_count`: non-finite input or `prev_vy > LANDING_DUST_MIN_VY`
  returns the neutral 1.0 (no landing dust is emitted for gentler or
  rising contacts); otherwise `speed = (-prev_vy).min(12.0)`,
  `t = ((speed - 4.0) / (12.0 - 4.0)).clamp(0.0, 1.0)` and it returns
  `0.85 + (1.45 - 0.85) * t` - 0.85 at -4 m/s, 0.925 at -5 m/s, 1.45 at
  -12 m/s and faster (saturated), bounded in `[0.85, 1.45]` inside
  `sanitize_impact_scale`'s 0.5..1.5 clamp. `VfxEvent::DustPuff` gained
  `size_scale: f32`; `VfxQueue::dust_puff(pos, count)` is unchanged and
  queues `size_scale: 1.0`, while the new
  `VfxQueue::dust_puff_scaled(pos, count, size_scale)` queues the raw
  scale. The `DustPuff` arm of `emit_event` passes `size_scale` to
  `emit_burst`, which sanitizes via `sanitize_impact_scale` (non-finite
  falls back to 1.0, finite clamps to 0.5..1.5) and scales cube size only
  (counts, lifetimes and speed stay unchanged). `game.rs` imports
  `landing_dust_scale`; the local landing edge in `fixed_tick` calls
  `dust_puff_scaled(..., landing_dust_scale(local.prev_vy))`, and the
  remote landing edge in `update_remotes` binds `prev_vy`, computes the
  count from it and calls
  `dust_puff_scaled(..., landing_dust_scale(prev_vy))`. Local strides,
  remote footsteps, slide dust and loot-vanish dust keep the neutral
  `dust_puff` API at 1.0. Module docs and event/method doc comments
  updated; tests `landing_dust_scale_scales_from_fall_speed`,
  `dust_puff_scaled_queues_size_scale_and_legacy_defaults_to_one` and the
  updated `dust_puff_queues_one_event_with_pos_and_count` (547 tests
  passed at merge).
- **HUD countdown tick font-size pop (#647)**: `hud.rs` gains
  `pub const COUNTDOWN_BASE_FONT_PX: f32 = 92.0`,
  `pub const COUNTDOWN_POP_SCALE_AMP: f32 = 0.22` and
  `pub const COUNTDOWN_POP_S: f32 = 0.25` next to `COUNTDOWN_S`, plus pure
  `pub fn countdown_font_size(pop_timer: f32) -> f32` right after
  `countdown_num`: non-finite or non-positive timers return the 92 px base
  (`COUNTDOWN_BASE_FONT_PX`); otherwise
  `t = (pop_timer / COUNTDOWN_POP_S).clamp(0.0, 1.0)` and it returns
  `COUNTDOWN_BASE_FONT_PX * (1.0 + COUNTDOWN_POP_SCALE_AMP * t)`, peaking
  at 112.24 px (92 * 1.22) and bounded `92.0..=112.24`, finite and
  deterministic. `HudState` gained `countdown_pop_timer: f32` (default
  0.0), decayed toward 0 in `update_hud` beside the banner timers; the
  countdown row branch arms it to `COUNTDOWN_POP_S` whenever the displayed
  countdown value changes (first showing of 3 since `countdown_shown`
  starts at `u32::MAX`, then every 3 -> 2 -> 1 tick), resets it to 0.0
  along with `countdown_shown = u32::MAX` when the countdown is hidden,
  and writes `FontSize::Px(countdown_font_size(hud.countdown_pop_timer))`
  to the row only when the size changed. `spawn_hud` now sizes the
  countdown number with `COUNTDOWN_BASE_FONT_PX`; countdown logic
  (`countdown_num`), visibility, gold colour, position and the FIGHT!
  banner are unchanged. Module docs gained a countdown pop bullet; tests
  `countdown_font_size_pops_and_decays` and
  `countdown_font_size_matches_spawn_base` (549 tests passed at merge).
- **Zone wall pulse easing with danger blend (#650)**: `zone_fx.rs` gains
  pure `pub fn wall_shimmer_alpha_blend(t: f32, blend: f32) -> f32` right
  after `wall_shimmer_alpha`: non-finite `t` returns 1.0; non-finite
  `blend` falls back to 0.0 (inside breath), finite blend clamps
  `0.0..=1.0`; blend 0.0 returns `wall_inside_pulse(t)` (min alpha 0.88
  at 0.9 rad/s), blend 1.0 returns `wall_alpha_pulse(t, true)` (min alpha
  0.65 at 5.0 rad/s), and values in between linearly interpolate the two
  multipliers. Boolean `wall_shimmer_alpha(t, outside)` now delegates to
  the blend helper at 1.0 / 0.0 (behaviour unchanged, marked
  `#[allow(dead_code)]` like the tint endpoint helpers). `update_zone_wall`
  steps `*blend = wall_danger_blend_step(*blend, outside, dt)` first, then
  computes `alpha = wall_shimmer_alpha_blend(time.elapsed_secs(), *blend)`
  when the wall is shown, so the shimmer pulse strength eases in sync with
  the warm danger tint over ~0.25 s entering/leaving the zone; geometry,
  visibility, top-to-ground fade and tint helpers are unchanged. Module
  and system docs updated; tests
  `wall_shimmer_alpha_blend_eases_between_pulses` and
  `wall_shimmer_alpha_blend_tracks_eased_danger_blend` (553 tests passed
  at merge).
- **Sprint footstep dust size scale (#652)**: `vfx.rs` gains
  `pub const FOOTSTEP_SPRINT_DUST_SCALE: f32 = 1.2` and pure
  `pub fn footstep_dust_scale(sprint: bool) -> f32` right after
  `footstep_dust_count`: sprint returns 1.2, walk returns the neutral 1.0,
  finite and deterministic. Counts are unchanged (4 cubes sprinting vs 2
  walking). `game.rs` imports `footstep_dust_scale`; the local stride cue in
  `fixed_tick` and the remote stride cue in `update_remotes` now both call
  `dust_puff_scaled(pos + Vec3::Y * 0.05, footstep_dust_count(sprint),
  footstep_dust_scale(sprint))` instead of the neutral `dust_puff`, so
  sprint puffs are both more numerous and slightly larger. The 1.2 scale
  survives `sanitize_impact_scale`'s 0.5..1.5 clamp unchanged (non-finite
  fallback 1.0 still applies). Slide dust, grapple/death dust and both
  landing-dust calls stay unchanged (landing puffs keep their own
  `landing_dust_scale`); `VfxEvent::DustPuff` layout and the `dust_puff` /
  `dust_puff_scaled` queue API are unchanged. Module docs, nearby stride
  comments and the `VfxEvent::DustPuff` / queue method docs updated; tests
  `footstep_dust_scale_lifts_sprint_puffs` and
  `footstep_dust_scaled_puff_preserves_count_and_scale` (555 tests passed
  at merge).
- **HUD death-screen fade-in (#654)**: `hud.rs` gains
  `pub const DEATH_FADE_S: f32 = 0.45` and
  `pub const DEATH_TEXT_RGB: [f32; 3] = [1.0, 0.25, 0.2]`, plus pure
  `pub fn death_fade_alpha(elapsed: f32) -> f32` (non-finite or `<= 0`
  elapsed returns 0.0; otherwise `(elapsed / DEATH_FADE_S).clamp(0.0, 1.0)`)
  and pure `pub fn death_color(elapsed: f32) -> Color` (sRGB
  `DEATH_TEXT_RGB` at that alpha). `HudState` gained
  `death_fade_timer: f32` (default 0.0): `update_hud` resets it to 0.0
  while `local.state.alive`, otherwise advances it by positive finite `dt`
  and clamps at `DEATH_FADE_S`. `spawn_hud` spawns the `DeathText` node with
  `death_color(DEATH_FADE_S)`; the `death.is_some()` row branch writes
  `c.0 = death_color(hud.death_fade_timer)` every frame after the text
  refresh. `show = show && death_line.is_some()`, text content, 28 px size
  and red hue are unchanged. Module docs gained a death-screen fade-in
  bullet; tests `death_fade_alpha_ramps_and_guards` and
  `death_color_fades_in_red` (557 tests passed at merge).
- **Menu splash pulse helper/guard (#655)**: `menu.rs` gains
  `pub const SPLASH_PULSE_AMP: f32 = 0.09` and
  `pub const SPLASH_PULSE_RAD_PER_S: f32 = 6.0` next to `SPLASH_YELLOW`,
  plus pure `pub fn splash_pulse_scale(t: f32) -> f32`: non-finite `t`
  returns 1.0 (rest scale); otherwise
  `1.0 + SPLASH_PULSE_AMP * (t * SPLASH_PULSE_RAD_PER_S).sin()`,
  numerically identical to the old inline `1.0 + 0.09 * sin(t * 6.0)`
  (crest 1.09 / trough 0.91). `pulse_splash` now calls
  `splash_pulse_scale(time.elapsed_secs())`. Module docs and the
  `pulse_splash` doc comment updated; tests
  `splash_pulse_scale_pulses_and_guards` and
  `splash_pulse_scale_matches_legacy_amplitude` (559 tests passed at merge).
- **Ambient mote size twinkle (#656)**: `ambient_fx.rs` gains
  `pub const MOTE_SIZE_TWINKLE_MIN: f32 = 0.8` right after
  `MOTE_TWINKLE_MIN` (0.65), plus pure
  `pub fn mote_size_scale(index: usize, t: f32) -> f32` right after
  `mote_twinkle`: it maps the alpha twinkle linearly from
  `[MOTE_TWINKLE_MIN, 1.0]` onto `[MOTE_SIZE_TWINKLE_MIN, 1.0]` (80% cube
  edge at the trough, 100% at the crest; non-finite `t` returns 1.0 rest
  size since `mote_twinkle` returns 1.0). `update_motes` now fills a
  per-mote `sizes` array alongside `centres`/`alphas` and uses
  `base_half = MOTE_SIZE_M * 0.5` and `half = base_half * sizes[index]` for
  each cube's corners; alpha twinkle, colour temperature, drift, distance
  fade, wrap box, material and pooling are unchanged. Module docs,
  `build_motes_mesh` docs and `update_motes` docs updated; tests
  `mote_size_scale_twinkles_with_brightness` and
  `mote_size_scale_constants_and_periodicity` (559 tests passed at merge).
- **Render toast per-setting tint (#658)**: `render.rs` gains six text-tint
  constants next to `RENDER_TOAST_BOTTOM_PX`: `RENDER_TOAST_QUALITY_RGB =
  [1.0, 0.86, 0.45]` (gold), `RENDER_TOAST_AA_RGB = [0.55, 0.90, 1.0]`
  (cyan), `RENDER_TOAST_CAS_RGB = [0.62, 1.0, 0.68]` (green),
  `RENDER_TOAST_WIREFRAME_RGB = [1.0, 0.62, 0.95]` (magenta),
  `RENDER_TOAST_FOG_RGB = [0.78, 0.88, 1.0]` (pale blue) and
  `RENDER_TOAST_DEFAULT_RGB = [1.0, 1.0, 1.0]` (white fallback), plus pure
  `pub fn render_toast_tint_rgb(text: &str) -> [f32; 3]` which matches the
  line prefixes `QUALITY `, `AA `, `CAS `, `WIREFRAME ` and `FOG ` and falls
  back to white for empty or unrecognised text. `update_render_toast` now
  derives `tint = render_toast_tint_rgb(&toast.text)` and writes
  `Color::srgba(tint[0], tint[1], tint[2], alpha)` with alpha still coming
  from `render_toast_pulse_alpha`; hide gate (`alpha <= 0.0`), text refresh,
  visibility and pooling are unchanged. Module docs and the
  `update_render_toast` doc updated; tests
  `render_toast_tint_maps_each_setting` and
  `render_toast_tint_keeps_pulse_alpha` (563 tests passed at merge).
- **High-cloud warm tint breath (#659)**: `sky.rs` gains
  `HIGH_CLOUD_TINT_NEUTRAL_RGB = [1.0, 1.0, 1.0]` and
  `HIGH_CLOUD_TINT_WARM_RGB = [1.06, 1.01, 0.94]` right after
  `HIGH_CLOUD_BREATH_RAD_PER_S`, plus pure
  `pub fn high_cloud_tint(t: f32) -> [f32; 3]` right after
  `high_cloud_alpha`: non-finite `t` returns the neutral tint, otherwise
  `s = 0.5 + 0.5 * sin(t * HIGH_CLOUD_BREATH_RAD_PER_S)` interpolates each
  channel linearly from neutral at the trough to warm at the crest, in sync
  with `high_cloud_alpha`'s breath. `breathe_high_clouds` now writes
  `Color::srgba(tint[0], tint[1], tint[2], alpha)` using
  `t = time.elapsed_secs()`; the change guard and loop are preserved and
  non-finite time yields the neutral white tint at alpha 1.0 as before.
  Alpha breath, vertex colours/palettes, drift, dome, sun disc and low
  clouds are untouched. Module docs and the function doc updated; tests
  `high_cloud_tint_breathes_warm_with_alpha` and
  `high_cloud_tint_constants_and_periodicity` (565 tests passed at merge).
- **Hit-pop lifetime per weapon (#660)**: `vfx.rs` gains
  `pub fn hit_pop_life_weapon_scale(weapon_id: &str) -> f32` (sniper 1.25,
  lmg 1.15, shotgun 1.1, smg 0.85, rifle/unknown/empty 1.0), pure
  `pub fn sanitize_hit_pop_life_scale(life_scale: f32) -> f32` (non-finite
  falls back to 1.0, finite clamps to 0.5..1.5) and
  `pub fn hit_pop_life_for(killed: bool, weapon_id: &str) -> f32` =
  `hit_pop_life(killed) * hit_pop_life_weapon_scale(weapon_id)` (marked
  `#[allow(dead_code)]` since runtime uses the stored per-slot scale).
  `HitPop` gained `life_scale: f32` (pool init 1.0) and `VfxEvent::HitPop`
  gained `life_scale: f32`; legacy `VfxQueue::hit_pop(killed)` queues
  `size_scale: 1.0, life_scale: 1.0`, while `hit_pop_for(killed, weapon_id)`
  queues `hit_pop_weapon_scale(weapon_id)` and
  `hit_pop_life_weapon_scale(weapon_id)`. `fire_hit_pop` takes a trailing
  `life_scale: f32`, sanitizes and stores it; `emit_event` forwards it; the
  hit-pop update loop computes
  `life = hit_pop_life(hp.killed) * sanitize_hit_pop_life_scale(hp.life_scale)`
  for the age cutoff and `t = age / life`. Base lifetimes
  (`HIT_POP_LIFE_S = 0.16`, `KILL_POP_LIFE_S = 0.24`), pop scale curve,
  spin, spark counts, visibility and pooling are unchanged. Module docs and
  queue docs updated; tests `hit_pop_life_weapon_scale_scales_heavy_and_smg`,
  `hit_pop_life_for_scales_base_life_by_weapon` and
  `sanitize_hit_pop_life_scale_guards` added, and
  `hit_pop_for_records_weapon_scale` updated (sniper 1.35/1.25, smg
  0.85/0.85, unknown 1.0/1.0, legacy 1.0/1.0, lmg 1.15/1.15) (566 tests
  passed at merge).
- **Audio toggle toast breathing alpha pulse (#662)**: `audio.rs` gains
  `AUDIO_TOAST_PULSE_MIN = 0.78` and `AUDIO_TOAST_PULSE_RAD_PER_S = 6.0`
  right after `AUDIO_TOAST_FADE_S`, plus pure
  `pub fn audio_toast_pulse_alpha(timer: f32, t: f32) -> f32` right after
  the unchanged `audio_toast_alpha`: `base = audio_toast_alpha(timer)`,
  returns `0.0` when `base <= 0.0`, non-finite `t` falls back to `0.0`
  (midpoint factor), `s = 0.5 + 0.5 * sin(t * AUDIO_TOAST_PULSE_RAD_PER_S)`
  and the result is
  `base * (AUDIO_TOAST_PULSE_MIN + (1.0 - AUDIO_TOAST_PULSE_MIN) * s)`.
  `update_audio_toast` computes `t = time.elapsed_secs()` and
  `alpha = audio_toast_pulse_alpha(toast.timer, t)`; the hide gate
  (`alpha <= 0.0`) and `Color::srgba(1.0, 1.0, 1.0, alpha)` write are
  unchanged, so the toast still hides exactly when the fade envelope is
  zero. `audio_toast_alpha` itself is unchanged (1.0 until the last 0.4 s,
  then linear fade to 0). Module docs and the system doc comment updated;
  tests `audio_toast_pulse_alpha_breathes_within_fade_envelope` and
  `audio_toast_pulse_alpha_keeps_fade_envelope_bounds` (570 tests passed
  at merge).
- **Loot crate spin rate per weapon (#664)**: `loot_visual.rs` gains pure
  `pub fn loot_spin_weapon_scale(weapon_id: &str) -> f32` right after
  `loot_bob_weapon_scale`: sniper 0.8, lmg 0.9, shotgun 0.95, smg 1.25,
  rifle/unknown/empty 1.0 (always finite and positive, bounded in
  `[0.75, 1.3]`), plus pure
  `pub fn loot_spin_y_for(t: f32, phase: f32, weapon_id: &str) -> f32` right
  after `loot_spin_y`, returning
  `t * LOOT_SPIN_RATE * loot_spin_weapon_scale(weapon_id) + phase` with
  non-finite `t` or `phase` yielding 0.0 (matching `loot_spin_y`) and the
  rifle identical to `loot_spin_y(t, phase)`; heavy weapons turn slowly and
  the SMG spins noticeably faster. `update_loot_visuals` now rotates crates
  by `Quat::from_rotation_y(loot_spin_y_for(t, phase, &item.weapon_id))`
  times the unchanged wobble tilt factors; `loot_spin_y` itself is
  unchanged and marked `#[allow(dead_code)]` (same pattern as legacy
  `loot_beam_center_y`) since the visuals call `loot_spin_y_for`. Per-weapon
  bob amplitude, wobble, highlight lift/scale, beam scaling, materials,
  pooling and visibility are unchanged. Module docs and the `loot_spin_y`
  doc comment updated; tests `loot_spin_weapon_scale_biases_light_and_heavy`
  and `loot_spin_y_for_scales_rate_by_weapon` (572 tests passed at merge).
- **Per-weapon muzzle smoke lifetime scaling (#666)**: `vfx.rs` gains pure
  `pub fn muzzle_smoke_life_scale(weapon_id: &str) -> f32` right after
  `muzzle_smoke_scale`: sniper 1.25, lmg 1.15, shotgun 1.1, smg 0.85,
  rifle/unknown/empty 1.0 (always finite and positive, bounded in
  `[0.8, 1.3]`), plus pure
  `pub fn muzzle_smoke_life_s(weapon_id: &str) -> f32` right after
  `MUZZLE_SMOKE_LIFE_S = 0.7`, returning
  `MUZZLE_SMOKE_LIFE_S * muzzle_smoke_life_scale(weapon_id)` (sniper
  0.875 s, smg 0.595 s, rifle 0.7 s; marked `#[allow(dead_code)]` since the
  emit path uses the stored sanitized scale). `VfxEvent::MuzzleSmoke` gains
  `life_scale: f32`; legacy `VfxQueue::muzzle_smoke(pos)` still sends
  `size_scale: 1.0, life_scale: 1.0`, while
  `VfxQueue::muzzle_smoke_for(pos, weapon_id)` sends
  `size_scale: muzzle_smoke_scale(weapon_id), life_scale:
  muzzle_smoke_life_scale(weapon_id)`. `emit_muzzle_smoke` takes a trailing
  `life_scale: f32` and computes
  `let life = MUZZLE_SMOKE_LIFE_S * sanitize_impact_scale(life_scale);`
  (non-finite falls back to 1.0, finite clamps to 0.5..1.5), passing `life`
  to `emit_particle`; `emit_event` destructures and forwards `life_scale`.
  Size clamp, rise/drift/spin, the unchanged one-wisp-per-shot
  non-density-scaled rule and pooling stay unchanged. Module, queue and
  variant docs updated; tests
  `muzzle_smoke_life_scale_biases_heavy_and_smg` and
  `muzzle_smoke_life_s_scales_base_lifetime` added, and updated
  `muzzle_smoke_event_queues_one_wisp_with_pos` (legacy 1.0/1.0) and
  `muzzle_smoke_for_records_weapon_scale` (sniper 1.35/1.25, legacy
  1.0/1.0, unknown-blaster 1.0/1.0, smg 0.8/0.85, deterministic repeats)
  (574 tests passed at merge).
- **Screenshot toast breathing alpha pulse (#668)**: `screenshot_key.rs`
  gains `SCREENSHOT_TOAST_PULSE_MIN = 0.78` and
  `SCREENSHOT_TOAST_PULSE_RAD_PER_S = 6.0` right after
  `SCREENSHOT_TOAST_FADE_S`, plus pure
  `pub fn screenshot_toast_pulse_alpha(timer: f32, t: f32) -> f32` right
  after the unchanged `screenshot_toast_alpha`: `base =
  screenshot_toast_alpha(timer)`; returns 0.0 when `base <= 0.0`; non-finite
  `t` uses 0.0 (midpoint factor); `s = 0.5 + 0.5 * sin(tt *
  SCREENSHOT_TOAST_PULSE_RAD_PER_S)`; returns `base *
  (SCREENSHOT_TOAST_PULSE_MIN + (1.0 - SCREENSHOT_TOAST_PULSE_MIN) * s)`
  (bounded in `0.0..=1.0`, never above the fade envelope).
  `update_screenshot_toast` now reads `t = time.elapsed_secs()` and writes
  `alpha = screenshot_toast_pulse_alpha(toast.timer, t)`; the dt/timer
  guards, hide gate (`alpha <= 0.0`, i.e. only when the fade envelope is
  zero) and `Color::srgba(1.0, 1.0, 1.0, alpha)` write are unchanged.
  `screenshot_toast_alpha` itself is unchanged (fully opaque until the last
  0.4 s, linear fade to 0). Module docs and system doc comment updated; tests
  `screenshot_toast_pulse_alpha_breathes_within_fade_envelope` and
  `screenshot_toast_pulse_alpha_keeps_fade_envelope_bounds` (576 tests
  passed at merge).
- **Per-weapon casing lifetime scaling (#670)**: `vfx.rs` gains pure
  `pub fn casing_life_scale(weapon_id: &str) -> f32` near
  `casing_size_scale`/`casing_spin_scaled`: sniper 1.25, lmg 1.15,
  shotgun 1.1, smg 0.85, rifle/unknown/empty 1.0 (always finite and
  positive, bounded in `[0.8, 1.3]`), plus pure
  `pub fn casing_lifetime_for(weapon_id: &str) -> f32` near
  `CASING_LIFETIME_S = 0.9`, returning
  `CASING_LIFETIME_S * casing_life_scale(weapon_id)` (sniper 1.125 s,
  smg 0.765 s, rifle 0.9 s; marked `#[allow(dead_code)]` since the emit
  path uses the stored sanitized scale). `VfxEvent::Casing` gains
  `life_scale: f32`; legacy `VfxQueue::casing(pos, vel)` still sends
  `size_scale: 1.0, life_scale: 1.0`, while
  `VfxQueue::casing_for(pos, vel, weapon_id)` sends
  `size_scale: casing_size_scale(weapon_id), life_scale:
  casing_life_scale(weapon_id)`. `emit_casing` takes a trailing
  `life_scale: f32` and computes
  `let life = CASING_LIFETIME_S * sanitize_impact_scale(life_scale);`
  (non-finite falls back to 1.0, finite clamps to 0.5..1.5, so all
  per-weapon scales 0.85..1.25 survive); `emit_event` destructures and
  forwards `life_scale`. Base lifetime, size scale, tumble spin,
  ejection velocity/offset, the unchanged one-casing-per-shot
  non-density-scaled rule and pooling stay unchanged. Module, variant,
  queue and `casing_size_scale`/`emit_casing` docs updated; tests
  `casing_life_scale_biases_heavy_and_smg` and
  `casing_lifetime_for_scales_base_lifetime` added, and
  `casing_event_queues_one_event_with_pos_and_vel` and
  `casing_for_records_weapon_size_scale` updated (legacy 1.0/1.0, sniper
  1.35/1.25, lmg 1.15/1.15, smg 0.85/0.85, unknown/empty 1.0/1.0,
  deterministic repeats) (578 tests passed at merge).
- **HUD weapon-slot strip switch pop (#672)**: `hud.rs` gains
  `WEAPON_SLOTS_BASE_FONT_PX = 14.0`,
  `WEAPON_SLOTS_POP_SCALE_AMP = 0.35` and `WEAPON_SLOTS_POP_S = 0.25`
  next to `countdown_font_size`, plus pure
  `pub fn weapon_slots_font_size(pop_timer: f32) -> f32`: non-finite or
  non-positive timers return `WEAPON_SLOTS_BASE_FONT_PX` (14 px);
  otherwise `t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0)` and
  the size is
  `WEAPON_SLOTS_BASE_FONT_PX * (1.0 + WEAPON_SLOTS_POP_SCALE_AMP * t)` -
  peak 18.9 px right on the switch, decaying linearly to 14 px over
  0.25 s, bounded `14.0..=18.9`, finite and deterministic.
  `HudState` gains `weapon_slots_pop_timer: f32` (default 0.0), armed to
  `WEAPON_SLOTS_POP_S` inside the same `weapon_changed(...)` branch that
  arms `equip_toast_timer` (never on the first observed frame) and decayed
  per frame with `.max(0.0)` right after the equip-toast decay line in
  `update_hud`. `spawn_hud` spawns `WeaponSlotsText` with
  `WEAPON_SLOTS_BASE_FONT_PX` instead of a literal 14.0, and the
  `weapon_slots_m.is_some()` row branch updates `TextFont.font_size` to
  `FontSize::Px(weapon_slots_font_size(hud.weapon_slots_pop_timer))` only
  when changed, every frame. Slot text format (`weapon_slots_line`),
  colour, position and equip toast logic stay unchanged. Module docs
  updated for the switch pop; tests `weapon_slots_font_size_pops_and_decays`
  and `weapon_slots_font_size_matches_spawn_base` added (580 tests passed
  at merge).
- **Per-weapon scorch decal lifetime scaling (#674)**: `vfx.rs` gains pure
  `pub fn decal_fade_scale_scaled(age: f32, life_scale: f32) -> f32` right
  after the unchanged `decal_fade_scale` (marked `#[allow(dead_code)]`
  since runtime uses the scaled form): non-finite `age` returns 0.0;
  `b = sanitize_impact_scale(life_scale)` (non-finite falls back to 1.0,
  finite clamps to 0.5..1.5); `hold = DECAL_HOLD_S * b` and
  `fade = DECAL_FADE_S * b` (unchanged `DECAL_HOLD_S = 10.0`,
  `DECAL_FADE_S = 2.0`, `DECAL_LIFETIME_S = 12.0`); `age <= hold` returns
  1.0, `age >= hold + fade` returns 0.0, else
  `1.0 - (age - hold) / fade`; at `life_scale == 1.0` it equals
  `decal_fade_scale(age)` exactly. Pure
  `pub fn decal_life_scale(weapon_id: &str) -> f32` right after
  `decal_weapon_scale`: sniper 1.25, lmg 1.15, shotgun 1.1, smg 0.85,
  rifle/unknown/empty 1.0 (always finite and positive, bounded in
  `[0.8, 1.3]`); both hold and fade windows scale, so sniper is
  12.5 s + 2.5 s = 15 s total and smg 8.5 s + 1.7 s = 10.2 s total.
  `Decal` gains `life_scale: f32` (pool init 1.0) and
  `VfxEvent::ImpactDecal` gains `life_scale: f32`; legacy
  `impact_decal(pos, normal)` queues `size_scale: 1.0, life_scale: 1.0`
  while `impact_decal_for(pos, normal, weapon_id)` queues
  `decal_weapon_scale(weapon_id)` and `decal_life_scale(weapon_id)`.
  `place_decal` takes a trailing `life_scale: f32`, sanitizes and stores
  it, and the decal update loop now computes
  `let s = decal_fade_scale_scaled(d.age, d.life_scale);` (deactivates
  when `s <= 0`, scales `d.base_scale * s`). Decal size scale,
  jitter/spin/placement, the unchanged one-decal-per-hit
  non-density-scaled rule, pooling and base constants stay unchanged.
  Module/struct/event/queue docs and `decal_weapon_scale` doc updated;
  tests `decal_life_scale_biases_heavy_and_smg`,
  `decal_fade_scale_scaled_matches_base_at_one` and
  `decal_fade_scale_scaled_scales_hold_and_fade` added, and
  `impact_decal_queues_one_event_with_pos_and_normal` and
  `impact_decal_for_records_weapon_scale` updated for `life_scale`
  (sniper 1.35/1.25, smg 0.85/0.85, legacy/unknown/empty 1.0/1.0,
  deterministic repeats) (583 tests passed at merge).
- **Per-weapon muzzle flash window scaling (#676)**: `game.rs` gains
  `pub const MUZZLE_FLASH_LIFE_S: f32 = 0.08;` (base flash window, the
  historical fixed rifle timer), pure `pub fn muzzle_flash_life_scale(
  weapon_id: &str) -> f32` (sniper 1.25, lmg 1.15, shotgun 1.1, smg 0.85,
  rifle and unknown/empty 1.0; always finite and positive, bounded in
  `[0.8, 1.3]`) and pure `pub fn muzzle_flash_life_s(weapon_id: &str) ->
  f32` = `MUZZLE_FLASH_LIFE_S * muzzle_flash_life_scale(weapon_id)` (sniper
  0.10 s, lmg 0.092 s, shotgun 0.088 s, smg 0.068 s, rifle 0.08 s), placed
  right after `muzzle_light_intensity`. `muzzle_light_intensity(weapon_id,
  timer)` now normalizes with `(timer / muzzle_flash_life_s(weapon_id))`
  clamped to `[0.0, 1.0]` instead of a fixed `timer / 0.08`, so the
  full-window peaks are unchanged (sniper 5600, shotgun 5000, lmg 4400,
  rifle 4000, smg 3000) and the light decays linearly across the
  per-weapon window; the local fire site sets `local.muzzle_timer` to
  `muzzle_flash_life_s(&local.weapon.id)`. `vfx.rs` imports
  `muzzle_flash_life_s` from `crate::game`, and `update_muzzle` normalizes
  `t = (local.muzzle_timer / muzzle_flash_life_s(&local.weapon.id))`
  clamped to `[0.0, 1.0]` so `muzzle_flash_size(t, weapon_id)` spans the
  same per-weapon window while per-weapon peak quad sizes stay unchanged;
  the VFX demo shot site also sets `local.muzzle_timer` to
  `muzzle_flash_life_s(&local.weapon.id)`.
  Per-weapon flash colours, quad size/scales, light scales/ranges, and
  unrelated `0.08` constants (e.g. particle jitter) stay unchanged. Module
  docs, the `MUZZLE_FLASH_GROW_SCALE` comment and `muzzle_flash_size` doc
  updated (`t01` = 0 at fire, 1 at the end of the per-weapon window). Tests
  `muzzle_flash_life_scale_biases_heavy_and_smg`,
  `muzzle_flash_life_s_scales_base_window` and
  `muzzle_light_intensity_tracks_per_weapon_window` added;
  `muzzle_light_intensity_scales_with_timer_and_weapon` updated (rifle
  fixed-timer assertions 0.04 -> 2000, 0.08 -> 4000, 0.2 -> 4000 and the
  guard/sweep loops kept; per-weapon full-window peaks 5600/5000/4400/
  3000, half-window halves 2800/2500/2200/1500, full-window peak ordering
  sniper > shotgun > lmg > rifle > smg and past-window clamping added; old
  fixed-0.04 s ordering removed) and
  `muzzle_light_range_aligns_with_intensity_weights` now compares each
  weapon's full-window peak (586 tests passed at merge).
- **Audio toast per-state text tint (#678)**: `audio.rs` gains tint
  constants right after `AUDIO_TOAST_PULSE_RAD_PER_S`:
  `AUDIO_TOAST_MUTED_RGB = [1.0, 0.62, 0.5]` (warm coral),
  `AUDIO_TOAST_ON_RGB = [0.62, 1.0, 0.72]` (green),
  `AUDIO_TOAST_DEBUG_ON_RGB = [0.55, 0.9, 1.0]` (cyan),
  `AUDIO_TOAST_DEBUG_OFF_RGB = [0.82, 0.86, 0.92]` (cool grey) and
  `AUDIO_TOAST_DEFAULT_RGB = [1.0, 1.0, 1.0]` (white fallback), plus pure
  `pub fn audio_toast_tint_rgb(text: &str) -> [f32; 3]` right after
  `audio_toast_pulse_alpha`: exact-line, case-sensitive match `AUDIO MUTED`
  -> muted, `AUDIO ON` -> on, `AUDIO DEBUG ON` -> debug on,
  `AUDIO DEBUG OFF` -> debug off; anything else (empty, unknown, wrong case
  or trailing/leading whitespace) falls back to white. `update_audio_toast`
  computes `let tint = audio_toast_tint_rgb(&toast.text);` before the node
  loop and writes `color.0 = Color::srgba(tint[0], tint[1], tint[2], alpha);`
  with `alpha` still from `audio_toast_pulse_alpha(toast.timer, t)`; the
  pulse alpha, fade envelope, hide gate (`alpha <= 0.0`), text refresh,
  visibility, timer guards, stacking position and pooling stay unchanged,
  and `audio_keys` is untouched. Module docs and the `update_audio_toast`
  doc comment updated; tests `audio_toast_tint_maps_each_state` and
  `audio_toast_tint_keeps_pulse_alpha` added (588 tests passed at merge).
- **FIGHT! banner match-start font pop (#680)**: `hud.rs` gains constants
  right after `FIGHT_BANNER_PULSE_RAD_PER_S`:
  `FIGHT_BANNER_BASE_FONT_PX: f32 = 84.0`,
  `FIGHT_BANNER_POP_SCALE_AMP: f32 = 0.25` (peak 84 * 1.25 = 105 px) and
  `FIGHT_BANNER_POP_S: f32 = 0.3`, plus pure
  `pub fn fight_banner_font_size(timer: f32, duration: f32) -> f32` right
  after `fight_banner_pulse_alpha`: non-finite inputs or `timer <= 0` or
  `duration <= 0` return 84.0; otherwise `elapsed = (duration - timer).max(0.0)`,
  `t = (1.0 - elapsed / FIGHT_BANNER_POP_S).clamp(0.0, 1.0)` and the result
  is `84.0 * (1.0 + 0.25 * t)`, so the banner peaks at 105 px right at match
  start (`timer == duration`), decays linearly to 84 px over 0.3 s of banner
  age (`timer > duration` clamps elapsed to 0, still peak), then rests at
  84 px; bounded `84.0..=105.0`. The `panels_texts.p7()` query in
  `update_hud` gained `&mut TextFont`; the fight banner loop destructures
  `mut font` and writes `FontSize::Px(fight_banner_font_size(hud.fight_banner_timer, FIGHT_BANNER_S))`
  only when it changed inside the visible branch, and `spawn_hud` spawns
  `"FIGHT!"` with `FIGHT_BANNER_BASE_FONT_PX`. The alpha pulse, fade
  envelope, gold colour, text, position and visibility rule stay unchanged.
  Module docs and loop/query comments updated; tests
  `fight_banner_font_size_pops_and_decays` and
  `fight_banner_font_size_matches_spawn_base` added (590 tests passed at
  merge).
- **Hit-pop spin per weapon (#682)**: `vfx.rs` gains
  `pub fn hit_pop_spin_weapon_scale(weapon_id: &str) -> f32` (sniper 0.75,
  lmg 0.85, shotgun 0.9, smg 1.25, rifle/unknown/empty 1.0; always finite
  and positive, bounded in [0.7, 1.3]) and
  `pub fn hit_pop_spin_rates_for(killed: bool, weapon_id: &str) -> (f32, f32)`
  = `hit_pop_spin_rates(killed)` (kill base (2.2, 3.4), hit base (1.2, 2.0)
  rad/s) with both axes multiplied by the weapon spin scale (e.g. sniper
  kill (1.65, 2.55), smg hit (1.5, 2.5), rifle identical to base). `HitPop`
  and `VfxEvent::HitPop` gained `spin_scale: f32`; legacy
  `VfxQueue::hit_pop(killed)` queues `size_scale: 1.0, life_scale: 1.0,
  spin_scale: 1.0`, while `hit_pop_for(killed, weapon_id)` queues
  `hit_pop_weapon_scale`, `hit_pop_life_weapon_scale` and
  `hit_pop_spin_weapon_scale`. `fire_hit_pop` takes a trailing
  `spin_scale: f32`, sanitizes it via `sanitize_impact_scale` (non-finite
  -> 1.0, clamp 0.5..1.5) and stores it; `emit_event` forwards it; the
  hit-pop update loop multiplies both tumble axes by
  `sanitize_impact_scale(hp.spin_scale)` (`t * yaw * spin`, `t * pitch * spin`).
  Base spin rates, kill-vs-hit distinction, pop scale curve, lifetimes, spark
  counts, pooling and the legacy API are unchanged. Module docs and
  struct/event/queue docs updated (`hit_pop_for` doc no longer says spin is
  unchanged); tests `hit_pop_spin_weapon_scale_biases_light_and_heavy` and
  `hit_pop_spin_rates_for_scales_base_rates` added, and
  `hit_pop_for_records_weapon_scale` updated for `spin_scale` (legacy 1.0,
  sniper 0.75, smg 1.25, lmg 0.85, unknown 1.0) (592 tests passed at merge).
- **HUD grapple status line state colours (#684)**: `hud.rs` gains palette
  constants right after `grapple_hud_line`: `GRAPPLE_READY_COLOR =
  Color::srgb(1.0, 0.8, 0.4)` (gold, original spawn colour),
  `GRAPPLE_ATTACHED_COLOR = Color::srgb(0.55, 0.9, 1.0)` (cyan matching the
  attached-anchor marker), `GRAPPLE_COOLDOWN_COLOR = Color::srgb(0.62, 0.68,
  0.76)` (dim slate), `GRAPPLE_REJECT_COLOR = Color::srgb(1.0, 0.32, 0.24)`
  (deep red-orange trough), `GRAPPLE_REJECT_PULSE_COLOR = Color::srgb(1.0,
  0.56, 0.42)` (bright crest) and `GRAPPLE_REJECT_PULSE_RAD_PER_S = 9.0`.
  Pure `pub fn grapple_line_color(phase: GrapplePhase, rejected_timer: f32,
  t: f32) -> Color`: while a rejection is active (`rejected_timer` finite
  and positive, regardless of phase) pulses per sRGB channel between
  `GRAPPLE_REJECT_COLOR` and `GRAPPLE_REJECT_PULSE_COLOR` with
  `s = 0.5 + 0.5 * sin(t * GRAPPLE_REJECT_PULSE_RAD_PER_S)` (non-finite `t`
  treated as 0.0 -> midpoint); otherwise `Attached` ->
  `GRAPPLE_ATTACHED_COLOR`, `Cooldown` -> `GRAPPLE_COOLDOWN_COLOR`, `Ready`
  -> `GRAPPLE_READY_COLOR`; always opaque, finite and deterministic.
  `spawn_hud` spawns `GrappleText` with `GRAPPLE_READY_COLOR`, and the
  `grapple.is_some()` row branch in `update_hud` writes `c.0 =
  grapple_line_color(local.state.grapple.phase, local.grapple_rejected_timer,
  t)` every frame after the unchanged text refresh (not gated on the ~0.1 s
  text refresh so the rejection pulse animates while the text stays cached).
  The `grapple_hud_line` text format, position, 15 px size and visibility
  rule stay unchanged. Module docs grapple bullet updated; tests
  `grapple_line_color_matches_state_palette` and
  `grapple_line_color_pulses_when_rejected` added (594 tests passed at
  merge).
- **HUD ammo counter reload-complete font pop (#686)**: `hud.rs` gains
  constants right after `RELOAD_COMPLETE_FLASH_S`:
  `AMMO_BASE_FONT_PX: f32 = 42.0` and `AMMO_RELOAD_POP_SCALE_AMP: f32 =
  0.18` (peak 42 * 1.18 = 49.56 px), plus pure
  `pub fn ammo_font_size(reload_flash_timer: f32) -> f32` right after the
  reload-flash helpers: non-finite or non-positive timers return 42.0;
  otherwise `t = (reload_flash_timer / RELOAD_COMPLETE_FLASH_S).clamp(0.0,
  1.0)` and the result is `42.0 * (1.0 + 0.18 * t)`, so the counter peaks at
  49.56 px right when the reload finishes (half timer 45.78 px), decays
  linearly back to 42 px over `RELOAD_COMPLETE_FLASH_S = 0.18` s and clamps
  to 49.56 px for over-long timers; bounded `42.0..=49.56`, finite and
  deterministic. `spawn_hud` spawns `AmmoText` with `AMMO_BASE_FONT_PX`, and
  the `ammo.is_some()` row branch in `update_hud` writes
  `TextFont.font_size = FontSize::Px(ammo_font_size(hud.reload_flash_timer))`
  per frame only when it changed, after the existing low-ammo colour pulse
  via `ammo_color` (unchanged). The reload state text, ammo sub line, reload
  bar flash/fill and low-ammo colour pulse stay unchanged. Module docs
  reload-complete flash bullet updated to mention the synced ammo-counter
  font pop; tests `ammo_font_size_pops_on_reload_complete` and
  `ammo_font_size_matches_spawn_base` added (596 tests passed at merge).
- **Screenshot toast success-green tint (#688)**: `screenshot_key.rs` gains
  `pub const SCREENSHOT_TOAST_RGB: [f32; 3] = [0.72, 1.0, 0.82]` (soft
  success green, placed after `SCREENSHOT_TOAST_PULSE_RAD_PER_S`) and pure
  `pub fn screenshot_toast_color(alpha: f32) -> Color` right after
  `screenshot_toast_pulse_alpha`: non-finite alpha -> 0.0, finite alpha
  clamps to `0.0..=1.0`, returning `Color::srgba(SCREENSHOT_TOAST_RGB[0],
  SCREENSHOT_TOAST_RGB[1], SCREENSHOT_TOAST_RGB[2], a)`. In
  `update_screenshot_toast` the pooled text node's `TextColor` is now
  written as `screenshot_toast_color(alpha)` each visible frame, where
  `alpha` still comes from `screenshot_toast_pulse_alpha(toast.timer, t)`;
  the hide gate (`alpha <= 0.0`), timer guards, text refresh, visibility,
  72 px bottom-centre position and pooling stay unchanged. Module docs and
  the `update_screenshot_toast` doc comment mention the soft success-green
  tint; tests `screenshot_toast_color_tints_green_with_guarded_alpha` and
  `screenshot_toast_color_keeps_pulse_alpha` added (598 tests passed at
  merge).
- **HUD health readout colour sync (#690)**: `hud.rs` gains pure
  `pub fn health_line_color(hp_frac: f32, hp_flash: f32, t: f32) -> Color`
  right after the unchanged `health_fill_color`: an active damage flash
  (`hp_flash` finite and above `HEALTH_FLASH_TINT_MIN`, non-finite treated
  as 0.0) wins with `HEALTH_FLASH_COLOR` `[0.92, 0.28, 0.20]`; otherwise
  non-finite `hp_frac` is treated as 1.0 and finite clamps to `0.0..=1.0`;
  `0.0` (or negative) gives `HEALTH_LOW_COLOR` `[0.70, 0.14, 0.10]`;
  `>= LOW_HP_FRAC` (0.30) gives plain `Color::WHITE`; `0 < hp_frac <
  LOW_HP_FRAC` pulses per sRGB channel between `HEALTH_LOW_COLOR` and
  `HEALTH_LOW_PULSE_COLOR` `[1.0, 0.45, 0.30]` with `s = 0.5 + 0.5 *
  sin(t * HEALTH_PULSE_RAD_PER_S)` at 6.0 rad/s (non-finite `t` treated as
  0.0 -> midpoint); always opaque, finite and deterministic. The
  `health.is_some()` row branch in `update_hud` now writes `c.0 =
  health_line_color(hp_frac, hud.flash, t)` every frame (not gated on the
  ~0.1 s text refresh) after the unchanged text refresh; the spawn colour
  stays `Color::WHITE`. The readout text (`HP {:.0} | SH {:.0}`), 16 px
  size, position, health bar fill colours and shield logic stay unchanged.
  Module docs updated to note the readout mirrors the bar's
  flash/dead/low-HP pulse colour and rests white when healthy; tests
  `health_line_color_rests_white_when_healthy` and
  `health_line_color_flashes_and_pulses_low_hp` added (600 tests passed at
  merge).
- **Zone shrink banner start font pop (#692)**: `hud.rs` gains
  `ZONE_BANNER_BASE_FONT_PX = 26.0`, `ZONE_BANNER_POP_SCALE_AMP = 0.22`
  and `ZONE_BANNER_POP_S = 0.3` right after `ZONE_BANNER_PULSE_RAD_PER_S`,
  plus pure `pub fn zone_banner_font_size(timer: f32, duration: f32) ->
  f32` right after `zone_banner_pulse_alpha`: non-finite `timer` or
  `duration`, or either `<= 0.0`, returns 26.0 px; otherwise `elapsed =
  (duration - timer).max(0.0)`, `t = (1.0 - elapsed / ZONE_BANNER_POP_S)
  .clamp(0.0, 1.0)` and returns `26.0 * (1.0 + 0.22 * t)` - peak 31.72 px
  right when the shrink banner arms (`timer == duration`, and `timer >
  duration` clamps `elapsed` to 0 so it stays at the peak), decaying
  linearly to 26 px over 0.3 s of banner age, then resting at 26 px;
  bounded `26.0..=31.72`, finite and deterministic. The `panels_texts.p5()`
  zone banner query gained `&mut TextFont`, and the visible branch of the
  zone banner loop writes `TextFont.font_size =
  FontSize::Px(zone_banner_font_size(hud.zone_banner_timer,
  ZONE_BANNER_S))` only when it changed; `spawn_hud` spawns
  `ZoneBannerText` with `ZONE_BANNER_BASE_FONT_PX` instead of the literal
  26.0. The alpha pulse (`zone_banner_pulse_alpha`), fade envelope, orange
  tint, text, position and visibility rule stay unchanged. Module docs and
  banner loop comments updated; tests
  `zone_banner_font_size_pops_and_decays` and
  `zone_banner_font_size_matches_spawn_base` added (602 tests passed at
  merge).
- **Kill feed row arrival font pop (#694)**: `hud.rs` gains
  `FEED_BASE_FONT_PX = 14.0`, `FEED_POP_SCALE_AMP = 0.2` (peak
  `14 * 1.2 = 16.8 px`) and `FEED_POP_S = 0.2` right after
  `FEED_FADE_IN_S`, plus pure `pub fn feed_font_size(age: f32) -> f32`
  right after `feed_row_color`: non-finite age returns 14.0 px; otherwise
  `t = (1.0 - age / FEED_POP_S).clamp(0.0, 1.0)` and it returns
  `14.0 * (1.0 + 0.2 * t)` - peak 16.8 px at arrival (age 0, with negative
  age clamping to the peak), decaying linearly to 14 px over 0.2 s and
  resting at 14 px afterwards; bounded `14.0..=16.8`, finite and
  deterministic. The `panels_texts.p4()` feed query gained `&mut
  TextFont`, and the feed loop writes `TextFont.font_size =
  FontSize::Px(feed_font_size(*age))` only when it changed inside the
  `Some` entry branch after `feed_row_color`; feed rows spawn with
  `FEED_BASE_FONT_PX` instead of the literal 14.0. The text, colour and
  fade logic (`feed_fade_in_alpha`, `feed_row_color`, `FEED_TTL_S = 6.0`),
  row stacking, visibility and pooling stay unchanged. Module docs and the
  feed loop comment updated; tests `feed_font_size_pops_and_decays` and
  `feed_font_size_matches_spawn_base` added (604 tests passed at merge).
- **Equip toast arming font pop (#696)**: `hud.rs` gains
  `EQUIP_TOAST_BASE_FONT_PX = 20.0`, `EQUIP_TOAST_POP_SCALE_AMP = 0.2`
  (peak `20 * 1.2 = 24.0 px`) and `EQUIP_TOAST_POP_S = 0.25` right after
  `EQUIP_TOAST_PULSE_RAD_PER_S`, plus pure
  `pub fn equip_toast_font_size(timer: f32, duration: f32) -> f32` right
  after `equip_toast_pulse_alpha`: non-finite inputs or `timer <= 0.0` or
  `duration <= 0.0` return 20.0 px; otherwise `elapsed = (duration -
  timer).max(0.0)`, `t = (1.0 - elapsed / EQUIP_TOAST_POP_S).clamp(0.0,
  1.0)` and it returns `20.0 * (1.0 + 0.2 * t)` - peak 24.0 px right when
  the toast arms (`timer == duration`, and `timer > duration` clamps
  `elapsed` to 0 so it stays at the peak), decaying linearly to 20 px
  over 0.25 s of toast age, then resting at 20 px; bounded
  `20.0..=24.0`, finite and deterministic. The `panels_texts.p6()` equip
  toast query gained `&mut TextFont`, and the visible branch of the p6
  loop writes `TextFont.font_size = FontSize::Px(equip_toast_font_size(
  hud.equip_toast_timer, EQUIP_TOAST_S))` only when changed, after the
  colour write; `spawn_hud` spawns `EquipToastText` with
  `EQUIP_TOAST_BASE_FONT_PX` instead of the literal 20.0. The alpha pulse
  (`equip_toast_pulse_alpha`), fade envelope, weapon-tinted colour
  (`equip_toast_color`), stats text (`equip_toast_stats_line`), position
  and visibility stay unchanged. Module docs and the query/loop comments
  updated; tests `equip_toast_font_size_pops_and_decays` and
  `equip_toast_font_size_matches_spawn_base` added (606 tests passed at
  merge).
- **Low-health nameplate pulse (#698)**: `hud.rs` gains
  `pub const NAMEPLATE_LOW_PULSE_COLOR: Color =
  Color::srgb(1.0, 0.62, 0.38)` (bright red-orange crest) and
  `pub const NAMEPLATE_LOW_PULSE_RAD_PER_S: f32 = 8.0` right after
  `NAMEPLATE_LOW_COLOR`, plus pure
  `pub fn nameplate_color_at(hp_frac: f32, t: f32) -> Color` right after
  `nameplate_color`: same NaN/clamp guards as `nameplate_color` (NaN ->
  1.0, finite clamps to 0..=1); `f > NAMEPLATE_LOW_HP` (0.25) returns
  `nameplate_color(hp_frac)` unchanged (flat green above 0.5, flat amber
  0.25..=0.5); low health (`hp_frac <= 0.25`, boundary included) pulses
  per sRGB channel between `NAMEPLATE_LOW_COLOR` (`[1.0, 0.38, 0.20]`)
  and `NAMEPLATE_LOW_PULSE_COLOR` with `s = 0.5 + 0.5 * sin(t *
  NAMEPLATE_LOW_PULSE_RAD_PER_S)` (non-finite `t` treated as 0.0 ->
  midpoint, so the low colour sits at the pulse midpoint at t = 0);
  always opaque, finite and deterministic. `update_nameplates` now takes
  `time: Res<Time>` first, computes `let t = time.elapsed_secs()`, and
  builds the placement colour as
  `nameplate_with_alpha(nameplate_color_at(hp_frac, t),
  nameplate_far_alpha(c.dist))`; `nameplate_color`,
  `nameplate_with_alpha`, `nameplate_far_alpha`, the label text, 136 px
  box, distance fade/bucketing, LOS gating, pooling and visibility stay
  unchanged. Module docs and the system doc updated; tests
  `nameplate_color_at_pulses_low_hp_only` and
  `nameplate_color_at_low_hp_pulses` added (608 tests passed at merge).
- **Settings live header mute state (#700)**: `menu.rs` gains
  `pub fn settings_live_audio_text(muted: bool) -> String` right after
  `settings_live_fov_text`: returns `mute on` when muted, otherwise
  `mute off` (single-line, deterministic, ASCII, pure).
  `settings_header_line` takes a third param `audio: Option<&AudioSettings>`;
  the live branch `(Some(q), Some(p))` now renders
  `Quality {} | AA {} | scale {:.2} | {}x{} {} | {} | {} | {}` - quality
  preset, AA mode, render scale, resolution + windowed/fullscreen, FOV text
  (`settings_live_fov_text`), CAS/wireframe/fog hotkey line
  (`settings_live_hotkey_line`), then the trailing mute segment
  `settings_live_audio_text(audio.is_some_and(|a| a.muted))` (missing audio
  resource or unmuted -> `mute off`). Both fallback branches
  `(Some(q), None)` and `(None, _)` ignore `audio` and remain
  byte-identical to before (no mute segment). `update_menu_texts` now passes
  `audio.as_deref()`; module docs and the `settings_header_line` doc comment
  updated. Tests `settings_live_audio_text_formats_mute_state` and
  `settings_header_line_live_branch_includes_audio_state` added; existing
  header tests updated for the third arg and the ` | mute off` suffix (610
  tests passed at merge).
- **Crosshair hit pop per weapon (#701)**: `hud.rs` gains
  `pub fn crosshair_hit_pop_weapon_scale(weapon_id: &str) -> f32` right after
  `crosshair_hit_pop`: sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.85, rifle
  and unknown/empty ids 1.0 (always finite and positive, bounded
  `[0.8, 1.3]`), plus `pub fn crosshair_hit_pop_for(hitmarker_timer: f32,
  weapon_id: &str) -> f32` = `crosshair_hit_pop(hitmarker_timer) *
  crosshair_hit_pop_weapon_scale(weapon_id)` (non-positive or non-finite
  timers still return 0.0; e.g. sniper full pop 6.25 px, smg 4.25 px
  against `CROSS_HIT_POP_PX = 5.0`). `update_hud` computes `hit_pop_scale =
  crosshair_hit_pop_weapon_scale(&local.weapon.id)`, adds
  `crosshair_hit_pop_for(local.hitmarker_timer, &local.weapon.id)` to the
  spread gap and clamps to `CROSS_CAP_PX + CROSS_HIT_POP_PX *
  hit_pop_scale`. `crosshair_hit_pop` itself, `crosshair_gap`,
  `crosshair_color`, the hitmarker/subline font pops and the reload bar stay
  unchanged; module docs, `CROSS_HIT_POP_PX` docs and the reload-bar offset
  comment updated. Tests `crosshair_hit_pop_weapon_scale_biases_heavy_and_smg`
  and `crosshair_hit_pop_for_scales_base_pop` added (610 tests passed at
  merge).
- **HUD ammo subline colour sync (#703)**: `hud.rs` gains
  `pub const AMMO_SUB_COLOR: Color = Color::srgb(0.8, 0.85, 0.9)` right
  after `ammo_color` and pure `pub fn ammo_sub_color(reloading: bool,
  low_ammo: bool, alive: bool, t: f32) -> Color`: `reloading` returns amber
  `AMMO_RELOAD_COLOR` (wins over the low pulse); else `low_ammo && alive`
  returns a per-channel sRGB pulse between `AMMO_LOW_COLOR` (0.92, 0.28,
  0.20) and `AMMO_LOW_PULSE_COLOR` (1.0, 0.48, 0.36) with
  `s = 0.5 + 0.5 * sin(t * AMMO_PULSE_RAD_PER_S)` at
  `AMMO_PULSE_RAD_PER_S = 7.0` (non-finite `t` treated as 0.0 -> midpoint,
  same phase/rate as `ammo_color`); else `AMMO_SUB_COLOR` (resting cool
  grey-blue, including dead players). Always opaque, finite and
  deterministic. `spawn_hud` spawns `AmmoSubText` with `AMMO_SUB_COLOR`
  (14 px, text unchanged), and the `ammo_sub_m.is_some()` row branch in
  `update_hud` now writes `c.0 = ammo_sub_color(local.reloading > 0.0,
  low_ammo, local.state.alive, t)` every frame after the text refresh (not
  gated on the ~0.1 s text refresh). Text content, font size, big ammo
  counter colour/font pop, reload bar and weapon slot strip stay
  unchanged; module docs updated. Tests `ammo_sub_color_syncs_with_ammo_state`
  and `ammo_sub_color_constants_match_spawn` added (614 tests passed at
  merge).
- **Settings live header gizmos state (#705)**: `menu.rs` gains
  `pub fn settings_live_debug_text(gizmos: bool) -> String` right after
  `settings_live_audio_text`: returns `gizmos on` when gizmos, otherwise
  `gizmos off` (single-line, deterministic, ASCII, pure). `AudioStats` is
  now imported alongside `AudioSettings`, and `settings_header_line` takes
  a fourth param `stats: Option<&AudioStats>`; the live branch
  `(Some(q), Some(p))` now renders
  `Quality {} | AA {} | scale {:.2} | {}x{} {} | {} | {} | {} | {}` -
  quality preset, AA mode, render scale, resolution + windowed/fullscreen,
  FOV text (`settings_live_fov_text`), CAS/wireframe/fog hotkey line
  (`settings_live_hotkey_line`), mute segment (`settings_live_audio_text`),
  then the trailing gizmos segment
  `settings_live_debug_text(stats.is_some_and(|s| s.debug_gizmos))`
  (source of truth `crate::audio::AudioStats.debug_gizmos`, toggled by F8
  with the `AUDIO DEBUG ON/OFF` toast; missing stats resource or false ->
  `gizmos off`). Both fallback branches `(Some(q), None)` and `(None, _)`
  ignore `audio` and `stats` and remain byte-identical (no mute or gizmos
  segments). `update_menu_texts` now takes `stats: Option<Res<AudioStats>>`
  and passes `stats.as_deref()`; module docs and the `settings_header_line`
  doc comment updated. Tests `settings_live_debug_text_formats_gizmos_state`
  and `settings_header_line_live_branch_includes_debug_gizmos_state` added;
  existing header tests updated for the fourth arg (`None` stats) and the
  ` | gizmos off` suffix (616 tests passed at merge).
- **Low-cloud warm tint breath (#707)**: `sky.rs` gains
  `LOW_CLOUD_TINT_NEUTRAL_RGB = [1.0, 1.0, 1.0]`,
  `LOW_CLOUD_TINT_WARM_RGB = [1.05, 0.99, 0.90]` and
  `LOW_CLOUD_TINT_RAD_PER_S = 0.45` right after the high-cloud tint
  constants, plus pure `pub fn low_cloud_tint(t: f32) -> [f32; 3]` right
  after `high_cloud_tint`: non-finite `t` returns neutral, otherwise
  `s = 0.5 + 0.5 * sin(t * LOW_CLOUD_TINT_RAD_PER_S)` interpolates each
  channel from neutral (trough) to warm (crest), always finite, bounded
  between neutral and warm with `r >= g >= b`. The ~13.96 s cycle is
  slower than the high layer's 0.6 rad/s breath so the layers drift out of
  phase; the warm crest is slightly warmer and stronger than the high
  layer's `[1.06, 1.01, 0.94]`. New system `breathe_low_clouds` (after
  `breathe_high_clouds`) reads time, computes `low_cloud_tint(t)` and
  writes shared material `base_color = Color::srgba(tint[0], tint[1],
  tint[2], 1.0)` (alpha fixed 1.0, opaque) for every `CloudLayer` entity
  only when changed, via `Option<ResMut<Assets<StandardMaterial>>>` for
  headless safety; `sky::install` tuple is now `(drift_clouds,
  pulse_sun_disc, breathe_high_clouds, breathe_low_clouds)`. Module docs
  updated; tests `low_cloud_tint_breathes_warm_bounded_and_safe` and
  `low_cloud_tint_constants_and_periodicity` added (618 tests passed at
  merge). High layer, dome, sun and drift are untouched.
- **Low-HP vignette warm crest (#708)**: `hud.rs` makes
  `VIGNETTE_RED_RGB = [1.0, 0.08, 0.04]` pub and adds
  `VIGNETTE_LOW_PULSE_RGB = [1.0, 0.34, 0.12]` right after it. Pure
  `pub fn vignette_red_tint(hp_frac, flash, t) -> [f32; 3]` (beside
  `vignette_alpha`/`vignette_rgba`) sanitises inputs like `vignette_rgba`
  (non-finite hp -> 1.0, flash -> 0.0, t -> 0.0; finite clamped 0..=1) and
  returns flat `VIGNETTE_RED_RGB` outside `0.0 < hp_frac < LOW_HP_FRAC`
  (full, mid, dead and NaN HP stay red). Inside that range
  `pulse = 0.5 + 0.5 * sin(t * 5.0)` and `low_a`/`flash_a` match
  `vignette_alpha` exactly, with weight `w = pulse * ((low_a - flash_a) /
  low_a).clamp(0.0, 1.0)` lerping each channel from red to warm orange:
  pulse alone warms fully at the crest, stays deep red at the trough and
  sits at the midpoint at `t = 0`; a dominating fresh health flash keeps
  pure red and warmth returns smoothly as the flash decays. The red branch
  of `vignette_rgba` now returns `vignette_red_tint(hp_frac, hp_flash, t)`
  RGB with unchanged `red_a` alpha; blue shield branch and all alpha/flash
  math unchanged. Module/palette/frame comments updated; tests
  `vignette_red_tint_warms_low_hp_crest_and_guards` and
  `vignette_rgba_low_hp_tint_warms_and_keeps_alpha` added, existing
  vignette tests pass unchanged (618 tests passed at merge).
- **Grapple aim marker appearance pop (#710)**: `grapple_aim.rs` adds
  `pub const GRAPPLE_AIM_APPEAR_POP_S: f32 = 0.16` and
  `pub const GRAPPLE_AIM_APPEAR_POP_AMP: f32 = 0.30` right after
  `GRAPPLE_AIM_GLOW_EMISSIVE`, plus pure
  `pub fn grapple_aim_appear_pop(age: f32) -> f32` right after
  `grapple_aim_marker_scale`: non-finite `age` or
  `age >= GRAPPLE_AIM_APPEAR_POP_S` returns 1.0; `age <= 0.0` returns
  `1.0 + AMP` (1.30); otherwise
  `1.0 + AMP * (1.0 - (age / window).clamp(0.0, 1.0))`, decaying linearly
  to rest, bounded 1.0..=1.30, finite and deterministic. `update_grapple_aim`
  now takes `mut last_target: Local<Option<Vec3>>` and
  `mut appear_age: Local<f32>` after `time: Res<Time>`: when a visible
  anchor differs from `last_target` it records the anchor and resets
  `appear_age = 0.0` (restarting the pop on a new anchor surface or when
  the marker reappears after being hidden); otherwise it advances
  `appear_age` by finite positive `dt`, capped at the pop window, and
  multiplies `tf.scale = Vec3::splat(grapple_aim_marker_scale(t) * pop)`.
  The hidden branch resets `last_target = None` and `appear_age = 0.0`.
  The 0.16 s / 0.30 pop is snappier and slightly subtler than the
  attached-anchor fresh-attach pop (0.22 s / 0.35); glow, spin, position,
  visibility gating, the anchor marker and pooling are unchanged. Module
  "Look" docs and the `update_grapple_aim` doc comment updated; tests
  `grapple_aim_appear_pop_decays_to_rest`,
  `grapple_aim_appear_pop_multiplies_marker_scale` and
  `grapple_aim_appear_pop_is_snappier_than_anchor_attach_pop` added (623
  tests passed at merge).
- **Per-weapon loot highlight breath (#712)**: `loot_visual.rs` adds
  bounded constants after `LOOT_HIGHLIGHT_LIFT_M`:
  `LOOT_HIGHLIGHT_RATE_SCALE_MIN = 0.6`,
  `LOOT_HIGHLIGHT_RATE_SCALE_MAX = 1.4`,
  `LOOT_HIGHLIGHT_AMP_SCALE_MIN = 0.7`,
  `LOOT_HIGHLIGHT_AMP_SCALE_MAX = 1.3` (all `#[allow(dead_code)]` bounds
  asserted by tests). Pure helpers after `loot_beam_scale_for`:
  `loot_highlight_rate_scale(weapon_id)` (sniper 0.7, lmg 0.85, shotgun
  0.9, smg 1.3, rifle/unknown/empty 1.0) and
  `loot_highlight_amp_scale(weapon_id)` (sniper 1.25, shotgun 1.15, lmg
  1.1, smg 0.8, rifle/unknown/empty 1.0), so heavy weapons breathe slower
  and deeper and the SMG quicker and shallower;
  `loot_highlight_pulse_for(weapon_id, t)` returns 0.0 for non-finite `t`,
  else `(t * LOOT_HIGHLIGHT_PULSE_RATE * rate_scale).sin() *
  LOOT_HIGHLIGHT_PULSE_AMP * amp_scale`, reproducing
  `loot_highlight_pulse` exactly for rifle/unknown/empty ids;
  `loot_highlight_lift_for(weapon_id, highlighted, t)` is 0.0 when not
  highlighted and `LOOT_HIGHLIGHT_LIFT_M * (1.0 + pulse_for /
  (LOOT_HIGHLIGHT_PULSE_AMP * amp_scale))` when highlighted (non-finite
  `t` -> static `LOOT_HIGHLIGHT_LIFT_M`); `loot_highlight_scale_for` is
  1.0 when not highlighted and `LOOT_HIGHLIGHT_SCALE * (1.0 + pulse_for)`
  when highlighted; `loot_highlight_beam_scale_for` is `Vec3::ONE` when
  not highlighted and `LOOT_HIGHLIGHT_BEAM_SCALE * (1.0 + pulse_for)` when
  highlighted. `loot_beam_scale_for(weapon_id, highlighted, t)` now equals
  `loot_highlight_beam_scale_for(...) * loot_beam_weapon_scale(weapon_id)`.
  `update_loot_visuals` wires crate lift, crate scale and beam scale to
  `item.weapon_id`; the old non-weapon helpers `loot_highlight_pulse`,
  `loot_highlight_lift`, `loot_highlight_scale_at` and
  `loot_highlight_beam_scale_at` keep their bodies/semantics (annotated
  `#[allow(dead_code)]` like `loot_spin_y`). Module docs updated; tests
  `loot_highlight_weapon_scales_bias_heavy_and_smg`,
  `loot_highlight_pulse_for_respects_weapon_tempo_and_amp` and
  `loot_highlight_for_helpers_scale_beam_and_lift_per_weapon` added, and
  existing `loot_beam_scale_for_combines_weapon_and_highlight` updated for
  the per-weapon pulse (rifle equality with the old helper kept, sniper
  vs rifle also sampled at crest times) (626 tests passed at merge).
- **Pickup prompt fire mode and reload (#714)**: `game.rs` adds pure
  `fire_mode_label(automatic)` (`auto`/`semi`) and
  `pickup_prompt_reload_s(reload_s)` (positive finite pass-through; zero,
  negative, non-finite/NaN -> 0.0) right before `loot_pickup_prompt`.
  The prompt now renders `[E] Pick up {label} ({mag} mag, {dmg:.0} dmg,
  {mode}, {reload:.1}s reload)`, e.g. `[E] Pick up Rifle (30 mag, 25 dmg,
  auto, 1.5s reload)`, where `label` is the trimmed name with trimmed-id
  fallback, total damage is `damage * pellets.max(1)` with non-finite,
  negative or overflowing products -> 0, `mode` comes from
  `fire_mode_label(def.automatic)` and reload from
  `pickup_prompt_reload_s(def.reload_s)` formatted `{:.1}`; single-line
  deterministic ASCII. Module/function docs updated;
  `loot_pickup_prompt_formats_mag_and_total_damage` updated and
  `fire_mode_label_and_pickup_reload_guards_and_values`,
  `loot_pickup_prompt_includes_fire_mode_and_reload`,
  `loot_pickup_prompt_catalog_modes_match_defs` added (629 tests at
  merge).
- **Render toast font pop (#715)**: `render.rs` adds constants after
  `RENDER_TOAST_PULSE_RAD_PER_S`: `RENDER_TOAST_BASE_FONT_PX = 18.0`,
  `RENDER_TOAST_POP_SCALE_AMP = 0.22`, `RENDER_TOAST_POP_S = 0.24`; pure
  `render_toast_font_size(timer)` right after `render_toast_pulse_alpha`
  returns the 18 px base for non-positive/non-finite timers, else
  `elapsed = (RENDER_TOAST_S - timer).max(0.0)`, `t = (1.0 - elapsed /
  POP_S).clamp(0.0, 1.0)` and `BASE * (1.0 + AMP * t)` (peak 21.96 px at
  `timer == RENDER_TOAST_S`, timers above clamp to peak, linear decay over
  0.24 s, base for the remaining 0.2 s). `spawn_render_toast` spawns
  `FontSize::Px(RENDER_TOAST_BASE_FONT_PX)`; `update_render_toast` query
  adds `&mut TextFont` and writes `font.font_size` only when changed.
  Alpha breath, fade tail, per-setting tint and hidden behaviour
  unchanged. Module/system docs updated; tests
  `render_toast_font_size_matches_spawn_base` and
  `render_toast_font_size_pops_and_decays` added (631 tests at merge).
- **Audio toast font pop (#716)**: `audio.rs` adds constants after
  `AUDIO_TOAST_PULSE_RAD_PER_S`: `AUDIO_TOAST_BASE_FONT_PX = 18.0`,
  `AUDIO_TOAST_POP_SCALE_AMP = 0.22`, `AUDIO_TOAST_POP_S = 0.24`; pure
  `audio_toast_font_size(timer)` right after `audio_toast_pulse_alpha`
  uses the same formula against `AUDIO_TOAST_S = 1.2` (peak 21.96 px at
  arm, linear decay to 18 px over 0.24 s, 18 px base for
  non-positive/non-finite timers, timers above the lifetime clamp to
  peak). `spawn_audio_toast` spawns `FontSize::Px(AUDIO_TOAST_BASE_FONT_PX)`;
  `update_audio_toast` query adds `&mut TextFont` and writes
  `font.font_size` only when changed. Alpha breath, fade, per-state tint,
  F7/F8 key handling and hidden behaviour unchanged. Module/system docs
  updated; tests `audio_toast_font_size_matches_spawn_base` and
  `audio_toast_font_size_pops_and_decays` added (631 tests at merge).
- **Screenshot toast font pop (#718)**: `screenshot_key.rs` adds constants
  between `SCREENSHOT_TOAST_PULSE_RAD_PER_S` and `SCREENSHOT_TOAST_RGB`:
  `SCREENSHOT_TOAST_BASE_FONT_PX = 18.0`, `SCREENSHOT_TOAST_POP_SCALE_AMP =
  0.22`, `SCREENSHOT_TOAST_POP_S = 0.24`; pure
  `screenshot_toast_font_size(timer)` right after
  `screenshot_toast_pulse_alpha` returns the 18 px base for
  non-positive/non-finite timers, else
  `elapsed = (SCREENSHOT_TOAST_S - timer).max(0.0)`, `t = (1.0 - elapsed /
  SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0)` and `BASE * (1.0 + AMP * t)`
  (peak 21.96 px at
  `timer == SCREENSHOT_TOAST_S = 1.4`, timers above clamp to peak, linear
  decay to 18 px over 0.24 s, base for the fade tail; bounded
  18.0..=21.96, finite, deterministic). `spawn_screenshot_toast` spawns
  `FontSize::Px(SCREENSHOT_TOAST_BASE_FONT_PX)`; `update_screenshot_toast`
  query adds `&mut TextFont`, computes `next_size` once per frame and
  writes `font.font_size` only when changed, with the hidden early-return
  loop updated to the 4-tuple pattern. Success-green tint, breathing pulse
  alpha, fade envelope, hide gate, 72 px stacking and pooling unchanged.
  Module/system docs updated; tests
  `screenshot_toast_font_size_matches_spawn_base` and
  `screenshot_toast_font_size_pops_and_decays` added (635 tests at merge).
- **Equip toast weapon stats (#720)**: `hud.rs` gains pure
  `pub fn equip_toast_mode_label(automatic: bool) -> &'static str` (`AUTO`
  when automatic else `SEMI`, upper-case toast style, case-insensitive
  parity with the lower-case `crate::game::fire_mode_label`) and
  `pub fn equip_toast_reload_s(reload_s: f32) -> f32` (delegates to
  `crate::game::pickup_prompt_reload_s`: positive finite pass-through;
  zero, negative, non-finite or NaN -> 0.0) right before
  `equip_toast_stats_line`. `equip_toast_stats_line(def)` now renders
  `EQUIPPED  {NAME}  ({mag} MAG, {dmg:.0} DMG, {MODE}, {reload:.1}S
  RELOAD)` (previously ending at `{dmg:.0} DMG)`), keeping the
  trimmed/upper-cased name with trimmed-id fallback, total damage
  `damage * pellets.max(1)` with non-finite/negative/overflow -> 0, and
  single-line deterministic ASCII; the stats suffix now matches the
  floor-loot pickup prompt's mode and reload stats. Module/function docs
  updated; `equip_toast_stats_line_formats_mag_and_total_damage` and
  `equip_toast_stats_line_matches_catalog_weapons` updated for the new
  tail, and `equip_toast_mode_and_reload_helpers`,
  `equip_toast_stats_line_includes_mode_and_reload` added (0.34 ->
  `0.3S RELOAD`, 2.26 -> `2.3S RELOAD`, bad reloads -> `0.0S RELOAD`;
  637 tests at merge).
- **Ambient mote sway (#722)**: `ambient_fx.rs` adds constants after
  `MOTE_DRIFT_MPS`: `MOTE_SWAY_AMP_M = 0.12`,
  `MOTE_SWAY_Y_SCALE = 0.6`, `MOTE_SWAY_RATE_RAD_PER_S = 0.5`; pure
  `pub fn mote_sway(index: usize, t: f32) -> Vec3` right after
  `mote_offset` returns `Vec3::ZERO` for non-finite `t`, else
  `rate = t * MOTE_SWAY_RATE_RAD_PER_S`, per-axis phases
  `px/py/pz = hash_unit(index, salt) * TAU` (salts 0x55_00 / 0x56_00 /
  0x57_00) and
  `Vec3::new((rate + px).sin(), (rate * 0.8 + py).sin() * MOTE_SWAY_Y_SCALE, (rate * 1.1 + pz).cos()) * MOTE_SWAY_AMP_M`
  (bounded `|x|, |z| <= 0.12`, `|y| <= 0.072`, finite, deterministic,
  distinct per index). `mote_position` now computes
  `raw = mote_offset(index) + MOTE_DRIFT_MPS * t + mote_sway(index, t)`
  before the existing per-axis `wrap_axis` and `mote_alpha`, so the dust
  meanders instead of sliding in parallel lines; camera/time
  sanitisation, wrap, fade, twinkle, size twinkle, colour and the single
  merged mesh / `update_motes` stay unchanged. Module and function docs
  updated; tests `mote_sway_is_bounded_guarded_and_per_index` and
  `mote_sway_layers_onto_drift_in_mote_position` added (639 tests at
  merge).
- **HUD weapon-slot strip colour sync (#724)**: `hud.rs` adds
  `pub const WEAPON_SLOTS_COLOR: Color = Color::srgba(0.82, 0.88, 0.96,
  0.92)` (resting steel-blue spawn colour) and pure
  `pub fn weapon_slots_color(reloading: bool, low_ammo: bool, alive: bool,
  t: f32) -> Color` right after `ammo_sub_color`: when
  `reloading || (low_ammo && alive)` it delegates to
  `ammo_sub_color(reloading, low_ammo, alive, t)` (amber
  `AMMO_RELOAD_COLOR` while reloading, winning over the low pulse;
  per-channel sRGB pulse between `AMMO_LOW_COLOR` `[0.92, 0.28, 0.20]`
  and `AMMO_LOW_PULSE_COLOR` `[1.0, 0.48, 0.36]` at
  `AMMO_PULSE_RAD_PER_S = 7.0` rad/s when low on ammo, alive and not
  reloading, non-finite `t` -> midpoint), else returns
  `WEAPON_SLOTS_COLOR` (including dead players). `spawn_hud` spawns
  `WeaponSlotsText` with `WEAPON_SLOTS_COLOR`, and the
  `weapon_slots_m.is_some()` row branch in `update_hud` writes
  `c.0 = weapon_slots_color(local.reloading > 0.0, low_ammo,
  local.state.alive, t)` every frame (not gated on the ~0.1 s text
  refresh) after the existing switch font pop, so all three bottom-right
  readouts share one palette/phase; text content, 14 px base font and the
  switch font pop are unchanged. Module docs updated; tests
  `weapon_slots_color_rests_steel_and_syncs_with_ammo_state` and
  `weapon_slots_color_constants_match_spawn` added (641 tests at merge).
- **Per-weapon loot crate wobble scale (#726)**: `loot_visual.rs` adds pure
  `pub fn loot_wobble_weapon_scale(weapon_id: &str) -> f32` right after
  `loot_wobble`: sniper 0.8, lmg 0.9, shotgun 0.95, smg 1.25, rifle and
  unknown/empty ids 1.0 (always finite and positive, bounded [0.7, 1.3],
  matching the spin/highlight tempo series: heavy weapons calmer, SMG
  livelier), and pure
  `pub fn loot_wobble_for(t: f32, phase: f32, weapon_id: &str) -> (f32, f32)`
  returning `loot_wobble(t, phase)` scaled component-wise by that scale
  (non-finite `t` or `phase` still returns `(0.0, 0.0)`; rifle/unknown/empty
  reproduce `loot_wobble` exactly; bounded by `LOOT_WOBBLE_AMP_RAD * scale`
  on X and `LOOT_WOBBLE_AMP_RAD * 0.7 * scale` on Z). `update_loot_visuals`
  now computes `let (tilt_x, tilt_z) = loot_wobble_for(t, phase, &item.weapon_id);`
  for the crate rotation tilt; `loot_wobble` itself, bob/spin/beam/highlight
  helpers, materials and pooling are unchanged. Module docs updated; tests
  `loot_wobble_weapon_scale_biases_heavy_and_smg` and
  `loot_wobble_for_scales_tilt_by_weapon` added (643 tests at merge).
- **Zone-wall closing flash (#727)**: `zone_fx.rs` adds constants after
  `ZONE_WALL_INSIDE_RAD_PER_S`: `ZONE_WALL_CLOSE_FLASH_S = 0.6` s
  (countdown window), `ZONE_WALL_CLOSE_FLASH_AMP = 0.45` (peak
  fractional linear RGB brightening) and `ZONE_WALL_CLOSE_EPS_M = 1e-4`
  m (minimum radius decrease counted as shrinking). Pure
  `pub fn wall_close_flash(timer: f32) -> f32` right after
  `wall_shimmer_alpha_blend` returns 0.0 for non-positive/non-finite
  timer, else `ZONE_WALL_CLOSE_FLASH_AMP * (timer /
  ZONE_WALL_CLOSE_FLASH_S).clamp(0.0, 1.0)` (peak 0.45 at timer >= 0.6 s,
  linear decay to 0 at timer 0). Pure
  `pub fn wall_tint_rgb_flash(blend: f32, flash: f32) -> [f32; 3]` and
  `pub fn wall_base_color_flash(blend: f32, alpha: f32, flash: f32) ->
  Color` right after `wall_base_color_blend` scale each channel of
  `wall_tint_rgb_blend(blend)` by `1.0 + flash.clamp(0.0, AMP)`
  (non-finite flash -> 0, i.e. the unflashed tint) and wrap it in linear
  RGBA with the same alpha guards as `wall_base_color_blend` (non-finite
  -> 1.0, finite clamped 0..=1), matching `wall_base_color_blend` at
  flash 0. `update_zone_wall` (now `#[allow(clippy::too_many_arguments)]`)
  gains `Local<Option<f32>>` last-shown-radius and `Local<f32>` timer
  tracking: while the wall is shown a radius decrease below the previous
  shown radius minus `ZONE_WALL_CLOSE_EPS_M` tops the timer to
  `ZONE_WALL_CLOSE_FLASH_S`, otherwise the timer decays by finite
  positive `dt` clamped at 0; hidden frames reset both, so the first
  shown frame never flashes. `close_flash = wall_close_flash(*close_timer)`
  feeds `wall_base_color_flash(*blend, alpha, close_flash)`; danger
  blend step, eased shimmer alpha, visibility, wrap and tint blend
  formulas stay unchanged. Module/function docs updated; tests
  `wall_close_flash_decays_from_peak_and_guards`,
  `wall_tint_rgb_flash_brightens_tint_and_guards` and
  `wall_base_color_flash_matches_blend_at_zero_and_keeps_alpha` added
  (existing zone_fx tests untouched; 644 tests at merge).
- **Per-weapon VFX burst counts (#730)**: `vfx.rs` adds pure
  `pub fn hit_pop_spark_count_for(killed: bool, size_scale: f32) -> u32`
  and `pub fn impact_chip_count_for(on_player: bool, size_scale: f32) ->
  u32` near `hit_pop_spark_base`: each multiplies its base
  (`hit_pop_spark_base(killed)` 12 kill / 5 hit; 12 chips for player hits /
  8 for world hits) by `sanitize_impact_scale(size_scale)` (non-finite ->
  1.0, clamped 0.5..1.5), rounds to nearest and floors at 1. Scale 1.0
  (rifle/unknown/empty) returns the base exactly; results are bounded
  1..=18. `update_vfx` uses `scaled_count(impact_chip_count_for(on_player,
  scale), density)` for `ImpactBurst` chips (dust puff unchanged) and
  `scaled_count(hit_pop_spark_count_for(killed, scale), density)` for
  `HitPop` sparks, while emit speed/size args (`2.6 * scale`, `scale`;
  `hit_pop_spark_speed(killed) * scale`, `scale`) and density behaviour
  stay unchanged; heavy weapons throw more chips/sparks and the SMG fewer.
  Module, `VfxEvent` and `VfxQueue` docs updated; tests
  `hit_pop_spark_count_for_scales_base_and_guards` and
  `impact_chip_count_for_scales_base_and_guards` added (existing tests
  unchanged; 648 tests at merge).
- **Main-menu splash tint pulse (#732)**: `menu.rs` gains
  `pub const SPLASH_TINT_BASE_RGB: [f32; 3] = [1.0, 0.98, 0.28]` (classic
  splash yellow at the scale trough) and
  `pub const SPLASH_TINT_CREST_RGB: [f32; 3] = [1.0, 1.0, 0.55]` (paler,
  brighter sunlit gold at the crest) right after `SPLASH_PULSE_RAD_PER_S`;
  `SPLASH_YELLOW` now derives from `SPLASH_TINT_BASE_RGB` so the spawn
  colour and trough tint are identical. Pure
  `pub fn splash_pulse_tint(t: f32) -> [f32; 3]` right after
  `splash_pulse_scale`: non-finite `t` returns the base tint; otherwise
  `s = 0.5 + 0.5 * sin(t * SPLASH_PULSE_RAD_PER_S)` (same phase/rate as
  the scale wobble, so the scale crest is also the brightest tint) and
  each channel interpolates from base (s = 0, trough) to crest (s = 1,
  crest) - finite, bounded between base and crest, deterministic, midpoint
  at `t = 0` and `t = PI / SPLASH_PULSE_RAD_PER_S` (where scale == 1.0),
  period `TAU / SPLASH_PULSE_RAD_PER_S`. `pulse_splash` now queries
  `(&mut UiTransform, &mut TextColor), With<SplashText>`, sets the
  unchanged `tr.scale = Vec2::splat(scale)` and writes
  `color.0 = Color::srgb(tint[0], tint[1], tint[2])` only when it changed.
  Splash text, re-roll logic (`reroll_splash_on_main_open` /
  `next_splash`), scale pulse, rotation, font, shadow and all
  buttons/screens stay unchanged. Module docs updated; tests
  `splash_pulse_tint_breathes_between_base_and_crest` and
  `splash_pulse_tint_base_matches_splash_yellow` added (no existing tests
  modified; 650 tests at merge).
- **Per-weapon viewmodel landing dip (#734)**: `game.rs` gains pure
  `pub fn viewmodel_landing_scale(weapon_id: &str) -> f32` right after
  `landing_dip_offset`: sniper 1.25, lmg 1.15, shotgun 1.1, smg 0.85, rifle
  and unknown/empty ids 1.0 (heavy guns dip a little deeper than the shared
  camera on landing, the SMG stays lighter; always finite and positive,
  bounded `[0.8, 1.3]`). Pure `pub fn viewmodel_landing_offset(dip: f32,
  weapon_id: &str) -> f32` returns `landing_dip_offset(dip) *
  (viewmodel_landing_scale(weapon_id) - 1.0)`: an extra viewmodel-only
  vertical landing offset in metres (positive = downward relative to the
  camera), exactly `0.0` for rifle and unknown/empty ids, at `dip == 0.0`,
  for non-finite `dip` and beyond the clamped range of `landing_dip_offset`,
  bounded `-0.3 * LAND_DIP_MAX_M ..= 0.3 * LAND_DIP_MAX_M` (`LAND_DIP_MAX_M =
  0.07` m, so sniper +0.25x = +0.0175 m at full dip, smg -0.15x = -0.0105
  m). `update_viewmodel` computes `let land_extra =
  viewmodel_landing_offset(local.land_dip, &local.weapon.id);` and adds
  `- Vec3::Y * land_extra` to the `base` viewmodel pose (world-Y down,
  matching the camera dip direction in `update_camera`). `update_camera`,
  `landing_dip_offset`, `land_dip_decay`, `landing_dip_scale` and all
  existing viewmodel offsets (kick, bob, idle, reload, switch, sprint,
  dry-fire, lag/sway/air/strafe) are unchanged; at `local.land_dip == 0.0`
  (rest) and for rifle/unknown ids the pose is bit-identical to before.
  Module docs gain a "Viewmodel landing dip" paragraph; tests
  `viewmodel_landing_scale_per_weapon_and_catalog` and
  `viewmodel_landing_offset_scales_extra_dip_and_guards` added (existing
  tests unchanged; 652 tests at merge).
- **Per-weapon muzzle-smoke plume velocity (#736)**: `vfx.rs` adds pure
  `pub fn muzzle_smoke_plume_velocity(vel: Vec3, size_scale: f32) -> Vec3`
  right after `muzzle_smoke_life_s`: any non-finite velocity component
  returns `Vec3::ZERO`, otherwise `vel * sanitize_impact_scale(size_scale)`
  (non-finite scale -> 1.0, finite clamped 0.5..1.5; scale 1.0 returns `vel`
  exactly, so results are always finite). `emit_muzzle_smoke` samples the
  rise/drift velocity (`MUZZLE_SMOKE_RISE = 0.55`, `MUZZLE_SMOKE_DRIFT =
  0.25`) and passes it through `muzzle_smoke_plume_velocity(vel, size_scale)`
  so heavy guns' bigger puffs billow higher and wider while the SMG's tighter
  wisp rises more gently; rifle/unknown ids (1.0) keep the original velocity
  exactly. Spin (`MUZZLE_SMOKE_SPIN = 2.5`) stays identical across weapons;
  initial size, lifetime (`MUZZLE_SMOKE_LIFE_S`, `muzzle_smoke_life_scale`),
  particle params, `muzzle_smoke_scale` (sniper 1.35, shotgun 1.3, lmg 1.15,
  smg 0.8, rifle 1.0) and all other emitters are unchanged. Module docs
  (muzzle-smoke paragraph), `VfxEvent::MuzzleSmoke`, `muzzle_smoke_for`,
  the match-arm comment and `emit_muzzle_smoke` doc updated (spin only stays
  identical; rise/drift scale via the helper). Tests
  `muzzle_smoke_plume_velocity_scales_rise_and_drift` and
  `muzzle_smoke_plume_velocity_biases_heavy_and_smg` added (no existing
  tests changed; 654 tests at merge).
- **Compass outside-zone warning tint (#737)**: `hud.rs` adds
  `pub const COMPASS_COLOR: Color = Color::WHITE` and pure
  `pub fn compass_color(outside: bool, live: bool) -> Color` just before
  `status_color`: returns `status_color(true)` (the warning red-orange
  `Color::srgb(1.0, 0.35, 0.25)`) while `outside && live`, otherwise
  `COMPASS_COLOR` (white). `spawn_hud` spawns the compass `text_node` with
  `COMPASS_COLOR` (position, 16 px font, label and `CompassText` unchanged).
  The row loop's `compass_m.is_some()` branch now writes
  `c.0 = compass_color(outside_zone, local.lobby_state == 2);` per frame
  after the cached text refresh, matching the status line directly below
  (`status_color_at(...)`); the status branch and everything else are
  untouched. Module docs "Compass:" bullet updated; tests
  `compass_color_warns_red_orange_outside_live_only` and
  `compass_color_constants_match_compass_spawn` added (no existing tests
  modified; 654 tests at merge).
- **Ambient mote tint breath (#739)**: `ambient_fx.rs` adds constants after
  `MOTE_SIZE_TWINKLE_MIN`: `MOTE_TINT_COOL_PULL = 0.30` and
  `MOTE_TINT_WARM_PULL = 0.25`; pure
  `pub fn mote_tint_at(index: usize, t: f32) -> [f32; 3]` right after
  `mote_size_scale` starts from `base = mote_color(index)` and returns it
  exactly for non-finite `t` (or non-positive twinkle span), else computes
  `s = ((mote_twinkle(index, t) - MOTE_TWINKLE_MIN) / (1.0 -
  MOTE_TWINKLE_MIN)).clamp(0.0, 1.0)` (0 at twinkle trough, 1 at crest),
  `cool_k = MOTE_TINT_COOL_PULL * (1.0 - s)` and
  `warm_k = MOTE_TINT_WARM_PULL * s`, and blends each channel as
  `base + (MOTE_COOL_RGB - base) * cool_k + (MOTE_WARM_RGB - base) * warm_k`
  (a convex combination with base weight >= 0.70), so dimmer motes drift
  slightly toward pale blue-white and brighter motes slightly toward sunlit
  gold while keeping per-index base variation; always finite, every channel
  in 0.0..=1.0, deterministic. `update_motes` computes the per-frame tints
  via `std::array::from_fn(|index| mote_tint_at(index, t))` (was
  `from_fn(mote_color)`), while `build_motes_mesh` keeps the fixed
  `mote_color` base colours; wrap, fade, sway, size twinkle and pooling stay
  unchanged. Module docs updated; tests
  `mote_tint_at_breathes_warm_cool_and_guards` and
  `mote_tint_at_is_bounded_periodic_and_keeps_base_variation` added (existing
  tests unchanged; 658 tests at merge).
- **Hit flinch damage-severity scaling (#740)**: `game.rs` adds constants
  after `HIT_FLINCH_DECAY_PER_S`: `HIT_FLINCH_MIN_KICK = 0.35` and
  `HIT_FLINCH_FULL_FRAC = 0.25`; pure
  `pub fn hit_flinch_kick(prev_hp: f32, now_hp: f32, max_hp: f32) -> f32`
  right after `hit_flinch_decay` returns `0.0` when there is no drop
  (`now_hp >= prev_hp`), any input is non-finite, or `max_hp <= 0.0`;
  otherwise `frac = ((prev_hp - now_hp) / max_hp).max(0.0)`,
  `t = (frac / HIT_FLINCH_FULL_FRAC).clamp(0.0, 1.0)` and returns
  `HIT_FLINCH_MIN_KICK + (1.0 - HIT_FLINCH_MIN_KICK) * t`, so chip damage
  gives the 0.35 minimum kick, ramping linearly to full 1.0 at 25% of max
  health lost in one hit and clamping for bigger hits/death (always finite,
  bounded 0.0..=1.0, deterministic). The authoritative ack health-drop
  trigger in `net_recv` now sets `local.hit_flinch =
  hit_flinch_kick(prev_hp, local.state.health, world.cfg.max_health)` (was
  flat `1.0`). Module/field docs (`LocalPlayer::hit_flinch`) updated;
  `hit_flinch_pitch` / `hit_flinch_roll` / `hit_flinch_decay`
  (`HIT_FLINCH_PITCH_RAD = 0.012`, `HIT_FLINCH_ROLL_RAD = 0.008`,
  `HIT_FLINCH_DECAY_PER_S = 6.0`) and shield-only no-flinch behaviour stay
  unchanged. Tests `hit_flinch_kick_scales_with_health_drop_and_guards` and
  `hit_flinch_kick_feeds_pitch_and_roll_scaling` added (existing tests
  unchanged; 658 tests at merge).
- **Impact dust puff size scaling (#742)**: `vfx.rs` adds constant
  `IMPACT_DUST_SCALE_DAMP = 0.5` and pure
  `pub fn impact_dust_scale(size_scale: f32) -> f32` right after
  `impact_chip_count_for`:
  `1.0 + (sanitize_impact_scale(size_scale) - 1.0) * IMPACT_DUST_SCALE_DAMP`.
  `sanitize_impact_scale` maps non-finite input to 1.0 and clamps finite
  values to 0.5..=1.5, so the damped scale is bounded 0.75..=1.25 (sniper
  1.4 -> 1.2, shotgun 1.3 -> 1.15, lmg 1.15 -> 1.075, smg 0.8 -> 0.9);
  rifle/unknown/empty 1.0 returns exactly 1.0, non-finite falls back to
  1.0, and the result is always finite, positive and deterministic. The
  `VfxEvent::ImpactBurst` arm of `emit_event` (called from `update_vfx`)
  now passes `impact_dust_scale(size_scale)` as the dust `emit_burst` size
  scale (was literal `1.0`), while the dust count `scaled_count(3,
  density)`, dust speed `0.8`, chips (count, `2.6 * scale` throw speed,
  `scale` size) and all other arms stay unchanged. Module docs,
  `VfxEvent::ImpactBurst` and `VfxQueue::impact_burst_for` docs updated;
  tests `impact_dust_scale_dampens_weapon_scale_and_guards` and
  `impact_dust_scale_deviation_is_half_the_chip_scale` added (existing
  tests unchanged; 662 tests at merge).
- **Headshot multiplier in pickup prompt and equip toast (#744)**: `game.rs`
  adds pure `pub fn pickup_prompt_headshot_mult(headshot_mult: f32) -> f32`
  right after `pickup_prompt_reload_s`: non-finite input (NaN/infinity)
  returns 1.0, finite values clamp to `1.0..=10.0` (so 1.8/2.0/2.5 pass
  through, 0.5 clamps to 1.0 and 25 to 10.0). `loot_pickup_prompt` now
  renders `[E] Pick up {label} ({mag} mag, {dmg:.0} dmg, {mode}, {reload:.1}s
  reload, {hs:.1}x head)` with `hs =
  pickup_prompt_headshot_mult(def.headshot_mult)`; the existing
  name/damage/mode/reload guards stay unchanged. `hud.rs` adds pure
  `pub fn equip_toast_headshot_mult(headshot_mult: f32) -> f32` right after
  `equip_toast_reload_s`, delegating to
  `crate::game::pickup_prompt_headshot_mult` so both readouts agree.
  `equip_toast_stats_line` now renders `EQUIPPED  {NAME}  ({mag} MAG,
  {dmg:.0} DMG, {MODE}, {reload:.1}S RELOAD, {hs:.1}X HEAD)` with `hs =
  equip_toast_headshot_mult(def.headshot_mult)`; the existing
  trim/upper-case/damage/mode/reload guards stay unchanged. Module docs
  ("Floor-loot prompt" paragraph, "Equip toast" bullet) and function docs
  updated; tests `pickup_prompt_headshot_mult_guards_and_clamps`,
  `loot_pickup_prompt_includes_headshot_multiplier` and
  `equip_toast_headshot_matches_pickup_prompt` added (existing prompt and
  equip toast tests updated for the new tail; 665 tests at merge).
- **Per-weapon viewmodel sprint-pose easing rate (#764)**: `game.rs` adds
  pure `pub fn viewmodel_sprint_response_scale(weapon_id: &str) -> f32`
  right after `sprint_pose_step`: sniper 0.85, shotgun 0.9, lmg 0.95, smg
  1.25, rifle and unknown/empty ids 1.0 (bounded [0.8, 1.3]), so heavy
  weapons ease into and out of the sprint carry pose a little slower while
  the SMG snaps in and out quicker (mirrors `viewmodel_kick_recovery_scale`,
  `cam_punch_recovery_scale` and `dry_fire_recovery_scale`). Pure
  `pub fn sprint_pose_step_for(current: f32, target: f32, dt: f32,
  weapon_id: &str) -> f32` scales positive finite `dt` by
  `viewmodel_sprint_response_scale(weapon_id)` and delegates to unchanged
  `sprint_pose_step`, preserving every guard (non-finite current/target,
  non-finite or non-positive `dt`, 0.0..=1.0 clamp and the 1e-6 target snap)
  while easing at `SPRINT_POSE_RESPONSE_PER_S * scale` per second (base
  8.0/s); rifle/unknown/empty ids reproduce `sprint_pose_step` exactly.
  `update_viewmodel` now calls `sprint_pose_step_for(viewmodel.sprint_pose,
  sprint_pose_target(local.state.move_state), dt, &local.weapon.id)` in
  place of `sprint_pose_step(...)`; pose amplitude scaling
  (`viewmodel_sprint_scale`, `viewmodel_sprint_pose`), offsets, roll cant
  and all constants stay unchanged. Module docs ("Viewmodel sprint pose"
  paragraph), `Viewmodel::sprint_pose` field doc and
  `SPRINT_POSE_RESPONSE_PER_S` doc updated; tests
  `viewmodel_sprint_response_scale_per_weapon_and_catalog` and
  `sprint_pose_step_for_scales_response_and_guards` added (60 Hz ease-in
  settle frames: smg 76, rifle 97, sniper 116; ease-out: sniper 115,
  shotgun 109, lmg 103, rifle/empty/unknown 97, smg 76; 686 tests at merge).
- **Per-weapon reload-complete flash window (#766)**: `hud.rs` adds pure
  `pub fn reload_flash_duration_scale(weapon_id: &str) -> f32`: sniper 1.25,
  shotgun 1.15, lmg 1.1, smg 0.85, rifle and unknown/empty ids 1.0 (same
  mapping as `crosshair_hit_pop_weapon_scale`, bounded [0.8, 1.3]), and
  `pub fn reload_flash_duration_for(weapon_id: &str) -> f32` =
  `RELOAD_COMPLETE_FLASH_S * reload_flash_duration_scale(weapon_id)` (rifle
  and unknown/empty ids exactly 0.18 s; sniper 0.225 s, shotgun 0.207 s,
  lmg 0.198 s, smg 0.153 s; bounded [0.153, 0.225]). `pub fn
  reload_flash_alpha_for(timer, weapon_id) -> f32` delegates exactly to
  `reload_flash_alpha(timer)` when the scale is 1.0; otherwise non-finite
  or non-positive timers give 0.0 and finite timers give `(timer /
  reload_flash_duration_for(weapon_id)).clamp(0.0, 1.0)`.
  `pub fn reload_flash_color_for(timer, weapon_id) -> Color` delegates
  exactly to `reload_flash_color(timer)` at scale 1.0; otherwise
  `RELOAD_BAR_DONE_COLOR` RGB with alpha
  `done.alpha * reload_flash_alpha_for(timer, weapon_id)`. `pub fn
  ammo_font_size_for(reload_flash_timer, weapon_id) -> f32` right after
  `ammo_font_size` delegates exactly to `ammo_font_size` at scale 1.0;
  otherwise non-finite or non-positive timers return `AMMO_BASE_FONT_PX`
  (42 px) and finite timers give `AMMO_BASE_FONT_PX * (1.0 +
  AMMO_RELOAD_POP_SCALE_AMP * (timer /
  reload_flash_duration_for(weapon_id)).clamp(0.0, 1.0))` (peak 49.56 px,
  base 42 px, bounds 42..=49.56). Each weapon's flash decays linearly from
  full to zero over its own window, so heavier weapons keep the pale-gold
  bar flash and ammo-digit punch on screen longer while the SMG's
  confirmation snaps past quicker. `update_reload_bar` derives `weapon_id`
  from `LocalPlayer.weapon.id`, arms `h.reload_flash_timer =
  reload_flash_duration_for(weapon_id)`, computes `flash =
  reload_flash_alpha_for(flash_timer, weapon_id)` and uses
  `reload_flash_color_for(flash_timer, weapon_id)` for flash-only frames;
  `update_hud`'s ammo-digit punch uses
  `ammo_font_size_for(hud.reload_flash_timer, &local.weapon.id)`. Existing
  `reload_flash_alpha`, `reload_flash_color`, `ammo_font_size` and
  `RELOAD_COMPLETE_FLASH_S = 0.18` stay unchanged. Module reload-bar
  bullet and `RELOAD_COMPLETE_FLASH_S` / `AMMO_BASE_FONT_PX` /
  `AMMO_RELOAD_POP_SCALE_AMP` / `update_reload_bar` docs updated; tests
  `reload_flash_duration_scale_per_weapon_and_bounds`,
  `reload_flash_duration_for_values_and_bounds`,
  `reload_flash_alpha_for_and_color_for_parity_and_scaling` and
  `ammo_font_size_for_scales_punch_window` added (690 tests at merge).
- **Cloud drift wind gust (#768)**: `sky.rs` adds `LOW_CLOUD_GUST_AMP_M =
  0.8` and `LOW_CLOUD_GUST_RAD_PER_S = 0.25` (low layer) plus
  `HIGH_CLOUD_GUST_AMP_M = 1.2` and `HIGH_CLOUD_GUST_RAD_PER_S = 0.3`
  (high layer) right after `HIGH_CLOUD_DRIFT_MPS`, and pure
  `cloud_drift_offset(elapsed, base_speed_mps, gust_amp_m,
  gust_rate_rad_per_s)` = `e * base_speed_mps + gust_amp_m * sin(e *
  gust_rate_rad_per_s)` with `e = elapsed.max(0.0)` (negative elapsed
  clamps to 0; any non-finite input returns 0.0), plus pure
  `cloud_drift_x(..., wrap_span_m)` = `cloud_drift_offset(...) %
  wrap_span_m - wrap_span_m * 0.5` (any non-finite input or non-finite/
  non-positive span returns 0.0; at elapsed 0.0 with the 320 m span still
  exactly -160 m). `drift_clouds` now calls `cloud_drift_x` for both
  layers with the unchanged `CLOUD_DRIFT_WRAP_SPAN_M = 320.0`: low
  0.4 m/s base + 0.8 m gust at 0.25 rad/s (instantaneous speed 0.2..0.6
  m/s), high 0.75 m/s base + 1.2 m gust at 0.3 rad/s (0.39..1.11 m/s), so
  both always drift forward; `centre_x` lookup, translation writes, mesh
  data and breath/tint phases are unchanged. Module cloud paragraph,
  gust constant docs, `cloud_drift_offset` / `cloud_drift_x` /
  `drift_clouds` docs updated; tests `cloud_drift_offset_gust_and_guards`
  and `cloud_drift_x_wraps_bounds_and_guards` added (692 tests at merge).
- **Per-weapon slide camera-tilt easing rate (#770)**: `game.rs` adds pure
  `pub fn slide_tilt_response_scale(weapon_id: &str) -> f32` right after
  `slide_tilt_step`, before `slide_camera_roll`: sniper 0.85, shotgun 0.9,
  lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0 (always finite and
  positive, bounded [0.8, 1.3]), so heavy weapons lean into and out of the
  slide roll a little slower while the SMG snaps in and out quicker
  (mirrors `viewmodel_sprint_response_scale`,
  `viewmodel_kick_recovery_scale` and `cam_punch_recovery_scale`). Pure
  `pub fn slide_tilt_step_for(current: f32, target: f32, dt: f32,
  weapon_id: &str) -> f32` scales positive finite `dt` by
  `slide_tilt_response_scale(weapon_id)` and delegates to unchanged
  `slide_tilt_step`, preserving every guard (non-finite current snaps to
  the clamped target, non-finite target or non-finite/non-positive `dt`
  holds the clamped current, result clamped 0.0..=1.0) while easing at
  `SLIDE_TILT_RESPONSE_PER_S * scale` per second (base 9.0/s);
  rifle/unknown/empty ids reproduce `slide_tilt_step` exactly. `update_viewmodel`
  now calls `slide_tilt_step_for(local.slide_tilt,
  slide_tilt_target(local.state.move_state), dt, &local.weapon.id)` in
  place of `slide_tilt_step(...)`; `slide_tilt_step`, `slide_camera_roll`,
  `SLIDE_ROLL_RAD`, `slide_tilt_target` and all offsets stay unchanged.
  `LocalPlayer::slide_tilt` field doc, `SLIDE_TILT_RESPONSE_PER_S` doc and
  the nearby `update_viewmodel` comment updated; tests
  `slide_tilt_response_scale_per_weapon_and_catalog` and
  `slide_tilt_step_for_scales_response_and_guards` added (60 Hz frames to
  reach 0.9 ease-in: smg 12, rifle 15, sniper 17; 694 tests at merge).
- **Per-weapon low-ammo pulse rate (#772)**: `hud.rs` adds pure
  `pub fn low_ammo_pulse_rate_scale(weapon_id: &str) -> f32` right after
  `ammo_bar_color`: sniper 0.8, shotgun 0.85, lmg 0.9, smg 1.3, rifle and
  unknown/empty ids 1.0 (always finite and positive, bounded [0.8, 1.3]),
  so the SMG's low-ammo warning pulses faster and heavy single-shot guns
  calmer. Pure `pub fn low_ammo_pulse_rate_for(weapon_id: &str) -> f32` =
  `AMMO_PULSE_RAD_PER_S * low_ammo_pulse_rate_scale(weapon_id)`: rifle and
  unknown/empty ids exactly 7.0 rad/s; sniper 5.6, shotgun 5.95, lmg 6.3,
  smg 9.1 rad/s (bounded [5.6, 9.1]). Pure `ammo_bar_low_color_for(t,
  weapon_id)` and `ammo_bar_color_for(reloading, reload_s, low_ammo,
  alive, progress, t, weapon_id)` (with
  `#[allow(clippy::too_many_arguments)]`) sit right after
  `ammo_bar_color`, and `ammo_color_for(reloading, low_ammo, alive, t,
  weapon_id)`, `ammo_sub_color_for(...)` and
  `weapon_slots_color_for(reloading, low_ammo, alive, t, weapon_id)` sit
  right after their base helpers. Each `_for` helper delegates exactly to
  the unchanged base helper (`ammo_bar_low_color`, `ammo_bar_color`,
  `ammo_color`, `ammo_sub_color`, `weapon_slots_color`) when
  `low_ammo_pulse_rate_scale(weapon_id) == 1.0` (rifle/unknown/empty ids),
  keeping the base helpers reachable at runtime; otherwise it keeps the
  same branches (amber reload wins, resting colours/white/idle unchanged)
  and replaces the pulse with `s = 0.5 + 0.5 * sin(t *
  low_ammo_pulse_rate_for(weapon_id))` (non-finite `t` treated as 0.0 ->
  midpoint) across the same palettes (`AMMO_LOW_COLOR` ->
  `AMMO_LOW_PULSE_COLOR` for counter/subline/slots; `AMMO_BAR_LOW_COLOR`
  -> `AMMO_BAR_LOW_PULSE_COLOR` for the ammo-panel bar). `update_hud`'s
  four readout sites (ammo-bar fill, big ammo counter, ammo subline,
  weapon slot strip) now call the `_for` helpers with `&local.weapon.id`,
  so all readouts stay in phase at the equipped weapon's pulse rate.
  Existing base helpers and constants (`AMMO_PULSE_RAD_PER_S = 7.0` etc.)
  stay unchanged. `AMMO_PULSE_RAD_PER_S` doc, module docs for the ammo
  counter/subline, weapon slots and ammo-panel bar, and nearby comments
  updated; tests `low_ammo_pulse_rate_scale_and_rate_per_weapon`,
  `ammo_colors_for_delegate_at_baseline_and_guards` and
  `ammo_colors_for_pulse_at_per_weapon_rate` added (697 tests at merge).
- **Per-weapon viewmodel strafe-lag easing rate (#774)**: `game.rs` adds pure
  `pub fn viewmodel_strafe_lag_response_scale(weapon_id: &str) -> f32` right
  after `viewmodel_strafe_lag_step`, before `viewmodel_strafe_lag_step_for`:
  sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle and unknown/empty ids
  1.0 (always finite and positive, bounded [0.8, 1.3]), so heavy weapons
  trail into and out of the strafe inertia lag a little slower while the SMG
  snaps in and out quicker (same mapping as `slide_tilt_response_scale`,
  `viewmodel_sprint_response_scale` and the recovery scales). Pure
  `pub fn viewmodel_strafe_lag_step_for(current: f32, target: f32, dt: f32,
  weapon_id: &str) -> f32` scales positive finite `dt` by
  `viewmodel_strafe_lag_response_scale(weapon_id)` and delegates to unchanged
  `viewmodel_strafe_lag_step`, preserving every guard (non-finite current
  snaps to the clamped finite target or 0.0, non-finite target or
  non-finite/non-positive `dt` holds the clamped current, clamp to
  `-VIEWMODEL_STRAFE_LAG_MAX_M..=VIEWMODEL_STRAFE_LAG_MAX_M`, and the 1e-6
  target-zero snap) while easing at `VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S *
  scale` per second (base 10.0/s); rifle/unknown/empty ids reproduce
  `viewmodel_strafe_lag_step` exactly. `update_viewmodel` now calls
  `viewmodel_strafe_lag_step_for(viewmodel.strafe_lag, lag_target, dt,
  &local.weapon.id)` in place of `viewmodel_strafe_lag_step(...)`; the lag
  amplitude/target (`VIEWMODEL_STRAFE_LAG_MAX_M`,
  `viewmodel_strafe_lag_target`) and `viewmodel_lag_scale` stay unchanged.
  `Viewmodel::strafe_lag` field doc, `VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S`
  doc, the module inertia/lag paragraph and the call-site comment updated;
  tests `viewmodel_strafe_lag_response_scale_per_weapon_and_catalog` and
  `viewmodel_strafe_lag_step_for_scales_response_and_guards` added (60 Hz
  frames to reach 90% of max easing: smg 10, rifle 13, sniper 16; ease-out
  ends at exactly 0.0 within 120 frames for every id; 699 tests at merge).
- **Zone-wall boundary-breach flash (#775)**: `zone_fx.rs` adds
  `pub const ZONE_WALL_BREACH_FLASH_S: f32 = 0.45` and
  `pub const ZONE_WALL_BREACH_FLASH_AMP: f32 = 0.35` right after
  `ZONE_WALL_CLOSE_EPS_M`, plus pure helpers after `wall_close_flash`:
  `wall_breach_flash(timer)` returns 0.0 for non-finite or non-positive
  timers, else `ZONE_WALL_BREACH_FLASH_AMP * (timer /
  ZONE_WALL_BREACH_FLASH_S).clamp(0.0, 1.0)` (peak 0.35 at `timer >= 0.45`,
  linear decay to 0; the amp is kept below
  `ZONE_WALL_CLOSE_FLASH_AMP = 0.45` so the existing flash clamp in
  `wall_tint_rgb_flash` never truncates it); `wall_breach_edge(prev_outside,
  outside)` is `prev_outside == Some(false) && outside` (true only on an
  inside-to-outside edge while the wall is shown; `None` on the first shown
  frame or after hidden never fires); `wall_flash_combined(close_flash,
  breach_flash)` takes the larger of the two values, each clamped to
  `0.0..=ZONE_WALL_CLOSE_FLASH_AMP` with any non-finite input treated as
  0.0 (bounded 0.0..=0.45, finite and deterministic). `update_zone_wall`
  gains `last_outside: Local<Option<bool>>` and `breach_timer:
  Local<f32>`: while the wall is shown an inside-to-outside edge arms
  `breach_timer = ZONE_WALL_BREACH_FLASH_S`, otherwise a positive finite
  `dt` decays it toward 0.0 and a non-finite timer resets to 0.0, then
  `last_outside = Some(outside)`; while hidden both reset (`None` / 0.0).
  `flash = wall_flash_combined(wall_close_flash(*close_timer),
  wall_breach_flash(*breach_timer))` feeds `wall_base_color_flash(*blend,
  alpha, flash)`; the closing-flash top-up/decay logic, danger blend,
  pulse, `wall_close_flash`, `wall_tint_rgb_flash` and
  `wall_base_color_flash` are unchanged. Module "Breach flash" paragraph,
  constant docs and `update_zone_wall` doc updated; tests
  `wall_breach_flash_decays_from_peak_and_guards`,
  `wall_breach_edge_only_fires_on_inside_to_outside` and
  `wall_flash_combined_caps_takes_max_and_guards` added (existing tests
  unchanged; 702 tests at merge).
- **Loot beacon shimmer (#778)**: `loot_visual.rs` adds
  `pub const LOOT_BEAM_SHIMMER_AMP: f32 = 0.06` and
  `pub const LOOT_BEAM_SHIMMER_RATE_RAD_PER_S: f32 = 2.6` right after
  `LOOT_BEAM_BASE_ABOVE_HOVER_M` near the beam constants (before
  `LOOT_HIGHLIGHT_SCALE`), plus pure
  `pub fn loot_beam_shimmer(t: f32, phase: f32) -> f32` after
  `loot_beam_scale_for`: returns exactly `1.0` for non-finite `t` or
  `phase`; otherwise `1.0 + LOOT_BEAM_SHIMMER_AMP *
  (t * LOOT_BEAM_SHIMMER_RATE_RAD_PER_S + phase).sin()`, bounded
  `0.94..=1.06`, positive, periodic with period
  `TAU / LOOT_BEAM_SHIMMER_RATE_RAD_PER_S` (~2.4 s), finite and
  deterministic. Wired in the `update_loot_visuals` loop:
  `btf.scale = loot_beam_scale_for(&item.weapon_id, highlighted, t) *
  Vec3::splat(loot_beam_shimmer(t, phase))` using the existing per-slot
  `phase = i as f32 * 0.9`, so every visible beacon shimmers gently out of
  phase, layered uniformly across X/Y/Z on top of the per-weapon base beacon
  scale and the highlighted-slot highlight breathing; beam position/height
  centring, crate transforms, highlight lift/bob/spin/wobble and existing
  helpers (`loot_beam_scale_for` etc.) stay unchanged. Module "Marker
  beams"/"Pickup highlight" paragraphs and the loop comment updated; tests
  `loot_beam_shimmer_bounded_guarded_and_periodic` and
  `loot_beam_shimmer_layers_onto_beam_scale` added (existing tests
  unchanged; 704 tests at merge).
- **Ambient mote shared wind gust (#779)**: `ambient_fx.rs` adds
  `pub const MOTE_GUST_AMP_M: f32 = 0.22`, `MOTE_GUST_Y_FACTOR: f32 =
  0.25`, `MOTE_GUST_Z_FACTOR: f32 = 0.35` and `MOTE_GUST_RAD_PER_S: f32 =
  0.32` right after `MOTE_SWAY_RATE_RAD_PER_S`, plus pure
  `pub fn mote_gust(t: f32) -> Vec3` after `mote_sway`: non-finite `t` ->
  `Vec3::ZERO`; otherwise with `p = t * MOTE_GUST_RAD_PER_S`,
  `Vec3::new(p.sin(), (p * 2.0 + 0.7).sin() * MOTE_GUST_Y_FACTOR,
  (p * 3.0 + 1.9).sin() * MOTE_GUST_Z_FACTOR) * MOTE_GUST_AMP_M`, bounded
  `|x| <= 0.22` m, `|y| <= 0.055` m, `|z| <= 0.077` m, periodic with period
  `TAU / 0.32` (~19.6 s), shared identically by every mote. Wired in
  `mote_position`: `raw = mote_offset(index) + MOTE_DRIFT_MPS * t +
  mote_sway(index, t) + mote_gust(t)` before the per-axis `wrap_axis`, so the
  whole dust cloud surges gently together; module docs gained a "Shared
  gust" paragraph after "Gentle sway" and the `mote_position` doc updated;
  `update_motes` and `build_motes_mesh` stay unchanged. Existing composition
  test `mote_sway_layers_onto_drift_in_mote_position` had only its expected
  `raw` expression updated to include `+ mote_gust(t)` (all assertions
  kept); tests `mote_gust_is_shared_bounded_periodic_and_guarded` and
  `mote_position_includes_shared_gust_before_wrap` added (706 tests at
  merge).
- **Per-weapon camera strafe-bank easing rate (#781)**: `game.rs` adds pure
  `pub fn strafe_lean_response_scale(weapon_id: &str) -> f32` right after
  `strafe_lean_step`: sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle
  and unknown/empty ids 1.0 (always finite and positive, bounded [0.8, 1.3]),
  so heavy weapons bank into and out of strafing a little slower while the
  SMG banks quicker (mirrors `slide_tilt_response_scale`,
  `viewmodel_strafe_lag_response_scale` and
  `viewmodel_sprint_response_scale`). Pure
  `pub fn strafe_lean_step_for(current: f32, target: f32, dt: f32,
  weapon_id: &str) -> f32` scales positive finite `dt` by
  `strafe_lean_response_scale(weapon_id)` and delegates to unchanged
  `strafe_lean_step`, preserving every guard (non-finite current snaps to
  the clamped finite target or 0.0, non-finite target or non-finite/
  non-positive `dt` holds the clamped current, clamp to
  `-STRAFE_ROLL_RAD..=STRAFE_ROLL_RAD`) while easing at
  `STRAFE_LEAN_RESPONSE_PER_S * scale` per second (base 9.0/s);
  rifle/unknown/empty ids reproduce `strafe_lean_step` exactly.
  `update_camera` now calls `local.strafe_lean =
  strafe_lean_step_for(local.strafe_lean, lean_target, dt,
  &local.weapon.id)` in place of `strafe_lean_step(...)`; `strafe_lean_step`,
  `strafe_lean_target`, `STRAFE_ROLL_RAD`, target computation and roll
  application stay unchanged. `LocalPlayer::strafe_lean` field doc,
  `STRAFE_LEAN_RESPONSE_PER_S` doc and the nearby `update_camera` comment
  updated (no module-doc strafe-bank mention existed, so none changed);
  tests `strafe_lean_response_scale_per_weapon_and_catalog` and
  `strafe_lean_step_for_scales_response_and_guards` added (60 Hz frames to
  reach 90% of max easing: smg 12, rifle 15, sniper 17; existing tests
  unchanged; 708 tests at merge).
- **Crosshair tick pop kill-confirm boost (#783)**: `hud.rs` adds pure
  `pub fn crosshair_hit_pop_event(hitmarker_timer: f32, weapon_id: &str,
  killed: bool) -> f32` right after `crosshair_hit_pop_for`: body hits
  (`killed == false`) delegate exactly to `crosshair_hit_pop_for`
  (bit-identical), while kill confirms multiply the tick pop by
  `HIT_KILL_POP_BOOST` (1.25); non-positive or non-finite timers still
  return 0.0 for both, and kill peaks at the full 0.1 s `CROSS_HIT_POP_S`
  window are rifle 6.25 px, sniper 7.8125 px, SMG 5.3125 px (absolute max
  sniper kill `CROSS_HIT_POP_PX` (5.0) * 1.3 * 1.25 = 8.125 px). Pure
  `pub fn crosshair_hit_pop_cap_for(weapon_id: &str, killed: bool) -> f32`
  returns `CROSS_HIT_POP_PX * crosshair_hit_pop_weapon_scale(weapon_id) *
  (HIT_KILL_POP_BOOST if killed else 1.0)`: body caps rifle 5.0, sniper
  6.25, SMG 4.25; kill caps rifle 6.25, sniper 7.8125, SMG 5.3125; always
  finite and positive, bounded [4.0, 8.125]. `update_hud` now computes the
  hit pop via `crosshair_hit_pop_event(local.hitmarker_timer,
  &local.weapon.id, local.last_hit_killed)` and clamps the crosshair gap
  to `CROSS_CAP_PX + crosshair_hit_pop_cap_for(&local.weapon.id,
  local.last_hit_killed)` (the now-unused `hit_pop_scale` binding was
  removed). Existing `crosshair_hit_pop`,
  `crosshair_hit_pop_weapon_scale`, `crosshair_hit_pop_for`,
  `CROSS_HIT_POP_PX` and `CROSS_HIT_POP_S` stay unchanged. Module docs
  hitmarker bullet and the nearby `update_hud` comment updated; tests
  `crosshair_hit_pop_event_kill_boost_and_body_parity` and
  `crosshair_hit_pop_cap_for_body_and_kill` added (existing tests
  unchanged; 710 tests at merge).
- **Per-weapon viewmodel air-lag easing rate (#785)**: `game.rs` adds pure
  `pub fn viewmodel_air_lag_response_scale(weapon_id: &str) -> f32` right
  after `viewmodel_air_lag_step`: sniper 0.85, shotgun 0.9, lmg 0.95, smg
  1.25, rifle and unknown/empty ids 1.0 (always finite and positive, bounded
  [0.8, 1.3]), so heavy weapons trail into and out of the airborne inertia
  lag a little slower while the SMG snaps in and out quicker (mirrors
  `viewmodel_strafe_lag_response_scale`, `strafe_lean_response_scale` and
  `slide_tilt_response_scale`). Pure
  `pub fn viewmodel_air_lag_step_for(current: f32, target: f32, dt: f32,
  weapon_id: &str) -> f32` scales positive finite `dt` by
  `viewmodel_air_lag_response_scale(weapon_id)` and delegates to unchanged
  `viewmodel_air_lag_step`, preserving every guard (non-finite current snaps
  to the clamped finite target or 0.0, non-finite target or non-finite/
  non-positive `dt` holds the clamped current, clamp to
  `-VIEWMODEL_AIR_LAG_MAX_M..=VIEWMODEL_AIR_LAG_MAX_M`, the 1e-6 target-zero
  snap) while easing at `VIEWMODEL_AIR_LAG_RESPONSE_PER_S * scale` per second
  (base 9.0/s); rifle/unknown/empty ids reproduce `viewmodel_air_lag_step`
  exactly. `update_viewmodel` now calls
  `viewmodel_air_lag_step_for(viewmodel.air_lag, air_target, dt,
  &local.weapon.id)` in place of `viewmodel_air_lag_step(...)`; the lag
  amplitude/target (`VIEWMODEL_AIR_LAG_MAX_M`,
  `VIEWMODEL_AIR_LAG_REF_SPEED_MPS`, `viewmodel_air_lag_target`) and
  `viewmodel_lag_scale` stay unchanged. Module lag clause,
  `Viewmodel::air_lag` field doc, `VIEWMODEL_AIR_LAG_RESPONSE_PER_S` doc and
  the nearby comment updated; tests
  `viewmodel_air_lag_response_scale_per_weapon_and_catalog` and
  `viewmodel_air_lag_step_for_scales_response_and_guards` added (60 Hz frames
  to reach 90% of max easing: smg 12, rifle 15, sniper 17, asserted exact;
  ease-out ends at exactly 0.0 within 120 frames for every id; existing tests
  unchanged; 712 tests at merge).
- **Per-weapon equip-toast pulse rate (#787)**: `hud.rs` adds pure
  `pub fn equip_toast_pulse_rate_scale(weapon_id: &str) -> f32` right after
  `equip_toast_pulse_alpha`: sniper 0.8, shotgun 0.85, lmg 0.9, smg 1.3,
  rifle and unknown/empty ids 1.0 (always finite and positive, bounded
  [0.8, 1.3]), so the SMG's equip confirmation breathes faster while heavy
  guns stay calmer. Pure
  `pub fn equip_toast_pulse_rate_for(weapon_id: &str) -> f32` returns
  `EQUIP_TOAST_PULSE_RAD_PER_S * equip_toast_pulse_rate_scale(weapon_id)`:
  rifle/unknown/empty exactly 6.0 rad/s; sniper 4.8, shotgun 5.1, lmg 5.4,
  smg 7.8 rad/s (bounded [4.8, 7.8], finite and positive). Pure
  `pub fn equip_toast_pulse_alpha_for(timer: f32, duration: f32, t: f32,
  weapon_id: &str) -> f32` delegates bit-exactly to unchanged
  `equip_toast_pulse_alpha(timer, duration, t)` when the rate scale is 1.0
  (rifle/unknown/empty); otherwise it uses the same fade envelope
  `equip_toast_alpha(timer, duration)` (0.0 when the envelope is zero) times
  `EQUIP_TOAST_PULSE_MIN + (1.0 - EQUIP_TOAST_PULSE_MIN) * (0.5 + 0.5 *
  sin(t * equip_toast_pulse_rate_for(weapon_id)))` (non-finite `t` treated
  as 0.0 -> midpoint factor), bounded 0.0..=1.0. `update_hud`'s equip-toast
  row now calls `equip_toast_pulse_alpha_for(hud.equip_toast_timer,
  EQUIP_TOAST_S, t, &local.weapon.id)` in place of
  `equip_toast_pulse_alpha(...)`; the base helper, `EQUIP_TOAST_PULSE_MIN`
  (0.78), `EQUIP_TOAST_PULSE_RAD_PER_S` (6.0), font pop
  (`equip_toast_font_size`), colour, stats line and visibility logic stay
  unchanged. Module equip-toast mention, `EQUIP_TOAST_PULSE_RAD_PER_S` doc
  and the nearby row comment updated; tests
  `equip_toast_pulse_rate_scale_and_rate_per_weapon`,
  `equip_toast_pulse_alpha_for_delegates_at_baseline_and_guards` and
  `equip_toast_pulse_alpha_for_pulses_at_per_weapon_rate` added (existing
  tests unchanged; 715 tests at merge).
- **Grapple aim marker appearance glow flash (#789)**: `grapple_aim.rs` adds
  `pub const GRAPPLE_AIM_APPEAR_GLOW_AMP: f32 = 0.35` right after
  `GRAPPLE_AIM_APPEAR_POP_AMP`, plus pure
  `pub fn grapple_aim_appear_glow(age: f32) -> f32` between
  `grapple_aim_appear_pop` and `grapple_aim_glow`: non-finite `age` or
  `age >= GRAPPLE_AIM_APPEAR_POP_S` returns 1.0; `age <= 0.0` returns
  `1.0 + AMP` (1.35); otherwise
  `1.0 + AMP * (1.0 - (age / S).clamp(0.0, 1.0))`, decaying linearly back
  to 1.0 over the 0.16 s window in sync with the existing 1.30x
  `grapple_aim_appear_pop`, bounded 1.0..=1.35, finite and deterministic.
  `update_grapple_aim` computes `glow_boost = grapple_aim_appear_glow(
  *appear_age)` next to `pop` and multiplies the sRGB channels of
  `mat.base_color` and `mat.emissive` (from `grapple_aim_glow(t)`) by it,
  so a fresh aim anchor flashes 1.35x brighter on appear then settles into
  the normal pulsing glow. Transform/spin/visibility/appear-age logic, the
  hidden branch, the attached-anchor marker (`update_grapple_anchor`) and
  existing helpers (`grapple_aim_appear_pop`, `grapple_aim_glow`,
  `grapple_aim_marker_scale`) stay unchanged. Module "Look" paragraph,
  `update_grapple_aim` doc comment and constant/helper docs updated; tests
  `grapple_aim_appear_glow_flashes_and_guards` and
  `grapple_aim_appear_glow_scales_glow_colors` added (existing tests
  unchanged; 717 tests at merge).
- **Per-weapon hit-flinch recovery rate (#791)**: `game.rs` adds pure
  `pub fn hit_flinch_recovery_scale(weapon_id: &str) -> f32` right after
  `hit_flinch_decay`: sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle
  and unknown/empty ids 1.0 (always finite and positive, bounded [0.8, 1.3]),
  so heavy weapons take a touch longer to settle from a hit flinch while the
  SMG recovers quicker (mirrors `viewmodel_kick_recovery_scale`,
  `cam_punch_recovery_scale` and `dry_fire_recovery_scale`). Pure
  `pub fn hit_flinch_decay_for(flinch: f32, dt: f32, weapon_id: &str) -> f32`
  scales positive finite `dt` by `hit_flinch_recovery_scale(weapon_id)` and
  delegates to unchanged `hit_flinch_decay`, preserving every guard
  (non-finite flinch resets to 0.0, non-finite or non-positive `dt` holds
  the clamped flinch, finite flinch clamps to 0.0..=1.0) while decaying
  linearly at `HIT_FLINCH_DECAY_PER_S * scale` per second (base 6.0/s; a
  full rifle flinch settles from 1.0 to zero in ~167 ms); rifle/unknown/empty
  ids reproduce `hit_flinch_decay` exactly. `update_camera` now calls
  `local.hit_flinch = hit_flinch_decay_for(local.hit_flinch, dt,
  &local.weapon.id)` in place of `hit_flinch_decay(...)`; `hit_flinch_pitch`,
  `hit_flinch_roll`, `hit_flinch_decay`, `hit_flinch_kick`, the constants
  (`HIT_FLINCH_PITCH_RAD = 0.012`, `HIT_FLINCH_ROLL_RAD = 0.008`,
  `HIT_FLINCH_DECAY_PER_S = 6.0`), rotation application and the health-drop
  impact trigger stay unchanged. `HIT_FLINCH_DECAY_PER_S` doc,
  `LocalPlayer::hit_flinch` field doc and `hit_flinch_decay` docs updated
  (no module-doc hit-flinch mention existed, so none changed); tests
  `hit_flinch_recovery_scale_per_weapon_and_catalog` and
  `hit_flinch_decay_for_scales_recovery_and_guards` added (60 Hz frames to
  reach exact zero from full flinch: smg 8, rifle 10, sniper 12, asserted
  exact plus ordering; existing tests unchanged; 719 tests at merge).
- **Scorch decal spawn pop (#793)**: `vfx.rs` adds `pub const
  DECAL_SPAWN_POP_S: f32 = 0.08` and `pub const DECAL_SPAWN_POP_AMP: f32 =
  0.25` right after `DECAL_LIFETIME_S`, plus pure
  `pub fn decal_spawn_pop(age: f32) -> f32` right after
  `decal_fade_scale_scaled`: non-finite `age` or `age >= DECAL_SPAWN_POP_S`
  returns 1.0; `age <= 0.0` returns `1.0 + AMP` (1.25); otherwise
  `1.0 + AMP * (1.0 - (age / S).clamp(0.0, 1.0))`, decaying linearly back
  to 1.0, bounded 1.0..=1.25, finite and deterministic. `update_vfx`'s decal
  loop now sets `tf.scale = Vec3::splat(d.base_scale * s *
  decal_spawn_pop(d.age))` where `s = decal_fade_scale_scaled(d.age,
  d.life_scale)`, so a freshly placed scorch decal pops in at 1.25x, settles
  to its jittered full size over 80 ms, then holds (`DECAL_HOLD_S`) and
  fades (`DECAL_FADE_S`) scaled by `life_scale` as before. `decal_fade_scale`,
  `decal_fade_scale_scaled`, `decal_weapon_scale`, `decal_life_scale` and
  decal placement/round-robin logic stay unchanged. Module decal paragraph,
  `Decal` struct doc, loop comment and constant/helper docs updated; tests
  `decal_spawn_pop_pops_and_settles` and
  `decal_spawn_pop_composes_with_fade_and_base_scale` added (existing tests
  unchanged; 721 tests at merge).
- **Per-weapon viewmodel look-sway easing rate (#795)**: `game.rs` adds pure
  `pub fn viewmodel_sway_response_scale(weapon_id: &str) -> f32` right after
  `sway_step`: sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle and
  unknown/empty ids 1.0 (always finite and positive, bounded [0.8, 1.3]), so
  heavy weapons' look sway follows and settles a little slower while the
  SMG's snaps quicker (mirrors `viewmodel_air_lag_response_scale`,
  `viewmodel_strafe_lag_response_scale` and `strafe_lean_response_scale`).
  Pure `pub fn sway_step_for(current: f32, target: f32, dt: f32, weapon_id:
  &str) -> f32` scales positive finite `dt` by
  `viewmodel_sway_response_scale(weapon_id)` and delegates to unchanged
  `sway_step`, preserving every guard of `sway_step` (non-finite current
  snaps to the finite target or 0.0, non-finite target or non-finite/
  non-positive `dt` holds the current, large `dt` lands exactly on the
  target) while easing at `SWAY_RESPONSE_PER_S * scale` per second (base
  12.0/s); rifle/unknown/empty ids reproduce `sway_step` exactly.
  `update_viewmodel` now eases both look-sway axes (`sway_x`, `sway_y`) via
  `sway_step_for(..., dt, &local.weapon.id)` in place of `sway_step(...)`.
  Sway gain/clamp/amplitude (`SWAY_GAIN_M_PER_RAD`, `SWAY_MAX_M`,
  `sway_target`, `viewmodel_sway_offsets`) and `viewmodel_lag_scale` stay
  unchanged. Module lag clause, `SWAY_RESPONSE_PER_S` doc, look-sway comment
  block and `Viewmodel::sway_x`/`sway_y` field docs updated; tests
  `viewmodel_sway_response_scale_per_weapon_and_catalog` and
  `sway_step_for_scales_response_and_guards` added (60 Hz frames to reach
  99% of the 0.01 m target: smg 17, rifle 21, sniper 25, asserted exact;
  existing tests unchanged; 723 tests at merge).
- **Per-weapon landing-dip recovery rate (#797)**: `game.rs` adds pure
  `pub fn land_dip_recovery_scale(weapon_id: &str) -> f32` right after
  `land_dip_decay`: sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle and
  unknown/empty ids 1.0 (always finite and positive, bounded [0.8, 1.3]), so
  heavy weapons take a touch longer to settle out of the landing camera dip
  while the SMG recovers quicker (mirrors `hit_flinch_recovery_scale`,
  `viewmodel_kick_recovery_scale` and `cam_punch_recovery_scale`). Pure
  `pub fn land_dip_decay_for(dip: f32, dt: f32, weapon_id: &str) -> f32`
  scales positive finite `dt` by `land_dip_recovery_scale(weapon_id)` and
  delegates to unchanged `land_dip_decay`, preserving every guard
  (non-finite dip resets to 0.0, non-finite or non-positive `dt` holds the
  clamped dip, finite dip clamps to 0.0..=1.0) while decaying linearly at
  `LAND_DIP_DECAY_PER_S * scale` per second (base 6.5/s; a full rifle dip
  settles from 1.0 to zero in ~154 ms); rifle/unknown/empty ids reproduce
  `land_dip_decay` exactly. `update_viewmodel` now calls
  `local.land_dip = land_dip_decay_for(local.land_dip, dt,
  &local.weapon.id)` in place of `land_dip_decay(...)`. Camera eye dip
  (`landing_dip_offset(local.land_dip)` in `update_camera`), viewmodel
  landing offset (`viewmodel_landing_offset`), `landing_dip_scale`,
  `landing_dip_offset`, `viewmodel_landing_scale`, `LAND_DIP_DECAY_PER_S`,
  `LAND_DIP_MAX_M` and the landing trigger stay unchanged.
  `LAND_DIP_DECAY_PER_S` doc, `LocalPlayer::land_dip` field doc and the
  module-header landing-dip paragraph updated; tests
  `land_dip_recovery_scale_per_weapon_and_catalog` and
  `land_dip_decay_for_scales_recovery_and_guards` added (60 Hz frames to
  reach exact zero from 1.0: smg 8, rifle 10, sniper 11, asserted exact plus
  ordering; existing tests unchanged; 725 tests at merge).
- **Attached-anchor attach glow flash (#798)**: `grapple_aim.rs` adds
  `pub const GRAPPLE_ANCHOR_ATTACH_GLOW_AMP: f32 = 0.35` right after
  `GRAPPLE_ANCHOR_ATTACH_POP_AMP`, plus pure
  `pub fn grapple_anchor_attach_glow(age: f32) -> f32` right after
  `grapple_anchor_attach_pop`: non-finite `age` or
  `age >= GRAPPLE_ANCHOR_ATTACH_POP_S` (0.22 s) returns 1.0; `age <= 0.0`
  returns `1.0 + AMP` (1.35); otherwise
  `1.0 + AMP * (1.0 - (age / S).clamp(0.0, 1.0))`, decaying linearly back
  to 1.0 in sync with the existing 1.35x attach scale pop
  (`grapple_anchor_attach_pop`), bounded 1.0..=1.35, finite and
  deterministic. `update_grapple_anchor` computes `glow_boost =
  grapple_anchor_attach_glow(*attach_age)` and multiplies every channel of
  `mat.base_color` and `mat.emissive` (from `grapple_anchor_glow(t)`) by it,
  so a fresh attach briefly flashes the cool cyan glow 1.35x brighter then
  settles into the normal pulsing glow. Transform/spin/visibility/
  attach-age logic, the hidden branch, the aim marker `update_grapple_aim`
  and existing helpers (`grapple_anchor_attach_pop`, `grapple_anchor_glow`,
  `grapple_anchor_marker_scale`) stay unchanged. Module attached-anchor
  paragraph, constant/helper docs and `update_grapple_anchor` doc comment
  updated; tests `grapple_anchor_attach_glow_flashes_and_guards` and
  `grapple_anchor_attach_glow_scales_glow_colors` added (existing tests
  unchanged; 727 tests at merge).
- **Menu splash vertical bob (#800)**: `menu.rs` adds
  `pub const SPLASH_BOB_AMP_PX: f32 = 2.0` right after
  `SPLASH_ROT_AMP_DEG`, plus pure
  `pub fn splash_pulse_bob_px(t: f32) -> f32` right after
  `splash_pulse_rotation_deg`: non-finite `t` returns 0.0, otherwise
  `SPLASH_BOB_AMP_PX * (t * SPLASH_PULSE_RAD_PER_S).sin()`, the same
  6.0 rad/s sine phase as `splash_pulse_scale`, `splash_pulse_tint` and
  `splash_pulse_rotation_deg` (+2 px up on screen at the pulse crest, -2 px
  down at the trough, 0 at zero crossings; bounded -2.0..=2.0 px, periodic
  with `TAU / 6.0` (~1.047 s), finite and deterministic). `pulse_splash`
  computes `let bob = splash_pulse_bob_px(t);` and writes
  `tr.translation = Val2::new(Val::Px(0.0), Val::Px(-bob));` (Bevy UI screen
  Y grows downward, so negative Y floats the splash up when bob is
  positive); `UiTransform.scale`/`.rotation` and `TextColor` writes, spawn
  code and existing helpers stay unchanged. Module splash paragraph,
  constant/helper docs and the `pulse_splash` doc comment updated; tests
  `splash_pulse_bob_px_follows_phase_and_guards` and
  `splash_pulse_bob_px_same_phase_as_scale_tint_and_tilt` added (existing
  tests unchanged; 729 tests at merge).
- **HUD weapon-slot strip per-weapon switch pop (#802)**: `hud.rs` adds
  pure `pub fn weapon_slots_pop_weapon_scale(weapon_id: &str) -> f32` right
  after `weapon_slots_font_size`: sniper 1.25, shotgun 1.15, lmg 1.1, smg
  0.85, rifle and unknown/empty ids 1.0 (same mapping as
  `crosshair_hit_pop_weapon_scale`; heavy weapons punch the strip out
  further while the SMG's pop stays tighter; finite, positive, bounded
  `[0.8, 1.3]`), plus pure
  `pub fn weapon_slots_font_size_for(pop_timer: f32, weapon_id: &str) -> f32`:
  delegates exactly to the unchanged `weapon_slots_font_size` when
  `weapon_slots_pop_weapon_scale(weapon_id) == 1.0` (rifle/unknown/empty);
  otherwise non-finite or non-positive timers return
  `WEAPON_SLOTS_BASE_FONT_PX` (14 px) and finite timers use
  `t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0)` with size
  `WEAPON_SLOTS_BASE_FONT_PX * (1.0 + WEAPON_SLOTS_POP_SCALE_AMP *
  weapon_slots_pop_weapon_scale(weapon_id) * t)` - peaks: rifle 18.9 px,
  sniper 20.125 px, shotgun 19.635 px, lmg 19.39 px, smg 18.165 px;
  bounded `14.0..=20.125`, finite and deterministic. `update_hud`'s
  weapon-slots row calls
  `weapon_slots_font_size_for(hud.weapon_slots_pop_timer, &local.weapon.id)`
  in place of the base call; the base helper `weapon_slots_font_size`,
  constants (`WEAPON_SLOTS_BASE_FONT_PX = 14.0`,
  `WEAPON_SLOTS_POP_SCALE_AMP = 0.35`, `WEAPON_SLOTS_POP_S = 0.25`), strip
  text/colours and visibility stay unchanged. Module "Owned weapon slots"
  bullet, constant/helper docs and the row comment updated; tests
  `weapon_slots_pop_weapon_scale_per_weapon_and_bounds` and
  `weapon_slots_font_size_for_scales_pop_and_guards` added (existing tests
  unchanged; 731 tests at merge).
- **Viewmodel idle-sway rate per weapon (#804)**: `game.rs` adds pure
  `pub fn viewmodel_idle_rate_scale(weapon_id: &str) -> f32` right after
  `viewmodel_idle_sway`: sniper 0.8, shotgun 0.85, lmg 0.9, smg 1.3, rifle
  and unknown/empty ids 1.0 (heavy weapons breathe slower and calmer while
  the SMG drifts a little quicker, matching the pulse-rate mapping used by
  low-ammo and equip-toast pulses; always finite and positive, bounded
  [0.8, 1.3]), plus pure
  `pub fn viewmodel_idle_sway_for(t: f32, moving_amt: f32, weapon_id: &str)
  -> (f32, f32)`: delegates exactly to unchanged `viewmodel_idle_sway(t,
  moving_amt, weapon_id)` when `viewmodel_idle_rate_scale(weapon_id) == 1.0`
  (rifle/unknown/empty); otherwise evaluates `idle_sway(t *
  viewmodel_idle_rate_scale(weapon_id), moving_amt)` and multiplies
  componentwise by `viewmodel_idle_scale(weapon_id)` (sniper 0.75, lmg 0.85,
  shotgun 0.9, smg 1.15, rifle/unknown/empty 1.0). Preserves every guard of
  `idle_sway`: non-finite `t` or non-finite `moving_amt` -> (0.0, 0.0),
  exactly zero at `t == 0.0` and at `moving_amt >= 1.0`; bounded
  `|right_m| <= IDLE_SWAY_AMP_M * viewmodel_idle_scale(weapon_id)` and
  `|up_m| <= IDLE_SWAY_AMP_M * IDLE_SWAY_UP_FACTOR *
  viewmodel_idle_scale(weapon_id)`; finite and deterministic. `update_viewmodel`
  calls `viewmodel_idle_sway_for(time.elapsed_secs(), bob_amt,
  &local.weapon.id)` in place of `viewmodel_idle_sway(...)`; `idle_sway`,
  `viewmodel_idle_scale`, `viewmodel_idle_sway` and constants
  `IDLE_SWAY_AMP_M = 0.004`, `IDLE_SWAY_RATE_X = 1.3`,
  `IDLE_SWAY_RATE_Y = 1.9`, `IDLE_SWAY_UP_FACTOR = 0.6` stay unchanged.
  Module header rate mention, `IDLE_SWAY_RATE_X/Y` constant docs, helper
  docs and the `update_viewmodel` wiring comment updated; tests
  `viewmodel_idle_rate_scale_per_weapon_and_catalog` and
  `viewmodel_idle_sway_for_scales_rate_and_guards` added (existing tests
  unchanged; 733 tests at merge).
- **Screenshot toast tint breath (#806)**: `screenshot_key.rs` adds
  `pub const SCREENSHOT_TOAST_TINT_CREST_RGB: [f32; 3] = [0.88, 1.0, 0.9]`
  right after `SCREENSHOT_TOAST_RGB = [0.72, 1.0, 0.82]` (the base/trough
  endpoint; its docs note the breathing tint), plus pure
  `pub fn screenshot_toast_tint_at(t: f32) -> [f32; 3]` right after
  `screenshot_toast_pulse_alpha`: non-finite `t` returns the base
  `SCREENSHOT_TOAST_RGB` exactly; otherwise
  `s = 0.5 + 0.5 * sin(t * SCREENSHOT_TOAST_PULSE_RAD_PER_S)` (6.0 rad/s,
  same phase as the alpha pulse so the alpha crest and brightest tint
  coincide) interpolates each channel from base (trough, s = 0) to crest
  (s = 1); t = 0 gives the midpoint `[0.8, 1.0, 0.86]`, crest is
  `[0.88, 1.0, 0.9]`, trough is base `[0.72, 1.0, 0.82]`; every channel
  bounded between base and crest, periodic with `TAU / 6.0`, finite and
  deterministic. Also adds pure
  `pub fn screenshot_toast_color_at(alpha: f32, t: f32) -> Color` right
  after `screenshot_toast_color`: RGB from `screenshot_toast_tint_at(t)`
  composed with the guarded alpha of unchanged
  `screenshot_toast_color(alpha)` (non-finite or negative alpha -> 0.0,
  finite alpha clamps to 0.0..=1.0). `update_screenshot_toast` now writes
  `color.0 = screenshot_toast_color_at(alpha, t);` in place of
  `screenshot_toast_color(alpha)`; existing helpers
  (`screenshot_toast_alpha`, `screenshot_toast_pulse_alpha`,
  `screenshot_toast_font_size`, `screenshot_toast_color`) and constants
  stay unchanged apart from docs. Module confirmation-toast paragraph,
  `SCREENSHOT_TOAST_RGB`/crest constant docs, helper docs and the
  `update_screenshot_toast` doc comment updated; tests
  `screenshot_toast_tint_at_breathes_and_guards` and
  `screenshot_toast_color_at_composes_tint_and_alpha_guards` added
  (existing tests unchanged; 735 tests at merge).
- **Render toast tint breath (#808)**: `render.rs` adds
  `pub const RENDER_TOAST_TINT_CREST_PULL: f32 = 0.35` right after
  `RENDER_TOAST_DEFAULT_RGB`, plus pure
  `pub fn render_toast_tint_at(text: &str, t: f32) -> [f32; 3]` right after
  `render_toast_tint_rgb`: `base = render_toast_tint_rgb(text)`;
  non-finite `t` returns `base` exactly; otherwise
  `s = 0.5 + 0.5 * sin(t * RENDER_TOAST_PULSE_RAD_PER_S)` (6.0 rad/s,
  same phase as the alpha pulse) and `k = RENDER_TOAST_TINT_CREST_PULL *
  s`, with each channel `base + (1.0 - base) * k` (trough = base setting
  kind tint unchanged, crest = 35% lighter toward white `[1.0, 1.0, 1.0]`);
  every channel bounded between base and 1.0, periodic with `TAU / 6.0`,
  white default text stays white, deterministic. `update_render_toast`
  computes `let tint = render_toast_tint_at(&toast.text, t);` in place of
  `render_toast_tint_rgb(&toast.text)`; existing helpers
  (`render_toast_alpha`, `render_toast_pulse_alpha`,
  `render_toast_font_size`, `render_toast_tint_rgb`) and constants stay
  unchanged. Module toast paragraph, constant/helper docs and
  `update_render_toast` doc updated; tests
  `render_toast_tint_at_breathes_toward_white_and_guards` and
  `render_toast_tint_at_keeps_setting_kinds_distinct` added (existing tests
  unchanged; 737 tests at merge).
- **Audio toast tint breath (#810)**: `audio.rs` adds
  `pub const AUDIO_TOAST_TINT_CREST_PULL: f32 = 0.35` right after
  `AUDIO_TOAST_DEFAULT_RGB`, plus pure
  `pub fn audio_toast_tint_at(text: &str, t: f32) -> [f32; 3]` right after
  `audio_toast_tint_rgb`: `base = audio_toast_tint_rgb(text)`;
  non-finite `t` returns `base` exactly; otherwise
  `s = 0.5 + 0.5 * sin(t * AUDIO_TOAST_PULSE_RAD_PER_S)` (6.0 rad/s,
  same phase as the alpha pulse) and `k = AUDIO_TOAST_TINT_CREST_PULL *
  s`, with each channel `base + (1.0 - base) * k` (trough = base message
  tint unchanged, crest = 35% lighter toward white `[1.0, 1.0, 1.0]`);
  every channel bounded between base and 1.0, periodic with `TAU / 6.0`,
  white default text stays white, deterministic. `update_audio_toast`
  computes `let tint = audio_toast_tint_at(&toast.text, t);` in place of
  `audio_toast_tint_rgb(&toast.text)`; existing helpers
  (`audio_toast_alpha`, `audio_toast_pulse_alpha`, `audio_toast_font_size`,
  `audio_toast_tint_rgb`) and constants stay unchanged. Module toast
  paragraph, constant/helper docs and `update_audio_toast` doc updated;
  tests `audio_toast_tint_at_breathes_toward_white_and_guards` and
  `audio_toast_tint_at_keeps_kinds_distinct` added (existing tests
  unchanged; 739 tests at merge).
- **HUD banner tint breath (#812)**: `hud.rs` adds
  `pub const ZONE_BANNER_RGB: [f32; 3] = [1.0, 0.55, 0.22]` and
  `pub const ZONE_BANNER_TINT_CREST_RGB: [f32; 3] = [1.0, 0.76, 0.5]`
  right after `ZONE_BANNER_POP_S`, plus
  `pub const FIGHT_BANNER_RGB: [f32; 3] = [1.0, 0.85, 0.3]` and
  `pub const FIGHT_BANNER_TINT_CREST_RGB: [f32; 3] = [1.0, 0.96, 0.62]`
  right after `FIGHT_BANNER_POP_S`. Pure
  `pub fn zone_banner_tint_at(t: f32) -> [f32; 3]` right after
  `zone_banner_font_size`: non-finite `t` returns base `ZONE_BANNER_RGB`
  exactly; otherwise `s = 0.5 + 0.5 * sin(t * ZONE_BANNER_PULSE_RAD_PER_S)`
  (6.0 rad/s, same phase as the alpha pulse) interpolates each channel from
  base (trough, s = 0) to crest (s = 1); t = 0 gives the midpoint
  `[1.0, 0.655, 0.36]`, crest is `[1.0, 0.76, 0.5]`, every channel bounded
  between base and crest, period `TAU / 6.0`, finite and deterministic.
  Pure `pub fn zone_banner_color_at(timer: f32, duration: f32, t: f32) ->
  Color` composes that RGB with the alpha of unchanged
  `zone_banner_pulse_alpha(timer, duration, t)` (0.0 when
  hidden/expired/invalid). Pure `pub fn fight_banner_tint_at(t: f32) ->
  [f32; 3]` right after `fight_banner_font_size`: non-finite `t` returns
  base `FIGHT_BANNER_RGB`; otherwise
  `s = 0.5 + 0.5 * sin(t * FIGHT_BANNER_PULSE_RAD_PER_S)` (8.0 rad/s)
  interpolates base to crest; t = 0 midpoint `[1.0, 0.905, 0.46]`, crest
  `[1.0, 0.96, 0.62]`, bounded base..crest, period `TAU / 8.0`. Pure
  `pub fn fight_banner_color_at(timer: f32, duration: f32, t: f32) -> Color`
  composes RGB with unchanged `fight_banner_pulse_alpha(timer, duration, t)`.
  `update_hud` now writes `zone_banner_color_at(hud.zone_banner_timer,
  ZONE_BANNER_S, t)` and `fight_banner_color_at(hud.fight_banner_timer,
  FIGHT_BANNER_S, t)` in place of the old inline `Color::srgba(1.0, 0.55,
  0.22, ...)` / `Color::srgba(1.0, 0.85, 0.30, ...)`; text rebuild,
  visibility and font-size pops are untouched, and all existing
  alpha/pulse/font-size helpers stay unchanged. Module docs for both
  banners updated; tests `zone_banner_tint_at_breathes_and_guards`,
  `fight_banner_tint_at_breathes_and_guards` and
  `banner_color_at_composes_tint_and_alpha_guards` added (739 before + 3;
  742 tests at merge).
- **Per-weapon world-camera FOV smoothing response (#813)**: `game.rs` adds
  pure `pub fn fov_response_scale(weapon_id: &str) -> f32` right after
  `fov_step`: sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle and
  unknown/empty ids 1.0 (finite and positive, bounded [0.8, 1.3]; heavy
  weapons widen and settle the speed FOV a little slower, the SMG snaps
  quicker; mirrors `viewmodel_sprint_response_scale`,
  `slide_tilt_response_scale` and `viewmodel_air_lag_response_scale`). Pure
  `pub fn fov_step_for(current: f32,
  target: f32, dt: f32, weapon_id: &str) -> f32` right after it scales
  positive finite `dt` by `fov_response_scale(weapon_id)` and delegates to
  unchanged `fov_step`, preserving every guard (non-finite `current` snaps
  to `target`; non-finite `target` or non-finite/non-positive `dt` leaves
  a finite `current` unchanged) while easing at `FOV_RESPONSE_PER_S * scale`
  per second (base `FOV_RESPONSE_PER_S = 8.0`/s); rifle/unknown/empty ids
  reproduce `fov_step` exactly. `update_camera` now sets `p.fov =
  fov_step_for(p.fov, target, dt, &local.weapon.id)` (was `fov_step(...)`)
  and the sprint-FOV comment notes the per-weapon response;
  `speed_fov`, `fov_speed_with_grapple`, `user_base_fov`, `fov_step`,
  `SPRINT_FOV_KICK_RAD`, `FOV_RESPONSE_PER_S` and the fixed viewmodel FOV
  stay unchanged (only the `FOV_RESPONSE_PER_S` doc was updated; no module
  doc paragraph described world-camera FOV smoothing). Tests
  `fov_response_scale_per_weapon_and_catalog` and
  `fov_step_for_scales_response_and_guards` added (60 Hz frames to reach at
  least 90% of the sprint FOV kick: smg 13, rifle 17, lmg 18, shotgun 19,
  sniper 20, asserted exact; existing tests unchanged; 742 + 2 = 744 tests
  at merge).
- **Menu button hover pulse (#815)**: `menu.rs` adds
  `pub const MENU_BTN_PULSE_AMP: f32 = 0.02` and
  `pub const MENU_BTN_PULSE_RAD_PER_S: f32 = 4.0` right after
  `MENU_BTN_SCALE_PRESSED`, plus pure
  `pub fn menu_button_pulse_scale(t: f32) -> f32` right after
  `menu_button_scale`: non-finite `t` returns 1.0, otherwise
  `1.0 + MENU_BTN_PULSE_AMP * sin(t * MENU_BTN_PULSE_RAD_PER_S)` (bounded
  0.98..=1.02, positive, period `TAU / 4.0` ~1.57 s, crest 1.02 at
  `FRAC_PI_2 / 4.0`, trough 0.98 at `3 * FRAC_PI_2 / 4.0`, finite and
  deterministic). Also adds pure `pub fn menu_button_animated_scale(active,
  selected, hovered, pressed, t) -> f32` right after it: takes
  `base = menu_button_scale(active, selected, hovered, pressed)` and
  multiplies by `menu_button_pulse_scale(t)` only while
  `active && (selected || hovered) && !pressed` (active, unpressed, hovered
  or keyboard-selected buttons breathe around their hover scale); every
  other combination (inactive, rest, pressed) returns the static
  `menu_button_scale` value exactly. `style_menu_buttons` now takes
  `time: Res<Time>`, computes `let t = time.elapsed_secs();` before the loop
  and calls `menu_button_animated_scale(active, selected, hovered.0,
  pressed, t)` in place of `menu_button_scale(...)`; button colours
  (`btn_color`), hover sound tracking and `next_hovered` stay untouched,
  and `menu_button_scale` is unchanged. Module docs (hover/pressed scale
  note), `style_menu_buttons` doc comment and constant/helper docs updated;
  tests `menu_button_pulse_scale_bounded_periodic_and_guards` and
  `menu_button_animated_scale_pulses_only_active_unpressed` added (existing
  tests unchanged; 746 tests at merge).
- **Equip toast tint breath (#817)**: `hud.rs` adds
  `pub const EQUIP_TOAST_TINT_CREST_PULL: f32 = 0.35` right after
  `EQUIP_TOAST_PULSE_RAD_PER_S`, plus pure
  `pub fn equip_toast_tint_at(weapon_id: &str, t: f32) -> [f32; 3]` right
  after `equip_toast_color`: starts from
  `crate::game::tracer_tint(weapon_id).base`, returns that base exactly for
  non-finite `t`, otherwise `s = 0.5 + 0.5 * sin(t *
  equip_toast_pulse_rate_for(weapon_id))` (same per-weapon pulse rate:
  rifle/unknown/empty 6.0 rad/s, sniper 4.8, shotgun 5.1, lmg 5.4, smg 7.8),
  `k = EQUIP_TOAST_TINT_CREST_PULL * s`, each channel `base + (1.0 - base) *
  k` (trough = base weapon tint unchanged, crest 35% lighter toward white
  `[1.0, 1.0, 1.0]`; bounded base..=1, finite, deterministic). Also adds
  pure `pub fn equip_toast_color_at(weapon_id: &str, alpha: f32, t: f32) ->
  Color` right after it: RGB from `equip_toast_tint_at(weapon_id, t)`
  composed with the guarded alpha of unchanged
  `equip_toast_color(weapon_id, alpha)` (non-finite/negative -> 0.0, finite
  clamped 0..=1). `update_hud`'s equip-toast row now writes
  `color.0 = equip_toast_color_at(&local.weapon.id,
  equip_toast_pulse_alpha_for(hud.equip_toast_timer, EQUIP_TOAST_S, t,
  &local.weapon.id), t)` (was `equip_toast_color(...)`); the
  `equip_toast_color` body/signature and the existing pulse/rate/font-size
  helpers, stats line, text, position and visibility stay unchanged (only
  its doc notes it is the base/trough tint). Module equip-toast docs,
  constant/helper docs and row comment updated; tests
  `equip_toast_tint_at_breathes_and_guards` and
  `equip_toast_color_at_composes_tint_and_alpha_guards` added (existing
  tests unchanged; 748 tests at merge).
- **Per-weapon sprint FOV kick amplitude (#819)**: `game.rs` adds pure
  `pub fn fov_kick_scale(weapon_id: &str) -> f32` right after `speed_fov`:
  sniper 1.15, lmg 1.1, shotgun 1.05, smg 0.85, rifle and unknown/empty ids
  1.0 (heavy weapons widen the sprint speed-FOV kick a touch more while the
  SMG widens less; finite, positive, bounded [0.8, 1.3]). Pure
  `pub fn speed_fov_for(base_fov, hspeed, walk_speed, sprint_speed,
  weapon_id) -> f32` right after it delegates bit-identically to unchanged
  `speed_fov` when `fov_kick_scale(weapon_id) == 1.0`
  (rifle/unknown/empty) and otherwise keeps the same guards (non-finite
  speed config -> base_fov, sprint_speed <= walk_speed -> base_fov),
  smoothstep ramp `s` and cap as `speed_fov`, returning `base_fov +
  SPRINT_FOV_KICK_RAD * fov_kick_scale(weapon_id) * s`
  (`SPRINT_FOV_KICK_RAD` = 6 deg). `update_camera` now computes the world
  FOV target via `speed_fov_for(base_fov, fov_speed, world.cfg.walk_speed,
  world.cfg.sprint_speed, &local.weapon.id)` (was `speed_fov(...)`), and the
  sprint-FOV comment notes per-weapon kick depth alongside #813's
  per-weapon smoothing rate. `SPRINT_FOV_KICK_RAD` and `speed_fov` docs
  updated; `speed_fov` body, `fov_speed_with_grapple`, `user_base_fov`,
  `fov_step`, `fov_response_scale` / `fov_step_for` (#813) and the viewmodel
  camera FOV stay unchanged. Tests `fov_kick_scale_per_weapon_and_catalog`
  and `speed_fov_for_scales_kick_and_guards` added (existing tests
  unchanged; 750 tests at merge).
- **Per-weapon equip toast font pop depth (#821)**: `hud.rs` adds pure
  `pub fn equip_toast_pop_weapon_scale(weapon_id: &str) -> f32` right after
  `equip_toast_font_size`: sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.85,
  rifle and unknown/empty ids 1.0 (matching `crosshair_hit_pop_weapon_scale`
  and `weapon_slots_pop_weapon_scale`; heavy weapons punch the toast text a
  bit harder while the SMG's pop stays tighter; finite, positive, bounded
  [0.8, 1.3]). Pure
  `pub fn equip_toast_font_size_for(timer: f32, duration: f32, weapon_id:
  &str) -> f32` right after it delegates exactly to unchanged
  `equip_toast_font_size(timer, duration)` when
  `equip_toast_pop_weapon_scale(weapon_id) == 1.0` (rifle/unknown/empty);
  otherwise non-finite or non-positive inputs return
  `EQUIP_TOAST_BASE_FONT_PX` (20 px) and finite inputs use `elapsed =
  (duration - timer).max(0.0)`, `t = (1.0 - elapsed / EQUIP_TOAST_POP_S)`
  `.clamp(0.0, 1.0)` (`EQUIP_TOAST_POP_S` = 0.25) and size =
  `EQUIP_TOAST_BASE_FONT_PX * (1.0 + EQUIP_TOAST_POP_SCALE_AMP *
  equip_toast_pop_weapon_scale(weapon_id) * t)` with
  `EQUIP_TOAST_POP_SCALE_AMP` = 0.2; peaking at arm time at rifle 24.0 px,
  sniper 25.0 px, shotgun 24.6 px, lmg 24.4 px, smg 23.4 px (bounded
  20.0..=25.0, finite and deterministic). Wired in `update_hud`'s equip
  toast row:
  `equip_toast_font_size_for(hud.equip_toast_timer, EQUIP_TOAST_S,
  &local.weapon.id)` replaces `equip_toast_font_size(...)`; base helper
  `equip_toast_font_size`, pulse-rate helpers, tint helpers
  (`equip_toast_color_at` etc.) and constants (`EQUIP_TOAST_BASE_FONT_PX` =
  20.0, `EQUIP_TOAST_POP_SCALE_AMP` = 0.2, `EQUIP_TOAST_POP_S` = 0.25) stay
  unchanged except docs. Module equip-toast bullet, constant/helper docs and
  row comment updated; tests `equip_toast_pop_weapon_scale_per_weapon_and_bounds`
  and `equip_toast_font_size_for_scales_pop_and_guards` added (existing tests
  unchanged; 752 tests at merge).
- **Muzzle light flicker (#823)**: `game.rs` adds `pub const
  MUZZLE_LIGHT_FLICKER_MIN: f32 = 0.82` and `pub const
  MUZZLE_LIGHT_FLICKER_RAD_PER_S: f32 = 110.0` (about 17.5 Hz, ~1.4 cycles
  across the rifle's 0.08 s flash) right after `muzzle_light_intensity`,
  plus pure `pub fn muzzle_light_flicker(t: f32) -> f32` right after them:
  returns 1.0 for non-finite `t`, otherwise `MUZZLE_LIGHT_FLICKER_MIN +
  (1.0 - MUZZLE_LIGHT_FLICKER_MIN) * (0.5 + 0.5 * sin(t *
  MUZZLE_LIGHT_FLICKER_RAD_PER_S))` (0.82 + 0.18 * the half-sine, so
  bounded 0.82..=1.0, positive, periodic with TAU/110 s, finite and
  deterministic). Wired in `update_viewmodel`: `pl.intensity =
  muzzle_light_intensity(&local.weapon.id, local.muzzle_timer) *
  muzzle_light_flicker(time.elapsed_secs());` so the live muzzle
  PointLight flickers between 82% and 100% of the linear per-weapon decay
  and never exceeds its peak. Existing `muzzle_light_intensity`,
  `muzzle_light_scale`, `muzzle_light_range`, `muzzle_light_color` and
  `muzzle_flash_life_s` stay unchanged. Module muzzle-flash paragraph and
  constant/helper docs updated; tests
  `muzzle_light_flicker_bounded_guarded_and_periodic` and
  `muzzle_light_flicker_modulates_intensity_within_peak` added (existing
  tests unchanged; 754 tests at merge).
- **HUD death-screen font pop (#825)**: `hud.rs` adds
  `pub const DEATH_BASE_FONT_PX: f32 = 28.0`,
  `pub const DEATH_POP_SCALE_AMP: f32 = 0.25` and
  `pub const DEATH_POP_S: f32 = 0.45` (equal to `DEATH_FADE_S`) right after
  `DEATH_TEXT_RGB`, plus pure `pub fn death_font_size(elapsed: f32) -> f32`
  right after `death_color`: non-finite `elapsed` returns
  `DEATH_BASE_FONT_PX` (28 px); finite `elapsed` uses
  `t = (1.0 - elapsed.max(0.0) / DEATH_POP_S).clamp(0.0, 1.0)` and returns
  `DEATH_BASE_FONT_PX * (1.0 + DEATH_POP_SCALE_AMP * t)` - peak 35 px at
  death (elapsed <= 0.0), decaying linearly to 28 px over `DEATH_POP_S`
  (0.45 s) and resting there afterwards; bounded 28.0..=35.0, finite and
  deterministic. Wired in `update_hud`'s death branch: after the unchanged
  colour fade `c.0 = death_color(hud.death_fade_timer)` it sets
  `FontSize::Px(death_font_size(hud.death_fade_timer))` when changed;
  `show`, text rebuild and visibility are untouched. `spawn_hud` spawns the
  death text at `DEATH_BASE_FONT_PX` instead of the 28.0 literal. Existing
  `death_fade_alpha`, `death_color`, `DEATH_FADE_S` and `DEATH_TEXT_RGB`
  stay unchanged. Module death-screen bullet, constant/helper docs and
  death-branch comment updated; tests `death_font_size_pops_and_decays` and
  `death_font_size_aligns_with_fade_window` added (existing tests
  unchanged; 756 tests at merge).
- **HUD grapple READY breathing pulse (#827)**: `hud.rs` adds
  `pub const GRAPPLE_READY_PULSE_COLOR: Color = Color::srgb(1.0, 0.9, 0.62)`
  and `pub const GRAPPLE_READY_PULSE_RAD_PER_S: f32 = 3.0` right after
  `GRAPPLE_REJECT_PULSE_RAD_PER_S`, plus pure `pub fn
  grapple_ready_pulse_color(t: f32) -> Color` right after `grapple_line_color`:
  non-finite `t` returns `GRAPPLE_READY_COLOR` ([1.0, 0.8, 0.4]) exactly;
  otherwise `s = 0.5 + 0.5 * sin(t * GRAPPLE_READY_PULSE_RAD_PER_S)`
  interpolates each sRGB channel from `GRAPPLE_READY_COLOR` (s = 0, trough)
  to `GRAPPLE_READY_PULSE_COLOR` (s = 1, crest), giving the midpoint
  `[1.0, 0.85, 0.51]` at t = 0 and period TAU/3.0 (opaque, finite,
  deterministic, every channel bounded base..crest). Also pure `pub fn
  grapple_line_color_at(phase: GrapplePhase, rejected_timer: f32, t: f32) ->
  Color` right after it: when a rejection is active (`rejected_timer` finite
  and positive) or the phase is not `Ready`, delegates exactly to unchanged
  `grapple_line_color(phase, rejected_timer, t)` (rejection pulse between
  `GRAPPLE_REJECT_COLOR` and `GRAPPLE_REJECT_PULSE_COLOR`, attached cyan
  `GRAPPLE_ATTACHED_COLOR` and cooldown slate `GRAPPLE_COOLDOWN_COLOR`
  unchanged); otherwise (Ready with no active rejection) returns
  `grapple_ready_pulse_color(t)` so the ready line breathes gold. Wired in
  `update_hud`'s grapple row: `c.0 = grapple_line_color_at(
  local.state.grapple.phase, local.grapple_rejected_timer, t);` replaces
  `grapple_line_color(...)`. Existing `grapple_line_color` body and tests
  stay unchanged (doc notes the live-HUD delegation). Module grapple bullet,
  constant/helper docs and `grapple_line_color` doc note updated; tests
  `grapple_ready_pulse_color_breathes_and_guards` and
  `grapple_line_color_at_breathes_only_ready_pulse` added (existing tests
  unchanged; 758 tests at merge).
- **Tracer spark scale (#829)**: `game.rs` adds documented public constants
  right after `TRACER_BASE_WIDTH_M`: `TRACER_HEAD_POP_AMP: f32 = 0.35`,
  `TRACER_HEAD_POP_FRAC: f32 = 0.18`, `TRACER_SPARK_AMP: f32 = 0.10`,
  `TRACER_SPARK_CYCLES: f32 = 2.0`, plus pure
  `pub fn tracer_spark_scale(t01: f32) -> f32` right after `tracer_life_s`:
  non-finite `t01` returns 1.0; otherwise `t = t01.clamp(0.0, 1.0)`,
  `head = TRACER_HEAD_POP_AMP * (1.0 - (t / TRACER_HEAD_POP_FRAC).clamp(0.0,
  1.0))`, `shimmer = TRACER_SPARK_AMP * sin(t * TRACER_SPARK_CYCLES * TAU)`,
  returning `1.0 + head + shimmer` - 1.35x at spawn (`t = 0.0`), the head
  pop fading linearly to zero by 18% of life (`t = 0.18`), then only the
  +/-0.10 shimmer, ending exactly at 1.0 at `t = 1.0`; bounded 0.90..=1.45,
  finite and deterministic. Wired in `update_tracers` as `let thick =
  TRACER_BASE_WIDTH_M * tr.width_scale * (1.0 - t01).powf(1.5).max(0.12) *
  tracer_spark_scale(t01);` (existing taper base unchanged; tail recede,
  visibility and materials untouched). Existing helpers `tracer_tint`,
  `tracer_width_scale`, `tracer_life_scale`, `tracer_life_s` and
  `TRACER_BASE_WIDTH_M` stay unchanged. Module tracer paragraph, the
  constant/helper docs and the fade-curve comment updated; tests
  `tracer_spark_scale_pops_shimmers_and_guards` and
  `tracer_spark_scale_boosts_spawn_and_respects_taper` added (existing
  tests unchanged; 760 tests at merge).
- **HUD countdown tick colour flash (#831)**: `hud.rs` adds documented
  public constants right after `COUNTDOWN_POP_S`:
  `COUNTDOWN_BASE_RGB: [f32; 3] = [0.95, 0.85, 0.40]` (resting warm gold /
  trough, matching the historical spawn colour) and
  `COUNTDOWN_POP_CREST_RGB: [f32; 3] = [1.0, 0.97, 0.72]` (brighter
  warm-white crest), plus pure `pub fn countdown_color(pop_timer: f32) ->
  Color` right after `countdown_font_size`: non-finite or non-positive
  timers return the resting gold `COUNTDOWN_BASE_RGB` exactly; otherwise
  `t = (pop_timer / COUNTDOWN_POP_S).clamp(0.0, 1.0)` (`COUNTDOWN_POP_S` =
  0.25) and each sRGB channel interpolates linearly from base (t = 0,
  rest) to crest (t = 1, the tick flash peak), so the flash peaks right
  when the displayed tick changes, decays linearly back to gold over
  `COUNTDOWN_POP_S`, and clamps at the crest for over-long timers;
  midpoint `[0.975, 0.91, 0.56]` at t = 0.5; always opaque, finite,
  bounded between base and crest per channel, deterministic. Wired in
  `update_hud`'s countdown branch right after the font-size pop:
  `c.0 = countdown_color(hud.countdown_pop_timer);` (tick logic, visibility
  and timer arming untouched); `spawn_hud` now spawns the countdown text
  with `countdown_color(0.0)` (identical RGB to the old literal). Existing
  `countdown_num` / `countdown_font_size` stay unchanged. Module countdown
  bullet, constant/helper docs and branch comment updated; tests
  `countdown_color_pops_and_guards` and
  `countdown_color_windows_match_font_pop` added (existing tests
  unchanged; 762 tests at merge).
- **Per-weapon slide dust puff size (#833)**: `game.rs` adds documented pure
  `pub fn slide_dust_scale(weapon_id: &str) -> f32` right after
  `SLIDE_DUST_BEHIND_M` (before `slide_dust_step`): sniper 1.25, lmg 1.15,
  shotgun 1.1, smg 0.85, rifle and unknown/empty ids 1.0 (same mapping as
  `viewmodel_reload_scale`; always finite and in [0.5, 1.5]).
  `SLIDE_DUST_COUNT`'s doc lightly notes the per-weapon cube size scale
  handled at emit via `dust_puff_scaled` while the count stays unchanged.
  Wired in `fixed_tick`'s slide dust block:
  `vfx_q.dust_puff_scaled(predicted.pos - behind + Vec3::Y * 0.05,
  SLIDE_DUST_COUNT, slide_dust_scale(&local.weapon.id));` replaces
  `vfx_q.dust_puff(..., SLIDE_DUST_COUNT)` and the nearby comment mentions
  the per-weapon puff size, so heavy weapons kick up slightly bigger dust
  cubes behind the slide while the SMG's are smaller. `slide_dust_step`,
  `SLIDE_DUST_INTERVAL_S = 0.08`, `SLIDE_DUST_COUNT = 2`,
  `SLIDE_DUST_BEHIND_M = 0.25`, cadence, timer, behind offset and `vfx.rs`
  are unchanged (no module-doc mention of slide dust existed, so none was
  added). Tests `slide_dust_scale_per_weapon_and_catalog` and
  `slide_dust_scale_guards_unknown_and_case` added (existing tests
  unchanged; 764 tests at merge).
- **Casing tumble spin easing (#835)**: `vfx.rs` adds documented public
  `CASING_TUMBLE_DECAY: f32 = 0.35` right after `CASING_SPIN` (fraction of
  total tumble angle a casing sheds by end of life) and pure
  `pub fn casing_tumble_angle_scale(t01: f32) -> f32` right after
  `casing_spin_scaled`: non-finite `t01` returns 1.0; otherwise
  `t = t01.clamp(0.0, 1.0)` and returns `1.0 - CASING_TUMBLE_DECAY * t`,
  easing linearly from 1.0 at spawn to 0.65 at end of life. Multiplying a
  casing's `spin * age` angles by this factor keeps rotation continuous
  and monotonic (instantaneous rate 1.0x spin at spawn, `1.0 - 2.0 *
  CASING_TUMBLE_DECAY` = 0.3x at end), so brass spins fastest off the
  muzzle and slows into a weightier roll; bounded [0.65, 1.0], finite,
  deterministic. Wired in `update_vfx`'s particle transform block: shared
  `tumble_age = if p.kind == ParticleKind::Casing { p.age *
  casing_tumble_angle_scale(p.age / p.life) } else { p.age }` multiplies
  the three `Quat::from_euler(EulerRot::YXZ, p.spin.x * tumble_age, ...)`
  angles; non-casing kinds keep the exact `p.age` factor and
  translation/scale/fade/velocity/drag/growth are unchanged. Module casing
  paragraph and `ParticleKind::Casing` doc updated; tests
  `casing_tumble_angle_scale_eases_and_guards` and
  `casing_tumble_angle_scale_keeps_spawn_and_monotonic_rotation` added
  (existing tests unchanged; 766 tests at merge).
- **Menu button fill colour breath (#836)**: `menu.rs` adds documented
  public constants `MENU_BTN_HOVER_RGB: [f32; 3] = [0.52, 0.57, 0.69]`
  (base/trough fill of a hovered or keyboard-selected button) and
  `MENU_BTN_HOVER_CREST_RGB: [f32; 3] = [0.64, 0.70, 0.84]` (brighter
  crest); `BTN_HOVER` now derives from `MENU_BTN_HOVER_RGB` (same value)
  while `BTN_NORMAL` [0.44, 0.44, 0.45] and `BTN_PRESSED` [0.30, 0.30,
  0.32] are untouched. Pure `pub fn menu_button_pulse_color(t: f32) ->
  Color` right after `menu_button_pulse_scale`: non-finite `t` returns the
  base hover fill exactly; otherwise `s = 0.5 + 0.5 * sin(t *
  MENU_BTN_PULSE_RAD_PER_S)` (rate 4.0, same sine phase as the scale
  pulse) and each sRGB channel interpolates linearly from base (s = 0
  trough) to crest (s = 1 crest, in step with the scale crest), so t = 0
  sits at midpoint [0.58, 0.635, 0.765]; always opaque, finite, bounded
  base..crest per channel, period TAU/4.0, deterministic. Pure `pub fn
  menu_button_color_at(active, selected, hovered, pressed, t) -> Color`
  right after `menu_button_animated_scale`: returns `menu_button_pulse_color(t)`
  only when `active && (selected || hovered) && !pressed`, otherwise the
  exact unchanged `btn_color(false, selected, hovered, pressed)` fill.
  Wired in `style_menu_buttons` as `*bg =
  BackgroundColor(menu_button_color_at(active, selected, hovered.0,
  pressed, t));` (the loop keeps `let _ = btn.primary;` since `btn_color`
  ignores primary; hover-sound edge logic, scale animation and
  `HoverTracker` unchanged). `btn_color`, `menu_button_scale`,
  `menu_button_pulse_scale` and `menu_button_animated_scale` bodies stay
  unchanged. Module stone-bevel buttons bullet updated; tests
  `menu_button_pulse_color_breathes_and_guards` and
  `menu_button_color_at_breathes_only_active_hover_selected` added
  (existing tests unchanged; 766 on its branch, 768 on main with both
  merged).
- **Per-weapon loot beacon shimmer tempo (#838)**: `loot_visual.rs` adds
  documented `#[allow(dead_code)]` public constants
  `LOOT_BEAM_SHIMMER_RATE_SCALE_MIN: f32 = 0.8` and
  `LOOT_BEAM_SHIMMER_RATE_SCALE_MAX: f32 = 1.3` right after
  `LOOT_BEAM_SHIMMER_RATE_RAD_PER_S`, plus pure
  `pub fn loot_beam_shimmer_rate_scale(weapon_id: &str) -> f32` after
  `loot_beam_shimmer`: sniper 0.8, shotgun 0.85, lmg 0.9, smg 1.3, rifle and
  unknown/empty ids 1.0 (heavy beacons shimmer a little slower, the SMG's
  quicker, rifle baseline stays at `LOOT_BEAM_SHIMMER_RATE_RAD_PER_S`);
  finite, positive, bounded 0.8..=1.3, deterministic. Pure
  `pub fn loot_beam_shimmer_for(weapon_id: &str, t: f32, phase: f32) -> f32`
  returns `loot_beam_shimmer(t * loot_beam_shimmer_rate_scale(weapon_id),
  phase)`, so rifle/unknown/empty ids (rate 1.0) reproduce
  `loot_beam_shimmer(t, phase)` exactly; non-finite `t` or `phase` returns
  1.0, bounded 0.94..=1.06, positive, finite and deterministic. Wired in the
  `update_loot_visuals` loop: `btf.scale = loot_beam_scale_for(...) *
  Vec3::splat(loot_beam_shimmer_for(&item.weapon_id, t, phase))` replaces
  `loot_beam_shimmer(t, phase)`; `loot_beam_shimmer` body/signature stay
  unchanged and remain runtime-reachable via the `_for` helper, and highlight
  scaling/lift, bob/spin/wobble, beam position and materials are unchanged.
  Module marker-beam paragraph, loop comment and constant/helper docs
  updated; tests `loot_beam_shimmer_rate_scale_per_weapon_and_catalog` and
  `loot_beam_shimmer_for_scales_tempo_and_guards` added (existing tests
  unchanged; 770 tests at merge).
- **Zone wall danger tint breath (#839)**: `zone_fx.rs` adds documented
  public `ZONE_WALL_DANGER_TINT_BREATH_AMP: f32 = 0.08` right after
  `ZONE_WALL_BREACH_FLASH_AMP` (kept well below
  `ZONE_WALL_CLOSE_FLASH_AMP`), plus pure
  `pub fn wall_tint_breath_scale(t: f32, blend: f32) -> f32` right after
  `wall_base_color_flash`: non-finite `t` returns 1.0 (no breath);
  otherwise `b = blend.clamp(0.0, 1.0)` (non-finite `blend` -> 0.0) and
  returns `1.0 + ZONE_WALL_DANGER_TINT_BREATH_AMP * b * (t *
  ZONE_WALL_PULSE_RAD_PER_S).sin()` (rate 5.0), breathing 0.92x..=1.08x at
  full danger (blend 1.0) at the outside alpha pulse rate and exactly 1.0
  at blend 0.0 so the safe inside wall never shimmers in colour; always
  finite, bounded [1 - AMP, 1 + AMP], periodic with TAU/5.0, deterministic.
  Pure `pub fn wall_tint_rgb_flash_breath(blend: f32, flash: f32, t: f32) ->
  [f32; 3]` right after that scales the unchanged
  `wall_tint_rgb_flash(blend, flash)` tint per channel by
  `wall_tint_breath_scale(t, blend)`; with non-finite `t` or blend 0.0 it
  equals `wall_tint_rgb_flash(blend, flash)` exactly; always finite. Pure
  `pub fn wall_base_color_flash_breath(blend: f32, alpha: f32, flash: f32,
  t: f32) -> Color` right after that builds linear RGBA from
  `wall_tint_rgb_flash_breath` with alpha guards matching
  `wall_base_color_flash` exactly (non-finite -> 1.0, finite clamped
  0.0..=1.0), so only rgb breathes; with non-finite `t` or blend 0.0 it
  equals `wall_base_color_flash(blend, alpha, flash)` exactly. Wired in
  `update_zone_wall`: `want = scale.map(|_| wall_base_color_flash_breath(*blend,
  alpha, flash, time.elapsed_secs()))`; blend easing, timers,
  breach/closing flash logic, alpha computation, transforms, visibility and
  the material update loop are untouched. `wall_base_color_flash` body and
  signature stay unchanged and it now carries `#[allow(dead_code)]` (not
  reached directly by the non-test bin build after the wiring change;
  compatibility/test endpoint kept); existing helpers unchanged. Module
  "Danger tint breath" paragraph and constant/helper docs updated; tests
  `wall_tint_breath_scale_breathes_and_guards`,
  `wall_tint_rgb_flash_breath_composes_and_guards` and
  `wall_base_color_flash_breath_keeps_alpha_and_base_shape` added (existing
  tests unchanged; 771 on its branch, 773 on main with #838 merged).
- **Sun-disc quick glare flicker (#842)**: `sky.rs` adds documented
  public constants `SUN_GLARE_FLICKER_AMP: f32 = 0.035` and
  `SUN_GLARE_FLICKER_RAD_PER_S: f32 = 4.3` right after
  `SUN_TINT_WARM_RGB`, plus pure `pub fn sun_glare_flicker(t: f32) -> f32`
  right after `sun_pulse_tint`: non-finite `t` returns 1.0 (no flicker);
  otherwise `1.0 + SUN_GLARE_FLICKER_AMP * sin(t *
  SUN_GLARE_FLICKER_RAD_PER_S)`, bounded 0.965..=1.035, positive,
  periodic with `TAU / 4.3`, finite and deterministic. Pure
  `pub fn sun_pulse_scale_at(t: f32) -> f32` right after that returns
  exactly 1.0 (resting scale) for non-finite `t`, else `sun_pulse_scale(t)
  * sun_glare_flicker(t)`, bounded `[(1 - 0.015) * (1 - 0.035), (1 + 0.015)
  * (1 + 0.035)]` (~0.9505..=1.0505). Pure
  `pub fn sun_pulse_tint_at(t: f32) -> [f32; 3]` right after that returns
  `SUN_TINT_NEUTRAL_RGB` exactly for non-finite `t`, else each channel of
  `sun_pulse_tint(t)` multiplied by `sun_glare_flicker(t)`; at `t = 0.0`
  flicker is 1.0 so it equals the base midpoint `[1.03, 1.0, 0.93]`, and
  only non-finite time returns neutral `[1.0, 1.0, 1.0]`. Wired in
  `pulse_sun_disc`: `let scale = Vec3::splat(sun_pulse_scale_at(t));` and
  `let tint = sun_pulse_tint_at(t);` replace the base calls; the
  material-change guard, `suns` query and translation/rotation are
  untouched. `sun_pulse_scale` / `sun_pulse_tint` bodies and signatures
  stay unchanged and remain runtime-reachable via the `_at` wrappers.
  Module "Sun pulse" paragraph and `pulse_sun_disc` doc updated; tests
  `sun_glare_flicker_bounded_guards_and_periodic` and
  `sun_pulse_layers_flicker_onto_base_pulse` added (existing sky tests
  unchanged; 775 tests at merge).
- **Per-mote ambient drift speed (#844)**: `ambient_fx.rs` adds documented
  public constants right after `MOTE_DRIFT_MPS`: `MOTE_DRIFT_SCALE_MIN: f32 =
  0.75` and `MOTE_DRIFT_SCALE_MAX: f32 = 1.25`, plus pure
  `pub fn mote_drift_scale(index: usize) -> f32` right after `mote_offset`:
  `s = hash_unit(index, 0x44_52_49_46)` interpolates linearly from min to max
  (`MOTE_DRIFT_SCALE_MIN + (MOTE_DRIFT_SCALE_MAX - MOTE_DRIFT_SCALE_MIN) * s`),
  so some motes drift a little slower and some a little faster than the shared
  `MOTE_DRIFT_MPS` baseline while every mote still moves forward along the
  same direction; always finite and positive, bounded 0.75..=1.25,
  deterministic in `index`. Private shared helper
  `mote_position_with_drift(index, camera, t, drift_scale)` holds the
  position/opacity math with drift term `MOTE_DRIFT_MPS * (t * drift_scale)`
  and the same non-finite guards; existing `mote_position(index, camera, t)`
  delegates with scale 1.0 (bit-identical behaviour for existing tests) and
  carries `#[allow(dead_code)]` with the comment `// constant-drift API kept
  for compatibility and tests; the live path uses mote_position_at`; new
  documented pure
  `pub fn mote_position_at(index: usize, camera: Vec3, t: f32) -> (Vec3, f32)`
  right after `mote_position` delegates with `mote_drift_scale(index)`. Wired
  in `update_motes`: `let (pos, a) = mote_position_at(index, camera, t);`
  replaces `mote_position(index, camera, t)`; twinkle/size/tint loops, mesh
  rewrite, visibility, camera/live-match gating and per-mote sway/shared
  gust/wrap/fade guards all unchanged. Module docs add a "Per-mote drift pace"
  paragraph between "Gentle sway" and "Shared gust"; tests
  `mote_drift_scale_is_bounded_varied_and_deterministic` and
  `mote_position_at_scales_drift_per_mote` added (existing tests unchanged;
  777 tests at merge).
- **Attached-anchor attach wobble (#846)**: `grapple_aim.rs` adds three
  documented public constants right after `GRAPPLE_ANCHOR_ATTACH_GLOW_AMP`:
  `GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD: f32 = 0.35`,
  `GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE: f32 = 0.6` and
  `GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S: f32 = 22.0`, plus
  documented pure `pub fn grapple_anchor_attach_wobble(age: f32) -> (f32, f32)`
  right after `grapple_anchor_attach_glow`: exactly `(0.0, 0.0)` for
  non-finite `age`, `age <= 0.0`, or once `age >= GRAPPLE_ANCHOR_ATTACH_POP_S`
  (0.22 s); otherwise `t = (age / 0.22).clamp(0.0, 1.0)`, `decay = 1.0 - t`,
  `phase = age * 22.0`, returning X tilt `0.35 * decay * sin(phase)` and Z
  tilt `0.35 * 0.6 * decay * sin(phase * 1.3)` (bounded `|tilt_x| <= 0.35`
  rad and `|tilt_z| <= 0.21` rad, both shrinking linearly inside the
  `AMP * decay` envelope; always finite and deterministic). Wired in
  `update_grapple_anchor`: `let (wobble_x, wobble_z) =
  grapple_anchor_attach_wobble(*attach_age);` computed alongside `pop` and
  `glow_boost`, and `tf.rotation = Quat::from_rotation_y(t *
  GRAPPLE_ANCHOR_SPIN_RATE) * Quat::from_rotation_x(wobble_x) *
  Quat::from_rotation_z(wobble_z);` replaces the old plain
  `Quat::from_rotation_y(...)`, so the cyan anchor marker rocks quickly as
  it pops in and rings down to the plain Y-spin rest orientation.
  Attach-age accumulation/reset, visibility, translation, scale pop, glow
  flash colours and aim-marker code stay unchanged. Module "Attached anchor
  marker" paragraph and `update_grapple_anchor` doc comment updated; tests
  `grapple_anchor_attach_wobble_tilts_decays_and_guards` and
  `grapple_anchor_attach_wobble_keeps_rest_rotation` added (existing tests
  unchanged; 779 tests at merge).
- **Main-menu wordmark colour breath (#848)**: `menu.rs` adds three
  documented public constants right after `SPLASH_BOB_AMP_PX`:
  `WORDMARK_TINT_BASE_RGB: [f32; 3] = [0.90, 0.90, 0.92]` (trough, calm
  silver-white with a faintly cool cast), `WORDMARK_TINT_CREST_RGB: [f32;
  3] = [1.0, 1.0, 1.0]` (crest, pure crisp white) and
  `WORDMARK_BREATH_RAD_PER_S: f32 = 1.4` (~4.5 s per cycle, much slower
  than the splash's 6.0 rad/s wobble), plus `struct WordmarkText;` marker
  after `SplashText`. Documented pure `pub fn wordmark_tint(t: f32) ->
  [f32; 3]` right after `splash_pulse_bob_px`: non-finite `t` returns
  `WORDMARK_TINT_BASE_RGB`; otherwise `s = 0.5 + 0.5 * sin(t *
  WORDMARK_BREATH_RAD_PER_S)` and each channel interpolates linearly from
  base (`s = 0` trough) to crest (`s = 1` crest); `t = 0` sits at the
  midpoint `(0.95, 0.95, 0.96)`; always opaque, finite, bounded per channel
  between base and crest, periodic with `TAU / 1.4`, deterministic.
  Documented pure `pub fn wordmark_color(t: f32) -> Color` right after it
  wraps `wordmark_tint(t)` in `Color::srgb` (non-finite `t` returns the base
  trough tint colour). In `spawn_menu` the `shadowed_label` return for
  `"BATTLE ROYALE"` is bound to `let wordmark = ...` and tagged with
  `commands.entity(wordmark).insert(WordmarkText)` (spawn colour literal
  `Color::srgb(0.97, 0.97, 0.97)` untouched); `pulse_wordmark(time, q:
  Query<&mut TextColor, With<WordmarkText>>)` right after `pulse_splash`
  sets `TextColor` to `wordmark_color(t)` only when changed and is
  registered right after `pulse_splash` in the chained Update system tuple.
  Existing splash helpers/constants/system, layout and spawn literal stay
  unchanged. Module presentation docs updated; tests
  `wordmark_tint_breathes_between_base_and_crest` and
  `wordmark_tint_slower_than_splash_pulse` added (existing tests unchanged;
  781 tests at merge).
- **Reload progress bar fill breath (#849)**: `hud.rs` adds two documented
  public constants right after `RELOAD_BAR_BACKDROP_COLOR`:
  `RELOAD_BAR_BREATH_AMP: f32 = 0.10` and
  `RELOAD_BAR_BREATH_RAD_PER_S: f32 = 5.0` (~1.26 s per cycle), plus
  documented pure `pub fn reload_bar_breath_scale(t: f32) -> f32` right
  after `reload_bar_fill_color`: non-finite `t` returns 1.0; otherwise
  `s = 0.5 + 0.5 * sin(t * RELOAD_BAR_BREATH_RAD_PER_S)` and the result is
  `1.0 - RELOAD_BAR_BREATH_AMP * (1.0 - s)`, breathing between 0.90x at the
  trough and exactly 1.0x at the crest with `t = 0` at the midpoint 0.95x
  (always finite, positive, bounded `[1.0 - AMP, 1.0]`, periodic
  `TAU / 5.0`, deterministic), and documented pure
  `pub fn reload_bar_live_color(progress: f32, t: f32) -> Color` right
  after: `reload_bar_fill_color(progress)` sRGB RGB channels each
  multiplied by `reload_bar_breath_scale(t)` with alpha preserved
  (non-finite `t` returns the base fill colour exactly, RGB stays
  0.0..=1.0, always finite and deterministic). Wired in `update_reload_bar`'s
  non-flash branch: `reload_bar_live_color(progress, time.elapsed_secs())`
  replaces the direct `reload_bar_fill_color(progress)`, while the
  per-weapon completion flash branch (`reload_flash_color_for`) is untouched
  and `reload_bar_fill_color` stays unchanged and runtime-reachable via the
  new helper. Module reload-bar bullet and `update_reload_bar` doc comment
  (plus nearby comment) updated; tests
  `reload_bar_breath_scale_breathes_bounded_and_guards` and
  `reload_bar_live_color_breathes_base_and_guards` added (existing tests
  unchanged; 783 tests at merge).
- **Screenshot toast settle-up slide (#851)**: `screenshot_key.rs` adds
  documented public constant `SCREENSHOT_TOAST_SLIDE_PX: f32 = 8.0` right
  after `SCREENSHOT_TOAST_POP_S` (0.24) and documented pure
  `pub fn screenshot_toast_slide_px(timer: f32) -> f32` right after
  `screenshot_toast_font_size`: non-finite timers return 0.0 (settled);
  otherwise `elapsed = (SCREENSHOT_TOAST_S - timer).max(0.0)` and
  `t = (elapsed / SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0)`, returning
  `SCREENSHOT_TOAST_SLIDE_PX * (1.0 - t)`. At arm (`timer =
  SCREENSHOT_TOAST_S = 1.4`) the toast starts 8 px below its resting
  position and slides linearly up to 0 by the end of
  `SCREENSHOT_TOAST_POP_S` (timer 1.16); timers longer than the lifetime
  clamp at the full 8 px offset, settled/negative timers return 0.0;
  always finite, bounded `0.0..=8.0` px, non-decreasing as the timer grows
  toward arm time, deterministic. `spawn_screenshot_toast` now adds
  `UiTransform::IDENTITY` to the pooled toast tuple; the
  `update_screenshot_toast` node query includes `&mut UiTransform`,
  precomputes `slide = screenshot_toast_slide_px(toast.timer)`, and writes
  `Val2::new(Val::Px(0.0), Val::Px(slide))` to `UiTransform.translation`
  only when changed (positive Y = downward because screen Y grows
  downward; the hidden early-return pattern arity was updated). Timer
  countdown, alpha check, text, colour, font-size pop, visibility and
  `install` are untouched. Module confirmation-toast paragraph and
  `update_screenshot_toast` doc comment updated; tests
  `screenshot_toast_slide_px_settles_and_guards` and
  `screenshot_toast_slide_px_syncs_with_pop_window` added (785 tests at
  merge).
- **Hitmarker hit-confirm colour flash (#852)**: `hud.rs` adds four
  documented public constants right after `HIT_SUB_KILL_COLOR`:
  `HITMARKER_BASE_RGB: [f32; 3] = [1.0, 1.0, 1.0]` (white resting body-hit
  colour), `HITMARKER_CREST_RGB: [f32; 3] = [1.0, 0.90, 0.50]` (warm gold
  crest), `HITMARKER_KILL_BASE_RGB: [f32; 3] = [1.0, 0.25, 0.18]` (kill
  red resting colour) and `HITMARKER_KILL_CREST_RGB: [f32; 3] = [1.0, 0.70,
  0.32]` (hot bright orange crest), plus documented pure
  `pub fn hitmarker_flash_color(hitmarker_timer: f32, killed: bool) -> Color`
  right after `hit_sub_color`: non-finite or non-positive timers return the
  resting base colour exactly (`Color::srgb` of white for a body hit, kill
  red for a kill); otherwise `t = (hitmarker_timer /
  CROSS_HIT_POP_S).clamp(0.0, 1.0)` (0.1 s window, same as
  `hitmarker_font_size`) and each channel interpolates linearly from base
  (t = 0, rest) to crest (t = 1, hit-confirm peak), clamping at the crest
  for over-long timers. Always opaque, finite, each channel bounded
  between base and crest, deterministic. Wired in `update_hud`'s hitmarker
  branch, where `c.0 = hitmarker_flash_color(local.hitmarker_timer,
  local.last_hit_killed);` replaces the static `if local.last_hit_killed`
  kill-red / white colour write; the font pop, subline and everything else
  are unchanged. Module Hitmarker bullet, constant docs, helper docs and
  the update-branch comment updated; tests
  `hitmarker_flash_color_flashes_and_guards` and
  `hitmarker_flash_color_matches_font_pop_window` added (787 tests at
  merge combined with #851).
- **Audio toast settle-up slide (#854)**: `audio.rs` adds documented public
  constant `AUDIO_TOAST_SLIDE_PX: f32 = 8.0` right after
  `AUDIO_TOAST_POP_S` (0.24) and documented pure
  `pub fn audio_toast_slide_px(timer: f32) -> f32` right after
  `audio_toast_font_size`: non-finite timers return 0.0 (settled);
  otherwise `elapsed = (AUDIO_TOAST_S - timer).max(0.0)` and
  `t = (elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0)`, returning
  `AUDIO_TOAST_SLIDE_PX * (1.0 - t)`. At arm (`timer = AUDIO_TOAST_S =
  1.2`) the toast starts 8 px below its resting position and slides
  linearly up to 0 by the end of `AUDIO_TOAST_POP_S` (timer 0.96); timers
  longer than the total clamp at the full 8 px offset, settled/negative
  timers return 0.0; always finite, bounded `0.0..=8.0` px, non-decreasing
  as the timer grows toward arm time, deterministic. `spawn_audio_toast`
  now adds `UiTransform::IDENTITY` to the pooled toast tuple (after
  `TextLayout::justify(Justify::Center)`); the `update_audio_toast` node
  query includes `&mut UiTransform`, the hidden early-return pattern
  arity was updated, `slide = audio_toast_slide_px(toast.timer)` is
  precomputed before the loop, and
  `Val2::new(Val::Px(0.0), Val::Px(slide))` is written to
  `UiTransform.translation` only when changed (positive Y = downward
  because screen Y grows downward). Timer countdown, alpha check, text,
  tint/colour, font-size pop, visibility, `audio_keys` and `install` are
  untouched. Module toast paragraph and `update_audio_toast` doc comment
  updated; tests `audio_toast_slide_px_settles_and_guards` and
  `audio_toast_slide_px_syncs_with_pop_window` added, existing tests
  unchanged (789 tests at merge).
- **Render toast settle-up slide (#856)**: `render.rs` adds documented public
  constant `RENDER_TOAST_SLIDE_PX: f32 = 8.0` right after
  `RENDER_TOAST_POP_S` (0.24) and documented pure
  `pub fn render_toast_slide_px(timer: f32) -> f32` right after
  `render_toast_font_size`: non-finite timers return 0.0 (settled);
  otherwise `elapsed = (RENDER_TOAST_S - timer).max(0.0)` and
  `t = (elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0)`, returning
  `RENDER_TOAST_SLIDE_PX * (1.0 - t)`. At arm (`timer = RENDER_TOAST_S =
  1.2`) the toast starts 8 px below its resting position and slides
  linearly up to 0 by the end of `RENDER_TOAST_POP_S` (timer 0.96); timers
  longer than the total clamp at the full 8 px offset, settled/negative
  timers return 0.0; always finite, bounded `0.0..=8.0` px, non-decreasing
  as the timer grows toward arm time, deterministic. `spawn_render_toast`
  now adds `UiTransform::IDENTITY` to the pooled toast tuple (after
  `TextLayout::justify(Justify::Center)`); the `update_render_toast` node
  query includes `&mut UiTransform`, the hidden early-return pattern
  arity was updated, `slide = render_toast_slide_px(toast.timer)` is
  precomputed before the visible loop, and
  `Val2::new(Val::Px(0.0), Val::Px(slide))` is written to
  `UiTransform.translation` only when changed (positive Y = downward
  because screen Y grows downward). Timer countdown, alpha check,
  tint/colour, font-size pop, visibility and the rest of `render.rs` are
  untouched. Module toast paragraph and `update_render_toast` doc comment
  updated; tests `render_toast_slide_px_settles_and_guards` and
  `render_toast_slide_px_syncs_with_pop_window` added, existing tests
  unchanged (791 tests at merge).
- **Kill-feed row slide-in (#858)**: `hud.rs` adds documented public
  constant `FEED_SLIDE_PX: f32 = 12.0` right after `FEED_FADE_IN_S` (0.15)
  and documented pure `pub fn feed_slide_px(age: f32) -> f32` right after
  `feed_fade_in_alpha`: non-finite `age` returns 0.0; `age >=
  FEED_FADE_IN_S` returns 0.0; `age <= 0.0` returns `FEED_SLIDE_PX`;
  otherwise `t = (age / FEED_FADE_IN_S).clamp(0.0, 1.0)` and it returns
  `FEED_SLIDE_PX * (1.0 - t)`. A fresh row starts 12 px left of its
  resting spot and slides linearly right to 0 over `FEED_FADE_IN_S`
  (0.15 s) in sync with the fade-in alpha (`feed_fade_in_alpha`); always
  finite, bounded `0.0..=12.0` px, non-increasing as age grows,
  deterministic. `spawn_hud`'s feed loop insert tuple now adds
  `UiTransform::IDENTITY` alongside `FeedRow(i)`, `Visibility::Hidden`
  and `Name`; the `update_hud` pooled kill-feed query `p4` was extended
  with `&mut UiTransform`, its loop pattern binds `tr`, computes
  `let slide = feed_slide_px(*age);` and writes
  `Val2::new(Val::Px(-slide), Val::Px(0.0))` to `tr.translation` only when
  changed (negative X = left on screen because screen X grows rightward);
  hidden `else` branch and all other HUD branches/systems untouched.
  Module Kill feed bullet and the comment above the kill-feed loop
  updated; tests `feed_slide_px_slides_in_and_guards` and
  `feed_slide_px_syncs_with_fade_in_window` added, existing tests
  unchanged (793 tests at merge).
- **Equip toast settle-up slide (#860)**: `hud.rs` adds documented public
  constant `EQUIP_TOAST_SLIDE_PX: f32 = 12.0` right after
  `EQUIP_TOAST_POP_S` (0.25) and documented pure
  `pub fn equip_toast_slide_px(timer: f32, duration: f32) -> f32` right after
  `equip_toast_font_size_for`: non-finite `timer` or `duration`, or
  non-positive `duration`, returns 0.0 (settled); otherwise `elapsed =
  (duration - timer).max(0.0)` and `t = (elapsed / EQUIP_TOAST_POP_S)
  .clamp(0.0, 1.0)`, returning `EQUIP_TOAST_SLIDE_PX * (1.0 - t)`. At arm
  (`timer = duration`) the toast starts 12 px below its resting position and
  slides linearly up to 0 by the end of `EQUIP_TOAST_POP_S` (timer `duration
  - 0.25` = 1.55 s for the base 1.8 s duration); timers longer than duration
  clamp at the full 12 px, settled/expired/negative timers return 0.0;
  bounded `0.0..=12.0` px, non-decreasing as `timer` grows toward `duration`,
  finite and deterministic. `spawn_hud`'s equip toast insert adds
  `UiTransform::IDENTITY` alongside `EquipToastText`, `Visibility::Hidden`
  and `Name::new("HudEquipToast")`; `update_hud`'s `With<EquipToastText>`
  query (`p6`) was extended with `&mut UiTransform`, the visible branch
  computes `slide = equip_toast_slide_px(hud.equip_toast_timer,
  EQUIP_TOAST_S)` and writes `Val2::new(Val::Px(0.0), Val::Px(slide))` to
  `tr.translation` only when changed (positive Y = downward because screen Y
  grows downward); hidden branch, timer arming and all other writes
  untouched. Module equip-toast bullet and loop comment updated; tests
  `equip_toast_slide_px_slides_up_and_guards` and
  `equip_toast_slide_px_syncs_with_pop_window` added, existing tests
  unchanged (795 tests at merge).
- **Muzzle smoke tumble decay (#861)**: `vfx.rs` adds documented public
  constant `MUZZLE_SMOKE_TUMBLE_DECAY: f32 = 0.45` right after
  `CASING_TUMBLE_DECAY` and documented pure
  `pub fn muzzle_smoke_tumble_angle_scale(t01: f32) -> f32` right after
  `casing_tumble_angle_scale`: non-finite `t01` returns 1.0; otherwise
  `t = t01.clamp(0.0, 1.0)` and it returns `1.0 - MUZZLE_SMOKE_TUMBLE_DECAY *
  t`, easing linearly from 1.0 at spawn down to 0.55 at end of life (so the
  instantaneous rate starts at 1.0x spin and ends at `1.0 - 2.0 * 0.45` =
  0.1x, still positive so rotation never reverses); bounded [0.55, 1.0],
  finite and deterministic. Wired in `update_vfx`'s particle transform block:
  `tumble_age` is now a `match p.kind` where `ParticleKind::Casing => p.age *
  casing_tumble_angle_scale(p.age / p.life)`, `ParticleKind::MuzzleSmoke =>
  p.age * muzzle_smoke_tumble_angle_scale(p.age / p.life)`, `_ => p.age`;
  casing behavior unchanged and all other kinds keep plain `p.age`
  constant-rate tumble, while translation/scale/fade/velocity/drag/growth
  stay untouched. Module muzzle-smoke paragraph, casing paragraph's
  constant-rate note, and `ParticleKind::MuzzleSmoke` doc comment updated;
  tests `muzzle_smoke_tumble_angle_scale_eases_and_guards` and
  `muzzle_smoke_tumble_angle_scale_keeps_spawn_and_monotonic_rotation` added,
  existing tests unchanged (797 tests at merge combined with #860).
- **Zone shrink banner settle-down slide (#863)**: `hud.rs` adds documented
  public constant `ZONE_BANNER_SLIDE_PX: f32 = 10.0` right after
  `ZONE_BANNER_POP_S` (0.3) and documented pure
  `pub fn zone_banner_slide_px(timer: f32, duration: f32) -> f32` right
  after `zone_banner_font_size`: non-finite `timer` or `duration`, or
  non-positive `duration`, returns 0.0 (settled); otherwise `elapsed =
  (duration - timer).max(0.0)` and `t = (elapsed / ZONE_BANNER_POP_S)
  .clamp(0.0, 1.0)`, returning `ZONE_BANNER_SLIDE_PX * (1.0 - t)`. At arm
  (`timer = duration`) the banner starts 10 px above its resting position
  and slides linearly down to 0 by the end of `ZONE_BANNER_POP_S` (timer
  `duration - 0.3` = 2.2 s for the base 2.5 s duration, with f32 rounding
  leaving ~1.8e-6 px at that exact boundary; tests allow 1e-5); timers
  longer than duration clamp at the full 10 px, settled/expired/negative
  timers return 0.0; bounded `0.0..=10.0` px, non-decreasing as `timer`
  grows toward `duration`, finite and deterministic. `spawn_hud`'s zone
  banner insert adds `UiTransform::IDENTITY` alongside `ZoneBannerText`,
  `Visibility::Hidden` and `Name::new("HudZoneBanner")`; `update_hud`'s
  `With<ZoneBannerText>` query (`p5`) was extended with `&mut UiTransform`,
  the loop binds `tr`, the visible branch computes `let slide =
  zone_banner_slide_px(hud.zone_banner_timer, ZONE_BANNER_S);` and writes
  `Val2::new(Val::Px(0.0), Val::Px(-slide))` to `tr.translation` only when
  changed (negative Y = upward because screen Y grows downward, so the
  banner starts above rest and settles down to 0); hidden branch, text
  rebuild, colour/font writes and all other HUD code untouched. Module
  zone-banner bullet and loop comment updated; tests
  `zone_banner_slide_px_slides_down_and_guards` and
  `zone_banner_slide_px_syncs_with_pop_window` added, existing tests
  unchanged (799 tests at merge).
- **Grapple aim marker appearance spin-in boost (#864)**: `grapple_aim.rs`
  adds documented public constant `GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD: f32 =
  1.2` right after `GRAPPLE_AIM_APPEAR_GLOW_AMP` and documented pure
  `pub fn grapple_aim_appear_spin_boost(age: f32) -> f32` right after
  `grapple_aim_appear_glow`: non-finite `age` returns exactly 0.0 (safe
  fallback); otherwise `u = (age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0,
  1.0)` (`GRAPPLE_AIM_APPEAR_POP_S = 0.16`) and it returns
  `GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD * u * (2.0 - u)`, an ease-out curve
  rising from 0.0 at age 0 (or younger) to 1.2 rad at the end of 0.16 s and
  clamped at that phase offset for older ages; derivative
  `2.0 * AMP * (1.0 - u) / S` starts at 15 rad/s extra spin at appearance
  and tapers linearly to 0 at the window end so the twirl joins the steady
  Y spin smoothly; bounded `0.0..=1.2` rad, non-decreasing with age, finite
  and deterministic. Wired in `update_grapple_aim`: `let spin_boost =
  grapple_aim_appear_spin_boost(*appear_age);` computed alongside `pop`
  and `glow_boost`, and `tf.rotation = Quat::from_rotation_y(t *
  GRAPPLE_AIM_SPIN_RATE + spin_boost);` replaces the plain Y spin;
  appear-age reset/advance, visibility, translation, scale pop, glow
  colour writes, hidden branch and `update_grapple_anchor` untouched.
  Module aim "Look" paragraph, `update_grapple_aim` doc comment and
  constant/helper docs updated; tests
  `grapple_aim_appear_spin_boost_twirls_and_guards` and
  `grapple_aim_appear_spin_boost_keeps_rest_and_settles` added, existing
  tests unchanged (801 tests at merge combined with #863).
- **Fight banner settle-rise slide on arm (#866)**: `hud.rs` adds documented
  public constant `FIGHT_BANNER_SLIDE_PX: f32 = 14.0` right after
  `FIGHT_BANNER_POP_S` (0.3, before `FIGHT_BANNER_RGB`) and documented pure
  `pub fn fight_banner_slide_px(timer: f32, duration: f32) -> f32` right
  after `fight_banner_font_size`: non-finite `timer` or `duration`, or
  non-positive `duration`, returns 0.0 (settled); otherwise `elapsed =
  (duration - timer).max(0.0)` and `t = (elapsed / FIGHT_BANNER_POP_S)
  .clamp(0.0, 1.0)`, returning `FIGHT_BANNER_SLIDE_PX * (1.0 - t)`. At arm
  (`timer = duration`) the banner starts 14 px below its resting position
  and rises linearly to 0 by the end of `FIGHT_BANNER_POP_S` (0.3 s, timer
  0.6 for the base `FIGHT_BANNER_S` 0.9 s; f32 rounding near 0.6 may leave
  ~1e-6 px, tests allow 1e-5); timers longer than duration clamp at the
  full 14 px, settled/expired/negative timers return 0.0; bounded
  `0.0..=14.0` px, non-decreasing as `timer` grows toward `duration`,
  finite and deterministic. `spawn_hud`'s fight banner insert adds
  `UiTransform::IDENTITY` alongside `FightBannerText`, `Visibility::Hidden`
  and `Name::new("HudFightBanner")`; `update_hud`'s `With<FightBannerText>`
  query (`p7`) was extended with `&mut UiTransform`, the loop binds `tr`,
  the visible branch computes `let slide = fight_banner_slide_px(
  hud.fight_banner_timer, FIGHT_BANNER_S);` and writes
  `Val2::new(Val::Px(0.0), Val::Px(slide))` to `tr.translation` only when
  changed (positive Y = downward because screen Y grows downward, so the
  banner starts below rest and rises up to 0); hidden branch, text/colour/
  font-size writes, timer arming and all other HUD code untouched. Module
  fight-banner bullet and loop comment updated; tests
  `fight_banner_slide_px_rises_and_guards` and
  `fight_banner_slide_px_syncs_with_pop_window` added, existing tests
  unchanged (803 tests at merge).
- **Muzzle-flash quad flicker (#867)**: `vfx.rs` adds documented public
  constants `MUZZLE_FLASH_FLICKER_AMP: f32 = 0.08` and
  `MUZZLE_FLASH_FLICKER_RAD_PER_S: f32 = 47.0` right after
  `MUZZLE_FLASH_GROW_SCALE`, and documented pure
  `pub fn muzzle_flash_flicker(t: f32) -> f32` right after
  `muzzle_flash_size`: non-finite `t` returns 1.0 (no flicker); otherwise
  `1.0 + MUZZLE_FLASH_FLICKER_AMP * sin(t * MUZZLE_FLASH_FLICKER_RAD_PER_S)`
  (0.92x..=1.08x, positive, periodic with period TAU/47.0 ~ 0.134 s, finite
  and deterministic). `update_vfx` passes `time.elapsed_secs()` as a new
  final `now: f32` parameter to private `update_muzzle`, which computes
  `let flicker = muzzle_flash_flicker(now);` and changes the quad size line
  to `let s = muzzle_flash_size(t, &local.weapon.id) * flicker * if lit {
  1.0 } else { 0.0 };` so each shot's flash crackles and shimmers while it
  burns/grows; quad translation/rotation/spin, visibility, tip anchor,
  materials, per-weapon life and all other vfx systems untouched. Module
  muzzle-flash paragraph updated; tests
  `muzzle_flash_flicker_bounded_guards_and_periodic` and
  `muzzle_flash_flicker_scales_flash_size_and_guards` added, existing tests
  unchanged (805 tests at merge combined with #866).
- **HUD death-screen text settle slide (#869)**: `hud.rs` adds documented
  `pub const DEATH_SLIDE_PX: f32 = 10.0` right after `DEATH_POP_S`, plus
  documented pure `pub fn death_slide_px(elapsed: f32) -> f32` right after
  `death_font_size`: non-finite `elapsed` returns 0.0 (settled); otherwise
  `t = (1.0 - elapsed.max(0.0) / DEATH_POP_S).clamp(0.0, 1.0)` and returns
  `DEATH_SLIDE_PX * t` - at death (`elapsed <= 0`) the text starts 10 px
  below its resting position and rises linearly to 0 over `DEATH_POP_S`
  (0.45 s), resting at 0 afterwards; bounded 0.0..=10.0 px, non-increasing
  with elapsed, finite and deterministic. `spawn_hud`'s pooled death text
  node now inserts `(DeathText, Visibility::Hidden, UiTransform::IDENTITY)`
  in one tuple (previously separate inserts; `text_node` untouched), and
  `HudTextRow` gained an optional `tr: Option<&'w mut UiTransform>` field
  like the existing `color`/`font`/`vis` fields. In `update_hud`'s big
  text-row loop death branch, after the font-size pop, it computes
  `let slide = death_slide_px(hud.death_fade_timer);` and writes
  `Val2::new(Val::Px(0.0), Val::Px(slide))` to `tr.translation` only when
  changed (positive Y = downward because screen Y grows downward, so the
  text sits below rest at death and slides up as it fades in); non-death
  rows have no `UiTransform` (`tr` is `None`) and are unchanged, as are the
  other branches/systems, fade colour and font-size pop. Module
  death-screen bullet and death-branch comment updated; tests
  `death_slide_px_settles_and_guards` and `death_slide_px_syncs_with_font_pop`
  added, existing tests unchanged (807 tests at merge).
- **Voxel chip tumble decay (#871)**: `vfx.rs` adds documented public
  constant `CHIP_TUMBLE_DECAY: f32 = 0.4` right after
  `MUZZLE_SMOKE_TUMBLE_DECAY` and documented pure
  `pub fn chip_tumble_angle_scale(t01: f32) -> f32` right after
  `muzzle_smoke_tumble_angle_scale`: non-finite `t01` returns 1.0 (no
  easing); otherwise `t = t01.clamp(0.0, 1.0)` and it returns
  `1.0 - CHIP_TUMBLE_DECAY * t`, easing linearly from 1.0 at spawn down to
  0.6 at end of life (so the instantaneous rate starts at 1.0x spin and
  ends at `1.0 - 2.0 * 0.4` = 0.2x, still positive so rotation never
  reverses); bounded [0.6, 1.0], finite and deterministic. Wired in
  `update_vfx`'s `tumble_age` match: a new
  `ParticleKind::ImpactChip | ParticleKind::DeathChip => p.age *
  chip_tumble_angle_scale(p.age / p.life)` arm sits after the unchanged
  `Casing` and `MuzzleSmoke` easing arms and before the unchanged `_ =>
  p.age` arm (Dust/Spark), so debris spins fastest at impact and settles as
  it falls while casing/muzzle-smoke easing and
  translation/scale/fade/velocity/drag/growth stay untouched. Module docs
  near the impact-burst paragraph and the `ParticleKind::ImpactChip` /
  `ParticleKind::DeathChip` doc comments updated; tests
  `chip_tumble_angle_scale_eases_and_guards` and
  `chip_tumble_angle_scale_keeps_spawn_and_monotonic_rotation` added,
  existing tests unchanged (809 tests at merge).
- **Grapple rope energy flicker (#873)**: `game.rs` adds documented public
  constants `GRAPPLE_ROPE_FLICKER_AMP: f32 = 0.07` and
  `GRAPPLE_ROPE_FLICKER_RAD_PER_S: f32 = 23.0` right after
  `GRAPPLE_ROPE_PULSE_RAD_PER_S`, documented pure
  `pub fn grapple_rope_flicker(t: f32) -> f32` right after
  `grapple_rope_color`: non-finite `t` returns 1.0 (no flicker); otherwise
  `1.0 + GRAPPLE_ROPE_FLICKER_AMP * sin(t * GRAPPLE_ROPE_FLICKER_RAD_PER_S)`,
  bounded 0.93x..=1.07x, positive, periodic with period `TAU / 23.0`
  (~0.27 s), finite and deterministic. Documented pure
  `pub fn grapple_rope_color_at(t: f32) -> Color`: non-finite `t` returns
  `GRAPPLE_ROPE_BASE_COLOR` (`Color::srgb(1.0, 0.62, 0.2)`) exactly;
  otherwise each sRGB RGB channel of the unchanged `grapple_rope_color(t)`
  is multiplied by `grapple_rope_flicker(t)` with alpha preserved (sRGB
  channels may reach slightly above 1.0 at the flicker crest, like other
  HDR-tinted helpers). Wired in `draw_grapple`: `gizmos.line` now passes
  `grapple_rope_color_at(time.elapsed_secs())` in place of
  `grapple_rope_color(time.elapsed_secs())`; camera pick, phase check,
  `weapon_tip`, anchor args and everything else untouched, and base
  `grapple_rope_color` stays unchanged and runtime-reachable through the
  `_at` wrapper. Module docs ("Attached grapple rope" paragraph) and
  constant/helper docs updated; tests
  `grapple_rope_flicker_bounded_guards_and_periodic` and
  `grapple_rope_color_at_scales_pulse_and_guards` added, existing tests
  unchanged (including `grapple_rope_color_pulses_base_to_glow_and_guards`;
  811 tests at merge).
- **Main-menu footer hint colour breath (#875)**: `menu.rs` adds three
  documented public constants right after `WORDMARK_BREATH_RAD_PER_S`:
  `FOOTER_HINT_TINT_BASE_RGB: [f32; 3] = [0.65, 0.65, 0.68]` (trough, muted
  grey matching the spawn colour), `FOOTER_HINT_TINT_CREST_RGB: [f32; 3] =
  [0.82, 0.84, 0.90]` (crest, brighter slightly cooler grey) and
  `FOOTER_HINT_BREATH_RAD_PER_S: f32 = 1.75` (~3.6 s per cycle, distinct
  from the wordmark's 1.4 rad/s), plus `struct FooterHintText;` marker right
  after `WordmarkText`. Documented pure `pub fn footer_hint_tint(t: f32) ->
  [f32; 3]` right after `wordmark_color`: non-finite `t` returns
  `FOOTER_HINT_TINT_BASE_RGB`; otherwise `s = 0.5 + 0.5 * sin(t *
  FOOTER_HINT_BREATH_RAD_PER_S)` and each channel interpolates linearly from
  base (`s = 0` trough) to crest (`s = 1` crest); `t = 0` sits at the
  midpoint `(0.735, 0.745, 0.79)`; always opaque, finite, bounded per channel
  base..crest, periodic with `TAU / 1.75`, deterministic. Documented pure
  `pub fn footer_hint_color(t: f32) -> Color` right after it wraps
  `footer_hint_tint(t)` in `Color::srgb` (non-finite `t` returns the base
  trough tint colour). In `spawn_menu` the footer hint `shadowed_label`
  return is bound as `hint` and tagged with
  `commands.entity(hint).insert(FooterHintText)` (spawn colour literal
  `Color::srgb(0.65, 0.65, 0.68)`, version label and footer layout
  untouched); `pulse_footer_hint(time, q: Query<&mut TextColor,
  With<FooterHintText>>)` right after `pulse_wordmark` sets `TextColor` to
  `footer_hint_color(t)` only when changed and is registered right after
  `pulse_wordmark` in the chained Update system tuple. Existing
  wordmark/splash helpers and tests unchanged. Module presentation docs
  updated; tests `footer_hint_tint_breathes_between_base_and_crest` and
  `footer_hint_tint_distinct_tempo_from_wordmark` added (813 tests at
  merge).
- **Interact-prompt ammo subline breathing pulse (#877)**: `hud.rs` adds
  documented public constants right after `AMMO_SUB_COLOR`:
  `INTERACT_PROMPT_BASE_RGB: [f32; 3] = [0.78, 0.90, 1.0]` (trough, cool
  pale blue-white), `INTERACT_PROMPT_CREST_RGB: [f32; 3] = [1.0, 0.93,
  0.62]` (crest, warm pale gold) and `INTERACT_PROMPT_PULSE_RAD_PER_S: f32
  = 4.0` (~1.57 s cycle). Documented pure `pub fn interact_prompt_color(t:
  f32) -> Color` right after `ammo_sub_color_for`: non-finite `t` returns
  the trough `INTERACT_PROMPT_BASE_RGB` colour; otherwise `s = 0.5 + 0.5 *
  sin(t * INTERACT_PROMPT_PULSE_RAD_PER_S)` and each sRGB channel
  interpolates linearly from base (`s = 0` trough) to crest (`s = 1`
  crest), so `t = 0` sits at the midpoint `(0.89, 0.915, 0.81)`; always
  opaque, finite, each channel bounded base..crest (red/green rise base ->
  crest while blue falls 1.0 -> 0.62), periodic with `TAU / 4.0`,
  deterministic. Wired in `update_hud`'s ammo-subline colour block: `c.0 =
  if !local.interact_prompt.is_empty() { interact_prompt_color(t) } else {
  ammo_sub_color_for(local.reloading > 0.0, low_ammo, local.state.alive, t,
  &local.weapon.id) };` — while the floor-loot interact prompt is present
  on the bottom-right ammo subline (`local.interact_prompt` appended after a
  newline by `game::loot_pickup_prompt`) the subline colour breathes
  between cool pale blue-white and warm pale gold; when the prompt is empty
  the unchanged reload-amber / per-weapon low-ammo pulse / resting
  steel-blue colours from `ammo_sub_color_for` apply. Module docs (Ammo
  description) and nearby comment updated; `ammo_sub_color_for` and all
  other helpers untouched; tests
  `interact_prompt_color_pulses_between_base_and_crest` and
  `interact_prompt_color_stands_out_from_ammo_subline` added, existing tests
  unchanged (815 tests at merge).
- **Menu button label warm pulse (#879)**: `menu.rs` adds documented public
  `MENU_BTN_LABEL_CREST_RGB: [f32; 3] = [1.0, 0.93, 0.76]` right after
  `MENU_BTN_HOVER_CREST_RGB` (crest tint, warm sunlit cream). Documented
  pure `pub fn menu_button_label_pulse_color(base: Color, t: f32) -> Color`
  right after `menu_button_color_at`: non-finite `t` returns `base`
  exactly; otherwise `s = 0.5 + 0.5 * sin(t * MENU_BTN_PULSE_RAD_PER_S)`
  (rate 4.0, same sine phase as the scale/fill pulse) and each sRGB channel
  interpolates linearly from `base` (s = 0 trough) to
  `MENU_BTN_LABEL_CREST_RGB` (s = 1 crest), preserving `base`'s alpha, so a
  white label sits at the midpoint `(1.0, 0.965, 0.88)` at `t = 0`; always
  finite, each channel bounded base..crest, periodic with `TAU / 4.0`,
  deterministic. Pure `pub fn menu_button_label_color_at(base, active,
  selected, hovered, pressed, t) -> Color` right after it returns
  `menu_button_label_pulse_color(base, t)` only when `active && (selected
  || hovered) && !pressed`, else `base` exactly. `struct MenuBtnLabel {
  button: Entity, base: Color }` marker right after `MenuBtn`, inserted on
  the label entity in `menu_button_sized` right after the `TextShadow`
  insert; `style_menu_button_labels` right after `style_menu_buttons` (and
  registered right after it in the chained Update tuple) writes
  `TextColor` only when changed. Pressed, resting and inactive labels keep
  their exact spawn colour; existing helpers/tests unchanged. Module
  stone-bevel button bullet updated; tests
  `menu_button_label_pulse_color_warms_and_guards` and
  `menu_button_label_color_at_pulses_only_hovered_selected` added (817
  tests at merge).
- **Crosshair target-lock breathing pulse (#880)**: `hud.rs` adds
  documented public constants right after `CROSS_TARGET_COLOR`:
  `CROSS_TARGET_PULSE_COLOR: Color = Color::srgba(1.0, 0.55, 0.38, 1.0)`
  (crest, brighter warm orange-red) and
  `CROSS_TARGET_PULSE_RAD_PER_S: f32 = 3.0` (~2.09 s per cycle). Documented
  pure `pub fn crosshair_target_pulse_color(t: f32) -> Color` right after
  `crosshair_color`: non-finite `t` returns `CROSS_TARGET_COLOR` exactly
  (`[1.0, 0.28, 0.22, 0.95]`); otherwise `s = 0.5 + 0.5 * sin(t *
  CROSS_TARGET_PULSE_RAD_PER_S)` and each sRGBA channel (including alpha)
  interpolates linearly from `CROSS_TARGET_COLOR` (s = 0 trough) to
  `CROSS_TARGET_PULSE_COLOR` (s = 1 crest), so `t = 0` sits at the midpoint
  `(1.0, 0.415, 0.30, 0.975)`; always finite, each channel bounded
  base..crest, periodic with `TAU / 3.0`, deterministic. Documented pure
  `pub fn crosshair_color_at(reloading, hit, killed, on_enemy, t) -> Color`
  right after it returns `crosshair_target_pulse_color(t)` only when
  `!reloading && !hit && on_enemy`, and every other combination delegates
  exactly to the unchanged `crosshair_color(reloading, hit, killed,
  on_enemy)` (reload dim, hit white, kill red-orange, normal colour
  precedence unchanged). Wired in `update_hud`: `let cross_color =
  crosshair_color_at(local.reloading > 0.0, show_hit,
  local.last_hit_killed, on_enemy, t);` replaces the direct
  `crosshair_color(...)` call; tick loop, gap logic, `on_enemy` raycast and
  every other HUD branch untouched. Module crosshair docs and nearby
  comment updated; existing tests unchanged; tests
  `crosshair_target_pulse_color_breathes_and_guards` and
  `crosshair_color_at_pulses_only_target_state` added (819 tests at merge
  combined with #879).
- **Cloud layer vertical float (#883)**: `sky.rs` adds documented public
  constants right after `HIGH_CLOUD_GUST_RAD_PER_S`:
  `LOW_CLOUD_FLOAT_AMP_M: f32 = 0.5`, `LOW_CLOUD_FLOAT_RAD_PER_S: f32 =
  0.22` (~28.6 s cycle), `HIGH_CLOUD_FLOAT_AMP_M: f32 = 0.85` and
  `HIGH_CLOUD_FLOAT_RAD_PER_S: f32 = 0.18` (~34.9 s cycle), plus documented
  pure `pub fn cloud_float_y(t: f32, amp: f32, rate: f32) -> f32` right
  after `cloud_drift_x`: non-finite `t`, `amp` or `rate` returns 0.0
  exactly; otherwise `amp * sin(t * rate)`, so a layer rises to `+amp` at
  the crest and sinks to `-amp` at the trough around its resting height.
  Always finite, bounded `[-|amp|, |amp|]`, periodic with `TAU / |rate|`
  (constant 0 when `rate` is 0), deterministic. Wired in `drift_clouds`:
  `low_float = cloud_float_y(elapsed, LOW_CLOUD_FLOAT_AMP_M,
  LOW_CLOUD_FLOAT_RAD_PER_S)` and `high_float =
  cloud_float_y(elapsed, HIGH_CLOUD_FLOAT_AMP_M,
  HIGH_CLOUD_FLOAT_RAD_PER_S)` are written as `t.translation.y = 2.0 +
  low_float` / `2.0 + high_float` for the low/high cloud layers alongside
  the unchanged x drift/gust offsets (`translation.x = centre_x +
  offset`); resting y 2.0 matches the spawn transforms, so spawn
  transforms, z, drift/gust, breath/tints and wrap stay untouched. Module
  "Cloud float" paragraph, constant/helper docs and `drift_clouds` doc
  updated; tests `cloud_float_y_bounded_periodic_and_guards` and
  `cloud_float_y_layers_out_of_step` added (existing tests unchanged; 821
  tests at merge).
- **Render toast fade-tail exit float (#884)**: `render.rs` adds documented
  public constant `RENDER_TOAST_EXIT_PX: f32 = 6.0` right after
  `RENDER_TOAST_SLIDE_PX` (8.0), plus documented pure guarded
  `pub fn render_toast_exit_px(timer: f32) -> f32` right after
  `render_toast_slide_px`: non-finite `timer` returns 0.0 exactly;
  otherwise `remaining = timer.clamp(0.0, RENDER_TOAST_FADE_S)` (`0.4`) and
  it returns `RENDER_TOAST_EXIT_PX * (1.0 - remaining / RENDER_TOAST_FADE_S)`,
  so it is 0 while `timer >= 0.4` (not yet fading) and drifts linearly from
  0 to 6 px as the timer runs from the start of the fade tail down to 0,
  clamping at 6 px for negative timers. Always finite, bounded `0.0..=6.0`,
  non-increasing as `timer` grows, deterministic. Wired in
  `update_render_toast`: `let exit = render_toast_exit_px(toast.timer);` and
  the per-node translation becomes `Val2::new(Val::Px(0.0), Val::Px(slide -
  exit))` (positive Y = downward on screen, so subtracting `exit` lifts the
  text upward as it fades; the arm settle slide window and the fade-tail
  exit do not overlap). Timer countdown, alpha gate, line text, tint/colour
  composition, font-size pop, visibility and pooling stay untouched. Module
  render-toast paragraph and `update_render_toast` doc updated; tests
  `render_toast_exit_px_floats_during_fade_and_guards` and
  `render_toast_exit_px_composes_with_slide_settle` added (existing tests
  unchanged; 823 tests at merge combined with #883).
- **Audio toast fade-tail exit float (#887)**: `audio.rs` adds documented
  public constant `AUDIO_TOAST_EXIT_PX: f32 = 6.0` right after
  `AUDIO_TOAST_SLIDE_PX` (8.0), plus documented pure guarded
  `pub fn audio_toast_exit_px(timer: f32) -> f32` right after
  `audio_toast_slide_px`: non-finite `timer` returns 0.0 exactly;
  otherwise `remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S)` (`0.4`) and
  it returns `AUDIO_TOAST_EXIT_PX * (1.0 - remaining / AUDIO_TOAST_FADE_S)`,
  so it is 0 while `timer >= 0.4` (not yet fading) and drifts linearly from
  0 to 6 px as the timer runs from the start of the fade tail down to 0,
  clamping at 6 px for negative timers. Always finite, bounded `0.0..=6.0`,
  non-increasing as `timer` grows, deterministic. Wired in
  `update_audio_toast`: `let exit = audio_toast_exit_px(toast.timer);` and
  the per-node translation becomes `Val2::new(Val::Px(0.0), Val::Px(slide -
  exit))` (positive Y = downward on screen, so subtracting `exit` lifts the
  text upward as it fades; the arm settle slide window and the fade-tail
  exit do not overlap). Timer countdown, alpha gate, line text, tint/colour
  composition, font-size pop, visibility and pooling stay untouched. Module
  audio-toast paragraph and `update_audio_toast` doc updated; tests
  `audio_toast_exit_px_floats_during_fade_and_guards` and
  `audio_toast_exit_px_composes_with_slide_settle` added (existing tests
  unchanged; 825 tests at merge).
- **Screenshot toast fade-tail exit float (#889)**: `screenshot_key.rs` adds
  documented public constant `SCREENSHOT_TOAST_EXIT_PX: f32 = 6.0` right
  after `SCREENSHOT_TOAST_SLIDE_PX` (8.0), plus documented pure guarded
  `pub fn screenshot_toast_exit_px(timer: f32) -> f32` right after
  `screenshot_toast_slide_px`: non-finite `timer` returns 0.0 exactly;
  otherwise `remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S)` (`0.4`)
  and it returns `SCREENSHOT_TOAST_EXIT_PX * (1.0 - remaining /
  SCREENSHOT_TOAST_FADE_S)`, so it is 0 while `timer >= 0.4` (not yet fading)
  and drifts linearly from 0 to 6 px as the timer runs from the start of the
  fade tail down to 0, clamping at 6 px for negative timers. Always finite,
  bounded `0.0..=6.0`, non-increasing as `timer` grows, deterministic. Wired
  in `update_screenshot_toast`:
  `let exit = screenshot_toast_exit_px(toast.timer);` and the per-node
  translation becomes `Val2::new(Val::Px(0.0), Val::Px(slide - exit))`
  (positive Y = downward on screen, so subtracting `exit` lifts the text
  upward as it fades; the arm settle slide window and the fade-tail exit do
  not overlap). Timer countdown, alpha gate, line text, tint/colour
  composition, font-size pop, visibility and pooling stay untouched. Module
  screenshot-toast paragraph and `update_screenshot_toast` doc updated; tests
  `screenshot_toast_exit_px_floats_during_fade_and_guards` and
  `screenshot_toast_exit_px_composes_with_slide_settle` added (existing tests
  unchanged; 827 tests at merge).
- **Hit-pop tumble spin decay (#891)**: `vfx.rs` adds documented public
  constant `HIT_POP_TUMBLE_DECAY: f32 = 0.35` right after `CHIP_TUMBLE_DECAY`
  (0.4), plus documented pure guarded
  `pub fn hit_pop_tumble_angle_scale(t01: f32) -> f32` right after
  `chip_tumble_angle_scale`: non-finite `t01` returns 1.0 exactly; otherwise
  `t = t01.clamp(0.0, 1.0)` and it returns `1.0 - HIT_POP_TUMBLE_DECAY * t`,
  easing linearly from 1.0 at spawn down to 0.65 at end of life. The
  instantaneous tumble rate starts at 1.0x spin and ends at
  `1.0 - 2.0 * HIT_POP_TUMBLE_DECAY` = 0.3x (still positive so the rotation
  never reverses); always finite, bounded `0.65..=1.0`, deterministic. Wired
  in `update_vfx`'s hit-pop rotation block: `let angle_t = t *
  hit_pop_tumble_angle_scale(t);` (t is the normalized life `hp.age / life`)
  and `tf.rotation = Quat::from_euler(EulerRot::YXZ, angle_t * yaw * spin,
  angle_t * pitch * spin, 0.0)`, replacing `t * yaw * spin` / `t * pitch *
  spin`, so a fresh hit pop spins fastest as it punches out and its tumble
  eases off as it shrinks away. Pop scale (`hit_pop_scale`, `pop_scale`),
  spin rates (`hit_pop_spin_rates`), `sanitize_impact_scale`, life
  computation, visibility and every other particle kind stay untouched.
  Module `//!` hit-pop paragraph and helper docs updated; tests
  `hit_pop_tumble_angle_scale_eases_and_guards` and
  `hit_pop_tumble_angle_scale_keeps_spawn_and_monotonic_rotation` added
  (existing tests unchanged; 829 tests at merge).
- **Kill-feed row fade-tail slide-out (#893)**: `hud.rs` adds documented
  public constant `FEED_EXIT_PX: f32 = 8.0` right after `FEED_SLIDE_PX`
  (12.0), plus documented pure guarded `pub fn feed_exit_px(age: f32) ->
  f32` right after `feed_slide_px`: non-finite `age` returns 0.0 exactly;
  otherwise `fade_start = FEED_TTL_S - FEED_FADE_S` (5.0) and
  `f = ((age - fade_start) / FEED_FADE_S).clamp(0.0, 1.0)`, returning
  `FEED_EXIT_PX * f`, so it is 0.0 through the first 5.0 s, ramps linearly
  from 0 to 8 px across the final `FEED_FADE_S` (1.0 s) fade-out tail, and
  clamps at 8 px for older ages. Always finite, bounded `0.0..=8.0`,
  non-decreasing with age, deterministic. Wired in `update_hud`'s
  kill-feed loop: `let exit = feed_exit_px(*age);` after `slide`, and the
  target translation becomes `Val2::new(Val::Px(-(slide + exit)),
  Val::Px(0.0))` (negative X = left on screen because screen X grows
  rightward), still written only when changed, so rows slide in from 12 px
  left to rest, rest mid-life, then drift an extra 8 px further left while
  fading out. Fade-in slide, fade-out alpha, colour rules, font-size pop
  and visibility stay untouched. Module Kill feed bullet and the comment
  above the kill-feed loop updated; tests
  `feed_exit_px_slides_out_and_guards` and
  `feed_exit_px_composes_with_slide_in` added (existing tests unchanged;
  831 tests at merge).
- **Dust puff tumble spin decay (#895)**: `vfx.rs` adds documented public
  constant `DUST_TUMBLE_DECAY: f32 = 0.45` right after
  `HIT_POP_TUMBLE_DECAY` (0.35), plus documented pure guarded
  `pub fn dust_tumble_angle_scale(t01: f32) -> f32` right after
  `hit_pop_tumble_angle_scale`: non-finite `t01` returns 1.0 exactly;
  otherwise `t = t01.clamp(0.0, 1.0)` and it returns
  `1.0 - DUST_TUMBLE_DECAY * t`, easing linearly from 1.0 at spawn down to
  0.55 at end of life. The instantaneous tumble rate starts at 1.0x spin and
  ends at `1.0 - 2.0 * DUST_TUMBLE_DECAY` = 0.1x (still positive so the
  rotation never reverses); always finite, bounded `0.55..=1.0`,
  deterministic. Wired in `update_vfx`'s `tumble_age` match: added arm
  `ParticleKind::Dust => p.age * dust_tumble_angle_scale(p.age / p.life)`
  before `_ => p.age`; the Casing, MuzzleSmoke and
  ImpactChip|DeathChip arms and `_ => p.age` (Spark) are unchanged, as are
  the transform/scale/fade paths, so fresh dust puffs spin livelier when
  kicked up and settle into a calmer roll as they swell and fade. Module
  docs (stale constant-rate dust tumble notes corrected, plus a new
  dust-easing paragraph), `ParticleKind::Dust` doc comment and the inline
  `tumble_age` comment updated; tests
  `dust_tumble_angle_scale_eases_and_guards` and
  `dust_tumble_angle_scale_keeps_spawn_and_monotonic_rotation` added
  (existing tests unchanged; 833 tests at merge).
- **Live tracer tint shimmer (#897)**: `game.rs` adds documented public
  constants `TRACER_SHIMMER_AMP: f32 = 0.12` and
  `TRACER_SHIMMER_RAD_PER_S: f32 = 29.0` right after
  `TRACER_SPARK_CYCLES`, plus documented pure guarded
  `pub fn tracer_shimmer(t: f32) -> f32` right after `tracer_tint`:
  non-finite `t` returns 1.0 exactly; otherwise
  `1.0 + TRACER_SHIMMER_AMP * (t * TRACER_SHIMMER_RAD_PER_S).sin()`,
  bounded 0.88x..=1.12x, positive, periodic with `TAU / 29.0` (~0.22 s
  cycle), finite and deterministic. Documented pure
  `pub fn tracer_shimmered_tint(weapon_id: &str, t: f32) -> TracerTint`
  right after it: non-finite `t` returns the unchanged
  `tracer_tint(weapon_id)` exactly; otherwise both `base` and `emissive`
  rgb triples are scaled componentwise by `tracer_shimmer(t)` so the shared
  additive tracer material glimmers as streaks fly. Wired in
  `update_viewmodel` immediately after the `applied_finish` weapon-change
  block: per frame `if let Some(h) = viewmodel.tracer_mat.clone() {
  tint_tracer(&mut materials, &h, &tracer_shimmered_tint(&local.weapon.id,
  time.elapsed_secs())); }`. Static `tracer_tint` / `tint_tracer` /
  `apply_weapon_finish` and all other systems are unchanged. Module tracer
  docs and constant/helper docs updated; tests
  `tracer_shimmer_bounded_guards_and_periodic` and
  `tracer_shimmered_tint_scales_tint_and_guards` added (existing tests
  unchanged; 835 tests at merge).
- **Grapple anchor attach spin-in (#899)**: `grapple_aim.rs` adds documented
  public constant `GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD: f32 = 1.2` right
  after `GRAPPLE_ANCHOR_ATTACH_GLOW_AMP` (before
  `GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD`), plus documented pure guarded
  `pub fn grapple_anchor_attach_spin_boost(age: f32) -> f32` right after
  `grapple_anchor_attach_wobble` (before `grapple_anchor_glow`): exactly
  0.0 for non-finite `age`; otherwise `u = (age /
  GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0)`
  (`GRAPPLE_ANCHOR_ATTACH_POP_S = 0.22`) and it returns
  `GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD * u * (2.0 - u)`, an ease-out curve
  from 0.0 at attach to 1.2 rad at the end of the 0.22 s window, then
  clamped at that phase offset for older ages. Its derivative
  `2.0 * AMP * (1.0 - u) / S` starts at about 10.9 rad/s of extra spin right
  at attach and tapers linearly to 0, so the twirl joins the steady reverse
  Y spin smoothly; always finite, bounded `0.0..=1.2` rad, non-decreasing
  with age, deterministic. Wired in `update_grapple_anchor`: added
  `let spin_boost = grapple_anchor_attach_spin_boost(*attach_age);` next to
  pop/wobble, and the rotation becomes
  `Quat::from_rotation_y(t * GRAPPLE_ANCHOR_SPIN_RATE + spin_boost) *
  Quat::from_rotation_x(wobble_x) * Quat::from_rotation_z(wobble_z)`
  (`GRAPPLE_ANCHOR_SPIN_RATE = -1.2` rad/s). Attach pop/glow/wobble, scale,
  visibility, translation, the hidden branch and the aim marker stay
  untouched. Module attached-anchor paragraph, `update_grapple_anchor` doc
  comment and constant/helper docs updated; tests
  `grapple_anchor_attach_spin_boost_twirls_and_guards` and
  `grapple_anchor_attach_spin_boost_keeps_rest_and_settles` added
  (existing tests unchanged; 837 tests at merge).
- **Loot beacon gentle vertical float (#901)**: `loot_visual.rs` adds
  documented public constants `LOOT_BEAM_FLOAT_AMP_M: f32 = 0.04` and
  `LOOT_BEAM_FLOAT_RATE_RAD_PER_S: f32 = 0.9` right after
  `LOOT_BEAM_SHIMMER_RATE_SCALE_MAX` (before `LOOT_HIGHLIGHT_SCALE`), plus
  documented pure guarded `pub fn loot_beam_float(t: f32, phase: f32) -> f32`
  right after `loot_beam_center_y`: non-finite `t` or `phase` returns 0.0
  (beam at its steady centre); otherwise `(t *
  LOOT_BEAM_FLOAT_RATE_RAD_PER_S + phase).sin() * LOOT_BEAM_FLOAT_AMP_M`, a
  slow breathing drift bounded `[-0.04, 0.04]` m, periodic with period `TAU
  / 0.9` (~6.98 s), finite and deterministic. Documented pure
  `pub fn loot_beam_float_for(t: f32, phase: f32, weapon_id: &str) -> f32`
  right after it: `loot_beam_float(t, phase) *
  loot_beam_weapon_scale(weapon_id).y` (weapon beacon height multiplier:
  sniper 1.35, lmg 1.2, shotgun 1.1, smg 0.85, rifle and unknown/empty ids
  1.0), so taller heavy beacons drift a little more and the SMG less;
  non-finite `t`/`phase` returns 0.0, rifle/unknown/empty ids reproduce
  `loot_beam_float` exactly, bounded by `0.04 * 1.35` (+-0.054 m), finite
  and deterministic. Wired in `update_loot_visuals`: the beam translation y
  becomes `loot_beam_center_y_for(anchor.y, &item.weapon_id) + lift +
  loot_beam_float_for(t, phase, &item.weapon_id)` with per-slot `phase = i as
  f32 * 0.9`, where `lift` is the unchanged highlighted-slot lift; the pure
  beam-centre helpers still return the steady centre only, leaving crate
  bob/spin/wobble, highlight lift/scale, beam shimmer scale, material swap,
  visibility, hidden branch and other systems unchanged. Module docs header,
  helper docs and the stale "beam does not bob (steady beacon)" notes on
  `loot_beam_center_y_for`/`loot_beam_center_y` updated; tests
  `loot_beam_float_is_bounded_periodic_and_safe` and
  `loot_beam_float_for_scales_with_beacon_height_and_guards` added (existing
  tests unchanged; 839 tests at merge).
- **Equip toast fade-tail upward exit float (#903)**: `hud.rs` adds
  documented public constant `EQUIP_TOAST_EXIT_PX: f32 = 6.0` right after
  `EQUIP_TOAST_SLIDE_PX` (12.0) and documented pure
  `pub fn equip_toast_exit_px(timer: f32) -> f32` right after
  `equip_toast_slide_px`: non-finite `timer` returns 0.0; otherwise
  `remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S)` (`EQUIP_TOAST_FADE_S`
  = 0.5) and it returns `EQUIP_TOAST_EXIT_PX * (1.0 - remaining /
  EQUIP_TOAST_FADE_S)`. The toast holds its resting height while `timer >=
  0.5`, drifts linearly upward from 0 to 6 px as the timer runs from the
  start of the fade tail (0.5 s) down to 0, and clamps at 6 px for negative
  timers; bounded `0.0..=6.0` px, non-increasing as `timer` grows, finite
  and deterministic. Wired in `update_hud`'s equip toast block: after
  `let slide = equip_toast_slide_px(hud.equip_toast_timer, EQUIP_TOAST_S);`
  it adds `let exit = equip_toast_exit_px(hud.equip_toast_timer);` and
  writes `Val2::new(Val::Px(0.0), Val::Px(slide - exit))` to
  `tr.translation` only when changed (negative Y = upward on screen), so
  fading labels lift away rather than just dissolving in place; the 0.25 s
  slide-in pop window (`EQUIP_TOAST_POP_S`, ends at timer 1.55) never
  overlaps the 0.5 s fade tail. Alpha pulse, tint breath, font pop, text,
  material, visibility, hidden branch and other HUD panels unchanged.
  Module equip-toast bullet and constant/helper docs updated; tests
  `equip_toast_exit_px_drifts_up_and_guards` and
  `equip_toast_exit_px_composes_with_slide_in` added, existing tests
  unchanged (841 tests at merge).
- **Per-mote ambient twinkle tempo (#905)**: `ambient_fx.rs` adds
  documented public constants right after `MOTE_SIZE_TWINKLE_MIN`:
  `MOTE_TWINKLE_RATE_SCALE_MIN: f32 = 0.75` and
  `MOTE_TWINKLE_RATE_SCALE_MAX: f32 = 1.3`, plus private salt
  `MOTE_TWINKLE_RATE_SALT: u64 = 0x54_01`. Documented pure
  `pub fn mote_twinkle_rate_scale(index: usize) -> f32` returns
  `0.75 + (1.3 - 0.75) * hash_unit(index, 0x54_01)`, a deterministic
  per-index tempo multiplier in 0.75..=1.3 (~1.275..=2.21 rad/s against
  `MOTE_TWINKLE_RATE = 1.7`), always finite and bounded. Documented pure
  `pub fn mote_twinkle_tempo(index: usize, t: f32) -> f32` returns 1.0 for
  non-finite `t` (no shimmer); otherwise it keeps the `mote_twinkle` shape
  at `rate = MOTE_TWINKLE_RATE * mote_twinkle_rate_scale(index)` with phase
  `hash_unit(index, 0x54_00) * TAU`, `s = 0.5 + 0.5 * sin(t * rate + phase)`,
  and returns `MOTE_TWINKLE_MIN + (1 - MOTE_TWINKLE_MIN) * s`, bounded
  `[0.65, 1.0]`, periodic with per-mote period `TAU / (1.7 * scale)`,
  finite and deterministic. Documented pure
  `pub fn mote_size_scale_tempo(index: usize, t: f32) -> f32` maps
  `mote_twinkle_tempo` linearly from its trough (`MOTE_TWINKLE_MIN`) to its
  crest (1.0) onto `[MOTE_SIZE_TWINKLE_MIN, 1.0]` (0.8..=1.0); non-finite
  `t` returns 1.0. Documented pure
  `pub fn mote_tint_tempo(index: usize, t: f32) -> [f32; 3]` applies the
  same warm/cool breath as `mote_tint_at` (base `mote_color(index)` pulled
  toward `MOTE_COOL_RGB` by `MOTE_TINT_COOL_PULL` at dim and
  `MOTE_WARM_RGB` by `MOTE_TINT_WARM_PULL` at bright) but driven by
  `mote_twinkle_tempo`, so tint stays in step with the mote's own tempo;
  non-finite `t` returns the base tint exactly and channels stay in 0..=1.
  Wired in `update_motes`: alpha `a * mote_twinkle_tempo(index, t)`, size
  `mote_size_scale_tempo(index, t)` and tints `mote_tint_tempo(index, t)`;
  camera/live logic, visibility and the mesh position/colour-writing loops
  stay untouched. Legacy base-tempo helpers `mote_twinkle`, `mote_size_scale`
  and `mote_tint_at` are unchanged for compatibility and tests (now
  `#[allow(dead_code)]` with justification comments, matching
  `mote_position`); drift/position helpers (`mote_drift_scale`, `mote_sway`,
  `mote_gust`, `mote_position_at`) unchanged. Module docs, `update_motes`
  docs and constant/helper docs updated; tests
  `mote_twinkle_rate_scale_varies_bounded_and_deterministic` and
  `mote_tempo_helpers_keep_phase_vary_rate_and_sync` added (existing tests
  unchanged; 843 tests at merge).
- **Zone banner fade-tail upward exit float (#907)**: `hud.rs` adds
  documented public constant `ZONE_BANNER_EXIT_PX: f32 = 6.0` right after
  `ZONE_BANNER_SLIDE_PX` (10.0) and documented pure
  `pub fn zone_banner_exit_px(timer: f32) -> f32` right after
  `zone_banner_slide_px`: non-finite `timer` returns 0.0; otherwise
  `remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S)` (`ZONE_BANNER_FADE_S`
  = 0.6) and it returns `ZONE_BANNER_EXIT_PX * (1.0 - remaining /
  ZONE_BANNER_FADE_S)`. The banner holds its resting height while `timer >=
  0.6`, drifts linearly upward from 0 to 6 px as the timer runs from the
  start of the fade tail (0.6 s) down to 0, and clamps at 6 px for negative
  timers; bounded `0.0..=6.0` px, non-increasing as `timer` grows, finite
  and deterministic. Wired in `update_hud`'s zone banner block: after
  `let slide = zone_banner_slide_px(hud.zone_banner_timer, ZONE_BANNER_S);`
  it adds `let exit = zone_banner_exit_px(hud.zone_banner_timer);` and
  computes `let target = Val2::new(Val::Px(0.0), Val::Px(-(slide + exit)));`
  (negative Y = upward drift on screen during the fade tail), so fading
  warnings lift away rather than just dissolving in place; the 0.3 s
  slide-in pop window (`ZONE_BANNER_POP_S`, ends at timer 2.2 for the base
  2.5 s duration) never overlaps the 0.6 s fade tail. Banner colour/tint/
  pulse (`zone_banner_color_at`), text, font-size pop, visibility, hidden
  branch and other HUD panels unchanged. Module docs zone-banner bullet and
  constant/helper docs updated; tests
  `zone_banner_exit_px_drifts_up_and_guards` and
  `zone_banner_exit_px_composes_with_slide_in` added, existing tests
  unchanged (845 tests at merge).
- **Scorch decal in-plane spawn twist (#910)**: `vfx.rs` adds documented
  public constant `DECAL_SPAWN_SPIN_AMP_RAD: f32 = 0.55` (~31.5 degrees)
  right after `DECAL_SPAWN_POP_AMP` (0.25) and documented pure
  `pub fn decal_spawn_spin(age: f32) -> f32` right after `decal_spawn_pop`:
  non-finite `age` or `age >= DECAL_SPAWN_POP_S` (`DECAL_SPAWN_POP_S` =
  0.08) returns 0.0; `age <= 0.0` returns `DECAL_SPAWN_SPIN_AMP_RAD`
  (0.55); otherwise `t = (age / DECAL_SPAWN_POP_S).clamp(0.0, 1.0)` and it
  returns `DECAL_SPAWN_SPIN_AMP_RAD * (1.0 - t) * (1.0 - t)` - an ease-out
  quadratic decay from the full twist at placement to 0 by the end of the
  0.08 s window, in sync with `decal_spawn_pop`. The instantaneous angular
  speed magnitude `2 * AMP * (1 - t) / S` starts at ~13.75 rad/s and tapers
  linearly to 0, so the twist settles smoothly without a snap or reversal
  and the cumulative rotation stays continuous and monotonic; always
  finite, bounded `0.0..=0.55`, non-increasing as `age` grows,
  deterministic. `Decal` gains `base_rot: Quat` (the resting
  `decal_orientation(normal, spin)`), initialised to `Quat::IDENTITY` in
  the pool setup; `place_decal` stores `base_rot: rotation` and starts the
  transform at the full twist `tf.rotation = rotation *
  Quat::from_rotation_y(decal_spawn_spin(0.0))` so a fresh decal is twisted
  on its first frame. `update_vfx`'s decal loop sets
  `tf.rotation = d.base_rot * Quat::from_rotation_y(decal_spawn_spin(d.age))`
  alongside the existing scale pop; post-multiplied about local +Y (the
  surface normal after `decal_orientation`), so the quad stays flush on the
  wall while twisting in-plane. Fade/hold/shrink scale math
  (`decal_fade_scale_scaled`), pop scale (`decal_spawn_pop`),
  `decal_orientation`/`decal_placement`, the hide-when-expired branch,
  pool round-robin and other particles/systems stay unchanged. Module
  header decal paragraph, `Decal` struct doc, pool setup doc, `place_decal`
  doc and constant/helper docs updated; tests
  `decal_spawn_spin_twirls_and_guards` and
  `decal_spawn_spin_twists_in_plane_and_settles` added (existing tests
  unchanged; 849 tests at merge).
- **Fight banner fade-tail upward exit float (#911)**: `hud.rs` adds
  documented public constant `FIGHT_BANNER_EXIT_PX: f32 = 6.0` right after
  `FIGHT_BANNER_SLIDE_PX` (14.0) and documented pure
  `pub fn fight_banner_exit_px(timer: f32) -> f32` right after
  `fight_banner_slide_px`: non-finite `timer` returns 0.0; otherwise
  `remaining = timer.clamp(0.0, FIGHT_BANNER_FADE_S)` (`FIGHT_BANNER_FADE_S`
  = 0.35) and it returns `FIGHT_BANNER_EXIT_PX * (1.0 - remaining /
  FIGHT_BANNER_FADE_S)`. The banner holds its resting height while
  `timer >= 0.35`, ramps linearly upward from 0 to 6 px as the timer runs
  from the start of the fade tail (0.35 s) down to 0, and clamps at 6 px
  for negative timers; bounded `0.0..=6.0` px, non-increasing as `timer`
  grows, finite and deterministic. Wired in `update_hud`'s fight banner
  block: after `let slide = fight_banner_slide_px(hud.fight_banner_timer,
  FIGHT_BANNER_S);` it adds `let exit =
  fight_banner_exit_px(hud.fight_banner_timer);` and computes `let target =
  Val2::new(Val::Px(0.0), Val::Px(slide - exit));` (slide positive = below
  rest; subtracting exit drifts upward as the banner fades, negative Y =
  upward on screen), so the fading banner lifts away rather than just
  dissolving in place; the 0.3 s slide-in rise window
  (`FIGHT_BANNER_POP_S`, ends at timer 0.6 for the base 0.9 s duration)
  never overlaps the 0.35 s fade tail. Alpha pulse/tint breath
  (`fight_banner_color_at`), font-size pop, text, visibility, hidden branch
  and other HUD panels unchanged. Module docs fight banner bullet and
  constant/helper docs updated; tests `fight_banner_exit_px_lifts_and_guards`
  and `fight_banner_exit_px_composes_with_slide_in` added, existing tests
  unchanged (851 tests at merge).
- **Death-screen text breathing pulse (#914)**: `hud.rs` adds documented
  public constants right after `DEATH_SLIDE_PX`: `DEATH_TEXT_TINT_CREST_RGB:
  [f32; 3] = [1.0, 0.52, 0.42]` (hot orange-red), `DEATH_TEXT_BREATH_PULL:
  f32 = 0.35`, `DEATH_TEXT_BREATH_MIN_ALPHA: f32 = 0.84` and
  `DEATH_TEXT_BREATH_RAD_PER_S: f32 = 3.2`, plus documented pure
  `pub fn death_text_color_at(elapsed: f32, t: f32) -> Color` right after
  `death_color`: non-finite `elapsed` or `t` returns the unchanged
  `death_color(elapsed)` exactly (no pulse); otherwise `s = 0.5 + 0.5 *
  sin(t * DEATH_TEXT_BREATH_RAD_PER_S)` (0 at the breath trough, 1 at the
  crest; ~1.96 s cycle at 3.2 rad/s), `k = DEATH_TEXT_BREATH_PULL * s`,
  each sRGB channel of `death_color(elapsed)` is lerped `base + (crest -
  base) * k` toward `DEATH_TEXT_TINT_CREST_RGB`, and the alpha is the
  `death_fade_alpha` envelope multiplied by `DEATH_TEXT_BREATH_MIN_ALPHA +
  (1.0 - DEATH_TEXT_BREATH_MIN_ALPHA) * s` (84%..=100% of the fade alpha),
  so the label warms from death red toward hot orange-red and brightens at
  each crest and returns to its base red through the trough; always finite,
  each channel bounded between base and crest, alpha in
  `0.0..=death_fade_alpha(elapsed)`, periodic with `TAU / 3.2`,
  deterministic. Wired in `update_hud`'s death text loop as `c.0 =
  death_text_color_at(hud.death_fade_timer, t);` replacing
  `death_color(hud.death_fade_timer)`; the font-size pop
  (`death_font_size`), slide-up (`death_slide_px`), visibility, alive reset
  (`death_fade_timer = 0.0`) and static `death_color` / `death_fade_alpha` /
  `death_font_size` / `death_slide_px` helpers stay unchanged. Module docs
  death-screen bullet and constant/helper docs updated; tests
  `death_text_color_at_breathes_bounded_and_guards` and
  `death_text_color_at_respects_fade_envelope` added, existing tests
  unchanged (853 tests at merge).
- **Sun-glare warm crest tint (#916)**: `sky.rs` adds documented public
  constant `SUN_GLARE_WARM_AMP: f32 = 0.12` right after
  `SUN_GLARE_FLICKER_RAD_PER_S`, plus documented pure
  `pub fn sun_glare_warm_tint_at(t: f32) -> [f32; 3]` right after
  `sun_pulse_tint_at`: starts from `base = sun_pulse_tint_at(t)` (the
  unchanged slow 0.8 rad/s warm pulse `sun_pulse_tint` with uniform fast
  `sun_glare_flicker` brightness); non-finite `t` returns that unchanged
  base exactly (neutral fallback, no warm boost); otherwise `s = 0.5 + 0.5
  * sin(t * SUN_GLARE_FLICKER_RAD_PER_S)` (0 at flicker trough, 1 at
  crest), `k = SUN_GLARE_WARM_AMP * s`, returning `[base[0] + k, base[1] +
  k * 0.5, base[2] + k * 0.15]` - an additive warm boost with red gaining
  the full 0.12 at crest, green 0.06 and blue 0.018, so the sun disc flares
  warmer as its fast glint peaks. Trough equals `base` exactly; always
  finite positive, each channel bounded between `base` and `base +
  SUN_GLARE_WARM_AMP * [1.0, 0.5, 0.15]` (roughly up to 1.228 red, 1.157
  green, 1.115 blue at crest), deterministic. The additive warm shift is
  periodic at the flicker period `TAU / 4.3` (~1.46 s), but the full tint
  is not flicker-periodic because it also carries the slower 0.8 rad/s
  warm pulse. Wired in `pulse_sun_disc`: `let tint =
  sun_glare_warm_tint_at(t);` replaces `sun_pulse_tint_at(t)`; the scale
  path `sun_pulse_scale_at(t)` and material write-if-changed are unchanged,
  and static `sun_pulse_tint`, `sun_pulse_tint_at`, `sun_glare_flicker` and
  `sun_pulse_scale_at` remain unchanged. Module docs, `pulse_sun_disc` doc
  comment and constant/helper docs updated; tests
  `sun_glare_warm_tint_at_warms_crest_and_guards` and
  `sun_glare_warm_tint_at_periodic_and_deterministic` added (existing tests
  unchanged; 855 tests at merge).
- **Loot highlight wobble boost (#917)**: `loot_visual.rs` adds documented
  public constant `LOOT_HIGHLIGHT_WOBBLE_SCALE: f32 = 1.35` right after
  `LOOT_HIGHLIGHT_BEAM_SCALE`, plus documented pure
  `pub fn loot_highlight_wobble_scale(highlighted: bool) -> f32` right after
  `loot_highlight_beam_scale`: returns `LOOT_HIGHLIGHT_WOBBLE_SCALE`
  (1.35) when `highlighted` (the nearest in-range loot crate) and exactly
  `1.0` otherwise; always finite positive, bounded `[1.0, 1.35]`,
  deterministic. Wired in `update_loot_visuals`: `let wobble_scale =
  loot_highlight_wobble_scale(highlighted);`, then `let (tilt_x, tilt_z) =
  loot_wobble_for(t, phase, &item.weapon_id);` with `tilt_x` and `tilt_z`
  each multiplied by `wobble_scale` before the unchanged rotation
  composition `Quat::from_rotation_y(loot_spin_y_for(...)) *
  Quat::from_rotation_x(tilt_x) * Quat::from_rotation_z(tilt_z)`; the
  per-weapon wobble scale (`loot_wobble_weapon_scale`) composes underneath,
  so heavy crates stay calmer than the SMG while the highlighted crate
  rocks 35% livelier than its own baseline. Spin angle, bob/hover, highlight
  lift, highlight scale pulse, beam pulse/shimmer/float, materials,
  visibility, the hidden branch and other systems are unchanged. Module docs
  and inline comment updated; tests
  `loot_highlight_wobble_scale_boosts_only_highlighted` and
  `loot_highlight_wobble_scale_composes_with_wobble` added (existing tests
  unchanged; 857 tests at merge).
- **Spark spawn scale pop (#919)**: `vfx.rs` adds documented public constants
  right after `DUST_TUMBLE_DECAY`: `SPARK_SPAWN_POP_S: f32 = 0.06` and
  `SPARK_SPAWN_POP_AMP: f32 = 0.35`, plus documented pure
  `pub fn spark_spawn_pop(age: f32) -> f32` right after
  `dust_tumble_angle_scale`: returns `1.0` for non-finite `age` or `age >=
  SPARK_SPAWN_POP_S`; `1.0 + SPARK_SPAWN_POP_AMP` (1.35) at `age <= 0.0`;
  otherwise `1.0 + SPARK_SPAWN_POP_AMP * (1.0 - (age /
  SPARK_SPAWN_POP_S).clamp(0.0, 1.0))`, decaying linearly back to 1.0 over
  0.06 s in sync with the spark's fade shrink; bounded `1.0..=1.35`,
  non-increasing as `age` grows, finite and deterministic. Wired in
  `update_vfx`'s particle loop: `let spawn_pop = match p.kind {
  ParticleKind::Spark => spark_spawn_pop(p.age), _ => 1.0 };` and
  `tf.scale = Vec3::splat((s * spawn_pop).max(0.004));`, layered on the
  unchanged spark shrink curve (`p.size * fade.powf(0.4).max(0.05)`); casings,
  muzzle smoke, chips, dust puffs and hit pops multiply by exactly 1.0 and
  stay unchanged, and tumble easing, physics, hide-when-expired, emitters,
  decals, muzzle flashes and pooling are untouched. Module header spark
  paragraph, `ParticleKind::Spark` doc comment and const/helper docs updated;
  tests `spark_spawn_pop_pops_and_settles` and
  `spark_spawn_pop_composes_with_fade_shrink` added (existing tests unchanged;
  859 tests at merge).
- **Menu backdrop overlay alpha breath (#920)**: `menu.rs` adds documented
  public constants after `FOOTER_HINT_BREATH_RAD_PER_S`: `MENU_BACKDROP_RGB:
  [f32; 3] = [0.03, 0.02, 0.015]`, `MENU_BACKDROP_ALPHA_BASE: f32 = 0.40`,
  `MENU_BACKDROP_BREATH_AMP: f32 = 0.05` and
  `MENU_BACKDROP_BREATH_RAD_PER_S: f32 = 0.9`, a `MenuBackdropOverlay` marker
  component on the existing full-screen dark warm overlay spawn in
  `spawn_menu` (initial `BackgroundColor(menu_backdrop_color(0.0))`), plus
  documented pure `menu_backdrop_alpha(t: f32) -> f32` and
  `menu_backdrop_color(t: f32) -> Color` after `footer_hint_color`:
  non-finite `t` returns `MENU_BACKDROP_ALPHA_BASE` (0.40) exactly; otherwise
  alpha = `0.40 + 0.05 * sin(t * 0.9)` (trough 0.35, crest 0.45, always
  positive so the overlay never hides, periodic with `TAU / 0.9` ~6.98 s,
  finite and deterministic); `menu_backdrop_color` wraps
  `MENU_BACKDROP_RGB` with `menu_backdrop_alpha(t)` in `Color::srgba` and
  non-finite `t` gives base alpha 0.40 with the fixed RGB. New system
  `breathe_menu_backdrop` queries `&mut BackgroundColor` with
  `With<MenuBackdropOverlay>` and writes `menu_backdrop_color(time.elapsed_secs())`
  only when changed, registered in `install` right after `pulse_footer_hint`
  in the chained Update tuple; dirt backdrop, footer, panels and other menu
  elements unchanged. Module header menu backdrop note and const/helper/system
  docs updated; tests `menu_backdrop_alpha_breathes_bounded_and_guards` and
  `menu_backdrop_color_keeps_rgb_and_is_periodic` added (existing tests
  unchanged; 861 tests at merge).
- **Audio toast fade-tail font recede (#922)**: `audio.rs` adds documented
  public constant `AUDIO_TOAST_EXIT_SHRINK_FRAC: f32 = 0.12` right after
  `AUDIO_TOAST_EXIT_PX` (6.0) and documented pure guarded
  `pub fn audio_toast_exit_shrink_scale(timer: f32) -> f32` right after
  `audio_toast_exit_px`: non-finite `timer` returns 1.0 (no shrink);
  otherwise `remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S)` (`0.4`) and
  it returns `1.0 - AUDIO_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining /
  AUDIO_TOAST_FADE_S)`, so the toast keeps full size (1.0) while `timer >=
  0.4` and recedes linearly to 1.0 - 0.12 = 0.88 as the timer runs from the
  fade start down to 0, clamping at 0.88 for negative timers; bounded
  `[0.88, 1.0]`, positive, non-decreasing as `timer` grows, finite and
  deterministic. Wired in `update_audio_toast` as
  `let next_size = FontSize::Px(audio_toast_font_size(toast.timer) *
  audio_toast_exit_shrink_scale(toast.timer));`, composed with the
  unchanged arm-time font pop (`AUDIO_TOAST_BASE_FONT_PX = 18.0`,
  `AUDIO_TOAST_POP_SCALE_AMP = 0.22` peak 21.96 px, `AUDIO_TOAST_POP_S =
  0.24`; the pop settles at timer 0.96, well before the 0.4 s fade tail
  starts), so the live font size spans 15.84 px..21.96 px; alpha pulse,
  tint breath, slide, exit float and all other helpers unchanged. Module
  toast paragraph, `update_audio_toast` doc comment and const/helper docs
  updated; tests `audio_toast_exit_shrink_scale_shrinks_in_fade_and_guards`
  and `audio_toast_exit_shrink_scale_composes_with_font_pop` added
  (existing tests unchanged; 863 tests at merge).
- **Brass casing spawn scale pop (#923)**: `vfx.rs` adds documented public
  constants right after `SPARK_SPAWN_POP_AMP`: `CASING_SPAWN_POP_S: f32 =
  0.07` and `CASING_SPAWN_POP_AMP: f32 = 0.22`, plus documented pure guarded
  `pub fn casing_spawn_pop(age: f32) -> f32` right after `spark_spawn_pop`:
  non-finite `age` or `age >= CASING_SPAWN_POP_S` returns 1.0; `age <= 0.0`
  returns `1.0 + CASING_SPAWN_POP_AMP` (1.22); otherwise
  `1.0 + CASING_SPAWN_POP_AMP * (1.0 - (age / CASING_SPAWN_POP_S).clamp(0.0,
  1.0))`, decaying linearly back to 1.0 over 0.07 s in sync with the casing
  fade shrink; bounded `[1.0, 1.22]`, non-increasing as `age` grows, finite
  and deterministic. Wired in `update_vfx`'s particle loop: the `spawn_pop`
  match adds `ParticleKind::Casing => casing_spawn_pop(p.age),` alongside
  the unchanged `ParticleKind::Spark => spark_spawn_pop(p.age)` and
  `_ => 1.0`, with `tf.scale = Vec3::splat((s * spawn_pop).max(0.004));`
  layered on the unchanged casing shrink curve
  `p.size * fade.powf(0.4).max(0.05)`; dust, muzzle smoke, chips, hit pops,
  decals, physics, tumble easing and emission unchanged. Module docs
  particle paragraph, `ParticleKind::Casing` doc comment, const/helper docs
  and `spawn_pop` comment updated; tests `casing_spawn_pop_pops_and_settles`
  and `casing_spawn_pop_composes_with_fade_shrink` added (existing tests
  unchanged; 865 tests at merge).
- **Screenshot toast fade-tail font recede (#925)**: `screenshot_key.rs` adds
  documented public constant `SCREENSHOT_TOAST_EXIT_SHRINK_FRAC: f32 = 0.12`
  right after `SCREENSHOT_TOAST_EXIT_PX` (6.0) and documented pure guarded
  `pub fn screenshot_toast_exit_shrink_scale(timer: f32) -> f32` right after
  `screenshot_toast_exit_px`: non-finite `timer` returns 1.0 (no shrink);
  otherwise `remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S)` (`0.4`)
  and it returns `1.0 - SCREENSHOT_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining /
  SCREENSHOT_TOAST_FADE_S)`, so the toast keeps full size (1.0) while `timer
  >= 0.4` and recedes linearly to 1.0 - 0.12 = 0.88 as the timer runs from
  the fade start down to 0, clamping at 0.88 for negative timers; bounded
  `[0.88, 1.0]`, positive, non-decreasing as `timer` grows, finite and
  deterministic. Wired in `update_screenshot_toast` as
  `let next_size = FontSize::Px(screenshot_toast_font_size(toast.timer) *
  screenshot_toast_exit_shrink_scale(toast.timer));`, composed with the
  unchanged arm-time font pop (`SCREENSHOT_TOAST_BASE_FONT_PX = 18.0`,
  `SCREENSHOT_TOAST_POP_SCALE_AMP = 0.22` peak 21.96 px,
  `SCREENSHOT_TOAST_POP_S = 0.24`; the pop settles at timer 1.16, well before
  the 0.4 s fade tail starts), so the live font size spans 15.84 px..21.96 px;
  alpha pulse, tint breath, colour composition, slide, exit float and all
  other helpers unchanged. Module docs, `update_screenshot_toast` doc comment
  and const/helper docs updated; tests
  `screenshot_toast_exit_shrink_scale_shrinks_in_fade_and_guards` and
  `screenshot_toast_exit_shrink_scale_composes_with_font_pop` added (existing
  tests unchanged; 867 tests at merge).
- **Render toast fade-tail font recede (#927)**: `render.rs` adds documented
  public constant `RENDER_TOAST_EXIT_SHRINK_FRAC: f32 = 0.12` right after
  `RENDER_TOAST_EXIT_PX` (6.0) and documented pure guarded
  `pub fn render_toast_exit_shrink_scale(timer: f32) -> f32` right after
  `render_toast_exit_px`: non-finite `timer` returns 1.0 (no shrink);
  otherwise `remaining = timer.clamp(0.0, RENDER_TOAST_FADE_S)` (`0.4`) and
  it returns `1.0 - RENDER_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining /
  RENDER_TOAST_FADE_S)`, so the toast keeps full size (1.0) while `timer
  >= 0.4` and recedes linearly to 1.0 - 0.12 = 0.88 as the timer runs from
  the fade start down to 0, clamping at 0.88 for negative timers; bounded
  `[0.88, 1.0]`, positive, non-decreasing as `timer` grows, finite and
  deterministic. Wired in `update_render_toast` as
  `let next_size = FontSize::Px(render_toast_font_size(toast.timer) *
  render_toast_exit_shrink_scale(toast.timer));`, composed with the
  unchanged arm-time font pop (`RENDER_TOAST_BASE_FONT_PX = 18.0`,
  `RENDER_TOAST_POP_SCALE_AMP = 0.22` peak 21.96 px, `RENDER_TOAST_POP_S =
  0.24`; `RENDER_TOAST_S = 1.2`, pop settles at timer 0.96 before the
  0.4 s fade tail starts), so the live font size spans 15.84 px..21.96 px;
  tint breath, colour composition, pulse alpha, slide, exit float and all
  other helpers unchanged. Module docs, `update_render_toast` doc comment
  and const/helper docs updated; tests
  `render_toast_exit_shrink_scale_shrinks_in_fade_and_guards` and
  `render_toast_exit_shrink_scale_composes_with_font_pop` added (existing
  tests unchanged; 869 tests at merge).
- **Voxel chip spawn scale pop (#929)**: `vfx.rs` adds documented public
  constants right after `CASING_SPAWN_POP_AMP`: `CHIP_SPAWN_POP_S: f32 =
  0.05` and `CHIP_SPAWN_POP_AMP: f32 = 0.28`, plus documented pure guarded
  `pub fn chip_spawn_pop(age: f32) -> f32` right after `casing_spawn_pop`:
  non-finite `age` or `age >= CHIP_SPAWN_POP_S` returns 1.0; `age <= 0.0`
  returns `1.0 + CHIP_SPAWN_POP_AMP` (1.28); otherwise
  `1.0 + CHIP_SPAWN_POP_AMP * (1.0 - (age / CHIP_SPAWN_POP_S).clamp(0.0,
  1.0))`, decaying linearly back to 1.0 over 0.05 s in sync with the chip
  fade shrink; bounded `1.0..=1.28`, non-increasing as `age` grows, finite
  and deterministic. Wired in `update_vfx`'s particle loop: the `spawn_pop`
  match adds `ParticleKind::ImpactChip | ParticleKind::DeathChip =>
  chip_spawn_pop(p.age),` alongside the unchanged `Spark =>
  spark_spawn_pop(p.age)`, `Casing => casing_spawn_pop(p.age)` and `_ =>
  1.0`, with `tf.scale = Vec3::splat((s * spawn_pop).max(0.004));` layered
  on the unchanged chip shrink curve `p.size * fade.powf(0.4).max(0.05)`;
  dust, muzzle smoke, hit pops, decals, physics, tumble easing and emission
  unchanged. Module header particle paragraph, `ParticleKind::ImpactChip`
  and `ParticleKind::DeathChip` doc comments, const/helper docs and inline
  comments updated; tests `chip_spawn_pop_pops_and_settles` and
  `chip_spawn_pop_composes_with_fade_shrink` added (existing tests
  unchanged; 871 tests at merge).
- **Main-menu wordmark synchronized scale breath (#931)**: `menu.rs` adds
  documented public constant `WORDMARK_BREATH_SCALE_AMP: f32 = 0.025` right
  after `WORDMARK_BREATH_RAD_PER_S` (1.4) and documented pure
  `pub fn wordmark_breath_scale(t: f32) -> f32` right after `wordmark_color`:
  non-finite `t` returns 1.0 exactly; otherwise `1.0 +
  WORDMARK_BREATH_SCALE_AMP * sin(t * WORDMARK_BREATH_RAD_PER_S)`, i.e.
  `1.0 + 0.025 * sin(t * 1.4)`, oscillating 0.975..=1.025 (~4.5 s cycle,
  `TAU / 1.4`) in sync with the unchanged wordmark tint breath
  (`wordmark_tint` / `wordmark_color`: crest pure white at 1.025, trough
  silver-white at 0.975); bounded `[0.975, 1.025]`, positive, periodic,
  finite and deterministic. In `spawn_menu` the wordmark entity now inserts
  `(WordmarkText, UiTransform::IDENTITY)`; `pulse_wordmark` queries
  `(&mut TextColor, &mut UiTransform), With<WordmarkText>` and writes
  `TextColor` plus `UiTransform.scale =
  Vec2::splat(wordmark_breath_scale(t))` only when changed (translation,
  rotation, shadow and layout untouched); `install` registration, color
  helpers and existing tests unchanged. Module docs updated; tests
  `wordmark_breath_scale_breathes_bounded_and_guards` and
  `wordmark_breath_scale_is_periodic_and_centered` added (873 tests at
  merge).
- **Equip toast fade-tail font recede (#932)**: `hud.rs` adds documented
  public constant `EQUIP_TOAST_EXIT_SHRINK_FRAC: f32 = 0.10` right after
  `EQUIP_TOAST_EXIT_PX` (6.0) and documented pure
  `pub fn equip_toast_exit_shrink_scale(timer: f32) -> f32` right after
  `equip_toast_exit_px`: non-finite `timer` returns 1.0 (no shrink);
  otherwise `remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S)` (`0.5`) and
  it returns `1.0 - 0.10 * (1.0 - remaining / 0.5)`. The toast holds full
  size while `timer >= 0.5`, recedes linearly to 0.90 as the timer runs from
  the fade start (0.5 s) down to 0, and clamps at 0.90 for negative timers;
  bounded `[0.90, 1.0]`, positive, non-decreasing as `timer` grows, finite
  and deterministic. Wired in `update_hud`'s equip toast block as
  `FontSize::Px(equip_toast_font_size_for(hud.equip_toast_timer,
  EQUIP_TOAST_S, &local.weapon.id) * equip_toast_exit_shrink_scale(
  hud.equip_toast_timer))`, composed with the unchanged per-weapon arm-time
  font pop (`EQUIP_TOAST_BASE_FONT_PX` 20.0; peaks rifle 24.0, sniper 25.0,
  shotgun 24.6, lmg 24.4, smg 23.4 px; `EQUIP_TOAST_POP_S` 0.25 settles at
  timer 1.55 before the 0.5 s fade tail starts), so the live size spans
  18.0 px (20 * 0.90 at expiry) .. 25.0 px (sniper peak); alpha pulse, tint
  breath, text, slide, exit float and visibility unchanged. Module docs and
  the equip toast block comment updated; tests
  `equip_toast_exit_shrink_scale_recedes_in_fade_and_guards` and
  `equip_toast_exit_shrink_scale_composes_with_weapon_pop` added (existing
  tests unchanged; 875 tests at merge).
- **Zone banner fade-tail font recede (#934)**: `hud.rs` adds documented
  public constant `ZONE_BANNER_EXIT_SHRINK_FRAC: f32 = 0.10` right after
  `ZONE_BANNER_EXIT_PX` (6.0) and documented pure
  `pub fn zone_banner_exit_shrink_scale(timer: f32) -> f32` right after
  `zone_banner_exit_px`: non-finite `timer` returns 1.0 (no shrink);
  otherwise `remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S)` (`0.6`) and
  it returns `1.0 - 0.10 * (1.0 - remaining / 0.6)`. The banner holds full
  size while `timer >= 0.6`, recedes linearly to 0.90 as the timer runs from
  the fade start (0.6 s) down to 0, and clamps at 0.90 for negative timers;
  bounded `[0.90, 1.0]`, positive, non-decreasing as `timer` grows, finite
  and deterministic. Wired in `update_hud`'s zone banner block as
  `FontSize::Px(zone_banner_font_size(hud.zone_banner_timer, ZONE_BANNER_S)
  * zone_banner_exit_shrink_scale(hud.zone_banner_timer))`, composed with
  the unchanged arm-time font pop (`ZONE_BANNER_BASE_FONT_PX` 26.0,
  `ZONE_BANNER_POP_SCALE_AMP` 0.22 peak 31.72 px, `ZONE_BANNER_POP_S` 0.3;
  `ZONE_BANNER_S` 2.5, pop settles at timer 2.2 before the 0.6 s fade tail
  starts), so the live font size spans 23.4 px (26 * 0.90 at expiry) ..
  31.72 px (peak); alpha pulse, tint breath, text, slide, exit float and
  visibility unchanged. Module docs and zone banner block comment updated;
  tests `zone_banner_exit_shrink_scale_recedes_in_fade_and_guards` and
  `zone_banner_exit_shrink_scale_composes_with_font_pop` added (existing
  tests unchanged; 877 tests at merge).
- **Menu footer hint synchronized bob (#935)**: `menu.rs` adds documented
  public constant `FOOTER_HINT_BOB_PX: f32 = 1.5` right after
  `FOOTER_HINT_BREATH_RAD_PER_S` (1.75) and documented pure
  `pub fn footer_hint_bob_px(t: f32) -> f32` right after
  `footer_hint_color`: non-finite `t` returns 0.0 exactly; otherwise
  `s = 0.5 + 0.5 * sin(t * FOOTER_HINT_BREATH_RAD_PER_S)` (same phase as
  the tint breath: 0 at trough, 1 at crest) and it returns
  `FOOTER_HINT_BOB_PX * s`, rising from 0 px at the tint trough to 1.5 px
  at the tint crest; bounded 0.0..=1.5 px, non-negative, periodic with
  `TAU / 1.75` (~3.59 s), finite and deterministic. In `spawn_menu` the
  footer hint entity now inserts `(FooterHintText, UiTransform::IDENTITY)`;
  `pulse_footer_hint` queries `(&mut TextColor, &mut UiTransform),
  With<FooterHintText>` and writes `TextColor` plus
  `UiTransform.translation = Val2::new(Val::Px(0.0), Val::Px(-bob))`
  (negative Y = upward on screen) only when changed (translation
  x/scale/rotation and tint breath untouched); install registration,
  color helpers and existing tests unchanged. Module docs updated; tests
  `footer_hint_bob_px_rises_bounded_and_guards` and
  `footer_hint_bob_px_is_periodic_and_bounded` added (879 tests at merge).
- **Fight banner fade-tail font recede (#937)**: `hud.rs` adds documented
  public constant `FIGHT_BANNER_EXIT_SHRINK_FRAC: f32 = 0.10` right after
  `FIGHT_BANNER_EXIT_PX` (6.0) and documented pure
  `pub fn fight_banner_exit_shrink_scale(timer: f32) -> f32` right after
  `fight_banner_exit_px`: non-finite `timer` returns 1.0 (no shrink);
  otherwise `remaining = timer.clamp(0.0, FIGHT_BANNER_FADE_S)` (`0.35`) and
  it returns `1.0 - 0.10 * (1.0 - remaining / 0.35)`. The banner holds full
  size while `timer >= 0.35`, recedes linearly to 0.90 as the timer runs from
  the fade start (0.35 s) down to 0, and clamps at 0.90 for negative timers;
  bounded `[0.90, 1.0]`, positive, non-decreasing as `timer` grows, finite
  and deterministic. Wired in `update_hud`'s fight banner block as
  `FontSize::Px(fight_banner_font_size(hud.fight_banner_timer, FIGHT_BANNER_S)
  * fight_banner_exit_shrink_scale(hud.fight_banner_timer))`, composed with
  the unchanged arm-time font pop (`FIGHT_BANNER_BASE_FONT_PX` 84.0,
  `FIGHT_BANNER_POP_SCALE_AMP` 0.25 peak 105 px, `FIGHT_BANNER_POP_S` 0.3;
  `FIGHT_BANNER_S` 0.9, pop settles at timer 0.6 before the 0.35 s fade tail
  starts), so the live font size spans 75.6 px (84 * 0.90 at expiry) .. 105 px
  (peak); alpha pulse, tint breath, text, slide, exit float and visibility
  unchanged. Module docs and fight banner block comment updated; tests
  `fight_banner_exit_shrink_scale_recedes_in_fade_and_guards` and
  `fight_banner_exit_shrink_scale_composes_with_font_pop` added (existing
  tests unchanged; 881 tests at merge).
- **Per-weapon muzzle light flicker tempo (#939)**: `game.rs` adds
  documented public pure `muzzle_light_flicker_rate_scale(weapon_id: &str)
  -> f32` right after `muzzle_light_flicker_warm_color`: sniper 0.8,
  shotgun 0.85, lmg 0.9, smg 1.3, rifle and unknown/empty ids 1.0 (the
  codebase's per-weapon tempo series), always finite positive bounded
  `[0.75, 1.35]`. Documented public pure
  `muzzle_light_flicker_for(weapon_id: &str, t: f32) -> f32` right after
  it: non-finite `t` returns 1.0; otherwise the same formula as
  `muzzle_light_flicker(t)` evaluated at `t * 110 * scale`
  (`MUZZLE_LIGHT_FLICKER_MIN` 0.82 + 0.18 * (0.5 + 0.5 * sin(t * 110 *
  scale)), rates sniper 88, shotgun 93.5, lmg 99, smg 143 rad/s); bounded
  `[0.82, 1.0]`, positive, periodic with per-weapon period `TAU / (110 *
  scale)`, finite and deterministic; rifle/unknown/empty ids delegate to
  `muzzle_light_flicker(t)` and reproduce it exactly. Documented public pure
  `muzzle_light_flicker_warm_color_for(weapon_id: &str, t: f32) -> Color`
  right after that: non-finite `t` returns exact `muzzle_light_color(
  weapon_id)`; otherwise the same warm effect as
  `muzzle_light_flicker_warm_color` (each sRGB channel pulled toward
  `MUZZLE_LIGHT_FLICKER_WARM_RGB = [1.0, 0.93, 0.78]` by
  `MUZZLE_LIGHT_FLICKER_WARM_PULL` 0.22 * normalized flicker factor 0..1,
  alpha 1.0) except the factor comes from `muzzle_light_flicker_for` so warm
  tint shimmer stays in sync with that weapon's intensity flicker tempo;
  rifle/unknown/empty ids delegate to `muzzle_light_flicker_warm_color`
  exactly, channels bounded between base and warm target. Wired in
  `update_viewmodel`'s live muzzle-light block as `pl.intensity =
  muzzle_light_intensity(&local.weapon.id, local.muzzle_timer) *
  muzzle_light_flicker_for(&local.weapon.id, time.elapsed_secs());` and
  `let want = muzzle_light_flicker_warm_color_for(&local.weapon.id,
  time.elapsed_secs()); if pl.color != want { pl.color = want; }`; the
  static `muzzle_light_flicker` and `muzzle_light_flicker_warm_color`
  helpers stay unchanged. Module header muzzle-light paragraph updated;
  tests `muzzle_light_flicker_rate_scale_per_weapon_and_bounds` and
  `muzzle_light_flicker_for_scales_tempo_and_warm_color_guards` added
  (existing tests unchanged; 883 tests at merge).
- **Dust puff spawn scale pop (#941)**: `vfx.rs` adds documented public
  constants right after `CHIP_SPAWN_POP_AMP`: `DUST_SPAWN_POP_S: f32 =
  0.06` and `DUST_SPAWN_POP_AMP: f32 = 0.25`, plus documented pure guarded
  `pub fn dust_spawn_pop(age: f32) -> f32` right after `chip_spawn_pop`:
  non-finite `age` or `age >= DUST_SPAWN_POP_S` returns 1.0; `age <= 0.0`
  returns `1.0 + DUST_SPAWN_POP_AMP` (1.25); otherwise
  `1.0 + DUST_SPAWN_POP_AMP * (1.0 - (age / DUST_SPAWN_POP_S).clamp(0.0,
  1.0))`, decaying linearly back to rest over 0.06 s in sync with the dust
  fade shrink; bounded `1.0..=1.25`, non-increasing as `age` grows, finite
  and deterministic. Wired in `update_vfx`'s particle loop: the `spawn_pop`
  match adds `ParticleKind::Dust => dust_spawn_pop(p.age),` alongside the
  unchanged `Spark => spark_spawn_pop(p.age)`, `Casing =>
  casing_spawn_pop(p.age)`, `ImpactChip | DeathChip => chip_spawn_pop(p.age)`
  and `_ => 1.0`, with `tf.scale = Vec3::splat((s * spawn_pop).max(0.004));`
  layered on the unchanged dust swell-then-shrink curve `p.size * (1.0 +
  (grow - 1.0) * (t * 2.0).min(1.0)) * fade.sqrt().max(0.05)` (grow 2.0),
  so a fresh puff starts 1.25x its spawn size then swells and shrinks as
  before; muzzle smoke, hit pops, decals, physics, tumble easing and
  emission unchanged. Module header dust paragraph, `ParticleKind::Dust`
  doc comment, const/helper docs and inline comments updated; tests
  `dust_spawn_pop_pops_and_settles` and
  `dust_spawn_pop_composes_with_swell_shrink` added (existing tests
  unchanged; 885 tests at merge).
- **Kill-feed row font recede (#943)**: `hud.rs` adds documented public
  `FEED_EXIT_SHRINK_FRAC: f32 = 0.08` right after `FEED_EXIT_PX`, plus
  documented pure guarded `pub fn feed_exit_shrink_scale(age: f32) -> f32`
  right after `feed_exit_px`: non-finite `age` returns 1.0 (no shrink);
  otherwise `fade_start = FEED_TTL_S - FEED_FADE_S` (5.0 s),
  `f = ((age - fade_start) / FEED_FADE_S).clamp(0.0, 1.0)` and it returns
  `1.0 - FEED_EXIT_SHRINK_FRAC * f`, i.e. full size through the first
  5.0 s, receding linearly to 0.92 at age 6.0 (`FEED_TTL_S`) and clamping
  at 0.92 for older ages; bounded `0.92..=1.0`, positive, non-increasing
  with age, finite and deterministic. Wired in `update_hud`'s kill-feed
  loop as `let next = FontSize::Px(feed_font_size(*age) *
  feed_exit_shrink_scale(*age));`, composed with the unchanged arrival
  font pop (`FEED_BASE_FONT_PX = 14.0`, `FEED_POP_SCALE_AMP = 0.2` peak
  16.8 px, `FEED_POP_S = 0.2`; the pop settles at age 0.2 long before the
  fade tail starts at 5.0) so the live row size spans 12.88 px (age 6.0,
  14 * 0.92) to 16.8 px (arrival peak); fade alpha/fade-in, colours
  (`feed_row_color`), text, slide-in and extra 8 px left exit slide
  (`feed_exit_px`, `-(slide + exit)`) unchanged. Module docs kill-feed
  bullet and loop comment updated; tests
  `feed_exit_shrink_scale_recedes_and_guards` and
  `feed_exit_shrink_scale_composes_with_font_pop_and_exit` added (existing
  tests unchanged; 887 tests at merge).
- **Muzzle-smoke spawn scale pop (#945)**: `vfx.rs` adds documented public
  constants right after `DUST_SPAWN_POP_AMP`: `MUZZLE_SMOKE_SPAWN_POP_S:
  f32 = 0.05` and `MUZZLE_SMOKE_SPAWN_POP_AMP: f32 = 0.20`, plus documented
  pure guarded `pub fn muzzle_smoke_spawn_pop(age: f32) -> f32` right after
  `dust_spawn_pop`: non-finite `age` or `age >= MUZZLE_SMOKE_SPAWN_POP_S`
  returns 1.0; `age <= 0.0` returns `1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP`
  (1.20); otherwise `1.0 + MUZZLE_SMOKE_SPAWN_POP_AMP * (1.0 - (age /
  MUZZLE_SMOKE_SPAWN_POP_S).clamp(0.0, 1.0))`, decaying linearly back to
  rest over 0.05 s in sync with the smoke fade shrink; bounded
  `1.0..=1.20`, non-increasing as `age` grows, finite and deterministic.
  Wired in `update_vfx`'s particle loop: the `spawn_pop` match now
  explicitly covers all six `ParticleKind` variants (`Spark =>
  spark_spawn_pop(p.age)`, `Casing => casing_spawn_pop(p.age)`,
  `ImpactChip | DeathChip => chip_spawn_pop(p.age)`, `Dust =>
  dust_spawn_pop(p.age)`, `MuzzleSmoke => muzzle_smoke_spawn_pop(p.age)`),
  removing the previously unreachable `_ => 1.0` wildcard arm (behavior
  identical), with `tf.scale = Vec3::splat((s * spawn_pop).max(0.004));`
  layered on the unchanged smoke swell-then-shrink curve `p.size * (1.0 +
  (grow - 1.0) * (t * 2.0).min(1.0)) * fade.sqrt().max(0.05)` (grow 2.2),
  so a fresh wisp starts 1.20x its spawn size then swells and shrinks as
  before; sparks/casings/chips/dust keep their own pops, and hit pops,
  decals, physics, tumble easing and emission are unchanged. Module header
  muzzle-smoke spawn-pop paragraph, `ParticleKind::MuzzleSmoke` doc comment
  and inline comments updated; tests `muzzle_smoke_spawn_pop_pops_and_settles`
  and `muzzle_smoke_spawn_pop_composes_with_swell_shrink` added (existing
  tests unchanged; 889 tests at merge).
- **Menu button hover nudge (#947)**: `menu.rs` adds documented public
  `MENU_BTN_HOVER_NUDGE_PX: f32 = 4.0` right after
  `MENU_BTN_PULSE_RAD_PER_S`, plus documented pure
  `pub fn menu_button_nudge_px(active: bool, selected: bool, hovered: bool,
  pressed: bool) -> f32` right after `menu_button_animated_scale`: returns
  `MENU_BTN_HOVER_NUDGE_PX` (4 px right of the resting spot) only for
  `active && (selected || hovered) && !pressed` (the same active set as the
  scale/fill/label pulse), and exactly 0.0 for pressed, resting and
  inactive combinations; always finite, bounded `0.0..=4.0`, deterministic.
  Wired in `style_menu_buttons` right after the scale write as `let nudge =
  menu_button_nudge_px(active, selected, hovered.0, pressed); let
  nudge_target = Val2::new(Val::Px(nudge), Val::Px(0.0)); if xf.translation
  != nudge_target { xf.translation = nudge_target; }`, so active
  hovered/selected unpressed buttons sit 4 px right of their resting spot
  while pressed, resting and inactive buttons stay at 0 and the translation
  is only written when changed; fill colour pulse (`menu_button_color_at`),
  scale pulse (`menu_button_animated_scale`), hover sound edge, label
  styling and other menu systems unchanged. Module docs and
  `style_menu_buttons` docs updated; tests
  `menu_button_nudge_px_nudges_only_active_hover_or_selected` and
  `menu_button_nudge_px_matches_animated_scale_active_set` added (existing
  tests unchanged; 891 tests at merge).
- **Low cloud layer alpha breath (#949)**: `sky.rs` adds documented public
  `LOW_CLOUD_BREATH_MIN_ALPHA: f32 = 0.90` right after
  `LOW_CLOUD_TINT_RAD_PER_S` (0.45), plus documented pure guarded
  `pub fn low_cloud_alpha(t: f32) -> f32` right after `low_cloud_tint`:
  non-finite `t` returns 1.0; otherwise `s = 0.5 + 0.5 * sin(t *
  LOW_CLOUD_TINT_RAD_PER_S)` (same phase as `low_cloud_tint`, 0 at the
  trough and 1 at the crest) and returns
  `LOW_CLOUD_BREATH_MIN_ALPHA + (1.0 - LOW_CLOUD_BREATH_MIN_ALPHA) * s`,
  so alpha is 0.90 at the neutral/cool tint trough and rises to 1.0 at the
  warm tint crest; always finite and positive, bounded 0.90..=1.0,
  periodic with `TAU / 0.45` (~13.96 s), deterministic. Wired in
  `breathe_low_clouds` as `let alpha = low_cloud_alpha(t); let want =
  Color::srgba(tint[0], tint[1], tint[2], alpha);` replacing the fixed
  alpha 1.0, still written only when changed (non-finite time keeps the
  neutral tint at alpha 1.0); drift, float, gust, mesh data, dome, sun and
  high cloud layer unchanged. Module docs, `breathe_low_clouds` docs and
  stale "fully opaque / alpha 1.0" wording corrected; tests
  `low_cloud_alpha_breathes_bounded_and_guards` and
  `low_cloud_alpha_periodic_and_never_vanishes` added (existing tests
  unchanged; 893 tests at merge).
- **Zone wall height breath (#950)**: `zone_fx.rs` adds documented public
  `ZONE_WALL_HEIGHT_BREATH_AMP: f32 = 0.012` and
  `ZONE_WALL_HEIGHT_BREATH_RAD_PER_S: f32 = 1.7` right after
  `ZONE_WALL_INSIDE_RAD_PER_S`, plus documented pure guarded
  `pub fn zone_wall_height_breath(t: f32) -> f32` right after
  `zone_wall_visible`: non-finite `t` returns 1.0; otherwise `1.0 +
  ZONE_WALL_HEIGHT_BREATH_AMP * sin(t *
  ZONE_WALL_HEIGHT_BREATH_RAD_PER_S)`, oscillating 0.988..=1.012
  (+/-0.48 m over the 40 m wall) at 1.7 rad/s (~3.7 s cycle, `TAU / 1.7`);
  always finite and positive, periodic, deterministic. Wired in
  `update_zone_wall` via the loop-invariant `let height_breath = if
  scale.is_some() { zone_wall_height_breath(time.elapsed_secs()) } else {
  1.0 };` and `transform.scale = Vec3::new(scale.x, scale.y *
  height_breath, scale.z);` so `scale.x`/`scale.z` stay bit-exact to the
  server zone radius (horizontal boundary unchanged) and only vertical
  height breathes; translation, visibility, colour/flash/blend/alpha
  writes, close/breach flash timers and hidden branch unchanged. Module
  docs gained a height-breath paragraph and const/helper docs added; tests
  `zone_wall_height_breath_breathes_bounded_and_guards` and
  `zone_wall_height_breath_scales_only_height_and_keeps_radius` added
  (existing tests unchanged; 895 tests at merge).
- **Scorch decal fade-out ease (#952)**: `vfx.rs` adds documented public
  pure guarded `decal_fade_scale_scaled_eased(age: f32, life_scale: f32)
  -> f32` right after `decal_fade_scale_scaled`: same hold window
  `DECAL_HOLD_S * b` (10 * b s) and fade window `DECAL_FADE_S * b`
  (2 * b s) with `b = sanitize_impact_scale(life_scale)` (non-finite ->
  1.0, finite clamp 0.5..1.5); non-finite `age` returns 0.0, `age <= hold`
  returns 1.0, `age >= hold + fade` returns 0.0; otherwise `t = ((age -
  hold) / fade).clamp(0.0, 1.0)` and it returns `1.0 - t * t` - an
  ease-in melt so scorch marks linger near full size right after the hold
  (`t = 0.5` -> 0.75, `t = 0.75` -> 0.4375) then melt away faster toward
  the end, staying at or above the legacy linear curve throughout the
  fade with the same endpoints (1.0 at hold, 0.0 at end of fade); always
  finite, bounded `0.0..=1.0`, non-increasing with age, deterministic.
  Legacy `decal_fade_scale_scaled` and `decal_fade_scale` keep their
  bodies unchanged (now annotated `#[allow(dead_code)]` as legacy curves
  kept for compatibility/tests; runtime uses the eased helper). Wired in
  `update_vfx`'s decal loop as `let s =
  decal_fade_scale_scaled_eased(d.age, d.life_scale);`, hiding when `s <=
  0.0` and driving `tf.scale = Vec3::splat(d.base_scale * s *
  decal_spawn_pop(d.age));`, while spawn pop, spawn twist rotation,
  placement and hiding are unchanged. Module docs (decal paragraph),
  `VfxEvent::ImpactDecal` / `Decal` / `place_decal` / constant and helper
  docs and the loop comment updated to describe the hold then eased melt
  via the eased helper while noting legacy linear helpers stay unchanged;
  tests `decal_fade_scale_scaled_eased_holds_then_melts_and_guards` and
  `decal_fade_scale_scaled_eased_stays_above_linear_and_melts_faster`
  added (existing tests unchanged; 897 tests at merge).
- **Death-screen text scale breath (#954)**: `hud.rs` adds documented public
  `DEATH_TEXT_BREATH_SCALE_AMP: f32 = 0.02` right after
  `DEATH_TEXT_BREATH_RAD_PER_S` (3.2), plus documented pure guarded
  `pub fn death_text_breath_scale(t: f32) -> f32` right after
  `death_text_color_at`: non-finite `t` returns 1.0 exactly; otherwise
  `1.0 + DEATH_TEXT_BREATH_SCALE_AMP * sin(t *
  DEATH_TEXT_BREATH_RAD_PER_S)` (`1.0 + 0.02 * sin(t * 3.2)`), oscillating
  0.98..=1.02 at the same 3.2 rad/s phase as the tint/alpha breath (crest
  1.02 with warm bright tint and full fade alpha; trough 0.98 with base
  death red at 84% fade alpha); always finite and positive, bounded
  `0.98..=1.02`, periodic with `TAU / 3.2` (~1.96 s), deterministic. Wired
  in `update_hud`'s death text branch inside `if let Some(mut tr) = tr`
  alongside the unchanged settle slide translation as `let scale =
  Vec2::splat(death_text_breath_scale(t)); if tr.scale != scale { tr.scale =
  scale; }` (written only when changed); colour pulse
  (`death_text_color_at`), font pop (`death_font_size`), settle slide
  (`death_slide_px`), text, visibility and alive reset unchanged. Module
  docs death-screen bullet, loop comment and constant/helper docs updated;
  tests `death_text_breath_scale_breathes_bounded_and_guards` and
  `death_text_breath_scale_is_periodic_and_centered` added (existing tests
  unchanged; 899 tests at merge).
- **Shield flash colour pulse (#956)**: `hud.rs` adds documented public
  `SHIELD_FLASH_PULSE_COLOR: Color = Color::srgb(0.78, 0.94, 1.0)` and
  `SHIELD_FLASH_PULSE_RAD_PER_S: f32 = 10.0` right after
  `SHIELD_FLASH_COLOR` (0.55, 0.85, 1.0), plus documented pure guarded
  `pub fn shield_flash_tint_at(t: f32) -> Color` right after
  `shield_fill_color`: non-finite `t` returns `SHIELD_FLASH_COLOR`
  exactly (s = 0 fallback); otherwise
  `s = 0.5 + 0.5 * sin(t * SHIELD_FLASH_PULSE_RAD_PER_S)` (10 rad/s,
  ~0.63 s cycle) and each sRGB channel is lerped
  `base + (crest - base) * s` from `SHIELD_FLASH_COLOR` (trough) toward
  `SHIELD_FLASH_PULSE_COLOR` (icy crest); always opaque, finite, each
  channel bounded between base and crest, periodic `TAU / 10`, and
  deterministic. Documented pure guarded
  `pub fn shield_fill_color_at(shield_frac: f32, shield_flash: f32, t:
  f32) -> Color` normalizes `shield_flash` like `shield_fill_color`
  (non-finite -> 0.0, clamp 0..=1); while it exceeds
  `SHIELD_FLASH_TINT_MIN` (0.05) it returns `shield_flash_tint_at(t)`
  (the pulsing flash colour), otherwise it delegates to the unchanged
  `shield_fill_color(shield_frac, flash, t)` so the low-shield breathing
  pulse and normal colour are preserved exactly. Wired in `update_hud` as
  `let shield_color = shield_fill_color_at(sh_frac, hud.shield_flash, t);`
  replacing the direct `shield_fill_color` call; the legacy
  `shield_fill_color` body and health/vignette/flash decay/low-shield
  pulse helpers are unchanged. Module docs (health/shield bar paragraph),
  shield flash constant docs and helper docs updated; tests
  `shield_flash_tint_at_pulses_bounded_and_guards` and
  `shield_fill_color_at_pulses_flash_only_and_composes` added (existing
  tests unchanged; 901 tests at merge).
- **Health flash colour pulse (#958)**: `hud.rs` adds documented public
  `HEALTH_FLASH_PULSE_COLOR: Color = Color::srgb(1.0, 0.55, 0.42)` and
  `HEALTH_FLASH_PULSE_RAD_PER_S: f32 = 10.0` right after
  `HEALTH_FLASH_COLOR` (0.92, 0.28, 0.20), plus documented pure guarded
  `pub fn health_flash_tint_at(t: f32) -> Color` right after
  `health_line_color`: non-finite `t` returns `HEALTH_FLASH_COLOR`
  exactly (s = 0 fallback); otherwise
  `s = 0.5 + 0.5 * sin(t * HEALTH_FLASH_PULSE_RAD_PER_S)` (10 rad/s,
  ~0.63 s cycle) and each sRGB channel is lerped
  `base + (crest - base) * s` from `HEALTH_FLASH_COLOR` (trough) toward
  `HEALTH_FLASH_PULSE_COLOR` (warm crest); always opaque, finite, each
  channel bounded between base and crest, periodic `TAU / 10`, and
  deterministic. Documented pure guarded
  `pub fn health_fill_color_at(hp_frac: f32, hp_flash: f32, t: f32) ->
  Color` normalizes `hp_flash` like `health_fill_color` (non-finite ->
  0.0, clamp 0..=1); while it exceeds `HEALTH_FLASH_TINT_MIN` (0.05) it
  returns `health_flash_tint_at(t)` (the pulsing flash colour), otherwise
  it delegates to the unchanged `health_fill_color(hp_frac, flash, t)` so
  the empty/low-HP pulse and normal green are preserved exactly.
  Documented pure guarded `pub fn health_line_color_at(hp_frac: f32,
  hp_flash: f32, t: f32) -> Color` uses the same threshold to return
  `health_flash_tint_at(t)`, otherwise delegating to the unchanged
  `health_line_color(hp_frac, flash, t)` so dead/low-HP/white readout
  colours are preserved exactly and the bottom-left health readout pulses
  in sync with the bar fill. Wired in `update_hud` as
  `let hp_color = health_fill_color_at(hp_frac, hud.flash, t);` for the
  health bar fill and `c.0 = health_line_color_at(hp_frac, hud.flash, t);`
  for the readout; the legacy `health_fill_color` / `health_line_color`
  bodies, shield pulse helpers, vignette, flash decay and low-HP pulses
  are unchanged. Module docs (health/shield paragraph), health flash
  constant docs and helper docs updated; tests
  `health_flash_tint_at_pulses_bounded_and_guards`,
  `health_fill_color_at_pulses_flash_only_and_composes` and
  `health_line_color_at_matches_health_fill_flash_pulse` added (existing
  tests unchanged; 904 tests at merge).
- **Zone wall flash smoothstep ease (#960)**: `zone_fx.rs` adds documented
  public pure guarded `wall_close_flash_eased(timer: f32) -> f32` and
  `wall_breach_flash_eased(timer: f32) -> f32` right after the legacy
  linear `wall_close_flash` / `wall_breach_flash` helpers: `0.0` for
  non-finite or non-positive `timer`; otherwise
  `t = (timer / S).clamp(0.0, 1.0)` mapped through the smoothstep
  `t * t * (3.0 - 2.0 * t)` and scaled by AMP (`S = ZONE_WALL_CLOSE_FLASH_S`
  0.6, `AMP = ZONE_WALL_CLOSE_FLASH_AMP` 0.45 for closing;
  `S = ZONE_WALL_BREACH_FLASH_S` 0.45, `AMP = ZONE_WALL_BREACH_FLASH_AMP`
  0.35 for breach). Full peak at `timer >= S`, zero slope at both ends so
  the flash holds near its peak briefly then eases smoothly to 0
  (t=0.25 -> 0.15625*AMP below linear, t=0.5 -> 0.5*AMP, t=0.75 ->
  0.84375*AMP above linear); bounded `0.0..=AMP`, non-decreasing with
  `timer`, finite, deterministic. Wired in `update_zone_wall` as
  `let flash = wall_flash_combined(wall_close_flash_eased(*close_timer),
  wall_breach_flash_eased(*breach_timer));` using the unchanged
  `wall_flash_combined`; timer top-up/decay, danger blend, alpha, height
  breath, visibility and colour/flash breath helpers are unchanged. The
  legacy linear `wall_close_flash` / `wall_breach_flash` bodies are
  unchanged and now carry `#[allow(dead_code)]` as compatibility/test
  endpoints. Module docs (closing/breach flash paragraphs), system doc
  comment, constant and helper docs updated; tests
  `wall_close_flash_eased_holds_peak_and_eases_to_zero` and
  `wall_breach_flash_eased_holds_peak_and_eases_to_zero` added (existing
  tests unchanged; 906 tests at merge).
- **Compass outside-zone warning colour pulse (#962)**: `hud.rs` adds
  documented public `COMPASS_WARN_PULSE_COLOR: Color =
  Color::srgb(1.0, 0.55, 0.38)` and `COMPASS_WARN_PULSE_RAD_PER_S: f32 =
  6.0` right after `COMPASS_COLOR`, plus documented pure
  `pub fn compass_warn_pulse_color(t: f32) -> Color` right after
  `compass_color`: non-finite `t` returns `status_color(true)` exactly
  (trough, s = 0); otherwise `s = 0.5 + 0.5 * sin(t *
  COMPASS_WARN_PULSE_RAD_PER_S)` (~1.05 s cycle at 6 rad/s) and each sRGB
  channel is lerped `base + (crest - base) * s` from `status_color(true)`
  (red-orange 1.0, 0.35, 0.25) toward `COMPASS_WARN_PULSE_COLOR` (warm
  crest 1.0, 0.55, 0.38); always opaque, finite, channels bounded between
  base and crest, periodic `TAU / 6`, deterministic. Documented pure
  `pub fn compass_color_at(outside: bool, live: bool, t: f32) -> Color`
  right after it returns `compass_warn_pulse_color(t)` while
  `outside && live` and otherwise delegates to the unchanged
  `compass_color(outside, live)` so resting/inside strips stay exactly
  `COMPASS_COLOR` (white). Wired in `update_hud`'s compass row as
  `c.0 = compass_color_at(outside_zone, local.lobby_state == 2, t);`
  replacing the direct `compass_color` call; cached strip text
  (`compass_line_with_zone`), `compass_color`, `status_color` and the
  status-line/timer-warning helpers are unchanged. Module docs compass
  bullet plus constant/helper docs updated; tests
  `compass_warn_pulse_color_pulses_bounded_and_guards` and
  `compass_color_at_pulses_warning_only_outside_live` added (existing
  tests unchanged; 908 tests at merge).
- **Quadratic ease-out decal spawn pop settle (#964)**: `vfx.rs` adds
  documented public pure `pub fn decal_spawn_pop_eased(age: f32) -> f32` right
  after the legacy `decal_spawn_pop` (`DECAL_SPAWN_POP_S = 0.08` s and
  `DECAL_SPAWN_POP_AMP = 0.25` unchanged): `1.0` for non-finite `age` or
  `age >= DECAL_SPAWN_POP_S`; `1.0 + DECAL_SPAWN_POP_AMP` (1.25) at `age <=
  0.0`; otherwise `t = (age / DECAL_SPAWN_POP_S).clamp(0.0, 1.0)`, `rest =
  1.0 - t` and returns `1.0 + DECAL_SPAWN_POP_AMP * rest * rest`, a quadratic
  ease-out settle from 1.25x at placement to 1.0x over 0.08 s with zero slope
  at the window end (quarter values t=0.25 -> 1.140625, t=0.5 -> 1.0625,
  t=0.75 -> 1.015625; faster initial settle than the legacy linear curve,
  equal at the endpoints and between 1.0 and the linear curve inside);
  bounded `1.0..=1.25`, non-increasing with `age`, finite and deterministic.
  Legacy linear `decal_spawn_pop` keeps its body/signature unchanged and now
  carries `#[allow(dead_code)]` as the compatibility/test curve. Wired in
  `update_vfx`'s decal loop as `tf.scale = Vec3::splat(d.base_scale * s *
  decal_spawn_pop_eased(d.age))` with the unchanged
  `s = decal_fade_scale_scaled_eased(d.age, d.life_scale)`; fade ease,
  expiry/hide branch, spawn twist, placement, pooling and emitters are
  unchanged. Module docs, constant docs, `Decal`/`place_decal` docs and the
  decal loop comment updated; tests
  `decal_spawn_pop_eased_pops_and_settles_quadratically` and
  `decal_spawn_pop_eased_composes_with_fade_and_base_scale` added (legacy
  decal/vfx tests unchanged; 910 tests at merge).
- **Outside-zone status-line warning pulse synced with compass (#965)**:
  `hud.rs` adds documented public pure `pub fn status_color_live_at(outside:
  bool, live: bool, zone_remain: f32, t: f32) -> Color` right after the
  unchanged `status_color_at`: while `outside && live` it returns
  `compass_warn_pulse_color(t)`, so the status line below the compass
  breathes between the red-orange trough `status_color(true)` (1.0, 0.35,
  0.25) and the warm crest `COMPASS_WARN_PULSE_COLOR` (1.0, 0.55, 0.38) at
  `COMPASS_WARN_PULSE_RAD_PER_S = 6.0` rad/s (~1.05 s cycle; non-finite `t`
  -> exact base red-orange, always opaque, channels bounded, periodic
  `TAU / 6`, deterministic) in lockstep with the compass strip warning;
  every other combination delegates to the unchanged `status_color_at`,
  preserving the low-zone-timer warning pulse, pale-blue inside colour and
  flat non-live outside red exactly. Wired in `update_hud` as `c.0 =
  status_color_live_at(outside_zone, local.lobby_state == 2, zone_remain,
  t);` replacing the direct `status_color_at` call; module docs, status-line
  docs and the inline comment updated, and `status_color`, `status_color_at`,
  `compass_color`, `compass_color_at`, `compass_warn_pulse_color` and other
  HUD systems are unchanged. Tests
  `status_color_live_at_pulses_outside_live_only` and
  `status_color_live_at_matches_compass_pulse_phase` added (existing hud
  tests unchanged; 912 tests at merge).
- **Cloud layer depth sway (#967)**: `sky.rs` adds documented public
  `LOW_CLOUD_SWAY_AMP_M: f32 = 0.35`,
  `LOW_CLOUD_SWAY_RAD_PER_S: f32 = 0.17` (~37.0 s cycle),
  `HIGH_CLOUD_SWAY_AMP_M: f32 = 0.55` and
  `HIGH_CLOUD_SWAY_RAD_PER_S: f32 = 0.21` (~29.9 s cycle) right after
  `HIGH_CLOUD_FLOAT_RAD_PER_S`, plus documented pure guarded
  `pub fn cloud_sway_z(t: f32, amp: f32, rate: f32) -> f32` right after
  `cloud_float_y`: non-finite `t`, `amp` or `rate` returns 0.0; otherwise
  `amp * (t * rate).cos()` (starts at +amp at `t = 0`, trough -amp at
  `PI / |rate|`, zero at the quarter-cycle points, bounded
  `[-|amp|, |amp|]`, periodic `TAU / |rate|`, constant amp when rate is 0,
  deterministic). Because cosine is quarter-cycle out of phase with the
  sine `cloud_float_y`, y float and z sway trace a soft ellipse. Wired in
  `drift_clouds`, which derives `centre_z` from the active grid dims z
  (`g.0.dims.z * VOXEL_SIZE * 0.5`, fallback `ARENA_CENTER.z`) like
  `centre_x`, computes `low_sway`/`high_sway` via `cloud_sway_z` and writes
  `translation.z = centre_z + low_sway` / `centre_z + high_sway` alongside
  the existing x drift/gust and y float (`2.0 + float`) writes; spawn
  transforms, breaths/tints and wrap are unchanged. Module docs and
  `drift_clouds` docs updated; tests
  `cloud_sway_z_bounded_periodic_and_guards` and
  `cloud_sway_z_layers_out_of_step_from_each_other_and_float` added
  (existing sky tests unchanged; 914 tests at merge).
- **Quadratic ease-out grapple appear/attach pop and glow settle (#969)**:
  `grapple_aim.rs` adds documented public pure
  `pub fn grapple_aim_appear_pop_eased(age: f32) -> f32`,
  `pub fn grapple_aim_appear_glow_eased(age: f32) -> f32`,
  `pub fn grapple_anchor_attach_pop_eased(age: f32) -> f32` and
  `pub fn grapple_anchor_attach_glow_eased(age: f32) -> f32` right after
  their legacy counterparts, each keeping the same guards, peak and window:
  `1.0` for non-finite `age` or `age >= S`; `1.0 + AMP` at `age <= 0.0`;
  otherwise `t = (age / S).clamp(0.0, 1.0)`, `rest = 1.0 - t` and returns
  `1.0 + AMP * rest * rest`, a quadratic ease-out settle with zero slope at
  the window end that settles faster initially than the legacy linear helper
  with equal endpoints and stays strictly between 1.0 and the linear curve
  inside, bounded `1.0..=1.0 + AMP`, non-increasing with `age`, finite and
  deterministic. Windows/amps: aim appear `GRAPPLE_AIM_APPEAR_POP_S = 0.16`
  s with pop amp 0.30 (peak 1.30) and glow amp 0.35 (peak 1.35); anchor
  attach `GRAPPLE_ANCHOR_ATTACH_POP_S = 0.22` s with both pop and glow amp
  0.35 (peak 1.35). Quarter samples: aim pop t=0.25 -> 1.16875, t=0.5 ->
  1.075, t=0.75 -> 1.01875; aim glow t=0.25 -> 1.196875, t=0.5 -> 1.0875,
  t=0.75 -> 1.021875; anchor pop and anchor glow both 1.196875 / 1.0875 /
  1.021875; pop and glow settle in lockstep via the shared `rest * rest`
  shape scaled by their own AMP. Runtime wiring: `update_grapple_aim` uses
  `grapple_aim_appear_pop_eased(*appear_age)` and
  `grapple_aim_appear_glow_eased(*appear_age)`; `update_grapple_anchor`
  uses `grapple_anchor_attach_pop_eased(*attach_age)` and
  `grapple_anchor_attach_glow_eased(*attach_age)`. Spin boosts, wobble,
  marker scales, glow colours, appear/attach age tracking, placement and
  visibility are unchanged. Legacy linear `grapple_aim_appear_pop`,
  `grapple_aim_appear_glow`, `grapple_anchor_attach_pop` and
  `grapple_anchor_attach_glow` keep their bodies/signatures unchanged and
  are marked `#[allow(dead_code)]` as compatibility/test curves. Module docs
  and both system docs updated; tests
  `grapple_eased_pop_glow_helpers_settle_quadratically` and
  `grapple_eased_pop_glow_match_legacy_and_settle_faster_inside` added
  (existing grapple tests unchanged; 916 tests at merge).
- **Per-mote staggered ambient sway tempo (#971)**: `ambient_fx.rs` adds
  documented public `MOTE_SWAY_RATE_SCALE_MIN: f32 = 0.75` and
  `MOTE_SWAY_RATE_SCALE_MAX: f32 = 1.3` right after
  `MOTE_DRIFT_SCALE_MAX`, plus documented pure guarded
  `pub fn mote_sway_rate_scale(index: usize) -> f32` mapping SplitMix64
  `hash_unit(index, 0x53_57_41_59)` linearly into
  `[MOTE_SWAY_RATE_SCALE_MIN, MOTE_SWAY_RATE_SCALE_MAX]` (0.75..=1.3, the
  slowest motes at 0.375 rad/s and quickest at 0.65 rad/s of the base
  `MOTE_SWAY_RATE_RAD_PER_S = 0.5`), always finite, bounded, deterministic
  and distinct per mote. Documented pure `pub fn mote_sway_tempo(index:
  usize, t: f32) -> Vec3` right after `mote_sway`: non-finite `t` returns
  `Vec3::ZERO`; otherwise `rate = t * MOTE_SWAY_RATE_RAD_PER_S *
  mote_sway_rate_scale(index)` feeds the same Lissajous shape and phases as
  `mote_sway` (salts 0x55_00/0x56_00/0x57_00, axis factors 0.8 Y and 1.1 Z),
  returning `Vec3::new((rate + px).sin(), (rate * 0.8 + py).sin() *
  MOTE_SWAY_Y_SCALE, (rate * 1.1 + pz).cos()) * MOTE_SWAY_AMP_M`,
  equivalently `mote_sway(index, t * mote_sway_rate_scale(index))`; bounded
  `|x|, |z| <= MOTE_SWAY_AMP_M` and `|y| <= MOTE_SWAY_AMP_M *
  MOTE_SWAY_Y_SCALE`, finite, deterministic and pure. The X harmonic repeats
  at `TAU / (MOTE_SWAY_RATE_RAD_PER_S * scale)`; because the Y and Z
  harmonics run at 0.8x and 1.1x that rate (4/5 and 11/10), the full vector
  repeats every ten X periods. A new private shared `mote_position_with_sway`
  helper holds the common sanitisation (non-finite `camera` ->
  `Vec3::ZERO`, non-finite `t` -> 0), `mote_offset` + drift scaled by
  `drift_scale` + `sway` + shared `mote_gust(t)` sum, per-axis `wrap_axis`
  into the camera-centred box and `mote_alpha(dist)` fade; it is used by
  unchanged `mote_position_with_drift` (passing `mote_sway`) and new
  documented public pure live `pub fn mote_position_tempo(index: usize,
  camera: Vec3, t: f32) -> (Vec3, f32)` right after `mote_position_at`
  (passing `mote_drift_scale(index)` and `mote_sway_tempo(index, t)`).
  `update_motes` now calls `let (pos, a) = mote_position_tempo(index,
  camera, t);` instead of `mote_position_at`. Legacy `mote_position` and
  `mote_position_at` (body unchanged, now `#[allow(dead_code)]`) and
  `mote_sway` (body unchanged) keep bit-identical behavior for compatibility
  and tests. Module docs and helper docs updated; tests
  `mote_sway_tempo_scales_rate_per_mote_and_guards` and
  `mote_position_tempo_wraps_fades_and_matches_legacy_at_zero` added
  (existing ambient tests unchanged; 918 tests at merge).
- **Quadratic ease-out hitmarker pop and flash settle (#973)**: `hud.rs`
  adds documented public pure
  `pub fn hitmarker_flash_color_eased(hitmarker_timer: f32, killed: bool) ->
  Color`, `pub fn hitmarker_font_size_event_eased(hitmarker_timer: f32,
  weapon_id: &str, killed: bool) -> f32` and
  `pub fn hit_sub_font_size_event_eased(hitmarker_timer: f32, weapon_id:
  &str, killed: bool) -> f32` right after their legacy counterparts: guards
  return the resting base (`HITMARKER_BASE_FONT_PX = 34`,
  `HIT_SUB_BASE_FONT_PX = 16`, or the base RGB colour) for non-finite or
  non-positive `hitmarker_timer`; otherwise `u = (hitmarker_timer /
  CROSS_HIT_POP_S).clamp(0.0, 1.0)` and the pop/flash shape is the
  quadratic `s = u * u` (full peak at hit confirm u = 1 unchanged, faster
  initial decline than the legacy linear helpers just after hit confirm,
  zero slope as the timer reaches 0 so the pop settles gently into rest,
  equal to legacy at endpoints u = 0 and u = 1, strictly between rest and
  legacy linear inside). Font: `base * (1.0 + AMP *
  crosshair_hit_pop_weapon_scale(weapon_id) * boost * u * u)` with
  `HITMARKER_POP_SCALE_AMP = HIT_SUB_POP_SCALE_AMP = 0.35` and boost
  `HIT_KILL_POP_BOOST` (1.25) for kills else 1.0; peaks unchanged (rifle
  body X 45.9 px = 34 * 1.35, rifle kill X 48.875 px = 34 * (1 + 0.35 *
  1.25), rifle body subline 21.6 px, sniper kill X 52.59375 px; bounds
  34.0..=53.3375 px X and 16.0..=25.1 px subline), and at half timer
  (u = 0.5, factor 0.25) rifle body X is 36.975 px, rifle kill X 37.71875
  px and rifle body subline 17.4 px. Flash: each sRGB channel lerps from
  base (`HITMARKER_BASE_RGB` [1.0, 1.0, 1.0] body, `HITMARKER_KILL_BASE_RGB`
  [1.0, 0.25, 0.18] kill) to crest (`HITMARKER_CREST_RGB` [1.0, 0.90, 0.50]
  body, `HITMARKER_KILL_CREST_RGB` [1.0, 0.70, 0.32] kill) by `u * u` (at
  half timer the body flash is [1.0, 0.975, 0.875]); always opaque alpha
  1.0, bounded between base and crest, finite and deterministic, with font
  pop and flash sharing the same `u^2` envelope in lockstep. Runtime
  wiring: `update_hud` uses `c.0 =
  hitmarker_flash_color_eased(local.hitmarker_timer,
  local.last_hit_killed);`, `hitmarker_font_size_event_eased(...)` and
  `hit_sub_font_size_event_eased(...)`; nearby inline comments and the
  module docs hitmarker bullet updated. The seven legacy linear helpers
  `hitmarker_font_size`, `hitmarker_font_size_for`,
  `hitmarker_font_size_event`, `hit_sub_font_size`, `hit_sub_font_size_for`,
  `hit_sub_font_size_event` and `hitmarker_flash_color` keep their
  signatures/bodies unchanged and carry `#[allow(dead_code)]` compatibility
  comments; other HUD systems, hitmarker colours, subline text and the
  crosshair tick pop are unchanged. Tests
  `hitmarker_eased_pop_helpers_settle_quadratically` and
  `hitmarker_flash_color_eased_flashes_and_settles_quadratically` added
  (existing hitmarker tests unchanged; 920 tests at merge).
- **Quadratic ease-out grapple attach wobble ring-down (#975)**:
  `grapple_aim.rs` adds documented public pure
  `pub fn grapple_anchor_attach_wobble_eased(age: f32) -> (f32, f32)` right
  after legacy `grapple_anchor_attach_wobble`: exactly `(0.0, 0.0)` for
  non-finite `age`, `age <= 0.0`, or once `age >=
  GRAPPLE_ANCHOR_ATTACH_POP_S` (0.22 s); otherwise `t = (age /
  GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0)`, `rest = 1.0 - t`,
  `decay = rest * rest` and `phase = age *
  GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S` (22.0), returning X tilt
  `GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD * decay * sin(phase)` and Z tilt
  `GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD *
  GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE * decay * sin(phase * 1.3)`
  (amp 0.35 rad, Z scale 0.6 -> 0.21 rad). It shares the phase, amplitudes
  and window of the legacy linear helper, so inside the window the eased
  result equals `grapple_anchor_attach_wobble(age)` scaled componentwise by
  `rest`: the same oscillation rings down quadratically (faster right after
  attach, equal endpoints, zero slope at the window end), bounded
  `|tilt_x| <= 0.35 * rest^2 <= 0.35` and `|tilt_z| <= 0.35 * 0.6 *
  rest^2 <= 0.21` rad, finite and deterministic. Runtime wiring:
  `update_grapple_anchor` calls `let (wobble_x, wobble_z) =
  grapple_anchor_attach_wobble_eased(*attach_age);` and layers it into
  rotation as before; eased pop/glow calls, spin boost, marker scale, glow
  colours and visibility are unchanged. Legacy linear
  `grapple_anchor_attach_wobble` keeps its body/signature unchanged and is
  marked `#[allow(dead_code)]` as a compatibility/test curve. Module docs,
  wobble constant docs and the `update_grapple_anchor` doc comment updated;
  tests `grapple_anchor_attach_wobble_eased_rings_down_quadratically` and
  `grapple_anchor_attach_wobble_eased_matches_legacy_at_ends_and_settles_faster`
  added (existing grapple tests unchanged; 922 tests at merge).
- **Quadratic ease-out muzzle light intensity decay (#977)**: `game.rs`
  adds documented public pure `pub fn muzzle_light_intensity_eased(
  weapon_id: &str, timer: f32) -> f32` right after legacy
  `muzzle_light_intensity`: returns 0.0 for non-finite or non-positive
  `timer`; otherwise `t = (timer / muzzle_flash_life_s(weapon_id)).clamp(
  0.0, 1.0)` and it returns `MUZZLE_LIGHT_BASE_INTENSITY *
  muzzle_light_scale(weapon_id) * t * t` (quadratic ease). Per-weapon peaks
  at the shot are unchanged (sniper 5600, shotgun 5000, lmg 4400, rifle
  4000, smg 3000); at half timer (`t = 0.5`, factor 0.25) the intensities
  are sniper 1400, shotgun 1250, lmg 1100, rifle 1000, smg 750; at quarter
  window the factor is 0.0625, at three-quarter window 0.5625, and a small
  tail at `life * 0.05` is `peak * 0.0025` (feathers to zero near expiry).
  It falls faster right after the shot than the legacy linear ramp and
  eases to 0 with zero slope as `timer` reaches 0, equals legacy
  `muzzle_light_intensity` at the endpoints (`timer <= 0` -> 0, `timer >=`
  window -> peak), stays strictly between 0 and legacy linear inside,
  bounded `0.0..=peak`, non-decreasing in `timer`, finite, deterministic
  and pure. `update_viewmodel`'s live muzzle-light block now sets
  `pl.intensity = muzzle_light_intensity_eased(&local.weapon.id,
  local.muzzle_timer) * muzzle_light_flicker_for(&local.weapon.id,
  time.elapsed_secs());` (with an inline comment); flicker tempo
  (`muzzle_light_flicker_for`), warm-tint helpers, flash lifetime scaling
  and all other systems stay unchanged. Legacy linear
  `muzzle_light_intensity` keeps its body/signature unchanged and is marked
  `#[allow(dead_code)]` as a compatibility/test curve. Module header muzzle
  paragraph and helper docs updated; tests
  `muzzle_light_intensity_eased_decays_quadratically` and
  `muzzle_light_intensity_eased_matches_legacy_at_ends_and_composes_with_flicker`
  added (existing tests unchanged; 924 tests at merge).
- **Quadratic ease-out countdown tick pop and colour flash (#979)**: `hud.rs`
  adds two documented public pure helpers right after their legacy linear
  counterparts: `pub fn countdown_font_size_eased(pop_timer: f32) -> f32`
  and `pub fn countdown_color_eased(pop_timer: f32) -> Color`. Both share
  the guards: non-finite or non-positive `pop_timer` returns the resting
  base (92 px `COUNTDOWN_BASE_FONT_PX` / gold `COUNTDOWN_BASE_RGB`
  `[0.95, 0.85, 0.40]`). Otherwise `t = (pop_timer /
  COUNTDOWN_POP_S).clamp(0.0, 1.0)` (`COUNTDOWN_POP_S = 0.25`) and
  `s = t * t`; font size is `COUNTDOWN_BASE_FONT_PX * (1.0 +
  COUNTDOWN_POP_SCALE_AMP * s)` (`COUNTDOWN_POP_SCALE_AMP = 0.22`, peak
  unchanged 112.24 px = `92 * 1.22`; half timer 97.06 px, quarter timer
  93.265 px, three-quarter timer 103.385 px), and colour interpolates each
  sRGB channel `base + (crest - base) * s` from `COUNTDOWN_BASE_RGB` to
  `COUNTDOWN_POP_CREST_RGB = [1.0, 0.97, 0.72]` (always opaque alpha 1.0;
  half timer `base + 0.25 * (crest - base)` per channel). The quadratic
  ease keeps the peaks unchanged at the tick, drops faster just after the
  tick than the legacy linear curves, has zero slope as the timer runs out,
  equals legacy `countdown_font_size` / `countdown_color` at the endpoints
  (`t = 0` rest, `t = 1` crest/peak, over-long timers clamp at the
  peak/crest), stays strictly between rest and legacy linear inside,
  bounded `92..=112.24` px and channels between base and crest,
  non-decreasing in timer, finite, deterministic, with font and colour
  sharing the same `t^2` envelope in lockstep. Runtime wiring:
  `update_hud` uses `let next =
  FontSize::Px(countdown_font_size_eased(hud.countdown_pop_timer));` and
  `c.0 = countdown_color_eased(hud.countdown_pop_timer);`; inline comments
  and module/constant countdown docs updated. Legacy linear
  `countdown_font_size` / `countdown_color` keep their bodies/signatures
  unchanged and are marked `#[allow(dead_code)]` as compatibility/test
  curves; other HUD systems unchanged. Tests
  `countdown_eased_pop_helpers_settle_quadratically` and
  `countdown_eased_matches_legacy_at_ends_and_settles_faster` added
  (existing countdown tests unchanged; 926 tests at merge).
- **Quadratic ease-out render toast font pop and settle slide (#981)**:
  `render.rs` adds two documented public pure helpers right after their
  legacy linear counterparts: `pub fn render_toast_font_size_eased(timer:
  f32) -> f32` and `pub fn render_toast_slide_px_eased(timer: f32) -> f32`.
  Font size guards return `RENDER_TOAST_BASE_FONT_PX` (18 px) for
  non-finite or non-positive timers; otherwise `elapsed =
  (RENDER_TOAST_S - timer).max(0.0)` (`RENDER_TOAST_S = 1.2`), `t = (1.0 -
  elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0)` (`RENDER_TOAST_POP_S =
  0.24`), `s = t * t`, returning `RENDER_TOAST_BASE_FONT_PX * (1.0 +
  RENDER_TOAST_POP_SCALE_AMP * s)` (`RENDER_TOAST_POP_SCALE_AMP = 0.22`):
  arm peak unchanged 21.96 px at `timer = RENDER_TOAST_S`, half-pop 18.99
  px, quarter-elapsed 20.2275 px, three-quarter-elapsed 18.2475 px,
  settled/tail 18 px. Slide guards return 0.0 for non-finite timers;
  otherwise same `elapsed`, `t = (elapsed / RENDER_TOAST_POP_S).clamp(0.0,
  1.0)`, `rest = 1.0 - t`, returning `RENDER_TOAST_SLIDE_PX * rest * rest`
  (`RENDER_TOAST_SLIDE_PX = 8.0`): arm 8 px, half-pop 2.0 px,
  quarter-elapsed 4.5 px, three-quarter-elapsed 0.5 px, settled/tail 0 px.
  Over-armed timers (`timer` above `RENDER_TOAST_S`) clamp to the arm
  peak/slide. The quadratic ease has a faster initial settle after arming,
  zero slope at the pop end, equals the legacy linear helpers at the
  endpoints (`timer <= 0` / settled and arm), sits strictly inside them
  (lower font / smaller slide) between, is bounded `18..=21.96` px and
  `0..=8` px, non-decreasing as `timer` grows toward arm, finite, bounded,
  deterministic and pure. Runtime wiring in `update_render_toast`:
  `render_toast_font_size_eased(toast.timer) *
  render_toast_exit_shrink_scale(toast.timer)` for `FontSize::Px` and
  `let slide = render_toast_slide_px_eased(toast.timer);`; exit shrink,
  exit float, alpha/fade/pulse and tint logic unchanged. Legacy linear
  `render_toast_font_size` / `render_toast_slide_px` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]` as
  compatibility/test curves. Module, constant, helper and system docs
  updated; tests
  `render_toast_eased_pop_and_slide_settle_quadratically` and
  `render_toast_eased_matches_legacy_at_ends_and_settles_faster` added
  (existing render tests unchanged; 928 tests at merge).
- **Quadratic ease-out audio toast font pop and settle slide (#983)**:
  `audio.rs` adds two documented public pure helpers right after their
  legacy linear counterparts: `pub fn audio_toast_font_size_eased(timer:
  f32) -> f32` and `pub fn audio_toast_slide_px_eased(timer: f32) -> f32`.
  Font size guards return `AUDIO_TOAST_BASE_FONT_PX` (18 px) for
  non-finite or non-positive timers; otherwise `elapsed =
  (AUDIO_TOAST_S - timer).max(0.0)` (`AUDIO_TOAST_S = 1.2`), `t = (1.0 -
  elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0)` (`AUDIO_TOAST_POP_S =
  0.24`), `s = t * t`, returning `AUDIO_TOAST_BASE_FONT_PX * (1.0 +
  AUDIO_TOAST_POP_SCALE_AMP * s)` (`AUDIO_TOAST_POP_SCALE_AMP = 0.22`):
  arm peak unchanged 21.96 px at `timer = AUDIO_TOAST_S`, half-pop 18.99
  px, quarter-elapsed 20.2275 px, three-quarter-elapsed 18.2475 px,
  settled/tail 18 px. Slide guards return 0.0 for non-finite timers;
  otherwise same `elapsed`, `t = (elapsed / AUDIO_TOAST_POP_S).clamp(0.0,
  1.0)`, `rest = 1.0 - t`, returning `AUDIO_TOAST_SLIDE_PX * rest * rest`
  (`AUDIO_TOAST_SLIDE_PX = 8.0`): arm 8 px, half-pop 2.0 px,
  quarter-elapsed 4.5 px, three-quarter-elapsed 0.5 px, settled/tail 0 px.
  Over-armed timers (`timer` above `AUDIO_TOAST_S`) clamp to the arm
  peak/slide. The quadratic ease has a faster initial settle after arming,
  zero slope at the pop end, equals the legacy linear helpers at the
  endpoints, sits strictly inside them (lower font / smaller slide)
  between, is bounded `18..=21.96` px and `0..=8` px, non-decreasing as
  `timer` grows toward arm, finite, deterministic and pure. Runtime wiring
  in `update_audio_toast`: `audio_toast_font_size_eased(toast.timer) *
  audio_toast_exit_shrink_scale(toast.timer)` for `FontSize::Px` and
  `let slide = audio_toast_slide_px_eased(toast.timer);`; exit shrink,
  exit float, alpha/fade/pulse and tint logic unchanged. Legacy linear
  `audio_toast_font_size` / `audio_toast_slide_px` keep their
  bodies/signatures unchanged (no dead-code attribute needed) as
  compatibility/test curves. Module, constant, helper and system docs
  updated; tests `audio_toast_eased_pop_and_slide_settle_quadratically`
  and `audio_toast_eased_matches_legacy_at_ends_and_settles_faster` added
  (existing audio tests unchanged; 930 tests at merge).
- **Quadratic ease-out screenshot toast font pop and settle slide (#984)**:
  `screenshot_key.rs` adds two documented public pure helpers right after
  their legacy linear counterparts: `pub fn
  screenshot_toast_font_size_eased(timer: f32) -> f32` and `pub fn
  screenshot_toast_slide_px_eased(timer: f32) -> f32`. Font size guards
  return `SCREENSHOT_TOAST_BASE_FONT_PX` (18 px) for non-finite or
  non-positive timers; otherwise `elapsed = (SCREENSHOT_TOAST_S -
  timer).max(0.0)` (`SCREENSHOT_TOAST_S = 1.4`), `t = (1.0 - elapsed /
  SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0)` (`SCREENSHOT_TOAST_POP_S =
  0.24`), `s = t * t`, returning `SCREENSHOT_TOAST_BASE_FONT_PX * (1.0 +
  SCREENSHOT_TOAST_POP_SCALE_AMP * s)` (`SCREENSHOT_TOAST_POP_SCALE_AMP =
  0.22`): arm peak unchanged 21.96 px at `timer = SCREENSHOT_TOAST_S`,
  half-pop 18.99 px, quarter-elapsed 20.2275 px, three-quarter-elapsed
  18.2475 px, settled/tail 18 px (timers at or below 1.16 s). Slide guards
  return 0.0 for non-finite timers; otherwise same `elapsed`, `t =
  (elapsed / SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0)`, `rest = 1.0 - t`,
  returning `SCREENSHOT_TOAST_SLIDE_PX * rest * rest`
  (`SCREENSHOT_TOAST_SLIDE_PX = 8.0`): arm 8 px, half-pop 2.0 px,
  quarter-elapsed 4.5 px, three-quarter-elapsed 0.5 px, settled/tail 0 px.
  Over-armed timers (`timer` above `SCREENSHOT_TOAST_S`) clamp to the arm
  peak/slide. The quadratic ease has a faster initial settle after arming,
  zero slope at the pop end, equals the legacy linear helpers at the
  endpoints, sits strictly inside them (lower font / smaller slide)
  between, is bounded `18..=21.96` px and `0..=8` px, non-decreasing as
  `timer` grows toward arm, finite, deterministic and pure. Runtime wiring
  in `update_screenshot_toast`: `screenshot_toast_font_size_eased(
  toast.timer) * screenshot_toast_exit_shrink_scale(toast.timer)` for
  `FontSize::Px` and `let slide =
  screenshot_toast_slide_px_eased(toast.timer);`; exit shrink, exit float,
  alpha/fade/pulse and tint logic unchanged. Legacy linear
  `screenshot_toast_font_size` / `screenshot_toast_slide_px` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]` as
  compatibility/test curves. Module, constant, helper and system docs
  updated; tests
  `screenshot_toast_eased_pop_and_slide_settle_quadratically` and
  `screenshot_toast_eased_matches_legacy_at_ends_and_settles_faster` added
  (existing screenshot tests unchanged; 932 tests at merge).
- **Quadratic ease-out death screen font pop and settle slide (#986)**:
  `hud.rs` adds two documented public pure helpers right after their
  legacy linear counterparts: `pub fn death_font_size_eased(elapsed: f32)
  -> f32` and `pub fn death_slide_px_eased(elapsed: f32) -> f32`. Guards:
  non-finite `elapsed` returns `DEATH_BASE_FONT_PX` (28 px) for the font
  and 0.0 for the slide; otherwise `t = (1.0 - elapsed.max(0.0) /
  DEATH_POP_S).clamp(0.0, 1.0)` (`DEATH_POP_S = 0.45` s), `s = t * t`;
  font size is `DEATH_BASE_FONT_PX * (1.0 + DEATH_POP_SCALE_AMP * s)`
  (`DEATH_POP_SCALE_AMP = 0.25`, i.e. `28 * (1 + 0.25 * s)`) and slide is
  `DEATH_SLIDE_PX * s` (`DEATH_SLIDE_PX = 10.0`, i.e. `10 * s`). Values:
  death peak 35 px / 10 px at `elapsed <= 0` unchanged, half-pop 29.75 px
  / 2.5 px, quarter-elapsed 31.9375 px / 5.625 px, three-quarter-elapsed
  28.4375 px / 0.625 px, settled (`elapsed >= 0.45`) 28 px / 0 px. The
  quadratic ease settles faster right after death, has zero slope at the
  end of the pop window, equals the legacy linear helpers at the
  endpoints, sits strictly inside them (lower font / smaller slide)
  between, is bounded `28..=35` px and `0..=10` px, non-increasing with
  elapsed, finite, deterministic and pure. Runtime wiring in `update_hud`:
  `FontSize::Px(death_font_size_eased(hud.death_fade_timer))` and
  `let slide = death_slide_px_eased(hud.death_fade_timer);`; the alpha
  fade (`death_fade_alpha` / `death_color`), breathing tint/alpha/scale,
  text and every other HUD system stay unchanged. Legacy linear
  `death_font_size` / `death_slide_px` keep their bodies/signatures
  unchanged and are marked `#[allow(dead_code)]` as compatibility/test
  curves. Module docs, constant docs (`DEATH_BASE_FONT_PX`,
  `DEATH_POP_SCALE_AMP`, `DEATH_POP_S`, `DEATH_SLIDE_PX`) and inline
  wiring comments updated; tests
  `death_eased_pop_and_slide_settle_quadratically` and
  `death_eased_matches_legacy_at_ends_and_settles_faster` added (existing
  death tests unchanged; 934 tests at merge).
- **Quadratic ease-out muzzle flash quad size decay (#987)**: `vfx.rs`
  adds documented public pure
  `pub fn muzzle_flash_size_eased(t01: f32, weapon_id: &str) -> f32`
  right after legacy linear `muzzle_flash_size`: non-finite `t01` returns
  0.0; otherwise `t = t01.clamp(0.0, 1.0)` and it returns
  `(MUZZLE_FLASH_BASE_SCALE + MUZZLE_FLASH_GROW_SCALE * t * t) *
  muzzle_flash_scale(weapon_id)` (`MUZZLE_FLASH_BASE_SCALE = 0.13`,
  `MUZZLE_FLASH_GROW_SCALE = 0.09`; per-weapon scale sniper 1.45, shotgun
  1.3, lmg 1.15, smg 0.75, rifle/unknown 1.0). Shot-time peak at `t = 1`
  unchanged (0.22 * scale: rifle 0.22, sniper 0.319, shotgun 0.286, lmg
  0.253, smg 0.165) and expiry floor at `t = 0` unchanged (0.13 * scale:
  rifle 0.13, sniper 0.1885, shotgun 0.169, lmg 0.1495, smg 0.0975);
  rifle interior values `t = 0.5` -> 0.1525, `t = 0.25` -> 0.135625,
  `t = 0.75` -> 0.180625. The quadratic ease has a faster initial shrink
  right after the shot and zero slope at expiry, equals the legacy linear
  helper at both endpoints and sits strictly inside it between, is bounded
  `[0.13 * scale, 0.22 * scale]`, non-decreasing in `t`, finite,
  deterministic and pure. Runtime wiring in `update_muzzle`: `let s =
  muzzle_flash_size_eased(t, &local.weapon.id) * flicker * if lit { 1.0 }
  else { 0.0 };` with `muzzle_flash_flicker(now)` and the lit gating
  unchanged; flicker, colours, lifetimes and emitters untouched. Legacy
  linear `muzzle_flash_size` keeps its body/signature unchanged and is
  marked `#[allow(dead_code)]` as a compatibility/test curve. Module docs
  (muzzle-flash paragraph), constant docs (`MUZZLE_FLASH_GROW_SCALE`),
  helper docs and the `update_muzzle` inline comment updated; tests
  `muzzle_flash_size_eased_settles_quadratically` and
  `muzzle_flash_size_eased_matches_legacy_at_ends_and_composes_with_flicker_and_scale`
  added (existing vfx tests unchanged; 936 tests at merge).
- **Quadratic ease-out owned-weapon slot strip switch-punch pop (#990)**:
  `hud.rs` adds two documented public pure helpers right after their
  legacy linear counterparts: `pub fn weapon_slots_font_size_eased(pop_timer:
  f32) -> f32` and `pub fn weapon_slots_font_size_for_eased(pop_timer: f32,
  weapon_id: &str) -> f32`. Guards: non-finite or non-positive `pop_timer`
  returns `WEAPON_SLOTS_BASE_FONT_PX` (14 px); otherwise
  `t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0)`
  (`WEAPON_SLOTS_POP_S = 0.25` s) and `s = t * t`, with base size
  `14.0 * (1.0 + 0.35 * s)` (`WEAPON_SLOTS_POP_SCALE_AMP = 0.35`) and
  per-weapon size `14.0 * (1.0 + 0.35 * weapon_slots_pop_weapon_scale(
  weapon_id) * s)` (sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.85,
  rifle/unknown/empty 1.0). Peaks unchanged: rifle 18.9 px, sniper 20.125
  px, shotgun 19.635 px, lmg 19.39 px, smg 18.165 px; half-window values
  rifle 15.225 px, sniper 15.53125 px, smg 15.04125 px; rifle quarter-window
  14.30625 px, three-quarter-window 16.75625 px; settled 14 px.
  `weapon_slots_font_size_for_eased` delegates exactly to
  `weapon_slots_font_size_eased` for rifle/unknown/empty. The quadratic
  ease settles faster right after the weapon switch, has zero slope as the
  timer drains to 0, equals the legacy linear helpers at the endpoints,
  sits strictly inside them between, is bounded `14.0..=peak`
  (`14.0..=20.125` overall), non-decreasing in `pop_timer`, finite,
  deterministic and pure. Runtime wiring in `update_hud`:
  `weapon_slots_font_size_for_eased(hud.weapon_slots_pop_timer,
  &local.weapon.id)` with the inline comment updated; weapon-slot
  colour/reload/low-ammo pulse logic untouched. Legacy linear
  `weapon_slots_font_size` / `weapon_slots_font_size_for` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]` as
  compatibility/test curves. Module weapon-slot bullet and constant docs
  (`WEAPON_SLOTS_BASE_FONT_PX`, `WEAPON_SLOTS_POP_SCALE_AMP`,
  `WEAPON_SLOTS_POP_S`) updated; tests
  `weapon_slots_eased_font_size_settles_quadratically` and
  `weapon_slots_eased_matches_legacy_at_ends_and_settles_faster` added
  (existing hud tests unchanged; 938 tests at merge).
- **Quadratic ease-out ammo-counter reload-complete pop (#992)**:
  `hud.rs` adds two documented public pure helpers right after their
  legacy linear counterparts: `pub fn ammo_font_size_eased(
  reload_flash_timer: f32) -> f32` and `pub fn ammo_font_size_for_eased(
  reload_flash_timer: f32, weapon_id: &str) -> f32`. Guards: non-finite
  or non-positive timers return `AMMO_BASE_FONT_PX` (42 px); otherwise
  `t = (timer / window).clamp(0.0, 1.0)` (base window
  `RELOAD_COMPLETE_FLASH_S = 0.18` s; per-weapon helper uses
  `reload_flash_duration_for(weapon_id)` unless
  `reload_flash_duration_scale(weapon_id) == 1.0`, in which case it
  delegates exactly to `ammo_font_size_eased`), `s = t * t`, and the size
  is `42 * (1.0 + AMMO_RELOAD_POP_SCALE_AMP * s)` with
  `AMMO_RELOAD_POP_SCALE_AMP = 0.18`. Peak unchanged 49.56 px at
  full/over-long timer; half-window `s = 0.25` -> 43.89 px, quarter
  `s = 0.0625` -> 42.4725 px, three-quarter `s = 0.5625` -> 46.2525 px,
  settled 42 px. The eased curve equals the legacy linear curve at the
  endpoints, settles faster right after reload completion, has zero slope
  as the timer drains to 0, sits strictly inside legacy between, is
  bounded `42.0..=49.56`, non-decreasing in timer, finite, deterministic
  and pure. Runtime wiring in `update_hud`:
  `FontSize::Px(ammo_font_size_for_eased(hud.reload_flash_timer,
  &local.weapon.id))` with the inline comment updated; ammo colour/
  low-ammo pulse, reload bar and subline logic untouched. Legacy linear
  `ammo_font_size` / `ammo_font_size_for` keep their bodies/signatures
  unchanged and are marked `#[allow(dead_code)]` as compatibility/test
  curves. Module ammo bullet, constant docs (`AMMO_BASE_FONT_PX`,
  `AMMO_RELOAD_POP_SCALE_AMP`, `RELOAD_COMPLETE_FLASH_S`) and helper docs
  updated; tests `ammo_eased_font_size_settles_quadratically` and
  `ammo_eased_matches_legacy_at_ends_and_settles_faster` added (existing
  hud tests unchanged; 940 tests at merge).
- **Signed-smoothstep ease for viewmodel strafe/air lag targets (#993)**:
  `game.rs` adds two documented public pure helpers right after their
  legacy linear counterparts: `pub fn viewmodel_strafe_lag_target_eased(
  lateral_speed: f32) -> f32` and `pub fn
  viewmodel_air_lag_target_eased(vertical_speed: f32, grounded: bool) ->
  f32`. Guards: non-finite strafe speed -> 0.0; grounded or non-finite
  vertical speed -> 0.0. Otherwise
  `u = (speed / REF).clamp(-1.0, 1.0)`, `a = |u|`, smoothstep magnitude
  `m = a * a * (3.0 - 2.0 * a)`, signed `signed = if u < 0.0 { -m } else
  { m }` (exact 0.0 at `u == 0.0`), target `-signed * MAX` (strafe
  `REF = STRAFE_REF_SPEED_MPS = 5.0`, `MAX = VIEWMODEL_STRAFE_LAG_MAX_M
  = 0.012`; air `REF = VIEWMODEL_AIR_LAG_REF_SPEED_MPS = 8.0`, `MAX =
  VIEWMODEL_AIR_LAG_MAX_M = 0.010`). True smoothstep midrange: at
  `|speed| = 0.25 * REF` magnitude is `0.15625 * MAX` (softer than legacy
  0.25); at `0.5 * REF` it is `0.5 * MAX` (equal to legacy, smoothstep
  symmetry); at `0.75 * REF` it is `0.84375 * MAX` (slightly above legacy
  0.75, softer near the cap with zero slope at saturation). Saturated
  endpoints unchanged: speed at or above REF -> -MAX, at or below -REF ->
  +MAX (equal to legacy, zero slope at caps); strictly softer than linear
  only below half REF. Sign preserved (positive lateral/upward speed ->
  negative offset), bounded `-MAX..=MAX`, finite, deterministic and pure.
  Runtime wiring in `update_viewmodel`:
  `viewmodel_strafe_lag_target_eased(lateral)` and
  `viewmodel_air_lag_target_eased(local.state.vel.y,
  local.state.grounded)`. Legacy linear `viewmodel_strafe_lag_target` /
  `viewmodel_air_lag_target` keep their bodies/signatures unchanged and
  are marked `#[allow(dead_code)]` as compatibility/test targets. Module
  docs, `Viewmodel` field docs, constant docs and runtime comments
  updated; tests `viewmodel_lag_target_eased_smoothstep_signs_and_guards`
  and `viewmodel_lag_target_eased_matches_legacy_at_ends_and_softens_midrange`
  added (existing game tests unchanged; 942 tests at merge).
- **Kill-feed row arrival pop ease (#995)**: `hud.rs` adds documented
  public pure helper `pub fn feed_font_size_eased(age: f32) -> f32` right
  after the legacy `feed_font_size`: non-finite `age` returns
  `FEED_BASE_FONT_PX` (14 px); otherwise
  `t = (1.0 - age / FEED_POP_S).clamp(0.0, 1.0)` (`FEED_POP_S = 0.2`),
  `s = t * t`, returning `14 * (1.0 + FEED_POP_SCALE_AMP * s)` with
  `FEED_POP_SCALE_AMP = 0.2`. Peak 16.8 px at arrival (age <= 0, negative
  ages clamp to the peak) unchanged, half arrival age 0.1 s -> 14.7 px,
  quarter age 0.05 s -> 15.575 px, three-quarter age 0.15 s -> 14.175 px,
  settled at age >= 0.2 -> 14 px; equals the legacy linear curve at the
  endpoints, settles faster right as the row arrives, sits strictly
  inside legacy between, has zero slope at the end of the pop window,
  bounded `14.0..=16.8`, non-increasing with age, finite, deterministic
  and pure. Wired in `update_hud` as
  `let next = FontSize::Px(feed_font_size_eased(*age) *
  feed_exit_shrink_scale(*age));` with exit shrink, slide-in, fade/alpha,
  colour and stacking unchanged. Legacy linear `feed_font_size` keeps its
  body/signature unchanged and is marked `#[allow(dead_code)]`. Module
  docs kill-feed bullet, constant docs (`FEED_BASE_FONT_PX`,
  `FEED_POP_SCALE_AMP`, `FEED_POP_S`), helper docs and `update_hud`
  comments updated; tests `feed_eased_font_size_settles_quadratically` and
  `feed_eased_matches_legacy_at_ends_and_settles_faster` added (existing
  hud tests unchanged; 944 tests at merge).
- **Render toast smoothstep exit float and shrink (#997)**: `render.rs`
  adds two documented public pure helpers right after their legacy linear
  counterparts: `pub fn render_toast_exit_px_eased(timer: f32) -> f32` and
  `pub fn render_toast_exit_shrink_scale_eased(timer: f32) -> f32`.
  Guards: non-finite `timer` returns 0.0 (exit float) or 1.0 (shrink
  multiplier). Otherwise `remaining = timer.clamp(0.0,
  RENDER_TOAST_FADE_S)` (`RENDER_TOAST_FADE_S = 0.4`), fade-tail progress
  `f = (1.0 - remaining / RENDER_TOAST_FADE_S).clamp(0.0, 1.0)`, cubic
  smoothstep `s = f * f * (3.0 - 2.0 * f)`; exit float is
  `RENDER_TOAST_EXIT_PX * s` (`RENDER_TOAST_EXIT_PX = 6.0`) and shrink
  multiplier is `1.0 - RENDER_TOAST_EXIT_SHRINK_FRAC * s`
  (`RENDER_TOAST_EXIT_SHRINK_FRAC = 0.12`). Hold and endpoints unchanged:
  `timer >= 0.4` -> 0 px / 1.0, `timer <= 0` (negative timers clamp) ->
  6 px / 0.88. Equal to the legacy linear curves at the midpoint (timer
  0.2, `f = s = 0.5` -> 3.0 px / 0.94), trailing linear in the first half
  (timer 0.3, `f = 0.25`, `s = 0.15625` -> 0.9375 px / 0.98125) and
  leading it in the last quarter (timer 0.1, `f = 0.75`, `s = 0.84375` ->
  5.0625 px / 0.89875), easing in and out with zero velocity at the start
  of the tail and near expiry. Bounded `0.0..=6.0` / `0.88..=1.0`, exit
  non-increasing and shrink non-decreasing as `timer` grows, finite,
  deterministic and pure. Runtime wiring in `update_render_toast`:
  `FontSize::Px(render_toast_font_size_eased(toast.timer) *
  render_toast_exit_shrink_scale_eased(toast.timer))` and
  `let exit = render_toast_exit_px_eased(toast.timer);` with
  `render_toast_slide_px_eased`, `slide - exit` composition and
  alpha/fade/pulse/tint/hidden-branch logic unchanged. Legacy linear
  `render_toast_exit_px` and `render_toast_exit_shrink_scale` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]`. Module
  docs, constant docs (`RENDER_TOAST_EXIT_PX`,
  `RENDER_TOAST_EXIT_SHRINK_FRAC`), helper docs and `update_render_toast`
  doc comment updated; tests
  `render_toast_eased_exit_float_and_shrink_settle_smoothly` and
  `render_toast_eased_exit_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing render tests unchanged; 946 tests at merge).
- **Zone banner eased arm pop curve (#999)**: `hud.rs` adds a documented
  public pure helper `pub fn zone_banner_font_size_eased(timer: f32,
  duration: f32) -> f32` right after the legacy linear
  `zone_banner_font_size`: identical guards (non-finite `timer` or
  `duration`, or either `<= 0.0`, returns `ZONE_BANNER_BASE_FONT_PX`,
  26 px); otherwise `elapsed = (duration - timer).max(0.0)`,
  `t = (1.0 - elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0)`
  (`ZONE_BANNER_POP_S = 0.3`), quadratic ease `s = t * t`, returning
  `ZONE_BANNER_BASE_FONT_PX * (1.0 + ZONE_BANNER_POP_SCALE_AMP * s)`
  (`ZONE_BANNER_POP_SCALE_AMP = 0.22`). Shares the 31.72 px arm peak with
  the legacy linear curve (`timer == duration`, and over-armed timers with
  `timer > duration` clamp elapsed to 0 so `t = 1`) and the 26 px settled
  value (`elapsed >= 0.3` or `timer <= 0`); settles faster right after
  arming (half elapsed 0.15 s: `t = 0.5`, `s = 0.25` -> 27.43 px; quarter
  elapsed 0.075 s: `t = 0.75`, `s = 0.5625` -> 29.2175 px; three-quarter
  elapsed 0.225 s: `t = 0.25`, `s = 0.0625` -> 26.3575 px), has zero
  slope at the end of the pop window, equals legacy at both endpoints and
  stays strictly inside legacy between them, bounded `26.0..=31.72`,
  non-decreasing as `timer` grows toward `duration`, finite,
  deterministic and pure. Runtime wiring in `update_hud`:
  `FontSize::Px(zone_banner_font_size_eased(hud.zone_banner_timer,
  ZONE_BANNER_S) * zone_banner_exit_shrink_scale(hud.zone_banner_timer))`
  with `zone_banner_slide_px`, `zone_banner_exit_px`,
  `zone_banner_color_at` colour/pulse alpha, text and visibility
  unchanged. Legacy linear `zone_banner_font_size` keeps its body and
  signature unchanged and is marked `#[allow(dead_code)]`. Module docs,
  constant docs (`ZONE_BANNER_BASE_FONT_PX`,
  `ZONE_BANNER_POP_SCALE_AMP`, `ZONE_BANNER_POP_S`), helper docs and
  inline comments updated; tests
  `zone_banner_eased_font_size_settles_quadratically` and
  `zone_banner_eased_matches_legacy_at_ends_and_settles_faster` added
  (existing hud tests unchanged; 948 tests at merge).
- **Audio toast smoothstep exit float and shrink (#1001)**: `audio.rs`
  adds two documented public pure helpers right after their legacy linear
  counterparts: `pub fn audio_toast_exit_px_eased(timer: f32) -> f32` and
  `pub fn audio_toast_exit_shrink_scale_eased(timer: f32) -> f32`.
  Guards: non-finite `timer` returns 0.0 (exit float) or 1.0 (shrink
  multiplier). Otherwise `remaining = timer.clamp(0.0,
  AUDIO_TOAST_FADE_S)` (`AUDIO_TOAST_FADE_S = 0.4`), fade-tail progress
  `f = (1.0 - remaining / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0)`, cubic
  smoothstep `s = f * f * (3.0 - 2.0 * f)`; exit float is
  `AUDIO_TOAST_EXIT_PX * s` (`AUDIO_TOAST_EXIT_PX = 6.0`) and shrink
  multiplier is `1.0 - AUDIO_TOAST_EXIT_SHRINK_FRAC * s`
  (`AUDIO_TOAST_EXIT_SHRINK_FRAC = 0.12`). Hold and endpoints unchanged:
  `timer >= 0.4` -> 0 px / 1.0, `timer <= 0` (negative timers clamp) ->
  6 px / 0.88. Equal to the legacy linear curves at the midpoint (timer
  0.2, `f = s = 0.5` -> 3.0 px / 0.94), trailing linear in the first half
  (timer 0.3, `f = 0.25`, `s = 0.15625` -> 0.9375 px / 0.98125) and
  leading it in the last quarter (timer 0.1, `f = 0.75`, `s = 0.84375` ->
  5.0625 px / 0.89875), easing in and out with zero velocity at the start
  of the tail and near expiry. Bounded `0.0..=6.0` / `0.88..=1.0`, exit
  non-increasing and shrink non-decreasing as `timer` grows, finite,
  deterministic and pure. Runtime wiring in `update_audio_toast`:
  `FontSize::Px(audio_toast_font_size_eased(toast.timer) *
  audio_toast_exit_shrink_scale_eased(toast.timer))` and
  `let exit = audio_toast_exit_px_eased(toast.timer);` with
  `audio_toast_slide_px_eased`, `slide - exit` composition and
  alpha/fade/pulse/tint/hidden-branch logic unchanged. Legacy linear
  `audio_toast_exit_px` and `audio_toast_exit_shrink_scale` keep their
  bodies/signatures unchanged (no dead-code attribute needed). Module docs,
  constant docs (`AUDIO_TOAST_EXIT_PX`,
  `AUDIO_TOAST_EXIT_SHRINK_FRAC`), helper docs and `update_audio_toast`
  doc comment updated; tests
  `audio_toast_eased_exit_float_and_shrink_settle_smoothly` and
  `audio_toast_eased_exit_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing audio tests unchanged; 950 tests at merge).
- **Quadratic ease-out equip toast arm pop (#1002)**: `hud.rs` adds two
  documented public pure helpers right after their legacy counterparts:
  `pub fn equip_toast_font_size_eased(timer: f32, duration: f32) -> f32`
  and `pub fn equip_toast_font_size_for_eased(timer: f32, duration: f32,
  weapon_id: &str) -> f32`. Guards: non-finite `timer` or `duration`, or
  either `<= 0.0`, returns `EQUIP_TOAST_BASE_FONT_PX` (20 px). Otherwise
  `elapsed = (duration - timer).max(0.0)`,
  `t = (1.0 - elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0)`
  (`EQUIP_TOAST_POP_S = 0.25`), quadratic ease `s = t * t`; base size is
  `20 * (1.0 + EQUIP_TOAST_POP_SCALE_AMP * s)` (`0.2`) and per-weapon size
  is `20 * (1.0 + 0.2 * equip_toast_pop_weapon_scale(weapon_id) * s)`
  (sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.85, rifle/unknown/empty 1.0;
  scale 1.0 delegates exactly to `equip_toast_font_size_eased`). Arm-time
  peaks unchanged (over-armed timers clamp elapsed to 0): rifle 24.0 px,
  sniper 25.0 px, shotgun 24.6 px, lmg 24.4 px, smg 23.4 px; half elapsed
  (0.125 s, `t = 0.5`, `s = 0.25`): base 21.0 px, sniper 21.25 px, shotgun
  21.15 px, lmg 21.1 px, smg 20.85 px; quarter elapsed (0.0625 s,
  `t = 0.75`, `s = 0.5625`): base/rifle 22.25 px; three-quarter elapsed
  (0.1875 s, `t = 0.25`, `s = 0.0625`): base/rifle 20.25 px; settled
  (`elapsed >= 0.25` or `timer <= 0`) 20 px. Equal to legacy at the
  endpoints, settles faster right after arming, zero slope at the end of
  the pop window, strictly inside legacy between the endpoints, bounded
  `20.0..=peak`, non-decreasing as `timer` grows toward `duration`, finite,
  deterministic and pure. Runtime wiring in `update_hud`:
  `equip_toast_font_size_for_eased(hud.equip_toast_timer, EQUIP_TOAST_S,
  &local.weapon.id)` composed with unchanged
  `equip_toast_exit_shrink_scale(hud.equip_toast_timer)`; slide
  (`equip_toast_slide_px`), exit float (`equip_toast_exit_px`),
  colour/pulse alpha, text and visibility logic unchanged. Legacy linear
  `equip_toast_font_size` and `equip_toast_font_size_for` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]`. Module
  docs, constant docs (`EQUIP_TOAST_BASE_FONT_PX`,
  `EQUIP_TOAST_POP_SCALE_AMP`, `EQUIP_TOAST_POP_S`), helper docs and inline
  comments updated; tests `equip_toast_eased_font_size_settles_quadratically`
  and `equip_toast_eased_matches_legacy_at_ends_and_settles_faster` added
  (existing hud tests unchanged; 952 tests at merge).
- **Screenshot toast smoothstep exit float and shrink (#1005)**:
  `screenshot_key.rs` adds two documented public pure helpers right after
  their legacy linear counterparts:
  `pub fn screenshot_toast_exit_px_eased(timer: f32) -> f32` and
  `pub fn screenshot_toast_exit_shrink_scale_eased(timer: f32) -> f32`.
  Guards: non-finite `timer` returns 0.0 (exit float) or 1.0 (shrink
  multiplier). Otherwise `remaining = timer.clamp(0.0,
  SCREENSHOT_TOAST_FADE_S)` (`SCREENSHOT_TOAST_FADE_S = 0.4`), fade-tail
  progress `f = (1.0 - remaining / SCREENSHOT_TOAST_FADE_S).clamp(0.0,
  1.0)`, cubic smoothstep `s = f * f * (3.0 - 2.0 * f)`; exit float is
  `SCREENSHOT_TOAST_EXIT_PX * s` (`SCREENSHOT_TOAST_EXIT_PX = 6.0`) and
  shrink multiplier is `1.0 - SCREENSHOT_TOAST_EXIT_SHRINK_FRAC * s`
  (`SCREENSHOT_TOAST_EXIT_SHRINK_FRAC = 0.12`). Hold and endpoints
  unchanged: `timer >= 0.4` -> 0 px / 1.0, `timer <= 0` (negative timers
  clamp) -> 6 px / 0.88. Equal to the legacy linear curves at the midpoint
  (timer 0.2, `f = s = 0.5` -> 3.0 px / 0.94), trailing linear in the first
  half (timer 0.3, `f = 0.25`, `s = 0.15625` -> 0.9375 px / 0.98125) and
  leading it in the last quarter (timer 0.1, `f = 0.75`, `s = 0.84375` ->
  5.0625 px / 0.89875), easing in and out with zero velocity at the start
  of the tail and near expiry. Bounded `0.0..=6.0` / `0.88..=1.0`, exit
  non-increasing and shrink non-decreasing as `timer` grows, finite,
  deterministic and pure. Runtime wiring in `update_screenshot_toast`:
  `FontSize::Px(screenshot_toast_font_size_eased(toast.timer) *
  screenshot_toast_exit_shrink_scale_eased(toast.timer))` and
  `let exit = screenshot_toast_exit_px_eased(toast.timer);` with
  `screenshot_toast_slide_px_eased`, `slide - exit` composition and
  alpha/fade/pulse/tint/hidden-branch logic unchanged. Legacy linear
  `screenshot_toast_exit_px` and `screenshot_toast_exit_shrink_scale` keep
  their bodies/signatures unchanged and are marked `#[allow(dead_code)]`.
  Module docs, constant docs (`SCREENSHOT_TOAST_EXIT_PX`,
  `SCREENSHOT_TOAST_EXIT_SHRINK_FRAC`), helper docs and
  `update_screenshot_toast` doc comment updated; tests
  `screenshot_toast_eased_exit_float_and_shrink_settle_smoothly` and
  `screenshot_toast_eased_exit_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing screenshot tests unchanged; 954 tests at merge).
- **Quadratic ease-out fight banner arm pop (#1007)**: `hud.rs` adds a
  documented public pure helper right after its legacy counterpart:
  `pub fn fight_banner_font_size_eased(timer: f32, duration: f32) -> f32`.
  Guards: non-finite `timer` or `duration`, or either `<= 0.0`, returns
  `FIGHT_BANNER_BASE_FONT_PX` (84 px). Otherwise
  `elapsed = (duration - timer).max(0.0)`,
  `t = (1.0 - elapsed / FIGHT_BANNER_POP_S).clamp(0.0, 1.0)`
  (`FIGHT_BANNER_POP_S = 0.3`), quadratic ease `s = t * t`, returning
  `84 * (1.0 + FIGHT_BANNER_POP_SCALE_AMP * s)` (`0.25`). Arm-time peak
  unchanged at 105 px (timer == duration; over-armed timers clamp at the
  peak), half elapsed (0.15 s, `t = 0.5`, `s = 0.25`) -> 89.25 px, quarter
  elapsed (0.075 s, `t = 0.75`, `s = 0.5625`) -> 95.8125 px, three-quarter
  elapsed (0.225 s, `t = 0.25`, `s = 0.0625`) -> 85.3125 px, settled
  (`elapsed >= 0.3` or `timer <= 0`) -> 84 px. Equal to the legacy linear
  `fight_banner_font_size` at the endpoints, faster initial settle right
  after match start, zero slope at the end of the pop window, strictly
  inside legacy between the endpoints, bounded `84.0..=105.0`,
  non-decreasing as `timer` grows toward `duration`, finite, deterministic
  and pure. Runtime wiring in `update_hud`:
  `fight_banner_font_size_eased(hud.fight_banner_timer, FIGHT_BANNER_S)`
  multiplied by unchanged `fight_banner_exit_shrink_scale`; slide
  (`fight_banner_slide_px`), exit float (`fight_banner_exit_px`),
  colour/pulse alpha, text and visibility unchanged. Legacy linear
  `fight_banner_font_size` keeps its body/signature unchanged and is marked
  `#[allow(dead_code)]`. Module docs, constant docs (`FIGHT_BANNER_S`,
  `FIGHT_BANNER_BASE_FONT_PX`, `FIGHT_BANNER_POP_SCALE_AMP`,
  `FIGHT_BANNER_POP_S`), helper docs, exit-shrink docs and inline comments
  updated; tests `fight_banner_eased_font_size_settles_quadratically` and
  `fight_banner_eased_matches_legacy_at_ends_and_settles_faster` added
  (existing hud tests unchanged; 956 tests at merge).
- **Quadratic ease-out tracer head-pop decay (#1009)**: `game.rs` adds a
  documented public pure helper `pub fn tracer_spark_scale_eased(t01: f32)
  -> f32` right after the legacy `tracer_spark_scale`. Non-finite `t01`
  returns 1.0; otherwise `t = t01.clamp(0.0, 1.0)`, `rest = 1.0 - (t /
  TRACER_HEAD_POP_FRAC).clamp(0.0, 1.0)`, `head = TRACER_HEAD_POP_AMP *
  rest * rest` (`TRACER_HEAD_POP_AMP = 0.35`, `TRACER_HEAD_POP_FRAC = 0.18`)
  and the unchanged two-cycle `shimmer = TRACER_SPARK_AMP * sin(t *
  TRACER_SPARK_CYCLES * TAU)` (`0.10`, `2.0`), returning `1.0 + head +
  shimmer`. Spawn thickness factor unchanged at 1.35x at `t = 0.0` (head
  0.35, shimmer 0), the head residual decays quadratically (faster initial
  drop right after spawn, zero slope as the head-pop window ends at
  `t = 0.18`) and the shimmer is identical everywhere. Equal to the legacy
  linear `tracer_spark_scale` at `t = 0.0`, at and beyond `t = 0.18` (both
  head 0), and for clamped out-of-range input, and strictly below it inside
  the head window (at `FRAC * 0.25` eased head 0.196875 vs legacy 0.2625;
  at `FRAC * 0.5` 0.0875 vs 0.175; at `FRAC * 0.75` 0.021875 vs 0.0875).
  Bounded `0.90..=1.45` (`1.0 - TRACER_SPARK_AMP ..= 1.0 +
  TRACER_HEAD_POP_AMP + TRACER_SPARK_AMP`), finite, deterministic and pure.
  Runtime wiring in `update_tracers`: `thick = TRACER_BASE_WIDTH_M *
  tr.width_scale * (1.0 - t01).powf(1.5).max(0.12) *
  tracer_spark_scale_eased(t01)` (tracer width scaling otherwise unchanged).
  The legacy linear `tracer_spark_scale` keeps its body/signature unchanged
  and is marked `#[allow(dead_code)]`. Module tracer paragraph, constant docs
  (`TRACER_HEAD_POP_AMP`, `TRACER_HEAD_POP_FRAC`), helper docs and inline
  comments updated; tests
  `tracer_spark_scale_eased_settles_head_pop_quadratically` and
  `tracer_spark_scale_eased_matches_legacy_outside_head_window_and_settles_faster`
  added (existing game tests unchanged; 958 tests at merge).
- **Eased equip toast settle slide and exit float/shrink (#1011)**: `hud.rs`
  adds three documented public pure helpers right after their legacy
  counterparts: `equip_toast_slide_px_eased(timer, duration)`,
  `equip_toast_exit_px_eased(timer)` and
  `equip_toast_exit_shrink_scale_eased(timer)`. Slide: same guards as
  `equip_toast_slide_px` (non-finite timer/duration or non-positive duration
  -> 0.0); otherwise `elapsed = (duration - timer).max(0.0)`,
  `t = (elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0)` (`0.25`),
  `rest = 1.0 - t`, returning `EQUIP_TOAST_SLIDE_PX * rest * rest` (`12.0`,
  quadratic ease-out). Equal to legacy at arm/over-armed (`timer >= duration`
  -> 12 px) and once `elapsed >= 0.25` (0 px), faster initial settle with
  zero slope at the end of the pop window and strictly smaller inside:
  elapsed 25 / 50 / 75% of the window -> 6.75 / 3.0 / 0.75 px (legacy
  9.0 / 6.0 / 3.0 px); bounded `0.0..=12.0`, non-increasing as elapsed
  grows, deterministic. Exit float/shrink: non-finite timer -> 0.0 / 1.0;
  otherwise `remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S)` (`0.5`),
  `f = (1.0 - remaining / 0.5).clamp(0.0, 1.0)`, cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `EQUIP_TOAST_EXIT_PX * s`
  (`6.0`) and `1.0 - EQUIP_TOAST_EXIT_SHRINK_FRAC * s` (`0.10`). Hold
  timer >= 0.5 -> 0 px / 1.0; expiry timer <= 0 -> 6 px / 0.90; midpoint
  timer 0.25 -> 3.0 px / 0.95 equal legacy; timer 0.375 -> 0.9375 px /
  0.984375 (trails legacy 1.5 px / 0.975); timer 0.125 -> 5.0625 px /
  0.915625 (leads legacy 4.5 px / 0.925); zero velocity at tail start and
  expiry; bounded `0.0..=6.0` / `0.90..=1.0`, exit non-increasing and shrink
  non-decreasing as timer grows, deterministic. Runtime wiring in
  `update_hud`: font size `equip_toast_font_size_for_eased(...) *
  equip_toast_exit_shrink_scale_eased(hud.equip_toast_timer)`, slide
  `equip_toast_slide_px_eased(hud.equip_toast_timer, EQUIP_TOAST_S)`, exit
  `equip_toast_exit_px_eased(hud.equip_toast_timer)`, composed unchanged as
  `slide - exit`; colour/pulse alpha, text and visibility unchanged. Legacy
  linear `equip_toast_slide_px`, `equip_toast_exit_px` and
  `equip_toast_exit_shrink_scale` keep bodies/signatures unchanged and are
  marked `#[allow(dead_code)]`. Module docs, constant docs
  (`EQUIP_TOAST_SLIDE_PX`, `EQUIP_TOAST_EXIT_PX`,
  `EQUIP_TOAST_EXIT_SHRINK_FRAC`), helper docs and inline comments updated;
  tests `equip_toast_eased_slide_and_exit_settle_smoothly` and
  `equip_toast_eased_slide_and_exit_match_legacy_and_settle_faster` added
  (existing hud tests unchanged; 960 tests at merge).
- **Eased zone banner settle slide and exit float/shrink (#1013)**: `hud.rs`
  adds three documented public pure helpers right after their legacy
  counterparts: `zone_banner_slide_px_eased(timer, duration)`,
  `zone_banner_exit_px_eased(timer)` and
  `zone_banner_exit_shrink_scale_eased(timer)`. Slide: same guards as
  `zone_banner_slide_px` (non-finite timer/duration or non-positive duration
  -> 0.0); otherwise `elapsed = (duration - timer).max(0.0)`,
  `t = (elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0)` (`0.3`),
  `rest = 1.0 - t`, returning `ZONE_BANNER_SLIDE_PX * rest * rest` (`10.0`,
  quadratic ease-out). Equal to legacy at arm/over-armed (`timer >= duration`
  -> 10 px) and once `elapsed >= 0.3` (0 px), faster initial settle with
  zero slope at the end of the pop window and strictly smaller inside:
  elapsed 25 / 50 / 75% of the window -> 5.625 / 2.5 / 0.625 px (legacy
  7.5 / 5.0 / 2.5 px); bounded `0.0..=10.0`, non-increasing as elapsed
  grows, deterministic. Exit float/shrink: non-finite timer -> 0.0 / 1.0;
  otherwise `remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S)` (`0.6`),
  `f = (1.0 - remaining / 0.6).clamp(0.0, 1.0)`, cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `ZONE_BANNER_EXIT_PX * s`
  (`6.0`) and `1.0 - ZONE_BANNER_EXIT_SHRINK_FRAC * s` (`0.10`). Hold
  timer >= 0.6 -> 0 px / 1.0; expiry timer <= 0 -> 6 px / 0.90; midpoint
  timer 0.3 -> 3.0 px / 0.95 equal legacy; timer 0.45 -> 0.9375 px /
  0.984375 (trails legacy 1.5 px / 0.975); timer 0.15 -> 5.0625 px /
  0.915625 (leads legacy 4.5 px / 0.925); zero velocity at tail start and
  expiry; bounded `0.0..=6.0` / `0.90..=1.0`, exit non-increasing and shrink
  non-decreasing as timer grows, deterministic. Runtime wiring in
  `update_hud`: font size `zone_banner_font_size_eased(
  hud.zone_banner_timer, ZONE_BANNER_S) *
  zone_banner_exit_shrink_scale_eased(hud.zone_banner_timer)`, slide
  `zone_banner_slide_px_eased(hud.zone_banner_timer, ZONE_BANNER_S)`, exit
  `zone_banner_exit_px_eased(hud.zone_banner_timer)`, composed unchanged as
  `-(slide + exit)`; colour/pulse alpha (`zone_banner_color_at`), text and
  visibility unchanged. Legacy linear `zone_banner_slide_px`,
  `zone_banner_exit_px` and `zone_banner_exit_shrink_scale` keep
  bodies/signatures unchanged and are marked `#[allow(dead_code)]`. Module
  docs, constant docs (`ZONE_BANNER_FADE_S`, `ZONE_BANNER_SLIDE_PX`,
  `ZONE_BANNER_EXIT_PX`, `ZONE_BANNER_EXIT_SHRINK_FRAC`), helper docs and
  inline comments updated; tests
  `zone_banner_eased_slide_and_exit_settle_smoothly` and
  `zone_banner_eased_slide_and_exit_match_legacy_and_settle_faster` added
  (existing hud tests unchanged; 962 tests at merge).
- **Eased render toast fade alpha and pulse (#1015)**: `render.rs` adds two
  documented public pure helpers right after their legacy counterparts:
  `pub fn render_toast_alpha_eased(timer: f32) -> f32` and
  `pub fn render_toast_pulse_alpha_eased(timer: f32, t: f32) -> f32`.
  Alpha guards return 0.0 for non-finite or non-positive `timer`;
  otherwise fade progress `f = (timer / RENDER_TOAST_FADE_S).clamp(0.0,
  1.0)` (`RENDER_TOAST_FADE_S = 0.4`), cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `s`. Hold and endpoints
  unchanged: `timer >= 0.4` -> 1.0, `timer <= 0` (negative timers clamp)
  -> 0.0, midpoint timer 0.2 (`f = s = 0.5`) -> 0.5 equal to legacy
  `render_toast_alpha`, while staying brighter early in the fade (timer
  0.3, `f = 0.75`, `s = 0.84375` vs legacy 0.75) and fading gently near
  expiry (timer 0.1, `f = 0.25`, `s = 0.15625` vs legacy 0.25) with zero
  velocity at the start of the fade tail and at expiry; bounded
  `0.0..=1.0`, non-decreasing as `timer` grows, finite, deterministic and
  pure. Pulse takes `base = render_toast_alpha_eased(timer)`, returns 0.0
  when `base <= 0.0`; non-finite `t` uses 0.0, otherwise
  `s = 0.5 + 0.5 * sin(t * RENDER_TOAST_PULSE_RAD_PER_S)`
  (`RENDER_TOAST_PULSE_RAD_PER_S = 6.0`) and returns
  `base * (RENDER_TOAST_PULSE_MIN + (1.0 - RENDER_TOAST_PULSE_MIN) * s)`
  (`RENDER_TOAST_PULSE_MIN = 0.78`): crest `base`, trough `base * 0.78`
  (timer 0.2 eased base 0.5: crest 0.5, trough 0.39, non-finite `t`
  midpoint 0.445), always within `base * 0.78..=base`, zero when `base` is
  zero, periodic with `TAU / 6.0`, finite, deterministic and pure. Runtime
  wiring in `update_render_toast`:
  `let alpha = render_toast_pulse_alpha_eased(toast.timer, t);` replacing
  `render_toast_pulse_alpha(toast.timer, t)`, with tint breath, slide,
  exit float/shrink, pop, hide gate (`alpha <= 0.0` -> hidden) and
  visibility unchanged. The legacy linear `render_toast_alpha` and
  `render_toast_pulse_alpha` keep their bodies/signatures unchanged and are
  marked `#[allow(dead_code)]`. Module docs, constant docs
  (`RENDER_TOAST_FADE_S`), helper docs and `update_render_toast` doc
  comment updated; tests `render_toast_eased_alpha_settles_smoothly` and
  `render_toast_eased_alpha_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing render tests unchanged; 964 tests at merge).
- **Eased audio toast fade alpha and pulse (#1017)**: `audio.rs` adds two
  documented public pure helpers right after their legacy counterparts:
  `pub fn audio_toast_alpha_eased(timer: f32) -> f32` and
  `pub fn audio_toast_pulse_alpha_eased(timer: f32, t: f32) -> f32`.
  Alpha guards return 0.0 for non-finite or non-positive `timer`;
  otherwise fade progress `f = (timer / AUDIO_TOAST_FADE_S).clamp(0.0,
  1.0)` (`AUDIO_TOAST_FADE_S = 0.4`), cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `s`. Hold and endpoints
  unchanged: `timer >= 0.4` -> 1.0, `timer <= 0` (negative timers clamp)
  -> 0.0, midpoint timer 0.2 (`f = s = 0.5`) -> 0.5 equal to legacy
  `audio_toast_alpha`, while staying brighter early in the fade (timer
  0.3, `f = 0.75`, `s = 0.84375` vs legacy 0.75) and fading gently near
  expiry (timer 0.1, `f = 0.25`, `s = 0.15625` vs legacy 0.25) with zero
  velocity at the start of the fade tail and at expiry; bounded
  `0.0..=1.0`, non-decreasing as `timer` grows, finite, deterministic and
  pure. Pulse takes `base = audio_toast_alpha_eased(timer)`, returns 0.0
  when `base <= 0.0`; non-finite `t` uses 0.0, otherwise
  `s = 0.5 + 0.5 * sin(t * AUDIO_TOAST_PULSE_RAD_PER_S)`
  (`AUDIO_TOAST_PULSE_RAD_PER_S = 6.0`) and returns
  `base * (AUDIO_TOAST_PULSE_MIN + (1.0 - AUDIO_TOAST_PULSE_MIN) * s)`
  (`AUDIO_TOAST_PULSE_MIN = 0.78`): crest `base`, trough `base * 0.78`
  (timer 0.2 eased base 0.5: crest 0.5, trough 0.39, non-finite `t`
  midpoint factor 0.89 -> 0.445), always within `base * 0.78..=base`, zero
  when `base` is zero, periodic with `TAU / 6.0`, finite, deterministic and
  pure. Runtime wiring in `update_audio_toast`:
  `let alpha = audio_toast_pulse_alpha_eased(toast.timer, t);` replacing
  `audio_toast_pulse_alpha(toast.timer, t)`, with fade/exit/slide/pop/tint,
  hide gate and hidden branch unchanged. The legacy linear
  `audio_toast_alpha` and `audio_toast_pulse_alpha` keep their
  bodies/signatures unchanged (no dead-code attribute needed). Module docs,
  constant docs (`AUDIO_TOAST_FADE_S`), helper docs and the
  `update_audio_toast` doc comment updated; tests
  `audio_toast_eased_alpha_settles_smoothly` and
  `audio_toast_eased_alpha_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing audio tests unchanged; 966 tests at merge).
- **Eased fight banner settle slide and exit float/shrink (#1018)**: `hud.rs`
  adds three documented public pure helpers right after their legacy
  counterparts: `fight_banner_slide_px_eased(timer, duration)`,
  `fight_banner_exit_px_eased(timer)` and
  `fight_banner_exit_shrink_scale_eased(timer)`. Slide: guards
  `!timer.is_finite() || !duration.is_finite() || duration <= 0.0` -> 0.0;
  otherwise `elapsed = (duration - timer).max(0.0)`,
  `t = (elapsed / FIGHT_BANNER_POP_S).clamp(0.0, 1.0)` (`0.3`),
  `rest = 1.0 - t`, returning `FIGHT_BANNER_SLIDE_PX * rest * rest` (`14.0`,
  quadratic ease-out). Equal to legacy at arm/over-armed (`timer >= duration`
  -> 14 px) and once `elapsed >= 0.3` (0 px), faster initial settle with
  zero slope at the end of the pop window and strictly inside legacy
  between: elapsed 25 / 50 / 75% of the window -> 7.875 / 3.5 / 0.875 px
  (legacy 10.5 / 7.0 / 3.5 px); bounded `0.0..=14.0`, non-increasing as
  elapsed grows, deterministic. Exit float/shrink: non-finite timer ->
  0.0 / 1.0; otherwise `remaining = timer.clamp(0.0, FIGHT_BANNER_FADE_S)`
  (`0.35`), `f = (1.0 - remaining / 0.35).clamp(0.0, 1.0)`, cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `FIGHT_BANNER_EXIT_PX * s`
  (`6.0`) and `1.0 - FIGHT_BANNER_EXIT_SHRINK_FRAC * s` (`0.10`). Hold
  timer >= 0.35 -> 0 px / 1.0; expiry timer <= 0 -> 6 px / 0.90; midpoint
  timer 0.175 -> 3.0 px / 0.95 equal legacy; timer 0.2625 -> 0.9375 px /
  0.984375 (trails legacy); timer 0.0875 -> 5.0625 px / 0.915625 (leads
  legacy); zero velocity at tail start and expiry; bounded `0.0..=6.0` /
  `0.90..=1.0`, exit non-increasing and shrink non-decreasing as timer
  grows, deterministic. Runtime wiring in `update_hud`: font size
  `fight_banner_font_size_eased(hud.fight_banner_timer, FIGHT_BANNER_S) *
  fight_banner_exit_shrink_scale_eased(hud.fight_banner_timer)`, slide
  `fight_banner_slide_px_eased(hud.fight_banner_timer, FIGHT_BANNER_S)`,
  exit `fight_banner_exit_px_eased(hud.fight_banner_timer)`, composed
  unchanged as `slide - exit` (positive Y downward); colour/pulse alpha
  (`fight_banner_color_at`), font pop, text and visibility unchanged.
  Legacy linear `fight_banner_slide_px`, `fight_banner_exit_px` and
  `fight_banner_exit_shrink_scale` keep bodies/signatures unchanged and are
  marked `#[allow(dead_code)]`. Module docs, constant docs
  (`FIGHT_BANNER_FADE_S`, `FIGHT_BANNER_SLIDE_PX`, `FIGHT_BANNER_EXIT_PX`,
  `FIGHT_BANNER_EXIT_SHRINK_FRAC`), helper docs and inline comments updated;
  tests `fight_banner_eased_slide_and_exit_settle_smoothly` and
  `fight_banner_eased_slide_and_exit_match_legacy_and_settle_faster` added
  (existing hud tests unchanged; 968 tests at merge).
- **Smoothstep-eased screenshot toast fade alpha and pulse (#1020)**:
  `screenshot_key.rs` adds two documented public pure helpers right after
  their legacy counterparts: `screenshot_toast_alpha_eased(timer: f32) ->
  f32` and `screenshot_toast_pulse_alpha_eased(timer: f32, t: f32) -> f32`.
  Alpha guards return 0.0 for non-finite or non-positive `timer`;
  otherwise fade progress `f = (timer / SCREENSHOT_TOAST_FADE_S).clamp(0.0,
  1.0)` (`SCREENSHOT_TOAST_FADE_S = 0.4`), cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `s`. Hold and endpoints
  unchanged: `timer >= 0.4` -> 1.0, `timer <= 0` (negative timers clamp)
  -> 0.0, midpoint timer 0.2 (`f = s = 0.5`) -> 0.5 equal to legacy
  `screenshot_toast_alpha`, while staying brighter early in the fade (timer
  0.3, `f = 0.75`, `s = 0.84375` vs legacy 0.75) and dimmer near expiry
  (timer 0.1, `f = 0.25`, `s = 0.15625` vs legacy 0.25) with zero velocity
  at the start of the fade tail and at expiry; bounded `0.0..=1.0`,
  non-decreasing as `timer` grows, finite, deterministic and pure. Pulse
  takes `base = screenshot_toast_alpha_eased(timer)`, returns 0.0 when
  `base <= 0.0`; non-finite `t` uses 0.0, otherwise
  `s = 0.5 + 0.5 * sin(t * SCREENSHOT_TOAST_PULSE_RAD_PER_S)`
  (`SCREENSHOT_TOAST_PULSE_RAD_PER_S = 6.0`) and returns
  `base * (SCREENSHOT_TOAST_PULSE_MIN + (1.0 - SCREENSHOT_TOAST_PULSE_MIN) * s)`
  (`SCREENSHOT_TOAST_PULSE_MIN = 0.78`): crest `base`, trough `base * 0.78`
  (timer 0.2 eased base 0.5: crest 0.5, trough 0.39, non-finite `t`
  midpoint factor 0.89 -> 0.445), always within `base * 0.78..=base`, zero
  when `base` is zero, periodic with `TAU / 6.0`, finite, deterministic and
  pure. Runtime wiring in `update_screenshot_toast`:
  `let alpha = screenshot_toast_pulse_alpha_eased(toast.timer, t);` with
  fade/exit/slide/pop/tint and hidden-branch logic unchanged. The legacy
  linear `screenshot_toast_alpha` and `screenshot_toast_pulse_alpha` keep
  their bodies/signatures unchanged and are marked `#[allow(dead_code)]`.
  Module docs, constant docs (`SCREENSHOT_TOAST_FADE_S`,
  `SCREENSHOT_TOAST_PULSE_MIN`, `SCREENSHOT_TOAST_PULSE_RAD_PER_S`),
  helper docs and `update_screenshot_toast` doc comment updated; tests
  `screenshot_toast_eased_alpha_settles_smoothly` and
  `screenshot_toast_eased_alpha_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing screenshot tests unchanged; 970 tests at merge).
- **Eased kill-feed slide-in and exit float/shrink (#1022)**: `hud.rs`
  adds three documented public pure helpers right after their legacy
  counterparts: `feed_slide_px_eased(age: f32) -> f32`,
  `feed_exit_px_eased(age: f32) -> f32` and
  `feed_exit_shrink_scale_eased(age: f32) -> f32`. Slide-in guards
  `!age.is_finite() || age >= FEED_FADE_IN_S` -> 0.0, `age <= 0.0` ->
  `FEED_SLIDE_PX` (12.0), else `t = (age / FEED_FADE_IN_S).clamp(0.0,
  1.0)` (`FEED_FADE_IN_S = 0.15`) and `rest = 1.0 - t`, returning
  `FEED_SLIDE_PX * rest * rest` (quadratic ease-out, zero slope at window
  end): 12 px at age 0 or below, 6.75 px at quarter window (age 0.0375 s,
  legacy linear `feed_slide_px` 9.0 px), 3.0 px at half (legacy 6.0 px),
  0.75 px at three quarters (legacy 3.0 px), 0 px at age >= 0.15 s; equals
  legacy at both endpoints, faster initial settle, bounded `0.0..=12.0`,
  non-increasing with age, deterministic. Exit float/shrink: non-finite
  age -> 0.0 / 1.0; otherwise `fade_start = FEED_TTL_S - FEED_FADE_S`
  (`6.0 - 1.0 = 5.0`), `f = ((age - fade_start) / FEED_FADE_S).clamp(0.0,
  1.0)` (`FEED_FADE_S = 1.0`), cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `FEED_EXIT_PX * s`
  (`FEED_EXIT_PX = 8.0`) and
  `1.0 - FEED_EXIT_SHRINK_FRAC * s` (`FEED_EXIT_SHRINK_FRAC = 0.08`).
  Hold through age 5.0 s -> 0 px / 1.0; expiry age >= 6.0 -> 8 px / 0.92;
  midpoint age 5.5 (`f = s = 0.5`) -> 4.0 px / 0.96 equal to the legacy
  linear `feed_exit_px` / `feed_exit_shrink_scale`; age 5.25 (`f = 0.25`,
  `s = 0.15625`) -> 1.25 px / 0.9875 (trails legacy 2.0 px / 0.98); age
  5.75 (`f = 0.75`, `s = 0.84375`) -> 6.75 px / 0.9325 (leads legacy
  6.0 px / 0.94); zero velocity at tail start and expiry; bounded
  `0.0..=8.0` / `0.92..=1.0`, exit non-decreasing and shrink
  non-increasing with age, deterministic. Runtime wiring in `update_hud`:
  `FontSize::Px(feed_font_size_eased(*age) * feed_exit_shrink_scale_eased(*age))`,
  `let slide = feed_slide_px_eased(*age);`,
  `let exit = feed_exit_px_eased(*age);` and
  `Val2::new(Val::Px(-(slide + exit)), Val::Px(0.0))` (negative X moves
  left of rest); colour/fade (`feed_row_color`), text, visibility and
  stacking unchanged. Legacy linear `feed_slide_px`, `feed_exit_px` and
  `feed_exit_shrink_scale` keep bodies/signatures unchanged and are marked
  `#[allow(dead_code)]` (the eased `feed_font_size_eased` arrival pop from
  #995 remains). Module docs kill-feed bullet, constant docs
  (`FEED_SLIDE_PX`, `FEED_EXIT_PX`, `FEED_EXIT_SHRINK_FRAC`,
  `FEED_FADE_S`, `FEED_FADE_IN_S`), helper docs and inline comments
  updated; tests `feed_eased_slide_and_exit_settle_smoothly` and
  `feed_eased_slide_and_exit_match_legacy_and_settle_faster` added
  (existing hud tests unchanged; 972 tests at merge).
- **Smoothstep-eased zone-wall danger blend (#1024)**: `zone_fx.rs` adds
  documented public pure `wall_danger_blend_eased(blend: f32) -> f32` right
  after `wall_danger_blend_step`: non-finite `blend` -> 0.0; else
  `b = blend.clamp(0.0, 1.0)` and returns cubic smoothstep
  `b * b * (3.0 - 2.0 * b)`. Exact endpoints/clamping (0.0 or negative ->
  0.0, 1.0 or above -> 1.0), monotone non-decreasing, bounded `0.0..=1.0`,
  finite, deterministic, symmetric about 0.5 (`eased(0.25) = 0.15625`,
  `eased(0.5) = 0.5` equal to identity, `eased(0.75) = 0.84375`), below the
  raw blend for `0 < b < 0.5` and above it for `0.5 < b < 1`, with zero
  slope at neutral and at full danger so the tint and pulse-strength
  crossfade eases in and out instead of stepping linearly. `update_zone_wall`
  steps the raw `Local<f32>` blend linearly as before via
  `*blend = wall_danger_blend_step(*blend, outside, dt);`
  (`ZONE_WALL_DANGER_FADE_PER_S` 4.0/s, step timing and target unchanged),
  then computes `let danger = wall_danger_blend_eased(*blend);` and passes
  `danger` to both `wall_shimmer_alpha_blend(time.elapsed_secs(), danger)`
  and `wall_base_color_flash_breath(danger, alpha, flash,
  time.elapsed_secs())`. Hidden-wall handling, height breath, flash timers,
  transform writes and material change checks are untouched; the legacy
  linear helpers (`wall_danger_blend_step`, `wall_tint_rgb_blend`,
  `wall_tint_breath_scale`, `wall_shimmer_alpha_blend`,
  `wall_base_color_flash_breath`, ...) keep bodies/signatures unchanged.
  Module docs, `update_zone_wall` doc and inline comment updated; tests
  `wall_danger_blend_eased_smoothsteps_and_guards` and
  `wall_danger_blend_eased_matches_identity_at_ends_and_smoothsteps_interior`
  added (existing zone_fx tests unchanged; 974 tests at merge).
- **Smoothstep-eased reload-flash fade alpha (#1026)**: `hud.rs` adds four
  documented public pure helpers right after their legacy counterparts:
  `reload_flash_alpha_eased(timer: f32) -> f32`,
  `reload_flash_color_eased(timer: f32) -> Color`,
  `reload_flash_alpha_for_eased(timer: f32, weapon_id: &str) -> f32` and
  `reload_flash_color_for_eased(timer: f32, weapon_id: &str) -> Color`.
  `reload_flash_alpha_eased`: non-finite or non-positive `timer` -> 0.0;
  else `f = (timer / RELOAD_COMPLETE_FLASH_S).clamp(0.0, 1.0)` with
  `RELOAD_COMPLETE_FLASH_S = 0.18` s and the cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`. Hold and endpoints unchanged (timer >=
  0.18 -> 1.0, timer <= 0 or non-finite -> 0.0), midpoint preserved
  (`timer = 0.09`, `f = 0.5` -> 0.5 equal to legacy `reload_flash_alpha`),
  stays brighter early in the decay (`timer = 0.135`, `f = 0.75` -> 0.84375
  vs legacy 0.75) and eases gently to zero near expiry (`timer = 0.045`,
  `f = 0.25` -> 0.15625 vs legacy 0.25); bounded `0.0..=1.0`,
  non-decreasing in `timer`, finite/deterministic/pure with zero slope at
  expiry and at full flash. `reload_flash_color_eased` keeps
  `RELOAD_BAR_DONE_COLOR` RGB with alpha
  `done.alpha * reload_flash_alpha_eased(timer)`.
  `reload_flash_alpha_for_eased` delegates exactly to
  `reload_flash_alpha_eased` when `reload_flash_duration_scale(weapon_id)
  == 1.0` (rifle/unknown/empty); otherwise non-finite or non-positive
  timers -> 0.0 and finite timers map `f = (timer /
  reload_flash_duration_for(weapon_id)).clamp(0.0, 1.0)` through the same
  smoothstep (per-weapon durations: sniper 0.225 s, shotgun 0.207 s, lmg
  0.198 s, smg 0.153 s, rifle/unknown/empty 0.18 s; half-window -> 0.5,
  three-quarter window -> 0.84375, quarter window -> 0.15625 for every
  id; bounded `0.0..=1.0`, non-decreasing in `timer`, deterministic).
  `reload_flash_color_for_eased` delegates to `reload_flash_color_eased` at
  scale 1.0, otherwise `RELOAD_BAR_DONE_COLOR` RGB with alpha
  `done.alpha * reload_flash_alpha_for_eased(timer, weapon_id)`.
  `update_reload_bar` computes `let flash =
  reload_flash_alpha_for_eased(flash_timer, weapon_id);` (driving
  `show = visible || flash > 0.0` and progress) and uses
  `reload_flash_color_for_eased(flash_timer, weapon_id)` for flash-only
  frames; widths, visible-branch colours, timer arming/decay and
  visibility untouched. Legacy linear `reload_flash_alpha`,
  `reload_flash_color`, `reload_flash_alpha_for` and
  `reload_flash_color_for` keep bodies/signatures unchanged and are marked
  `#[allow(dead_code)]` as compatibility/test curves. Module docs,
  `RELOAD_COMPLETE_FLASH_S` docs, helper docs, `update_reload_bar` doc and
  inline comments updated; tests `reload_flash_eased_alpha_settles_smoothly`
  and
  `reload_flash_eased_alpha_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing hud tests unchanged; 976 tests at merge).
- **Smoothstep-eased hit-flinch and landing-dip impact ramps (#1028)**:
  `game.rs` adds two documented public pure helpers right after their
  legacy counterparts: `hit_flinch_kick_eased(prev_hp: f32, now_hp: f32,
  max_hp: f32) -> f32` and `landing_dip_scale_eased(prev_vy: f32) -> f32`.
  `hit_flinch_kick_eased`: `0.0` when any input is non-finite, `max_hp <=
  0.0` or `now_hp >= prev_hp`; else `frac = ((prev_hp - now_hp) /
  max_hp).max(0.0)`, `t = (frac / HIT_FLINCH_FULL_FRAC).clamp(0.0, 1.0)`
  with `HIT_FLINCH_FULL_FRAC = 0.25`, cubic smoothstep `s = t * t * (3.0 -
  2.0 * t)` and returns `HIT_FLINCH_MIN_KICK + (1.0 -
  HIT_FLINCH_MIN_KICK) * s` with `HIT_FLINCH_MIN_KICK = 0.35`. Endpoints
  and midpoint unchanged (0.0 for no drop; 0.35 minimum baseline; 0.675 at
  12.5% lost, `t = 0.5`, `s = 0.5`, equal to legacy
  `hit_flinch_kick`; 1.0 at or past 25% max health lost, e.g. 100 -> 75 on
  max 100), while small chips soften (6.25% lost, `t = 0.25`, `s =
  0.15625` -> 0.4515625 vs legacy 0.5125) and big hits ramp sooner
  (18.75% lost, `t = 0.75`, `s = 0.84375` -> 0.8984375 vs legacy 0.8375);
  bounded `0.0..=1.0` (0.0 for no drop, otherwise `0.35..=1.0`),
  non-decreasing in lost health fraction, zero slope at `t = 0` and
  `t = 1`, finite/deterministic/pure.
  `landing_dip_scale_eased`: non-finite `prev_vy` or `prev_vy >
  LAND_DIP_MIN_VY` (`-4.0` m/s) -> 0.0; else `t = ((LAND_DIP_MIN_VY -
  prev_vy) / (LAND_DIP_MIN_VY - LAND_DIP_FULL_VY)).clamp(0.0, 1.0)` with
  `LAND_DIP_FULL_VY = -12.0` m/s, cubic smoothstep `s = t * t * (3.0 - 2.0
  * t)` returned. Thresholds/endpoints unchanged (0.0 at -4.0 m/s or
  gentler including upward motion; 1.0 at -12.0 m/s or harder), midpoint
  preserved (-8.0 m/s, `t = 0.5` -> 0.5 equal to legacy
  `landing_dip_scale`), gentle impacts soften (-6.0 m/s, `t = 0.25` ->
  0.15625 vs legacy 0.25) and hard impacts ramp sooner (-10.0 m/s, `t =
  0.75` -> 0.84375 vs legacy 0.75); bounded `0.0..=1.0`, non-increasing as
  `prev_vy` rises (non-decreasing as descent speed increases), zero slope
  at both thresholds, finite/deterministic/pure. Wired into the ack
  health-drop handler inside the unchanged `if health_damage_drop(prev_hp,
  local.state.health)` gate as `local.hit_flinch =
  hit_flinch_kick_eased(prev_hp, local.state.health,
  world.cfg.max_health)` and into the landing system as `local.land_dip =
  landing_dip_scale_eased(local.prev_vy)`; decay calls
  (`hit_flinch_decay_for`, `land_dip_decay_for`), `landing_dip_offset`,
  viewmodel offsets, thresholds, gates and all other logic untouched.
  Legacy linear `hit_flinch_kick` and `landing_dip_scale` keep
  bodies/signatures unchanged and are marked `#[allow(dead_code)]` as
  compatibility/test curves. Module docs, constant docs, helper docs and
  inline comments updated; tests `impact_ramps_eased_settle_smoothly` and
  `impact_ramps_eased_match_legacy_at_ends_and_soften_chips` added
  (existing game tests unchanged; 978 tests at merge).
- **Smoothstep-eased death-screen fade-in (#1030)**: `hud.rs` adds three
  documented public pure helpers right after their legacy counterparts:
  `death_fade_alpha_eased(elapsed: f32) -> f32`,
  `death_color_eased(elapsed: f32) -> Color` and
  `death_text_color_at_eased(elapsed: f32, t: f32) -> Color`.
  `death_fade_alpha_eased`: non-finite or non-positive elapsed -> 0.0;
  else `f = (elapsed / DEATH_FADE_S).clamp(0.0, 1.0)` with
  `DEATH_FADE_S = 0.45` and cubic smoothstep `s = f * f * (3.0 - 2.0 *
  f)`. Hold/endpoints unchanged (elapsed >= 0.45 -> 1.0; death/non-finite
  -> 0.0), midpoint preserved (0.225 s, `f = 0.5` -> 0.5 equal to legacy
  `death_fade_alpha`), gentle ease-in (0.1125 s, `f = 0.25` -> 0.15625 vs
  legacy 0.25, dimmer early) and soft settle (0.3375 s, `f = 0.75` ->
  0.84375 vs legacy 0.75, brighter late); bounded `0.0..=1.0`,
  non-decreasing in elapsed, zero slope at death and at full opacity,
  finite/deterministic/pure. `death_color_eased` returns `DEATH_TEXT_RGB`
  `[1.0, 0.25, 0.2]` at `death_fade_alpha_eased(elapsed)` opacity (same
  hue, eased alpha). `death_text_color_at_eased`: non-finite elapsed or t
  returns `death_color_eased(elapsed)` exactly (no pulse); otherwise
  `base = death_color_eased(elapsed).to_srgba()`, `s = 0.5 + 0.5 *
  sin(t * DEATH_TEXT_BREATH_RAD_PER_S)` (3.2 rad/s),
  `k = DEATH_TEXT_BREATH_PULL * s` (0.35), each sRGB channel of base
  lerped toward `DEATH_TEXT_TINT_CREST_RGB` `[1.0, 0.52, 0.42]` by k, and
  alpha `base.alpha * (DEATH_TEXT_BREATH_MIN_ALPHA + (1.0 -
  DEATH_TEXT_BREATH_MIN_ALPHA) * s)` (min 0.84); at full fade it equals
  legacy `death_text_color_at` exactly and its RGB matches legacy at any
  (elapsed, t) (only the envelope alpha differs), alpha bounded
  `[base_alpha * 0.84, base_alpha]`, periodic with `TAU / 3.2`,
  deterministic. Runtime wiring: `update_hud` sets `c.0 =
  death_text_color_at_eased(hud.death_fade_timer, t);` and `spawn_hud`
  seeds the death text with `death_color_eased(DEATH_FADE_S)`; the eased
  font-size pop, slide-up, breathing scale and alive reset are untouched.
  Legacy linear `death_fade_alpha`, `death_color` and
  `death_text_color_at` keep bodies/signatures unchanged and are marked
  `#[allow(dead_code)]` as compatibility/test curves. Module docs, death
  bullet, `DEATH_FADE_S` / `DEATH_TEXT_RGB` docs, helper docs and inline
  comments updated; tests `death_eased_fade_settles_smoothly` and
  `death_eased_fade_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing hud tests unchanged; 980 tests at merge).
- **Eased particle spawn scale pops (#1032)**: `vfx.rs` adds five
  documented public pure helpers right after their legacy counterparts:
  `spark_spawn_pop_eased(age)`, `casing_spawn_pop_eased(age)`,
  `chip_spawn_pop_eased(age)`, `dust_spawn_pop_eased(age)` and
  `muzzle_smoke_spawn_pop_eased(age)`. Each returns 1.0 for non-finite `age`
  or `age >= S`, `1.0 + AMP` for `age <= 0.0`, and otherwise
  `t = (age / S).clamp(0.0, 1.0)`, `rest = 1.0 - t`, returning `1.0 + AMP *
  rest * rest`: a quadratic ease-out settle with zero slope at the window
  end, a faster initial settle than the legacy linear curve, equal at the
  endpoints and bounded between 1.0 and legacy inside the window. Constants:
  spark S 0.06 / AMP 0.35 (peak 1.35), casing 0.07 / 0.22 (1.22), chip 0.05
  / 0.28 (1.28), dust 0.06 / 0.25 (1.25), muzzle smoke 0.05 / 0.20 (1.20).
  Interior values at quarter / half / three-quarter window: spark 1.196875
  / 1.0875 / 1.021875 (legacy 1.2625 / 1.175 / 1.0875), casing 1.12375 /
  1.055 / 1.01375 (1.165 / 1.11 / 1.055), chip 1.1575 / 1.07 / 1.0175
  (1.21 / 1.14 / 1.07), dust 1.140625 / 1.0625 / 1.015625 (1.1875 / 1.125
  / 1.0625), muzzle smoke 1.1125 / 1.05 / 1.0125 (1.15 / 1.10 / 1.05);
  bounded `1.0..=1.0 + AMP`, non-increasing as age grows, finite,
  deterministic/pure. `update_vfx`'s particle loop now calls the five eased
  helpers in the exhaustive six-variant `spawn_pop` match (`Spark`,
  `Casing`, `ImpactChip | DeathChip`, `Dust`, `MuzzleSmoke`); shrink/swell
  curves, fade, tumble, gravity/drag, transforms, pooling and emission are
  unchanged (the decal spawn pop already used `decal_spawn_pop_eased`).
  Legacy linear `spark_spawn_pop`, `casing_spawn_pop`, `chip_spawn_pop`,
  `dust_spawn_pop` and `muzzle_smoke_spawn_pop` keep bodies/signatures
  unchanged and are marked `#[allow(dead_code)]` as compatibility/test
  curves. Module docs, `ParticleKind` docs, constant docs, helper docs,
  `update_vfx` comments and inline comments updated; tests
  `particle_spawn_pops_eased_settle_smoothly` and
  `particle_spawn_pops_eased_match_legacy_and_settle_faster` added
  (existing vfx tests unchanged; 982 tests at merge).
- **Cubic smoothstep kill-feed fade alpha and row colour (#1034)**: `hud.rs`
  adds three documented public pure helpers right after their legacy
  counterparts: `feed_fade_alpha_eased(age, ttl)`,
  `feed_fade_in_alpha_eased(age)` and `feed_row_color_eased(kind, age)`.
  `feed_fade_alpha_eased` returns 0.0 when `age` or `ttl` is non-finite or
  `ttl <= 0`, else `start = (ttl - FEED_FADE_S).max(0.0)` and 1.0 while
  `age <= start`, otherwise `t = ((age - start) / (ttl - start)).clamp(0.0,
  1.0)`, cubic smoothstep `s = t * t * (3.0 - 2.0 * t)`, returning `1.0 - s`:
  zero velocity at tail start and expiry, linear midpoint preserved. With
  `FEED_TTL_S = 6.0` / `FEED_FADE_S = 1.0` opaque through 5.0 s, 0.5 at 5.5 s
  (equal legacy), 0.84375 at 5.25 s (legacy 0.75), 0.15625 at 5.75 s (legacy
  0.25), 0.0 at 6.0 s and older; a short ttl of 0.5 s gives 1.0 at 0.0,
  0.84375 at 0.125, 0.5 at 0.25, 0.15625 at 0.375, 0.0 at 0.5.
  `feed_fade_in_alpha_eased` guards identical to legacy (non-finite or
  non-positive age -> 0.0), else `f = (age / FEED_FADE_IN_S).clamp(0.0, 1.0)`,
  cubic smoothstep `s = f * f * (3.0 - 2.0 * f)`: 0 at 0, 0.15625 at 0.0375 s
  (legacy 0.25), 0.5 at 0.075 s (equal legacy), 0.84375 at 0.1125 s (legacy
  0.75), 1.0 from `FEED_FADE_IN_S = 0.15` s on, zero slope at both ends.
  Both alphas bounded `0.0..=1.0`, monotone (fade non-increasing, intro
  non-decreasing), deterministic/pure. `feed_row_color_eased` keeps
  `feed_color(kind)` RGB hue exactly and sets alpha to
  `feed_fade_alpha_eased(age, FEED_TTL_S) * feed_fade_in_alpha_eased(age)`
  (0.0 at age 0, eases over the first 0.15 s, opaque 0.15..=5.0 s, then falls
  to 0.0 at/after 6.0 s and for non-finite age). `update_hud` writes the
  pooled rows' colour via `color.0 = feed_row_color_eased(*kind, *age);`;
  arrival pop/slide and exit slide/shrink/font/transform/visibility logic
  unchanged. Legacy linear `feed_fade_alpha`, `feed_fade_in_alpha` and
  `feed_row_color` keep bodies/signatures unchanged and are marked
  `#[allow(dead_code)]` as compatibility/test curves. Module docs kill-feed
  bullet, `FEED_FADE_S` / `FEED_FADE_IN_S` docs, helper docs and inline
  comments updated; tests `feed_eased_fade_alpha_and_row_color_settle_smoothly`
  and
  `feed_eased_fade_alpha_and_row_color_match_legacy_and_smoothstep_interior`
  added (existing hud tests unchanged; 984 tests at merge).
- **Cubic smoothstep ambience/music ducking gain (#1035)**: `audio.rs` adds
  one documented public pure helper `duck_gain_eased(loud_recent) -> f32`
  right after the legacy linear `duck_gain`: `loud = if
  loud_recent.is_finite() { loud_recent.clamp(0.0, 1.0) } else { 0.0 }`,
  cubic smoothstep `s = loud * loud * (3.0 - 2.0 * loud)`, returning
  `1.0 - 0.75 * s`. Endpoints and guards are unchanged: non-finite input or
  values at/below 0 -> 1.0, values at/above 1 -> 0.25; the 0.5 midpoint is
  preserved (`s = 0.5` -> 0.625 equal to legacy `duck_gain`), moderate noise
  ducks less (`0.25`, `s = 0.15625` -> 0.8828125 vs legacy 0.8125) while
  loud events duck deeper (`0.75`, `s = 0.84375` -> 0.3671875 vs legacy
  0.4375), with zero slope at silence and full loudness. Bounded
  `0.25..=1.0`, non-increasing as `loud_recent` grows, finite,
  deterministic/pure. Runtime `SpatialVoiceManager::current_duck` and
  `SpatialVoiceManager::process` (ambience/music bus) call
  `duck_gain_eased(self.loud_recent)`; `stats.duck_gain` reports the eased
  `current_duck()`; `DUCK_TAU_S = 0.8`, `decay_loud` and `loud_recent` decay
  logic stay unchanged. Legacy linear `duck_gain` keeps its body/signature
  unchanged and its docs note it is kept for compatibility/tests (no
  `#[allow(dead_code)]` attribute in the merged code). Module and helper docs
  updated; tests `duck_gain_eased_settles_smoothly` and
  `duck_gain_eased_matches_legacy_at_ends_and_smoothsteps_interior` added
  (existing audio tests unchanged; 986 tests at merge).
- **Cubic smoothstep nameplate distance-fade alpha (#1037)**: `hud.rs` adds
  one documented public pure helper `nameplate_far_alpha_eased(dist: f32) ->
  f32` right after the legacy linear `nameplate_far_alpha`: non-finite `dist`
  or `dist <= NAMEPLATE_FADE_NEAR_M` (40 m) -> 1.0; otherwise `t = ((dist -
  NAMEPLATE_FADE_NEAR_M) / (NAMEPLATE_MAX_DIST_M - NAMEPLATE_FADE_NEAR_M))`
  clamped `0.0..=1.0` (80 m far end), cubic smoothstep `s = t * t * (3.0 -
  2.0 * t)`, returning `1.0 + (NAMEPLATE_FAR_MIN_ALPHA - 1.0) * s` (i.e.
  `1.0 - 0.45 * s`; 0.55 floor at/beyond 80 m). Endpoints/guards match
  legacy (non-finite -> 1.0, at/inside 40 m -> 1.0, at/beyond 80 m -> 0.55,
  60 m midpoint -> 0.775 equal legacy), while holding brighter early (50 m,
  `t = 0.25`, `s = 0.15625` -> 0.9296875 vs legacy 0.8875) and receding
  sooner late (70 m, `t = 0.75`, `s = 0.84375` -> 0.6203125 vs legacy
  0.6625), with zero slope at the 40 m and 80 m thresholds. Bounded
  `0.55..=1.0`, non-increasing as `dist` grows, finite, deterministic/pure.
  Runtime `update_nameplates` calls `nameplate_far_alpha_eased(c.dist)`
  inside `nameplate_with_alpha(nameplate_color_at(hp_frac, t), ...)`; LOD
  bucketing, visibility, LOS, cache, colour pulse and text stay unchanged.
  Legacy linear `nameplate_far_alpha` keeps its body/signature unchanged and
  is marked `#[allow(dead_code)]` as a compatibility/test curve. Constant
  docs (`NAMEPLATE_MAX_DIST_M`, `NAMEPLATE_FADE_NEAR_M`,
  `NAMEPLATE_FAR_MIN_ALPHA`), module docs nameplate bullets, helper docs
  and `update_nameplates` docs updated; tests
  `nameplate_far_alpha_eased_settles_smoothly` and
  `nameplate_far_alpha_eased_matches_legacy_and_smoothsteps_interior` added
  (existing hud tests unchanged; 988 tests at merge).
- **Cubic smoothstep landing-dust size ramp (#1039)**: `vfx.rs` adds one
  documented public pure helper `landing_dust_scale_eased(prev_vy: f32) ->
  f32` right after the legacy linear `landing_dust_scale`: non-finite
  `prev_vy` or `prev_vy > LANDING_DUST_MIN_VY` (-4.0) -> neutral 1.0
  (matching `landing_dust_count`'s zero-dust gate); otherwise `speed =
  (-prev_vy).min(LANDING_DUST_FULL_SPEED_MPS)` (12.0), `lo =
  -LANDING_DUST_MIN_VY` (4.0), `t = ((speed - lo) / (12.0 -
  lo)).clamp(0.0, 1.0)`, cubic smoothstep `s = t * t * (3.0 - 2.0 * t)`,
  returning `LANDING_DUST_MIN_SCALE` (0.85) + `(LANDING_DUST_MAX_SCALE`
  (1.45) - 0.85) * s. Endpoints and midpoint match legacy `landing_dust_scale`
  (-4 m/s -> 0.85, -8 m/s -> 1.15, -12 m/s and -40 m/s -> 1.45), gentle
  landings stay near the small size (-5 m/s -> 0.87578125 vs legacy 0.925;
  -6 m/s -> 0.94375 vs legacy 1.0) while hard falls bloom to the full size
  late (-10 m/s -> 1.35625 vs legacy 1.3), with zero slope at both the -4
  and -12 m/s thresholds. Bounded 0.85..=1.45 for real landings,
  non-decreasing as the fall gets harder, finite, deterministic and pure.
  Runtime wiring in `game.rs`: local landing edge calls
  `dust_puff_scaled(..., landing_dust_scale_eased(local.prev_vy))` and remote
  landings call `dust_puff_scaled(..., landing_dust_scale_eased(prev_vy))`;
  landing dust counts, emit positions, footstep dust, camera dip
  (`landing_dip_scale_eased`) and all other logic stay unchanged. Legacy
  linear `landing_dust_scale` keeps its body/signature unchanged and is
  marked `#[allow(dead_code)]` as a compatibility/test curve. Module docs,
  constant docs (`LANDING_DUST_MIN_VY`, `LANDING_DUST_FULL_SPEED_MPS`,
  `LANDING_DUST_MIN_SCALE`, `LANDING_DUST_MAX_SCALE`), helper docs and
  `game.rs` docs/comments updated; tests
  `landing_dust_scale_eased_settles_smoothly` and
  `landing_dust_scale_eased_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing vfx/game tests unchanged; 990 tests at merge).
- **Cubic smoothstep crosshair hit-pop decay (#1041)**: `hud.rs` adds three
  documented public pure helpers right after their legacy counterparts:
  `crosshair_hit_pop_eased(hitmarker_timer: f32) -> f32`,
  `crosshair_hit_pop_for_eased(hitmarker_timer: f32, weapon_id: &str) ->
  f32` and `crosshair_hit_pop_event_eased(hitmarker_timer: f32, weapon_id:
  &str, killed: bool) -> f32`. `crosshair_hit_pop_eased`: non-finite or
  `<= 0.0` timer -> 0.0; otherwise `f = (hitmarker_timer / CROSS_HIT_POP_S
  (0.1 s)).clamp(0.0, 1.0)`, cubic smoothstep `s = f * f * (3.0 - 2.0 *
  f)`, returning `s * CROSS_HIT_POP_PX` (5.0). Hold/clamp at and beyond
  0.1 s unchanged (5.0 px), 0.0 at expiry; midpoint parity (0.05 s, f = 0.5,
  s = 0.5 -> 2.5 px equal legacy), stays wider early (0.075 s, f = 0.75,
  s = 0.84375 -> 4.21875 px vs legacy 3.75 px) and settles more gently
  near expiry (0.025 s, f = 0.25, s = 0.15625 -> 0.78125 px vs legacy
  1.25 px); bounded 0.0..=5.0, non-decreasing in `hitmarker_timer`, zero
  slope at full/hit confirm and at expiry, finite and deterministic.
  `crosshair_hit_pop_for_eased` =
  `crosshair_hit_pop_eased(hitmarker_timer) *
  crosshair_hit_pop_weapon_scale(weapon_id)` (sniper 1.25, shotgun 1.15,
  lmg 1.1, smg 0.85, rifle and unknown/empty 1.0; full sniper 6.25 px, smg
  4.25 px). `crosshair_hit_pop_event_eased`: `killed == false` delegates
  exactly to `crosshair_hit_pop_for_eased`; `killed == true` multiplies by
  `HIT_KILL_POP_BOOST` (1.25), keeping kill peaks unchanged (rifle 6.25 px,
  sniper 7.8125 px, smg 5.3125 px; max sniper kill 8.125 px). Runtime
  `update_hud` computes `hit_pop =
  crosshair_hit_pop_event_eased(local.hitmarker_timer, &local.weapon.id,
  local.last_hit_killed)` and adds it to `crosshair_gap_for(...)`, clamped
  to `CROSS_CAP_PX + crosshair_hit_pop_cap_for(&local.weapon.id,
  local.last_hit_killed)`; `crosshair_hit_pop_cap_for`, colour logic,
  crosshair spread and all other logic stay untouched. Legacy linear
  `crosshair_hit_pop`, `crosshair_hit_pop_for` and `crosshair_hit_pop_event`
  keep their bodies/signatures unchanged and are marked
  `#[allow(dead_code)]` as compatibility/test curves. Module docs
  crosshair/hitmarker bullet and `update_hud` inline comment updated; tests
  `crosshair_hit_pop_eased_settles_smoothly` and
  `crosshair_hit_pop_eased_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing hud tests unchanged; 992 tests at merge).
- **Cubic smoothstep camera offset display-weight easing (#1043)**:
  `game.rs` adds three documented public pure helpers right after their
  related decay helpers: `cam_punch_weight_eased(punch: f32) -> f32`,
  `hit_flinch_weight_eased(flinch: f32) -> f32` and
  `land_dip_weight_eased(dip: f32) -> f32`. Each maps non-finite weights to
  0.0; otherwise clamps the weight to 0.0..=1.0 (`p` / `f` / `d`) and
  applies cubic smoothstep `w * w * (3.0 - 2.0 * w)`. Guards, endpoints and
  midpoint are preserved (non-finite or `<= 0.0` -> 0.0, 0.5 -> 0.5,
  `>= 1.0` -> 1.0), with quarter weight 0.15625 and three-quarter weight
  0.84375, bounded 0.0..=1.0, non-decreasing, finite, deterministic, pure,
  and zero slope at rest and full weight. Raw `local.cam_punch`,
  `local.hit_flinch` and `local.land_dip` weights still decay linearly per
  frame through unchanged `cam_punch_decay` (7.5/s base scaled per weapon by
  `cam_punch_recovery_scale`), `hit_flinch_decay_for` (6.0/s base scaled by
  `hit_flinch_recovery_scale`) and `land_dip_decay_for` (6.5/s base scaled
  by `land_dip_recovery_scale`); only the display weights are eased.
  `update_camera` computes `punch_w = cam_punch_weight_eased(local.cam_punch)`,
  `flinch_w = hit_flinch_weight_eased(local.hit_flinch)` and
  `dip_w = land_dip_weight_eased(local.land_dip)`, using `dip_w` for
  `landing_dip_offset(dip_w)` in the eye offset and `punch_w` / `flinch_w`
  for `camera_punch_pitch(punch_w)`, `camera_punch_roll(punch_w)`,
  `hit_flinch_pitch(flinch_w)` and `hit_flinch_roll(flinch_w)` in the
  camera rotation; `update_viewmodel` uses
  `viewmodel_landing_offset(land_dip_weight_eased(local.land_dip),
  &local.weapon.id)`. Composed offsets at quarter/three-quarter weights:
  punch pitch 0.0021875 rad, punch roll 0.0050625 rad, flinch pitch
  -0.001875 rad, flinch roll 0.00675 rad, camera dip 0.0109375 m /
  0.0590625 m, sniper viewmodel extra 0.014765625 m at 0.75 and smg
  -0.001640625 m at 0.25. Legacy linear mapping helpers
  (`camera_punch_pitch`, `camera_punch_roll`, `hit_flinch_pitch`,
  `hit_flinch_roll`, `landing_dip_offset`, `viewmodel_landing_offset`),
  decay helpers and their constants (`CAM_PUNCH_PITCH_RAD = 0.014`,
  `CAM_PUNCH_ROLL_RAD = 0.006`, `HIT_FLINCH_PITCH_RAD = 0.012`,
  `HIT_FLINCH_ROLL_RAD = 0.008`, `LAND_DIP_MAX_M = 0.07`,
  `viewmodel_landing_scale` sniper 1.25, lmg 1.15, shotgun 1.1, smg 0.85,
  rifle/unknown/empty 1.0) keep their bodies/signatures unchanged and
  remain runtime-used with eased weights; bob, slide roll, strafe lean and
  FOV stay unchanged. Module docs, struct field docs, helper docs and
  inline comments updated; tests
  `camera_offset_weights_eased_settle_smoothly` and
  `camera_offset_weights_eased_match_legacy_and_smoothstep_offsets` added
  (existing game tests unchanged; 994 tests at merge).
- **Cubic smoothstep HUD flash display-weight easing (#1044)**: `hud.rs`
  adds one documented public pure helper `hud_flash_weight_eased(weight:
  f32) -> f32` near the vignette/flash helpers: non-finite `weight` -> 0.0
  exactly; otherwise `w = weight.clamp(0.0, 1.0)` and cubic smoothstep
  `w * w * (3.0 - 2.0 * w)`. Guards, endpoints and midpoint are preserved
  (non-finite or `<= 0.0` -> 0.0, `0.5` -> 0.5, `>= 1.0` -> 1.0), with
  quarter weight 0.15625 and three-quarter weight 0.84375, bounded
  0.0..=1.0, non-decreasing, finite, deterministic, pure, and zero slope at
  rest and full flash. Raw `HudState.flash` / `HudState.shield_flash` are
  still armed by `hit_flash` and decay linearly per frame at
  `SHIELD_FLASH_DECAY_PER_S` (2.5/s); only the display weights are eased.
  `update_hud` computes `hp_flash = hud_flash_weight_eased(hud.flash)` and
  `sh_flash = hud_flash_weight_eased(hud.shield_flash)` and passes them to
  unchanged `vignette_rgba(hp_frac, hp_flash, sh_flash, t)`,
  `health_fill_color_at(hp_frac, hp_flash, t)`,
  `shield_fill_color_at(sh_frac, sh_flash, t)` and
  `health_line_color_at(hp_frac, hp_flash, t)`. The fill/line tint-pulse
  thresholds (`SHIELD_FLASH_TINT_MIN` = 0.05, `HEALTH_FLASH_TINT_MIN` =
  0.05) now compare against the eased display weight, so raw flash 0.1
  eases to ~0.028 below the shield threshold and the fill falls back to
  its resting colour as the weight settles. Legacy pure helpers
  (`vignette_alpha`, `vignette_red_tint`, `vignette_rgba`,
  `shield_fill_color`, `shield_fill_color_at`, `shield_flash_tint_at`,
  `health_fill_color`, `health_fill_color_at`, `health_flash_tint_at`,
  `health_line_color_at`) keep their bodies/signatures unchanged. Module
  docs, flash/field docs and comments updated; tests
  `hud_flash_weight_eased_settles_smoothly` and
  `hud_flash_weight_eased_matches_legacy_and_smoothsteps_flash_display`
  added (existing hud tests unchanged; 996 tests at merge).
- **Cubic smoothstep HUD banner fade-alpha easing (#1046)**: `hud.rs` adds
  nine documented public pure helpers right after their legacy counterparts:
  `zone_banner_alpha_eased(timer, duration)`,
  `zone_banner_pulse_alpha_eased(timer, duration, t)`,
  `zone_banner_color_at_eased(timer, duration, t)`,
  `equip_toast_alpha_eased(timer, duration)`,
  `equip_toast_pulse_alpha_eased(timer, duration, t)`,
  `equip_toast_pulse_alpha_for_eased(timer, duration, t, weapon_id)`,
  `fight_banner_alpha_eased(timer, duration)`,
  `fight_banner_pulse_alpha_eased(timer, duration, t)` and
  `fight_banner_color_at_eased(timer, duration, t)`. Each eased fade
  envelope keeps the legacy guards (non-finite timer or duration, or
  timer <= 0 or duration <= 0 -> 0.0), then computes
  `fade = (timer / FADE_S).clamp(0.0, 1.0)`,
  `cap = (duration / FADE_S).clamp(0.0, 1.0)`, `f = fade.min(cap)` and
  cubic smoothstep `f * f * (3.0 - 2.0 * f)` (equivalently the minimum of
  the smoothstepped fade and cap) with each banner's own fade window:
  `ZONE_BANNER_FADE_S = 0.6` (with `ZONE_BANNER_S = 2.5`,
  `ZONE_BANNER_PULSE_MIN = 0.78`, `ZONE_BANNER_PULSE_RAD_PER_S = 6.0`),
  `EQUIP_TOAST_FADE_S = 0.5` (with `EQUIP_TOAST_S = 1.8`,
  `EQUIP_TOAST_PULSE_MIN = 0.78`, `EQUIP_TOAST_PULSE_RAD_PER_S = 6.0`) and
  `FIGHT_BANNER_FADE_S = 0.35` (with `FIGHT_BANNER_S = 0.9`,
  `FIGHT_BANNER_PULSE_MIN = 0.78`, `FIGHT_BANNER_PULSE_RAD_PER_S = 8.0`).
  Hold and endpoints are preserved (1.0 while timer >= the fade window for
  normal durations, 0.0 at timer 0), the midpoint equals legacy
  (timer 0.75 / 0.6 s of the window -> 0.5), the early tail stays brighter
  (0.75 of the window -> 0.84375 vs legacy 0.75) and the late tail dims
  gently to zero (0.25 of the window -> 0.15625 vs legacy 0.25), with zero
  velocity at the start and expiry of the tail; short durations are capped
  by the smoothstepped cap (duration = 0.3 * fade window -> 0.216 at
  timer >= duration vs legacy 0.3, and 0.06075 at half that short lifetime);
  bounded 0.0..=1.0, non-decreasing in timer, finite, deterministic and
  pure. Each eased pulse takes `base = alpha_eased(timer, duration)`,
  returns 0.0 when base <= 0.0, treats non-finite `t` as 0.0,
  `s = 0.5 + 0.5 * sin(tt * PULSE_RAD_PER_S)` and returns
  `base * (PULSE_MIN + (1.0 - PULSE_MIN) * s)` (crest equals base, trough
  base * 0.78, midpoint factor 0.89; at base 0.5: crest 0.5, trough 0.39,
  non-finite `t` 0.445; periodic with `TAU / rate`, zero when base is zero).
  `equip_toast_pulse_alpha_for_eased` delegates bit-exactly to
  `equip_toast_pulse_alpha_eased` when `equip_toast_pulse_rate_scale` is
  1.0 (rifle/unknown/empty) and otherwise breathes at
  `equip_toast_pulse_rate_for(weapon_id)` (base 6.0 rad/s; sniper 4.8,
  shotgun 5.1, lmg 5.4, smg 7.8) with the same breathing factor. The eased
  colour wrappers compose the unchanged `zone_banner_tint_at(t)` /
  `fight_banner_tint_at(t)` RGB with the eased pulse alphas; `update_hud`
  wires `color.0 = zone_banner_color_at_eased(hud.zone_banner_timer,
  ZONE_BANNER_S, t);`, `equip_toast_color_at(&local.weapon.id,
  equip_toast_pulse_alpha_for_eased(hud.equip_toast_timer, EQUIP_TOAST_S,
  t, &local.weapon.id), t)` and `color.0 =
  fight_banner_color_at_eased(hud.fight_banner_timer, FIGHT_BANNER_S, t);`.
  Legacy linear helpers (`zone_banner_alpha`, `zone_banner_pulse_alpha`,
  `zone_banner_color_at`, `equip_toast_alpha`,
  `equip_toast_pulse_alpha`, `equip_toast_pulse_alpha_for`,
  `fight_banner_alpha`, `fight_banner_pulse_alpha`,
  `fight_banner_color_at`) keep their bodies/signatures unchanged and are
  marked `#[allow(dead_code)]` as compatibility/test curves;
  `equip_toast_color_at` is unchanged and still runtime-used. Font
  pop/slide/exit/shrink, visibility, text and tint logic stay unchanged.
  Module docs, inline comment blocks, constant docs and helper docs
  updated; tests `banner_fade_alphas_eased_settle_smoothly` and
  `banner_fade_alphas_eased_match_legacy_at_ends_and_smoothstep_interior`
  added (existing hud tests unchanged; 998 tests at merge).
- **Cubic cumulative particle tumble-angle decay easing (#1048)**: `vfx.rs`
  adds five documented pure guarded public helpers right after their legacy
  counterparts: `casing_tumble_angle_scale_eased(t01: f32) -> f32`,
  `muzzle_smoke_tumble_angle_scale_eased(t01: f32) -> f32`,
  `chip_tumble_angle_scale_eased(t01: f32) -> f32`,
  `hit_pop_tumble_angle_scale_eased(t01: f32) -> f32` and
  `dust_tumble_angle_scale_eased(t01: f32) -> f32`. Each returns 1.0 for
  non-finite `t01`; otherwise `t = t01.clamp(0.0, 1.0)` and it returns
  `1.0 - D * t * t * (2.0 - t)` (ease-in `t^2 * (2 - t)`) with its own
  decay constant: `CASING_TUMBLE_DECAY = 0.35`,
  `MUZZLE_SMOKE_TUMBLE_DECAY = 0.45`, `CHIP_TUMBLE_DECAY = 0.4`,
  `HIT_POP_TUMBLE_DECAY = 0.35`, `DUST_TUMBLE_DECAY = 0.45`. The multiplier
  scales the cumulative rotation `spin * age`; differentiating
  `t * (1 - D * t^2 * (2 - t))` gives the instantaneous angular rate factor
  `1 - 2 * D * (3 t^2 - 2 t^3) = 1 - 2D * smoothstep(t)`: it starts at 1.0x
  with zero rate slope at spawn, passes through `1 - D` at the midpoint
  (same as the legacy linear midpoint rate), and ends at the same residual
  `1 - 2D` with zero rate slope at expiry (casing/hit-pop 0.3x, muzzle
  smoke/dust 0.1x, chip 0.2x; always positive so the tumble never reverses).
  Cumulative endpoints match legacy (`1.0` at t = 0, `1 - D` at t = 1) so
  end orientations are unchanged, and the eased multiplier stays at or above
  the legacy linear curve inside the window (holds spin speed early, sheds
  more late). Sample values with `g(t) = t^2 * (2 - t)` (0.25 -> 0.109375,
  0.5 -> 0.375, 0.75 -> 0.703125, 1 -> 1): casing/hit-pop 0.96171875 /
  0.86875 / 0.75390625 / 0.65 (legacy 0.9125 / 0.825 / 0.7375 / 0.65),
  muzzle smoke/dust 0.95078125 / 0.83125 / 0.68359375 / 0.55 (legacy 0.8875
  / 0.775 / 0.6625 / 0.55), chip 0.95625 / 0.85 / 0.71875 / 0.6 (legacy 0.9
  / 0.8 / 0.7 / 0.6). Guards/clamps: non-finite -> 1.0, `t01 <= 0` -> 1.0,
  `t01 >= 1` -> `1 - D`; bounded `[1 - D, 1.0]` (casing/hit-pop [0.65, 1.0],
  muzzle smoke/dust [0.55, 1.0], chip [0.6, 1.0]), non-increasing in `t01`,
  finite, deterministic and pure. Wired in `update_vfx`: the `tumble_age`
  match arms call `casing_tumble_angle_scale_eased(p.age / p.life)`,
  `muzzle_smoke_tumble_angle_scale_eased(p.age / p.life)`,
  `chip_tumble_angle_scale_eased(p.age / p.life)` and
  `dust_tumble_angle_scale_eased(p.age / p.life)` (chips for
  `ParticleKind::ImpactChip | ParticleKind::DeathChip`, dust before
  `_ => p.age`), and the hit-pop rotation block uses
  `let angle_t = t * hit_pop_tumble_angle_scale_eased(t);`; the
  `Quat::from_euler` rotation formula, eased spawn pops, scale and
  visibility are unchanged. Legacy linear `casing_tumble_angle_scale`,
  `muzzle_smoke_tumble_angle_scale`, `chip_tumble_angle_scale`,
  `hit_pop_tumble_angle_scale` and `dust_tumble_angle_scale` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]` as
  compatibility/test curves. Module docs, particle-kind docs, constant docs,
  helper docs and runtime comments updated; tests
  `particle_tumble_angle_scales_eased_settle_smoothly` and
  `particle_tumble_angle_scales_eased_match_legacy_at_ends_and_ease_spin_rate`
  added (existing vfx tests unchanged; 1000 tests at merge).
- **Cubic smoothstep viewmodel recoil and dry-fire display weights (#1050)**:
  `game.rs` adds two documented pure guarded public helpers:
  `viewmodel_recoil_weight_eased(recoil: f32) -> f32` and
  `dry_fire_weight_eased(kick: f32) -> f32`. Recoil: non-finite -> 0.0;
  otherwise `r = recoil.clamp(0.0, 1.5)` and for `r <= 1.0` it returns
  cubic smoothstep `r * r * (3.0 - 2.0 * r)` with zero slope at rest and at
  1.0, while `r > 1.0` returns `r` unchanged so the linear excess preserves
  the heavy-weapon peak amplitudes (sniper 1.35, shotgun 1.25); values
  `0.25` -> 0.15625, `0.5` -> 0.5, `0.75` -> 0.84375, `1.0` -> 1.0, `1.25`
  -> 1.25, `1.35` -> 1.35, `1.5` -> 1.5, inputs above 1.5 clamp to 1.5;
  bounded 0.0..=1.5, non-decreasing, finite, deterministic, pure. Dry fire:
  non-finite -> 0.0; otherwise `k = kick.clamp(0.0, 1.0)` and
  `k * k * (3.0 - 2.0 * k)` (zero slope at rest and full); values `0.25` ->
  0.15625, `0.5` -> 0.5, `0.75` -> 0.84375, `1.0`/`1.5` -> 1.0; bounded
  0.0..=1.0, non-decreasing, finite, deterministic, pure. Raw stored
  `local.recoil` and `local.dry_fire_kick` weights still decay linearly per
  frame through the unchanged `viewmodel_kick_decay` (`RECOIL_DECAY_PER_S =
  5.0`/s scaled by `viewmodel_kick_recovery_scale`: sniper 0.85, shotgun
  0.9, lmg 0.95, smg 1.25, rifle/unknown/empty 1.0) and
  `dry_fire_kick_decay_for` (`DRY_FIRE_KICK_DECAY_PER_S = 7.0`/s scaled by
  `dry_fire_recovery_scale`: sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25,
  rifle/unknown 1.0), set at fire via `viewmodel_kick_scale` (sniper 1.35,
  shotgun 1.25, lmg 0.8, smg 0.55, rifle 1.0) and dry fire (1.0).
  `update_viewmodel` maps only the display weights:
  `viewmodel_dry_fire_offset(dry_fire_weight_eased(local.dry_fire_kick),
  &local.weapon.id)` and
  `let recoil_w = viewmodel_recoil_weight_eased(local.recoil);` used for
  `- fwd * recoil_w * 0.06` and `+ up * recoil_w * 0.02`. Composition:
  `viewmodel_dry_fire_offset(dry_fire_weight_eased(0.25), "rifle")` =
  (0.0028125, 0.001875) m and for 0.75/sniper = (0.018984375, 0.01265625) m.
  Existing pure mapping/decay helpers (`viewmodel_kick_decay`,
  `dry_fire_kick_decay`, `dry_fire_kick_offset`, `viewmodel_dry_fire_offset`,
  etc.) keep their bodies/signatures and stay runtime-used with eased
  weights. Module, struct and helper docs updated; tests
  `viewmodel_weight_eased_settles_smoothly` and
  `viewmodel_weight_eased_matches_legacy_and_composes_offsets` added
  (existing game tests unchanged; 1002 tests at merge).
- **Cubic smoothstep crosshair spread response (#1052)**: `hud.rs` adds
  three documented public pure helpers beside their legacy counterparts:
  `crosshair_spread_weight_eased(weight: f32) -> f32` (just before
  `crosshair_gap`), `crosshair_gap_eased(speed, sprint_speed, recoil,
  muzzle_timer, airborne, reloading) -> f32` and
  `crosshair_gap_for_eased(..., weapon_id: &str) -> f32` (right after
  `crosshair_gap_for`). `crosshair_spread_weight_eased`: non-finite ->
  0.0; otherwise `w = weight.clamp(0.0, 1.0)` and cubic smoothstep
  `w * w * (3.0 - 2.0 * w)`. Guards, endpoints and midpoint are preserved
  (non-finite or `<= 0` -> 0.0, `0.5` -> 0.5, `>= 1` -> 1.0), `0.25` ->
  0.15625, `0.75` -> 0.84375; bounded 0.0..=1.0, non-decreasing, zero
  slope at rest and at full spread, finite, deterministic and pure.
  `crosshair_gap_eased` keeps the legacy `crosshair_gap` guards and
  normalisation (`move01 = speed / sprint_speed` clamped 0..=1 when both
  are finite and `sprint_speed > 0`, else 0; `recoil01 = recoil` clamped
  0..=1 when finite, else 0; `muzzle01 = (muzzle_timer /
  CROSS_MUZZLE_HOT_S (0.08 s)).clamp(0.0, 1.0)` when finite, else 0), but
  maps each continuous input through `crosshair_spread_weight_eased`
  before scaling by `CROSS_MOVE_PX` (7.0), `CROSS_RECOIL_PX` (6.0) and
  `CROSS_MUZZLE_PX` (3.0); flat `CROSS_AIR_PX` (4.0) airborne and
  `CROSS_RELOAD_PX` (8.0) reloading adds and the
  `CROSS_BASE_PX..=CROSS_CAP_PX` clamp (6.0..=26.0) are unchanged. Exact
  values: rest 6.0; quarter continuous inputs (`speed = 0.25 *
  sprint_speed`, recoil 0.25, `muzzle_timer = 0.25 * CROSS_MUZZLE_HOT_S`)
  -> `6 + 16 * 0.15625 = 8.5` vs legacy 10.0 (stays tighter near rest);
  half -> 14.0 (equals legacy); three-quarter -> `6 + 16 * 0.84375 =
  19.5` vs legacy 18.0; all-max plus air and reload clamps 26.0;
  air-only 10.0; idle reload 14.0; non-finite or negative inputs -> base
  6.0; bounded and deterministic. `crosshair_gap_for_eased` delegates
  exactly to `crosshair_gap_eased` when `crosshair_rest_scale(weapon_id)
  == 1.0` (rifle/unknown/empty), otherwise repeats the eased calculation
  with `rest = CROSS_BASE_PX * crosshair_rest_scale(weapon_id)` and
  clamps `rest..=CROSS_CAP_PX`; per-weapon rest scales unchanged (sniper
  1.2 = 7.2 px, shotgun 1.15 = 6.9 px, lmg 1.1 = 6.6 px, smg 0.85 = 5.1
  px, rifle/unknown/empty 1.0 = 6.0 px), so quarter continuous inputs sit
  at rest + 2.5 px (sniper 9.7, shotgun 9.4, lmg 9.1, smg 7.6, rifle 8.5)
  and idle reload gaps stay 15.2 / 14.0 / 13.1 px. Runtime `update_hud`
  computes `let gap = (crosshair_gap_for_eased(hs, cfg.sprint_speed,
  local.recoil, local.muzzle_timer, !local.state.grounded, local.reloading
  > 0.0, &local.weapon.id) + hit_pop).min(CROSS_CAP_PX +
  crosshair_hit_pop_cap_for(&local.weapon.id, local.last_hit_killed));`,
  preserving the additive `hit_pop` composition from
  `crosshair_hit_pop_event_eased` and the scaled cap clamp. Legacy
  `crosshair_gap` and `crosshair_gap_for` keep their bodies/signatures
  unchanged and are marked `#[allow(dead_code)]` as compatibility/test
  curves; `crosshair_rest_scale` stays runtime-used. Module docs and the
  crosshair comment block updated; tests
  `crosshair_spread_weight_eased_settles_smoothly` and
  `crosshair_spread_eased_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing hud tests unchanged; 1004 tests at merge).
- **Cubic smoothstep low-health vignette depth (#1053)**: `hud.rs` adds
  documented public pure `low_health_depth_eased(hp_frac: f32) -> f32`
  just before `vignette_alpha`: non-finite, `<= 0` or `>= LOW_HP_FRAC`
  (0.30) -> 0.0 exactly; otherwise `d = 1.0 - (hp_frac /
  LOW_HP_FRAC).clamp(0.0, 1.0)` and cubic smoothstep `d * d * (3.0 - 2.0 *
  d)`. Zero slope at both ends: `0.75 * LOW_HP_FRAC` (d = 0.25) -> 0.15625,
  `0.5 * LOW_HP_FRAC` -> 0.5 (midpoint preserved), `0.25 * LOW_HP_FRAC`
  (d = 0.75) -> 0.84375, near threshold `0.99 * LOW_HP_FRAC` -> at most
  1e-3, near death `0.01 * LOW_HP_FRAC` -> at least 0.999; bounded
  0.0..=1.0, non-increasing as `hp_frac` rises over the alive low-HP
  range, finite, deterministic and pure (the dead/exact-zero guard still
  returns 0.0 while near-zero alive approaches ~1.0, an intentional
  discontinuity at death). Private `vignette_alpha_eased(hp_frac, flash,
  t)` right after `vignette_alpha` has the same shape/guards (`flash_a =
  flash.clamp(0.0, 1.0) * 0.35`), but inside `hp_frac < LOW_HP_FRAC &&
  hp_frac > 0.0` uses `depth = low_health_depth_eased(hp_frac)` in `low_a
  = (0.10 + 0.22 * depth) * (0.75 + 0.25 * (t * 5.0).sin())`; else
  `low_a = 0.0` so the 0.10 floor never applies outside the low-HP range;
  returns `flash_a.max(low_a).clamp(0.0, 0.5)`. Public
  `vignette_red_tint_eased(hp_frac, flash, t) -> [f32; 3]` right after
  `vignette_red_tint` keeps identical sanitisation (non-finite hp -> 1.0,
  flash -> 0.0, t -> 0.0; clamp 0..=1), pulse `0.5 + 0.5 * sin(t * 5.0)`,
  flash-dominance weight `pulse * ((low_a - flash_a) / low_a).clamp(0.0,
  1.0)` and the `VIGNETTE_RED_RGB` -> `VIGNETTE_LOW_PULSE_RGB` lerp, but
  takes depth from `low_health_depth_eased`; non-finite/outside-range
  behaviour equals legacy. Private `vignette_rgba_eased(hp_frac, hp_flash,
  shield_flash, t) -> [f32; 4]` right after `vignette_rgba` keeps identical
  sanitisation and red-vs-blue dominance (`blue_a = (shield_flash *
  VIGNETTE_SHIELD_ALPHA).clamp(0.0, 0.5)` unchanged) using
  `vignette_alpha_eased` / `vignette_red_tint_eased`. At the `t = PI / 10`
  pulse crest (`sin(5t) = 1`, pulse factor 0.75 + 0.25 = 1.0): `hp_frac =
  0.25 * LOW_HP_FRAC` -> eased depth 0.84375, `low_a = 0.10 + 0.22 *
  0.84375 = 0.285625` vs legacy linear depth 0.75 -> 0.265; `hp_frac =
  0.75 * LOW_HP_FRAC` -> depth 0.15625, `low_a = 0.134375` vs legacy 0.155;
  midpoint `0.5 * LOW_HP_FRAC` equals legacy (depth 0.5, `low_a = 0.21`),
  as do outside-range/non-finite inputs and the shield-blue-dominant
  branch. Runtime `update_hud` calls `vignette_rgba_eased(hp_frac, hp_flash,
  sh_flash, t)` with `hp_flash` / `sh_flash` still from
  `hud_flash_weight_eased(hud.flash)` /
  `hud_flash_weight_eased(hud.shield_flash)`. Legacy `vignette_alpha`,
  `vignette_red_tint` and `vignette_rgba` keep their bodies/signatures
  unchanged and are marked `#[allow(dead_code)]` as compatibility/test
  curves. Inline comment, module docs, `LOW_HP_FRAC` docs and helper docs
  updated; tests `low_health_depth_eased_settles_smoothly` and
  `vignette_eased_low_hp_depth_matches_legacy_and_smoothsteps` added (2
  tests; merged after #1052, main carries 1006 total).
- **Cubic smoothstep eased ghost-bar damage-trail drain (#1055)**:
  `hud.rs` adds documented public pure helpers beside `GhostBar`:
  `ghost_drain_remaining_eased(progress: f32) -> f32` and
  `ghost_drain_value_eased(from: f32, target: f32, progress: f32) -> f32`.
  `ghost_drain_remaining_eased`: non-finite progress -> 0.0 (safe
  fully-drained fallback); otherwise `p = progress.clamp(0.0, 1.0)`,
  `r = 1.0 - p`, returning cubic smoothstep `r * r * (3.0 - 2.0 * r)`
  (equivalent to `1.0 - p * p * (3.0 - 2.0 * p)`). Values: `<= 0.0` ->
  1.0, `0.25` -> 0.84375, `0.5` -> 0.5 (midpoint preserved), `0.75` ->
  0.15625, `>= 1.0` -> 0.0; bounded 0.0..=1.0, non-increasing, zero slope
  at drain start and when settling, finite, deterministic and pure.
  `ghost_drain_value_eased` sanitises `target` (non-finite -> 0.0 early,
  else clamp 0..=1) then `from` (non-finite -> `target`, else clamp
  0..=1), returns `target` when `from <= target` (heal/catch-up),
  otherwise `target + (from - target) *
  ghost_drain_remaining_eased(progress)`; values for `from = 1.0`,
  `target = 0.5`: `0.0` -> 1.0, `0.25` -> 0.921875, `0.5` -> 0.75,
  `0.75` -> 0.578125, `1.0` -> 0.5; to zero: 0.84375 / 0.5 / 0.15625;
  equal/raised targets -> target; NaN target -> 0.0; NaN from -> target;
  negative progress clamps to `from`, >= 1 or non-finite progress gives
  `target`; bounded `target..=from`, non-increasing, finite,
  deterministic and pure. `GhostBar` gains `drain_from` (default 1.0) and
  `drain_progress` (default 0.0) beside `value`/`last_target`/`delay_left`;
  `step(target, dt)` sanitises target (finite -> clamp 0..=1, non-finite
  -> `last_target`) and dt (finite and > 0 else 0), on a damage drop
  re-arms `delay_left = GHOST_DELAY_S` (0.6 s) and re-anchors `drain_from
  = value` / `drain_progress = 0.0` so mid-drain drops hold continuously
  with no jump, snaps `value = target` (and resets anchor/progress/delay)
  when `target >= value` (heal/regen), else decrements the hold and once
  expired advances raw linear `drain_progress` at `GHOST_DRAIN_PER_S /
  span` per second over the gap `span = drain_from - target` and sets
  `value = ghost_drain_value_eased(drain_from, target, drain_progress)`
  (clamped 0..=1; zero-span fallback settles on target); partial heals
  keep the anchor and recompute toward the new target, and total drain
  duration still matches the legacy `GHOST_DRAIN_PER_S` (0.35 value/s)
  rate (midpoint parity, higher early, faster settle in the tail).
  Runtime call sites and `.value` bar width reads are unchanged
  (`update_hud` steps `hud.ghost` / `hud.shield_ghost` and reads their
  `.value`); module docs, constant docs, `HudState` field docs, `GhostBar`
  docs and the inline comment updated; legacy `ghost_holds_then_drains`
  and `shield_ghost_bar_mirrors_health_ghost` pass unchanged, tests
  `ghost_drain_eased_settles_smoothly` and
  `ghost_bar_eased_drain_holds_and_smoothsteps` added (existing hud tests
  unchanged; 1008 tests at merge).
- **Cubic smoothstep eased camera bob and strafe bank curves (#1057)**:
  `game.rs` adds documented public pure helpers
  `camera_bob_weight_eased(speed, sprint_speed)` (non-finite
  speed/sprint_speed or `sprint_speed <= 0.0` -> 0.0; else
  `s = (speed.max(0.0) / sprint_speed).clamp(0.0, 1.0)` and cubic
  smoothstep `s * s * (3.0 - 2.0 * s)`; `speed <= 0` -> 0.0, `speed >=
  sprint_speed` -> 1.0; `0.25 * sprint` -> 0.15625, `0.5 * sprint` -> 0.5,
  `0.75 * sprint` -> 0.84375, `0.01 * sprint` -> ~0.000298, `0.99 *
  sprint` -> ~0.999702; bounded 0.0..=1.0, non-decreasing, zero slope at
  rest and full sprint, finite/deterministic/pure),
  `camera_bob_offset_eased(bob_phase, speed, sprint_speed, alive)` (same
  guards as legacy: not alive, non-finite phase/speed/sprint_speed, or
  `sprint_speed <= 0.0` -> exactly 0.0; else `(bob_phase * 2.0).sin() *
  CAMERA_BOB_AMP_M * camera_bob_weight_eased(speed, sprint_speed)`,
  `CAMERA_BOB_AMP_M = 0.008`, bounded `-0.008..=+0.008`; at peak phase
  `FRAC_PI_4` (`sin(2*phase) = 1`) quarter sprint -> `0.00125` vs legacy
  `0.002`, half -> `0.004` equal to legacy, three-quarter -> `0.00675` vs
  legacy `0.006`, full or above -> `0.008` equal to legacy, trough
  `3*FRAC_PI_4` negated), and `strafe_lean_target_eased(lateral_speed)`
  (non-finite -> 0.0; else `r = (lateral_speed / STRAFE_REF_SPEED_MPS
  (5.0)).clamp(-1.0, 1.0)`, `a = |r|`, returns odd-symmetric `r * a *
  (3.0 - 2.0 * a) * STRAFE_ROLL_RAD (0.02)` with no `signum()` so zero is
  exact; `0.0` -> 0.0, `+-1.25 m/s` (`r = +-0.25`) -> `+-0.003125`,
  `+-2.5` -> `+-0.01`, `+-3.75` (`r = +-0.75`) -> `+-0.016875`, `+-5.0`
  and beyond -> `+-0.02`; bounded `+-STRAFE_ROLL_RAD`, non-decreasing, zero
  slope at zero speed and the clamp ends, finite/deterministic/pure).
  `update_camera` now evaluates `let bob = camera_bob_offset_eased(
  local.bob_phase, hspeed, world.cfg.sprint_speed, local.state.alive)`
  feeding `+ Vec3::Y * bob` on the shared eye and
  `strafe_lean_target_eased(lateral)` inside the unchanged alive guard /
  `strafe_lean_step_for(local.strafe_lean, lean_target, dt,
  &local.weapon.id)` per-weapon smoothing; roll application, constants and
  the alive guard stay unchanged. Legacy linear `camera_bob_offset` and
  `strafe_lean_target` keep their bodies/signatures unchanged and are
  marked `#[allow(dead_code)]` as compatibility/test curves. Module docs,
  constant/field docs (`CAMERA_BOB_AMP_M`, `STRAFE_REF_SPEED_MPS`,
  `LocalPlayer::strafe_lean`, `LocalPlayer::bob_phase`) and the
  `update_camera` comment updated; tests
  `camera_motion_weight_eased_settles_smoothly` and
  `camera_motion_eased_matches_legacy_and_smoothsteps_interior` added
  (existing legacy tests unchanged; 1010 tests at merge: 1008 baseline + 2).
- **Cubic smoothstep eased viewmodel walk-bob amplitude (#1059)**:
  `game.rs` adds documented public pure helpers
  `viewmodel_bob_weight_eased(speed)` right before the legacy
  `viewmodel_bob_offsets`: non-finite `speed` -> 0.0; else
  `s = (speed.max(0.0) / 7.0).clamp(0.0, 1.0)` and cubic smoothstep
  `s * s * (3.0 - 2.0 * s)` (non-finite or `speed <= 0` -> 0.0, `speed >=
  7.0 m/s` -> 1.0; `1.75 m/s` -> `0.15625`, `3.5` -> `0.5`, `5.25` ->
  `0.84375`, `0.07` -> ~0.000298 (<= 1e-3), `6.93` -> ~0.999702 (>= 0.999);
  bounded 0.0..=1.0, non-decreasing, zero slope in speed at rest and at/above
  7.0 m/s, finite/deterministic/pure), and
  `viewmodel_bob_offsets_eased(bob_phase, speed, weapon_id)` right after the
  legacy mirror: non-finite `bob_phase` -> `(0.0, 0.0)`, `amt =
  viewmodel_bob_weight_eased(speed)`, `scale = viewmodel_bob_scale(weapon_id)`
  (unchanged: sniper 0.75, lmg 0.85, shotgun 0.9, smg 1.15,
  rifle/unknown/empty 1.0), returning `(sin(bob_phase) * 0.008 * amt * scale,
  sin(bob_phase * 2.0) * 0.012 * amt * scale)`. Guards: non-finite phase or
  speed, or `speed <= 0` -> exactly `(0.0, 0.0)`; bounded `|bob_x| <= 0.012`,
  `|bob_y| <= 0.018`; finite/deterministic/pure. Exact samples: at phase
  `FRAC_PI_2`, rifle `bob_x` is `0.00125` at 1.75 m/s (vs legacy `0.002`),
  `0.004` at 3.5 (equal to legacy), `0.00675` at 5.25 (vs legacy `0.006`),
  `0.008` at/above 7.0 (equal to legacy); at `FRAC_PI_4`, rifle `bob_y` is
  `0.001875` vs legacy `0.003` at 1.75, `0.006` at 3.5 (equal), `0.010125`
  vs legacy `0.009` at 5.25, `0.012` at full speed; quarter-speed `bob_x`
  per weapon at `FRAC_PI_2` is sniper `0.0009375`, lmg `0.0010625`, shotgun
  `0.001125`, smg `0.0014375`, rifle/empty/unknown `0.00125`. Runtime
  `update_viewmodel` calls
  `viewmodel_bob_offsets_eased(local.bob_phase, speed, &local.weapon.id)`
  feeding the unchanged `cam_tf.translation + right * (0.28 + bob_x) - up *
  (0.24 - bob_y) + fwd * 0.55` composition. Legacy linear
  `viewmodel_bob_offsets` keeps its body/signature unchanged and is marked
  `#[allow(dead_code)]` for compatibility/tests; module header docs and the
  `update_viewmodel` comments updated. Tests
  `viewmodel_bob_weight_eased_settles_smoothly` and
  `viewmodel_bob_offsets_eased_matches_legacy_and_smoothsteps_interior` added
  (existing legacy tests `viewmodel_bob_scale_per_weapon_and_catalog` and
  `viewmodel_bob_offsets_scale_with_weapon_and_guard` pass unchanged; 1012
  tests at merge: 1010 baseline + 2).
- **Cubic smoothstep eased reload-bar fill colour ramp (#1061)**: `hud.rs`
  adds documented public pure `reload_bar_color_weight_eased(progress)` right
  before the legacy `reload_bar_fill_color`: non-finite `progress` -> 0.0;
  else `p = progress.clamp(0.0, 1.0)` and cubic smoothstep
  `p * p * (3.0 - 2.0 * p)` (guards: non-finite or `<= 0` -> 0.0, `>= 1` ->
  1.0; `0.25` -> `0.15625`, `0.5` -> `0.5`, `0.75` -> `0.84375`, near start
  `0.01` -> ~0.000298 (`<= 1e-3`), near end `0.99` -> ~0.999702 (`>= 0.999`);
  bounded `0.0..=1.0`, non-decreasing, zero slope at empty and full reload
  progress, finite/deterministic/pure), and
  `reload_bar_fill_color_eased(progress)` right after the legacy linear
  mirror: sanitises progress exactly like legacy (non-finite -> 0.0, finite
  clamped `0..=1`), `w = reload_bar_color_weight_eased(progress)`, and
  per-channel sRGB-lerps `lo + (hi - lo) * w` from `RELOAD_BAR_COLOR`
  `(1.0, 0.78, 0.32, 0.95)` to `RELOAD_BAR_DONE_COLOR`
  `(1.0, 0.95, 0.72, 1.0)` including alpha. Endpoints (0.0, 1.0) and
  midpoint (0.5) match the legacy linear fill exactly; at progress `0.25`
  (weight `0.15625`) red `1.0`, green `0.8065625` (legacy `0.8225`), blue
  `0.3825` (legacy `0.42`), alpha `0.9578125` (legacy `0.9625`), and at
  `0.75` (weight `0.84375`) green `0.9234375` (legacy `0.9075`), blue
  `0.6575` (legacy `0.62`), alpha `0.9921875` (legacy `0.9875`) - the eased
  ramp holds the warm amber a little longer near the start and settles more
  gently into the bright pale gold near completion; non-finite progress ->
  legacy start colour, bounded per channel between the start and done
  channels, finite/deterministic/pure. `reload_bar_live_color_eased(progress,
  t)` right after the legacy linear `reload_bar_live_color` takes
  `base = reload_bar_fill_color_eased(progress).to_srgba()`, `m =
  reload_bar_breath_scale(t)` (unchanged: non-finite `t` -> 1.0; else `s =
  0.5 + 0.5 * sin(t * RELOAD_BAR_BREATH_RAD_PER_S)` at rate 5.0 rad/s and
  `1.0 - RELOAD_BAR_BREATH_AMP * (1.0 - s)` with amp 0.10, 0.90x at trough
  to 1.0x at crest, 0.95x at `t = 0`) and returns
  `Color::srgba(base.red * m, base.green * m, base.blue * m, base.alpha)`:
  non-finite `t` -> `m = 1.0` reproduces
  the eased fill colour; parity with the legacy live colour at progress 0.0,
  0.5, 1.0 for finite `t`; at progress `0.25` with `t = 0` eased green
  `0.7662344` vs legacy `0.781375` and blue `0.363375` vs legacy `0.399`
  (dimmer/warmer toward start), at `0.75` green `0.8772656` vs legacy
  `0.862125` and blue `0.624625` vs legacy `0.589` (brighter toward done),
  alpha preserved, RGB bounded `0.0..=1.0`, finite/deterministic/pure.
  Runtime `update_reload_bar` sets the fill colour via
  `reload_bar_live_color_eased(progress, time.elapsed_secs())` while
  reloading (non-flash visible frames). Legacy linear
  `reload_bar_fill_color` and `reload_bar_live_color` keep their
  bodies/signatures unchanged (the latter marked `#[allow(dead_code)]` for
  compatibility and tests). Module reload-bar bullet,
  `RELOAD_BAR_COLOR`/`RELOAD_BAR_DONE_COLOR` docs and helper docs updated;
  tests `reload_bar_color_eased_settles_smoothly` and
  `reload_bar_live_color_eased_matches_legacy_and_smoothsteps_interior`
  added (existing reload-bar and ammo-bar tests unchanged; 1014 tests at
  merge: 1012 baseline + 2).
- **Cubic smoothstep eased slide camera roll (#1063)**: `game.rs` adds
  documented public pure `slide_camera_roll_eased(tilt)` right after the
  legacy `slide_camera_roll`: non-finite `tilt` -> exactly `0.0`; else
  `t = tilt.clamp(0.0, 1.0)`, cubic smoothstep `s = t * t * (3.0 - 2.0 *
  t)` and returns `SLIDE_ROLL_RAD * s` (`SLIDE_ROLL_RAD = -0.06` rad,
  about -3.4 deg; negative rolls the view left/clockwise into the
  slide). Guards and endpoints: non-finite `[NAN, INF, NEG_INF]` -> `0.0`
  exactly, tilt <= 0 (`0.0`, `-0.5`) -> `0.0` exactly, tilt >= 1 (`1.0`,
  `2.0`) -> `-0.06` within 1e-6; exact interior values tilt `0.25` ->
  `0.15625 * -0.06 = -0.009375` (legacy linear `-0.015`), `0.5` ->
  `-0.03` (equals legacy), `0.75` -> `0.84375 * -0.06 = -0.050625`
  (legacy `-0.045`), near upright `0.01` -> ~`-1.788e-5` (magnitude <=
  `1e-3 * 0.06`), near full `0.99` -> ~`-0.059982` (>= roll - 1e-5 and
  <= roll * 0.999); bounded `SLIDE_ROLL_RAD..=0.0` (`-0.06..=0.0`),
  non-increasing in tilt (more negative as tilt rises), zero slope at
  upright and at full slide tilt, finite/deterministic/pure. Runtime
  `update_camera` adds `+ slide_camera_roll_eased(local.slide_tilt)` to
  the shared roll (`camera_punch_roll(punch_w) +
  slide_camera_roll_eased(local.slide_tilt) + local.strafe_lean +
  hit_flinch_roll(flinch_w)`); the raw slide tilt smoothing via
  `slide_tilt_target(move_state)` / `slide_tilt_step_for` stays unchanged.
  Legacy linear `slide_camera_roll` keeps its body/signature unchanged
  (non-finite -> `0.0`, else `tilt.clamp(0.0, 1.0) * SLIDE_ROLL_RAD`) and
  is marked `#[allow(dead_code)]` as a compatibility/test curve. Module
  docs, `SLIDE_ROLL_RAD` and `LocalPlayer::slide_tilt` field docs and the
  `update_camera` comment updated; tests
  `slide_camera_roll_eased_settles_smoothly` and
  `slide_camera_roll_eased_matches_legacy_and_smoothsteps_interior` added
  (existing legacy tests unchanged; 1016 tests at merge: 1014 baseline +
  2).
- **Cubic smoothstep eased viewmodel sprint-pose display weight (#1065)**:
  `game.rs` adds documented public pure
  `viewmodel_sprint_weight_eased(weight)` right before the legacy
  `viewmodel_sprint_pose`: non-finite `weight` -> exactly `0.0`; else
  `w = weight.clamp(0.0, 1.0)` and cubic smoothstep `w * w * (3.0 - 2.0 *
  w)`. Guards and endpoints: non-finite or `weight <= 0` -> `0.0` exactly;
  `0.25` -> `0.15625`, `0.5` -> `0.5`, `0.75` -> `0.84375`, `weight >= 1.0`
  -> `1.0`; near rest `0.01` -> ~`0.000298` (<= 1e-3), near full `0.99` ->
  ~`0.999702` (>= 0.999); bounded `0.0..=1.0`, non-decreasing, zero slope
  at rest and at full sprint, finite/deterministic/pure. Legacy linear
  `viewmodel_sprint_pose(weight, weapon_id)` keeps its body/signature
  unchanged (non-finite -> `0.0`, else `weight.clamp(0.0, 1.0) *
  viewmodel_sprint_scale(weapon_id)`) and is marked `#[allow(dead_code)]`
  as a compatibility/test curve. Public pure
  `viewmodel_sprint_pose_eased(weight, weapon_id)` right after it:
  non-finite `weight` -> `0.0` exactly, else
  `viewmodel_sprint_weight_eased(weight) * viewmodel_sprint_scale(weapon_id)`
  with `viewmodel_sprint_scale` unchanged (sniper 1.2 deepest, lmg 1.15,
  shotgun 1.1, smg 0.85 shallowest, rifle/unknown/empty 1.0). Exact values:
  weight `0.0` -> `0.0`; `0.25` -> `0.15625 * scale` (sniper `0.1875`, lmg
  `0.1796875`, shotgun `0.171875`, smg `0.1328125`, rifle/empty/unknown
  `0.15625`); `0.5` -> `0.5 * scale`, parity with legacy (sniper `0.6`,
  lmg `0.575`, shotgun `0.55`, smg `0.425`, rifle `0.5`); `0.75` ->
  `0.84375 * scale` (sniper `1.0125`, lmg `0.9703125`, shotgun `0.928125`,
  smg `0.7171875`, rifle `0.84375`); weight >= 1.0 -> scale (sniper `1.2`,
  lmg `1.15`, shotgun `1.1`, smg `0.85`, rifle `1.0`); non-finite weight or
  <= 0 -> `0.0` exactly; bounded `0.0..=1.5`, finite/deterministic/pure.
  Raw `viewmodel.sprint_pose` smoothing via
  `sprint_pose_step_for(viewmodel.sprint_pose,
  sprint_pose_target(local.state.move_state), dt, &local.weapon.id)` stays
  unchanged; runtime `update_viewmodel` maps only the display weight via
  `let sp = viewmodel_sprint_pose_eased(viewmodel.sprint_pose,
  &local.weapon.id);` (offsets, per-weapon amplitudes and roll cant
  unchanged), and the `update_viewmodel` comment and module docs were
  updated to match. Tests `viewmodel_sprint_weight_eased_settles_smoothly`
  and `viewmodel_sprint_pose_eased_matches_legacy_and_smoothsteps_interior`
  added (existing legacy sprint-pose and smoothing tests pass unchanged;
  1018 tests at merge: 1016 baseline + 2).
- **Cubic smoothstep eased ammo-panel reload colour ramp (#1066)**:
  `hud.rs` adds documented public pure
  `ammo_bar_color_eased(reloading, reload_s, low_ammo, alive, progress, t)
  -> Color` right after the legacy linear `ammo_bar_color`: identical
  branch guards and order (`reloading.is_finite() && reloading > 0.0 &&
  reload_s.is_finite() && reload_s > 0.0`), but the active-reload branch
  returns `reload_bar_fill_color_eased(progress)` (cubic smoothstep sRGB
  ramp from `RELOAD_BAR_COLOR` `(1.0, 0.78, 0.32, 0.95)` to
  `RELOAD_BAR_DONE_COLOR` `(1.0, 0.95, 0.72, 1.0)`, zero slope at empty and
  full), so progress `0.0` -> `(1.0, 0.78, 0.32, 0.95)`, `0.25` ->
  `(1.0, 0.8065625, 0.3825, 0.9578125)` vs legacy linear `(1.0, 0.8225,
  0.42, 0.9625)`, `0.5` -> midpoint `(1.0, 0.865, 0.52, 0.975)` equal to
  legacy, `0.75` -> `(1.0, 0.9234375, 0.6575, 0.9921875)` vs legacy `(1.0,
  0.9075, 0.62, 0.9875)`, `1.0` -> `(1.0, 0.95, 0.72, 1.0)`. Otherwise
  when `low_ammo && alive` -> unchanged `ammo_bar_low_color(t)`, else idle
  `AMMO_BAR_IDLE_COLOR`; invalid/non-finite reloading or reload_s falls
  through exactly to the legacy low/idle branches; valid active reload
  wins over low/dead flags; always finite, deterministic and pure. Public
  pure `ammo_bar_color_for_eased(..., weapon_id) -> Color` right after the
  legacy `ammo_bar_color_for`: delegates exactly to `ammo_bar_color_eased`
  when `low_ammo_pulse_rate_scale(weapon_id) == 1.0` (rifle/unknown/empty),
  else identical branches with the active reload returning
  `reload_bar_fill_color_eased(progress)`, low/alive via unchanged
  `ammo_bar_low_color_for(t, weapon_id)` (per-weapon slow/fast low pulses
  unchanged: sniper 0.8, shotgun 0.85, lmg 0.9, smg 1.3, rifle/unknown/
  empty 1.0) and idle `AMMO_BAR_IDLE_COLOR`; valid active reload still
  wins over low/dead flags; invalid reload fallback and determinism
  preserved. Runtime `update_hud` wires
  `let reload_color = ammo_bar_color_for_eased(local.reloading,
  local.weapon.reload_s, low_ammo, local.state.alive, reload_frac, t,
  &local.weapon.id);`. Legacy linear `ammo_bar_color` and
  `ammo_bar_color_for` keep their bodies/signatures unchanged and are
  marked `#[allow(dead_code)]` for compatibility and tests (legacy linear
  `reload_bar_fill_color` untouched and not dead-code). Module docs,
  helper docs and `update_hud` comment updated; tests
  `ammo_bar_color_eased_uses_eased_reload_ramp_and_guards` and
  `ammo_bar_color_for_eased_matches_base_low_idle_and_per_weapon` added
  (existing ammo/reload tests pass unchanged; 1020 tests at merge: 1018
  baseline + 2).
- **Cubic smoothstep eased viewmodel look-sway target (#1069)**:
  `game.rs` adds documented public pure `sway_target_eased(dyaw, dpitch)`
  right after the legacy linear `sway_target`: non-finite on either axis ->
  exactly `(0.0, 0.0)`; else per axis `r = (delta *
  SWAY_GAIN_M_PER_RAD / SWAY_MAX_M).clamp(-1.0, 1.0)` with `delta = dyaw`
  for right and `delta = -dpitch` for up (negated: mouse up drags the gun
  down), odd-symmetric signed cubic smoothstep `r * r.abs() * (3.0 - 2.0 *
  r.abs()) * SWAY_MAX_M` (sign preserved, exactly `0.0` at zero delta, no
  `signum`). `SWAY_GAIN_M_PER_RAD = 0.25`, `SWAY_MAX_M = 0.035`, full
  deflection at `|delta| = SWAY_MAX_M / SWAY_GAIN_M_PER_RAD = 0.14` rad:
  zero delta -> `(0.0, 0.0)`; yaw quarter `0.035` rad -> right `0.00546875`
  vs legacy `0.00875`; half `0.07` rad -> `0.0175` equal to legacy;
  three-quarter `0.105` rad -> `0.02953125` vs legacy `0.02625`; full `0.14`
  rad and beyond -> `0.035` matching legacy clamp; negative yaw mirrors with
  negative right; pitch `(0.0, 0.035)` -> up `-0.00546875`, `(0.0, 0.07)` ->
  `-0.0175`, `(0.0, 0.105)` -> `-0.02953125`, `(0.0, 0.14)` and larger
  deltas -> `-0.035`, negative pitch -> positive up; `(NAN, 0.05)`, `(0.05, NAN)`,
  `(NAN, NAN)`, `(INFINITY, 0.0)`, `(0.0, NEG_INFINITY)`,
  `(NEG_INFINITY, 0.0)` -> `(0.0, 0.0)`. Zero slope at rest (at `0.01 *
  0.14` rad `|right| <= 1e-3 * 0.035`) and at the clamp (`0.99 * 0.14` rad
  gives right between `0.999 * 0.035` and `0.035 + 1e-6`), bounded per
  component `-0.035..=0.035`, right_m non-decreasing in dyaw, up_m
  non-increasing in dpitch, odd-symmetric per axis, finite, deterministic
  and pure. Runtime `update_viewmodel` wires `let (tx, ty) =
  sway_target_eased(dyaw, dpitch);` feeding unchanged
  `sway_step_for(viewmodel.sway_x, tx, dt, &local.weapon.id)` and
  `sway_step_for(viewmodel.sway_y, ty, dt, &local.weapon.id)`, with
  first-frame baseline (`sway_init`), stored state, per-weapon response
  scaling (`SWAY_RESPONSE_PER_S = 12.0`) and `viewmodel_sway_offsets`
  amplitude scaling unchanged. Legacy linear `sway_target` keeps its
  body/signature unchanged and is marked `#[allow(dead_code)]`; module docs,
  `LocalPlayer::sway_x` docs, constant docs and the `update_viewmodel`
  comment updated. Tests `sway_target_eased_settles_smoothly` and
  `sway_target_eased_matches_legacy_and_smoothsteps_interior` added (existing
  legacy `sway_target_*`, `sway_step_*` and `viewmodel_sway_offsets_*` tests
  pass unchanged; 1022 tests at merge: 1020 baseline + 2).
- **Cubic smoothstep eased CAS sharpening strength curve (#1071)**:
  `render.rs` adds documented public pure
  `cas_strength_for_render_scale_eased(render_scale: f32) -> f32` right
  after the legacy linear `cas_strength_for_render_scale`: non-finite
  `render_scale` -> exactly 0.0 (safe no-sharpening fallback instead of
  NaN); else `s = render_scale.clamp(0.5, 1.0)`, `raw = ((1.0 - s) *
  2.4).clamp(0.0, 0.85)`, `w = (raw / 0.85).clamp(0.0, 1.0)` and returns
  `0.85 * w * w * (3.0 - 2.0 * w)` (cubic smoothstep of the normalized
  legacy strength, same 0.85 cap). Properties/values: non-finite -> 0.0
  exactly; `render_scale >= 1.0` -> 0.0 exactly with zero slope at native
  (grows softly just below 1.0); saturation at `render_scale <= 1 -
  0.85 / 2.4 = 0.6458333` -> 0.85 within 1e-5 (same cap as legacy);
  midpoint normalized weight `w = 0.5` at scale `1.0 - 0.425 / 2.4 =
  0.8229167` -> 0.425 equal to legacy; quarter weight `w = 0.25` at scale
  `1.0 - 0.2125 / 2.4 = 0.9114583` -> `0.85 * 0.15625 = 0.1328125` vs
  legacy linear 0.2125; three-quarter weight `w = 0.75` at scale `1.0 -
  0.6375 / 2.4 = 0.734375` -> `0.85 * 0.84375 = 0.7171875` vs legacy
  0.6375; canonical points: scale 0.70 -> ~0.7964 vs legacy 0.72 (stronger
  compensation at aggressive downscale), scale 0.85 -> ~0.3283 vs legacy
  0.36 (slightly gentler moderate sharpening), scale 0.95 -> ~0.046 vs
  legacy 0.12 (near-native zero-slope suppression), scale 0.99 -> > 0.0
  and <= 0.01, scale 1.0 -> 0.0 equal to legacy, scale 0.5 -> 0.85 equal
  to legacy. Bounded 0.0..=0.85, continuous, non-increasing in
  `render_scale`, finite, deterministic and pure. Runtime wiring: F4 CAS
  toggle info log formats
  `cas_strength_for_render_scale_eased(settings.render_scale)` in `"CAS
  sharpening -> {} (strength {:.2} at render_scale {:.2})"`, and
  `apply_quality_to_cameras` uses `let cas_strength =
  cas_strength_for_render_scale_eased(settings.render_scale);` with the
  unchanged `let cas_effective = settings.cas_enabled && cas_strength >
  0.0;` and downstream CAS application; still F4 opt-in default off, so
  Low's default frame cost is unchanged. Legacy linear
  `cas_strength_for_render_scale` keeps its body/signature unchanged
  (`((1.0 - render_scale.clamp(0.5, 1.0)) * 2.4).clamp(0.0, 0.85)`, 0.70
  -> 0.72, 0.85 -> 0.36, 1.00 -> 0.0) and is marked `#[allow(dead_code)]`
  for compatibility and tests; module docs and both helper docs updated.
  Tests `cas_strength_eased_settles_smoothly` and
  `cas_strength_eased_matches_legacy_and_smoothsteps_near_native` added
  (existing `cas_strength_tied_to_render_scale` passes unchanged; 1024
  tests at merge: 1022 baseline + 2).
- **Cubic smoothstep eased idle-sway movement fade (#1074)**:
  `game.rs` adds documented public pure `idle_sway_weight_eased(moving_amt)
  -> f32` after the `IDLE_SWAY_*` constants: non-finite `moving_amt` ->
  `0.0` (treated as fully moving, matching legacy guard); else `moving =
  moving_amt.clamp(0.0, 1.0)`, `remaining = 1.0 - moving`, returns
  `remaining * remaining * (3.0 - 2.0 * remaining)` (display fade factor
  1.0 at standstill, 0.0 at full movement). Values: non-finite -> 0.0;
  moving <= 0 (`0.0`, `-3.0`) -> 1.0; `0.25` -> `0.84375` vs legacy linear
  `0.75`; `0.5` -> `0.5` equal to legacy; `0.75` -> `0.15625` vs legacy
  `0.25`; moving >= 1 (`1.0`, `2.0`, `99.0`) -> 0.0; `0.01` -> ~`0.999702`
  >= 0.999, `0.99` -> ~`0.000298` <= 1e-3; bounded `0.0..=1.0`,
  non-increasing, zero slope at standstill and full movement,
  deterministic/pure. Public pure `idle_sway_eased(t, moving_amt) -> (f32,
  f32)` right after legacy `idle_sway`: non-finite `t` -> `(0.0, 0.0)`;
  `scale = idle_sway_weight_eased(moving_amt)`;
  `right_m = sin(t * IDLE_SWAY_RATE_X) * IDLE_SWAY_AMP_M * scale`, `up_m =
  sin(t * IDLE_SWAY_RATE_Y) * IDLE_SWAY_AMP_M * IDLE_SWAY_UP_FACTOR *
  scale` (constants unchanged: rates 1.3 / 1.9 rad/s, `IDLE_SWAY_AMP_M =
  0.004` m, `IDLE_SWAY_UP_FACTOR = 0.6`); exactly zero at `t == 0.0`, at
  `moving_amt >= 1.0` and for non-finite `t`/`moving_amt`; bounded
  `|right| <= 0.004`, `|up| <= 0.0024`; matches legacy `idle_sway` at
  movement `0.0`, `0.5`, `1.0`; moving `0.25` equals `0.84375` of the
  standstill amplitude and `0.75` equals `0.15625`. Public pure
  `viewmodel_idle_sway_eased(t, moving_amt, weapon_id)` multiplies
  `idle_sway_eased(t, moving_amt)` componentwise by `viewmodel_idle_scale`
  (unchanged: sniper 0.75, lmg 0.85, shotgun 0.9, smg 1.15,
  rifle/unknown/empty 1.0). Public pure `viewmodel_idle_sway_for_eased(t,
  moving_amt, weapon_id)` right after legacy `viewmodel_idle_sway_for`: when
  `viewmodel_idle_rate_scale(weapon_id) == 1.0` delegates exactly to
  `viewmodel_idle_sway_eased`; else evaluates
  `idle_sway_eased(t * viewmodel_idle_rate_scale(weapon_id), moving_amt)`
  times `viewmodel_idle_scale(weapon_id)` (rate scales unchanged: sniper
  0.8, shotgun 0.85, lmg 0.9, smg 1.3, rifle/unknown/empty 1.0). Runtime
  `update_viewmodel` wires `let (idle_r, idle_u) =
  viewmodel_idle_sway_for_eased(time.elapsed_secs(), bob_amt,
  &local.weapon.id);` with raw `bob_amt = (speed / 7.0).clamp(0.0, 1.0)`
  unchanged (walk bob uses its own eased weight); module docs, constant
  docs and `update_viewmodel` comment updated. Legacy `idle_sway`,
  `viewmodel_idle_sway` and `viewmodel_idle_sway_for` keep bodies/signatures
  unchanged and are marked `#[allow(dead_code)]` with legacy-comment notes.
  Tests `idle_sway_weight_eased_settles_smoothly` and
  `viewmodel_idle_sway_eased_matches_legacy_and_smoothsteps_interior` added
  (existing idle-sway tests pass unchanged; 1026 tests at merge: 1024
  baseline + 2).
- **Cubic smoothstep eased decal spawn-twist residual (#1073)**:
  `vfx.rs` adds documented public pure `decal_spawn_spin_eased(age) -> f32`
  right after legacy `decal_spawn_spin`: non-finite `age` or `age >=
  DECAL_SPAWN_POP_S` (0.08) -> exactly `0.0`; `age <= 0.0` -> exactly
  `DECAL_SPAWN_SPIN_AMP_RAD` (0.55 rad, ~31.5 deg); else `t = (age /
  0.08).clamp(0.0, 1.0)`, `s = t * t * (3.0 - 2.0 * t)`, returns `0.55 *
  (1.0 - s)` (residual in-plane twist offset, holds near full briefly then
  settles softly to rest with zero angular slope at placement and window
  end, in sync with `decal_spawn_pop_eased`). Values: age <= 0 (`0.0`,
  `-0.05`) -> 0.55; `0.02` (t=0.25) -> `0.55 * 0.84375 = 0.4640625` vs
  legacy quadratic `0.55 * 0.5625 = 0.309375`; `0.04` (t=0.5) -> `0.55 *
  0.5 = 0.275` vs legacy `0.1375`; `0.06` (t=0.75) -> `0.55 * 0.15625 =
  0.0859375` vs legacy `0.034375`; age >= 0.08 (`0.08`, `0.12`) and
  non-finite (`NAN`, `INF`, `NEG_INF`) -> 0.0 exactly; `0.0008` (t=0.01) >=
  `0.999 * 0.55` and <= `0.55 + 1e-6`, `0.0792` (t=0.99) <= `1e-3 * 0.55`
  and >= 0.0; eased >= legacy everywhere inside the window (above by >=
  0.01 at t = 0.25, 0.5, 0.75); bounded `0.0..=0.55`, non-increasing as age
  grows, deterministic/pure. Runtime wiring: decal update loop
  `tf.rotation = d.base_rot *
  Quat::from_rotation_y(decal_spawn_spin_eased(d.age));` (scale pop still
  `decal_spawn_pop_eased`), and `place_decal` `tf.rotation = rotation *
  Quat::from_rotation_y(decal_spawn_spin_eased(0.0));` (same initial full
  twist). Legacy quadratic `decal_spawn_spin(age)` keeps its body/signature
  unchanged and is marked `#[allow(dead_code)]`; module docs,
  `DECAL_SPAWN_SPIN_AMP_RAD` docs, `Decal` struct docs and `place_decal`
  docs updated. Tests `decal_spawn_spin_eased_settles_smoothly` and
  `decal_spawn_spin_eased_matches_legacy_and_smoothsteps_interior` added
  (existing `decal_spawn_spin_twirls_and_guards` and decal composition tests
  pass unchanged; 1026 tests at merge: 1024 baseline at 7115f16 + 2; main
  1028 total after #1074 and #1073).
- **Cubic smoothstep time-warped hit-pop scale curve (#1076)**: `vfx.rs`
  adds documented public pure `hit_pop_scale_eased(killed: bool, t: f32) ->
  f32` right after legacy linear `hit_pop_scale`. Guards/clamp match legacy:
  non-finite `t` -> `0.0`, finite `t` clamped to `0.0..=1.0`; then the
  normalized age is warped through the cubic smoothstep `s = t * t * (3.0 -
  2.0 * t)` and fed to the same expand-and-shrink envelope
  `hit_pop_base_scale(killed) * (0.3 + 1.1 * s) * (1.0 - s * s).max(0.05)`,
  with `hit_pop_base_scale` unchanged (killed 1.0, non-killed 0.55). Because
  `s(t)` has zero slope at both ends, the diamond grows in gently from
  `base * 0.3` with no velocity jump at placement, peaks near mid-life and
  settles sooner into the 0.05 floor near expiry. Values (`base` = 1.0
  killed / 0.55 non-killed): non-finite or `t <= 0` -> `base * 0.3` (0.3 /
  0.165); `t = 0.25` -> `base * 0.460355` (0.460355 / 0.253195) vs legacy
  `base * 0.5390625` (0.5390625 / 0.296484); `t = 0.5` -> `base * 0.6375`
  (0.6375 / 0.350625), equal to legacy (midpoint preserved); `t = 0.75` ->
  `base * 0.353806` (~0.353806 / ~0.194593) vs legacy `base * 0.4921875`
  (0.4921875 / 0.270703); `t >= 1` -> `base * 0.07` (0.07 / 0.0385), equal
  to legacy; near start `t = 0.01` within `base * 0.3` and `base * 0.3 +
  1e-3 * base`, near end `t = 0.99` within `base * 0.069` and `base * 0.07
  + 1e-6`, and at `t = 0.96` eased is `base * 0.069743` (below legacy
  `base * 0.1063`, already on the floor); the actual minimum is at the
  floor boundary `s = sqrt(0.95)` (~0.974679) with `base * 0.068607`, so
  the 100-sample sweep bounds are `base * 0.068 ..= base * 0.64 + 1e-6`
  (lower bound `base * 0.068`, not 0.069); kill-boost ratio
  `hit_pop_scale_eased(true, t) / hit_pop_scale_eased(false, t)` equals
  `hit_pop_base_scale(true) / hit_pop_base_scale(false)` (`1 / 0.55`)
  within 1e-5 across `t` in `[0.0, 0.25, 0.5, 0.75, 1.0]`; always finite,
  positive, deterministic/pure. Runtime `update_vfx` hit-pop loop replaces
  `hit_pop_scale` with `let s = hit_pop_scale_eased(hp.killed, t) *
  pop_scale;` keeping `pop_scale = sanitize_impact_scale(hp.size_scale)`,
  `tf.scale = Vec3::splat(s.max(0.01))`, translation, eased tumble rotation
  `angle_t = t * hit_pop_tumble_angle_scale_eased(t)` and spin composition
  unchanged. Legacy linear `hit_pop_scale` keeps its body/signature
  unchanged and is marked `#[allow(dead_code)]`; module hit-pop docs,
  `VfxEvent::HitPop` and `fire_hit_pop` docs and the hit-pop loop comment
  updated. Tests `hit_pop_scale_eased_settles_smoothly` and
  `hit_pop_scale_eased_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing hit-pop tests such as
  `hit_pop_scale_curve_bounds_and_kill_boost` and
  `hit_pop_scaled_curve_stays_finite_and_bounded_for_bad_scales` pass
  unchanged; 1030 tests at merge: 1028 baseline + 2).
- **Cubic smoothstep eased grapple spin-boost curves (#1078)**:
  `grapple_aim.rs` adds documented public pure
  `grapple_aim_appear_spin_boost_eased(age) -> f32` and
  `grapple_anchor_attach_spin_boost_eased(age) -> f32` right after the
  legacy quadratic `grapple_aim_appear_spin_boost` and
  `grapple_anchor_attach_spin_boost`. Both: non-finite `age` -> exactly 0.0
  (safe fallback); else `u = (age / S).clamp(0.0, 1.0)` with `S` =
  `GRAPPLE_AIM_APPEAR_POP_S` (0.16) or `GRAPPLE_ANCHOR_ATTACH_POP_S` (0.22),
  `s = u * u * (3.0 - 2.0 * u)` (cubic smoothstep) and returns `AMP * s`,
  with `AMP` = `GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD` /
  `GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD` (1.2 rad). These are cumulative extra
  spin angles; the derivative `6.0 * AMP * u * (1.0 - u) / S` is zero at
  both the start and the window end, so the twirl blends smoothly into the
  steady Y spin instead of kicking in abruptly; the 0.5 midpoint gives half
  the total extra angle, and the eased curve settles slower than the legacy
  quadratic inside the window with equal endpoints. Values: age <= 0 (`0.0`,
  `-0.05`) -> 0.0 exactly; aim age 0.04 (u = 0.25) -> `1.2 * 0.15625 =
  0.1875` vs legacy `1.2 * 0.4375 = 0.525`, age 0.08 (u = 0.5) -> `1.2 *
  0.5 = 0.6` vs legacy `0.9`, age 0.12 (u = 0.75) -> `1.2 * 0.84375 =
  1.0125` vs legacy `1.125`, age >= 0.16 (`0.16`, `0.32`) -> 1.2 within
  1e-5; near start age 0.0016 (u = 0.01) within 0.0 and `1e-3 * 1.2 =
  0.0012`, near end age 0.1584 (u = 0.99) within `0.999 * 1.2 = 1.1988`
  and `1.2 + 1e-6`; anchor age 0.055 (u = 0.25) -> 0.1875 vs legacy 0.525,
  age 0.11 (u = 0.5) -> 0.6 vs legacy 0.9, age 0.165 (u = 0.75) -> 1.0125
  vs legacy 1.125, age >= 0.22 (`0.22`, `0.44`) -> 1.2 within 1e-5; near
  start age 0.0022 (u = 0.01) within 0.0 and 0.0012, near end age 0.2178
  (u = 0.99) within 1.1988 and `1.2 + 1e-6`; non-finite `[NAN, INF, NEG_INF]`
  -> 0.0 exactly; both bounded `0.0..=1.2`, non-decreasing with age, finite,
  deterministic/pure. Runtime wiring: `update_grapple_aim` computes `let
  spin_boost = grapple_aim_appear_spin_boost_eased(*appear_age);` alongside
  pop and glow and sets `tf.rotation = Quat::from_rotation_y(t *
  GRAPPLE_AIM_SPIN_RATE + spin_boost)`; `update_grapple_anchor` computes
  `let spin_boost = grapple_anchor_attach_spin_boost_eased(*attach_age);`
  alongside pop and wobble and sets `tf.rotation =
  Quat::from_rotation_y(t * GRAPPLE_ANCHOR_SPIN_RATE + spin_boost) *
  Quat::from_rotation_x(wobble_x) * Quat::from_rotation_z(wobble_z)`;
  everything else in both marker updates stays unchanged. The legacy
  quadratic `grapple_aim_appear_spin_boost` and
  `grapple_anchor_attach_spin_boost` keep their bodies/signatures unchanged
  and are marked `#[allow(dead_code)]` for compatibility and tests (runtime
  uses the eased curves); module header, constant docs, helper docs and the
  marker-update doc comments updated. Tests
  `grapple_spin_boost_eased_settles_smoothly` and
  `grapple_spin_boost_eased_matches_legacy_and_smoothsteps_interior` added
  (existing `grapple_aim_appear_spin_boost_twirls_and_guards`,
  `grapple_aim_appear_spin_boost_keeps_rest_and_settles`,
  `grapple_anchor_attach_spin_boost_twirls_and_guards`,
  `grapple_anchor_attach_spin_boost_keeps_rest_and_settles` and sibling
  eased tests pass unchanged; 1032 tests at merge: 1030 baseline + 2).
- **Breathing daylight sun/ambient tints (#1080)**: `render.rs` adds
  documented public pure helpers `sun_color_at(t) -> Color` and
  `ambient_color_at(t) -> Color` plus constants: `SUN_LIGHT_BREATH_RAD_PER_S
  = 0.37` rad/s (period `TAU / 0.37` ~16.98 s), `SUN_LIGHT_COOL_RGB =
  [1.0, 0.96, 0.90]`, `SUN_LIGHT_WARM_RGB = [1.0, 0.94, 0.84]`;
  `AMBIENT_LIGHT_BREATH_RAD_PER_S = 0.27` rad/s (period `TAU / 0.27` ~23.27
  s, incommensurate with the sun rate so warmth drifts against the sky
  fill), `AMBIENT_LIGHT_COOL_RGB = [0.58, 0.70, 0.96]`,
  `AMBIENT_LIGHT_WARM_RGB = [0.62, 0.74, 0.94]`. Both helpers: non-finite
  `t` returns the static base tint (`sun_color()` / `ambient_color()`)
  exactly; else `s = 0.5 + 0.5 * sin(t * rate)` and per-channel sRGB lerp
  `cool + (warm - cool) * s`. At `t = 0` the midpoint equals the static
  tint exactly (sun (1.0, 0.95, 0.87), ambient (0.60, 0.72, 0.95)); crest
  at `t = PI / (2 * rate)` gives the warm RGB, trough at `t = 3 * PI / (2 *
  rate)` gives the cool RGB; bounded per channel between cool and warm
  (sun red fixed 1.0, green >= blue), periodic at `TAU / rate`, finite,
  deterministic/pure. Subtle amplitudes: sun deviations <= 0.01 green and
  <= 0.03 blue, ambient deviations <= 0.02 red, <= 0.02 green and <= 0.01
  blue; all channels positive in 0..=1. Runtime: new
  `breathe_daylight` Update system reads `time.elapsed_secs()`, sets
  `light.color = sun_color_at(t)` on every `DirectionalLight` and
  `a.color = ambient_color_at(t)` when `GlobalAmbientLight` exists, wired in
  `install` as `breathe_daylight.after(apply_preset_side_effects)`; it
  writes only colours (never illuminance, shadow settings, brightness, or
  transforms), with zero preset dependence (same on Low/Medium/High so F2
  cycling does not pop). Static `sun_color()` / `ambient_color()` bodies
  and signatures stay unchanged (still used by sky setup and tests), and
  `apply_preset_side_effects` stays unchanged; module docs and tint docs
  updated. Tests `daylight_breath_colors_bounded_periodic_and_guarded` and
  `daylight_breath_matches_base_at_t0_and_stays_subtle` added (existing
  lighting/CAS/tonemap tests pass unchanged; 1034 tests at merge: 1032
  baseline + 2).
- **Lateral and roll walk-bob sway (#1082)**: `game.rs` adds documented
  public constants after `CAMERA_BOB_AMP_M`: `CAMERA_BOB_LATERAL_AMP_M:
  f32 = 0.004` (4 mm max side-to-side eye sway at full sprint along the
  camera right vector `(cos(yaw), 0, -sin(yaw))`) and
  `CAMERA_BOB_ROLL_RAD: f32 = 0.004` (radians, ~0.23 deg gentle camera
  roll at full sprint, peaking together with the lateral sway). Both run
  at the step frequency `sin(bob_phase)` (half the vertical bob's
  `sin(2 * bob_phase)` rate) so the head traces a subtle figure-eight in
  sync with the viewmodel's horizontal bob. Documented public pure helpers
  right after `camera_bob_offset_eased`: `camera_bob_lateral_offset(bob_phase,
  speed, sprint_speed, alive) -> f32` and `camera_bob_roll_rad(...)`, each
  with the same guards as `camera_bob_offset_eased` (not alive, non-finite
  phase/speed/sprint_speed, or `sprint_speed <= 0.0` -> exactly 0.0) and
  otherwise `bob_phase.sin() * AMP *
  camera_bob_weight_eased(speed, sprint_speed)` (AMP =
  `CAMERA_BOB_LATERAL_AMP_M` / `CAMERA_BOB_ROLL_RAD`). Values (metres
  lateral / radians roll) at peak phase `FRAC_PI_2`: quarter sprint ->
  `0.000625`, half -> `0.002`, three-quarter -> `0.003375`, full or above
  -> `0.004`; trough `-FRAC_PI_2` -> `-0.004`; phase 0.0 / PI -> ~0.0;
  adding PI negates the value (within 1e-6); bounded -0.004..=+0.004,
  zero slope in speed at rest and full sprint via the cubic smoothstep
  weight, finite/deterministic/pure. Runtime `update_camera` computes
  `bob_lateral = camera_bob_lateral_offset(local.bob_phase, hspeed,
  world.cfg.sprint_speed, local.state.alive)` and `bob_roll =
  camera_bob_roll_rad(...)` beside `bob`, builds `bob_right =
  Vec3::new(cam.yaw.cos(), 0.0, -cam.yaw.sin())`, feeds `+ bob_right *
  bob_lateral` into the shared eye after the unchanged `+ Vec3::Y * bob`
  and adds `+ bob_roll` to the shared rotation roll beside
  `camera_punch_roll`, `slide_camera_roll_eased`, `local.strafe_lean` and
  `hit_flinch_roll`; at rest, zero speed, dead or non-finite inputs the
  new terms are exactly 0.0 so eye and rotation stay bit-identical.
  `camera_bob_weight_eased`, `camera_bob_offset_eased`, the legacy
  `camera_bob_offset` (`#[allow(dead_code)]`) and the vertical bob curve
  stay unchanged; module docs, constant/helper docs and `update_camera`
  comments updated. Tests `camera_bob_lateral_and_roll_guards_and_phase`
  and `camera_bob_lateral_and_roll_follow_eased_speed_weight` added
  (existing camera bob/motion tests pass unchanged; 1036 tests at merge:
  1034 baseline + 2).
- **Cubic-smoothstep eased particle swell ramp (#1084)**: `vfx.rs` adds
  documented public pure helpers before `ParticleKind`:
  `particle_swell_progress_eased(t01) -> f32` (non-finite `t01` -> 0.0;
  else `t = t01.clamp(0.0, 1.0)`, `p = (t * 2.0).clamp(0.0, 1.0)` — the
  legacy linear swell completes at mid-life — and returns cubic
  smoothstep `p * p * (3.0 - 2.0 * p)`; `0.0` exactly for `t <= 0.0`
  including `0.0` / `-0.5`; `0.15625` at `t = 0.125` vs legacy 0.25;
  `0.5` at `t = 0.25` parity; `0.84375` at `t = 0.375` vs legacy 0.75;
  `1.0` exactly for `t >= 0.5` (`0.5`, `0.75`, `1.0`, `2.0`) so the swell
  completes at mid-life and holds through the shrink half; zero slope at
  spawn (`t = 0.005` -> ~0.000298) and at the mid-life join (`t = 0.495`
  -> ~0.999702); bounded `0.0..=1.0`, non-decreasing, deterministic pure)
  and `particle_swell_size_eased(base_size, t01, grow) -> f32` (sanitizes
  `t` = non-finite `0.0` else `t01.clamp(0.0, 1.0)`, `base` = non-finite
  `0.0` else `base_size.max(0.0)`, `g` = non-finite `1.0` else
  `grow.max(1.0)`; `fade = (1.0 - t).max(0.0)`; returns `base * (1.0 +
  (g - 1.0) * particle_swell_progress_eased(t)) *
  fade.sqrt().max(0.05)`). For `base_size = 0.06`, `grow = 2.0`: `0.06`
  at `t = 0.0`; ~0.064894 at `t = 0.125` (`0.06 * 1.15625 * sqrt(0.875)`,
  vs legacy linear 0.070156); ~0.077942 at `t = 0.25` (`0.06 * 1.5 *
  sqrt(0.75)`, parity); ~0.087457 at `t = 0.375` (`0.06 * 1.84375 *
  sqrt(0.625)`, vs legacy 0.083010); ~0.084853 at `t = 0.5` (`0.06 * 2.0 *
  sqrt(0.5)`, parity); `0.006` at `t = 1.0` (`0.06 * 2.0 * 0.05`, floor
  parity); grow 2.2 at `t = 0.25` -> `0.06 * 1.6 * sqrt(0.75)` ~0.083138.
  Guards: non-finite base (`NAN`, `INF`, `NEG_INF`) -> 0.0, negative base
  -> 0.0, non-finite `t01` -> `t = 0.0` -> base, non-finite grow or grow
  below 1.0 (e.g. 0.5) -> neutral `g = 1.0` (`base * sqrt(1 - t).max(
  0.05)`), negative `t01` -> `t = 0.0` -> base; bounded `0.0..=base * g`
  for finite inputs, continuous, finite, deterministic pure. Wired in
  `update_vfx`'s particle loop: the `if grow > 1.0` branch now calls
  `particle_swell_size_eased(p.size, t, grow)` (Dust grow 2.0, base 0.06;
  MuzzleSmoke grow 2.2, base 0.035), while the non-grow shrink branch
  `p.size * fade.powf(0.4).max(0.05)`, spawn-pop layering, the
  `(s * spawn_pop).max(0.004)` scale floor, tumble easing, gravity/drag,
  pooling and emission stay unchanged; the legacy linear ramp is just the
  old inline `(t * 2.0).min(1.0)` formula (no named legacy helper). Module
  docs, `ParticleKind::Dust` / `ParticleKind::MuzzleSmoke` docs, helper
  docs and particle loop comment updated (same endpoints, midpoint and
  mid-life completion; dust puffs and muzzle smoke swell in softly and
  hand off smoothly into the shrink half). Tests
  `particle_swell_progress_eased_settles_smoothly` and
  `particle_swell_size_eased_matches_legacy_ramp_at_ends_and_midpoint`
  added (existing vfx tests pass unchanged; 1038 tests at merge: 1036
  baseline + 2).
- **Breathing linear-fog span (#1086)**: `render.rs` adds documented public
  pure helpers `fog_breath_scale(t) -> f32` and `fog_breath_span(start,
  end, t) -> (f32, f32)` right after `FOG_CYCLE_LEN`, plus constants
  `FOG_BREATH_RAD_PER_S = 0.31` rad/s (period `TAU / 0.31` ~20.27 s,
  distinct from the daylight sun 0.37 / ambient 0.27 rates so the
  atmosphere drifts independently) and `FOG_BREATH_AMP = 0.015` (fractional
  plus/minus 1.5% span scale: subtle clearing/pulling of the linear fog
  range). `fog_breath_scale(t)`: non-finite `t` returns exactly `1.0` (no
  breath, base span); else `1.0 + FOG_BREATH_AMP * (t *
  FOG_BREATH_RAD_PER_S).sin()`. Values: `t = 0.0` -> 1.0 within 1e-6; crest
  `t = PI / (2.0 * 0.31)` -> `1.0 + 0.015 = 1.015` within 1e-6 (fog pushed
  out, clearer); trough `t = 3.0 * PI / (2.0 * 0.31)` -> `0.985` within
  1e-6 (pulled in, denser); non-finite `[NAN, INF, NEG_INF]` -> 1.0
  exactly; bounded `[0.985, 1.015]`, positive, periodic with period
  `TAU / 0.31`, finite, deterministic, pure. `fog_breath_span` sanitises
  the base span first (`base_start = if start.is_finite() {
  start.max(0.0) } else { 0.0 }`, `base_end = if end.is_finite() {
  end.max(base_start) } else { base_start }`) and returns `(base_start * k,
  base_end * k)` with `k = fog_breath_scale(t)`: finite, non-negative,
  ordered `start <= end`, both endpoints scale together preserving ratio
  and ordering; non-finite `t` returns the sanitised base unchanged, `t =
  0` equals the sanitised base, crest scales both endpoints by 1.015, trough
  by 0.985, each component bounded within plus/minus 1.5% of its base and
  periodic via the scale. Guards: `fog_breath_span(NAN, 100.0, 0.0)` ->
  `(0.0, 100.0)`, `(50.0, INFINITY, 0.0)` -> `(50.0, 50.0)`, `(-10.0,
  50.0, 0.0)` -> `(0.0, 50.0)`, `(80.0, 20.0, 0.0)` -> `(80.0, 80.0)`,
  `(NAN, NAN, 0.0)` -> `(0.0, 0.0)`. New system `breathe_fog(time,
  settings, fogs)` reads the `settings.fog_falloff()` base and, when it is
  `FogFalloff::Linear { start, end }`, computes `fog_breath_span(start, end,
  time.elapsed_secs())` and writes `fog.falloff = FogFalloff::Linear {
  start: s, end: e }` on every `DistanceFog` each frame; only the falloff
  distance span is touched (fog colour and all other camera settings
  untouched) and non-linear base falloffs are left unchanged (all current
  presets are linear). Wired in `install` as
  `app.add_systems(Update, breathe_fog.after(apply_quality_to_cameras));`
  so it overlays after `apply_quality_to_cameras` resets base fog each
  frame. Base `QualitySettings::fog_falloff()` is unchanged (Low base
  `(50.0, 130.0)`, F6 idx 1 clearer `(85.0, 150.0)`, idx 2 denser `(22.5,
  78.0)`; High base `(140.0, 340.0)`); the F6 cycle and preset changes still
  set base spans only, the breath overlays afterwards with zero preset
  dependence. Module docs, `FOG_CYCLE_LEN` docs and the fog-match comment in
  `apply_quality_to_cameras` updated. Tests
  `fog_breath_scale_bounded_periodic_and_guards` and
  `fog_breath_span_scales_base_and_guards` added (existing fog tests pass
  unchanged; 1040 tests at merge: 1038 baseline + 2).
- **Subtle recoil FOV kick (#1088)**: `game.rs` adds documented public
  constant `FOV_RECOIL_KICK_RAD = 0.006` rad (beside
  `SPRINT_FOV_KICK_RAD`; extra world-camera field of view, ~0.34 deg at
  recoil display weight 1.0, sniper/shotgun peaks add ~0.46 deg) and pure
  helper `fov_recoil_kick(recoil) -> f32` right after `speed_fov_for`:
  non-finite `recoil` -> `0.0` exactly; else
  `viewmodel_recoil_weight_eased(recoil) * FOV_RECOIL_KICK_RAD`. Reuses
  the eased recoil display weight: sub-unit cubic smoothstep
  `r * r * (3.0 - 2.0 * r)` with zero slope at rest and at 1.0, linear
  excess above 1.0 preserving heavy-weapon peak amplitudes (sniper 1.35,
  shotgun 1.25, clamp 1.5). Values: recoil `<= 0` (`0.0`, `-0.5`) -> `0.0`
  exactly; `0.25` -> `0.15625 * 0.006 = 0.0009375`; `0.5` -> `0.003`;
  `0.75` -> `0.0050625`; `1.0` -> `0.006`; `1.25` -> `0.0075`; `1.35` ->
  `0.0081`; `1.5` and above (clamped) -> `0.009`; non-finite `[NAN,
  INFINITY, NEG_INFINITY]` -> `0.0` exactly; near rest `0.01` ->
  ~`1.788e-6` (<= `1e-3 * 0.006` = `6e-6`) and near one `0.99` -> within
  `1e-5` of `0.006` (~`0.005998`); bounded `0.0..=0.009`,
  non-decreasing, finite, deterministic, pure. Runtime `update_camera`
  computes `let target = speed_fov_for(base_fov, fov_speed,
  world.cfg.walk_speed, world.cfg.sprint_speed, &local.weapon.id) +
  fov_recoil_kick(local.recoil);` feeding the unchanged `p.fov =
  fov_step_for(p.fov, target, dt, &local.weapon.id);` for world cameras,
  while the viewmodel camera keeps its fixed `VIEWMODEL_FOV_RAD` (55 deg);
  zero at rest so the resting/base FOV is unchanged, and the speed/grapple
  arguments and `fov_step_for` stay unchanged. The FOV comment in
  `update_camera` (mentioning the subtle recoil FOV punch using the eased
  recoil display weight, heavy-weapon peaks preserved, zero at rest so
  base FOV unchanged), module-level camera/FOV docs and constant/helper
  docs updated; legacy `viewmodel_recoil_weight_eased`,
  `viewmodel_kick_decay`, `speed_fov*` and `fov_step*` helpers unchanged.
  Tests `fov_recoil_kick_settles_smoothly` (non-finite/non-positive
  guards, values at 0.25/0.5/0.75/1.0/1.25/1.35/1.5/2.5, near-rest and
  near-one zero-slope bounds, 100-sample bounded monotone sweep over
  0..1.5, determinism) and
  `fov_recoil_kick_adds_to_speed_fov_without_touching_rest` (zero at rest
  not touching `speed_fov_for`, additive `0.003` at recoil 0.5, full
  `0.006` at 1.0, sniper peak 1.35 adds `0.0081`, non-finite recoil
  leaves target unchanged, bounded `<= +0.009`, determinism) added
  (existing FOV tests pass unchanged; 1042 tests at merge: 1040 baseline
  + 2).
- **Synced breathing fog tint (#1090)**: `render.rs` extends the breathing
  fog overlay with a haze tint that breathes in sync with the span through
  documented public pure helper `fog_color_at(t) -> Color` right after
  `fog_breath_span`, plus constants beside `FOG_BREATH_AMP`:
  `FOG_TINT_COOL_RGB = [0.70, 0.79, 0.92]` (trough: denser, cooler/bluer
  haze) and `FOG_TINT_WARM_RGB = [0.74, 0.81, 0.88]` (crest: clearer,
  slightly warmer haze); their per-channel midpoint `(cool + warm) * 0.5` is
  exactly `[0.72, 0.80, 0.90]`, matching the legacy static base fog colour.
  `fog_color_at(t)`: non-finite `t` returns the static base tint
  (per-channel midpoint 0.72/0.80/0.90); else `s = 0.5 + 0.5 * sin(t *
  FOG_BREATH_RAD_PER_S)` and per-channel sRGB lerp `cool[i] + (warm[i] -
  cool[i]) * s` via `Color::srgb`. Values: `t = 0` -> base midpoint (0.72,
  0.80, 0.90); crest `t = PI / (2.0 * 0.31)` -> warm (0.74, 0.81, 0.88);
  trough `t = 3.0 * PI / (2.0 * 0.31)` -> cool (0.70, 0.79, 0.92);
  non-finite `[NAN, INFINITY, NEG_INFINITY]` -> static base colour; bounded
  per channel between cool and warm with red < green < blue ordering
  preserved; periodic at the shared tempo `TAU / 0.31` (~20.27 s), finite,
  deterministic, pure. Because it shares `FOG_BREATH_RAD_PER_S = 0.31` with
  `fog_breath_scale`, the crest is both clearer (fog pushed out 1.5%) and
  slightly warmer while the trough is denser (pulled in 1.5%) and cooler.
  Runtime `breathe_fog` inside the `if let FogFalloff::Linear { start, end }
  = settings.fog_falloff()` branch now computes `let color =
  fog_color_at(t);` and each frame writes both `fog.falloff =
  FogFalloff::Linear { start: s, end: e }` (via `fog_breath_span`) and
  `fog.color = color` on every `DistanceFog`; still registered in `install`
  as `breathe_fog.after(apply_quality_to_cameras)`. Only the linear falloff
  span and colour are written (all other camera/fog settings untouched),
  non-linear base falloffs are left unchanged, the legacy insertion colour
  `Color::srgb(0.72, 0.80, 0.90)` in `apply_quality_to_cameras`, base
  `fog_falloff()` spans and the F6 cycle are unchanged, and the breath has
  zero preset dependence. Module docs (breathing-fog section),
  `FOG_BREATH_RAD_PER_S` / `FOG_CYCLE_LEN` docs, `breathe_fog` docs and the
  comment near the `DistanceFog` insertion updated. Tests
  `fog_color_breath_bounded_periodic_and_guards` and
  `fog_color_breath_midpoint_and_formula_match` added (existing fog/
  daylight/render tests pass unchanged; 1044 tests at merge: 1042 baseline
  + 2).
- **Breathing sky-dome tint (#1092)**: `sky.rs` adds marker component
  `SkyDome` (on the dome entity just before `Name::new("SkyDome")`) and
  public pure helper `sky_dome_tint(t) -> [f32; 3]` right after
  `cloud_sway_z`, with constants after the cloud breath constants:
  `SKY_DOME_BREATH_RAD_PER_S = 0.23` rad/s (period `TAU / 0.23` ~27.3 s,
  incommensurate with the cloud float/sway/tint rates so the dome breathes
  independently), `SKY_DOME_TINT_COOL_RGB = [0.985, 0.992, 1.0]` (trough:
  slightly dimmer/cooler linear-HDR multiplier) and
  `SKY_DOME_TINT_WARM_RGB = [1.015, 1.008, 1.0]` (crest: slightly
  brighter/warmer); their per-channel midpoint is exactly `[1.0, 1.0, 1.0]`,
  matching the static `Color::WHITE` dome material base colour.
  `sky_dome_tint(t)`: non-finite `t` returns exact neutral `[1.0, 1.0,
  1.0]`; else `s = 0.5 + 0.5 * sin(t * SKY_DOME_BREATH_RAD_PER_S)` and
  per-channel lerp `cool[i] + (warm[i] - cool[i]) * s`. Values: `t = 0` ->
  neutral within 1e-6; crest `PI / (2.0 * 0.23)` -> warm `[1.015, 1.008,
  1.0]`; trough `3.0 * PI / (2.0 * 0.23)` -> cool `[0.985, 0.992, 1.0]`;
  blue fixed at 1.0; finite, positive, bounded per channel between cool and
  warm (about +/-1.5% red and +/-0.8% green), periodic `TAU / 0.23`
  (~27.3 s), deterministic, pure. Update system `breathe_sky_dome` (after
  `pulse_sun_disc`) computes `want = Color::linear_rgba(tint[0], tint[1],
  tint[2], 1.0)` and writes only `mat.base_color = want` on each `SkyDome`
  entity's material when it actually changed;
  `Option<ResMut<Assets<StandardMaterial>>>` keeps headless/test Apps
  without an asset plugin safe. Mesh/vertex colours, transform, sun disc,
  clouds and fog stay untouched; the subtle multiplier rides over the baked
  vertex gradient with zero preset dependence. `install` registers
  `(drift_clouds, pulse_sun_disc, breathe_sky_dome, breathe_high_clouds,
  breathe_low_clouds)`. Module docs (dome-breathing paragraph, revised
  sun-pulse note), constant/helper/system docs and the dome material
  comment updated. Tests `sky_dome_tint_bounded_periodic_and_guards`
  (midpoint vs neutral, non-finite/t0/crest/trough guards, periodic wrap,
  100-sample bounds, blue fixed, determinism) and
  `sky_dome_tint_midpoint_and_formula_match` (exact formula samples,
  200-sample amplitude bounds red <= 0.015 / green <= 0.008 / blue <= 1e-6,
  determinism) added (existing sky tests pass unchanged; 1046 tests at
  merge: 1044 baseline + 2).
- **Accelerating low-health warning cadence (#1093)**: `game.rs` adds
  constants beside `LOW_HEALTH_FRAC` (0.30): `LOW_HEALTH_WARN_SLOW_S = 2.4`
  (at the threshold) and `LOW_HEALTH_WARN_FAST_S = 0.8` (near death), plus
  public pure helpers right after `crossed_into_low_health`.
  `low_health_warn_interval_s(hp_frac) -> f32`: non-finite, `hp_frac <=
  0.0` (dead/exact zero, deliberately discontinuous with the near-zero
  alive interval) or `hp_frac > LOW_HEALTH_FRAC` -> 0.0; else `d = 1.0 -
  (hp_frac / LOW_HEALTH_FRAC).clamp(0.0, 1.0)`, cubic smoothstep `s = d * d
  * (3.0 - 2.0 * d)`, returns `LOW_HEALTH_WARN_SLOW_S +
  (LOW_HEALTH_WARN_FAST_S - LOW_HEALTH_WARN_SLOW_S) * s`. Values: 0.30 ->
  2.4 s, 0.75 * LOW -> 2.15 s, 0.5 * LOW -> 1.6 s, 0.25 * LOW -> 1.05 s,
  0.99 * LOW -> ~2.39952 s, 0.01 * LOW -> ~0.80048 s (zero slope at both
  ends); finite, deterministic, pure, bounded `0.8..=2.4` in band and
  non-increasing as `hp_frac` rises (accelerates as health falls).
  `low_health_warn_step(timer, hp_frac, dt) -> (f32, bool)`: interval <= 0
  -> `(0.0, false)` (clears timer outside band/dead/non-finite);
  non-finite/non-positive `dt` treated as 0.0; non-finite or non-positive
  `timer` starts a fresh full interval, an oversized timer clamps down to
  the current interval (`min`, never stretches up); `next = t - dt`, `next
  <= 0.0` -> `(interval, true)` reloading the full current interval (one
  emission per call even for huge `dt`), else `(next, false)`; returned
  timer always finite in `0.0..=interval` in band and 0.0 outside. Pinned
  examples: `step(0.8, 0.15, 0.7)` -> 0.1 (countdown 0.8 minus 0.7, not
  0.9), `step(0.5, 0.30, 0.1)` -> 0.4 (remaining timer stays below the
  current 2.4 s interval rather than stretching up), `step(2.0, 0.075, 0.1)`
  -> 0.95 (oversized-timer clamp). `LocalPlayer::low_health_warn_timer: f32`
  (initialized 0.0) holds the countdown; `fixed_tick` derives `hp_frac`
  from `world.cfg.max_health` while alive (else 0.0), calls
  `low_health_warn_step`, stores the timer, and pushes
  `SfxEvent::LowHealth` to `audio_q` when it fires, while the one-time
  `crossed_into_low_health` ack cue stays unchanged and plays first;
  reload timers/audio unchanged. Module docs, constant/helper/field docs
  and the ack-handler comment updated. Tests
  `low_health_warn_interval_eases_with_urgency` and
  `low_health_warn_step_cadence_and_guards` added (existing
  `crossed_into_low_health_cases`, `low_health_threshold_matches_hud` and
  fixed-tick/audio tests pass unchanged; 2 tests added; 1046 tests on the
  #1093 branch based on 0453074, and main 1078cc7 totals 1048 client tests
  after merging both #1092 and #1093).
- **Gamepad look gate on pointer lock and hidden menu (#1095)**: `game.rs`
  bug fix: `camera_input` previously ran the gamepad right-stick look
  block unconditionally, so a connected controller could rotate the
  first-person view while the main menu/settings/controls screens were open
  (menus keep the cursor free) and while the cursor was unlocked after
  pressing Esc mid-match (mouse look and mouse wheel were already gated on
  pointer lock / hidden menu; gamepad movement/fire in `fixed_tick` was
  already gated on `menu_open`/`cam.locked`). Adds `pub const
  GAMEPAD_LOOK_RAD_PER_S: f32 = 2.4` after `deadzone` (right-stick look
  speed in rad/s at full deflection after deadzone rescaling, the same 2.4
  rad/s always used), `pub fn gamepad_look_allowed(cursor_locked: bool,
  menu_hidden: bool) -> bool` returning `cursor_locked && menu_hidden`,
  and `pub fn gamepad_look_delta(rx: f32, ry: f32, dt: f32, allowed: bool)
  -> (f32, f32)`: signed `(dyaw, dpitch)` radians for one frame of
  already-deadzoned right-stick input over `dt` seconds; Bevy convention
  rx right positive (look right decreases yaw), ry up positive (look up
  increases pitch). Returns `(0.0, 0.0)` exactly when `allowed` is false
  or `rx`, `ry` or `dt` is non-finite or `dt` is not positive; else
  `(-rx * GAMEPAD_LOOK_RAD_PER_S * dt, ry * GAMEPAD_LOOK_RAD_PER_S * dt)`.
  Samples: `(1.0, 0.0, 0.5, true)` -> `(-1.2, 0.0)`, `(-1.0, 0.0, 0.5,
  true)` -> `(1.2, 0.0)`, `(0.0, 1.0, 0.5, true)` -> `(0.0, 1.2)`, `(0.0,
  -0.5, 0.25, true)` -> `(0.0, -0.3)`, `(0.5, 0.5, 0.1, true)` ->
  `(-0.12, 0.12)`; disabled, zero stick, `dt <= 0` or non-finite give
  `(0.0, 0.0)`; bounded by `GAMEPAD_LOOK_RAD_PER_S * |dt|`, finite,
  deterministic, pure. Runtime `camera_input` wiring: `let pad_look =
  gamepad_look_allowed(cam.locked, menu.screen == MenuScreen::Hidden);`
  then only when `pad_look` and a gamepad is present, `rx =
  deadzone(pad.get(GamepadAxis::RightStickX).unwrap_or(0.0))`, `ry =
  deadzone(pad.get(GamepadAxis::RightStickY).unwrap_or(0.0))`, `let
  (dyaw, dpitch) = gamepad_look_delta(rx, ry, dt, true);`, and when
  non-zero adds `cam.yaw += dyaw` and clamps `cam.pitch = (cam.pitch +
  dpitch).clamp(-1.45, 1.45)`; the unchanged `cam.yaw =
  wrap_yaw(cam.yaw);` remains. Mouse look/wheel/pointer-lock behaviour is
  unchanged (gate parity with mouse look/wheel); gate comment block,
  module-header paragraph and constant/helper docs updated. Tests
  `gamepad_look_allowed_requires_lock_and_hidden_menu` (truth table:
  `(true, true)` true, other three false) and
  `gamepad_look_delta_guards_signs_and_when_allowed` (signs/sample values,
  disabled/zero/negative-dt/non-finite guards, 100-sample bounds sweep,
  bit-determinism) added (existing tests unchanged; 1050 tests at merge:
  1048 baseline + 2).
- **Low-health vignette pulse urgency (#1097)**: `hud.rs` adds constants
  after `LOW_HP_FRAC` (0.30): `LOW_HEALTH_PULSE_BASE_RAD_PER_S = 5.0`
  (base low-health vignette pulse angular rate at the threshold, equal to
  the legacy fixed 5.0 rad/s, ~1.26 s per cycle) and
  `LOW_HEALTH_PULSE_URGENT_RAD_PER_S = 7.5` (near death, 50% faster,
  ~0.84 s per cycle), plus documented public pure
  `low_health_pulse_rate_rad_per_s(hp_frac: f32) -> f32` right after
  `low_health_depth_eased`: non-finite input, `hp_frac <= 0.0` (`0.0`,
  `-0.1`) or `hp_frac >= LOW_HP_FRAC` (`0.30`, `0.31`, `0.5`, `1.0`)
  returns `LOW_HEALTH_PULSE_BASE_RAD_PER_S` (5.0 exactly, legacy-rate
  neutral fallback outside the low band / invalid input); else `depth =
  low_health_depth_eased(hp_frac)` and returns
  `LOW_HEALTH_PULSE_BASE_RAD_PER_S + (LOW_HEALTH_PULSE_URGENT_RAD_PER_S -
  LOW_HEALTH_PULSE_BASE_RAD_PER_S) * depth` (`5.0 + 2.5 * depth`).
  Values: `0.75 * LOW_HP_FRAC` (depth 0.15625) -> 5.390625, `0.5 *
  LOW_HP_FRAC` -> 6.25, `0.25 * LOW_HP_FRAC` (depth 0.84375) -> 7.109375,
  near threshold `0.99 * LOW_HP_FRAC` -> ~5.00074, near death `0.01 *
  LOW_HP_FRAC` -> ~7.49926; bounded `5.0..=7.5`, non-increasing as health
  rises (accelerates as health falls), continuous at the threshold,
  finite, deterministic, pure, in step with the accelerating LowHealth
  audio warning cadence (#1093: `LOW_HEALTH_WARN_SLOW_S` 2.4 s /
  `LOW_HEALTH_WARN_FAST_S` 0.8 s). Private
  `vignette_alpha_urgent(hp_frac, flash, t) -> f32` right after
  `vignette_alpha_eased` mirrors it exactly (non-finite hp -> 1.0,
  flash -> 0.0, t -> 0.0; clamp 0..=1; `flash_a = flash * 0.35`; inside
  the low range `depth = low_health_depth_eased(hp_frac)`, `low_a = (0.10
  + 0.22 * depth) * (0.75 + 0.25 * phase.sin())`, else 0; returns
  `flash_a.max(low_a).clamp(0.0, 0.5)`) except `phase = t *
  low_health_pulse_rate_rad_per_s(hp_frac)` replaces fixed `t * 5.0`.
  Public `vignette_red_tint_urgent(hp_frac, flash, t) -> [f32; 3]` right
  after `vignette_red_tint_eased` keeps the same guards, flat
  `VIGNETTE_RED_RGB` outside the low range, `pulse = 0.5 + 0.5 *
  phase.sin()`, `low_a` matching `vignette_alpha_urgent`, weight
  `pulse * ((low_a - flash_a) / low_a).clamp(0.0, 1.0)` and per-channel
  lerp `VIGNETTE_RED_RGB` -> `VIGNETTE_LOW_PULSE_RGB`. Private
  `vignette_rgba_urgent(hp_frac, hp_flash, shield_flash, t) -> [f32; 4]`
  right after `vignette_rgba_eased` keeps identical sanitisation,
  red/blue dominance and blue alpha `(shield_flash * VIGNETTE_SHIELD_ALPHA
  0.28).clamp(0.0, 0.5)`, red branch using `vignette_alpha_urgent` /
  `vignette_red_tint_urgent`, blue branch unchanged
  `[VIGNETTE_BLUE_RGB..., blue_a]`. Parity: outside the low range, at
  the threshold, dead/negative/non-finite hp and at `t = 0` urgent and
  eased helpers match; the blue-dominant branch is identical; at deep
  low HP (`0.25 * LOW_HP_FRAC`) at `t = PI / 10` the urgent phase differs
  from the base 5.0 rad/s phase so alpha and tint differ from the eased
  helpers by > 1e-3, and at midpoint `0.5 * LOW_HP_FRAC` (rate 6.25)
  urgent alpha also diverges; outputs finite and bounded (alpha
  0.0..=0.5, RGB 0.0..=1.0), guarded, deterministic. Runtime `update_hud`
  calls `vignette_rgba_urgent(hp_frac, hp_flash, sh_flash, t)` in place
  of `vignette_rgba_eased` (inline comment updated for the accelerating
  5.0 -> 7.5 rad/s tempo via `low_health_pulse_rate_rad_per_s`, unchanged
  zero-slope depth ramp and dominance); the eased helpers
  `vignette_alpha_eased`, `vignette_red_tint_eased` and
  `vignette_rgba_eased` stay unchanged and are marked
  `#[allow(dead_code)]` as compatibility/test curves; legacy linear
  helpers unchanged. Module header, `LOW_HP_FRAC` / VIGNETTE / pulse
  constant docs and helper docs updated. Tests
  `low_health_pulse_rate_eases_with_urgency` and
  `vignette_urgent_matches_eased_at_base_and_pulses_faster_when_low`
  added (existing vignette/eased/legacy tests pass unchanged; 2 tests
  added; 1052 tests at merge: 1050 baseline + 2).
- **Gamepad reload, pickup and weapon cycle (#1099)**: `game.rs` usability
  gap: controller players could move/look/fire/jump/slide/grapple/sprint
  but had no reload button (R only), no loot pickup button (E only) and no
  weapon cycle control (mouse wheel / Digit1-3 / Q only). Adds three
  documented public pure helpers right after `gamepad_look_delta`:
  `pub fn reload_input_pressed(key_reload: bool, pad_reload: bool,
  menu_open: bool) -> bool` = `!menu_open && (key_reload || pad_reload)`
  (manual reload edge from keyboard R and gamepad West, X on Xbox; any
  open menu screen suppresses both; truth table `(false,false,false)` ->
  false, the other three no-menu combinations -> true, all four
  menu-open cases -> false); `pub fn interact_input_pressed(key_interact:
  bool, pad_interact: bool) -> bool` = `key_interact || pad_interact`
  (loot pickup edge from keyboard E and gamepad North, Y on Xbox; caller
  keeps the existing `can_interact` gate of menu hidden + alive; OR truth
  table and deterministic); `pub fn gamepad_weapon_cycle_steps(prev_pressed:
  bool, next_pressed: bool) -> i32` = `next_pressed as i32 - prev_pressed
  as i32` (+1 next = D-pad Right, -1 previous = D-pad Left, 0 when
  neither or both pressed since opposite edges cancel; signum checks and
  `cycle_weapon_index` wrap sanity `(len 3, 0, -1) -> Some(2)`, `(3, 2,
  +1) -> Some(0)`). Runtime `fixed_tick` wiring: reload reads `pad_reload =
  gamepads.iter().next().is_some_and(|p| p.just_pressed(GamepadButton::West))`
  and gates the manual reload block with `reload_input_pressed(keys.just_pressed(bindings.reload),
  pad_reload, menu_open)`, ammo-below-mag and `reloading <= 0.0` guards
  and body (`local.reloading = weapon.reload_s`, `ReliableClientEvent::Reload`)
  unchanged, auto-reload and reload audio unchanged; pickup inside `if
  can_interact` reads `pad_interact = gamepads.iter().next().is_some_and(|p|
  p.just_pressed(GamepadButton::North))` and tests
  `interact_input_pressed(keys.just_pressed(KeyCode::KeyE), pad_interact)`
  with unchanged nearest_loot/range check and `PickupLoot` send (HUD
  `loot_pickup_prompt` unchanged, still `[E] Pick up ...`); weapon cycle
  inside `if can_interact` computes `pad_cycle` from
  `GamepadButton::DPadLeft`/`DPadRight` via `gamepad_weapon_cycle_steps`,
  always drains wheel pending (`let wheel_steps = std::mem::take(&mut
  scroll.pending); let steps = if pad_cycle != 0 { pad_cycle } else {
  wheel_steps };`) so non-zero D-pad steps take precedence while wheel is
  unchanged otherwise, and the existing `if can_interact && steps != 0`
  block stays unchanged (one slot step per fixed tick via
  `cycle_weapon_index`, optimistic `equip_weapon_locally`, `SfxEvent::Equip`,
  `SwitchWeapon` request); D-pad edges are ignored in menus/death via
  `can_interact`, and the else branch still clears `scroll.pending`.
  Keyboard/mouse/wheel mappings and the Controls screen text are
  unchanged; module header, constant/helper docs and `fixed_tick` comments
  updated (gamepad look gate helpers/wiring unchanged). Tests
  `gamepad_action_helpers_combine_key_and_pad_edges` and
  `gamepad_weapon_cycle_steps_direction_and_cancel` added (existing tests
  unchanged; 1054 tests at merge: 1052 baseline + 2).
- **Health bar/readout pulse urgency (#1101)**: `hud.rs` adds public
  `HEALTH_LOW_PULSE_URGENT_RAD_PER_S = 9.0` right after the unchanged
  private `HEALTH_PULSE_RAD_PER_S = 6.0` (base ~1.05 s cycle at the
  threshold; urgent 9.0 rad/s ~0.70 s cycle near death), plus
  documented public pure `health_low_pulse_rate_rad_per_s(hp_frac) ->
  f32` right after `low_health_pulse_rate_rad_per_s`: non-finite input,
  `hp_frac <= 0.0` (`0.0`, `-0.1`) or `hp_frac >= LOW_HP_FRAC` (`0.30`,
  `0.31`, `0.5`, `1.0`) returns `HEALTH_PULSE_RAD_PER_S` (6.0 exactly,
  neutral fallback); else `depth = low_health_depth_eased(hp_frac)` and
  returns `6.0 + (9.0 - 6.0) * depth` (`6.0 + 3.0 * depth`). Values:
  `0.75 * LOW_HP_FRAC` (depth 0.15625) -> 6.46875, `0.5 * LOW_HP_FRAC`
  -> 7.5, `0.25 * LOW_HP_FRAC` (depth 0.84375) -> 8.53125, near
  threshold `0.99 * LOW_HP_FRAC` -> ~6.0044, near death `0.01 *
  LOW_HP_FRAC` -> ~8.9991; bounded `6.0..=9.0`, non-increasing as health
  rises, continuous at the threshold, finite, deterministic, pure.
  Public `health_fill_color_urgent_at(hp_frac, hp_flash, t)` right after
  `health_fill_color_at` normalizes `hp_flash` identically (non-finite
  -> 0.0, clamp 0..=1); while it exceeds `HEALTH_FLASH_TINT_MIN`
  returns `health_flash_tint_at(t)` unchanged (fresh-damage flash stays
  10 rad/s, not urgency-warped); else mirrors `health_fill_color`
  (non-finite hp -> 1.0, clamp 0..=1; `f <= 0.0` -> `HEALTH_LOW_COLOR`
  deep red; `f >= LOW_HP_FRAC` -> `HEALTH_NORMAL_COLOR` green; low band
  pulses sRGB per channel `HEALTH_LOW_COLOR` -> `HEALTH_LOW_PULSE_COLOR`
  with `s = 0.5 + 0.5 * sin(t * health_low_pulse_rate_rad_per_s(f))`),
  alpha 1.0. Public `health_line_color_urgent_at(hp_frac, hp_flash, t)`
  right after `health_line_color_at` keeps the same flash branch, hp
  sanitisation, deep red at `f <= 0.0` and `Color::WHITE` at `f >=
  LOW_HP_FRAC`, with the same accelerated phase and sRGB lerp (opaque),
  matching the urgent fill timing exactly. Identical to `_at` helpers
  outside the low band, for non-finite inputs and at `t = 0`; palette
  and bounds unchanged. Runtime `update_hud` wires
  `let hp_color = health_fill_color_urgent_at(hp_frac, hp_flash, t);`
  (~line 8641) and `c.0 = health_line_color_urgent_at(hp_frac,
  hp_flash, t);` (~line 8999), comments updated; old static-tempo
  `health_fill_color_at` / `health_line_color_at` keep unchanged
  bodies/signatures now marked `#[allow(dead_code)]` as compatibility
  helpers; legacy `health_fill_color` / `health_line_color` /
  `health_flash_tint_at` unchanged. Module header, `LOW_HP_FRAC`,
  `HEALTH_PULSE_RAD_PER_S` and helper docs updated. Complements the
  accelerating low-health vignette pulse (#1097: 5.0 -> 7.5 rad/s) and
  LowHealth audio warning cadence (#1093). Tests
  `health_low_pulse_rate_eases_with_urgency` and
  `health_colors_urgent_match_base_and_pulse_faster_when_low` added
  (existing health fill/line tests pass unchanged; 1056 tests at merge:
  1054 baseline + 2).
- **Controls screen gamepad actions line (#1103)**: usability/discoverability
  gap: #1099 added controller gameplay actions in `game.rs` (West/X
  reload, North/Y loot pickup, D-pad Left/Right weapon cycle) but the
  Controls screen did not list them, so controller players could not
  discover them in-game. `controls_lines` in `menu.rs` (~lines 207-230)
  now returns 17 lines instead of 16: one new entry immediately after the
  existing gamepad line (~line 225) and before the `In-game keys:` line
  (~line 227) reads `Gamepad actions: X reload / Y pick up / D-pad
  Left/Right cycle weapons` (~line 226). The existing gamepad line
  (`Gamepad: LeftStick move / RightStick look / RB fire (tap) / LB
  grapple / LT sprint / A jump / B slide`) stays verbatim at this merge
  (labels and stale `(tap)` note later corrected to `RT fire / LT grapple
  / LB sprint` in #1159) and all other entries/order are unchanged. Its doc comment (~lines 198-206) now lists
  the fixed gamepad gameplay actions matching `game.rs` (X reload, Y loot
  pickup, D-pad Left/Right weapon cycle) alongside the fixed in-game
  graphics/screenshot hotkeys and keeps the fixed-order, deterministic,
  one-entry-per-line (never empty) and read-only (no rebinding UI yet)
  notes. The Controls panel renders `controls_lines(&bindings).join("\n")`
  (~line 2931) inside the auto-sized `panel_node()` flex column, so the
  17th line renders without layout changes or clipping. No gameplay
  behavior changed; `game.rs` untouched. Test
  `controls_lines_document_gamepad_actions` (~line 4340, right after
  `controls_lines_document_gamepad_mapping`) added: default bindings
  contain tokens `Gamepad actions:`, `X reload`, `Y pick up`, `D-pad
  Left/Right cycle weapons`; repeated calls are equal (deterministic);
  custom keyboard bindings leave the fixed gamepad actions line
  exact-unchanged. Existing tests `controls_lines_lists_every_binding`,
  `controls_lines_document_gamepad_mapping`,
  `controls_lines_document_f12_screenshot` and
  `controls_lines_document_wheel_and_graphics_hotkeys` pass unchanged
  (existing gamepad line verbatim). 1057 tests at merge (1056 baseline +
  1).
- **Critical alert cues skip variation (#1105)**: `audio.rs` bug fix:
  `SfxEvent::takes_variation` (~lines 363-378) excluded only loops,
  `VictoryStinger`, `DefeatStinger` and `Countdown`, so the critical
  warning cues `SfxEvent::LowHealth` (repeated low-health bong,
  accelerating cadence from #1093) and `SfxEvent::ZoneWarning` (zone
  shrink warning; both mapped to `sfx/bong_001.ogg`, ~lines 1438/1441)
  took random pitch/gain jitter (±5% pitch / ±1 dB gain) and variant
  picks on each play, so repeated warnings could sound slightly
  different and harder to recognise. `takes_variation` now also excludes
  `SfxEvent::LowHealth` and `SfxEvent::ZoneWarning`: frequent one-shots
  only, not loops, stingers or critical alert cues, which must stay
  immediately recognisable with exact neutral pitch/gain and variant 0
  so repeated warnings sound identical. `VariationTracker::next`
  (~lines 1010-1017) is unchanged: its early return for non-varying
  events yields `Variation { pitch_mult: 1.0, gain_db: 0.0, variant: 0
  }` without consuming RNG or updating the `last` no-repeat history map,
  so LowHealth/ZoneWarning always return exact neutral variation, leave
  `rng_state` untouched and do not perturb other events' variation
  history. `is_looping`, `is_loud`, `base_priority` (LowHealth Critical,
  ZoneWarning High), `variation_for`, `Variation` and `VariationTracker`
  logic for all other events unchanged. Docs on `takes_variation` and
  `VariationTracker`/`next` (~lines 990-1009) updated. Tests
  `critical_alert_cues_skip_variation` (~line 2846: !takes_variation,
  not looping, priority kept, exact (1.0, 0.0, 0) and unchanged
  rng_state 0x1234_5678, repeated calls identical; footstep still varies
  pitch 0.95..=1.05, gain -1..=1, variant below 5) and
  `variation_tracker_keeps_alert_cues_consistent` (~line 2887: after
  seeding with footsteps, alert cues return neutral and leave rng state
  unchanged; following footstep still varies; two fresh trackers with
  seed 0xDEAD_BEEF over the same interleaved sequence give identical
  results and final rng states) added (existing
  `variation_ranges_deterministic_no_repeat` and all audio tests pass
  unchanged; 1059 tests at merge: 1057 baseline + 2).
- **Gamepad pickup prompt hint (#1106)**: `game.rs` usability gap: the
  HUD loot prompt always showed `[E] Pick up ...` even when a controller
  was connected, although #1099 added gamepad North (Y) pickup. Adds
  public pure `loot_pickup_prompt_hint(def: &shared::data::WeaponDef,
  gamepad_connected: bool) -> String` right after the unchanged
  `loot_pickup_prompt` (~line 971): `false` returns
  `loot_pickup_prompt(def)` unchanged (`[E] Pick up ...`); `true` returns
  the same prompt with the single leading `[E]` prefix replaced by
  `[E / Y]` (`replacen("[E]", "[E / Y]", 1)`). All guards/normalisation
  are inherited from `loot_pickup_prompt` (trimmed name, id fallback,
  damage * pellets, reload/headshot sanitisation); output is single-line
  deterministic ASCII. Runtime `fixed_tick` (~line 2837) computes `let
  pad_connected = gamepads.iter().next().is_some();` and, inside
  `can_interact` with loot in `LOOT_PICKUP_RANGE_M`, sets
  `local.interact_prompt = loot_pickup_prompt_hint(&local.weapon_def(wid),
  pad_connected)`; keyboard-only players keep `[E] Pick up ...`,
  controller-connected players see `[E / Y] Pick up ...`; pickup input
  (`interact_input_pressed`), range gate and menu/alive gates unchanged.
  Module header (~lines 272-280) and `fixed_tick` comments updated. Tests
  `loot_pickup_prompt_hint_shows_gamepad_y_only_when_connected` (~line
  19292: exact legacy/with-pad strings, `false` equals
  `loot_pickup_prompt`, `true` equals `replacen`, Y only when connected,
  single-line ASCII/determinism, empty-name/NaN/negative guard case
  inheriting sanitisation) and
  `loot_pickup_prompt_hint_matches_catalog_weapons` (~line 19353: every
  catalog weapon false branch equals base, true branch equals `replacen`,
  starts `[E / Y] Pick up `, single-line, deterministic, 4 chars longer)
  added (existing pickup prompt tests pass unchanged; 1061 tests at
  merge: 1059 baseline + 2).
- **Gamepad menu navigation (#1108)**: `menu.rs` usability gap: controller
  players could play in-match (move/look/fire/actions) but could not
  navigate the main menu/Settings/Credits/Controls screens without mouse
  or keyboard because `menu_keyboard` only handled keyboard keys. Gamepad
  input now feeds the same navigation/activation path. Three documented
  public pure helpers right after `action_for` (~lines 906-928):
  `menu_gamepad_nav_delta(up, down) -> i32` = `down as i32 - up as i32`
  (Up = -1, Down = +1, neither or both = 0), `menu_gamepad_adjust(left,
  right) -> i32` = `right as i32 - left as i32` (Left = -1, Right = +1,
  neither or both = 0), and `menu_selection_after_nav(selected, count,
  delta) -> usize`: 0 when `count == 0`, else `(selected as i64 + delta
  as i64).rem_euclid(count as i64) as usize` (wrap 0 up -> last, last
  down -> 0; `(2, 5, 0) -> 2`, `(0, 5, -1) -> 4`, `(4, 5, 1) -> 0`, `(0,
  5, 7) -> 2`, `(3, 5, -9) -> 4`, `(1, 5, -11) -> 0`; deterministic).
  `menu_keyboard` (~lines 930-1025) takes `gamepads: Query<&Gamepad>`
  (headless/test Apps without a gamepad entity see `None`) and samples
  per-frame `just_pressed` edges DPadUp/DPadDown/DPadLeft/DPadRight,
  South (A) -> confirm, East (B) -> back. Selection combines keyboard and
  pad (`nav_up = ArrowUp || pad_up`, `nav_down = ArrowDown || pad_down`,
  `menu.selected = menu_selection_after_nav(menu.selected, count,
  menu_gamepad_nav_delta(nav_up, nav_down))`; hover tick unchanged via
  `menu_nav_tick_needed` -> one `UiHover` on selection change). Back:
  `(Escape || pad_back) && menu.screen != MenuScreen::Main` sets
  `MenuAction::Back` and returns (East/B backs out of non-Main screens,
  no-op on Main like Escape). Confirm: `Enter || Space || pad_confirm`
  resolves `action_for(screen, selected, 1)` (South/A activates like
  Enter, including Main Play/Settings/Credits/Controls/Quit, Settings
  value +1 and Back rows). Adjust: keyboard ArrowRight/ArrowLeft blocks
  unchanged, then `pad_adj = menu_gamepad_adjust(pad_left, pad_right)`;
  when non-zero it resolves `action_for(screen, selected, pad_adj)` into
  `pending.0` (D-pad Left/Right adjusts value rows -1/+1, both cancel),
  with at most one `UiClick` per frame via the shared `clicked` flag;
  Back and up/down stay silent/ticks-only as before. Controls screen:
  `controls_lines` (~lines 212-236) returns 18 lines, adding `Gamepad
  menus: D-pad navigate / Left-Right adjust / A select / B back` (~line
  232) immediately after `Gamepad actions:` and before `In-game keys:`;
  doc comment (~lines 202-211) updated, all other lines unchanged.
  Module header and `menu_keyboard` docs (~lines 930-940) updated. Tests
  `menu_gamepad_nav_helpers_wrap_and_cancel` (~line 6787) and
  `controls_lines_document_gamepad_menu_navigation` (~line 4435) added
  (existing tests pass unchanged; 1063 tests at merge: 1061 baseline +
  2).
- **Low-shield bar pulse urgency (#1110)**: `hud.rs` adds public
  `SHIELD_LOW_PULSE_URGENT_RAD_PER_S = 9.0` right after the unchanged
  private `SHIELD_PULSE_RAD_PER_S = 6.0` (base 6.0 rad/s at the
  `SHIELD_LOW_FRAC` 0.25 threshold, ~1.05 s cycle; urgent 9.0 rad/s near
  empty shield, ~0.70 s cycle, 50% faster), joining the accelerating
  low-health vignette pulse (#1097: 5.0 -> 7.5 rad/s), health bar/readout
  pulse (#1101: 6.0 -> 9.0 rad/s) and LowHealth audio cadence (#1093).
  Documented public pure `shield_low_pulse_rate_rad_per_s(shield_frac) ->
  f32` right after `health_low_pulse_rate_rad_per_s` (~line 3432):
  non-finite input, `shield_frac <= 0.0` (`0.0`, `-0.1`) or `shield_frac
  > SHIELD_LOW_FRAC` (`low + 0.01`, `0.5`, `1.0`) returns
  `SHIELD_PULSE_RAD_PER_S` (6.0 exactly, neutral fallback); low band
  guard `0.0 < f <= SHIELD_LOW_FRAC` (inclusive threshold, depth zero
  there, unlike health's strict `>=` exclusion); else `d = 1.0 -
  (shield_frac / SHIELD_LOW_FRAC).clamp(0.0, 1.0)`, cubic smoothstep `s
  = d * d * (3.0 - 2.0 * d)` and returns `6.0 + (9.0 - 6.0) * s` (`6.0 +
  3.0 * s`). Values: `0.75 * SHIELD_LOW_FRAC` (d = 0.25, s = 0.15625) ->
  6.46875, `0.5 * SHIELD_LOW_FRAC` -> 7.5, `0.25 * SHIELD_LOW_FRAC` (d =
  0.75, s = 0.84375) -> 8.53125, near empty `0.01 * SHIELD_LOW_FRAC` ->
  ~8.9991, threshold `SHIELD_LOW_FRAC` -> 6.0; bounded `6.0..=9.0`,
  non-increasing as shield rises (faster as shield falls), continuous at
  the threshold from below, finite, deterministic, pure. Public
  `shield_fill_color_urgent_at(shield_frac, shield_flash, t)` right after
  `shield_fill_color_at` (~line 6918) normalizes `shield_flash`
  identically (non-finite -> 0.0, clamp 0..=1); while it exceeds
  `SHIELD_FLASH_TINT_MIN` (0.05) returns `shield_flash_tint_at(t)`
  unchanged (fresh shield-hit flash pulse stays at 10 rad/s, not
  urgency-warped); else mirrors `shield_fill_color` (non-finite fraction
  -> 1.0, finite clamp 0..=1; `f <= 0.0 || f > SHIELD_LOW_FRAC` ->
  `SHIELD_COLOR`; low band pulses sRGB per channel `SHIELD_LOW_COLOR`
  `(0.20, 0.50, 0.95)` -> `SHIELD_LOW_PULSE_COLOR` `(0.55, 0.84, 1.0)`
  with `s = 0.5 + 0.5 * sin(t * shield_low_pulse_rate_rad_per_s(f))`),
  alpha 1.0. Identical to `shield_fill_color_at` outside the low band, at
  the threshold, for non-finite inputs and at `t = 0`; at the legacy base
  crest time `PI / 12` deep/mid low shield differs by >1e-3 due to the
  faster phase shift; flash-branch parity, palette and opacity bounds
  unchanged; deterministic. Runtime `update_hud` (~line 8761) calls `let
  shield_color = shield_fill_color_urgent_at(sh_frac, sh_flash, t);` in
  place of `shield_fill_color_at(...)`, comment updated for the 6.0 ->
  9.0 rad/s acceleration and unchanged 10 rad/s flash pulse; old
  static-tempo `shield_fill_color_at` keeps its unchanged body/signature
  now marked `#[allow(dead_code)]` as a compatibility helper; legacy
  `shield_fill_color` / `shield_flash_tint_at` unchanged. Module header,
  `SHIELD_LOW_FRAC`, `SHIELD_LOW_PULSE_COLOR`, `SHIELD_FLASH_PULSE_COLOR`,
  `SHIELD_FLASH_TINT_MIN` and `SHIELD_PULSE_RAD_PER_S` docs updated.
  Tests `shield_low_pulse_rate_eases_with_urgency` (~line 24805) and
  `shield_fill_color_urgent_matches_base_and_pulses_faster_when_low`
  (~line 24864) added (existing shield tests `shield_fill_color_*`,
  `shield_flash_tint_at_*`, `shield_fill_color_at_*` and
  `shield_ghost_bar_mirrors_health_ghost` pass unchanged; 1065 tests at
  merge: 1063 baseline + 2).
- **Gamepad reload hint in the HUD (#1112)**: `hud.rs` usability gap:
  #1099 added gamepad West (Xbox X) manual reload, but the HUD ammo
  subline reload reminder still showed only `| R: RELOAD` for keyboard,
  unlike the loot pickup prompt which shows `[E / Y]` when a controller is
  connected (#1106). Adds public pure
  `ammo_reload_hint_for(live: bool, reloading: bool, low_ammo: bool, alive:
  bool, gamepad_connected: bool) -> &'static str` (~line 7220) right after
  the unchanged `ammo_reload_hint` (~line 7205): the unmodified legacy
  helper still returns `" | R: RELOAD"` exactly when `live && alive &&
  !reloading && low_ammo` else `""`; the new helper delegates the guard to
  it (`let base = ammo_reload_hint(live, reloading, low_ammo, alive)`),
  returns `base` immediately when empty (inactive conditions -> `""` for
  both input devices), else returns `" | R / X: RELOAD"` when
  `gamepad_connected` and `base` (exact `" | R: RELOAD"`) otherwise.
  Deterministic pure; both hints single-line ASCII, pad hint 4 chars
  longer (`" / X"`). Runtime `update_hud` (~line 8191) adds the explicit
  `use bevy::input::gamepad::Gamepad;` import (~line 741) and a read-only
  `gamepads: Query<&Gamepad>` parameter right after `audio_stats`
  (~line 8209; existing `#[allow(clippy::too_many_arguments,
  clippy::type_complexity)]` kept), computes `let gamepad_connected =
  gamepads.iter().next().is_some();` (~line 8951) before the ammo_sub
  refresh closure and replaces the call (~line 8962) with
  `ammo_reload_hint_for(local.lobby_state == 2, local.reloading > 0.0,
  low_ammo, local.state.alive, gamepad_connected)`; headless/test Apps
  without gamepad entities see an empty query and keep the unchanged
  keyboard hint. Everything else in the ammo subline/refresh logic
  unchanged; module header ammo bullet (~lines 150-156) and `update_hud`
  comment (~lines 8946-8950) updated. Test
  `ammo_reload_hint_for_shows_gamepad_x_only_when_connected` (~line
  24284) added (active false pad -> exact `" | R: RELOAD"` equal to
  `ammo_reload_hint`; true pad -> `" | R / X: RELOAD"`, differs, contains
  `X`, deterministic; all four inactive cases -> `""` for both pad states
  equal to `ammo_reload_hint`; `pad == key + 4` chars; single-line ASCII;
  existing `ammo_reload_hint_only_live_alive_low_not_reloading` ~line
  24246 passes unchanged; 1066 tests at merge: 1065 baseline + 1).
- **Automatic gamepad pointer capture (#1114)**: `game.rs` bug fix: after
  #1108 added gamepad menu navigation, a controller-only player could
  select Play with South (A), but the cursor stayed free and `cam.locked`
  stayed false, so gamepad look (gated via `gamepad_look_allowed(cam.locked,
  menu_hidden)` from #1095) and fire (gated on `cam.locked` in `fixed_tick`)
  did not work until the player clicked the mouse. Adds documented public
  pure `pub fn pointer_capture_requested(menu_hidden: bool, cursor_locked:
  bool, mouse_left_click: bool, entered_gameplay_with_pad: bool,
  pad_confirm: bool) -> bool` (~line 2396, right before
  `gamepad_look_delta`): returns `menu_hidden && !cursor_locked &&
  (mouse_left_click || entered_gameplay_with_pad || pad_confirm)`.
  Pointer lock only engages while the menu is hidden and the cursor is
  currently unlocked; given that gate, capture is requested by any one of:
  `mouse_left_click` (the existing in-game left-click behavior),
  `entered_gameplay_with_pad` (the one-frame edge where the menu transitions
  from a screen to hidden while a gamepad is connected, so controller-only
  Play activation locks without a mouse click), or `pad_confirm` (a gamepad
  South/A just-pressed edge in gameplay, letting a controller recapture
  after Escape freed the cursor). A stick/button hold alone never requests
  capture, so Escape stays effective until an explicit mouse click or
  gamepad South press (and a menu transition only captures with a gamepad
  connected). Pure and deterministic. Runtime `camera_input` wiring
  (~lines 6035-6077): adds `mut menu_was_hidden: Local<bool>`; before the
  windows loop computes `menu_hidden = menu.screen == MenuScreen::Hidden`,
  `pad = gamepads.iter().next()`, `pad_connected = pad.is_some()`,
  `pad_confirm = pad.is_some_and(|p| p.just_pressed(GamepadButton::South))`,
  `entered_gameplay_with_pad = menu_hidden && !*menu_was_hidden &&
  pad_connected`, and updates `*menu_was_hidden = menu_hidden`. The window
  loop keeps Escape unlock first/unchanged
  (`if keys.just_pressed(KeyCode::Escape) && cam.locked` unlocks,
  `CursorGrabMode::None`, cursor visible), then
  `else if pointer_capture_requested(menu_hidden, cam.locked,
  mouse.just_pressed(MouseButton::Left), entered_gameplay_with_pad,
  pad_confirm)` sets `cam.locked = true`, `cursor.grab_mode =
  CursorGrabMode::Locked`, `cursor.visible = false` (identical grab/visible
  writes); mouse left-click capture is unchanged and mouse look/wheel, the
  gamepad look gate and `wrap_yaw` are unchanged. Module header gamepad
  docs (~lines 366-374) and inline comments updated. Tests
  `pointer_capture_requested_truth_table_and_guards` (~line 11915: false
  whenever the menu is not hidden or the cursor is already locked for every
  trigger combination, false with no trigger, true for each trigger alone
  and combined, determinism) and
  `pointer_capture_south_recapture_only_in_gameplay` (~line 11958: South
  recapture true in gameplay unlocked, false while locked, false in menus
  where South is menu confirm, transition capture true, no trigger false,
  composed transition/Escape/hold/South sequence) added; existing tests
  unchanged; 1068 tests at merge (1066 baseline + 2).
- **Gamepad recapture hint in the resume prompt (#1116)**: `hud.rs`
  usability gap: #1114 added automatic pointer capture with a controller
  connected and gamepad South/A recapture after Escape, but the
  cursor-unlocked resume hint still always read `CLICK TO CAPTURE MOUSE`.
  Adds documented public pure `pub fn resume_hint_text(gamepad_connected:
  bool) -> &'static str` (~line 3255, right after the unchanged
  `resume_hint_color`): `"CLICK OR PRESS A TO CAPTURE MOUSE"` when
  `gamepad_connected` is true and the exact original `"CLICK TO CAPTURE
  MOUSE"` when false. The gamepad variant only splices in `" OR PRESS A"`
  (+11 chars); left click still relocks the cursor, gamepad South (A)
  recaptures too, and both labels are single-line deterministic ASCII. Pure
  and deterministic. Runtime `update_resume_hint` (~lines 9514-9545) adds
  a read-only `gamepads: Query<&Gamepad>` parameter and widens the
  `ResumeHint` query to `(&mut Visibility, &mut TextColor, &mut Text)`,
  computes `let label = resume_hint_text(gamepads.iter().next().is_some());`
  (~line 9533), and in the per-hint loop keeps the visibility and colour
  writes unchanged while writing `**text = label.to_string()` only when
  `**text != label` (so steady-state frames do no string allocation). An
  empty `Query<&Gamepad>` (keyboard/mouse-only setups and headless/test
  apps without gamepad entities) keeps `CLICK TO CAPTURE MOUSE`. The
  visibility rule (`resume_hint_visible`), alpha pulse (`resume_hint_alpha`
  / `resume_hint_color`) and spawn text are unchanged. Module header docs
  (~lines 650-663), the `update_resume_hint` doc comment (~lines 9498-9513)
  and the `spawn_hud` comment (~lines 8127-8132, initial label is the
  keyboard default swapped on the first Update frame) updated. Test
  `resume_hint_text_switches_for_gamepad` (~line 26905: exact labels,
  `PRESS A`, single-line, deterministic, length delta 11, printable ASCII)
  added; existing tests unchanged; 1069 tests at merge (1068 baseline +
  1).
- **Gamepad scoreboard and help controls (#1118)**: `hud.rs` usability gap:
  controller players could play and navigate menus, but could not open the
  Tab-held scoreboard (no Tab on a controller) or toggle the in-game help
  overlay (H only). Adds two documented public pure helpers: `pub fn
  scoreboard_view_held(tab_held: bool, pad_select_held: bool) -> bool`
  (~line 3197, right after the unchanged `scoreboard_visible`) returning
  `tab_held || pad_select_held` (true while keyboard Tab or gamepad Select
  is held; OR, both cancel never), feeding the unchanged
  `scoreboard_visible` live-match rule; and `pub fn help_toggle_requested(key_help:
  bool, pad_start: bool) -> bool` (~line 3301, right after
  `help_overlay_text`) returning `key_help || pad_start` (true when the
  rebindable help key or gamepad Start was just pressed; OR). Runtime
  `update_hud` (~lines 8365-8394) reads the first gamepad entity once (`let
  pad = gamepads.iter().next(); let pad_select_held =
  pad.is_some_and(|p| p.pressed(GamepadButton::Select)); let pad_start =
  pad.is_some_and(|p| p.just_pressed(GamepadButton::Start));`), computes
  `show_board = scoreboard_visible(scoreboard_view_held(keys.pressed(KeyCode::Tab),
  pad_select_held), local.lobby_state == 2) && !hide_hud` (~lines
  8375-8378), and toggles the overlay with `if
  help_toggle_requested(keys.just_pressed(bindings.help), pad_start) {
  hud.help_visible = !hud.help_visible; }` (~lines 8392-8394). A missing
  gamepad entity (keyboard/mouse-only setups and headless/test apps) yields
  `None`, so keyboard behavior is identical; the menu/F10 hide gates,
  `scoreboard_visible`, `help_overlay_text` (exact 5-line text at #1118; now
  7 lines since #1124, pointer line notes `(or pad A)` since #1139) and
  gamepad menu/gameplay mappings are unchanged.
  Module header docs (~lines 60-72)
  updated. Tests `gamepad_scoreboard_select_held_truth_table_and_visible`
  (~line 15385: helper truth table, determinism, composition with
  `scoreboard_visible`: Select alone shows the scoreboard when live, not
  when not live, neither held shows nothing) and
  `gamepad_start_toggles_help_overlay_request` (~line 15429: helper truth
  table, determinism, toggle simulation) added; existing scoreboard/help
  tests unchanged; 1071 tests at merge (1069 baseline + 2).
- **Controls screen gamepad utility info line (#1120)**: `menu.rs`
  discoverability gap: #1118 added HUD gamepad controls (hold Select for the
  scoreboard, press Start to toggle the help overlay) but the Controls
  screen did not list them. `controls_lines` (~lines 214-239) now returns 19
  fixed lines, adding one entry (~line 235) immediately after `Gamepad
  menus: D-pad navigate / Left-Right adjust / A select / B back` (~line
  234) and immediately before `In-game keys: ...` (~line 236): `Gamepad
  info: Select: scoreboard / Start: help`. All existing lines/order are
  unchanged; the doc comment (~lines 202-213) mentions the fixed gamepad
  utility actions line matching `hud.rs` alongside the existing
  graphics/screenshot hotkeys, gamepad gameplay actions, gamepad menu
  navigation and fixed-order/deterministic/one-entry-per-line/read-only
  notes. The Controls panel renders `controls_lines` joined in the
  auto-sized `panel_node()`, so the 19 lines fit without layout changes;
  no gameplay/HUD code changed. Existing controls_lines tests pass
  unchanged; test `controls_lines_document_gamepad_info_line` (~line 4503:
  exact line and tokens, placement after `Gamepad menus:` and before
  `In-game keys:`, deterministic, single-line, custom keyboard bindings
  leave it fixed and keep line count) added; 1072 tests at merge (1071
  baseline + 1).
- **Distinct zone warning alert sound (#1122)**: `audio.rs` bug fix: after
  #1105 excluded both critical alerts `SfxEvent::LowHealth` and
  `SfxEvent::ZoneWarning` from variation (always neutral pitch 1.0, gain
  0.0 dB, variant 0), both still mapped to `"sfx/bong_001.ogg"` in
  `ProcessedCue::asset_path`, so the low-health warning and the
  zone-shrink warning were literally indistinguishable by ear. `asset_path`
  (~line 1356) now keeps `SfxEvent::LowHealth => "sfx/bong_001.ogg"`
  unchanged and changes `SfxEvent::ZoneWarning => "sfx/error_001.ogg"`
  (Kenney Interface Sounds error tone), with a comment (~lines 1438-1441)
  explaining that both alerts skip variation so each needs its own asset
  to stay distinguishable. `SfxEvent::PurchaseFail => n4("error")` is
  unchanged (variant 0 still resolves to `"sfx/error_001.ogg"`; sharing
  the generic error bank is fine), and priorities/groups/variation/loudness
  are unchanged (LowHealth remains Critical, ZoneWarning High). Test
  `alert_cues_use_distinct_assets` (~line 3299: LowHealth
  `Some("sfx/bong_001.ogg")`, ZoneWarning `Some("sfx/error_001.ogg")`,
  both `Some` and distinct, deterministic, variant-independent across
  variants 0..=5 for both alerts, PurchaseFail still
  `Some("sfx/error_001.ogg")`) added; existing audio tests pass unchanged;
  1073 tests at merge (1072 baseline + 1).
- **Gamepad controls in the help overlay (#1124)**: `hud.rs` usability gap:
  the in-game help overlay (opened by H or gamepad Start since #1118)
  listed only keyboard/mouse controls even though controller support was
  completed across #1099/#1108/#1114/#1118, so controller players opening
  help learned nothing about gamepad bindings. `help_overlay_text`
  (~lines 3278-3303) now returns 7 newline-separated lines (was 5): lines
  0-3 and the final `gfx: F2 quality ... F8 audio debug` line are
  byte-identical to before, and two new fixed gamepad lines sit immediately
  before the final gfx line, after line 3: line 4 `pad: LeftStick move
  RightStick look  RB fire  LB grapple  LT sprint  A jump  B slide  X
  reload  Y pick up` (two spaces between items; the gamepad labels were
  later corrected to `RT fire  LT grapple  LB sprint` in #1157) and line
  5 `pad: D-pad
  Left/Right cycle weapons  Select scoreboard  Start help`. The gfx line
  stays final (line 6) so existing `ends_with` semantics hold. Doc comment
  (~lines 3278-3287) and module header help-overlay docs (~lines 61-68)
  updated for the 7-line layout/two fixed gamepad lines;
  `help_toggle_requested`, scoreboard helpers, `update_hud` and the overlay
  spawn node are untouched. Existing test
  `help_text_mentions_fullscreen_key` (~line 22870) updated minimally for
  the intentional layout change (7 lines, `gfx_line = lines[6]`, custom
  text has 7 lines and ends with the exact gfx line; all token/order/
  rebinding/`ends_with`/line-3 utility-key assertions kept intact). New
  test `help_overlay_text_lists_gamepad_controls` (~line 22932: 7 lines;
  exact lines 4/5; line-4 tokens LeftStick move, RightStick look, RB fire,
  LB grapple, LT sprint, A jump, B slide, X reload before Y pick up; line-5
  tokens D-pad Left/Right cycle weapons, Select scoreboard before Start
  help; line 6 starts `gfx: F2 quality`; no `\r`; deterministic repeated
  equality; custom bindings keep lines 4/5 identical with gfx final) added;
  1074 tests at merge (1073 baseline + 1).
- **Controls screen pointer line gamepad lock note (#1126)**: `menu.rs`
  usability/discoverability gap: #1114/#1116 added automatic pointer capture
  with a controller connected and gamepad South (A) recapture after Esc (the
  resume hint now reads `CLICK OR PRESS A TO CAPTURE MOUSE` with a
  controller), but the Controls screen still said only `Mouse: click to
  lock / Esc to unlock`. `controls_lines` (~lines 215-238) keeps the same 19
  lines in the same order, changing only line ~232 from `Mouse: click to
  lock / Esc to unlock` to `Mouse: click to lock / Esc to unlock  |
  Gamepad: A locks` (two spaces around `|`; other 18 lines unchanged). The
  doc comment (~lines 202-214) notes the pointer line also mentions gamepad
  A locks and recaptures the pointer, keeping all existing notes. The
  Controls panel renders the joined lines in the auto-sized `panel_node()`;
  no layout or gameplay change. Existing controls tests pass unchanged; test
  `controls_lines_document_pointer_capture_line` (~line 4578: exact line
  once and tokens `Mouse: click to lock`/`Esc to unlock`/`Gamepad: A
  locks`, placed after `Help: ` and before `Gamepad: LeftStick`,
  single-line no `\n`/`\r`, deterministic repeated equality, custom keyboard
  `KeyBindings` keep the exact line and line count) added; 1075 tests at
  merge (1074 baseline + 1).
- **Manual reload dead-state guard (#1128)**: `game.rs` gameplay bug: the
  manual reload block in `fixed_tick` checked `reload_input_pressed`
  (keyboard R / gamepad West, X on Xbox, with menu gating), `ammo <
  mag_size` and `reloading <= 0.0`, but not `local.state.alive` (unlike
  `should_auto_reload`), so a dead player pressing R or gamepad West could
  start local `local.reloading` prediction, send a Reload request the
  server rejects, and emit ReloadStart/ReloadEnd audio while dead. Adds
  documented public pure `manual_reload_allowed(alive: bool, ammo: u32,
  mag_size: u32, reloading: f32) -> bool` (~line 2481, right after
  `should_auto_reload`) = `alive && ammo < mag_size && reloading <= 0.0`:
  true only when alive, magazine not full and no reload running; dead
  always false; positive or NaN `reloading` fails (`NaN <= 0.0` false);
  zero/negative passes; ammo at or above `mag_size` fails (including a
  zero-capacity magazine). Pure deterministic. `fixed_tick` (~lines
  2823-2837) now gates the unchanged body (`local.reloading =
  local.weapon.reload_s;` and the `ReliableClientEvent::Reload` send, once
  per press) on `reload_input_pressed(keys.just_pressed(bindings.reload),
  pad_reload, menu_open) && manual_reload_allowed(local.state.alive,
  local.ammo, local.weapon.mag_size, local.reloading)`, folding the #1099
  ammo-below-mag / not-reloading guards into the helper together with the
  alive requirement; auto-reload, reload audio cues, pickup, weapon cycle
  and the manual reload body are unchanged, and the module header plus
  `fixed_tick` comments are updated. Tests
  `manual_reload_allowed_guards_truth_table` (~line 11869) and
  `manual_reload_dead_guard_blocks_prediction` (~line 11892) added
  (existing tests unchanged); 1077 tests at merge (1075 baseline + 2).
- **Main-menu footer gamepad nav hints (#1130)**: `menu.rs` usability gap:
  gamepad menu navigation (#1108/#1120) worked across the main menu,
  Settings, Credits and Controls screens, but the main-menu footer hint
  listed only keyboard navigation plus F11/F12. `footer_hint_text(protocol:
  u16) -> String` (~lines 253-257) still returns one single line and now
  appends `| Pad: D-pad navigate | A select | B back` after `F12
  screenshot`: `protocol v{protocol} | Up/Down navigate | Left/Right adjust
  | Enter select | Esc back | F11 fullscreen | F12 screenshot | Pad: D-pad
  navigate | A select | B back`. Existing keyboard segments and order are
  unchanged; always single-line and deterministic. Doc comment (~lines
  249-252) updated to describe the compact gamepad navigation segment
  (D-pad navigate/adjust, A select, B back). `controls_lines`,
  `settings_hotkeys_hint`, other menu behavior and the `spawn_menu` call
  `&footer_hint_text(shared::PROTOCOL_VERSION)` (~line 2597) are
  unchanged. Existing test
  `footer_hint_text_includes_navigation_and_screenshot` (~line 4651)
  updated minimally: added tokens `Pad: D-pad navigate`, `A select`, `B
  back` and new exact-string expectation (~line 4676); existing
  determinism/single-line/token/order checks kept. New test
  `footer_hint_text_mentions_gamepad_nav` (~line 4681: protocol prefix
  `protocol v42 | Up/Down navigate` first, gamepad segment appears exactly
  once and after `F12 screenshot`, tokens `D-pad navigate`/`A select`/`B
  back`, no CR/LF, determinism, `ends_with("Pad: D-pad navigate | A select
  | B back")`) added; 1078 tests at merge (1077 baseline + 1).
- **Cancel in-flight reload prediction on death (#1132)**: `game.rs`
  gameplay bug: #1128 blocked starting manual reloads while dead, but a
  reload already in progress at death still counted down in the
  `fixed_tick` Timers block and could complete while dead, setting
  `local.ammo = local.weapon.mag_size` (stale predicted ammo/refill while
  dead). Adds documented public pure `reloading_after_death(reloading:
  f32, alive: bool) -> f32` (~line 2499, right after
  `manual_reload_allowed`): if `!alive || !reloading.is_finite()` returns
  exactly `0.0`, else `reloading.max(0.0)`; dead clears any in-flight
  timer (including non-finite/negative values) to exactly `0.0`, alive
  preserves finite positive timers and clamps negatives to `0.0`, clearing
  NaN/infinities defensively. Pure deterministic. `fixed_tick` (~lines
  2816-2828) runs
  `local.reloading = reloading_after_death(local.reloading, local.state.alive);`
  immediately before the unchanged `if local.reloading > 0.0` decrement
  and `local.ammo = local.weapon.mag_size` refill, so while dead the timer
  clears to `0.0` and never refills `local.ammo` on the death tick; the
  existing `reload_transition` edge (`~lines 2873-2878`, `local.was_reloading`
  -> not reloading) emits `ReloadEnd` once, matching a weapon-switch
  cancel. Auto-reload (`should_auto_reload`), manual reload
  (`manual_reload_allowed`/`reload_input_pressed`), transition/audio
  helpers and `was_reloading` handling unchanged; module header and
  `fixed_tick` comments updated. Tests
  `reloading_after_death_clears_dead_timers_and_guards` (~line 11958:
  alive 1.5 -> 1.5, 0.0 -> 0.0, -0.2 -> 0.0, 1e9 -> 1e9; dead
  1.5/0.0/-0.2 -> 0.0; non-finite `[NAN, INFINITY, NEG_INFINITY]` alive or
  dead -> 0.0; determinism bits) and
  `dead_player_reload_timer_cannot_refill_ammo` (~line 11983: simulates
  the Timers block; dead start reloading 1.0, ammo 0, mag 30 -> one step
  clears timer and ammo stays 0 over 20 steps; alive contrast reloading
  1.0, ammo 0, mag 30 with dt 0.5 -> 0.5 ammo 0 then dt 0.5 -> 0.0 ammo
  30; dead mid-reload clears 1.0 -> 0.0; deterministic) added (existing
  tests unchanged); 1080 tests at merge (1078 baseline + 2). The death
  cancel's `ReloadEnd` was later suppressed by #1143 (see the #1143 bullet
  below: `reload_audio_transition` returns `None` while dead while
  `was_reloading` still resets unconditionally).
- **Low-ammo pulse urgency (#1134)**: `hud.rs` completes the urgent
  warning pulse family (low-health vignette #1097, health bar/readout
  #1101, LowHealth audio cadence #1093, low-shield bar #1110): the
  low-ammo warning pulse rate previously stayed fixed per weapon across
  the low band (quarter-magazine threshold down to empty); it now
  accelerates up to 1.5x as ammo approaches zero while per-weapon base
  rates and pure raw-`t` helper behavior stay unchanged. Adds public
  `AMMO_LOW_PULSE_URGENT_SCALE: f32 = 1.5` (~line 1270, right after the
  unchanged `AMMO_PULSE_RAD_PER_S = 7.0`; max runtime tempo scale near
  an empty magazine, 1.0 at the low-band threshold rising to 1.5x at
  zero ammo) and documented public pure
  `ammo_pulse_urgency_scale(ammo: u32, mag_size: u32) -> f32` (~line
  5461, right after `low_ammo_pulse_rate_for`): `mag_size == 0` returns
  1.0; `low = (mag_size / 4).max(1)` (same threshold as runtime
  `low_ammo`); `ammo > low` returns 1.0; else `d = 1.0 - (ammo as f32 /
  low as f32).clamp(0.0, 1.0)`, cubic smoothstep `s = d * d * (3.0 -
  2.0 * d)` and returns `1.0 + (AMMO_LOW_PULSE_URGENT_SCALE - 1.0) * s`
  (`1.0 + 0.5 * s`). Values: mag 0 -> 1.0; mag 8 (low 2): ammo 0 -> 1.5,
  1 -> 1.25, 2 -> 1.0, 3..=8/100 -> 1.0; mag 4 (low 1): 0 -> 1.5,
  1+ -> 1.0; mag 1: 0 -> 1.5, 1 -> 1.0; mag 30 (low 7): 7 -> 1.0,
  0 -> 1.5, 5 -> 1.0 + 0.5 * s (~1.0991), 8 -> 1.0, 1 in (1.4, 1.5);
  bounded 1.0..=1.5, non-increasing as ammo rises toward the threshold,
  continuous at the threshold, finite, deterministic and pure. Runtime
  wiring in `update_hud` (~lines 8900-8907) computes `let ammo_t = t *
  ammo_pulse_urgency_scale(local.ammo, local.weapon.mag_size);` right
  after `low_ammo` and originally passed `ammo_t` instead of raw `t` to
  three of the four low-ammo colour calls: `ammo_bar_color_for_eased`
  (~line 8936, ammo-panel bar fill), `ammo_sub_color_for` (~line 9341,
  ammo subline) and `weapon_slots_color_for` (~line 9374, weapon slot
  strip); the big central ammo counter (`ammo_color_for`) was missed here
  and still received raw `t` until #1142, which passes `ammo_t` there too
  (see the #1142 bullet below). The reload branch ignores `t`;
  healthy/not-low colours unchanged; the interact prompt, crosshair,
  health, shield, vignette and fonts keep raw `t`; per-weapon pulse rate
  scales stay inside the colour helpers; the pure colour helpers
  (`ammo_bar_low_color_for`, `ammo_bar_color_for_eased`,
  `ammo_sub_color_for`, `weapon_slots_color_for`, `ammo_color_for` and
  base helpers) keep their raw-`t` behavior unchanged. Module docs,
  `AMMO_PULSE_RAD_PER_S` / `AMMO_LOW_PULSE_URGENT_SCALE` docs and
  `update_hud` comments updated. Tests
  `ammo_pulse_urgency_scale_guards_and_values` (~line 28564: all value
  cases/thresholds/bounds/monotonic sweep/determinism) and
  `ammo_pulse_urgency_accelerates_low_ammo_phase` (~line 28624:
  urgency-scaled phase changes the ammo subline/weapon slots/ammo bar
  colours at low ammo vs raw `t`, while threshold/healthy parity holds)
  added (existing tests unchanged); 1082 tests at merge (1080 baseline +
  2).
- **Gamepad D-pad adjust guard (#1135)**: `menu.rs` bug fix: #1108's
  gamepad menu path ran `action_for(screen, selected, pad_adj)` on any
  screen when D-pad Left/Right was pressed, so on Main D-pad Left/Right
  activated the selected row (could start a match or quit) and on
  Credits/Controls it triggered Back. Adds documented public pure
  `gamepad_adjust_allowed(screen: MenuScreen) -> bool` (~lines 924-930,
  right after `menu_gamepad_adjust` and before `menu_selection_after_nav`):
  returns `screen == MenuScreen::Settings` (true only for Settings; false
  for Main, Credits, Controls and Hidden), deterministic. `menu_keyboard`
  (~lines 1030-1039) gates the pad adjust block with `if pad_adj != 0 &&
  gamepad_adjust_allowed(menu.screen) { ... }` (comment updated), so
  D-pad Left/Right only adjusts Settings value rows and never activates
  Main rows or triggers Back on other screens; D-pad Up/Down navigation,
  South (A) confirm/activation on every screen, East (B) back on non-Main
  screens and keyboard ArrowLeft/ArrowRight behavior (activate Main rows,
  adjust Settings) are unchanged; `menu_keyboard` docs (~lines 943-956)
  updated. Test `gamepad_adjust_allowed_only_on_settings` (~line 7039:
  only Settings true across all five screens, determinism,
  Main/Credits/Controls reject the nonzero adjust delta, Settings D-pad
  Left -1 allowed, both pressed cancels and neither stays 0) added
  (existing tests unchanged); 1083 tests at merge (1082 baseline + 1).
- **Gamepad D-pad adjust row guard (#1137)**: `menu.rs` bug fix: #1135
  restricted D-pad Left/Right adjustment to Settings, but Settings
  non-value rows 11 (Reset to defaults) and 12 (Back) ignore `dir` in
  `action_for`, so D-pad Left/Right with Reset or Back selected still
  fired ResetDefaults / Back. Adds documented public pure
  `gamepad_adjust_row_allowed(screen: MenuScreen, row: usize) -> bool`
  (~line 940, right after `gamepad_adjust_allowed`): returns
  `gamepad_adjust_allowed(screen) && row <= 10` (Settings value rows
  0..=10 -- Quality, AA, Scale, Resolution, Fullscreen toggle, Master,
  Music, Sfx, Sensitivity, Fov, Fx density -- true; Settings rows 11/12/13
  and `usize::MAX` false; non-Settings rows 0..=12 false), deterministic.
  `menu_keyboard` (~line 1048) gates the pad adjust block with `if
  pad_adj != 0 && gamepad_adjust_row_allowed(menu.screen, menu.selected)
  { ... }` (body unchanged; comment updated), so D-pad Left/Right never
  fires Reset (row 11) or Back (row 12), which require explicit A/South
  confirm (or B/Esc for Back); D-pad Up/Down navigation, South confirm,
  East back and keyboard ArrowLeft/ArrowRight behavior (activate Main
  rows, adjust Settings) are unchanged; `menu_keyboard` docs (~lines
  958-967) updated. Test `gamepad_adjust_row_allowed_only_value_rows`
  (~line 7114: Settings 0..=10 true, 11/12/13/`usize::MAX` false,
  non-Settings rows 0..=12 false, determinism, composition with
  `menu_gamepad_adjust(false, true) == 1` skipping Reset/Back while Fov
  row 9 allowed, `gamepad_adjust_allowed(Settings)` true) added (existing
  tests unchanged); 1084 tests at merge (1083 baseline + 1). The `row <=
  10` threshold is later widened to `row <= 12` by #1140 (new UI/Ambience
  volume rows at 11/12, Reset/Back moved to 13/14).
- **Gamepad pointer-lock hint in the help overlay (#1139)**: `hud.rs`
  usability/discoverability gap: gamepad South (A) locks/recaptures the
  pointer (#1114/#1116), the Controls pointer line notes it (#1126) and
  the resume hint says `CLICK OR PRESS A TO CAPTURE MOUSE` (#1116), but
  help overlay line 3 still said only `click: lock mouse  Esc: unlock`
  despite the two fixed gamepad lines added in #1124. `help_overlay_text`
  (~lines 3318-3333, doc comment ~lines 3304-3316) keeps the 7-line layout
  and changes only line 3's prefix to `click: lock mouse (or pad A)  Esc:
  unlock`; the rest of line 3 (rebindable debug/help, F10 HUD, F11
  fullscreen, F12 screenshot), lines 0-2, fixed gamepad lines 4-5 and the
  final gfx line 6 are byte-identical. Module header help-overlay docs
  (~lines 61-72) updated; `help_toggle_requested`, `update_hud`, overlay
  spawn node and gameplay unchanged (the help toggle is later menu-gated
  via `help_toggle_in_game` in #1145). Existing tests
  `help_text_mentions_fullscreen_key` (~line 22937) and
  `help_overlay_text_lists_gamepad_controls` (~line 22999) pass unchanged;
  test `help_overlay_text_mentions_gamepad_pointer_lock` (~line 23068:
  7 lines, exact pointer substring, ordered line-3 tokens, no `\r`, exact
  lines 4-6, determinism, custom bindings keep `(or pad A)` and `F2: help`)
  added; 1085 tests at merge (1084 baseline + 1).
- **Settings UI and Ambience volume rows (#1140)**: `menu.rs` usability
  gap: `PersistedSettings`/`AudioSettings` already persisted and applied
  `ui` (default 0.8) and `ambience` (default 0.35) via
  `AudioBus::Ui`/`AudioBus::Ambience`, but the Settings screen had no
  rows to adjust them. `VolumeKind` (~line 816) gains `Ui` and `Ambience`
  mapping to `AudioBus::Ui`/`AudioBus::Ambience` (~lines 830-831);
  `row_count(Settings)` 13 -> 15 (~line 868); `action_for` (~lines
  877-908) keeps rows 0..=10 unchanged, row 11 -> `MenuAction::Volume(
  VolumeKind::Ui, dir)`, row 12 -> `MenuAction::Volume(VolumeKind::
  Ambience, dir)`, row 13 -> `ResetDefaults`, row 14 -> `Back`.
  `handle_menu_action` (~lines 1210-1222) persists `user.persisted.ui` /
  `user.persisted.ambience` alongside the live bus write; `SettingKind`
  (~line 1501) gains `Ui`/`Ambience`, and `setting_value_text` (~lines
  3294-3301) formats `{}%` from live `AudioSettings` or persisted values.
  `spawn_menu` (~lines 2909-2951) spawns `UI volume` (row 11,
  `SettingKind::Ui`) and `Ambience volume` (row 12,
  `SettingKind::Ambience`) and moves Reset to defaults to 13 and Back to
  14; the 15-row Settings panel is compacted to fit 720p (settings panel
  `row_gap` 7 -> 4 px ~line 2796, `setting_row` height 36 -> 32 px
  ~line 2102, inner button height 34 -> 30 px ~line 2122, doc comment
  updated). `gamepad_adjust_row_allowed` (~line 947) threshold `row <=
  10` -> `row <= 12` (~line 948), so rows 0..=12 (including the new
  volume rows) adjust via D-pad Left/Right while Reset (13) and Back (14)
  stay blocked and require explicit A/South (or B/Esc for Back); doc
  comments on `gamepad_adjust_row_allowed` and `menu_keyboard` updated
  for rows 0..=12. Existing tests updated intentionally:
  `fx_density_action_handler_cycles_and_saves` (~line 3700),
  `action_map_covers_every_row` (~line 4127) and
  `gamepad_adjust_row_allowed_only_value_rows` (~line 7297: Settings
  0..=12 true; 13/14/15/`usize::MAX` false; non-Settings rows 0..=14
  false; composition allows 11/12 and Fov 9, skips 13/14). New tests
  `settings_rows_include_ui_and_ambience_volumes` (~line 4227: row_count
  15; row 11 Ui +/-1, row 12 Ambience +/-1, 13 Reset, 14 Back, 15 None;
  rows 5..=10 original mappings),
  `volume_kind_buses_cover_all_audio_buses` (~line 4293: all five
  VolumeKind buses match AudioBus::Master/Music/Sfx/Ui/Ambience) and
  `setting_value_text_formats_ui_and_ambience` (~line 4302: persisted
  defaults 80%/35%, persisted overrides 50%/40%, live AudioSettings
  20%/60% wins, deterministic) added; 1088 tests at merge (1085 baseline
  + 3).
- **Big ammo counter urgency wiring fix (#1142)**: `hud.rs` bug fix/gap:
  #1134 added `ammo_t = t * ammo_pulse_urgency_scale(local.ammo,
  local.weapon.mag_size)` and passed it to three low-ammo colour calls
  (`ammo_bar_color_for_eased`, `ammo_sub_color_for`,
  `weapon_slots_color_for`) but missed the fourth low-ammo colour call,
  the big central ammo counter (`ammo_color_for`), which still received
  raw `t`, so the big digits did not accelerate near an empty magazine
  like the other three HUD elements. `update_hud`'s big ammo branch
  (~lines 9293-9307) now calls `c.0 = ammo_color_for(local.reloading >
  0.0, low_ammo, local.state.alive, ammo_t, &local.weapon.id);` (~lines
  9300-9306; the phase argument at ~line 9304 was raw `t`), with the
  comment updated: per-frame low-ammo pulse tempo accelerates near empty
  via `ammo_t = t * ammo_pulse_urgency_scale` matching the ammo-panel
  bar, subline and weapon slots, while the reloading amber and healthy
  white branches ignore phase time. The `ammo_t` formula (~line 8907) and
  the other three call sites are unchanged (bar ~line 8936, subline
  ~line 9341, slots ~line 9374); all four pure colour helpers
  (`ammo_color_for`, `ammo_sub_color_for`, `weapon_slots_color_for`,
  `ammo_bar_color_for_eased`) still take raw `t` and are unchanged. Docs
  and comments corrected from "three low-ammo pulsing elements" to all
  four (big central ammo counter digits, ammo panel bar, ammo subline,
  weapon slot strip) in the module header (~lines 177-184),
  `AMMO_PULSE_RAD_PER_S` / `AMMO_LOW_PULSE_URGENT_SCALE` docs (~lines
  1256-1277), `ammo_pulse_urgency_scale` docs (~lines 5460-5472), the
  `update_hud` `ammo_t` comment (~lines 8901-8907) and the branch
  comments. Test `ammo_urgency_accelerates_big_ammo_counter_phase`
  (~line 28738: empty mag 0/30 at base rifle crest time `t = PI/2/7`,
  `ammo_time = t * scale0` advances past raw `t` and the
  `ammo_color_for(false, true, true, ..., "rifle")` colours differ by
  `> 1e-3`; threshold 7/30 scale 1.0 gives bit-exact raw `t` and colour
  parity; reloading and healthy/not-low branches ignore phase time with
  parity vs raw `t`; deterministic repeated colour; per-weapon sanity
  sniper/smg using each weapon's own crest rate) added (existing tests
  unchanged); 1089 tests at merge (1088 baseline + 1).
- **Dead reload-cue suppression (#1143)**: `game.rs` bug fix: after #1132
  cleared the in-flight reload timer on death via `reloading_after_death`,
  the unchanged `reload_transition` edge emitted `ReloadEnd` while dead (a
  metal click on death; any stale alive-to-dead edge could too). Adds
  documented public pure `reload_audio_transition(was_reloading: bool,
  reloading: f32, alive: bool) -> Option<bool>` (~line 2557, right after
  `reload_transition`): returns `None` when `!alive` (suppressing the
  death-cancel cue and stale alive-to-dead edges), else
  `reload_transition(was_reloading, reloading)` exactly, so alive reload
  starts, natural completion, weapon-switch cancels and server
  AmmoUpdate / WeaponState resyncs emit `ReloadStart` / `ReloadEnd` as
  before. Pure deterministic; `reload_transition` unchanged (~line 2541).
  `fixed_tick`'s reload audio block (~lines 2906-2911) matches
  `reload_audio_transition(local.was_reloading, local.reloading,
  local.state.alive)` to `SfxEvent::ReloadStart` / `SfxEvent::ReloadEnd` /
  no-op; `local.was_reloading = local.reloading > 0.0;` (~line 2911) is
  still unconditionally updated so death clears the flag and no phantom
  `ReloadEnd` fires on respawn. `reloading_after_death` (~line 2850),
  auto/manual reload starts, alive finish/cancel and server sync cues are
  unchanged. Module header, `LocalPlayer.was_reloading` doc and
  `reloading_after_death` / `fixed_tick` comments updated. Tests
  `reload_audio_transition_suppresses_dead_cues` (~line 12097: alive edge
  table start/in-progress/idle/end/NaN matches `reload_transition` and
  expected edges; dead always `None` even for edges that are `Some` alive;
  repeated determinism) and
  `death_cancelled_reload_emits_no_audio_and_resets_was_flag` (~line
  12136: dead in-flight reload 1.0 cleared to 0.0 emits `None`;
  `was_reloading` resets false; next alive tick emits `None` no phantom
  `ReloadEnd`; alive cancel and natural completion still emit
  `Some(false)`; stale alive-to-dead edge suppressed) added (existing
  tests unchanged); 1091 tests at merge (1089 baseline + 2).
- **Help overlay toggle gated to gameplay (#1145)**: `hud.rs` bug fix:
  `update_hud` fed the combined `help_toggle_requested(key_help,
  pad_start)` (keyboard help key or gamepad Start just-pressed) straight
  into `hud.help_visible = !hud.help_visible` even while a menu screen was
  open. HUD panels are hidden by the menu gate while any menu is open, so
  pressing H or gamepad Start in a menu invisibly flipped `help_visible`,
  and closing the menu then unexpectedly revealed (or failed to reveal)
  the help overlay; gamepad Start is documented as help only during
  gameplay. Adds documented public pure
  `help_toggle_in_game(key_help: bool, pad_start: bool, menu_open: bool)
  -> bool` (~lines 3351-3363, right after `help_toggle_requested`):
  returns `!menu_open && help_toggle_requested(key_help, pad_start)`, so
  any open menu suppresses the toggle completely while gameplay matches
  `help_toggle_requested` exactly; combining inputs through that helper
  keeps it runtime-used. `update_hud` (~line 8481) now wires `if
  help_toggle_in_game(keys.just_pressed(bindings.help), pad_start,
  menu_open) { hud.help_visible = !hud.help_visible; }`, with `menu_open`
  computed at ~lines 8445-8447 as `menu.as_deref().is_some_and(|m| m.screen
  != crate::menu::MenuScreen::Hidden)`. While a menu is open the existing
  `help_visible` is preserved (hidden by the menu gate, restored as-is on
  close) with no hidden state flip; `help_toggle_requested` (~line 3347),
  help text/scoreboard/F10/debug systems are unchanged. Module header docs
  (~lines 61-65) and nearby gamepad-edge/toggle comments (~lines 8451-8455,
  8477-8480) updated for the gameplay-only gate. Test
  `help_toggle_blocked_while_menu_open` (~line 15568, right after existing
  `gamepad_start_toggles_help_overlay_request` ~line 15532: all four
  (key, Start) pairs suppressed with `menu_open` true, gameplay parity
  with `help_toggle_requested` and exact truth table, determinism,
  runtime-mirroring state simulation where menu-open Start/H leave help
  false, gameplay Start opens, menu-open Start preserves open state and
  gameplay H closes) added; existing `gamepad_start_toggles_help_overlay_
  request` unchanged; 1092 tests at merge (1091 baseline + 1).
- **Volume persistence without audio resource (#1147)**: `menu.rs` bug fix:
  `MenuAction::Volume(kind, dir)` (~lines 1239-1254) updated the live audio
  bus and `user.persisted.<bus>` only inside `if let Some(a) = audio`, so
  when the optional `AudioSettings` resource was absent (headless, disabled
  audio or failed audio init) pressing a volume row was a no-op on
  persisted settings yet still set `changed = true` and saved the unchanged
  value (the Settings readout falls back to persisted values without
  audio, so rows never moved). Adds two private pure helpers right after
  `cycle_volume` (~lines 1080-1084): `fn volume_setting(p:
  &PersistedSettings, kind: VolumeKind) -> f32` (~lines 1090-1098: Master
  -> `p.master`, Music -> `p.music`, Sfx -> `p.sfx`, Ui -> `p.ui`,
  Ambience -> `p.ambience`) and `fn set_volume_setting(p: &mut
  PersistedSettings, kind: VolumeKind, v: f32)` (~lines 1104-1112:
  matching assignment, stores `v` verbatim and lets
  `PersistedSettings::sanitize` handle range/NaN on save). The arm now
  reads `cur` from live `a.bus_volume(kind.bus())` when audio is present
  else `volume_setting(&user.persisted, kind)`, computes `next =
  cycle_volume(cur, dir)`, always writes persisted via
  `set_volume_setting(&mut user.persisted, kind, next)`, and when audio is
  present also calls `a.set_bus_volume(kind.bus(), next)`, then sets
  `changed = true`. Volume rows always step and save, with live bus and
  persisted in lockstep when audio exists; behavior with audio present is
  unchanged (normal flow persisted == audio bus). `cycle_volume`,
  `setting_value_text`, `action_for`, the Settings layout and other arms
  are unchanged. Tests `volume_setting_helpers_cover_all_kinds` (~line
  4157: defaults master 1.0/music 0.25/sfx 1.0/ui 0.8/ambience 0.35,
  per-kind isolation, round-trip, verbatim NaN and 1.5, deterministic
  reads), `volume_action_persists_without_audio_resource` (~line 4210:
  headless no-audio App, all five kinds dir -1 give 0.9/0.15/0.9/0.7/0.25
  with isolation, disk reload, `PendingAction` consumed, Music 0.25 +1 ->
  0.35 and "35%" readout, Master 1.0 +1 wraps to 0.0) and
  `volume_action_updates_audio_and_persisted_together` (~line 4305:
  headless App with `AudioSettings`, Sfx 0.5 -> 0.6 -> 0.7 -> 0.6, live
  bus and persisted match, other buses/fields unchanged, disk reload)
  added (existing tests unchanged); 1095 tests at merge (1092 baseline
  + 3).
- **Debug overlay toggle gated to gameplay (#1149)**: `hud.rs` bug fix,
  exact analogue of #1145: `update_hud` toggled `hud.debug_visible` on the
  raw `if keys.just_pressed(bindings.debug)` edge even while a menu screen
  was open. The debug overlay is hidden by the menu gate while any menu is
  open, so pressing the debug key (default F1, rebindable) in a menu
  invisibly flipped `debug_visible`, and closing the menu then unexpectedly
  revealed (or failed to reveal) the debug overlay. Adds documented public
  pure `debug_toggle_in_game(key_debug: bool, menu_open: bool) -> bool`
  (~lines 3366-3382, right after `help_toggle_in_game` ~line 3365): returns
  `!menu_open && key_debug`, so any open menu suppresses the toggle
  completely while gameplay matches the raw key edge exactly; pure and
  deterministic. `update_hud` (~line 8497) now wires `if
  debug_toggle_in_game(keys.just_pressed(bindings.debug), menu_open) {
  hud.debug_visible = !hud.debug_visible; }`, with `menu_open` computed at
  ~lines 8465-8467 as `menu.as_deref().is_some_and(|m| m.screen !=
  crate::menu::MenuScreen::Hidden)`. While a menu is open the existing
  `debug_visible` is preserved (hidden by the menu gate, restored as-is on
  close) with no hidden state flip; the `debug_visible: true` default
  (~line 1630), debug overlay contents, F10 `hud_hidden` toggle and help
  toggle are unchanged. Module header docs (~lines 61-67) and debug-overlay
  spawn comment (~lines 8198-8200) updated to note the gameplay-only/
  menu-gated toggle. Test `debug_toggle_blocked_while_menu_open` (~line
  15662, right after existing `help_toggle_blocked_while_menu_open`
  ~line 15591: truth table `(false,false)=false`, `(true,true)=false`,
  `(false,true)=false`, `(true,false)=true`; exhaustive gameplay parity
  `debug_toggle_in_game(key, false) == key` and menu suppression;
  determinism; runtime-mirroring state simulation mirroring `if
  debug_toggle_in_game(..) { hud.debug_visible = !.. }` from both the true
  default and a previously hidden false, where menu-open presses (one and
  two) leave state unchanged, the old ungated toggle contrast flips, a
  gameplay press flips, a menu-open press preserves visibility and close
  plus gameplay press flips back) added; existing tests unchanged; 1096
  tests at merge (1095 baseline + 1; rebased onto dfee5ad).
- **Gamepad trigger hold auto-fire for automatic weapons (#1151)**:
  `game.rs` bug fix: gamepad RightTrigger was sampled only as a
  just-pressed edge (`pad_fire_edge`), and `want_fire` checked only
  `mouse.pressed(MouseButton::Left)` for automatic weapons, so holding RT
  with an automatic weapon (default rifle `automatic: true`) fired one shot
  per trigger press instead of sustained automatic fire; mouse and
  semi-auto behavior unchanged. Adds documented public pure
  `fire_wanted(fire_edge: bool, automatic: bool, mouse_held: bool,
  pad_held: bool) -> bool` (~lines 2583-2585, right after
  `reload_audio_transition`): returns `fire_edge || (automatic &&
  (mouse_held || pad_held))`. A fresh edge always wants to fire (subject to
  the existing cooldown/ammo/reload/alive/pointer-lock gates); automatic
  weapons also fire while mouse LMB or gamepad RT is held; semi-auto
  ignores both holds; dry-fire uses only `fire_edge` via `dry_fire_edge`,
  so holding an automatic trigger on an empty or reloading weapon stays
  silent. `fixed_tick` input sampling (~lines 3092-3126) adds
  `let mut pad_fire_held = false;` beside `pad_fire_edge` and sets
  `pad_fire_held = pad.pressed(GamepadButton::RightTrigger) ||
  pad.get(GamepadButton::RightTrigger).unwrap_or(0.0) > 0.3`
  (digital-or-analog, mirroring sprint) inside the gamepad block, clearing
  both `pad_fire_edge` and `pad_fire_held` while dead and while
  `menu_open`; the fire block (~lines 3297-3315) computes `let fire_edge =
  mouse.just_pressed(MouseButton::Left) || pad_fire_edge;` and `let
  want_fire = fire_wanted(fire_edge, local.weapon.automatic,
  mouse.pressed(MouseButton::Left), pad_fire_held);` before the unchanged
  `cam.locked` / alive / cooldown / reload / `ammo > 0` gates, and the
  dry-fire block (~line 3434) still receives only `fire_edge`. Fire comment
  and module-header gamepad action docs (~lines 399-407) updated. Test
  `fire_wanted_holds_automatic_on_gamepad` (~line 12120: edge truth table;
  semi-auto ignores all holds; automatic pad/mouse hold cases; determinism
  across all 16 input combinations; 4-tick held-RT simulation yields 4 fire
  requests, held mouse 4, semi-auto 1; edge false + RT held wants fire but
  `dry_fire_edge` is false so dry-fire stays silent) added; existing tests
  unchanged; 1097 tests at merge (1096 baseline + 1; rebased onto 31fc05e).
- **F10 HUD-hide toggle gated to gameplay (#1153)**: `hud.rs` bug fix,
  exact analogue of #1145 and #1149: `update_hud` toggled `hud.hud_hidden`
  on the raw `if keys.just_pressed(KeyCode::F10)` edge even while a menu
  screen was open. The HUD is already hidden by the menu gate while any menu
  is open, so pressing F10 (the clean-screenshot HUD hide/show toggle) in a
  menu invisibly flipped `hud_hidden`, and closing the menu then unexpectedly
  showed the HUD hidden (or failed to restore it), persisted into the
  gameplay gates that read `hud.hud_hidden` (`hud_visible`, resume hint,
  reload bar). Adds documented public pure
  `hud_toggle_in_game(key_f10: bool, menu_open: bool) -> bool` (~lines
  3391-3407, right after `debug_toggle_in_game` ~line 3387): returns
  `!menu_open && key_f10`, so any open menu suppresses the toggle completely
  while gameplay matches the raw F10 key edge exactly; pure and
  deterministic. `update_hud` moved the existing `let menu_open =
  menu.as_deref().is_some_and(|m| m.screen != crate::menu::MenuScreen::Hidden);`
  (~lines 8485-8487) above the F10 block (single definition kept) and wires
  `if hud_toggle_in_game(keys.just_pressed(KeyCode::F10), menu_open) {
  hud.hud_hidden = !hud.hud_hidden; }` (~lines 8488-8494). `hide_hud =
  !hud_visible(menu_open, hud.hud_hidden)` (~line 8497) is unchanged; while a
  menu is open the existing `hud_hidden` is preserved (hidden by the menu
  gate, restored as-is on close) with no hidden state flip; the
  `hud_hidden: false` default and gameplay F10 behavior are unchanged.
  Module header docs, `HudState::hud_hidden` field doc, `hud_visible` doc and
  `update_hud` F10/hide-gate comments updated; no other helpers/gates
  touched. Test `hud_toggle_blocked_while_menu_open` (~line 15780, right
  after existing `debug_toggle_blocked_while_menu_open` ~line 15689: truth
  table `(false,false)=false`, `(true,true)=false`, `(false,true)=false`,
  `(true,false)=true`; exhaustive gameplay parity
  `hud_toggle_in_game(key, false) == key` and menu suppression; determinism
  for every input pair; runtime-mirroring state simulation from both
  `hud_hidden=false` and `true` where menu-open presses leave state
  unchanged, a gameplay press flips, a menu-open press preserves, two
  menu-open presses in a row do not toggle, the ungated-flip contrast flips,
  and a gameplay press flips back) added; existing tests unchanged; 1098
  tests at merge (1097 baseline + 1; rebased onto 4d70923).
- **Keyboard ArrowLeft/ArrowRight Settings row guard (#1155)**: `menu.rs`
  bug fix, keyboard analogue of #1137 (which had only guarded the gamepad
  D-pad): `menu_keyboard` ran `action_for(menu.screen, menu.selected, ±1)`
  for ArrowLeft/ArrowRight on any row, so on Settings an arrow while Reset
  to defaults (row 13) was highlighted immediately fired ResetDefaults
  (wiping and saving all settings), and Back (row 14) immediately left
  Settings. Adds documented public pure `menu_arrow_row_allowed(screen:
  MenuScreen, row: usize) -> bool` (~lines 971-976, right after
  `gamepad_adjust_row_allowed`): true for Main/Credits/Controls on any row
  (documented Enter/Space/arrow activation shortcuts unchanged), otherwise
  delegates to `gamepad_adjust_row_allowed(screen, row)` (Settings value
  rows 0..=12 only; rows 13 Reset, 14 Back and any row >= 13 false; Hidden
  false), keeping the gamepad guard runtime-used; deterministic.
  `menu_keyboard` (~lines 1068-1086) gates both arrow blocks with
  `menu_arrow_row_allowed(menu.screen, menu.selected)` (bodies unchanged;
  inline comment added), so Settings keyboard arrows only adjust value
  rows 0..=12 and Reset/Back require explicit Enter/Space confirm (Back
  also Esc); Enter/Space/pad_confirm confirm path unchanged. Stale inline
  D-pad comment (~lines 1087-1089) fixed from rows 0..=10 / Reset 11 /
  Back 12 to the current 15-row layout (Settings value rows 0..=12;
  D-pad Left/Right must never fire Reset 13 or Back 14; Main/Credits/
  Controls unchanged). `menu_keyboard` doc comment (~lines 989-1008) and
  module header updated. Tests added:
  `menu_arrow_row_allowed_guards_settings_reset_and_back` (~line 7628:
  Settings 0..=12 true; 13/14/15/`usize::MAX` false; Main/Credits/Controls
  0..=14 true; Hidden false; determinism; composition with
  `gamepad_adjust_row_allowed`) and
  `menu_keyboard_arrows_skip_settings_reset_and_back_rows` (~line 7799:
  headless `keyboard_tick_app` App; Settings Reset 13/Back 14 arrows skip
  with pending None and no `UiClick`; UI volume row 11 + ArrowRight and
  Ambience row 12 + ArrowLeft adjust with `UiClick`; Enter/Space confirm
  Reset/Back with `UiClick`; Esc silent Back; Main row 0 ArrowRight Play,
  Credits/Controls row 0 arrow Back with `UiClick`); existing tests
  unchanged; 1100 tests at merge (1098 baseline + 2; rebased onto
  b34450e).
- **Help overlay gamepad button labels corrected (#1157)**: `hud.rs` bug
  fix: line 4 of `help_overlay_text` (~lines 3338-3353, format string
  ~line 3340) said `RB fire  LB grapple  LT sprint`, but `fixed_tick` in
  `game.rs` (~lines 3101-3106) samples `RightTrigger` (RT) for fire,
  `LeftTrigger` (LT) for grapple and `LeftTrigger2` (LB, the left bumper)
  for sprint (Bevy/gilrs mapping: analog triggers LeftTrigger/RightTrigger,
  bumpers LeftTrigger2/RightTrigger2). Controller players following the
  overlay pressed RB (unbound), LB (actually sprint) and LT (actually
  grapple). Line 4 now reads `pad: LeftStick move  RightStick look  RT
  fire  LT grapple  LB sprint  A jump  B slide  X reload  Y pick up`;
  the rest of line 4, lines 0-3, 5 and 6, double spacing and the 7-line
  layout are byte-identical, and no `game.rs` bindings changed. Doc
  comment (~lines 3323-3337, noting the Bevy/gilrs mapping ~lines
  3331-3333) and module header (~lines 74-76) updated. Existing tests
  `help_overlay_text_lists_gamepad_controls` (~line 23333) and
  `help_overlay_text_mentions_gamepad_pointer_lock` (~line 23480) updated
  minimally to the corrected labels; new test
  `help_overlay_text_gamepad_labels_match_bindings` (~line 23402: exact
  corrected line 4, `RT fire`/`LT grapple`/`LB sprint` present, old and
  swapped labels `RB fire`/`LB grapple`/`LT sprint`/`RB grapple`/`RT
  grapple`/`LT fire` absent, strictly increasing token order, unchanged
  lines 5-6, no `\r`, 7 lines, custom-bindings parity, determinism)
  added; 1101 tests at merge (1100 baseline + 1; rebased onto 6637421).
  The Controls screen line in `menu.rs` still read `RB fire (tap) / LB
  grapple / LT sprint` at this merge (separate PR pending; corrected in
  #1159, see the #1159 entry below).
- **Controls screen gamepad button labels corrected (#1159)**: `menu.rs`
  bug fix: the Controls screen gamepad mapping line (~lines 215-245,
  format string ~line 245, in `pub fn controls_lines(b: &KeyBindings) ->
  Vec<String>` ~lines 215-251) still read `Gamepad: LeftStick move /
  RightStick look / RB fire (tap) / LB grapple / LT sprint / A jump / B
  slide`, mislabeling the controller bindings and carrying a stale
  `(tap)` note. `fixed_tick` in `game.rs` samples `RightTrigger` (RT) for
  fire, `LeftTrigger` (LT) for grapple and `LeftTrigger2` (LB, the left
  bumper) for sprint (Bevy/gilrs mapping: analog triggers
  LeftTrigger/RightTrigger, bumpers LeftTrigger2/RightTrigger2), and
  since #1151 holding RT auto-fires automatic weapons (semi-auto still
  fires on press only), so the `(tap)` note was obsolete. Controller
  players following Controls pressed RB (unbound), LB (actually sprint)
  and LT (actually grapple). The line now reads `Gamepad: LeftStick move
  / RightStick look / RT fire / LT grapple / LB sprint / A jump / B
  slide` (was `... RB fire (tap) / LB grapple / LT sprint ...`); the
  other 18 lines, order, the 19-line total and all `game.rs` bindings are
  unchanged (#1157 already fixed the in-game help overlay labels in
  `hud.rs`; #1159 completes the Controls screen). The `controls_lines` doc
  comment (~lines 210-226) was extended to list the fixed gamepad
  gameplay actions matching `game.rs` (RT fire, LT grapple, LB sprint, X
  reload, Y loot pickup, D-pad Left/Right weapon cycle) and the
  Bevy/gilrs names (`RightTrigger` = RT fire, `LeftTrigger` = LT grapple,
  `LeftTrigger2` = LB sprint). Existing tests
  `controls_lines_lists_every_binding` (~lines 4678-4680, tokens now `RT
  fire`/`LT grapple`/`LB sprint`) and
  `controls_lines_document_gamepad_mapping` (~line 4881, exact new
  string) updated minimally; new test
  `controls_lines_gamepad_labels_match_bindings` (~lines 4893-4950: 19
  lines, exact mapping line, `RT fire`/`LT grapple`/`LB sprint` present,
  stale `RB fire`/`LB grapple`/`LT sprint`/`(tap)` absent, strictly
  increasing token indices, adjacent `Gamepad actions:`/`Gamepad menus:`/
  `Gamepad info:` lines exact-unchanged, custom keyboard bindings keep the
  corrected fixed mapping, determinism) added; 1102 tests at merge (1101
  baseline + 1; rebased onto f8a41e9).
- **Slide-end cue suppressed while dead (#1161)**: `game.rs` bug fix: the
  shared movement dead-step forces `move_state` from `Sliding` to `Dead`
  when a player dies mid-slide, so the raw edge `prev_move_state ==
  MoveState::Sliding && predicted.move_state != MoveState::Sliding` was
  true on the death tick and `fixed_tick` pushed `SfxEvent::SlideEnd`
  (cloth foley) while dead — analogous to the death-cancelled reload
  audio fixed in #1143 (timer cancel in #1132). Adds documented public
  pure `slide_end_cue(prev: MoveState, now: MoveState, alive: bool) ->
  bool` (~lines 2621-2635, at ~line 2633 right after
  `entered_move_state`): returns `alive && prev == MoveState::Sliding &&
  now != MoveState::Sliding`, so dead players never emit `SlideEnd`
  (Sliding -> Dead silent, all dead pairs false), alive exits from
  `Sliding` (Walk/Sprint/Airborne/Mantling, even Dead with `alive = true`
  in the pure helper) emit, and Sliding -> Sliding or non-slide pairs do
  not. Pure deterministic. `fixed_tick` (~lines 3237-3247, comment)
  wires `if slide_end_cue(local.prev_move_state, predicted.move_state,
  local.state.alive) { audio_q.push_event(SfxEvent::SlideEnd); }`;
  `local.prev_move_state = predicted.move_state;` (~line 3318) is still
  unconditional, so after a death cancel prev is `Dead` and no stale edge
  fires `SlideEnd` on respawn. Alive slide ends are unchanged;
  `entered_move_state`, `grapple_released` (death stays an intentional
  `GrappleRelease` case), reload cues and other audio untouched. Tests
  `slide_end_cue_suppresses_dead_cancel_and_keeps_alive_edges` (~line
  13640: alive exit/silent table, all state pairs with `alive = false`
  false including Sliding -> Dead, determinism) and
  `death_mid_slide_cancel_emits_no_slide_end_and_updates_prev_state`
  (~line 13684: alive cancel emits, death mid-slide Sliding -> Dead
  silent while old raw edge is true, prev updated to Dead, respawn edges
  from Dead silent, alive natural-end parity) added; existing tests
  unchanged; 1104 tests at merge (1102 baseline + 2; no rebase needed at
  d302745).
- **Sun-disc breathing pulse eased (#1163)**: `sky.rs` graphics polish: the
  slow sun-disc breath previously used the raw sine shapes
  (`sun_pulse_scale`, `sun_pulse_tint`) so crest/trough had abrupt slope
  shoulders; runtime now uses cubic-smoothstep-eased display curves (zero
  slope at crest and trough), keeping the legacy raw helpers unchanged and
  wiring new eased runtime helpers into the visual system. Adds documented
  pure public `sun_breath_weight_eased(t)` (~line 709, after
  `sun_glare_flicker`): non-finite -> 0.5; raw `w = 0.5 + 0.5 * sin(t *
  SUN_PULSE_RATE)` clamped 0..=1 mapped through `w*w*(3 - 2w)`, bounded
  0..=1, equal to raw at crest/trough/zero crossings, symmetric
  `e(0.5) = 0.5`; `sun_pulse_scale_eased(t)` (~line 725): non-finite ->
  1.0, else `1.0 + SUN_PULSE_AMP * (2.0 * weight - 1.0)`, bounded
  0.985..=1.015, matching legacy `sun_pulse_scale` at crest/trough/crossings;
  `sun_pulse_tint_eased(t)` (~line 739): non-finite ->
  `SUN_TINT_NEUTRAL_RGB`, neutral-to-warm lerp on eased weight, `r >= g >=
  b`; composed `sun_pulse_scale_at_eased(t)` (~line 819, after legacy
  `sun_glare_warm_tint_at`): non-finite -> 1.0, else eased scale times
  `sun_glare_flicker(t)`, bounded ~0.9505..=1.0505; and
  `sun_glare_warm_tint_at_eased(t)` (~line 838): non-finite ->
  `SUN_TINT_NEUTRAL_RGB`, else eased tint times flicker plus the same
  additive warm boost `k = SUN_GLARE_WARM_AMP * s` with `s = 0.5 + 0.5 *
  sin(t * SUN_GLARE_FLICKER_RAD_PER_S)` split `[1.0, 0.5, 0.15]` (at t=0
  `[1.09, 1.03, 0.939]`). `pulse_sun_disc` (~lines 1493-1494) wires `let
  scale = Vec3::splat(sun_pulse_scale_at_eased(t)); let tint =
  sun_glare_warm_tint_at_eased(t);` (was `sun_pulse_scale_at` /
  `sun_glare_warm_tint_at`); module header and `pulse_sun_disc` doc updated.
  Legacy `sun_pulse_scale`, `sun_pulse_tint`, `sun_pulse_scale_at`,
  `sun_pulse_tint_at` and `sun_glare_warm_tint_at` are unchanged for
  compatibility/tests (with `#[allow(dead_code)]` comments where only tests
  call them); constants, clouds/dome/fog untouched. Tests added (3):
  `sun_pulse_eased_matches_legacy_at_peaks_and_guards_non_finite` (~line
  2581), `sun_glare_warm_tint_at_eased_layers_flicker_and_warm_shift`
  (~line 2692) and `sun_pulse_eased_composed_scale_stays_in_bounds` (~line
  2756); 1107 tests at merge (1104 baseline + 3; rebased onto a88a8ee).
- **Zone-wall alpha breathing pulses eased (#1165)**: `zone_fx.rs` graphics
  polish: the wall alpha breathing previously used the raw sine pulses
  (`wall_alpha_pulse` outside 0.65..=1.0 at `ZONE_WALL_PULSE_RAD_PER_S`
  5.0, `wall_inside_pulse` inside 0.88..=1.0 at
  `ZONE_WALL_INSIDE_RAD_PER_S` 0.9, linearly mixed by
  `wall_shimmer_alpha_blend`); runtime now maps the clamped raw phase
  `s = 0.5 + 0.5 * sin(t * rate)` through the cubic smoothstep
  `e = s*s*(3 - 2s)` for zero slope at crest/trough and a faster upper
  shoulder, matching the legacy curves at crest/trough/midpoint crossings.
  Adds documented public pure `wall_alpha_pulse_eased(t, outside)` (~line
  417: non-finite `t` or `!outside` -> 1.0, else bounded [0.65, 1.0],
  periodic `TAU / 5.0`), `wall_inside_pulse_eased(t)` (~line 439:
  non-finite -> 1.0, else bounded [0.88, 1.0], periodic `TAU / 0.9`) and
  `wall_shimmer_alpha_blend_eased(t, blend)` (~line 461: same guards/blend
  semantics as the legacy blend — non-finite `t` -> 1.0, non-finite
  `blend` -> inside eased, clamp 0..=1, `b <= 0` inside eased, `b >= 1`
  outside eased, linear interpolation between — bounded [0.65, 1.0]).
  `update_zone_wall` (~line 926) wires
  `wall_shimmer_alpha_blend_eased(time.elapsed_secs(), danger)` for
  runtime `alpha` (was `wall_shimmer_alpha_blend`);
  `wall_base_color_flash_breath` already takes `alpha` and has no internal
  pulse, so no eased tint helper was needed and tint/flash/height math is
  unchanged. Module header, `wall_danger_blend_eased` and
  `update_zone_wall` docs updated; legacy helpers and constants unchanged.
  Tests added (3):
  `wall_alpha_pulse_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 1517), `wall_inside_pulse_eased_bounds_and_guards` (~line 1568),
  `wall_shimmer_alpha_blend_eased_blends_bounds_and_guards` (~line 1611);
  1110 tests at merge (1107 baseline + 3; rebased onto 761a828).
- **Dead-state equip cue suppressed (#1166)**: `game.rs` bug fix: the
  `net_recv` `WeaponState` arm played `SfxEvent::Equip` on any authoritative
  equipped-id difference from the locally predicted weapon even while the
  local player was dead (e.g. a respawn loadout reset sending `WeaponState`
  while dead played the equip cue click), the same dead-state audio family
  as reload cues (#1128/#1132/#1143) and slide-end foley (#1161). Adds
  documented public pure `equip_audio_cue(prev_id: &str, new_id: &str,
  alive: bool) -> bool` (~lines 2614-2628, fn at ~line 2626 right after
  `weapon_equip_changed`): returns `alive &&
  weapon_equip_changed(prev_id, new_id)`; dead never emits, alive matches
  `weapon_equip_changed` exactly. `net_recv` `WeaponState` arm (~lines
  3911-3924) computes `let equip_changed = equip_audio_cue(&local.weapon.id,
  &equipped, local.state.alive);` while `local.apply_weapon_state(...)`
  still applies the authoritative inventory unconditionally, then
  `if equip_changed { audio_q.push_event(SfxEvent::Equip); }`; comment and
  docs on `weapon_equip_changed`/the arm updated. Optimistic equip cues in
  `fixed_tick` were already gated by `can_interact = !menu_open && alive`;
  alive syncs, `weapon_equip_changed` and its `weapon_equip_changed_edges`
  test unchanged. Tests added (2):
  `equip_audio_cue_suppresses_dead_authoritative_equips` (~line 13628) and
  `dead_weapon_state_sync_is_silent_but_alive_sync_emits` (~line 13659);
  1109 tests at merge on base 761a828 (1107 + 2); main 430a01a carries
  #1165 (+3) + #1166 (+2) = 1112 tests expected.
- **Ambient mote twinkle breath eased (#1168)**: `ambient_fx.rs` graphics
  polish: the runtime mote twinkle previously used raw sine tempo shapes
  (`mote_twinkle_tempo`, `mote_size_scale_tempo`, `mote_tint_tempo`), so
  crests/troughs turned sharply; runtime now maps the clamped raw normalized
  phase `s = (0.5 + 0.5 * sin(t * rate + phase)).clamp(0, 1)` through the
  cubic smoothstep `e = s*s*(3 - 2s)` for zero slope at crest and trough and
  a faster upper shoulder, matching the legacy curves at crest/trough/
  crossings. Adds private `mote_twinkle_phase_tempo(index, t)` (~line 591:
  `phase = hash_unit(index, 0x54_00) * TAU`, `rate = MOTE_TWINKLE_RATE *
  mote_twinkle_rate_scale(index)`) and documented public pure
  `mote_twinkle_tempo_eased(index, t)` (~line 610: non-finite -> 1.0, else
  `MOTE_TWINKLE_MIN + (1 - MOTE_TWINKLE_MIN) * e`, bounded [0.65, 1.0],
  periodic `TAU / rate`), `mote_size_scale_tempo_eased(index, t)` (~line 628:
  non-finite -> 1.0, else `MOTE_SIZE_TWINKLE_MIN + (1 -
  MOTE_SIZE_TWINKLE_MIN) * e`, bounded [0.8, 1.0], matches legacy at crest
  1.0, trough `MOTE_SIZE_TWINKLE_MIN`, crossings 0.9) and
  `mote_tint_tempo_eased(index, t)` (~line 646: non-finite -> base
  `mote_color(index)` tint, else `cool_k = MOTE_TINT_COOL_PULL * (1 - e)`,
  `warm_k = MOTE_TINT_WARM_PULL * e`, channels `base + (cool - base) *
  cool_k + (warm - base) * warm_k`, finite 0..=1). `update_motes` (~lines
  884-892) wires `*alpha = a * mote_twinkle_tempo_eased(index, t);`,
  `*size = mote_size_scale_tempo_eased(index, t);` and tints
  `std::array::from_fn(|index| mote_tint_tempo_eased(index, t))`;
  positions/drift/sway/gust/wrap/fade and mesh loops unchanged. Module
  header and `update_motes`/helper docs updated; legacy raw tempo helpers
  `mote_twinkle_tempo`, `mote_size_scale_tempo` and `mote_tint_tempo`
  unchanged (now `#[allow(dead_code)] // legacy raw tempo helpers kept for
  compatibility and tests`), base-tempo helpers unchanged. Tests added (3):
  `mote_twinkle_tempo_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 2347),
  `mote_size_and_tint_tempo_eased_match_legacy_at_peaks_and_guard_bounds`
  (~line 2445) and `mote_tempo_eased_runtime_stays_in_legacy_bounds` (~line
  2547); 1115 tests at merge (1112 baseline + 3; rebased onto 72b7fd6).
- **Loot highlight breathing pulse eased (#1170)**: `loot_visual.rs` graphics
  polish: the highlighted floor-loot slot's runtime breathing (hover lift,
  crate scale, marker-beam scale) previously used the raw per-weapon sine
  (`loot_highlight_pulse_for` and `_for` wrappers), so crests/troughs turned
  sharply; runtime now maps the clamped raw normalized phase
  `w = (0.5 + 0.5 * sin(t * LOOT_HIGHLIGHT_PULSE_RATE * rate_scale)).clamp(0, 1)`
  through the cubic smoothstep `e = w*w*(3 - 2w)` and re-centres to
  `pulse_eased = (2e - 1) * LOOT_HIGHLIGHT_PULSE_AMP * amp_scale`, giving zero
  slope at crest and trough and faster shoulders while matching the legacy
  pulse at crest/trough/crossings. Adds documented public pure helpers right
  after `loot_highlight_beam_scale_for` (~lines 688-743):
  `loot_highlight_pulse_for_eased(weapon_id, t)` (~line 699; non-finite ->
  0.0, bounded `+-(AMP * amp_scale)`, periodic, finite, deterministic),
  `loot_highlight_lift_for_eased(weapon_id, highlighted, t)` (~line 714;
  non-highlighted -> 0.0, else `LOOT_HIGHLIGHT_LIFT_M * (1 + pulse_eased /
  (AMP * amp_scale))`, bounded `0..=2*LOOT_HIGHLIGHT_LIFT_M`, non-finite ->
  static `LOOT_HIGHLIGHT_LIFT_M`), `loot_highlight_scale_for_eased` (~line
  726; non-highlighted -> 1.0, else `loot_highlight_scale(true) * (1 +
  pulse_eased)`, non-finite -> static highlighted base) and
  `loot_highlight_beam_scale_for_eased` (~line 738; non-highlighted ->
  `Vec3::ONE`, else `loot_highlight_beam_scale(true) * (1 + pulse_eased)`,
  non-finite -> static highlighted base). `update_loot_visuals` (~lines 889,
  903, 927) wires the eased lift/scale/beam helpers; beam keeps
  `loot_highlight_beam_scale_for_eased * loot_beam_weapon_scale *
  Vec3::splat(loot_beam_shimmer_for(...))` so shimmer, beam
  position/float, wobble, spin and visibility stay unchanged. Module header and
  runtime comments updated; legacy `loot_highlight_*_for`,
  `loot_beam_scale_for` and weapon-agnostic raw helpers unchanged (now
  `#[allow(dead_code)]` where runtime no longer calls them). Tests added (3):
  `loot_highlight_pulse_for_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 2835), `loot_highlight_lift_scale_beam_eased_bounds_and_guards`
  (~line 2936) and `loot_highlight_eased_parity_and_shimmer_unchanged` (~line
  3131); 1118 tests at merge (1115 baseline + 3; rebased onto 5b33201).
- **Grapple marker breathing pulses eased (#1172)**: `grapple_aim.rs` graphics
  polish: the grapple aim marker and attached-anchor marker runtime idle size
  pulses previously fed the raw sine helpers (`grapple_aim_marker_scale`,
  `grapple_anchor_marker_scale`) into `update_grapple_aim` /
  `update_grapple_anchor`; runtime now maps clamped normalized phase
  `w = (0.5 + 0.5 * sin(t * rate)).clamp(0, 1)` through cubic smoothstep
  `e = w*w*(3 - 2w)` and re-centres `s_e = 2e - 1`, giving zero slope at crest
  and trough and faster shoulders while matching legacy at crest/trough/
  crossings. Adds documented public pure helpers right after the legacy
  helpers: `grapple_aim_marker_scale_eased(t)` (~line 318; non-finite ->
  `GRAPPLE_AIM_MARKER_SIZE_M` 0.11 exactly, else `SIZE * (1 + AMP * s_e)` with
  rate 6.0 / amp 0.18, bounded 0.0902..=0.1298, period `TAU / 6.0`, finite,
  deterministic) and `grapple_anchor_marker_scale_eased(t)` (~line 529;
  non-finite -> `GRAPPLE_ANCHOR_MARKER_SIZE_M` 0.15 exactly, anchor rate 3.2 /
  amp 0.12, bounded 0.132..=0.168, period `TAU / 3.2`). `update_grapple_aim`
  (~line 908) wires `tf.scale =
  Vec3::splat(grapple_aim_marker_scale_eased(t) * pop);` and
  `update_grapple_anchor` (~line 1045) wires `tf.scale =
  Vec3::splat(grapple_anchor_marker_scale_eased(t) * pop);`; existing eased
  appear/attach pop, glow, spin and wobble composition stay untouched. Module
  header and both update-system docs updated; legacy raw helpers unchanged
  (now `#[allow(dead_code)] // legacy raw pulse helper kept for compatibility
  and tests; runtime uses ..._eased`). Tests added (3):
  `grapple_aim_marker_scale_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 1195), `grapple_anchor_marker_scale_eased_parity_bounds_and_non_finite`
  (~line 1468) and `grapple_marker_pulse_eased_runtime_composes_with_eased_pop`
  (~line 1547); 1121 tests at merge (1118 baseline + 3; rebased onto b3702c6).
- **Main-menu splash pulse eased (#1174)**: `menu.rs` graphics polish: the
  splash text's runtime idle pulse group (scale, tint, rotation tilt,
  vertical bob) previously fed raw sine helpers into `pulse_splash`; runtime
  now maps clamped normalized phase `w = (0.5 + 0.5 * sin(t *
  SPLASH_PULSE_RAD_PER_S)).clamp(0.0, 1.0)` through cubic smoothstep `e =
  w*w*(3 - 2w)` and re-centres `2*e - 1`, giving zero slope at crest/trough
  and faster shoulders while matching legacy at crest/trough/crossings.
  Adds documented public pure helpers right after `splash_pulse_bob_px`
  (~lines 2408-2487): `splash_breath_weight_eased(t)` (~line 2417;
  non-finite -> 0.5, else `e`, bounded 0..=1),
  `splash_pulse_scale_eased(t)` (~line 2433; non-finite -> 1.0, else
  `1.0 + SPLASH_PULSE_AMP * (2e - 1)`, bounded 0.91..=1.09),
  `splash_pulse_tint_eased(t)` (~line 2447; non-finite ->
  `SPLASH_TINT_BASE_RGB`, else base->crest lerp with `s =
  splash_breath_weight_eased(t)`), `splash_pulse_rotation_deg_eased(t)`
  (~line 2467; non-finite -> `SPLASH_BASE_ROT_DEG` -14.0, else `BASE +
  SPLASH_ROT_AMP_DEG * (2e - 1)`, bounded -16.5..=-11.5) and
  `splash_pulse_bob_px_eased(t)` (~line 2482; non-finite -> 0.0, else
  `SPLASH_BOB_AMP_PX * (2e - 1)`, bounded -2..=2). `pulse_splash` (~lines
  2625-2628) wires the four eased helpers; transforms, `-bob` Y sign and
  `TextColor` change-gating unchanged. Module header, constant docs and
  `pulse_splash` doc updated; legacy raw splash helpers unchanged (now
  `#[allow(dead_code)] // legacy raw splash helpers kept for compatibility
  and tests; runtime uses ..._eased`); wordmark/footer-hint/backdrop systems
  and helpers untouched. Tests added (3):
  `splash_pulse_eased_scale_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 6086), `splash_pulse_eased_tint_rotation_bob_parity_and_bounds`
  (~line 6171) and `splash_pulse_eased_runtime_consistency_and_in_phase_crests`
  (~line 6335); 1124 tests at merge (1121 baseline + 3; rebased onto 25ca1f1).
- **HUD resume hint and interact prompt pulses eased (#1176)**: `hud.rs`
  graphics polish: the cursor-unlocked resume hint alpha breath and the
  floor-loot interact prompt subline colour breath previously used raw sine
  shapes; runtime now maps clamped normalized phase `w = (0.5 + 0.5 * sin(t *
  rate)).clamp(0.0, 1.0)` through cubic smoothstep `e = w*w*(3 - 2w)`, giving
  zero slope at crest/trough and faster shoulders while matching legacy at
  crest/trough/crossings. Adds documented public pure helpers:
  `resume_hint_alpha_eased(t)` (~line 3324; non-finite -> 1.0, else
  `RESUME_HINT_PULSE_MIN_ALPHA + (1 - MIN) * e` at
  `RESUME_HINT_PULSE_RATE` 3.0, bounded 0.65..=1.0),
  `resume_hint_color_eased(t)` (~line 3337; `RESUME_HINT_RGB` with eased
  alpha, non-finite -> full opacity) and `interact_prompt_color_eased(t)`
  (~line 7016; non-finite -> trough `INTERACT_PROMPT_BASE_RGB`, else
  per-channel sRGB `BASE + (CREST - BASE) * e` at
  `INTERACT_PROMPT_PULSE_RAD_PER_S` 4.0, opaque, bounded base..crest,
  midpoint `(0.89, 0.915, 0.81)` at `t = 0`). `update_hud` (~line 9479) wires
  `interact_prompt_color_eased(t)` and `update_resume_hint` (~line 9796)
  wires `resume_hint_color_eased(time.elapsed_secs())`; spawn
  `resume_hint_color(0.0)` (~line 8362) unchanged. Module header,
  `update_resume_hint` and `update_hud` docs updated; legacy helpers
  unchanged (`interact_prompt_color` now
  `#[allow(dead_code)] // legacy raw pulse helper kept for compatibility
  and tests`). Tests added (3):
  `resume_hint_alpha_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 27844), `resume_hint_color_eased_matches_rgb_and_uses_eased_alpha`
  (~line 27904) and
  `interact_prompt_color_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 23165); 1127 tests at merge (1124 baseline + 3; rebased onto
  2759fd1).
- **Atmosphere fog and daylight breaths eased (#1178)**: `render.rs` graphics
  polish: the fog span/tint breath (`fog_breath_scale`, `fog_breath_span`,
  `fog_color_at`) and daylight sun/ambient tint breath (`sun_color_at`,
  `ambient_color_at`) previously fed raw sine shapes into `breathe_fog` /
  `breathe_daylight`; runtime now maps clamped normalized phase `w = (0.5 +
  0.5 * sin(t * rate)).clamp(0.0, 1.0)` through cubic smoothstep `e =
  w*w*(3 - 2*w)`, giving zero slope at crest/trough and faster shoulders
  while matching legacy at crest/trough/crossings. Adds documented public
  pure eased fog helpers right after `fog_color_at` (~lines 621-697):
  `fog_breath_scale_eased(t)` (~line 633; non-finite -> 1.0, else `1.0 +
  FOG_BREATH_AMP * (2e - 1)`, bounded 0.985..=1.015 at rate 0.31),
  `fog_breath_span_eased(start, end, t)` (~line 653; same base-span
  sanitisation/ordering as legacy, both endpoints scaled by the eased scale,
  non-finite `t` returns sanitised base span) and `fog_color_at_eased(t)`
  (~line 682; non-finite -> static midpoint `(0.72, 0.80, 0.90)`, else sRGB
  lerp `FOG_TINT_COOL_RGB` -> `FOG_TINT_WARM_RGB` with `e`, `t = 0`
  midpoint `e = 0.5`). Adds documented public pure eased daylight helpers
  right after `ambient_color_at` (~lines 1320-1400): `sun_color_at_eased(t)`
  (~line 1359; non-finite -> `sun_color()`, else `SUN_LIGHT_COOL_RGB` ->
  `SUN_LIGHT_WARM_RGB` lerp with `e` at `SUN_LIGHT_BREATH_RAD_PER_S` 0.37)
  and `ambient_color_at_eased(t)` (~line 1384; non-finite ->
  `ambient_color()`, else `AMBIENT_LIGHT_COOL_RGB` -> `AMBIENT_LIGHT_WARM_RGB`
  lerp with `e` at `AMBIENT_LIGHT_BREATH_RAD_PER_S` 0.27); both midpoints
  at `t = 0` equal their static base. Runtime wiring: `breathe_daylight`
  (~lines 2794, 2799) uses `sun_color_at_eased(t)` /
  `ambient_color_at_eased(t)` (illuminance/brightness/transforms
  unchanged); `breathe_fog` (~lines 2814-2815) uses
  `fog_breath_span_eased(start, end, t)` / `fog_color_at_eased(t)` (linear
  falloff only). Module header, constant/helper docs updated; legacy raw
  helpers unchanged (all five `#[allow(dead_code)] // legacy raw fog/daylight
  atmosphere helper kept for compatibility and tests; runtime uses
  ..._eased`). Shoulder checks are directional per channel (fog blue, sun
  green/blue, ambient blue move opposite to warm). Tests added (3):
  `fog_breath_eased_scale_and_span_match_legacy_at_peaks_and_guard_non_finite`
  (~line 3525), `fog_color_at_eased_parity_bounds_and_non_finite` (~line
  3625) and
  `daylight_colors_eased_match_legacy_at_peaks_and_guard_non_finite`
  (~line 4189); 1130 tests at merge (1127 baseline + 3; rebased onto
  aea6735).
- **Main-menu wordmark, footer hint and backdrop breaths eased (#1180)**:
  `menu.rs` graphics polish: the remaining main-menu idle breathing
  overlays -- wordmark tint+scale (rate 1.4), footer hint tint+bob (rate
  1.75) and backdrop alpha (rate 0.9) -- previously fed raw sine helpers
  (`wordmark_tint`, `wordmark_color`, `wordmark_breath_scale`,
  `footer_hint_tint`, `footer_hint_color`, `footer_hint_bob_px`,
  `menu_backdrop_alpha`, `menu_backdrop_color`) into `pulse_wordmark` /
  `pulse_footer_hint` / `breathe_menu_backdrop`; runtime now maps clamped
  normalized phase `w = (0.5 + 0.5 * sin(t * rate)).clamp(0.0, 1.0)`
  through cubic smoothstep `e = w*w*(3 - 2*w)` (private `smoothstep01` at
  ~line 2636), giving zero slope at crest/trough and faster shoulders while
  matching legacy at crest/trough/crossings, continuing the splash pulse
  easing (#1174). Adds documented public pure helpers (~lines 2640-2775):
  `wordmark_tint_eased(t)` (~line 2651; non-finite ->
  `WORDMARK_TINT_BASE_RGB` `[0.90, 0.90, 0.92]`, else base -> crest
  `[1.0, 1.0, 1.0]` lerp with `e`, `t = 0` midpoint `(0.95, 0.95, 0.96)`),
  `wordmark_color_eased(t)` (~line 2667),
  `wordmark_breath_scale_eased(t)` (~line 2680; non-finite -> 1.0, else
  `1.0 + WORDMARK_BREATH_SCALE_AMP * (2e - 1)`, bounded 0.975..=1.025),
  `footer_hint_tint_eased(t)` (~line 2700; non-finite ->
  `FOOTER_HINT_TINT_BASE_RGB` `[0.65, 0.65, 0.68]`, else base -> crest
  `[0.82, 0.84, 0.90]` lerp, `t = 0` midpoint `(0.735, 0.745, 0.79)`),
  `footer_hint_color_eased(t)` (~line 2719), `footer_hint_bob_px_eased(t)`
  (~line 2735; non-finite -> 0.0, else `FOOTER_HINT_BOB_PX * e` bounded
  0..=1.5, crest 1.5, trough 0, `t = 0` 0.75), `menu_backdrop_alpha_eased(t)`
  (~line 2754; non-finite -> 0.40, else `0.40 + 0.05 * (2e - 1)`, bounded
  0.35..=0.45) and `menu_backdrop_color_eased(t)` (~line 2768; fixed
  `MENU_BACKDROP_RGB` with eased alpha). Runtime wiring: `pulse_wordmark`
  (~lines 2824-2825), `pulse_footer_hint` (~lines 2852-2853, keeping `-bob`
  Y sign and change-gating) and `breathe_menu_backdrop` (~line 2877) use
  the eased helpers; spawn static `menu_backdrop_color(0.0)` (~line 2947)
  and splash easing (#1174) untouched. Module header, constant docs and
  system docs updated; legacy raw helpers unchanged (six unused by runtime
  now `#[allow(dead_code)] // legacy raw menu-breath helper kept for
  compatibility and tests`; `menu_backdrop_alpha` / `menu_backdrop_color`
  stay live via spawn). Tests added (3):
  `wordmark_breath_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 7356),
  `footer_hint_breath_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 7546) and
  `menu_backdrop_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 7729); 1133 tests at merge (1130 baseline + 3; rebased onto
  e6e7aa8).
- **HUD colour pulses eased (#1182)**: `hud.rs` graphics polish:
  enemy-target crosshair tick pulse (`CROSS_TARGET_PULSE_RAD_PER_S` 3.0),
  compass/status outside-zone warning pulse (`COMPASS_WARN_PULSE_RAD_PER_S`
  6.0) and grapple ready/reject pulses (`GRAPPLE_READY_PULSE_RAD_PER_S`
  3.0 / `GRAPPLE_REJECT_PULSE_RAD_PER_S` 9.0) now use cubic-smoothstep
  eased display curves `e = w*w*(3 - 2*w)` on clamped normalized sine `w =
  (0.5 + 0.5 * sin(t * rate)).clamp(0.0, 1.0)`, matching legacy at
  crest/trough/crossings with zero slope at both extremes. Adds seven
  documented public pure eased helpers:
  `crosshair_target_pulse_color_eased(t)` (~line 5090; non-finite ->
  `CROSS_TARGET_COLOR`, sRGBA lerp including alpha, `t = 0` midpoint
  `(1.0, 0.415, 0.30, 0.975)`, alpha 0.95..=1.0),
  `crosshair_color_at_eased(...)` (~line 5137; eased target pulse, else
  unchanged `crosshair_color`), `compass_warn_pulse_color_eased(t)` (~line
  6441; non-finite -> `status_color(true)` trough fallback, sRGB lerp to
  `COMPASS_WARN_PULSE_COLOR`, `t = 0` midpoint `(1.0, 0.45, 0.315)`),
  `compass_color_at_eased(outside, live, t)` (~line 6483),
  `status_color_live_at_eased(outside, live, zone_remain, t)` (~line 6568),
  `grapple_ready_pulse_color_eased(t)` (~line 7803; non-finite ->
  `GRAPPLE_READY_COLOR`) and `grapple_line_color_at_eased(phase,
  rejected_timer, t)` (~line 7849; active rejection eased reject pulse,
  non-finite `t` rests at legacy midpoint, non-Ready delegates to
  `grapple_line_color`, Ready uses eased ready pulse). Runtime wiring
  `update_hud` (~lines 9387, 9752, 9850, 9864). Legacy raw helpers and
  wrappers unchanged under `#[allow(dead_code)]` for compatibility/tests.
  Module/function/runtime comments updated. Tests added (3):
  `crosshair_target_pulse_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 15333), `compass_warn_pulse_eased_and_wrappers_match_legacy`
  (~line 21274) and `grapple_pulse_eased_matches_legacy_for_ready_and_reject`
  (~line 27163); 1136 tests at merge (1133 baseline + 3; rebased onto
  180fe2c).
- **Zone-wall tint and height breaths eased (#1183)**: `zone_fx.rs`
  graphics polish continuing the eased alpha pulses (#1165): vertical
  height breath (`ZONE_WALL_HEIGHT_BREATH_AMP` 0.012, rate 1.7) and outside
  danger tint breath (`ZONE_WALL_DANGER_TINT_BREATH_AMP` 0.08, rate
  `ZONE_WALL_PULSE_RAD_PER_S` 5.0) now use cubic-smoothstep-eased display
  curves `e = w*w*(3 - 2*w)` on clamped normalized sine `w = (0.5 + 0.5 *
  sin(t * rate)).clamp(0.0, 1.0)`, matching legacy at peaks/crossings with
  zero slope at crest/trough. Adds four documented public pure eased
  helpers: `zone_wall_height_breath_eased(t)` (~line 308; non-finite ->
  1.0, `1 + AMP * (2e - 1)` bounded 0.988..=1.012),
  `wall_tint_breath_scale_eased(t, blend)` (~line 784; non-finite `t` ->
  1.0, finite blend clamped 0..=1 else 0.0, `b <= 0` -> exactly 1.0, else
  `1 + AMP * b * (2e - 1)` bounded 0.92..=1.08 at `b = 1`),
  `wall_tint_rgb_flash_breath_eased(blend, flash, t)` (~line 824; unchanged
  `wall_tint_rgb_flash` tint scaled per channel) and
  `wall_base_color_flash_breath_eased(blend, alpha, flash, t)` (~line 859;
  `Color::linear_rgba`, alpha non-finite -> 1.0, finite clamp 0..=1).
  Runtime wiring `update_zone_wall`: height ~line 1061, material colour
  ~line 1067; eased alpha pulse, flash easing, danger blend and
  transform/visibility/write guards untouched. Module/helper/system comments
  updated; legacy raw `zone_wall_height_breath`, `wall_tint_breath_scale`,
  `wall_tint_rgb_flash_breath`, `wall_base_color_flash_breath` unchanged
  under `#[allow(dead_code)]`. Tests added (3):
  `zone_wall_height_breath_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 1337), `wall_tint_breath_scale_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 2953) and `zone_wall_flash_breath_eased_parity_bounds_and_alpha_guard`
  (~line 3055); 1136 tests at merge on base 180fe2c (1133 baseline + 3);
  main 651dfbc carries both merged code PRs (#1182 + #1183), expected 1139
  tests.
- **Grapple rope pulse and flicker eased (#1185)**: `game.rs` graphics
  polish: attached gizmo rope base-to-glow pulse (`GRAPPLE_ROPE_PULSE_RAD_PER_S`
  6.0) and quick energy flicker (`GRAPPLE_ROPE_FLICKER_AMP` 0.07 at
  `GRAPPLE_ROPE_FLICKER_RAD_PER_S` 23.0) now use cubic-smoothstep-eased
  display curves `e = w*w*(3 - 2*w)` on clamped normalized sine `w = (0.5 +
  0.5 * sin(t * rate)).clamp(0.0, 1.0)`, matching legacy at
  crest/trough/crossings with zero slope at both extremes. Adds three
  documented public pure eased helpers right after `grapple_rope_color_at`
  (~lines 7565-7631): `grapple_rope_color_eased(t)` (~line 7581; non-finite
  -> `GRAPPLE_ROPE_BASE_COLOR`, sRGB lerp base (1.0, 0.62, 0.2) -> glow
  (1.0, 0.86, 0.48), opaque, periodic `TAU / 6.0`),
  `grapple_rope_flicker_eased(t)` (~line 7607; non-finite -> 1.0, `1 + AMP *
  (2e - 1)` bounded 0.93..=1.07) and `grapple_rope_color_at_eased(t)` (~line
  7624; non-finite -> base colour, eased pulse RGB times eased flicker,
  alpha preserved). Runtime wiring `draw_grapple` (~line 7662). Module, helper
  and runtime comments updated; legacy raw `grapple_rope_color`,
  `grapple_rope_flicker`, `grapple_rope_color_at` unchanged under
  `#[allow(dead_code)]`. Tests added (3):
  `grapple_rope_color_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 19966),
  `grapple_rope_flicker_eased_matches_legacy_at_peaks_and_guards_non_finite`
  (~line 20065) and
  `grapple_rope_color_at_eased_composes_eased_pulse_and_flicker` (~line
  20117); 1142 tests at merge (1139 baseline + 3; rebased onto e45bcc0).

## Milestones
Built in parallel branches/PRs per user instruction (overrides plan's
one-at-a-time gate). Milestone 0 = skeleton on `main`.
