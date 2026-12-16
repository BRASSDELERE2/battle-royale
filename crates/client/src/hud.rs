//! HUD: health/shield bars (ghost trail + damage flash; the health fill
//! pulses deep-red to bright-red-orange when health is low, see
//! [`health_fill_color`], and the bottom-left health readout text mirrors
//! the fill's damage-flash / dead / low-HP pulse colour — plain white when
//! healthy — see [`health_line_color`]; a fresh health damage flash's colour
//! also breathes while it decays, pulsing each sRGB channel between
//! [`HEALTH_FLASH_COLOR`] (trough) and [`HEALTH_FLASH_PULSE_COLOR`] (warm
//! crest) at [`HEALTH_FLASH_PULSE_RAD_PER_S`] (10 rad/s, ~0.63 s) via the
//! pure guarded [`health_flash_tint_at`] helper, and
//! [`health_fill_color_at`] / [`health_line_color_at`] use that pulse while
//! the normalized flash exceeds `HEALTH_FLASH_TINT_MIN` and otherwise
//! delegate to the unchanged [`health_fill_color`] / [`health_line_color`] so
//! the bar fill and readout pulse together; the shield fill also pulses
//! deep-blue to bright-cyan when shield is low, see [`shield_fill_color`],
//! and a fresh shield hit's flash colour breathes while it decays, pulsing
//! each sRGB channel between [`SHIELD_FLASH_COLOR`] (trough) and
//! [`SHIELD_FLASH_PULSE_COLOR`] (icy crest) at
//! [`SHIELD_FLASH_PULSE_RAD_PER_S`] (10 rad/s, ~0.63 s) via the pure guarded
//! [`shield_flash_tint_at`] helper; [`shield_fill_color_at`] uses that pulse
//! when the normalized flash exceeds `SHIELD_FLASH_TINT_MIN` and otherwise
//! delegates to the unchanged [`shield_fill_color`]),
//! ammo counter +
//! reload bar, dynamic spread crosshair (ticks tint red-orange while the
//! aim ray intersects a live enemy, and that enemy-target tint gently
//! breathes between [`CROSS_TARGET_COLOR`] (trough) and
//! [`CROSS_TARGET_PULSE_COLOR`] (warm brighter crest) at
//! [`CROSS_TARGET_PULSE_RAD_PER_S`] via [`crosshair_target_pulse_color`] /
//! [`crosshair_color_at`], see [`crosshair_color`]), hitmarker,
//! kill feed, compass,
//! zone/alive status, token line, countdown, low-HP/damage/shield-hit
//! vignette (the low-HP pulse warms its red tint toward hot orange at the
//! pulse crest while fresh health-hit flashes stay pure red, see
//! [`vignette_red_tint`] / [`vignette_rgba`]), weapon equip toast, death
//! screen, F1 debug, H help (the overlay
//! lists the F2-F8 graphics/audio hotkeys — quality, AA, CAS, wireframe, fog,
//! mute and audio debug gizmos — plus F10 HUD, F11 fullscreen and F12
//! screenshot; the F1 debug block also reports live graphics state via
//! [`debug_gfx_line`] and live audio state via [`debug_audio_line`] — `audio
//! mute <on|off> gizmos <on|off>` for F7 master mute / F8 audio debug gizmos),
//! projected remote-player
//! nameplates, Tab-held scoreboard overlay (roster with per-player health,
//! shield, alive count and zone radius; shown only while Tab is held in a
//! live match).
//! All Bevy 0.20 UI nodes/text (native window res; render scale only
//! affects the 3D pass). Text refreshes at ~10 Hz; bar widths/colours are
//! per-frame `Val`/`Color` writes with no allocation. Nameplates are a
//! fixed pool of [`NAMEPLATE_SLOTS`] HUD labels re-placed per frame from
//! the world camera projection (text rewritten only when id/health/shield
//! change; labels show `#id  hp+shield  NNm` when shield is positive and
//! `#id  hp  NNm` otherwise, in a 136 px box), shown only during a live match while the local player is
//! alive ([`nameplate_live_visible`]), and are line-of-sight gated: a voxel
//! DDA ray from the camera to the anchor hides labels behind world cover.
//! High/mid-health nameplates keep their flat green/amber colour
//! ([`nameplate_color`]), while low-health labels
//! (`hp_frac <= NAMEPLATE_LOW_HP`) pulse red-orange per sRGB channel between
//! [`NAMEPLATE_LOW_COLOR`] and a brighter crest
//! [`NAMEPLATE_LOW_PULSE_COLOR`] at [`NAMEPLATE_LOW_PULSE_RAD_PER_S`] rad/s
//! via [`nameplate_color_at`] (a touch faster than the health bar/readout
//! low-HP warning cadence).
//! Every remote is checked each frame and the nearest [`NAMEPLATE_SLOTS`]
//! visible candidates fill the pool (`nearest_nameplate_ids`), so low-id
//! far/off-screen/occluded remotes cannot starve nearer high-id players.
//!
//! Data sources (existing client-side protocol state only — no fabricated
//! values; `game.rs` HUD-state feed feeds the counters):
//! - HP/shield: `LocalPlayer.state` (Ack scalars) vs `LocalWorld.cfg` maxes.
//! - Ammo: `LocalPlayer.ammo`/`reloading` (AmmoUpdate + HitConfirm carry
//!   the authoritative counts; reload duration from the weapon def). In a
//!   live match, while the local player is alive, not reloading, and the
//!   magazine is low (at or below a quarter, at least 1), the ammo subline
//!   also appends `" | R: RELOAD"` ([`ammo_reload_hint`]) so the pulsing red
//!   counter tells new players which key reloads. The subline colour keys off
//!   the same ammo state ([`ammo_sub_color`] / [`ammo_sub_color_for`]): warm
//!   amber [`AMMO_RELOAD_COLOR`] while reloading, the same red-orange
//!   low-ammo pulse while alive on a low magazine, and otherwise the resting
//!   cool grey-blue [`AMMO_SUB_COLOR`] (including dead players). The low-ammo
//!   pulse rate is scaled per equipped weapon via
//!   [`low_ammo_pulse_rate_scale`]`(weapon_id)` (sniper 0.8, shotgun 0.85,
//!   lmg 0.9, smg 1.3, rifle/unknown/empty 1.0) and
//!   [`low_ammo_pulse_rate_for`]`(weapon_id)` = `AMMO_PULSE_RAD_PER_S * scale`
//!   (rifle 7.0 rad/s; sniper 5.6, shotgun 5.95, lmg 6.3, smg 9.1 rad/s),
//!   shared by the `_for` colour helpers so the ammo counter, subline, weapon
//!   slot strip and ammo-panel bar all pulse in sync at the weapon's rate.
//!   While the floor-loot interact prompt is present on the ammo subline
//!   (`local.interact_prompt` non-empty) the subline colour switches to a
//!   gentle breathing pulse between [`INTERACT_PROMPT_BASE_RGB`] (cool pale
//!   blue-white trough) and [`INTERACT_PROMPT_CREST_RGB`] (warm pale gold
//!   crest) at [`INTERACT_PROMPT_PULSE_RAD_PER_S`] rad/s via
//!   [`interact_prompt_color`] (non-finite `t` rests at the base trough); when
//!   the prompt is empty the unchanged `ammo_sub_color_for` colours above
//!   (reload amber, low-ammo pulse, resting steel-blue) apply.
//! - Owned weapon slots: `LocalPlayer.owned_weapons` (server-synced, slot
//!   order) and `LocalPlayer.ammo_by_weapon` (last known magazine per weapon
//!   id) feed the bottom-right slot strip ([`weapon_slots_line`], e.g.
//!   `[1 RIFLE 30]  2 SMG 18`): the active slot (`LocalPlayer.weapon.id`,
//!   exact id match) is bracketed, each slot is numbered from 1 in slot
//!   order with its trimmed upper-cased weapon name (falling back to the id)
//!   and cached magazine (falling back to the weapon's `mag_size`). On each
//!   weapon change (same trigger as the equip toast, never the first observed
//!   frame) the strip pops its font size from its 14 px base
//!   ([`WEAPON_SLOTS_BASE_FONT_PX`]) up to 18.9 px
//!   ([`WEAPON_SLOTS_POP_SCALE_AMP`]) and settles back to 14 px over
//!   [`WEAPON_SLOTS_POP_S`] on the runtime quadratic eased curves
//!   [`weapon_slots_font_size_eased`] / [`weapon_slots_font_size_for_eased`]
//!   (identical peaks and endpoints, faster initial settle, zero slope as the
//!   timer drains to 0); the legacy linear [`weapon_slots_font_size`] /
//!   [`weapon_slots_font_size_for`] helpers stay unchanged for compatibility
//!   and tests. The pop depth scales per weapon through
//!   [`weapon_slots_pop_weapon_scale`]`(weapon_id)` (sniper 1.25 peak
//!   20.125 px, shotgun 1.15 peak 19.635 px, lmg 1.1 peak 19.39 px, smg
//!   0.85 peak 18.165 px, rifle/unknown/empty 1.0 peak 18.9 px). The
//!   strip's colour
//!   also syncs with the ammo state ([`weapon_slots_color`] /
//!   [`weapon_slots_color_for`]): amber [`AMMO_RELOAD_COLOR`] while
//!   reloading, the red-orange low-ammo pulse at the equipped weapon's
//!   per-weapon rate while alive and not reloading, and the resting
//!   steel-blue [`WEAPON_SLOTS_COLOR`] otherwise (including dead players).
//! - Grapple: the bottom-right grapple status line ([`grapple_hud_line`])
//!   shows `GRAPPLE REJECTED`, `GRAPPLE ATTACHED`, `GRAPPLE CD {s}s`, or
//!   `GRAPPLE READY`; when ready with a valid finite aim anchor
//!   (`LocalPlayer.grapple_aim`) it appends the approximate anchor range in
//!   whole metres (e.g. `GRAPPLE READY 16m`) so players can judge the pull
//!   before firing. Its colour is state-based ([`grapple_line_color`]):
//!   gold when ready ([`GRAPPLE_READY_COLOR`]), cyan while attached
//!   ([`GRAPPLE_ATTACHED_COLOR`]), dim slate on cooldown
//!   ([`GRAPPLE_COOLDOWN_COLOR`]), and a pulsing red-orange rejection
//!   warning between [`GRAPPLE_REJECT_COLOR`] and
//!   [`GRAPPLE_REJECT_PULSE_COLOR`] at [`GRAPPLE_REJECT_PULSE_RAD_PER_S`]
//!   rad/s while rejected. The live HUD uses [`grapple_line_color_at`]:
//!   while ready with no active rejection the line gently breathes between
//!   [`GRAPPLE_READY_COLOR`] (trough) and [`GRAPPLE_READY_PULSE_COLOR`]
//!   (crest) via [`grapple_ready_pulse_color`] at
//!   [`GRAPPLE_READY_PULSE_RAD_PER_S`] rad/s (non-finite `t` rests at the
//!   base gold), while the rejection pulse and the attached/cooldown colours
//!   are unchanged.
//! - Hitmarker: `hitmarker_timer` + last HitConfirm (damage/killed). The
//!   centre `X` turns red-orange on a confirmed kill and white on a body
//!   hit, and its font size pops from the 34 px base
//!   ([`HITMARKER_BASE_FONT_PX`]) up to ~46 px at hit confirm, while the
//!   small subline below it (`ELIMINATED` / `-{damage}`) is tinted gold on
//!   kills ([`HIT_SUB_KILL_COLOR`], matching the kill-feed own-kill tone)
//!   and pale warm gold on damage numbers ([`HIT_SUB_HIT_COLOR`]) via
//!   [`hit_sub_color`]. The subline gets the same weapon-punch size pop from
//!   its 16 px base ([`HIT_SUB_BASE_FONT_PX`]) up to ~22 px at hit confirm
//!   (peak 21.6 px, [`HIT_SUB_POP_SCALE_AMP`]). Both pops scale their
//!   amplitude per weapon via [`crosshair_hit_pop_weapon_scale`] (sniper
//!   1.25, shotgun 1.15, lmg 1.1, smg 0.85, rifle and unknown/empty ids
//!   1.0), and kill confirms boost the pop amplitude by
//!   [`HIT_KILL_POP_BOOST`] = 1.25 (killed hit peaks: rifle X 48.875 px,
//!   sniper 52.59375 px, SMG 46.64375 px; subline rifle 23.0 px, sniper
//!   24.75 px, SMG 21.95 px; bounds X 34.0..=53.3375, subline
//!   16.0..=25.1). The live HUD now settles the hitmarker `X` size, subline
//!   size and flash colour on the eased quadratic helpers
//!   [`hitmarker_font_size_event_eased`], [`hit_sub_font_size_event_eased`]
//!   and [`hitmarker_flash_color_eased`]: `u = (timer /
//!   CROSS_HIT_POP_S).clamp(0, 1)`, with pop and flash scaled by `u^2`, so
//!   the pop starts dropping faster right after hit confirm and settles to
//!   rest with zero slope as the 0.1 s timer drains while the full-timer
//!   peaks stay unchanged. The legacy linear helpers
//!   ([`hitmarker_font_size`], [`hitmarker_font_size_for`],
//!   [`hitmarker_font_size_event`], [`hit_sub_font_size`],
//!   [`hit_sub_font_size_for`], [`hit_sub_font_size_event`],
//!   [`hitmarker_flash_color`]) stay unchanged for compatibility and tests.
//!   Body hits flash from the warm gold crest [`HITMARKER_CREST_RGB`] (1.0,
//!   0.90, 0.50) back to white [`HITMARKER_BASE_RGB`] (1.0, 1.0, 1.0), while
//!   kill confirms flash from the hot bright orange crest
//!   [`HITMARKER_KILL_CREST_RGB`] (1.0, 0.70, 0.32) back to the historical
//!   kill red [`HITMARKER_KILL_BASE_RGB`] (1.0, 0.25, 0.18); non-finite or
//!   non-positive timers return the resting base colours / 34 px / 16 px
//!   sizes, and every channel is bounded between base and crest, opaque and
//!   finite. The dynamic
//!   crosshair ticks also
//!   pop outward on a confirmed hit over the same [`CROSS_HIT_POP_S`] window,
//!   scaled per weapon via [`crosshair_hit_pop_for`] /
//!   [`crosshair_hit_pop_weapon_scale`] (sniper 1.25, shotgun 1.15, lmg 1.1,
//!   smg 0.85, rifle and unknown/empty ids 1.0) so heavy weapons kick the
//!   ticks out further while the SMG's pop stays tighter. A kill confirm now
//!   boosts the tick pop by [`HIT_KILL_POP_BOOST`] (1.25) via
//!   [`crosshair_hit_pop_event`]`(hitmarker_timer, weapon_id, killed)` while
//!   body hits delegate exactly to the unchanged [`crosshair_hit_pop_for`]
//!   (kill peaks: rifle 6.25 px, sniper 7.8125 px, SMG 5.3125 px; max sniper
//!   kill 8.125 px), and the gap clamp uses
//!   [`crosshair_hit_pop_cap_for`]`(weapon_id, killed)` (body cap
//!   `CROSS_HIT_POP_PX * scale`, kill cap 1.25x); non-finite or non-positive
//!   timers still add 0.0 px. The resting gap
//!   itself now scales per weapon via [`crosshair_rest_scale`] /
//!   [`crosshair_gap_for`] (sniper 1.2 = 7.2 px, shotgun 1.15 = 6.9 px,
//!   lmg 1.1 = 6.6 px, smg 0.85 = 5.1 px, rifle and unknown/empty ids
//!   1.0 = 6 px), while the spread terms (move, recoil, muzzle heat,
//!   airtime), reload add, cap and per-weapon hit pop stay unchanged. They also turn
//!   red-orange while the local aim ray intersects a live
//!   remote player's target cylinder (same 0.55 m cylinder and weapon range
//!   as the fire path, occluded by closer world geometry; [`aim_direction`],
//!   [`crosshair_hits_target`]); tick tint precedence is reload dim > hit
//!   (white) / kill (red-orange) flash > enemy-target red-orange > normal
//!   white ([`crosshair_color`]). While the enemy-target tint is live (not
//!   reloading or flashing a hit) the ticks gently breathe between
//!   [`CROSS_TARGET_COLOR`] (trough) and [`CROSS_TARGET_PULSE_COLOR`] (warm
//!   brighter crest) at [`CROSS_TARGET_PULSE_RAD_PER_S`] rad/s via
//!   [`crosshair_target_pulse_color`]`(t)` /
//!   [`crosshair_color_at`]`(reloading, hit, killed, on_enemy, t)`; non-finite
//!   time falls back to [`CROSS_TARGET_COLOR`] and reload/hit/kill/normal
//!   precedence is unchanged.
//! - Compass: `CameraState.yaw` (local camera heading). In a live match,
//!   while the local player is outside the zone and the zone centre lies
//!   within +/-60 degrees of the camera heading, the nearest 15-degree tick
//!   symbol on the strip is replaced by `Z` ([`compass_line_with_zone`]) so
//!   the player can see which way safety lies; non-live states keep the
//!   plain strip. The strip's colour stays resting white ([`COMPASS_COLOR`])
//!   inside the zone or outside a live match and turns to the status line's
//!   red-orange outside-zone warning ([`status_color`]`(true)`) while the
//!   local player is outside the zone in a live match. In that live warning
//!   state the colour breathes per sRGB channel between the red-orange
//!   trough ([`status_color`]`(true)`) and the warmer brighter crest
//!   [`COMPASS_WARN_PULSE_COLOR`] at [`COMPASS_WARN_PULSE_RAD_PER_S`] (6
//!   rad/s, ~1.05 s per cycle) via [`compass_warn_pulse_color`]`(t)` /
//!   [`compass_color_at`]`(outside, live, t)`; resting/inside strips stay
//!   exactly [`COMPASS_COLOR`], and the legacy static [`compass_color`] is
//!   unchanged. Written per frame while the cached strip text stays
//!   unchanged.
//! - Zone bearing hint: in a live match the status line appends a short
//!   camera-relative direction + distance-to-safety hint ([`zone_bearing_hint`],
//!   e.g. `ZONE AHEAD-R 34m` when outside, `ZONE IN` when inside) computed
//!   from `CameraState.yaw`, `LocalPlayer.state.pos`, the zone centre for the
//!   world grid and `LocalPlayer.zone_radius`; non-live states keep the plain
//!   `format_status` text.
//! - Zone/alive: ZoneWarning radius (`LocalPlayer.zone_radius`) + cfg
//!   shrink interval counted from the local Live transition; alive =
//!   snapshot remotes with health > 0 plus self (interest-managed
//!   snapshots may undercount distant players — labelled as observed). The
//!   top-centre status line is pale blue normally and warning red-orange
//!   while outside the zone ([`status_color`]); in a live match with the
//!   timer counting down through its last [`ZONE_TIMER_WARN_S`] seconds
//!   inside the zone it pulses warm amber to bright warning orange
//!   ([`status_color_at`]), unless the outside-zone red already wins. While
//!   the local player is outside a live zone the status line's red warning
//!   now also breathes in sync with the compass strip above it via the pure
//!   guarded [`status_color_live_at`]`(outside, live, zone_remain, t)`
//!   wrapper: `outside && live` returns [`compass_warn_pulse_color`]`(t)`
//!   (pulsing between the `status_color(true)` trough and the
//!   [`COMPASS_WARN_PULSE_COLOR`] crest at [`COMPASS_WARN_PULSE_RAD_PER_S`]
//!   = 6 rad/s, non-finite t falling back to the exact base red-orange,
//!   opaque, bounded, periodic, deterministic), otherwise it delegates to
//!   the unchanged [`status_color_at`]`(outside, live, zone_remain, t)`
//!   (low-zone-timer pulse, pale-blue inside and non-live cases preserved
//!   exactly); `update_hud` writes the status colour through
//!   [`status_color_live_at`] and the legacy helpers are unchanged. After
//!   a radius drop a top-centre `ZONE SHRINKING  |  R{radius}m` banner shows
//!   for [`ZONE_BANNER_S`] seconds, fading over its last [`ZONE_BANNER_FADE_S`]
//!   seconds while gently breathing its alpha between 78% and 100% of that
//!   fade envelope at 6 rad/s ([`zone_banner_pulse_alpha`]). Its tint also
//!   breathes in sync with the same alpha pulse phase from the base colour
//!   to a brighter crest colour via `zone_banner_tint_at(t)` (non-finite
//!   time returns the base tint), composed with the pulse alpha by
//!   `zone_banner_color_at(timer, duration, t)`. Its font size
//!   also pops at shrink start, from the 26 px base
//!   ([`ZONE_BANNER_BASE_FONT_PX`]) up to ~32 px
//!   (peak 31.72 px, [`ZONE_BANNER_POP_SCALE_AMP`]), decaying back to 26 px
//!   over [`ZONE_BANNER_POP_S`] on a quadratic ease via the runtime helper
//!   [`zone_banner_font_size_eased`] (same peak and rest as the legacy
//!   linear [`zone_banner_font_size`], which stays unchanged for
//!   compatibility and tests, but settles faster right after arming with
//!   zero slope at the end of the pop window). The
//!   banner also slides down into place at arm time via the pure guarded
//!   runtime [`zone_banner_slide_px_eased`]`(timer, duration)` helper: at arm
//!   (`timer = duration`) it starts [`ZONE_BANNER_SLIDE_PX`] (10 px) above
//!   its resting position and eases down to 0 over [`ZONE_BANNER_POP_S`]
//!   (0.3 s, settled by timer 2.2 for the base 2.5 s duration) on a quadratic
//!   ease-out (`rest = 1 - t`, offset `10 * rest * rest`; faster initial
//!   settle, zero slope at the end), written to the pooled node's
//!   `UiTransform.translation` y as `-slide` (negative Y = upward because
//!   screen Y grows downward); non-finite timer/duration or non-positive
//!   duration returns 0 px, bounded `0.0..=ZONE_BANNER_SLIDE_PX` (the legacy
//!   linear [`zone_banner_slide_px`] stays unchanged for compatibility and
//!   tests). During the final [`ZONE_BANNER_FADE_S`] seconds of its fade tail
//!   the banner also drifts upward by up to [`ZONE_BANNER_EXIT_PX`] (6 px) via
//!   the pure guarded runtime [`zone_banner_exit_px_eased`] helper (0 while
//!   `timer >= ZONE_BANNER_FADE_S`, cubic smoothstep to 6 px as `timer` falls
//!   to 0 with zero velocity at tail start and expiry, clamping at 6 px for
//!   negative timers; non-finite timer returns 0 px; the legacy linear
//!   [`zone_banner_exit_px`] stays unchanged for compatibility and tests),
//!   composed on `UiTransform.translation` y as `-(slide + exit)` (negative Y
//!   = upward on screen), so fading warnings lift away rather than just
//!   dissolving in place. In sync with that upward exit float and fade,
//!   during the same final `ZONE_BANNER_FADE_S` (0.6 s) fade tail the banner's
//!   font size also recedes by up to [`ZONE_BANNER_EXIT_SHRINK_FRAC`] (10%,
//!   from 26 px down to 23.4 px at expiry) via the pure guarded runtime
//!   [`zone_banner_exit_shrink_scale_eased`]`(timer)` smoothstep multiplier
//!   (the legacy linear [`zone_banner_exit_shrink_scale`] stays unchanged for
//!   compatibility and tests) composed with the runtime eased
//!   [`zone_banner_font_size_eased`] pop (the legacy linear
//!   [`zone_banner_font_size`] stays unchanged for compatibility and tests).
//! - Equip toast: `LocalPlayer.weapon.id`/`.name`; a change in the
//!   observed id (1/2/3 keys, Q previous, or a server-confirmed pickup)
//!   shows `EQUIPPED  {NAME}  ({mag} MAG, {dmg} DMG, {MODE}, {reload:.1}S
//!   RELOAD, {hs:.1}X HEAD)` bottom-centre for
//!   `EQUIP_TOAST_S` seconds, fading over the last `EQUIP_TOAST_FADE_S`
//!   while gently breathing its alpha between 78% and 100% of that fade
//!   envelope ([`equip_toast_pulse_alpha`]). The pulse rate is scaled per
//!   weapon via [`equip_toast_pulse_rate_scale`]`(weapon_id)` (sniper 0.8,
//!   shotgun 0.85, lmg 0.9, smg 1.3, rifle/unknown/empty 1.0) and
//!   [`equip_toast_pulse_rate_for`]`(weapon_id)` =
//!   `EQUIP_TOAST_PULSE_RAD_PER_S * scale` (rifle 6.0 rad/s; sniper 4.8,
//!   shotgun 5.1, lmg 5.4, smg 7.8 rad/s), applied by
//!   [`equip_toast_pulse_alpha_for`]`(timer, duration, t, weapon_id)`. Its
//!   tint also breathes in sync with the same per-weapon pulse phase from the
//!   weapon's base tracer tint toward white by [`EQUIP_TOAST_TINT_CREST_PULL`]
//!   (0.35) via [`equip_toast_tint_at`]`(weapon_id, t)` (non-finite time ->
//!   base tint), composed with the guarded alpha by
//!   [`equip_toast_color_at`]`(weapon_id, alpha, t)`. Its font size also
//!   pops at arm time, from the 20 px base ([`EQUIP_TOAST_BASE_FONT_PX`])
//!   up toward a per-weapon peak and settles back to 20 px over
//!   [`EQUIP_TOAST_POP_S`] on a quadratic ease via the runtime helper
//!   [`equip_toast_font_size_for_eased`]`(timer, duration, weapon_id)`
//!   (which delegates to [`equip_toast_font_size_eased`] for
//!   rifle/unknown/empty ids): same arm/rest values as the legacy linear
//!   [`equip_toast_font_size_for`] / [`equip_toast_font_size`] helpers
//!   (kept unchanged for compatibility and tests) but faster initial
//!   settle and zero slope at the end of the pop window. The pop depth
//!   scales per weapon via
//!   [`equip_toast_pop_weapon_scale`]`(weapon_id)` (sniper 1.25 peak 25.0 px,
//!   shotgun 1.15 peak 24.6 px, lmg 1.1 peak 24.4 px, smg 0.85 peak
//!   23.4 px, rifle/unknown/empty 1.0 peak 24.0 px at factor 1.2,
//!   [`EQUIP_TOAST_POP_SCALE_AMP`]).
//!   The toast also slides up into place at arm time via the pure guarded
//!   runtime [`equip_toast_slide_px_eased`]`(timer, duration)` helper (a
//!   quadratic ease-out): at arm (`timer = duration`) it starts
//!   [`EQUIP_TOAST_SLIDE_PX`] (12 px) below its resting position and eases
//!   out to 0 over [`EQUIP_TOAST_POP_S`] (0.25 s, settled by timer 1.55 for
//!   the base duration, faster initial settle and zero slope at the end,
//!   6.75 / 3.0 / 0.75 px at 25 / 50 / 75% of the window vs the legacy
//!   linear 9.0 / 6.0 / 3.0 px), written to the pooled node's
//!   `UiTransform.translation` y as `+slide` (positive Y = downward because
//!   screen Y grows downward); non-finite or settled timers/durations return
//!   0 px, bounded `0.0..=EQUIP_TOAST_SLIDE_PX`. The legacy linear
//!   [`equip_toast_slide_px`] helper stays unchanged for compatibility and
//!   tests. During the final `EQUIP_TOAST_FADE_S` seconds of its fade tail
//!   the toast also drifts upward by up to [`EQUIP_TOAST_EXIT_PX`] (6 px)
//!   via the pure guarded [`equip_toast_exit_px_eased`] helper (a cubic
//!   smoothstep with zero velocity at the start and expiry of the tail: 0
//!   while `timer >= EQUIP_TOAST_FADE_S`, easing to 6 px as `timer` falls to
//!   0 and clamping at 6 px for negative timers; non-finite timer -> 0.0),
//!   subtracted from the slide offset on `UiTransform.translation` y as
//!   `slide - exit` (negative Y = upward), so fading labels lift away rather
//!   than just dissolving in place. The legacy linear [`equip_toast_exit_px`]
//!   stays unchanged for compatibility and tests. In sync with that upward
//!   exit float and fade, during the same final `EQUIP_TOAST_FADE_S` (0.5 s)
//!   fade tail the toast's font size also recedes by up to
//!   [`EQUIP_TOAST_EXIT_SHRINK_FRAC`] (10%, from 20 px down to 18 px) on a
//!   cubic smoothstep via the pure guarded runtime
//!   [`equip_toast_exit_shrink_scale_eased`]`(timer)` multiplier composed
//!   with the runtime eased per-weapon [`equip_toast_font_size_for_eased`]
//!   pop (the legacy linear [`equip_toast_exit_shrink_scale`] and
//!   [`equip_toast_font_size_for`] stay unchanged for compatibility and
//!   tests).
//!   The mag/total-damage suffix matches the floor-loot pickup prompt's
//!   stats ([`equip_toast_stats_line`]), and the stats suffix also matches
//!   the pickup prompt's fire mode, reload time and headshot multiplier
//!   (upper-cased `AUTO`/`SEMI` via [`equip_toast_mode_label`],
//!   `{reload:.1}S RELOAD` from the sanitised [`equip_toast_reload_s`], and
//!   `{hs:.1}X HEAD` from [`equip_toast_headshot_mult`], which shares the
//!   pickup prompt's rounding and guards). Its colour is the equipped
//!   weapon's tracer base tint ([`equip_toast_color`] over
//!   `crate::game::tracer_tint`), so the pickup confirmation matches the
//!   weapon's tracer/muzzle-light palette instead of a fixed warm gold.
//! - Countdown: the big gold centre number (lobby state 1 only) counts down
//!   3 -> 2 -> 1 via [`countdown_num`] and pops its font size on every tick
//!   change: from the 92 px base ([`COUNTDOWN_BASE_FONT_PX`]) up to ~112 px
//!   (peak 112.24 px, [`COUNTDOWN_POP_SCALE_AMP`]), settling back to 92 px
//!   over [`COUNTDOWN_POP_S`]. The live HUD now settles both the tick-punch
//!   size pop and colour flash on eased quadratic curves
//!   ([`countdown_font_size_eased`] / [`countdown_color_eased`]):
//!   `t = (pop_timer / COUNTDOWN_POP_S).clamp(0, 1)`, `s = t^2`, so the pop
//!   drops faster right after the displayed tick changes and settles with
//!   zero slope as the timer runs out, while the full-timer peaks stay
//!   unchanged (112.24 px; at half timer 97.06 px). Its colour also flashes
//!   in sync on every tick change, from the resting gold
//!   [`COUNTDOWN_BASE_RGB`] (`[0.95, 0.85, 0.40]`) to the brighter warm-white
//!   crest [`COUNTDOWN_POP_CREST_RGB`] (`[1.0, 0.97, 0.72]`) at the tick,
//!   easing back to resting gold over the same [`COUNTDOWN_POP_S`] window
//!   via [`countdown_color_eased`]`(pop_timer)` (non-finite or non-positive
//!   timers return the resting gold; opaque and bounded between base and
//!   crest). The legacy linear [`countdown_font_size`] / [`countdown_color`]
//!   curves stay unchanged for compatibility and tests.
//! - Death screen: the pooled centre `YOU DIED` text (`DeathText`, death red
//!   [`DEATH_TEXT_RGB`]) is hidden while alive and fades its alpha linearly
//!   from 0 to 1 over the first [`DEATH_FADE_S`] (0.45 s) after local death
//!   ([`death_fade_alpha`] / [`death_color`]), then stays fully opaque;
//!   the death text also pops its font size at death from the 28 px base
//!   ([`DEATH_BASE_FONT_PX`]) up to 35 px ([`DEATH_POP_SCALE_AMP`] = 0.25),
//!   settling back to 28 px over [`DEATH_POP_S`] (0.45 s) via the pure
//!   guarded eased-quadratic [`death_font_size_eased`]`(elapsed)` helper
//!   (`s = t * t` with `t` ramping linearly to the settled size, peaking at
//!   death and easing out to zero slope at the end of the pop window); the
//!   text also slides up into place as it fades in via the pure guarded
//!   [`death_slide_px_eased`]`(elapsed)` helper: at death (`elapsed <= 0`) it
//!   starts [`DEATH_SLIDE_PX`] (10 px) below its resting position and settles
//!   quadratically up to 0 over [`DEATH_POP_S`] (0.45 s), written to the
//!   pooled node's `UiTransform.translation` y as `+slide` (positive Y =
//!   downward because screen Y grows downward); non-finite elapsed returns
//!   0 px, bounded `0.0..=DEATH_SLIDE_PX`, resting at 0 afterwards. The
//!   legacy linear [`death_font_size`] / [`death_slide_px`] helpers stay
//!   unchanged for compatibility and tests. Fade alpha/colour helpers are
//!   unchanged;
//!   `HudState.death_fade_timer` tracks dead-time and resets when alive.
//!   After (and during) the fade-in the label's colour is refreshed every
//!   frame via the pure guarded [`death_text_color_at`]`(elapsed, t)` helper:
//!   `s = 0.5 + 0.5 * sin(t * DEATH_TEXT_BREATH_RAD_PER_S)` (0 trough, 1
//!   crest; 3.2 rad/s, ~1.96 s cycle), each sRGB channel of
//!   `death_color(elapsed)` is pulled toward [`DEATH_TEXT_TINT_CREST_RGB`]
//!   (hot orange-red `[1.0, 0.52, 0.42]`) by `DEATH_TEXT_BREATH_PULL * s`
//!   (0.35 at crest), and the fade-envelope alpha is multiplied by
//!   `DEATH_TEXT_BREATH_MIN_ALPHA + (1.0 - DEATH_TEXT_BREATH_MIN_ALPHA) * s`
//!   (84%..100% of the fade alpha); non-finite `elapsed` or `t` returns the
//!   unchanged `death_color(elapsed)` exactly; bounded between base and crest
//!   per channel, alpha in 0..=fade alpha, periodic and deterministic. In sync
//!   with that pulse the label's `UiTransform.scale` also breathes via the
//!   pure guarded [`death_text_breath_scale`]`(t)` helper:
//!   `1.0 + DEATH_TEXT_BREATH_SCALE_AMP * sin(t * DEATH_TEXT_BREATH_RAD_PER_S)`
//!   (`DEATH_TEXT_BREATH_SCALE_AMP = 0.02`, oscillating 0.98..=1.02, crest-
//!   aligned with the warm tint and full fade alpha); non-finite `t` returns
//!   1.0 exactly; positive, finite, bounded and deterministic, periodic with
//!   `TAU / 3.2` (~1.96 s), written to `UiTransform.scale` only when changed;
//!   translation slide, font pop/visibility/alive reset unchanged.
//! - Fight banner: when the lobby countdown ends (lobby state 1 -> 2 via
//!   [`match_started`]) a large gold `FIGHT!` label appears at the old
//!   countdown spot for [`FIGHT_BANNER_S`] seconds, fading out over its
//!   last [`FIGHT_BANNER_FADE_S`] seconds while gently breathing its alpha
//!   over that fade envelope ([`fight_banner_pulse_alpha`]); its tint also
//!   breathes in sync with the same alpha pulse phase from the base colour
//!   to a brighter crest colour via `fight_banner_tint_at(t)` (non-finite
//!   time returns the base tint), composed with the pulse alpha by
//!   `fight_banner_color_at(timer, duration, t)`, and pops its
//!   font size at match start from 84 px ([`FIGHT_BANNER_BASE_FONT_PX`]) up
//!   to ~105 px ([`FIGHT_BANNER_POP_SCALE_AMP`]), decaying along a quadratic
//!   ease back to 84 px over [`FIGHT_BANNER_POP_S`] via
//!   [`fight_banner_font_size_eased`] (faster initial settle, zero slope at
//!   the end of the pop window), while the legacy linear
//!   [`fight_banner_font_size`] helper stays unchanged for compatibility and
//!   tests. The
//!   banner also rises into place at arm time via the pure guarded
//!   [`fight_banner_slide_px`]`(timer, duration)` helper: at arm
//!   (`timer = duration`) it starts [`FIGHT_BANNER_SLIDE_PX`] (14 px) below
//!   its resting position and slides linearly up to 0 over
//!   [`FIGHT_BANNER_POP_S`] (0.3 s, settled by timer 0.6 for the base 0.9 s
//!   duration), written to the pooled node's `UiTransform.translation` y as
//!   `+slide` (positive Y = downward because screen Y grows downward);
//!   non-finite timer/duration or non-positive duration returns 0 px, bounded
//!   `0.0..=FIGHT_BANNER_SLIDE_PX`. During the final [`FIGHT_BANNER_FADE_S`]
//!   seconds of its fade tail the banner also drifts upward by up to
//!   [`FIGHT_BANNER_EXIT_PX`] (6 px) via the pure guarded
//!   [`fight_banner_exit_px`] helper (0 while `timer >= FIGHT_BANNER_FADE_S`,
//!   linear to 6 px as `timer` falls to 0, clamping at 6 px for negative
//!   timers; non-finite timer -> 0.0), composed on `UiTransform.translation`
//!   y as `slide - exit` (negative Y = upward on screen), so the fading
//!   banner lifts away rather than just dissolving in place. In sync with
//!   that upward exit float and fade, during the same final
//!   `FIGHT_BANNER_FADE_S` (0.35 s) fade tail the banner's font size also
//!   recedes linearly by up to [`FIGHT_BANNER_EXIT_SHRINK_FRAC`] (10%, from
//!   84 px down to 75.6 px at expiry) via the pure guarded
//!   [`fight_banner_exit_shrink_scale`]`(timer)` multiplier composed with the
//!   eased [`fight_banner_font_size_eased`] pop.
//! - Kill feed: own HitConfirm kills + remote snapshot health -> 0
//!   transitions (protocol carries no killer/victim ids for others) + local
//!   server-accepted floor-loot pickups (`LocalPlayer.pickup_notice`).
//!   Drawn as [`FEED_MAX`] pooled row nodes (`FeedRow`), newest at the top,
//!   each colour-coded by [`FeedKind`] via [`feed_color`] (own kills gold,
//!   remote eliminations muted red, local pickups cyan). Own-kill rows name
//!   the equipped weapon via [`own_kill_feed_line`] (`You > {WEAPON} > kill
//!   confirmed`, falling back to `You > kill confirmed` for an empty or
//!   whitespace-only weapon name), and rows are faded in briefly
//!   over its first [`FEED_FADE_IN_S`] seconds via [`feed_fade_in_alpha`]
//!   and faded out over its final [`FEED_FADE_S`] seconds via
//!   [`feed_fade_alpha`] / [`feed_row_color`]. Each arriving row also pops
//!   its font size from a 14 px base ([`FEED_BASE_FONT_PX`]) up to ~17 px
//!   at arrival ([`FEED_POP_SCALE_AMP`]), settling back to 14 px over
//!   [`FEED_POP_S`] seconds along the quadratic ease of the runtime
//!   [`feed_font_size_eased`] helper (the legacy linear [`feed_font_size`]
//!   curve stays for compatibility and tests). Each arriving row
//!   also slides in horizontally from [`FEED_SLIDE_PX`] (12 px) left of
//!   its resting spot to 0 over its first [`FEED_FADE_IN_S`] (0.15 s)
//!   seconds via the pure guarded [`feed_slide_px`] helper (non-finite age
//!   -> 0, settled/older ages -> 0, negative ages clamp at the full 12 px
//!   offset, bounded `0.0..=FEED_SLIDE_PX`, non-increasing with age),
//!   written to the row's `UiTransform.translation` x as `-slide` (negative
//!   X = left because screen X grows rightward) only when changed, in sync
//!   with the fade-in alpha. During the row's final [`FEED_FADE_S`] (1.0 s)
//!   fade-out tail (ages `FEED_TTL_S - FEED_FADE_S` = 5.0 s to
//!   [`FEED_TTL_S`] = 6.0 s) it also slides an extra [`FEED_EXIT_PX`]
//!   (8 px) further left via the pure guarded [`feed_exit_px`] helper (0.0
//!   until age 5.0 s, ramping linearly to 8 px at age 6.0 s and clamping at
//!   8 px for older ages; non-finite age -> 0; bounded `0.0..=8` px,
//!   non-decreasing with age), written as `-(slide + exit)` on
//!   `UiTransform.translation` x in sync with the fade-out alpha. In sync
//!   with that fade tail and extra left exit slide, fading rows also recede
//!   their font size linearly by up to [`FEED_EXIT_SHRINK_FRAC`] (8%, 14 px
//!   -> 12.88 px at age 6.0 s) via the pure guarded
//!   [`feed_exit_shrink_scale`] multiplier composed with the eased
//!   [`feed_font_size_eased`] arrival pop (legacy linear [`feed_font_size`]
//!   kept for compatibility and tests), while the fade-in slide and
//!   fade-out alpha stay unchanged.
//! - Token: balance is NOT in the protocol (server wallet only); shows
//!   the last server-revealed balance parsed from a failed-purchase
//!   ShopResult reason, else "—". Kills beside it are real.
//! - Cursor-unlocked resume hint: pressing Esc in a live match unlocks the
//!   cursor (`CameraState.locked == false`) and the next left click relocks
//!   it; one pre-spawned pooled root text node ([`ResumeHint`], hidden by
//!   default) shows `CLICK TO CAPTURE MOUSE` only while a live match is
//!   running, the local player is alive, the cursor is unlocked, and neither
//!   a menu screen nor the F10 HUD toggle is hiding the HUD
//!   ([`resume_hint_visible`]). While visible its warm amber
//!   [`RESUME_HINT_RGB`] colour breathes gently in alpha between
//!   [`RESUME_HINT_PULSE_MIN_ALPHA`] and full opacity at
//!   [`RESUME_HINT_PULSE_RATE`] rad/s via [`resume_hint_alpha`] /
//!   [`resume_hint_color`].
//! - Reload progress bar under the crosshair: one pre-spawned pooled bar
//!   (dark translucent backdrop root [`ReloadBarRoot`] + warm amber fill
//!   child [`ReloadBarFill`], [`RELOAD_BAR_COLOR`]) shown only in a live
//!   match while the local player is alive and actively reloading with a
//!   valid finite positive `reload_s`, and hidden behind menus, the F10
//!   HUD toggle, death or an idle weapon ([`reload_bar_visible`]). Driven
//!   every frame by `update_reload_bar`, whose fill width is
//!   [`reload_progress`] * 100% (`1 - reloading / reload_s` clamped to
//!   `0..=1`) and whose fill colour lerps from warm amber
//!   [`RELOAD_BAR_COLOR`] toward bright pale gold [`RELOAD_BAR_DONE_COLOR`]
//!   via [`reload_bar_fill_color`] as the reload nears completion. While the
//!   reload bar is visible the fill's RGB also gently breathes via the pure
//!   guarded [`reload_bar_breath_scale`] helper (`s = 0.5 + 0.5 * sin(t *
//!   RELOAD_BAR_BREATH_RAD_PER_S)`, scale `1.0 - RELOAD_BAR_BREATH_AMP * (1.0
//!   - s)` -> 0.90x at the pulse trough and 1.0x at the crest, non-finite time
//!   -> 1.0), applied per RGB channel by [`reload_bar_live_color`] (alpha
//!   preserved, base [`reload_bar_fill_color`] unchanged) and wired into
//!   `update_reload_bar`'s non-flash branch, so the bar shimmers softly while
//!   the reload runs and the completion-flash colour branch stays untouched.
//!   When a visible reload finishes, the bar flashes full in
//!   [`RELOAD_BAR_DONE_COLOR`] for a per-weapon flash window
//!   ([`reload_flash_duration_scale`] / [`reload_flash_duration_for`]) and
//!   its alpha fades linearly to zero ([`reload_completed_edge`],
//!   [`reload_flash_alpha_for`], [`reload_flash_color_for`]). The base
//!   [`RELOAD_COMPLETE_FLASH_S`] window (0.18 s) applies to rifle and
//!   unknown/empty weapon ids; sniper 0.225 s, shotgun 0.207 s, lmg
//!   0.198 s, smg 0.153 s. The big bottom-right ammo counter ([`AmmoText`])
//!   pops its font size in sync with that flash: the runtime helper
//!   [`ammo_font_size_for_eased`] (base [`ammo_font_size_eased`]) drives it
//!   from 49.56 px ([`AMMO_BASE_FONT_PX`] * (1 +
//!   [`AMMO_RELOAD_POP_SCALE_AMP`])) at the completion frame back down to the
//!   42 px resting size over the same per-weapon flash window on a quadratic
//!   ease (`s = t * t`, faster initial settle and zero slope as the timer
//!   drains to 0). The legacy linear helpers [`ammo_font_size_for`] /
//!   [`ammo_font_size`] remain unchanged for compatibility and tests.
//!   The bottom-right ammo
//!   panel's reload fill bar ([`ammo_bar_progress`] / [`ammo_bar_color`])
//!   shares [`reload_progress`] and [`reload_bar_fill_color`] while
//!   actively reloading, so it heats in sync from warm amber toward bright
//!   pale gold; when not reloading (or during an invalid reload duration)
//!   it falls back to the magazine fraction, where low ammo while alive
//!   pulses in sync with the big ammo counter (same per-weapon phase/rate
//!   from [`low_ammo_pulse_rate_for`], base [`AMMO_PULSE_RAD_PER_S`];
//!   rifle 7.0 rad/s, sniper 5.6, shotgun 5.95, lmg 6.3, smg 9.1 rad/s,
//!   [`AMMO_BAR_LOW_COLOR`] to [`AMMO_BAR_LOW_PULSE_COLOR`] via
//!   [`ammo_bar_low_color_for`]) and otherwise sits at the idle grey-blue.
//! - Damage direction indicator: intentionally absent. `HitConfirm`
//!   is outbound-only {seq, damage, killed, ammo_left} — no attacker
//!   or direction — and inbound damage has no event (Ack health delta
//!   only), so a direction arrow would be invented data.
//! - Remote-player nameplates: `RemotePlayers.health` (id + 0..=100 health)
//!   and `RemotePlayers.buffers` sampled at the same
//!   `net.server_now_estimate()` / `INTERP_DELAY_S` as `update_remotes`,
//!   anchored 2.2 m above the interpolated feet and projected through the
//!   `WorldCamera` (in Bevy 0.20 `Camera::world_to_viewport` already
//!   returns logical viewport pixels, matching UI `Node` units); hidden
//!   when a world voxel blocks the camera-to-anchor ray
//!   ([`nameplate_line_blocked`]); shown only during a live match
//!   (`lobby_state == 2`) while the local player is alive
//!   ([`nameplate_live_visible`]).

use bevy::prelude::*;
use bevy::ui::FocusPolicy;
use bevy::window::PrimaryWindow;
use shared::movement::GrapplePhase;
use shared::world::WorldQuery;
use std::collections::{HashMap, VecDeque};

use crate::game::{
    CameraState, INTERP_DELAY_S, KeyBindings, LocalPlayer, LocalWorld, NetClient, RemotePlayers,
    ViewmodelCamera, WorldCamera,
};

/// Server countdown length: 180 ticks at 60 Hz (server `COUNTDOWN_TICKS`).
/// `LobbyUpdate` carries no ticks-remaining field, so the big countdown
/// numbers count down locally from the state-1 broadcast and end when
/// `MatchStart`/state 2 arrives.
const COUNTDOWN_S: f32 = 3.0;
/// Resting font size (px) of the big gold centre countdown number
/// ([`CountdownText`]), matching its spawn size. The number pops above this
/// on each tick change and settles back down to it over [`COUNTDOWN_POP_S`]
/// via [`countdown_font_size_eased`].
pub const COUNTDOWN_BASE_FONT_PX: f32 = 92.0;
/// Fractional extra font size applied to the big centre countdown number
/// right when the displayed tick changes (peak = `COUNTDOWN_BASE_FONT_PX *
/// (1 + 0.22)` = 112.24 px), easing back to 0 over [`COUNTDOWN_POP_S`] on
/// the quadratic curve ([`countdown_font_size_eased`]).
pub const COUNTDOWN_POP_SCALE_AMP: f32 = 0.22;
/// Countdown tick pop window (seconds): the font-size pop and colour flash
/// ease from their peaks back to rest over this window, ending well before
/// the next one-second tick ([`countdown_font_size_eased`]).
pub const COUNTDOWN_POP_S: f32 = 0.25;
/// Resting sRGB colour of the big centre countdown number (warm gold,
/// matching the historical spawn colour); also the trough of the tick colour
/// flash via [`countdown_color_eased`].
pub const COUNTDOWN_BASE_RGB: [f32; 3] = [0.95, 0.85, 0.40];
/// sRGB colour of the big centre countdown number at full tick-pop strength:
/// a brighter warm-white gold crest interpolated from [`COUNTDOWN_BASE_RGB`]
/// by [`countdown_color_eased`] as the displayed tick changes.
pub const COUNTDOWN_POP_CREST_RGB: [f32; 3] = [1.0, 0.97, 0.72];
const GHOST_DELAY_S: f32 = 0.6;
const GHOST_DRAIN_PER_S: f32 = 0.35;
const FEED_MAX: usize = 5;
const FEED_TTL_S: f32 = 6.0;
/// Kill-feed fade-out window (seconds): each pooled row stays fully opaque
/// until `FEED_TTL_S - FEED_FADE_S`, then its alpha falls linearly to 0 at
/// `FEED_TTL_S` (when the entry is popped).
pub const FEED_FADE_S: f32 = 1.0;
/// Kill-feed intro fade-in window (seconds): a newly pushed row eases in
/// linearly from alpha 0 at age 0 to alpha 1 at `FEED_FADE_IN_S`, then stays
/// opaque until the final [`FEED_FADE_S`] fade-out.
pub const FEED_FADE_IN_S: f32 = 0.15;
/// Horizontal slide-in distance (HUD px) of a newly arriving kill-feed row:
/// right at arrival the row sits this far left of its resting position and
/// slides linearly right to rest over [`FEED_FADE_IN_S`] via
/// [`feed_slide_px`], in sync with the fade-in alpha.
pub const FEED_SLIDE_PX: f32 = 12.0;
/// Horizontal fade-tail slide-out distance (HUD px) of a kill-feed row: while
/// the row fades out over its final [`FEED_FADE_S`], it also drifts this many
/// pixels further left of rest via [`feed_exit_px`], so older rows exit left
/// as they vanish.
pub const FEED_EXIT_PX: f32 = 8.0;
/// Fractional font-size recede of kill-feed rows during their final fade-out
/// tail: as a row fades and slides out over [`FEED_FADE_S`] its font size also
/// shrinks linearly by up to this fraction (8%, 14 px -> 12.88 px at age
/// [`FEED_TTL_S`]) via [`feed_exit_shrink_scale`], softening the exit.
pub const FEED_EXIT_SHRINK_FRAC: f32 = 0.08;
/// Resting font size (px) of every pooled kill-feed row.
pub const FEED_BASE_FONT_PX: f32 = 14.0;
/// Relative font-size boost applied to a kill-feed row at arrival: the peak
/// size is `FEED_BASE_FONT_PX * (1 + FEED_POP_SCALE_AMP)` = 16.8 px. Both the
/// runtime eased [`feed_font_size_eased`] curve and the legacy linear
/// [`feed_font_size`] helper share this peak, but the eased curve decays
/// quadratically.
pub const FEED_POP_SCALE_AMP: f32 = 0.2;
/// Kill-feed arrival font-size pop window (seconds of entry age): rows settle
/// from their peak back to [`FEED_BASE_FONT_PX`] over this window. Runtime
/// `update_hud` uses the quadratic ease [`feed_font_size_eased`] (faster
/// initial settle, zero slope at the end), while the legacy linear
/// [`feed_font_size`] helper decays linearly over the same window for
/// compatibility and tests.
pub const FEED_POP_S: f32 = 0.2;
/// Health fraction strictly below which the HUD shows its low-health
/// vignette/colour warning. Public so `game.rs` can pin its low-health audio
/// cue threshold (`LOW_HEALTH_FRAC`) to the same value.
pub const LOW_HP_FRAC: f32 = 0.30;
/// Zone shrink warning banner: total lifetime (seconds) after a
/// `ZoneWarning` step drops the local radius.
pub const ZONE_BANNER_S: f32 = 2.5;
/// Length of the banner's fade-out tail (seconds): full opacity while the
/// timer is at or above this, then linear fade to 0 at timer 0. During this
/// tail the runtime also drives the cubic smoothstep exit-float
/// [`zone_banner_exit_px_eased`] and exit-shrink
/// [`zone_banner_exit_shrink_scale_eased`] curves (zero velocity at tail start
/// and expiry), while the legacy linear [`zone_banner_exit_px`] /
/// [`zone_banner_exit_shrink_scale`] helpers stay unchanged for compatibility
/// and tests.
pub const ZONE_BANNER_FADE_S: f32 = 0.6;
/// Minimum radius decrease (metres) that counts as a shrink step; smaller
/// changes (noise, float rounding) and rises/resets are ignored.
pub const ZONE_BANNER_DROP_M: f32 = 0.5;
/// Minimum alpha factor of the zone-banner breathing envelope: while the
/// banner is active its alpha oscillates between this fraction and 100% of
/// the [`zone_banner_alpha`] fade envelope.
pub const ZONE_BANNER_PULSE_MIN: f32 = 0.78;
/// Angular rate (radians per second) of the zone-banner breathing pulse.
pub const ZONE_BANNER_PULSE_RAD_PER_S: f32 = 6.0;
/// Resting font size (px) of the zone shrink warning banner; the spawn size
/// and the floor the start-size pop decays back to. Shared by the runtime
/// eased [`zone_banner_font_size_eased`] pop and the legacy linear
/// [`zone_banner_font_size`] helper (kept unchanged for compatibility and
/// tests).
pub const ZONE_BANNER_BASE_FONT_PX: f32 = 26.0;
/// Fractional start-size pop applied to [`ZONE_BANNER_BASE_FONT_PX`] right
/// when the shrink banner arms: peak = 26 px * 1.22 = 31.72 px. The runtime
/// eased [`zone_banner_font_size_eased`] curve decays quadratically to 26 px,
/// while the legacy linear [`zone_banner_font_size`] helper (kept unchanged
/// for compatibility and tests) decays linearly over the same window.
pub const ZONE_BANNER_POP_SCALE_AMP: f32 = 0.22;
/// Length of the zone-banner start font-size pop (seconds of banner age):
/// the size settles from its peak to the base over this window. Runtime
/// `update_hud` uses the quadratic ease [`zone_banner_font_size_eased`]
/// (faster initial settle, zero slope at the end), while the legacy linear
/// [`zone_banner_font_size`] helper (kept unchanged for compatibility and
/// tests) decays linearly over the same window.
pub const ZONE_BANNER_POP_S: f32 = 0.3;
/// Vertical settle-slide distance (HUD px) of the zone-shrink warning
/// banner: right when it arms the text sits this far above its resting
/// position and eases down to rest over [`ZONE_BANNER_POP_S`] via the runtime
/// quadratic ease-out [`zone_banner_slide_px_eased`] (faster initial settle,
/// zero slope at the end), in sync with the arm-time font-size pop; the
/// legacy linear [`zone_banner_slide_px`] helper stays unchanged for
/// compatibility and tests.
pub const ZONE_BANNER_SLIDE_PX: f32 = 10.0;
/// Upward exit-float distance (HUD px) of the zone shrink warning banner
/// during its fade-out tail: while the banner fades over its last
/// [`ZONE_BANNER_FADE_S`] seconds it also drifts up by up to this many
/// pixels via the runtime cubic smoothstep [`zone_banner_exit_px_eased`]
/// curve, so fading warnings lift away rather than just dissolving in place;
/// the legacy linear [`zone_banner_exit_px`] helper stays unchanged for
/// compatibility and tests.
pub const ZONE_BANNER_EXIT_PX: f32 = 6.0;
/// Fractional font-size recede of the zone shrink warning banner during its
/// final fade-out tail: as the banner fades over [`ZONE_BANNER_FADE_S`] its
/// font size also shrinks by up to this fraction (10%, 26 px -> 23.4 px) via
/// the runtime cubic smoothstep [`zone_banner_exit_shrink_scale_eased`]
/// curve, so it recedes softly as it lifts away; the legacy linear
/// [`zone_banner_exit_shrink_scale`] helper stays unchanged for compatibility
/// and tests.
pub const ZONE_BANNER_EXIT_SHRINK_FRAC: f32 = 0.10;
/// Base (trough) sRGB tint of the zone shrink warning banner: warm orange,
/// identical to the previous inline colour. Interpolated toward
/// [`ZONE_BANNER_TINT_CREST_RGB`] by [`zone_banner_tint_at`].
pub const ZONE_BANNER_RGB: [f32; 3] = [1.0, 0.55, 0.22];
/// Crest sRGB tint of the zone shrink warning banner at the top of its
/// breathing pulse: a brighter pale-orange glow, interpolated from
/// [`ZONE_BANNER_RGB`] (trough) by [`zone_banner_tint_at`].
pub const ZONE_BANNER_TINT_CREST_RGB: [f32; 3] = [1.0, 0.76, 0.5];
/// Weapon equip toast: total lifetime (seconds) of the bottom-centre
/// "EQUIPPED  {WEAPON}" label after the equipped weapon id changes.
pub const EQUIP_TOAST_S: f32 = 1.8;
/// Length of the equip toast's fade-out tail (seconds): full opacity while
/// the timer is at or above this, then linear fade to 0 at timer 0.
pub const EQUIP_TOAST_FADE_S: f32 = 0.5;
/// Minimum alpha factor of the equip-toast breathing envelope: while the
/// toast is active its alpha oscillates between this fraction and 100% of
/// the [`equip_toast_alpha`] fade envelope.
pub const EQUIP_TOAST_PULSE_MIN: f32 = 0.78;
/// Base angular rate (radians per second) of the equip-toast breathing pulse;
/// scaled per weapon by [`equip_toast_pulse_rate_scale`] /
/// [`equip_toast_pulse_rate_for`].
pub const EQUIP_TOAST_PULSE_RAD_PER_S: f32 = 6.0;
/// Fractional pull of each equip-toast channel toward white at the crest of
/// its breathing pulse: the tint lightens by 35% toward `[1.0, 1.0, 1.0]` in
/// sync with the weapon's per-weapon [`equip_toast_pulse_rate_for`] via
/// [`equip_toast_tint_at`].
pub const EQUIP_TOAST_TINT_CREST_PULL: f32 = 0.35;
/// Resting font size (px) of the weapon equip toast; the spawn size and the
/// floor the start-size pop decays back to. The start-size pop amplitude is
/// scaled per weapon by [`equip_toast_pop_weapon_scale`] through the runtime
/// eased [`equip_toast_font_size_for_eased`] and the legacy linear
/// [`equip_toast_font_size_for`] (kept unchanged for compatibility and
/// tests), so this stays the base for every weapon.
pub const EQUIP_TOAST_BASE_FONT_PX: f32 = 20.0;
/// Fractional start-size pop applied to [`EQUIP_TOAST_BASE_FONT_PX`] right
/// when the equip toast arms: base peak = 20 px * 1.2 = 24.0 px. The runtime
/// eased [`equip_toast_font_size_for_eased`] curve decays quadratically to
/// 20 px, while the legacy linear [`equip_toast_font_size_for`] helper (kept
/// unchanged for compatibility and tests) decays linearly. The 0.2 amplitude
/// (24 px peak) is scaled per weapon by [`equip_toast_pop_weapon_scale`]
/// (sniper peak 25.0 px, shotgun 24.6 px, lmg 24.4 px, smg 23.4 px,
/// rifle/unknown/empty 24.0 px).
pub const EQUIP_TOAST_POP_SCALE_AMP: f32 = 0.2;
/// Length of the equip-toast start font-size pop (seconds of toast age):
/// the size settles from its peak to the base over this window. Runtime
/// `update_hud` uses the quadratic ease [`equip_toast_font_size_for_eased`]
/// (faster initial settle, zero slope at the end), while the legacy linear
/// [`equip_toast_font_size_for`] helper (kept unchanged for compatibility
/// and tests) decays linearly over the same window.
pub const EQUIP_TOAST_POP_S: f32 = 0.25;
/// Vertical settle-slide distance (HUD px) of the equip toast: right when it
/// arms the text sits this far below its resting position and slides up to
/// rest over [`EQUIP_TOAST_POP_S`] on a quadratic ease-out via the runtime
/// [`equip_toast_slide_px_eased`] helper (faster initial settle, zero slope
/// at the end), in sync with the arm-time font-size pop. The legacy linear
/// [`equip_toast_slide_px`] stays unchanged for compatibility and tests.
pub const EQUIP_TOAST_SLIDE_PX: f32 = 12.0;
/// Upward exit-float distance (HUD px) of the equip toast during its
/// fade-out tail: while the toast fades over its last
/// [`EQUIP_TOAST_FADE_S`] seconds it also drifts up by up to this many
/// pixels on a cubic smoothstep via the runtime [`equip_toast_exit_px_eased`]
/// helper (zero velocity at the start and expiry of the tail), so fading
/// labels lift away rather than just dissolving in place. The legacy linear
/// [`equip_toast_exit_px`] stays unchanged for compatibility and tests.
pub const EQUIP_TOAST_EXIT_PX: f32 = 6.0;
/// Fractional font-size recede of the equip toast during its final fade-out
/// tail: as the toast fades over [`EQUIP_TOAST_FADE_S`] its font size also
/// shrinks by up to this fraction (10%, 20 px to 18 px) on a cubic
/// smoothstep via the runtime [`equip_toast_exit_shrink_scale_eased`]
/// helper, so it recedes softly as it lifts away. The legacy linear
/// [`equip_toast_exit_shrink_scale`] stays unchanged for compatibility and
/// tests.
pub const EQUIP_TOAST_EXIT_SHRINK_FRAC: f32 = 0.10;
/// Match-start "FIGHT!" banner: total lifetime (seconds) of the big gold
/// centre label after the lobby countdown ends (lobby state 1 -> 2). Its
/// arm-time font-size pop runs on a quadratic ease via
/// [`fight_banner_font_size_eased`] over [`FIGHT_BANNER_POP_S`] of this
/// lifetime, while the legacy linear [`fight_banner_font_size`] helper stays
/// unchanged for compatibility and tests.
pub const FIGHT_BANNER_S: f32 = 0.9;
/// Length of the fight banner's fade-out tail (seconds): full opacity while
/// the timer is at or above this, then linear fade to 0 at timer 0.
pub const FIGHT_BANNER_FADE_S: f32 = 0.35;
/// Minimum alpha factor of the fight-banner breathing envelope: while the
/// banner is active its alpha oscillates between this fraction and 100% of
/// the [`fight_banner_alpha`] fade envelope.
pub const FIGHT_BANNER_PULSE_MIN: f32 = 0.78;
/// Angular rate (radians per second) of the fight-banner breathing pulse;
/// the short 0.9 s banner breathes a little over one cycle at this rate.
pub const FIGHT_BANNER_PULSE_RAD_PER_S: f32 = 8.0;
/// Resting font size (px) of the match-start "FIGHT!" banner; the spawn
/// size and the floor the start-size pop decays back to. Shared by the
/// runtime eased [`fight_banner_font_size_eased`] pop and the legacy linear
/// [`fight_banner_font_size`] helper (kept unchanged for compatibility and
/// tests).
pub const FIGHT_BANNER_BASE_FONT_PX: f32 = 84.0;
/// Fractional start-size pop applied to [`FIGHT_BANNER_BASE_FONT_PX`] right
/// at match start: peak = 84 px * 1.25 = 105 px. The runtime eased
/// [`fight_banner_font_size_eased`] curve decays quadratically to 84 px,
/// while the legacy linear [`fight_banner_font_size`] helper (kept unchanged
/// for compatibility and tests) decays linearly over the same window.
pub const FIGHT_BANNER_POP_SCALE_AMP: f32 = 0.25;
/// Length of the fight banner's start font-size pop (seconds of banner age):
/// the size settles from its peak to the base over this window. Runtime
/// `update_hud` uses the quadratic ease [`fight_banner_font_size_eased`]
/// (faster initial settle, zero slope at the end), while the legacy linear
/// [`fight_banner_font_size`] helper (kept unchanged for compatibility and
/// tests) decays linearly over the same window.
pub const FIGHT_BANNER_POP_S: f32 = 0.3;
/// Vertical settle-slide distance (HUD px) of the match-start "FIGHT!"
/// banner: right when it arms the text sits this far below its resting
/// position and slides linearly up to rest over [`FIGHT_BANNER_POP_S`] via
/// [`fight_banner_slide_px`], in sync with the arm-time font-size pop.
pub const FIGHT_BANNER_SLIDE_PX: f32 = 14.0;
/// Upward exit-float distance (HUD px) of the match-start "FIGHT!" banner
/// during its fade-out tail: while the banner fades over its last
/// [`FIGHT_BANNER_FADE_S`] seconds it also drifts up by up to this many
/// pixels via [`fight_banner_exit_px`], so the fading banner lifts away
/// rather than just dissolving in place.
pub const FIGHT_BANNER_EXIT_PX: f32 = 6.0;
/// Fractional font-size recede of the match-start "FIGHT!" banner during its
/// final fade-out tail: as the banner fades over [`FIGHT_BANNER_FADE_S`] its
/// font size also shrinks linearly by up to this fraction (10%, 84 px ->
/// 75.6 px) via [`fight_banner_exit_shrink_scale`], so it recedes softly as
/// it lifts away.
pub const FIGHT_BANNER_EXIT_SHRINK_FRAC: f32 = 0.10;
/// Base (trough) sRGB tint of the match-start "FIGHT!" banner: warm gold,
/// identical to the previous inline colour. Interpolated toward
/// [`FIGHT_BANNER_TINT_CREST_RGB`] by [`fight_banner_tint_at`].
pub const FIGHT_BANNER_RGB: [f32; 3] = [1.0, 0.85, 0.3];
/// Crest sRGB tint of the match-start "FIGHT!" banner at the top of its
/// breathing pulse: a paler, brighter gold, interpolated from
/// [`FIGHT_BANNER_RGB`] (trough) by [`fight_banner_tint_at`].
pub const FIGHT_BANNER_TINT_CREST_RGB: [f32; 3] = [1.0, 0.96, 0.62];
/// Shield hit feedback: flash decays at the same 2.5/s rate as the health
/// `flash`, a drop of more than 0.5 shield points triggers it, the fill
/// pulses bright while `shield_flash > 0.05`, and the bar's ghost trail
/// reuses the health `GhostBar` timing (`GHOST_DELAY_S` / drain rate).
const SHIELD_FLASH_DECAY_PER_S: f32 = 2.5;
const SHIELD_HIT_DROP: f32 = 0.5;
const SHIELD_FLASH_TINT_MIN: f32 = 0.05;
const SHIELD_COLOR: Color = Color::srgb(0.35, 0.75, 1.0);
const SHIELD_FLASH_COLOR: Color = Color::srgb(0.55, 0.85, 1.0);
/// Brighter icy crest colour of the fresh shield-hit flash pulse: while
/// `shield_flash > SHIELD_FLASH_TINT_MIN` the shield fill breathes per sRGB
/// channel between [`SHIELD_FLASH_COLOR`] (trough) and this colour (crest)
/// via [`shield_flash_tint_at`] and [`shield_fill_color_at`].
pub const SHIELD_FLASH_PULSE_COLOR: Color = Color::srgb(0.78, 0.94, 1.0);
/// Angular rate (radians per second) of the fresh shield-hit flash pulse:
/// ~0.63 s per cycle at 10 rad/s (`TAU / 10.0`).
pub const SHIELD_FLASH_PULSE_RAD_PER_S: f32 = 10.0;
const SHIELD_GHOST_COLOR: Color = Color::srgb(0.82, 0.95, 1.0);
/// Low-shield warning threshold as a fraction of max shield: when shield is
/// above 0 and at or below a quarter, the shield fill pulses to echo the
/// low-ammo warning.
pub const SHIELD_LOW_FRAC: f32 = 0.25;
/// Shield fill: deep blue at the resting (dark) end of the low-shield pulse.
const SHIELD_LOW_COLOR: Color = Color::srgb(0.20, 0.50, 0.95);
/// Shield fill: brighter cyan-white at the peak of the low-shield pulse.
const SHIELD_LOW_PULSE_COLOR: Color = Color::srgb(0.55, 0.84, 1.0);
/// Angular rate (radians per second) of the low-shield bar pulse: one full
/// deep-blue -> bright-cyan -> deep-blue cycle takes `2*PI / 6.0` (~1.05 s).
const SHIELD_PULSE_RAD_PER_S: f32 = 6.0;
/// Health fill: fresh damage flash threshold; while the decaying hit flash
/// is above this the health fill shows the flat [`HEALTH_FLASH_COLOR`].
const HEALTH_FLASH_TINT_MIN: f32 = 0.05;
/// Health fill: flat warning red during a fresh damage flash.
const HEALTH_FLASH_COLOR: Color = Color::srgb(0.92, 0.28, 0.20);
/// Brighter warm crest colour of the fresh health damage flash pulse: while
/// the normalized damage flash exceeds `HEALTH_FLASH_TINT_MIN` the health bar
/// fill and readout text breathe per sRGB channel between
/// [`HEALTH_FLASH_COLOR`] (trough) and this colour (crest) via
/// [`health_flash_tint_at`].
pub const HEALTH_FLASH_PULSE_COLOR: Color = Color::srgb(1.0, 0.55, 0.42);
/// Angular rate (radians per second) of the fresh health damage flash pulse:
/// ~0.63 s per cycle at 10 rad/s (`TAU / 10.0`).
pub const HEALTH_FLASH_PULSE_RAD_PER_S: f32 = 10.0;
/// Health fill: deep red at the resting (dark) end of the low-health pulse,
/// also used for the empty (dead) bar.
const HEALTH_LOW_COLOR: Color = Color::srgb(0.70, 0.14, 0.10);
/// Health fill: brighter warning red-orange at the peak of the low-health
/// pulse.
const HEALTH_LOW_PULSE_COLOR: Color = Color::srgb(1.0, 0.45, 0.30);
/// Angular rate (radians per second) of the low-health bar pulse: one full
/// deep-red -> bright-red-orange -> deep-red cycle takes
/// `2*PI / 6.0` (~1.05 s).
const HEALTH_PULSE_RAD_PER_S: f32 = 6.0;
/// Health fill: normal healthy green.
const HEALTH_NORMAL_COLOR: Color = Color::srgb(0.25, 0.85, 0.35);
/// Big ammo counter: warm amber while reloading (`local.reloading > 0`).
/// Takes precedence over the low-ammo pulse.
pub const AMMO_RELOAD_COLOR: Color = Color::srgb(0.95, 0.75, 0.30);
/// Big ammo counter: deep red at the dark (resting) end of the low-ammo
/// "reload soon" pulse (magazine at or below a quarter and not reloading).
pub const AMMO_LOW_COLOR: Color = Color::srgb(0.92, 0.28, 0.20);
/// Big ammo counter: brighter warning red at the bright peak of the
/// low-ammo pulse.
pub const AMMO_LOW_PULSE_COLOR: Color = Color::srgb(1.0, 0.48, 0.36);
/// Base angular rate (radians per second) of the low-ammo pulse: one full
/// deep-red -> bright-red -> deep-red cycle takes `2*PI / 7.0` (~0.90 s).
/// This is the rifle/unknown/empty rate; the runtime pulse rate is scaled per
/// equipped weapon by [`low_ammo_pulse_rate_scale`] /
/// [`low_ammo_pulse_rate_for`] (sniper 0.8, shotgun 0.85, lmg 0.9, smg 1.3,
/// rifle and unknown/empty ids 1.0).
pub const AMMO_PULSE_RAD_PER_S: f32 = 7.0;
/// Vignette palette. Health damage and the low-HP pulse stay red
/// (`vignette_alpha`, up to 0.35 on a fresh hit); the low-HP pulse warms
/// its tint from [`VIGNETTE_RED_RGB`] toward [`VIGNETTE_LOW_PULSE_RGB`] at
/// the pulse crest while fresh health-hit flashes stay pure red (see
/// [`vignette_red_tint`]). A shield-only hit tints the frame blue at up to
/// 0.28 alpha, and red wins whenever its alpha is at least the blue one
/// (so a health hit always dominates a shield hit).
pub const VIGNETTE_RED_RGB: [f32; 3] = [1.0, 0.08, 0.04];
/// Warm orange crest of the low-HP vignette pulse: the red tint lerps from
/// [`VIGNETTE_RED_RGB`] toward this at the pulse crest while low health
/// drives the vignette.
pub const VIGNETTE_LOW_PULSE_RGB: [f32; 3] = [1.0, 0.34, 0.12];
const VIGNETTE_BLUE_RGB: [f32; 3] = [0.10, 0.42, 1.0];
const VIGNETTE_SHIELD_ALPHA: f32 = 0.28;

// Crosshair geometry (HUD pixels). Rest gap plus the per-frame spread
// sources; `CROSS_CAP_PX` is the documented upper bound of
// `crosshair_gap`. Reloading adds `CROSS_RELOAD_PX` on top of the
// current spread (so an idle reload sits at 6 + 8 = 14 px).
const CROSS_TICK_LEN: f32 = 7.0;
const CROSS_TICK_W: f32 = 2.0;
const CROSS_BASE_PX: f32 = 6.0;
const CROSS_MOVE_PX: f32 = 7.0;
const CROSS_RECOIL_PX: f32 = 6.0;
const CROSS_MUZZLE_PX: f32 = 3.0;
const CROSS_AIR_PX: f32 = 4.0;
const CROSS_RELOAD_PX: f32 = 8.0;
/// Muzzle flash heat duration used by game.rs (`muzzle_timer` start).
const CROSS_MUZZLE_HOT_S: f32 = 0.08;
const CROSS_CAP_PX: f32 =
    CROSS_BASE_PX + CROSS_MOVE_PX + CROSS_RECOIL_PX + CROSS_MUZZLE_PX + CROSS_AIR_PX;
const CROSS_COLOR: Color = Color::srgba(0.95, 0.97, 1.0, 0.90);
const CROSS_RELOAD_COLOR: Color = Color::srgba(0.80, 0.70, 0.45, 0.55);
/// Crosshair hit pop: extra outward tick gap added at full hitmarker
/// strength (linearly decaying to 0 over the hitmarker window), scaled per
/// weapon by [`crosshair_hit_pop_weapon_scale`]. The final driven gap is
/// clamped to `CROSS_CAP_PX + CROSS_HIT_POP_PX * scale`.
pub const CROSS_HIT_POP_PX: f32 = 5.0;
/// Hit-confirm pop window (seconds). Matches `HITMARKER_S` in `game.rs`
/// (0.1 s) so the pop ends exactly as the hitmarker clears; pinned by
/// `cross_hit_pop_window_matches_hitmarker_duration`.
pub const CROSS_HIT_POP_S: f32 = 0.1;
/// Resting font size (px) of the pooled centre hitmarker `X`
/// ([`HitmarkerText`]), matching its spawn size. The hitmarker pops above
/// this on hit confirm and decays back down to it over the hitmarker window
/// via [`hitmarker_font_size`].
pub const HITMARKER_BASE_FONT_PX: f32 = 34.0;
/// Fractional extra font size applied to the centre hitmarker `X` right at
/// hit confirm (peak = `HITMARKER_BASE_FONT_PX * (1 + 0.35)` = 45.9 px),
/// decaying linearly to 0 over [`CROSS_HIT_POP_S`] ([`hitmarker_font_size`]).
pub const HITMARKER_POP_SCALE_AMP: f32 = 0.35;
/// Resting font size (px) of the pooled centre damage/kill subline
/// ([`HitSubText`]), matching its spawn size. The subline pops above this on
/// hit confirm and decays back down to it over the hitmarker window via
/// [`hit_sub_font_size`].
pub const HIT_SUB_BASE_FONT_PX: f32 = 16.0;
/// Fractional extra font size applied to the centre damage/kill subline right
/// at hit confirm (peak = `HIT_SUB_BASE_FONT_PX * (1 + 0.35)` = 21.6 px),
/// decaying linearly to 0 over [`CROSS_HIT_POP_S`] ([`hit_sub_font_size`],
/// same window and shape as [`hitmarker_font_size`]).
pub const HIT_SUB_POP_SCALE_AMP: f32 = 0.35;
/// Extra pop-amplitude multiplier on a kill confirm: an eliminating hit
/// pops the hitmarker `X` and hit subline 1.25x harder than a body hit
/// (applied on top of `crosshair_hit_pop_weapon_scale`).
pub const HIT_KILL_POP_BOOST: f32 = 1.25;
/// Brighter tick colours while the hitmarker is active: white flash on a
/// body hit, red-orange flash when the hit confirmed a kill. Both have
/// full alpha and take precedence over `CROSS_COLOR` (but not over the
/// reloading dim, which stays on top).
const CROSS_HIT_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 1.0);
const CROSS_KILL_COLOR: Color = Color::srgba(1.0, 0.55, 0.45, 1.0);
/// Enemy-target tick colour: red-orange while the aim ray is on a live
/// enemy ([`crosshair_hits_target`]). Takes precedence over the normal
/// `CROSS_COLOR` only; the reloading dim and the hitmarker hit/kill flash
/// stay on top (see [`crosshair_color`]).
const CROSS_TARGET_COLOR: Color = Color::srgba(1.0, 0.28, 0.22, 0.95);
/// Brighter warm orange-red crest of the enemy-target crosshair tint breath:
/// while the aim ray sits on a live enemy (and not reloading or flashing a
/// hit), the ticks breathe between [`CROSS_TARGET_COLOR`] (trough) and this
/// brighter, fully opaque crest in sync with the target-lock pulse.
pub const CROSS_TARGET_PULSE_COLOR: Color = Color::srgba(1.0, 0.55, 0.38, 1.0);
/// Angular rate (radians per second) of the enemy-target crosshair tint
/// breath (~2.09 s per full cycle at 3.0 rad/s).
pub const CROSS_TARGET_PULSE_RAD_PER_S: f32 = 3.0;
/// Radius (m) of the enemy target cylinder around a remote player's centre
/// (interpolated feet + 0.9 m). Matches the local fire path in `game.rs`
/// so the red crosshair cue lines up with what a shot would hit.
pub const CROSSHAIR_TARGET_RADIUS_M: f32 = 0.55;
/// Hit-confirm subline colour for a body hit's damage number: pale warm
/// gold matching the original spawn colour ([`hit_sub_color`]).
pub const HIT_SUB_HIT_COLOR: Color = Color::srgb(1.0, 0.85, 0.5);
/// Hit-confirm subline colour for a confirmed kill (`ELIMINATED`): warm
/// own-kill gold matching the kill-feed own-kill tone ([`hit_sub_color`]).
pub const HIT_SUB_KILL_COLOR: Color = Color::srgb(1.0, 0.84, 0.35);
/// Resting sRGB colour of the centre hitmarker `X` on a normal (non-kill)
/// hit: plain white, matching the historical spawn/rest colour and the
/// trough of the hit-confirm colour flash via [`hitmarker_flash_color`].
pub const HITMARKER_BASE_RGB: [f32; 3] = [1.0, 1.0, 1.0];
/// Warm gold crest sRGB colour the normal-hit hitmarker `X` flashes right
/// at hit confirm, decaying linearly back to [`HITMARKER_BASE_RGB`] over
/// [`CROSS_HIT_POP_S`] in sync with the font-size pop.
pub const HITMARKER_CREST_RGB: [f32; 3] = [1.0, 0.90, 0.50];
/// Resting sRGB colour of the centre hitmarker `X` on a kill-confirm hit:
/// the historical red-orange, and the trough of the kill colour flash.
pub const HITMARKER_KILL_BASE_RGB: [f32; 3] = [1.0, 0.25, 0.18];
/// Hot bright orange crest sRGB colour the kill-confirm hitmarker `X`
/// flashes right at the killing blow, decaying linearly back to
/// [`HITMARKER_KILL_BASE_RGB`] over [`CROSS_HIT_POP_S`] in sync with the
/// kill-boosted font-size pop.
pub const HITMARKER_KILL_CREST_RGB: [f32; 3] = [1.0, 0.70, 0.32];

// Reload progress bar under the crosshair: one pooled root (dark translucent
// backdrop) + one amber fill child, hidden unless reloading in a live match.
/// Width of the pooled reload progress bar under the crosshair (HUD px).
pub const RELOAD_BAR_WIDTH_PX: f32 = 46.0;
/// Height of the pooled reload progress bar under the crosshair (HUD px).
const RELOAD_BAR_HEIGHT_PX: f32 = 4.0;
/// Vertical offset of the reload progress bar's top edge below the screen
/// centre (HUD px). Clears the base crosshair plus hit pop (ticks extend
/// about `CROSS_BASE_PX + CROSS_CAP_PX` ~ 16 px, plus the weapon-scaled hit
/// pop of up to `CROSS_HIT_POP_PX * 1.25` = 6.25 px).
const RELOAD_BAR_OFFSET_Y_PX: f32 = 24.0;
/// Warm amber fill of the reload progress bar, matching the ammo reload hue.
pub const RELOAD_BAR_COLOR: Color = Color::srgba(1.0, 0.78, 0.32, 0.95);
/// Bright pale-gold fill of the reload progress bar at full progress
/// (1.0), for the warm-to-bright completion lerp [`reload_bar_fill_color`].
/// Same warm family as [`RELOAD_BAR_COLOR`] but lighter in green/blue and
/// fully opaque, so the bar visibly heats up as the reload finishes.
pub const RELOAD_BAR_DONE_COLOR: Color = Color::srgba(1.0, 0.95, 0.72, 1.0);
/// Dark translucent track behind the reload progress bar fill.
const RELOAD_BAR_BACKDROP_COLOR: Color = Color::srgba(0.04, 0.05, 0.07, 0.55);
/// Fractional dip of the reload progress bar fill's gentle breathing
/// brightness while a reload is in progress: the fill RGB is multiplied per
/// channel by `reload_bar_breath_scale(t)` between `1.0 - AMP` (0.90x) at
/// the pulse trough and 1.0x at the crest, so the warm fill softly dims and
/// brightens while it fills without ever pushing a channel above 1.0.
pub const RELOAD_BAR_BREATH_AMP: f32 = 0.10;
/// Angular rate (radians per second) of the reload progress bar fill's
/// breathing brightness (~1.26 s per full cycle at 5.0 rad/s).
pub const RELOAD_BAR_BREATH_RAD_PER_S: f32 = 5.0;
/// Low-ammo fill colour for the bottom-right ammo-panel bar: deep red at the
/// dark (resting) end of the pulse when the magazine is at or below a quarter
/// while the local player is alive and not reloading ([`ammo_bar_color`] /
/// [`ammo_bar_low_color`]).
pub const AMMO_BAR_LOW_COLOR: Color = Color::srgb(0.92, 0.28, 0.20);
/// Bright red-orange crest of the ammo-panel bar's low-ammo pulse,
/// matching [`AMMO_LOW_PULSE_COLOR`] on the big ammo counter.
pub const AMMO_BAR_LOW_PULSE_COLOR: Color = Color::srgb(1.0, 0.48, 0.36);
/// Idle fill colour for the bottom-right ammo-panel bar: muted grey-blue
/// when not reloading and not in the low-ammo red state ([`ammo_bar_color`]).
pub const AMMO_BAR_IDLE_COLOR: Color = Color::srgb(0.55, 0.62, 0.72);
/// Base lifetime (seconds) of the full-bar completion flash shown when a
/// visible reload finishes: the fill snaps to 100% in
/// [`RELOAD_BAR_DONE_COLOR`] and fades linearly to zero alpha over this
/// window, scaled per weapon via [`reload_flash_duration_scale`] /
/// [`reload_flash_duration_for`] (rifle and unknown/empty ids stay at
/// exactly this 0.18 s; sniper 0.225 s, shotgun 0.207 s, lmg 0.198 s,
/// smg 0.153 s). The base fade helpers are [`reload_flash_alpha`] /
/// [`reload_flash_color`], the per-weapon ones [`reload_flash_alpha_for`] /
/// [`reload_flash_color_for`]. Also the base window for the eased
/// reload-complete ammo-counter punch ([`ammo_font_size_eased`] /
/// [`ammo_font_size_for_eased`]) and its legacy linear counterparts.
pub const RELOAD_COMPLETE_FLASH_S: f32 = 0.18;
/// Resting font size (px) of the big bottom-right ammo counter
/// (`AmmoText`), and the base from which the reload-complete punch scales.
/// Used by the eased runtime helpers [`ammo_font_size_eased`] /
/// [`ammo_font_size_for_eased`], the legacy linear helpers [`ammo_font_size`] /
/// [`ammo_font_size_for`] (kept unchanged for compatibility and tests), and
/// the `spawn_hud` ammo label.
pub const AMMO_BASE_FONT_PX: f32 = 42.0;
/// Fractional size boost applied to the big ammo counter at its reload-complete
/// peak: `AMMO_BASE_FONT_PX * (1 + AMMO_RELOAD_POP_SCALE_AMP)` = 49.56 px at
/// the completion frame, settling back to [`AMMO_BASE_FONT_PX`] over the
/// per-weapon flash window ([`reload_flash_duration_for`], base
/// [`RELOAD_COMPLETE_FLASH_S`] for rifle/unknown/empty ids) - on a quadratic
/// ease (`s = t * t`) via the runtime helpers [`ammo_font_size_eased`] /
/// [`ammo_font_size_for_eased`], or linearly via the legacy compatibility
/// helpers [`ammo_font_size`] / [`ammo_font_size_for`]. Same peak and
/// resting size on both curves.
pub const AMMO_RELOAD_POP_SCALE_AMP: f32 = 0.18;

// Remote-player nameplates. Fixed pool of HUD labels (no runtime spawn /
// despawn): every slot is spawned once in `spawn_hud` with
// `Visibility::Hidden` and driven by `update_nameplates`.
/// Number of pooled nameplate labels (max remotes labelled at once).
/// When more than this many remote candidates are visible, the nearest
/// `NAMEPLATE_SLOTS` by distance (ties broken by lower id) fill the slots
/// via [`nearest_nameplate_ids`]; lower ids never crowd out nearer players.
pub const NAMEPLATE_SLOTS: usize = 8;
/// Nameplate anchor height above a remote player's interpolated feet (m):
/// clears the ~1.8 m torso/head cuboids.
pub const NAMEPLATE_HEIGHT_M: f32 = 2.2;
/// Beyond this camera-to-anchor distance (m) a nameplate is hidden.
pub const NAMEPLATE_MAX_DIST_M: f32 = 80.0;
/// Distance (m) within which a nameplate keeps full alpha; farther labels
/// fade linearly down to [`NAMEPLATE_FAR_MIN_ALPHA`] at [`NAMEPLATE_MAX_DIST_M`].
pub const NAMEPLATE_FADE_NEAR_M: f32 = 40.0;
/// Alpha floor a nameplate reaches at [`NAMEPLATE_MAX_DIST_M`] (and keeps
/// beyond it), so distant labels recede without popping.
pub const NAMEPLATE_FAR_MIN_ALPHA: f32 = 0.55;
/// Line-of-sight slack (m): a raycast hit within this distance of the
/// nameplate anchor still counts as visible, so the target's own head
/// voxels right at the ray end cannot hide the plate.
pub const NAMEPLATE_LOS_MARGIN_M: f32 = 0.05;
/// Health fraction strictly above this is the green "high" band; strictly
/// above [`NAMEPLATE_LOW_HP`] (and at/below the high threshold) is amber;
/// everything at/below [`NAMEPLATE_LOW_HP`] is red-orange.
const NAMEPLATE_HIGH_HP: f32 = 0.5;
const NAMEPLATE_LOW_HP: f32 = 0.25;
const NAMEPLATE_HIGH_COLOR: Color = Color::srgb(0.45, 0.90, 0.45);
const NAMEPLATE_MID_COLOR: Color = Color::srgb(1.0, 0.78, 0.25);
const NAMEPLATE_LOW_COLOR: Color = Color::srgb(1.0, 0.38, 0.20);
/// Bright red-orange crest of the low-health nameplate pulse: low-HP labels
/// oscillate per sRGB channel between [`NAMEPLATE_LOW_COLOR`] and this
/// brighter colour via [`nameplate_color_at`].
pub const NAMEPLATE_LOW_PULSE_COLOR: Color = Color::srgb(1.0, 0.62, 0.38);
/// Angular rate (rad/s) of the low-health nameplate pulse: the blend factor
/// is `0.5 + 0.5 * sin(t * NAMEPLATE_LOW_PULSE_RAD_PER_S)`, slightly faster
/// than the health bar/readout low-HP warning cadence.
pub const NAMEPLATE_LOW_PULSE_RAD_PER_S: f32 = 8.0;
/// Nameplate label geometry (logical HUD pixels). Widened from 96 px to
/// 120 px so the longer `#id  hp  NNm` label (with the rounded distance
/// suffix) fits on a single line without wrapping, and then to 136 px so a
/// shielded remote's longer `#id  hp+shield  NNm` label (e.g.
/// `#12  100+100  80m`) also fits on one line.
const NAMEPLATE_WIDTH_PX: f32 = 136.0;
const NAMEPLATE_FONT_PX: f32 = 13.0;
/// Vertical lift of the label's top edge above the projected anchor so the
/// text sits just over the player rather than covering the head.
const NAMEPLATE_LIFT_PX: f32 = 18.0;
/// Small slack (logical px) outside the viewport edges where an anchor is
/// still accepted, so a label straddling the screen edge stays visible.
const NAMEPLATE_MARGIN_PX: f32 = 24.0;
/// Global UI z-index of the nameplate pool so labels draw over the panels.
const NAMEPLATE_Z_INDEX: i32 = 20;

#[derive(Resource)]
pub struct HudState {
    debug_visible: bool,
    help_visible: bool,
    /// Whether the whole in-game HUD is hidden by the F10 toggle (for clean
    /// screenshots). Reset to false on startup; toggled only by F10.
    pub hud_hidden: bool,
    refresh_timer: f32,
    frames: u32,
    acc: f32,
    fps: f32,
    ghost: GhostBar,
    prev_hp: f32,
    flash: f32,
    prev_sh: f32,
    shield_flash: f32,
    shield_ghost: GhostBar,
    feed: VecDeque<(FeedKind, String, f32)>,
    prev_remote_health: HashMap<u16, u8>,
    prev_kills: u32,
    /// `LocalPlayer.pickup_notice` observed on the previous frame; a change
    /// pushes one cyan "Picked up ..." row into the feed.
    last_pickup_notice: u32,
    prev_lobby_state: u8,
    state_elapsed: f32,
    live_elapsed: f32,
    countdown_shown: u32,
    /// Remaining tick-pop window (seconds) for the big centre countdown
    /// number; re-armed to [`COUNTDOWN_POP_S`] whenever the displayed value
    /// changes (0.0 = resting at [`COUNTDOWN_BASE_FONT_PX`]).
    countdown_pop_timer: f32,
    /// Whether the Tab scoreboard was shown on the previous frame (drives
    /// an immediate text refresh the frame it opens, before the ~0.1 s tick).
    scoreboard_shown: bool,
    /// Zone radius observed on the previous frame (0.0 initially so the
    /// first, larger live radius never reads as a shrink step).
    prev_zone_radius: f32,
    /// Remaining lifetime (seconds) of the zone shrink warning banner.
    zone_banner_timer: f32,
    /// Equipped weapon id observed on the previous frame (`None` until the
    /// first observed frame, so startup never toasts).
    prev_weapon_id: Option<String>,
    /// Remaining lifetime (seconds) of the weapon equip toast.
    equip_toast_timer: f32,
    /// Remaining switch-pop window (seconds) for the bottom-right owned-weapon
    /// slot strip; re-armed to [`WEAPON_SLOTS_POP_S`] whenever
    /// `weapon_changed` fires on the equipped weapon id (0.0 = resting at
    /// [`WEAPON_SLOTS_BASE_FONT_PX`]).
    weapon_slots_pop_timer: f32,
    /// Remaining lifetime (seconds) of the match-start "FIGHT!" banner
    /// (armed only on the countdown -> live transition 1 -> 2).
    fight_banner_timer: f32,
    /// Remaining lifetime (seconds) of the reload-complete bar flash.
    reload_flash_timer: f32,
    /// Whether the reload progress bar was visible on the previous frame
    /// (arms the completion flash on the visible -> hidden edge).
    reload_was_visible: bool,
    /// Seconds since local death, clamped to [`DEATH_FADE_S`]; 0.0 while
    /// alive. Drives the centre death screen's fade-in alpha
    /// ([`death_color`]).
    death_fade_timer: f32,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            debug_visible: true,
            help_visible: false,
            hud_hidden: false,
            refresh_timer: 0.0,
            frames: 0,
            acc: 0.0,
            fps: 0.0,
            ghost: GhostBar::default(),
            prev_hp: f32::INFINITY,
            flash: 0.0,
            prev_sh: 0.0,
            shield_flash: 0.0,
            shield_ghost: GhostBar::default(),
            feed: VecDeque::new(),
            prev_remote_health: HashMap::new(),
            prev_kills: 0,
            last_pickup_notice: 0,
            prev_lobby_state: 2,
            state_elapsed: 0.0,
            live_elapsed: 0.0,
            countdown_shown: u32::MAX,
            countdown_pop_timer: 0.0,
            scoreboard_shown: false,
            prev_zone_radius: 0.0,
            zone_banner_timer: 0.0,
            prev_weapon_id: None,
            equip_toast_timer: 0.0,
            weapon_slots_pop_timer: 0.0,
            fight_banner_timer: 0.0,
            reload_flash_timer: 0.0,
            reload_was_visible: false,
            death_fade_timer: 0.0,
        }
    }
}

/// Delayed damage-trail bar: holds after a drop, then drains to the
/// current fraction. Pure reducer (unit-tested).
#[derive(Clone, Copy)]
struct GhostBar {
    value: f32,
    last_target: f32,
    delay_left: f32,
}

impl Default for GhostBar {
    fn default() -> Self {
        Self {
            value: 1.0,
            last_target: 1.0,
            delay_left: 0.0,
        }
    }
}

impl GhostBar {
    fn step(&mut self, target: f32, dt: f32) {
        let target = target.clamp(0.0, 1.0);
        if target < self.last_target {
            self.delay_left = GHOST_DELAY_S;
        }
        self.last_target = target;
        if target >= self.value {
            self.value = target;
            self.delay_left = 0.0;
        } else {
            self.delay_left -= dt;
            if self.delay_left <= 0.0 {
                self.value = (self.value - GHOST_DRAIN_PER_S * dt).max(target);
            }
        }
    }
}

fn frac(value: f32, max: f32) -> f32 {
    if max > 0.0 && value.is_finite() {
        (value / max).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Compass bearing (deg clockwise from -Z/North) for a camera yaw.
/// Forward is `(-sin yaw, -cos yaw)` (see game::aim_dir), so at yaw 0
/// the heading is North; turning right decreases yaw toward East.
fn bearing_deg(yaw: f32) -> f32 {
    let fx = -yaw.sin();
    let fz = -yaw.cos();
    fx.atan2(-fz).to_degrees().rem_euclid(360.0)
}

fn cardinal(bearing: f32) -> &'static str {
    match (bearing.rem_euclid(360.0) / 45.0).round() as u32 % 8 {
        0 => "N",
        1 => "NE",
        2 => "E",
        3 => "SE",
        4 => "S",
        5 => "SW",
        6 => "W",
        _ => "NW",
    }
}

/// Top-centre compass strip: heading + cardinal ticks every 15° over
/// ±60°, centre bracketed. When `marker_off` is `Some(off)` the tick at
/// signed offset `off` (in `-4..=4`, `0` = centre) shows `Z` instead of its
/// usual symbol; spacing and header are unchanged. Pure (unit-tested).
fn compass_line_marked(yaw: f32, marker_off: Option<i32>) -> String {
    let heading = bearing_deg(yaw);
    let mut strip = String::with_capacity(48);
    for off in -4..=4i32 {
        let b = (heading + off as f32 * 15.0).rem_euclid(360.0);
        let snapped = (b / 15.0).round() * 15.0;
        let sym: &str = if marker_off == Some(off) {
            "Z"
        } else {
            match snapped.rem_euclid(360.0) as u32 {
                0 => "N",
                90 => "E",
                180 => "S",
                270 => "W",
                v if v % 45 == 0 => "+",
                _ => ".",
            }
        };
        if off < 4 {
            strip.push_str(sym);
            strip.push(' ');
        } else {
            strip.push_str(sym);
        }
    }
    format!(
        "{} {:03}  {}",
        cardinal(heading),
        heading.round() as u32 % 360,
        strip
    )
}

/// Top-centre compass strip without a map marker. Pure (unit-tested).
fn compass_line(yaw: f32) -> String {
    compass_line_marked(yaw, None)
}

/// Compass strip with a safe-zone marker: when the local player `pos` is
/// outside the zone centred at `centre` with `radius`, and the absolute
/// bearing of the zone centre lies within +/-60 degrees of the camera
/// heading (`yaw`), the nearest 15-degree tick symbol is replaced by `Z`.
/// Inside the zone, out of view, or for invalid inputs this equals
/// `compass_line(yaw)`. Pure.
pub fn compass_line_with_zone(yaw: f32, pos: Vec3, centre: Vec3, radius: f32) -> String {
    if !yaw.is_finite()
        || !pos.is_finite()
        || !centre.is_finite()
        || !radius.is_finite()
        || radius <= 0.0
    {
        return compass_line(yaw);
    }
    let dx = centre.x - pos.x;
    let dz = centre.z - pos.z;
    let dist = (dx * dx + dz * dz).sqrt();
    if dist <= radius || dist <= 1e-6 {
        return compass_line(yaw);
    }
    let heading = bearing_deg(yaw);
    let target = dx.atan2(-dz).to_degrees().rem_euclid(360.0);
    let delta = (target - heading + 540.0).rem_euclid(360.0) - 180.0;
    if delta.abs() > 60.0 {
        return compass_line(yaw);
    }
    let marker_off = ((delta / 15.0).round() as i32).clamp(-4, 4);
    compass_line_marked(yaw, Some(marker_off))
}

/// Camera-relative direction label from the player toward a world offset
/// `(dx, dz)` (target minus player), given the camera yaw.
///
/// Forward is `(-sin yaw, -cos yaw)` and right is `(cos yaw, -sin yaw)`
/// (at yaw 0 the camera faces -Z/North and right is +X). The offset is
/// projected onto those axes and quantised into eight 45-degree sectors:
/// `AHEAD`, `AHEAD-R`, `RIGHT`, `BACK-R`, `BEHIND`, `BACK-L`, `LEFT`,
/// `AHEAD-L`. Any non-finite input falls back to `AHEAD`. Pure.
pub fn relative_zone_direction(yaw: f32, dx: f32, dz: f32) -> &'static str {
    if !yaw.is_finite() || !dx.is_finite() || !dz.is_finite() {
        return "AHEAD";
    }
    let fwd = -dx * yaw.sin() - dz * yaw.cos();
    let right = dx * yaw.cos() - dz * yaw.sin();
    let rel = right.atan2(fwd).to_degrees().rem_euclid(360.0);
    let sector = ((rel + 22.5) / 45.0).floor() as usize % 8;
    const LABELS: [&str; 8] = [
        "AHEAD", "AHEAD-R", "RIGHT", "BACK-R", "BEHIND", "BACK-L", "LEFT", "AHEAD-L",
    ];
    LABELS[sector]
}

/// Safe-zone bearing/distance hint for the HUD status line: `ZONE IN` when
/// the player's horizontal position is inside (or on) the zone, otherwise
/// `ZONE <direction> <metres>m` where `metres` is the horizontal overshoot
/// past the zone edge, rounded up, at least 1 and capped at 9999. Vertical
/// offset is ignored, matching [`crate::zone_fx::is_outside_zone`]. Any
/// non-finite input or a non-positive radius yields `ZONE ?`. Pure and
/// deterministic.
pub fn zone_bearing_hint(yaw: f32, pos: Vec3, centre: Vec3, radius: f32) -> String {
    if !yaw.is_finite()
        || !pos.is_finite()
        || !centre.is_finite()
        || !radius.is_finite()
        || radius <= 0.0
    {
        return "ZONE ?".to_string();
    }
    let dx = centre.x - pos.x;
    let dz = centre.z - pos.z;
    let dist = (dx * dx + dz * dz).sqrt();
    if dist <= radius {
        return "ZONE IN".to_string();
    }
    let metres = (dist - radius).ceil().clamp(1.0, 9999.0) as u32;
    format!("ZONE {} {metres}m", relative_zone_direction(yaw, dx, dz))
}

/// Seconds until the next zone shrink, counted locally from Live start
/// (server ZoneState shrinks on the same cfg interval). Pure.
fn zone_remaining(live_elapsed: f32, interval: f32) -> f32 {
    if interval <= 0.0 || !interval.is_finite() {
        return 0.0;
    }
    let e = if live_elapsed.is_finite() && live_elapsed > 0.0 {
        live_elapsed
    } else {
        0.0
    };
    interval - (e % interval)
}

/// Alive count from observed snapshot remotes plus self. Pure.
fn alive_count(remote_alive: usize, self_alive: bool) -> u32 {
    remote_alive as u32 + u32::from(self_alive)
}

/// Whether the zone radius stepped down enough to trigger the shrink
/// banner: both values finite and `cur < prev - ZONE_BANNER_DROP_M`.
///
/// Rises (match reset / lobby transition back to the starting radius),
/// equal readings, small sub-threshold noise and non-finite inputs on
/// either side all return `false`. Pure (unit-tested).
pub fn zone_radius_dropped(prev: f32, cur: f32) -> bool {
    prev.is_finite() && cur.is_finite() && cur < prev - ZONE_BANNER_DROP_M
}

/// Opacity of the zone shrink warning banner at `timer` seconds remaining
/// out of a total `duration`.
///
/// Returns 0 when the timer is non-positive or either input is non-finite
/// or non-positive. Otherwise full 1.0 while `timer >= ZONE_BANNER_FADE_S`
/// and linear fade to 0 at timer 0, bounded by the duration-based cap
/// `(duration / ZONE_BANNER_FADE_S).clamp(0.0, 1.0)` so a short duration
/// can never show more opacity than its lifetime allows. Always within
/// `0.0..=1.0` and non-decreasing in `timer` on `(0, ZONE_BANNER_FADE_S]`.
/// Pure, no alloc.
pub fn zone_banner_alpha(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return 0.0;
    }
    let fade = (timer / ZONE_BANNER_FADE_S).clamp(0.0, 1.0);
    let cap = (duration / ZONE_BANNER_FADE_S).clamp(0.0, 1.0);
    fade.min(cap)
}

/// Animated alpha for the zone-shrink warning banner: the fade envelope
/// `zone_banner_alpha(timer, duration)` (0.0 when hidden/expired/invalid)
/// multiplied by a breathing factor in [ZONE_BANNER_PULSE_MIN, 1.0] driven
/// by `s = 0.5 + 0.5 * sin(t * ZONE_BANNER_PULSE_RAD_PER_S)` (non-finite
/// `t` treated as 0.0, starting at the midpoint). Never exceeds the fade
/// envelope; always finite in [0.0, 1.0]. Pure (unit-tested).
pub fn zone_banner_pulse_alpha(timer: f32, duration: f32, t: f32) -> f32 {
    let base = zone_banner_alpha(timer, duration);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * ZONE_BANNER_PULSE_RAD_PER_S).sin();
    base * (ZONE_BANNER_PULSE_MIN + (1.0 - ZONE_BANNER_PULSE_MIN) * s)
}

/// Font size (px) for the zone shrink warning banner at remaining
/// `timer` seconds out of `duration`: non-finite or non-positive inputs
/// return [`ZONE_BANNER_BASE_FONT_PX`] (26 px). Otherwise the banner age is
/// `elapsed = (duration - timer).max(0.0)` and
/// `t = (1.0 - elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0)`, returning
/// `ZONE_BANNER_BASE_FONT_PX * (1.0 + ZONE_BANNER_POP_SCALE_AMP * t)` -
/// peak 31.72 px right when the shrink banner arms (timer == duration),
/// decaying linearly to 26 px over [`ZONE_BANNER_POP_S`] and resting there
/// afterwards. Bounded `26.0..=31.72`, finite and deterministic. Pure.
/// Legacy linear curve kept for compatibility and tests; runtime `update_hud`
/// uses [`zone_banner_font_size_eased`].
#[allow(dead_code)] // legacy linear zone-banner pop curve kept for compatibility and tests; runtime uses zone_banner_font_size_eased
pub fn zone_banner_font_size(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return ZONE_BANNER_BASE_FONT_PX;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (1.0 - elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0);
    ZONE_BANNER_BASE_FONT_PX * (1.0 + ZONE_BANNER_POP_SCALE_AMP * t)
}

/// Eased runtime font size (px) for the zone shrink warning banner at
/// remaining `timer` seconds out of `duration`: identical guards to
/// [`zone_banner_font_size`] (non-finite or non-positive `timer` or
/// `duration` returns [`ZONE_BANNER_BASE_FONT_PX`], 26 px). Otherwise the
/// banner age is `elapsed = (duration - timer).max(0.0)`,
/// `t = (1.0 - elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0)`, and the
/// quadratic ease `s = t * t` returns
/// `ZONE_BANNER_BASE_FONT_PX * (1.0 + ZONE_BANNER_POP_SCALE_AMP * s)`. Shares
/// the exact 31.72 px arm peak with the legacy linear curve
/// [`zone_banner_font_size`] (`timer >= duration` clamps elapsed to 0 so
/// `t = 1`) and the 26 px settled value (`elapsed >= ZONE_BANNER_POP_S`,
/// i.e. `timer` at or below `duration - ZONE_BANNER_POP_S`), but settles faster
/// right after the banner arms, stays strictly inside the legacy curve
/// between the endpoints, and eases out with zero slope as the pop window
/// ends (e.g. 27.43 px at elapsed 0.15 s, 29.2175 px at elapsed 0.075 s).
/// Bounded `26.0..=31.72`, finite, non-decreasing as `timer` grows toward
/// `duration` (non-increasing as the banner ages), deterministic. Pure.
pub fn zone_banner_font_size_eased(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return ZONE_BANNER_BASE_FONT_PX;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (1.0 - elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    ZONE_BANNER_BASE_FONT_PX * (1.0 + ZONE_BANNER_POP_SCALE_AMP * s)
}

/// Vertical settle-slide offset (HUD px, positive = above the resting
/// spot, applied as `-slide` on `UiTransform.translation` y because screen Y
/// grows downward) of the zone-shrink warning banner at remaining `timer`
/// seconds of `duration`: non-finite `timer` or `duration`, or non-positive
/// `duration`, returns 0.0 (settled); otherwise `elapsed = (duration -
/// timer).max(0.0)` and `t = (elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0)`,
/// returning `ZONE_BANNER_SLIDE_PX * (1.0 - t)`. At arm (`timer = duration`)
/// the banner starts `ZONE_BANNER_SLIDE_PX` (10 px) above rest and slides
/// linearly down to 0 by the end of [`ZONE_BANNER_POP_S`] (timer
/// `duration - ZONE_BANNER_POP_S` = 2.2 s for the base 2.5 s duration);
/// timers longer than the duration clamp at the full 10 px offset
/// (already-armed frames) and settled/expired/negative timers return 0.0.
/// Always finite, bounded `0.0..=ZONE_BANNER_SLIDE_PX`, non-decreasing as
/// `timer` grows toward `duration`, deterministic. Pure. Legacy linear curve
/// kept for compatibility and tests; runtime `update_hud` uses
/// [`zone_banner_slide_px_eased`].
#[allow(dead_code)] // legacy linear zone-banner slide curve kept for compatibility and tests; runtime uses zone_banner_slide_px_eased
pub fn zone_banner_slide_px(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0);
    ZONE_BANNER_SLIDE_PX * (1.0 - t)
}

/// Eased runtime vertical settle-slide offset (HUD px, positive = above the
/// resting spot, applied as `-slide` on `UiTransform.translation` y because
/// screen Y grows downward) of the zone-shrink warning banner at remaining
/// `timer` seconds of `duration`: same guards as [`zone_banner_slide_px`]
/// (non-finite `timer` or `duration`, or non-positive `duration`, returns
/// 0.0). Otherwise `elapsed = (duration - timer).max(0.0)`,
/// `t = (elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0)`, `rest = 1.0 - t`, and
/// returns `ZONE_BANNER_SLIDE_PX * rest * rest` (quadratic ease-out). Shares
/// the exact arm (`timer = duration`, 10 px) and settled
/// (`elapsed >= ZONE_BANNER_POP_S`, 0 px) endpoints with the legacy linear
/// [`zone_banner_slide_px`], but settles faster right after arming, stays
/// strictly inside the legacy curve between the endpoints, and eases out with
/// zero slope as the pop window ends (e.g. 5.625 px at elapsed 0.075 s,
/// 2.5 px at elapsed 0.15 s, 0.625 px at elapsed 0.225 s). Always finite,
/// bounded `0.0..=ZONE_BANNER_SLIDE_PX`, non-increasing as `elapsed` grows
/// (non-decreasing as `timer` grows toward `duration`), deterministic. Pure.
pub fn zone_banner_slide_px_eased(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    ZONE_BANNER_SLIDE_PX * rest * rest
}

/// Upward exit-float offset (HUD px, positive = upward drift, applied by
/// subtracting from `UiTransform.translation` y because negative Y is upward
/// on screen) of the zone shrink warning banner during its fade-out tail at
/// remaining `timer` seconds: non-finite `timer` returns 0.0 (no drift);
/// otherwise `remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S)` and returns
/// `ZONE_BANNER_EXIT_PX * (1.0 - remaining / ZONE_BANNER_FADE_S)`, so the
/// banner holds its resting height while `timer >= ZONE_BANNER_FADE_S` and
/// drifts linearly upward from 0 to `ZONE_BANNER_EXIT_PX` (6 px) as the
/// timer runs from the start of the fade tail down to 0 (clamping at 6 px
/// for negative timers). Always finite, bounded `0.0..=ZONE_BANNER_EXIT_PX`,
/// non-increasing as `timer` grows, deterministic. Pure. Legacy linear curve
/// kept for compatibility and tests; runtime `update_hud` uses
/// [`zone_banner_exit_px_eased`].
#[allow(dead_code)] // legacy linear zone-banner exit drift curve kept for compatibility and tests; runtime uses zone_banner_exit_px_eased
pub fn zone_banner_exit_px(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S);
    ZONE_BANNER_EXIT_PX * (1.0 - remaining / ZONE_BANNER_FADE_S)
}

/// Eased runtime upward exit-float offset (HUD px, positive = upward drift,
/// applied by subtracting from `UiTransform.translation` y because negative Y
/// is upward on screen) of the zone shrink warning banner during its fade-out
/// tail at remaining `timer` seconds: non-finite `timer` returns 0.0 (no
/// drift); otherwise `remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S)`,
/// `f = (1.0 - remaining / ZONE_BANNER_FADE_S).clamp(0.0, 1.0)`, and the
/// cubic smoothstep `s = f * f * (3.0 - 2.0 * f)` returns
/// `ZONE_BANNER_EXIT_PX * s`. Holds its resting height while
/// `timer >= ZONE_BANNER_FADE_S` (0 px) and drifts upward to
/// `ZONE_BANNER_EXIT_PX` (6 px) at expiry (clamping at 6 px for negative
/// timers), matching the legacy linear [`zone_banner_exit_px`] at the
/// hold/expiry endpoints and midpoint while trailing it early in the tail and
/// leading it late, with zero velocity at tail start and expiry. Always
/// finite, bounded `0.0..=ZONE_BANNER_EXIT_PX`, non-increasing as `timer`
/// grows, deterministic. Pure.
pub fn zone_banner_exit_px_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S);
    let f = (1.0 - remaining / ZONE_BANNER_FADE_S).clamp(0.0, 1.0);
    let s = f * f * (3.0 - 2.0 * f);
    ZONE_BANNER_EXIT_PX * s
}

/// Font-size recede multiplier of the zone shrink warning banner during its
/// fade-out tail at remaining `timer` seconds: non-finite `timer` returns 1.0
/// (no shrink); otherwise `remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S)`
/// and returns `1.0 - ZONE_BANNER_EXIT_SHRINK_FRAC * (1.0 - remaining /
/// ZONE_BANNER_FADE_S)`, so the banner keeps full size while `timer >=
/// ZONE_BANNER_FADE_S` (0.6 s) and recedes linearly to `1.0 -
/// ZONE_BANNER_EXIT_SHRINK_FRAC` (0.90) as the timer runs from the start of
/// the fade tail down to 0 (clamping at 0.90 for negative timers).
/// Multiplied with the runtime eased [`zone_banner_font_size_eased`]`(timer,
/// duration)` pop when driving the pooled node's `FontSize` (the legacy linear
/// [`zone_banner_font_size`] stays unchanged for compatibility and tests).
/// Always finite, bounded
/// `[1.0 - ZONE_BANNER_EXIT_SHRINK_FRAC, 1.0]` (0.90..=1.0), positive,
/// non-decreasing as `timer` grows, deterministic. Pure. Legacy linear curve
/// kept for compatibility and tests; runtime `update_hud` uses
/// [`zone_banner_exit_shrink_scale_eased`].
#[allow(dead_code)] // legacy linear zone-banner exit shrink curve kept for compatibility and tests; runtime uses zone_banner_exit_shrink_scale_eased
pub fn zone_banner_exit_shrink_scale(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S);
    1.0 - ZONE_BANNER_EXIT_SHRINK_FRAC * (1.0 - remaining / ZONE_BANNER_FADE_S)
}

/// Eased runtime font-size recede multiplier of the zone shrink warning
/// banner during its fade-out tail at remaining `timer` seconds: non-finite
/// `timer` returns 1.0 (no shrink); otherwise
/// `remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S)`,
/// `f = (1.0 - remaining / ZONE_BANNER_FADE_S).clamp(0.0, 1.0)`, and the
/// cubic smoothstep `s = f * f * (3.0 - 2.0 * f)` returns
/// `1.0 - ZONE_BANNER_EXIT_SHRINK_FRAC * s`. Keeps full size while
/// `timer >= ZONE_BANNER_FADE_S` (0.6 s) and recedes to
/// `1.0 - ZONE_BANNER_EXIT_SHRINK_FRAC` (0.90) as the timer runs from the
/// start of the fade tail down to 0 (clamping at 0.90 for negative timers),
/// matching the legacy linear [`zone_banner_exit_shrink_scale`] at the
/// hold/expiry endpoints and midpoint with zero velocity at tail start and
/// expiry. Multiplied with the runtime eased
/// [`zone_banner_font_size_eased`]`(timer, duration)` pop when driving the
/// pooled node's `FontSize` (the legacy linear [`zone_banner_font_size`] stays
/// unchanged for compatibility and tests). Always finite, bounded
/// `[1.0 - ZONE_BANNER_EXIT_SHRINK_FRAC, 1.0]` (0.90..=1.0), positive,
/// non-decreasing as `timer` grows, deterministic. Pure.
pub fn zone_banner_exit_shrink_scale_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, ZONE_BANNER_FADE_S);
    let f = (1.0 - remaining / ZONE_BANNER_FADE_S).clamp(0.0, 1.0);
    let s = f * f * (3.0 - 2.0 * f);
    1.0 - ZONE_BANNER_EXIT_SHRINK_FRAC * s
}

/// sRGB tint of the zone shrink warning banner at time `t` seconds: a sine
/// tint breath in sync with [`zone_banner_pulse_alpha`] via
/// `s = 0.5 + 0.5 * sin(t * ZONE_BANNER_PULSE_RAD_PER_S)` (same phase, so the
/// alpha crest and brightest tint coincide), interpolating each channel from
/// [`ZONE_BANNER_RGB`] (s = 0, trough) to [`ZONE_BANNER_TINT_CREST_RGB`]
/// (s = 1, crest). Non-finite `t` returns the base [`ZONE_BANNER_RGB`] tint.
/// Always finite, every channel bounded between base and crest, periodic
/// with `TAU / ZONE_BANNER_PULSE_RAD_PER_S`, deterministic. Pure.
pub fn zone_banner_tint_at(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return ZONE_BANNER_RGB;
    }
    let s = 0.5 + 0.5 * (t * ZONE_BANNER_PULSE_RAD_PER_S).sin();
    [
        ZONE_BANNER_RGB[0] + (ZONE_BANNER_TINT_CREST_RGB[0] - ZONE_BANNER_RGB[0]) * s,
        ZONE_BANNER_RGB[1] + (ZONE_BANNER_TINT_CREST_RGB[1] - ZONE_BANNER_RGB[1]) * s,
        ZONE_BANNER_RGB[2] + (ZONE_BANNER_TINT_CREST_RGB[2] - ZONE_BANNER_RGB[2]) * s,
    ]
}

/// Colour of the zone shrink warning banner at remaining `timer` seconds
/// out of `duration` and time `t`: [`zone_banner_tint_at`]`(t)` RGB composed
/// with the alpha of [`zone_banner_pulse_alpha`]`(timer, duration, t)` (0.0
/// when hidden/expired/invalid). Always finite. Pure.
pub fn zone_banner_color_at(timer: f32, duration: f32, t: f32) -> Color {
    let tint = zone_banner_tint_at(t);
    Color::srgba(
        tint[0],
        tint[1],
        tint[2],
        zone_banner_pulse_alpha(timer, duration, t),
    )
}

/// Whether the equipped weapon changed since the previous observed frame.
///
/// `prev == None` marks the first observed frame (startup / first HUD tick)
/// and never counts as a change, so no toast is shown before the player
/// actually swaps weapons. Any difference between two observed ids is a
/// change. Pure, no alloc (unit-tested).
pub fn weapon_changed(prev: Option<&str>, now: &str) -> bool {
    prev.is_some_and(|p| p != now)
}

/// Opacity of the weapon equip toast at `timer` seconds remaining out of a
/// total `duration`.
///
/// Returns 0 when the timer is non-positive or either input is non-finite
/// or non-positive. Otherwise full 1.0 while `timer >= EQUIP_TOAST_FADE_S`
/// and linear fade to 0 at timer 0, capped by
/// `(duration / EQUIP_TOAST_FADE_S).clamp(0.0, 1.0)` so a short duration
/// can never show more opacity than its lifetime allows. Always within
/// `0.0..=1.0` and non-decreasing in `timer` on `(0, EQUIP_TOAST_FADE_S]`.
/// Pure, no alloc.
pub fn equip_toast_alpha(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return 0.0;
    }
    let fade = (timer / EQUIP_TOAST_FADE_S).clamp(0.0, 1.0);
    let cap = (duration / EQUIP_TOAST_FADE_S).clamp(0.0, 1.0);
    fade.min(cap)
}

/// Animated alpha for the weapon equip toast: the fade envelope
/// [`equip_toast_alpha`]`(timer, duration)` multiplied by a breathing
/// factor in [`EQUIP_TOAST_PULSE_MIN`, 1.0] driven by
/// `s = 0.5 + 0.5 * sin(t * EQUIP_TOAST_PULSE_RAD_PER_S)` (non-finite `t`
/// uses `0.0` -> midpoint factor). Returns `0.0` when the envelope is zero
/// (hidden/expired/invalid), so it always respects the fade tail and is
/// bounded `0.0..=1.0`. Finite and deterministic. Pure.
pub fn equip_toast_pulse_alpha(timer: f32, duration: f32, t: f32) -> f32 {
    let base = equip_toast_alpha(timer, duration);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * EQUIP_TOAST_PULSE_RAD_PER_S).sin();
    base * (EQUIP_TOAST_PULSE_MIN + (1.0 - EQUIP_TOAST_PULSE_MIN) * s)
}

/// Per-weapon multiplier for the equip-toast breathing pulse rate: sniper
/// 0.8, shotgun 0.85, lmg 0.9, smg 1.3, rifle and unknown/empty ids 1.0. The
/// SMG's equip confirmation breathes faster while heavy guns stay calmer.
/// Always finite and positive, bounded [0.8, 1.3]. Pure.
pub fn equip_toast_pulse_rate_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.8,
        "shotgun" => 0.85,
        "lmg" => 0.9,
        "smg" => 1.3,
        _ => 1.0,
    }
}

/// Equip-toast breathing pulse angular rate (rad/s) for `weapon_id`:
/// `EQUIP_TOAST_PULSE_RAD_PER_S * equip_toast_pulse_rate_scale(weapon_id)`.
/// Rifle and unknown/empty ids give exactly `EQUIP_TOAST_PULSE_RAD_PER_S`
/// (6.0 rad/s); sniper 4.8, shotgun 5.1, lmg 5.4, smg 7.8 rad/s. Bounded
/// [4.8, 7.8], finite and positive. Pure.
pub fn equip_toast_pulse_rate_for(weapon_id: &str) -> f32 {
    EQUIP_TOAST_PULSE_RAD_PER_S * equip_toast_pulse_rate_scale(weapon_id)
}

/// Animated alpha for the weapon equip toast for `weapon_id`: delegates
/// exactly to [`equip_toast_pulse_alpha`]`(timer, duration, t)` when
/// `equip_toast_pulse_rate_scale(weapon_id) == 1.0` (rifle/unknown/empty);
/// otherwise the same fade envelope [`equip_toast_alpha`]`(timer, duration)`
/// multiplied by the breathing factor in [`EQUIP_TOAST_PULSE_MIN`, 1.0]
/// driven by `s = 0.5 + 0.5 * sin(t *
/// equip_toast_pulse_rate_for(weapon_id))` (non-finite `t` uses 0.0 ->
/// midpoint factor). Returns 0.0 when the envelope is zero (hidden/expired/
/// invalid), bounded 0.0..=1.0. Finite and deterministic. Pure.
pub fn equip_toast_pulse_alpha_for(timer: f32, duration: f32, t: f32, weapon_id: &str) -> f32 {
    if equip_toast_pulse_rate_scale(weapon_id) == 1.0 {
        return equip_toast_pulse_alpha(timer, duration, t);
    }
    let base = equip_toast_alpha(timer, duration);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * equip_toast_pulse_rate_for(weapon_id)).sin();
    base * (EQUIP_TOAST_PULSE_MIN + (1.0 - EQUIP_TOAST_PULSE_MIN) * s)
}

/// Font size (px) for the weapon equip toast at remaining `timer` seconds
/// out of `duration`: non-finite or non-positive inputs return
/// [`EQUIP_TOAST_BASE_FONT_PX`] (20 px). Otherwise the toast age is
/// `elapsed = (duration - timer).max(0.0)` and
/// `t = (1.0 - elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0)`, returning
/// `EQUIP_TOAST_BASE_FONT_PX * (1.0 + EQUIP_TOAST_POP_SCALE_AMP * t)` -
/// peak 24 px right when the toast arms (timer == duration), decaying
/// linearly to 20 px over [`EQUIP_TOAST_POP_S`] and resting there
/// afterwards. Bounded `20.0..=24.0`, finite and deterministic. Pure.
/// Legacy linear curve kept for compatibility and tests; runtime `update_hud`
/// uses [`equip_toast_font_size_eased`].
#[allow(dead_code)] // legacy linear equip-toast pop curve kept for compatibility and tests; runtime uses equip_toast_font_size_eased
pub fn equip_toast_font_size(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return EQUIP_TOAST_BASE_FONT_PX;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (1.0 - elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0);
    EQUIP_TOAST_BASE_FONT_PX * (1.0 + EQUIP_TOAST_POP_SCALE_AMP * t)
}

/// Eased runtime font size (px) for the weapon equip toast at remaining
/// `timer` seconds out of `duration`: identical guards to
/// [`equip_toast_font_size`] (non-finite or non-positive `timer` or
/// `duration` returns [`EQUIP_TOAST_BASE_FONT_PX`], 20 px). Otherwise the
/// toast age is `elapsed = (duration - timer).max(0.0)`,
/// `t = (1.0 - elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0)`, and the
/// quadratic ease `s = t * t` returns
/// `EQUIP_TOAST_BASE_FONT_PX * (1.0 + EQUIP_TOAST_POP_SCALE_AMP * s)`. Shares
/// the exact 24 px arm peak with the legacy linear curve
/// [`equip_toast_font_size`] (`timer >= duration` clamps elapsed to 0 so
/// `t = 1`) and the 20 px settled value (`elapsed >= EQUIP_TOAST_POP_S`,
/// i.e. `timer` at or below `duration - EQUIP_TOAST_POP_S`), but settles
/// faster right after the toast arms, stays strictly inside the legacy curve
/// between the endpoints, and eases out with zero slope as the pop window
/// ends (e.g. 21.0 px at elapsed 0.125 s, 22.25 px at elapsed 0.0625 s,
/// 20.25 px at elapsed 0.1875 s). Bounded `20.0..=24.0`, finite,
/// non-decreasing as `timer` grows toward `duration` (non-increasing as the
/// toast ages), deterministic. Pure.
pub fn equip_toast_font_size_eased(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return EQUIP_TOAST_BASE_FONT_PX;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (1.0 - elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    EQUIP_TOAST_BASE_FONT_PX * (1.0 + EQUIP_TOAST_POP_SCALE_AMP * s)
}

/// Per-weapon amplitude scale for the equip toast's arm-time font pop:
/// sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.85, rifle and unknown/empty ids
/// 1.0 (same mapping as [`crosshair_hit_pop_weapon_scale`] and
/// [`weapon_slots_pop_weapon_scale`]). Heavy weapons punch the toast text a
/// bit harder while the SMG's pop stays tighter. Always finite and positive,
/// bounded `[0.8, 1.3]`. Pure.
pub fn equip_toast_pop_weapon_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "shotgun" => 1.15,
        "lmg" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Font size (px) for the weapon equip toast at remaining `timer` seconds
/// out of `duration` for `weapon_id`: delegates exactly to
/// [`equip_toast_font_size`]`(timer, duration)` when
/// `equip_toast_pop_weapon_scale(weapon_id) == 1.0` (rifle/unknown/empty);
/// otherwise non-finite or non-positive inputs return
/// [`EQUIP_TOAST_BASE_FONT_PX`] (20 px) and finite inputs use `elapsed =
/// (duration - timer).max(0.0)`, `t = (1.0 - elapsed / EQUIP_TOAST_POP_S)
/// .clamp(0.0, 1.0)` and size = `EQUIP_TOAST_BASE_FONT_PX * (1.0 +
/// EQUIP_TOAST_POP_SCALE_AMP * equip_toast_pop_weapon_scale(weapon_id) * t)`,
/// peaking at arm time: rifle 24.0 px, sniper 25.0 px, shotgun 24.6 px,
/// lmg 24.4 px, smg 23.4 px. Bounded `20.0..=25.0`, finite and deterministic.
/// Pure.
/// Legacy linear curve kept for compatibility and tests; runtime `update_hud`
/// uses [`equip_toast_font_size_for_eased`].
#[allow(dead_code)] // legacy linear equip-toast pop curve kept for compatibility and tests; runtime uses equip_toast_font_size_for_eased
pub fn equip_toast_font_size_for(timer: f32, duration: f32, weapon_id: &str) -> f32 {
    if equip_toast_pop_weapon_scale(weapon_id) == 1.0 {
        return equip_toast_font_size(timer, duration);
    }
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return EQUIP_TOAST_BASE_FONT_PX;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (1.0 - elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0);
    EQUIP_TOAST_BASE_FONT_PX
        * (1.0 + EQUIP_TOAST_POP_SCALE_AMP * equip_toast_pop_weapon_scale(weapon_id) * t)
}

/// Eased runtime font size (px) for the weapon equip toast at remaining
/// `timer` seconds out of `duration` for `weapon_id`: delegates exactly to
/// [`equip_toast_font_size_eased`]`(timer, duration)` when
/// `equip_toast_pop_weapon_scale(weapon_id) == 1.0` (rifle/unknown/empty);
/// otherwise the same guards as [`equip_toast_font_size_for`] (non-finite or
/// non-positive `timer` or `duration` returns [`EQUIP_TOAST_BASE_FONT_PX`],
/// 20 px), `elapsed = (duration - timer).max(0.0)`,
/// `t = (1.0 - elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0)`, `s = t * t`,
/// and size = `EQUIP_TOAST_BASE_FONT_PX * (1.0 + EQUIP_TOAST_POP_SCALE_AMP *
/// equip_toast_pop_weapon_scale(weapon_id) * s)`. Shares the exact per-weapon
/// arm peaks with the legacy linear [`equip_toast_font_size_for`] (rifle
/// 24.0 px, sniper 25.0 px, shotgun 24.6 px, lmg 24.4 px, smg 23.4 px; over-
/// armed timers `timer > duration` clamp elapsed to 0 -> peak) and the 20 px
/// settled value once `elapsed >= EQUIP_TOAST_POP_S` or `timer <= 0`, but
/// settles faster right after arming, stays strictly between the endpoints
/// inside the legacy curve, and eases out with zero slope at the end of the
/// pop window (e.g. at elapsed 0.125 s: rifle 21.0 px, sniper 21.25 px,
/// shotgun 21.15 px, lmg 21.1 px, smg 20.85 px). Bounded
/// `20.0..=peak`, finite, non-decreasing as `timer` grows toward `duration`,
/// deterministic. Pure.
pub fn equip_toast_font_size_for_eased(timer: f32, duration: f32, weapon_id: &str) -> f32 {
    let scale = equip_toast_pop_weapon_scale(weapon_id);
    if scale == 1.0 {
        return equip_toast_font_size_eased(timer, duration);
    }
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return EQUIP_TOAST_BASE_FONT_PX;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (1.0 - elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    EQUIP_TOAST_BASE_FONT_PX * (1.0 + EQUIP_TOAST_POP_SCALE_AMP * scale * s)
}

/// Vertical settle-slide offset (HUD px, positive = downward / below rest)
/// of the equip toast at remaining `timer` seconds of `duration`: non-finite
/// `timer` or `duration`, or non-positive `duration`, returns 0.0 (settled);
/// otherwise `elapsed = (duration - timer).max(0.0)` and `t = (elapsed /
/// EQUIP_TOAST_POP_S).clamp(0.0, 1.0)`, returning `EQUIP_TOAST_SLIDE_PX *
/// (1.0 - t)`. At arm (`timer = duration`) the toast starts
/// `EQUIP_TOAST_SLIDE_PX` (12 px) below rest and slides linearly up to 0 by
/// the end of [`EQUIP_TOAST_POP_S`] (timer `duration -
/// EQUIP_TOAST_POP_S` = 1.55 s for the base 1.8 s duration); timers longer
/// than the duration clamp at the full 12 px offset (already-armed frames)
/// and settled/expired/negative timers return 0.0. Always finite, bounded
/// `0.0..=EQUIP_TOAST_SLIDE_PX`, non-decreasing as `timer` grows toward
/// `duration`, deterministic. Pure.
/// Legacy linear curve kept for compatibility and tests; runtime `update_hud`
/// uses [`equip_toast_slide_px_eased`].
#[allow(dead_code)] // legacy linear equip-toast slide curve kept for compatibility and tests; runtime uses equip_toast_slide_px_eased
pub fn equip_toast_slide_px(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0);
    EQUIP_TOAST_SLIDE_PX * (1.0 - t)
}

/// Eased runtime vertical settle-slide offset (HUD px, positive = downward /
/// below rest) of the equip toast at remaining `timer` seconds out of
/// `duration`: same guards as [`equip_toast_slide_px`] (non-finite `timer`
/// or `duration`, or non-positive `duration`, returns 0.0). Otherwise
/// `elapsed = (duration - timer).max(0.0)`,
/// `t = (elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0)`, `rest = 1.0 - t`,
/// and the quadratic ease-out returns `EQUIP_TOAST_SLIDE_PX * rest * rest`.
/// Shares the exact arm offset [`EQUIP_TOAST_SLIDE_PX`] (12 px, including
/// over-armed timers `timer > duration`) and the 0 px rest value once
/// `elapsed >= EQUIP_TOAST_POP_S` with the legacy linear
/// [`equip_toast_slide_px`], but settles faster right after arming and eases
/// out with zero slope at the end of the pop window (at elapsed
/// `EQUIP_TOAST_POP_S * 0.25` -> 6.75 px vs legacy 9.0 px, at 0.5 -> 3.0 px
/// vs legacy 6.0 px, at 0.75 -> 0.75 px vs legacy 3.0 px). Always finite,
/// bounded `0.0..=EQUIP_TOAST_SLIDE_PX`, non-increasing as `elapsed` grows
/// (non-decreasing as `timer` grows toward `duration`), deterministic. Pure.
pub fn equip_toast_slide_px_eased(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    EQUIP_TOAST_SLIDE_PX * rest * rest
}

/// Upward exit-float offset (HUD px, positive = upward drift, applied by
/// subtracting from `UiTransform.translation` y because negative Y is upward
/// on screen) of the equip toast during its fade-out tail at remaining
/// `timer` seconds: non-finite `timer` returns 0.0 (no drift); otherwise
/// `remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S)` and returns
/// `EQUIP_TOAST_EXIT_PX * (1.0 - remaining / EQUIP_TOAST_FADE_S)`, so the
/// toast holds its resting height while `timer >= EQUIP_TOAST_FADE_S` and
/// drifts linearly upward from 0 to `EQUIP_TOAST_EXIT_PX` (6 px) as the
/// timer runs from the start of the fade tail down to 0 (clamping at 6 px
/// for negative timers). Always finite, bounded `0.0..=EQUIP_TOAST_EXIT_PX`,
/// non-increasing as `timer` grows, deterministic. Pure.
/// Legacy linear curve kept for compatibility and tests; runtime `update_hud`
/// uses [`equip_toast_exit_px_eased`].
#[allow(dead_code)] // legacy linear equip-toast exit-float curve kept for compatibility and tests; runtime uses equip_toast_exit_px_eased
pub fn equip_toast_exit_px(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S);
    EQUIP_TOAST_EXIT_PX * (1.0 - remaining / EQUIP_TOAST_FADE_S)
}

/// Eased runtime upward exit-float offset (HUD px, positive = upward drift,
/// subtracted from the settle slide on `UiTransform.translation` y) of the
/// equip toast during its fade-out tail at remaining `timer` seconds:
/// non-finite `timer` returns 0.0; otherwise
/// `remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S)`,
/// `f = (1.0 - remaining / EQUIP_TOAST_FADE_S).clamp(0.0, 1.0)`, and the
/// cubic smoothstep `s = f * f * (3.0 - 2.0 * f)` returns
/// `EQUIP_TOAST_EXIT_PX * s`. Shares the exact hold value 0 px while
/// `timer >= EQUIP_TOAST_FADE_S` (0.5 s) and the full 6 px expiry value at
/// `timer <= 0` (including negative timers) with the legacy linear
/// [`equip_toast_exit_px`], and matches it at the fade-tail midpoint
/// `timer = EQUIP_TOAST_FADE_S * 0.5` (3.0 px), but trails the linear ramp
/// in the first half of the tail (at `timer = 0.375`, `f = 0.25`:
/// 0.9375 px vs legacy 1.5 px) and leads it in the final quarter (at
/// `timer = 0.125`, `f = 0.75`: 5.0625 px vs legacy 4.5 px), with zero
/// velocity at the start and expiry of the tail. Always finite, bounded
/// `0.0..=EQUIP_TOAST_EXIT_PX`, non-increasing as `timer` grows,
/// deterministic. Pure.
pub fn equip_toast_exit_px_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S);
    let f = (1.0 - remaining / EQUIP_TOAST_FADE_S).clamp(0.0, 1.0);
    let s = f * f * (3.0 - 2.0 * f);
    EQUIP_TOAST_EXIT_PX * s
}

/// Font-size recede multiplier of the equip toast during its fade-out tail at
/// remaining `timer` seconds: non-finite `timer` returns 1.0 (no shrink);
/// otherwise `remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S)` and returns
/// `1.0 - EQUIP_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining /
/// EQUIP_TOAST_FADE_S)`, so the toast keeps full size while `timer >=
/// EQUIP_TOAST_FADE_S` (0.5 s) and recedes linearly to `1.0 -
/// EQUIP_TOAST_EXIT_SHRINK_FRAC` (0.90) as the timer runs from the start of
/// the fade tail down to 0 (clamping at 0.90 for negative timers).
/// Multiplied with the runtime eased [`equip_toast_font_size_for_eased`]`(timer,
/// duration, weapon_id)` pop when driving the pooled node's `FontSize`
/// (the legacy linear [`equip_toast_font_size_for`] stays unchanged for
/// compatibility and tests).
/// Always finite, bounded `[1.0 - EQUIP_TOAST_EXIT_SHRINK_FRAC, 1.0]`
/// (0.90..=1.0), positive, non-decreasing as `timer` grows, deterministic.
/// Pure.
/// Legacy linear curve kept for compatibility and tests; runtime `update_hud`
/// uses [`equip_toast_exit_shrink_scale_eased`].
#[allow(dead_code)] // legacy linear equip-toast exit-shrink curve kept for compatibility and tests; runtime uses equip_toast_exit_shrink_scale_eased
pub fn equip_toast_exit_shrink_scale(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S);
    1.0 - EQUIP_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining / EQUIP_TOAST_FADE_S)
}

/// Eased runtime font-size recede multiplier of the equip toast during its
/// fade-out tail at remaining `timer` seconds: non-finite `timer` returns
/// 1.0; otherwise `remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S)`,
/// `f = (1.0 - remaining / EQUIP_TOAST_FADE_S).clamp(0.0, 1.0)`, and the
/// cubic smoothstep `s = f * f * (3.0 - 2.0 * f)` returns `1.0 -
/// EQUIP_TOAST_EXIT_SHRINK_FRAC * s`. Shares the exact hold value 1.0 while
/// `timer >= EQUIP_TOAST_FADE_S` (0.5 s), the full recede `1.0 -
/// EQUIP_TOAST_EXIT_SHRINK_FRAC` (0.90) at `timer <= 0`, and the midpoint
/// `timer = EQUIP_TOAST_FADE_S * 0.5` (0.95) with the legacy linear
/// [`equip_toast_exit_shrink_scale`], but recedes less in the first half of
/// the tail (at `timer = 0.375`, `f = 0.25`: 0.984375 vs legacy 0.975) and
/// more in the final quarter (at `timer = 0.125`, `f = 0.75`: 0.915625 vs
/// legacy 0.925), with zero shrink velocity at the start and expiry of the
/// tail. Composed with the runtime eased [`equip_toast_font_size_for_eased`]
/// pop (the legacy linear [`equip_toast_font_size_for`] stays unchanged for
/// compatibility and tests) when driving the pooled node's `FontSize`.
/// Always finite, bounded `[1.0 - EQUIP_TOAST_EXIT_SHRINK_FRAC, 1.0]`
/// (0.90..=1.0), positive, non-decreasing as `timer` grows, deterministic.
/// Pure.
pub fn equip_toast_exit_shrink_scale_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, EQUIP_TOAST_FADE_S);
    let f = (1.0 - remaining / EQUIP_TOAST_FADE_S).clamp(0.0, 1.0);
    let s = f * f * (3.0 - 2.0 * f);
    1.0 - EQUIP_TOAST_EXIT_SHRINK_FRAC * s
}

/// Single-line equip toast label: `EQUIPPED  {WEAPON NAME}` with the name
/// upper-cased and two spaces after the verb (matches the zone banner's
/// spacing style). Pure (unit-tested).
pub fn equip_toast_line(weapon_name: &str) -> String {
    format!("EQUIPPED  {}", weapon_name.to_uppercase())
}

/// Fire-mode label for the equip toast stats line, upper-cased to match
/// the toast style: `AUTO` when `automatic`, otherwise `SEMI` (the
/// floor-loot pickup prompt uses the lower-case
/// `crate::game::fire_mode_label` wording instead). ASCII, deterministic.
/// Pure.
pub fn equip_toast_mode_label(automatic: bool) -> &'static str {
    if automatic { "AUTO" } else { "SEMI" }
}

/// Sanitised reload time (seconds) for the equip toast stats line:
/// delegates to [`crate::game::pickup_prompt_reload_s`] so the equip toast
/// and the floor-loot pickup prompt agree (positive finite pass through;
/// zero, negative, non-finite or NaN -> 0.0). Always finite and
/// non-negative. Pure.
pub fn equip_toast_reload_s(reload_s: f32) -> f32 {
    crate::game::pickup_prompt_reload_s(reload_s)
}

/// Sanitised headshot multiplier for the equip toast stats line:
/// delegates to [`crate::game::pickup_prompt_headshot_mult`] so the equip
/// toast and the floor-loot pickup prompt agree (non-finite -> 1.0,
/// clamped `1.0..=10.0`). Always finite. Pure.
pub fn equip_toast_headshot_mult(headshot_mult: f32) -> f32 {
    crate::game::pickup_prompt_headshot_mult(headshot_mult)
}

/// Equip toast label with weapon stats: `EQUIPPED  {NAME}  ({mag} MAG,
/// {dmg:.0} DMG, {MODE}, {reload:.1}S RELOAD, {hs:.1}X HEAD)` where `{NAME}`
/// is trimmed and upper-cased via [`equip_toast_line`] (blank names fall
/// back to the trimmed weapon id), `MODE` is `AUTO`/`SEMI` from
/// [`equip_toast_mode_label`], `{reload:.1}` is the sanitised reload time
/// from [`equip_toast_reload_s`], and `hs` is the sanitised headshot
/// multiplier from [`equip_toast_headshot_mult`]. The stats suffix stays in
/// sync with the floor-loot pickup prompt (`crate::game::loot_pickup_prompt`),
/// which renders the same fields in its own lower-case wording. Total
/// damage per shot is `damage * pellets` with pellets treated as at least 1;
/// non-finite or non-positive damage and overflowing products collapse to 0
/// so the output never contains NaN/inf. Always single-line ASCII,
/// deterministic. Pure.
pub fn equip_toast_stats_line(def: &shared::data::WeaponDef) -> String {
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
    let reload = equip_toast_reload_s(def.reload_s);
    let hs = equip_toast_headshot_mult(def.headshot_mult);
    format!(
        "{}  ({} MAG, {dmg:.0} DMG, {}, {reload:.1}S RELOAD, {hs:.1}X HEAD)",
        equip_toast_line(label),
        def.mag_size,
        equip_toast_mode_label(def.automatic),
    )
}

/// Text colour for the bottom-centre equip toast: the equipped
/// `weapon_id`'s tracer base tint (`crate::game::tracer_tint(..).base`,
/// sRGB) with the given `alpha`. Non-finite `alpha` collapses to 0.0 and
/// finite alpha clamps to `0.0..=1.0`, so the output is always finite.
/// Unknown/empty ids fall back to the rifle amber tint. This is the base /
/// trough tint; [`equip_toast_color_at`] composes it with the synced tint
/// breath. Pure.
pub fn equip_toast_color(weapon_id: &str, alpha: f32) -> Color {
    let base = crate::game::tracer_tint(weapon_id).base;
    let a = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        0.0
    };
    Color::srgba(base[0], base[1], base[2], a)
}

/// sRGB tint of the equip toast for `weapon_id` at time `t` seconds: starts
/// from the weapon's base tracer tint (`crate::game::tracer_tint(weapon_id).base`)
/// and gently brightens toward white `[1.0, 1.0, 1.0]` in sync with the
/// weapon's own pulse rate [`equip_toast_pulse_rate_for`]`(weapon_id)` via
/// `s = 0.5 + 0.5 * sin(t * rate)`: each channel is `base + (1.0 - base) *
/// EQUIP_TOAST_TINT_CREST_PULL * s`, so at the pulse trough the base weapon
/// tint is unchanged and at the crest it is 35% lighter. Non-finite `t`
/// returns the base tint exactly. Always finite, every channel in `0.0..=1.0`,
/// deterministic. Pure.
pub fn equip_toast_tint_at(weapon_id: &str, t: f32) -> [f32; 3] {
    let base = crate::game::tracer_tint(weapon_id).base;
    if !t.is_finite() {
        return base;
    }
    let s = 0.5 + 0.5 * (t * equip_toast_pulse_rate_for(weapon_id)).sin();
    let k = EQUIP_TOAST_TINT_CREST_PULL * s;
    [
        base[0] + (1.0 - base[0]) * k,
        base[1] + (1.0 - base[1]) * k,
        base[2] + (1.0 - base[2]) * k,
    ]
}

/// Colour of the equip toast for `weapon_id` at opacity `alpha` and time `t`
/// seconds: [`equip_toast_tint_at`]`(weapon_id, t)` RGB composed with the
/// guarded alpha of [`equip_toast_color`]`(weapon_id, alpha)` (non-finite or
/// negative alpha -> 0.0, finite alpha clamps to `0.0..=1.0`). Delegates the
/// alpha guard to [`equip_toast_color`] so the result is always finite and
/// never opaque above 1.0. Pure.
pub fn equip_toast_color_at(weapon_id: &str, alpha: f32, t: f32) -> Color {
    let base = equip_toast_color(weapon_id, alpha).to_srgba();
    let tint = equip_toast_tint_at(weapon_id, t);
    Color::srgba(tint[0], tint[1], tint[2], base.alpha)
}

/// Whether the lobby state transition from `prev_lobby_state` to
/// `cur_lobby_state` is the countdown -> live handover that arms the
/// match-start "FIGHT!" banner. True only for `1 -> 2` (lobby -> countdown
/// `0 -> 1`, match end/reset `2 -> 0`/`2 -> 1` and same-state frames all
/// return false). Pure, no alloc (unit-tested).
pub fn match_started(prev_lobby_state: u8, cur_lobby_state: u8) -> bool {
    prev_lobby_state == 1 && cur_lobby_state == 2
}

/// Opacity of the match-start "FIGHT!" banner at `timer` seconds remaining
/// out of a total `duration`.
///
/// Returns 0 when the timer is non-positive or either input is non-finite
/// or non-positive. Otherwise full 1.0 while `timer >= FIGHT_BANNER_FADE_S`
/// and linear fade `(timer / FIGHT_BANNER_FADE_S).clamp(0.0, 1.0)` to 0 at
/// timer 0, capped by `(duration / FIGHT_BANNER_FADE_S).clamp(0.0, 1.0)`
/// so a short duration can never show more opacity than its lifetime
/// allows. Always within `0.0..=1.0` and non-decreasing in `timer` on
/// `(0, FIGHT_BANNER_FADE_S]`. Pure, no alloc.
pub fn fight_banner_alpha(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return 0.0;
    }
    let fade = (timer / FIGHT_BANNER_FADE_S).clamp(0.0, 1.0);
    let cap = (duration / FIGHT_BANNER_FADE_S).clamp(0.0, 1.0);
    fade.min(cap)
}

/// Animated alpha for the match-start "FIGHT!" banner: the fade envelope
/// [`fight_banner_alpha`]`(timer, duration)` multiplied by a breathing
/// factor in [`FIGHT_BANNER_PULSE_MIN`, 1.0] driven by
/// `s = 0.5 + 0.5 * sin(t * FIGHT_BANNER_PULSE_RAD_PER_S)` (non-finite `t`
/// uses `0.0` -> midpoint factor). Returns `0.0` when the envelope is zero
/// (hidden/expired/invalid), so it always respects the fade tail and is
/// bounded `0.0..=1.0`. Finite and deterministic. Pure.
pub fn fight_banner_pulse_alpha(timer: f32, duration: f32, t: f32) -> f32 {
    let base = fight_banner_alpha(timer, duration);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * FIGHT_BANNER_PULSE_RAD_PER_S).sin();
    base * (FIGHT_BANNER_PULSE_MIN + (1.0 - FIGHT_BANNER_PULSE_MIN) * s)
}

/// Font size (px) for the match-start "FIGHT!" banner at remaining
/// `timer` seconds out of `duration`: non-finite or non-positive inputs
/// return [`FIGHT_BANNER_BASE_FONT_PX`] (84 px). Otherwise the banner age
/// is `elapsed = (duration - timer).max(0.0)` and
/// `t = (1.0 - elapsed / FIGHT_BANNER_POP_S).clamp(0.0, 1.0)`, returning
/// `FIGHT_BANNER_BASE_FONT_PX * (1.0 + FIGHT_BANNER_POP_SCALE_AMP * t)` -
/// peak 105 px right at match start (timer == duration), decaying linearly
/// to 84 px over [`FIGHT_BANNER_POP_S`] and resting there afterwards.
/// Bounded `84.0..=105.0`, finite and deterministic. Pure.
/// Legacy linear curve kept for compatibility and tests; runtime `update_hud`
/// uses [`fight_banner_font_size_eased`].
#[allow(dead_code)] // legacy linear fight-banner pop curve kept for compatibility and tests; runtime uses fight_banner_font_size_eased
pub fn fight_banner_font_size(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return FIGHT_BANNER_BASE_FONT_PX;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (1.0 - elapsed / FIGHT_BANNER_POP_S).clamp(0.0, 1.0);
    FIGHT_BANNER_BASE_FONT_PX * (1.0 + FIGHT_BANNER_POP_SCALE_AMP * t)
}

/// Eased runtime font size (px) for the match-start "FIGHT!" banner at
/// remaining `timer` seconds out of `duration`: identical guards to
/// [`fight_banner_font_size`] (non-finite or non-positive `timer` or
/// `duration` returns [`FIGHT_BANNER_BASE_FONT_PX`], 84 px). Otherwise the
/// banner age is `elapsed = (duration - timer).max(0.0)`,
/// `t = (1.0 - elapsed / FIGHT_BANNER_POP_S).clamp(0.0, 1.0)`, and the
/// quadratic ease `s = t * t` returns
/// `FIGHT_BANNER_BASE_FONT_PX * (1.0 + FIGHT_BANNER_POP_SCALE_AMP * s)`. Shares
/// the exact 105 px arm peak with the legacy linear curve
/// [`fight_banner_font_size`] (`timer >= duration` clamps elapsed to 0 so
/// `t = 1`) and the 84 px settled value (`elapsed >= FIGHT_BANNER_POP_S`,
/// i.e. `timer` at or below `duration - FIGHT_BANNER_POP_S`), but settles
/// faster right after the banner arms, stays strictly inside the legacy curve
/// between the endpoints, and eases out with zero slope as the pop window
/// ends (e.g. 89.25 px at elapsed 0.15 s, 95.8125 px at elapsed 0.075 s,
/// 85.3125 px at elapsed 0.225 s). Bounded `84.0..=105.0`, finite,
/// non-decreasing as `timer` grows toward `duration` (non-increasing as the
/// banner ages), deterministic. Pure.
pub fn fight_banner_font_size_eased(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || timer <= 0.0 || duration <= 0.0 {
        return FIGHT_BANNER_BASE_FONT_PX;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (1.0 - elapsed / FIGHT_BANNER_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    FIGHT_BANNER_BASE_FONT_PX * (1.0 + FIGHT_BANNER_POP_SCALE_AMP * s)
}

/// Vertical settle-slide offset (HUD px, positive = downward / below the
/// resting spot, written directly to `UiTransform.translation` y because
/// screen Y grows downward) of the match-start "FIGHT!" banner at remaining
/// `timer` seconds of `duration`: non-finite `timer` or `duration`, or
/// non-positive `duration`, returns 0.0 (settled); otherwise `elapsed =
/// (duration - timer).max(0.0)` and `t = (elapsed / FIGHT_BANNER_POP_S).clamp(0.0,
/// 1.0)`, returning `FIGHT_BANNER_SLIDE_PX * (1.0 - t)`. At arm
/// (`timer = duration`) the banner starts `FIGHT_BANNER_SLIDE_PX` (14 px)
/// below rest and rises linearly to 0 by the end of [`FIGHT_BANNER_POP_S`]
/// (timer `duration - FIGHT_BANNER_POP_S` = 0.6 s for the base 0.9 s
/// duration); timers longer than the duration clamp at the full 14 px
/// offset (already-armed frames) and settled/expired/negative timers return
/// 0.0. Always finite, bounded `0.0..=FIGHT_BANNER_SLIDE_PX`, non-decreasing
/// as `timer` grows toward `duration`, deterministic. Pure.
pub fn fight_banner_slide_px(timer: f32, duration: f32) -> f32 {
    if !timer.is_finite() || !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    let elapsed = (duration - timer).max(0.0);
    let t = (elapsed / FIGHT_BANNER_POP_S).clamp(0.0, 1.0);
    FIGHT_BANNER_SLIDE_PX * (1.0 - t)
}

/// Upward exit-float offset (HUD px, positive = upward drift, applied by
/// subtracting from `UiTransform.translation` y because negative Y is upward
/// on screen) of the match-start "FIGHT!" banner during its fade-out tail
/// at remaining `timer` seconds: non-finite `timer` returns 0.0 (no drift);
/// otherwise `remaining = timer.clamp(0.0, FIGHT_BANNER_FADE_S)` and returns
/// `FIGHT_BANNER_EXIT_PX * (1.0 - remaining / FIGHT_BANNER_FADE_S)`, so the
/// banner holds its resting height while `timer >= FIGHT_BANNER_FADE_S` and
/// drifts linearly upward from 0 to `FIGHT_BANNER_EXIT_PX` (6 px) as the
/// timer runs from the start of the fade tail down to 0 (clamping at 6 px
/// for negative timers). Always finite, bounded `0.0..=FIGHT_BANNER_EXIT_PX`,
/// non-increasing as `timer` grows, deterministic. Pure.
pub fn fight_banner_exit_px(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, FIGHT_BANNER_FADE_S);
    FIGHT_BANNER_EXIT_PX * (1.0 - remaining / FIGHT_BANNER_FADE_S)
}

/// Font-size recede multiplier of the match-start "FIGHT!" banner during its
/// fade-out tail at remaining `timer` seconds: non-finite `timer` returns 1.0
/// (no shrink); otherwise `remaining = timer.clamp(0.0, FIGHT_BANNER_FADE_S)`
/// and returns `1.0 - FIGHT_BANNER_EXIT_SHRINK_FRAC * (1.0 - remaining /
/// FIGHT_BANNER_FADE_S)`, so the banner keeps full size while `timer >=
/// FIGHT_BANNER_FADE_S` (0.35 s) and recedes linearly to `1.0 -
/// FIGHT_BANNER_EXIT_SHRINK_FRAC` (0.90) as the timer runs from the start of
/// the fade tail down to 0 (clamping at 0.90 for negative timers).
/// Multiplied with the eased [`fight_banner_font_size_eased`]`(timer, duration)`
/// pop when driving the pooled node's `FontSize`. Always finite, bounded
/// `[1.0 - FIGHT_BANNER_EXIT_SHRINK_FRAC, 1.0]` (0.90..=1.0), positive,
/// non-decreasing as `timer` grows, deterministic. Pure.
pub fn fight_banner_exit_shrink_scale(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, FIGHT_BANNER_FADE_S);
    1.0 - FIGHT_BANNER_EXIT_SHRINK_FRAC * (1.0 - remaining / FIGHT_BANNER_FADE_S)
}

/// sRGB tint of the match-start "FIGHT!" banner at time `t` seconds: a sine
/// tint breath in sync with [`fight_banner_pulse_alpha`] via
/// `s = 0.5 + 0.5 * sin(t * FIGHT_BANNER_PULSE_RAD_PER_S)` (same phase, so
/// the alpha crest and brightest tint coincide), interpolating each channel
/// from [`FIGHT_BANNER_RGB`] (s = 0, trough) to [`FIGHT_BANNER_TINT_CREST_RGB`]
/// (s = 1, crest). Non-finite `t` returns the base [`FIGHT_BANNER_RGB`] tint.
/// Always finite, every channel bounded between base and crest, periodic
/// with `TAU / FIGHT_BANNER_PULSE_RAD_PER_S`, deterministic. Pure.
pub fn fight_banner_tint_at(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return FIGHT_BANNER_RGB;
    }
    let s = 0.5 + 0.5 * (t * FIGHT_BANNER_PULSE_RAD_PER_S).sin();
    [
        FIGHT_BANNER_RGB[0] + (FIGHT_BANNER_TINT_CREST_RGB[0] - FIGHT_BANNER_RGB[0]) * s,
        FIGHT_BANNER_RGB[1] + (FIGHT_BANNER_TINT_CREST_RGB[1] - FIGHT_BANNER_RGB[1]) * s,
        FIGHT_BANNER_RGB[2] + (FIGHT_BANNER_TINT_CREST_RGB[2] - FIGHT_BANNER_RGB[2]) * s,
    ]
}

/// Colour of the match-start "FIGHT!" banner at remaining `timer` seconds
/// out of `duration` and time `t`: [`fight_banner_tint_at`]`(t)` RGB composed
/// with the alpha of [`fight_banner_pulse_alpha`]`(timer, duration, t)` (0.0
/// when hidden/expired/invalid). Always finite. Pure.
pub fn fight_banner_color_at(timer: f32, duration: f32, t: f32) -> Color {
    let tint = fight_banner_tint_at(t);
    Color::srgba(
        tint[0],
        tint[1],
        tint[2],
        fight_banner_pulse_alpha(timer, duration, t),
    )
}

/// Scoreboard visibility rule: shown only while Tab is held during a live
/// match (`lobby_state == 2`; hidden in lobby, countdown and match-ended).
/// The HUD menu gate is applied separately in `update_hud`. Pure
/// (unit-tested).
pub fn scoreboard_visible(tab_held: bool, match_live: bool) -> bool {
    tab_held && match_live
}

/// Combined HUD visibility rule: the in-game HUD (panels, texts, crosshair,
/// kill feed, banners, vignette, debug/help overlays and nameplates) is shown
/// only when no menu screen is open and the player has not toggled it off
/// with F10. Pure (unit-tested).
pub fn hud_visible(menu_open: bool, hud_hidden: bool) -> bool {
    !(menu_open || hud_hidden)
}

/// Whether the cursor-unlocked resume hint should show: only while a live
/// match is running (`live`), the local player is alive, the cursor is
/// unlocked (`!locked`), and neither the menu nor the F10 HUD toggle is
/// hiding the HUD. Pure.
pub fn resume_hint_visible(
    menu_open: bool,
    hud_hidden: bool,
    locked: bool,
    live: bool,
    alive: bool,
) -> bool {
    !menu_open && !hud_hidden && !locked && live && alive
}

/// Warm amber base colour of the cursor-unlocked resume hint, matching the
/// spawn colour of the pooled [`ResumeHint`] root text node.
pub const RESUME_HINT_RGB: [f32; 3] = [1.0, 0.88, 0.45];

/// Angular rate in rad/s of the gentle alpha breathing applied to the
/// cursor-unlocked resume hint while it is visible.
pub const RESUME_HINT_PULSE_RATE: f32 = 3.0;

/// Trough opacity of the resume hint's alpha breath; the crest is full
/// opacity (`1.0`).
pub const RESUME_HINT_PULSE_MIN_ALPHA: f32 = 0.65;

/// Opacity in `RESUME_HINT_PULSE_MIN_ALPHA..=1.0` for the cursor-unlocked
/// resume hint at time `t` seconds:
/// `MIN + (1 - MIN) * (0.5 + 0.5 * sin(t * RESUME_HINT_PULSE_RATE))`.
/// Non-finite `t` returns `1.0` (steady full opacity). Finite, bounded and
/// deterministic. Pure.
pub fn resume_hint_alpha(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let s = 0.5 + 0.5 * (t * RESUME_HINT_PULSE_RATE).sin();
    RESUME_HINT_PULSE_MIN_ALPHA + (1.0 - RESUME_HINT_PULSE_MIN_ALPHA) * s
}

/// Text colour for the cursor-unlocked resume hint at time `t` seconds:
/// [`RESUME_HINT_RGB`] with alpha [`resume_hint_alpha`]`(t)`. Always finite;
/// non-finite `t` yields full opacity. Pure.
pub fn resume_hint_color(t: f32) -> Color {
    Color::srgba(
        RESUME_HINT_RGB[0],
        RESUME_HINT_RGB[1],
        RESUME_HINT_RGB[2],
        resume_hint_alpha(t),
    )
}

/// Text of the H toggled in-game help overlay, with the rebindable movement
/// and action keys spliced in from `bindings`. The fixed utility-key line
/// lists `F10: HUD  F11: fullscreen  F12: screenshot` in that order, and the
/// final line lists the graphics/audio hotkeys `F2 quality  F3 AA  F4 CAS
/// F5 wireframe  F6 fog  F7 mute  F8 audio debug` in that order. Pure.
pub fn help_overlay_text(bindings: &KeyBindings) -> String {
    format!(
        "move {:?}/{:?}/{:?}/{:?}  jump {:?}  slide {:?}  sprint {:?}\ngrapple RMB/{:?}  fire LMB  reload {:?}\nweapons 1/2/3  Q: prev weapon  E: pick up loot  hold Tab: scoreboard\nclick: lock mouse  Esc: unlock  {:?}: debug  {:?}: help  F10: HUD  F11: fullscreen  F12: screenshot\ngfx: F2 quality  F3 AA  F4 CAS  F5 wireframe  F6 fog  F7 mute  F8 audio debug",
        bindings.forward,
        bindings.back,
        bindings.left,
        bindings.right,
        bindings.jump,
        bindings.slide,
        bindings.sprint,
        bindings.grapple_alt,
        bindings.reload,
        bindings.debug,
        bindings.help,
    )
}

/// Finite, non-negative display value: NaN, infinities and negatives
/// collapse to `0.0` so formatting never yields `NaN`/`inf`/`-`.
fn safe_nonneg(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// Lines of the Tab-held scoreboard overlay. Pure and deterministic (no
/// Bevy resources); rows are plain printable ASCII:
///
/// - header: `SCOREBOARD  ALIVE {alive}/{total}  ZONE R{radius}m  NEXT
///   {mm}:{ss}` (time remaining until the next zone shrink)
/// - local row: `YOU  HP {hp}/{max}  SH {shield}/{max_shield}  KILLS
///   {kills}` while alive, else `YOU  OUT`
/// - one row per remote, sorted by id ascending: `#{id}  {hp}/{max}  SH
///   {shield}/{max_shield}` when `hp > 0`, else `#{id}  OUT` (a dead
///   remote's shield value is ignored; shields are whole `u8` snapshots)
///
/// Health, max health, shield, max shield and zone radius are rounded to
/// whole numbers; non-finite or negative inputs fall back to `0` (shield
/// uses the same `safe_nonneg` + `round` sanitization as health), so the
/// output is always finite and can never panic.
///
/// `zone_next_s` (seconds until the next zone shrink) is clamped to be
/// finite and non-negative, then truncated to whole seconds and split into
/// `mm:ss` with the same convention as `format_status`'s `ZONE` timer,
/// i.e. `75.0 -> "1:15"`, `59.9 -> "0:59"`, `0.0 -> "0:00"`.
#[allow(clippy::too_many_arguments)] // flat pure helper: one scalar per HUD field
pub fn scoreboard_rows(
    remotes: &[(u16, u8, u8)],
    local_hp: f32,
    local_shield: f32,
    local_alive: bool,
    local_kills: u32,
    max_health: f32,
    max_shield: f32,
    zone_radius: f32,
    zone_next_s: f32,
    alive: u32,
    total: u32,
) -> Vec<String> {
    let max_hp = safe_nonneg(max_health).round();
    let max_sh = safe_nonneg(max_shield).round();
    let radius = safe_nonneg(zone_radius).round();
    let next = if zone_next_s.is_finite() {
        zone_next_s.max(0.0)
    } else {
        0.0
    };
    let mm = (next as u32) / 60;
    let ss = (next as u32) % 60;
    let mut rows = Vec::with_capacity(remotes.len() + 2);
    rows.push(format!(
        "SCOREBOARD  ALIVE {alive}/{total}  ZONE R{radius:.0}m  NEXT {mm}:{ss:02}"
    ));
    if local_alive {
        let hp = safe_nonneg(local_hp).round();
        let sh = safe_nonneg(local_shield).round();
        rows.push(format!(
            "YOU  HP {hp:.0}/{max_hp:.0}  SH {sh:.0}/{max_sh:.0}  KILLS {local_kills}"
        ));
    } else {
        rows.push("YOU  OUT".to_string());
    }
    let mut sorted: Vec<(u16, u8, u8)> = remotes.to_vec();
    sorted.sort_unstable_by_key(|(id, _, _)| *id);
    for (id, hp, shield) in sorted {
        if hp > 0 {
            rows.push(format!("#{id}  {hp}/{max_hp:.0}  SH {shield}/{max_sh:.0}"));
        } else {
            rows.push(format!("#{id}  OUT"));
        }
    }
    rows
}

/// Red vignette alpha: damage flash decays in `flash`; below the low-HP
/// threshold a slow pulse. Pure (unit-tested).
fn vignette_alpha(hp_frac: f32, flash: f32, t: f32) -> f32 {
    let flash_a = flash.clamp(0.0, 1.0) * 0.35;
    let low_a = if hp_frac < LOW_HP_FRAC && hp_frac > 0.0 {
        let depth = 1.0 - (hp_frac / LOW_HP_FRAC).clamp(0.0, 1.0);
        (0.10 + 0.22 * depth) * (0.75 + 0.25 * (t * 5.0).sin())
    } else {
        0.0
    };
    flash_a.max(low_a).clamp(0.0, 0.5)
}

/// RGB tint of the red damage vignette.
///
/// Sanitises inputs like [`vignette_rgba`] (non-finite hp -> 1.0, flash ->
/// 0.0, t -> 0.0; finite values clamped to 0..=1). Outside the low-HP range
/// (`hp_frac < LOW_HP_FRAC && hp_frac > 0.0`) the tint is the flat
/// [`VIGNETTE_RED_RGB`]. Inside it, the pulse phase
/// `pulse = 0.5 + 0.5 * sin(t * 5.0)` (same 5.0 rad/s rate as
/// [`vignette_alpha`]) warms the tint linearly toward
/// [`VIGNETTE_LOW_PULSE_RGB`] with weight
/// `pulse * ((low_a - flash_a) / low_a).clamp(0.0, 1.0)` using the same
/// `low_a` and `flash_a` as [`vignette_alpha`]: at a fresh hit flash that
/// dominates the low pulse the weight is 0 (pure red), decaying to `pulse`
/// once the flash is gone. Pure, finite, bounded 0..=1, deterministic.
pub fn vignette_red_tint(hp_frac: f32, flash: f32, t: f32) -> [f32; 3] {
    let hp_frac = if hp_frac.is_finite() {
        hp_frac.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let flash = if flash.is_finite() {
        flash.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = if t.is_finite() { t } else { 0.0 };
    let mut tint = VIGNETTE_RED_RGB;
    if hp_frac < LOW_HP_FRAC && hp_frac > 0.0 {
        let depth = 1.0 - (hp_frac / LOW_HP_FRAC).clamp(0.0, 1.0);
        let pulse = 0.5 + 0.5 * (t * 5.0).sin();
        let low_a = (0.10 + 0.22 * depth) * (0.75 + 0.25 * (t * 5.0).sin());
        let flash_a = flash * 0.35;
        let w = if low_a > 0.0 {
            pulse * ((low_a - flash_a) / low_a).clamp(0.0, 1.0)
        } else {
            0.0
        };
        for i in 0..3 {
            tint[i] = VIGNETTE_RED_RGB[i] + (VIGNETTE_LOW_PULSE_RGB[i] - VIGNETTE_RED_RGB[i]) * w;
        }
    }
    tint
}

/// Damage flash trigger: true when `cur` dropped by more than
/// [`SHIELD_HIT_DROP`] relative to `prev`. NaN-safe (any NaN compares
/// false, so it never fires on missing data). Pure (unit-tested).
fn hit_flash(cur: f32, prev: f32) -> bool {
    cur < prev - SHIELD_HIT_DROP
}

/// Vignette colour `[r, g, b, a]` (sRGB channels).
///
/// The red alpha is the existing [`vignette_alpha`] core (health flash up
/// to 0.35, low-HP pulse up to 0.32). A shield hit adds a blue alpha
/// scaled from `shield_flash` up to [`VIGNETTE_SHIELD_ALPHA`] (0.28).
/// Whichever alpha is larger picks the tint, so red always dominates when
/// health damage is flashing (0.35 > 0.28) and the frame stays fully
/// transparent when neither is active. Every input is sanitised: non-finite
/// values fall back to the neutral (no-flash, full-HP, t = 0) case and the
/// returned channels are always finite in `0.0..=1.0`. Pure, no alloc.
fn vignette_rgba(hp_frac: f32, hp_flash: f32, shield_flash: f32, t: f32) -> [f32; 4] {
    let hp_frac = if hp_frac.is_finite() {
        hp_frac.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let hp_flash = if hp_flash.is_finite() {
        hp_flash.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let shield_flash = if shield_flash.is_finite() {
        shield_flash.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = if t.is_finite() { t } else { 0.0 };
    let red_a = vignette_alpha(hp_frac, hp_flash, t);
    let blue_a = (shield_flash * VIGNETTE_SHIELD_ALPHA).clamp(0.0, 0.5);
    if red_a >= blue_a {
        let tint = vignette_red_tint(hp_frac, hp_flash, t);
        [tint[0], tint[1], tint[2], red_a]
    } else {
        [
            VIGNETTE_BLUE_RGB[0],
            VIGNETTE_BLUE_RGB[1],
            VIGNETTE_BLUE_RGB[2],
            blue_a,
        ]
    }
}

/// Big countdown number from time spent in lobby state 1. Pure.
fn countdown_num(elapsed: f32, total: f32) -> u32 {
    let remain = (total - elapsed.max(0.0)).ceil() as i64;
    remain.clamp(1, total.ceil() as i64).max(1) as u32
}

/// Font size (px) for the big centre countdown number at remaining pop
/// timer seconds: non-finite or non-positive timers return
/// [`COUNTDOWN_BASE_FONT_PX`] (92 px); otherwise
/// `t = (pop_timer / COUNTDOWN_POP_S).clamp(0.0, 1.0)` and the size is
/// `COUNTDOWN_BASE_FONT_PX * (1.0 + COUNTDOWN_POP_SCALE_AMP * t)` -
/// peak 112.24 px right when the tick changes, decaying linearly to
/// 92 px over [`COUNTDOWN_POP_S`]. Bounded `92.0..=112.24`, finite and
/// deterministic. Pure.
#[allow(dead_code)] // legacy linear countdown curve kept for compatibility and tests; runtime uses countdown_font_size_eased
pub fn countdown_font_size(pop_timer: f32) -> f32 {
    if !pop_timer.is_finite() || pop_timer <= 0.0 {
        return COUNTDOWN_BASE_FONT_PX;
    }
    let t = (pop_timer / COUNTDOWN_POP_S).clamp(0.0, 1.0);
    COUNTDOWN_BASE_FONT_PX * (1.0 + COUNTDOWN_POP_SCALE_AMP * t)
}

/// Eased font size (px) for the big centre countdown number at remaining pop
/// timer seconds: same guards as [`countdown_font_size`] (non-finite or
/// non-positive timers return [`COUNTDOWN_BASE_FONT_PX`], 92 px); otherwise
/// `t = (pop_timer / COUNTDOWN_POP_S).clamp(0.0, 1.0)` and `s = t * t`, and
/// the size is `COUNTDOWN_BASE_FONT_PX * (1.0 + COUNTDOWN_POP_SCALE_AMP * s)`,
/// with the same 112.24 px peak right when the tick changes, but dropping
/// faster than the legacy linear curve right after the tick and settling
/// back to 92 px with zero slope as the timer runs out over
/// [`COUNTDOWN_POP_S`]. Matches [`countdown_font_size`] at the endpoints
/// (`t = 0` and `t = 1`) and is strictly below it inside the window. At half
/// timer (`t = 0.5`, `s = 0.25`) the size is `97.06` px. Bounded
/// `92.0..=112.24`, finite and deterministic. Pure.
pub fn countdown_font_size_eased(pop_timer: f32) -> f32 {
    if !pop_timer.is_finite() || pop_timer <= 0.0 {
        return COUNTDOWN_BASE_FONT_PX;
    }
    let t = (pop_timer / COUNTDOWN_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    COUNTDOWN_BASE_FONT_PX * (1.0 + COUNTDOWN_POP_SCALE_AMP * s)
}

/// sRGB colour of the big centre countdown number at remaining pop-timer
/// seconds: non-finite or non-positive timers return [`COUNTDOWN_BASE_RGB`]
/// (resting gold); otherwise `t = (pop_timer / COUNTDOWN_POP_S).clamp(0.0,
/// 1.0)` and each channel interpolates linearly from [`COUNTDOWN_BASE_RGB`]
/// (t = 0, rest) to [`COUNTDOWN_POP_CREST_RGB`] (t = 1, the tick flash
/// peak), so the flash peaks right when the displayed tick changes, decays
/// linearly back to gold over [`COUNTDOWN_POP_S`], and clamps at the crest
/// for over-long timers. Always opaque, finite, each channel bounded between
/// base and crest, deterministic. Pure.
#[allow(dead_code)] // legacy linear countdown curve kept for compatibility and tests; runtime uses countdown_color_eased
pub fn countdown_color(pop_timer: f32) -> Color {
    if !pop_timer.is_finite() || pop_timer <= 0.0 {
        return Color::srgb(
            COUNTDOWN_BASE_RGB[0],
            COUNTDOWN_BASE_RGB[1],
            COUNTDOWN_BASE_RGB[2],
        );
    }
    let t = (pop_timer / COUNTDOWN_POP_S).clamp(0.0, 1.0);
    Color::srgb(
        COUNTDOWN_BASE_RGB[0] + (COUNTDOWN_POP_CREST_RGB[0] - COUNTDOWN_BASE_RGB[0]) * t,
        COUNTDOWN_BASE_RGB[1] + (COUNTDOWN_POP_CREST_RGB[1] - COUNTDOWN_BASE_RGB[1]) * t,
        COUNTDOWN_BASE_RGB[2] + (COUNTDOWN_POP_CREST_RGB[2] - COUNTDOWN_BASE_RGB[2]) * t,
    )
}

/// Eased sRGB colour of the big centre countdown number at remaining
/// pop-timer seconds: same guards as [`countdown_color`] (non-finite or
/// non-positive timers return [`COUNTDOWN_BASE_RGB`], resting gold);
/// otherwise `t = (pop_timer / COUNTDOWN_POP_S).clamp(0.0, 1.0)` and
/// `s = t * t`, with each channel interpolated as
/// `base + (crest - base) * s` from [`COUNTDOWN_BASE_RGB`] (rest) to
/// [`COUNTDOWN_POP_CREST_RGB`] (the tick flash crest at `t = 1`). The
/// quadratic ease matches the endpoints and crest peak of
/// [`countdown_color`] exactly, declines faster than the legacy linear flash
/// inside the window (`t^2 <= t`), and settles to resting gold with zero
/// slope as the timer runs out over [`COUNTDOWN_POP_S`]. At half timer
/// (`t = 0.5`, `s = 0.25`) each channel is `base + 0.25 * (crest - base)`.
/// Always opaque (alpha 1.0), finite, each channel bounded between base and
/// crest, deterministic. Pure.
pub fn countdown_color_eased(pop_timer: f32) -> Color {
    if !pop_timer.is_finite() || pop_timer <= 0.0 {
        return Color::srgb(
            COUNTDOWN_BASE_RGB[0],
            COUNTDOWN_BASE_RGB[1],
            COUNTDOWN_BASE_RGB[2],
        );
    }
    let t = (pop_timer / COUNTDOWN_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    Color::srgb(
        COUNTDOWN_BASE_RGB[0] + (COUNTDOWN_POP_CREST_RGB[0] - COUNTDOWN_BASE_RGB[0]) * s,
        COUNTDOWN_BASE_RGB[1] + (COUNTDOWN_POP_CREST_RGB[1] - COUNTDOWN_BASE_RGB[1]) * s,
        COUNTDOWN_BASE_RGB[2] + (COUNTDOWN_POP_CREST_RGB[2] - COUNTDOWN_BASE_RGB[2]) * s,
    )
}

/// Resting font size (px) of the bottom-right owned-weapon slot strip
/// ([`WeaponSlotsText`]), matching its spawn size. The strip pops above this
/// on each weapon change and settles back down to it over
/// [`WEAPON_SLOTS_POP_S`] via the runtime eased
/// [`weapon_slots_font_size_eased`] / [`weapon_slots_font_size_for_eased`]
/// curves (the legacy linear [`weapon_slots_font_size`] stays for
/// compatibility and tests).
pub const WEAPON_SLOTS_BASE_FONT_PX: f32 = 14.0;
/// Fractional extra font size applied to the bottom-right weapon slot strip
/// right when the equipped weapon changes (peak = `WEAPON_SLOTS_BASE_FONT_PX *
/// (1 + 0.35)` = 18.9 px), settling to 0 over
/// [`WEAPON_SLOTS_POP_S`]. Both the runtime eased
/// [`weapon_slots_font_size_eased`] and the legacy linear
/// [`weapon_slots_font_size`] share this peak, but the eased curve decays
/// quadratically. This 0.35 base amplitude (and the 18.9 px rifle peak) is
/// scaled per weapon by [`weapon_slots_pop_weapon_scale`] through
/// [`weapon_slots_font_size_for_eased`] (and the legacy linear
/// [`weapon_slots_font_size_for`]).
pub const WEAPON_SLOTS_POP_SCALE_AMP: f32 = 0.35;
/// Weapon-switch pop window (seconds) for the bottom-right slot strip: the
/// font-size pop settles from its peak back to
/// [`WEAPON_SLOTS_BASE_FONT_PX`] over this window. The runtime eased
/// [`weapon_slots_font_size_eased`] / [`weapon_slots_font_size_for_eased`]
/// curves decay quadratically (zero slope as the timer drains to 0), while
/// the legacy linear [`weapon_slots_font_size`] / [`weapon_slots_font_size_for`]
/// helpers decay linearly over the same window for compatibility and tests.
pub const WEAPON_SLOTS_POP_S: f32 = 0.25;

/// Font size (px) for the bottom-right owned-weapon slot strip at remaining
/// pop-timer seconds: non-finite or non-positive timers return
/// [`WEAPON_SLOTS_BASE_FONT_PX`] (14 px); otherwise
/// `t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0)` and the size is
/// `WEAPON_SLOTS_BASE_FONT_PX * (1.0 + WEAPON_SLOTS_POP_SCALE_AMP * t)` -
/// peak 18.9 px right when the weapon changes, decaying linearly to
/// 14 px over [`WEAPON_SLOTS_POP_S`]. Bounded `14.0..=18.9`, finite and
/// deterministic. Pure. Legacy linear curve kept for compatibility and tests;
/// runtime `update_hud` uses [`weapon_slots_font_size_eased`].
#[allow(dead_code)] // legacy linear weapon-slot pop curve kept for compatibility and tests; runtime uses weapon_slots_font_size_eased
pub fn weapon_slots_font_size(pop_timer: f32) -> f32 {
    if !pop_timer.is_finite() || pop_timer <= 0.0 {
        return WEAPON_SLOTS_BASE_FONT_PX;
    }
    let t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0);
    WEAPON_SLOTS_BASE_FONT_PX * (1.0 + WEAPON_SLOTS_POP_SCALE_AMP * t)
}

/// Eased runtime font size (px) for the bottom-right owned-weapon slot strip
/// at remaining pop-timer seconds: identical guards to
/// [`weapon_slots_font_size`] (non-finite or non-positive timers return
/// [`WEAPON_SLOTS_BASE_FONT_PX`], 14 px); otherwise
/// `t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0)` and the quadratic
/// ease `s = t * t`, returning
/// `WEAPON_SLOTS_BASE_FONT_PX * (1.0 + WEAPON_SLOTS_POP_SCALE_AMP * s)`.
/// Shares the exact 18.9 px full-window peak (`pop_timer >=
/// WEAPON_SLOTS_POP_S`) and 14 px settled value with the legacy linear curve
/// [`weapon_slots_font_size`], but settles faster right after the weapon
/// switch, stays strictly inside the legacy curve between the endpoints, and
/// eases out with zero slope as the timer drains to 0 (e.g. 15.225 px at half
/// the window). Bounded `14.0..=18.9`, finite, non-decreasing in `pop_timer`
/// (non-increasing as the timer counts down), deterministic. Pure.
pub fn weapon_slots_font_size_eased(pop_timer: f32) -> f32 {
    if !pop_timer.is_finite() || pop_timer <= 0.0 {
        return WEAPON_SLOTS_BASE_FONT_PX;
    }
    let t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    WEAPON_SLOTS_BASE_FONT_PX * (1.0 + WEAPON_SLOTS_POP_SCALE_AMP * s)
}

/// Per-weapon amplitude scale for the owned-weapon slot strip's switch
/// punch: sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.85, rifle and
/// unknown/empty ids 1.0 (same mapping as [`crosshair_hit_pop_weapon_scale`]).
/// Heavy weapons punch the strip out further while the SMG's pop stays
/// tighter. Always finite and positive, bounded in `[0.8, 1.3]`. Pure.
pub fn weapon_slots_pop_weapon_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "shotgun" => 1.15,
        "lmg" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Font size (px) for the bottom-right owned-weapon slot strip at remaining
/// pop-timer seconds for `weapon_id`: delegates exactly to
/// [`weapon_slots_font_size`] when `weapon_slots_pop_weapon_scale(weapon_id)
/// == 1.0` (rifle/unknown/empty); otherwise non-finite or non-positive
/// timers return [`WEAPON_SLOTS_BASE_FONT_PX`] (14 px) and finite timers use
/// `t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0)` with size
/// `WEAPON_SLOTS_BASE_FONT_PX * (1.0 + WEAPON_SLOTS_POP_SCALE_AMP *
/// weapon_slots_pop_weapon_scale(weapon_id) * t)` - peaks: rifle 18.9 px,
/// sniper 20.125 px, shotgun 19.635 px, lmg 19.39 px, smg 18.165 px.
/// Bounded `14.0..=20.125`, finite and deterministic. Pure. Legacy linear
/// curve kept for compatibility and tests; runtime `update_hud` uses
/// [`weapon_slots_font_size_for_eased`].
#[allow(dead_code)] // legacy linear weapon-slot pop curve kept for compatibility and tests; runtime uses weapon_slots_font_size_eased
pub fn weapon_slots_font_size_for(pop_timer: f32, weapon_id: &str) -> f32 {
    if weapon_slots_pop_weapon_scale(weapon_id) == 1.0 {
        return weapon_slots_font_size(pop_timer);
    }
    if !pop_timer.is_finite() || pop_timer <= 0.0 {
        return WEAPON_SLOTS_BASE_FONT_PX;
    }
    let t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0);
    WEAPON_SLOTS_BASE_FONT_PX
        * (1.0 + WEAPON_SLOTS_POP_SCALE_AMP * weapon_slots_pop_weapon_scale(weapon_id) * t)
}

/// Eased runtime font size (px) for the bottom-right owned-weapon slot strip
/// at remaining pop-timer seconds for `weapon_id`: delegates exactly to
/// [`weapon_slots_font_size_eased`] when
/// `weapon_slots_pop_weapon_scale(weapon_id) == 1.0` (rifle/unknown/empty);
/// otherwise non-finite or non-positive timers return
/// [`WEAPON_SLOTS_BASE_FONT_PX`] (14 px) and finite timers use
/// `t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0)` and the quadratic
/// ease `s = t * t` with size `WEAPON_SLOTS_BASE_FONT_PX * (1.0 +
/// WEAPON_SLOTS_POP_SCALE_AMP * weapon_slots_pop_weapon_scale(weapon_id) *
/// s)`. Shares the exact legacy [`weapon_slots_font_size_for`] peaks (rifle
/// 18.9 px, sniper 20.125 px, shotgun 19.635 px, lmg 19.39 px, smg 18.165
/// px) and 14 px rest, but settles faster right after the weapon switch,
/// stays strictly inside the legacy curve between the endpoints, and eases
/// out with zero slope as the timer drains to 0 (e.g. rifle 15.225 px,
/// sniper 15.53125 px, smg 15.04125 px at half the window). Bounded
/// `14.0..=legacy_peak` (up to `14.0..=20.125`), finite, non-decreasing in
/// `pop_timer` (non-increasing as the timer counts down), deterministic.
/// Pure.
pub fn weapon_slots_font_size_for_eased(pop_timer: f32, weapon_id: &str) -> f32 {
    if weapon_slots_pop_weapon_scale(weapon_id) == 1.0 {
        return weapon_slots_font_size_eased(pop_timer);
    }
    if !pop_timer.is_finite() || pop_timer <= 0.0 {
        return WEAPON_SLOTS_BASE_FONT_PX;
    }
    let t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    WEAPON_SLOTS_BASE_FONT_PX
        * (1.0 + WEAPON_SLOTS_POP_SCALE_AMP * weapon_slots_pop_weapon_scale(weapon_id) * s)
}

/// Centre death screen fade-in duration (seconds) after local death: the
/// pooled death text (`DeathText`) ramps its alpha linearly from 0 to 1 over
/// this window, then stays fully opaque ([`death_fade_alpha`] /
/// [`death_color`]).
pub const DEATH_FADE_S: f32 = 0.45;
/// Centre death screen red (`YOU DIED` + cause / placement line), matching
/// the original spawn colour; [`death_color`] applies the fade-in alpha to
/// this fixed hue.
pub const DEATH_TEXT_RGB: [f32; 3] = [1.0, 0.25, 0.2];
/// Resting font size (px) of the centre death screen text once its arm-time
/// pop has decayed; also the spawn size in `spawn_hud`. Both the runtime eased
/// [`death_font_size_eased`] curve and the legacy linear [`death_font_size`]
/// settle to this size.
pub const DEATH_BASE_FONT_PX: f32 = 28.0;
/// Fractional start-size pop applied to [`DEATH_BASE_FONT_PX`] right when
/// the local player dies: peak size is `BASE * (1.0 + AMP)` (35 px). Both the
/// runtime eased [`death_font_size_eased`] curve and the legacy linear
/// [`death_font_size`] share this peak.
pub const DEATH_POP_SCALE_AMP: f32 = 0.25;
/// Duration (seconds) of the death-screen arm-time font-size pop and settle
/// slide: the runtime eased [`death_font_size_eased`] /
/// [`death_slide_px_eased`] curves settle quadratically (zero slope at the
/// end) from the peak back to [`DEATH_BASE_FONT_PX`] / rest over this
/// window, while the legacy linear [`death_font_size`] / [`death_slide_px`]
/// helpers decay linearly over the same window; both rest afterwards.
pub const DEATH_POP_S: f32 = 0.45;
/// Vertical settle-slide distance (HUD px) of the centre death screen text:
/// right at death the text sits this far below its resting position and
/// settles quadratically up to rest over [`DEATH_POP_S`] via the runtime
/// [`death_slide_px_eased`] (the legacy linear [`death_slide_px`] stays
/// unchanged for compatibility/tests), in sync with the arm-time font-size
/// pop as it fades in.
pub const DEATH_SLIDE_PX: f32 = 10.0;
/// Crest sRGB tint of the pooled death-screen `YOU DIED` label at the top of
/// its breathing pulse: a brighter hot orange-red, interpolated from
/// [`DEATH_TEXT_RGB`] (trough) by [`DEATH_TEXT_BREATH_PULL`] through
/// [`death_text_color_at`].
pub const DEATH_TEXT_TINT_CREST_RGB: [f32; 3] = [1.0, 0.52, 0.42];
/// Fractional pull of each sRGB channel of [`death_color`] toward
/// [`DEATH_TEXT_TINT_CREST_RGB`] at the breathing crest (35%); 0 at the
/// trough, synchronized with [`death_text_color_at`]'s alpha breath.
pub const DEATH_TEXT_BREATH_PULL: f32 = 0.35;
/// Minimum alpha factor of the death-screen label's breathing envelope:
/// the label's alpha oscillates between this fraction (0.84) and 100% of
/// the [`death_fade_alpha`] fade envelope in sync with its tint breath.
pub const DEATH_TEXT_BREATH_MIN_ALPHA: f32 = 0.84;
/// Angular rate (radians per second) of the death-screen label's breathing
/// pulse: one full cycle is about 1.96 s at 3.2 rad/s.
pub const DEATH_TEXT_BREATH_RAD_PER_S: f32 = 3.2;
/// Fractional scale-breath amplitude of the death-screen `YOU DIED` label:
/// its `UiTransform.scale` oscillates between `1.0 -
/// DEATH_TEXT_BREATH_SCALE_AMP` (0.98) and `1.0 + DEATH_TEXT_BREATH_SCALE_AMP`
/// (1.02) at [`DEATH_TEXT_BREATH_RAD_PER_S`] in sync with its tint/alpha pulse
/// via [`death_text_breath_scale`], so the label swells slightly at each
/// breath crest.
pub const DEATH_TEXT_BREATH_SCALE_AMP: f32 = 0.02;

/// Fade-in alpha for the centre death screen `elapsed` seconds after local
/// death: non-finite or non-positive elapsed returns 0.0 (fully
/// transparent); otherwise `(elapsed / DEATH_FADE_S).clamp(0.0, 1.0)` -
/// linear ramp to fully opaque after [`DEATH_FADE_S`] (0.45 s). Bounded
/// `0.0..=1.0`, finite and deterministic. Pure.
pub fn death_fade_alpha(elapsed: f32) -> f32 {
    if !elapsed.is_finite() || elapsed <= 0.0 {
        return 0.0;
    }
    (elapsed / DEATH_FADE_S).clamp(0.0, 1.0)
}

/// Colour of the centre death screen at `elapsed` seconds after local
/// death: [`DEATH_TEXT_RGB`] at [`death_fade_alpha`]`(elapsed)` opacity.
/// Always finite and deterministic; alpha in `0.0..=1.0`. Pure.
pub fn death_color(elapsed: f32) -> Color {
    Color::srgba(
        DEATH_TEXT_RGB[0],
        DEATH_TEXT_RGB[1],
        DEATH_TEXT_RGB[2],
        death_fade_alpha(elapsed),
    )
}

/// Breathing colour of the death-screen `YOU DIED` label at dead-time
/// `elapsed` seconds and wall-clock time `t` seconds: non-finite `elapsed`
/// or `t` returns the unchanged [`death_color`]`(elapsed)` exactly (no
/// pulse). Otherwise `s = 0.5 + 0.5 * sin(t * DEATH_TEXT_BREATH_RAD_PER_S)`
/// (0 at the breath trough, 1 at the crest), `k = DEATH_TEXT_BREATH_PULL * s`,
/// each sRGB channel of `death_color(elapsed)` is lerped
/// `base + (crest - base) * k` toward [`DEATH_TEXT_TINT_CREST_RGB`], and the
/// alpha is the [`death_fade_alpha`] envelope multiplied by the breathing
/// factor `DEATH_TEXT_BREATH_MIN_ALPHA + (1.0 - DEATH_TEXT_BREATH_MIN_ALPHA) *
/// s` (84%..=100% of the fade alpha), so the label warms and brightens at
/// each breath crest and returns to its base red through the trough. Always
/// finite, every channel bounded between base and crest, alpha in
/// `0.0..=death_fade_alpha(elapsed)`, periodic with `TAU /
/// DEATH_TEXT_BREATH_RAD_PER_S`, deterministic. Pure.
pub fn death_text_color_at(elapsed: f32, t: f32) -> Color {
    if !elapsed.is_finite() || !t.is_finite() {
        return death_color(elapsed);
    }
    let base = death_color(elapsed).to_srgba();
    let s = 0.5 + 0.5 * (t * DEATH_TEXT_BREATH_RAD_PER_S).sin();
    let k = DEATH_TEXT_BREATH_PULL * s;
    let breath = DEATH_TEXT_BREATH_MIN_ALPHA + (1.0 - DEATH_TEXT_BREATH_MIN_ALPHA) * s;
    Color::srgba(
        base.red + (DEATH_TEXT_TINT_CREST_RGB[0] - base.red) * k,
        base.green + (DEATH_TEXT_TINT_CREST_RGB[1] - base.green) * k,
        base.blue + (DEATH_TEXT_TINT_CREST_RGB[2] - base.blue) * k,
        base.alpha * breath,
    )
}

/// Scale multiplier for the death-screen `YOU DIED` label's gentle breath at
/// time `t` seconds: non-finite `t` returns 1.0 (resting scale); otherwise
/// `1.0 + DEATH_TEXT_BREATH_SCALE_AMP * sin(t * DEATH_TEXT_BREATH_RAD_PER_S)`,
/// oscillating between 0.98 (trough, in step with the base death-red tint and
/// 84% fade alpha) and 1.02 (crest, in step with the warm tint crest and full
/// fade alpha). Always finite and positive, bounded `[1.0 -
/// DEATH_TEXT_BREATH_SCALE_AMP, 1.0 + DEATH_TEXT_BREATH_SCALE_AMP]`
/// (0.98..=1.02), periodic with `TAU / DEATH_TEXT_BREATH_RAD_PER_S`, exactly
/// 1.0 for non-finite `t`, deterministic. Pure.
pub fn death_text_breath_scale(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + DEATH_TEXT_BREATH_SCALE_AMP * (t * DEATH_TEXT_BREATH_RAD_PER_S).sin()
}

/// Font size (px) for the centre death screen at `elapsed` seconds after
/// local death: non-finite `elapsed` returns [`DEATH_BASE_FONT_PX`] (28 px);
/// finite `elapsed` clamps below at 0.0 and uses `t = (1.0 -
/// elapsed.max(0.0) / DEATH_POP_S).clamp(0.0, 1.0)`, returning
/// `DEATH_BASE_FONT_PX * (1.0 + DEATH_POP_SCALE_AMP * t)` - peak 35 px at
/// death (elapsed <= 0.0), decaying linearly to 28 px over [`DEATH_POP_S`]
/// (0.45 s) and resting there afterwards. Bounded `28.0..=35.0`, finite and
/// deterministic. Pure.
#[allow(dead_code)] // legacy linear death pop curve kept for compatibility and tests; runtime uses death_font_size_eased
pub fn death_font_size(elapsed: f32) -> f32 {
    if !elapsed.is_finite() {
        return DEATH_BASE_FONT_PX;
    }
    let t = (1.0 - elapsed.max(0.0) / DEATH_POP_S).clamp(0.0, 1.0);
    DEATH_BASE_FONT_PX * (1.0 + DEATH_POP_SCALE_AMP * t)
}

/// Eased runtime font size (px) for the centre death screen at `elapsed`
/// seconds after local death: non-finite `elapsed` returns
/// [`DEATH_BASE_FONT_PX`] (28 px); finite `elapsed` clamps below at 0.0 and
/// uses `t = (1.0 - elapsed.max(0.0) / DEATH_POP_S).clamp(0.0, 1.0)` and the
/// quadratic ease `s = t * t`, returning
/// `DEATH_BASE_FONT_PX * (1.0 + DEATH_POP_SCALE_AMP * s)`. Shares the exact
/// 35 px peak at death (`elapsed <= 0.0`) and 28 px rest (elapsed >=
/// [`DEATH_POP_S`]) with [`death_font_size`], but settles faster right after
/// death, stays strictly inside the legacy linear curve between the
/// endpoints, and has zero slope at the end of the pop window (e.g. 29.75 px
/// at half the window). Bounded `28.0..=35.0`, finite, non-increasing with
/// `elapsed`, deterministic. Pure.
pub fn death_font_size_eased(elapsed: f32) -> f32 {
    if !elapsed.is_finite() {
        return DEATH_BASE_FONT_PX;
    }
    let t = (1.0 - elapsed.max(0.0) / DEATH_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    DEATH_BASE_FONT_PX * (1.0 + DEATH_POP_SCALE_AMP * s)
}

/// Vertical settle-slide offset (HUD px, positive = downward / below the
/// resting spot, written directly to `UiTransform.translation` y because
/// screen Y grows downward) of the centre death screen text at `elapsed`
/// seconds after local death: non-finite `elapsed` returns 0.0 (settled);
/// otherwise `t = (1.0 - elapsed.max(0.0) / DEATH_POP_S).clamp(0.0, 1.0)`
/// and returns `DEATH_SLIDE_PX * t`, so at death (`elapsed <= 0`) the text
/// starts `DEATH_SLIDE_PX` (10 px) below rest and rises linearly to 0 over
/// [`DEATH_POP_S`] (0.45 s), resting at 0 afterwards. Always finite,
/// bounded `0.0..=DEATH_SLIDE_PX`, non-increasing with `elapsed`,
/// deterministic. Pure.
#[allow(dead_code)] // legacy linear death pop curve kept for compatibility and tests; runtime uses death_slide_px_eased
pub fn death_slide_px(elapsed: f32) -> f32 {
    if !elapsed.is_finite() {
        return 0.0;
    }
    let t = (1.0 - elapsed.max(0.0) / DEATH_POP_S).clamp(0.0, 1.0);
    DEATH_SLIDE_PX * t
}

/// Eased runtime vertical settle-slide offset (HUD px, positive = downward /
/// below the resting spot, written directly to `UiTransform.translation` y
/// because screen Y grows downward) of the centre death screen text at
/// `elapsed` seconds after local death: non-finite `elapsed` returns 0.0
/// (settled); otherwise `t = (1.0 - elapsed.max(0.0) / DEATH_POP_S).clamp(0.0,
/// 1.0)`, `s = t * t`, and returns `DEATH_SLIDE_PX * s`. Shares the exact
/// [`DEATH_SLIDE_PX`] (10 px) start at death (`elapsed <= 0`) and 0 rest
/// (elapsed >= [`DEATH_POP_S`]) with [`death_slide_px`], but settles faster
/// right after death, stays strictly inside the legacy linear slide between
/// the endpoints, and eases out with zero slope at the end of the pop window
/// (e.g. 2.5 px at half the window). Always finite, bounded
/// `0.0..=DEATH_SLIDE_PX`, non-increasing with `elapsed`, deterministic.
/// Pure.
pub fn death_slide_px_eased(elapsed: f32) -> f32 {
    if !elapsed.is_finite() {
        return 0.0;
    }
    let t = (1.0 - elapsed.max(0.0) / DEATH_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    DEATH_SLIDE_PX * s
}

/// Crosshair tick gap: distance in HUD px from the screen centre to each
/// of the four tick marks.
///
/// Pure and allocation-free. Starts at [`CROSS_BASE_PX`] at rest and
/// widens with horizontal movement (up to [`CROSS_MOVE_PX`] at
/// `sprint_speed`), firing recoil (up to [`CROSS_RECOIL_PX`]), a hot
/// muzzle (`muzzle_timer` over [`CROSS_MUZZLE_HOT_S`], up to
/// [`CROSS_MUZZLE_PX`]) and airtime ([`CROSS_AIR_PX`]). Reloading adds
/// the flat [`CROSS_RELOAD_PX`] on top of whatever is already there, so
/// an idle reload sits at a fixed 14 px (base + reload) and a reload
/// while airborne stays wider than the same airborne state without it.
///
/// Every input is guarded: non-finite or out-of-range values fall back
/// to the neutral contribution, and the result is always clamped to
/// `CROSS_BASE_PX..=CROSS_CAP_PX` (`CROSS_CAP_PX` = 26 px, the sum of
/// all spread terms; reload also clamps to this cap) so the ticks never
/// fly off-screen.
pub fn crosshair_gap(
    speed: f32,
    sprint_speed: f32,
    recoil: f32,
    muzzle_timer: f32,
    airborne: bool,
    reloading: bool,
) -> f32 {
    let move01 = if speed.is_finite() && sprint_speed.is_finite() && sprint_speed > 0.0 {
        (speed.max(0.0) / sprint_speed).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let recoil01 = if recoil.is_finite() {
        recoil.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let muzzle01 = if muzzle_timer.is_finite() {
        (muzzle_timer / CROSS_MUZZLE_HOT_S).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let air = if airborne { CROSS_AIR_PX } else { 0.0 };
    let reload = if reloading { CROSS_RELOAD_PX } else { 0.0 };
    let gap = CROSS_BASE_PX
        + CROSS_MOVE_PX * move01
        + CROSS_RECOIL_PX * recoil01
        + CROSS_MUZZLE_PX * muzzle01
        + air
        + reload;
    gap.clamp(CROSS_BASE_PX, CROSS_CAP_PX)
}

/// Per-weapon resting crosshair gap multiplier: sniper 1.2, shotgun 1.15,
/// lmg 1.1, smg 0.85, rifle and unknown/empty ids 1.0. Heavy weapons hold a
/// slightly wider idle crosshair while the SMG sits a touch tighter. Always
/// finite and positive, bounded [0.8, 1.3]. Pure.
pub fn crosshair_rest_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.2,
        "shotgun" => 1.15,
        "lmg" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Per-weapon crosshair tick gap: the same guarded spread calculation as
/// [`crosshair_gap`] but with the resting base scaled by
/// [`crosshair_rest_scale`]`(weapon_id)` (`rest = CROSS_BASE_PX * scale`).
/// All spread terms (move, recoil, muzzle heat, airtime, reload add) are
/// unchanged and guarded identically; the result is clamped
/// `rest..=CROSS_CAP_PX` so the ticks never fly off-screen and the tighter
/// SMG rest (5.1 px) is never pulled back up to the unscaled base. Rifle
/// and unknown/empty ids reproduce [`crosshair_gap`] exactly. Finite and
/// deterministic. Pure.
pub fn crosshair_gap_for(
    speed: f32,
    sprint_speed: f32,
    recoil: f32,
    muzzle_timer: f32,
    airborne: bool,
    reloading: bool,
    weapon_id: &str,
) -> f32 {
    // Unscaled rest reproduces the base helper (and keeps it live on the
    // default path) exactly.
    if crosshair_rest_scale(weapon_id) == 1.0 {
        return crosshair_gap(
            speed,
            sprint_speed,
            recoil,
            muzzle_timer,
            airborne,
            reloading,
        );
    }
    let move01 = if speed.is_finite() && sprint_speed.is_finite() && sprint_speed > 0.0 {
        (speed.max(0.0) / sprint_speed).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let recoil01 = if recoil.is_finite() {
        recoil.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let muzzle01 = if muzzle_timer.is_finite() {
        (muzzle_timer / CROSS_MUZZLE_HOT_S).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let air = if airborne { CROSS_AIR_PX } else { 0.0 };
    let reload = if reloading { CROSS_RELOAD_PX } else { 0.0 };
    let rest = CROSS_BASE_PX * crosshair_rest_scale(weapon_id);
    let gap = rest
        + CROSS_MOVE_PX * move01
        + CROSS_RECOIL_PX * recoil01
        + CROSS_MUZZLE_PX * muzzle01
        + air
        + reload;
    gap.clamp(rest, CROSS_CAP_PX)
}

/// Extra crosshair tick gap (HUD px) contributed by a confirmed hit.
///
/// Pure and allocation-free: 0 when `hitmarker_timer` is non-positive or
/// non-finite, otherwise `(hitmarker_timer / CROSS_HIT_POP_S).clamp(0, 1)
/// * CROSS_HIT_POP_PX` — full [`CROSS_HIT_POP_PX`] right at hit confirm,
/// decaying linearly to 0 when the hitmarker expires. Bounded
/// `[0, CROSS_HIT_POP_PX]` and non-decreasing in `hitmarker_timer`.
pub fn crosshair_hit_pop(hitmarker_timer: f32) -> f32 {
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        0.0
    } else {
        (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0) * CROSS_HIT_POP_PX
    }
}

/// Per-weapon amplitude scale for the crosshair hit-confirm tick pop:
/// sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.85, rifle and unknown/empty
/// ids 1.0. Heavy weapons kick the ticks out further while the SMG's pop
/// stays tighter. Always finite and positive, bounded in `[0.8, 1.3]`.
pub fn crosshair_hit_pop_weapon_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "shotgun" => 1.15,
        "lmg" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Crosshair hit-confirm tick pop (px) for `weapon_id`:
/// [`crosshair_hit_pop`]`(hitmarker_timer)` scaled by
/// [`crosshair_hit_pop_weapon_scale`]`(weapon_id)`. Non-positive or
/// non-finite timers still return 0.0; bounded `[0.0, CROSS_HIT_POP_PX *
/// scale]`. Finite and deterministic. Pure.
pub fn crosshair_hit_pop_for(hitmarker_timer: f32, weapon_id: &str) -> f32 {
    crosshair_hit_pop(hitmarker_timer) * crosshair_hit_pop_weapon_scale(weapon_id)
}

/// Crosshair hit-confirm tick pop (px) for a hit event: `killed == false`
/// delegates exactly to [`crosshair_hit_pop_for`] (body hits unchanged); a
/// kill confirm (`killed == true`) multiplies the tick pop by
/// [`HIT_KILL_POP_BOOST`] (1.25), so the ticks kick out further on an
/// eliminating hit. Non-positive or non-finite timers still return 0.0;
/// bounded `[0.0, CROSS_HIT_POP_PX *
/// crosshair_hit_pop_weapon_scale(weapon_id) * HIT_KILL_POP_BOOST]` (kill
/// peaks: rifle 6.25 px, sniper 7.8125 px, SMG 5.3125 px; absolute max sniper
/// kill 8.125 px). Finite and deterministic. Pure.
pub fn crosshair_hit_pop_event(hitmarker_timer: f32, weapon_id: &str, killed: bool) -> f32 {
    if !killed {
        return crosshair_hit_pop_for(hitmarker_timer, weapon_id);
    }
    crosshair_hit_pop_for(hitmarker_timer, weapon_id) * HIT_KILL_POP_BOOST
}

/// Upper bound (px) on the crosshair tick pop for `weapon_id` at hit event
/// `killed`: `CROSS_HIT_POP_PX * crosshair_hit_pop_weapon_scale(weapon_id)`
/// for body hits, multiplied by [`HIT_KILL_POP_BOOST`] for kill confirms
/// (rifle 5.0 / 6.25 px, sniper 6.25 / 7.8125 px, SMG 4.25 / 5.3125 px).
/// Used as the overflow allowance on top of [`CROSS_CAP_PX`] in
/// `update_hud`; always finite and positive, bounded `[4.0, 8.125]`. Pure.
pub fn crosshair_hit_pop_cap_for(weapon_id: &str, killed: bool) -> f32 {
    let base = CROSS_HIT_POP_PX * crosshair_hit_pop_weapon_scale(weapon_id);
    if killed {
        base * HIT_KILL_POP_BOOST
    } else {
        base
    }
}

/// Font size (px) for the centre hitmarker `X` at remaining
/// `hitmarker_timer` seconds: non-finite or non-positive timers return
/// [`HITMARKER_BASE_FONT_PX`] (34 px); otherwise
/// `t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)` and the size
/// is `HITMARKER_BASE_FONT_PX * (1.0 + HITMARKER_POP_SCALE_AMP * t)` —
/// peak 45.9 px right at hit confirm, decaying linearly to 34 px as the
/// timer expires. Bounded `34.0..=45.9`, finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear hitmarker curve kept for compatibility and tests; runtime uses hitmarker_font_size_event_eased
pub fn hitmarker_font_size(hitmarker_timer: f32) -> f32 {
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        return HITMARKER_BASE_FONT_PX;
    }
    let t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0);
    HITMARKER_BASE_FONT_PX * (1.0 + HITMARKER_POP_SCALE_AMP * t)
}

/// Top-left pixel offset `(left, top)` of one crosshair tick relative to
/// the centre anchor, for the current `gap`. Pure; shared by `spawn_hud`
/// (rest pose) and `update_hud` so the first rendered frame already
/// matches the driven layout.
fn crosshair_tick_offset(vertical: bool, positive: bool, gap: f32) -> (f32, f32) {
    let axis = if positive { gap } else { -gap - CROSS_TICK_LEN };
    let half = -CROSS_TICK_W * 0.5;
    if vertical { (half, axis) } else { (axis, half) }
}

/// World-space aim direction for the local camera yaw/pitch (radians).
///
/// Mirrors `game::aim_dir` (the fire path): yaw 0 / pitch 0 looks down
/// `-Z`, positive pitch looks up (`+Y`), positive yaw turns left (`-X`).
/// Non-finite `yaw` or `pitch` return [`Vec3::NEG_Z`]; finite inputs always
/// produce a finite unit vector. Pure and deterministic.
pub fn aim_direction(yaw: f32, pitch: f32) -> Vec3 {
    if !yaw.is_finite() || !pitch.is_finite() {
        return Vec3::NEG_Z;
    }
    let (sy, cy) = yaw.sin_cos();
    let cp = pitch.cos();
    Vec3::new(-sy * cp, pitch.sin(), -cy * cp)
}

/// True when a live enemy centre `center` lies under the local aim ray:
/// the ray from `origin` along `aim_dir` (normalized here) passes within
/// [`CROSSHAIR_TARGET_RADIUS_M`] of `center`, the enemy lies strictly in
/// front of the muzzle and inside `range`, and no closer world geometry
/// blocks it (`world_clip` = distance to the first world hit along the
/// same ray, clamped to `0.0..=range`; non-finite `world_clip` means no
/// world hit). Non-finite inputs, a zero/non-finite aim vector, or a
/// non-positive/non-finite range return false. Pure and deterministic.
pub fn crosshair_hits_target(
    origin: Vec3,
    aim_dir: Vec3,
    range: f32,
    world_clip: f32,
    center: Vec3,
) -> bool {
    if !origin.is_finite() || !aim_dir.is_finite() || !center.is_finite() {
        return false;
    }
    if !range.is_finite() || range <= 0.0 {
        return false;
    }
    let len = aim_dir.length();
    if !len.is_finite() || len <= 1e-6 {
        return false;
    }
    let dir = aim_dir / len;
    let clip = if world_clip.is_finite() {
        world_clip.clamp(0.0, range)
    } else {
        range
    };
    let to_c = center - origin;
    let along = to_c.dot(dir);
    if along <= 0.0 || along >= range || along > clip {
        return false;
    }
    let closest = origin + dir * along;
    (center - closest).length() < CROSSHAIR_TARGET_RADIUS_M
}

/// Tick colour for the dynamic crosshair.
///
/// Precedence: reloading dim (`CROSS_RELOAD_COLOR`) wins over everything;
/// else an active hitmarker
/// flashes [`CROSS_KILL_COLOR`] on a confirmed kill or [`CROSS_HIT_COLOR`]
/// (white) on a body hit; else aiming at a live enemy tints the ticks
/// [`CROSS_TARGET_COLOR`] (red-orange); otherwise the normal
/// `CROSS_COLOR`. Pure and deterministic.
pub fn crosshair_color(reloading: bool, hit: bool, killed: bool, on_enemy: bool) -> Color {
    if reloading {
        CROSS_RELOAD_COLOR
    } else if hit {
        if killed {
            CROSS_KILL_COLOR
        } else {
            CROSS_HIT_COLOR
        }
    } else if on_enemy {
        CROSS_TARGET_COLOR
    } else {
        CROSS_COLOR
    }
}

/// Breathing enemy-target colour for the dynamic crosshair ticks at time `t`
/// seconds: non-finite `t` returns [`CROSS_TARGET_COLOR`] exactly (no pulse);
/// otherwise `s = 0.5 + 0.5 * sin(t * CROSS_TARGET_PULSE_RAD_PER_S)` and each
/// sRGBA channel (including alpha) interpolates linearly from
/// [`CROSS_TARGET_COLOR`] (s = 0, trough) to [`CROSS_TARGET_PULSE_COLOR`]
/// (s = 1, crest), so t = 0 sits at the midpoint (1.0, 0.415, 0.30, 0.975).
/// Always finite, each channel bounded between base and crest, periodic with
/// `TAU / CROSS_TARGET_PULSE_RAD_PER_S`, deterministic. Pure.
pub fn crosshair_target_pulse_color(t: f32) -> Color {
    if !t.is_finite() {
        return CROSS_TARGET_COLOR;
    }
    let s = 0.5 + 0.5 * (t * CROSS_TARGET_PULSE_RAD_PER_S).sin();
    let base = CROSS_TARGET_COLOR.to_srgba();
    let crest = CROSS_TARGET_PULSE_COLOR.to_srgba();
    Color::srgba(
        base.red + (crest.red - base.red) * s,
        base.green + (crest.green - base.green) * s,
        base.blue + (crest.blue - base.blue) * s,
        base.alpha + (crest.alpha - base.alpha) * s,
    )
}

/// Final crosshair tick colour at time `t` seconds: when the aim ray is on a
/// live enemy and no reload or hit flash takes precedence (`!reloading &&
/// !hit && on_enemy`) it returns [`crosshair_target_pulse_color`]`(t)`;
/// every other combination delegates exactly to the unchanged
/// [`crosshair_color`]`(reloading, hit, killed, on_enemy)`. Always finite
/// and deterministic. Pure.
pub fn crosshair_color_at(
    reloading: bool,
    hit: bool,
    killed: bool,
    on_enemy: bool,
    t: f32,
) -> Color {
    if !reloading && !hit && on_enemy {
        crosshair_target_pulse_color(t)
    } else {
        crosshair_color(reloading, hit, killed, on_enemy)
    }
}

/// Text colour for the hit-confirm subline: own-kill gold
/// [`HIT_SUB_KILL_COLOR`] when `killed`, else the pale warm gold
/// [`HIT_SUB_HIT_COLOR`] for damage numbers. Pure and deterministic.
pub fn hit_sub_color(killed: bool) -> Color {
    if killed {
        HIT_SUB_KILL_COLOR
    } else {
        HIT_SUB_HIT_COLOR
    }
}

/// sRGB colour of the centre hitmarker `X` at remaining `hitmarker_timer`
/// seconds: non-finite or non-positive timers return the resting base
/// colour ([`HITMARKER_BASE_RGB`] white for a body hit,
/// [`HITMARKER_KILL_BASE_RGB`] kill red for a kill confirm); otherwise
/// `t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)` (same window
/// and shape as [`hitmarker_font_size`]) and each channel interpolates
/// linearly from base (t = 0, rest) to crest ([`HITMARKER_CREST_RGB`] warm
/// gold for a body hit, [`HITMARKER_KILL_CREST_RGB`] hot orange for a kill
/// confirm) at t = 1, decaying linearly back to the resting colour over
/// [`CROSS_HIT_POP_S`] (0.1 s), clamping at the crest for over-long timers.
/// Always opaque, finite, each channel bounded between base and crest,
/// deterministic. Pure.
#[allow(dead_code)] // legacy linear hitmarker curve kept for compatibility and tests; runtime uses hitmarker_flash_color_eased
pub fn hitmarker_flash_color(hitmarker_timer: f32, killed: bool) -> Color {
    let (base, crest) = if killed {
        (HITMARKER_KILL_BASE_RGB, HITMARKER_KILL_CREST_RGB)
    } else {
        (HITMARKER_BASE_RGB, HITMARKER_CREST_RGB)
    };
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        return Color::srgb(base[0], base[1], base[2]);
    }
    let t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0);
    Color::srgb(
        base[0] + (crest[0] - base[0]) * t,
        base[1] + (crest[1] - base[1]) * t,
        base[2] + (crest[2] - base[2]) * t,
    )
}

/// Eased sRGB colour of the centre hitmarker `X` at remaining
/// `hitmarker_timer` seconds: same base/crest pair and guards as
/// [`hitmarker_flash_color`] (non-finite or non-positive timers return the
/// resting base colour, white [`HITMARKER_BASE_RGB`] for a body hit and
/// kill red [`HITMARKER_KILL_BASE_RGB`] for a kill confirm), otherwise
/// `u = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)` and
/// `s = u * u`, with each channel interpolated as
/// `base + (crest - base) * s` from rest ([`HITMARKER_CREST_RGB`] warm gold
/// / [`HITMARKER_KILL_CREST_RGB`] hot orange crest at `u = 1`) back toward
/// the resting colour as the timer drains. The quadratic ease matches the
/// endpoints and crest peak of [`hitmarker_flash_color`] exactly, declines
/// faster than the legacy linear flash inside the window (`u^2 <= u`), and
/// settles to rest with zero slope at expiry; at half timer (`u = 0.5`) the
/// body flash is `base + 0.25 * (crest - base)` = `(1.0, 0.975, 0.875)`.
/// Always opaque (alpha 1.0), finite, each channel bounded between base and
/// crest (and in `0.0..=1.0`), deterministic. Pure.
pub fn hitmarker_flash_color_eased(hitmarker_timer: f32, killed: bool) -> Color {
    let (base, crest) = if killed {
        (HITMARKER_KILL_BASE_RGB, HITMARKER_KILL_CREST_RGB)
    } else {
        (HITMARKER_BASE_RGB, HITMARKER_CREST_RGB)
    };
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        return Color::srgb(base[0], base[1], base[2]);
    }
    let u = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0);
    let s = u * u;
    Color::srgb(
        base[0] + (crest[0] - base[0]) * s,
        base[1] + (crest[1] - base[1]) * s,
        base[2] + (crest[2] - base[2]) * s,
    )
}

/// Font size (px) for the centre damage/kill subline at remaining
/// `hitmarker_timer` seconds: non-finite or non-positive timers return
/// [`HIT_SUB_BASE_FONT_PX`] (16 px); otherwise
/// `t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)` and the size
/// is `HIT_SUB_BASE_FONT_PX * (1.0 + HIT_SUB_POP_SCALE_AMP * t)` —
/// peak 21.6 px right at hit confirm, decaying linearly to 16 px as the
/// timer expires (same window and shape as [`hitmarker_font_size`]).
/// Bounded `16.0..=21.6`, finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear hitmarker curve kept for compatibility and tests; runtime uses hit_sub_font_size_event_eased
pub fn hit_sub_font_size(hitmarker_timer: f32) -> f32 {
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        return HIT_SUB_BASE_FONT_PX;
    }
    let t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0);
    HIT_SUB_BASE_FONT_PX * (1.0 + HIT_SUB_POP_SCALE_AMP * t)
}

/// Font size (px) for the centre hitmarker `X` at remaining
/// `hitmarker_timer` seconds, scaled per weapon: non-finite or
/// non-positive timers return [`HITMARKER_BASE_FONT_PX`] (34 px) for every
/// weapon; otherwise `t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0,
/// 1.0)` and the size is `HITMARKER_BASE_FONT_PX * (1.0 +
/// HITMARKER_POP_SCALE_AMP * crosshair_hit_pop_weapon_scale(weapon_id) *
/// t)` — heavy weapons punch the X bigger (sniper peak ~48.9 px), the SMG
/// stays tighter (~44.1 px), and rifle/unknown/empty ids reproduce
/// [`hitmarker_font_size`] exactly (45.9 px peak). Bounded
/// `34.0..=48.875`, finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear hitmarker curve kept for compatibility and tests; runtime uses hitmarker_font_size_event_eased
pub fn hitmarker_font_size_for(hitmarker_timer: f32, weapon_id: &str) -> f32 {
    let w = crosshair_hit_pop_weapon_scale(weapon_id);
    if w == 1.0 {
        return hitmarker_font_size(hitmarker_timer);
    }
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        return HITMARKER_BASE_FONT_PX;
    }
    let t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0);
    HITMARKER_BASE_FONT_PX * (1.0 + HITMARKER_POP_SCALE_AMP * w * t)
}

/// Font size (px) for the hitmarker subline (`ELIMINATED` / `-{damage}`)
/// at remaining `hitmarker_timer` seconds, scaled per weapon: non-finite
/// or non-positive timers return [`HIT_SUB_BASE_FONT_PX`] (16 px) for
/// every weapon; otherwise `t = (hitmarker_timer / CROSS_HIT_POP_S).
/// clamp(0.0, 1.0)` and the size is `HIT_SUB_BASE_FONT_PX * (1.0 +
/// HIT_SUB_POP_SCALE_AMP * crosshair_hit_pop_weapon_scale(weapon_id) * t)`
/// giving a sniper peak of ~23.0 px, SMG ~20.8 px, and rifle/unknown/empty
/// ids reproducing [`hit_sub_font_size`] exactly (21.6 px peak). Bounded
/// `16.0..=23.0`, finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear hitmarker curve kept for compatibility and tests; runtime uses hit_sub_font_size_event_eased
pub fn hit_sub_font_size_for(hitmarker_timer: f32, weapon_id: &str) -> f32 {
    let w = crosshair_hit_pop_weapon_scale(weapon_id);
    if w == 1.0 {
        return hit_sub_font_size(hitmarker_timer);
    }
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        return HIT_SUB_BASE_FONT_PX;
    }
    let t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0);
    HIT_SUB_BASE_FONT_PX * (1.0 + HIT_SUB_POP_SCALE_AMP * w * t)
}

/// Font size (px) for the centre hitmarker `X` at remaining
/// `hitmarker_timer` seconds for a hit event: `killed == false` delegates
/// to [`hitmarker_font_size_for`] exactly (body hits unchanged); a kill
/// confirm (`killed == true`) boosts the pop amplitude by
/// [`HIT_KILL_POP_BOOST`] (`1.25`): non-finite or non-positive timers
/// return [`HITMARKER_BASE_FONT_PX`] (34 px); otherwise
/// `t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)` and size =
/// `HITMARKER_BASE_FONT_PX * (1.0 + HITMARKER_POP_SCALE_AMP *
/// crosshair_hit_pop_weapon_scale(weapon_id) * HIT_KILL_POP_BOOST * t)`.
/// Kill peaks: rifle 48.875 px, sniper 52.59375 px, SMG 46.64375 px.
/// Bounded 34.0..=53.3375, finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear hitmarker curve kept for compatibility and tests; runtime uses hitmarker_font_size_event_eased
pub fn hitmarker_font_size_event(hitmarker_timer: f32, weapon_id: &str, killed: bool) -> f32 {
    if !killed {
        return hitmarker_font_size_for(hitmarker_timer, weapon_id);
    }
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        return HITMARKER_BASE_FONT_PX;
    }
    let t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0);
    let w = crosshair_hit_pop_weapon_scale(weapon_id);
    HITMARKER_BASE_FONT_PX * (1.0 + HITMARKER_POP_SCALE_AMP * w * HIT_KILL_POP_BOOST * t)
}

/// Eased font size (px) for the centre hitmarker `X` at remaining
/// `hitmarker_timer` seconds for a hit event: non-finite or non-positive
/// timers return [`HITMARKER_BASE_FONT_PX`] (34 px); otherwise
/// `u = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)`,
/// `w = crosshair_hit_pop_weapon_scale(weapon_id)`,
/// `boost = HIT_KILL_POP_BOOST` when `killed` else `1.0`, and the size is
/// `HITMARKER_BASE_FONT_PX * (1.0 + HITMARKER_POP_SCALE_AMP * w * boost *
/// u^2)`. Endpoints and full-timer peaks match [`hitmarker_font_size_event`]
/// (rifle body 45.9 px, rifle kill 48.875 px, sniper kill 52.59375 px), but
/// the pop declines faster than the legacy linear curve inside the window
/// (`u^2 <= u`) and settles to rest with zero slope at expiry; at half timer
/// (`u = 0.5`, factor `0.25`) the rifle body is `34 * (1 + 0.35 * 0.25)` =
/// 36.975 px and the rifle kill is `34 * (1 + 0.35 * 1.25 * 0.25)` =
/// 37.71875 px. Bounded `34.0..=53.3375` (rest to peak), finite,
/// deterministic. Pure.
pub fn hitmarker_font_size_event_eased(hitmarker_timer: f32, weapon_id: &str, killed: bool) -> f32 {
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        return HITMARKER_BASE_FONT_PX;
    }
    let u = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0);
    let s = u * u;
    let w = crosshair_hit_pop_weapon_scale(weapon_id);
    let boost = if killed { HIT_KILL_POP_BOOST } else { 1.0 };
    HITMARKER_BASE_FONT_PX * (1.0 + HITMARKER_POP_SCALE_AMP * w * boost * s)
}

/// Font size (px) for the hitmarker subline (`ELIMINATED` / `-{damage}`)
/// at remaining `hitmarker_timer` seconds for a hit event: `killed ==
/// false` delegates to [`hit_sub_font_size_for`] exactly; a kill confirm
/// boosts the pop amplitude by [`HIT_KILL_POP_BOOST`] (`1.25`):
/// non-finite or non-positive timers return [`HIT_SUB_BASE_FONT_PX`]
/// (16 px); otherwise `t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0,
/// 1.0)` and size = `HIT_SUB_BASE_FONT_PX * (1.0 + HIT_SUB_POP_SCALE_AMP *
/// crosshair_hit_pop_weapon_scale(weapon_id) * HIT_KILL_POP_BOOST * t)`.
/// Kill peaks: rifle 23.0 px, sniper 24.75 px, SMG 21.95 px. Bounded
/// 16.0..=25.1, finite and deterministic. Pure.
#[allow(dead_code)] // legacy linear hitmarker curve kept for compatibility and tests; runtime uses hit_sub_font_size_event_eased
pub fn hit_sub_font_size_event(hitmarker_timer: f32, weapon_id: &str, killed: bool) -> f32 {
    if !killed {
        return hit_sub_font_size_for(hitmarker_timer, weapon_id);
    }
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        return HIT_SUB_BASE_FONT_PX;
    }
    let t = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0);
    let w = crosshair_hit_pop_weapon_scale(weapon_id);
    HIT_SUB_BASE_FONT_PX * (1.0 + HIT_SUB_POP_SCALE_AMP * w * HIT_KILL_POP_BOOST * t)
}

/// Eased font size (px) for the hitmarker subline (`ELIMINATED` /
/// `-{damage}`) at remaining `hitmarker_timer` seconds for a hit event:
/// non-finite or non-positive timers return [`HIT_SUB_BASE_FONT_PX`]
/// (16 px); otherwise `u = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0,
/// 1.0)`, `w = crosshair_hit_pop_weapon_scale(weapon_id)`,
/// `boost = HIT_KILL_POP_BOOST` when `killed` else `1.0`, and the size is
/// `HIT_SUB_BASE_FONT_PX * (1.0 + HIT_SUB_POP_SCALE_AMP * w * boost * u^2)`.
/// Endpoints and full-timer peaks match [`hit_sub_font_size_event`] (rifle
/// body 21.6 px, rifle kill 23.0 px, sniper kill 24.75 px), but the pop
/// declines faster than the legacy linear curve inside the window
/// (`u^2 <= u`) and settles to rest with zero slope at expiry; at half timer
/// (`u = 0.5`, factor `0.25`) the rifle body is `16 * (1 + 0.35 * 0.25)` =
/// 17.4 px. Bounded `16.0..=25.1` (rest to peak), finite, deterministic.
/// Pure.
pub fn hit_sub_font_size_event_eased(hitmarker_timer: f32, weapon_id: &str, killed: bool) -> f32 {
    if !hitmarker_timer.is_finite() || hitmarker_timer <= 0.0 {
        return HIT_SUB_BASE_FONT_PX;
    }
    let u = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0);
    let s = u * u;
    let w = crosshair_hit_pop_weapon_scale(weapon_id);
    let boost = if killed { HIT_KILL_POP_BOOST } else { 1.0 };
    HIT_SUB_BASE_FONT_PX * (1.0 + HIT_SUB_POP_SCALE_AMP * w * boost * s)
}

/// Reload progress in `0.0..=1.0` from the seconds of reload remaining
/// (`reloading`) and the weapon's total reload time (`reload_s`):
/// `1.0 - reloading / reload_s` clamped to `0..=1`. Returns `0.0` when not
/// reloading (`reloading <= 0.0` or non-finite); returns `1.0` when
/// reloading with an invalid (non-finite or non-positive) `reload_s`;
/// remaining time at or above `reload_s` clamps to `0.0`. Pure, finite
/// and deterministic for every input.
pub fn reload_progress(reloading: f32, reload_s: f32) -> f32 {
    if !reloading.is_finite() || reloading <= 0.0 {
        return 0.0;
    }
    if !reload_s.is_finite() || reload_s <= 0.0 {
        return 1.0;
    }
    (1.0 - reloading / reload_s).clamp(0.0, 1.0)
}

/// Fill colour for the reload progress bar at `progress` in `0.0..=1.0`:
/// per-channel sRGB interpolation from [`RELOAD_BAR_COLOR`] (progress 0)
/// to [`RELOAD_BAR_DONE_COLOR`] (progress 1). Non-finite `progress` falls
/// back to the start colour; finite values clamp to `0..=1`. Always finite
/// and deterministic. Pure.
pub fn reload_bar_fill_color(progress: f32) -> Color {
    let p = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let lo = RELOAD_BAR_COLOR.to_srgba();
    let hi = RELOAD_BAR_DONE_COLOR.to_srgba();
    Color::srgba(
        lo.red + (hi.red - lo.red) * p,
        lo.green + (hi.green - lo.green) * p,
        lo.blue + (hi.blue - lo.blue) * p,
        lo.alpha + (hi.alpha - lo.alpha) * p,
    )
}

/// Breathing brightness multiplier for the reload progress bar fill at time
/// `t` seconds: non-finite `t` returns 1.0 (full base fill, no dimming);
/// otherwise `s = 0.5 + 0.5 * sin(t * RELOAD_BAR_BREATH_RAD_PER_S)` and the
/// result is `1.0 - RELOAD_BAR_BREATH_AMP * (1.0 - s)`, breathing between
/// `1.0 - AMP` (0.90x) at the pulse trough and exactly 1.0 at the crest,
/// with t = 0 at the midpoint (0.95x). Always finite, positive, bounded in
/// `[1.0 - RELOAD_BAR_BREATH_AMP, 1.0]`, periodic with
/// `TAU / RELOAD_BAR_BREATH_RAD_PER_S`, deterministic. Pure.
pub fn reload_bar_breath_scale(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let s = 0.5 + 0.5 * (t * RELOAD_BAR_BREATH_RAD_PER_S).sin();
    1.0 - RELOAD_BAR_BREATH_AMP * (1.0 - s)
}

/// Live fill colour for the reload progress bar at `progress` and time `t`
/// seconds: the unchanged [`reload_bar_fill_color`]`(progress)` sRGB colour
/// with each RGB channel multiplied by [`reload_bar_breath_scale`]`(t)` and
/// alpha preserved, so the bar gently breathes in brightness while a reload
/// is progressing. Non-finite `t` returns the base fill colour exactly (no
/// dimming); RGB channels stay in 0.0..=1.0, always finite and
/// deterministic. Pure.
pub fn reload_bar_live_color(progress: f32, t: f32) -> Color {
    let base = reload_bar_fill_color(progress).to_srgba();
    let m = reload_bar_breath_scale(t);
    Color::srgba(base.red * m, base.green * m, base.blue * m, base.alpha)
}

/// Fill fraction for the bottom-right ammo-panel bar: while actively
/// reloading with valid finite positive durations (`reloading > 0.0` and
/// `reload_s > 0.0`), this is [`reload_progress`] (so it matches the
/// crosshair reload bar); otherwise (not reloading, or invalid reload
/// duration) it is the current magazine fraction `ammo / mag_size` via
/// [`frac`] (0.0 when `mag_size == 0`). Bounded to `0.0..=1.0`, finite
/// and deterministic. Pure.
pub fn ammo_bar_progress(reloading: f32, reload_s: f32, ammo: u32, mag_size: u32) -> f32 {
    if reloading.is_finite() && reloading > 0.0 && reload_s.is_finite() && reload_s > 0.0 {
        reload_progress(reloading, reload_s)
    } else {
        frac(ammo as f32, mag_size as f32)
    }
}

/// Low-ammo pulse colour for the ammo-panel bar at time `t` seconds:
/// per-channel lerp from [`AMMO_BAR_LOW_COLOR`] to
/// [`AMMO_BAR_LOW_PULSE_COLOR`] with `s = 0.5 + 0.5 * sin(t *
/// AMMO_PULSE_RAD_PER_S)` (non-finite `t` treated as 0.0 -> midpoint).
/// Same phase/rate as [`ammo_color`]. Always opaque, finite and
/// deterministic. Pure.
pub fn ammo_bar_low_color(t: f32) -> Color {
    let t = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (t * AMMO_PULSE_RAD_PER_S).sin();
    let lo = AMMO_BAR_LOW_COLOR.to_srgba();
    let hi = AMMO_BAR_LOW_PULSE_COLOR.to_srgba();
    Color::srgb(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
    )
}

/// Fill colour for the bottom-right ammo-panel bar: while actively
/// reloading with valid finite positive durations, [`reload_bar_fill_color`]
/// for `progress` (warm amber heating to bright pale gold in sync with the
/// crosshair bar); otherwise when `low_ammo && alive` the synced counter
/// pulse [`ammo_bar_low_color`]`(t)` (deep red to bright red-orange at
/// [`AMMO_PULSE_RAD_PER_S`]); else the idle grey-blue
/// ([`AMMO_BAR_IDLE_COLOR`]). Non-finite/invalid reload durations take the
/// low/idle branch. Always finite. Pure.
pub fn ammo_bar_color(
    reloading: f32,
    reload_s: f32,
    low_ammo: bool,
    alive: bool,
    progress: f32,
    t: f32,
) -> Color {
    if reloading.is_finite() && reloading > 0.0 && reload_s.is_finite() && reload_s > 0.0 {
        reload_bar_fill_color(progress)
    } else if low_ammo && alive {
        ammo_bar_low_color(t)
    } else {
        AMMO_BAR_IDLE_COLOR
    }
}

/// Per-weapon multiplier for the low-ammo warning pulse rate: sniper 0.8,
/// shotgun 0.85, lmg 0.9, smg 1.3, rifle and unknown/empty ids 1.0. The
/// SMG's low-ammo warning pulses faster and heavier single-shot guns slower,
/// while all HUD readouts share the same per-weapon phase. Always finite and
/// positive, bounded [0.8, 1.3]. Pure.
pub fn low_ammo_pulse_rate_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 0.8,
        "shotgun" => 0.85,
        "lmg" => 0.9,
        "smg" => 1.3,
        _ => 1.0,
    }
}

/// Low-ammo warning pulse angular rate (rad/s) for `weapon_id`:
/// `AMMO_PULSE_RAD_PER_S * low_ammo_pulse_rate_scale(weapon_id)`. Rifle and
/// unknown/empty ids give exactly `AMMO_PULSE_RAD_PER_S` (7.0 rad/s); sniper
/// 5.6, shotgun 5.95, lmg 6.3, smg 9.1 rad/s. Bounded [5.6, 9.1], finite and
/// positive. Pure.
pub fn low_ammo_pulse_rate_for(weapon_id: &str) -> f32 {
    AMMO_PULSE_RAD_PER_S * low_ammo_pulse_rate_scale(weapon_id)
}

/// Low-ammo pulse colour for the ammo-panel bar at time `t` seconds for
/// `weapon_id`: delegates exactly to [`ammo_bar_low_color`] when
/// `low_ammo_pulse_rate_scale(weapon_id) == 1.0`; otherwise the same
/// per-channel sRGB lerp from [`AMMO_BAR_LOW_COLOR`] to
/// [`AMMO_BAR_LOW_PULSE_COLOR`] with
/// `s = 0.5 + 0.5 * sin(t * low_ammo_pulse_rate_for(weapon_id))`
/// (non-finite `t` treated as 0.0 -> midpoint). Always opaque, finite and
/// deterministic. Pure.
pub fn ammo_bar_low_color_for(t: f32, weapon_id: &str) -> Color {
    if low_ammo_pulse_rate_scale(weapon_id) == 1.0 {
        return ammo_bar_low_color(t);
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * low_ammo_pulse_rate_for(weapon_id)).sin();
    let lo = AMMO_BAR_LOW_COLOR.to_srgba();
    let hi = AMMO_BAR_LOW_PULSE_COLOR.to_srgba();
    Color::srgb(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
    )
}

/// Fill colour for the bottom-right ammo-panel bar for `weapon_id`: while
/// actively reloading with valid finite positive durations,
/// [`reload_bar_fill_color`] for `progress`; otherwise when
/// `low_ammo && alive`, [`ammo_bar_low_color_for`]`(t, weapon_id)`; else
/// [`AMMO_BAR_IDLE_COLOR`]. Delegates exactly to [`ammo_bar_color`] when
/// `low_ammo_pulse_rate_scale(weapon_id) == 1.0`; non-finite/invalid reload
/// durations take the low/idle branch. Always finite. Pure.
#[allow(clippy::too_many_arguments)]
pub fn ammo_bar_color_for(
    reloading: f32,
    reload_s: f32,
    low_ammo: bool,
    alive: bool,
    progress: f32,
    t: f32,
    weapon_id: &str,
) -> Color {
    if low_ammo_pulse_rate_scale(weapon_id) == 1.0 {
        return ammo_bar_color(reloading, reload_s, low_ammo, alive, progress, t);
    }
    if reloading.is_finite() && reloading > 0.0 && reload_s.is_finite() && reload_s > 0.0 {
        reload_bar_fill_color(progress)
    } else if low_ammo && alive {
        ammo_bar_low_color_for(t, weapon_id)
    } else {
        AMMO_BAR_IDLE_COLOR
    }
}

/// True on the frame a previously visible reload bar stops being visible
/// because the reload ended: `was_visible` (the bar was shown on the
/// previous frame), still live and alive, no menu open, HUD not F10-hidden,
/// and the remaining `reloading` time has reached zero (non-finite treated
/// as ended). Pure and deterministic.
pub fn reload_completed_edge(
    was_visible: bool,
    live: bool,
    alive: bool,
    reloading: f32,
    menu_open: bool,
    hud_hidden: bool,
) -> bool {
    was_visible
        && live
        && alive
        && !menu_open
        && !hud_hidden
        && (!reloading.is_finite() || reloading <= 0.0)
}

/// Opacity in `0.0..=1.0` of the reload-complete bar flash for the remaining
/// `timer` seconds: non-finite or `<= 0.0` yields `0.0`, otherwise
/// `(timer / RELOAD_COMPLETE_FLASH_S).clamp(0.0, 1.0)` (full at the start,
/// linear fade to zero at expiry). Pure.
pub fn reload_flash_alpha(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    (timer / RELOAD_COMPLETE_FLASH_S).clamp(0.0, 1.0)
}

/// Fill colour for the reload-complete flash at remaining `timer` seconds:
/// [`RELOAD_BAR_DONE_COLOR`]'s RGB with alpha scaled by
/// [`reload_flash_alpha`] (so the full pale-gold bar fades out). Always
/// finite; alpha is 0.0 when the flash is expired/non-finite. Pure.
pub fn reload_flash_color(timer: f32) -> Color {
    let done = RELOAD_BAR_DONE_COLOR.to_srgba();
    let a = done.alpha * reload_flash_alpha(timer);
    Color::srgba(done.red, done.green, done.blue, a)
}

/// Per-weapon duration multiplier for the reload-complete flash window:
/// sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.85, rifle and unknown/empty
/// ids 1.0 (same mapping as [`crosshair_hit_pop_weapon_scale`]). Heavy
/// weapons keep the pale-gold completion flash and ammo-counter punch a
/// little longer while the SMG snaps past quicker. Always finite and
/// positive, bounded [0.8, 1.3]. Pure.
pub fn reload_flash_duration_scale(weapon_id: &str) -> f32 {
    match weapon_id {
        "sniper" => 1.25,
        "shotgun" => 1.15,
        "lmg" => 1.1,
        "smg" => 0.85,
        _ => 1.0,
    }
}

/// Reload-complete flash lifetime (seconds) for `weapon_id`:
/// `RELOAD_COMPLETE_FLASH_S * reload_flash_duration_scale(weapon_id)`.
/// Rifle and unknown/empty ids return exactly `RELOAD_COMPLETE_FLASH_S`
/// (0.18 s); sniper 0.225 s, shotgun 0.207 s, lmg 0.198 s, smg 0.153 s.
/// Bounded [0.153, 0.225], finite and positive. Pure.
pub fn reload_flash_duration_for(weapon_id: &str) -> f32 {
    RELOAD_COMPLETE_FLASH_S * reload_flash_duration_scale(weapon_id)
}

/// Opacity in `0.0..=1.0` of the reload-complete bar flash at remaining
/// `timer` seconds for `weapon_id`: delegates exactly to
/// [`reload_flash_alpha`] when `reload_flash_duration_scale(weapon_id) ==
/// 1.0` (rifle/unknown/empty); otherwise non-finite or non-positive
/// timers yield `0.0` and finite timers yield `(timer /
/// reload_flash_duration_for(weapon_id)).clamp(0.0, 1.0)`. Pure.
pub fn reload_flash_alpha_for(timer: f32, weapon_id: &str) -> f32 {
    if reload_flash_duration_scale(weapon_id) == 1.0 {
        return reload_flash_alpha(timer);
    }
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    (timer / reload_flash_duration_for(weapon_id)).clamp(0.0, 1.0)
}

/// Fill colour for the reload-complete flash at remaining `timer` seconds
/// for `weapon_id`: delegates exactly to [`reload_flash_color`] when
/// `reload_flash_duration_scale(weapon_id) == 1.0`; otherwise
/// [`RELOAD_BAR_DONE_COLOR`]'s RGB with alpha scaled by
/// [`reload_flash_alpha_for`]`(timer, weapon_id)` (so the full pale-gold
/// bar fades out over the per-weapon window). Always finite; alpha is 0.0
/// when the flash is expired/non-finite. Pure.
pub fn reload_flash_color_for(timer: f32, weapon_id: &str) -> Color {
    if reload_flash_duration_scale(weapon_id) == 1.0 {
        return reload_flash_color(timer);
    }
    let done = RELOAD_BAR_DONE_COLOR.to_srgba();
    let a = done.alpha * reload_flash_alpha_for(timer, weapon_id);
    Color::srgba(done.red, done.green, done.blue, a)
}

/// Font size (px) for the big bottom-right ammo counter at remaining
/// reload-complete flash timer seconds (legacy linear curve, kept unchanged
/// for compatibility and tests; runtime uses [`ammo_font_size_eased`]):
/// non-finite or non-positive timers return [`AMMO_BASE_FONT_PX`] (42 px);
/// otherwise `t = (timer / RELOAD_COMPLETE_FLASH_S).clamp(0.0, 1.0)` and the
/// size is `AMMO_BASE_FONT_PX * (1.0 + AMMO_RELOAD_POP_SCALE_AMP * t)` - peak
/// 49.56 px right when the reload finishes, decaying linearly to 42 px
/// over [`RELOAD_COMPLETE_FLASH_S`]. Bounded `42.0..=49.56`, finite and
/// deterministic. Pure.
#[allow(dead_code)] // legacy linear ammo pop curve kept for compatibility and tests; runtime uses ammo_font_size_eased
pub fn ammo_font_size(reload_flash_timer: f32) -> f32 {
    if !reload_flash_timer.is_finite() || reload_flash_timer <= 0.0 {
        return AMMO_BASE_FONT_PX;
    }
    let t = (reload_flash_timer / RELOAD_COMPLETE_FLASH_S).clamp(0.0, 1.0);
    AMMO_BASE_FONT_PX * (1.0 + AMMO_RELOAD_POP_SCALE_AMP * t)
}

/// Font size (px) for the big bottom-right ammo counter at remaining
/// reload-complete flash timer seconds on the eased runtime curve: same
/// guards and window as [`ammo_font_size`], `t = (timer /
/// RELOAD_COMPLETE_FLASH_S).clamp(0.0, 1.0)`, and the quadratic ease
/// `s = t * t` so the size is `AMMO_BASE_FONT_PX * (1.0 +
/// AMMO_RELOAD_POP_SCALE_AMP * s)`. Peak 49.56 px at the completion frame
/// (and over-long timers clamp at the peak), settling to 42 px right when
/// the reload finishes with a faster initial drop and zero slope as the timer
/// drains to 0. Equals the legacy curve at both endpoints and is strictly
/// inside it between them. Bounded `42.0..=49.56`, non-decreasing in
/// `reload_flash_timer`, finite and deterministic. Pure.
pub fn ammo_font_size_eased(reload_flash_timer: f32) -> f32 {
    if !reload_flash_timer.is_finite() || reload_flash_timer <= 0.0 {
        return AMMO_BASE_FONT_PX;
    }
    let t = (reload_flash_timer / RELOAD_COMPLETE_FLASH_S).clamp(0.0, 1.0);
    let s = t * t;
    AMMO_BASE_FONT_PX * (1.0 + AMMO_RELOAD_POP_SCALE_AMP * s)
}

/// Font size (px) for the big bottom-right ammo counter at remaining
/// reload-complete flash timer seconds for `weapon_id` (legacy linear curve,
/// kept unchanged for compatibility and tests; runtime uses
/// [`ammo_font_size_for_eased`]): delegates exactly to [`ammo_font_size`]
/// when `reload_flash_duration_scale(weapon_id) == 1.0` (rifle/unknown/empty);
/// otherwise non-finite or non-positive timers return [`AMMO_BASE_FONT_PX`]
/// (42 px) and finite timers use
/// `t = (reload_flash_timer / reload_flash_duration_for(weapon_id)).clamp(0.0, 1.0)`
/// with size `AMMO_BASE_FONT_PX * (1.0 + AMMO_RELOAD_POP_SCALE_AMP * t)` -
/// peak 49.56 px right when the reload finishes, decaying linearly to 42 px
/// over the per-weapon flash window. Bounded `42.0..=49.56`, finite and
/// deterministic. Pure.
#[allow(dead_code)] // legacy linear ammo pop curve kept for compatibility and tests; runtime uses ammo_font_size_for_eased
pub fn ammo_font_size_for(reload_flash_timer: f32, weapon_id: &str) -> f32 {
    if reload_flash_duration_scale(weapon_id) == 1.0 {
        return ammo_font_size(reload_flash_timer);
    }
    if !reload_flash_timer.is_finite() || reload_flash_timer <= 0.0 {
        return AMMO_BASE_FONT_PX;
    }
    let t = (reload_flash_timer / reload_flash_duration_for(weapon_id)).clamp(0.0, 1.0);
    AMMO_BASE_FONT_PX * (1.0 + AMMO_RELOAD_POP_SCALE_AMP * t)
}

/// Font size (px) for the big bottom-right ammo counter at remaining
/// reload-complete flash timer seconds for `weapon_id` on the eased runtime
/// curve: delegates exactly to [`ammo_font_size_eased`] when
/// `reload_flash_duration_scale(weapon_id) == 1.0` (rifle/unknown/empty);
/// otherwise non-finite or non-positive timers return [`AMMO_BASE_FONT_PX`]
/// (42 px) and finite timers use
/// `t = (reload_flash_timer / reload_flash_duration_for(weapon_id)).clamp(0.0, 1.0)`
/// with the quadratic ease `s = t * t` and size `AMMO_BASE_FONT_PX * (1.0 +
/// AMMO_RELOAD_POP_SCALE_AMP * s)`. Peak 49.56 px on the completion frame
/// (over-long timers clamp at the peak), settling to 42 px over the
/// per-weapon flash window with zero slope as the timer drains to 0; equals
/// the legacy per-weapon curve at both endpoints and is strictly inside it
/// between them. Bounded `42.0..=49.56`, non-decreasing in
/// `reload_flash_timer`, finite and deterministic. Pure.
pub fn ammo_font_size_for_eased(reload_flash_timer: f32, weapon_id: &str) -> f32 {
    if reload_flash_duration_scale(weapon_id) == 1.0 {
        return ammo_font_size_eased(reload_flash_timer);
    }
    if !reload_flash_timer.is_finite() || reload_flash_timer <= 0.0 {
        return AMMO_BASE_FONT_PX;
    }
    let t = (reload_flash_timer / reload_flash_duration_for(weapon_id)).clamp(0.0, 1.0);
    let s = t * t;
    AMMO_BASE_FONT_PX * (1.0 + AMMO_RELOAD_POP_SCALE_AMP * s)
}

/// Whether the pooled reload progress bar should be shown: live match,
/// local player alive, not behind an open menu or F10-hidden HUD, and
/// actively reloading with finite positive remaining time and finite
/// positive total reload duration. Pure and deterministic.
pub fn reload_bar_visible(
    live: bool,
    alive: bool,
    reloading: f32,
    reload_s: f32,
    menu_open: bool,
    hud_hidden: bool,
) -> bool {
    live && alive
        && !menu_open
        && !hud_hidden
        && reloading.is_finite()
        && reloading > 0.0
        && reload_s.is_finite()
        && reload_s > 0.0
}

/// World-space anchor of a remote player's nameplate: 2.2 m above the
/// interpolated feet position. Pure.
pub fn nameplate_anchor(feet: Vec3) -> Vec3 {
    feet + Vec3::Y * NAMEPLATE_HEIGHT_M
}

/// Rounded distance bucket (metres) shown on a remote player's nameplate.
///
/// Rounds `dist` to the nearest 5 m and caps the result at
/// [`NAMEPLATE_MAX_DIST_M`] (80 m), so the label suffix only changes when
/// the player crosses a 5 m boundary rather than on every frame of movement.
/// Non-finite, zero and negative distances map to `0`. Pure.
pub fn nameplate_distance_bucket(dist: f32) -> u32 {
    if !dist.is_finite() || dist <= 0.0 {
        0
    } else {
        ((dist / 5.0).round() as u32)
            .saturating_mul(5)
            .min(NAMEPLATE_MAX_DIST_M as u32)
    }
}

/// Text of a remote player's nameplate: `#id  hp  {bucket}m`.
///
/// `bucket` is a rounded distance in metres from
/// [`nameplate_distance_bucket`]. Pure (unit-tested).
pub fn nameplate_label(id: u16, hp: u8, bucket: u32) -> String {
    format!("#{id}  {hp}  {bucket}m")
}

/// Nameplate label including the remote's shield pool when positive:
/// `#id  hp+shield  {bucket}m` (e.g. `#3  87+50  25m`); with shield 0 it
/// returns the exact existing `nameplate_label(id, hp, bucket)` string.
/// Pure.
pub fn nameplate_label_with_shield(id: u16, hp: u8, shield: u8, bucket: u32) -> String {
    if shield > 0 {
        format!("#{id}  {hp}+{shield}  {bucket}m")
    } else {
        nameplate_label(id, hp, bucket)
    }
}

/// Select up to `limit` nameplate candidate ids to display: candidates
/// with a finite non-negative distance are sorted nearest-first, ties
/// broken by ascending player id, and truncated to `limit`. Non-finite or
/// negative distances are ignored. `limit == 0` or no valid candidates
/// returns an empty Vec. Pure and deterministic.
pub fn nearest_nameplate_ids(candidates: &[(u16, f32)], limit: usize) -> Vec<u16> {
    let mut valid: Vec<(u16, f32)> = candidates
        .iter()
        .copied()
        .filter(|(_, dist)| dist.is_finite() && *dist >= 0.0)
        .collect();
    valid.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    valid.truncate(limit.min(valid.len()));
    valid.into_iter().map(|(id, _)| id).collect()
}

/// Whether a projected remote player deserves a nameplate this frame.
///
/// `screen_x`/`screen_y` are the projected anchor in logical viewport
/// pixels, `w`/`h` the logical viewport size, `alive` the remote's
/// health > 0 state and `dist` the camera-to-anchor distance in metres.
/// Visible only when alive, every input finite, the viewport non-empty,
/// `0..=NAMEPLATE_MAX_DIST_M` in range, and the anchor strictly inside
/// the viewport grown by [`NAMEPLATE_MARGIN_PX`] on every side. Pure.
pub fn nameplate_visible(
    screen_x: f32,
    screen_y: f32,
    w: f32,
    h: f32,
    alive: bool,
    dist: f32,
) -> bool {
    if !alive {
        return false;
    }
    if !(screen_x.is_finite()
        && screen_y.is_finite()
        && w.is_finite()
        && h.is_finite()
        && dist.is_finite())
    {
        return false;
    }
    if w <= 0.0 || h <= 0.0 || dist < 0.0 || dist > NAMEPLATE_MAX_DIST_M {
        return false;
    }
    screen_x > -NAMEPLATE_MARGIN_PX
        && screen_x < w + NAMEPLATE_MARGIN_PX
        && screen_y > -NAMEPLATE_MARGIN_PX
        && screen_y < h + NAMEPLATE_MARGIN_PX
}

/// Whether remote nameplates may show at all this frame: only during a
/// live match (`lobby_state == 2`) while the local player is alive.
pub fn nameplate_live_visible(lobby_state: u8, local_alive: bool) -> bool {
    lobby_state == 2 && local_alive
}

/// Whether a world-voxel raycast hit blocks the camera-to-anchor line of
/// sight for a nameplate. `hit_dist` is the nearest solid-voxel hit along
/// the ray (`None` for a clear line) and `target_dist` the camera-to-anchor
/// distance in metres. Non-finite/degenerate targets are never treated as
/// blocked, and a hit within [`NAMEPLATE_LOS_MARGIN_M`] of the anchor still
/// counts as visible (the head sits at/inside the ray end). Pure.
pub fn nameplate_line_blocked(hit_dist: Option<f32>, target_dist: f32) -> bool {
    if !target_dist.is_finite() || target_dist <= NAMEPLATE_LOS_MARGIN_M {
        return false;
    }
    match hit_dist {
        Some(d) if d.is_finite() => d < target_dist - NAMEPLATE_LOS_MARGIN_M,
        _ => false,
    }
}

/// Nameplate text colour from a health fraction.
///
/// Bands: strictly above 0.5 green (0.45, 0.90, 0.45), strictly above
/// 0.25 up to 0.5 amber (1.0, 0.78, 0.25), at/below 0.25 red-orange
/// (1.0, 0.38, 0.20). NaN falls back to full health (green), +/-infinity
/// clamp to the high/low end bands, and finite input is clamped to
/// `0.0..=1.0`, so the result is always one of the three finite band
/// colours. Pure, no alloc.
pub fn nameplate_color(hp_frac: f32) -> Color {
    let f = if hp_frac.is_nan() {
        1.0
    } else {
        hp_frac.clamp(0.0, 1.0)
    };
    if f > NAMEPLATE_HIGH_HP {
        NAMEPLATE_HIGH_COLOR
    } else if f > NAMEPLATE_LOW_HP {
        NAMEPLATE_MID_COLOR
    } else {
        NAMEPLATE_LOW_COLOR
    }
}

/// Time-animated nameplate colour mirroring [`nameplate_color`]: high/mid
/// health nameplates keep their flat colour (`nameplate_color(hp_frac)`),
/// while low health (`hp_frac <= NAMEPLATE_LOW_HP`, same NaN/clamp guards
/// as `nameplate_color`) pulses per sRGB channel between
/// [`NAMEPLATE_LOW_COLOR`] and [`NAMEPLATE_LOW_PULSE_COLOR`] with
/// `s = 0.5 + 0.5 * sin(t * NAMEPLATE_LOW_PULSE_RAD_PER_S)` (non-finite `t`
/// treated as 0.0 -> midpoint). Always opaque, finite and deterministic.
/// Pure.
pub fn nameplate_color_at(hp_frac: f32, t: f32) -> Color {
    let f = if hp_frac.is_nan() {
        1.0
    } else {
        hp_frac.clamp(0.0, 1.0)
    };
    if f > NAMEPLATE_LOW_HP {
        return nameplate_color(hp_frac);
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * NAMEPLATE_LOW_PULSE_RAD_PER_S).sin();
    let lo = NAMEPLATE_LOW_COLOR.to_srgba();
    let hi = NAMEPLATE_LOW_PULSE_COLOR.to_srgba();
    Color::srgb(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
    )
}

/// Alpha multiplier for a nameplate at camera-to-anchor distance `dist`
/// (metres).
///
/// Non-finite distances fall back to full alpha (1.0). At or inside
/// [`NAMEPLATE_FADE_NEAR_M`] (40 m) alpha is 1.0; from there it eases
/// linearly down to [`NAMEPLATE_FAR_MIN_ALPHA`] (0.55) at
/// [`NAMEPLATE_MAX_DIST_M`] (80 m) and is capped there for any farther
/// distance, so labels recede gently without popping. Pure, no alloc.
pub fn nameplate_far_alpha(dist: f32) -> f32 {
    if !dist.is_finite() || dist <= NAMEPLATE_FADE_NEAR_M {
        return 1.0;
    }
    let t = ((dist - NAMEPLATE_FADE_NEAR_M) / (NAMEPLATE_MAX_DIST_M - NAMEPLATE_FADE_NEAR_M))
        .clamp(0.0, 1.0);
    1.0 + (NAMEPLATE_FAR_MIN_ALPHA - 1.0) * t
}

/// Copy `color` with its sRGB alpha replaced by `alpha`.
///
/// RGB channels are preserved unchanged (converted through `to_srgba`).
/// Finite alpha is clamped to `0.0..=1.0`; non-finite alpha (NaN/inf)
/// falls back to fully opaque 1.0. Pure, no alloc.
pub fn nameplate_with_alpha(color: Color, alpha: f32) -> Color {
    let c = color.to_srgba();
    let a = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    Color::srgba(c.red, c.green, c.blue, a)
}

/// Top-left UI position `(left, top)` of a nameplate label whose anchor
/// projected to `(px, py)` logical pixels: horizontally centred on the
/// anchor via the fixed label width, lifted [`NAMEPLATE_LIFT_PX`] so the
/// text sits above the anchor. Pure.
fn nameplate_top_left(px: f32, py: f32) -> (f32, f32) {
    (px - NAMEPLATE_WIDTH_PX * 0.5, py - NAMEPLATE_LIFT_PX)
}

/// One remote player that passed the alive/sample/projection/LOS checks
/// this frame, before the [`NAMEPLATE_SLOTS`] cap is applied.
#[derive(Clone, Copy)]
struct NameplateCandidate {
    id: u16,
    hp: u8,
    /// Remote shield pool (`RemotePlayers.shield`, 0 when absent).
    shield: u8,
    dist: f32,
    left: f32,
    top: f32,
}

/// What a nameplate pool slot should show this frame.
#[derive(Clone, Copy)]
struct NameplatePlacement {
    id: u16,
    hp: u8,
    /// Remote shield pool shown as `hp+shield` when positive.
    shield: u8,
    /// Rounded distance bucket ([`nameplate_distance_bucket`]) in metres.
    bucket: u32,
    left: f32,
    top: f32,
    color: Color,
}

/// Last text written to a slot so the label string is only rebuilt when
/// the id, health, shield or rounded distance bucket actually changes (no
/// per-frame `format!`).
#[derive(Clone, Copy, Default)]
struct NameplateTextCache {
    id: u16,
    hp: u8,
    shield: u8,
    bucket: u32,
    valid: bool,
}

/// Zone/alive status line (top-centre). Pure (unit-tested).
fn format_status(
    lobby_state: u8,
    zone_remain: f32,
    zone_radius: f32,
    alive: u32,
    total: u16,
    ready: usize,
) -> String {
    match lobby_state {
        1 => "MATCH STARTING".to_string(),
        3 => "MATCH ENDED".to_string(),
        2 => {
            let mm = (zone_remain as u32) / 60;
            let ss = (zone_remain as u32) % 60;
            if total > 0 {
                format!("ZONE {mm}:{ss:02} | R{zone_radius:.0}m | ALIVE {alive}/{total}")
            } else {
                format!("ZONE {mm}:{ss:02} | R{zone_radius:.0}m | ALIVE {alive}")
            }
        }
        _ => {
            if total > 0 {
                format!("LOBBY {ready}/{total} READY")
            } else {
                "WAITING FOR PLAYERS".to_string()
            }
        }
    }
}

/// Append the outside-zone warning to the HUD status line (pure, unit-tested).
///
/// While the local player is horizontally outside the live zone radius the
/// status text gains a trailing ` | OUTSIDE ZONE`. Inside the zone the input
/// is returned unchanged. Idempotent: a status that already carries the
/// `OUTSIDE ZONE` marker is returned as-is so a repeated refresh can never
/// stack the suffix twice.
pub fn zone_status_warning(status: &str, outside: bool) -> String {
    if !outside {
        return status.to_string();
    }
    if status.contains("OUTSIDE ZONE") {
        return status.to_string();
    }
    format!("{status} | OUTSIDE ZONE")
}

/// Low-zone-timer warning window (seconds): in a live match with the local
/// player inside the zone, the top-centre status line pulses warm amber while
/// `0 < zone_remaining <= ZONE_TIMER_WARN_S` so the upcoming shrink reads at a
/// glance.
pub const ZONE_TIMER_WARN_S: f32 = 10.0;
/// Low-zone-timer pulse, resting (trough) end: warm amber. The status line
/// interpolates from this colour toward [`ZONE_TIMER_WARN_PULSE_COLOR`].
const ZONE_TIMER_WARN_COLOR: Color = Color::srgb(1.0, 0.72, 0.25);
/// Low-zone-timer pulse, bright (crest) end: a hotter warning orange that is
/// clearly redder than the amber trough while staying distinct from the
/// outside-zone red-orange of [`status_color`].
const ZONE_TIMER_WARN_PULSE_COLOR: Color = Color::srgb(1.0, 0.42, 0.20);
/// Angular rate (radians per second) of the low-zone-timer pulse: about one
/// cycle per second, matching the low-health/low-ammo HUD pulse cadence.
const ZONE_TIMER_PULSE_RAD_PER_S: f32 = 6.0;

/// Resting colour of the top-centre compass strip ([`CompassText`]),
/// matching its spawn colour (white). Also used inside the zone or
/// outside a live match.
pub const COMPASS_COLOR: Color = Color::WHITE;
/// Crest colour of the outside-zone compass warning pulse: while the strip
/// is in its live outside-zone warning state its colour breathes per sRGB
/// channel between `status_color(true)` (trough red-orange) and this warmer
/// brighter crest via [`compass_warn_pulse_color`] / [`compass_color_at`].
pub const COMPASS_WARN_PULSE_COLOR: Color = Color::srgb(1.0, 0.55, 0.38);
/// Angular rate (radians per second) of the compass outside-zone warning
/// pulse: ~1.05 s per cycle at 6 rad/s (`TAU / 6.0`), matching the
/// low-HP/low-ammo HUD pulse cadence.
pub const COMPASS_WARN_PULSE_RAD_PER_S: f32 = 6.0;

/// Colour of the top-centre compass strip: the outside-zone warning
/// red-orange [`status_color`]`(true)` while `outside && live` (matching
/// the status line directly below), otherwise the resting white
/// [`COMPASS_COLOR`]. Always opaque, finite and deterministic. Pure.
pub fn compass_color(outside: bool, live: bool) -> Color {
    if outside && live {
        status_color(true)
    } else {
        COMPASS_COLOR
    }
}

/// Breathing warning colour of the top-centre compass strip while the local
/// player is outside a live zone at time `t` seconds: non-finite `t` returns
/// `status_color(true)` exactly (trough, s = 0); otherwise `s = 0.5 + 0.5 *
/// sin(t * COMPASS_WARN_PULSE_RAD_PER_S)` (0 at the trough, 1 at the crest)
/// and each sRGB channel is lerped `base + (crest - base) * s` from
/// `status_color(true)` (red-orange 1.0, 0.35, 0.25) toward
/// [`COMPASS_WARN_PULSE_COLOR`] (warm 1.0, 0.55, 0.38). Always opaque,
/// finite, channels bounded between base and crest, periodic with `TAU /
/// COMPASS_WARN_PULSE_RAD_PER_S` (~1.05 s), deterministic. Pure.
pub fn compass_warn_pulse_color(t: f32) -> Color {
    let lo = status_color(true).to_srgba();
    let hi = COMPASS_WARN_PULSE_COLOR.to_srgba();
    let s = if t.is_finite() {
        0.5 + 0.5 * (t * COMPASS_WARN_PULSE_RAD_PER_S).sin()
    } else {
        0.0
    };
    Color::srgba(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
        1.0,
    )
}

/// Compass strip colour with a breathing outside-zone warning: while
/// `outside && live` returns [`compass_warn_pulse_color`]`(t)` (pulsing
/// between the red-orange warning and the warm crest), otherwise delegates
/// to the unchanged [`compass_color`]`(outside, live)` so resting/inside
/// strips stay exactly [`COMPASS_COLOR`] (white). Always opaque, finite,
/// deterministic. Pure.
pub fn compass_color_at(outside: bool, live: bool, t: f32) -> Color {
    if outside && live {
        compass_warn_pulse_color(t)
    } else {
        compass_color(outside, live)
    }
}

/// Status-line colour for the local player's zone state (pure, unit-tested).
///
/// Outside the live zone the line turns warning red-orange
/// (`R > G` and `R > B`); inside (or outside a live match) it stays the
/// historical pale blue used when `StatusText` is spawned. Both channels are
/// finite sRGB values in `0..=1`.
pub fn status_color(outside: bool) -> Color {
    if outside {
        Color::srgb(1.0, 0.35, 0.25)
    } else {
        Color::srgb(0.75, 0.90, 1.0)
    }
}

/// Status-line colour with low-zone-timer warning:
/// - `outside == true` always uses the red-orange [`status_color`] warning
///   (takes precedence over the timer pulse);
/// - otherwise only in a live match (`live == true`) with a finite
///   `zone_remain` in `(0.0, ZONE_TIMER_WARN_S]`, pulse per sRGB channel
///   between [`ZONE_TIMER_WARN_COLOR`] and [`ZONE_TIMER_WARN_PULSE_COLOR`]
///   with `s = 0.5 + 0.5 * sin(t * ZONE_TIMER_PULSE_RAD_PER_S)` (non-finite
///   `t` treated as 0.0, starting at the midpoint);
/// - otherwise the normal pale blue [`status_color(false)`].
///
/// Always fully opaque and finite.
pub fn status_color_at(outside: bool, live: bool, zone_remain: f32, t: f32) -> Color {
    if outside {
        return status_color(true);
    }
    if !live || !zone_remain.is_finite() || zone_remain <= 0.0 || zone_remain > ZONE_TIMER_WARN_S {
        return status_color(false);
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * ZONE_TIMER_PULSE_RAD_PER_S).sin();
    let lo = ZONE_TIMER_WARN_COLOR.to_srgba();
    let hi = ZONE_TIMER_WARN_PULSE_COLOR.to_srgba();
    Color::srgba(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
        1.0,
    )
}

/// Live status-line colour with a breathing outside-zone warning: while
/// `outside && live` returns [`compass_warn_pulse_color`]`(t)`, so the status
/// line directly below the compass strip pulses between `status_color(true)`
/// (red-orange trough) and [`COMPASS_WARN_PULSE_COLOR`] (warm crest) at
/// [`COMPASS_WARN_PULSE_RAD_PER_S`] in lockstep with the compass warning;
/// every other combination (inside, non-live, low-zone-timer warning) simply
/// delegates to the unchanged [`status_color_at`]`(outside, live,
/// zone_remain, t)`, preserving the low-zone-timer pulse, pale-blue inside
/// colour and flat non-live outside red exactly. Always opaque, finite,
/// deterministic. Pure.
pub fn status_color_live_at(outside: bool, live: bool, zone_remain: f32, t: f32) -> Color {
    if outside && live {
        compass_warn_pulse_color(t)
    } else {
        status_color_at(outside, live, zone_remain, t)
    }
}

/// Live graphics-state line for the F1 debug overlay (single line, pure).
///
/// Formats the runtime-tunable graphics settings cycled in-game by F2
/// (quality preset), F3 (AA mode), F4 (CAS on/off), F6 (fog density) and
/// the render scale: `gfx <preset> aa <aa> cas <on|off> scale <x.xx> fog
/// <mode>`. The F6 fog cycle order is preset linear fog (0) -> clearer (1)
/// -> denser (2), matching [`crate::render::FOG_CYCLE_LEN`]; out-of-range
/// indices wrap modulo that length rather than labelling an invalid mode.
/// The render scale is clamped to `0.25..=4.0` (non-finite values fall back
/// to `1.0`) so a stray value can never print `NaN`/`inf` into the overlay.
pub fn debug_gfx_line(
    preset: &str,
    aa: &str,
    cas_enabled: bool,
    render_scale: f32,
    fog_density_idx: usize,
) -> String {
    let scale = if render_scale.is_finite() {
        render_scale.clamp(0.25, 4.0)
    } else {
        1.0
    };
    let fog = match fog_density_idx % crate::render::FOG_CYCLE_LEN {
        0 => "preset",
        1 => "clear",
        _ => "dense",
    };
    let cas = if cas_enabled { "on" } else { "off" };
    format!("gfx {preset} aa {aa} cas {cas} scale {scale:.2} fog {fog}")
}

/// Compact audio state line for the F1-F3 debug overlay:
/// `audio mute {on|off} gizmos {on|off}`. `mute on` means the F7 master
/// mute is active (all buses silent); `gizmos on` means F8 audio debug
/// rings are being drawn. Single-line and deterministic.
pub fn debug_audio_line(muted: bool, debug_gizmos: bool) -> String {
    let mute = if muted { "on" } else { "off" };
    let gizmos = if debug_gizmos { "on" } else { "off" };
    format!("audio mute {mute} gizmos {gizmos}")
}

/// Optional audio state line for the debug overlay: returns `None` when
/// neither resource is present (bare test Apps without the audio plugin),
/// otherwise `Some(debug_audio_line(..))` with missing flags defaulting
/// to false (unmuted / gizmos off). Pure.
pub fn debug_audio_status(muted: Option<bool>, debug_gizmos: Option<bool>) -> Option<String> {
    if muted.is_none() && debug_gizmos.is_none() {
        return None;
    }
    Some(debug_audio_line(
        muted.unwrap_or(false),
        debug_gizmos.unwrap_or(false),
    ))
}

/// What a kill-feed entry represents, used to colour-code its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedKind {
    /// The local player confirmed a kill (gold).
    OwnKill,
    /// A remote player's health went to 0 in the snapshot (muted red).
    Elimination,
    /// Local server-accepted floor-loot pickup (cyan).
    Pickup,
}

/// Row colour for a kill-feed entry kind.
///
/// Own kills are warm gold (`R > G > B`) so they pop as a positive reward
/// without blending into the pale-blue sky; remote eliminations are a muted
/// red (`R > G >= B`, desaturated so they read as neutral information rather
/// than an alarm); local floor-loot pickups are bright cyan (`B >= G > R`).
/// All are legible against the dark HUD panels and sky, and light enough to
/// read at 14 px against the top-right of the frame.
pub fn feed_color(kind: FeedKind) -> Color {
    match kind {
        FeedKind::OwnKill => Color::srgb(1.0, 0.84, 0.35),
        FeedKind::Elimination => Color::srgb(0.90, 0.62, 0.58),
        FeedKind::Pickup => Color::srgb(0.55, 0.85, 1.0),
    }
}

/// Opacity of a kill-feed row at `age` seconds old out of a total `ttl`.
///
/// Returns 0 when `age` or `ttl` is non-finite or `ttl <= 0`. Otherwise the
/// row is fully opaque (`1.0`) while `age <= (ttl - FEED_FADE_S).max(0.0)`
/// and fades linearly to 0 across the remaining window:
/// `((ttl - age) / (ttl - start)).clamp(0.0, 1.0)`. With [`FEED_TTL_S`]
/// (6.0 s) that means opaque through age 5.0 s, 0.5 at 5.5 s, 0.0 at 6.0 s
/// and clamped 0 beyond. A short `ttl` (at most [`FEED_FADE_S`]) fades from
/// age 0 instead of jumping. Always within `0.0..=1.0` and non-increasing
/// in `age`. Pure, no alloc.
pub fn feed_fade_alpha(age: f32, ttl: f32) -> f32 {
    if !age.is_finite() || !ttl.is_finite() || ttl <= 0.0 {
        return 0.0;
    }
    let start = (ttl - FEED_FADE_S).max(0.0);
    if age <= start {
        1.0
    } else {
        ((ttl - age) / (ttl - start)).clamp(0.0, 1.0)
    }
}

/// Intro opacity of a kill-feed row at `age` seconds old: 0.0 at age 0,
/// rising linearly to 1.0 at `FEED_FADE_IN_S` and staying 1.0 after.
/// Non-finite or non-positive age returns 0.0 (non-finite kept out of the
/// fade math; note +infinity returns 0.0 by this guard). Always finite in
/// [0.0, 1.0] and non-decreasing across finite ages.
pub fn feed_fade_in_alpha(age: f32) -> f32 {
    if !age.is_finite() || age <= 0.0 {
        0.0
    } else {
        (age / FEED_FADE_IN_S).clamp(0.0, 1.0)
    }
}

/// Horizontal slide-in offset (HUD px, positive = left of the resting spot)
/// of a kill-feed row at entry `age` seconds: non-finite `age` returns 0.0
/// (settled); `age >= FEED_FADE_IN_S` returns 0.0 (settled); `age <= 0.0`
/// returns `FEED_SLIDE_PX` (full arrival offset); otherwise
/// `t = (age / FEED_FADE_IN_S).clamp(0.0, 1.0)` and returns
/// `FEED_SLIDE_PX * (1.0 - t)`, so a fresh row starts `FEED_SLIDE_PX`
/// (12 px) left of rest and slides linearly right to 0 over
/// [`FEED_FADE_IN_S`] (0.15 s) in sync with the fade-in alpha
/// ([`feed_fade_in_alpha`]). Always finite, bounded
/// `0.0..=FEED_SLIDE_PX`, non-increasing as `age` grows, deterministic.
/// Pure.
pub fn feed_slide_px(age: f32) -> f32 {
    if !age.is_finite() || age >= FEED_FADE_IN_S {
        return 0.0;
    }
    if age <= 0.0 {
        return FEED_SLIDE_PX;
    }
    let t = (age / FEED_FADE_IN_S).clamp(0.0, 1.0);
    FEED_SLIDE_PX * (1.0 - t)
}

/// Horizontal fade-tail slide-out offset (HUD px, positive = further left of
/// the resting spot) of a kill-feed row at entry `age` seconds: non-finite
/// `age` returns 0.0 (no drift); otherwise `fade_start = FEED_TTL_S -
/// FEED_FADE_S` (5.0 s) and `f = ((age - fade_start) / FEED_FADE_S).clamp(0.0,
/// 1.0)`, returning `FEED_EXIT_PX * f` — 0.0 through the first 5.0 s,
/// ramping linearly from 0 to `FEED_EXIT_PX` (8 px) across the final
/// [`FEED_FADE_S`] (1.0 s) fade-out tail, clamping at 8 px for older ages.
/// Always finite, bounded `0.0..=FEED_EXIT_PX`, non-decreasing with `age`,
/// deterministic. Pure.
pub fn feed_exit_px(age: f32) -> f32 {
    if !age.is_finite() {
        return 0.0;
    }
    let fade_start = FEED_TTL_S - FEED_FADE_S;
    let f = ((age - fade_start) / FEED_FADE_S).clamp(0.0, 1.0);
    FEED_EXIT_PX * f
}

/// Font-size recede multiplier for a kill-feed row at entry `age` seconds:
/// non-finite `age` returns 1.0 (no shrink); otherwise `fade_start =
/// FEED_TTL_S - FEED_FADE_S` (5.0 s) and `f = ((age - fade_start) /
/// FEED_FADE_S).clamp(0.0, 1.0)`, returning
/// `1.0 - FEED_EXIT_SHRINK_FRAC * f`: full size through the first 5.0 s,
/// receding linearly to `1.0 - FEED_EXIT_SHRINK_FRAC` (0.92) across the final
/// [`FEED_FADE_S`] (1.0 s) fade-out tail, clamping at 0.92 for older ages
/// (and staying 1.0 for negative ages). Multiplied with the unchanged
/// [`feed_font_size`]`(age)` arrival pop when driving the pooled row's
/// `FontSize`, so fading rows also shrink slightly as they slide out and fade.
/// Always finite, bounded `[1.0 - FEED_EXIT_SHRINK_FRAC, 1.0]` (0.92..=1.0),
/// positive, non-increasing with `age`, deterministic. Pure.
pub fn feed_exit_shrink_scale(age: f32) -> f32 {
    if !age.is_finite() {
        return 1.0;
    }
    let fade_start = FEED_TTL_S - FEED_FADE_S;
    let f = ((age - fade_start) / FEED_FADE_S).clamp(0.0, 1.0);
    1.0 - FEED_EXIT_SHRINK_FRAC * f
}

/// Kill-feed row colour at `age` seconds old: the kind's hue from
/// [`feed_color`] with alpha from [`feed_fade_alpha`] at [`FEED_TTL_S`]
/// multiplied by [`feed_fade_in_alpha`] (a brief [`FEED_FADE_IN_S`] intro
/// fade-in plus the final [`FEED_FADE_S`] fade-out). Channels are preserved
/// exactly by age; only alpha animates. Pure.
pub fn feed_row_color(kind: FeedKind, age: f32) -> Color {
    let c = feed_color(kind).to_srgba();
    let alpha = feed_fade_alpha(age, FEED_TTL_S) * feed_fade_in_alpha(age);
    Color::srgba(c.red, c.green, c.blue, alpha)
}

/// Font size (px) for a kill-feed row at `age` seconds old: non-finite age
/// returns [`FEED_BASE_FONT_PX`] (14 px); otherwise
/// `t = (1.0 - age / FEED_POP_S).clamp(0.0, 1.0)` and the size is
/// `FEED_BASE_FONT_PX * (1.0 + FEED_POP_SCALE_AMP * t)` - peak 16.8 px right
/// as the entry arrives, decaying linearly to 14 px over [`FEED_POP_S`] and
/// resting there afterwards (negative age clamps to the peak). Bounded
/// `14.0..=16.8`, finite and deterministic. Pure. Legacy linear curve kept
/// for compatibility and tests; runtime `update_hud` uses
/// [`feed_font_size_eased`].
#[allow(dead_code)] // legacy linear kill-feed pop curve kept for compatibility and tests; runtime uses feed_font_size_eased
pub fn feed_font_size(age: f32) -> f32 {
    if !age.is_finite() {
        return FEED_BASE_FONT_PX;
    }
    let t = (1.0 - age / FEED_POP_S).clamp(0.0, 1.0);
    FEED_BASE_FONT_PX * (1.0 + FEED_POP_SCALE_AMP * t)
}

/// Eased runtime font size (px) for a kill-feed row at `age` seconds old:
/// identical guards to [`feed_font_size`] (non-finite age returns
/// [`FEED_BASE_FONT_PX`], 14 px); otherwise
/// `t = (1.0 - age / FEED_POP_S).clamp(0.0, 1.0)` and the quadratic ease
/// `s = t * t`, returning
/// `FEED_BASE_FONT_PX * (1.0 + FEED_POP_SCALE_AMP * s)`. Shares the exact
/// 16.8 px arrival peak (`age <= 0`, negative ages clamp to the peak) and
/// 14 px settled value (`age >= FEED_POP_S`) with the legacy linear curve
/// [`feed_font_size`], but settles faster right as the row arrives, stays
/// strictly inside the legacy curve between the endpoints, and eases out
/// with zero slope at the end of the pop window (e.g. 14.7 px at half the
/// window, 15.575 px at a quarter, 14.175 px at three quarters). Bounded
/// `14.0..=16.8`, finite, non-increasing with `age`, deterministic. Pure.
pub fn feed_font_size_eased(age: f32) -> f32 {
    if !age.is_finite() {
        return FEED_BASE_FONT_PX;
    }
    let t = (1.0 - age / FEED_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    FEED_BASE_FONT_PX * (1.0 + FEED_POP_SCALE_AMP * s)
}

/// Colour for the big ammo counter (pure, unit-tested).
///
/// - `reloading`: warm amber [`AMMO_RELOAD_COLOR`], regardless of the other
///   flags or `t`.
/// - `low_ammo && alive` (and not reloading): the "reload soon" cue, a
///   smooth per-channel sRGB pulse between deep red [`AMMO_LOW_COLOR`] and
///   brighter warning red [`AMMO_LOW_PULSE_COLOR`]. The blend factor is
///   `s = 0.5 + 0.5 * sin(t * AMMO_PULSE_RAD_PER_S)`, applied per channel as
///   `low + (pulse - low) * s`: at `t = 0`, `s = 0.5` so the counter starts
///   at the channel midpoint, at `sin = 1` it reaches the bright peak and at
///   `sin = -1` it returns to the deep red base. A non-finite `t` (`NaN` or
///   an infinity) is treated as `0.0`, so the pulse rests safely at the
///   midpoint instead of freezing on a NaN colour.
/// - otherwise: [`Color::WHITE`], the normal counter colour.
pub fn ammo_color(reloading: bool, low_ammo: bool, alive: bool, t: f32) -> Color {
    if reloading {
        AMMO_RELOAD_COLOR
    } else if low_ammo && alive {
        let t = if t.is_finite() { t } else { 0.0 };
        let s = 0.5 + 0.5 * (t * AMMO_PULSE_RAD_PER_S).sin();
        let lo = AMMO_LOW_COLOR.to_srgba();
        let hi = AMMO_LOW_PULSE_COLOR.to_srgba();
        Color::srgb(
            lo.red + (hi.red - lo.red) * s,
            lo.green + (hi.green - lo.green) * s,
            lo.blue + (hi.blue - lo.blue) * s,
        )
    } else {
        Color::WHITE
    }
}

/// Resting colour of the bottom-right ammo subline (`/ 30 MAG | RIFLE |
/// R: RELOAD` / `RELOADING 1.2s`), matching its original spawn colour.
pub const AMMO_SUB_COLOR: Color = Color::srgb(0.8, 0.85, 0.9);
/// sRGB trough colour of the bottom-right ammo subline while the floor-loot
/// interact prompt is showing: a cool pale blue-white.
pub const INTERACT_PROMPT_BASE_RGB: [f32; 3] = [0.78, 0.90, 1.0];
/// sRGB crest colour of the bottom-right ammo subline while the floor-loot
/// interact prompt is showing: a warm pale gold, so the prompt line breathes
/// invitingly as it cycles up from the cool trough.
pub const INTERACT_PROMPT_CREST_RGB: [f32; 3] = [1.0, 0.93, 0.62];
/// Angular rate (radians per second) of the interact-prompt subline colour
/// pulse (~1.57 s per full cycle at 4.0 rad/s).
pub const INTERACT_PROMPT_PULSE_RAD_PER_S: f32 = 4.0;

/// Colour of the bottom-right ammo subline, synced with the ammo counter
/// state: amber [`AMMO_RELOAD_COLOR`] while `reloading` (wins over the low
/// pulse); otherwise, when `low_ammo && alive`, a per-channel sRGB pulse
/// between [`AMMO_LOW_COLOR`] and [`AMMO_LOW_PULSE_COLOR`] with
/// `s = 0.5 + 0.5 * sin(t * AMMO_PULSE_RAD_PER_S)` (non-finite `t` treated
/// as 0.0 -> midpoint, same phase/rate as [`ammo_color`]); otherwise the
/// resting cool grey-blue [`AMMO_SUB_COLOR`] (including dead players).
/// Always opaque, finite and deterministic. Pure.
pub fn ammo_sub_color(reloading: bool, low_ammo: bool, alive: bool, t: f32) -> Color {
    if reloading {
        AMMO_RELOAD_COLOR
    } else if low_ammo && alive {
        let tt = if t.is_finite() { t } else { 0.0 };
        let s = 0.5 + 0.5 * (tt * AMMO_PULSE_RAD_PER_S).sin();
        let lo = AMMO_LOW_COLOR.to_srgba();
        let hi = AMMO_LOW_PULSE_COLOR.to_srgba();
        Color::srgb(
            lo.red + (hi.red - lo.red) * s,
            lo.green + (hi.green - lo.green) * s,
            lo.blue + (hi.blue - lo.blue) * s,
        )
    } else {
        AMMO_SUB_COLOR
    }
}

/// Resting steel-blue colour of the bottom-right weapon slot strip
/// ([`WeaponSlotsText`]), matching its spawn colour (alpha 0.92). Also
/// used while dead or when not reloading/low on ammo.
pub const WEAPON_SLOTS_COLOR: Color = Color::srgba(0.82, 0.88, 0.96, 0.92);

/// Colour of the bottom-right weapon slot strip, synced with the ammo
/// counter state: amber [`AMMO_RELOAD_COLOR`] while `reloading` (wins over
/// the low pulse); otherwise, when `low_ammo && alive`, the same
/// per-channel sRGB pulse between [`AMMO_LOW_COLOR`] and
/// [`AMMO_LOW_PULSE_COLOR`] at [`AMMO_PULSE_RAD_PER_S`] as
/// [`ammo_sub_color`] (non-finite `t` -> midpoint); otherwise the resting
/// steel-blue [`WEAPON_SLOTS_COLOR`] (alpha 0.92, including dead players).
/// Loaded and pulse branches delegate to [`ammo_sub_color`] so all three
/// bottom-right readouts share one palette/phase. Always finite and
/// deterministic. Pure.
pub fn weapon_slots_color(reloading: bool, low_ammo: bool, alive: bool, t: f32) -> Color {
    if reloading || (low_ammo && alive) {
        ammo_sub_color(reloading, low_ammo, alive, t)
    } else {
        WEAPON_SLOTS_COLOR
    }
}

/// Low-ammo pulse colour for the big ammo counter at time `t` seconds for
/// `weapon_id`: delegates exactly to [`ammo_color`] when
/// `low_ammo_pulse_rate_scale(weapon_id) == 1.0`; otherwise identical
/// branches (amber while reloading, resting white otherwise) with the low
/// pulse per-channel sRGB lerp from [`AMMO_LOW_COLOR`] to
/// [`AMMO_LOW_PULSE_COLOR`] at
/// `s = 0.5 + 0.5 * sin(t * low_ammo_pulse_rate_for(weapon_id))`
/// (non-finite `t` -> midpoint). Pure.
pub fn ammo_color_for(
    reloading: bool,
    low_ammo: bool,
    alive: bool,
    t: f32,
    weapon_id: &str,
) -> Color {
    if low_ammo_pulse_rate_scale(weapon_id) == 1.0 {
        return ammo_color(reloading, low_ammo, alive, t);
    }
    if reloading {
        AMMO_RELOAD_COLOR
    } else if low_ammo && alive {
        let tt = if t.is_finite() { t } else { 0.0 };
        let s = 0.5 + 0.5 * (tt * low_ammo_pulse_rate_for(weapon_id)).sin();
        let lo = AMMO_LOW_COLOR.to_srgba();
        let hi = AMMO_LOW_PULSE_COLOR.to_srgba();
        Color::srgb(
            lo.red + (hi.red - lo.red) * s,
            lo.green + (hi.green - lo.green) * s,
            lo.blue + (hi.blue - lo.blue) * s,
        )
    } else {
        Color::WHITE
    }
}

/// Low-ammo pulse colour for the bottom-right ammo subline at time `t`
/// seconds for `weapon_id`: delegates exactly to [`ammo_sub_color`] when
/// `low_ammo_pulse_rate_scale(weapon_id) == 1.0`; otherwise identical
/// branches (amber while reloading, cool grey-blue otherwise) with the low
/// pulse per-channel sRGB lerp from [`AMMO_LOW_COLOR`] to
/// [`AMMO_LOW_PULSE_COLOR`] at
/// `s = 0.5 + 0.5 * sin(t * low_ammo_pulse_rate_for(weapon_id))`
/// (non-finite `t` -> midpoint). Pure.
pub fn ammo_sub_color_for(
    reloading: bool,
    low_ammo: bool,
    alive: bool,
    t: f32,
    weapon_id: &str,
) -> Color {
    if low_ammo_pulse_rate_scale(weapon_id) == 1.0 {
        return ammo_sub_color(reloading, low_ammo, alive, t);
    }
    if reloading {
        AMMO_RELOAD_COLOR
    } else if low_ammo && alive {
        let tt = if t.is_finite() { t } else { 0.0 };
        let s = 0.5 + 0.5 * (tt * low_ammo_pulse_rate_for(weapon_id)).sin();
        let lo = AMMO_LOW_COLOR.to_srgba();
        let hi = AMMO_LOW_PULSE_COLOR.to_srgba();
        Color::srgb(
            lo.red + (hi.red - lo.red) * s,
            lo.green + (hi.green - lo.green) * s,
            lo.blue + (hi.blue - lo.blue) * s,
        )
    } else {
        AMMO_SUB_COLOR
    }
}

/// sRGB colour of the bottom-right ammo subline while the floor-loot
/// interact prompt is showing, at time `t` seconds: non-finite `t` returns
/// the trough colour [`INTERACT_PROMPT_BASE_RGB`]; otherwise
/// `s = 0.5 + 0.5 * sin(t * INTERACT_PROMPT_PULSE_RAD_PER_S)` and each sRGB
/// channel interpolates linearly from base (s = 0, trough) to crest (s = 1,
/// crest), so the prompt line breathes gently between cool pale blue-white
/// and warm pale gold with t = 0 at the midpoint (0.89, 0.915, 0.81). Always
/// opaque, finite, each channel bounded between base and crest, periodic with
/// `TAU / INTERACT_PROMPT_PULSE_RAD_PER_S`, deterministic. Pure.
pub fn interact_prompt_color(t: f32) -> Color {
    if !t.is_finite() {
        return Color::srgb(
            INTERACT_PROMPT_BASE_RGB[0],
            INTERACT_PROMPT_BASE_RGB[1],
            INTERACT_PROMPT_BASE_RGB[2],
        );
    }
    let s = 0.5 + 0.5 * (t * INTERACT_PROMPT_PULSE_RAD_PER_S).sin();
    Color::srgb(
        INTERACT_PROMPT_BASE_RGB[0]
            + (INTERACT_PROMPT_CREST_RGB[0] - INTERACT_PROMPT_BASE_RGB[0]) * s,
        INTERACT_PROMPT_BASE_RGB[1]
            + (INTERACT_PROMPT_CREST_RGB[1] - INTERACT_PROMPT_BASE_RGB[1]) * s,
        INTERACT_PROMPT_BASE_RGB[2]
            + (INTERACT_PROMPT_CREST_RGB[2] - INTERACT_PROMPT_BASE_RGB[2]) * s,
    )
}

/// Colour of the bottom-right weapon slot strip for `weapon_id`: delegates
/// exactly to [`weapon_slots_color`] when `low_ammo_pulse_rate_scale(weapon_id)
/// == 1.0`; otherwise amber [`AMMO_RELOAD_COLOR`] while reloading (wins over
/// the low pulse), the per-weapon-rate [`ammo_sub_color_for`] pulse when
/// `low_ammo && alive`, else the resting steel-blue [`WEAPON_SLOTS_COLOR`]
/// (alpha 0.92, including dead players). Always finite and deterministic. Pure.
pub fn weapon_slots_color_for(
    reloading: bool,
    low_ammo: bool,
    alive: bool,
    t: f32,
    weapon_id: &str,
) -> Color {
    if low_ammo_pulse_rate_scale(weapon_id) == 1.0 {
        return weapon_slots_color(reloading, low_ammo, alive, t);
    }
    if reloading || (low_ammo && alive) {
        ammo_sub_color_for(reloading, low_ammo, alive, t, weapon_id)
    } else {
        WEAPON_SLOTS_COLOR
    }
}

/// Shield fill colour for the HUD bar:
/// - a fresh shield-hit flash (`shield_flash > SHIELD_FLASH_TINT_MIN`,
///   non-finite treated as 0.0) wins with [`SHIELD_FLASH_COLOR`];
/// - otherwise, when the shield fraction is low (`0.0 < f <=
///   SHIELD_LOW_FRAC`, non-finite fraction treated as full 1.0, finite
///   clamped to 0..=1), pulse per sRGB channel between
///   [`SHIELD_LOW_COLOR`] and [`SHIELD_LOW_PULSE_COLOR`] with
///   `s = 0.5 + 0.5 * sin(t * SHIELD_PULSE_RAD_PER_S)` (non-finite `t`
///   treated as 0.0, so it starts at the midpoint);
/// - otherwise the normal [`SHIELD_COLOR`] (including empty shield 0.0).
///
/// Always returns fully opaque, finite colour.
pub fn shield_fill_color(shield_frac: f32, shield_flash: f32, t: f32) -> Color {
    let flash = if shield_flash.is_finite() {
        shield_flash.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if flash > SHIELD_FLASH_TINT_MIN {
        return SHIELD_FLASH_COLOR;
    }
    let f = if shield_frac.is_finite() {
        shield_frac.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if f <= 0.0 || f > SHIELD_LOW_FRAC {
        return SHIELD_COLOR;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * SHIELD_PULSE_RAD_PER_S).sin();
    let lo = SHIELD_LOW_COLOR.to_srgba();
    let hi = SHIELD_LOW_PULSE_COLOR.to_srgba();
    Color::srgba(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
        1.0,
    )
}

/// Breathing sRGB colour of a fresh shield-hit flash at time `t` seconds:
/// non-finite `t` returns [`SHIELD_FLASH_COLOR`] exactly (base fallback, s =
/// 0); otherwise `s = 0.5 + 0.5 * sin(t * SHIELD_FLASH_PULSE_RAD_PER_S)` (0
/// at the trough, 1 at the crest) and each sRGB channel is lerped
/// `base + (crest - base) * s` from [`SHIELD_FLASH_COLOR`] (trough) toward
/// [`SHIELD_FLASH_PULSE_COLOR`] (icy crest). Always opaque, finite, each
/// channel bounded between base and crest, periodic with `TAU /
/// SHIELD_FLASH_PULSE_RAD_PER_S` (~0.63 s), deterministic. Pure.
pub fn shield_flash_tint_at(t: f32) -> Color {
    let lo = SHIELD_FLASH_COLOR.to_srgba();
    let hi = SHIELD_FLASH_PULSE_COLOR.to_srgba();
    let s = if t.is_finite() {
        0.5 + 0.5 * (t * SHIELD_FLASH_PULSE_RAD_PER_S).sin()
    } else {
        0.0
    };
    Color::srgba(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
        1.0,
    )
}

/// Shield fill colour with a breathing fresh-hit flash: normalizes
/// `shield_flash` exactly like [`shield_fill_color`] (non-finite -> 0.0,
/// clamp 0..=1); while it exceeds `SHIELD_FLASH_TINT_MIN` returns
/// [`shield_flash_tint_at`]`(t)` (the pulsing flash colour), otherwise
/// delegates to the unchanged [`shield_fill_color`]`(shield_frac, flash,
/// t)` so the low-shield breathing pulse and normal colour are preserved
/// exactly. Always opaque, finite, deterministic. Pure.
pub fn shield_fill_color_at(shield_frac: f32, shield_flash: f32, t: f32) -> Color {
    let flash = if shield_flash.is_finite() {
        shield_flash.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if flash > SHIELD_FLASH_TINT_MIN {
        return shield_flash_tint_at(t);
    }
    shield_fill_color(shield_frac, flash, t)
}

/// Health fill colour for the HUD bar:
/// - a fresh damage flash (`hp_flash > HEALTH_FLASH_TINT_MIN`, non-finite
///   treated as 0.0) wins with [`HEALTH_FLASH_COLOR`];
/// - empty health (`f <= 0.0`) uses [`HEALTH_LOW_COLOR`] (dead bar);
/// - low health (`0.0 < f < LOW_HP_FRAC`, non-finite fraction treated as
///   full 1.0, finite clamped to 0..=1) pulses per sRGB channel between
///   [`HEALTH_LOW_COLOR`] and [`HEALTH_LOW_PULSE_COLOR`] with
///   `s = 0.5 + 0.5 * sin(t * HEALTH_PULSE_RAD_PER_S)` (non-finite `t`
///   treated as 0.0, starting at the midpoint);
/// - otherwise the normal green [`HEALTH_NORMAL_COLOR`] (including at
///   exactly `LOW_HP_FRAC`).
///
/// Always returns fully opaque, finite colour.
pub fn health_fill_color(hp_frac: f32, hp_flash: f32, t: f32) -> Color {
    let flash = if hp_flash.is_finite() {
        hp_flash.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if flash > HEALTH_FLASH_TINT_MIN {
        return HEALTH_FLASH_COLOR;
    }
    let f = if hp_frac.is_finite() {
        hp_frac.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if f <= 0.0 {
        return HEALTH_LOW_COLOR;
    }
    if f >= LOW_HP_FRAC {
        return HEALTH_NORMAL_COLOR;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * HEALTH_PULSE_RAD_PER_S).sin();
    let lo = HEALTH_LOW_COLOR.to_srgba();
    let hi = HEALTH_LOW_PULSE_COLOR.to_srgba();
    Color::srgba(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
        1.0,
    )
}

/// Colour of the bottom-left health readout text, mirroring the health
/// bar fill's warning cues: an active health damage flash
/// (`hp_flash` finite and above [`HEALTH_FLASH_TINT_MIN`]) wins with
/// [`HEALTH_FLASH_COLOR`]; otherwise `hp_frac` non-finite is treated as
/// full (1.0) and finite clamps to `0.0..=1.0`; `0.0` gives
/// [`HEALTH_LOW_COLOR`]; `>= LOW_HP_FRAC` gives plain white
/// ([`Color::WHITE`], the resting spawn colour); `0 < hp_frac <
/// LOW_HP_FRAC` pulses per sRGB channel between [`HEALTH_LOW_COLOR`] and
/// [`HEALTH_LOW_PULSE_COLOR`] with `s = 0.5 + 0.5 * sin(t *
/// HEALTH_PULSE_RAD_PER_S)` (non-finite `t` treated as 0.0 -> midpoint).
/// Always opaque, finite and deterministic. Pure.
pub fn health_line_color(hp_frac: f32, hp_flash: f32, t: f32) -> Color {
    let flash = if hp_flash.is_finite() {
        hp_flash.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if flash > HEALTH_FLASH_TINT_MIN {
        return HEALTH_FLASH_COLOR;
    }
    let f = if hp_frac.is_finite() {
        hp_frac.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if f <= 0.0 {
        return HEALTH_LOW_COLOR;
    }
    if f >= LOW_HP_FRAC {
        return Color::WHITE;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * HEALTH_PULSE_RAD_PER_S).sin();
    let lo = HEALTH_LOW_COLOR.to_srgba();
    let hi = HEALTH_LOW_PULSE_COLOR.to_srgba();
    Color::srgb(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
    )
}

/// Breathing sRGB colour of a fresh health damage flash at time `t` seconds:
/// non-finite `t` returns [`HEALTH_FLASH_COLOR`] exactly (base fallback,
/// s = 0); otherwise `s = 0.5 + 0.5 * sin(t * HEALTH_FLASH_PULSE_RAD_PER_S)`
/// (0 at the trough, 1 at the crest) and each sRGB channel is lerped
/// `base + (crest - base) * s` from [`HEALTH_FLASH_COLOR`] (trough) toward
/// [`HEALTH_FLASH_PULSE_COLOR`] (warm crest). Always opaque, finite, each
/// channel bounded between base and crest, periodic with `TAU /
/// HEALTH_FLASH_PULSE_RAD_PER_S` (~0.63 s), deterministic. Pure.
pub fn health_flash_tint_at(t: f32) -> Color {
    let lo = HEALTH_FLASH_COLOR.to_srgba();
    let hi = HEALTH_FLASH_PULSE_COLOR.to_srgba();
    let s = if t.is_finite() {
        0.5 + 0.5 * (t * HEALTH_FLASH_PULSE_RAD_PER_S).sin()
    } else {
        0.0
    };
    Color::srgba(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
        1.0,
    )
}

/// Health bar fill colour with a breathing fresh-damage flash: normalizes
/// `hp_flash` exactly like [`health_fill_color`] (non-finite -> 0.0, clamp
/// 0..=1); while it exceeds `HEALTH_FLASH_TINT_MIN` returns
/// [`health_flash_tint_at`]`(t)` (the pulsing flash colour), otherwise
/// delegates to the unchanged [`health_fill_color`]`(hp_frac, flash, t)` so
/// the empty/low-HP pulse and normal green are preserved exactly. Always
/// opaque, finite, deterministic. Pure.
pub fn health_fill_color_at(hp_frac: f32, hp_flash: f32, t: f32) -> Color {
    let flash = if hp_flash.is_finite() {
        hp_flash.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if flash > HEALTH_FLASH_TINT_MIN {
        return health_flash_tint_at(t);
    }
    health_fill_color(hp_frac, flash, t)
}

/// Bottom-left health readout colour with a breathing fresh-damage flash:
/// normalizes `hp_flash` like [`health_line_color`]; while it exceeds
/// `HEALTH_FLASH_TINT_MIN` returns [`health_flash_tint_at`]`(t)` (pulsing in
/// sync with [`health_fill_color_at`]), otherwise delegates to the unchanged
/// [`health_line_color`]`(hp_frac, flash, t)` so dead/low-HP/white readout
/// colours are preserved exactly. Always opaque, finite, deterministic. Pure.
pub fn health_line_color_at(hp_frac: f32, hp_flash: f32, t: f32) -> Color {
    let flash = if hp_flash.is_finite() {
        hp_flash.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if flash > HEALTH_FLASH_TINT_MIN {
        return health_flash_tint_at(t);
    }
    health_line_color(hp_frac, flash, t)
}

/// Suffix appended to the ammo subline when the reload reminder should
/// show: only in a live match, while the local player is alive, when not
/// already reloading, and the magazine is low (`low_ammo`). Otherwise empty.
pub fn ammo_reload_hint(live: bool, reloading: bool, low_ammo: bool, alive: bool) -> &'static str {
    if live && alive && !reloading && low_ammo {
        " | R: RELOAD"
    } else {
        ""
    }
}

/// Single-line HUD weapon-slot strip for the owned weapons in slot order:
/// each slot is `{slot} {NAME} {ammo}` with a 1-based slot number, the
/// weapon name trimmed and upper-cased (falling back to the trimmed and
/// upper-cased weapon id when the name is blank), and the cached magazine
/// `ammo`; the slot whose `id` equals `current_id` is wrapped in square
/// brackets (`[1 RIFLE 30] 2 SMG 18`). The active-slot match is exact id
/// equality (no trimming or case folding of either side). Segments are
/// joined with two spaces; an empty `slots` slice yields an empty string.
/// Never contains newlines or carriage returns; deterministic. Pure.
pub fn weapon_slots_line(slots: &[(&str, &str, u32)], current_id: &str) -> String {
    let mut out = String::new();
    for (i, (id, name, ammo)) in slots.iter().enumerate() {
        if i > 0 {
            out.push_str("  ");
        }
        let trimmed_name = name.trim();
        let label = if trimmed_name.is_empty() {
            id.trim()
        } else {
            trimmed_name
        }
        .to_uppercase();
        let slot = i + 1;
        if *id == current_id {
            out.push_str(&format!("[{slot} {label} {ammo}]"));
        } else {
            out.push_str(&format!("{slot} {label} {ammo}"));
        }
    }
    out
}

/// Text of the bottom-right grapple status line.
/// - `rejected_timer > 0.0` (finite only; NaN/negative/infinity not rejected)
///   -> `GRAPPLE REJECTED`;
/// - `Attached` -> `GRAPPLE ATTACHED`;
/// - `Cooldown` -> `GRAPPLE CD {cd:.1}s` with non-finite/negative cd clamped
///   to 0.0;
/// - `Ready` -> `GRAPPLE READY {metres:.0}m` when `aim` is `Some` finite and
///   `eye` is finite (distance = |anchor - eye|, finite, rounded to whole
///   metres via `{:.0}`), else plain `GRAPPLE READY`.
///
/// Pure and deterministic; always single-line printable ASCII.
pub fn grapple_hud_line(
    phase: GrapplePhase,
    rejected_timer: f32,
    cooldown_timer: f32,
    aim: Option<Vec3>,
    eye: Vec3,
) -> String {
    if rejected_timer.is_finite() && rejected_timer > 0.0 {
        return "GRAPPLE REJECTED".to_string();
    }
    match phase {
        GrapplePhase::Attached => "GRAPPLE ATTACHED".to_string(),
        GrapplePhase::Cooldown => {
            let cd = if cooldown_timer.is_finite() {
                cooldown_timer.max(0.0)
            } else {
                0.0
            };
            format!("GRAPPLE CD {cd:.1}s")
        }
        GrapplePhase::Ready => match aim {
            Some(a) if a.is_finite() && eye.is_finite() => {
                let d = a.distance(eye);
                if d.is_finite() {
                    format!("GRAPPLE READY {d:.0}m")
                } else {
                    "GRAPPLE READY".to_string()
                }
            }
            _ => "GRAPPLE READY".to_string(),
        },
    }
}

/// Colour of the bottom-right grapple status line while ready (gold, the
/// original spawn colour).
pub const GRAPPLE_READY_COLOR: Color = Color::srgb(1.0, 0.8, 0.4);
/// Colour of the bottom-right grapple status line while attached (cyan,
/// matching the attached-anchor world marker).
pub const GRAPPLE_ATTACHED_COLOR: Color = Color::srgb(0.55, 0.9, 1.0);
/// Colour of the bottom-right grapple status line while on cooldown (dim
/// slate).
pub const GRAPPLE_COOLDOWN_COLOR: Color = Color::srgb(0.62, 0.68, 0.76);
/// Deep red-orange trough of the pulsing rejection warning on the bottom-right
/// grapple status line.
pub const GRAPPLE_REJECT_COLOR: Color = Color::srgb(1.0, 0.32, 0.24);
/// Bright red-orange crest of the pulsing rejection warning on the
/// bottom-right grapple status line.
pub const GRAPPLE_REJECT_PULSE_COLOR: Color = Color::srgb(1.0, 0.56, 0.42);
/// Angular rate (rad/s) of the rejection warning pulse on the bottom-right
/// grapple status line.
pub const GRAPPLE_REJECT_PULSE_RAD_PER_S: f32 = 9.0;
/// Bright warm-gold crest of the gentle breathing pulse on the grapple
/// status line while ready, interpolated from [`GRAPPLE_READY_COLOR`]
/// (trough) by [`grapple_ready_pulse_color`].
pub const GRAPPLE_READY_PULSE_COLOR: Color = Color::srgb(1.0, 0.9, 0.62);
/// Angular rate (radians per second) of the grapple-ready breathing pulse on
/// the bottom-right status line.
pub const GRAPPLE_READY_PULSE_RAD_PER_S: f32 = 3.0;

/// Colour of the bottom-right grapple status line: while a rejection is
/// active (`rejected_timer` finite and positive) pulses per sRGB channel
/// between [`GRAPPLE_REJECT_COLOR`] and [`GRAPPLE_REJECT_PULSE_COLOR`] with
/// `s = 0.5 + 0.5 * sin(t * GRAPPLE_REJECT_PULSE_RAD_PER_S)` (non-finite
/// `t` treated as 0.0 -> midpoint; matches `grapple_hud_line`'s rejection
/// rule). Otherwise `Attached` -> [`GRAPPLE_ATTACHED_COLOR`], `Cooldown` ->
/// [`GRAPPLE_COOLDOWN_COLOR`], `Ready` -> [`GRAPPLE_READY_COLOR`]. Always
/// opaque, finite and deterministic. Pure.
///
/// This is the flat state palette; the live HUD paints the status line with
/// [`grapple_line_color_at`], which layers the gentle ready breathing pulse
/// from [`grapple_ready_pulse_color`] on top of the `Ready` branch while
/// delegating to this function exactly for rejections, attached and cooldown.
pub fn grapple_line_color(phase: GrapplePhase, rejected_timer: f32, t: f32) -> Color {
    if rejected_timer.is_finite() && rejected_timer > 0.0 {
        let tt = if t.is_finite() { t } else { 0.0 };
        let s = 0.5 + 0.5 * (tt * GRAPPLE_REJECT_PULSE_RAD_PER_S).sin();
        let lo = GRAPPLE_REJECT_COLOR.to_srgba();
        let hi = GRAPPLE_REJECT_PULSE_COLOR.to_srgba();
        return Color::srgb(
            lo.red + (hi.red - lo.red) * s,
            lo.green + (hi.green - lo.green) * s,
            lo.blue + (hi.blue - lo.blue) * s,
        );
    }
    match phase {
        GrapplePhase::Attached => GRAPPLE_ATTACHED_COLOR,
        GrapplePhase::Cooldown => GRAPPLE_COOLDOWN_COLOR,
        GrapplePhase::Ready => GRAPPLE_READY_COLOR,
    }
}

/// sRGB colour of the grapple status line while ready at time `t` seconds: a
/// gentle sine breath with `s = 0.5 + 0.5 * sin(t * GRAPPLE_READY_PULSE_RAD_PER_S)`
/// interpolating each channel from [`GRAPPLE_READY_COLOR`] (s = 0, trough)
/// toward [`GRAPPLE_READY_PULSE_COLOR`] (s = 1, crest). Non-finite `t`
/// returns [`GRAPPLE_READY_COLOR`]. Always opaque, finite, every channel
/// bounded between base and crest, periodic with
/// `TAU / GRAPPLE_READY_PULSE_RAD_PER_S`, deterministic. Pure.
pub fn grapple_ready_pulse_color(t: f32) -> Color {
    if !t.is_finite() {
        return GRAPPLE_READY_COLOR;
    }
    let s = 0.5 + 0.5 * (t * GRAPPLE_READY_PULSE_RAD_PER_S).sin();
    let lo = GRAPPLE_READY_COLOR.to_srgba();
    let hi = GRAPPLE_READY_PULSE_COLOR.to_srgba();
    Color::srgb(
        lo.red + (hi.red - lo.red) * s,
        lo.green + (hi.green - lo.green) * s,
        lo.blue + (hi.blue - lo.blue) * s,
    )
}

/// Colour of the bottom-right grapple status line for the live HUD: when a
/// rejection is active (`rejected_timer` finite and positive) or the phase
/// is not `Ready`, delegates exactly to [`grapple_line_color`]`(phase,
/// rejected_timer, t)` (rejection pulse, attached cyan and cooldown slate
/// unchanged); otherwise (Ready, no active rejection) returns
/// [`grapple_ready_pulse_color`]`(t)` so the ready line breathes gold.
/// Always opaque, finite and deterministic. Pure.
pub fn grapple_line_color_at(phase: GrapplePhase, rejected_timer: f32, t: f32) -> Color {
    if (rejected_timer.is_finite() && rejected_timer > 0.0) || phase != GrapplePhase::Ready {
        return grapple_line_color(phase, rejected_timer, t);
    }
    grapple_ready_pulse_color(t)
}

/// Kill-feed line for a local floor-loot pickup.
///
/// `notice` is `LocalPlayer.pickup_notice` (bumped once per accepted local
/// pickup) and `last_seen` is the counter already reflected in the feed:
/// returns `None` when unchanged or when `name` is empty, else
/// `Some((notice, "Picked up {name}"))`. Default `0 == 0` on the first frame
/// so startup never pushes an entry. Pure.
pub fn pickup_feed_line(notice: u32, last_seen: u32, name: &str) -> Option<(u32, String)> {
    if notice == last_seen || name.is_empty() {
        None
    } else {
        Some((notice, format!("Picked up {name}")))
    }
}

/// Gold own-kill feed line: `You > {WEAPON} > kill confirmed` with the
/// equipped weapon name trimmed and uppercased when non-empty; empty or
/// whitespace-only names fall back to the historical `You > kill confirmed`.
/// Pure, single-line printable text.
pub fn own_kill_feed_line(weapon_name: &str) -> String {
    let name = weapon_name.trim();
    if name.is_empty() {
        "You > kill confirmed".to_string()
    } else {
        format!("You > {} > kill confirmed", name.to_uppercase())
    }
}

/// How the local kill count changed since the HUD last observed it.
/// `Resync` marks a downward jump (a `MatchStart` reset of `local.kills` to
/// zero), which updates the tracked counter silently; `Kill` marks an
/// increase, which updates the counter and pushes the own-kill feed line
/// naming the equipped weapon via [`own_kill_feed_line`] (plain `You > kill
/// confirmed` fallback for an empty or whitespace-only weapon name).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillsDelta {
    None,
    Resync,
    Kill,
}

/// Classifies `cur` against the previously observed kill count `prev`.
/// Pure; `Resync` on decreases so a match reset never emits a feed line and
/// never leaves the tracked counter stale above the new match's kills.
pub fn kills_delta(prev: u32, cur: u32) -> KillsDelta {
    if cur < prev {
        KillsDelta::Resync
    } else if cur > prev {
        KillsDelta::Kill
    } else {
        KillsDelta::None
    }
}

fn feed_push(feed: &mut VecDeque<(FeedKind, String, f32)>, kind: FeedKind, msg: String) {
    feed.push_front((kind, msg, 0.0));
    while feed.len() > FEED_MAX {
        feed.pop_back();
    }
}

#[derive(Component)]
struct HealthText;
#[derive(Component)]
struct AmmoText;
#[derive(Component)]
struct AmmoSubText;
/// Bottom-right owned-weapon slot strip (`[1 RIFLE 30]  2 SMG 18`).
#[derive(Component)]
struct WeaponSlotsText;
/// One of the four centre crosshair ticks. `vertical` picks a tall thin
/// bar (top/bottom), `positive` picks the +side of the axis.
#[derive(Component)]
struct CrosshairTick {
    vertical: bool,
    positive: bool,
}
/// Root of the single pooled reload progress bar under the crosshair
/// (toggled by `update_reload_bar`; excluded from `HudTextRow`).
#[derive(Component)]
struct ReloadBarRoot;
/// Fill node child of [`ReloadBarRoot`]; `update_reload_bar` sets its
/// `width` to `progress * 100%` and its background colour to
/// [`reload_bar_fill_color`]`(progress)`.
#[derive(Component)]
struct ReloadBarFill;
#[derive(Component)]
struct HitmarkerText;
#[derive(Component)]
struct HitSubText;
#[derive(Component)]
struct GrappleText;
#[derive(Component)]
struct DebugText;
#[derive(Component)]
struct DeathText;
#[derive(Component)]
struct HelpText;
/// Marker on the single pooled root label that tells the player to left
/// click to recapture the mouse after Esc unlocked the cursor mid-match.
/// Driven by `update_resume_hint` (not part of `HudTextRow`).
#[derive(Component)]
struct ResumeHint;
#[derive(Component)]
struct TokenText;
#[derive(Component)]
struct CompassText;
#[derive(Component)]
struct StatusText;
#[derive(Component)]
struct CountdownText;
/// Single pooled zone shrink warning banner label (upper-centre). Excluded
/// from `HudTextRow` and driven separately every frame so it can fade via
/// `TextColor` while hidden outside its timer window and behind menus.
#[derive(Component)]
struct ZoneBannerText;
/// Single pooled weapon equip toast label (bottom-centre). Excluded from
/// `HudTextRow` and driven separately every frame so it can fade via
/// `TextColor` while hidden outside its timer window and behind menus.
#[derive(Component)]
struct EquipToastText;
/// Single pooled match-start "FIGHT!" banner label (centre, over the old
/// countdown spot). Excluded from `HudTextRow` and driven separately every
/// frame so it can fade via `TextColor` while hidden outside its timer
/// window and behind menus.
#[derive(Component)]
struct FightBannerText;
/// One of the [`FEED_MAX`] pooled kill-feed row nodes. The payload is the
/// fixed row index (`0..FEED_MAX`), matching the newest-first position in
/// `HudState.feed`. Excluded from `HudTextRow` and driven separately every
/// frame so each row can carry its own colour.
#[derive(Component)]
pub struct FeedRow(pub usize);
/// Text node inside the Tab-held scoreboard overlay panel. Excluded from
/// `HudTextRow` so the row loop never rewrites its text or visibility.
#[derive(Component)]
struct ScoreboardText;
/// Marker on the Tab-held scoreboard overlay panel (a `HudPanel`).
#[derive(Component)]
struct ScoreboardPanel;
/// Fill bars + vignette pieces (single &mut Node/BackgroundColor query).
#[derive(Component)]
struct UiFill;

/// Marker on the bottom-left/right HUD panel containers (bars + their
/// numeric texts). Hidden while a menu screen is open.
#[derive(Component)]
struct HudPanel;
/// One of the [`NAMEPLATE_SLOTS`] pooled remote-player nameplate labels.
/// The payload is the fixed pool slot index (`0..NAMEPLATE_SLOTS`).
#[derive(Component)]
struct NameplateSlot(usize);
#[derive(Component)]
struct HpFill;
#[derive(Component)]
struct GhostFill;
#[derive(Component)]
struct ShieldFill;
/// Decaying ghost trail behind `ShieldFill` (mirrors `GhostFill`).
#[derive(Component)]
struct ShieldGhostFill;
#[derive(Component)]
struct ReloadFill;
#[derive(Component)]
struct VignettePiece;

/// One HUD text row (marker Options select the element). A struct
/// QueryData instead of a 17-tuple (Bevy tuple impls stop at 16).
#[derive(bevy::ecs::query::QueryData)]
#[query_data(mutable)]
struct HudTextRow<'w> {
    text: &'w mut Text,
    color: Option<&'w mut TextColor>,
    font: Option<&'w mut TextFont>,
    health: Option<&'w HealthText>,
    ammo: Option<&'w AmmoText>,
    ammo_sub: Option<&'w AmmoSubText>,
    weapon_slots: Option<&'w WeaponSlotsText>,
    hit: Option<&'w HitmarkerText>,
    hit_sub: Option<&'w HitSubText>,
    grapple: Option<&'w GrappleText>,
    debug_: Option<&'w DebugText>,
    death: Option<&'w DeathText>,
    help: Option<&'w HelpText>,
    token: Option<&'w TokenText>,
    compass: Option<&'w CompassText>,
    status: Option<&'w StatusText>,
    countdown: Option<&'w CountdownText>,
    vis: Option<&'w mut Visibility>,
    tr: Option<&'w mut UiTransform>,
}

/// The four crosshair ticks: one query rewrite of node offsets + tint.
#[derive(bevy::ecs::query::QueryData)]
#[query_data(mutable)]
struct CrosshairTickRow<'w> {
    node: &'w mut Node,
    bg: &'w mut BackgroundColor,
    tick: &'w CrosshairTick,
    vis: &'w mut Visibility,
}

pub fn install(app: &mut App) {
    app.init_resource::<HudState>()
        .add_systems(Startup, spawn_hud)
        .add_systems(
            Update,
            (
                update_hud,
                update_nameplates.after(update_hud),
                update_resume_hint.after(update_hud),
                update_reload_bar.after(update_hud),
            ),
        );
}

fn text_node(
    commands: &mut Commands,
    label: &str,
    node: Node,
    font_size: f32,
    color: Color,
) -> Entity {
    commands
        .spawn((
            Text::new(label.to_string()),
            node,
            TextFont {
                font_size: FontSize::Px(font_size),
                ..default()
            },
            TextColor(color),
            // Explicit component so update_hud's row query always finds
            // a Visibility to drive (menu gate + per-row show logic).
            Visibility::Visible,
            Name::new(label.to_string()),
        ))
        .id()
}

fn child_text(
    commands: &mut Commands,
    parent: Entity,
    label: &str,
    font_size: f32,
    color: Color,
) -> Entity {
    commands
        .spawn((
            Text::new(label.to_string()),
            TextFont {
                font_size: FontSize::Px(font_size),
                ..default()
            },
            TextColor(color),
            ChildOf(parent),
            Name::new(label.to_string()),
        ))
        .id()
}

fn abs(left: Val, top: Val, right: Val, bottom: Val) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left,
        top,
        right,
        bottom,
        ..default()
    }
}

fn track(commands: &mut Commands, parent: Entity, width: f32, height: f32, name: &str) -> Entity {
    commands
        .spawn((
            Node {
                width: Val::Px(width),
                height: Val::Px(height),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.85)),
            ChildOf(parent),
            Name::new(name.to_string()),
        ))
        .id()
}

fn fill_node(commands: &mut Commands, parent: Entity, color: Color, name: &str) -> Entity {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(0.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(color),
            UiFill,
            ChildOf(parent),
            Name::new(name.to_string()),
        ))
        .id()
}

fn spawn_hud(mut commands: Commands) {
    // Low-HP / damage-flash vignette frame (4 edge pieces, HUD-side UI
    // only — no render.rs post work). Alpha 0 while healthy.
    let frame = [
        (
            abs(Val::Px(0.0), Val::Px(0.0), Val::Px(0.0), Val::Auto),
            Val::Px(44.0),
            Val::Percent(100.0),
        ),
        (
            abs(Val::Px(0.0), Val::Auto, Val::Px(0.0), Val::Px(0.0)),
            Val::Px(44.0),
            Val::Percent(100.0),
        ),
        (
            abs(Val::Px(0.0), Val::Px(0.0), Val::Auto, Val::Px(0.0)),
            Val::Percent(100.0),
            Val::Px(44.0),
        ),
        (
            abs(Val::Auto, Val::Px(0.0), Val::Px(0.0), Val::Px(0.0)),
            Val::Percent(100.0),
            Val::Px(44.0),
        ),
    ];
    for (mut node, w, h) in frame {
        node.width = w;
        node.height = h;
        if h == Val::Percent(100.0) {
            node.bottom = Val::Auto;
        }
        if w == Val::Percent(100.0) {
            node.right = Val::Auto;
        }
        commands.spawn((
            node,
            BackgroundColor(Color::srgba(
                VIGNETTE_RED_RGB[0],
                VIGNETTE_RED_RGB[1],
                VIGNETTE_RED_RGB[2],
                0.0,
            )),
            UiFill,
            VignettePiece,
            Name::new("HudVignette"),
        ));
    }

    // Bottom-left: HP/shield bar tracks + numeric line.
    let bl = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(16.0),
                bottom: Val::Px(16.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            },
            Visibility::Inherited,
            HudPanel,
            Name::new("HudBottomLeft"),
        ))
        .id();
    let hp_track = track(&mut commands, bl, 240.0, 18.0, "HpTrack");
    let g = fill_node(
        &mut commands,
        hp_track,
        Color::srgb(0.96, 0.55, 0.32),
        "GhostFill",
    );
    commands.entity(g).insert(GhostFill);
    let h = fill_node(
        &mut commands,
        hp_track,
        Color::srgb(0.25, 0.85, 0.35),
        "HpFill",
    );
    commands.entity(h).insert(HpFill);
    let sh_track = track(&mut commands, bl, 240.0, 10.0, "ShieldTrack");
    // Spawn the ghost before the real fill so it layers behind it (same
    // order as GhostFill -> HpFill), pale cyan/white so it reads as a
    // fading remainder against the blue fill.
    let sg = fill_node(
        &mut commands,
        sh_track,
        SHIELD_GHOST_COLOR,
        "ShieldGhostFill",
    );
    commands.entity(sg).insert(ShieldGhostFill);
    let s = fill_node(&mut commands, sh_track, SHIELD_COLOR, "ShieldFill");
    commands.entity(s).insert(ShieldFill);
    let e = child_text(&mut commands, bl, "HP --", 16.0, Color::WHITE);
    commands.entity(e).insert(HealthText);

    // Bottom-right: big ammo counter + subline + reload bar.
    let br = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(16.0),
                bottom: Val::Px(16.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: Val::Px(4.0),
                ..default()
            },
            Visibility::Inherited,
            HudPanel,
            Name::new("HudBottomRight"),
        ))
        .id();
    let e = child_text(&mut commands, br, "--", AMMO_BASE_FONT_PX, Color::WHITE);
    commands.entity(e).insert(AmmoText);
    let e = child_text(&mut commands, br, "", 14.0, AMMO_SUB_COLOR);
    commands.entity(e).insert(AmmoSubText);
    let e = child_text(
        &mut commands,
        br,
        "",
        WEAPON_SLOTS_BASE_FONT_PX,
        WEAPON_SLOTS_COLOR,
    );
    commands
        .entity(e)
        .insert((WeaponSlotsText, Name::new("HudWeaponSlots")));
    let r_track = track(&mut commands, br, 176.0, 8.0, "ReloadTrack");
    let r = fill_node(
        &mut commands,
        r_track,
        Color::srgb(0.95, 0.75, 0.3),
        "ReloadFill",
    );
    commands.entity(r).insert(ReloadFill);

    // Centre crosshair: a zero-size anchor at screen centre (its top-left
    // corner is the centre point) holding four ticks. update_hud spreads
    // them from `crosshair_gap` each frame; the centre stays dot-free.
    let cross = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Percent(50.0),
                width: Val::Px(0.0),
                height: Val::Px(0.0),
                ..default()
            },
            Visibility::Inherited,
            Name::new("HudCrosshair"),
        ))
        .id();
    for (vertical, positive) in [(true, false), (true, true), (false, false), (false, true)] {
        let (left, top) = crosshair_tick_offset(vertical, positive, CROSS_BASE_PX);
        commands.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(left),
                top: Val::Px(top),
                width: Val::Px(if vertical {
                    CROSS_TICK_W
                } else {
                    CROSS_TICK_LEN
                }),
                height: Val::Px(if vertical {
                    CROSS_TICK_LEN
                } else {
                    CROSS_TICK_W
                }),
                ..default()
            },
            BackgroundColor(CROSS_COLOR),
            CrosshairTick { vertical, positive },
            Visibility::Inherited,
            ChildOf(cross),
            Name::new(if vertical {
                if positive {
                    "CrosshairBottom"
                } else {
                    "CrosshairTop"
                }
            } else if positive {
                "CrosshairRight"
            } else {
                "CrosshairLeft"
            }),
        ));
    }
    // Pooled reload progress bar under the crosshair: one root (dark
    // translucent track) + one fill child that lerps amber -> bright pale gold
    // as reload completes, driven by update_reload_bar.
    let reload_bar = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(-RELOAD_BAR_WIDTH_PX * 0.5),
                top: Val::Px(RELOAD_BAR_OFFSET_Y_PX),
                width: Val::Px(RELOAD_BAR_WIDTH_PX),
                height: Val::Px(RELOAD_BAR_HEIGHT_PX),
                ..default()
            },
            BackgroundColor(RELOAD_BAR_BACKDROP_COLOR),
            Visibility::Hidden,
            ReloadBarRoot,
            ChildOf(cross),
            Name::new("HudReloadBar"),
        ))
        .id();
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(0.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(RELOAD_BAR_COLOR),
        ReloadBarFill,
        ChildOf(reload_bar),
        Name::new("HudReloadBarFill"),
    ));
    // Hitmarker + damage/kill subline.
    let e = text_node(
        &mut commands,
        "X",
        abs(
            Val::Percent(49.15),
            Val::Percent(43.5),
            Val::Auto,
            Val::Auto,
        ),
        HITMARKER_BASE_FONT_PX,
        Color::WHITE,
    );
    commands.entity(e).insert(HitmarkerText);
    commands.entity(e).insert(Visibility::Hidden);
    let e = text_node(
        &mut commands,
        "",
        abs(Val::Percent(48.6), Val::Percent(40.0), Val::Auto, Val::Auto),
        HIT_SUB_BASE_FONT_PX,
        hit_sub_color(false),
    );
    commands.entity(e).insert(HitSubText);
    commands.entity(e).insert(Visibility::Hidden);
    // Big centre countdown (lobby state 1 only).
    let e = text_node(
        &mut commands,
        "",
        abs(Val::Percent(46.5), Val::Percent(33.0), Val::Auto, Val::Auto),
        COUNTDOWN_BASE_FONT_PX,
        countdown_color(0.0),
    );
    commands.entity(e).insert(CountdownText);
    commands.entity(e).insert(Visibility::Hidden);
    // Zone shrink warning banner (upper-centre, pooled single node).
    // Driven every frame from `zone_banner_timer` (shown on a shrink step,
    // fading over its last `ZONE_BANNER_FADE_S` seconds).
    let e = text_node(
        &mut commands,
        "",
        abs(Val::Percent(37.0), Val::Percent(16.0), Val::Auto, Val::Auto),
        ZONE_BANNER_BASE_FONT_PX,
        Color::srgba(1.0, 0.55, 0.22, 1.0),
    );
    commands.entity(e).insert((
        ZoneBannerText,
        Visibility::Hidden,
        UiTransform::IDENTITY,
        Name::new("HudZoneBanner"),
    ));
    // Weapon equip toast (bottom-centre, pooled single node). Driven every
    // frame from `equip_toast_timer` (restarted when the equipped weapon id
    // changes, fading over its last `EQUIP_TOAST_FADE_S` seconds).
    let e = text_node(
        &mut commands,
        "",
        abs(Val::Percent(43.0), Val::Percent(76.0), Val::Auto, Val::Auto),
        EQUIP_TOAST_BASE_FONT_PX,
        Color::srgba(1.0, 0.90, 0.60, 1.0),
    );
    commands.entity(e).insert((
        EquipToastText,
        Visibility::Hidden,
        UiTransform::IDENTITY,
        Name::new("HudEquipToast"),
    ));
    // Match-start "FIGHT!" banner (centre, over the old countdown spot,
    // pooled single node). Driven every frame from `fight_banner_timer`
    // (armed on the countdown -> live handover, fading over its last
    // `FIGHT_BANNER_FADE_S` seconds).
    let e = text_node(
        &mut commands,
        "FIGHT!",
        abs(Val::Percent(39.0), Val::Percent(32.0), Val::Auto, Val::Auto),
        FIGHT_BANNER_BASE_FONT_PX,
        Color::srgba(1.0, 0.85, 0.30, 1.0),
    );
    commands.entity(e).insert((
        FightBannerText,
        Visibility::Hidden,
        UiTransform::IDENTITY,
        Name::new("HudFightBanner"),
    ));
    // Above ammo: grapple state/cooldown.
    let e = text_node(
        &mut commands,
        "grapple",
        abs(Val::Auto, Val::Auto, Val::Px(16.0), Val::Px(96.0)),
        15.0,
        GRAPPLE_READY_COLOR,
    );
    commands.entity(e).insert(GrappleText);
    // Top-left: token balance (last server-revealed) + kills. Below the
    // main.rs perf overlay (top-left, ~2 lines).
    let e = text_node(
        &mut commands,
        "token",
        abs(Val::Px(16.0), Val::Px(64.0), Val::Auto, Val::Auto),
        15.0,
        Color::srgb(0.95, 0.9, 0.6),
    );
    commands.entity(e).insert(TokenText);
    // Top-centre: compass + zone/alive status, below the F1 debug block
    // (top-right, ~7 lines) so the centre strip stays readable.
    let e = text_node(
        &mut commands,
        "compass",
        abs(Val::Percent(38.0), Val::Px(120.0), Val::Auto, Val::Auto),
        16.0,
        COMPASS_COLOR,
    );
    commands.entity(e).insert(CompassText);
    let e = text_node(
        &mut commands,
        "status",
        abs(Val::Percent(36.0), Val::Px(144.0), Val::Auto, Val::Auto),
        15.0,
        Color::srgb(0.75, 0.9, 1.0),
    );
    commands.entity(e).insert(StatusText);
    // Top-right: debug overlay (F1) + kill feed under it.
    let e = text_node(
        &mut commands,
        "debug",
        abs(Val::Auto, Val::Px(12.0), Val::Px(12.0), Val::Auto),
        13.0,
        Color::srgb(0.75, 0.95, 0.75),
    );
    commands.entity(e).insert(DebugText);
    // Kill feed: a fixed pool of `FEED_MAX` stacked row nodes (row 0 topmost
    // = newest entry). Each row starts hidden and its colour is overwritten
    // every frame from `feed_row_color(entry.kind, entry.age)`; tagged `FeedRow` so the
    // `HudTextRow` query skips them (driven separately in update_hud).
    for i in 0..FEED_MAX {
        let e = text_node(
            &mut commands,
            "",
            abs(
                Val::Auto,
                Val::Px(168.0 + i as f32 * 18.0),
                Val::Px(12.0),
                Val::Auto,
            ),
            FEED_BASE_FONT_PX,
            feed_color(FeedKind::OwnKill),
        );
        commands.entity(e).insert((
            FeedRow(i),
            Visibility::Hidden,
            UiTransform::IDENTITY,
            Name::new(format!("FeedRow{i}")),
        ));
    }
    // Centre death screen (hidden while alive).
    let e = text_node(
        &mut commands,
        "death",
        abs(Val::Percent(40.0), Val::Percent(40.0), Val::Auto, Val::Auto),
        DEATH_BASE_FONT_PX,
        death_color(DEATH_FADE_S),
    );
    commands
        .entity(e)
        .insert((DeathText, Visibility::Hidden, UiTransform::IDENTITY));
    // Bottom-centre help list (H toggles).
    let e = text_node(
        &mut commands,
        "help",
        abs(Val::Percent(30.0), Val::Auto, Val::Auto, Val::Px(90.0)),
        13.0,
        Color::srgb(0.85, 0.85, 0.85),
    );
    commands.entity(e).insert(HelpText);
    commands.entity(e).insert(Visibility::Hidden);
    // Cursor-unlocked resume hint: shown when Esc releases the mouse in a
    // live match; hidden by update_resume_hint otherwise. Root node (no
    // parent panel) so the F10/menu panel gate never hides it implicitly.
    let e = text_node(
        &mut commands,
        "CLICK TO CAPTURE MOUSE",
        abs(Val::Percent(38.0), Val::Percent(60.0), Val::Auto, Val::Auto),
        18.0,
        resume_hint_color(0.0),
    );
    commands.entity(e).insert(ResumeHint);
    commands.entity(e).insert(Visibility::Hidden);

    // Tab-held scoreboard overlay: one pooled panel spawned once, hidden
    // until Tab is held during a live match. Tagged `HudPanel` so the
    // existing menu gate hides it with the other HUD panels; the gate also
    // applies the Tab/match visibility through the `ScoreboardPanel`
    // marker. Its text node is tagged `ScoreboardText` and excluded from
    // the `HudTextRow` query (driven separately on the refresh tick).
    let board = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(37.0),
                top: Val::Px(190.0),
                width: Val::Px(360.0),
                padding: UiRect::all(Val::Px(12.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.72)),
            Visibility::Hidden,
            HudPanel,
            ScoreboardPanel,
            Name::new("HudScoreboard"),
        ))
        .id();
    let e = child_text(&mut commands, board, "", 15.0, Color::srgb(0.92, 0.96, 1.0));
    commands.entity(e).insert((
        ScoreboardText,
        Visibility::Visible,
        Name::new("HudScoreboardText"),
    ));

    // Remote-player nameplates: fixed pool spawned once, hidden until
    // `update_nameplates` projects a visible remote into the slot. Each
    // label is a Text node with a fixed width + centred layout so the
    // system can centre it on the projected anchor without measuring it.
    // `FocusPolicy::Pass` keeps the labels click-through; `GlobalZIndex`
    // draws them above every other HUD root.
    for i in 0..NAMEPLATE_SLOTS {
        commands.spawn((
            NameplateSlot(i),
            Text::new(""),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Px(NAMEPLATE_WIDTH_PX),
                ..default()
            },
            TextLayout::justify(Justify::Center),
            TextFont {
                font_size: FontSize::Px(NAMEPLATE_FONT_PX),
                ..default()
            },
            TextColor(NAMEPLATE_HIGH_COLOR),
            TextShadow {
                offset: Vec2::splat(1.0),
                color: Color::srgba(0.0, 0.0, 0.0, 0.85),
            },
            Visibility::Hidden,
            GlobalZIndex(NAMEPLATE_Z_INDEX),
            FocusPolicy::Pass,
            Name::new(format!("Nameplate{i}")),
        ));
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy system params / ParamSet + Query tuples
fn update_hud(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<KeyBindings>,
    cam: Res<CameraState>,
    local: Res<LocalPlayer>,
    world: Res<LocalWorld>,
    net: Res<NetClient>,
    remotes: Res<RemotePlayers>,
    mut hud: ResMut<HudState>,
    menu: Option<Res<crate::menu::MenuState>>,
    quality: Option<Res<crate::render::QualitySettings>>,
    audio: Option<Res<crate::audio::AudioSettings>>,
    audio_stats: Option<Res<crate::audio::AudioStats>>,
    // Panels + text rows both fetch Visibility mutably -> ParamSet.
    // The crosshair ticks join in for the same reason (Node/BackgroundColor
    // are also touched by `fills`, so they need disjoint access).
    mut panels_texts: ParamSet<
        '_,
        '_,
        (
            // The optional `ScoreboardPanel` marker lets the menu gate
            // apply the Tab-held scoreboard rule to that one panel.
            Query<(&mut Visibility, Option<&ScoreboardPanel>), With<HudPanel>>,
            // Nameplate labels are their own Text/Node pool driven by
            // `update_nameplates`; keep them out of the HUD text rows so
            // this system never overwrites their Visibility. The scoreboard
            // text is driven separately (p3), the pooled kill-feed rows
            // separately (p4), the zone shrink banner separately (p5), the
            // weapon equip toast separately (p6) and the match-start fight
            // banner separately (p7), so all five are likewise excluded.
            Query<
                HudTextRow,
                (
                    Without<NameplateSlot>,
                    Without<ScoreboardText>,
                    Without<FeedRow>,
                    Without<ZoneBannerText>,
                    Without<EquipToastText>,
                    Without<FightBannerText>,
                ),
            >,
            Query<CrosshairTickRow>,
            Query<&mut Text, With<ScoreboardText>>,
            // Pooled kill-feed rows: each has its own colour, visibility, font
            // size, and slide-in transform.
            Query<(
                &FeedRow,
                &mut Text,
                &mut TextColor,
                &mut Visibility,
                &mut TextFont,
                &mut UiTransform,
            )>,
            // Pooled zone shrink warning banner: text + fading colour + visibility
            // + font size + settle-slide transform.
            Query<
                (
                    &mut Text,
                    &mut TextColor,
                    &mut Visibility,
                    &mut TextFont,
                    &mut UiTransform,
                ),
                With<ZoneBannerText>,
            >,
            // Pooled weapon equip toast: text + fading colour + visibility + font
            // size + settle-slide transform.
            Query<
                (
                    &mut Text,
                    &mut TextColor,
                    &mut Visibility,
                    &mut TextFont,
                    &mut UiTransform,
                ),
                With<EquipToastText>,
            >,
            // Pooled match-start "FIGHT!" banner: text + fading colour +
            // visibility + font size + settle-slide transform.
            Query<
                (
                    &mut Text,
                    &mut TextColor,
                    &mut Visibility,
                    &mut TextFont,
                    &mut UiTransform,
                ),
                With<FightBannerText>,
            >,
        ),
    >,
    mut fills: Query<
        (
            &mut Node,
            &mut BackgroundColor,
            Option<&HpFill>,
            Option<&GhostFill>,
            Option<&ShieldFill>,
            Option<&ShieldGhostFill>,
            Option<&ReloadFill>,
            Option<&VignettePiece>,
        ),
        With<UiFill>,
    >,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    // Centre death screen fade-in clock: reset while alive, otherwise
    // advance dead-time and clamp to DEATH_FADE_S (non-finite/negative dt
    // leaves the timer unchanged).
    if local.state.alive {
        hud.death_fade_timer = 0.0;
    } else if dt.is_finite() && dt > 0.0 {
        hud.death_fade_timer = (hud.death_fade_timer + dt).min(DEATH_FADE_S);
    }
    // F10: hide/show the whole in-game HUD so players can take clean
    // screenshots; pressing F10 again restores it.
    if keys.just_pressed(KeyCode::F10) {
        hud.hud_hidden = !hud.hud_hidden;
    }
    // Menu gate: HUD panels + sibling texts hide while any menu screen
    // is open (in-game HUD must not render over the main/settings UI).
    let menu_open = menu
        .as_deref()
        .is_some_and(|m| m.screen != crate::menu::MenuScreen::Hidden);
    // Combined hide gate for every HUD element in this system: any menu open
    // OR the player toggled the HUD off with F10.
    let hide_hud = !hud_visible(menu_open, hud.hud_hidden);
    // Tab-held scoreboard: only while Tab is down, the match is live
    // (`lobby_state == 2`) and the HUD is not hidden (menu / F10 toggle).
    let show_board =
        scoreboard_visible(keys.pressed(KeyCode::Tab), local.lobby_state == 2) && !hide_hud;
    let board_just_opened = show_board && !hud.scoreboard_shown;
    for (mut v, board_panel) in &mut panels_texts.p0() {
        *v = if hide_hud || (board_panel.is_some() && !show_board) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    if keys.just_pressed(bindings.debug) {
        hud.debug_visible = !hud.debug_visible;
    }
    if keys.just_pressed(bindings.help) {
        hud.help_visible = !hud.help_visible;
    }
    hud.frames += 1;
    hud.acc += dt;
    if hud.acc >= 0.5 {
        hud.fps = hud.frames as f32 / hud.acc;
        hud.frames = 0;
        hud.acc = 0.0;
    }

    let cfg = &world.cfg;
    let hp_frac = frac(local.state.health, cfg.max_health);
    let sh_frac = frac(local.state.shield, cfg.max_shield);

    // Damage flash trigger + ghost trails (per frame, no alloc). Health
    // and shield each get their own flash timer + decaying ghost; both
    // flashes decay at SHIELD_FLASH_DECAY_PER_S (2.5/s).
    if hit_flash(local.state.health, hud.prev_hp) {
        hud.flash = 1.0;
    }
    hud.prev_hp = local.state.health;
    hud.flash = (hud.flash - dt * SHIELD_FLASH_DECAY_PER_S).max(0.0);
    hud.ghost.step(hp_frac, dt);
    if hit_flash(local.state.shield, hud.prev_sh) {
        hud.shield_flash = 1.0;
    }
    hud.prev_sh = local.state.shield;
    hud.shield_flash = (hud.shield_flash - dt * SHIELD_FLASH_DECAY_PER_S).max(0.0);
    hud.shield_ghost.step(sh_frac, dt);

    // Lobby-state timing: countdown + zone clock.
    if local.lobby_state != hud.prev_lobby_state {
        if match_started(hud.prev_lobby_state, local.lobby_state) {
            hud.fight_banner_timer = FIGHT_BANNER_S;
        }
        hud.state_elapsed = 0.0;
        if local.lobby_state == 2 {
            hud.live_elapsed = 0.0;
        }
        hud.prev_lobby_state = local.lobby_state;
    } else {
        hud.state_elapsed += dt;
        if local.lobby_state == 2 {
            hud.live_elapsed += dt;
        }
    }
    hud.fight_banner_timer = (hud.fight_banner_timer - dt).max(0.0);
    hud.countdown_pop_timer = (hud.countdown_pop_timer - dt).max(0.0);
    let countdown: Option<u32> = if local.lobby_state == 1 {
        Some(countdown_num(hud.state_elapsed, COUNTDOWN_S))
    } else {
        None
    };

    // Zone shrink warning: a live radius drop larger than
    // ZONE_BANNER_DROP_M restarts the banner timer; rises/resets and
    // non-live states never trigger it.
    if local.lobby_state == 2 && zone_radius_dropped(hud.prev_zone_radius, local.zone_radius) {
        hud.zone_banner_timer = ZONE_BANNER_S;
    }
    hud.prev_zone_radius = local.zone_radius;
    hud.zone_banner_timer = (hud.zone_banner_timer - dt).max(0.0);

    // Weapon equip toast: a changed equipped weapon id (1/2/3, Q previous,
    // or a server-confirmed pickup/switch) restarts the toast timer. The
    // previous-id string is only allocated when the id actually changes,
    // and `weapon_changed` never fires on the first observed frame.
    let wid = local.weapon.id.as_str();
    if hud.prev_weapon_id.as_deref() != Some(wid) {
        if weapon_changed(hud.prev_weapon_id.as_deref(), wid) {
            hud.equip_toast_timer = EQUIP_TOAST_S;
            hud.weapon_slots_pop_timer = WEAPON_SLOTS_POP_S;
        }
        hud.prev_weapon_id = Some(wid.to_string());
    }
    hud.equip_toast_timer = (hud.equip_toast_timer - dt).max(0.0);
    hud.weapon_slots_pop_timer = (hud.weapon_slots_pop_timer - dt).max(0.0);

    // Kill feed ageing + events (own kills, observed remote deaths).
    for (_, _, age) in hud.feed.iter_mut() {
        *age += dt;
    }
    while hud.feed.back().is_some_and(|(_, _, a)| *a > FEED_TTL_S) {
        hud.feed.pop_back();
    }
    // `MatchStart` resets `local.kills` to 0 in game.rs, so a downward jump
    // resyncs `prev_kills` silently (no feed line) and the next match's first
    // own kill feeds normally. The own-kill line names the equipped weapon
    // (`You > {WEAPON} > kill confirmed`, plain fallback when unnamed).
    match kills_delta(hud.prev_kills, local.kills) {
        KillsDelta::Resync => hud.prev_kills = local.kills,
        KillsDelta::Kill => {
            hud.prev_kills = local.kills;
            feed_push(
                &mut hud.feed,
                FeedKind::OwnKill,
                own_kill_feed_line(&local.weapon.name),
            );
        }
        KillsDelta::None => {}
    }
    if let Some((seen, line)) = pickup_feed_line(
        local.pickup_notice,
        hud.last_pickup_notice,
        &local.pickup_notice_name,
    ) {
        hud.last_pickup_notice = seen;
        feed_push(&mut hud.feed, FeedKind::Pickup, line);
    }
    {
        // In-place prev-health sync (no per-frame clone): collect deaths
        // first, then update the map.
        let mut died: Vec<u16> = Vec::new();
        for (id, h) in remotes.health.iter() {
            if *h == 0 && hud.prev_remote_health.get(id).copied().unwrap_or(1) > 0 {
                died.push(*id);
            }
        }
        for (id, h) in remotes.health.iter() {
            hud.prev_remote_health.insert(*id, *h);
        }
        hud.prev_remote_health
            .retain(|id, _| remotes.health.contains_key(id));
        died.sort_unstable();
        for id in died {
            feed_push(
                &mut hud.feed,
                FeedKind::Elimination,
                format!("#{id} eliminated"),
            );
        }
    }

    // Pooled kill-feed rows (every frame, cheap): row `i` mirrors deque
    // index `i` (newest first at row 0). Text is only rewritten when the
    // entry changed; colour follows the entry kind, eases in over its first
    // `FEED_FADE_IN_S` seconds and fades its alpha over the entry's final
    // `FEED_FADE_S` seconds (opaque from 0.15 s through age 5 s at the 6 s
    // TTL), its font size pops up at arrival then settles back to the base
    // size over `FEED_POP_S` seconds along the eased `feed_font_size_eased`
    // quadratic curve, and it slides in horizontally in sync
    // with the fade-in: `feed_slide_px(age)` px left of rest at arrival,
    // easing linearly to rest over `FEED_FADE_IN_S` via `UiTransform`; during
    // the final `FEED_FADE_S` fade-out tail it also drifts an extra
    // `feed_exit_px(age)` px further left so fading rows exit left. In sync
    // with that fade tail and exit slide, fading rows also recede their font
    // size linearly by up to `FEED_EXIT_SHRINK_FRAC` (8%, 14 px -> 12.88 px
    // at age 6.0 s) via `feed_exit_shrink_scale(age)` multiplied onto the
    // eased arrival pop (`feed_font_size_eased(age)`). Hidden while the HUD is
    // hidden (menu open or F10 toggle) or when the row has no live entry.
    for (row, mut text, mut color, mut vis, mut font, mut tr) in panels_texts.p4().iter_mut() {
        let entry = if hide_hud { None } else { hud.feed.get(row.0) };
        if let Some((kind, msg, age)) = entry {
            if **text != *msg {
                **text = msg.clone();
            }
            color.0 = feed_row_color(*kind, *age);
            // Arrival size pop: peaks as the entry arrives and settles
            // quadratically back to the base size over the pop window. Synced
            // fade-tail font recede: fading rows shrink slightly alongside
            // their exit slide and alpha fade over the final fade-out tail.
            let next = FontSize::Px(feed_font_size_eased(*age) * feed_exit_shrink_scale(*age));
            if font.font_size != next {
                font.font_size = next;
            }
            // Synced horizontal slide-in plus fade-tail slide-out: negative X
            // translation moves the row left of its resting spot on screen
            // (screen X grows rightward), and the extra exit drift rides on
            // top during the final fade-out tail.
            let slide = feed_slide_px(*age);
            let exit = feed_exit_px(*age);
            let target = Val2::new(Val::Px(-(slide + exit)), Val::Px(0.0));
            if tr.translation != target {
                tr.translation = target;
            }
            *vis = Visibility::Inherited;
        } else {
            *vis = Visibility::Hidden;
        }
    }

    // Pooled zone shrink warning banner (upper-centre): hidden while the HUD
    // is hidden (menu open or F10 toggle) or the timer has expired; text is
    // rebuilt only when the radius line changes, and the orange tint fades
    // over the last ZONE_BANNER_FADE_S seconds while breathing between 78%
    // and 100% of that fade envelope at ZONE_BANNER_PULSE_RAD_PER_S, with the
    // tint itself breathing in sync from ZONE_BANNER_RGB to
    // ZONE_BANNER_TINT_CREST_RGB (zone_banner_color_at). Its font
    // size also pops at shrink start (31.72 px down to 26 px) over
    // ZONE_BANNER_POP_S of banner age on a quadratic ease
    // (zone_banner_font_size_eased: faster initial settle, zero slope at the
    // end). In sync with that pop, it slides down
    // into place at arm time: zone_banner_slide_px px above rest (negative Y
    // = upward, applied as -slide) easing down to rest over ZONE_BANNER_POP_S
    // on a quadratic ease-out via zone_banner_slide_px_eased and UiTransform.
    // During the fade tail it also drifts upward by up to ZONE_BANNER_EXIT_PX
    // px on a cubic smoothstep (zone_banner_exit_px_eased): the translation y
    // is -(slide + exit) (negative Y = upward on screen), so fading warnings
    // lift away rather than just dissolving in place. In sync with that upward
    // exit float and fade, during the same fade tail its font size also
    // recedes by up to ZONE_BANNER_EXIT_SHRINK_FRAC (10%, 26 px down to 23.4 px
    // at expiry) on a cubic smoothstep (zone_banner_exit_shrink_scale_eased)
    // multiplied onto the pop font size.
    for (mut text, mut color, mut vis, mut font, mut tr) in &mut panels_texts.p5() {
        if hide_hud || hud.zone_banner_timer <= 0.0 {
            *vis = Visibility::Hidden;
        } else {
            let line = format!("ZONE SHRINKING  |  R{:.0}m", local.zone_radius);
            if **text != line {
                **text = line;
            }
            color.0 = zone_banner_color_at(hud.zone_banner_timer, ZONE_BANNER_S, t);
            // Shrink-start size pop: peaks when the banner arms and eases
            // quadratically back to the base size over the pop window
            // (faster initial settle, zero slope at the end); in the fade
            // tail the synced exit shrink recedes it softly on a cubic
            // smoothstep (zero velocity at tail start and expiry).
            let next = FontSize::Px(
                zone_banner_font_size_eased(hud.zone_banner_timer, ZONE_BANNER_S)
                    * zone_banner_exit_shrink_scale_eased(hud.zone_banner_timer),
            );
            if font.font_size != next {
                font.font_size = next;
            }
            // Synced settle slide plus fade-tail upward exit drift: negative Y
            // translation moves the banner up above its resting spot on screen
            // (screen Y grows downward), quadratic ease-out down to rest over
            // the pop window (faster initial settle, zero slope at the end); in
            // the fade tail the cubic smoothstep exit float adds to that upward
            // offset (-(slide + exit)), so fading warnings lift away rather
            // than just dissolving in place.
            let slide = zone_banner_slide_px_eased(hud.zone_banner_timer, ZONE_BANNER_S);
            let exit = zone_banner_exit_px_eased(hud.zone_banner_timer);
            let target = Val2::new(Val::Px(0.0), Val::Px(-(slide + exit)));
            if tr.translation != target {
                tr.translation = target;
            }
            *vis = Visibility::Visible;
        }
    }

    // Pooled weapon equip toast (bottom-centre): hidden while the HUD is
    // hidden (menu open or F10 toggle) or the timer has expired; the label
    // (weapon name plus magazine size and total damage per shot, see
    // equip_toast_stats_line) is rebuilt only when it changes, and the
    // equipped weapon's tracer base tint fades over the last
    // EQUIP_TOAST_FADE_S seconds while breathing between
    // EQUIP_TOAST_PULSE_MIN and 100% of that fade envelope at the
    // per-weapon pulse rate (EQUIP_TOAST_PULSE_RAD_PER_S scaled by
    // equip_toast_pulse_rate_scale via equip_toast_pulse_alpha_for). Its
    // tint also breathes in sync with that same per-weapon pulse phase from
    // the base tracer tint toward white by EQUIP_TOAST_TINT_CREST_PULL
    // (equip_toast_tint_at), composed with the guarded pulse alpha by
    // equip_toast_color_at. Its font size also pops at arm time from 20 px
    // up to a per-weapon peak (24 px for rifle/unknown/empty, up to 25 px
    // for sniper, 23.4 px for smg; scaled by equip_toast_pop_weapon_scale
    // via equip_toast_font_size_for_eased) and settles quadratically back to
    // 20 px over EQUIP_TOAST_POP_S of toast age (same arm peak and rest as
    // the legacy linear curve, faster initial settle, zero slope at the end).
    // In sync with that pop, it slides up
    // into place at arm time: equip_toast_slide_px_eased px below rest
    // (positive Y = downward) easing out quadratically to rest over
    // EQUIP_TOAST_POP_S (faster initial settle, zero slope at the end) via
    // UiTransform. During the fade tail it also drifts upward by up to
    // equip_toast_exit_px_eased px on a cubic smoothstep: the translation y
    // is slide - exit (negative Y = upward on screen), so fading labels lift
    // away instead of dissolving in place while the settle slide, text and
    // colour stay unchanged. In sync with that upward exit float and fade,
    // during the same fade tail its font size also recedes by up to
    // EQUIP_TOAST_EXIT_SHRINK_FRAC (10%, 20 px down to 18 px at expiry) via
    // the eased equip_toast_exit_shrink_scale_eased smoothstep multiplied
    // onto the pop font size.
    for (mut text, mut color, mut vis, mut font, mut tr) in &mut panels_texts.p6() {
        if hide_hud || hud.equip_toast_timer <= 0.0 {
            *vis = Visibility::Hidden;
        } else {
            let line = equip_toast_stats_line(&local.weapon);
            if **text != line {
                **text = line;
            }
            color.0 = equip_toast_color_at(
                &local.weapon.id,
                equip_toast_pulse_alpha_for(
                    hud.equip_toast_timer,
                    EQUIP_TOAST_S,
                    t,
                    &local.weapon.id,
                ),
                t,
            );
            // Arming size pop: peaks when the toast arms and settles back to
            // the base size over the pop window on a quadratic ease (same
            // peak and rest as the legacy linear curve, faster right after
            // arming, zero slope at the end), with the pop depth scaled per
            // weapon (heavier weapons punch harder, smg tighter); in the fade
            // tail the synced exit shrink recedes it softly.
            let next = FontSize::Px(
                equip_toast_font_size_for_eased(
                    hud.equip_toast_timer,
                    EQUIP_TOAST_S,
                    &local.weapon.id,
                ) * equip_toast_exit_shrink_scale_eased(hud.equip_toast_timer),
            );
            if font.font_size != next {
                font.font_size = next;
            }
            // Synced settle slide plus fade-tail upward exit drift: positive
            // Y translation moves the toast down below its resting spot on
            // screen (screen Y grows downward), easing out quadratically up
            // to rest over the pop window; in the fade tail the smoothstep
            // exit float is subtracted (slide - exit; negative Y = upward),
            // so fading labels lift away rather than just dissolving in
            // place.
            let slide = equip_toast_slide_px_eased(hud.equip_toast_timer, EQUIP_TOAST_S);
            let exit = equip_toast_exit_px_eased(hud.equip_toast_timer);
            let target = Val2::new(Val::Px(0.0), Val::Px(slide - exit));
            if tr.translation != target {
                tr.translation = target;
            }
            *vis = Visibility::Inherited;
        }
    }

    // Pooled match-start "FIGHT!" banner (centre): hidden while the HUD is
    // hidden (menu open or F10 toggle) or the timer has expired; the text is
    // preset to "FIGHT!" at spawn, and the gold tint fades over the last
    // FIGHT_BANNER_FADE_S seconds while breathing between
    // FIGHT_BANNER_PULSE_MIN and 100% of that fade envelope at
    // FIGHT_BANNER_PULSE_RAD_PER_S, with the tint itself breathing in sync
    // from FIGHT_BANNER_RGB to FIGHT_BANNER_TINT_CREST_RGB
    // (fight_banner_color_at). Its font size also pops at match start
    // (105 px down to 84 px) along a quadratic ease over FIGHT_BANNER_POP_S
    // of banner age (fight_banner_font_size_eased), with a synced settle rise
    // slide over the same pop window
    // (fight_banner_slide_px). During the fade tail it also drifts upward by
    // up to FIGHT_BANNER_EXIT_PX px: the translation y is slide - exit
    // (negative Y = upward on screen), so the fading banner lifts away
    // rather than just dissolving in place. In sync with that upward exit
    // float and fade, during the same fade tail its font size also recedes
    // linearly by up to FIGHT_BANNER_EXIT_SHRINK_FRAC (10%, 84 px down to
    // 75.6 px at expiry) via fight_banner_exit_shrink_scale multiplied onto
    // the pop font size.
    for (_text, mut color, mut vis, mut font, mut tr) in &mut panels_texts.p7() {
        if hide_hud || hud.fight_banner_timer <= 0.0 {
            *vis = Visibility::Hidden;
        } else {
            color.0 = fight_banner_color_at(hud.fight_banner_timer, FIGHT_BANNER_S, t);
            // Start-punch size pop: peaks at match start and settles back to
            // the base size along a quadratic ease over the pop window; in the
            // fade tail the synced exit shrink recedes it softly.
            let next = FontSize::Px(
                fight_banner_font_size_eased(hud.fight_banner_timer, FIGHT_BANNER_S)
                    * fight_banner_exit_shrink_scale(hud.fight_banner_timer),
            );
            if font.font_size != next {
                font.font_size = next;
            }
            // Synced settle rise slide plus fade-tail upward exit drift:
            // positive Y translation sits the banner 14 px below its resting
            // spot right at arm (screen Y grows downward), rising linearly
            // up to rest over the pop window; in the fade tail the exit
            // float is subtracted (slide - exit; negative Y = upward), so
            // the fading banner lifts away rather than just dissolving in
            // place.
            let slide = fight_banner_slide_px(hud.fight_banner_timer, FIGHT_BANNER_S);
            let exit = fight_banner_exit_px(hud.fight_banner_timer);
            let target = Val2::new(Val::Px(0.0), Val::Px(slide - exit));
            if tr.translation != target {
                tr.translation = target;
            }
            *vis = Visibility::Inherited;
        }
    }

    // Bar fills (per frame Val writes, no alloc). The bottom-right ammo
    // panel reload fill shares reload_progress / reload_bar_fill_color with
    // the crosshair bar so both heat from warm amber to pale gold together.
    let reload_frac = ammo_bar_progress(
        local.reloading,
        local.weapon.reload_s,
        local.ammo,
        local.weapon.mag_size,
    );
    // Frame vignette: red for health damage / low HP (the low-HP pulse warms
    // toward orange at the crest while fresh health-hit flashes stay pure
    // red), blue for shield-only hits (see vignette_rgba for the palette and
    // dominance rule). Zero alpha while the HUD is hidden (any menu open or
    // F10 toggle).
    let vig = if hide_hud {
        [
            VIGNETTE_RED_RGB[0],
            VIGNETTE_RED_RGB[1],
            VIGNETTE_RED_RGB[2],
            0.0,
        ]
    } else {
        vignette_rgba(hp_frac, hud.flash, hud.shield_flash, t)
    };
    let vig_color = Color::srgba(vig[0], vig[1], vig[2], vig[3]);
    let low_ammo = local.weapon.mag_size > 0 && local.ammo <= (local.weapon.mag_size / 4).max(1);
    // Health fill breathes warm red to brighter red-orange while a damage
    // flash is fresh, and otherwise pulses deep red to bright warning
    // red-orange when low.
    let hp_color = health_fill_color_at(hp_frac, hud.flash, t);
    // Shield fill breathes icy blue to icy-white while a shield hit is fresh;
    // otherwise it pulses deep-blue to bright-cyan when shield is low and
    // settles back to the spawn colour SHIELD_COLOR.
    let shield_color = shield_fill_color_at(sh_frac, hud.shield_flash, t);
    let reload_color = ammo_bar_color_for(
        local.reloading,
        local.weapon.reload_s,
        low_ammo,
        local.state.alive,
        reload_frac,
        t,
        &local.weapon.id,
    );
    for (mut node, mut bg, hp, ghost, sh, sh_ghost, rl, vig_piece) in fills.iter_mut() {
        if hp.is_some() {
            node.width = Val::Percent(hp_frac * 100.0);
            bg.0 = hp_color;
        } else if ghost.is_some() {
            node.width = Val::Percent(hud.ghost.value * 100.0);
        } else if sh.is_some() {
            node.width = Val::Percent(sh_frac * 100.0);
            bg.0 = shield_color;
        } else if sh_ghost.is_some() {
            node.width = Val::Percent(hud.shield_ghost.value * 100.0);
        } else if rl.is_some() {
            node.width = Val::Percent(reload_frac * 100.0);
            bg.0 = reload_color;
        } else if vig_piece.is_some() {
            bg.0 = vig_color;
        }
    }

    let show_hit = local.hitmarker_timer > 0.0;

    // Dynamic crosshair: weapon-scaled resting gap plus spread from
    // horizontal speed, recoil/muzzle heat and airtime; wider + dimmed while
    // reloading, hidden while the HUD is hidden (menu open / F10 toggle) or
    // while dead. Confirmed hits add the weapon-scaled tick pop, boosted by
    // HIT_KILL_POP_BOOST on a kill confirm, clamped to the matching scaled
    // (and kill-boosted) cap. Only Val/Color writes, no allocation.
    let hs = if local.state.vel.x.is_finite() && local.state.vel.z.is_finite() {
        local.state.vel.x.hypot(local.state.vel.z)
    } else {
        0.0
    };
    let hit_pop = crosshair_hit_pop_event(
        local.hitmarker_timer,
        &local.weapon.id,
        local.last_hit_killed,
    );
    let gap = (crosshair_gap_for(
        hs,
        cfg.sprint_speed,
        local.recoil,
        local.muzzle_timer,
        !local.state.grounded,
        local.reloading > 0.0,
        &local.weapon.id,
    ) + hit_pop)
        .min(CROSS_CAP_PX + crosshair_hit_pop_cap_for(&local.weapon.id, local.last_hit_killed));
    let cross_show = !hide_hud && local.state.alive;
    // Enemy-target cue (red-orange ticks) only when the tint can show:
    // crosshair visible, not reloading, no active hitmarker flash. Same
    // aim ray + 0.55 m enemy cylinder + weapon range as the fire path,
    // blocked by closer world geometry; skip self and dead remotes.
    let on_enemy = if cross_show && local.reloading <= 0.0 && !show_hit {
        let origin = local.state.eye_pos();
        let aim = aim_direction(cam.yaw, cam.pitch);
        let range = local.weapon.range_m;
        let world_clip = world
            .grid
            .raycast(origin, aim, range)
            .map(|h| origin.distance(h.point))
            .unwrap_or(range);
        let render_t = net.server_now_estimate();
        remotes.buffers.iter().any(|(id, buf)| {
            if Some(*id) == net.player_id {
                return false;
            }
            if remotes.health.get(id).copied().unwrap_or(0) == 0 {
                return false;
            }
            let Some(p) = buf.sample_at(render_t, crate::game::INTERP_DELAY_S) else {
                return false;
            };
            crosshair_hits_target(origin, aim, range, world_clip, p + Vec3::new(0.0, 0.9, 0.0))
        })
    } else {
        false
    };
    // Reload dim wins; otherwise an active hitmarker flashes the ticks
    // white (red-orange on a confirmed kill), then the enemy-target tint
    // (red-orange gently breathing between trough and warm crest while
    // locked on), else the normal colour.
    let cross_color = crosshair_color_at(
        local.reloading > 0.0,
        show_hit,
        local.last_hit_killed,
        on_enemy,
        t,
    );
    for row in panels_texts.p2().iter_mut() {
        let CrosshairTickRowItem {
            mut node,
            mut bg,
            tick,
            mut vis,
        } = row;
        let (left, top) = crosshair_tick_offset(tick.vertical, tick.positive, gap);
        node.left = Val::Px(left);
        node.top = Val::Px(top);
        bg.0 = cross_color;
        *vis = if cross_show {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }

    let death_line: Option<String> = if local.state.alive {
        None
    } else {
        let mut s = format!(
            "YOU DIED\ncause: {}",
            local.death_cause.as_deref().unwrap_or("unknown")
        );
        if let Some(p) = local.placement_est {
            s.push_str(&format!("\nplacement ~#{p} | kills {}", local.kills));
        }
        Some(s)
    };

    hud.refresh_timer += dt;
    let refresh = hud.refresh_timer >= 0.1;
    if refresh {
        hud.refresh_timer = 0.0;
    }

    let health_line: Option<String> = refresh.then(|| {
        format!(
            "HP {:.0} | SH {:.0}",
            local.state.health.max(0.0),
            local.state.shield.max(0.0)
        )
    });
    let ammo_line: Option<String> = refresh.then(|| format!("{}", local.ammo));
    let ammo_sub: Option<String> = refresh.then(|| {
        let mut sub = if local.reloading > 0.0 {
            format!("RELOADING {:.1}s", local.reloading)
        } else {
            format!(
                "/ {} MAG | {}",
                local.weapon.mag_size,
                local.weapon.name.to_uppercase()
            )
        };
        sub.push_str(ammo_reload_hint(
            local.lobby_state == 2,
            local.reloading > 0.0,
            low_ammo,
            local.state.alive,
        ));
        if !local.interact_prompt.is_empty() {
            sub.push('\n');
            sub.push_str(&local.interact_prompt);
        }
        sub
    });
    let weapon_slots: Option<String> = refresh.then(|| {
        let slots: Vec<(&str, &str, u32)> = local
            .owned_weapons
            .iter()
            .map(|w| {
                let ammo = local
                    .ammo_by_weapon
                    .get(&w.id)
                    .copied()
                    .unwrap_or(w.mag_size);
                (w.id.as_str(), w.name.as_str(), ammo)
            })
            .collect();
        weapon_slots_line(&slots, &local.weapon.id)
    });
    let hit_sub: Option<String> = refresh.then(|| {
        if local.last_hit_killed {
            "ELIMINATED".to_string()
        } else if local.last_hit_damage > 0.0 {
            format!("-{:.0}", local.last_hit_damage)
        } else {
            String::new()
        }
    });
    let grapple_line: Option<String> = refresh.then(|| {
        grapple_hud_line(
            local.state.grapple.phase,
            local.grapple_rejected_timer,
            local.state.grapple.cooldown_timer,
            local.grapple_aim,
            local.state.eye_pos(),
        )
    });
    let frame_ms = if hud.fps > 0.0 { 1000.0 / hud.fps } else { 0.0 };
    let debug_line: Option<String> = refresh.then(|| {
        let mut s = format!(
        "{:.0} FPS {:.2} ms\nping {:.0} ms  loss~{:.0}%\npending {}\nrecon {:.3} m  {:.1}/s corr\n{:.1} KB/s\nseq {} ack {} srv {}\ntoken: balance only from failed purchase (protocol has no balance field)",
        hud.fps,
        frame_ms,
        net.ping_ms,
        net.loss_est_pct,
        local.pending.len(),
        local.last_recon_error_m,
        local.corrections_per_sec,
        net.bandwidth_kb_s,
        local.seq,
        local.acked_seq,
        net.server_addr,
        );
        if let Some(q) = quality.as_deref() {
            s.push('\n');
            s.push_str(&debug_gfx_line(
                crate::render::preset_name(q.preset),
                q.aa_mode.name(),
                q.cas_enabled,
                q.render_scale,
                q.fog_density_idx,
            ));
        }
        if let Some(line) = debug_audio_status(
            audio.as_deref().map(|a| a.muted),
            audio_stats.as_deref().map(|s| s.debug_gizmos),
        ) {
            s.push('\n');
            s.push_str(&line);
        }
        s
    });
    let help_line: Option<String> = if hud.help_visible && refresh {
        Some(help_overlay_text(&bindings))
    } else {
        None
    };
    let remote_alive = remotes.health.values().filter(|h| **h > 0).count();
    let alive = alive_count(remote_alive, local.state.alive);
    // Scoreboard text is only built while the overlay is visible, on the
    // ~0.1 s refresh tick (or the frame it opens). Hidden => no work.
    let scoreboard_line: Option<String> = if show_board && (refresh || board_just_opened) {
        let remote_rows: Vec<(u16, u8, u8)> = remotes
            .health
            .iter()
            .map(|(id, hp)| (*id, *hp, remotes.shield.get(id).copied().unwrap_or(0)))
            .collect();
        let total = u32::from(local.lobby_total).max(alive);
        Some(
            scoreboard_rows(
                &remote_rows,
                local.state.health,
                local.state.shield,
                local.state.alive,
                local.kills,
                cfg.max_health,
                cfg.max_shield,
                local.zone_radius,
                zone_remaining(hud.live_elapsed, cfg.zone_shrink_interval_s),
                alive,
                total,
            )
            .join("\n"),
        )
    } else {
        None
    };
    hud.scoreboard_shown = show_board;
    let token_line: Option<String> = refresh.then(|| match local.token_balance {
        Some(b) => format!("{} {b} | KILLS {}", cfg.token_display_name, local.kills),
        None => format!("{} - | KILLS {}", cfg.token_display_name, local.kills),
    });
    let zone_centre = crate::zone_fx::zone_center_for_grid(world.grid.dims);
    let compass: Option<String> = refresh.then(|| {
        if local.lobby_state == 2 {
            compass_line_with_zone(cam.yaw, local.state.pos, zone_centre, local.zone_radius)
        } else {
            compass_line(cam.yaw)
        }
    });
    // Outside-zone warning: only during a live match (`lobby_state == 2`),
    // using the exact same horizontal cylinder test as the zone wall/damage.
    let outside_zone = local.lobby_state == 2
        && crate::zone_fx::is_outside_zone(local.state.pos, zone_centre, local.zone_radius);
    // Seconds until the next zone shrink: shared by the status text and its
    // low-timer pulse colour below.
    let zone_remain = zone_remaining(hud.live_elapsed, cfg.zone_shrink_interval_s);
    let status: Option<String> = refresh.then(|| {
        let mut base = format_status(
            local.lobby_state,
            zone_remain,
            local.zone_radius,
            alive,
            local.lobby_total,
            local.lobby_ready.len(),
        );
        if local.lobby_state == 2 {
            base.push_str(" | ");
            base.push_str(&zone_bearing_hint(
                cam.yaw,
                local.state.pos,
                zone_centre,
                local.zone_radius,
            ));
        }
        zone_status_warning(&base, outside_zone)
    });
    // Apply to rows in one pass. Text writes only on change.
    for row in panels_texts.p1().iter_mut() {
        let HudTextRowItem {
            mut text,
            color,
            font,
            health,
            ammo,
            ammo_sub: ammo_sub_m,
            weapon_slots: weapon_slots_m,
            hit,
            hit_sub: hit_sub_m,
            grapple,
            debug_: debug,
            death,
            help,
            token,
            compass: compass_m,
            status: status_m,
            countdown: countdown_m,
            vis,
            tr,
        } = row;
        let mut show = !hide_hud;
        if health.is_some() {
            if let Some(s) = &health_line
                && **text != *s
            {
                **text = s.clone();
            }
            // Per-frame (not gated on the ~0.1 s text refresh) so the pulsing
            // damage flash and low-HP pulse animate smoothly while the
            // readout stays cached.
            if let Some(mut c) = color {
                c.0 = health_line_color_at(hp_frac, hud.flash, t);
            }
        } else if ammo.is_some() {
            if let Some(s) = &ammo_line
                && **text != *s
            {
                **text = s.clone();
            }
            // Per-frame (not gated on the ~0.1 s text refresh) so the
            // per-weapon low-ammo pulse animates smoothly while the digits
            // stay cached.
            if let Some(mut c) = color {
                c.0 = ammo_color_for(
                    local.reloading > 0.0,
                    low_ammo,
                    local.state.alive,
                    t,
                    &local.weapon.id,
                );
            }
            // Reload-complete punch: the big ammo digits pop with the
            // reload-bar completion flash and settle back to the base size
            // on a quadratic ease (`s = t * t`, faster initial settle and
            // zero slope as the timer drains to 0) over the shared
            // per-weapon flash window.
            if let Some(mut f) = font {
                let next = FontSize::Px(ammo_font_size_for_eased(
                    hud.reload_flash_timer,
                    &local.weapon.id,
                ));
                if f.font_size != next {
                    f.font_size = next;
                }
            }
        } else if ammo_sub_m.is_some() {
            if let Some(s) = &ammo_sub
                && **text != *s
            {
                **text = s.clone();
            }
            // Per-frame (not gated on the ~0.1 s text refresh) so the reload
            // amber, the per-weapon low-ammo pulse and the interact-prompt
            // breathing pulse animate smoothly while the subline stays cached.
            if let Some(mut c) = color {
                c.0 = if !local.interact_prompt.is_empty() {
                    interact_prompt_color(t)
                } else {
                    ammo_sub_color_for(
                        local.reloading > 0.0,
                        low_ammo,
                        local.state.alive,
                        t,
                        &local.weapon.id,
                    )
                };
            }
        } else if weapon_slots_m.is_some() {
            if let Some(s) = &weapon_slots
                && **text != *s
            {
                **text = s.clone();
            }
            // Switch-punch size pop: peaks when the weapon changes and eases
            // back quadratically to the base size over the pop window (faster
            // initial settle, zero slope as the timer drains to 0), with a
            // per-weapon pop depth (heavier weapons punch harder, SMG tighter).
            if let Some(mut f) = font {
                let next = FontSize::Px(weapon_slots_font_size_for_eased(
                    hud.weapon_slots_pop_timer,
                    &local.weapon.id,
                ));
                if f.font_size != next {
                    f.font_size = next;
                }
            }
            // Per-frame (not gated on the ~0.1 s text refresh) so the reload
            // amber and the per-weapon low-ammo pulse animate smoothly while
            // the strip stays cached.
            if let Some(mut c) = color {
                c.0 = weapon_slots_color_for(
                    local.reloading > 0.0,
                    low_ammo,
                    local.state.alive,
                    t,
                    &local.weapon.id,
                );
            }
        } else if grapple.is_some() {
            if let Some(s) = &grapple_line
                && **text != *s
            {
                **text = s.clone();
            }
            // Per-frame (not gated on the ~0.1 s text refresh) so the ready
            // breathing pulse and the rejection pulse animate smoothly while
            // the text stays cached.
            if let Some(mut c) = color {
                c.0 = grapple_line_color_at(
                    local.state.grapple.phase,
                    local.grapple_rejected_timer,
                    t,
                );
            }
        } else if hit.is_some() {
            show = show && show_hit;
            // Colour flash synced with the 0.1 s hit-confirm pop window:
            // warm gold crest back to white on body hits, hot orange back
            // to kill red on kill confirms, settling on the eased quadratic
            // curve (faster initial decline, zero slope at expiry).
            if let Some(mut c) = color {
                c.0 = hitmarker_flash_color_eased(local.hitmarker_timer, local.last_hit_killed);
            }
            // Weapon-punch style size pop: peak at hit confirm, settling
            // back to the base size on the eased quadratic curve over the
            // hitmarker window; the amplitude scales per weapon like the
            // crosshair tick pop, with kill confirms boosted by
            // `HIT_KILL_POP_BOOST`.
            if let Some(mut f) = font {
                let next = FontSize::Px(hitmarker_font_size_event_eased(
                    local.hitmarker_timer,
                    &local.weapon.id,
                    local.last_hit_killed,
                ));
                if f.font_size != next {
                    f.font_size = next;
                }
            }
        } else if hit_sub_m.is_some() {
            show = show && show_hit;
            if let Some(s) = &hit_sub
                && **text != *s
            {
                **text = s.clone();
            }
            if let Some(mut c) = color {
                c.0 = hit_sub_color(local.last_hit_killed);
            }
            // Matching weapon-punch size pop: the subline peaks with the
            // hitmarker, settles back to its base on the eased quadratic
            // curve over the same window, scales its amplitude per weapon the
            // same way and gets the same kill-confirm boost.
            if let Some(mut f) = font {
                let next = FontSize::Px(hit_sub_font_size_event_eased(
                    local.hitmarker_timer,
                    &local.weapon.id,
                    local.last_hit_killed,
                ));
                if f.font_size != next {
                    f.font_size = next;
                }
            }
        } else if countdown_m.is_some() {
            let cd_show = countdown.is_some();
            show = show && cd_show;
            if cd_show && hud.countdown_shown != countdown.unwrap_or(0) {
                hud.countdown_shown = countdown.unwrap_or(0);
                **text = countdown.unwrap().to_string();
                hud.countdown_pop_timer = COUNTDOWN_POP_S;
            }
            if !cd_show {
                hud.countdown_shown = u32::MAX;
                hud.countdown_pop_timer = 0.0;
            }
            // Tick-punch size pop: peaks when the displayed number changes
            // and settles back to the base size on the eased quadratic curve
            // over the pop window (faster drop after the tick, zero-slope
            // rest at expiry).
            if let Some(mut f) = font {
                let next = FontSize::Px(countdown_font_size_eased(hud.countdown_pop_timer));
                if f.font_size != next {
                    f.font_size = next;
                }
            }
            // Tick-punch colour flash: brightest right when the displayed tick
            // changes and settles back to the resting gold on the same eased
            // quadratic curve and pop window as the font size.
            if let Some(mut c) = color {
                c.0 = countdown_color_eased(hud.countdown_pop_timer);
            }
        } else if token.is_some() {
            if let Some(s) = &token_line
                && **text != *s
            {
                **text = s.clone();
            }
        } else if compass_m.is_some() {
            if let Some(s) = &compass
                && **text != *s
            {
                **text = s.clone();
            }
            // Per-frame so the outside-zone warning tint follows the zone
            // state and gently pulses while the cached strip text stays
            // unchanged.
            if let Some(mut c) = color {
                c.0 = compass_color_at(outside_zone, local.lobby_state == 2, t);
            }
        } else if status_m.is_some() {
            if let Some(s) = &status
                && **text != *s
            {
                **text = s.clone();
            }
            // Per-frame (not gated on the ~0.1 s text refresh) so the
            // low-zone-timer amber pulse animates smoothly while the text
            // stays cached; the pulsing outside-zone red warning still wins
            // and breathes in sync with the compass strip above.
            if let Some(mut c) = color {
                c.0 = status_color_live_at(outside_zone, local.lobby_state == 2, zone_remain, t);
            }
        } else if debug.is_some() {
            if let Some(s) = &debug_line
                && **text != *s
            {
                **text = s.clone();
            }
            show = show && hud.debug_visible;
        } else if death.is_some() {
            if let Some(s) = &death_line
                && **text != *s
            {
                **text = s.clone();
            }
            // Fade in from transparent over the first DEATH_FADE_S seconds
            // after death, with a gentle synchronized tint/alpha breathing
            // pulse layered on the fade envelope for the whole death screen.
            if let Some(mut c) = color {
                c.0 = death_text_color_at(hud.death_fade_timer, t);
            }
            // Start-punch size pop: peaks at death and settles back to the base
            // size over the death fade-in window on the eased quadratic runtime
            // curve (zero slope at the end); the legacy linear death_font_size
            // helper stays unchanged for compatibility and tests.
            if let Some(mut f) = font {
                let next = FontSize::Px(death_font_size_eased(hud.death_fade_timer));
                if f.font_size != next {
                    f.font_size = next;
                }
            }
            // Synced settle slide plus breathing scale: positive Y translation
            // moves the text down below its resting spot on screen (screen Y
            // grows downward), settling quadratically up to rest over the same
            // pop window via death_slide_px_eased (the legacy linear
            // death_slide_px helper stays unchanged for compatibility and
            // tests), while the scale breathes in sync with the tint/alpha
            // pulse (largest at the crest, smallest at the trough).
            if let Some(mut tr) = tr {
                let slide = death_slide_px_eased(hud.death_fade_timer);
                let target = Val2::new(Val::Px(0.0), Val::Px(slide));
                if tr.translation != target {
                    tr.translation = target;
                }
                let scale = Vec2::splat(death_text_breath_scale(t));
                if tr.scale != scale {
                    tr.scale = scale;
                }
            }
            show = show && death_line.is_some();
        } else if help.is_some() {
            if let Some(s) = &help_line
                && **text != *s
            {
                **text = s.clone();
            }
            show = show && hud.help_visible;
        }
        if let Some(mut v) = vis {
            *v = if show {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
    }

    // Scoreboard text write (only when rebuilt; the panel's Visibility is
    // already driven by the menu gate above).
    if let Some(s) = &scoreboard_line {
        for mut text in &mut panels_texts.p3() {
            if **text != *s {
                **text = s.clone();
            }
        }
    }
}

/// Remote-player nameplates: a fixed-size pure helper output per frame.
///
/// Each frame: sample `render_t = net.server_now_estimate()`, walk every
/// remote that has `health > 0`, a snapshot buffer and an interpolated feet
/// position (no early cap), anchor [`NAMEPLATE_HEIGHT_M`] above the feet,
/// project through the `WorldCamera` (logical viewport px in Bevy 0.20),
/// reject out-of-bounds/dead/far/behind-camera anchors via
/// [`nameplate_visible`], reject anchors whose camera ray hits world cover
/// via `world.grid.raycast` + [`nameplate_line_blocked`], and collect the
/// survivors as candidates. The pooled slots are then filled with the
/// nearest [`NAMEPLATE_SLOTS`] visible candidates via
/// [`nearest_nameplate_ids`] (distance ascending, ties by lower id), so
/// low-id remotes that are far, off-screen or occluded can no longer starve
/// nearer high-id players of a nameplate. Then one pass over the
/// pool writes `left`/`top`, colour ([`nameplate_color_at`] at the elapsed
/// `Time` on health / `cfg.max_health`, so low-HP labels pulse red-orange
/// while high/mid stay flat, with alpha faded by [`nameplate_far_alpha`]
/// through [`nameplate_with_alpha`]), visibility, and rebuilds the label string via
/// [`nameplate_label_with_shield`] (`#id  hp+shield  NNm` when shield > 0,
/// else `#id  hp  NNm`) only when the slot's id, health, shield or rounded
/// distance bucket changed. The whole pass hides the pool while a menu
/// is open or the HUD is hidden (same gate as the rest of the HUD) and
/// unless the match is live and the local player is alive
/// ([`nameplate_live_visible`]). No runtime spawn/despawn and
/// only one `format!` per changed label.
/// The single world camera (never the dedicated viewmodel camera).
type WorldCameraQuery<'w, 's> = Query<
    'w,
    's,
    (&'static Camera, &'static GlobalTransform),
    (With<WorldCamera>, Without<ViewmodelCamera>),
>;

/// Show the pooled cursor-unlocked resume hint only when the pure
/// [`resume_hint_visible`] rule holds; hides it otherwise (menu open, F10
/// HUD toggle off, cursor locked, not in a live match, or local player dead).
/// While visible its text colour breathes gently in alpha between
/// [`RESUME_HINT_PULSE_MIN_ALPHA`] and full opacity at
/// [`RESUME_HINT_PULSE_RATE`] rad/s via [`resume_hint_color`] evaluated at
/// the elapsed time (non-finite time falls back to full opacity). The colour
/// write also runs while hidden and is harmless there; the visibility rule
/// is unchanged.
fn update_resume_hint(
    time: Res<Time>,
    cam: Option<Res<CameraState>>,
    local: Option<Res<LocalPlayer>>,
    menu: Option<Res<crate::menu::MenuState>>,
    hud: Option<Res<HudState>>,
    mut hints: Query<(&mut Visibility, &mut TextColor), With<ResumeHint>>,
) {
    let menu_open = menu
        .as_deref()
        .is_some_and(|m| m.screen != crate::menu::MenuScreen::Hidden);
    let hud_hidden = hud.as_deref().is_some_and(|h| h.hud_hidden);
    let locked = cam.as_deref().is_none_or(|c| c.locked);
    let (live, alive) = local
        .as_deref()
        .map_or((false, false), |l| (l.lobby_state == 2, l.state.alive));
    let visible = resume_hint_visible(menu_open, hud_hidden, locked, live, alive);
    let color = resume_hint_color(time.elapsed_secs());
    for (mut vis, mut text_color) in &mut hints {
        *vis = if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        text_color.0 = color;
    }
}

/// Fill node + background colour of the pooled reload bar (never the root).
type ReloadBarFillQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Node, &'static mut BackgroundColor),
    (With<ReloadBarFill>, Without<ReloadBarRoot>),
>;

/// Show and fill the pooled reload progress bar: visible only when
/// [`reload_bar_visible`] holds, fill width `= reload_progress * 100%` and
/// fill colour lerped from [`RELOAD_BAR_COLOR`] toward
/// [`RELOAD_BAR_DONE_COLOR`] via [`reload_bar_fill_color`] as progress
/// approaches 1, with its RGB gently breathing in brightness via
/// [`reload_bar_live_color`] / [`reload_bar_breath_scale`] while visible.
/// When a visible reload finishes ([`reload_completed_edge`])
/// the bar flashes full at 100% in [`RELOAD_BAR_DONE_COLOR`] for a
/// per-weapon window ([`reload_flash_duration_for`], base
/// [`RELOAD_COMPLETE_FLASH_S`] for rifle/unknown/empty ids), alpha fading
/// linearly to zero via [`reload_flash_alpha_for`] /
/// [`reload_flash_color_for`]; the flash is armed only from the previous
/// frame's bar visibility (`HudState.reload_was_visible`), so opening a menu,
/// the F10 HUD toggle, death or leaving the live match hides the bar and
/// clears the flash. Hides and resets the fill to 0% / start colour
/// otherwise. Uses `Option` resources so bare test Apps never panic.
fn update_reload_bar(
    time: Res<Time>,
    local: Option<Res<LocalPlayer>>,
    menu: Option<Res<crate::menu::MenuState>>,
    mut hud: Option<ResMut<HudState>>,
    mut roots: Query<&mut Visibility, (With<ReloadBarRoot>, Without<ReloadBarFill>)>,
    mut fills: ReloadBarFillQuery,
) {
    let menu_open = menu
        .as_deref()
        .is_some_and(|m| m.screen != crate::menu::MenuScreen::Hidden);
    let hud_hidden = hud.as_deref().is_some_and(|h| h.hud_hidden);
    let (live, alive, reloading, reload_s) =
        local.as_deref().map_or((false, false, 0.0, 0.0), |l| {
            (
                l.lobby_state == 2,
                l.state.alive,
                l.reloading,
                l.weapon.reload_s,
            )
        });
    let weapon_id = local.as_deref().map_or("", |l| l.weapon.id.as_str());
    let visible = reload_bar_visible(live, alive, reloading, reload_s, menu_open, hud_hidden);
    let dt = time.delta_secs();
    let mut flash_timer = 0.0;
    if let Some(h) = hud.as_deref_mut() {
        let prev_visible = h.reload_was_visible;
        if reload_completed_edge(prev_visible, live, alive, reloading, menu_open, hud_hidden) {
            h.reload_flash_timer = reload_flash_duration_for(weapon_id);
        }
        if dt.is_finite() && dt > 0.0 {
            h.reload_flash_timer = (h.reload_flash_timer - dt).max(0.0);
        } else if !h.reload_flash_timer.is_finite() {
            h.reload_flash_timer = 0.0;
        }
        h.reload_was_visible = visible;
        flash_timer = h.reload_flash_timer;
    }
    let flash = reload_flash_alpha_for(flash_timer, weapon_id);
    let show = visible || flash > 0.0;
    let progress = if visible {
        reload_progress(reloading, reload_s)
    } else if flash > 0.0 {
        1.0
    } else {
        0.0
    };
    for mut vis in &mut roots {
        *vis = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    for (mut node, mut bg) in &mut fills {
        let pct = if progress.is_finite() {
            progress.clamp(0.0, 1.0) * 100.0
        } else {
            0.0
        };
        node.width = Val::Percent(pct);
        // Visible reload frames heat the fill up toward bright pale gold and
        // gently breathe its brightness; flash-only frames show the faded done
        // colour at 100%; fully hidden frames reset progress to 0.0 (warm
        // start amber).
        bg.0 = if !visible && flash > 0.0 {
            reload_flash_color_for(flash_timer, weapon_id)
        } else {
            reload_bar_live_color(progress, time.elapsed_secs())
        };
    }
}

#[allow(clippy::too_many_arguments)] // Bevy system params (ECS-injected)
fn update_nameplates(
    time: Res<Time>,
    net: Res<NetClient>,
    remotes: Res<RemotePlayers>,
    world: Res<LocalWorld>,
    menu: Option<Res<crate::menu::MenuState>>,
    hud: Option<Res<HudState>>,
    local: Option<Res<LocalPlayer>>,
    cameras: WorldCameraQuery,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut slots: Query<(
        &NameplateSlot,
        &mut Text,
        &mut TextColor,
        &mut Node,
        &mut Visibility,
    )>,
    mut text_cache: Local<[NameplateTextCache; NAMEPLATE_SLOTS]>,
) {
    let t = time.elapsed_secs();
    let menu_open = menu
        .as_deref()
        .is_some_and(|m| m.screen != crate::menu::MenuScreen::Hidden);
    // Same combined gate as the rest of the HUD: nameplates also hide while
    // the F10 toggle has the HUD off (HudState may be absent, so tolerate it).
    let hud_hidden = hud.as_deref().is_some_and(|h| h.hud_hidden);
    // Live match (lobby_state == 2) and local player alive; LocalPlayer may be
    // absent early, in which case nameplates stay hidden.
    let live = local
        .as_deref()
        .is_some_and(|l| nameplate_live_visible(l.lobby_state, l.state.alive));
    let mut placed: [Option<NameplatePlacement>; NAMEPLATE_SLOTS] = [None; NAMEPLATE_SLOTS];
    if hud_visible(!menu_open, hud_hidden)
        && live
        && let Ok((camera, cam_xf)) = cameras.single()
        && let Ok(window) = windows.single()
    {
        let w = window.width();
        let h = window.height();
        let cam_pos = cam_xf.translation();
        let render_t = net.server_now_estimate();
        let ids: Vec<u16> = remotes
            .health
            .iter()
            .filter(|(_, hp)| **hp > 0)
            .map(|(id, _)| *id)
            .filter(|id| remotes.buffers.contains_key(id))
            .collect();
        // Check every qualifying remote (no early slot cap here): far,
        // off-screen or occluded low-id remotes must not starve nearer
        // high-id players. The slot cap is applied after visibility/LOS.
        let mut candidates: Vec<NameplateCandidate> = Vec::new();
        for id in ids {
            let Some(&hp) = remotes.health.get(&id) else {
                continue;
            };
            if hp == 0 {
                continue;
            }
            let shield = remotes.shield.get(&id).copied().unwrap_or(0);
            let Some(buf) = remotes.buffers.get(&id) else {
                continue;
            };
            let Some(feet) = buf.sample_at(render_t, INTERP_DELAY_S) else {
                continue;
            };
            let anchor = nameplate_anchor(feet);
            let dist = anchor.distance(cam_pos);
            if !dist.is_finite() {
                continue;
            }
            let Ok(screen) = camera.world_to_viewport(cam_xf, anchor) else {
                continue;
            };
            if !nameplate_visible(screen.x, screen.y, w, h, true, dist) {
                continue;
            }
            // Voxel DDA from the camera to the nameplate anchor: hidden behind
            // cover. The margin keeps the target's own head voxels from
            // hiding the plate.
            let dir = (anchor - cam_pos) / dist;
            let blocked = world.grid.raycast(cam_pos, dir, dist).map(|h| h.dist);
            if nameplate_line_blocked(blocked, dist) {
                continue;
            }
            let (left, top) = nameplate_top_left(screen.x, screen.y);
            candidates.push(NameplateCandidate {
                id,
                hp,
                shield,
                dist,
                left,
                top,
            });
        }
        let pairs: Vec<(u16, f32)> = candidates.iter().map(|c| (c.id, c.dist)).collect();
        let chosen = nearest_nameplate_ids(&pairs, NAMEPLATE_SLOTS);
        for (slot, id) in chosen.iter().enumerate() {
            let Some(c) = candidates.iter().find(|c| c.id == *id) else {
                continue;
            };
            let hp_frac = frac(c.hp as f32, world.cfg.max_health);
            placed[slot] = Some(NameplatePlacement {
                id: c.id,
                hp: c.hp,
                shield: c.shield,
                bucket: nameplate_distance_bucket(c.dist),
                left: c.left,
                top: c.top,
                color: nameplate_with_alpha(
                    nameplate_color_at(hp_frac, t),
                    nameplate_far_alpha(c.dist),
                ),
            });
        }
    }
    for (slot, mut text, mut color, mut node, mut vis) in &mut slots {
        let idx = slot.0;
        if idx >= NAMEPLATE_SLOTS {
            *vis = Visibility::Hidden;
            continue;
        }
        if let Some(p) = placed[idx] {
            node.left = Val::Px(p.left);
            node.top = Val::Px(p.top);
            color.0 = p.color;
            let cache = &mut text_cache[idx];
            if !cache.valid
                || cache.id != p.id
                || cache.hp != p.hp
                || cache.shield != p.shield
                || cache.bucket != p.bucket
            {
                text.0 = nameplate_label_with_shield(p.id, p.hp, p.shield, p.bucket);
                *cache = NameplateTextCache {
                    id: p.id,
                    hp: p.hp,
                    shield: p.shield,
                    bucket: p.bucket,
                    valid: true,
                };
            }
            *vis = Visibility::Visible;
        } else {
            text_cache[idx].valid = false;
            *vis = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frac_clamps_and_guards() {
        assert!((frac(50.0, 100.0) - 0.5).abs() < 1e-6);
        assert_eq!(frac(150.0, 100.0), 1.0);
        assert_eq!(frac(-5.0, 100.0), 0.0);
        assert_eq!(frac(10.0, 0.0), 0.0);
        assert_eq!(frac(f32::NAN, 100.0), 0.0);
    }

    #[test]
    fn ghost_holds_then_drains() {
        let mut g = GhostBar::default();
        g.step(1.0, 0.016);
        assert!((g.value - 1.0).abs() < 1e-6);
        // Damage drop: value holds during the delay window.
        g.step(0.5, 0.1);
        assert!((g.value - 1.0).abs() < 1e-6, "held:value={}", g.value);
        g.step(0.5, 0.3);
        assert!((g.value - 1.0).abs() < 1e-6, "held:value={}", g.value);
        // After delay expires it drains toward target, never below.
        for _ in 0..40 {
            g.step(0.5, 0.1);
        }
        assert!((g.value - 0.5).abs() < 1e-6, "drained:value={}", g.value);
        // Heal snaps ghost up immediately.
        g.step(0.9, 0.016);
        assert!((g.value - 0.9).abs() < 1e-6);
    }

    #[test]
    fn compass_cardinals() {
        // yaw 0 faces -Z = North.
        assert!(
            compass_line(0.0).starts_with("N 000"),
            "{}",
            compass_line(0.0)
        );
        // yaw -90deg faces +X = East (mouse right decreases yaw).
        let east = compass_line(-std::f32::consts::FRAC_PI_2);
        assert!(east.starts_with("E 090"), "{east}");
        let south = compass_line(std::f32::consts::PI);
        assert!(south.starts_with("S 180"), "{south}");
        let west = compass_line(std::f32::consts::FRAC_PI_2);
        assert!(west.starts_with("W 270"), "{west}");
    }

    #[test]
    fn zone_remaining_wraps_each_interval() {
        assert!((zone_remaining(0.0, 90.0) - 90.0).abs() < 1e-6);
        assert!((zone_remaining(45.0, 90.0) - 45.0).abs() < 1e-6);
        assert!((zone_remaining(95.0, 90.0) - 85.0).abs() < 1e-6);
        assert_eq!(zone_remaining(10.0, 0.0), 0.0);
        assert_eq!(zone_remaining(-5.0, 90.0), 90.0);
    }

    #[test]
    fn vignette_bounds() {
        assert_eq!(vignette_alpha(1.0, 0.0, 0.0), 0.0);
        assert_eq!(vignette_alpha(0.0, 0.0, 1.0), 0.0, "dead: no pulse");
        let flashed = vignette_alpha(1.0, 1.0, 0.0);
        assert!((flashed - 0.35).abs() < 1e-6);
        for t in [0.0f32, 0.7, 1.3, 2.9, 10.0] {
            let a = vignette_alpha(0.1, 0.0, t);
            assert!(a > 0.05 && a <= 0.5, "low-hp pulse t={t} a={a}");
        }
    }

    #[test]
    fn countdown_clamps() {
        assert_eq!(countdown_num(0.0, COUNTDOWN_S), 3);
        assert_eq!(countdown_num(0.5, COUNTDOWN_S), 3);
        assert_eq!(countdown_num(1.2, COUNTDOWN_S), 2);
        assert_eq!(countdown_num(2.9, COUNTDOWN_S), 1);
        assert_eq!(countdown_num(99.0, COUNTDOWN_S), 1);
    }

    #[test]
    fn countdown_font_size_pops_and_decays() {
        // Non-positive and non-finite timers rest at the base 92 px size.
        for t in [
            0.0f32,
            -0.0,
            -0.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let s = countdown_font_size(t);
            assert_eq!(s, COUNTDOWN_BASE_FONT_PX, "timer={t} size={s}");
            assert_eq!(s, 92.0, "timer={t} size={s}");
        }
        // Peak pop right at the full pop window: 92 * 1.22 = 112.24 px.
        let peak = 92.0 * 1.22;
        let full = countdown_font_size(COUNTDOWN_POP_S);
        assert!((full - peak).abs() < 1e-4, "full={full}");
        // Halfway through the window: 92 * 1.11 = 102.12 px.
        let half = countdown_font_size(COUNTDOWN_POP_S * 0.5);
        assert!((half - 92.0 * 1.11).abs() < 1e-4, "half={half}");
        // Timers beyond the window clamp to the same peak.
        let long = countdown_font_size(COUNTDOWN_POP_S * 2.0);
        assert!((long - peak).abs() < 1e-4, "long={long}");
        // Sweep the whole decay window: finite, bounded, non-decreasing in
        // the timer and deterministic.
        let mut prev = countdown_font_size(0.0);
        for i in 0..=100 {
            let t = COUNTDOWN_POP_S * i as f32 / 100.0;
            let s = countdown_font_size(t);
            assert!(s.is_finite(), "timer={t} size={s}");
            assert!(
                (92.0 - 1e-5..=112.24 + 1e-5).contains(&s),
                "timer={t} size={s} outside 92.0..=112.24"
            );
            assert!(s >= prev, "timer={t}: {s} below {prev}");
            assert_eq!(s, countdown_font_size(t), "timer={t} not deterministic");
            prev = s;
        }
        // Constants are sane.
        let base = COUNTDOWN_BASE_FONT_PX;
        let amp = COUNTDOWN_POP_SCALE_AMP;
        let pop = COUNTDOWN_POP_S;
        let total = COUNTDOWN_S;
        assert!(base.is_finite() && base > 0.0);
        assert!(amp.is_finite() && amp > 0.0);
        assert!(amp < 1.0);
        assert!(pop.is_finite() && pop > 0.0);
        assert!(pop < 1.0, "pop ends before the next one-second tick");
        assert_eq!(total, 3.0, "countdown length unchanged");
    }

    #[test]
    fn countdown_font_size_matches_spawn_base() {
        // Spawn size in `spawn_hud` is `COUNTDOWN_BASE_FONT_PX`.
        assert_eq!(COUNTDOWN_BASE_FONT_PX, 92.0);
        assert_eq!(countdown_font_size(0.0), COUNTDOWN_BASE_FONT_PX);
        // Strictly larger at full pop strength than mid-window, and strictly
        // larger mid-window than at rest.
        assert!(countdown_font_size(COUNTDOWN_POP_S) > countdown_font_size(COUNTDOWN_POP_S * 0.5));
        assert!(countdown_font_size(COUNTDOWN_POP_S * 0.5) > countdown_font_size(0.0));
        // 0.25 s pop window: ends well before the next one-second tick.
        assert_eq!(COUNTDOWN_POP_S, 0.25);
        // The big centre countdown peak stays the largest pop in the HUD.
        let peak = countdown_font_size(COUNTDOWN_POP_S);
        assert!((peak - 112.24).abs() < 1e-4, "peak={peak}");
        assert!(
            peak > 45.9,
            "countdown peak {peak} should exceed hitmarker 45.9"
        );
    }

    #[test]
    fn countdown_color_pops_and_guards() {
        let base = COUNTDOWN_BASE_RGB;
        let crest = COUNTDOWN_POP_CREST_RGB;
        let base_rgb = [0.95f32, 0.85, 0.40];
        let crest_rgb = [1.0f32, 0.97, 0.72];
        for c in 0..3 {
            assert!(
                (base[c] - base_rgb[c]).abs() < 1e-6,
                "base[{c}]={}",
                base[c]
            );
            assert!(
                (crest[c] - crest_rgb[c]).abs() < 1e-6,
                "crest[{c}]={}",
                crest[c]
            );
            assert!(
                base[c].is_finite() && (0.0..=1.0).contains(&base[c]),
                "base[{c}]={}",
                base[c]
            );
            assert!(
                crest[c].is_finite() && (0.0..=1.0).contains(&crest[c]),
                "crest[{c}]={}",
                crest[c]
            );
            assert!(crest[c] >= base[c], "crest below base at channel {c}");
        }
        // Non-positive and non-finite timers rest at the base gold.
        for bad in [0.0f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = countdown_color(bad).to_srgba();
            assert!((c.red - base[0]).abs() < 1e-6, "timer={bad} red={}", c.red);
            assert!(
                (c.green - base[1]).abs() < 1e-6,
                "timer={bad} green={}",
                c.green
            );
            assert!(
                (c.blue - base[2]).abs() < 1e-6,
                "timer={bad} blue={}",
                c.blue
            );
            assert!(
                (c.alpha - 1.0).abs() < 1e-6,
                "timer={bad} alpha={}",
                c.alpha
            );
        }
        // Full pop window reaches the warm-white crest.
        let full = countdown_color(COUNTDOWN_POP_S).to_srgba();
        assert!((full.red - crest[0]).abs() < 1e-5, "full red={}", full.red);
        assert!(
            (full.green - crest[1]).abs() < 1e-5,
            "full green={}",
            full.green
        );
        assert!(
            (full.blue - crest[2]).abs() < 1e-5,
            "full blue={}",
            full.blue
        );
        // Halfway through the window hits the exact midpoint colour.
        let half = countdown_color(COUNTDOWN_POP_S * 0.5).to_srgba();
        let mid = [0.975f32, 0.91, 0.56];
        assert!((half.red - mid[0]).abs() < 1e-5, "half red={}", half.red);
        assert!(
            (half.green - mid[1]).abs() < 1e-5,
            "half green={}",
            half.green
        );
        assert!((half.blue - mid[2]).abs() < 1e-5, "half blue={}", half.blue);
        // Timers beyond the window clamp at the crest.
        let long = countdown_color(COUNTDOWN_POP_S * 2.0).to_srgba();
        assert!((long.red - crest[0]).abs() < 1e-5, "long red={}", long.red);
        assert!(
            (long.green - crest[1]).abs() < 1e-5,
            "long green={}",
            long.green
        );
        assert!(
            (long.blue - crest[2]).abs() < 1e-5,
            "long blue={}",
            long.blue
        );
        // Sweep the decay window: finite, opaque, bounded between base and
        // crest, non-decreasing in the timer and deterministic.
        let pop = COUNTDOWN_POP_S;
        let mut prev = countdown_color(0.0).to_srgba();
        for i in 0..=100 {
            let t = pop * 1.5 * i as f32 / 100.0;
            let c = countdown_color(t).to_srgba();
            assert!(
                c.red.is_finite() && c.green.is_finite() && c.blue.is_finite(),
                "timer={t} non-finite colour"
            );
            assert!((c.alpha - 1.0).abs() < 1e-6, "timer={t} alpha={}", c.alpha);
            let chans = [
                (c.red, base[0], crest[0]),
                (c.green, base[1], crest[1]),
                (c.blue, base[2], crest[2]),
            ];
            for (ch, b, k) in chans {
                let lo = b.min(k) - 1e-5;
                let hi = b.max(k) + 1e-5;
                assert!((lo..=hi).contains(&ch), "timer={t} channel {ch}");
            }
            assert!(c.red >= prev.red, "timer={t} red went backwards");
            assert!(c.green >= prev.green, "timer={t} green went backwards");
            assert!(c.blue >= prev.blue, "timer={t} blue went backwards");
            let again = countdown_color(t).to_srgba();
            assert_eq!(c.red, again.red, "timer={t} red not deterministic");
            assert_eq!(c.green, again.green, "timer={t} green not deterministic");
            assert_eq!(c.blue, again.blue, "timer={t} blue not deterministic");
            prev = c;
        }
    }

    #[test]
    fn countdown_color_windows_match_font_pop() {
        let pop = COUNTDOWN_POP_S;
        let base = COUNTDOWN_BASE_RGB;
        let crest = COUNTDOWN_POP_CREST_RGB;
        let base_px = COUNTDOWN_BASE_FONT_PX;
        assert!((pop - 0.25).abs() < 1e-6, "pop window={pop}");
        // At rest both the colour and font size sit at their base values.
        let rest = countdown_color(0.0).to_srgba();
        assert!((rest.red - base[0]).abs() < 1e-6, "rest red={}", rest.red);
        assert!(
            (rest.green - base[1]).abs() < 1e-6,
            "rest green={}",
            rest.green
        );
        assert!(
            (rest.blue - base[2]).abs() < 1e-6,
            "rest blue={}",
            rest.blue
        );
        assert!((rest.alpha - 1.0).abs() < 1e-6, "rest alpha={}", rest.alpha);
        let rest_px = countdown_font_size(0.0);
        assert_eq!(rest_px, base_px);
        assert!((rest_px - 92.0).abs() < 1e-6, "rest px={rest_px}");
        // At full pop both reach their peak.
        let full = countdown_color(pop).to_srgba();
        assert!((full.red - crest[0]).abs() < 1e-5, "full red={}", full.red);
        assert!(
            (full.green - crest[1]).abs() < 1e-5,
            "full green={}",
            full.green
        );
        assert!(
            (full.blue - crest[2]).abs() < 1e-5,
            "full blue={}",
            full.blue
        );
        let full_px = countdown_font_size(pop);
        assert!((full_px - 112.24).abs() < 1e-4, "full px={full_px}");
        // At half pop both sit at their midpoints.
        let half = countdown_color(pop * 0.5).to_srgba();
        let mid = [0.975f32, 0.91, 0.56];
        assert!((half.red - mid[0]).abs() < 1e-5, "half red={}", half.red);
        assert!(
            (half.green - mid[1]).abs() < 1e-5,
            "half green={}",
            half.green
        );
        assert!((half.blue - mid[2]).abs() < 1e-5, "half blue={}", half.blue);
        let half_px = countdown_font_size(pop * 0.5);
        assert!((half_px - 102.12).abs() < 1e-4, "half px={half_px}");
        // Over-long timers clamp both to their peaks.
        let long = countdown_color(pop * 2.0).to_srgba();
        assert!((long.red - crest[0]).abs() < 1e-5, "long red={}", long.red);
        assert!(
            (long.green - crest[1]).abs() < 1e-5,
            "long green={}",
            long.green
        );
        assert!(
            (long.blue - crest[2]).abs() < 1e-5,
            "long blue={}",
            long.blue
        );
        let long_px = countdown_font_size(pop * 2.0);
        assert!((long_px - 112.24).abs() < 1e-4, "long px={long_px}");
        // Both helpers are deterministic at every sampled point.
        for i in 0..=10 {
            let t = pop * i as f32 / 10.0;
            let a = countdown_color(t).to_srgba();
            let b = countdown_color(t).to_srgba();
            assert_eq!(a.red, b.red, "timer={t} red not deterministic");
            assert_eq!(a.green, b.green, "timer={t} green not deterministic");
            assert_eq!(a.blue, b.blue, "timer={t} blue not deterministic");
            let f = countdown_font_size(t);
            assert_eq!(
                f,
                countdown_font_size(t),
                "timer={t} font size not deterministic"
            );
        }
    }

    #[test]
    fn countdown_eased_pop_helpers_settle_quadratically() {
        let s = COUNTDOWN_POP_S;
        let base_px = COUNTDOWN_BASE_FONT_PX;
        let amp = COUNTDOWN_POP_SCALE_AMP;
        let base_rgb = COUNTDOWN_BASE_RGB;
        let crest_rgb = COUNTDOWN_POP_CREST_RGB;
        assert!((s - 0.25).abs() < 1e-6, "pop window {s} != 0.25");
        assert!((base_px - 92.0).abs() < 1e-4, "base px {base_px} != 92.0");
        assert!((amp - 0.22).abs() < 1e-6, "amp {amp} != 0.22");
        assert!(
            (crest_rgb[1] - base_rgb[1]).abs() > 1e-3,
            "green channel must differ between base and crest"
        );
        // Non-finite, non-positive and zero timers rest at base size/colour.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.05] {
            let size = countdown_font_size_eased(bad);
            assert_eq!(size, base_px, "timer={bad} size={size}");
            let c = countdown_color_eased(bad).to_srgba();
            for (idx, ch) in [c.red, c.green, c.blue].into_iter().enumerate() {
                assert!(
                    (ch - base_rgb[idx]).abs() < 1e-6,
                    "timer={bad} channel {idx} = {ch} != {}",
                    base_rgb[idx]
                );
            }
            assert!(
                (c.alpha - 1.0).abs() < 1e-6,
                "timer={bad} alpha={}",
                c.alpha
            );
        }
        // Full timer and over-long clamped timers hit the 112.24 px peak and
        // crest colour exactly.
        for timer in [s, s * 2.0] {
            let size = countdown_font_size_eased(timer);
            let want_px = base_px * (1.0 + amp);
            assert!(
                (size - want_px).abs() < 1e-3,
                "timer={timer} size={size} != {want_px}"
            );
            assert!(
                (size - 112.24).abs() < 1e-3,
                "timer={timer} size={size} != 112.24"
            );
            let c = countdown_color_eased(timer).to_srgba();
            for (idx, ch) in [c.red, c.green, c.blue].into_iter().enumerate() {
                assert!(
                    (ch - crest_rgb[idx]).abs() < 1e-5,
                    "timer={timer} channel {idx} = {ch} != {}",
                    crest_rgb[idx]
                );
            }
            assert!(
                (c.alpha - 1.0).abs() < 1e-6,
                "timer={timer} alpha={}",
                c.alpha
            );
        }
        // Quadratic ease: at t = 0.5 the factor is 0.25 (97.06 px), at
        // t = 0.25 it is 0.0625 (93.265 px) and at t = 0.75 it is 0.5625
        // (103.385 px); each colour channel interpolates by the same factor.
        for (frac, ease) in [(0.5_f32, 0.25_f32), (0.25, 0.0625), (0.75, 0.5625)] {
            let timer = s * frac;
            let size = countdown_font_size_eased(timer);
            let want_px = base_px * (1.0 + amp * ease);
            assert!(
                (size - want_px).abs() < 1e-3,
                "frac={frac} size={size} != {want_px}"
            );
            let c = countdown_color_eased(timer).to_srgba();
            for (idx, ch) in [c.red, c.green, c.blue].into_iter().enumerate() {
                let b = base_rgb[idx];
                let cr = crest_rgb[idx];
                let want_ch = b + (cr - b) * ease;
                assert!(
                    (ch - want_ch).abs() < 1e-5,
                    "frac={frac} channel {idx} = {ch} != {want_ch}"
                );
            }
            assert!(
                (c.alpha - 1.0).abs() < 1e-6,
                "frac={frac} alpha={}",
                c.alpha
            );
        }
        let half_px = countdown_font_size_eased(s * 0.5);
        assert!((half_px - 97.06).abs() < 1e-3, "half px={half_px} != 97.06");
        let quarter_px = countdown_font_size_eased(s * 0.25);
        assert!(
            (quarter_px - 93.265).abs() < 1e-3,
            "quarter px={quarter_px} != 93.265"
        );
        let three_quarter_px = countdown_font_size_eased(s * 0.75);
        assert!(
            (three_quarter_px - 103.385).abs() < 1e-3,
            "three-quarter px={three_quarter_px} != 103.385"
        );
        // 100-sample ascending sweep over the window: finite, non-decreasing,
        // bounded between rest and peak, never above the legacy linear curve,
        // opaque and bounded per channel, deterministic.
        let cap_px = base_px * (1.0 + amp);
        let mut prev = countdown_font_size_eased(0.0);
        for i in 0..100 {
            let timer = s * i as f32 / 99.0;
            let size = countdown_font_size_eased(timer);
            assert!(size.is_finite(), "timer={timer} size={size}");
            assert!(
                size >= prev - 1e-4,
                "timer={timer}: {size} below previous {prev}"
            );
            assert!(
                (base_px - 1e-4..=cap_px + 1e-4).contains(&size),
                "timer={timer} size={size} outside {base_px}..={cap_px}"
            );
            assert!(
                size <= countdown_font_size(timer) + 1e-4,
                "timer={timer}: eased {size} above legacy {}",
                countdown_font_size(timer)
            );
            assert_eq!(
                size.to_bits(),
                countdown_font_size_eased(timer).to_bits(),
                "timer={timer} size not deterministic"
            );
            prev = size;
            let c = countdown_color_eased(timer).to_srgba();
            assert!(
                (c.alpha - 1.0).abs() < 1e-6,
                "timer={timer} alpha={}",
                c.alpha
            );
            for (idx, ch) in [c.red, c.green, c.blue].into_iter().enumerate() {
                let lo = base_rgb[idx].min(crest_rgb[idx]) - 1e-5;
                let hi = base_rgb[idx].max(crest_rgb[idx]) + 1e-5;
                assert!(
                    (lo..=hi).contains(&ch),
                    "timer={timer} channel {idx} = {ch} outside {lo}..={hi}"
                );
            }
            let again = countdown_color_eased(timer).to_srgba();
            assert_eq!(c.red.to_bits(), again.red.to_bits());
            assert_eq!(c.green.to_bits(), again.green.to_bits());
            assert_eq!(c.blue.to_bits(), again.blue.to_bits());
            assert_eq!(c.alpha.to_bits(), again.alpha.to_bits());
        }
        // Size and green-channel progress move in lockstep on the eased curve.
        for timer in [s * 0.2, s * 0.5, s * 0.8] {
            let size = countdown_font_size_eased(timer);
            let c = countdown_color_eased(timer).to_srgba();
            let size_progress = (size - base_px) / (base_px * amp);
            let colour_progress = (c.green - base_rgb[1]) / (crest_rgb[1] - base_rgb[1]);
            assert!(
                (size_progress - colour_progress).abs() < 1e-4,
                "timer={timer} size progress {size_progress} != colour progress {colour_progress}"
            );
        }
    }

    #[test]
    fn countdown_eased_matches_legacy_at_ends_and_settles_faster() {
        let s = COUNTDOWN_POP_S;
        let base_px = COUNTDOWN_BASE_FONT_PX;
        let base_rgb = COUNTDOWN_BASE_RGB;
        let crest_rgb = COUNTDOWN_POP_CREST_RGB;
        // Rest and full-pop (plus over-long clamped) endpoints match legacy.
        for timer in [0.0f32, -0.05, s, s * 2.0] {
            let eased = countdown_font_size_eased(timer);
            let legacy = countdown_font_size(timer);
            assert!(
                (eased - legacy).abs() < 1e-4,
                "timer={timer} eased {eased} != legacy {legacy}"
            );
            let ce = countdown_color_eased(timer).to_srgba();
            let cl = countdown_color(timer).to_srgba();
            for (idx, (e, l)) in [ce.red, ce.green, ce.blue]
                .into_iter()
                .zip([cl.red, cl.green, cl.blue])
                .enumerate()
            {
                assert!(
                    (e - l).abs() < 1e-5,
                    "timer={timer} channel {idx} eased {e} != legacy {l}"
                );
            }
        }
        // Inside the window the eased curves sit below the legacy linear ones
        // and therefore settle closer to rest faster, while staying above
        // rest and bounded between base and crest.
        for timer in [s * 0.25, s * 0.5, s * 0.75] {
            let eased = countdown_font_size_eased(timer);
            let legacy = countdown_font_size(timer);
            assert!(
                eased <= legacy - 1e-3,
                "timer={timer} eased {eased} not below legacy {legacy}"
            );
            assert!(
                eased >= base_px - 1e-4,
                "timer={timer} eased {eased} below base {base_px}"
            );
            let ce = countdown_color_eased(timer).to_srgba();
            let cl = countdown_color(timer).to_srgba();
            for (idx, (e, l)) in [ce.red, ce.green, ce.blue]
                .into_iter()
                .zip([cl.red, cl.green, cl.blue])
                .enumerate()
            {
                let b = base_rgb[idx];
                let cr = crest_rgb[idx];
                if (cr - b).abs() > 0.05 {
                    assert!(
                        (e - b).abs() <= (l - b).abs() - 1e-4,
                        "timer={timer} channel {idx}: eased {e} not closer to base {b} than legacy {l}"
                    );
                    let lo = b.min(cr);
                    let hi = b.max(cr);
                    assert!(
                        (lo..=hi).contains(&e),
                        "timer={timer} channel {idx} = {e} outside {lo}..={hi}"
                    );
                }
            }
        }
        // Deterministic bit-for-bit at a probe inside the window.
        let probe = s * 0.3;
        let size_bits = countdown_font_size_eased(probe).to_bits();
        let colour_bits = countdown_color_eased(probe).to_srgba();
        for _ in 0..3 {
            assert_eq!(countdown_font_size_eased(probe).to_bits(), size_bits);
            let again = countdown_color_eased(probe).to_srgba();
            assert_eq!(again.red.to_bits(), colour_bits.red.to_bits());
            assert_eq!(again.green.to_bits(), colour_bits.green.to_bits());
            assert_eq!(again.blue.to_bits(), colour_bits.blue.to_bits());
            assert_eq!(again.alpha.to_bits(), colour_bits.alpha.to_bits());
        }
    }

    #[test]
    fn status_and_alive() {
        assert_eq!(alive_count(4, true), 5);
        assert_eq!(alive_count(4, false), 4);
        assert_eq!(format_status(1, 0.0, 200.0, 1, 0, 0), "MATCH STARTING");
        assert_eq!(format_status(3, 0.0, 200.0, 1, 0, 0), "MATCH ENDED");
        assert_eq!(
            format_status(2, 83.0, 150.0, 7, 20, 20),
            "ZONE 1:23 | R150m | ALIVE 7/20"
        );
        assert_eq!(format_status(0, 0.0, 200.0, 0, 20, 3), "LOBBY 3/20 READY");
    }

    #[test]
    fn feed_caps_at_max() {
        let mut feed = VecDeque::new();
        let kind_for = |i: usize| {
            if i.is_multiple_of(2) {
                FeedKind::OwnKill
            } else {
                FeedKind::Elimination
            }
        };
        for i in 0..(FEED_MAX + 3) {
            feed_push(&mut feed, kind_for(i), format!("m{i}"));
        }
        assert_eq!(feed.len(), FEED_MAX);
        let newest = FEED_MAX + 2;
        let (front_kind, front_msg, front_age) = feed.front().unwrap();
        assert_eq!(*front_kind, kind_for(newest));
        assert_eq!(*front_msg, format!("m{newest}"));
        assert_eq!(*front_age, 0.0);
        // Every surviving entry keeps the kind it was pushed with.
        for (kind, msg, _) in &feed {
            let i: usize = msg[1..].parse().unwrap();
            assert_eq!(*kind, kind_for(i), "kind lost for {msg}");
        }
        // Push order is newest-first.
        let msgs: Vec<&str> = feed.iter().map(|(_, m, _)| m.as_str()).collect();
        assert_eq!(msgs, ["m7", "m6", "m5", "m4", "m3"]);
    }

    #[test]
    fn feed_color_is_distinct_and_finite() {
        let own = feed_color(FeedKind::OwnKill).to_srgba();
        let elim = feed_color(FeedKind::Elimination).to_srgba();
        let pick = feed_color(FeedKind::Pickup).to_srgba();
        for c in [own, elim, pick] {
            for ch in [c.red, c.green, c.blue, c.alpha] {
                assert!(ch.is_finite() && (0.0..=1.0).contains(&ch), "{c:?}");
            }
        }
        for (a, b, la, lb) in [
            (own, elim, "own", "elim"),
            (own, pick, "own", "pick"),
            (elim, pick, "elim", "pick"),
        ] {
            assert!(
                a.red != b.red || a.green != b.green || a.blue != b.blue,
                "kinds must be visually distinguishable: {la} {a:?} vs {lb} {b:?}"
            );
        }
        // Own kill: warm gold (red and green well above blue).
        assert!(own.red > own.blue && own.green > own.blue, "{own:?}");
        assert!(own.red >= own.green, "gold should lean red-orange: {own:?}");
        // Elimination: muted red (red leads, green at least blue, not garish).
        assert!(elim.red > elim.green && elim.green >= elim.blue, "{elim:?}");
        assert!(
            elim.red < 1.0,
            "elimination colour should stay muted: {elim:?}"
        );
        // Pickup: bright cyan (blue leads, green above red).
        assert!(pick.blue >= pick.green && pick.green > pick.red, "{pick:?}");
    }

    #[test]
    fn pickup_feed_line_rules() {
        // A new accepted pickup yields the line and the seen counter.
        assert_eq!(
            pickup_feed_line(1, 0, "Ripper SMG"),
            Some((1, "Picked up Ripper SMG".to_string()))
        );
        // Unchanged counter (including first frame 0 == 0) or empty name:
        // nothing is pushed.
        assert_eq!(pickup_feed_line(0, 0, "x"), None);
        assert_eq!(pickup_feed_line(5, 5, "x"), None);
        assert_eq!(pickup_feed_line(2, 1, ""), None);
        // Multiple bumps between frames still collapse into one line.
        assert_eq!(
            pickup_feed_line(7, 3, "Rifle"),
            Some((7, "Picked up Rifle".to_string()))
        );
    }

    #[test]
    fn feed_rows_newest_first_with_kinds() {
        // Mirrors update_hud's mapping row.0 -> feed.get(row.0): pushing
        // alternating kinds must leave index 0 as the newest entry and each
        // index's kind aligned with its message.
        let mut feed = VecDeque::new();
        feed_push(
            &mut feed,
            FeedKind::Elimination,
            "#4 eliminated".to_string(),
        );
        feed_push(
            &mut feed,
            FeedKind::OwnKill,
            "You > kill confirmed".to_string(),
        );
        feed_push(
            &mut feed,
            FeedKind::Pickup,
            "Picked up Ripper SMG".to_string(),
        );
        feed_push(
            &mut feed,
            FeedKind::Elimination,
            "#7 eliminated".to_string(),
        );
        // Row 0 shows the most recent push.
        assert_eq!(
            feed.front().map(|(k, m, _)| (*k, m.as_str())),
            Some((FeedKind::Elimination, "#7 eliminated"))
        );
        assert_eq!(
            feed.get(1).map(|(k, m, _)| (*k, m.as_str())),
            Some((FeedKind::Pickup, "Picked up Ripper SMG"))
        );
        assert_eq!(
            feed.get(2).map(|(k, m, _)| (*k, m.as_str())),
            Some((FeedKind::OwnKill, "You > kill confirmed"))
        );
        assert_eq!(
            feed.get(3).map(|(k, m, _)| (*k, m.as_str())),
            Some((FeedKind::Elimination, "#4 eliminated"))
        );
        // Slots past the live entries stay empty (rows hidden by update_hud).
        assert!(feed.get(4).is_none());
        // Oldest entry falls off the back once the cap is exceeded.
        for i in 4..(FEED_MAX + 4) {
            feed_push(&mut feed, FeedKind::OwnKill, format!("k{i}"));
        }
        assert_eq!(feed.len(), FEED_MAX);
        assert_eq!(
            feed.front().map(|(k, m, _)| (*k, m.as_str())),
            Some((FeedKind::OwnKill, "k8"))
        );
        assert_eq!(feed.back().map(|(_, m, _)| m.as_str()), Some("k4"));
    }

    #[test]
    fn crosshair_gap_rest_is_base() {
        for sprint in [0.0f32, 7.0, 12.5] {
            let g = crosshair_gap(0.0, sprint, 0.0, 0.0, false, false);
            assert!((g - CROSS_BASE_PX).abs() < 1e-6, "gap={g}");
        }
        // A cold muzzle timer adds nothing.
        let cold = crosshair_gap(0.0, 7.0, 0.0, 0.0, false, false);
        assert!((cold - CROSS_BASE_PX).abs() < 1e-6, "gap={cold}");
    }

    #[test]
    fn crosshair_gap_movement_monotonic_to_sprint() {
        let sprint = 7.0;
        let mut prev = crosshair_gap(0.0, sprint, 0.0, 0.0, false, false);
        for i in 1..=8 {
            let speed = sprint * i as f32 / 8.0;
            let g = crosshair_gap(speed, sprint, 0.0, 0.0, false, false);
            assert!(g > prev, "speed {speed}: {g} not above {prev}");
            prev = g;
        }
        let at_sprint = crosshair_gap(sprint, sprint, 0.0, 0.0, false, false);
        assert!((at_sprint - (CROSS_BASE_PX + CROSS_MOVE_PX)).abs() < 1e-6);
        // Clamped at the sprint cap: extra speed cannot widen further.
        let over = crosshair_gap(sprint * 4.0, sprint, 0.0, 0.0, false, false);
        assert!((over - at_sprint).abs() < 1e-6, "{over} vs {at_sprint}");
    }

    #[test]
    fn crosshair_gap_recoil_and_muzzle_widen() {
        let rest = crosshair_gap(0.0, 7.0, 0.0, 0.0, false, false);
        let half_recoil = crosshair_gap(0.0, 7.0, 0.5, 0.0, false, false);
        let full_recoil = crosshair_gap(0.0, 7.0, 1.0, 0.0, false, false);
        assert!(half_recoil > rest, "{half_recoil} vs {rest}");
        assert!(full_recoil > half_recoil);
        assert!((full_recoil - (CROSS_BASE_PX + CROSS_RECOIL_PX)).abs() < 1e-6);

        let warm = crosshair_gap(0.0, 7.0, 0.0, CROSS_MUZZLE_HOT_S * 0.5, false, false);
        let hot = crosshair_gap(0.0, 7.0, 0.0, CROSS_MUZZLE_HOT_S, false, false);
        assert!(warm > rest && hot > warm);
        assert!((hot - (CROSS_BASE_PX + CROSS_MUZZLE_PX)).abs() < 1e-6);

        // Out-of-range heat sources clamp to their full contribution.
        let maxed = crosshair_gap(0.0, 7.0, 9.0, 9.0, false, false);
        assert!(
            (maxed - (CROSS_BASE_PX + CROSS_RECOIL_PX + CROSS_MUZZLE_PX)).abs() < 1e-6,
            "maxed={maxed}"
        );
    }

    #[test]
    fn crosshair_gap_airborne_and_reload() {
        let ground = crosshair_gap(2.0, 7.0, 0.3, 0.04, false, false);
        let air = crosshair_gap(2.0, 7.0, 0.3, 0.04, true, false);
        assert!(air > ground, "air={air} ground={ground}");
        assert!((air - ground - CROSS_AIR_PX).abs() < 1e-6);

        // Reload adds a flat widening on top of the current gap, so an
        // idle reload is the fixed base + reload (14 px) and a reload while
        // airborne stays strictly wider than the same airborne gap.
        let reload_air = crosshair_gap(2.0, 7.0, 0.3, 0.04, true, true);
        let reload_idle = crosshair_gap(0.0, 7.0, 0.0, 0.0, false, true);
        assert!(
            (reload_air - (air + CROSS_RELOAD_PX)).abs() < 1e-6,
            "reload_air={reload_air} air={air}"
        );
        assert!((reload_idle - CROSS_BASE_PX - CROSS_RELOAD_PX).abs() < 1e-6);
        assert!(
            (reload_idle - 14.0).abs() < 1e-6,
            "idle reload={reload_idle}"
        );
        assert!(reload_air > air, "reload_air={reload_air} air={air}");
        assert!(reload_idle > crosshair_gap(0.0, 7.0, 0.0, 0.0, false, false));
        // At the cap the reload term clamps instead of overflowing it.
        let capped = crosshair_gap(7.0, 7.0, 1.0, CROSS_MUZZLE_HOT_S, true, true);
        assert!((capped - CROSS_CAP_PX).abs() < 1e-6, "capped={capped}");
    }

    #[test]
    fn crosshair_gap_bounded_and_deterministic() {
        let inputs = [
            (0.0, 0.0, 0.0, 0.0, false, false),
            (-5.0, 7.0, -1.0, -1.0, false, false),
            (f32::NAN, 7.0, 0.0, 0.0, false, false),
            (f32::INFINITY, 7.0, f32::NAN, f32::INFINITY, true, false),
            (
                f32::NEG_INFINITY,
                f32::NAN,
                f32::INFINITY,
                f32::NAN,
                true,
                false,
            ),
            (f32::MAX, 7.0, f32::MAX, f32::MAX, true, false),
            (f32::MAX, 0.0, 1.0, 1.0, true, true),
            (f32::MIN, f32::MIN, f32::MIN, f32::MIN, true, false),
        ];
        for (speed, sprint, recoil, muzzle, air, reload) in inputs {
            let g = crosshair_gap(speed, sprint, recoil, muzzle, air, reload);
            assert!(
                g.is_finite(),
                "non-finite gap {g} for {speed},{sprint},{recoil},{muzzle}"
            );
            assert!(
                (CROSS_BASE_PX..=CROSS_CAP_PX).contains(&g),
                "gap {g} outside {CROSS_BASE_PX}..={CROSS_CAP_PX}"
            );
            let again = crosshair_gap(speed, sprint, recoil, muzzle, air, reload);
            assert_eq!(g.to_bits(), again.to_bits());
        }
        // The documented cap covers every spread source at once.
        let all = crosshair_gap(
            f32::MAX,
            f32::MIN_POSITIVE,
            1.0,
            CROSS_MUZZLE_HOT_S,
            true,
            false,
        );
        assert!((all - CROSS_CAP_PX).abs() < 1e-6, "all={all}");
    }

    #[test]
    fn crosshair_rest_scale_per_weapon_and_catalog() {
        let sniper = crosshair_rest_scale("sniper");
        let shotgun = crosshair_rest_scale("shotgun");
        let lmg = crosshair_rest_scale("lmg");
        let smg = crosshair_rest_scale("smg");
        let rifle = crosshair_rest_scale("rifle");
        let empty = crosshair_rest_scale("");
        let unknown = crosshair_rest_scale("railgun");
        assert!((sniper - 1.2).abs() < 1e-6, "sniper={sniper}");
        assert!((shotgun - 1.15).abs() < 1e-6, "shotgun={shotgun}");
        assert!((lmg - 1.1).abs() < 1e-6, "lmg={lmg}");
        assert!((smg - 0.85).abs() < 1e-6, "smg={smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle={rifle}");
        assert!((empty - 1.0).abs() < 1e-6, "empty={empty}");
        assert!((unknown - 1.0).abs() < 1e-6, "unknown={unknown}");
        for (id, s) in [
            ("sniper", sniper),
            ("shotgun", shotgun),
            ("lmg", lmg),
            ("smg", smg),
            ("rifle", rifle),
            ("", empty),
            ("railgun", unknown),
        ] {
            assert!(s.is_finite() && s > 0.0, "id={id} scale={s}");
            assert!(
                (0.8..=1.3).contains(&s),
                "id={id} scale={s} outside 0.8..=1.3"
            );
            let again = crosshair_rest_scale(id);
            assert_eq!(s, again, "id={id} not deterministic");
        }
        assert!(sniper > shotgun, "sniper={sniper} shotgun={shotgun}");
        assert!(shotgun > lmg, "shotgun={shotgun} lmg={lmg}");
        assert!(lmg > rifle, "lmg={lmg} rifle={rifle}");
        assert!(rifle > smg, "rifle={rifle} smg={smg}");
        for w in crate::game::weapon_catalog() {
            let s = crosshair_rest_scale(&w.id);
            assert!(
                s.is_finite() && s > 0.0 && (0.8..=1.3).contains(&s),
                "catalog id={} scale={s}",
                w.id
            );
            if w.id == "rifle" {
                assert_eq!(s, 1.0, "rifle catalog scale={s}");
            }
        }
    }

    #[test]
    fn crosshair_gap_for_scales_rest_gap_and_matches_base() {
        let base = CROSS_BASE_PX;
        let cap = CROSS_CAP_PX;
        let samples = [
            (0.0f32, 7.0f32, 0.0f32, 0.0f32, false, false),
            (2.0, 7.0, 0.3, 0.04, false, false),
            (7.0, 7.0, 1.0, 0.08, true, true),
            (3.5, 7.0, 0.5, 0.02, true, false),
        ];
        for id in ["rifle", "", "railgun"] {
            for (speed, sprint, recoil, muzzle, air, reload) in samples {
                let base_gap = crosshair_gap(speed, sprint, recoil, muzzle, air, reload);
                let got = crosshair_gap_for(speed, sprint, recoil, muzzle, air, reload, id);
                assert!(
                    (got - base_gap).abs() < 1e-6,
                    "id={id:?} speed={speed} got={got} base={base_gap}"
                );
            }
        }
        // Resting gaps per weapon scale the 6 px baseline.
        let rest = (0.0f32, 7.0f32, 0.0f32, 0.0f32, false, false);
        let sniper_rest =
            crosshair_gap_for(rest.0, rest.1, rest.2, rest.3, rest.4, rest.5, "sniper");
        let shotgun_rest =
            crosshair_gap_for(rest.0, rest.1, rest.2, rest.3, rest.4, rest.5, "shotgun");
        let lmg_rest = crosshair_gap_for(rest.0, rest.1, rest.2, rest.3, rest.4, rest.5, "lmg");
        let rifle_rest = crosshair_gap_for(rest.0, rest.1, rest.2, rest.3, rest.4, rest.5, "rifle");
        let smg_rest = crosshair_gap_for(rest.0, rest.1, rest.2, rest.3, rest.4, rest.5, "smg");
        assert!(
            (sniper_rest - base * 1.2).abs() < 1e-5,
            "sniper={sniper_rest}"
        );
        assert!((sniper_rest - 7.2).abs() < 1e-5, "sniper={sniper_rest}");
        assert!((shotgun_rest - 6.9).abs() < 1e-5, "shotgun={shotgun_rest}");
        assert!((lmg_rest - 6.6).abs() < 1e-5, "lmg={lmg_rest}");
        assert!((rifle_rest - 6.0).abs() < 1e-5, "rifle={rifle_rest}");
        assert!((smg_rest - base * 0.85).abs() < 1e-5, "smg={smg_rest}");
        assert!((smg_rest - 5.1).abs() < 1e-5, "smg={smg_rest}");
        assert!(sniper_rest > shotgun_rest);
        assert!(shotgun_rest > lmg_rest);
        assert!(lmg_rest > rifle_rest);
        assert!(rifle_rest > smg_rest);
        // Idle reload adds the flat 8 px on top of the scaled rest.
        let rifle_reload = crosshair_gap_for(0.0, 7.0, 0.0, 0.0, false, true, "rifle");
        let sniper_reload = crosshair_gap_for(0.0, 7.0, 0.0, 0.0, false, true, "sniper");
        let smg_reload = crosshair_gap_for(0.0, 7.0, 0.0, 0.0, false, true, "smg");
        assert!((rifle_reload - 14.0).abs() < 1e-5, "rifle={rifle_reload}");
        assert!(
            (sniper_reload - 15.2).abs() < 1e-5,
            "sniper={sniper_reload}"
        );
        assert!((smg_reload - 13.1).abs() < 1e-5, "smg={smg_reload}");
        // Every spread source maxed clamps every weapon to the shared cap.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let maxed = crosshair_gap_for(1e9, 7.0, 9.0, 9.0, true, true, id);
            assert!(
                (maxed - cap).abs() < 1e-5,
                "id={id:?} maxed={maxed} cap={cap}"
            );
        }
        // Non-finite inputs behave like neutral contributions.
        let weird = [
            (f32::NAN, 0.0, f32::NAN, f32::NAN, false, false),
            (
                f32::INFINITY,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                false,
                false,
            ),
        ];
        for (speed, sprint, recoil, muzzle, air, reload) in weird {
            let g = crosshair_gap_for(speed, sprint, recoil, muzzle, air, reload, "sniper");
            assert!(
                (g - 7.2).abs() < 1e-5,
                "weird speed={speed} sprint={sprint} recoil={recoil} muzzle={muzzle} g={g}"
            );
        }
        // Speed sweep: finite, bounded, non-decreasing and deterministic.
        for id in ["sniper", "smg"] {
            let weapon_rest = base * crosshair_rest_scale(id);
            let mut prev = crosshair_gap_for(0.0, 7.0, 0.0, 0.0, false, false, id);
            assert!((prev - weapon_rest).abs() < 1e-5, "id={id} rest={prev}");
            for i in 1..=100 {
                let speed = 7.0 * i as f32 / 100.0;
                let g = crosshair_gap_for(speed, 7.0, 0.0, 0.0, false, false, id);
                assert!(g.is_finite(), "id={id} i={i} g={g}");
                assert!(
                    (weapon_rest..=cap).contains(&g),
                    "id={id} i={i} g={g} outside {weapon_rest}..={cap}"
                );
                assert!(g >= prev, "id={id} i={i} g={g} below prev={prev}");
                let again = crosshair_gap_for(speed, 7.0, 0.0, 0.0, false, false, id);
                assert_eq!(
                    g.to_bits(),
                    again.to_bits(),
                    "id={id} i={i} not deterministic"
                );
                prev = g;
            }
        }
        // All-weird inputs stay finite and within each weapon's rest..=cap.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let weapon_rest = base * crosshair_rest_scale(id);
            for (speed, sprint, recoil, muzzle) in [
                (f32::NAN, f32::NAN, f32::NAN, f32::NAN),
                (f32::INFINITY, f32::INFINITY, f32::INFINITY, f32::INFINITY),
                (f32::NEG_INFINITY, 0.0, f32::NEG_INFINITY, f32::NEG_INFINITY),
                (f32::MAX, 7.0, f32::MAX, f32::MAX),
                (f32::MIN, f32::MIN, f32::MIN, f32::MIN),
            ] {
                let g = crosshair_gap_for(speed, sprint, recoil, muzzle, true, true, id);
                assert!(g.is_finite(), "id={id:?} non-finite g={g}");
                assert!(
                    (weapon_rest..=cap).contains(&g),
                    "id={id:?} g={g} outside {weapon_rest}..={cap}"
                );
            }
        }
    }

    #[test]
    fn crosshair_tick_offsets_symmetric() {
        let gap = CROSS_BASE_PX;
        let (tl, tt) = crosshair_tick_offset(true, false, gap);
        let (bl, bt) = crosshair_tick_offset(true, true, gap);
        let (ll, lt) = crosshair_tick_offset(false, false, gap);
        let (rl, rt) = crosshair_tick_offset(false, true, gap);
        // Ticks straddle the centre line on their thin axis.
        assert_eq!(tl, bl);
        assert_eq!(lt, rt);
        assert!((tl + CROSS_TICK_W * 0.5).abs() < 1e-6);
        assert!((lt + CROSS_TICK_W * 0.5).abs() < 1e-6);
        // Positive ticks start `gap` past centre; negative ones end `gap`
        // before it, so the spread is symmetric.
        assert!((bt - gap).abs() < 1e-6);
        assert!((tt + gap + CROSS_TICK_LEN).abs() < 1e-6);
        assert!((rl - gap).abs() < 1e-6);
        assert!((ll + gap + CROSS_TICK_LEN).abs() < 1e-6);
        // Centre stays dot-free: no tick overlaps the origin at rest.
        assert!(tt + CROSS_TICK_LEN < 0.0 && bt > 0.0);
        assert!(ll + CROSS_TICK_LEN < 0.0 && rl > 0.0);
        // Widening the gap moves ticks outward by the same amount.
        let (_, tt2) = crosshair_tick_offset(true, false, gap + 5.0);
        let (rl2, _) = crosshair_tick_offset(false, true, gap + 5.0);
        assert!((tt - tt2 - 5.0).abs() < 1e-6);
        assert!((rl2 - rl - 5.0).abs() < 1e-6);
    }

    #[test]
    fn hit_flash_triggers_only_on_meaningful_drop() {
        assert!(hit_flash(40.0, 41.0), "drop of 1.0 must flash");
        assert!(hit_flash(0.0, 100.0), "full-drop must flash");
        assert!(!hit_flash(50.0, 50.0), "equal must not flash");
        assert!(!hit_flash(60.0, 50.0), "rise (regen/pickup) must not flash");
        assert!(!hit_flash(50.0, 50.4), "drop of 0.4 must not flash");
        assert!(!hit_flash(49.5, 50.0), "exact 0.5 boundary must not flash");
        assert!(!hit_flash(f32::NAN, 50.0), "NaN current is safe");
        assert!(!hit_flash(40.0, f32::NAN), "NaN previous is safe");
        assert!(
            !hit_flash(f32::NEG_INFINITY, f32::NAN),
            "non-finite prev is safe"
        );
    }

    #[test]
    fn vignette_rgba_state_cases() {
        // Full HP, no flashes: fully transparent, finite channels.
        let clear = vignette_rgba(1.0, 0.0, 0.0, 0.0);
        assert!(clear.iter().all(|c| c.is_finite()));
        assert_eq!(clear[3], 0.0);

        // Health flash: red-dominant with the original red alpha (~0.35).
        let hp_hit = vignette_rgba(1.0, 1.0, 0.0, 0.0);
        assert!(hp_hit[0] > hp_hit[1] && hp_hit[0] > hp_hit[2], "{hp_hit:?}");
        let old_alpha = vignette_alpha(1.0, 1.0, 0.0);
        assert!((hp_hit[3] - old_alpha).abs() < 1e-6, "alpha={}", hp_hit[3]);
        assert!((hp_hit[3] - 0.35).abs() < 1e-6);

        // Shield-only hit: blue-dominant, visible but below the health flash.
        let sh_hit = vignette_rgba(1.0, 0.0, 1.0, 0.0);
        assert!(sh_hit[2] > sh_hit[0], "blue must dominate: {sh_hit:?}");
        assert!(sh_hit[2] > sh_hit[1], "blue must dominate: {sh_hit:?}");
        assert!(sh_hit[3] > 0.0, "shield vignette must be visible");
        assert!(
            sh_hit[3] < hp_hit[3],
            "shield alpha {} must stay below health flash {}",
            sh_hit[3],
            hp_hit[3]
        );
        assert!(sh_hit[3] <= VIGNETTE_SHIELD_ALPHA + 1e-6);
        // Shield flash scales linearly with the decaying timer.
        let sh_half = vignette_rgba(1.0, 0.0, 0.5, 0.0);
        assert!((sh_half[3] - sh_hit[3] * 0.5).abs() < 1e-6);

        // Both active: health/red dominates even at peak shield flash.
        let both = vignette_rgba(1.0, 1.0, 1.0, 0.0);
        assert!(both[0] > both[1] && both[0] > both[2], "{both:?}");
        assert!((both[3] - hp_hit[3]).abs() < 1e-6);

        // Low HP without any flash: red-dominant pulse.
        for t in [0.0f32, 0.7, 1.3, 2.9] {
            let low = vignette_rgba(0.1, 0.0, 0.0, t);
            assert!(low[0] > low[1] && low[0] > low[2], "t={t} {low:?}");
            assert!(low[3] > 0.05, "t={t} alpha={}", low[3]);
        }
    }

    #[test]
    fn vignette_rgba_non_finite_is_safe() {
        let weird = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -100.0, 100.0];
        for &hp in &weird {
            for &hf in &weird {
                for &sf in &weird {
                    for &t in &weird {
                        let c = vignette_rgba(hp, hf, sf, t);
                        assert!(
                            c.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
                            "bad rgba {c:?} for hp={hp} hf={hf} sf={sf} t={t}"
                        );
                        // The low-HP pulse itself must stay bounded too.
                        assert!(c[3] <= 0.5, "alpha {} out of range", c[3]);
                    }
                }
            }
        }
    }

    #[test]
    fn vignette_red_tint_warms_low_hp_crest_and_guards() {
        let red = VIGNETTE_RED_RGB;
        let warm = VIGNETTE_LOW_PULSE_RGB;
        let crest_t = 0.5 * std::f32::consts::PI / 5.0;
        let trough_t = 1.5 * std::f32::consts::PI / 5.0;
        let approx = |a: f32, b: f32, eps: f32| (a - b).abs() <= eps;

        // Full HP, dead, flash-only full HP, non-finite HP and the exact
        // low-HP boundary all stay on the flat red base.
        for t in [0.0f32, 0.4, 1.3] {
            let c = vignette_red_tint(1.0, 0.0, t);
            for i in 0..3 {
                assert!(approx(c[i], red[i], 1e-6), "full hp t={t} c={c:?}");
            }
        }
        let dead = vignette_red_tint(0.0, 0.0, crest_t);
        let flash_only = vignette_red_tint(0.75, 1.0, 0.0);
        let boundary = vignette_red_tint(LOW_HP_FRAC, 0.0, crest_t);
        for c in [dead, flash_only, boundary] {
            for i in 0..3 {
                assert!(approx(c[i], red[i], 1e-6), "flat red c={c:?}");
            }
        }
        for hp in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = vignette_red_tint(hp, 0.0, crest_t);
            for i in 0..3 {
                assert!(approx(c[i], red[i], 1e-6), "non-finite hp={hp} c={c:?}");
            }
        }

        // Low HP, no flash: the crest reaches the warm orange, the trough
        // returns to the red base, and t = 0 (or non-finite t) sits at the
        // per-channel midpoint.
        let crest = vignette_red_tint(0.1, 0.0, crest_t);
        let trough = vignette_red_tint(0.1, 0.0, trough_t);
        for i in 0..3 {
            assert!(approx(crest[i], warm[i], 1e-4), "crest i={i} c={crest:?}");
            assert!(approx(trough[i], red[i], 1e-4), "trough i={i} c={trough:?}");
        }
        let mid_expected = [
            (red[0] + warm[0]) * 0.5,
            (red[1] + warm[1]) * 0.5,
            (red[2] + warm[2]) * 0.5,
        ];
        for t in [0.0f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = vignette_red_tint(0.1, 0.0, t);
            for i in 0..3 {
                assert!(
                    approx(c[i], mid_expected[i], 1e-4),
                    "midpoint t={t} i={i} c={c:?}"
                );
            }
        }

        // Monotonic warmth from trough to crest.
        let start = -std::f32::consts::PI / 10.0;
        let end = std::f32::consts::PI / 10.0;
        let mut prev_g = f32::NEG_INFINITY;
        for step in 0..=60 {
            let t = start + (end - start) * (step as f32 / 60.0);
            let c = vignette_red_tint(0.1, 0.0, t);
            assert!(
                c.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
                "step={step} c={c:?}"
            );
            assert!(
                c[1] >= prev_g - 1e-5,
                "green went backwards step={step} t={t} c={c:?} prev={prev_g}"
            );
            assert!(
                c[1] >= red[1] - 1e-5 && c[1] <= warm[1] + 1e-5,
                "green out of range step={step} c={c:?}"
            );
            prev_g = c[1];
        }

        // Flash dominance at the crest: a fresh full flash keeps pure red,
        // and warmth rises as the flash decays; zero/negative/non-finite
        // flashes behave like an unflashed crest.
        let dominated = vignette_red_tint(0.1, 1.0, crest_t);
        for i in 0..3 {
            assert!(
                approx(dominated[i], red[i], 1e-6),
                "flash dominated i={i} c={dominated:?}"
            );
        }
        let g_half = vignette_red_tint(0.1, 0.5, crest_t)[1];
        let g_seven = vignette_red_tint(0.1, 0.7, crest_t)[1];
        let g_full = dominated[1];
        assert!(g_half >= g_seven && g_seven >= g_full);
        assert!(g_half > g_full + 1e-4, "half={g_half} full={g_full}");
        for flash in [
            0.0f32,
            -0.0,
            -1.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let c = vignette_red_tint(0.1, flash, crest_t);
            for i in 0..3 {
                assert!(
                    approx(c[i], crest[i], 1e-4),
                    "unflashed flash={flash} c={c:?}"
                );
            }
        }

        // Deterministic: repeated calls are exactly equal.
        for (hp, flash, t) in [
            (0.1f32, 0.0f32, 0.37f32),
            (0.23, 0.42, 1.9),
            (0.05, 0.9, 2.4),
        ] {
            assert_eq!(
                vignette_red_tint(hp, flash, t),
                vignette_red_tint(hp, flash, t),
                "hp={hp} flash={flash} t={t}"
            );
        }

        // Sweep: all channels finite in 0..=1 and red >= green >= blue.
        for i in 0..100 {
            let f = i as f32 / 99.0;
            let hp = 0.01 + 0.29 * f;
            let flash = f;
            let t = 3.0 * f;
            let c = vignette_red_tint(hp, flash, t);
            assert!(
                c.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)),
                "sweep i={i} c={c:?}"
            );
            assert!(
                c[0] >= c[1] && c[1] >= c[2],
                "sweep not red-dominant i={i} c={c:?}"
            );
        }
    }

    #[test]
    fn vignette_rgba_low_hp_tint_warms_and_keeps_alpha() {
        let red = VIGNETTE_RED_RGB;
        let warm = VIGNETTE_LOW_PULSE_RGB;
        let blue = VIGNETTE_BLUE_RGB;
        let shield_alpha = VIGNETTE_SHIELD_ALPHA;
        let crest_t = 0.5 * std::f32::consts::PI / 5.0;
        let trough_t = 1.5 * std::f32::consts::PI / 5.0;
        let approx = |a: f32, b: f32, eps: f32| (a - b).abs() <= eps;

        // Low HP, no flash, no shield: RGB warms at crest, returns to red at
        // trough, alpha matches vignette_alpha exactly, stays red-dominant.
        for (t, expected_rgb, label) in [(crest_t, warm, "crest"), (trough_t, red, "trough")] {
            let c = vignette_rgba(0.1, 0.0, 0.0, t);
            for i in 0..3 {
                assert!(
                    approx(c[i], expected_rgb[i], 1e-4),
                    "{label} i={i} c={c:?} expected={expected_rgb:?}"
                );
            }
            let alpha = vignette_alpha(0.1, 0.0, t);
            assert!(
                approx(c[3], alpha, 1e-6),
                "{label} alpha={} expected={alpha}",
                c[3]
            );
            assert!(
                c[0] > c[1] && c[1] > c[2],
                "{label} not red-dominant: {c:?}"
            );
        }

        // Fresh full-HP health flash stays pure red with the 0.35 alpha.
        let hp_hit = vignette_rgba(1.0, 1.0, 0.0, 0.0);
        for i in 0..3 {
            assert!(
                approx(hp_hit[i], red[i], 1e-6),
                "hp_hit i={i} rgba={hp_hit:?}"
            );
        }
        assert!(approx(hp_hit[3], 0.35, 1e-6), "hp_hit alpha={}", hp_hit[3]);

        // Shield-only hit stays on the blue tint with the 0.28 alpha at full
        // shield flash.
        let sh_hit = vignette_rgba(1.0, 0.0, 1.0, 0.0);
        for i in 0..3 {
            assert!(
                approx(sh_hit[i], blue[i], 1e-6),
                "sh_hit i={i} rgba={sh_hit:?}"
            );
        }
        assert!(
            approx(sh_hit[3], shield_alpha, 1e-6),
            "sh_hit alpha={}",
            sh_hit[3]
        );

        // Both active at full HP: matches the hp-hit RGBA exactly.
        let both = vignette_rgba(1.0, 1.0, 1.0, 0.0);
        for i in 0..4 {
            assert!(
                approx(both[i], hp_hit[i], 1e-6),
                "both i={i} both={both:?} hp_hit={hp_hit:?}"
            );
        }

        // Low HP with a fresh dominating flash at the crest: pure red tint,
        // unchanged flash alpha (0.35).
        let low_flash = vignette_rgba(0.1, 1.0, 0.0, crest_t);
        for i in 0..3 {
            assert!(
                approx(low_flash[i], red[i], 1e-6),
                "low_flash i={i} rgba={low_flash:?}"
            );
        }
        let expected_a = vignette_alpha(0.1, 1.0, crest_t);
        assert!(
            approx(low_flash[3], expected_a, 1e-6),
            "low_flash alpha={} expected={expected_a}",
            low_flash[3]
        );
        assert!(
            approx(low_flash[3], 0.35, 1e-6),
            "low_flash alpha={}",
            low_flash[3]
        );
    }

    #[test]
    fn shield_ghost_bar_mirrors_health_ghost() {
        let mut g = GhostBar::default();
        g.step(1.0, 0.016);
        assert!((g.value - 1.0).abs() < 1e-6);
        // Shield drop: ghost holds during the delay window.
        g.step(0.3, 0.1);
        assert!((g.value - 1.0).abs() < 1e-6, "held:value={}", g.value);
        g.step(0.3, 0.3);
        assert!((g.value - 1.0).abs() < 1e-6, "held:value={}", g.value);
        // After the delay it drains toward the target, never below it.
        for _ in 0..40 {
            g.step(0.3, 0.1);
        }
        assert!((g.value - 0.3).abs() < 1e-6, "drained:value={}", g.value);
        // Shield regen snaps the ghost up immediately.
        g.step(0.8, 0.016);
        assert!((g.value - 0.8).abs() < 1e-6);
    }

    #[test]
    fn nameplate_color_health_bands() {
        // High health (> 0.5): green-dominant, including full health.
        for f in [0.51f32, 0.75, 1.0] {
            let c = nameplate_color(f).to_srgba();
            assert!(c.green > c.red && c.green > c.blue, "f={f} {c:?}");
            assert!(c.red.is_finite() && c.green.is_finite() && c.blue.is_finite());
        }
        // Mid health (0.25 < f <= 0.5, e.g. 0.4): amber (red > green > blue).
        for f in [0.26f32, 0.4, 0.5] {
            let c = nameplate_color(f).to_srgba();
            assert!(c.red > c.green && c.green > c.blue, "f={f} {c:?}");
            assert!(c.green > 0.5, "amber must keep a strong green: f={f} {c:?}");
        }
        // Low health (<= 0.25, including 0.0): red-dominant, orange-leaning.
        for f in [0.0f32, 0.1, 0.25] {
            let c = nameplate_color(f).to_srgba();
            assert!(c.red > c.green && c.red > c.blue, "f={f} {c:?}");
            assert!(c.green < 0.5, "low band must not look yellow: f={f} {c:?}");
        }
        // Non-finite inputs still yield a finite, defined band colour:
        // NaN maps to full health (green), infinities clamp to the ends.
        for weird in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -2.0, 3.0] {
            let c = nameplate_color(weird).to_srgba();
            assert!(
                c.red.is_finite()
                    && c.green.is_finite()
                    && c.blue.is_finite()
                    && c.alpha.is_finite(),
                "{weird}: {c:?}"
            );
            for ch in [c.red, c.green, c.blue, c.alpha] {
                assert!((0.0..=1.0).contains(&ch), "{weird}: {c:?}");
            }
        }
        let nan = nameplate_color(f32::NAN).to_srgba();
        let full = nameplate_color(1.0).to_srgba();
        assert_eq!(nan, full, "NaN falls in the full-health band");
        assert!(nan.green > nan.red && nan.green > nan.blue);
        let pos_inf = nameplate_color(f32::INFINITY).to_srgba();
        assert_eq!(pos_inf, full, "+inf clamps to full health");
        let neg_inf = nameplate_color(f32::NEG_INFINITY).to_srgba();
        assert_eq!(neg_inf, nameplate_color(0.0).to_srgba(), "-inf clamps to 0");
    }

    #[test]
    fn nameplate_color_at_pulses_low_hp_only() {
        // High/mid bands (plus NaN -> full and +inf -> full) stay flat and
        // identical to `nameplate_color` at every time sample.
        for hp_frac in [0.26f32, 0.4, 0.5, 0.75, 1.0, f32::NAN, f32::INFINITY] {
            let flat = nameplate_color(hp_frac);
            let want = flat.to_srgba();
            for t in [0.0f32, 0.3, 1.0, 2.7] {
                let got = nameplate_color_at(hp_frac, t);
                let c = got.to_srgba();
                for (g, w) in [
                    (c.red, want.red),
                    (c.green, want.green),
                    (c.blue, want.blue),
                    (c.alpha, want.alpha),
                ] {
                    assert!((g - w).abs() <= 1e-6, "hp={hp_frac} t={t}: {g} vs {w}");
                }
                assert!((c.alpha - 1.0).abs() <= 1e-6, "hp={hp_frac} t={t} alpha");
                assert_eq!(got, nameplate_color_at(hp_frac, t), "not deterministic");
            }
        }
    }

    #[test]
    fn nameplate_color_at_low_hp_pulses() {
        use std::f32::consts::{PI, TAU};

        // Bind constants to locals so clippy does not treat these runtime
        // sanity checks as constant assertions.
        let low = NAMEPLATE_LOW_COLOR.to_srgba();
        let pulse = NAMEPLATE_LOW_PULSE_COLOR.to_srgba();
        let rate = NAMEPLATE_LOW_PULSE_RAD_PER_S;
        for c in [low, pulse] {
            for ch in [c.red, c.green, c.blue, c.alpha] {
                assert!(ch.is_finite() && (0.0..=1.0).contains(&ch), "{c:?}");
            }
        }
        assert!(rate.is_finite() && rate > 0.0, "rate {rate}");
        assert!(pulse != low, "crest must differ from trough");
        assert!(pulse.green > low.green, "crest must be brighter in green");
        assert!(pulse.red >= low.red, "crest red must not recede");

        let mid = [
            (low.red + pulse.red) * 0.5,
            (low.green + pulse.green) * 0.5,
            (low.blue + pulse.blue) * 0.5,
        ];
        let lo_rgb = [low.red, low.green, low.blue];
        let hi_rgb = [pulse.red, pulse.green, pulse.blue];
        let crest = 0.5 * PI / rate;
        let trough = 1.5 * PI / rate;
        let period = TAU / rate;

        for hp_frac in [0.0f32, 0.1, 0.25] {
            // t = 0 sits at the midpoint of trough and crest.
            let c0 = nameplate_color_at(hp_frac, 0.0).to_srgba();
            for (ch, w) in [(c0.red, mid[0]), (c0.green, mid[1]), (c0.blue, mid[2])] {
                assert!(
                    (ch - w).abs() <= 1e-4,
                    "hp={hp_frac} t=0: {ch} vs midpoint {w}"
                );
            }
            assert!((c0.alpha - 1.0).abs() <= 1e-6, "alpha {}", c0.alpha);

            // Crest: quarter period hits the bright pulse colour.
            let cc = nameplate_color_at(hp_frac, crest).to_srgba();
            for (ch, w) in [
                (cc.red, hi_rgb[0]),
                (cc.green, hi_rgb[1]),
                (cc.blue, hi_rgb[2]),
            ] {
                assert!((ch - w).abs() <= 1e-4, "hp={hp_frac} crest: {ch} vs {w}");
            }
            // Trough: three quarters of a period returns to the low colour.
            let ct = nameplate_color_at(hp_frac, trough).to_srgba();
            for (ch, w) in [
                (ct.red, lo_rgb[0]),
                (ct.green, lo_rgb[1]),
                (ct.blue, lo_rgb[2]),
            ] {
                assert!((ch - w).abs() <= 1e-4, "hp={hp_frac} trough: {ch} vs {w}");
            }

            // Non-finite times guard to t = 0 -> midpoint.
            for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let c = nameplate_color_at(hp_frac, t).to_srgba();
                for (ch, w) in [(c.red, mid[0]), (c.green, mid[1]), (c.blue, mid[2])] {
                    assert!(
                        (ch - w).abs() <= 1e-4,
                        "hp={hp_frac} t={t}: {ch} vs midpoint {w}"
                    );
                }
            }

            // Periodic with TAU / rate.
            for &t in &[0.0f32, 0.11, crest, trough, 2.3] {
                let a = nameplate_color_at(hp_frac, t).to_srgba();
                let b = nameplate_color_at(hp_frac, t + period).to_srgba();
                for (x, y) in [
                    (a.red, b.red),
                    (a.green, b.green),
                    (a.blue, b.blue),
                    (a.alpha, b.alpha),
                ] {
                    assert!((x - y).abs() <= 1e-4, "hp={hp_frac} t={t}: {x} vs {y}");
                }
            }
        }

        // Negative health clamps to 0.0 (same midpoint pulse as hp 0.0).
        let neg = nameplate_color_at(-0.5, 0.0).to_srgba();
        for (ch, w) in [(neg.red, mid[0]), (neg.green, mid[1]), (neg.blue, mid[2])] {
            assert!((ch - w).abs() <= 1e-4, "negative hp: {ch} vs midpoint {w}");
        }
        assert_eq!(
            nameplate_color_at(-0.5, 0.7),
            nameplate_color_at(0.0, 0.7),
            "-0.5 should pulse like 0.0"
        );

        // Sweep: finite, opaque, bounded between trough and crest per channel,
        // deterministic.
        let min_rgb = [
            lo_rgb[0].min(hi_rgb[0]),
            lo_rgb[1].min(hi_rgb[1]),
            lo_rgb[2].min(hi_rgb[2]),
        ];
        let max_rgb = [
            lo_rgb[0].max(hi_rgb[0]),
            lo_rgb[1].max(hi_rgb[1]),
            lo_rgb[2].max(hi_rgb[2]),
        ];
        for i in 0..100 {
            let t = i as f32 * 0.07;
            let got = nameplate_color_at(0.1, t);
            let c = got.to_srgba();
            let rgb = [c.red, c.green, c.blue];
            for (k, &ch) in rgb.iter().enumerate() {
                assert!(ch.is_finite(), "t={t} ch{k}={ch}");
                assert!(
                    ch >= min_rgb[k] - 1e-5 && ch <= max_rgb[k] + 1e-5,
                    "t={t} ch{k}={ch} out of [{}, {}]",
                    min_rgb[k],
                    max_rgb[k]
                );
            }
            assert!(
                c.alpha.is_finite() && (c.alpha - 1.0).abs() <= 1e-6,
                "t={t} alpha"
            );
            assert_eq!(got, nameplate_color_at(0.1, t), "t={t} not deterministic");
        }
    }

    #[test]
    fn nameplate_visible_bounds_and_gates() {
        let (w, h) = (1280.0f32, 720.0f32);
        // Inside the viewport (centre and near an edge).
        assert!(nameplate_visible(640.0, 360.0, w, h, true, 10.0));
        assert!(nameplate_visible(1.0, 1.0, w, h, true, 0.0));
        assert!(nameplate_visible(w - 1.0, h - 1.0, w, h, true, 79.0));
        // Inside the margin just outside each edge.
        let m = NAMEPLATE_MARGIN_PX;
        assert!(nameplate_visible(-m + 0.01, 360.0, w, h, true, 5.0));
        assert!(nameplate_visible(w + m - 0.01, 360.0, w, h, true, 5.0));
        assert!(nameplate_visible(640.0, -m + 0.01, w, h, true, 5.0));
        assert!(nameplate_visible(640.0, h + m - 0.01, w, h, true, 5.0));
        // At the margin boundary and just beyond it: hidden.
        assert!(!nameplate_visible(-m, 360.0, w, h, true, 5.0));
        assert!(!nameplate_visible(-m - 0.01, 360.0, w, h, true, 5.0));
        assert!(!nameplate_visible(w + m, 360.0, w, h, true, 5.0));
        assert!(!nameplate_visible(w + m + 0.01, 360.0, w, h, true, 5.0));
        assert!(!nameplate_visible(640.0, -m, w, h, true, 5.0));
        assert!(!nameplate_visible(640.0, h + m, w, h, true, 5.0));
        // Far outside the viewport.
        assert!(!nameplate_visible(-500.0, 360.0, w, h, true, 5.0));
        assert!(!nameplate_visible(640.0, h + 500.0, w, h, true, 5.0));
        // Dead remotes never get a plate.
        assert!(!nameplate_visible(640.0, 360.0, w, h, false, 5.0));
        assert!(!nameplate_visible(640.0, 360.0, w, h, false, 0.0));
        // Distance gate: at the cap is visible, past it is hidden.
        assert!(nameplate_visible(
            640.0,
            360.0,
            w,
            h,
            true,
            NAMEPLATE_MAX_DIST_M
        ));
        assert!(!nameplate_visible(
            640.0,
            360.0,
            w,
            h,
            true,
            NAMEPLATE_MAX_DIST_M + 0.01
        ));
        assert!(!nameplate_visible(640.0, 360.0, w, h, true, 200.0));
        assert!(!nameplate_visible(640.0, 360.0, w, h, true, -1.0));
        // Non-finite inputs are never visible.
        assert!(!nameplate_visible(f32::NAN, 360.0, w, h, true, 5.0));
        assert!(!nameplate_visible(640.0, f32::NAN, w, h, true, 5.0));
        assert!(!nameplate_visible(640.0, 360.0, f32::NAN, h, true, 5.0));
        assert!(!nameplate_visible(
            640.0,
            360.0,
            w,
            f32::INFINITY,
            true,
            5.0
        ));
        assert!(!nameplate_visible(640.0, 360.0, w, h, true, f32::NAN));
        assert!(!nameplate_visible(640.0, 360.0, w, h, true, f32::INFINITY));
        assert!(!nameplate_visible(f32::INFINITY, 360.0, w, h, true, 5.0));
        // Degenerate viewport.
        assert!(!nameplate_visible(0.0, 0.0, 0.0, h, true, 5.0));
        assert!(!nameplate_visible(0.0, 0.0, w, -1.0, true, 5.0));
    }

    #[test]
    fn nameplate_anchor_sits_above_feet() {
        let feet = Vec3::new(12.5, 3.0, -7.25);
        let anchor = nameplate_anchor(feet);
        let expected = feet + Vec3::new(0.0, 2.2, 0.0);
        assert!(
            (anchor - expected).length() < 1e-6,
            "{anchor} vs {expected}"
        );
        assert!((anchor.y - feet.y - NAMEPLATE_HEIGHT_M).abs() < 1e-6);
        assert_eq!(anchor.x, feet.x);
        assert_eq!(anchor.z, feet.z);
        // Different feet -> different anchors.
        let other = nameplate_anchor(Vec3::new(-4.0, 0.5, 9.0));
        assert!((anchor - other).length() > 1.0);
        assert_ne!(anchor, other);
        let (l1, t1) = nameplate_top_left(640.0, 360.0);
        let (l2, t2) = nameplate_top_left(320.0, 180.0);
        assert!((l1 - 640.0 + NAMEPLATE_WIDTH_PX * 0.5).abs() < 1e-6);
        assert!((t1 - 360.0 + NAMEPLATE_LIFT_PX).abs() < 1e-6);
        assert!(l1 != l2 && t1 != t2);
        assert!((l1 - l2 - 320.0).abs() < 1e-6);
    }

    #[test]
    fn nameplate_line_blocked_cases() {
        // A hit well before the anchor is cover: blocked.
        assert!(nameplate_line_blocked(Some(5.0), 10.0));
        // Within the 5 cm margin: 9.95 equality is not blocked, 9.94 is.
        assert!(!nameplate_line_blocked(Some(9.95), 10.0));
        assert!(nameplate_line_blocked(Some(9.94), 10.0));
        // Hit at/after the anchor is the target itself (or beyond): clear.
        assert!(!nameplate_line_blocked(Some(10.0), 10.0));
        assert!(!nameplate_line_blocked(Some(12.0), 10.0));
        // No hit is a clear line.
        assert!(!nameplate_line_blocked(None, 10.0));
        // Non-finite hit distances never count as blocking cover.
        assert!(!nameplate_line_blocked(Some(f32::NAN), 10.0));
        assert!(!nameplate_line_blocked(Some(f32::INFINITY), 10.0));
        assert!(!nameplate_line_blocked(Some(f32::NEG_INFINITY), 10.0));
        // Degenerate targets are never blocked.
        assert!(!nameplate_line_blocked(Some(0.0), f32::NAN));
        assert!(!nameplate_line_blocked(Some(0.0), f32::INFINITY));
        assert!(!nameplate_line_blocked(Some(0.0), f32::NEG_INFINITY));
        assert!(!nameplate_line_blocked(Some(0.0), 0.0));
        assert!(!nameplate_line_blocked(Some(0.0), -1.0));
        assert!(!nameplate_line_blocked(Some(0.0), 0.04));
        assert!(!nameplate_line_blocked(Some(0.0), 0.05));
        assert!(!nameplate_line_blocked(Some(0.01), NAMEPLATE_LOS_MARGIN_M));
        // Deterministic.
        for _ in 0..3 {
            assert!(nameplate_line_blocked(Some(5.0), 10.0));
            assert!(!nameplate_line_blocked(Some(9.95), 10.0));
            assert!(!nameplate_line_blocked(None, 10.0));
        }
    }

    #[test]
    fn nameplate_distance_bucket_rounds_to_five_and_caps() {
        assert_eq!(nameplate_distance_bucket(0.0), 0);
        assert_eq!(nameplate_distance_bucket(-3.0), 0);
        assert_eq!(nameplate_distance_bucket(f32::NAN), 0);
        assert_eq!(nameplate_distance_bucket(f32::INFINITY), 0);
        assert_eq!(nameplate_distance_bucket(2.4), 0);
        assert_eq!(nameplate_distance_bucket(2.5), 5);
        assert_eq!(nameplate_distance_bucket(7.4), 5);
        assert_eq!(nameplate_distance_bucket(7.5), 10);
        assert_eq!(nameplate_distance_bucket(12.6), 15);
        assert_eq!(nameplate_distance_bucket(24.0), 25);
        assert_eq!(nameplate_distance_bucket(24.9), 25);
        assert_eq!(nameplate_distance_bucket(25.0), 25);
        assert_eq!(nameplate_distance_bucket(80.0), 80);
        assert_eq!(nameplate_distance_bucket(99.0), 80);
        assert_eq!(nameplate_distance_bucket(1000.0), 80);
    }

    #[test]
    fn nameplate_label_formats_distance() {
        assert_eq!(nameplate_label(3, 87, 25), "#3  87  25m");
        assert_eq!(nameplate_label(12, 100, 80), "#12  100  80m");
        assert_eq!(nameplate_label(0, 0, 0), "#0  0  0m");
    }

    #[test]
    fn nameplate_label_with_shield_formats_sum_only_when_positive() {
        // Shield 0 keeps the exact legacy label.
        assert_eq!(nameplate_label_with_shield(3, 87, 0, 25), "#3  87  25m");
        assert_eq!(
            nameplate_label_with_shield(3, 87, 0, 25),
            nameplate_label(3, 87, 25)
        );
        // Positive shield renders hp+shield.
        assert_eq!(nameplate_label_with_shield(3, 87, 50, 25), "#3  87+50  25m");
        assert_eq!(
            nameplate_label_with_shield(12, 100, 100, 80),
            "#12  100+100  80m"
        );
        assert_eq!(nameplate_label_with_shield(0, 0, 1, 0), "#0  0+1  0m");
        assert_eq!(nameplate_label_with_shield(1, 10, 5, 5), "#1  10+5  5m");
        // Deterministic and single-line.
        for _ in 0..3 {
            assert_eq!(nameplate_label_with_shield(3, 87, 50, 25), "#3  87+50  25m");
            assert_eq!(
                nameplate_label_with_shield(12, 100, 100, 80),
                "#12  100+100  80m"
            );
        }
        assert!(!nameplate_label_with_shield(3, 87, 50, 25).contains('\n'));
        assert!(!nameplate_label_with_shield(3, 87, 0, 25).contains('\n'));
        // Shield 0 matches the old helper across a spread of ids/hp/buckets.
        for &(id, hp, bucket) in &[
            (0u16, 0u8, 0u32),
            (1, 1, 5),
            (3, 87, 25),
            (7, 42, 40),
            (12, 100, 80),
            (65535, 255, 80),
        ] {
            assert_eq!(
                nameplate_label_with_shield(id, hp, 0, bucket),
                nameplate_label(id, hp, bucket)
            );
        }
    }

    #[test]
    fn scoreboard_rows_header_and_local_alive() {
        let rows = scoreboard_rows(&[], 73.6, 50.4, true, 4, 100.0, 100.0, 142.4, 45.0, 5, 12);
        assert_eq!(rows.len(), 2, "{rows:?}");
        let header = &rows[0];
        assert!(header.contains("ALIVE 5/12"), "{header}");
        assert!(header.contains("ZONE R142m"), "{header}");
        assert!(header.contains("NEXT 0:45"), "{header}");
        assert_eq!(header, "SCOREBOARD  ALIVE 5/12  ZONE R142m  NEXT 0:45");
        assert_eq!(rows[1], "YOU  HP 74/100  SH 50/100  KILLS 4");
    }

    #[test]
    fn scoreboard_rows_local_dead_shows_out() {
        let rows = scoreboard_rows(&[], 0.0, 0.0, false, 2, 100.0, 100.0, 80.0, 45.0, 3, 10);
        assert_eq!(rows[1], "YOU  OUT");
        // Dead local player shows OUT even with leftover health/shield values.
        let rows = scoreboard_rows(&[], 40.0, 25.0, false, 2, 100.0, 100.0, 80.0, 45.0, 3, 10);
        assert_eq!(rows[1], "YOU  OUT");
    }

    #[test]
    fn scoreboard_rows_remotes_sorted_and_formatted() {
        // Deliberately unsorted input; duplicate-free ids.
        let remotes = [
            (7u16, 35u8, 10u8),
            (2, 100, 50),
            (11, 0, 40),
            (4, 61, 25),
            (9, 0, 0),
        ];
        let rows = scoreboard_rows(
            &remotes, 55.0, 30.0, true, 1, 100.0, 100.0, 100.0, 45.0, 4, 20,
        );
        assert_eq!(rows.len(), 2 + remotes.len(), "{rows:?}");
        assert_eq!(rows[1], "YOU  HP 55/100  SH 30/100  KILLS 1");
        assert_eq!(rows[2], "#2  100/100  SH 50/100");
        assert_eq!(rows[3], "#4  61/100  SH 25/100");
        assert_eq!(rows[4], "#7  35/100  SH 10/100");
        assert_eq!(rows[5], "#9  OUT");
        assert_eq!(rows[6], "#11  OUT");
        // Every remote row is strictly ascending by id.
        let ids: Vec<u32> = rows[2..]
            .iter()
            .map(|r| {
                r.trim_start_matches('#')
                    .split_whitespace()
                    .next()
                    .unwrap()
                    .parse()
                    .unwrap()
            })
            .collect();
        assert!(ids.windows(2).all(|w| w[0] < w[1]), "{ids:?}");
        assert_eq!(rows[0].matches("ALIVE 4/20").count(), 1, "{}", rows[0]);
    }

    #[test]
    fn scoreboard_rows_zone_non_finite_is_safe() {
        for bad in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -25.0,
            f32::MIN,
            f32::MAX,
        ] {
            let rows = scoreboard_rows(&[(1, 50, 25)], bad, bad, true, 0, bad, bad, bad, bad, 1, 1);
            for row in &rows {
                assert!(
                    !row.contains("NaN") && !row.contains("inf") && !row.contains("-"),
                    "non-finite leak {row:?} for {bad}"
                );
            }
            assert!(rows[0].contains("ALIVE 1/1"), "{:?}", rows[0]);
            assert!(rows[0].contains("ZONE R"), "{:?}", rows[0]);
            assert!(rows[0].contains("NEXT "), "{:?}", rows[0]);
            if !bad.is_finite() || bad <= 0.0 {
                assert!(rows[0].ends_with("NEXT 0:00"), "{:?}", rows[0]);
            }
        }
        // NaN/negative zone radius prints as R0m without panicking.
        let rows = scoreboard_rows(&[], 50.0, 20.0, true, 0, 100.0, 100.0, f32::NAN, 0.0, 1, 2);
        assert_eq!(rows[0], "SCOREBOARD  ALIVE 1/2  ZONE R0m  NEXT 0:00");
        assert_eq!(rows[1], "YOU  HP 50/100  SH 20/100  KILLS 0");
        let rows = scoreboard_rows(
            &[],
            f32::NAN,
            f32::NAN,
            true,
            0,
            100.0,
            100.0,
            -10.0,
            0.0,
            1,
            2,
        );
        assert_eq!(rows[1], "YOU  HP 0/100  SH 0/100  KILLS 0");
    }

    #[test]
    fn scoreboard_rows_remote_hp_boundaries() {
        let remotes = [(0u16, 1u8, 0u8), (1, 0, 100), (2, 255, 255), (3, 99, 1)];
        let rows = scoreboard_rows(&remotes, 100.0, 0.0, true, 9, 100.0, 100.0, 0.0, 0.0, 4, 4);
        assert_eq!(rows[0], "SCOREBOARD  ALIVE 4/4  ZONE R0m  NEXT 0:00");
        assert_eq!(rows[1], "YOU  HP 100/100  SH 0/100  KILLS 9");
        assert_eq!(rows[2], "#0  1/100  SH 0/100");
        assert_eq!(rows[3], "#1  OUT");
        assert_eq!(rows[4], "#2  255/100  SH 255/100");
        assert_eq!(rows[5], "#3  99/100  SH 1/100");
    }

    #[test]
    fn scoreboard_rows_header_includes_next_shrink() {
        let header = |zone_next_s: f32| {
            scoreboard_rows(
                &[],
                100.0,
                50.0,
                true,
                0,
                100.0,
                100.0,
                100.0,
                zone_next_s,
                1,
                2,
            )[0]
            .clone()
        };
        assert_eq!(header(75.0), "SCOREBOARD  ALIVE 1/2  ZONE R100m  NEXT 1:15");
        assert!(header(75.0).ends_with("NEXT 1:15"));
        assert_eq!(header(0.0), "SCOREBOARD  ALIVE 1/2  ZONE R100m  NEXT 0:00");
        assert_eq!(
            header(-12.5),
            "SCOREBOARD  ALIVE 1/2  ZONE R100m  NEXT 0:00"
        );
        assert_eq!(
            header(f32::NAN),
            "SCOREBOARD  ALIVE 1/2  ZONE R100m  NEXT 0:00"
        );
        assert_eq!(
            header(f32::INFINITY),
            "SCOREBOARD  ALIVE 1/2  ZONE R100m  NEXT 0:00"
        );
        assert_eq!(
            header(f32::NEG_INFINITY),
            "SCOREBOARD  ALIVE 1/2  ZONE R100m  NEXT 0:00"
        );
        // Truncation convention mirrors format_status's zone timer.
        assert!(format_status(2, 59.9, 100.0, 1, 2, 0).contains("ZONE 0:59"));
        assert!(header(59.9).ends_with("NEXT 0:59"));
        assert!(header(60.0).ends_with("NEXT 1:00"));
        assert!(header(90.0).ends_with("NEXT 1:30"));
        assert!(header(3599.0).ends_with("NEXT 59:59"));
        assert!(header(3600.0).ends_with("NEXT 60:00"));
    }

    #[test]
    fn scoreboard_rows_local_shield_rounds_and_sanitizes() {
        let rows = scoreboard_rows(&[], 73.6, 50.4, true, 4, 100.0, 100.0, 142.4, 45.0, 5, 12);
        assert_eq!(rows[0], "SCOREBOARD  ALIVE 5/12  ZONE R142m  NEXT 0:45");
        assert_eq!(rows[1], "YOU  HP 74/100  SH 50/100  KILLS 4");
        // Shield rounds to the nearest whole number like HP.
        let rows = scoreboard_rows(&[], 73.6, 50.6, true, 4, 100.0, 100.0, 142.4, 45.0, 5, 12);
        assert_eq!(rows[1], "YOU  HP 74/100  SH 51/100  KILLS 4");
        // NaN, negatives and infinities sanitize to 0.
        for bad in [f32::NAN, -5.0, f32::INFINITY, f32::NEG_INFINITY] {
            let rows = scoreboard_rows(&[], 73.6, bad, true, 4, 100.0, 100.0, 142.4, 45.0, 5, 12);
            assert_eq!(rows[1], "YOU  HP 74/100  SH 0/100  KILLS 4", "shield={bad}");
        }
        // NaN, negative and zero max shields print as 0 denominator.
        for bad_max in [f32::NAN, -1.0, 0.0] {
            let rows =
                scoreboard_rows(&[], 73.6, 50.4, true, 4, 100.0, bad_max, 142.4, 45.0, 5, 12);
            assert_eq!(
                rows[1], "YOU  HP 74/100  SH 50/0  KILLS 4",
                "max_shield={bad_max}"
            );
        }
        // Dead local player stays OUT even with a nonzero shield pool.
        let rows = scoreboard_rows(&[], 0.0, 75.0, false, 4, 100.0, 100.0, 142.4, 45.0, 4, 12);
        assert_eq!(rows[1], "YOU  OUT");
        // Header is unchanged by the local shield field; remote rows use
        // their own snapshot shields.
        let rows = scoreboard_rows(
            &[(3, 80, 25), (1, 0, 50)],
            73.6,
            50.4,
            true,
            4,
            100.0,
            100.0,
            142.4,
            45.0,
            5,
            12,
        );
        assert_eq!(rows[0], "SCOREBOARD  ALIVE 5/12  ZONE R142m  NEXT 0:45");
        assert_eq!(rows[2], "#1  OUT");
        assert_eq!(rows[3], "#3  80/100  SH 25/100");
        // Deterministic across repeated calls.
        let repeat = scoreboard_rows(
            &[(3, 80, 25), (1, 0, 50)],
            73.6,
            50.4,
            true,
            4,
            100.0,
            100.0,
            142.4,
            45.0,
            5,
            12,
        );
        assert_eq!(rows, repeat);
    }

    #[test]
    fn scoreboard_rows_remote_shield_formats_and_sanitizes() {
        let remotes = [(2u16, 60u8, 25u8), (1, 0, 50), (3, 100, 0)];
        let rows = scoreboard_rows(
            &remotes, 75.0, 40.0, true, 2, 100.0, 100.0, 120.0, 30.0, 3, 8,
        );
        assert_eq!(rows.len(), 5, "{rows:?}");
        assert_eq!(rows[0], "SCOREBOARD  ALIVE 3/8  ZONE R120m  NEXT 0:30");
        assert_eq!(rows[1], "YOU  HP 75/100  SH 40/100  KILLS 2");
        assert_eq!(rows[2], "#1  OUT");
        assert_eq!(rows[3], "#2  60/100  SH 25/100");
        assert_eq!(rows[4], "#3  100/100  SH 0/100");
        // Alive remote rows use the sanitized max shield denominator; dead
        // remote shields are ignored and stay OUT.
        for bad_max in [f32::NAN, -1.0, 0.0] {
            let rows = scoreboard_rows(
                &remotes, 75.0, 40.0, true, 2, 100.0, bad_max, 120.0, 30.0, 3, 8,
            );
            assert_eq!(rows[0], "SCOREBOARD  ALIVE 3/8  ZONE R120m  NEXT 0:30");
            assert_eq!(rows[1], "YOU  HP 75/100  SH 40/0  KILLS 2");
            assert_eq!(rows[2], "#1  OUT", "max_shield={bad_max}");
            assert_eq!(rows[3], "#2  60/100  SH 25/0", "max_shield={bad_max}");
            assert_eq!(rows[4], "#3  100/100  SH 0/0", "max_shield={bad_max}");
        }
        // Missing shields default to 0 at the update_hud call site shape:
        // remote rows are sorted ascending by id and deterministic.
        let unsorted = [(3u16, 100u8, 0u8), (2, 60, 25), (1, 0, 50)];
        let rows = scoreboard_rows(
            &unsorted, 75.0, 40.0, true, 2, 100.0, 100.0, 120.0, 30.0, 3, 8,
        );
        let repeat = scoreboard_rows(
            &remotes, 75.0, 40.0, true, 2, 100.0, 100.0, 120.0, 30.0, 3, 8,
        );
        assert_eq!(rows, repeat);
        assert_eq!(
            &rows[2..],
            &["#1  OUT", "#2  60/100  SH 25/100", "#3  100/100  SH 0/100"]
        );
    }

    #[test]
    fn crosshair_hit_pop_zero_when_inactive_or_non_finite() {
        for t in [
            0.0f32,
            -0.0,
            -0.05,
            -1.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::MIN,
        ] {
            let p = crosshair_hit_pop(t);
            assert_eq!(p, 0.0, "timer={t} pop={p}");
        }
    }

    #[test]
    fn crosshair_hit_pop_full_half_and_clamped() {
        // Full pop at and beyond the hitmarker window (clamped to 1.0).
        for t in [CROSS_HIT_POP_S, CROSS_HIT_POP_S * 1.5, 0.2, 5.0, f32::MAX] {
            let p = crosshair_hit_pop(t);
            assert!((p - CROSS_HIT_POP_PX).abs() < 1e-6, "timer={t} pop={p}");
        }
        // Half pop halfway through the window.
        let half = crosshair_hit_pop(CROSS_HIT_POP_S * 0.5);
        assert!((half - CROSS_HIT_POP_PX * 0.5).abs() < 1e-6, "half={half}");
    }

    #[test]
    fn crosshair_hit_pop_monotonic_and_bounded() {
        let steps = 64;
        let mut prev = crosshair_hit_pop(0.0);
        assert_eq!(prev, 0.0);
        for i in 1..=steps {
            let t = CROSS_HIT_POP_S * i as f32 / steps as f32;
            let p = crosshair_hit_pop(t);
            assert!(p >= prev, "timer {t}: {p} below {prev}");
            assert!(
                (0.0..=CROSS_HIT_POP_PX).contains(&p),
                "pop {p} outside 0..={CROSS_HIT_POP_PX}"
            );
            prev = p;
        }
        assert!((prev - CROSS_HIT_POP_PX).abs() < 1e-6, "end={prev}");
    }

    #[test]
    fn crosshair_hit_pop_combines_with_gap_within_extended_cap() {
        let base = crosshair_gap(0.0, 7.0, 0.0, 0.0, false, false);
        assert!((base - CROSS_BASE_PX).abs() < 1e-6, "base={base}");
        let popped =
            (base + crosshair_hit_pop(CROSS_HIT_POP_S)).min(CROSS_CAP_PX + CROSS_HIT_POP_PX);
        assert!(
            (popped - (base + CROSS_HIT_POP_PX)).abs() < 1e-6,
            "popped={popped} base={base}"
        );
        // Worst-case inputs + full pop stay within the extended cap.
        let worst = (crosshair_gap(f32::MAX, 7.0, 9.0, CROSS_MUZZLE_HOT_S, true, true)
            + crosshair_hit_pop(0.2))
        .min(CROSS_CAP_PX + CROSS_HIT_POP_PX);
        assert!(
            (worst - (CROSS_CAP_PX + CROSS_HIT_POP_PX)).abs() < 1e-6,
            "worst={worst}"
        );
        // No hit => gap is untouched.
        assert_eq!(crosshair_hit_pop(0.0), 0.0);
    }

    #[test]
    fn crosshair_hit_pop_weapon_scale_biases_heavy_and_smg() {
        let sniper = crosshair_hit_pop_weapon_scale("sniper");
        let shotgun = crosshair_hit_pop_weapon_scale("shotgun");
        let lmg = crosshair_hit_pop_weapon_scale("lmg");
        let smg = crosshair_hit_pop_weapon_scale("smg");
        let rifle = crosshair_hit_pop_weapon_scale("rifle");
        let empty = crosshair_hit_pop_weapon_scale("");
        let unknown = crosshair_hit_pop_weapon_scale("railgun");
        assert!((sniper - 1.25).abs() < 1e-6, "sniper={sniper}");
        assert!((shotgun - 1.15).abs() < 1e-6, "shotgun={shotgun}");
        assert!((lmg - 1.1).abs() < 1e-6, "lmg={lmg}");
        assert!((smg - 0.85).abs() < 1e-6, "smg={smg}");
        assert_eq!(rifle, 1.0);
        assert_eq!(empty, 1.0);
        assert_eq!(unknown, 1.0);
        for (id, s) in [
            ("sniper", sniper),
            ("shotgun", shotgun),
            ("lmg", lmg),
            ("smg", smg),
            ("rifle", rifle),
            ("", empty),
            ("railgun", unknown),
        ] {
            assert!(s.is_finite() && s > 0.0, "id={id} scale={s}");
            assert!(
                (0.8..=1.3).contains(&s),
                "id={id} scale={s} outside 0.8..=1.3"
            );
            let again = crosshair_hit_pop_weapon_scale(id);
            assert_eq!(s, again, "id={id} not deterministic");
        }
        assert!(sniper > shotgun, "sniper={sniper} shotgun={shotgun}");
        assert!(shotgun > lmg, "shotgun={shotgun} lmg={lmg}");
        assert!(lmg > rifle, "lmg={lmg} rifle={rifle}");
        assert!(rifle > smg, "rifle={rifle} smg={smg}");
    }

    #[test]
    fn crosshair_hit_pop_for_scales_base_pop() {
        let ids = ["sniper", "shotgun", "lmg", "smg", "rifle"];
        let timers = [CROSS_HIT_POP_S, CROSS_HIT_POP_S * 0.5, 0.02];
        for id in ids {
            let scale = crosshair_hit_pop_weapon_scale(id);
            for t in timers {
                let got = crosshair_hit_pop_for(t, id);
                let expected = crosshair_hit_pop(t) * scale;
                assert!(
                    (got - expected).abs() < 1e-6,
                    "id={id} t={t} got={got} expected={expected}"
                );
                if id == "rifle" {
                    let base = crosshair_hit_pop(t);
                    assert!(
                        (got - base).abs() < 1e-6,
                        "rifle t={t} got={got} base={base}"
                    );
                }
            }
        }
        // Full pop at the hitmarker window is scaled per weapon.
        let sniper_full = crosshair_hit_pop_for(CROSS_HIT_POP_S, "sniper");
        let sniper_expected = CROSS_HIT_POP_PX * 1.25;
        assert!(
            (sniper_full - sniper_expected).abs() < 1e-4,
            "sniper full={sniper_full} expected={sniper_expected}"
        );
        let smg_full = crosshair_hit_pop_for(CROSS_HIT_POP_S, "smg");
        let smg_expected = CROSS_HIT_POP_PX * 0.85;
        assert!(
            (smg_full - smg_expected).abs() < 1e-4,
            "smg full={smg_full} expected={smg_expected}"
        );
        // Inactive or non-finite timers still yield zero for every id.
        let inactive = [0.0f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            for t in inactive {
                let p = crosshair_hit_pop_for(t, id);
                assert_eq!(p, 0.0, "id={id} t={t} pop={p}");
            }
        }
        // Linear ramp sweep at the extremes of the weapon scale range.
        for id in ["sniper", "smg"] {
            let scale = crosshair_hit_pop_weapon_scale(id);
            let upper = CROSS_HIT_POP_PX * scale + 1e-5;
            let mut prev = crosshair_hit_pop_for(0.0, id);
            assert_eq!(prev, 0.0);
            for i in 1..=100 {
                let t = CROSS_HIT_POP_S * i as f32 / 100.0;
                let p = crosshair_hit_pop_for(t, id);
                assert!(p.is_finite(), "id={id} i={i} p={p}");
                assert!(
                    (-1e-5..=upper).contains(&p),
                    "id={id} i={i} p={p} upper={upper}"
                );
                assert!(p >= prev, "id={id} i={i} p={p} below prev={prev}");
                let again = crosshair_hit_pop_for(t, id);
                assert_eq!(p, again, "id={id} i={i} not deterministic");
                prev = p;
            }
        }
    }

    #[test]
    fn crosshair_hit_pop_event_kill_boost_and_body_parity() {
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "railgun"];
        let all_timers = [
            0.0f32,
            -0.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            CROSS_HIT_POP_S * 0.25,
            CROSS_HIT_POP_S,
            CROSS_HIT_POP_S * 2.0,
        ];
        for id in ids {
            for t in all_timers {
                let body = crosshair_hit_pop_event(t, id, false);
                let base = crosshair_hit_pop_for(t, id);
                assert_eq!(
                    body.to_bits(),
                    base.to_bits(),
                    "id={id} t={t} body={body} base={base}"
                );
            }
        }
        // Invalid timers add nothing even on a kill confirm.
        for t in [0.0f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for id in ids {
                let p = crosshair_hit_pop_event(t, id, true);
                assert_eq!(p, 0.0, "id={id} t={t} kill pop={p}");
            }
        }
        // Valid timers: kill pop is exactly body pop times the boost.
        let samples = [
            CROSS_HIT_POP_S,
            CROSS_HIT_POP_S * 0.5,
            CROSS_HIT_POP_S * 2.0,
        ];
        for id in ids {
            for t in samples {
                let kill = crosshair_hit_pop_event(t, id, true);
                let expected = crosshair_hit_pop_for(t, id) * HIT_KILL_POP_BOOST;
                assert!(
                    (kill - expected).abs() < 1e-5,
                    "id={id} t={t} kill={kill} expected={expected}"
                );
            }
        }
        // Kill peaks at the full hitmarker window.
        let rifle_kill = crosshair_hit_pop_event(CROSS_HIT_POP_S, "rifle", true);
        assert!((rifle_kill - 6.25).abs() < 1e-4, "rifle kill={rifle_kill}");
        let sniper_kill = crosshair_hit_pop_event(CROSS_HIT_POP_S, "sniper", true);
        assert!(
            (sniper_kill - 7.8125).abs() < 1e-4,
            "sniper kill={sniper_kill}"
        );
        let smg_kill = crosshair_hit_pop_event(CROSS_HIT_POP_S, "smg", true);
        assert!((smg_kill - 5.3125).abs() < 1e-4, "smg kill={smg_kill}");
        for id in ["sniper", "rifle", "smg"] {
            let kill = crosshair_hit_pop_event(CROSS_HIT_POP_S, id, true);
            let body = crosshair_hit_pop_event(CROSS_HIT_POP_S, id, false);
            assert!(kill > body, "id={id} kill={kill} body={body}");
        }
        // Sweep the decay window: finite, bounded, deterministic and
        // non-decreasing in the timer.
        let upper = CROSS_HIT_POP_PX * 1.3 * 1.25 + 1e-4;
        for id in ["sniper", "smg"] {
            let mut prev = crosshair_hit_pop_event(0.0, id, true);
            assert_eq!(prev, 0.0);
            for i in 1..=100 {
                let t = CROSS_HIT_POP_S * 1.5 * i as f32 / 100.0;
                let p = crosshair_hit_pop_event(t, id, true);
                assert!(p.is_finite(), "id={id} i={i} p={p}");
                assert!(
                    (-1e-6..=upper).contains(&p),
                    "id={id} i={i} p={p} upper={upper}"
                );
                assert!(p >= prev, "id={id} i={i} p={p} below prev={prev}");
                let again = crosshair_hit_pop_event(t, id, true);
                assert_eq!(p, again, "id={id} i={i} not deterministic");
                prev = p;
            }
            assert!(
                (prev - CROSS_HIT_POP_PX * crosshair_hit_pop_weapon_scale(id) * 1.25).abs() < 1e-4,
                "id={id} full kill pop={prev}"
            );
        }
        // Just above zero the kill pop is small, positive and shrinks as the
        // timer decreases toward zero.
        let tiny = crosshair_hit_pop_event(1e-4, "rifle", true);
        let tinier = crosshair_hit_pop_event(1e-5, "rifle", true);
        let zero = crosshair_hit_pop_event(0.0, "rifle", true);
        assert!(tiny > 0.0 && tiny < 0.1, "tiny={tiny}");
        assert!(tinier <= tiny, "tinier={tinier} tiny={tiny}");
        assert_eq!(zero, 0.0, "zero={zero}");
        let body_tiny = crosshair_hit_pop_event(1e-4, "rifle", false);
        assert!(body_tiny > 0.0, "body_tiny={body_tiny}");
        assert!(tiny > body_tiny, "tiny={tiny} body_tiny={body_tiny}");
    }

    #[test]
    fn crosshair_hit_pop_cap_for_body_and_kill() {
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "railgun"];
        let lower = 4.0 - 1e-5;
        let upper = 8.125 + 1e-5;
        for id in ids {
            let scale = crosshair_hit_pop_weapon_scale(id);
            let body_cap = crosshair_hit_pop_cap_for(id, false);
            let expected_body = CROSS_HIT_POP_PX * scale;
            assert!(
                (body_cap - expected_body).abs() < 1e-6,
                "id={id} body_cap={body_cap} expected={expected_body}"
            );
            let kill_cap = crosshair_hit_pop_cap_for(id, true);
            let expected_kill = body_cap * HIT_KILL_POP_BOOST;
            assert!(
                (kill_cap - expected_kill).abs() < 1e-6,
                "id={id} kill_cap={kill_cap} expected={expected_kill}"
            );
            assert!(
                body_cap.is_finite() && body_cap > 0.0,
                "id={id} body={body_cap}"
            );
            assert!(
                kill_cap.is_finite() && kill_cap > 0.0,
                "id={id} kill={kill_cap}"
            );
            assert!(
                (lower..=upper).contains(&body_cap),
                "id={id} body_cap={body_cap} outside bounds"
            );
            assert!(
                (lower..=upper).contains(&kill_cap),
                "id={id} kill_cap={kill_cap} outside bounds"
            );
            let body_full = crosshair_hit_pop_event(CROSS_HIT_POP_S, id, false);
            let kill_full = crosshair_hit_pop_event(CROSS_HIT_POP_S, id, true);
            assert!(
                body_cap >= body_full,
                "id={id} body_cap={body_cap} body_full={body_full}"
            );
            assert!(
                kill_cap >= kill_full,
                "id={id} kill_cap={kill_cap} kill_full={kill_full}"
            );
            // Deterministic.
            assert_eq!(body_cap, crosshair_hit_pop_cap_for(id, false));
            assert_eq!(kill_cap, crosshair_hit_pop_cap_for(id, true));
            assert!(
                kill_cap > body_cap,
                "id={id} kill_cap={kill_cap} body_cap={body_cap}"
            );
        }
        // Named per-weapon caps.
        let rifle_body = crosshair_hit_pop_cap_for("rifle", false);
        let rifle_kill = crosshair_hit_pop_cap_for("rifle", true);
        assert!((rifle_body - 5.0).abs() < 1e-5, "rifle body={rifle_body}");
        assert!((rifle_kill - 6.25).abs() < 1e-5, "rifle kill={rifle_kill}");
        let sniper_body = crosshair_hit_pop_cap_for("sniper", false);
        let sniper_kill = crosshair_hit_pop_cap_for("sniper", true);
        assert!(
            (sniper_body - 6.25).abs() < 1e-5,
            "sniper body={sniper_body}"
        );
        assert!(
            (sniper_kill - 7.8125).abs() < 1e-5,
            "sniper kill={sniper_kill}"
        );
        let smg_body = crosshair_hit_pop_cap_for("smg", false);
        let smg_kill = crosshair_hit_pop_cap_for("smg", true);
        assert!((smg_body - 4.25).abs() < 1e-5, "smg body={smg_body}");
        assert!((smg_kill - 5.3125).abs() < 1e-5, "smg kill={smg_kill}");
    }

    #[test]
    fn hitmarker_font_size_pops_and_decays() {
        // Non-positive and non-finite timers rest at the base 34 px size.
        for t in [
            0.0f32,
            -0.0,
            -0.1,
            -1.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::MIN,
        ] {
            let s = hitmarker_font_size(t);
            assert_eq!(s, HITMARKER_BASE_FONT_PX, "timer={t} size={s}");
            assert_eq!(s, 34.0, "timer={t} size={s}");
        }
        // Peak pop right at the full hitmarker window: 34 * 1.35 = 45.9 px.
        let peak = 34.0 * 1.35;
        let full = hitmarker_font_size(CROSS_HIT_POP_S);
        assert!((full - peak).abs() < 1e-4, "full={full}");
        // Halfway through the window: 34 * 1.175 = 39.95 px.
        let half = hitmarker_font_size(CROSS_HIT_POP_S * 0.5);
        assert!((half - 34.0 * 1.175).abs() < 1e-4, "half={half}");
        // Timers beyond the window clamp to the same peak.
        let long = hitmarker_font_size(CROSS_HIT_POP_S * 2.0);
        assert!((long - peak).abs() < 1e-4, "long={long}");
        // Sweep the whole decay window: finite, bounded, non-decreasing in
        // the timer and deterministic.
        let mut prev = hitmarker_font_size(0.0);
        for i in 0..=100 {
            let t = CROSS_HIT_POP_S * i as f32 / 100.0;
            let s = hitmarker_font_size(t);
            assert!(s.is_finite(), "timer={t} size={s}");
            assert!(
                (34.0 - 1e-5..=45.9 + 1e-5).contains(&s),
                "timer={t} size={s} outside 34.0..=45.9"
            );
            assert!(s >= prev, "timer={t}: {s} below {prev}");
            assert_eq!(s, hitmarker_font_size(t), "timer={t} not deterministic");
            prev = s;
        }
        // Constants are sane.
        let base = HITMARKER_BASE_FONT_PX;
        let amp = HITMARKER_POP_SCALE_AMP;
        assert!(base.is_finite() && base > 0.0);
        assert!(amp.is_finite() && amp > 0.0);
        assert!(amp < 1.0);
    }

    #[test]
    fn hitmarker_font_size_matches_spawn_base() {
        // Spawn size in `spawn_hud` is `HITMARKER_BASE_FONT_PX`.
        assert_eq!(HITMARKER_BASE_FONT_PX, 34.0);
        assert_eq!(hitmarker_font_size(0.0), HITMARKER_BASE_FONT_PX);
        // Strictly larger at full hit strength than mid-window, and strictly
        // larger mid-window than at rest.
        assert!(hitmarker_font_size(CROSS_HIT_POP_S) > hitmarker_font_size(CROSS_HIT_POP_S * 0.5));
        assert!(hitmarker_font_size(CROSS_HIT_POP_S * 0.5) > hitmarker_font_size(0.0));
        // Shared 0.1 s window with the crosshair hit pop / hitmarker timer.
        assert_eq!(CROSS_HIT_POP_S, 0.1);
    }

    #[test]
    fn hit_sub_font_size_pops_and_decays() {
        // Non-positive and non-finite timers rest at the base 16 px size.
        for t in [
            0.0f32,
            -0.0,
            -0.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let s = hit_sub_font_size(t);
            assert_eq!(s, HIT_SUB_BASE_FONT_PX, "timer={t} size={s}");
            assert_eq!(s, 16.0, "timer={t} size={s}");
        }
        // Peak pop right at the full hitmarker window: 16 * 1.35 = 21.6 px.
        let peak = 16.0 * 1.35;
        let full = hit_sub_font_size(CROSS_HIT_POP_S);
        assert!((full - peak).abs() < 1e-4, "full={full}");
        // Halfway through the window: 16 * 1.175 = 18.8 px.
        let half = hit_sub_font_size(CROSS_HIT_POP_S * 0.5);
        assert!((half - 16.0 * 1.175).abs() < 1e-4, "half={half}");
        // Timers beyond the window clamp to the same peak.
        let long = hit_sub_font_size(CROSS_HIT_POP_S * 2.0);
        assert!((long - peak).abs() < 1e-4, "long={long}");
        // Sweep the whole decay window: finite, bounded, non-decreasing in
        // the timer and deterministic.
        let mut prev = hit_sub_font_size(0.0);
        for i in 0..=100 {
            let t = CROSS_HIT_POP_S * i as f32 / 100.0;
            let s = hit_sub_font_size(t);
            assert!(s.is_finite(), "timer={t} size={s}");
            assert!(
                (16.0 - 1e-5..=21.6 + 1e-5).contains(&s),
                "timer={t} size={s} outside 16.0..=21.6"
            );
            assert!(s >= prev, "timer={t}: {s} below {prev}");
            assert_eq!(s, hit_sub_font_size(t), "timer={t} not deterministic");
            prev = s;
        }
        // Same window shape as the hitmarker pop: normalised curves match.
        for t in [0.0f32, 0.025, 0.05, 0.075, 0.1, 0.2] {
            let sub_ratio = hit_sub_font_size(t) / HIT_SUB_BASE_FONT_PX;
            let mark_ratio = hitmarker_font_size(t) / HITMARKER_BASE_FONT_PX;
            assert!(
                (sub_ratio - mark_ratio).abs() < 1e-5,
                "timer={t}: sub ratio {sub_ratio} != hitmarker ratio {mark_ratio}"
            );
        }
        // Constants are sane.
        let base = HIT_SUB_BASE_FONT_PX;
        let amp = HIT_SUB_POP_SCALE_AMP;
        assert!(base.is_finite() && base > 0.0);
        assert!(amp.is_finite() && amp > 0.0);
        assert!(amp < 1.0);
    }

    #[test]
    fn hit_sub_font_size_matches_spawn_base() {
        // Spawn size in `spawn_hud` is `HIT_SUB_BASE_FONT_PX`.
        assert_eq!(HIT_SUB_BASE_FONT_PX, 16.0);
        assert_eq!(hit_sub_font_size(0.0), HIT_SUB_BASE_FONT_PX);
        // Strictly larger at full hit strength than mid-window, and strictly
        // larger mid-window than at rest.
        assert!(hit_sub_font_size(CROSS_HIT_POP_S) > hit_sub_font_size(CROSS_HIT_POP_S * 0.5));
        assert!(hit_sub_font_size(CROSS_HIT_POP_S * 0.5) > hit_sub_font_size(0.0));
        // The subline peak stays smaller than the hitmarker `X` peak.
        let sub_peak = hit_sub_font_size(CROSS_HIT_POP_S);
        let mark_peak = hitmarker_font_size(CROSS_HIT_POP_S);
        assert!((sub_peak - 21.6).abs() < 1e-4, "sub_peak={sub_peak}");
        assert!((mark_peak - 45.9).abs() < 1e-4, "mark_peak={mark_peak}");
        assert!(
            sub_peak < mark_peak,
            "subline peak {sub_peak} should stay smaller than hitmarker peak {mark_peak}"
        );
    }

    #[test]
    fn hitmarker_font_size_for_scales_pop_amplitude_by_weapon() {
        let base = HITMARKER_BASE_FONT_PX;
        let amp = HITMARKER_POP_SCALE_AMP;
        let window = CROSS_HIT_POP_S;
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "railgun"];
        // Non-positive and non-finite timers rest at the 34 px base for
        // every weapon.
        for id in ids {
            for t in [
                0.0f32,
                -0.0,
                -0.1,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                let s = hitmarker_font_size_for(t, id);
                assert_eq!(s, base, "id={id} timer={t} size={s}");
                assert_eq!(s, 34.0, "id={id} timer={t} size={s}");
            }
        }
        // Finite timers follow the shared curve scaled by the per-weapon
        // pop amplitude.
        for id in ids {
            let w = crosshair_hit_pop_weapon_scale(id);
            for t in [window, window * 0.5, window * 2.0] {
                let frac = (t / window).clamp(0.0, 1.0);
                let expected = base * (1.0 + amp * w * frac);
                let s = hitmarker_font_size_for(t, id);
                assert!(
                    (s - expected).abs() < 1e-5,
                    "id={id} timer={t}: {s} != {expected}"
                );
            }
        }
        // Rifle, empty and unknown ids reproduce the original pop exactly.
        for id in ["rifle", "", "railgun"] {
            for t in [0.0f32, window * 0.25, window * 0.5, window, window * 2.0] {
                let s = hitmarker_font_size_for(t, id);
                let orig = hitmarker_font_size(t);
                assert!((s - orig).abs() < 1e-6, "id={id} timer={t}: {s} != {orig}");
            }
        }
        // Full-window peaks: sniper 34 * 1.4375 = 48.875 px, SMG
        // 34 * 1.2975 = 44.115 px.
        let sniper_full = hitmarker_font_size_for(window, "sniper");
        assert!(
            (sniper_full - 34.0 * (1.0 + 0.35 * 1.25)).abs() < 1e-4,
            "sniper_full={sniper_full}"
        );
        let smg_full = hitmarker_font_size_for(window, "smg");
        assert!(
            (smg_full - 34.0 * (1.0 + 0.35 * 0.85)).abs() < 1e-4,
            "smg_full={smg_full}"
        );
        // Heavy weapons punch bigger; the SMG stays tighter than the rifle.
        let rifle_peak = hitmarker_font_size_for(window, "rifle");
        assert!(
            sniper_full > rifle_peak,
            "sniper {sniper_full} <= rifle {rifle_peak}"
        );
        assert!(
            rifle_peak > smg_full,
            "rifle {rifle_peak} <= smg {smg_full}"
        );
        // Sweep past the full pop window: finite, bounded, non-decreasing
        // up to the window and deterministic.
        let upper = base * (1.0 + amp * 1.3) + 1e-4;
        for id in ["sniper", "smg"] {
            let mut prev = hitmarker_font_size_for(0.0, id);
            for i in 0..100 {
                let t = window * 1.5 * i as f32 / 99.0;
                let s = hitmarker_font_size_for(t, id);
                assert!(s.is_finite(), "id={id} timer={t} size={s}");
                assert!(
                    (base - 1e-5..=upper).contains(&s),
                    "id={id} timer={t} size={s} out of bounds"
                );
                if t <= window {
                    assert!(s >= prev, "id={id} timer={t}: {s} below {prev}");
                }
                assert_eq!(
                    s,
                    hitmarker_font_size_for(t, id),
                    "id={id} timer={t} not deterministic"
                );
                prev = s;
            }
        }
    }

    #[test]
    fn hit_sub_font_size_for_scales_pop_amplitude_by_weapon() {
        let base = HIT_SUB_BASE_FONT_PX;
        let amp = HIT_SUB_POP_SCALE_AMP;
        let window = CROSS_HIT_POP_S;
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "railgun"];
        // Non-positive and non-finite timers rest at the 16 px base for
        // every weapon.
        for id in ids {
            for t in [
                0.0f32,
                -0.0,
                -0.1,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                let s = hit_sub_font_size_for(t, id);
                assert_eq!(s, base, "id={id} timer={t} size={s}");
                assert_eq!(s, 16.0, "id={id} timer={t} size={s}");
            }
        }
        // Finite timers follow the shared curve scaled by the per-weapon
        // pop amplitude.
        for id in ids {
            let w = crosshair_hit_pop_weapon_scale(id);
            for t in [window, window * 0.5, window * 2.0] {
                let frac = (t / window).clamp(0.0, 1.0);
                let expected = base * (1.0 + amp * w * frac);
                let s = hit_sub_font_size_for(t, id);
                assert!(
                    (s - expected).abs() < 1e-5,
                    "id={id} timer={t}: {s} != {expected}"
                );
            }
        }
        // Rifle, empty and unknown ids reproduce the original pop exactly.
        for id in ["rifle", "", "railgun"] {
            for t in [0.0f32, window * 0.25, window * 0.5, window, window * 2.0] {
                let s = hit_sub_font_size_for(t, id);
                let orig = hit_sub_font_size(t);
                assert!((s - orig).abs() < 1e-6, "id={id} timer={t}: {s} != {orig}");
            }
        }
        // Full-window peaks: sniper 16 * 1.4375 = 23.0 px, SMG
        // 16 * 1.2975 = 20.76 px.
        let sniper_full = hit_sub_font_size_for(window, "sniper");
        assert!(
            (sniper_full - 16.0 * 1.4375).abs() < 1e-4,
            "sniper_full={sniper_full}"
        );
        let smg_full = hit_sub_font_size_for(window, "smg");
        assert!(
            (smg_full - 16.0 * 1.2975).abs() < 1e-4,
            "smg_full={smg_full}"
        );
        // Heavy weapons punch bigger; the SMG stays tighter than the rifle.
        let rifle_peak = hit_sub_font_size_for(window, "rifle");
        assert!(
            sniper_full > rifle_peak,
            "sniper {sniper_full} <= rifle {rifle_peak}"
        );
        assert!(
            rifle_peak > smg_full,
            "rifle {rifle_peak} <= smg {smg_full}"
        );
        // Sweep past the full pop window: finite, bounded, non-decreasing
        // up to the window and deterministic.
        let upper = base * (1.0 + amp * 1.3) + 1e-4;
        for id in ["sniper", "smg"] {
            let mut prev = hit_sub_font_size_for(0.0, id);
            for i in 0..100 {
                let t = window * 1.5 * i as f32 / 99.0;
                let s = hit_sub_font_size_for(t, id);
                assert!(s.is_finite(), "id={id} timer={t} size={s}");
                assert!(
                    (base - 1e-5..=upper).contains(&s),
                    "id={id} timer={t} size={s} out of bounds"
                );
                if t <= window {
                    assert!(s >= prev, "id={id} timer={t}: {s} below {prev}");
                }
                assert_eq!(
                    s,
                    hit_sub_font_size_for(t, id),
                    "id={id} timer={t} not deterministic"
                );
                prev = s;
            }
        }
    }

    #[test]
    fn hit_kill_pop_boost_constant_and_body_parity() {
        let boost = HIT_KILL_POP_BOOST;
        assert!(boost.is_finite(), "boost={boost}");
        assert!(boost > 1.0, "boost={boost}");
        assert!(boost < 2.0, "boost={boost}");
        assert!((boost - 1.25).abs() < 1e-6, "boost={boost}");
        let window = CROSS_HIT_POP_S;
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "railgun"];
        let timers = [
            0.0f32,
            -0.1,
            f32::NAN,
            f32::INFINITY,
            window * 0.25,
            window,
            window * 2.0,
        ];
        for id in ids {
            for t in timers {
                let mark_event = hitmarker_font_size_event(t, id, false);
                let mark_for = hitmarker_font_size_for(t, id);
                assert_eq!(
                    mark_event.to_bits(),
                    mark_for.to_bits(),
                    "id={id} timer={t}: body hit {mark_event} != {mark_for}"
                );
                let sub_event = hit_sub_font_size_event(t, id, false);
                let sub_for = hit_sub_font_size_for(t, id);
                assert_eq!(
                    sub_event.to_bits(),
                    sub_for.to_bits(),
                    "id={id} timer={t}: body subline {sub_event} != {sub_for}"
                );
            }
        }
    }

    #[test]
    fn hitmarker_font_size_event_boosts_kill_confirms() {
        let base = HITMARKER_BASE_FONT_PX;
        let amp = HITMARKER_POP_SCALE_AMP;
        let boost = HIT_KILL_POP_BOOST;
        let window = CROSS_HIT_POP_S;
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "railgun"];
        // Non-positive and non-finite timers rest at the 34 px base even on
        // a kill confirm.
        for id in ids {
            for t in [
                0.0f32,
                -0.0,
                -0.1,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                let s = hitmarker_font_size_event(t, id, true);
                assert_eq!(s, 34.0, "id={id} timer={t} size={s}");
                assert_eq!(s, base, "id={id} timer={t} size={s}");
            }
        }
        // Full-window kill peaks: rifle 34 * 1.4375 = 48.875 px, sniper
        // 34 * 1.546875 = 52.59375 px, SMG 34 * 1.371875 = 46.64375 px.
        let rifle_full = hitmarker_font_size_event(window, "rifle", true);
        assert!(
            (rifle_full - 34.0 * 1.4375).abs() < 1e-4,
            "rifle_full={rifle_full}"
        );
        let sniper_full = hitmarker_font_size_event(window, "sniper", true);
        assert!(
            (sniper_full - 34.0 * 1.546875).abs() < 1e-4,
            "sniper_full={sniper_full}"
        );
        let smg_full = hitmarker_font_size_event(window, "smg", true);
        assert!(
            (smg_full - 34.0 * 1.371875).abs() < 1e-4,
            "smg_full={smg_full}"
        );
        // Finite timers follow the boosted per-weapon curve.
        for id in ids {
            let w = crosshair_hit_pop_weapon_scale(id);
            for t in [window, window * 0.5, window * 2.0] {
                let frac = (t / window).clamp(0.0, 1.0);
                let expected = 34.0 * (1.0 + 0.35 * w * 1.25 * frac);
                let s = hitmarker_font_size_event(t, id, true);
                assert!(
                    (s - expected).abs() < 1e-5,
                    "id={id} timer={t}: {s} != {expected} (amp={amp}, boost={boost})"
                );
            }
        }
        // Kill confirms pop noticeably bigger than body hits at full timer.
        for id in ["sniper", "rifle", "smg"] {
            let kill = hitmarker_font_size_event(window, id, true);
            let body = hitmarker_font_size_event(window, id, false);
            assert!(kill > body, "id={id}: kill {kill} <= body {body}");
        }
        // Sweep past the full pop window: finite, bounded, non-decreasing
        // up to the window and deterministic.
        let upper = 34.0 * (1.0 + 0.35 * 1.25 * 1.3) + 1e-4;
        for id in ["sniper", "smg"] {
            let mut prev = hitmarker_font_size_event(0.0, id, true);
            for i in 0..100 {
                let t = window * 1.5 * i as f32 / 99.0;
                let s = hitmarker_font_size_event(t, id, true);
                assert!(s.is_finite(), "id={id} timer={t} size={s}");
                assert!(
                    (base - 1e-5..=upper).contains(&s),
                    "id={id} timer={t} size={s} out of bounds"
                );
                if t <= window {
                    assert!(s >= prev, "id={id} timer={t}: {s} below {prev}");
                }
                assert_eq!(
                    s,
                    hitmarker_font_size_event(t, id, true),
                    "id={id} timer={t} not deterministic"
                );
                prev = s;
            }
        }
    }

    #[test]
    fn hit_sub_font_size_event_boosts_kill_confirms() {
        let base = HIT_SUB_BASE_FONT_PX;
        let amp = HIT_SUB_POP_SCALE_AMP;
        let boost = HIT_KILL_POP_BOOST;
        let window = CROSS_HIT_POP_S;
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "railgun"];
        // Non-positive and non-finite timers rest at the 16 px base even on
        // a kill confirm.
        for id in ids {
            for t in [
                0.0f32,
                -0.0,
                -0.1,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                let s = hit_sub_font_size_event(t, id, true);
                assert_eq!(s, 16.0, "id={id} timer={t} size={s}");
                assert_eq!(s, base, "id={id} timer={t} size={s}");
            }
        }
        // Full-window kill peaks: rifle 23.0 px, sniper 24.75 px, SMG
        // 21.95 px.
        let rifle_full = hit_sub_font_size_event(window, "rifle", true);
        assert!((rifle_full - 23.0).abs() < 1e-4, "rifle_full={rifle_full}");
        let sniper_full = hit_sub_font_size_event(window, "sniper", true);
        assert!(
            (sniper_full - 24.75).abs() < 1e-4,
            "sniper_full={sniper_full}"
        );
        let smg_full = hit_sub_font_size_event(window, "smg", true);
        assert!((smg_full - 21.95).abs() < 1e-4, "smg_full={smg_full}");
        // Finite timers follow the boosted per-weapon curve.
        for id in ids {
            let w = crosshair_hit_pop_weapon_scale(id);
            for t in [window, window * 0.5, window * 2.0] {
                let frac = (t / window).clamp(0.0, 1.0);
                let expected = 16.0 * (1.0 + 0.35 * w * 1.25 * frac);
                let s = hit_sub_font_size_event(t, id, true);
                assert!(
                    (s - expected).abs() < 1e-5,
                    "id={id} timer={t}: {s} != {expected} (amp={amp}, boost={boost})"
                );
            }
        }
        // Kill confirms pop noticeably bigger than body hits at full timer.
        for id in ["sniper", "rifle", "smg"] {
            let kill = hit_sub_font_size_event(window, id, true);
            let body = hit_sub_font_size_event(window, id, false);
            assert!(kill > body, "id={id}: kill {kill} <= body {body}");
        }
        // Sweep past the full pop window: finite, bounded, non-decreasing
        // up to the window and deterministic.
        let upper = 16.0 * (1.0 + 0.35 * 1.25 * 1.3) + 1e-4;
        for id in ["sniper", "smg"] {
            let mut prev = hit_sub_font_size_event(0.0, id, true);
            for i in 0..100 {
                let t = window * 1.5 * i as f32 / 99.0;
                let s = hit_sub_font_size_event(t, id, true);
                assert!(s.is_finite(), "id={id} timer={t} size={s}");
                assert!(
                    (base - 1e-5..=upper).contains(&s),
                    "id={id} timer={t} size={s} out of bounds"
                );
                if t <= window {
                    assert!(s >= prev, "id={id} timer={t}: {s} below {prev}");
                }
                assert_eq!(
                    s,
                    hit_sub_font_size_event(t, id, true),
                    "id={id} timer={t} not deterministic"
                );
                prev = s;
            }
        }
    }

    #[test]
    fn hitmarker_eased_pop_helpers_settle_quadratically() {
        let s = CROSS_HIT_POP_S;
        let base = HITMARKER_BASE_FONT_PX;
        let amp = HITMARKER_POP_SCALE_AMP;
        let sub_base = HIT_SUB_BASE_FONT_PX;
        let sub_amp = HIT_SUB_POP_SCALE_AMP;
        let boost = HIT_KILL_POP_BOOST;
        assert!((s - 0.1).abs() < 1e-6, "window {s} != 0.1");
        assert!((base - 34.0).abs() < 1e-6, "base {base} != 34.0");
        assert!((amp - 0.35).abs() < 1e-6, "amp {amp} != 0.35");
        assert!(
            (sub_base - 16.0).abs() < 1e-6,
            "sub base {sub_base} != 16.0"
        );
        assert!((sub_amp - 0.35).abs() < 1e-6, "sub amp {sub_amp} != 0.35");
        assert!((boost - 1.25).abs() < 1e-6, "boost {boost} != 1.25");
        let bad_timers = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.05];
        let ids = ["rifle", "sniper", "smg", "lmg", "shotgun"];
        for id in ids {
            let w = crosshair_hit_pop_weapon_scale(id);
            for killed in [false, true] {
                let k = if killed { boost } else { 1.0 };
                let peak = base * (1.0 + amp * w * k);
                let sub_peak = sub_base * (1.0 + sub_amp * w * k);
                for timer in bad_timers {
                    let got = hitmarker_font_size_event_eased(timer, id, killed);
                    assert_eq!(
                        got, base,
                        "id={id} killed={killed} timer={timer} size={got}"
                    );
                    let sub = hit_sub_font_size_event_eased(timer, id, killed);
                    assert_eq!(
                        sub, sub_base,
                        "id={id} killed={killed} timer={timer} sub={sub}"
                    );
                }
                // Full-timer (and over-long, clamped) peaks match the legacy
                // linear curve exactly.
                for timer in [s, s * 2.0] {
                    let want = base * (1.0 + amp * w * k);
                    let got = hitmarker_font_size_event_eased(timer, id, killed);
                    assert!(
                        (got - want).abs() < 1e-5,
                        "id={id} killed={killed} timer={timer}: {got} != {want}"
                    );
                    let sub_want = sub_base * (1.0 + sub_amp * w * k);
                    let sub = hit_sub_font_size_event_eased(timer, id, killed);
                    assert!(
                        (sub - sub_want).abs() < 1e-5,
                        "id={id} killed={killed} timer={timer}: sub {sub} != {sub_want}"
                    );
                }
                // Quadratic ease: at u = 0.5 the pop factor is 0.25, at
                // u = 0.25 it is 0.0625 and at u = 0.75 it is 0.5625.
                for (frac, ease) in [(0.5_f32, 0.25_f32), (0.25, 0.0625), (0.75, 0.5625)] {
                    let timer = s * frac;
                    let want = base * (1.0 + amp * w * k * ease);
                    let got = hitmarker_font_size_event_eased(timer, id, killed);
                    assert!(
                        (got - want).abs() < 1e-5,
                        "id={id} killed={killed} frac={frac}: {got} != {want}"
                    );
                    let sub_want = sub_base * (1.0 + sub_amp * w * k * ease);
                    let sub = hit_sub_font_size_event_eased(timer, id, killed);
                    assert!(
                        (sub - sub_want).abs() < 1e-5,
                        "id={id} killed={killed} frac={frac}: sub {sub} != {sub_want}"
                    );
                }
                // Half-timer expected values: rifle body X 36.975 px, rifle
                // kill X 37.71875 px, rifle body subline 17.4 px.
                if id == "rifle" {
                    let body_half = hitmarker_font_size_event_eased(s * 0.5, id, false);
                    assert!(
                        (body_half - 36.975).abs() < 1e-4,
                        "rifle body half {body_half} != 36.975"
                    );
                    let kill_half = hitmarker_font_size_event_eased(s * 0.5, id, true);
                    assert!(
                        (kill_half - 37.71875).abs() < 1e-4,
                        "rifle kill half {kill_half} != 37.71875"
                    );
                    let sub_half = hit_sub_font_size_event_eased(s * 0.5, id, false);
                    assert!(
                        (sub_half - 17.4).abs() < 1e-4,
                        "rifle body sub half {sub_half} != 17.4"
                    );
                }
                // 100-sample ascending sweep over the pop window: finite,
                // bounded between base and peak, non-decreasing with timer,
                // never above the legacy linear value inside the window
                // (the quadratic settles faster), and deterministic.
                let mut prev = hitmarker_font_size_event_eased(0.0, id, killed);
                let mut prev_sub = hit_sub_font_size_event_eased(0.0, id, killed);
                for i in 0..100 {
                    let timer = s * i as f32 / 99.0;
                    let got = hitmarker_font_size_event_eased(timer, id, killed);
                    assert!(
                        got.is_finite(),
                        "id={id} killed={killed} timer={timer} size={got}"
                    );
                    assert!(
                        (base - 1e-6..=peak + 1e-5).contains(&got),
                        "id={id} killed={killed} timer={timer} size={got} out of bounds \
                         (peak {peak})"
                    );
                    assert!(
                        got >= prev - 1e-6,
                        "id={id} killed={killed} timer={timer}: {got} below {prev}"
                    );
                    let legacy = hitmarker_font_size_event(timer, id, killed);
                    assert!(
                        got <= legacy + 1e-5,
                        "id={id} killed={killed} timer={timer}: eased {got} above linear {legacy}"
                    );
                    let again = hitmarker_font_size_event_eased(timer, id, killed);
                    assert_eq!(
                        got.to_bits(),
                        again.to_bits(),
                        "id={id} killed={killed} timer={timer} not deterministic"
                    );
                    let sub = hit_sub_font_size_event_eased(timer, id, killed);
                    assert!(
                        sub.is_finite(),
                        "id={id} killed={killed} timer={timer} sub={sub}"
                    );
                    assert!(
                        (sub_base - 1e-6..=sub_peak + 1e-5).contains(&sub),
                        "id={id} killed={killed} timer={timer} sub={sub} out of bounds \
                         (peak {sub_peak})"
                    );
                    assert!(
                        sub >= prev_sub - 1e-6,
                        "id={id} killed={killed} timer={timer}: sub {sub} below {prev_sub}"
                    );
                    let legacy_sub = hit_sub_font_size_event(timer, id, killed);
                    assert!(
                        sub <= legacy_sub + 1e-5,
                        "id={id} killed={killed} timer={timer}: eased sub {sub} above linear \
                         {legacy_sub}"
                    );
                    let again_sub = hit_sub_font_size_event_eased(timer, id, killed);
                    assert_eq!(
                        sub.to_bits(),
                        again_sub.to_bits(),
                        "id={id} killed={killed} timer={timer} sub not deterministic"
                    );
                    prev = got;
                    prev_sub = sub;
                }
            }
        }
    }

    #[test]
    fn weapon_slots_font_size_pops_and_decays() {
        // Non-positive and non-finite timers rest at the base 14 px size.
        for t in [
            0.0f32,
            -0.0,
            -0.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let s = weapon_slots_font_size(t);
            assert_eq!(s, WEAPON_SLOTS_BASE_FONT_PX, "timer={t} size={s}");
            assert_eq!(s, 14.0, "timer={t} size={s}");
        }
        // Peak pop right at the full pop window: 14 * 1.35 = 18.9 px.
        let peak = 14.0 * 1.35;
        let full = weapon_slots_font_size(WEAPON_SLOTS_POP_S);
        assert!((full - peak).abs() < 1e-4, "full={full}");
        // Halfway through the window: 14 * 1.175 = 16.45 px.
        let half = weapon_slots_font_size(WEAPON_SLOTS_POP_S * 0.5);
        assert!((half - 14.0 * 1.175).abs() < 1e-4, "half={half}");
        // Timers beyond the window clamp to the same peak.
        let long = weapon_slots_font_size(WEAPON_SLOTS_POP_S * 2.0);
        assert!((long - peak).abs() < 1e-4, "long={long}");
        // Sweep the whole decay window: finite, bounded, non-decreasing in
        // the timer and deterministic.
        let mut prev = weapon_slots_font_size(0.0);
        for i in 0..=100 {
            let t = WEAPON_SLOTS_POP_S * i as f32 / 100.0;
            let s = weapon_slots_font_size(t);
            assert!(s.is_finite(), "timer={t} size={s}");
            assert!(
                (14.0 - 1e-5..=18.9 + 1e-5).contains(&s),
                "timer={t} size={s} outside 14.0..=18.9"
            );
            assert!(s >= prev, "timer={t}: {s} below {prev}");
            assert_eq!(s, weapon_slots_font_size(t), "timer={t} not deterministic");
            prev = s;
        }
        // Constants are sane.
        let base = WEAPON_SLOTS_BASE_FONT_PX;
        let amp = WEAPON_SLOTS_POP_SCALE_AMP;
        let pop = WEAPON_SLOTS_POP_S;
        assert!(base.is_finite() && base > 0.0);
        assert!(amp.is_finite() && amp > 0.0);
        assert!(amp < 1.0);
        assert!(pop.is_finite() && pop > 0.0);
        assert!(pop < 1.0, "pop window stays short");
    }

    #[test]
    fn weapon_slots_font_size_matches_spawn_base() {
        // Spawn size in `spawn_hud` is `WEAPON_SLOTS_BASE_FONT_PX`.
        assert_eq!(WEAPON_SLOTS_BASE_FONT_PX, 14.0);
        assert_eq!(weapon_slots_font_size(0.0), WEAPON_SLOTS_BASE_FONT_PX);
        // Strictly larger at full pop strength than mid-window, and strictly
        // larger mid-window than at rest.
        assert!(
            weapon_slots_font_size(WEAPON_SLOTS_POP_S)
                > weapon_slots_font_size(WEAPON_SLOTS_POP_S * 0.5)
        );
        assert!(weapon_slots_font_size(WEAPON_SLOTS_POP_S * 0.5) > weapon_slots_font_size(0.0));
        // 0.25 s pop window.
        assert_eq!(WEAPON_SLOTS_POP_S, 0.25);
        // Peak is bounded at 18.9 px: above the 16 px subline base, below the
        // hitmarker peak (45.9 px) and the countdown peak (112.24 px).
        let peak = weapon_slots_font_size(WEAPON_SLOTS_POP_S);
        assert!((peak - 18.9).abs() < 1e-4, "peak={peak}");
        assert!(
            peak > 16.0,
            "slots peak {peak} should exceed subline base 16"
        );
        assert!(
            peak < hitmarker_font_size(CROSS_HIT_POP_S),
            "slots peak {peak} should stay below hitmarker peak"
        );
        assert!(
            peak < countdown_font_size(COUNTDOWN_POP_S),
            "slots peak {peak} should stay below countdown peak"
        );
        // State default starts at rest (no pop on startup).
        assert_eq!(HudState::default().weapon_slots_pop_timer, 0.0);
    }

    #[test]
    fn weapon_slots_pop_weapon_scale_per_weapon_and_bounds() {
        let sniper = weapon_slots_pop_weapon_scale("sniper");
        let shotgun = weapon_slots_pop_weapon_scale("shotgun");
        let lmg = weapon_slots_pop_weapon_scale("lmg");
        let smg = weapon_slots_pop_weapon_scale("smg");
        let rifle = weapon_slots_pop_weapon_scale("rifle");
        let empty = weapon_slots_pop_weapon_scale("");
        let unknown = weapon_slots_pop_weapon_scale("railgun");
        assert!((sniper - 1.25).abs() < 1e-6, "sniper={sniper}");
        assert!((shotgun - 1.15).abs() < 1e-6, "shotgun={shotgun}");
        assert!((lmg - 1.1).abs() < 1e-6, "lmg={lmg}");
        assert!((smg - 0.85).abs() < 1e-6, "smg={smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle={rifle}");
        assert!((empty - 1.0).abs() < 1e-6, "empty={empty}");
        assert!((unknown - 1.0).abs() < 1e-6, "unknown={unknown}");
        // Every sample is finite, positive and bounded in [0.8, 1.3].
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let s = weapon_slots_pop_weapon_scale(id);
            assert!(s.is_finite() && s > 0.0, "id={id} scale={s}");
            assert!((0.8..=1.3).contains(&s), "id={id} scale={s} out of bounds");
        }
        // Ordering: sniper > shotgun > lmg > rifle > smg.
        assert!(sniper > shotgun, "{sniper} <= {shotgun}");
        assert!(shotgun > lmg, "{shotgun} <= {lmg}");
        assert!(lmg > rifle, "{lmg} <= {rifle}");
        assert!(rifle > smg, "{rifle} <= {smg}");
        // Deterministic and matches the crosshair hit-pop per-weapon mapping.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"] {
            let a = weapon_slots_pop_weapon_scale(id);
            let b = weapon_slots_pop_weapon_scale(id);
            assert_eq!(a, b, "id={id} not deterministic");
            let diff = a - crosshair_hit_pop_weapon_scale(id);
            assert!(diff.abs() < 1e-6, "id={id} diff={diff}");
        }
    }

    #[test]
    fn weapon_slots_font_size_for_scales_pop_and_guards() {
        let base = WEAPON_SLOTS_BASE_FONT_PX;
        let amp = WEAPON_SLOTS_POP_SCALE_AMP;
        let pop = WEAPON_SLOTS_POP_S;
        let timers = [
            0.0f32,
            -0.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            pop * 0.25,
            pop,
            pop * 2.0,
        ];
        // Scale-1.0 ids delegate exactly to `weapon_slots_font_size`.
        for id in ["rifle", "", "railgun"] {
            for t in timers {
                assert_eq!(
                    weapon_slots_font_size_for(t, id).to_bits(),
                    weapon_slots_font_size(t).to_bits(),
                    "id={id} timer={t} differs from base helper"
                );
            }
        }
        // Invalid timers rest at the base 14 px for every id.
        for id in ["rifle", "sniper", "shotgun", "lmg", "smg", "", "railgun"] {
            for t in [0.0f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let s = weapon_slots_font_size_for(t, id);
                assert_eq!(s, base, "id={id} timer={t} size={s}");
                assert_eq!(s, 14.0, "id={id} timer={t} size={s}");
            }
        }
        // Peaks at the full pop window scale per weapon.
        for (id, peak) in [
            ("rifle", 18.9f32),
            ("sniper", 20.125),
            ("shotgun", 19.635),
            ("lmg", 19.39),
            ("smg", 18.165),
        ] {
            let s = weapon_slots_font_size_for(pop, id);
            assert!((s - peak).abs() < 1e-4, "id={id} peak={s} expected={peak}");
        }
        // Scaled ids follow the exact formula across the decay window.
        for id in ["sniper", "shotgun", "lmg", "smg"] {
            let scale = weapon_slots_pop_weapon_scale(id);
            for t in [pop, pop * 0.5, pop * 2.0] {
                let expected = 14.0 * (1.0 + 0.35 * scale * (t / pop).clamp(0.0, 1.0));
                let s = weapon_slots_font_size_for(t, id);
                assert!(
                    (s - expected).abs() < 1e-5,
                    "id={id} timer={t} size={s} expected={expected}"
                );
            }
        }
        // At full pop: sniper > rifle > smg.
        let sniper_full = weapon_slots_font_size_for(pop, "sniper");
        let rifle_full = weapon_slots_font_size_for(pop, "rifle");
        let smg_full = weapon_slots_font_size_for(pop, "smg");
        assert!(sniper_full > rifle_full, "{sniper_full} <= {rifle_full}");
        assert!(rifle_full > smg_full, "{rifle_full} <= {smg_full}");
        // Sweep sniper and smg timers: finite, bounded, deterministic.
        let max_bound = 14.0 * (1.0 + 0.35 * 1.25) + 1e-4;
        for id in ["sniper", "smg"] {
            for i in 0..=100 {
                let t = pop * 1.5 * i as f32 / 100.0;
                let s = weapon_slots_font_size_for(t, id);
                assert!(s.is_finite(), "id={id} timer={t} size={s}");
                assert!(
                    (14.0 - 1e-5..=max_bound).contains(&s),
                    "id={id} timer={t} size={s} out of bounds"
                );
                assert_eq!(
                    s,
                    weapon_slots_font_size_for(t, id),
                    "id={id} timer={t} not deterministic"
                );
            }
        }
        let _ = amp;
    }

    #[test]
    fn weapon_slots_eased_font_size_settles_quadratically() {
        let base = WEAPON_SLOTS_BASE_FONT_PX;
        let amp = WEAPON_SLOTS_POP_SCALE_AMP;
        let s = WEAPON_SLOTS_POP_S;
        assert!((base - 14.0).abs() < 1e-4, "base={base}");
        assert!((amp - 0.35).abs() < 1e-6, "amp={amp}");
        assert!((s - 0.25).abs() < 1e-6, "pop={s}");
        // Invalid timers rest exactly at the base size for both eased helpers.
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.05] {
            assert_eq!(weapon_slots_font_size_eased(t), base, "timer={t}");
            for id in ["rifle", "sniper", "smg", ""] {
                assert_eq!(
                    weapon_slots_font_size_for_eased(t, id),
                    base,
                    "id={id} timer={t}"
                );
            }
        }
        // Identical full-window peaks to the legacy linear curves, quadratic
        // settle at half / quarter / three-quarter timers, and exact
        // delegation for scale-1.0 ids.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", ""] {
            let w = weapon_slots_pop_weapon_scale(id);
            for timer in [s, s * 2.0] {
                let peak = base * (1.0 + amp * w);
                let got = weapon_slots_font_size_for_eased(timer, id);
                assert!(
                    (got - peak).abs() < 1e-4,
                    "id={id} timer={timer} got={got} peak={peak}"
                );
            }
            let half = weapon_slots_font_size_for_eased(s * 0.5, id);
            let expected_half = base * (1.0 + amp * w * 0.25);
            assert!(
                (half - expected_half).abs() < 1e-3,
                "id={id} half={half} expected={expected_half}"
            );
            let quarter = weapon_slots_font_size_for_eased(s * 0.25, id);
            let expected_quarter = base * (1.0 + amp * w * 0.0625);
            assert!(
                (quarter - expected_quarter).abs() < 1e-4,
                "id={id} quarter={quarter} expected={expected_quarter}"
            );
            let three_quarter = weapon_slots_font_size_for_eased(s * 0.75, id);
            let expected_three_quarter = base * (1.0 + amp * w * 0.5625);
            assert!(
                (three_quarter - expected_three_quarter).abs() < 1e-4,
                "id={id} three_quarter={three_quarter} expected={expected_three_quarter}"
            );
        }
        // Concrete half-window px values.
        let rifle_half = weapon_slots_font_size_for_eased(s * 0.5, "rifle");
        assert!(
            (rifle_half - 15.225).abs() < 1e-3,
            "rifle_half={rifle_half}"
        );
        let sniper_half = weapon_slots_font_size_for_eased(s * 0.5, "sniper");
        assert!(
            (sniper_half - 15.53125).abs() < 1e-3,
            "sniper_half={sniper_half}"
        );
        let smg_half = weapon_slots_font_size_for_eased(s * 0.5, "smg");
        assert!((smg_half - 15.04125).abs() < 1e-3, "smg_half={smg_half}");
        let rifle_quarter = weapon_slots_font_size_for_eased(s * 0.25, "rifle");
        assert!(
            (rifle_quarter - 14.30625).abs() < 1e-4,
            "rifle_quarter={rifle_quarter}"
        );
        let rifle_three_quarter = weapon_slots_font_size_for_eased(s * 0.75, "rifle");
        assert!(
            (rifle_three_quarter - 16.75625).abs() < 1e-4,
            "rifle_three_quarter={rifle_three_quarter}"
        );
        for id in ["rifle", "", "railgun"] {
            for timer in [s * 0.25, s * 0.5, s * 0.75, s, s * 2.0] {
                let got = weapon_slots_font_size_for_eased(timer, id);
                let expected = weapon_slots_font_size_eased(timer);
                assert!(
                    (got - expected).abs() < 1e-6,
                    "id={id} timer={timer} got={got} expected={expected}"
                );
            }
        }
        // 100-sample ascending sweep across the window: finite, non-decreasing,
        // bounded by base..=peak, below the legacy linear curve, deterministic.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", ""] {
            let w = weapon_slots_pop_weapon_scale(id);
            let peak = base * (1.0 + amp * w);
            let mut prev = base;
            for i in 0..=99 {
                let timer = s * i as f32 / 99.0;
                let v = weapon_slots_font_size_for_eased(timer, id);
                assert!(v.is_finite(), "id={id} timer={timer} v={v}");
                assert!(v >= prev - 1e-4, "id={id} timer={timer}: {v} below {prev}");
                assert!(
                    (base - 1e-4..=peak + 1e-4).contains(&v),
                    "id={id} timer={timer} v={v} outside base..=peak"
                );
                let legacy = weapon_slots_font_size_for(timer, id);
                assert!(
                    v <= legacy + 1e-4,
                    "id={id} timer={timer}: eased {v} above legacy {legacy}"
                );
                let again = weapon_slots_font_size_for_eased(timer, id);
                assert_eq!(
                    v.to_bits(),
                    again.to_bits(),
                    "id={id} timer={timer} not deterministic"
                );
                prev = v;
            }
        }
    }

    #[test]
    fn weapon_slots_eased_matches_legacy_at_ends_and_settles_faster() {
        let s = WEAPON_SLOTS_POP_S;
        let base = WEAPON_SLOTS_BASE_FONT_PX;
        // Equal endpoints: rested, full window and clamped beyond it.
        for timer in [0.0f32, -0.05, s, s * 2.0] {
            let eased = weapon_slots_font_size_eased(timer);
            let legacy = weapon_slots_font_size(timer);
            assert!(
                (eased - legacy).abs() < 1e-4,
                "timer={timer} eased={eased} legacy={legacy}"
            );
            for id in ["sniper", "shotgun", "lmg", "rifle", "smg", ""] {
                let eased_for = weapon_slots_font_size_for_eased(timer, id);
                let legacy_for = weapon_slots_font_size_for(timer, id);
                assert!(
                    (eased_for - legacy_for).abs() < 1e-4,
                    "id={id} timer={timer} eased={eased_for} legacy={legacy_for}"
                );
            }
        }
        // Strictly inside the legacy curve between the endpoints (faster
        // initial settle, zero slope as the timer drains to 0).
        for timer in [s * 0.25, s * 0.5, s * 0.75] {
            for id in ["sniper", "shotgun", "lmg", "rifle", "smg", ""] {
                let eased = weapon_slots_font_size_for_eased(timer, id);
                let legacy = weapon_slots_font_size_for(timer, id);
                assert!(
                    eased <= legacy - 1e-3,
                    "id={id} timer={timer} eased={eased} legacy={legacy}"
                );
                assert!(
                    eased >= base - 1e-4,
                    "id={id} timer={timer} eased={eased} below base {base}"
                );
            }
        }
        // Per-weapon ordering at half the window.
        let half = s * 0.5;
        let sniper = weapon_slots_font_size_for_eased(half, "sniper");
        let shotgun = weapon_slots_font_size_for_eased(half, "shotgun");
        let lmg = weapon_slots_font_size_for_eased(half, "lmg");
        let rifle = weapon_slots_font_size_for_eased(half, "rifle");
        let smg = weapon_slots_font_size_for_eased(half, "smg");
        assert!(sniper > shotgun + 1e-4, "{sniper} <= {shotgun}");
        assert!(shotgun > lmg + 1e-4, "{shotgun} <= {lmg}");
        assert!(lmg > rifle + 1e-4, "{lmg} <= {rifle}");
        assert!(rifle > smg + 1e-4, "{rifle} <= {smg}");
        assert!(smg > base + 1e-4, "{smg} <= {base}");
        // Deterministic repeated bits.
        for id in ["rifle", "sniper", "smg", ""] {
            let a = weapon_slots_font_size_for_eased(s * 0.3, id).to_bits();
            let b = weapon_slots_font_size_for_eased(s * 0.3, id).to_bits();
            assert_eq!(a, b, "id={id} not deterministic");
        }
    }

    #[test]
    fn crosshair_hits_target_detects_centered_and_edge_enemies() {
        let origin = Vec3::ZERO;
        let aim = Vec3::new(0.0, 0.0, -1.0);
        let hit = |aim: Vec3, center: Vec3| crosshair_hits_target(origin, aim, 50.0, 50.0, center);
        // Dead centre on the ray.
        assert!(hit(aim, Vec3::new(0.0, 0.0, -10.0)), "centered enemy");
        // Inside the 0.55 m cylinder radius (0.5 < 0.55).
        assert!(hit(aim, Vec3::new(0.5, 0.0, -10.0)), "edge inside radius");
        // Outside the cylinder radius (0.6 > 0.55).
        assert!(!hit(aim, Vec3::new(0.6, 0.0, -10.0)), "outside radius");
        // Vertical offset 0.9 m from the ray is outside the cylinder.
        assert!(
            !hit(aim, Vec3::new(0.0, 0.9, -20.0)),
            "vertical 0.9 m offset is outside 0.55 m cylinder"
        );
        // Diagonal offset within radius at another depth.
        assert!(hit(aim, Vec3::new(0.3, 0.0, -20.0)), "offset 0.3 inside");
        // Non-unit aim vector is normalized before use.
        assert!(
            hit(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, -10.0)),
            "non-normalized aim still hits"
        );
        assert!(
            hit(Vec3::new(0.0, 0.0, -0.01), Vec3::new(0.0, 0.0, -10.0)),
            "small non-unit aim still hits"
        );
        // Behind the muzzle.
        assert!(!hit(aim, Vec3::new(0.0, 0.0, 5.0)), "enemy behind");
        // At the origin: along == 0 is not strictly in front.
        assert!(!hit(aim, Vec3::ZERO), "enemy at origin");
        // Beyond range and exactly at range (range is exclusive).
        assert!(!hit(aim, Vec3::new(0.0, 0.0, -60.0)), "beyond range");
        assert!(
            !crosshair_hits_target(origin, aim, 10.0, 10.0, Vec3::new(0.0, 0.0, -10.0)),
            "exactly at range is outside"
        );
        assert!(
            crosshair_hits_target(origin, aim, 10.0001, 10.0001, Vec3::new(0.0, 0.0, -10.0)),
            "just inside range hits"
        );
        // Diagonal aims work: 45 degrees toward (+X, 0, -Z), and pitched up.
        let diag = Vec3::new(1.0, 0.0, -1.0).normalize();
        assert!(
            hit(diag, Vec3::new(10.0, 0.0, -10.0)),
            "diagonal aim hits centered target"
        );
        assert!(
            !hit(aim, Vec3::new(10.0, 0.0, -10.0)),
            "diagonal target misses -Z aim"
        );
        let up = Vec3::new(0.0, 1.0, 0.0);
        assert!(hit(up, Vec3::new(0.0, 12.0, 0.0)), "straight-up aim hits");
        assert!(!hit(up, Vec3::new(0.0, 0.0, -12.0)), "up aim misses level");
        // Radius constant matches the fire path.
        assert!((CROSSHAIR_TARGET_RADIUS_M - 0.55).abs() < 1e-7);
    }

    #[test]
    fn crosshair_hits_target_respects_world_occlusion() {
        let origin = Vec3::ZERO;
        let aim = Vec3::new(0.0, 0.0, -1.0);
        let center = Vec3::new(0.0, 0.0, -10.0);
        let t = |range: f32, clip: f32, center: Vec3| {
            crosshair_hits_target(origin, aim, range, clip, center)
        };
        // World hit beyond the enemy: not blocked.
        assert!(t(50.0, 20.0, center), "clip 20 behind enemy at 10 hits");
        // World geometry at exactly the enemy distance is not *closer*
        // (`along > clip` is strict), matching the fire path's cylinder
        // tolerance; the red cue still shows.
        assert!(t(50.0, 10.0, center), "clip equal to along is not closer");
        // World hit in front of the enemy blocks it.
        assert!(!t(50.0, 9.999, center), "clip 9.999 blocks");
        assert!(!t(50.0, 9.5, center), "clip 9.5 blocks");
        // Clip 0 (world right at the muzzle) blocks everything in front.
        assert!(!t(50.0, 0.0, center), "clip 0 blocks");
        // Negative clip clamps to 0 and blocks.
        assert!(!t(50.0, -5.0, center), "negative clip blocks");
        // Non-finite clip means no world hit.
        assert!(t(50.0, f32::NAN, center), "NaN clip = no world hit");
        assert!(
            t(50.0, f32::NEG_INFINITY, center),
            "-inf clip = no world hit"
        );
        assert!(t(50.0, f32::INFINITY, center), "+inf clip = no world hit");
        // Center beyond weapon range is rejected even with clear world.
        assert!(!t(8.0, 30.0, center), "center at 10 beyond range 8");
        assert!(t(12.0, 30.0, center), "center at 10 inside range 12");
        // Clip above range is clamped to range without changing hit logic.
        assert!(t(12.0, 100.0, center), "clip above range is clear");
    }

    #[test]
    fn crosshair_hits_target_guards_non_finite_and_degenerate() {
        let origin = Vec3::ZERO;
        let aim = Vec3::new(0.0, 0.0, -1.0);
        let center = Vec3::new(0.0, 0.0, -10.0);
        // Valid baseline.
        assert!(crosshair_hits_target(origin, aim, 50.0, 50.0, center));
        // Non-finite origin / aim / center.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(!crosshair_hits_target(
                Vec3::new(bad, 0.0, 0.0),
                aim,
                50.0,
                50.0,
                center
            ));
            assert!(!crosshair_hits_target(
                origin,
                Vec3::new(0.0, 0.0, bad),
                50.0,
                50.0,
                center
            ));
            assert!(!crosshair_hits_target(
                origin,
                aim,
                50.0,
                50.0,
                Vec3::new(0.0, bad, -10.0)
            ));
        }
        // Zero and tiny aim vectors are rejected.
        assert!(!crosshair_hits_target(
            origin,
            Vec3::ZERO,
            50.0,
            50.0,
            center
        ));
        for tiny in [1e-8f32, 0.0, -1e-8, 5e-7] {
            assert!(
                !crosshair_hits_target(origin, Vec3::new(0.0, 0.0, -tiny), 50.0, 50.0, center),
                "tiny aim {tiny} rejected"
            );
        }
        // Non-positive / non-finite range is rejected.
        for r in [
            0.0f32,
            -0.0,
            -1.0,
            -50.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert!(
                !crosshair_hits_target(origin, aim, r, 50.0, center),
                "range {r} rejected"
            );
        }
        // Deterministic: repeated calls agree.
        for i in 0..64 {
            let x = (i as f32 - 32.0) * 0.03;
            let c = Vec3::new(x, 0.0, -10.0);
            let a = crosshair_hits_target(origin, aim, 50.0, 50.0, c);
            let b = crosshair_hits_target(origin, aim, 50.0, 50.0, c);
            assert_eq!(a, b, "non-deterministic at i={i}");
            assert_eq!(a, x.abs() <= 0.55, "radius boundary at x={x}");
        }
    }

    #[test]
    fn aim_direction_matches_fire_path_and_guards() {
        use std::f32::consts::PI;
        let approx = |a: Vec3, b: Vec3| (a - b).length() < 1e-5;
        // Straight ahead: yaw 0, pitch 0 -> -Z.
        assert!(approx(aim_direction(0.0, 0.0), Vec3::NEG_Z));
        // Looking straight up.
        assert!(approx(aim_direction(0.0, PI * 0.5), Vec3::Y));
        // Looking straight down.
        assert!(approx(aim_direction(0.0, -PI * 0.5), Vec3::NEG_Y));
        // Yaw +90 degrees turns left toward -X.
        assert!(approx(aim_direction(PI * 0.5, 0.0), Vec3::NEG_X));
        // Yaw -90 degrees turns right toward +X.
        assert!(approx(aim_direction(-PI * 0.5, 0.0), Vec3::X));
        // Mirrors game::aim_dir formula for arbitrary finite inputs.
        let ys = [-7.0f32, -PI, -1.3, -0.2, 0.0, 0.4, 2.1, PI, 9.5];
        let ps = [-PI * 0.5f32, -1.1, -0.3, 0.0, 0.2, 0.9, PI * 0.5];
        for yaw in ys {
            for pitch in ps {
                let d = aim_direction(yaw, pitch);
                let (sy, cy) = yaw.sin_cos();
                let cp = pitch.cos();
                let expected = Vec3::new(-sy * cp, pitch.sin(), -cy * cp);
                assert!(d.is_finite(), "non-finite for yaw={yaw} pitch={pitch}");
                assert!(
                    (d.length() - 1.0).abs() < 1e-5,
                    "not unit for yaw={yaw} pitch={pitch}: len={}",
                    d.length()
                );
                assert!(
                    approx(d, expected),
                    "mismatch for yaw={yaw} pitch={pitch}: {d:?} vs {expected:?}"
                );
                // Deterministic.
                assert_eq!(d, aim_direction(yaw, pitch));
            }
        }
        // Extreme finite inputs still produce finite unit vectors.
        for yaw in [f32::MAX, f32::MIN, -f32::MAX, 1e30, -1e30] {
            for pitch in [f32::MAX, f32::MIN, -f32::MAX, 1e30, -1e30] {
                let d = aim_direction(yaw, pitch);
                assert!(d.is_finite(), "non-finite for yaw={yaw} pitch={pitch}");
                assert!(
                    (d.length() - 1.0).abs() < 1e-4,
                    "not unit for yaw={yaw} pitch={pitch}: len={}",
                    d.length()
                );
            }
        }
        // Non-finite yaw or pitch falls back to -Z.
        let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        for b in bad {
            assert_eq!(aim_direction(b, 0.25), Vec3::NEG_Z, "bad yaw {b}");
            assert_eq!(aim_direction(0.25, b), Vec3::NEG_Z, "bad pitch {b}");
            assert_eq!(aim_direction(b, b), Vec3::NEG_Z, "bad both {b}");
        }
    }

    #[test]
    fn crosshair_color_priority_reload_hit_target_normal() {
        assert_eq!(crosshair_color(false, false, false, false), CROSS_COLOR);
        assert_eq!(
            crosshair_color(false, false, false, true),
            CROSS_TARGET_COLOR
        );
        // Hit flash beats the enemy-target tint.
        assert_eq!(crosshair_color(false, true, false, true), CROSS_HIT_COLOR);
        assert_eq!(crosshair_color(false, true, true, true), CROSS_KILL_COLOR);
        assert_eq!(crosshair_color(false, true, false, false), CROSS_HIT_COLOR);
        assert_eq!(crosshair_color(false, true, true, false), CROSS_KILL_COLOR);
        // Reload dim beats everything.
        assert_eq!(crosshair_color(true, true, true, true), CROSS_RELOAD_COLOR);
        assert_eq!(
            crosshair_color(true, false, false, true),
            CROSS_RELOAD_COLOR
        );
        assert_eq!(
            crosshair_color(true, false, true, false),
            CROSS_RELOAD_COLOR
        );
        assert_eq!(
            crosshair_color(true, true, false, false),
            CROSS_RELOAD_COLOR
        );
        // Target colour is distinct from every other crosshair colour and
        // is red-dominant with positive alpha.
        assert_ne!(CROSS_TARGET_COLOR, CROSS_COLOR);
        assert_ne!(CROSS_TARGET_COLOR, CROSS_HIT_COLOR);
        assert_ne!(CROSS_TARGET_COLOR, CROSS_KILL_COLOR);
        assert_ne!(CROSS_TARGET_COLOR, CROSS_RELOAD_COLOR);
        let s = CROSS_TARGET_COLOR.to_srgba();
        assert!(s.red > s.green && s.red > s.blue, "not red-dominant: {s:?}");
        assert!(s.alpha > 0.0, "alpha must be positive: {s:?}");
    }

    #[test]
    fn crosshair_target_pulse_color_breathes_and_guards() {
        use std::f32::consts::TAU;

        let rgba = |c: Color| {
            let s = c.to_srgba();
            [s.red, s.green, s.blue, s.alpha]
        };
        let assert_close = |got: [f32; 4], want: [f32; 4], tol: f32, what: &str| {
            for (g, w) in got.iter().zip(want.iter()) {
                assert!(
                    (*g - *w).abs() <= tol,
                    "{what}: got {got:?}, want {want:?} (tol {tol})"
                );
            }
        };

        let base_color = CROSS_TARGET_COLOR;
        let crest_color = CROSS_TARGET_PULSE_COLOR;
        let rate = CROSS_TARGET_PULSE_RAD_PER_S;
        let base = rgba(base_color);
        let crest = rgba(crest_color);
        assert_close(base, [1.0, 0.28, 0.22, 0.95], 1e-6, "base");
        assert_close(crest, [1.0, 0.55, 0.38, 1.0], 1e-6, "crest");
        assert!((rate - 3.0).abs() <= 1e-6, "rate {rate}");
        for (b, c) in base.iter().zip(crest.iter()) {
            assert!(b.is_finite() && c.is_finite(), "non-finite {b} / {c}");
            assert!((0.0..=1.0).contains(b), "base out of range {b}");
            assert!((0.0..=1.0).contains(c), "crest out of range {c}");
        }
        for (b, c) in base.iter().zip(crest.iter()).take(3) {
            assert!(c >= b, "crest RGB must be >= base: {b} vs {c}");
        }
        assert!(crest[3] >= base[3], "crest alpha must be >= base alpha");
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = rgba(crosshair_target_pulse_color(bad));
            assert_close(got, base, 1e-6, "non-finite time fallback");
        }
        let mid = rgba(crosshair_target_pulse_color(0.0));
        assert_close(mid, [1.0, 0.415, 0.30, 0.975], 1e-5, "midpoint t=0");
        let tc = TAU / (4.0 * rate);
        let tt = 3.0 * tc;
        let at_crest = rgba(crosshair_target_pulse_color(tc));
        let at_trough = rgba(crosshair_target_pulse_color(tt));
        assert_close(at_crest, crest, 1e-5, "crest time");
        assert_close(at_trough, base, 1e-5, "trough time");
        let period = TAU / rate;
        for i in 0..=100 {
            let t = period * i as f32 / 100.0;
            let a = rgba(crosshair_target_pulse_color(t));
            let b = rgba(crosshair_target_pulse_color(t));
            assert_eq!(a, b, "pulse must be deterministic at t={t}");
            for ((v, lo), hi) in a.iter().zip(base.iter()).zip(crest.iter()) {
                assert!(v.is_finite(), "non-finite sweep value at t={t}");
                let lo_bound = lo.min(*hi) - 1e-5;
                let hi_bound = lo.max(*hi) + 1e-5;
                assert!(
                    (lo_bound..=hi_bound).contains(v),
                    "sweep value {v} out of bounds [{lo_bound}, {hi_bound}] at t={t}"
                );
            }
        }
    }

    #[test]
    fn crosshair_color_at_pulses_only_target_state() {
        use std::f32::consts::TAU;

        let rgba = |c: Color| {
            let s = c.to_srgba();
            [s.red, s.green, s.blue, s.alpha]
        };
        let assert_close = |got: [f32; 4], want: [f32; 4], tol: f32, what: &str| {
            for (g, w) in got.iter().zip(want.iter()) {
                assert!(
                    (*g - *w).abs() <= tol,
                    "{what}: got {got:?}, want {want:?} (tol {tol})"
                );
            }
        };

        let rate = CROSS_TARGET_PULSE_RAD_PER_S;
        let tc = TAU / (4.0 * rate);
        let tt = 3.0 * tc;
        let base = rgba(CROSS_TARGET_COLOR);
        let crest = rgba(CROSS_TARGET_PULSE_COLOR);
        let at_tc = rgba(crosshair_color_at(false, false, false, true, tc));
        let at_tt = rgba(crosshair_color_at(false, false, false, true, tt));
        assert_close(
            at_tc,
            rgba(crosshair_target_pulse_color(tc)),
            1e-6,
            "target at crest time",
        );
        assert_close(
            at_tt,
            rgba(crosshair_target_pulse_color(tt)),
            1e-6,
            "target at trough time",
        );
        assert_close(at_tc, crest, 1e-5, "target crest");
        assert_close(at_tt, base, 1e-5, "target trough");
        assert_eq!(
            at_tc,
            rgba(crosshair_color_at(false, false, false, true, tc)),
            "target pulse must be deterministic"
        );
        let plain_target = rgba(crosshair_color(false, false, false, true));
        assert!(
            (at_tc[1] - plain_target[1]).abs() > 0.05,
            "crest must differ visibly from flat target tint in green"
        );
        let non_target = [
            (true, false, false, true),
            (true, true, true, true),
            (false, true, false, true),
            (false, true, true, true),
            (false, true, false, false),
            (false, false, false, false),
            (false, false, true, false),
        ];
        for (r, h, k, e) in non_target {
            let plain = rgba(crosshair_color(r, h, k, e));
            for t in [tc, tt] {
                let got = rgba(crosshair_color_at(r, h, k, e, t));
                assert_close(got, plain, 1e-6, "non-target state must delegate");
            }
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = rgba(crosshair_color_at(false, false, false, true, bad));
            assert_close(got, base, 1e-6, "non-finite t target fallback");
        }
    }

    #[test]
    fn hit_sub_color_splits_kill_and_hit() {
        let kill = hit_sub_color(true);
        let hit = hit_sub_color(false);
        assert_eq!(kill, HIT_SUB_KILL_COLOR);
        assert_eq!(hit, HIT_SUB_HIT_COLOR);
        assert_ne!(kill, hit, "kill and body-hit sublines must differ");
        let k = kill.to_srgba();
        let h = hit.to_srgba();
        assert!(
            k.red != h.red || k.green != h.green || k.blue != h.blue,
            "expected distinct sRGB channels: kill {k:?} vs hit {h:?}"
        );
        for (label, c) in [("kill", k), ("hit", h)] {
            for ch in [c.red, c.green, c.blue, c.alpha] {
                assert!(
                    ch.is_finite() && (0.0..=1.0).contains(&ch),
                    "{label} channel out of range: {c:?}"
                );
            }
            // Both are warm gold: red leads, then green, then blue.
            assert!(
                c.red > c.green && c.green > c.blue,
                "{label} should be warm gold (R > G > B): {c:?}"
            );
            assert!(
                (c.alpha - 1.0).abs() < 1e-6,
                "{label} must be fully opaque: {c:?}"
            );
        }
        // Kill subline matches the kill-feed own-kill gold tone.
        let feed_own = feed_color(FeedKind::OwnKill).to_srgba();
        for (got, want, name) in [
            (k.red, 1.0, "red"),
            (k.green, 0.84, "green"),
            (k.blue, 0.35, "blue"),
        ] {
            assert!(
                (got - want).abs() < 1e-5,
                "kill {name} {got} != own-kill feed {want}"
            );
        }
        assert!(
            (k.red - feed_own.red).abs() < 1e-5
                && (k.green - feed_own.green).abs() < 1e-5
                && (k.blue - feed_own.blue).abs() < 1e-5,
            "kill subline {k:?} should match own-kill feed tone {feed_own:?}"
        );
        // Deterministic: repeated calls return identical colours.
        assert_eq!(hit_sub_color(true), hit_sub_color(true));
        assert_eq!(hit_sub_color(false), hit_sub_color(false));
    }

    #[test]
    fn hit_sub_constants_are_distinct_and_finite() {
        let kill = HIT_SUB_KILL_COLOR.to_srgba();
        let hit = HIT_SUB_HIT_COLOR.to_srgba();
        for (label, c) in [("kill", kill), ("hit", hit)] {
            for ch in [c.red, c.green, c.blue, c.alpha] {
                assert!(
                    ch.is_finite() && (0.0..=1.0).contains(&ch),
                    "{label} channel out of range: {c:?}"
                );
            }
            assert!(
                (c.alpha - 1.0).abs() < 1e-6,
                "{label} constant must be fully opaque: {c:?}"
            );
            assert!(
                (c.red - 1.0).abs() < 1e-6,
                "{label} constant red should be 1.0: {c:?}"
            );
        }
        assert_ne!(HIT_SUB_KILL_COLOR, HIT_SUB_HIT_COLOR);
        assert!(
            kill.green < hit.green,
            "kill gold should be deeper (less green) than hit pale gold: kill {kill:?} vs hit {hit:?}"
        );
        // Deterministic: converting the constants again yields the same values.
        let kill_again = HIT_SUB_KILL_COLOR.to_srgba();
        let hit_again = HIT_SUB_HIT_COLOR.to_srgba();
        assert_eq!(kill.red, kill_again.red);
        assert_eq!(kill.green, kill_again.green);
        assert_eq!(kill.blue, kill_again.blue);
        assert_eq!(kill.alpha, kill_again.alpha);
        assert_eq!(hit.red, hit_again.red);
        assert_eq!(hit.green, hit_again.green);
        assert_eq!(hit.blue, hit_again.blue);
        assert_eq!(hit.alpha, hit_again.alpha);
    }

    #[test]
    fn hitmarker_flash_color_flashes_and_guards() {
        let base = HITMARKER_BASE_RGB;
        let crest = HITMARKER_CREST_RGB;
        let kbase = HITMARKER_KILL_BASE_RGB;
        let kcrest = HITMARKER_KILL_CREST_RGB;
        let win = CROSS_HIT_POP_S;
        for (got, want, label) in [
            (base, [1.0_f32, 1.0, 1.0], "base"),
            (crest, [1.0, 0.90, 0.50], "crest"),
            (kbase, [1.0, 0.25, 0.18], "kill base"),
            (kcrest, [1.0, 0.70, 0.32], "kill crest"),
        ] {
            for c in 0..3 {
                assert!(
                    (got[c] - want[c]).abs() < 1e-6,
                    "{label} channel {c}: {} != {}",
                    got[c],
                    want[c]
                );
                assert!(
                    got[c].is_finite() && (0.0..=1.0).contains(&got[c]),
                    "{label} channel {c} out of range: {}",
                    got[c]
                );
            }
        }
        assert!((win - 0.1).abs() < 1e-6, "window {win} != 0.1");
        assert!((win - CROSS_HIT_POP_S).abs() < 1e-6);
        // The hit crest is warm gold (deeper green/blue than white, so it is
        // not componentwise brighter than the white base); the kill crest is
        // componentwise at least as bright as the kill base.
        assert_ne!(crest, base, "hit crest must differ from the white base");
        for c in 0..3 {
            assert!(
                kcrest[c] >= kbase[c],
                "kill crest channel {c} below kill base: {} < {}",
                kcrest[c],
                kbase[c]
            );
        }
        let bad_timers = [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        for bad in bad_timers {
            let hit = hitmarker_flash_color(bad, false).to_srgba();
            for (got, want, name) in [
                (hit.red, base[0], "red"),
                (hit.green, base[1], "green"),
                (hit.blue, base[2], "blue"),
            ] {
                assert!(
                    (got - want).abs() < 1e-6,
                    "bad hit timer {bad}: {name} {got} != base {want}"
                );
            }
            assert!(
                (hit.alpha - 1.0).abs() < 1e-6,
                "bad hit timer {bad} not opaque: {hit:?}"
            );
            let kill = hitmarker_flash_color(bad, true).to_srgba();
            for (got, want, name) in [
                (kill.red, kbase[0], "red"),
                (kill.green, kbase[1], "green"),
                (kill.blue, kbase[2], "blue"),
            ] {
                assert!(
                    (got - want).abs() < 1e-6,
                    "bad kill timer {bad}: {name} {got} != kill base {want}"
                );
            }
            assert!(
                (kill.alpha - 1.0).abs() < 1e-6,
                "bad kill timer {bad} not opaque: {kill:?}"
            );
        }
        for killed in [false, true] {
            let (pair_base, pair_crest, mid) = if killed {
                (kbase, kcrest, [1.0_f32, 0.475, 0.25])
            } else {
                (base, crest, [1.0_f32, 0.95, 0.75])
            };
            let check = |timer: f32, want: [f32; 3], label: &str| {
                let c = hitmarker_flash_color(timer, killed).to_srgba();
                for (got, want, name) in [
                    (c.red, want[0], "red"),
                    (c.green, want[1], "green"),
                    (c.blue, want[2], "blue"),
                ] {
                    assert!(
                        (got - want).abs() < 1e-5,
                        "killed={killed} {label}: {name} {got} != {want}"
                    );
                }
            };
            check(win, pair_crest, "full timer crest");
            check(win * 0.5, mid, "half timer midpoint");
            check(win * 2.0, pair_crest, "over-long timer clamps at crest");
            let mut prev = pair_base;
            for i in 0..=100 {
                let timer = win * 1.5 * i as f32 / 100.0;
                let c = hitmarker_flash_color(timer, killed).to_srgba();
                let again = hitmarker_flash_color(timer, killed).to_srgba();
                assert!(
                    (c.alpha - 1.0).abs() < 1e-6,
                    "sweep killed={killed} timer={timer} alpha {:?}",
                    c.alpha
                );
                assert_eq!(
                    (c.red, c.green, c.blue, c.alpha),
                    (again.red, again.green, again.blue, again.alpha),
                    "non-deterministic at timer={timer}"
                );
                let got = [c.red, c.green, c.blue];
                for ch in 0..3 {
                    let lo = pair_base[ch].min(pair_crest[ch]) - 1e-5;
                    let hi = pair_base[ch].max(pair_crest[ch]) + 1e-5;
                    assert!(
                        got[ch].is_finite() && (lo..=hi).contains(&got[ch]),
                        "sweep killed={killed} timer={timer} channel {ch} out of bounds: {}",
                        got[ch]
                    );
                    // Monotone from base toward crest as the timer grows.
                    let span = pair_crest[ch] - pair_base[ch];
                    assert!(
                        (got[ch] - prev[ch]) * span >= -1e-6,
                        "sweep killed={killed} timer={timer} channel {ch} moved away from \
                         crest: {} after {} (span {span})",
                        got[ch],
                        prev[ch]
                    );
                }
                prev = got;
            }
        }
    }

    #[test]
    fn hitmarker_flash_color_matches_font_pop_window() {
        let win = CROSS_HIT_POP_S;
        let base_px = HITMARKER_BASE_FONT_PX;
        let amp = HITMARKER_POP_SCALE_AMP;
        assert!((base_px - 34.0).abs() < 1e-6);
        assert!((win - 0.1).abs() < 1e-6);
        for killed in [false, true] {
            let (base, crest) = if killed {
                (HITMARKER_KILL_BASE_RGB, HITMARKER_KILL_CREST_RGB)
            } else {
                (HITMARKER_BASE_RGB, HITMARKER_CREST_RGB)
            };
            let span_channel = (0..3)
                .max_by(|&a, &b| {
                    (crest[a] - base[a])
                        .abs()
                        .total_cmp(&(crest[b] - base[b]).abs())
                })
                .expect("three channels");
            for timer in [win * 0.25, win * 0.5, win] {
                let expected = (timer / win).clamp(0.0, 1.0);
                let c = hitmarker_flash_color(timer, killed).to_srgba();
                let got = [c.red, c.green, c.blue][span_channel];
                let colour_factor =
                    (got - base[span_channel]) / (crest[span_channel] - base[span_channel]);
                let font_factor = (hitmarker_font_size(timer) - base_px) / (base_px * amp);
                assert!(
                    (colour_factor - expected).abs() < 1e-5,
                    "killed={killed} timer={timer}: colour factor {colour_factor} != {expected}"
                );
                assert!(
                    (font_factor - expected).abs() < 1e-5,
                    "killed={killed} timer={timer}: font factor {font_factor} != {expected}"
                );
                assert!(
                    (colour_factor - font_factor).abs() < 1e-5,
                    "killed={killed} timer={timer}: colour {colour_factor} != font {font_factor}"
                );
            }
            let rest = hitmarker_flash_color(0.0, killed).to_srgba();
            for (got, want, name) in [
                (rest.red, base[0], "red"),
                (rest.green, base[1], "green"),
                (rest.blue, base[2], "blue"),
            ] {
                assert!(
                    (got - want).abs() < 1e-6,
                    "killed={killed} rest {name} {got} != {want}"
                );
            }
            assert!(
                (hitmarker_font_size(0.0) - 34.0).abs() < 1e-6,
                "rest font size {} != 34.0",
                hitmarker_font_size(0.0)
            );
            let full = hitmarker_flash_color(win, killed).to_srgba();
            for (got, want, name) in [
                (full.red, crest[0], "red"),
                (full.green, crest[1], "green"),
                (full.blue, crest[2], "blue"),
            ] {
                assert!(
                    (got - want).abs() < 1e-5,
                    "killed={killed} crest {name} {got} != {want}"
                );
            }
            let font_peak = base_px * (1.0 + amp);
            assert!(
                (hitmarker_font_size(win) - 45.9).abs() < 1e-4,
                "peak font size {} != 45.9",
                hitmarker_font_size(win)
            );
            assert!(
                (hitmarker_font_size(win) - font_peak).abs() < 1e-4,
                "peak font size {} != {font_peak}",
                hitmarker_font_size(win)
            );
            let mid = hitmarker_flash_color(win * 0.5, killed).to_srgba();
            let mid_want = if killed {
                [1.0_f32, 0.475, 0.25]
            } else {
                [1.0_f32, 0.95, 0.75]
            };
            for (got, want, name) in [
                (mid.red, mid_want[0], "red"),
                (mid.green, mid_want[1], "green"),
                (mid.blue, mid_want[2], "blue"),
            ] {
                assert!(
                    (got - want).abs() < 1e-5,
                    "killed={killed} midpoint {name} {got} != {want}"
                );
            }
            assert!(
                (hitmarker_font_size(win * 0.5) - 39.95).abs() < 1e-4,
                "midpoint font size {} != 39.95",
                hitmarker_font_size(win * 0.5)
            );
            assert_eq!(
                hitmarker_flash_color(win * 0.5, killed),
                hitmarker_flash_color(win * 0.5, killed),
                "colour must be deterministic"
            );
            assert_eq!(
                hitmarker_font_size(win * 0.5),
                hitmarker_font_size(win * 0.5)
            );
        }
    }

    #[test]
    fn hitmarker_flash_color_eased_flashes_and_settles_quadratically() {
        let s = CROSS_HIT_POP_S;
        assert!((s - 0.1).abs() < 1e-6, "window {s} != 0.1");
        let bad_timers = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.05];
        for killed in [false, true] {
            let (base, crest) = if killed {
                (HITMARKER_KILL_BASE_RGB, HITMARKER_KILL_CREST_RGB)
            } else {
                (HITMARKER_BASE_RGB, HITMARKER_CREST_RGB)
            };
            let check = |timer: f32, factor: f32, label: &str| {
                let c = hitmarker_flash_color_eased(timer, killed).to_srgba();
                let got = [c.red, c.green, c.blue];
                for ch in 0..3 {
                    let want = base[ch] + (crest[ch] - base[ch]) * factor;
                    assert!(
                        (got[ch] - want).abs() < 1e-5,
                        "killed={killed} {label} channel {ch}: {} != {want}",
                        got[ch]
                    );
                }
                assert!(
                    (c.alpha - 1.0).abs() < 1e-6,
                    "killed={killed} {label} not opaque: {:?}",
                    c.alpha
                );
            };
            // Invalid timers rest at the base colour, opaque.
            for timer in bad_timers {
                let c = hitmarker_flash_color_eased(timer, killed).to_srgba();
                for (got, want, name) in [
                    (c.red, base[0], "red"),
                    (c.green, base[1], "green"),
                    (c.blue, base[2], "blue"),
                ] {
                    assert!(
                        (got - want).abs() < 1e-6,
                        "killed={killed} bad timer {timer}: {name} {got} != base {want}"
                    );
                }
                assert!(
                    (c.alpha - 1.0).abs() < 1e-6,
                    "killed={killed} bad timer {timer} not opaque: {c:?}"
                );
            }
            // Full-timer crest and over-long clamped crest.
            for timer in [s, s * 2.0] {
                let c = hitmarker_flash_color_eased(timer, killed).to_srgba();
                for (got, want, name) in [
                    (c.red, crest[0], "red"),
                    (c.green, crest[1], "green"),
                    (c.blue, crest[2], "blue"),
                ] {
                    assert!(
                        (got - want).abs() < 1e-5,
                        "killed={killed} crest timer {timer}: {name} {got} != {want}"
                    );
                }
                assert!(
                    (c.alpha - 1.0).abs() < 1e-6,
                    "killed={killed} crest timer {timer} not opaque: {:?}",
                    c.alpha
                );
            }
            // Quadratic ease factors: 0.25 at u = 0.5, 0.0625 at u = 0.25,
            // 0.5625 at u = 0.75.
            check(s * 0.5, 0.25, "half timer");
            check(s * 0.25, 0.0625, "quarter timer");
            check(s * 0.75, 0.5625, "three-quarter timer");
            // Half-timer body flash: base + 0.25 * (crest - base).
            if !killed {
                let half = hitmarker_flash_color_eased(s * 0.5, false).to_srgba();
                for (got, want, name) in [
                    (half.red, 1.0_f32, "red"),
                    (half.green, 0.975, "green"),
                    (half.blue, 0.875, "blue"),
                ] {
                    assert!(
                        (got - want).abs() < 1e-5,
                        "body half {name}: {got} != {want}"
                    );
                }
            }
            // 100-sample sweep: opaque, finite, each channel bounded between
            // base and crest, deterministic bits.
            for i in 0..100 {
                let timer = s * i as f32 / 99.0;
                let c = hitmarker_flash_color_eased(timer, killed).to_srgba();
                let again = hitmarker_flash_color_eased(timer, killed).to_srgba();
                assert!(
                    (c.alpha - 1.0).abs() < 1e-6,
                    "killed={killed} sweep timer={timer} alpha {:?}",
                    c.alpha
                );
                let got = [c.red, c.green, c.blue];
                for ch in 0..3 {
                    let lo = base[ch].min(crest[ch]) - 1e-5;
                    let hi = base[ch].max(crest[ch]) + 1e-5;
                    assert!(
                        got[ch].is_finite() && (lo..=hi).contains(&got[ch]),
                        "killed={killed} sweep timer={timer} channel {ch} out of bounds {}",
                        got[ch]
                    );
                }
                assert_eq!(
                    (
                        c.red.to_bits(),
                        c.green.to_bits(),
                        c.blue.to_bits(),
                        c.alpha.to_bits()
                    ),
                    (
                        again.red.to_bits(),
                        again.green.to_bits(),
                        again.blue.to_bits(),
                        again.alpha.to_bits()
                    ),
                    "killed={killed} sweep timer={timer} not deterministic"
                );
            }
            // At half timer the eased flash stays closer to base than the
            // legacy linear flash on every channel whose crest differs.
            let eased = hitmarker_flash_color_eased(s * 0.5, killed).to_srgba();
            let legacy = hitmarker_flash_color(s * 0.5, killed).to_srgba();
            let eased_ch = [eased.red, eased.green, eased.blue];
            let legacy_ch = [legacy.red, legacy.green, legacy.blue];
            for ch in 0..3 {
                if (crest[ch] - base[ch]).abs() < 1e-6 {
                    continue;
                }
                let eased_dist = (eased_ch[ch] - base[ch]).abs();
                let legacy_dist = (legacy_ch[ch] - base[ch]).abs();
                assert!(
                    eased_dist < legacy_dist - 1e-4,
                    "killed={killed} channel {ch}: eased dist {eased_dist} not closer to base \
                     than legacy {legacy_dist}"
                );
            }
            // Flash progress is synced with the eased font pop: both scale
            // their progress by u^2.
            let base_px = HITMARKER_BASE_FONT_PX;
            let amp = HITMARKER_POP_SCALE_AMP;
            let boost = HIT_KILL_POP_BOOST;
            assert!((base_px - 34.0).abs() < 1e-6, "base_px {base_px}");
            assert!((amp - 0.35).abs() < 1e-6, "amp {amp}");
            assert!((boost - 1.25).abs() < 1e-6, "boost {boost}");
            let k = if killed { boost } else { 1.0 };
            for timer in [s * 0.2, s * 0.5, s * 0.8] {
                let c = hitmarker_flash_color_eased(timer, killed).to_srgba();
                let flash_progress = (c.green - base[1]) / (crest[1] - base[1]);
                let font_progress = (hitmarker_font_size_event_eased(timer, "rifle", killed)
                    - base_px)
                    / (base_px * amp * 1.0 * k);
                assert!(
                    (flash_progress - font_progress).abs() < 1e-4,
                    "killed={killed} timer={timer}: flash {flash_progress} != font {font_progress}"
                );
            }
        }
    }

    #[test]
    fn scoreboard_visible_only_when_tab_held_and_live() {
        assert!(scoreboard_visible(true, true));
        assert!(!scoreboard_visible(false, true), "tab up");
        assert!(!scoreboard_visible(false, false), "tab up, not live");
        assert!(
            !scoreboard_visible(true, false),
            "tab held in lobby/countdown"
        );
    }

    #[test]
    fn zone_radius_dropped_threshold_and_direction() {
        assert!(zone_radius_dropped(200.0, 199.0), "1.0 m drop");
        assert!(
            !zone_radius_dropped(200.0, 199.5),
            "exactly 0.5 m is not > 0.5"
        );
        assert!(zone_radius_dropped(200.0, 199.4), "0.6 m drop");
        assert!(!zone_radius_dropped(200.0, 200.0), "equal radius");
        assert!(!zone_radius_dropped(150.0, 200.0), "rise/reset ignored");
        assert!(
            !zone_radius_dropped(0.0, 200.0),
            "first live radius ignored"
        );
        // Non-finite inputs on either side never fire.
        for (prev, cur) in [
            (f32::NAN, 100.0),
            (100.0, f32::NAN),
            (f32::INFINITY, 100.0),
            (f32::NEG_INFINITY, 100.0),
            (100.0, f32::INFINITY),
            (100.0, f32::NEG_INFINITY),
            (f32::NAN, f32::NAN),
        ] {
            assert!(!zone_radius_dropped(prev, cur), "prev={prev} cur={cur}");
        }
    }

    #[test]
    fn zone_banner_alpha_zero_endpoints_and_non_finite() {
        for t in [0.0f32, -0.0, -0.1, -5.0] {
            assert_eq!(zone_banner_alpha(t, ZONE_BANNER_S), 0.0, "timer={t}");
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(zone_banner_alpha(bad, ZONE_BANNER_S), 0.0, "timer={bad}");
            assert_eq!(zone_banner_alpha(1.0, bad), 0.0, "duration={bad}");
        }
        for d in [0.0f32, -0.0, -1.0] {
            assert_eq!(zone_banner_alpha(1.0, d), 0.0, "duration={d}");
        }
    }

    #[test]
    fn zone_banner_alpha_full_half_and_monotonic() {
        // Full opacity at the fade start, at full duration, and beyond.
        for t in [
            ZONE_BANNER_FADE_S,
            ZONE_BANNER_S,
            ZONE_BANNER_S * 2.0,
            f32::MAX,
        ] {
            let a = zone_banner_alpha(t, ZONE_BANNER_S);
            assert!((a - 1.0).abs() < 1e-6, "timer={t} alpha={a}");
        }
        // Half opacity halfway through the fade window.
        let half = zone_banner_alpha(ZONE_BANNER_FADE_S * 0.5, ZONE_BANNER_S);
        assert!((half - 0.5).abs() < 1e-6, "half={half}");
        // Strictly non-decreasing across the fade window, bounded 0..=1.
        let steps = 64;
        let mut prev = 0.0f32;
        for i in 1..=steps {
            let t = ZONE_BANNER_FADE_S * i as f32 / steps as f32;
            let a = zone_banner_alpha(t, ZONE_BANNER_S);
            assert!(a >= prev, "timer {t}: {a} below {prev}");
            assert!((0.0..=1.0).contains(&a), "alpha {a} outside 0..=1");
            prev = a;
        }
        assert!((prev - 1.0).abs() < 1e-6, "end={prev}");
        // Bounded for a sweep of timers/durations including extremes.
        for &t in &[-1.0, 0.0, 0.01, 0.3, 0.6, 1.0, 2.5, 100.0, f32::MAX] {
            for &d in &[-1.0, 0.0, 0.3, 0.6, 2.5, 100.0, f32::MAX] {
                let a = zone_banner_alpha(t, d);
                assert!((0.0..=1.0).contains(&a), "t={t} d={d} alpha={a}");
            }
        }
        // Short duration caps opacity by duration / FADE.
        let capped = zone_banner_alpha(10.0, ZONE_BANNER_FADE_S * 0.5);
        assert!((capped - 0.5).abs() < 1e-6, "capped={capped}");
    }

    #[test]
    fn zone_banner_pulse_alpha_breathes_within_fade_envelope() {
        assert_eq!(ZONE_BANNER_PULSE_MIN, 0.78);
        assert_eq!(ZONE_BANNER_PULSE_RAD_PER_S, 6.0);
        const {
            assert!(ZONE_BANNER_PULSE_RAD_PER_S > 0.0);
            assert!(ZONE_BANNER_PULSE_MIN > 0.5 && ZONE_BANNER_PULSE_MIN < 1.0);
        }

        // Hidden/expired/invalid timers or durations stay exactly 0 regardless
        // of the pulse phase.
        for phase in [0.0f32, 0.2, 1.0, -1.0, f32::NAN, f32::INFINITY] {
            for bad_timer in [0.0f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    zone_banner_pulse_alpha(bad_timer, ZONE_BANNER_S, phase),
                    0.0,
                    "timer={bad_timer} phase={phase}"
                );
            }
            for bad_dur in [0.0f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    zone_banner_pulse_alpha(1.0, bad_dur, phase),
                    0.0,
                    "duration={bad_dur} phase={phase}"
                );
            }
        }

        // Steady phase (timer above the fade tail): base envelope is 1.0.
        let timer = 2.0f32;
        let duration = ZONE_BANNER_S;
        let base = zone_banner_alpha(timer, duration);
        assert!((base - 1.0).abs() < 1e-6, "base={base}");
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for i in 0..200 {
            let t = i as f32 * 0.031;
            let a = zone_banner_pulse_alpha(timer, duration, t);
            assert!(a.is_finite(), "t={t} alpha={a}");
            assert!(
                (ZONE_BANNER_PULSE_MIN - 1e-5..=1.0 + 1e-5).contains(&a),
                "t={t} alpha={a} outside breathed envelope"
            );
            assert!(
                a <= zone_banner_alpha(timer, duration) + 1e-6,
                "t={t} alpha={a} exceeded fade envelope"
            );
            lo = lo.min(a);
            hi = hi.max(a);
        }
        // Non-constant: the sweep covers both extremes of the sine.
        assert!(hi - lo > 0.2, "lo={lo} hi={hi}");
        assert!((hi - 1.0).abs() < 1e-3, "hi={hi}");
        assert!((lo - ZONE_BANNER_PULSE_MIN).abs() < 1e-3, "lo={lo}");

        // t = 0 sits at the envelope midpoint.
        let midpoint = (ZONE_BANNER_PULSE_MIN + 1.0) * 0.5;
        let at_zero = zone_banner_pulse_alpha(timer, duration, 0.0);
        assert!((at_zero - midpoint).abs() < 1e-4, "at_zero={at_zero}");

        // Crest and trough of the sine.
        let rate = ZONE_BANNER_PULSE_RAD_PER_S;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let crest = zone_banner_pulse_alpha(timer, duration, crest_t);
        assert!((crest - base).abs() < 1e-4, "crest={crest} base={base}");
        let trough_t = 1.5 * std::f32::consts::PI / rate;
        let trough = zone_banner_pulse_alpha(timer, duration, trough_t);
        assert!(
            (trough - base * ZONE_BANNER_PULSE_MIN).abs() < 1e-4,
            "trough={trough}"
        );

        // One full period later the same phase comes around again.
        let period = std::f32::consts::TAU / rate;
        let crest_again = zone_banner_pulse_alpha(timer, duration, crest_t + period);
        assert!(
            (crest_again - crest).abs() < 1e-4,
            "crest_again={crest_again} crest={crest}"
        );
        let probe_t = 0.07f32;
        let probe = zone_banner_pulse_alpha(timer, duration, probe_t);
        let probe_again = zone_banner_pulse_alpha(timer, duration, probe_t + period);
        assert!(
            (probe_again - probe).abs() < 1e-4,
            "probe_again={probe_again} probe={probe}"
        );

        // Non-finite time falls back to t = 0 (the midpoint phase).
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let a = zone_banner_pulse_alpha(timer, duration, bad_t);
            assert!((a - midpoint).abs() < 1e-6, "t={bad_t} alpha={a}");
        }

        // Deterministic.
        for t in [0.0f32, 0.13, 0.9, 3.7] {
            assert_eq!(
                zone_banner_pulse_alpha(timer, duration, t),
                zone_banner_pulse_alpha(timer, duration, t),
                "t={t}"
            );
        }
    }

    #[test]
    fn zone_banner_pulse_alpha_respects_fade_tail() {
        let timer = 0.3f32;
        let duration = ZONE_BANNER_S;
        let base = zone_banner_alpha(timer, duration);
        assert!((base - 0.5).abs() < 1e-6, "base={base}");
        for i in 0..200 {
            let t = i as f32 * 0.031;
            let a = zone_banner_pulse_alpha(timer, duration, t);
            assert!(a.is_finite(), "t={t} alpha={a}");
            assert!(
                (base * ZONE_BANNER_PULSE_MIN - 1e-5..=base + 1e-5).contains(&a),
                "t={t} alpha={a} base={base}"
            );
            assert!(a <= base + 1e-6, "t={t} alpha={a} base={base}");
        }
        let crest_t = std::f32::consts::FRAC_PI_2 / ZONE_BANNER_PULSE_RAD_PER_S;
        let crest = zone_banner_pulse_alpha(timer, duration, crest_t);
        assert!((crest - base).abs() < 1e-4, "crest={crest} base={base}");

        // An expired timer is exactly hidden at every phase.
        for t in [0.0f32, 0.3, crest_t, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(zone_banner_pulse_alpha(0.0, duration, t), 0.0, "t={t}");
        }

        // At full lifetime the envelope is back to 1.0.
        let full = zone_banner_alpha(ZONE_BANNER_S, ZONE_BANNER_S);
        assert!((full - 1.0).abs() < 1e-6, "full={full}");
        let full_crest = zone_banner_pulse_alpha(ZONE_BANNER_S, ZONE_BANNER_S, crest_t);
        assert!((full_crest - 1.0).abs() < 1e-4, "full_crest={full_crest}");
    }

    #[test]
    fn zone_banner_font_size_pops_and_decays() {
        let base = ZONE_BANNER_BASE_FONT_PX;
        let amp = ZONE_BANNER_POP_SCALE_AMP;
        let pop_s = ZONE_BANNER_POP_S;
        let duration = ZONE_BANNER_S;

        // Constants are sane: finite, positive, within their windows.
        assert!(base.is_finite() && base > 0.0);
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0);
        assert!(pop_s.is_finite() && pop_s > 0.0 && pop_s < duration);
        let fade_s = ZONE_BANNER_FADE_S;
        assert!(fade_s.is_finite() && fade_s > 0.0);

        // Invalid timer inputs return the base size exactly.
        for timer in [0.0f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                zone_banner_font_size(timer, duration),
                base,
                "timer={timer}"
            );
        }
        // Invalid duration inputs return the base size exactly.
        for bad in [0.0f32, -0.1, f32::NAN, f32::INFINITY] {
            assert_eq!(zone_banner_font_size(0.5, bad), base, "duration={bad}");
        }
        assert_eq!(zone_banner_font_size(f32::NAN, f32::NAN), base);

        // Banner start: peak 26 * 1.22 = 31.72 px.
        let peak = zone_banner_font_size(duration, duration);
        assert!((peak - 31.72).abs() < 1e-4, "shrink start peak={peak}");
        assert!((peak - base * 1.22).abs() < 1e-4);

        // Halfway through the pop window (elapsed 0.15): factor 1.11 -> 28.86.
        let half = zone_banner_font_size(duration - 0.15, duration);
        assert!((half - 28.86).abs() < 1e-4, "half={half}");
        assert!((half - base * 1.11).abs() < 1e-4);

        // End of the pop window (elapsed 0.3) and later (elapsed 0.6): base.
        let done = zone_banner_font_size(duration - 0.3, duration);
        assert!((done - base).abs() < 1e-4, "done={done}");
        let later = zone_banner_font_size(duration - 0.6, duration);
        assert!((later - base).abs() < 1e-4, "later={later}");

        // timer > duration clamps elapsed to 0 -> peak.
        let over = zone_banner_font_size(3.0, duration);
        assert!((over - 31.72).abs() < 1e-4, "over={over}");

        // Sweep: finite, bounded, non-increasing with elapsed, deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let elapsed = i as f32 * 0.025;
            let timer = duration - elapsed;
            let a = zone_banner_font_size(timer, duration);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (base - 1e-5..=base * (1.0 + amp) + 1e-5).contains(&a),
                "i={i} a={a}"
            );
            assert!(a <= prev + 1e-6, "i={i} prev={prev} a={a}");
            prev = a;
            assert_eq!(
                a.to_bits(),
                zone_banner_font_size(timer, duration).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn zone_banner_font_size_matches_spawn_base() {
        let base = ZONE_BANNER_BASE_FONT_PX;
        let amp = ZONE_BANNER_POP_SCALE_AMP;
        let pop_s = ZONE_BANNER_POP_S;
        let duration = ZONE_BANNER_S;

        assert_eq!(base, 26.0);
        assert_eq!(pop_s, 0.3);
        assert_eq!(zone_banner_font_size(0.0, duration), base);
        assert_eq!(zone_banner_font_size(f32::NAN, duration), base);

        let at_start = zone_banner_font_size(duration, duration);
        let mid = zone_banner_font_size(duration - 0.15, duration);
        let end = zone_banner_font_size(duration - 0.3, duration);
        assert!(
            at_start > mid && mid > end,
            "at_start={at_start} mid={mid} end={end}"
        );
        assert!((at_start - 31.72).abs() < 1e-4, "peak={at_start}");
        assert!(
            (base..=base * (1.0 + amp) + 1e-4).contains(&at_start),
            "peak={at_start}"
        );
    }

    #[test]
    fn zone_banner_eased_font_size_settles_quadratically() {
        let base = ZONE_BANNER_BASE_FONT_PX;
        let amp = ZONE_BANNER_POP_SCALE_AMP;
        let pop = ZONE_BANNER_POP_S;
        let dur = ZONE_BANNER_S;
        assert!((base - 26.0).abs() < 1e-4, "base={base}");
        assert!((amp - 0.22).abs() < 1e-6, "amp={amp}");
        assert!((pop - 0.3).abs() < 1e-6, "pop={pop}");
        assert!((dur - 2.5).abs() < 1e-6, "dur={dur}");

        // Invalid timer inputs return the base size exactly.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0f32, -0.1] {
            assert_eq!(
                zone_banner_font_size_eased(timer, dur),
                base,
                "timer={timer}"
            );
        }
        // Invalid duration inputs return the base size exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0f32, -0.1] {
            assert_eq!(
                zone_banner_font_size_eased(0.5, bad),
                base,
                "duration={bad}"
            );
        }

        // Arm and over-armed timers share the 31.72 px peak.
        let peak = base * (1.0 + amp);
        assert!((peak - 31.72).abs() < 1e-4, "peak={peak}");
        for timer in [dur, dur + 1.0] {
            let got = zone_banner_font_size_eased(timer, dur);
            assert!((got - peak).abs() < 1e-3, "timer={timer} got={got}");
        }

        // Quadratic interior values: s = t * t with t = 1 - elapsed / pop.
        let half = zone_banner_font_size_eased(dur - pop * 0.5, dur);
        let want_half = base * (1.0 + amp * 0.25);
        assert!((want_half - 27.43).abs() < 1e-4, "want_half={want_half}");
        assert!((half - want_half).abs() < 1e-3, "half={half}");

        let quarter = zone_banner_font_size_eased(dur - pop * 0.25, dur);
        let want_quarter = base * (1.0 + amp * 0.5625);
        assert!(
            (want_quarter - 29.2175).abs() < 1e-4,
            "want_quarter={want_quarter}"
        );
        assert!((quarter - want_quarter).abs() < 1e-3, "quarter={quarter}");

        let three_quarter = zone_banner_font_size_eased(dur - pop * 0.75, dur);
        let want_three_quarter = base * (1.0 + amp * 0.0625);
        assert!(
            (want_three_quarter - 26.3575).abs() < 1e-4,
            "want_three_quarter={want_three_quarter}"
        );
        assert!(
            (three_quarter - want_three_quarter).abs() < 1e-3,
            "three_quarter={three_quarter}"
        );

        // Settled once elapsed reaches the pop window or later.
        for timer in [dur - pop, dur - pop * 2.0, 1.0] {
            let got = zone_banner_font_size_eased(timer, dur);
            assert!((got - base).abs() < 1e-4, "timer={timer} got={got}");
        }

        // Sweep: finite, bounded, non-increasing as elapsed grows, never
        // above the legacy linear curve, deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let elapsed = pop * 1.5 * i as f32 / 99.0;
            let timer = dur - elapsed;
            let a = zone_banner_font_size_eased(timer, dur);
            let legacy = zone_banner_font_size(timer, dur);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (base - 1e-4..=base * (1.0 + amp) + 1e-3).contains(&a),
                "i={i} a={a}"
            );
            assert!(a <= prev + 1e-4, "i={i} prev={prev} a={a}");
            assert!(a <= legacy + 1e-4, "i={i} a={a} legacy={legacy}");
            prev = a;
            assert_eq!(
                a.to_bits(),
                zone_banner_font_size_eased(timer, dur).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn zone_banner_eased_matches_legacy_at_ends_and_settles_faster() {
        let base = ZONE_BANNER_BASE_FONT_PX;
        let pop = ZONE_BANNER_POP_S;
        let dur = ZONE_BANNER_S;

        // Endpoints (arm, settled, expired, over-armed) equal the legacy curve.
        for timer in [dur, dur - pop, dur - pop * 2.0, 1.0, 0.0, -0.1, dur + 1.0] {
            let eased = zone_banner_font_size_eased(timer, dur);
            let legacy = zone_banner_font_size(timer, dur);
            assert!(
                (eased - legacy).abs() < 1e-4,
                "timer={timer} eased={eased} legacy={legacy}"
            );
        }

        // Invalid timer/duration pairs agree with legacy at the base size.
        for (timer, duration) in [
            (f32::NAN, dur),
            (f32::INFINITY, dur),
            (f32::NEG_INFINITY, dur),
            (dur, f32::NAN),
            (dur, f32::INFINITY),
            (dur, f32::NEG_INFINITY),
            (dur, 0.0),
            (dur, -0.1),
            (f32::NAN, f32::NAN),
        ] {
            let eased = zone_banner_font_size_eased(timer, duration);
            let legacy = zone_banner_font_size(timer, duration);
            assert_eq!(eased, base, "timer={timer} duration={duration}");
            assert!((eased - legacy).abs() < 1e-4);
        }

        // Strictly inside the legacy curve between the endpoints.
        for frac in [0.25f32, 0.5, 0.75] {
            let timer = dur - pop * frac;
            let eased = zone_banner_font_size_eased(timer, dur);
            let legacy = zone_banner_font_size(timer, dur);
            assert!(
                eased <= legacy - 1e-3,
                "frac={frac} eased={eased} legacy={legacy}"
            );
            assert!(
                eased >= base - 1e-4,
                "frac={frac} eased={eased} base={base}"
            );
        }

        // Deterministic bit-for-bit on repeated calls.
        let probe = dur - pop * 0.3;
        assert_eq!(
            zone_banner_font_size_eased(probe, dur).to_bits(),
            zone_banner_font_size_eased(probe, dur).to_bits()
        );
    }

    #[test]
    fn zone_banner_slide_px_slides_down_and_guards() {
        let slide = ZONE_BANNER_SLIDE_PX;
        let total = ZONE_BANNER_S;
        let pop = ZONE_BANNER_POP_S;
        assert!((slide - 10.0).abs() < 1e-6, "slide={slide}");
        assert!((total - 2.5).abs() < 1e-6, "total={total}");
        assert!((pop - 0.3).abs() < 1e-6, "pop={pop}");

        // Arm: full offset; half-way through the pop window: half offset;
        // end of the pop window: settled at rest.
        let at_arm = zone_banner_slide_px(total, total);
        assert!((at_arm - slide).abs() < 1e-5, "at_arm={at_arm}");
        let mid = zone_banner_slide_px(total - pop * 0.5, total);
        assert!((mid - slide * 0.5).abs() < 1e-5, "mid={mid}");
        let settled = zone_banner_slide_px(total - pop, total);
        assert!(settled.abs() < 1e-5, "settled={settled}");

        // Settled, expired, negative and non-finite timers all return 0.
        // (The exact end-of-pop timer `total - pop` is covered above within
        // 1e-5: f32 rounding of 2.5 - 2.2 leaves ~2e-6 px there.)
        for timer in [
            0.0f32,
            0.5,
            total - pop - 0.5,
            -0.3,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let s = zone_banner_slide_px(timer, total);
            assert!(s.abs() < 1e-6, "timer={timer} s={s}");
        }
        let boundary = zone_banner_slide_px(total - pop, total);
        assert!(boundary.abs() < 1e-5, "boundary={boundary}");

        // Already-armed frames (timer beyond duration) clamp at full offset.
        let over = zone_banner_slide_px(total + 1.0, total);
        assert!((over - slide).abs() < 1e-5, "over={over}");

        // Invalid durations return 0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
            let s = zone_banner_slide_px(0.5, bad);
            assert!(s.abs() < 1e-6, "duration={bad} s={s}");
        }

        // Ascending timer sweep toward arm: finite, bounded, deterministic,
        // non-decreasing as the timer grows toward the duration.
        let mut prev = -1.0f32;
        for i in 0..=100 {
            let timer = total * i as f32 / 100.0;
            let s = zone_banner_slide_px(timer, total);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!((0.0..=slide + 1e-5).contains(&s), "i={i} s={s}");
            assert!(s + 1e-6 >= prev, "i={i} prev={prev} s={s}");
            assert_eq!(
                s.to_bits(),
                zone_banner_slide_px(timer, total).to_bits(),
                "i={i}"
            );
            prev = s;
        }
    }

    #[test]
    fn zone_banner_slide_px_syncs_with_pop_window() {
        let slide = ZONE_BANNER_SLIDE_PX;
        let pop = ZONE_BANNER_POP_S;
        let total = ZONE_BANNER_S;
        let base = ZONE_BANNER_BASE_FONT_PX;
        let amp = ZONE_BANNER_POP_SCALE_AMP;

        for f in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let timer = total - pop * f;
            let s = zone_banner_slide_px(timer, total);
            let want = slide * (1.0 - f);
            assert!((s - want).abs() < 1e-5, "f={f} s={s} want={want}");
        }

        // At arm the font-size pop peaks while the slide starts at full offset.
        let arm_timer = total;
        let arm_font = zone_banner_font_size(arm_timer, total);
        let arm_slide = zone_banner_slide_px(arm_timer, total);
        assert!(
            (arm_font - base * (1.0 + amp)).abs() < 1e-4,
            "arm_font={arm_font}"
        );
        assert!((arm_font - 31.72).abs() < 1e-4, "arm_font={arm_font}");
        assert!((arm_slide - slide).abs() < 1e-5, "arm_slide={arm_slide}");

        // At the end of the pop window both the pop and the slide are settled.
        let end_timer = total - pop;
        let end_font = zone_banner_font_size(end_timer, total);
        let end_slide = zone_banner_slide_px(end_timer, total);
        assert!((end_font - base).abs() < 1e-5, "end_font={end_font}");
        assert!((end_font - 26.0).abs() < 1e-5, "end_font={end_font}");
        assert!(end_slide.abs() < 1e-5, "end_slide={end_slide}");

        // Halfway through the pop window: half slide, halfway font size.
        let half_timer = total - pop * 0.5;
        let half_slide = zone_banner_slide_px(half_timer, total);
        let half_font = zone_banner_font_size(half_timer, total);
        assert!((half_slide - 5.0).abs() < 1e-5, "half_slide={half_slide}");
        assert!((half_font - 28.86).abs() < 1e-4, "half_font={half_font}");

        // Deterministic across repeated evaluations.
        for f in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let timer = total - pop * f;
            assert_eq!(
                zone_banner_slide_px(timer, total).to_bits(),
                zone_banner_slide_px(timer, total).to_bits(),
                "f={f}"
            );
        }
    }

    #[test]
    fn zone_banner_exit_px_drifts_up_and_guards() {
        let exit = ZONE_BANNER_EXIT_PX;
        let fade = ZONE_BANNER_FADE_S;
        let ttl = ZONE_BANNER_S;
        assert!((exit - 6.0).abs() < 1e-6, "exit={exit}");
        assert!((fade - 0.6).abs() < 1e-6, "fade={fade}");
        assert!((ttl - 2.5).abs() < 1e-6, "ttl={ttl}");
        assert!(exit > 0.0 && exit <= 12.0, "exit={exit}");
        assert!(fade > 0.0 && fade < ttl, "fade={fade} ttl={ttl}");

        // Non-finite timers never drift.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(zone_banner_exit_px(bad), 0.0, "timer={bad}");
        }
        // Rest while alive and right at the start of the fade tail.
        for timer in [ttl, 1.5, fade + 0.3, fade] {
            let got = zone_banner_exit_px(timer);
            assert!(got.abs() < 1e-6, "timer={timer} got={got}");
        }
        // Expiry and negative timers clamp at the full exit distance.
        let zero = zone_banner_exit_px(0.0);
        assert!((zero - exit).abs() < 1e-5, "zero={zero}");
        let neg = zone_banner_exit_px(-0.4);
        assert!((neg - exit).abs() < 1e-5, "neg={neg}");
        // Linear drift through the fade tail: 75% remaining -> 25% drifted.
        let q3 = zone_banner_exit_px(fade * 0.75);
        assert!((q3 - exit * 0.25).abs() < 1e-5, "q3={q3}");
        let half = zone_banner_exit_px(fade * 0.5);
        assert!((half - exit * 0.5).abs() < 1e-5, "half={half}");
        let q1 = zone_banner_exit_px(fade * 0.25);
        assert!((q1 - exit * 0.75).abs() < 1e-5, "q1={q1}");

        // Ascending sweep toward expiry: finite, bounded, deterministic and
        // non-increasing as timer grows (drift shrinks as timer grows).
        let mut prev = zone_banner_exit_px(0.0);
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let a = zone_banner_exit_px(timer);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (0.0..=exit + 1e-5).contains(&a),
                "i={i} timer={timer} a={a}"
            );
            assert!(prev >= a - 1e-6, "i={i} prev={prev} a={a}");
            prev = a;
            assert_eq!(a.to_bits(), zone_banner_exit_px(timer).to_bits(), "i={i}");
        }
    }

    #[test]
    fn zone_banner_exit_px_composes_with_slide_in() {
        let exit = ZONE_BANNER_EXIT_PX;
        let ttl = ZONE_BANNER_S;
        let fade = ZONE_BANNER_FADE_S;
        let pop = ZONE_BANNER_POP_S;
        let slide_px = ZONE_BANNER_SLIDE_PX;
        // The slide-in pop window and the fade tail never overlap.
        assert!(ttl - pop > fade, "ttl={ttl} pop={pop} fade={fade}");

        // Arm time: full settle slide above rest, no exit drift yet.
        let arm_slide = zone_banner_slide_px(ttl, ttl);
        let arm_exit = zone_banner_exit_px(ttl);
        let arm_combined = -(arm_slide + arm_exit);
        assert!((arm_slide - slide_px).abs() < 1e-5, "arm_slide={arm_slide}");
        assert!(arm_exit.abs() < 1e-6, "arm_exit={arm_exit}");
        assert!(
            (arm_combined - -slide_px).abs() < 1e-5,
            "arm_combined={arm_combined}"
        );

        // Pop end: settled at rest, still no exit drift.
        let end_timer = ttl - pop;
        let end_slide = zone_banner_slide_px(end_timer, ttl);
        let end_exit = zone_banner_exit_px(end_timer);
        let end_combined = -(end_slide + end_exit);
        assert!(end_slide.abs() < 1e-5, "end_slide={end_slide}");
        assert!(end_exit.abs() < 1e-6, "end_exit={end_exit}");
        assert!(end_combined.abs() < 1e-5, "end_combined={end_combined}");

        // Mid-life and fade start: resting at zero, no drift.
        let mid_slide = zone_banner_slide_px(1.2, ttl);
        let mid_exit = zone_banner_exit_px(1.2);
        let mid_combined = -(mid_slide + mid_exit);
        assert!(mid_exit.abs() < 1e-6, "mid_exit={mid_exit}");
        assert!(mid_combined.abs() < 1e-6, "mid_combined={mid_combined}");
        let fade_slide = zone_banner_slide_px(fade, ttl);
        let fade_exit = zone_banner_exit_px(fade);
        let fade_combined = -(fade_slide + fade_exit);
        assert!(fade_exit.abs() < 1e-6, "fade_exit={fade_exit}");
        assert!(fade_combined.abs() < 1e-6, "fade_combined={fade_combined}");

        // Mid-fade: no slide left, half the exit drift upward (negative Y).
        let half_timer = fade * 0.5;
        let half_slide = zone_banner_slide_px(half_timer, ttl);
        let half_exit = zone_banner_exit_px(half_timer);
        let half_combined = -(half_slide + half_exit);
        assert!(half_slide.abs() < 1e-6, "half_slide={half_slide}");
        assert!(
            (half_exit - exit * 0.5).abs() < 1e-5,
            "half_exit={half_exit}"
        );
        assert!(
            (half_combined - -(exit * 0.5)).abs() < 1e-5,
            "half_combined={half_combined}"
        );

        // Expiry: full exit drift upward.
        let zero_slide = zone_banner_slide_px(0.0, ttl);
        let zero_exit = zone_banner_exit_px(0.0);
        let zero_combined = -(zero_slide + zero_exit);
        assert!((zero_exit - exit).abs() < 1e-5, "zero_exit={zero_exit}");
        assert!(
            (zero_combined - -exit).abs() < 1e-5,
            "zero_combined={zero_combined}"
        );

        // Whole-lifetime sweep: the combined offset is finite, deterministic
        // and reaches the full upward drift at expiry.
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let combined = -(zone_banner_slide_px(timer, ttl) + zone_banner_exit_px(timer));
            assert!(combined.is_finite(), "i={i} combined={combined}");
            let again = -(zone_banner_slide_px(timer, ttl) + zone_banner_exit_px(timer));
            assert_eq!(combined.to_bits(), again.to_bits(), "i={i}");
            if i == 0 {
                assert!((combined - -exit).abs() < 1e-5, "combined={combined}");
            }
        }
    }

    #[test]
    fn zone_banner_exit_shrink_scale_recedes_in_fade_and_guards() {
        let frac = ZONE_BANNER_EXIT_SHRINK_FRAC;
        let fade = ZONE_BANNER_FADE_S;
        let ttl = ZONE_BANNER_S;
        assert!((frac - 0.10).abs() < 1e-6, "frac={frac}");
        assert!((fade - 0.6).abs() < 1e-6, "fade={fade}");
        assert!((ttl - 2.5).abs() < 1e-6, "ttl={ttl}");
        assert!(frac > 0.0 && frac < 0.5, "frac={frac}");
        assert!(fade > 0.0 && fade < ttl, "fade={fade} ttl={ttl}");

        // Non-finite timers never shrink.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(zone_banner_exit_shrink_scale(bad), 1.0, "timer={bad}");
        }
        // Full size while alive and right at the start of the fade tail.
        for timer in [ttl, 1.5, fade + 0.2, fade] {
            let got = zone_banner_exit_shrink_scale(timer);
            assert!((got - 1.0).abs() < 1e-6, "timer={timer} got={got}");
        }
        // Expiry and negative timers clamp at the full recede.
        let zero = zone_banner_exit_shrink_scale(0.0);
        assert!((zero - (1.0 - frac)).abs() < 1e-5, "zero={zero}");
        let neg = zone_banner_exit_shrink_scale(-0.3);
        assert!((neg - (1.0 - frac)).abs() < 1e-5, "neg={neg}");
        // Linear recede through the fade tail: 75% remaining -> 25% shrunk.
        let q3 = zone_banner_exit_shrink_scale(fade * 0.75);
        assert!((q3 - (1.0 - frac * 0.25)).abs() < 1e-5, "q3={q3}");
        let half = zone_banner_exit_shrink_scale(fade * 0.5);
        assert!((half - (1.0 - frac * 0.5)).abs() < 1e-5, "half={half}");
        let q1 = zone_banner_exit_shrink_scale(fade * 0.25);
        assert!((q1 - (1.0 - frac * 0.75)).abs() < 1e-5, "q1={q1}");

        // Ascending sweep: finite, bounded, deterministic and non-decreasing
        // as timer grows (shrink eases off as the timer rises).
        let mut prev = zone_banner_exit_shrink_scale(0.0);
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let a = zone_banner_exit_shrink_scale(timer);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&a),
                "i={i} timer={timer} a={a}"
            );
            if i > 0 {
                assert!(prev <= a + 1e-6, "i={i} prev={prev} a={a}");
            }
            prev = a;
            assert_eq!(
                a.to_bits(),
                zone_banner_exit_shrink_scale(timer).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn zone_banner_exit_shrink_scale_composes_with_font_pop() {
        let base = ZONE_BANNER_BASE_FONT_PX;
        let amp = ZONE_BANNER_POP_SCALE_AMP;
        let frac = ZONE_BANNER_EXIT_SHRINK_FRAC;
        let fade = ZONE_BANNER_FADE_S;
        let ttl = ZONE_BANNER_S;
        let pop = ZONE_BANNER_POP_S;
        // The arming size pop settles before the fade tail begins.
        assert!(ttl - pop > fade, "ttl={ttl} pop={pop} fade={fade}");

        let size =
            |timer: f32| zone_banner_font_size(timer, ttl) * zone_banner_exit_shrink_scale(timer);
        assert!(
            (size(ttl) - base * (1.0 + amp)).abs() < 1e-4,
            "arm={}",
            size(ttl)
        );
        assert!(
            (size(ttl - pop) - base).abs() < 1e-4,
            "pop_end={}",
            size(ttl - pop)
        );
        assert!(
            (size(fade) - base).abs() < 1e-4,
            "fade_start={}",
            size(fade)
        );
        assert!(
            (size(fade * 0.5) - base * (1.0 - frac * 0.5)).abs() < 1e-4,
            "mid_fade={}",
            size(fade * 0.5)
        );
        assert!(
            (size(0.0) - base * (1.0 - frac)).abs() < 1e-4,
            "expiry={}",
            size(0.0)
        );

        let peak = base * (1.0 + amp);
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let s = size(timer);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!(
                (base * (1.0 - frac) - 1e-4..=peak + 1e-4).contains(&s),
                "i={i} timer={timer} s={s}"
            );
            assert_eq!(s.to_bits(), size(timer).to_bits(), "i={i} timer={timer}");
            // During the fade tail the size shrinks as the timer falls, i.e.
            // it is non-decreasing as the timer grows.
            if i > 0 && timer <= fade {
                let prev = size(ttl * (i - 1) as f32 / 100.0);
                assert!(prev <= s + 1e-6, "i={i} timer={timer} prev={prev} s={s}");
            }
        }
    }

    #[test]
    fn zone_banner_eased_slide_and_exit_settle_smoothly() {
        let pop = ZONE_BANNER_POP_S;
        let slide_px = ZONE_BANNER_SLIDE_PX;
        let fade = ZONE_BANNER_FADE_S;
        let exit_px = ZONE_BANNER_EXIT_PX;
        let frac = ZONE_BANNER_EXIT_SHRINK_FRAC;
        let dur = ZONE_BANNER_S;
        assert!((pop - 0.3).abs() < 1e-6, "pop={pop}");
        assert!((slide_px - 10.0).abs() < 1e-6, "slide_px={slide_px}");
        assert!((fade - 0.6).abs() < 1e-6, "fade={fade}");
        assert!((exit_px - 6.0).abs() < 1e-6, "exit_px={exit_px}");
        assert!((frac - 0.10).abs() < 1e-6, "frac={frac}");
        assert!((dur - 2.5).abs() < 1e-6, "dur={dur}");

        // Slide guards: non-finite timers/durations and non-positive duration
        // settle at 0 px.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(zone_banner_slide_px_eased(bad, dur), 0.0, "timer={bad}");
            assert_eq!(zone_banner_slide_px_eased(dur, bad), 0.0, "duration={bad}");
            assert_eq!(zone_banner_exit_px_eased(bad), 0.0, "timer={bad}");
            assert_eq!(zone_banner_exit_shrink_scale_eased(bad), 1.0, "timer={bad}");
        }
        for bad_dur in [0.0f32, -0.1] {
            assert_eq!(
                zone_banner_slide_px_eased(dur, bad_dur),
                0.0,
                "duration={bad_dur}"
            );
        }

        // Slide endpoints: full 10 px at arm and when over-armed, 0 px once
        // the pop window has elapsed.
        let at_arm = zone_banner_slide_px_eased(dur, dur);
        assert!((at_arm - 10.0).abs() < 1e-4, "at_arm={at_arm}");
        let over = zone_banner_slide_px_eased(dur + 1.0, dur);
        assert!((over - 10.0).abs() < 1e-4, "over={over}");
        let q1 = zone_banner_slide_px_eased(dur - pop * 0.25, dur);
        assert!((q1 - 10.0 * 0.5625).abs() < 1e-3, "q1={q1}");
        let half = zone_banner_slide_px_eased(dur - pop * 0.5, dur);
        assert!((half - 2.5).abs() < 1e-3, "half={half}");
        let q3 = zone_banner_slide_px_eased(dur - pop * 0.75, dur);
        assert!((q3 - 0.625).abs() < 1e-3, "q3={q3}");
        for timer in [dur - pop, dur - pop * 2.0] {
            let settled = zone_banner_slide_px_eased(timer, dur);
            assert!(settled.abs() < 1e-4, "timer={timer} settled={settled}");
        }

        // Slide sweep: finite, bounded, non-increasing as elapsed grows,
        // inside the legacy linear curve, deterministic.
        let mut prev = zone_banner_slide_px_eased(dur, dur);
        for i in 0..=100 {
            let elapsed = pop * 1.5 * i as f32 / 99.0;
            let timer = dur - elapsed;
            let v = zone_banner_slide_px_eased(timer, dur);
            assert!(v.is_finite(), "i={i} v={v}");
            assert!(
                (-1e-4..=slide_px + 1e-4).contains(&v),
                "i={i} timer={timer} v={v}"
            );
            assert!(v <= prev + 1e-4, "i={i} prev={prev} v={v}");
            prev = v;
            let legacy = zone_banner_slide_px(timer, dur);
            assert!(
                v <= legacy + 1e-4,
                "i={i} timer={timer} v={v} legacy={legacy}"
            );
            assert_eq!(
                v.to_bits(),
                zone_banner_slide_px_eased(timer, dur).to_bits(),
                "i={i}"
            );
        }

        // Exit hold: no drift/shrink while the timer is at or above the tail.
        for timer in [fade, 0.9, 1.3] {
            let e = zone_banner_exit_px_eased(timer);
            assert!(e.abs() < 1e-6, "timer={timer} exit={e}");
            let s = zone_banner_exit_shrink_scale_eased(timer);
            assert!((s - 1.0).abs() < 1e-6, "timer={timer} shrink={s}");
        }
        // Expiry and negative timers clamp at full float and full shrink.
        for timer in [0.0f32, -0.2] {
            let e = zone_banner_exit_px_eased(timer);
            assert!((e - 6.0).abs() < 1e-6, "timer={timer} exit={e}");
            let s = zone_banner_exit_shrink_scale_eased(timer);
            assert!((s - 0.90).abs() < 1e-6, "timer={timer} shrink={s}");
        }
        // Smoothstep values: f = 0.25 -> s = 0.15625, f = 0.5 -> s = 0.5,
        // f = 0.75 -> s = 0.84375.
        let q3_exit = zone_banner_exit_px_eased(fade * 0.75);
        assert!((q3_exit - 0.9375).abs() < 1e-4, "q3_exit={q3_exit}");
        let q3_shrink = zone_banner_exit_shrink_scale_eased(fade * 0.75);
        assert!((q3_shrink - 0.984375).abs() < 1e-5, "q3_shrink={q3_shrink}");
        let half_exit = zone_banner_exit_px_eased(fade * 0.5);
        assert!((half_exit - 3.0).abs() < 1e-4, "half_exit={half_exit}");
        let half_shrink = zone_banner_exit_shrink_scale_eased(fade * 0.5);
        assert!(
            (half_shrink - 0.95).abs() < 1e-5,
            "half_shrink={half_shrink}"
        );
        let q1_exit = zone_banner_exit_px_eased(fade * 0.25);
        assert!((q1_exit - 5.0625).abs() < 1e-4, "q1_exit={q1_exit}");
        let q1_shrink = zone_banner_exit_shrink_scale_eased(fade * 0.25);
        assert!((q1_shrink - 0.915625).abs() < 1e-5, "q1_shrink={q1_shrink}");

        // Tail sweep: exit non-increasing in timer bounded to the configured
        // range; shrink non-decreasing in timer bounded to the configured
        // range; finite and deterministic.
        let mut prev_exit = zone_banner_exit_px_eased(0.0);
        let mut prev_shrink = zone_banner_exit_shrink_scale_eased(0.0);
        for i in 0..=100 {
            let timer = fade * i as f32 / 99.0;
            let e = zone_banner_exit_px_eased(timer);
            assert!(e.is_finite(), "i={i} e={e}");
            assert!(
                (-1e-5..=exit_px + 1e-5).contains(&e),
                "i={i} timer={timer} e={e}"
            );
            assert!(e <= prev_exit + 1e-5, "i={i} prev_exit={prev_exit} e={e}");
            prev_exit = e;
            let s = zone_banner_exit_shrink_scale_eased(timer);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!(
                (1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&s),
                "i={i} timer={timer} s={s}"
            );
            assert!(
                s >= prev_shrink - 1e-5,
                "i={i} prev_shrink={prev_shrink} s={s}"
            );
            prev_shrink = s;
            assert_eq!(
                e.to_bits(),
                zone_banner_exit_px_eased(timer).to_bits(),
                "i={i}"
            );
            assert_eq!(
                s.to_bits(),
                zone_banner_exit_shrink_scale_eased(timer).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn zone_banner_eased_slide_and_exit_match_legacy_and_settle_faster() {
        let dur = ZONE_BANNER_S;
        let pop = ZONE_BANNER_POP_S;
        let fade = ZONE_BANNER_FADE_S;

        // Slide endpoints match legacy exactly.
        for timer in [dur, dur - pop, dur - pop * 2.0, 0.5, dur + 1.0] {
            let eased = zone_banner_slide_px_eased(timer, dur);
            let legacy = zone_banner_slide_px(timer, dur);
            assert!(
                (eased - legacy).abs() < 1e-4,
                "timer={timer} eased={eased} legacy={legacy}"
            );
        }
        // Interior: eased stays inside the legacy curve and settles faster.
        for frac in [0.25f32, 0.5, 0.75] {
            let timer = dur - pop * frac;
            let eased = zone_banner_slide_px_eased(timer, dur);
            let legacy = zone_banner_slide_px(timer, dur);
            assert!(
                eased <= legacy - 1e-3,
                "frac={frac} eased={eased} legacy={legacy}"
            );
            assert!(eased >= -1e-4, "frac={frac} eased={eased}");
        }

        // Exit float and shrink endpoints match legacy exactly.
        for timer in [0.0f32, -0.2, fade, 0.9] {
            let eased_exit = zone_banner_exit_px_eased(timer);
            let legacy_exit = zone_banner_exit_px(timer);
            assert!(
                (eased_exit - legacy_exit).abs() < 1e-5,
                "timer={timer} eased={eased_exit} legacy={legacy_exit}"
            );
            let eased_shrink = zone_banner_exit_shrink_scale_eased(timer);
            let legacy_shrink = zone_banner_exit_shrink_scale(timer);
            assert!(
                (eased_shrink - legacy_shrink).abs() < 1e-5,
                "timer={timer} eased={eased_shrink} legacy={legacy_shrink}"
            );
        }
        // Midpoint matches legacy exactly.
        let mid = fade * 0.5;
        assert!(
            (zone_banner_exit_px_eased(mid) - zone_banner_exit_px(mid)).abs() < 1e-5,
            "mid={mid}"
        );
        assert!(
            (zone_banner_exit_shrink_scale_eased(mid) - zone_banner_exit_shrink_scale(mid)).abs()
                < 1e-5,
            "mid={mid}"
        );
        // Third quarter (f = 0.25): eased trails legacy linearly.
        let q3 = fade * 0.75;
        let legacy_exit_q3 = zone_banner_exit_px(q3);
        let legacy_shrink_q3 = zone_banner_exit_shrink_scale(q3);
        assert!(
            zone_banner_exit_px_eased(q3) <= legacy_exit_q3 - 1e-3,
            "q3={q3}"
        );
        assert!(
            zone_banner_exit_shrink_scale_eased(q3) >= legacy_shrink_q3 + 1e-4,
            "q3={q3}"
        );
        // First quarter (f = 0.75): eased leads legacy linearly.
        let q1 = fade * 0.25;
        let legacy_exit_q1 = zone_banner_exit_px(q1);
        let legacy_shrink_q1 = zone_banner_exit_shrink_scale(q1);
        assert!(
            zone_banner_exit_px_eased(q1) >= legacy_exit_q1 + 1e-3,
            "q1={q1}"
        );
        assert!(
            zone_banner_exit_shrink_scale_eased(q1) <= legacy_shrink_q1 - 1e-4,
            "q1={q1}"
        );

        // Deterministic bit-for-bit on repeated calls.
        let probe_timer = fade * 0.3;
        assert_eq!(
            zone_banner_exit_px_eased(probe_timer).to_bits(),
            zone_banner_exit_px_eased(probe_timer).to_bits()
        );
        assert_eq!(
            zone_banner_exit_shrink_scale_eased(probe_timer).to_bits(),
            zone_banner_exit_shrink_scale_eased(probe_timer).to_bits()
        );
        let probe_slide = dur - pop * 0.3;
        assert_eq!(
            zone_banner_slide_px_eased(probe_slide, dur).to_bits(),
            zone_banner_slide_px_eased(probe_slide, dur).to_bits()
        );
    }

    #[test]
    fn zone_banner_tint_at_breathes_and_guards() {
        let base = ZONE_BANNER_RGB;
        let crest = ZONE_BANNER_TINT_CREST_RGB;
        let mid = [1.0f32, 0.655, 0.36];
        let rate = ZONE_BANNER_PULSE_RAD_PER_S;
        let expected_base = [1.0f32, 0.55, 0.22];
        let expected_crest = [1.0f32, 0.76, 0.5];

        for (c, (b, e)) in base.iter().zip(expected_base.iter()).enumerate() {
            assert!((b - e).abs() < 1e-6, "base[{c}]={b} want={e}");
            assert!(b.is_finite() && (0.0..=1.0).contains(b), "base[{c}]={b}");
        }
        for (c, (v, e)) in crest.iter().zip(expected_crest.iter()).enumerate() {
            assert!((v - e).abs() < 1e-6, "crest[{c}]={v} want={e}");
            assert!(v.is_finite() && (0.0..=1.0).contains(v), "crest[{c}]={v}");
        }
        assert!(crest[1] > base[1], "crest G {} base {}", crest[1], base[1]);
        assert!(crest[2] > base[2], "crest B {} base {}", crest[2], base[2]);
        assert!((crest[0] - base[0]).abs() < 1e-6);
        assert!((rate - 6.0).abs() < 1e-6, "rate={rate}");

        let close3 = |got: [f32; 3], want: [f32; 3], tol: f32, label: &str| {
            for (c, (g, w)) in got.iter().zip(want.iter()).enumerate() {
                assert!((g - w).abs() < tol, "{label} c={c} got={g} want={w}");
            }
        };

        // t = 0 -> sin = 0 -> s = 0.5 -> midpoint.
        close3(zone_banner_tint_at(0.0), mid, 1e-5, "t=0");
        // sin = 1 -> s = 1 -> crest.
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        close3(zone_banner_tint_at(crest_t), crest, 1e-5, "crest");
        // sin = -1 -> s = 0 -> base (trough).
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        close3(zone_banner_tint_at(trough_t), base, 1e-5, "trough");
        // Half a period later sin = 0 again -> midpoint.
        let half_t = std::f32::consts::PI / rate;
        close3(zone_banner_tint_at(half_t), mid, 1e-5, "half period");

        // Non-finite time returns the base tint exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let tint = zone_banner_tint_at(bad);
            for (c, (g, b)) in tint.iter().zip(base.iter()).enumerate() {
                assert_eq!(g.to_bits(), b.to_bits(), "t={bad} c={c}");
            }
        }

        // Periodic with TAU / rate.
        let period = std::f32::consts::TAU / rate;
        for t in [0.05f32, 0.2, 0.5] {
            let a = zone_banner_tint_at(t);
            let b = zone_banner_tint_at(t + period);
            for (c, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                assert!((x - y).abs() < 1e-4, "period t={t} c={c} a={x} b={y}");
            }
        }

        // Sweep one full cycle: finite, bounded per channel, deterministic.
        for i in 0..=100 {
            let t = period * i as f32 / 100.0;
            let tint = zone_banner_tint_at(t);
            assert!(
                tint.iter().all(|v| v.is_finite()),
                "i={i} t={t} tint={tint:?}"
            );
            for (c, ((v, b), cr)) in tint.iter().zip(base.iter()).zip(crest.iter()).enumerate() {
                let lo = b.min(*cr) - 1e-5;
                let hi = b.max(*cr) + 1e-5;
                assert!(
                    (lo..=hi).contains(v),
                    "i={i} t={t} c={c} v={v} range={lo}..={hi}"
                );
            }
            assert_eq!(
                tint.map(f32::to_bits),
                zone_banner_tint_at(t).map(f32::to_bits),
                "i={i} t={t}"
            );
        }
    }

    #[test]
    fn weapon_changed_ignores_first_frame_and_equal_ids() {
        assert!(!weapon_changed(None, "rifle"), "first observed frame");
        assert!(!weapon_changed(Some("rifle"), "rifle"), "same id");
        assert!(weapon_changed(Some("rifle"), "shotgun"), "rifle -> shotgun");
        assert!(weapon_changed(Some("smg"), "rifle"), "smg -> rifle");
        // NaN-free string comparison: empty vs non-empty is a change too.
        assert!(weapon_changed(Some(""), "rifle"), "empty -> rifle");
        assert!(!weapon_changed(None, ""), "first observed empty id");
    }

    #[test]
    fn equip_toast_alpha_zero_endpoints_and_non_finite() {
        for t in [0.0f32, -0.0, -0.1, -5.0] {
            assert_eq!(equip_toast_alpha(t, EQUIP_TOAST_S), 0.0, "timer={t}");
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(equip_toast_alpha(bad, EQUIP_TOAST_S), 0.0, "timer={bad}");
            assert_eq!(equip_toast_alpha(1.0, bad), 0.0, "duration={bad}");
        }
        for d in [0.0f32, -0.0, -1.0] {
            assert_eq!(equip_toast_alpha(1.0, d), 0.0, "duration={d}");
        }
    }

    #[test]
    fn equip_toast_alpha_full_half_and_monotonic() {
        // Full opacity at the fade start, at full duration and beyond.
        for t in [
            EQUIP_TOAST_FADE_S,
            EQUIP_TOAST_S,
            EQUIP_TOAST_S * 2.0,
            f32::MAX,
        ] {
            let a = equip_toast_alpha(t, EQUIP_TOAST_S);
            assert!((a - 1.0).abs() < 1e-6, "timer={t} alpha={a}");
        }
        // Half opacity halfway through the fade window.
        let half = equip_toast_alpha(EQUIP_TOAST_FADE_S * 0.5, EQUIP_TOAST_S);
        assert!((half - 0.5).abs() < 1e-6, "half={half}");
        // Strictly non-decreasing across the fade window, bounded 0..=1.
        let steps = 64;
        let mut prev = 0.0f32;
        for i in 1..=steps {
            let t = EQUIP_TOAST_FADE_S * i as f32 / steps as f32;
            let a = equip_toast_alpha(t, EQUIP_TOAST_FADE_S);
            assert!(a >= prev, "timer {t}: {a} below {prev}");
            assert!((0.0..=1.0).contains(&a), "alpha {a} outside 0..=1");
            prev = a;
        }
        assert!((prev - 1.0).abs() < 1e-6, "end={prev}");
        // Bounded for a sweep of timers/durations including extremes.
        for &t in &[-1.0, 0.0, 0.01, 0.3, 0.5, 1.0, 1.8, 100.0, f32::MAX] {
            for &d in &[-1.0, 0.0, 0.5, 1.8, 100.0, f32::MAX] {
                let a = equip_toast_alpha(t, d);
                assert!((0.0..=1.0).contains(&a), "t={t} d={d} alpha={a}");
            }
        }
        assert!(
            (equip_toast_alpha(0.1, EQUIP_TOAST_S) - 0.2).abs() < 1e-6,
            "one fifth into the fade window"
        );
    }

    #[test]
    fn equip_toast_pulse_alpha_breathes_within_fade_envelope() {
        // Constants stay in their documented domain.
        assert_eq!(EQUIP_TOAST_PULSE_MIN, 0.78);
        assert_eq!(EQUIP_TOAST_PULSE_RAD_PER_S, 6.0);
        const {
            assert!(EQUIP_TOAST_PULSE_RAD_PER_S > 0.0);
            assert!(EQUIP_TOAST_PULSE_RAD_PER_S.is_finite());
            assert!(EQUIP_TOAST_PULSE_MIN > 0.0 && EQUIP_TOAST_PULSE_MIN < 1.0);
        }

        // Hidden/expired/invalid timers or durations stay exactly 0 regardless
        // of the pulse phase.
        for phase in [0.0f32, 0.3, 1.0, 2.5, f32::NAN, f32::INFINITY] {
            for bad_timer in [
                0.0f32,
                -0.0,
                -0.1,
                -5.0,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                assert_eq!(
                    equip_toast_pulse_alpha(bad_timer, EQUIP_TOAST_S, phase),
                    0.0,
                    "timer={bad_timer} phase={phase}"
                );
            }
            for bad_dur in [
                0.0f32,
                -0.0,
                -1.0,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                assert_eq!(
                    equip_toast_pulse_alpha(1.0, bad_dur, phase),
                    0.0,
                    "duration={bad_dur} phase={phase}"
                );
            }
        }

        let timer = EQUIP_TOAST_S;
        let duration = EQUIP_TOAST_S;
        let base = equip_toast_alpha(timer, duration);
        assert!((base - 1.0).abs() < 1e-6, "base={base}");
        let rate = EQUIP_TOAST_PULSE_RAD_PER_S;

        // Crest: sin = +1 -> full fade envelope.
        let crest_t = 0.5 * std::f32::consts::PI / rate;
        let crest = equip_toast_pulse_alpha(timer, duration, crest_t);
        assert!(
            (crest - base * 1.0).abs() < 1e-5,
            "crest={crest} base={base}"
        );

        // Trough: sin = -1 -> minimum breathing factor.
        let trough_t = 1.5 * std::f32::consts::PI / rate;
        let trough = equip_toast_pulse_alpha(timer, duration, trough_t);
        assert!(
            (trough - base * EQUIP_TOAST_PULSE_MIN).abs() < 1e-5,
            "trough={trough} want={}",
            base * EQUIP_TOAST_PULSE_MIN
        );

        // Non-finite t falls back to phase 0.0 (midpoint factor).
        let midpoint = base * (EQUIP_TOAST_PULSE_MIN + (1.0 - EQUIP_TOAST_PULSE_MIN) * 0.5);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let a = equip_toast_pulse_alpha(timer, duration, bad);
            assert!((a - midpoint).abs() < 1e-5, "t={bad} a={a} want={midpoint}");
        }

        // Periodic in t with TAU / rate.
        let period = std::f32::consts::TAU / rate;
        for probe in [0.0f32, 0.13, 0.4, 1.7, crest_t, trough_t] {
            let a = equip_toast_pulse_alpha(timer, duration, probe);
            let b = equip_toast_pulse_alpha(timer, duration, probe + period);
            assert!((a - b).abs() < 1e-4, "t={probe} a={a} b={b}");
        }

        // Sweep: finite, within the breathing band, deterministic.
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let a = equip_toast_pulse_alpha(timer, duration, t);
            assert!(a.is_finite(), "t={t} a={a}");
            assert!((0.0..=base + 1e-5).contains(&a), "t={t} a={a}");
            assert!(
                (base * EQUIP_TOAST_PULSE_MIN - 1e-5..=base + 1e-5).contains(&a),
                "t={t} a={a}"
            );
            assert_eq!(
                a.to_bits(),
                equip_toast_pulse_alpha(timer, duration, t).to_bits()
            );
        }

        // Fade tail respected halfway through the fade window: envelope 0.5.
        let half_timer = EQUIP_TOAST_FADE_S * 0.5;
        let half_base = equip_toast_alpha(half_timer, duration);
        assert!((half_base - 0.5).abs() < 1e-6, "half_base={half_base}");
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let a = equip_toast_pulse_alpha(half_timer, duration, t);
            assert!(a.is_finite(), "t={t} a={a}");
            assert!((0.0..=0.5 + 1e-5).contains(&a), "t={t} a={a}");
            assert!(
                (half_base * EQUIP_TOAST_PULSE_MIN - 1e-5..=half_base + 1e-5).contains(&a),
                "t={t} a={a}"
            );
        }
    }

    #[test]
    fn equip_toast_pulse_alpha_keeps_fade_envelope_bounds() {
        let timers = [1.8f32, 1.3, 0.5, 0.25, 0.05, 0.0, -0.1, f32::NAN];
        let phases = [0.0f32, 0.3, 1.0, 2.7];
        for timer in timers {
            let base = equip_toast_alpha(timer, EQUIP_TOAST_S);
            for t in phases {
                let a = equip_toast_pulse_alpha(timer, EQUIP_TOAST_S, t);
                assert!(a.is_finite(), "timer={timer} t={t} a={a}");
                assert!(a >= 0.0, "timer={timer} t={t} a={a}");
                assert!(a <= base + 1e-5, "timer={timer} t={t} a={a} base={base}");
                assert_eq!(
                    a.to_bits(),
                    equip_toast_pulse_alpha(timer, EQUIP_TOAST_S, t).to_bits(),
                    "timer={timer} t={t}"
                );
            }
        }
    }

    #[test]
    fn equip_toast_pulse_rate_scale_and_rate_per_weapon() {
        let base_rate = EQUIP_TOAST_PULSE_RAD_PER_S;
        assert_eq!(base_rate, 6.0);
        let cases = [
            ("sniper", 0.8, 4.8),
            ("shotgun", 0.85, 5.1),
            ("lmg", 0.9, 5.4),
            ("smg", 1.3, 7.8),
            ("rifle", 1.0, 6.0),
            ("", 1.0, 6.0),
            ("railgun", 1.0, 6.0),
        ];
        for (id, want_scale, want_rate) in cases {
            let scale = equip_toast_pulse_rate_scale(id);
            assert!(
                (scale - want_scale).abs() < 1e-6,
                "id={id} scale={scale} want={want_scale}"
            );
            assert!(scale.is_finite() && scale > 0.0, "id={id} scale={scale}");
            assert!((0.8..=1.3).contains(&scale), "id={id} scale={scale}");
            let rate = equip_toast_pulse_rate_for(id);
            assert!(
                (rate - want_rate).abs() < 1e-5,
                "id={id} rate={rate} want={want_rate}"
            );
            assert!(rate.is_finite() && rate > 0.0, "id={id} rate={rate}");
            assert_eq!(
                scale.to_bits(),
                equip_toast_pulse_rate_scale(id).to_bits(),
                "id={id}"
            );
            assert_eq!(
                rate.to_bits(),
                equip_toast_pulse_rate_for(id).to_bits(),
                "id={id}"
            );
        }
        let smg = equip_toast_pulse_rate_scale("smg");
        let rifle = equip_toast_pulse_rate_scale("rifle");
        let lmg = equip_toast_pulse_rate_scale("lmg");
        let shotgun = equip_toast_pulse_rate_scale("shotgun");
        let sniper = equip_toast_pulse_rate_scale("sniper");
        assert!(
            smg > rifle && rifle > lmg && lmg > shotgun && shotgun > sniper,
            "smg={smg} rifle={rifle} lmg={lmg} shotgun={shotgun} sniper={sniper}"
        );
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"] {
            let rate = equip_toast_pulse_rate_for(id);
            let scaled = base_rate * equip_toast_pulse_rate_scale(id);
            assert!(
                (rate - scaled).abs() < 1e-6,
                "id={id} rate={rate} scaled={scaled}"
            );
        }
        for id in ["rifle", "", "unknown"] {
            assert_eq!(equip_toast_pulse_rate_for(id), base_rate, "id={id}");
            assert_eq!(equip_toast_pulse_rate_for(id), 6.0, "id={id}");
        }
        assert!((equip_toast_pulse_rate_for("sniper") - 4.8).abs() < 1e-5);
        assert!((equip_toast_pulse_rate_for("shotgun") - 5.1).abs() < 1e-5);
        assert!((equip_toast_pulse_rate_for("lmg") - 5.4).abs() < 1e-5);
        assert!((equip_toast_pulse_rate_for("smg") - 7.8).abs() < 1e-5);
    }

    #[test]
    fn equip_toast_pulse_alpha_for_delegates_at_baseline_and_guards() {
        let timers = [
            0.0f32,
            -0.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            0.1,
            0.5,
            1.8,
            3.6,
        ];
        let durations = [EQUIP_TOAST_S, EQUIP_TOAST_FADE_S, 0.0, -1.0];
        let samples = [0.0f32, -0.1, f32::NAN, f32::INFINITY, 0.07, 0.5];
        for id in ["rifle", "", "railgun"] {
            for timer in timers {
                for duration in durations {
                    for t in samples {
                        let got = equip_toast_pulse_alpha_for(timer, duration, t, id);
                        let want = equip_toast_pulse_alpha(timer, duration, t);
                        assert_eq!(
                            got.to_bits(),
                            want.to_bits(),
                            "id={id} timer={timer} duration={duration} t={t} got={got} want={want}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn equip_toast_pulse_alpha_for_pulses_at_per_weapon_rate() {
        let pulse_min = EQUIP_TOAST_PULSE_MIN;
        let duration = EQUIP_TOAST_S;
        let timer = duration;
        let midpoint_factor = pulse_min + (1.0 - pulse_min) * 0.5;
        assert!((midpoint_factor - 0.89).abs() < 1e-6);
        for id in ["sniper", "shotgun", "lmg", "smg"] {
            let rate = equip_toast_pulse_rate_for(id);
            let crest_t = std::f32::consts::FRAC_PI_2 / rate;
            let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;

            let crest = equip_toast_pulse_alpha_for(timer, duration, crest_t, id);
            assert!((crest - 1.0).abs() < 1e-5, "id={id} crest={crest}");

            let trough = equip_toast_pulse_alpha_for(timer, duration, trough_t, id);
            assert!((trough - pulse_min).abs() < 1e-5, "id={id} trough={trough}");

            let mid = equip_toast_pulse_alpha_for(timer, duration, 0.0, id);
            assert!((mid - midpoint_factor).abs() < 1e-5, "id={id} mid={mid}");
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let a = equip_toast_pulse_alpha_for(timer, duration, bad, id);
                assert!((a - midpoint_factor).abs() < 1e-5, "id={id} t={bad} a={a}");
            }

            let period = std::f32::consts::TAU / rate;
            for t in [0.07f32, 0.5] {
                let a = equip_toast_pulse_alpha_for(timer, duration, t, id);
                let b = equip_toast_pulse_alpha_for(timer, duration, t + period, id);
                assert!(
                    (a - b).abs() < 1e-4,
                    "id={id} t={t} a={a} b={b} period={period}"
                );
            }

            let tail_timer = 0.2;
            let envelope = equip_toast_alpha(tail_timer, duration);
            let tail_crest = equip_toast_pulse_alpha_for(tail_timer, duration, crest_t, id);
            assert!(
                (tail_crest - envelope).abs() < 1e-5,
                "id={id} tail_crest={tail_crest} envelope={envelope}"
            );

            for bad_timer in [0.0f32, -0.1, f32::NAN] {
                for t in [0.0f32, 0.3, crest_t] {
                    assert_eq!(
                        equip_toast_pulse_alpha_for(bad_timer, duration, t, id),
                        0.0,
                        "id={id} timer={bad_timer} t={t}"
                    );
                }
            }

            for i in 0..100 {
                let t = i as f32 * 3.0 / 99.0;
                let a = equip_toast_pulse_alpha_for(timer, duration, t, id);
                assert!(a.is_finite(), "id={id} t={t} a={a}");
                assert!(
                    (pulse_min - 1e-5..=1.0 + 1e-5).contains(&a),
                    "id={id} t={t} a={a}"
                );
                assert_eq!(
                    a.to_bits(),
                    equip_toast_pulse_alpha_for(timer, duration, t, id).to_bits(),
                    "id={id} t={t}"
                );
            }
        }

        // At the SMG crest the SMG is at full envelope while the rifle, on the
        // baseline 6.0 rad/s rate, has already dipped below its crest.
        let smg_crest_t = std::f32::consts::FRAC_PI_2 / equip_toast_pulse_rate_for("smg");
        let smg_alpha = equip_toast_pulse_alpha_for(timer, duration, smg_crest_t, "smg");
        assert!((smg_alpha - 1.0).abs() < 1e-5, "smg_alpha={smg_alpha}");
        let rifle_alpha = equip_toast_pulse_alpha_for(timer, duration, smg_crest_t, "rifle");
        assert!(
            rifle_alpha < 1.0 - 1e-4 && rifle_alpha > 0.97,
            "rifle_alpha={rifle_alpha}"
        );
    }

    #[test]
    fn equip_toast_line_formats_upper_cased_name() {
        assert_eq!(equip_toast_line("rifle"), "EQUIPPED  RIFLE");
        assert_eq!(equip_toast_line("Ripper SMG"), "EQUIPPED  RIPPER SMG");
        assert_eq!(equip_toast_line(""), "EQUIPPED  ");
    }

    #[test]
    fn equip_toast_stats_line_formats_mag_and_total_damage() {
        let gun = |name: &str, id: &str, damage: f32, pellets: u32, mag_size: u32| {
            shared::data::WeaponDef {
                id: id.to_string(),
                name: name.to_string(),
                damage,
                headshot_mult: 2.0,
                fire_interval_s: 0.12,
                mag_size,
                reload_s: 1.6,
                range_m: 200.0,
                pellets,
                automatic: true,
            }
        };

        // Total damage = damage * pellets (2 pellets x 12.5 = 25).
        assert_eq!(
            equip_toast_stats_line(&gun("Test Gun", "test", 12.5, 2, 24)),
            "EQUIPPED  TEST GUN  (24 MAG, 25 DMG, AUTO, 1.6S RELOAD, 2.0X HEAD)"
        );
        assert_eq!(
            equip_toast_stats_line(&gun("Rifle", "rifle", 25.0, 1, 30)),
            "EQUIPPED  RIFLE  (30 MAG, 25 DMG, AUTO, 1.6S RELOAD, 2.0X HEAD)"
        );
        // Surrounding whitespace in the name is trimmed before upper-casing.
        let sniper = equip_toast_stats_line(&gun("  Sniper  ", "sniper", 80.0, 1, 5));
        assert_eq!(
            sniper,
            "EQUIPPED  SNIPER  (5 MAG, 80 DMG, AUTO, 1.6S RELOAD, 2.0X HEAD)"
        );
        assert!(sniper.starts_with("EQUIPPED  SNIPER  ("));
        // Blank names fall back to the trimmed, upper-cased weapon id.
        assert_eq!(
            equip_toast_stats_line(&gun("   ", "smg", 10.0, 1, 30)),
            "EQUIPPED  SMG  (30 MAG, 10 DMG, AUTO, 1.6S RELOAD, 2.0X HEAD)"
        );
        // Rounds to nearest integer like the pickup prompt (`{dmg:.0}`).
        assert_eq!(
            equip_toast_stats_line(&gun("Rifle", "rifle", 7.6, 1, 30)),
            "EQUIPPED  RIFLE  (30 MAG, 8 DMG, AUTO, 1.6S RELOAD, 2.0X HEAD)"
        );
        // Pellets below 1 are treated as 1.
        assert_eq!(
            equip_toast_stats_line(&gun("Rifle", "rifle", 10.0, 0, 30)),
            "EQUIPPED  RIFLE  (30 MAG, 10 DMG, AUTO, 1.6S RELOAD, 2.0X HEAD)"
        );
        // Non-positive and non-finite damage collapse to 0.
        for bad in [-5.0, 0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let line = equip_toast_stats_line(&gun("Rifle", "rifle", bad, 1, 30));
            assert_eq!(
                line, "EQUIPPED  RIFLE  (30 MAG, 0 DMG, AUTO, 1.6S RELOAD, 2.0X HEAD)",
                "damage={bad}"
            );
        }
        // Overflowing product collapses to 0 and never leaks inf/NaN.
        let overflow = equip_toast_stats_line(&gun("Rifle", "rifle", f32::MAX, 2, 30));
        assert_eq!(
            overflow,
            "EQUIPPED  RIFLE  (30 MAG, 0 DMG, AUTO, 1.6S RELOAD, 2.0X HEAD)"
        );
        assert!(!overflow.contains("inf") && !overflow.contains("NaN"));

        // Always single-line ASCII and deterministic.
        let line = equip_toast_stats_line(&gun("Test Gun", "test", 12.5, 2, 24));
        assert!(line.is_ascii());
        assert!(!line.contains('\n') && !line.contains('\r'));
        assert_eq!(
            line,
            equip_toast_stats_line(&gun("Test Gun", "test", 12.5, 2, 24))
        );
    }

    #[test]
    fn equip_toast_stats_line_matches_catalog_weapons() {
        for w in crate::game::weapon_catalog() {
            let line = equip_toast_stats_line(&w);
            let name = w.name.trim();
            let fallback = w.id.trim();
            let label = if name.is_empty() { fallback } else { name };
            let prefix = format!("{}  (", equip_toast_line(label));
            assert!(
                line.starts_with(&prefix),
                "id={} line={line:?} prefix={prefix:?}",
                w.id
            );
            assert!(
                line.contains(&format!("{} MAG, ", w.mag_size)),
                "id={} line={line:?}",
                w.id
            );
            assert!(
                line.contains(&format!(" DMG, {}", equip_toast_mode_label(w.automatic))),
                "id={} line={line:?}",
                w.id
            );
            assert!(line.ends_with("X HEAD)"), "id={} line={line:?}", w.id);
            let tail = format!(
                ", {}, {:.1}S RELOAD, {:.1}X HEAD)",
                equip_toast_mode_label(w.automatic),
                equip_toast_reload_s(w.reload_s),
                equip_toast_headshot_mult(w.headshot_mult)
            );
            assert!(
                line.ends_with(&tail),
                "id={} line={line:?} tail={tail:?}",
                w.id
            );
            assert!(
                !line.contains("inf") && !line.contains("NaN"),
                "id={} line={line:?}",
                w.id
            );
            assert!(line.is_ascii(), "id={} line={line:?}", w.id);
            assert!(
                !line.contains('\n') && !line.contains('\r'),
                "id={} line={line:?}",
                w.id
            );
            assert_eq!(line, equip_toast_stats_line(&w), "id={}", w.id);
        }
        // equip_toast_line semantics are unchanged.
        assert_eq!(equip_toast_line("rifle"), "EQUIPPED  RIFLE");
    }

    #[test]
    fn equip_toast_mode_and_reload_helpers() {
        assert_eq!(equip_toast_mode_label(true), "AUTO");
        assert_eq!(equip_toast_mode_label(false), "SEMI");
        for b in [true, false] {
            assert!(
                equip_toast_mode_label(b).eq_ignore_ascii_case(crate::game::fire_mode_label(b)),
                "mode mismatch for automatic={b}"
            );
        }
        assert_eq!(equip_toast_reload_s(1.6), 1.6);
        assert_eq!(equip_toast_reload_s(2.8), 2.8);
        assert_eq!(equip_toast_reload_s(0.0), 0.0);
        assert_eq!(equip_toast_reload_s(-0.0), 0.0);
        assert_eq!(equip_toast_reload_s(-2.0), 0.0);
        assert_eq!(equip_toast_reload_s(f32::NAN), 0.0);
        assert_eq!(equip_toast_reload_s(f32::INFINITY), 0.0);
        assert_eq!(equip_toast_reload_s(f32::NEG_INFINITY), 0.0);
        // Bit-for-bit parity with the floor-loot pickup prompt's sanitiser.
        for v in [
            0.0f32,
            0.75,
            1.6,
            2.8,
            -1.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(
                equip_toast_reload_s(v).to_bits(),
                crate::game::pickup_prompt_reload_s(v).to_bits(),
                "reload parity for {v}"
            );
        }
        // Deterministic.
        assert_eq!(equip_toast_mode_label(true), equip_toast_mode_label(true));
        assert_eq!(equip_toast_mode_label(false), equip_toast_mode_label(false));
        assert_eq!(equip_toast_reload_s(1.6), equip_toast_reload_s(1.6));
        assert_eq!(
            equip_toast_reload_s(f32::NAN).to_bits(),
            equip_toast_reload_s(f32::NAN).to_bits()
        );
    }

    #[test]
    fn equip_toast_stats_line_includes_mode_and_reload() {
        let gun = |name: &str,
                   id: &str,
                   damage: f32,
                   pellets: u32,
                   mag_size: u32,
                   reload_s: f32,
                   automatic: bool| {
            shared::data::WeaponDef {
                id: id.to_string(),
                name: name.to_string(),
                damage,
                headshot_mult: 2.0,
                fire_interval_s: 0.12,
                mag_size,
                reload_s,
                range_m: 200.0,
                pellets,
                automatic,
            }
        };
        // Semi-auto weapon shows SEMI and its reload time.
        let scattergun = gun("Scattergun", "shotgun", 9.0, 8, 6, 2.2, false);
        assert_eq!(
            equip_toast_stats_line(&scattergun),
            "EQUIPPED  SCATTERGUN  (6 MAG, 72 DMG, SEMI, 2.2S RELOAD, 2.0X HEAD)"
        );
        // Automatic weapon shows AUTO and its reload time.
        let rifle = gun("Rifle", "rifle", 25.0, 1, 30, 1.6, true);
        assert_eq!(
            equip_toast_stats_line(&rifle),
            "EQUIPPED  RIFLE  (30 MAG, 25 DMG, AUTO, 1.6S RELOAD, 2.0X HEAD)"
        );
        // Reload rounds to one decimal place.
        let low = equip_toast_stats_line(&gun("Low", "low", 10.0, 1, 10, 0.34, true));
        assert!(
            low.contains("0.3S RELOAD, 2.0X HEAD)"),
            "unexpected rounding {low:?}"
        );
        let high = equip_toast_stats_line(&gun("High", "high", 10.0, 1, 10, 2.26, false));
        assert!(
            high.contains("2.3S RELOAD, 2.0X HEAD)"),
            "unexpected rounding {high:?}"
        );
        // Bad reload values render as 0.0S RELOAD and never NaN/inf.
        for (id, reload_s) in [
            ("badzero", 0.0f32),
            ("badnegzero", -0.0),
            ("badneg", -2.0),
            ("badnan", f32::NAN),
            ("badinf", f32::INFINITY),
            ("badninf", f32::NEG_INFINITY),
        ] {
            let def = gun("Bad", id, 10.0, 1, 12, reload_s, true);
            let line = equip_toast_stats_line(&def);
            assert!(
                line.ends_with(", AUTO, 0.0S RELOAD, 2.0X HEAD)"),
                "bad reload for {id}: {line:?}"
            );
            assert!(
                !line.contains("NaN") && !line.contains("inf"),
                "leaked non-finite reload for {id}: {line:?}"
            );
            assert_eq!(line, equip_toast_stats_line(&def));
            assert!(!line.contains('\n') && !line.contains('\r'));
            assert!(line.is_ascii(), "non-ascii line {line:?}");
        }
    }

    #[test]
    fn equip_toast_headshot_matches_pickup_prompt() {
        let samples = [
            0.5f32,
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
        ];
        for v in samples {
            assert_eq!(
                equip_toast_headshot_mult(v).to_bits(),
                crate::game::pickup_prompt_headshot_mult(v).to_bits(),
                "headshot parity for {v}"
            );
            assert!(equip_toast_headshot_mult(v).is_finite());
        }
        let gun = |name: &str, id: &str, damage: f32, headshot_mult: f32| shared::data::WeaponDef {
            id: id.to_string(),
            name: name.to_string(),
            damage,
            headshot_mult,
            fire_interval_s: 0.12,
            mag_size: 30,
            reload_s: 1.6,
            range_m: 200.0,
            pellets: 1,
            automatic: true,
        };
        let smg = equip_toast_stats_line(&gun("Smg", "smg", 15.0, 1.8));
        assert!(smg.ends_with(", 1.8X HEAD)"), "unexpected line {smg:?}");
        let nan = equip_toast_stats_line(&gun("Smg", "smg", 15.0, f32::NAN));
        assert!(nan.ends_with(", 1.0X HEAD)"), "unexpected line {nan:?}");
        for w in crate::game::weapon_catalog() {
            let line = equip_toast_stats_line(&w);
            let tail = format!(", {:.1}X HEAD)", equip_toast_headshot_mult(w.headshot_mult));
            assert!(
                line.ends_with(&tail),
                "missing headshot tail {tail:?} for {}: {line:?}",
                w.id
            );
        }
    }

    #[test]
    fn equip_toast_color_matches_weapon_tracer_tint_and_alpha_guards() {
        let mut ids: Vec<String> = crate::game::weapon_catalog()
            .into_iter()
            .map(|w| w.id)
            .collect();
        for id in ["rifle", "shotgun", "sniper", "smg", "lmg"] {
            ids.push(id.to_string());
        }
        for id in &ids {
            let c = equip_toast_color(id, 0.75).to_srgba();
            let base = crate::game::tracer_tint(id).base;
            assert!((c.red - base[0]).abs() < 1e-5, "id={id} red={}", c.red);
            assert!(
                (c.green - base[1]).abs() < 1e-5,
                "id={id} green={}",
                c.green
            );
            assert!((c.blue - base[2]).abs() < 1e-5, "id={id} blue={}", c.blue);
            assert!((c.alpha - 0.75).abs() < 1e-5, "id={id} alpha={}", c.alpha);
            for ch in [c.red, c.green, c.blue, c.alpha] {
                assert!(ch.is_finite(), "id={id} non-finite channel {ch}");
            }
        }
        // Unknown/empty ids fall back to the rifle amber tint.
        for id in ["", "plasma-launcher"] {
            let c = equip_toast_color(id, 0.75).to_srgba();
            let base = crate::game::tracer_tint("rifle").base;
            assert!((base[0] - 1.0).abs() < 1e-5, "rifle base red={}", base[0]);
            assert!(
                (base[1] - 0.85).abs() < 1e-5,
                "rifle base green={}",
                base[1]
            );
            assert!((base[2] - 0.40).abs() < 1e-5, "rifle base blue={}", base[2]);
            assert!((c.red - base[0]).abs() < 1e-5, "id={id} red={}", c.red);
            assert!(
                (c.green - base[1]).abs() < 1e-5,
                "id={id} green={}",
                c.green
            );
            assert!((c.blue - base[2]).abs() < 1e-5, "id={id} blue={}", c.blue);
            assert!((c.alpha - 0.75).abs() < 1e-5, "id={id} alpha={}", c.alpha);
        }
        // Alpha guards: non-finite collapses to 0, finite clamps to 0..=1.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5] {
            let c = equip_toast_color("rifle", bad).to_srgba();
            assert_eq!(c.alpha, 0.0, "alpha={bad}");
            assert!(c.red.is_finite() && c.green.is_finite() && c.blue.is_finite());
        }
        assert_eq!(equip_toast_color("rifle", 2.0).to_srgba().alpha, 1.0);
        assert_eq!(equip_toast_color("rifle", 0.0).to_srgba().alpha, 0.0);
        assert_eq!(equip_toast_color("rifle", 1.0).to_srgba().alpha, 1.0);
        // Hue sanity: sniper pale cyan, smg yellow, lmg/shotgun/rifle warm.
        let sniper = equip_toast_color("sniper", 1.0).to_srgba();
        assert!(
            sniper.blue > sniper.red,
            "sniper blue={} red={}",
            sniper.blue,
            sniper.red
        );
        let smg = equip_toast_color("smg", 1.0).to_srgba();
        assert!(
            (smg.red - smg.green).abs() < 1e-5,
            "smg red={} green={}",
            smg.red,
            smg.green
        );
        assert!(smg.blue < smg.red, "smg blue={} red={}", smg.blue, smg.red);
        for id in ["lmg", "shotgun", "rifle"] {
            let c = equip_toast_color(id, 1.0).to_srgba();
            assert!(c.red > c.blue, "id={id} red={} blue={}", c.red, c.blue);
        }
        // Distinct weapons have distinct tints.
        assert_ne!(
            equip_toast_color("sniper", 1.0),
            equip_toast_color("smg", 1.0)
        );
        // Deterministic.
        assert_eq!(
            equip_toast_color("shotgun", 0.4),
            equip_toast_color("shotgun", 0.4)
        );
    }

    #[test]
    fn equip_toast_tint_at_breathes_and_guards() {
        let pull = EQUIP_TOAST_TINT_CREST_PULL;
        assert!((pull - 0.35).abs() < 1e-6, "pull={pull}");
        assert!(pull > 0.0 && pull < 1.0, "pull={pull}");
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"] {
            let base = crate::game::tracer_tint(id).base;
            let rate = equip_toast_pulse_rate_for(id);
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(equip_toast_tint_at(id, bad), base, "id={id} t={bad}");
            }
            // t = 0 -> half-way up the breath: s = 0.5.
            let zero = equip_toast_tint_at(id, 0.0);
            let crest_t = std::f32::consts::FRAC_PI_2 / rate;
            let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
            let mid_t = std::f32::consts::PI / rate;
            let crest = equip_toast_tint_at(id, crest_t);
            let trough = equip_toast_tint_at(id, trough_t);
            let mid = equip_toast_tint_at(id, mid_t);
            for c in 0..3 {
                let expected_zero = base[c] + (1.0 - base[c]) * 0.35 * 0.5;
                let expected_crest = base[c] + (1.0 - base[c]) * 0.35;
                assert!(
                    (zero[c] - expected_zero).abs() < 1e-5,
                    "id={id} c={c} zero={} expected={expected_zero}",
                    zero[c]
                );
                assert!(
                    (crest[c] - expected_crest).abs() < 1e-5,
                    "id={id} c={c} crest={} expected={expected_crest}",
                    crest[c]
                );
                assert!(
                    (trough[c] - base[c]).abs() < 1e-5,
                    "id={id} c={c} trough={} base={}",
                    trough[c],
                    base[c]
                );
                assert!(
                    (mid[c] - expected_zero).abs() < 1e-5,
                    "id={id} c={c} mid={} expected={expected_zero}",
                    mid[c]
                );
            }
            // Periodicity.
            for t in [0.05f32, 0.2] {
                let a = equip_toast_tint_at(id, t);
                let b = equip_toast_tint_at(id, t + std::f32::consts::TAU / rate);
                for c in 0..3 {
                    assert!(
                        (b[c] - a[c]).abs() < 1e-4,
                        "id={id} t={t} c={c} a={} b={}",
                        a[c],
                        b[c]
                    );
                }
            }
            // 100-sample sweep across one full period: bounded, finite,
            // deterministic.
            let period = std::f32::consts::TAU / rate;
            for i in 0..=100 {
                let t = period * (i as f32 / 100.0);
                let a = equip_toast_tint_at(id, t);
                let b = equip_toast_tint_at(id, t);
                assert_eq!(a, b, "id={id} t={t} non-deterministic");
                for c in 0..3 {
                    assert!(a[c].is_finite(), "id={id} t={t} c={c} non-finite");
                    assert!(
                        a[c] >= base[c] - 1e-5 && a[c] <= 1.0 + 1e-5,
                        "id={id} t={t} c={c} val={} base={}",
                        a[c],
                        base[c]
                    );
                    assert!(
                        (0.0..=1.0).contains(&a[c]),
                        "id={id} t={t} c={c} val={}",
                        a[c]
                    );
                }
            }
        }
        // Distinct weapons stay distinct at the crest.
        let sniper_crest_t = std::f32::consts::FRAC_PI_2 / equip_toast_pulse_rate_for("sniper");
        let smg_crest_t = std::f32::consts::FRAC_PI_2 / equip_toast_pulse_rate_for("smg");
        let sniper_crest = equip_toast_tint_at("sniper", sniper_crest_t);
        let smg_crest = equip_toast_tint_at("smg", smg_crest_t);
        let max_diff = (0..3)
            .map(|c| (sniper_crest[c] - smg_crest[c]).abs())
            .fold(0.0f32, f32::max);
        assert!(max_diff > 0.05, "sniper/smg crest too close: {max_diff}");
    }

    #[test]
    fn equip_toast_color_at_composes_tint_and_alpha_guards() {
        let pull = EQUIP_TOAST_TINT_CREST_PULL;
        for id in ["sniper", "rifle", "smg", ""] {
            let base = crate::game::tracer_tint(id).base;
            let rate = equip_toast_pulse_rate_for(id);
            let crest_t = std::f32::consts::FRAC_PI_2 / rate;
            let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
            for alpha in [0.0f32, 0.5, 1.0, 2.0, -1.0, f32::NAN, f32::INFINITY] {
                for t in [0.0f32, crest_t, trough_t, f32::NAN, f32::INFINITY] {
                    let c = equip_toast_color_at(id, alpha, t).to_srgba();
                    let expected_tint = equip_toast_tint_at(id, t);
                    let expected_alpha = equip_toast_color(id, alpha).to_srgba().alpha;
                    let rgb = [c.red, c.green, c.blue];
                    for ch in 0..3 {
                        assert!(
                            (rgb[ch] - expected_tint[ch]).abs() < 1e-5,
                            "id={id} alpha={alpha} t={t} ch={ch} got={} want={}",
                            rgb[ch],
                            expected_tint[ch]
                        );
                    }
                    assert!(
                        (c.alpha - expected_alpha).abs() < 1e-6,
                        "id={id} alpha={alpha} t={t} got={} want={expected_alpha}",
                        c.alpha
                    );
                    if !alpha.is_finite() || alpha < 0.0 {
                        assert_eq!(c.alpha, 0.0, "id={id} alpha={alpha} t={t}");
                    }
                    if alpha == 2.0 {
                        assert_eq!(c.alpha, 1.0, "id={id} t={t}");
                    }
                    for ch in [c.red, c.green, c.blue, c.alpha] {
                        assert!(ch.is_finite(), "id={id} alpha={alpha} t={t} ch={ch}");
                        assert!(
                            (0.0..=1.0).contains(&ch),
                            "id={id} alpha={alpha} t={t} ch={ch} val={ch}"
                        );
                    }
                    if alpha == 1.0 && t == crest_t {
                        let want = [
                            base[0] + (1.0 - base[0]) * pull,
                            base[1] + (1.0 - base[1]) * pull,
                            base[2] + (1.0 - base[2]) * pull,
                        ];
                        for ch in 0..3 {
                            assert!(
                                (rgb[ch] - want[ch]).abs() < 1e-5,
                                "id={id} crest ch={ch} got={} want={}",
                                rgb[ch],
                                want[ch]
                            );
                        }
                    }
                    let again = equip_toast_color_at(id, alpha, t).to_srgba();
                    assert_eq!(
                        (c.red, c.green, c.blue, c.alpha),
                        (again.red, again.green, again.blue, again.alpha),
                        "id={id} alpha={alpha} t={t} non-deterministic"
                    );
                }
            }
        }
    }

    #[test]
    fn equip_toast_color_fades_with_equip_toast_alpha() {
        for timer in [
            2.0f32,
            EQUIP_TOAST_FADE_S,
            EQUIP_TOAST_FADE_S * 0.5,
            0.0,
            -1.0,
            f32::NAN,
        ] {
            let alpha = equip_toast_alpha(timer, EQUIP_TOAST_S);
            let c = equip_toast_color("rifle", alpha).to_srgba();
            let base = crate::game::tracer_tint("rifle").base;
            assert!(c.red.is_finite() && c.green.is_finite() && c.blue.is_finite());
            assert!(
                (c.red - base[0]).abs() < 1e-5,
                "timer={timer} red={}",
                c.red
            );
            assert!(
                (c.green - base[1]).abs() < 1e-5,
                "timer={timer} green={}",
                c.green
            );
            assert!(
                (c.blue - base[2]).abs() < 1e-5,
                "timer={timer} blue={}",
                c.blue
            );
            assert!(
                (c.alpha - alpha).abs() < 1e-5,
                "timer={timer} alpha={}",
                c.alpha
            );
            if timer <= 0.0 || timer.is_nan() {
                assert_eq!(c.alpha, 0.0, "timer={timer}");
            }
        }
    }

    #[test]
    fn equip_toast_font_size_pops_and_decays() {
        let base = EQUIP_TOAST_BASE_FONT_PX;
        let amp = EQUIP_TOAST_POP_SCALE_AMP;
        let pop_s = EQUIP_TOAST_POP_S;
        let duration = EQUIP_TOAST_S;

        // Constants are sane: finite, positive, within their windows.
        assert!(base.is_finite() && base > 0.0);
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0);
        assert!(pop_s.is_finite() && pop_s > 0.0 && pop_s < duration);

        // Invalid timer inputs return the base size exactly.
        for timer in [0.0f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                equip_toast_font_size(timer, duration),
                base,
                "timer={timer}"
            );
        }
        // Invalid duration inputs return the base size exactly.
        for bad in [0.0f32, -0.1, f32::NAN, f32::INFINITY] {
            assert_eq!(equip_toast_font_size(0.5, bad), base, "duration={bad}");
        }
        assert_eq!(equip_toast_font_size(f32::NAN, f32::NAN), base);

        // Arm: peak 20 * 1.2 = 24.0 px.
        let peak = equip_toast_font_size(duration, duration);
        assert!((peak - 24.0).abs() < 1e-4, "arm peak={peak}");
        assert!((peak - base * 1.2).abs() < 1e-4);

        // Halfway through the pop window (elapsed 0.125): factor 1.1 -> 22.0.
        let half = equip_toast_font_size(duration - 0.125, duration);
        assert!((half - 22.0).abs() < 1e-4, "half={half}");
        assert!((half - base * 1.1).abs() < 1e-4);

        // End of the pop window (elapsed 0.25) and later (elapsed 1.0): base.
        let done = equip_toast_font_size(duration - 0.25, duration);
        assert!((done - base).abs() < 1e-4, "done={done}");
        let later = equip_toast_font_size(duration - 1.0, duration);
        assert!((later - base).abs() < 1e-4, "later={later}");

        // timer > duration clamps elapsed to 0 -> peak.
        let over = equip_toast_font_size(3.0, duration);
        assert!((over - 24.0).abs() < 1e-4, "over={over}");

        // Sweep: finite, bounded, non-increasing with elapsed, deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let elapsed = i as f32 * 0.025;
            let timer = duration - elapsed;
            let a = equip_toast_font_size(timer, duration);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (base - 1e-5..=base * (1.0 + amp) + 1e-5).contains(&a),
                "i={i} a={a}"
            );
            assert!(a <= prev + 1e-6, "i={i} prev={prev} a={a}");
            prev = a;
            assert_eq!(
                a.to_bits(),
                equip_toast_font_size(timer, duration).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn equip_toast_font_size_matches_spawn_base() {
        let base = EQUIP_TOAST_BASE_FONT_PX;
        let amp = EQUIP_TOAST_POP_SCALE_AMP;
        let pop_s = EQUIP_TOAST_POP_S;
        let duration = EQUIP_TOAST_S;

        assert_eq!(base, 20.0);
        assert_eq!(pop_s, 0.25);
        assert_eq!(equip_toast_font_size(0.0, duration), base);
        assert_eq!(equip_toast_font_size(f32::NAN, duration), base);

        let at_start = equip_toast_font_size(duration, duration);
        let mid = equip_toast_font_size(duration - 0.125, duration);
        let end = equip_toast_font_size(duration - 0.25, duration);
        assert!(
            at_start > mid && mid > end,
            "at_start={at_start} mid={mid} end={end}"
        );
        assert!((at_start - 24.0).abs() < 1e-4, "peak={at_start}");
        assert!(
            (base..=base * (1.0 + amp) + 1e-4).contains(&at_start),
            "peak={at_start}"
        );
    }

    #[test]
    fn equip_toast_slide_px_slides_up_and_guards() {
        let slide = EQUIP_TOAST_SLIDE_PX;
        let total = EQUIP_TOAST_S;
        let pop = EQUIP_TOAST_POP_S;
        assert!((slide - 12.0).abs() < 1e-6, "slide={slide}");
        assert!((total - 1.8).abs() < 1e-6, "total={total}");
        assert!((pop - 0.25).abs() < 1e-6, "pop={pop}");

        // Arm: full slide below rest.
        let arm = equip_toast_slide_px(total, total);
        assert!((arm - slide).abs() < 1e-5, "arm={arm}");
        // Halfway through the pop window: half the slide.
        let half = equip_toast_slide_px(total - pop * 0.5, total);
        assert!((half - slide * 0.5).abs() < 1e-5, "half={half}");
        // End of the pop window: settled at rest.
        let done = equip_toast_slide_px(total - pop, total);
        assert!(done.abs() < 1e-5, "done={done}");

        // Settled, expired, negative and non-finite timers return 0.0.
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
            let got = equip_toast_slide_px(timer, total);
            assert!(got.abs() < 1e-6, "timer={timer} got={got}");
        }
        // Timers longer than the duration clamp at the full offset.
        let over = equip_toast_slide_px(total + 1.0, total);
        assert!((over - slide).abs() < 1e-5, "over={over}");
        // Bad durations return 0.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
            let got = equip_toast_slide_px(0.5, bad);
            assert!(got.abs() < 1e-6, "duration={bad} got={got}");
        }

        // Ascending sweep toward arm: finite, bounded, deterministic and
        // non-decreasing as timer grows.
        let mut prev = 0.0f32;
        for i in 0..=100 {
            let timer = total * i as f32 / 100.0;
            let a = equip_toast_slide_px(timer, total);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (0.0..=slide + 1e-5).contains(&a),
                "i={i} timer={timer} a={a}"
            );
            assert!(prev <= a + 1e-6, "i={i} prev={prev} a={a}");
            prev = a;
            assert_eq!(
                a.to_bits(),
                equip_toast_slide_px(timer, total).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn equip_toast_slide_px_syncs_with_pop_window() {
        let slide = EQUIP_TOAST_SLIDE_PX;
        let pop = EQUIP_TOAST_POP_S;
        let total = EQUIP_TOAST_S;
        let base = EQUIP_TOAST_BASE_FONT_PX;
        let amp = EQUIP_TOAST_POP_SCALE_AMP;

        for f in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let timer = total - pop * f;
            let got = equip_toast_slide_px(timer, total);
            let want = slide * (1.0 - f);
            assert!(
                (got - want).abs() < 1e-5,
                "f={f} timer={timer} got={got} want={want}"
            );
            assert_eq!(
                got.to_bits(),
                equip_toast_slide_px(timer, total).to_bits(),
                "f={f}"
            );
        }

        // f = 0.0: arm time, font pop at peak and slide at full offset.
        let arm_timer = total;
        let arm_font = equip_toast_font_size(arm_timer, total);
        let arm_slide = equip_toast_slide_px(arm_timer, total);
        assert!(
            (arm_font - base * (1.0 + amp)).abs() < 1e-4,
            "arm_font={arm_font}"
        );
        assert!((arm_slide - slide).abs() < 1e-5, "arm_slide={arm_slide}");

        // f = 1.0: end of the pop window, font at base and slide settled.
        let end_timer = total - pop;
        let end_font = equip_toast_font_size(end_timer, total);
        let end_slide = equip_toast_slide_px(end_timer, total);
        assert!((end_font - base).abs() < 1e-5, "end_font={end_font}");
        assert!(end_slide.abs() < 1e-5, "end_slide={end_slide}");

        // f = 0.5: midpoint of both animations.
        let mid_timer = total - pop * 0.5;
        let mid_slide = equip_toast_slide_px(mid_timer, total);
        let mid_font = equip_toast_font_size(mid_timer, total);
        assert!((mid_slide - 6.0).abs() < 1e-5, "mid_slide={mid_slide}");
        assert!((mid_font - 22.0).abs() < 1e-4, "mid_font={mid_font}");
    }

    #[test]
    fn equip_toast_exit_px_drifts_up_and_guards() {
        let exit = EQUIP_TOAST_EXIT_PX;
        let fade = EQUIP_TOAST_FADE_S;
        let ttl = EQUIP_TOAST_S;
        assert!((exit - 6.0).abs() < 1e-6, "exit={exit}");
        assert!((fade - 0.5).abs() < 1e-6, "fade={fade}");
        assert!((ttl - 1.8).abs() < 1e-6, "ttl={ttl}");
        assert!(exit > 0.0 && exit <= 12.0, "exit={exit}");
        assert!(fade > 0.0 && fade < ttl, "fade={fade} ttl={ttl}");

        // Non-finite timers never drift.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(equip_toast_exit_px(bad), 0.0, "timer={bad}");
        }
        // Rest while alive and right at the start of the fade tail.
        for timer in [ttl, 1.0, fade + 0.3, fade] {
            let got = equip_toast_exit_px(timer);
            assert!(got.abs() < 1e-6, "timer={timer} got={got}");
        }
        // Expiry and negative timers clamp at the full exit distance.
        let zero = equip_toast_exit_px(0.0);
        assert!((zero - exit).abs() < 1e-5, "zero={zero}");
        let neg = equip_toast_exit_px(-0.4);
        assert!((neg - exit).abs() < 1e-5, "neg={neg}");
        // Linear drift through the fade tail: 75% remaining -> 25% drifted.
        let q3 = equip_toast_exit_px(fade * 0.75);
        assert!((q3 - exit * 0.25).abs() < 1e-5, "q3={q3}");
        let half = equip_toast_exit_px(fade * 0.5);
        assert!((half - exit * 0.5).abs() < 1e-5, "half={half}");
        let q1 = equip_toast_exit_px(fade * 0.25);
        assert!((q1 - exit * 0.75).abs() < 1e-5, "q1={q1}");

        // Ascending sweep toward expiry: finite, bounded, deterministic and
        // non-increasing as timer grows (drift shrinks as timer grows).
        let mut prev = equip_toast_exit_px(0.0);
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let a = equip_toast_exit_px(timer);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (0.0..=exit + 1e-5).contains(&a),
                "i={i} timer={timer} a={a}"
            );
            assert!(prev >= a - 1e-6, "i={i} prev={prev} a={a}");
            prev = a;
            assert_eq!(a.to_bits(), equip_toast_exit_px(timer).to_bits(), "i={i}");
        }
    }

    #[test]
    fn equip_toast_exit_px_composes_with_slide_in() {
        let exit = EQUIP_TOAST_EXIT_PX;
        let ttl = EQUIP_TOAST_S;
        let fade = EQUIP_TOAST_FADE_S;
        let pop = EQUIP_TOAST_POP_S;
        // The slide-in pop window and the fade tail never overlap.
        assert!(ttl - pop > fade, "ttl={ttl} pop={pop} fade={fade}");

        // Arm time: full settle slide below rest, no exit drift yet.
        let arm_slide = equip_toast_slide_px(ttl, ttl);
        let arm_exit = equip_toast_exit_px(ttl);
        let arm_combined = arm_slide - arm_exit;
        assert!(
            (arm_slide - EQUIP_TOAST_SLIDE_PX).abs() < 1e-5,
            "arm_slide={arm_slide}"
        );
        assert!(arm_exit.abs() < 1e-6, "arm_exit={arm_exit}");
        assert!(
            (arm_combined - EQUIP_TOAST_SLIDE_PX).abs() < 1e-5,
            "arm_combined={arm_combined}"
        );

        // Pop end: settled at rest, still no exit drift.
        let end_timer = ttl - pop;
        let end_slide = equip_toast_slide_px(end_timer, ttl);
        let end_exit = equip_toast_exit_px(end_timer);
        let end_combined = end_slide - end_exit;
        assert!(end_slide.abs() < 1e-5, "end_slide={end_slide}");
        assert!(end_exit.abs() < 1e-6, "end_exit={end_exit}");
        assert!(end_combined.abs() < 1e-5, "end_combined={end_combined}");

        // Mid-life and fade start: resting at zero, no drift.
        let mid_slide = equip_toast_slide_px(1.0, ttl);
        let mid_exit = equip_toast_exit_px(1.0);
        assert!(mid_exit.abs() < 1e-6, "mid_exit={mid_exit}");
        assert!(
            (mid_slide - mid_exit).abs() < 1e-6,
            "mid_combined={}",
            mid_slide - mid_exit
        );
        let fade_slide = equip_toast_slide_px(fade, ttl);
        let fade_exit = equip_toast_exit_px(fade);
        assert!(fade_exit.abs() < 1e-6, "fade_exit={fade_exit}");
        assert!(
            (fade_slide - fade_exit).abs() < 1e-6,
            "fade_combined={}",
            fade_slide - fade_exit
        );

        // Mid-fade: no slide left, half the exit drift upward (negative Y).
        let half_timer = fade * 0.5;
        let half_slide = equip_toast_slide_px(half_timer, ttl);
        let half_exit = equip_toast_exit_px(half_timer);
        let half_combined = half_slide - half_exit;
        assert!(half_slide.abs() < 1e-6, "half_slide={half_slide}");
        assert!(
            (half_exit - exit * 0.5).abs() < 1e-5,
            "half_exit={half_exit}"
        );
        assert!(
            (half_combined - -(exit * 0.5)).abs() < 1e-5,
            "half_combined={half_combined}"
        );

        // Expiry: full exit drift upward.
        let zero_slide = equip_toast_slide_px(0.0, ttl);
        let zero_exit = equip_toast_exit_px(0.0);
        let zero_combined = zero_slide - zero_exit;
        assert!((zero_exit - exit).abs() < 1e-5, "zero_exit={zero_exit}");
        assert!(
            (zero_combined - -exit).abs() < 1e-5,
            "zero_combined={zero_combined}"
        );

        // Whole-lifetime sweep: the combined offset is finite, deterministic
        // and reaches the full upward drift at expiry.
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let combined = equip_toast_slide_px(timer, ttl) - equip_toast_exit_px(timer);
            assert!(combined.is_finite(), "i={i} combined={combined}");
            let again = equip_toast_slide_px(timer, ttl) - equip_toast_exit_px(timer);
            assert_eq!(combined.to_bits(), again.to_bits(), "i={i}");
            if i == 0 {
                assert!((combined - -exit).abs() < 1e-5, "combined={combined}");
            }
        }
    }

    #[test]
    fn equip_toast_exit_shrink_scale_recedes_in_fade_and_guards() {
        let frac = EQUIP_TOAST_EXIT_SHRINK_FRAC;
        let fade = EQUIP_TOAST_FADE_S;
        let ttl = EQUIP_TOAST_S;
        assert!((frac - 0.10).abs() < 1e-6, "frac={frac}");
        assert!((fade - 0.5).abs() < 1e-6, "fade={fade}");
        assert!((ttl - 1.8).abs() < 1e-6, "ttl={ttl}");
        assert!(frac > 0.0 && frac < 0.5, "frac={frac}");
        assert!(fade > 0.0 && fade < ttl, "fade={fade} ttl={ttl}");

        // Non-finite timers never shrink.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(equip_toast_exit_shrink_scale(bad), 1.0, "timer={bad}");
        }
        // Full size while alive and right at the start of the fade tail.
        for timer in [ttl, 1.0, fade + 0.2, fade] {
            let got = equip_toast_exit_shrink_scale(timer);
            assert!((got - 1.0).abs() < 1e-6, "timer={timer} got={got}");
        }
        // Expiry and negative timers clamp at the full recede.
        let zero = equip_toast_exit_shrink_scale(0.0);
        assert!((zero - (1.0 - frac)).abs() < 1e-5, "zero={zero}");
        let neg = equip_toast_exit_shrink_scale(-0.3);
        assert!((neg - (1.0 - frac)).abs() < 1e-5, "neg={neg}");
        // Linear recede through the fade tail: 75% remaining -> 25% shrunk.
        let q3 = equip_toast_exit_shrink_scale(fade * 0.75);
        assert!((q3 - (1.0 - frac * 0.25)).abs() < 1e-5, "q3={q3}");
        let half = equip_toast_exit_shrink_scale(fade * 0.5);
        assert!((half - (1.0 - frac * 0.5)).abs() < 1e-5, "half={half}");
        let q1 = equip_toast_exit_shrink_scale(fade * 0.25);
        assert!((q1 - (1.0 - frac * 0.75)).abs() < 1e-5, "q1={q1}");

        // Ascending sweep: finite, bounded, non-decreasing as timer grows and
        // deterministic.
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let a = equip_toast_exit_shrink_scale(timer);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&a),
                "i={i} timer={timer} a={a}"
            );
            if i > 0 {
                let prev = equip_toast_exit_shrink_scale(ttl * (i - 1) as f32 / 100.0);
                assert!(prev <= a + 1e-6, "i={i} prev={prev} a={a}");
            }
            assert_eq!(
                a.to_bits(),
                equip_toast_exit_shrink_scale(timer).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn equip_toast_eased_slide_and_exit_settle_smoothly() {
        let pop = EQUIP_TOAST_POP_S;
        let slide_px = EQUIP_TOAST_SLIDE_PX;
        let fade = EQUIP_TOAST_FADE_S;
        let exit_px = EQUIP_TOAST_EXIT_PX;
        let frac = EQUIP_TOAST_EXIT_SHRINK_FRAC;
        let dur = EQUIP_TOAST_S;
        assert!((pop - 0.25).abs() < 1e-6, "pop={pop}");
        assert!((slide_px - 12.0).abs() < 1e-6, "slide_px={slide_px}");
        assert!((fade - 0.5).abs() < 1e-6, "fade={fade}");
        assert!((exit_px - 6.0).abs() < 1e-6, "exit_px={exit_px}");
        assert!((frac - 0.10).abs() < 1e-6, "frac={frac}");
        assert!((dur - 1.8).abs() < 1e-6, "dur={dur}");

        // Slide guards: non-finite timers/durations and bad durations.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = equip_toast_slide_px_eased(bad, dur);
            assert_eq!(got, 0.0, "timer={bad}");
            let got = equip_toast_slide_px_eased(dur, bad);
            assert_eq!(got, 0.0, "duration={bad}");
        }
        for bad in [0.0f32, -0.1] {
            let got = equip_toast_slide_px_eased(dur, bad);
            assert_eq!(got, 0.0, "duration={bad}");
        }

        // Slide values: full 12 px at arm and over-armed, quadratic ease-out.
        let arm = equip_toast_slide_px_eased(dur, dur);
        assert!((arm - 12.0).abs() < 1e-4, "arm={arm}");
        let over = equip_toast_slide_px_eased(dur + 1.0, dur);
        assert!((over - 12.0).abs() < 1e-4, "over={over}");
        let q1 = equip_toast_slide_px_eased(dur - pop * 0.25, dur);
        assert!(
            (q1 - 12.0 * 0.5625).abs() < 1e-3,
            "q1={q1} want={}",
            12.0 * 0.5625
        );
        let half = equip_toast_slide_px_eased(dur - pop * 0.5, dur);
        assert!((half - 3.0).abs() < 1e-4, "half={half}");
        let q3 = equip_toast_slide_px_eased(dur - pop * 0.75, dur);
        assert!((q3 - 0.75).abs() < 1e-4, "q3={q3}");
        let end = equip_toast_slide_px_eased(dur - pop, dur);
        assert!(end.abs() < 1e-4, "end={end}");
        let past = equip_toast_slide_px_eased(dur - pop * 2.0, dur);
        assert!(past.abs() < 1e-4, "past={past}");

        // Sweep across the pop window: finite, bounded, non-increasing as
        // elapsed grows, never above the legacy linear curve, deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let elapsed = pop * 1.5 * i as f32 / 99.0;
            let timer = dur - elapsed;
            let v = equip_toast_slide_px_eased(timer, dur);
            assert!(v.is_finite(), "i={i} v={v}");
            assert!(
                (-1e-4..=slide_px + 1e-4).contains(&v),
                "i={i} elapsed={elapsed} v={v}"
            );
            assert!(v <= prev + 1e-4, "i={i} prev={prev} v={v}");
            assert!(
                v <= equip_toast_slide_px(timer, dur) + 1e-4,
                "i={i} timer={timer} v={v} legacy={}",
                equip_toast_slide_px(timer, dur)
            );
            prev = v;
            assert_eq!(
                v.to_bits(),
                equip_toast_slide_px_eased(timer, dur).to_bits(),
                "i={i}"
            );
        }

        // Exit/shrink guards: non-finite timer -> exit 0.0, shrink 1.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(equip_toast_exit_px_eased(bad), 0.0, "timer={bad}");
            assert_eq!(equip_toast_exit_shrink_scale_eased(bad), 1.0, "timer={bad}");
        }
        // Hold: no float and no shrink while timer >= fade.
        for timer in [fade, 0.8, 1.2] {
            let exit = equip_toast_exit_px_eased(timer);
            assert!(exit.abs() < 1e-6, "timer={timer} exit={exit}");
            let shrink = equip_toast_exit_shrink_scale_eased(timer);
            assert!((shrink - 1.0).abs() < 1e-6, "timer={timer} shrink={shrink}");
        }
        // Expiry and negative timers clamp at full float and full recede.
        for timer in [0.0f32, -0.2] {
            let exit = equip_toast_exit_px_eased(timer);
            assert!((exit - 6.0).abs() < 1e-6, "timer={timer} exit={exit}");
            let shrink = equip_toast_exit_shrink_scale_eased(timer);
            assert!(
                (shrink - (1.0 - frac)).abs() < 1e-6,
                "timer={timer} shrink={shrink}"
            );
        }
        // Smoothstep quarter points.
        let exit_q3 = equip_toast_exit_px_eased(fade * 0.75);
        assert!((exit_q3 - 0.9375).abs() < 1e-4, "exit_q3={exit_q3}");
        let shrink_q3 = equip_toast_exit_shrink_scale_eased(fade * 0.75);
        assert!((shrink_q3 - 0.984375).abs() < 1e-5, "shrink_q3={shrink_q3}");
        let exit_half = equip_toast_exit_px_eased(fade * 0.5);
        assert!((exit_half - 3.0).abs() < 1e-4, "exit_half={exit_half}");
        let shrink_half = equip_toast_exit_shrink_scale_eased(fade * 0.5);
        assert!(
            (shrink_half - 0.95).abs() < 1e-5,
            "shrink_half={shrink_half}"
        );
        let exit_q1 = equip_toast_exit_px_eased(fade * 0.25);
        assert!((exit_q1 - 5.0625).abs() < 1e-4, "exit_q1={exit_q1}");
        let shrink_q1 = equip_toast_exit_shrink_scale_eased(fade * 0.25);
        assert!((shrink_q1 - 0.915625).abs() < 1e-5, "shrink_q1={shrink_q1}");

        // Sweep across the fade tail: exit non-increasing and shrink
        // non-decreasing as timer grows, labelled bounds and deterministic.
        let mut prev_exit = f32::INFINITY;
        let mut prev_shrink = f32::NEG_INFINITY;
        for i in 0..=100 {
            let timer = fade * i as f32 / 99.0;
            let exit = equip_toast_exit_px_eased(timer);
            let shrink = equip_toast_exit_shrink_scale_eased(timer);
            assert!(exit.is_finite(), "i={i} exit={exit}");
            assert!(shrink.is_finite(), "i={i} shrink={shrink}");
            assert!(
                (-1e-5..=exit_px + 1e-5).contains(&exit),
                "i={i} timer={timer} exit={exit}"
            );
            assert!(
                (1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&shrink),
                "i={i} timer={timer} shrink={shrink}"
            );
            assert!(
                exit <= prev_exit + 1e-6,
                "i={i} prev={prev_exit} exit={exit}"
            );
            assert!(
                shrink >= prev_shrink - 1e-6,
                "i={i} prev={prev_shrink} shrink={shrink}"
            );
            prev_exit = exit;
            prev_shrink = shrink;
            assert_eq!(
                exit.to_bits(),
                equip_toast_exit_px_eased(timer).to_bits(),
                "i={i}"
            );
            assert_eq!(
                shrink.to_bits(),
                equip_toast_exit_shrink_scale_eased(timer).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn equip_toast_eased_slide_and_exit_match_legacy_and_settle_faster() {
        let dur = EQUIP_TOAST_S;
        let pop = EQUIP_TOAST_POP_S;
        let fade = EQUIP_TOAST_FADE_S;

        // Slide endpoints match the legacy linear curve exactly.
        for timer in [dur, dur - pop, dur - pop * 2.0, 0.5, dur + 1.0] {
            let eased = equip_toast_slide_px_eased(timer, dur);
            let legacy = equip_toast_slide_px(timer, dur);
            assert!(
                (eased - legacy).abs() < 1e-4,
                "timer={timer} eased={eased} legacy={legacy}"
            );
        }
        // Interior of the pop window: strictly below legacy, never negative.
        for f in [0.25f32, 0.5, 0.75] {
            let timer = dur - pop * f;
            let eased = equip_toast_slide_px_eased(timer, dur);
            let legacy = equip_toast_slide_px(timer, dur);
            assert!(
                eased <= legacy - 1e-3,
                "f={f} eased={eased} legacy={legacy}"
            );
            assert!(eased >= -1e-4, "f={f} eased={eased}");
        }
        // Exit float and shrink endpoints match the legacy linear curves.
        for timer in [0.0f32, -0.2, fade, 0.8] {
            let eased_exit = equip_toast_exit_px_eased(timer);
            let legacy_exit = equip_toast_exit_px(timer);
            assert!(
                (eased_exit - legacy_exit).abs() < 1e-5,
                "timer={timer} eased={eased_exit} legacy={legacy_exit}"
            );
            let eased_shrink = equip_toast_exit_shrink_scale_eased(timer);
            let legacy_shrink = equip_toast_exit_shrink_scale(timer);
            assert!(
                (eased_shrink - legacy_shrink).abs() < 1e-5,
                "timer={timer} eased={eased_shrink} legacy={legacy_shrink}"
            );
        }
        // Midpoint matches legacy.
        let mid_exit = equip_toast_exit_px_eased(fade * 0.5);
        let mid_exit_legacy = equip_toast_exit_px(fade * 0.5);
        assert!(
            (mid_exit - mid_exit_legacy).abs() < 1e-5,
            "mid_exit={mid_exit} legacy={mid_exit_legacy}"
        );
        let mid_shrink = equip_toast_exit_shrink_scale_eased(fade * 0.5);
        let mid_shrink_legacy = equip_toast_exit_shrink_scale(fade * 0.5);
        assert!(
            (mid_shrink - mid_shrink_legacy).abs() < 1e-5,
            "mid_shrink={mid_shrink} legacy={mid_shrink_legacy}"
        );
        // First half of the fade tail trails the linear ramp.
        let early_timer = fade * 0.75;
        let early_exit = equip_toast_exit_px_eased(early_timer);
        let early_exit_legacy = equip_toast_exit_px(early_timer);
        assert!(
            early_exit <= early_exit_legacy - 1e-3,
            "early_exit={early_exit} legacy={early_exit_legacy}"
        );
        let early_shrink = equip_toast_exit_shrink_scale_eased(early_timer);
        let early_shrink_legacy = equip_toast_exit_shrink_scale(early_timer);
        assert!(
            early_shrink >= early_shrink_legacy + 1e-4,
            "early_shrink={early_shrink} legacy={early_shrink_legacy}"
        );
        // Final quarter of the fade tail leads the linear ramp.
        let late_timer = fade * 0.25;
        let late_exit = equip_toast_exit_px_eased(late_timer);
        let late_exit_legacy = equip_toast_exit_px(late_timer);
        assert!(
            late_exit >= late_exit_legacy + 1e-3,
            "late_exit={late_exit} legacy={late_exit_legacy}"
        );
        let late_shrink = equip_toast_exit_shrink_scale_eased(late_timer);
        let late_shrink_legacy = equip_toast_exit_shrink_scale(late_timer);
        assert!(
            late_shrink <= late_shrink_legacy - 1e-4,
            "late_shrink={late_shrink} legacy={late_shrink_legacy}"
        );
        // Deterministic repeated bit patterns.
        let fade_timer = fade * 0.3;
        assert_eq!(
            equip_toast_exit_px_eased(fade_timer).to_bits(),
            equip_toast_exit_px_eased(fade_timer).to_bits()
        );
        assert_eq!(
            equip_toast_exit_shrink_scale_eased(fade_timer).to_bits(),
            equip_toast_exit_shrink_scale_eased(fade_timer).to_bits()
        );
        let slide_timer = dur - pop * 0.3;
        assert_eq!(
            equip_toast_slide_px_eased(slide_timer, dur).to_bits(),
            equip_toast_slide_px_eased(slide_timer, dur).to_bits()
        );
    }

    #[test]
    fn equip_toast_exit_shrink_scale_composes_with_weapon_pop() {
        let base = EQUIP_TOAST_BASE_FONT_PX;
        let frac = EQUIP_TOAST_EXIT_SHRINK_FRAC;
        let fade = EQUIP_TOAST_FADE_S;
        let ttl = EQUIP_TOAST_S;
        let pop = EQUIP_TOAST_POP_S;
        // The arming size pop settles before the fade tail begins.
        assert!(ttl - pop > fade, "ttl={ttl} pop={pop} fade={fade}");

        for id in [
            "rifle",
            "shotgun",
            "sniper",
            "smg",
            "lmg",
            "",
            "plasma-launcher",
        ] {
            let size = |timer: f32| {
                equip_toast_font_size_for(timer, ttl, id) * equip_toast_exit_shrink_scale(timer)
            };
            let peak = equip_toast_font_size_for(ttl, ttl, id);
            assert!((size(ttl) - peak).abs() < 1e-4, "id={id} peak={peak}");
            assert!(
                (size(ttl - pop) - base).abs() < 1e-4,
                "id={id} settled={}",
                size(ttl - pop)
            );
            assert!(
                (size(fade) - base).abs() < 1e-4,
                "id={id} fade_start={}",
                size(fade)
            );
            assert!(
                (size(fade * 0.5) - base * (1.0 - frac * 0.5)).abs() < 1e-4,
                "id={id} mid_fade={}",
                size(fade * 0.5)
            );
            assert!(
                (size(0.0) - base * (1.0 - frac)).abs() < 1e-4,
                "id={id} expiry={}",
                size(0.0)
            );

            for i in 0..=100 {
                let timer = ttl * i as f32 / 100.0;
                let s = size(timer);
                assert!(s.is_finite(), "id={id} i={i} s={s}");
                assert!(
                    (base * (1.0 - frac) - 1e-4..=peak + 1e-4).contains(&s),
                    "id={id} i={i} timer={timer} s={s}"
                );
                assert_eq!(
                    s.to_bits(),
                    size(timer).to_bits(),
                    "id={id} i={i} timer={timer}"
                );
                // During the fade tail the size shrinks as the timer falls,
                // i.e. it is non-decreasing as the timer grows.
                if i > 0 && timer <= fade {
                    let prev = size(ttl * (i - 1) as f32 / 100.0);
                    assert!(
                        prev <= s + 1e-6,
                        "id={id} i={i} timer={timer} prev={prev} s={s}"
                    );
                }
            }
        }
    }

    #[test]
    fn equip_toast_pop_weapon_scale_per_weapon_and_bounds() {
        let sniper = equip_toast_pop_weapon_scale("sniper");
        let shotgun = equip_toast_pop_weapon_scale("shotgun");
        let lmg = equip_toast_pop_weapon_scale("lmg");
        let smg = equip_toast_pop_weapon_scale("smg");
        let rifle = equip_toast_pop_weapon_scale("rifle");
        let empty = equip_toast_pop_weapon_scale("");
        let unknown = equip_toast_pop_weapon_scale("railgun");

        assert!((sniper - 1.25).abs() < 1e-6, "sniper={sniper}");
        assert!((shotgun - 1.15).abs() < 1e-6, "shotgun={shotgun}");
        assert!((lmg - 1.1).abs() < 1e-6, "lmg={lmg}");
        assert!((smg - 0.85).abs() < 1e-6, "smg={smg}");
        assert!((rifle - 1.0).abs() < 1e-6, "rifle={rifle}");
        assert!((empty - 1.0).abs() < 1e-6, "empty={empty}");
        assert!((unknown - 1.0).abs() < 1e-6, "unknown={unknown}");

        // Every scale is finite, positive and inside the documented bounds.
        for id in ["sniper", "shotgun", "lmg", "smg", "rifle", "", "railgun"] {
            let s = equip_toast_pop_weapon_scale(id);
            assert!(s.is_finite() && s > 0.0, "id={id} s={s}");
            assert!((0.8..=1.3).contains(&s), "id={id} s={s}");
            assert_eq!(s.to_bits(), equip_toast_pop_weapon_scale(id).to_bits());
        }

        // Ordering: heavy weapons punch harder than rifle, smg stays tighter.
        assert!(sniper > shotgun && shotgun > lmg && lmg > rifle && rifle > smg);

        // Same mapping as the crosshair hit pop and the weapon slot strip.
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"] {
            let a = equip_toast_pop_weapon_scale(id);
            let b = equip_toast_pop_weapon_scale(id);
            assert_eq!(a.to_bits(), b.to_bits(), "id={id}");
            assert!(
                (a - crosshair_hit_pop_weapon_scale(id)).abs() < 1e-6,
                "id={id} toast={a} hit={}",
                crosshair_hit_pop_weapon_scale(id)
            );
            assert!(
                (a - weapon_slots_pop_weapon_scale(id)).abs() < 1e-6,
                "id={id} toast={a} slots={}",
                weapon_slots_pop_weapon_scale(id)
            );
        }
    }

    #[test]
    fn equip_toast_font_size_for_scales_pop_and_guards() {
        let base = EQUIP_TOAST_BASE_FONT_PX;
        let amp = EQUIP_TOAST_POP_SCALE_AMP;
        let pop_s = EQUIP_TOAST_POP_S;
        let duration = EQUIP_TOAST_S;
        assert_eq!(base, 20.0);
        assert_eq!(amp, 0.2);
        assert_eq!(pop_s, 0.25);

        // Rifle/unknown/empty ids delegate bit-for-bit to the base helper.
        for id in ["rifle", "", "railgun"] {
            for timer in [
                0.0f32,
                -0.1,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                duration - 0.1,
                duration,
            ] {
                for dur in [duration, 0.0, -1.0, f32::NAN] {
                    assert_eq!(
                        equip_toast_font_size_for(timer, dur, id).to_bits(),
                        equip_toast_font_size(timer, dur).to_bits(),
                        "id={id} timer={timer} dur={dur}"
                    );
                }
            }
        }

        // Invalid timer/duration returns the 20 px base exactly for any id.
        for id in ["rifle", "", "railgun", "sniper", "shotgun", "lmg", "smg"] {
            for timer in [0.0f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    equip_toast_font_size_for(timer, duration, id),
                    base,
                    "id={id} timer={timer}"
                );
            }
            for bad in [0.0f32, -1.0, f32::NAN, f32::INFINITY] {
                assert_eq!(
                    equip_toast_font_size_for(duration, bad, id),
                    base,
                    "id={id} dur={bad}"
                );
            }
            assert_eq!(equip_toast_font_size_for(f32::NAN, f32::NAN, id), base);
        }

        // Arm peak (timer == duration): per-weapon scaled 20 * (1 + 0.2 * s).
        let peaks = [
            ("rifle", 24.0f32),
            ("sniper", 25.0),
            ("shotgun", 24.6),
            ("lmg", 24.4),
            ("smg", 23.4),
        ];
        for (id, expected) in peaks {
            let peak = equip_toast_font_size_for(duration, duration, id);
            assert!(
                (peak - expected).abs() < 1e-4,
                "id={id} peak={peak} expected={expected}"
            );
        }

        // Halfway through the pop window (elapsed 0.125, t = 0.5):
        // size = 20 * (1 + 0.2 * scale * 0.5).
        for id in ["sniper", "shotgun", "lmg", "smg"] {
            let scale = equip_toast_pop_weapon_scale(id);
            let half = equip_toast_font_size_for(duration - 0.125, duration, id);
            let expected = 20.0 * (1.0 + 0.2 * scale * 0.5);
            assert!(
                (half - expected).abs() < 1e-5,
                "id={id} half={half} expected={expected}"
            );
        }

        // End of the pop window and beyond: back at the 20 px base, every id.
        for id in ["rifle", "sniper", "shotgun", "lmg", "smg", "", "railgun"] {
            let done = equip_toast_font_size_for(duration - pop_s, duration, id);
            assert!((done - base).abs() < 1e-6, "id={id} done={done}");
            let later = equip_toast_font_size_for(duration - 1.0, duration, id);
            assert!((later - base).abs() < 1e-6, "id={id} later={later}");
        }
        assert!((pop_s - 0.25).abs() < 1e-6);

        // Sweep elapsed from 0.0 to 0.5 s: finite, bounded by the sniper peak,
        // non-increasing with elapsed, deterministic, per weapon.
        let max_peak = base * (1.0 + amp * 1.25) + 1e-4;
        for id in ["rifle", "sniper", "shotgun", "lmg", "smg", "", "railgun"] {
            let mut prev = f32::INFINITY;
            for i in 0..=100 {
                let elapsed = i as f32 * 0.005;
                let timer = duration - elapsed;
                let a = equip_toast_font_size_for(timer, duration, id);
                assert!(a.is_finite(), "id={id} i={i} a={a}");
                assert!((base - 1e-5..=max_peak).contains(&a), "id={id} i={i} a={a}");
                assert!(a <= prev + 1e-6, "id={id} i={i} prev={prev} a={a}");
                prev = a;
                assert_eq!(
                    a.to_bits(),
                    equip_toast_font_size_for(timer, duration, id).to_bits(),
                    "id={id} i={i}"
                );
            }
        }
    }

    #[test]
    fn equip_toast_eased_font_size_settles_quadratically() {
        let base = EQUIP_TOAST_BASE_FONT_PX;
        let amp = EQUIP_TOAST_POP_SCALE_AMP;
        let pop = EQUIP_TOAST_POP_S;
        let dur = EQUIP_TOAST_S;
        assert!((base - 20.0).abs() < 1e-4, "base={base}");
        assert!((amp - 0.2).abs() < 1e-6, "amp={amp}");
        assert!((pop - 0.25).abs() < 1e-6, "pop={pop}");
        assert!((dur - 1.8).abs() < 1e-6, "dur={dur}");

        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", ""];

        // Invalid timer inputs return the base size exactly.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0f32, -0.1] {
            assert_eq!(
                equip_toast_font_size_eased(timer, dur),
                base,
                "timer={timer}"
            );
            for id in ids {
                assert_eq!(
                    equip_toast_font_size_for_eased(timer, dur, id),
                    base,
                    "id={id} timer={timer}"
                );
            }
        }
        // Invalid duration inputs return the base size exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0f32, -0.1] {
            assert_eq!(
                equip_toast_font_size_eased(0.5, bad),
                base,
                "duration={bad}"
            );
            for id in ids {
                assert_eq!(
                    equip_toast_font_size_for_eased(0.5, bad, id),
                    base,
                    "id={id} duration={bad}"
                );
            }
        }

        // Arm and over-armed timers share each weapon's legacy peak.
        let peaks = [
            ("sniper", 25.0f32),
            ("shotgun", 24.6),
            ("lmg", 24.4),
            ("rifle", 24.0),
            ("smg", 23.4),
            ("", 24.0),
        ];
        for (id, expected) in peaks {
            let scale = equip_toast_pop_weapon_scale(id);
            let want = base * (1.0 + amp * scale);
            assert!(
                (want - expected).abs() < 1e-4,
                "id={id} want={want} expected={expected}"
            );
            for timer in [dur, dur + 1.0] {
                let got = equip_toast_font_size_for_eased(timer, dur, id);
                assert!(
                    (got - expected).abs() < 1e-3,
                    "id={id} timer={timer} got={got} expected={expected}"
                );
            }
        }
        for timer in [dur, dur + 1.0] {
            let got = equip_toast_font_size_eased(timer, dur);
            assert!((got - 24.0).abs() < 1e-3, "timer={timer} got={got}");
        }

        // Half elapsed (t = 0.5, s = 0.25): base * (1 + amp * scale * 0.25).
        let half_wants = [
            ("sniper", 21.25f32),
            ("shotgun", 21.15),
            ("lmg", 21.1),
            ("rifle", 21.0),
            ("smg", 20.85),
            ("", 21.0),
        ];
        for (id, expected) in half_wants {
            let scale = equip_toast_pop_weapon_scale(id);
            let want = base * (1.0 + amp * scale * 0.25);
            assert!(
                (want - expected).abs() < 1e-4,
                "id={id} want={want} expected={expected}"
            );
            let got = equip_toast_font_size_for_eased(dur - pop * 0.5, dur, id);
            assert!(
                (got - expected).abs() < 1e-3,
                "id={id} got={got} expected={expected}"
            );
        }
        let half = equip_toast_font_size_eased(dur - pop * 0.5, dur);
        assert!((half - 21.0).abs() < 1e-3, "half={half}");

        // Quarter elapsed (t = 0.75, s = 0.5625): factor 0.5625 -> 22.25 px.
        let quarter = equip_toast_font_size_eased(dur - pop * 0.25, dur);
        let want_quarter = base * (1.0 + amp * 0.5625);
        assert!((want_quarter - 22.25).abs() < 1e-4, "want={want_quarter}");
        assert!((quarter - 22.25).abs() < 1e-3, "quarter={quarter}");

        // Three-quarter elapsed (t = 0.25, s = 0.0625): factor -> 20.25 px.
        let three_quarter = equip_toast_font_size_eased(dur - pop * 0.75, dur);
        let want_three_quarter = base * (1.0 + amp * 0.0625);
        assert!(
            (want_three_quarter - 20.25).abs() < 1e-4,
            "want={want_three_quarter}"
        );
        assert!(
            (three_quarter - 20.25).abs() < 1e-3,
            "three_quarter={three_quarter}"
        );

        // Settled once elapsed reaches the pop window or later.
        for timer in [dur - pop, dur - pop * 2.0, 1.0] {
            let got = equip_toast_font_size_eased(timer, dur);
            assert!((got - base).abs() < 1e-4, "timer={timer} got={got}");
            for id in ids {
                let got = equip_toast_font_size_for_eased(timer, dur, id);
                assert!((got - base).abs() < 1e-4, "id={id} timer={timer} got={got}");
            }
        }

        // Rifle and unknown/empty ids match the base eased helper exactly.
        for id in ["rifle", "", "railgun"] {
            for timer in [dur, dur - pop * 0.5, dur - pop, 0.5] {
                assert!(
                    (equip_toast_font_size_for_eased(timer, dur, id)
                        - equip_toast_font_size_eased(timer, dur))
                    .abs()
                        < 1e-6,
                    "id={id} timer={timer}"
                );
            }
        }

        // Sweep: finite, bounded, non-increasing with elapsed, never above
        // the legacy linear curve, deterministic, per weapon.
        for id in ids {
            let peak = base * (1.0 + amp * equip_toast_pop_weapon_scale(id));
            let mut prev = f32::INFINITY;
            for i in 0..100 {
                let elapsed = pop * 1.5 * i as f32 / 99.0;
                let timer = dur - elapsed;
                let a = equip_toast_font_size_for_eased(timer, dur, id);
                let legacy = equip_toast_font_size_for(timer, dur, id);
                assert!(a.is_finite(), "id={id} i={i} a={a}");
                assert!(
                    (base - 1e-4..=peak + 1e-4).contains(&a),
                    "id={id} i={i} a={a} peak={peak}"
                );
                assert!(a <= prev + 1e-4, "id={id} i={i} prev={prev} a={a}");
                assert!(a <= legacy + 1e-4, "id={id} i={i} a={a} legacy={legacy}");
                prev = a;
                assert_eq!(
                    a.to_bits(),
                    equip_toast_font_size_for_eased(timer, dur, id).to_bits(),
                    "id={id} i={i}"
                );
            }
        }
    }

    #[test]
    fn equip_toast_eased_matches_legacy_at_ends_and_settles_faster() {
        let base = EQUIP_TOAST_BASE_FONT_PX;
        let pop = EQUIP_TOAST_POP_S;
        let dur = EQUIP_TOAST_S;
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", ""];

        // Endpoints (arm, settled, over-armed, mid-life) equal the legacy curve.
        for timer in [dur, dur - pop, dur - pop * 2.0, 0.5, dur + 1.0] {
            let eased = equip_toast_font_size_eased(timer, dur);
            let legacy = equip_toast_font_size(timer, dur);
            assert!(
                (eased - legacy).abs() < 1e-4,
                "timer={timer} eased={eased} legacy={legacy}"
            );
            for id in ids {
                let eased = equip_toast_font_size_for_eased(timer, dur, id);
                let legacy = equip_toast_font_size_for(timer, dur, id);
                assert!(
                    (eased - legacy).abs() < 1e-4,
                    "id={id} timer={timer} eased={eased} legacy={legacy}"
                );
            }
        }

        // Strictly inside the legacy curve between the endpoints.
        for id in ids {
            for frac in [0.25f32, 0.5, 0.75] {
                let timer = dur - pop * frac;
                let eased = equip_toast_font_size_for_eased(timer, dur, id);
                let legacy = equip_toast_font_size_for(timer, dur, id);
                assert!(
                    eased <= legacy - 1e-3,
                    "id={id} frac={frac} eased={eased} legacy={legacy}"
                );
                assert!(
                    eased >= base - 1e-4,
                    "id={id} frac={frac} eased={eased} base={base}"
                );
            }
        }

        // Ordering at half elapsed: heavy weapons punch harder, smg tighter.
        let half_timer = dur - pop * 0.5;
        let sniper = equip_toast_font_size_for_eased(half_timer, dur, "sniper");
        let shotgun = equip_toast_font_size_for_eased(half_timer, dur, "shotgun");
        let lmg = equip_toast_font_size_for_eased(half_timer, dur, "lmg");
        let rifle = equip_toast_font_size_for_eased(half_timer, dur, "rifle");
        let smg = equip_toast_font_size_for_eased(half_timer, dur, "smg");
        assert!(
            sniper > shotgun && shotgun > lmg && lmg > rifle && rifle > smg && smg > base,
            "sniper={sniper} shotgun={shotgun} lmg={lmg} rifle={rifle} smg={smg} base={base}"
        );

        // Deterministic bit-for-bit on repeated calls.
        let probe = dur - pop * 0.3;
        assert_eq!(
            equip_toast_font_size_eased(probe, dur).to_bits(),
            equip_toast_font_size_eased(probe, dur).to_bits()
        );
        for id in ids {
            assert_eq!(
                equip_toast_font_size_for_eased(probe, dur, id).to_bits(),
                equip_toast_font_size_for_eased(probe, dur, id).to_bits(),
                "id={id}"
            );
        }
    }

    #[test]
    fn death_fade_alpha_ramps_and_guards() {
        let fade_s = DEATH_FADE_S;
        assert!(
            fade_s.is_finite() && fade_s > 0.0 && fade_s < 1.0,
            "fade_s={fade_s}"
        );
        let rgb = DEATH_TEXT_RGB;
        for c in rgb {
            assert!(c.is_finite(), "rgb channel={c}");
        }
        assert!(rgb[0] > rgb[1] && rgb[0] > rgb[2], "rgb={rgb:?}");

        assert_eq!(death_fade_alpha(0.0), 0.0);
        assert_eq!(death_fade_alpha(-0.2), 0.0);
        assert_eq!(death_fade_alpha(f32::NAN), 0.0);
        assert_eq!(death_fade_alpha(f32::INFINITY), 0.0);
        assert_eq!(death_fade_alpha(f32::NEG_INFINITY), 0.0);
        assert!(
            (death_fade_alpha(fade_s) - 1.0).abs() < 1e-6,
            "full={}",
            death_fade_alpha(fade_s)
        );
        let half = death_fade_alpha(fade_s * 0.5);
        assert!((half - 0.5).abs() < 1e-4, "half={half}");
        let long = death_fade_alpha(fade_s * 2.0);
        assert!((long - 1.0).abs() < 1e-6, "long={long}");
        assert_eq!(long, 1.0);

        let mut prev = -1.0f32;
        for i in 0..=100 {
            let elapsed = fade_s * i as f32 / 100.0;
            let a = death_fade_alpha(elapsed);
            assert!(a.is_finite(), "i={i} alpha={a}");
            assert!((0.0..=1.0).contains(&a), "i={i} alpha={a}");
            assert!(a >= prev, "i={i} alpha={a} prev={prev}");
            assert_eq!(a, death_fade_alpha(elapsed), "i={i} not deterministic");
            prev = a;
        }
    }

    #[test]
    fn death_color_fades_in_red() {
        let fade_s = DEATH_FADE_S;
        let rgb = DEATH_TEXT_RGB;

        let full = death_color(fade_s).to_srgba();
        for (got, want) in [
            (full.red, rgb[0]),
            (full.green, rgb[1]),
            (full.blue, rgb[2]),
        ] {
            assert!(got.is_finite(), "full channel={got}");
            assert!(
                (got - want).abs() < 1e-4,
                "full channel got={got} want={want}"
            );
        }
        assert!((full.alpha - 1.0).abs() < 1e-5, "full alpha={}", full.alpha);

        let start = death_color(0.0).to_srgba();
        assert_eq!(start.alpha, 0.0);
        for (got, want) in [
            (start.red, rgb[0]),
            (start.green, rgb[1]),
            (start.blue, rgb[2]),
        ] {
            assert!(
                (got - want).abs() < 1e-4,
                "start channel got={got} want={want}"
            );
        }

        let half = death_color(fade_s * 0.5).to_srgba();
        assert!((half.alpha - 0.5).abs() < 1e-4, "half alpha={}", half.alpha);

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.5] {
            let c = death_color(bad).to_srgba();
            assert_eq!(c.alpha, 0.0, "bad={bad}");
        }

        // Deterministic.
        assert_eq!(death_color(fade_s * 0.25), death_color(fade_s * 0.25));

        // Sweep: alpha tracks the helper, rgb stays constant.
        for i in 0..50 {
            let elapsed = fade_s * 2.0 * i as f32 / 50.0;
            let c = death_color(elapsed).to_srgba();
            let a = death_fade_alpha(elapsed);
            assert!(c.red.is_finite() && c.green.is_finite() && c.blue.is_finite());
            assert!(
                (c.alpha - a).abs() < 1e-5,
                "i={i} elapsed={elapsed} alpha={} want={a}",
                c.alpha
            );
            assert!((0.0..=1.0).contains(&c.alpha), "i={i} alpha={}", c.alpha);
            for (got, want) in [(c.red, rgb[0]), (c.green, rgb[1]), (c.blue, rgb[2])] {
                assert!(
                    (got - want).abs() < 1e-5,
                    "i={i} channel got={got} want={want}"
                );
            }
        }
    }

    #[test]
    fn death_text_color_at_breathes_bounded_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};

        let crest = DEATH_TEXT_TINT_CREST_RGB;
        let pull = DEATH_TEXT_BREATH_PULL;
        let min_a = DEATH_TEXT_BREATH_MIN_ALPHA;
        let rate = DEATH_TEXT_BREATH_RAD_PER_S;
        let base_rgb = DEATH_TEXT_RGB;
        let fade_s = DEATH_FADE_S;

        assert!((pull - 0.35).abs() < 1e-6, "pull={pull}");
        assert!((min_a - 0.84).abs() < 1e-6, "min_a={min_a}");
        assert!((rate - 3.2).abs() < 1e-6, "rate={rate}");
        assert!(pull > 0.0 && pull <= 1.0, "pull={pull}");
        assert!(min_a > 0.5 && min_a < 1.0, "min_a={min_a}");
        assert!(rate > 0.0, "rate={rate}");
        for (i, &c) in crest.iter().enumerate() {
            assert!(c.is_finite() && (0.0..=1.5).contains(&c), "crest[{i}]={c}");
            assert!(
                c >= base_rgb[i] - 1e-6,
                "crest[{i}]={c} base={}",
                base_rgb[i]
            );
        }

        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        for elapsed in [0.1f32, 0.225, fade_s, 1.0] {
            let base = death_color(elapsed).to_srgba();
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    death_text_color_at(elapsed, bad),
                    death_color(elapsed),
                    "elapsed={elapsed} bad_t={bad}"
                );
            }

            let trough = death_text_color_at(elapsed, trough_t).to_srgba();
            for (got, want) in [
                (trough.red, base.red),
                (trough.green, base.green),
                (trough.blue, base.blue),
            ] {
                assert!(
                    (got - want).abs() < 1e-5,
                    "elapsed={elapsed} trough got={got} want={want}"
                );
            }
            assert!(
                (trough.alpha - base.alpha * min_a).abs() < 1e-5,
                "elapsed={elapsed} trough alpha={} want={}",
                trough.alpha,
                base.alpha * min_a
            );

            let hot = death_text_color_at(elapsed, crest_t).to_srgba();
            for (i, (got, base_c)) in [
                (hot.red, base.red),
                (hot.green, base.green),
                (hot.blue, base.blue),
            ]
            .into_iter()
            .enumerate()
            {
                let want = base_c + (crest[i] - base_c) * pull;
                assert!(
                    (got - want).abs() < 1e-5,
                    "elapsed={elapsed} crest[{i}] got={got} want={want}"
                );
            }
            assert!(
                (hot.alpha - base.alpha).abs() < 1e-5,
                "elapsed={elapsed} crest alpha={} want={}",
                hot.alpha,
                base.alpha
            );

            let mid = death_text_color_at(elapsed, 0.0).to_srgba();
            for (i, (got, base_c)) in [
                (mid.red, base.red),
                (mid.green, base.green),
                (mid.blue, base.blue),
            ]
            .into_iter()
            .enumerate()
            {
                let want = base_c + (crest[i] - base_c) * pull * 0.5;
                assert!(
                    (got - want).abs() < 1e-5,
                    "elapsed={elapsed} mid[{i}] got={got} want={want}"
                );
            }
            let want_mid_a = base.alpha * (min_a + (1.0 - min_a) * 0.5);
            assert!(
                (mid.alpha - want_mid_a).abs() < 1e-5,
                "elapsed={elapsed} mid alpha={} want={want_mid_a}",
                mid.alpha
            );
        }

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                death_text_color_at(bad, 0.19),
                death_color(bad),
                "bad_elapsed={bad}"
            );
        }

        // Periodic over one full breath cycle.
        let period = TAU / rate;
        let a = death_text_color_at(0.45, 0.31).to_srgba();
        let b = death_text_color_at(0.45, 0.31 + period).to_srgba();
        for (got, want) in [
            (a.red, b.red),
            (a.green, b.green),
            (a.blue, b.blue),
            (a.alpha, b.alpha),
        ] {
            assert!(
                (got - want).abs() < 1e-4,
                "period mismatch got={got} want={want}"
            );
        }

        // 120-sample sweep over one cycle: finite, bounded, deterministic.
        let base = death_color(0.45).to_srgba();
        for i in 0..120 {
            let t = period * i as f32 / 119.0;
            let got = death_text_color_at(0.45, t).to_srgba();
            assert!(
                got.red.is_finite()
                    && got.green.is_finite()
                    && got.blue.is_finite()
                    && got.alpha.is_finite(),
                "i={i} t={t} got={got:?}"
            );
            for (i_ch, (c, base_c)) in [
                (got.red, base.red),
                (got.green, base.green),
                (got.blue, base.blue),
            ]
            .into_iter()
            .enumerate()
            {
                let lo = base_c.min(crest[i_ch]) - 1e-5;
                let hi = base_c.max(crest[i_ch]) + 1e-5;
                assert!(
                    (lo..=hi).contains(&c),
                    "i={i} ch={i_ch} c={c} lo={lo} hi={hi}"
                );
            }
            let a_lo = base.alpha * min_a - 1e-5;
            let a_hi = base.alpha + 1e-5;
            assert!(
                (a_lo..=a_hi).contains(&got.alpha),
                "i={i} t={t} alpha={} lo={a_lo} hi={a_hi}",
                got.alpha
            );
            let again = death_text_color_at(0.45, t).to_srgba();
            assert_eq!(got.red.to_bits(), again.red.to_bits(), "i={i} red");
            assert_eq!(got.green.to_bits(), again.green.to_bits(), "i={i} green");
            assert_eq!(got.blue.to_bits(), again.blue.to_bits(), "i={i} blue");
            assert_eq!(got.alpha.to_bits(), again.alpha.to_bits(), "i={i} alpha");
        }
    }

    #[test]
    fn death_text_color_at_respects_fade_envelope() {
        use std::f32::consts::FRAC_PI_2;

        let crest = DEATH_TEXT_TINT_CREST_RGB;
        let pull = DEATH_TEXT_BREATH_PULL;
        let min_a = DEATH_TEXT_BREATH_MIN_ALPHA;
        let rate = DEATH_TEXT_BREATH_RAD_PER_S;
        let fade_s = DEATH_FADE_S;
        let base_rgb = DEATH_TEXT_RGB;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;

        for elapsed in [0.0f32, 1e-4, 0.1, 0.225, fade_s, 1.0] {
            for t in [0.0f32, 0.19, 0.49, crest_t, trough_t] {
                let a = death_text_color_at(elapsed, t).to_srgba().alpha;
                let fade = death_fade_alpha(elapsed);
                let s = 0.5 + 0.5 * (t * rate).sin();
                let breath = min_a + (1.0 - min_a) * s;
                assert!(
                    (a - fade * breath).abs() < 1e-5,
                    "elapsed={elapsed} t={t} a={a} want={}",
                    fade * breath
                );
                assert!(
                    a <= fade + 1e-5,
                    "elapsed={elapsed} t={t} a={a} fade={fade}"
                );
                assert!(a >= 0.0, "elapsed={elapsed} t={t} a={a}");
                if elapsed <= 0.0 {
                    assert!(a.abs() < 1e-6, "elapsed={elapsed} t={t} a={a}");
                }
                if elapsed >= fade_s {
                    assert!(
                        (min_a - 1e-5..=1.0 + 1e-5).contains(&a),
                        "elapsed={elapsed} t={t} a={a}"
                    );
                }
            }
        }

        // Fixed breath phase, rising fade envelope: alpha non-decreasing.
        let mut prev = -1.0f32;
        for i in 0..50 {
            let elapsed = fade_s * i as f32 / 49.0;
            let a = death_text_color_at(elapsed, 0.19).to_srgba().alpha;
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                prev <= a + 1e-6,
                "i={i} elapsed={elapsed} a={a} prev={prev}"
            );
            prev = a;
        }

        // Full lifetime: base red pulled fully by the crest factor at crest.
        let got = death_text_color_at(1.0, crest_t).to_srgba();
        for (i, (got_c, base_c)) in [
            (got.red, base_rgb[0]),
            (got.green, base_rgb[1]),
            (got.blue, base_rgb[2]),
        ]
        .into_iter()
        .enumerate()
        {
            let want = base_c + (crest[i] - base_c) * pull;
            assert!(
                (got_c - want).abs() < 1e-5,
                "full[{i}] got={got_c} want={want}"
            );
        }
        assert!((got.alpha - 1.0).abs() < 1e-5, "full alpha={}", got.alpha);

        // Deterministic bits across repeated calls.
        for (elapsed, t) in [(0.1f32, 0.19f32), (fade_s, 0.49), (1.0, crest_t)] {
            let a = death_text_color_at(elapsed, t).to_srgba();
            let b = death_text_color_at(elapsed, t).to_srgba();
            assert_eq!(a.red.to_bits(), b.red.to_bits(), "red {elapsed} {t}");
            assert_eq!(a.green.to_bits(), b.green.to_bits(), "green {elapsed} {t}");
            assert_eq!(a.blue.to_bits(), b.blue.to_bits(), "blue {elapsed} {t}");
            assert_eq!(a.alpha.to_bits(), b.alpha.to_bits(), "alpha {elapsed} {t}");
        }
    }

    #[test]
    fn death_text_breath_scale_breathes_bounded_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};

        let amp = DEATH_TEXT_BREATH_SCALE_AMP;
        let rate = DEATH_TEXT_BREATH_RAD_PER_S;
        let fade_s = DEATH_FADE_S;
        let min_a = DEATH_TEXT_BREATH_MIN_ALPHA;
        let pull = DEATH_TEXT_BREATH_PULL;
        let base_rgb = DEATH_TEXT_RGB;
        let crest_rgb = DEATH_TEXT_TINT_CREST_RGB;

        assert!((amp - 0.02).abs() < 1e-6, "amp={amp}");
        assert!((rate - 3.2).abs() < 1e-6, "rate={rate}");
        assert!(amp > 0.0 && amp < 0.1, "amp={amp}");
        assert!(rate > 0.0, "rate={rate}");
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(death_text_breath_scale(bad), 1.0, "bad={bad}");
        }
        assert!(
            (death_text_breath_scale(0.0) - 1.0).abs() < 1e-6,
            "zero={}",
            death_text_breath_scale(0.0)
        );

        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let crest_scale = death_text_breath_scale(crest_t);
        let trough_scale = death_text_breath_scale(trough_t);
        assert!(
            (crest_scale - (1.0 + amp)).abs() < 1e-5,
            "crest_scale={crest_scale} want={}",
            1.0 + amp
        );
        assert!(
            (trough_scale - (1.0 - amp)).abs() < 1e-5,
            "trough_scale={trough_scale} want={}",
            1.0 - amp
        );
        assert!(crest_scale > 1.0, "crest_scale={crest_scale}");
        assert!(trough_scale < 1.0, "trough_scale={trough_scale}");

        // Phase sync with the colour/alpha breath: warm crest tint at full
        // fade alpha coincides with the largest scale, and the base death-red
        // tint at the breath minimum alpha coincides with the smallest scale.
        let crest_color = death_text_color_at(fade_s, crest_t).to_srgba();
        let trough_color = death_text_color_at(fade_s, trough_t).to_srgba();
        for (i, (got, want)) in [
            (
                crest_color.red,
                base_rgb[0] + (crest_rgb[0] - base_rgb[0]) * pull,
            ),
            (
                crest_color.green,
                base_rgb[1] + (crest_rgb[1] - base_rgb[1]) * pull,
            ),
            (
                crest_color.blue,
                base_rgb[2] + (crest_rgb[2] - base_rgb[2]) * pull,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(
                (got - want).abs() < 1e-5,
                "crest_color[{i}] got={got} want={want}"
            );
        }
        assert!(
            (crest_color.alpha - 1.0).abs() < 1e-5,
            "crest alpha={}",
            crest_color.alpha
        );
        for (i, (got, want)) in [
            (trough_color.red, base_rgb[0]),
            (trough_color.green, base_rgb[1]),
            (trough_color.blue, base_rgb[2]),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(
                (got - want).abs() < 1e-5,
                "trough_color[{i}] got={got} want={want}"
            );
        }
        assert!(
            (trough_color.alpha - min_a).abs() < 1e-5,
            "trough alpha={} want={min_a}",
            trough_color.alpha
        );
        assert!(
            crest_color.alpha > trough_color.alpha,
            "crest alpha={} trough alpha={}",
            crest_color.alpha,
            trough_color.alpha
        );

        // 120-sample sweep over one cycle: finite, positive, bounded,
        // deterministic.
        let period = TAU / rate;
        let lo = 1.0 - amp - 1e-5;
        let hi = 1.0 + amp + 1e-5;
        for i in 0..120 {
            let t = period * i as f32 / 119.0;
            let got = death_text_breath_scale(t);
            assert!(got.is_finite() && got > 0.0, "i={i} t={t} got={got}");
            assert!(
                (lo..=hi).contains(&got),
                "i={i} t={t} got={got} lo={lo} hi={hi}"
            );
            let again = death_text_breath_scale(t);
            assert_eq!(
                got.to_bits(),
                again.to_bits(),
                "i={i} t={t} got={got} again={again}"
            );
        }
    }

    #[test]
    fn death_text_breath_scale_is_periodic_and_centered() {
        use std::f32::consts::TAU;

        let amp = DEATH_TEXT_BREATH_SCALE_AMP;
        let rate = DEATH_TEXT_BREATH_RAD_PER_S;
        let period = TAU / rate;

        for t in [0.0f32, 0.31, 0.77, 1.5] {
            let a = death_text_breath_scale(t);
            let b = death_text_breath_scale(t + period);
            assert!((a - b).abs() < 1e-4, "t={t} a={a} b={b} period={period}");
            assert_eq!(a.to_bits(), death_text_breath_scale(t).to_bits(), "t={t}");
        }

        for t in [0.0f32, period] {
            let got = death_text_breath_scale(t);
            assert!((got - 1.0).abs() < 1e-5, "t={t} got={got}");
        }

        // 100-sample sweep across two periods: finite, centered on 1.0,
        // bounded by the amplitude, deterministic, and reaching near both
        // extremes.
        let mut max = f32::MIN;
        let mut min = f32::MAX;
        for i in 0..100 {
            let t = (2.0 * TAU / rate) * i as f32 / 99.0;
            let got = death_text_breath_scale(t);
            assert!(got.is_finite(), "i={i} t={t} got={got}");
            assert!(
                (got - 1.0).abs() <= amp + 1e-5,
                "i={i} t={t} got={got} amp={amp}"
            );
            assert_eq!(
                got.to_bits(),
                death_text_breath_scale(t).to_bits(),
                "i={i} t={t} got={got}"
            );
            max = max.max(got);
            min = min.min(got);
        }
        assert!(
            max >= 1.0 + amp - 1e-3,
            "max={max} want>={}",
            1.0 + amp - 1e-3
        );
        assert!(
            min <= 1.0 - amp + 1e-3,
            "min={min} want<={}",
            1.0 - amp + 1e-3
        );
    }

    #[test]
    fn death_font_size_pops_and_decays() {
        let base = DEATH_BASE_FONT_PX;
        let amp = DEATH_POP_SCALE_AMP;
        let pop_s = DEATH_POP_S;
        assert!((base - 28.0).abs() < 1e-6, "base={base}");
        assert!((amp - 0.25).abs() < 1e-6, "amp={amp}");
        assert!((pop_s - 0.45).abs() < 1e-6, "pop_s={pop_s}");
        for (name, v) in [("base", base), ("amp", amp), ("pop_s", pop_s)] {
            assert!(v.is_finite() && v > 0.0, "{name}={v}");
        }

        let peak = base * (1.0 + amp);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(death_font_size(bad), base, "bad={bad}");
            assert_eq!(death_font_size(bad), 28.0, "bad={bad}");
        }
        assert!(
            (death_font_size(0.0) - 28.0 * 1.25).abs() < 1e-5,
            "at death got={}",
            death_font_size(0.0)
        );
        assert!(
            (death_font_size(-0.2) - 35.0).abs() < 1e-5,
            "clamped at death got={}",
            death_font_size(-0.2)
        );
        assert!(
            (death_font_size(0.225) - 28.0 * (1.0 + 0.25 * 0.5)).abs() < 1e-5,
            "half got={}",
            death_font_size(0.225)
        );
        for t in [0.45, 0.9, 10.0] {
            assert!(
                (death_font_size(t) - 28.0).abs() < 1e-5,
                "t={t} got={}",
                death_font_size(t)
            );
        }

        // 100-sample sweep over 0.0..=1.0: finite, bounded, non-increasing,
        // deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let elapsed = i as f32 / 100.0;
            let s = death_font_size(elapsed);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!(
                (28.0 - 1e-5..=35.0 + 1e-5).contains(&s),
                "i={i} elapsed={elapsed} s={s} peak={peak}"
            );
            assert!(s <= prev, "i={i} elapsed={elapsed} prev={prev} s={s}");
            prev = s;
            assert_eq!(
                s.to_bits(),
                death_font_size(elapsed).to_bits(),
                "i={i} not deterministic"
            );
        }
    }

    #[test]
    fn death_font_size_aligns_with_fade_window() {
        let fade_s = DEATH_FADE_S;
        let pop_s = DEATH_POP_S;
        let base = DEATH_BASE_FONT_PX;
        assert!(
            (pop_s - fade_s).abs() < 1e-6,
            "pop_s={pop_s} fade_s={fade_s}"
        );
        assert!(
            (death_font_size(fade_s) - base).abs() < 1e-6,
            "at fade end got={}",
            death_font_size(fade_s)
        );
        let start = death_font_size(0.0);
        let half = death_font_size(fade_s * 0.5);
        let end = death_font_size(fade_s);
        assert!(
            start > half && half > end,
            "start={start} half={half} end={end}"
        );
        for t in [0.0, fade_s * 0.25, fade_s * 0.5, fade_s, fade_s * 2.0] {
            assert_eq!(death_font_size(t).to_bits(), death_font_size(t).to_bits());
        }
    }

    #[test]
    fn death_slide_px_settles_and_guards() {
        let slide = DEATH_SLIDE_PX;
        let pop = DEATH_POP_S;
        assert!((slide - 10.0).abs() < 1e-6, "slide={slide}");
        assert!((pop - 0.45).abs() < 1e-6, "pop={pop}");

        // At death (elapsed <= 0) the text starts fully below its rest spot.
        assert!(
            (death_slide_px(0.0) - slide).abs() < 1e-5,
            "at death got={}",
            death_slide_px(0.0)
        );
        assert!(
            (death_slide_px(-0.2) - slide).abs() < 1e-5,
            "clamped at death got={}",
            death_slide_px(-0.2)
        );
        // Halfway through the pop window it sits halfway back up.
        assert!(
            (death_slide_px(pop * 0.5) - slide * 0.5).abs() < 1e-5,
            "half got={}",
            death_slide_px(pop * 0.5)
        );
        assert!(
            death_slide_px(pop).abs() < 1e-5,
            "at pop end got={}",
            death_slide_px(pop)
        );
        for t in [0.6f32, 1.0, 5.0] {
            assert!(
                death_slide_px(t).abs() < 1e-6,
                "t={t} got={}",
                death_slide_px(t)
            );
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(death_slide_px(bad), 0.0, "bad={bad}");
        }

        // 100-sample ascending sweep over 0.0..=pop: finite, bounded,
        // non-increasing with elapsed, deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let elapsed = pop * i as f32 / 100.0;
            let s = death_slide_px(elapsed);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!(
                (0.0..=slide + 1e-5).contains(&s),
                "i={i} elapsed={elapsed} s={s} slide={slide}"
            );
            assert!(
                s <= prev + 1e-6,
                "i={i} elapsed={elapsed} prev={prev} s={s}"
            );
            prev = s;
            assert_eq!(
                s.to_bits(),
                death_slide_px(elapsed).to_bits(),
                "i={i} not deterministic"
            );
        }
    }

    #[test]
    fn death_slide_px_syncs_with_font_pop() {
        let slide = DEATH_SLIDE_PX;
        let pop = DEATH_POP_S;
        let base = DEATH_BASE_FONT_PX;
        let amp = DEATH_POP_SCALE_AMP;
        for f in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let elapsed = pop * f;
            let want_slide = slide * (1.0 - f);
            let got_slide = death_slide_px(elapsed);
            assert!(
                (got_slide - want_slide).abs() < 1e-5,
                "f={f} slide got={got_slide} want={want_slide}"
            );
            let want_font = base * (1.0 + amp * (1.0 - f));
            let got_font = death_font_size(elapsed);
            assert!(
                (got_font - want_font).abs() < 1e-4,
                "f={f} font got={got_font} want={want_font}"
            );
        }
        // Start of the pop: 35 px and full 10 px below rest.
        assert!(
            (death_font_size(0.0) - 35.0).abs() < 1e-4,
            "start font got={}",
            death_font_size(0.0)
        );
        assert!(
            (death_slide_px(0.0) - 10.0).abs() < 1e-5,
            "start slide got={}",
            death_slide_px(0.0)
        );
        // Midpoint: 31.5 px and 5 px below rest.
        assert!(
            (death_font_size(pop * 0.5) - 31.5).abs() < 1e-4,
            "mid font got={}",
            death_font_size(pop * 0.5)
        );
        assert!(
            (death_slide_px(pop * 0.5) - 5.0).abs() < 1e-5,
            "mid slide got={}",
            death_slide_px(pop * 0.5)
        );
        // End: pop and slide settle together at the end of DEATH_POP_S.
        assert!(
            (death_font_size(pop) - 28.0).abs() < 1e-5,
            "end font got={}",
            death_font_size(pop)
        );
        assert!(
            death_slide_px(pop).abs() < 1e-5,
            "end slide got={}",
            death_slide_px(pop)
        );
        for t in [0.0, pop * 0.25, pop * 0.5, pop, pop * 2.0] {
            assert_eq!(death_slide_px(t).to_bits(), death_slide_px(t).to_bits());
            assert_eq!(death_font_size(t).to_bits(), death_font_size(t).to_bits());
        }
    }

    #[test]
    fn death_eased_pop_and_slide_settle_quadratically() {
        let pop = DEATH_POP_S;
        let base = DEATH_BASE_FONT_PX;
        let amp = DEATH_POP_SCALE_AMP;
        let slide_px = DEATH_SLIDE_PX;
        assert!((pop - 0.45).abs() < 1e-6, "pop={pop}");
        assert!((base - 28.0).abs() < 1e-4, "base={base}");
        assert!((amp - 0.25).abs() < 1e-6, "amp={amp}");
        assert!((slide_px - 10.0).abs() < 1e-4, "slide_px={slide_px}");

        // Non-finite elapsed guards rest at the settled values exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(death_font_size_eased(bad), base, "bad={bad}");
            assert_eq!(death_slide_px_eased(bad), 0.0, "bad={bad}");
        }

        // Death-time peaks/offsets match the legacy curve exactly.
        for t in [0.0f32, -0.2] {
            let font = death_font_size_eased(t);
            let want_font = base * (1.0 + amp);
            assert!(
                (font - want_font).abs() < 1e-4,
                "t={t} font={font} want={want_font}"
            );
            assert!((font - 35.0).abs() < 1e-4, "t={t} font={font}");
            let slide = death_slide_px_eased(t);
            assert!(
                (slide - slide_px).abs() < 1e-4,
                "t={t} slide={slide} want={slide_px}"
            );
            assert!((slide - 10.0).abs() < 1e-4, "t={t} slide={slide}");
        }

        // Half the pop window: t = 0.5, s = 0.25.
        let half_font = death_font_size_eased(pop * 0.5);
        let want_half_font = base * (1.0 + amp * 0.25);
        assert!(
            (half_font - want_half_font).abs() < 1e-3,
            "half font={half_font} want={want_half_font}"
        );
        assert!((half_font - 29.75).abs() < 1e-3, "half font={half_font}");
        let half_slide = death_slide_px_eased(pop * 0.5);
        assert!(
            (half_slide - slide_px * 0.25).abs() < 1e-4,
            "half slide={half_slide}"
        );
        assert!((half_slide - 2.5).abs() < 1e-4, "half slide={half_slide}");

        // Quarter elapsed: t = 0.75, s = 0.5625.
        let quarter_font = death_font_size_eased(pop * 0.25);
        let want_quarter_font = base * (1.0 + amp * 0.5625);
        assert!(
            (quarter_font - want_quarter_font).abs() < 1e-3,
            "quarter font={quarter_font} want={want_quarter_font}"
        );
        assert!(
            (quarter_font - 31.9375).abs() < 1e-3,
            "quarter font={quarter_font}"
        );
        let quarter_slide = death_slide_px_eased(pop * 0.25);
        assert!(
            (quarter_slide - slide_px * 0.5625).abs() < 1e-4,
            "quarter slide={quarter_slide}"
        );
        assert!(
            (quarter_slide - 5.625).abs() < 1e-4,
            "quarter slide={quarter_slide}"
        );

        // Three-quarter elapsed: t = 0.25, s = 0.0625.
        let late_font = death_font_size_eased(pop * 0.75);
        let want_late_font = base * (1.0 + amp * 0.0625);
        assert!(
            (late_font - want_late_font).abs() < 1e-3,
            "late font={late_font} want={want_late_font}"
        );
        assert!((late_font - 28.4375).abs() < 1e-3, "late font={late_font}");
        let late_slide = death_slide_px_eased(pop * 0.75);
        assert!(
            (late_slide - slide_px * 0.0625).abs() < 1e-4,
            "late slide={late_slide}"
        );
        assert!((late_slide - 0.625).abs() < 1e-4, "late slide={late_slide}");

        // Settled/tail values match the legacy helpers.
        for t in [pop, pop * 2.0, 1.0] {
            let font = death_font_size_eased(t);
            assert!((font - base).abs() < 1e-4, "t={t} font={font}");
            let slide = death_slide_px_eased(t);
            assert!(slide.abs() < 1e-6, "t={t} slide={slide}");
        }

        // 100-sample ascending sweep over 0.0..=0.5: finite, bounded,
        // non-increasing, strictly inside the legacy linear curve between the
        // endpoints, deterministic.
        let peak = base * (1.0 + amp);
        let mut prev_font = f32::INFINITY;
        let mut prev_slide = f32::INFINITY;
        for i in 0..=99 {
            let elapsed = (i as f32 / 99.0) * 0.5;
            let font = death_font_size_eased(elapsed);
            assert!(font.is_finite(), "i={i} font={font}");
            assert!(
                (base - 1e-4..=peak + 1e-3).contains(&font),
                "i={i} elapsed={elapsed} font={font} peak={peak}"
            );
            assert!(
                font <= prev_font + 1e-4,
                "i={i} elapsed={elapsed} prev={prev_font} font={font}"
            );
            assert!(
                font <= death_font_size(elapsed) + 1e-4,
                "i={i} elapsed={elapsed} font={font} legacy={}",
                death_font_size(elapsed)
            );
            prev_font = font;

            let slide = death_slide_px_eased(elapsed);
            assert!(slide.is_finite(), "i={i} slide={slide}");
            assert!(
                (-1e-4..=slide_px + 1e-4).contains(&slide),
                "i={i} elapsed={elapsed} slide={slide} slide_px={slide_px}"
            );
            assert!(
                slide <= prev_slide + 1e-4,
                "i={i} elapsed={elapsed} prev={prev_slide} slide={slide}"
            );
            assert!(
                slide <= death_slide_px(elapsed) + 1e-4,
                "i={i} elapsed={elapsed} slide={slide} legacy={}",
                death_slide_px(elapsed)
            );
            prev_slide = slide;

            assert_eq!(
                font.to_bits(),
                death_font_size_eased(elapsed).to_bits(),
                "i={i} font not deterministic"
            );
            assert_eq!(
                slide.to_bits(),
                death_slide_px_eased(elapsed).to_bits(),
                "i={i} slide not deterministic"
            );
        }
    }

    #[test]
    fn death_eased_matches_legacy_at_ends_and_settles_faster() {
        let pop = DEATH_POP_S;
        for t in [0.0f32, -0.2, pop, pop * 2.0, 1.0] {
            assert!(
                (death_font_size_eased(t) - death_font_size(t)).abs() < 1e-4,
                "endpoint t={t} eased={} legacy={}",
                death_font_size_eased(t),
                death_font_size(t)
            );
            assert!(
                (death_slide_px_eased(t) - death_slide_px(t)).abs() < 1e-4,
                "endpoint t={t} eased={} legacy={}",
                death_slide_px_eased(t),
                death_slide_px(t)
            );
        }
        for frac in [0.25f32, 0.5, 0.75] {
            let elapsed = pop * frac;
            let eased_font = death_font_size_eased(elapsed);
            let legacy_font = death_font_size(elapsed);
            assert!(
                eased_font <= legacy_font - 1e-3,
                "frac={frac} eased_font={eased_font} legacy_font={legacy_font}"
            );
            assert!(
                eased_font >= death_font_size(pop) - 1e-4,
                "frac={frac} eased_font={eased_font}"
            );
            let eased_slide = death_slide_px_eased(elapsed);
            let legacy_slide = death_slide_px(elapsed);
            assert!(
                eased_slide <= legacy_slide - 1e-3,
                "frac={frac} eased_slide={eased_slide} legacy_slide={legacy_slide}"
            );
            assert!(
                eased_slide >= -1e-4,
                "frac={frac} eased_slide={eased_slide}"
            );
        }
        let t = pop * 0.3;
        assert_eq!(
            death_font_size_eased(t).to_bits(),
            death_font_size_eased(t).to_bits()
        );
        assert_eq!(
            death_slide_px_eased(t).to_bits(),
            death_slide_px_eased(t).to_bits()
        );
    }

    #[test]
    fn debug_gfx_line_formats_all_fields() {
        assert_eq!(
            debug_gfx_line("High", "Taa", true, 1.0, 0),
            "gfx High aa Taa cas on scale 1.00 fog preset"
        );
        assert_eq!(
            debug_gfx_line("Low", "Smaa", false, 0.5, 1),
            "gfx Low aa Smaa cas off scale 0.50 fog clear"
        );
        assert_eq!(
            debug_gfx_line("Medium", "Fxaa", true, 0.75, 2),
            "gfx Medium aa Fxaa cas on scale 0.75 fog dense"
        );
        // F6 cycle index wraps modulo FOG_CYCLE_LEN back to preset fog.
        assert_eq!(
            debug_gfx_line("High", "Off", false, 1.0, crate::render::FOG_CYCLE_LEN),
            "gfx High aa Off cas off scale 1.00 fog preset"
        );
        assert_eq!(
            debug_gfx_line("High", "Fsr1", true, 1.0, 4),
            "gfx High aa Fsr1 cas on scale 1.00 fog clear"
        );
        assert_eq!(
            debug_gfx_line("High", "Taa", true, 1.0, 5),
            "gfx High aa Taa cas on scale 1.00 fog dense"
        );
    }

    #[test]
    fn debug_gfx_line_clamps_and_guards_scale() {
        let nan = debug_gfx_line("High", "Taa", false, f32::NAN, 0);
        assert!(nan.ends_with("scale 1.00 fog preset"), "{nan}");
        let inf = debug_gfx_line("High", "Taa", false, f32::INFINITY, 0);
        assert!(inf.ends_with("scale 1.00 fog preset"), "{inf}");
        let neg_inf = debug_gfx_line("High", "Taa", false, f32::NEG_INFINITY, 0);
        assert!(neg_inf.ends_with("scale 1.00 fog preset"), "{neg_inf}");
        let low = debug_gfx_line("Low", "Smaa", false, 0.05, 1);
        assert!(low.ends_with("scale 0.25 fog clear"), "{low}");
        let high = debug_gfx_line("High", "Taa", true, 99.0, 2);
        assert!(high.ends_with("scale 4.00 fog dense"), "{high}");
        for line in [nan, inf, neg_inf, low, high] {
            assert!(!line.contains('\n') && !line.contains('\r'), "{line}");
            assert_eq!(line, line.clone(), "deterministic");
        }
        // Repeated calls with the same input produce identical output.
        let a = debug_gfx_line("Medium", "Fsr1", true, 0.85, 1);
        let b = debug_gfx_line("Medium", "Fsr1", true, 0.85, 1);
        assert_eq!(a, b);
        assert_eq!(a, "gfx Medium aa Fsr1 cas on scale 0.85 fog clear");
    }

    #[test]
    fn debug_audio_line_formats_all_fields() {
        let cases = [
            ((false, false), "audio mute off gizmos off"),
            ((true, false), "audio mute on gizmos off"),
            ((false, true), "audio mute off gizmos on"),
            ((true, true), "audio mute on gizmos on"),
        ];
        for ((muted, gizmos), expected) in cases {
            let line = debug_audio_line(muted, gizmos);
            assert_eq!(line, expected);
            assert!(!line.contains('\n') && !line.contains('\r'), "{line}");
            assert!(line.is_ascii(), "{line}");
            assert!(line.starts_with("audio "), "{line}");
            assert_eq!(line, debug_audio_line(muted, gizmos), "deterministic");
        }
    }

    #[test]
    fn debug_audio_status_handles_missing_resources() {
        assert_eq!(debug_audio_status(None, None), None);
        assert_eq!(
            debug_audio_status(Some(true), None),
            Some("audio mute on gizmos off".to_string())
        );
        assert_eq!(
            debug_audio_status(None, Some(true)),
            Some("audio mute off gizmos on".to_string())
        );
        assert_eq!(
            debug_audio_status(Some(false), Some(false)),
            Some("audio mute off gizmos off".to_string())
        );
        assert_eq!(
            debug_audio_status(Some(true), Some(true)),
            Some("audio mute on gizmos on".to_string())
        );
        for (muted, gizmos) in [
            (None, None),
            (Some(true), None),
            (None, Some(true)),
            (Some(false), Some(false)),
            (Some(true), Some(true)),
        ] {
            assert_eq!(
                debug_audio_status(muted, gizmos),
                debug_audio_status(muted, gizmos),
                "deterministic"
            );
        }
    }

    #[test]
    fn debug_overlay_lines_are_single_line_and_non_empty() {
        for line in [
            debug_audio_line(false, false),
            debug_audio_line(true, true),
            debug_gfx_line("High", "Taa", true, 1.0, 0),
            debug_gfx_line("Low", "Off", false, 0.5, 2),
        ] {
            assert!(!line.is_empty(), "{line:?}");
            assert!(!line.contains('\n') && !line.contains('\r'), "{line}");
            assert!(line.is_ascii(), "{line}");
        }
    }

    #[test]
    fn zone_status_warning_inside_leaves_text_unchanged() {
        let status = format_status(2, 83.0, 150.0, 7, 20, 20);
        let out = zone_status_warning(&status, false);
        assert_eq!(out, status);
        assert_eq!(out, "ZONE 1:23 | R150m | ALIVE 7/20");
        assert!(!out.contains("OUTSIDE ZONE"));
    }

    #[test]
    fn zone_status_warning_outside_appends_once() {
        let status = format_status(2, 83.0, 150.0, 7, 20, 20);
        let out = zone_status_warning(&status, true);
        assert_eq!(out, "ZONE 1:23 | R150m | ALIVE 7/20 | OUTSIDE ZONE");
        assert_eq!(out.matches("OUTSIDE ZONE").count(), 1);
        // Re-applying to an already-warned line is idempotent.
        assert_eq!(zone_status_warning(&out, true), out);
    }

    #[test]
    fn zone_status_warning_is_idempotent_when_marker_present() {
        for pre in [
            "OUTSIDE ZONE",
            "ZONE 1:23 | R150m | ALIVE 7/20 | OUTSIDE ZONE",
            "warning: OUTSIDE ZONE ahead",
        ] {
            assert_eq!(zone_status_warning(pre, true), pre);
            assert_eq!(zone_status_warning(pre, false), pre);
        }
    }

    #[test]
    fn zone_status_warning_empty_string() {
        assert_eq!(zone_status_warning("", false), "");
        assert_eq!(zone_status_warning("", true), " | OUTSIDE ZONE");
    }

    #[test]
    fn zone_status_warning_is_deterministic() {
        let status = format_status(2, 83.0, 150.0, 7, 20, 20);
        let a = zone_status_warning(&status, true);
        let b = zone_status_warning(&status, true);
        assert_eq!(a, b);
        assert_eq!(a, "ZONE 1:23 | R150m | ALIVE 7/20 | OUTSIDE ZONE");
        assert!(!a.contains('\n') && !a.contains('\r'));
    }

    #[test]
    fn status_color_warns_outside_and_stays_pale_blue_inside() {
        let inside = status_color(false);
        let outside = status_color(true);
        assert_ne!(inside, outside);
        assert_eq!(inside, Color::srgb(0.75, 0.90, 1.0));
        let i = inside.to_srgba();
        let o = outside.to_srgba();
        for c in [i.red, i.green, i.blue, o.red, o.green, o.blue] {
            assert!(c.is_finite(), "channel finite: {c}");
            assert!((0.0..=1.0).contains(&c), "channel in 0..=1: {c}");
        }
        assert!(
            o.red > o.green && o.red > o.blue,
            "warning must be red-dominant: {o:?}"
        );
        assert!(i.blue >= i.red, "inside colour stays pale blue: {i:?}");
    }

    #[test]
    fn compass_color_warns_red_orange_outside_live_only() {
        let rest = COMPASS_COLOR;
        let warn = compass_color(true, true);
        let warn_s = warn.to_srgba();

        // Outside in a live match: matches the status line's red-orange warning.
        assert!(
            srgba_close(warn, status_color(true), 1e-6),
            "outside live compass must match status_color(true): {warn:?}"
        );
        assert!(
            warn_s.red > warn_s.green && warn_s.red > warn_s.blue,
            "warning must be red-dominant: {warn_s:?}"
        );
        assert!(
            (warn_s.alpha - 1.0).abs() <= 1e-6,
            "warning must be opaque: {}",
            warn_s.alpha
        );
        for ch in [warn_s.red, warn_s.green, warn_s.blue, warn_s.alpha] {
            assert!(ch.is_finite(), "warning channel finite: {ch}");
        }

        // Inside a live match: resting white.
        let inside_live = compass_color(false, true);
        let inside_s = inside_live.to_srgba();
        assert!(srgba_close(inside_live, rest, 1e-6));
        assert!((inside_s.red - 1.0).abs() <= 1e-6);
        assert!((inside_s.green - 1.0).abs() <= 1e-6);
        assert!((inside_s.blue - 1.0).abs() <= 1e-6);
        assert!((inside_s.alpha - 1.0).abs() <= 1e-6);

        // Outside a live match never warns, whatever the outside flag says.
        assert!(srgba_close(compass_color(true, false), rest, 1e-6));
        assert!(srgba_close(compass_color(false, false), rest, 1e-6));

        // Deterministic: repeated calls are bit-equal.
        for (outside, live) in [(true, true), (false, true), (true, false), (false, false)] {
            assert_eq!(
                compass_color(outside, live).to_srgba(),
                compass_color(outside, live).to_srgba(),
                "outside={outside} live={live}"
            );
        }
    }

    #[test]
    fn compass_color_constants_match_compass_spawn() {
        let rest = COMPASS_COLOR.to_srgba();
        assert!((rest.red - 1.0).abs() <= 1e-6, "red={}", rest.red);
        assert!((rest.green - 1.0).abs() <= 1e-6, "green={}", rest.green);
        assert!((rest.blue - 1.0).abs() <= 1e-6, "blue={}", rest.blue);
        assert!((rest.alpha - 1.0).abs() <= 1e-6, "alpha={}", rest.alpha);
        for ch in [rest.red, rest.green, rest.blue, rest.alpha] {
            assert!(ch.is_finite(), "rest channel finite: {ch}");
        }

        let warn = status_color(true).to_srgba();
        assert!(
            warn.red > warn.green && warn.red > warn.blue,
            "warning must differ from white: {warn:?}"
        );
        for ch in [warn.red, warn.green, warn.blue, warn.alpha] {
            assert!(ch.is_finite(), "warn channel finite: {ch}");
        }
        assert_ne!(
            compass_color(true, true).to_srgba(),
            compass_color(false, true).to_srgba(),
            "outside live must differ from inside live"
        );
    }

    #[test]
    fn compass_warn_pulse_color_pulses_bounded_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};

        let rate = COMPASS_WARN_PULSE_RAD_PER_S;
        assert!((rate - 6.0).abs() <= 1e-6, "rate={rate}");
        assert!(rate > 0.0, "rate={rate}");
        let base = status_color(true).to_srgba();
        let crest = COMPASS_WARN_PULSE_COLOR.to_srgba();
        for v in [base.red, base.green, base.blue] {
            assert!(v.is_finite(), "base channel finite: {v}");
        }
        assert!((base.red - 1.0).abs() <= 1e-6, "base red={}", base.red);
        assert!(
            (base.green - 0.35).abs() <= 1e-6,
            "base green={}",
            base.green
        );
        assert!((base.blue - 0.25).abs() <= 1e-6, "base blue={}", base.blue);
        assert!((crest.red - 1.0).abs() <= 1e-6, "crest red={}", crest.red);
        assert!(
            (crest.green - 0.55).abs() <= 1e-6,
            "crest green={}",
            crest.green
        );
        assert!(
            (crest.blue - 0.38).abs() <= 1e-6,
            "crest blue={}",
            crest.blue
        );
        assert!(crest.green > base.green, "crest G must exceed base G");
        assert!(crest.blue > base.blue, "crest B must exceed base B");

        // Non-finite time falls back to the trough warning colour.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = compass_warn_pulse_color(bad).to_srgba();
            for (label, g, w) in [
                ("red", got.red, base.red),
                ("green", got.green, base.green),
                ("blue", got.blue, base.blue),
            ] {
                assert!((g - w).abs() <= 1e-6, "t={bad} {label} got={g} want={w}");
            }
            assert!(
                (got.alpha - 1.0).abs() <= 1e-6,
                "t={bad} alpha={}",
                got.alpha
            );
        }

        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let trough = compass_warn_pulse_color(trough_t).to_srgba();
        for (label, g, w) in [
            ("red", trough.red, base.red),
            ("green", trough.green, base.green),
            ("blue", trough.blue, base.blue),
        ] {
            assert!((g - w).abs() <= 1e-5, "trough {label} got={g} want={w}");
        }
        let crest_t = FRAC_PI_2 / rate;
        let top = compass_warn_pulse_color(crest_t).to_srgba();
        for (label, g, w) in [
            ("red", top.red, crest.red),
            ("green", top.green, crest.green),
            ("blue", top.blue, crest.blue),
        ] {
            assert!((g - w).abs() <= 1e-5, "crest {label} got={g} want={w}");
        }

        // t = 0 -> sin = 0 -> s = 0.5 -> midpoint between base and crest.
        let mid = compass_warn_pulse_color(0.0).to_srgba();
        for (label, g, b, c) in [
            ("red", mid.red, base.red, crest.red),
            ("green", mid.green, base.green, crest.green),
            ("blue", mid.blue, base.blue, crest.blue),
        ] {
            let want = b + (c - b) * 0.5;
            assert!((g - want).abs() <= 1e-5, "t=0 {label} got={g} want={want}");
        }

        // Full-cycle sweep: finite, bounded per channel, opaque, deterministic.
        let period = TAU / rate;
        for i in 0..120 {
            let t = period * i as f32 / 119.0;
            let got = compass_warn_pulse_color(t).to_srgba();
            for (label, g, b, c) in [
                ("red", got.red, base.red, crest.red),
                ("green", got.green, base.green, crest.green),
                ("blue", got.blue, base.blue, crest.blue),
            ] {
                assert!(g.is_finite(), "i={i} t={t} {label} finite: {g}");
                let lo = b.min(c) - 1e-5;
                let hi = b.max(c) + 1e-5;
                assert!(
                    (lo..=hi).contains(&g),
                    "i={i} t={t} {label}={g} range={lo}..={hi}"
                );
            }
            assert!(
                got.alpha.is_finite() && (got.alpha - 1.0).abs() <= 1e-6,
                "i={i} t={t} alpha={}",
                got.alpha
            );
            let again = compass_warn_pulse_color(t).to_srgba();
            assert_eq!(
                got.red.to_bits(),
                again.red.to_bits(),
                "i={i} red deterministic"
            );
            assert_eq!(
                got.green.to_bits(),
                again.green.to_bits(),
                "i={i} green deterministic"
            );
            assert_eq!(
                got.blue.to_bits(),
                again.blue.to_bits(),
                "i={i} blue deterministic"
            );
            assert_eq!(
                got.alpha.to_bits(),
                again.alpha.to_bits(),
                "i={i} alpha deterministic"
            );
        }

        // Periodic with TAU / rate.
        let a = compass_warn_pulse_color(0.31).to_srgba();
        let b = compass_warn_pulse_color(0.31 + period).to_srgba();
        for (label, x, y) in [
            ("red", a.red, b.red),
            ("green", a.green, b.green),
            ("blue", a.blue, b.blue),
        ] {
            assert!((x - y).abs() <= 1e-4, "period {label} got={x} want={y}");
        }
    }

    #[test]
    fn compass_color_at_pulses_warning_only_outside_live() {
        use std::f32::consts::FRAC_PI_2;

        let rate = COMPASS_WARN_PULSE_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let base = status_color(true).to_srgba();
        let crest = COMPASS_WARN_PULSE_COLOR.to_srgba();
        let rest = COMPASS_COLOR.to_srgba();

        // Non-warning combinations stay exactly static compass_color (white).
        for (outside, live) in [(false, true), (true, false), (false, false)] {
            let static_c = compass_color(outside, live).to_srgba();
            assert_eq!(
                static_c.red.to_bits(),
                rest.red.to_bits(),
                "outside={outside} live={live} rests white"
            );
            assert_eq!(
                static_c.green.to_bits(),
                rest.green.to_bits(),
                "outside={outside} live={live} rests white"
            );
            assert_eq!(
                static_c.blue.to_bits(),
                rest.blue.to_bits(),
                "outside={outside} live={live} rests white"
            );
            for t in [0.0f32, 0.31, crest_t, 1.7] {
                let got = compass_color_at(outside, live, t).to_srgba();
                for (label, g, w) in [
                    ("red", got.red, static_c.red),
                    ("green", got.green, static_c.green),
                    ("blue", got.blue, static_c.blue),
                ] {
                    assert!(
                        (g - w).abs() <= 1e-6,
                        "outside={outside} live={live} t={t} {label} got={g} want={w}"
                    );
                }
            }
        }

        // Live outside the zone: crest/trough endpoints match the palette.
        let top = compass_color_at(true, true, crest_t).to_srgba();
        for (label, g, w) in [
            ("red", top.red, crest.red),
            ("green", top.green, crest.green),
            ("blue", top.blue, crest.blue),
        ] {
            assert!((g - w).abs() <= 1e-5, "crest {label} got={g} want={w}");
        }
        let trough = compass_color_at(true, true, trough_t).to_srgba();
        for (label, g, w) in [
            ("red", trough.red, base.red),
            ("green", trough.green, base.green),
            ("blue", trough.blue, base.blue),
        ] {
            assert!((g - w).abs() <= 1e-5, "trough {label} got={g} want={w}");
        }
        // The crest is visibly warmer than the static warning, never just a
        // repackaged constant: green rises by at least 0.1.
        let static_warn = compass_color(true, true).to_srgba();
        assert!(
            top.green - static_warn.green >= 0.1,
            "crest green={} static={}",
            top.green,
            static_warn.green
        );

        // Bounded between base and crest across a full sweep, deterministic.
        let period = std::f32::consts::TAU / rate;
        for i in 0..100 {
            let t = period * i as f32 / 99.0;
            let got = compass_color_at(true, true, t).to_srgba();
            for (label, g, b, c) in [
                ("red", got.red, base.red, crest.red),
                ("green", got.green, base.green, crest.green),
                ("blue", got.blue, base.blue, crest.blue),
            ] {
                assert!(g.is_finite(), "i={i} t={t} {label} finite: {g}");
                let lo = b.min(c) - 1e-5;
                let hi = b.max(c) + 1e-5;
                assert!(
                    (lo..=hi).contains(&g),
                    "i={i} t={t} {label}={g} range={lo}..={hi}"
                );
            }
            let again = compass_color_at(true, true, t).to_srgba();
            assert_eq!(got.red.to_bits(), again.red.to_bits(), "i={i} red");
            assert_eq!(got.green.to_bits(), again.green.to_bits(), "i={i} green");
            assert_eq!(got.blue.to_bits(), again.blue.to_bits(), "i={i} blue");
            assert_eq!(got.alpha.to_bits(), again.alpha.to_bits(), "i={i} alpha");
        }
    }

    #[test]
    fn match_started_only_on_countdown_to_live() {
        assert!(match_started(1, 2), "countdown -> live");
        assert!(!match_started(0, 2), "lobby -> live skips countdown");
        assert!(!match_started(2, 2), "already live");
        assert!(!match_started(1, 1), "still counting down");
        assert!(!match_started(1, 0), "countdown -> lobby");
        assert!(!match_started(2, 1), "live -> countdown");
        assert!(!match_started(0, 0), "lobby -> lobby");
    }

    #[test]
    fn fight_banner_alpha_zero_endpoints_and_non_finite() {
        for t in [0.0f32, -0.0, -0.1, -5.0] {
            assert_eq!(fight_banner_alpha(t, FIGHT_BANNER_S), 0.0, "timer={t}");
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(fight_banner_alpha(bad, FIGHT_BANNER_S), 0.0, "timer={bad}");
            assert_eq!(fight_banner_alpha(1.0, bad), 0.0, "duration={bad}");
        }
        for d in [0.0f32, -0.0, -1.0] {
            assert_eq!(fight_banner_alpha(1.0, d), 0.0, "duration={d}");
        }
        assert_eq!(fight_banner_alpha(f32::NAN, f32::NAN), 0.0);
        assert_eq!(fight_banner_alpha(f32::INFINITY, f32::INFINITY), 0.0);
    }

    #[test]
    fn fight_banner_alpha_full_half_and_monotonic() {
        // Full opacity at the fade start, at full duration and beyond.
        for t in [
            FIGHT_BANNER_FADE_S,
            FIGHT_BANNER_S,
            FIGHT_BANNER_S * 2.0,
            f32::MAX,
        ] {
            let a = fight_banner_alpha(t, FIGHT_BANNER_S);
            assert!((a - 1.0).abs() < 1e-6, "timer={t} alpha={a}");
        }
        // Half opacity halfway through the fade window.
        let half = fight_banner_alpha(FIGHT_BANNER_FADE_S * 0.5, FIGHT_BANNER_S);
        assert!((half - 0.5).abs() < 1e-6, "half={half}");
        // Non-decreasing across the fade window, bounded 0..=1.
        let steps = 64;
        let mut prev = 0.0f32;
        for i in 1..=steps {
            let t = FIGHT_BANNER_FADE_S * i as f32 / steps as f32;
            let a = fight_banner_alpha(t, FIGHT_BANNER_S);
            assert!(a >= prev, "timer {t}: {a} below {prev}");
            assert!((0.0..=1.0).contains(&a), "alpha {a} outside 0..=1");
            prev = a;
        }
        assert!((prev - 1.0).abs() < 1e-6, "end={prev}");
        // Bounded for a sweep of timers/durations including extremes.
        for &t in &[-1.0, 0.0, 0.01, 0.2, 0.35, 0.9, 100.0, f32::MAX] {
            for &d in &[-1.0, 0.0, 0.2, 0.35, 0.9, 100.0, f32::MAX] {
                let a = fight_banner_alpha(t, d);
                assert!((0.0..=1.0).contains(&a), "t={t} d={d} alpha={a}");
            }
        }
        // Short duration caps opacity by duration / FADE.
        let capped = fight_banner_alpha(10.0, FIGHT_BANNER_FADE_S * 0.5);
        assert!((capped - 0.5).abs() < 1e-6, "capped={capped}");
        let capped_short = fight_banner_alpha(FIGHT_BANNER_S, FIGHT_BANNER_FADE_S * 0.25);
        assert!(
            (capped_short - 0.25).abs() < 1e-6,
            "capped_short={capped_short}"
        );
    }

    #[test]
    fn fight_banner_pulse_alpha_breathes_within_fade_envelope() {
        // Constants stay in their documented domain.
        assert_eq!(FIGHT_BANNER_PULSE_MIN, 0.78);
        assert_eq!(FIGHT_BANNER_PULSE_RAD_PER_S, 8.0);
        const {
            assert!(FIGHT_BANNER_PULSE_RAD_PER_S > 0.0);
            assert!(FIGHT_BANNER_PULSE_RAD_PER_S.is_finite());
            assert!(FIGHT_BANNER_PULSE_MIN > 0.0 && FIGHT_BANNER_PULSE_MIN < 1.0);
        }

        // Expired/invalid inputs collapse to exactly zero.
        for timer in [0.0f32, -0.0, -0.1, -5.0] {
            for phase in [0.0f32, 0.3, 1.0, 2.5] {
                assert_eq!(
                    fight_banner_pulse_alpha(timer, FIGHT_BANNER_S, phase),
                    0.0,
                    "timer={timer} t={phase}"
                );
            }
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(fight_banner_pulse_alpha(bad, FIGHT_BANNER_S, 0.3), 0.0);
            assert_eq!(fight_banner_pulse_alpha(1.0, bad, 0.3), 0.0);
        }
        for d in [0.0f32, -0.0, -1.0] {
            assert_eq!(fight_banner_pulse_alpha(1.0, d, 0.3), 0.0, "duration={d}");
        }
        assert_eq!(fight_banner_pulse_alpha(f32::NAN, FIGHT_BANNER_S, 0.3), 0.0);
        assert_eq!(fight_banner_pulse_alpha(1.0, f32::NAN, f32::INFINITY), 0.0);

        let timer = FIGHT_BANNER_S;
        let duration = FIGHT_BANNER_S;
        let base = fight_banner_alpha(timer, duration);
        assert!((base - 1.0).abs() < 1e-6, "base={base}");
        let rate = FIGHT_BANNER_PULSE_RAD_PER_S;

        // Crest: sin = +1 -> full fade envelope.
        let crest_t = 0.5 * std::f32::consts::PI / rate;
        let crest = fight_banner_pulse_alpha(timer, duration, crest_t);
        assert!((crest - base).abs() < 1e-5, "crest={crest} base={base}");

        // Trough: sin = -1 -> minimum breathing factor.
        let trough_t = 1.5 * std::f32::consts::PI / rate;
        let trough = fight_banner_pulse_alpha(timer, duration, trough_t);
        assert!(
            (trough - base * FIGHT_BANNER_PULSE_MIN).abs() < 1e-5,
            "trough={trough} want={}",
            base * FIGHT_BANNER_PULSE_MIN
        );

        // Non-finite t falls back to phase 0.0 (midpoint factor).
        let midpoint = base * (FIGHT_BANNER_PULSE_MIN + (1.0 - FIGHT_BANNER_PULSE_MIN) * 0.5);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let a = fight_banner_pulse_alpha(timer, duration, bad);
            assert!((a - midpoint).abs() < 1e-5, "t={bad} a={a} want={midpoint}");
        }

        // Periodicity in t with TAU / rate.
        let period = std::f32::consts::TAU / rate;
        for probe in [0.0f32, 0.13, 0.4, 1.7, crest_t, trough_t] {
            let a = fight_banner_pulse_alpha(timer, duration, probe);
            let b = fight_banner_pulse_alpha(timer, duration, probe + period);
            assert!((a - b).abs() < 1e-4, "t={probe} a={a} b={b}");
        }

        // Sweep: finite, within the breathing band, deterministic.
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let a = fight_banner_pulse_alpha(timer, duration, t);
            assert!(a.is_finite(), "t={t} a={a}");
            assert!((0.0..=base + 1e-5).contains(&a), "t={t} a={a}");
            assert!(
                (base * FIGHT_BANNER_PULSE_MIN - 1e-5..=base + 1e-5).contains(&a),
                "t={t} a={a}"
            );
            assert_eq!(
                a.to_bits(),
                fight_banner_pulse_alpha(timer, duration, t).to_bits()
            );
        }

        // Fade tail respected halfway through the fade window: envelope 0.5.
        let half_timer = FIGHT_BANNER_FADE_S * 0.5;
        let half_base = fight_banner_alpha(half_timer, duration);
        assert!((half_base - 0.5).abs() < 1e-6, "half_base={half_base}");
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let a = fight_banner_pulse_alpha(half_timer, duration, t);
            assert!(a.is_finite(), "t={t} a={a}");
            assert!((0.0..=0.5 + 1e-5).contains(&a), "t={t} a={a}");
            assert!(
                (half_base * FIGHT_BANNER_PULSE_MIN - 1e-5..=half_base + 1e-5).contains(&a),
                "t={t} a={a}"
            );
        }
    }

    #[test]
    fn fight_banner_pulse_alpha_keeps_fade_envelope_bounds() {
        let timers = [0.9f32, 0.6, 0.35, 0.2, 0.05, 0.0, -0.1, f32::NAN];
        let phases = [0.0f32, 0.4, 1.0, 2.5];
        for timer in timers {
            let base = fight_banner_alpha(timer, FIGHT_BANNER_S);
            for t in phases {
                let a = fight_banner_pulse_alpha(timer, FIGHT_BANNER_S, t);
                assert!(a.is_finite(), "timer={timer} t={t} a={a}");
                assert!(a >= 0.0, "timer={timer} t={t} a={a}");
                assert!(a <= base + 1e-5, "timer={timer} t={t} a={a} base={base}");
                assert_eq!(
                    a.to_bits(),
                    fight_banner_pulse_alpha(timer, FIGHT_BANNER_S, t).to_bits(),
                    "timer={timer} t={t}"
                );
            }
        }
    }

    #[test]
    fn fight_banner_font_size_pops_and_decays() {
        let base = FIGHT_BANNER_BASE_FONT_PX;
        let amp = FIGHT_BANNER_POP_SCALE_AMP;
        let pop_s = FIGHT_BANNER_POP_S;
        let duration = FIGHT_BANNER_S;

        // Constants are sane: finite, positive, within their windows.
        assert!(base.is_finite() && base > 0.0);
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0);
        assert!(pop_s.is_finite() && pop_s > 0.0 && pop_s < duration);
        let fade_s = FIGHT_BANNER_FADE_S;
        assert!(fade_s.is_finite() && fade_s > 0.0);

        // Invalid timer inputs return the base size exactly.
        for timer in [0.0f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                fight_banner_font_size(timer, duration),
                base,
                "timer={timer}"
            );
        }
        // Invalid duration inputs return the base size exactly.
        for bad in [0.0f32, -0.1, f32::NAN, f32::INFINITY] {
            assert_eq!(fight_banner_font_size(0.5, bad), base, "duration={bad}");
        }
        assert_eq!(fight_banner_font_size(f32::NAN, f32::NAN), base);

        // Match start: peak 84 * 1.25 = 105 px.
        let peak = fight_banner_font_size(duration, duration);
        assert!((peak - 105.0).abs() < 1e-4, "match start peak={peak}");
        assert!((peak - base * 1.25).abs() < 1e-4);

        // Halfway through the pop window (elapsed 0.15): factor 1.125 -> 94.5.
        let half = fight_banner_font_size(duration - 0.15, duration);
        assert!((half - 94.5).abs() < 1e-4, "half={half}");
        assert!((half - base * 1.125).abs() < 1e-4);

        // End of the pop window (elapsed 0.3) and later (elapsed 0.6): base.
        let done = fight_banner_font_size(duration - 0.3, duration);
        assert!((done - base).abs() < 1e-4, "done={done}");
        let later = fight_banner_font_size(duration - 0.6, duration);
        assert!((later - base).abs() < 1e-4, "later={later}");

        // timer > duration clamps elapsed to 0 -> peak.
        let over = fight_banner_font_size(1.5, duration);
        assert!((over - 105.0).abs() < 1e-4, "over={over}");

        // Sweep: finite, bounded, non-increasing with elapsed, deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..=90 {
            let elapsed = i as f32 * 0.01;
            let timer = duration - elapsed;
            let a = fight_banner_font_size(timer, duration);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (base - 1e-5..=base * (1.0 + amp) + 1e-5).contains(&a),
                "i={i} a={a}"
            );
            assert!(a <= prev + 1e-6, "i={i} prev={prev} a={a}");
            prev = a;
            assert_eq!(
                a.to_bits(),
                fight_banner_font_size(timer, duration).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn fight_banner_font_size_matches_spawn_base() {
        let base = FIGHT_BANNER_BASE_FONT_PX;
        let amp = FIGHT_BANNER_POP_SCALE_AMP;
        let pop_s = FIGHT_BANNER_POP_S;
        let duration = FIGHT_BANNER_S;

        assert_eq!(base, 84.0);
        assert_eq!(pop_s, 0.3);
        assert_eq!(fight_banner_font_size(0.0, duration), base);
        assert_eq!(fight_banner_font_size(f32::NAN, duration), base);

        let at_start = fight_banner_font_size(duration, duration);
        let mid = fight_banner_font_size(duration - 0.15, duration);
        let end = fight_banner_font_size(duration - 0.3, duration);
        assert!(
            at_start > mid && mid > end,
            "at_start={at_start} mid={mid} end={end}"
        );
        assert!((at_start - 105.0).abs() < 1e-4, "peak={at_start}");
        assert!(
            (base..=base * (1.0 + amp) + 1e-4).contains(&at_start),
            "peak={at_start}"
        );
    }

    #[test]
    fn fight_banner_eased_font_size_settles_quadratically() {
        let base = FIGHT_BANNER_BASE_FONT_PX;
        let amp = FIGHT_BANNER_POP_SCALE_AMP;
        let pop = FIGHT_BANNER_POP_S;
        let dur = FIGHT_BANNER_S;

        assert!((base - 84.0).abs() < 1e-4, "base={base}");
        assert!((amp - 0.25).abs() < 1e-6, "amp={amp}");
        assert!((pop - 0.3).abs() < 1e-6, "pop={pop}");
        assert!((dur - 0.9).abs() < 1e-6, "dur={dur}");

        // Invalid timers with a valid duration return the base size exactly.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.1] {
            assert_eq!(
                fight_banner_font_size_eased(timer, dur),
                base,
                "timer={timer}"
            );
        }
        // Invalid durations with a valid timer return the base size exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.1] {
            assert_eq!(
                fight_banner_font_size_eased(dur * 0.5, bad),
                base,
                "duration={bad}"
            );
        }

        // Arm time and over-armed timers clamp to the same 105 px peak.
        let peak = base * (1.0 + amp);
        for timer in [dur, dur + 1.0] {
            let got = fight_banner_font_size_eased(timer, dur);
            assert!((got - peak).abs() < 1e-3, "timer={timer} got={got}");
            assert!((got - 105.0).abs() < 1e-3, "timer={timer} got={got}");
        }

        // Quadratic ease samples across the pop window.
        let half = fight_banner_font_size_eased(dur - pop * 0.5, dur);
        let want_half = base * (1.0 + amp * 0.25);
        assert!((half - want_half).abs() < 1e-3, "half={half}");
        assert!((half - 89.25).abs() < 1e-3, "half={half}");

        let quarter = fight_banner_font_size_eased(dur - pop * 0.25, dur);
        let want_quarter = base * (1.0 + amp * 0.5625);
        assert!((quarter - want_quarter).abs() < 1e-3, "quarter={quarter}");
        assert!((quarter - 95.8125).abs() < 1e-3, "quarter={quarter}");

        let three_quarter = fight_banner_font_size_eased(dur - pop * 0.75, dur);
        let want_three_quarter = base * (1.0 + amp * 0.0625);
        assert!(
            (three_quarter - want_three_quarter).abs() < 1e-3,
            "three_quarter={three_quarter}"
        );
        assert!(
            (three_quarter - 85.3125).abs() < 1e-3,
            "three_quarter={three_quarter}"
        );

        // Settled: end of pop window, later, and expired timers return base.
        for timer in [dur - pop, 0.1, 0.0] {
            let got = fight_banner_font_size_eased(timer, dur);
            assert!((got - base).abs() < 1e-4, "timer={timer} got={got}");
        }

        // Ascending elapsed sweep: finite, monotone, bounded, inside legacy,
        // deterministic.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let elapsed = pop * 1.5 * i as f32 / 99.0;
            let timer = dur - elapsed;
            let v = fight_banner_font_size_eased(timer, dur);
            assert!(v.is_finite(), "i={i} v={v}");
            assert!(v <= prev + 1e-4, "i={i} prev={prev} v={v}");
            assert!((base - 1e-4..=peak + 1e-4).contains(&v), "i={i} v={v}");
            assert!(
                v <= fight_banner_font_size(timer, dur) + 1e-4,
                "i={i} timer={timer} v={v}"
            );
            prev = v;
            assert_eq!(
                v.to_bits(),
                fight_banner_font_size_eased(timer, dur).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn fight_banner_eased_matches_legacy_at_ends_and_settles_faster() {
        let base = FIGHT_BANNER_BASE_FONT_PX;
        let pop = FIGHT_BANNER_POP_S;
        let dur = FIGHT_BANNER_S;

        // Endpoints share the legacy linear curve exactly (within tolerance).
        for timer in [dur, dur - pop, dur - pop * 2.0, 0.0, -0.1, dur + 1.0] {
            let eased = fight_banner_font_size_eased(timer, dur);
            let legacy = fight_banner_font_size(timer, dur);
            assert!(
                (eased - legacy).abs() < 1e-4,
                "timer={timer} eased={eased} legacy={legacy}"
            );
        }

        // Guarded inputs also agree with legacy on the base size.
        for (timer, duration) in [
            (f32::NAN, dur),
            (f32::INFINITY, dur),
            (f32::NEG_INFINITY, dur),
            (0.0, dur),
            (-0.1, dur),
            (dur * 0.5, f32::NAN),
            (dur * 0.5, f32::INFINITY),
            (dur * 0.5, f32::NEG_INFINITY),
            (dur * 0.5, 0.0),
            (dur * 0.5, -0.1),
        ] {
            let eased = fight_banner_font_size_eased(timer, duration);
            let legacy = fight_banner_font_size(timer, duration);
            assert_eq!(eased, base, "timer={timer} duration={duration}");
            assert!(
                (eased - legacy).abs() < 1e-4,
                "timer={timer} duration={duration} eased={eased} legacy={legacy}"
            );
        }

        // Interior of the pop window settles strictly faster than legacy.
        for frac in [0.25f32, 0.5, 0.75] {
            let timer = dur - pop * frac;
            let eased = fight_banner_font_size_eased(timer, dur);
            let legacy = fight_banner_font_size(timer, dur);
            assert!(
                eased <= legacy - 1e-3,
                "frac={frac} eased={eased} legacy={legacy}"
            );
            assert!(eased >= base - 1e-4, "frac={frac} eased={eased}");
        }

        let probe = dur - pop * 0.3;
        assert_eq!(
            fight_banner_font_size_eased(probe, dur).to_bits(),
            fight_banner_font_size_eased(probe, dur).to_bits()
        );
    }

    #[test]
    fn fight_banner_slide_px_rises_and_guards() {
        let slide = FIGHT_BANNER_SLIDE_PX;
        let total = FIGHT_BANNER_S;
        let pop = FIGHT_BANNER_POP_S;

        assert!((slide - 14.0).abs() < 1e-6, "slide={slide}");
        assert!((total - 0.9).abs() < 1e-6, "total={total}");
        assert!((pop - 0.3).abs() < 1e-6, "pop={pop}");

        // At arm time the banner starts the full slide below rest.
        let arm = fight_banner_slide_px(total, total);
        assert!((arm - slide).abs() < 1e-5, "arm={arm}");

        // Halfway through the pop window the slide is half spent.
        let half = fight_banner_slide_px(total - pop * 0.5, total);
        assert!((half - slide * 0.5).abs() < 1e-5, "half={half}");

        // Settled at the end of the pop window.
        let done = fight_banner_slide_px(total - pop, total);
        assert!((done - 0.0).abs() < 1e-5, "done={done}");

        // Expired, negative and non-finite timers are settled at 0.
        for timer in [
            0.0f32,
            0.2,
            total - pop,
            total - pop - 0.3,
            -0.3,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let got = fight_banner_slide_px(timer, total);
            assert!((got - 0.0).abs() < 1e-5, "timer={timer} got={got}");
        }

        // Timers past the duration clamp at the full slide offset.
        let over = fight_banner_slide_px(total + 1.0, total);
        assert!((over - slide).abs() < 1e-5, "over={over}");

        // Invalid durations are settled at 0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -1.0] {
            let got = fight_banner_slide_px(0.5, bad);
            assert_eq!(got, 0.0, "duration={bad}");
        }

        // Ascending sweep: finite, bounded, deterministic, non-decreasing as
        // the timer grows toward arm.
        let mut prev = f32::NEG_INFINITY;
        for i in 0..=99 {
            let timer = total * i as f32 / 99.0;
            let got = fight_banner_slide_px(timer, total);
            assert!(got.is_finite(), "i={i} got={got}");
            assert!((0.0..=slide + 1e-5).contains(&got), "i={i} got={got}");
            assert!(prev <= got + 1e-6, "i={i} prev={prev} got={got}");
            prev = got;
            assert_eq!(
                got.to_bits(),
                fight_banner_slide_px(timer, total).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn fight_banner_slide_px_syncs_with_pop_window() {
        let slide = FIGHT_BANNER_SLIDE_PX;
        let pop = FIGHT_BANNER_POP_S;
        let total = FIGHT_BANNER_S;
        let base = FIGHT_BANNER_BASE_FONT_PX;
        let amp = FIGHT_BANNER_POP_SCALE_AMP;

        for f in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let timer = total - pop * f;
            let got = fight_banner_slide_px(timer, total);
            let want = slide * (1.0 - f);
            assert!(
                (got - want).abs() < 1e-5,
                "f={f} timer={timer} got={got} want={want}"
            );
            assert_eq!(
                got.to_bits(),
                fight_banner_slide_px(timer, total).to_bits(),
                "f={f}"
            );
        }

        // At arm the font pop peaks while the slide is full.
        let arm_timer = total;
        let arm_font = fight_banner_font_size(arm_timer, total);
        assert!(
            (arm_font - base * (1.0 + amp)).abs() < 1e-4,
            "arm_font={arm_font}"
        );
        assert!((arm_font - 105.0).abs() < 1e-4, "arm_font={arm_font}");
        let arm_slide = fight_banner_slide_px(arm_timer, total);
        assert!((arm_slide - slide).abs() < 1e-5, "arm_slide={arm_slide}");

        // Pop and slide settle together at the end of FIGHT_BANNER_POP_S.
        let end_timer = total - pop;
        let end_font = fight_banner_font_size(end_timer, total);
        assert!((end_font - base).abs() < 1e-5, "end_font={end_font}");
        assert!((end_font - 84.0).abs() < 1e-5, "end_font={end_font}");
        let end_slide = fight_banner_slide_px(end_timer, total);
        assert!((end_slide - 0.0).abs() < 1e-5, "end_slide={end_slide}");

        // Midway through the window: 7 px slide, 94.5 px font.
        let mid_timer = total - pop * 0.5;
        let mid_slide = fight_banner_slide_px(mid_timer, total);
        assert!((mid_slide - 7.0).abs() < 1e-5, "mid_slide={mid_slide}");
        let mid_font = fight_banner_font_size(mid_timer, total);
        assert!((mid_font - 94.5).abs() < 1e-4, "mid_font={mid_font}");
    }

    #[test]
    fn fight_banner_exit_px_lifts_and_guards() {
        let exit = FIGHT_BANNER_EXIT_PX;
        let fade = FIGHT_BANNER_FADE_S;
        let ttl = FIGHT_BANNER_S;

        assert!((exit - 6.0).abs() < 1e-6, "exit={exit}");
        assert!((fade - 0.35).abs() < 1e-6, "fade={fade}");
        assert!((ttl - 0.9).abs() < 1e-6, "ttl={ttl}");
        assert!(exit > 0.0 && exit <= 12.0, "exit={exit}");
        assert!(fade > 0.0 && fade < ttl, "fade={fade} ttl={ttl}");

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(fight_banner_exit_px(bad), 0.0, "timer={bad}");
        }

        // Resting height while alive and right at the start of the fade tail.
        for timer in [ttl, 0.6, fade + 0.2, fade] {
            let got = fight_banner_exit_px(timer);
            assert!(got.abs() < 1e-6, "timer={timer} got={got}");
        }

        // Full upward drift at expiry and clamped for negative timers.
        let zero = fight_banner_exit_px(0.0);
        assert!((zero - exit).abs() < 1e-5, "zero={zero}");
        let neg = fight_banner_exit_px(-0.4);
        assert!((neg - exit).abs() < 1e-5, "neg={neg}");

        // Linear drift through the fade tail.
        let q3 = fight_banner_exit_px(fade * 0.75);
        assert!((q3 - exit * 0.25).abs() < 1e-5, "q3={q3}");
        let half = fight_banner_exit_px(fade * 0.5);
        assert!((half - exit * 0.5).abs() < 1e-5, "half={half}");
        let q1 = fight_banner_exit_px(fade * 0.25);
        assert!((q1 - exit * 0.75).abs() < 1e-5, "q1={q1}");

        // Ascending sweep over the banner lifetime: finite, bounded,
        // non-increasing as the timer grows, deterministic.
        let mut prev = fight_banner_exit_px(0.0);
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let a = fight_banner_exit_px(timer);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (0.0..=exit + 1e-5).contains(&a),
                "i={i} timer={timer} a={a}"
            );
            assert!(prev >= a - 1e-6, "i={i} timer={timer} prev={prev} a={a}");
            assert_eq!(a.to_bits(), fight_banner_exit_px(timer).to_bits(), "i={i}");
            prev = a;
        }
    }

    #[test]
    fn fight_banner_exit_px_composes_with_slide_in() {
        let exit = FIGHT_BANNER_EXIT_PX;
        let ttl = FIGHT_BANNER_S;
        let fade = FIGHT_BANNER_FADE_S;
        let pop = FIGHT_BANNER_POP_S;
        let slide_px = FIGHT_BANNER_SLIDE_PX;

        // The slide-in pop window ends before the fade tail starts, so the
        // settle rise and the upward exit drift never overlap.
        assert!(ttl - pop > fade, "ttl={ttl} pop={pop} fade={fade}");

        // At arm: full slide below rest, no exit drift yet (positive Y =
        // below rest).
        let arm_slide = fight_banner_slide_px(ttl, ttl);
        let arm_exit = fight_banner_exit_px(ttl);
        let arm_combined = arm_slide - arm_exit;
        assert!((arm_slide - slide_px).abs() < 1e-5, "arm_slide={arm_slide}");
        assert!(arm_exit.abs() < 1e-6, "arm_exit={arm_exit}");
        assert!(
            (arm_combined - slide_px).abs() < 1e-5,
            "arm_combined={arm_combined}"
        );

        // At pop end: settled at rest, still no exit drift.
        let end_timer = ttl - pop;
        let end_slide = fight_banner_slide_px(end_timer, ttl);
        let end_exit = fight_banner_exit_px(end_timer);
        let end_combined = end_slide - end_exit;
        assert!(end_slide.abs() < 1e-5, "end_slide={end_slide}");
        assert!(end_exit.abs() < 1e-6, "end_exit={end_exit}");
        assert!(end_combined.abs() < 1e-5, "end_combined={end_combined}");

        // Mid-life: resting at 0 with no drift.
        let mid_slide = fight_banner_slide_px(0.5, ttl);
        let mid_exit = fight_banner_exit_px(0.5);
        let mid_combined = mid_slide - mid_exit;
        assert!(mid_slide.abs() < 1e-5, "mid_slide={mid_slide}");
        assert!(mid_exit.abs() < 1e-6, "mid_exit={mid_exit}");
        assert!(mid_combined.abs() < 1e-5, "mid_combined={mid_combined}");

        // Fade start: still at rest with no drift.
        let fade_slide = fight_banner_slide_px(fade, ttl);
        let fade_exit = fight_banner_exit_px(fade);
        let fade_combined = fade_slide - fade_exit;
        assert!(fade_slide.abs() < 1e-5, "fade_slide={fade_slide}");
        assert!(fade_exit.abs() < 1e-6, "fade_exit={fade_exit}");
        assert!(fade_combined.abs() < 1e-5, "fade_combined={fade_combined}");

        // Mid-fade: slide is settled, exit drift is half, combined is
        // negative Y (upward drift).
        let half_timer = fade * 0.5;
        let half_slide = fight_banner_slide_px(half_timer, ttl);
        let half_exit = fight_banner_exit_px(half_timer);
        let half_combined = half_slide - half_exit;
        assert!(half_slide.abs() < 1e-6, "half_slide={half_slide}");
        assert!(
            (half_exit - exit * 0.5).abs() < 1e-5,
            "half_exit={half_exit}"
        );
        assert!(
            (half_combined - (-exit * 0.5)).abs() < 1e-5,
            "half_combined={half_combined}"
        );

        // Expiry: full upward drift.
        let zero_slide = fight_banner_slide_px(0.0, ttl);
        let zero_exit = fight_banner_exit_px(0.0);
        let zero_combined = zero_slide - zero_exit;
        assert!(zero_slide.abs() < 1e-5, "zero_slide={zero_slide}");
        assert!((zero_exit - exit).abs() < 1e-5, "zero_exit={zero_exit}");
        assert!(
            (zero_combined - (-exit)).abs() < 1e-5,
            "zero_combined={zero_combined}"
        );

        // Full-lifetime sweep of the composed translation: finite and
        // deterministic, ending at the full upward exit drift.
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let combined = fight_banner_slide_px(timer, ttl) - fight_banner_exit_px(timer);
            assert!(combined.is_finite(), "i={i} combined={combined}");
            let again = fight_banner_slide_px(timer, ttl) - fight_banner_exit_px(timer);
            assert_eq!(combined.to_bits(), again.to_bits(), "i={i}");
            if timer == 0.0 {
                assert!((combined - (-exit)).abs() < 1e-5, "combined={combined}");
            }
        }
    }

    #[test]
    fn fight_banner_exit_shrink_scale_recedes_in_fade_and_guards() {
        let frac = FIGHT_BANNER_EXIT_SHRINK_FRAC;
        let fade = FIGHT_BANNER_FADE_S;
        let ttl = FIGHT_BANNER_S;
        assert!((frac - 0.10).abs() < 1e-6, "frac={frac}");
        assert!((fade - 0.35).abs() < 1e-6, "fade={fade}");
        assert!((ttl - 0.9).abs() < 1e-6, "ttl={ttl}");
        assert!(frac > 0.0 && frac < 0.5, "frac={frac}");
        assert!(fade > 0.0 && fade < ttl, "fade={fade} ttl={ttl}");

        // Non-finite timers never shrink.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(fight_banner_exit_shrink_scale(bad), 1.0, "timer={bad}");
        }
        // Full size while alive and right at the start of the fade tail.
        for timer in [ttl, 0.6, fade + 0.2, fade] {
            let got = fight_banner_exit_shrink_scale(timer);
            assert!((got - 1.0).abs() < 1e-6, "timer={timer} got={got}");
        }
        // Expiry and negative timers clamp at the full recede.
        let zero = fight_banner_exit_shrink_scale(0.0);
        assert!((zero - (1.0 - frac)).abs() < 1e-5, "zero={zero}");
        let neg = fight_banner_exit_shrink_scale(-0.3);
        assert!((neg - (1.0 - frac)).abs() < 1e-5, "neg={neg}");
        // Linear recede through the fade tail: 75% remaining -> 25% shrunk.
        let q3 = fight_banner_exit_shrink_scale(fade * 0.75);
        assert!((q3 - (1.0 - frac * 0.25)).abs() < 1e-5, "q3={q3}");
        let half = fight_banner_exit_shrink_scale(fade * 0.5);
        assert!((half - (1.0 - frac * 0.5)).abs() < 1e-5, "half={half}");
        let q1 = fight_banner_exit_shrink_scale(fade * 0.25);
        assert!((q1 - (1.0 - frac * 0.75)).abs() < 1e-5, "q1={q1}");

        // Ascending sweep: finite, bounded, deterministic and non-decreasing
        // as timer grows (shrink eases off as the timer rises).
        let mut prev = fight_banner_exit_shrink_scale(0.0);
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let a = fight_banner_exit_shrink_scale(timer);
            assert!(a.is_finite(), "i={i} a={a}");
            assert!(
                (1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&a),
                "i={i} timer={timer} a={a}"
            );
            if i > 0 {
                assert!(prev <= a + 1e-6, "i={i} prev={prev} a={a}");
            }
            prev = a;
            assert_eq!(
                a.to_bits(),
                fight_banner_exit_shrink_scale(timer).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn fight_banner_exit_shrink_scale_composes_with_font_pop() {
        let base = FIGHT_BANNER_BASE_FONT_PX;
        let amp = FIGHT_BANNER_POP_SCALE_AMP;
        let frac = FIGHT_BANNER_EXIT_SHRINK_FRAC;
        let fade = FIGHT_BANNER_FADE_S;
        let ttl = FIGHT_BANNER_S;
        let pop = FIGHT_BANNER_POP_S;
        // The arming size pop settles before the fade tail begins.
        assert!(ttl - pop > fade, "ttl={ttl} pop={pop} fade={fade}");

        let size =
            |timer: f32| fight_banner_font_size(timer, ttl) * fight_banner_exit_shrink_scale(timer);
        assert!(
            (size(ttl) - base * (1.0 + amp)).abs() < 1e-3,
            "arm={}",
            size(ttl)
        );
        assert!(
            (size(ttl - pop) - base).abs() < 1e-4,
            "pop_end={}",
            size(ttl - pop)
        );
        assert!(
            (size(fade) - base).abs() < 1e-4,
            "fade_start={}",
            size(fade)
        );
        assert!(
            (size(fade * 0.5) - base * (1.0 - frac * 0.5)).abs() < 1e-4,
            "mid_fade={}",
            size(fade * 0.5)
        );
        assert!(
            (size(0.0) - base * (1.0 - frac)).abs() < 1e-4,
            "expiry={}",
            size(0.0)
        );

        let peak = base * (1.0 + amp);
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let s = size(timer);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!(
                (base * (1.0 - frac) - 1e-4..=peak + 1e-4).contains(&s),
                "i={i} timer={timer} s={s}"
            );
            assert_eq!(s.to_bits(), size(timer).to_bits(), "i={i} timer={timer}");
            // During the fade tail the size shrinks as the timer falls, i.e.
            // it is non-decreasing as the timer grows.
            if i > 0 && timer <= fade {
                let prev = size(ttl * (i - 1) as f32 / 100.0);
                assert!(prev <= s + 1e-6, "i={i} timer={timer} prev={prev} s={s}");
            }
        }
    }

    #[test]
    fn fight_banner_tint_at_breathes_and_guards() {
        let base = FIGHT_BANNER_RGB;
        let crest = FIGHT_BANNER_TINT_CREST_RGB;
        let mid = [1.0f32, 0.905, 0.46];
        let rate = FIGHT_BANNER_PULSE_RAD_PER_S;
        let expected_base = [1.0f32, 0.85, 0.3];
        let expected_crest = [1.0f32, 0.96, 0.62];

        for (c, (b, e)) in base.iter().zip(expected_base.iter()).enumerate() {
            assert!((b - e).abs() < 1e-6, "base[{c}]={b} want={e}");
            assert!(b.is_finite() && (0.0..=1.0).contains(b), "base[{c}]={b}");
        }
        for (c, (v, e)) in crest.iter().zip(expected_crest.iter()).enumerate() {
            assert!((v - e).abs() < 1e-6, "crest[{c}]={v} want={e}");
            assert!(v.is_finite() && (0.0..=1.0).contains(v), "crest[{c}]={v}");
        }
        assert!(crest[1] > base[1], "crest G {} base {}", crest[1], base[1]);
        assert!(crest[2] > base[2], "crest B {} base {}", crest[2], base[2]);
        assert!((crest[0] - base[0]).abs() < 1e-6);
        assert!((rate - 8.0).abs() < 1e-6, "rate={rate}");

        let close3 = |got: [f32; 3], want: [f32; 3], tol: f32, label: &str| {
            for (c, (g, w)) in got.iter().zip(want.iter()).enumerate() {
                assert!((g - w).abs() < tol, "{label} c={c} got={g} want={w}");
            }
        };

        // t = 0 -> sin = 0 -> s = 0.5 -> midpoint.
        close3(fight_banner_tint_at(0.0), mid, 1e-5, "t=0");
        // sin = 1 -> s = 1 -> crest.
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        close3(fight_banner_tint_at(crest_t), crest, 1e-5, "crest");
        // sin = -1 -> s = 0 -> base (trough).
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        close3(fight_banner_tint_at(trough_t), base, 1e-5, "trough");
        // Half a period later sin = 0 again -> midpoint.
        let half_t = std::f32::consts::PI / rate;
        close3(fight_banner_tint_at(half_t), mid, 1e-5, "half period");

        // Non-finite time returns the base tint exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let tint = fight_banner_tint_at(bad);
            for (c, (g, b)) in tint.iter().zip(base.iter()).enumerate() {
                assert_eq!(g.to_bits(), b.to_bits(), "t={bad} c={c}");
            }
        }

        // Periodic with TAU / rate.
        let period = std::f32::consts::TAU / rate;
        for t in [0.05f32, 0.2, 0.5] {
            let a = fight_banner_tint_at(t);
            let b = fight_banner_tint_at(t + period);
            for (c, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                assert!((x - y).abs() < 1e-4, "period t={t} c={c} a={x} b={y}");
            }
        }

        // Sweep one full cycle: finite, bounded per channel, deterministic.
        for i in 0..=100 {
            let t = period * i as f32 / 100.0;
            let tint = fight_banner_tint_at(t);
            assert!(
                tint.iter().all(|v| v.is_finite()),
                "i={i} t={t} tint={tint:?}"
            );
            for (c, ((v, b), cr)) in tint.iter().zip(base.iter()).zip(crest.iter()).enumerate() {
                let lo = b.min(*cr) - 1e-5;
                let hi = b.max(*cr) + 1e-5;
                assert!(
                    (lo..=hi).contains(v),
                    "i={i} t={t} c={c} v={v} range={lo}..={hi}"
                );
            }
            assert_eq!(
                tint.map(f32::to_bits),
                fight_banner_tint_at(t).map(f32::to_bits),
                "i={i} t={t}"
            );
        }
    }

    #[test]
    fn banner_color_at_composes_tint_and_alpha_guards() {
        let timers = [0.0f32, -0.1, f32::NAN, 0.3, ZONE_BANNER_S];
        let phases = [0.0f32, 0.2, f32::NAN, f32::INFINITY];

        // Zone banner: RGB is the tint breath, alpha is the pulse alpha.
        for timer in timers {
            for t in phases {
                let c = zone_banner_color_at(timer, ZONE_BANNER_S, t);
                let s = c.to_srgba();
                let tint = zone_banner_tint_at(t);
                let want_alpha = zone_banner_pulse_alpha(timer, ZONE_BANNER_S, t);
                for (c, (ch, want)) in [s.red, s.green, s.blue]
                    .into_iter()
                    .zip(tint.iter().copied())
                    .enumerate()
                {
                    assert!(
                        (ch - want).abs() < 1e-5,
                        "zone rgb timer={timer} t={t} c={c} ch={ch} want={want}"
                    );
                }
                assert!(
                    (s.alpha - want_alpha).abs() < 1e-6,
                    "zone alpha timer={timer} t={t} alpha={} want={want_alpha}",
                    s.alpha
                );
                if timer <= 0.0 {
                    assert_eq!(s.alpha, 0.0, "zone hidden timer={timer} t={t}");
                }
                for ch in [s.red, s.green, s.blue, s.alpha] {
                    assert!(
                        ch.is_finite() && (0.0..=1.0).contains(&ch),
                        "zone channel timer={timer} t={t} ch={ch}"
                    );
                }
                let again = zone_banner_color_at(timer, ZONE_BANNER_S, t).to_srgba();
                assert_eq!(
                    [
                        s.red.to_bits(),
                        s.green.to_bits(),
                        s.blue.to_bits(),
                        s.alpha.to_bits()
                    ],
                    [
                        again.red.to_bits(),
                        again.green.to_bits(),
                        again.blue.to_bits(),
                        again.alpha.to_bits()
                    ],
                    "zone deterministic timer={timer} t={t}"
                );
            }
        }

        // Fight banner: same composition, with the fight pulse rate.
        let fight_timers = [0.0f32, -0.1, f32::NAN, 0.3, FIGHT_BANNER_S];
        for timer in fight_timers {
            for t in phases {
                let c = fight_banner_color_at(timer, FIGHT_BANNER_S, t);
                let s = c.to_srgba();
                let tint = fight_banner_tint_at(t);
                let want_alpha = fight_banner_pulse_alpha(timer, FIGHT_BANNER_S, t);
                for (c, (ch, want)) in [s.red, s.green, s.blue]
                    .into_iter()
                    .zip(tint.iter().copied())
                    .enumerate()
                {
                    assert!(
                        (ch - want).abs() < 1e-5,
                        "fight rgb timer={timer} t={t} c={c} ch={ch} want={want}"
                    );
                }
                assert!(
                    (s.alpha - want_alpha).abs() < 1e-6,
                    "fight alpha timer={timer} t={t} alpha={} want={want_alpha}",
                    s.alpha
                );
                if timer <= 0.0 {
                    assert_eq!(s.alpha, 0.0, "fight hidden timer={timer} t={t}");
                }
                for ch in [s.red, s.green, s.blue, s.alpha] {
                    assert!(
                        ch.is_finite() && (0.0..=1.0).contains(&ch),
                        "fight channel timer={timer} t={t} ch={ch}"
                    );
                }
                let again = fight_banner_color_at(timer, FIGHT_BANNER_S, t).to_srgba();
                assert_eq!(
                    [
                        s.red.to_bits(),
                        s.green.to_bits(),
                        s.blue.to_bits(),
                        s.alpha.to_bits()
                    ],
                    [
                        again.red.to_bits(),
                        again.green.to_bits(),
                        again.blue.to_bits(),
                        again.alpha.to_bits()
                    ],
                    "fight deterministic timer={timer} t={t}"
                );
            }
        }

        // At full lifetime on the pulse crest the fight banner shows the
        // crest tint with the pulse alpha.
        let crest_t = std::f32::consts::FRAC_PI_2 / FIGHT_BANNER_PULSE_RAD_PER_S;
        let crest_color = fight_banner_color_at(FIGHT_BANNER_S, FIGHT_BANNER_S, crest_t).to_srgba();
        for (c, (ch, want)) in [crest_color.red, crest_color.green, crest_color.blue]
            .into_iter()
            .zip(FIGHT_BANNER_TINT_CREST_RGB.iter().copied())
            .enumerate()
        {
            assert!(
                (ch - want).abs() < 1e-5,
                "fight crest c={c} ch={ch} want={want}"
            );
        }
        let want_alpha = fight_banner_pulse_alpha(FIGHT_BANNER_S, FIGHT_BANNER_S, crest_t);
        assert!(
            (crest_color.alpha - want_alpha).abs() < 1e-6,
            "fight crest alpha={} want={want_alpha}",
            crest_color.alpha
        );
    }

    /// Channel-wise sRGB comparison within `tol` (all four channels).
    fn ammo_srgba_close(a: Color, b: Color, tol: f32) -> bool {
        let (a, b) = (a.to_srgba(), b.to_srgba());
        (a.red - b.red).abs() <= tol
            && (a.green - b.green).abs() <= tol
            && (a.blue - b.blue).abs() <= tol
            && (a.alpha - b.alpha).abs() <= tol
    }

    /// Channel midpoint between the deep-red base and the bright pulse peak.
    fn ammo_low_midpoint() -> Color {
        let lo = AMMO_LOW_COLOR.to_srgba();
        let hi = AMMO_LOW_PULSE_COLOR.to_srgba();
        Color::srgb(
            (lo.red + hi.red) * 0.5,
            (lo.green + hi.green) * 0.5,
            (lo.blue + hi.blue) * 0.5,
        )
    }

    #[test]
    fn ammo_color_reloading_is_amber_for_any_flags_and_t() {
        for &(low, alive) in &[(false, false), (false, true), (true, false), (true, true)] {
            for &t in &[0.0f32, 0.3, 7.0, 1234.5, f32::NAN, f32::INFINITY] {
                assert_eq!(
                    ammo_color(true, low, alive, t),
                    AMMO_RELOAD_COLOR,
                    "reloading low={low} alive={alive} t={t}"
                );
            }
        }
        // Reloading amber is distinct from both ends of the warning pulse.
        assert_ne!(AMMO_RELOAD_COLOR, AMMO_LOW_COLOR);
        assert_ne!(AMMO_RELOAD_COLOR, AMMO_LOW_PULSE_COLOR);
    }

    #[test]
    fn ammo_color_normal_and_dead_are_white() {
        for &t in &[
            0.0f32,
            0.5,
            7.0,
            -12.0,
            1.0e9,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(ammo_color(false, false, true, t), Color::WHITE, "t={t}");
            assert_eq!(ammo_color(false, false, false, t), Color::WHITE, "t={t}");
            assert_eq!(
                ammo_color(false, true, false, t),
                Color::WHITE,
                "low but dead t={t}"
            );
        }
    }

    #[test]
    fn ammo_color_low_pulse_hits_midpoint_peak_and_trough() {
        let mid = ammo_low_midpoint();
        // t = 0: sin = 0 -> s = 0.5 -> channel midpoint.
        let zero = ammo_color(false, true, true, 0.0);
        assert!(
            ammo_srgba_close(zero, mid, 1e-4),
            "t=0 got {zero:?} want {mid:?}"
        );
        // sin = 1 -> s = 1 -> bright warning-red peak.
        let peak_t = std::f32::consts::FRAC_PI_2 / AMMO_PULSE_RAD_PER_S;
        let peak = ammo_color(false, true, true, peak_t);
        assert!(
            ammo_srgba_close(peak, AMMO_LOW_PULSE_COLOR, 1e-4),
            "peak t={peak_t} got {peak:?}"
        );
        // sin = -1 -> s = 0 -> deep-red base.
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / AMMO_PULSE_RAD_PER_S;
        let trough = ammo_color(false, true, true, trough_t);
        assert!(
            ammo_srgba_close(trough, AMMO_LOW_COLOR, 1e-4),
            "trough t={trough_t} got {trough:?}"
        );
        // One full period later the same extremes come around again.
        let period = 2.0 * std::f32::consts::PI / AMMO_PULSE_RAD_PER_S;
        let peak_again = ammo_color(false, true, true, peak_t + period);
        assert!(
            ammo_srgba_close(peak_again, AMMO_LOW_PULSE_COLOR, 1e-4),
            "period peak got {peak_again:?}"
        );
        let trough_again = ammo_color(false, true, true, trough_t + period);
        assert!(
            ammo_srgba_close(trough_again, AMMO_LOW_COLOR, 1e-4),
            "period trough got {trough_again:?}"
        );
    }

    #[test]
    fn ammo_color_low_pulse_is_bounded_and_smooth_over_a_cycle() {
        let lo = AMMO_LOW_COLOR.to_srgba();
        let hi = AMMO_LOW_PULSE_COLOR.to_srgba();
        let steps = 256;
        let cycle = 2.0 * std::f32::consts::PI / AMMO_PULSE_RAD_PER_S;
        let mut min_green = f32::INFINITY;
        let mut max_green = f32::NEG_INFINITY;
        let mut prev = ammo_color(false, true, true, 0.0).to_srgba();
        for i in 1..=steps {
            let t = cycle * i as f32 / steps as f32;
            let c = ammo_color(false, true, true, t).to_srgba();
            for (ch, (a, b)) in [
                (c.red, (lo.red, hi.red)),
                (c.green, (lo.green, hi.green)),
                (c.blue, (lo.blue, hi.blue)),
            ] {
                assert!(
                    ch.is_finite() && ch >= a - 1e-4 && ch <= b + 1e-4,
                    "t={t} channel {ch} outside {a}..{b}"
                );
            }
            // Smooth: a 256-step cycle never jumps by more than a few percent.
            assert!(
                (c.red - prev.red).abs() < 0.05
                    && (c.green - prev.green).abs() < 0.05
                    && (c.blue - prev.blue).abs() < 0.05,
                "t={t} jump {prev:?} -> {c:?}"
            );
            min_green = min_green.min(c.green);
            max_green = max_green.max(c.green);
            prev = c;
        }
        // The green channel swings the full 0.28..0.48 range: clearly visible.
        assert!(
            (max_green - min_green - (hi.green - lo.green)).abs() < 0.02,
            "green swing {min_green}..{max_green}"
        );
    }

    #[test]
    fn ammo_color_non_finite_t_rests_at_midpoint() {
        let mid = ammo_low_midpoint();
        // Non-finite t is treated as 0.0 -> sin(0) = 0 -> s = 0.5 -> midpoint.
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = ammo_color(false, true, true, t);
            assert!(
                ammo_srgba_close(c, mid, 1e-4),
                "t={t} got {c:?} want midpoint {mid:?}"
            );
            let s = c.to_srgba();
            for ch in [s.red, s.green, s.blue, s.alpha] {
                assert!(ch.is_finite(), "t={t} channel not finite: {ch}");
            }
        }
        // Midpoint really sits between the two ends and stays red-dominant.
        assert!(ammo_srgba_close(
            ammo_color(false, true, true, 0.0),
            mid,
            1e-4
        ));
        assert!(mid.to_srgba().red > mid.to_srgba().green);
        assert!(AMMO_LOW_COLOR.to_srgba().red > AMMO_LOW_COLOR.to_srgba().green);
        assert!(AMMO_LOW_PULSE_COLOR.to_srgba().red > AMMO_LOW_PULSE_COLOR.to_srgba().green);
    }

    #[test]
    fn ammo_sub_color_syncs_with_ammo_state() {
        // Reloading amber wins over every other flag and t.
        for &(low, alive) in &[(false, true), (true, true), (true, false)] {
            for &t in &[0.0f32, 0.3, 2.0] {
                let c = ammo_sub_color(true, low, alive, t);
                assert!(
                    ammo_srgba_close(c, AMMO_RELOAD_COLOR, 1e-6),
                    "reloading low={low} alive={alive} t={t} got {c:?}"
                );
            }
        }

        // Low ammo + alive + not reloading: midpoint at t = 0, crest at
        // sin = 1, trough at sin = -1.
        let mid = ammo_low_midpoint();
        let zero = ammo_sub_color(false, true, true, 0.0);
        assert!(
            ammo_srgba_close(zero, mid, 1e-4),
            "t=0 got {zero:?} want midpoint {mid:?}"
        );
        let crest_t = 0.5 * std::f32::consts::PI / AMMO_PULSE_RAD_PER_S;
        let crest = ammo_sub_color(false, true, true, crest_t);
        assert!(
            ammo_srgba_close(crest, AMMO_LOW_PULSE_COLOR, 1e-4),
            "crest t={crest_t} got {crest:?}"
        );
        let trough_t = 1.5 * std::f32::consts::PI / AMMO_PULSE_RAD_PER_S;
        let trough = ammo_sub_color(false, true, true, trough_t);
        assert!(
            ammo_srgba_close(trough, AMMO_LOW_COLOR, 1e-4),
            "trough t={trough_t} got {trough:?}"
        );

        // Non-finite t rests at the midpoint.
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = ammo_sub_color(false, true, true, t);
            assert!(
                ammo_srgba_close(c, mid, 1e-4),
                "t={t} got {c:?} want midpoint {mid:?}"
            );
        }

        // Pulse matches the big ammo counter channel-for-channel.
        for &t in &[0.0f32, 0.1, 0.4, 0.9, 1.7] {
            let sub = ammo_sub_color(false, true, true, t);
            let big = ammo_color(false, true, true, t);
            assert!(
                ammo_srgba_close(sub, big, 1e-5),
                "t={t} sub {sub:?} vs counter {big:?}"
            );
        }

        // Not low, or dead: resting cool grey-blue.
        for &t in &[0.0f32, 0.3, 2.0, f32::NAN, f32::INFINITY] {
            let not_low = ammo_sub_color(false, false, true, t);
            assert!(
                ammo_srgba_close(not_low, AMMO_SUB_COLOR, 1e-6),
                "not low t={t} got {not_low:?}"
            );
            let dead_low = ammo_sub_color(false, true, false, t);
            assert!(
                ammo_srgba_close(dead_low, AMMO_SUB_COLOR, 1e-6),
                "dead low t={t} got {dead_low:?}"
            );
            let dead = ammo_sub_color(false, false, false, t);
            assert!(
                ammo_srgba_close(dead, AMMO_SUB_COLOR, 1e-6),
                "dead t={t} got {dead:?}"
            );
        }

        // Every branch stays opaque, finite and deterministic.
        for &(reloading, low, alive) in &[
            (true, false, true),
            (true, true, true),
            (true, true, false),
            (false, true, true),
            (false, false, true),
            (false, true, false),
            (false, false, false),
        ] {
            for &t in &[0.0f32, 0.4, 1.7, f32::NAN, f32::NEG_INFINITY] {
                let a = ammo_sub_color(reloading, low, alive, t);
                let b = ammo_sub_color(reloading, low, alive, t);
                assert_eq!(
                    a, b,
                    "non-deterministic r={reloading} low={low} alive={alive} t={t}"
                );
                let s = a.to_srgba();
                assert!(
                    (s.alpha - 1.0).abs() <= 1e-6,
                    "alpha r={reloading} low={low} alive={alive} t={t}: {s:?}"
                );
                for ch in [s.red, s.green, s.blue] {
                    assert!(
                        ch.is_finite(),
                        "non-finite channel r={reloading} low={low} alive={alive} t={t}: {ch}"
                    );
                }
            }
        }
    }

    #[test]
    fn ammo_sub_color_constants_match_spawn() {
        let sub = AMMO_SUB_COLOR.to_srgba();
        let (r, g, b) = (0.8f32, 0.85f32, 0.9f32);
        assert!((sub.red - r).abs() <= 1e-6, "red {}", sub.red);
        assert!((sub.green - g).abs() <= 1e-6, "green {}", sub.green);
        assert!((sub.blue - b).abs() <= 1e-6, "blue {}", sub.blue);
        assert!((sub.alpha - 1.0).abs() <= 1e-6, "alpha {}", sub.alpha);

        assert!(
            !ammo_srgba_close(AMMO_SUB_COLOR, AMMO_RELOAD_COLOR, 1e-6),
            "subline resting colour matches reload amber"
        );
        assert!(
            !ammo_srgba_close(AMMO_SUB_COLOR, AMMO_LOW_COLOR, 1e-6),
            "subline resting colour matches low-ammo red"
        );

        // 200-sample sweep of the low+alive pulse stays finite, in bounds and
        // deterministic.
        let low = AMMO_LOW_COLOR.to_srgba();
        let hi = AMMO_LOW_PULSE_COLOR.to_srgba();
        let cycle = std::f32::consts::TAU / AMMO_PULSE_RAD_PER_S;
        for i in 0..200 {
            let t = cycle * i as f32 / 200.0;
            let c = ammo_sub_color(false, true, true, t);
            let c2 = ammo_sub_color(false, true, true, t);
            assert_eq!(c, c2, "non-deterministic at t={t}");
            let s = c.to_srgba();
            for (ch, (lo_ch, hi_ch)) in [
                (s.red, (low.red, hi.red)),
                (s.green, (low.green, hi.green)),
                (s.blue, (low.blue, hi.blue)),
            ] {
                assert!(
                    ch.is_finite() && (lo_ch - 1e-4..=hi_ch + 1e-4).contains(&ch),
                    "t={t} channel {ch} outside {lo_ch}..{hi_ch}"
                );
            }
            assert!((s.alpha - 1.0).abs() <= 1e-6, "t={t} alpha {}", s.alpha);
        }
    }

    #[test]
    fn interact_prompt_color_pulses_between_base_and_crest() {
        let base = INTERACT_PROMPT_BASE_RGB;
        let crest = INTERACT_PROMPT_CREST_RGB;
        let rate = INTERACT_PROMPT_PULSE_RAD_PER_S;
        let want_base = [0.78f32, 0.90, 1.0];
        let want_crest = [1.0f32, 0.93, 0.62];
        for c in 0..3 {
            assert!(
                (base[c] - want_base[c]).abs() <= 1e-6,
                "base[{c}] {} want {}",
                base[c],
                want_base[c]
            );
            assert!(
                (crest[c] - want_crest[c]).abs() <= 1e-6,
                "crest[{c}] {} want {}",
                crest[c],
                want_crest[c]
            );
            assert!(
                base[c].is_finite() && (0.0..=1.0).contains(&base[c]),
                "base[{c}] out of range: {}",
                base[c]
            );
            assert!(
                crest[c].is_finite() && (0.0..=1.0).contains(&crest[c]),
                "crest[{c}] out of range: {}",
                crest[c]
            );
            assert!(
                (crest[c] - base[c]).abs() > 1e-6,
                "crest[{c}] {} equals base {}",
                crest[c],
                base[c]
            );
        }
        // The crest warms the trough: red and green rise, blue drops toward gold.
        assert!(
            crest[0] >= base[0],
            "crest red {} below base {}",
            crest[0],
            base[0]
        );
        assert!(
            crest[1] >= base[1],
            "crest green {} below base {}",
            crest[1],
            base[1]
        );
        assert!(
            crest[2] <= base[2],
            "crest blue {} above base {}",
            crest[2],
            base[2]
        );
        assert!((rate - 4.0).abs() <= 1e-6, "rate {rate}");

        // Non-finite times rest safely at the base trough.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let s = interact_prompt_color(bad).to_srgba();
            let got = [s.red, s.green, s.blue];
            for c in 0..3 {
                assert!(
                    (got[c] - base[c]).abs() <= 1e-6,
                    "bad t={bad} channel {c} got {} want {}",
                    got[c],
                    base[c]
                );
            }
            assert!(
                (s.alpha - 1.0).abs() <= 1e-6,
                "bad t={bad} alpha {}",
                s.alpha
            );
        }

        // t = 0 starts at the midpoint; quarter/half cycle hit crest and
        // trough.
        let mid = interact_prompt_color(0.0).to_srgba();
        let want_mid = [0.89f32, 0.915, 0.81];
        for (c, got) in [mid.red, mid.green, mid.blue].into_iter().enumerate() {
            assert!(
                (got - want_mid[c]).abs() <= 1e-5,
                "midpoint channel {c} got {got} want {}",
                want_mid[c]
            );
        }
        let crest_t = std::f32::consts::TAU / (4.0 * rate);
        let crest_s = interact_prompt_color(crest_t).to_srgba();
        for (c, got) in [crest_s.red, crest_s.green, crest_s.blue]
            .into_iter()
            .enumerate()
        {
            assert!(
                (got - crest[c]).abs() <= 1e-5,
                "crest t={crest_t} channel {c} got {got} want {}",
                crest[c]
            );
        }
        let trough_t = 3.0 * std::f32::consts::TAU / (4.0 * rate);
        let trough_s = interact_prompt_color(trough_t).to_srgba();
        for (c, got) in [trough_s.red, trough_s.green, trough_s.blue]
            .into_iter()
            .enumerate()
        {
            assert!(
                (got - base[c]).abs() <= 1e-5,
                "trough t={trough_t} channel {c} got {got} want {}",
                base[c]
            );
        }

        // 100-sample sweep over one full cycle: finite, opaque, bounded and
        // deterministic.
        let cycle = std::f32::consts::TAU / rate;
        for i in 0..100 {
            let t = cycle * i as f32 / 100.0;
            let a = interact_prompt_color(t);
            let b = interact_prompt_color(t);
            assert_eq!(a, b, "non-deterministic at t={t}");
            let s = a.to_srgba();
            for (c, ch) in [s.red, s.green, s.blue].into_iter().enumerate() {
                let lo = base[c].min(crest[c]);
                let hi = base[c].max(crest[c]);
                assert!(
                    ch.is_finite() && (lo - 1e-5..=hi + 1e-5).contains(&ch),
                    "t={t} channel {c} = {ch} outside {lo}..{hi}"
                );
            }
            assert!((s.alpha - 1.0).abs() <= 1e-6, "t={t} alpha {}", s.alpha);
        }
    }

    #[test]
    fn interact_prompt_color_stands_out_from_ammo_subline() {
        let rate = INTERACT_PROMPT_PULSE_RAD_PER_S;
        let samples = [
            0.0f32,
            std::f32::consts::TAU / (4.0 * rate),
            3.0 * std::f32::consts::TAU / (4.0 * rate),
        ];
        for id in ["rifle", "sniper", "smg"] {
            for &t in &samples {
                let prompt = interact_prompt_color(t).to_srgba();
                assert!(
                    (prompt.alpha - 1.0).abs() <= 1e-6,
                    "id={id} t={t} alpha {}",
                    prompt.alpha
                );
                let prompt_again = interact_prompt_color(t).to_srgba();
                assert_eq!(prompt, prompt_again, "non-deterministic id={id} t={t}");
                let diffs_from = |other: Color| {
                    let o = other.to_srgba();
                    (prompt.red - o.red)
                        .abs()
                        .max((prompt.green - o.green).abs())
                        .max((prompt.blue - o.blue).abs())
                };
                let rest = ammo_sub_color_for(false, false, true, t, id);
                assert!(
                    diffs_from(rest) >= 0.05,
                    "id={id} t={t} prompt {prompt:?} too close to resting {rest:?}"
                );
                let reload = ammo_sub_color_for(true, false, true, t, id);
                assert!(
                    diffs_from(reload) >= 0.05,
                    "id={id} t={t} prompt {prompt:?} too close to reloading {reload:?}"
                );
                let low = ammo_sub_color_for(false, true, true, t, id);
                assert!(
                    diffs_from(low) >= 0.05,
                    "id={id} t={t} prompt {prompt:?} too close to low-ammo {low:?}"
                );
            }
        }
    }

    #[test]
    fn weapon_slots_color_rests_steel_and_syncs_with_ammo_state() {
        let rest = WEAPON_SLOTS_COLOR;
        let reload_col = AMMO_RELOAD_COLOR;
        let low_col = AMMO_LOW_COLOR;
        let pulse_col = AMMO_LOW_PULSE_COLOR;

        // Resting and dead players: resting steel-blue with alpha 0.92.
        for &t in &[0.0f32, 0.3, 2.0] {
            let loaded = weapon_slots_color(false, false, true, t);
            assert!(
                ammo_srgba_close(loaded, rest, 1e-6),
                "resting t={t} got {loaded:?}"
            );
            let dead_low = weapon_slots_color(false, true, false, t);
            assert!(
                ammo_srgba_close(dead_low, rest, 1e-6),
                "dead low t={t} got {dead_low:?}"
            );
            let dead = weapon_slots_color(false, false, false, t);
            assert!(
                ammo_srgba_close(dead, rest, 1e-6),
                "dead t={t} got {dead:?}"
            );
        }

        // Reloading amber wins over every other flag and t.
        for &(low, alive) in &[(false, true), (true, true), (true, false)] {
            for &t in &[0.0f32, 0.3, 2.0] {
                let c = weapon_slots_color(true, low, alive, t);
                assert!(
                    ammo_srgba_close(c, reload_col, 1e-6),
                    "reloading low={low} alive={alive} t={t} got {c:?}"
                );
            }
        }

        // Low-ammo pulse delegates to ammo_sub_color channel-for-channel.
        for &t in &[0.0f32, 0.1, 0.4, 0.9, 1.7] {
            let slots = weapon_slots_color(false, true, true, t);
            let sub = ammo_sub_color(false, true, true, t);
            assert!(
                ammo_srgba_close(slots, sub, 1e-5),
                "t={t} slots {slots:?} vs subline {sub:?}"
            );
        }

        // Midpoint at t = 0, crest at sin = 1, trough at sin = -1.
        let mid = ammo_low_midpoint();
        let zero = weapon_slots_color(false, true, true, 0.0);
        assert!(
            ammo_srgba_close(zero, mid, 1e-4),
            "t=0 got {zero:?} want midpoint {mid:?}"
        );
        let crest_t = 0.5 * std::f32::consts::PI / AMMO_PULSE_RAD_PER_S;
        let crest = weapon_slots_color(false, true, true, crest_t);
        assert!(
            ammo_srgba_close(crest, pulse_col, 1e-4),
            "crest t={crest_t} got {crest:?}"
        );
        let trough_t = 1.5 * std::f32::consts::PI / AMMO_PULSE_RAD_PER_S;
        let trough = weapon_slots_color(false, true, true, trough_t);
        assert!(
            ammo_srgba_close(trough, low_col, 1e-4),
            "trough t={trough_t} got {trough:?}"
        );

        // Non-finite t rests at the midpoint.
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = weapon_slots_color(false, true, true, t);
            assert!(
                ammo_srgba_close(c, mid, 1e-4),
                "t={t} got {c:?} want midpoint {mid:?}"
            );
        }

        // Opacity, finiteness and determinism across every branch.
        let rest_alpha = weapon_slots_color(false, false, true, 0.3).to_srgba().alpha;
        assert!(
            (rest_alpha - 0.92).abs() <= 1e-6,
            "resting alpha {rest_alpha}"
        );
        for &(reloading, low, alive) in &[
            (true, false, true),
            (true, true, true),
            (true, true, false),
            (false, true, true),
            (false, false, true),
            (false, true, false),
            (false, false, false),
        ] {
            for &t in &[0.0f32, 0.4, 1.7, f32::NAN, f32::NEG_INFINITY] {
                let a = weapon_slots_color(reloading, low, alive, t);
                let b = weapon_slots_color(reloading, low, alive, t);
                assert_eq!(
                    a, b,
                    "non-deterministic r={reloading} low={low} alive={alive} t={t}"
                );
                let s = a.to_srgba();
                let active = reloading || (low && alive);
                let want_alpha = if active { 1.0 } else { 0.92 };
                assert!(
                    (s.alpha - want_alpha).abs() <= 1e-6,
                    "alpha r={reloading} low={low} alive={alive} t={t}: {s:?}"
                );
                for ch in [s.red, s.green, s.blue] {
                    assert!(
                        ch.is_finite(),
                        "non-finite channel r={reloading} low={low} alive={alive} t={t}: {ch}"
                    );
                }
            }
        }
    }

    #[test]
    fn weapon_slots_color_constants_match_spawn() {
        let slots_c = WEAPON_SLOTS_COLOR;
        let slots = slots_c.to_srgba();
        let (r, g, b, a) = (0.82f32, 0.88f32, 0.96f32, 0.92f32);
        assert!((slots.red - r).abs() <= 1e-6, "red {}", slots.red);
        assert!((slots.green - g).abs() <= 1e-6, "green {}", slots.green);
        assert!((slots.blue - b).abs() <= 1e-6, "blue {}", slots.blue);
        assert!((slots.alpha - a).abs() <= 1e-6, "alpha {}", slots.alpha);

        let sub = AMMO_SUB_COLOR;
        let reload_col = AMMO_RELOAD_COLOR;
        let low_col = AMMO_LOW_COLOR;
        assert!(
            !ammo_srgba_close(slots_c, sub, 1e-6),
            "slot strip resting colour matches subline grey-blue"
        );
        assert!(
            !ammo_srgba_close(slots_c, reload_col, 1e-6),
            "slot strip resting colour matches reload amber"
        );
        assert!(
            !ammo_srgba_close(slots_c, low_col, 1e-6),
            "slot strip resting colour matches low-ammo red"
        );

        // 200-sample sweep of the low+alive pulse stays finite, in bounds and
        // deterministic.
        let low = AMMO_LOW_COLOR.to_srgba();
        let hi = AMMO_LOW_PULSE_COLOR.to_srgba();
        let cycle = std::f32::consts::TAU / AMMO_PULSE_RAD_PER_S;
        for i in 0..200 {
            let t = cycle * i as f32 / 200.0;
            let c = weapon_slots_color(false, true, true, t);
            let c2 = weapon_slots_color(false, true, true, t);
            assert_eq!(c, c2, "non-deterministic at t={t}");
            let s = c.to_srgba();
            for (ch, (lo_ch, hi_ch)) in [
                (s.red, (low.red, hi.red)),
                (s.green, (low.green, hi.green)),
                (s.blue, (low.blue, hi.blue)),
            ] {
                let (min_ch, max_ch) = if lo_ch <= hi_ch {
                    (lo_ch, hi_ch)
                } else {
                    (hi_ch, lo_ch)
                };
                assert!(
                    ch.is_finite() && (min_ch - 1e-5..=max_ch + 1e-5).contains(&ch),
                    "t={t} channel {ch} outside {min_ch}..{max_ch}"
                );
            }
            assert!((s.alpha - 1.0).abs() <= 1e-6, "t={t} alpha {}", s.alpha);
        }
    }

    #[test]
    fn hud_visible_truth_table() {
        // Visible only when no menu is open AND the F10 toggle is off.
        assert!(hud_visible(false, false));
        assert!(!hud_visible(true, false));
        assert!(!hud_visible(false, true));
        assert!(!hud_visible(true, true));
        // Default HudState starts with the HUD shown.
        assert!(!HudState::default().hud_hidden);
    }

    #[test]
    fn help_text_mentions_fullscreen_key() {
        let text = help_overlay_text(&KeyBindings::default());
        // Existing lobby/overlay tokens stay intact.
        assert!(text.contains("hold Tab: scoreboard"));
        assert!(text.contains("F1: debug"));
        assert!(text.contains("H: help"));
        // All three utility keys are listed, in F10 -> F11 -> F12 order.
        assert!(text.contains("F10: HUD"));
        assert!(text.contains("F11: fullscreen"));
        assert!(text.contains("F12: screenshot"));
        let f10 = text.find("F10: HUD").unwrap();
        let f11 = text.find("F11: fullscreen").unwrap();
        let f12 = text.find("F12: screenshot").unwrap();
        assert!(f10 < f11 && f11 < f12);
        // Rebindable keys are still spliced in from the bindings resource.
        let custom = KeyBindings {
            jump: KeyCode::KeyJ,
            help: KeyCode::F2,
            ..KeyBindings::default()
        };
        let custom_text = help_overlay_text(&custom);
        assert!(custom_text.contains("jump KeyJ"));
        assert!(custom_text.contains("F2: help"));
        assert!(custom_text.contains("F11: fullscreen"));
        // The overlay is five newline-separated lines with no CR bytes.
        assert!(!text.contains('\r'));
        let lines: Vec<&str> = text.split('\n').collect();
        assert_eq!(lines.len(), 5, "help overlay lines: {lines:?}");
        // Final line lists the graphics/audio hotkeys F2-F8 in order.
        let gfx_line = lines[4];
        assert!(gfx_line.starts_with("gfx: F2 quality"));
        let tokens = [
            "gfx: F2 quality",
            "F3 AA",
            "F4 CAS",
            "F5 wireframe",
            "F6 fog",
            "F7 mute",
            "F8 audio debug",
        ];
        let mut prev = 0usize;
        for token in tokens {
            let pos = gfx_line
                .find(token)
                .unwrap_or_else(|| panic!("missing {token:?} in {gfx_line:?}"));
            assert!(pos >= prev, "{token:?} out of order in {gfx_line:?}");
            prev = pos;
        }
        // Graphics hotkeys stay on the final line; utility keys stay on line 4.
        assert!(lines[3].contains("F10: HUD"));
        assert!(lines[3].contains("F11: fullscreen"));
        assert!(lines[3].contains("F12: screenshot"));
        assert!(!lines[3].contains("F2 quality"));
        // Custom bindings also keep the five-line layout and graphics line.
        assert!(!custom_text.contains('\r'));
        assert_eq!(custom_text.split('\n').count(), 5);
        assert!(custom_text.ends_with(
            "gfx: F2 quality  F3 AA  F4 CAS  F5 wireframe  F6 fog  F7 mute  F8 audio debug"
        ));
    }

    #[test]
    fn cross_hit_pop_window_matches_hitmarker_duration() {
        // The crosshair hit-pop decay window (hud.rs) must match the hitmarker
        // duration (game.rs) so the pop ends exactly as the hitmarker clears;
        // drift would desync HUD feedback from the hitmarker/audio cue.
        assert_eq!(CROSS_HIT_POP_S, crate::game::HITMARKER_S);
    }

    #[test]
    fn feed_fade_alpha_full_then_linear_to_zero() {
        // Opaque through age 5 s at the 6 s TTL, then linear over 1 s.
        assert_eq!(feed_fade_alpha(0.0, FEED_TTL_S), 1.0);
        assert_eq!(feed_fade_alpha(5.0, FEED_TTL_S), 1.0);
        assert!((feed_fade_alpha(5.5, FEED_TTL_S) - 0.5).abs() < 1e-4);
        assert_eq!(feed_fade_alpha(6.0, FEED_TTL_S), 0.0);
        assert_eq!(feed_fade_alpha(7.0, FEED_TTL_S), 0.0);
        // Monotonic non-increasing across the whole lifetime and beyond.
        let mut prev = f32::INFINITY;
        for i in 0..=650 {
            let age = i as f32 * 0.01;
            let a = feed_fade_alpha(age, FEED_TTL_S);
            assert!(a.is_finite() && (0.0..=1.0).contains(&a), "age={age} a={a}");
            assert!(a <= prev, "age={age}: {a} rose above {prev}");
            prev = a;
        }
        // Short TTL (at most FEED_FADE_S) fades from age 0.
        assert_eq!(feed_fade_alpha(0.0, 0.5), 1.0);
        assert!((feed_fade_alpha(0.25, 0.5) - 0.5).abs() < 1e-4);
        assert_eq!(feed_fade_alpha(0.5, 0.5), 0.0);
        // Non-finite age and invalid TTL stay zero.
        assert_eq!(feed_fade_alpha(f32::NAN, FEED_TTL_S), 0.0);
        for ttl in [0.0f32, -1.0, f32::NAN] {
            assert_eq!(feed_fade_alpha(1.0, ttl), 0.0, "ttl={ttl}");
        }
    }

    #[test]
    fn feed_fade_in_alpha_ramps_linearly_and_guards() {
        assert_eq!(FEED_FADE_IN_S, 0.15);
        assert_eq!(feed_fade_in_alpha(0.0), 0.0);
        assert!((feed_fade_in_alpha(0.075) - 0.5).abs() < 1e-4);
        assert!((feed_fade_in_alpha(0.15) - 1.0).abs() < 1e-6);
        for age in [0.5f32, 5.0] {
            assert_eq!(feed_fade_in_alpha(age), 1.0, "age={age}");
        }
        // Non-positive, non-finite, and signed zero stay at zero.
        for age in [
            -0.0f32,
            -0.01,
            -1.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(feed_fade_in_alpha(age), 0.0, "age={age}");
        }
        // Finite, bounded, non-decreasing, and deterministic across the ramp.
        let mut prev = 0.0f32;
        for i in 0..=300 {
            let age = i as f32 * 0.001;
            let a = feed_fade_in_alpha(age);
            assert!(a.is_finite() && (0.0..=1.0).contains(&a), "age={age} a={a}");
            assert!(a >= prev - 1e-7, "age={age}: {a} fell below {prev}");
            assert!((a - feed_fade_in_alpha(age)).abs() == 0.0, "age={age}");
            prev = a;
        }
        assert!(FEED_FADE_IN_S.is_finite() && FEED_FADE_IN_S > 0.0);
    }

    #[test]
    fn feed_slide_px_slides_in_and_guards() {
        let slide = FEED_SLIDE_PX;
        let win = FEED_FADE_IN_S;
        assert!((slide - 12.0).abs() < 1e-6);
        assert!((win - 0.15).abs() < 1e-6);
        // Full offset at arrival, half offset at mid-window, settled at the end.
        assert!((feed_slide_px(0.0) - slide).abs() < 1e-5);
        assert!((feed_slide_px(win * 0.5) - slide * 0.5).abs() < 1e-5);
        assert!(feed_slide_px(win).abs() < 1e-6);
        for age in [0.3f32, 5.0, 6.0] {
            assert!(feed_slide_px(age).abs() < 1e-6, "age={age}");
        }
        // Negative ages clamp at the full arrival offset.
        assert!((feed_slide_px(-0.1) - slide).abs() < 1e-5);
        // Non-finite ages are settled at rest.
        for age in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(feed_slide_px(age), 0.0, "age={age}");
        }
        // 100-sample ascending sweep across the window: finite, bounded,
        // deterministic, and non-increasing with age.
        let mut prev = slide;
        for i in 0..100 {
            let age = win * i as f32 / 99.0;
            let s = feed_slide_px(age);
            assert!(
                s.is_finite() && (0.0..=slide + 1e-5).contains(&s),
                "age={age} s={s}"
            );
            assert!(prev >= s - 1e-6, "age={age}: {s} rose above {prev}");
            assert_eq!(s, feed_slide_px(age), "age={age}");
            prev = s;
        }
    }

    #[test]
    fn feed_slide_px_syncs_with_fade_in_window() {
        let slide = FEED_SLIDE_PX;
        let win = FEED_FADE_IN_S;
        for f in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let age = win * f;
            let s = feed_slide_px(age);
            let a = feed_fade_in_alpha(age);
            assert!((s - slide * (1.0 - f)).abs() < 1e-5, "f={f} s={s}");
            assert!((a - f).abs() < 1e-5, "f={f} a={a}");
            assert_eq!(s, feed_slide_px(age), "f={f}");
            assert_eq!(a, feed_fade_in_alpha(age), "f={f}");
        }
        // Transparent at max left offset on arrival.
        assert_eq!(feed_fade_in_alpha(0.0), 0.0);
        assert!((feed_slide_px(0.0) - 12.0).abs() < 1e-5);
        // Opaque exactly at rest once the window completes.
        assert!((feed_fade_in_alpha(win) - 1.0).abs() < 1e-5);
        assert!(feed_slide_px(win).abs() < 1e-5);
        // Mid-window: half alpha, half offset.
        assert!((feed_fade_in_alpha(win * 0.5) - 0.5).abs() < 1e-5);
        assert!((feed_slide_px(win * 0.5) - 6.0).abs() < 1e-5);
    }

    #[test]
    fn feed_exit_px_slides_out_and_guards() {
        let exit = FEED_EXIT_PX;
        let ttl = FEED_TTL_S;
        let fade = FEED_FADE_S;
        assert!((exit - 8.0).abs() < 1e-6);
        assert!((ttl - 6.0).abs() < 1e-6);
        assert!((fade - 1.0).abs() < 1e-6);
        let start = ttl - fade;
        assert!((start - 5.0).abs() < 1e-6);
        // No exit drift at or before the fade-out tail starts.
        for age in [0.0f32, 0.5, 2.0, start] {
            assert!(feed_exit_px(age).abs() < 1e-6, "age={age}");
        }
        // Linear ramp across the final fade-out tail.
        assert!((feed_exit_px(start + fade * 0.25) - exit * 0.25).abs() < 1e-5);
        assert!((feed_exit_px(start + fade * 0.5) - exit * 0.5).abs() < 1e-5);
        assert!((feed_exit_px(ttl) - exit).abs() < 1e-5);
        // Older ages clamp at the full exit distance.
        assert!((feed_exit_px(ttl + 1.0) - exit).abs() < 1e-5);
        // Non-finite ages produce no drift.
        for age in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(feed_exit_px(age), 0.0, "age={age}");
        }
        // 100-sample ascending sweep across the lifetime: finite, bounded,
        // deterministic, and non-decreasing with age.
        let mut prev = 0.0f32;
        for i in 0..100 {
            let age = ttl * i as f32 / 99.0;
            let e = feed_exit_px(age);
            assert!(
                e.is_finite() && (0.0..=exit + 1e-5).contains(&e),
                "age={age} e={e}"
            );
            assert!(e >= prev - 1e-6, "age={age}: {e} fell below {prev}");
            assert_eq!(e, feed_exit_px(age), "age={age}");
            prev = e;
        }
    }

    #[test]
    fn feed_exit_px_composes_with_slide_in() {
        let slide = FEED_SLIDE_PX;
        let exit = FEED_EXIT_PX;
        let ttl = FEED_TTL_S;
        let pop_in = FEED_FADE_IN_S;
        let fade = FEED_FADE_S;
        // Arrival: full arrival slide-in, no exit drift yet.
        assert!((feed_slide_px(0.0) - slide).abs() < 1e-5);
        assert!(feed_exit_px(0.0).abs() < 1e-6);
        let at_arrival = -(feed_slide_px(0.0) + feed_exit_px(0.0));
        assert!((at_arrival - -12.0).abs() < 1e-5);
        // Settled after the pop-in: at rest with no exit drift.
        assert!(feed_slide_px(pop_in).abs() < 1e-5);
        assert!(feed_exit_px(pop_in).abs() < 1e-6);
        assert!((-(feed_slide_px(pop_in) + feed_exit_px(pop_in))).abs() < 1e-5);
        // Mid-life: both offsets zero.
        let mid_life = 3.0f32;
        assert!(feed_slide_px(mid_life).abs() < 1e-6);
        assert!(feed_exit_px(mid_life).abs() < 1e-6);
        assert!((-(feed_slide_px(mid_life) + feed_exit_px(mid_life))).abs() < 1e-6);
        // Fade start: still at rest.
        let fade_start = ttl - fade;
        assert!(feed_slide_px(fade_start).abs() < 1e-6);
        assert!(feed_exit_px(fade_start).abs() < 1e-6);
        assert!((-(feed_slide_px(fade_start) + feed_exit_px(fade_start))).abs() < 1e-6);
        // Mid-fade: half the exit drift further left.
        let mid_fade = ttl - fade * 0.5;
        assert!(feed_slide_px(mid_fade).abs() < 1e-5);
        assert!((feed_exit_px(mid_fade) - exit * 0.5).abs() < 1e-5);
        let at_mid_fade = -(feed_slide_px(mid_fade) + feed_exit_px(mid_fade));
        assert!((at_mid_fade - -4.0).abs() < 1e-5);
        // Expiry: full exit drift further left, no arrival slide.
        assert!(feed_slide_px(ttl).abs() < 1e-5);
        assert!((feed_exit_px(ttl) - 8.0).abs() < 1e-5);
        let at_expiry = -(feed_slide_px(ttl) + feed_exit_px(ttl));
        assert!((at_expiry - -8.0).abs() < 1e-5);
        // Deterministic at every probe.
        for age in [0.0f32, pop_in, mid_life, fade_start, mid_fade, ttl] {
            let combined = -(feed_slide_px(age) + feed_exit_px(age));
            assert_eq!(combined, -(feed_slide_px(age) + feed_exit_px(age)));
        }
    }

    #[test]
    fn feed_exit_shrink_scale_recedes_and_guards() {
        let frac = FEED_EXIT_SHRINK_FRAC;
        let fade = FEED_FADE_S;
        let ttl = FEED_TTL_S;
        assert!((frac - 0.08).abs() < 1e-6);
        assert!((fade - 1.0).abs() < 1e-6);
        assert!((ttl - 6.0).abs() < 1e-6);
        assert!(frac > 0.0 && frac < 0.5);
        assert!(fade > 0.0 && fade < ttl);
        let fade_start = ttl - fade;
        assert!((fade_start - 5.0).abs() < 1e-6);
        // Non-finite ages produce no shrink.
        for age in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(feed_exit_shrink_scale(age), 1.0, "age={age}");
        }
        // Full size through the first 5.0 s (and for negative ages).
        for age in [0.0f32, 0.15, 2.5, fade_start] {
            assert!(
                (feed_exit_shrink_scale(age) - 1.0).abs() < 1e-6,
                "age={age}"
            );
        }
        assert!((feed_exit_shrink_scale(-0.5) - 1.0).abs() < 1e-6);
        // Linear recede across the final fade-out tail.
        assert!(
            (feed_exit_shrink_scale(fade_start + fade * 0.25) - (1.0 - frac * 0.25)).abs() < 1e-5
        );
        assert!(
            (feed_exit_shrink_scale(fade_start + fade * 0.5) - (1.0 - frac * 0.5)).abs() < 1e-5
        );
        assert!(
            (feed_exit_shrink_scale(fade_start + fade * 0.75) - (1.0 - frac * 0.75)).abs() < 1e-5
        );
        assert!((feed_exit_shrink_scale(ttl) - (1.0 - frac)).abs() < 1e-5);
        // Older ages clamp at the full recede (0.92).
        assert!((feed_exit_shrink_scale(ttl + 1.0) - (1.0 - frac)).abs() < 1e-5);
        // 100-sample ascending sweep across the lifetime: finite, bounded,
        // deterministic, and non-increasing with age.
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let age = ttl * i as f32 / 99.0;
            let s = feed_exit_shrink_scale(age);
            assert!(
                s.is_finite() && ((1.0 - frac - 1e-5)..=(1.0 + 1e-5)).contains(&s),
                "age={age} s={s}"
            );
            assert!(prev >= s - 1e-6, "age={age}: {s} rose above {prev}");
            assert_eq!(
                s.to_bits(),
                feed_exit_shrink_scale(age).to_bits(),
                "age={age}"
            );
            prev = s;
        }
    }

    #[test]
    fn feed_exit_shrink_scale_composes_with_font_pop_and_exit() {
        let base = FEED_BASE_FONT_PX;
        let amp = FEED_POP_SCALE_AMP;
        let frac = FEED_EXIT_SHRINK_FRAC;
        let fade = FEED_FADE_S;
        let ttl = FEED_TTL_S;
        let pop = FEED_POP_S;
        let fade_start = ttl - fade;
        // Arrival pop settles long before the fade-out tail starts.
        assert!(fade_start > pop);
        let size = |age: f32| feed_font_size(age) * feed_exit_shrink_scale(age);
        assert!((base - 14.0).abs() < 1e-6);
        assert!((size(0.0) - base * (1.0 + amp)).abs() < 1e-4);
        assert!((size(0.0) - 16.8).abs() < 1e-4);
        // Outside the fade tail the shrink multiplier is a no-op and the
        // composed size matches the unchanged arrival pop exactly.
        for age in [pop, 2.5, fade_start] {
            assert!(
                (feed_exit_shrink_scale(age) - 1.0).abs() < 1e-6,
                "age={age}"
            );
            assert!((size(age) - feed_font_size(age)).abs() < 1e-4, "age={age}");
        }
        // Mid-fade: the recede is half of the full fraction (13.44 px).
        let mid_fade = fade_start + fade * 0.5;
        assert!((size(mid_fade) - base * (1.0 - frac * 0.5)).abs() < 1e-4);
        assert!((size(mid_fade) - 13.44).abs() < 1e-4);
        // Expiry: full recede (12.88 px).
        assert!((size(ttl) - base * (1.0 - frac)).abs() < 1e-4);
        assert!((size(ttl) - 12.88).abs() < 1e-4);
        // 100-sample ascending sweep across the lifetime: finite, bounded,
        // deterministic; non-increasing during the fade tail; exact pop match
        // before the tail starts.
        let lo = base * (1.0 - frac) - 1e-4;
        let hi = base * (1.0 + amp) + 1e-4;
        let mut prev_tail = f32::INFINITY;
        for i in 0..100 {
            let age = ttl * i as f32 / 99.0;
            let s = size(age);
            assert!(s.is_finite() && (lo..=hi).contains(&s), "age={age} s={s}");
            assert_eq!(s.to_bits(), size(age).to_bits(), "age={age}");
            if age >= fade_start {
                assert!(
                    prev_tail >= s - 1e-6,
                    "age={age}: {s} rose above {prev_tail}"
                );
                prev_tail = s;
            }
            if age <= fade_start {
                assert_eq!(
                    size(age).to_bits(),
                    feed_font_size(age).to_bits(),
                    "age={age}"
                );
            }
        }
    }

    #[test]
    fn feed_row_color_applies_fade_and_keeps_kind_hue() {
        let kinds = [FeedKind::OwnKill, FeedKind::Elimination, FeedKind::Pickup];
        for kind in kinds {
            let base = feed_color(kind).to_srgba();
            let fresh = feed_row_color(kind, 0.0).to_srgba();
            assert_eq!(fresh.alpha, 0.0, "{kind:?}: {fresh:?}");
            let settled = feed_row_color(kind, FEED_FADE_IN_S).to_srgba();
            assert!((settled.alpha - 1.0).abs() < 1e-4, "{kind:?}: {settled:?}");
            assert!((settled.red - base.red).abs() < 1e-4, "{kind:?}");
            assert!((settled.green - base.green).abs() < 1e-4, "{kind:?}");
            assert!((settled.blue - base.blue).abs() < 1e-4, "{kind:?}");
            let fading_in = feed_row_color(kind, 0.075).to_srgba();
            assert!(
                (fading_in.alpha - 0.5).abs() < 1e-4,
                "{kind:?}: {fading_in:?}"
            );
            let mid = feed_row_color(kind, 5.5).to_srgba();
            assert!((mid.alpha - 0.5).abs() < 1e-4, "{kind:?}: {mid:?}");
            let dead = feed_row_color(kind, 6.0).to_srgba();
            assert_eq!(dead.alpha, 0.0, "{kind:?}: {dead:?}");
            // Hue channels do not drift with age.
            for c in [fading_in, settled, mid, dead] {
                assert!((c.red - base.red).abs() < 1e-4, "{kind:?}");
                assert!((c.green - base.green).abs() < 1e-4, "{kind:?}");
                assert!((c.blue - base.blue).abs() < 1e-4, "{kind:?}");
            }
        }
        // Every pair of kinds remains visually distinct both settled and
        // mid-fade-out (alpha fade never collapses two kinds onto one colour).
        for age in [FEED_FADE_IN_S, 5.5] {
            let colors: Vec<_> = kinds
                .iter()
                .map(|k| (*k, feed_row_color(*k, age).to_srgba()))
                .collect();
            for i in 0..colors.len() {
                for j in (i + 1)..colors.len() {
                    let (ka, a) = colors[i];
                    let (kb, b) = colors[j];
                    assert!(
                        a.red != b.red || a.green != b.green || a.blue != b.blue,
                        "age={age}: {ka:?} {a:?} vs {kb:?} {b:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn feed_font_size_pops_and_decays() {
        let base = FEED_BASE_FONT_PX;
        let amp = FEED_POP_SCALE_AMP;
        let pop_s = FEED_POP_S;
        let ttl = FEED_TTL_S;
        assert!(base.is_finite() && base > 0.0);
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0);
        assert!(pop_s.is_finite() && pop_s > 0.0 && pop_s < ttl);
        let peak = base * (1.0 + amp);
        assert!((peak - 16.8).abs() < 1e-4);
        // Non-finite ages rest at the base size.
        for age in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(feed_font_size(age), base, "age={age}");
        }
        assert!((feed_font_size(0.0) - 16.8).abs() < 1e-4);
        assert!((feed_font_size(-0.1) - 16.8).abs() < 1e-4);
        assert!((feed_font_size(pop_s * 0.5) - 15.4).abs() < 1e-4);
        assert_eq!(feed_font_size(pop_s), base);
        assert!((feed_font_size(1.0) - base).abs() < 1e-4);
        // Finite, bounded, non-increasing, and deterministic across the pop.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let age = pop_s * i as f32 / 100.0;
            let s = feed_font_size(age);
            assert!(
                s.is_finite() && s >= base - 1e-5 && s <= peak + 1e-5,
                "age={age} s={s}"
            );
            assert!(s <= prev + 1e-6, "age={age}: {s} rose above {prev}");
            assert_eq!(s, feed_font_size(age), "age={age}");
            prev = s;
        }
    }

    #[test]
    fn feed_eased_font_size_settles_quadratically() {
        let base = FEED_BASE_FONT_PX;
        let amp = FEED_POP_SCALE_AMP;
        let pop = FEED_POP_S;
        assert!((base - 14.0).abs() < 1e-4);
        assert!((amp - 0.2).abs() < 1e-6);
        assert!((pop - 0.2).abs() < 1e-6);
        // Non-finite ages rest at the base size exactly.
        for age in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(feed_font_size_eased(age), base, "age={age}");
        }
        let peak = base * (1.0 + amp);
        assert!((peak - 16.8).abs() < 1e-4);
        // Identical arrival peak at and before arrival (negative clamps).
        for age in [0.0f32, -0.1] {
            let v = feed_font_size_eased(age);
            assert!((v - peak).abs() < 1e-4, "age={age} v={v}");
            assert!((v - 16.8).abs() < 1e-4, "age={age} v={v}");
        }
        // Quadratic ease values at quarter, half and three-quarter window.
        let half = feed_font_size_eased(pop * 0.5);
        assert!((half - base * (1.0 + amp * 0.25)).abs() < 1e-3);
        assert!((half - 14.7).abs() < 1e-3, "half={half}");
        let quarter = feed_font_size_eased(pop * 0.25);
        assert!((quarter - base * (1.0 + amp * 0.5625)).abs() < 1e-3);
        assert!((quarter - 15.575).abs() < 1e-3, "quarter={quarter}");
        let three_q = feed_font_size_eased(pop * 0.75);
        assert!((three_q - base * (1.0 + amp * 0.0625)).abs() < 1e-3);
        assert!((three_q - 14.175).abs() < 1e-3, "three_q={three_q}");
        // Identical settled value at and past the pop window.
        for age in [pop, pop * 2.0] {
            let v = feed_font_size_eased(age);
            assert!((v - base).abs() < 1e-4, "age={age} v={v}");
        }
        // 100-sample ascending sweep across two pop windows: finite,
        // non-increasing, bounded, at or below the legacy linear curve, and
        // bit-for-bit deterministic.
        let lo = base - 1e-4;
        let hi = peak + 1e-4;
        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let age = pop * 2.0 * i as f32 / 99.0;
            let v = feed_font_size_eased(age);
            assert!(v.is_finite() && (lo..=hi).contains(&v), "age={age} v={v}");
            assert!(v <= prev + 1e-4, "age={age}: {v} rose above {prev}");
            assert!(
                v <= feed_font_size(age) + 1e-4,
                "age={age}: eased {v} exceeded legacy {}",
                feed_font_size(age)
            );
            assert_eq!(
                v.to_bits(),
                feed_font_size_eased(age).to_bits(),
                "age={age}"
            );
            prev = v;
        }
    }

    #[test]
    fn feed_eased_matches_legacy_at_ends_and_settles_faster() {
        let base = FEED_BASE_FONT_PX;
        let pop = FEED_POP_S;
        // Shared endpoints: arrival peak and fully settled values match.
        for age in [0.0f32, -0.1, pop, pop * 2.0] {
            let eased = feed_font_size_eased(age);
            let legacy = feed_font_size(age);
            assert!(
                (eased - legacy).abs() < 1e-4,
                "age={age}: eased={eased} legacy={legacy}"
            );
        }
        // Interior of the window: strictly inside the legacy curve and never
        // below the base size.
        for age in [pop * 0.25, pop * 0.5, pop * 0.75] {
            let eased = feed_font_size_eased(age);
            let legacy = feed_font_size(age);
            assert!(
                eased <= legacy - 1e-3,
                "age={age}: eased={eased} legacy={legacy}"
            );
            assert!(eased >= base - 1e-4, "age={age}: eased={eased}");
        }
        // Deterministic repeated evaluation.
        let probe = pop * 0.3;
        assert_eq!(
            feed_font_size_eased(probe).to_bits(),
            feed_font_size_eased(probe).to_bits()
        );
        // Composition with the unchanged exit shrink: outside the fade tail
        // the shrink multiplier is a no-op, so the composed runtime size
        // equals the eased arrival pop.
        let fade_start = FEED_TTL_S - FEED_FADE_S;
        assert!(fade_start > pop);
        for age in [0.0f32, pop * 0.5] {
            assert!(
                (feed_exit_shrink_scale(age) - 1.0).abs() < 1e-4,
                "age={age}"
            );
            let eased = feed_font_size_eased(age);
            let composed = feed_font_size_eased(age) * feed_exit_shrink_scale(age);
            assert!((composed - eased).abs() < 1e-4, "age={age}");
        }
    }

    #[test]
    fn feed_font_size_matches_spawn_base() {
        assert_eq!(FEED_BASE_FONT_PX, 14.0);
        assert_eq!(FEED_POP_S, 0.2);
        assert_eq!(feed_font_size(FEED_POP_S), FEED_BASE_FONT_PX);
        assert!(feed_font_size(0.0) > feed_font_size(FEED_POP_S * 0.5));
        assert!(feed_font_size(FEED_POP_S * 0.5) > feed_font_size(FEED_POP_S));
        for age in [0.0f32, 0.05, 0.1, 0.15, 0.2, 0.5] {
            assert_eq!(feed_font_size(age), feed_font_size(age), "age={age}");
        }
    }

    #[test]
    fn nameplate_far_alpha_fades_from_40_to_80() {
        // Full alpha at and inside the near threshold.
        for d in [0.0f32, 10.0, 40.0] {
            assert_eq!(nameplate_far_alpha(d), 1.0, "d={d}");
        }
        // Halfway through the fade band is halfway between 1.0 and 0.55.
        assert!((nameplate_far_alpha(60.0) - 0.775).abs() < 1e-5);
        assert!((nameplate_far_alpha(80.0) - 0.55).abs() < 1e-5);
        // Capped at the floor beyond the visibility limit.
        assert!((nameplate_far_alpha(120.0) - 0.55).abs() < 1e-5);
        // Non-finite distances keep full alpha.
        assert_eq!(nameplate_far_alpha(f32::NAN), 1.0);
        assert_eq!(nameplate_far_alpha(f32::INFINITY), 1.0);
        assert_eq!(nameplate_far_alpha(f32::NEG_INFINITY), 1.0);
        // Monotonic non-increasing and bounded across a sweep of 40..80 m.
        let mut prev = nameplate_far_alpha(40.0);
        for i in 0..=400 {
            let d = 40.0 + (i as f32) * 0.1;
            let a = nameplate_far_alpha(d);
            assert!(
                (NAMEPLATE_FAR_MIN_ALPHA..=1.0).contains(&a),
                "d={d} a={a} out of bounds"
            );
            assert!(a <= prev + 1e-7, "d={d} a={a} prev={prev} not monotonic");
            prev = a;
        }
    }

    #[test]
    fn nameplate_with_alpha_keeps_rgb_and_clamps_alpha() {
        let base = Color::srgb(1.0, 0.5, 0.25);
        let faded = nameplate_with_alpha(base, 0.55).to_srgba();
        assert!((faded.red - 1.0).abs() < 1e-4, "{faded:?}");
        assert!((faded.green - 0.5).abs() < 1e-4, "{faded:?}");
        assert!((faded.blue - 0.25).abs() < 1e-4, "{faded:?}");
        assert!((faded.alpha - 0.55).abs() < 1e-4, "{faded:?}");
        // Alpha above 1 clamps to opaque.
        let hi = nameplate_with_alpha(base, 1.5).to_srgba();
        assert!((hi.alpha - 1.0).abs() < 1e-6, "{hi:?}");
        // Negative alpha clamps to fully transparent.
        let lo = nameplate_with_alpha(base, -1.0).to_srgba();
        assert!(lo.alpha.abs() < 1e-6, "{lo:?}");
        // Non-finite alpha falls back to opaque.
        let nan = nameplate_with_alpha(base, f32::NAN).to_srgba();
        assert!((nan.alpha - 1.0).abs() < 1e-6, "{nan:?}");
        // RGB stays put under every alpha clamp.
        for c in [hi, lo, nan] {
            assert!((c.red - 1.0).abs() < 1e-4, "{c:?}");
            assert!((c.green - 0.5).abs() < 1e-4, "{c:?}");
            assert!((c.blue - 0.25).abs() < 1e-4, "{c:?}");
        }
    }

    #[test]
    fn nameplate_live_visible_only_live_and_local_alive() {
        assert!(nameplate_live_visible(2, true));
        assert!(!nameplate_live_visible(2, false));
        assert!(!nameplate_live_visible(0, true));
        assert!(!nameplate_live_visible(1, true));
        assert!(!nameplate_live_visible(3, true));
        assert!(!nameplate_live_visible(0, false));
        assert!(!nameplate_live_visible(1, false));
        assert!(!nameplate_live_visible(3, false));
        assert!(!nameplate_live_visible(255, true));
    }

    #[test]
    fn kills_delta_rules() {
        assert_eq!(kills_delta(0, 0), KillsDelta::None);
        assert_eq!(kills_delta(0, 1), KillsDelta::Kill);
        assert_eq!(kills_delta(3, 4), KillsDelta::Kill);
        assert_eq!(kills_delta(4, 0), KillsDelta::Resync);
        assert_eq!(kills_delta(4, 3), KillsDelta::Resync);
        assert_eq!(kills_delta(5, 5), KillsDelta::None);
        assert_eq!(kills_delta(u32::MAX, 0), KillsDelta::Resync);
        assert_eq!(kills_delta(0, u32::MAX), KillsDelta::Kill);
    }

    #[test]
    fn kills_delta_resync_then_first_kill_feeds() {
        // Mirrors update_hud's match arms: only Kill bumps prev_kills and
        // pushes the own-kill feed line; Resync silently resyncs prev_kills
        // downward (as on MatchStart resetting local.kills to 0).
        fn step(prev: &mut u32, cur: u32, feed_len: &mut usize) {
            match kills_delta(*prev, cur) {
                KillsDelta::Resync => *prev = cur,
                KillsDelta::Kill => {
                    *prev = cur;
                    *feed_len += 1;
                }
                KillsDelta::None => {}
            }
        }

        let mut prev = 5u32;
        let mut feed_len = 0usize;
        // Match reset: 5 -> 0 resyncs without a feed line.
        assert_eq!(kills_delta(prev, 0), KillsDelta::Resync);
        assert_ne!(kills_delta(prev, 0), KillsDelta::Kill);
        step(&mut prev, 0, &mut feed_len);
        assert_eq!(prev, 0);
        assert_eq!(feed_len, 0);
        // First kill of the new match now feeds.
        assert_eq!(kills_delta(prev, 1), KillsDelta::Kill);
        step(&mut prev, 1, &mut feed_len);
        assert_eq!(prev, 1);
        assert_eq!(feed_len, 1);
        // Steady state does not feed again.
        assert_eq!(kills_delta(prev, 1), KillsDelta::None);
        step(&mut prev, 1, &mut feed_len);
        assert_eq!(prev, 1);
        assert_eq!(feed_len, 1);
        // Resync from any previous count never reports Kill.
        for cur in 0..5u32 {
            assert_eq!(kills_delta(5, cur), KillsDelta::Resync);
            assert_ne!(kills_delta(5, cur), KillsDelta::Kill);
        }
    }

    #[test]
    fn relative_zone_direction_sectors() {
        let d = 10.0f32;
        let diag = 7.07f32;
        // Yaw 0: camera faces -Z (North), right is +X.
        assert_eq!(relative_zone_direction(0.0, 0.0, -d), "AHEAD");
        assert_eq!(relative_zone_direction(0.0, d, 0.0), "RIGHT");
        assert_eq!(relative_zone_direction(0.0, 0.0, d), "BEHIND");
        assert_eq!(relative_zone_direction(0.0, -d, 0.0), "LEFT");
        assert_eq!(relative_zone_direction(0.0, diag, -diag), "AHEAD-R");
        assert_eq!(relative_zone_direction(0.0, -diag, -diag), "AHEAD-L");
        assert_eq!(relative_zone_direction(0.0, diag, diag), "BACK-R");
        assert_eq!(relative_zone_direction(0.0, -diag, diag), "BACK-L");
        // Yaw FRAC_PI_2: camera faces -X, right axis is -Z.
        let yaw = std::f32::consts::FRAC_PI_2;
        assert_eq!(relative_zone_direction(yaw, -d, 0.0), "AHEAD");
        assert_eq!(relative_zone_direction(yaw, 0.0, -d), "RIGHT");
        assert_eq!(relative_zone_direction(yaw, 0.0, d), "LEFT");
        // Non-finite inputs fall back to AHEAD.
        for (y, dx, dz) in [
            (f32::NAN, 0.0f32, -d),
            (f32::INFINITY, 0.0, -d),
            (0.0, f32::NAN, 0.0),
            (0.0, f32::INFINITY, 0.0),
            (0.0, 0.0, f32::NAN),
            (0.0, 0.0, f32::NEG_INFINITY),
            (f32::NEG_INFINITY, f32::NAN, f32::INFINITY),
        ] {
            assert_eq!(relative_zone_direction(y, dx, dz), "AHEAD");
        }
    }

    #[test]
    fn zone_bearing_hint_inside_outside_and_safe() {
        let centre = Vec3::ZERO;
        let r = 10.0f32;
        // Inside and exactly on the boundary.
        assert_eq!(
            zone_bearing_hint(0.0, Vec3::new(0.0, 0.0, 0.0), centre, r),
            "ZONE IN"
        );
        assert_eq!(
            zone_bearing_hint(0.0, Vec3::new(10.0, 0.0, 0.0), centre, r),
            "ZONE IN"
        );
        // Outside: direction is toward the centre (from player -20 -> +X is RIGHT).
        assert_eq!(
            zone_bearing_hint(0.0, Vec3::new(-20.0, 0.0, 0.0), centre, r),
            "ZONE RIGHT 10m"
        );
        assert_eq!(
            zone_bearing_hint(0.0, Vec3::new(20.0, 0.0, 0.0), centre, r),
            "ZONE LEFT 10m"
        );
        assert_eq!(
            zone_bearing_hint(0.0, Vec3::new(0.0, 0.0, 20.0), centre, r),
            "ZONE AHEAD 10m"
        );
        assert_eq!(
            zone_bearing_hint(0.0, Vec3::new(0.0, 0.0, -20.0), centre, r),
            "ZONE BEHIND 10m"
        );
        // Outside by 0.2 m rounds up to 1 m.
        assert_eq!(
            zone_bearing_hint(0.0, Vec3::new(-10.2, 0.0, 0.0), centre, r),
            "ZONE RIGHT 1m"
        );
        // Vertical offset is ignored (horizontal cylinder).
        assert_eq!(
            zone_bearing_hint(0.0, Vec3::new(-20.0, 99.0, 0.0), centre, r),
            "ZONE RIGHT 10m"
        );
        // Yaw FRAC_PI_2 faces -X: the centre at +X is then directly behind.
        let yaw = std::f32::consts::FRAC_PI_2;
        assert_eq!(
            zone_bearing_hint(yaw, Vec3::new(-20.0, 0.0, 0.0), centre, r),
            "ZONE BEHIND 10m"
        );
        let pos = Vec3::new(-20.0, 0.0, 0.0);
        let expected_dir = relative_zone_direction(yaw, centre.x - pos.x, centre.z - pos.z);
        assert_eq!(expected_dir, "BEHIND");
        assert_eq!(
            zone_bearing_hint(yaw, pos, centre, r),
            format!("ZONE {expected_dir} 10m")
        );
        // Non-finite inputs and non-positive radius -> "ZONE ?".
        assert_eq!(zone_bearing_hint(f32::NAN, pos, centre, r), "ZONE ?");
        assert_eq!(
            zone_bearing_hint(0.0, Vec3::new(f32::NAN, 0.0, 0.0), centre, r),
            "ZONE ?"
        );
        assert_eq!(
            zone_bearing_hint(0.0, Vec3::new(0.0, f32::INFINITY, 0.0), centre, r),
            "ZONE ?"
        );
        assert_eq!(
            zone_bearing_hint(0.0, pos, Vec3::new(0.0, 0.0, f32::NAN), r),
            "ZONE ?"
        );
        assert_eq!(zone_bearing_hint(0.0, pos, centre, f32::NAN), "ZONE ?");
        assert_eq!(zone_bearing_hint(0.0, pos, centre, f32::INFINITY), "ZONE ?");
        assert_eq!(zone_bearing_hint(0.0, pos, centre, 0.0), "ZONE ?");
        assert_eq!(zone_bearing_hint(0.0, pos, centre, -5.0), "ZONE ?");
        // Huge overshoot is capped at 9999 m and stays finite/deterministic.
        let huge = zone_bearing_hint(0.0, Vec3::new(-1e9, 0.0, 0.0), centre, r);
        assert_eq!(huge, "ZONE RIGHT 9999m");
        assert!(huge.contains("ZONE RIGHT 9999m"));
        assert_eq!(
            huge,
            zone_bearing_hint(0.0, Vec3::new(-1e9, 0.0, 0.0), centre, r)
        );
        assert!(!huge.contains('\n') && !huge.contains('\r'));
    }

    #[test]
    fn ammo_reload_hint_only_live_alive_low_not_reloading() {
        const HINT: &str = " | R: RELOAD";
        for bits in 0u8..16 {
            let live = bits & 1 != 0;
            let reloading = bits & 2 != 0;
            let low_ammo = bits & 4 != 0;
            let alive = bits & 8 != 0;
            let expected = if live && alive && !reloading && low_ammo {
                HINT
            } else {
                ""
            };
            let got = ammo_reload_hint(live, reloading, low_ammo, alive);
            assert_eq!(
                got, expected,
                "live={live} reloading={reloading} low_ammo={low_ammo} alive={alive}"
            );
            // Deterministic: repeated calls return the same suffix.
            assert_eq!(
                got,
                ammo_reload_hint(live, reloading, low_ammo, alive),
                "non-deterministic for live={live} reloading={reloading} low={low_ammo} alive={alive}"
            );
            if live && alive && !reloading && low_ammo {
                assert_eq!(got, " | R: RELOAD");
            } else {
                assert_eq!(got, "");
            }
        }
        // Explicit key negatives.
        assert_eq!(ammo_reload_hint(true, false, true, true), HINT);
        assert_eq!(ammo_reload_hint(true, true, true, true), "");
        assert_eq!(ammo_reload_hint(true, false, true, false), "");
        assert_eq!(ammo_reload_hint(false, false, true, true), "");
        assert_eq!(ammo_reload_hint(true, false, false, true), "");
    }

    #[test]
    fn weapon_slots_line_formats_slots_and_marks_active() {
        assert_eq!(weapon_slots_line(&[], "rifle"), "");
        assert_eq!(
            weapon_slots_line(&[("rifle", "Rifle", 30)], "rifle"),
            "[1 RIFLE 30]"
        );
        assert_eq!(
            weapon_slots_line(&[("rifle", "Rifle", 30)], "smg"),
            "1 RIFLE 30"
        );
        let two = [("rifle", "Rifle", 30), ("smg", "SMG", 18)];
        let rifle = weapon_slots_line(&two, "rifle");
        assert_eq!(rifle, "[1 RIFLE 30]  2 SMG 18");
        let smg = weapon_slots_line(&two, "smg");
        assert_eq!(smg, "1 RIFLE 30  [2 SMG 18]");
        let three = [
            ("rifle", "Rifle", 30),
            ("smg", "SMG", 18),
            ("sniper", "Sniper", 5),
        ];
        let mid = weapon_slots_line(&three, "smg");
        assert_eq!(mid, "1 RIFLE 30  [2 SMG 18]  3 SNIPER 5");
        // Unknown / empty current id: nothing is bracketed.
        assert_eq!(weapon_slots_line(&two, "unknown"), "1 RIFLE 30  2 SMG 18");
        let none = weapon_slots_line(&two, "");
        assert_eq!(none, "1 RIFLE 30  2 SMG 18");
        for out in [&rifle, &smg, &mid, &none] {
            assert!(!out.contains('\n') && !out.contains('\r'), "{out:?}");
        }
        // Deterministic: repeated calls agree.
        assert_eq!(weapon_slots_line(&three, "smg"), mid);
        assert_eq!(weapon_slots_line(&two, "rifle"), rifle);
    }

    #[test]
    fn weapon_slots_line_trims_names_and_falls_back_to_id() {
        // Names are trimmed and upper-cased; internal spaces are preserved.
        assert_eq!(
            weapon_slots_line(&[("lmg", "  Light Machine Gun  ", 75)], "lmg"),
            "[1 LIGHT MACHINE GUN 75]"
        );
        // Blank name falls back to the trimmed, upper-cased id; ammo 0 is kept.
        assert_eq!(
            weapon_slots_line(&[(" smg ", "   ", 0)], " smg "),
            "[1 SMG 0]"
        );
        assert_eq!(weapon_slots_line(&[(" smg ", "   ", 0)], "smg"), "1 SMG 0");
        // Active-slot matching is exact id equality: trailing whitespace in
        // the slot id does not match a trimmed current id (and vice versa).
        assert_eq!(weapon_slots_line(&[("smg ", "SMG", 18)], "smg"), "1 SMG 18");
        assert_eq!(weapon_slots_line(&[("smg", "SMG", 18)], "smg "), "1 SMG 18");
        assert_eq!(
            weapon_slots_line(&[("smg ", "SMG", 18)], "smg "),
            "[1 SMG 18]"
        );
        // Every catalog weapon renders as a slot with its 1-based number,
        // upper-cased name/id and ammo count; output is finite deterministic.
        let catalog = crate::game::weapon_catalog();
        assert!(!catalog.is_empty());
        for w in &catalog {
            let ammo = w.mag_size;
            let out = weapon_slots_line(&[(&w.id, &w.name, ammo)], &w.id);
            let label = if w.name.trim().is_empty() {
                w.id.trim().to_uppercase()
            } else {
                w.name.trim().to_uppercase()
            };
            assert_eq!(out, format!("[1 {label} {ammo}]"));
            assert_eq!(out, weapon_slots_line(&[(&w.id, &w.name, ammo)], &w.id));
            assert!(!out.contains('\n') && !out.contains('\r'));
        }
    }

    #[test]
    fn weapon_slots_line_handles_many_slots() {
        let catalog = crate::game::weapon_catalog();
        assert!(catalog.len() >= 5, "catalog has {} weapons", catalog.len());
        let five: Vec<_> = catalog.iter().take(5).collect();
        let ammo = [30u32, 18, 5, 0, 40];
        let slots: Vec<(&str, &str, u32)> = five
            .iter()
            .zip(ammo)
            .map(|(w, a)| (w.id.as_str(), w.name.as_str(), a))
            .collect();
        let active = five[4].id.as_str();
        let out = weapon_slots_line(&slots, active);
        assert!(!out.contains('\n') && !out.contains('\r'), "{out:?}");
        assert_eq!(out.matches("  ").count(), 4, "{out:?}");
        assert_eq!(out.matches('[').count(), 1, "{out:?}");
        assert_eq!(out.matches(']').count(), 1, "{out:?}");
        assert!(out.starts_with("1 "), "{out:?}");
        assert!(out.ends_with(']'), "{out:?}");
        for (i, (w, a)) in five.iter().zip(ammo).enumerate() {
            let label = if w.name.trim().is_empty() {
                w.id.trim().to_uppercase()
            } else {
                w.name.trim().to_uppercase()
            };
            let seg = if i == 4 {
                format!("[{0} {label} {a}]", i + 1)
            } else {
                format!("{0} {label} {a}", i + 1)
            };
            assert!(out.contains(&seg), "missing {seg:?} in {out:?}");
        }
        assert_eq!(out, weapon_slots_line(&slots, active));
    }

    /// Expected strip for a zone marker at pad index `idx` (0..=8, where
    /// index 4 is the centre tick): the normal `compass_line` output with
    /// only that pad symbol replaced by `Z`.
    fn compass_with_z_at(yaw: f32, idx: usize) -> String {
        let normal = compass_line(yaw);
        let (head, pad) = normal.split_once("  ").expect("header/pad separator");
        let toks: Vec<&str> = pad.split(' ').collect();
        assert_eq!(toks.len(), 9, "pad tokens: {pad:?}");
        let mut out = String::with_capacity(normal.len());
        out.push_str(head);
        out.push_str("  ");
        for (i, t) in toks.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(if i == idx { "Z" } else { t });
        }
        out
    }

    #[test]
    fn compass_line_marked_none_matches_compass_line() {
        let q = std::f32::consts::FRAC_PI_2;
        for yaw in [0.0f32, -q, std::f32::consts::PI, q, 0.37, -1.23] {
            assert_eq!(compass_line_marked(yaw, None), compass_line(yaw));
        }
        // Marker symbols land on the requested tick without shifting spaces.
        for idx in 0..9usize {
            let off = idx as i32 - 4;
            let marked = compass_line_marked(0.0, Some(off));
            assert_eq!(marked, compass_with_z_at(0.0, idx), "idx={idx}");
            assert_eq!(marked.len(), compass_line(0.0).len());
            assert_eq!(marked.split_whitespace().filter(|t| *t == "Z").count(), 1);
        }
    }

    #[test]
    fn compass_line_with_zone_marks_in_view_and_handles_edges() {
        let pos = Vec3::ZERO;
        let r = 10.0f32;
        let north = Vec3::new(0.0, 0.0, -100.0);

        // Facing North (yaw 0), target due North: marker at centre tick (off 0).
        let ahead = compass_line_with_zone(0.0, pos, north, r);
        assert_eq!(ahead, compass_with_z_at(0.0, 4));
        assert!(ahead.starts_with("N 000  "), "{ahead}");
        assert!(ahead.contains(" Z "), "{ahead}");
        assert_eq!(ahead, compass_line(0.0).replacen(" N ", " Z ", 1));

        // 45 deg right (NE): off +3 -> pad index 7.
        let ne = Vec3::new(70.71, 0.0, -70.71);
        let right = compass_line_with_zone(0.0, pos, ne, r);
        assert_eq!(right, compass_with_z_at(0.0, 7));
        assert!(right.starts_with("N 000  "), "{right}");
        assert!(right.ends_with(" Z ."), "{right}");
        // 45 deg left (NW): off -3 -> pad index 1.
        let nw = Vec3::new(-70.71, 0.0, -70.71);
        let left = compass_line_with_zone(0.0, pos, nw, r);
        assert_eq!(left, compass_with_z_at(0.0, 1));
        assert!(left.starts_with("N 000  "), "{left}");

        // Boundary +60 deg (bearing 60): rightmost tick, off +4 -> index 8.
        let b60 = Vec3::new(86.60254, 0.0, -50.0);
        let edge_r = compass_line_with_zone(0.0, pos, b60, r);
        assert_eq!(edge_r, compass_with_z_at(0.0, 8));
        assert!(edge_r.ends_with(" Z"), "{edge_r}");
        // Boundary -60 deg (bearing 300): leftmost tick, off -4 -> index 0.
        let edge_l = Vec3::new(-86.60254, 0.0, -50.0);
        let edge_l_out = compass_line_with_zone(0.0, pos, edge_l, r);
        assert_eq!(edge_l_out, compass_with_z_at(0.0, 0));
        assert!(edge_l_out.starts_with("N 000  Z "), "{edge_l_out}");

        // Out of view: target due East is +90 deg from North -> plain strip.
        let east = Vec3::new(100.0, 0.0, 0.0);
        assert_eq!(compass_line_with_zone(0.0, pos, east, r), compass_line(0.0));

        // Inside zone, on boundary, and zero horizontal distance -> plain strip.
        for c in [
            Vec3::new(0.0, 0.0, -5.0),
            Vec3::new(0.0, 0.0, -10.0),
            Vec3::ZERO,
        ] {
            assert_eq!(
                compass_line_with_zone(0.0, pos, c, r),
                compass_line(0.0),
                "centre={c:?}"
            );
        }
        // Vertical offset is ignored for the horizontal cylinder test.
        let high = Vec3::new(0.0, 500.0, -100.0);
        assert_eq!(
            compass_line_with_zone(0.0, pos, high, r),
            compass_with_z_at(0.0, 4)
        );

        // Wrap-around: yaw 10 deg faces heading 350; target bearing 10 deg
        // gives delta +20 -> off +1 -> pad index 5.
        let yaw = 10.0f32.to_radians();
        assert!(
            compass_line(yaw).starts_with("N 350"),
            "{}",
            compass_line(yaw)
        );
        let t10 = 10.0f32.to_radians();
        let target10 = Vec3::new(t10.sin() * 100.0, 0.0, -t10.cos() * 100.0);
        let wrapped = compass_line_with_zone(yaw, pos, target10, r);
        assert_eq!(wrapped, compass_with_z_at(yaw, 5));
        assert!(wrapped.starts_with("N 350  "), "{wrapped}");
        // Just inside the wrap on the left: target bearing 340 -> delta -10 ->
        // off -1 -> pad index 3.
        let t340 = 340.0f32.to_radians();
        let target340 = Vec3::new(t340.sin() * 100.0, 0.0, -t340.cos() * 100.0);
        assert_eq!(
            compass_line_with_zone(yaw, pos, target340, r),
            compass_with_z_at(yaw, 3)
        );

        // Invalid inputs fall back to the plain strip.
        for yaw_bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let out = compass_line_with_zone(yaw_bad, pos, north, r);
            assert_eq!(out, compass_line(yaw_bad));
        }
        let nan_pos = Vec3::new(f32::NAN, 0.0, 0.0);
        assert_eq!(
            compass_line_with_zone(0.0, nan_pos, north, r),
            compass_line(0.0)
        );
        let inf_centre = Vec3::new(f32::INFINITY, 0.0, 0.0);
        assert_eq!(
            compass_line_with_zone(0.0, pos, inf_centre, r),
            compass_line(0.0)
        );
        for radius in [f32::NAN, f32::INFINITY, 0.0, -5.0] {
            assert_eq!(
                compass_line_with_zone(0.0, pos, north, radius),
                compass_line(0.0),
                "radius={radius}"
            );
        }
    }

    fn srgba_close(a: Color, b: Color, tol: f32) -> bool {
        let (a, b) = (a.to_srgba(), b.to_srgba());
        (a.red - b.red).abs() <= tol
            && (a.green - b.green).abs() <= tol
            && (a.blue - b.blue).abs() <= tol
            && (a.alpha - b.alpha).abs() <= tol
    }

    #[test]
    fn shield_fill_color_flash_wins_and_normal_cases() {
        // A fresh shield-hit flash wins even when shield is low.
        assert!(srgba_close(
            shield_fill_color(0.1, 0.2, 1.0),
            SHIELD_FLASH_COLOR,
            1e-6
        ));
        // Exactly at the tint threshold does not flash: frac 1.0 -> normal.
        assert!(srgba_close(
            shield_fill_color(1.0, SHIELD_FLASH_TINT_MIN, 1.0),
            SHIELD_COLOR,
            1e-6
        ));
        // Above a quarter and at full shield stay on the normal colour.
        assert!(srgba_close(
            shield_fill_color(1.0, 0.0, 1.0),
            SHIELD_COLOR,
            1e-6
        ));
        assert!(srgba_close(
            shield_fill_color(0.3, 0.0, 2.0),
            SHIELD_COLOR,
            1e-6
        ));
        // Empty shield does not pulse.
        assert!(srgba_close(
            shield_fill_color(0.0, 0.0, 1.0),
            SHIELD_COLOR,
            1e-6
        ));
        // Non-finite flash is treated as 0 -> normal at full shield.
        assert!(srgba_close(
            shield_fill_color(1.0, f32::NAN, 1.0),
            SHIELD_COLOR,
            1e-6
        ));
        // Non-finite, negative and over-one fractions fall back to normal.
        assert!(srgba_close(
            shield_fill_color(f32::NAN, 0.0, 1.0),
            SHIELD_COLOR,
            1e-6
        ));
        assert!(srgba_close(
            shield_fill_color(-0.1, 0.0, 1.0),
            SHIELD_COLOR,
            1e-6
        ));
        assert!(srgba_close(
            shield_fill_color(1.5, 0.0, 1.0),
            SHIELD_COLOR,
            1e-6
        ));
        // Non-finite flash on a low shield falls through to the pulse path
        // and yields a finite colour.
        for bad_flash in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = shield_fill_color(0.1, bad_flash, 1.0).to_srgba();
            assert!(c.red.is_finite() && c.green.is_finite() && c.blue.is_finite());
            assert!(c.red.is_finite() && c.alpha.is_finite());
            assert!(!srgba_close(
                shield_fill_color(0.1, bad_flash, 1.0),
                SHIELD_FLASH_COLOR,
                1e-6
            ));
        }
    }

    #[test]
    fn shield_flash_tint_at_pulses_bounded_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let rate = SHIELD_FLASH_PULSE_RAD_PER_S;
        assert!((rate - 10.0).abs() <= 1e-6, "rate={rate}");
        assert!(rate > 0.0);
        let base = SHIELD_FLASH_COLOR.to_srgba();
        let crest = SHIELD_FLASH_PULSE_COLOR.to_srgba();
        assert!((base.red - 0.55).abs() <= 1e-6);
        assert!((base.green - 0.85).abs() <= 1e-6);
        assert!((base.blue - 1.0).abs() <= 1e-6);
        assert!((crest.red - 0.78).abs() <= 1e-6);
        assert!((crest.green - 0.94).abs() <= 1e-6);
        assert!((crest.blue - 1.0).abs() <= 1e-6);
        assert!(crest.red > base.red);
        assert!(crest.green > base.green);
        // Non-finite t falls back to the base flash colour.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = shield_flash_tint_at(bad_t).to_srgba();
            assert!((c.red - base.red).abs() <= 1e-6, "bad_t={bad_t}");
            assert!((c.green - base.green).abs() <= 1e-6, "bad_t={bad_t}");
            assert!((c.blue - base.blue).abs() <= 1e-6, "bad_t={bad_t}");
            assert!((c.alpha - 1.0).abs() <= 1e-6, "bad_t={bad_t}");
        }
        // Trough returns base; crest returns the icy pulse colour.
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let trough = shield_flash_tint_at(trough_t).to_srgba();
        assert!((trough.red - base.red).abs() <= 1e-5);
        assert!((trough.green - base.green).abs() <= 1e-5);
        assert!((trough.blue - base.blue).abs() <= 1e-5);
        let crest_t = FRAC_PI_2 / rate;
        let peak = shield_flash_tint_at(crest_t).to_srgba();
        assert!((peak.red - crest.red).abs() <= 1e-5);
        assert!((peak.green - crest.green).abs() <= 1e-5);
        assert!((peak.blue - crest.blue).abs() <= 1e-5);
        // At t = 0 the pulse starts at the channel midpoint.
        let zero = shield_flash_tint_at(0.0).to_srgba();
        assert!((zero.red - (base.red + (crest.red - base.red) * 0.5)).abs() <= 1e-5);
        assert!((zero.green - (base.green + (crest.green - base.green) * 0.5)).abs() <= 1e-5);
        assert!((zero.blue - (base.blue + (crest.blue - base.blue) * 0.5)).abs() <= 1e-5);
        // Sweep one full period: finite, bounded, opaque, deterministic.
        for i in 0..120 {
            let t = (TAU / rate) * i as f32 / 119.0;
            let c = shield_flash_tint_at(t).to_srgba();
            for (ch, lo, hi) in [
                (c.red, base.red.min(crest.red), base.red.max(crest.red)),
                (
                    c.green,
                    base.green.min(crest.green),
                    base.green.max(crest.green),
                ),
                (c.blue, base.blue.min(crest.blue), base.blue.max(crest.blue)),
            ] {
                assert!(ch.is_finite(), "t={t}");
                assert!(ch >= lo - 1e-5 && ch <= hi + 1e-5, "t={t} ch={ch}");
            }
            assert!((c.alpha - 1.0).abs() <= 1e-6, "t={t}");
            assert_eq!(c, shield_flash_tint_at(t).to_srgba(), "t={t}");
        }
        // Deterministic bits.
        assert_eq!(
            shield_flash_tint_at(0.42).to_srgba(),
            shield_flash_tint_at(0.42).to_srgba()
        );
        // Periodic with TAU / rate.
        assert!(srgba_close(
            shield_flash_tint_at(0.31 + TAU / rate),
            shield_flash_tint_at(0.31),
            1e-4
        ));
    }

    #[test]
    fn shield_fill_color_at_pulses_flash_only_and_composes() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let rate = SHIELD_FLASH_PULSE_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        assert!(TAU / rate > 0.0);
        // Active flash follows the pulsing flash tint, not a flat colour.
        assert_eq!(
            shield_fill_color_at(0.5, 0.2, crest_t).to_srgba(),
            shield_flash_tint_at(crest_t).to_srgba()
        );
        assert_eq!(
            shield_fill_color_at(0.5, 0.2, trough_t).to_srgba(),
            shield_flash_tint_at(trough_t).to_srgba()
        );
        assert!(srgba_close(
            shield_fill_color_at(0.5, 0.2, crest_t),
            shield_flash_tint_at(crest_t),
            1e-6
        ));
        assert!(srgba_close(
            shield_fill_color_at(0.5, 0.2, trough_t),
            shield_flash_tint_at(trough_t),
            1e-6
        ));
        // Low shield with an active flash shows the flash pulse colour, not
        // the low-shield pulse.
        let low_flash = shield_fill_color_at(0.1, 0.2, crest_t);
        assert!(srgba_close(low_flash, shield_flash_tint_at(crest_t), 1e-6));
        assert!(!srgba_close(
            low_flash,
            shield_fill_color(0.1, 0.0, crest_t),
            1e-6
        ));
        // At or below threshold / non-finite flash delegates unchanged.
        for flash in [0.0f32, 0.02, 0.05, f32::NAN] {
            for (frac, t) in [(0.5f32, 1.0f32), (0.1, 2.0), (0.0, 0.5), (1.0, 0.0)] {
                let a = shield_fill_color_at(frac, flash, t);
                let b = shield_fill_color(frac, flash, t);
                assert!(srgba_close(a, b, 1e-6), "flash={flash} frac={frac} t={t}");
                assert_eq!(
                    a.to_srgba(),
                    shield_fill_color_at(frac, flash, t).to_srgba(),
                    "flash={flash} frac={frac} t={t}"
                );
                assert_eq!(a.to_srgba().red.to_bits(), b.to_srgba().red.to_bits());
            }
        }
        // Threshold boundary: 0.05 delegates, 0.06 pulses.
        assert!(srgba_close(
            shield_fill_color_at(1.0, 0.05, crest_t),
            shield_fill_color(1.0, 0.05, crest_t),
            1e-6
        ));
        assert!(!srgba_close(
            shield_fill_color_at(1.0, 0.05, crest_t),
            shield_flash_tint_at(crest_t),
            1e-6
        ));
        assert!(srgba_close(
            shield_fill_color_at(1.0, 0.06, crest_t),
            shield_flash_tint_at(crest_t),
            1e-6
        ));
        // Deterministic bits.
        assert_eq!(
            shield_fill_color_at(0.1, 0.3, 0.77).to_srgba(),
            shield_fill_color_at(0.1, 0.3, 0.77).to_srgba()
        );
    }

    #[test]
    fn shield_fill_color_low_shield_pulses_bounded_and_safe() {
        let lo = SHIELD_LOW_COLOR.to_srgba();
        let hi = SHIELD_LOW_PULSE_COLOR.to_srgba();
        for frac in [0.01f32, 0.1, 0.25] {
            let mut min_g = f32::INFINITY;
            let mut max_g = f32::NEG_INFINITY;
            for i in 0..200 {
                let t = i as f32 * 0.031;
                let c = shield_fill_color(frac, 0.0, t).to_srgba();
                assert!(
                    c.red.is_finite() && c.green.is_finite() && c.blue.is_finite(),
                    "frac={frac} t={t}"
                );
                for ch in [c.red, c.green, c.blue] {
                    assert!((0.0..=1.0).contains(&ch), "frac={frac} t={t} ch={ch}");
                }
                assert!((c.alpha - 1.0).abs() <= 1e-6, "frac={frac} t={t}");
                assert!(
                    c.red >= lo.red.min(hi.red) - 1e-4
                        && c.red <= lo.red.max(hi.red) + 1e-4
                        && c.green >= lo.green.min(hi.green) - 1e-4
                        && c.green <= lo.green.max(hi.green) + 1e-4
                        && c.blue >= lo.blue.min(hi.blue) - 1e-4
                        && c.blue <= lo.blue.max(hi.blue) + 1e-4,
                    "frac={frac} t={t} out of palette: {c:?}"
                );
                min_g = min_g.min(c.green);
                max_g = max_g.max(c.green);
            }
            assert!(
                max_g - min_g >= (hi.green - lo.green) * 0.95,
                "frac={frac} green span {min_g}..{max_g} too small"
            );
        }

        let mid = Color::srgba(
            lo.red + (hi.red - lo.red) * 0.5,
            lo.green + (hi.green - lo.green) * 0.5,
            lo.blue + (hi.blue - lo.blue) * 0.5,
            1.0,
        );
        // At t = 0 the pulse starts at the channel midpoint.
        assert!(srgba_close(shield_fill_color(0.1, 0.0, 0.0), mid, 1e-4));
        // Crest reaches the bright pulse colour; trough returns to deep blue.
        let crest_t = std::f32::consts::FRAC_PI_2 / SHIELD_PULSE_RAD_PER_S;
        assert!(srgba_close(
            shield_fill_color(0.1, 0.0, crest_t),
            SHIELD_LOW_PULSE_COLOR,
            1e-4
        ));
        let trough_t = 1.5 * std::f32::consts::PI / SHIELD_PULSE_RAD_PER_S;
        assert!(srgba_close(
            shield_fill_color(0.1, 0.0, trough_t),
            SHIELD_LOW_COLOR,
            1e-4
        ));
        // One full period returns to the same colour.
        let period = 2.0 * std::f32::consts::PI / SHIELD_PULSE_RAD_PER_S;
        assert!(srgba_close(
            shield_fill_color(0.1, 0.0, 0.37),
            shield_fill_color(0.1, 0.0, 0.37 + period),
            1e-4
        ));
        // Non-finite t rests safely at the t = 0 midpoint.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                srgba_close(shield_fill_color(0.1, 0.0, bad_t), mid, 1e-6),
                "bad_t={bad_t}"
            );
        }
        // Deterministic.
        assert_eq!(
            shield_fill_color(0.1, 0.0, 0.42).to_srgba(),
            shield_fill_color(0.1, 0.0, 0.42).to_srgba()
        );
        // The low-shield pulse is visually distinct from the normal bar and
        // its bright peak is not the same as the hit-flash colour.
        let crest = shield_fill_color(0.1, 0.0, crest_t).to_srgba();
        let normal = SHIELD_COLOR.to_srgba();
        let dist = ((crest.red - normal.red).powi(2)
            + (crest.green - normal.green).powi(2)
            + (crest.blue - normal.blue).powi(2))
        .sqrt();
        assert!(
            dist > 0.01,
            "crest {crest:?} too close to normal {normal:?}"
        );
        assert!(
            !srgba_close(SHIELD_LOW_COLOR, SHIELD_FLASH_COLOR, 1e-6),
            "low-shield trough should differ from hit flash"
        );
    }

    #[test]
    fn grapple_hud_line_reports_phase_rejection_and_range() {
        let zero = Vec3::ZERO;
        let valid_aim = Some(Vec3::new(0.0, 0.0, -16.0));

        // Rejection (finite positive timer) wins over every phase.
        assert_eq!(
            grapple_hud_line(GrapplePhase::Ready, 0.5, 0.0, None, zero),
            "GRAPPLE REJECTED"
        );
        assert_eq!(
            grapple_hud_line(GrapplePhase::Attached, 0.5, 0.0, valid_aim, zero),
            "GRAPPLE REJECTED"
        );
        assert_eq!(
            grapple_hud_line(GrapplePhase::Cooldown, 0.5, 2.3, valid_aim, zero),
            "GRAPPLE REJECTED"
        );
        // Zero, negative, NaN, and non-finite timers are not rejected.
        assert_eq!(
            grapple_hud_line(GrapplePhase::Ready, 0.0, 0.0, None, zero),
            "GRAPPLE READY"
        );
        assert_eq!(
            grapple_hud_line(GrapplePhase::Ready, -0.5, 0.0, None, zero),
            "GRAPPLE READY"
        );
        assert_eq!(
            grapple_hud_line(GrapplePhase::Ready, f32::NAN, 0.0, None, zero),
            "GRAPPLE READY"
        );
        assert_eq!(
            grapple_hud_line(GrapplePhase::Ready, f32::INFINITY, 0.0, None, zero),
            "GRAPPLE READY"
        );

        // Attached ignores the aim anchor.
        assert_eq!(
            grapple_hud_line(GrapplePhase::Attached, 0.0, 0.0, valid_aim, zero),
            "GRAPPLE ATTACHED"
        );
        assert_eq!(
            grapple_hud_line(GrapplePhase::Attached, 0.0, 9.9, None, zero),
            "GRAPPLE ATTACHED"
        );

        // Cooldown formatting, including clamps for non-finite/negative cd.
        assert_eq!(
            grapple_hud_line(GrapplePhase::Cooldown, 0.0, 2.34, None, zero),
            "GRAPPLE CD 2.3s"
        );
        assert_eq!(
            grapple_hud_line(GrapplePhase::Cooldown, 0.0, 0.0, None, zero),
            "GRAPPLE CD 0.0s"
        );
        for bad_cd in [f32::NAN, -1.0, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                grapple_hud_line(GrapplePhase::Cooldown, 0.0, bad_cd, None, zero),
                "GRAPPLE CD 0.0s",
                "bad_cd={bad_cd}"
            );
        }

        // Ready without a usable finite anchor falls back to plain text.
        assert_eq!(
            grapple_hud_line(GrapplePhase::Ready, 0.0, 0.0, None, zero),
            "GRAPPLE READY"
        );
        assert_eq!(
            grapple_hud_line(
                GrapplePhase::Ready,
                0.0,
                0.0,
                Some(Vec3::new(f32::NAN, 0.0, 0.0)),
                zero
            ),
            "GRAPPLE READY"
        );
        assert_eq!(
            grapple_hud_line(
                GrapplePhase::Ready,
                0.0,
                0.0,
                Some(Vec3::new(0.0, f32::INFINITY, 0.0)),
                zero
            ),
            "GRAPPLE READY"
        );
        for bad_eye in [
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::new(0.0, f32::INFINITY, 0.0),
        ] {
            assert_eq!(
                grapple_hud_line(GrapplePhase::Ready, 0.0, 0.0, valid_aim, bad_eye),
                "GRAPPLE READY",
                "bad_eye={bad_eye:?}"
            );
        }
        // Finite inputs whose separation overflows to infinity also fall back.
        assert_eq!(
            grapple_hud_line(
                GrapplePhase::Ready,
                0.0,
                0.0,
                Some(Vec3::new(f32::MAX, 0.0, 0.0)),
                Vec3::new(-f32::MAX, 0.0, 0.0)
            ),
            "GRAPPLE READY"
        );

        // Ready with a valid finite anchor reports the rounded range.
        let cases = [
            (Vec3::new(0.0, 0.0, -16.0), zero, "GRAPPLE READY 16m"),
            (Vec3::new(3.0, 4.0, 12.0), zero, "GRAPPLE READY 13m"),
            (Vec3::new(0.0, 0.0, 15.6), zero, "GRAPPLE READY 16m"),
            (
                Vec3::new(1.0, 2.0, 3.0),
                Vec3::new(1.0, 2.0, 3.0),
                "GRAPPLE READY 0m",
            ),
        ];
        for (aim, eye, expected) in cases {
            let got = grapple_hud_line(GrapplePhase::Ready, 0.0, 0.0, Some(aim), eye);
            assert_eq!(got, expected, "aim={aim:?} eye={eye:?}");
            // Deterministic and single-line printable ASCII.
            assert_eq!(
                got,
                grapple_hud_line(GrapplePhase::Ready, 0.0, 0.0, Some(aim), eye)
            );
            assert!(!got.contains('\n') && !got.contains('\r'));
            assert!(got.is_ascii() && got.chars().all(|c| c.is_ascii_graphic() || c == ' '));
        }
        // Every branch stays single-line printable ASCII.
        for line in [
            grapple_hud_line(GrapplePhase::Ready, 0.5, 0.0, None, zero),
            grapple_hud_line(GrapplePhase::Attached, 0.0, 0.0, None, zero),
            grapple_hud_line(GrapplePhase::Cooldown, 0.0, 2.34, None, zero),
            grapple_hud_line(GrapplePhase::Ready, 0.0, 0.0, None, zero),
        ] {
            assert!(!line.is_empty());
            assert!(!line.contains('\n') && !line.contains('\r'), "{line:?}");
            assert!(line.is_ascii(), "{line:?}");
            assert!(
                line.chars().all(|c| c.is_ascii_graphic() || c == ' '),
                "{line:?}"
            );
        }
    }

    #[test]
    fn grapple_line_color_matches_state_palette() {
        let ready = GRAPPLE_READY_COLOR;
        let attached = GRAPPLE_ATTACHED_COLOR;
        let cooldown = GRAPPLE_COOLDOWN_COLOR;
        let reject = GRAPPLE_REJECT_COLOR;
        let reject_pulse = GRAPPLE_REJECT_PULSE_COLOR;
        let rate = GRAPPLE_REJECT_PULSE_RAD_PER_S;
        let phases = [
            GrapplePhase::Ready,
            GrapplePhase::Attached,
            GrapplePhase::Cooldown,
        ];

        // State palette mapping.
        assert_eq!(grapple_line_color(GrapplePhase::Ready, 0.0, 0.0), ready);
        assert_eq!(
            grapple_line_color(GrapplePhase::Attached, 0.0, 0.0),
            attached
        );
        assert_eq!(
            grapple_line_color(GrapplePhase::Cooldown, 0.0, 0.0),
            cooldown
        );
        // Same rejection rule as grapple_hud_line: only finite positive timers
        // count; zero, negative and non-finite timers fall through to the phase.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.2] {
            assert_eq!(
                grapple_line_color(GrapplePhase::Ready, bad, 0.0),
                ready,
                "bad={bad}"
            );
            assert_eq!(
                grapple_line_color(GrapplePhase::Attached, bad, 0.0),
                attached,
                "bad={bad}"
            );
            assert_eq!(
                grapple_line_color(GrapplePhase::Cooldown, bad, 0.0),
                cooldown,
                "bad={bad}"
            );
        }
        // Always opaque, finite, in range and deterministic.
        for phase in phases {
            for (rej, t) in [(0.0, 0.0), (0.5, 0.2), (0.5, f32::NAN)] {
                let c = grapple_line_color(phase, rej, t).to_srgba();
                for v in [c.red, c.green, c.blue, c.alpha] {
                    assert!(v.is_finite(), "rej={rej} t={t} c={c:?}");
                    assert!((0.0..=1.0).contains(&v), "rej={rej} t={t} c={c:?}");
                }
                assert!((c.alpha - 1.0).abs() <= 1e-6, "alpha={}", c.alpha);
                assert_eq!(c, grapple_line_color(phase, rej, t).to_srgba());
            }
        }
        // State colours are pairwise distinct.
        let state_colors = [ready.to_srgba(), attached.to_srgba(), cooldown.to_srgba()];
        for i in 0..state_colors.len() {
            for j in (i + 1)..state_colors.len() {
                let a = state_colors[i];
                let b = state_colors[j];
                let dist =
                    (a.red - b.red).abs() + (a.green - b.green).abs() + (a.blue - b.blue).abs();
                assert!(
                    dist > 0.05,
                    "state colours {i} and {j} too similar: {a:?} {b:?}"
                );
            }
        }
        // Raw channel ordering: ready is warm gold (r > g > b), attached is
        // cyan (b > g > r), cooldown is cool slate (b > g > r).
        let g = ready.to_srgba();
        assert!(g.red > g.green && g.green > g.blue, "ready {g:?}");
        let c = attached.to_srgba();
        assert!(c.blue > c.green && c.green > c.red, "attached {c:?}");
        let s = cooldown.to_srgba();
        assert!(s.blue > s.green && s.green > s.red, "cooldown {s:?}");
        // Rejection palette metadata.
        assert!(rate.is_finite() && rate > 0.0, "rate={rate}");
        let lo = reject.to_srgba();
        let hi = reject_pulse.to_srgba();
        assert!(
            (lo.red - hi.red).abs() + (lo.green - hi.green).abs() + (lo.blue - hi.blue).abs()
                > 0.05,
            "trough {lo:?} should differ from crest {hi:?}"
        );
    }

    #[test]
    fn grapple_line_color_pulses_when_rejected() {
        let lo = GRAPPLE_REJECT_COLOR.to_srgba();
        let hi = GRAPPLE_REJECT_PULSE_COLOR.to_srgba();
        let rate = GRAPPLE_REJECT_PULSE_RAD_PER_S;

        // Every palette constant is finite and in range.
        for c in [
            GRAPPLE_READY_COLOR.to_srgba(),
            GRAPPLE_ATTACHED_COLOR.to_srgba(),
            GRAPPLE_COOLDOWN_COLOR.to_srgba(),
            lo,
            hi,
        ] {
            for v in [c.red, c.green, c.blue, c.alpha] {
                assert!(v.is_finite() && (0.0..=1.0).contains(&v), "{v} in {c:?}");
            }
        }

        let mid = Color::srgb(
            lo.red + (hi.red - lo.red) * 0.5,
            lo.green + (hi.green - lo.green) * 0.5,
            lo.blue + (hi.blue - lo.blue) * 0.5,
        );
        let rej = 0.2;

        // t = 0 sits at the midpoint.
        assert!(srgba_close(
            grapple_line_color(GrapplePhase::Ready, rej, 0.0),
            mid,
            1e-4
        ));
        // Crest and trough of the sine.
        let crest_t = 0.5 * std::f32::consts::PI / rate;
        let trough_t = 1.5 * std::f32::consts::PI / rate;
        assert!(srgba_close(
            grapple_line_color(GrapplePhase::Attached, rej, crest_t),
            GRAPPLE_REJECT_PULSE_COLOR,
            1e-4
        ));
        assert!(srgba_close(
            grapple_line_color(GrapplePhase::Cooldown, rej, trough_t),
            GRAPPLE_REJECT_COLOR,
            1e-4
        ));
        // Non-finite t rests at the midpoint.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                srgba_close(
                    grapple_line_color(GrapplePhase::Ready, rej, bad_t),
                    mid,
                    1e-4
                ),
                "bad_t={bad_t}"
            );
        }
        // Periodic with TAU / rate.
        let period = std::f32::consts::TAU / rate;
        assert!(srgba_close(
            grapple_line_color(GrapplePhase::Ready, rej, 0.37),
            grapple_line_color(GrapplePhase::Ready, rej, 0.37 + period),
            1e-4
        ));
        // The rejection pulse overrides every phase, including Ready.
        for phase in [
            GrapplePhase::Ready,
            GrapplePhase::Attached,
            GrapplePhase::Cooldown,
        ] {
            assert!(srgba_close(
                grapple_line_color(phase, rej, crest_t),
                GRAPPLE_REJECT_PULSE_COLOR,
                1e-4
            ));
        }
        assert!(!srgba_close(
            grapple_line_color(GrapplePhase::Ready, rej, 0.0),
            GRAPPLE_READY_COLOR,
            1e-4
        ));
        // Sweep across several periods: finite, opaque, in the trough..crest
        // envelope per channel and deterministic.
        let r_lo = lo.red.min(hi.red) - 1e-5;
        let r_hi = lo.red.max(hi.red) + 1e-5;
        let g_lo = lo.green.min(hi.green) - 1e-5;
        let g_hi = lo.green.max(hi.green) + 1e-5;
        let b_lo = lo.blue.min(hi.blue) - 1e-5;
        let b_hi = lo.blue.max(hi.blue) + 1e-5;
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let c = grapple_line_color(GrapplePhase::Cooldown, rej, t).to_srgba();
            for v in [c.red, c.green, c.blue, c.alpha] {
                assert!(v.is_finite(), "t={t} c={c:?}");
            }
            assert!((c.alpha - 1.0).abs() <= 1e-6, "t={t} alpha={}", c.alpha);
            assert!((r_lo..=r_hi).contains(&c.red), "t={t} c={c:?}");
            assert!((g_lo..=g_hi).contains(&c.green), "t={t} c={c:?}");
            assert!((b_lo..=b_hi).contains(&c.blue), "t={t} c={c:?}");
            assert_eq!(
                c,
                grapple_line_color(GrapplePhase::Cooldown, rej, t).to_srgba()
            );
        }
    }

    #[test]
    fn grapple_ready_pulse_color_breathes_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};

        let base = GRAPPLE_READY_COLOR.to_srgba();
        let crest = GRAPPLE_READY_PULSE_COLOR.to_srgba();
        let rate = GRAPPLE_READY_PULSE_RAD_PER_S;

        // Palette constants: expected sRGB values and in-range finite channels.
        for (got, want) in [(base, [1.0, 0.8, 0.4]), (crest, [1.0, 0.9, 0.62])] {
            for (g, w) in [got.red, got.green, got.blue].into_iter().zip(want) {
                assert!((g - w).abs() <= 1e-6, "got {g} want {w}");
            }
            for v in [got.red, got.green, got.blue, got.alpha] {
                assert!(v.is_finite() && (0.0..=1.0).contains(&v), "{v} in {got:?}");
            }
            assert!((got.alpha - 1.0).abs() <= 1e-6, "alpha={}", got.alpha);
        }
        assert!((rate - 3.0).abs() <= 1e-6, "rate={rate}");
        assert!(crest.green > base.green, "crest {crest:?} base {base:?}");
        assert!(crest.blue > base.blue, "crest {crest:?} base {base:?}");
        assert!((crest.red - base.red).abs() <= 1e-6, "red channel differs");

        // Non-finite t returns the base gold exactly.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(grapple_ready_pulse_color(bad).to_srgba(), base, "bad={bad}");
        }

        // Midpoint, crest, trough and half period of the sine breath.
        let mid = Color::srgb(1.0, 0.85, 0.51);
        assert!(srgba_close(grapple_ready_pulse_color(0.0), mid, 1e-5));
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        assert!(srgba_close(
            grapple_ready_pulse_color(crest_t),
            GRAPPLE_READY_PULSE_COLOR,
            1e-5
        ));
        assert!(srgba_close(
            grapple_ready_pulse_color(trough_t),
            GRAPPLE_READY_COLOR,
            1e-5
        ));
        assert!(srgba_close(
            grapple_ready_pulse_color(std::f32::consts::PI / rate),
            mid,
            1e-5
        ));

        // Periodic with TAU / rate.
        let period = TAU / rate;
        for t in [0.05f32, 0.2, 0.5] {
            let a = grapple_ready_pulse_color(t).to_srgba();
            let b = grapple_ready_pulse_color(t + period).to_srgba();
            assert!((a.red - b.red).abs() < 1e-4, "t={t} red {a:?} {b:?}");
            assert!((a.green - b.green).abs() < 1e-4, "t={t} green {a:?} {b:?}");
            assert!((a.blue - b.blue).abs() < 1e-4, "t={t} blue {a:?} {b:?}");
        }

        // 100-sample sweep over one period: finite, opaque, bounded between
        // trough and crest per channel, deterministic.
        let r_lo = base.red.min(crest.red) - 1e-5;
        let r_hi = base.red.max(crest.red) + 1e-5;
        let g_lo = base.green.min(crest.green) - 1e-5;
        let g_hi = base.green.max(crest.green) + 1e-5;
        let b_lo = base.blue.min(crest.blue) - 1e-5;
        let b_hi = base.blue.max(crest.blue) + 1e-5;
        for i in 0..100 {
            let t = i as f32 / 99.0 * period;
            let c = grapple_ready_pulse_color(t).to_srgba();
            for v in [c.red, c.green, c.blue, c.alpha] {
                assert!(v.is_finite(), "t={t} c={c:?}");
            }
            assert!((c.alpha - 1.0).abs() <= 1e-6, "t={t} alpha={}", c.alpha);
            assert!((r_lo..=r_hi).contains(&c.red), "t={t} c={c:?}");
            assert!((g_lo..=g_hi).contains(&c.green), "t={t} c={c:?}");
            assert!((b_lo..=b_hi).contains(&c.blue), "t={t} c={c:?}");
            assert_eq!(c, grapple_ready_pulse_color(t).to_srgba(), "t={t}");
        }
    }

    #[test]
    fn grapple_line_color_at_breathes_only_ready_pulse() {
        use std::f32::consts::FRAC_PI_2;

        let crest_t = FRAC_PI_2 / 3.0;
        let trough_t = 3.0 * FRAC_PI_2 / 3.0;
        let phases = [
            GrapplePhase::Ready,
            GrapplePhase::Attached,
            GrapplePhase::Cooldown,
        ];
        let rejects = [0.0f32, 0.2, -0.1, f32::NAN, f32::INFINITY];
        let times = [0.0f32, crest_t, 0.7, f32::NAN, f32::INFINITY];

        for phase in phases {
            for rej in rejects {
                for t in times {
                    let active = rej.is_finite() && rej > 0.0;
                    let got_color = grapple_line_color_at(phase, rej, t);
                    let got = got_color.to_srgba();
                    if active || phase != GrapplePhase::Ready {
                        // Exact delegation to the state palette / rejection pulse.
                        let want = grapple_line_color(phase, rej, t).to_srgba();
                        assert_eq!(got.red.to_bits(), want.red.to_bits());
                        assert_eq!(got.green.to_bits(), want.green.to_bits());
                        assert_eq!(got.blue.to_bits(), want.blue.to_bits());
                        assert_eq!(got.alpha.to_bits(), want.alpha.to_bits());
                    } else {
                        // Ready with no active rejection breathes gold.
                        let want = grapple_ready_pulse_color(t).to_srgba();
                        for (a, b) in [
                            (got.red, want.red),
                            (got.green, want.green),
                            (got.blue, want.blue),
                        ] {
                            assert!(
                                (a - b).abs() <= 1e-5,
                                "phase={phase:?} rej={rej} t={t} got {got:?} want {want:?}"
                            );
                        }
                    }
                    for v in [got.red, got.green, got.blue, got.alpha] {
                        assert!(v.is_finite(), "phase={phase:?} rej={rej} t={t} c={got:?}");
                        assert!(
                            (0.0..=1.0).contains(&v),
                            "phase={phase:?} rej={rej} t={t} c={got:?}"
                        );
                    }
                    assert!(
                        (got.alpha - 1.0).abs() <= 1e-6,
                        "phase={phase:?} rej={rej} t={t} alpha={}",
                        got.alpha
                    );
                    // Deterministic.
                    let again = grapple_line_color_at(phase, rej, t).to_srgba();
                    assert_eq!(got.red.to_bits(), again.red.to_bits());
                    assert_eq!(got.green.to_bits(), again.green.to_bits());
                    assert_eq!(got.blue.to_bits(), again.blue.to_bits());
                    assert_eq!(got.alpha.to_bits(), again.alpha.to_bits());
                }
            }
        }

        // Ready with no rejection actually breathes: crest differs from base,
        // trough sits back at base gold.
        let breathing = grapple_line_color_at(GrapplePhase::Ready, 0.0, crest_t);
        assert!(
            !srgba_close(breathing, GRAPPLE_READY_COLOR, 1e-4),
            "crest {breathing:?} should differ from base"
        );
        assert!(srgba_close(
            grapple_line_color_at(GrapplePhase::Ready, 0.0, trough_t),
            GRAPPLE_READY_COLOR,
            1e-5
        ));
    }

    #[test]
    fn health_fill_color_flash_wins_and_normal_cases() {
        // A fresh damage flash wins even when health is low.
        assert!(srgba_close(
            health_fill_color(0.1, 0.2, 1.0),
            HEALTH_FLASH_COLOR,
            1e-6
        ));
        // Flash wins at full health too.
        assert!(srgba_close(
            health_fill_color(1.0, 0.2, 1.0),
            HEALTH_FLASH_COLOR,
            1e-6
        ));
        // Exactly at the tint threshold does not flash: full -> normal,
        // low -> pulse midpoint at t = 0.
        assert!(srgba_close(
            health_fill_color(1.0, HEALTH_FLASH_TINT_MIN, 0.0),
            HEALTH_NORMAL_COLOR,
            1e-6
        ));
        let lo = HEALTH_LOW_COLOR.to_srgba();
        let hi = HEALTH_LOW_PULSE_COLOR.to_srgba();
        let mid = Color::srgba(
            lo.red + (hi.red - lo.red) * 0.5,
            lo.green + (hi.green - lo.green) * 0.5,
            lo.blue + (hi.blue - lo.blue) * 0.5,
            1.0,
        );
        assert!(srgba_close(
            health_fill_color(0.1, HEALTH_FLASH_TINT_MIN, 0.0),
            mid,
            1e-4
        ));
        // Non-finite flash is treated as 0.0.
        for bad_flash in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                srgba_close(
                    health_fill_color(1.0, bad_flash, 1.0),
                    HEALTH_NORMAL_COLOR,
                    1e-6
                ),
                "bad_flash={bad_flash}"
            );
            let c = health_fill_color(0.1, bad_flash, 0.0).to_srgba();
            assert!(c.red.is_finite() && c.green.is_finite() && c.blue.is_finite());
            assert!(srgba_close(
                health_fill_color(0.1, bad_flash, 0.0),
                mid,
                1e-4
            ));
        }
        // Normal health values stay on the normal green.
        for frac in [0.35f32, 0.5, 1.0] {
            assert!(srgba_close(
                health_fill_color(frac, 0.0, 1.0),
                HEALTH_NORMAL_COLOR,
                1e-6
            ));
        }
        // Exactly at the low-health threshold is still normal.
        assert!(srgba_close(
            health_fill_color(LOW_HP_FRAC, 0.0, 1.0),
            HEALTH_NORMAL_COLOR,
            1e-6
        ));
        // Empty and negative health use the deep-red dead-bar colour.
        assert!(srgba_close(
            health_fill_color(0.0, 0.0, 1.0),
            HEALTH_LOW_COLOR,
            1e-6
        ));
        assert!(srgba_close(
            health_fill_color(-0.2, 0.0, 1.0),
            HEALTH_LOW_COLOR,
            1e-6
        ));
        // Non-finite fraction is treated as full health; over-one clamps.
        assert!(srgba_close(
            health_fill_color(f32::NAN, 0.0, 1.0),
            HEALTH_NORMAL_COLOR,
            1e-6
        ));
        assert!(srgba_close(
            health_fill_color(f32::INFINITY, 0.0, 1.0),
            HEALTH_NORMAL_COLOR,
            1e-6
        ));
        assert!(srgba_close(
            health_fill_color(1.5, 0.0, 1.0),
            HEALTH_NORMAL_COLOR,
            1e-6
        ));
    }

    #[test]
    fn health_fill_color_low_health_pulses_bounded_and_safe() {
        let lo = HEALTH_LOW_COLOR.to_srgba();
        let hi = HEALTH_LOW_PULSE_COLOR.to_srgba();
        for frac in [0.01f32, 0.1, 0.2, 0.299] {
            let mut min_g = f32::INFINITY;
            let mut max_g = f32::NEG_INFINITY;
            for i in 0..200 {
                let t = i as f32 * 0.031;
                let c = health_fill_color(frac, 0.0, t).to_srgba();
                assert!(
                    c.red.is_finite() && c.green.is_finite() && c.blue.is_finite(),
                    "frac={frac} t={t}"
                );
                for ch in [c.red, c.green, c.blue] {
                    assert!((0.0..=1.0).contains(&ch), "frac={frac} t={t} ch={ch}");
                }
                assert!((c.alpha - 1.0).abs() <= 1e-6, "frac={frac} t={t}");
                assert!(
                    c.red >= lo.red.min(hi.red) - 1e-4
                        && c.red <= lo.red.max(hi.red) + 1e-4
                        && c.green >= lo.green.min(hi.green) - 1e-4
                        && c.green <= lo.green.max(hi.green) + 1e-4
                        && c.blue >= lo.blue.min(hi.blue) - 1e-4
                        && c.blue <= lo.blue.max(hi.blue) + 1e-4,
                    "frac={frac} t={t} out of palette: {c:?}"
                );
                min_g = min_g.min(c.green);
                max_g = max_g.max(c.green);
            }
            assert!(
                max_g - min_g >= (hi.green - lo.green) * 0.95,
                "frac={frac} green span {min_g}..{max_g} too small"
            );
        }

        let mid = Color::srgba(
            lo.red + (hi.red - lo.red) * 0.5,
            lo.green + (hi.green - lo.green) * 0.5,
            lo.blue + (hi.blue - lo.blue) * 0.5,
            1.0,
        );
        // At t = 0 the pulse starts at the channel midpoint.
        assert!(srgba_close(health_fill_color(0.1, 0.0, 0.0), mid, 1e-4));
        // Crest reaches the bright warning colour; trough returns to deep red.
        let crest_t = std::f32::consts::FRAC_PI_2 / HEALTH_PULSE_RAD_PER_S;
        assert!(srgba_close(
            health_fill_color(0.1, 0.0, crest_t),
            HEALTH_LOW_PULSE_COLOR,
            1e-4
        ));
        let trough_t = 1.5 * std::f32::consts::PI / HEALTH_PULSE_RAD_PER_S;
        assert!(srgba_close(
            health_fill_color(0.1, 0.0, trough_t),
            HEALTH_LOW_COLOR,
            1e-4
        ));
        // One full period returns to the same colour.
        let period = std::f32::consts::TAU / HEALTH_PULSE_RAD_PER_S;
        assert!(srgba_close(
            health_fill_color(0.1, 0.0, 0.37),
            health_fill_color(0.1, 0.0, 0.37 + period),
            1e-4
        ));
        // Non-finite t rests safely at the t = 0 midpoint.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                srgba_close(health_fill_color(0.1, 0.0, bad_t), mid, 1e-6),
                "bad_t={bad_t}"
            );
        }
        // Deterministic.
        assert_eq!(
            health_fill_color(0.1, 0.0, 0.42).to_srgba(),
            health_fill_color(0.1, 0.0, 0.42).to_srgba()
        );
        // The low-health pulse is visually distinct from the normal bar and
        // its crest is not the deep-red trough colour.
        let crest = health_fill_color(0.1, 0.0, crest_t).to_srgba();
        let normal = HEALTH_NORMAL_COLOR.to_srgba();
        let dist = ((crest.red - normal.red).powi(2)
            + (crest.green - normal.green).powi(2)
            + (crest.blue - normal.blue).powi(2))
        .sqrt();
        assert!(
            dist > 0.01,
            "crest {crest:?} too close to normal {normal:?}"
        );
        let crest_lo = HEALTH_LOW_COLOR.to_srgba();
        let crest_dist = ((crest.red - crest_lo.red).powi(2)
            + (crest.green - crest_lo.green).powi(2)
            + (crest.blue - crest_lo.blue).powi(2))
        .sqrt();
        assert!(
            crest_dist > 0.01,
            "crest {crest:?} too close to low {crest_lo:?}"
        );
        // Health-bar constants are finite.
        for (name, c) in [
            ("HEALTH_FLASH_COLOR", HEALTH_FLASH_COLOR),
            ("HEALTH_LOW_COLOR", HEALTH_LOW_COLOR),
            ("HEALTH_LOW_PULSE_COLOR", HEALTH_LOW_PULSE_COLOR),
            ("HEALTH_NORMAL_COLOR", HEALTH_NORMAL_COLOR),
        ] {
            let c = c.to_srgba();
            assert!(
                c.red.is_finite() && c.green.is_finite() && c.blue.is_finite() && c.alpha == 1.0,
                "{name} not finite/opaque: {c:?}"
            );
        }
        assert!(HEALTH_FLASH_TINT_MIN.is_finite() && HEALTH_PULSE_RAD_PER_S.is_finite());
    }

    #[test]
    fn health_line_color_rests_white_when_healthy() {
        let white = Color::WHITE.to_srgba();
        let check_white = |c: Color, label: &str| {
            let c = c.to_srgba();
            assert!(
                (c.red - white.red).abs() <= 1e-6
                    && (c.green - white.green).abs() <= 1e-6
                    && (c.blue - white.blue).abs() <= 1e-6
                    && (c.alpha - white.alpha).abs() <= 1e-6,
                "{label}: {c:?} not white"
            );
        };
        for hp_frac in [0.3f32, 0.5, 1.0, 1.5] {
            for hp_flash in [
                0.0f32,
                -0.1,
                0.01,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                let c = health_line_color(hp_frac, hp_flash, 1.0);
                assert!(
                    srgba_close(c, Color::WHITE, 1e-6),
                    "frac={hp_frac} flash={hp_flash} c={c:?}"
                );
            }
            check_white(
                health_line_color(hp_frac, 0.0, 0.7),
                &format!("frac={hp_frac}"),
            );
        }
        // Non-finite fractions are treated as full health.
        for bad_frac in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            check_white(
                health_line_color(bad_frac, 0.0, 1.0),
                &format!("bad_frac={bad_frac}"),
            );
        }
        // Exactly at the low-HP threshold is the healthy side.
        assert!(srgba_close(
            health_line_color(LOW_HP_FRAC, 0.0, 1.0),
            Color::WHITE,
            1e-6
        ));
        // Deterministic.
        assert_eq!(
            health_line_color(0.5, 0.0, 0.42).to_srgba(),
            health_line_color(0.5, 0.0, 0.42).to_srgba()
        );
    }

    #[test]
    fn health_line_color_flashes_and_pulses_low_hp() {
        let lo = HEALTH_LOW_COLOR.to_srgba();
        let hi = HEALTH_LOW_PULSE_COLOR.to_srgba();
        let mid = srgba_midpoint(HEALTH_LOW_COLOR, HEALTH_LOW_PULSE_COLOR);
        // A fresh damage flash wins at any health, including empty and full.
        for frac in [-0.5f32, 0.0, 0.1, 0.15, 1.0, 2.0] {
            assert!(
                srgba_close(health_line_color(frac, 1.0, 0.7), HEALTH_FLASH_COLOR, 1e-6),
                "frac={frac}"
            );
        }
        // Just above the tint threshold still beats the low-HP pulse; at
        // the exact threshold the pulse colour shows instead.
        assert!(srgba_close(
            health_line_color(0.1, HEALTH_FLASH_TINT_MIN + 1e-4, 0.0),
            HEALTH_FLASH_COLOR,
            1e-6
        ));
        assert!(srgba_close(
            health_line_color(0.1, HEALTH_FLASH_TINT_MIN, 0.0),
            mid,
            1e-4
        ));
        // Empty and negative health use the deep-red dead-bar colour.
        assert!(srgba_close(
            health_line_color(0.0, 0.0, 1.0),
            HEALTH_LOW_COLOR,
            1e-6
        ));
        assert!(srgba_close(
            health_line_color(-0.5, 0.0, 1.0),
            HEALTH_LOW_COLOR,
            1e-6
        ));
        // Low-health pulse: midpoint at t = 0, crest and trough at quarter
        // and three-quarter periods.
        assert!(srgba_close(health_line_color(0.1, 0.0, 0.0), mid, 1e-4));
        let crest_t = std::f32::consts::FRAC_PI_2 / HEALTH_PULSE_RAD_PER_S;
        assert!(srgba_close(
            health_line_color(0.1, 0.0, crest_t),
            HEALTH_LOW_PULSE_COLOR,
            1e-4
        ));
        let trough_t = 1.5 * std::f32::consts::PI / HEALTH_PULSE_RAD_PER_S;
        assert!(srgba_close(
            health_line_color(0.1, 0.0, trough_t),
            HEALTH_LOW_COLOR,
            1e-4
        ));
        // Non-finite t rests safely at the t = 0 midpoint.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                srgba_close(health_line_color(0.1, 0.0, bad_t), mid, 1e-4),
                "bad_t={bad_t}"
            );
        }
        // Sweep a cycle: finite, opaque, within the palette bounds, and
        // deterministic.
        let (r_lo, r_hi) = (lo.red.min(hi.red) - 1e-5, lo.red.max(hi.red) + 1e-5);
        let (g_lo, g_hi) = (lo.green.min(hi.green) - 1e-5, lo.green.max(hi.green) + 1e-5);
        let (b_lo, b_hi) = (lo.blue.min(hi.blue) - 1e-5, lo.blue.max(hi.blue) + 1e-5);
        for i in 0..100 {
            let t = i as f32 * 0.041;
            let c = health_line_color(0.15, 0.0, t).to_srgba();
            assert!(
                c.red.is_finite() && c.green.is_finite() && c.blue.is_finite(),
                "t={t} c={c:?}"
            );
            assert!((c.alpha - 1.0).abs() <= 1e-6, "t={t} alpha={}", c.alpha);
            assert!((r_lo..=r_hi).contains(&c.red), "t={t} c={c:?}");
            assert!((g_lo..=g_hi).contains(&c.green), "t={t} c={c:?}");
            assert!((b_lo..=b_hi).contains(&c.blue), "t={t} c={c:?}");
            assert_eq!(c, health_line_color(0.15, 0.0, t).to_srgba());
        }
        // Matches the health bar fill on the shared low-HP pulse branch.
        for t in [0.0f32, 0.3, 1.0] {
            assert!(
                srgba_close(
                    health_line_color(0.15, 0.0, t),
                    health_fill_color(0.15, 0.0, t),
                    1e-4
                ),
                "t={t}"
            );
        }
    }

    #[test]
    fn health_flash_tint_at_pulses_bounded_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let rate = HEALTH_FLASH_PULSE_RAD_PER_S;
        assert!((rate - 10.0).abs() <= 1e-6, "rate={rate}");
        assert!(rate > 0.0);
        let base = HEALTH_FLASH_COLOR.to_srgba();
        let crest = HEALTH_FLASH_PULSE_COLOR.to_srgba();
        assert!((base.red - 0.92).abs() <= 1e-6);
        assert!((base.green - 0.28).abs() <= 1e-6);
        assert!((base.blue - 0.20).abs() <= 1e-6);
        assert!((crest.red - 1.0).abs() <= 1e-6);
        assert!((crest.green - 0.55).abs() <= 1e-6);
        assert!((crest.blue - 0.42).abs() <= 1e-6);
        assert!(crest.red > base.red);
        assert!(crest.green > base.green);
        assert!(crest.blue > base.blue);
        // Non-finite t falls back to the base flash colour.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = health_flash_tint_at(bad_t).to_srgba();
            assert!((c.red - base.red).abs() <= 1e-6, "bad_t={bad_t}");
            assert!((c.green - base.green).abs() <= 1e-6, "bad_t={bad_t}");
            assert!((c.blue - base.blue).abs() <= 1e-6, "bad_t={bad_t}");
            assert!((c.alpha - 1.0).abs() <= 1e-6, "bad_t={bad_t}");
        }
        // Trough returns base; crest returns the warm pulse colour.
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let trough = health_flash_tint_at(trough_t).to_srgba();
        assert!((trough.red - base.red).abs() <= 1e-5);
        assert!((trough.green - base.green).abs() <= 1e-5);
        assert!((trough.blue - base.blue).abs() <= 1e-5);
        let crest_t = FRAC_PI_2 / rate;
        let peak = health_flash_tint_at(crest_t).to_srgba();
        assert!((peak.red - crest.red).abs() <= 1e-5);
        assert!((peak.green - crest.green).abs() <= 1e-5);
        assert!((peak.blue - crest.blue).abs() <= 1e-5);
        // At t = 0 the pulse starts at the channel midpoint.
        let zero = health_flash_tint_at(0.0).to_srgba();
        assert!((zero.red - (base.red + (crest.red - base.red) * 0.5)).abs() <= 1e-5);
        assert!((zero.green - (base.green + (crest.green - base.green) * 0.5)).abs() <= 1e-5);
        assert!((zero.blue - (base.blue + (crest.blue - base.blue) * 0.5)).abs() <= 1e-5);
        // Sweep one full period: finite, bounded, opaque, deterministic.
        for i in 0..120 {
            let t = (TAU / rate) * i as f32 / 119.0;
            let c = health_flash_tint_at(t).to_srgba();
            for (ch, lo, hi) in [
                (c.red, base.red.min(crest.red), base.red.max(crest.red)),
                (
                    c.green,
                    base.green.min(crest.green),
                    base.green.max(crest.green),
                ),
                (c.blue, base.blue.min(crest.blue), base.blue.max(crest.blue)),
            ] {
                assert!(ch.is_finite(), "t={t}");
                assert!(ch >= lo - 1e-5 && ch <= hi + 1e-5, "t={t} ch={ch}");
            }
            assert!((c.alpha - 1.0).abs() <= 1e-6, "t={t}");
            assert_eq!(c, health_flash_tint_at(t).to_srgba(), "t={t}");
        }
        // Deterministic bits.
        assert_eq!(
            health_flash_tint_at(0.42).to_srgba(),
            health_flash_tint_at(0.42).to_srgba()
        );
        // Periodic with TAU / rate.
        assert!(srgba_close(
            health_flash_tint_at(0.31 + TAU / rate),
            health_flash_tint_at(0.31),
            1e-4
        ));
    }

    #[test]
    fn health_fill_color_at_pulses_flash_only_and_composes() {
        use std::f32::consts::FRAC_PI_2;
        let rate = HEALTH_FLASH_PULSE_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        // Active flash follows the pulsing flash tint, not a flat colour.
        assert!(srgba_close(
            health_fill_color_at(0.5, 0.2, crest_t),
            health_flash_tint_at(crest_t),
            1e-6
        ));
        assert!(srgba_close(
            health_fill_color_at(0.5, 0.2, trough_t),
            health_flash_tint_at(trough_t),
            1e-6
        ));
        // Low HP with an active flash shows the flash pulse colour, not the
        // low-HP pulse.
        let low_flash = health_fill_color_at(0.1, 0.2, crest_t);
        assert!(srgba_close(low_flash, health_flash_tint_at(crest_t), 1e-6));
        assert!(!srgba_close(
            low_flash,
            health_fill_color(0.1, 0.0, crest_t),
            1e-6
        ));
        // At or below threshold / non-finite flash delegates unchanged.
        for flash in [0.0f32, 0.02, 0.05, f32::NAN] {
            for (frac, t) in [(0.5f32, 1.0f32), (0.1, 2.0), (0.0, 0.5), (1.0, 0.0)] {
                let a = health_fill_color_at(frac, flash, t);
                let b = health_fill_color(frac, flash, t);
                assert!(srgba_close(a, b, 1e-6), "flash={flash} frac={frac} t={t}");
                assert_eq!(
                    a.to_srgba(),
                    health_fill_color_at(frac, flash, t).to_srgba(),
                    "flash={flash} frac={frac} t={t}"
                );
            }
        }
        // Threshold boundary: 0.05 delegates, 0.06 pulses.
        assert!(srgba_close(
            health_fill_color_at(0.5, 0.05, crest_t),
            health_fill_color(0.5, 0.05, crest_t),
            1e-6
        ));
        assert!(srgba_close(
            health_fill_color_at(0.5, 0.06, crest_t),
            health_flash_tint_at(crest_t),
            1e-6
        ));
    }

    #[test]
    fn health_line_color_at_matches_health_fill_flash_pulse() {
        use std::f32::consts::FRAC_PI_2;
        let rate = HEALTH_FLASH_PULSE_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        // Readout and bar fill pulse together on an active flash.
        for t in [0.0f32, crest_t, 3.0 * FRAC_PI_2 / rate, 0.31] {
            let line = health_line_color_at(0.5, 0.2, t);
            assert!(srgba_close(line, health_flash_tint_at(t), 1e-6), "t={t}");
            assert!(
                srgba_close(line, health_fill_color_at(0.5, 0.2, t), 1e-6),
                "t={t}"
            );
        }
        // At or below threshold / non-finite flash delegates unchanged.
        for flash in [0.0f32, 0.02, 0.05, f32::NAN] {
            for (frac, t) in [(0.5f32, 1.0f32), (0.1, 2.0), (0.0, 0.5), (1.0, 0.0)] {
                let a = health_line_color_at(frac, flash, t);
                let b = health_line_color(frac, flash, t);
                assert!(srgba_close(a, b, 1e-6), "flash={flash} frac={frac} t={t}");
                assert_eq!(
                    a.to_srgba(),
                    health_line_color_at(frac, flash, t).to_srgba(),
                    "flash={flash} frac={frac} t={t}"
                );
            }
        }
        // Threshold boundary: 0.05 delegates, 0.06 pulses.
        assert!(srgba_close(
            health_line_color_at(0.5, 0.05, crest_t),
            health_line_color(0.5, 0.05, crest_t),
            1e-6
        ));
        assert!(srgba_close(
            health_line_color_at(0.5, 0.06, crest_t),
            health_flash_tint_at(crest_t),
            1e-6
        ));
    }

    fn srgba_midpoint(lo: Color, hi: Color) -> Color {
        let (lo, hi) = (lo.to_srgba(), hi.to_srgba());
        Color::srgba(
            lo.red + (hi.red - lo.red) * 0.5,
            lo.green + (hi.green - lo.green) * 0.5,
            lo.blue + (hi.blue - lo.blue) * 0.5,
            1.0,
        )
    }

    fn srgba_channel_dist(a: Color, b: Color) -> f32 {
        let (a, b) = (a.to_srgba(), b.to_srgba());
        (a.red - b.red)
            .abs()
            .max((a.green - b.green).abs())
            .max((a.blue - b.blue).abs())
    }

    #[test]
    fn status_color_at_precedence_and_plain_cases() {
        let plain = status_color(false);
        let outside = status_color(true);

        // Outside always wins, even in a live match with a low timer.
        for t in [0.0f32, 0.26, 1.0, 2.5] {
            assert!(
                srgba_close(status_color_at(true, true, 5.0, t), outside, 1e-6),
                "outside must win at t={t}"
            );
            assert!(srgba_close(
                status_color_at(true, false, 0.5, t),
                outside,
                1e-6
            ));
            assert!(srgba_close(
                status_color_at(true, true, 0.0, t),
                outside,
                1e-6
            ));
        }

        // Non-live never pulses, even if the remaining time is low.
        for remain in [0.01f32, 5.0, 10.0] {
            assert!(srgba_close(
                status_color_at(false, false, remain, 0.0),
                plain,
                1e-6
            ));
            assert!(srgba_close(
                status_color_at(false, false, remain, 0.7),
                plain,
                1e-6
            ));
        }

        // Live but outside the warning window (or invalid remaining) stays plain.
        for remain in [
            10.5f32,
            10.001,
            60.0,
            0.0,
            -0.0,
            -1.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            for t in [0.0f32, 0.3, 1.1] {
                assert!(
                    srgba_close(status_color_at(false, true, remain, t), plain, 1e-6),
                    "remain={remain} t={t} must stay plain"
                );
            }
        }

        // Exactly ZONE_TIMER_WARN_S is still inside the warning window.
        let edge = status_color_at(false, true, ZONE_TIMER_WARN_S, 0.0);
        let mid = srgba_midpoint(ZONE_TIMER_WARN_COLOR, ZONE_TIMER_WARN_PULSE_COLOR);
        assert!(srgba_close(edge, mid, 1e-6));
        assert!(
            srgba_channel_dist(edge, plain) > 0.01,
            "low-timer pulse must differ from pale blue: {edge:?} vs {plain:?}"
        );
        // Just above the window is plain.
        assert!(srgba_close(
            status_color_at(false, true, 10.0001, 0.0),
            plain,
            1e-6
        ));

        // Deterministic.
        for (remain, t) in [(10.0f32, 0.0f32), (5.0, 0.37), (0.01, 1.9)] {
            assert_eq!(
                status_color_at(false, true, remain, t).to_srgba(),
                status_color_at(false, true, remain, t).to_srgba()
            );
        }
        // A non-live warning case is bit-for-bit the plain colour.
        assert_eq!(
            status_color_at(false, false, 5.0, 0.3).to_srgba(),
            plain.to_srgba()
        );
        // An outside warning is bit-for-bit the outside colour.
        assert_eq!(
            status_color_at(true, true, 5.0, 0.3).to_srgba(),
            outside.to_srgba()
        );
    }

    #[test]
    fn status_color_live_at_pulses_outside_live_only() {
        use std::f32::consts::FRAC_PI_2;
        let rate = COMPASS_WARN_PULSE_RAD_PER_S;
        assert!((rate - 6.0).abs() <= 1e-6);
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;

        // Every non-pulsing combination delegates to status_color_at exactly:
        // inside pale blue, inside live low-timer pulse, and flat non-live
        // outside red.
        for (outside, live, remain) in [
            (false, true, 5.0f32),
            (false, true, 0.5),
            (true, false, 5.0),
            (false, false, 5.0),
            (true, false, 0.5),
        ] {
            for t in [0.0f32, 0.31, crest_t, 1.7] {
                assert!(
                    srgba_close(
                        status_color_live_at(outside, live, remain, t),
                        status_color_at(outside, live, remain, t),
                        1e-6
                    ),
                    "delegation mismatch outside={outside} live={live} remain={remain} t={t}"
                );
            }
        }

        // Outside in a live match pulses in lockstep with the compass warning,
        // taking precedence even when the zone timer is nearly expired.
        for remain in [5.0f32, 0.1] {
            for t in [0.0f32, 0.31, crest_t, trough_t] {
                assert!(
                    srgba_close(
                        status_color_live_at(true, true, remain, t),
                        compass_warn_pulse_color(t),
                        1e-6
                    ),
                    "live outside pulse mismatch remain={remain} t={t}"
                );
            }
        }

        let base = status_color(true);
        let crest = status_color_live_at(true, true, 5.0, crest_t);
        let crest_expected = COMPASS_WARN_PULSE_COLOR;
        assert!(srgba_close(crest, crest_expected, 1e-5));
        let static_outside = status_color_at(true, true, 5.0, crest_t);
        let green_gain = crest.to_srgba().green - static_outside.to_srgba().green;
        assert!(
            green_gain >= 0.1,
            "crest must brighten green over static red: {green_gain}"
        );
        assert!(srgba_close(
            status_color_live_at(true, true, 5.0, trough_t),
            base,
            1e-5
        ));

        // Deterministic: repeated calls are bit-identical per channel.
        for t in [0.0f32, 0.31, crest_t, trough_t, 1.7] {
            let a = status_color_live_at(true, true, 5.0, t).to_srgba();
            let b = status_color_live_at(true, true, 5.0, t).to_srgba();
            assert_eq!(a.red.to_bits(), b.red.to_bits());
            assert_eq!(a.green.to_bits(), b.green.to_bits());
            assert_eq!(a.blue.to_bits(), b.blue.to_bits());
            assert_eq!(a.alpha.to_bits(), b.alpha.to_bits());
        }
    }

    #[test]
    fn status_color_live_at_matches_compass_pulse_phase() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let rate = COMPASS_WARN_PULSE_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let base = status_color(true);

        // Status line and compass strip breathe in lockstep at every phase.
        for t in [0.0f32, 0.13, 0.37, crest_t, trough_t, 1.1] {
            assert!(
                srgba_close(
                    status_color_live_at(true, true, 4.0, t),
                    compass_warn_pulse_color(t),
                    1e-6
                ),
                "status/compass phase mismatch at t={t}"
            );
        }

        // Non-finite time falls back to the exact base red-orange.
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                srgba_close(status_color_live_at(true, true, 4.0, bad_t), base, 1e-6),
                "bad_t={bad_t} must fall back to base"
            );
        }

        // One full period returns to the same colour.
        assert!(srgba_close(
            status_color_live_at(true, true, 4.0, 0.31 + TAU / rate),
            status_color_live_at(true, true, 4.0, 0.31),
            1e-4
        ));

        // Inside a live match the low-zone-timer pulse is preserved exactly.
        for t in [0.0f32, 0.31, 1.1] {
            assert!(srgba_close(
                status_color_live_at(false, true, 0.5, t),
                status_color_at(false, true, 0.5, t),
                1e-6
            ));
        }

        // Deterministic: repeated calls are bit-identical per channel.
        let a = status_color_live_at(true, true, 4.0, crest_t).to_srgba();
        let b = status_color_live_at(true, true, 4.0, crest_t).to_srgba();
        assert_eq!(a.red.to_bits(), b.red.to_bits());
        assert_eq!(a.green.to_bits(), b.green.to_bits());
        assert_eq!(a.blue.to_bits(), b.blue.to_bits());
        assert_eq!(a.alpha.to_bits(), b.alpha.to_bits());
    }

    #[test]
    fn status_color_at_warns_amber_in_last_ten_seconds() {
        let plain = status_color(false);
        let lo = ZONE_TIMER_WARN_COLOR.to_srgba();
        let hi = ZONE_TIMER_WARN_PULSE_COLOR.to_srgba();
        let mid = srgba_midpoint(ZONE_TIMER_WARN_COLOR, ZONE_TIMER_WARN_PULSE_COLOR);
        let crest_t = std::f32::consts::FRAC_PI_2 / ZONE_TIMER_PULSE_RAD_PER_S;
        let trough_t = 1.5 * std::f32::consts::PI / ZONE_TIMER_PULSE_RAD_PER_S;
        let period = std::f32::consts::TAU / ZONE_TIMER_PULSE_RAD_PER_S;

        for remain in [0.01f32, 5.0, 10.0] {
            let mut min_r = f32::INFINITY;
            let mut max_r = f32::NEG_INFINITY;
            for i in 0..200 {
                let t = i as f32 * 0.031;
                let c = status_color_at(false, true, remain, t).to_srgba();
                assert!(
                    c.red.is_finite() && c.green.is_finite() && c.blue.is_finite(),
                    "remain={remain} t={t}"
                );
                for ch in [c.red, c.green, c.blue] {
                    assert!((0.0..=1.0).contains(&ch), "remain={remain} t={t} ch={ch}");
                }
                assert!((c.alpha - 1.0).abs() <= 1e-6, "remain={remain} t={t}");
                assert!(
                    c.red >= lo.red.min(hi.red) - 1e-4
                        && c.red <= lo.red.max(hi.red) + 1e-4
                        && c.green >= lo.green.min(hi.green) - 1e-4
                        && c.green <= lo.green.max(hi.green) + 1e-4
                        && c.blue >= lo.blue.min(hi.blue) - 1e-4
                        && c.blue <= lo.blue.max(hi.blue) + 1e-4,
                    "remain={remain} t={t} out of palette: {c:?}"
                );
                min_r = min_r.min(c.red);
                max_r = max_r.max(c.red);
            }
            assert!(
                max_r - min_r >= (hi.red - lo.red) * 0.95,
                "remain={remain} red span {min_r}..{max_r} too small"
            );

            // At t = 0 the pulse starts at the channel midpoint.
            assert!(srgba_close(
                status_color_at(false, true, remain, 0.0),
                mid,
                1e-4
            ));
            // Crest reaches the bright warning orange.
            assert!(srgba_close(
                status_color_at(false, true, remain, crest_t),
                ZONE_TIMER_WARN_PULSE_COLOR,
                1e-4
            ));
            // Trough returns to the warm amber base.
            assert!(srgba_close(
                status_color_at(false, true, remain, trough_t),
                ZONE_TIMER_WARN_COLOR,
                1e-4
            ));
            // One full period returns to the same colour.
            assert!(srgba_close(
                status_color_at(false, true, remain, 0.37),
                status_color_at(false, true, remain, 0.37 + period),
                1e-4
            ));
            // Non-finite t rests safely at the t = 0 midpoint.
            for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert!(
                    srgba_close(status_color_at(false, true, remain, bad_t), mid, 1e-6),
                    "remain={remain} bad_t={bad_t}"
                );
            }
            // Deterministic.
            assert_eq!(
                status_color_at(false, true, remain, 0.42).to_srgba(),
                status_color_at(false, true, remain, 0.42).to_srgba()
            );
            // Both pulse endpoints are warm (red > blue) and visually distinct
            // from the normal pale-blue line.
            for (name, c) in [
                ("warn", ZONE_TIMER_WARN_COLOR),
                ("pulse", ZONE_TIMER_WARN_PULSE_COLOR),
            ] {
                let s = c.to_srgba();
                assert!(s.red > s.blue, "{name} must be warm: {s:?}");
                assert!(
                    srgba_channel_dist(c, plain) > 0.01,
                    "{name} {s:?} too close to plain {plain:?}"
                );
            }
        }

        // Constants are finite and positive; the warning window is 10 s.
        assert_eq!(ZONE_TIMER_WARN_S, 10.0);
        assert!(ZONE_TIMER_WARN_S.is_finite() && ZONE_TIMER_WARN_S > 0.0);
        assert!(ZONE_TIMER_PULSE_RAD_PER_S.is_finite() && ZONE_TIMER_PULSE_RAD_PER_S > 0.0);
        for (name, c) in [
            ("ZONE_TIMER_WARN_COLOR", ZONE_TIMER_WARN_COLOR),
            ("ZONE_TIMER_WARN_PULSE_COLOR", ZONE_TIMER_WARN_PULSE_COLOR),
        ] {
            let c = c.to_srgba();
            assert!(
                c.red.is_finite() && c.green.is_finite() && c.blue.is_finite() && c.alpha == 1.0,
                "{name} not finite/opaque: {c:?}"
            );
        }
    }

    #[test]
    fn resume_hint_visible_only_unlocked_live_alive_with_hud_shown() {
        // Exhaustive truth table over all 32 combinations, packed into bits:
        // bit 0 = menu_open, bit 1 = hud_hidden, bit 2 = locked,
        // bit 3 = live, bit 4 = alive.
        for bits in 0u8..32 {
            let menu_open = bits & 1 != 0;
            let hud_hidden = bits & 2 != 0;
            let locked = bits & 4 != 0;
            let live = bits & 8 != 0;
            let alive = bits & 16 != 0;
            let expected = !menu_open && !hud_hidden && !locked && live && alive;
            let got = resume_hint_visible(menu_open, hud_hidden, locked, live, alive);
            assert_eq!(
                got, expected,
                "bits={bits:05b} menu_open={menu_open} hud_hidden={hud_hidden} \
                 locked={locked} live={live} alive={alive}"
            );
            // Deterministic: repeated calls agree.
            assert_eq!(
                got,
                resume_hint_visible(menu_open, hud_hidden, locked, live, alive)
            );
        }
        // Unlocked cursor in a live match while alive with HUD shown: visible.
        assert!(resume_hint_visible(false, false, false, true, true));
        // Each single blocker hides the hint.
        assert!(!resume_hint_visible(true, false, false, true, true));
        assert!(!resume_hint_visible(false, true, false, true, true));
        assert!(!resume_hint_visible(false, false, true, true, true));
        assert!(!resume_hint_visible(false, false, false, false, true));
        assert!(!resume_hint_visible(false, false, false, true, false));
    }

    #[test]
    fn resume_hint_alpha_pulses_bounded_and_guards() {
        use std::f32::consts::{PI, TAU};

        // Constants are sane (read through locals so clippy does not treat
        // these runtime checks as constant assertions).
        let rate = RESUME_HINT_PULSE_RATE;
        let min_alpha = RESUME_HINT_PULSE_MIN_ALPHA;
        let rgb = RESUME_HINT_RGB;
        assert!(rate.is_finite() && rate > 0.0);
        assert!(min_alpha > 0.0 && min_alpha < 1.0);
        for c in rgb {
            assert!(c.is_finite() && (0.0..=1.0).contains(&c), "rgb {c}");
        }

        // Non-finite times guard to steady full opacity, exactly.
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(resume_hint_alpha(t), 1.0, "t={t}");
        }

        let min = RESUME_HINT_PULSE_MIN_ALPHA;
        // t = 0 sits at the midpoint between trough and crest.
        let expected_mid = (min + 1.0) * 0.5;
        assert!(
            (resume_hint_alpha(0.0) - expected_mid).abs() <= 1e-5,
            "t=0 alpha {} vs {expected_mid}",
            resume_hint_alpha(0.0)
        );

        // Crest at a quarter period: full opacity.
        let crest = 0.5 * PI / RESUME_HINT_PULSE_RATE;
        assert!(
            (resume_hint_alpha(crest) - 1.0).abs() <= 1e-5,
            "crest {}",
            resume_hint_alpha(crest)
        );
        // Trough at three quarters of a period: minimum alpha.
        let trough = 1.5 * PI / RESUME_HINT_PULSE_RATE;
        assert!(
            (resume_hint_alpha(trough) - min).abs() <= 1e-5,
            "trough {}",
            resume_hint_alpha(trough)
        );

        // Periodic with TAU / RATE.
        let period = TAU / RESUME_HINT_PULSE_RATE;
        for &t in &[0.0, 0.11, crest, trough, 2.3] {
            let a = resume_hint_alpha(t);
            let b = resume_hint_alpha(t + period);
            assert!((a - b).abs() <= 1e-4, "t={t} a={a} b={b}");
        }

        // Sweep: finite, bounded, deterministic.
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let a = resume_hint_alpha(t);
            assert!(a.is_finite(), "t={t}");
            assert!(
                a >= min - 1e-5 && a <= 1.0 + 1e-5,
                "t={t} alpha={a} out of [{min}, 1]"
            );
            assert_eq!(a, resume_hint_alpha(t), "t={t} not deterministic");
        }
    }

    #[test]
    fn resume_hint_color_uses_pulse_alpha() {
        use std::f32::consts::PI;

        let crest = 0.5 * PI / RESUME_HINT_PULSE_RATE;
        let trough = 1.5 * PI / RESUME_HINT_PULSE_RATE;

        // Crest: warm RGB base with full opacity.
        let c = resume_hint_color(crest).to_srgba();
        for (got, want) in [
            (c.red, RESUME_HINT_RGB[0]),
            (c.green, RESUME_HINT_RGB[1]),
            (c.blue, RESUME_HINT_RGB[2]),
        ] {
            assert!((got - want).abs() <= 1e-5, "crest rgb {got} vs {want}");
        }
        assert!((c.alpha - 1.0).abs() <= 1e-5, "crest alpha {}", c.alpha);

        // Trough: minimum alpha, RGB unchanged.
        let c = resume_hint_color(trough).to_srgba();
        for (got, want) in [
            (c.red, RESUME_HINT_RGB[0]),
            (c.green, RESUME_HINT_RGB[1]),
            (c.blue, RESUME_HINT_RGB[2]),
        ] {
            assert!((got - want).abs() <= 1e-5, "trough rgb {got} vs {want}");
        }
        assert!(
            (c.alpha - RESUME_HINT_PULSE_MIN_ALPHA).abs() <= 1e-5,
            "trough alpha {}",
            c.alpha
        );

        // t = 0 uses the helper's midpoint alpha.
        let c0 = resume_hint_color(0.0).to_srgba();
        assert!((c0.alpha - resume_hint_alpha(0.0)).abs() <= 1e-5);

        // Non-finite times yield full opacity and finite channels.
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = resume_hint_color(t).to_srgba();
            assert_eq!(c.alpha, 1.0, "t={t}");
            for ch in [c.red, c.green, c.blue, c.alpha] {
                assert!(ch.is_finite(), "t={t} channel {ch}");
            }
        }

        // Sweep: always finite and deterministic.
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let a = resume_hint_color(t);
            let s = a.to_srgba();
            for ch in [s.red, s.green, s.blue, s.alpha] {
                assert!(ch.is_finite(), "t={t} channel {ch}");
            }
            assert_eq!(a, resume_hint_color(t), "t={t} not deterministic");
        }
    }

    #[test]
    fn nearest_nameplate_ids_sorts_caps_and_tiebreaks() {
        assert!(nearest_nameplate_ids(&[], 8).is_empty());
        assert!(nearest_nameplate_ids(&[], 0).is_empty());
        let mixed = [(1, 50.0), (2, 10.0), (3, 20.0), (4, 5.0)];
        assert_eq!(nearest_nameplate_ids(&mixed, 2), vec![4, 2]);
        assert_eq!(nearest_nameplate_ids(&mixed, 8), vec![4, 2, 3, 1]);
        assert!(nearest_nameplate_ids(&mixed, 0).is_empty());
        assert_eq!(nearest_nameplate_ids(&mixed, 100), vec![4, 2, 3, 1]);
        let ties = [(5, 10.0), (2, 10.0), (1, 10.0)];
        assert_eq!(nearest_nameplate_ids(&ties, 2), vec![1, 2]);
        assert_eq!(nearest_nameplate_ids(&ties, 8), vec![1, 2, 5]);
        let invalid = [
            (1, f32::NAN),
            (2, f32::INFINITY),
            (3, f32::NEG_INFINITY),
            (4, -2.0),
            (5, 7.0),
        ];
        assert_eq!(nearest_nameplate_ids(&invalid, 8), vec![5]);
        let zero = [(9, 0.0), (3, 1.0)];
        assert_eq!(nearest_nameplate_ids(&zero, 8), vec![9, 3]);
        let a = nearest_nameplate_ids(&mixed, 3);
        let b = nearest_nameplate_ids(&mixed, 3);
        assert_eq!(a, b);
    }

    #[test]
    fn nearest_nameplate_ids_prefers_near_high_ids_over_slots() {
        let candidates: Vec<(u16, f32)> = (1u16..=10)
            .map(|id| (id, (11 - id) as f32 * 10.0))
            .collect();
        let expected: Vec<u16> = vec![10, 9, 8, 7, 6, 5, 4, 3];
        assert_eq!(
            nearest_nameplate_ids(&candidates, NAMEPLATE_SLOTS),
            expected
        );
        let mut reversed = candidates.clone();
        reversed.reverse();
        assert_eq!(nearest_nameplate_ids(&reversed, NAMEPLATE_SLOTS), expected);
    }

    #[test]
    fn own_kill_feed_line_formats_weapon_and_falls_back() {
        assert_eq!(own_kill_feed_line("Rifle"), "You > RIFLE > kill confirmed");
        assert_eq!(
            own_kill_feed_line("Ripper SMG"),
            "You > RIPPER SMG > kill confirmed"
        );
        assert_eq!(
            own_kill_feed_line("  Sniper  "),
            "You > SNIPER > kill confirmed"
        );
        assert_eq!(own_kill_feed_line(""), "You > kill confirmed");
        assert_eq!(own_kill_feed_line("   "), "You > kill confirmed");
        assert_eq!(own_kill_feed_line("\t\n"), "You > kill confirmed");
        assert_eq!(own_kill_feed_line("smg"), "You > SMG > kill confirmed");
        // Deterministic: repeated calls produce identical text.
        assert_eq!(
            own_kill_feed_line("Ripper SMG"),
            own_kill_feed_line("Ripper SMG")
        );
        // Every result is single-line printable ASCII (no newlines).
        for name in [
            "Rifle",
            "Ripper SMG",
            "  Sniper  ",
            "",
            "   ",
            "\t\n",
            "smg",
            "DMR\r\n",
        ] {
            let line = own_kill_feed_line(name);
            assert!(!line.is_empty());
            assert!(!line.contains('\n'));
            assert!(!line.contains('\r'));
            assert!(line.is_ascii());
            assert!(line.chars().all(|c| c == ' ' || c.is_ascii_graphic()));
        }
    }

    #[test]
    fn reload_progress_reports_fraction_and_guards() {
        assert_eq!(reload_progress(2.0, 2.0), 0.0);
        assert!((reload_progress(1.0, 2.0) - 0.5).abs() < 1e-6);
        assert!((reload_progress(0.5, 2.0) - 0.75).abs() < 1e-6);
        assert!((reload_progress(0.002, 2.0) - 0.999).abs() < 1e-3);
        // Not reloading / invalid remaining time -> 0.0.
        assert_eq!(reload_progress(0.0, 2.0), 0.0);
        assert_eq!(reload_progress(-1.0, 2.0), 0.0);
        assert_eq!(reload_progress(f32::NAN, 2.0), 0.0);
        assert_eq!(reload_progress(f32::INFINITY, 2.0), 0.0);
        assert_eq!(reload_progress(f32::NEG_INFINITY, 2.0), 0.0);
        // Reloading with invalid total duration -> 1.0.
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(reload_progress(1.0, bad), 1.0, "reload_s={bad}");
        }
        // Remaining at or above total clamps to 0.0.
        assert_eq!(reload_progress(3.0, 2.0), 0.0);
        assert_eq!(reload_progress(2.0, 2.0), 0.0);
        // Monotonic: remaining decreasing from 2.0 to 0.01 never lowers progress.
        let mut prev = -1.0f32;
        for i in 0..=199u32 {
            let remaining = 2.0 - (i as f32) * 0.01;
            let p = reload_progress(remaining, 2.0);
            assert!(p >= prev, "remaining={remaining} p={p} prev={prev}");
            prev = p;
        }
        // Sweep: always finite and within 0..=1.
        for i in 0..=200u32 {
            let remaining = (i as f32) * 0.015;
            let total = 1.0 + (i % 7) as f32 * 0.5;
            let p = reload_progress(remaining, total);
            assert!(p.is_finite(), "remaining={remaining} total={total}");
            assert!((0.0..=1.0).contains(&p), "remaining={remaining} p={p}");
        }
        // Deterministic.
        for (r, s) in [(1.0f32, 2.0f32), (0.25, 1.5), (3.0, 2.0), (0.0, 0.0)] {
            assert_eq!(reload_progress(r, s), reload_progress(r, s));
        }
    }

    #[test]
    fn reload_bar_visible_gates_and_guards() {
        assert!(reload_bar_visible(true, true, 1.0, 2.0, false, false));
        // Each single gate hides the bar.
        assert!(!reload_bar_visible(false, true, 1.0, 2.0, false, false));
        assert!(!reload_bar_visible(true, false, 1.0, 2.0, false, false));
        assert!(!reload_bar_visible(true, true, 1.0, 2.0, true, false));
        assert!(!reload_bar_visible(true, true, 1.0, 2.0, false, true));
        // Invalid / absent reloading hides the bar.
        for bad in [0.0, -0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                !reload_bar_visible(true, true, bad, 2.0, false, false),
                "reloading={bad}"
            );
        }
        // Invalid total reload duration hides the bar.
        for bad in [0.0, -2.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                !reload_bar_visible(true, true, 1.0, bad, false, false),
                "reload_s={bad}"
            );
        }
        // Tiny positive remaining still counts as reloading.
        assert!(reload_bar_visible(true, true, 0.001, 2.0, false, false));
        // Deterministic.
        let a = reload_bar_visible(true, true, 0.75, 1.5, false, false);
        let b = reload_bar_visible(true, true, 0.75, 1.5, false, false);
        assert_eq!(a, b);
    }

    #[test]
    fn reload_bar_constants_and_colors() {
        let width = RELOAD_BAR_WIDTH_PX;
        let height = RELOAD_BAR_HEIGHT_PX;
        let offset_y = RELOAD_BAR_OFFSET_Y_PX;
        assert!(width.is_finite() && width > 0.0);
        assert!(height.is_finite() && height > 0.0);
        assert!(height < width);
        assert!(offset_y.is_finite() && offset_y > 0.0);
        let fill = RELOAD_BAR_COLOR.to_srgba();
        assert!(fill.red > fill.green && fill.green > fill.blue);
        assert!(fill.alpha > 0.0 && fill.alpha.is_finite());
        assert!(fill.red.is_finite() && fill.green.is_finite() && fill.blue.is_finite());
        let back = RELOAD_BAR_BACKDROP_COLOR.to_srgba();
        assert!(back.alpha > 0.0 && back.alpha < 1.0);
        assert!(
            back.red.is_finite()
                && back.green.is_finite()
                && back.blue.is_finite()
                && back.alpha.is_finite()
        );
        assert_ne!(RELOAD_BAR_COLOR, RELOAD_BAR_BACKDROP_COLOR);
        let fill_again = RELOAD_BAR_COLOR.to_srgba();
        assert_eq!(
            (fill.red, fill.green, fill.blue, fill.alpha),
            (
                fill_again.red,
                fill_again.green,
                fill_again.blue,
                fill_again.alpha
            )
        );
    }

    #[test]
    fn reload_bar_fill_color_brightens_toward_completion() {
        let start = RELOAD_BAR_COLOR.to_srgba();
        let done = RELOAD_BAR_DONE_COLOR.to_srgba();
        let c0 = reload_bar_fill_color(0.0).to_srgba();
        assert!((c0.red - start.red).abs() < 1e-5);
        assert!((c0.green - start.green).abs() < 1e-5);
        assert!((c0.blue - start.blue).abs() < 1e-5);
        assert!((c0.alpha - start.alpha).abs() < 1e-5);
        let c1 = reload_bar_fill_color(1.0).to_srgba();
        assert!((c1.red - done.red).abs() < 1e-5);
        assert!((c1.green - done.green).abs() < 1e-5);
        assert!((c1.blue - done.blue).abs() < 1e-5);
        assert!((c1.alpha - done.alpha).abs() < 1e-5);
        // Midpoint is the channel-wise average.
        let mid = reload_bar_fill_color(0.5).to_srgba();
        assert!((mid.red - (start.red + done.red) * 0.5).abs() < 1e-4);
        assert!((mid.green - (start.green + done.green) * 0.5).abs() < 1e-4);
        assert!((mid.blue - (start.blue + done.blue) * 0.5).abs() < 1e-4);
        assert!((mid.alpha - (start.alpha + done.alpha) * 0.5).abs() < 1e-4);
        // Non-finite progress falls back to the start colour.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = reload_bar_fill_color(bad).to_srgba();
            assert!((c.red - start.red).abs() < 1e-5, "bad={bad}");
            assert!((c.green - start.green).abs() < 1e-5, "bad={bad}");
            assert!((c.blue - start.blue).abs() < 1e-5, "bad={bad}");
            assert!((c.alpha - start.alpha).abs() < 1e-5, "bad={bad}");
        }
        // Finite out-of-range progress clamps to the endpoints.
        let neg = reload_bar_fill_color(-1.0).to_srgba();
        assert!((neg.red - start.red).abs() < 1e-5);
        assert!((neg.green - start.green).abs() < 1e-5);
        assert!((neg.blue - start.blue).abs() < 1e-5);
        assert!((neg.alpha - start.alpha).abs() < 1e-5);
        let over = reload_bar_fill_color(2.0).to_srgba();
        assert!((over.red - done.red).abs() < 1e-5);
        assert!((over.green - done.green).abs() < 1e-5);
        assert!((over.blue - done.blue).abs() < 1e-5);
        assert!((over.alpha - done.alpha).abs() < 1e-5);
        // Done is brighter in green and blue than start, and distinct.
        assert!(done.green > start.green && done.blue > start.blue);
        assert_ne!(RELOAD_BAR_COLOR, RELOAD_BAR_DONE_COLOR);
        // Sweep 0..=100%: finite, bounded, monotonic in g/b/a, red >= 1.
        let mut prev_g = f32::NEG_INFINITY;
        let mut prev_b = f32::NEG_INFINITY;
        let mut prev_a = f32::NEG_INFINITY;
        for i in 0..=100u32 {
            let progress = i as f32 / 100.0;
            let c = reload_bar_fill_color(progress).to_srgba();
            assert!(c.red.is_finite() && c.green.is_finite());
            assert!(c.blue.is_finite() && c.alpha.is_finite());
            for (v, lo, hi) in [
                (c.red, start.red.min(done.red), start.red.max(done.red)),
                (
                    c.green,
                    start.green.min(done.green),
                    start.green.max(done.green),
                ),
                (c.blue, start.blue.min(done.blue), start.blue.max(done.blue)),
                (
                    c.alpha,
                    start.alpha.min(done.alpha),
                    start.alpha.max(done.alpha),
                ),
            ] {
                assert!(
                    v >= lo - 1e-6 && v <= hi + 1e-6,
                    "progress={progress} v={v}"
                );
            }
            assert!(c.green >= prev_g, "progress={progress}");
            assert!(c.blue >= prev_b, "progress={progress}");
            assert!(c.alpha >= prev_a, "progress={progress}");
            assert!(c.red >= 1.0 - 1e-6, "progress={progress} red={}", c.red);
            prev_g = c.green;
            prev_b = c.blue;
            prev_a = c.alpha;
        }
        // Deterministic.
        for progress in [0.0f32, 0.25, 0.5, 0.83, 1.0] {
            let a = reload_bar_fill_color(progress).to_srgba();
            let b = reload_bar_fill_color(progress).to_srgba();
            assert_eq!(
                (a.red, a.green, a.blue, a.alpha),
                (b.red, b.green, b.blue, b.alpha)
            );
        }
    }

    #[test]
    fn reload_bar_breath_scale_breathes_bounded_and_guards() {
        let amp = RELOAD_BAR_BREATH_AMP;
        let rate = RELOAD_BAR_BREATH_RAD_PER_S;
        assert!((amp - 0.10).abs() < 1e-6, "amp={amp}");
        assert!((rate - 5.0).abs() < 1e-6, "rate={rate}");
        assert!(amp > 0.0 && amp < 1.0);
        // Non-finite time -> exactly 1.0 (no dimming).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(reload_bar_breath_scale(bad), 1.0, "t={bad}");
        }
        let cycle = std::f32::consts::TAU / rate;
        let crest = std::f32::consts::TAU / (4.0 * rate);
        let trough = 3.0 * std::f32::consts::TAU / (4.0 * rate);
        assert!(
            (reload_bar_breath_scale(crest) - 1.0).abs() < 1e-5,
            "crest={}",
            reload_bar_breath_scale(crest)
        );
        assert!(
            (reload_bar_breath_scale(trough) - (1.0 - amp)).abs() < 1e-5,
            "trough={}",
            reload_bar_breath_scale(trough)
        );
        assert!(
            (reload_bar_breath_scale(0.0) - (1.0 - amp * 0.5)).abs() < 1e-5,
            "mid={}",
            reload_bar_breath_scale(0.0)
        );
        // Periodic over one full cycle.
        assert!(
            (reload_bar_breath_scale(0.31 + cycle) - reload_bar_breath_scale(0.31)).abs() < 1e-4
        );
        // Sweep one cycle: finite, positive, bounded, deterministic.
        let lo = 1.0 - amp - 1e-6;
        let hi = 1.0 + 1e-6;
        for i in 0..200u32 {
            let t = cycle * (i as f32) / 199.0;
            let s = reload_bar_breath_scale(t);
            assert!(s.is_finite() && s > 0.0, "t={t} s={s}");
            assert!(s >= lo && s <= hi, "t={t} s={s}");
            assert_eq!(s, reload_bar_breath_scale(t), "t={t}");
        }
    }

    #[test]
    fn reload_bar_live_color_breathes_base_and_guards() {
        let crest = std::f32::consts::TAU / (4.0 * RELOAD_BAR_BREATH_RAD_PER_S);
        let trough = 3.0 * crest;
        for progress in [-0.5f32, 0.0, 0.35, 0.5, 1.0, 2.0, f32::NAN] {
            let base = reload_bar_fill_color(progress).to_srgba();
            for t in [0.0f32, 0.31, crest, trough] {
                let live = reload_bar_live_color(progress, t).to_srgba();
                let m = reload_bar_breath_scale(t);
                assert!(
                    (live.alpha - base.alpha).abs() < 1e-6,
                    "progress={progress} t={t}"
                );
                for (ch, want) in [
                    (live.red, base.red * m),
                    (live.green, base.green * m),
                    (live.blue, base.blue * m),
                ] {
                    assert!(
                        (ch - want).abs() < 1e-5,
                        "progress={progress} t={t} ch={ch} want={want}"
                    );
                    assert!(
                        ch.is_finite() && (0.0..=1.0).contains(&ch),
                        "progress={progress} t={t} ch={ch}"
                    );
                }
            }
            // Bad time -> base colour exactly (no dimming fallback).
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let live = reload_bar_live_color(progress, bad).to_srgba();
                assert!(
                    (live.red - base.red).abs() < 1e-6,
                    "progress={progress} t={bad}"
                );
                assert!(
                    (live.green - base.green).abs() < 1e-6,
                    "progress={progress} t={bad}"
                );
                assert!(
                    (live.blue - base.blue).abs() < 1e-6,
                    "progress={progress} t={bad}"
                );
                assert!(
                    (live.alpha - base.alpha).abs() < 1e-6,
                    "progress={progress} t={bad}"
                );
            }
            // Crest -> base RGBA exactly.
            let live_crest = reload_bar_live_color(progress, crest).to_srgba();
            assert!(
                (live_crest.red - base.red).abs() < 1e-6,
                "progress={progress}"
            );
            assert!(
                (live_crest.green - base.green).abs() < 1e-6,
                "progress={progress}"
            );
            assert!(
                (live_crest.blue - base.blue).abs() < 1e-6,
                "progress={progress}"
            );
            assert!(
                (live_crest.alpha - base.alpha).abs() < 1e-6,
                "progress={progress}"
            );
            // Trough -> RGB dimmed by 1 - AMP, alpha preserved.
            let live_trough = reload_bar_live_color(progress, trough).to_srgba();
            let dim = 1.0 - RELOAD_BAR_BREATH_AMP;
            assert!(
                (live_trough.red - base.red * dim).abs() < 1e-5,
                "progress={progress}"
            );
            assert!(
                (live_trough.green - base.green * dim).abs() < 1e-5,
                "progress={progress}"
            );
            assert!(
                (live_trough.blue - base.blue * dim).abs() < 1e-5,
                "progress={progress}"
            );
            assert!(
                (live_trough.alpha - base.alpha).abs() < 1e-6,
                "progress={progress}"
            );
            // Deterministic.
            let a = reload_bar_live_color(progress, 0.31).to_srgba();
            let b = reload_bar_live_color(progress, 0.31).to_srgba();
            assert_eq!(
                (a.red, a.green, a.blue, a.alpha),
                (b.red, b.green, b.blue, b.alpha),
                "progress={progress}"
            );
        }
        // t = 0 is the midpoint (0.95x of base).
        let base = reload_bar_fill_color(0.5).to_srgba();
        let mid = reload_bar_live_color(0.5, 0.0).to_srgba();
        assert!((mid.red - base.red * 0.95).abs() < 1e-5);
        assert!((mid.green - base.green * 0.95).abs() < 1e-5);
        assert!((mid.blue - base.blue * 0.95).abs() < 1e-5);
        assert!((mid.alpha - base.alpha).abs() < 1e-6);
    }

    #[test]
    fn reload_bar_done_color_is_finite_and_distinct() {
        let done = RELOAD_BAR_DONE_COLOR.to_srgba();
        for v in [done.red, done.green, done.blue, done.alpha] {
            assert!(v.is_finite() && (0.0..=1.0).contains(&v));
        }
        assert!((done.alpha - 1.0).abs() < 1e-6);
        assert!(done.red > done.green && done.green > done.blue);
        assert_ne!(RELOAD_BAR_DONE_COLOR, RELOAD_BAR_COLOR);
        assert_ne!(RELOAD_BAR_DONE_COLOR, RELOAD_BAR_BACKDROP_COLOR);
    }

    #[test]
    fn ammo_bar_progress_uses_reload_or_mag_fraction() {
        let approx = |a: f32, b: f32, eps: f32| (a - b).abs() <= eps;
        // Valid reload durations: shares reload_progress with the crosshair bar.
        assert_eq!(ammo_bar_progress(2.0, 2.0, 10, 30), 0.0);
        assert!(approx(ammo_bar_progress(1.0, 2.0, 10, 30), 0.5, 1e-6));
        assert!(approx(ammo_bar_progress(0.5, 2.0, 10, 30), 0.75, 1e-6));
        // Not reloading: magazine fraction via frac.
        assert!(approx(ammo_bar_progress(0.0, 2.0, 15, 30), 0.5, 1e-6));
        assert!(approx(ammo_bar_progress(0.0, 2.0, 30, 30), 1.0, 1e-6));
        assert!(approx(ammo_bar_progress(0.0, 2.0, 0, 30), 0.0, 1e-6));
        // Invalid reload durations fall back to the magazine fraction.
        for bad_s in [0.0f32, -2.0, f32::NAN, f32::INFINITY] {
            assert!(
                approx(ammo_bar_progress(1.0, bad_s, 10, 30), 1.0 / 3.0, 1e-5),
                "reload_s={bad_s}"
            );
        }
        // Non-finite / negative reloading falls back to the magazine fraction.
        for bad_r in [f32::NAN, f32::INFINITY, -1.0] {
            assert!(
                approx(ammo_bar_progress(bad_r, 2.0, 10, 30), 1.0 / 3.0, 1e-5),
                "reloading={bad_r}"
            );
        }
        // Zero magazine size yields 0.0 (via frac's max guard).
        assert_eq!(ammo_bar_progress(0.0, 2.0, 0, 0), 0.0);
        assert_eq!(ammo_bar_progress(0.0, 2.0, 10, 0), 0.0);
        // Valid reload pairs match reload_progress exactly.
        for (r, rs) in [(2.0f32, 2.0f32), (1.5, 2.0), (0.25, 1.0), (0.125, 1.0)] {
            let got = ammo_bar_progress(r, rs, 10, 30);
            let want = reload_progress(r, rs);
            assert!(
                approx(got, want, 1e-6),
                "r={r} rs={rs} got={got} want={want}"
            );
        }
        // Sweep 0..=100%: always finite and bounded.
        for i in 0..=100u32 {
            let r = i as f32 / 50.0;
            let p = ammo_bar_progress(r, 2.0, i % 31, 30);
            assert!(p.is_finite() && (0.0..=1.0).contains(&p), "r={r} p={p}");
            let q = ammo_bar_progress(0.0, 2.0, i % 31, 30);
            assert!(q.is_finite() && (0.0..=1.0).contains(&q), "q={q}");
        }
        // Deterministic.
        for (r, rs, ammo, mag) in [
            (1.0f32, 2.0f32, 10u32, 30u32),
            (0.0, 2.0, 7, 30),
            (1.0, 0.0, 10, 30),
        ] {
            assert_eq!(
                ammo_bar_progress(r, rs, ammo, mag),
                ammo_bar_progress(r, rs, ammo, mag)
            );
        }
    }

    /// Channel midpoint between the ammo-panel bar's low base and pulse crest.
    fn ammo_bar_low_midpoint() -> Color {
        let lo = AMMO_BAR_LOW_COLOR.to_srgba();
        let hi = AMMO_BAR_LOW_PULSE_COLOR.to_srgba();
        Color::srgb(
            (lo.red + hi.red) * 0.5,
            (lo.green + hi.green) * 0.5,
            (lo.blue + hi.blue) * 0.5,
        )
    }

    #[test]
    fn ammo_bar_low_color_pulses_in_sync_with_ammo_counter() {
        let pi = std::f32::consts::PI;
        let mid = ammo_bar_low_midpoint();
        // t = 0 -> s = 0.5 -> channel midpoint.
        assert!(
            ammo_srgba_close(ammo_bar_low_color(0.0), mid, 1e-5),
            "t=0 got {:?} want {mid:?}",
            ammo_bar_low_color(0.0)
        );
        // Crest: sin = 1 -> bright red-orange pulse colour.
        let crest_t = 0.5 * pi / AMMO_PULSE_RAD_PER_S;
        assert!(
            ammo_srgba_close(ammo_bar_low_color(crest_t), AMMO_BAR_LOW_PULSE_COLOR, 1e-5),
            "crest got {:?}",
            ammo_bar_low_color(crest_t)
        );
        // Trough: sin = -1 -> deep red base colour.
        let trough_t = 1.5 * pi / AMMO_PULSE_RAD_PER_S;
        assert!(
            ammo_srgba_close(ammo_bar_low_color(trough_t), AMMO_BAR_LOW_COLOR, 1e-5),
            "trough got {:?}",
            ammo_bar_low_color(trough_t)
        );
        // Non-finite t rests at the midpoint (same as t = 0).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                ammo_srgba_close(ammo_bar_low_color(bad), mid, 1e-5),
                "t={bad} got {:?}",
                ammo_bar_low_color(bad)
            );
            assert!(ammo_srgba_close(
                ammo_bar_low_color(bad),
                ammo_bar_low_color(0.0),
                1e-5
            ));
        }
        // Same pulse shape as the big ammo counter: per-channel equality.
        for t in [0.0f32, 0.1, 0.4, 0.9, 1.7] {
            let bar = ammo_bar_low_color(t);
            let counter = ammo_color(false, true, true, t);
            assert!(
                ammo_srgba_close(bar, counter, 1e-5),
                "t={t} bar={bar:?} counter={counter:?}"
            );
        }
        // Periodic with TAU / AMMO_PULSE_RAD_PER_S.
        let period = std::f32::consts::TAU / AMMO_PULSE_RAD_PER_S;
        for t in [0.0f32, 0.1, 0.4, 0.9, 1.7, crest_t, trough_t] {
            assert!(
                ammo_srgba_close(ammo_bar_low_color(t), ammo_bar_low_color(t + period), 1e-5),
                "period t={t}"
            );
        }
        // Sweep: finite, opaque, bounded between base and pulse, deterministic.
        let lo = AMMO_BAR_LOW_COLOR.to_srgba();
        let hi = AMMO_BAR_LOW_PULSE_COLOR.to_srgba();
        for i in 0..200u32 {
            let t = i as f32 * 0.031;
            let c = ammo_bar_low_color(t);
            let s = c.to_srgba();
            assert!(
                s.red.is_finite() && s.green.is_finite() && s.blue.is_finite(),
                "t={t}"
            );
            assert!((s.alpha - 1.0).abs() <= 1e-6, "t={t} alpha={}", s.alpha);
            for (v, a, b) in [
                (s.red, lo.red, hi.red),
                (s.green, lo.green, hi.green),
                (s.blue, lo.blue, hi.blue),
            ] {
                assert!(v >= a - 1e-5 && v <= b + 1e-5, "t={t} v={v}");
            }
            let again = ammo_bar_low_color(t).to_srgba();
            assert_eq!(
                (s.red, s.green, s.blue, s.alpha),
                (again.red, again.green, again.blue, again.alpha),
                "t={t}"
            );
        }
    }

    #[test]
    fn ammo_bar_color_low_ammo_uses_pulse() {
        let pi = std::f32::consts::PI;
        let crest = 0.5 * pi / AMMO_PULSE_RAD_PER_S;
        let idle = AMMO_BAR_IDLE_COLOR;
        let finite = |c: Color| {
            let s = c.to_srgba();
            s.red.is_finite() && s.green.is_finite() && s.blue.is_finite() && s.alpha.is_finite()
        };
        // Low ammo while alive uses the pulse at the given time.
        assert!(ammo_srgba_close(
            ammo_bar_color(0.0, 2.0, true, true, 0.0, 0.0),
            ammo_bar_low_color(0.0),
            1e-5
        ));
        assert!(ammo_srgba_close(
            ammo_bar_color(0.0, 2.0, true, true, 0.0, crest),
            ammo_bar_low_color(crest),
            1e-5
        ));
        assert!(ammo_srgba_close(
            ammo_bar_color(0.0, 2.0, true, true, 0.0, crest),
            AMMO_BAR_LOW_PULSE_COLOR,
            1e-5
        ));
        // Not low ammo (alive or dead) and dead low-ammo stay idle grey-blue.
        for &(low, alive) in &[(false, true), (false, false), (true, false)] {
            for t in [0.0f32, crest, f32::NAN, f32::INFINITY] {
                let c = ammo_bar_color(0.0, 2.0, low, alive, 0.0, t);
                assert!(
                    ammo_srgba_close(c, idle, 1e-5),
                    "low={low} alive={alive} t={t} got {c:?}"
                );
            }
        }
        // Dead low-ammo does not pulse: crest equals midpoint equals base-idle.
        let dead_a = ammo_bar_color(0.0, 2.0, true, false, 0.0, 0.0);
        let dead_b = ammo_bar_color(0.0, 2.0, true, false, 0.0, crest);
        assert!(ammo_srgba_close(dead_a, dead_b, 1e-5));
        // Valid reload wins over the low-ammo pulse for any t.
        for &(progress, r) in &[(0.0f32, 2.0f32), (0.5, 1.0), (1.0, 0.0001)] {
            for t in [
                0.0f32,
                crest,
                1.5 * pi / AMMO_PULSE_RAD_PER_S,
                -3.0,
                f32::NAN,
            ] {
                let got = ammo_bar_color(r, 2.0, true, true, progress, t);
                assert!(
                    ammo_srgba_close(got, reload_bar_fill_color(progress), 1e-5),
                    "progress={progress} t={t}"
                );
            }
        }
        // Invalid reload durations fall back to low pulse / idle.
        for (r, rs) in [
            (1.0f32, 0.0f32),
            (1.0, f32::NAN),
            (f32::NAN, 2.0),
            (1.0, -1.0),
            (1.0, f32::INFINITY),
        ] {
            for t in [0.0f32, crest, 0.7, f32::NAN] {
                let c = ammo_bar_color(r, rs, true, true, 0.5, t);
                assert!(
                    ammo_srgba_close(c, ammo_bar_low_color(t), 1e-5),
                    "r={r} rs={rs} t={t}"
                );
                let d = ammo_bar_color(r, rs, true, false, 0.5, t);
                assert!(ammo_srgba_close(d, idle, 1e-5), "dead r={r} rs={rs} t={t}");
                let n = ammo_bar_color(r, rs, false, true, 0.5, t);
                assert!(
                    ammo_srgba_close(n, idle, 1e-5),
                    "not low r={r} rs={rs} t={t}"
                );
            }
        }
        // All outputs finite and deterministic across a sweep.
        for i in 0..=100u32 {
            let p = i as f32 / 100.0;
            let t = i as f32 * 0.037;
            let c = ammo_bar_color(p * 2.0, 2.0, i % 2 == 0, i % 3 == 0, p, t);
            assert!(finite(c), "p={p} t={t}");
            let d = ammo_bar_color(p * 2.0, 2.0, i % 2 == 0, i % 3 == 0, p, t);
            assert_eq!(c, d);
        }
    }

    #[test]
    fn ammo_bar_color_heats_during_reload_and_keeps_low_idle() {
        let approx = |a: f32, b: f32, eps: f32| (a - b).abs() <= eps;
        let low = AMMO_BAR_LOW_COLOR.to_srgba();
        let idle = AMMO_BAR_IDLE_COLOR.to_srgba();
        let finite = |c: Color| {
            let s = c.to_srgba();
            s.red.is_finite() && s.green.is_finite() && s.blue.is_finite() && s.alpha.is_finite()
        };
        let pi = std::f32::consts::PI;
        let crest_t = 0.5 * pi / AMMO_PULSE_RAD_PER_S;
        let mid = ammo_bar_low_midpoint();
        // Valid reload: matches reload_bar_fill_color at start, mid, and done.
        for (progress, r) in [(0.0f32, 2.0f32), (0.5, 1.0), (1.0, 0.0001)] {
            let got = ammo_bar_color(r, 2.0, false, true, progress, 0.0).to_srgba();
            let want = reload_bar_fill_color(progress).to_srgba();
            assert!(approx(got.red, want.red, 1e-5), "progress={progress}");
            assert!(approx(got.green, want.green, 1e-5), "progress={progress}");
            assert!(approx(got.blue, want.blue, 1e-5), "progress={progress}");
            assert!(approx(got.alpha, want.alpha, 1e-5), "progress={progress}");
        }
        // Reload colour wins over low-ammo/dead branches.
        let dead_reload = ammo_bar_color(1.0, 2.0, true, false, 0.0, crest_t).to_srgba();
        let start = reload_bar_fill_color(0.0).to_srgba();
        assert!(approx(dead_reload.red, start.red, 1e-5));
        assert!(approx(dead_reload.green, start.green, 1e-5));
        assert!(approx(dead_reload.blue, start.blue, 1e-5));
        assert!(approx(dead_reload.alpha, start.alpha, 1e-5));
        // Invalid reload durations take the low pulse / idle branch.
        for (r, rs) in [
            (1.0f32, 0.0f32),
            (1.0, f32::NAN),
            (f32::NAN, 2.0),
            (1.0, -1.0),
            (1.0, f32::INFINITY),
        ] {
            // Non-finite t -> midpoint of the low-ammo pulse.
            let c = ammo_bar_color(r, rs, true, true, 0.5, f32::NAN);
            assert!(ammo_srgba_close(c, mid, 1e-5), "r={r} rs={rs} got {c:?}");
            // Low ammo while dead -> idle even at the pulse crest.
            let d = ammo_bar_color(r, rs, true, false, 0.5, crest_t).to_srgba();
            assert!(approx(d.red, idle.red, 1e-5), "r={r} rs={rs}");
            assert!(approx(d.green, idle.green, 1e-5), "r={r} rs={rs}");
            assert!(approx(d.blue, idle.blue, 1e-5), "r={r} rs={rs}");
        }
        // Low-ammo base colour is the documented red.
        assert!(approx(low.red, 0.92, 1e-5));
        assert!(approx(low.green, 0.28, 1e-5));
        assert!(approx(low.blue, 0.20, 1e-5));
        // Idle colour is the documented grey-blue.
        assert!(approx(idle.red, 0.55, 1e-5));
        assert!(approx(idle.green, 0.62, 1e-5));
        assert!(approx(idle.blue, 0.72, 1e-5));
        // Not low ammo -> idle regardless of alive.
        for alive in [false, true] {
            let c = ammo_bar_color(0.0, 2.0, false, alive, 0.5, crest_t).to_srgba();
            assert!(approx(c.red, idle.red, 1e-5));
            assert!(approx(c.green, idle.green, 1e-5));
            assert!(approx(c.blue, idle.blue, 1e-5));
        }
        // Low ammo while alive pulses: non-finite t -> midpoint, crest ->
        // bright pulse; while dead -> idle.
        let mid_got = ammo_bar_color(0.0, 2.0, true, true, 0.5, f32::INFINITY);
        assert!(
            ammo_srgba_close(mid_got, mid, 1e-5),
            "non-finite t got {mid_got:?}"
        );
        let bright = ammo_bar_color(0.0, 2.0, true, true, 0.5, crest_t);
        assert!(
            ammo_srgba_close(bright, AMMO_BAR_LOW_PULSE_COLOR, 1e-5),
            "crest got {bright:?}"
        );
        let dead = ammo_bar_color(0.0, 2.0, true, false, 0.5, crest_t).to_srgba();
        assert!(approx(dead.red, idle.red, 1e-5));
        assert!(approx(dead.green, idle.green, 1e-5));
        assert!(approx(dead.blue, idle.blue, 1e-5));
        // Not reloading uses idle for the progress argument pan.
        let not_reloading = ammo_bar_color(0.0, 2.0, false, true, 0.5, crest_t).to_srgba();
        assert!(approx(not_reloading.red, idle.red, 1e-5));
        assert!(approx(not_reloading.green, idle.green, 1e-5));
        assert!(approx(not_reloading.blue, idle.blue, 1e-5));
        // All outputs finite and deterministic across a sweep.
        for i in 0..=100u32 {
            let p = i as f32 / 100.0;
            let t = i as f32 * 0.037;
            let c = ammo_bar_color(p * 2.0, 2.0, i % 2 == 0, i % 3 == 0, p, t);
            assert!(finite(c), "p={p} t={t}");
            let a = c.to_srgba();
            let b = ammo_bar_color(p * 2.0, 2.0, i % 2 == 0, i % 3 == 0, p, t).to_srgba();
            assert_eq!(
                (a.red, a.green, a.blue, a.alpha),
                (b.red, b.green, b.blue, b.alpha)
            );
        }
    }

    #[test]
    fn low_ammo_pulse_rate_scale_and_rate_per_weapon() {
        let base = AMMO_PULSE_RAD_PER_S;
        assert_eq!(base, 7.0);
        // Per-weapon multipliers: sniper 0.8, shotgun 0.85, lmg 0.9, smg 1.3,
        // rifle and unknown/empty ids 1.0.
        for (id, want) in [
            ("sniper", 0.8f32),
            ("shotgun", 0.85),
            ("lmg", 0.9),
            ("smg", 1.3),
            ("rifle", 1.0),
            ("", 1.0),
            ("railgun", 1.0),
        ] {
            let got = low_ammo_pulse_rate_scale(id);
            assert!(
                (got - want).abs() <= 1e-6,
                "id={id:?} scale={got} want={want}"
            );
            assert!(
                got.is_finite() && got > 0.0 && (0.8 - 1e-6..=1.3 + 1e-6).contains(&got),
                "id={id:?} scale={got}"
            );
        }
        // Ordering: SMG fastest, then rifle > lmg > shotgun > sniper.
        let smg = low_ammo_pulse_rate_scale("smg");
        let rifle = low_ammo_pulse_rate_scale("rifle");
        let lmg = low_ammo_pulse_rate_scale("lmg");
        let shotgun = low_ammo_pulse_rate_scale("shotgun");
        let sniper = low_ammo_pulse_rate_scale("sniper");
        assert!(smg > rifle && rifle > lmg && lmg > shotgun && shotgun > sniper);
        // Rate = AMMO_PULSE_RAD_PER_S * scale for every id.
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"];
        for id in ids {
            let rate = low_ammo_pulse_rate_for(id);
            let expected = base * low_ammo_pulse_rate_scale(id);
            assert!(
                (rate - expected).abs() <= 1e-6,
                "id={id:?} rate={rate} expected={expected}"
            );
            assert!(rate.is_finite() && rate > 0.0, "id={id:?} rate={rate}");
            assert!(
                (5.6 - 1e-6..=9.1 + 1e-6).contains(&rate),
                "id={id:?} rate={rate}"
            );
            assert_eq!(rate, low_ammo_pulse_rate_for(id), "id={id:?}");
        }
        // Exact base for rifle/unknown/empty; documented values otherwise.
        for id in ["rifle", "", "unknown"] {
            assert_eq!(low_ammo_pulse_rate_for(id), 7.0, "id={id:?}");
        }
        for (id, want) in [
            ("sniper", 5.6f32),
            ("shotgun", 5.95),
            ("lmg", 6.3),
            ("smg", 9.1),
        ] {
            let rate = low_ammo_pulse_rate_for(id);
            assert!(
                (rate - want).abs() <= 1e-5,
                "id={id:?} rate={rate} want={want}"
            );
        }
    }

    #[test]
    fn ammo_colors_for_delegate_at_baseline_and_guards() {
        let ts = [
            0.0f32,
            -0.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            0.05,
            0.2244,
            1.0,
        ];
        let rgba = |c: Color| {
            let s = c.to_srgba();
            (s.red, s.green, s.blue, s.alpha)
        };
        for id in ["rifle", "", "railgun"] {
            for reloading in [false, true] {
                for low in [false, true] {
                    for alive in [false, true] {
                        for t in ts {
                            assert_eq!(
                                rgba(ammo_color_for(reloading, low, alive, t, id)),
                                rgba(ammo_color(reloading, low, alive, t)),
                                "ammo id={id:?} r={reloading} low={low} alive={alive} t={t}"
                            );
                            assert_eq!(
                                rgba(ammo_sub_color_for(reloading, low, alive, t, id)),
                                rgba(ammo_sub_color(reloading, low, alive, t)),
                                "sub id={id:?} r={reloading} low={low} alive={alive} t={t}"
                            );
                            assert_eq!(
                                rgba(weapon_slots_color_for(reloading, low, alive, t, id)),
                                rgba(weapon_slots_color(reloading, low, alive, t)),
                                "slots id={id:?} r={reloading} low={low} alive={alive} t={t}"
                            );
                            let r = if reloading { 1.0f32 } else { 0.0 };
                            assert_eq!(
                                rgba(ammo_bar_color_for(r, 2.0, low, alive, 0.5, t, id)),
                                rgba(ammo_bar_color(r, 2.0, low, alive, 0.5, t)),
                                "bar id={id:?} r={reloading} low={low} alive={alive} t={t}"
                            );
                        }
                    }
                }
            }
            for t in ts {
                assert_eq!(
                    rgba(ammo_bar_low_color_for(t, id)),
                    rgba(ammo_bar_low_color(t)),
                    "bar_low id={id:?} t={t}"
                );
            }
        }
    }

    #[test]
    fn ammo_colors_for_pulse_at_per_weapon_rate() {
        let tau = std::f32::consts::TAU;
        let mid_low = {
            let lo = AMMO_LOW_COLOR.to_srgba();
            let hi = AMMO_LOW_PULSE_COLOR.to_srgba();
            Color::srgb(
                (lo.red + hi.red) * 0.5,
                (lo.green + hi.green) * 0.5,
                (lo.blue + hi.blue) * 0.5,
            )
        };
        let bar_mid = ammo_bar_low_midpoint();
        for id in ["sniper", "shotgun", "lmg", "smg"] {
            let rate = low_ammo_pulse_rate_for(id);
            let crest_t = std::f32::consts::FRAC_PI_2 / rate;
            let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
            let period = tau / rate;
            // Crest: bright warning red-orange.
            let crest = Color::srgb(1.0, 0.48, 0.36);
            assert!(
                ammo_srgba_close(ammo_color_for(false, true, true, crest_t, id), crest, 1e-5),
                "id={id} big crest"
            );
            assert!(
                ammo_srgba_close(
                    ammo_color_for(false, true, true, trough_t, id),
                    AMMO_LOW_COLOR,
                    1e-5
                ),
                "id={id} big trough"
            );
            assert!(
                ammo_srgba_close(
                    ammo_sub_color_for(false, true, true, crest_t, id),
                    crest,
                    1e-5
                ),
                "id={id} sub crest"
            );
            assert!(
                ammo_srgba_close(
                    ammo_sub_color_for(false, true, true, trough_t, id),
                    AMMO_LOW_COLOR,
                    1e-5
                ),
                "id={id} sub trough"
            );
            assert!(
                ammo_srgba_close(
                    weapon_slots_color_for(false, true, true, crest_t, id),
                    crest,
                    1e-5
                ),
                "id={id} slots crest"
            );
            assert!(
                ammo_srgba_close(
                    weapon_slots_color_for(false, true, true, trough_t, id),
                    AMMO_LOW_COLOR,
                    1e-5
                ),
                "id={id} slots trough"
            );
            // Bar low pulse crest/trough.
            assert!(
                ammo_srgba_close(
                    ammo_bar_low_color_for(crest_t, id),
                    AMMO_BAR_LOW_PULSE_COLOR,
                    1e-5
                ),
                "id={id} bar crest"
            );
            assert!(
                ammo_srgba_close(
                    ammo_bar_low_color_for(trough_t, id),
                    AMMO_BAR_LOW_COLOR,
                    1e-5
                ),
                "id={id} bar trough"
            );
            // Periodicity at the weapon's own period.
            let t = 0.07f32;
            assert!(
                ammo_srgba_close(
                    ammo_color_for(false, true, true, t, id),
                    ammo_color_for(false, true, true, t + period, id),
                    1e-4
                ),
                "id={id} big period"
            );
            assert!(
                ammo_srgba_close(
                    ammo_bar_low_color_for(t, id),
                    ammo_bar_low_color_for(t + period, id),
                    1e-4
                ),
                "id={id} bar period"
            );
            // Midpoint at t=0 and at non-finite t.
            for t in [0.0f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert!(
                    ammo_srgba_close(ammo_color_for(false, true, true, t, id), mid_low, 1e-5),
                    "id={id} big mid t={t}"
                );
                assert!(
                    ammo_srgba_close(ammo_sub_color_for(false, true, true, t, id), mid_low, 1e-5),
                    "id={id} sub mid t={t}"
                );
                assert!(
                    ammo_srgba_close(
                        weapon_slots_color_for(false, true, true, t, id),
                        mid_low,
                        1e-5
                    ),
                    "id={id} slots mid t={t}"
                );
                assert!(
                    ammo_srgba_close(ammo_bar_low_color_for(t, id), bar_mid, 1e-5),
                    "id={id} bar mid t={t}"
                );
            }
            // Reloading wins for all text helpers: exact amber.
            for alive in [false, true] {
                for low in [false, true] {
                    assert_eq!(
                        ammo_color_for(true, low, alive, crest_t, id),
                        AMMO_RELOAD_COLOR,
                        "id={id} big reload"
                    );
                    assert_eq!(
                        ammo_sub_color_for(true, low, alive, crest_t, id),
                        AMMO_RELOAD_COLOR,
                        "id={id} sub reload"
                    );
                    assert_eq!(
                        weapon_slots_color_for(true, low, alive, crest_t, id),
                        AMMO_RELOAD_COLOR,
                        "id={id} slots reload"
                    );
                }
            }
            // Dead low-ammo rests at the non-pulse colours.
            assert_eq!(
                ammo_color_for(false, true, false, crest_t, id),
                Color::WHITE,
                "id={id} dead big"
            );
            assert_eq!(
                ammo_sub_color_for(false, true, false, crest_t, id),
                AMMO_SUB_COLOR,
                "id={id} dead sub"
            );
            assert_eq!(
                weapon_slots_color_for(false, true, false, crest_t, id),
                WEAPON_SLOTS_COLOR,
                "id={id} dead slots"
            );
            assert!(
                ammo_srgba_close(
                    ammo_bar_color_for(0.0, 2.0, true, false, 0.0, crest_t, id),
                    AMMO_BAR_IDLE_COLOR,
                    1e-6
                ),
                "id={id} dead bar"
            );
            // Bar low branch matches the per-weapon low pulse exactly.
            let bar_low = ammo_bar_color_for(0.0, 2.0, true, true, 0.0, crest_t, id).to_srgba();
            let low_for = ammo_bar_low_color_for(crest_t, id).to_srgba();
            assert_eq!(
                (bar_low.red, bar_low.green, bar_low.blue, bar_low.alpha),
                (low_for.red, low_for.green, low_for.blue, low_for.alpha),
                "id={id} bar low exact"
            );
            // Active valid reload returns reload_bar_fill_color regardless of
            // weapon.
            for progress in [0.0f32, 0.5, 1.0] {
                let got = ammo_bar_color_for(1.0, 2.0, false, true, progress, crest_t, id);
                assert!(
                    ammo_srgba_close(got, reload_bar_fill_color(progress), 1e-6),
                    "id={id} progress={progress}"
                );
            }
        }
        // Rate ordering: at the SMG crest time the SMG is at its bright crest
        // while the rifle (slower 7.0 rad/s) has not yet reached its crest.
        let smg_crest_t = std::f32::consts::FRAC_PI_2 / 9.1;
        let smg = ammo_color_for(false, true, true, smg_crest_t, "smg");
        assert!(
            ammo_srgba_close(smg, Color::srgb(1.0, 0.48, 0.36), 1e-5),
            "smg crest got {smg:?}"
        );
        let rifle = ammo_color_for(false, true, true, smg_crest_t, "rifle").to_srgba();
        let smg_s = smg.to_srgba();
        assert!(
            (rifle.red - smg_s.red).abs() > 0.005
                || (rifle.green - smg_s.green).abs() > 0.005
                || (rifle.blue - smg_s.blue).abs() > 0.005,
            "rifle should differ from the SMG crest at t={smg_crest_t}"
        );
        // Later in the cycle the per-weapon rates diverge clearly: at t = 0.4
        // s the SMG is deep in its trough half while the rifle is still near
        // its bright side, so the channels differ by more than 0.05.
        let rifle_late = ammo_color_for(false, true, true, 0.4, "rifle").to_srgba();
        let smg_late = ammo_color_for(false, true, true, 0.4, "smg").to_srgba();
        assert!(
            (rifle_late.red - smg_late.red).abs() > 0.05
                || (rifle_late.green - smg_late.green).abs() > 0.05
                || (rifle_late.blue - smg_late.blue).abs() > 0.05,
            "rifle and SMG should diverge at t=0.4"
        );
    }

    #[test]
    fn reload_completed_edge_gates_and_guards() {
        // Baseline: visible on the previous frame, live and alive, no menu,
        // HUD shown, reload timer reached zero.
        assert!(reload_completed_edge(true, true, true, 0.0, false, false));
        // Negative, NaN and infinite remaining time all count as ended.
        assert!(reload_completed_edge(true, true, true, -0.5, false, false));
        assert!(reload_completed_edge(
            true,
            true,
            true,
            f32::NAN,
            false,
            false
        ));
        assert!(reload_completed_edge(
            true,
            true,
            true,
            f32::INFINITY,
            false,
            false
        ));
        assert!(reload_completed_edge(
            true,
            true,
            true,
            f32::NEG_INFINITY,
            false,
            false
        ));
        // Still reloading: no edge.
        assert!(!reload_completed_edge(true, true, true, 0.01, false, false));
        // Not previously visible: no edge even when reloading is 0.
        assert!(!reload_completed_edge(false, true, true, 0.0, false, false));
        // Each visibility gate suppresses the edge.
        assert!(!reload_completed_edge(true, false, true, 0.0, false, false));
        assert!(!reload_completed_edge(true, true, false, 0.0, false, false));
        assert!(!reload_completed_edge(true, true, true, 0.0, true, false));
        assert!(!reload_completed_edge(true, true, true, 0.0, false, true));
        // Deterministic.
        for _ in 0..3 {
            assert!(reload_completed_edge(true, true, true, 0.0, false, false));
            assert!(!reload_completed_edge(true, true, true, 0.5, false, false));
        }
    }

    #[test]
    fn reload_flash_alpha_fades_and_guards() {
        let s = RELOAD_COMPLETE_FLASH_S;
        assert!(s.is_finite() && s > 0.0 && s < 0.5);
        assert!((reload_flash_alpha(s) - 1.0).abs() < 1e-6);
        assert!((reload_flash_alpha(s * 0.5) - 0.5).abs() < 1e-5);
        assert!((reload_flash_alpha(s * 0.1) - 0.1).abs() < 1e-4);
        assert_eq!(reload_flash_alpha(0.0), 0.0);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(reload_flash_alpha(bad), 0.0);
        }
        assert_eq!(reload_flash_alpha(-0.5), 0.0);
        // Sweep: finite in [0, 1], non-decreasing in timer.
        let mut prev = 0.0f32;
        for i in 0..=100u32 {
            let timer = s * i as f32 / 100.0;
            let a = reload_flash_alpha(timer);
            assert!(a.is_finite() && (0.0..=1.0).contains(&a), "timer={timer}");
            assert!(a >= prev, "timer={timer} a={a} prev={prev}");
            prev = a;
        }
        // Deterministic.
        for timer in [0.0f32, 0.02, 0.09, 0.18] {
            assert_eq!(reload_flash_alpha(timer), reload_flash_alpha(timer));
        }
    }

    #[test]
    fn reload_flash_color_uses_done_colour_and_fades() {
        let s = RELOAD_COMPLETE_FLASH_S;
        let done = RELOAD_BAR_DONE_COLOR.to_srgba();
        let full = reload_flash_color(s).to_srgba();
        assert!((full.red - done.red).abs() < 1e-5);
        assert!((full.green - done.green).abs() < 1e-5);
        assert!((full.blue - done.blue).abs() < 1e-5);
        assert!((full.alpha - done.alpha).abs() < 1e-5);
        let half = reload_flash_color(s * 0.5).to_srgba();
        assert!((half.red - done.red).abs() < 1e-5);
        assert!((half.green - done.green).abs() < 1e-5);
        assert!((half.blue - done.blue).abs() < 1e-5);
        assert!((half.alpha - done.alpha * 0.5).abs() < 1e-5);
        for (timer, c) in [
            (0.0f32, reload_flash_color(0.0).to_srgba()),
            (-0.5, reload_flash_color(-0.5).to_srgba()),
            (f32::NAN, reload_flash_color(f32::NAN).to_srgba()),
            (f32::INFINITY, reload_flash_color(f32::INFINITY).to_srgba()),
            (
                f32::NEG_INFINITY,
                reload_flash_color(f32::NEG_INFINITY).to_srgba(),
            ),
        ] {
            assert_eq!(c.alpha, 0.0, "timer={timer}");
            assert!(c.red.is_finite() && c.green.is_finite() && c.blue.is_finite());
        }
        for i in 0..=100u32 {
            let c = reload_flash_color(s * i as f32 / 100.0).to_srgba();
            assert!(
                c.red.is_finite()
                    && c.green.is_finite()
                    && c.blue.is_finite()
                    && c.alpha.is_finite(),
                "i={i}"
            );
            assert!((0.0..=1.0).contains(&c.alpha), "i={i}");
        }
        // Deterministic.
        for timer in [0.0f32, 0.05, 0.09, s] {
            let a = reload_flash_color(timer).to_srgba();
            let b = reload_flash_color(timer).to_srgba();
            assert_eq!(
                (a.red, a.green, a.blue, a.alpha),
                (b.red, b.green, b.blue, b.alpha)
            );
        }
    }

    #[test]
    fn ammo_font_size_pops_on_reload_complete() {
        let base = AMMO_BASE_FONT_PX;
        let amp = AMMO_RELOAD_POP_SCALE_AMP;
        let s = RELOAD_COMPLETE_FLASH_S;
        assert!(base.is_finite() && base > 0.0);
        assert!(amp.is_finite() && amp > 0.0 && amp < 1.0);
        assert!(s.is_finite() && s > 0.0);
        let peak = base * (1.0 + amp);
        assert!((peak - 49.56).abs() < 1e-4, "peak={peak}");
        // Resting size when expired, negative or non-finite.
        assert_eq!(ammo_font_size(0.0), AMMO_BASE_FONT_PX);
        assert_eq!(ammo_font_size(0.0), 42.0);
        assert_eq!(ammo_font_size(-0.1), 42.0);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(ammo_font_size(bad), 42.0, "bad={bad}");
        }
        // Full timer peaks; half timer sits halfway between base and peak.
        assert!((ammo_font_size(s) - 42.0 * 1.18).abs() < 1e-4);
        assert!((ammo_font_size(s) - 49.56).abs() < 1e-4);
        assert!((ammo_font_size(s * 0.5) - 42.0 * 1.09).abs() < 1e-4);
        assert!((ammo_font_size(s * 0.5) - 45.78).abs() < 1e-4);
        // Over-long timers clamp to the peak.
        assert!((ammo_font_size(s * 2.0) - 49.56).abs() < 1e-4);
        // Sweep: finite, bounded, non-decreasing in timer, deterministic.
        let mut prev = 0.0f32;
        for i in 0..=100u32 {
            let timer = s * i as f32 / 100.0;
            let size = ammo_font_size(timer);
            assert!(size.is_finite(), "timer={timer}");
            assert!(
                (42.0 - 1e-5..=49.56 + 1e-5).contains(&size),
                "timer={timer} size={size}"
            );
            assert!(size >= prev, "timer={timer} size={size} prev={prev}");
            assert_eq!(size, ammo_font_size(timer), "timer={timer}");
            prev = size;
        }
    }

    #[test]
    fn ammo_font_size_matches_spawn_base() {
        let base = AMMO_BASE_FONT_PX;
        let s = RELOAD_COMPLETE_FLASH_S;
        assert_eq!(base, 42.0);
        assert_eq!(s, 0.18);
        assert_eq!(ammo_font_size(0.0), base);
        assert!(ammo_font_size(s) > ammo_font_size(s * 0.5));
        assert!(ammo_font_size(s * 0.5) > ammo_font_size(0.0));
        assert!((ammo_font_size(s) - 49.56).abs() < 1e-4);
        // Spawn resting size equals the helper's resting size.
        assert_eq!(ammo_font_size(0.0), base);
        // Deterministic at representative points.
        for timer in [0.0f32, 0.03, 0.09, s] {
            assert_eq!(ammo_font_size(timer), ammo_font_size(timer));
        }
    }

    #[test]
    fn reload_flash_duration_scale_per_weapon_and_bounds() {
        assert!((reload_flash_duration_scale("sniper") - 1.25).abs() < 1e-6);
        assert!((reload_flash_duration_scale("shotgun") - 1.15).abs() < 1e-6);
        assert!((reload_flash_duration_scale("lmg") - 1.1).abs() < 1e-6);
        assert!((reload_flash_duration_scale("smg") - 0.85).abs() < 1e-6);
        assert!((reload_flash_duration_scale("rifle") - 1.0).abs() < 1e-6);
        assert!((reload_flash_duration_scale("") - 1.0).abs() < 1e-6);
        assert!((reload_flash_duration_scale("railgun") - 1.0).abs() < 1e-6);
        let ids = [
            "sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown", "railgun",
        ];
        for id in ids {
            let s = reload_flash_duration_scale(id);
            assert!(s.is_finite() && s > 0.0, "id={id} s={s}");
            assert!((0.8..=1.3).contains(&s), "id={id} s={s}");
            assert_eq!(s, reload_flash_duration_scale(id), "id={id}");
        }
        let sniper = reload_flash_duration_scale("sniper");
        let shotgun = reload_flash_duration_scale("shotgun");
        let lmg = reload_flash_duration_scale("lmg");
        let rifle = reload_flash_duration_scale("rifle");
        let smg = reload_flash_duration_scale("smg");
        assert!(sniper > shotgun);
        assert!(shotgun > lmg);
        assert!(lmg > rifle);
        assert!(rifle > smg);
        for id in ["sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown"] {
            let diff = reload_flash_duration_scale(id) - crosshair_hit_pop_weapon_scale(id);
            assert!(diff.abs() < 1e-6, "id={id} diff={diff}");
        }
    }

    #[test]
    fn reload_flash_duration_for_values_and_bounds() {
        let s = RELOAD_COMPLETE_FLASH_S;
        assert_eq!(reload_flash_duration_for("rifle"), s);
        assert_eq!(reload_flash_duration_for(""), s);
        assert_eq!(reload_flash_duration_for("unknown"), s);
        assert!((reload_flash_duration_for("sniper") - 0.225).abs() < 1e-6);
        assert!((reload_flash_duration_for("shotgun") - 0.207).abs() < 1e-6);
        assert!((reload_flash_duration_for("lmg") - 0.198).abs() < 1e-6);
        assert!((reload_flash_duration_for("smg") - 0.153).abs() < 1e-6);
        let ids = [
            "sniper", "shotgun", "lmg", "rifle", "smg", "", "unknown", "railgun",
        ];
        for id in ids {
            let d = reload_flash_duration_for(id);
            let expected = s * reload_flash_duration_scale(id);
            assert!((d - expected).abs() < 1e-6, "id={id} d={d}");
            assert!(d.is_finite() && d > 0.0, "id={id} d={d}");
            assert!((0.153 - 1e-6..=0.225 + 1e-6).contains(&d), "id={id} d={d}");
            assert_eq!(d, reload_flash_duration_for(id), "id={id}");
        }
    }

    #[test]
    fn reload_flash_alpha_for_and_color_for_parity_and_scaling() {
        let done = RELOAD_BAR_DONE_COLOR.to_srgba();
        let timers = [
            0.0f32,
            -0.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            0.03,
            0.09,
            0.18,
            0.36,
        ];
        // Rifle / empty / unknown ids are bit-identical to the base helpers.
        for id in ["rifle", "", "railgun"] {
            for t in timers {
                assert_eq!(reload_flash_alpha_for(t, id), reload_flash_alpha(t));
                let got = reload_flash_color_for(t, id).to_srgba();
                let base = reload_flash_color(t).to_srgba();
                assert_eq!(got.red, base.red, "id={id} t={t}");
                assert_eq!(got.green, base.green, "id={id} t={t}");
                assert_eq!(got.blue, base.blue, "id={id} t={t}");
                assert_eq!(got.alpha, base.alpha, "id={id} t={t}");
            }
        }
        for id in ["sniper", "shotgun", "lmg", "smg"] {
            let dur = reload_flash_duration_for(id);
            for t in [0.0f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(reload_flash_alpha_for(t, id), 0.0, "id={id} t={t}");
                let c = reload_flash_color_for(t, id).to_srgba();
                assert_eq!(c.alpha, 0.0, "id={id} t={t}");
                assert!((c.red - done.red).abs() < 1e-5, "id={id} t={t}");
                assert!((c.green - done.green).abs() < 1e-5, "id={id} t={t}");
                assert!((c.blue - done.blue).abs() < 1e-5, "id={id} t={t}");
            }
            assert!((reload_flash_alpha_for(dur, id) - 1.0).abs() < 1e-5);
            assert!((reload_flash_alpha_for(dur * 0.5, id) - 0.5).abs() < 1e-5);
            assert!((reload_flash_alpha_for(dur * 2.0, id) - 1.0).abs() < 1e-5);
            for t in [dur * 0.5, dur, dur * 1.25] {
                let a = reload_flash_alpha_for(t, id);
                let c = reload_flash_color_for(t, id).to_srgba();
                assert!((c.red - done.red).abs() < 1e-5, "id={id} t={t}");
                assert!((c.green - done.green).abs() < 1e-5, "id={id} t={t}");
                assert!((c.blue - done.blue).abs() < 1e-5, "id={id} t={t}");
                assert!(
                    (c.alpha - done.alpha * a).abs() < 1e-5,
                    "id={id} t={t} c={} expected={}",
                    c.alpha,
                    done.alpha * a
                );
            }
            // Sweep: finite, in [0, 1], non-decreasing in remaining timer,
            // deterministic.
            let mut prev = 0.0f32;
            for i in 0..=100u32 {
                let t = dur * 1.5 * i as f32 / 100.0;
                let a = reload_flash_alpha_for(t, id);
                assert!(a.is_finite() && (0.0..=1.0).contains(&a), "id={id} t={t}");
                assert!(a >= prev, "id={id} t={t} a={a} prev={prev}");
                assert_eq!(a, reload_flash_alpha_for(t, id), "id={id} t={t}");
                prev = a;
            }
        }
        // At 0.15 s remaining, the shorter SMG window is closest to full and
        // the sniper window is the most faded; rifle matches the base helper.
        let a_sniper = reload_flash_alpha_for(0.15, "sniper");
        let a_lmg = reload_flash_alpha_for(0.15, "lmg");
        let a_rifle = reload_flash_alpha_for(0.15, "rifle");
        let a_smg = reload_flash_alpha_for(0.15, "smg");
        assert!(a_smg > a_rifle && a_rifle > a_lmg && a_lmg > a_sniper);
        assert!((a_smg - 0.15 / 0.153).abs() < 1e-5);
        assert!((a_rifle - reload_flash_alpha(0.15)).abs() < 1e-6);
        // The shorter SMG window saturates at full opacity earlier while the
        // sniper is still partway through its longer fade, and both reach zero
        // at timer 0.0.
        assert!((reload_flash_alpha_for(0.153, "smg") - 1.0).abs() < 1e-5);
        assert!(
            reload_flash_alpha_for(0.16, "smg") - reload_flash_alpha_for(0.16, "sniper") > 0.25
        );
        assert_eq!(reload_flash_alpha_for(0.0, "smg"), 0.0);
        assert_eq!(reload_flash_alpha_for(0.0, "sniper"), 0.0);
    }

    #[test]
    fn ammo_font_size_for_scales_punch_window() {
        let timers = [
            0.0f32,
            -0.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            0.03,
            0.09,
            0.18,
            0.36,
        ];
        // Rifle / empty / unknown ids are bit-identical to the base helper.
        for id in ["rifle", "", "railgun"] {
            for t in timers {
                assert_eq!(
                    ammo_font_size_for(t, id),
                    ammo_font_size(t),
                    "id={id} t={t}"
                );
            }
        }
        for id in ["sniper", "shotgun", "lmg", "smg"] {
            let dur = reload_flash_duration_for(id);
            for t in [0.0f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(ammo_font_size_for(t, id), 42.0, "id={id} t={t}");
            }
            assert!(
                (ammo_font_size_for(dur, id) - 49.56).abs() < 1e-4,
                "id={id}"
            );
            assert!(
                (ammo_font_size_for(dur * 0.5, id) - 45.78).abs() < 1e-4,
                "id={id}"
            );
            assert!(
                (ammo_font_size_for(dur * 2.0, id) - 49.56).abs() < 1e-4,
                "id={id}"
            );
            for t in [0.0f32, 0.02, dur * 0.25, dur * 0.5, dur * 0.75, dur, 0.36] {
                let expected = 42.0 * (1.0 + 0.18 * (t / dur).clamp(0.0, 1.0));
                let got = ammo_font_size_for(t, id);
                assert!(
                    (got - expected).abs() < 1e-5,
                    "id={id} t={t} got={got} expected={expected}"
                );
            }
            // Sweep: finite, bounded, non-decreasing in remaining timer,
            // deterministic.
            let mut prev = 0.0f32;
            for i in 0..=100u32 {
                let t = dur * 1.5 * i as f32 / 100.0;
                let size = ammo_font_size_for(t, id);
                assert!(size.is_finite(), "id={id} t={t}");
                assert!(
                    (42.0 - 1e-5..=49.56 + 1e-4).contains(&size),
                    "id={id} t={t} size={size}"
                );
                assert!(size >= prev, "id={id} t={t} size={size} prev={prev}");
                assert_eq!(size, ammo_font_size_for(t, id), "id={id} t={t}");
                prev = size;
            }
        }
        // SMG rests at 42.0 px once expired; at the SMG's full window it is at
        // peak while the sniper's longer window has only partly decayed.
        assert_eq!(ammo_font_size_for(0.0, "smg"), 42.0);
        assert!((ammo_font_size_for(0.153, "smg") - 49.56).abs() < 1e-4);
        assert!(ammo_font_size_for(0.153, "sniper") > 47.0);
        assert!(ammo_font_size_for(0.15, "smg") > ammo_font_size_for(0.15, "sniper"));
    }

    #[test]
    fn ammo_eased_font_size_settles_quadratically() {
        let base = AMMO_BASE_FONT_PX;
        let amp = AMMO_RELOAD_POP_SCALE_AMP;
        let flash = RELOAD_COMPLETE_FLASH_S;
        assert!((base - 42.0).abs() < 1e-4, "base={base}");
        assert!((amp - 0.18).abs() < 1e-6, "amp={amp}");
        assert!((flash - 0.18).abs() < 1e-6, "flash={flash}");
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", ""];
        let peak = base * (1.0 + amp);
        // Bad timers return the resting size exactly for both eased helpers.
        for id in ids {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.05] {
                assert_eq!(ammo_font_size_for_eased(bad, id), base, "id={id} bad={bad}");
            }
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.05] {
            assert_eq!(ammo_font_size_eased(bad), base, "bad={bad}");
        }
        // Base eased helper: quadratic ease at half/quarter/three-quarter
        // window -> 43.89 / 42.4725 / 46.2525 px, peak 49.56 px, clamps.
        assert!((ammo_font_size_eased(flash * 0.5) - 43.89).abs() < 1e-3);
        assert!((ammo_font_size_eased(flash * 0.25) - 42.4725).abs() < 1e-3);
        assert!((ammo_font_size_eased(flash * 0.75) - 46.2525).abs() < 1e-3);
        assert!((ammo_font_size_eased(flash) - 49.56).abs() < 1e-3);
        assert!((ammo_font_size_eased(flash * 2.0) - 49.56).abs() < 1e-3);
        // Per-weapon helper shares peak/resting size and quadratic samples
        // across the scaled flash window.
        for id in ids {
            let dur = reload_flash_duration_for(id);
            assert!(
                (ammo_font_size_for_eased(dur, id) - peak).abs() < 1e-3,
                "id={id}"
            );
            assert!(
                (ammo_font_size_for_eased(dur * 2.0, id) - peak).abs() < 1e-3,
                "id={id}"
            );
            assert!(
                (ammo_font_size_for_eased(dur * 0.5, id) - base * (1.0 + amp * 0.25)).abs() < 1e-3,
                "id={id}"
            );
            assert!(
                (ammo_font_size_for_eased(dur * 0.25, id) - 42.4725).abs() < 1e-3,
                "id={id}"
            );
            assert!(
                (ammo_font_size_for_eased(dur * 0.75, id) - 46.2525).abs() < 1e-3,
                "id={id}"
            );
        }
        // Duration-scale-1.0 ids delegate exactly to the base eased helper.
        for id in ["rifle", "unknown", "", "railgun"] {
            for t in [0.0f32, 0.03, 0.09, flash, flash * 2.0] {
                assert!(
                    (ammo_font_size_for_eased(t, id) - ammo_font_size_eased(t)).abs() < 1e-6,
                    "id={id} t={t}"
                );
            }
        }
        // Ascending 100-sample sweep per id: finite, non-decreasing, bounded,
        // never above the legacy linear curve, deterministic.
        for id in ids {
            let dur = reload_flash_duration_for(id);
            let mut prev = f32::MIN;
            for i in 0..100u32 {
                let timer = dur * i as f32 / 99.0;
                let v = ammo_font_size_for_eased(timer, id);
                assert!(v.is_finite(), "id={id} timer={timer}");
                assert!(v >= prev - 1e-4, "id={id} timer={timer} v={v} prev={prev}");
                assert!(
                    v >= base - 1e-4 && v <= peak + 1e-3,
                    "id={id} timer={timer} v={v}"
                );
                assert!(
                    v <= ammo_font_size_for(timer, id) + 1e-4,
                    "id={id} timer={timer} v={v}"
                );
                assert_eq!(v.to_bits(), ammo_font_size_for_eased(timer, id).to_bits());
                prev = v;
            }
        }
    }

    #[test]
    fn ammo_eased_matches_legacy_at_ends_and_settles_faster() {
        let base = AMMO_BASE_FONT_PX;
        let flash = RELOAD_COMPLETE_FLASH_S;
        // Base helpers agree at both ends of the flash window.
        for t in [0.0f32, -0.05, flash, flash * 2.0] {
            assert!(
                (ammo_font_size_eased(t) - ammo_font_size(t)).abs() < 1e-4,
                "t={t}"
            );
        }
        let ids = ["sniper", "shotgun", "lmg", "rifle", "smg", ""];
        for id in ids {
            let dur = reload_flash_duration_for(id);
            // Per-weapon helpers agree at both ends of the scaled window.
            for t in [0.0f32, -0.05, dur, dur * 2.0] {
                assert!(
                    (ammo_font_size_for_eased(t, id) - ammo_font_size_for(t, id)).abs() < 1e-4,
                    "id={id} t={t}"
                );
            }
            // Between the ends the eased curve sits strictly inside the legacy
            // linear curve (faster initial settle, zero slope at expiry).
            for t in [dur * 0.25, dur * 0.5, dur * 0.75] {
                let eased = ammo_font_size_for_eased(t, id);
                let legacy = ammo_font_size_for(t, id);
                assert!(
                    eased <= legacy - 1e-3,
                    "id={id} t={t} eased={eased} legacy={legacy}"
                );
                assert!(eased >= base - 1e-4, "id={id} t={t} eased={eased}");
            }
            // Deterministic at repeated calls.
            let t = dur * 0.3;
            assert_eq!(
                ammo_font_size_for_eased(t, id).to_bits(),
                ammo_font_size_for_eased(t, id).to_bits(),
                "id={id}"
            );
        }
        let t = flash * 0.3;
        assert_eq!(
            ammo_font_size_eased(t).to_bits(),
            ammo_font_size_eased(t).to_bits()
        );
    }
}
