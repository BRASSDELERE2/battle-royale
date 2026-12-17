//! Client gameplay: FPS camera, fixed-tick prediction + reconciliation,
//! UDP netcode, remote players, grapple rope, viewmodel, tracers, fire.
//!
//! Tracers share one additive material and a fixed 32-slot pool; per-shot
//! variety comes from [`tracer_tint`] (colour, recoloured in place on weapon
//! switch), [`tracer_width_scale`] (thickness multiplier stored with each
//! queued tracer so remote shots use the shooter's weapon width too) and
//! [`tracer_life_scale`] (lifetime multiplier stored alongside it so heavy
//! guns linger slightly longer while smg streaks snap out quicker). Each live
//! tracer's thickness is also modulated by [`tracer_spark_scale_eased`] at its
//! normalized life `t01`: a brief 1.35x spawn head pop settling on an eased
//! quadratic curve over the first 18% of life ([`TRACER_HEAD_POP_AMP`] = 0.35,
//! [`TRACER_HEAD_POP_FRAC`] = 0.18) plus a subtle +/-10% two-cycle spark
//! shimmer ([`TRACER_SPARK_AMP`] = 0.10, [`TRACER_SPARK_CYCLES`] = 2.0),
//! bounded 0.90..=1.45x, with non-finite `t01` falling back to 1.0. The
//! legacy linear [`tracer_spark_scale`] helper is kept unchanged for
//! compatibility and its tests. The factor is multiplied on top of the
//! existing taper curve and per-weapon width/life.
//! The shared tracer material's tint is also refreshed every frame in
//! `update_viewmodel` via the pure guarded [`tracer_shimmered_tint_eased`]
//! helper, which scales each `base` and `emissive` rgb channel of the unchanged
//! [`tracer_tint`]`(weapon_id)` by [`tracer_shimmer_eased`]`(t)`: the sine
//! shimmer (`1.0 + TRACER_SHIMMER_AMP * sin(t * TRACER_SHIMMER_RAD_PER_S)`,
//! [`TRACER_SHIMMER_AMP`] = 0.12, [`TRACER_SHIMMER_RAD_PER_S`] = 29.0, bounded
//! 0.88x..=1.12x, non-finite time -> 1.0, ~0.22 s cycle) shaped through a
//! cubic smoothstep so the glint lingers at its crest and trough with zero
//! slope there and moves faster through the shoulders, matching the raw
//! sine at the crest, trough, crossings and `t = 0`. The legacy raw
//! [`tracer_shimmered_tint`] / [`tracer_shimmer`] helpers remain unchanged
//! for compatibility and tests, so flying streaks glimmer like hot energy;
//! static `tracer_tint`, `tint_tracer` and `apply_weapon_finish` behavior is
//! unchanged.
//!
//! Attached grapple rope: the gizmo line from weapon tip to anchor pulses
//! between a warm base orange and a brighter gold glow via
//! [`grapple_rope_color`], driven by [`GRAPPLE_ROPE_PULSE_RAD_PER_S`]. The rope
//! colour also carries a quick secondary energy flicker via the pure guarded
//! [`grapple_rope_flicker`] helper (`1.0 + GRAPPLE_ROPE_FLICKER_AMP *
//! sin(t * GRAPPLE_ROPE_FLICKER_RAD_PER_S)`, [`GRAPPLE_ROPE_FLICKER_AMP`] =
//! 0.07, [`GRAPPLE_ROPE_FLICKER_RAD_PER_S`] = 23.0, bounded 0.93x..=1.07x,
//! non-finite time -> 1.0) layered onto the RGB channels by
//! [`grapple_rope_color_at`], which multiplies the unchanged
//! [`grapple_rope_color`]`(t)` sRGB channels by the flicker while keeping alpha
//! (non-finite time returns the base colour). At runtime `draw_grapple` calls
//! [`grapple_rope_color_at_eased`], which composes the cubic-smoothstep-eased
//! pulse [`grapple_rope_color_eased`] and flicker [`grapple_rope_flicker_eased`]
//! helpers so the rope lingers at its warm crest/trough and hums sharply
//! through the shoulders (zero slope at crest and trough, same peaks,
//! crossings and bounds as the legacy raw helpers); the legacy raw helpers
//! remain unchanged for compatibility and tests.
//!
//! Viewmodel walk bob: the first-person weapon's horizontal and vertical bob
//! offsets come from [`viewmodel_bob_offsets_eased`], whose amplitude is
//! scaled per weapon by [`viewmodel_bob_scale`] (sniper steadiest, SMG
//! liveliest, rifle baseline). The speed response is cubic-smoothstep eased
//! via [`viewmodel_bob_weight_eased`] over the 7.0 m/s reference speed so the
//! bob has zero slope at rest and at full sprint speed, while the legacy
//! linear [`viewmodel_bob_offsets`] stays unchanged for compatibility and
//! tests; the shared camera bob stays independent of weapon.
//!
//! Viewmodel idle sway: the standing-still breathing drift comes from the
//! runtime helper [`viewmodel_idle_sway_for_eased`], i.e. [`idle_sway_eased`]'s
//! Lissajous offset mapped through the cubic smoothstep movement fade
//! [`idle_sway_weight_eased`] (zero slope at standstill and at full movement,
//! still exactly zero at sprint speed) and scaled per weapon by
//! [`viewmodel_idle_scale`] (sniper steadiest, SMG liveliest, rifle baseline).
//! The sway rate (tempo) also scales per weapon via [`viewmodel_idle_rate_scale`]
//! through [`viewmodel_idle_sway_for_eased`] (sniper 0.8, shotgun 0.85,
//! lmg 0.9, smg 1.3, rifle/unknown/empty 1.0), so heavy weapons breathe slower
//! and calmer while the SMG drifts a touch quicker; the amplitude multiplier
//! ([`viewmodel_idle_scale`]), the `IDLE_SWAY_*` constants and the legacy
//! linear-fade [`idle_sway`] / [`viewmodel_idle_sway`] /
//! [`viewmodel_idle_sway_for`] helpers stay unchanged for compatibility and
//! tests.
//!
//! Viewmodel reload animation: the mid-reload dip and view-axis roll weights
//! come from [`viewmodel_reload_pose`], scaled per weapon by
//! [`viewmodel_reload_scale`] (sniper deepest dip/cant, SMG shallowest, rifle
//! baseline). Both weights are exactly `0.0` at rest, leaving the resting
//! viewmodel pose and rotation unchanged.
//!
//! Viewmodel weapon switch: the dip/pull-back/roll weight comes from
//! [`viewmodel_switch_pose`], i.e. [`switch_dip`] scaled per newly equipped
//! weapon by [`viewmodel_switch_scale`] (sniper deepest swing, lmg and
//! shotgun close behind, smg shallowest, rifle baseline), and the switch
//! window itself scales per newly equipped weapon via
//! [`viewmodel_switch_duration`] (sniper raises slowest at 1.15x, lmg 1.1x,
//! shotgun 1.05x, smg snappiest at 0.85x, rifle baseline 1.0x). At rest the
//! weight is exactly `0.0`, leaving the resting pose and rotation
//! bit-identical.
//!
//! Viewmodel sprint pose: the carry dip, pull-back and view-axis cant come
//! from the runtime eased helper [`viewmodel_sprint_pose_eased`], i.e. the
//! raw sprint pose weight mapped through the cubic smoothstep
//! [`viewmodel_sprint_weight_eased`] (zero slope at rest and full sprint,
//! midpoint preserved) and scaled per equipped weapon by
//! [`viewmodel_sprint_scale`] (sniper deepest carry pose, lmg and shotgun
//! close behind, smg shallowest, rifle baseline). The legacy linear
//! [`viewmodel_sprint_pose`] remains for compatibility and tests. The easing
//! response rate also scales per weapon via
//! [`viewmodel_sprint_response_scale`] / [`sprint_pose_step_for`] (sniper
//! 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle/unknown/empty 1.0), so heavy
//! weapons ease into and out of the sprint carry pose a little slower while
//! the SMG snaps in and out quicker; raw smoothing via
//! [`sprint_pose_step_for`] and all offsets/constants stay unchanged. The
//! weight is exactly `0.0` at rest, leaving the resting pose and rotation
//! bit-identical.
//!
//! Viewmodel dry-fire click: the empty-click down/back nudge comes from
//! [`dry_fire_kick_offset`] scaled per weapon by [`viewmodel_dry_fire_scale`]
//! via [`viewmodel_dry_fire_offset`] (sniper deepest, lmg and shotgun close
//! behind, smg shallowest, rifle baseline). At rest the offset is exactly
//! `(0.0, 0.0)`, leaving the resting pose bit-identical. The recovery rate
//! now also scales per weapon via [`dry_fire_recovery_scale`] and
//! [`dry_fire_kick_decay_for`] (sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25,
//! rifle 1.0; same values as the recoil/camera punch recovery series, so heavy
//! weapons settle a little slower while the SMG snaps back quicker), with the
//! non-finite/non-positive `dt` and non-finite `kick` guards preserved;
//! rifle/unknown ids keep the original 7.0/s decay exactly. The raw stored
//! [`LocalPlayer::dry_fire_kick`] weight still decays linearly per frame; the
//! runtime maps only the display weight through the cubic smoothstep
//! [`dry_fire_weight_eased`] before [`viewmodel_dry_fire_offset`] in
//! `update_viewmodel`, so the empty click eases in softly at rest and settles
//! with zero slope at full weight while endpoints and midpoint are preserved.
//!
//! Viewmodel inertia/lag: the three motion-trailing offsets, look sway
//! ([`viewmodel_sway_offsets`]), strafe lag and airborne lag
//! ([`viewmodel_lag_offset`]), are all scaled per equipped weapon by
//! [`viewmodel_lag_scale`] (sniper trails most, then lmg and shotgun, smg
//! snappiest, rifle baseline). The stored easing state stays unscaled and
//! every offset is exactly `0.0` at rest, leaving the resting pose
//! bit-identical. The look-sway, strafe-lag and airborne-lag easing response
//! rates all scale per weapon: look sway via
//! [`viewmodel_sway_response_scale`] / [`sway_step_for`], strafe lag via
//! [`viewmodel_strafe_lag_response_scale`] / [`viewmodel_strafe_lag_step_for`]
//! and airborne lag via [`viewmodel_air_lag_response_scale`] /
//! [`viewmodel_air_lag_step_for`] (sniper 0.85, shotgun 0.9, lmg 0.95, smg
//! 1.25, rifle/unknown/empty 1.0), so heavy weapons' look sway follows and
//! settles a little slower and they trail into and out of the strafe and
//! airborne inertia lag a little slower while the SMG snaps in and out
//! quicker. The look-sway target response itself is the signed cubic
//! smoothstep [`sway_target_eased`] in `update_viewmodel` (zero slope at
//! rest and at the clamp, sign preserved per axis), while the legacy linear
//! `sway_target` stays for compatibility/tests; the sway amplitude/gain/clamp
//! and lag amplitudes
//! ([`SWAY_GAIN_M_PER_RAD`], [`SWAY_MAX_M`], [`viewmodel_sway_offsets`],
//! [`VIEWMODEL_STRAFE_LAG_MAX_M`], [`viewmodel_strafe_lag_target`],
//! [`viewmodel_strafe_lag_target_eased`], [`VIEWMODEL_AIR_LAG_MAX_M`],
//! [`viewmodel_air_lag_target`], [`viewmodel_air_lag_target_eased`],
//! [`viewmodel_lag_scale`]) stay unchanged.
//!
//! Viewmodel landing dip: the shared camera landing dip
//! ([`landing_dip_offset`]) stays unchanged while the first-person viewmodel
//! adds a weapon-scaled extra dip relative to the camera via
//! [`viewmodel_landing_scale`] / [`viewmodel_landing_offset`] (sniper 1.25,
//! lmg 1.15, shotgun 1.1, smg 0.85, rifle/unknown/empty 1.0, so extra =
//! `landing_dip_offset(dip) * (scale - 1.0)`): heavy guns dip deeper, the
//! SMG lighter, and rifle/unknown are exactly zero. The extra offset is
//! exactly `0.0` at `land_dip == 0.0`, leaving the resting pose bit-identical;
//! a non-finite dip gives `0.0`. The raw [`LocalPlayer::land_dip`] weight
//! decays linearly per frame at the per-weapon rate via
//! [`land_dip_recovery_scale`] / [`land_dip_decay_for`] (sniper 0.85,
//! shotgun 0.9, lmg 0.95, smg 1.25, rifle/unknown/empty 1.0), so heavy
//! weapons settle out of the dip a touch slower while the SMG recovers
//! quicker; the runtime maps the display weight through the cubic smoothstep
//! [`land_dip_weight_eased`] before [`landing_dip_offset`] and
//! [`viewmodel_landing_offset`] (shared endpoints and midpoint, zero slope at
//! rest and full weight). `landing_dip_scale`, `landing_dip_offset`,
//! `viewmodel_landing_scale`, `viewmodel_landing_offset`, `LAND_DIP_MAX_M`
//! and the landing trigger stay unchanged.
//!
//! Impact-response ramps: the runtime landing dip weight and hit-flinch kick
//! weight are eased through a cubic smoothstep
//! (`s = t * t * (3.0 - 2.0 * t)`) via [`landing_dip_scale_eased`] and
//! [`hit_flinch_kick_eased`] instead of the legacy linear ramps
//! ([`landing_dip_scale`] / [`hit_flinch_kick`], kept unchanged for
//! compatibility and tests). Thresholds, endpoints and midpoints are
//! preserved (landing dip still 0 at -4 m/s, 0.5 at -8 m/s, 1.0 at -12 m/s
//! and beyond; hit flinch still 0.35 at the smallest chip, 0.675 at half of
//! [`HIT_FLINCH_FULL_FRAC`], 1.0 at or past [`HIT_FLINCH_FULL_FRAC`]), both
//! ramps have zero slope at their endpoints, gentle impacts/chips soften
//! (landing 0.15625 vs 0.25 at -6 m/s; flinch 0.4515625 vs 0.5125 at a
//! quarter of the full fraction) and hard impacts/heavy hits ramp sooner
//! (landing 0.84375 vs 0.75 at -10 m/s; flinch 0.8984375 vs 0.8375 at three
//! quarters of the full fraction). Decay rates, guards, thresholds and all
//! camera/viewmodel offsets stay unchanged.
//!
//! Landing dust cube size: local and remote landing puffs take their size
//! multiplier from the eased smoothstep runtime helper
//! [`landing_dust_scale_eased`] in vfx.rs (sharing guards and the -4/-12 m/s
//! thresholds with the legacy linear `landing_dust_scale`, which stays
//! unchanged for compatibility and tests). Gentle landings stay near the
//! small size (0.87578125 vs the legacy 0.925 at -5 m/s) while hard falls
//! bloom to the full size late (1.35625 vs the legacy 1.3 at -10 m/s), with
//! endpoints and midpoint preserved. Dust counts ([`landing_dust_count`]),
//! footstep dust, the landing camera dip ([`landing_dip_scale_eased`]) and
//! emit positions stay unchanged.
//!
//! Viewmodel recoil kick: each local shot sets [`LocalPlayer::recoil`] from
//! [`viewmodel_kick_scale`] (sniper 1.35, shotgun 1.25, lmg 0.8, smg 0.55,
//! rifle/unknown 1.0) and `update_viewmodel` settles it via
//! [`viewmodel_kick_decay`] at [`RECOIL_DECAY_PER_S`] (5/s) scaled per
//! weapon by [`viewmodel_kick_recovery_scale`] (sniper 0.85, shotgun 0.9,
//! lmg 0.95, smg 1.25, rifle/unknown 1.0), so heavy weapons' kicks settle a
//! little slower while the SMG snaps back quicker. The raw stored weight still
//! decays linearly per frame; the runtime maps only the display weight through
//! [`viewmodel_recoil_weight_eased`] in `update_viewmodel`, cubic-smoothing the
//! sub-unit portion between `0.0` and `1.0` (zero slope at rest and at `1.0`,
//! midpoint preserved) while leaving the linear excess above `1.0` untouched so
//! the heavy-weapon peak amplitudes (sniper 1.35, shotgun 1.25) are unchanged.
//!
//! FOV recoil kick: the world-camera FOV target adds a subtle recoil FOV
//! punch [`FOV_RECOIL_KICK_RAD`] (0.006 rad, ~0.34 deg at recoil display
//! weight 1.0) on top of the speed-FOV target in `update_camera`. The pulse
//! comes from [`fov_recoil_kick`], i.e. [`viewmodel_recoil_weight_eased`]
//! scaled by the constant, so it eases in and out with zero slope at rest and
//! at full weight while the linear excess above 1.0 preserves heavy-weapon
//! peaks (sniper 1.35 -> 0.0081 rad, shotgun 1.25 -> 0.0075 rad, clamped at
//! 1.5 -> 0.009 rad) and is exactly zero at rest, leaving the resting/base
//! FOV unchanged; the summed target is smoothed by [`fov_step_for`] and the
//! viewmodel camera keeps its fixed FOV.
//!
//! Camera recoil punch recovery: each local shot sets
//! [`LocalPlayer::cam_punch`] from [`cam_punch_scale`] and `update_viewmodel`
//! settles the raw weight linearly via [`cam_punch_decay`], which delegates to
//! [`punch_decay`] at [`CAM_PUNCH_DECAY_PER_S`] (7.5/s) with `dt` scaled per
//! weapon by [`cam_punch_recovery_scale`] (sniper 0.85, shotgun 0.9, lmg 0.95,
//! smg 1.25, rifle/unknown 1.0), so heavy weapons' camera punches settle a
//! little slower while the SMG's snaps back quicker, mirroring the viewmodel
//! kick recovery.
//!
//! Eased camera offset display weights: the raw [`LocalPlayer::cam_punch`],
//! [`LocalPlayer::hit_flinch`] and [`LocalPlayer::land_dip`] weights keep their
//! unchanged linear per-frame decay, and the runtime maps only their display
//! weights through the cubic smoothstep (`s = t * t * (3.0 - 2.0 * t)`)
//! helpers [`cam_punch_weight_eased`], [`hit_flinch_weight_eased`] and
//! [`land_dip_weight_eased`] before composing the camera pitch/roll kicks, the
//! eye landing dip and the viewmodel landing offset. Guards, endpoints and
//! midpoints are preserved (non-finite and `<= 0.0` give `0.0`, `>= 1.0` gives
//! `1.0`, `0.5` gives `0.5`), so rest is exactly `0.0` and the rotation/eye
//! are unchanged at rest; quarter weight eases to `0.15625` and three quarters
//! to `0.84375`, with zero slope at rest and full weight so each kick/dip
//! leaves and returns to rest softly. The legacy linear mapping and decay
//! helpers (`camera_punch_pitch`, `camera_punch_roll`, `hit_flinch_pitch`,
//! `hit_flinch_roll`, `landing_dip_offset`, `viewmodel_landing_offset`,
//! `punch_decay`, `hit_flinch_decay`, `hit_flinch_decay_for`, `land_dip_decay`,
//! `land_dip_decay_for`) stay unchanged for compatibility and tests.
//!
//! Eased camera motion curves: the first-person walk-bob amplitude and strafe
//! bank target use cubic smoothstep responses (`s = t * t * (3.0 - 2.0 * t)`)
//! via [`camera_bob_weight_eased`] / [`camera_bob_offset_eased`] and
//! [`strafe_lean_target_eased`] (wired in `update_camera`). Guards, endpoints
//! and midpoints are preserved (rest, dead, non-finite and non-positive
//! `sprint_speed` give `0.0`; full sprint and beyond give the full amplitude
//! or roll; half speed gives the same value as the legacy linear curve), while
//! both curves have zero slope at rest and at full sprint / the lateral clamp
//! ends, so gentle walks and strafes soften (quarter sprint bob weight 0.15625
//! vs 0.25, quarter-reference bank 0.15625 vs 0.25 of the peak) and near-max
//! motion settles in sooner (three-quarter bob weight 0.84375 vs 0.75,
//! three-quarter-reference bank 0.84375 vs 0.75). The per-frame smoothing
//! (`strafe_lean_step_for`), raw weights and legacy linear
//! [`camera_bob_offset`] / [`strafe_lean_target`] curves stay unchanged for
//! compatibility and tests.
//!
//! Walk-bob lateral sway and roll: alongside the vertical eye bob
//! ([`camera_bob_offset_eased`], amplitude [`CAMERA_BOB_AMP_M`] at twice the
//! step frequency `sin(2 * bob_phase)`), the shared first-person camera also
//! gets a subtle side-to-side lateral sway via
//! [`camera_bob_lateral_offset`] (peak [`CAMERA_BOB_LATERAL_AMP_M`] = 0.004 m
//! at full sprint, along the camera right vector `(cos(yaw), 0, -sin(yaw))`)
//! and a gentle camera roll via [`camera_bob_roll_rad`] (peak
//! [`CAMERA_BOB_ROLL_RAD`] = 0.004 rad, about 0.23 degrees, at full sprint).
//! Both new terms run at the step frequency `sin(bob_phase)` (half the
//! vertical bob's rate, in sync with the viewmodel's horizontal bob) and use
//! the same cubic smoothstep speed weight [`camera_bob_weight_eased`] (zero
//! slope at rest and full sprint) and guards as [`camera_bob_offset_eased`]:
//! they are exactly `0.0` at rest, when dead, or for non-finite / non-positive
//! inputs, so the resting eye and rotation stay bit-identical, and the lateral
//! sway and roll peak together while the head traces a subtle figure-eight.
//!
//! Floor-loot prompt: while a loot item is in pickup range the HUD interact
//! line is built by [`loot_pickup_prompt`], which shows the weapon's name
//! plus its magazine size, total damage per shot (`damage * pellets`), fire
//! mode (`auto`/`semi` via [`fire_mode_label`]), reload seconds
//! (sanitised via [`pickup_prompt_reload_s`]) and the weapon's headshot
//! multiplier (`{hs:.1}x head`, sanitised via
//! [`pickup_prompt_headshot_mult`]). At runtime the HUD calls
//! [`loot_pickup_prompt_hint`] instead, which swaps the leading `[E]` for
//! `[E / Y]` while a gamepad is connected so controller players can discover
//! the North (Y on Xbox) pickup button; keyboard-only players still see
//! `[E]`.
//!
//! Muzzle flash: the single pooled muzzle `PointLight` takes its colour from
//! [`muzzle_light_color`], its reach from [`muzzle_light_range`] and its peak
//! intensity from [`muzzle_light_scale`] via [`muzzle_light_intensity_eased`],
//! so heavy guns (sniper, shotgun, lmg) flash brighter and wider and the smg
//! softer and tighter. The live light decays on the eased quadratic curve
//! from [`muzzle_light_intensity_eased`]
//! (`t = (timer / muzzle_flash_life_s).clamp(0, 1)`, `t^2`: full peak at shot,
//! faster initial falloff than a linear ramp, zero slope as the timer reaches
//! 0, same per-weapon window and peak as legacy) over the per-weapon flash
//! window [`muzzle_flash_life_s`] (base [`MUZZLE_FLASH_LIFE_S`] scaled by
//! [`muzzle_flash_life_scale`]): sniper 0.10 s, lmg 0.092 s, shotgun 0.088 s,
//! rifle 0.08 s, smg 0.068 s. The legacy linear [`muzzle_light_intensity`]
//! stays unchanged for compatibility and tests (with `allow(dead_code)` if
//! clippy requires it). The live intensity is also modulated by the
//! cubic-smoothstep-eased [`muzzle_light_flicker_eased`] of elapsed time
//! between [`MUZZLE_LIGHT_FLICKER_MIN`] (0.82) and 1.0 at
//! [`MUZZLE_LIGHT_FLICKER_RAD_PER_S`] (110 rad/s, about 1.4 cycles across the
//! rifle's 0.08 s flash) so the flash reads as a crisp spark rather than a
//! smooth ramp, lingering at its crest/trough with zero slope there and
//! moving faster through the shoulders (matching the raw sine at the crest,
//! trough, crossings and `t = 0`); the peak never exceeds
//! [`muzzle_light_intensity`], and non-finite time returns 1.0. The live light
//! colour is also refreshed every frame in `update_viewmodel` via the pure
//! guarded [`muzzle_light_flicker_warm_color_eased`] helper, which pulls each
//! sRGB channel of the unchanged [`muzzle_light_color`]`(weapon_id)` toward
//! [`MUZZLE_LIGHT_FLICKER_WARM_RGB`] (warm bright near-white
//! `[1.0, 0.93, 0.78]`) by up to [`MUZZLE_LIGHT_FLICKER_WARM_PULL`] (0.22) in
//! sync with the eased flicker crest (eased normalized weight 0 at
//! trough..=1 at crest), so each flash pulses warm and cools back to its
//! weapon hue internally while keeping that hue; non-finite time returns the
//! base colour exactly and alpha stays 1.0. The live flicker intensity and
//! warm tint share a per-weapon flicker tempo via
//! [`muzzle_light_flicker_rate_scale`]`(weapon_id)` (sniper 0.8 -> 88 rad/s,
//! shotgun 0.85 -> 93.5, lmg 0.9 -> 99, smg 1.3 -> 143, rifle and
//! unknown/empty ids 1.0 -> 110 rad/s), used by
//! [`muzzle_light_flicker_for_eased`]`(weapon_id, t)` and
//! [`muzzle_light_flicker_warm_color_for_eased`]`(weapon_id, t)` in
//! `update_viewmodel` so intensity flicker and tint shimmer stay in sync:
//! heavy weapons pulse a touch lazier while the SMG strobes quicker. The
//! legacy raw [`muzzle_light_flicker`], [`muzzle_light_flicker_warm_color`],
//! [`muzzle_light_flicker_for`] and
//! [`muzzle_light_flicker_warm_color_for`] helpers stay unchanged (rifle and
//! unknown/empty ids reproduce the static ease helpers exactly); non-finite
//! time still falls back to 1.0 and the base colour, and the `[0.82, 1.0]`
//! bounds and 0.22 warm pull are unchanged.
//!
//! Map ownership: client collision/prediction, the renderer and the server
//! all build from the shared active-map seam in `shared::voxel`, selected
//! by `BR_MAP` (`build_active_map`, `build_active_map_with_spawns_and_loot`).
//! This module's [`LocalWorld`] grid is loaded once in [`install`] from
//! `build_active_map_with_spawns_and_loot()`; [`build_game_map`] is the
//! grid-only form, pinned by tests to `build_test_map(TEST_MAP_SEED)`.
//!
//! Footstep dust parity: local strides from `FootstepScheduler` emit the same
//! ground dust puff as remote footsteps (`predicted.pos + Vec3::Y * 0.05`,
//! [`footstep_dust_count`] 4 sprint / 2 walk cubes and
//! [`footstep_dust_scale`] 1.2 sprint / 1.0 walk cube size) and share the
//! sprint-speed threshold via [`FOOTSTEP_SPRINT_SPEED_MPS`] and
//! [`footstep_sprinting`].
//!
//! Low-health warning cadence: the one-time crossing cue from
//! [`crossed_into_low_health`] fires on the authoritative damage ack that
//! drops health to or below [`LOW_HEALTH_FRAC`] while alive. While the local
//! player stays alive in that low band, `fixed_tick` drives
//! [`LocalPlayer::low_health_warn_timer`] through [`low_health_warn_step`] and
//! re-emits `SfxEvent::LowHealth` on the interval from
//! [`low_health_warn_interval_s`], which eases (cubic smoothstep) from
//! [`LOW_HEALTH_WARN_SLOW_S`] (2.4 s at the 30% threshold) down to
//! [`LOW_HEALTH_WARN_FAST_S`] (0.8 s near death) as health falls, so the
//! reminder accelerates with urgency; the timer clears outside the band and
//! on death, and the initial crossing cue still plays first.
//!
//! Clock offset: [`NetClient`] keeps a local median-of-last-5 Ping/Pong
//! estimate of RTT and server-clock offset (`rtt_samples_ms`,
//! `clock_offsets_s`, see `server_now_estimate`). The shared
//! `shared::netcode::ClockSync` exists but is not wired into the client.
//!
//! Gamepad look gate: first-person right-stick look is gated by
//! [`gamepad_look_allowed`] on pointer lock plus a hidden menu screen,
//! matching the mouse-look and mouse-wheel gates in `camera_input`, so a
//! connected controller cannot turn the camera while a menu is open or the
//! cursor is unlocked. The per-frame signed `(dyaw, dpitch)` delta comes
//! from the pure [`gamepad_look_delta`] helper at
//! [`GAMEPAD_LOOK_RAD_PER_S`] (2.4 rad/s, after [`deadzone`]), which guards
//! non-finite inputs and non-positive `dt` by returning `(0.0, 0.0)`
//! exactly; pitch stays clamped to +/-1.45 and yaw still goes through
//! `wrap_yaw`.
//!
//! Pointer capture for controller play: [`pointer_capture_requested`] gates
//! pointer lock on the menu being hidden and the cursor being unlocked, and
//! requests it for an in-game mouse left click (existing behavior), for the
//! one-frame menu-to-hidden transition while a gamepad is connected
//! (controller-only Play activation captures automatically without a mouse
//! click), or for a gamepad South/A confirm press in gameplay (recaptures
//! after Escape freed the cursor). Some menus never capture because the
//! cursor must stay clickable; after Escape unlock, holding a stick or button
//! does not auto-relock, only an explicit South/A press or mouse click does.
//!
//! Gamepad gameplay actions: alongside the sticks, triggers and face
//! buttons in `fixed_tick`, a connected controller can reload with West
//! (X on Xbox) through [`reload_input_pressed`] (suppressed while any menu
//! screen is open, like keyboard R) combined with
//! [`manual_reload_allowed`], which adds the alive-state gate matching
//! [`should_auto_reload`] so a dead player cannot start a manual reload
//! prediction, send a Reload request or emit reload audio. An in-flight
//! reload prediction is also cancelled on death: `fixed_tick` runs
//! `local.reloading` through [`reloading_after_death`] before the countdown
//! decrement, so a dead player's timer clears to `0.0` (it cannot count down
//! or refill `local.ammo` while dead). The reload audio cues are gated by
//! [`reload_audio_transition`], which returns `None` while dead, so this death
//! cancel clears the timer silently with no `ReloadEnd` cue (while alive,
//! [`reload_transition`] edges emit `ReloadStart` / `ReloadEnd` as before,
//! including weapon-switch cancels and server syncs), and `local.was_reloading`
//! is still updated unconditionally so no stale edge fires on respawn. Pick up
//! floor
//! loot with North (Y on Xbox) through [`interact_input_pressed`] (combined
//! with E inside the `can_interact` gate: menu hidden and alive), and cycle
//! owned weapons previous/next with D-pad Left/Right through
//! [`gamepad_weapon_cycle_steps`]. D-pad steps take precedence over pending
//! mouse-wheel steps (wheel input is still always drained so stale scroll
//! cannot fire later), the same `can_interact` gate applies, and cycling is
//! still one slot step per fixed tick. Firing uses the gamepad right trigger
//! as a click edge (mouse left / RT just-pressed) and, for automatic weapons
//! only, also while held: `pad_fire_held` samples RT digital-or-analog (the
//! same dual read as sprint) and is cleared while dead or a menu is open, and
//! [`fire_wanted`] combines it with the mouse LMB hold so controller players
//! get sustained automatic fire instead of one shot per press. Semi-auto
//! weapons fire only on the edge, and dry-fire stays edge-only (`fire_edge`),
//! so holding the trigger stays silent. Keyboard and mouse mappings are
//! unchanged.

use crate::audio::{
    AmbienceArea, AudioCue, AudioEventQueue, FootstepScheduler, SfxEvent, Surface, WeaponKind,
};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, PerspectiveProjection};
use bevy::input::gamepad::{Gamepad, GamepadAxis, GamepadButton};
use bevy::input::mouse::{MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::light::{NotShadowCaster, PointLight};
use bevy::math::EulerRot;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use glam::{Vec2, Vec3};
use shared::config::Config;
use shared::data::WeaponDef;
use shared::movement::{GrapplePhase, MoveState, PlayerInput, PlayerState};
use shared::netcode::{PendingBuffer, PendingEntry, ReconAction, SnapshotBuffer, reconcile};
use shared::protocol::{
    ClientMsg, LOOT_PICKUP_RANGE_M, LootItem, PROTOCOL_VERSION, ReliableClientEvent,
    ReliableServerEvent, ServerMsg, WeaponSlotState, decode_server, dequantize_cm, dequantize_vel,
    encode_client,
};
use shared::voxel::VoxelGrid;
use shared::world::WorldQuery;

use crate::menu::{MenuScreen, MenuState};
use crate::vfx::{
    casing_eject_for, footstep_dust_count, footstep_dust_scale, landing_dust_count,
    landing_dust_scale_eased,
};
use std::collections::HashMap;
use std::net::UdpSocket;
use std::sync::Arc;
use std::time::Instant;

/// Fixed test-map spawn #0 (shared-map plateau centre). Kept for
/// compatibility/fallback only: the runtime local spawn is derived
/// from the shared source of truth via [`local_spawn`] /
/// [`local_spawn_on_grid`], which return exactly this value in fixed
/// mode but the mode-specific spawn #0 elsewhere.
pub const LOCAL_SPAWN: Vec3 = Vec3::new(32.0, 1.0, 32.0); // fixed-map plateau centre == server spawn #0

/// Local player's initial spawn: shared spawn #0 for the active map
/// (`shared::voxel::active_spawn_points(1)[0]`, the same derivation
/// the server sim uses for join index 0 on generated maps and on
/// BRMP maps with embedded spawns). Fixed mode: exactly
/// [`LOCAL_SPAWN`] `(32, 1, 32)`, unchanged. Behaviour change in
/// procedural mode: previously the client snapped the fixed centre
/// onto the procedural plateau, giving `(32, 3.25, 32)` while the
/// server did the same snap over its spiral — now both sides take
/// the mapgen point `(33.875, 3.25, 26.875)` for seed 1337, so the
/// first Ack still reconciles with ~zero error. Large mode: snapped
/// grid centre `(200, y, 200)`, as before. BRMP-file mode: embedded
/// spawn #0 when the file embeds any (snapped onto the grid, the
/// same derivation the server snaps at join), else the snapped grid
/// centre, as before (see [`local_spawn_on_grid`]).
#[allow(dead_code)] // install uses `local_spawn_on_grid` (no grid rebuild); tests pin this env-based form
pub fn local_spawn() -> Vec3 {
    shared::voxel::active_spawn_points(1)
        .into_iter()
        .next()
        .unwrap_or(LOCAL_SPAWN)
}

/// [`local_spawn`] on an already-built grid plus the embedded spawn
/// set from the same single construction (avoids rebuilding the
/// active map at install — material for large400, where the
/// generated branch below derives spawn #0 from `grid` alone):
/// generated modes delegate to `shared::voxel::spawn_points_on_grid`
/// with the env kind; BRMP-file mode (non-empty `embedded_spawns`,
/// which `build_active_map_with_spawns` only yields from the file)
/// takes embedded spawn #0 via the shared pure core
/// `spawn_points_for_map(grid, None, ..)` — the same centre-spiral
/// snap as before when the set is empty, the authored point snapped
/// onto `grid` when it is not.
pub fn local_spawn_on_grid(grid: &VoxelGrid, embedded_spawns: &[Vec3]) -> Vec3 {
    if !embedded_spawns.is_empty() {
        return shared::voxel::spawn_points_for_map(grid, None, embedded_spawns, 1)
            .into_iter()
            .next()
            .unwrap_or(LOCAL_SPAWN);
    }
    if shared::voxel::brmp_map_path().is_some() {
        // BRMP file embedding no spawns: shared fallback — grid-centre
        // spiral #0 snapped onto `grid` (the client's historic
        // derivation in this mode).
        return shared::voxel::spawn_points_for_map(grid, None, embedded_spawns, 1)
            .into_iter()
            .next()
            .unwrap_or(LOCAL_SPAWN);
    }
    shared::voxel::spawn_points_on_grid(grid, shared::voxel::active_map_kind(), 1)
        .into_iter()
        .next()
        .unwrap_or(LOCAL_SPAWN)
}

/// The full spawn set client startup validation checks: the SAME set
/// the server validates at boot (`ServerSim::build` in server `sim.rs`,
/// PR #38/#94), derived from the already-built `grid` + embedded set
/// via the shared pure cores — never a second active-map build (the
/// large400 avoidance from PR #94; these cores are pure formulas over
/// `grid`, `mapgen::spawn_points` for procedural, no grid construction):
///
/// - `kind = Some(k)` (generated map): exactly `count` points from
///   `shared::voxel::spawn_points_on_grid(grid, k, count)`, snapped
///   onto `grid` by the shared core (the server snaps its
///   `spawn_pos_yaw_impl` derivation the same way; the snap is
///   idempotent on the shared branch). `embedded_spawns` is ignored,
///   as in the shared core. Install passes `count = cfg.max_players`
///   from its own `cfg` (`Config::default()` today, `game.rs` install
///   — the same default the server falls back to when
///   `data/config.ron` is unreadable; both are 20 today).
/// - `kind = None` + non-empty `embedded_spawns` (BRMP-file map):
///   exactly the embedded set, snapped onto `grid` — the server
///   validates `embedded.len()` points in this mode, NOT a
///   `max_players`-length cycle, so `count` does not apply here (the
///   shared core with `count = embedded.len()` cycles nowhere). Yaw
///   is irrelevant: feet positions only, matching the server's
///   `snap_spawn_to_grid` over each embedded point.
/// - `kind = None` + empty `embedded_spawns` (BRMP file embedding
///   none): the shared centre-spiral fallback,
///   `spawn_points_for_map(grid, None, &[], count)` snapped onto
///   `grid` — `count` honored. Spawn #0 is the snapped grid centre,
///   equal to the client's `local_spawn_on_grid` result in this mode
///   (pre-existing divergence from the server's historic
///   fixed-centre spiral / large-grid wide spiral in this corner is
///   documented in `shared::voxel::active_spawn_points` and
///   `docs/MAP.md`; unchanged here).
///
/// In every mode spawn #0 equals [`local_spawn_on_grid`]'s result for
/// the same grid + embedded set, so the validated set still contains
/// the client's own spawn — plus every remote join spawn the server
/// would check.
pub fn validation_spawns_on_grid(
    grid: &VoxelGrid,
    kind: Option<shared::voxel::ActiveMapKind>,
    embedded_spawns: &[Vec3],
    count: usize,
) -> Vec<Vec3> {
    match kind {
        Some(kind) => shared::voxel::spawn_points_on_grid(grid, kind, count),
        None if !embedded_spawns.is_empty() => {
            shared::voxel::spawn_points_for_map(grid, None, embedded_spawns, embedded_spawns.len())
        }
        None => shared::voxel::spawn_points_for_map(grid, None, embedded_spawns, count),
    }
}
const MOUSE_SENS: f32 = 0.0022;
const TRACER_POOL: usize = 32;
const TRACER_LIFE_S: f32 = 0.12;
/// Base tracer thickness in metres at width scale 1.0 (the rifle baseline),
/// before the taper curve and any per-weapon [`tracer_width_scale`] factor.
pub const TRACER_BASE_WIDTH_M: f32 = 0.05;
/// Fractional extra thickness of the tracer spawn head pop at `t01 == 0.0`:
/// the modulation peaks at `1.0 + TRACER_HEAD_POP_AMP` (1.35x) and settles
/// out over the first [`TRACER_HEAD_POP_FRAC`] of the tracer's life. The
/// runtime [`tracer_spark_scale_eased`] helper decays this residual
/// quadratically, while the legacy linear [`tracer_spark_scale`] stays
/// unchanged for compatibility and tests.
pub const TRACER_HEAD_POP_AMP: f32 = 0.35;
/// Fraction of a tracer's life over which the spawn head pop settles to zero
/// (0.18 = first 18% of the streak). Runtime [`tracer_spark_scale_eased`]
/// eases the residual quadratically across this window; legacy
/// [`tracer_spark_scale`] fades linearly.
pub const TRACER_HEAD_POP_FRAC: f32 = 0.18;
/// Fractional amplitude of the subtle spark shimmer layered on the tracer
/// thickness after the head pop: +/-0.10 around 1.0.
pub const TRACER_SPARK_AMP: f32 = 0.10;
/// Number of full sine cycles of the tracer spark shimmer across one
/// tracer lifetime.
pub const TRACER_SPARK_CYCLES: f32 = 2.0;
/// Fractional amplitude of the live tracer-tint shimmer: the shared additive
/// tracer material's base and emissive rgb are multiplied per frame by
/// `tracer_shimmer(t)` swinging between `1.0 - AMP` (0.88x) and `1.0 + AMP`
/// (1.12x), so flying streaks glimmer like hot energy.
pub const TRACER_SHIMMER_AMP: f32 = 0.12;
/// Angular rate (radians per second) of the live tracer-tint shimmer: a fast
/// ~4.6-cycle-per-second glint at 29 rad/s.
pub const TRACER_SHIMMER_RAD_PER_S: f32 = 29.0;
/// Hitmarker lifetime (seconds) after a confirmed hit. Public so `hud.rs`
/// can pin its crosshair hit-pop decay window (`CROSS_HIT_POP_S`) to this
/// value: the pop must end exactly as the hitmarker clears.
pub const HITMARKER_S: f32 = 0.1;
const RECON_DECAY_S: f32 = 0.1;
/// Remote interpolation delay: snapshots are sampled at
/// `render_t - INTERP_DELAY_S` by `update_remotes`. Public so `hud.rs`
/// samples remote positions with the exact same delay for nameplates.
pub const INTERP_DELAY_S: f32 = 0.1;
const REMOTE_DESPAWN_S: f32 = 2.0;

/// Dedicated viewmodel pass (plan RENDERING: own FOV and depth, so it does
/// not fight the world camera / temporal AA): world camera 75°, viewmodel
/// camera 55° on layer 1 with `order = 1` and no colour clear. Pattern
/// follows Bevy 0.20.1 `examples/camera/first_person_view_model.rs`
/// (verified in the registry sources). Timeboxed attempt: if the
/// BR_SCREENSHOT capture comes out black or the second camera panics,
/// this whole pass is reverted and the viewmodel keeps sharing the
/// world camera.
pub const WORLD_FOV_RAD: f32 = 75.0_f32.to_radians();
pub const VIEWMODEL_FOV_RAD: f32 = 55.0_f32.to_radians();
pub const VIEWMODEL_LAYER: usize = 1;

/// Extra world-camera field of view (radians) once horizontal speed
/// reaches sprint speed: a small "speed rush" widening used by most
/// shooters. Ramps in smoothly from walk speed and is capped here, so
/// slide boosts above sprint do not widen the view further. The kick
/// amount is scaled per weapon by [`fov_kick_scale`] through
/// [`speed_fov_for`] (base kick for rifle/unknown/empty ids).
pub const SPRINT_FOV_KICK_RAD: f32 = 6.0_f32.to_radians();
/// Extra world-camera field of view (radians, ~0.34 deg at recoil display
/// weight 1.0) added as a subtle recoil FOV punch on top of the speed-FOV
/// target in `update_camera`. Scaled by the eased recoil display weight via
/// [`fov_recoil_kick`] (sniper/shotgun peaks add ~0.46 deg), zero at rest so
/// the resting/base view is unchanged, and smoothed by [`fov_step_for`].
pub const FOV_RECOIL_KICK_RAD: f32 = 0.006;
/// Response rate (1/s) of the world-camera FOV smoothing. The rate is
/// scaled per weapon by [`fov_response_scale`] through [`fov_step_for`]
/// (base 8.0/s for rifle/unknown/empty ids).
pub const FOV_RESPONSE_PER_S: f32 = 8.0;

/// Marker on the (single) world camera spawned in main.rs.
#[derive(Component)]
pub struct WorldCamera;

/// Marker on the dedicated viewmodel camera spawned in `setup_visuals`.
#[derive(Component)]
pub struct ViewmodelCamera;

// ---------------------------------------------------------------------------
// Shared active map (grid-only form; runtime install loads spawns + loot too).
// ---------------------------------------------------------------------------

/// Grid-only form of the shared active map (same grid as server + renderer).
#[allow(dead_code)] // install uses `build_active_map_with_spawns_and_loot` (single load); tests pin this grid-only form
pub fn build_game_map() -> VoxelGrid {
    // BR_MAP selects the shared active map (fixed / procedural / large /
    // BRMP file) identically for client prediction, renderer and server.
    shared::voxel::build_active_map()
}

// ---------------------------------------------------------------------------
// Resources
// ---------------------------------------------------------------------------

/// Rebindable keys (plan MOVEMENT: input is rebindable). Defaults per spec.
#[derive(Resource, Clone, Copy, Debug)]
pub struct KeyBindings {
    pub forward: KeyCode,
    pub back: KeyCode,
    pub left: KeyCode,
    pub right: KeyCode,
    pub jump: KeyCode,
    pub slide: KeyCode,
    pub sprint: KeyCode,
    pub grapple_alt: KeyCode,
    pub reload: KeyCode,
    pub debug: KeyCode,
    pub help: KeyCode,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            forward: KeyCode::KeyW,
            back: KeyCode::KeyS,
            left: KeyCode::KeyA,
            right: KeyCode::KeyD,
            jump: KeyCode::Space,
            slide: KeyCode::KeyC,
            sprint: KeyCode::ShiftLeft,
            grapple_alt: KeyCode::KeyF,
            reload: KeyCode::KeyR,
            debug: KeyCode::F1,
            help: KeyCode::KeyH,
        }
    }
}

#[derive(Resource)]
pub struct LocalWorld {
    pub grid: Arc<VoxelGrid>,
    pub cfg: Config,
}

#[derive(Resource)]
pub struct LocalPlayer {
    pub state: PlayerState,
    pub pending: PendingBuffer,
    pub seq: u32,
    pub acked_seq: u32,
    pub visual_offset: Vec3,
    pub last_recon_error_m: f32,
    pub corrections_window: u32,
    pub corrections_per_sec: f32,
    pub ammo: u32,
    /// Seconds of reload remaining; 0 = not reloading.
    pub reloading: f32,
    /// Last fixed tick's reload state (`reloading > 0.0`), updated every tick
    /// and used by [`reload_audio_transition`] (alive-gated [`reload_transition`])
    /// to emit `ReloadStart` / `ReloadEnd` once per alive edge.
    pub was_reloading: bool,
    pub fire_cooldown: f32,
    /// Viewmodel recoil kick weight: set on each local shot to the
    /// per-weapon weight from [`viewmodel_kick_scale`] (sniper strongest,
    /// SMG softest, rifle `1.0` baseline) and decayed linearly to zero in
    /// [`update_viewmodel`] at [`RECOIL_DECAY_PER_S`] (5/s) scaled per
    /// weapon by [`viewmodel_kick_recovery_scale`] via
    /// [`viewmodel_kick_decay`] (heavy weapons settle a little slower, the
    /// SMG snaps back quicker), which pushes the gun back and up in
    /// proportion to this weight. The raw stored weight keeps its linear
    /// decay; the runtime maps only the display weight through
    /// [`viewmodel_recoil_weight_eased`] before applying the back/up offsets
    /// in `update_viewmodel`, so the sub-unit kick eases with zero slope at
    /// rest and at `1.0` while the excess above `1.0` stays linear.
    pub recoil: f32,
    /// Camera recoil punch weight (`0.0..=1.0`): set on each local shot
    /// (scaled by [`cam_punch_scale`]) and decayed linearly to zero in ~133 ms
    /// by [`punch_decay`], with the decay rate scaled per weapon by
    /// [`cam_punch_recovery_scale`] via [`cam_punch_decay`] (heavy weapons
    /// settle a little slower, the SMG snaps back quicker). The runtime maps
    /// the display weight through [`cam_punch_weight_eased`] before
    /// [`camera_punch_pitch`] / [`camera_punch_roll`] in `update_camera`,
    /// kicking the camera view up (plus a tiny roll) so both the world and
    /// viewmodel cameras share it; the raw weight keeps its linear decay.
    pub cam_punch: f32,
    /// Hit flinch weight (`0.0..=1.0`): set from [`hit_flinch_kick_eased`]
    /// when an authoritative ack drops local health (via
    /// [`health_damage_drop`]), scaled by the size of the health drop: the
    /// runtime cubic-smoothstep ramp starts at the minimum
    /// [`HIT_FLINCH_MIN_KICK`] for a small chip hit (chips barely rise above
    /// it while heavy hits ramp quickly) and reaches `1.0` at
    /// [`HIT_FLINCH_FULL_FRAC`] of max health lost in one hit (bigger
    /// hits clamp at `1.0`); the legacy linear [`hit_flinch_kick`] stays
    /// unchanged for compatibility and tests. Decayed linearly to zero by
    /// [`hit_flinch_decay_for`] at
    /// the start of `update_camera`, with the decay rate scaled per weapon by
    /// [`hit_flinch_recovery_scale`] (heavy weapons settle slower, the SMG
    /// quicker; rifle baseline, ~167 ms for a full rifle flinch). The runtime
    /// maps the display weight through [`hit_flinch_weight_eased`] before
    /// [`hit_flinch_pitch`] / [`hit_flinch_roll`], kicking the first-person
    /// camera briefly down plus a tiny roll so damage has physical weight; at
    /// rest `0.0` leaves the camera rotation unchanged (smoothstep(0) = 0).
    /// Shield-only damage does not trigger it.
    pub hit_flinch: f32,
    /// Landing camera dip weight (`0.0..=1.0`): set on each hard local
    /// landing (scaled by [`landing_dip_scale_eased`], the runtime
    /// cubic-smoothstep ramp with the same thresholds as the legacy linear
    /// [`landing_dip_scale`], from the pre-contact descent
    /// speed) and decayed linearly by [`land_dip_decay_for`] with the
    /// per-weapon [`land_dip_recovery_scale`] (heavy weapons settle slower,
    /// the SMG quicker; rifle baseline, ~154 ms base for rifle). The runtime
    /// maps the display weight through [`land_dip_weight_eased`] before
    /// [`landing_dip_offset`] in `update_camera` (shared by the world and
    /// viewmodel cameras) and [`viewmodel_landing_offset`] in
    /// `update_viewmodel`, dropping the first-person eye so landings have
    /// weight; the raw weight keeps its linear decay.
    pub land_dip: f32,
    /// Slide camera tilt weight (`0.0..=1.0`): eased toward `1.0` while the
    /// local player is [`MoveState::Sliding`] and back toward `0.0` once
    /// the slide ends, via [`slide_tilt_step_for`] in `update_viewmodel`
    /// with the per-weapon [`slide_tilt_response_scale`] (heavy weapons ease
    /// into and out of the lean a little slower, the SMG snaps quicker,
    /// rifle baseline). Rolled into the first-person camera by
    /// [`slide_camera_roll_eased`] in `update_camera` (cubic smoothstep of
    /// the raw weight scaled by [`SLIDE_ROLL_RAD`], zero slope at upright and
    /// full tilt; legacy linear [`slide_camera_roll`] kept for tests) so the
    /// world and viewmodel cameras lean together.
    pub slide_tilt: f32,
    /// Accumulated seconds toward the next slide dust puff while the local
    /// player is sliding on the ground (scaled by [`SLIDE_DUST_INTERVAL_S`]):
    /// stepped by [`slide_dust_step`] each fixed tick in a slide-dust trail
    /// block, reset to `0.0` whenever the player is not sliding.
    pub slide_dust_timer: f32,
    /// Dry-fire viewmodel kick weight (`0.0..=1.0`): set to `1.0` on a
    /// dry-fire edge (trigger pulled with an empty magazine or mid-reload)
    /// and decayed to zero in ~143 ms at [`DRY_FIRE_KICK_DECAY_PER_S`],
    /// scaled per weapon by [`dry_fire_recovery_scale`] via
    /// [`dry_fire_kick_decay_for`] in `update_viewmodel` (heavy weapons settle
    /// a little slower, the SMG snaps back quicker). The raw stored weight
    /// keeps its linear decay; the runtime maps only the display weight
    /// through [`dry_fire_weight_eased`] before
    /// [`viewmodel_dry_fire_offset`] in `update_viewmodel`, cubic-smoothing
    /// the down/back nudge so the empty click eases softly at rest and at full
    /// weight while endpoints and midpoint are preserved. The nudge moves only
    /// the viewmodel and never the camera, FOV, or hitmarker.
    pub dry_fire_kick: f32,
    /// Smoothed strafe camera bank roll (radians, within
    /// `-STRAFE_ROLL_RAD..=STRAFE_ROLL_RAD`): eased toward
    /// `strafe_lean_target_eased(strafe_lateral_speed(vel, yaw))` each frame in
    /// `update_camera` via [`strafe_lean_step_for`] (which delegates to
    /// [`strafe_lean_step`] with `dt` scaled by the per-weapon
    /// [`strafe_lean_response_scale`], so heavy weapons bank slower and the SMG
    /// banks snappier, with the rifle baseline) and added to the Z roll of the
    /// first-person camera rotation so the world and viewmodel cameras lean
    /// together into sideways movement. Defaults to `0.0` (resting camera
    /// unchanged).
    pub strafe_lean: f32,
    pub muzzle_timer: f32,
    pub hitmarker_timer: f32,
    pub tentative_hitmarker: bool,
    /// Seconds remaining until the next periodic low-health warning cue:
    /// driven each fixed tick by [`low_health_warn_step`] while the local
    /// player is alive in the low-health band (below [`LOW_HEALTH_FRAC`]),
    /// reloading the current interval from [`low_health_warn_interval_s`] on
    /// each re-emitted `SfxEvent::LowHealth`; `0.0` when not in the low band
    /// or dead (the one-time crossing cue from [`crossed_into_low_health`]
    /// still fires on the damage ack that enters the band).
    pub low_health_warn_timer: f32,
    pub grapple_rejected_timer: f32,
    pub death_cause: Option<String>,
    pub lobby_ready: Vec<u16>,
    pub lobby_total: u16,
    pub lobby_state: u8,
    pub match_seed: u32,
    pub need_snap: bool,
    pub last_ack_pos: Vec3,
    /// Shots queued for the next `update_tracers` tick:
    /// `(from, to, width_scale, life_scale)` where `width_scale` is
    /// [`tracer_width_scale`] and `life_scale` is [`tracer_life_scale`] for the
    /// shooter's weapon (so remote tracers keep their own thickness and
    /// lifetime, not the local gun's).
    pub pending_tracers: Vec<(Vec3, Vec3, f32, f32)>,
    /// Accumulated walk-bob phase (radians): advanced in `fixed_tick` by
    /// horizontal speed * dt * 1.6. The viewmodel uses `(bob_phase * 2.0).sin()`
    /// for its vertical bob, and [`camera_bob_offset_eased`] uses the same phase
    /// so the first-person eye and weapon bob together (up to
    /// [`CAMERA_BOB_AMP_M`] at full sprint via the cubic smoothstep
    /// [`camera_bob_weight_eased`], zero at rest or when dead).
    pub bob_phase: f32,
    pub step_sched: FootstepScheduler,
    pub prev_grounded: bool,
    pub prev_vy: f32,
    pub prev_move_state: shared::movement::MoveState,
    /// Last fixed tick's grapple phase, used by [`grapple_released`],
    /// [`grapple_ready`] and [`grapple_attached`] to play `GrappleRelease`,
    /// `GrappleCooldownReady` and `GrappleRopeTravel` once per transition.
    pub prev_grapple_phase: GrapplePhase,
    /// World-space surface point the grapple would attach to for the current
    /// aim (from [`shared::movement::validate_grapple`], the same rule the
    /// server runs), or `None` when no marker should be drawn (menu open,
    /// dead, cooldown, attached, out of range, or non-grappleable surface).
    /// Recomputed every fixed tick and rendered by `grapple_aim.rs`.
    pub grapple_aim: Option<Vec3>,
    /// Whether the grapple input was held on the last fixed tick, used by
    /// [`grapple_fire_edge`] to play `GrappleFire` once per press.
    pub was_grapple_held: bool,
    /// Equipped weapon def (drives the fire path + HUD). Updated
    /// optimistically on switch keys and corrected by the server's
    /// `WeaponState`, which is authoritative.
    pub weapon: WeaponDef,
    // HUD-state feed (menus #2): counters fed by reliable events in
    // `net_recv`, consumed read-only by hud.rs / menu.rs lobby blocks.
    /// Confirmed kills this match (HitConfirm `killed`).
    pub kills: u32,
    /// Last HitConfirm outcome, for hitmarker styling.
    pub last_hit_killed: bool,
    pub last_hit_damage: f32,
    /// Latest server-sent zone target radius (ZoneWarning); starts at
    /// `cfg.zone_start_radius`.
    pub zone_radius: f32,
    /// Last server-revealed token balance parsed from a ShopResult
    /// reason ("insufficient funds: have N"); the protocol has no
    /// balance field, so this stays `None` until a purchase fails.
    pub token_balance: Option<u64>,
    /// Approximate placement: alive count (self included) at death,
    /// observed from snapshot health; 1 when MatchEnd names us winner.
    pub placement_est: Option<u32>,
    pub match_winner: Option<u16>,
    /// Full weapon catalog (`data/weapons.ron` when readable, else the
    /// built-in table mirroring it) for id -> def lookups.
    pub weapon_catalog: Vec<WeaponDef>,
    /// Owned weapons in slot order (slot 1 first), server-synced.
    pub owned_weapons: Vec<WeaponDef>,
    /// Previously equipped weapon id (Q target; server-synced).
    pub previous_weapon_id: String,
    /// Last server/predicted magazine per weapon id.
    pub ammo_by_weapon: HashMap<String, u32>,
    /// Floor loot currently known to be on the map (LootSpawn/Despawn).
    pub loot_items: Vec<LootItem>,
    /// HUD interact prompt line ("" = none), recomputed each tick.
    pub interact_prompt: String,
    /// Monotonic counter bumped once per server-accepted local floor-loot
    /// pickup (`LootPickupResult ok: true`); the HUD observes changes to
    /// push a cyan "Picked up ..." kill-feed row.
    pub pickup_notice: u32,
    /// Display name of the most recently accepted local pickup (from
    /// [`pickup_display_name`]), shown in that kill-feed row.
    pub pickup_notice_name: String,
}

impl LocalPlayer {
    fn weapon_def(&self, id: &str) -> WeaponDef {
        self.weapon_catalog
            .iter()
            .find(|w| w.id == id)
            .cloned()
            .unwrap_or_else(WeaponDef::default)
    }

    /// Apply the server's authoritative inventory (`WeaponState`):
    /// owned slots, equipped weapon + its ammo/reload, previous weapon.
    fn apply_weapon_state(&mut self, equipped: &str, previous: &str, slots: &[WeaponSlotState]) {
        self.owned_weapons = slots
            .iter()
            .map(|s| self.weapon_def(&s.weapon_id))
            .collect();
        self.ammo_by_weapon = slots
            .iter()
            .map(|s| (s.weapon_id.clone(), s.ammo_left))
            .collect();
        self.previous_weapon_id = previous.to_string();
        self.weapon = self.weapon_def(equipped);
        if let Some(slot) = slots.iter().find(|s| s.weapon_id == equipped) {
            self.ammo = slot.ammo_left;
            if slot.reloading {
                if self.reloading <= 0.0 {
                    self.reloading = self.weapon.reload_s;
                }
            } else {
                self.reloading = 0.0;
            }
        }
    }
}

/// Fire-mode label for the pickup prompt: `auto` when `automatic`,
/// otherwise `semi`. ASCII, deterministic. Pure.
pub fn fire_mode_label(automatic: bool) -> &'static str {
    if automatic { "auto" } else { "semi" }
}

/// Sanitised reload time (seconds) for the pickup prompt: positive finite
/// reload times pass through unchanged; zero, negative, non-finite or NaN
/// values fall back to 0.0. Always finite and non-negative. Pure.
pub fn pickup_prompt_reload_s(reload_s: f32) -> f32 {
    if reload_s.is_finite() && reload_s > 0.0 {
        reload_s
    } else {
        0.0
    }
}

/// Sanitised headshot multiplier for the pickup prompt and equip toast
/// stats: non-finite values fall back to 1.0, finite values clamp to
/// `[1.0, 10.0]` (a multiplier below 1.0 cannot weaken headshots in the
/// readout; extreme values clamp), otherwise the value passes through
/// unchanged. Always finite and in `1.0..=10.0`. Pure.
pub fn pickup_prompt_headshot_mult(headshot_mult: f32) -> f32 {
    if !headshot_mult.is_finite() {
        return 1.0;
    }
    headshot_mult.clamp(1.0, 10.0)
}

/// Local pickup prompt for a floor-loot weapon: `[E] Pick up {name} ({mag}
/// mag, {dmg:.0} dmg, {mode}, {reload:.1}s reload, {hs:.1}x head)` where
/// total damage per shot is `damage * pellets` (pellets treated as at least
/// 1, non-finite/negative damage -> 0), `mode` is `auto`/`semi` from
/// [`fire_mode_label`], reload seconds come from
/// [`pickup_prompt_reload_s`] (non-finite/negative -> 0.0), and the
/// headshot multiplier `hs` comes from [`pickup_prompt_headshot_mult`]
/// (non-finite -> 1.0, clamped `1.0..=10.0`). The name is trimmed; if
/// empty, falls back to the trimmed weapon id. Always single-line
/// deterministic ASCII text. Pure.
pub fn loot_pickup_prompt(def: &shared::data::WeaponDef) -> String {
    let name = def.name.trim();
    let fallback = def.id.trim();
    let label = if name.is_empty() { fallback } else { name };
    let per_pellet = if def.damage.is_finite() && def.damage > 0.0 {
        def.damage
    } else {
        0.0
    };
    let raw = per_pellet * def.pellets.max(1) as f32;
    let dmg = if raw.is_finite() { raw } else { 0.0 };
    let reload = pickup_prompt_reload_s(def.reload_s);
    let hs = pickup_prompt_headshot_mult(def.headshot_mult);
    format!(
        "[E] Pick up {label} ({} mag, {dmg:.0} dmg, {}, {reload:.1}s reload, {hs:.1}x head)",
        def.mag_size,
        fire_mode_label(def.automatic),
    )
}

/// HUD pickup prompt for a floor-loot weapon, adapted to the active input:
/// when `gamepad_connected` is false this returns [`loot_pickup_prompt`]
/// unchanged (`[E] Pick up ...`); when true the single leading `[E]` key
/// prefix is replaced by `[E / Y]` (`[E / Y] Pick up ...`) so controller
/// players can discover the gamepad North (Y on Xbox) pickup button. All
/// guards and normalisation (trimmed name, id fallback, damage * pellets,
/// reload and headshot sanitisation) are inherited from
/// [`loot_pickup_prompt`]; output is always single-line deterministic ASCII
/// text. Pure.
pub fn loot_pickup_prompt_hint(def: &shared::data::WeaponDef, gamepad_connected: bool) -> String {
    let prompt = loot_pickup_prompt(def);
    if gamepad_connected {
        prompt.replacen("[E]", "[E / Y]", 1)
    } else {
        prompt
    }
}

/// Display name for a floor-loot weapon id: the matching [`weapon_catalog`]
/// entry's `name`, or the raw id when the catalog has no such weapon (never
/// panics, never empty for a non-empty id).
pub fn pickup_display_name(catalog: &[WeaponDef], weapon_id: &str) -> String {
    catalog
        .iter()
        .find(|w| w.id == weapon_id)
        .map(|w| w.name.clone())
        .unwrap_or_else(|| weapon_id.to_string())
}

/// Weapon catalog for the client fire path: `data/weapons.ron` when a
/// candidate path is readable (same convention as the server), else a
/// built-in table mirroring that file exactly, so stats never diverge
/// from the server's authoritative rows in the common case.
pub fn weapon_catalog() -> Vec<WeaponDef> {
    for p in [
        "data/weapons.ron",
        "../../data/weapons.ron",
        "../data/weapons.ron",
    ] {
        if let Ok(s) = std::fs::read_to_string(p)
            && let Ok(v) = shared::data::load_weapons_ron(&s)
            && !v.is_empty()
        {
            return v;
        }
    }
    let mk = |id: &str,
              name: &str,
              damage: f32,
              hs: f32,
              interval: f32,
              mag: u32,
              reload: f32,
              range: f32,
              pellets: u32,
              auto: bool| WeaponDef {
        id: id.into(),
        name: name.into(),
        damage,
        headshot_mult: hs,
        fire_interval_s: interval,
        mag_size: mag,
        reload_s: reload,
        range_m: range,
        pellets,
        automatic: auto,
    };
    vec![
        mk("rifle", "Rifle", 25.0, 2.0, 0.12, 30, 1.6, 200.0, 1, true),
        mk(
            "shotgun",
            "Scattergun",
            9.0,
            1.5,
            0.9,
            6,
            2.2,
            60.0,
            8,
            false,
        ),
        mk(
            "sniper", "Longshot", 95.0, 2.0, 1.4, 5, 2.8, 400.0, 1, false,
        ),
        mk(
            "smg",
            "Ripper SMG",
            14.0,
            1.8,
            0.07,
            40,
            1.8,
            120.0,
            1,
            true,
        ),
        mk(
            "lmg",
            "Bulkhead LMG",
            18.0,
            1.8,
            0.09,
            75,
            3.5,
            180.0,
            1,
            true,
        ),
    ]
}

#[derive(Resource, Clone, Copy)]
pub struct CameraState {
    pub yaw: f32,
    pub pitch: f32,
    pub locked: bool,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            locked: false,
        }
    }
}

/// Pending mouse-wheel notches accumulated by `camera_input` (Update)
/// and consumed once per fixed tick by `fixed_tick`, where a non-zero
/// value steps the owned-weapon cycle by one slot. Positive = scroll up
/// (next weapon), negative = scroll down (previous weapon). Clamped to
/// +/-8 while accumulating so a runaway scroll burst cannot overflow.
#[derive(Resource, Default)]
pub struct WeaponScroll {
    pub pending: i32,
}

#[derive(Resource)]
pub struct NetClient {
    socket: Option<UdpSocket>,
    started: Instant,
    hello_sent: bool,
    pub player_id: Option<u16>,
    pub ping_ms: f32,
    pub sent_inputs: u64,
    pub acked_seq_high: u32,
    pub bytes_in_window: u64,
    pub bytes_out_window: u64,
    pub bandwidth_kb_s: f32,
    pub loss_est_pct: f32,
    ping_timer: f32,
    window_timer: f32,
    rtt_samples_ms: Vec<f32>,
    clock_offsets_s: Vec<f32>,
    last_server_time: f32,
    last_server_recv_client_t: f32,
    pub server_addr: String,
}

impl NetClient {
    pub fn now(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    /// Estimated server clock now: median Ping/Pong offset if available,
    /// else last snapshot time extrapolated by local elapsed time.
    pub fn server_now_estimate(&self) -> f32 {
        if let Some(off) = median(&self.clock_offsets_s) {
            self.now() + off
        } else if self.last_server_time > 0.0 {
            self.last_server_time + (self.now() - self.last_server_recv_client_t)
        } else {
            self.now()
        }
    }

    fn send(&mut self, msg: &ClientMsg) {
        let Some(sock) = &self.socket else { return };
        let bytes = encode_client(msg);
        self.bytes_out_window += bytes.len() as u64;
        if let Err(e) = sock.send(&bytes) {
            // Non-blocking WouldBlock / ICMP unreachable on localhost: drop.
            if e.kind() != std::io::ErrorKind::WouldBlock {
                eprintln!("client net send: {e}");
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct RemoteVisual {
    pub root: Entity,
    pub leg_l: Entity,
    pub leg_r: Entity,
    pub arm_l: Entity,
    pub arm_r: Entity,
}

#[derive(Resource, Default)]
pub struct RemotePlayers {
    pub buffers: HashMap<u16, SnapshotBuffer>,
    pub yaw: HashMap<u16, f32>,
    pub health: HashMap<u16, u8>,
    /// Last observed snapshot shield per remote (0..=255); mirrors
    /// `health` and is kept for the Tab scoreboard readout.
    pub shield: HashMap<u16, u8>,
    pub last_seen: HashMap<u16, f32>,
    pub entities: HashMap<u16, RemoteVisual>,
    pub step_scheds: HashMap<u16, FootstepScheduler>,
    /// Last frame's grounded heuristic per remote, for landing edges.
    pub grounded: HashMap<u16, bool>,
    /// Last frame's replicated vertical speed per remote. This mirrors
    /// `LocalPlayer::prev_vy`: a per-frame map, not a snapshot sample, so
    /// it matches the per-frame grounded heuristic above (buffer samples
    /// arrive at snapshot cadence, not render-frame cadence).
    pub prev_vy: HashMap<u16, f32>,
}

/// Shared handles created once at Startup. Materials are shared per palette
/// colour across all remote players (no per-player unique materials).
#[derive(Resource, Default)]
pub struct RemoteAssets {
    pub leg: Option<Handle<Mesh>>,
    pub torso: Option<Handle<Mesh>>,
    pub arm: Option<Handle<Mesh>>,
    pub head: Option<Handle<Mesh>>,
    pub body: Option<Handle<Mesh>>,
    pub barrel: Option<Handle<Mesh>>,
    pub grip: Option<Handle<Mesh>>,
    pub unit: Option<Handle<Mesh>>,
    pub palette: Vec<Handle<StandardMaterial>>,
    pub characters: Vec<WorldAssetRoot>,
    pub viewmodel_mat: Option<Handle<StandardMaterial>>,
    pub tracer_mat: Option<Handle<StandardMaterial>>,
}

impl RemoteAssets {
    pub fn ready(&self) -> bool {
        self.leg.is_some() && !self.palette.is_empty()
    }
    fn mat(&self, idx: usize) -> Handle<StandardMaterial> {
        let i = idx % self.palette.len().max(1);
        self.palette.get(i).cloned().unwrap_or_default()
    }
}

#[derive(Clone, Copy)]
pub struct Tracer {
    pub entity: Entity,
    pub from: Vec3,
    pub to: Vec3,
    pub age: f32,
    pub active: bool,
    /// Per-weapon thickness multiplier captured when the shot was queued
    /// (sanitised to `0.5..=2.0`, 1.0 for non-finite input).
    pub width_scale: f32,
    /// Per-weapon lifetime multiplier captured when the shot was queued
    /// (sanitised to `0.5..=1.5`, 1.0 legacy default / non-finite input).
    pub life_scale: f32,
}

#[derive(Resource, Default)]
pub struct TracerPool {
    pub items: Vec<Tracer>,
    pub next: usize,
}

#[derive(Resource, Default)]
pub struct Viewmodel {
    pub parts: Vec<Entity>,
    pub muzzle_light: Option<Entity>,
    pub camera: Option<Entity>,
    /// Shared unlit materials for the three viewmodel parts (body,
    /// barrel, grip). One handle per part class, recolored in place
    /// when the equipped weapon changes — no per-weapon materials.
    pub body_mat: Option<Handle<StandardMaterial>>,
    pub barrel_mat: Option<Handle<StandardMaterial>>,
    pub grip_mat: Option<Handle<StandardMaterial>>,
    /// Shared additive tracer material (one handle for the whole tracer
    /// pool), recolored in place alongside the finish so each weapon's
    /// shots have a recognisable colour.
    pub tracer_mat: Option<Handle<StandardMaterial>>,
    /// Weapon id whose finish is currently applied to the materials
    /// above (None until the first update or after a switch).
    pub applied_finish: Option<String>,
    /// Weapon id seen on the previous viewmodel update (None until the
    /// first frame). A mismatch against `LocalPlayer::weapon.id` starts
    /// the switch raise animation; None never animates (startup init).
    pub last_weapon: Option<String>,
    /// Seconds remaining on the weapon switch dip/raise curve
    /// (default 0.0 == at rest).
    pub switch_timer: f32,
    /// Camera yaw (radians) sampled on the previous viewmodel update;
    /// baseline for the per-frame look delta driving weapon sway.
    pub last_yaw: f32,
    /// Camera pitch (radians) sampled on the previous viewmodel update.
    pub last_pitch: f32,
    /// Current right-axis look-sway offset (metres, camera frame), eased
    /// toward [`sway_target_eased`]`(dyaw, dpitch)` via [`sway_step_for`] (which
    /// delegates to [`sway_step`] with `dt` scaled by the per-weapon
    /// [`viewmodel_sway_response_scale`], so heavy weapons follow and settle
    /// a little slower and the SMG snaps quicker, rifle baseline) in
    /// `update_viewmodel`.
    pub sway_x: f32,
    /// Current up-axis look-sway offset (metres, camera frame), eased via
    /// [`sway_step_for`] with the per-weapon
    /// [`viewmodel_sway_response_scale`] (heavy weapons slower, SMG
    /// snappier, rifle baseline).
    pub sway_y: f32,
    /// False until the first update records the camera yaw/pitch
    /// baseline, so startup never produces a phantom sway jolt.
    pub sway_init: bool,
    /// Current camera-right-axis strafe lag offset (metres, camera frame),
    /// eased toward `viewmodel_strafe_lag_target_eased(strafe_lateral_speed(vel,
    /// yaw))` (the signed-smoothstep runtime target; the legacy linear
    /// [`viewmodel_strafe_lag_target`] stays for compatibility/tests) via
    /// [`viewmodel_strafe_lag_step_for`] (which delegates to
    /// [`viewmodel_strafe_lag_step`] with `dt` scaled by the per-weapon
    /// [`viewmodel_strafe_lag_response_scale`], so heavy weapons ease slower
    /// and the SMG is snappier, rifle baseline) in `update_viewmodel`. Exactly
    /// 0.0 at rest and while dead.
    pub strafe_lag: f32,
    /// Current sprint pose weight (`0.0..=1.0`, camera frame), eased toward
    /// `sprint_pose_target(local.state.move_state)` via [`sprint_pose_step_for`]
    /// (which delegates to [`sprint_pose_step`] with `dt` scaled by the
    /// per-weapon [`viewmodel_sprint_response_scale`], so heavy weapons ease
    /// into/out of the carry pose a little slower and the SMG is snappier,
    /// rifle baseline) in `update_viewmodel`. Drives the downward offset
    /// ([`SPRINT_POSE_DOWN_M`]), backward offset ([`SPRINT_POSE_BACK_M`]) and
    /// view-axis cant ([`SPRINT_POSE_ROLL_RAD`]). Exactly 0.0 at rest and
    /// for every non-sprint move state, leaving the resting pose bit-identical.
    pub sprint_pose: f32,
    /// Current camera-up-axis airborne lag offset (metres, camera frame),
    /// eased toward `viewmodel_air_lag_target_eased(local.state.vel.y,
    /// local.state.grounded)` (the signed-smoothstep runtime target; the
    /// legacy linear [`viewmodel_air_lag_target`] stays for
    /// compatibility/tests) in `update_viewmodel` via
    /// [`viewmodel_air_lag_step_for`] with the per-weapon
    /// [`viewmodel_air_lag_response_scale`] (heavy weapons ease slower, SMG
    /// snappier, rifle baseline). Exactly 0.0 when grounded, dead, or at rest,
    /// leaving the resting pose bit-identical.
    pub air_lag: f32,
}

/// Viewmodel color scheme for one weapon: sRGB base colors for the
/// three cuboid parts. Keeps every gun readable at a glance without a
/// single extra mesh or draw call (materials are shared and recolored).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeaponFinish {
    pub body: [f32; 3],
    pub barrel: [f32; 3],
    pub grip: [f32; 3],
}

/// Finish table keyed by weapon id (`data/weapons.ron`). Unknown ids
/// (future weapons, custom maps) fall back to the rifle's charcoal so
/// the viewmodel never renders untextured white.
pub fn weapon_finish(weapon_id: &str) -> WeaponFinish {
    match weapon_id {
        "shotgun" => WeaponFinish {
            body: [0.36, 0.24, 0.13],   // walnut wood
            barrel: [0.30, 0.30, 0.33], // blued steel
            grip: [0.22, 0.14, 0.08],
        },
        "sniper" => WeaponFinish {
            body: [0.16, 0.24, 0.17],   // olive drab
            barrel: [0.20, 0.24, 0.20], // matte green steel
            grip: [0.09, 0.10, 0.09],
        },
        "smg" => WeaponFinish {
            body: [0.14, 0.20, 0.32], // blue steel
            barrel: [0.30, 0.34, 0.40],
            grip: [0.08, 0.09, 0.12],
        },
        "lmg" => WeaponFinish {
            body: [0.28, 0.23, 0.15], // dark bronze
            barrel: [0.36, 0.32, 0.26],
            grip: [0.14, 0.12, 0.09],
        },
        // "rifle" and the fallback: the historical charcoal gun.
        _ => WeaponFinish {
            body: [0.18, 0.18, 0.22],
            barrel: [0.30, 0.31, 0.36],
            grip: [0.10, 0.10, 0.12],
        },
    }
}

/// Tracer glow scheme for one weapon: sRGB base and HDR-ish emissive
/// triples applied to the shared additive tracer material in place when
/// the equipped weapon changes. Emissive stays above 1.0 on at least one
/// channel so tracers keep their bloom-like heat on the High preset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TracerTint {
    pub base: [f32; 3],
    pub emissive: [f32; 3],
}

/// Tracer tint table keyed by weapon id. The rifle row (also the
/// fallback for unknown ids) preserves the historical warm-amber tracer.
pub fn tracer_tint(weapon_id: &str) -> TracerTint {
    match weapon_id {
        "shotgun" => TracerTint {
            base: [1.0, 0.62, 0.30],

            emissive: [1.70, 0.80, 0.25],
        },
        "sniper" => TracerTint {
            base: [0.72, 0.92, 1.0],
            emissive: [0.80, 1.40, 1.80],
        },
        "smg" => TracerTint {
            base: [0.95, 0.95, 0.45],
            emissive: [1.50, 1.40, 0.40],
        },
        "lmg" => TracerTint {
            base: [1.0, 0.55, 0.35],
            emissive: [1.70, 0.70, 0.30],
        },
        _ => TracerTint {
            base: [1.0, 0.85, 0.40],
            emissive: [1.60, 1.05, 0.35],
        },
    }
}

/// Live tracer-tint shimmer multiplier at time `t` seconds: non-finite `t`
/// returns 1.0 (no shimmer); otherwise `1.0 + TRACER_SHIMMER_AMP * sin(t *
/// TRACER_SHIMMER_RAD_PER_S)`. Bounded `[1.0 - TRACER_SHIMMER_AMP, 1.0 +
/// TRACER_SHIMMER_AMP]` (0.88..=1.12), positive, periodic with period
/// `TAU / TRACER_SHIMMER_RAD_PER_S`, finite and deterministic. Pure. Legacy
/// raw helper kept unchanged for compatibility and tests; runtime uses
/// [`tracer_shimmer_eased`].
#[allow(dead_code)] // legacy raw tracer shimmer helper kept for compatibility and tests; runtime uses tracer_shimmer_eased
pub fn tracer_shimmer(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + TRACER_SHIMMER_AMP * (t * TRACER_SHIMMER_RAD_PER_S).sin()
}

/// Shimmered tracer glow scheme for `weapon_id` at time `t` seconds:
/// non-finite `t` returns the unchanged [`tracer_tint`]`(weapon_id)` exactly;
/// otherwise both `base` and `emissive` rgb triples are scaled componentwise
/// by [`tracer_shimmer`]`(t)` so the shared tracer material glimmers as
/// streaks fly (sRGB values may reach slightly above 1.0 at the shimmer
/// crest, like other HDR-tinted helpers in this crate). Always finite and
/// deterministic. Pure. Legacy raw helper kept unchanged for compatibility
/// and tests; runtime uses [`tracer_shimmered_tint_eased`].
#[allow(dead_code)] // legacy raw tracer tint helper kept for compatibility and tests; runtime uses tracer_shimmered_tint_eased
pub fn tracer_shimmered_tint(weapon_id: &str, t: f32) -> TracerTint {
    let tint = tracer_tint(weapon_id);
    if !t.is_finite() {
        return tint;
    }
    let m = tracer_shimmer(t);
    TracerTint {
        base: [tint.base[0] * m, tint.base[1] * m, tint.base[2] * m],
        emissive: [
            tint.emissive[0] * m,
            tint.emissive[1] * m,
            tint.emissive[2] * m,
        ],
    }
}

/// Cubic-smoothstep-eased live tracer-tint shimmer multiplier at time `t`
/// seconds: non-finite `t` returns 1.0 (no shimmer); otherwise the raw sine
/// weight `w` (`0.5 + 0.5 * sin` of `t * TRACER_SHIMMER_RAD_PER_S`) is
/// clamped to `0..=1`, shaped by the cubic smoothstep `e = w * w * (3 - 2 *
/// w)` (zero slope at the crest and trough, faster shoulders) and mapped to
/// `1.0 + TRACER_SHIMMER_AMP * (2.0 * e - 1.0)`. Matches [`tracer_shimmer`]
/// at the crest, trough and crossings (including `t = 0`), so the glint
/// lingers at its extremes and moves fastest through the middle. Bounded
/// between `1.0 - TRACER_SHIMMER_AMP` and `1.0 + TRACER_SHIMMER_AMP`
/// (0.88..=1.12), positive, periodic with period
/// `TAU / TRACER_SHIMMER_RAD_PER_S`, finite and deterministic. Pure.
pub fn tracer_shimmer_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let w = (0.5 + 0.5 * (t * TRACER_SHIMMER_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    1.0 + TRACER_SHIMMER_AMP * (2.0 * e - 1.0)
}

/// Eased shimmered tracer glow scheme for `weapon_id` at time `t` seconds:
/// non-finite `t` returns the unchanged [`tracer_tint`]`(weapon_id)` exactly;
/// otherwise both `base` and `emissive` rgb triples are scaled componentwise
/// by [`tracer_shimmer_eased`]`(t)` so the shared tracer material glimmers as
/// streaks fly with the smoothstep-eased shimmer (zero slope at the crest and
/// trough, matching [`tracer_shimmered_tint`] at the crest, trough and
/// crossings; sRGB values may reach slightly above 1.0 at the shimmer crest,
/// like other HDR-tinted helpers in this crate). Always finite and
/// deterministic. Pure. The runtime viewmodel system uses this helper; the
/// legacy [`tracer_shimmered_tint`] stays unchanged for compatibility and
/// tests.
pub fn tracer_shimmered_tint_eased(weapon_id: &str, t: f32) -> TracerTint {
    let tint = tracer_tint(weapon_id);
    if !t.is_finite() {
        return tint;
    }
    let m = tracer_shimmer_eased(t);
    TracerTint {
        base: [tint.base[0] * m, tint.base[1] * m, tint.base[2] * m],
        emissive: [
            tint.emissive[0] * m,
            tint.emissive[1] * m,
            tint.emissive[2] * m,
        ],
    }
}

/// Per-weapon thickness multiplier for the shared tracer pool, keyed by
/// weapon id: sniper 1.5 (heavy bolt streak), lmg 1.2, rifle 1.0 baseline
/// (also fallback for unknown/empty ids), shotgun 0.85, smg 0.75 so rapid
/// fire stays light. Always finite and in [0.5, 2.0].
pub fn tracer_width_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.5,
        "lmg" => 1.2,
        "shotgun" => 0.85,
        "smg" => 0.75,
        _ => 1.0,
    }
}

/// Sanitise a queued tracer lifetime multiplier: non-finite input falls back
/// to the legacy 1.0, finite input is clamped to `0.5..=1.5`. Pure.
pub fn sanitize_tracer_life_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(0.5, 1.5)
    } else {
        1.0
    }
}

/// Per-weapon tracer lifetime multiplier: sniper 1.4 (longest lingering
/// bolt streak), lmg 1.15, shotgun 0.9, smg 0.8 (snappiest), rifle 1.0
/// baseline and fallback for unknown/empty ids. Always finite and in
/// [0.5, 1.5]. Pure.
pub fn tracer_life_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.4,
        "lmg" => 1.15,
        "shotgun" => 0.9,
        "smg" => 0.8,
        _ => 1.0,
    }
}

/// Tracer lifetime in seconds for `weapon_id`: `TRACER_LIFE_S *
/// tracer_life_scale(weapon_id)` (rifle baseline = 0.12 s). Always finite
/// and positive. Pure.
#[allow(dead_code)]
pub fn tracer_life_s(weapon_id: &str) -> f32 {
    TRACER_LIFE_S * tracer_life_scale(weapon_id)
}

/// Per-tracer thickness modulation factor at normalized life `t01` in
/// `0.0..=1.0`: a brief spawn head pop plus a subtle two-cycle spark
/// shimmer. Non-finite `t01` returns `1.0`. Otherwise `t = t01.clamp(0.0,
/// 1.0)`, `head = TRACER_HEAD_POP_AMP * (1.0 - (t /
/// TRACER_HEAD_POP_FRAC).clamp(0.0, 1.0))` and `shimmer = TRACER_SPARK_AMP *
/// sin(t * TRACER_SPARK_CYCLES * TAU)`, returning `1.0 + head + shimmer`:
/// 1.35x at spawn (`t = 0.0`), the head pop fading linearly to zero by
/// `TRACER_HEAD_POP_FRAC` (18% of life), then only the +/-0.10 shimmer,
/// ending exactly at 1.0 at `t = 1.0`. Bounded between `1.0 -
/// TRACER_SPARK_AMP` and `1.0 + TRACER_HEAD_POP_AMP + TRACER_SPARK_AMP`
/// (0.90..=1.45), finite and deterministic. Pure. Legacy linear head-pop
/// curve kept unchanged for compatibility and tests; runtime tracer drawing
/// uses [`tracer_spark_scale_eased`].
#[allow(dead_code)] // legacy linear tracer head-pop curve kept for compatibility and tests; runtime uses tracer_spark_scale_eased
pub fn tracer_spark_scale(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    let head = TRACER_HEAD_POP_AMP * (1.0 - (t / TRACER_HEAD_POP_FRAC).clamp(0.0, 1.0));
    let shimmer = TRACER_SPARK_AMP * (t * TRACER_SPARK_CYCLES * std::f32::consts::TAU).sin();
    1.0 + head + shimmer
}

/// Eased runtime per-tracer thickness modulation factor at normalized life
/// `t01` in `0.0..=1.0`: the same brief spawn head pop and subtle two-cycle
/// spark shimmer as [`tracer_spark_scale`], but the head pop settles on a
/// quadratic ease instead of a linear fade. Non-finite `t01` returns `1.0`.
/// Otherwise `t = t01.clamp(0.0, 1.0)`, `rest = 1.0 - (t /
/// TRACER_HEAD_POP_FRAC).clamp(0.0, 1.0)`, `head = TRACER_HEAD_POP_AMP *
/// rest * rest` and `shimmer = TRACER_SPARK_AMP * sin(t *
/// TRACER_SPARK_CYCLES * TAU)`, returning `1.0 + head + shimmer`: identical
/// 1.35x at spawn (`t = 0.0`, shimmer 0), the head residual decaying
/// quadratically (a faster initial drop right after spawn and zero slope as
/// the window closes at `TRACER_HEAD_POP_FRAC` = 18% of life), then only the
/// +/-0.10 shimmer, ending exactly at 1.0 at `t = 1.0`. Matches the legacy
/// linear helper at `t = 0.0`, at and beyond `TRACER_HEAD_POP_FRAC`, and for
/// clamped out-of-range input, and is strictly below it inside the head
/// window. Bounded between `1.0 - TRACER_SPARK_AMP` and `1.0 +
/// TRACER_HEAD_POP_AMP + TRACER_SPARK_AMP` (0.90..=1.45), finite and
/// deterministic. Pure.
pub fn tracer_spark_scale_eased(t01: f32) -> f32 {
    if !t01.is_finite() {
        return 1.0;
    }
    let t = t01.clamp(0.0, 1.0);
    let rest = 1.0 - (t / TRACER_HEAD_POP_FRAC).clamp(0.0, 1.0);
    let head = TRACER_HEAD_POP_AMP * rest * rest;
    let shimmer = TRACER_SPARK_AMP * (t * TRACER_SPARK_CYCLES * std::f32::consts::TAU).sin();
    1.0 + head + shimmer
}

/// Muzzle PointLight colour for a weapon: the tracer tint's base colour,
/// so the flash lights nearby surfaces in the same hue as its tracer.
pub fn muzzle_light_color(weapon_id: &str) -> Color {
    let t = tracer_tint(weapon_id);
    Color::srgb(t.base[0], t.base[1], t.base[2])
}

/// Peak `PointLight` intensity of the muzzle flash at scale 1.0 (the rifle
/// baseline), preserving the historical look for the default weapon.
pub const MUZZLE_LIGHT_BASE_INTENSITY: f32 = 4000.0;

/// Per-weapon intensity multiplier for the muzzle `PointLight`, keyed by
/// weapon id: sniper 1.4 (heavy bolt flash), shotgun 1.25, lmg 1.1, rifle
/// 1.0 baseline (also fallback for unknown/empty ids), smg 0.75 so rapid
/// fire stays soft. Always finite and in [0.5, 1.5].
pub fn muzzle_light_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.4,
        "shotgun" => 1.25,
        "lmg" => 1.1,
        "smg" => 0.75,
        _ => 1.0,
    }
}

/// Muzzle `PointLight` range in metres at the rifle baseline (the historical
/// static range of 8.0 m), preserving the default weapon's look.
pub const MUZZLE_LIGHT_BASE_RANGE_M: f32 = 8.0;

/// Per-weapon muzzle PointLight range in metres: sniper 10.0, shotgun
/// 9.0, lmg 8.8, rifle 8.0 baseline (also fallback for unknown/empty ids),
/// smg 6.5. Always finite and in [5.0, 12.0].
pub fn muzzle_light_range(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 10.0,
        "shotgun" => 9.0,
        "lmg" => 8.8,
        "smg" => 6.5,
        _ => MUZZLE_LIGHT_BASE_RANGE_M,
    }
}

/// Muzzle `PointLight` intensity for a weapon at `timer` seconds remaining
/// in its per-weapon flash window [`muzzle_flash_life_s`]: 0.0 when `timer`
/// is non-finite or not positive, otherwise `MUZZLE_LIGHT_BASE_INTENSITY *
/// muzzle_light_scale` scaled linearly by `timer / muzzle_flash_life_s`
/// clamped to `[0.0, 1.0]`. Always finite and non-negative.
#[allow(dead_code)] // legacy linear muzzle-light curve kept for compatibility and tests; runtime uses muzzle_light_intensity_eased
pub fn muzzle_light_intensity(weapon_id: &str, timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    let t = (timer / muzzle_flash_life_s(weapon_id)).clamp(0.0, 1.0);
    MUZZLE_LIGHT_BASE_INTENSITY * muzzle_light_scale(weapon_id) * t
}

/// Eased quadratic muzzle `PointLight` intensity for a weapon at `timer`
/// seconds remaining in its per-weapon flash window
/// [`muzzle_flash_life_s`]. Same guards and peak as
/// [`muzzle_light_intensity`]: 0.0 when `timer` is non-finite or not
/// positive, otherwise `t = (timer / muzzle_flash_life_s).clamp(0.0, 1.0)`
/// and `MUZZLE_LIGHT_BASE_INTENSITY * muzzle_light_scale * t * t`.
///
/// The `t^2` quadratic ease gives a full peak at the shot (`timer >=`
/// window), falls off faster right after the shot than the legacy linear
/// ramp, and eases to 0 with zero slope as the timer reaches 0. It equals
/// the legacy linear curve at the endpoints (`timer <= 0` -> 0.0,
/// `timer >=` window -> peak), stays strictly between 0 and the legacy
/// linear value inside the window, and is bounded `0.0..=peak` (peak
/// `4000 * scale`: sniper 5600, shotgun 5000, lmg 4400, rifle 4000, smg
/// 3000). Non-decreasing in `timer`; at half window (`t = 0.5`) the timer
/// factor is 0.25 (sniper 1400, shotgun 1250, lmg 1100, rifle 1000, smg
/// 750), at quarter window 0.0625, and at three-quarter window 0.5625.
/// Always finite, deterministic and pure.
pub fn muzzle_light_intensity_eased(weapon_id: &str, timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    let t = (timer / muzzle_flash_life_s(weapon_id)).clamp(0.0, 1.0);
    MUZZLE_LIGHT_BASE_INTENSITY * muzzle_light_scale(weapon_id) * t * t
}

/// Trough fraction of the muzzle-light flicker multiplier: during a flash
/// the live light intensity oscillates between this fraction (0.82) and the
/// full [`muzzle_light_intensity`] peak via [`muzzle_light_flicker`].
pub const MUZZLE_LIGHT_FLICKER_MIN: f32 = 0.82;
/// Angular rate (radians per second) of the muzzle-light flicker: ~17.5 Hz
/// at 110 rad/s, about 1.4 cycles across the rifle's 0.08 s flash window.
pub const MUZZLE_LIGHT_FLICKER_RAD_PER_S: f32 = 110.0;
/// Crest target sRGB colour the live muzzle `PointLight` tint warms toward
/// at each flicker crest: a bright warm near-white (`r >= g >= b`) pulled in
/// by [`MUZZLE_LIGHT_FLICKER_WARM_PULL`] via
/// [`muzzle_light_flicker_warm_color`], so flashes pulse warm at their
/// brightest flicker and cool back to the weapon's [`muzzle_light_color`]
/// through the trough.
pub const MUZZLE_LIGHT_FLICKER_WARM_RGB: [f32; 3] = [1.0, 0.93, 0.78];
/// Fraction of each sRGB channel pulled from [`muzzle_light_color`] toward
/// [`MUZZLE_LIGHT_FLICKER_WARM_RGB`] at the flicker crest (22% at crest,
/// 0% at trough), synchronized with [`muzzle_light_flicker`].
pub const MUZZLE_LIGHT_FLICKER_WARM_PULL: f32 = 0.22;

/// Flicker multiplier for the muzzle `PointLight` at elapsed time `t`
/// seconds: `MUZZLE_LIGHT_FLICKER_MIN + (1.0 - MUZZLE_LIGHT_FLICKER_MIN) *
/// (0.5 + 0.5 * sin(t * MUZZLE_LIGHT_FLICKER_RAD_PER_S))`, or `1.0` for a
/// non-finite `t`. Bounded `[MUZZLE_LIGHT_FLICKER_MIN, 1.0]` (0.82..=1.0),
/// positive, periodic with `TAU / MUZZLE_LIGHT_FLICKER_RAD_PER_S`, finite
/// and deterministic. Multiplied into [`muzzle_light_intensity`] when
/// driving the pooled light so the flash sparkles without exceeding its
/// peak. Pure. Legacy raw helper kept unchanged for compatibility and tests;
/// runtime uses [`muzzle_light_flicker_eased`].
#[allow(dead_code)] // legacy raw muzzle flicker helper kept for compatibility and tests; runtime uses muzzle_light_flicker_eased
pub fn muzzle_light_flicker(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let s = 0.5 + 0.5 * (t * MUZZLE_LIGHT_FLICKER_RAD_PER_S).sin();
    MUZZLE_LIGHT_FLICKER_MIN + (1.0 - MUZZLE_LIGHT_FLICKER_MIN) * s
}

/// Live warm-flicker colour of a weapon's muzzle `PointLight` at elapsed
/// time `t` seconds: non-finite `t` returns the unchanged
/// [`muzzle_light_color`]`(weapon_id)` exactly (no shimmer). Otherwise
/// `f = muzzle_light_flicker(t)`, `s = ((f - MUZZLE_LIGHT_FLICKER_MIN) /
/// (1.0 - MUZZLE_LIGHT_FLICKER_MIN)).clamp(0.0, 1.0)` (0 at flicker trough,
/// 1 at flicker crest) and `k = MUZZLE_LIGHT_FLICKER_WARM_PULL * s`; each
/// sRGB channel of the base colour is lerped `base + (warm - base) * k`
/// toward [`MUZZLE_LIGHT_FLICKER_WARM_RGB`] with alpha 1.0, so the flash
/// warms at its brightest flickers and returns to the per-weapon hue at
/// troughs. Always finite, every channel bounded between the base colour and
/// the warm target, alpha 1.0, deterministic. Pure. Legacy raw helper kept
/// unchanged for compatibility and tests; runtime uses
/// [`muzzle_light_flicker_warm_color_eased`].
#[allow(dead_code)] // legacy raw muzzle warm-tint helper kept for compatibility and tests; runtime uses muzzle_light_flicker_warm_color_eased
pub fn muzzle_light_flicker_warm_color(weapon_id: &str, t: f32) -> Color {
    let base = muzzle_light_color(weapon_id);
    if !t.is_finite() {
        return base;
    }
    let b = base.to_srgba();
    let f = muzzle_light_flicker(t);
    let span = 1.0 - MUZZLE_LIGHT_FLICKER_MIN;
    let s = if span <= 0.0 {
        0.0
    } else {
        ((f - MUZZLE_LIGHT_FLICKER_MIN) / span).clamp(0.0, 1.0)
    };
    let k = MUZZLE_LIGHT_FLICKER_WARM_PULL * s;
    Color::srgba(
        b.red + (MUZZLE_LIGHT_FLICKER_WARM_RGB[0] - b.red) * k,
        b.green + (MUZZLE_LIGHT_FLICKER_WARM_RGB[1] - b.green) * k,
        b.blue + (MUZZLE_LIGHT_FLICKER_WARM_RGB[2] - b.blue) * k,
        1.0,
    )
}

/// Per-weapon tempo multiplier for the muzzle-light flicker: sniper 0.8,
/// shotgun 0.85, lmg 0.9, smg 1.3, rifle and unknown/empty ids 1.0 (matching
/// the codebase's per-weapon tempo series). Heavy guns flicker a little
/// lazier while the SMG's flash strobes faster. Always finite and positive,
/// bounded in [0.75, 1.35]. Pure.
pub fn muzzle_light_flicker_rate_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.8,
        "shotgun" => 0.85,
        "lmg" => 0.9,
        "smg" => 1.3,
        _ => 1.0,
    }
}

/// Tempo-aware flicker multiplier for the muzzle `PointLight` of
/// `weapon_id` at elapsed time `t` seconds: non-finite `t` returns 1.0;
/// otherwise the same formula as [`muzzle_light_flicker`]`(t)` evaluated at
/// `t * muzzle_light_flicker_rate_scale(weapon_id)`: the minimum
/// `MUZZLE_LIGHT_FLICKER_MIN` plus `(1.0 - MUZZLE_LIGHT_FLICKER_MIN)` times
/// `(0.5 + 0.5 * sin(t * MUZZLE_LIGHT_FLICKER_RAD_PER_S *
/// muzzle_light_flicker_rate_scale(weapon_id)))`, so heavy weapons flicker
/// lazier and the SMG quicker. Rifle and unknown/empty ids delegate to
/// [`muzzle_light_flicker`]`(t)` and reproduce it exactly. Bounded
/// `[MUZZLE_LIGHT_FLICKER_MIN, 1.0]` (0.82..=1.0), positive, periodic with
/// per-weapon period `TAU / (MUZZLE_LIGHT_FLICKER_RAD_PER_S * scale)`, finite
/// and deterministic. Pure. Legacy raw helper kept unchanged for compatibility
/// and tests; runtime uses [`muzzle_light_flicker_for_eased`].
#[allow(dead_code)] // legacy raw per-weapon muzzle flicker helper kept for compatibility and tests; runtime uses muzzle_light_flicker_for_eased
pub fn muzzle_light_flicker_for(weapon_id: &str, t: f32) -> f32 {
    let scale = muzzle_light_flicker_rate_scale(weapon_id);
    if scale == 1.0 {
        return muzzle_light_flicker(t);
    }
    if !t.is_finite() {
        return 1.0;
    }
    let rate = MUZZLE_LIGHT_FLICKER_RAD_PER_S * scale;
    let s = 0.5 + 0.5 * (t * rate).sin();
    MUZZLE_LIGHT_FLICKER_MIN + (1.0 - MUZZLE_LIGHT_FLICKER_MIN) * s
}

/// Tempo-aware warm-flicker colour of `weapon_id`'s muzzle `PointLight` at
/// elapsed time `t` seconds: identical to
/// [`muzzle_light_flicker_warm_color`] except the flicker phase comes from
/// [`muzzle_light_flicker_for`]`(weapon_id, t)` so the warm tint shimmer
/// stays in sync with that weapon's intensity flicker tempo. Base-tempo
/// (rifle and unknown/empty) ids delegate to the static helper. Non-finite
/// `t` returns the unchanged [`muzzle_light_color`]`(weapon_id)` exactly;
/// otherwise each sRGB channel of the base colour is pulled toward
/// [`MUZZLE_LIGHT_FLICKER_WARM_RGB`] by `MUZZLE_LIGHT_FLICKER_WARM_PULL * s`
/// where `s` is the flicker factor normalized from its trough to its crest,
/// alpha 1.0. Always finite, channels bounded between base and warm target,
/// deterministic. Pure. Legacy raw helper kept unchanged for compatibility and
/// tests; runtime uses [`muzzle_light_flicker_warm_color_for_eased`].
#[allow(dead_code)] // legacy raw per-weapon muzzle warm-tint helper kept for compatibility and tests; runtime uses muzzle_light_flicker_warm_color_for_eased
pub fn muzzle_light_flicker_warm_color_for(weapon_id: &str, t: f32) -> Color {
    if muzzle_light_flicker_rate_scale(weapon_id) == 1.0 {
        return muzzle_light_flicker_warm_color(weapon_id, t);
    }
    let base = muzzle_light_color(weapon_id);
    if !t.is_finite() {
        return base;
    }
    let b = base.to_srgba();
    let f = muzzle_light_flicker_for(weapon_id, t);
    let span = 1.0 - MUZZLE_LIGHT_FLICKER_MIN;
    let s = if span <= 0.0 {
        0.0
    } else {
        ((f - MUZZLE_LIGHT_FLICKER_MIN) / span).clamp(0.0, 1.0)
    };
    let k = MUZZLE_LIGHT_FLICKER_WARM_PULL * s;
    Color::srgba(
        b.red + (MUZZLE_LIGHT_FLICKER_WARM_RGB[0] - b.red) * k,
        b.green + (MUZZLE_LIGHT_FLICKER_WARM_RGB[1] - b.green) * k,
        b.blue + (MUZZLE_LIGHT_FLICKER_WARM_RGB[2] - b.blue) * k,
        1.0,
    )
}

/// Cubic-smoothstep-eased flicker multiplier for the muzzle `PointLight` at
/// elapsed time `t` seconds: non-finite `t` returns 1.0; otherwise the raw
/// sine weight `w` (`0.5 + 0.5 * sin` of `t * MUZZLE_LIGHT_FLICKER_RAD_PER_S`)
/// is clamped to `0..=1`, shaped by the cubic smoothstep `e = w * w * (3 - 2 *
/// w)` (zero slope at the crest and trough, faster shoulders) and mapped to
/// `MUZZLE_LIGHT_FLICKER_MIN` plus `(1.0 - MUZZLE_LIGHT_FLICKER_MIN) * e`.
/// Matches [`muzzle_light_flicker`] at the crest, trough and crossings
/// (including `t = 0`), so the spark lingers at its brightest and dimmest
/// points and moves fastest through the middle. Bounded
/// `[MUZZLE_LIGHT_FLICKER_MIN, 1.0]` (0.82..=1.0), positive, periodic with
/// `TAU / MUZZLE_LIGHT_FLICKER_RAD_PER_S`, finite and deterministic. Pure.
pub fn muzzle_light_flicker_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let w = (0.5 + 0.5 * (t * MUZZLE_LIGHT_FLICKER_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    MUZZLE_LIGHT_FLICKER_MIN + (1.0 - MUZZLE_LIGHT_FLICKER_MIN) * e
}

/// Eased live warm-flicker colour of a weapon's muzzle `PointLight` at
/// elapsed time `t` seconds: non-finite `t` returns the unchanged
/// [`muzzle_light_color`]`(weapon_id)` exactly (no shimmer). Otherwise the
/// eased normalized flicker weight `e = w * w * (3 - 2 * w)` comes from `w =
/// 0.5 + 0.5 * sin(t * MUZZLE_LIGHT_FLICKER_RAD_PER_S)` clamped to `0..=1`
/// (0 at trough, 1 at crest, zero slope at the extremes), `k =
/// MUZZLE_LIGHT_FLICKER_WARM_PULL * e`, and each sRGB channel of the base
/// colour is lerped `base + (warm - base) * k` toward
/// [`MUZZLE_LIGHT_FLICKER_WARM_RGB`] with alpha 1.0, so the flash warms at
/// its brightest flickers and returns to the per-weapon hue at troughs.
/// Matches [`muzzle_light_flicker_warm_color`] at the crest, trough and
/// crossings. Always finite, every channel bounded between the base colour and
/// the warm target, alpha 1.0, deterministic. Pure.
pub fn muzzle_light_flicker_warm_color_eased(weapon_id: &str, t: f32) -> Color {
    let base = muzzle_light_color(weapon_id);
    if !t.is_finite() {
        return base;
    }
    let b = base.to_srgba();
    let w = (0.5 + 0.5 * (t * MUZZLE_LIGHT_FLICKER_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    let k = MUZZLE_LIGHT_FLICKER_WARM_PULL * e;
    Color::srgba(
        b.red + (MUZZLE_LIGHT_FLICKER_WARM_RGB[0] - b.red) * k,
        b.green + (MUZZLE_LIGHT_FLICKER_WARM_RGB[1] - b.green) * k,
        b.blue + (MUZZLE_LIGHT_FLICKER_WARM_RGB[2] - b.blue) * k,
        1.0,
    )
}

/// Tempo-aware cubic-smoothstep-eased flicker multiplier for the muzzle
/// `PointLight` of `weapon_id` at elapsed time `t` seconds: non-finite `t`
/// returns 1.0; rifle and unknown/empty ids delegate to
/// [`muzzle_light_flicker_eased`]`(t)` and reproduce it exactly. Otherwise the
/// eased weight `e = w * w * (3 - 2 * w)` comes from `w = 0.5 + 0.5 *
/// sin(t * MUZZLE_LIGHT_FLICKER_RAD_PER_S *
/// muzzle_light_flicker_rate_scale(weapon_id))` clamped to `0..=1`, mapped to
/// `MUZZLE_LIGHT_FLICKER_MIN + (1.0 - MUZZLE_LIGHT_FLICKER_MIN) * e`, so
/// heavy weapons flicker lazier and the SMG quicker while matching
/// [`muzzle_light_flicker_for`] at the per-weapon crest, trough and crossings.
/// Bounded `[MUZZLE_LIGHT_FLICKER_MIN, 1.0]` (0.82..=1.0), positive, periodic
/// with per-weapon period `TAU / (MUZZLE_LIGHT_FLICKER_RAD_PER_S * scale)`,
/// finite and deterministic. Pure.
pub fn muzzle_light_flicker_for_eased(weapon_id: &str, t: f32) -> f32 {
    let scale = muzzle_light_flicker_rate_scale(weapon_id);
    if scale == 1.0 {
        return muzzle_light_flicker_eased(t);
    }
    if !t.is_finite() {
        return 1.0;
    }
    let rate = MUZZLE_LIGHT_FLICKER_RAD_PER_S * scale;
    let w = (0.5 + 0.5 * (t * rate).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    MUZZLE_LIGHT_FLICKER_MIN + (1.0 - MUZZLE_LIGHT_FLICKER_MIN) * e
}

/// Tempo-aware eased warm-flicker colour of `weapon_id`'s muzzle `PointLight`
/// at elapsed time `t` seconds: identical to
/// [`muzzle_light_flicker_warm_color_eased`] except the flicker phase comes
/// from that weapon's tempo (`MUZZLE_LIGHT_FLICKER_RAD_PER_S *
/// muzzle_light_flicker_rate_scale(weapon_id)`), so the warm tint shimmer
/// stays in sync with the eased intensity flicker. Base-tempo (rifle and
/// unknown/empty) ids delegate to the static eased helper and reproduce it
/// exactly. Non-finite `t` returns the unchanged
/// [`muzzle_light_color`]`(weapon_id)` exactly; otherwise the eased weight
/// `e` (from `w * w * (3 - 2 * w)`, 0 at trough, 1 at crest) drives `k =
/// MUZZLE_LIGHT_FLICKER_WARM_PULL * e`, and each sRGB channel of the base
/// colour is lerped `base + (warm - base) * k` toward
/// [`MUZZLE_LIGHT_FLICKER_WARM_RGB`], alpha 1.0. Matches
/// [`muzzle_light_flicker_warm_color_for`] at the per-weapon crest, trough and
/// crossings. Always finite, channels bounded between base and warm target,
/// deterministic. Pure.
pub fn muzzle_light_flicker_warm_color_for_eased(weapon_id: &str, t: f32) -> Color {
    let scale = muzzle_light_flicker_rate_scale(weapon_id);
    if scale == 1.0 {
        return muzzle_light_flicker_warm_color_eased(weapon_id, t);
    }
    let base = muzzle_light_color(weapon_id);
    if !t.is_finite() {
        return base;
    }
    let b = base.to_srgba();
    let rate = MUZZLE_LIGHT_FLICKER_RAD_PER_S * scale;
    let w = (0.5 + 0.5 * (t * rate).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    let k = MUZZLE_LIGHT_FLICKER_WARM_PULL * e;
    Color::srgba(
        b.red + (MUZZLE_LIGHT_FLICKER_WARM_RGB[0] - b.red) * k,
        b.green + (MUZZLE_LIGHT_FLICKER_WARM_RGB[1] - b.green) * k,
        b.blue + (MUZZLE_LIGHT_FLICKER_WARM_RGB[2] - b.blue) * k,
        1.0,
    )
}

/// Base muzzle-flash window in seconds at the rifle baseline (the historical
/// fixed 0.08 s flash timer).
pub const MUZZLE_FLASH_LIFE_S: f32 = 0.08;

/// Per-weapon muzzle-flash window scale: sniper 1.25, lmg 1.15, shotgun 1.1,
/// smg 0.85, rifle and unknown/empty ids 1.0. Heavy guns flash a little
/// longer while the SMG's flash is snappier. Always finite and positive,
/// bounded in [0.8, 1.3].
pub fn muzzle_flash_life_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Total muzzle-flash window in seconds for `weapon_id`:
/// [`MUZZLE_FLASH_LIFE_S`] * [`muzzle_flash_life_scale`]`(weapon_id)`
/// (sniper 0.10 s, smg 0.068 s, rifle 0.08 s). Always finite and positive.
pub fn muzzle_flash_life_s(weapon_id: &str) -> f32 {
    MUZZLE_FLASH_LIFE_S * muzzle_flash_life_scale(weapon_id)
}

/// Apply a color triple to a shared viewmodel material in place.
/// Returns true when the handle resolved (the material asset existed).
fn tint_material(
    materials: &mut Assets<StandardMaterial>,
    handle: &Handle<StandardMaterial>,
    rgb: [f32; 3],
) -> bool {
    let Some(mut mat) = materials.get_mut(handle) else {
        return false;
    };
    mat.base_color = Color::srgb(rgb[0], rgb[1], rgb[2]);
    true
}

/// Recolor the shared additive tracer material in place to a weapon's
/// tint (base color + emissive). Returns true when the handle resolved.
fn tint_tracer(
    materials: &mut Assets<StandardMaterial>,
    handle: &Handle<StandardMaterial>,
    tint: &TracerTint,
) -> bool {
    let Some(mut mat) = materials.get_mut(handle) else {
        return false;
    };
    mat.base_color = Color::srgb(tint.base[0], tint.base[1], tint.base[2]);
    mat.emissive = Color::srgb(tint.emissive[0], tint.emissive[1], tint.emissive[2]).into();
    true
}

/// Recolor the shared viewmodel materials to the equipped weapon's
/// finish and the shared tracer material to its tracer tint. Called
/// only when the equipped id changes (one string compare per frame; no
/// allocation on the steady path).
fn apply_weapon_finish(
    viewmodel: &mut Viewmodel,
    materials: &mut Assets<StandardMaterial>,
    weapon_id: &str,
) {
    let finish = weapon_finish(weapon_id);
    if let Some(h) = viewmodel.body_mat.clone() {
        tint_material(materials, &h, finish.body);
    }
    if let Some(h) = viewmodel.barrel_mat.clone() {
        tint_material(materials, &h, finish.barrel);
    }
    if let Some(h) = viewmodel.grip_mat.clone() {
        tint_material(materials, &h, finish.grip);
    }
    if let Some(h) = viewmodel.tracer_mat.clone() {
        tint_tracer(materials, &h, &tracer_tint(weapon_id));
    }
    viewmodel.applied_finish = Some(weapon_id.to_string());
}

// ---------------------------------------------------------------------------
// Install
// ---------------------------------------------------------------------------

/// Queue the looping menu-music + outdoor-ambience cues once at startup.
/// The spatial manager retains looping voices across frames (see
/// `SfxEvent::is_looping`), so this must fire exactly once — hence
/// Startup, not Update. v1 simplification: loops keep playing through
/// the match (no menu<->match stop/start seam in the voice manager yet).
fn start_ambience_loops(mut q: ResMut<AudioEventQueue>) {
    q.push_event(SfxEvent::MenuMusicLoop);
    q.push_event(SfxEvent::AmbienceLoop {
        area: AmbienceArea::Outdoor,
    });
}

/// Pure startup-validation composition shared with
/// [`log_startup_map_validation`]: `tools::mapcheck::validate_map_with_loot`
/// under the default config (spawn/structure issues first, loot
/// issues appended after, matching PR #133 ordering). `spawns` is
/// the caller-snapped set from [`validation_spawns_on_grid`];
/// `loot` is the **as-authored** embedded set from
/// `build_active_map_with_spawns_and_loot`, verbatim — the same raw
/// set the server validates in `ServerSim::build` (see server
/// `validate_startup_map_with_loot` for the raw-vs-snapped decision
/// and `docs/MAP.md`). Empty loot (generated modes, files embedding
/// none) is exactly spawns-only validation.
fn validate_startup_map_with_loot(
    grid: &VoxelGrid,
    spawns: &[Vec3],
    loot: &[Vec3],
) -> Vec<tools::mapcheck::MapIssue> {
    tools::mapcheck::validate_map_with_loot(
        grid,
        spawns,
        loot,
        &tools::mapcheck::MapValidationConfig::default(),
    )
}

/// Startup map validation, mirroring the server's
/// `log_startup_map_validation` (server `sim.rs`, PR #38): validate the
/// active grid with the full server-parity spawn set (see
/// [`validation_spawns_on_grid`]: `cfg.max_players` derived spawns in
/// generated modes, the snapped BRMP embedded set in file mode) plus
/// the as-authored BRMP embedded loot set (empty in generated modes)
/// under the default `tools::mapcheck` config and log via the shared
/// `summarize_map_issues` summarizer plus per-issue lines in the server
/// format. Warn-only by default — never aborts startup: dev maps
/// intentionally fail `BorderOpen` (jumpable lip, zone containment), so
/// that error on the default map is expected noise — see `docs/MAP.md`.
/// Opt-in strict mode for shipped maps: `BR_MAP_STRICT` (truthy
/// `1`/`true`/`yes`/`on` case-insensitively; see
/// `tools::mapcheck::strict_enabled_for`) is read here — inside this
/// log helper, the single seam, mirroring the server. In strict mode
/// every issue is still logged, then an error-severity verdict panics
/// `'[client] strict map validation failed: {summary}'` so a shipped
/// client refuses to load an invalid map instead of meshing it. Strict
/// now covers the full spawn set: a bad remote join spawn fails strict
/// client boot too, not just spawn #0 — and likewise a bad embedded
/// loot point (loot errors included in the verdict, unchanged
/// warn-only behaviour otherwise). Non-strict logging is unchanged.
fn log_startup_map_validation(grid: &VoxelGrid, spawns: &[Vec3], loot: &[Vec3]) {
    let issues = validate_startup_map_with_loot(grid, spawns, loot);
    let summary = tools::mapcheck::summarize_map_issues(&issues);
    let strict = tools::mapcheck::strict_validation_enabled();
    let fail = tools::mapcheck::strict_should_fail(&issues, strict);
    if issues.is_empty() {
        eprintln!("[client] map validation: {summary}");
    } else {
        if fail {
            eprintln!(
                "[client] map validation: {summary} (BR_MAP_STRICT=1 strict mode; \
                 see docs/MAP.md)"
            );
        } else {
            eprintln!(
                "[client] map validation: {summary} (warn-only, continuing; \
                 BorderOpen on dev maps is expected noise — see docs/MAP.md)"
            );
        }
        for issue in &issues {
            eprintln!(
                "[client] mapcheck {:?} voxel {:?}: {}",
                issue.kind, issue.voxel, issue.message
            );
        }
    }
    if fail {
        panic!("[client] strict map validation failed: {summary}");
    }
}

pub fn install(app: &mut App) {
    let cfg = Config::default();
    let server_addr = std::env::var("BR_SERVER").unwrap_or_else(|_| "127.0.0.1:7777".into());
    let socket = match UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => {
            s.set_nonblocking(true).ok();
            match s.connect(&server_addr) {
                Ok(()) => Some(s),
                Err(e) => {
                    eprintln!("client net connect {server_addr}: {e}");
                    None
                }
            }
        }
        Err(e) => {
            eprintln!("client net bind: {e}");
            None
        }
    };
    let catalog = weapon_catalog();
    let weapon = catalog.first().cloned().unwrap_or_else(WeaponDef::default);
    let ammo = weapon.mag_size;
    let starter_id = weapon.id.clone();
    let mut ammo_by_weapon: HashMap<String, u32> = HashMap::new();
    ammo_by_weapon.insert(starter_id.clone(), ammo);
    // One shared construction for grid + BRMP embedded spawns + loot
    // (both embedded sets are empty in generated modes): install
    // never builds the active map twice, on any mode. This is the
    // `and_loot` variant of the former `build_active_map_with_spawns`
    // call (which delegated here and discarded the loot), so the
    // local-spawn derivation below is unchanged single-construction.
    let (grid_map, embedded_spawns, embedded_loot) =
        shared::voxel::build_active_map_with_spawns_and_loot();
    let grid = Arc::new(grid_map);
    // Initial spawn from the shared source of truth (see
    // `local_spawn_on_grid`): fixed -> LOCAL_SPAWN (32, 1, 32)
    // unchanged; procedural -> mapgen spawn #0 (33.875, 3.25, 26.875);
    // large400 -> snapped grid centre, as before; BRMP-file ->
    // embedded spawn #0 when the file embeds any, else snapped grid
    // centre, as before. Same derivation as the server's, so a lone
    // client's first Ack reconciles with ~zero error.
    let spawn_pos = local_spawn_on_grid(&grid, &embedded_spawns);
    // Once-per-startup map validation over the SAME full spawn set the
    // server validates (see `validation_spawns_on_grid`), derived from
    // the grid + embedded spawns above, plus the SAME as-authored
    // embedded loot set the server validates (from the single
    // construction above; empty in generated modes) — no second
    // active-map build. Count source: this install's `cfg`
    // (`Config::default()` at the top of `install`; `cfg.max_players`
    // = 20 today, matching `data/config.ron`, which the server loads
    // live). In BRMP mode with embedded spawns the validated spawn
    // set is that embedded set (snapped) and the count does not
    // apply, exactly as server-side. Warn-only by default; under
    // opt-in BR_MAP_STRICT the helper panics on errors (loot errors
    // included) so a shipped client refuses an invalid map at load —
    // now over every join spawn, not just the local one.
    let validation_kind = if shared::voxel::brmp_map_path().is_some() {
        None
    } else {
        Some(shared::voxel::active_map_kind())
    };
    let validation_spawns =
        validation_spawns_on_grid(&grid, validation_kind, &embedded_spawns, cfg.max_players);
    log_startup_map_validation(&grid, &validation_spawns, &embedded_loot);
    let state = PlayerState::spawn(spawn_pos, 0.0, &cfg);

    app.insert_resource(Time::<Fixed>::from_seconds(cfg.tick_dt() as f64))
        .insert_resource(LocalWorld {
            grid: grid.clone(),
            cfg: cfg.clone(),
        })
        .insert_resource(KeyBindings::default())
        .insert_resource(LocalPlayer {
            state,
            pending: PendingBuffer::default(),
            seq: 0,
            acked_seq: 0,
            visual_offset: Vec3::ZERO,
            last_recon_error_m: 0.0,
            corrections_window: 0,
            corrections_per_sec: 0.0,
            ammo,
            reloading: 0.0,
            was_reloading: false,
            fire_cooldown: 0.0,
            recoil: 0.0,
            cam_punch: 0.0,
            hit_flinch: 0.0,
            land_dip: 0.0,
            slide_tilt: 0.0,
            slide_dust_timer: 0.0,
            dry_fire_kick: 0.0,
            strafe_lean: 0.0,
            muzzle_timer: 0.0,
            hitmarker_timer: 0.0,
            tentative_hitmarker: false,
            low_health_warn_timer: 0.0,
            grapple_rejected_timer: 0.0,
            death_cause: None,
            lobby_ready: Vec::new(),
            lobby_total: 0,
            lobby_state: 2,
            match_seed: 0,
            need_snap: false,
            last_ack_pos: spawn_pos,
            pending_tracers: Vec::new(),
            bob_phase: 0.0,
            step_sched: FootstepScheduler::new(),
            prev_grounded: false,
            prev_vy: 0.0,
            prev_move_state: shared::movement::MoveState::Walk,
            prev_grapple_phase: GrapplePhase::Ready,
            grapple_aim: None,
            was_grapple_held: false,
            owned_weapons: vec![weapon.clone()],
            previous_weapon_id: String::new(),
            ammo_by_weapon,
            loot_items: Vec::new(),
            interact_prompt: String::new(),
            pickup_notice: 0,
            pickup_notice_name: String::new(),
            weapon,
            kills: 0,
            last_hit_killed: false,
            last_hit_damage: 0.0,
            zone_radius: cfg.zone_start_radius,
            token_balance: None,
            placement_est: None,
            match_winner: None,
            weapon_catalog: catalog,
        })
        .insert_resource(CameraState::default())
        .insert_resource(NetClient {
            socket,
            started: Instant::now(),
            hello_sent: false,
            player_id: None,
            ping_ms: 0.0,
            sent_inputs: 0,
            acked_seq_high: 0,
            bytes_in_window: 0,
            bytes_out_window: 0,
            bandwidth_kb_s: 0.0,
            loss_est_pct: 0.0,
            ping_timer: 0.0,
            window_timer: 0.0,
            rtt_samples_ms: Vec::new(),
            clock_offsets_s: Vec::new(),
            last_server_time: 0.0,
            last_server_recv_client_t: 0.0,
            server_addr,
        })
        .insert_resource(RemotePlayers::default())
        .insert_resource(RemoteAssets::default())
        .insert_resource(TracerPool::default())
        .insert_resource(Viewmodel::default())
        .init_resource::<WeaponScroll>()
        .add_systems(Startup, (setup_visuals, start_ambience_loops))
        .add_systems(FixedUpdate, fixed_tick)
        .add_systems(
            Update,
            (
                adopt_world_camera,
                net_recv,
                menu_ready_tick,
                net_stats_tick,
                camera_input,
                update_camera,
                update_remotes,
                update_viewmodel,
                update_tracers,
                draw_grapple,
            )
                .chain(),
        );
}

// ---------------------------------------------------------------------------
// Startup visuals: shared assets, tracer pool, viewmodel, muzzle light
// ---------------------------------------------------------------------------

fn setup_visuals(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: ResMut<RemoteAssets>,
    mut pool: ResMut<TracerPool>,
    mut viewmodel: ResMut<Viewmodel>,
) {
    // Shared palette (indices reused by every remote player).
    let colors = [
        (0.85, 0.65, 0.45), // skin
        (0.85, 0.30, 0.25), // red shirt
        (0.25, 0.35, 0.85), // blue pants
        (0.30, 0.80, 0.35), // green shirt
        (0.90, 0.80, 0.25), // yellow
        (0.60, 0.35, 0.90), // purple
        (0.30, 0.30, 0.35), // dark grey
        (0.95, 0.95, 0.95), // white
    ];
    assets.palette = colors
        .iter()
        .map(|&(r, g, b)| {
            materials.add(StandardMaterial {
                base_color: Color::srgb(r, g, b),
                ..default()
            })
        })
        .collect();
    // Viewmodel part materials: one shared handle per part class (body,
    // barrel, grip), seeded with the rifle's finish and recolored in
    // place by `apply_weapon_finish` when the equipped weapon changes.
    // Unlit: the viewmodel pass is on layer 1, where the scene's layer-0
    // lights do not reach; flat shading avoids a black gun.
    let rifle_finish = weapon_finish("rifle");
    let vm_body_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(
            rifle_finish.body[0],
            rifle_finish.body[1],
            rifle_finish.body[2],
        ),
        unlit: true,
        ..default()
    });
    let vm_barrel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(
            rifle_finish.barrel[0],
            rifle_finish.barrel[1],
            rifle_finish.barrel[2],
        ),
        unlit: true,
        ..default()
    });
    let vm_grip_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(
            rifle_finish.grip[0],
            rifle_finish.grip[1],
            rifle_finish.grip[2],
        ),
        unlit: true,
        ..default()
    });
    // Additive + unlit: tracer adds bloom-like heat over the world instead
    // of occluding it (fade is the thickness shrink in update_tracers —
    // the material is shared across the pool, so no per-tracer alpha).
    // Seeded with the rifle's tint; `apply_weapon_finish` recolors it in
    // place on weapon switches so each gun has its own tracer colour.
    let rifle_tracer = tracer_tint("rifle");
    let tracer_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(
            rifle_tracer.base[0],
            rifle_tracer.base[1],
            rifle_tracer.base[2],
        ),
        emissive: Color::srgb(
            rifle_tracer.emissive[0],
            rifle_tracer.emissive[1],
            rifle_tracer.emissive[2],
        )
        .into(),
        alpha_mode: bevy::material::AlphaMode::Add,
        unlit: true,
        ..default()
    });
    // Downloaded CC0 Blocky Characters (assets/models/blocky-characters):
    // one GLB skin per remote player slot (a-d rotate by player id).
    for c in ['a', 'b', 'c', 'd'] {
        assets.characters.push(WorldAssetRoot(
            server.load(
                bevy::gltf::GltfAssetLabel::Scene(0)
                    .from_asset(format!("models/blocky-characters/character-{c}.glb")),
            ),
        ));
    }
    // Debug aid: BR_TEST_REMOTE=1 spawns one GLB character in front of the
    // spawn camera (screenshot verification of scale/orientation).
    if std::env::var("BR_TEST_REMOTE").is_ok()
        && let Some(scene_root) = assets.characters.first().cloned()
    {
        commands.spawn((
            scene_root,
            Transform::from_xyz(32.0, 1.0, 28.0).with_scale(Vec3::splat(0.9)),
            Name::new("TEST_REMOTE_glb"),
        ));
    }
    assets.viewmodel_mat = Some(vm_body_mat.clone());
    assets.tracer_mat = Some(tracer_mat.clone());
    assets.leg = Some(meshes.add(Cuboid::new(0.22, 0.75, 0.22)));
    assets.torso = Some(meshes.add(Cuboid::new(0.62, 0.70, 0.34)));
    assets.arm = Some(meshes.add(Cuboid::new(0.18, 0.65, 0.18)));
    assets.head = Some(meshes.add(Cuboid::new(0.42, 0.42, 0.42)));
    assets.body = Some(meshes.add(Cuboid::new(0.09, 0.15, 0.52)));
    assets.barrel = Some(meshes.add(Cuboid::new(0.05, 0.05, 0.34)));
    assets.grip = Some(meshes.add(Cuboid::new(0.07, 0.16, 0.09)));
    assets.unit = Some(meshes.add(Cuboid::new(1.0, 1.0, 1.0)));

    // Tracer pool (thin unit boxes stretched per-shot; thickness shrink is
    // the fade proxy because the material is shared, not per-tracer).
    for i in 0..TRACER_POOL {
        let e = commands
            .spawn((
                Mesh3d(assets.unit.clone().unwrap()),
                MeshMaterial3d(tracer_mat.clone()),
                Transform::from_xyz(0.0, -100.0, 0.0),
                Visibility::Hidden,
                Name::new(format!("Tracer{i}")),
            ))
            .id();
        pool.items.push(Tracer {
            entity: e,
            from: Vec3::ZERO,
            to: Vec3::ZERO,
            age: 0.0,
            active: false,
            width_scale: 1.0,
            life_scale: 1.0,
        });
    }

    // Viewmodel parts (positioned from the camera each frame; rendered
    // only by the dedicated viewmodel camera on VIEWMODEL_LAYER at
    // VIEWMODEL_FOV_RAD — see the constants at the top of this module).
    let mut parts = Vec::new();
    for (name, mesh, mat) in [
        (
            "ViewmodelBody",
            assets.body.clone().unwrap(),
            vm_body_mat.clone(),
        ),
        (
            "ViewmodelBarrel",
            assets.barrel.clone().unwrap(),
            vm_barrel_mat.clone(),
        ),
        (
            "ViewmodelGrip",
            assets.grip.clone().unwrap(),
            vm_grip_mat.clone(),
        ),
    ] {
        parts.push(
            commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(mat),
                    Transform::from_xyz(0.0, -100.0, 0.0),
                    RenderLayers::layer(VIEWMODEL_LAYER),
                    NotShadowCaster,
                    Name::new(name),
                ))
                .id(),
        );
    }
    viewmodel.parts = parts;
    viewmodel.body_mat = Some(vm_body_mat);
    viewmodel.barrel_mat = Some(vm_barrel_mat);
    viewmodel.grip_mat = Some(vm_grip_mat);
    viewmodel.applied_finish = Some("rifle".to_string());
    viewmodel.tracer_mat = Some(tracer_mat.clone());
    // Dedicated viewmodel camera: order 1 (drawn on top of the world),
    // layer 1 only, no colour clear so the world shows through where no
    // gun pixel lands. Its transform is synced to the world camera in
    // update_camera. NOTE: render.rs apply_quality_to_cameras iterates
    // every Camera3d, so this camera also gets preset far/fog/AA state;
    // excluding ViewmodelCamera there is a render.rs follow-up.
    viewmodel.camera = Some(
        commands
            .spawn((
                Camera3d::default(),
                Camera {
                    order: 1,
                    clear_color: ClearColorConfig::None,
                    ..default()
                },
                Projection::from(PerspectiveProjection {
                    fov: VIEWMODEL_FOV_RAD,
                    near: 0.01,
                    far: 10.0,
                    ..default()
                }),
                RenderLayers::layer(VIEWMODEL_LAYER),
                ViewmodelCamera,
                Transform::default(),
                Name::new("ViewmodelCamera"),
            ))
            .id(),
    );
    viewmodel.muzzle_light = Some(
        commands
            .spawn((
                PointLight {
                    // Seeded with the rifle's tracer base and range; recoloured
                    // and re-ranged in place on weapon switches with the finish
                    // and tracer.
                    color: muzzle_light_color("rifle"),
                    intensity: 0.0,
                    range: MUZZLE_LIGHT_BASE_RANGE_M,
                    ..default()
                },
                Transform::from_xyz(0.0, -100.0, 0.0),
                RenderLayers::from_layers(&[0, VIEWMODEL_LAYER]),
                Name::new("MuzzleFlash"),
            ))
            .id(),
    );
}

// ---------------------------------------------------------------------------
// FixedUpdate: sample input, predict, fire, send batches
// ---------------------------------------------------------------------------

fn aim_dir(yaw: f32, pitch: f32) -> Vec3 {
    let (sy, cy) = yaw.sin_cos();
    let cp = pitch.cos();
    Vec3::new(-sy * cp, pitch.sin(), -cy * cp)
}

fn wrap_yaw(yaw: f32) -> f32 {
    let t = yaw.rem_euclid(std::f32::consts::TAU);
    if t > std::f32::consts::PI {
        t - std::f32::consts::TAU
    } else {
        t
    }
}

fn dequant_yaw(q: u16) -> f32 {
    wrap_yaw(q as f32 / 65536.0 * std::f32::consts::TAU)
}

fn deadzone(v: f32) -> f32 {
    if v.abs() < 0.15 {
        0.0
    } else {
        v.signum() * ((v.abs() - 0.15) / 0.85).clamp(0.0, 1.0)
    }
}

/// Right-stick look speed in radians per second at full stick deflection
/// (after [`deadzone`] rescaling); the same `2.4` rad/s the camera input
/// always used.
pub const GAMEPAD_LOOK_RAD_PER_S: f32 = 2.4;

/// Whether gamepad right-stick look may rotate the first-person camera:
/// only while the pointer is locked in gameplay (`cursor_locked`) and no
/// menu screen is up (`menu_hidden`), matching the mouse-look and
/// mouse-wheel gates in `camera_input`.
pub fn gamepad_look_allowed(cursor_locked: bool, menu_hidden: bool) -> bool {
    cursor_locked && menu_hidden
}

/// Whether this frame should engage pointer lock (grab the cursor and hide it)
/// so first-person camera input becomes active. Pointer lock only engages while
/// the menu is hidden (`menu_hidden`) and the cursor is currently unlocked
/// (`!cursor_locked`); with either condition unmet the result is always
/// `false`. Given that gate, capture is requested by any one of:
/// `mouse_left_click` (the existing in-game left-click behavior),
/// `entered_gameplay_with_pad` (the one-frame edge where the menu transitions
/// from a screen to hidden while a gamepad is connected, so controller-only
/// Play activation locks the pointer without a mouse click), or `pad_confirm`
/// (a gamepad South/A press edge in gameplay, letting a controller recapture
/// after Escape freed the cursor). A stick/button hold alone never requests
/// capture, so Escape stays effective until an explicit confirm or click.
/// Pure and deterministic.
pub fn pointer_capture_requested(
    menu_hidden: bool,
    cursor_locked: bool,
    mouse_left_click: bool,
    entered_gameplay_with_pad: bool,
    pad_confirm: bool,
) -> bool {
    menu_hidden && !cursor_locked && (mouse_left_click || entered_gameplay_with_pad || pad_confirm)
}

/// Signed `(dyaw, dpitch)` in radians for one frame of already-deadzoned
/// gamepad right-stick input `(rx, ry)` over `dt` seconds. Bevy convention:
/// `rx` right positive (look right decreases yaw) and `ry` up positive
/// (look up increases pitch). Returns `(0.0, 0.0)` exactly when `allowed`
/// is false or when `rx`, `ry` or `dt` is non-finite, or `dt` is not
/// positive.
pub fn gamepad_look_delta(rx: f32, ry: f32, dt: f32, allowed: bool) -> (f32, f32) {
    if !allowed || !rx.is_finite() || !ry.is_finite() || !dt.is_finite() || dt <= 0.0 {
        return (0.0, 0.0);
    }
    (
        -rx * GAMEPAD_LOOK_RAD_PER_S * dt,
        ry * GAMEPAD_LOOK_RAD_PER_S * dt,
    )
}

/// Manual reload input edge from keyboard R (`key_reload`) and gamepad West
/// (`pad_reload`, X on Xbox). Any open menu screen (`menu_open`) suppresses
/// both so a controller press cannot start a reload while a menu has focus.
pub fn reload_input_pressed(key_reload: bool, pad_reload: bool, menu_open: bool) -> bool {
    !menu_open && (key_reload || pad_reload)
}

/// Loot pickup input edge from keyboard E (`key_interact`) and gamepad North
/// (`pad_interact`, Y on Xbox). The caller keeps its existing `can_interact`
/// gate (menu hidden and player alive) around this helper.
pub fn interact_input_pressed(key_interact: bool, pad_interact: bool) -> bool {
    key_interact || pad_interact
}

/// Signed weapon cycle step from the gamepad D-pad edges: `+1` for next
/// (D-pad Right), `-1` for previous (D-pad Left), and `0` when neither or
/// both are pressed (opposite edges cancel).
pub fn gamepad_weapon_cycle_steps(prev_pressed: bool, next_pressed: bool) -> i32 {
    next_pressed as i32 - prev_pressed as i32
}

/// Ground surface under a position, by RENDERED material id (render.rs
/// PALETTE_NAMES): 1 grass, 2 dirt, 6 sand, 7/8/9 wood, 10 leaf, 18 metal,
/// everything else stone-like. Keying off the visible material (not the
/// legacy builder's structural roles) keeps footsteps correct on both the
/// fixed test map and the remapped procedural map, where ids 7/8/10/18
/// carry plank/wood-dark/leaf/metal.
fn surface_at(grid: &VoxelGrid, pos: Vec3) -> Surface {
    let v = VoxelGrid::world_to_voxel(Vec3::new(pos.x, pos.y - 0.3, pos.z));
    match grid.palette_at(v) {
        1 | 10 => Surface::Grass,
        2 | 6 | 28 => Surface::Dirt, // 28 = water (wading through bed)
        7..=9 => Surface::Wood,
        18 => Surface::Metal,
        _ => Surface::Stone,
    }
}

/// Edge detector for the empty-magazine auto reload: true only when the
/// player is alive, the magazine is empty and no reload is running.
/// A positive `reloading` timer (or NaN, since `NaN <= 0.0` is false)
/// means a reload is considered in progress or unknown, so this returns
/// false and the caller's transition to a positive timer makes it fire
/// at most once per empty magazine.
pub fn should_auto_reload(ammo: u32, reloading: f32, alive: bool) -> bool {
    alive && ammo == 0 && reloading <= 0.0
}

/// Guard for the manual reload prediction (keyboard R or gamepad West, X on
/// Xbox): true only when the player is alive, the magazine is not full
/// (`ammo < mag_size`) and no reload is running (`reloading <= 0.0`).
/// Mirrors the manual reload gates in `fixed_tick` plus the alive
/// requirement from [`should_auto_reload`], so a dead player's R or gamepad
/// West press cannot start `local.reloading`, send a Reload request or emit
/// reload audio. A positive or NaN `reloading` fails (`NaN <= 0.0` is
/// false); zero or negative passes; ammo at or above `mag_size` fails.
pub fn manual_reload_allowed(alive: bool, ammo: u32, mag_size: u32, reloading: f32) -> bool {
    alive && ammo < mag_size && reloading <= 0.0
}

/// Local reload timer after the alive-state gate, applied each fixed tick
/// before the countdown decrement in `fixed_tick`. A dead player's in-flight
/// reload prediction is cancelled to exactly `0.0` so the timer cannot keep
/// counting down or refill `local.ammo` while dead. The death cancel clears
/// silently: [`reload_audio_transition`] returns `None` while dead, so no
/// `ReloadEnd` cue is emitted (while alive, [`reload_transition`] edges still
/// emit `ReloadStart` / `ReloadEnd`, including weapon-switch cancels).
/// `local.was_reloading` is still refreshed every tick so no stale edge fires
/// on respawn. While alive, a finite timer is clamped to
/// `reloading.max(0.0)` and a non-finite timer (`NaN`, infinity) clears to
/// `0.0` rather than sticking. Pure and deterministic.
pub fn reloading_after_death(reloading: f32, alive: bool) -> f32 {
    if !alive || !reloading.is_finite() {
        0.0
    } else {
        reloading.max(0.0)
    }
}

/// Edge detector for the dry-fire click cue: true only when a fresh trigger
/// press (`fire_edge`, click-edge only so holding an automatic trigger emits
/// nothing) cannot produce a shot because the magazine is empty (`ammo == 0`)
/// or a reload is running (`reloading > 0.0`). Requires the camera to be
/// locked (cursor captured, no menu open), the player alive and no fire
/// cooldown pending. Mutually exclusive with the actual fire path, which
/// requires `reloading <= 0.0` and `ammo > 0`: the two can never both hold on
/// the same tick. A NaN `reloading` counts as "not reloading" (`NaN > 0.0` is
/// false), so an empty magazine with a NaN timer still clicks and any ammo
/// with a NaN timer stays silent.
pub fn dry_fire_edge(
    fire_edge: bool,
    locked: bool,
    alive: bool,
    cooldown: f32,
    reloading: f32,
    ammo: u32,
) -> bool {
    fire_edge && locked && alive && cooldown <= 0.0 && (reloading > 0.0 || ammo == 0)
}

/// Edge detector for the local reload timer: compares the previous tick's
/// reload flag with the current `reloading` timer. `Some(true)` means a reload
/// just started (`reloading > 0.0`), `Some(false)` means it just ended, and
/// `None` means no transition. A NaN timer counts as not reloading
/// (`NaN > 0.0` is false).
pub fn reload_transition(was_reloading: bool, reloading: f32) -> Option<bool> {
    let now = reloading > 0.0;
    (now != was_reloading).then_some(now)
}

/// Aliveness-gated reload audio edge detector used by `fixed_tick` to emit
/// `SfxEvent::ReloadStart` / `SfxEvent::ReloadEnd` once per edge of the local
/// reload timer. While dead (`alive == false`) this always returns `None`, so
/// a death cancel through [`reloading_after_death`] clears the timer silently
/// (no `ReloadEnd` metal click while dead) and any stale alive-to-dead edge is
/// suppressed too. While alive it returns [`reload_transition`] exactly, so
/// reload starts, natural completion, weapon-switch cancels and server
/// AmmoUpdate / WeaponState resyncs emit as before. `fixed_tick` still
/// updates `local.was_reloading = local.reloading > 0.0` unconditionally, so a
/// death-cleared timer resets the tracked flag and no phantom `ReloadEnd`
/// fires on respawn. Pure and deterministic.
pub fn reload_audio_transition(was_reloading: bool, reloading: f32, alive: bool) -> Option<bool> {
    if !alive {
        None
    } else {
        reload_transition(was_reloading, reloading)
    }
}

/// Whether the local player wants to fire this tick. A fresh trigger press
/// (`fire_edge`: mouse left click or gamepad right-trigger just-pressed)
/// always wants to fire, subject to the caller's cooldown, ammo, reload,
/// alive and pointer-lock gates. Automatic weapons (`automatic == true`) also
/// want to fire while held: either the mouse left button (`mouse_held`) or
/// the gamepad right trigger (`pad_held`, sampled digital-or-analog like
/// sprint) sustains automatic fire for controller players, matching mouse
/// behavior. Semi-auto weapons ignore both held signals and fire only on the
/// edge. Dry-fire uses only `fire_edge` (via [`dry_fire_edge`]), never the
/// held signals, so holding an automatic trigger on an empty or reloading
/// weapon stays silent. Pure and deterministic.
pub fn fire_wanted(fire_edge: bool, automatic: bool, mouse_held: bool, pad_held: bool) -> bool {
    fire_edge || (automatic && (mouse_held || pad_held))
}

/// True when the authoritative `MatchEnd` winner is the local player:
/// picks the victory stinger (true) vs the defeat stinger (false) in
/// `net_recv`. An unknown local id (`None`, e.g. before Welcome) never
/// counts as a victory.
pub fn match_end_is_victory(local_player_id: Option<u16>, winner_id: u16) -> bool {
    local_player_id == Some(winner_id)
}

/// True on the lobby-to-countdown edge that should play the countdown tick
/// cue once: `new_state == 1` while `prev_state != 1` (lobby states:
/// 0 lobby / 1 countdown / 2 live / 3 ended). Re-announcing countdown while
/// already in state 1 is silent, and any non-countdown transition is silent.
/// A fresh countdown after a live or ended state (e.g. 2 -> 1 or 3 -> 1)
/// does fire, since the previous countdown is over.
pub fn lobby_countdown_started(prev_state: u8, new_state: u8) -> bool {
    prev_state != 1 && new_state == 1
}

/// True when the equipped weapon id actually changes. Composed by
/// [`equip_audio_cue`] so `net_recv` plays `SfxEvent::Equip` only for alive
/// authoritative switches that differ from the locally predicted weapon
/// (optimistic local switches already played the cue and updated
/// `local.weapon.id`, so the confirming `WeaponState` does not double-play).
pub fn weapon_equip_changed(prev_id: &str, new_id: &str) -> bool {
    prev_id != new_id
}

/// True only when the local player is alive and the authoritative equipped
/// weapon id differs from the locally predicted id, used by `net_recv` to
/// decide whether a `WeaponState` sync should emit `SfxEvent::Equip`.
///
/// Dead players never emit the equip cue on authoritative syncs (e.g. a
/// respawn loadout reset that swaps the inventory back to the default rifle
/// while `local.weapon.id` is still the weapon held at death). The
/// authoritative inventory is always applied unconditionally via
/// `local.apply_weapon_state`, so only the audio cue is suppressed. Alive
/// behavior is exactly [`weapon_equip_changed`] (optimistic local switches
/// already played the cue and updated `local.weapon.id`, so the confirming
/// `WeaponState` does not double-play). Pure and deterministic.
pub fn equip_audio_cue(prev_id: &str, new_id: &str, alive: bool) -> bool {
    alive && weapon_equip_changed(prev_id, new_id)
}

/// True on the transition into `wanted` from any other movement state, used
/// by `fixed_tick` to play `SfxEvent::Mantle` once per mantle. Staying in
/// `wanted` or moving between two other states is silent.
pub fn entered_move_state(prev: MoveState, cur: MoveState, wanted: MoveState) -> bool {
    cur == wanted && prev != wanted
}

/// True only when the local player is alive and left the `Sliding` state on
/// this tick, used by `fixed_tick` to play `SfxEvent::SlideEnd`.
///
/// The shared movement dead-step forces `move_state` from `Sliding` to `Dead`
/// when a player dies mid-slide, so the raw `prev == Sliding && now != Sliding`
/// edge would play cloth-foley `SlideEnd` on the death tick while dead. Gating
/// on `alive` makes that death cancel silent (like the death-cancelled reload
/// and footsteps), while every alive slide end (Sliding to Walk, Sprint,
/// Airborne, Mantling, etc.) still emits as before; non-slide states and
/// survival in `Sliding` return false. `local.prev_move_state` is still
/// updated unconditionally in `fixed_tick`, so after a death cancel the
/// previous state is `Dead` and no stale edge can fire `SlideEnd` on respawn.
pub fn slide_end_cue(prev: MoveState, now: MoveState, alive: bool) -> bool {
    alive && prev == MoveState::Sliding && now != MoveState::Sliding
}

/// True on the rising edge of the local grapple input while the grapple is
/// `Ready` (pressing and holding while ready fires once; holding through
/// attach/cooldown or pressing while not ready is silent).
pub fn grapple_fire_edge(prev_held: bool, held: bool, phase: GrapplePhase) -> bool {
    !prev_held && held && phase == GrapplePhase::Ready
}

/// True when an attached grapple just let go (detach, cancel, mantle or
/// death), used to play `SfxEvent::GrappleRelease`.
pub fn grapple_released(prev: GrapplePhase, now: GrapplePhase) -> bool {
    prev == GrapplePhase::Attached && now != GrapplePhase::Attached
}

/// True on the cooldown-to-ready edge, used to play
/// `SfxEvent::GrappleCooldownReady` once per recharge.
pub fn grapple_ready(prev: GrapplePhase, now: GrapplePhase) -> bool {
    prev == GrapplePhase::Cooldown && now == GrapplePhase::Ready
}

/// True on the transition into `Attached` from any other phase, used to
/// play `SfxEvent::GrappleRopeTravel` once per attach.
pub fn grapple_attached(prev: GrapplePhase, now: GrapplePhase) -> bool {
    prev != GrapplePhase::Attached && now == GrapplePhase::Attached
}

/// Decide whether the grapple aim marker should be drawn from a
/// [`shared::movement::validate_grapple`] result. Only an `Ok` verdict with a
/// finite world-space anchor is shown; every rejection (out of range, blocked
/// line of sight, non-grappleable surface, cooldown, dead) and any missing or
/// non-finite anchor hides the marker.
pub fn grapple_aim_anchor(
    verdict: shared::movement::GrappleVerdict,
    anchor: Option<Vec3>,
) -> Option<Vec3> {
    match (verdict, anchor) {
        (shared::movement::GrappleVerdict::Ok, Some(a)) if a.is_finite() => Some(a),
        _ => None,
    }
}

/// Fraction of max health at or below which the local player counts as low
/// health. Matches `hud.rs` `LOW_HP_FRAC` so the low-health warning cue lines
/// up with the HUD vignette/color threshold.
pub const LOW_HEALTH_FRAC: f32 = 0.30;

/// Periodic low-health warning interval (seconds) at the 30% threshold: the
/// slowest cadence, used when the player has only just entered the low band.
/// While alive in the low band the reminder re-emits `SfxEvent::LowHealth` on
/// the interval from [`low_health_warn_interval_s`], accelerating from this
/// value down to [`LOW_HEALTH_WARN_FAST_S`] as health falls; the initial
/// crossing cue from [`crossed_into_low_health`] stays unchanged and plays
/// first.
pub const LOW_HEALTH_WARN_SLOW_S: f32 = 2.4;

/// Periodic low-health warning interval (seconds) near death: the fastest
/// cadence, approached with zero slope as health nears zero (alive) via the
/// cubic smoothstep in [`low_health_warn_interval_s`]. See
/// [`LOW_HEALTH_WARN_SLOW_S`].
pub const LOW_HEALTH_WARN_FAST_S: f32 = 0.8;

/// Shield feedback cue selected from a local shield drop between two
/// authoritative values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShieldCue {
    /// Shield took damage but is still up.
    Damage,
    /// Shield dropped from a positive value to zero or below (broke).
    Break,
}

/// Choose the shield cue for an authoritative shield change `prev -> now`:
/// a drop from positive shield to zero or less is a `Break`; any other drop
/// larger than 0.5 is `Damage`; tiny chip damage (0.5 or less) and regen are
/// ignored to avoid audio spam. Non-finite inputs yield `None`.
pub fn shield_drop_cue(prev: f32, now: f32) -> Option<ShieldCue> {
    if !prev.is_finite() || !now.is_finite() {
        return None;
    }
    if prev > 0.0 && now <= 0.0 && now < prev {
        Some(ShieldCue::Break)
    } else if now < prev - 0.5 {
        Some(ShieldCue::Damage)
    } else {
        None
    }
}

/// True when authoritative health dropped by more than 0.5 between `prev`
/// and `now` (both finite); tiny reconciliation jitter and regen are ignored.
pub fn health_damage_drop(prev: f32, now: f32) -> bool {
    prev.is_finite() && now.is_finite() && now < prev - 0.5
}

/// True when authoritative health crosses from above the low-health
/// threshold (`max_health * LOW_HEALTH_FRAC`) to at or below it while still
/// alive (`now > 0.0`). Dying (`now <= 0.0`), already being in the low band,
/// and healing within the low band are all false. Non-finite inputs or a
/// non-positive `max_health` yield false.
pub fn crossed_into_low_health(prev: f32, now: f32, max_health: f32) -> bool {
    if !prev.is_finite() || !now.is_finite() || !max_health.is_finite() || max_health <= 0.0 {
        return false;
    }
    let threshold = max_health * LOW_HEALTH_FRAC;
    prev > threshold && now <= threshold && now > 0.0
}

/// Seconds between periodic low-health warning cues for a health fraction
/// `hp_frac` while alive in the low-health band (`0.0 < hp_frac <=
/// LOW_HEALTH_FRAC`). Returns `0.0` for dead, invalid or above-band fractions
/// (non-finite, `hp_frac <= 0.0` or `hp_frac > LOW_HEALTH_FRAC`; the dead /
/// exact-zero guard is discontinuous with the near-zero alive interval by
/// design, like the other low-health helpers). Inside the band the urgency
/// `d = 1.0 - hp_frac / LOW_HEALTH_FRAC` is mapped through the cubic
/// smoothstep `s = d * d * (3.0 - 2.0 * d)` and interpolated linearly between
/// [`LOW_HEALTH_WARN_SLOW_S`] (2.4 s at the threshold) and
/// [`LOW_HEALTH_WARN_FAST_S`] (0.8 s near death), with zero slope at both
/// ends, so the periodic `SfxEvent::LowHealth` reminder accelerates as health
/// falls (the interval is non-decreasing as `hp_frac` rises, bounded by
/// `LOW_HEALTH_WARN_FAST_S..=LOW_HEALTH_WARN_SLOW_S`). Pure, finite and
/// deterministic.
pub fn low_health_warn_interval_s(hp_frac: f32) -> f32 {
    if !hp_frac.is_finite() || hp_frac <= 0.0 || hp_frac > LOW_HEALTH_FRAC {
        return 0.0;
    }
    let d = 1.0 - (hp_frac / LOW_HEALTH_FRAC).clamp(0.0, 1.0);
    let s = d * d * (3.0 - 2.0 * d);
    LOW_HEALTH_WARN_SLOW_S + (LOW_HEALTH_WARN_FAST_S - LOW_HEALTH_WARN_SLOW_S) * s
}

/// Advance the periodic low-health warning countdown `timer` by `dt` seconds
/// for a health fraction `hp_frac`, returning `(next_timer, emit)`. Outside
/// the low band, when dead or for non-finite hp the timer clears to `0.0` and
/// never emits. In band the countdown uses the current interval from
/// [`low_health_warn_interval_s`]: a non-finite or non-positive `timer`
/// starts a fresh full interval (so entering the band never duplicates the
/// crossing cue immediately), an oversized timer clamps to the current
/// interval (when health has fallen further and the cadence sped up), and
/// non-finite or non-positive `dt` is treated as `0.0`. When
/// the countdown reaches or passes zero it emits `true` once and reloads the
/// full current interval (so a very large `dt` emits only once per call).
/// Pure, finite, deterministic; the returned timer is always in
/// `0.0..=interval` in band and `0.0` outside it.
pub fn low_health_warn_step(timer: f32, hp_frac: f32, dt: f32) -> (f32, bool) {
    let interval = low_health_warn_interval_s(hp_frac);
    if interval <= 0.0 {
        return (0.0, false);
    }
    let dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
    let t = if timer.is_finite() && timer > 0.0 {
        timer.min(interval)
    } else {
        interval
    };
    let next = t - dt;
    if next <= 0.0 {
        (interval, true)
    } else {
        (next, false)
    }
}

/// Pixels of pixel-unit scroll (touchpad / precision wheel) that count
/// as one wheel notch. Bevy reports line-based mice in
/// `MouseScrollUnit::Line` (one notch is +/-1.0) and touchpads / some
/// platforms in `MouseScrollUnit::Pixel`; 40 px is treated as one notch.
pub const WHEEL_PIXELS_PER_NOTCH: f32 = 40.0;

/// Convert a raw `MouseWheel::y` delta into whole wheel notches.
/// Positive = scroll up. Non-finite input yields 0. Line-unit deltas are
/// rounded to the nearest notch; pixel-unit deltas are divided by
/// [`WHEEL_PIXELS_PER_NOTCH`] and truncated toward zero so small
/// trackpad jitter does not cycle weapons.
pub fn wheel_notches(delta_y: f32, line_unit: bool) -> i32 {
    if !delta_y.is_finite() {
        return 0;
    }
    if line_unit {
        delta_y.round() as i32
    } else {
        (delta_y / WHEEL_PIXELS_PER_NOTCH).trunc() as i32
    }
}

/// Step `cur` through `len` owned weapon slots by one slot in the
/// direction of `dir` (positive = next, wrapping past the end to 0;
/// negative = previous, wrapping 0 back to `len - 1`). Returns `None`
/// when there is nothing to cycle (`len <= 1`), `cur` is out of range,
/// `dir` is zero, or the step would land back on `cur`. The magnitude
/// of `dir` is ignored: exactly one slot step per call regardless of
/// how many notches accumulated.
pub fn cycle_weapon_index(len: usize, cur: usize, dir: i32) -> Option<usize> {
    if len <= 1 || cur >= len || dir == 0 {
        return None;
    }
    let next = (cur as i32 + dir.signum()).rem_euclid(len as i32) as usize;
    (next != cur).then_some(next)
}

#[allow(clippy::too_many_arguments)]
/// Optimistic local equip shared by the 1/2/3 slot keys, Q (previous)
/// and the mouse-wheel cycle: remember the outgoing weapon as
/// `previous_weapon_id`, switch to `target`, restore that weapon's cached
/// magazine ammo (or a full magazine) and cancel any local reload
/// prediction. The caller sends the matching server request (which
/// remains authoritative and may correct this prediction).
fn equip_weapon_locally(local: &mut LocalPlayer, target: &WeaponDef) {
    local.previous_weapon_id = local.weapon.id.clone();
    local.weapon = target.clone();
    local.ammo = *local
        .ammo_by_weapon
        .get(&target.id)
        .unwrap_or(&target.mag_size);
    local.reloading = 0.0;
}

#[allow(clippy::too_many_arguments)]
fn fixed_tick(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    gamepads: Query<&Gamepad>,
    cam: Res<CameraState>,
    bindings: Res<KeyBindings>,
    world: Res<LocalWorld>,
    remotes: Res<RemotePlayers>,
    mut local: ResMut<LocalPlayer>,
    mut net: ResMut<NetClient>,
    mut audio_q: ResMut<AudioEventQueue>,
    mut vfx_q: ResMut<crate::vfx::VfxQueue>,
    menu: Res<MenuState>,
    mut scroll: ResMut<WeaponScroll>,
) {
    let dt = world.cfg.tick_dt();
    // While a menu screen is up, gameplay input is inert (cursor is
    // clickable in menu.rs); Hello/prediction ticks still run.
    let menu_open = menu.screen != MenuScreen::Hidden;
    if !net.hello_sent && net.socket.is_some() {
        net.send(&ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: std::env::var("BR_NAME").unwrap_or_else(|_| "player1".into()),
        });
        net.hello_sent = true;
    }

    // Timers (fixed dt).
    local.fire_cooldown = (local.fire_cooldown - dt).max(0.0);
    // A dead player's in-flight reload prediction is cancelled so the
    // countdown cannot refill ammo while dead (the death cancel clears
    // silently: reload_audio_transition returns None while dead, so no
    // ReloadEnd cue is emitted; auto/manual reload starts are alive-gated).
    // This clears the timer to exactly 0.0 and never refills `local.ammo` on
    // the death tick.
    local.reloading = reloading_after_death(local.reloading, local.state.alive);
    if local.reloading > 0.0 {
        local.reloading = (local.reloading - dt).max(0.0);
        if local.reloading <= 0.0 {
            local.ammo = local.weapon.mag_size;
        }
    }
    if should_auto_reload(local.ammo, local.reloading, local.state.alive) {
        local.reloading = local.weapon.reload_s;
        // Mirror the empty-magazine auto reload on the server: the server
        // starts the same reload window on an empty trigger pull and
        // `handle_reload` accepts any ammo < mag with no reload running,
        // replying AmmoUpdate { ammo_left, reloading: true }. Requesting it
        // at the same edge keeps the authoritative reload window aligned
        // with this local prediction instead of waiting for the next
        // trigger pull. Fires exactly once per empty magazine because
        // `reloading` becomes > 0.0 immediately.
        net.send(&ClientMsg::Reliable(ReliableClientEvent::Reload));
    }
    // Reload (cosmetic local prediction): the timer above refills ammo
    // after weapon.reload_s (1.6 s for the default rifle) and the HUD shows
    // RELOADING meanwhile. The manual reload below (keyboard R or gamepad
    // West, X on Xbox, gated on a hidden menu through
    // `reload_input_pressed` and on the player being alive through
    // `manual_reload_allowed`, matching `should_auto_reload`, so a dead
    // player cannot start a local reload prediction, send Reload or emit
    // reload audio) also sends ReliableClientEvent::Reload once
    // per press; the local timer is only prediction and the server owns the
    // authoritative timer/ammo via AmmoUpdate.
    let pad_reload = gamepads
        .iter()
        .next()
        .is_some_and(|p| p.just_pressed(GamepadButton::West));
    if reload_input_pressed(keys.just_pressed(bindings.reload), pad_reload, menu_open)
        && manual_reload_allowed(
            local.state.alive,
            local.ammo,
            local.weapon.mag_size,
            local.reloading,
        )
    {
        local.reloading = local.weapon.reload_s;
        net.send(&ClientMsg::Reliable(ReliableClientEvent::Reload));
    }

    // Reload audio cues: emit once per alive edge of the local reload timer.
    // Runs after the auto-reload and manual-R blocks above so both starts are
    // covered. `reload_audio_transition` is alive-gated: a death cancel via
    // `reloading_after_death` clears the timer silently while dead (no
    // ReloadEnd), and any stale alive-to-dead edge is suppressed too. While
    // alive, a finished countdown, a weapon-switch cancel, a server AmmoUpdate
    // / WeaponState sync, or an auto/manual reload start lands here as the
    // usual reloading <-> not-reloading transition and emits ReloadStart /
    // ReloadEnd as before. `was_reloading` still tracks the timer
    // unconditionally so a death-cleared reload resets the flag and cannot
    // fire a phantom ReloadEnd on respawn.
    match reload_audio_transition(local.was_reloading, local.reloading, local.state.alive) {
        Some(true) => audio_q.push_event(SfxEvent::ReloadStart),
        Some(false) => audio_q.push_event(SfxEvent::ReloadEnd),
        None => {}
    }
    local.was_reloading = local.reloading > 0.0;

    // Periodic low-health warning cadence: the one-time crossing cue above
    // fires on the damage ack; while still alive in the low band this timer
    // re-emits LowHealth, accelerating from SLOW to FAST as health falls.
    let max_hp = world.cfg.max_health;
    let hp_frac = if max_hp.is_finite() && max_hp > 0.0 && local.state.alive {
        (local.state.health / max_hp).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (warn_timer, warn_now) = low_health_warn_step(local.low_health_warn_timer, hp_frac, dt);
    local.low_health_warn_timer = warn_timer;
    if warn_now {
        audio_q.push_event(SfxEvent::LowHealth);
    }

    // Weapon switching (1/2/3 slots, Q = previous, mouse wheel or gamepad
    // D-pad Left/Right cycling) and floor-loot pickup (E or gamepad North,
    // Y on Xbox). These are requests only: the server validates
    // (owned/alive/Live/cooldown, loot range+LOS) and replies with
    // WeaponState / LootPickupResult. The local equip below is an
    // optimistic prediction corrected by that reply; the prompt uses
    // the shared LOOT_PICKUP_RANGE_M so it agrees with the server gate.
    // The prompt is built via `loot_pickup_prompt_hint`: it shows `[E]`
    // when only keyboard/mouse is present and `[E / Y]` while a gamepad
    // is connected, matching the E / North (Y) pickup binding below.
    {
        let mut nearest_loot: Option<(u32, String, f32)> = None;
        for item in &local.loot_items {
            let pos = Vec3::new(
                dequantize_cm(item.pos_cm[0]),
                dequantize_cm(item.pos_cm[1]),
                dequantize_cm(item.pos_cm[2]),
            );
            let d = local.state.pos.distance(pos);
            if nearest_loot.as_ref().is_none_or(|(_, _, bd)| d < *bd) {
                nearest_loot = Some((item.loot_id, item.weapon_id.clone(), d));
            }
        }
        let can_interact = !menu_open && local.state.alive;
        // Show the gamepad pickup hint (`[E / Y]`) whenever a controller is
        // connected; keyboard-only players keep the `[E]` prompt unchanged.
        let pad_connected = gamepads.iter().next().is_some();
        local.interact_prompt = if can_interact {
            match &nearest_loot {
                Some((_, wid, d)) if *d <= LOOT_PICKUP_RANGE_M => {
                    loot_pickup_prompt_hint(&local.weapon_def(wid), pad_connected)
                }
                _ => String::new(),
            }
        } else {
            String::new()
        };
        if can_interact {
            let slot_keys = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3];
            for (i, key) in slot_keys.into_iter().enumerate() {
                if keys.just_pressed(key)
                    && let Some(target) = local.owned_weapons.get(i).cloned()
                    && target.id != local.weapon.id
                {
                    equip_weapon_locally(&mut local, &target);
                    audio_q.push_event(SfxEvent::Equip);
                    net.send(&ClientMsg::Reliable(ReliableClientEvent::SwitchWeapon {
                        weapon_id: target.id,
                    }));
                }
            }
            if keys.just_pressed(KeyCode::KeyQ)
                && let Some(target) = local
                    .owned_weapons
                    .iter()
                    .find(|w| w.id == local.previous_weapon_id)
                    .cloned()
                && target.id != local.weapon.id
            {
                equip_weapon_locally(&mut local, &target);
                audio_q.push_event(SfxEvent::Equip);
                net.send(&ClientMsg::Reliable(
                    ReliableClientEvent::SwitchWeaponPrevious,
                ));
            }
            // Floor-loot pickup: keyboard E or gamepad North (Y on Xbox),
            // already inside the `can_interact` gate (menu hidden + alive).
            let pad_interact = gamepads
                .iter()
                .next()
                .is_some_and(|p| p.just_pressed(GamepadButton::North));
            if interact_input_pressed(keys.just_pressed(KeyCode::KeyE), pad_interact)
                && let Some((loot_id, _, d)) = nearest_loot
                && d <= LOOT_PICKUP_RANGE_M
            {
                net.send(&ClientMsg::Reliable(ReliableClientEvent::PickupLoot {
                    loot_id,
                }));
            }
            // Mouse wheel: scroll up = next owned weapon, scroll down =
            // previous, wrapping around `owned_weapons` order. Gamepad
            // D-pad Right = next, D-pad Left = previous (via
            // `gamepad_weapon_cycle_steps`), taking precedence over wheel
            // steps when both arrive in the same tick. The pending count is
            // always taken (even while dead or in a menu) so a stale scroll
            // can never fire later. Only one slot step runs per fixed tick
            // no matter how many notches accumulated
            // (`cycle_weapon_index` uses `dir.signum()`): the server
            // validates switch rate, and clearing `pending` means a fast
            // flick cycles one weapon per 60 Hz tick instead of queueing
            // several SwitchWeapon requests. Same guard as the slot keys
            // (`can_interact`, so D-pad edges are ignored in menus/death)
            // and the same optimistic equip + request.
            let pad_cycle = gamepads
                .iter()
                .next()
                .map(|p| {
                    gamepad_weapon_cycle_steps(
                        p.just_pressed(GamepadButton::DPadLeft),
                        p.just_pressed(GamepadButton::DPadRight),
                    )
                })
                .unwrap_or(0);
            let wheel_steps = std::mem::take(&mut scroll.pending);
            let steps = if pad_cycle != 0 {
                pad_cycle
            } else {
                wheel_steps
            };
            if can_interact
                && steps != 0
                && let Some(idx) = local
                    .owned_weapons
                    .iter()
                    .position(|w| w.id == local.weapon.id)
                && let Some(next) = cycle_weapon_index(local.owned_weapons.len(), idx, steps)
            {
                let target = local.owned_weapons[next].clone();
                if target.id != local.weapon.id {
                    equip_weapon_locally(&mut local, &target);
                    audio_q.push_event(SfxEvent::Equip);
                    net.send(&ClientMsg::Reliable(ReliableClientEvent::SwitchWeapon {
                        weapon_id: target.id,
                    }));
                }
            }
        } else {
            // Not interactable (menu open or dead): drop any accumulated
            // wheel input so it cannot replay on respawn / menu close.
            scroll.pending = 0;
        }
    }

    // Sample input.
    let mut mv = Vec2::new(
        (keys.pressed(bindings.right) as i32 - keys.pressed(bindings.left) as i32) as f32,
        (keys.pressed(bindings.forward) as i32 - keys.pressed(bindings.back) as i32) as f32,
    );
    let mut jump = keys.pressed(bindings.jump);
    let mut slide = keys.pressed(bindings.slide);
    let mut sprint = keys.pressed(bindings.sprint) || keys.pressed(KeyCode::ShiftRight);
    let mut grapple_held = mouse.pressed(MouseButton::Right) || keys.pressed(bindings.grapple_alt);
    let mut pad_fire_edge = false;
    let mut pad_fire_held = false;
    if let Some(pad) = gamepads.iter().next() {
        let lx = deadzone(pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0));
        // Convention: LeftStickY up = positive = forward.
        let ly = deadzone(pad.get(GamepadAxis::LeftStickY).unwrap_or(0.0));
        mv += Vec2::new(lx, ly);
        jump |= pad.pressed(GamepadButton::South);
        slide |= pad.pressed(GamepadButton::East);
        sprint |= pad.pressed(GamepadButton::LeftTrigger2)
            || pad.get(GamepadButton::LeftTrigger2).unwrap_or(0.0) > 0.3;
        grapple_held |= pad.pressed(GamepadButton::LeftTrigger);
        pad_fire_edge = pad.just_pressed(GamepadButton::RightTrigger);
        pad_fire_held = pad.pressed(GamepadButton::RightTrigger)
            || pad.get(GamepadButton::RightTrigger).unwrap_or(0.0) > 0.3;
    }
    if mv.length_squared() > 1.0 {
        mv = mv.normalize();
    }
    if !local.state.alive {
        mv = Vec2::ZERO;
        jump = false;
        slide = false;
        grapple_held = false;
        pad_fire_held = false;
    }
    if menu_open {
        mv = Vec2::ZERO;
        jump = false;
        slide = false;
        sprint = false;
        grapple_held = false;
        pad_fire_edge = false;
        pad_fire_held = false;
    }
    if grapple_fire_edge(
        local.was_grapple_held,
        grapple_held,
        local.state.grapple.phase,
    ) {
        audio_q.push_event(SfxEvent::GrappleFire);
    }
    local.was_grapple_held = grapple_held;

    let seq = local.seq;
    local.seq = local.seq.wrapping_add(1);
    let input = PlayerInput {
        seq,
        move_vec: mv,
        jump,
        slide,
        sprint,
        grapple_held,
        aim_dir: aim_dir(cam.yaw, cam.pitch),
    };

    let was_grounded = local.state.grounded;
    let was_vy = local.state.vel.y;
    let was_move_state = local.state.move_state;
    // Predict with the exact shared step used by the server.
    local.state.yaw = cam.yaw;
    local.state.pitch = cam.pitch;
    let predicted = shared::movement::step(&local.state, &input, dt, &*world.grid, &world.cfg);
    local.state = predicted;
    local.grapple_aim = if menu_open || local.state.grapple.phase != GrapplePhase::Ready {
        None
    } else {
        let (verdict, anchor) =
            shared::movement::validate_grapple(&local.state, &input, &*world.grid, &world.cfg);
        grapple_aim_anchor(verdict, anchor)
    };
    local.pending.push(PendingEntry {
        input,
        resulting: predicted,
    });
    if local.pending.len() > world.cfg.pending_cap {
        local.pending.entries.clear();
        local.need_snap = true;
        net.send(&ClientMsg::Reliable(ReliableClientEvent::RequestResync));
        eprintln!("client: pending buffer overflow, RequestResync sent");
    }
    local.bob_phase += Vec3::new(predicted.vel.x, 0.0, predicted.vel.z).length() * dt * 1.6;
    // Local audio (plan AUDIO network rules: own sounds are 2D/centred,
    // played instantly on prediction): strides from predicted state,
    // landing/jump/slide transitions.
    {
        let surface = surface_at(&world.grid, predicted.pos);
        if let Some(mut cue) = local
            .step_sched
            .update_from_state(&predicted, surface, seq as u64)
        {
            cue.pos = None;
            audio_q.push(cue);
            // Local footstep dust: mirrors the remote footstep dust on the
            // same stride cue so local and remote players kick up matching
            // puffs. Sprint strides are both more numerous and slightly
            // larger than walk strides (local landing/slide dust below is
            // unchanged).
            let stride_speed = Vec3::new(predicted.vel.x, 0.0, predicted.vel.z).length();
            let sprint = footstep_sprinting(stride_speed);
            vfx_q.dust_puff_scaled(
                predicted.pos + Vec3::Y * 0.05,
                footstep_dust_count(sprint),
                footstep_dust_scale(sprint),
            );
        }
        if !was_grounded && predicted.grounded && was_vy < -2.0 {
            let ev = if was_vy < -6.0 {
                SfxEvent::LandHard
            } else {
                SfxEvent::LandSoft
            };
            audio_q.push_event(ev);
        }
        if input.jump && was_grounded {
            audio_q.push_event(SfxEvent::Jump);
        }
        if was_move_state != shared::movement::MoveState::Sliding
            && predicted.move_state == shared::movement::MoveState::Sliding
        {
            audio_q.push_event(SfxEvent::SlideStart);
        }
        if entered_move_state(
            local.prev_move_state,
            predicted.move_state,
            MoveState::Mantling,
        ) {
            audio_q.push_event(SfxEvent::Mantle);
        }
        // SlideEnd is alive-gated through `slide_end_cue`: a death cancel
        // while sliding (Sliding -> Dead) is silent, while alive slide ends
        // still play. `local.prev_move_state` is updated unconditionally
        // below, so no stale edge fires after respawn.
        if slide_end_cue(
            local.prev_move_state,
            predicted.move_state,
            local.state.alive,
        ) {
            audio_q.push_event(SfxEvent::SlideEnd);
        }
        let phase = local.state.grapple.phase;
        if grapple_released(local.prev_grapple_phase, phase) {
            audio_q.push_event(SfxEvent::GrappleRelease);
        }
        if grapple_ready(local.prev_grapple_phase, phase) {
            audio_q.push_event(SfxEvent::GrappleCooldownReady);
        }
        // Rope-travel zip when the grapple becomes attached (once per
        // transition because prev_grapple_phase is updated immediately
        // after; layers with the GrappleAttach confirmation cue from the
        // server GrappleConfirm arm).
        if grapple_attached(local.prev_grapple_phase, phase) {
            audio_q.push_event(SfxEvent::GrappleRopeTravel);
        }
        local.prev_grapple_phase = phase;
        if predicted.grapple.phase == GrapplePhase::Attached
            && local.state.grapple.phase == GrapplePhase::Attached
        {
            // attach edge handled by GrappleConfirm arm; nothing here
        }
    }
    // Landing dust: same airborne -> grounded edge as the landing sound,
    // but only for impacts hard enough to kick anything up. prev_vy is
    // last tick's descent speed (pre-contact), so the cube count and the
    // puff size both track the impact. Counts are base values; vfx.rs scales
    // them by density. The puff size uses the eased smoothstep ramp
    // (`landing_dust_scale_eased`, same guards and -4/-12 m/s thresholds as
    // the legacy linear `landing_dust_scale`, which stays for compatibility
    // and tests): gentle landings stay near the small size and hard falls
    // bloom to the full size late. Footstep dust, the landing camera dip
    // (`landing_dip_scale_eased`) and emit positions are unchanged.
    if !local.prev_grounded && predicted.grounded && predicted.alive {
        let count = landing_dust_count(local.prev_vy);
        if count > 0 {
            vfx_q.dust_puff_scaled(
                predicted.pos + Vec3::Y * 0.05,
                count,
                landing_dust_scale_eased(local.prev_vy),
            );
        }
        // Landing camera dip: kick the eye down proportional to the
        // pre-contact descent speed through the eased smoothstep ramp
        // (`landing_dip_scale_eased`); gentle step-downs scale to 0 and the
        // same -4/-12 m/s thresholds apply.
        local.land_dip = landing_dip_scale_eased(local.prev_vy);
    }
    // Slide dust trail: pooled puffs behind the player while sliding on the
    // ground, every SLIDE_DUST_INTERVAL_S seconds. Each puff's cube size
    // scales per equipped weapon via slide_dust_scale(weapon_id) through
    // dust_puff_scaled so heavy weapons kick up slightly bigger dust while
    // the SMG's are smaller.
    let sliding =
        predicted.move_state == MoveState::Sliding && predicted.grounded && predicted.alive;
    let (next_slide_dust, emit_slide_dust) = slide_dust_step(local.slide_dust_timer, dt, sliding);
    local.slide_dust_timer = next_slide_dust;
    if emit_slide_dust {
        let hs = Vec3::new(predicted.vel.x, 0.0, predicted.vel.z);
        let behind = if hs.length_squared() > 1e-6 {
            hs.normalize() * SLIDE_DUST_BEHIND_M
        } else {
            Vec3::ZERO
        };
        vfx_q.dust_puff_scaled(
            predicted.pos - behind + Vec3::Y * 0.05,
            SLIDE_DUST_COUNT,
            slide_dust_scale(&local.weapon.id),
        );
    }
    local.prev_grounded = predicted.grounded;
    local.prev_vy = predicted.vel.y;
    local.prev_move_state = predicted.move_state;

    // Fire: click edge (mouse left / gamepad RT) plus, for automatic
    // weapons only, held mouse LMB or held gamepad RT (sampled digital or
    // analog) via [`fire_wanted`]; single-shot weapons fire only on the
    // edge. All stats (interval/ammo/range) come from the equipped
    // `local.weapon` def, synced by the server's WeaponState.
    let fire_edge = mouse.just_pressed(MouseButton::Left) || pad_fire_edge;
    let want_fire = fire_wanted(
        fire_edge,
        local.weapon.automatic,
        mouse.pressed(MouseButton::Left),
        pad_fire_held,
    );
    if want_fire
        && cam.locked
        && local.state.alive
        && local.fire_cooldown <= 0.0
        && local.reloading <= 0.0
        && local.ammo > 0
    {
        local.ammo -= 1;
        let wid = local.weapon.id.clone();
        let ammo_now = local.ammo;
        local.ammo_by_weapon.insert(wid, ammo_now);
        local.fire_cooldown = local.weapon.fire_interval_s;
        // Viewmodel kick: weight the gun-model shove per weapon so heavy
        // guns slam back harder while the fast SMG/LMG stay softer/readable.
        local.recoil = viewmodel_kick_scale(&local.weapon.id);
        // Camera recoil punch: kick the view up (and a tiny roll); the
        // per-weapon scale keeps heavy guns punchier and the SMG softer.
        local.cam_punch = cam_punch_scale(&local.weapon.id);
        // Muzzle flash window scales per weapon (heavy guns linger a little
        // longer, the SMG is snappier), keeping the light and vfx quad in sync.
        local.muzzle_timer = muzzle_flash_life_s(&local.weapon.id);
        let origin = local.state.eye_pos();
        let dir = input.aim_dir;
        // Eject one brass casing per trigger pull from the gun muzzle-right
        // (the helper normalizes `dir` and guards zero/non-finite aim; its
        // velocity is scaled per weapon so heavy guns throw brass harder and
        // the SMG gentler, while the spawn offset stays identical; the casing
        // size also scales per weapon so heavy guns eject bigger brass and
        // the SMG smaller ones; the casing is not scaled by vfx_density).
        let (casing_off, casing_vel) = casing_eject_for(&local.weapon.id, dir);
        vfx_q.casing_for(origin + casing_off, casing_vel, &local.weapon.id);
        // Muzzle smoke: one warm gun-smoke wisp per shot rising from the
        // muzzle via its own VfxEvent::MuzzleSmoke kind/material (not
        // density-scaled, so it stays a single light wisp under auto fire),
        // with its initial size scaled per weapon so heavy guns leave a
        // bigger puff and the SMG a smaller one.
        vfx_q.muzzle_smoke_for(muzzle_smoke_pos(origin, casing_off, dir), &local.weapon.id);
        let world_hit = world.grid.raycast(origin, dir, local.weapon.range_m);
        let world_end = world_hit.map(|h| h.point);
        let mut end = world_end.unwrap_or(origin + dir * local.weapon.range_m);
        let mut remote_hit = false;
        let render_t = net.server_now_estimate();
        if let Some(my_id) = net.player_id {
            for (id, buf) in &remotes.buffers {
                if *id == my_id {
                    continue;
                }
                let Some(p) = buf.sample_at(render_t, INTERP_DELAY_S) else {
                    continue;
                };
                let center = p + Vec3::new(0.0, 0.9, 0.0);
                let to_c = center - origin;
                let along = to_c.dot(dir);
                if along <= 0.0 || along >= local.weapon.range_m {
                    continue;
                }
                let closest = origin + dir * along;
                if (center - closest).length() < 0.55
                    && origin.distance(center) < origin.distance(end) + 0.55
                {
                    end = closest;
                    remote_hit = true;
                }
            }
        } else {
            // No Welcome yet: still check every buffer.
            for buf in remotes.buffers.values() {
                let Some(p) = buf.sample_at(render_t, INTERP_DELAY_S) else {
                    continue;
                };
                let center = p + Vec3::new(0.0, 0.9, 0.0);
                let along = (center - origin).dot(dir);
                if along > 0.0 && (center - (origin + dir * along)).length() < 0.55 {
                    end = origin + dir * along;
                    remote_hit = true;
                }
            }
        }
        if remote_hit {
            local.tentative_hitmarker = true;
            local.hitmarker_timer = HITMARKER_S;
        }
        let width_scale = tracer_width_scale(&local.weapon.id);
        let life_scale = tracer_life_scale(&local.weapon.id);
        local
            .pending_tracers
            .push((origin + dir * 0.6, end, width_scale, life_scale));
        // Impact burst: chip size/speed follows the shooter's weapon via
        // `impact_burst_scale` (heavier guns throw bigger, faster debris, the
        // SMG a smaller, softer burst); counts stay density-scaled and the dust
        // puff stays neutral.
        if world_end.is_some() || remote_hit {
            vfx_q.impact_burst_for(end, remote_hit, &local.weapon.id);
        }
        // Scorch decal only when the shot actually struck world geometry
        // and no remote player intercepted it first; its size carries the
        // shooter's per-weapon `decal_weapon_scale` (heavier guns leave bigger
        // scorch marks, the SMG smaller ones), still one decal per world hit
        // and never density-scaled.
        if let Some(hit) = world_hit
            && !remote_hit
        {
            vfx_q.impact_decal_for(hit.point, hit.normal, &local.weapon.id);
        }
        audio_q.push_event(SfxEvent::WeaponFire {
            weapon: WeaponKind::from_weapon_id(&local.weapon.id),
            far: false,
        });
        if world_end.is_some() {
            audio_q.push(AudioCue::at(SfxEvent::Impact, end));
        }
        let server_t_est = net.server_now_estimate();
        net.send(&ClientMsg::Fire {
            seq: input.seq,
            server_time_estimate: server_t_est,
            origin,
            dir,
            weapon_id: local.weapon.id.clone(),
        });
    }

    // Dry-fire click: a click-edge trigger press that cannot shoot because
    // the magazine is empty or a reload is in progress. Mutually exclusive
    // with the fire block above (which needs reloading <= 0.0 and ammo > 0),
    // and edge-only so holding an automatic trigger stays silent.
    if dry_fire_edge(
        fire_edge,
        cam.locked,
        local.state.alive,
        local.fire_cooldown,
        local.reloading,
        local.ammo,
    ) {
        audio_q.push_event(SfxEvent::DryFire);
        // Quick viewmodel-only down/back nudge so the empty click has
        // physical feedback; decays away in `update_viewmodel`.
        local.dry_fire_kick = 1.0;
    }

    // InputBatch every 2 ticks (30 Hz) carrying last 3 unacked inputs.
    if seq.is_multiple_of(2) {
        let inputs = local.pending.last_unacked(local.acked_seq);
        net.sent_inputs += inputs.len() as u64;
        net.send(&ClientMsg::InputBatch { inputs });
    }
}

// ---------------------------------------------------------------------------
// Update: networking
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn net_recv(
    mut commands: Commands,
    world: Res<LocalWorld>,
    assets: Res<RemoteAssets>,
    mut local: ResMut<LocalPlayer>,
    mut net: ResMut<NetClient>,
    mut remotes: ResMut<RemotePlayers>,
    mut audio_q: ResMut<AudioEventQueue>,
    mut vfx_q: ResMut<crate::vfx::VfxQueue>,
    mut menu: ResMut<MenuState>,
) {
    // Drain socket first so the borrow ends before processing mutates net.
    let mut packets: Vec<Vec<u8>> = Vec::new();
    if let Some(sock) = &net.socket {
        let mut buf = [0u8; 2048];
        while let Ok((n, _)) = sock.recv_from(&mut buf) {
            packets.push(buf[..n].to_vec());
        }
    }
    for bytes in &packets {
        net.bytes_in_window += bytes.len() as u64;
        let Ok(msg) = decode_server(bytes) else {
            continue;
        };
        match msg {
            ServerMsg::Welcome { player_id, .. } => {
                net.player_id = Some(player_id);
            }
            ServerMsg::Ack(ack) => {
                let ack_pos = Vec3::new(
                    dequantize_cm(ack.pos_cm[0]),
                    dequantize_cm(ack.pos_cm[1]),
                    dequantize_cm(ack.pos_cm[2]),
                );
                let err = local
                    .pending
                    .at_seq(ack.last_seq)
                    .map(|e| (e.resulting.pos - ack_pos).length());
                let mut visual = local.visual_offset;
                let action = reconcile(
                    &mut local.pending,
                    &ack,
                    &world.cfg,
                    &*world.grid,
                    &mut visual,
                );
                local.visual_offset = visual;
                local.acked_seq = local.acked_seq.max(ack.last_seq);
                net.acked_seq_high = net.acked_seq_high.max(ack.last_seq);
                let replayed = !matches!(action, ReconAction::Ignore) && !local.pending.is_empty();
                if let Some(e) = err {
                    local.last_recon_error_m = e;
                }
                if matches!(action, ReconAction::Replay { .. } | ReconAction::Snap) {
                    local.corrections_window += 1;
                }
                // Scalars the shared reconcile does not fully reconstruct.
                // Capture both previous values before overwriting either so
                // the damage cues below compare against the prior ack state.
                let prev_hp = local.state.health;
                let prev_sh = local.state.shield;
                local.state.health = ack.health as f32;
                local.state.shield = ack.shield as f32;
                local.state.alive = ack.alive;
                // Authoritative local damage cues. A shield break plays only
                // ShieldBreak (not ShieldDamage too); health damage and
                // crossing into low health can both fire on the same ack, so
                // the hit thud and low-health warning layer together. The
                // crossing cue below is the first warning; while the player
                // stays alive in the low band, `fixed_tick` keeps re-emitting
                // LowHealth on the accelerating cadence from
                // `low_health_warn_interval_s`.
                match shield_drop_cue(prev_sh, local.state.shield) {
                    Some(ShieldCue::Break) => audio_q.push_event(SfxEvent::ShieldBreak),
                    Some(ShieldCue::Damage) => audio_q.push_event(SfxEvent::ShieldDamage),
                    None => {}
                }
                if health_damage_drop(prev_hp, local.state.health) {
                    audio_q.push_event(SfxEvent::HealthDamage);
                    // Camera hit flinch: kick the view briefly down with a
                    // tiny roll, layering with the hit thud and HUD damage
                    // flash. Kick weight scales with the health drop through
                    // the eased smoothstep ramp (`hit_flinch_kick_eased`):
                    // chips barely rise above the 0.35 minimum while heavy
                    // hits ramp quickly to full 1.0 at 25% max health lost
                    // (same endpoints). Shield-only damage does not flinch.
                    local.hit_flinch =
                        hit_flinch_kick_eased(prev_hp, local.state.health, world.cfg.max_health);
                }
                if crossed_into_low_health(prev_hp, local.state.health, world.cfg.max_health) {
                    audio_q.push_event(SfxEvent::LowHealth);
                }
                local.last_ack_pos = ack_pos;
                if !replayed || local.need_snap {
                    if local.need_snap {
                        local.state.pos = ack_pos;
                        local.state.vel = Vec3::new(
                            dequantize_vel(ack.vel_q[0]),
                            dequantize_vel(ack.vel_q[1]),
                            dequantize_vel(ack.vel_q[2]),
                        );
                        local.pending.entries.clear();
                        local.visual_offset = Vec3::ZERO;
                        local.need_snap = false;
                    }
                    local.state.grapple.phase = match ack.grapple_phase {
                        1 => GrapplePhase::Attached,
                        2 => GrapplePhase::Cooldown,
                        _ => GrapplePhase::Ready,
                    };
                    if !replayed && !local.need_snap {
                        // No replay happened above: trust ack kinematics too.
                        // (need_snap already handled; this covers Ignore path.)
                        if matches!(action, ReconAction::Ignore) {
                            local.state.pos = ack_pos;
                            local.state.vel = Vec3::new(
                                dequantize_vel(ack.vel_q[0]),
                                dequantize_vel(ack.vel_q[1]),
                                dequantize_vel(ack.vel_q[2]),
                            );
                        }
                    }
                }
                if matches!(action, ReconAction::Snap) {
                    local.visual_offset = Vec3::ZERO;
                }
                if !ack.alive && local.death_cause.is_none() {
                    local.death_cause = Some("server".into());
                    vfx_q.death_puff(local.state.pos + Vec3::new(0.0, 0.9, 0.0));
                }
            }
            ServerMsg::Snapshot {
                server_time,
                players,
            } => {
                net.last_server_time = server_time;
                net.last_server_recv_client_t = net.now();
                for p in players {
                    if Some(p.id) == net.player_id {
                        continue;
                    }
                    let pos = Vec3::new(
                        dequantize_cm(p.pos_cm[0]),
                        dequantize_cm(p.pos_cm[1]),
                        dequantize_cm(p.pos_cm[2]),
                    );
                    let vel = Vec3::new(
                        dequantize_vel(p.vel_q[0]),
                        dequantize_vel(p.vel_q[1]),
                        dequantize_vel(p.vel_q[2]),
                    );
                    remotes
                        .buffers
                        .entry(p.id)
                        .or_default()
                        .push(server_time, pos, vel);
                    remotes.yaw.insert(p.id, dequant_yaw(p.yaw_q));
                    remotes.health.insert(p.id, p.health);
                    remotes.shield.insert(p.id, p.shield);
                    remotes.last_seen.insert(p.id, net.now());
                    if !remotes.entities.contains_key(&p.id)
                        && assets.ready()
                        && let Some(v) = spawn_remote(&mut commands, &assets, p.id)
                    {
                        remotes.entities.insert(p.id, v);
                    }
                }
            }
            ServerMsg::Pong { t, server_time } => {
                let rtt_s = net.now() - t;
                if (0.0..10.0).contains(&rtt_s) {
                    let rtt_ms = rtt_s * 1000.0;
                    net.rtt_samples_ms.push(rtt_ms);
                    while net.rtt_samples_ms.len() > 5 {
                        net.rtt_samples_ms.remove(0);
                    }
                    net.ping_ms = median(&net.rtt_samples_ms).unwrap_or(rtt_ms);
                    let offset = server_time - (net.now() - rtt_s * 0.5);
                    net.clock_offsets_s.push(offset);
                    while net.clock_offsets_s.len() > 5 {
                        net.clock_offsets_s.remove(0);
                    }
                }
            }
            ServerMsg::Reliable(ev) => match ev {
                ReliableServerEvent::HitConfirm {
                    seq,
                    damage,
                    killed,
                    ammo_left,
                } => {
                    // Authoritative ammo remaining after this hit: sync
                    // both the active weapon and its per-weapon cache.
                    local.hitmarker_timer = HITMARKER_S;
                    local.tentative_hitmarker = false;
                    local.ammo = ammo_left;
                    local.last_hit_killed = killed;
                    local.last_hit_damage = damage;
                    if killed {
                        local.kills = local.kills.saturating_add(1);
                    }
                    let wid = local.weapon.id.clone();
                    local.ammo_by_weapon.insert(wid, ammo_left);
                    audio_q.push_event(if killed {
                        SfxEvent::KillConfirm
                    } else {
                        SfxEvent::HitMarker
                    });
                    // Per-weapon hit-pop scale (sniper/shotgun/LMG pop larger
                    // with faster sparks, SMG smaller/softer).
                    vfx_q.hit_pop_for(killed, &local.weapon.id);
                    eprintln!("client: HitConfirm seq={seq} dmg={damage:.0} killed={killed}");
                }
                ReliableServerEvent::LobbyUpdate {
                    ready,
                    total,
                    state,
                } => {
                    let prev_state = local.lobby_state;
                    menu.lobby_ready_count = ready.len() as u32;
                    menu.lobby_total = total as u32;
                    menu.lobby_state = state;
                    local.lobby_ready = ready;
                    local.lobby_total = total;
                    local.lobby_state = state;
                    if lobby_countdown_started(prev_state, state) {
                        audio_q.push_event(SfxEvent::Countdown);
                    }
                    eprintln!(
                        "client: LobbyUpdate ready={} total={total} state={state}",
                        local.lobby_ready.len()
                    );
                }
                ReliableServerEvent::MatchStart { seed } => {
                    local.match_seed = seed;
                    // New match: reset the HUD per-match counters.
                    local.kills = 0;
                    local.placement_est = None;
                    local.match_winner = None;
                    local.zone_radius = world.cfg.zone_start_radius;
                    eprintln!("client: MatchStart seed={seed}");
                }
                ReliableServerEvent::RemoteShot {
                    origin_cm,
                    dir_milli,
                    weapon_id,
                    ..
                } => {
                    let origin = Vec3::new(
                        dequantize_cm(origin_cm[0]),
                        dequantize_cm(origin_cm[1]),
                        dequantize_cm(origin_cm[2]),
                    );
                    let dir = Vec3::new(
                        dir_milli[0] as f32 / 1000.0,
                        dir_milli[1] as f32 / 1000.0,
                        dir_milli[2] as f32 / 1000.0,
                    )
                    .normalize_or_zero();
                    if dir != Vec3::ZERO {
                        let range = local
                            .weapon_catalog
                            .iter()
                            .find(|w| w.id.as_str() == weapon_id.as_str())
                            .map(|w| w.range_m)
                            .unwrap_or(200.0);
                        let world_hit = world.grid.raycast(origin, dir, range);
                        let end = world_hit
                            .map(|h| origin + dir * h.dist)
                            .unwrap_or(origin + dir * range);
                        let width_scale = tracer_width_scale(&weapon_id);
                        let life_scale = tracer_life_scale(&weapon_id);
                        local.pending_tracers.push((
                            origin + dir * 0.6,
                            end,
                            width_scale,
                            life_scale,
                        ));
                        let dist_to_me = origin.distance(local.state.pos);
                        audio_q.push(AudioCue::at(
                            SfxEvent::WeaponFire {
                                weapon: WeaponKind::from_weapon_id(&weapon_id),
                                far: dist_to_me > 30.0,
                            },
                            origin,
                        ));
                        // Whiz-by: the shot's segment passes within 1.6 m
                        // of my eye and continues past me (a hit would
                        // have ended the segment at my hitbox instead).
                        let eye = local.state.eye_pos();
                        let seg = end - origin;
                        let len2 = seg.length_squared();
                        if len2 > 1e-6 {
                            let t = ((eye - origin).dot(seg) / len2).clamp(0.0, 1.0);
                            let closest = origin + seg * t;
                            if t > 0.0 && t < 1.0 && closest.distance(eye) < 1.6 {
                                audio_q.push(AudioCue::at(SfxEvent::BulletWhiz, closest));
                            }
                        }
                        if end.distance(origin) < range {
                            vfx_q.impact_burst(end, false);
                        }
                        if let Some(hit) = world_hit {
                            vfx_q.impact_decal(hit.point, hit.normal);
                        }
                    }
                }
                ReliableServerEvent::AmmoUpdate {
                    ammo_left,
                    reloading,
                } => {
                    local.ammo = ammo_left;
                    let wid = local.weapon.id.clone();
                    local.ammo_by_weapon.insert(wid, ammo_left);
                    if reloading {
                        if local.reloading <= 0.0 {
                            local.reloading = local.weapon.reload_s;
                        }
                    } else {
                        local.reloading = 0.0;
                    }
                }
                ReliableServerEvent::HitRetract { seq } => {
                    if local.tentative_hitmarker {
                        local.hitmarker_timer = 0.0;
                    }
                    local.tentative_hitmarker = false;
                    eprintln!("client: HitRetract seq={seq}");
                }
                ReliableServerEvent::GrappleConfirm { anchor } => {
                    local.state.grapple.phase = GrapplePhase::Attached;
                    local.state.grapple.anchor = anchor;
                    audio_q.push_event(SfxEvent::GrappleAttach);
                    vfx_q.grapple_spark(anchor);
                }
                ReliableServerEvent::GrappleReject => {
                    local.grapple_rejected_timer = 0.6;
                    local.state.grapple.phase = GrapplePhase::Cooldown;
                    local.state.grapple.cooldown_timer = world.cfg.grapple_cooldown;
                }
                ReliableServerEvent::Death { cause } => {
                    if local.death_cause.is_none() {
                        vfx_q.death_puff(local.state.pos + Vec3::new(0.0, 0.9, 0.0));
                    }
                    audio_q.push_event(SfxEvent::Death);
                    // Placement estimate: snapshot-alive remotes + self,
                    // labelled approximate in the UI (20 Hz snapshots).
                    local.placement_est =
                        Some(remotes.health.values().filter(|h| **h > 0).count() as u32 + 1);
                    local.state.alive = false;
                    local.state.vel = Vec3::ZERO;
                    local.death_cause = Some(cause);
                }
                ReliableServerEvent::Resync { pos_cm } => {
                    local.state.pos = Vec3::new(
                        dequantize_cm(pos_cm[0]),
                        dequantize_cm(pos_cm[1]),
                        dequantize_cm(pos_cm[2]),
                    );
                    local.state.vel = Vec3::ZERO;
                    local.pending.entries.clear();
                    local.visual_offset = Vec3::ZERO;
                    local.need_snap = false;
                }
                ReliableServerEvent::MatchEnd { winner_id } => {
                    local.match_winner = Some(winner_id);
                    if net.player_id == Some(winner_id) {
                        local.placement_est = Some(1);
                    }
                    audio_q.push_event(if match_end_is_victory(net.player_id, winner_id) {
                        SfxEvent::VictoryStinger
                    } else {
                        SfxEvent::DefeatStinger
                    });
                    eprintln!("client: MatchEnd winner={winner_id}");
                    // Back to the main menu for the next Play/Ready cycle.
                    menu.screen = MenuScreen::Main;
                    menu.play_pressed = false;
                    menu.ready_sent = false;
                    menu.lobby_state = 3;
                }
                ReliableServerEvent::ZoneWarning { new_radius } => {
                    local.zone_radius = new_radius;
                    audio_q.push_event(SfxEvent::ZoneWarning);
                    eprintln!("client: ZoneWarning radius={new_radius:.1}");
                }
                ReliableServerEvent::ShopResult {
                    skin_id,
                    ok,
                    reason,
                } => {
                    // No balance field in the protocol; a failed purchase
                    // reason ("insufficient funds: have N, need M") is the
                    // only server-revealed balance. Parse-digits only.
                    if let Some(have) = reason.split("have ").nth(1)
                        && let Ok(b) = have
                            .trim_start_matches(|c: char| c.is_whitespace())
                            .split(|c: char| !c.is_ascii_digit())
                            .next()
                            .unwrap_or("")
                            .parse::<u64>()
                    {
                        local.token_balance = Some(b);
                    }
                    audio_q.push_event(if ok {
                        SfxEvent::PurchaseSuccess
                    } else {
                        SfxEvent::PurchaseFail
                    });
                    eprintln!("client: ShopResult {skin_id} ok={ok} ({reason})");
                }
                ReliableServerEvent::WeaponState {
                    equipped,
                    previous,
                    slots,
                } => {
                    // Authoritative inventory: overrides optimistic switch.
                    // Dead-state syncs update inventory silently (no Equip
                    // cue while dead); alive syncs play the cue as before.
                    let equip_changed =
                        equip_audio_cue(&local.weapon.id, &equipped, local.state.alive);
                    local.apply_weapon_state(&equipped, &previous, &slots);
                    if equip_changed {
                        audio_q.push_event(SfxEvent::Equip);
                    }
                    eprintln!(
                        "client: WeaponState equipped={equipped} previous={previous} slots={}",
                        slots.len()
                    );
                }
                ReliableServerEvent::LootSpawn { items } => {
                    local.loot_items = items;
                    eprintln!("client: LootSpawn {} items", local.loot_items.len());
                }
                ReliableServerEvent::LootDespawn { loot_id } => {
                    // Pickup crate vanishes this frame: burst a small sparkle
                    // + dust at its hover anchor before removing it, reusing
                    // the pooled GrappleSpark/DustPuff events (no new slots
                    // or materials). Remote pickups included, since every
                    // client receives LootDespawn.
                    if let Some(item) = local.loot_items.iter().find(|i| i.loot_id == loot_id) {
                        let pos = loot_vanish_pos(item.pos_cm);
                        vfx_q.grapple_spark(pos);
                        vfx_q.dust_puff(pos, 3);
                        // Spatial loot-drop cue at the same vanish anchor
                        // (the crate's hover point) so local and remote
                        // pickups are heard coming from where the crate
                        // was, with distance attenuation/occlusion.
                        audio_q.push(AudioCue::at(SfxEvent::LootDrop, pos));
                    }
                    local.loot_items.retain(|i| i.loot_id != loot_id);
                }
                ReliableServerEvent::LootPickupResult {
                    loot_id,
                    ok,
                    reason,
                } => {
                    // Local pickup confirmation pluck, played only when the
                    // server accepts the pickup. Loot items are weapons and
                    // carry no rarity in the protocol, so use the neutral
                    // Common pluck variant.
                    if ok {
                        audio_q.push_event(SfxEvent::Pickup {
                            rarity: shared::data::Rarity::Common,
                        });
                        // LootPickupResult is sent before LootDespawn, so on
                        // success the picked item is normally still known
                        // here: resolve its display name and bump the
                        // monotonic counter the HUD observes (hud.rs pushes
                        // one cyan "Picked up ..." feed row per bump).
                        let weapon_id = local
                            .loot_items
                            .iter()
                            .find(|i| i.loot_id == loot_id)
                            .map(|i| i.weapon_id.clone());
                        if let Some(weapon_id) = weapon_id {
                            local.pickup_notice_name =
                                pickup_display_name(&local.weapon_catalog, &weapon_id);
                            local.pickup_notice = local.pickup_notice.wrapping_add(1);
                        }
                    }
                    eprintln!("client: LootPickupResult loot={loot_id} ok={ok} ({reason})");
                }
            },
        }
    }
}

/// One-shot lobby Ready: Play in menu.rs sets `play_pressed` (and clears
/// `ready_sent`); send exactly one reliable Ready per Play press. The
/// server's LobbyUpdate reply fills in the counts (handled in `net_recv`).
fn menu_ready_tick(mut menu: ResMut<MenuState>, mut net: ResMut<NetClient>) {
    // BR_AUTO_READY=1 (smoke tests): behave as if Play was clicked, so a
    // headless client joins the lobby ready queue without UI input.
    static AUTO_READY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let auto = *AUTO_READY.get_or_init(|| std::env::var("BR_AUTO_READY").is_ok());
    if auto {
        menu.play_pressed = true;
    }
    if menu.play_pressed && !menu.ready_sent {
        net.send(&ClientMsg::Reliable(ReliableClientEvent::Ready));
        menu.ready_sent = true;
    }
}

fn net_stats_tick(time: Res<Time>, mut net: ResMut<NetClient>, mut local: ResMut<LocalPlayer>) {
    let dt = time.delta_secs();
    net.ping_timer += dt;
    if net.ping_timer >= 2.0 {
        net.ping_timer = 0.0;
        let ping_t = net.now();
        net.send(&ClientMsg::Ping { t: ping_t });
    }
    net.window_timer += dt;
    if net.window_timer >= 1.0 {
        let w = net.window_timer;
        net.bandwidth_kb_s = (net.bytes_in_window + net.bytes_out_window) as f32 / 1024.0 / w;
        net.bytes_in_window = 0;
        net.bytes_out_window = 0;
        // Crude honest estimate: share of all inputs ever sent that are
        // not yet acked. Labelled "loss est" in HUD, not a true loss rate.
        net.loss_est_pct = if net.sent_inputs > 0 {
            let unacked = net
                .sent_inputs
                .saturating_sub(net.acked_seq_high as u64 + 1);
            (unacked as f32 / net.sent_inputs as f32 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        local.corrections_per_sec = local.corrections_window as f32 / w;
        local.corrections_window = 0;
        net.window_timer = 0.0;
    }
}

// ---------------------------------------------------------------------------
// Remote players
// ---------------------------------------------------------------------------

fn spawn_remote(commands: &mut Commands, assets: &RemoteAssets, id: u16) -> Option<RemoteVisual> {
    // Downloaded GLB characters preferred (rigid nodes root/torso/head/
    // arms/legs in the file; procedural whole-body bob via root transform
    // in update_remotes). Limb swing targets are invisible anchor
    // entities kept so the existing animation code paths stay harmless.
    if let Some(scene) = assets
        .characters
        .get(id as usize % assets.characters.len().max(1))
        .filter(|_| !assets.characters.is_empty())
    {
        let root = commands
            .spawn((
                scene.clone(),
                Transform::from_xyz(0.0, -100.0, 0.0).with_scale(Vec3::splat(0.9)),
                Visibility::Inherited,
                Name::new(format!("Remote{id}")),
            ))
            .id();
        let anchor = |commands: &mut Commands| {
            commands
                .spawn((Transform::default(), ChildOf(root), Visibility::Hidden))
                .id()
        };
        let leg_l = anchor(commands);
        let leg_r = anchor(commands);
        let arm_l = anchor(commands);
        let arm_r = anchor(commands);
        return Some(RemoteVisual {
            root,
            leg_l,
            leg_r,
            arm_l,
            arm_r,
        });
    }
    let root = commands
        .spawn((
            Transform::from_xyz(0.0, -100.0, 0.0),
            Visibility::Inherited,
            Name::new(format!("Remote{id}")),
        ))
        .id();
    let part = |commands: &mut Commands,
                mesh: &Handle<Mesh>,
                mat: Handle<StandardMaterial>,
                xyz: Vec3,
                name: &str|
     -> Entity {
        commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_xyz(xyz.x, xyz.y, xyz.z),
                ChildOf(root),
                Name::new(name.to_string()),
            ))
            .id()
    };
    let leg_l = part(
        commands,
        assets.leg.as_ref()?,
        assets.mat(2),
        Vec3::new(-0.15, 0.375, 0.0),
        "LegL",
    );
    let leg_r = part(
        commands,
        assets.leg.as_ref()?,
        assets.mat(2),
        Vec3::new(0.15, 0.375, 0.0),
        "LegR",
    );
    let torso = part(
        commands,
        assets.torso.as_ref()?,
        assets.mat(id as usize + 1),
        Vec3::new(0.0, 1.10, 0.0),
        "Torso",
    );
    let arm_l = part(
        commands,
        assets.arm.as_ref()?,
        assets.mat(id as usize + 1),
        Vec3::new(-0.42, 1.08, 0.0),
        "ArmL",
    );
    let arm_r = part(
        commands,
        assets.arm.as_ref()?,
        assets.mat(id as usize + 1),
        Vec3::new(0.42, 1.08, 0.0),
        "ArmR",
    );
    let _head = part(
        commands,
        assets.head.as_ref()?,
        assets.mat(0),
        Vec3::new(0.0, 1.66, 0.0),
        "Head",
    );
    let _ = torso;
    Some(RemoteVisual {
        root,
        leg_l,
        leg_r,
        arm_l,
        arm_r,
    })
}

#[allow(clippy::too_many_arguments)] // Bevy system params (ECS-injected; grouping needs a SystemParam refactor)
fn update_remotes(
    mut commands: Commands,
    time: Res<Time>,
    net: Res<NetClient>,
    world: Res<LocalWorld>,
    mut audio_q: ResMut<AudioEventQueue>,
    mut remotes: ResMut<RemotePlayers>,
    mut vfx_q: ResMut<crate::vfx::VfxQueue>,
    mut transforms: Query<&mut Transform>,
    mut visibility: Query<&mut Visibility>,
) {
    let now = net.now();
    let render_t = net.server_now_estimate();
    let ids: Vec<u16> = remotes.entities.keys().copied().collect();
    for id in ids {
        let Some(vis) = remotes.entities.get(&id).copied() else {
            continue;
        };
        let stale = now - remotes.last_seen.get(&id).copied().unwrap_or(now) > REMOTE_DESPAWN_S;
        if stale {
            commands.entity(vis.root).despawn();
            remotes.entities.remove(&id);
            remotes.buffers.remove(&id);
            remotes.yaw.remove(&id);
            remotes.health.remove(&id);
            remotes.shield.remove(&id);
            remotes.last_seen.remove(&id);
            remotes.step_scheds.remove(&id);
            remotes.grounded.remove(&id);
            remotes.prev_vy.remove(&id);
            continue;
        }
        let Some(buf) = remotes.buffers.get(&id) else {
            continue;
        };
        let Some(pos) = buf.sample_at(render_t, INTERP_DELAY_S) else {
            continue;
        };
        // Velocity for facing/anim: last sample velocity.
        let vel = buf.samples.last().map(|s| s.2).unwrap_or(Vec3::ZERO);
        // Remote footsteps derived locally from replicated state (plan
        // AUDIO network rules), aligned to the interpolated position.
        let grounded = vel.y.abs() < 1.0;
        let sprint = footstep_sprinting(Vec3::new(vel.x, 0.0, vel.z).length());
        {
            let sched = remotes.step_scheds.entry(id).or_default();
            if let Some(cue) = sched.update(
                pos,
                vel,
                grounded,
                surface_at(&world.grid, pos),
                sprint,
                (time.elapsed_secs() * 60.0) as u64,
            ) {
                audio_q.push(cue.with_priority(crate::audio::Priority::Low));
                // Reuse the scheduler's stride event instead of adding a
                // second timer: the puff lands on the exact contact frame
                // and stays in sync with the footstep sound. Sprint strides
                // kick up both more and slightly larger cubes than walking.
                vfx_q.dust_puff_scaled(
                    pos + Vec3::Y * 0.05,
                    footstep_dust_count(sprint),
                    footstep_dust_scale(sprint),
                );
            }
        }
        // Remote landing: airborne -> grounded edge. prev_vy is the last
        // frame's replicated vertical speed, i.e. the descent speed just
        // before contact (same source semantics as local.prev_vy), driving
        // both the dust count and the fall-speed-scaled puff size through
        // the eased smoothstep ramp (`landing_dust_scale_eased`), matching
        // the local landing dust curve.
        let was_grounded = remotes.grounded.get(&id).copied().unwrap_or(false);
        if !was_grounded && grounded {
            let prev_vy = remotes.prev_vy.get(&id).copied().unwrap_or(0.0);
            let count = landing_dust_count(prev_vy);
            if count > 0 {
                vfx_q.dust_puff_scaled(
                    pos + Vec3::Y * 0.05,
                    count,
                    landing_dust_scale_eased(prev_vy),
                );
            }
        }
        remotes.grounded.insert(id, grounded);
        remotes.prev_vy.insert(id, vel.y);
        let hspeed = Vec3::new(vel.x, 0.0, vel.z).length();
        let yaw = if hspeed > 0.1 {
            vel.x.atan2(vel.z) + std::f32::consts::PI
            // Face velocity: fwd=(-sin,-cos) aligned with (vx,vz).
            // atan2(-vx,-vz) == atan2(vx,vz)+PI (mod 2PI), wrapped below.
        } else {
            remotes.yaw.get(&id).copied().unwrap_or(0.0)
        };
        let yaw = wrap_yaw(yaw);
        if hspeed > 0.1 {
            remotes.yaw.insert(id, yaw);
        }
        if let Ok(mut tf) = transforms.get_mut(vis.root) {
            tf.translation = pos;
            tf.rotation = Quat::from_euler(EulerRot::YXZ, yaw, 0.0, 0.0);
        }
        let dead = remotes.health.get(&id).copied().unwrap_or(1) == 0;
        let was_visible = visibility
            .get(vis.root)
            .map(|v| *v != Visibility::Hidden)
            .unwrap_or(true);
        if let Ok(mut v) = visibility.get_mut(vis.root) {
            *v = if dead {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
        if dead && was_visible {
            vfx_q.death_puff(pos + Vec3::new(0.0, 0.9, 0.0));
        }
        // Procedural limb swing scaled by speed (parts rotate about centre;
        // pivot-perfect voxel animation is a polish item).
        let swing =
            (time.elapsed_secs() * 9.0 + id as f32).sin() * (hspeed / 7.0).clamp(0.0, 1.0) * 0.6;
        let set_rot = |transforms: &mut Query<&mut Transform>, e: Entity, rx: f32| {
            if let Ok(mut tf) = transforms.get_mut(e) {
                tf.rotation =
                    Quat::from_euler(EulerRot::YXZ, 0.0, 0.0, 0.0) * Quat::from_rotation_x(rx);
            }
        };
        set_rot(&mut transforms, vis.leg_l, swing);
        set_rot(&mut transforms, vis.leg_r, -swing);
        set_rot(&mut transforms, vis.arm_l, -swing * 0.8);
        set_rot(&mut transforms, vis.arm_r, swing * 0.8);
    }
}

// ---------------------------------------------------------------------------
// Camera: pointer lock, mouse/gamepad look, eye follows predicted state
// ---------------------------------------------------------------------------

/// Target world FOV for a given horizontal speed: the base FOV at or
/// below walk speed, a smoothstep ramp up to `base_fov +
/// SPRINT_FOV_KICK_RAD` at sprint speed, capped there (slide boosts
/// above sprint do not widen the view further). Non-finite or
/// degenerate speed configs fall back to the base FOV. Per-weapon kick
/// depth is provided by [`speed_fov_for`].
fn speed_fov(base_fov: f32, hspeed: f32, walk_speed: f32, sprint_speed: f32) -> f32 {
    if !hspeed.is_finite() || !walk_speed.is_finite() || !sprint_speed.is_finite() {
        return base_fov;
    }
    let span = sprint_speed - walk_speed;
    if span <= 0.0 {
        return base_fov;
    }
    let t = ((hspeed - walk_speed) / span).clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    base_fov + SPRINT_FOV_KICK_RAD * s
}

/// Per-weapon speed-FOV kick amplitude multiplier: sniper 1.15, lmg 1.1,
/// shotgun 1.05, smg 0.85, rifle and unknown/empty ids 1.0. Heavy weapons
/// widen the sprint speed-FOV kick a touch more while the SMG widens less.
/// Always finite and positive, bounded [0.8, 1.3]. Pure.
pub fn fov_kick_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.15,
        "lmg" => 1.1,
        "shotgun" => 1.05,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon target world FOV for `weapon_id`: delegates exactly to
/// [`speed_fov`] when `fov_kick_scale(weapon_id) == 1.0`
/// (rifle/unknown/empty); otherwise the same guards (non-finite speed config
/// -> base_fov; sprint_speed <= walk_speed -> base_fov), smoothstep ramp
/// `s` and cap as [`speed_fov`], returning `base_fov + SPRINT_FOV_KICK_RAD *
/// fov_kick_scale(weapon_id) * s`. Finite whenever `speed_fov` is. Pure.
pub fn speed_fov_for(
    base_fov: f32,
    hspeed: f32,
    walk_speed: f32,
    sprint_speed: f32,
    weapon_id: &str,
) -> f32 {
    if fov_kick_scale(weapon_id) == 1.0 {
        return speed_fov(base_fov, hspeed, walk_speed, sprint_speed);
    }
    if !hspeed.is_finite() || !walk_speed.is_finite() || !sprint_speed.is_finite() {
        return base_fov;
    }
    let span = sprint_speed - walk_speed;
    if span <= 0.0 {
        return base_fov;
    }
    let t = ((hspeed - walk_speed) / span).clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    base_fov + SPRINT_FOV_KICK_RAD * fov_kick_scale(weapon_id) * s
}

/// Subtle recoil FOV punch (radians) for the raw [`LocalPlayer::recoil`]
/// weight: non-finite `recoil` -> `0.0`; otherwise
/// [`viewmodel_recoil_weight_eased`]`(recoil) * FOV_RECOIL_KICK_RAD`, so the
/// pulse eases in and out with zero slope at rest and at full weight while
/// the linear excess above 1.0 preserves heavy-weapon peak amplitudes
/// (`0.0` -> `0.0`, `0.25` -> `0.0009375`, `0.5` -> `0.003`, `0.75` ->
/// `0.0050625`, `1.0` -> `0.006`, `1.25` -> `0.0075`, `1.35` -> `0.0081`,
/// clamped at `1.5` -> `0.009`). Added on top of [`speed_fov_for`] in
/// `update_camera`. Bounded `0.0..=0.009`, non-decreasing, finite and
/// deterministic. Pure.
pub fn fov_recoil_kick(recoil: f32) -> f32 {
    if !recoil.is_finite() {
        return 0.0;
    }
    viewmodel_recoil_weight_eased(recoil) * FOV_RECOIL_KICK_RAD
}

/// Speed fed into [`speed_fov`]: while the grapple is attached
/// (`attached == true`) and both inputs are finite, returns the total 3D
/// speed `sqrt(hspeed^2 + vertical_speed^2)` (falling back to `hspeed` if
/// the squared sum overflows to a non-finite value); otherwise returns
/// `hspeed` unchanged, so normal walk/sprint/jump FOV behaviour and
/// non-finite-input guards in `speed_fov` are preserved. Pure.
pub fn fov_speed_with_grapple(hspeed: f32, vertical_speed: f32, attached: bool) -> f32 {
    if !attached {
        return hspeed;
    }
    if !hspeed.is_finite() || !vertical_speed.is_finite() {
        return hspeed;
    }
    let speed = (hspeed * hspeed + vertical_speed * vertical_speed).sqrt();
    if speed.is_finite() { speed } else { hspeed }
}

/// User-configured base world FOV in radians: non-finite falls back to
/// [`WORLD_FOV_RAD`] (75°), finite values clamp to 60..=110°. The
/// sprint kick in [`speed_fov`] is added on top of this base.
fn user_base_fov(setting_deg: f32) -> f32 {
    if !setting_deg.is_finite() {
        return WORLD_FOV_RAD;
    }
    setting_deg
        .clamp(
            crate::menu::WORLD_FOV_MIN_DEG,
            crate::menu::WORLD_FOV_MAX_DEG,
        )
        .to_radians()
}

/// One frame of FOV smoothing: step `current` toward `target` with a
/// frame-rate-independent factor, never overshooting. `dt <= 0` is a
/// no-op; a non-finite `current` snaps to the target so a bad value
/// cannot stick, while a non-finite target or `dt` leaves a finite
/// `current` unchanged.
fn fov_step(current: f32, target: f32, dt: f32) -> f32 {
    if !current.is_finite() {
        return target;
    }
    if !target.is_finite() || !dt.is_finite() || dt <= 0.0 {
        return current;
    }
    let k = (dt * FOV_RESPONSE_PER_S).clamp(0.0, 1.0);
    current + (target - current) * k
}

/// Per-weapon world-camera FOV smoothing response multiplier: sniper 0.85,
/// shotgun 0.9, lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy
/// weapons widen and settle the speed FOV a little slower while the SMG
/// snaps quicker, mirroring `viewmodel_sprint_response_scale`,
/// `slide_tilt_response_scale` and `viewmodel_air_lag_response_scale`.
/// Always finite and positive, bounded [0.8, 1.3]. Pure.
pub fn fov_response_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon FOV smoothing step: scales positive finite `dt` by
/// [`fov_response_scale`]`(weapon_id)` and delegates to [`fov_step`],
/// preserving every guard of `fov_step` (non-finite current snaps to the
/// target, non-finite target or non-finite/non-positive dt leaves a finite
/// current unchanged) while easing at `FOV_RESPONSE_PER_S *
/// fov_response_scale(weapon_id)` per second. Rifle and unknown/empty ids
/// reproduce [`fov_step`] exactly. Finite and deterministic. Pure.
pub fn fov_step_for(current: f32, target: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * fov_response_scale(weapon_id)
    } else {
        dt
    };
    fov_step(current, target, scaled_dt)
}

// ---------------------------------------------------------------------------
// Camera recoil punch: firing a shot kicks the view briefly up + tiny roll
// ---------------------------------------------------------------------------

/// Peak upward camera pitch kick (radians, ~0.8 deg) at punch weight 1.0.
/// Small on purpose: it reads as a punchy muzzle kick without throwing the
/// aim off target while holding the trigger.
const CAM_PUNCH_PITCH_RAD: f32 = 0.014;
/// Peak camera roll kick about the view axis (radians, ~0.34 deg) at punch
/// weight 1.0: a slight sideways cant that sells the shot without being
/// disorienting.
const CAM_PUNCH_ROLL_RAD: f32 = 0.006;
/// Linear decay rate (punch weight per second) of [`LocalPlayer::cam_punch`]:
/// a full 1.0 punch settles back to 0.0 in ~133 ms.
const CAM_PUNCH_DECAY_PER_S: f32 = 7.5;

/// Camera pitch kick (radians) for a punch weight: clamp `punch` to
/// `0.0..=1.0` (non-finite -> `0.0`) and scale by [`CAM_PUNCH_PITCH_RAD`].
/// Returns exactly `0.0` at punch 0.0 so the resting camera is unchanged.
/// Legacy linear mapping kept unchanged for compatibility and tests; the
/// runtime passes display weights eased through [`cam_punch_weight_eased`].
fn camera_punch_pitch(punch: f32) -> f32 {
    if !punch.is_finite() {
        return 0.0;
    }
    punch.clamp(0.0, 1.0) * CAM_PUNCH_PITCH_RAD
}

/// Camera roll kick (radians) for a punch weight: same clamp as
/// [`camera_punch_pitch`], scaled by [`CAM_PUNCH_ROLL_RAD`]. Legacy linear
/// mapping kept unchanged for compatibility and tests; the runtime passes
/// display weights eased through [`cam_punch_weight_eased`].
fn camera_punch_roll(punch: f32) -> f32 {
    if !punch.is_finite() {
        return 0.0;
    }
    punch.clamp(0.0, 1.0) * CAM_PUNCH_ROLL_RAD
}

/// Advance the camera punch weight by one frame of `dt` seconds: linear
/// decay at [`CAM_PUNCH_DECAY_PER_S`], clamped to `0.0..=1.0`.
///
/// A non-finite `punch` (NaN/Inf) resets to `0.0` so a bad value never
/// sticks or poisons the camera rotation. A non-finite or non-positive
/// `dt` leaves the punch unchanged (still clamped to `0.0..=1.0`), and an
/// out-of-range finite punch clamps into range instead of overshooting.
/// This is the unchanged linear raw-weight decay; the eased runtime display
/// weight is derived separately via [`cam_punch_weight_eased`].
fn punch_decay(punch: f32, dt: f32) -> f32 {
    if !punch.is_finite() {
        return 0.0;
    }
    let p = punch.clamp(0.0, 1.0);
    if !dt.is_finite() || dt <= 0.0 {
        return p;
    }
    (p - dt * CAM_PUNCH_DECAY_PER_S).max(0.0)
}

/// Per-weapon recovery rate multiplier for the camera recoil punch:
/// sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle and unknown/empty
/// ids 1.0. Heavy weapons' camera punches settle a little slower while
/// the SMG's snaps back quicker, mirroring `viewmodel_kick_recovery_scale`.
/// Always finite and positive, bounded [0.8, 1.3]. Pure.
pub fn cam_punch_recovery_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon camera punch decay: scales `dt` by
/// [`cam_punch_recovery_scale`]`(weapon_id)` and delegates to
/// [`punch_decay`], so every guard of `punch_decay` is preserved
/// (non-finite `punch` -> 0.0; clamped `0.0..=1.0`; non-finite or
/// non-positive `dt` -> clamped punch unchanged) and decay runs at
/// `CAM_PUNCH_DECAY_PER_S * cam_punch_recovery_scale(weapon_id)` per
/// second, floored at 0.0. Finite and deterministic. Pure. Legacy linear
/// raw-weight decay kept unchanged for compatibility and tests; the runtime
/// maps the display weight through [`cam_punch_weight_eased`].
pub fn cam_punch_decay(punch: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * cam_punch_recovery_scale(weapon_id)
    } else {
        dt
    };
    punch_decay(punch, scaled_dt)
}

/// Display-time cubic smoothstep easing for the camera recoil punch weight:
/// non-finite `punch` -> `0.0`; otherwise `p = punch.clamp(0.0, 1.0)` and
/// `p * p * (3.0 - 2.0 * p)`. Guards, endpoints and midpoint are preserved
/// (`0.0` -> `0.0`, `0.5` -> `0.5`, `1.0` -> `1.0`), with zero slope at rest
/// and full weight so the kick snaps in softly and settles softly; a quarter
/// weight eases to `0.15625` and three quarters to `0.84375`. The raw
/// [`LocalPlayer::cam_punch`] weight still decays linearly per frame via
/// [`cam_punch_decay`] / [`punch_decay`]; the runtime maps only the display
/// weight through this helper before [`camera_punch_pitch`] /
/// [`camera_punch_roll`]. Bounded `0.0..=1.0`, non-decreasing, finite and
/// deterministic. Pure.
pub fn cam_punch_weight_eased(punch: f32) -> f32 {
    if !punch.is_finite() {
        return 0.0;
    }
    let p = punch.clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

// ---------------------------------------------------------------------------
// Camera hit flinch: taking health damage kicks the view briefly down + roll
// ---------------------------------------------------------------------------

/// Peak downward camera pitch kick (radians, ~0.69 deg) at flinch weight 1.0.
/// Applied as a negative pitch offset so it reads as a physical jolt on health
/// damage without throwing the aim far off target.
pub const HIT_FLINCH_PITCH_RAD: f32 = 0.012;
/// Peak camera roll cant about the view axis (radians, ~0.46 deg) at flinch
/// weight 1.0: a tiny sideways kick that sells the hit without disorienting.
pub const HIT_FLINCH_ROLL_RAD: f32 = 0.008;
/// Linear decay rate (flinch weight per second) of [`LocalPlayer::hit_flinch`]:
/// a full 1.0 flinch settles back to 0.0 in ~167 ms at the base rate. The
/// rate is scaled per weapon by [`hit_flinch_recovery_scale`] through
/// [`hit_flinch_decay_for`] (base 6.0/s for rifle/unknown/empty ids).
pub const HIT_FLINCH_DECAY_PER_S: f32 = 6.0;
/// Minimum hit-flinch weight for any authoritative health drop: even a
/// small chip hit gives a readable 0.35 kick. Shared endpoint of both the
/// legacy linear [`hit_flinch_kick`] and the runtime eased
/// [`hit_flinch_kick_eased`] ramps.
pub const HIT_FLINCH_MIN_KICK: f32 = 0.35;
/// Fraction of max health lost in one authoritative health drop at which
/// the hit-flinch kick weight reaches its full 1.0; bigger drops clamp.
/// Endpoint shared by the legacy linear [`hit_flinch_kick`] and the runtime
/// eased [`hit_flinch_kick_eased`].
pub const HIT_FLINCH_FULL_FRAC: f32 = 0.25;

/// Camera pitch kick (radians) for a hit flinch weight: clamp `flinch` to
/// `0.0..=1.0` (non-finite -> `0.0`) and scale by [`HIT_FLINCH_PITCH_RAD`],
/// negated so positive flinch pitches the view downward. Returns exactly
/// `0.0` at flinch 0.0 so the resting camera is unchanged. Legacy linear
/// mapping kept unchanged for compatibility and tests; the runtime passes
/// display weights eased through [`hit_flinch_weight_eased`].
pub fn hit_flinch_pitch(flinch: f32) -> f32 {
    if !flinch.is_finite() {
        return 0.0;
    }
    -flinch.clamp(0.0, 1.0) * HIT_FLINCH_PITCH_RAD
}

/// Camera roll kick (radians) for a hit flinch weight: same clamp as
/// [`hit_flinch_pitch`], scaled by [`HIT_FLINCH_ROLL_RAD`]. Returns exactly
/// `0.0` at flinch 0.0. Legacy linear mapping kept unchanged for
/// compatibility and tests; the runtime passes display weights eased through
/// [`hit_flinch_weight_eased`].
pub fn hit_flinch_roll(flinch: f32) -> f32 {
    if !flinch.is_finite() {
        return 0.0;
    }
    flinch.clamp(0.0, 1.0) * HIT_FLINCH_ROLL_RAD
}

/// Advance the hit flinch weight by one frame of `dt` seconds: linear decay
/// at [`HIT_FLINCH_DECAY_PER_S`], clamped to `0.0..=1.0`.
///
/// Mirrors [`punch_decay`]: a non-finite `flinch` (NaN/Inf) resets to `0.0`
/// so a bad value never sticks or poisons the camera rotation. A non-finite
/// or non-positive `dt` leaves the flinch unchanged (still clamped to
/// `0.0..=1.0`), and an out-of-range finite flinch clamps into range instead
/// of overshooting. This is the unchanged linear raw-weight decay; the eased
/// runtime display weight is derived separately via
/// [`hit_flinch_weight_eased`].
pub fn hit_flinch_decay(flinch: f32, dt: f32) -> f32 {
    if !flinch.is_finite() {
        return 0.0;
    }
    let f = flinch.clamp(0.0, 1.0);
    if !dt.is_finite() || dt <= 0.0 {
        return f;
    }
    (f - dt * HIT_FLINCH_DECAY_PER_S).max(0.0)
}

/// Per-weapon hit-flinch recovery rate multiplier: sniper 0.85, shotgun 0.9,
/// lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy weapons take a
/// touch longer to settle from a hit flinch while the SMG recovers quicker,
/// mirroring `viewmodel_kick_recovery_scale`, `cam_punch_recovery_scale` and
/// `dry_fire_recovery_scale`. Always finite and positive, bounded [0.8, 1.3].
/// Pure.
pub fn hit_flinch_recovery_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon hit-flinch decay step: scales positive finite `dt` by
/// [`hit_flinch_recovery_scale`]`(weapon_id)` and delegates to
/// [`hit_flinch_decay`], preserving every guard of `hit_flinch_decay`
/// (non-finite flinch resets to 0.0, non-finite or non-positive dt holds the
/// clamped flinch, finite flinch clamps to 0.0..=1.0) while decaying linearly
/// at `HIT_FLINCH_DECAY_PER_S * hit_flinch_recovery_scale(weapon_id)` per
/// second. Rifle and unknown/empty ids reproduce [`hit_flinch_decay`]
/// exactly. Finite and deterministic. Pure. Legacy linear raw-weight decay
/// kept unchanged for compatibility and tests; the runtime maps the display
/// weight through [`hit_flinch_weight_eased`].
pub fn hit_flinch_decay_for(flinch: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * hit_flinch_recovery_scale(weapon_id)
    } else {
        dt
    };
    hit_flinch_decay(flinch, scaled_dt)
}

/// Display-time cubic smoothstep easing for the hit flinch weight: non-finite
/// `flinch` -> `0.0`; otherwise `f = flinch.clamp(0.0, 1.0)` and
/// `f * f * (3.0 - 2.0 * f)`. Guards, endpoints and midpoint are preserved
/// (`0.0` -> `0.0`, `0.5` -> `0.5`, `1.0` -> `1.0`), with zero slope at rest
/// and full weight so the flinch kicks in softly and settles softly; a
/// quarter weight eases to `0.15625` and three quarters to `0.84375`. The raw
/// [`LocalPlayer::hit_flinch`] weight still decays linearly per frame via
/// [`hit_flinch_decay_for`] / [`hit_flinch_decay`]; the runtime maps only the
/// display weight through this helper before [`hit_flinch_pitch`] /
/// [`hit_flinch_roll`]. Bounded `0.0..=1.0`, non-decreasing, finite and
/// deterministic. Pure.
pub fn hit_flinch_weight_eased(flinch: f32) -> f32 {
    if !flinch.is_finite() {
        return 0.0;
    }
    let f = flinch.clamp(0.0, 1.0);
    f * f * (3.0 - 2.0 * f)
}

/// Hit-flinch kick weight for a single authoritative health drop from
/// `prev_hp` to `now_hp` with `max_hp`: `0.0` when there is no drop
/// (`now_hp >= prev_hp`), any input is non-finite, or `max_hp <= 0.0`;
/// otherwise the fractional loss `frac = (prev_hp - now_hp) / max_hp`
/// ramps linearly from [`HIT_FLINCH_MIN_KICK`] at zero lost to `1.0` at
/// [`HIT_FLINCH_FULL_FRAC`], clamping at `1.0` for larger hits. Always
/// finite, bounded `0.0..=1.0`, deterministic. Pure.
#[allow(dead_code)] // legacy linear impact ramp kept for compatibility and tests; runtime uses hit_flinch_kick_eased
pub fn hit_flinch_kick(prev_hp: f32, now_hp: f32, max_hp: f32) -> f32 {
    if !prev_hp.is_finite()
        || !now_hp.is_finite()
        || !max_hp.is_finite()
        || max_hp <= 0.0
        || now_hp >= prev_hp
    {
        return 0.0;
    }
    let frac = ((prev_hp - now_hp) / max_hp).max(0.0);
    let t = (frac / HIT_FLINCH_FULL_FRAC).clamp(0.0, 1.0);
    HIT_FLINCH_MIN_KICK + (1.0 - HIT_FLINCH_MIN_KICK) * t
}

/// Eased hit-flinch kick weight for a single authoritative health drop from
/// `prev_hp` to `now_hp` with `max_hp`: the runtime flinch ramp.
///
/// Same guards as [`hit_flinch_kick`] (`0.0` when there is no drop
/// (`now_hp >= prev_hp`), any input is non-finite, or `max_hp <= 0.0`);
/// otherwise the fractional loss `frac = (prev_hp - now_hp) / max_hp` is
/// normalized across `0.0..=1.0` at [`HIT_FLINCH_FULL_FRAC`] and eased with
/// the cubic smoothstep `s = t * t * (3.0 - 2.0 * t)`, returning
/// `HIT_FLINCH_MIN_KICK + (1.0 - HIT_FLINCH_MIN_KICK) * s`. Endpoints and
/// midpoint match the legacy linear ramp (0.35 minimum, 0.675 at half the
/// full fraction, 1.0 at or past [`HIT_FLINCH_FULL_FRAC`]) while small chips
/// stay closer to the minimum (0.4515625 vs 0.5125 at a quarter of the full
/// fraction) and heavy hits ramp quickly toward 1.0 (0.8984375 vs 0.8375 at
/// three quarters); zero slope at `t = 0` and `t = 1`. Always finite,
/// bounded `0.0..=1.0` (`0.0` for no drop, otherwise
/// `HIT_FLINCH_MIN_KICK..=1.0`), deterministic. Pure.
pub fn hit_flinch_kick_eased(prev_hp: f32, now_hp: f32, max_hp: f32) -> f32 {
    if !prev_hp.is_finite()
        || !now_hp.is_finite()
        || !max_hp.is_finite()
        || max_hp <= 0.0
        || now_hp >= prev_hp
    {
        return 0.0;
    }
    let frac = ((prev_hp - now_hp) / max_hp).max(0.0);
    let t = (frac / HIT_FLINCH_FULL_FRAC).clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    HIT_FLINCH_MIN_KICK + (1.0 - HIT_FLINCH_MIN_KICK) * s
}

/// Per-weapon multiplier for the viewmodel recoil kick weight applied on
/// each local shot (`LocalPlayer::recoil`), keyed by weapon id:
/// sniper 1.35 (heavy bolt-action shove), shotgun 1.25, rifle 1.0
/// baseline (also fallback for unknown/future ids), lmg 0.8, smg 0.55
/// so sustained spray stays readable. Always finite and in [0.5, 1.5].
pub fn viewmodel_kick_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.35,
        "shotgun" => 1.25,
        "lmg" => 0.8,
        "smg" => 0.55,
        _ => 1.0,
    }
}

/// Linear decay rate (kick weight per second) of [`LocalPlayer::recoil`]
/// at recovery scale 1.0: a rifle kick (1.0) settles to zero in ~200 ms.
/// Scaled per weapon by [`viewmodel_kick_recovery_scale`] through
/// [`viewmodel_kick_decay`]. The stored raw weight keeps this linear decay
/// per frame; the runtime maps only the display weight through
/// [`viewmodel_recoil_weight_eased`] in `update_viewmodel`.
pub const RECOIL_DECAY_PER_S: f32 = 5.0;

/// Per-weapon recoil recovery rate multiplier: sniper 0.85, shotgun 0.9,
/// lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy weapons'
/// kicks settle a little slower while the SMG snaps back quicker. Always
/// finite and positive, bounded [0.8, 1.3]. Pure.
pub fn viewmodel_kick_recovery_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Advance the viewmodel recoil kick weight `recoil` by one frame of `dt`
/// seconds for `weapon_id`: clamp `recoil` to `0.0..=1.5` (non-finite ->
/// 0.0); non-finite or non-positive `dt` returns the clamped weight
/// unchanged; otherwise linear decay at `RECOIL_DECAY_PER_S *
/// viewmodel_kick_recovery_scale(weapon_id)` per second, floored at 0.0.
/// Never overshoots below zero; finite and deterministic. Pure. Legacy linear
/// raw-weight decay kept unchanged for compatibility and tests; the runtime
/// maps the display weight through [`viewmodel_recoil_weight_eased`].
pub fn viewmodel_kick_decay(recoil: f32, dt: f32, weapon_id: &str) -> f32 {
    if !recoil.is_finite() {
        return 0.0;
    }
    let r = recoil.clamp(0.0, 1.5);
    if !dt.is_finite() || dt <= 0.0 {
        return r;
    }
    let rate = RECOIL_DECAY_PER_S * viewmodel_kick_recovery_scale(weapon_id);
    (r - dt * rate).max(0.0)
}

/// Display-time cubic smoothstep easing for the viewmodel recoil kick weight:
/// non-finite `recoil` -> `0.0`; otherwise `r = recoil.clamp(0.0, 1.5)`, and
/// for the sub-unit portion `r <= 1.0` returns `r * r * (3.0 - 2.0 * r)` with
/// zero slope at rest and at `1.0` (`0.0` -> `0.0`, `0.25` -> `0.15625`,
/// `0.5` -> `0.5`, `0.75` -> `0.84375`, `1.0` -> `1.0`). Above `1.0` it
/// returns `r` unchanged so the linear excess preserves the heavy-weapon peak
/// amplitudes (sniper 1.35, shotgun 1.25, clamp at 1.5). The raw
/// [`LocalPlayer::recoil`] weight still decays linearly per frame via
/// [`viewmodel_kick_decay`]; the runtime maps only the display weight through
/// this helper in `update_viewmodel` before the back/up offsets. Bounded
/// `0.0..=1.5`, non-decreasing over the whole range, finite and
/// deterministic. Pure.
pub fn viewmodel_recoil_weight_eased(recoil: f32) -> f32 {
    if !recoil.is_finite() {
        return 0.0;
    }
    let r = recoil.clamp(0.0, 1.5);
    if r <= 1.0 { r * r * (3.0 - 2.0 * r) } else { r }
}

/// Per-weapon viewmodel walk-bob amplitude multiplier: sniper 0.75
/// (heaviest, steadiest), lmg 0.85, shotgun 0.9, smg 1.15 (lightest,
/// liveliest), rifle 1.0 and fallback for unknown/empty ids. Always
/// finite and in [0.5, 1.5]. Pure.
pub fn viewmodel_bob_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.75,
        "lmg" => 0.85,
        "shotgun" => 0.9,
        "smg" => 1.15,
        _ => 1.0,
    }
}

/// Eased viewmodel walk-bob amplitude weight in `0.0..=1.0` for horizontal
/// `speed` (m/s) over the 7.0 m/s reference speed: normalize
/// `s = (speed.max(0.0) / 7.0).clamp(0.0, 1.0)` and apply the cubic
/// smoothstep `s * s * (3.0 - 2.0 * s)`. The weight fades in with zero slope
/// at rest and flattens with zero slope at full sprint speed while keeping
/// the linear curve's midpoint (`3.5 m/s -> 0.5`, quarter 0.15625 vs 0.25,
/// three-quarter 0.84375 vs 0.75). Non-finite `speed` yields `0.0`; `speed <= 0`
/// yields `0.0` and `speed >= 7.0` yields `1.0`. Always finite and bounded
/// `0.0..=1.0`, non-decreasing in `speed`; pure and deterministic.
pub fn viewmodel_bob_weight_eased(speed: f32) -> f32 {
    if !speed.is_finite() {
        return 0.0;
    }
    let s = (speed.max(0.0) / 7.0).clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

/// Horizontal and vertical viewmodel walk-bob offsets `(bob_x, bob_y)` in
/// metres for `bob_phase`, horizontal `speed` (m/s) and `weapon_id`:
/// `amt = (speed / 7.0).clamp(0.0, 1.0)` (non-finite speed -> 0.0),
/// `scale = viewmodel_bob_scale(weapon_id)`,
/// `bob_x = sin(bob_phase) * 0.008 * amt * scale`,
/// `bob_y = sin(bob_phase * 2.0) * 0.012 * amt * scale`.
/// Non-finite `bob_phase` yields `(0.0, 0.0)`. Always finite and bounded
/// (`|bob_x| <= 0.008 * 1.5`, `|bob_y| <= 0.012 * 1.5`). Legacy linear speed
/// curve kept unchanged for compatibility and tests; runtime uses
/// [`viewmodel_bob_offsets_eased`]. Pure.
#[allow(dead_code)] // legacy linear viewmodel bob curve kept for compatibility and tests; runtime uses viewmodel_bob_offsets_eased
pub fn viewmodel_bob_offsets(bob_phase: f32, speed: f32, weapon_id: &str) -> (f32, f32) {
    if !bob_phase.is_finite() {
        return (0.0, 0.0);
    }
    let speed = if speed.is_finite() {
        speed.max(0.0)
    } else {
        0.0
    };
    let amt = (speed / 7.0).clamp(0.0, 1.0);
    let scale = viewmodel_bob_scale(weapon_id);
    (
        bob_phase.sin() * 0.008 * amt * scale,
        (bob_phase * 2.0).sin() * 0.012 * amt * scale,
    )
}

/// Horizontal and vertical viewmodel walk-bob offsets `(bob_x, bob_y)` in
/// metres using the cubic smoothstep speed response: same guards and phase as
/// [`viewmodel_bob_offsets`] (non-finite `bob_phase` yields `(0.0, 0.0)`),
/// `amt = viewmodel_bob_weight_eased(speed)`, `scale = viewmodel_bob_scale(weapon_id)`,
/// `bob_x = sin(bob_phase) * 0.008 * amt * scale`,
/// `bob_y = sin(bob_phase * 2.0) * 0.012 * amt * scale`. Matches the legacy
/// linear curve at rest, at half speed and at/above 7.0 m/s; eases gentler
/// below half speed (quarter speed weight 0.15625 vs 0.25) and settles in
/// sooner above half (three-quarter weight 0.84375 vs 0.75), with zero slope
/// in speed at rest and at full sprint speed. Always finite and bounded
/// (`|bob_x| <= 0.008 * 1.5`, `|bob_y| <= 0.012 * 1.5`); pure and
/// deterministic.
pub fn viewmodel_bob_offsets_eased(bob_phase: f32, speed: f32, weapon_id: &str) -> (f32, f32) {
    if !bob_phase.is_finite() {
        return (0.0, 0.0);
    }
    let amt = viewmodel_bob_weight_eased(speed);
    let scale = viewmodel_bob_scale(weapon_id);
    (
        bob_phase.sin() * 0.008 * amt * scale,
        (bob_phase * 2.0).sin() * 0.012 * amt * scale,
    )
}

/// Per-weapon multiplier for the camera recoil punch, keyed by weapon id.
/// Heavy single-shot guns (sniper, shotgun) punch at full weight, the
/// fast-firing SMG is noticeably softer so sustained spray does not walk
/// the view up, and the LMG sits in between. Unknown/future ids fall back
/// to the rifle baseline of `1.0`. Always in `(0.0, 1.0]` because the
/// punch weight itself is clamped to `0.0..=1.0`.
fn cam_punch_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.0,
        "shotgun" => 1.0,
        "lmg" => 0.75,
        "smg" => 0.55,
        _ => 1.0,
    }
}

// ---------------------------------------------------------------------------
// Dry-fire viewmodel dip: an empty click nudges the gun down/back briefly
// ---------------------------------------------------------------------------

/// Linear decay rate (kick weight per second) of
/// [`LocalPlayer::dry_fire_kick`]: a full `1.0` kick settles back to `0.0`
/// in ~143 ms, quick enough to feel like a click rather than a recoil kick.
/// The stored raw weight keeps this linear decay per frame; the runtime maps
/// only the display weight through [`dry_fire_weight_eased`] in
/// `update_viewmodel`.
pub const DRY_FIRE_KICK_DECAY_PER_S: f32 = 7.0;
/// Downward viewmodel nudge (metres) at full dry-fire kick weight `1.0`.
/// Small on purpose: a subtle physical "click" of the gun, not a recoil.
pub const DRY_FIRE_DIP_M: f32 = 0.018;
/// Backward (toward the shoulder) viewmodel pull (metres) at full dry-fire
/// kick weight `1.0`, paired with [`DRY_FIRE_DIP_M`].
pub const DRY_FIRE_BACK_M: f32 = 0.012;

/// Advance the dry-fire viewmodel kick weight by one frame of `dt` seconds:
/// linear decay at [`DRY_FIRE_KICK_DECAY_PER_S`], clamped to `0.0..=1.0`.
///
/// A non-finite `kick` (NaN/Inf) resets to `0.0` so a bad value never
/// sticks. A non-finite or non-positive `dt` leaves the kick unchanged
/// (still clamped to `0.0..=1.0`), and an out-of-range finite kick clamps
/// into range instead of overshooting. Never returns a negative value.
pub fn dry_fire_kick_decay(kick: f32, dt: f32) -> f32 {
    if !kick.is_finite() {
        return 0.0;
    }
    let k = kick.clamp(0.0, 1.0);
    if !dt.is_finite() || dt <= 0.0 {
        return k;
    }
    (k - dt * DRY_FIRE_KICK_DECAY_PER_S).max(0.0)
}

/// Per-weapon recovery rate multiplier for the dry-fire viewmodel kick:
/// sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle and unknown/empty
/// ids 1.0. Heavy weapons' empty-click nudge settles a little slower
/// while the SMG's snaps back quicker, mirroring
/// `viewmodel_kick_recovery_scale` and `cam_punch_recovery_scale`. Always
/// finite and positive, bounded [0.8, 1.3]. Pure.
pub fn dry_fire_recovery_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon dry-fire kick decay: scales positive finite `dt` by
/// [`dry_fire_recovery_scale`]`(weapon_id)` and delegates to
/// [`dry_fire_kick_decay`], so every guard is preserved (non-finite `kick`
/// -> 0.0; clamped `0.0..=1.0`; non-finite or non-positive `dt` ->
/// clamped kick unchanged) and decay runs at `DRY_FIRE_KICK_DECAY_PER_S *
/// dry_fire_recovery_scale(weapon_id)` per second, floored at 0.0. Finite
/// and deterministic. Pure. Legacy linear raw-weight decay kept unchanged for
/// compatibility and tests; the runtime maps the display weight through
/// [`dry_fire_weight_eased`].
pub fn dry_fire_kick_decay_for(kick: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * dry_fire_recovery_scale(weapon_id)
    } else {
        dt
    };
    dry_fire_kick_decay(kick, scaled_dt)
}

/// Display-time cubic smoothstep easing for the dry-fire viewmodel kick
/// weight: non-finite `kick` -> `0.0`; otherwise `k = kick.clamp(0.0, 1.0)`
/// and `k * k * (3.0 - 2.0 * k)`. Guards, endpoints and midpoint are
/// preserved (`0.0` -> `0.0`, `0.5` -> `0.5`, `1.0` -> `1.0`), with zero
/// slope at rest and full weight so the empty click settles softly; a quarter
/// weight eases to `0.15625` and three quarters to `0.84375`. The raw
/// [`LocalPlayer::dry_fire_kick`] weight still decays linearly per frame via
/// [`dry_fire_kick_decay`] / [`dry_fire_kick_decay_for`]; the runtime maps
/// only the display weight through this helper before
/// [`viewmodel_dry_fire_offset`] in `update_viewmodel`. Bounded `0.0..=1.0`,
/// non-decreasing, finite and deterministic. Pure.
pub fn dry_fire_weight_eased(kick: f32) -> f32 {
    if !kick.is_finite() {
        return 0.0;
    }
    let k = kick.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Viewmodel-only offset `(down_m, back_m)` in metres for a dry-fire kick
/// weight: clamp `kick` to `0.0..=1.0` (non-finite -> `0.0`) and scale
/// [`DRY_FIRE_DIP_M`] and [`DRY_FIRE_BACK_M`]. Returns exactly
/// `(0.0, 0.0)` at rest so the weapon pose is unchanged when not
/// dry-firing; always finite and non-negative. The runtime feeds the eased
/// display weight from [`dry_fire_weight_eased`] rather than the raw stored
/// [`LocalPlayer::dry_fire_kick`].
pub fn dry_fire_kick_offset(kick: f32) -> (f32, f32) {
    if !kick.is_finite() {
        return (0.0, 0.0);
    }
    let k = kick.clamp(0.0, 1.0);
    (k * DRY_FIRE_DIP_M, k * DRY_FIRE_BACK_M)
}

/// Per-weapon viewmodel dry-fire kick amplitude multiplier (downward dip
/// and rearward pull scale together): sniper 1.25 (heaviest click), lmg
/// 1.15, shotgun 1.1, smg 0.85 (lightest), rifle 1.0 baseline and fallback
/// for unknown/empty ids. Always finite and in [0.5, 1.5]. Pure.
pub fn viewmodel_dry_fire_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon dry-fire viewmodel offset `(down_m, back_m)` for `kick`: the
/// [`dry_fire_kick_offset`] result multiplied componentwise by
/// [`viewmodel_dry_fire_scale`]`(weapon_id)`. Preserves every guard of
/// `dry_fire_kick_offset`: non-finite kick yields `(0.0, 0.0)`, kick <= 0
/// yields `(0.0, 0.0)` and kick clamps to `0.0..=1.0`; otherwise bounded
/// `down_m <= DRY_FIRE_DIP_M * 1.5`, `back_m <= DRY_FIRE_BACK_M * 1.5`.
/// Finite and deterministic. Pure.
pub fn viewmodel_dry_fire_offset(kick: f32, weapon_id: &str) -> (f32, f32) {
    let (down, back) = dry_fire_kick_offset(kick);
    let scale = viewmodel_dry_fire_scale(weapon_id);
    (down * scale, back * scale)
}

// ---------------------------------------------------------------------------
// Walk bob: subtle vertical head bob shared by the world and viewmodel camera
// ---------------------------------------------------------------------------

/// Maximum vertical eye offset (metres) of the walk bob at full sprint: a
/// subtle ~8 mm rise/fall that gives walking and sprinting a touch of head-bob
/// weight without disturbing aim. The runtime display amplitude is eased with
/// horizontal speed through the cubic smoothstep [`camera_bob_weight_eased`]
/// (wired via [`camera_bob_offset_eased`]), so it settles gently at rest and
/// at full sprint while matching the linear endpoints; the legacy linear
/// [`camera_bob_offset`] curve stays unchanged for compatibility and tests. At
/// rest, when dead, or for degenerate inputs the offset is exactly zero.
pub const CAMERA_BOB_AMP_M: f32 = 0.008;

/// Eased walk-bob amplitude weight in `0.0..=1.0` for horizontal `speed` and
/// `sprint_speed`: normalize `s = (speed.max(0.0) / sprint_speed).clamp(0, 1)`
/// and apply the cubic smoothstep `s * s * (3.0 - 2.0 * s)`, so the bob fades
/// in with zero slope at rest and flattens with zero slope at full sprint
/// while keeping the linear curve's midpoint (`0.5 -> 0.5`). Non-finite
/// `speed` or `sprint_speed` or `sprint_speed <= 0.0` yield `0.0`; `speed <= 0`
/// yields `0.0` and `speed >= sprint_speed` yields `1.0`. Always finite and
/// bounded `0.0..=1.0`, non-decreasing in `speed`; pure and deterministic.
pub fn camera_bob_weight_eased(speed: f32, sprint_speed: f32) -> f32 {
    if !speed.is_finite() || !sprint_speed.is_finite() || sprint_speed <= 0.0 {
        return 0.0;
    }
    let s = (speed.max(0.0) / sprint_speed).clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

/// Vertical eye-bob offset in metres for the shared first-person camera:
/// `(bob_phase * 2.0).sin() * CAMERA_BOB_AMP_M * (speed / sprint_speed).clamp(0, 1)`
/// while alive, exactly 0.0 when not alive, at zero/negative speed, or for
/// non-finite inputs or non-positive sprint_speed. Phase matches the
/// viewmodel's vertical bob (`bob_phase * 2.0`) so head and weapon ride
/// together; bounded `[-CAMERA_BOB_AMP_M, +CAMERA_BOB_AMP_M]`. Legacy linear
/// speed scaling kept unchanged for compatibility and tests.
#[allow(dead_code)] // legacy linear camera bob curve kept for compatibility and tests; runtime uses camera_bob_offset_eased
pub fn camera_bob_offset(bob_phase: f32, speed: f32, sprint_speed: f32, alive: bool) -> f32 {
    if !alive
        || !bob_phase.is_finite()
        || !speed.is_finite()
        || !sprint_speed.is_finite()
        || sprint_speed <= 0.0
    {
        return 0.0;
    }
    let amt = (speed.max(0.0) / sprint_speed).clamp(0.0, 1.0);
    (bob_phase * 2.0).sin() * CAMERA_BOB_AMP_M * amt
}

/// Vertical eye-bob offset in metres for the shared first-person camera with
/// the cubic smoothstep speed response: same guards and phase as
/// [`camera_bob_offset`] (not alive, non-finite phase/speed/sprint_speed, or
/// non-positive sprint_speed yield exactly `0.0`), then
/// `(bob_phase * 2.0).sin() * CAMERA_BOB_AMP_M * camera_bob_weight_eased(speed, sprint_speed)`.
/// Zero slope in speed at rest and at full sprint (`0.5` weight at half
/// sprint, `0.15625` at quarter, `0.84375` at three-quarter), bounded
/// `[-CAMERA_BOB_AMP_M, +CAMERA_BOB_AMP_M]`; pure and deterministic.
pub fn camera_bob_offset_eased(bob_phase: f32, speed: f32, sprint_speed: f32, alive: bool) -> f32 {
    if !alive
        || !bob_phase.is_finite()
        || !speed.is_finite()
        || !sprint_speed.is_finite()
        || sprint_speed <= 0.0
    {
        return 0.0;
    }
    (bob_phase * 2.0).sin() * CAMERA_BOB_AMP_M * camera_bob_weight_eased(speed, sprint_speed)
}

/// Maximum side-to-side lateral eye sway (metres) of the walk bob at full
/// sprint: a subtle 4 mm sway along the camera right vector
/// (`(cos(yaw), 0, -sin(yaw))`, matching [`strafe_lateral_speed`]). It runs at
/// the step frequency `sin(bob_phase)` (half the vertical bob's `sin(2 *
/// bob_phase)` rate) so the head traces a subtle figure-eight in sync with the
/// viewmodel's horizontal bob. Like [`camera_bob_offset_eased`], the runtime
/// amplitude is scaled by the cubic smoothstep [`camera_bob_weight_eased`]
/// (zero slope at rest and full sprint) and is exactly zero at rest, when
/// dead, or for degenerate inputs.
pub const CAMERA_BOB_LATERAL_AMP_M: f32 = 0.004;

/// Maximum gentle camera roll (radians, about 0.23 degrees) of the walk bob at
/// full sprint: a slight side-to-side cant that runs at the step frequency
/// `sin(bob_phase)` (half the vertical bob's `sin(2 * bob_phase)` rate),
/// peaking together with the lateral sway in [`camera_bob_lateral_offset`].
/// Scaled by the cubic smoothstep [`camera_bob_weight_eased`] with the same
/// guards as [`camera_bob_offset_eased`], so it is exactly zero at rest, when
/// dead, or for degenerate inputs.
pub const CAMERA_BOB_ROLL_RAD: f32 = 0.004;

/// Lateral eye-sway offset in metres for the shared first-person camera with
/// the cubic smoothstep speed response: same guards and phase as
/// [`camera_bob_offset`] (not alive, non-finite phase/speed/sprint_speed, or
/// non-positive sprint_speed yield exactly `0.0`), then
/// `bob_phase.sin() * CAMERA_BOB_LATERAL_AMP_M * camera_bob_weight_eased(speed, sprint_speed)`.
/// Runs at the step frequency (half the vertical bob's `sin(2 * bob_phase)`
/// rate), so the sway and the gentle roll from [`camera_bob_roll_rad`] peak
/// together while the vertical bob alternates twice as fast. Zero slope in
/// speed at rest and at full sprint (`0.5` weight at half sprint, `0.15625` at
/// quarter, `0.84375` at three-quarter), bounded
/// `[-CAMERA_BOB_LATERAL_AMP_M, +CAMERA_BOB_LATERAL_AMP_M]`; pure and
/// deterministic.
pub fn camera_bob_lateral_offset(
    bob_phase: f32,
    speed: f32,
    sprint_speed: f32,
    alive: bool,
) -> f32 {
    if !alive
        || !bob_phase.is_finite()
        || !speed.is_finite()
        || !sprint_speed.is_finite()
        || sprint_speed <= 0.0
    {
        return 0.0;
    }
    bob_phase.sin() * CAMERA_BOB_LATERAL_AMP_M * camera_bob_weight_eased(speed, sprint_speed)
}

/// Gentle camera roll offset in radians for the shared first-person camera
/// with the cubic smoothstep speed response: same guards and phase as
/// [`camera_bob_offset`] (not alive, non-finite phase/speed/sprint_speed, or
/// non-positive sprint_speed yield exactly `0.0`), then
/// `bob_phase.sin() * CAMERA_BOB_ROLL_RAD * camera_bob_weight_eased(speed, sprint_speed)`.
/// Runs at the step frequency (half the vertical bob's `sin(2 * bob_phase)`
/// rate) so the mild side-to-side cant peaks together with the lateral sway
/// from [`camera_bob_lateral_offset`]. Zero slope in speed at rest and at full
/// sprint (`0.5` weight at half sprint, `0.15625` at quarter, `0.84375` at
/// three-quarter), bounded `[-CAMERA_BOB_ROLL_RAD, +CAMERA_BOB_ROLL_RAD]`;
/// pure and deterministic.
pub fn camera_bob_roll_rad(bob_phase: f32, speed: f32, sprint_speed: f32, alive: bool) -> f32 {
    if !alive
        || !bob_phase.is_finite()
        || !speed.is_finite()
        || !sprint_speed.is_finite()
        || sprint_speed <= 0.0
    {
        return 0.0;
    }
    bob_phase.sin() * CAMERA_BOB_ROLL_RAD * camera_bob_weight_eased(speed, sprint_speed)
}

// ---------------------------------------------------------------------------
// Landing camera dip: hard landings briefly pull the first-person eye down
// ---------------------------------------------------------------------------

/// Maximum downward eye offset (metres) at landing dip weight 1.0: a full
/// dip reads as the player's knees absorbing the impact without obscuring
/// the view. The runtime dip weight comes from the eased
/// [`landing_dip_scale_eased`] ramp and feeds this offset through
/// [`landing_dip_offset`].
pub const LAND_DIP_MAX_M: f32 = 0.07;
/// Linear decay rate (dip weight per second) of [`LocalPlayer::land_dip`]:
/// a full 1.0 dip settles back to 0.0 in ~154 ms. The rate is scaled per
/// weapon by [`land_dip_recovery_scale`] through [`land_dip_decay_for`]
/// (base 6.5/s for rifle/unknown/empty ids).
pub const LAND_DIP_DECAY_PER_S: f32 = 6.5;
/// Descent speed threshold (m/s, negative = falling) at which a landing
/// starts to dip; matches the landing dust threshold so gentler landings
/// do not dip. Shared by the legacy linear [`landing_dip_scale`] and the
/// runtime eased [`landing_dip_scale_eased`].
pub const LAND_DIP_MIN_VY: f32 = -4.0;
/// Descent speed (m/s, negative = falling) at which the landing dip reaches
/// full weight; at or below this speed the dip is 1.0. Shared by the legacy
/// linear [`landing_dip_scale`] and the runtime eased
/// [`landing_dip_scale_eased`].
pub const LAND_DIP_FULL_VY: f32 = -12.0;

/// Landing dip weight (`0.0..=1.0`) for a pre-contact descent speed
/// `prev_vy` (negative while falling): the legacy linear ramp, kept
/// unchanged for compatibility and tests (runtime uses
/// [`landing_dip_scale_eased`]).
///
/// Non-finite speeds and speeds above [`LAND_DIP_MIN_VY`] (gentler than the
/// dust threshold, including upward motion) give `0.0`; from there the
/// weight ramps linearly to `1.0` at [`LAND_DIP_FULL_VY`] and stays clamped
/// at `1.0` for harder impacts: 0 at -4, 0.5 at -8, 1.0 at -12 and beyond.
#[allow(dead_code)] // legacy linear impact ramp kept for compatibility and tests; runtime uses landing_dip_scale_eased
pub fn landing_dip_scale(prev_vy: f32) -> f32 {
    if !prev_vy.is_finite() || prev_vy > LAND_DIP_MIN_VY {
        return 0.0;
    }
    ((LAND_DIP_MIN_VY - prev_vy) / (LAND_DIP_MIN_VY - LAND_DIP_FULL_VY)).clamp(0.0, 1.0)
}

/// Eased landing dip weight (`0.0..=1.0`) for a pre-contact descent speed
/// `prev_vy` (negative while falling): the runtime landing ramp.
///
/// Same guards and thresholds as [`landing_dip_scale`] (non-finite speeds
/// and speeds above [`LAND_DIP_MIN_VY`] give `0.0`; the ramp runs from
/// `0.0` at [`LAND_DIP_MIN_VY`] to `1.0` at [`LAND_DIP_FULL_VY`] and stays
/// clamped at `1.0` for harder impacts), but the normalized ramp `t` is
/// eased with the cubic smoothstep `s = t * t * (3.0 - 2.0 * t)` instead of
/// a linear ramp. Endpoints and midpoint are preserved (0 at -4 m/s, 0.5 at
/// -8 m/s, 1.0 at -12 m/s and beyond) while gentle impacts soften (0.15625
/// at -6 m/s vs 0.25) and hard impacts ramp sooner (0.84375 at -10 m/s vs
/// 0.75); both speed thresholds have zero slope. Always finite, bounded
/// `0.0..=1.0`, deterministic. Pure.
pub fn landing_dip_scale_eased(prev_vy: f32) -> f32 {
    if !prev_vy.is_finite() || prev_vy > LAND_DIP_MIN_VY {
        return 0.0;
    }
    let t = ((LAND_DIP_MIN_VY - prev_vy) / (LAND_DIP_MIN_VY - LAND_DIP_FULL_VY)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Downward eye offset (metres) for a landing dip weight: clamp `dip` to
/// `0.0..=1.0` (non-finite -> `0.0`) and scale by [`LAND_DIP_MAX_M`].
/// Returns exactly `0.0` at dip 0.0 so the resting camera is unchanged.
/// Legacy linear mapping kept unchanged for compatibility and tests; the
/// runtime passes display weights eased through [`land_dip_weight_eased`].
pub fn landing_dip_offset(dip: f32) -> f32 {
    if !dip.is_finite() {
        return 0.0;
    }
    dip.clamp(0.0, 1.0) * LAND_DIP_MAX_M
}

/// Per-weapon landing-dip weight for the first-person viewmodel: sniper
/// 1.25, lmg 1.15, shotgun 1.1, smg 0.85, rifle and unknown/empty ids
/// 1.0. Heavy guns dip a little deeper than the shared camera on landing
/// while the SMG stays lighter. Always finite and positive, bounded
/// [0.8, 1.3]. Pure.
pub fn viewmodel_landing_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Extra viewmodel-only vertical landing offset (metres, positive =
/// downward relative to the camera) for landing dip weight `dip`:
/// [`landing_dip_offset`]`(dip) * (viewmodel_landing_scale(weapon_id) - 1.0)`.
/// Exactly `0.0` for rifle and unknown/empty ids, at `dip == 0.0`, for
/// non-finite `dip`, and beyond the clamped range of `landing_dip_offset`;
/// bounded `-0.3 * LAND_DIP_MAX_M ..= 0.3 * LAND_DIP_MAX_M` (SNIPER +0.25x,
/// SMG -0.15x of the shared camera dip). Finite and deterministic. Pure.
/// Legacy linear mapping kept unchanged for compatibility and tests; the
/// runtime passes display weights eased through [`land_dip_weight_eased`].
pub fn viewmodel_landing_offset(dip: f32, weapon_id: &str) -> f32 {
    landing_dip_offset(dip) * (viewmodel_landing_scale(weapon_id) - 1.0)
}

/// Advance the landing dip weight by one frame of `dt` seconds: linear
/// decay at [`LAND_DIP_DECAY_PER_S`], clamped to `0.0..=1.0`.
///
/// A non-finite `dip` (NaN/Inf) resets to `0.0` so a bad value never sticks
/// or poisons the eye position. A non-finite or non-positive `dt` leaves
/// the dip unchanged (still clamped to `0.0..=1.0`), and an out-of-range
/// finite dip clamps into range instead of overshooting. This is the unchanged
/// linear raw-weight decay; the eased runtime display weight is derived
/// separately via [`land_dip_weight_eased`].
pub fn land_dip_decay(dip: f32, dt: f32) -> f32 {
    if !dip.is_finite() {
        return 0.0;
    }
    let d = dip.clamp(0.0, 1.0);
    if !dt.is_finite() || dt <= 0.0 {
        return d;
    }
    (d - dt * LAND_DIP_DECAY_PER_S).max(0.0)
}

/// Per-weapon landing-dip recovery rate multiplier: sniper 0.85, shotgun 0.9,
/// lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy weapons take a
/// touch longer to settle out of the landing camera dip while the SMG
/// recovers quicker, mirroring `hit_flinch_recovery_scale`,
/// `viewmodel_kick_recovery_scale` and `cam_punch_recovery_scale`. Always
/// finite and positive, bounded [0.8, 1.3]. Pure.
pub fn land_dip_recovery_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon landing-dip decay step: scales positive finite `dt` by
/// [`land_dip_recovery_scale`]`(weapon_id)` and delegates to
/// [`land_dip_decay`], preserving every guard of `land_dip_decay`
/// (non-finite dip resets to 0.0, non-finite or non-positive dt holds the
/// clamped dip, finite dip clamps to 0.0..=1.0) while decaying linearly at
/// `LAND_DIP_DECAY_PER_S * land_dip_recovery_scale(weapon_id)` per second.
/// Rifle and unknown/empty ids reproduce [`land_dip_decay`] exactly. Finite
/// and deterministic. Pure. Legacy linear raw-weight decay kept unchanged
/// for compatibility and tests; the runtime maps the display weight through
/// [`land_dip_weight_eased`].
pub fn land_dip_decay_for(dip: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * land_dip_recovery_scale(weapon_id)
    } else {
        dt
    };
    land_dip_decay(dip, scaled_dt)
}

/// Display-time cubic smoothstep easing for the landing camera dip weight:
/// non-finite `dip` -> `0.0`; otherwise `d = dip.clamp(0.0, 1.0)` and
/// `d * d * (3.0 - 2.0 * d)`. Guards, endpoints and midpoint are preserved
/// (`0.0` -> `0.0`, `0.5` -> `0.5`, `1.0` -> `1.0`), with zero slope at rest
/// and full weight so the eye dip leaves and returns to rest softly; a
/// quarter weight eases to `0.15625` and three quarters to `0.84375`. The raw
/// [`LocalPlayer::land_dip`] weight still decays linearly per frame via
/// [`land_dip_decay_for`] / [`land_dip_decay`]; the runtime maps only the
/// display weight through this helper before [`landing_dip_offset`] and
/// [`viewmodel_landing_offset`]. Bounded `0.0..=1.0`, non-decreasing, finite
/// and deterministic. Pure.
pub fn land_dip_weight_eased(dip: f32) -> f32 {
    if !dip.is_finite() {
        return 0.0;
    }
    let d = dip.clamp(0.0, 1.0);
    d * d * (3.0 - 2.0 * d)
}

// ---------------------------------------------------------------------------
// Slide camera tilt: the first-person view leans while the local player slides
// ---------------------------------------------------------------------------

/// Camera roll (radians, ~-3.4 deg) applied at full slide tilt weight 1.0.
/// Negative rolls the view left (a clockwise camera lean in view, like
/// leaning into the slide); it is small enough to read as momentum without
/// throwing off aim. At tilt 0.0 the roll is exactly 0.0 so the resting
/// camera is unchanged. Runtime maps the raw slide tilt weight through the
/// cubic smoothstep [`slide_camera_roll_eased`] before scaling by this peak
/// (zero slope at upright and full slide tilt); the legacy linear
/// [`slide_camera_roll`] is kept for compatibility and tests.
pub const SLIDE_ROLL_RAD: f32 = -0.06;
/// Exponential smoothing rate (weight per second) of
/// [`LocalPlayer::slide_tilt`]: at 9.0 /s the tilt eases to ~90% of the
/// way to its target in ~0.25 s and settles back upright at the same pace
/// when the slide ends. The rate is scaled per weapon by
/// [`slide_tilt_response_scale`] through [`slide_tilt_step_for`], with the
/// base 9.0 /s rate for rifle and unknown/empty ids.
pub const SLIDE_TILT_RESPONSE_PER_S: f32 = 9.0;

/// Target slide tilt weight for a movement state: `1.0` while
/// [`MoveState::Sliding`], `0.0` for every other state (Walk, Sprint,
/// Airborne, Mantling, Dead).
pub fn slide_tilt_target(move_state: MoveState) -> f32 {
    match move_state {
        MoveState::Sliding => 1.0,
        _ => 0.0,
    }
}

/// Advance the slide tilt weight one frame toward `target` over `dt`
/// seconds: frame-rate-independent exponential smoothing at
/// [`SLIDE_TILT_RESPONSE_PER_S`], clamped to `0.0..=1.0`.
///
/// A non-finite `current` snaps to `target` clamped to `0.0..=1.0` so a bad
/// value cannot stick. A non-finite `target` or `dt`, or `dt <= 0.0`,
/// leaves `current` unchanged (clamped to `0.0..=1.0`). Otherwise the step
/// factor is `(dt * SLIDE_TILT_RESPONSE_PER_S).clamp(0.0, 1.0)`, so a large
/// `dt` lands exactly on `target` without overshooting.
pub fn slide_tilt_step(current: f32, target: f32, dt: f32) -> f32 {
    if !current.is_finite() {
        return target.clamp(0.0, 1.0);
    }
    if !target.is_finite() || !dt.is_finite() || dt <= 0.0 {
        return current.clamp(0.0, 1.0);
    }
    let k = (dt * SLIDE_TILT_RESPONSE_PER_S).clamp(0.0, 1.0);
    (current + (target - current) * k).clamp(0.0, 1.0)
}

/// Per-weapon slide camera-tilt easing response multiplier: sniper 0.85,
/// shotgun 0.9, lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy
/// weapons lean into and out of the slide roll a little slower while the SMG
/// snaps in and out quicker, mirroring `viewmodel_sprint_response_scale`,
/// `viewmodel_kick_recovery_scale` and `cam_punch_recovery_scale`. Always
/// finite and positive, bounded [0.8, 1.3]. Pure.
pub fn slide_tilt_response_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon slide camera-tilt easing step: scales positive finite `dt` by
/// [`slide_tilt_response_scale`]`(weapon_id)` and delegates to
/// [`slide_tilt_step`], preserving every guard of `slide_tilt_step`
/// (non-finite current snaps to the clamped target, non-finite target or
/// non-finite/non-positive dt holds the clamped current, result clamped to
/// 0.0..=1.0) while easing at `SLIDE_TILT_RESPONSE_PER_S *
/// slide_tilt_response_scale(weapon_id)` per second. Rifle and unknown/empty
/// ids reproduce [`slide_tilt_step`] exactly. Finite and deterministic. Pure.
pub fn slide_tilt_step_for(current: f32, target: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * slide_tilt_response_scale(weapon_id)
    } else {
        dt
    };
    slide_tilt_step(current, target, scaled_dt)
}

/// Camera roll (radians) for a slide tilt weight: clamp `tilt` to
/// `0.0..=1.0` (non-finite -> `0.0`) and scale linearly by
/// [`SLIDE_ROLL_RAD`]. Returns exactly `0.0` at tilt 0.0 so the resting
/// camera rotation is unchanged. Legacy linear mapping kept for compatibility
/// and tests; runtime uses [`slide_camera_roll_eased`].
#[allow(dead_code)] // legacy linear slide camera roll curve kept for compatibility and tests; runtime uses slide_camera_roll_eased
pub fn slide_camera_roll(tilt: f32) -> f32 {
    if !tilt.is_finite() {
        return 0.0;
    }
    tilt.clamp(0.0, 1.0) * SLIDE_ROLL_RAD
}

/// Eased camera roll (radians) for a slide tilt weight: non-finite `tilt`
/// returns exactly `0.0`, otherwise clamp `tilt` to `0.0..=1.0` and map it
/// through the cubic smoothstep `s = t * t * (3.0 - 2.0 * t)` before scaling
/// by [`SLIDE_ROLL_RAD`]. Zero slope at upright (`t = 0`) and at full slide
/// tilt (`t = 1`) settles the lean in and out softly, while the midpoint
/// `t = 0.5` matches the legacy linear [`slide_camera_roll`] (half peak) and
/// the endpoints reproduce the exact `0.0` and `SLIDE_ROLL_RAD` values.
/// Bounded `SLIDE_ROLL_RAD..=0.0`, non-increasing in `tilt`, finite and
/// deterministic. Pure.
pub fn slide_camera_roll_eased(tilt: f32) -> f32 {
    if !tilt.is_finite() {
        return 0.0;
    }
    let t = tilt.clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    SLIDE_ROLL_RAD * s
}

// ---------------------------------------------------------------------------
// Slide dust trail: pooled dust puffs kicked up behind the player while sliding
// ---------------------------------------------------------------------------

/// Time between slide dust trail puffs (seconds) while the local player is
/// sliding on the ground: a puff every 0.08 s (~12.5 puffs/s).
pub const SLIDE_DUST_INTERVAL_S: f32 = 0.08;
/// Base dust particles per slide trail puff (scaled by vfx density like the
/// landing and footstep dust counts). The count is per-weapon independent;
/// each puff's cube size is scaled per equipped weapon at emit via
/// [`slide_dust_scale`] and `dust_puff_scaled`.
pub const SLIDE_DUST_COUNT: u32 = 2;
/// How far behind the player (metres) along horizontal velocity each slide
/// trail puff spawns, so the trail reads as kicked up behind the player.
pub const SLIDE_DUST_BEHIND_M: f32 = 0.25;

/// Per-weapon size multiplier for each slide dust trail puff: sniper 1.25,
/// lmg 1.15, shotgun 1.1, smg 0.85, rifle and unknown/empty ids 1.0 (same
/// mapping as [`viewmodel_reload_scale`]). Heavy weapons kick up slightly
/// bigger dust cubes behind the slide while the SMG's are smaller. Always
/// finite and in [0.5, 1.5]. Pure.
pub fn slide_dust_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Advance the slide-dust cadence by `dt`: returns `(new_timer, emit)`.
///
/// - not sliding -> `(0.0, false)` (resets the timer);
/// - non-finite timer -> treated as 0.0; finite timer clamped to
///   `0.0..=SLIDE_DUST_INTERVAL_S`;
/// - non-finite or non-positive `dt` -> `(clamped_timer, false)`;
/// - otherwise accumulates `dt`; when the sum reaches
///   [`SLIDE_DUST_INTERVAL_S`], emit once and keep the remainder modulo the
///   interval (so a large `dt` emits at most once per call and the timer
///   stays bounded); non-finite sum falls back to `(0.0, true)`.
///
/// Always returns a finite timer in `0.0..=SLIDE_DUST_INTERVAL_S` and
/// emits at most once per call.
pub fn slide_dust_step(timer: f32, dt: f32, sliding: bool) -> (f32, bool) {
    if !sliding {
        return (0.0, false);
    }
    let t = if timer.is_finite() {
        timer.clamp(0.0, SLIDE_DUST_INTERVAL_S)
    } else {
        0.0
    };
    if !dt.is_finite() || dt <= 0.0 {
        return (t, false);
    }
    let next = t + dt;
    if !next.is_finite() {
        return (0.0, true);
    }
    if next >= SLIDE_DUST_INTERVAL_S {
        let rem = (next - SLIDE_DUST_INTERVAL_S) % SLIDE_DUST_INTERVAL_S;
        (if rem.is_finite() { rem } else { 0.0 }, true)
    } else {
        (next, false)
    }
}

// ---------------------------------------------------------------------------
// Footstep dust sprint threshold: shared by local and remote stride cues
// ---------------------------------------------------------------------------

/// Horizontal speed threshold (m/s) above which a stride counts as a
/// sprint for footstep dust: matches the remote-footstep heuristic
/// (`speed > 6.0` m/s).
pub const FOOTSTEP_SPRINT_SPEED_MPS: f32 = 6.0;

/// True when a horizontal speed (m/s) counts as sprinting for footstep
/// dust: finite speed strictly greater than [`FOOTSTEP_SPRINT_SPEED_MPS`].
/// Non-finite or negative speeds return false. Pure and deterministic.
pub fn footstep_sprinting(horizontal_speed: f32) -> bool {
    horizontal_speed.is_finite() && horizontal_speed > FOOTSTEP_SPRINT_SPEED_MPS
}

// ---------------------------------------------------------------------------
// Strafe camera bank: the first-person view leans slightly while strafing
// ---------------------------------------------------------------------------

/// Peak camera bank roll (radians, ~1.15 deg) reached at full lateral strafe
/// speed (`STRAFE_REF_SPEED_MPS`). Small enough to read as weight/momentum
/// without disturbing aim; at zero lateral speed the bank is exactly 0.0 so
/// the resting camera is unchanged.
pub const STRAFE_ROLL_RAD: f32 = 0.02;
/// Lateral speed (m/s) relative to the camera yaw that produces the full
/// [`STRAFE_ROLL_RAD`] bank. Above this speed the target clamps to the peak.
/// The runtime target eases toward this peak through the cubic smoothstep
/// [`strafe_lean_target_eased`] (zero slope at rest and at the clamp ends)
/// while the legacy linear [`strafe_lean_target`] stays unchanged.
pub const STRAFE_REF_SPEED_MPS: f32 = 5.0;
/// Exponential smoothing rate (weight per second) of
/// [`LocalPlayer::strafe_lean`]: at 9.0 /s the bank eases to ~90% of the way
/// to its target in ~0.25 s and returns upright at the same pace when the
/// strafe stops. The rate is scaled per weapon by [`strafe_lean_response_scale`]
/// through [`strafe_lean_step_for`], keeping the base 9.0 /s rate for rifle and
/// unknown/empty ids.
pub const STRAFE_LEAN_RESPONSE_PER_S: f32 = 9.0;

/// Signed lateral (rightward) speed of `vel` relative to camera `yaw`
/// (radians), in m/s. At `yaw = 0` the camera looks down `-Z` and right is
/// `+X`, so right is `(cos(yaw), 0, -sin(yaw))` and lateral speed is
/// `vel.x * cos(yaw) - vel.z * sin(yaw)`: positive means moving right
/// relative to the view, negative means moving left. Vertical velocity does
/// not contribute. Non-finite velocity components or yaw yield `0.0`.
pub fn strafe_lateral_speed(vel: Vec3, yaw: f32) -> f32 {
    if !vel.is_finite() || !yaw.is_finite() {
        return 0.0;
    }
    vel.x * yaw.cos() - vel.z * yaw.sin()
}

/// Target strafe bank roll (radians) for a signed lateral speed: scale by
/// `1.0 / STRAFE_REF_SPEED_MPS`, clamp to `-1.0..=1.0`, and multiply by
/// [`STRAFE_ROLL_RAD`]. Non-finite speeds yield `0.0`; the result is always
/// finite and within `-STRAFE_ROLL_RAD..=STRAFE_ROLL_RAD`. Legacy linear
/// curve kept unchanged for compatibility and tests.
#[allow(dead_code)] // legacy linear strafe bank curve kept for compatibility and tests; runtime uses strafe_lean_target_eased
pub fn strafe_lean_target(lateral_speed: f32) -> f32 {
    if !lateral_speed.is_finite() {
        return 0.0;
    }
    (lateral_speed / STRAFE_REF_SPEED_MPS).clamp(-1.0, 1.0) * STRAFE_ROLL_RAD
}

/// Target strafe bank roll (radians) for a signed lateral speed using the
/// cubic smoothstep response: normalize
/// `r = (lateral_speed / STRAFE_REF_SPEED_MPS).clamp(-1.0, 1.0)`, then
/// `r * |r| * (3.0 - 2.0 * |r|) * STRAFE_ROLL_RAD`, an odd-symmetric
/// smoothstep with zero slope at zero lateral speed and at the clamp ends
/// (`±STRAFE_REF_SPEED_MPS`). Non-finite speeds yield exactly `0.0`, as does
/// zero speed; the result is always finite, within
/// `-STRAFE_ROLL_RAD..=STRAFE_ROLL_RAD`, odd-symmetric and non-decreasing in
/// `lateral_speed`; pure and deterministic.
pub fn strafe_lean_target_eased(lateral_speed: f32) -> f32 {
    if !lateral_speed.is_finite() {
        return 0.0;
    }
    let r = (lateral_speed / STRAFE_REF_SPEED_MPS).clamp(-1.0, 1.0);
    let a = r.abs();
    r * a * (3.0 - 2.0 * a) * STRAFE_ROLL_RAD
}

/// Advance the strafe bank roll one frame toward `target` over `dt` seconds:
/// frame-rate-independent exponential smoothing at
/// [`STRAFE_LEAN_RESPONSE_PER_S`], clamped to
/// `-STRAFE_ROLL_RAD..=STRAFE_ROLL_RAD`.
///
/// A non-finite `current` snaps to `target` clamped to the roll range when
/// `target` is finite (and to `0.0` otherwise) so a bad value cannot stick.
/// A non-finite `target` or `dt`, or `dt <= 0.0`, leaves `current` unchanged
/// (clamped to the roll range). Otherwise the step factor is
/// `(dt * STRAFE_LEAN_RESPONSE_PER_S).clamp(0.0, 1.0)`, so a large `dt`
/// lands exactly on `target` without overshooting.
pub fn strafe_lean_step(current: f32, target: f32, dt: f32) -> f32 {
    if !current.is_finite() {
        return if target.is_finite() {
            target.clamp(-STRAFE_ROLL_RAD, STRAFE_ROLL_RAD)
        } else {
            0.0
        };
    }
    if !target.is_finite() || !dt.is_finite() || dt <= 0.0 {
        return current.clamp(-STRAFE_ROLL_RAD, STRAFE_ROLL_RAD);
    }
    let k = (dt * STRAFE_LEAN_RESPONSE_PER_S).clamp(0.0, 1.0);
    (current + (target - current) * k).clamp(-STRAFE_ROLL_RAD, STRAFE_ROLL_RAD)
}

/// Per-weapon camera strafe-bank easing response multiplier: sniper 0.85,
/// shotgun 0.9, lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy
/// weapons bank into and out of strafing a little slower while the SMG banks
/// quicker, mirroring `slide_tilt_response_scale`,
/// `viewmodel_strafe_lag_response_scale` and `viewmodel_sprint_response_scale`.
/// Always finite and positive, bounded [0.8, 1.3]. Pure.
pub fn strafe_lean_response_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon camera strafe-bank easing step: scales positive finite `dt`
/// by [`strafe_lean_response_scale`]`(weapon_id)` and delegates to
/// [`strafe_lean_step`], preserving every guard of `strafe_lean_step`
/// (non-finite current snaps to the clamped finite target or 0.0, non-finite
/// target or non-finite/non-positive dt holds the clamped current, clamp to
/// `-STRAFE_ROLL_RAD..=STRAFE_ROLL_RAD`) while easing at
/// `STRAFE_LEAN_RESPONSE_PER_S * strafe_lean_response_scale(weapon_id)` per
/// second. Rifle and unknown/empty ids reproduce [`strafe_lean_step`]
/// exactly. Finite and deterministic. Pure.
pub fn strafe_lean_step_for(current: f32, target: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * strafe_lean_response_scale(weapon_id)
    } else {
        dt
    };
    strafe_lean_step(current, target, scaled_dt)
}

// ---------------------------------------------------------------------------
// Viewmodel strafe inertia lag: the gun trails slightly behind lateral strafe
// ---------------------------------------------------------------------------

/// Peak lateral lag (metres, camera right axis, 12 mm) of the viewmodel while
/// strafing at [`STRAFE_REF_SPEED_MPS`] (the eased runtime target
/// [`viewmodel_strafe_lag_target_eased`] saturates here, as does the legacy
/// linear [`viewmodel_strafe_lag_target`]). The weapon shifts opposite the
/// lateral motion, so it reads as inertia complementing the camera's
/// [`STRAFE_ROLL_RAD`] bank; at zero lateral speed the lag is exactly 0.0 so
/// the resting weapon pose is unchanged.
pub const VIEWMODEL_STRAFE_LAG_MAX_M: f32 = 0.012;
/// Exponential smoothing rate (weight per second) of
/// [`Viewmodel::strafe_lag`]: at 10.0 /s the lag reaches ~90% of its target in
/// ~0.23 s and eases back to rest at the same pace when the strafe stops. The
/// rate is scaled per weapon by [`viewmodel_strafe_lag_response_scale`]
/// through [`viewmodel_strafe_lag_step_for`], with the base 10.0 /s rate for
/// rifle and unknown/empty ids.
pub const VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S: f32 = 10.0;

/// Target camera-right-axis strafe lag offset (metres) for a signed lateral
/// speed: scale by `1.0 / STRAFE_REF_SPEED_MPS`, clamp to `-1.0..=1.0`,
/// negate, and multiply by [`VIEWMODEL_STRAFE_LAG_MAX_M`]. Positive lateral
/// speed (moving right relative to the view) yields a negative right offset,
/// so the weapon lags left behind the motion. Non-finite speeds yield `0.0`;
/// the result is always finite and within
/// `-VIEWMODEL_STRAFE_LAG_MAX_M..=VIEWMODEL_STRAFE_LAG_MAX_M`.
///
/// This is the legacy linear target kept for compatibility and tests; the
/// runtime viewmodel eases toward [`viewmodel_strafe_lag_target_eased`].
#[allow(dead_code)]
pub fn viewmodel_strafe_lag_target(lateral_speed: f32) -> f32 {
    if !lateral_speed.is_finite() {
        return 0.0;
    }
    -(lateral_speed / STRAFE_REF_SPEED_MPS).clamp(-1.0, 1.0) * VIEWMODEL_STRAFE_LAG_MAX_M
}

/// Eased target camera-right-axis strafe lag offset (metres) for a signed
/// lateral speed, using a signed cubic smoothstep: normalize
/// `u = (lateral_speed / STRAFE_REF_SPEED_MPS).clamp(-1.0, 1.0)` and let
/// `a = |u|`; the magnitude is `a * a * (3.0 - 2.0 * a)` and the signed value
/// keeps `u`'s sign (exactly `0.0` when `u == 0.0`), then negate and multiply
/// by [`VIEWMODEL_STRAFE_LAG_MAX_M`]. Positive lateral speed (moving right
/// relative to the view) yields a negative right offset, so the weapon lags
/// left behind the motion; negative speed yields a positive offset, symmetric
/// about zero. Non-finite speeds yield exactly `0.0`, the result is always
/// finite and within `-VIEWMODEL_STRAFE_LAG_MAX_M..=VIEWMODEL_STRAFE_LAG_MAX_M`,
/// and the saturated endpoints at `|speed| >= STRAFE_REF_SPEED_MPS` match the
/// legacy linear target exactly (`-MAX` at `+REF`, `+MAX` at `-REF`) with zero
/// slope. The S-curve eases in gently from rest and flattens into saturation:
/// magnitudes are `0.15625 * MAX` at `0.25 * REF`, `0.5 * MAX` at `0.5 * REF`
/// and `0.84375 * MAX` at `0.75 * REF`, and the magnitude is non-decreasing
/// with `|speed|`. Pure, deterministic and finite.
pub fn viewmodel_strafe_lag_target_eased(lateral_speed: f32) -> f32 {
    if !lateral_speed.is_finite() {
        return 0.0;
    }
    let u = (lateral_speed / STRAFE_REF_SPEED_MPS).clamp(-1.0, 1.0);
    if u == 0.0 {
        return 0.0;
    }
    let a = u.abs();
    let m = a * a * (3.0 - 2.0 * a);
    let signed = if u < 0.0 { -m } else { m };
    -signed * VIEWMODEL_STRAFE_LAG_MAX_M
}

/// Advance the viewmodel strafe lag one frame toward `target` over `dt`
/// seconds: frame-rate-independent exponential smoothing at
/// [`VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S`], clamped to
/// `-VIEWMODEL_STRAFE_LAG_MAX_M..=VIEWMODEL_STRAFE_LAG_MAX_M`.
///
/// A non-finite `current` snaps to `target` clamped to the lag range when
/// `target` is finite (and to `0.0` otherwise) so a bad value cannot stick.
/// A non-finite `target` or `dt`, or `dt <= 0.0`, leaves `current` unchanged
/// (clamped to the lag range). Otherwise the step factor is
/// `(dt * VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S).clamp(0.0, 1.0)`, so a large
/// `dt` lands exactly on `target` without overshooting. When easing back to a
/// `0.0` target, once the result is within `1e-6 * VIEWMODEL_STRAFE_LAG_MAX_M`
/// (12 nanometres) it snaps to exactly `0.0`, so the resting pose settles
/// bit-identically instead of stalling on subnormal floats.
pub fn viewmodel_strafe_lag_step(current: f32, target: f32, dt: f32) -> f32 {
    if !current.is_finite() {
        return if target.is_finite() {
            target.clamp(-VIEWMODEL_STRAFE_LAG_MAX_M, VIEWMODEL_STRAFE_LAG_MAX_M)
        } else {
            0.0
        };
    }
    if !target.is_finite() || !dt.is_finite() || dt <= 0.0 {
        return current.clamp(-VIEWMODEL_STRAFE_LAG_MAX_M, VIEWMODEL_STRAFE_LAG_MAX_M);
    }
    let k = (dt * VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S).clamp(0.0, 1.0);
    let next = (current + (target - current) * k)
        .clamp(-VIEWMODEL_STRAFE_LAG_MAX_M, VIEWMODEL_STRAFE_LAG_MAX_M);
    if target == 0.0 && next.abs() <= VIEWMODEL_STRAFE_LAG_MAX_M * 1e-6 {
        0.0
    } else {
        next
    }
}

/// Per-weapon viewmodel strafe-lag easing response multiplier: sniper 0.85,
/// shotgun 0.9, lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy
/// weapons trail into and out of the strafe inertia lag a little slower while
/// the SMG snaps in and out quicker, mirroring `slide_tilt_response_scale`,
/// `viewmodel_sprint_response_scale` and `viewmodel_kick_recovery_scale`.
/// Always finite and positive, bounded [0.8, 1.3]. Pure.
pub fn viewmodel_strafe_lag_response_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon viewmodel strafe-lag easing step: scales positive finite `dt`
/// by [`viewmodel_strafe_lag_response_scale`]`(weapon_id)` and delegates to
/// [`viewmodel_strafe_lag_step`], preserving every guard of
/// `viewmodel_strafe_lag_step` (non-finite current snaps to the clamped
/// target or 0.0, non-finite target or non-finite/non-positive dt holds the
/// clamped current, clamp to the lag range, the 1e-6 target-zero snap)
/// while easing at `VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S *
/// viewmodel_strafe_lag_response_scale(weapon_id)` per second. Rifle and
/// unknown/empty ids reproduce [`viewmodel_strafe_lag_step`] exactly. Finite
/// and deterministic. Pure.
pub fn viewmodel_strafe_lag_step_for(current: f32, target: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * viewmodel_strafe_lag_response_scale(weapon_id)
    } else {
        dt
    };
    viewmodel_strafe_lag_step(current, target, scaled_dt)
}

// ---------------------------------------------------------------------------
// Viewmodel sprint pose: the gun lowers, pulls back and cants while sprinting
// ---------------------------------------------------------------------------

/// Downward offset (metres, camera up axis) of the viewmodel at full sprint
/// weight (`Viewmodel::sprint_pose == 1.0`): the gun drops 25 mm toward the
/// hip while sprinting. At weight 0.0 the offset is exactly 0.0 so the resting
/// pose is bit-identical.
pub const SPRINT_POSE_DOWN_M: f32 = 0.025;
/// Backward offset (metres, camera-forward axis, pulled toward the shoulder)
/// of the viewmodel at full sprint weight. At weight 0.0 the offset is
/// exactly 0.0 so the resting pose is bit-identical.
pub const SPRINT_POSE_BACK_M: f32 = 0.010;
/// Cant (radians about the view axis, local -Z) of the viewmodel at full
/// sprint weight, ~4.6 degrees. Small enough to read as a carry pose without
/// hiding the muzzle; at weight 0.0 the cant is exactly 0.0.
pub const SPRINT_POSE_ROLL_RAD: f32 = 0.08;
/// Exponential smoothing rate (weight per second) of
/// [`Viewmodel::sprint_pose`]: at 8.0 /s the weight eases from 0.0 to 1.0 in
/// 125 ms (and back to rest at the same pace when the sprint ends). The rate
/// is scaled per weapon by [`viewmodel_sprint_response_scale`] through
/// [`sprint_pose_step_for`], with the base 8.0 /s rate for rifle and
/// unknown/empty ids.
pub const SPRINT_POSE_RESPONSE_PER_S: f32 = 8.0;

/// Target sprint pose weight for a movement state: `1.0` while
/// [`MoveState::Sprint`], `0.0` for every other state (Walk, Airborne,
/// Sliding, Mantling, Dead). Pure and deterministic.
pub fn sprint_pose_target(move_state: MoveState) -> f32 {
    if move_state == MoveState::Sprint {
        1.0
    } else {
        0.0
    }
}

/// Advance the viewmodel sprint pose weight one frame toward `target` over
/// `dt` seconds: frame-rate-independent exponential smoothing at
/// [`SPRINT_POSE_RESPONSE_PER_S`], clamped to `0.0..=1.0`.
///
/// A non-finite `current` snaps to `target` clamped to `0.0..=1.0` when
/// `target` is finite (and to `0.0` otherwise) so a bad value cannot stick.
/// A non-finite `target` or `dt`, or `dt <= 0.0`, leaves `current` unchanged
/// (clamped to `0.0..=1.0`). Otherwise the step factor is
/// `(dt * SPRINT_POSE_RESPONSE_PER_S).clamp(0.0, 1.0)`, so a large `dt`
/// lands exactly on `target` without overshooting. Once the result is within
/// `1e-6` of the clamped target it snaps to that exact value, so the pose
/// settles bit-identically at `0.0` (rest) or `1.0` (full sprint) instead of
/// stalling on subnormal floats.
pub fn sprint_pose_step(current: f32, target: f32, dt: f32) -> f32 {
    if !current.is_finite() {
        return if target.is_finite() {
            target.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    if !target.is_finite() || !dt.is_finite() || dt <= 0.0 {
        return current.clamp(0.0, 1.0);
    }
    let k = (dt * SPRINT_POSE_RESPONSE_PER_S).clamp(0.0, 1.0);
    let next = (current + (target - current) * k).clamp(0.0, 1.0);
    let goal = target.clamp(0.0, 1.0);
    if (next - goal).abs() < 1e-6 {
        goal
    } else {
        next
    }
}

/// Per-weapon sprint-pose easing response multiplier: sniper 0.85, shotgun
/// 0.9, lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy weapons
/// ease into and out of the sprint carry pose a little slower while the SMG
/// snaps in and out quicker, mirroring `viewmodel_kick_recovery_scale`,
/// `cam_punch_recovery_scale` and `dry_fire_recovery_scale`. Always finite
/// and positive, bounded [0.8, 1.3]. Pure.
pub fn viewmodel_sprint_response_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon sprint-pose easing step: scales positive finite `dt` by
/// [`viewmodel_sprint_response_scale`]`(weapon_id)` and delegates to
/// [`sprint_pose_step`], preserving every guard of `sprint_pose_step`
/// (non-finite current/target, non-finite or non-positive dt, clamps, the
/// 1e-6 target snap) while easing at `SPRINT_POSE_RESPONSE_PER_S *
/// viewmodel_sprint_response_scale(weapon_id)` per second. Rifle and
/// unknown/empty ids reproduce [`sprint_pose_step`] exactly. Finite and
/// deterministic. Pure.
pub fn sprint_pose_step_for(current: f32, target: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * viewmodel_sprint_response_scale(weapon_id)
    } else {
        dt
    };
    sprint_pose_step(current, target, scaled_dt)
}

/// Per-weapon viewmodel sprint-pose amplitude multiplier (carry dip,
/// pull-back and cant scale together): sniper 1.2 (deepest carry pose),
/// lmg 1.15, shotgun 1.1, smg 0.85 (shallowest), rifle 1.0 baseline and
/// fallback for unknown/empty ids. Always finite and in [0.5, 1.5]. Pure.
pub fn viewmodel_sprint_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.2,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Display-time cubic smoothstep easing for the viewmodel sprint pose
/// weight: non-finite `weight` -> `0.0`; otherwise `w = weight.clamp(0.0, 1.0)`
/// and `w * w * (3.0 - 2.0 * w)`. Guards, endpoints and midpoint are preserved
/// (`0.0` -> `0.0`, `0.5` -> `0.5`, `1.0` -> `1.0`), with zero slope at rest
/// and full sprint so the carry pose settles softly into and out of the
/// sprint dip; a quarter weight eases to `0.15625` and three quarters to
/// `0.84375`. The raw [`LocalPlayer::sprint_pose`] weight is still smoothed
/// per frame via [`sprint_pose_step_for`] in `update_viewmodel`; only the
/// display weight is mapped through this helper via
/// [`viewmodel_sprint_pose_eased`]. Bounded `0.0..=1.0`, non-decreasing,
/// finite and deterministic. Pure.
pub fn viewmodel_sprint_weight_eased(weight: f32) -> f32 {
    if !weight.is_finite() {
        return 0.0;
    }
    let w = weight.clamp(0.0, 1.0);
    w * w * (3.0 - 2.0 * w)
}

/// Legacy linear per-weapon viewmodel sprint pose weight from the eased pose
/// `weight` (0.0 = rest, 1.0 = full sprint): non-finite weight yields exactly
/// 0.0, otherwise `weight.clamp(0.0, 1.0) * viewmodel_sprint_scale(weapon_id)`.
/// Exactly 0.0 at rest so the resting pose/rotation is unchanged; bounded
/// `0.0..=1.5`; finite and deterministic. Pure. Kept for compatibility and
/// tests; the runtime maps the display weight through the cubic smoothstep
/// [`viewmodel_sprint_weight_eased`] via [`viewmodel_sprint_pose_eased`].
#[allow(dead_code)] // legacy linear viewmodel sprint-pose curve kept for compatibility and tests; runtime uses viewmodel_sprint_pose_eased
pub fn viewmodel_sprint_pose(weight: f32, weapon_id: &str) -> f32 {
    if !weight.is_finite() {
        return 0.0;
    }
    weight.clamp(0.0, 1.0) * viewmodel_sprint_scale(weapon_id)
}

/// Per-weapon viewmodel sprint pose weight for runtime display from the eased
/// pose `weight` (0.0 = rest, 1.0 = full sprint): non-finite weight yields
/// exactly 0.0, otherwise
/// `viewmodel_sprint_weight_eased(weight) * viewmodel_sprint_scale(weapon_id)`.
/// This maps the display weight through the cubic smoothstep
/// [`viewmodel_sprint_weight_eased`] (zero slope at rest and full sprint,
/// midpoint preserved, quarter `0.15625` and three quarters `0.84375`) while
/// per-weapon scaling stays identical to the legacy linear
/// [`viewmodel_sprint_pose`]. Exactly 0.0 at rest so the resting pose/rotation
/// is unchanged; bounded `0.0..=1.5`; finite and deterministic. Pure.
pub fn viewmodel_sprint_pose_eased(weight: f32, weapon_id: &str) -> f32 {
    if !weight.is_finite() {
        return 0.0;
    }
    viewmodel_sprint_weight_eased(weight) * viewmodel_sprint_scale(weapon_id)
}

// ---------------------------------------------------------------------------
// Viewmodel air inertia lag: the gun trails slightly behind vertical motion
// ---------------------------------------------------------------------------

/// Peak vertical lag (metres, camera up axis, 10 mm) of the viewmodel while
/// airborne at [`VIEWMODEL_AIR_LAG_REF_SPEED_MPS`] of vertical speed (the
/// eased runtime target [`viewmodel_air_lag_target_eased`] saturates here,
/// as does the legacy linear [`viewmodel_air_lag_target`]). Jumping
/// upward yields a negative up offset (the gun lags downward); falling yields
/// a positive up offset (the gun lags upward). When grounded the lag is
/// exactly 0.0 so the resting weapon pose is bit-identical.
pub const VIEWMODEL_AIR_LAG_MAX_M: f32 = 0.010;
/// Vertical speed (metres per second) that produces the full
/// [`VIEWMODEL_AIR_LAG_MAX_M`] lag; faster vertical motion saturates.
pub const VIEWMODEL_AIR_LAG_REF_SPEED_MPS: f32 = 8.0;
/// Exponential smoothing rate (weight per second) of [`Viewmodel::air_lag`]:
/// at 9.0 /s the lag reaches ~95% of its target in ~0.33 s and eases back to
/// rest at the same pace when the player lands or dies. The rate is scaled per
/// weapon by [`viewmodel_air_lag_response_scale`] through
/// [`viewmodel_air_lag_step_for`], keeping this base rate for rifle, unknown
/// and empty ids.
pub const VIEWMODEL_AIR_LAG_RESPONSE_PER_S: f32 = 9.0;

/// Target camera-up-axis airborne lag offset (metres) for a signed vertical
/// speed: scale by `1.0 / VIEWMODEL_AIR_LAG_REF_SPEED_MPS`, clamp to
/// `-1.0..=1.0`, negate, and multiply by [`VIEWMODEL_AIR_LAG_MAX_M`]. Positive
/// vertical speed (jumping upward) yields a negative up offset, so the weapon
/// lags downward; negative vertical speed (falling) yields a positive up
/// offset. Grounded yields `0.0` regardless of speed, and non-finite speeds
/// yield `0.0`; the result is always finite and within
/// `-VIEWMODEL_AIR_LAG_MAX_M..=VIEWMODEL_AIR_LAG_MAX_M`.
///
/// This is the legacy linear target kept for compatibility and tests; the
/// runtime viewmodel eases toward [`viewmodel_air_lag_target_eased`].
#[allow(dead_code)]
pub fn viewmodel_air_lag_target(vertical_speed: f32, grounded: bool) -> f32 {
    if grounded || !vertical_speed.is_finite() {
        return 0.0;
    }
    -(vertical_speed / VIEWMODEL_AIR_LAG_REF_SPEED_MPS).clamp(-1.0, 1.0) * VIEWMODEL_AIR_LAG_MAX_M
}

/// Eased target camera-up-axis airborne lag offset (metres) for a signed
/// vertical speed, using a signed cubic smoothstep: normalize
/// `u = (vertical_speed / VIEWMODEL_AIR_LAG_REF_SPEED_MPS).clamp(-1.0, 1.0)`
/// and let `a = |u|`; the magnitude is `a * a * (3.0 - 2.0 * a)` and the
/// signed value keeps `u`'s sign (exactly `0.0` when `u == 0.0`), then negate
/// and multiply by [`VIEWMODEL_AIR_LAG_MAX_M`]. Positive vertical speed
/// (jumping upward) yields a negative up offset, so the weapon lags downward;
/// negative vertical speed (falling) yields a positive up offset, symmetric
/// about zero. Grounded yields exactly `0.0` regardless of speed and
/// non-finite speeds yield exactly `0.0`; the result is always finite and
/// within `-VIEWMODEL_AIR_LAG_MAX_M..=VIEWMODEL_AIR_LAG_MAX_M`, and the
/// saturated endpoints at `|vertical_speed| >= VIEWMODEL_AIR_LAG_REF_SPEED_MPS`
/// match the legacy linear target exactly (`-MAX` at `+REF`, `+MAX` at `-REF`)
/// with zero slope. The S-curve eases in gently from rest and flattens into
/// saturation: magnitudes are `0.15625 * MAX` at `0.25 * REF`, `0.5 * MAX`
/// at `0.5 * REF` and `0.84375 * MAX` at `0.75 * REF`, and the magnitude is
/// non-decreasing with `|vertical_speed|`. Pure, deterministic and finite.
pub fn viewmodel_air_lag_target_eased(vertical_speed: f32, grounded: bool) -> f32 {
    if grounded || !vertical_speed.is_finite() {
        return 0.0;
    }
    let u = (vertical_speed / VIEWMODEL_AIR_LAG_REF_SPEED_MPS).clamp(-1.0, 1.0);
    if u == 0.0 {
        return 0.0;
    }
    let a = u.abs();
    let m = a * a * (3.0 - 2.0 * a);
    let signed = if u < 0.0 { -m } else { m };
    -signed * VIEWMODEL_AIR_LAG_MAX_M
}

/// Advance the viewmodel air lag one frame toward `target` over `dt` seconds:
/// frame-rate-independent exponential smoothing at
/// [`VIEWMODEL_AIR_LAG_RESPONSE_PER_S`], clamped to
/// `-VIEWMODEL_AIR_LAG_MAX_M..=VIEWMODEL_AIR_LAG_MAX_M`.
///
/// A non-finite `current` snaps to `target` clamped to the lag range when
/// `target` is finite (and to `0.0` otherwise) so a bad value cannot stick.
/// A non-finite `target` or `dt`, or `dt <= 0.0`, leaves `current` unchanged
/// (clamped to the lag range). Otherwise the step factor is
/// `(dt * VIEWMODEL_AIR_LAG_RESPONSE_PER_S).clamp(0.0, 1.0)`, so a large `dt`
/// lands exactly on `target` without overshooting. When easing back to a
/// `0.0` target, once the result is within `1e-6 * VIEWMODEL_AIR_LAG_MAX_M`
/// (10 nanometres) it snaps to exactly `0.0`, so the resting pose settles
/// bit-identically instead of stalling on subnormal floats.
pub fn viewmodel_air_lag_step(current: f32, target: f32, dt: f32) -> f32 {
    if !current.is_finite() {
        return if target.is_finite() {
            target.clamp(-VIEWMODEL_AIR_LAG_MAX_M, VIEWMODEL_AIR_LAG_MAX_M)
        } else {
            0.0
        };
    }
    if !target.is_finite() || !dt.is_finite() || dt <= 0.0 {
        return current.clamp(-VIEWMODEL_AIR_LAG_MAX_M, VIEWMODEL_AIR_LAG_MAX_M);
    }
    let k = (dt * VIEWMODEL_AIR_LAG_RESPONSE_PER_S).clamp(0.0, 1.0);
    let next =
        (current + (target - current) * k).clamp(-VIEWMODEL_AIR_LAG_MAX_M, VIEWMODEL_AIR_LAG_MAX_M);
    if target == 0.0 && next.abs() <= VIEWMODEL_AIR_LAG_MAX_M * 1e-6 {
        0.0
    } else {
        next
    }
}

/// Per-weapon viewmodel airborne-lag easing response multiplier: sniper 0.85,
/// shotgun 0.9, lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy
/// weapons trail into and out of the airborne inertia lag a little slower
/// while the SMG snaps in and out quicker, mirroring
/// `viewmodel_strafe_lag_response_scale`, `strafe_lean_response_scale` and
/// `slide_tilt_response_scale`. Always finite and positive, bounded [0.8,
/// 1.3]. Pure.
pub fn viewmodel_air_lag_response_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon viewmodel airborne-lag easing step: scales positive finite `dt`
/// by [`viewmodel_air_lag_response_scale`]`(weapon_id)` and delegates to
/// [`viewmodel_air_lag_step`], preserving every guard of
/// `viewmodel_air_lag_step` (non-finite current snaps to the clamped target
/// or 0.0, non-finite target or non-finite/non-positive dt holds the clamped
/// current, clamp to the lag range, the 1e-6 target-zero snap) while easing
/// at `VIEWMODEL_AIR_LAG_RESPONSE_PER_S *
/// viewmodel_air_lag_response_scale(weapon_id)` per second. Rifle and
/// unknown/empty ids reproduce [`viewmodel_air_lag_step`] exactly. Finite and
/// deterministic. Pure.
pub fn viewmodel_air_lag_step_for(current: f32, target: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * viewmodel_air_lag_response_scale(weapon_id)
    } else {
        dt
    };
    viewmodel_air_lag_step(current, target, scaled_dt)
}

/// Vertical lift of the loot vanish burst above the decoded floor anchor.
/// Matches `loot_visual::LOOT_HOVER_Y = 0.30`, the crate hover height, so
/// the sparkle/dust pops where the crate visually floats.
pub const LOOT_VANISH_LIFT_Y: f32 = 0.30;

/// World-space anchor for the loot vanish burst: the decoded (cm -> m)
/// `LootSpawn` position plus [`LOOT_VANISH_LIFT_Y`] (same lift as the
/// hovering crate in `loot_visual.rs`). Pure and deterministic.
pub fn loot_vanish_pos(pos_cm: [i32; 3]) -> Vec3 {
    Vec3::new(
        dequantize_cm(pos_cm[0]),
        dequantize_cm(pos_cm[1]),
        dequantize_cm(pos_cm[2]),
    ) + Vec3::Y * LOOT_VANISH_LIFT_Y
}

/// How far ahead of the eye origin the muzzle smoke wisp spawns (metres),
/// just past the casing ejection offset so the puff reads at the muzzle.
pub const MUZZLE_SMOKE_FORWARD_M: f32 = 0.35;

/// World-space position for the per-shot muzzle smoke wisp: `origin` plus
/// the casing local offset `casing_off` plus `aim_dir` extended by
/// [`MUZZLE_SMOKE_FORWARD_M`]. Zero/non-finite aim falls back to `-Z`
/// (same convention as `casing_eject`); non-finite `origin` or `casing_off`
/// contribute zero, so the result is always finite.
pub fn muzzle_smoke_pos(origin: Vec3, casing_off: Vec3, aim_dir: Vec3) -> Vec3 {
    let origin = if origin.is_finite() {
        origin
    } else {
        Vec3::ZERO
    };
    let casing_off = if casing_off.is_finite() {
        casing_off
    } else {
        Vec3::ZERO
    };
    let dir = if aim_dir.is_finite() && aim_dir.length_squared() > 1e-12 {
        aim_dir.normalize()
    } else {
        Vec3::NEG_Z
    };
    origin + casing_off + dir * MUZZLE_SMOKE_FORWARD_M
}

#[allow(clippy::too_many_arguments)]
fn camera_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut motions: MessageReader<MouseMotion>,
    mut wheel: MessageReader<MouseWheel>,
    mut scroll: ResMut<WeaponScroll>,
    mut windows: Query<(&mut CursorOptions, &Window), With<PrimaryWindow>>,
    gamepads: Query<&Gamepad>,
    mut cam: ResMut<CameraState>,
    menu: Res<MenuState>,
    // Tracks whether the menu was hidden on the previous run of this system,
    // so entering gameplay with a controller connected can be detected as a
    // one-frame transition edge.
    mut menu_was_hidden: Local<bool>,
    // Settings mouse-sensitivity multiplier (menu.rs, persisted);
    // absent/invalid falls back to 1.0 == historical behaviour.
    user_settings: Option<Res<crate::menu::UserSettings>>,
) {
    let dt = time.delta_secs();
    let menu_hidden = menu.screen == MenuScreen::Hidden;
    let pad = gamepads.iter().next();
    let pad_connected = pad.is_some();
    let pad_confirm = pad.is_some_and(|p| p.just_pressed(GamepadButton::South));
    let entered_gameplay_with_pad = menu_hidden && !*menu_was_hidden && pad_connected;
    *menu_was_hidden = menu_hidden;
    for (mut cursor, _win) in windows.iter_mut() {
        if keys.just_pressed(KeyCode::Escape) && cam.locked {
            cam.locked = false;
            cursor.grab_mode = CursorGrabMode::None;
            cursor.visible = true;
        } else if pointer_capture_requested(
            menu_hidden,
            cam.locked,
            mouse.just_pressed(MouseButton::Left),
            entered_gameplay_with_pad,
            pad_confirm,
        ) {
            // Pointer lock engages only with the menu hidden (menu.rs
            // keeps the cursor free while any screen is up to make the
            // buttons clickable). Existing mouse click in-game still
            // captures; with a controller connected, entering gameplay
            // from a menu or pressing South (A) in-game also captures so
            // look and fire work without a mouse. Escape unlock is not
            // auto-overridden by stick/button holds (South/A is an edge).
            cam.locked = true;
            // Bevy 0.20 Window cursor API: CursorOptions.grab_mode on the
            // primary window entity (Locked; X11 falls back to Confined).
            cursor.grab_mode = CursorGrabMode::Locked;
            cursor.visible = false;
        }
    }
    let mut delta = Vec2::ZERO;
    for m in motions.read() {
        delta += m.delta;
    }
    if cam.locked {
        let sens_mult = user_settings
            .as_deref()
            .map(|u| u.persisted.mouse_sensitivity)
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(1.0);
        cam.yaw -= delta.x * MOUSE_SENS * sens_mult;
        cam.pitch = (cam.pitch - delta.y * MOUSE_SENS * sens_mult).clamp(-1.45, 1.45);
    }
    // Mouse wheel: only while pointer-locked in gameplay (menu hidden),
    // mirroring the mouse-look gate above. Notches accumulate in
    // `WeaponScroll.pending` for `fixed_tick` to consume; the clamp keeps
    // a scroll burst bounded without changing the cycle direction.
    for ev in wheel.read() {
        if cam.locked && menu.screen == MenuScreen::Hidden {
            let steps = wheel_notches(ev.y, matches!(ev.unit, MouseScrollUnit::Line));
            scroll.pending = (scroll.pending + steps).clamp(-8, 8);
        }
    }
    // Gamepad right stick: gated exactly like mouse look and the mouse
    // wheel above — only while pointer-locked in gameplay with no menu
    // screen up — so a connected controller cannot turn the view behind a
    // menu or with the cursor freed (Esc). Speed/direction come from the
    // pure `gamepad_look_delta` helper (2.4 rad/s, non-finite or
    // non-positive dt ignored, pitch clamped, yaw wrapped below).
    let pad_look = gamepad_look_allowed(cam.locked, menu.screen == MenuScreen::Hidden);
    if pad_look && let Some(pad) = gamepads.iter().next() {
        let rx = deadzone(pad.get(GamepadAxis::RightStickX).unwrap_or(0.0));
        let ry = deadzone(pad.get(GamepadAxis::RightStickY).unwrap_or(0.0));
        let (dyaw, dpitch) = gamepad_look_delta(rx, ry, dt, true);
        if dyaw != 0.0 || dpitch != 0.0 {
            cam.yaw += dyaw;
            cam.pitch = (cam.pitch + dpitch).clamp(-1.45, 1.45);
        }
    }
    cam.yaw = wrap_yaw(cam.yaw);
}

/// Tags the world camera spawned by main.rs `spawn_scene` (no marker
/// yet) as [`WorldCamera`] and sets its FOV to
/// [`WORLD_FOV_RAD`] (75°), distinct from the viewmodel camera's 55°.
#[allow(clippy::type_complexity)] // Bevy system Query tuple (ECS-injected params)
fn adopt_world_camera(
    mut commands: Commands,
    mut cameras: Query<
        (Entity, &mut Projection),
        (
            With<Camera3d>,
            Without<ViewmodelCamera>,
            Without<WorldCamera>,
        ),
    >,
) {
    for (entity, mut projection) in cameras.iter_mut() {
        *projection = Projection::from(PerspectiveProjection {
            fov: WORLD_FOV_RAD,
            ..default()
        });
        commands.entity(entity).insert(WorldCamera);
    }
}

/// Adopts the world Camera3d spawned in main.rs `spawn_scene` (tagged by
/// [`adopt_world_camera`]) and drives it from the predicted
/// state each frame. The viewmodel camera (same eye transform, own FOV)
/// is synced to the identical transform.
#[allow(clippy::type_complexity)] // Bevy system Query tuple (ECS-injected params)
fn update_camera(
    time: Res<Time>,
    world: Res<LocalWorld>,
    cam: Res<CameraState>,
    mut local: ResMut<LocalPlayer>,
    mut cameras: Query<
        (
            &mut Transform,
            Option<&WorldCamera>,
            Option<&ViewmodelCamera>,
        ),
        With<Camera3d>,
    >,
    mut world_fov: Query<&mut Projection, With<WorldCamera>>,
    // Settings base FOV (menu.rs, persisted); absent falls back to the
    // historical 75° so headless/test apps without it still work.
    user_settings: Option<Res<crate::menu::UserSettings>>,
) {
    let dt = time.delta_secs();
    // Visual (reconciliation) offset decays to zero over ~100 ms.
    if local.visual_offset.length_squared() > 1e-8 {
        let k = (1.0 - dt / RECON_DECAY_S).clamp(0.0, 1.0);
        local.visual_offset *= k;
        if local.visual_offset.length() < 0.002 {
            local.visual_offset = Vec3::ZERO;
        }
    }
    // Horizontal speed drives both the walk bob below and the sprint FOV kick.
    let hspeed = Vec3::new(local.state.vel.x, 0.0, local.state.vel.z).length();
    // Attached grapple pulls count vertical speed toward the FOV kick too,
    // so a straight-up yank still widens the view even with little hspeed.
    let fov_speed = fov_speed_with_grapple(
        hspeed,
        local.state.vel.y,
        local.state.grapple.phase == GrapplePhase::Attached,
    );
    // Landing camera dip + subtle walk bob: lower the eye by the decaying dip
    // offset, then add the speed-scaled vertical walk bob (up to
    // CAMERA_BOB_AMP_M at full sprint) plus the subtle side-to-side lateral
    // sway (up to CAMERA_BOB_LATERAL_AMP_M at full sprint, along the camera
    // right vector `(cos(yaw), 0, -sin(yaw))`) on top. Both cameras receive
    // this eye so the viewmodel follows the dip and bob. The raw
    // `local.land_dip` weight still decays linearly per frame; only the display
    // weight is mapped through the cubic smoothstep `land_dip_weight_eased`
    // (smoothstep(0) is exactly 0.0), so at land_dip 0.0 the dip offset is
    // exactly 0.0, and the bob and lateral sway are exactly 0.0 at rest, when
    // dead, or for non-finite inputs so the eye is unchanged. All three walk
    // terms use the cubic smoothstep `camera_bob_weight_eased` via
    // `camera_bob_offset_eased`, `camera_bob_lateral_offset` and
    // `camera_bob_roll_rad`, easing their amplitudes to zero slope at rest and
    // at full sprint while the legacy linear `camera_bob_offset` curve stays
    // unchanged. The vertical bob runs at `sin(2 * bob_phase)` while the
    // lateral sway and gentle roll run at the step frequency
    // `sin(bob_phase)` (in sync with the viewmodel's horizontal bob), so the
    // head traces a subtle figure-eight in sync with the weapon.
    let punch_w = cam_punch_weight_eased(local.cam_punch);
    let flinch_w = hit_flinch_weight_eased(local.hit_flinch);
    let dip_w = land_dip_weight_eased(local.land_dip);
    let bob = camera_bob_offset_eased(
        local.bob_phase,
        hspeed,
        world.cfg.sprint_speed,
        local.state.alive,
    );
    let bob_lateral = camera_bob_lateral_offset(
        local.bob_phase,
        hspeed,
        world.cfg.sprint_speed,
        local.state.alive,
    );
    let bob_roll = camera_bob_roll_rad(
        local.bob_phase,
        hspeed,
        world.cfg.sprint_speed,
        local.state.alive,
    );
    // Camera right vector at yaw 0 looks down -Z, so right is `(cos, 0, -sin)`.
    let bob_right = Vec3::new(cam.yaw.cos(), 0.0, -cam.yaw.sin());
    let eye = local.state.eye_pos() + local.visual_offset - Vec3::Y * landing_dip_offset(dip_w)
        + Vec3::Y * bob
        + bob_right * bob_lateral;
    // Strafe bank: ease the camera roll slightly into sideways movement
    // relative to the view yaw, relaxing back to upright when not strafing or
    // when dead. The easing rate scales per weapon (heavy guns bank a little
    // slower, the SMG snappier, rifle baseline), and the bank target uses the
    // cubic smoothstep `strafe_lean_target_eased`, so the target roll eases
    // with zero slope at rest and at the lateral speed clamp endpoints while
    // the per-frame smoothing and raw weights stay unchanged. At rest
    // strafe_lean is exactly 0.0.
    let lateral = strafe_lateral_speed(local.state.vel, cam.yaw);
    let lean_target = if local.state.alive {
        strafe_lean_target_eased(lateral)
    } else {
        0.0
    };
    local.strafe_lean = strafe_lean_step_for(local.strafe_lean, lean_target, dt, &local.weapon.id);
    // Hit flinch: decay the raw health-damage camera kick weight at a
    // per-weapon recovery rate (heavy weapons settle slower, the SMG quicker,
    // rifle baseline) in a linear per-frame step; only its display weight is
    // mapped through the cubic smoothstep `hit_flinch_weight_eased` before
    // applying its downward pitch offset and tiny roll below alongside
    // recoil, slide and strafe.
    local.hit_flinch = hit_flinch_decay_for(local.hit_flinch, dt, &local.weapon.id);
    // Camera recoil punch + slide tilt + strafe bank + walk-bob roll + hit
    // flinch: add the decaying upward pitch kick, tiny punch roll, the smoothed
    // slide lean roll, the subtle strafe bank roll, the gentle walk-bob roll
    // (up to CAMERA_BOB_ROLL_RAD at full sprint, at the step frequency
    // `sin(bob_phase)` alongside the lateral sway, using the same cubic
    // smoothstep `camera_bob_weight_eased` with zero slope at rest and full
    // sprint), and the decaying downward hit-flinch pitch + tiny roll on top
    // of the look angles. Both cameras get this rotation so the viewmodel stays
    // aligned with the eye. The raw `local.cam_punch`, `local.hit_flinch` and
    // `local.land_dip` weights still decay linearly per frame; only their
    // display weights are mapped through the cubic smoothstep helpers
    // `cam_punch_weight_eased`, `hit_flinch_weight_eased` and
    // `land_dip_weight_eased` before composing the visual offsets. Slide roll
    // is the exception on the raw-weight side: its display weight uses the
    // cubic smoothstep `slide_camera_roll_eased` (zero slope at upright and
    // full slide tilt, settling the lean in and out softly) while the raw
    // slide tilt smoothing via `slide_tilt_step_for` in `update_viewmodel`
    // stays unchanged. At punch 0.0, slide_tilt 0.0, strafe_lean 0.0,
    // hit_flinch 0.0, and at rest / zero speed / dead / non-finite inputs the
    // bob roll and all eased weights are exactly 0.0 (smoothstep(0) = 0), so
    // the offsets are exactly 0.0 and the rotation matches the plain look
    // rotation.
    let rotation = Quat::from_euler(
        EulerRot::YXZ,
        cam.yaw,
        cam.pitch + camera_punch_pitch(punch_w) + hit_flinch_pitch(flinch_w),
        camera_punch_roll(punch_w)
            + slide_camera_roll_eased(local.slide_tilt)
            + local.strafe_lean
            + bob_roll
            + hit_flinch_roll(flinch_w),
    );
    let mut saw_world = false;
    for (mut tf, world, viewmodel_cam) in cameras.iter_mut() {
        if viewmodel_cam.is_some() {
            // Viewmodel camera coincides with the world eye; only its
            // FOV/layers differ.
            tf.translation = eye;
            tf.rotation = rotation;
        } else if world.is_some() || !saw_world {
            saw_world = true;
            tf.translation = eye;
            tf.rotation = rotation;
        }
    }
    // Sprint FOV kick + recoil FOV punch: widen the world camera a touch at
    // speed for game feel, and add a subtle recoil FOV punch on top of the
    // speed target on each shot using the eased recoil display weight
    // (`fov_recoil_kick`, heavy-weapon peaks preserved). The recoil pulse is
    // zero at rest, so the resting/base FOV is unchanged; both terms are
    // smoothed by `fov_step_for`. While the grapple is attached, pulls also
    // count vertical speed toward the speed kick. Both the smoothing
    // response rate and the sprint kick depth scale per weapon via
    // `fov_step_for` / `speed_fov_for`: heavy guns widen deeper and settle a
    // little slower, the SMG shallower and quicker, rifle baseline. The
    // viewmodel camera keeps its fixed FOV so the weapon itself does not
    // visibly distort.
    let base_fov = user_base_fov(
        user_settings
            .as_deref()
            .map(|u| u.persisted.world_fov_deg)
            .unwrap_or(75.0),
    );
    let target = speed_fov_for(
        base_fov,
        fov_speed,
        world.cfg.walk_speed,
        world.cfg.sprint_speed,
        &local.weapon.id,
    ) + fov_recoil_kick(local.recoil);
    for mut projection in world_fov.iter_mut() {
        if let Projection::Perspective(p) = &mut *projection {
            p.fov = fov_step_for(p.fov, target, dt, &local.weapon.id);
        }
    }
}

fn camera_basis(tf: &Transform) -> (Vec3, Vec3, Vec3) {
    let r = tf.rotation;
    (
        r.mul_vec3(Vec3::NEG_Z),
        r.mul_vec3(Vec3::X),
        r.mul_vec3(Vec3::Y),
    )
}

fn weapon_tip(tf: &Transform) -> Vec3 {
    let (fwd, right, up) = camera_basis(tf);
    tf.translation + right * 0.28 - up * 0.20 + fwd * 0.85
}

// ---------------------------------------------------------------------------
// Viewmodel, muzzle flash, tracers, grapple rope
// ---------------------------------------------------------------------------

/// Peak downward drop (metres) of the viewmodel at the middle of a
/// reload. Small on purpose: the rifle is ~0.5 m from the eye, so 10 cm
/// reads as a clear "weapon leaves the sight line" dip without sweeping
/// it out of frame.
const RELOAD_DIP_DOWN_M: f32 = 0.10;
/// Peak rearward pull (metres): the dip also draws the weapon toward the
/// shoulder, which sells "the hand went to the magazine".
const RELOAD_DIP_BACK_M: f32 = 0.04;
/// Peak roll about the view axis (radians, ~20 deg). The weapon turns so
/// the top of the receiver tilts toward the player's left, the way a
/// magazine change cants the gun.
const RELOAD_ROLL_RAD: f32 = 0.35;
/// Peak nose-down pitch (radians, ~7 deg), applied inside the camera
/// frame so the muzzle drops rather than the whole gun spinning.
const RELOAD_PITCH_RAD: f32 = 0.12;

/// Reload dip weight, `0.0..=1.0`, for the viewmodel animation.
///
/// `reloading` is `LocalPlayer::reloading` (seconds of reload REMAINING,
/// `0` == idle) and `reload_s` is `WeaponDef::reload_s` (total duration).
/// Returns `0.0` whenever the weapon is not mid-reload — idle, invalid or
/// non-finite timers — so the viewmodel can sit at its exact rest pose.
/// Otherwise the reload progress `t = 1 - reloading / reload_s` is mapped
/// through `sin(pi * t)`: a smooth hump that is `0` on the first frame
/// (`reloading == reload_s`), `1` at the midpoint and `0` again on the
/// last frame before the timer clears, with zero velocity at both ends,
/// so the weapon eases down and back with no snap.
fn reload_dip(reloading: f32, reload_s: f32) -> f32 {
    // `reloading <= 0.0` is the idle sentinel; check finiteness first
    // because NaN fails every comparison. A zero/negative/NaN duration
    // has no progress to normalise against.
    if !reloading.is_finite() || !reload_s.is_finite() || reloading <= 0.0 || reload_s <= 0.0 {
        return 0.0;
    }
    // A timer longer than the duration (out-of-range input) clamps to
    // `t == 0` -> no dip instead of wrapping or going negative.
    let t = (1.0 - reloading / reload_s).clamp(0.0, 1.0);
    (std::f32::consts::PI * t).sin().clamp(0.0, 1.0)
}

/// View-axis roll (radians) for the reload animation: the dip weight
/// scaled by [`RELOAD_ROLL_RAD`]. Exactly `0.0` when not reloading, so
/// the rest rotation is unchanged.
fn reload_roll(reloading: f32, reload_s: f32) -> f32 {
    reload_dip(reloading, reload_s) * RELOAD_ROLL_RAD
}

/// Per-weapon viewmodel reload animation amplitude multiplier (dip and
/// roll scale together): sniper 1.25 (deepest dip/cant), lmg 1.15,
/// shotgun 1.1, smg 0.85 (shallowest), rifle 1.0 baseline and fallback
/// for unknown/empty ids. Always finite and in [0.5, 1.5]. Pure.
pub fn viewmodel_reload_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon viewmodel reload pose `(dip, roll)` weights at the current
/// reload state: `dip = reload_dip(reloading, reload_s) *
/// viewmodel_reload_scale(weapon_id)` and `roll =
/// reload_roll(reloading, reload_s) * viewmodel_reload_scale(weapon_id)`.
/// Both are exactly `(0.0, 0.0)` when not reloading or for invalid/
/// non-finite reload values (rest pose unchanged); otherwise dip is in
/// `0.0..=1.5` and roll in `0.0..=1.5 * RELOAD_ROLL_RAD`. Finite and
/// deterministic. Pure.
pub fn viewmodel_reload_pose(reloading: f32, reload_s: f32, weapon_id: &str) -> (f32, f32) {
    let scale = viewmodel_reload_scale(weapon_id);
    (
        reload_dip(reloading, reload_s) * scale,
        reload_roll(reloading, reload_s) * scale,
    )
}

/// Total duration (seconds) of the weapon switch dip/raise: the old gun
/// drops away and the new one comes back up over roughly a fifth of a
/// second. Short enough to feel snappy between shots, long enough to be
/// read as a deliberate swap rather than a flicker.
const SWITCH_ANIM_S: f32 = 0.22;
/// Peak downward drop (metres) of the viewmodel at the middle of a
/// switch. Slightly deeper than the reload dip: the gun drops mostly
/// out of the sight line while the hands swap weapons.
const SWITCH_DIP_M: f32 = 0.16;
/// Peak rearward pull (metres) during the switch, drawing the weapon
/// back toward the body as it drops.
const SWITCH_BACK_M: f32 = 0.06;
/// Peak roll about the view axis (radians, ~12.6 deg): a small sideways
/// cant so the raise reads as the hand swinging the fresh gun up.
const SWITCH_ROLL_RAD: f32 = 0.22;

/// Weapon switch dip weight, `0.0..=1.0`, for the viewmodel animation.
///
/// `timer` is the seconds remaining on [`SWITCH_ANIM_S`] (`0` == at
/// rest) and `duration` is the total window. Returns `0.0` for idle or
/// invalid (non-finite, zero/negative duration) inputs so the viewmodel
/// sits at its exact rest pose. Otherwise the progress
/// `p = 1 - timer / duration` is mapped through `sin(pi * p)`: `0` at
/// the switch instant, `1` at the midpoint (weapon fully lowered) and
/// `0` again as the timer expires (weapon fully raised), with zero
/// velocity at both ends so the swap eases in and out.
fn switch_dip(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return 0.0;
    }
    // Out-of-range timers clamp to the ends of the curve instead of
    // wrapping: > duration gives p == 0 (no dip), <= 0 was handled above.
    let p = (1.0 - timer / duration).clamp(0.0, 1.0);
    (std::f32::consts::PI * p).sin().clamp(0.0, 1.0)
}

/// Per-weapon viewmodel weapon-switch amplitude multiplier (switch dip,
/// pull-back and roll scale together): sniper 1.2 (deepest swing),
/// lmg 1.15, shotgun 1.1, smg 0.85 (shallowest), rifle 1.0 baseline and
/// fallback for unknown/empty ids. Always finite and in [0.5, 1.5]. Pure.
pub fn viewmodel_switch_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.2,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon viewmodel switch weight at the current switch `timer`
/// (seconds remaining on `duration`): `switch_dip(timer, duration) *
/// viewmodel_switch_scale(weapon_id)`. Exactly `0.0` when at rest or for
/// invalid/non-finite timer/duration inputs (rest pose unchanged);
/// otherwise bounded `0.0..=1.5`. Finite and deterministic. Pure.
pub fn viewmodel_switch_pose(switch_timer: f32, duration: f32, weapon_id: &str) -> f32 {
    switch_dip(switch_timer, duration) * viewmodel_switch_scale(weapon_id)
}

/// Per-weapon viewmodel weapon-switch duration multiplier: sniper 1.15
/// (slowest raise), lmg 1.1, shotgun 1.05, smg 0.85 (snappiest), rifle 1.0
/// baseline and fallback for unknown/empty ids. Always finite and in
/// [0.5, 1.5]. Pure.
pub fn viewmodel_switch_duration_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.15,
        "lmg" => 1.1,
        "shotgun" => 1.05,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Weapon-switch animation duration in seconds for `weapon_id`:
/// `SWITCH_ANIM_S * viewmodel_switch_duration_scale(weapon_id)` (rifle
/// baseline 0.22 s, sniper 0.253 s, smg 0.187 s). Always finite and
/// positive. Pure.
pub fn viewmodel_switch_duration(weapon_id: &str) -> f32 {
    SWITCH_ANIM_S * viewmodel_switch_duration_scale(weapon_id)
}

/// Advance the switch timer by one frame and restart it when the
/// equipped weapon id changes.
///
/// Steady state decays the remaining timer toward `0.0` (never
/// negative). If we have seen a previous weapon (`prev_weapon` is
/// `Some`) and it differs from `now_weapon`, the timer is restarted at
/// the newly equipped weapon's window [`viewmodel_switch_duration`]
/// (sniper raises slowest, lmg and shotgun slightly slower, smg snappier,
/// rifle/unknown ids use the 0.22 s baseline), even if a previous switch
/// animation was still running, so rapid swaps always play the full raise.
/// `prev_weapon == None` is the first frame after startup (or a respawn
/// reset): it only initializes `last_weapon` and must not animate. A
/// non-finite `dt` (clock glitch) neither decays into NaN nor restarts the
/// timer — the current finite timer is clamped into the current weapon's
/// window and returned. Incoming timers are clamped to the current
/// weapon's window so a slower weapon's longer timer never overhangs a
/// faster weapon.
fn next_switch_timer(
    current_timer: f32,
    prev_weapon: Option<&str>,
    now_weapon: &str,
    dt: f32,
) -> f32 {
    let duration = viewmodel_switch_duration(now_weapon);
    let current = if current_timer.is_finite() {
        current_timer.clamp(0.0, duration)
    } else {
        0.0
    };
    // No previous id yet (first frame / startup): only initialize
    // `last_weapon`, never animate.
    let Some(prev) = prev_weapon else {
        return 0.0;
    };
    if !dt.is_finite() {
        return current;
    }
    if prev != now_weapon {
        duration
    } else {
        (current - dt.max(0.0)).max(0.0)
    }
}

/// Look-sway lag distance (metres) per radian of per-frame camera look
/// delta: the weapon trails the view direction by this much per radian
/// of yaw/pitch change, then eases back to rest. Used by both the legacy
/// linear [`sway_target`] (kept for compatibility and tests) and the eased
/// runtime target [`sway_target_eased`], whose signed cubic smoothstep
/// response reaches full deflection at `SWAY_MAX_M / SWAY_GAIN_M_PER_RAD`.
const SWAY_GAIN_M_PER_RAD: f32 = 0.25;
/// Hard clamp (metres) on each component of the look-sway offset so a
/// huge single-frame camera snap (teleport, cutscene) never throws the
/// weapon out of the sight line. Shared by the legacy linear [`sway_target`]
/// (clamps the raw offset) and the runtime [`sway_target_eased`] (clamps the
/// normalized response to `-1.0..=1.0` before the cubic smoothstep and
/// rescales by this value).
const SWAY_MAX_M: f32 = 0.035;
/// Settle/track rate (per second) of the sway spring-free exponential:
/// per frame the offset moves `dt * SWAY_RESPONSE_PER_S` of the way to
/// its target, reaching the target in ~1/12 s at the latest. The rate is
/// scaled per weapon by [`viewmodel_sway_response_scale`] through
/// [`sway_step_for`] (base 12.0/s for rifle/unknown/empty ids).
const SWAY_RESPONSE_PER_S: f32 = 12.0;

/// Target look-sway offsets `(right_m, up_m)` in the camera frame (metres)
/// for one frame of camera look delta `(dyaw, dpitch)` in radians.
///
/// Mouse right decreases yaw (camera turns right, the world slides left),
/// so the gun appears to lag left: a negative right offset. Mouse up
/// increases pitch (looking up), so the gun appears to drag down: a
/// negative up offset. Each component scales linearly with look speed
/// and clamps to [`SWAY_MAX_M`]. Non-finite input yields `(0.0, 0.0)`.
///
/// Legacy linear target kept for compatibility and tests; the runtime
/// viewmodel eases toward [`sway_target_eased`].
#[allow(dead_code)] // legacy linear viewmodel sway target kept for compatibility and tests; runtime uses sway_target_eased
fn sway_target(dyaw: f32, dpitch: f32) -> (f32, f32) {
    if !dyaw.is_finite() || !dpitch.is_finite() {
        return (0.0, 0.0);
    }
    let right_m = (dyaw * SWAY_GAIN_M_PER_RAD).clamp(-SWAY_MAX_M, SWAY_MAX_M);
    let up_m = (-dpitch * SWAY_GAIN_M_PER_RAD).clamp(-SWAY_MAX_M, SWAY_MAX_M);
    (right_m, up_m)
}

/// Eased target look-sway offsets `(right_m, up_m)` in the camera frame
/// (metres) for one frame of camera look delta `(dyaw, dpitch)` in radians,
/// using a signed cubic smoothstep per axis.
///
/// Non-finite input on either axis yields exactly `(0.0, 0.0)`. Otherwise
/// each axis normalizes its raw response to `r = (delta *
/// SWAY_GAIN_M_PER_RAD / SWAY_MAX_M).clamp(-1.0, 1.0)` with `delta = dyaw`
/// for the right axis and `delta = -dpitch` for the up axis (mouse right
/// decreases yaw so the gun lags left, negative right; mouse up increases
/// pitch so the gun drags down, negative up), applies the odd-symmetric
/// cubic smoothstep `r * |r| * (3.0 - 2.0 * |r|)` (sign preserved per axis,
/// exactly `0.0` at zero delta), and rescales by [`SWAY_MAX_M`]. The
/// response has zero slope at rest and at the clamp, reaching full
/// deflection at `|delta| = SWAY_MAX_M / SWAY_GAIN_M_PER_RAD` (0.14 rad):
/// magnitudes are `0.15625 * SWAY_MAX_M` at a quarter of full deflection,
/// `0.5 * SWAY_MAX_M` at half (matching [`sway_target`]) and
/// `0.84375 * SWAY_MAX_M` at three quarters, with full-deflection and
/// beyond endpoints identical to the legacy clamp. Bounded per component
/// `-SWAY_MAX_M..=SWAY_MAX_M`, odd-symmetric per axis, monotone (right_m
/// non-decreasing in `dyaw`, up_m non-increasing in `dpitch`), finite,
/// deterministic and pure.
pub fn sway_target_eased(dyaw: f32, dpitch: f32) -> (f32, f32) {
    if !dyaw.is_finite() || !dpitch.is_finite() {
        return (0.0, 0.0);
    }
    let yaw_r = (dyaw * SWAY_GAIN_M_PER_RAD / SWAY_MAX_M).clamp(-1.0, 1.0);
    let right_m = yaw_r * yaw_r.abs() * (3.0 - 2.0 * yaw_r.abs()) * SWAY_MAX_M;
    let pitch_r = (-dpitch * SWAY_GAIN_M_PER_RAD / SWAY_MAX_M).clamp(-1.0, 1.0);
    let up_m = pitch_r * pitch_r.abs() * (3.0 - 2.0 * pitch_r.abs()) * SWAY_MAX_M;
    (right_m, up_m)
}

/// Advance one look-sway component from `current` toward `target` by one
/// frame of `dt` seconds using a frame-rate-independent exponential step:
/// `current + (target - current) * clamp(dt * SWAY_RESPONSE_PER_S, 0, 1)`.
///
/// `dt <= 0.0` or a non-finite `dt` leaves a finite `current` unchanged;
/// a large `dt` lands exactly on `target`. A non-finite `current` snaps
/// to `target`, and a non-finite `target` leaves a finite `current`
/// untouched, so a glitchy clock or camera value can never poison the
/// sway state with NaN.
fn sway_step(current: f32, target: f32, dt: f32) -> f32 {
    if !current.is_finite() {
        return if target.is_finite() { target } else { 0.0 };
    }
    if !target.is_finite() {
        return current;
    }
    if !dt.is_finite() || dt <= 0.0 {
        return current;
    }
    let alpha = (dt * SWAY_RESPONSE_PER_S).clamp(0.0, 1.0);
    if alpha >= 1.0 {
        target
    } else {
        current + (target - current) * alpha
    }
}

/// Per-weapon viewmodel look-sway easing response multiplier: sniper 0.85,
/// shotgun 0.9, lmg 0.95, smg 1.25, rifle and unknown/empty ids 1.0. Heavy
/// weapons' look sway follows and settles a little slower while the SMG's
/// snaps quicker, mirroring `viewmodel_air_lag_response_scale`,
/// `viewmodel_strafe_lag_response_scale` and `strafe_lean_response_scale`.
/// Always finite and positive, bounded [0.8, 1.3]. Pure.
pub fn viewmodel_sway_response_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.85,
        "shotgun" => 0.9,
        "lmg" => 0.95,
        "smg" => 1.25,
        _ => 1.0,
    }
}

/// Per-weapon look-sway easing step for one component: scales positive
/// finite `dt` by [`viewmodel_sway_response_scale`]`(weapon_id)` and
/// delegates to [`sway_step`], preserving every guard of `sway_step`
/// (non-finite current snaps to the finite target or 0.0, non-finite target
/// or non-finite/non-positive dt holds the current, large dt lands exactly
/// on the target) while easing at `SWAY_RESPONSE_PER_S *
/// viewmodel_sway_response_scale(weapon_id)` per second. Rifle and
/// unknown/empty ids reproduce [`sway_step`] exactly. Finite and
/// deterministic. Pure.
pub fn sway_step_for(current: f32, target: f32, dt: f32, weapon_id: &str) -> f32 {
    let scaled_dt = if dt.is_finite() && dt > 0.0 {
        dt * viewmodel_sway_response_scale(weapon_id)
    } else {
        dt
    };
    sway_step(current, target, scaled_dt)
}

/// Per-weapon viewmodel inertia/lag amplitude multiplier (look sway,
/// strafe lag and airborne lag scale together): sniper 1.2 (most trailing),
/// lmg 1.15, shotgun 1.1, smg 0.85 (snappiest), rifle 1.0 baseline and
/// fallback for unknown/empty ids. Always finite and in [0.5, 1.5]. Pure.
pub fn viewmodel_lag_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.2,
        "lmg" => 1.15,
        "shotgun" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon scaled viewmodel lag offset (metres) for `offset` (strafe or
/// airborne lag): non-finite `offset` yields `0.0`, otherwise
/// `offset * viewmodel_lag_scale(weapon_id)`. Exactly `0.0` at rest. Finite
/// and deterministic. Pure.
pub fn viewmodel_lag_offset(offset: f32, weapon_id: &str) -> f32 {
    if !offset.is_finite() {
        return 0.0;
    }
    offset * viewmodel_lag_scale(weapon_id)
}

/// Per-weapon scaled look-sway offsets `(right_m, up_m)`: each component
/// passed through [`viewmodel_lag_offset`], so non-finite components yield
/// `0.0`, rest zeros stay exactly zero, and outputs are bounded
/// `|right_m| <= SWAY_MAX_M * 1.5`, `|up_m| <= SWAY_MAX_M * 1.5`. Finite and
/// deterministic. Pure.
pub fn viewmodel_sway_offsets(sway_x: f32, sway_y: f32, weapon_id: &str) -> (f32, f32) {
    (
        viewmodel_lag_offset(sway_x, weapon_id),
        viewmodel_lag_offset(sway_y, weapon_id),
    )
}

/// Peak right-axis amplitude (metres) of the idle breathing sway at a
/// complete standstill. Tiny on purpose (~4 mm at ~0.5 m from the eye):
/// enough to keep the weapon feeling held rather than frozen to the
/// camera, without visibly disturbing the sight picture.
pub const IDLE_SWAY_AMP_M: f32 = 0.004;
/// Horizontal angular rate (radians/second) of the idle breathing drift.
/// Deliberately different from [`IDLE_SWAY_RATE_Y`] so the combined
/// motion traces a slow Lissajous figure-eight/ellipse instead of a flat
/// straight-line wobble. The base rate is scaled per weapon by
/// [`viewmodel_idle_rate_scale`] through [`viewmodel_idle_sway_for_eased`]
/// (and the legacy [`viewmodel_idle_sway_for`]); the base rate applies to
/// rifle/unknown/empty ids.
pub const IDLE_SWAY_RATE_X: f32 = 1.3;
/// Vertical angular rate (radians/second) of the idle breathing drift.
/// Incommensurate with [`IDLE_SWAY_RATE_X`] so the pattern never repeats
/// exactly and reads as organic breathing. The base rate is scaled per weapon
/// by [`viewmodel_idle_rate_scale`] through [`viewmodel_idle_sway_for_eased`]
/// (and the legacy [`viewmodel_idle_sway_for`]); the base rate applies to
/// rifle/unknown/empty ids.
pub const IDLE_SWAY_RATE_Y: f32 = 1.9;
/// Vertical amplitude as a fraction of [`IDLE_SWAY_AMP_M`]: the chest
/// rises a little less than the weapon drifts sideways, keeping the
/// motion subtle in the sight line.
pub const IDLE_SWAY_UP_FACTOR: f32 = 0.6;

/// Movement fade weight for the eased idle breathing sway: `1.0` at a
/// complete standstill, `0.0` at full sprint movement, and a cubic
/// smoothstep of the remaining standstill fraction in between. Non-finite
/// `moving_amt` yields `0.0` (treated as fully moving, matching the legacy
/// [`idle_sway`] guard); out-of-range finite movement clamps into `0.0..=1.0`.
/// The curve has zero slope at standstill and at full movement, stays
/// bounded `0.0..=1.0` and is non-increasing in `moving_amt`. Finite and
/// deterministic. Pure.
pub fn idle_sway_weight_eased(moving_amt: f32) -> f32 {
    if !moving_amt.is_finite() {
        return 0.0;
    }
    let moving = moving_amt.clamp(0.0, 1.0);
    let remaining = 1.0 - moving;
    remaining * remaining * (3.0 - 2.0 * remaining)
}

/// Idle breathing sway offsets `(right_m, up_m)` in the camera frame
/// (metres) at elapsed time `t` seconds for movement amount
/// `moving_amt` (`0.0` == standing still, `1.0` == full sprint).
///
/// Two different rates ([`IDLE_SWAY_RATE_X`] and [`IDLE_SWAY_RATE_Y`])
/// produce a slow Lissajous figure-eight/elliptical drift. The offset is
/// exactly zero at `t == 0.0` and uses the legacy linear fade with
/// `1 - moving_amt` (kept for compatibility and tests; runtime uses
/// [`idle_sway_eased`]), so it fades to exactly zero at full movement where
/// the walk bob already dominates. Non-finite time yields `(0.0, 0.0)`.
/// Non-finite movement is treated as fully moving (`1.0`) so a bad value can
/// never add extra sway; out-of-range movement clamps into `0.0..=1.0`.
#[allow(dead_code)]
// legacy linear idle-sway fade kept for compatibility and tests; runtime uses idle_sway_eased
pub fn idle_sway(t: f32, moving_amt: f32) -> (f32, f32) {
    if !t.is_finite() {
        return (0.0, 0.0);
    }
    let moving = if moving_amt.is_finite() {
        moving_amt.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let scale = 1.0 - moving;
    let right_m = (t * IDLE_SWAY_RATE_X).sin() * IDLE_SWAY_AMP_M * scale;
    let up_m = (t * IDLE_SWAY_RATE_Y).sin() * IDLE_SWAY_AMP_M * IDLE_SWAY_UP_FACTOR * scale;
    (right_m, up_m)
}

/// Eased idle breathing sway offsets `(right_m, up_m)` in the camera frame
/// (metres) at elapsed time `t` seconds for movement amount
/// `moving_amt` (`0.0` == standing still, `1.0` == full sprint).
///
/// Same Lissajous drift as [`idle_sway`], but the movement fade weight comes
/// from the cubic smoothstep [`idle_sway_weight_eased`] instead of the legacy
/// linear `1 - moving_amt`, so the sway holds stronger near standstill and
/// fades out sooner near sprint with zero slope at both endpoints. Still
/// exactly zero at `t == 0.0` and at `moving_amt >= 1.0`, and for non-finite
/// `t` or `moving_amt`; matches [`idle_sway`] at movement `0.0`, `0.5` and
/// `1.0`. Bounded `|right_m| <= IDLE_SWAY_AMP_M`, `|up_m| <= IDLE_SWAY_AMP_M *
/// IDLE_SWAY_UP_FACTOR`. Finite and deterministic. Pure.
pub fn idle_sway_eased(t: f32, moving_amt: f32) -> (f32, f32) {
    if !t.is_finite() {
        return (0.0, 0.0);
    }
    let scale = idle_sway_weight_eased(moving_amt);
    let right_m = (t * IDLE_SWAY_RATE_X).sin() * IDLE_SWAY_AMP_M * scale;
    let up_m = (t * IDLE_SWAY_RATE_Y).sin() * IDLE_SWAY_AMP_M * IDLE_SWAY_UP_FACTOR * scale;
    (right_m, up_m)
}

/// Per-weapon viewmodel idle-sway amplitude multiplier: sniper 0.75
/// (steadiest), lmg 0.85, shotgun 0.9, smg 1.15 (liveliest), rifle 1.0 and
/// fallback for unknown/empty ids. Always finite and in [0.5, 1.5]. Pure.
pub fn viewmodel_idle_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.75,
        "lmg" => 0.85,
        "shotgun" => 0.9,
        "smg" => 1.15,
        _ => 1.0,
    }
}

/// Per-weapon idle breathing sway offsets `(right_m, up_m)` in metres:
/// [`idle_sway`]`(t, moving_amt)` multiplied componentwise by
/// [`viewmodel_idle_scale`]`(weapon_id)`. Preserves every guard of
/// `idle_sway`: non-finite `t` or non-finite `moving_amt` -> `(0.0, 0.0)`,
/// exactly zero at `t == 0.0` and at `moving_amt >= 1.0`; otherwise bounded
/// `|right_m| <= IDLE_SWAY_AMP_M * 1.5`, `|up_m| <= IDLE_SWAY_AMP_M *
/// IDLE_SWAY_UP_FACTOR * 1.5`. Finite and deterministic. Pure. Uses the base
/// idle rates; the legacy [`viewmodel_idle_sway_for`] and the eased runtime
/// variant [`viewmodel_idle_sway_for_eased`] also scale the rate per weapon.
#[allow(dead_code)]
// legacy linear idle-sway fade kept for compatibility and tests; runtime uses viewmodel_idle_sway_eased
pub fn viewmodel_idle_sway(t: f32, moving_amt: f32, weapon_id: &str) -> (f32, f32) {
    let (right_m, up_m) = idle_sway(t, moving_amt);
    let scale = viewmodel_idle_scale(weapon_id);
    (right_m * scale, up_m * scale)
}

/// Per-weapon eased idle breathing sway offsets `(right_m, up_m)` in metres:
/// [`idle_sway_eased`]`(t, moving_amt)` multiplied componentwise by
/// [`viewmodel_idle_scale`]`(weapon_id)`. Preserves every guard of
/// `idle_sway_eased`: non-finite `t` or non-finite `moving_amt` -> `(0.0, 0.0)`,
/// exactly zero at `t == 0.0` and at `moving_amt >= 1.0`; otherwise bounded
/// `|right_m| <= IDLE_SWAY_AMP_M * 1.5`, `|up_m| <= IDLE_SWAY_AMP_M *
/// IDLE_SWAY_UP_FACTOR * 1.5`. Finite and deterministic. Pure. Uses the base
/// idle rates; [`viewmodel_idle_sway_for_eased`] is the runtime variant that
/// also scales the rate per weapon.
pub fn viewmodel_idle_sway_eased(t: f32, moving_amt: f32, weapon_id: &str) -> (f32, f32) {
    let (right_m, up_m) = idle_sway_eased(t, moving_amt);
    let scale = viewmodel_idle_scale(weapon_id);
    (right_m * scale, up_m * scale)
}

/// Per-weapon viewmodel idle-sway rate multiplier: sniper 0.8, shotgun
/// 0.85, lmg 0.9, smg 1.3, rifle and unknown/empty ids 1.0. Heavy weapons
/// breathe slower and calmer while the SMG drifts a little quicker,
/// matching the pulse-rate mapping used by low-ammo and equip-toast pulses.
/// Always finite and positive, bounded [0.8, 1.3]. Pure.
pub fn viewmodel_idle_rate_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.8,
        "shotgun" => 0.85,
        "lmg" => 0.9,
        "smg" => 1.3,
        _ => 1.0,
    }
}

/// Per-weapon idle breathing sway offsets `(right_m, up_m)` in metres with
/// the per-weapon rate: delegates exactly to [`viewmodel_idle_sway`] when
/// `viewmodel_idle_rate_scale(weapon_id) == 1.0` (rifle/unknown/empty);
/// otherwise evaluates [`idle_sway`]`(t * viewmodel_idle_rate_scale(weapon_id),
/// moving_amt)` and multiplies componentwise by
/// [`viewmodel_idle_scale`]`(weapon_id)`. Preserves every guard of
/// `idle_sway`: non-finite `t` or non-finite `moving_amt` -> `(0.0, 0.0)`,
/// exactly zero at `t == 0.0` and at `moving_amt >= 1.0`; bounded
/// `|right_m| <= IDLE_SWAY_AMP_M * viewmodel_idle_scale(weapon_id)` and
/// `|up_m| <= IDLE_SWAY_AMP_M * IDLE_SWAY_UP_FACTOR *
/// viewmodel_idle_scale(weapon_id)`. Finite and deterministic. Pure. Keeps
/// the legacy linear movement fade for compatibility and tests; runtime uses
/// [`viewmodel_idle_sway_for_eased`].
#[allow(dead_code)]
// legacy linear idle-sway fade kept for compatibility and tests; runtime uses viewmodel_idle_sway_for_eased
pub fn viewmodel_idle_sway_for(t: f32, moving_amt: f32, weapon_id: &str) -> (f32, f32) {
    if viewmodel_idle_rate_scale(weapon_id) == 1.0 {
        return viewmodel_idle_sway(t, moving_amt, weapon_id);
    }
    let (right_m, up_m) = idle_sway(t * viewmodel_idle_rate_scale(weapon_id), moving_amt);
    let scale = viewmodel_idle_scale(weapon_id);
    (right_m * scale, up_m * scale)
}

/// Per-weapon eased idle breathing sway offsets `(right_m, up_m)` in metres
/// with the per-weapon rate: delegates exactly to [`viewmodel_idle_sway_eased`]
/// when `viewmodel_idle_rate_scale(weapon_id) == 1.0` (rifle/unknown/empty);
/// otherwise evaluates [`idle_sway_eased`]`(t *
/// viewmodel_idle_rate_scale(weapon_id), moving_amt)` and multiplies
/// componentwise by [`viewmodel_idle_scale`]`(weapon_id)`. Preserves every
/// guard of `idle_sway_eased`: non-finite `t` or non-finite `moving_amt` ->
/// `(0.0, 0.0)`, exactly zero at `t == 0.0` and at `moving_amt >= 1.0`;
/// bounded `|right_m| <= IDLE_SWAY_AMP_M * viewmodel_idle_scale(weapon_id)`
/// and `|up_m| <= IDLE_SWAY_AMP_M * IDLE_SWAY_UP_FACTOR *
/// viewmodel_idle_scale(weapon_id)`. Finite and deterministic. Pure.
pub fn viewmodel_idle_sway_for_eased(t: f32, moving_amt: f32, weapon_id: &str) -> (f32, f32) {
    if viewmodel_idle_rate_scale(weapon_id) == 1.0 {
        return viewmodel_idle_sway_eased(t, moving_amt, weapon_id);
    }
    let (right_m, up_m) = idle_sway_eased(t * viewmodel_idle_rate_scale(weapon_id), moving_amt);
    let scale = viewmodel_idle_scale(weapon_id);
    (right_m * scale, up_m * scale)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy system params / Query tuple
fn update_viewmodel(
    time: Res<Time>,
    mut local: ResMut<LocalPlayer>,
    mut viewmodel: ResMut<Viewmodel>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    cam: Res<CameraState>,
    // One Transform query (camera found via Option<&Camera3d>): separate
    // &Transform and &mut Transform queries in one system conflict (B0001).
    // Prefer the world camera for the viewmodel anchor transform.
    mut transforms: Query<(
        &mut Transform,
        Option<&Camera3d>,
        Option<&WorldCamera>,
        Option<&ViewmodelCamera>,
    )>,
    mut visibility: Query<&mut Visibility>,
    mut lights: Query<&mut PointLight>,
) {
    let dt = time.delta_secs();
    local.recoil = viewmodel_kick_decay(local.recoil, dt, &local.weapon.id);
    local.cam_punch = cam_punch_decay(local.cam_punch, dt, &local.weapon.id);
    local.land_dip = land_dip_decay_for(local.land_dip, dt, &local.weapon.id);
    local.dry_fire_kick = dry_fire_kick_decay_for(local.dry_fire_kick, dt, &local.weapon.id);
    // Per-weapon easing rate: heavy guns lean in/out a little slower, SMG
    // snaps quicker, rifle baseline.
    local.slide_tilt = slide_tilt_step_for(
        local.slide_tilt,
        slide_tilt_target(local.state.move_state),
        dt,
        &local.weapon.id,
    );
    local.muzzle_timer = (local.muzzle_timer - dt).max(0.0);
    local.hitmarker_timer = (local.hitmarker_timer - dt).max(0.0);
    if local.hitmarker_timer <= 0.0 {
        local.tentative_hitmarker = false;
    }
    local.grapple_rejected_timer = (local.grapple_rejected_timer - dt).max(0.0);
    // Weapon switch / pickup: recolor the shared part materials to the
    // equipped weapon's finish. Steady state is one string compare.
    if viewmodel.applied_finish.as_deref() != Some(local.weapon.id.as_str()) {
        apply_weapon_finish(&mut viewmodel, &mut materials, &local.weapon.id);
        // Keep the muzzle light in the same per-weapon hue, reach and
        // intensity family as the tracer and muzzle-flash materials (seeded
        // for the rifle in setup). The live flicker tint below overlays this
        // weapon hue per frame.
        if let Some(light_e) = viewmodel.muzzle_light
            && let Ok(mut pl) = lights.get_mut(light_e)
        {
            pl.color = muzzle_light_color(&local.weapon.id);
            pl.range = muzzle_light_range(&local.weapon.id);
        }
    }
    // Live tracer shimmer: refresh the shared additive tracer material's
    // base and emissive tint every frame so flying streaks glimmer. Runtime
    // uses the smoothstep-eased shimmer (zero slope at crest/trough, faster
    // shoulders); the legacy raw helper stays unchanged for tests.
    if let Some(h) = viewmodel.tracer_mat.clone() {
        tint_tracer(
            &mut materials,
            &h,
            &tracer_shimmered_tint_eased(&local.weapon.id, time.elapsed_secs()),
        );
    }
    // Weapon switch / pickup: advance the dip/raise timer and restart it
    // whenever the equipped id changed (keys 1/2/3, Q, pickups, server
    // WeaponState). `last_weapon` is only allocated on an actual change;
    // the first frame just records the starting weapon with no animation.
    let switch_timer = next_switch_timer(
        viewmodel.switch_timer,
        viewmodel.last_weapon.as_deref(),
        &local.weapon.id,
        dt,
    );
    viewmodel.switch_timer = switch_timer;
    if viewmodel.last_weapon.as_deref() != Some(local.weapon.id.as_str()) {
        viewmodel.last_weapon = Some(local.weapon.id.clone());
    }
    // Switch amplitude and duration both scale per newly equipped weapon
    // (heavy guns swing deeper and raise slower, SMG shallower and
    // snappier; exactly 0.0 at rest keeps the resting pose/rotation
    // identical).
    let sw = viewmodel_switch_pose(
        switch_timer,
        viewmodel_switch_duration(&local.weapon.id),
        &local.weapon.id,
    );

    // Strafe inertia: lag the weapon slightly opposite lateral motion,
    // easing back to 0.0 at rest or when dead. The easing rate scales per
    // equipped weapon (heavy guns trail a little slower, SMG snaps quicker,
    // rifle baseline) while the lag amplitude stays on the signed-smoothstep
    // runtime target `viewmodel_strafe_lag_target_eased` (the legacy linear
    // `viewmodel_strafe_lag_target` remains for compatibility/tests).
    let lateral = strafe_lateral_speed(local.state.vel, cam.yaw);
    let lag_target = if local.state.alive {
        viewmodel_strafe_lag_target_eased(lateral)
    } else {
        0.0
    };
    viewmodel.strafe_lag =
        viewmodel_strafe_lag_step_for(viewmodel.strafe_lag, lag_target, dt, &local.weapon.id);

    // Sprint pose: ease the weapon down/back/canted while sprinting and
    // back to exactly 0.0 at rest (any non-sprint move state). The easing
    // rate scales per equipped weapon (heavy guns lower/raise a little
    // slower, SMG snaps in/out quicker, rifle baseline) while the pose
    // amplitude stays on `viewmodel_sprint_pose_eased`.
    viewmodel.sprint_pose = sprint_pose_step_for(
        viewmodel.sprint_pose,
        sprint_pose_target(local.state.move_state),
        dt,
        &local.weapon.id,
    );

    // Airborne inertia: lag the weapon vertically opposite vertical velocity,
    // easing at the per-weapon rate (heavy guns slower, SMG snappier, rifle
    // baseline) back to exactly 0.0 when grounded or dead. The target uses
    // the signed-smoothstep runtime helper `viewmodel_air_lag_target_eased`
    // (the legacy linear `viewmodel_air_lag_target` remains for
    // compatibility/tests).
    let air_target = if local.state.alive {
        viewmodel_air_lag_target_eased(local.state.vel.y, local.state.grounded)
    } else {
        0.0
    };
    viewmodel.air_lag =
        viewmodel_air_lag_step_for(viewmodel.air_lag, air_target, dt, &local.weapon.id);

    // Look sway: track per-frame camera yaw/pitch deltas (yaw wrapped
    // across the +/-PI seam) into a clamped camera-frame lag target via the
    // signed cubic smoothstep response `sway_target_eased` (zero slope at
    // rest and at the clamp, sign preserved per axis) and ease the current
    // offset toward it at the per-weapon easing rate (heavy guns follow and
    // settle a little slower, SMG snaps quicker, rifle baseline) while the
    // sway amplitude stays on `viewmodel_sway_offsets`. The first frame
    // after startup only records the baseline so there is no phantom sway
    // jolt.
    let (sway_x, sway_y) = if viewmodel.sway_init {
        let dyaw = wrap_yaw(cam.yaw - viewmodel.last_yaw);
        let dpitch = cam.pitch - viewmodel.last_pitch;
        let (tx, ty) = sway_target_eased(dyaw, dpitch);
        (
            sway_step_for(viewmodel.sway_x, tx, dt, &local.weapon.id),
            sway_step_for(viewmodel.sway_y, ty, dt, &local.weapon.id),
        )
    } else {
        (0.0, 0.0)
    };
    viewmodel.last_yaw = cam.yaw;
    viewmodel.last_pitch = cam.pitch;
    viewmodel.sway_x = sway_x;
    viewmodel.sway_y = sway_y;
    viewmodel.sway_init = true;
    // Inertia/lag amplitudes scale per weapon (heavy guns trail more, SMG
    // snappier; stored easing state stays unscaled). Every offset is exactly
    // 0.0 at rest, leaving the resting pose bit-identical.
    let (sway_x, sway_y) = viewmodel_sway_offsets(sway_x, sway_y, &local.weapon.id);
    let strafe_lag = viewmodel_lag_offset(viewmodel.strafe_lag, &local.weapon.id);
    let air_lag = viewmodel_lag_offset(viewmodel.air_lag, &local.weapon.id);

    let mut cam_tf: Option<Transform> = None;
    let mut fallback_tf: Option<Transform> = None;
    for (tf, cam, world, _viewmodel_cam) in transforms.iter() {
        if cam.is_none() {
            continue;
        }
        if world.is_some() {
            cam_tf = Some(*tf);
            break;
        }
        if fallback_tf.is_none() {
            fallback_tf = Some(*tf);
        }
    }
    let cam_tf = cam_tf.or(fallback_tf);
    let Some(cam_tf) = cam_tf else {
        return;
    };
    let (fwd, right, up) = camera_basis(&cam_tf);
    let speed = Vec3::new(local.state.vel.x, 0.0, local.state.vel.z).length();
    let bob_amt = (speed / 7.0).clamp(0.0, 1.0);
    // Walk-bob amplitude scales per weapon (heavy guns steadier, SMG
    // livelier) and eases with horizontal speed through the cubic smoothstep
    // `viewmodel_bob_weight_eased`, so it has zero slope at rest and at full
    // sprint speed while matching the legacy curve at the endpoints and
    // midpoint; the shared camera bob stays unchanged.
    let (bob_x, bob_y) = viewmodel_bob_offsets_eased(local.bob_phase, speed, &local.weapon.id);
    // Idle breathing sway: a tiny slow Lissajous drift while standing
    // still, eased through the cubic smoothstep movement fade
    // `idle_sway_weight_eased` (zero slope at standstill and at full
    // movement, exactly zero at `bob_amt == 1.0` where the walk bob above
    // dominates). Amplitude scales per weapon too (heavy guns steadier, SMG
    // livelier), and the rate (tempo) scales per weapon as well (heavy guns
    // breathe slower/calmer, SMG a touch quicker; rifle/unknown keep the base
    // rate bit-identically); still exactly zero at `bob_amt == 1.0` and
    // `t == 0.0`, so sprint poses and the first frame are unchanged.
    let (idle_r, idle_u) =
        viewmodel_idle_sway_for_eased(time.elapsed_secs(), bob_amt, &local.weapon.id);
    // Reload animation: `dip` is a 0 -> 1 -> 0 hump over the reload
    // window (see `reload_dip`) and `roll` is the matching view-axis cant
    // (see `reload_roll`). Both scale per weapon via `viewmodel_reload_pose`
    // so heavy guns (sniper/lmg/shotgun) dip and cant deeper while the SMG
    // stays shallower (rifle baseline). Both are exactly 0.0 when idle, so
    // every term below vanishes and the weapon sits at its unmodified rest
    // pose; the rotation branch keeps the quaternion untouched too.
    let (dip, roll) =
        viewmodel_reload_pose(local.reloading, local.weapon.reload_s, &local.weapon.id);
    // Dry-fire dip: viewmodel-only down/back nudge (no camera or rotation
    // change). Amplitude scales per weapon via `viewmodel_dry_fire_offset`
    // so heavy guns (sniper/lmg/shotgun) click down/back deeper while the
    // SMG stays shallower (rifle baseline). The raw `local.dry_fire_kick`
    // weight decays linearly per frame; only the display weight is mapped
    // through the cubic smoothstep `dry_fire_weight_eased` (smoothstep(0) is
    // exactly 0.0), so the empty click eases softly at rest and full weight.
    // Both terms are exactly 0.0 at rest, leaving `base` bit-identical when
    // the player is not dry-firing.
    let (dry_down, dry_back) =
        viewmodel_dry_fire_offset(dry_fire_weight_eased(local.dry_fire_kick), &local.weapon.id);
    // Landing dip: heavy guns dip a little deeper than the shared camera
    // while the SMG stays lighter. The raw `local.land_dip` weight decays
    // linearly per frame; only the display weight is mapped through the cubic
    // smoothstep `land_dip_weight_eased` (smoothstep(0) is exactly 0.0), so
    // the extra offset is exactly 0.0 at rest / rifle, leaving the resting
    // pose bit-identical.
    let land_extra =
        viewmodel_landing_offset(land_dip_weight_eased(local.land_dip), &local.weapon.id);
    // Sprint pose weight: 0.0 at rest, easing to 1.0 while sprinting. The raw
    // weight is smoothed per frame via `sprint_pose_step_for`; only the
    // display weight is mapped through the cubic smoothstep
    // `viewmodel_sprint_weight_eased` via `viewmodel_sprint_pose_eased`
    // (zero slope at rest and full sprint, midpoint preserved; per-weapon
    // scaling unchanged). It is exactly 0.0 at rest so the resting
    // pose/rotation stays bit-identical.
    let sp = viewmodel_sprint_pose_eased(viewmodel.sprint_pose, &local.weapon.id);
    // Viewmodel recoil kick: the raw `local.recoil` weight decays linearly per
    // frame via `viewmodel_kick_decay`; only the display weight is mapped
    // through the cubic smoothstep `viewmodel_recoil_weight_eased` so the
    // sub-unit kick eases with zero slope at rest and at 1.0 (midpoint
    // preserved) while the linear excess above 1.0 keeps the heavy-weapon peak
    // amplitudes (sniper 1.35, shotgun 1.25) unchanged.
    let recoil_w = viewmodel_recoil_weight_eased(local.recoil);
    let base = cam_tf.translation + right * (0.28 + bob_x) - up * (0.24 - bob_y) + fwd * 0.55
        - fwd * recoil_w * 0.06
        + up * recoil_w * 0.02
        - up * dry_down
        - fwd * dry_back
        // Dip: drop toward the hip and pull back toward the shoulder.
        - up * dip * RELOAD_DIP_DOWN_M
        - fwd * dip * RELOAD_DIP_BACK_M
        // Switch raise: drop further and pull back while swapping guns.
        // Added on top of the reload terms so both animations can blend;
        // `sw` is exactly 0.0 at rest, leaving `base` bit-identical.
        - up * sw * SWITCH_DIP_M
        - fwd * sw * SWITCH_BACK_M
        // Sprint pose: lower the gun toward the hip and pull it back toward
        // the shoulder while sprinting; exactly 0.0 at rest, leaving `base`
        // bit-identical when not sprinting.
        - up * sp * SPRINT_POSE_DOWN_M
        - fwd * sp * SPRINT_POSE_BACK_M
        // Look sway: lag the whole gun slightly behind fast camera turns,
        // amplitude scaled per weapon. Zero when aiming steady or on the
        // first frame, so `base` is bit-identical to the existing pose then.
        + right * sway_x
        + up * sway_y
        // Strafe inertia: trail the gun slightly opposite lateral motion,
        // amplitude scaled per weapon (heavy guns trail more, SMG snappier);
        // exactly 0.0 at rest, leaving the resting pose bit-identical.
        + right * strafe_lag
        // Airborne inertia: trail the gun vertically opposite vertical
        // motion, amplitude scaled per weapon; exactly 0.0 when grounded,
        // dead, or at rest, leaving the resting pose bit-identical.
        + up * air_lag
        // Landing dip: extra viewmodel-only dip relative to the camera's
        // shared landing dip, along world-Y down to match `update_camera`.
        // Per-weapon scaled; exactly 0.0 at rest and for rifle, leaving `base`
        // bit-identical then.
        - Vec3::Y * land_extra
        // Idle breathing sway: vanishes at full movement (`idle_r` and
        // `idle_u` are exactly 0.0 then), leaving sprint poses intact.
        + right * idle_r
        + up * idle_u;
    // Roll about the view axis (local -Z) and pitch the muzzle down
    // (negative local X): a small, camera-relative "magazine change"
    // cant applied to the rigid weapon pose. Identity when not reloading.
    // The switch roll and the sprint cant share the same view-axis rotation
    // so every part and the muzzle light ride the same rigid pose; when all
    // weights are 0.0 the branch is skipped and the rotation is the bare
    // camera.
    let view_roll = roll + sw * SWITCH_ROLL_RAD + sp * SPRINT_POSE_ROLL_RAD;
    let view_rot = if dip > 0.0 || sw > 0.0 || sp > 0.0 {
        cam_tf.rotation
            * Quat::from_axis_angle(Vec3::NEG_Z, view_roll)
            * Quat::from_axis_angle(Vec3::X, -dip * RELOAD_PITCH_RAD)
    } else {
        cam_tf.rotation
    };
    let vis = if local.state.alive {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    let offsets = [
        (Vec3::ZERO, 0),
        (fwd * 0.38 + up * 0.04, 1),
        (-fwd * 0.16 - up * 0.13, 2),
    ];
    for (i, part) in viewmodel.parts.iter().enumerate() {
        let (off, _) = offsets.get(i).copied().unwrap_or((Vec3::ZERO, i));
        if let Ok((mut tf, ..)) = transforms.get_mut(*part) {
            // The dip is baked into `base` and `view_rot`, so every part
            // (and the muzzle light below) rides the same rigid pose and
            // the weapon moves as one piece.
            tf.translation = base + off;
            tf.rotation = view_rot;
        }
        if let Ok(mut v) = visibility.get_mut(*part) {
            *v = vis;
        }
    }
    if let Some(light_e) = viewmodel.muzzle_light {
        if let Ok((mut tf, ..)) = transforms.get_mut(light_e) {
            tf.translation = base + fwd * 0.6 + up * 0.05;
            tf.rotation = view_rot;
        }
        if let Ok(mut pl) = lights.get_mut(light_e) {
            // Eased quadratic intensity settle: full peak at the shot, faster
            // initial falloff and zero slope as the muzzle timer reaches 0.
            // Flicker uses the cubic-smoothstep-eased per-weapon helper so the
            // spark lingers at crest/trough and moves faster through the
            // shoulders (legacy raw helpers unchanged for tests).
            pl.intensity = muzzle_light_intensity_eased(&local.weapon.id, local.muzzle_timer)
                * muzzle_light_flicker_for_eased(&local.weapon.id, time.elapsed_secs());
            // Warm flicker tint: sync the live light colour to the same eased
            // per-weapon intensity flicker tempo so flashes pulse warm at
            // crests and cool back to the weapon hue at troughs (written only
            // on change).
            let want =
                muzzle_light_flicker_warm_color_for_eased(&local.weapon.id, time.elapsed_secs());
            if pl.color != want {
                pl.color = want;
            }
        }
    }
}

fn update_tracers(
    time: Res<Time>,
    mut local: ResMut<LocalPlayer>,
    mut pool: ResMut<TracerPool>,
    mut transforms: Query<&mut Transform>,
    mut visibility: Query<&mut Visibility>,
) {
    let dt = time.delta_secs();
    // Activate queued shots round-robin from the pool.
    let queued: Vec<(Vec3, Vec3, f32, f32)> = std::mem::take(&mut local.pending_tracers);
    for (from, to, width_scale, life_scale) in queued {
        if pool.items.is_empty() {
            break;
        }
        let idx = pool.next % pool.items.len();
        pool.next = pool.next.wrapping_add(1);
        pool.items[idx].from = from;
        pool.items[idx].to = to;
        pool.items[idx].age = 0.0;
        pool.items[idx].active = true;
        pool.items[idx].width_scale = if width_scale.is_finite() {
            width_scale.clamp(0.5, 2.0)
        } else {
            1.0
        };
        pool.items[idx].life_scale = sanitize_tracer_life_scale(life_scale);
    }
    for tr in pool.items.iter_mut() {
        if !tr.active {
            continue;
        }
        tr.age += dt;
        let e = tr.entity;
        // Per-weapon lifetime: the `.max(0.5)` double-guards legacy/zero
        // values in case a pool entry was never queued through the sanitiser.
        let life = (TRACER_LIFE_S * tr.life_scale.max(0.5)).max(1e-3);
        if tr.age >= life {
            tr.active = false;
            if let Ok(mut v) = visibility.get_mut(e) {
                *v = Visibility::Hidden;
            }
            continue;
        }
        // Fade curve: thickness tapers from the base width scaled by the
        // weapon's width scale down to ~0.12x, and the tail end recedes
        // toward the target (shared additive material, so scale is the fade
        // proxy). Reads faster than the old 0.03/0.06s streak. On top of the
        // taper, tracer_spark_scale_eased adds the spawn head pop (eased
        // quadratically to zero so it settles softly at the window edge) and
        // subtle spark shimmer so streaks read energetic without exceeding
        // 1.45x.
        let t01 = (tr.age / life).clamp(0.0, 1.0);
        let from = tr.from.lerp(tr.to, t01 * 0.45);
        let dir = tr.to - from;
        let len = dir.length().max(0.001);
        let up = if dir.normalize().abs().dot(Vec3::Y) > 0.99 {
            Vec3::X
        } else {
            Vec3::Y
        };
        let mid = (from + tr.to) * 0.5;
        let mut tf = Transform::from_translation(mid).looking_at(tr.to, up);
        let thick = TRACER_BASE_WIDTH_M
            * tr.width_scale
            * (1.0 - t01).powf(1.5).max(0.12)
            * tracer_spark_scale_eased(t01);
        tf.scale = Vec3::new(thick, thick, len);
        if let Ok(mut t) = transforms.get_mut(e) {
            *t = tf;
        }
        if let Ok(mut v) = visibility.get_mut(e) {
            *v = Visibility::Visible;
        }
    }
}

/// Static warm orange the attached grapple rope used before it gained its
/// live-energy pulse; the low end of [`grapple_rope_color`].
pub const GRAPPLE_ROPE_BASE_COLOR: Color = Color::srgb(1.0, 0.62, 0.2);
/// Brighter warm gold at the crest of the attached grapple rope pulse; the
/// high end of [`grapple_rope_color`].
pub const GRAPPLE_ROPE_GLOW_COLOR: Color = Color::srgb(1.0, 0.86, 0.48);
/// Angular rate (radians per second) of the attached grapple rope colour
/// pulse, a full base-to-glow-to-base cycle every `TAU / 6` seconds.
pub const GRAPPLE_ROPE_PULSE_RAD_PER_S: f32 = 6.0;
/// Fractional amplitude of the secondary energy flicker layered onto the
/// attached grapple rope's colour: the rope's RGB is multiplied per channel
/// by `grapple_rope_flicker(t)` swinging between `1.0 - AMP` (0.93x) and
/// `1.0 + AMP` (1.07x), giving the taut energy line a lively hum on top of
/// the slow base-to-glow pulse.
pub const GRAPPLE_ROPE_FLICKER_AMP: f32 = 0.07;
/// Angular rate (radians per second) of the secondary grapple rope energy
/// flicker: a quick ~3.7-cycle-per-second hum at 23 rad/s, much faster than
/// the 6.0 rad/s pulse.
pub const GRAPPLE_ROPE_FLICKER_RAD_PER_S: f32 = 23.0;

/// Pulsing colour for the attached grapple rope line: `s = 0.5 + 0.5 *
/// sin(t * GRAPPLE_ROPE_PULSE_RAD_PER_S)` interpolates per sRGB channel
/// from GRAPPLE_ROPE_BASE_COLOR (s = 0) to GRAPPLE_ROPE_GLOW_COLOR (s = 1).
/// Non-finite `t` returns the base colour. Always opaque and finite.
#[allow(dead_code)] // legacy raw grapple rope helper kept for compatibility and tests; runtime uses grapple_rope_color_at_eased
pub fn grapple_rope_color(t: f32) -> Color {
    if !t.is_finite() {
        return GRAPPLE_ROPE_BASE_COLOR;
    }
    let s = 0.5 + 0.5 * (t * GRAPPLE_ROPE_PULSE_RAD_PER_S).sin();
    let lo = GRAPPLE_ROPE_BASE_COLOR.to_srgba();
    let hi = GRAPPLE_ROPE_GLOW_COLOR.to_srgba();
    Color::srgb(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
    )
}

/// Secondary energy flicker multiplier for the attached grapple rope at time
/// `t` seconds: non-finite `t` returns 1.0 (no flicker); otherwise `1.0 +
/// GRAPPLE_ROPE_FLICKER_AMP * sin(t * GRAPPLE_ROPE_FLICKER_RAD_PER_S)`.
/// Bounded `[1.0 - GRAPPLE_ROPE_FLICKER_AMP, 1.0 + GRAPPLE_ROPE_FLICKER_AMP]`
/// (0.93..=1.07), positive, periodic with period
/// `TAU / GRAPPLE_ROPE_FLICKER_RAD_PER_S`, finite and deterministic. Pure.
#[allow(dead_code)] // legacy raw grapple rope helper kept for compatibility and tests; runtime uses grapple_rope_flicker_eased
pub fn grapple_rope_flicker(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + GRAPPLE_ROPE_FLICKER_AMP * (t * GRAPPLE_ROPE_FLICKER_RAD_PER_S).sin()
}

/// Final colour for the attached grapple rope line at time `t` seconds: each
/// sRGB RGB channel of the unchanged [`grapple_rope_color`]`(t)` multiplied
/// by [`grapple_rope_flicker`]`(t)`, with the colour's alpha preserved, so
/// the warm base-to-glow pulse also carries a quick energy hum. Non-finite
/// `t` returns [`GRAPPLE_ROPE_BASE_COLOR`] exactly (same fallback as the
/// base helper); otherwise always finite and deterministic (sRGB channels
/// may reach slightly above 1.0 at the flicker crest, like other HDR-tinted
/// helpers in this crate). Pure.
#[allow(dead_code)] // legacy raw grapple rope helper kept for compatibility and tests; runtime uses grapple_rope_color_at_eased
pub fn grapple_rope_color_at(t: f32) -> Color {
    if !t.is_finite() {
        return GRAPPLE_ROPE_BASE_COLOR;
    }
    let base = grapple_rope_color(t).to_srgba();
    let f = grapple_rope_flicker(t);
    Color::srgba(base.red * f, base.green * f, base.blue * f, base.alpha)
}

/// Cubic-smoothstep-eased pulsing colour for the attached grapple rope line
/// at time `t` seconds: `w = 0.5 + 0.5 * sin(t *
/// GRAPPLE_ROPE_PULSE_RAD_PER_S)` is clamped to `0..=1`, shaped by the
/// cubic smoothstep `e = w * w * (3 - 2 * w)` (zero slope at the crest and
/// trough, faster shoulders), then used to interpolate per sRGB channel from
/// [`GRAPPLE_ROPE_BASE_COLOR`] (e = 0) to [`GRAPPLE_ROPE_GLOW_COLOR`] (e = 1).
/// Matches [`grapple_rope_color`] at the crest, trough and crossings
/// (including the midpoint at `t = 0`), stays bounded between the two
/// endpoint colours, and is periodic with period `TAU / 6.0`. Non-finite `t`
/// returns [`GRAPPLE_ROPE_BASE_COLOR`] exactly. Always opaque, finite and
/// deterministic. Pure.
pub fn grapple_rope_color_eased(t: f32) -> Color {
    if !t.is_finite() {
        return GRAPPLE_ROPE_BASE_COLOR;
    }
    let w = (0.5 + 0.5 * (t * GRAPPLE_ROPE_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    let lo = GRAPPLE_ROPE_BASE_COLOR.to_srgba();
    let hi = GRAPPLE_ROPE_GLOW_COLOR.to_srgba();
    Color::srgb(
        lo.red + (hi.red - lo.red) * e,
        lo.green + (hi.green - lo.green) * e,
        lo.blue + (hi.blue - lo.blue) * e,
    )
}

/// Cubic-smoothstep-eased secondary energy flicker multiplier for the
/// attached grapple rope at time `t` seconds: non-finite `t` returns 1.0 (no
/// flicker); otherwise `w = 0.5 + 0.5 * sin(t *
/// GRAPPLE_ROPE_FLICKER_RAD_PER_S)` is clamped to `0..=1`, shaped by the
/// cubic smoothstep `e = w * w * (3 - 2 * w)` and mapped to `1.0 +
/// GRAPPLE_ROPE_FLICKER_AMP * (2 * e - 1.0)`. Matches [`grapple_rope_flicker`]
/// at the crest, trough and crossings (including `t = 0`), so the hum lingers
/// at its extremes and moves fastest through the middle. Bounded
/// `[1.0 - GRAPPLE_ROPE_FLICKER_AMP, 1.0 + GRAPPLE_ROPE_FLICKER_AMP]`
/// (0.93..=1.07), positive, periodic with period
/// `TAU / GRAPPLE_ROPE_FLICKER_RAD_PER_S`, finite and deterministic. Pure.
pub fn grapple_rope_flicker_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let w = (0.5 + 0.5 * (t * GRAPPLE_ROPE_FLICKER_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    1.0 + GRAPPLE_ROPE_FLICKER_AMP * (2.0 * e - 1.0)
}

/// Final runtime colour for the attached grapple rope line at time `t`
/// seconds: each sRGB RGB channel of [`grapple_rope_color_eased`]`(t)`
/// multiplied by [`grapple_rope_flicker_eased`]`(t)`, with the colour's alpha
/// preserved, so the smoothstep-eased warm base-to-glow pulse also carries a
/// quick eased energy hum. Non-finite `t` returns [`GRAPPLE_ROPE_BASE_COLOR`]
/// exactly (same fallback as the base helper); otherwise always finite and
/// deterministic (sRGB channels may reach slightly above 1.0 at the flicker
/// crest, like the legacy [`grapple_rope_color_at`]). Pure.
pub fn grapple_rope_color_at_eased(t: f32) -> Color {
    if !t.is_finite() {
        return GRAPPLE_ROPE_BASE_COLOR;
    }
    let base = grapple_rope_color_eased(t).to_srgba();
    let f = grapple_rope_flicker_eased(t);
    Color::srgba(base.red * f, base.green * f, base.blue * f, base.alpha)
}

/// Draws the attached grapple rope gizmo line from the world camera's weapon
/// tip to the anchor, coloured each frame by the smoothstep-eased runtime
/// helper [`grapple_rope_color_at_eased`] (eased pulse and flicker; the
/// legacy raw helpers remain unchanged for compatibility and tests).
fn draw_grapple(
    mut gizmos: bevy::gizmos::gizmos::Gizmos,
    local: Res<LocalPlayer>,
    time: Res<Time>,
    cameras: Query<(&Transform, Option<&ViewmodelCamera>), With<Camera3d>>,
) {
    if local.state.grapple.phase != GrapplePhase::Attached {
        return;
    }
    // World camera transform (falls back to any camera); the viewmodel
    // camera shares the eye transform but is not the anchor reference.
    let mut picked: Option<Transform> = None;
    for (tf, viewmodel_cam) in cameras.iter() {
        if viewmodel_cam.is_none() {
            picked = Some(*tf);
            break;
        }
        picked = picked.or(Some(*tf));
    }
    let Some(cam_tf) = picked.as_ref() else {
        return;
    };
    gizmos.line(
        weapon_tip(cam_tf),
        local.state.grapple.anchor,
        grapple_rope_color_at_eased(time.elapsed_secs()),
    );
}

fn median(samples: &[f32]) -> Option<f32> {
    if samples.is_empty() {
        return None;
    }
    let mut s = samples.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = s.len();
    Some(if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) * 0.5
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_players_default_has_empty_shield_map() {
        let remotes = RemotePlayers::default();
        assert!(remotes.shield.is_empty());
        assert!(remotes.health.is_empty());
    }

    #[test]
    fn local_map_is_shared_test_map() {
        let g = build_game_map();
        assert_eq!(g, shared::voxel::build_test_map(shared::TEST_MAP_SEED));
        assert!(g.is_solid(IVec3::new(128, 0, 128))); // floor
        assert!(g.is_solid(IVec3::new(36, 10, 36))); // tower A column
        assert!(!g.is_solid(IVec3::new(128, 20, 128))); // open sky over plateau
    }

    #[test]
    fn local_spawn_matches_shared_spawn_zero_fixed() {
        use shared::voxel::ActiveMapKind;

        // Default (fixed) test env — same assumption as
        // `local_map_is_shared_test_map` above: the runtime derivations
        // are exactly the fixed spawn #0 the legacy const named.
        assert_eq!(LOCAL_SPAWN, Vec3::new(32.0, 1.0, 32.0));
        assert_eq!(local_spawn(), Vec3::new(32.0, 1.0, 32.0));
        assert_eq!(local_spawn(), shared::voxel::active_spawn_points(1)[0]);
        let grid = shared::voxel::build_map_for_kind(ActiveMapKind::Fixed);
        assert_eq!(local_spawn_on_grid(&grid, &[]), LOCAL_SPAWN);
        assert_eq!(
            shared::voxel::spawn_points_on_grid(&grid, ActiveMapKind::Fixed, 1)[0],
            LOCAL_SPAWN
        );
    }

    #[test]
    fn local_spawn_on_grid_uses_brmp_embedded_zero() {
        // Pure embedded path (no env mutation): a non-empty embedded
        // set is only ever passed from `build_active_map_with_spawns`
        // in BRMP mode, and spawn #0 is embedded #0 snapped onto the
        // grid — authored on the surface here, so verbatim. This is
        // the server's join #0 point, so first Ack stays ~zero-error.
        let mut grid = VoxelGrid::empty(IVec3::new(256, 40, 256));
        grid.fill_box(IVec3::new(0, 0, 0), IVec3::new(255, 0, 255), 1);
        let embedded = [Vec3::new(8.0, 0.25, 8.0), Vec3::new(40.0, 0.25, 20.0)];
        assert_eq!(local_spawn_on_grid(&grid, &embedded), embedded[0]);
        assert_eq!(
            local_spawn_on_grid(&grid, &embedded),
            shared::voxel::spawn_points_for_map(&grid, None, &embedded, 1)[0]
        );
        assert_ne!(local_spawn_on_grid(&grid, &embedded), LOCAL_SPAWN);
    }

    /// Feet voxel inside the grid, open at the feet, solid directly
    /// below — the spawn sanity the validator's ground/headroom rules
    /// check, asserted directly on the full validation set.
    fn assert_spawn_feet_on_grid(grid: &VoxelGrid, p: Vec3) {
        let v = VoxelGrid::world_to_voxel(p);
        assert!(
            v.x >= 0
                && v.x < grid.dims.x
                && v.y >= 0
                && v.y < grid.dims.y
                && v.z >= 0
                && v.z < grid.dims.z,
            "spawn {p:?} voxel {v:?} out of bounds {:?}",
            grid.dims
        );
        assert!(!grid.is_solid(v), "spawn {p:?} feet inside solid {v:?}");
        assert!(
            grid.is_solid(IVec3::new(v.x, v.y - 1, v.z)),
            "spawn {p:?} no ground below {v:?}"
        );
    }

    #[test]
    fn validation_spawns_fixed_grid_full_set_matches_local_spawn() {
        use shared::voxel::ActiveMapKind;

        // Fixed grid: the full server-parity set is `cfg.max_players`
        // derived spawns (install cfg = Config::default(), 20 today),
        // spawn #0 pinned to the shared snap result `(32, 1, 32)` —
        // exactly the client's local spawn derivation result.
        let grid = shared::voxel::build_map_for_kind(ActiveMapKind::Fixed);
        let count = Config::default().max_players;
        assert_eq!(count, 20);
        let spawns = validation_spawns_on_grid(&grid, Some(ActiveMapKind::Fixed), &[], count);
        assert_eq!(spawns.len(), count);
        assert_eq!(spawns[0], Vec3::new(32.0, 1.0, 32.0));
        assert_eq!(spawns[0], LOCAL_SPAWN);
        assert_eq!(spawns[0], local_spawn_on_grid(&grid, &[]));
        assert_eq!(
            spawns,
            shared::voxel::spawn_points_on_grid(&grid, ActiveMapKind::Fixed, count)
        );
        // All 20 in-bounds on the plateau: surface feet y = 1.0, within
        // the 8 m-capped golden spiral around the (32, 32) centre.
        for &p in &spawns {
            assert_eq!(p.y, 1.0, "spawn {p:?} y");
            let r2 = (p.x - 32.0).powi(2) + (p.z - 32.0).powi(2);
            assert!(r2 <= 64.0 + 1e-3, "spawn {p:?} off plateau r2={r2}");
            assert_spawn_feet_on_grid(&grid, p);
        }
        // Count honored and prefix-stable; zero count validates none.
        let five = validation_spawns_on_grid(&grid, Some(ActiveMapKind::Fixed), &[], 5);
        assert_eq!(five.len(), 5);
        assert_eq!(&five[..], &spawns[..5]);
        assert!(validation_spawns_on_grid(&grid, Some(ActiveMapKind::Fixed), &[], 0).is_empty());
    }

    #[test]
    fn validation_spawns_brmp_embedded_set_snapped_exactly_not_cycled() {
        // BRMP synthetic: small flat grid (floor surface 0.25 m) +
        // embedded points authored OFF the surface. Validation spawns
        // are exactly the embedded set snapped onto the grid — the
        // server's BRMP-mode set — regardless of the max_players count
        // passed in (no cycling to 20, no truncation to a smaller
        // count). Snap keeps xz, replaces y with the column surface.
        let mut grid = VoxelGrid::empty(IVec3::new(256, 40, 256));
        grid.fill_box(IVec3::new(0, 0, 0), IVec3::new(255, 0, 255), 1);
        let embedded = [Vec3::new(8.0, 3.0, 8.0), Vec3::new(40.0, 2.0, 20.0)];
        let expected = vec![Vec3::new(8.0, 0.25, 8.0), Vec3::new(40.0, 0.25, 20.0)];

        let spawns =
            validation_spawns_on_grid(&grid, None, &embedded, Config::default().max_players);
        assert_eq!(spawns, expected);
        assert_eq!(
            spawns,
            shared::voxel::spawn_points_for_map(&grid, None, &embedded, embedded.len())
        );
        // A smaller count must not truncate/cycle the embedded set.
        assert_eq!(
            validation_spawns_on_grid(&grid, None, &embedded, 1),
            expected
        );
        // Spawn #0 == client local spawn derivation (embedded #0 snapped).
        assert_eq!(spawns[0], local_spawn_on_grid(&grid, &embedded));
        for &p in &spawns {
            assert_spawn_feet_on_grid(&grid, p);
        }
    }

    #[test]
    fn validation_spawns_brmp_empty_embedded_centre_spiral_count_honored() {
        // Empty embedded set in BRMP mode: shared centre-spiral
        // fallback over the grid centre, snapped, count honored.
        // 64x8x64 voxels = 16 m square, floor surface at 0.25 m, so
        // spawn #0 is the snapped centre (8, 0.25, 8).
        let mut grid = VoxelGrid::empty(IVec3::new(64, 8, 64));
        grid.fill_box(IVec3::new(0, 0, 0), IVec3::new(63, 0, 63), 1);

        let spawns = validation_spawns_on_grid(&grid, None, &[], 20);
        assert_eq!(spawns.len(), 20);
        assert_eq!(spawns[0], Vec3::new(8.0, 0.25, 8.0));
        assert_eq!(
            spawns,
            shared::voxel::spawn_points_for_map(&grid, None, &[], 20)
        );
        let five = validation_spawns_on_grid(&grid, None, &[], 5);
        assert_eq!(five.len(), 5);
        assert_eq!(&five[..], &spawns[..5]);
        assert!(validation_spawns_on_grid(&grid, None, &[], 0).is_empty());
        for &p in &spawns {
            assert_spawn_feet_on_grid(&grid, p);
        }
    }

    /// Small border-closed arena for startup-loot tests (mirrors the
    /// server arena in `sim.rs`): 16x8x16 voxels, floor at y=0
    /// (surface 0.25 m), perimeter walls solid for all y (so no
    /// `BorderOpen` error can mask the loot verdict).
    fn startup_loot_arena() -> VoxelGrid {
        let mut grid = VoxelGrid::empty(IVec3::new(16, 8, 16));
        grid.fill_box(IVec3::new(0, 0, 0), IVec3::new(15, 0, 15), 1);
        for (min, max) in [
            (IVec3::new(0, 0, 0), IVec3::new(15, 7, 0)),
            (IVec3::new(0, 0, 15), IVec3::new(15, 7, 15)),
            (IVec3::new(0, 0, 0), IVec3::new(0, 7, 15)),
            (IVec3::new(15, 0, 0), IVec3::new(15, 7, 15)),
        ] {
            grid.fill_box(min, max, 1);
        }
        grid
    }

    fn is_loot_kind(kind: tools::mapcheck::MapIssueKind) -> bool {
        matches!(
            kind,
            tools::mapcheck::MapIssueKind::LootOutOfBounds
                | tools::mapcheck::MapIssueKind::LootInsideSolid
                | tools::mapcheck::MapIssueKind::LootNoGround
        )
    }

    #[test]
    fn startup_validation_with_loot_snapped_valid_loot_has_no_loot_issues() {
        // Pure helper (no install/Bevy app): loot authored at the
        // snapped height (floor surface 0.25 m + 0.5 m = 0.75 m) is
        // clean, and empty loot (generated modes) is exactly
        // spawns-only validation.
        let grid = startup_loot_arena();
        let spawns = [Vec3::new(2.0, 0.25, 2.0)];
        let snapped_valid = [Vec3::new(2.0, 0.75, 2.0)];
        let issues = validate_startup_map_with_loot(&grid, &spawns, &snapped_valid);
        assert!(
            issues.iter().all(|i| !is_loot_kind(i.kind)),
            "snapped-valid loot must produce no loot issues: {issues:?}"
        );
        assert_eq!(
            validate_startup_map_with_loot(&grid, &spawns, &[]),
            tools::mapcheck::validate_map(
                &grid,
                &spawns,
                &tools::mapcheck::MapValidationConfig::default(),
            ),
            "empty loot must match spawns-only validation"
        );
    }

    #[test]
    fn startup_validation_with_loot_flags_authored_inside_solid() {
        // Pins the raw-vs-snapped decision, client mirror of the
        // server test: the authored point sits inside the floor
        // solid (cell y=0), which the server snap would relocate to
        // the valid snapped position (2.0, 0.75, 2.0). Client
        // startup validates the AS-AUTHORED embedded set (the same
        // set the server validates), so `LootInsideSolid` fires as
        // a suffix and fails strict composition.
        let grid = startup_loot_arena();
        let spawns = [Vec3::new(2.0, 0.25, 2.0)];
        let authored_inside_solid = [Vec3::new(2.0, 0.0, 2.0)];
        let issues = validate_startup_map_with_loot(&grid, &spawns, &authored_inside_solid);
        assert!(
            issues
                .iter()
                .any(|i| i.kind == tools::mapcheck::MapIssueKind::LootInsideSolid),
            "expected LootInsideSolid in composed startup issues: {issues:?}"
        );
        let first_loot = issues
            .iter()
            .position(|i| is_loot_kind(i.kind))
            .expect("loot issue present");
        assert!(
            issues[first_loot..].iter().all(|i| is_loot_kind(i.kind)),
            "loot issues must be a suffix (PR #133 ordering): {issues:?}"
        );
        assert!(
            tools::mapcheck::strict_should_fail(&issues, true),
            "strict mode must fail on a loot error: {issues:?}"
        );
        assert!(
            !tools::mapcheck::strict_should_fail(&issues, false),
            "non-strict (warn-only) mode must not fail: {issues:?}"
        );
    }

    #[test]
    fn speed_fov_is_base_at_walk_and_kicks_in_at_sprint() {
        let base = WORLD_FOV_RAD;
        // At or below walk speed: exactly the base FOV (no idle breathing).
        assert_eq!(speed_fov(base, 0.0, 4.5, 7.0), base);
        assert_eq!(speed_fov(base, 4.5, 4.5, 7.0), base);
        // At sprint: the full kick, within float tolerance.
        let full = speed_fov(base, 7.0, 4.5, 7.0);
        assert!((full - (base + SPRINT_FOV_KICK_RAD)).abs() < 1e-5);
        // Slide boosts above sprint are capped at the same kick.
        let slide = speed_fov(base, 9.5, 4.5, 7.0);
        assert!((slide - full).abs() < 1e-6);
        // Mid-ramp value stays strictly between base and full.
        let mid = speed_fov(base, 5.75, 4.5, 7.0);
        assert!(mid > base && mid < full);
        // Monotonic in speed across the ramp.
        let a = speed_fov(base, 5.0, 4.5, 7.0);
        let b = speed_fov(base, 6.0, 4.5, 7.0);
        assert!(b > a);
    }

    #[test]
    fn speed_fov_falls_back_on_degenerate_input() {
        let base = WORLD_FOV_RAD;
        assert_eq!(speed_fov(base, f32::NAN, 4.5, 7.0), base);
        assert_eq!(speed_fov(base, f32::INFINITY, 4.5, 7.0), base);
        // Degenerate configs cannot divide by zero or invert the ramp.
        assert_eq!(speed_fov(base, 7.0, 7.0, 7.0), base);
        assert_eq!(speed_fov(base, 7.0, 9.0, 7.0), base);
        assert_eq!(speed_fov(base, 7.0, f32::NAN, 7.0), base);
    }

    #[test]
    fn fov_kick_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(fov_kick_scale("rifle"), 1.0);
        assert_eq!(fov_kick_scale(""), 1.0);
        assert_eq!(fov_kick_scale("railgun"), 1.0);
        // Exact per-weapon kick multipliers.
        let sniper = fov_kick_scale("sniper");
        let lmg = fov_kick_scale("lmg");
        let shotgun = fov_kick_scale("shotgun");
        let smg = fov_kick_scale("smg");
        let rifle = fov_kick_scale("rifle");
        assert!((sniper - 1.15).abs() < 1e-6, "sniper {sniper}");
        assert!((lmg - 1.1).abs() < 1e-6, "lmg {lmg}");
        assert!((shotgun - 1.05).abs() < 1e-6, "shotgun {shotgun}");
        assert!((smg - 0.85).abs() < 1e-6, "smg {smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle {rifle}");
        // Every scale is finite, positive and inside the documented bounds.
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"] {
            let s = fov_kick_scale(id);
            assert!(s.is_finite() && s > 0.0, "{id:?} scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id:?} scale {s}");
        }
        // Ordering: heavy guns widen more, the SMG less, rifle baseline.
        assert!(sniper > lmg, "sniper {sniper} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > rifle, "shotgun {shotgun} rifle {rifle}");
        assert!(rifle > smg, "rifle {rifle} smg {smg}");
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "unknown", ""] {
            assert_eq!(fov_kick_scale(id).to_bits(), fov_kick_scale(id).to_bits());
        }
        // Every catalog weapon maps to a finite, positive, bounded scale.
        for w in weapon_catalog() {
            let s = fov_kick_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} scale {s}", w.id);
        }
        // The catalog's rifle entry keeps the exact 1.0 baseline.
        for w in weapon_catalog() {
            if w.id == "rifle" {
                assert_eq!(fov_kick_scale(&w.id), 1.0);
            }
        }
    }

    #[test]
    fn speed_fov_for_scales_kick_and_guards() {
        let base = WORLD_FOV_RAD;
        let delta = SPRINT_FOV_KICK_RAD;
        // Rifle, empty and unknown ids reproduce speed_fov bit-for-bit across
        // every sample and guard case.
        for id in ["rifle", "", "railgun"] {
            for (h, walk, sprint) in [
                (5.75_f32, 4.5_f32, 7.0_f32),
                (0.0, 4.5, 7.0),
                (9.5, 4.5, 7.0),
                (7.0, 7.0, 7.0),
                (7.0, 9.0, 7.0),
                (f32::NAN, 4.5, 7.0),
                (7.0, f32::NAN, 7.0),
            ] {
                assert_eq!(
                    speed_fov_for(base, h, walk, sprint, id).to_bits(),
                    speed_fov(base, h, walk, sprint).to_bits(),
                    "id {id:?} h {h} walk {walk} sprint {sprint}"
                );
            }
        }
        let all_ids = ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"];
        // Mid-ramp at hspeed 6.0 (walk 4.5, sprint 7.0): t = 0.6, s = 0.648.
        let mid = 0.648_f32;
        let cases = [
            ("sniper", 1.15_f32),
            ("lmg", 1.1),
            ("shotgun", 1.05),
            ("smg", 0.85),
        ];
        for (id, scale) in cases {
            let got = speed_fov_for(base, 6.0, 4.5, 7.0, id);
            let expect = base + delta * scale * mid;
            assert!(
                (got - expect).abs() < 1e-6,
                "id {id:?} got {got} expect {expect}"
            );
            // At sprint and above (capped) the full scaled kick applies.
            for h in [7.0_f32, 9.5_f32] {
                let full = speed_fov_for(base, h, 4.5, 7.0, id);
                let expect = base + delta * scale;
                assert!(
                    (full - expect).abs() < 1e-6,
                    "id {id:?} h {h} got {full} expect {expect}"
                );
            }
        }
        // At or below walk speed the base FOV is returned exactly for every id.
        for id in all_ids {
            assert_eq!(speed_fov_for(base, 0.0, 4.5, 7.0, id), base, "id {id:?}");
            assert_eq!(speed_fov_for(base, 4.5, 4.5, 7.0, id), base, "id {id:?}");
            // Degenerate configs and non-finite inputs fall back to the base.
            assert_eq!(speed_fov_for(base, 7.0, 7.0, 7.0, id), base, "id {id:?}");
            assert_eq!(speed_fov_for(base, 7.0, 9.0, 7.0, id), base, "id {id:?}");
            assert_eq!(
                speed_fov_for(base, f32::NAN, 4.5, 7.0, id),
                base,
                "id {id:?}"
            );
            assert_eq!(
                speed_fov_for(base, 7.0, f32::NAN, 7.0, id),
                base,
                "id {id:?}"
            );
            assert_eq!(
                speed_fov_for(base, 7.0, 4.5, f32::NAN, id),
                base,
                "id {id:?}"
            );
            assert_eq!(
                speed_fov_for(base, 7.0, 4.5, f32::INFINITY, id),
                base,
                "id {id:?}"
            );
            assert_eq!(
                speed_fov_for(base, f32::INFINITY, 4.5, 7.0, id),
                base,
                "id {id:?}"
            );
        }
        // 100-sample speed sweep for sniper and smg: finite, bounded,
        // non-decreasing in hspeed, and deterministic.
        for (id, scale) in [("sniper", 1.15_f32), ("smg", 0.85_f32)] {
            let hi = base + delta * scale + 1e-6;
            let lo = base - 1e-6;
            let mut prev = f32::NEG_INFINITY;
            for i in 0..=100 {
                let h = 10.0_f32 * i as f32 / 100.0;
                let got = speed_fov_for(base, h, 4.5, 7.0, id);
                assert!(got.is_finite(), "id {id:?} h {h}");
                assert!(got >= lo && got <= hi, "id {id:?} h {h} got {got}");
                assert!(got >= prev, "id {id:?} h {h} got {got} prev {prev}");
                assert_eq!(
                    got.to_bits(),
                    speed_fov_for(base, h, 4.5, 7.0, id).to_bits(),
                    "id {id:?} h {h}"
                );
                prev = got;
            }
        }
    }

    #[test]
    fn fov_step_converges_toward_target_without_overshoot() {
        let base = WORLD_FOV_RAD;
        let target = base + SPRINT_FOV_KICK_RAD;
        // dt 0 and non-finite dt are no-ops for a finite current value.
        assert_eq!(fov_step(base, target, 0.0), base);
        assert_eq!(fov_step(base, target, f32::NAN), base);
        // A non-finite target cannot poison the camera FOV either.
        assert_eq!(fov_step(base, f32::NAN, 1.0 / 60.0), base);
        // One second of 60 Hz steps moves toward the target but not past it.
        let mut fov = base;
        for _ in 0..60 {
            fov = fov_step(fov, target, 1.0 / 60.0);
        }
        assert!(fov > base && fov < target);
        // A huge step lands exactly on the target (clamped factor 1).
        assert!((fov_step(fov, target, 10.0) - target).abs() < 1e-6);
        // A non-finite current value snaps to the target instead of sticking.
        assert_eq!(fov_step(f32::NAN, target, 1.0 / 60.0), target);
    }

    #[test]
    fn fov_response_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(fov_response_scale("rifle"), 1.0);
        assert_eq!(fov_response_scale(""), 1.0);
        assert_eq!(fov_response_scale("railgun"), 1.0);
        // Exact per-weapon multipliers.
        let sniper = fov_response_scale("sniper");
        let shotgun = fov_response_scale("shotgun");
        let lmg = fov_response_scale("lmg");
        let smg = fov_response_scale("smg");
        let rifle = fov_response_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle {rifle}");
        // Every scale is finite, positive and inside the documented bounds.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let s = fov_response_scale(id);
            assert!(s.is_finite() && s > 0.0, "{id:?} scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id:?} scale {s}");
        }
        // Ordering: SMG widens quickest, heavy guns settle slowest.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "unknown", ""] {
            assert_eq!(
                fov_response_scale(id).to_bits(),
                fov_response_scale(id).to_bits()
            );
        }
        // Every catalog weapon maps to a finite, positive, bounded scale.
        for w in weapon_catalog() {
            let s = fov_response_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} scale {s}", w.id);
        }
        // The catalog's rifle entry keeps the exact 1.0 baseline.
        for w in weapon_catalog() {
            if w.id == "rifle" {
                assert_eq!(fov_response_scale(&w.id), 1.0);
            }
        }
    }

    #[test]
    fn fov_step_for_scales_response_and_guards() {
        let base = WORLD_FOV_RAD;
        let delta = SPRINT_FOV_KICK_RAD;
        let target = base + delta;
        let dt = 1.0_f32 / 60.0;
        // Rifle, empty and unknown ids reproduce fov_step bit-for-bit across
        // every guard case.
        for id in ["rifle", "", "railgun"] {
            for (c, t, step) in [
                (base, target, dt),
                (base, target, 0.0),
                (base, f32::NAN, dt),
                (f32::NAN, target, dt),
                (base, target, -0.1),
            ] {
                assert_eq!(
                    fov_step_for(c, t, step, id).to_bits(),
                    fov_step(c, t, step).to_bits(),
                    "id {id:?} c {c} t {t} dt {step}"
                );
            }
        }
        // Single frame from base toward target at dt = 1/60.
        let sniper_one = fov_step_for(base, target, dt, "sniper");
        let expect = base + delta * (FOV_RESPONSE_PER_S * 0.85) / 60.0;
        assert!((sniper_one - expect).abs() < 1e-6, "sniper {sniper_one}");
        let rifle_one = fov_step_for(base, target, dt, "rifle");
        let expect = base + delta * (FOV_RESPONSE_PER_S / 60.0);
        assert!((rifle_one - expect).abs() < 1e-6, "rifle {rifle_one}");
        let smg_one = fov_step_for(base, target, dt, "smg");
        let expect = base + delta * (FOV_RESPONSE_PER_S * 1.25) / 60.0;
        assert!((smg_one - expect).abs() < 1e-6, "smg {smg_one}");
        // Second phase: from 40% of the way at dt = 1/30 (half velocity).
        let start = base + 0.4 * delta;
        let half_dt = 1.0_f32 / 30.0;
        let sniper_mid = fov_step_for(start, target, half_dt, "sniper");
        let expect = base + delta * (0.4 + 0.6 * (FOV_RESPONSE_PER_S * 0.85) / 30.0);
        assert!((sniper_mid - expect).abs() < 1e-6, "sniper {sniper_mid}");
        let rifle_mid = fov_step_for(start, target, half_dt, "rifle");
        let expect = base + delta * (0.4 + 0.6 * (FOV_RESPONSE_PER_S / 30.0));
        assert!((rifle_mid - expect).abs() < 1e-6, "rifle {rifle_mid}");
        let smg_mid = fov_step_for(start, target, half_dt, "smg");
        let expect = base + delta * (0.4 + 0.6 * (FOV_RESPONSE_PER_S * 1.25) / 30.0);
        assert!((smg_mid - expect).abs() < 1e-6, "smg {smg_mid}");
        let all_ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        for id in all_ids {
            // A large dt clamps the factor to 1 and lands exactly on target.
            assert_eq!(fov_step_for(base, target, 10.0, id), target, "id {id:?}");
            // Invalid dt values leave the finite current unchanged.
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    fov_step_for(base, target, bad_dt, id),
                    base,
                    "id {id:?} dt {bad_dt}"
                );
            }
            // Non-finite target values leave the finite current unchanged.
            for bad_target in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    fov_step_for(base, bad_target, dt, id),
                    base,
                    "id {id:?} target {bad_target}"
                );
            }
            // A non-finite current snaps to the finite target.
            assert_eq!(fov_step_for(f32::NAN, target, dt, id), target, "id {id:?}");
        }
        // 120-frame simulation out and back at 60 Hz: finite, monotonic,
        // bounded, and settled within 1e-4 of each endpoint.
        for id in all_ids {
            let mut fov = base;
            for _ in 0..120 {
                let next = fov_step_for(fov, target, dt, id);
                assert!(next.is_finite(), "id {id:?}");
                assert!(next >= fov, "id {id:?} {next} < {fov}");
                assert!(next <= target, "id {id:?} {next} > {target}");
                fov = next;
            }
            assert!(
                (target - fov).abs() < 1e-4,
                "id {id:?} residual to target {}",
                target - fov
            );
            fov = target;
            for _ in 0..120 {
                let next = fov_step_for(fov, base, dt, id);
                assert!(next.is_finite(), "id {id:?}");
                assert!(next <= fov, "id {id:?} {next} > {fov}");
                assert!(next >= base, "id {id:?} {next} < {base}");
                fov = next;
            }
            assert!(
                (fov - base).abs() < 1e-4,
                "id {id:?} residual to base {}",
                fov - base
            );
        }
        // Frames to cover at least 90% of the kick at 60 Hz: the SMG gets
        // there quickest, the sniper slowest.
        let frames_to_90 = |id: &str| -> u32 {
            let mut fov = base;
            for n in 1..=1000 {
                fov = fov_step_for(fov, target, dt, id);
                if fov - base >= 0.9 * delta {
                    return n;
                }
            }
            u32::MAX
        };
        let sniper_frames = frames_to_90("sniper");
        let shotgun_frames = frames_to_90("shotgun");
        let lmg_frames = frames_to_90("lmg");
        let rifle_frames = frames_to_90("rifle");
        let smg_frames = frames_to_90("smg");
        assert_eq!(smg_frames, 13, "smg frames {smg_frames}");
        assert_eq!(rifle_frames, 17, "rifle frames {rifle_frames}");
        assert_eq!(sniper_frames, 20, "sniper frames {sniper_frames}");
        assert_eq!(lmg_frames, 18, "lmg frames {lmg_frames}");
        assert_eq!(shotgun_frames, 19, "shotgun frames {shotgun_frames}");
        assert!(smg_frames < rifle_frames, "{smg_frames} vs {rifle_frames}");
        assert!(
            rifle_frames < sniper_frames,
            "{rifle_frames} vs {sniper_frames}"
        );
        // Deterministic replay: repeated runs are bit-identical.
        for id in all_ids {
            let run = |weapon_id: &str| -> Vec<u32> {
                let mut fov = base;
                let mut bits = Vec::with_capacity(60);
                for _ in 0..60 {
                    fov = fov_step_for(fov, target, dt, weapon_id);
                    bits.push(fov.to_bits());
                }
                bits
            };
            assert_eq!(run(id), run(id), "id {id:?}");
        }
    }

    #[test]
    fn user_base_fov_defaults_clamps_and_rejects_non_finite() {
        // Default 75 degrees equals the historical world FOV.
        assert!((user_base_fov(75.0) - WORLD_FOV_RAD).abs() < 1e-6);
        assert!((user_base_fov(90.0) - 90.0_f32.to_radians()).abs() < 1e-6);
        assert!((user_base_fov(10.0) - 60.0_f32.to_radians()).abs() < 1e-6);
        assert!((user_base_fov(200.0) - 110.0_f32.to_radians()).abs() < 1e-6);
        assert_eq!(user_base_fov(f32::NAN), WORLD_FOV_RAD);
        assert_eq!(user_base_fov(f32::INFINITY), WORLD_FOV_RAD);
        assert_eq!(user_base_fov(f32::NEG_INFINITY), WORLD_FOV_RAD);
    }

    #[test]
    fn sprint_kick_adds_on_top_of_user_base_fov() {
        let base = user_base_fov(90.0);
        let full = speed_fov(base, 7.0, 4.5, 7.0);
        assert!((full - 96.0_f32.to_radians()).abs() < 1e-5);
        // Walk speed stays exactly at the user's base FOV.
        assert_eq!(speed_fov(base, 4.5, 4.5, 7.0), base);
    }

    #[test]
    fn fov_recoil_kick_settles_smoothly() {
        let kick = FOV_RECOIL_KICK_RAD;
        assert!((kick - 0.006).abs() < 1e-6);
        // Non-finite recoil never poisons the camera FOV.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(fov_recoil_kick(bad), 0.0, "recoil {bad}");
        }
        // Zero and negative recoil give exactly zero kick (rest unchanged).
        for rest in [0.0_f32, -0.5] {
            assert_eq!(fov_recoil_kick(rest), 0.0, "recoil {rest}");
        }
        // Eased display weight: sub-unit smoothstep, linear excess above 1.0.
        for (recoil, expect) in [
            (0.25_f32, 0.0009375_f32),
            (0.5, 0.003),
            (0.75, 0.0050625),
            (1.0, 0.006),
            (1.25, 0.0075),
            (1.35, 0.0081),
            (1.5, 0.009),
            (2.5, 0.009),
        ] {
            let got = fov_recoil_kick(recoil);
            assert!(
                (got - expect).abs() < 1e-6,
                "recoil {recoil} got {got} expect {expect}"
            );
        }
        // Near rest the kick eases in with zero slope.
        let near_rest = fov_recoil_kick(0.01);
        assert!(
            (0.0..=1e-3 * kick).contains(&near_rest),
            "near rest {near_rest}"
        );
        // Near full weight the kick is within tolerance of the peak.
        assert!((fov_recoil_kick(0.99) - kick).abs() < 1e-5);
        // 100-sample sweep up to the clamp: finite, bounded, non-decreasing,
        // and deterministic.
        let upper = 0.009_f32 + 1e-5;
        let mut prev = f32::NEG_INFINITY;
        for i in 0..=100 {
            let recoil = i as f32 / 99.0 * 1.5;
            let got = fov_recoil_kick(recoil);
            assert!(got.is_finite(), "recoil {recoil}");
            assert!(
                (-1e-5_f32..=upper).contains(&got),
                "recoil {recoil} got {got}"
            );
            assert!(got >= prev - 1e-6, "recoil {recoil} got {got} prev {prev}");
            assert_eq!(
                got.to_bits(),
                fov_recoil_kick(recoil).to_bits(),
                "recoil {recoil}"
            );
            prev = got;
        }
        assert_eq!(
            fov_recoil_kick(0.37).to_bits(),
            fov_recoil_kick(0.37).to_bits()
        );
    }

    #[test]
    fn fov_recoil_kick_adds_to_speed_fov_without_touching_rest() {
        let kick = FOV_RECOIL_KICK_RAD;
        let base = WORLD_FOV_RAD;
        let speed = speed_fov_for(base, 7.0, 4.5, 7.0, "rifle");
        // Zero recoil leaves the speed-FOV target unchanged.
        let rest = speed + fov_recoil_kick(0.0);
        assert!((rest - speed).abs() < 1e-6);
        // The recoil punch layers on top of the speed kick.
        assert!((speed + fov_recoil_kick(0.5) - speed - 0.003).abs() < 1e-5);
        assert!((speed + fov_recoil_kick(1.0) - speed - kick).abs() < 1e-5);
        // Heavy-weapon peak amplitude is preserved on the scaled speed FOV.
        let sniper = speed_fov_for(base, 7.0, 4.5, 7.0, "sniper");
        let sniper_peak = sniper + fov_recoil_kick(1.35);
        assert!((sniper_peak - sniper - 0.0081).abs() < 1e-5);
        // Non-finite recoil adds nothing.
        assert!((speed + fov_recoil_kick(f32::NAN) - speed).abs() < 1e-6);
        // Clamped recoil keeps the target bounded.
        assert!(speed + fov_recoil_kick(2.0) <= speed + 0.009 + 1e-6);
        // Deterministic composition.
        assert_eq!(
            (speed + fov_recoil_kick(0.37)).to_bits(),
            (speed + fov_recoil_kick(0.37)).to_bits()
        );
    }

    #[test]
    fn fov_speed_with_grapple_includes_vertical_only_when_attached() {
        // Not attached: hspeed passes through untouched, including negatives
        // and non-finite values (whose NaN/inf character is preserved).
        for h in [0.0_f32, 3.0, 7.5, -2.0] {
            assert_eq!(fov_speed_with_grapple(h, 9.0, false), h);
            assert_eq!(fov_speed_with_grapple(h, -9.0, false), h);
        }
        assert!(fov_speed_with_grapple(f32::NAN, 4.0, false).is_nan());
        assert!(fov_speed_with_grapple(f32::INFINITY, 4.0, false).is_infinite());
        assert!(fov_speed_with_grapple(f32::INFINITY, 4.0, false).is_sign_positive());

        // Attached with no vertical speed: identical to hspeed.
        for h in [0.0_f32, 3.0, 8.0] {
            assert_eq!(fov_speed_with_grapple(h, 0.0, true), h);
        }

        // Attached: total 3D speed, sign-insensitive on the vertical axis.
        assert!((fov_speed_with_grapple(3.0, 4.0, true) - 5.0).abs() < 1e-6);
        assert!((fov_speed_with_grapple(0.0, 6.0, true) - 6.0).abs() < 1e-6);
        assert!((fov_speed_with_grapple(6.0, -8.0, true) - 10.0).abs() < 1e-6);
        assert!((fov_speed_with_grapple(-3.0, 4.0, true) - 5.0).abs() < 1e-6);

        // Attached non-finite hspeed falls back to hspeed unchanged.
        assert!(fov_speed_with_grapple(f32::NAN, 4.0, true).is_nan());
        let inf_speed = fov_speed_with_grapple(f32::INFINITY, 4.0, true);
        assert!(inf_speed.is_infinite() && inf_speed.is_sign_positive());
        assert!(fov_speed_with_grapple(f32::NEG_INFINITY, 4.0, true).is_infinite());

        // Attached finite hspeed with a non-finite vertical component falls
        // back to hspeed instead of poisoning the FOV target.
        for bad_v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(fov_speed_with_grapple(3.0, bad_v, true), 3.0);
        }

        // Squared-sum overflow falls back to the finite hspeed.
        let overflow = fov_speed_with_grapple(3e38, 3e38, true);
        assert!(overflow.is_finite());
        assert_eq!(overflow, 3e38);

        // Deterministic and non-negative, at least the horizontal magnitude.
        for (h, v) in [
            (0.0_f32, 0.0_f32),
            (3.0, 4.0),
            (6.0, -8.0),
            (-3.0, 4.0),
            (2.5, 9.0),
        ] {
            let a = fov_speed_with_grapple(h, v, true);
            let b = fov_speed_with_grapple(h, v, true);
            assert_eq!(a, b);
            assert!(a >= 0.0);
            assert!(a >= h.abs() - 1e-6);
        }
    }

    #[test]
    fn fov_speed_with_grapple_feeds_speed_fov() {
        let base = 75.0_f32.to_radians();
        let walk = 5.0_f32;
        let sprint = 9.0_f32;

        // Horizontal-only, not attached: below walk speed, so no kick at all.
        let horizontal_only =
            speed_fov(base, fov_speed_with_grapple(3.0, 8.0, false), walk, sprint);
        assert_eq!(horizontal_only, speed_fov(base, 3.0, walk, sprint));
        assert_eq!(horizontal_only, base);

        // Attached: vertical speed joins the 3D speed and drives a kick even
        // though horizontal speed alone is below walk speed.
        let attached = speed_fov(base, fov_speed_with_grapple(3.0, 8.0, true), walk, sprint);
        assert!(attached.is_finite());
        assert!(attached > horizontal_only);
        assert!(attached <= base + SPRINT_FOV_KICK_RAD + 1e-5);

        // Straight-up pull at sprint speed gets the full kick.
        let vertical_only = speed_fov(base, fov_speed_with_grapple(0.0, 9.0, true), walk, sprint);
        assert!((vertical_only - (base + SPRINT_FOV_KICK_RAD)).abs() < 1e-4);

        // Degenerate config (walk == sprint) still yields the base FOV.
        assert_eq!(
            speed_fov(base, fov_speed_with_grapple(3.0, 8.0, true), 9.0, 9.0),
            base
        );

        // The attached target carried through the smoothing step stays finite.
        let stepped = fov_step(base, attached, 1.0 / 60.0);
        assert!(stepped.is_finite());
        assert!(stepped > base && stepped <= attached);
    }

    #[test]
    fn weapon_finishes_cover_catalog_and_are_distinct() {
        let rifle = weapon_finish("rifle");
        // Unknown/future ids fall back to the rifle charcoal.
        assert_eq!(weapon_finish("plasma-launcher"), rifle);
        let ids = ["rifle", "shotgun", "sniper", "smg", "lmg"];
        let mut bodies: Vec<[f32; 3]> = Vec::new();
        for id in ids {
            let f = weapon_finish(id);
            for c in f.body.iter().chain(f.barrel.iter()).chain(f.grip.iter()) {
                assert!(c.is_finite() && (0.0..=1.0).contains(c), "{id} color {c}");
            }
            assert!(
                !bodies.contains(&f.body),
                "{id} body color duplicates another weapon"
            );
            bodies.push(f.body);
            // Parts differ within a finish so body/barrel/grip stay readable.
            assert_ne!(f.body, f.barrel, "{id}");
            assert_ne!(f.barrel, f.grip, "{id}");
        }
        // Every catalog weapon row is covered by a sane finish.
        for w in weapon_catalog() {
            let f = weapon_finish(&w.id);
            for c in f.body.iter().chain(f.barrel.iter()).chain(f.grip.iter()) {
                assert!(
                    c.is_finite() && (0.0..=1.0).contains(c),
                    "{} color {c}",
                    w.id
                );
            }
        }
    }

    #[test]
    fn apply_weapon_finish_recolors_shared_materials_in_place() {
        let mut materials = Assets::<StandardMaterial>::default();
        let body = materials.add(StandardMaterial::default());
        let barrel = materials.add(StandardMaterial::default());
        let grip = materials.add(StandardMaterial::default());
        let tracer = materials.add(StandardMaterial::default());
        let mut vm = Viewmodel {
            body_mat: Some(body.clone()),
            barrel_mat: Some(barrel.clone()),
            grip_mat: Some(grip.clone()),
            tracer_mat: Some(tracer.clone()),
            ..Default::default()
        };
        apply_weapon_finish(&mut vm, &mut materials, "shotgun");
        assert_eq!(vm.applied_finish.as_deref(), Some("shotgun"));
        let shotgun = weapon_finish("shotgun");
        let got_body = materials.get(&body).unwrap().base_color.to_srgba();
        assert!((got_body.red - shotgun.body[0]).abs() < 1e-3);
        assert!((got_body.green - shotgun.body[1]).abs() < 1e-3);
        assert!((got_body.blue - shotgun.body[2]).abs() < 1e-3);
        let got_barrel = materials.get(&barrel).unwrap().base_color.to_srgba();
        assert!((got_barrel.red - shotgun.barrel[0]).abs() < 1e-3);
        let got_grip = materials.get(&grip).unwrap().base_color.to_srgba();
        assert!((got_grip.blue - shotgun.grip[2]).abs() < 1e-3);
        // The three parts are distinct materials, not one shared color.
        assert_ne!(got_body.red, got_grip.red);
        // The shared tracer material gets this weapon's tracer tint too.
        let shotgun_tint = tracer_tint("shotgun");
        let tracer_mat = materials.get(&tracer).unwrap();
        let got_tracer_base = tracer_mat.base_color.to_srgba();
        assert!((got_tracer_base.red - shotgun_tint.base[0]).abs() < 1e-3);
        assert!((got_tracer_base.blue - shotgun_tint.base[2]).abs() < 1e-3);
        let expect_em = Color::srgb(
            shotgun_tint.emissive[0],
            shotgun_tint.emissive[1],
            shotgun_tint.emissive[2],
        )
        .to_linear();
        let got_emissive = tracer_mat.emissive;
        assert!((got_emissive.red - expect_em.red).abs() < 1e-2);
        assert!((got_emissive.blue - expect_em.blue).abs() < 1e-2);
        // Switching again mutates the SAME handles in place.
        apply_weapon_finish(&mut vm, &mut materials, "smg");
        let smg = weapon_finish("smg");
        let got_body = materials.get(&body).unwrap().base_color.to_srgba();
        assert!((got_body.blue - smg.body[2]).abs() < 1e-3);
        assert_ne!(smg.body, shotgun.body);
        assert_eq!(vm.body_mat.as_ref(), Some(&body));
        assert_eq!(vm.tracer_mat.as_ref(), Some(&tracer));
        let smg_tint = tracer_tint("smg");
        let got_tracer_base = materials.get(&tracer).unwrap().base_color.to_srgba();
        assert!((got_tracer_base.red - smg_tint.base[0]).abs() < 1e-3);
        assert_ne!(smg_tint.base, shotgun_tint.base);
    }

    #[test]
    fn tracer_tints_cover_catalog_and_keep_rifle_historical() {
        let rifle = tracer_tint("rifle");
        // Unknown ids fall back to the rifle's historical warm-amber tracer.
        assert_eq!(tracer_tint("plasma-launcher"), rifle);
        assert_eq!(rifle.base, [1.0, 0.85, 0.40]);
        assert_eq!(rifle.emissive, [1.60, 1.05, 0.35]);
        let ids = ["rifle", "shotgun", "sniper", "smg", "lmg"];
        let mut bases: Vec<[f32; 3]> = Vec::new();
        for id in ids {
            let t = tracer_tint(id);
            for c in t.base.iter().chain(t.emissive.iter()) {
                assert!(c.is_finite() && (0.0..=2.0).contains(c), "{id} color {c}");
            }
            assert!(
                !bases.contains(&t.base),
                "{id} tracer base duplicates another weapon"
            );
            bases.push(t.base);
            // Emissive stays hot on at least one channel so tracers bloom.
            assert!(t.emissive.iter().any(|c| *c > 1.0), "{id} emissive not hot");
        }
        // Sniper reads cool (blue-dominant), shotgun warm (red-dominant).
        let sniper = tracer_tint("sniper");
        assert!(sniper.base[2] > sniper.base[0]);
        let shotgun = tracer_tint("shotgun");
        assert!(shotgun.base[0] > shotgun.base[2]);
        // Every catalog weapon has a sane tint.
        for w in weapon_catalog() {
            let t = tracer_tint(&w.id);
            assert!(
                t.base
                    .iter()
                    .chain(t.emissive.iter())
                    .all(|c| c.is_finite())
            );
        }
    }

    #[test]
    fn tracer_shimmer_bounded_guards_and_periodic() {
        let amp = TRACER_SHIMMER_AMP;
        let rate = TRACER_SHIMMER_RAD_PER_S;
        assert!((amp - 0.12).abs() < 1e-6, "amp {amp}");
        assert!((rate - 29.0).abs() < 1e-6, "rate {rate}");
        assert!(amp.is_finite() && amp > 0.0 && amp < 0.25);
        assert!(rate.is_finite() && rate > 0.0);
        // Non-finite elapsed time is guarded to the no-op multiplier.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(tracer_shimmer(bad), 1.0, "bad time {bad}");
        }
        assert!(
            (tracer_shimmer(0.0) - 1.0).abs() < 1e-6,
            "t=0 shimmer {}",
            tracer_shimmer(0.0)
        );
        let crest_t = std::f32::consts::TAU / (4.0 * rate);
        let trough_t = 3.0 * std::f32::consts::TAU / (4.0 * rate);
        assert!(
            (tracer_shimmer(crest_t) - (1.0 + amp)).abs() < 1e-5,
            "crest shimmer {}",
            tracer_shimmer(crest_t)
        );
        assert!(
            (tracer_shimmer(trough_t) - (1.0 - amp)).abs() < 1e-5,
            "trough shimmer {}",
            tracer_shimmer(trough_t)
        );
        // Periodic with TAU / rate.
        let period = std::f32::consts::TAU / rate;
        let drift = (tracer_shimmer(0.31 + period) - tracer_shimmer(0.31)).abs();
        assert!(drift < 1e-4, "period drift {drift}");
        // Sweep a full cycle: finite, positive, bounded and deterministic.
        for i in 0..200 {
            let t = period * (i as f32 / 199.0);
            let s = tracer_shimmer(t);
            assert!(s.is_finite(), "sweep t {t} not finite");
            assert!(s > 0.0, "sweep t {t} shimmer {s} not positive");
            assert!(
                (1.0 - amp - 1e-6..=1.0 + amp + 1e-6).contains(&s),
                "sweep t {t} shimmer {s} out of bounds"
            );
            assert_eq!(s, tracer_shimmer(t), "sweep t {t} nondeterministic");
        }
    }

    #[test]
    fn tracer_shimmered_tint_scales_tint_and_guards() {
        let amp = TRACER_SHIMMER_AMP;
        let rate = TRACER_SHIMMER_RAD_PER_S;
        let crest = std::f32::consts::TAU / (4.0 * rate);
        let trough = 3.0 * crest;
        let ids = ["rifle", "shotgun", "sniper", "smg", "lmg", "", "railgun"];
        for id in ids {
            let base = tracer_tint(id);
            for t in [0.0f32, 0.11, 0.31, crest, trough] {
                let got = tracer_shimmered_tint(id, t);
                let m = tracer_shimmer(t);
                for ch in 0..3 {
                    let got_base = got.base[ch];
                    let got_em = got.emissive[ch];
                    assert!(got_base.is_finite(), "{id} @ {t} base[{ch}] not finite");
                    assert!(got_em.is_finite(), "{id} @ {t} emissive[{ch}] not finite");
                    assert!(
                        (got_base - base.base[ch] * m).abs() < 1e-5,
                        "{id} @ {t} base[{ch}] {got_base} vs {}",
                        base.base[ch] * m
                    );
                    assert!(
                        (got_em - base.emissive[ch] * m).abs() < 1e-5,
                        "{id} @ {t} emissive[{ch}] {got_em} vs {}",
                        base.emissive[ch] * m
                    );
                }
            }
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(tracer_shimmered_tint(id, bad), base, "{id} bad time {bad}");
            }
            let at_zero = tracer_shimmered_tint(id, 0.0);
            let at_crest = tracer_shimmered_tint(id, crest);
            let at_trough = tracer_shimmered_tint(id, trough);
            for ch in 0..3 {
                assert!(
                    (at_zero.base[ch] - base.base[ch]).abs() < 1e-6,
                    "{id} t=0 base[{ch}] {} vs {}",
                    at_zero.base[ch],
                    base.base[ch]
                );
                assert!(
                    (at_zero.emissive[ch] - base.emissive[ch]).abs() < 1e-6,
                    "{id} t=0 emissive[{ch}] {} vs {}",
                    at_zero.emissive[ch],
                    base.emissive[ch]
                );
                let crest_base = base.base[ch] * (1.0 + amp);
                let crest_em = base.emissive[ch] * (1.0 + amp);
                assert!(
                    (at_crest.base[ch] - crest_base).abs() < 1e-5,
                    "{id} crest base[{ch}] {} vs {crest_base}",
                    at_crest.base[ch]
                );
                assert!(
                    (at_crest.emissive[ch] - crest_em).abs() < 1e-5,
                    "{id} crest emissive[{ch}] {} vs {crest_em}",
                    at_crest.emissive[ch]
                );
                let trough_base = base.base[ch] * (1.0 - amp);
                let trough_em = base.emissive[ch] * (1.0 - amp);
                assert!(
                    (at_trough.base[ch] - trough_base).abs() < 1e-5,
                    "{id} trough base[{ch}] {} vs {trough_base}",
                    at_trough.base[ch]
                );
                assert!(
                    (at_trough.emissive[ch] - trough_em).abs() < 1e-5,
                    "{id} trough emissive[{ch}] {} vs {trough_em}",
                    at_trough.emissive[ch]
                );
            }
            // Deterministic across repeated calls.
            assert_eq!(
                tracer_shimmered_tint(id, crest),
                tracer_shimmered_tint(id, crest),
                "{id} nondeterministic"
            );
            assert_eq!(
                tracer_shimmered_tint(id, 0.11),
                tracer_shimmered_tint(id, 0.11),
                "{id} nondeterministic"
            );
        }
    }

    #[test]
    fn tracer_shimmer_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let amp = TRACER_SHIMMER_AMP;
        let rate = TRACER_SHIMMER_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;

        // Eased matches legacy at crest, trough and both crossings.
        for t in [crest_t, trough_t, 0.0, PI / rate] {
            assert!(
                (tracer_shimmer_eased(t) - tracer_shimmer(t)).abs() <= 1e-6,
                "legacy parity at {t}"
            );
        }
        assert!((tracer_shimmer_eased(crest_t) - (1.0 + amp)).abs() <= 1e-5);
        assert!((tracer_shimmer_eased(trough_t) - (1.0 - amp)).abs() <= 1e-5);
        assert!((tracer_shimmer_eased(0.0) - 1.0).abs() <= 1e-6);

        // The smoothstep shoulders move faster than the raw sine.
        let upper_t = FRAC_PI_4 / rate;
        let upper = tracer_shimmer_eased(upper_t);
        let upper_legacy = tracer_shimmer(upper_t);
        assert!(upper > upper_legacy, "{upper} <= {upper_legacy}");
        assert!(upper <= 1.0 + amp + 1e-6);
        let lower_t = -FRAC_PI_4 / rate;
        let lower = tracer_shimmer_eased(lower_t);
        let lower_legacy = tracer_shimmer(lower_t);
        assert!(lower < lower_legacy, "{lower} >= {lower_legacy}");
        assert!(lower >= 1.0 - amp - 1e-6);

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(tracer_shimmer_eased(bad), 1.0, "{bad}");
        }

        // Sweep 0..=100 seconds stays finite, positive, bounded and
        // deterministic.
        for i in 0..=200 {
            let t = i as f32 * 0.5;
            let s = tracer_shimmer_eased(t);
            assert_eq!(s, tracer_shimmer_eased(t), "sample {i} nondeterministic");
            assert!(s.is_finite(), "sample {i} non-finite");
            assert!(s > 0.0, "sample {i} non-positive");
            assert!(
                s >= 1.0 - amp - 1e-5 && s <= 1.0 + amp + 1e-5,
                "sample {i} out of bounds: {s}"
            );
        }

        for id in ["rifle", "sniper", "shotgun", "smg", "lmg", ""] {
            let base = tracer_tint(id);
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    tracer_shimmered_tint_eased(id, bad),
                    base,
                    "{id} bad time {bad}"
                );
            }
            // Peaks and crossings: channels scale by the eased factor and
            // match the legacy tinted helper.
            for t in [crest_t, trough_t, 0.0, PI / rate] {
                let got = tracer_shimmered_tint_eased(id, t);
                let legacy = tracer_shimmered_tint(id, t);
                let m = tracer_shimmer_eased(t);
                for ch in 0..3 {
                    assert!(
                        (got.base[ch] - base.base[ch] * m).abs() <= 1e-5,
                        "{id} @ {t} base[{ch}] {} vs {}",
                        got.base[ch],
                        base.base[ch] * m
                    );
                    assert!(
                        (got.emissive[ch] - base.emissive[ch] * m).abs() <= 1e-5,
                        "{id} @ {t} emissive[{ch}] {} vs {}",
                        got.emissive[ch],
                        base.emissive[ch] * m
                    );
                    assert!(
                        (got.base[ch] - legacy.base[ch]).abs() <= 1e-5,
                        "{id} @ {t} base[{ch}] legacy parity {} vs {}",
                        got.base[ch],
                        legacy.base[ch]
                    );
                    assert!(
                        (got.emissive[ch] - legacy.emissive[ch]).abs() <= 1e-5,
                        "{id} @ {t} emissive[{ch}] legacy parity {} vs {}",
                        got.emissive[ch],
                        legacy.emissive[ch]
                    );
                }
            }
            // Upper shoulder: eased tint sits further from the base tint in
            // the same direction than legacy, bounded by the eased factor.
            let eased_up = tracer_shimmered_tint_eased(id, upper_t);
            let legacy_up = tracer_shimmered_tint(id, upper_t);
            let m_up = tracer_shimmer_eased(upper_t);
            for ch in 0..3 {
                assert!(
                    (eased_up.base[ch] - base.base[ch] * m_up).abs() <= 1e-5,
                    "{id} upper base[{ch}]"
                );
                assert!(
                    (eased_up.emissive[ch] - base.emissive[ch] * m_up).abs() <= 1e-5,
                    "{id} upper emissive[{ch}]"
                );
                assert!(
                    eased_up.base[ch] > legacy_up.base[ch],
                    "{id} upper base[{ch}] {} <= {}",
                    eased_up.base[ch],
                    legacy_up.base[ch]
                );
                assert!(
                    eased_up.emissive[ch] > legacy_up.emissive[ch],
                    "{id} upper emissive[{ch}] {} <= {}",
                    eased_up.emissive[ch],
                    legacy_up.emissive[ch]
                );
            }
            // Sweep 0..=100 seconds: finite, bounded by the scaled tint and
            // deterministic.
            for i in 0..=100 {
                let t = i as f32;
                let got = tracer_shimmered_tint_eased(id, t);
                let m = tracer_shimmer_eased(t);
                let again = tracer_shimmered_tint_eased(id, t);
                assert_eq!(got, again, "{id} @ {t} nondeterministic");
                for ch in 0..3 {
                    assert!(
                        got.base[ch].is_finite() && got.emissive[ch].is_finite(),
                        "{id} @ {t} ch {ch} non-finite"
                    );
                    assert!(
                        (got.base[ch] - base.base[ch] * m).abs() <= 1e-5,
                        "{id} @ {t} base[{ch}] out of scaled bounds"
                    );
                    assert!(
                        (got.emissive[ch] - base.emissive[ch] * m).abs() <= 1e-5,
                        "{id} @ {t} emissive[{ch}] out of scaled bounds"
                    );
                }
            }
        }
    }

    #[test]
    fn muzzle_light_color_matches_tracer_base_per_weapon() {
        let rifle = muzzle_light_color("rifle").to_srgba();
        assert!((rifle.red - 1.0).abs() < 1e-3);
        assert!((rifle.green - 0.85).abs() < 1e-3);
        assert!((rifle.blue - 0.40).abs() < 1e-3);
        // Unknown ids fall back to the rifle hue.
        let unknown = muzzle_light_color("plasma-launcher").to_srgba();
        assert!((unknown.red - rifle.red).abs() < 1e-4);
        for w in weapon_catalog() {
            let t = tracer_tint(&w.id);
            let c = muzzle_light_color(&w.id).to_srgba();
            assert!((c.red - t.base[0]).abs() < 1e-3, "{} red", w.id);
            assert!((c.green - t.base[1]).abs() < 1e-3, "{} green", w.id);
            assert!((c.blue - t.base[2]).abs() < 1e-3, "{} blue", w.id);
        }
        // Sniper light is cool (blue-dominant); shotgun is warm.
        let sniper = muzzle_light_color("sniper").to_srgba();
        assert!(sniper.blue > sniper.red);
        let shotgun = muzzle_light_color("shotgun").to_srgba();
        assert!(shotgun.red > shotgun.blue);
    }

    #[test]
    fn muzzle_light_scale_per_weapon_and_catalog() {
        assert_eq!(muzzle_light_scale("rifle"), 1.0);
        assert_eq!(muzzle_light_scale("plasma-launcher"), 1.0);
        assert_eq!(muzzle_light_scale(""), 1.0);
        assert!((muzzle_light_scale("sniper") - 1.4).abs() < 1e-6);
        assert!((muzzle_light_scale("shotgun") - 1.25).abs() < 1e-6);
        assert!((muzzle_light_scale("lmg") - 1.1).abs() < 1e-6);
        assert!((muzzle_light_scale("smg") - 0.75).abs() < 1e-6);
        // Heavier guns flash brighter; the smg is the softest.
        let smg = muzzle_light_scale("smg");
        let rifle = muzzle_light_scale("rifle");
        let lmg = muzzle_light_scale("lmg");
        let shotgun = muzzle_light_scale("shotgun");
        let sniper = muzzle_light_scale("sniper");
        assert!(smg < rifle && rifle < lmg && lmg < shotgun && shotgun < sniper);
        for w in weapon_catalog() {
            let s = muzzle_light_scale(&w.id);
            assert!(s.is_finite(), "{} scale not finite", w.id);
            assert!((0.5..=1.5).contains(&s), "{} scale {s} out of range", w.id);
            assert!(s > 0.0, "{} scale not positive", w.id);
        }
        // Deterministic across repeated calls.
        for id in ["rifle", "smg", "lmg", "shotgun", "sniper", "unknown"] {
            assert_eq!(muzzle_light_scale(id), muzzle_light_scale(id));
        }
        assert_eq!(MUZZLE_LIGHT_BASE_INTENSITY, 4000.0);
        let base = std::hint::black_box(MUZZLE_LIGHT_BASE_INTENSITY);
        assert!(base.is_finite());
        assert!(base > 0.0);
    }

    #[test]
    fn muzzle_light_intensity_scales_with_timer_and_weapon() {
        for bad in [0.0, -0.01, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(muzzle_light_intensity("rifle", bad), 0.0, "timer {bad}");
        }
        assert!((muzzle_light_intensity("rifle", 0.04) - 2000.0).abs() < 1e-3);
        assert!((muzzle_light_intensity("rifle", 0.08) - 4000.0).abs() < 1e-3);
        assert!((muzzle_light_intensity("rifle", 0.2) - 4000.0).abs() < 1e-3);
        // Full-window peaks are evaluated at each weapon's own flash window.
        let sniper_life = muzzle_flash_life_s("sniper");
        let shotgun_life = muzzle_flash_life_s("shotgun");
        let lmg_life = muzzle_flash_life_s("lmg");
        let rifle_life = muzzle_flash_life_s("rifle");
        let smg_life = muzzle_flash_life_s("smg");
        assert!((muzzle_light_intensity("sniper", sniper_life) - 5600.0).abs() < 1e-3);
        assert!((muzzle_light_intensity("shotgun", shotgun_life) - 5000.0).abs() < 1e-3);
        assert!((muzzle_light_intensity("lmg", lmg_life) - 4400.0).abs() < 1e-3);
        assert!((muzzle_light_intensity("rifle", rifle_life) - 4000.0).abs() < 1e-3);
        assert!((muzzle_light_intensity("smg", smg_life) - 3000.0).abs() < 1e-3);
        // Half-window intensity is exactly half of each weapon's peak.
        assert!((muzzle_light_intensity("sniper", sniper_life * 0.5) - 2800.0).abs() < 1e-3);
        assert!((muzzle_light_intensity("shotgun", shotgun_life * 0.5) - 2500.0).abs() < 1e-3);
        assert!((muzzle_light_intensity("lmg", lmg_life * 0.5) - 2200.0).abs() < 1e-3);
        assert!((muzzle_light_intensity("rifle", rifle_life * 0.5) - 2000.0).abs() < 1e-3);
        assert!((muzzle_light_intensity("smg", smg_life * 0.5) - 1500.0).abs() < 1e-3);
        // Peak ordering at each weapon's own full window: heavier guns flash
        // brighter, the SMG is the softest.
        let sniper = muzzle_light_intensity("sniper", sniper_life);
        let shotgun = muzzle_light_intensity("shotgun", shotgun_life);
        let lmg = muzzle_light_intensity("lmg", lmg_life);
        let rifle = muzzle_light_intensity("rifle", rifle_life);
        let smg = muzzle_light_intensity("smg", smg_life);
        assert!(sniper > shotgun && shotgun > lmg && lmg > rifle && rifle > smg);
        // Timers past the full window stay clamped at the peak.
        for (id, peak) in [
            ("sniper", sniper),
            ("shotgun", shotgun),
            ("lmg", lmg),
            ("rifle", rifle),
            ("smg", smg),
        ] {
            let life = muzzle_flash_life_s(id);
            let clamped = muzzle_light_intensity(id, life * 2.0);
            assert!(
                (clamped - peak).abs() < 1e-3,
                "{id} past-window {clamped} should clamp to peak {peak}"
            );
        }
        for id in ["rifle", "smg", "lmg", "shotgun", "sniper", "unknown", ""] {
            for timer in [0.0, 0.01, 0.04, 0.08, 0.2, -0.1, f32::NAN, f32::INFINITY] {
                let v = muzzle_light_intensity(id, timer);
                assert!(v.is_finite(), "{id} @ {timer} not finite");
                assert!(v >= 0.0, "{id} @ {timer} negative");
                assert_eq!(v, muzzle_light_intensity(id, timer), "{id} @ {timer}");
            }
        }
    }

    #[test]
    fn muzzle_light_intensity_eased_decays_quadratically() {
        let base_i = MUZZLE_LIGHT_BASE_INTENSITY;
        assert!((base_i - 4000.0).abs() < 1e-3);
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", ""] {
            let life = muzzle_flash_life_s(id);
            let peak = base_i * muzzle_light_scale(id);
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.05] {
                assert_eq!(
                    muzzle_light_intensity_eased(id, bad),
                    0.0,
                    "{id} bad timer {bad}"
                );
            }
            assert!((muzzle_light_intensity_eased(id, life) - peak).abs() < 1e-3);
            assert!((muzzle_light_intensity_eased(id, life * 2.0) - peak).abs() < 1e-3);
            assert!((muzzle_light_intensity_eased(id, life * 0.5) - peak * 0.25).abs() < 1e-3);
            assert!((muzzle_light_intensity_eased(id, life * 0.25) - peak * 0.0625).abs() < 1e-3);
            assert!((muzzle_light_intensity_eased(id, life * 0.75) - peak * 0.5625).abs() < 1e-3);
            assert!((muzzle_light_intensity_eased(id, life * 0.05) - peak * 0.0025).abs() < 1e-3);
            let mut prev = 0.0f32;
            for i in 0..100 {
                let timer = life * i as f32 / 99.0;
                let v = muzzle_light_intensity_eased(id, timer);
                assert!(v.is_finite(), "{id} @ {timer} not finite");
                assert!(v >= prev - 1e-3, "{id} decreased at {timer}: {prev} -> {v}");
                assert!(
                    (-1e-3..=peak + 1e-3).contains(&v),
                    "{id} @ {timer} out of bounds {v} (peak {peak})"
                );
                assert!(
                    v <= muzzle_light_intensity(id, timer) + 1e-3,
                    "{id} @ {timer} exceeded legacy linear {v}"
                );
                assert_eq!(
                    v.to_bits(),
                    muzzle_light_intensity_eased(id, timer).to_bits(),
                    "{id} @ {timer} not deterministic"
                );
                prev = v;
            }
        }
        // Half-window values for the named weapon ids (timer factor 0.25).
        assert!(
            (muzzle_light_intensity_eased("sniper", muzzle_flash_life_s("sniper") * 0.5) - 1400.0)
                .abs()
                < 1e-3
        );
        assert!(
            (muzzle_light_intensity_eased("shotgun", muzzle_flash_life_s("shotgun") * 0.5)
                - 1250.0)
                .abs()
                < 1e-3
        );
        assert!(
            (muzzle_light_intensity_eased("lmg", muzzle_flash_life_s("lmg") * 0.5) - 1100.0).abs()
                < 1e-3
        );
        assert!(
            (muzzle_light_intensity_eased("rifle", muzzle_flash_life_s("rifle") * 0.5) - 1000.0)
                .abs()
                < 1e-3
        );
        assert!(
            (muzzle_light_intensity_eased("smg", muzzle_flash_life_s("smg") * 0.5) - 750.0).abs()
                < 1e-3
        );
    }

    #[test]
    fn muzzle_light_intensity_eased_matches_legacy_at_ends_and_composes_with_flicker() {
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", ""] {
            let life = muzzle_flash_life_s(id);
            let peak = MUZZLE_LIGHT_BASE_INTENSITY * muzzle_light_scale(id);
            assert!(peak > 0.0);
            for timer in [0.0f32, -0.05, life, life * 2.0] {
                let eased = muzzle_light_intensity_eased(id, timer);
                let legacy = muzzle_light_intensity(id, timer);
                assert!(
                    (eased - legacy).abs() < 1e-3,
                    "{id} endpoint {timer}: eased {eased} vs legacy {legacy}"
                );
            }
            for timer in [life * 0.25, life * 0.5, life * 0.75] {
                let eased = muzzle_light_intensity_eased(id, timer);
                let legacy = muzzle_light_intensity(id, timer);
                assert!(
                    eased <= legacy - 1e-3,
                    "{id} interior {timer}: eased {eased} not below legacy {legacy}"
                );
                assert!(eased >= -1e-6, "{id} interior {timer}: negative {eased}");
            }
            let timer = life * 0.5;
            let e = muzzle_light_intensity_eased(id, timer);
            for t in [0.0f32, 0.013, 0.31, 1.7] {
                let f = muzzle_light_flicker_for(id, t);
                let v = e * f;
                assert!(v.is_finite(), "{id} @ {t} not finite");
                assert!(
                    v >= e * MUZZLE_LIGHT_FLICKER_MIN - 1e-3,
                    "{id} @ {t} below flicker trough {v}"
                );
                assert!(v <= e + 1e-3, "{id} @ {t} above eased peak {v}");
                assert!(
                    v <= muzzle_light_intensity(id, timer) + 1e-3,
                    "{id} @ {t} exceeded legacy linear {v}"
                );
                assert_eq!(
                    v.to_bits(),
                    (e * muzzle_light_flicker_for(id, t)).to_bits(),
                    "{id} @ {t} not deterministic"
                );
            }
        }
    }

    #[test]
    fn muzzle_flash_life_scale_biases_heavy_and_smg() {
        assert!((muzzle_flash_life_scale("sniper") - 1.25).abs() < 1e-6);
        assert!((muzzle_flash_life_scale("lmg") - 1.15).abs() < 1e-6);
        assert!((muzzle_flash_life_scale("shotgun") - 1.1).abs() < 1e-6);
        assert!((muzzle_flash_life_scale("smg") - 0.85).abs() < 1e-6);
        assert_eq!(muzzle_flash_life_scale("rifle"), 1.0);
        assert_eq!(muzzle_flash_life_scale(""), 1.0);
        assert_eq!(muzzle_flash_life_scale("railgun"), 1.0);
        let sniper = muzzle_flash_life_scale("sniper");
        let lmg = muzzle_flash_life_scale("lmg");
        let shotgun = muzzle_flash_life_scale("shotgun");
        let rifle = muzzle_flash_life_scale("rifle");
        let smg = muzzle_flash_life_scale("smg");
        assert!(sniper > lmg && lmg > shotgun && shotgun > rifle && rifle > smg);
        for w in weapon_catalog() {
            let s = muzzle_flash_life_scale(&w.id);
            assert!(
                s.is_finite() && s > 0.0,
                "{} scale {s} not finite positive",
                w.id
            );
            assert!(
                (0.8..=1.3).contains(&s),
                "{} scale {s} out of range [0.8, 1.3]",
                w.id
            );
        }
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"] {
            assert_eq!(muzzle_flash_life_scale(id), muzzle_flash_life_scale(id));
        }
    }

    #[test]
    fn muzzle_flash_life_s_scales_base_window() {
        assert_eq!(MUZZLE_FLASH_LIFE_S, 0.08);
        let base = std::hint::black_box(MUZZLE_FLASH_LIFE_S);
        assert!(base.is_finite() && base > 0.0);
        for id in ["sniper", "lmg", "shotgun", "smg", "rifle"] {
            let life = muzzle_flash_life_s(id);
            let expected = MUZZLE_FLASH_LIFE_S * muzzle_flash_life_scale(id);
            assert!(
                (life - expected).abs() < 1e-6,
                "{id} life {life} vs expected {expected}"
            );
            assert!(life.is_finite() && life > 0.0, "{id} life {life} invalid");
        }
        assert!((muzzle_flash_life_s("sniper") - 0.10).abs() < 1e-5);
        assert!((muzzle_flash_life_s("lmg") - 0.092).abs() < 1e-5);
        assert!((muzzle_flash_life_s("shotgun") - 0.088).abs() < 1e-5);
        assert!((muzzle_flash_life_s("smg") - 0.068).abs() < 1e-5);
        assert!((muzzle_flash_life_s("rifle") - MUZZLE_FLASH_LIFE_S).abs() < 1e-6);
    }

    #[test]
    fn muzzle_light_intensity_tracks_per_weapon_window() {
        for id in ["rifle", "smg", "lmg", "shotgun", "sniper", "unknown", ""] {
            let life = muzzle_flash_life_s(id);
            let peak = 4000.0 * muzzle_light_scale(id);
            assert!(peak.is_finite() && peak > 0.0, "{id} peak {peak} invalid");
            let full = muzzle_light_intensity(id, life);
            assert!(
                (full - peak).abs() < 1e-3,
                "{id} full window {full} vs peak {peak}"
            );
            let half = muzzle_light_intensity(id, life * 0.5);
            assert!(
                (half - peak * 0.5).abs() < 1e-3,
                "{id} half window {half} vs {}",
                peak * 0.5
            );
            let quarter = muzzle_light_intensity(id, life * 0.25);
            assert!(
                (quarter - peak * 0.25).abs() < 1e-3,
                "{id} quarter window {quarter} vs {}",
                peak * 0.25
            );
            let past = muzzle_light_intensity(id, life * 1.05);
            assert!(
                (past - peak).abs() < 1e-3,
                "{id} past window {past} should clamp to peak {peak}"
            );
        }
    }

    #[test]
    fn muzzle_light_flicker_bounded_guarded_and_periodic() {
        let min = MUZZLE_LIGHT_FLICKER_MIN;
        let rate = MUZZLE_LIGHT_FLICKER_RAD_PER_S;
        assert!((min - 0.82).abs() < 1e-6, "flicker min {min}");
        assert!((rate - 110.0).abs() < 1e-6, "flicker rate {rate}");
        assert!(min.is_finite() && min > 0.0 && min < 1.0);
        assert!(rate.is_finite() && rate > 0.0);
        // Non-finite elapsed time is guarded to the no-op multiplier.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(muzzle_light_flicker(bad), 1.0, "bad time {bad}");
        }
        // Zero crossing sits halfway between trough and crest.
        let mid = min + (1.0 - min) * 0.5;
        assert!(
            (muzzle_light_flicker(0.0) - mid).abs() < 1e-5,
            "t=0 flicker {} vs {mid}",
            muzzle_light_flicker(0.0)
        );
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        assert!(
            (muzzle_light_flicker(crest_t) - 1.0).abs() < 1e-5,
            "crest flicker {}",
            muzzle_light_flicker(crest_t)
        );
        assert!(
            (muzzle_light_flicker(trough_t) - min).abs() < 1e-5,
            "trough flicker {}",
            muzzle_light_flicker(trough_t)
        );
        // Periodic with TAU / rate.
        let period = std::f32::consts::TAU / rate;
        for t in [0.005f32, 0.02, 0.05] {
            let drift = (muzzle_light_flicker(t + period) - muzzle_light_flicker(t)).abs();
            assert!(drift < 1e-4, "t {t} drift {drift}");
        }
        // Sweep a full cycle: finite, bounded, positive and deterministic.
        for i in 0..100 {
            let t = period * (i as f32 / 99.0);
            let f = muzzle_light_flicker(t);
            assert!(f.is_finite(), "sweep t {t} not finite");
            assert!(
                (min - 1e-5..=1.0 + 1e-5).contains(&f),
                "sweep t {t} flicker {f} out of bounds"
            );
            assert!(f > 0.0, "sweep t {t} flicker {f} not positive");
            assert_eq!(f, muzzle_light_flicker(t), "sweep t {t} nondeterministic");
        }
    }

    #[test]
    fn muzzle_light_flicker_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let min = MUZZLE_LIGHT_FLICKER_MIN;
        let rate = MUZZLE_LIGHT_FLICKER_RAD_PER_S;
        let warm = MUZZLE_LIGHT_FLICKER_WARM_RGB;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let mid = min + (1.0 - min) * 0.5;

        // Eased matches legacy at crest, trough and both crossings.
        for t in [crest_t, trough_t, 0.0, PI / rate] {
            assert!(
                (muzzle_light_flicker_eased(t) - muzzle_light_flicker(t)).abs() <= 1e-6,
                "legacy parity at {t}"
            );
        }
        assert!((muzzle_light_flicker_eased(crest_t) - 1.0).abs() <= 1e-5);
        assert!((muzzle_light_flicker_eased(trough_t) - min).abs() <= 1e-5);
        assert!((muzzle_light_flicker_eased(0.0) - mid).abs() <= 1e-5);

        // The smoothstep shoulders move faster than the raw sine.
        let upper_t = FRAC_PI_4 / rate;
        let upper = muzzle_light_flicker_eased(upper_t);
        let upper_legacy = muzzle_light_flicker(upper_t);
        assert!(upper > upper_legacy, "{upper} <= {upper_legacy}");
        assert!(upper <= 1.0 + 1e-6);
        let lower_t = -FRAC_PI_4 / rate;
        let lower = muzzle_light_flicker_eased(lower_t);
        let lower_legacy = muzzle_light_flicker(lower_t);
        assert!(lower < lower_legacy, "{lower} >= {lower_legacy}");
        assert!(lower >= min - 1e-6);

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(muzzle_light_flicker_eased(bad), 1.0, "{bad}");
        }

        // Sweep 0..=100 seconds stays finite, positive, bounded and
        // deterministic.
        for i in 0..=200 {
            let t = i as f32 * 0.5;
            let f = muzzle_light_flicker_eased(t);
            assert_eq!(
                f,
                muzzle_light_flicker_eased(t),
                "sample {i} nondeterministic"
            );
            assert!(f.is_finite(), "sample {i} non-finite");
            assert!(f > 0.0, "sample {i} non-positive");
            assert!(
                f >= min - 1e-5 && f <= 1.0 + 1e-5,
                "sample {i} out of bounds: {f}"
            );
        }

        for id in ["rifle", "sniper", "shotgun", "smg", "lmg", ""] {
            let base_color = muzzle_light_color(id);
            let base = base_color.to_srgba();
            let base_ch = [base.red, base.green, base.blue];
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    muzzle_light_flicker_warm_color_eased(id, bad),
                    base_color,
                    "{id} bad time {bad}"
                );
            }
            // Peaks and crossings: per-channel legacy parity and opaque.
            for t in [crest_t, trough_t, 0.0, PI / rate] {
                let got = muzzle_light_flicker_warm_color_eased(id, t).to_srgba();
                let legacy = muzzle_light_flicker_warm_color(id, t).to_srgba();
                let got_ch = [got.red, got.green, got.blue];
                let legacy_ch = [legacy.red, legacy.green, legacy.blue];
                assert!((got.alpha - 1.0).abs() <= 1e-6, "{id} @ {t} alpha");
                for ch in 0..3 {
                    assert!(
                        (got_ch[ch] - legacy_ch[ch]).abs() <= 1e-5,
                        "{id} @ {t} ch {ch}: {} vs legacy {}",
                        got_ch[ch],
                        legacy_ch[ch]
                    );
                }
            }
            // Shoulders: eased pulls further toward warm on the positive
            // shoulder and less far on the negative shoulder than legacy, per
            // channel, bounded between base and warm.
            let eased_up = muzzle_light_flicker_warm_color_eased(id, upper_t).to_srgba();
            let legacy_up = muzzle_light_flicker_warm_color(id, upper_t).to_srgba();
            let eased_lo = muzzle_light_flicker_warm_color_eased(id, lower_t).to_srgba();
            let legacy_lo = muzzle_light_flicker_warm_color(id, lower_t).to_srgba();
            let eased_up_ch = [eased_up.red, eased_up.green, eased_up.blue];
            let legacy_up_ch = [legacy_up.red, legacy_up.green, legacy_up.blue];
            let eased_lo_ch = [eased_lo.red, eased_lo.green, eased_lo.blue];
            let legacy_lo_ch = [legacy_lo.red, legacy_lo.green, legacy_lo.blue];
            for ch in 0..3 {
                let b = base_ch[ch];
                let w = warm[ch];
                let lo = b.min(w) - 1e-5;
                let hi = b.max(w) + 1e-5;
                for (label, c) in [("up", eased_up_ch[ch]), ("lo", eased_lo_ch[ch])] {
                    assert!(
                        c >= lo && c <= hi,
                        "{id} {label} ch {ch}: {c} outside [{lo}, {hi}]"
                    );
                }
                if w >= b {
                    assert!(
                        eased_up_ch[ch] >= legacy_up_ch[ch] - 1e-6,
                        "{id} upper ch {ch}: eased {} below legacy {} (warm >= base)",
                        eased_up_ch[ch],
                        legacy_up_ch[ch]
                    );
                    assert!(
                        eased_lo_ch[ch] <= legacy_lo_ch[ch] + 1e-6,
                        "{id} lower ch {ch}: eased {} above legacy {} (warm >= base)",
                        eased_lo_ch[ch],
                        legacy_lo_ch[ch]
                    );
                } else {
                    assert!(
                        eased_up_ch[ch] <= legacy_up_ch[ch] + 1e-6,
                        "{id} upper ch {ch}: eased {} above legacy {} (warm < base)",
                        eased_up_ch[ch],
                        legacy_up_ch[ch]
                    );
                    assert!(
                        eased_lo_ch[ch] >= legacy_lo_ch[ch] - 1e-6,
                        "{id} lower ch {ch}: eased {} below legacy {} (warm < base)",
                        eased_lo_ch[ch],
                        legacy_lo_ch[ch]
                    );
                }
            }
            // Sweep 0..=100 seconds: finite, opaque, bounded between base and
            // warm target per channel and deterministic.
            for i in 0..=100 {
                let t = i as f32;
                let got_color = muzzle_light_flicker_warm_color_eased(id, t);
                let got = got_color.to_srgba();
                let again = muzzle_light_flicker_warm_color_eased(id, t).to_srgba();
                assert!((got.alpha - 1.0).abs() <= 1e-6, "{id} @ {t} alpha");
                let got_ch = [got.red, got.green, got.blue];
                for ch in 0..3 {
                    let lo = base_ch[ch].min(warm[ch]) - 1e-5;
                    let hi = base_ch[ch].max(warm[ch]) + 1e-5;
                    assert!(
                        got_ch[ch].is_finite() && got_ch[ch] >= lo && got_ch[ch] <= hi,
                        "{id} @ {t} ch {ch}: {} outside [{lo}, {hi}]",
                        got_ch[ch]
                    );
                    let again_ch = [again.red, again.green, again.blue];
                    assert_eq!(
                        got_ch[ch].to_bits(),
                        again_ch[ch].to_bits(),
                        "{id} @ {t} ch {ch} nondeterministic"
                    );
                }
            }
        }
    }

    #[test]
    fn muzzle_light_flicker_modulates_intensity_within_peak() {
        let min = MUZZLE_LIGHT_FLICKER_MIN;
        let rate = MUZZLE_LIGHT_FLICKER_RAD_PER_S;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        for id in ["sniper", "rifle", "smg", ""] {
            let life = muzzle_flash_life_s(id);
            let base = muzzle_light_intensity(id, life);
            assert!(base > 0.0, "{id} peak {base} not positive");
            for t in [0.0f32, crest_t, trough_t, f32::NAN, f32::INFINITY] {
                let modulated = base * muzzle_light_flicker(t);
                assert!(modulated.is_finite(), "{id} @ {t} not finite");
                assert!(modulated >= 0.0, "{id} @ {t} negative");
                assert!(
                    modulated <= base + 1e-3,
                    "{id} @ {t} modulated {modulated} above peak {base}"
                );
                assert!(
                    modulated >= base * 0.82 - 1e-2,
                    "{id} @ {t} modulated {modulated} below trough floor"
                );
                if t == trough_t {
                    assert!(
                        (modulated - base * min).abs() <= base * 1e-4 + 1e-3,
                        "{id} trough modulated {modulated} vs {}",
                        base * min
                    );
                }
                if !t.is_finite() {
                    assert!(
                        (modulated - base).abs() <= 1e-3,
                        "{id} non-finite t {t} modulated {modulated} vs peak {base}"
                    );
                }
            }
            // Zero timer produces zero light regardless of flicker.
            assert_eq!(
                muzzle_light_intensity(id, 0.0) * muzzle_light_flicker(crest_t),
                0.0,
                "{id} zero timer not exactly dark"
            );
            // Half-life stays lit and flicker never pushes it past the peak.
            let half = muzzle_light_intensity(id, life * 0.5);
            assert!(half > 0.0, "{id} half-life {half} not positive");
            for t in [0.0f32, crest_t, trough_t, f32::NAN, f32::INFINITY] {
                let modulated = half * muzzle_light_flicker(t);
                assert!(modulated.is_finite(), "{id} half @ {t} not finite");
                assert!(
                    (0.0..=base + 1e-3).contains(&modulated),
                    "{id} half @ {t} modulated {modulated} outside [0, {base}]"
                );
            }
        }
    }

    #[test]
    fn muzzle_light_flicker_warm_color_breathes_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let warm = MUZZLE_LIGHT_FLICKER_WARM_RGB;
        let pull = MUZZLE_LIGHT_FLICKER_WARM_PULL;
        assert!((pull - 0.22).abs() < 1e-6, "warm pull {pull}");
        assert!(pull > 0.0 && pull <= 1.0, "warm pull {pull} out of range");
        for c in warm {
            assert!(c.is_finite(), "warm channel {c} not finite");
            assert!((0.0..=1.5).contains(&c), "warm channel {c} out of range");
        }
        assert!(
            warm[0] >= warm[1] && warm[1] >= warm[2],
            "warm ordering {warm:?}"
        );
        let rate = MUZZLE_LIGHT_FLICKER_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        for id in [
            "rifle",
            "shotgun",
            "sniper",
            "smg",
            "lmg",
            "",
            "plasma-launcher",
        ] {
            let base_color = muzzle_light_color(id);
            let base = base_color.to_srgba();
            let base_ch = [base.red, base.green, base.blue];
            // Non-finite time returns the unchanged base colour exactly.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    muzzle_light_flicker_warm_color(id, bad),
                    base_color,
                    "{id} bad time {bad}"
                );
            }
            // Trough sits on the base weapon hue with alpha 1.0.
            let trough = muzzle_light_flicker_warm_color(id, trough_t).to_srgba();
            let trough_ch = [trough.red, trough.green, trough.blue];
            for (&c, b) in trough_ch.iter().zip(base_ch) {
                assert!((c - b).abs() < 1e-5, "{id} trough {c} vs base {b}");
            }
            assert!(
                (trough.alpha - 1.0).abs() < 1e-6,
                "{id} trough alpha {}",
                trough.alpha
            );
            // Crest reaches the full warm pull from the base colour.
            let crest = muzzle_light_flicker_warm_color(id, crest_t).to_srgba();
            let crest_ch = [crest.red, crest.green, crest.blue];
            for ((&g, b), w) in crest_ch.iter().zip(base_ch).zip(warm) {
                let want = b + (w - b) * pull;
                assert!((g - want).abs() < 1e-5, "{id} crest {g} vs {want}");
            }
            assert!(
                (crest.alpha - 1.0).abs() < 1e-6,
                "{id} crest alpha {}",
                crest.alpha
            );
            // Full-cycle sweep: finite, bounded between base and warm target,
            // alpha 1.0 and bit-deterministic across repeated calls.
            let period = TAU / rate;
            for i in 0..120 {
                let t = period * (i as f32 / 119.0);
                let got = muzzle_light_flicker_warm_color(id, t).to_srgba();
                let got_ch = [got.red, got.green, got.blue];
                for ((&g, b), w) in got_ch.iter().zip(base_ch).zip(warm) {
                    assert!(g.is_finite(), "{id} sweep t {t} not finite");
                    let lo = b.min(w) - 1e-5;
                    let hi = b.max(w) + 1e-5;
                    assert!(
                        (lo..=hi).contains(&g),
                        "{id} sweep t {t}: {g} outside [{lo}, {hi}]"
                    );
                }
                assert!((got.alpha - 1.0).abs() < 1e-6, "{id} sweep alpha");
                let again = muzzle_light_flicker_warm_color(id, t).to_srgba();
                assert_eq!(
                    got.red.to_bits(),
                    again.red.to_bits(),
                    "{id} @ {t} red nondeterministic"
                );
                assert_eq!(
                    got.green.to_bits(),
                    again.green.to_bits(),
                    "{id} @ {t} green nondeterministic"
                );
                assert_eq!(
                    got.blue.to_bits(),
                    again.blue.to_bits(),
                    "{id} @ {t} blue nondeterministic"
                );
                assert_eq!(
                    got.alpha.to_bits(),
                    again.alpha.to_bits(),
                    "{id} @ {t} alpha nondeterministic"
                );
            }
        }
    }

    #[test]
    fn muzzle_light_flicker_warm_color_syncs_with_flicker() {
        use std::f32::consts::FRAC_PI_2;
        let warm = MUZZLE_LIGHT_FLICKER_WARM_RGB;
        let pull = MUZZLE_LIGHT_FLICKER_WARM_PULL;
        let min = MUZZLE_LIGHT_FLICKER_MIN;
        let rate = MUZZLE_LIGHT_FLICKER_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        for id in ["rifle", "sniper", "smg", "unknown"] {
            let base = muzzle_light_color(id).to_srgba();
            let base_ch = [base.red, base.green, base.blue];
            for t in [0.0f32, 0.01, 0.173, 0.5] {
                let f = muzzle_light_flicker(t);
                let s = ((f - min) / (1.0 - min)).clamp(0.0, 1.0);
                let got = muzzle_light_flicker_warm_color(id, t).to_srgba();
                let got_ch = [got.red, got.green, got.blue];
                for ((&g, b), w) in got_ch.iter().zip(base_ch).zip(warm) {
                    let want = b + (w - b) * (pull * s);
                    assert!((g - want).abs() < 1e-5, "{id} @ {t}: {g} vs {want}");
                }
                assert!((got.alpha - 1.0).abs() < 1e-6, "{id} @ {t} alpha");
            }
            // t = 0 sits mid-flicker, so the warm pull is half strength.
            let f0 = muzzle_light_flicker(0.0);
            let s0 = ((f0 - min) / (1.0 - min)).clamp(0.0, 1.0);
            assert!((s0 - 0.5).abs() < 1e-5, "{id} t=0 pull fraction {s0}");
            let mid = muzzle_light_flicker_warm_color(id, 0.0).to_srgba();
            let mid_ch = [mid.red, mid.green, mid.blue];
            for ((&g, b), w) in mid_ch.iter().zip(base_ch).zip(warm) {
                let want = b + (w - b) * (pull * 0.5);
                assert!((g - want).abs() < 1e-5, "{id} t=0: {g} vs half-pull {want}");
                assert!((mid.alpha - 1.0).abs() < 1e-6, "{id} t=0 alpha");
            }
            // Ascending toward the crest: the pull fraction and the per-channel
            // warm shift grow monotonically up to the full-pull crest value.
            let mut prev_s = 0.0f32;
            let mut prev_shift = [0.0f32; 3];
            let mut last_shift = [0.0f32; 3];
            for i in 0..60 {
                let t = crest_t * (i as f32 / 59.0);
                let f = muzzle_light_flicker(t);
                let s = ((f - min) / (1.0 - min)).clamp(0.0, 1.0);
                assert!(
                    s + 1e-6 >= prev_s,
                    "{id} sample {i}: pull fraction dropped {s} below {prev_s}"
                );
                prev_s = s;
                let got = muzzle_light_flicker_warm_color(id, t).to_srgba();
                let got_ch = [got.red, got.green, got.blue];
                for ((prev, last), (&g, b)) in prev_shift
                    .iter_mut()
                    .zip(last_shift.iter_mut())
                    .zip(got_ch.iter().zip(base_ch))
                {
                    let shift = (g - b).abs();
                    assert!(
                        shift + 1e-6 >= *prev,
                        "{id} sample {i}: warm shift dropped {shift} below {prev}"
                    );
                    *prev = shift;
                    *last = shift;
                }
                let again = muzzle_light_flicker_warm_color(id, t).to_srgba();
                assert_eq!(
                    got.red.to_bits(),
                    again.red.to_bits(),
                    "{id} @ {t} red nondeterministic"
                );
                assert_eq!(
                    got.green.to_bits(),
                    again.green.to_bits(),
                    "{id} @ {t} green nondeterministic"
                );
                assert_eq!(
                    got.blue.to_bits(),
                    again.blue.to_bits(),
                    "{id} @ {t} blue nondeterministic"
                );
            }
            let mut max_full = 0.0f32;
            for (&last, (&b, w)) in last_shift.iter().zip(base_ch.iter().zip(warm)) {
                let full = (w - b).abs() * pull;
                max_full = max_full.max(full);
                assert!(
                    (last - full).abs() < 1e-5,
                    "{id}: crest shift {last} vs full-pull {full}"
                );
            }
            assert!(max_full > 0.0, "{id}: no warm shift at crest");
            // Trough endpoint: zero warm shift on every channel.
            let trough = muzzle_light_flicker_warm_color(id, 3.0 * FRAC_PI_2 / rate).to_srgba();
            let trough_ch = [trough.red, trough.green, trough.blue];
            for ((&g, b), w) in trough_ch.iter().zip(base_ch).zip(warm) {
                let shift = (g - b).abs();
                let full = (w - b).abs() * pull;
                assert!(
                    shift <= 1e-5 && shift <= full + 1e-5,
                    "{id}: trough shift {shift} (full {full})"
                );
            }
        }
    }

    #[test]
    fn muzzle_light_flicker_rate_scale_per_weapon_and_bounds() {
        let rifle = muzzle_light_flicker_rate_scale("rifle");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle scale {rifle}");
        for id in ["", "plasma-launcher"] {
            let s = muzzle_light_flicker_rate_scale(id);
            assert!((s - 1.0).abs() < 1e-6, "{id} scale {s}");
        }
        let sniper = muzzle_light_flicker_rate_scale("sniper");
        let shotgun = muzzle_light_flicker_rate_scale("shotgun");
        let lmg = muzzle_light_flicker_rate_scale("lmg");
        let smg = muzzle_light_flicker_rate_scale("smg");
        assert!((sniper - 0.8).abs() < 1e-6, "sniper scale {sniper}");
        assert!((shotgun - 0.85).abs() < 1e-6, "shotgun scale {shotgun}");
        assert!((lmg - 0.9).abs() < 1e-6, "lmg scale {lmg}");
        assert!((smg - 1.3).abs() < 1e-6, "smg scale {smg}");
        assert!(
            sniper < shotgun && shotgun < lmg && lmg < rifle && rifle < smg,
            "tempo ordering sniper {sniper} shotgun {shotgun} lmg {lmg} rifle {rifle} smg {smg}"
        );
        for w in crate::game::weapon_catalog() {
            let s = muzzle_light_flicker_rate_scale(&w.id);
            assert!(
                s.is_finite() && (0.75..=1.35).contains(&s),
                "{} scale {s} out of bounds",
                w.id
            );
            let again = muzzle_light_flicker_rate_scale(&w.id);
            assert_eq!(
                s.to_bits(),
                again.to_bits(),
                "{} scale nondeterministic",
                w.id
            );
        }
    }

    #[test]
    fn muzzle_light_flicker_for_scales_tempo_and_warm_color_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let min = MUZZLE_LIGHT_FLICKER_MIN;
        let base_rate = MUZZLE_LIGHT_FLICKER_RAD_PER_S;
        let warm = MUZZLE_LIGHT_FLICKER_WARM_RGB;
        let pull = MUZZLE_LIGHT_FLICKER_WARM_PULL;
        assert!((min - 0.82).abs() < 1e-6, "flicker min {min}");
        assert!((base_rate - 110.0).abs() < 1e-6, "flicker rate {base_rate}");
        assert!((pull - 0.22).abs() < 1e-6, "warm pull {pull}");
        for id in [
            "rifle",
            "shotgun",
            "sniper",
            "smg",
            "lmg",
            "",
            "plasma-launcher",
        ] {
            let scale = muzzle_light_flicker_rate_scale(id);
            let rate = base_rate * scale;
            assert!(rate.is_finite() && rate > 0.0, "{id} rate {rate}");
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    muzzle_light_flicker_for(id, bad),
                    1.0,
                    "{id} bad time {bad}"
                );
                assert_eq!(
                    muzzle_light_flicker_warm_color_for(id, bad),
                    muzzle_light_color(id),
                    "{id} bad warm time {bad}"
                );
            }
            let base = muzzle_light_color(id).to_srgba();
            let base_ch = [base.red, base.green, base.blue];
            let expected_warm_ch = |f: f32| -> [f32; 3] {
                let s = ((f - min) / (1.0 - min)).clamp(0.0, 1.0);
                let k = pull * s;
                [
                    base_ch[0] + (warm[0] - base_ch[0]) * k,
                    base_ch[1] + (warm[1] - base_ch[1]) * k,
                    base_ch[2] + (warm[2] - base_ch[2]) * k,
                ]
            };
            for t in [0.0f32, 0.007, 0.013, 0.021, 0.5] {
                let f = muzzle_light_flicker_for(id, t);
                assert!(f.is_finite() && f > 0.0, "{id} @ {t} flicker {f}");
                assert!(
                    f >= min - 1e-5 && f <= 1.0 + 1e-5,
                    "{id} @ {t} flicker {f} out of bounds"
                );
                let expect_f = min + (1.0 - min) * (0.5 + 0.5 * (t * rate).sin());
                assert!(
                    (f - expect_f).abs() < 1e-5,
                    "{id} @ {t} flicker {f} vs {expect_f}"
                );
                let got = muzzle_light_flicker_warm_color_for(id, t).to_srgba();
                assert!(
                    (got.alpha - 1.0).abs() < 1e-6,
                    "{id} @ {t} alpha {}",
                    got.alpha
                );
                let got_ch = [got.red, got.green, got.blue];
                let exp = expected_warm_ch(f);
                for (ci, (&g, &e)) in got_ch.iter().zip(exp.iter()).enumerate() {
                    assert!((g - e).abs() < 1e-5, "{id} @ {t} warm ch {ci}: {g} vs {e}");
                }
                assert_eq!(
                    f.to_bits(),
                    muzzle_light_flicker_for(id, t).to_bits(),
                    "{id} @ {t} flicker nondeterministic"
                );
                let again = muzzle_light_flicker_warm_color_for(id, t).to_srgba();
                assert_eq!(
                    got.red.to_bits(),
                    again.red.to_bits(),
                    "{id} @ {t} red nondeterministic"
                );
                assert_eq!(
                    got.green.to_bits(),
                    again.green.to_bits(),
                    "{id} @ {t} green nondeterministic"
                );
                assert_eq!(
                    got.blue.to_bits(),
                    again.blue.to_bits(),
                    "{id} @ {t} blue nondeterministic"
                );
            }
            // Periodicity at the per-weapon period.
            let period = TAU / rate;
            let a = muzzle_light_flicker_for(id, 0.031);
            let b = muzzle_light_flicker_for(id, 0.031 + period);
            assert!((a - b).abs() < 1e-3, "{id} periodic {a} vs {b}");
            // Per-weapon crest: full flicker and full warm pull.
            let crest_t = FRAC_PI_2 / rate;
            let crest_f = muzzle_light_flicker_for(id, crest_t);
            assert!((crest_f - 1.0).abs() < 1e-4, "{id} crest flicker {crest_f}");
            let crest_c = muzzle_light_flicker_warm_color_for(id, crest_t).to_srgba();
            let crest_ch = [crest_c.red, crest_c.green, crest_c.blue];
            for (ci, (&g, (&b, &w))) in crest_ch
                .iter()
                .zip(base_ch.iter().zip(warm.iter()))
                .enumerate()
            {
                let e = b + (w - b) * pull;
                assert!((g - e).abs() < 1e-4, "{id} crest warm ch {ci}: {g} vs {e}");
            }
            // Per-weapon trough: floor flicker and base colour.
            let trough_t = 3.0 * FRAC_PI_2 / rate;
            let trough_f = muzzle_light_flicker_for(id, trough_t);
            assert!(
                (trough_f - min).abs() < 1e-4,
                "{id} trough flicker {trough_f}"
            );
            let trough_c = muzzle_light_flicker_warm_color_for(id, trough_t).to_srgba();
            let trough_ch = [trough_c.red, trough_c.green, trough_c.blue];
            for (ci, (&g, &b)) in trough_ch.iter().zip(base_ch.iter()).enumerate() {
                assert!((g - b).abs() < 1e-4, "{id} trough warm ch {ci}: {g} vs {b}");
            }
            // 100-sample sweep across one per-weapon period.
            for i in 0..100 {
                let t = (TAU / rate) * (i as f32) / 99.0;
                let f = muzzle_light_flicker_for(id, t);
                assert!(
                    f.is_finite() && f >= min - 1e-5 && f <= 1.0 + 1e-5,
                    "{id} sweep {i} flicker {f}"
                );
                let got = muzzle_light_flicker_warm_color_for(id, t).to_srgba();
                assert!(
                    (got.alpha - 1.0).abs() < 1e-6,
                    "{id} sweep {i} alpha {}",
                    got.alpha
                );
                let got_ch = [got.red, got.green, got.blue];
                for (ci, (&g, (&b, &w))) in got_ch
                    .iter()
                    .zip(base_ch.iter().zip(warm.iter()))
                    .enumerate()
                {
                    let lo = b.min(w) - 1e-5;
                    let hi = b.max(w) + 1e-5;
                    assert!(
                        g >= lo && g <= hi,
                        "{id} sweep {i} ch {ci}: {g} out of [{lo}, {hi}]"
                    );
                }
                assert_eq!(
                    f.to_bits(),
                    muzzle_light_flicker_for(id, t).to_bits(),
                    "{id} sweep {i} flicker nondeterministic"
                );
                let again = muzzle_light_flicker_warm_color_for(id, t).to_srgba();
                assert_eq!(
                    got.red.to_bits(),
                    again.red.to_bits(),
                    "{id} sweep {i} red nondeterministic"
                );
                assert_eq!(
                    got.green.to_bits(),
                    again.green.to_bits(),
                    "{id} sweep {i} green nondeterministic"
                );
                assert_eq!(
                    got.blue.to_bits(),
                    again.blue.to_bits(),
                    "{id} sweep {i} blue nondeterministic"
                );
            }
            // Rifle/empty/unknown ids reproduce the static helpers exactly.
            if matches!(id, "rifle" | "" | "plasma-launcher") {
                for t in [0.0f32, 0.007, 0.013, 0.021, 0.031, 0.5] {
                    let f = muzzle_light_flicker_for(id, t);
                    let static_f = muzzle_light_flicker(t);
                    assert!(
                        (f - static_f).abs() < 1e-6,
                        "{id} @ {t} {f} vs static {static_f}"
                    );
                    assert_eq!(
                        f.to_bits(),
                        static_f.to_bits(),
                        "{id} @ {t} should match static bits"
                    );
                    let got = muzzle_light_flicker_warm_color_for(id, t).to_srgba();
                    let stat = muzzle_light_flicker_warm_color(id, t).to_srgba();
                    for (ci, (&g, &s)) in [got.red, got.green, got.blue]
                        .iter()
                        .zip([stat.red, stat.green, stat.blue].iter())
                        .enumerate()
                    {
                        assert!(
                            (g - s).abs() < 1e-6,
                            "{id} @ {t} static warm ch {ci}: {g} vs {s}"
                        );
                    }
                }
            }
        }
        // Different weapons actually run at different flicker tempos: at the
        // SMG crest the SMG is at its peak while the sniper is already off it.
        let smg_crest = FRAC_PI_2 / (base_rate * 1.3);
        let smg_f = muzzle_light_flicker_for("smg", smg_crest);
        assert!((smg_f - 1.0).abs() < 1e-4, "smg crest flicker {smg_f}");
        let sniper_f = muzzle_light_flicker_for("sniper", smg_crest);
        assert!(
            (sniper_f - 1.0).abs() > 1e-2,
            "sniper at smg crest {sniper_f} should differ from 1.0"
        );
    }

    #[test]
    fn muzzle_light_flicker_for_eased_scales_per_weapon_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
        let min = MUZZLE_LIGHT_FLICKER_MIN;
        let base_rate = MUZZLE_LIGHT_FLICKER_RAD_PER_S;
        let warm = MUZZLE_LIGHT_FLICKER_WARM_RGB;
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", ""] {
            let scale = muzzle_light_flicker_rate_scale(id);
            let rate = base_rate * scale;
            let crest_t = FRAC_PI_2 / rate;
            let trough_t = 3.0 * FRAC_PI_2 / rate;
            let base = muzzle_light_color(id).to_srgba();
            let base_ch = [base.red, base.green, base.blue];

            // Per-weapon peaks and crossings: eased matches legacy flicker
            // and legacy warm colour.
            for t in [crest_t, trough_t, 0.0, PI / rate] {
                let f = muzzle_light_flicker_for_eased(id, t);
                let legacy_f = muzzle_light_flicker_for(id, t);
                assert!(
                    (f - legacy_f).abs() <= 1e-6,
                    "{id} @ {t} flicker {f} vs legacy {legacy_f}"
                );
                let got = muzzle_light_flicker_warm_color_for_eased(id, t).to_srgba();
                let legacy = muzzle_light_flicker_warm_color_for(id, t).to_srgba();
                let got_ch = [got.red, got.green, got.blue];
                let legacy_ch = [legacy.red, legacy.green, legacy.blue];
                assert!((got.alpha - 1.0).abs() <= 1e-6, "{id} @ {t} alpha");
                for ch in 0..3 {
                    assert!(
                        (got_ch[ch] - legacy_ch[ch]).abs() <= 1e-5,
                        "{id} @ {t} warm ch {ch}: {} vs legacy {}",
                        got_ch[ch],
                        legacy_ch[ch]
                    );
                }
            }
            assert!(
                (muzzle_light_flicker_for_eased(id, crest_t) - 1.0).abs() <= 1e-4,
                "{id} crest {}",
                muzzle_light_flicker_for_eased(id, crest_t)
            );
            assert!(
                (muzzle_light_flicker_for_eased(id, trough_t) - min).abs() <= 1e-4,
                "{id} trough {}",
                muzzle_light_flicker_for_eased(id, trough_t)
            );

            // Non-finite time guards.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    muzzle_light_flicker_for_eased(id, bad),
                    1.0,
                    "{id} bad time {bad}"
                );
                assert_eq!(
                    muzzle_light_flicker_warm_color_for_eased(id, bad),
                    muzzle_light_color(id),
                    "{id} bad warm time {bad}"
                );
            }

            // Shoulders: smoothstep flicker moves faster than raw sine, and
            // the warm tint follows it directionally per channel.
            let upper_t = FRAC_PI_4 / rate;
            let lower_t = -FRAC_PI_4 / rate;
            let up_f = muzzle_light_flicker_for_eased(id, upper_t);
            let up_legacy_f = muzzle_light_flicker_for(id, upper_t);
            assert!(up_f > up_legacy_f, "{id} upper {up_f} <= {up_legacy_f}");
            assert!(up_f <= 1.0 + 1e-6);
            let lo_f = muzzle_light_flicker_for_eased(id, lower_t);
            let lo_legacy_f = muzzle_light_flicker_for(id, lower_t);
            assert!(lo_f < lo_legacy_f, "{id} lower {lo_f} >= {lo_legacy_f}");
            assert!(lo_f >= min - 1e-6);
            let up_c = muzzle_light_flicker_warm_color_for_eased(id, upper_t).to_srgba();
            let up_legacy_c = muzzle_light_flicker_warm_color_for(id, upper_t).to_srgba();
            let lo_c = muzzle_light_flicker_warm_color_for_eased(id, lower_t).to_srgba();
            let lo_legacy_c = muzzle_light_flicker_warm_color_for(id, lower_t).to_srgba();
            let up_ch = [up_c.red, up_c.green, up_c.blue];
            let up_legacy_ch = [up_legacy_c.red, up_legacy_c.green, up_legacy_c.blue];
            let lo_ch = [lo_c.red, lo_c.green, lo_c.blue];
            let lo_legacy_ch = [lo_legacy_c.red, lo_legacy_c.green, lo_legacy_c.blue];
            for ch in 0..3 {
                let b = base_ch[ch];
                let w = warm[ch];
                if w >= b {
                    assert!(
                        up_ch[ch] >= up_legacy_ch[ch] - 1e-6,
                        "{id} upper ch {ch}: {} below legacy {}",
                        up_ch[ch],
                        up_legacy_ch[ch]
                    );
                    assert!(
                        lo_ch[ch] <= lo_legacy_ch[ch] + 1e-6,
                        "{id} lower ch {ch}: {} above legacy {}",
                        lo_ch[ch],
                        lo_legacy_ch[ch]
                    );
                } else {
                    assert!(
                        up_ch[ch] <= up_legacy_ch[ch] + 1e-6,
                        "{id} upper ch {ch}: {} above legacy {}",
                        up_ch[ch],
                        up_legacy_ch[ch]
                    );
                    assert!(
                        lo_ch[ch] >= lo_legacy_ch[ch] - 1e-6,
                        "{id} lower ch {ch}: {} below legacy {}",
                        lo_ch[ch],
                        lo_legacy_ch[ch]
                    );
                }
            }

            // Rifle and unknown/empty ids reproduce the static eased helpers
            // exactly.
            if matches!(id, "rifle" | "") {
                for t in [0.0f32, 0.007, 0.013, 0.021, 0.031, 0.5, crest_t, trough_t] {
                    let f = muzzle_light_flicker_for_eased(id, t);
                    let stat = muzzle_light_flicker_eased(t);
                    assert_eq!(
                        f.to_bits(),
                        stat.to_bits(),
                        "{id} @ {t} should match static eased bits"
                    );
                    let got = muzzle_light_flicker_warm_color_for_eased(id, t).to_srgba();
                    let stat_c = muzzle_light_flicker_warm_color_eased(id, t).to_srgba();
                    assert_eq!(
                        got.red.to_bits(),
                        stat_c.red.to_bits(),
                        "{id} @ {t} red should match static eased bits"
                    );
                    assert_eq!(
                        got.green.to_bits(),
                        stat_c.green.to_bits(),
                        "{id} @ {t} green should match static eased bits"
                    );
                    assert_eq!(
                        got.blue.to_bits(),
                        stat_c.blue.to_bits(),
                        "{id} @ {t} blue should match static eased bits"
                    );
                }
            }

            // Per-weapon period.
            let period = TAU / rate;
            let a = muzzle_light_flicker_for_eased(id, 0.031);
            let b = muzzle_light_flicker_for_eased(id, 0.031 + period);
            assert!((a - b).abs() < 1e-3, "{id} periodic {a} vs {b}");

            // Sweep 0..=100 seconds: bounded, opaque and deterministic.
            for i in 0..=100 {
                let t = i as f32;
                let f = muzzle_light_flicker_for_eased(id, t);
                assert!(
                    f.is_finite() && f >= min - 1e-5 && f <= 1.0 + 1e-5,
                    "{id} sweep {i} flicker {f} out of bounds"
                );
                assert_eq!(
                    f.to_bits(),
                    muzzle_light_flicker_for_eased(id, t).to_bits(),
                    "{id} sweep {i} flicker nondeterministic"
                );
                let got = muzzle_light_flicker_warm_color_for_eased(id, t).to_srgba();
                let again = muzzle_light_flicker_warm_color_for_eased(id, t).to_srgba();
                assert!((got.alpha - 1.0).abs() <= 1e-6, "{id} sweep {i} alpha");
                let got_ch = [got.red, got.green, got.blue];
                let again_ch = [again.red, again.green, again.blue];
                for ch in 0..3 {
                    let lo = base_ch[ch].min(warm[ch]) - 1e-5;
                    let hi = base_ch[ch].max(warm[ch]) + 1e-5;
                    assert!(
                        got_ch[ch].is_finite() && got_ch[ch] >= lo && got_ch[ch] <= hi,
                        "{id} sweep {i} ch {ch}: {} outside [{lo}, {hi}]",
                        got_ch[ch]
                    );
                    assert_eq!(
                        got_ch[ch].to_bits(),
                        again_ch[ch].to_bits(),
                        "{id} sweep {i} ch {ch} nondeterministic"
                    );
                }
            }
        }
    }

    #[test]
    fn muzzle_light_range_per_weapon_and_catalog() {
        assert_eq!(MUZZLE_LIGHT_BASE_RANGE_M, 8.0);
        let base = std::hint::black_box(MUZZLE_LIGHT_BASE_RANGE_M);
        assert!(base.is_finite());
        assert!(base > 0.0);
        assert_eq!(muzzle_light_range("rifle"), 8.0);
        assert_eq!(muzzle_light_range("plasma-launcher"), 8.0);
        assert_eq!(muzzle_light_range(""), 8.0);
        assert!((muzzle_light_range("sniper") - 10.0).abs() < 1e-6);
        assert!((muzzle_light_range("shotgun") - 9.0).abs() < 1e-6);
        assert!((muzzle_light_range("lmg") - 8.8).abs() < 1e-6);
        assert!((muzzle_light_range("smg") - 6.5).abs() < 1e-6);
        // Heavier guns reach wider; the smg is the tightest.
        let smg = muzzle_light_range("smg");
        let rifle = muzzle_light_range("rifle");
        let lmg = muzzle_light_range("lmg");
        let shotgun = muzzle_light_range("shotgun");
        let sniper = muzzle_light_range("sniper");
        assert!(smg < rifle && rifle < lmg && lmg < shotgun && shotgun < sniper);
        for w in weapon_catalog() {
            let r = muzzle_light_range(&w.id);
            assert!(r.is_finite(), "{} range not finite", w.id);
            assert!((5.0..=12.0).contains(&r), "{} range {r} out of range", w.id);
            assert!(r > 0.0, "{} range not positive", w.id);
        }
        // Deterministic across repeated calls.
        for id in ["rifle", "smg", "lmg", "shotgun", "sniper", "unknown"] {
            assert_eq!(muzzle_light_range(id), muzzle_light_range(id));
        }
    }

    #[test]
    fn muzzle_light_range_aligns_with_intensity_weights() {
        for id in ["smg", "rifle", "lmg", "shotgun", "sniper"] {
            let r = muzzle_light_range(id);
            assert!(r.is_finite(), "{id} range not finite");
            assert!(r > 0.0, "{id} range not positive");
        }
        let order = ["smg", "rifle", "lmg", "shotgun", "sniper"];
        for pair in order.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let ra = muzzle_light_range(a);
            let rb = muzzle_light_range(b);
            let sa = muzzle_light_scale(a);
            let sb = muzzle_light_scale(b);
            let ia = muzzle_light_intensity(a, muzzle_flash_life_s(a));
            let ib = muzzle_light_intensity(b, muzzle_flash_life_s(b));
            assert!(ra < rb, "range order {a} < {b}");
            assert!(sa < sb, "scale order {a} < {b}");
            assert!(ia < ib, "intensity order {a} < {b}");
        }
        let lo = 0.75 * MUZZLE_LIGHT_BASE_RANGE_M;
        let hi = 1.25 * MUZZLE_LIGHT_BASE_RANGE_M;
        for w in weapon_catalog() {
            let r = muzzle_light_range(&w.id);
            assert!(r.is_finite(), "{} range not finite", w.id);
            assert!(r > 0.0, "{} range not positive", w.id);
            assert!(
                (lo..=hi).contains(&r),
                "{} range {r} outside [{lo}, {hi}]",
                w.id
            );
        }
    }

    #[test]
    fn tint_material_reports_missing_asset() {
        let mut materials = Assets::<StandardMaterial>::default();
        let h = materials.add(StandardMaterial::default());
        assert!(tint_material(&mut materials, &h, [0.5, 0.25, 0.75]));
        let got = materials.get(&h).unwrap().base_color.to_srgba();
        assert!((got.red - 0.5).abs() < 1e-3);
        assert!((got.green - 0.25).abs() < 1e-3);
        assert!((got.blue - 0.75).abs() < 1e-3);
        materials.remove(&h);
        assert!(!tint_material(&mut materials, &h, [0.1, 0.2, 0.3]));
        // tint_tracer mirrors the same missing-asset contract.
        let th = materials.add(StandardMaterial::default());
        assert!(tint_tracer(&mut materials, &th, &tracer_tint("sniper")));
        let got = materials.get(&th).unwrap().base_color.to_srgba();
        assert!((got.blue - tracer_tint("sniper").base[2]).abs() < 1e-3);
        materials.remove(&th);
        assert!(!tint_tracer(&mut materials, &th, &tracer_tint("sniper")));
    }

    #[test]
    fn median_of_five() {
        assert_eq!(median(&[10.0, 30.0, 20.0, 40.0, 50.0]), Some(30.0));
        assert_eq!(median(&[]), None);
    }

    /// Default-rifle reload duration, the value the live client uses.
    const RELOAD_S: f32 = 1.6;

    #[test]
    fn reload_dip_idle_zero_duration_and_invalid_inputs_are_zero() {
        // Idle sentinel: 0 = not reloading, and negative remaining time
        // (already finished) is equally idle.
        assert_eq!(reload_dip(0.0, RELOAD_S), 0.0);
        assert_eq!(reload_dip(-0.5, RELOAD_S), 0.0);
        // First frame of the reload: no dip yet.
        assert_eq!(reload_dip(RELOAD_S, RELOAD_S), 0.0);
        // A zero/negative/NaN duration cannot be normalised: no dip.
        assert_eq!(reload_dip(0.8, 0.0), 0.0);
        assert_eq!(reload_dip(0.8, -1.0), 0.0);
        assert_eq!(reload_dip(0.8, f32::NAN), 0.0);
        // Non-finite timers are rejected before any comparison (NaN
        // fails `<= 0.0`, so finiteness must be checked first).
        assert_eq!(reload_dip(f32::NAN, RELOAD_S), 0.0);
        assert_eq!(reload_dip(f32::INFINITY, RELOAD_S), 0.0);
        assert_eq!(reload_dip(f32::NEG_INFINITY, RELOAD_S), 0.0);
        assert_eq!(reload_dip(0.8, f32::INFINITY), 0.0);
        // Remaining time longer than the duration (stale/out-of-range
        // timer) clamps to the start of the curve instead of wrapping.
        assert_eq!(reload_dip(RELOAD_S * 2.0, RELOAD_S), 0.0);
    }

    #[test]
    fn reload_dip_peaks_at_midpoint_and_is_symmetric() {
        // Peak: sin(pi * 0.5) == 1.0 at half the reload window.
        let mid = reload_dip(RELOAD_S * 0.5, RELOAD_S);
        assert!((mid - 1.0).abs() < 1e-5, "midpoint dip {mid} != 1.0");
        // Symmetric around the midpoint: progress `r` and its mirror
        // `reload_s - r` produce the same dip.
        for i in 1..20 {
            let remaining = RELOAD_S * (i as f32) / 20.0;
            let mirrored = RELOAD_S - remaining;
            let (a, b) = (
                reload_dip(remaining, RELOAD_S),
                reload_dip(mirrored, RELOAD_S),
            );
            assert!(
                (a - b).abs() < 1e-6,
                "asymmetric at remaining {remaining}: {a} vs {b}"
            );
        }
        // Rises to the midpoint then falls: strictly monotone on each
        // half, no double hump.
        let mut prev = 0.0;
        for i in 0..=10 {
            let remaining = RELOAD_S * (1.0 - i as f32 / 20.0);
            let d = reload_dip(remaining, RELOAD_S);
            assert!(d >= prev - 1e-6, "not rising at step {i}: {d} < {prev}");
            assert!(d <= 1.0 + 1e-6);
            prev = d;
        }
        for i in 0..=10 {
            let remaining = RELOAD_S * (0.5 - i as f32 / 20.0);
            let d = reload_dip(remaining.max(1e-4), RELOAD_S);
            assert!(d <= prev + 1e-6, "not falling at step {i}: {d} > {prev}");
            assert!(d >= -1e-6);
            prev = d;
        }
    }

    #[test]
    fn reload_dip_is_finite_and_bounded_across_out_of_range_inputs() {
        let durations = [RELOAD_S, 0.0, -1.0, 1e-6, 100.0, f32::NAN, f32::INFINITY];
        let timers = [
            0.0,
            -0.0,
            1e-6,
            RELOAD_S * 0.25,
            RELOAD_S * 0.5,
            RELOAD_S,
            RELOAD_S * 3.0,
            -RELOAD_S,
            1e30,
            f32::NAN,
            f32::INFINITY,
        ];
        for &s in &durations {
            for &r in &timers {
                let d = reload_dip(r, s);
                assert!(d.is_finite(), "reload_dip({r}, {s}) = {d} not finite");
                assert!((0.0..=1.0).contains(&d), "reload_dip({r}, {s}) = {d}");
            }
        }
    }

    #[test]
    fn reload_roll_zero_idle_peaks_mid_and_bounded() {
        assert_eq!(reload_roll(0.0, RELOAD_S), 0.0);
        assert_eq!(reload_roll(-1.0, RELOAD_S), 0.0);
        assert_eq!(reload_roll(RELOAD_S, RELOAD_S), 0.0);
        assert_eq!(reload_roll(RELOAD_S * 0.5, 0.0), 0.0);
        assert_eq!(reload_roll(f32::NAN, RELOAD_S), 0.0);
        let mid = reload_roll(RELOAD_S * 0.5, RELOAD_S);
        assert!(
            (mid - RELOAD_ROLL_RAD).abs() < 1e-5,
            "midpoint roll {mid} != {RELOAD_ROLL_RAD}"
        );
        for i in 0..=50 {
            let r = reload_dip(RELOAD_S * (i as f32) / 50.0, RELOAD_S) * RELOAD_ROLL_RAD;
            let roll = reload_roll(RELOAD_S * (i as f32) / 50.0, RELOAD_S);
            assert!(roll.is_finite());
            assert!(
                (0.0..=RELOAD_ROLL_RAD).contains(&roll),
                "roll {roll} out of range"
            );
            assert!((roll - r).abs() < 1e-6);
        }
    }

    #[test]
    fn reload_pose_is_exactly_the_rest_pose_when_idle() {
        // The animation must be a no-op outside a reload: zero offsets
        // and an untouched camera rotation. Reconstructs the base
        // translation the system computes and checks every dip term is
        // exactly 0.0 (bit-exact, not merely small).
        let (fwd, up) = (Vec3::NEG_Z, Vec3::Y);
        let rest = fwd * 0.55 + up * 0.24;
        for reloading in [0.0, -1.0, f32::NAN] {
            let dip = reload_dip(reloading, RELOAD_S);
            assert_eq!(dip, 0.0);
            assert_eq!(reload_roll(reloading, RELOAD_S), 0.0);
            let animated = rest - up * (dip * RELOAD_DIP_DOWN_M) - fwd * (dip * RELOAD_DIP_BACK_M);
            assert_eq!(animated, rest);
            assert_eq!(
                Quat::from_axis_angle(Vec3::NEG_Z, dip * RELOAD_ROLL_RAD),
                Quat::IDENTITY
            );
        }
    }

    #[test]
    fn viewmodel_reload_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_reload_scale("rifle"), 1.0);
        assert_eq!(viewmodel_reload_scale(""), 1.0);
        assert_eq!(viewmodel_reload_scale("plasma-launcher"), 1.0);
        // Exact per-weapon amplitude multipliers.
        let sniper = viewmodel_reload_scale("sniper");
        let lmg = viewmodel_reload_scale("lmg");
        let shotgun = viewmodel_reload_scale("shotgun");
        let smg = viewmodel_reload_scale("smg");
        let rifle = viewmodel_reload_scale("rifle");
        assert!((sniper - 1.25).abs() < 1e-6, "sniper {sniper}");
        assert!((lmg - 1.15).abs() < 1e-6, "lmg {lmg}");
        assert!((shotgun - 1.1).abs() < 1e-6, "shotgun {shotgun}");
        assert!((smg - 0.85).abs() < 1e-6, "smg {smg}");
        // Ordering: heavier guns dip/cant deeper, the SMG stays shallower.
        assert!(smg < rifle, "smg {smg} rifle {rifle}");
        assert!(rifle < shotgun, "rifle {rifle} shotgun {shotgun}");
        assert!(shotgun < lmg, "shotgun {shotgun} lmg {lmg}");
        assert!(lmg < sniper, "lmg {lmg} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded weight.
        for w in weapon_catalog() {
            let s = viewmodel_reload_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.5..=1.5).contains(&s), "{} scale {s}", w.id);
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(viewmodel_reload_scale(id), viewmodel_reload_scale(id));
        }
    }

    #[test]
    fn viewmodel_reload_pose_scales_dip_and_roll_per_weapon() {
        let reload_s = 2.0;
        let mid = 1.0; // half the window: reload_dip peaks at 1.0
        let invalid_timers = [0.0, -0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        let invalid_durations = [0.0, -1.0, f32::NAN, f32::INFINITY];
        // Rest pose is bit-exact zero for every catalog weapon and every
        // invalid timer/duration pair.
        for w in weapon_catalog() {
            assert_eq!(viewmodel_reload_pose(0.0, reload_s, &w.id), (0.0, 0.0));
            for &r in &invalid_timers {
                for s in [reload_s, 0.0, -1.0, f32::NAN] {
                    assert_eq!(
                        viewmodel_reload_pose(r, s, &w.id),
                        (0.0, 0.0),
                        "{} r={r} s={s}",
                        w.id
                    );
                }
            }
            for &s in &invalid_durations {
                assert_eq!(
                    viewmodel_reload_pose(mid, s, &w.id),
                    (0.0, 0.0),
                    "{} s={s}",
                    w.id
                );
            }
        }
        // Mid reload: dip peaks at the per-weapon scale, roll at scale *
        // RELOAD_ROLL_RAD.
        for w in weapon_catalog() {
            let scale = viewmodel_reload_scale(&w.id);
            let (dip, roll) = viewmodel_reload_pose(mid, reload_s, &w.id);
            assert!(
                (dip - scale).abs() < 1e-5,
                "{} mid dip {dip} != {scale}",
                w.id
            );
            assert!(
                (roll - scale * RELOAD_ROLL_RAD).abs() < 1e-5,
                "{} mid roll {roll} != {}",
                w.id,
                scale * RELOAD_ROLL_RAD
            );
        }
        // Heavy guns dip/cant deeper than the rifle, which beats the SMG.
        let (sniper_dip, sniper_roll) = viewmodel_reload_pose(mid, reload_s, "sniper");
        let (rifle_dip, rifle_roll) = viewmodel_reload_pose(mid, reload_s, "rifle");
        let (smg_dip, smg_roll) = viewmodel_reload_pose(mid, reload_s, "smg");
        assert!(sniper_dip > rifle_dip && rifle_dip > smg_dip);
        assert!(sniper_roll > rifle_roll && rifle_roll > smg_roll);
        // Ratio of sniper to smg amplitude equals 1.25 / 0.85.
        let ratio = sniper_dip / smg_dip;
        assert!(
            (ratio - 1.25 / 0.85).abs() < 1e-4,
            "sniper/smg ratio {ratio}"
        );
        // Sweep the reload window for the heaviest and lightest guns.
        for id in ["sniper", "smg"] {
            let scale = viewmodel_reload_scale(id);
            for i in 0..100 {
                let reloading = reload_s - (reload_s - 0.01) * (i as f32) / 99.0;
                let (dip, roll) = viewmodel_reload_pose(reloading, reload_s, id);
                assert!(dip.is_finite() && roll.is_finite(), "{id} step {i}");
                assert!((0.0..=1.5 + 1e-5).contains(&dip), "{id} step {i} dip {dip}");
                assert!(
                    (0.0..=1.5 * RELOAD_ROLL_RAD + 1e-5).contains(&roll),
                    "{id} step {i} roll {roll}"
                );
                let expected_dip = reload_dip(reloading, reload_s) * scale;
                let expected_roll = reload_roll(reloading, reload_s) * scale;
                assert!((dip - expected_dip).abs() < 1e-6, "{id} step {i} dip {dip}");
                assert!(
                    (roll - expected_roll).abs() < 1e-6,
                    "{id} step {i} roll {roll}"
                );
                assert_eq!(
                    viewmodel_reload_pose(reloading, reload_s, id),
                    (dip, roll),
                    "{id} step {i} not deterministic"
                );
            }
        }
        // Rifle is the 1.0 baseline, so its pose matches the unscaled pair.
        for &r in &[reload_s, 1.5, mid, 0.5, 0.01] {
            let (dip, roll) = viewmodel_reload_pose(r, reload_s, "rifle");
            assert!(
                (dip - reload_dip(r, reload_s)).abs() < 1e-6,
                "r={r} dip {dip}"
            );
            assert!(
                (roll - reload_roll(r, reload_s)).abs() < 1e-6,
                "r={r} roll {roll}"
            );
        }
    }

    #[test]
    fn switch_dip_idle_and_invalid_inputs_are_zero() {
        // Idle: no timer or timer past the window, and zero/negative
        // durations cannot be normalised.
        assert_eq!(switch_dip(0.0, SWITCH_ANIM_S), 0.0);
        assert_eq!(switch_dip(-0.5, SWITCH_ANIM_S), 0.0);
        assert_eq!(switch_dip(0.5, 0.0), 0.0);
        assert_eq!(switch_dip(0.5, -1.0), 0.0);
        // Non-finite timers or durations are rejected before comparing.
        assert_eq!(switch_dip(f32::NAN, SWITCH_ANIM_S), 0.0);
        assert_eq!(switch_dip(f32::INFINITY, SWITCH_ANIM_S), 0.0);
        assert_eq!(switch_dip(f32::NEG_INFINITY, SWITCH_ANIM_S), 0.0);
        assert_eq!(switch_dip(0.1, f32::NAN), 0.0);
        assert_eq!(switch_dip(0.1, f32::INFINITY), 0.0);
        // Switch instant: timer == duration -> p == 0 -> no dip yet.
        assert_eq!(switch_dip(SWITCH_ANIM_S, SWITCH_ANIM_S), 0.0);
        // Stale timer longer than the window clamps to the start.
        assert_eq!(switch_dip(SWITCH_ANIM_S * 2.0, SWITCH_ANIM_S), 0.0);
    }

    #[test]
    fn switch_dip_peaks_at_midpoint_is_symmetric_and_bounded() {
        // Peak: sin(pi * 0.5) == 1.0 halfway through the raise.
        let mid = switch_dip(SWITCH_ANIM_S * 0.5, SWITCH_ANIM_S);
        assert!((mid - 1.0).abs() < 1e-5, "midpoint dip {mid} != 1.0");
        // Ends: essentially zero near the timer expiring.
        assert!(switch_dip(1e-6, SWITCH_ANIM_S) < 1e-4);
        assert!(switch_dip(SWITCH_ANIM_S - 1e-6, SWITCH_ANIM_S) < 1e-4);
        // Symmetric around the midpoint.
        for i in 1..20 {
            let timer = SWITCH_ANIM_S * (i as f32) / 20.0;
            let mirrored = SWITCH_ANIM_S - timer;
            let (a, b) = (
                switch_dip(timer, SWITCH_ANIM_S),
                switch_dip(mirrored, SWITCH_ANIM_S),
            );
            assert!(
                (a - b).abs() < 1e-5,
                "asymmetric at timer {timer}: {a} vs {b}"
            );
        }
        // Finite and bounded across out-of-range inputs.
        let timers = [
            -1.0,
            0.0,
            1e-6,
            SWITCH_ANIM_S * 0.25,
            SWITCH_ANIM_S * 0.5,
            SWITCH_ANIM_S * 0.75,
            SWITCH_ANIM_S,
            SWITCH_ANIM_S * 3.0,
            1e30,
            f32::NAN,
            f32::INFINITY,
        ];
        for &t in &timers {
            let d = switch_dip(t, SWITCH_ANIM_S);
            assert!(d.is_finite(), "switch_dip({t}) = {d} not finite");
            assert!((0.0..=1.0).contains(&d), "switch_dip({t}) = {d}");
        }
    }

    #[test]
    fn viewmodel_switch_scale_per_weapon_and_catalog() {
        assert_eq!(viewmodel_switch_scale("rifle"), 1.0);
        assert_eq!(viewmodel_switch_scale(""), 1.0);
        assert_eq!(viewmodel_switch_scale("plasma-launcher"), 1.0);
        assert!((viewmodel_switch_scale("sniper") - 1.2).abs() < 1e-6);
        assert!((viewmodel_switch_scale("lmg") - 1.15).abs() < 1e-6);
        assert!((viewmodel_switch_scale("shotgun") - 1.1).abs() < 1e-6);
        assert!((viewmodel_switch_scale("smg") - 0.85).abs() < 1e-6);
        let smg = viewmodel_switch_scale("smg");
        let rifle = viewmodel_switch_scale("rifle");
        let shotgun = viewmodel_switch_scale("shotgun");
        let lmg = viewmodel_switch_scale("lmg");
        let sniper = viewmodel_switch_scale("sniper");
        assert!(smg < rifle && rifle < shotgun && shotgun < lmg && lmg < sniper);
        // Every catalog weapon gets a finite multiplier in [0.5, 1.5].
        for w in weapon_catalog() {
            let s = viewmodel_switch_scale(&w.id);
            assert!(s.is_finite(), "scale for {} not finite", w.id);
            assert!((0.5..=1.5).contains(&s), "scale for {} = {s}", w.id);
            assert!(s > 0.0, "scale for {} = {s}", w.id);
            assert_eq!(s, viewmodel_switch_scale(&w.id));
        }
        // Deterministic for arbitrary ids.
        for id in [
            "",
            "rifle",
            "sniper",
            "lmg",
            "shotgun",
            "smg",
            "plasma-launcher",
        ] {
            assert_eq!(viewmodel_switch_scale(id), viewmodel_switch_scale(id));
        }
    }

    #[test]
    fn viewmodel_switch_pose_scales_weight_per_weapon() {
        // Rest / invalid timer or duration inputs must give exactly 0.0 for
        // every catalog weapon (the resting pose is untouched).
        let bad_timers = [0.0, -0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        for w in weapon_catalog() {
            for &timer in &bad_timers {
                assert_eq!(
                    viewmodel_switch_pose(timer, SWITCH_ANIM_S, &w.id),
                    0.0,
                    "weapon {} timer {timer}",
                    w.id
                );
            }
            for dur in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    viewmodel_switch_pose(0.1, dur, &w.id),
                    0.0,
                    "weapon {} duration {dur}",
                    w.id
                );
            }
            // Switch instant and stale out-of-window timers (p == 0).
            assert_eq!(
                viewmodel_switch_pose(SWITCH_ANIM_S, SWITCH_ANIM_S, &w.id),
                0.0
            );
            assert_eq!(
                viewmodel_switch_pose(SWITCH_ANIM_S * 2.0, SWITCH_ANIM_S, &w.id),
                0.0
            );
        }
        // Midpoint: peak dip of 1.0 times the per-weapon scale.
        let mid = SWITCH_ANIM_S * 0.5;
        for w in weapon_catalog() {
            let weight = viewmodel_switch_pose(mid, SWITCH_ANIM_S, &w.id);
            let scale = viewmodel_switch_scale(&w.id);
            assert!(
                (weight - scale).abs() < 1e-5,
                "midpoint weight {weight} != scale {scale} for {}",
                w.id
            );
        }
        let sniper_mid = viewmodel_switch_pose(mid, SWITCH_ANIM_S, "sniper");
        let rifle_mid = viewmodel_switch_pose(mid, SWITCH_ANIM_S, "rifle");
        let smg_mid = viewmodel_switch_pose(mid, SWITCH_ANIM_S, "smg");
        assert!(sniper_mid > rifle_mid && rifle_mid > smg_mid);
        let ratio = sniper_mid / smg_mid;
        let expected_ratio = 1.2 / 0.85;
        assert!(
            (ratio - expected_ratio).abs() < 1e-4,
            "sniper/smg ratio {ratio} != {expected_ratio}"
        );
        // Sweep the switch window for the deepest and shallowest weapons.
        for id in ["sniper", "smg"] {
            let scale = viewmodel_switch_scale(id);
            for i in 0..100 {
                let t = SWITCH_ANIM_S - (SWITCH_ANIM_S - 0.01) * (i as f32 / 99.0);
                let w = viewmodel_switch_pose(t, SWITCH_ANIM_S, id);
                assert!(w.is_finite(), "{id} weight at {t} not finite");
                assert!(
                    (0.0..=1.5 + 1e-5).contains(&w),
                    "{id} weight at {t} = {w} out of bounds"
                );
                let expected = switch_dip(t, SWITCH_ANIM_S) * scale;
                assert!(
                    (w - expected).abs() < 1e-6,
                    "{id} weight {w} != {expected} at {t}"
                );
                // Symmetric around the midpoint for in-window mirrors.
                let mirrored_t = SWITCH_ANIM_S - t;
                if (0.0..=SWITCH_ANIM_S).contains(&mirrored_t) {
                    let mirrored = viewmodel_switch_pose(mirrored_t, SWITCH_ANIM_S, id);
                    assert!(
                        (w - mirrored).abs() < 1e-5,
                        "{id} asymmetric at {t}: {w} vs {mirrored}"
                    );
                }
                // Deterministic and rifle tracks the unscaled dip exactly.
                assert_eq!(w, viewmodel_switch_pose(t, SWITCH_ANIM_S, id));
                let rifle = viewmodel_switch_pose(t, SWITCH_ANIM_S, "rifle");
                let plain = switch_dip(t, SWITCH_ANIM_S);
                assert!(
                    (rifle - plain).abs() < 1e-6,
                    "rifle weight {rifle} != switch_dip {plain} at {t}"
                );
            }
        }
    }

    #[test]
    fn next_switch_timer_first_frame_initializes_without_animating() {
        // Startup: no previous weapon id -> no dip even if a timer is
        // passed; the caller records `last_weapon` separately.
        assert_eq!(next_switch_timer(0.0, None, "rifle", 0.016), 0.0);
        assert_eq!(next_switch_timer(0.1, None, "shotgun", 0.016), 0.0);
        assert_eq!(next_switch_timer(0.0, None, "rifle", f32::NAN), 0.0);
    }

    #[test]
    fn next_switch_timer_decays_same_weapon_and_clamps_at_zero() {
        let decayed = next_switch_timer(0.1, Some("rifle"), "rifle", 0.03);
        assert!((decayed - 0.07).abs() < 1e-6, "decayed {decayed} != 0.07");
        assert_eq!(next_switch_timer(0.03, Some("rifle"), "rifle", 0.03), 0.0);
        assert_eq!(next_switch_timer(0.01, Some("rifle"), "rifle", 0.5), 0.0);
        assert_eq!(next_switch_timer(0.0, Some("rifle"), "rifle", 0.03), 0.0);
        // Negative dt never grows the timer.
        assert_eq!(next_switch_timer(0.1, Some("rifle"), "rifle", -1.0), 0.1);
        // Timer never goes negative.
        for i in 0..40 {
            let mut t = SWITCH_ANIM_S;
            for _ in 0..i {
                t = next_switch_timer(t, Some("rifle"), "rifle", 0.016);
                assert!(t >= 0.0 && t.is_finite(), "timer {t} at step {i}");
            }
        }
    }

    #[test]
    fn next_switch_timer_change_restarts_full_animation() {
        // Idle -> change starts the full window for the newly equipped
        // weapon (per-weapon scaled duration, not the rifle baseline).
        assert_eq!(
            next_switch_timer(0.0, Some("rifle"), "shotgun", 0.016),
            viewmodel_switch_duration("shotgun")
        );
        // Change while a previous timer is still running restarts it.
        assert_eq!(
            next_switch_timer(0.05, Some("rifle"), "shotgun", 0.016),
            viewmodel_switch_duration("shotgun")
        );
        assert_eq!(
            next_switch_timer(0.21, Some("shotgun"), "sniper", 0.016),
            viewmodel_switch_duration("sniper")
        );
        // Non-finite dt must neither produce NaN nor restart on a change.
        for dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let t = next_switch_timer(0.1, Some("rifle"), "shotgun", dt);
            assert!(t.is_finite(), "dt {dt} gave {t}");
            assert_eq!(t, 0.1);
            let same = next_switch_timer(0.1, Some("rifle"), "rifle", dt);
            assert_eq!(same, 0.1);
        }
        // Non-finite incoming timer is sanitized instead of propagating.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let t = next_switch_timer(bad, Some("rifle"), "rifle", 0.016);
            assert!(t.is_finite() && t >= 0.0, "bad timer {bad} gave {t}");
        }
        // First frame of a fresh swap (timer 0, same weapon) stays idle.
        assert_eq!(next_switch_timer(0.0, Some("rifle"), "rifle", 0.016), 0.0);
    }

    #[test]
    fn viewmodel_switch_duration_scale_per_weapon_and_catalog() {
        assert_eq!(viewmodel_switch_duration_scale("rifle"), 1.0);
        assert_eq!(viewmodel_switch_duration_scale(""), 1.0);
        assert_eq!(viewmodel_switch_duration_scale("plasma-launcher"), 1.0);
        assert!((viewmodel_switch_duration_scale("sniper") - 1.15).abs() < 1e-6);
        assert!((viewmodel_switch_duration_scale("lmg") - 1.1).abs() < 1e-6);
        assert!((viewmodel_switch_duration_scale("shotgun") - 1.05).abs() < 1e-6);
        assert!((viewmodel_switch_duration_scale("smg") - 0.85).abs() < 1e-6);
        let smg = viewmodel_switch_duration_scale("smg");
        let rifle = viewmodel_switch_duration_scale("rifle");
        let shotgun = viewmodel_switch_duration_scale("shotgun");
        let lmg = viewmodel_switch_duration_scale("lmg");
        let sniper = viewmodel_switch_duration_scale("sniper");
        assert!(smg < rifle && rifle < shotgun && shotgun < lmg && lmg < sniper);
        // Every catalog weapon gets a finite multiplier in [0.5, 1.5].
        for w in weapon_catalog() {
            let s = viewmodel_switch_duration_scale(&w.id);
            assert!(s.is_finite(), "duration scale for {} not finite", w.id);
            assert!(
                (0.5..=1.5).contains(&s),
                "duration scale for {} = {s}",
                w.id
            );
            assert!(s > 0.0, "duration scale for {} = {s}", w.id);
            assert_eq!(s, viewmodel_switch_duration_scale(&w.id));
        }
        // Deterministic for arbitrary ids.
        for id in [
            "",
            "rifle",
            "sniper",
            "lmg",
            "shotgun",
            "smg",
            "plasma-launcher",
        ] {
            assert_eq!(
                viewmodel_switch_duration_scale(id),
                viewmodel_switch_duration_scale(id)
            );
        }
    }

    #[test]
    fn viewmodel_switch_duration_scales_base_and_stays_positive() {
        // Rifle/unknown ids use the 0.22 s baseline exactly.
        assert!((viewmodel_switch_duration("rifle") - SWITCH_ANIM_S).abs() < 1e-6);
        assert_eq!(viewmodel_switch_duration("rifle"), SWITCH_ANIM_S);
        assert_eq!(viewmodel_switch_duration(""), SWITCH_ANIM_S);
        assert_eq!(viewmodel_switch_duration("plasma-launcher"), SWITCH_ANIM_S);
        // Per-weapon durations relative to the baseline window.
        assert!((viewmodel_switch_duration("sniper") - SWITCH_ANIM_S * 1.15).abs() < 1e-6);
        assert!((viewmodel_switch_duration("lmg") - SWITCH_ANIM_S * 1.1).abs() < 1e-6);
        assert!((viewmodel_switch_duration("shotgun") - SWITCH_ANIM_S * 1.05).abs() < 1e-6);
        assert!((viewmodel_switch_duration("smg") - SWITCH_ANIM_S * 0.85).abs() < 1e-6);
        assert!((viewmodel_switch_duration("sniper") - 0.253).abs() < 1e-5);
        assert!((viewmodel_switch_duration("smg") - 0.187).abs() < 1e-5);
        // Ordering: heavy guns raise slower, SMG snappier.
        let sniper = viewmodel_switch_duration("sniper");
        let rifle = viewmodel_switch_duration("rifle");
        let smg = viewmodel_switch_duration("smg");
        assert!(sniper > rifle && rifle > smg);
        // Every catalog weapon yields a finite positive duration within
        // the [0.5x, 1.5x] baseline envelope.
        let lo = SWITCH_ANIM_S * 0.5;
        let hi = SWITCH_ANIM_S * 1.5;
        for w in weapon_catalog() {
            let d = viewmodel_switch_duration(&w.id);
            assert!(d.is_finite(), "duration for {} not finite", w.id);
            assert!(d > 0.0, "duration for {} = {d}", w.id);
            assert!(
                (lo..=hi).contains(&d),
                "duration for {} = {d} outside [{lo}, {hi}]",
                w.id
            );
            assert_eq!(d, viewmodel_switch_duration(&w.id));
        }
        // Deterministic for arbitrary ids.
        for id in [
            "",
            "rifle",
            "sniper",
            "lmg",
            "shotgun",
            "smg",
            "plasma-launcher",
        ] {
            assert_eq!(viewmodel_switch_duration(id), viewmodel_switch_duration(id));
        }
    }

    #[test]
    fn next_switch_timer_uses_weapon_duration() {
        // Swapping onto a weapon restarts at that weapon's scaled window.
        assert!(
            (next_switch_timer(0.0, Some("rifle"), "sniper", 0.016)
                - viewmodel_switch_duration("sniper"))
            .abs()
                < 1e-6
        );
        assert!(
            (next_switch_timer(0.0, Some("rifle"), "smg", 0.016)
                - viewmodel_switch_duration("smg"))
            .abs()
                < 1e-6
        );
        // Same weapon: oversized timer clamps to that weapon's window
        // (non-finite dt returns the clamped timer without decaying; a
        // normal dt decays from the clamped window).
        let clamped = next_switch_timer(0.30, Some("sniper"), "sniper", f32::NAN);
        assert!(
            (clamped - viewmodel_switch_duration("sniper")).abs() < 1e-6,
            "clamped {clamped} != sniper duration"
        );
        let clamped_decay = next_switch_timer(0.30, Some("sniper"), "sniper", 0.016);
        assert!(
            (clamped_decay - (viewmodel_switch_duration("sniper") - 0.016)).abs() < 1e-5,
            "clamped_decay {clamped_decay} != sniper duration - dt"
        );
        // Same weapon: decay from the scaled duration.
        let decayed = next_switch_timer(0.253, Some("sniper"), "sniper", 0.1);
        assert!((decayed - (0.253 - 0.1)).abs() < 1e-5, "decayed {decayed}");
        // First frame never animates.
        assert_eq!(next_switch_timer(0.0, None, "sniper", 0.016), 0.0);
        assert_eq!(next_switch_timer(0.25, None, "sniper", 0.016), 0.0);
        // Non-finite dt returns the clamped current timer, no restart.
        for dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let t = next_switch_timer(0.30, Some("sniper"), "sniper", dt);
            assert_eq!(t, viewmodel_switch_duration("sniper"));
            let same = next_switch_timer(0.1, Some("rifle"), "rifle", dt);
            assert_eq!(same, 0.1);
        }
        // Negative dt leaves the clamped current timer unchanged (in-range
        // timer untouched, oversized timer clamped to the SMG window).
        let held = next_switch_timer(0.1, Some("smg"), "smg", -1.0);
        assert_eq!(held, 0.1);
        let held_oversized = next_switch_timer(0.30, Some("smg"), "smg", -1.0);
        assert_eq!(held_oversized, viewmodel_switch_duration("smg"));
        // Unknown ids fall back to the rifle 0.22 s baseline.
        assert_eq!(
            next_switch_timer(0.0, Some("rifle"), "plasma-launcher", 0.016),
            SWITCH_ANIM_S
        );
        assert_eq!(
            next_switch_timer(0.0, Some("smg"), "", 0.016),
            SWITCH_ANIM_S
        );
        assert_eq!(
            next_switch_timer(0.0, Some("smg"), "rifle", 0.016),
            SWITCH_ANIM_S
        );
        // Deterministic.
        assert_eq!(
            next_switch_timer(0.0, Some("rifle"), "sniper", 0.016),
            next_switch_timer(0.0, Some("rifle"), "sniper", 0.016)
        );
        assert_eq!(
            next_switch_timer(0.2, Some("lmg"), "lmg", 0.016),
            next_switch_timer(0.2, Some("lmg"), "lmg", 0.016)
        );
    }

    #[test]
    fn sway_target_zero_axes_and_signs() {
        assert_eq!(sway_target(0.0, 0.0), (0.0, 0.0));
        // Turning right (positive dyaw) lags the gun to the left, which
        // is a positive right-axis target offset.
        let (right, up) = sway_target(0.05, 0.0);
        assert!(right > 0.0);
        assert_eq!(up, 0.0);
        // Turning left mirrors the right offset.
        let (right_left, _) = sway_target(-0.05, 0.0);
        assert!(right_left < 0.0);
        assert!((right + right_left).abs() < 1e-7);
        // Looking up (positive dpitch) drags the gun down (negative up).
        let (right_p, up_p) = sway_target(0.0, 0.05);
        assert_eq!(right_p, 0.0);
        assert!(up_p < 0.0);
        // Looking down lifts it.
        let (_, up_down) = sway_target(0.0, -0.05);
        assert!(up_down > 0.0);
        assert!((up_p + up_down).abs() < 1e-7);
    }

    #[test]
    fn sway_target_is_proportional_below_clamp() {
        // 0.05 rad * 0.25 m/rad == 0.0125 m, well inside the 0.035 clamp.
        let (right, up) = sway_target(0.05, 0.05);
        let expected = 0.05 * SWAY_GAIN_M_PER_RAD;
        assert!(
            (right - expected).abs() < 1e-6,
            "right {right} != {expected}"
        );
        assert!((up + expected).abs() < 1e-6, "up {up} != -{expected}");
        // Both axes are independent and linear.
        let (r2, u2) = sway_target(0.03, -0.02);
        assert!((r2 - 0.03 * SWAY_GAIN_M_PER_RAD).abs() < 1e-6);
        assert!((u2 - 0.02 * SWAY_GAIN_M_PER_RAD).abs() < 1e-6);
    }

    #[test]
    fn sway_target_clamps_and_rejects_non_finite() {
        for &big in &[10.0_f32, -10.0, 1e30, -1e30] {
            let (right, up) = sway_target(big, big);
            assert!(right.is_finite() && right.abs() <= SWAY_MAX_M);
            assert!(up.is_finite() && up.abs() <= SWAY_MAX_M);
            // Saturation actually reached at +/-SWAY_MAX_M.
            assert!((right.abs() - SWAY_MAX_M).abs() < 1e-7);
            assert!((up.abs() - SWAY_MAX_M).abs() < 1e-7);
        }
        let (_, up) = sway_target(10.0, 0.0);
        assert_eq!(up, 0.0);
        let (right, _) = sway_target(0.0, 10.0);
        assert_eq!(right, 0.0);
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(sway_target(bad, 0.05), (0.0, 0.0));
            assert_eq!(sway_target(0.05, bad), (0.0, 0.0));
            assert_eq!(sway_target(bad, bad), (0.0, 0.0));
        }
    }

    #[test]
    fn sway_target_eased_settles_smoothly() {
        let max = SWAY_MAX_M;
        let gain = SWAY_GAIN_M_PER_RAD;
        let full_rad = max / gain;
        assert!((max - 0.035).abs() < 1e-6);
        assert!((gain - 0.25).abs() < 1e-6);
        assert!((full_rad - 0.14).abs() < 1e-5);

        // Non-finite inputs on either axis yield exactly (0.0, 0.0).
        for &(dyaw, dpitch) in &[
            (f32::NAN, 0.05_f32),
            (0.05, f32::NAN),
            (f32::NAN, f32::NAN),
            (f32::INFINITY, 0.0),
            (0.0, f32::NEG_INFINITY),
            (f32::NEG_INFINITY, 0.0),
        ] {
            assert_eq!(sway_target_eased(dyaw, dpitch), (0.0, 0.0));
        }
        assert_eq!(sway_target_eased(0.0, 0.0), (0.0, 0.0));

        // Yaw axis: right_m smoothsteps from 0 to +max over 0..=full_rad.
        for &(factor, expected) in &[
            (0.25_f32, 0.15625 * max),
            (0.5, 0.5 * max),
            (0.75, 0.84375 * max),
            (1.0, max),
            (5.0, max),
        ] {
            let (right, up) = sway_target_eased(full_rad * factor, 0.0);
            assert!(
                (right - expected).abs() < 1e-6,
                "yaw factor {factor}: right {right} != {expected}"
            );
            assert!(up.abs() < 1e-9);
        }
        let (right_neg, up_neg) = sway_target_eased(-full_rad * 0.25, 0.0);
        assert!((right_neg + 0.15625 * max).abs() < 1e-6);
        assert!(up_neg.abs() < 1e-9);

        // Pitch axis: mouse up (positive dpitch) drags the gun down (negative
        // up offset), mirrored about zero.
        for &(factor, expected) in &[
            (0.25_f32, -0.15625 * max),
            (-0.5, 0.5 * max),
            (0.75, -0.84375 * max),
            (2.0, -max),
        ] {
            let (right, up) = sway_target_eased(0.0, full_rad * factor);
            assert!(
                (up - expected).abs() < 1e-6,
                "pitch factor {factor}: up {up} != {expected}"
            );
            assert!(right.abs() < 1e-9);
        }
        let (right_p2, up_p2) = sway_target_eased(0.0, -full_rad * 0.5);
        assert!(right_p2.abs() < 1e-9);
        assert!((up_p2 - 0.5 * max).abs() < 1e-6);

        // Zero slope at rest: a 1% look delta moves the target by well under
        // 1e-3 of max (linear extrapolation would already give 1% of max).
        let near_rest = sway_target_eased(full_rad * 0.01, 0.0).0.abs();
        assert!(near_rest <= 1e-3 * max);
        // Zero slope at clamp: 99% of full deflection is already within 0.1%
        // of max and never overshoots the clamp.
        let near = sway_target_eased(full_rad * 0.99, 0.0).0;
        assert!(near >= 0.999 * max);
        assert!(near <= max + 1e-6);

        // Odd symmetry per axis.
        for &factor in &[0.25_f32, 0.5, 0.75, 1.0, 1.7] {
            let x = full_rad * factor;
            let pos = sway_target_eased(x, 0.0).0;
            let neg = sway_target_eased(-x, 0.0).0;
            assert!((neg + pos).abs() < 1e-6, "factor {factor}: {neg} vs -{pos}");
        }

        // 100-sample yaw sweep: finite, bounded, non-decreasing.
        let mut prev = f32::NEG_INFINITY;
        for i in 0..100 {
            let t = i as f32 / 99.0;
            let dyaw = (-2.0 + 4.0 * t) * full_rad;
            let (right, up) = sway_target_eased(dyaw, 0.0);
            assert!(right.is_finite() && up.is_finite());
            assert!(right >= -max - 1e-5 && right <= max + 1e-5);
            assert!(right >= prev - 1e-6, "yaw {dyaw}: {right} < prev {prev}");
            prev = right;
        }

        // Deterministic: repeated calls are bit-identical.
        let a = sway_target_eased(0.037, -0.052);
        let b = sway_target_eased(0.037, -0.052);
        assert_eq!(a.0.to_bits(), b.0.to_bits());
        assert_eq!(a.1.to_bits(), b.1.to_bits());
    }

    #[test]
    fn sway_target_eased_matches_legacy_and_smoothsteps_interior() {
        let max = SWAY_MAX_M;
        let full_rad = max / SWAY_GAIN_M_PER_RAD;

        // Endpoints, clamps and non-finite guards match the legacy target.
        for &(dyaw, dpitch) in &[
            (0.0_f32, 0.0_f32),
            (full_rad, 0.0),
            (-full_rad, 0.0),
            (full_rad * 5.0, full_rad * 5.0),
            // Mixed axes: both saturated (0.02 rad of pitch is interior, so
            // only the saturated endpoints match the legacy clamp there).
            (-full_rad * 3.0, full_rad * 2.0),
            (f32::NAN, 0.05),
            (0.05, f32::NAN),
            (f32::INFINITY, 0.0),
            (0.0, f32::NEG_INFINITY),
        ] {
            let eased = sway_target_eased(dyaw, dpitch);
            let legacy = sway_target(dyaw, dpitch);
            assert!(
                (eased.0 - legacy.0).abs() < 1e-6,
                "({dyaw}, {dpitch}) right"
            );
            assert!((eased.1 - legacy.1).abs() < 1e-6, "({dyaw}, {dpitch}) up");
        }

        // Midpoint is preserved exactly.
        let mid_eased = sway_target_eased(full_rad * 0.5, full_rad * 0.5);
        let mid_legacy = sway_target(full_rad * 0.5, full_rad * 0.5);
        assert!((mid_eased.0 - mid_legacy.0).abs() < 1e-6);
        assert!((mid_eased.1 - mid_legacy.1).abs() < 1e-6);

        // Quarter deflection: the smoothstep eases in, so the magnitude is
        // 0.15625*max vs the legacy 0.25*max (0.00546875 vs 0.00875).
        let q_eased = sway_target_eased(full_rad * 0.25, full_rad * 0.25);
        let q_legacy = sway_target(full_rad * 0.25, full_rad * 0.25);
        assert!(q_eased.0 <= q_legacy.0 - 1e-4);
        assert!(q_eased.1 >= q_legacy.1 + 1e-4);
        assert!((q_eased.0 - 0.15625 * max).abs() < 1e-6);
        assert!((q_eased.1 + 0.15625 * max).abs() < 1e-6);

        // Three-quarter deflection: the smoothstep flattens into the clamp,
        // so the magnitude is 0.84375*max vs the legacy 0.75*max
        // (0.02953125 vs 0.02625).
        let t_eased = sway_target_eased(full_rad * 0.75, full_rad * 0.75);
        let t_legacy = sway_target(full_rad * 0.75, full_rad * 0.75);
        assert!(t_eased.0 >= t_legacy.0 + 1e-4);
        assert!(t_eased.1 <= t_legacy.1 - 1e-4);
        assert!((t_eased.0 - 0.84375 * max).abs() < 1e-6);
        assert!((t_eased.1 + 0.84375 * max).abs() < 1e-6);

        // Axes stay independent away from zero.
        let yaw_only = sway_target_eased(full_rad * 0.25, 0.0);
        assert!(yaw_only.1.abs() < 1e-9);
        let pitch_only = sway_target_eased(0.0, full_rad * 0.75);
        assert!(pitch_only.0.abs() < 1e-9);

        // Bounds sweep on both axes across the full range and beyond.
        for &factor in &[
            -2.0_f32, -1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 1.0, 2.0,
        ] {
            let delta = factor * full_rad;
            for &(dyaw, dpitch) in &[(delta, 0.0_f32), (0.0, delta), (delta, delta)] {
                let (right, up) = sway_target_eased(dyaw, dpitch);
                assert!(right.is_finite() && up.is_finite());
                assert!(right >= -max - 1e-5 && right <= max + 1e-5);
                assert!(up >= -max - 1e-5 && up <= max + 1e-5);
            }
        }

        // Deterministic: repeated calls are bit-identical.
        let a = sway_target_eased(0.031, -0.047);
        let b = sway_target_eased(0.031, -0.047);
        assert_eq!(a.0.to_bits(), b.0.to_bits());
        assert_eq!(a.1.to_bits(), b.1.to_bits());
    }

    #[test]
    fn sway_step_zero_negative_and_non_finite_dt_hold_current() {
        for dt in [0.0, -0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(sway_step(0.01, 0.03, dt), 0.01, "dt {dt}");
        }
    }

    #[test]
    fn sway_step_large_dt_lands_exactly_on_target() {
        let target = 0.0123_f32;
        let current = -0.02_f32;
        // At the response time the step is (numerically) at the target.
        let at_response = sway_step(current, target, 1.0 / SWAY_RESPONSE_PER_S);
        assert!(
            (at_response - target).abs() < 1e-6,
            "at response {at_response} != {target}"
        );
        // Larger dt: alpha clamps to 1 -> bit-exact target.
        assert_eq!(sway_step(current, target, 0.5), target);
        assert_eq!(sway_step(current, target, 100.0), target);
        assert_eq!(sway_step(current, 0.0, 10.0), 0.0);
        assert_eq!(sway_step(current, target, 1.0), target);
    }

    #[test]
    fn sway_step_60hz_converges_monotonically_without_overshoot() {
        let target = 0.02_f32;
        let dt = 1.0 / 60.0;
        let mut cur = 0.0_f32;
        let mut prev_gap = (target - cur).abs();
        for i in 0..120 {
            let next = sway_step(cur, target, dt);
            assert!(next.is_finite(), "step {i} gave {next}");
            assert!(next >= cur, "step {i} moved away: {next} < {cur}");
            assert!(next <= target, "step {i} overshot: {next} > {target}");
            let gap = (target - next).abs();
            assert!(
                gap <= prev_gap + 1e-9,
                "step {i} gap grew: {gap} > {prev_gap}"
            );
            prev_gap = gap;
            cur = next;
        }
        assert!((cur - target).abs() < 1e-6, "did not converge: {cur}");
        // Decaying to zero from positive behaves symmetrically.
        let mut cur = 0.03_f32;
        let mut prev = cur;
        for i in 0..120 {
            let next = sway_step(cur, 0.0, dt);
            assert!(next <= cur && next >= 0.0, "decay step {i} gave {next}");
            assert!(next <= prev);
            prev = next;
            cur = next;
        }
        assert!(cur < 0.03 * 0.0001, "decay stalled at {cur}");
    }

    #[test]
    fn sway_step_non_finite_current_or_target() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            // Non-finite current snaps to a finite target.
            assert_eq!(sway_step(bad, 0.015, 1.0 / 60.0), 0.015);
            assert_eq!(sway_step(bad, 0.0, 0.0), 0.0);
            // Non-finite target leaves a finite current untouched.
            assert_eq!(sway_step(0.01, bad, 1.0 / 60.0), 0.01);
            assert_eq!(sway_step(0.01, bad, 10.0), 0.01);
            // Both non-finite: never returns NaN/Inf.
            let v = sway_step(bad, bad, 1.0 / 60.0);
            assert!(v.is_finite() && v == 0.0, "both bad gave {v}");
        }
    }

    #[test]
    fn sway_yaw_wrap_across_pi_seam_is_small() {
        // Crossing the +/-PI seam between frames: the raw difference is
        // ~-2*PI, but the wrapped delta must be a tiny step so sway does
        // not spike on a wrap.
        let last_yaw = 3.13_f32;
        let cam_yaw = -3.13_f32;
        let dyaw = wrap_yaw(cam_yaw - last_yaw);
        assert!(dyaw.is_finite());
        assert!(dyaw.abs() < 0.05, "wrapped delta {dyaw} too large");
        // Expected: -3.13 - 3.13 + TAU ~= 0.0232 rad.
        let expected = cam_yaw - last_yaw + std::f32::consts::TAU;
        assert!((dyaw - expected).abs() < 1e-4, "dyaw {dyaw} != {expected}");
        let (right, up) = sway_target(dyaw, 0.0);
        assert!(right.abs() < SWAY_MAX_M);
        assert!(
            (right - expected * SWAY_GAIN_M_PER_RAD).abs() < 1e-4,
            "swayed right {right}"
        );
        assert_eq!(up, 0.0);
        // The opposite seam crossing is equally small.
        let back = wrap_yaw(last_yaw - cam_yaw);
        assert!((back + expected).abs() < 1e-4);
    }

    #[test]
    fn sway_single_snap_spikes_then_decays_to_settle() {
        let dt = 1.0 / 60.0;
        // Single-frame 0.1 rad yaw snap from rest: target is 0.025 m
        // (below the clamp) and the step moves partway there.
        let (tx, _) = sway_target(0.1, 0.0);
        let expected_tx = 0.1 * SWAY_GAIN_M_PER_RAD;
        assert!((tx - expected_tx).abs() < 1e-6, "target {tx}");
        assert!(tx > 0.0 && tx < SWAY_MAX_M);
        let first = sway_step(0.0, tx, dt);
        assert!(first > 0.0 && first <= tx, "first {first}");
        assert!(
            (first - tx * (dt * SWAY_RESPONSE_PER_S).clamp(0.0, 1.0)).abs() < 1e-6,
            "first step {first}"
        );
        // Subsequent frames have zero look delta, so the target is zero
        // and the offset eases back toward rest.
        let mut sway_x = first;
        for _ in 0..60 {
            let (tx, _) = sway_target(0.0, 0.0);
            sway_x = sway_step(sway_x, tx, dt);
            assert!(sway_x >= 0.0 && sway_x <= first);
        }
        assert!(
            sway_x.abs() < first.abs() * 0.1,
            "sway {sway_x} did not shrink below 10% of {first}"
        );
        // Same for pitch (negative up offset, clamped for a larger snap)
        // decaying to zero.
        let (_, ty) = sway_target(0.0, 0.2);
        assert_eq!(ty, -SWAY_MAX_M);
        let mut sway_y = sway_step(0.0, ty, dt);
        let first_y = sway_y;
        for _ in 0..60 {
            sway_y = sway_step(sway_y, 0.0, dt);
        }
        assert!(
            sway_y.abs() < first_y.abs() * 0.1,
            "pitch sway {sway_y} did not decay from {first_y}"
        );
    }

    #[test]
    fn viewmodel_sway_response_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_sway_response_scale("rifle"), 1.0);
        assert_eq!(viewmodel_sway_response_scale(""), 1.0);
        assert_eq!(viewmodel_sway_response_scale("railgun"), 1.0);
        // Exact per-weapon multipliers.
        let sniper = viewmodel_sway_response_scale("sniper");
        let shotgun = viewmodel_sway_response_scale("shotgun");
        let lmg = viewmodel_sway_response_scale("lmg");
        let smg = viewmodel_sway_response_scale("smg");
        let rifle = viewmodel_sway_response_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle {rifle}");
        // Every scale is finite, positive and inside the documented bounds.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let s = viewmodel_sway_response_scale(id);
            assert!(s.is_finite() && s > 0.0, "{id:?} scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id:?} scale {s}");
        }
        // Ordering: SMG snaps quickest, heavy guns ease slowest.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "unknown", ""] {
            assert_eq!(
                viewmodel_sway_response_scale(id).to_bits(),
                viewmodel_sway_response_scale(id).to_bits()
            );
        }
        // Every catalog weapon maps to a finite, positive, bounded scale.
        for w in weapon_catalog() {
            let s = viewmodel_sway_response_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} scale {s}", w.id);
        }
        // The catalog's rifle entry keeps the exact 1.0 baseline.
        for w in weapon_catalog() {
            if w.id == "rifle" {
                assert_eq!(viewmodel_sway_response_scale(&w.id), 1.0);
            }
        }
    }

    #[test]
    fn sway_step_for_scales_response_and_guards() {
        let base = SWAY_RESPONSE_PER_S;
        let dt = 1.0_f32 / 60.0;
        // Rifle, empty and unknown ids reproduce sway_step exactly.
        for id in ["rifle", "", "railgun"] {
            for (c, t, step) in [
                (0.0_f32, 0.01_f32, 1.0_f32 / 60.0),
                (0.01, 0.0, 0.02),
                (-0.02, 0.03, 0.03),
                (0.01, 0.0, 0.0),
            ] {
                assert_eq!(
                    sway_step_for(c, t, step, id).to_bits(),
                    sway_step(c, t, step).to_bits(),
                    "id {id:?} c {c} t {t} dt {step}"
                );
            }
        }
        // Single frame from 0.0 toward 0.01 at 60 Hz eases at base * scale.
        let sniper_one = sway_step_for(0.0, 0.01, dt, "sniper");
        let rifle_one = sway_step_for(0.0, 0.01, dt, "rifle");
        let smg_one = sway_step_for(0.0, 0.01, dt, "smg");
        let want_sniper_one = 0.01 * (base * 0.85) / 60.0;
        let want_rifle_one = 0.01 * (base / 60.0);
        let want_smg_one = 0.01 * (base * 1.25) / 60.0;
        assert!(
            (sniper_one - want_sniper_one).abs() < 1e-9,
            "sniper one {sniper_one} vs {want_sniper_one}"
        );
        assert!(
            (rifle_one - want_rifle_one).abs() < 1e-9,
            "rifle one {rifle_one} vs {want_rifle_one}"
        );
        assert!(
            (smg_one - want_smg_one).abs() < 1e-9,
            "smg one {smg_one} vs {want_smg_one}"
        );
        // From 0.004 toward 0.01 at 30 Hz: heavier guns ease less far.
        let step_30 = 1.0_f32 / 30.0;
        let sniper_mid = sway_step_for(0.004, 0.01, step_30, "sniper");
        let rifle_mid = sway_step_for(0.004, 0.01, step_30, "rifle");
        let smg_mid = sway_step_for(0.004, 0.01, step_30, "smg");
        let want_sniper_mid = 0.004 + 0.006 * (base * 0.85) / 30.0;
        let want_rifle_mid = 0.004 + 0.006 * (base / 30.0);
        let want_smg_mid = 0.004 + 0.006 * (base * 1.25) / 30.0;
        assert!(
            (sniper_mid - want_sniper_mid).abs() < 1e-9,
            "sniper mid {sniper_mid} vs {want_sniper_mid}"
        );
        assert!(
            (rifle_mid - want_rifle_mid).abs() < 1e-9,
            "rifle mid {rifle_mid} vs {want_rifle_mid}"
        );
        assert!(
            (smg_mid - want_smg_mid).abs() < 1e-9,
            "smg mid {smg_mid} vs {want_smg_mid}"
        );
        let all_ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        // Large dt lands exactly on target for every id.
        for id in all_ids {
            assert_eq!(sway_step_for(0.0, 0.01, 10.0, id), 0.01, "id {id:?} rise");
            assert_eq!(sway_step_for(0.004, 0.0, 10.0, id), 0.0, "id {id:?} decay");
        }
        // Non-finite or non-positive dt leaves current unchanged.
        for id in all_ids {
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    sway_step_for(0.004, 0.01, bad_dt, id),
                    0.004,
                    "id {id:?} dt {bad_dt}"
                );
            }
        }
        // Non-finite current snaps to the finite target, or to 0.0 when the
        // target is non-finite too.
        for id in all_ids {
            assert_eq!(
                sway_step_for(f32::NAN, 0.01, dt, id),
                0.01,
                "id {id:?} nan current"
            );
            assert_eq!(
                sway_step_for(f32::NAN, f32::NAN, dt, id),
                0.0,
                "id {id:?} both nan"
            );
        }
        // Non-finite target leaves current unchanged.
        for id in all_ids {
            for bad_target in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    sway_step_for(0.004, bad_target, dt, id),
                    0.004,
                    "id {id:?} target {bad_target}"
                );
            }
        }
        // 120-frame 60 Hz ease in then out: finite, bounded, monotonic, ends
        // near the target/zero, deterministic, and SMG reaches 99% quicker
        // than the rifle which is quicker than the sniper.
        let target = 0.01_f32;
        let mut ninety_nine_frames: Vec<(&str, usize)> = Vec::new();
        for id in all_ids {
            let mut sway = 0.0_f32;
            let mut rise = Vec::new();
            let mut reached_99 = None;
            for frame in 1..=120 {
                let before = sway;
                sway = sway_step_for(sway, target, dt, id);
                assert_eq!(
                    sway.to_bits(),
                    sway_step_for(before, target, dt, id).to_bits(),
                    "id {id:?} frame {frame} nondeterministic"
                );
                assert!(sway.is_finite(), "id {id:?} frame {frame} gave {sway}");
                assert!(
                    (0.0..=target).contains(&sway),
                    "id {id:?} frame {frame} left bounds: {sway}"
                );
                assert!(
                    sway >= before,
                    "id {id:?} frame {frame} fell: {sway} < {before}"
                );
                if sway >= 0.99 * target && reached_99.is_none() {
                    reached_99 = Some(frame);
                }
                rise.push(sway);
            }
            assert!(
                (sway - target).abs() < 1e-4,
                "id {id:?} did not settle near target: {sway}"
            );
            let frames = reached_99.expect("reached 99% of target");
            ninety_nine_frames.push((id, frames));
            // Replay produces the identical bit pattern.
            let mut replay = 0.0_f32;
            for (frame, expected) in (1..=120).zip(rise.iter()) {
                replay = sway_step_for(replay, target, dt, id);
                assert_eq!(
                    replay.to_bits(),
                    expected.to_bits(),
                    "id {id:?} replay frame {frame}"
                );
            }
            // Ease back out toward 0.0.
            for frame in 1..=120 {
                let before = sway;
                sway = sway_step_for(sway, 0.0, dt, id);
                assert!(
                    sway.is_finite(),
                    "id {id:?} decay frame {frame} gave {sway}"
                );
                assert!(
                    (0.0..=target).contains(&sway),
                    "id {id:?} decay frame {frame} left bounds: {sway}"
                );
                assert!(
                    sway <= before,
                    "id {id:?} decay frame {frame} rose: {sway} > {before}"
                );
                assert_eq!(
                    sway.to_bits(),
                    sway_step_for(before, 0.0, dt, id).to_bits(),
                    "id {id:?} decay frame {frame} nondeterministic"
                );
            }
            assert!(
                sway.abs() < 1e-4,
                "id {id:?} did not decay near zero: {sway}"
            );
        }
        let frames_for = |id: &str| -> usize {
            ninety_nine_frames
                .iter()
                .find(|(wid, _)| *wid == id)
                .map(|(_, f)| *f)
                .expect("id sampled")
        };
        let smg_frames = frames_for("smg");
        let rifle_frames = frames_for("rifle");
        let sniper_frames = frames_for("sniper");
        assert_eq!(smg_frames, 17, "smg frames {smg_frames}");
        assert_eq!(rifle_frames, 21, "rifle frames {rifle_frames}");
        assert_eq!(sniper_frames, 25, "sniper frames {sniper_frames}");
        assert!(
            smg_frames < rifle_frames,
            "smg {smg_frames} rifle {rifle_frames}"
        );
        assert!(
            rifle_frames < sniper_frames,
            "rifle {rifle_frames} sniper {sniper_frames}"
        );
    }

    #[test]
    fn viewmodel_lag_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_lag_scale("rifle"), 1.0);
        assert_eq!(viewmodel_lag_scale(""), 1.0);
        assert_eq!(viewmodel_lag_scale("plasma-launcher"), 1.0);
        // Exact per-weapon multipliers.
        let sniper = viewmodel_lag_scale("sniper");
        let lmg = viewmodel_lag_scale("lmg");
        let shotgun = viewmodel_lag_scale("shotgun");
        let smg = viewmodel_lag_scale("smg");
        assert!((sniper - 1.2).abs() < 1e-6, "sniper {sniper}");
        assert!((lmg - 1.15).abs() < 1e-6, "lmg {lmg}");
        assert!((shotgun - 1.1).abs() < 1e-6, "shotgun {shotgun}");
        assert!((smg - 0.85).abs() < 1e-6, "smg {smg}");
        // Ordering: heavy guns trail more, SMG trails least.
        let rifle = viewmodel_lag_scale("rifle");
        assert!(smg < rifle, "smg {smg} rifle {rifle}");
        assert!(rifle < shotgun, "rifle {rifle} shotgun {shotgun}");
        assert!(shotgun < lmg, "shotgun {shotgun} lmg {lmg}");
        assert!(lmg < sniper, "lmg {lmg} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded weight.
        for w in weapon_catalog() {
            let s = viewmodel_lag_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.5..=1.5).contains(&s), "{} scale {s}", w.id);
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(
                viewmodel_lag_scale(id).to_bits(),
                viewmodel_lag_scale(id).to_bits()
            );
        }
    }

    #[test]
    fn viewmodel_lag_offset_scales_and_guards() {
        // Exactly 0.0 at rest for every catalog weapon, preserving the
        // resting pose bit-identically.
        for w in weapon_catalog() {
            assert_eq!(viewmodel_lag_offset(0.0, &w.id), 0.0, "{} at rest", w.id);
        }
        // Scaling matches offset * scale per weapon.
        for w in weapon_catalog() {
            let scale = viewmodel_lag_scale(&w.id);
            for offset in [0.02_f32, -0.03] {
                let got = viewmodel_lag_offset(offset, &w.id);
                assert!(got.is_finite(), "{} offset {offset} gave {got}", w.id);
                assert!(
                    (got - offset * scale).abs() < 1e-6,
                    "{} offset {offset} gave {got} vs {}",
                    w.id,
                    offset * scale
                );
            }
        }
        // Non-finite offsets yield exactly 0.0.
        for w in weapon_catalog() {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    viewmodel_lag_offset(bad, &w.id),
                    0.0,
                    "{} offset {bad}",
                    w.id
                );
            }
        }
        // Heavy gun trails more than the rifle, which trails more than the SMG.
        let sniper = viewmodel_lag_offset(0.05, "sniper").abs();
        let rifle = viewmodel_lag_offset(0.05, "rifle").abs();
        let smg = viewmodel_lag_offset(0.05, "smg").abs();
        assert!(sniper > rifle, "sniper {sniper} rifle {rifle}");
        assert!(rifle > smg, "rifle {rifle} smg {smg}");
        let ratio = sniper / smg;
        let expected_ratio = 1.2 / 0.85;
        assert!(
            (ratio - expected_ratio).abs() < 1e-4,
            "sniper/smg ratio {ratio} != {expected_ratio}"
        );
        // Sweep: finite, linear in offset, bounded within 1.5x, deterministic.
        for id in ["sniper", "smg"] {
            let scale = viewmodel_lag_scale(id);
            for step in 0..=100 {
                let offset = -0.1_f32 + 0.2 * (step as f32 / 100.0);
                let got = viewmodel_lag_offset(offset, id);
                assert!(got.is_finite(), "{id} offset {offset} gave {got}");
                assert!(
                    got.abs() <= offset.abs() * 1.5 + 1e-6,
                    "{id} offset {offset} gave {got}"
                );
                assert!(
                    (got - offset * scale).abs() < 1e-6,
                    "{id} offset {offset} gave {got} vs {}",
                    offset * scale
                );
                assert_eq!(
                    got.to_bits(),
                    viewmodel_lag_offset(offset, id).to_bits(),
                    "{id} offset {offset}"
                );
            }
        }
    }

    #[test]
    fn viewmodel_sway_offsets_scale_both_axes_per_weapon() {
        // Rest zeros stay exactly zero for every catalog weapon.
        for w in weapon_catalog() {
            assert_eq!(
                viewmodel_sway_offsets(0.0, 0.0, &w.id),
                (0.0, 0.0),
                "{} at rest",
                w.id
            );
        }
        for w in weapon_catalog() {
            let scale = viewmodel_lag_scale(&w.id);
            // Non-finite axes are zeroed independently, the other axis scales.
            let (right, up) = viewmodel_sway_offsets(f32::NAN, 0.02, &w.id);
            assert_eq!(right, 0.0, "{} nan x", w.id);
            assert!(
                (up - 0.02 * scale).abs() < 1e-6,
                "{} nan x up {up} vs {}",
                w.id,
                0.02 * scale
            );
            let (right, up) = viewmodel_sway_offsets(0.01, f32::INFINITY, &w.id);
            assert_eq!(up, 0.0, "{} inf y", w.id);
            assert!(
                (right - 0.01 * scale).abs() < 1e-6,
                "{} inf y right {right} vs {}",
                w.id,
                0.01 * scale
            );
            // Each component matches viewmodel_lag_offset.
            let (right, up) = viewmodel_sway_offsets(0.02, -0.015, &w.id);
            assert!(
                (right - viewmodel_lag_offset(0.02, &w.id)).abs() < 1e-6,
                "{} right {right}",
                w.id
            );
            assert!(
                (up - viewmodel_lag_offset(-0.015, &w.id)).abs() < 1e-6,
                "{} up {up}",
                w.id
            );
            // Inputs at the sway clamp yield SWAY_MAX_M * scale on each axis.
            let (right, up) = viewmodel_sway_offsets(SWAY_MAX_M, SWAY_MAX_M, &w.id);
            let expected = SWAY_MAX_M * scale;
            assert!(right.is_finite() && up.is_finite(), "{} clamp", w.id);
            assert!(
                (right.abs() - expected).abs() < 1e-6,
                "{} right {right}",
                w.id
            );
            assert!((up.abs() - expected).abs() < 1e-6, "{} up {up}", w.id);
            assert!(right.abs() >= SWAY_MAX_M * 0.5, "{} right {right}", w.id);
            assert!(up.abs() >= SWAY_MAX_M * 0.5, "{} up {up}", w.id);
            assert!(
                right.abs() <= SWAY_MAX_M * 1.5 + 1e-5,
                "{} right {right}",
                w.id
            );
            assert!(up.abs() <= SWAY_MAX_M * 1.5 + 1e-5, "{} up {up}", w.id);
        }
        // Sniper trails more than rifle, which trails more than SMG on both axes.
        let mag = |(r, u): (f32, f32)| (r * r + u * u).sqrt();
        let sniper = mag(viewmodel_sway_offsets(0.02, 0.01, "sniper"));
        let rifle = mag(viewmodel_sway_offsets(0.02, 0.01, "rifle"));
        let smg = mag(viewmodel_sway_offsets(0.02, 0.01, "smg"));
        assert!(sniper > rifle, "sniper {sniper} rifle {rifle}");
        assert!(rifle > smg, "rifle {rifle} smg {smg}");
        // Deterministic: repeated calls return bit-identical pairs.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg"] {
            let a = viewmodel_sway_offsets(0.02, -0.015, id);
            let b = viewmodel_sway_offsets(0.02, -0.015, id);
            assert_eq!(a.0.to_bits(), b.0.to_bits(), "{id} right");
            assert_eq!(a.1.to_bits(), b.1.to_bits(), "{id} up");
        }
    }

    #[test]
    fn camera_punch_pitch_and_roll_zero_max_half_and_clamped() {
        // Zero punch -> exactly zero offsets (resting camera unchanged).
        assert_eq!(camera_punch_pitch(0.0), 0.0);
        assert_eq!(camera_punch_roll(0.0), 0.0);
        // Full punch -> the configured peaks.
        assert_eq!(camera_punch_pitch(1.0), CAM_PUNCH_PITCH_RAD);
        assert_eq!(camera_punch_roll(1.0), CAM_PUNCH_ROLL_RAD);
        // Half punch -> half the peak (proportional).
        assert!((camera_punch_pitch(0.5) - CAM_PUNCH_PITCH_RAD * 0.5).abs() < 1e-7);
        assert!((camera_punch_roll(0.5) - CAM_PUNCH_ROLL_RAD * 0.5).abs() < 1e-7);
        // Intermediate values stay linear in the punch weight.
        for p in [0.1_f32, 0.25, 0.6, 0.9] {
            assert!((camera_punch_pitch(p) - p * CAM_PUNCH_PITCH_RAD).abs() < 1e-7);
            assert!((camera_punch_roll(p) - p * CAM_PUNCH_ROLL_RAD).abs() < 1e-7);
            assert!(camera_punch_pitch(p) >= 0.0 && camera_punch_roll(p) >= 0.0);
        }
        // Negative and above-range inputs clamp to the 0..=1 peaks.
        for &neg in &[-0.001_f32, -0.5, -10.0, -1e30] {
            assert_eq!(camera_punch_pitch(neg), 0.0, "pitch for {neg}");
            assert_eq!(camera_punch_roll(neg), 0.0, "roll for {neg}");
        }
        for &big in &[1.001_f32, 1.5, 10.0, 1e30] {
            assert_eq!(camera_punch_pitch(big), CAM_PUNCH_PITCH_RAD, "pitch {big}");
            assert_eq!(camera_punch_roll(big), CAM_PUNCH_ROLL_RAD, "roll {big}");
        }
        // Non-finite punch never reaches the camera rotation.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(camera_punch_pitch(bad), 0.0, "pitch for {bad}");
            assert_eq!(camera_punch_roll(bad), 0.0, "roll for {bad}");
        }
        // Sanity on the constants themselves (~0.8 deg pitch, ~0.34 deg roll).
        assert!((CAM_PUNCH_PITCH_RAD.to_degrees() - 0.8).abs() < 0.05);
        assert!((CAM_PUNCH_ROLL_RAD.to_degrees() - 0.34).abs() < 0.05);
    }

    #[test]
    fn punch_decay_linear_rate_and_floor() {
        assert_eq!(CAM_PUNCH_DECAY_PER_S, 7.5);
        // One 15 Hz frame (1/15 s) removes exactly half of a full punch.
        let half = punch_decay(1.0, 1.0 / 15.0);
        assert!((half - 0.5).abs() < 1e-6, "1/15 s gave {half}");
        // 60 Hz: one frame removes 0.125 from a full punch.
        let one = punch_decay(1.0, 1.0 / 60.0);
        assert!((one - 0.875).abs() < 1e-6, "1/60 s gave {one}");
        // Linear in dt, never below zero.
        assert!((punch_decay(0.3, 0.02) - 0.15).abs() < 1e-6);
        assert_eq!(punch_decay(0.05, 1.0), 0.0);
        assert_eq!(punch_decay(1.0, 100.0), 0.0);
        // dt 0 or negative dt leaves the punch unchanged.
        assert_eq!(punch_decay(0.4, 0.0), 0.4);
        assert_eq!(punch_decay(1.0, 0.0), 1.0);
        assert_eq!(punch_decay(0.4, -0.0), 0.4);
        assert_eq!(punch_decay(0.4, -1.0), 0.4);
        assert_eq!(punch_decay(1.0, -0.5), 1.0);
        // Out-of-range finite punch clamps into 0..=1 before decaying.
        assert_eq!(punch_decay(1.5, 0.0), 1.0);
        assert!((punch_decay(1.5, 1.0 / 15.0) - 0.5).abs() < 1e-6);
        assert_eq!(punch_decay(-0.3, 0.0), 0.0);
        assert_eq!(punch_decay(-0.3, 0.5), 0.0);
    }

    #[test]
    fn punch_decay_non_finite_inputs_stay_safe() {
        // NaN punch resets to zero; Inf punch is non-finite too -> 0.0.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(punch_decay(bad, 1.0 / 60.0), 0.0, "punch {bad}");
            assert_eq!(punch_decay(bad, 0.0), 0.0, "punch {bad} dt 0");
        }
        // Non-finite dt leaves a finite punch unchanged and clamped.
        for &bad_dt in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(punch_decay(0.4, bad_dt), 0.4, "dt {bad_dt}");
            assert_eq!(punch_decay(1.5, bad_dt), 1.0, "dt {bad_dt}");
            assert_eq!(punch_decay(-0.5, bad_dt), 0.0, "dt {bad_dt}");
            let v = punch_decay(0.4, bad_dt);
            assert!(v.is_finite() && (0.0..=1.0).contains(&v));
        }
    }

    #[test]
    fn cam_punch_recovery_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(cam_punch_recovery_scale("rifle"), 1.0);
        assert_eq!(cam_punch_recovery_scale(""), 1.0);
        assert_eq!(cam_punch_recovery_scale("railgun"), 1.0);
        // Exact per-weapon recovery multipliers.
        let sniper = cam_punch_recovery_scale("sniper");
        let shotgun = cam_punch_recovery_scale("shotgun");
        let lmg = cam_punch_recovery_scale("lmg");
        let smg = cam_punch_recovery_scale("smg");
        let rifle = cam_punch_recovery_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        // Every id is finite, positive and bounded in [0.8, 1.3].
        for (id, s) in [
            ("sniper", sniper),
            ("shotgun", shotgun),
            ("lmg", lmg),
            ("rifle", rifle),
            ("smg", smg),
            ("", cam_punch_recovery_scale("")),
            ("railgun", cam_punch_recovery_scale("railgun")),
        ] {
            assert!(s.is_finite() && s > 0.0, "{id} recovery scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id} recovery scale {s}");
        }
        // Ordering: the SMG snaps back quickest, heavy guns settle slower.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded recovery
        // multiplier; the rifle id is the 1.0 baseline.
        for w in weapon_catalog() {
            let s = cam_punch_recovery_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} recovery scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} recovery scale {s}", w.id);
            if w.id == "rifle" {
                assert_eq!(s, 1.0, "rifle recovery scale {s}");
            }
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(cam_punch_recovery_scale(id), cam_punch_recovery_scale(id));
        }
    }

    #[test]
    fn cam_punch_decay_scales_rate_and_guards() {
        let base = CAM_PUNCH_DECAY_PER_S;
        assert!((base - 7.5).abs() < 1e-6, "base decay {base}");
        let dt = 1.0_f32 / 60.0;
        // One 60 Hz frame decays at the base rate scaled per weapon.
        let rifle = cam_punch_decay(1.0, dt, "rifle");
        assert!((rifle - (1.0 - 7.5 / 60.0)).abs() < 1e-5, "rifle {rifle}");
        let smg = cam_punch_decay(1.0, dt, "smg");
        assert!((smg - (1.0 - 7.5 * 1.25 / 60.0)).abs() < 1e-5, "smg {smg}");
        let sniper = cam_punch_decay(1.0, dt, "sniper");
        assert!(
            (sniper - (1.0 - 7.5 * 0.85 / 60.0)).abs() < 1e-5,
            "sniper {sniper}"
        );
        let shotgun = cam_punch_decay(1.0, dt, "shotgun");
        assert!(
            (shotgun - (1.0 - 7.5 * 0.9 / 60.0)).abs() < 1e-5,
            "shotgun {shotgun}"
        );
        let lmg = cam_punch_decay(1.0, dt, "lmg");
        assert!((lmg - (1.0 - 7.5 * 0.95 / 60.0)).abs() < 1e-5, "lmg {lmg}");
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        // A large dt floors at exactly zero.
        for id in ids {
            assert_eq!(cam_punch_decay(1.0, 10.0, id), 0.0, "{id}");
            // Non-finite or non-positive dt leaves the clamped punch as is.
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let full = cam_punch_decay(1.0, bad_dt, id);
                assert!((full - 1.0).abs() < 1e-6, "{id} dt {bad_dt}: {full}");
                let mid = cam_punch_decay(0.4, bad_dt, id);
                assert!((mid - 0.4).abs() < 1e-6, "{id} dt {bad_dt}: {mid}");
            }
            // Non-finite punch resets to zero.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(cam_punch_decay(bad, dt, id), 0.0, "{id} {bad}");
            }
        }
        // Zero and negative punch stay zero.
        for id in ids {
            assert_eq!(cam_punch_decay(0.0, dt, id), 0.0, "{id}");
            assert_eq!(cam_punch_decay(-0.5, dt, id), 0.0, "{id}");
        }
        // Punch above range clamps to 1.0 before decaying: with dt = 1/60
        // the rifle loses 7.5/60, leaving 0.875.
        let clamped = cam_punch_decay(2.0, dt, "rifle");
        assert!((clamped - 0.875).abs() < 1e-5, "clamped {clamped}");
        let clamped = cam_punch_decay(1.5, dt, "rifle");
        assert!((clamped - 0.875).abs() < 1e-5, "clamped {clamped}");
        // Full sweep: 100 frames at 60 Hz from each weapon's scaled punch.
        for id in ids {
            let start = cam_punch_scale(id);
            let mut punch = start;
            let mut prev = punch;
            for frame in 1..=100 {
                punch = cam_punch_decay(punch, dt, id);
                assert!(punch.is_finite(), "{id} frame {frame}: {punch}");
                assert!(punch <= prev, "{id} frame {frame} rose");
                assert!(
                    (0.0..=start).contains(&punch),
                    "{id} frame {frame}: {punch} outside [0, {start}]"
                );
                assert_eq!(
                    cam_punch_decay(prev, dt, id),
                    punch,
                    "{id} frame {frame} not deterministic"
                );
                if frame >= 40 {
                    assert_eq!(punch, 0.0, "{id} frame {frame}: {punch}");
                }
                prev = punch;
            }
            assert_eq!(punch, 0.0, "{id} never settled");
        }
    }

    #[test]
    fn camera_punch_simulation_60hz_settles_to_exact_zero() {
        let dt = 1.0 / 60.0;
        // Fire site sets a full punch (rifle baseline).
        let mut punch = cam_punch_scale("rifle");
        assert_eq!(punch, 1.0);
        // First frame the camera sees the full upward pitch kick.
        assert_eq!(camera_punch_pitch(punch), CAM_PUNCH_PITCH_RAD);
        assert_eq!(camera_punch_roll(punch), CAM_PUNCH_ROLL_RAD);
        let mut prev = punch;
        for i in 0..60 {
            punch = punch_decay(punch, dt);
            assert!(punch.is_finite(), "frame {i} gave {punch}");
            assert!(punch <= prev, "frame {i} rose: {punch} > {prev}");
            assert!((0.0..=1.0).contains(&punch));
            prev = punch;
        }
        // 7.5 /s for 1 s = 7.5 > 1.0, so the punch reaches exactly zero.
        assert_eq!(punch, 0.0);
        assert_eq!(camera_punch_pitch(punch), 0.0);
        assert_eq!(camera_punch_roll(punch), 0.0);
        // And it is already zero inside the ~133 ms settlement window.
        let mut punch = 1.0_f32;
        for _ in 0..10 {
            punch = punch_decay(punch, 1.0 / 60.0);
        }
        assert_eq!(punch, 0.0);
        // Firing again mid-decay snaps the weight back to the full kick.
        let mut punch = 1.0_f32;
        punch = punch_decay(punch, 1.0 / 60.0);
        assert!(punch < 1.0 && punch > 0.0);
        punch = cam_punch_scale("rifle");
        assert_eq!(punch, 1.0);
    }

    #[test]
    fn cam_punch_scale_heavy_guns_punch_harder_than_light() {
        // Unknown/future ids and the rifle baseline use full punch weight.
        assert_eq!(cam_punch_scale("rifle"), 1.0);
        assert_eq!(cam_punch_scale("plasma-launcher"), 1.0);
        // Heavy single-shot guns punch at full strength.
        let sniper = cam_punch_scale("sniper");
        let shotgun = cam_punch_scale("shotgun");
        assert_eq!(sniper, 1.0);
        assert_eq!(shotgun, 1.0);
        // The faster the fire rate, the softer the punch.
        let lmg = cam_punch_scale("lmg");
        let smg = cam_punch_scale("smg");
        assert!(smg > 0.0 && smg < lmg, "smg {smg} lmg {lmg}");
        assert!(lmg < sniper, "lmg {lmg} sniper {sniper}");
        assert!(smg < shotgun, "smg {smg} shotgun {shotgun}");
        // The scaled full kick stays a real, visible punch when clamped.
        assert!(camera_punch_pitch(smg) > 0.0);
        assert!(camera_punch_pitch(smg) < camera_punch_pitch(sniper));
        // Every catalog weapon row maps to a sane scale in (0, 1].
        for w in weapon_catalog() {
            let s = cam_punch_scale(&w.id);
            assert!(s.is_finite() && s > 0.0 && s <= 1.0, "{} scale {s}", w.id);
        }
    }

    #[test]
    fn loot_vanish_pos_decodes_cm_and_applies_crate_lift() {
        // 2800 cm = 28.0 m, 150 cm = 1.5 m + 0.30 hover lift = 1.8 m.
        let p = loot_vanish_pos([2800, 150, 2800]);
        assert!((p.x - 28.0).abs() < 1e-4, "x {}", p.x);
        assert!((p.y - 1.8).abs() < 1e-4, "y {}", p.y);
        assert!((p.z - 28.0).abs() < 1e-4, "z {}", p.z);
        assert_eq!(
            loot_vanish_pos([0, 0, 0]),
            Vec3::new(0.0, LOOT_VANISH_LIFT_Y, 0.0)
        );
        // Matches the crate hover height documented in loot_visual.rs.
        assert_eq!(LOOT_VANISH_LIFT_Y, crate::loot_visual::LOOT_HOVER_Y);
        // Equals the dequantized anchor plus the lift.
        let pos_cm = [-1234, 567, 8901];
        let anchor = Vec3::new(
            dequantize_cm(pos_cm[0]),
            dequantize_cm(pos_cm[1]),
            dequantize_cm(pos_cm[2]),
        );
        assert_eq!(
            loot_vanish_pos(pos_cm),
            anchor + Vec3::Y * LOOT_VANISH_LIFT_Y
        );
        assert!(loot_vanish_pos([i32::MAX, i32::MIN, 1]).is_finite());
    }

    #[test]
    fn muzzle_smoke_pos_offsets_from_muzzle_along_aim() {
        let origin = Vec3::new(1.0, 2.0, 3.0);
        let casing_off = Vec3::new(0.22, -0.16, 0.0);
        let p = muzzle_smoke_pos(origin, casing_off, Vec3::new(0.0, 0.0, -1.0));
        let expected = Vec3::new(1.22, 1.84, 3.0 - MUZZLE_SMOKE_FORWARD_M);
        assert!(
            (p - expected).length() < 1e-4,
            "got {p:?} expected {expected:?}"
        );

        // Non-unit aim is normalized: (0,-2,0) displaces exactly (0,-F,0).
        let p = muzzle_smoke_pos(origin, casing_off, Vec3::new(0.0, -2.0, 0.0));
        let expected = Vec3::new(1.22, 1.84, 3.0) + Vec3::new(0.0, -MUZZLE_SMOKE_FORWARD_M, 0.0);
        assert!(
            (p - expected).length() < 1e-4,
            "got {p:?} expected {expected:?}"
        );
    }

    #[test]
    fn muzzle_smoke_pos_zero_and_nan_aim_fall_back_to_neg_z() {
        let origin = Vec3::new(1.0, 2.0, 3.0);
        let casing_off = Vec3::new(0.22, -0.16, 0.0);
        let base = origin + casing_off;
        for aim in [
            Vec3::ZERO,
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::splat(f32::INFINITY),
        ] {
            let p = muzzle_smoke_pos(origin, casing_off, aim);
            let disp = p - base;
            assert!(
                (disp - Vec3::new(0.0, 0.0, -MUZZLE_SMOKE_FORWARD_M)).length() < 1e-4,
                "aim {aim:?} disp {disp:?}"
            );
        }
    }

    #[test]
    fn muzzle_smoke_pos_guards_non_finite_vectors_and_is_deterministic() {
        let aim = Vec3::new(0.0, 0.0, -1.0);
        let origin = Vec3::new(f32::NAN, 2.0, 3.0);
        let casing_off = Vec3::new(0.22, f32::NAN, 0.0);
        let p = muzzle_smoke_pos(origin, casing_off, aim);
        assert!(p.is_finite(), "got {p:?}");
        // Both bad vectors contribute zero, leaving only the aim extension.
        let expected = Vec3::new(0.0, 0.0, -MUZZLE_SMOKE_FORWARD_M);
        assert!(
            (p - expected).length() < 1e-4,
            "got {p:?} expected {expected:?}"
        );
        // Infinite components are likewise zeroed out.
        let p_inf = muzzle_smoke_pos(
            Vec3::new(f32::INFINITY, 1.0, 1.0),
            Vec3::new(0.0, f32::NEG_INFINITY, 0.0),
            aim,
        );
        assert!(p_inf.is_finite(), "got {p_inf:?}");
        assert!((p_inf - expected).length() < 1e-4, "got {p_inf:?}");

        // Deterministic: repeated calls give bit-identical results.
        let o = Vec3::new(1.0, 2.0, 3.0);
        let c = Vec3::new(0.22, -0.16, 0.0);
        let a = Vec3::new(0.3, -0.2, -0.9);
        assert_eq!(muzzle_smoke_pos(o, c, a), muzzle_smoke_pos(o, c, a));
    }

    #[test]
    fn landing_dip_scale_threshold_ramp_and_clamp() {
        // Sanity on the constants themselves (max 7 cm, ~154 ms settle).
        assert_eq!(LAND_DIP_MAX_M, 0.07);
        assert_eq!(LAND_DIP_DECAY_PER_S, 6.5);
        assert_eq!(LAND_DIP_MIN_VY, -4.0);
        assert_eq!(LAND_DIP_FULL_VY, -12.0);
        // Non-finite and gentle/upward speeds never dip.
        for &vy in &[
            0.0_f32,
            -3.9,
            2.0,
            10.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(landing_dip_scale(vy), 0.0, "vy {vy}");
        }
        // Exactly at the dust/impact threshold the dip starts at zero.
        assert_eq!(landing_dip_scale(-4.0), 0.0);
        // Halfway between the thresholds (-8 m/s) gives half weight.
        let half = landing_dip_scale(-8.0);
        assert!((half - 0.5).abs() < 1e-5, "-8 m/s gave {half}");
        // Full weight at -12 m/s and clamped for harder falls.
        assert!((landing_dip_scale(-12.0) - 1.0).abs() < 1e-5);
        assert_eq!(landing_dip_scale(-12.0), 1.0);
        assert_eq!(landing_dip_scale(-40.0), 1.0);
        assert_eq!(landing_dip_scale(-1e9), 1.0);
        // Monotonic non-decreasing as prev_vy gets more negative.
        let mut prev = 0.0_f32;
        let mut vy = 6.0_f32;
        while vy >= -40.0 {
            let s = landing_dip_scale(vy);
            assert!(
                s.is_finite() && (0.0..=1.0).contains(&s),
                "vy {vy} gave {s}"
            );
            assert!(s >= prev, "vy {vy} dropped: {s} < {prev}");
            prev = s;
            vy -= 0.25;
        }
        assert_eq!(prev, 1.0);
    }

    #[test]
    fn landing_dip_offset_clamps_and_scales() {
        // Zero, negative, and non-finite weights never move the eye.
        assert_eq!(landing_dip_offset(0.0), 0.0);
        assert_eq!(landing_dip_offset(-0.5), 0.0);
        assert_eq!(landing_dip_offset(-1e30), 0.0);
        assert_eq!(landing_dip_offset(f32::NAN), 0.0);
        assert_eq!(landing_dip_offset(f32::INFINITY), 0.0);
        assert_eq!(landing_dip_offset(f32::NEG_INFINITY), 0.0);
        // Half weight gives half the max drop; full weight and above clamp
        // to the max drop.
        assert_eq!(landing_dip_offset(0.5), LAND_DIP_MAX_M * 0.5);
        assert_eq!(landing_dip_offset(1.0), LAND_DIP_MAX_M);
        assert_eq!(landing_dip_offset(1.5), LAND_DIP_MAX_M);
        assert_eq!(landing_dip_offset(1e30), LAND_DIP_MAX_M);
        // Always finite and within 0..=LAND_DIP_MAX_M.
        for i in 0..=200 {
            let dip = i as f32 / 100.0 - 0.5;
            let off = landing_dip_offset(dip);
            assert!(off.is_finite(), "dip {dip} gave {off}");
            assert!(
                (0.0..=LAND_DIP_MAX_M).contains(&off),
                "dip {dip} gave {off}"
            );
        }
    }

    #[test]
    fn land_dip_decay_linear_rate_and_floor() {
        // One 13 Hz frame (1/13 s) removes exactly half of a full dip.
        let half = land_dip_decay(1.0, 1.0 / 13.0);
        assert!((half - 0.5).abs() < 1e-5, "1/13 s gave {half}");
        // 60 Hz: one frame removes 6.5/60 of a full dip.
        let one = land_dip_decay(1.0, 1.0 / 60.0);
        assert!((one - (1.0 - 6.5 / 60.0)).abs() < 1e-5, "1/60 s gave {one}");
        // Linear in dt, never below zero.
        assert!((land_dip_decay(0.3, 0.02) - 0.17).abs() < 1e-5);
        assert_eq!(land_dip_decay(0.05, 1.0), 0.0);
        assert_eq!(land_dip_decay(1.0, 100.0), 0.0);
        // dt 0 or negative dt leaves the (clamped) dip unchanged.
        assert_eq!(land_dip_decay(0.4, 0.0), 0.4);
        assert_eq!(land_dip_decay(1.0, 0.0), 1.0);
        assert_eq!(land_dip_decay(0.4, -0.0), 0.4);
        assert_eq!(land_dip_decay(0.4, -1.0), 0.4);
        assert_eq!(land_dip_decay(1.0, -0.5), 1.0);
        // NaN dt leaves the clamped dip unchanged.
        assert_eq!(land_dip_decay(0.4, f32::NAN), 0.4);
        assert_eq!(land_dip_decay(1.5, f32::NAN), 1.0);
        // Non-finite dip resets to zero.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(land_dip_decay(bad, 1.0 / 60.0), 0.0, "dip {bad}");
            assert_eq!(land_dip_decay(bad, 0.0), 0.0, "dip {bad} dt 0");
        }
        // Out-of-range finite dip clamps into 0..=1 before decaying.
        assert_eq!(land_dip_decay(1.5, 0.0), 1.0);
        assert!((land_dip_decay(1.5, 1.0 / 13.0) - 0.5).abs() < 1e-5);
        assert_eq!(land_dip_decay(-0.3, 0.0), 0.0);
        assert_eq!(land_dip_decay(-0.3, 0.5), 0.0);
    }

    #[test]
    fn landing_dip_simulation_60hz_settles_to_exact_zero() {
        let dt = 1.0 / 60.0;
        // A hard fall (-20 m/s, past the -12 m/s full-dip speed) sets a
        // full-weight dip at the landing edge.
        let mut dip = landing_dip_scale(-20.0);
        assert_eq!(dip, 1.0);
        // First frame the camera sees the full downward eye offset.
        assert_eq!(landing_dip_offset(dip), LAND_DIP_MAX_M);
        let mut prev = dip;
        for i in 0..60 {
            dip = land_dip_decay(dip, dt);
            assert!(dip.is_finite(), "frame {i} gave {dip}");
            assert!(dip <= prev, "frame {i} rose: {dip} > {prev}");
            assert!((0.0..=1.0).contains(&dip));
            prev = dip;
        }
        // 6.5 /s for 1 s = 6.5 > 1.0, so the dip reaches exactly zero.
        assert_eq!(dip, 0.0);
        assert_eq!(landing_dip_offset(dip), 0.0);
        // And it is already zero inside the ~154 ms settlement window.
        let mut dip = 1.0_f32;
        for _ in 0..10 {
            dip = land_dip_decay(dip, 1.0 / 60.0);
        }
        assert_eq!(dip, 0.0);
        // A gentle step-down (-3 m/s) sets no dip at all.
        assert_eq!(landing_dip_scale(-3.0), 0.0);
        assert_eq!(landing_dip_offset(landing_dip_scale(-3.0)), 0.0);
        // A medium fall (-8 m/s) dips half as far.
        assert_eq!(
            landing_dip_offset(landing_dip_scale(-8.0)),
            LAND_DIP_MAX_M * 0.5
        );
    }

    #[test]
    fn land_dip_recovery_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(land_dip_recovery_scale("rifle"), 1.0);
        assert_eq!(land_dip_recovery_scale(""), 1.0);
        assert_eq!(land_dip_recovery_scale("railgun"), 1.0);
        // Exact per-weapon recovery multipliers.
        let sniper = land_dip_recovery_scale("sniper");
        let shotgun = land_dip_recovery_scale("shotgun");
        let lmg = land_dip_recovery_scale("lmg");
        let smg = land_dip_recovery_scale("smg");
        let rifle = land_dip_recovery_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        // Every multiplier is finite, positive and bounded.
        for s in [
            sniper,
            shotgun,
            lmg,
            smg,
            rifle,
            land_dip_recovery_scale(""),
            land_dip_recovery_scale("railgun"),
        ] {
            assert!(s.is_finite() && s > 0.0, "scale {s}");
            assert!((0.8..=1.3).contains(&s), "scale {s}");
        }
        // Ordering: the SMG recovers quickest, heavy guns slowest.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded scale,
        // and the rifle is exactly the 1.0 baseline.
        for w in weapon_catalog() {
            let s = land_dip_recovery_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} scale {s}", w.id);
            if w.id == "rifle" {
                assert_eq!(s, 1.0, "{} scale {s}", w.id);
            }
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(
                land_dip_recovery_scale(id).to_bits(),
                land_dip_recovery_scale(id).to_bits()
            );
        }
    }

    #[test]
    fn land_dip_decay_for_scales_recovery_and_guards() {
        // Rifle, empty and unknown ids reproduce `land_dip_decay` exactly
        // over every dip/dt sample (including non-finite values).
        for id in ["rifle", "", "railgun"] {
            for dip in [
                0.0_f32,
                0.4,
                1.0,
                1.5,
                -0.5,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                for dt in [
                    0.0_f32,
                    -0.1,
                    f32::NAN,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    1.0 / 60.0,
                    0.05,
                ] {
                    assert_eq!(
                        land_dip_decay_for(dip, dt, id).to_bits(),
                        land_dip_decay(dip, dt).to_bits(),
                        "id {id:?} dip {dip} dt {dt}"
                    );
                }
            }
        }
        // One 60 Hz frame from a full dip: rate is 6.5/s scaled per weapon.
        let dt = 1.0 / 60.0;
        let sniper_one = land_dip_decay_for(1.0, dt, "sniper");
        let expected_sniper = 1.0 - dt * (6.5 * 0.85);
        assert!(
            (sniper_one - expected_sniper).abs() < 1e-6,
            "sniper {sniper_one} vs {expected_sniper}"
        );
        let rifle_one = land_dip_decay_for(1.0, dt, "rifle");
        let expected_rifle = 1.0 - dt * 6.5;
        assert!(
            (rifle_one - expected_rifle).abs() < 1e-6,
            "rifle {rifle_one} vs {expected_rifle}"
        );
        let smg_one = land_dip_decay_for(1.0, dt, "smg");
        let expected_smg = 1.0 - dt * (6.5 * 1.25);
        assert!(
            (smg_one - expected_smg).abs() < 1e-6,
            "smg {smg_one} vs {expected_smg}"
        );
        // From 0.4 at dt = 0.05: sniper 0.12375, rifle 0.075, smg clamps 0.
        let sniper_step = land_dip_decay_for(0.4, 0.05, "sniper");
        let expected_sniper_step = 0.4 - 0.05 * (6.5 * 0.85);
        assert!(
            (sniper_step - expected_sniper_step).abs() < 1e-6,
            "sniper {sniper_step} vs {expected_sniper_step}"
        );
        let rifle_step = land_dip_decay_for(0.4, 0.05, "rifle");
        let expected_rifle_step = 0.4 - 0.05 * 6.5;
        assert!(
            (rifle_step - expected_rifle_step).abs() < 1e-6,
            "rifle {rifle_step} vs {expected_rifle_step}"
        );
        assert_eq!(land_dip_decay_for(0.4, 0.05, "smg"), 0.0);
        // Large dt lands exactly on zero for every id.
        let all_ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        for id in all_ids {
            assert_eq!(land_dip_decay_for(1.0, 10.0, id), 0.0, "id {id:?}");
        }
        // Non-finite dip resets to zero for every id.
        for id in all_ids {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    land_dip_decay_for(bad, 1.0 / 60.0, id),
                    0.0,
                    "id {id:?} dip {bad}"
                );
                assert_eq!(land_dip_decay_for(bad, 0.0, id), 0.0, "id {id:?} dip {bad}");
            }
        }
        // Invalid dt holds the clamped dip for every id.
        for id in all_ids {
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    land_dip_decay_for(0.4, bad_dt, id),
                    0.4,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    land_dip_decay_for(1.5, bad_dt, id),
                    1.0,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    land_dip_decay_for(-0.5, bad_dt, id),
                    0.0,
                    "id {id:?} dt {bad_dt}"
                );
            }
        }
        // 120-frame simulation at 60 Hz: monotone, bounded, settles to exact
        // zero and stays there; replay is bit-for-bit deterministic.
        for id in all_ids {
            let mut dip = 1.0_f32;
            let mut prev = dip;
            let mut replay = 1.0_f32;
            let mut zero_frame = None;
            for frame in 0..120 {
                dip = land_dip_decay_for(dip, dt, id);
                replay = land_dip_decay_for(replay, dt, id);
                assert_eq!(dip.to_bits(), replay.to_bits(), "id {id:?} frame {frame}");
                assert!(dip.is_finite(), "id {id:?} frame {frame} gave {dip}");
                assert!((0.0..=1.0).contains(&dip), "id {id:?} frame {frame} {dip}");
                assert!(dip <= prev, "id {id:?} frame {frame} rose: {dip} > {prev}");
                if zero_frame.is_none() && dip == 0.0 {
                    zero_frame = Some(frame + 1);
                }
                if zero_frame.is_some() {
                    assert_eq!(dip, 0.0, "id {id:?} frame {frame} left zero");
                }
                prev = dip;
            }
            assert_eq!(dip, 0.0, "id {id:?} never settled");
            assert!(zero_frame.is_some(), "id {id:?} never hit zero");
        }
        // Frames to reach exact zero from 1.0 at 60 Hz: SMG quickest, rifle
        // baseline, sniper slowest.
        let frames_to_zero = |id: &str| -> u32 {
            let mut dip = 1.0_f32;
            for frame in 1..=120 {
                dip = land_dip_decay_for(dip, dt, id);
                if dip == 0.0 {
                    return frame;
                }
            }
            panic!("{id} never reached zero");
        };
        let smg_frames = frames_to_zero("smg");
        let rifle_frames = frames_to_zero("rifle");
        let sniper_frames = frames_to_zero("sniper");
        assert!(
            smg_frames < rifle_frames,
            "smg {smg_frames} rifle {rifle_frames}"
        );
        assert!(
            rifle_frames < sniper_frames,
            "rifle {rifle_frames} sniper {sniper_frames}"
        );
        assert_eq!(smg_frames, 8, "smg frames {smg_frames}");
        assert_eq!(rifle_frames, 10, "rifle frames {rifle_frames}");
        assert_eq!(sniper_frames, 11, "sniper frames {sniper_frames}");
        // Deterministic replay of the frame counts.
        assert_eq!(frames_to_zero("smg"), smg_frames);
        assert_eq!(frames_to_zero("rifle"), rifle_frames);
        assert_eq!(frames_to_zero("sniper"), sniper_frames);
    }

    #[test]
    fn viewmodel_landing_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_landing_scale("rifle"), 1.0);
        assert_eq!(viewmodel_landing_scale(""), 1.0);
        assert_eq!(viewmodel_landing_scale("railgun"), 1.0);
        // Exact per-weapon landing-dip multipliers.
        let sniper = viewmodel_landing_scale("sniper");
        let lmg = viewmodel_landing_scale("lmg");
        let shotgun = viewmodel_landing_scale("shotgun");
        let smg = viewmodel_landing_scale("smg");
        let rifle = viewmodel_landing_scale("rifle");
        assert!((sniper - 1.25).abs() < 1e-6, "sniper {sniper}");
        assert!((lmg - 1.15).abs() < 1e-6, "lmg {lmg}");
        assert!((shotgun - 1.1).abs() < 1e-6, "shotgun {shotgun}");
        assert!((smg - 0.85).abs() < 1e-6, "smg {smg}");
        // Ordering: heavier guns dip deeper, the SMG stays lighter.
        assert!(smg < rifle, "smg {smg} rifle {rifle}");
        assert!(rifle < shotgun, "rifle {rifle} shotgun {shotgun}");
        assert!(shotgun < lmg, "shotgun {shotgun} lmg {lmg}");
        assert!(lmg < sniper, "lmg {lmg} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded weight,
        // and the rifle is exactly the 1.0 baseline.
        for w in weapon_catalog() {
            let s = viewmodel_landing_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} scale {s}", w.id);
            if w.id == "rifle" {
                assert_eq!(s, 1.0, "{} scale {s}", w.id);
            }
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(viewmodel_landing_scale(id), viewmodel_landing_scale(id));
        }
    }

    #[test]
    fn viewmodel_landing_offset_scales_extra_dip_and_guards() {
        let max = LAND_DIP_MAX_M;
        // Sanity on the shared constant the guard math assumes.
        assert_eq!(max, 0.07);
        // Rifle, empty and unknown ids add exactly zero at every dip sample.
        for id in ["rifle", "", "railgun"] {
            for dip in [0.0_f32, 0.25, 0.5, 1.0] {
                assert_eq!(
                    viewmodel_landing_offset(dip, id),
                    0.0,
                    "id {id:?} dip {dip}"
                );
            }
        }
        // Sniper: +0.25x the shared camera dip, lmg +0.15x, shotgun +0.10x,
        // smg -0.15x (rides lighter than the camera).
        let sniper_full = viewmodel_landing_offset(1.0, "sniper");
        assert!((sniper_full - max * 0.25).abs() < 1e-6, "{sniper_full}");
        let sniper_half = viewmodel_landing_offset(0.5, "sniper");
        assert!(
            (sniper_half - max * 0.5 * 0.25).abs() < 1e-6,
            "{sniper_half}"
        );
        let lmg_full = viewmodel_landing_offset(1.0, "lmg");
        assert!((lmg_full - max * 0.15).abs() < 1e-6, "{lmg_full}");
        let shotgun_full = viewmodel_landing_offset(1.0, "shotgun");
        assert!((shotgun_full - max * 0.10).abs() < 1e-6, "{shotgun_full}");
        let smg_full = viewmodel_landing_offset(1.0, "smg");
        assert!((smg_full - (-max * 0.15)).abs() < 1e-6, "{smg_full}");
        let smg_half = viewmodel_landing_offset(0.5, "smg");
        assert!((smg_half - (-max * 0.5 * 0.15)).abs() < 1e-6, "{smg_half}");
        // Zero, negative and non-finite dip return exactly 0.0 for every id.
        let all_ids = ["sniper", "lmg", "shotgun", "smg", "rifle", "", "railgun"];
        for id in all_ids {
            for dip in [0.0_f32, -0.2, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    viewmodel_landing_offset(dip, id),
                    0.0,
                    "id {id:?} dip {dip}"
                );
            }
        }
        // Out-of-range positive dip clamps to the dip 1.0 result.
        for id in all_ids {
            let full = viewmodel_landing_offset(1.0, id);
            let over = viewmodel_landing_offset(2.0, id);
            assert!(
                (over - full).abs() < 1e-6,
                "id {id:?} full {full} over {over}"
            );
        }
        // Sweep [0, 1] for the two extremes: finite, bounded by 0.3 * max,
        // equal to landing_dip_offset(dip) * (scale - 1.0), deterministic.
        for (id, scale) in [("sniper", 1.25_f32), ("smg", 0.85_f32)] {
            for i in 0..=100 {
                let dip = i as f32 / 100.0;
                let v = viewmodel_landing_offset(dip, id);
                assert!(v.is_finite(), "{id} dip {dip} gave {v}");
                assert!(v.abs() <= max * 0.3 + 1e-6, "{id} dip {dip} gave {v}");
                assert!(
                    (v - landing_dip_offset(dip) * (scale - 1.0)).abs() < 1e-6,
                    "{id} dip {dip} gave {v}"
                );
                assert_eq!(v, viewmodel_landing_offset(dip, id));
            }
        }
    }

    #[test]
    fn should_auto_reload_truth_table() {
        assert!(should_auto_reload(0, 0.0, true));
        assert!(should_auto_reload(0, -0.1, true));
        assert!(!should_auto_reload(0, 0.2, true));
        assert!(!should_auto_reload(0, 0.0, false));
        assert!(!should_auto_reload(1, 0.0, true));
        assert!(!should_auto_reload(30, 0.0, true));
        assert!(!should_auto_reload(0, f32::NAN, true));
        assert!(!should_auto_reload(0, f32::INFINITY, true));
    }

    #[test]
    fn manual_reload_allowed_guards_truth_table() {
        // Alive with a partially filled magazine and no reload running.
        assert!(manual_reload_allowed(true, 5, 30, 0.0));
        assert!(manual_reload_allowed(true, 5, 30, -0.1));
        // Reload already running or non-finite timer.
        assert!(!manual_reload_allowed(true, 5, 30, 0.5));
        assert!(!manual_reload_allowed(true, 5, 30, f32::NAN));
        // Dead always fails, even with a valid partial magazine.
        assert!(!manual_reload_allowed(false, 5, 30, 0.0));
        assert!(!manual_reload_allowed(false, 0, 30, -1.0));
        // Full or over-full magazine fails.
        assert!(!manual_reload_allowed(true, 30, 30, 0.0));
        assert!(!manual_reload_allowed(true, 31, 30, 0.0));
        // Zero-capacity magazine has nothing to reload.
        assert!(!manual_reload_allowed(true, 0, 0, 0.0));
        // Pure and deterministic: repeated calls agree.
        let a = manual_reload_allowed(true, 5, 30, 0.0);
        let b = manual_reload_allowed(true, 5, 30, 0.0);
        assert_eq!(a, b);
        assert!(a);
    }

    #[test]
    fn manual_reload_dead_guard_blocks_prediction() {
        // Dead player pressing R or gamepad West is suppressed.
        assert!(
            !(reload_input_pressed(true, false, false) && manual_reload_allowed(false, 5, 30, 0.0))
        );
        assert!(
            !(reload_input_pressed(false, true, false) && manual_reload_allowed(false, 5, 30, 0.0))
        );
        // Alive player with either input and a partial magazine may reload.
        assert!(
            reload_input_pressed(true, false, false) && manual_reload_allowed(true, 5, 30, 0.0)
        );
        assert!(
            reload_input_pressed(false, true, false) && manual_reload_allowed(true, 5, 30, 0.0)
        );
        // Alive player with a full magazine cannot reload.
        assert!(
            !(reload_input_pressed(true, false, false) && manual_reload_allowed(true, 30, 30, 0.0))
        );
        // Open menu suppresses the input even when alive.
        assert!(
            !(reload_input_pressed(true, false, true) && manual_reload_allowed(true, 5, 30, 0.0))
        );
        // Reload already running blocks a new manual reload.
        assert!(
            !(reload_input_pressed(true, false, false) && manual_reload_allowed(true, 5, 30, 0.5))
        );
        // Pure and deterministic: repeated evaluations agree.
        let dead =
            reload_input_pressed(true, false, false) && manual_reload_allowed(false, 5, 30, 0.0);
        assert_eq!(
            dead,
            reload_input_pressed(true, false, false) && manual_reload_allowed(false, 5, 30, 0.0)
        );
    }

    #[test]
    fn reloading_after_death_clears_dead_timers_and_guards() {
        // Alive with a valid finite timer keeps the remaining time exactly.
        assert_eq!(reloading_after_death(1.5, true), 1.5);
        assert_eq!(reloading_after_death(0.0, true), 0.0);
        assert_eq!(reloading_after_death(-0.2, true), 0.0);
        assert_eq!(reloading_after_death(1e9, true), 1e9);
        // Dead always clears any in-flight timer to exactly zero.
        assert_eq!(reloading_after_death(1.5, false), 0.0);
        assert_eq!(reloading_after_death(0.0, false), 0.0);
        assert_eq!(reloading_after_death(-0.2, false), 0.0);
        // Non-finite timers clear to zero whether alive or dead.
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(reloading_after_death(t, true), 0.0, "alive {t}");
            assert_eq!(reloading_after_death(t, false), 0.0, "dead {t}");
        }
        // Pure and deterministic: repeated calls are bit-identical.
        for alive in [true, false] {
            let first = reloading_after_death(0.37, alive).to_bits();
            for _ in 0..10 {
                assert_eq!(reloading_after_death(0.37, alive).to_bits(), first);
            }
        }
    }

    #[test]
    fn dead_player_reload_timer_cannot_refill_ammo() {
        // One step of the fixed_tick Timers block with the death-cancel gate.
        fn timers_step(reloading: &mut f32, ammo: &mut u32, alive: bool, mag: u32, dt: f32) {
            *reloading = reloading_after_death(*reloading, alive);
            if *reloading > 0.0 {
                *reloading = (*reloading - dt).max(0.0);
                if *reloading <= 0.0 {
                    *ammo = mag;
                }
            }
        }
        // Dead with an in-flight reload: timer clears on the first tick and
        // the magazine is never refilled, no matter how many ticks elapse.
        let mut reloading = 1.0_f32;
        let mut ammo = 0_u32;
        let mag = 30_u32;
        timers_step(&mut reloading, &mut ammo, false, mag, 0.1);
        assert_eq!(reloading, 0.0);
        assert_eq!(ammo, 0);
        for _ in 0..20 {
            timers_step(&mut reloading, &mut ammo, false, mag, 0.1);
            assert_eq!(reloading, 0.0);
            assert_eq!(ammo, 0);
        }
        // Dead mid-reload before any step: the timer clears immediately.
        assert_eq!(reloading_after_death(1.0, false), 0.0);
        // Alive contrast: the countdown finishes and refills the magazine.
        let mut reloading = 1.0_f32;
        let mut ammo = 0_u32;
        timers_step(&mut reloading, &mut ammo, true, mag, 0.5);
        assert_eq!(reloading, 0.5);
        assert_eq!(ammo, 0);
        timers_step(&mut reloading, &mut ammo, true, mag, 0.5);
        assert_eq!(reloading, 0.0);
        assert_eq!(ammo, 30);
        // Deterministic: rerunning the dead sequence gives identical state.
        let mut reloading = 1.0_f32;
        let mut ammo = 0_u32;
        for _ in 0..20 {
            timers_step(&mut reloading, &mut ammo, false, mag, 0.1);
        }
        assert_eq!(reloading.to_bits(), 0.0_f32.to_bits());
        assert_eq!(ammo, 0);
    }

    #[test]
    fn dry_fire_edge_truth_table() {
        // Empty magazine, idle: click.
        assert!(dry_fire_edge(true, true, true, 0.0, 0.0, 0));
        // Loaded magazine, idle: a real shot, never a dry click.
        assert!(!dry_fire_edge(true, true, true, 0.0, 0.0, 5));
        // Trigger pulled mid-reload with rounds still in the magazine.
        assert!(dry_fire_edge(true, true, true, 0.0, 0.5, 5));
        // Trigger pulled mid-reload on an empty magazine.
        assert!(dry_fire_edge(true, true, true, 0.0, 1.2, 0));
        // No click edge (holding an automatic trigger): silent.
        assert!(!dry_fire_edge(false, true, true, 0.0, 0.0, 0));
        // Camera unlocked (menu open): silent.
        assert!(!dry_fire_edge(true, false, true, 0.0, 0.0, 0));
        // Dead player: silent.
        assert!(!dry_fire_edge(true, true, false, 0.0, 0.0, 0));
        // Cooldown still ticking: silent.
        assert!(!dry_fire_edge(true, true, true, 0.1, 0.0, 0));
        // NaN reloading counts as not reloading: loaded magazine stays silent.
        assert!(!dry_fire_edge(true, true, true, 0.0, f32::NAN, 5));
        // NaN reloading counts as not reloading: empty magazine clicks.
        assert!(dry_fire_edge(true, true, true, 0.0, f32::NAN, 0));
    }

    #[test]
    fn fire_wanted_holds_automatic_on_gamepad() {
        // A fresh edge always wants to fire, automatic or semi-auto, held or not.
        assert!(fire_wanted(true, true, false, false));
        assert!(fire_wanted(true, false, false, false));
        assert!(fire_wanted(true, false, true, true));
        // Semi-auto ignores both holds: no edge means no fire.
        for mouse_held in [false, true] {
            for pad_held in [false, true] {
                assert!(!fire_wanted(false, false, mouse_held, pad_held));
            }
        }
        // Automatic weapons fire while either hold is active (pad RT held is
        // the controller sustained-fire fix; mouse hold is existing behavior).
        assert!(fire_wanted(false, true, false, true));
        assert!(fire_wanted(false, true, true, false));
        assert!(fire_wanted(false, true, true, true));
        assert!(!fire_wanted(false, true, false, false));
        // Determinism: repeated calls agree for every input combination.
        for fire_edge in [false, true] {
            for automatic in [false, true] {
                for mouse_held in [false, true] {
                    for pad_held in [false, true] {
                        let first = fire_wanted(fire_edge, automatic, mouse_held, pad_held);
                        for _ in 0..4 {
                            assert_eq!(
                                fire_wanted(fire_edge, automatic, mouse_held, pad_held),
                                first
                            );
                        }
                    }
                }
            }
        }
        // Runtime-mirroring simulation: hold RT for 4 ticks (cooldown permitting).
        let mut pad_fire_requests = 0;
        let mut pad_prev = false;
        for _ in 0..4 {
            // Trigger held every tick; edge only on the first tick.
            let edge = !pad_prev;
            pad_prev = true;
            if fire_wanted(edge, true, false, true) {
                pad_fire_requests += 1;
            }
        }
        assert_eq!(pad_fire_requests, 4);
        // Same for the existing mouse hold on an automatic weapon.
        let mut mouse_fire_requests = 0;
        let mut mouse_prev = false;
        for _ in 0..4 {
            let edge = !mouse_prev;
            mouse_prev = true;
            if fire_wanted(edge, true, true, false) {
                mouse_fire_requests += 1;
            }
        }
        assert_eq!(mouse_fire_requests, 4);
        // Semi-auto: one shot on the press edge, none while held.
        let mut semi_fire_requests = 0;
        let mut semi_prev = false;
        for _ in 0..4 {
            let edge = !semi_prev;
            semi_prev = true;
            if fire_wanted(edge, false, false, true) {
                semi_fire_requests += 1;
            }
        }
        assert_eq!(semi_fire_requests, 1);
        // Dry-fire stays edge-only: held RT wants fire for an automatic weapon
        // but the edge is false, so an empty/reloading weapon stays silent.
        assert!(fire_wanted(false, true, false, true));
        assert!(!dry_fire_edge(false, true, true, 0.0, 0.0, 0));
    }

    #[test]
    fn reload_transition_edges() {
        assert_eq!(reload_transition(false, 0.0), None);
        assert_eq!(reload_transition(false, 1.6), Some(true));
        assert_eq!(reload_transition(true, 1.6), None);
        assert_eq!(reload_transition(true, 0.0), Some(false));
        assert_eq!(reload_transition(true, -1.0), Some(false));
        assert_eq!(reload_transition(false, f32::NAN), None);
        assert_eq!(reload_transition(true, f32::NAN), Some(false));
    }

    #[test]
    fn reload_audio_transition_suppresses_dead_cues() {
        // Full alive edge table: start, in-progress, idle, end, plus NaN.
        let cases = [
            (false, 0.0, None),
            (false, 1.5, Some(true)),
            (true, 1.5, None),
            (true, 0.0, Some(false)),
            (true, f32::NAN, Some(false)),
            (false, f32::NAN, None),
        ];
        for (was, now, expected_alive) in cases {
            // Alive behavior is exactly reload_transition (parity).
            assert_eq!(
                reload_audio_transition(was, now, true),
                reload_transition(was, now),
                "alive parity was={was} now={now}"
            );
            assert_eq!(
                reload_audio_transition(was, now, true),
                expected_alive,
                "alive edge was={was} now={now}"
            );
            // Dead always suppresses, even edges that would be Some(true/false).
            assert_eq!(
                reload_audio_transition(was, now, false),
                None,
                "dead suppressed was={was} now={now}"
            );
            // Pure and deterministic: repeated evaluations agree.
            let first = reload_audio_transition(was, now, true);
            let first_dead = reload_audio_transition(was, now, false);
            for _ in 0..8 {
                assert_eq!(reload_audio_transition(was, now, true), first);
                assert_eq!(reload_audio_transition(was, now, false), first_dead);
            }
        }
    }

    #[test]
    fn death_cancelled_reload_emits_no_audio_and_resets_was_flag() {
        // In-flight reload when the player dies: the timer clears to 0.0 on
        // the death tick and no ReloadEnd audio cue is emitted.
        let mut was_reloading = true;
        let mut reloading = 1.0_f32;
        let alive = false;
        reloading = reloading_after_death(reloading, alive);
        assert_eq!(reloading, 0.0);
        assert_eq!(
            reload_audio_transition(was_reloading, reloading, alive),
            None
        );
        // was_reloading still tracks the timer unconditionally, so the
        // death-cleared reload does not leave it stale.
        was_reloading = reloading > 0.0;
        assert!(!was_reloading);
        // Respawn alive on the next tick: no phantom ReloadEnd.
        assert_eq!(
            reload_audio_transition(was_reloading, reloading, true),
            None
        );
        // Contrast: an alive cancel (weapon switch / resync) keeps ReloadEnd.
        let alive_was_reloading = true;
        let alive_cancelled_timer = 0.0_f32;
        assert_eq!(
            reload_audio_transition(alive_was_reloading, alive_cancelled_timer, true),
            Some(false)
        );
        // Contrast: alive natural completion (countdown hits 0.0) emits it too.
        let natural_completion = 0.0_f32;
        assert_eq!(
            reload_audio_transition(true, natural_completion, true),
            Some(false)
        );
        // Contrast: a stale alive-to-dead edge is suppressed too.
        assert_eq!(reload_audio_transition(false, 1.0, false), None);
    }

    #[test]
    fn wheel_notches_line_and_pixel_units() {
        // Line-unit mice: one notch is +/-1.0; rounded to nearest notch.
        assert_eq!(wheel_notches(1.0, true), 1);
        assert_eq!(wheel_notches(-1.0, true), -1);
        assert_eq!(wheel_notches(2.6, true), 3);
        assert_eq!(wheel_notches(-2.4, true), -2);
        assert_eq!(wheel_notches(0.0, true), 0);
        // Non-finite input is ignored.
        assert_eq!(wheel_notches(f32::NAN, true), 0);
        assert_eq!(wheel_notches(f32::INFINITY, true), 0);
        assert_eq!(wheel_notches(f32::NEG_INFINITY, true), 0);
        // Pixel-unit scroll (touchpad / precision wheel): 40 px per notch,
        // truncated toward zero so small trackpad jitter does not cycle.
        assert_eq!(wheel_notches(40.0, false), 1);
        assert_eq!(wheel_notches(-80.0, false), -2);
        assert_eq!(wheel_notches(10.0, false), 0);
        assert_eq!(wheel_notches(-39.0, false), 0);
        assert_eq!(wheel_notches(f32::NAN, false), 0);
        assert_eq!(wheel_notches(f32::INFINITY, false), 0);
        // The documented pixels-per-notch threshold is consistent with
        // the pixel cases above.
        assert_eq!(WHEEL_PIXELS_PER_NOTCH, 40.0);
    }

    #[test]
    fn gamepad_look_allowed_requires_lock_and_hidden_menu() {
        assert!(gamepad_look_allowed(true, true));
        assert!(!gamepad_look_allowed(true, false));
        assert!(!gamepad_look_allowed(false, true));
        assert!(!gamepad_look_allowed(false, false));
    }

    #[test]
    fn pointer_capture_requested_truth_table_and_guards() {
        let trigger_cases = [
            (false, false, false),
            (true, false, false),
            (false, true, false),
            (false, false, true),
            (true, true, false),
            (true, false, true),
            (false, true, true),
            (true, true, true),
        ];
        // Menus never capture, regardless of any trigger combination.
        for (mouse, entered, confirm) in trigger_cases {
            assert!(!pointer_capture_requested(
                false, false, mouse, entered, confirm
            ));
            assert!(!pointer_capture_requested(
                false, true, mouse, entered, confirm
            ));
        }
        // An already-locked cursor is never re-captured.
        for (mouse, entered, confirm) in trigger_cases {
            assert!(!pointer_capture_requested(
                true, true, mouse, entered, confirm
            ));
        }
        // Hidden menu, unlocked cursor: each trigger alone requests capture,
        // and no trigger does not.
        assert!(!pointer_capture_requested(true, false, false, false, false));
        assert!(pointer_capture_requested(true, false, true, false, false));
        assert!(pointer_capture_requested(true, false, false, true, false));
        assert!(pointer_capture_requested(true, false, false, false, true));
        assert!(pointer_capture_requested(true, false, true, false, true));
        assert!(pointer_capture_requested(true, false, true, true, true));
        // Pure and deterministic: repeated calls agree.
        let first = pointer_capture_requested(true, false, true, false, false);
        assert_eq!(
            first,
            pointer_capture_requested(true, false, true, false, false)
        );
    }

    #[test]
    fn pointer_capture_south_recapture_only_in_gameplay() {
        // South/A recaptures in gameplay after Escape freed the cursor.
        assert!(pointer_capture_requested(true, false, false, false, true));
        // Already locked: no-op.
        assert!(!pointer_capture_requested(true, true, false, false, true));
        // Menus never capture; South/A there is menu confirm.
        assert!(!pointer_capture_requested(false, false, false, false, true));
        // Entering gameplay with a controller connected captures once.
        assert!(pointer_capture_requested(true, false, false, true, false));
        // No trigger (e.g. after Escape with only a stick held) stays free.
        assert!(!pointer_capture_requested(true, false, false, false, false));
        // Composed frame sequence: transition in, Escape unlock, hold, South.
        let mut locked = false;
        let mut menu_was_hidden = false;
        let menu_hidden = true;
        let entered_gameplay_with_pad = menu_hidden && !menu_was_hidden;
        menu_was_hidden = menu_hidden;
        assert!(pointer_capture_requested(
            menu_hidden,
            locked,
            false,
            entered_gameplay_with_pad,
            false,
        ));
        locked = true;
        // While already locked, even a South/A edge is a no-op.
        let entered_gameplay_with_pad = menu_hidden && !menu_was_hidden;
        assert!(!pointer_capture_requested(
            menu_hidden,
            locked,
            false,
            entered_gameplay_with_pad,
            true,
        ));
        // Escape frees the cursor; a held stick alone does not relock.
        locked = false;
        let entered_gameplay_with_pad = menu_hidden && !menu_was_hidden;
        assert!(!pointer_capture_requested(
            menu_hidden,
            locked,
            false,
            entered_gameplay_with_pad,
            false,
        ));
        // South/A confirm edge recaptures.
        assert!(pointer_capture_requested(
            menu_hidden,
            locked,
            false,
            entered_gameplay_with_pad,
            true,
        ));
    }

    #[test]
    fn gamepad_look_delta_guards_signs_and_when_allowed() {
        let speed = GAMEPAD_LOOK_RAD_PER_S;
        assert!((speed - 2.4).abs() < 1e-6);
        let close =
            |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
        // Full right stick looks right: yaw decreases.
        assert!(close(gamepad_look_delta(1.0, 0.0, 0.5, true), (-1.2, 0.0)));
        assert!(close(gamepad_look_delta(-1.0, 0.0, 0.5, true), (1.2, 0.0)));
        // Full up stick looks up: pitch increases.
        assert!(close(gamepad_look_delta(0.0, 1.0, 0.5, true), (0.0, 1.2)));
        assert!(close(
            gamepad_look_delta(0.0, -0.5, 0.25, true),
            (0.0, -0.3)
        ));
        assert!(close(
            gamepad_look_delta(0.5, 0.5, 0.1, true),
            (-0.12, 0.12)
        ));
        // Disabled (menu open or cursor unlocked): always exactly zero.
        assert_eq!(gamepad_look_delta(1.0, 1.0, 0.5, false), (0.0, 0.0));
        // Zero stick leaves the camera untouched.
        assert_eq!(gamepad_look_delta(0.0, 0.0, 0.5, true), (0.0, 0.0));
        // Non-positive frame time is ignored.
        assert_eq!(gamepad_look_delta(1.0, 1.0, 0.0, true), (0.0, 0.0));
        assert_eq!(gamepad_look_delta(1.0, 1.0, -0.1, true), (0.0, 0.0));
        // Non-finite axes or dt are ignored on every component.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(gamepad_look_delta(bad, 0.5, 0.016, true), (0.0, 0.0));
            assert_eq!(gamepad_look_delta(0.5, bad, 0.016, true), (0.0, 0.0));
            assert_eq!(gamepad_look_delta(0.5, -0.5, bad, true), (0.0, 0.0));
        }
        // Sweep across the full stick range at 60 Hz: finite and bounded.
        let dt = 0.016;
        let bound = speed * dt + 1e-6;
        for i in 0..=100 {
            let t = i as f32 / 100.0;
            for rx in [-t, t] {
                for ry in [-t, t] {
                    let (dyaw, dpitch) = gamepad_look_delta(rx, ry, dt, true);
                    assert!(dyaw.is_finite() && dpitch.is_finite());
                    assert!(dyaw >= -bound && dyaw <= bound);
                    assert!(dpitch >= -bound && dpitch <= bound);
                }
            }
        }
        // Pure and deterministic: repeated calls are bit-identical.
        let a = gamepad_look_delta(0.37, -0.42, 0.016, true);
        let b = gamepad_look_delta(0.37, -0.42, 0.016, true);
        assert_eq!(a.0.to_bits(), b.0.to_bits());
        assert_eq!(a.1.to_bits(), b.1.to_bits());
    }

    #[test]
    fn gamepad_action_helpers_combine_key_and_pad_edges() {
        // Manual reload: either keyboard R or gamepad West while no menu is up.
        assert!(!reload_input_pressed(false, false, false));
        assert!(reload_input_pressed(true, false, false));
        assert!(reload_input_pressed(false, true, false));
        assert!(reload_input_pressed(true, true, false));
        // An open menu suppresses both sources for every combination.
        assert!(!reload_input_pressed(true, false, true));
        assert!(!reload_input_pressed(false, true, true));
        assert!(!reload_input_pressed(true, true, true));
        assert!(!reload_input_pressed(false, false, true));
        // Loot pickup: either keyboard E or gamepad North (caller gates).
        assert!(!interact_input_pressed(false, false));
        assert!(interact_input_pressed(true, false));
        assert!(interact_input_pressed(false, true));
        assert!(interact_input_pressed(true, true));
        // Pure and deterministic: repeated calls agree.
        let reload = reload_input_pressed(true, false, false);
        let interact = interact_input_pressed(false, true);
        assert_eq!(reload, reload_input_pressed(true, false, false));
        assert_eq!(interact, interact_input_pressed(false, true));
    }

    #[test]
    fn gamepad_weapon_cycle_steps_direction_and_cancel() {
        assert_eq!(gamepad_weapon_cycle_steps(false, false), 0);
        assert_eq!(gamepad_weapon_cycle_steps(true, false), -1);
        assert_eq!(gamepad_weapon_cycle_steps(false, true), 1);
        // Both D-pad edges in one tick cancel out.
        assert_eq!(gamepad_weapon_cycle_steps(true, true), 0);
        // Direction signs: left = previous, right = next.
        assert_eq!(gamepad_weapon_cycle_steps(true, false).signum(), -1);
        assert_eq!(gamepad_weapon_cycle_steps(false, true).signum(), 1);
        // Steps feed straight into existing wrapping slot cycling.
        let len = 3usize;
        let prev = gamepad_weapon_cycle_steps(true, false);
        let next = gamepad_weapon_cycle_steps(false, true);
        assert_eq!(cycle_weapon_index(len, 0, prev), Some(2));
        assert_eq!(cycle_weapon_index(len, 2, next), Some(0));
        assert_eq!(cycle_weapon_index(len, 1, next), Some(2));
        assert_eq!(cycle_weapon_index(len, 1, prev), Some(0));
    }

    #[test]
    fn cycle_weapon_index_steps_and_wraps() {
        // Forward (+1): 0 -> 1 -> 2 -> wraps to 0.
        assert_eq!(cycle_weapon_index(3, 0, 1), Some(1));
        assert_eq!(cycle_weapon_index(3, 1, 1), Some(2));
        assert_eq!(cycle_weapon_index(3, 2, 1), Some(0));
        // Backward (-1): 1 -> 0, 0 wraps to 2.
        assert_eq!(cycle_weapon_index(3, 0, -1), Some(2));
        assert_eq!(cycle_weapon_index(3, 1, -1), Some(0));
        assert_eq!(cycle_weapon_index(3, 2, -1), Some(1));
        // Magnitude is ignored: every non-zero dir is exactly one slot.
        assert_eq!(cycle_weapon_index(3, 0, 5), Some(1));
        assert_eq!(cycle_weapon_index(3, 0, -7), Some(2));
        assert_eq!(cycle_weapon_index(3, 1, 8), Some(2));
        assert_eq!(cycle_weapon_index(3, 1, -8), Some(0));
        // Two slots wrap both ways.
        assert_eq!(cycle_weapon_index(2, 0, 1), Some(1));
        assert_eq!(cycle_weapon_index(2, 1, 1), Some(0));
        assert_eq!(cycle_weapon_index(2, 0, -1), Some(1));
        // Nothing to cycle: single slot, empty list, out-of-range cur, dir 0.
        assert_eq!(cycle_weapon_index(1, 0, 1), None);
        assert_eq!(cycle_weapon_index(1, 0, -1), None);
        assert_eq!(cycle_weapon_index(0, 0, 1), None);
        assert_eq!(cycle_weapon_index(0, 0, -1), None);
        assert_eq!(cycle_weapon_index(3, 3, 1), None);
        assert_eq!(cycle_weapon_index(3, 3, -1), None);
        assert_eq!(cycle_weapon_index(3, 1, 0), None);
        assert_eq!(cycle_weapon_index(3, 0, 0), None);
    }

    #[test]
    fn idle_sway_zero_at_t0_and_full_movement() {
        // Rest pose at the origin of the breathing cycle.
        assert_eq!(idle_sway(0.0, 0.0), (0.0, 0.0));
        // Exactly zero at full sprint movement and above.
        assert_eq!(idle_sway(2.5, 1.0), (0.0, 0.0));
        assert_eq!(idle_sway(2.5, 99.0), (0.0, 0.0));
        // Non-finite movement is treated as fully moving (no extra sway).
        assert_eq!(idle_sway(2.5, f32::NAN), (0.0, 0.0));
        // Non-finite time never produces sway or NaN.
        assert_eq!(idle_sway(f32::NAN, 0.0), (0.0, 0.0));
        assert_eq!(idle_sway(f32::INFINITY, 0.0), (0.0, 0.0));
        assert_eq!(idle_sway(f32::NEG_INFINITY, 0.0), (0.0, 0.0));
    }

    #[test]
    fn idle_sway_bounded_and_scales_with_movement() {
        let max_right = IDLE_SWAY_AMP_M;
        let max_up = IDLE_SWAY_AMP_M * IDLE_SWAY_UP_FACTOR;
        let mut peak_right = 0.0_f32;
        let mut peak_up = 0.0_f32;
        // Sweep 200 samples (~10 s of standing still).
        for i in 0..200 {
            let t = i as f32 * 0.05;
            let (r, u) = idle_sway(t, 0.0);
            assert!(r.is_finite() && u.is_finite(), "t {t} gave ({r}, {u})");
            assert!(r.abs() <= max_right + 1e-6, "t {t} right {r}");
            assert!(u.abs() <= max_up + 1e-6, "t {t} up {u}");
            peak_right = peak_right.max(r.abs());
            peak_up = peak_up.max(u.abs());
        }
        // Real motion on both axes, not a near-zero no-op.
        assert!(peak_right > 0.5 * max_right, "peak right {peak_right}");
        assert!(peak_up > 0.5 * max_up, "peak up {peak_up}");
        // Linear fade: half movement is exactly half the idle amplitude.
        let t = 0.8_f32;
        let (r0, u0) = idle_sway(t, 0.0);
        let (rh, uh) = idle_sway(t, 0.5);
        assert!((rh - r0 * 0.5).abs() < 1e-6, "right half {rh} vs {r0}");
        assert!((uh - u0 * 0.5).abs() < 1e-6, "up half {uh} vs {u0}");
        // Negative movement clamps to the standing-still sway.
        assert_eq!(idle_sway(t, -3.0), (r0, u0));
        // Deterministic.
        assert_eq!(idle_sway(t, 0.0), (r0, u0));
    }

    #[test]
    fn viewmodel_idle_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_idle_scale("rifle"), 1.0);
        assert_eq!(viewmodel_idle_scale(""), 1.0);
        assert_eq!(viewmodel_idle_scale("plasma-launcher"), 1.0);
        // Exact per-weapon multipliers.
        let sniper = viewmodel_idle_scale("sniper");
        let lmg = viewmodel_idle_scale("lmg");
        let shotgun = viewmodel_idle_scale("shotgun");
        let smg = viewmodel_idle_scale("smg");
        assert!((sniper - 0.75).abs() < 1e-6, "sniper {sniper}");
        assert!((lmg - 0.85).abs() < 1e-6, "lmg {lmg}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((smg - 1.15).abs() < 1e-6, "smg {smg}");
        // Ordering: heavier guns sway the weapon less, the SMG more.
        let rifle = viewmodel_idle_scale("rifle");
        assert!(sniper < lmg, "sniper {sniper} lmg {lmg}");
        assert!(lmg < shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun < rifle, "shotgun {shotgun} rifle {rifle}");
        assert!(rifle < smg, "rifle {rifle} smg {smg}");
        // Every catalog weapon maps to a finite, positive, bounded weight.
        for w in weapon_catalog() {
            let s = viewmodel_idle_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.5..=1.5).contains(&s), "{} scale {s}", w.id);
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(viewmodel_idle_scale(id), viewmodel_idle_scale(id));
        }
    }

    #[test]
    fn viewmodel_idle_sway_scales_amplitude_per_weapon() {
        // Each weapon scales idle_sway(t, m) componentwise by its multiplier.
        for (t, moving) in [(1.0_f32, 0.0_f32), (2.5, 0.25), (5.0, 0.5)] {
            let (base_r, base_u) = idle_sway(t, moving);
            for w in weapon_catalog() {
                let scale = viewmodel_idle_scale(&w.id);
                let (r, u) = viewmodel_idle_sway(t, moving, &w.id);
                assert!(
                    (r - base_r * scale).abs() < 1e-6,
                    "{} right {r} vs {}",
                    w.id,
                    base_r * scale
                );
                assert!(
                    (u - base_u * scale).abs() < 1e-6,
                    "{} up {u} vs {}",
                    w.id,
                    base_u * scale
                );
                // Rifle is the unscaled baseline.
                if w.id == "rifle" {
                    assert!((r - base_r).abs() < 1e-6);
                    assert!((u - base_u).abs() < 1e-6);
                }
            }
        }
        // Exactly zero at t == 0 for every catalog weapon.
        for w in weapon_catalog() {
            assert_eq!(viewmodel_idle_sway(0.0, 0.0, &w.id), (0.0, 0.0), "{}", w.id);
            // Exactly zero at full movement and above.
            assert_eq!(viewmodel_idle_sway(2.5, 1.0, &w.id), (0.0, 0.0), "{}", w.id);
            assert_eq!(viewmodel_idle_sway(2.5, 2.0, &w.id), (0.0, 0.0), "{}", w.id);
            // Non-finite time or movement never produces sway or NaN.
            for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    viewmodel_idle_sway(bad_t, 0.0, &w.id),
                    (0.0, 0.0),
                    "{} t {bad_t}",
                    w.id
                );
            }
            for bad_m in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    viewmodel_idle_sway(2.5, bad_m, &w.id),
                    (0.0, 0.0),
                    "{} m {bad_m}",
                    w.id
                );
            }
        }
        // At a non-zero sway sample the sniper is smaller than the SMG by
        // exactly 0.75 / 1.15 on both axes.
        let t = 0.8_f32;
        let (base_r, base_u) = idle_sway(t, 0.0);
        assert!(base_r.abs() > 1e-6 && base_u.abs() > 1e-6, "sample at {t}");
        let (sr, su) = viewmodel_idle_sway(t, 0.0, "sniper");
        let (mr, mu) = viewmodel_idle_sway(t, 0.0, "smg");
        let ratio = 0.75_f32 / 1.15_f32;
        assert!((sr / mr - ratio).abs() < 1e-4, "right ratio {}", sr / mr);
        assert!((su / mu - ratio).abs() < 1e-4, "up ratio {}", su / mu);
        assert!(sr.abs() < mr.abs(), "sniper {sr} smg {mr}");
        assert!(su.abs() < mu.abs(), "sniper {su} smg {mu}");
        // Sweep 200 standing-still samples for both extremes: finite, bounded
        // by the largest possible idle multiplier (1.5), deterministic.
        let max_right = IDLE_SWAY_AMP_M * 1.5 + 1e-6;
        let max_up = IDLE_SWAY_AMP_M * IDLE_SWAY_UP_FACTOR * 1.5 + 1e-6;
        for id in ["sniper", "smg"] {
            for i in 0..200 {
                let t = i as f32 * 0.037;
                let (r, u) = viewmodel_idle_sway(t, 0.0, id);
                assert!(r.is_finite() && u.is_finite(), "{id} t {t} ({r}, {u})");
                assert!(r.abs() <= max_right, "{id} t {t} right {r}");
                assert!(u.abs() <= max_up, "{id} t {t} up {u}");
                assert_eq!(
                    viewmodel_idle_sway(t, 0.0, id),
                    (r, u),
                    "{id} t {t} nondeterministic"
                );
            }
        }
    }

    #[test]
    fn viewmodel_idle_rate_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_idle_rate_scale("rifle"), 1.0);
        assert_eq!(viewmodel_idle_rate_scale(""), 1.0);
        assert_eq!(viewmodel_idle_rate_scale("railgun"), 1.0);
        // Exact per-weapon tempo multipliers.
        let sniper = viewmodel_idle_rate_scale("sniper");
        let shotgun = viewmodel_idle_rate_scale("shotgun");
        let lmg = viewmodel_idle_rate_scale("lmg");
        let smg = viewmodel_idle_rate_scale("smg");
        let rifle = viewmodel_idle_rate_scale("rifle");
        assert!((sniper - 0.8).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.85).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.9).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.3).abs() < 1e-6, "smg {smg}");
        // Ordering: heavier guns breathe slower, the SMG quicker.
        assert!(sniper < shotgun, "sniper {sniper} shotgun {shotgun}");
        assert!(shotgun < lmg, "shotgun {shotgun} lmg {lmg}");
        assert!(lmg < rifle, "lmg {lmg} rifle {rifle}");
        assert!(rifle < smg, "rifle {rifle} smg {smg}");
        // Every catalog weapon maps to a finite, positive, bounded weight.
        for w in weapon_catalog() {
            let s = viewmodel_idle_rate_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} rate {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} rate {s}", w.id);
        }
        assert_eq!(viewmodel_idle_rate_scale("rifle"), 1.0);
        // Deterministic: repeated calls return bit-identical values.
        for id in [
            "sniper", "shotgun", "lmg", "smg", "rifle", "railgun", "", "unknown",
        ] {
            let s = viewmodel_idle_rate_scale(id);
            assert!(s.is_finite() && s > 0.0, "{id} rate {s}");
            assert!((0.8..=1.3).contains(&s), "{id} rate {s}");
            assert_eq!(s.to_bits(), viewmodel_idle_rate_scale(id).to_bits());
        }
    }

    #[test]
    fn viewmodel_idle_sway_for_scales_rate_and_guards() {
        // Baseline ids are bit-identical to the base-amplitude helper.
        let t_samples = [
            0.0_f32,
            0.3,
            1.7,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ];
        let moving_samples = [0.0_f32, 0.5, 1.0, -1.0, 2.0, f32::NAN];
        for id in ["rifle", "", "railgun"] {
            for &t in &t_samples {
                for &m in &moving_samples {
                    let for_sway = viewmodel_idle_sway_for(t, m, id);
                    let base = viewmodel_idle_sway(t, m, id);
                    assert_eq!(for_sway.0.to_bits(), base.0.to_bits(), "{id} t {t} m {m}");
                    assert_eq!(for_sway.1.to_bits(), base.1.to_bits(), "{id} t {t} m {m}");
                }
            }
        }
        // Non-baseline ids evaluate at t * rate, then scale amplitude.
        let (sniper_r, sniper_u) = viewmodel_idle_sway_for(1.0, 0.0, "sniper");
        let sniper_scale = viewmodel_idle_scale("sniper");
        let expect_sniper_r =
            (1.0_f32 * 0.8_f32 * IDLE_SWAY_RATE_X).sin() * IDLE_SWAY_AMP_M * sniper_scale;
        let expect_sniper_u = (1.0_f32 * 0.8_f32 * IDLE_SWAY_RATE_Y).sin()
            * IDLE_SWAY_AMP_M
            * IDLE_SWAY_UP_FACTOR
            * sniper_scale;
        assert!(
            (sniper_r - expect_sniper_r).abs() < 1e-9,
            "sniper right {sniper_r} vs {expect_sniper_r}"
        );
        assert!(
            (sniper_u - expect_sniper_u).abs() < 1e-9,
            "sniper up {sniper_u} vs {expect_sniper_u}"
        );
        let (smg_r, smg_u) = viewmodel_idle_sway_for(1.0, 0.0, "smg");
        let smg_scale = viewmodel_idle_scale("smg");
        let expect_smg_r =
            (1.0_f32 * 1.3_f32 * IDLE_SWAY_RATE_X).sin() * IDLE_SWAY_AMP_M * smg_scale;
        let expect_smg_u = (1.0_f32 * 1.3_f32 * IDLE_SWAY_RATE_Y).sin()
            * IDLE_SWAY_AMP_M
            * IDLE_SWAY_UP_FACTOR
            * smg_scale;
        assert!(
            (smg_r - expect_smg_r).abs() < 1e-9,
            "smg right {smg_r} vs {expect_smg_r}"
        );
        assert!(
            (smg_u - expect_smg_u).abs() < 1e-9,
            "smg up {smg_u} vs {expect_smg_u}"
        );
        // Equivalence to idle_sway(t * rate, m) times the amplitude scale.
        for id in ["sniper", "shotgun", "lmg", "smg"] {
            let rate = viewmodel_idle_rate_scale(id);
            let scale = viewmodel_idle_scale(id);
            for t in [0.1_f32, 0.7, 2.3] {
                for moving in [0.0_f32, 0.4] {
                    let (r, u) = viewmodel_idle_sway_for(t, moving, id);
                    let (base_r, base_u) = idle_sway(t * rate, moving);
                    assert!(
                        (r - base_r * scale).abs() < 1e-9,
                        "{id} t {t} m {moving} right"
                    );
                    assert!(
                        (u - base_u * scale).abs() < 1e-9,
                        "{id} t {t} m {moving} up"
                    );
                }
            }
        }
        // Guards hold for every id.
        let all_ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        for id in all_ids {
            assert_eq!(viewmodel_idle_sway_for(0.0, 0.0, id), (0.0, 0.0), "{id} t0");
            assert_eq!(viewmodel_idle_sway_for(2.5, 1.0, id), (0.0, 0.0), "{id} m1");
            assert_eq!(viewmodel_idle_sway_for(2.5, 2.0, id), (0.0, 0.0), "{id} m2");
            assert_eq!(
                viewmodel_idle_sway_for(2.5, f32::NAN, id),
                (0.0, 0.0),
                "{id} nan m"
            );
            for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    viewmodel_idle_sway_for(bad_t, 0.0, id),
                    (0.0, 0.0),
                    "{id} t {bad_t}"
                );
            }
        }
        // Bounds and determinism across a 200-sample sweep per id.
        for id in all_ids {
            let scale = viewmodel_idle_scale(id);
            let max_right = IDLE_SWAY_AMP_M * scale + 1e-9;
            let max_up = IDLE_SWAY_AMP_M * IDLE_SWAY_UP_FACTOR * scale + 1e-9;
            for i in 0..200 {
                let t = i as f32 * 0.3;
                let (r, u) = viewmodel_idle_sway_for(t, 0.0, id);
                assert!(r.is_finite() && u.is_finite(), "{id} t {t} ({r}, {u})");
                assert!(r.abs() <= max_right, "{id} t {t} right {r}");
                assert!(u.abs() <= max_up, "{id} t {t} up {u}");
                assert_eq!(
                    viewmodel_idle_sway_for(t, 0.0, id),
                    (r, u),
                    "{id} t {t} nondeterministic"
                );
            }
        }
        // Per-axis periodicity: each axis repeats at its scaled period.
        let tau = std::f32::consts::TAU;
        for id in ["sniper", "rifle", "smg"] {
            let rate = viewmodel_idle_rate_scale(id);
            let t = 0.05_f32;
            let (r0, u0) = viewmodel_idle_sway_for(t, 0.0, id);
            let (r1, _) = viewmodel_idle_sway_for(t + tau / (IDLE_SWAY_RATE_X * rate), 0.0, id);
            let (_, u1) = viewmodel_idle_sway_for(t + tau / (IDLE_SWAY_RATE_Y * rate), 0.0, id);
            assert!((r1 - r0).abs() < 1e-5, "{id} right period {r1} vs {r0}");
            assert!((u1 - u0).abs() < 1e-5, "{id} up period {u1} vs {u0}");
        }
    }

    #[test]
    fn idle_sway_weight_eased_settles_smoothly() {
        let amp = IDLE_SWAY_AMP_M;
        let up_factor = IDLE_SWAY_UP_FACTOR;
        // Non-finite movement is treated as fully moving, matching legacy.
        for bad in [f32::NEG_INFINITY, f32::INFINITY, f32::NAN] {
            assert_eq!(idle_sway_weight_eased(bad), 0.0, "bad m {bad}");
        }
        // Standstill (and below) holds the full amplitude.
        for &m in &[0.0_f32, -3.0] {
            assert_eq!(idle_sway_weight_eased(m), 1.0, "m {m}");
        }
        // Cubic smoothstep of the remaining standstill fraction.
        let quarter = idle_sway_weight_eased(0.25);
        assert!((quarter - 0.84375).abs() < 1e-6, "m 0.25 -> {quarter}");
        let half = idle_sway_weight_eased(0.5);
        assert!((half - 0.5).abs() < 1e-6, "m 0.5 -> {half}");
        let three_q = idle_sway_weight_eased(0.75);
        assert!((three_q - 0.15625).abs() < 1e-6, "m 0.75 -> {three_q}");
        // Full sprint movement (and above) fades to exactly zero.
        for &m in &[1.0_f32, 2.0, 99.0] {
            assert_eq!(idle_sway_weight_eased(m), 0.0, "m {m}");
        }
        // Holds stronger near standstill, fades out sooner near sprint.
        let near_rest = idle_sway_weight_eased(0.01);
        assert!(
            (0.999..=1.0 + 1e-5).contains(&near_rest),
            "near rest {near_rest}"
        );
        let near_sprint = idle_sway_weight_eased(0.99);
        assert!(
            (0.0..=1e-3).contains(&near_sprint),
            "near sprint {near_sprint}"
        );
        // Zero slope at both endpoints: the drop near either end is far
        // smaller than the linear fade would give.
        assert!(idle_sway_weight_eased(0.001) > 1.0 - 1e-5, "slope at rest");
        assert!(idle_sway_weight_eased(0.999) < 1e-5, "slope at sprint");
        // Monotone bounded sweep.
        let mut prev = 1.0_f32;
        for i in 0..=100 {
            let m = i as f32 / 99.0;
            let v = idle_sway_weight_eased(m);
            assert!(v.is_finite(), "m {m} v {v}");
            assert!((-1e-5..=1.0 + 1e-5).contains(&v), "m {m} v {v}");
            assert!(v <= prev + 1e-5, "m {m} v {v} prev {prev}");
            prev = v;
        }
        // Deterministic.
        assert_eq!(
            idle_sway_weight_eased(0.37).to_bits(),
            idle_sway_weight_eased(0.37).to_bits()
        );

        // Eased sway core: guards, smoothstep scaling, bounds and determinism.
        let t = 0.73_f32;
        for bad_t in [f32::NEG_INFINITY, f32::INFINITY, f32::NAN] {
            assert_eq!(idle_sway_eased(bad_t, 0.0), (0.0, 0.0), "t {bad_t}");
        }
        assert_eq!(idle_sway_eased(0.0, 0.0), (0.0, 0.0), "t 0");
        for &m in &[1.0_f32, 2.0] {
            assert_eq!(idle_sway_eased(t, m), (0.0, 0.0), "m {m}");
        }
        for bad_m in [f32::NEG_INFINITY, f32::INFINITY, f32::NAN] {
            assert_eq!(idle_sway_eased(t, bad_m), (0.0, 0.0), "m {bad_m}");
        }
        let base = idle_sway(t, 0.0);
        let (qr, qu) = idle_sway_eased(t, 0.25);
        assert!(
            (qr - base.0 * 0.84375).abs() < 1e-6,
            "quarter right {qr} vs {}",
            base.0
        );
        assert!(
            (qu - base.1 * 0.84375).abs() < 1e-6,
            "quarter up {qu} vs {}",
            base.1
        );
        let (tr, tu) = idle_sway_eased(t, 0.75);
        assert!(
            (tr - base.0 * 0.15625).abs() < 1e-6,
            "three-quarter right {tr} vs {}",
            base.0
        );
        assert!(
            (tu - base.1 * 0.15625).abs() < 1e-6,
            "three-quarter up {tu} vs {}",
            base.1
        );
        let legacy_mid = idle_sway(t, 0.5);
        let eased_mid = idle_sway_eased(t, 0.5);
        assert!(
            (eased_mid.0 - legacy_mid.0).abs() < 1e-6 && (eased_mid.1 - legacy_mid.1).abs() < 1e-6,
            "midpoint mismatch"
        );
        for i in 0..200 {
            let ts = i as f32 * 0.05;
            for m in [0.0_f32, 0.25, 0.5, 0.75] {
                let (r, u) = idle_sway_eased(ts, m);
                assert!(r.is_finite() && u.is_finite(), "t {ts} m {m}");
                assert!(r.abs() <= amp + 1e-6, "t {ts} m {m} right {r}");
                assert!(u.abs() <= amp * up_factor + 1e-6, "t {ts} m {m} up {u}");
            }
        }
        let (ar, au) = idle_sway_eased(0.73, 0.3);
        let (br, bu) = idle_sway_eased(0.73, 0.3);
        assert_eq!(ar.to_bits(), br.to_bits());
        assert_eq!(au.to_bits(), bu.to_bits());
    }

    #[test]
    fn viewmodel_idle_sway_eased_matches_legacy_and_smoothsteps_interior() {
        let amp = IDLE_SWAY_AMP_M;
        let up_factor = IDLE_SWAY_UP_FACTOR;
        let t = 0.73_f32;
        let ids = ["sniper", "lmg", "shotgun", "smg", "rifle", ""];
        let guard_ms = [0.0_f32, 1.0, 2.0, f32::NAN, f32::INFINITY];
        let guard_ts = [t, 0.0_f32, f32::NAN, f32::INFINITY];
        for id in ids {
            // Endpoint and guard parity with the legacy runtime helper.
            for &m in &guard_ms {
                for &ts in &guard_ts {
                    let eased = viewmodel_idle_sway_for_eased(ts, m, id);
                    let legacy = viewmodel_idle_sway_for(ts, m, id);
                    assert!(
                        (eased.0 - legacy.0).abs() < 1e-6,
                        "{id} t {ts} m {m} right {} vs {}",
                        eased.0,
                        legacy.0
                    );
                    assert!(
                        (eased.1 - legacy.1).abs() < 1e-6,
                        "{id} t {ts} m {m} up {} vs {}",
                        eased.1,
                        legacy.1
                    );
                }
            }
            // Midpoint parity.
            let eased_mid = viewmodel_idle_sway_for_eased(t, 0.5, id);
            let legacy_mid = viewmodel_idle_sway_for(t, 0.5, id);
            assert!(
                (eased_mid.0 - legacy_mid.0).abs() < 1e-6,
                "{id} midpoint right"
            );
            assert!(
                (eased_mid.1 - legacy_mid.1).abs() < 1e-6,
                "{id} midpoint up"
            );
            // Interior smoothstep: quarter movement holds 0.84375 of the
            // standstill amplitude, three-quarter movement only 0.15625.
            let base = viewmodel_idle_sway_for(t, 0.0, id);
            let quarter = viewmodel_idle_sway_for_eased(t, 0.25, id);
            assert!(
                (quarter.0 - base.0 * 0.84375).abs() < 1e-5,
                "{id} quarter right"
            );
            assert!(
                (quarter.1 - base.1 * 0.84375).abs() < 1e-5,
                "{id} quarter up"
            );
            let three_q = viewmodel_idle_sway_for_eased(t, 0.75, id);
            assert!(
                (three_q.0 - base.0 * 0.15625).abs() < 1e-5,
                "{id} three-quarter right"
            );
            assert!(
                (three_q.1 - base.1 * 0.15625).abs() < 1e-5,
                "{id} three-quarter up"
            );
            // Per-weapon bounds across a time sweep and interior movements.
            let scale = viewmodel_idle_scale(id);
            let max_right = amp * scale + 1e-6;
            let max_up = amp * up_factor * scale + 1e-6;
            for i in 0..200 {
                let ts = i as f32 * 0.3;
                for m in [0.0_f32, 0.25, 0.5, 0.75] {
                    let (r, u) = viewmodel_idle_sway_for_eased(ts, m, id);
                    assert!(r.is_finite() && u.is_finite(), "{id} t {ts} m {m}");
                    assert!(r.abs() <= max_right, "{id} t {ts} m {m} right {r}");
                    assert!(u.abs() <= max_up, "{id} t {ts} m {m} up {u}");
                }
            }
            // Amplitude scaling matches the base eased helper.
            let (er, eu) = viewmodel_idle_sway_eased(t, 0.3, id);
            let base_eased = idle_sway_eased(t, 0.3);
            assert!(
                (er - base_eased.0 * scale).abs() < 1e-6,
                "{id} amplitude right"
            );
            assert!(
                (eu - base_eased.1 * scale).abs() < 1e-6,
                "{id} amplitude up"
            );
        }
        // Rifle-rate ids delegate exactly to the base-rate helper.
        for id in ["rifle", "", "unknown"] {
            let for_eased = viewmodel_idle_sway_for_eased(t, 0.3, id);
            let base = viewmodel_idle_sway_eased(t, 0.3, id);
            assert!(
                (for_eased.0 - base.0).abs() < 1e-6 && (for_eased.1 - base.1).abs() < 1e-6,
                "{id} rate-1 delegation"
            );
            assert_eq!(for_eased.0.to_bits(), base.0.to_bits(), "{id} right bits");
            assert_eq!(for_eased.1.to_bits(), base.1.to_bits(), "{id} up bits");
        }
        // Deterministic.
        let (ar, au) = viewmodel_idle_sway_for_eased(0.73, 0.3, "smg");
        let (br, bu) = viewmodel_idle_sway_for_eased(0.73, 0.3, "smg");
        assert_eq!(ar.to_bits(), br.to_bits());
        assert_eq!(au.to_bits(), bu.to_bits());
    }

    #[test]
    fn slide_tilt_target_only_sliding_is_one() {
        assert_eq!(slide_tilt_target(MoveState::Sliding), 1.0);
        for state in [
            MoveState::Walk,
            MoveState::Sprint,
            MoveState::Airborne,
            MoveState::Mantling,
            MoveState::Dead,
        ] {
            assert_eq!(slide_tilt_target(state), 0.0, "state {state:?}");
        }
    }

    #[test]
    fn slide_tilt_step_holds_clamps_and_snaps() {
        // dt 0 and negative dt hold the clamped current weight.
        assert_eq!(slide_tilt_step(0.4, 1.0, 0.0), 0.4);
        assert_eq!(slide_tilt_step(0.4, 0.0, 0.0), 0.4);
        assert_eq!(slide_tilt_step(0.4, 1.0, -1.0), 0.4);
        assert_eq!(slide_tilt_step(0.4, 0.0, -0.0), 0.4);
        assert_eq!(slide_tilt_step(1.5, 0.0, 0.0), 1.0);
        assert_eq!(slide_tilt_step(-0.5, 1.0, 0.0), 0.0);
        // Non-finite dt holds the clamped current weight.
        for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(slide_tilt_step(0.4, 1.0, bad_dt), 0.4, "dt {bad_dt}");
            assert_eq!(slide_tilt_step(0.4, 0.0, bad_dt), 0.4, "dt {bad_dt}");
            assert_eq!(slide_tilt_step(1.5, 0.0, bad_dt), 1.0, "dt {bad_dt}");
            assert_eq!(slide_tilt_step(-0.5, 1.0, bad_dt), 0.0, "dt {bad_dt}");
        }
        // A large dt lands exactly on the clamped target.
        assert!((slide_tilt_step(0.0, 1.0, 10.0) - 1.0).abs() < 1e-6);
        assert!(slide_tilt_step(0.0, 1.0, 10.0) == 1.0);
        assert!((slide_tilt_step(1.0, 0.0, 10.0) - 0.0).abs() < 1e-6);
        assert!(slide_tilt_step(1.0, 0.0, 10.0) == 0.0);
        assert_eq!(slide_tilt_step(0.0, 2.0, 10.0), 1.0);
        assert_eq!(slide_tilt_step(1.0, -1.0, 10.0), 0.0);
        // NaN current snaps to the clamped target.
        assert_eq!(slide_tilt_step(f32::NAN, 1.0, 1.0 / 60.0), 1.0);
        assert_eq!(slide_tilt_step(f32::NAN, 0.0, 1.0 / 60.0), 0.0);
        assert_eq!(slide_tilt_step(f32::NAN, 2.0, 1.0 / 60.0), 1.0);
        assert_eq!(slide_tilt_step(f32::NAN, -2.0, 1.0 / 60.0), 0.0);
        for bad in [f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                slide_tilt_step(bad, 0.25, 1.0 / 60.0),
                0.25,
                "current {bad}"
            );
        }
        // NaN / non-finite target returns the clamped current.
        assert_eq!(slide_tilt_step(0.4, f32::NAN, 1.0 / 60.0), 0.4);
        assert_eq!(slide_tilt_step(1.5, f32::NAN, 1.0 / 60.0), 1.0);
        assert_eq!(slide_tilt_step(-0.5, f32::NAN, 1.0 / 60.0), 0.0);
        assert_eq!(slide_tilt_step(0.4, f32::INFINITY, 1.0 / 60.0), 0.4);
        assert_eq!(slide_tilt_step(1.5, f32::NEG_INFINITY, 1.0 / 60.0), 1.0);
        // Out-of-range finite inputs always stay within 0..=1.
        for &(cur, tgt) in &[
            (-1.0_f32, 1.0_f32),
            (2.0, 0.0),
            (-1.0, 2.0),
            (2.0, 2.0),
            (-1.0, -1.0),
        ] {
            let mut v = cur;
            for _ in 0..120 {
                v = slide_tilt_step(v, tgt, 1.0 / 60.0);
                assert!(
                    v.is_finite() && (0.0..=1.0).contains(&v),
                    "{cur}->{tgt} gave {v}"
                );
            }
        }
    }

    #[test]
    fn slide_camera_roll_zero_peak_half_and_clamped() {
        // Zero / negative tilt -> exactly zero roll (resting camera unchanged).
        assert_eq!(slide_camera_roll(0.0), 0.0);
        for &neg in &[-0.001_f32, -0.5, -10.0, -1e30] {
            assert_eq!(slide_camera_roll(neg), 0.0, "tilt {neg}");
        }
        // Full and above-range tilt -> the configured peak.
        assert_eq!(slide_camera_roll(1.0), SLIDE_ROLL_RAD);
        for &big in &[1.001_f32, 1.5, 10.0, 1e30] {
            assert_eq!(slide_camera_roll(big), SLIDE_ROLL_RAD, "tilt {big}");
        }
        // Half tilt -> half the peak (proportional).
        let half = slide_camera_roll(0.5);
        assert!(half.is_finite());
        assert!((half - SLIDE_ROLL_RAD * 0.5).abs() < 1e-7);
        for t in [0.1_f32, 0.25, 0.6, 0.9] {
            let r = slide_camera_roll(t);
            assert!((r - t * SLIDE_ROLL_RAD).abs() < 1e-7, "tilt {t} gave {r}");
            assert!((SLIDE_ROLL_RAD..=0.0).contains(&r));
        }
        // Non-finite tilt never reaches the camera rotation.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(slide_camera_roll(bad), 0.0, "tilt {bad}");
        }
        // Documented negative (leftward / clockwise lean in view) ~3.4 deg.
        assert!(slide_camera_roll(1.0) < 0.0);
        assert!((SLIDE_ROLL_RAD - (-0.06)).abs() < 1e-7);
        assert!((SLIDE_ROLL_RAD.to_degrees().abs() - 3.4).abs() < 0.1);
        assert_eq!(SLIDE_TILT_RESPONSE_PER_S, 9.0);
    }

    #[test]
    fn slide_camera_roll_eased_settles_smoothly() {
        let roll = SLIDE_ROLL_RAD;
        assert!((roll - (-0.06)).abs() < 1e-6);
        assert!(roll < 0.0);
        // Non-finite tilt never reaches the camera rotation.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(slide_camera_roll_eased(bad), 0.0, "tilt {bad}");
        }
        // Zero / negative tilt -> exactly zero roll (resting camera unchanged).
        for zero in [0.0_f32, -0.5] {
            assert_eq!(slide_camera_roll_eased(zero), 0.0, "tilt {zero}");
        }
        // Full and above-range tilt -> the configured peak.
        for full in [1.0_f32, 2.0] {
            let r = slide_camera_roll_eased(full);
            assert!((r - roll).abs() < 1e-6, "tilt {full} gave {r}");
        }
        // Smoothstep interior: slow start and soft settle around the midpoint.
        let quarter = slide_camera_roll_eased(0.25);
        assert!((quarter - 0.15625 * roll).abs() < 1e-5);
        let half = slide_camera_roll_eased(0.5);
        assert!((half - 0.5 * roll).abs() < 1e-6);
        let three_quarter = slide_camera_roll_eased(0.75);
        assert!((three_quarter - 0.84375 * roll).abs() < 1e-5);
        // Zero slope at upright: tiny tilt yields a negligible roll.
        let near_upright = slide_camera_roll_eased(0.01);
        assert!(near_upright <= 0.0);
        assert!(near_upright.abs() <= 1e-3 * roll.abs());
        // Zero slope at full tilt: 0.99 is already almost the full peak.
        let near_full = slide_camera_roll_eased(0.99);
        assert!(near_full >= roll - 1e-5);
        assert!(near_full <= roll * 0.999);
        // Full sweep: finite, bounded, monotonically non-increasing in tilt.
        let mut prev = slide_camera_roll_eased(0.0);
        for i in 0..100 {
            let tilt = i as f32 / 99.0;
            let v = slide_camera_roll_eased(tilt);
            assert!(v.is_finite(), "tilt {tilt} gave {v}");
            assert!(v >= roll - 1e-5, "tilt {tilt} gave {v}");
            assert!(v <= 1e-5, "tilt {tilt} gave {v}");
            assert!(v <= prev + 1e-6, "tilt {tilt} rose: {v} > {prev}");
            prev = v;
        }
        assert_eq!(
            slide_camera_roll_eased(0.37).to_bits(),
            slide_camera_roll_eased(0.37).to_bits()
        );
    }

    #[test]
    fn slide_camera_roll_eased_matches_legacy_and_smoothsteps_interior() {
        let roll = SLIDE_ROLL_RAD;
        // Guard and endpoint parity with the legacy linear curve.
        for tilt in [
            -1.0_f32,
            0.0,
            1.0,
            2.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert!(
                (slide_camera_roll_eased(tilt) - slide_camera_roll(tilt)).abs() < 1e-6,
                "tilt {tilt}"
            );
        }
        // Midpoint matches legacy (half peak).
        assert!((slide_camera_roll_eased(0.5) - slide_camera_roll(0.5)).abs() < 1e-6);
        // Quarter tilt: eased is less negative (slower start) than legacy.
        let quarter_eased = slide_camera_roll_eased(0.25);
        let quarter_legacy = slide_camera_roll(0.25);
        assert!(quarter_eased >= quarter_legacy + 1e-4);
        assert!((quarter_eased - 0.15625 * roll).abs() < 1e-5);
        // Three-quarter tilt: eased is more negative (soft settle) than legacy.
        let three_quarter_eased = slide_camera_roll_eased(0.75);
        let three_quarter_legacy = slide_camera_roll(0.75);
        assert!(three_quarter_eased <= three_quarter_legacy - 1e-4);
        assert!((three_quarter_eased - 0.84375 * roll).abs() < 1e-5);
        for i in 0..100 {
            let tilt = i as f32 / 99.0;
            let v = slide_camera_roll_eased(tilt);
            assert!(v.is_finite(), "tilt {tilt} gave {v}");
            assert!(v >= roll - 1e-5, "tilt {tilt} gave {v}");
            assert!(v <= 1e-5, "tilt {tilt} gave {v}");
        }
        assert_eq!(
            slide_camera_roll_eased(0.37).to_bits(),
            slide_camera_roll_eased(0.37).to_bits()
        );
    }

    #[test]
    fn slide_tilt_simulation_60hz_eases_in_and_settles() {
        let dt = 1.0 / 60.0;
        // Target 1.0 from rest: monotonic rise without overshoot.
        let mut tilt = 0.0_f32;
        let mut prev = tilt;
        for i in 0..60 {
            tilt = slide_tilt_step(tilt, slide_tilt_target(MoveState::Sliding), dt);
            assert!(tilt.is_finite(), "frame {i} gave {tilt}");
            assert!(tilt >= prev, "frame {i} fell: {tilt} < {prev}");
            assert!(tilt <= 1.0, "frame {i} overshot: {tilt}");
            assert!(slide_camera_roll(tilt) <= 0.0);
            assert!(slide_camera_roll(tilt) >= SLIDE_ROLL_RAD);
            prev = tilt;
        }
        assert!(tilt > 0.8, "tilt after 1 s was {tilt}");
        assert!(tilt <= 1.0);
        // Slide ends: target 0.0 eases back toward upright (near zero in 1 s).
        let mut prev = tilt;
        for i in 0..60 {
            tilt = slide_tilt_step(tilt, slide_tilt_target(MoveState::Walk), dt);
            assert!(tilt.is_finite(), "frame {i} gave {tilt}");
            assert!(tilt <= prev, "frame {i} rose: {tilt} > {prev}");
            assert!(tilt >= 0.0, "frame {i} undershot: {tilt}");
            prev = tilt;
        }
        assert!(tilt < 0.1, "tilt after settling was {tilt}");
        assert!(tilt >= 0.0);
    }

    #[test]
    fn slide_tilt_response_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(slide_tilt_response_scale("rifle"), 1.0);
        assert_eq!(slide_tilt_response_scale(""), 1.0);
        assert_eq!(slide_tilt_response_scale("railgun"), 1.0);
        // Exact per-weapon multipliers.
        let sniper = slide_tilt_response_scale("sniper");
        let shotgun = slide_tilt_response_scale("shotgun");
        let lmg = slide_tilt_response_scale("lmg");
        let smg = slide_tilt_response_scale("smg");
        let rifle = slide_tilt_response_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle {rifle}");
        // Every scale is finite, positive and inside the documented bounds.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let s = slide_tilt_response_scale(id);
            assert!(s.is_finite() && s > 0.0, "{id:?} scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id:?} scale {s}");
        }
        // Ordering: SMG snaps quickest, heavy guns ease slowest.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "unknown", ""] {
            assert_eq!(
                slide_tilt_response_scale(id).to_bits(),
                slide_tilt_response_scale(id).to_bits()
            );
        }
        // Every catalog weapon maps to a finite, positive, bounded scale.
        for w in weapon_catalog() {
            let s = slide_tilt_response_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} scale {s}", w.id);
        }
        // The catalog's rifle entry keeps the exact 1.0 baseline.
        for w in weapon_catalog() {
            if w.id == "rifle" {
                assert_eq!(slide_tilt_response_scale(&w.id), 1.0);
            }
        }
    }

    #[test]
    fn slide_tilt_step_for_scales_response_and_guards() {
        let base = SLIDE_TILT_RESPONSE_PER_S;
        let dt = 1.0_f32 / 60.0;
        // Rifle, empty and unknown ids reproduce slide_tilt_step exactly.
        for id in ["rifle", "", "railgun"] {
            for (c, t, step) in [
                (0.0_f32, 1.0_f32, 1.0_f32 / 60.0),
                (0.4, 0.0, 0.02),
                (0.7, 1.0, 0.03),
                (0.4, 1.0, 0.0),
            ] {
                assert_eq!(
                    slide_tilt_step_for(c, t, step, id),
                    slide_tilt_step(c, t, step),
                    "id {id:?} c {c} t {t} dt {step}"
                );
            }
        }
        // Single frame from 0 -> 1 at 60 Hz eases at base_rate * scale.
        let sniper_one = slide_tilt_step_for(0.0, 1.0, dt, "sniper");
        let rifle_one = slide_tilt_step_for(0.0, 1.0, dt, "rifle");
        let smg_one = slide_tilt_step_for(0.0, 1.0, dt, "smg");
        let want_sniper_one = (base * 0.85) / 60.0;
        let want_rifle_one = base / 60.0;
        let want_smg_one = (base * 1.25) / 60.0;
        assert!(
            (sniper_one - want_sniper_one).abs() < 1e-6,
            "sniper one {sniper_one} vs {want_sniper_one}"
        );
        assert!(
            (rifle_one - want_rifle_one).abs() < 1e-6,
            "rifle one {rifle_one} vs {want_rifle_one}"
        );
        assert!(
            (smg_one - want_smg_one).abs() < 1e-6,
            "smg one {smg_one} vs {want_smg_one}"
        );
        // From 0.4 toward 1.0 at 30 Hz: heavier guns ease less far.
        let step_30 = 1.0_f32 / 30.0;
        let sniper_mid = slide_tilt_step_for(0.4, 1.0, step_30, "sniper");
        let rifle_mid = slide_tilt_step_for(0.4, 1.0, step_30, "rifle");
        let smg_mid = slide_tilt_step_for(0.4, 1.0, step_30, "smg");
        let want_sniper_mid = 0.4 + 0.6 * (base * 0.85) / 30.0;
        let want_rifle_mid = 0.4 + 0.6 * (base / 30.0);
        let want_smg_mid = 0.4 + 0.6 * (base * 1.25) / 30.0;
        assert!(
            (sniper_mid - want_sniper_mid).abs() < 1e-5,
            "sniper mid {sniper_mid} vs {want_sniper_mid}"
        );
        assert!(
            (rifle_mid - want_rifle_mid).abs() < 1e-5,
            "rifle mid {rifle_mid} vs {want_rifle_mid}"
        );
        assert!(
            (smg_mid - want_smg_mid).abs() < 1e-5,
            "smg mid {smg_mid} vs {want_smg_mid}"
        );
        let all_ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        // Large dt lands exactly on the clamped target for every id.
        for id in all_ids {
            assert_eq!(slide_tilt_step_for(0.0, 1.0, 10.0, id), 1.0, "id {id:?}");
            assert_eq!(slide_tilt_step_for(1.0, 0.0, 10.0, id), 0.0, "id {id:?}");
        }
        // Non-finite or non-positive dt returns clamped current unchanged.
        for id in all_ids {
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    slide_tilt_step_for(0.4, 1.0, bad_dt, id),
                    0.4,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    slide_tilt_step_for(0.4, 0.0, bad_dt, id),
                    0.4,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    slide_tilt_step_for(1.5, 0.0, bad_dt, id),
                    1.0,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    slide_tilt_step_for(-0.5, 1.0, bad_dt, id),
                    0.0,
                    "id {id:?} dt {bad_dt}"
                );
            }
        }
        // Non-finite current snaps to the clamped target.
        for id in all_ids {
            let snapped = slide_tilt_step_for(f32::NAN, 0.6, dt, id);
            assert!(
                (snapped - 0.6).abs() < 1e-6,
                "id {id:?} nan current gave {snapped}"
            );
        }
        // Non-finite target leaves current unchanged (clamped).
        for id in all_ids {
            for bad_target in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let held = slide_tilt_step_for(0.4, bad_target, dt, id);
                assert!(
                    (held - 0.4).abs() < 1e-6,
                    "id {id:?} target {bad_target} gave {held}"
                );
            }
        }
        // 120-frame 60 Hz ease in then out: finite, bounded, monotonic,
        // settles near the targets, deterministic, and SMG reaches 90%
        // quicker than the rifle which is quicker than the sniper.
        let mut frames_to_90: Vec<(&str, usize)> = Vec::new();
        for id in all_ids {
            let mut w = 0.0_f32;
            let mut rise = Vec::new();
            let mut reached_90 = None;
            for frame in 1..=120 {
                let before = w;
                w = slide_tilt_step_for(w, 1.0, dt, id);
                assert_eq!(
                    w.to_bits(),
                    slide_tilt_step_for(before, 1.0, dt, id).to_bits(),
                    "id {id:?} frame {frame} nondeterministic"
                );
                assert!(w.is_finite(), "id {id:?} frame {frame} gave {w}");
                assert!((0.0..=1.0).contains(&w), "id {id:?} frame {frame} gave {w}");
                assert!(w >= before, "id {id:?} frame {frame} fell: {w} < {before}");
                if w >= 0.9 && reached_90.is_none() {
                    reached_90 = Some(frame);
                }
                rise.push(w);
            }
            assert!(
                (w - 1.0).abs() < 1e-3,
                "id {id:?} did not settle near 1.0 by frame 120: {w}"
            );
            let frames = reached_90.expect("reached 0.9");
            frames_to_90.push((id, frames));
            // Replay produces the identical bit pattern.
            let mut replay = 0.0_f32;
            for (frame, expected) in (1..=120).zip(rise.iter()) {
                replay = slide_tilt_step_for(replay, 1.0, dt, id);
                assert_eq!(
                    replay.to_bits(),
                    expected.to_bits(),
                    "id {id:?} replay frame {frame}"
                );
            }
            // Ease back out upright.
            for frame in 1..=120 {
                let before = w;
                w = slide_tilt_step_for(w, 0.0, dt, id);
                assert!(w.is_finite(), "id {id:?} decay frame {frame} gave {w}");
                assert!(
                    (0.0..=1.0).contains(&w),
                    "id {id:?} decay frame {frame} gave {w}"
                );
                assert!(
                    w <= before,
                    "id {id:?} decay frame {frame} rose: {w} > {before}"
                );
            }
            assert!(
                w.abs() < 1e-3,
                "id {id:?} did not settle near 0.0 by frame 120: {w}"
            );
        }
        let frames_for = |id: &str| -> usize {
            frames_to_90
                .iter()
                .find(|(wid, _)| *wid == id)
                .map(|(_, f)| *f)
                .expect("id sampled")
        };
        let smg_frames = frames_for("smg");
        let rifle_frames = frames_for("rifle");
        let sniper_frames = frames_for("sniper");
        assert_eq!(smg_frames, 12, "smg frames to 0.9");
        assert_eq!(rifle_frames, 15, "rifle frames to 0.9");
        assert_eq!(sniper_frames, 17, "sniper frames to 0.9");
        assert!(
            smg_frames < rifle_frames,
            "smg {smg_frames} rifle {rifle_frames}"
        );
        assert!(
            rifle_frames < sniper_frames,
            "rifle {rifle_frames} sniper {sniper_frames}"
        );
    }

    #[test]
    fn match_end_is_victory_truth_table() {
        assert!(match_end_is_victory(Some(5), 5));
        assert!(!match_end_is_victory(Some(5), 6));
        assert!(!match_end_is_victory(None, 5));
        assert!(!match_end_is_victory(None, 0));
        // Player id 0 is a real id, not a "none" sentinel.
        assert!(match_end_is_victory(Some(0), 0));
    }

    #[test]
    fn lobby_countdown_started_edges() {
        // Lobby (0) -> countdown (1): start, play the tick.
        assert!(lobby_countdown_started(0, 1));
        // Repeated countdown updates while already in state 1: silent.
        assert!(!lobby_countdown_started(1, 1));
        // Fresh countdown after a live round (2): previous countdown is
        // over, so this is a new start and plays the tick.
        assert!(lobby_countdown_started(2, 1));
        // No countdown state involved: silent.
        assert!(!lobby_countdown_started(0, 0));
        assert!(!lobby_countdown_started(1, 2));
        assert!(!lobby_countdown_started(3, 0));
        assert!(!lobby_countdown_started(0, 3));
        // Fresh countdown after an ended round (3): also a new start.
        assert!(lobby_countdown_started(3, 1));
    }

    #[test]
    fn weapon_equip_changed_edges() {
        assert!(weapon_equip_changed("rifle", "shotgun"));
        assert!(!weapon_equip_changed("rifle", "rifle"));
        assert!(weapon_equip_changed("", "rifle"));
        assert!(weapon_equip_changed("rifle", ""));
        assert!(!weapon_equip_changed("", ""));
    }

    #[test]
    fn equip_audio_cue_suppresses_dead_authoritative_equips() {
        let pairs = [
            ("rifle", "shotgun", true),
            ("rifle", "rifle", false),
            ("", "rifle", true),
            ("rifle", "", true),
            ("", "", false),
        ];
        for &(prev, next, changed) in &pairs {
            // Alive: exact parity with weapon_equip_changed.
            assert_eq!(equip_audio_cue(prev, next, true), changed);
            assert_eq!(
                equip_audio_cue(prev, next, true),
                weapon_equip_changed(prev, next)
            );
            // Dead: never emits the equip cue, even on changed ids.
            assert!(!equip_audio_cue(prev, next, false));
            // Deterministic: repeated calls agree for both alive values.
            for alive in [true, false] {
                let first = equip_audio_cue(prev, next, alive);
                for _ in 0..10 {
                    assert_eq!(equip_audio_cue(prev, next, alive), first);
                }
            }
        }
        // Explicit changed-id dead cases, including the death-weapon reset.
        assert!(!equip_audio_cue("rifle", "shotgun", false));
        assert!(!equip_audio_cue("sniper", "rifle", false));
    }

    #[test]
    fn dead_weapon_state_sync_is_silent_but_alive_sync_emits() {
        // Simulate the net_recv WeaponState arm audio gate: the inventory
        // application via apply_weapon_state is separate and unconditional,
        // only the Equip cue decision goes through equip_audio_cue.
        // Death held a sniper; a dead-state sync resets to the rifle: silent.
        assert!(!equip_audio_cue("sniper", "rifle", false));
        // Respawn sync of the same ids after local.weapon.id already updated
        // to the rifle: alive but unchanged, still silent.
        assert!(!equip_audio_cue("rifle", "rifle", true));
        // Alive authoritative switch to a different weapon emits the cue.
        assert!(equip_audio_cue("rifle", "shotgun", true));
        // Alive and dead same-weapon syncs are silent.
        assert!(!equip_audio_cue("rifle", "rifle", true));
        assert!(!equip_audio_cue("rifle", "rifle", false));
        // Multiple dead ticks with changing equipped ids all stay silent.
        for next in ["rifle", "shotgun", "sniper", "smg", ""] {
            assert!(!equip_audio_cue("sniper", next, false));
        }
    }

    #[test]
    fn entered_move_state_edges() {
        for prev in [
            MoveState::Walk,
            MoveState::Sprint,
            MoveState::Airborne,
            MoveState::Sliding,
        ] {
            assert!(entered_move_state(
                prev,
                MoveState::Mantling,
                MoveState::Mantling
            ));
        }
        assert!(!entered_move_state(
            MoveState::Walk,
            MoveState::Walk,
            MoveState::Walk
        ));
        assert!(!entered_move_state(
            MoveState::Mantling,
            MoveState::Mantling,
            MoveState::Mantling
        ));
        assert!(!entered_move_state(
            MoveState::Walk,
            MoveState::Sprint,
            MoveState::Mantling
        ));
    }

    #[test]
    fn slide_end_cue_suppresses_dead_cancel_and_keeps_alive_edges() {
        // Alive: any exit from Sliding emits SlideEnd, including into Dead.
        assert!(slide_end_cue(MoveState::Sliding, MoveState::Walk, true));
        assert!(slide_end_cue(MoveState::Sliding, MoveState::Sprint, true));
        assert!(slide_end_cue(MoveState::Sliding, MoveState::Airborne, true));
        assert!(slide_end_cue(MoveState::Sliding, MoveState::Mantling, true));
        assert!(slide_end_cue(MoveState::Sliding, MoveState::Dead, true));
        // Staying in Sliding or entering it from a non-slide state is silent.
        assert!(!slide_end_cue(MoveState::Sliding, MoveState::Sliding, true));
        assert!(!slide_end_cue(MoveState::Walk, MoveState::Sliding, true));
        assert!(!slide_end_cue(MoveState::Walk, MoveState::Airborne, true));
        assert!(!slide_end_cue(MoveState::Dead, MoveState::Walk, true));
        // Dead: every transition is silent, especially the death cancel
        // Sliding -> Dead and any stale Sliding -> Walk edge while dead.
        let states = [
            MoveState::Walk,
            MoveState::Sprint,
            MoveState::Airborne,
            MoveState::Sliding,
            MoveState::Mantling,
            MoveState::Dead,
        ];
        for prev in states {
            for now in states {
                assert!(
                    !slide_end_cue(prev, now, false),
                    "dead edge {prev:?} -> {now:?} must be silent"
                );
                // Determinism: repeated calls agree for every combination.
                assert_eq!(
                    slide_end_cue(prev, now, true),
                    slide_end_cue(prev, now, true),
                    "alive {prev:?} -> {now:?}"
                );
                assert_eq!(
                    slide_end_cue(prev, now, false),
                    slide_end_cue(prev, now, false),
                    "dead {prev:?} -> {now:?}"
                );
            }
        }
    }

    #[test]
    fn death_mid_slide_cancel_emits_no_slide_end_and_updates_prev_state() {
        // Normal alive slide cancel emits SlideEnd.
        let prev_move_state = MoveState::Sliding;
        assert!(slide_end_cue(prev_move_state, MoveState::Walk, true));

        // Player dies mid-slide: shared dead-step forces Sliding -> Dead, so
        // the cue is silent. The old raw edge would have fired here.
        let prev = MoveState::Sliding;
        let predicted = MoveState::Dead;
        let alive = false;
        assert!(!slide_end_cue(prev, predicted, alive));
        assert!(prev == MoveState::Sliding && predicted != MoveState::Sliding);

        // `prev_move_state` is still updated unconditionally on the death
        // tick, so the respawn edge cannot replay a phantom SlideEnd.
        let prev_after_death = predicted;
        assert_eq!(prev_after_death, MoveState::Dead);
        for respawn_state in [
            MoveState::Walk,
            MoveState::Sprint,
            MoveState::Airborne,
            MoveState::Sliding,
            MoveState::Mantling,
        ] {
            assert!(!slide_end_cue(prev_after_death, respawn_state, true));
        }

        // Alive natural end parity: leaving Sliding emits, staying silent.
        assert!(slide_end_cue(MoveState::Sliding, MoveState::Walk, true));
        assert!(!slide_end_cue(MoveState::Sliding, MoveState::Sliding, true));
    }

    #[test]
    fn grapple_fire_edge_cases() {
        assert!(grapple_fire_edge(false, true, GrapplePhase::Ready));
        assert!(!grapple_fire_edge(true, true, GrapplePhase::Ready));
        assert!(!grapple_fire_edge(false, false, GrapplePhase::Ready));
        assert!(!grapple_fire_edge(false, true, GrapplePhase::Cooldown));
        assert!(!grapple_fire_edge(false, true, GrapplePhase::Attached));
    }

    #[test]
    fn grapple_aim_anchor_rules() {
        use shared::movement::GrappleVerdict;
        let hit = Vec3::new(3.0, 1.5, -2.0);
        assert_eq!(grapple_aim_anchor(GrappleVerdict::Ok, Some(hit)), Some(hit));
        assert_eq!(grapple_aim_anchor(GrappleVerdict::Ok, None), None);
        assert_eq!(
            grapple_aim_anchor(GrappleVerdict::Ok, Some(Vec3::new(f32::NAN, 0.0, 0.0))),
            None
        );
        assert_eq!(
            grapple_aim_anchor(GrappleVerdict::Ok, Some(Vec3::new(0.0, f32::INFINITY, 0.0))),
            None
        );
        assert_eq!(
            grapple_aim_anchor(
                GrappleVerdict::Ok,
                Some(Vec3::new(0.0, 0.0, f32::NEG_INFINITY))
            ),
            None
        );
        for verdict in [
            GrappleVerdict::OutOfRange,
            GrappleVerdict::BlockedLineOfSight,
            GrappleVerdict::NoGrappleSurface,
            GrappleVerdict::OnCooldown,
            GrappleVerdict::Dead,
        ] {
            assert_eq!(grapple_aim_anchor(verdict, Some(hit)), None, "{verdict:?}");
            assert_eq!(grapple_aim_anchor(verdict, None), None, "{verdict:?}");
        }
    }

    #[test]
    fn grapple_released_cases() {
        assert!(grapple_released(
            GrapplePhase::Attached,
            GrapplePhase::Cooldown
        ));
        assert!(grapple_released(
            GrapplePhase::Attached,
            GrapplePhase::Ready
        ));
        assert!(!grapple_released(
            GrapplePhase::Attached,
            GrapplePhase::Attached
        ));
        assert!(!grapple_released(
            GrapplePhase::Ready,
            GrapplePhase::Attached
        ));
        assert!(!grapple_released(
            GrapplePhase::Cooldown,
            GrapplePhase::Ready
        ));
    }

    #[test]
    fn grapple_ready_cases() {
        assert!(grapple_ready(GrapplePhase::Cooldown, GrapplePhase::Ready));
        assert!(!grapple_ready(
            GrapplePhase::Cooldown,
            GrapplePhase::Cooldown
        ));
        assert!(!grapple_ready(
            GrapplePhase::Cooldown,
            GrapplePhase::Attached
        ));
        assert!(!grapple_ready(GrapplePhase::Attached, GrapplePhase::Ready));
        assert!(!grapple_ready(GrapplePhase::Ready, GrapplePhase::Ready));
    }

    #[test]
    fn grapple_attached_cases() {
        assert!(grapple_attached(
            GrapplePhase::Ready,
            GrapplePhase::Attached
        ));
        assert!(grapple_attached(
            GrapplePhase::Cooldown,
            GrapplePhase::Attached
        ));
        assert!(!grapple_attached(
            GrapplePhase::Attached,
            GrapplePhase::Attached
        ));
        assert!(!grapple_attached(
            GrapplePhase::Attached,
            GrapplePhase::Ready
        ));
        assert!(!grapple_attached(
            GrapplePhase::Attached,
            GrapplePhase::Cooldown
        ));
        assert!(!grapple_attached(
            GrapplePhase::Ready,
            GrapplePhase::Cooldown
        ));
        assert!(!grapple_attached(
            GrapplePhase::Cooldown,
            GrapplePhase::Ready
        ));
    }

    #[test]
    fn shield_drop_cue_cases() {
        assert_eq!(shield_drop_cue(50.0, 40.0), Some(ShieldCue::Damage));
        // Tiny chip damage (<= 0.5) is ignored to avoid spam.
        assert_eq!(shield_drop_cue(50.0, 49.8), None);
        assert_eq!(shield_drop_cue(50.0, 49.5), None);
        // A drop just over 0.5 counts as damage.
        assert_eq!(shield_drop_cue(50.0, 49.4), Some(ShieldCue::Damage));
        // Any drop from positive shield to zero is a break.
        assert_eq!(shield_drop_cue(20.0, 0.0), Some(ShieldCue::Break));
        assert_eq!(shield_drop_cue(0.4, 0.0), Some(ShieldCue::Break));
        // No shield to lose / regen: silent.
        assert_eq!(shield_drop_cue(0.0, 0.0), None);
        assert_eq!(shield_drop_cue(0.0, 10.0), None);
        // Non-finite either side: silent.
        assert_eq!(shield_drop_cue(f32::NAN, 0.0), None);
        assert_eq!(shield_drop_cue(50.0, f32::NAN), None);
        assert_eq!(shield_drop_cue(f32::INFINITY, 0.0), None);
        assert_eq!(shield_drop_cue(50.0, f32::INFINITY), None);
        assert_eq!(shield_drop_cue(f32::NEG_INFINITY, 0.0), None);
    }

    #[test]
    fn health_damage_drop_cases() {
        assert!(health_damage_drop(100.0, 90.0));
        assert!(!health_damage_drop(100.0, 99.7));
        assert!(!health_damage_drop(100.0, 100.0));
        assert!(!health_damage_drop(100.0, 120.0));
        assert!(!health_damage_drop(f32::NAN, 90.0));
        assert!(!health_damage_drop(100.0, f32::NAN));
        assert!(!health_damage_drop(f32::INFINITY, 90.0));
        assert!(!health_damage_drop(100.0, f32::INFINITY));
        assert!(!health_damage_drop(100.0, f32::NEG_INFINITY));
    }

    #[test]
    fn crossed_into_low_health_cases() {
        // Max health 100 -> threshold 30.
        assert!(crossed_into_low_health(40.0, 30.0, 100.0));
        assert!(!crossed_into_low_health(30.0, 30.0, 100.0));
        assert!(!crossed_into_low_health(30.0, 29.0, 100.0));
        assert!(crossed_into_low_health(35.0, 25.0, 100.0));
        assert!(!crossed_into_low_health(20.0, 25.0, 100.0));
        // Dying (now <= 0) does not play the low-health warning.
        assert!(!crossed_into_low_health(10.0, 0.0, 100.0));
        assert!(!crossed_into_low_health(35.0, 0.0, 100.0));
        // Invalid max health: silent.
        assert!(!crossed_into_low_health(40.0, 25.0, 0.0));
        assert!(!crossed_into_low_health(40.0, 25.0, f32::NAN));
        // Non-finite arguments: silent.
        assert!(!crossed_into_low_health(f32::NAN, 25.0, 100.0));
        assert!(!crossed_into_low_health(40.0, f32::NAN, 100.0));
        assert!(!crossed_into_low_health(f32::INFINITY, 25.0, 100.0));
        assert!(!crossed_into_low_health(40.0, f32::NEG_INFINITY, 100.0));
    }

    #[test]
    fn low_health_threshold_matches_hud() {
        // The low-health warning cue (game.rs) must fire on the same health
        // fraction as the HUD vignette/colour warning (hud.rs); drift would
        // desync audio from what the player sees.
        assert_eq!(LOW_HEALTH_FRAC, crate::hud::LOW_HP_FRAC);
    }

    #[test]
    fn low_health_warn_interval_eases_with_urgency() {
        let slow = LOW_HEALTH_WARN_SLOW_S;
        let fast = LOW_HEALTH_WARN_FAST_S;
        let low = LOW_HEALTH_FRAC;
        assert!((slow - 2.4).abs() < 1e-6);
        assert!((fast - 0.8).abs() < 1e-6);
        assert!(slow > fast);
        assert!((low - 0.30).abs() < 1e-6);
        // Non-finite, dead and above-band fractions are silent (0.0).
        for hp in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(low_health_warn_interval_s(hp), 0.0);
        }
        for hp in [0.0f32, -0.1] {
            assert_eq!(low_health_warn_interval_s(hp), 0.0);
        }
        for hp in [low + 0.01, 0.5, 1.0] {
            assert_eq!(low_health_warn_interval_s(hp), 0.0);
        }
        // Endpoints and mid-band points of the cubic smoothstep ramp.
        assert!((low_health_warn_interval_s(low) - slow).abs() < 1e-5);
        assert!((low_health_warn_interval_s(low * 0.75) - 2.15).abs() < 1e-5);
        assert!((low_health_warn_interval_s(low * 0.5) - 1.6).abs() < 1e-5);
        assert!((low_health_warn_interval_s(low * 0.25) - 1.05).abs() < 1e-5);
        // Zero slope at both ends: near-threshold stays near slow, near-death
        // stays near fast.
        let near_top = low_health_warn_interval_s(low * 0.99);
        assert!(near_top <= slow + 1e-6);
        assert!(near_top >= slow - 1e-2);
        let near_bottom = low_health_warn_interval_s(low * 0.01);
        assert!(near_bottom >= fast - 1e-6);
        assert!(near_bottom <= fast + 1e-2);
        // Sweep from near-death to the threshold: finite, bounded and
        // non-decreasing as health rises (the cadence accelerates as health
        // falls, so the interval never grows when health drops).
        let mut prev = 0.0f32;
        for i in 0..100 {
            let hp = low * (i + 1) as f32 / 100.0;
            let v = low_health_warn_interval_s(hp);
            assert!(v.is_finite());
            assert!((fast - 1e-5..=slow + 1e-5).contains(&v));
            assert!(v >= prev - 1e-6);
            prev = v;
        }
        // Deterministic and pure.
        let a = low_health_warn_interval_s(low * 0.37);
        let b = low_health_warn_interval_s(low * 0.37);
        assert_eq!(a.to_bits(), b.to_bits());
    }

    #[test]
    fn low_health_warn_step_cadence_and_guards() {
        let low = LOW_HEALTH_FRAC;
        let slow = LOW_HEALTH_WARN_SLOW_S;
        let fast = LOW_HEALTH_WARN_FAST_S;
        assert!(slow > fast);
        let hp = low * 0.5f32; // interval 1.6 s
        let (t, emit) = low_health_warn_step(0.0, hp, 0.1);
        assert!((t - 1.5).abs() < 1e-5 && !emit);
        let (t, emit) = low_health_warn_step(1.5, hp, 0.7);
        assert!((t - 0.8).abs() < 1e-5 && !emit);
        let (t, emit) = low_health_warn_step(0.8, hp, 0.7);
        assert!((t - 0.1).abs() < 1e-5 && !emit);
        let (t, emit) = low_health_warn_step(0.9, hp, 0.95);
        assert!((t - 1.6).abs() < 1e-5 && emit);
        // Exact boundary: reaching zero emits and reloads the full interval.
        let (t, emit) = low_health_warn_step(0.5, hp, 0.5);
        assert!((t - 1.6).abs() < 1e-5 && emit);
        // Invalid dt is treated as zero.
        let (t, emit) = low_health_warn_step(1.2, hp, f32::NAN);
        assert!((t - 1.2).abs() < 1e-5 && !emit);
        let (t, emit) = low_health_warn_step(1.2, hp, -0.5);
        assert!((t - 1.2).abs() < 1e-5 && !emit);
        // Non-finite or oversized timers start from the current interval.
        let (t, emit) = low_health_warn_step(f32::NAN, hp, 0.1);
        assert!((t - 1.5).abs() < 1e-5 && !emit);
        let (t, emit) = low_health_warn_step(10.0, hp, 0.1);
        assert!((t - 1.5).abs() < 1e-5 && !emit);
        // Outside the band, dead or non-finite hp clears the timer.
        let (t, emit) = low_health_warn_step(5.0, low + 0.05, 1.0);
        assert_eq!((t, emit), (0.0, false));
        let (t, emit) = low_health_warn_step(5.0, 0.0, 1.0);
        assert_eq!((t, emit), (0.0, false));
        let (t, emit) = low_health_warn_step(5.0, f32::NAN, 1.0);
        assert_eq!((t, emit), (0.0, false));
        // Near death the cadence is faster (interval 1.05 s at 25% of low).
        let (t, emit) = low_health_warn_step(0.3, low * 0.25, 0.35);
        assert!((t - 1.05).abs() < 1e-5 && emit);
        // Healing up keeps counting the remaining timer down under the slower
        // current interval (0.5 < 2.4, so it is not stretched).
        let (t, emit) = low_health_warn_step(0.5, low, 0.1);
        assert!((t - 0.4).abs() < 1e-5 && !emit);
        // A timer larger than the current interval clamps to it (e.g. after
        // health falls further and the cadence speeds up).
        let (t, emit) = low_health_warn_step(2.0, low * 0.25, 0.1);
        assert!((t - 0.95).abs() < 1e-5 && !emit);
        // Deterministic and pure.
        let (a, a_emit) = low_health_warn_step(0.9, hp, 0.3);
        let (b, b_emit) = low_health_warn_step(0.9, hp, 0.3);
        assert_eq!(a.to_bits(), b.to_bits());
        assert_eq!(a_emit, b_emit);
    }

    #[test]
    fn landing_thresholds_match_dust() {
        // Landing camera dip (game.rs) and landing dust (vfx.rs) trigger on
        // the same landing edge; drift would dip without dust or vice versa.
        assert_eq!(LAND_DIP_MIN_VY, crate::vfx::LANDING_DUST_MIN_VY);
    }

    #[test]
    fn loot_vanish_lift_matches_crate_hover() {
        // The loot vanish burst spawns at the crate hover height (loot_visual.rs);
        // drift would make the burst pop off the crate before it vanishes.
        assert_eq!(LOOT_VANISH_LIFT_Y, crate::loot_visual::LOOT_HOVER_Y);
    }

    #[test]
    fn default_fov_matches_menu_setting() {
        // The menu's default world FOV (menu.rs, degrees) must equal the
        // historical world camera FOV (game.rs, radians); drift would make a
        // fresh/default settings file change the view on first launch.
        assert!((crate::menu::WORLD_FOV_DEFAULT_DEG.to_radians() - WORLD_FOV_RAD).abs() < 1e-6);
    }

    #[test]
    fn pickup_display_name_uses_catalog_names() {
        let catalog = weapon_catalog();
        assert_eq!(pickup_display_name(&catalog, "smg"), "Ripper SMG");
        assert_eq!(pickup_display_name(&catalog, "rifle"), "Rifle");
        // Unknown ids fall back to the raw id; empty stays empty.
        assert_eq!(pickup_display_name(&catalog, "x"), "x");
        assert_eq!(pickup_display_name(&catalog, ""), "");
        // Explicit small slice: catalog name when present, raw id otherwise.
        let small = [WeaponDef {
            id: "a".to_string(),
            name: "Alpha".to_string(),
            ..WeaponDef::default()
        }];
        assert_eq!(pickup_display_name(&small, "a"), "Alpha");
        assert_eq!(pickup_display_name(&small, "b"), "b");
    }

    #[test]
    fn strafe_lateral_speed_uses_yaw_right_vector() {
        let half_turn = std::f32::consts::FRAC_PI_2;
        // At yaw 0 the camera looks down -Z, so right is +X and vertical
        // velocity is ignored.
        assert!((strafe_lateral_speed(Vec3::new(3.0, 9.0, -4.0), 0.0) - 3.0).abs() < 1e-6);
        assert!((strafe_lateral_speed(Vec3::new(-2.0, 0.0, 5.0), 0.0) + 2.0).abs() < 1e-6);
        // At yaw 90 deg the camera looks down -X, so right (cos yaw, 0,
        // -sin yaw) is -Z: moving along -Z is full rightward, moving along
        // -X is straight ahead (zero lateral), and +Z is full leftward.
        assert!((strafe_lateral_speed(Vec3::new(0.0, 0.0, -4.0), half_turn) - 4.0).abs() < 1e-5);
        assert!((strafe_lateral_speed(Vec3::new(-4.0, 0.0, 0.0), half_turn) - 0.0).abs() < 1e-5);
        assert!((strafe_lateral_speed(Vec3::new(0.0, 0.0, 5.0), half_turn) + 5.0).abs() < 1e-5);
        // The helper matches the camera's actual right axis for any yaw.
        for yaw in [0.0_f32, 0.4, 1.1, -0.9, 2.7, std::f32::consts::PI] {
            let right = Quat::from_rotation_y(yaw) * Vec3::X;
            let vel = Vec3::new(1.5, 4.0, -2.5);
            let expected = vel.dot(right);
            let got = strafe_lateral_speed(vel, yaw);
            assert!(
                (got - expected).abs() < 1e-5,
                "yaw {yaw}: {got} vs {expected}"
            );
            assert!((right - Vec3::new(yaw.cos(), 0.0, -yaw.sin())).length() < 1e-5);
        }
        // Changing only the vertical component never changes lateral speed.
        let base = strafe_lateral_speed(Vec3::new(3.0, 0.0, -4.0), 0.7);
        assert!((base - strafe_lateral_speed(Vec3::new(3.0, 25.0, -4.0), 0.7)).abs() < 1e-6);
        // Non-finite velocity components or yaw yield zero.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                strafe_lateral_speed(Vec3::new(bad, 0.0, 0.0), 0.0),
                0.0,
                "vx {bad}"
            );
            assert_eq!(
                strafe_lateral_speed(Vec3::new(0.0, bad, 0.0), 0.0),
                0.0,
                "vy {bad}"
            );
            assert_eq!(
                strafe_lateral_speed(Vec3::new(0.0, 0.0, bad), 0.0),
                0.0,
                "vz {bad}"
            );
            assert_eq!(
                strafe_lateral_speed(Vec3::new(1.0, 2.0, 3.0), bad),
                0.0,
                "yaw {bad}"
            );
        }
    }

    #[test]
    fn strafe_lean_target_clamps_and_scales() {
        assert_eq!(strafe_lean_target(0.0), 0.0);
        let half = strafe_lean_target(2.5);
        assert!(half.is_finite());
        assert!((half - 0.5 * STRAFE_ROLL_RAD).abs() < 1e-6);
        assert_eq!(strafe_lean_target(5.0), STRAFE_ROLL_RAD);
        assert_eq!(strafe_lean_target(50.0), STRAFE_ROLL_RAD);
        let neg_half = strafe_lean_target(-2.5);
        assert!(neg_half.is_finite());
        assert!((neg_half + 0.5 * STRAFE_ROLL_RAD).abs() < 1e-6);
        assert_eq!(strafe_lean_target(-5.0), -STRAFE_ROLL_RAD);
        assert_eq!(strafe_lean_target(-50.0), -STRAFE_ROLL_RAD);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(strafe_lean_target(bad), 0.0, "speed {bad}");
        }
        for speed in [
            -1e30_f32, -50.0, -5.0, -2.5, -0.1, 0.0, 0.1, 2.5, 5.0, 50.0, 1e30,
        ] {
            let r = strafe_lean_target(speed);
            assert!(r.is_finite(), "speed {speed} gave {r}");
            assert!(
                (-STRAFE_ROLL_RAD..=STRAFE_ROLL_RAD).contains(&r),
                "speed {speed} gave {r}"
            );
        }
    }

    #[test]
    fn strafe_lean_step_eases_and_guards() {
        let max = STRAFE_ROLL_RAD;
        // dt 0 and negative dt hold the clamped current bank.
        assert_eq!(strafe_lean_step(0.01, max, 0.0), 0.01);
        assert_eq!(strafe_lean_step(0.01, -max, -1.0), 0.01);
        assert_eq!(strafe_lean_step(0.01, 0.0, -0.0), 0.01);
        assert_eq!(strafe_lean_step(max * 2.0, 0.0, 0.0), max);
        assert_eq!(strafe_lean_step(-max * 2.0, 0.0, 0.0), -max);
        // NaN / infinite dt holds the clamped current bank.
        for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(strafe_lean_step(0.01, max, bad_dt), 0.01, "dt {bad_dt}");
            assert_eq!(strafe_lean_step(max * 2.0, 0.0, bad_dt), max, "dt {bad_dt}");
            assert_eq!(
                strafe_lean_step(-max * 2.0, 0.0, bad_dt),
                -max,
                "dt {bad_dt}"
            );
        }
        // Non-finite current snaps to the clamped finite target, or 0.0 when
        // the target is also non-finite.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                strafe_lean_step(bad, 0.5 * max, 1.0 / 60.0),
                0.5 * max,
                "current {bad}"
            );
            assert_eq!(
                strafe_lean_step(bad, max * 3.0, 1.0 / 60.0),
                max,
                "current {bad}"
            );
            assert_eq!(
                strafe_lean_step(bad, -max * 3.0, 1.0 / 60.0),
                -max,
                "current {bad}"
            );
            assert_eq!(
                strafe_lean_step(bad, f32::NAN, 1.0 / 60.0),
                0.0,
                "current {bad}"
            );
            assert_eq!(
                strafe_lean_step(bad, f32::INFINITY, 1.0 / 60.0),
                0.0,
                "current {bad}"
            );
        }
        // Non-finite target returns the clamped current bank.
        assert_eq!(strafe_lean_step(0.01, f32::NAN, 1.0 / 60.0), 0.01);
        assert_eq!(strafe_lean_step(0.01, f32::INFINITY, 1.0 / 60.0), 0.01);
        assert_eq!(strafe_lean_step(0.01, f32::NEG_INFINITY, 1.0 / 60.0), 0.01);
        assert_eq!(strafe_lean_step(max * 2.0, f32::NAN, 1.0 / 60.0), max);
        assert_eq!(strafe_lean_step(-max * 2.0, f32::NAN, 1.0 / 60.0), -max);
        // dt = 1 / response gives k = 1.0 and lands exactly on the target.
        let full_dt = 1.0 / STRAFE_LEAN_RESPONSE_PER_S;
        assert_eq!(strafe_lean_step(0.0, max, full_dt), max);
        assert_eq!(strafe_lean_step(0.0, -max, full_dt), -max);
        assert_eq!(strafe_lean_step(max, 0.0, full_dt), 0.0);
        // A smaller dt moves partway and stays within bounds.
        let dt = 1.0 / 60.0;
        let part = strafe_lean_step(0.0, max, dt);
        assert!(part > 0.0 && part < max, "part was {part}");
        let expected = max * (dt * STRAFE_LEAN_RESPONSE_PER_S);
        assert!((part - expected).abs() < 1e-7, "part {part} vs {expected}");
        // Repeated steps converge toward the target without overshoot.
        let mut lean = 0.0_f32;
        let mut prev = lean;
        for i in 0..120 {
            lean = strafe_lean_step(lean, max, dt);
            assert!(lean.is_finite(), "frame {i} gave {lean}");
            assert!(lean >= prev, "frame {i} fell: {lean} < {prev}");
            assert!(
                (-max..=max).contains(&lean),
                "frame {i} left bounds: {lean}"
            );
            prev = lean;
        }
        assert!((lean - max).abs() < 1e-4, "lean after 2 s was {lean}");
        // Zero target relaxes the bank back toward upright.
        let mut prev = lean;
        for i in 0..120 {
            lean = strafe_lean_step(lean, 0.0, dt);
            assert!(lean.is_finite(), "frame {i} gave {lean}");
            assert!(lean <= prev, "frame {i} rose: {lean} > {prev}");
            assert!(
                (-max..=max).contains(&lean),
                "frame {i} left bounds: {lean}"
            );
            prev = lean;
        }
        assert!(lean.abs() < 1e-4, "lean after relaxing was {lean}");
        // Negative direction mirrors the positive easing without undershoot.
        let mut lean = 0.0_f32;
        let mut prev = lean;
        for i in 0..120 {
            lean = strafe_lean_step(lean, -max, dt);
            assert!(lean.is_finite(), "frame {i} gave {lean}");
            assert!(lean <= prev, "frame {i} rose: {lean} > {prev}");
            assert!(
                (-max..=max).contains(&lean),
                "frame {i} left bounds: {lean}"
            );
            prev = lean;
        }
        assert!((lean + max).abs() < 1e-4, "lean after 2 s was {lean}");
        // Out-of-range finite inputs always stay finite within bounds.
        for &(cur, tgt) in &[(-1.0_f32, 1.0_f32), (1.0, -1.0), (-1.0, -1.0), (1.0, 1.0)] {
            let mut v = cur;
            for _ in 0..120 {
                v = strafe_lean_step(v, tgt, dt);
                assert!(
                    v.is_finite() && (-max..=max).contains(&v),
                    "{cur}->{tgt} gave {v}"
                );
            }
        }
    }

    #[test]
    fn strafe_lean_response_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        let rifle = strafe_lean_response_scale("rifle");
        let empty = strafe_lean_response_scale("");
        let unknown = strafe_lean_response_scale("railgun");
        assert_eq!(rifle, 1.0);
        assert_eq!(empty, 1.0);
        assert_eq!(unknown, 1.0);
        // Exact per-weapon multipliers.
        let sniper = strafe_lean_response_scale("sniper");
        let shotgun = strafe_lean_response_scale("shotgun");
        let lmg = strafe_lean_response_scale("lmg");
        let smg = strafe_lean_response_scale("smg");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        // Every scale is finite, positive and inside the documented bounds.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let s = strafe_lean_response_scale(id);
            assert!(s.is_finite() && s > 0.0, "{id:?} scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id:?} scale {s}");
        }
        // Ordering: SMG banks quickest, heavy guns bank slowest.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "unknown", ""] {
            assert_eq!(
                strafe_lean_response_scale(id).to_bits(),
                strafe_lean_response_scale(id).to_bits()
            );
        }
        // Every catalog weapon maps to a finite, positive, bounded scale.
        for w in weapon_catalog() {
            let s = strafe_lean_response_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} scale {s}", w.id);
        }
        // The catalog's rifle entry keeps the exact 1.0 baseline.
        for w in weapon_catalog() {
            if w.id == "rifle" {
                assert_eq!(strafe_lean_response_scale(&w.id), 1.0);
            }
        }
    }

    #[test]
    fn strafe_lean_step_for_scales_response_and_guards() {
        let max = STRAFE_ROLL_RAD;
        let base = STRAFE_LEAN_RESPONSE_PER_S;
        let dt = 1.0_f32 / 60.0;
        // Rifle, empty and unknown ids reproduce strafe_lean_step exactly.
        for id in ["rifle", "", "railgun"] {
            for (c, t, step) in [
                (0.0_f32, max, 1.0_f32 / 60.0),
                (0.4 * max, 0.0, 0.02),
                (0.7 * max, -max, 0.03),
                (0.4 * max, max, 0.0),
            ] {
                assert_eq!(
                    strafe_lean_step_for(c, t, step, id),
                    strafe_lean_step(c, t, step),
                    "id {id:?} c {c} t {t} dt {step}"
                );
            }
        }
        // Single frame from 0 -> max at 60 Hz eases at base_rate * scale.
        let sniper_one = strafe_lean_step_for(0.0, max, dt, "sniper");
        let rifle_one = strafe_lean_step_for(0.0, max, dt, "rifle");
        let smg_one = strafe_lean_step_for(0.0, max, dt, "smg");
        let want_sniper_one = max * (base * 0.85) / 60.0;
        let want_rifle_one = max * (base / 60.0);
        let want_smg_one = max * (base * 1.25) / 60.0;
        assert!(
            (sniper_one - want_sniper_one).abs() < 1e-8,
            "sniper one {sniper_one} vs {want_sniper_one}"
        );
        assert!(
            (rifle_one - want_rifle_one).abs() < 1e-8,
            "rifle one {rifle_one} vs {want_rifle_one}"
        );
        assert!(
            (smg_one - want_smg_one).abs() < 1e-8,
            "smg one {smg_one} vs {want_smg_one}"
        );
        // From 0.4 * max toward max at 30 Hz: heavier guns ease less far.
        let step_30 = 1.0_f32 / 30.0;
        let sniper_mid = strafe_lean_step_for(0.4 * max, max, step_30, "sniper");
        let rifle_mid = strafe_lean_step_for(0.4 * max, max, step_30, "rifle");
        let smg_mid = strafe_lean_step_for(0.4 * max, max, step_30, "smg");
        let want_sniper_mid = 0.4 * max + 0.6 * max * (base * 0.85) / 30.0;
        let want_rifle_mid = 0.4 * max + 0.6 * max * (base / 30.0);
        let want_smg_mid = 0.4 * max + 0.6 * max * (base * 1.25) / 30.0;
        assert!(
            (sniper_mid - want_sniper_mid).abs() < 1e-8,
            "sniper mid {sniper_mid} vs {want_sniper_mid}"
        );
        assert!(
            (rifle_mid - want_rifle_mid).abs() < 1e-8,
            "rifle mid {rifle_mid} vs {want_rifle_mid}"
        );
        assert!(
            (smg_mid - want_smg_mid).abs() < 1e-8,
            "smg mid {smg_mid} vs {want_smg_mid}"
        );
        let all_ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        // Large dt lands exactly on the target for every id.
        for id in all_ids {
            assert_eq!(strafe_lean_step_for(0.0, max, 10.0, id), max, "id {id:?}");
            assert_eq!(strafe_lean_step_for(max, 0.0, 10.0, id), 0.0, "id {id:?}");
            assert_eq!(strafe_lean_step_for(0.0, -max, 10.0, id), -max, "id {id:?}");
        }
        // Non-finite or non-positive dt returns clamped current unchanged.
        for id in all_ids {
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    strafe_lean_step_for(0.4 * max, max, bad_dt, id),
                    0.4 * max,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    strafe_lean_step_for(max * 2.0, 0.0, bad_dt, id),
                    max,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    strafe_lean_step_for(-max * 2.0, 0.0, bad_dt, id),
                    -max,
                    "id {id:?} dt {bad_dt}"
                );
            }
        }
        // Non-finite current snaps to the clamped finite target, or to 0.0
        // when the target is non-finite too.
        for id in all_ids {
            let snapped = strafe_lean_step_for(f32::NAN, 0.6 * max, dt, id);
            assert!(
                (snapped - 0.6 * max).abs() < 1e-8,
                "id {id:?} nan current gave {snapped}"
            );
            assert_eq!(
                strafe_lean_step_for(f32::NAN, f32::NAN, dt, id),
                0.0,
                "id {id:?}"
            );
        }
        // Non-finite target leaves current unchanged (clamped).
        for id in all_ids {
            for bad_target in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let held = strafe_lean_step_for(0.4 * max, bad_target, dt, id);
                assert!(
                    (held - 0.4 * max).abs() < 1e-8,
                    "id {id:?} target {bad_target} gave {held}"
                );
            }
        }
        // 120-frame 60 Hz ease in then out: finite, bounded, monotonic, ends
        // within 1e-3 of the target and back at rest, deterministic, and SMG
        // reaches 90% quicker than the rifle which is quicker than the sniper.
        let mut nine_frames: Vec<(&str, usize)> = Vec::new();
        for id in all_ids {
            let mut lean = 0.0_f32;
            let mut rise = Vec::new();
            let mut reached_90 = None;
            for frame in 1..=120 {
                let before = lean;
                lean = strafe_lean_step_for(lean, max, dt, id);
                assert_eq!(
                    lean.to_bits(),
                    strafe_lean_step_for(before, max, dt, id).to_bits(),
                    "id {id:?} frame {frame} nondeterministic"
                );
                assert!(lean.is_finite(), "id {id:?} frame {frame} gave {lean}");
                assert!(
                    (-max..=max).contains(&lean),
                    "id {id:?} frame {frame} gave {lean}"
                );
                assert!(
                    lean >= before,
                    "id {id:?} frame {frame} fell: {lean} < {before}"
                );
                if lean >= 0.9 * max && reached_90.is_none() {
                    reached_90 = Some(frame);
                }
                rise.push(lean);
            }
            let frames = reached_90.expect("reached 90% of max");
            nine_frames.push((id, frames));
            assert!(
                (lean - max).abs() < 1e-3,
                "id {id:?} after 120 rise frames was {lean}"
            );
            // Replay produces the identical bit pattern.
            let mut replay = 0.0_f32;
            for (frame, expected) in (1..=120).zip(rise.iter()) {
                replay = strafe_lean_step_for(replay, max, dt, id);
                assert_eq!(
                    replay.to_bits(),
                    expected.to_bits(),
                    "id {id:?} replay frame {frame}"
                );
            }
            // Ease back out toward upright.
            let mut decay = Vec::new();
            let mut last = lean;
            for frame in 1..=120 {
                let before = lean;
                lean = strafe_lean_step_for(lean, 0.0, dt, id);
                assert_eq!(
                    lean.to_bits(),
                    strafe_lean_step_for(before, 0.0, dt, id).to_bits(),
                    "id {id:?} decay frame {frame} nondeterministic"
                );
                assert!(
                    lean.is_finite(),
                    "id {id:?} decay frame {frame} gave {lean}"
                );
                assert!(
                    (-max..=max).contains(&lean),
                    "id {id:?} decay frame {frame} gave {lean}"
                );
                assert!(
                    lean <= last,
                    "id {id:?} decay frame {frame} rose: {lean} > {last}"
                );
                last = lean;
                decay.push(lean);
            }
            assert!(
                lean.abs() < 1e-3,
                "id {id:?} after 120 decay frames was {lean}"
            );
            // Decay replay is bit-identical too.
            let mut replay_decay = rise[rise.len() - 1];
            for (frame, expected) in (1..=120).zip(decay.iter()) {
                replay_decay = strafe_lean_step_for(replay_decay, 0.0, dt, id);
                assert_eq!(
                    replay_decay.to_bits(),
                    expected.to_bits(),
                    "id {id:?} decay replay frame {frame}"
                );
            }
        }
        let frames_for = |id: &str| -> usize {
            nine_frames
                .iter()
                .find(|(wid, _)| *wid == id)
                .map(|(_, f)| *f)
                .expect("id sampled")
        };
        let smg_frames = frames_for("smg");
        let rifle_frames = frames_for("rifle");
        let sniper_frames = frames_for("sniper");
        assert_eq!(smg_frames, 12, "smg frames {smg_frames}");
        assert_eq!(rifle_frames, 15, "rifle frames {rifle_frames}");
        assert_eq!(sniper_frames, 17, "sniper frames {sniper_frames}");
        assert!(
            smg_frames < rifle_frames,
            "smg {smg_frames} rifle {rifle_frames}"
        );
        assert!(
            rifle_frames < sniper_frames,
            "rifle {rifle_frames} sniper {sniper_frames}"
        );
    }

    #[test]
    fn dry_fire_kick_decay_and_offset_guards() {
        // Sanity on the constants themselves: all positive and finite.
        for &c in &[DRY_FIRE_KICK_DECAY_PER_S, DRY_FIRE_DIP_M, DRY_FIRE_BACK_M] {
            assert!(c.is_finite() && c > 0.0, "constant {c}");
        }
        assert_eq!(DRY_FIRE_KICK_DECAY_PER_S, 7.0);

        // A full kick decays to ~0 in 1/7 s.
        let gone = dry_fire_kick_decay(1.0, 1.0 / 7.0);
        assert!(gone.abs() < 1e-6, "1/7 s gave {gone}");
        assert!(gone >= 0.0);

        // One 60 Hz frame removes exactly 7/60 from a full kick.
        let one = dry_fire_kick_decay(1.0, 1.0 / 60.0);
        let expected = 1.0 - 7.0 / 60.0;
        assert!((one - expected).abs() < 1e-6, "1/60 s gave {one}");

        // dt 0 or negative dt leaves a finite kick unchanged (clamped).
        for &dt in &[0.0_f32, -0.0, -1.0, -1.0 / 60.0] {
            assert_eq!(dry_fire_kick_decay(0.4, dt), 0.4, "dt {dt}");
            assert_eq!(dry_fire_kick_decay(1.0, dt), 1.0, "dt {dt}");
        }
        // Non-finite dt also leaves a finite kick unchanged (clamped).
        for &bad_dt in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(dry_fire_kick_decay(0.4, bad_dt), 0.4, "dt {bad_dt}");
            assert_eq!(dry_fire_kick_decay(1.5, bad_dt), 1.0, "dt {bad_dt}");
            assert_eq!(dry_fire_kick_decay(-0.5, bad_dt), 0.0, "dt {bad_dt}");
        }
        // NaN / Inf kick resets to exactly 0.0.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(dry_fire_kick_decay(bad, 1.0 / 60.0), 0.0, "kick {bad}");
            assert_eq!(dry_fire_kick_decay(bad, 0.0), 0.0, "kick {bad} dt 0");
        }
        // Out-of-range finite kick clamps to 0..=1 before decaying.
        assert_eq!(dry_fire_kick_decay(1.5, 0.0), 1.0);
        assert!((dry_fire_kick_decay(1.5, 1.0 / 7.0)).abs() < 1e-6);
        assert_eq!(dry_fire_kick_decay(-0.3, 0.0), 0.0);
        assert_eq!(dry_fire_kick_decay(-0.3, 0.5), 0.0);
        // Never negative and always finite across a sweep of inputs.
        for &kick in &[-10.0_f32, -0.5, 0.0, 0.01, 0.25, 0.5, 0.9, 1.0, 1.5, 1e30] {
            for &dt in &[-1.0_f32, 0.0, 1e-4, 1.0 / 60.0, 0.1, 1.0, 100.0] {
                let v = dry_fire_kick_decay(kick, dt);
                assert!(
                    v.is_finite() && (0.0..=1.0).contains(&v),
                    "{kick}/{dt} -> {v}"
                );
            }
        }

        // Offset: resting 0.0 gives exactly (0.0, 0.0).
        assert_eq!(dry_fire_kick_offset(0.0), (0.0, 0.0));
        // Full kick gives exactly the configured dip and back pull.
        assert_eq!(dry_fire_kick_offset(1.0), (DRY_FIRE_DIP_M, DRY_FIRE_BACK_M));
        // Half kick gives half of each within 1e-6.
        let (half_down, half_back) = dry_fire_kick_offset(0.5);
        assert!((half_down - DRY_FIRE_DIP_M * 0.5).abs() < 1e-6);
        assert!((half_back - DRY_FIRE_BACK_M * 0.5).abs() < 1e-6);
        // Out-of-range finite clamps: negative -> zero, above one -> full.
        assert_eq!(dry_fire_kick_offset(-1.0), (0.0, 0.0));
        assert_eq!(dry_fire_kick_offset(2.0), (DRY_FIRE_DIP_M, DRY_FIRE_BACK_M));
        // Non-finite kicks never reach the viewmodel offset.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(dry_fire_kick_offset(bad), (0.0, 0.0), "kick {bad}");
        }
        // Offset sweep: always finite and non-negative.
        for &kick in &[-10.0_f32, -0.25, 0.0, 0.1, 0.5, 0.75, 1.0, 1.25, 1e30] {
            let (down, back) = dry_fire_kick_offset(kick);
            assert!(
                down.is_finite() && back.is_finite() && down >= 0.0 && back >= 0.0,
                "{kick} -> ({down}, {back})"
            );
        }
    }

    #[test]
    fn dry_fire_kick_simulation_settles() {
        let dt = 1.0 / 60.0;
        // A dry-fire edge sets the weight to full.
        let mut kick = 1.0_f32;
        // At the peak the offset is the full dip + back pull.
        assert_eq!(
            dry_fire_kick_offset(kick),
            (DRY_FIRE_DIP_M, DRY_FIRE_BACK_M)
        );
        let mut prev = kick;
        let mut settled_at = None;
        for i in 0..20 {
            kick = dry_fire_kick_decay(kick, dt);
            assert!(kick.is_finite(), "frame {i} gave {kick}");
            assert!(kick >= 0.0, "frame {i} went negative: {kick}");
            assert!(kick <= prev, "frame {i} rose: {kick} > {prev}");
            prev = kick;
            if kick == 0.0 {
                settled_at = Some(i + 1);
                break;
            }
        }
        let frames = settled_at.expect("kick did not settle to exactly 0.0 within 20 frames");
        assert!(frames <= 20, "settled after {frames} frames");
        // At rest the offset is exactly zero, so the weapon pose is unchanged.
        assert_eq!(dry_fire_kick_offset(kick), (0.0, 0.0));
        // A fresh dry-fire edge after settling decays again the same way.
        kick = 1.0;
        assert!(kick > 0.0);
        let mut prev = kick;
        for i in 0..20 {
            kick = dry_fire_kick_decay(kick, dt);
            assert!(
                kick.is_finite() && kick >= 0.0 && kick <= prev,
                "frame {i} gave {kick}"
            );
            prev = kick;
        }
        assert_eq!(kick, 0.0);
    }

    #[test]
    fn dry_fire_recovery_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(dry_fire_recovery_scale("rifle"), 1.0);
        assert_eq!(dry_fire_recovery_scale(""), 1.0);
        assert_eq!(dry_fire_recovery_scale("railgun"), 1.0);
        // Exact per-weapon recovery multipliers.
        let sniper = dry_fire_recovery_scale("sniper");
        let shotgun = dry_fire_recovery_scale("shotgun");
        let lmg = dry_fire_recovery_scale("lmg");
        let smg = dry_fire_recovery_scale("smg");
        let rifle = dry_fire_recovery_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        // Every id is finite, positive and bounded in [0.8, 1.3].
        for (id, s) in [
            ("sniper", sniper),
            ("shotgun", shotgun),
            ("lmg", lmg),
            ("rifle", rifle),
            ("smg", smg),
            ("", dry_fire_recovery_scale("")),
            ("railgun", dry_fire_recovery_scale("railgun")),
        ] {
            assert!(s.is_finite() && s > 0.0, "{id} recovery scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id} recovery scale {s}");
        }
        // Ordering: the SMG snaps back quickest, heavy guns settle slower.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded recovery
        // multiplier; the rifle id is the 1.0 baseline.
        for w in weapon_catalog() {
            let s = dry_fire_recovery_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} recovery scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} recovery scale {s}", w.id);
            if w.id == "rifle" {
                assert_eq!(s, 1.0, "rifle recovery scale {s}");
            }
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(dry_fire_recovery_scale(id), dry_fire_recovery_scale(id));
        }
    }

    #[test]
    fn dry_fire_kick_decay_for_scales_rate_and_guards() {
        let base = DRY_FIRE_KICK_DECAY_PER_S;
        assert!((base - 7.0).abs() < 1e-6, "base decay {base}");
        let dt = 1.0_f32 / 60.0;
        // One 60 Hz frame decays at the base rate scaled per weapon.
        let rifle = dry_fire_kick_decay_for(1.0, dt, "rifle");
        assert!((rifle - (1.0 - 7.0 / 60.0)).abs() < 1e-5, "rifle {rifle}");
        let smg = dry_fire_kick_decay_for(1.0, dt, "smg");
        assert!((smg - (1.0 - 7.0 * 1.25 / 60.0)).abs() < 1e-5, "smg {smg}");
        let sniper = dry_fire_kick_decay_for(1.0, dt, "sniper");
        assert!(
            (sniper - (1.0 - 7.0 * 0.85 / 60.0)).abs() < 1e-5,
            "sniper {sniper}"
        );
        let shotgun = dry_fire_kick_decay_for(1.0, dt, "shotgun");
        assert!(
            (shotgun - (1.0 - 7.0 * 0.9 / 60.0)).abs() < 1e-5,
            "shotgun {shotgun}"
        );
        let lmg = dry_fire_kick_decay_for(1.0, dt, "lmg");
        assert!((lmg - (1.0 - 7.0 * 0.95 / 60.0)).abs() < 1e-5, "lmg {lmg}");
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        // A large dt floors at exactly zero.
        for id in ids {
            assert_eq!(dry_fire_kick_decay_for(1.0, 10.0, id), 0.0, "{id}");
            // Non-finite or non-positive dt leaves the clamped kick as is.
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let full = dry_fire_kick_decay_for(1.0, bad_dt, id);
                assert!((full - 1.0).abs() < 1e-6, "{id} dt {bad_dt}: {full}");
                let mid = dry_fire_kick_decay_for(0.4, bad_dt, id);
                assert!((mid - 0.4).abs() < 1e-6, "{id} dt {bad_dt}: {mid}");
            }
            // Non-finite kick resets to zero.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(dry_fire_kick_decay_for(bad, dt, id), 0.0, "{id} kick {bad}");
            }
        }
        // Zero and negative kick stay zero.
        for id in ids {
            assert_eq!(dry_fire_kick_decay_for(0.0, dt, id), 0.0, "{id}");
            assert_eq!(dry_fire_kick_decay_for(-0.5, dt, id), 0.0, "{id}");
        }
        // Kick above range clamps to 1.0 before decaying: with dt = 1/60 the
        // rifle loses 7/60, leaving 0.8833333.
        let clamped = dry_fire_kick_decay_for(1.5, dt, "rifle");
        assert!(
            (clamped - (1.0 - 7.0 / 60.0)).abs() < 1e-5,
            "clamped {clamped}"
        );
        // Full sweep: 100 frames at 60 Hz from a full kick weight.
        for id in ids {
            let mut kick = 1.0_f32;
            let mut prev = kick;
            for frame in 1..=100 {
                kick = dry_fire_kick_decay_for(kick, dt, id);
                assert!(kick.is_finite(), "{id} frame {frame}: {kick}");
                assert!(kick <= prev, "{id} frame {frame} rose");
                assert!(
                    (0.0..=1.0).contains(&kick),
                    "{id} frame {frame}: {kick} outside [0, 1]"
                );
                assert_eq!(
                    dry_fire_kick_decay_for(prev, dt, id),
                    kick,
                    "{id} frame {frame} not deterministic"
                );
                if frame >= 30 {
                    assert_eq!(kick, 0.0, "{id} frame {frame}: {kick}");
                }
                prev = kick;
            }
            assert_eq!(kick, 0.0, "{id} never settled");
        }
    }

    #[test]
    fn viewmodel_dry_fire_scale_per_weapon_and_catalog() {
        // Rifle is the baseline and unknown/empty ids fall back to it.
        assert_eq!(viewmodel_dry_fire_scale("rifle"), 1.0);
        assert_eq!(viewmodel_dry_fire_scale(""), 1.0);
        assert_eq!(viewmodel_dry_fire_scale("plasma-launcher"), 1.0);

        // Heavy guns click deeper, SMG shallower.
        let sniper = viewmodel_dry_fire_scale("sniper");
        let lmg = viewmodel_dry_fire_scale("lmg");
        let shotgun = viewmodel_dry_fire_scale("shotgun");
        let smg = viewmodel_dry_fire_scale("smg");
        let rifle = viewmodel_dry_fire_scale("rifle");
        assert!((sniper - 1.25).abs() < 1e-6);
        assert!((lmg - 1.15).abs() < 1e-6);
        assert!((shotgun - 1.1).abs() < 1e-6);
        assert!((smg - 0.85).abs() < 1e-6);

        // Strict ordering from lightest to heaviest click.
        assert!(smg < rifle);
        assert!(rifle < shotgun);
        assert!(shotgun < lmg);
        assert!(lmg < sniper);

        // Every catalog weapon gets a finite, positive, bounded multiplier.
        for w in weapon_catalog() {
            let s = viewmodel_dry_fire_scale(&w.id);
            assert!(
                s.is_finite() && s > 0.0 && (0.5..=1.5).contains(&s),
                "{} gave {s}",
                w.id
            );
            // Deterministic.
            assert_eq!(s, viewmodel_dry_fire_scale(&w.id));
        }
        // Deterministic for arbitrary ids too.
        for id in ["", "rifle", "sniper", "lmg", "shotgun", "smg", "unknown"] {
            assert_eq!(viewmodel_dry_fire_scale(id), viewmodel_dry_fire_scale(id));
        }
    }

    #[test]
    fn viewmodel_dry_fire_offset_scales_per_weapon_and_guards() {
        // Resting kick 0.0 gives exactly (0.0, 0.0) for every catalog weapon.
        for w in weapon_catalog() {
            assert_eq!(
                viewmodel_dry_fire_offset(0.0, &w.id),
                (0.0, 0.0),
                "{}",
                w.id
            );
        }
        // Negative kick clamps to zero exactly.
        for w in weapon_catalog() {
            assert_eq!(viewmodel_dry_fire_offset(-0.5, &w.id), (0.0, 0.0));
        }
        // Non-finite kicks never reach the viewmodel offset.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for w in weapon_catalog() {
                assert_eq!(
                    viewmodel_dry_fire_offset(bad, &w.id),
                    (0.0, 0.0),
                    "kick {bad} {}",
                    w.id
                );
            }
        }

        // Full kick scales both dip and back pull by the weapon multiplier.
        for id in [
            "rifle",
            "sniper",
            "lmg",
            "shotgun",
            "smg",
            "plasma-launcher",
        ] {
            let scale = viewmodel_dry_fire_scale(id);
            let (down, back) = viewmodel_dry_fire_offset(1.0, id);
            assert!(
                (down - DRY_FIRE_DIP_M * scale).abs() < 1e-6,
                "{id} down {down}"
            );
            assert!(
                (back - DRY_FIRE_BACK_M * scale).abs() < 1e-6,
                "{id} back {back}"
            );
            // Half kick gives half of the full-kick values.
            let (half_down, half_back) = viewmodel_dry_fire_offset(0.5, id);
            assert!(
                (half_down - down * 0.5).abs() < 1e-6,
                "{id} half down {half_down}"
            );
            assert!(
                (half_back - back * 0.5).abs() < 1e-6,
                "{id} half back {half_back}"
            );
            // Above-one kick clamps to the full-kick values.
            let (over_down, over_back) = viewmodel_dry_fire_offset(2.0, id);
            assert!(
                (over_down - down).abs() < 1e-6,
                "{id} over down {over_down}"
            );
            assert!(
                (over_back - back).abs() < 1e-6,
                "{id} over back {over_back}"
            );
        }

        // At full kick sniper clicks deeper than rifle, which is deeper than smg.
        let (sniper_down, sniper_back) = viewmodel_dry_fire_offset(1.0, "sniper");
        let (rifle_down, rifle_back) = viewmodel_dry_fire_offset(1.0, "rifle");
        let (smg_down, smg_back) = viewmodel_dry_fire_offset(1.0, "smg");
        assert!(sniper_down > rifle_down && sniper_back > rifle_back);
        assert!(rifle_down > smg_down && rifle_back > smg_back);
        // Sniper/SMG amplitude ratio matches their scale ratio.
        let expected_ratio = 1.25 / 0.85;
        assert!((sniper_down / smg_down - expected_ratio).abs() < 1e-4);
        assert!((sniper_back / smg_back - expected_ratio).abs() < 1e-4);

        // Sweep kick 0..=1 for sniper and smg: finite, non-negative, bounded,
        // and equal to the unscaled offset times the weapon scale.
        for id in ["sniper", "smg"] {
            let scale = viewmodel_dry_fire_scale(id);
            for i in 0..=100 {
                let kick = i as f32 / 100.0;
                let (down, back) = viewmodel_dry_fire_offset(kick, id);
                assert!(
                    down.is_finite() && back.is_finite() && down >= 0.0 && back >= 0.0,
                    "{id}/{kick} -> ({down}, {back})"
                );
                assert!(
                    down <= DRY_FIRE_DIP_M * 1.5 + 1e-6,
                    "{id}/{kick} down {down}"
                );
                assert!(
                    back <= DRY_FIRE_BACK_M * 1.5 + 1e-6,
                    "{id}/{kick} back {back}"
                );
                let (base_down, base_back) = dry_fire_kick_offset(kick);
                assert!(
                    (down - base_down * scale).abs() < 1e-6,
                    "{id}/{kick} down {down}"
                );
                assert!(
                    (back - base_back * scale).abs() < 1e-6,
                    "{id}/{kick} back {back}"
                );
                // Deterministic.
                let again = viewmodel_dry_fire_offset(kick, id);
                assert_eq!((down, back), again);
            }
            // Rifle result equals the unscaled offset.
            for i in 0..=100 {
                let kick = i as f32 / 100.0;
                let (down, back) = viewmodel_dry_fire_offset(kick, "rifle");
                let (base_down, base_back) = dry_fire_kick_offset(kick);
                assert!((down - base_down).abs() < 1e-6, "rifle/{kick} down {down}");
                assert!((back - base_back).abs() < 1e-6, "rifle/{kick} back {back}");
            }
        }
    }

    #[test]
    fn hit_flinch_helpers_guard_and_sign() {
        // Constants are sane, positive and finite.
        for c in [
            HIT_FLINCH_PITCH_RAD,
            HIT_FLINCH_ROLL_RAD,
            HIT_FLINCH_DECAY_PER_S,
        ] {
            assert!(c.is_finite() && c > 0.0, "constant {c}");
        }
        assert_eq!(HIT_FLINCH_PITCH_RAD, 0.012);
        assert_eq!(HIT_FLINCH_ROLL_RAD, 0.008);
        assert_eq!(HIT_FLINCH_DECAY_PER_S, 6.0);
        // Rest: zero flinch -> exactly zero offsets.
        assert_eq!(hit_flinch_pitch(0.0), 0.0);
        assert_eq!(hit_flinch_roll(0.0), 0.0);
        // Full flinch: pitch kicks downward (negative), roll is positive.
        assert_eq!(hit_flinch_pitch(1.0), -HIT_FLINCH_PITCH_RAD);
        assert_eq!(hit_flinch_roll(1.0), HIT_FLINCH_ROLL_RAD);
        assert!(hit_flinch_pitch(1.0) < 0.0);
        // Half flinch -> half the peak in magnitude.
        assert!((hit_flinch_pitch(0.5) - (-HIT_FLINCH_PITCH_RAD * 0.5)).abs() < 1e-6);
        assert!((hit_flinch_roll(0.5) - HIT_FLINCH_ROLL_RAD * 0.5).abs() < 1e-6);
        // Negative flinch clamps to zero offsets.
        for &neg in &[-0.001_f32, -0.5, -10.0, -1e30] {
            assert_eq!(hit_flinch_pitch(neg), 0.0, "pitch for {neg}");
            assert_eq!(hit_flinch_roll(neg), 0.0, "roll for {neg}");
        }
        // Above-range flinch clamps to the full kick.
        for &big in &[1.001_f32, 1.5, 10.0, 1e30] {
            assert_eq!(hit_flinch_pitch(big), -HIT_FLINCH_PITCH_RAD, "pitch {big}");
            assert_eq!(hit_flinch_roll(big), HIT_FLINCH_ROLL_RAD, "roll {big}");
        }
        // Non-finite flinch never reaches the camera rotation or decays.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hit_flinch_pitch(bad), 0.0, "pitch for {bad}");
            assert_eq!(hit_flinch_roll(bad), 0.0, "roll for {bad}");
            assert_eq!(hit_flinch_decay(bad, 1.0 / 60.0), 0.0, "decay for {bad}");
            assert_eq!(hit_flinch_decay(bad, 0.0), 0.0, "decay for {bad} dt 0");
        }
        // Linear decay: 6/60 = 0.1 removed per 60 Hz frame.
        let one = hit_flinch_decay(1.0, 1.0 / 60.0);
        assert!((one - 0.9).abs() < 1e-6, "1/60 s gave {one}");
        // dt 0, negative, or non-finite leaves the clamped flinch unchanged.
        for &bad_dt in &[
            0.0_f32,
            -0.0,
            -1.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(hit_flinch_decay(0.4, bad_dt), 0.4, "dt {bad_dt}");
            assert_eq!(hit_flinch_decay(1.5, bad_dt), 1.0, "dt {bad_dt}");
            assert_eq!(hit_flinch_decay(-0.5, bad_dt), 0.0, "dt {bad_dt}");
        }
        // Floors at zero and never leaves 0..=1.
        assert_eq!(hit_flinch_decay(0.05, 1.0), 0.0);
        assert_eq!(hit_flinch_decay(1.0, 100.0), 0.0);
        for &(f, dt) in &[
            (1.0_f32, 1.0 / 60.0_f32),
            (0.4, 0.03),
            (1.5, 0.5),
            (-0.5, 0.5),
            (0.05, 1.0),
        ] {
            let v = hit_flinch_decay(f, dt);
            assert!(
                v.is_finite() && (0.0..=1.0).contains(&v),
                "{f},{dt} gave {v}"
            );
        }
    }

    #[test]
    fn hit_flinch_simulation_60hz_settles_to_zero() {
        let dt = 1.0 / 60.0;
        // A health-damage ack sets the weight to full; the first camera frame
        // sees the full downward pitch kick and tiny roll.
        let mut flinch = 1.0_f32;
        assert_eq!(hit_flinch_pitch(flinch), -HIT_FLINCH_PITCH_RAD);
        assert_eq!(hit_flinch_roll(flinch), HIT_FLINCH_ROLL_RAD);
        let mut prev = flinch;
        let mut settled_at = None;
        for i in 0..12 {
            flinch = hit_flinch_decay(flinch, dt);
            assert!(flinch.is_finite(), "frame {i} gave {flinch}");
            assert!(flinch >= 0.0, "frame {i} went negative: {flinch}");
            assert!(flinch <= prev, "frame {i} rose: {flinch} > {prev}");
            prev = flinch;
            if flinch == 0.0 {
                settled_at = Some(i + 1);
                break;
            }
        }
        let frames = settled_at.expect("flinch did not settle to exactly 0.0 within 12 frames");
        assert!(frames <= 12, "settled after {frames} frames");
        // At rest both offsets are exactly zero, leaving rotation unchanged.
        assert_eq!(hit_flinch_pitch(flinch), 0.0);
        assert_eq!(hit_flinch_roll(flinch), 0.0);
        // A second hit mid-match kicks back to full and decays again.
        flinch = 1.0;
        assert_eq!(hit_flinch_pitch(flinch), -HIT_FLINCH_PITCH_RAD);
        assert_eq!(hit_flinch_roll(flinch), HIT_FLINCH_ROLL_RAD);
        let mut prev = flinch;
        for i in 0..12 {
            flinch = hit_flinch_decay(flinch, dt);
            assert!(
                flinch.is_finite() && flinch >= 0.0 && flinch <= prev,
                "frame {i} gave {flinch}"
            );
            prev = flinch;
            if flinch == 0.0 {
                assert_eq!(hit_flinch_pitch(flinch), 0.0);
                assert_eq!(hit_flinch_roll(flinch), 0.0);
                break;
            }
        }
        assert_eq!(flinch, 0.0);
    }

    #[test]
    fn camera_offset_weights_eased_settle_smoothly() {
        type EaseFn = fn(f32) -> f32;
        let helpers: [(&str, EaseFn); 3] = [
            ("cam_punch", cam_punch_weight_eased),
            ("hit_flinch", hit_flinch_weight_eased),
            ("land_dip", land_dip_weight_eased),
        ];
        for (name, ease) in helpers {
            // Non-finite weights map to exactly zero.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(ease(bad), 0.0, "{name} non-finite {bad}");
            }
            // Guards at the endpoints keep exact 0.0 / 1.0.
            for w in [0.0_f32, -0.5] {
                assert_eq!(ease(w), 0.0, "{name} at or below rest {w}");
            }
            for w in [1.0_f32, 1.5] {
                assert_eq!(ease(w), 1.0, "{name} at or above full {w}");
            }
            // Smoothstep preserves midpoint and pins the quarter points.
            let quarter = ease(0.25);
            assert!(
                (quarter - 0.15625).abs() < 1e-6,
                "{name} quarter gave {quarter}"
            );
            let mid = ease(0.5);
            assert!((mid - 0.5).abs() < 1e-6, "{name} midpoint gave {mid}");
            let three_quarter = ease(0.75);
            assert!(
                (three_quarter - 0.84375).abs() < 1e-6,
                "{name} three-quarter gave {three_quarter}"
            );
            // 100-sample sweep: finite, bounded, non-decreasing, deterministic.
            let mut prev = 0.0_f32;
            for i in 0..100 {
                let w = i as f32 / 99.0;
                let v = ease(w);
                assert!(v.is_finite(), "{name} sample {i} non-finite {v}");
                assert!(
                    (-1e-5..=1.0 + 1e-5).contains(&v),
                    "{name} sample {i} out of bounds {v}"
                );
                assert!(v >= prev - 1e-5, "{name} sample {i} fell: {v} < {prev}");
                assert_eq!(
                    v.to_bits(),
                    ease(w).to_bits(),
                    "{name} sample {i} nondeterministic"
                );
                prev = v;
            }
        }
    }

    #[test]
    fn camera_offset_weights_eased_match_legacy_and_smoothstep_offsets() {
        type EaseFn = fn(f32) -> f32;
        let helpers: [(&str, EaseFn); 3] = [
            ("cam_punch", cam_punch_weight_eased),
            ("hit_flinch", hit_flinch_weight_eased),
            ("land_dip", land_dip_weight_eased),
        ];
        for (name, ease) in helpers {
            // Endpoints match the clamped legacy weight.
            for w in [0.0_f32, -0.5, 1.0, 1.5] {
                assert!(
                    (ease(w) - w.clamp(0.0, 1.0)).abs() < 1e-6,
                    "{name} endpoint {w} gave {}",
                    ease(w)
                );
            }
            assert!(
                (ease(0.5) - 0.5_f32.clamp(0.0, 1.0)).abs() < 1e-6,
                "{name} midpoint drifted"
            );
            // Soft lower quarter, early upper three-quarter versus linear.
            assert!(
                ease(0.25) <= 0.25_f32 - 1e-3,
                "{name} lower quarter not softened: {}",
                ease(0.25)
            );
            assert!(
                ease(0.75) >= 0.75_f32 + 1e-3,
                "{name} upper three-quarter not raised: {}",
                ease(0.75)
            );
            assert_eq!(
                ease(0.3).to_bits(),
                ease(0.3).to_bits(),
                "{name} nondeterministic at 0.3"
            );
        }

        let pitch_max = CAM_PUNCH_PITCH_RAD;
        let punch_roll_max = CAM_PUNCH_ROLL_RAD;
        let flinch_pitch_max = HIT_FLINCH_PITCH_RAD;
        let flinch_roll_max = HIT_FLINCH_ROLL_RAD;
        let dip_max = LAND_DIP_MAX_M;
        let low = 0.15625_f32;
        let high = 0.84375_f32;
        assert!((pitch_max - 0.014).abs() < 1e-7);
        assert!((punch_roll_max - 0.006).abs() < 1e-7);
        assert!((flinch_pitch_max - 0.012).abs() < 1e-7);
        assert!((flinch_roll_max - 0.008).abs() < 1e-7);
        assert!((dip_max - 0.07).abs() < 1e-7);

        // Composed camera offsets use the eased display weight.
        let punch_pitch = camera_punch_pitch(cam_punch_weight_eased(0.25));
        assert!(
            (punch_pitch - pitch_max * low).abs() < 1e-7,
            "punch pitch {punch_pitch}"
        );
        assert!(punch_pitch < camera_punch_pitch(0.25));
        let punch_roll = camera_punch_roll(cam_punch_weight_eased(0.75));
        assert!(
            (punch_roll - punch_roll_max * high).abs() < 1e-7,
            "punch roll {punch_roll}"
        );
        let flinch_pitch = hit_flinch_pitch(hit_flinch_weight_eased(0.25));
        assert!(
            (flinch_pitch - (-flinch_pitch_max * low)).abs() < 1e-7,
            "flinch pitch {flinch_pitch}"
        );
        let flinch_roll = hit_flinch_roll(hit_flinch_weight_eased(0.75));
        assert!(
            (flinch_roll - flinch_roll_max * high).abs() < 1e-7,
            "flinch roll {flinch_roll}"
        );
        let dip_quarter = landing_dip_offset(land_dip_weight_eased(0.25));
        assert!(
            (dip_quarter - dip_max * low).abs() < 1e-6,
            "dip quarter {dip_quarter}"
        );
        let dip_three_quarter = landing_dip_offset(land_dip_weight_eased(0.75));
        assert!(
            (dip_three_quarter - dip_max * high).abs() < 1e-6,
            "dip three-quarter {dip_three_quarter}"
        );
        let sniper_extra = viewmodel_landing_offset(land_dip_weight_eased(0.75), "sniper");
        assert!(
            (sniper_extra - dip_max * high * 0.25).abs() < 1e-6,
            "sniper extra {sniper_extra}"
        );
        let smg_extra = viewmodel_landing_offset(land_dip_weight_eased(0.25), "smg");
        assert!(
            (smg_extra - dip_max * low * -0.15).abs() < 1e-6,
            "smg extra {smg_extra}"
        );
        // Rest gives exactly zero; full weight gives the full pitch kick.
        assert_eq!(camera_punch_pitch(cam_punch_weight_eased(0.0)), 0.0);
        let full_pitch = camera_punch_pitch(cam_punch_weight_eased(1.0));
        assert!(
            (full_pitch - pitch_max).abs() < 1e-7,
            "full punch pitch {full_pitch}"
        );
    }

    #[test]
    fn hit_flinch_kick_scales_with_health_drop_and_guards() {
        let min_kick = HIT_FLINCH_MIN_KICK;
        let full_frac = HIT_FLINCH_FULL_FRAC;
        assert!((min_kick - 0.35).abs() < 1e-6, "min_kick {min_kick}");
        assert!((full_frac - 0.25).abs() < 1e-6, "full_frac {full_frac}");
        assert!(min_kick.is_finite() && full_frac.is_finite());
        assert!(min_kick > 0.0 && min_kick < 1.0);
        assert!(full_frac > 0.0 && full_frac <= 1.0);
        // No drop -> exactly zero.
        assert_eq!(hit_flinch_kick(100.0, 100.0, 100.0), 0.0);
        // Chip hits ramp linearly from the minimum kick.
        let near = hit_flinch_kick(100.0, 99.9, 100.0);
        assert!((near - 0.3526).abs() < 1e-4, "chip 0.1 gave {near}");
        let small = hit_flinch_kick(100.0, 99.0, 100.0);
        assert!((small - 0.376).abs() < 1e-4, "chip 1.0 gave {small}");
        let mid = hit_flinch_kick(100.0, 90.0, 100.0);
        assert!((mid - 0.61).abs() < 1e-4, "drop 10 gave {mid}");
        // 25% or more of max health lost -> full 1.0 kick (clamped).
        for &now in &[75.0_f32, 50.0, 0.0] {
            let full = hit_flinch_kick(100.0, now, 100.0);
            assert!((full - 1.0).abs() < 1e-6, "now {now} gave {full}");
        }
        // Healing never kicks.
        assert_eq!(hit_flinch_kick(90.0, 100.0, 100.0), 0.0);
        // Non-finite inputs -> zero.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hit_flinch_kick(bad, 90.0, 100.0), 0.0, "prev {bad}");
            assert_eq!(hit_flinch_kick(100.0, bad, 100.0), 0.0, "now {bad}");
            assert_eq!(hit_flinch_kick(100.0, 90.0, bad), 0.0, "max {bad}");
        }
        // Non-positive max health -> zero.
        assert_eq!(hit_flinch_kick(100.0, 50.0, 0.0), 0.0);
        assert_eq!(hit_flinch_kick(100.0, 50.0, -5.0), 0.0);
        // Different max health scales the same absolute drop.
        let half_frac = hit_flinch_kick(200.0, 175.0, 200.0);
        assert!(
            (half_frac - 0.675).abs() < 1e-5,
            "200 drop 25 gave {half_frac}"
        );
        let full_200 = hit_flinch_kick(200.0, 150.0, 200.0);
        assert!((full_200 - 1.0).abs() < 1e-6, "200 drop 50 gave {full_200}");
        // Sweep: finite, bounded, monotonic, exact endpoints, deterministic.
        let mut prev_kick = 0.0_f32;
        for i in 0..100 {
            let drop = i as f32;
            let now = 100.0 - drop;
            let k = hit_flinch_kick(100.0, now, 100.0);
            assert!(
                k.is_finite() && (0.0..=1.0).contains(&k),
                "drop {drop} gave {k}"
            );
            assert!(k >= prev_kick, "drop {drop} fell: {k} < {prev_kick}");
            assert_eq!(
                k,
                hit_flinch_kick(100.0, now, 100.0),
                "nondeterministic at {drop}"
            );
            if drop == 0.0 {
                assert_eq!(k, 0.0);
            }
            if drop >= 25.0 {
                assert!((k - 1.0).abs() < 1e-6, "drop {drop} gave {k}");
            }
            prev_kick = k;
        }
    }

    #[test]
    fn impact_ramps_eased_settle_smoothly() {
        let min_vy = LAND_DIP_MIN_VY;
        let full_vy = LAND_DIP_FULL_VY;
        let min_kick = HIT_FLINCH_MIN_KICK;
        let full_frac = HIT_FLINCH_FULL_FRAC;
        let max_hp = 100.0_f32;
        assert!((min_vy - (-4.0)).abs() < 1e-6, "min_vy {min_vy}");
        assert!((full_vy - (-12.0)).abs() < 1e-6, "full_vy {full_vy}");
        assert!((min_kick - 0.35).abs() < 1e-6, "min_kick {min_kick}");
        assert!((full_frac - 0.25).abs() < 1e-6, "full_frac {full_frac}");

        // Landing dip: non-finite speeds never dip.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(landing_dip_scale_eased(bad), 0.0, "vy {bad}");
        }
        // At or above the threshold (including upward motion) -> zero.
        for &vy in &[min_vy, min_vy + 0.5, 0.0, 5.0] {
            assert_eq!(landing_dip_scale_eased(vy), 0.0, "vy {vy}");
        }
        assert!(
            (landing_dip_scale_eased(min_vy) - 0.0).abs() < 1e-6,
            "min threshold gave {}",
            landing_dip_scale_eased(min_vy)
        );
        // Full weight at and below the full-dip speed.
        for &vy in &[full_vy, full_vy - 8.0] {
            let s = landing_dip_scale_eased(vy);
            assert!((s - 1.0).abs() < 1e-6, "vy {vy} gave {s}");
        }
        // Midpoint preserved, gentle quarter softened, hard three-quarter
        // ramps sooner.
        let mid_vy = (min_vy + full_vy) * 0.5;
        let mid = landing_dip_scale_eased(mid_vy);
        assert!((mid - 0.5).abs() < 1e-5, "mid {mid_vy} gave {mid}");
        let quarter_vy = min_vy + (full_vy - min_vy) * 0.25;
        let quarter = landing_dip_scale_eased(quarter_vy);
        assert!(
            (quarter - 0.15625).abs() < 1e-5,
            "quarter {quarter_vy} gave {quarter}"
        );
        let three_quarter_vy = min_vy + (full_vy - min_vy) * 0.75;
        let three_quarter = landing_dip_scale_eased(three_quarter_vy);
        assert!(
            (three_quarter - 0.84375).abs() < 1e-5,
            "three-quarter {three_quarter_vy} gave {three_quarter}"
        );
        // Sweep from full speed up to the threshold: finite, bounded,
        // non-increasing as prev_vy rises (non-decreasing with descent speed),
        // deterministic.
        let mut prev = 1.0_f32;
        for i in 0..100 {
            let vy = full_vy + (min_vy - full_vy) * i as f32 / 99.0;
            let v = landing_dip_scale_eased(vy);
            assert!(v.is_finite(), "vy {vy} gave {v}");
            assert!((-1e-5..=1.0 + 1e-5).contains(&v), "vy {vy} gave {v}");
            assert!(v <= prev + 1e-5, "vy {vy} rose: {v} > {prev}");
            assert_eq!(
                v.to_bits(),
                landing_dip_scale_eased(vy).to_bits(),
                "nondeterministic at vy {vy}"
            );
            prev = v;
        }

        // Flinch: no drop and healing -> zero.
        assert_eq!(hit_flinch_kick_eased(100.0, 100.0, 100.0), 0.0);
        assert_eq!(hit_flinch_kick_eased(90.0, 100.0, 100.0), 0.0);
        // Non-finite inputs -> zero.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hit_flinch_kick_eased(bad, 90.0, max_hp), 0.0, "prev {bad}");
            assert_eq!(hit_flinch_kick_eased(100.0, bad, max_hp), 0.0, "now {bad}");
            assert_eq!(hit_flinch_kick_eased(100.0, 90.0, bad), 0.0, "max {bad}");
        }
        // Non-positive max health -> zero.
        for &bad_max in &[0.0_f32, -5.0] {
            assert_eq!(
                hit_flinch_kick_eased(100.0, 50.0, bad_max),
                0.0,
                "max {bad_max}"
            );
        }
        // Midpoint equal to the legacy ramp, chip softened, heavy hit ramps
        // faster.
        let half_now = max_hp * (1.0 - full_frac * 0.5);
        let half = hit_flinch_kick_eased(max_hp, half_now, max_hp);
        assert!(
            (half - 0.675).abs() < 1e-5,
            "half frac at now {half_now} gave {half}"
        );
        let quarter_now = max_hp * (1.0 - full_frac * 0.25);
        let quarter_kick = hit_flinch_kick_eased(max_hp, quarter_now, max_hp);
        assert!(
            (quarter_kick - 0.4515625).abs() < 1e-5,
            "quarter frac at now {quarter_now} gave {quarter_kick}"
        );
        let three_quarter_now = max_hp * (1.0 - full_frac * 0.75);
        let three_quarter_kick = hit_flinch_kick_eased(max_hp, three_quarter_now, max_hp);
        assert!(
            (three_quarter_kick - 0.8984375).abs() < 1e-5,
            "three-quarter frac at now {three_quarter_now} gave {three_quarter_kick}"
        );
        // At and past the full fraction -> clamped full 1.0.
        for &now in &[
            max_hp * (1.0 - full_frac),
            max_hp * (1.0 - 2.0 * full_frac),
            0.0,
        ] {
            let full = hit_flinch_kick_eased(max_hp, now, max_hp);
            assert!((full - 1.0).abs() < 1e-5, "full at now {now} gave {full}");
        }
        // Tiny drop stays essentially at the minimum kick.
        let tiny = hit_flinch_kick_eased(max_hp, max_hp - 1e-4, max_hp);
        assert!(
            tiny >= min_kick - 1e-6 && tiny <= min_kick + 1e-3,
            "tiny drop gave {tiny}"
        );
        // Sweep across lost-health fractions: finite, bounded, non-decreasing
        // with lost health, deterministic.
        let mut prev_kick = 0.0_f32;
        for i in 0..100 {
            let frac_i = full_frac * i as f32 / 99.0;
            let now = max_hp * (1.0 - frac_i);
            let k = hit_flinch_kick_eased(max_hp, now, max_hp);
            assert!(k.is_finite(), "frac {frac_i} gave {k}");
            assert!((0.0..=1.0 + 1e-5).contains(&k), "frac {frac_i} gave {k}");
            if frac_i == 0.0 {
                assert_eq!(k, 0.0, "no-drop sweep sample gave {k}");
            } else {
                assert!(
                    (min_kick - 1e-5..=1.0 + 1e-5).contains(&k),
                    "frac {frac_i} gave {k}"
                );
            }
            assert!(
                k >= prev_kick - 1e-5,
                "frac {frac_i} fell: {k} < {prev_kick}"
            );
            assert_eq!(
                k.to_bits(),
                hit_flinch_kick_eased(max_hp, now, max_hp).to_bits(),
                "nondeterministic at frac {frac_i}"
            );
            prev_kick = k;
        }
    }

    #[test]
    fn impact_ramps_eased_match_legacy_at_ends_and_soften_chips() {
        let min_vy = LAND_DIP_MIN_VY;
        let full_vy = LAND_DIP_FULL_VY;
        let min_kick = HIT_FLINCH_MIN_KICK;
        let full_frac = HIT_FLINCH_FULL_FRAC;
        let max_hp = 100.0_f32;
        assert!((min_kick - 0.35).abs() < 1e-6, "min_kick {min_kick}");

        // Landing endpoints and non-finite speeds match the legacy ramp.
        for &vy in &[
            min_vy,
            min_vy + 0.5,
            0.0,
            full_vy,
            full_vy - 1.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let eased = landing_dip_scale_eased(vy);
            let legacy = landing_dip_scale(vy);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "endpoint vy {vy}: eased {eased} legacy {legacy}"
            );
        }
        let mid_vy = (min_vy + full_vy) * 0.5;
        let mid_eased = landing_dip_scale_eased(mid_vy);
        let mid_legacy = landing_dip_scale(mid_vy);
        assert!(
            (mid_eased - mid_legacy).abs() < 1e-5,
            "mid vy {mid_vy}: eased {mid_eased} legacy {mid_legacy}"
        );
        let quarter_vy = min_vy + (full_vy - min_vy) * 0.25;
        let quarter_eased = landing_dip_scale_eased(quarter_vy);
        let quarter_legacy = landing_dip_scale(quarter_vy);
        assert!(
            quarter_eased <= quarter_legacy - 1e-3,
            "quarter vy {quarter_vy}: eased {quarter_eased} legacy {quarter_legacy}"
        );
        let three_quarter_vy = min_vy + (full_vy - min_vy) * 0.75;
        let three_quarter_eased = landing_dip_scale_eased(three_quarter_vy);
        let three_quarter_legacy = landing_dip_scale(three_quarter_vy);
        assert!(
            three_quarter_eased >= three_quarter_legacy + 1e-3,
            "three-quarter vy {three_quarter_vy}: eased {three_quarter_eased} legacy {three_quarter_legacy}"
        );

        // Flinch endpoints, guards and non-finite inputs match legacy.
        let flinch_cases = [
            (100.0_f32, 100.0_f32, 100.0_f32),
            (90.0, 100.0, 100.0),
            (max_hp, max_hp * (1.0 - full_frac), max_hp),
            (max_hp, max_hp * (1.0 - 2.0 * full_frac), max_hp),
            (f32::NAN, 90.0, max_hp),
            (100.0, f32::NAN, max_hp),
            (100.0, 90.0, f32::NAN),
            (100.0, 90.0, 0.0),
        ];
        for &(prev, now, max) in &flinch_cases {
            let eased = hit_flinch_kick_eased(prev, now, max);
            let legacy = hit_flinch_kick(prev, now, max);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "flinch ({prev}, {now}, {max}): eased {eased} legacy {legacy}"
            );
        }
        let mid_now = max_hp * (1.0 - full_frac * 0.5);
        let mid_eased_kick = hit_flinch_kick_eased(max_hp, mid_now, max_hp);
        let mid_legacy_kick = hit_flinch_kick(max_hp, mid_now, max_hp);
        assert!(
            (mid_eased_kick - mid_legacy_kick).abs() < 1e-5,
            "mid flinch at now {mid_now}: eased {mid_eased_kick} legacy {mid_legacy_kick}"
        );
        let quarter_now = max_hp * (1.0 - full_frac * 0.25);
        let quarter_eased_kick = hit_flinch_kick_eased(max_hp, quarter_now, max_hp);
        let quarter_legacy_kick = hit_flinch_kick(max_hp, quarter_now, max_hp);
        assert!(
            quarter_eased_kick <= quarter_legacy_kick - 1e-3,
            "quarter flinch at now {quarter_now}: eased {quarter_eased_kick} legacy {quarter_legacy_kick}"
        );
        let three_quarter_now = max_hp * (1.0 - full_frac * 0.75);
        let three_quarter_eased_kick = hit_flinch_kick_eased(max_hp, three_quarter_now, max_hp);
        let three_quarter_legacy_kick = hit_flinch_kick(max_hp, three_quarter_now, max_hp);
        assert!(
            three_quarter_eased_kick >= three_quarter_legacy_kick + 1e-3,
            "three-quarter flinch at now {three_quarter_now}: eased {three_quarter_eased_kick} legacy {three_quarter_legacy_kick}"
        );

        // Deterministic repeated calls.
        assert_eq!(
            landing_dip_scale_eased(-7.3).to_bits(),
            landing_dip_scale_eased(-7.3).to_bits()
        );
        assert_eq!(
            hit_flinch_kick_eased(120.0, 101.0, 120.0).to_bits(),
            hit_flinch_kick_eased(120.0, 101.0, 120.0).to_bits()
        );
    }

    #[test]
    fn hit_flinch_kick_feeds_pitch_and_roll_scaling() {
        // A chip hit gives a partial downward pitch and positive roll kick.
        let k = hit_flinch_kick(100.0, 99.0, 100.0);
        let pitch = hit_flinch_pitch(k);
        let roll = hit_flinch_roll(k);
        assert!(
            pitch < 0.0 && pitch > -HIT_FLINCH_PITCH_RAD,
            "pitch {pitch}"
        );
        assert!(roll > 0.0 && roll < HIT_FLINCH_ROLL_RAD, "roll {roll}");
        assert_eq!(pitch, hit_flinch_pitch(k));
        assert_eq!(roll, hit_flinch_roll(k));
        // Full (25% max health) hit reaches the full pitch and roll peaks.
        let full = hit_flinch_kick(100.0, 75.0, 100.0);
        assert!((hit_flinch_pitch(full) - (-HIT_FLINCH_PITCH_RAD)).abs() < 1e-7);
        assert!((hit_flinch_roll(full) - HIT_FLINCH_ROLL_RAD).abs() < 1e-7);
        assert_eq!(hit_flinch_pitch(full), hit_flinch_pitch(full));
        assert_eq!(hit_flinch_roll(full), hit_flinch_roll(full));
        // No drop -> exactly zero weight and zero camera offsets.
        let none = hit_flinch_kick(100.0, 100.0, 100.0);
        assert_eq!(none, 0.0);
        assert_eq!(hit_flinch_pitch(none), 0.0);
        assert_eq!(hit_flinch_roll(none), 0.0);
    }

    #[test]
    fn hit_flinch_recovery_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(hit_flinch_recovery_scale("rifle"), 1.0);
        assert_eq!(hit_flinch_recovery_scale(""), 1.0);
        assert_eq!(hit_flinch_recovery_scale("railgun"), 1.0);
        // Exact per-weapon recovery multipliers.
        let sniper = hit_flinch_recovery_scale("sniper");
        let shotgun = hit_flinch_recovery_scale("shotgun");
        let lmg = hit_flinch_recovery_scale("lmg");
        let smg = hit_flinch_recovery_scale("smg");
        let rifle = hit_flinch_recovery_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle {rifle}");
        // Every id is finite, positive and bounded in [0.8, 1.3].
        for (id, s) in [
            ("sniper", sniper),
            ("shotgun", shotgun),
            ("lmg", lmg),
            ("rifle", rifle),
            ("smg", smg),
            ("", hit_flinch_recovery_scale("")),
            ("railgun", hit_flinch_recovery_scale("railgun")),
        ] {
            assert!(s.is_finite() && s > 0.0, "{id} recovery scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id} recovery scale {s}");
        }
        // Ordering: the SMG settles quickest, heavy guns settle slower.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded recovery
        // multiplier; the rifle id is the 1.0 baseline.
        for w in weapon_catalog() {
            let s = hit_flinch_recovery_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} recovery scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} recovery scale {s}", w.id);
            if w.id == "rifle" {
                assert_eq!(s, 1.0, "rifle recovery scale {s}");
            }
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(hit_flinch_recovery_scale(id), hit_flinch_recovery_scale(id));
        }
    }

    #[test]
    fn hit_flinch_decay_for_scales_recovery_and_guards() {
        let base = HIT_FLINCH_DECAY_PER_S;
        assert!((base - 6.0).abs() < 1e-6, "base decay {base}");
        let dt = 1.0_f32 / 60.0;
        // Rifle and unknown/empty ids reproduce hit_flinch_decay exactly.
        for id in ["rifle", "", "railgun"] {
            for f in [0.0_f32, 0.4, 1.0, 1.5, -0.5, f32::NAN, f32::INFINITY] {
                for d in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, dt, 0.05] {
                    let got = hit_flinch_decay_for(f, d, id);
                    let want = hit_flinch_decay(f, d);
                    assert_eq!(
                        got.to_bits(),
                        want.to_bits(),
                        "{id}/{f}/{d}: {got} vs {want}"
                    );
                }
            }
        }
        // Single 60 Hz frame from full flinch decays at the scaled rate.
        let sniper = hit_flinch_decay_for(1.0, dt, "sniper");
        assert!(
            (sniper - (1.0 - dt * (base * 0.85))).abs() < 1e-6,
            "sniper {sniper}"
        );
        let rifle = hit_flinch_decay_for(1.0, dt, "rifle");
        assert!((rifle - (1.0 - dt * base)).abs() < 1e-6, "rifle {rifle}");
        let smg = hit_flinch_decay_for(1.0, dt, "smg");
        assert!((smg - (1.0 - dt * (base * 1.25))).abs() < 1e-6, "smg {smg}");
        // From a partial flinch at dt 0.05.
        let partial_dt = 0.05_f32;
        let sniper_partial = hit_flinch_decay_for(0.4, partial_dt, "sniper");
        assert!(
            (sniper_partial - (0.4 - partial_dt * (base * 0.85))).abs() < 1e-6,
            "sniper partial {sniper_partial}"
        );
        let rifle_partial = hit_flinch_decay_for(0.4, partial_dt, "rifle");
        assert!(
            (rifle_partial - (0.4 - partial_dt * base)).abs() < 1e-6,
            "rifle partial {rifle_partial}"
        );
        let smg_partial = hit_flinch_decay_for(0.4, partial_dt, "smg");
        assert!(
            (smg_partial - (0.4 - partial_dt * (base * 1.25))).abs() < 1e-6,
            "smg partial {smg_partial}"
        );
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        // A large dt floors at exactly zero.
        for id in ids {
            assert_eq!(hit_flinch_decay_for(1.0, 10.0, id), 0.0, "{id}");
            // Non-finite flinch resets to exactly zero.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(hit_flinch_decay_for(bad, dt, id), 0.0, "{id}/{bad}");
            }
            // Non-finite or non-positive dt leaves clamped flinch unchanged.
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(hit_flinch_decay_for(0.4, bad_dt, id), 0.4, "{id}/{bad_dt}");
                assert_eq!(hit_flinch_decay_for(1.5, bad_dt, id), 1.0, "{id}/{bad_dt}");
                assert_eq!(hit_flinch_decay_for(-0.5, bad_dt, id), 0.0, "{id}/{bad_dt}");
            }
        }
        // 120-frame simulation at 60 Hz: finite, bounded, non-increasing,
        // reaches exact zero and stays there.
        for id in ids {
            let mut flinch = 1.0_f32;
            let mut prev = flinch;
            let mut reached = false;
            for frame in 0..120 {
                flinch = hit_flinch_decay_for(flinch, dt, id);
                assert!(
                    flinch.is_finite() && (0.0..=1.0).contains(&flinch),
                    "{id} frame {frame} gave {flinch}"
                );
                assert!(flinch <= prev, "{id} frame {frame} rose: {flinch} > {prev}");
                prev = flinch;
                if reached {
                    assert_eq!(flinch, 0.0, "{id} frame {frame} left zero: {flinch}");
                } else if flinch == 0.0 {
                    reached = true;
                } else {
                    assert!(flinch > 0.0, "{id} frame {frame} gave {flinch}");
                }
            }
            assert!(reached, "{id} never reached exact zero");
            assert_eq!(flinch, 0.0, "{id} final {flinch}");
        }
        // Frames until exact zero from full flinch at 60 Hz: SMG quickest,
        // rifle baseline, sniper slowest.
        let frames_to_zero = |weapon_id: &str| -> usize {
            let mut flinch = 1.0_f32;
            for frame in 0..120 {
                flinch = hit_flinch_decay_for(flinch, dt, weapon_id);
                if flinch == 0.0 {
                    return frame + 1;
                }
            }
            panic!("{weapon_id} did not settle");
        };
        let sniper_frames = frames_to_zero("sniper");
        let rifle_frames = frames_to_zero("rifle");
        let smg_frames = frames_to_zero("smg");
        assert!(
            smg_frames < rifle_frames,
            "smg {smg_frames} rifle {rifle_frames}"
        );
        assert!(
            rifle_frames < sniper_frames,
            "rifle {rifle_frames} sniper {sniper_frames}"
        );
        assert_eq!(smg_frames, 8, "smg frames {smg_frames}");
        assert_eq!(rifle_frames, 10, "rifle frames {rifle_frames}");
        assert_eq!(sniper_frames, 12, "sniper frames {sniper_frames}");
        // Deterministic replay: bit-identical step by step.
        for id in ids {
            let mut a = 1.0_f32;
            let mut b = 1.0_f32;
            for frame in 0..120 {
                a = hit_flinch_decay_for(a, dt, id);
                b = hit_flinch_decay_for(b, dt, id);
                assert_eq!(a.to_bits(), b.to_bits(), "{id} frame {frame}");
            }
        }
    }

    #[test]
    fn camera_bob_offset_bounds_guards_and_phase() {
        use std::f32::consts::{FRAC_PI_4, PI};

        let sprint = 4.0_f32;
        // Constant is the documented 8 mm subtle amplitude.
        assert_eq!(CAMERA_BOB_AMP_M, 0.008);
        assert!(CAMERA_BOB_AMP_M.is_finite() && CAMERA_BOB_AMP_M > 0.0);

        // Rest: zero speed while alive gives exactly 0.0 so the eye is unchanged.
        assert_eq!(camera_bob_offset(0.7, 0.0, sprint, true), 0.0);
        assert_eq!(camera_bob_offset(FRAC_PI_4, 0.0, sprint, true), 0.0);

        // Full-sprint sweep: always finite and bounded by the amplitude.
        for i in 0..200 {
            let phase = i as f32 * 0.037;
            let off = camera_bob_offset(phase, sprint, sprint, true);
            assert!(off.is_finite(), "phase {phase} gave {off}");
            assert!(
                off.abs() <= CAMERA_BOB_AMP_M + 1e-5,
                "phase {phase} gave {off} beyond amplitude"
            );
        }

        // Peak at bob_phase = FRAC_PI_4 (2*phase = PI/2), trough at 3*FRAC_PI_4.
        let peak = camera_bob_offset(FRAC_PI_4, sprint, sprint, true);
        assert!((peak - CAMERA_BOB_AMP_M).abs() < 1e-5, "peak gave {peak}");
        let trough = camera_bob_offset(3.0 * FRAC_PI_4, sprint, sprint, true);
        assert!(
            (trough + CAMERA_BOB_AMP_M).abs() < 1e-5,
            "trough gave {trough}"
        );

        // Half sprint at peak -> half amplitude.
        let half = camera_bob_offset(FRAC_PI_4, sprint * 0.5, sprint, true);
        assert!(
            (half - CAMERA_BOB_AMP_M * 0.5).abs() < 1e-5,
            "half gave {half}"
        );

        // Speed above sprint clamps to the full peak amplitude.
        let over = camera_bob_offset(FRAC_PI_4, sprint * 2.5, sprint, true);
        assert!((over - CAMERA_BOB_AMP_M).abs() < 1e-5, "over gave {over}");

        // Negative speed clamps to zero amplitude (exactly 0.0 at peak).
        assert_eq!(camera_bob_offset(FRAC_PI_4, -3.0, sprint, true), 0.0);

        // Dead at peak -> exactly 0.0 regardless of speed/phase.
        assert_eq!(camera_bob_offset(FRAC_PI_4, sprint, sprint, false), 0.0);

        // Non-finite inputs -> exactly 0.0.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(camera_bob_offset(bad, sprint, sprint, true), 0.0);
            assert_eq!(camera_bob_offset(FRAC_PI_4, bad, sprint, true), 0.0);
            assert_eq!(camera_bob_offset(FRAC_PI_4, sprint, bad, true), 0.0);
        }

        // Non-positive sprint_speed -> exactly 0.0.
        assert_eq!(camera_bob_offset(FRAC_PI_4, sprint, 0.0, true), 0.0);
        assert_eq!(camera_bob_offset(FRAC_PI_4, sprint, -5.0, true), 0.0);

        // Period PI in bob_phase: phase and phase + PI match.
        let a = camera_bob_offset(0.3, sprint, sprint, true);
        let b = camera_bob_offset(0.3 + PI, sprint, sprint, true);
        assert!((a - b).abs() < 1e-4, "{a} vs {b}");

        // Deterministic: repeated calls give identical results.
        assert_eq!(
            camera_bob_offset(1.234, 2.5, sprint, true),
            camera_bob_offset(1.234, 2.5, sprint, true)
        );
    }

    #[test]
    fn camera_bob_offset_scales_monotonically_with_speed() {
        use std::f32::consts::FRAC_PI_4;

        let sprint = 4.0_f32;
        assert!(sprint.is_finite() && sprint > 0.0);
        assert!(CAMERA_BOB_AMP_M.is_finite() && CAMERA_BOB_AMP_M > 0.0);

        // At the peak phase amplitude grows strictly with speed and is linear.
        let mut prev = f32::NEG_INFINITY;
        for &frac in &[0.25_f32, 0.5, 0.75, 1.0] {
            let speed = frac * sprint;
            let off = camera_bob_offset(FRAC_PI_4, speed, sprint, true);
            assert!(off.is_finite(), "speed {speed} gave {off}");
            let expected = speed / sprint * CAMERA_BOB_AMP_M;
            assert!(
                (off - expected).abs() < 1e-6,
                "speed {speed}: {off} vs {expected}"
            );
            assert!(off > prev, "speed {speed}: {off} did not exceed {prev}");
            prev = off;
        }

        // At zero speed every phase yields exactly 0.0.
        for i in 0..50 {
            let phase = i as f32 * 0.11;
            assert_eq!(camera_bob_offset(phase, 0.0, sprint, true), 0.0);
        }
    }

    #[test]
    fn camera_bob_lateral_and_roll_guards_and_phase() {
        use std::f32::consts::{FRAC_PI_2, PI};
        type BobFn = fn(f32, f32, f32, bool) -> f32;

        let lat = CAMERA_BOB_LATERAL_AMP_M;
        let roll = CAMERA_BOB_ROLL_RAD;
        assert!((lat - 0.004).abs() < 1e-6, "lateral amp {lat}");
        assert!((roll - 0.004).abs() < 1e-6, "roll amp {roll}");
        assert!(lat.is_finite() && lat > 0.0);
        assert!(roll.is_finite() && roll > 0.0);
        let sprint = 10.0_f32;
        let helpers: [(BobFn, f32, &str); 2] = [
            (camera_bob_lateral_offset, lat, "lateral"),
            (camera_bob_roll_rad, roll, "roll"),
        ];
        for (f, amp, name) in helpers {
            // Dead -> exactly 0.0 regardless of speed/phase.
            assert_eq!(f(FRAC_PI_2, sprint, sprint, false), 0.0, "{name} dead");

            // Zero and negative speed -> exactly 0.0.
            for &speed in &[0.0_f32, -3.0] {
                assert_eq!(
                    f(FRAC_PI_2, speed, sprint, true),
                    0.0,
                    "{name} speed {speed}"
                );
            }

            // Non-finite phase / speed / sprint_speed -> exactly 0.0.
            for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(f(bad, sprint, sprint, true), 0.0, "{name} phase {bad}");
                assert_eq!(f(FRAC_PI_2, bad, sprint, true), 0.0, "{name} speed {bad}");
                assert_eq!(f(FRAC_PI_2, sprint, bad, true), 0.0, "{name} sprint {bad}");
            }

            // Non-positive sprint_speed -> exactly 0.0.
            assert_eq!(f(FRAC_PI_2, sprint, 0.0, true), 0.0, "{name} sprint 0");
            assert_eq!(f(FRAC_PI_2, sprint, -5.0, true), 0.0, "{name} sprint neg");

            // Phase 0 and PI are zero crossings (step-frequency sin(bob_phase)).
            for &phase in &[0.0_f32, PI] {
                let v = f(phase, sprint, sprint, true);
                assert!(v.abs() < 1e-6, "{name} phase {phase} gave {v}");
            }

            // Peaks at +-FRAC_PI_2.
            let peak = f(FRAC_PI_2, sprint, sprint, true);
            assert!((peak - amp).abs() < 1e-6, "{name} peak {peak} vs {amp}");
            let trough = f(-FRAC_PI_2, sprint, sprint, true);
            assert!(
                (trough + amp).abs() < 1e-6,
                "{name} trough {trough} vs -{amp}"
            );

            // Eased speed weights: quarter 0.15625, half 0.5, three-quarter 0.84375.
            for &(frac, weight) in &[
                (0.25_f32, 0.15625_f32),
                (0.5, 0.5),
                (0.75, 0.84375),
                (1.0, 1.0),
            ] {
                let v = f(FRAC_PI_2, sprint * frac, sprint, true);
                let want = amp * weight;
                assert!((v - want).abs() < 1e-6, "{name} frac {frac}: {v} vs {want}");
            }
            let quarter = f(FRAC_PI_2, sprint * 0.25, sprint, true);
            assert!(
                (quarter - 0.000625).abs() < 1e-6,
                "{name} quarter {quarter}"
            );
            let half = f(FRAC_PI_2, sprint * 0.5, sprint, true);
            assert!((half - 0.002).abs() < 1e-6, "{name} half {half}");
            let three_quarter = f(FRAC_PI_2, sprint * 0.75, sprint, true);
            assert!(
                (three_quarter - 0.003375).abs() < 1e-6,
                "{name} three-quarter {three_quarter}"
            );

            // Speed above sprint clamps to the full amplitude.
            let over = f(FRAC_PI_2, sprint * 2.5, sprint, true);
            assert!((over - amp).abs() < 1e-6, "{name} over {over}");

            // Phase + PI negates the value.
            for &phase in &[0.3_f32, 1.234] {
                let a = f(phase, sprint * 0.6, sprint, true);
                let b = f(phase + PI, sprint * 0.6, sprint, true);
                assert!((a + b).abs() < 1e-6, "{name} phase {phase}: {a} vs {b}");
            }

            // Bounded by the amplitude across phases and speeds.
            for i in 0..200 {
                let phase = i as f32 * 0.037;
                for &frac in &[0.0_f32, 0.25, 0.5, 0.75, 1.0, 2.5] {
                    let v = f(phase, sprint * frac, sprint, true);
                    assert!(v.is_finite(), "{name} phase {phase} frac {frac} gave {v}");
                    assert!(
                        (-amp..=amp).contains(&v),
                        "{name} phase {phase} frac {frac} gave {v} beyond amplitude"
                    );
                }
            }

            // Deterministic: repeated calls are bit-identical.
            assert_eq!(
                f(1.234, 2.5, sprint, true).to_bits(),
                f(1.234, 2.5, sprint, true).to_bits(),
                "{name} not deterministic"
            );
        }
    }

    #[test]
    fn camera_bob_lateral_and_roll_follow_eased_speed_weight() {
        use std::f32::consts::FRAC_PI_2;
        type BobFn = fn(f32, f32, f32, bool) -> f32;

        let lat = CAMERA_BOB_LATERAL_AMP_M;
        let roll = CAMERA_BOB_ROLL_RAD;
        assert!((lat - 0.004).abs() < 1e-6, "lateral amp {lat}");
        assert!((roll - 0.004).abs() < 1e-6, "roll amp {roll}");
        let sprint = 10.0_f32;
        let phase = FRAC_PI_2;
        assert!((phase.sin() - 1.0).abs() < 1e-6);

        let helpers: [(BobFn, f32, &str); 2] = [
            (camera_bob_lateral_offset, lat, "lateral"),
            (camera_bob_roll_rad, roll, "roll"),
        ];
        for (f, amp, name) in helpers {
            let mut prev = 0.0_f32;
            for &speed in &[
                0.0_f32,
                sprint * 0.25,
                sprint * 0.5,
                sprint * 0.75,
                sprint,
                sprint * 2.0,
            ] {
                let v = f(phase, speed, sprint, true);
                let want = phase.sin() * amp * camera_bob_weight_eased(speed, sprint);
                assert!(v.is_finite(), "{name} speed {speed} gave {v}");
                assert!(
                    (v - want).abs() < 1e-6,
                    "{name} speed {speed}: {v} vs {want}"
                );
                assert!(
                    v.abs() >= prev.abs() - 1e-6,
                    "{name} speed {speed}: {v} fell below {prev}"
                );
                assert!(
                    (0.0..=amp + 1e-6).contains(&v),
                    "{name} speed {speed} out of range: {v}"
                );
                prev = v;
            }
            assert_eq!(
                f(0.37, 3.3, sprint, true).to_bits(),
                f(0.37, 3.3, sprint, true).to_bits(),
                "{name} not deterministic"
            );
        }
    }

    #[test]
    fn camera_motion_weight_eased_settles_smoothly() {
        // Walk-bob amplitude weight: cubic smoothstep over normalized speed.
        let sprint = 10.0_f32;
        assert!(sprint > 0.0 && sprint.is_finite());

        for &(speed, sprint_speed) in &[
            (f32::NAN, sprint),
            (sprint, f32::NAN),
            (sprint, f32::INFINITY),
            (f32::NEG_INFINITY, sprint),
            (sprint, 0.0),
            (sprint, -5.0),
            (0.0, sprint),
            (-3.0, sprint),
        ] {
            assert_eq!(
                camera_bob_weight_eased(speed, sprint_speed),
                0.0,
                "speed {speed} sprint {sprint_speed}"
            );
        }

        let quarter = camera_bob_weight_eased(sprint * 0.25, sprint);
        assert!((quarter - 0.15625).abs() < 1e-5, "quarter gave {quarter}");
        let half = camera_bob_weight_eased(sprint * 0.5, sprint);
        assert!((half - 0.5).abs() < 1e-5, "half gave {half}");
        let three_quarter = camera_bob_weight_eased(sprint * 0.75, sprint);
        assert!(
            (three_quarter - 0.84375).abs() < 1e-5,
            "three-quarter gave {three_quarter}"
        );
        let full = camera_bob_weight_eased(sprint, sprint);
        assert!((full - 1.0).abs() < 1e-5, "full gave {full}");
        let over = camera_bob_weight_eased(sprint * 2.5, sprint);
        assert!((over - 1.0).abs() < 1e-5, "over gave {over}");

        // Zero slope near rest and near full sprint.
        let near_rest = camera_bob_weight_eased(sprint * 0.01, sprint);
        assert!(
            (0.0..=1e-3).contains(&near_rest),
            "near rest gave {near_rest}"
        );
        let near_full = camera_bob_weight_eased(sprint * 0.99, sprint);
        assert!(
            (0.999..=1.0 + 1e-5).contains(&near_full),
            "near full gave {near_full}"
        );

        let mut prev = f32::NEG_INFINITY;
        for i in 0..100 {
            let s = i as f32 / 99.0;
            let speed = s * sprint;
            let v = camera_bob_weight_eased(speed, sprint);
            assert!(v.is_finite(), "speed {speed} gave {v}");
            assert!((-1e-5..=1.0 + 1e-5).contains(&v), "speed {speed} gave {v}");
            assert!(v >= prev - 1e-5, "speed {speed}: {v} fell below {prev}");
            prev = v;
        }

        assert_eq!(
            camera_bob_weight_eased(3.0, sprint).to_bits(),
            camera_bob_weight_eased(3.0, sprint).to_bits()
        );

        // Strafe-bank target: odd-symmetric cubic smoothstep roll.
        let roll = STRAFE_ROLL_RAD;
        let ref_speed = STRAFE_REF_SPEED_MPS;
        assert!((roll - 0.02).abs() < 1e-6, "roll {roll}");
        assert!((ref_speed - 5.0).abs() < 1e-6, "ref {ref_speed}");

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(strafe_lean_target_eased(bad), 0.0, "speed {bad}");
        }
        assert_eq!(strafe_lean_target_eased(0.0), 0.0);

        for (frac, expected) in [
            (0.25_f32, 0.15625_f32),
            (0.5, 0.5),
            (0.75, 0.84375),
            (1.0, 1.0),
            (10.0, 1.0),
        ] {
            let got = strafe_lean_target_eased(ref_speed * frac);
            let want = expected * roll;
            assert!((got - want).abs() < 1e-6, "frac {frac}: {got} vs {want}");
        }

        // Odd symmetry: negative lateral speeds mirror positive ones.
        for x in [0.5_f32, 1.25, 2.5, 3.75, 5.0, 7.5] {
            let pos = strafe_lean_target_eased(x);
            let neg = strafe_lean_target_eased(-x);
            assert!((pos + neg).abs() < 1e-6, "x {x}: pos {pos} neg {neg}");
        }

        // Zero slope near rest and near the reference clamp.
        let near_rest = strafe_lean_target_eased(ref_speed * 0.01);
        assert!(near_rest.abs() <= 1e-3 * roll, "near rest gave {near_rest}");
        let near_full = strafe_lean_target_eased(ref_speed * 0.99);
        assert!(
            (0.999 * roll..=roll + 1e-5).contains(&near_full),
            "near full gave {near_full}"
        );

        let mut prev = f32::NEG_INFINITY;
        for i in 0..100 {
            let s = -2.0 + 4.0 * i as f32 / 99.0;
            let lateral = s * ref_speed;
            let v = strafe_lean_target_eased(lateral);
            assert!(v.is_finite(), "lateral {lateral} gave {v}");
            assert!(
                (-roll - 1e-5..=roll + 1e-5).contains(&v),
                "lateral {lateral} gave {v}"
            );
            assert!(v >= prev - 1e-5, "lateral {lateral}: {v} fell below {prev}");
            prev = v;
        }

        assert_eq!(
            strafe_lean_target_eased(1.234).to_bits(),
            strafe_lean_target_eased(1.234).to_bits()
        );
    }

    #[test]
    fn camera_motion_eased_matches_legacy_and_smoothsteps_interior() {
        use std::f32::consts::FRAC_PI_4;

        let sprint = 10.0_f32;
        let phase = FRAC_PI_4;
        let amp = CAMERA_BOB_AMP_M;
        assert!((amp - 0.008).abs() < 1e-6, "amp {amp}");
        assert!(((phase * 2.0).sin() - 1.0).abs() < 1e-6);

        // Endpoints and guards match the legacy linear bob exactly (within 1e-6).
        let cases = [
            (0.0_f32, sprint, true),
            (sprint, sprint, true),
            (sprint * 2.5, sprint, true),
            (sprint, 0.0, true),
            (sprint, -5.0, true),
            (f32::NAN, sprint, true),
            (sprint, f32::NAN, true),
            (f32::INFINITY, sprint, true),
            (sprint, sprint, false),
            (0.3, 0.0, true),
            (0.3, -2.0, true),
        ];
        for &(speed, sprint_speed, alive) in &cases {
            let eased = camera_bob_offset_eased(phase, speed, sprint_speed, alive);
            let legacy = camera_bob_offset(phase, speed, sprint_speed, alive);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "speed {speed} sprint {sprint_speed} alive {alive}: {eased} vs {legacy}"
            );
        }

        // Midpoint parity, interior smoothstep deviations at peak phase.
        let eased_mid = camera_bob_offset_eased(phase, sprint * 0.5, sprint, true);
        let legacy_mid = camera_bob_offset(phase, sprint * 0.5, sprint, true);
        assert!(
            (eased_mid - legacy_mid).abs() < 1e-6,
            "midpoint: {eased_mid} vs {legacy_mid}"
        );

        let eased_quarter = camera_bob_offset_eased(phase, sprint * 0.25, sprint, true);
        let legacy_quarter = camera_bob_offset(phase, sprint * 0.25, sprint, true);
        assert!(
            eased_quarter <= legacy_quarter - 1e-4,
            "quarter: {eased_quarter} vs {legacy_quarter}"
        );
        assert!(
            (eased_quarter - 0.00125).abs() < 1e-5,
            "quarter {eased_quarter}"
        );

        let eased_three = camera_bob_offset_eased(phase, sprint * 0.75, sprint, true);
        let legacy_three = camera_bob_offset(phase, sprint * 0.75, sprint, true);
        assert!(
            eased_three >= legacy_three + 1e-4,
            "three-quarter: {eased_three} vs {legacy_three}"
        );
        assert!(
            (eased_three - 0.00675).abs() < 1e-5,
            "three-quarter {eased_three}"
        );

        // Trough phase at quarter sprint: eased magnitude is closer to zero.
        let trough_phase = 3.0 * FRAC_PI_4;
        let eased_trough = camera_bob_offset_eased(trough_phase, sprint * 0.25, sprint, true);
        let legacy_trough = camera_bob_offset(trough_phase, sprint * 0.25, sprint, true);
        assert!(
            eased_trough >= legacy_trough + 1e-4,
            "trough: {eased_trough} vs {legacy_trough}"
        );

        // Bounded by the amplitude across phases and speeds.
        for i in 0..100 {
            let ph = i as f32 * 0.13;
            for &frac in &[0.0_f32, 0.25, 0.5, 0.75, 1.0, 2.5] {
                let off = camera_bob_offset_eased(ph, sprint * frac, sprint, true);
                assert!(off.is_finite(), "phase {ph} frac {frac} gave {off}");
                assert!(
                    (-amp..=amp).contains(&off),
                    "phase {ph} frac {frac} gave {off}"
                );
            }
        }

        assert_eq!(
            camera_bob_offset_eased(0.37, sprint * 0.4, sprint, true).to_bits(),
            camera_bob_offset_eased(0.37, sprint * 0.4, sprint, true).to_bits()
        );

        // Strafe bank eased target vs legacy linear curve.
        let roll = STRAFE_ROLL_RAD;
        let ref_speed = STRAFE_REF_SPEED_MPS;
        for &speed in &[
            0.0_f32,
            ref_speed,
            -ref_speed,
            ref_speed * 50.0,
            -ref_speed * 50.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let eased = strafe_lean_target_eased(speed);
            let legacy = strafe_lean_target(speed);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "speed {speed}: {eased} vs {legacy}"
            );
        }

        for &sign in &[1.0_f32, -1.0] {
            let mid = sign * ref_speed * 0.5;
            let eased = strafe_lean_target_eased(mid);
            let legacy = strafe_lean_target(mid);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "midpoint {mid}: {eased} vs {legacy}"
            );
        }

        let eased_qp = strafe_lean_target_eased(ref_speed * 0.25);
        let legacy_qp = strafe_lean_target(ref_speed * 0.25);
        assert!(
            eased_qp <= legacy_qp - 1e-4,
            "quarter pos: {eased_qp} vs {legacy_qp}"
        );
        assert!((eased_qp - 0.003125).abs() < 1e-5, "quarter pos {eased_qp}");

        let eased_qn = strafe_lean_target_eased(-ref_speed * 0.25);
        let legacy_qn = strafe_lean_target(-ref_speed * 0.25);
        assert!(
            eased_qn >= legacy_qn + 1e-4,
            "quarter neg: {eased_qn} vs {legacy_qn}"
        );
        assert!((eased_qn + 0.003125).abs() < 1e-5, "quarter neg {eased_qn}");

        let eased_tp = strafe_lean_target_eased(ref_speed * 0.75);
        let legacy_tp = strafe_lean_target(ref_speed * 0.75);
        assert!(
            eased_tp >= legacy_tp + 1e-4,
            "three-quarter pos: {eased_tp} vs {legacy_tp}"
        );

        let eased_tn = strafe_lean_target_eased(-ref_speed * 0.75);
        let legacy_tn = strafe_lean_target(-ref_speed * 0.75);
        assert!(
            eased_tn <= legacy_tn - 1e-4,
            "three-quarter neg: {eased_tn} vs {legacy_tn}"
        );

        for i in 0..200 {
            let turn = -2.0 + 4.0 * i as f32 / 199.0;
            let r = strafe_lean_target_eased(turn * ref_speed);
            assert!(r.is_finite(), "turn {turn} gave {r}");
            assert!((-roll..=roll).contains(&r), "turn {turn} gave {r}");
        }

        assert_eq!(
            strafe_lean_target_eased(1.234).to_bits(),
            strafe_lean_target_eased(1.234).to_bits()
        );
    }

    #[test]
    fn viewmodel_kick_scale_heavy_guns_kick_harder_than_light() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_kick_scale("rifle"), 1.0);
        assert_eq!(viewmodel_kick_scale("plasma-launcher"), 1.0);
        assert_eq!(viewmodel_kick_scale(""), 1.0);
        // Exact per-weapon weights.
        let sniper = viewmodel_kick_scale("sniper");
        let shotgun = viewmodel_kick_scale("shotgun");
        let rifle = viewmodel_kick_scale("rifle");
        let lmg = viewmodel_kick_scale("lmg");
        let smg = viewmodel_kick_scale("smg");
        assert!((sniper - 1.35).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 1.25).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.8).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 0.55).abs() < 1e-6, "smg {smg}");
        // Ordering: the faster the fire rate, the softer the kick.
        assert!(smg < lmg, "smg {smg} lmg {lmg}");
        assert!(lmg < rifle, "lmg {lmg} rifle {rifle}");
        assert!(rifle < shotgun, "rifle {rifle} shotgun {shotgun}");
        assert!(shotgun < sniper, "shotgun {shotgun} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded weight.
        for w in weapon_catalog() {
            let s = viewmodel_kick_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.5..=1.5).contains(&s), "{} scale {s}", w.id);
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown"] {
            assert_eq!(viewmodel_kick_scale(id), viewmodel_kick_scale(id));
        }
    }

    #[test]
    fn viewmodel_kick_recovery_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_kick_recovery_scale("rifle"), 1.0);
        assert_eq!(viewmodel_kick_recovery_scale(""), 1.0);
        assert_eq!(viewmodel_kick_recovery_scale("railgun"), 1.0);
        // Exact per-weapon recovery multipliers.
        let sniper = viewmodel_kick_recovery_scale("sniper");
        let shotgun = viewmodel_kick_recovery_scale("shotgun");
        let lmg = viewmodel_kick_recovery_scale("lmg");
        let smg = viewmodel_kick_recovery_scale("smg");
        let rifle = viewmodel_kick_recovery_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        // Every id is finite, positive and bounded in [0.8, 1.3].
        for (id, s) in [
            ("sniper", sniper),
            ("shotgun", shotgun),
            ("lmg", lmg),
            ("rifle", rifle),
            ("smg", smg),
            ("", viewmodel_kick_recovery_scale("")),
            ("railgun", viewmodel_kick_recovery_scale("railgun")),
        ] {
            assert!(s.is_finite() && s > 0.0, "{id} recovery scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id} recovery scale {s}");
        }
        // Ordering: the SMG snaps back quickest, heavy guns settle slower.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded recovery
        // multiplier; the rifle id is the 1.0 baseline.
        for w in weapon_catalog() {
            let s = viewmodel_kick_recovery_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} recovery scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} recovery scale {s}", w.id);
            if w.id == "rifle" {
                assert_eq!(s, 1.0, "rifle recovery scale {s}");
            }
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(
                viewmodel_kick_recovery_scale(id),
                viewmodel_kick_recovery_scale(id)
            );
        }
    }

    #[test]
    fn viewmodel_kick_decay_scales_rate_and_guards() {
        let base = RECOIL_DECAY_PER_S;
        assert!((base - 5.0).abs() < 1e-6, "base decay {base}");
        let dt = 1.0_f32 / 60.0;
        // One 60 Hz frame decays at the base rate scaled per weapon.
        let rifle = viewmodel_kick_decay(1.0, dt, "rifle");
        assert!((rifle - (1.0 - 5.0 / 60.0)).abs() < 1e-5, "rifle {rifle}");
        let smg = viewmodel_kick_decay(0.55, dt, "smg");
        assert!((smg - (0.55 - 5.0 * 1.25 / 60.0)).abs() < 1e-5, "smg {smg}");
        let sniper = viewmodel_kick_decay(1.35, dt, "sniper");
        assert!(
            (sniper - (1.35 - 5.0 * 0.85 / 60.0)).abs() < 1e-5,
            "sniper {sniper}"
        );
        let shotgun = viewmodel_kick_decay(1.25, dt, "shotgun");
        assert!(
            (shotgun - (1.25 - 5.0 * 0.9 / 60.0)).abs() < 1e-5,
            "shotgun {shotgun}"
        );
        let lmg = viewmodel_kick_decay(0.8, dt, "lmg");
        assert!((lmg - (0.8 - 5.0 * 0.95 / 60.0)).abs() < 1e-5, "lmg {lmg}");
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        // A large dt floors at exactly zero.
        for id in ids {
            assert_eq!(viewmodel_kick_decay(1.0, 10.0, id), 0.0, "{id}");
            // Non-finite or non-positive dt leaves the clamped weight as is.
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let out = viewmodel_kick_decay(1.0, bad_dt, id);
                assert!((out - 1.0).abs() < 1e-6, "{id} dt {bad_dt}: {out}");
            }
            // Non-finite recoil resets to zero.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(viewmodel_kick_decay(bad, dt, id), 0.0, "{id} {bad}");
            }
        }
        // Zero and negative recoil stay zero.
        for id in ids {
            assert_eq!(viewmodel_kick_decay(0.0, dt, id), 0.0, "{id}");
            assert_eq!(viewmodel_kick_decay(-0.5, dt, id), 0.0, "{id}");
        }
        // Recoil above 1.5 clamps to 1.5 before decaying: with dt = 1/120
        // the rifle loses 5/120, leaving 1.4583333.
        let clamped = viewmodel_kick_decay(2.0, 1.0 / 120.0, "rifle");
        assert!(
            (clamped - (1.5 - 5.0 / 120.0)).abs() < 1e-5,
            "clamped {clamped}"
        );
        // Full sweep: 100 frames at 60 Hz from each weapon's kick weight.
        for id in ids {
            let start = viewmodel_kick_scale(id);
            let mut recoil = start;
            let mut prev = recoil;
            for frame in 1..=100 {
                recoil = viewmodel_kick_decay(recoil, dt, id);
                assert!(recoil.is_finite(), "{id} frame {frame}: {recoil}");
                assert!(recoil <= prev, "{id} frame {frame} rose");
                assert!(
                    (0.0..=start).contains(&recoil),
                    "{id} frame {frame}: {recoil} outside [0, {start}]"
                );
                assert_eq!(
                    viewmodel_kick_decay(prev, dt, id),
                    recoil,
                    "{id} frame {frame} not deterministic"
                );
                if frame >= 40 {
                    assert_eq!(recoil, 0.0, "{id} frame {frame}: {recoil}");
                }
                prev = recoil;
            }
            assert_eq!(recoil, 0.0, "{id} never settled");
        }
    }

    #[test]
    fn viewmodel_weight_eased_settles_smoothly() {
        // Dry-fire display weight: non-finite inputs reset to zero exactly.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(dry_fire_weight_eased(bad), 0.0, "kick {bad}");
        }
        // Non-positive kick is exactly zero; at or above full kick is exactly one.
        for &kick in &[-0.5_f32, 0.0] {
            assert_eq!(dry_fire_weight_eased(kick), 0.0, "kick {kick}");
        }
        for &kick in &[1.0_f32, 1.5] {
            assert_eq!(dry_fire_weight_eased(kick), 1.0, "kick {kick}");
        }
        // Cubic smoothstep landmarks: quarter 0.15625, midpoint 0.5, three quarters 0.84375.
        assert!((dry_fire_weight_eased(0.25) - 0.15625).abs() < 1e-6);
        assert!((dry_fire_weight_eased(0.5) - 0.5).abs() < 1e-6);
        assert!((dry_fire_weight_eased(0.75) - 0.84375).abs() < 1e-6);
        // Sweep the whole 0..=1 range: finite, bounded, non-decreasing, deterministic.
        let mut prev = -1.0_f32;
        for i in 0..100 {
            let kick = i as f32 / 99.0;
            let v = dry_fire_weight_eased(kick);
            assert!(v.is_finite(), "kick {kick}: {v}");
            assert!((-1e-5..=1.0 + 1e-5).contains(&v), "kick {kick}: {v}");
            assert!(v >= prev - 1e-5, "kick {kick}: rose from {prev} to {v}");
            assert_eq!(
                v.to_bits(),
                dry_fire_weight_eased(kick).to_bits(),
                "kick {kick} not deterministic"
            );
            prev = v;
        }

        // Recoil display weight: non-finite inputs reset to zero exactly.
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(viewmodel_recoil_weight_eased(bad), 0.0, "recoil {bad}");
        }
        for &recoil in &[-0.5_f32, 0.0] {
            assert_eq!(
                viewmodel_recoil_weight_eased(recoil),
                0.0,
                "recoil {recoil}"
            );
        }
        // Sub-unit landmarks follow smoothstep; at and above 1.0 the excess stays linear.
        assert!((viewmodel_recoil_weight_eased(0.25) - 0.15625).abs() < 1e-6);
        assert!((viewmodel_recoil_weight_eased(0.5) - 0.5).abs() < 1e-6);
        assert!((viewmodel_recoil_weight_eased(0.75) - 0.84375).abs() < 1e-6);
        assert!((viewmodel_recoil_weight_eased(1.0) - 1.0).abs() < 1e-6);
        assert!((viewmodel_recoil_weight_eased(1.25) - 1.25).abs() < 1e-6);
        assert!((viewmodel_recoil_weight_eased(1.35) - 1.35).abs() < 1e-6);
        assert!((viewmodel_recoil_weight_eased(1.5) - 1.5).abs() < 1e-6);
        assert!((viewmodel_recoil_weight_eased(2.0) - 1.5).abs() < 1e-6);
        // Sweep the whole 0..=1.5 range: finite, bounded, non-decreasing, deterministic.
        let mut prev = -1.0_f32;
        for i in 0..100 {
            let recoil = 1.5 * i as f32 / 99.0;
            let v = viewmodel_recoil_weight_eased(recoil);
            assert!(v.is_finite(), "recoil {recoil}: {v}");
            assert!((-1e-5..=1.5 + 1e-5).contains(&v), "recoil {recoil}: {v}");
            assert!(v >= prev - 1e-5, "recoil {recoil}: rose from {prev} to {v}");
            assert_eq!(
                v.to_bits(),
                viewmodel_recoil_weight_eased(recoil).to_bits(),
                "recoil {recoil} not deterministic"
            );
            prev = v;
        }
    }

    #[test]
    fn viewmodel_weight_eased_matches_legacy_and_composes_offsets() {
        // Dry fire: endpoints and midpoint match the legacy clamped linear
        // weight; non-finite inputs match the legacy zero guard.
        for &kick in &[0.0_f32, -0.5, 1.0, 1.5] {
            let legacy = kick.clamp(0.0, 1.0);
            assert!(
                (dry_fire_weight_eased(kick) - legacy).abs() < 1e-6,
                "kick {kick}"
            );
        }
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                (dry_fire_weight_eased(bad) - 0.0).abs() < 1e-6,
                "kick {bad}"
            );
        }
        assert!((dry_fire_weight_eased(0.5) - 0.5).abs() < 1e-6);
        // Quarter weight eases in below linear; three quarters eases out above it.
        assert!(dry_fire_weight_eased(0.25) <= 0.25 - 1e-3);
        assert!(dry_fire_weight_eased(0.75) >= 0.75 + 1e-3);
        // Composition with the per-weapon offset helper: eased quarter rifle
        // and eased three-quarter sniper land at the expected down/back offsets.
        let (down, back) = viewmodel_dry_fire_offset(dry_fire_weight_eased(0.25), "rifle");
        assert!(
            (down - 0.15625 * DRY_FIRE_DIP_M).abs() < 1e-6 && down > 0.0,
            "rifle quarter down {down}"
        );
        assert!(
            (back - 0.15625 * DRY_FIRE_BACK_M).abs() < 1e-6 && back > 0.0,
            "rifle quarter back {back}"
        );
        let (sniper_down, sniper_back) =
            viewmodel_dry_fire_offset(dry_fire_weight_eased(0.75), "sniper");
        assert!(
            (sniper_down - 0.84375 * DRY_FIRE_DIP_M * 1.25).abs() < 1e-6,
            "sniper three-quarter down {sniper_down}"
        );
        assert!(
            (sniper_back - 0.84375 * DRY_FIRE_BACK_M * 1.25).abs() < 1e-6,
            "sniper three-quarter back {sniper_back}"
        );

        // Recoil: endpoints and heavy-weapon linear peaks match the legacy
        // clamped weight; non-finite inputs match the legacy zero guard.
        for &recoil in &[0.0_f32, -0.5, 1.0, 1.25, 1.35, 1.5, 2.0] {
            let legacy = recoil.clamp(0.0, 1.5);
            assert!(
                (viewmodel_recoil_weight_eased(recoil) - legacy).abs() < 1e-6,
                "recoil {recoil}"
            );
        }
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                (viewmodel_recoil_weight_eased(bad) - 0.0).abs() < 1e-6,
                "recoil {bad}"
            );
        }
        // The linear peaks above 1.0 keep their amplitudes exactly.
        for &recoil in &[1.25_f32, 1.35, 1.5] {
            let eased = viewmodel_recoil_weight_eased(recoil);
            assert!((eased - recoil).abs() < 1e-6, "recoil {recoil} -> {eased}");
        }
        assert!((viewmodel_recoil_weight_eased(0.5) - 0.5).abs() < 1e-6);
        // Quarter weight eases in below linear; three quarters eases out above it.
        assert!(viewmodel_recoil_weight_eased(0.25) <= 0.25 - 1e-3);
        assert!(viewmodel_recoil_weight_eased(0.75) >= 0.75 + 1e-3);

        // Bit-identical determinism on repeated calls.
        assert_eq!(
            dry_fire_weight_eased(0.3).to_bits(),
            dry_fire_weight_eased(0.3).to_bits()
        );
        assert_eq!(
            viewmodel_recoil_weight_eased(0.3).to_bits(),
            viewmodel_recoil_weight_eased(0.3).to_bits()
        );
        assert_eq!(
            viewmodel_recoil_weight_eased(1.35).to_bits(),
            viewmodel_recoil_weight_eased(1.35).to_bits()
        );
    }

    #[test]
    fn viewmodel_bob_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_bob_scale("rifle"), 1.0);
        assert_eq!(viewmodel_bob_scale(""), 1.0);
        assert_eq!(viewmodel_bob_scale("plasma-launcher"), 1.0);
        // Exact per-weapon multipliers.
        let sniper = viewmodel_bob_scale("sniper");
        let lmg = viewmodel_bob_scale("lmg");
        let shotgun = viewmodel_bob_scale("shotgun");
        let smg = viewmodel_bob_scale("smg");
        assert!((sniper - 0.75).abs() < 1e-6, "sniper {sniper}");
        assert!((lmg - 0.85).abs() < 1e-6, "lmg {lmg}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((smg - 1.15).abs() < 1e-6, "smg {smg}");
        // Ordering: heavier guns sway the weapon less, the SMG more.
        let rifle = viewmodel_bob_scale("rifle");
        assert!(sniper < lmg, "sniper {sniper} lmg {lmg}");
        assert!(lmg < shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun < rifle, "shotgun {shotgun} rifle {rifle}");
        assert!(rifle < smg, "rifle {rifle} smg {smg}");
        // Every catalog weapon maps to a finite, positive, bounded weight.
        for w in weapon_catalog() {
            let s = viewmodel_bob_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.5..=1.5).contains(&s), "{} scale {s}", w.id);
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(viewmodel_bob_scale(id), viewmodel_bob_scale(id));
        }
    }

    #[test]
    fn viewmodel_bob_offsets_scale_with_weapon_and_guard() {
        // At rest the bob offsets are exactly zero for every catalog weapon
        // and for any phase.
        for w in weapon_catalog() {
            for i in 0..50 {
                let phase = i as f32 * 0.13;
                assert_eq!(
                    viewmodel_bob_offsets(phase, 0.0, &w.id),
                    (0.0, 0.0),
                    "{}",
                    w.id
                );
            }
        }
        // At full speed and phase PI/2: horizontal bob peaks at
        // 0.008 * scale and vertical bob is 0 (sin(PI) == 0).
        let full = 7.0_f32;
        let phase_x = std::f32::consts::FRAC_PI_2;
        for w in weapon_catalog() {
            let (x, y) = viewmodel_bob_offsets(phase_x, full, &w.id);
            let expected_x = 0.008 * viewmodel_bob_scale(&w.id);
            assert!(
                (x - expected_x).abs() < 1e-6,
                "{} x {x} vs {expected_x}",
                w.id
            );
            assert!(y.abs() < 1e-6, "{} y {y}", w.id);
        }
        // At phase PI/4 the sniper's bob amplitudes are smaller than the
        // SMG's by exactly 0.75 / 1.15.
        let phase_diag = std::f32::consts::FRAC_PI_4;
        let (sx, sy) = viewmodel_bob_offsets(phase_diag, full, "sniper");
        let (mx, my) = viewmodel_bob_offsets(phase_diag, full, "smg");
        let ratio = 0.75_f32 / 1.15_f32;
        assert!(
            (sx / mx - ratio).abs() < 1e-5,
            "x ratio {} vs {ratio}",
            sx / mx
        );
        assert!(
            (sy / my - ratio).abs() < 1e-5,
            "y ratio {} vs {ratio}",
            sy / my
        );
        assert!(sx.abs() < mx.abs() && sy.abs() < my.abs());
        // Speed above the 7.0 m/s reference clamps to the same offsets.
        for id in ["sniper", "lmg", "shotgun", "rifle", "smg"] {
            assert_eq!(
                viewmodel_bob_offsets(phase_diag, 100.0, id),
                viewmodel_bob_offsets(phase_diag, full, id),
                "{id}"
            );
        }
        // Negative speed -> zero offsets.
        assert_eq!(viewmodel_bob_offsets(phase_diag, -5.0, "smg"), (0.0, 0.0));
        // Non-finite phase -> zero offsets even at full speed.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(viewmodel_bob_offsets(bad, full, "smg"), (0.0, 0.0), "{bad}");
        }
        // Non-finite speed -> zero offsets.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                viewmodel_bob_offsets(phase_diag, bad, "smg"),
                (0.0, 0.0),
                "{bad}"
            );
        }
        // Sweep 200 phases at full speed for the steadiest and liveliest
        // weapons: always finite, within the 1.5x bound, and deterministic.
        for id in ["sniper", "smg"] {
            for i in 0..200 {
                let phase = i as f32 * 0.17;
                let (x, y) = viewmodel_bob_offsets(phase, full, id);
                assert!(
                    x.is_finite() && y.is_finite(),
                    "{id} phase {phase}: {x}, {y}"
                );
                assert!(x.abs() <= 0.008 * 1.5 + 1e-6, "{id} x {x}");
                assert!(y.abs() <= 0.012 * 1.5 + 1e-6, "{id} y {y}");
                assert_eq!(
                    viewmodel_bob_offsets(phase, full, id),
                    viewmodel_bob_offsets(phase, full, id),
                    "{id} phase {phase}"
                );
            }
        }
    }

    #[test]
    fn viewmodel_bob_weight_eased_settles_smoothly() {
        // Non-finite speeds guard to exactly zero.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let v = viewmodel_bob_weight_eased(bad);
            assert_eq!(v, 0.0, "{bad}");
        }
        // Rest and negative speeds guard to exactly zero.
        for speed in [0.0f32, -5.0] {
            let v = viewmodel_bob_weight_eased(speed);
            assert_eq!(v, 0.0, "{speed}");
        }
        // Full sprint speed and anything above clamp to exactly one.
        for speed in [7.0f32, 100.0] {
            let v = viewmodel_bob_weight_eased(speed);
            assert!((v - 1.0).abs() < 1e-6, "{speed}: {v}");
        }
        // Cubic smoothstep samples: quarter 0.15625, midpoint 0.5,
        // three-quarter 0.84375.
        let quarter = viewmodel_bob_weight_eased(1.75);
        assert!((quarter - 0.15625).abs() < 1e-5, "quarter {quarter}");
        let midpoint = viewmodel_bob_weight_eased(3.5);
        assert!((midpoint - 0.5).abs() < 1e-5, "midpoint {midpoint}");
        let three = viewmodel_bob_weight_eased(5.25);
        assert!((three - 0.84375).abs() < 1e-5, "three {three}");
        // Near rest the eased curve is far below the linear 1/100 weight and
        // near full sprint it is already essentially settled.
        let near_rest = viewmodel_bob_weight_eased(0.07);
        assert!((0.0..=1e-3).contains(&near_rest), "near rest {near_rest}");
        let near_full = viewmodel_bob_weight_eased(6.93);
        assert!(
            (0.999..=1.0 + 1e-5).contains(&near_full),
            "near full {near_full}"
        );
        // Sweep the whole 0..=7 m/s range: finite, bounded, non-decreasing.
        let full = 7.0f32;
        let mut prev = -1.0f32;
        for i in 0..100 {
            let speed = full * i as f32 / 99.0;
            let v = viewmodel_bob_weight_eased(speed);
            assert!(v.is_finite(), "speed {speed}: {v}");
            assert!((-1e-5..=1.0 + 1e-5).contains(&v), "speed {speed}: {v}");
            assert!(v >= prev - 1e-5, "speed {speed}: {v} < {prev}");
            prev = v;
        }
        // Deterministic: repeated calls are bit-identical.
        assert_eq!(
            viewmodel_bob_weight_eased(1.234).to_bits(),
            viewmodel_bob_weight_eased(1.234).to_bits()
        );
    }

    #[test]
    fn viewmodel_bob_offsets_eased_matches_legacy_and_smoothsteps_interior() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

        let full = 7.0f32;
        let quarter = full * 0.25;
        let half = full * 0.5;
        let three = full * 0.75;
        let phase_x = FRAC_PI_2;
        let phase_diag = FRAC_PI_4;

        // Endpoint and guard parity with the legacy linear curve: rest, full
        // speed for every weapon, above full speed, and degenerate inputs.
        let parity_cases = [
            (phase_x, 0.0f32, "rifle"),
            (phase_x, full * 2.0, "smg"),
            (phase_x, -5.0, "smg"),
            (phase_x, f32::NAN, "smg"),
            (phase_x, f32::INFINITY, "smg"),
            (f32::NAN, full, "smg"),
            (f32::INFINITY, full, "smg"),
            (f32::NEG_INFINITY, full, "smg"),
            (phase_diag, full, "sniper"),
            (phase_diag, full, "smg"),
        ];
        for (phase, speed, id) in parity_cases {
            let eased = viewmodel_bob_offsets_eased(phase, speed, id);
            let legacy = viewmodel_bob_offsets(phase, speed, id);
            assert!(
                (eased.0 - legacy.0).abs() < 1e-6 && (eased.1 - legacy.1).abs() < 1e-6,
                "{id} phase {phase} speed {speed}: {eased:?} vs {legacy:?}"
            );
        }
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", ""] {
            let eased = viewmodel_bob_offsets_eased(phase_x, full, id);
            let legacy = viewmodel_bob_offsets(phase_x, full, id);
            assert!(
                (eased.0 - legacy.0).abs() < 1e-6 && (eased.1 - legacy.1).abs() < 1e-6,
                "{id}: {eased:?} vs {legacy:?}"
            );
        }
        // Exact zero guards for non-finite phase, non-finite speed and
        // non-positive speed.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                viewmodel_bob_offsets_eased(bad, full, "smg"),
                (0.0, 0.0),
                "phase {bad}"
            );
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                viewmodel_bob_offsets_eased(phase_diag, bad, "smg"),
                (0.0, 0.0),
                "speed {bad}"
            );
        }
        for speed in [0.0f32, -5.0] {
            assert_eq!(
                viewmodel_bob_offsets_eased(phase_diag, speed, "smg"),
                (0.0, 0.0),
                "speed {speed}"
            );
        }
        // Midpoint parity: half speed matches the legacy linear curve within
        // rounding while the interior is eased.
        for (phase, id) in [(phase_x, "rifle"), (phase_diag, "smg")] {
            let eased = viewmodel_bob_offsets_eased(phase, half, id);
            let legacy = viewmodel_bob_offsets(phase, half, id);
            assert!(
                (eased.0 - legacy.0).abs() < 1e-6 && (eased.1 - legacy.1).abs() < 1e-6,
                "{id}: {eased:?} vs {legacy:?}"
            );
        }
        // Quarter speed: eased bob is gentler than the linear curve (0.00125
        // vs 0.002 horizontally at PI/2; 0.001875 vs 0.003 vertically at PI/4).
        let eased_q = viewmodel_bob_offsets_eased(phase_x, quarter, "rifle");
        let legacy_q = viewmodel_bob_offsets(phase_x, quarter, "rifle");
        assert!(
            eased_q.0 <= legacy_q.0 - 1e-4,
            "quarter x {} vs {}",
            eased_q.0,
            legacy_q.0
        );
        assert!(
            (eased_q.0 - 0.00125).abs() < 1e-5,
            "quarter x {}",
            eased_q.0
        );
        assert!(eased_q.1.abs() < 1e-6, "quarter y {}", eased_q.1);
        let eased_dq = viewmodel_bob_offsets_eased(phase_diag, quarter, "rifle");
        let legacy_dq = viewmodel_bob_offsets(phase_diag, quarter, "rifle");
        assert!(
            eased_dq.1 <= legacy_dq.1 - 1e-4,
            "diag quarter y {} vs {}",
            eased_dq.1,
            legacy_dq.1
        );
        assert!(
            (eased_dq.1 - 0.001875).abs() < 1e-5,
            "diag quarter y {}",
            eased_dq.1
        );
        // Three-quarter speed: eased bob settles in sooner than linear
        // (0.00675 vs 0.006 horizontally; 0.010125 vs 0.009 vertically).
        let eased_t = viewmodel_bob_offsets_eased(phase_x, three, "rifle");
        let legacy_t = viewmodel_bob_offsets(phase_x, three, "rifle");
        assert!(
            eased_t.0 >= legacy_t.0 + 1e-4,
            "three-quarter x {} vs {}",
            eased_t.0,
            legacy_t.0
        );
        assert!(
            (eased_t.0 - 0.00675).abs() < 1e-5,
            "three-quarter x {}",
            eased_t.0
        );
        let eased_dt = viewmodel_bob_offsets_eased(phase_diag, three, "rifle");
        let legacy_dt = viewmodel_bob_offsets(phase_diag, three, "rifle");
        assert!(
            eased_dt.1 >= legacy_dt.1 + 1e-4,
            "diag three-quarter y {} vs {}",
            eased_dt.1,
            legacy_dt.1
        );
        assert!(
            (eased_dt.1 - 0.010125).abs() < 1e-5,
            "diag three-quarter y {}",
            eased_dt.1
        );
        // Per-weapon quarter-speed horizontal bob preserves the bob scale
        // multipliers: sniper 0.75, lmg 0.85, shotgun 0.9, smg 1.15,
        // rifle/empty 1.0.
        for (id, expected) in [
            ("sniper", 0.0009375f32),
            ("lmg", 0.0010625),
            ("shotgun", 0.001125),
            ("smg", 0.0014375),
            ("rifle", 0.00125),
            ("", 0.00125),
        ] {
            let (x, _) = viewmodel_bob_offsets_eased(phase_x, quarter, id);
            assert!((x - expected).abs() < 1e-6, "{id} x {x} vs {expected}");
        }
        // Bounds sweep across weapons, phases and speeds: always finite and
        // within the 1.5x amplitude bounds.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", ""] {
            for phase in [0.0f32, FRAC_PI_4, FRAC_PI_2, 3.0 * FRAC_PI_4, PI] {
                for speed in [0.0f32, quarter, half, three, full, full * 2.0] {
                    let (x, y) = viewmodel_bob_offsets_eased(phase, speed, id);
                    assert!(
                        x.is_finite() && y.is_finite(),
                        "{id} phase {phase} speed {speed}: {x}, {y}"
                    );
                    assert!(
                        x.abs() <= 0.012 + 1e-5 && y.abs() <= 0.018 + 1e-5,
                        "{id} phase {phase} speed {speed}: {x}, {y}"
                    );
                }
            }
        }
        // Deterministic: repeated calls are bit-identical.
        let first = viewmodel_bob_offsets_eased(0.73, 2.5, "smg");
        let second = viewmodel_bob_offsets_eased(0.73, 2.5, "smg");
        assert_eq!(first.0.to_bits(), second.0.to_bits());
        assert_eq!(first.1.to_bits(), second.1.to_bits());
    }

    #[test]
    fn viewmodel_kick_scale_changes_decay_window() {
        // Matches the decay in `update_viewmodel`: linear decay at
        // `RECOIL_DECAY_PER_S` scaled per weapon by
        // `viewmodel_kick_recovery_scale` via `viewmodel_kick_decay`, at 60 Hz.
        let dt = 1.0_f32 / 60.0;
        let settle_frame = |weapon_id: &str| {
            let start = viewmodel_kick_scale(weapon_id);
            let mut recoil = start;
            let mut prev = recoil;
            let mut settled = None;
            for frame in 1..=40 {
                recoil = viewmodel_kick_decay(recoil, dt, weapon_id);
                assert!(recoil.is_finite(), "{weapon_id} frame {frame}: {recoil}");
                assert!(recoil <= prev, "{weapon_id} frame {frame} rose");
                assert!(recoil >= 0.0 && recoil <= start);
                prev = recoil;
                if recoil == 0.0 && settled.is_none() {
                    settled = Some(frame);
                }
            }
            assert_eq!(recoil, 0.0, "{weapon_id} never settled");
            settled.expect("settle frame")
        };

        // SMG settles to exact zero no later than 8 frames (~133 ms).
        let smg_frames = settle_frame("smg");
        assert!(smg_frames <= 8, "smg took {smg_frames} frames");
        // Rifle (~1.0 weight at 5/s) settles on the nominal 12th frame; f32
        // accumulation leaves one ulp that the 13th frame clears.
        let rifle_frames = settle_frame("rifle");
        assert_eq!(rifle_frames, 13, "rifle took {rifle_frames} frames");
        let mut rifle = viewmodel_kick_scale("rifle");
        for _ in 0..11 {
            rifle = viewmodel_kick_decay(rifle, dt, "rifle");
        }
        assert!(rifle > 0.0, "rifle should still kick after 11 frames");
        // Sniper is heavier and recovers slower (0.85x): still kicking after
        // 12 frames, gone within 20 (settles at frame 20 at 60 Hz).
        let mut sniper = viewmodel_kick_scale("sniper");
        for _ in 0..12 {
            sniper = viewmodel_kick_decay(sniper, dt, "sniper");
        }
        assert!(sniper > 0.0, "sniper still kicking at 12 frames: {sniper}");
        let sniper_frames = settle_frame("sniper");
        assert!(sniper_frames > 12, "sniper took {sniper_frames} frames");
        assert!(sniper_frames <= 20, "sniper took {sniper_frames} frames");
        // SMG settles strictly earlier than the sniper.
        assert!(smg_frames < sniper_frames);
    }

    #[test]
    fn tracer_width_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown and empty ids fall back to it.
        assert_eq!(tracer_width_scale("rifle"), 1.0);
        assert_eq!(tracer_width_scale("plasma-launcher"), 1.0);
        assert_eq!(tracer_width_scale(""), 1.0);
        // Exact per-weapon multipliers.
        let smg = tracer_width_scale("smg");
        let shotgun = tracer_width_scale("shotgun");
        let rifle = tracer_width_scale("rifle");
        let lmg = tracer_width_scale("lmg");
        let sniper = tracer_width_scale("sniper");
        assert!((sniper - 1.5).abs() < 1e-6, "sniper {sniper}");
        assert!((lmg - 1.2).abs() < 1e-6, "lmg {lmg}");
        assert!((shotgun - 0.85).abs() < 1e-6, "shotgun {shotgun}");
        assert!((smg - 0.75).abs() < 1e-6, "smg {smg}");
        // Ordering: heavy single-shot streaks read thicker than rapid fire.
        assert!(smg < shotgun, "smg {smg} shotgun {shotgun}");
        assert!(shotgun < rifle, "shotgun {shotgun} rifle {rifle}");
        assert!(rifle < lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg < sniper, "lmg {lmg} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded scale.
        for w in weapon_catalog() {
            let s = tracer_width_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.5..=2.0).contains(&s), "{} scale {s}", w.id);
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(tracer_width_scale(id), tracer_width_scale(id));
        }
        // Base thickness constant preserves the historical rifle look.
        assert_eq!(TRACER_BASE_WIDTH_M, 0.05);
        assert!(TRACER_BASE_WIDTH_M.is_finite() && TRACER_BASE_WIDTH_M > 0.0);
    }

    #[test]
    fn tracer_width_scale_keeps_widths_positive_across_life() {
        let thickness =
            |scale: f32, t01: f32| TRACER_BASE_WIDTH_M * scale * (1.0 - t01).powf(1.5).max(0.12);
        let smg = tracer_width_scale("smg");
        let sniper = tracer_width_scale("sniper");
        let samples = [0.0_f32, 0.25, 0.5, 0.75, 1.0];
        for t01 in samples {
            // SMG stays thinner than the sniper bolt at every life sample.
            let smg_t = thickness(smg, t01);
            let sniper_t = thickness(sniper, t01);
            assert!(smg_t.is_finite() && smg_t > 0.0, "smg t01={t01}: {smg_t}");
            assert!(
                sniper_t.is_finite() && sniper_t > 0.0,
                "sniper t01={t01}: {sniper_t}"
            );
            assert!(smg_t < sniper_t, "t01={t01}: smg {smg_t} sniper {sniper_t}");
            // Endpoints pin the taper curve: full base width at birth and
            // the 0.12 floor at expiry, scaled by the weapon multiplier.
            let base = TRACER_BASE_WIDTH_M * smg;
            if t01 == 0.0 {
                assert!((smg_t - base).abs() < 1e-6, "t01=0 smg {smg_t}");
            }
            if t01 == 1.0 {
                assert!((smg_t - base * 0.12).abs() < 1e-6, "t01=1 smg {smg_t}");
            }
        }
        // Every catalog weapon, at every sample, stays finite and positive.
        for w in weapon_catalog() {
            let scale = tracer_width_scale(&w.id);
            for t01 in samples {
                let t = thickness(scale, t01);
                assert!(t.is_finite() && t > 0.0, "{} t01={t01} thickness {t}", w.id);
            }
        }
    }

    #[test]
    fn tracer_spark_scale_pops_shimmers_and_guards() {
        let head_amp = TRACER_HEAD_POP_AMP;
        let head_frac = TRACER_HEAD_POP_FRAC;
        let amp = TRACER_SPARK_AMP;
        let cycles = TRACER_SPARK_CYCLES;
        assert!((head_amp - 0.35).abs() < 1e-6, "head_amp {head_amp}");
        assert!((head_frac - 0.18).abs() < 1e-6, "head_frac {head_frac}");
        assert!((amp - 0.10).abs() < 1e-6, "amp {amp}");
        assert!((cycles - 2.0).abs() < 1e-6, "cycles {cycles}");
        assert!(head_amp.is_finite() && head_amp > 0.0);
        assert!(head_frac.is_finite() && head_frac > 0.0);
        assert!(amp.is_finite() && amp > 0.0);
        assert!(cycles.is_finite() && cycles > 0.0);
        // Non-finite input falls back to the identity factor.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(tracer_spark_scale(bad), 1.0);
        }
        // Spawn peaks at 1.0 + head_amp (1.35x).
        let at_spawn = tracer_spark_scale(0.0);
        assert!(
            (at_spawn - (1.0 + head_amp)).abs() < 1e-6,
            "spawn {at_spawn}"
        );
        // Halfway through the head pop window both terms contribute.
        let half_t = head_frac * 0.5;
        let at_half = tracer_spark_scale(half_t);
        let expect_half =
            1.0 + head_amp * 0.5 + amp * (half_t * cycles * std::f32::consts::TAU).sin();
        assert!(
            (at_half - expect_half).abs() < 1e-5,
            "half {at_half} expect {expect_half}"
        );
        // At the end of the pop window only the shimmer remains.
        let at_frac = tracer_spark_scale(head_frac);
        let expect_frac = 1.0 + amp * (head_frac * cycles * std::f32::consts::TAU).sin();
        assert!(
            (at_frac - expect_frac).abs() < 1e-5,
            "frac {at_frac} expect {expect_frac}"
        );
        // Expiry ends exactly at the identity factor.
        let at_end = tracer_spark_scale(1.0);
        assert!((at_end - 1.0).abs() < 1e-5, "end {at_end}");
        // Out-of-range input clamps to the endpoints.
        let at_neg = tracer_spark_scale(-0.2);
        assert!(
            (at_neg - at_spawn).abs() < 1e-6,
            "neg {at_neg} spawn {at_spawn}"
        );
        let at_over = tracer_spark_scale(1.5);
        assert!(
            (at_over - at_end).abs() < 1e-6,
            "over {at_over} end {at_end}"
        );
        // Sweep: finite, bounded, deterministic across normalized life.
        for i in 0..=100 {
            let t = i as f32 / 100.0;
            let s = tracer_spark_scale(t);
            assert!(s.is_finite(), "t={t} non-finite {s}");
            assert!(
                s >= 1.0 - amp - 1e-5 && s <= 1.0 + head_amp + amp + 1e-5,
                "t={t} out of bounds {s}"
            );
            assert_eq!(s.to_bits(), tracer_spark_scale(t).to_bits(), "t={t}");
        }
    }

    #[test]
    fn tracer_spark_scale_eased_settles_head_pop_quadratically() {
        let amp = TRACER_HEAD_POP_AMP;
        let frac = TRACER_HEAD_POP_FRAC;
        let spark = TRACER_SPARK_AMP;
        let cycles = TRACER_SPARK_CYCLES;
        assert!((amp - 0.35).abs() < 1e-6, "amp {amp}");
        assert!((frac - 0.18).abs() < 1e-6, "frac {frac}");
        assert!((spark - 0.10).abs() < 1e-6, "spark {spark}");
        assert!((cycles - 2.0).abs() < 1e-6, "cycles {cycles}");
        // Non-finite input falls back to the identity factor.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(tracer_spark_scale_eased(bad), 1.0);
        }
        // Spawn keeps the historical 1.35x peak (shimmer is zero at t=0).
        let at_spawn = tracer_spark_scale_eased(0.0);
        assert!((at_spawn - (1.0 + amp)).abs() < 1e-5, "spawn {at_spawn}");
        // Inside the head window the residual decays as rest^2, so eased is
        // strictly below the legacy linear curve.
        for (scale, expect_rest2) in [(0.25_f32, 0.5625_f32), (0.5, 0.25), (0.75, 0.0625)] {
            let t = frac * scale;
            let got = tracer_spark_scale_eased(t);
            let expect =
                1.0 + amp * expect_rest2 + spark * (t * cycles * std::f32::consts::TAU).sin();
            assert!(
                (got - expect).abs() < 1e-5,
                "t={t} eased {got} expect {expect}"
            );
        }
        // Outside the head window (window end, mid-life, expiry) the eased
        // curve matches the legacy linear helper exactly.
        for t in [frac, 0.5_f32, 1.0] {
            let eased = tracer_spark_scale_eased(t);
            let legacy = tracer_spark_scale(t);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "t={t} eased {eased} legacy {legacy}"
            );
        }
        // Out-of-range input clamps to the endpoints like legacy.
        let legacy_spawn = tracer_spark_scale(0.0);
        let legacy_end = tracer_spark_scale(1.0);
        assert!(
            (tracer_spark_scale_eased(-0.2) - legacy_spawn).abs() < 1e-6,
            "neg clamp"
        );
        assert!(
            (tracer_spark_scale_eased(1.5) - legacy_end).abs() < 1e-6,
            "over clamp"
        );
        // Sweep: finite, bounded, never above legacy, deterministic.
        for i in 0..=100 {
            let t = i as f32 / 99.0;
            let eased = tracer_spark_scale_eased(t);
            let legacy = tracer_spark_scale(t);
            assert!(eased.is_finite(), "t={t} non-finite {eased}");
            assert!(
                eased >= 1.0 - spark - 1e-4 && eased <= 1.0 + amp + spark + 1e-4,
                "t={t} out of bounds {eased}"
            );
            assert!(
                eased <= legacy + 1e-6,
                "t={t} eased {eased} above legacy {legacy}"
            );
            assert_eq!(
                eased.to_bits(),
                tracer_spark_scale_eased(t).to_bits(),
                "t={t}"
            );
        }
        // Sampled interior points drop at least 1e-3 below legacy.
        for scale in [0.25_f32, 0.5, 0.75] {
            let t = frac * scale;
            let eased = tracer_spark_scale_eased(t);
            let legacy = tracer_spark_scale(t);
            assert!(
                eased <= legacy - 1e-3,
                "t={t} eased {eased} legacy {legacy}"
            );
        }
    }

    #[test]
    fn tracer_spark_scale_eased_matches_legacy_outside_head_window_and_settles_faster() {
        let amp = TRACER_HEAD_POP_AMP;
        let frac = TRACER_HEAD_POP_FRAC;
        // Endpoints and outside-window samples match the legacy helper.
        for t in [0.0_f32, -0.2, frac, 0.3, 1.0, 1.5] {
            let eased = tracer_spark_scale_eased(t);
            let legacy = tracer_spark_scale(t);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "t={t} eased {eased} legacy {legacy}"
            );
        }
        // Interior points settle strictly faster while staying in bounds.
        for frac_0 in [0.25_f32, 0.5, 0.75] {
            let t = frac * frac_0;
            let eased = tracer_spark_scale_eased(t);
            let legacy = tracer_spark_scale(t);
            assert!(
                eased <= legacy - 1e-3,
                "t={t} eased {eased} legacy {legacy}"
            );
            assert!(
                eased >= 1.0 - TRACER_SPARK_AMP - 1e-4,
                "t={t} eased {eased} below bounds"
            );
            assert!((amp - 0.35).abs() < 1e-6, "amp {amp}");
        }
        // Deterministic at repeated evaluation.
        let t = frac * 0.3;
        assert_eq!(
            tracer_spark_scale_eased(t).to_bits(),
            tracer_spark_scale_eased(t).to_bits()
        );
    }

    #[test]
    fn tracer_spark_scale_boosts_spawn_and_respects_taper() {
        let samples = [0.0_f32, 0.05, 0.09, 0.18, 0.5, 0.9, 1.0];
        for t01 in samples {
            let taper = (1.0 - t01).powf(1.5).max(0.12);
            let effective = taper * tracer_spark_scale(t01);
            assert!(
                effective.is_finite() && effective > 0.0,
                "t01={t01} {effective}"
            );
            assert!(
                effective <= 1.45 * taper + 1e-5,
                "t01={t01} effective {effective} above 1.45x taper {taper}"
            );
        }
        let at_spawn = (1.0_f32).powf(1.5).max(0.12) * tracer_spark_scale(0.0);
        assert!((at_spawn - 1.0 * 1.35).abs() < 1e-6, "spawn {at_spawn}");
        let taper_01 = (0.9_f32).powf(1.5);
        let eff_01 = taper_01 * tracer_spark_scale(0.1);
        let expect_01 = (0.9_f32).powf(1.5) * tracer_spark_scale(0.1);
        assert!(
            (eff_01 - expect_01).abs() < 1e-6,
            "0.1 {eff_01} expect {expect_01}"
        );
        assert!(
            eff_01 > (0.9_f32).powf(1.5),
            "head pop should boost early thickness"
        );
        let at_end = (1.0_f32 - 1.0).powf(1.5).max(0.12) * tracer_spark_scale(1.0);
        assert!((at_end - 0.12).abs() < 1e-6, "end {at_end}");
        for t01 in samples {
            let taper = (1.0 - t01).powf(1.5).max(0.12);
            let a = taper * tracer_spark_scale(t01);
            let b = taper * tracer_spark_scale(t01);
            assert_eq!(a.to_bits(), b.to_bits(), "t01={t01}");
        }
    }

    #[test]
    fn tracer_life_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown and empty ids fall back to it.
        assert_eq!(tracer_life_scale("rifle"), 1.0);
        assert_eq!(tracer_life_scale("plasma-launcher"), 1.0);
        assert_eq!(tracer_life_scale(""), 1.0);
        // Exact per-weapon lifetime multipliers.
        let smg = tracer_life_scale("smg");
        let shotgun = tracer_life_scale("shotgun");
        let rifle = tracer_life_scale("rifle");
        let lmg = tracer_life_scale("lmg");
        let sniper = tracer_life_scale("sniper");
        assert!((sniper - 1.4).abs() < 1e-6, "sniper {sniper}");
        assert!((lmg - 1.15).abs() < 1e-6, "lmg {lmg}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((smg - 0.8).abs() < 1e-6, "smg {smg}");
        // Ordering: heavy guns linger longer than rapid fire.
        assert!(smg < shotgun, "smg {smg} shotgun {shotgun}");
        assert!(shotgun < rifle, "shotgun {shotgun} rifle {rifle}");
        assert!(rifle < lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg < sniper, "lmg {lmg} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded scale.
        for w in weapon_catalog() {
            let s = tracer_life_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.5..=1.5).contains(&s), "{} scale {s}", w.id);
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(tracer_life_scale(id), tracer_life_scale(id));
        }
    }

    #[test]
    fn tracer_life_s_scales_base_and_stays_positive() {
        assert!((tracer_life_s("rifle") - TRACER_LIFE_S).abs() < 1e-6);
        assert!((tracer_life_s("sniper") - TRACER_LIFE_S * 1.4).abs() < 1e-6);
        assert!((tracer_life_s("smg") - TRACER_LIFE_S * 0.8).abs() < 1e-6);
        assert!((tracer_life_s("lmg") - TRACER_LIFE_S * 1.15).abs() < 1e-6);
        assert!((tracer_life_s("shotgun") - TRACER_LIFE_S * 0.9).abs() < 1e-6);
        assert!(tracer_life_s("sniper") > tracer_life_s("rifle"));
        assert!(tracer_life_s("rifle") > tracer_life_s("smg"));
        for w in weapon_catalog() {
            let life = tracer_life_s(&w.id);
            assert!(life.is_finite() && life > 0.0, "{} life {life}", w.id);
            assert!(
                life <= TRACER_LIFE_S * 1.5 + 1e-6,
                "{} life {life} above bound",
                w.id
            );
            assert!(
                life >= TRACER_LIFE_S * 0.5 - 1e-6,
                "{} life {life} below bound",
                w.id
            );
        }
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(tracer_life_s(id), tracer_life_s(id));
        }
    }

    #[test]
    fn tracer_pool_entries_carry_life_scale() {
        // Pool entries store the sanitised per-weapon lifetime multiplier:
        // non-finite input falls back to the legacy 1.0, finite input clamps
        // to the 0.5..=1.5 window.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(sanitize_tracer_life_scale(bad), 1.0);
        }
        assert_eq!(sanitize_tracer_life_scale(0.0), 0.5);
        assert_eq!(sanitize_tracer_life_scale(-4.0), 0.5);
        assert_eq!(sanitize_tracer_life_scale(99.0), 1.5);
        assert_eq!(sanitize_tracer_life_scale(1.2), 1.2);
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            let raw = tracer_life_scale(id);
            assert_eq!(sanitize_tracer_life_scale(raw), raw, "{id}");
        }
        // The active-loop lifetime formula keeps expiry and t01 driven by the
        // stored scale (and defaults legacy/zero entries to the 0.5 floor).
        let life = |scale: f32| (TRACER_LIFE_S * scale.max(0.5)).max(1e-3);
        assert!((life(1.0) - TRACER_LIFE_S).abs() < 1e-6);
        assert!((life(tracer_life_scale("sniper")) - TRACER_LIFE_S * 1.4).abs() < 1e-6);
        assert!((life(tracer_life_scale("smg")) - TRACER_LIFE_S * 0.8).abs() < 1e-6);
        assert!((life(0.0) - TRACER_LIFE_S * 0.5).abs() < 1e-6);
        assert!(life(f32::NAN) > 0.0 && life(f32::NAN).is_finite());
    }

    #[test]
    fn viewmodel_strafe_lag_target_signs_and_guards() {
        let max = VIEWMODEL_STRAFE_LAG_MAX_M;
        let response = VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S;
        for c in [max, response] {
            assert!(c.is_finite() && c > 0.0, "constant {c}");
        }
        // Rest gives exactly zero lag.
        assert_eq!(viewmodel_strafe_lag_target(0.0), 0.0);
        // Moving right relative to the view lags the gun left (negative
        // right-axis offset), symmetric for moving left.
        assert_eq!(viewmodel_strafe_lag_target(5.0), -max);
        assert_eq!(viewmodel_strafe_lag_target(-5.0), max);
        let half_right = viewmodel_strafe_lag_target(2.5);
        assert!(half_right.is_finite());
        assert!(
            (half_right + 0.5 * max).abs() < 1e-6,
            "half right {half_right}"
        );
        let half_left = viewmodel_strafe_lag_target(-2.5);
        assert!(half_left.is_finite());
        assert!(
            (half_left - 0.5 * max).abs() < 1e-6,
            "half left {half_left}"
        );
        // Saturation beyond the reference strafe speed.
        assert_eq!(viewmodel_strafe_lag_target(50.0), -max);
        assert_eq!(viewmodel_strafe_lag_target(-50.0), max);
        // Non-finite speeds yield exactly zero.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(viewmodel_strafe_lag_target(bad), 0.0, "speed {bad}");
        }
        // Sweep: always finite and within +/-MAX.
        for speed in [
            -1e30_f32, -50.0, -5.0, -2.5, -0.1, 0.0, 0.1, 2.5, 5.0, 50.0, 1e30,
        ] {
            let r = viewmodel_strafe_lag_target(speed);
            assert!(r.is_finite(), "speed {speed} gave {r}");
            assert!((-max..=max).contains(&r), "speed {speed} gave {r}");
        }
        // Deterministic: repeated calls give identical bits.
        for speed in [-5.0_f32, -2.5, 0.0, 2.5, 5.0] {
            assert_eq!(
                viewmodel_strafe_lag_target(speed).to_bits(),
                viewmodel_strafe_lag_target(speed).to_bits(),
                "speed {speed}"
            );
        }
    }

    #[test]
    fn viewmodel_strafe_lag_step_eases_and_guards() {
        let max = VIEWMODEL_STRAFE_LAG_MAX_M;
        // dt 0, negative dt and -0.0 hold the clamped current lag.
        assert_eq!(viewmodel_strafe_lag_step(0.01, max, 0.0), 0.01);
        assert_eq!(viewmodel_strafe_lag_step(0.01, -max, -1.0), 0.01);
        assert_eq!(viewmodel_strafe_lag_step(0.01, 0.0, -0.0), 0.01);
        // Zero dt with out-of-range current clamps to +/-MAX.
        assert_eq!(viewmodel_strafe_lag_step(max * 2.0, 0.0, 0.0), max);
        assert_eq!(viewmodel_strafe_lag_step(-max * 2.0, 0.0, 0.0), -max);
        // NaN / infinite dt holds the clamped current lag.
        for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                viewmodel_strafe_lag_step(0.01, max, bad_dt),
                0.01,
                "dt {bad_dt}"
            );
            assert_eq!(
                viewmodel_strafe_lag_step(max * 2.0, 0.0, bad_dt),
                max,
                "dt {bad_dt}"
            );
            assert_eq!(
                viewmodel_strafe_lag_step(-max * 2.0, 0.0, bad_dt),
                -max,
                "dt {bad_dt}"
            );
        }
        // Non-finite current snaps to the clamped finite target, or 0.0 when
        // the target is also non-finite.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                viewmodel_strafe_lag_step(bad, 0.5 * max, 1.0 / 60.0),
                0.5 * max,
                "current {bad}"
            );
            assert_eq!(
                viewmodel_strafe_lag_step(bad, max * 3.0, 1.0 / 60.0),
                max,
                "current {bad}"
            );
            assert_eq!(
                viewmodel_strafe_lag_step(bad, -max * 3.0, 1.0 / 60.0),
                -max,
                "current {bad}"
            );
            assert_eq!(
                viewmodel_strafe_lag_step(bad, f32::NAN, 1.0 / 60.0),
                0.0,
                "current {bad}"
            );
            assert_eq!(
                viewmodel_strafe_lag_step(bad, f32::INFINITY, 1.0 / 60.0),
                0.0,
                "current {bad}"
            );
            assert_eq!(
                viewmodel_strafe_lag_step(bad, f32::NEG_INFINITY, 1.0 / 60.0),
                0.0,
                "current {bad}"
            );
        }
        // Non-finite target returns the clamped current lag.
        assert_eq!(viewmodel_strafe_lag_step(0.01, f32::NAN, 1.0 / 60.0), 0.01);
        assert_eq!(
            viewmodel_strafe_lag_step(0.01, f32::INFINITY, 1.0 / 60.0),
            0.01
        );
        assert_eq!(
            viewmodel_strafe_lag_step(0.01, f32::NEG_INFINITY, 1.0 / 60.0),
            0.01
        );
        assert_eq!(
            viewmodel_strafe_lag_step(max * 2.0, f32::NAN, 1.0 / 60.0),
            max
        );
        assert_eq!(
            viewmodel_strafe_lag_step(-max * 2.0, f32::NAN, 1.0 / 60.0),
            -max
        );
        // dt = 1 / response gives k = 1.0 and lands fully on the target.
        let full_dt = 1.0 / VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S;
        for &(cur, tgt) in &[
            (0.0_f32, max),
            (0.0, -max),
            (max, 0.0),
            (-max, 0.0),
            (0.25 * max, -max),
        ] {
            let got = viewmodel_strafe_lag_step(cur, tgt, full_dt);
            assert!((got - tgt).abs() < 1e-6, "full dt {cur}->{tgt} gave {got}");
        }
        // Half a response time moves halfway toward the target.
        let half_dt = 0.5 / VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S;
        let half = viewmodel_strafe_lag_step(0.0, max, half_dt);
        assert!(half.is_finite());
        assert!((half - 0.5 * max).abs() < 1e-6, "half {half}");
        let half_back = viewmodel_strafe_lag_step(max, -max, half_dt);
        assert!(half_back.is_finite());
        assert!(half_back.abs() < 1e-6, "half back {half_back}");
        // Repeated steps converge toward the target without overshoot.
        let dt = 1.0 / 60.0;
        let target = -max;
        let mut lag = 0.0_f32;
        let mut prev = lag;
        for i in 0..120 {
            lag = viewmodel_strafe_lag_step(lag, target, dt);
            assert!(lag.is_finite(), "frame {i} gave {lag}");
            assert!(lag <= prev, "frame {i} rose: {lag} > {prev}");
            assert!((target..=0.0).contains(&lag), "frame {i} overshot: {lag}");
            assert!((-max..=max).contains(&lag), "frame {i} left bounds: {lag}");
            prev = lag;
        }
        assert!((lag - target).abs() < 1e-4, "lag after 2 s was {lag}");
        // Zero target relaxes the lag toward zero, monotonically, and
        // eventually reaches exactly 0.0.
        let mut prev = lag;
        let mut reached_zero = false;
        for i in 0..5000 {
            lag = viewmodel_strafe_lag_step(lag, 0.0, dt);
            assert!(lag.is_finite(), "frame {i} gave {lag}");
            assert!(lag >= prev, "frame {i} fell: {lag} < {prev}");
            assert!((-max..=0.0).contains(&lag), "frame {i} overshot: {lag}");
            assert!((-max..=max).contains(&lag), "frame {i} left bounds: {lag}");
            prev = lag;
            if lag == 0.0 {
                reached_zero = true;
                break;
            }
        }
        assert!(reached_zero, "target 0 never reached exact 0.0; at {lag}");
        assert_eq!(lag, 0.0);
        // Out-of-range finite current/target always clamp / stay in bounds.
        for &(cur, tgt) in &[
            (-1.0_f32, 1.0_f32),
            (1.0, -1.0),
            (-1.0, -1.0),
            (1.0, 1.0),
            (max * 4.0, -max * 4.0),
        ] {
            // Even with dt = 0 the out-of-range current clamps immediately.
            let held = viewmodel_strafe_lag_step(cur, tgt, 0.0);
            assert!(held.is_finite() && (-max..=max).contains(&held));
            let mut v = cur;
            for _ in 0..120 {
                v = viewmodel_strafe_lag_step(v, tgt, dt);
                assert!(
                    v.is_finite() && (-max..=max).contains(&v),
                    "{cur}->{tgt} gave {v}"
                );
            }
        }
    }

    #[test]
    fn viewmodel_strafe_lag_simulation_60hz() {
        let max = VIEWMODEL_STRAFE_LAG_MAX_M;
        let dt = 1.0_f32 / 60.0;
        let target = viewmodel_strafe_lag_target(5.0);
        assert_eq!(target, -max);
        // Frame one moves exactly by k = RESPONSE * dt.
        let k = (VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S * dt).clamp(0.0, 1.0);
        let mut lag = 0.0_f32;
        lag = viewmodel_strafe_lag_step(lag, target, dt);
        let expected_first = target * k;
        assert!(
            (lag - expected_first).abs() < 1e-5,
            "first frame {lag} vs {expected_first}"
        );
        assert!(lag < 0.0 && lag >= target, "first frame {lag}");
        // Within ~30 frames the lag is within 1% of the saturation target.
        let mut prev = lag;
        let mut within_one_percent_at = None;
        for frame in 2..=30 {
            lag = viewmodel_strafe_lag_step(lag, target, dt);
            assert!(lag.is_finite(), "frame {frame} gave {lag}");
            assert!(lag <= prev, "frame {frame} rose: {lag} > {prev}");
            assert!(lag >= target, "frame {frame} overshot: {lag}");
            assert!(
                (-max..=max).contains(&lag),
                "frame {frame} left bounds: {lag}"
            );
            prev = lag;
            if (lag - target).abs() <= 0.01 * max && within_one_percent_at.is_none() {
                within_one_percent_at = Some(frame);
            }
        }
        let reached = within_one_percent_at.expect("did not get within 1% within 30 frames");
        assert!(reached <= 30, "reached 1% at frame {reached}");
        assert!(
            (lag - target).abs() <= 0.01 * max,
            "after 30 frames lag was {lag}, target {target}"
        );
        // Releasing the strafe (target 0) decays monotonically back to rest.
        let mut prev = lag;
        for frame in 0..600 {
            lag = viewmodel_strafe_lag_step(lag, 0.0, dt);
            assert!(lag.is_finite(), "decay frame {frame} gave {lag}");
            assert!(lag >= prev, "decay frame {frame} fell: {lag} < {prev}");
            assert!(lag <= 0.0, "decay frame {frame} crossed zero: {lag}");
            assert!(
                (-max..=max).contains(&lag),
                "decay frame {frame} left bounds: {lag}"
            );
            prev = lag;
        }
        assert!(lag.abs() < 1e-4, "lag after decay was {lag}");
        // Full left/right reversal sweep never exceeds +/-MAX.
        let mut lag = 0.0_f32;
        for frame in 0..600 {
            let tgt = if (frame / 30) % 2 == 0 {
                viewmodel_strafe_lag_target(5.0)
            } else {
                viewmodel_strafe_lag_target(-5.0)
            };
            lag = viewmodel_strafe_lag_step(lag, tgt, dt);
            assert!(lag.is_finite(), "sweep frame {frame} gave {lag}");
            assert!(
                (-max..=max).contains(&lag),
                "sweep frame {frame} left bounds: {lag}"
            );
        }
    }

    #[test]
    fn viewmodel_strafe_lag_response_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_strafe_lag_response_scale("rifle"), 1.0);
        assert_eq!(viewmodel_strafe_lag_response_scale(""), 1.0);
        assert_eq!(viewmodel_strafe_lag_response_scale("railgun"), 1.0);
        // Exact per-weapon multipliers.
        let sniper = viewmodel_strafe_lag_response_scale("sniper");
        let shotgun = viewmodel_strafe_lag_response_scale("shotgun");
        let lmg = viewmodel_strafe_lag_response_scale("lmg");
        let smg = viewmodel_strafe_lag_response_scale("smg");
        let rifle = viewmodel_strafe_lag_response_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle {rifle}");
        // Every scale is finite, positive and inside the documented bounds.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let s = viewmodel_strafe_lag_response_scale(id);
            assert!(s.is_finite() && s > 0.0, "{id:?} scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id:?} scale {s}");
        }
        // Ordering: SMG snaps quickest, heavy guns ease slowest.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "unknown", ""] {
            assert_eq!(
                viewmodel_strafe_lag_response_scale(id).to_bits(),
                viewmodel_strafe_lag_response_scale(id).to_bits()
            );
        }
        // Every catalog weapon maps to a finite, positive, bounded scale.
        for w in weapon_catalog() {
            let s = viewmodel_strafe_lag_response_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} scale {s}", w.id);
        }
        // The catalog's rifle entry keeps the exact 1.0 baseline.
        for w in weapon_catalog() {
            if w.id == "rifle" {
                assert_eq!(viewmodel_strafe_lag_response_scale(&w.id), 1.0);
            }
        }
    }

    #[test]
    fn viewmodel_strafe_lag_step_for_scales_response_and_guards() {
        let max = VIEWMODEL_STRAFE_LAG_MAX_M;
        let base = VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S;
        let dt = 1.0_f32 / 60.0;
        // Rifle, empty and unknown ids reproduce viewmodel_strafe_lag_step
        // exactly.
        for id in ["rifle", "", "railgun"] {
            for (c, t, step) in [
                (0.0_f32, max, 1.0_f32 / 60.0),
                (0.4 * max, 0.0, 0.02),
                (0.7 * max, -max, 0.03),
                (0.4 * max, max, 0.0),
            ] {
                assert_eq!(
                    viewmodel_strafe_lag_step_for(c, t, step, id),
                    viewmodel_strafe_lag_step(c, t, step),
                    "id {id:?} c {c} t {t} dt {step}"
                );
            }
        }
        // Single frame from 0 -> max at 60 Hz eases at base_rate * scale.
        let sniper_one = viewmodel_strafe_lag_step_for(0.0, max, dt, "sniper");
        let rifle_one = viewmodel_strafe_lag_step_for(0.0, max, dt, "rifle");
        let smg_one = viewmodel_strafe_lag_step_for(0.0, max, dt, "smg");
        let want_sniper_one = max * (base * 0.85) / 60.0;
        let want_rifle_one = max * (base / 60.0);
        let want_smg_one = max * (base * 1.25) / 60.0;
        assert!(
            (sniper_one - want_sniper_one).abs() < 1e-9,
            "sniper one {sniper_one} vs {want_sniper_one}"
        );
        assert!(
            (rifle_one - want_rifle_one).abs() < 1e-9,
            "rifle one {rifle_one} vs {want_rifle_one}"
        );
        assert!(
            (smg_one - want_smg_one).abs() < 1e-9,
            "smg one {smg_one} vs {want_smg_one}"
        );
        // From 0.4 * max toward max at 30 Hz: heavier guns ease less far.
        let step_30 = 1.0_f32 / 30.0;
        let sniper_mid = viewmodel_strafe_lag_step_for(0.4 * max, max, step_30, "sniper");
        let rifle_mid = viewmodel_strafe_lag_step_for(0.4 * max, max, step_30, "rifle");
        let smg_mid = viewmodel_strafe_lag_step_for(0.4 * max, max, step_30, "smg");
        let want_sniper_mid = 0.4 * max + 0.6 * max * (base * 0.85) / 30.0;
        let want_rifle_mid = 0.4 * max + 0.6 * max * (base / 30.0);
        let want_smg_mid = 0.4 * max + 0.6 * max * (base * 1.25) / 30.0;
        assert!(
            (sniper_mid - want_sniper_mid).abs() < 1e-9,
            "sniper mid {sniper_mid} vs {want_sniper_mid}"
        );
        assert!(
            (rifle_mid - want_rifle_mid).abs() < 1e-9,
            "rifle mid {rifle_mid} vs {want_rifle_mid}"
        );
        assert!(
            (smg_mid - want_smg_mid).abs() < 1e-9,
            "smg mid {smg_mid} vs {want_smg_mid}"
        );
        let all_ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        // Large dt lands exactly on the clamped target for every id.
        for id in all_ids {
            assert_eq!(
                viewmodel_strafe_lag_step_for(0.0, max, 10.0, id),
                max,
                "id {id:?}"
            );
            assert_eq!(
                viewmodel_strafe_lag_step_for(max, 0.0, 10.0, id),
                0.0,
                "id {id:?}"
            );
        }
        // Non-finite or non-positive dt returns clamped current unchanged.
        for id in all_ids {
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    viewmodel_strafe_lag_step_for(0.4 * max, max, bad_dt, id),
                    0.4 * max,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    viewmodel_strafe_lag_step_for(max * 2.0, 0.0, bad_dt, id),
                    max,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    viewmodel_strafe_lag_step_for(-max * 2.0, 0.0, bad_dt, id),
                    -max,
                    "id {id:?} dt {bad_dt}"
                );
            }
        }
        // Non-finite current snaps to the clamped finite target, or to 0.0
        // when the target is non-finite too.
        for id in all_ids {
            let snapped = viewmodel_strafe_lag_step_for(f32::NAN, 0.6 * max, dt, id);
            assert!(
                (snapped - 0.6 * max).abs() < 1e-9,
                "id {id:?} nan current gave {snapped}"
            );
            assert_eq!(
                viewmodel_strafe_lag_step_for(f32::NAN, f32::NAN, dt, id),
                0.0,
                "id {id:?}"
            );
        }
        // Non-finite target leaves current unchanged (clamped).
        for id in all_ids {
            for bad_target in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let held = viewmodel_strafe_lag_step_for(0.4 * max, bad_target, dt, id);
                assert!(
                    (held - 0.4 * max).abs() < 1e-9,
                    "id {id:?} target {bad_target} gave {held}"
                );
            }
        }
        // 120-frame 60 Hz ease in then out: finite, bounded, monotonic, ends
        // at exactly 0.0, deterministic, and SMG reaches 90% quicker than the
        // rifle which is quicker than the sniper.
        let mut nine_frames: Vec<(&str, usize)> = Vec::new();
        for id in all_ids {
            let mut lag = 0.0_f32;
            let mut rise = Vec::new();
            let mut reached_90 = None;
            for frame in 1..=120 {
                let before = lag;
                lag = viewmodel_strafe_lag_step_for(lag, max, dt, id);
                assert_eq!(
                    lag.to_bits(),
                    viewmodel_strafe_lag_step_for(before, max, dt, id).to_bits(),
                    "id {id:?} frame {frame} nondeterministic"
                );
                assert!(lag.is_finite(), "id {id:?} frame {frame} gave {lag}");
                assert!(
                    (-max..=max).contains(&lag),
                    "id {id:?} frame {frame} gave {lag}"
                );
                assert!(
                    lag >= before,
                    "id {id:?} frame {frame} fell: {lag} < {before}"
                );
                if lag >= 0.9 * max && reached_90.is_none() {
                    reached_90 = Some(frame);
                }
                rise.push(lag);
            }
            let frames = reached_90.expect("reached 90% of max");
            nine_frames.push((id, frames));
            // Replay produces the identical bit pattern.
            let mut replay = 0.0_f32;
            for (frame, expected) in (1..=120).zip(rise.iter()) {
                replay = viewmodel_strafe_lag_step_for(replay, max, dt, id);
                assert_eq!(
                    replay.to_bits(),
                    expected.to_bits(),
                    "id {id:?} replay frame {frame}"
                );
            }
            // Ease back out to exact rest.
            for frame in 1..=120 {
                let before = lag;
                lag = viewmodel_strafe_lag_step_for(lag, 0.0, dt, id);
                assert!(lag.is_finite(), "id {id:?} decay frame {frame} gave {lag}");
                assert!(
                    (-max..=max).contains(&lag),
                    "id {id:?} decay frame {frame} gave {lag}"
                );
                assert!(
                    lag <= before,
                    "id {id:?} decay frame {frame} rose: {lag} > {before}"
                );
            }
            assert_eq!(
                lag, 0.0,
                "id {id:?} did not settle at exactly 0.0 by frame 120"
            );
        }
        let frames_for = |id: &str| -> usize {
            nine_frames
                .iter()
                .find(|(wid, _)| *wid == id)
                .map(|(_, f)| *f)
                .expect("id sampled")
        };
        let smg_frames = frames_for("smg");
        let rifle_frames = frames_for("rifle");
        let sniper_frames = frames_for("sniper");
        assert_eq!(smg_frames, 10, "smg frames {smg_frames}");
        assert_eq!(rifle_frames, 13, "rifle frames {rifle_frames}");
        assert_eq!(sniper_frames, 16, "sniper frames {sniper_frames}");
        assert!(
            smg_frames < rifle_frames,
            "smg {smg_frames} rifle {rifle_frames}"
        );
        assert!(
            rifle_frames < sniper_frames,
            "rifle {rifle_frames} sniper {sniper_frames}"
        );
    }

    #[test]
    fn sprint_pose_target_only_sprint_is_one() {
        assert_eq!(sprint_pose_target(MoveState::Sprint), 1.0);
        for state in [
            MoveState::Walk,
            MoveState::Airborne,
            MoveState::Sliding,
            MoveState::Mantling,
            MoveState::Dead,
        ] {
            assert_eq!(sprint_pose_target(state), 0.0, "state {state:?}");
        }
        // Deterministic: repeated calls give bit-identical results.
        for state in [
            MoveState::Sprint,
            MoveState::Walk,
            MoveState::Airborne,
            MoveState::Sliding,
            MoveState::Mantling,
            MoveState::Dead,
        ] {
            assert_eq!(
                sprint_pose_target(state).to_bits(),
                sprint_pose_target(state).to_bits()
            );
        }
    }

    #[test]
    fn sprint_pose_step_eases_clamps_and_snaps() {
        let response = SPRINT_POSE_RESPONSE_PER_S;
        // Non-positive dt leaves current unchanged, clamped to 0..=1.
        assert_eq!(sprint_pose_step(0.4, 1.0, 0.0), 0.4);
        assert_eq!(sprint_pose_step(0.4, 0.0, 0.0), 0.4);
        assert_eq!(sprint_pose_step(0.4, 1.0, -1.0), 0.4);
        assert_eq!(sprint_pose_step(0.4, 0.0, -0.0), 0.4);
        assert_eq!(sprint_pose_step(1.5, 0.0, 0.0), 1.0);
        assert_eq!(sprint_pose_step(-0.5, 1.0, 0.0), 0.0);
        for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(sprint_pose_step(0.4, 1.0, bad_dt), 0.4, "dt {bad_dt}");
            assert_eq!(sprint_pose_step(0.4, 0.0, bad_dt), 0.4, "dt {bad_dt}");
            assert_eq!(sprint_pose_step(1.5, 0.0, bad_dt), 1.0, "dt {bad_dt}");
            assert_eq!(sprint_pose_step(-0.5, 1.0, bad_dt), 0.0, "dt {bad_dt}");
        }
        // Non-finite target leaves current unchanged, clamped to 0..=1.
        assert_eq!(sprint_pose_step(0.4, f32::NAN, 1.0 / 60.0), 0.4);
        assert_eq!(sprint_pose_step(1.5, f32::NAN, 1.0 / 60.0), 1.0);
        assert_eq!(sprint_pose_step(-0.5, f32::NAN, 1.0 / 60.0), 0.0);
        assert_eq!(sprint_pose_step(0.4, f32::INFINITY, 1.0 / 60.0), 0.4);
        assert_eq!(sprint_pose_step(1.5, f32::NEG_INFINITY, 1.0 / 60.0), 1.0);
        // Non-finite current snaps to the clamped target.
        assert_eq!(sprint_pose_step(f32::NAN, 0.6, 1.0 / 60.0), 0.6);
        assert_eq!(sprint_pose_step(f32::NAN, 1.5, 1.0 / 60.0), 1.0);
        assert_eq!(sprint_pose_step(f32::NAN, -0.5, 1.0 / 60.0), 0.0);
        assert_eq!(sprint_pose_step(f32::NAN, f32::NAN, 1.0 / 60.0), 0.0);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for target in [0.25_f32, 0.6, 1.5, -0.5, f32::NAN] {
                let got = sprint_pose_step(bad, target, 1.0 / 60.0);
                assert!(got.is_finite() && (0.0..=1.0).contains(&got));
            }
        }
        // A full response-time step (k = 1) lands on the target.
        assert_eq!(sprint_pose_step(0.4, 1.0, 1.0 / response), 1.0);
        assert_eq!(sprint_pose_step(0.4, 0.0, 1.0 / response), 0.0);
        // Half a response time from 0 -> 1 gives 0.5.
        let half = sprint_pose_step(0.0, 1.0, 0.5 / response);
        assert!((half - 0.5).abs() < 1e-6, "half {half}");
        // Large dt lands on the exact clamped target.
        assert_eq!(sprint_pose_step(0.0, 1.0, 10.0), 1.0);
        assert_eq!(sprint_pose_step(1.0, 0.0, 10.0), 0.0);
        assert_eq!(sprint_pose_step(0.0, 2.0, 10.0), 1.0);
        assert_eq!(sprint_pose_step(1.0, -1.0, 10.0), 0.0);
        // Repeated 60 Hz steps ease in monotonically and settle exactly at
        // 1.0. Exponential smoothing at 8 /s enters the 1e-6 snap band after
        // ~97 frames (~1.6 s); allow headroom up to 128 frames.
        let dt = 1.0_f32 / 60.0;
        let mut w = 0.0_f32;
        let mut reached_full_at = None;
        let mut prev = w;
        for frame in 1..=128 {
            w = sprint_pose_step(w, 1.0, dt);
            assert!(w.is_finite(), "frame {frame} gave {w}");
            assert!((0.0..=1.0).contains(&w), "frame {frame} gave {w}");
            assert!(w >= prev, "frame {frame} fell: {w} < {prev}");
            prev = w;
            if w == 1.0 && reached_full_at.is_none() {
                reached_full_at = Some(frame);
            }
        }
        let reached = reached_full_at.expect("did not settle at exactly 1.0");
        assert!(reached <= 128, "settled at frame {reached}");
        // Once settled it stays exactly 1.0.
        for _ in 0..60 {
            w = sprint_pose_step(w, 1.0, dt);
            assert_eq!(w, 1.0);
        }
        // Flipping the target to 0.0 decays monotonically to exactly 0.0.
        let mut reached_zero_at = None;
        let mut prev = w;
        for frame in 1..=128 {
            w = sprint_pose_step(w, 0.0, dt);
            assert!(w.is_finite(), "decay frame {frame} gave {w}");
            assert!((0.0..=1.0).contains(&w), "decay frame {frame} gave {w}");
            assert!(w <= prev, "decay frame {frame} rose: {w} > {prev}");
            prev = w;
            if w == 0.0 && reached_zero_at.is_none() {
                reached_zero_at = Some(frame);
            }
        }
        let reached_zero = reached_zero_at.expect("did not settle at exactly 0.0");
        assert!(reached_zero <= 128, "settled at frame {reached_zero}");
        for _ in 0..60 {
            w = sprint_pose_step(w, 0.0, dt);
            assert_eq!(w, 0.0);
        }
        // Constants are finite and positive.
        for c in [
            SPRINT_POSE_DOWN_M,
            SPRINT_POSE_BACK_M,
            SPRINT_POSE_ROLL_RAD,
            SPRINT_POSE_RESPONSE_PER_S,
        ] {
            assert!(c.is_finite() && c > 0.0, "constant {c}");
        }
    }

    #[test]
    fn viewmodel_sprint_response_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_sprint_response_scale("rifle"), 1.0);
        assert_eq!(viewmodel_sprint_response_scale(""), 1.0);
        assert_eq!(viewmodel_sprint_response_scale("railgun"), 1.0);
        // Exact per-weapon multipliers.
        let sniper = viewmodel_sprint_response_scale("sniper");
        let shotgun = viewmodel_sprint_response_scale("shotgun");
        let lmg = viewmodel_sprint_response_scale("lmg");
        let smg = viewmodel_sprint_response_scale("smg");
        let rifle = viewmodel_sprint_response_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle {rifle}");
        // Every scale is finite, positive and inside the documented bounds.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let s = viewmodel_sprint_response_scale(id);
            assert!(s.is_finite() && s > 0.0, "{id:?} scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id:?} scale {s}");
        }
        // Ordering: SMG snaps quickest, heavy guns ease slowest.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "unknown", ""] {
            assert_eq!(
                viewmodel_sprint_response_scale(id).to_bits(),
                viewmodel_sprint_response_scale(id).to_bits()
            );
        }
        // Every catalog weapon maps to a finite, positive, bounded scale.
        for w in weapon_catalog() {
            let s = viewmodel_sprint_response_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} scale {s}", w.id);
        }
        // The catalog's rifle entry keeps the exact 1.0 baseline.
        for w in weapon_catalog() {
            if w.id == "rifle" {
                assert_eq!(viewmodel_sprint_response_scale(&w.id), 1.0);
            }
        }
    }

    #[test]
    fn sprint_pose_step_for_scales_response_and_guards() {
        let base = SPRINT_POSE_RESPONSE_PER_S;
        let dt = 1.0_f32 / 60.0;
        // Rifle, empty and unknown ids reproduce sprint_pose_step exactly.
        for id in ["rifle", "", "railgun"] {
            for (c, t, step) in [
                (0.0_f32, 1.0_f32, 1.0_f32 / 60.0),
                (0.4, 0.0, 0.02),
                (0.7, 1.0, 0.03),
            ] {
                assert_eq!(
                    sprint_pose_step_for(c, t, step, id),
                    sprint_pose_step(c, t, step),
                    "id {id:?} c {c} t {t} dt {step}"
                );
            }
        }
        // Single frame from 0 -> 1 at 60 Hz eases at base_rate * scale.
        let sniper_one = sprint_pose_step_for(0.0, 1.0, dt, "sniper");
        let rifle_one = sprint_pose_step_for(0.0, 1.0, dt, "rifle");
        let smg_one = sprint_pose_step_for(0.0, 1.0, dt, "smg");
        let want_sniper_one = (base * 0.85) / 60.0;
        let want_rifle_one = base / 60.0;
        let want_smg_one = (base * 1.25) / 60.0;
        assert!(
            (sniper_one - want_sniper_one).abs() < 1e-6,
            "sniper one {sniper_one} vs {want_sniper_one}"
        );
        assert!(
            (rifle_one - want_rifle_one).abs() < 1e-6,
            "rifle one {rifle_one} vs {want_rifle_one}"
        );
        assert!(
            (smg_one - want_smg_one).abs() < 1e-6,
            "smg one {smg_one} vs {want_smg_one}"
        );
        // From 0.4 toward 1.0 at 30 Hz: heavier guns ease less far.
        let step_30 = 1.0_f32 / 30.0;
        let sniper_mid = sprint_pose_step_for(0.4, 1.0, step_30, "sniper");
        let rifle_mid = sprint_pose_step_for(0.4, 1.0, step_30, "rifle");
        let smg_mid = sprint_pose_step_for(0.4, 1.0, step_30, "smg");
        let want_sniper_mid = 0.4 + 0.6 * (base * 0.85) / 30.0;
        let want_rifle_mid = 0.4 + 0.6 * (base / 30.0);
        let want_smg_mid = 0.4 + 0.6 * (base * 1.25) / 30.0;
        assert!(
            (sniper_mid - want_sniper_mid).abs() < 1e-5,
            "sniper mid {sniper_mid} vs {want_sniper_mid}"
        );
        assert!(
            (rifle_mid - want_rifle_mid).abs() < 1e-5,
            "rifle mid {rifle_mid} vs {want_rifle_mid}"
        );
        assert!(
            (smg_mid - want_smg_mid).abs() < 1e-5,
            "smg mid {smg_mid} vs {want_smg_mid}"
        );
        let all_ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        // Large dt lands exactly on the clamped target for every id.
        for id in all_ids {
            assert_eq!(sprint_pose_step_for(0.0, 1.0, 10.0, id), 1.0, "id {id:?}");
            assert_eq!(sprint_pose_step_for(1.0, 0.0, 10.0, id), 0.0, "id {id:?}");
        }
        // Non-finite or non-positive dt returns clamped current unchanged.
        for id in all_ids {
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    sprint_pose_step_for(0.4, 1.0, bad_dt, id),
                    0.4,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    sprint_pose_step_for(0.4, 0.0, bad_dt, id),
                    0.4,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    sprint_pose_step_for(1.5, 0.0, bad_dt, id),
                    1.0,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    sprint_pose_step_for(-0.5, 1.0, bad_dt, id),
                    0.0,
                    "id {id:?} dt {bad_dt}"
                );
            }
        }
        // Non-finite current snaps to the clamped target, or to 0.0 when the
        // target is non-finite too.
        for id in all_ids {
            let snapped = sprint_pose_step_for(f32::NAN, 0.6, dt, id);
            assert!(
                (snapped - 0.6).abs() < 1e-6,
                "id {id:?} nan current gave {snapped}"
            );
            assert_eq!(
                sprint_pose_step_for(f32::NAN, f32::NAN, dt, id),
                0.0,
                "id {id:?}"
            );
        }
        // Non-finite target leaves current unchanged (clamped).
        for id in all_ids {
            for bad_target in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let held = sprint_pose_step_for(0.4, bad_target, dt, id);
                assert!(
                    (held - 0.4).abs() < 1e-6,
                    "id {id:?} target {bad_target} gave {held}"
                );
            }
        }
        // 120-frame 60 Hz ease in then out: finite, bounded, monotonic, settles
        // to the exact targets, deterministic, and SMG snaps in quicker than
        // the rifle which is no slower than the sniper.
        let mut full_frames: Vec<(&str, usize)> = Vec::new();
        for id in all_ids {
            let mut w = 0.0_f32;
            let mut rise = Vec::new();
            let mut reached_full = None;
            for frame in 1..=120 {
                let before = w;
                w = sprint_pose_step_for(w, 1.0, dt, id);
                assert_eq!(
                    w.to_bits(),
                    sprint_pose_step_for(before, 1.0, dt, id).to_bits(),
                    "id {id:?} frame {frame} nondeterministic"
                );
                assert!(w.is_finite(), "id {id:?} frame {frame} gave {w}");
                assert!((0.0..=1.0).contains(&w), "id {id:?} frame {frame} gave {w}");
                assert!(w >= before, "id {id:?} frame {frame} fell: {w} < {before}");
                if w == 1.0 && reached_full.is_none() {
                    reached_full = Some(frame);
                }
                rise.push(w);
            }
            assert_eq!(
                w, 1.0,
                "id {id:?} did not settle at exactly 1.0 by frame 120"
            );
            let frames = reached_full.expect("reached 1.0");
            full_frames.push((id, frames));
            // Replay produces the identical bit pattern.
            let mut replay = 0.0_f32;
            for (frame, expected) in (1..=120).zip(rise.iter()) {
                replay = sprint_pose_step_for(replay, 1.0, dt, id);
                assert_eq!(
                    replay.to_bits(),
                    expected.to_bits(),
                    "id {id:?} replay frame {frame}"
                );
            }
            // Ease back out to rest.
            let mut reached_zero = None;
            for frame in 1..=120 {
                let before = w;
                w = sprint_pose_step_for(w, 0.0, dt, id);
                assert!(w.is_finite(), "id {id:?} decay frame {frame} gave {w}");
                assert!(
                    (0.0..=1.0).contains(&w),
                    "id {id:?} decay frame {frame} gave {w}"
                );
                assert!(
                    w <= before,
                    "id {id:?} decay frame {frame} rose: {w} > {before}"
                );
                if w == 0.0 && reached_zero.is_none() {
                    reached_zero = Some(frame);
                }
            }
            assert_eq!(
                w, 0.0,
                "id {id:?} did not settle at exactly 0.0 by frame 120"
            );
            assert!(reached_zero.is_some());
        }
        let frames_for = |id: &str| -> usize {
            full_frames
                .iter()
                .find(|(wid, _)| *wid == id)
                .map(|(_, f)| *f)
                .expect("id sampled")
        };
        let smg_frames = frames_for("smg");
        let rifle_frames = frames_for("rifle");
        let sniper_frames = frames_for("sniper");
        assert!(
            smg_frames < rifle_frames,
            "smg {smg_frames} rifle {rifle_frames}"
        );
        assert!(
            rifle_frames <= sniper_frames,
            "rifle {rifle_frames} sniper {sniper_frames}"
        );
        assert!(
            smg_frames < sniper_frames,
            "smg {smg_frames} sniper {sniper_frames}"
        );
    }

    #[test]
    fn sprint_pose_offset_terms_scale_with_weight() {
        for weight in [0.0_f32, 0.25, 0.5, 1.0] {
            let down = weight * SPRINT_POSE_DOWN_M;
            let back = weight * SPRINT_POSE_BACK_M;
            let roll = weight * SPRINT_POSE_ROLL_RAD;
            for v in [down, back, roll] {
                assert!(v.is_finite() && v >= 0.0, "weight {weight} gave {v}");
            }
            if weight == 0.0 {
                assert_eq!(down, 0.0);
                assert_eq!(back, 0.0);
                assert_eq!(roll, 0.0);
            }
            if weight == 1.0 {
                assert!((down - SPRINT_POSE_DOWN_M).abs() < 1e-6);
                assert!((back - SPRINT_POSE_BACK_M).abs() < 1e-6);
                assert!((roll - SPRINT_POSE_ROLL_RAD).abs() < 1e-6);
            }
        }
        // Linear: half the weight gives half the offset.
        let half_down = 0.5 * SPRINT_POSE_DOWN_M;
        let half_back = 0.5 * SPRINT_POSE_BACK_M;
        let half_roll = 0.5 * SPRINT_POSE_ROLL_RAD;
        assert!((half_down - 0.5 * SPRINT_POSE_DOWN_M).abs() < 1e-6);
        assert!((half_back - 0.5 * SPRINT_POSE_BACK_M).abs() < 1e-6);
        assert!((half_roll - 0.5 * SPRINT_POSE_ROLL_RAD).abs() < 1e-6);
        assert!((SPRINT_POSE_DOWN_M - 2.0 * half_down).abs() < 1e-6);
        assert!((SPRINT_POSE_BACK_M - 2.0 * half_back).abs() < 1e-6);
        assert!((SPRINT_POSE_ROLL_RAD - 2.0 * half_roll).abs() < 1e-6);
    }

    #[test]
    fn viewmodel_sprint_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_sprint_scale("rifle"), 1.0);
        assert_eq!(viewmodel_sprint_scale(""), 1.0);
        assert_eq!(viewmodel_sprint_scale("plasma-launcher"), 1.0);
        // Exact per-weapon multipliers.
        let sniper = viewmodel_sprint_scale("sniper");
        let lmg = viewmodel_sprint_scale("lmg");
        let shotgun = viewmodel_sprint_scale("shotgun");
        let smg = viewmodel_sprint_scale("smg");
        assert!((sniper - 1.2).abs() < 1e-6, "sniper {sniper}");
        assert!((lmg - 1.15).abs() < 1e-6, "lmg {lmg}");
        assert!((shotgun - 1.1).abs() < 1e-6, "shotgun {shotgun}");
        assert!((smg - 0.85).abs() < 1e-6, "smg {smg}");
        // Ordering: heavier guns swing into a deeper carry pose, SMG shallower.
        let rifle = viewmodel_sprint_scale("rifle");
        assert!(smg < rifle, "smg {smg} rifle {rifle}");
        assert!(rifle < shotgun, "rifle {rifle} shotgun {shotgun}");
        assert!(shotgun < lmg, "shotgun {shotgun} lmg {lmg}");
        assert!(lmg < sniper, "lmg {lmg} sniper {sniper}");
        // Every catalog weapon maps to a finite, positive, bounded weight.
        for w in weapon_catalog() {
            let s = viewmodel_sprint_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.5..=1.5).contains(&s), "{} scale {s}", w.id);
        }
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "rifle", "lmg", "smg", "unknown", ""] {
            assert_eq!(
                viewmodel_sprint_scale(id).to_bits(),
                viewmodel_sprint_scale(id).to_bits()
            );
        }
    }

    #[test]
    fn viewmodel_sprint_pose_scales_weight_per_weapon() {
        // Exactly 0.0 at rest for every catalog weapon, preserving the
        // resting pose/rotation bit-identically.
        for w in weapon_catalog() {
            assert_eq!(viewmodel_sprint_pose(0.0, &w.id), 0.0, "{} at rest", w.id);
        }
        // Non-finite weights yield exactly 0.0; negative weights clamp to 0.
        for w in weapon_catalog() {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    viewmodel_sprint_pose(bad, &w.id),
                    0.0,
                    "{} weight {bad}",
                    w.id
                );
            }
            assert_eq!(viewmodel_sprint_pose(-0.5, &w.id), 0.0, "{}", w.id);
        }
        // Full weight equals the per-weapon scale; half weight is half.
        for w in weapon_catalog() {
            let scale = viewmodel_sprint_scale(&w.id);
            let full = viewmodel_sprint_pose(1.0, &w.id);
            assert!((full - scale).abs() < 1e-6, "{} full {full}", w.id);
            let half = viewmodel_sprint_pose(0.5, &w.id);
            assert!((half - 0.5 * scale).abs() < 1e-6, "{} half {half}", w.id);
            // Weight above 1.0 clamps to 1.0.
            let over = viewmodel_sprint_pose(2.0, &w.id);
            assert!((over - scale).abs() < 1e-6, "{} over {over}", w.id);
        }
        // At 0.7 the sniper swings deeper than the rifle, which exceeds smg.
        let sniper = viewmodel_sprint_pose(0.7, "sniper");
        let rifle = viewmodel_sprint_pose(0.7, "rifle");
        let smg = viewmodel_sprint_pose(0.7, "smg");
        assert!(sniper > rifle, "sniper {sniper} rifle {rifle}");
        assert!(rifle > smg, "rifle {rifle} smg {smg}");
        // Sweep the eased weight range for the extremes: finite, bounded,
        // monotonic, linear in weight, deterministic.
        for id in ["sniper", "smg"] {
            let scale = viewmodel_sprint_scale(id);
            let mut prev = 0.0_f32;
            for step in 0..=100 {
                let weight = step as f32 / 100.0;
                let p = viewmodel_sprint_pose(weight, id);
                assert!(p.is_finite(), "{id} weight {weight} gave {p}");
                assert!(
                    (0.0..=1.5 + 1e-5).contains(&p),
                    "{id} weight {weight} gave {p}"
                );
                assert!(p >= prev, "{id} weight {weight} fell: {p} < {prev}");
                assert!(
                    (p - weight * scale).abs() < 1e-6,
                    "{id} weight {weight} gave {p} vs {}",
                    weight * scale
                );
                assert_eq!(p.to_bits(), viewmodel_sprint_pose(weight, id).to_bits());
                prev = p;
            }
        }
        // Rifle is the unscaled baseline at every weight.
        for weight in [0.0_f32, 0.25, 0.5, 1.0] {
            let p = viewmodel_sprint_pose(weight, "rifle");
            assert!((p - weight).abs() < 1e-6, "rifle weight {weight} gave {p}");
        }
    }

    #[test]
    fn viewmodel_sprint_weight_eased_settles_smoothly() {
        // Non-finite weights yield exactly 0.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let eased = viewmodel_sprint_weight_eased(bad);
            assert_eq!(eased, 0.0, "weight {bad} gave {eased}");
        }
        // Non-positive weights clamp to exactly 0.0.
        for low in [0.0_f32, -0.5] {
            let eased = viewmodel_sprint_weight_eased(low);
            assert_eq!(eased, 0.0, "weight {low} gave {eased}");
        }
        // Weights at or above 1.0 clamp to exactly 1.0.
        for high in [1.0_f32, 2.0] {
            let eased = viewmodel_sprint_weight_eased(high);
            assert!((eased - 1.0).abs() < 1e-6, "weight {high} gave {eased}");
        }
        // Cubic smoothstep interior values: quarter 0.15625, midpoint 0.5,
        // three quarters 0.84375.
        let quarter = viewmodel_sprint_weight_eased(0.25);
        assert!((quarter - 0.15625).abs() < 1e-6, "quarter gave {quarter}");
        let half = viewmodel_sprint_weight_eased(0.5);
        assert!((half - 0.5).abs() < 1e-6, "half gave {half}");
        let three_quarter = viewmodel_sprint_weight_eased(0.75);
        assert!(
            (three_quarter - 0.84375).abs() < 1e-6,
            "three quarters gave {three_quarter}"
        );
        // Zero slope near rest: 0.01 eases well below linear (<= 1e-3).
        let near_rest = viewmodel_sprint_weight_eased(0.01);
        assert!(
            (0.0..=1e-3).contains(&near_rest),
            "near rest gave {near_rest}"
        );
        // Zero slope near full sprint: 0.99 already within 1e-3 of 1.0.
        let near_full = viewmodel_sprint_weight_eased(0.99);
        assert!(
            (0.999..=1.0 + 1e-5).contains(&near_full),
            "near full gave {near_full}"
        );
        // Sweep the whole range: finite, bounded, non-decreasing and
        // deterministic at every sample.
        let mut prev = 0.0_f32;
        for step in 0..=100 {
            let w = step as f32 / 99.0;
            let v = viewmodel_sprint_weight_eased(w);
            assert!(v.is_finite(), "weight {w} gave {v}");
            assert!((-1e-5..=1.0 + 1e-5).contains(&v), "weight {w} gave {v}");
            assert!(v >= prev - 1e-5, "weight {w} fell: {v} < {prev}");
            prev = v;
        }
        let a = viewmodel_sprint_weight_eased(0.37);
        let b = viewmodel_sprint_weight_eased(0.37);
        assert_eq!(a.to_bits(), b.to_bits());
    }

    #[test]
    fn viewmodel_sprint_pose_eased_matches_legacy_and_smoothsteps_interior() {
        let quarter = 0.25_f32;
        let half = 0.5_f32;
        let three = 0.75_f32;
        let ids = ["sniper", "lmg", "shotgun", "smg", "rifle", ""];
        // Endpoint and guard parity with the legacy linear helper across all
        // ids: rest, full, over-full, negative and non-finite weights.
        for id in ids {
            for weight in [
                0.0_f32,
                1.0,
                2.0,
                -0.5,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                let eased = viewmodel_sprint_pose_eased(weight, id);
                let legacy = viewmodel_sprint_pose(weight, id);
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "{id} weight {weight}: eased {eased} vs legacy {legacy}"
                );
            }
            // Guards yield exactly 0.0.
            for bad in [-0.5_f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    viewmodel_sprint_pose_eased(bad, id),
                    0.0,
                    "{id} weight {bad}"
                );
            }
            let scale = viewmodel_sprint_scale(id);
            // Midpoint parity across all ids (smoothstep(0.5) == 0.5).
            let half_eased = viewmodel_sprint_pose_eased(half, id);
            let half_legacy = viewmodel_sprint_pose(half, id);
            assert!(
                (half_eased - half_legacy).abs() < 1e-6,
                "{id} half eased {half_eased} vs legacy {half_legacy}"
            );
            // Quarter weight eases below linear and equals 0.15625 * scale.
            let q_eased = viewmodel_sprint_pose_eased(quarter, id);
            let q_legacy = viewmodel_sprint_pose(quarter, id);
            assert!(
                q_eased <= q_legacy - 1e-4,
                "{id} quarter eased {q_eased} vs legacy {q_legacy}"
            );
            let q_expected = 0.15625 * scale;
            assert!(
                (q_eased - q_expected).abs() < 1e-5,
                "{id} quarter eased {q_eased} vs expected {q_expected}"
            );
            // Three-quarter weight eases above linear and equals 0.84375 * scale.
            let t_eased = viewmodel_sprint_pose_eased(three, id);
            let t_legacy = viewmodel_sprint_pose(three, id);
            assert!(
                t_eased >= t_legacy + 1e-4,
                "{id} three quarters eased {t_eased} vs legacy {t_legacy}"
            );
            let t_expected = 0.84375 * scale;
            assert!(
                (t_eased - t_expected).abs() < 1e-5,
                "{id} three quarters eased {t_eased} vs expected {t_expected}"
            );
            // Sweep the whole range: finite, bounded, monotone non-decreasing
            // and deterministic.
            let mut prev = 0.0_f32;
            for step in 0..=100 {
                let weight = step as f32 / 99.0;
                let v = viewmodel_sprint_pose_eased(weight, id);
                assert!(v.is_finite(), "{id} weight {weight} gave {v}");
                assert!(
                    (-1e-5..=1.5 + 1e-5).contains(&v),
                    "{id} weight {weight} gave {v}"
                );
                assert!(v >= prev - 1e-5, "{id} weight {weight} fell: {v} < {prev}");
                prev = v;
            }
        }
        // Rifle baseline absolute checks.
        let rifle_q = viewmodel_sprint_pose_eased(quarter, "rifle");
        assert!((rifle_q - 0.15625).abs() < 1e-6, "rifle quarter {rifle_q}");
        let rifle_h = viewmodel_sprint_pose_eased(half, "rifle");
        assert!((rifle_h - 0.5).abs() < 1e-6, "rifle half {rifle_h}");
        let rifle_t = viewmodel_sprint_pose_eased(three, "rifle");
        assert!((rifle_t - 0.84375).abs() < 1e-6, "rifle three {rifle_t}");
        // Per-weapon absolute checks: sniper deepest, smg shallowest.
        let sniper_t = viewmodel_sprint_pose_eased(three, "sniper");
        assert!((sniper_t - 1.0125).abs() < 1e-5, "sniper three {sniper_t}");
        let smg_q = viewmodel_sprint_pose_eased(quarter, "smg");
        assert!((smg_q - 0.1328125).abs() < 1e-5, "smg quarter {smg_q}");
        // Deterministic repeated calls return bit-identical values.
        let d0 = viewmodel_sprint_pose_eased(0.37, "smg");
        let d1 = viewmodel_sprint_pose_eased(0.37, "smg");
        assert_eq!(d0.to_bits(), d1.to_bits());
    }

    #[test]
    fn viewmodel_air_lag_target_signs_and_guards() {
        let max = VIEWMODEL_AIR_LAG_MAX_M;
        let ref_speed = VIEWMODEL_AIR_LAG_REF_SPEED_MPS;
        let response = VIEWMODEL_AIR_LAG_RESPONSE_PER_S;
        for c in [max, ref_speed, response] {
            assert!(c.is_finite() && c > 0.0, "constant {c}");
        }
        // Grounded gives exactly zero lag at any vertical speed.
        for speed in [0.0_f32, 8.0, -8.0, 100.0, -100.0] {
            assert_eq!(
                viewmodel_air_lag_target(speed, true),
                0.0,
                "grounded speed {speed}"
            );
        }
        // Airborne at rest gives exactly zero lag.
        assert_eq!(viewmodel_air_lag_target(0.0, false), 0.0);
        // Jumping upward (positive vertical speed) lags the gun down
        // (negative up-axis offset), falling lags it up, symmetric.
        assert_eq!(viewmodel_air_lag_target(8.0, false), -max);
        assert_eq!(viewmodel_air_lag_target(-8.0, false), max);
        let half_up = viewmodel_air_lag_target(4.0, false);
        assert!(half_up.is_finite());
        assert!((half_up + 0.5 * max).abs() < 1e-6, "half up {half_up}");
        let half_down = viewmodel_air_lag_target(-4.0, false);
        assert!(half_down.is_finite());
        assert!(
            (half_down - 0.5 * max).abs() < 1e-6,
            "half down {half_down}"
        );
        // Saturation beyond the reference vertical speed.
        assert_eq!(viewmodel_air_lag_target(80.0, false), -max);
        assert_eq!(viewmodel_air_lag_target(-80.0, false), max);
        // Non-finite speeds yield exactly zero.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(viewmodel_air_lag_target(bad, false), 0.0, "speed {bad}");
            assert_eq!(viewmodel_air_lag_target(bad, true), 0.0, "speed {bad}");
        }
        // Sweep: always finite and within +/-MAX.
        for speed in [
            -1e30_f32, -80.0, -8.0, -4.0, -0.1, 0.0, 0.1, 4.0, 8.0, 80.0, 1e30,
        ] {
            for grounded in [false, true] {
                let r = viewmodel_air_lag_target(speed, grounded);
                assert!(r.is_finite(), "speed {speed} grounded {grounded} gave {r}");
                assert!(
                    (-max..=max).contains(&r),
                    "speed {speed} grounded {grounded} gave {r}"
                );
            }
        }
        // Deterministic: repeated calls give identical bits.
        for speed in [-8.0_f32, -4.0, 0.0, 4.0, 8.0] {
            for grounded in [false, true] {
                assert_eq!(
                    viewmodel_air_lag_target(speed, grounded).to_bits(),
                    viewmodel_air_lag_target(speed, grounded).to_bits(),
                    "speed {speed} grounded {grounded}"
                );
            }
        }
    }

    #[test]
    fn viewmodel_lag_target_eased_smoothstep_signs_and_guards() {
        let smax = VIEWMODEL_STRAFE_LAG_MAX_M;
        let sref = STRAFE_REF_SPEED_MPS;
        let amax = VIEWMODEL_AIR_LAG_MAX_M;
        let aref = VIEWMODEL_AIR_LAG_REF_SPEED_MPS;
        for c in [smax, sref, amax, aref] {
            assert!(c.is_finite() && c > 0.0, "constant {c}");
        }
        // Strafe: non-finite speeds and rest give exactly zero.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(viewmodel_strafe_lag_target_eased(bad), 0.0, "speed {bad}");
        }
        assert_eq!(viewmodel_strafe_lag_target_eased(0.0), 0.0);
        // Saturated endpoints match legacy -MAX / +MAX.
        for (speed, want) in [
            (sref, -smax),
            (-sref, smax),
            (2.0 * sref, -smax),
            (-2.0 * sref, smax),
        ] {
            let got = viewmodel_strafe_lag_target_eased(speed);
            assert!(
                (got - want).abs() < 1e-6,
                "speed {speed} got {got} want {want}"
            );
        }
        // Smoothstep magnitudes at 0.25, 0.5 and 0.75 of REF.
        for (speed, mag) in [
            (0.25 * sref, 0.15625 * smax),
            (-0.25 * sref, 0.15625 * smax),
            (0.5 * sref, 0.5 * smax),
            (-0.5 * sref, 0.5 * smax),
            (0.75 * sref, 0.84375 * smax),
            (-0.75 * sref, 0.84375 * smax),
        ] {
            let got = viewmodel_strafe_lag_target_eased(speed);
            assert!(got.is_finite(), "speed {speed} got {got}");
            assert!(
                (got.abs() - mag).abs() < 1e-6,
                "speed {speed} got {got} want magnitude {mag}"
            );
        }
        let half_right = viewmodel_strafe_lag_target_eased(0.5 * sref);
        assert!(
            (half_right + 0.5 * smax).abs() < 1e-6,
            "half right {half_right}"
        );
        let half_left = viewmodel_strafe_lag_target_eased(-0.5 * sref);
        assert!(
            (half_left - 0.5 * smax).abs() < 1e-6,
            "half left {half_left}"
        );
        let quarter_right = viewmodel_strafe_lag_target_eased(0.25 * sref);
        assert!(
            (quarter_right + 0.15625 * smax).abs() < 1e-6,
            "quarter right {quarter_right}"
        );
        let three_quarter_right = viewmodel_strafe_lag_target_eased(0.75 * sref);
        assert!(
            (three_quarter_right + 0.84375 * smax).abs() < 1e-6,
            "three quarter right {three_quarter_right}"
        );
        // 100-sample ascending sweep: finite, bounded, non-increasing with
        // signed speed, and deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let speed = sref * (-1.5 + 3.0 * i as f32 / 99.0);
            let r = viewmodel_strafe_lag_target_eased(speed);
            assert!(r.is_finite(), "speed {speed} gave {r}");
            assert!(
                r >= -smax - 1e-7 && r <= smax + 1e-7,
                "speed {speed} gave {r}"
            );
            assert!(r <= prev + 1e-7, "speed {speed} rose: {r} > {prev}");
            assert_eq!(
                r.to_bits(),
                viewmodel_strafe_lag_target_eased(speed).to_bits(),
                "speed {speed}"
            );
            prev = r;
        }
        // Air: grounded gives exactly zero at any speed.
        for speed in [0.0_f32, aref, -aref, 50.0] {
            assert_eq!(
                viewmodel_air_lag_target_eased(speed, true),
                0.0,
                "grounded speed {speed}"
            );
        }
        // Airborne non-finite and rest give exactly zero.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                viewmodel_air_lag_target_eased(bad, false),
                0.0,
                "speed {bad}"
            );
        }
        assert_eq!(viewmodel_air_lag_target_eased(0.0, false), 0.0);
        for (speed, want) in [
            (aref, -amax),
            (-aref, amax),
            (2.0 * aref, -amax),
            (-2.0 * aref, amax),
        ] {
            let got = viewmodel_air_lag_target_eased(speed, false);
            assert!(
                (got - want).abs() < 1e-6,
                "speed {speed} got {got} want {want}"
            );
        }
        for (speed, want) in [
            (0.25 * aref, -0.15625 * amax),
            (-0.25 * aref, 0.15625 * amax),
            (0.5 * aref, -0.5 * amax),
            (-0.5 * aref, 0.5 * amax),
            (0.75 * aref, -0.84375 * amax),
            (-0.75 * aref, 0.84375 * amax),
        ] {
            let got = viewmodel_air_lag_target_eased(speed, false);
            assert!(
                (got - want).abs() < 1e-6,
                "speed {speed} got {got} want {want}"
            );
        }
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let speed = aref * (-1.5 + 3.0 * i as f32 / 99.0);
            let r = viewmodel_air_lag_target_eased(speed, false);
            assert!(r.is_finite(), "speed {speed} gave {r}");
            assert!(
                r >= -amax - 1e-7 && r <= amax + 1e-7,
                "speed {speed} gave {r}"
            );
            assert!(r <= prev + 1e-7, "speed {speed} rose: {r} > {prev}");
            assert_eq!(
                r.to_bits(),
                viewmodel_air_lag_target_eased(speed, false).to_bits(),
                "speed {speed}"
            );
            prev = r;
        }
    }

    #[test]
    fn viewmodel_lag_target_eased_matches_legacy_at_ends_and_softens_midrange() {
        let smax = VIEWMODEL_STRAFE_LAG_MAX_M;
        let sref = STRAFE_REF_SPEED_MPS;
        let amax = VIEWMODEL_AIR_LAG_MAX_M;
        let aref = VIEWMODEL_AIR_LAG_REF_SPEED_MPS;
        // Endpoints match the legacy linear target exactly.
        for speed in [-2.0 * sref, -sref, 0.0, sref, 2.0 * sref] {
            let eased = viewmodel_strafe_lag_target_eased(speed);
            let legacy = viewmodel_strafe_lag_target(speed);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "strafe speed {speed} eased {eased} legacy {legacy}"
            );
        }
        for speed in [-2.0 * aref, -aref, 0.0, aref, 2.0 * aref] {
            let eased = viewmodel_air_lag_target_eased(speed, false);
            let legacy = viewmodel_air_lag_target(speed, false);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "air speed {speed} eased {eased} legacy {legacy}"
            );
        }
        for speed in [
            -2.0 * aref,
            -aref,
            -0.25 * aref,
            0.0,
            0.25 * aref,
            aref,
            2.0 * aref,
        ] {
            assert_eq!(
                viewmodel_air_lag_target_eased(speed, true),
                0.0,
                "grounded speed {speed}"
            );
        }
        // At 0.25 of REF the smoothstep ramp is strictly softer than linear;
        // the softening magnitude (0.09375 * MAX) exceeds 1e-4.
        assert!(smax * 0.09375 > 1e-4, "strafe softening too small");
        assert!(amax * 0.09375 > 1e-4, "air softening too small");
        for u in [-0.25_f32, 0.25] {
            let eased = viewmodel_strafe_lag_target_eased(u * sref);
            let legacy = viewmodel_strafe_lag_target(u * sref);
            assert!(eased.abs() >= 0.0, "u {u} eased {eased}");
            assert!(
                eased.abs() <= legacy.abs() - 1e-4,
                "strafe u {u} eased {eased} legacy {legacy}"
            );
            let eased_air = viewmodel_air_lag_target_eased(u * aref, false);
            let legacy_air = viewmodel_air_lag_target(u * aref, false);
            assert!(eased_air.abs() >= 0.0, "u {u} eased air {eased_air}");
            assert!(
                eased_air.abs() <= legacy_air.abs() - 1e-4,
                "air u {u} eased {eased_air} legacy {legacy_air}"
            );
        }
        // Halfway out the S-curve crosses the linear chord: equal to legacy.
        for u in [-0.5_f32, 0.5] {
            let eased = viewmodel_strafe_lag_target_eased(u * sref);
            let legacy = viewmodel_strafe_lag_target(u * sref);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "strafe u {u} eased {eased} legacy {legacy}"
            );
            let eased_air = viewmodel_air_lag_target_eased(u * aref, false);
            let legacy_air = viewmodel_air_lag_target(u * aref, false);
            assert!(
                (eased_air - legacy_air).abs() < 1e-6,
                "air u {u} eased {eased_air} legacy {legacy_air}"
            );
        }
        // At 0.75 of REF the S-curve has risen above the linear chord while
        // flattening toward saturation (0.84375 * MAX vs legacy 0.75 * MAX).
        for u in [-0.75_f32, 0.75] {
            let eased = viewmodel_strafe_lag_target_eased(u * sref);
            assert!(
                (eased.abs() - 0.84375 * smax).abs() < 1e-6,
                "strafe u {u} eased {eased}"
            );
            let eased_air = viewmodel_air_lag_target_eased(u * aref, false);
            assert!(
                (eased_air.abs() - 0.84375 * amax).abs() < 1e-6,
                "air u {u} eased air {eased_air}"
            );
        }
        // Deterministic repeated calls at off-grid speeds.
        let strafe_speed = 0.3 * sref;
        assert_eq!(
            viewmodel_strafe_lag_target_eased(strafe_speed).to_bits(),
            viewmodel_strafe_lag_target_eased(strafe_speed).to_bits()
        );
        let air_speed = -0.3 * aref;
        assert_eq!(
            viewmodel_air_lag_target_eased(air_speed, false).to_bits(),
            viewmodel_air_lag_target_eased(air_speed, false).to_bits()
        );
    }

    #[test]
    fn viewmodel_air_lag_step_eases_and_guards() {
        let max = VIEWMODEL_AIR_LAG_MAX_M;
        // dt 0, negative dt and -0.0 hold the clamped current lag.
        assert_eq!(viewmodel_air_lag_step(0.008, max, 0.0), 0.008);
        assert_eq!(viewmodel_air_lag_step(0.008, -max, -1.0), 0.008);
        assert_eq!(viewmodel_air_lag_step(0.008, 0.0, -0.0), 0.008);
        // Zero dt with out-of-range current clamps to +/-MAX.
        assert_eq!(viewmodel_air_lag_step(max * 2.0, 0.0, 0.0), max);
        assert_eq!(viewmodel_air_lag_step(-max * 2.0, 0.0, 0.0), -max);
        // NaN / infinite dt holds the clamped current lag.
        for bad_dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                viewmodel_air_lag_step(0.008, max, bad_dt),
                0.008,
                "dt {bad_dt}"
            );
            assert_eq!(
                viewmodel_air_lag_step(max * 2.0, 0.0, bad_dt),
                max,
                "dt {bad_dt}"
            );
            assert_eq!(
                viewmodel_air_lag_step(-max * 2.0, 0.0, bad_dt),
                -max,
                "dt {bad_dt}"
            );
        }
        // Non-finite current snaps to the clamped finite target, or 0.0 when
        // the target is also non-finite.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                viewmodel_air_lag_step(bad, 0.5 * max, 1.0 / 60.0),
                0.5 * max,
                "current {bad}"
            );
            assert_eq!(
                viewmodel_air_lag_step(bad, max * 3.0, 1.0 / 60.0),
                max,
                "current {bad}"
            );
            assert_eq!(
                viewmodel_air_lag_step(bad, -max * 3.0, 1.0 / 60.0),
                -max,
                "current {bad}"
            );
            assert_eq!(
                viewmodel_air_lag_step(bad, f32::NAN, 1.0 / 60.0),
                0.0,
                "current {bad}"
            );
            assert_eq!(
                viewmodel_air_lag_step(bad, f32::INFINITY, 1.0 / 60.0),
                0.0,
                "current {bad}"
            );
            assert_eq!(
                viewmodel_air_lag_step(bad, f32::NEG_INFINITY, 1.0 / 60.0),
                0.0,
                "current {bad}"
            );
        }
        // Non-finite target returns the clamped current lag.
        assert_eq!(viewmodel_air_lag_step(0.008, f32::NAN, 1.0 / 60.0), 0.008);
        assert_eq!(
            viewmodel_air_lag_step(0.008, f32::INFINITY, 1.0 / 60.0),
            0.008
        );
        assert_eq!(
            viewmodel_air_lag_step(0.008, f32::NEG_INFINITY, 1.0 / 60.0),
            0.008
        );
        assert_eq!(viewmodel_air_lag_step(max * 2.0, f32::NAN, 1.0 / 60.0), max);
        assert_eq!(
            viewmodel_air_lag_step(-max * 2.0, f32::NAN, 1.0 / 60.0),
            -max
        );
        // dt = 1 / response gives k = 1.0 and lands fully on the target.
        let full_dt = 1.0 / VIEWMODEL_AIR_LAG_RESPONSE_PER_S;
        for &(cur, tgt) in &[
            (0.0_f32, max),
            (0.0, -max),
            (max, 0.0),
            (-max, 0.0),
            (0.25 * max, -max),
        ] {
            let got = viewmodel_air_lag_step(cur, tgt, full_dt);
            assert!((got - tgt).abs() < 1e-6, "full dt {cur}->{tgt} gave {got}");
        }
        // Half a response time moves halfway toward the target.
        let half_dt = 0.5 / VIEWMODEL_AIR_LAG_RESPONSE_PER_S;
        let half = viewmodel_air_lag_step(0.0, max, half_dt);
        assert!(half.is_finite());
        assert!((half - 0.5 * max).abs() < 1e-6, "half {half}");
        let half_back = viewmodel_air_lag_step(max, -max, half_dt);
        assert!(half_back.is_finite());
        assert!(half_back.abs() < 1e-6, "half back {half_back}");
        // Repeated steps converge toward the target without overshoot.
        let dt = 1.0 / 60.0;
        let target = -max;
        let mut lag = 0.0_f32;
        let mut prev = lag;
        for i in 0..120 {
            lag = viewmodel_air_lag_step(lag, target, dt);
            assert!(lag.is_finite(), "frame {i} gave {lag}");
            assert!(lag <= prev, "frame {i} rose: {lag} > {prev}");
            assert!((target..=0.0).contains(&lag), "frame {i} overshot: {lag}");
            assert!((-max..=max).contains(&lag), "frame {i} left bounds: {lag}");
            prev = lag;
        }
        assert!((lag - target).abs() < 1e-4, "lag after 2 s was {lag}");
        // Zero target relaxes the lag toward zero, monotonically, and
        // eventually reaches exactly 0.0.
        let mut prev = lag;
        let mut reached_zero = false;
        for i in 0..5000 {
            lag = viewmodel_air_lag_step(lag, 0.0, dt);
            assert!(lag.is_finite(), "frame {i} gave {lag}");
            assert!(lag >= prev, "frame {i} fell: {lag} < {prev}");
            assert!((-max..=0.0).contains(&lag), "frame {i} overshot: {lag}");
            assert!((-max..=max).contains(&lag), "frame {i} left bounds: {lag}");
            prev = lag;
            if lag == 0.0 {
                reached_zero = true;
                break;
            }
        }
        assert!(reached_zero, "target 0 never reached exact 0.0; at {lag}");
        assert_eq!(lag, 0.0);
        // Out-of-range finite current/target always clamp / stay in bounds.
        for &(cur, tgt) in &[
            (-1.0_f32, 1.0_f32),
            (1.0, -1.0),
            (-1.0, -1.0),
            (1.0, 1.0),
            (max * 4.0, -max * 4.0),
        ] {
            // Even with dt = 0 the out-of-range current clamps immediately.
            let held = viewmodel_air_lag_step(cur, tgt, 0.0);
            assert!(held.is_finite() && (-max..=max).contains(&held));
            let mut v = cur;
            for _ in 0..120 {
                v = viewmodel_air_lag_step(v, tgt, dt);
                assert!(
                    v.is_finite() && (-max..=max).contains(&v),
                    "{cur}->{tgt} gave {v}"
                );
            }
        }
    }

    #[test]
    fn viewmodel_air_lag_simulation_60hz() {
        let max = VIEWMODEL_AIR_LAG_MAX_M;
        let dt = 1.0_f32 / 60.0;
        // Falling at the reference speed gives full positive (upward) lag.
        let target = viewmodel_air_lag_target(-8.0, false);
        assert_eq!(target, max);
        // Frame one moves exactly by k = RESPONSE * dt.
        let k = (VIEWMODEL_AIR_LAG_RESPONSE_PER_S * dt).clamp(0.0, 1.0);
        let mut lag = 0.0_f32;
        lag = viewmodel_air_lag_step(lag, target, dt);
        let expected_first = target * k;
        assert!(
            (lag - expected_first).abs() < 1e-5,
            "first frame {lag} vs {expected_first}"
        );
        assert!(lag > 0.0 && lag <= target, "first frame {lag}");
        // Over one second the lag approaches the full target monotonically,
        // stays within 1% and never exceeds +/-MAX.
        let mut prev = lag;
        for frame in 2..=60 {
            lag = viewmodel_air_lag_step(lag, target, dt);
            assert!(lag.is_finite(), "frame {frame} gave {lag}");
            assert!(lag >= prev, "frame {frame} fell: {lag} < {prev}");
            assert!(lag <= target, "frame {frame} overshot: {lag}");
            assert!(
                (-max..=max).contains(&lag),
                "frame {frame} left bounds: {lag}"
            );
            prev = lag;
        }
        assert!(
            lag > 0.99 * target && lag <= target,
            "after 60 frames lag was {lag}, target {target}"
        );
        // Landing (target 0) decays monotonically to exactly 0.0 within the
        // snap window: 0.85^n drops below the 1e-6 snap band at ~frame 86.
        let mut prev = lag;
        let mut reached_zero_at = None;
        for frame in 1..=128 {
            lag = viewmodel_air_lag_step(lag, 0.0, dt);
            assert!(lag.is_finite(), "decay frame {frame} gave {lag}");
            assert!(lag <= prev, "decay frame {frame} rose: {lag} > {prev}");
            assert!(lag >= 0.0, "decay frame {frame} crossed zero: {lag}");
            assert!(
                (-max..=max).contains(&lag),
                "decay frame {frame} left bounds: {lag}"
            );
            prev = lag;
            if lag == 0.0 && reached_zero_at.is_none() {
                reached_zero_at = Some(frame);
            }
        }
        let reached = reached_zero_at.expect("target 0 never reached exact 0.0");
        assert!(reached <= 128, "settled at frame {reached}");
        assert_eq!(lag, 0.0);
        // Full jump/fall reversal sweep never exceeds +/-MAX.
        let mut lag = 0.0_f32;
        for frame in 0..600 {
            let tgt = if (frame / 30) % 2 == 0 {
                viewmodel_air_lag_target(8.0, false)
            } else {
                viewmodel_air_lag_target(-8.0, false)
            };
            lag = viewmodel_air_lag_step(lag, tgt, dt);
            assert!(lag.is_finite(), "sweep frame {frame} gave {lag}");
            assert!(
                (-max..=max).contains(&lag),
                "sweep frame {frame} left bounds: {lag}"
            );
        }
    }

    #[test]
    fn viewmodel_air_lag_response_scale_per_weapon_and_catalog() {
        // Rifle is the 1.0 baseline; unknown/future ids and the empty string
        // also fall back to the baseline.
        assert_eq!(viewmodel_air_lag_response_scale("rifle"), 1.0);
        assert_eq!(viewmodel_air_lag_response_scale(""), 1.0);
        assert_eq!(viewmodel_air_lag_response_scale("railgun"), 1.0);
        // Exact per-weapon multipliers.
        let sniper = viewmodel_air_lag_response_scale("sniper");
        let shotgun = viewmodel_air_lag_response_scale("shotgun");
        let lmg = viewmodel_air_lag_response_scale("lmg");
        let smg = viewmodel_air_lag_response_scale("smg");
        let rifle = viewmodel_air_lag_response_scale("rifle");
        assert!((sniper - 0.85).abs() < 1e-6, "sniper {sniper}");
        assert!((shotgun - 0.9).abs() < 1e-6, "shotgun {shotgun}");
        assert!((lmg - 0.95).abs() < 1e-6, "lmg {lmg}");
        assert!((smg - 1.25).abs() < 1e-6, "smg {smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle {rifle}");
        // Every scale is finite, positive and inside the documented bounds.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let s = viewmodel_air_lag_response_scale(id);
            assert!(s.is_finite() && s > 0.0, "{id:?} scale {s}");
            assert!((0.8..=1.3).contains(&s), "{id:?} scale {s}");
        }
        // Ordering: SMG snaps quickest, heavy guns ease slowest.
        assert!(smg > rifle, "smg {smg} rifle {rifle}");
        assert!(rifle > lmg, "rifle {rifle} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > sniper, "shotgun {shotgun} sniper {sniper}");
        // Deterministic: repeated calls return bit-identical values.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "unknown", ""] {
            assert_eq!(
                viewmodel_air_lag_response_scale(id).to_bits(),
                viewmodel_air_lag_response_scale(id).to_bits()
            );
        }
        // Every catalog weapon maps to a finite, positive, bounded scale.
        for w in weapon_catalog() {
            let s = viewmodel_air_lag_response_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.8..=1.3).contains(&s), "{} scale {s}", w.id);
        }
        // The catalog's rifle entry keeps the exact 1.0 baseline.
        for w in weapon_catalog() {
            if w.id == "rifle" {
                assert_eq!(viewmodel_air_lag_response_scale(&w.id), 1.0);
            }
        }
    }

    #[test]
    fn viewmodel_air_lag_step_for_scales_response_and_guards() {
        let max = VIEWMODEL_AIR_LAG_MAX_M;
        let base = VIEWMODEL_AIR_LAG_RESPONSE_PER_S;
        let dt = 1.0_f32 / 60.0;
        // Rifle, empty and unknown ids reproduce viewmodel_air_lag_step
        // exactly.
        for id in ["rifle", "", "railgun"] {
            for (c, t, step) in [
                (0.0_f32, max, 1.0_f32 / 60.0),
                (0.4 * max, 0.0, 0.02),
                (0.7 * max, -max, 0.03),
                (0.4 * max, max, 0.0),
            ] {
                assert_eq!(
                    viewmodel_air_lag_step_for(c, t, step, id),
                    viewmodel_air_lag_step(c, t, step),
                    "id {id:?} c {c} t {t} dt {step}"
                );
            }
        }
        // Single frame from 0 -> max at 60 Hz eases at base_rate * scale.
        let sniper_one = viewmodel_air_lag_step_for(0.0, max, dt, "sniper");
        let rifle_one = viewmodel_air_lag_step_for(0.0, max, dt, "rifle");
        let smg_one = viewmodel_air_lag_step_for(0.0, max, dt, "smg");
        let want_sniper_one = max * (base * 0.85) / 60.0;
        let want_rifle_one = max * (base / 60.0);
        let want_smg_one = max * (base * 1.25) / 60.0;
        assert!(
            (sniper_one - want_sniper_one).abs() < 1e-9,
            "sniper one {sniper_one} vs {want_sniper_one}"
        );
        assert!(
            (rifle_one - want_rifle_one).abs() < 1e-9,
            "rifle one {rifle_one} vs {want_rifle_one}"
        );
        assert!(
            (smg_one - want_smg_one).abs() < 1e-9,
            "smg one {smg_one} vs {want_smg_one}"
        );
        // From 0.4 * max toward max at 30 Hz: heavier guns ease less far.
        let step_30 = 1.0_f32 / 30.0;
        let sniper_mid = viewmodel_air_lag_step_for(0.4 * max, max, step_30, "sniper");
        let rifle_mid = viewmodel_air_lag_step_for(0.4 * max, max, step_30, "rifle");
        let smg_mid = viewmodel_air_lag_step_for(0.4 * max, max, step_30, "smg");
        let want_sniper_mid = 0.4 * max + 0.6 * max * (base * 0.85) / 30.0;
        let want_rifle_mid = 0.4 * max + 0.6 * max * (base / 30.0);
        let want_smg_mid = 0.4 * max + 0.6 * max * (base * 1.25) / 30.0;
        assert!(
            (sniper_mid - want_sniper_mid).abs() < 1e-9,
            "sniper mid {sniper_mid} vs {want_sniper_mid}"
        );
        assert!(
            (rifle_mid - want_rifle_mid).abs() < 1e-9,
            "rifle mid {rifle_mid} vs {want_rifle_mid}"
        );
        assert!(
            (smg_mid - want_smg_mid).abs() < 1e-9,
            "smg mid {smg_mid} vs {want_smg_mid}"
        );
        let all_ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        // Large dt lands exactly on the clamped target for every id.
        for id in all_ids {
            assert_eq!(
                viewmodel_air_lag_step_for(0.0, max, 10.0, id),
                max,
                "id {id:?}"
            );
            assert_eq!(
                viewmodel_air_lag_step_for(max, 0.0, 10.0, id),
                0.0,
                "id {id:?}"
            );
            assert_eq!(
                viewmodel_air_lag_step_for(0.0, -max, 10.0, id),
                -max,
                "id {id:?}"
            );
        }
        // Non-finite or non-positive dt returns clamped current unchanged.
        for id in all_ids {
            for bad_dt in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    viewmodel_air_lag_step_for(0.4 * max, max, bad_dt, id),
                    0.4 * max,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    viewmodel_air_lag_step_for(max * 2.0, 0.0, bad_dt, id),
                    max,
                    "id {id:?} dt {bad_dt}"
                );
                assert_eq!(
                    viewmodel_air_lag_step_for(-max * 2.0, 0.0, bad_dt, id),
                    -max,
                    "id {id:?} dt {bad_dt}"
                );
            }
        }
        // Non-finite current snaps to the clamped finite target, or to 0.0
        // when the target is non-finite too.
        for id in all_ids {
            let snapped = viewmodel_air_lag_step_for(f32::NAN, 0.6 * max, dt, id);
            assert!(
                (snapped - 0.6 * max).abs() < 1e-9,
                "id {id:?} nan current gave {snapped}"
            );
            assert_eq!(
                viewmodel_air_lag_step_for(f32::NAN, f32::NAN, dt, id),
                0.0,
                "id {id:?}"
            );
        }
        // Non-finite target leaves current unchanged (clamped).
        for id in all_ids {
            for bad_target in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let held = viewmodel_air_lag_step_for(0.4 * max, bad_target, dt, id);
                assert!(
                    (held - 0.4 * max).abs() < 1e-9,
                    "id {id:?} target {bad_target} gave {held}"
                );
            }
        }
        // 120-frame 60 Hz ease in then out: finite, bounded, monotonic, ends
        // at exactly 0.0, deterministic, and SMG reaches 90% quicker than the
        // rifle which is quicker than the sniper.
        let mut nine_frames: Vec<(&str, usize)> = Vec::new();
        for id in all_ids {
            let mut lag = 0.0_f32;
            let mut rise = Vec::new();
            let mut reached_90 = None;
            for frame in 1..=120 {
                let before = lag;
                lag = viewmodel_air_lag_step_for(lag, max, dt, id);
                assert_eq!(
                    lag.to_bits(),
                    viewmodel_air_lag_step_for(before, max, dt, id).to_bits(),
                    "id {id:?} frame {frame} nondeterministic"
                );
                assert!(lag.is_finite(), "id {id:?} frame {frame} gave {lag}");
                assert!(
                    (-max..=max).contains(&lag),
                    "id {id:?} frame {frame} gave {lag}"
                );
                assert!(
                    lag >= before,
                    "id {id:?} frame {frame} fell: {lag} < {before}"
                );
                if lag >= 0.9 * max && reached_90.is_none() {
                    reached_90 = Some(frame);
                }
                rise.push(lag);
            }
            let frames = reached_90.expect("reached 90% of max");
            nine_frames.push((id, frames));
            // Replay produces the identical bit pattern.
            let mut replay = 0.0_f32;
            for (frame, expected) in (1..=120).zip(rise.iter()) {
                replay = viewmodel_air_lag_step_for(replay, max, dt, id);
                assert_eq!(
                    replay.to_bits(),
                    expected.to_bits(),
                    "id {id:?} replay frame {frame}"
                );
            }
            // Ease back out to exact rest.
            for frame in 1..=120 {
                let before = lag;
                lag = viewmodel_air_lag_step_for(lag, 0.0, dt, id);
                assert!(lag.is_finite(), "id {id:?} decay frame {frame} gave {lag}");
                assert!(
                    (-max..=max).contains(&lag),
                    "id {id:?} decay frame {frame} gave {lag}"
                );
                assert!(
                    lag <= before,
                    "id {id:?} decay frame {frame} rose: {lag} > {before}"
                );
            }
            assert_eq!(
                lag, 0.0,
                "id {id:?} did not settle at exactly 0.0 by frame 120"
            );
        }
        let frames_for = |id: &str| -> usize {
            nine_frames
                .iter()
                .find(|(wid, _)| *wid == id)
                .map(|(_, f)| *f)
                .expect("id sampled")
        };
        let smg_frames = frames_for("smg");
        let rifle_frames = frames_for("rifle");
        let sniper_frames = frames_for("sniper");
        assert_eq!(smg_frames, 12, "smg frames {smg_frames}");
        assert_eq!(rifle_frames, 15, "rifle frames {rifle_frames}");
        assert_eq!(sniper_frames, 17, "sniper frames {sniper_frames}");
        assert!(
            smg_frames < rifle_frames,
            "smg {smg_frames} rifle {rifle_frames}"
        );
        assert!(
            rifle_frames < sniper_frames,
            "rifle {rifle_frames} sniper {sniper_frames}"
        );
    }

    #[test]
    fn slide_dust_step_cadence_and_guards() {
        assert_eq!(SLIDE_DUST_INTERVAL_S, 0.08);
        assert_eq!(SLIDE_DUST_COUNT, 2);
        assert_eq!(SLIDE_DUST_BEHIND_M, 0.25);

        let eps = 1e-6;
        let (t, emit) = slide_dust_step(0.05, 0.02, false);
        assert_eq!((t, emit), (0.0, false));

        let (t, emit) = slide_dust_step(0.05, 0.02, true);
        assert!(!emit);
        assert!((t - 0.07).abs() < eps, "timer {t}");

        let (t, emit) = slide_dust_step(0.07, 0.02, true);
        assert!(emit);
        assert!((t - 0.01).abs() < eps, "timer {t}");

        // Four 0.02 s steps from zero accumulate to the 0.08 s interval and
        // emit on the fourth step with the timer wrapped back to ~0.0.
        let mut timer = 0.0_f32;
        let mut emits = Vec::new();
        for _ in 0..4 {
            let (next, emit) = slide_dust_step(timer, 0.02, true);
            assert!(next.is_finite() && (0.0..=SLIDE_DUST_INTERVAL_S + eps).contains(&next));
            timer = next;
            emits.push((emit, timer));
        }
        assert!(!emits[0].0);
        assert!((emits[0].1 - 0.02).abs() < eps);
        assert!(!emits[1].0);
        assert!((emits[1].1 - 0.04).abs() < eps);
        assert!(!emits[2].0);
        assert!((emits[2].1 - 0.06).abs() < eps);
        assert!(emits[3].0);
        assert!(emits[3].1.abs() < eps, "final timer {}", emits[3].1);

        // Non-positive/non-finite dt leaves the sanitized timer unchanged and
        // never emits.
        for bad_dt in [
            0.0_f32,
            -0.0,
            -1.0,
            -0.02,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let (t, emit) = slide_dust_step(0.05, bad_dt, true);
            assert!(!emit, "dt {bad_dt}");
            assert!((t - 0.05).abs() < eps, "dt {bad_dt} gave {t}");
            let (t, emit) = slide_dust_step(5.0, bad_dt, true);
            assert!(!emit, "dt {bad_dt} clamped");
            assert!(
                (t - SLIDE_DUST_INTERVAL_S).abs() < eps,
                "dt {bad_dt} gave {t}"
            );
            let (t, emit) = slide_dust_step(f32::NAN, bad_dt, true);
            assert!(!emit, "dt {bad_dt} nan timer");
            assert_eq!(t, 0.0);
        }

        // Non-finite timers are treated as 0.0 before accumulating dt.
        for bad_timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let (t, emit) = slide_dust_step(bad_timer, 0.02, true);
            assert!(!emit, "timer {bad_timer}");
            assert!((t - 0.02).abs() < eps, "timer {bad_timer} gave {t}");
        }

        // Out-of-range finite timers clamp into 0.0..=SLIDE_DUST_INTERVAL_S.
        let (t, emit) = slide_dust_step(-0.5, 0.02, true);
        assert!(!emit);
        assert!((t - 0.02).abs() < eps, "negative timer gave {t}");
        let (t, emit) = slide_dust_step(5.0, 0.02, true);
        assert!(emit);
        assert!(t.is_finite() && (0.0..=SLIDE_DUST_INTERVAL_S + eps).contains(&t));

        // Latching intervals.
        let (t, emit) = slide_dust_step(0.0, 0.08, true);
        assert!(emit);
        assert!(t.abs() < eps, "dt 0.08 gave {t}");
        let (t, emit) = slide_dust_step(0.0, 0.1, true);
        assert!(emit);
        assert!((t - 0.02).abs() < eps, "dt 0.1 gave {t}");
        // A huge finite dt emits at most once and keeps a bounded timer.
        let (t, emit) = slide_dust_step(0.07, 1e9, true);
        assert!(emit);
        assert!(t.is_finite() && (0.0..=SLIDE_DUST_INTERVAL_S + eps).contains(&t));

        // Deterministic: repeating the same call yields identical results.
        for &(timer, dt, sliding) in &[
            (0.0_f32, 0.03_f32, true),
            (0.07, 0.02, true),
            (0.05, 0.02, false),
            (f32::NAN, 0.02, true),
            (0.0, -1.0, true),
        ] {
            assert_eq!(
                slide_dust_step(timer, dt, sliding),
                slide_dust_step(timer, dt, sliding)
            );
        }

        // Outputs stay finite and bounded across a sweep of inputs.
        for &timer in &[
            f32::NEG_INFINITY,
            -2.0,
            -0.0,
            0.0,
            0.01,
            0.079,
            0.08,
            0.5,
            f32::INFINITY,
            f32::NAN,
        ] {
            for &dt in &[
                f32::NEG_INFINITY,
                -1.0,
                0.0,
                1.0 / 60.0,
                0.02,
                0.08,
                0.5,
                100.0,
                f32::INFINITY,
                f32::NAN,
            ] {
                for sliding in [false, true] {
                    let (t, emit) = slide_dust_step(timer, dt, sliding);
                    assert!(
                        t.is_finite(),
                        "timer {timer} dt {dt} sliding {sliding} gave {t}"
                    );
                    assert!(
                        (0.0..=SLIDE_DUST_INTERVAL_S + eps).contains(&t),
                        "timer {timer} dt {dt} sliding {sliding} gave {t}"
                    );
                    if !sliding {
                        assert_eq!(t, 0.0);
                        assert!(!emit);
                    }
                }
            }
        }
    }

    #[test]
    fn slide_dust_step_emits_periodically_at_60hz() {
        let dt = 1.0_f32 / 60.0;
        let mut timer = 0.0_f32;
        let mut emit_count = 0u32;
        for frame in 0..60 {
            let (next, emit) = slide_dust_step(timer, dt, true);
            assert!(next.is_finite(), "frame {frame} gave {next}");
            assert!(
                (0.0..=SLIDE_DUST_INTERVAL_S).contains(&next),
                "frame {frame} timer {next} left bounds"
            );
            if emit {
                emit_count += 1;
                // On emit the timer wrapped modulo the interval, so the
                // remainder is strictly less than one frame step.
                assert!(next <= dt + 1e-6, "frame {frame} emit kept timer {next}");
            } else {
                assert!(
                    next > timer || next == 0.0,
                    "frame {frame} non-emit did not advance: {timer} -> {next}"
                );
            }
            timer = next;
        }
        assert!(
            (10..=14).contains(&emit_count),
            "60 Hz over 1 s emitted {emit_count} slide puffs"
        );

        // Leaving the slide resets the timer and never emits.
        for _ in 0..10 {
            let (next, emit) = slide_dust_step(timer, dt, false);
            assert_eq!((next, emit), (0.0, false));
            timer = next;
        }

        // Restarting a slide emits again within the first few frames.
        let mut restart_emits = 0u32;
        for _ in 0..6 {
            let (next, emit) = slide_dust_step(timer, dt, true);
            assert!(next.is_finite() && (0.0..=SLIDE_DUST_INTERVAL_S).contains(&next));
            timer = next;
            if emit {
                restart_emits += 1;
            }
        }
        assert_eq!(
            restart_emits, 1,
            "restart did not emit once within 6 frames"
        );
    }

    #[test]
    fn slide_dust_scale_per_weapon_and_catalog() {
        let eps = 1e-6;
        let sniper = slide_dust_scale("sniper");
        let lmg = slide_dust_scale("lmg");
        let shotgun = slide_dust_scale("shotgun");
        let smg = slide_dust_scale("smg");
        let rifle = slide_dust_scale("rifle");
        let empty = slide_dust_scale("");
        let railgun = slide_dust_scale("railgun");
        assert!((sniper - 1.25).abs() < eps, "sniper {sniper}");
        assert!((lmg - 1.15).abs() < eps, "lmg {lmg}");
        assert!((shotgun - 1.1).abs() < eps, "shotgun {shotgun}");
        assert!((smg - 0.85).abs() < eps, "smg {smg}");
        assert!((rifle - 1.0).abs() < eps, "rifle {rifle}");
        assert!((empty - 1.0).abs() < eps, "empty {empty}");
        assert!((railgun - 1.0).abs() < eps, "railgun {railgun}");
        for (id, s) in [
            ("sniper", sniper),
            ("lmg", lmg),
            ("shotgun", shotgun),
            ("smg", smg),
            ("rifle", rifle),
            ("", empty),
            ("railgun", railgun),
        ] {
            assert!(s.is_finite() && s > 0.0, "{id} scale {s}");
            assert!((0.5..=1.5).contains(&s), "{id} scale {s}");
        }
        // Ordering: heavy guns kick up bigger puffs, the SMG smaller.
        assert!(sniper > lmg, "sniper {sniper} lmg {lmg}");
        assert!(lmg > shotgun, "lmg {lmg} shotgun {shotgun}");
        assert!(shotgun > rifle, "shotgun {shotgun} rifle {rifle}");
        assert!(rifle > smg, "rifle {rifle} smg {smg}");
        // Deterministic: repeated calls return identical values.
        for id in ["sniper", "lmg", "shotgun", "rifle", "smg", "", "unknown"] {
            assert_eq!(slide_dust_scale(id), slide_dust_scale(id));
        }
        // Mirrors the reload animation mapping for every sample id.
        for id in ["sniper", "lmg", "shotgun", "rifle", "smg", "", "unknown"] {
            let dust = slide_dust_scale(id);
            let reload = viewmodel_reload_scale(id);
            assert!(
                (dust - reload).abs() < eps,
                "{id} dust {dust} reload {reload}"
            );
        }
        // Every catalog weapon maps to a finite, positive, bounded scale and
        // the rifle stays the 1.0 baseline.
        for w in weapon_catalog() {
            let s = slide_dust_scale(&w.id);
            assert!(s.is_finite() && s > 0.0, "{} scale {s}", w.id);
            assert!((0.5..=1.5).contains(&s), "{} scale {s}", w.id);
            if w.id == "rifle" {
                assert!((s - 1.0).abs() < eps, "rifle scale {s}");
            }
        }
    }

    #[test]
    fn slide_dust_scale_guards_unknown_and_case() {
        assert_eq!(slide_dust_scale("Sniper"), 1.0);
        assert_eq!(slide_dust_scale("SMG"), 1.0);
        assert_eq!(slide_dust_scale("unknown"), 1.0);
        assert_eq!(slide_dust_scale(""), 1.0);
        assert_eq!(slide_dust_scale("railgun"), 1.0);
        let count = SLIDE_DUST_COUNT;
        let behind = SLIDE_DUST_BEHIND_M;
        assert_eq!(count, 2);
        assert!((behind - 0.25).abs() < 1e-6, "behind {behind}");
        for id in ["Sniper", "SMG", "unknown", "", "railgun"] {
            assert_eq!(slide_dust_scale(id), slide_dust_scale(id));
        }
    }

    #[test]
    fn footstep_sprinting_threshold_and_guards() {
        assert_eq!(FOOTSTEP_SPRINT_SPEED_MPS, 6.0);
        assert!(!footstep_sprinting(0.0));
        assert!(!footstep_sprinting(5.99));
        assert!(!footstep_sprinting(6.0), "threshold is strictly greater");
        assert!(footstep_sprinting(6.001));
        assert!(footstep_sprinting(7.0));
        assert!(footstep_sprinting(100.0));
        assert!(!footstep_sprinting(-7.0));
        assert!(!footstep_sprinting(f32::NAN));
        assert!(!footstep_sprinting(f32::INFINITY));
        assert!(!footstep_sprinting(f32::NEG_INFINITY));
        assert_eq!(
            footstep_sprinting(7.0),
            footstep_sprinting(7.0),
            "deterministic"
        );
        assert_eq!(
            footstep_sprinting(5.99),
            footstep_sprinting(5.99),
            "deterministic"
        );
    }

    #[test]
    fn footstep_dust_matches_sprint_state() {
        use crate::vfx::footstep_dust_count;
        assert_eq!(footstep_dust_count(footstep_sprinting(7.0)), 4);
        assert_eq!(footstep_dust_count(footstep_sprinting(5.0)), 2);
        assert_eq!(footstep_dust_count(footstep_sprinting(f32::NAN)), 2);
        assert_eq!(
            footstep_dust_count(footstep_sprinting(7.0)),
            footstep_dust_count(footstep_sprinting(7.0)),
            "deterministic"
        );
        assert_eq!(
            footstep_dust_count(footstep_sprinting(5.0)),
            footstep_dust_count(footstep_sprinting(5.0)),
            "deterministic"
        );
    }

    #[test]
    fn grapple_rope_color_pulses_base_to_glow_and_guards() {
        let base = GRAPPLE_ROPE_BASE_COLOR.to_srgba();
        let glow = GRAPPLE_ROPE_GLOW_COLOR.to_srgba();
        assert!((base.red - 1.0).abs() <= 1e-6);
        assert!((base.green - 0.62).abs() <= 1e-6);
        assert!((base.blue - 0.2).abs() <= 1e-6);
        assert!(glow.red >= base.red && glow.green > base.green && glow.blue >= base.blue);
        assert!(glow.red + glow.green + glow.blue > base.red + base.green + base.blue);
        assert_eq!(GRAPPLE_ROPE_PULSE_RAD_PER_S, 6.0);

        let channel_close = |a: Color, b: Color, tol: f32| {
            let (a, b) = (a.to_srgba(), b.to_srgba());
            (a.red - b.red).abs() <= tol
                && (a.green - b.green).abs() <= tol
                && (a.blue - b.blue).abs() <= tol
        };

        // t = 0 sits at the midpoint of base and glow.
        let mid = grapple_rope_color(0.0).to_srgba();
        assert!((mid.red - (base.red + glow.red) * 0.5).abs() <= 1e-5);
        assert!((mid.green - (base.green + glow.green) * 0.5).abs() <= 1e-5);
        assert!((mid.blue - (base.blue + glow.blue) * 0.5).abs() <= 1e-5);

        let rate = GRAPPLE_ROPE_PULSE_RAD_PER_S;
        // Crest and trough reach glow and base respectively.
        let crest = grapple_rope_color(std::f32::consts::FRAC_PI_2 / rate);
        assert!(channel_close(crest, GRAPPLE_ROPE_GLOW_COLOR, 1e-4));
        let trough = grapple_rope_color(1.5 * std::f32::consts::PI / rate);
        assert!(channel_close(trough, GRAPPLE_ROPE_BASE_COLOR, 1e-4));

        // One full period later the colour matches.
        let period = std::f32::consts::TAU / rate;
        let t = 0.137;
        assert!(channel_close(
            grapple_rope_color(t),
            grapple_rope_color(t + period),
            1e-4
        ));

        // Non-finite times fall back to the opaque base colour.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = grapple_rope_color(bad);
            assert!(channel_close(c, GRAPPLE_ROPE_BASE_COLOR, 1e-6), "{bad}");
            let c = c.to_srgba();
            assert!(c.red.is_finite() && c.green.is_finite() && c.blue.is_finite());
            assert!((c.alpha - 1.0).abs() <= 1e-6);
        }

        // Sweep stays finite, opaque, bounded by the two endpoint colours,
        // and deterministic.
        let min_r = base.red.min(glow.red);
        let max_r = base.red.max(glow.red);
        let min_g = base.green.min(glow.green);
        let max_g = base.green.max(glow.green);
        let min_b = base.blue.min(glow.blue);
        let max_b = base.blue.max(glow.blue);
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let c = grapple_rope_color(t);
            assert_eq!(c, grapple_rope_color(t), "sample {i} not deterministic");
            let c = c.to_srgba();
            assert!(
                c.red.is_finite() && c.green.is_finite() && c.blue.is_finite(),
                "sample {i} non-finite"
            );
            assert!((0.0..=1.0).contains(&c.red));
            assert!((0.0..=1.0).contains(&c.green));
            assert!((0.0..=1.0).contains(&c.blue));
            assert!((c.alpha - 1.0).abs() <= 1e-6);
            assert!(c.red >= min_r - 1e-5 && c.red <= max_r + 1e-5);
            assert!(c.green >= min_g - 1e-5 && c.green <= max_g + 1e-5);
            assert!(c.blue >= min_b - 1e-5 && c.blue <= max_b + 1e-5);
        }
    }

    #[test]
    fn grapple_rope_flicker_bounded_guards_and_periodic() {
        use std::f32::consts::TAU;
        let amp = GRAPPLE_ROPE_FLICKER_AMP;
        let rate = GRAPPLE_ROPE_FLICKER_RAD_PER_S;
        assert!((amp - 0.07).abs() <= 1e-6);
        assert!((rate - 23.0).abs() <= 1e-6);
        assert!(amp > 0.0 && amp < 0.25);
        assert!(rate > GRAPPLE_ROPE_PULSE_RAD_PER_S);

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(grapple_rope_flicker(bad), 1.0, "{bad}");
        }
        assert!((grapple_rope_flicker(0.0) - 1.0).abs() <= 1e-6);

        let crest = TAU / (4.0 * rate);
        let trough = 3.0 * TAU / (4.0 * rate);
        assert!((grapple_rope_flicker(crest) - (1.0 + amp)).abs() <= 1e-5);
        assert!((grapple_rope_flicker(trough) - (1.0 - amp)).abs() <= 1e-5);

        let t = 0.31;
        let period = TAU / rate;
        assert!((grapple_rope_flicker(t + period) - grapple_rope_flicker(t)).abs() <= 1e-4);

        for i in 0..200 {
            let t = i as f32 * period / 199.0;
            let f = grapple_rope_flicker(t);
            assert_eq!(f, grapple_rope_flicker(t), "sample {i} not deterministic");
            assert!(f.is_finite(), "sample {i} non-finite");
            assert!(f > 0.0, "sample {i} non-positive");
            assert!(
                f >= 1.0 - amp - 1e-6 && f <= 1.0 + amp + 1e-6,
                "sample {i} out of bounds: {f}"
            );
        }
    }

    #[test]
    fn grapple_rope_color_at_scales_pulse_and_guards() {
        use std::f32::consts::TAU;
        let crest = TAU / (4.0 * GRAPPLE_ROPE_FLICKER_RAD_PER_S);
        let trough = 3.0 * crest;
        for t in [0.0f32, 0.13, 0.31, 0.5, 1.0, crest, trough] {
            let live = grapple_rope_color_at(t).to_srgba();
            let base = grapple_rope_color(t).to_srgba();
            let f = grapple_rope_flicker(t);
            assert!((live.red - base.red * f).abs() < 1e-5, "red at {t}");
            assert!((live.green - base.green * f).abs() < 1e-5, "green at {t}");
            assert!((live.blue - base.blue * f).abs() < 1e-5, "blue at {t}");
            assert!((live.alpha - base.alpha).abs() <= 1e-6, "alpha at {t}");
            assert!((live.alpha - 1.0).abs() <= 1e-6, "opaque at {t}");
            assert!(
                live.red.is_finite() && live.green.is_finite() && live.blue.is_finite(),
                "finite at {t}"
            );
        }

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(grapple_rope_color_at(bad), GRAPPLE_ROPE_BASE_COLOR, "{bad}");
        }

        let live0 = grapple_rope_color_at(0.0).to_srgba();
        let base0 = grapple_rope_color(0.0).to_srgba();
        assert!((live0.red - base0.red).abs() <= 1e-6);
        assert!((live0.green - base0.green).abs() <= 1e-6);
        assert!((live0.blue - base0.blue).abs() <= 1e-6);

        let live_crest = grapple_rope_color_at(crest).to_srgba();
        let base_crest = grapple_rope_color(crest).to_srgba();
        let hi = 1.0 + GRAPPLE_ROPE_FLICKER_AMP;
        assert!((live_crest.red - base_crest.red * hi).abs() <= 1e-5);
        assert!((live_crest.green - base_crest.green * hi).abs() <= 1e-5);
        assert!((live_crest.blue - base_crest.blue * hi).abs() <= 1e-5);

        let live_trough = grapple_rope_color_at(trough).to_srgba();
        let base_trough = grapple_rope_color(trough).to_srgba();
        let lo = 1.0 - GRAPPLE_ROPE_FLICKER_AMP;
        assert!((live_trough.red - base_trough.red * lo).abs() <= 1e-5);
        assert!((live_trough.green - base_trough.green * lo).abs() <= 1e-5);
        assert!((live_trough.blue - base_trough.blue * lo).abs() <= 1e-5);

        for t in [0.0f32, 0.13, 0.31, 0.5, 1.0, crest, trough] {
            assert_eq!(grapple_rope_color_at(t), grapple_rope_color_at(t));
        }
    }

    #[test]
    fn grapple_rope_color_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let base = GRAPPLE_ROPE_BASE_COLOR.to_srgba();
        let glow = GRAPPLE_ROPE_GLOW_COLOR.to_srgba();
        let rate = GRAPPLE_ROPE_PULSE_RAD_PER_S;

        let channel_close = |a: Color, b: Color, tol: f32| {
            let (a, b) = (a.to_srgba(), b.to_srgba());
            (a.red - b.red).abs() <= tol
                && (a.green - b.green).abs() <= tol
                && (a.blue - b.blue).abs() <= tol
        };

        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        // Eased matches legacy at crest, trough and both crossings.
        for t in [crest_t, trough_t, 0.0, PI / rate] {
            assert!(
                channel_close(grapple_rope_color_eased(t), grapple_rope_color(t), 1e-5),
                "legacy parity at {t}"
            );
        }
        assert!(channel_close(
            grapple_rope_color_eased(crest_t),
            GRAPPLE_ROPE_GLOW_COLOR,
            1e-4
        ));
        assert!(channel_close(
            grapple_rope_color_eased(trough_t),
            GRAPPLE_ROPE_BASE_COLOR,
            1e-4
        ));
        let mid = grapple_rope_color_eased(0.0).to_srgba();
        assert!((mid.red - (base.red + glow.red) * 0.5).abs() <= 1e-5);
        assert!((mid.green - (base.green + glow.green) * 0.5).abs() <= 1e-5);
        assert!((mid.blue - (base.blue + glow.blue) * 0.5).abs() <= 1e-5);

        // The smoothstep shoulders move faster: on the rising shoulder the
        // eased colour sits at or above legacy and below glow; on the
        // falling shoulder it sits at or below legacy and above base.
        let upper = grapple_rope_color_eased(FRAC_PI_4 / rate).to_srgba();
        let upper_legacy = grapple_rope_color(FRAC_PI_4 / rate).to_srgba();
        for (eased, legacy, hi, label) in [
            (upper.red, upper_legacy.red, glow.red, "upper red"),
            (upper.green, upper_legacy.green, glow.green, "upper green"),
            (upper.blue, upper_legacy.blue, glow.blue, "upper blue"),
        ] {
            assert!(eased >= legacy - 1e-6, "{label}: {eased} < {legacy}");
            assert!(eased <= hi + 1e-6, "{label}: {eased} > {hi}");
        }
        let lower = grapple_rope_color_eased(-FRAC_PI_4 / rate).to_srgba();
        let lower_legacy = grapple_rope_color(-FRAC_PI_4 / rate).to_srgba();
        for (eased, legacy, lo, label) in [
            (lower.red, lower_legacy.red, base.red, "lower red"),
            (lower.green, lower_legacy.green, base.green, "lower green"),
            (lower.blue, lower_legacy.blue, base.blue, "lower blue"),
        ] {
            assert!(eased <= legacy + 1e-6, "{label}: {eased} > {legacy}");
            assert!(eased >= lo - 1e-6, "{label}: {eased} < {lo}");
        }

        // Non-finite times fall back to the base colour exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                grapple_rope_color_eased(bad),
                GRAPPLE_ROPE_BASE_COLOR,
                "{bad}"
            );
        }

        // Sweep 106 seconds stays finite, opaque, bounded by the endpoint
        // colours, and deterministic.
        let min_r = base.red.min(glow.red);
        let max_r = base.red.max(glow.red);
        let min_g = base.green.min(glow.green);
        let max_g = base.green.max(glow.green);
        let min_b = base.blue.min(glow.blue);
        let max_b = base.blue.max(glow.blue);
        for i in 0..=200 {
            let t = i as f32 * 0.53;
            let c = grapple_rope_color_eased(t);
            assert_eq!(
                c,
                grapple_rope_color_eased(t),
                "sample {i} not deterministic"
            );
            let c = c.to_srgba();
            assert!(
                c.red.is_finite() && c.green.is_finite() && c.blue.is_finite(),
                "sample {i} non-finite"
            );
            assert!((c.alpha - 1.0).abs() <= 1e-6, "sample {i} not opaque");
            assert!(c.red >= min_r - 1e-5 && c.red <= max_r + 1e-5);
            assert!(c.green >= min_g - 1e-5 && c.green <= max_g + 1e-5);
            assert!(c.blue >= min_b - 1e-5 && c.blue <= max_b + 1e-5);
        }
    }

    #[test]
    fn grapple_rope_flicker_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let amp = GRAPPLE_ROPE_FLICKER_AMP;
        let rate = GRAPPLE_ROPE_FLICKER_RAD_PER_S;

        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        // Eased matches legacy at crest, trough and both crossings.
        for t in [crest_t, trough_t, 0.0, PI / rate] {
            assert!(
                (grapple_rope_flicker_eased(t) - grapple_rope_flicker(t)).abs() <= 1e-6,
                "legacy parity at {t}"
            );
        }
        assert!((grapple_rope_flicker_eased(crest_t) - (1.0 + amp)).abs() <= 1e-5);
        assert!((grapple_rope_flicker_eased(trough_t) - (1.0 - amp)).abs() <= 1e-5);
        assert!((grapple_rope_flicker_eased(0.0) - 1.0).abs() <= 1e-6);

        // The smoothstep shoulders move faster than the raw sine.
        let upper = grapple_rope_flicker_eased(FRAC_PI_4 / rate);
        let upper_legacy = grapple_rope_flicker(FRAC_PI_4 / rate);
        assert!(upper > upper_legacy, "{upper} <= {upper_legacy}");
        assert!(upper <= 1.0 + amp + 1e-6);
        let lower = grapple_rope_flicker_eased(-FRAC_PI_4 / rate);
        let lower_legacy = grapple_rope_flicker(-FRAC_PI_4 / rate);
        assert!(lower < lower_legacy, "{lower} >= {lower_legacy}");
        assert!(lower >= 1.0 - amp - 1e-6);

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(grapple_rope_flicker_eased(bad), 1.0, "{bad}");
        }

        // Sweep 106 seconds stays finite, positive, in bounds and
        // deterministic.
        for i in 0..=200 {
            let t = i as f32 * 0.53;
            let f = grapple_rope_flicker_eased(t);
            assert_eq!(
                f,
                grapple_rope_flicker_eased(t),
                "sample {i} not deterministic"
            );
            assert!(f.is_finite(), "sample {i} non-finite");
            assert!(f > 0.0, "sample {i} non-positive");
            assert!(
                f >= 1.0 - amp - 1e-5 && f <= 1.0 + amp + 1e-5,
                "sample {i} out of bounds: {f}"
            );
        }
    }

    #[test]
    fn grapple_rope_color_at_eased_composes_eased_pulse_and_flicker() {
        use std::f32::consts::FRAC_PI_2;
        let base = GRAPPLE_ROPE_BASE_COLOR.to_srgba();
        let glow = GRAPPLE_ROPE_GLOW_COLOR.to_srgba();
        let amp = GRAPPLE_ROPE_FLICKER_AMP;
        let pulse_crest = FRAC_PI_2 / GRAPPLE_ROPE_PULSE_RAD_PER_S;
        let pulse_trough = 3.0 * pulse_crest;
        let flicker_crest = FRAC_PI_2 / GRAPPLE_ROPE_FLICKER_RAD_PER_S;
        let flicker_trough = 3.0 * flicker_crest;

        let samples = [
            0.0f32,
            pulse_crest,
            pulse_trough,
            flicker_crest,
            flicker_trough,
            0.7,
        ];
        for t in samples {
            let live = grapple_rope_color_at_eased(t).to_srgba();
            let eased = grapple_rope_color_eased(t).to_srgba();
            let f = grapple_rope_flicker_eased(t);
            assert!((live.red - eased.red * f).abs() <= 1e-5, "red at {t}");
            assert!((live.green - eased.green * f).abs() <= 1e-5, "green at {t}");
            assert!((live.blue - eased.blue * f).abs() <= 1e-5, "blue at {t}");
            assert!((live.alpha - eased.alpha).abs() <= 1e-6, "alpha at {t}");
            assert!((live.alpha - 1.0).abs() <= 1e-6, "opaque at {t}");
            assert!(
                live.red.is_finite() && live.green.is_finite() && live.blue.is_finite(),
                "finite at {t}"
            );
        }

        // At the pulse crest and trough the composed colour is the endpoint
        // colour scaled by the eased flicker.
        let f_crest = grapple_rope_flicker_eased(pulse_crest);
        let live_crest = grapple_rope_color_at_eased(pulse_crest).to_srgba();
        assert!((live_crest.red - glow.red * f_crest).abs() <= 1e-5);
        assert!((live_crest.green - glow.green * f_crest).abs() <= 1e-5);
        assert!((live_crest.blue - glow.blue * f_crest).abs() <= 1e-5);
        let f_trough = grapple_rope_flicker_eased(pulse_trough);
        let live_trough = grapple_rope_color_at_eased(pulse_trough).to_srgba();
        assert!((live_trough.red - base.red * f_trough).abs() <= 1e-5);
        assert!((live_trough.green - base.green * f_trough).abs() <= 1e-5);
        assert!((live_trough.blue - base.blue * f_trough).abs() <= 1e-5);

        // At t = 0 both raw sines are zero, so eased and legacy parity holds.
        let eased0 = grapple_rope_color_at_eased(0.0).to_srgba();
        let legacy0 = grapple_rope_color_at(0.0).to_srgba();
        assert!((eased0.red - legacy0.red).abs() <= 1e-5);
        assert!((eased0.green - legacy0.green).abs() <= 1e-5);
        assert!((eased0.blue - legacy0.blue).abs() <= 1e-5);

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                grapple_rope_color_at_eased(bad),
                GRAPPLE_ROPE_BASE_COLOR,
                "{bad}"
            );
        }

        // Sweep 106 seconds stays finite, positive, within the flicker-scaled
        // endpoint bounds, opaque and deterministic.
        let lo = 1.0 - amp;
        let hi = 1.0 + amp;
        for i in 0..=200 {
            let t = i as f32 * 0.53;
            let c = grapple_rope_color_at_eased(t);
            assert_eq!(
                c,
                grapple_rope_color_at_eased(t),
                "sample {i} not deterministic"
            );
            let c = c.to_srgba();
            assert!(
                c.red.is_finite() && c.green.is_finite() && c.blue.is_finite(),
                "sample {i} non-finite"
            );
            assert!((c.alpha - 1.0).abs() <= 1e-6, "sample {i} not opaque");
            for (v, b, g, label) in [
                (c.red, base.red, glow.red, "red"),
                (c.green, base.green, glow.green, "green"),
                (c.blue, base.blue, glow.blue, "blue"),
            ] {
                assert!(v > 0.0, "sample {i} {label} not positive: {v}");
                assert!(
                    v >= b.min(g) * lo - 1e-5 && v <= b.max(g) * hi + 1e-5,
                    "sample {i} {label} out of bounds: {v}"
                );
            }
        }
    }

    #[test]
    fn loot_pickup_prompt_formats_mag_and_total_damage() {
        let gun = |id: &str, name: &str, damage: f32, pellets: u32, mag_size: u32| WeaponDef {
            id: id.to_string(),
            name: name.to_string(),
            damage,
            headshot_mult: 2.0,
            fire_interval_s: 0.1,
            mag_size,
            reload_s: 1.5,
            range_m: 100.0,
            pellets,
            automatic: true,
        };
        let checks = [
            (
                gun("test", "Test Gun", 12.5, 2, 24),
                "[E] Pick up Test Gun (24 mag, 25 dmg, auto, 1.5s reload, 2.0x head)",
            ),
            (
                gun("rifle", "Rifle", 25.0, 1, 30),
                "[E] Pick up Rifle (30 mag, 25 dmg, auto, 1.5s reload, 2.0x head)",
            ),
            (
                gun("sniper", "  Sniper  ", 80.0, 1, 5),
                "[E] Pick up Sniper (5 mag, 80 dmg, auto, 1.5s reload, 2.0x head)",
            ),
            (
                gun("smg", "  ", 10.0, 1, 40),
                "[E] Pick up smg (40 mag, 10 dmg, auto, 1.5s reload, 2.0x head)",
            ),
            (
                gun("round", "Round", 7.6, 1, 10),
                "[E] Pick up Round (10 mag, 8 dmg, auto, 1.5s reload, 2.0x head)",
            ),
            (
                gun("nopellet", "NoPellets", 10.0, 0, 8),
                "[E] Pick up NoPellets (8 mag, 10 dmg, auto, 1.5s reload, 2.0x head)",
            ),
            (
                gun("neg", "Neg", -5.0, 3, 12),
                "[E] Pick up Neg (12 mag, 0 dmg, auto, 1.5s reload, 2.0x head)",
            ),
            (
                gun("nz", "NegZero", -0.0, 1, 30),
                "[E] Pick up NegZero (30 mag, 0 dmg, auto, 1.5s reload, 2.0x head)",
            ),
            (
                gun("nan", "NaN", f32::NAN, 1, 12),
                "[E] Pick up NaN (12 mag, 0 dmg, auto, 1.5s reload, 2.0x head)",
            ),
            (
                gun("inf", "Inf", f32::INFINITY, 2, 12),
                "[E] Pick up Inf (12 mag, 0 dmg, auto, 1.5s reload, 2.0x head)",
            ),
            (
                gun("ninf", "NegInf", f32::NEG_INFINITY, 2, 12),
                "[E] Pick up NegInf (12 mag, 0 dmg, auto, 1.5s reload, 2.0x head)",
            ),
        ];
        for (def, want) in &checks {
            let got = loot_pickup_prompt(def);
            assert_eq!(got, *want, "def id {}", def.id);
            // Deterministic, single-line ASCII.
            assert_eq!(got, loot_pickup_prompt(def));
            assert!(!got.contains('\n') && !got.contains('\r'));
            assert!(got.is_ascii(), "non-ascii prompt {got:?}");
        }
        // Huge damage whose product overflows to infinity falls back to 0 dmg
        // so the prompt never shows "inf"/"NaN".
        let huge = loot_pickup_prompt(&gun("huge", "Huge", f32::MAX, 2, 10));
        assert_eq!(
            huge,
            "[E] Pick up Huge (10 mag, 0 dmg, auto, 1.5s reload, 2.0x head)"
        );
        assert!(!huge.contains("inf") && !huge.contains("NaN"));
        // Large but finite products still format as finite decimals.
        let big = loot_pickup_prompt(&gun("big", "Big", 1e20, 1, 10));
        let digits = big
            .strip_prefix("[E] Pick up Big (10 mag, ")
            .and_then(|s| s.strip_suffix(" dmg, auto, 1.5s reload, 2.0x head)"))
            .unwrap_or_else(|| panic!("unexpected prompt shape: {big:?}"));
        assert!(!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()));
        // Catalog weapons all render the documented prompt shape.
        let catalog = weapon_catalog();
        assert!(!catalog.is_empty());
        for w in &catalog {
            let prompt = loot_pickup_prompt(w);
            assert!(prompt.starts_with(&format!("[E] Pick up {} (", w.name.trim())));
            assert!(
                prompt.contains(&format!("({} mag, ", w.mag_size)),
                "missing mag in {prompt:?}"
            );
            assert!(prompt.contains(" dmg, "), "missing dmg in {prompt:?}");
            let mode = if w.automatic { "auto" } else { "semi" };
            assert!(
                prompt.contains(&format!(", {mode}, ")),
                "missing mode in {prompt:?}"
            );
            let hs = pickup_prompt_headshot_mult(w.headshot_mult);
            assert!(
                prompt.ends_with(&format!("s reload, {hs:.1}x head)")),
                "bad suffix {prompt:?}"
            );
            assert!(!prompt.contains('\n') && !prompt.contains('\r'));
            assert_eq!(prompt, loot_pickup_prompt(w));
        }
        let rifle = catalog
            .iter()
            .find(|w| w.id == "rifle")
            .expect("rifle in catalog");
        let rifle_prompt = loot_pickup_prompt(rifle);
        assert!(rifle_prompt.starts_with(&format!(
            "[E] Pick up {} ({} mag, ",
            rifle.name, rifle.mag_size
        )));
        let rifle_hs = pickup_prompt_headshot_mult(rifle.headshot_mult);
        assert!(rifle_prompt.ends_with(&format!("s reload, {rifle_hs:.1}x head)")));
    }

    #[test]
    fn loot_pickup_prompt_hint_shows_gamepad_y_only_when_connected() {
        let gun = |id: &str, name: &str, damage: f32, pellets: u32, mag_size: u32| WeaponDef {
            id: id.to_string(),
            name: name.to_string(),
            damage,
            headshot_mult: 2.0,
            fire_interval_s: 0.1,
            mag_size,
            reload_s: 1.5,
            range_m: 100.0,
            pellets,
            automatic: true,
        };
        let g = gun("test", "Test Gun", 12.5, 2, 24);
        let legacy = "[E] Pick up Test Gun (24 mag, 25 dmg, auto, 1.5s reload, 2.0x head)";
        let with_pad = "[E / Y] Pick up Test Gun (24 mag, 25 dmg, auto, 1.5s reload, 2.0x head)";
        assert_eq!(loot_pickup_prompt_hint(&g, false), legacy);
        assert_eq!(loot_pickup_prompt_hint(&g, false), loot_pickup_prompt(&g));
        assert_eq!(loot_pickup_prompt_hint(&g, true), with_pad);
        assert_eq!(
            loot_pickup_prompt_hint(&g, true),
            loot_pickup_prompt(&g).replacen("[E]", "[E / Y]", 1)
        );
        assert!(loot_pickup_prompt_hint(&g, true).contains("Y"));
        assert!(!loot_pickup_prompt_hint(&g, false).contains('Y'));
        for connected in [false, true] {
            let got = loot_pickup_prompt_hint(&g, connected);
            assert!(!got.contains('\n') && !got.contains('\r'));
            assert!(got.is_ascii(), "non-ascii prompt {got:?}");
            assert_eq!(got, loot_pickup_prompt_hint(&g, connected));
        }
        // Non-finite / empty guard case inherits all sanitisation from
        // `loot_pickup_prompt`.
        let def = WeaponDef {
            id: "fallback_id".to_string(),
            name: String::new(),
            damage: f32::NAN,
            headshot_mult: f32::NAN,
            fire_interval_s: 0.1,
            mag_size: 12,
            reload_s: -1.0,
            range_m: 100.0,
            pellets: 0,
            automatic: false,
        };
        let base = loot_pickup_prompt(&def);
        assert_eq!(loot_pickup_prompt_hint(&def, false), base);
        assert_eq!(
            loot_pickup_prompt_hint(&def, true),
            base.replacen("[E]", "[E / Y]", 1)
        );
        assert!(loot_pickup_prompt_hint(&def, true).starts_with("[E / Y] Pick up fallback_id ("));
        for connected in [false, true] {
            let got = loot_pickup_prompt_hint(&def, connected);
            assert!(!got.contains('\n') && !got.contains('\r'));
            assert!(!got.contains("NaN") && !got.contains("inf"));
            assert_eq!(got, loot_pickup_prompt_hint(&def, connected));
        }
    }

    #[test]
    fn loot_pickup_prompt_hint_matches_catalog_weapons() {
        let catalog = weapon_catalog();
        assert!(!catalog.is_empty());
        for w in &catalog {
            let base = loot_pickup_prompt(w);
            let with_pad = base.replacen("[E]", "[E / Y]", 1);
            let hint_off = loot_pickup_prompt_hint(w, false);
            let hint_on = loot_pickup_prompt_hint(w, true);
            assert_eq!(hint_off, base, "weapon {} false branch", w.id);
            assert_eq!(hint_on, with_pad, "weapon {} true branch", w.id);
            assert!(hint_on.starts_with("[E / Y] Pick up "), "{}", w.id);
            assert!(hint_on.starts_with("[E / Y] "), "{}", w.id);
            assert!(!hint_on.contains('\n') && !hint_on.contains('\r'));
            assert_eq!(hint_on, loot_pickup_prompt_hint(w, true));
            assert_eq!(hint_off, loot_pickup_prompt_hint(w, false));
            assert_ne!(hint_on, hint_off);
            assert_eq!(hint_on.len(), hint_off.len() + 4, "weapon {}", w.id);
        }
    }

    #[test]
    fn fire_mode_label_and_pickup_reload_guards_and_values() {
        assert_eq!(fire_mode_label(true), "auto");
        assert_eq!(fire_mode_label(false), "semi");
        assert_eq!(fire_mode_label(true), fire_mode_label(true));
        assert_eq!(fire_mode_label(false), fire_mode_label(false));

        // Positive finite reload times pass through exactly.
        assert_eq!(pickup_prompt_reload_s(1.6), 1.6);
        assert_eq!(pickup_prompt_reload_s(2.8), 2.8);
        // Zero, negative, non-finite and NaN all fall back to 0.0.
        assert_eq!(pickup_prompt_reload_s(0.0), 0.0);
        assert_eq!(pickup_prompt_reload_s(-0.0), 0.0);
        assert_eq!(pickup_prompt_reload_s(-2.0), 0.0);
        assert_eq!(pickup_prompt_reload_s(f32::NAN), 0.0);
        assert_eq!(pickup_prompt_reload_s(f32::INFINITY), 0.0);
        assert_eq!(pickup_prompt_reload_s(f32::NEG_INFINITY), 0.0);
        // Deterministic.
        for v in [
            1.6,
            2.8,
            0.0,
            -0.0,
            -2.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let got = pickup_prompt_reload_s(v);
            assert!(got.is_finite() && got >= 0.0);
            assert_eq!(got, pickup_prompt_reload_s(v));
        }
    }

    #[test]
    fn loot_pickup_prompt_includes_fire_mode_and_reload() {
        let gun = |id: &str,
                   name: &str,
                   damage: f32,
                   pellets: u32,
                   mag_size: u32,
                   reload_s: f32,
                   automatic: bool| WeaponDef {
            id: id.to_string(),
            name: name.to_string(),
            damage,
            headshot_mult: 2.0,
            fire_interval_s: 0.1,
            mag_size,
            reload_s,
            range_m: 100.0,
            pellets,
            automatic,
        };
        let scattergun = loot_pickup_prompt(&gun("shotgun", "Scattergun", 9.0, 8, 6, 2.2, false));
        assert_eq!(
            scattergun,
            "[E] Pick up Scattergun (6 mag, 72 dmg, semi, 2.2s reload, 2.0x head)"
        );
        let rifle = loot_pickup_prompt(&gun("rifle", "Rifle", 25.0, 1, 30, 1.6, true));
        assert_eq!(
            rifle,
            "[E] Pick up Rifle (30 mag, 25 dmg, auto, 1.6s reload, 2.0x head)"
        );
        assert!(rifle.contains("(30 mag, 25 dmg, auto, 1.6s reload, 2.0x head)"));
        // Rounding to one decimal place.
        let low = loot_pickup_prompt(&gun("low", "Low", 10.0, 1, 10, 0.34, true));
        assert!(
            low.contains("0.3s reload, 2.0x head)"),
            "unexpected rounding {low:?}"
        );
        let high = loot_pickup_prompt(&gun("high", "High", 10.0, 1, 10, 2.26, false));
        assert!(
            high.contains("2.3s reload, 2.0x head)"),
            "unexpected rounding {high:?}"
        );
        // Bad reload values render as 0.0s reload and never NaN/inf.
        for (id, reload_s) in [
            ("badzero", 0.0f32),
            ("badneg", -2.0),
            ("badnan", f32::NAN),
            ("badinf", f32::INFINITY),
            ("badninf", f32::NEG_INFINITY),
        ] {
            let def = gun(id, "Bad", 10.0, 1, 12, reload_s, true);
            let prompt = loot_pickup_prompt(&def);
            assert!(
                prompt.contains("0.0s reload, 2.0x head)"),
                "bad reload for {id}: {prompt:?}"
            );
            assert!(
                !prompt.contains("NaN") && !prompt.contains("inf"),
                "leaked non-finite reload for {id}: {prompt:?}"
            );
            assert_eq!(prompt, loot_pickup_prompt(&def));
            assert!(!prompt.contains('\n') && !prompt.contains('\r'));
            assert!(prompt.is_ascii(), "non-ascii prompt {prompt:?}");
        }
    }

    #[test]
    fn loot_pickup_prompt_catalog_modes_match_defs() {
        let catalog = weapon_catalog();
        assert!(!catalog.is_empty());
        assert!(
            catalog.iter().any(|w| w.automatic),
            "catalog needs an automatic weapon"
        );
        assert!(
            catalog.iter().any(|w| !w.automatic),
            "catalog needs a semi weapon"
        );
        for w in &catalog {
            let prompt = loot_pickup_prompt(w);
            assert!(
                prompt.contains(&format!("({} mag, ", w.mag_size)),
                "missing mag for {}: {prompt:?}",
                w.id
            );
            let mode = if w.automatic { "auto" } else { "semi" };
            let hs = pickup_prompt_headshot_mult(w.headshot_mult);
            let tail = format!(
                ", {}, {:.1}s reload, {hs:.1}x head)",
                mode,
                pickup_prompt_reload_s(w.reload_s)
            );
            assert!(
                prompt.contains(&tail),
                "missing mode/reload/headshot {tail:?} for {}: {prompt:?}",
                w.id
            );
            assert!(
                prompt.ends_with(&format!("s reload, {hs:.1}x head)")),
                "bad suffix {prompt:?}"
            );
            assert!(!prompt.contains('\n') && !prompt.contains('\r'));
            assert!(prompt.is_ascii(), "non-ascii prompt {prompt:?}");
            assert_eq!(prompt, loot_pickup_prompt(w));
        }
    }

    #[test]
    fn pickup_prompt_headshot_mult_guards_and_clamps() {
        // In-range catalog-style multipliers pass through exactly.
        assert_eq!(pickup_prompt_headshot_mult(2.0), 2.0);
        assert_eq!(pickup_prompt_headshot_mult(1.8), 1.8);
        assert_eq!(pickup_prompt_headshot_mult(1.5), 1.5);
        assert_eq!(pickup_prompt_headshot_mult(2.5), 2.5);
        assert_eq!(pickup_prompt_headshot_mult(1.0), 1.0);
        // Below 1.0 clamps up to 1.0 so the readout cannot weaken headshots.
        assert_eq!(pickup_prompt_headshot_mult(0.5), 1.0);
        assert_eq!(pickup_prompt_headshot_mult(0.0), 1.0);
        assert_eq!(pickup_prompt_headshot_mult(-0.0), 1.0);
        assert_eq!(pickup_prompt_headshot_mult(-2.0), 1.0);
        // Non-finite falls back to 1.0.
        assert_eq!(pickup_prompt_headshot_mult(f32::NAN), 1.0);
        assert_eq!(pickup_prompt_headshot_mult(f32::INFINITY), 1.0);
        assert_eq!(pickup_prompt_headshot_mult(f32::NEG_INFINITY), 1.0);
        // Extreme finite values clamp to 10.0.
        assert_eq!(pickup_prompt_headshot_mult(25.0), 10.0);
        assert_eq!(pickup_prompt_headshot_mult(f32::MAX), 10.0);
        assert_eq!(pickup_prompt_headshot_mult(10.0), 10.0);
        // Deterministic and always finite in 1.0..=10.0.
        for v in [
            0.5,
            1.0,
            1.5,
            1.8,
            2.0,
            2.5,
            10.0,
            25.0,
            0.0,
            -3.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let got = pickup_prompt_headshot_mult(v);
            assert!(
                got.is_finite() && (1.0..=10.0).contains(&got),
                "v={v} got={got}"
            );
            assert_eq!(got.to_bits(), pickup_prompt_headshot_mult(v).to_bits());
        }
    }

    #[test]
    fn loot_pickup_prompt_includes_headshot_multiplier() {
        let gun = |id: &str,
                   name: &str,
                   damage: f32,
                   pellets: u32,
                   mag_size: u32,
                   reload_s: f32,
                   automatic: bool,
                   headshot_mult: f32| WeaponDef {
            id: id.to_string(),
            name: name.to_string(),
            damage,
            headshot_mult,
            fire_interval_s: 0.1,
            mag_size,
            reload_s,
            range_m: 100.0,
            pellets,
            automatic,
        };
        let rifle = loot_pickup_prompt(&gun("Rifle", "Rifle", 25.0, 1, 30, 1.6, true, 2.0));
        assert_eq!(
            rifle,
            "[E] Pick up Rifle (30 mag, 25 dmg, auto, 1.6s reload, 2.0x head)"
        );
        let boosted = loot_pickup_prompt(&gun("boost", "Boost", 25.0, 1, 30, 1.6, true, 2.5));
        assert!(
            boosted.ends_with(", 2.5x head)"),
            "unexpected headshot tail {boosted:?}"
        );
        let nan = loot_pickup_prompt(&gun("nan", "NaN", 25.0, 1, 30, 1.6, true, f32::NAN));
        assert!(
            nan.ends_with(", 1.0x head)"),
            "unexpected headshot tail {nan:?}"
        );
        let low = loot_pickup_prompt(&gun("low", "Low", 25.0, 1, 30, 1.6, true, 0.5));
        assert!(
            low.ends_with(", 1.0x head)"),
            "unexpected headshot tail {low:?}"
        );
        let high = loot_pickup_prompt(&gun("high", "High", 25.0, 1, 30, 1.6, true, 25.0));
        assert!(
            high.ends_with(", 10.0x head)"),
            "unexpected headshot tail {high:?}"
        );
        for w in &weapon_catalog() {
            let prompt = loot_pickup_prompt(w);
            let tail = format!("{:.1}x head)", pickup_prompt_headshot_mult(w.headshot_mult));
            assert!(
                prompt.ends_with(&tail),
                "missing headshot tail {tail:?} for {}: {prompt:?}",
                w.id
            );
            assert_eq!(prompt, loot_pickup_prompt(w));
            assert!(!prompt.contains('\n') && !prompt.contains('\r'));
            assert!(prompt.is_ascii(), "non-ascii prompt {prompt:?}");
        }
    }
}
