# Missing assets (download, never create)

Policy: CC0/public-domain first, then CC-BY / Pixabay / Sonniss / itch
commercial-use licenses. Reject CC-BY-NC, CC-ND, GPL-only art, unclear.
Verify each site's license terms yourself; do not fabricate URLs.
Before downloading a non-CC0 batch, get the owner's OK.

`PLACEHOLDER_*` names below are exact where code/data already uses them
(`data/skins.ron` mesh refs, `PLACEHOLDER_cube`). Names marked
*(proposed)* are not wired in code yet: create them under that exact
name when the owning code lands, so this table and the code never drift.
Search queries are starting points for a human to run and license-check,
<b>not</b> direct file URLs; no asset has been downloaded by writing this file.

Rules: record every downloaded file in MANIFEST.csv (sha256 via
`tools/fetch_assets.py`), set `modified: yes` for any conversion, generate
CREDITS.md from the manifest (`tools/gen_credits.py`). Unclear license
⇒ do not use, ask owner.

Frequent sounds (footsteps, landings, impacts, gunfire, grapple, UI clicks)
need 3–6 variations each per plan variation rules (pitch ±5%, volume ±1 dB
applied in code; never the same variation twice in a row). Each variation
is its own MANIFEST row pointing at the same PLACEHOLDER_* need below.
Rows marked `(x3–6)` are those variation needs.

## Downloaded 2026-12-10 (CC0, Kenney) — not yet wired in code

Real files now exist for the items below (see `docs/ASSETS_DOWNLOADED.md`
for pack-page license evidence, zip SHA-256s, inventory and the full
event -> file mapping; per-file hashes in `assets/SHA256SUMS.txt`).
Downloaded is not the same as wired: `crates/client/src/audio.rs` slugs
and `data/skins.ron` mesh_refs still point at `PLACEHOLDER_*` until the
integrator maps these files in code, so rows that still need wiring,
auditioning, or a genuinely different asset stay below.

- **Voxel kit**: Kenney Voxel Kit glTF committed at
  `assets/models/voxel-kit/` (48 blocks, `.gltf` + `.bin`). Inspected:
  the 48 blocks share one identical cube geometry and differ only in
  node translation, and carry no colour/texture — distinct prop shapes,
  `.vox` scenes and a palette are still missing (row below kept).
- **Character base**: Kenney Blocky Characters committed at
  `assets/models/blocky-characters/` (18 `.glb` texture variants
  `character-a`..`character-r` + `Textures/texture-*.png`, 27 embedded
  animations per GLB: idle/walk/sprint/die/holding-*/attack-* etc.).
  This is a generic blocky humanoid rig (head/torso/armL/armR/
  legL/legR nodes, no weapon node), not any skin-specific archetype —
  the archetype rows below remain gaps.
- **Footsteps/impacts**: Kenney Impact Sounds committed (converted) at
  `assets/sfx/`: footsteps carpet/concrete/grass/snow/wood (x5 each)
  and impact sets Bell/Generic/Glass/Metal/Mining/Plank/Plate/Punch/
  Soft/Tin/Wood. Grass and wood footsteps are satisfied (walk and
  sprint derived in code from the same set); stone/dirt/grass
  surface impacts, land, jump/slide/mantle, grapple and weapon fire
  remain gaps below — concrete footsteps and soft impacts are only
  nearest/generic candidates, **not** relabelled as stone/dirt.
  Round 3 downloaded genuine labelled stone (Fantozzi CC0) and metal
  (Thimras CC0) footstep sets plus gravel/sand loose-ground candidates
  for dirt (no dedicated dirt set found); rows below stay until wired
  and auditioned.
- **UI**: Kenney Interface Sounds (41 of 100 converted) at
  `assets/sfx/`: click (x5, UI click satisfied), tick/select/
  confirmation/error/back/open/close/drop/switch/toggle/bong/glass/
  pluck. Generic candidates only for hit marker, purchase success/
  fail, token gain, shop rotate, shield break — audition pending.
- **Stingers**: Kenney Music Jingles, 5 longest-per-family jingles
  committed (stereo) as victory/defeat stinger *candidates*. The
  source jingles are numbered with no win/lose semantics, they are
  not loops (no menu music), and no ambience loops were in any pack.
  Round 3 downloaded author-looped wind/crickets/cyber-city ambience
  and a menu-music loop (see Round 3 in `docs/ASSETS_DOWNLOADED.md`);
  small-room/large-hall loops remain missing.

## Code placeholder (not an asset)

| Placeholder name | Needed for | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_cube` | skeleton scene (code cube, not an asset) | n/a — code geometry, replaced by real voxel chunks | n/a |

## Voxel map kit

| Placeholder name | Needed for | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_voxel_kit_props` *(proposed)* | map props/cover pieces **beyond the downloaded unit cubes** (crates, barriers, poles, fences, rooftops — also reused by the AA test map) | `.vox` pieces separable by code; <=256 palette colors shared with map kit; CC0 pref. | `CC0 voxel props pack`, `site:kenney voxel props`, `site:poly.pizza voxel props CC0` |

## Character archetypes (rigid parts, no skeletal skinning)

Required rigid parts per archetype: `head`, `torso`, `armL`, `armR`,
`legL`, `legR`, `weapon`. If a downloaded model is one mesh, split it by
code along coordinate regions (no new art; record `modified: yes`).
Max 32 colors per skin, shared palette material/atlas, no per-skin material.
Kenney Blocky Characters base rigs are downloaded (see `docs/ASSETS_DOWNLOADED.md`); skin-specific archetype looks below
are still missing and are not claimed satisfied by the generic rig.
Round 3 also downloaded Quaternius ninja/robot/soldier GLBs (CC0 via
Poly Pizza) as low-poly **skinned** candidates for ninja/mecha_pilot/
space_marine — not voxel rigid-part models, so the rows below stay
open. No verified CC0 magical_girl or cyber_samurai model was found.

| Placeholder name | Needed for (data/skins.ron id) | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_ninja` | ninja_base / ninja_crimson (ninja) | .vox or glTF voxel; rigid parts head/torso/armL/armR/legL/legR/weapon; <=32 colors; CC0 pref. | `CC0 voxel ninja character pack`, `site:quaternius voxel character`, `site:kenney voxel characters` |
| `PLACEHOLDER_mecha_pilot` | mecha_base (mecha_pilot) | .vox or glTF voxel; rigid parts head/torso/armL/armR/legL/legR/weapon; <=32 colors; CC0 pref. | `CC0 voxel mecha character`, `site:opengameart.org CC0 voxel character`, `site:itch.io voxel robot character CC0` |
| `PLACEHOLDER_magical_girl` | magical_girl_base (magical_girl) | .vox or glTF voxel; rigid parts head/torso/armL/armR/legL/legR/weapon; <=32 colors; CC0 pref. | `CC0 voxel magical girl character`, `site:itch.io voxel character pack CC0`, `site:opengameart.org voxel character CC0` |
| `PLACEHOLDER_space_marine` | marine_base (space_marine) | .vox or glTF voxel; rigid parts head/torso/armL/armR/legL/legR/weapon; <=32 colors; CC0 pref. | `CC0 voxel space marine`, `site:poly.pizza voxel character`, `site:opengameart.org CC0 voxel soldier` |
| `PLACEHOLDER_cyber_samurai` | samurai_base (cyber_samurai) | .vox or glTF voxel; rigid parts head/torso/armL/armR/legL/legR/weapon; <=32 colors; CC0 pref. | `CC0 voxel samurai character`, `site:opengameart.org voxel warrior`, `site:itch.io voxel samurai CC0` |
| `PLACEHOLDER_character_extra_archetype` *(proposed, 6th+ skin slot)* | future skin rows in data/skins.ron (none yet) | .vox or glTF voxel; rigid parts head/torso/armL/armR/legL/legR/weapon; <=32 colors; CC0 pref. | `CC0 voxel character pack rigid parts`, `site:poly.pizza voxel humanoid CC0`, `site:kenney voxel characters CC0` |

## Weapon viewmodels (first-person, own pass/FOV/depth)

Weapon ids are exact from `data/weapons.ron`; placeholder names are MISSING-only until client code wires them.
Round 3 downloaded Kenney Blaster Kit GLBs (CC0) as provisional
low-poly viewmodel candidates (blaster-f/o/e/b/h for rifle/shotgun/
sniper/smg/grapple) — not voxel models, visual check pending, rows stay.

| Placeholder name | Needed for (weapon id) | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_viewmodel_rifle` *(proposed)* | rifle | Voxel rigid viewmodel (separate FP pass, own FOV/depth, excluded from temporal reprojection); <=32 colors; CC0 pref. | `site:poly.pizza voxel rifle CC0`, `CC0 voxel assault rifle model`, `site:itch.io rifle voxel viewmodel CC0` |
| `PLACEHOLDER_viewmodel_shotgun` *(proposed)* | shotgun | Voxel rigid viewmodel (separate FP pass, own FOV/depth, excluded from temporal reprojection); <=32 colors; CC0 pref. | `site:poly.pizza voxel shotgun CC0`, `CC0 voxel scattergun model`, `site:itch.io shotgun voxel viewmodel CC0` |
| `PLACEHOLDER_viewmodel_sniper` *(proposed)* | sniper | Voxel rigid viewmodel (separate FP pass, own FOV/depth, excluded from temporal reprojection); <=32 colors; CC0 pref. | `site:poly.pizza voxel sniper CC0`, `CC0 voxel long rifle model`, `site:itch.io sniper rifle voxel viewmodel CC0` |
| `PLACEHOLDER_viewmodel_smg` *(proposed)* | smg | Voxel rigid viewmodel (separate FP pass, own FOV/depth, excluded from temporal reprojection); <=32 colors; CC0 pref. | `site:poly.pizza voxel SMG CC0`, `CC0 voxel submachine gun model`, `site:itch.io SMG voxel viewmodel CC0` |
| `PLACEHOLDER_viewmodel_grapple` *(proposed)* | grapple gun (every player, not lootable) | Voxel rigid viewmodel (separate FP pass, own FOV/depth, excluded from temporal reprojection); <=32 colors; CC0 pref. | `CC0 voxel grappling gun model`, `site:poly.pizza voxel grapple gun`, `site:opengameart.org CC0 voxel weapon`, `site:itch.io grapple gun voxel viewmodel CC0` |

## Sound effects (every row of the plan AUDIO table, grouped)

Conversion for sourced files: `tools/convert_sfx.sh` (48 kHz, mono for
positional sources, loudness-normalized, trimmed, faded, Ogg Vorbis;
record `modified: yes`). Local player's own footsteps/weapon/UI are 2D;
everyone else's are 3D positional. License for every row: CC0 preferred,
then commercial-use with attribution (verify per site); reject NC/ND/unclear.

### Movement

| Placeholder name | Event | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_sfx_footstep_stone_walk` | Footstep walk on stone (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 stone footstep`, `Kenney CC0 stone footstep sound pack`, `site:pixabay.com sound effects stone footstep` **Round 3:** Fantozzi stone CC0 downloaded (`footstep_stone_000`–`005.ogg`), audition+wiring pending |
| `PLACEHOLDER_sfx_footstep_stone_sprint` | Footstep sprint on stone (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 stone run footstep sprint`, `Kenney CC0 stone run footstep sprint sound pack`, `site:pixabay.com sound effects stone run footstep sprint` **Round 3:** sprint derived in code from the stone walk set above (round-1 precedent) |
| `PLACEHOLDER_sfx_footstep_metal_walk` | Footstep walk on metal (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 metal footstep`, `Kenney CC0 metal footstep sound pack`, `site:pixabay.com sound effects metal footstep` **Round 3:** Thimras metal-on-concrete CC0 downloaded (`footstep_metal_000`–`005.ogg`), audition+wiring pending |
| `PLACEHOLDER_sfx_footstep_metal_sprint` | Footstep sprint on metal (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 metal run footstep sprint`, `Kenney CC0 metal run footstep sprint sound pack`, `site:pixabay.com sound effects metal run footstep sprint` **Round 3:** sprint derived in code from the metal walk set above |
| `PLACEHOLDER_sfx_footstep_dirt_walk` | Footstep walk on dirt (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 dirt footstep`, `Kenney CC0 dirt footstep sound pack`, `site:pixabay.com sound effects dirt footstep` **Round 3:** no dedicated dirt set found; gravel CC-BY 3.0 (`footstep_gravel_000`–`004`, stricter terms) + sand CC0 (`footstep_sand_000`–`005`) candidates downloaded, audition pending — keep source labelling if wired |
| `PLACEHOLDER_sfx_footstep_dirt_sprint` | Footstep sprint on dirt (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 dirt run footstep sprint`, `Kenney CC0 dirt run footstep sprint sound pack`, `site:pixabay.com sound effects dirt run footstep sprint` **Round 3:** sprint derived in code from whichever dirt candidate (gravel/sand) is chosen |
| `PLACEHOLDER_sfx_land_soft` | Land soft (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 soft landing thud`, `Kenney CC0 soft landing thud sound pack`, `site:pixabay.com sound effects soft landing thud` |
| `PLACEHOLDER_sfx_land_hard` | Land hard (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 hard landing impact`, `Kenney CC0 hard landing impact sound pack`, `site:pixabay.com sound effects hard landing impact` |
| `PLACEHOLDER_sfx_jump` | Jump (takeoff) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 jump whoosh takeoff`, `Kenney CC0 jump whoosh takeoff sound pack`, `site:pixabay.com sound effects jump whoosh takeoff` |
| `PLACEHOLDER_sfx_slide_start` | Slide start | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 slide start whoosh`, `Kenney CC0 slide start whoosh sound pack`, `site:pixabay.com sound effects slide start whoosh` |
| `PLACEHOLDER_sfx_slide_loop` | Slide loop (looping while sliding) | Seamless loop, 48 kHz -> OGG streamed; CC0 pref. | `site:freesound.org CC0 sliding loop friction`, `Kenney CC0 sliding loop friction sound pack`, `site:pixabay.com sound effects sliding loop friction` |
| `PLACEHOLDER_sfx_slide_end` | Slide end | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 slide stop end`, `Kenney CC0 slide stop end sound pack`, `site:pixabay.com sound effects slide stop end` **Wired:** reuses RPG Audio cloth candidates `rpg_cloth1`–`4.ogg` (same family as slide start; audition pending) |
| `PLACEHOLDER_sfx_mantle` | Mantle / climb ledge | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 mantle climb ledge`, `Kenney CC0 mantle climb ledge sound pack`, `site:pixabay.com sound effects mantle climb ledge` |

### Grapple

| Placeholder name | Event | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_sfx_grapple_fire` | Grapple fire (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 grapple gun fire`, `Kenney CC0 grapple gun fire sound pack`, `site:pixabay.com sound effects grapple gun fire` |
| `PLACEHOLDER_sfx_grapple_rope_travel` | Grapple rope travel | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 rope shoot travel`, `Kenney CC0 rope shoot travel sound pack`, `site:pixabay.com sound effects rope shoot travel` **Wired:** reuses RPG Audio knife-slice candidates `rpg_knifeSlice1`–`2.ogg` (same whoosh pack as grapple fire; audition pending) |
| `PLACEHOLDER_sfx_grapple_attach` | Grapple attach (hit surface) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 grapple hook attach impact`, `Kenney CC0 grapple hook attach impact sound pack`, `site:pixabay.com sound effects grapple hook attach impact` |
| `PLACEHOLDER_sfx_grapple_pull_loop` | Grapple pull loop (looping while pulled) | Seamless loop, 48 kHz -> OGG streamed; CC0 pref. | `site:freesound.org CC0 rope pull loop`, `Kenney CC0 rope pull loop sound pack`, `site:pixabay.com sound effects rope pull loop` |
| `PLACEHOLDER_sfx_grapple_release` | Grapple release | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 grapple release`, `Kenney CC0 grapple release sound pack`, `site:pixabay.com sound effects grapple release` |
| `PLACEHOLDER_sfx_grapple_cooldown_ready` | Grapple cooldown ready | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 cooldown ready click`, `Kenney CC0 cooldown ready click sound pack`, `site:pixabay.com sound effects cooldown ready click` **Wired:** reuses `tick_001.ogg` as a subtle ready tick candidate (audition pending) |

### Weapons

| Placeholder name | Event | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_sfx_rifle_fire_close` | rifle fire, close (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 rifle gunshot close`, `Kenney CC0 rifle gunshot close sound pack`, `site:pixabay.com sound effects rifle gunshot close` |
| `PLACEHOLDER_sfx_rifle_fire_far` | rifle fire, far/distant version (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 rifle gunshot distant far`, `Kenney CC0 rifle gunshot distant far sound pack`, `site:pixabay.com sound effects rifle gunshot distant far` |
| `PLACEHOLDER_sfx_shotgun_fire_close` | shotgun fire, close (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 shotgun gunshot close`, `Kenney CC0 shotgun gunshot close sound pack`, `site:pixabay.com sound effects shotgun gunshot close` |
| `PLACEHOLDER_sfx_shotgun_fire_far` | shotgun fire, far/distant version (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 shotgun gunshot distant far`, `Kenney CC0 shotgun gunshot distant far sound pack`, `site:pixabay.com sound effects shotgun gunshot distant far` |
| `PLACEHOLDER_sfx_sniper_fire_close` | sniper fire, close (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 sniper gunshot close`, `Kenney CC0 sniper gunshot close sound pack`, `site:pixabay.com sound effects sniper gunshot close` |
| `PLACEHOLDER_sfx_sniper_fire_far` | sniper fire, far/distant version (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 sniper gunshot distant far`, `Kenney CC0 sniper gunshot distant far sound pack`, `site:pixabay.com sound effects sniper gunshot distant far` |
| `PLACEHOLDER_sfx_smg_fire_close` | smg fire, close (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 smg gunshot close`, `Kenney CC0 smg gunshot close sound pack`, `site:pixabay.com sound effects smg gunshot close` |
| `PLACEHOLDER_sfx_smg_fire_far` | smg fire, far/distant version (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 smg gunshot distant far`, `Kenney CC0 smg gunshot distant far sound pack`, `site:pixabay.com sound effects smg gunshot distant far` |
| `PLACEHOLDER_sfx_weapon_dry_fire` | Dry fire (empty mag) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 dry fire click empty gun`, `Kenney CC0 dry fire click empty gun sound pack`, `site:pixabay.com sound effects dry fire click empty gun` |
| `PLACEHOLDER_sfx_weapon_reload_start` | Reload start | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 reload magazine out start`, `Kenney CC0 reload magazine out start sound pack`, `site:pixabay.com sound effects reload magazine out start` |
| `PLACEHOLDER_sfx_weapon_reload_end` | Reload end | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 reload magazine in end`, `Kenney CC0 reload magazine in end sound pack`, `site:pixabay.com sound effects reload magazine in end` |
| `PLACEHOLDER_sfx_weapon_equip` | Weapon equip/raise | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 weapon equip draw`, `Kenney CC0 weapon equip draw sound pack`, `site:pixabay.com sound effects weapon equip draw` |
| `PLACEHOLDER_sfx_impact_stone` | Bullet surface impact on stone (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 bullet impact stone`, `Kenney CC0 bullet impact stone sound pack`, `site:pixabay.com sound effects bullet impact stone` |
| `PLACEHOLDER_sfx_impact_dirt` | Bullet surface impact on dirt (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 bullet impact dirt`, `Kenney CC0 bullet impact dirt sound pack`, `site:pixabay.com sound effects bullet impact dirt` |
| `PLACEHOLDER_sfx_impact_grass` | Bullet surface impact on grass (x3-6) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. (x3-6 variations) | `site:freesound.org CC0 bullet impact grass`, `Kenney CC0 bullet impact grass sound pack`, `site:pixabay.com sound effects bullet impact grass` |
| `PLACEHOLDER_sfx_bullet_whizby` | Bullet whiz-by (near miss) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 bullet whizby near miss`, `Kenney CC0 bullet whizby near miss sound pack`, `site:pixabay.com sound effects bullet whizby near miss` **Round 3:** 6 labelled flybys downloaded (`bullet_whizby_*`, Freesound CC0×2 + CC-BY×4, HQ previews), audition+wiring pending |

### Combat feedback

| Placeholder name | Event | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_sfx_hit_marker` | Hit marker confirm (2D local) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 hit marker tick`, `Kenney CC0 hit marker tick sound pack`, `site:pixabay.com sound effects hit marker tick` |
| `PLACEHOLDER_sfx_headshot` | Headshot confirm (2D local) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 headshot ding`, `Kenney CC0 headshot ding sound pack`, `site:pixabay.com sound effects headshot ding` |
| `PLACEHOLDER_sfx_shield_damage` | Shield damage taken/hit | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 shield hit energy damage`, `Kenney CC0 shield hit energy damage sound pack`, `site:pixabay.com sound effects shield hit energy damage` |
| `PLACEHOLDER_sfx_shield_break` | Shield break | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 shield break shatter`, `Kenney CC0 shield break shatter sound pack`, `site:pixabay.com sound effects shield break shatter` |
| `PLACEHOLDER_sfx_health_damage` | Health damage taken (2D local) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 player hurt damage`, `Kenney CC0 player hurt damage sound pack`, `site:pixabay.com sound effects player hurt damage` |
| `PLACEHOLDER_sfx_low_health` | Low-health warning loop/alert | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 low health heartbeat warning`, `Kenney CC0 low health heartbeat warning sound pack`, `site:pixabay.com sound effects low health heartbeat warning` |
| `PLACEHOLDER_sfx_kill_confirm` | Kill confirm (2D local) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 kill confirm chime`, `Kenney CC0 kill confirm chime sound pack`, `site:pixabay.com sound effects kill confirm chime` |
| `PLACEHOLDER_sfx_death` | Death (own and heard deaths) | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 death sound player`, `Kenney CC0 death sound player sound pack`, `site:pixabay.com sound effects death sound player` |

### Match

| Placeholder name | Event | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_sfx_zone_warning` | Zone warning (shrink imminent) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 warning alarm zone`, `Kenney CC0 warning alarm zone sound pack`, `site:pixabay.com sound effects warning alarm zone` |
| `PLACEHOLDER_sfx_zone_shrink_loop` | Zone shrink loop (while outside/near zone) | Seamless loop, 48 kHz -> OGG streamed; CC0 pref. | `site:freesound.org CC0 danger zone loop ominous`, `Kenney CC0 danger zone loop ominous sound pack`, `site:pixabay.com sound effects danger zone loop ominous` |
| `PLACEHOLDER_sfx_match_countdown` | Match countdown ticks/go | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 countdown beep go`, `Kenney CC0 countdown beep go sound pack`, `site:pixabay.com sound effects countdown beep go` |
| `PLACEHOLDER_sfx_match_victory_stinger` | Victory stinger (win screen) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 victory stinger win`, `Kenney CC0 victory stinger win sound pack`, `site:pixabay.com sound effects victory stinger win` |
| `PLACEHOLDER_sfx_match_defeat_stinger` | Defeat stinger (lose screen) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 defeat stinger lose`, `Kenney CC0 defeat stinger lose sound pack`, `site:pixabay.com sound effects defeat stinger lose` |

### Loot

| Placeholder name | Event | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_sfx_pickup_common` | Pickup (common rarity) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 pickup item common`, `Kenney CC0 pickup item common sound pack`, `site:pixabay.com sound effects pickup item common` |
| `PLACEHOLDER_sfx_pickup_rare` | Pickup (rare rarity) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 pickup item rare`, `Kenney CC0 pickup item rare sound pack`, `site:pixabay.com sound effects pickup item rare` |
| `PLACEHOLDER_sfx_pickup_epic` | Pickup (epic rarity) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 pickup item epic`, `Kenney CC0 pickup item epic sound pack`, `site:pixabay.com sound effects pickup item epic` |
| `PLACEHOLDER_sfx_pickup_legendary` | Pickup (legendary rarity) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 pickup item legendary`, `Kenney CC0 pickup item legendary sound pack`, `site:pixabay.com sound effects pickup item legendary` |
| `PLACEHOLDER_sfx_loot_drop` | Loot drop | WAV 48 kHz mono -> OGG via convert_sfx.sh; CC0 pref. | `site:freesound.org CC0 item drop thud`, `Kenney CC0 item drop thud sound pack`, `site:pixabay.com sound effects item drop thud` |

### UI and shop

| Placeholder name | Event | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_sfx_ui_hover` | UI hover tick | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 UI hover tick`, `Kenney CC0 UI hover tick sound pack`, `site:pixabay.com sound effects UI hover tick` |
| `PLACEHOLDER_sfx_token_gain` | Token gain (currency) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 coin token gain currency`, `Kenney CC0 coin token gain currency sound pack`, `site:pixabay.com sound effects coin token gain currency` |
| `PLACEHOLDER_sfx_shop_purchase_success` | Shop purchase success | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 purchase success cha-ching`, `Kenney CC0 purchase success cha-ching sound pack`, `site:pixabay.com sound effects purchase success cha-ching` |
| `PLACEHOLDER_sfx_shop_purchase_fail` | Shop purchase fail | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 purchase fail error buzz`, `Kenney CC0 purchase fail error buzz sound pack`, `site:pixabay.com sound effects purchase fail error buzz` |
| `PLACEHOLDER_sfx_shop_rotate` | Shop rotate/refresh | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 shop rotate refresh whoosh`, `Kenney CC0 shop rotate refresh whoosh sound pack`, `site:pixabay.com sound effects shop rotate refresh whoosh` |
| `PLACEHOLDER_sfx_skin_unlock_common` | Skin unlock (common rarity) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 skin unlock common reveal`, `Kenney CC0 skin unlock common reveal sound pack`, `site:pixabay.com sound effects skin unlock common reveal` |
| `PLACEHOLDER_sfx_skin_unlock_rare` | Skin unlock (rare rarity) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 skin unlock rare reveal`, `Kenney CC0 skin unlock rare reveal sound pack`, `site:pixabay.com sound effects skin unlock rare reveal` |
| `PLACEHOLDER_sfx_skin_unlock_epic` | Skin unlock (epic rarity) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 skin unlock epic reveal`, `Kenney CC0 skin unlock epic reveal sound pack`, `site:pixabay.com sound effects skin unlock epic reveal` |
| `PLACEHOLDER_sfx_skin_unlock_legendary` | Skin unlock (legendary rarity) | WAV 48 kHz mono/stereo -> OGG (2D/UI); CC0 pref. | `site:freesound.org CC0 skin unlock legendary reveal`, `Kenney CC0 skin unlock legendary reveal sound pack`, `site:pixabay.com sound effects skin unlock legendary reveal` |

### Ambience (loops per map area)

| Placeholder name | Event | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_sfx_ambience_outdoor_wind_loop` | Outdoor wind ambience loop | Seamless loop, 48 kHz -> OGG streamed; CC0 pref. | `site:freesound.org CC0 outdoor wind ambience loop`, `Kenney CC0 outdoor wind ambience loop sound pack`, `site:pixabay.com sound effects outdoor wind ambience loop` **Round 3:** InspectorJ/AntumDeluge author-looped wind CC-BY 3.0 downloaded (`ambience_wind_loop.ogg`, 48.9 s), seam audition pending |
| `PLACEHOLDER_sfx_ambience_distant_outdoor_loop` | Distant outdoor ambience loop (per exterior area) | Seamless loop, 48 kHz -> OGG streamed; CC0 pref. | `site:freesound.org CC0 distant outdoor ambience`, `Kenney CC0 distant outdoor ambience sound pack`, `site:pixabay.com sound effects distant outdoor ambience` **Round 3:** crickets CC0 (`ambience_crickets_loop.ogg`) + cyber-city CC0 (`ambience_cyber_city_loop.ogg`) downloaded, seam audition pending |
| `PLACEHOLDER_sfx_ambience_small_room_loop` | Small-room interior ambience loop (reverb zone: small room) | Seamless loop, 48 kHz -> OGG streamed; CC0 pref. | `site:freesound.org CC0 small room interior ambience`, `Kenney CC0 small room interior ambience sound pack`, `site:pixabay.com sound effects small room interior ambience` **Round 3:** still missing — inspected candidates were music pieces without loop claims (see ASSETS_DOWNLOADED Round 3) |
| `PLACEHOLDER_sfx_ambience_large_hall_loop` | Large-hall ambience loop (reverb zone: large hall) | Seamless loop, 48 kHz -> OGG streamed; CC0 pref. | `site:freesound.org CC0 large hall ambience reverb`, `Kenney CC0 large hall ambience reverb sound pack`, `site:pixabay.com sound effects large hall ambience reverb` **Round 3:** still missing — same as small-room row above |

### Music

| Placeholder name | Event | Spec (format/license) | Search queries |
|---|---|---|---|
| `PLACEHOLDER_sfx_music_menu_loop` | Menu music loop (no music during matches by default) | OGG 48 kHz stereo, streamed from disk; CC0 pref. | `site:freesound.org CC0 menu music loop game`, `Kenney CC0 menu music loop game sound pack`, `site:pixabay.com sound effects menu music loop game` **Round 3:** HorrorPen CC-BY 3.0 author-stated loop downloaded (`music_menu_loop.ogg`, 35.6 s), seam audition pending |
| `PLACEHOLDER_sfx_music_win_stinger` | Win stinger (music bus; may reuse match victory file if licensed) | OGG 48 kHz stereo, streamed from disk; CC0 pref. | `site:freesound.org CC0 win stinger jingle`, `Kenney CC0 win stinger jingle sound pack`, `site:pixabay.com sound effects win stinger jingle` |
| `PLACEHOLDER_sfx_music_lose_stinger` | Lose stinger (music bus; may reuse match defeat file if licensed) | OGG 48 kHz stereo, streamed from disk; CC0 pref. | `site:freesound.org CC0 lose stinger jingle`, `Kenney CC0 lose stinger jingle sound pack`, `site:pixabay.com sound effects lose stinger jingle` |

## How a row leaves this list

1. Owner verifies the license on the source site and approves non-CC0 picks.
2. Add a full row to `assets/MANIFEST.csv` (frozen columns, unchanged)
   and record the file's SHA-256 in `assets/SHA256SUMS.txt` (auxiliary
   file; the frozen manifest schema has no hash column).
3. `python3 tools/fetch_assets.py` downloads to `assets/raw/` and verifies hashes.
4. `tools/convert_sfx.sh` converts audio; set `modified: yes` in the manifest.
5. `python3 tools/gen_credits.py` regenerates `assets/CREDITS.md` for the credits screen.
6. Remove the PLACEHOLDER_* row here only when the real file is wired in code/data.

