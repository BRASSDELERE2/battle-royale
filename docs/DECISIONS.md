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
- Downloaded assets (plan ASSETS: download, never create): 324 files
  with manifest+hashes (Kenney CC0 packs; Tabasco gunshots CC-BY 3.0 per
  in-zip license over the page's CC0 tag). Remaining gaps (grapple/
  whiz/ambience sounds, skin archetypes, weapon viewmodel) stay
  `PLACEHOLDER_*` in `assets/MISSING.md`. No fabricated URLs anywhere.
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

## Client feature/graphics pass (2026-12-15, PRs #394-#413)

- **Viewmodel vs. world camera stay separate**: the world camera FOV is
  `user_base_fov` (persisted `world_fov_deg`, 60..=110 deg, default 75,
  #399) plus a smoothstep sprint kick of up to +6 deg between walk and
  sprint speed, capped there so slide boosts do not widen further (#394).
  The viewmodel camera keeps its fixed 55 deg FOV so the weapon never
  distorts. Camera recoil punch (#412, per-weapon scale, 7.5/s decay)
  and the punch rotation are applied to BOTH cameras from the single
  shared `update_camera` rotation so the eye and gun stay aligned;
  look sway (#408), reload dip/roll (#397) and switch raise (#405) only
  offset the viewmodel `base`/rotation and sum additively. When every
  timer is zero the viewmodel pose is exactly the historical rest pose.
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
  bob (steady beacon); crate i and beam i share slot order via disjoint
  `With/Without` queries. VFX polish (#421) reuses only existing pooled
  events: `LootDespawn` emits `grapple_spark` + `dust_puff(3)` at
  `loot_vanish_pos` (dequantized anchor + 0.30 m, matching crate hover)
  and each local shot emits one `dust_puff(1)` at `muzzle_smoke_pos` =
  origin + casing offset + normalized aim * 0.35 m (zero/NaN aim falls
  back to -Z). Nameplates (`NAMEPLATE_SLOTS = 8`, #409) and the single
  Tab scoreboard panel (#413) live in `hud.rs`, plus one zone wall
  entity (#406).
- **Effects density layering (#404)**: `BR_VFX_DENSITY` env override
  (screenshots/benches) > user Settings "Effects density"
  (`FxDensityChoice`: Auto follows the quality preset, or 50/75/100%) >
  `QualitySettings::table().vfx_density` > 1.0, clamped 0..=1 with
  non-finite values ignored at every layer. One-casing-per-shot and the
  per-shot dust counts use base counts scaled only where documented.
- **Sky (#395, #403)**: the additive HDR sun disc sits at 0.94 x
  `DOME_RADIUS_M` in the plane perpendicular to `render::SUN_POSITION`
  (the same anchor the directional light uses), with linear HDR RGBA
  vertex colours fading to alpha 0 at the rim. Low clouds shade their
  vertical faces by `normal.dot(SUN_POSITION.normalize())` and a second
  high translucent wispy layer drifts at its own speed; both are merged
  unlit meshes with `fog_enabled: false`.
- **Zone boundary wall (#406, #411)**: one unit cylinder scaled to the
  authoritative `LocalPlayer.zone_radius` at the client mirror of the
  server's `zone_centre_for(grid)`. The two formulas must stay in
  lockstep. Hidden unless `lobby_state == 2` with a finite positive
  radius. While the local player is outside the cylinder
  (`is_outside_zone`: horizontal XZ distance strictly past the radius,
  matching `ZoneState::is_outside`), the material's base-colour alpha
  pulses between 0.65 and 1.0 at 5 rad/s on top of the baked vertex
  alpha fade.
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
  menus); Tab-held scoreboard (#413) built only while visible on the
  0.1 s refresh tick, rows sorted by ascending player id; colour-coded
  kill feed (#422) rebuilt as `FEED_MAX = 5` pooled `FeedRow(i)` text
  nodes stacked top-right at 18 px steps (no single joined text node),
  entries carry `FeedKind` (`OwnKill` gold srgb(1.0, 0.84, 0.35),
  `Elimination` muted red srgb(0.90, 0.62, 0.58)) and are driven from
  the ParamSet's fifth arm so the queries stay disjoint; the help
  overlay text mentions "hold Tab: scoreboard" (#420).
- **Persisted settings backward compatibility (#399, #404, #419)**:
  `PersistedSettings` uses struct-level serde defaults, so files
  written before the FOV and effects density rows parse with the new
  fields at their defaults; `describe()` logs include
  `fov=NNdeg fx=...`. Settings now has 13 rows: rows 11 is "Reset to
  defaults" (#419) and Back is the last row at index 12. Reset restores
  `PersistedSettings::default()`, applies live audio/window settings,
  frees the quality probe (`adapter_resolved = false`,
  `RuntimeSync.snapshot = None`, `settle_pending = true`) so Auto/AA
  re-settle, and saves via the shared `changed` path.
- **Main menu Controls screen (#424)**: `MenuScreen::Controls` is the
  4th Main row (0 Play, 1 Settings, 2 Credits, 3 Controls), `controls_lines`
  formats the live `KeyBindings` (falling back to defaults when the
  resource is absent) with `{:?}` key names, Back row 0 and Esc both
  return to Main; the screen parser hook also accepts `"controls"`.

## Milestones
Built in parallel branches/PRs per user instruction (overrides plan's
one-at-a-time gate). Milestone 0 = skeleton on `main`.
