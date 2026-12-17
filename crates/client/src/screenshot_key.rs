//! F12 screenshot key: pressing F12 in the running client captures the
//! primary window to a numbered PNG under `./screenshots`:
//! `screenshots/shot_0001.png`, `shot_0002.png`, … (four digits minimum,
//! wider for larger indices).
//!
//! Why the counter scans existing files: numbering must never overwrite an
//! earlier capture, including captures left over from previous runs of the
//! client. At Startup [`init_screenshot_counter`] reads `screenshots/` and
//! feeds every entry name to [`next_index_from_names`], which returns one
//! past the highest `shot_NNNN.png` already on disk (or 1 when the file
//! does not exist yet or holds no matching captures). Each press then
//! increments the in-memory [`ScreenshotCounter`] with `saturating_add`, so
//! a single run allocates fresh numbers without re-reading the directory.
//!
//! Hotkey scope: [`screenshot_hotkey`] runs in `Update` on every screen
//! (main menu, settings, in-game, results) and is completely independent of
//! the `BR_SCREENSHOT` frame-counted capture driver in `main.rs` — it does
//! not require `BR_SCREENSHOT`, does not consume it, and `just_pressed`
//! makes it fire exactly once per physical key press.
//!
//! Capture path: an F12 press spawns `Screenshot::primary_window()` with the
//! same `save_to_disk` observer the `BR_SCREENSHOT` driver uses, so the PNG
//! is written by Bevy's screenshot machinery at the end of the render
//! frame; the `screenshot: <path>` line on stderr is logged at press time.
//!
//! Confirmation toast: a single pre-spawned UI text node ([`ScreenshotToastText`])
//! sits bottom-centre, hidden until a capture is queued. [`screenshot_hotkey`]
//! arms [`ScreenshotToast`] with `Screenshot saved: <file>` for
//! [`SCREENSHOT_TOAST_S`] seconds, and [`update_screenshot_toast`] shows it
//! with a gentle breathing alpha pulse layered over the eased fade envelope
//! (runtime helper [`screenshot_toast_pulse_alpha_breath_eased`]): the raw
//! sine breathing phase at [`SCREENSHOT_TOAST_PULSE_RAD_PER_S`] rad/s is
//! passed through a cubic smoothstep (zero slope at crest and trough, faster
//! shoulders), so the pulse breathes between
//! [`SCREENSHOT_TOAST_PULSE_MIN`] and full opacity, then the toast eases out
//! over the final [`SCREENSHOT_TOAST_FADE_S`] seconds and hides again (no
//! runtime spawn/despawn). The fade envelope follows a cubic smoothstep
//! ([`screenshot_toast_alpha_eased`]) with zero velocity at the start of the
//! fade tail and at expiry, while holding full opacity during the pulse
//! window; the legacy linear [`screenshot_toast_alpha`],
//! [`screenshot_toast_pulse_alpha`] and the raw-sine-phase
//! [`screenshot_toast_pulse_alpha_eased`] helpers stay unchanged for
//! compatibility and tests. The toast text breathes its tint in sync with the
//! same pulse phase via the smoothstep-eased runtime helper
//! [`screenshot_toast_tint_at_eased`], shifting from the base soft success
//! green ([`SCREENSHOT_TOAST_RGB`], trough) toward a paler, brighter crest
//! ([`SCREENSHOT_TOAST_TINT_CREST_RGB`]); [`screenshot_toast_color_at_eased`]
//! composes that tint with the pulse alpha, and non-finite time returns the
//! base tint. The raw-phase [`screenshot_toast_tint_at`] and
//! [`screenshot_toast_color_at`] helpers stay unchanged for compatibility and
//! tests. It also pops its font size at arm time via the pure guarded
//! eased helper [`screenshot_toast_font_size_eased`]: an 18 px base
//! ([`SCREENSHOT_TOAST_BASE_FONT_PX`]) up to 21.96 px (factor 1.22), settling
//! along a quadratic ease-out curve over [`SCREENSHOT_TOAST_POP_S`] (the
//! legacy linear [`screenshot_toast_font_size`] helper is kept for
//! compatibility and tests). Simultaneously it slides up into place via the
//! pure guarded eased helper [`screenshot_toast_slide_px_eased`]: at arm
//! (`timer = SCREENSHOT_TOAST_S`) the toast starts [`SCREENSHOT_TOAST_SLIDE_PX`]
//! (8 px) below its resting position and settles quadratically up to 0 over
//! [`SCREENSHOT_TOAST_POP_S`] (0.24 s), written to the node's
//! `UiTransform.translation` y as `+slide` (positive = downward because screen
//! Y grows downward); non-finite or settled timers return 0 px, bounded
//! `0.0..=SCREENSHOT_TOAST_SLIDE_PX`. The legacy linear
//! [`screenshot_toast_slide_px`] helper is kept for compatibility and tests.
//! During the final fade tail the toast also drifts upward by up to
//! [`SCREENSHOT_TOAST_EXIT_PX`] (6 px) as it fades out via the pure guarded
//! eased helper [`screenshot_toast_exit_px_eased`] (0 while `timer >=
//! SCREENSHOT_TOAST_FADE_S`, cubic-smoothstep eased to 6 px at `timer <= 0`,
//! composed with the arm slide as `slide - exit` so positive Y stays
//! downward; the legacy linear [`screenshot_toast_exit_px`] helper is kept for
//! compatibility and tests). During the final [`SCREENSHOT_TOAST_FADE_S`]
//! seconds the toast's font size also recedes by up to
//! [`SCREENSHOT_TOAST_EXIT_SHRINK_FRAC`] (12%, 18 px -> 15.84 px) via the
//! pure guarded [`screenshot_toast_exit_shrink_scale_eased`] smoothstep
//! multiplier composed with the [`screenshot_toast_font_size_eased`] pop, in
//! sync with the upward exit float and fade (the legacy linear
//! [`screenshot_toast_exit_shrink_scale`] helper is kept for compatibility and
//! tests).
//!
//! Wiring (see `main.rs`): `crate::screenshot_key::install(&mut app);`

use bevy::prelude::*;
use bevy::render::view::window::screenshot::{Screenshot, save_to_disk};

/// Directory (relative to the client's working directory) where F12 captures
/// are written.
pub const SCREENSHOT_DIR: &str = "screenshots";

/// Total lifetime of the bottom-centre "Screenshot saved" toast, in seconds,
/// counted down from the frame F12 is pressed.
pub const SCREENSHOT_TOAST_S: f32 = 1.4;

/// Length of the final fade-out tail of the screenshot toast, in seconds.
/// The toast is fully opaque while its timer is at or above this value and
/// eases smoothly to zero alpha over the last [`SCREENSHOT_TOAST_FADE_S`]
/// seconds through the cubic-smoothstep runtime helper
/// [`screenshot_toast_alpha_eased`] (the legacy linear
/// [`screenshot_toast_alpha`] helper is kept unchanged for compatibility and
/// tests).
pub const SCREENSHOT_TOAST_FADE_S: f32 = 0.4;

/// Trough opacity factor (of the fade envelope) of the screenshot toast
/// breathing pulse: the animated alpha dips to this fraction of the eased fade
/// envelope [`screenshot_toast_alpha_eased`] at the bottom of each breath and
/// returns to the full envelope at the crest, driven at runtime through the
/// smoothstep-eased [`screenshot_toast_pulse_alpha_breath_eased`].
pub const SCREENSHOT_TOAST_PULSE_MIN: f32 = 0.78;

/// Angular rate of the screenshot toast breathing pulse, in radians per
/// second (used by the runtime breath helpers
/// [`screenshot_toast_pulse_alpha_breath_eased`] and
/// [`screenshot_toast_tint_at_eased`] as well as the legacy helpers).
pub const SCREENSHOT_TOAST_PULSE_RAD_PER_S: f32 = 6.0;

/// Base font size (px) of the screenshot confirmation toast; also the
/// resting size after its arm-time pop has decayed.
pub const SCREENSHOT_TOAST_BASE_FONT_PX: f32 = 18.0;

/// Fractional start-size pop applied to [`SCREENSHOT_TOAST_BASE_FONT_PX`]
/// right when the toast arms: peak size is `BASE * (1.0 + AMP)`
/// (21.96 px).
pub const SCREENSHOT_TOAST_POP_SCALE_AMP: f32 = 0.22;

/// Duration (seconds) of the screenshot-toast arm-time font-size pop: the
/// size eases quadratically from the peak back to
/// [`SCREENSHOT_TOAST_BASE_FONT_PX`] over this window via
/// [`screenshot_toast_font_size_eased`] and rests there for the remainder of
/// the toast.
pub const SCREENSHOT_TOAST_POP_S: f32 = 0.24;

/// Vertical settle-slide distance (HUD px) of the screenshot toast: right
/// when it arms the text sits this far below its resting position and eases
/// quadratically up to rest over [`SCREENSHOT_TOAST_POP_S`] via
/// [`screenshot_toast_slide_px_eased`], in sync with the arm-time font-size
/// pop.
pub const SCREENSHOT_TOAST_SLIDE_PX: f32 = 8.0;

/// Upward exit-float distance (HUD px) of the screenshot toast during its
/// final fade-out tail: as the toast fades over [`SCREENSHOT_TOAST_FADE_S`]
/// it also drifts up by this many pixels from rest via the cubic-smoothstep
/// eased [`screenshot_toast_exit_px_eased`] runtime helper (the legacy linear
/// [`screenshot_toast_exit_px`] helper is kept unchanged for compatibility
/// and tests), so it lifts away as it vanishes.
pub const SCREENSHOT_TOAST_EXIT_PX: f32 = 6.0;

/// Fractional font-size recede of the screenshot toast during its final
/// fade-out tail: as the toast fades over [`SCREENSHOT_TOAST_FADE_S`] its
/// font size also shrinks by up to this fraction (12%, 18 px -> 15.84 px)
/// via the cubic-smoothstep eased [`screenshot_toast_exit_shrink_scale_eased`]
/// runtime helper (the legacy linear [`screenshot_toast_exit_shrink_scale`]
/// helper is kept unchanged for compatibility and tests), so it recedes
/// softly as it lifts away.
pub const SCREENSHOT_TOAST_EXIT_SHRINK_FRAC: f32 = 0.12;

/// sRGB tint of the screenshot confirmation toast: a soft success green with
/// green dominant and red/blue kept high so it reads clearly on dark scenes
/// and never looks like plain white. The trough/base endpoint of the toast's
/// tint breath (driven at runtime by [`screenshot_toast_tint_at_eased`]; the
/// legacy raw-phase [`screenshot_toast_tint_at`] shares the same endpoints).
/// Composed with the pulse alpha by [`screenshot_toast_color`].
pub const SCREENSHOT_TOAST_RGB: [f32; 3] = [0.72, 1.0, 0.82];

/// sRGB tint of the screenshot confirmation toast at the crest of its
/// breathing pulse: a paler, brighter sunlit green so the pulse crest also
/// reads as a soft glow. Interpolated from [`SCREENSHOT_TOAST_RGB`] (trough)
/// by the eased runtime [`screenshot_toast_tint_at_eased`] and the legacy
/// raw-phase [`screenshot_toast_tint_at`].
pub const SCREENSHOT_TOAST_TINT_CREST_RGB: [f32; 3] = [0.88, 1.0, 0.9];

/// Text shown in the screenshot toast for a capture file name, e.g.
/// `shot_0001.png` -> `Screenshot saved: shot_0001.png`.
pub fn screenshot_toast_line(file_name: &str) -> String {
    format!("Screenshot saved: {file_name}")
}

/// Opacity of the screenshot toast for the remaining `timer` seconds (as a
/// value in `[0.0, 1.0]`). Non-finite or non-positive timers yield `0.0`.
/// While `timer` is at or above [`SCREENSHOT_TOAST_FADE_S`] the toast is fully
/// opaque; below that it fades linearly to zero at `timer == 0.0`. Legacy
/// linear fade curve kept unchanged for compatibility and tests; runtime uses
/// the cubic-smoothstep eased [`screenshot_toast_alpha_eased`].
#[allow(dead_code)] // legacy linear screenshot-toast fade curve kept for compatibility and tests; runtime uses screenshot_toast_alpha_eased
pub fn screenshot_toast_alpha(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    (timer / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0)
}

/// Eased opacity of the screenshot toast for the remaining `timer` seconds
/// (as a value in `[0.0, 1.0]`): non-finite or non-positive timers yield
/// `0.0`; otherwise `f = (timer / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0)`
/// and the cubic smoothstep `s = f * f * (3.0 - 2.0 * f)` is returned. Holds
/// full opacity while `timer >= SCREENSHOT_TOAST_FADE_S` (0.4 s), eases in and
/// out of the fade tail with zero velocity at the start of the tail and at
/// expiry, and matches the legacy linear [`screenshot_toast_alpha`] at the
/// hold, the expiry and the midpoint (`timer = 0.2` -> 0.5). Stays brighter
/// early in the fade (`timer = 0.3` -> 0.84375 vs linear 0.75) and dims
/// gently near expiry (`timer = 0.1` -> 0.15625 vs linear 0.25). Bounded
/// `0.0..=1.0`, non-decreasing as `timer` grows, finite, deterministic. Pure.
pub fn screenshot_toast_alpha_eased(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    let f = (timer / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0);
    f * f * (3.0 - 2.0 * f)
}

/// Animated alpha for the screenshot confirmation toast: the fade
/// envelope [`screenshot_toast_alpha`]`(timer)` multiplied by a breathing
/// factor in [`SCREENSHOT_TOAST_PULSE_MIN`, 1.0] driven by
/// `s = 0.5 + 0.5 * sin(t * SCREENSHOT_TOAST_PULSE_RAD_PER_S)` (non-finite `t`
/// uses `0.0` -> midpoint factor). Returns `0.0` when the envelope is zero
/// (hidden/expired/invalid), so it always respects the fade tail and is
/// bounded `0.0..=1.0`. Finite and deterministic. Pure. Legacy linear fade
/// curve kept unchanged for compatibility and tests; runtime uses the eased
/// [`screenshot_toast_pulse_alpha_eased`].
#[allow(dead_code)] // legacy linear screenshot-toast pulse fade curve kept for compatibility and tests; runtime uses screenshot_toast_pulse_alpha_eased
pub fn screenshot_toast_pulse_alpha(timer: f32, t: f32) -> f32 {
    let base = screenshot_toast_alpha(timer);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * SCREENSHOT_TOAST_PULSE_RAD_PER_S).sin();
    base * (SCREENSHOT_TOAST_PULSE_MIN + (1.0 - SCREENSHOT_TOAST_PULSE_MIN) * s)
}

/// Eased animated alpha for the screenshot confirmation toast: the
/// cubic-smoothstep fade envelope [`screenshot_toast_alpha_eased`]`(timer)`
/// multiplied by a breathing factor in [`SCREENSHOT_TOAST_PULSE_MIN`, 1.0]
/// driven by `s = 0.5 + 0.5 * sin(t * SCREENSHOT_TOAST_PULSE_RAD_PER_S)`
/// (non-finite `t` uses `0.0` -> midpoint factor). Returns `0.0` when the
/// envelope is zero (hidden/expired/invalid), so it always respects the eased
/// fade tail and is bounded `0.0..=1.0` (and within
/// `[base * SCREENSHOT_TOAST_PULSE_MIN, base]` where `base` is the eased
/// envelope). Periodic in `t` with
/// `TAU / SCREENSHOT_TOAST_PULSE_RAD_PER_S`, finite and deterministic. Pure.
/// Kept unchanged for compatibility and tests: the runtime now uses the
/// smoothstep-eased breathing phase
/// [`screenshot_toast_pulse_alpha_breath_eased`], and the legacy linear
/// [`screenshot_toast_pulse_alpha`] also stays unchanged.
#[allow(dead_code)] // legacy raw sine-phase screenshot-toast helper kept for compatibility and tests
pub fn screenshot_toast_pulse_alpha_eased(timer: f32, t: f32) -> f32 {
    let base = screenshot_toast_alpha_eased(timer);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * SCREENSHOT_TOAST_PULSE_RAD_PER_S).sin();
    base * (SCREENSHOT_TOAST_PULSE_MIN + (1.0 - SCREENSHOT_TOAST_PULSE_MIN) * s)
}

/// sRGB colour of the screenshot confirmation toast at time `t` seconds: a
/// sine tint breath in sync with [`screenshot_toast_pulse_alpha`] via
/// `s = 0.5 + 0.5 * sin(t * SCREENSHOT_TOAST_PULSE_RAD_PER_S)` (same phase,
/// so the alpha crest and the brightest tint coincide), interpolating each
/// channel from [`SCREENSHOT_TOAST_RGB`] (s = 0, trough) to
/// [`SCREENSHOT_TOAST_TINT_CREST_RGB`] (s = 1, crest). Non-finite `t` returns
/// the base [`SCREENSHOT_TOAST_RGB`] tint. Always finite, every channel
/// bounded between base and crest, periodic with
/// `TAU / SCREENSHOT_TOAST_PULSE_RAD_PER_S`, deterministic. Pure. Kept
/// unchanged for compatibility and tests; runtime uses the smoothstep-eased
/// [`screenshot_toast_tint_at_eased`].
#[allow(dead_code)] // legacy raw sine-phase screenshot-toast helper kept for compatibility and tests
pub fn screenshot_toast_tint_at(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return SCREENSHOT_TOAST_RGB;
    }
    let s = 0.5 + 0.5 * (t * SCREENSHOT_TOAST_PULSE_RAD_PER_S).sin();
    [
        SCREENSHOT_TOAST_RGB[0]
            + (SCREENSHOT_TOAST_TINT_CREST_RGB[0] - SCREENSHOT_TOAST_RGB[0]) * s,
        SCREENSHOT_TOAST_RGB[1]
            + (SCREENSHOT_TOAST_TINT_CREST_RGB[1] - SCREENSHOT_TOAST_RGB[1]) * s,
        SCREENSHOT_TOAST_RGB[2]
            + (SCREENSHOT_TOAST_TINT_CREST_RGB[2] - SCREENSHOT_TOAST_RGB[2]) * s,
    ]
}

/// Font size (px) for the screenshot confirmation toast at remaining
/// `timer` seconds: non-positive or non-finite timers return
/// [`SCREENSHOT_TOAST_BASE_FONT_PX`] (18 px). Otherwise the toast age is
/// `elapsed = (SCREENSHOT_TOAST_S - timer).max(0.0)` and
/// `t = (1.0 - elapsed / SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0)`, returning
/// `SCREENSHOT_TOAST_BASE_FONT_PX * (1.0 + SCREENSHOT_TOAST_POP_SCALE_AMP * t)`
/// Peak is ~21.96 px right when the toast arms (timer == SCREENSHOT_TOAST_S),
/// decaying linearly to 18 px over [`SCREENSHOT_TOAST_POP_S`] and resting
/// there afterwards. Bounded `18.0..=21.96`, finite and deterministic.
/// Pure.
#[allow(dead_code)] // legacy linear screenshot-toast curve kept for compatibility and tests; runtime uses screenshot_toast_font_size_eased directly
pub fn screenshot_toast_font_size(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return SCREENSHOT_TOAST_BASE_FONT_PX;
    }
    let elapsed = (SCREENSHOT_TOAST_S - timer).max(0.0);
    let t = (1.0 - elapsed / SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0);
    SCREENSHOT_TOAST_BASE_FONT_PX * (1.0 + SCREENSHOT_TOAST_POP_SCALE_AMP * t)
}

/// Eased font size (px) for the screenshot confirmation toast at remaining
/// `timer` seconds: same guards, elapsed and `t` as
/// [`screenshot_toast_font_size`], but the pop follows a quadratic ease-out
/// `s = t * t`, returning `SCREENSHOT_TOAST_BASE_FONT_PX * (1.0 +
/// SCREENSHOT_TOAST_POP_SCALE_AMP * s)`. Non-positive or non-finite timers
/// return [`SCREENSHOT_TOAST_BASE_FONT_PX`] (18 px), and timers at or above
/// [`SCREENSHOT_TOAST_S`] clamp to the arm peak (~21.96 px). Matches the
/// legacy linear helper at the endpoints (`timer == SCREENSHOT_TOAST_S` and
/// settled timers), stays strictly smaller inside the pop window, snaps down
/// faster right after arming and has zero slope at the end of
/// [`SCREENSHOT_TOAST_POP_S`]. Bounded `18.0..=21.96`, non-increasing as
/// elapsed grows, finite, deterministic. Pure.
pub fn screenshot_toast_font_size_eased(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return SCREENSHOT_TOAST_BASE_FONT_PX;
    }
    let elapsed = (SCREENSHOT_TOAST_S - timer).max(0.0);
    let t = (1.0 - elapsed / SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    SCREENSHOT_TOAST_BASE_FONT_PX * (1.0 + SCREENSHOT_TOAST_POP_SCALE_AMP * s)
}

/// Vertical settle-slide offset (HUD px, positive = downward / below rest)
/// of the screenshot toast at remaining `timer` seconds: non-finite timers
/// return 0.0 (settled); otherwise `elapsed = (SCREENSHOT_TOAST_S -
/// timer).max(0.0)` and `t = (elapsed / SCREENSHOT_TOAST_POP_S).clamp(0.0,
/// 1.0)`, returning `SCREENSHOT_TOAST_SLIDE_PX * (1.0 - t)`. At arm
/// (`timer = SCREENSHOT_TOAST_S`) the toast starts `SCREENSHOT_TOAST_SLIDE_PX`
/// (8 px) below rest and slides linearly up to 0 by the end of
/// [`SCREENSHOT_TOAST_POP_S`] (timer `SCREENSHOT_TOAST_S -
/// SCREENSHOT_TOAST_POP_S` = 1.16 s); timers longer than the total clamp at
/// the full 8 px offset (already-armed frames) and settled/negative timers
/// return 0.0. Always finite, bounded `0.0..=SCREENSHOT_TOAST_SLIDE_PX`,
/// non-decreasing as `timer` grows toward arm time, deterministic. Pure.
#[allow(dead_code)] // legacy linear screenshot-toast curve kept for compatibility and tests; runtime uses screenshot_toast_slide_px_eased directly
pub fn screenshot_toast_slide_px(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let elapsed = (SCREENSHOT_TOAST_S - timer).max(0.0);
    let t = (elapsed / SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0);
    SCREENSHOT_TOAST_SLIDE_PX * (1.0 - t)
}

/// Eased vertical settle-slide offset (HUD px, positive = downward / below
/// rest) of the screenshot toast at remaining `timer` seconds: same guards,
/// elapsed and `t` as [`screenshot_toast_slide_px`], but the settle follows a
/// quadratic ease-out with `rest = 1.0 - t`, returning
/// `SCREENSHOT_TOAST_SLIDE_PX * rest * rest`. Non-finite timers return 0.0, timers at or above
/// [`SCREENSHOT_TOAST_S`] clamp to the full [`SCREENSHOT_TOAST_SLIDE_PX`]
/// (8 px) offset at arm, and timers at or below `SCREENSHOT_TOAST_S -
/// SCREENSHOT_TOAST_POP_S` (1.16 s) return 0.0. Matches the legacy linear
/// helper at the endpoints, stays strictly smaller inside the pop window,
/// settles faster right after arming and has zero slope at the end of the pop
/// window. Always finite, bounded `0.0..=SCREENSHOT_TOAST_SLIDE_PX`,
/// non-decreasing as `timer` grows toward arm time, deterministic. Pure.
pub fn screenshot_toast_slide_px_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let elapsed = (SCREENSHOT_TOAST_S - timer).max(0.0);
    let t = (elapsed / SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    SCREENSHOT_TOAST_SLIDE_PX * rest * rest
}

/// Upward exit-float offset (HUD px, positive = upward drift, applied by
/// subtracting from `UiTransform.translation` y because negative Y is upward
/// on screen) of the screenshot toast during its fade-out tail at remaining
/// `timer` seconds: non-finite `timer` returns 0.0 (no drift); otherwise
/// `remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S)` and returns
/// `SCREENSHOT_TOAST_EXIT_PX * (1.0 - remaining / SCREENSHOT_TOAST_FADE_S)`,
/// so the toast holds its resting height while `timer >=
/// SCREENSHOT_TOAST_FADE_S` and drifts linearly upward from 0 to
/// `SCREENSHOT_TOAST_EXIT_PX` (6 px) as the timer runs from the start of the
/// fade tail down to 0 (clamping at 6 px for negative timers). Always
/// finite, bounded `0.0..=SCREENSHOT_TOAST_EXIT_PX`, non-increasing as
/// `timer` grows, deterministic. Pure. Legacy linear curve kept unchanged for
/// compatibility and tests; runtime uses
/// [`screenshot_toast_exit_px_eased`].
#[allow(dead_code)] // legacy linear screenshot-toast exit curve kept for compatibility and tests; runtime uses screenshot_toast_exit_px_eased
pub fn screenshot_toast_exit_px(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S);
    SCREENSHOT_TOAST_EXIT_PX * (1.0 - remaining / SCREENSHOT_TOAST_FADE_S)
}

/// Eased upward exit-float offset (HUD px, positive = upward drift, applied by
/// subtracting from `UiTransform.translation` y because negative Y is upward
/// on screen) of the screenshot toast during its fade-out tail at remaining
/// `timer` seconds: non-finite `timer` returns 0.0 (no drift); otherwise
/// `remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S)`,
/// `f = (1.0 - remaining / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0)`, and the
/// cubic smoothstep `s = f * f * (3.0 - 2.0 * f)`, returning
/// `SCREENSHOT_TOAST_EXIT_PX * s`. Holds the resting height while `timer >=
/// SCREENSHOT_TOAST_FADE_S` (0.0 px), eases in and out of the tail with zero
/// velocity at its start and near expiry, and reaches
/// `SCREENSHOT_TOAST_EXIT_PX` (6 px) at `timer <= 0`. Matches the legacy
/// linear [`screenshot_toast_exit_px`] at the hold, expiry and midpoint
/// (`timer = SCREENSHOT_TOAST_FADE_S * 0.5` -> 3 px), trails linear in the
/// first half of the tail and leads it in the second. Always finite, bounded
/// `0.0..=SCREENSHOT_TOAST_EXIT_PX`, non-increasing as `timer` grows,
/// deterministic. Pure.
pub fn screenshot_toast_exit_px_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S);
    let f = (1.0 - remaining / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0);
    let s = f * f * (3.0 - 2.0 * f);
    SCREENSHOT_TOAST_EXIT_PX * s
}

/// Font-size recede multiplier of the screenshot toast during its fade-out
/// tail at remaining `timer` seconds: non-finite `timer` returns 1.0 (no
/// shrink); otherwise `remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S)`
/// and returns `1.0 - SCREENSHOT_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining /
/// SCREENSHOT_TOAST_FADE_S)`, so the toast keeps full size while `timer >=
/// SCREENSHOT_TOAST_FADE_S` and recedes linearly to `1.0 -
/// SCREENSHOT_TOAST_EXIT_SHRINK_FRAC` (0.88) as the timer runs from the
/// start of the fade tail down to 0 (clamping at 0.88 for negative timers).
/// Multiplied with the unchanged [`screenshot_toast_font_size_eased`]`(timer)`
/// pop when driving the pooled node's `FontSize`. Always finite, bounded
/// `[1.0 - SCREENSHOT_TOAST_EXIT_SHRINK_FRAC, 1.0]` (0.88..=1.0), positive,
/// non-decreasing as `timer` grows, deterministic. Pure. Legacy linear curve
/// kept unchanged for compatibility and tests; runtime uses
/// [`screenshot_toast_exit_shrink_scale_eased`].
#[allow(dead_code)] // legacy linear screenshot-toast exit curve kept for compatibility and tests; runtime uses screenshot_toast_exit_shrink_scale_eased
pub fn screenshot_toast_exit_shrink_scale(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S);
    1.0 - SCREENSHOT_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining / SCREENSHOT_TOAST_FADE_S)
}

/// Eased font-size recede multiplier of the screenshot toast during its
/// fade-out tail at remaining `timer` seconds: non-finite `timer` returns 1.0
/// (no shrink); otherwise `remaining = timer.clamp(0.0,
/// SCREENSHOT_TOAST_FADE_S)`, `f = (1.0 - remaining /
/// SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0)`, and the cubic smoothstep
/// `s = f * f * (3.0 - 2.0 * f)`, returning `1.0 -
/// SCREENSHOT_TOAST_EXIT_SHRINK_FRAC * s`. Holds full size while `timer >=
/// SCREENSHOT_TOAST_FADE_S` (1.0), eases in and out of the recede with zero
/// velocity at the tail start and near expiry, and reaches `1.0 -
/// SCREENSHOT_TOAST_EXIT_SHRINK_FRAC` (0.88) at `timer <= 0`. Matches the
/// legacy linear [`screenshot_toast_exit_shrink_scale`] at the hold, expiry
/// and midpoint (`timer = SCREENSHOT_TOAST_FADE_S * 0.5` -> 0.94), trails
/// linear in the first half of the tail and leads it in the second.
/// Multiplied with the unchanged [`screenshot_toast_font_size_eased`]`(timer)`
/// pop when driving the pooled node's `FontSize`. Always finite, bounded
/// `[1.0 - SCREENSHOT_TOAST_EXIT_SHRINK_FRAC, 1.0]` (0.88..=1.0), positive,
/// non-decreasing as `timer` grows, deterministic. Pure.
pub fn screenshot_toast_exit_shrink_scale_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S);
    let f = (1.0 - remaining / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0);
    let s = f * f * (3.0 - 2.0 * f);
    1.0 - SCREENSHOT_TOAST_EXIT_SHRINK_FRAC * s
}

/// Colour of the screenshot confirmation toast at opacity `alpha`: the
/// success-green [`SCREENSHOT_TOAST_RGB`] at guarded alpha. Non-finite or
/// negative alpha -> 0.0, finite alpha clamps to `0.0..=1.0`, so the colour
/// is always finite and never opaque above 1.0. Pure.
pub fn screenshot_toast_color(alpha: f32) -> Color {
    let a = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        0.0
    };
    Color::srgba(
        SCREENSHOT_TOAST_RGB[0],
        SCREENSHOT_TOAST_RGB[1],
        SCREENSHOT_TOAST_RGB[2],
        a,
    )
}

/// Colour of the screenshot confirmation toast at opacity `alpha` and time
/// `t` seconds: [`screenshot_toast_tint_at`]`(t)` RGB composed with the
/// guarded alpha of [`screenshot_toast_color`]`(alpha)` (non-finite or
/// negative alpha -> 0.0, finite alpha clamps to `0.0..=1.0`). Delegates the
/// alpha guard to [`screenshot_toast_color`] so the result is always finite
/// and never opaque above 1.0. Pure. Kept unchanged for compatibility and
/// tests; runtime uses the smoothstep-eased
/// [`screenshot_toast_color_at_eased`].
#[allow(dead_code)] // legacy raw sine-phase screenshot-toast helper kept for compatibility and tests
pub fn screenshot_toast_color_at(alpha: f32, t: f32) -> Color {
    let base = screenshot_toast_color(alpha).to_srgba();
    let tint = screenshot_toast_tint_at(t);
    Color::srgba(tint[0], tint[1], tint[2], base.alpha)
}

/// Smoothstep-eased breathing alpha for the screenshot confirmation toast:
/// the cubic-smoothstep fade envelope [`screenshot_toast_alpha_eased`]`(timer)`
/// multiplied by a breathing factor in [`SCREENSHOT_TOAST_PULSE_MIN`, 1.0].
/// The raw sine phase `w = (0.5 + 0.5 * sin(tt *
/// SCREENSHOT_TOAST_PULSE_RAD_PER_S)).clamp(0.0, 1.0)` (with non-finite `t`
/// using `tt = 0.0`) is passed through the cubic smoothstep
/// `e = w * w * (3.0 - 2.0 * w)`, giving zero slope at crest and trough and
/// faster shoulders, and the result is `base * (MIN + (1.0 - MIN) * e)`.
/// Returns `0.0` exactly
/// when the envelope is zero (hidden/expired/invalid), so it always respects
/// the eased fade tail and is bounded `0.0..=1.0` and within
/// `[base * SCREENSHOT_TOAST_PULSE_MIN, base]`. Matches the legacy raw-phase
/// [`screenshot_toast_pulse_alpha_eased`] at crest, trough, crossings and
/// non-finite `t` (where `w = 0.5` and `e = 0.5` -> midpoint factor), is
/// periodic in `t` with `TAU / SCREENSHOT_TOAST_PULSE_RAD_PER_S`, finite and
/// deterministic. Pure. Used by [`update_screenshot_toast`]; the legacy
/// linear [`screenshot_toast_pulse_alpha`] and raw-phase
/// [`screenshot_toast_pulse_alpha_eased`] stay unchanged for compatibility
/// and tests.
pub fn screenshot_toast_pulse_alpha_breath_eased(timer: f32, t: f32) -> f32 {
    let base = screenshot_toast_alpha_eased(timer);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let w = (0.5 + 0.5 * (tt * SCREENSHOT_TOAST_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    base * (SCREENSHOT_TOAST_PULSE_MIN + (1.0 - SCREENSHOT_TOAST_PULSE_MIN) * e)
}

/// Smoothstep-eased sRGB tint breath of the screenshot confirmation toast at
/// time `t` seconds: same phase as
/// [`screenshot_toast_pulse_alpha_breath_eased`], with the raw sine phase
/// `w = (0.5 + 0.5 * sin(t * SCREENSHOT_TOAST_PULSE_RAD_PER_S)).clamp(0.0,
/// 1.0)` passed through the cubic smoothstep `e = w * w * (3.0 - 2.0 * w)`
/// (zero slope at crest and trough, faster shoulders). Interpolates each
/// channel from [`SCREENSHOT_TOAST_RGB`] (trough) toward
/// [`SCREENSHOT_TOAST_TINT_CREST_RGB`] (crest) by `e`, so the alpha crest and
/// the brightest tint coincide. Non-finite `t` returns the base
/// [`SCREENSHOT_TOAST_RGB`] tint exactly. Matches the legacy raw-phase
/// [`screenshot_toast_tint_at`] at crest, trough, crossings and `t = 0`
/// (midpoint); always finite, every channel bounded between base and crest,
/// periodic with `TAU / SCREENSHOT_TOAST_PULSE_RAD_PER_S`, deterministic.
/// Pure. Used by [`update_screenshot_toast`] and
/// [`screenshot_toast_color_at_eased`]; the legacy raw-phase
/// [`screenshot_toast_tint_at`] stays unchanged for compatibility and tests.
pub fn screenshot_toast_tint_at_eased(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return SCREENSHOT_TOAST_RGB;
    }
    let w = (0.5 + 0.5 * (t * SCREENSHOT_TOAST_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = w * w * (3.0 - 2.0 * w);
    [
        SCREENSHOT_TOAST_RGB[0]
            + (SCREENSHOT_TOAST_TINT_CREST_RGB[0] - SCREENSHOT_TOAST_RGB[0]) * e,
        SCREENSHOT_TOAST_RGB[1]
            + (SCREENSHOT_TOAST_TINT_CREST_RGB[1] - SCREENSHOT_TOAST_RGB[1]) * e,
        SCREENSHOT_TOAST_RGB[2]
            + (SCREENSHOT_TOAST_TINT_CREST_RGB[2] - SCREENSHOT_TOAST_RGB[2]) * e,
    ]
}

/// Smoothstep-eased colour of the screenshot confirmation toast at opacity
/// `alpha` and time `t` seconds: [`screenshot_toast_tint_at_eased`]`(t)` RGB
/// composed with the same guarded alpha as [`screenshot_toast_color_at`] /
/// [`screenshot_toast_color`] (non-finite or negative alpha -> 0.0, finite
/// alpha clamps to `0.0..=1.0`). Non-finite `t` yields the base
/// [`SCREENSHOT_TOAST_RGB`] tint with the same alpha handling. Always finite
/// and bounded `0.0..=1.0` per channel, deterministic. Pure. Used by
/// [`update_screenshot_toast`] together with
/// [`screenshot_toast_pulse_alpha_breath_eased`]; the legacy raw-phase
/// [`screenshot_toast_color_at`] stays unchanged for compatibility and tests.
pub fn screenshot_toast_color_at_eased(alpha: f32, t: f32) -> Color {
    let base = screenshot_toast_color(alpha).to_srgba();
    let tint = screenshot_toast_tint_at_eased(t);
    Color::srgba(tint[0], tint[1], tint[2], base.alpha)
}

/// State of the bottom-centre screenshot confirmation toast. `timer` is the
/// remaining lifetime in seconds (0 means hidden); `text` is the line to show
/// when visible.
#[derive(Resource, Default)]
pub struct ScreenshotToast {
    pub timer: f32,
    pub text: String,
}

/// Marker for the single pooled UI text node that renders [`ScreenshotToast`].
#[derive(Component)]
struct ScreenshotToastText;

/// Next index to allocate for F12 captures. Starts at 1; the Startup scan
/// bumps it past any `shot_NNNN.png` already under [`SCREENSHOT_DIR`].
#[derive(Resource, Default)]
pub struct ScreenshotCounter {
    pub next: u32,
}

/// File name for screenshot number `index`: `shot_NNNN.png` with at least
/// four zero-padded digits (e.g. `1` -> `shot_0001.png`, `12345` ->
/// `shot_12345.png`).
pub fn screenshot_file_name(index: u32) -> String {
    format!("shot_{index:04}.png")
}

/// Parse `index` out of a directory entry name of the exact shape
/// `shot_` + one or more ASCII digits + `.png` (no other characters, no
/// extension variants). Returns `None` for anything else, including names
/// whose digit run overflows `u32`.
fn parse_screenshot_index(name: &str) -> Option<u32> {
    let digits = name.strip_prefix("shot_")?.strip_suffix(".png")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u32>().ok()
}

/// Given the entry names found in [`SCREENSHOT_DIR`], return the next free
/// screenshot index: one past the largest index among names matching
/// `shot_<digits>.png`, or 1 when none match. Unrelated files (other
/// extensions, `.DS_Store`, non-numeric `shot_x.png`, …) are ignored.
/// Saturates at `u32::MAX` instead of overflowing.
pub fn next_index_from_names(names: &[String]) -> u32 {
    names
        .iter()
        .filter_map(|name| parse_screenshot_index(name))
        .max()
        .map_or(1, |max| max.saturating_add(1))
}

/// Startup: seed [`ScreenshotCounter`] from the files already in
/// [`SCREENSHOT_DIR`]. A missing or unreadable directory yields an empty
/// name list, so the counter starts at 1.
fn init_screenshot_counter(mut counter: ResMut<ScreenshotCounter>) {
    let names: Vec<String> = std::fs::read_dir(SCREENSHOT_DIR)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    counter.next = next_index_from_names(&names);
}

/// Startup: spawn the single pooled, initially hidden bottom-centre toast
/// text node. It is reused for every capture (no runtime spawn/despawn).
fn spawn_screenshot_toast(mut commands: Commands) {
    commands.spawn((
        Name::new("ScreenshotToast"),
        ScreenshotToastText,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(SCREENSHOT_TOAST_BASE_FONT_PX),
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
            bottom: Val::Px(72.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Visibility::Hidden,
    ));
}

/// Update: on F12, allocate the next numbered file under [`SCREENSHOT_DIR`]
/// and queue a primary-window capture to it. Runs on every screen and only
/// on the press edge (`just_pressed`), so holding F12 takes one shot. Also
/// arms the confirmation toast with the new file name.
fn screenshot_hotkey(
    keys: Res<ButtonInput<KeyCode>>,
    mut counter: ResMut<ScreenshotCounter>,
    mut toast: ResMut<ScreenshotToast>,
    mut commands: Commands,
) {
    if !keys.just_pressed(KeyCode::F12) {
        return;
    }
    let dir = std::path::Path::new(SCREENSHOT_DIR);
    let _ = std::fs::create_dir_all(dir);
    let name = screenshot_file_name(counter.next);
    counter.next = counter.next.saturating_add(1);
    let toast_line = screenshot_toast_line(&name);
    let path = dir.join(name);
    eprintln!("screenshot: {}", path.display());
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path.to_string_lossy().into_owned()));
    toast.text = toast_line;
    toast.timer = SCREENSHOT_TOAST_S;
}

/// Update: count down the toast timer, show the pooled text node with the
/// armed line while visible, and drive its soft success-green tint and
/// smoothstep-eased synced tint breath ([`screenshot_toast_color_at_eased`],
/// [`screenshot_toast_tint_at_eased`]) with the smoothstep-eased breathing
/// pulse alpha ([`screenshot_toast_pulse_alpha_breath_eased`]) over the
/// cubic-smoothstep eased fade envelope
/// ([`screenshot_toast_alpha_eased`]) during the final
/// [`SCREENSHOT_TOAST_FADE_S`] seconds; both breath helpers pass the raw sine
/// phase through a cubic smoothstep so the pulse and tint have zero slope at
/// crest and trough and faster shoulders (the legacy linear
/// [`screenshot_toast_alpha`], [`screenshot_toast_pulse_alpha`] and raw-phase
/// [`screenshot_toast_pulse_alpha_eased`], [`screenshot_toast_tint_at`],
/// [`screenshot_toast_color_at`] helpers stay unchanged for compatibility and
/// tests). Also drives the arm-time
/// font-size pop
/// ([`screenshot_toast_font_size_eased`]): 18 px up to ~22 px, settling along
/// a quadratic ease-out over [`SCREENSHOT_TOAST_POP_S`]. Drives the synced
/// vertical settle slide ([`screenshot_toast_slide_px_eased`]) through
/// `UiTransform.translation` y over the same pop window, starting 8 px below
/// rest at arm and easing quadratically up to 0, then floats it gently upward
/// during the final fade tail via the cubic-smoothstep eased
/// [`screenshot_toast_exit_px_eased`] by up to 6 px as it fades out, with a
/// synced fade-tail font recede via the smoothstep
/// [`screenshot_toast_exit_shrink_scale_eased`] by up to 12% (the legacy
/// linear [`screenshot_toast_exit_px`] and
/// [`screenshot_toast_exit_shrink_scale`] helpers stay unchanged for
/// compatibility and tests). Hidden whenever the fade envelope is zero.
fn update_screenshot_toast(
    time: Res<Time>,
    mut toast: ResMut<ScreenshotToast>,
    mut nodes: Query<
        (
            &mut Text,
            &mut Visibility,
            &mut TextColor,
            &mut TextFont,
            &mut UiTransform,
        ),
        With<ScreenshotToastText>,
    >,
) {
    let dt = time.delta_secs();
    if dt.is_finite() && dt > 0.0 {
        toast.timer = (toast.timer - dt).max(0.0);
    }
    if !toast.timer.is_finite() {
        toast.timer = 0.0;
    }
    let t = time.elapsed_secs();
    let alpha = screenshot_toast_pulse_alpha_breath_eased(toast.timer, t);
    if alpha <= 0.0 {
        for (_, mut vis, _, _, _) in &mut nodes {
            *vis = Visibility::Hidden;
        }
        return;
    }
    let next_size = FontSize::Px(
        screenshot_toast_font_size_eased(toast.timer)
            * screenshot_toast_exit_shrink_scale_eased(toast.timer),
    );
    let slide = screenshot_toast_slide_px_eased(toast.timer);
    let exit = screenshot_toast_exit_px_eased(toast.timer);
    for (mut text, mut vis, mut color, mut font, mut tr) in &mut nodes {
        if **text != toast.text {
            **text = toast.text.clone();
        }
        color.0 = screenshot_toast_color_at_eased(alpha, t);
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

/// Wire the F12 screenshot key and its confirmation toast into the client app.
pub fn install(app: &mut App) {
    app.init_resource::<ScreenshotCounter>()
        .init_resource::<ScreenshotToast>()
        .add_systems(Startup, (init_screenshot_counter, spawn_screenshot_toast))
        .add_systems(Update, (screenshot_hotkey, update_screenshot_toast).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn file_name_zero_pads_to_four_digits() {
        assert_eq!(screenshot_file_name(1), "shot_0001.png");
        assert_eq!(screenshot_file_name(42), "shot_0042.png");
        assert_eq!(screenshot_file_name(9999), "shot_9999.png");
    }

    #[test]
    fn file_name_grows_past_four_digits() {
        assert_eq!(screenshot_file_name(12345), "shot_12345.png");
    }

    #[test]
    fn next_index_empty_is_one() {
        assert_eq!(next_index_from_names(&[]), 1);
    }

    #[test]
    fn next_index_is_max_plus_one_ignoring_other_files() {
        let entries = names(&[
            "shot_0001.png",
            "shot_0005.png",
            "notes.txt",
            "shot_x.png",
            ".DS_Store",
        ]);
        assert_eq!(next_index_from_names(&entries), 6);
    }

    #[test]
    fn next_index_unrelated_png_is_one() {
        let entries = names(&["other.png"]);
        assert_eq!(next_index_from_names(&entries), 1);
    }

    #[test]
    fn next_index_handles_carry_between_widths() {
        let entries = names(&["shot_0009.png", "shot_0010.png"]);
        assert_eq!(next_index_from_names(&entries), 11);
    }

    #[test]
    fn next_index_handles_short_numeric_suffix() {
        // A three-digit suffix still parses; the next name is four digits.
        let entries = names(&["shot_999.png"]);
        assert_eq!(next_index_from_names(&entries), 1000);
    }

    #[test]
    fn next_index_duplicates_are_fine() {
        let entries = names(&["shot_0003.png", "shot_0003.png", "shot_0003.png"]);
        assert_eq!(next_index_from_names(&entries), 4);
    }

    #[test]
    fn next_index_ignores_non_png_with_digits() {
        let entries = names(&["shot_0007.jpg"]);
        assert_eq!(next_index_from_names(&entries), 1);
    }

    #[test]
    fn next_index_ignores_overflowing_digits() {
        let entries = names(&["shot_99999999999999999999.png", "shot_0002.png"]);
        assert_eq!(next_index_from_names(&entries), 3);
    }

    #[test]
    fn next_index_saturates_at_u32_max() {
        let entries = names(&["shot_4294967295.png"]);
        assert_eq!(next_index_from_names(&entries), u32::MAX);
    }

    #[test]
    fn round_trip_file_name_to_next_index() {
        assert_eq!(next_index_from_names(&[screenshot_file_name(7)]), 8);
    }

    #[test]
    fn screenshot_toast_line_formats_file_name() {
        assert_eq!(
            screenshot_toast_line("shot_0001.png"),
            "Screenshot saved: shot_0001.png"
        );
        assert_eq!(
            screenshot_toast_line("shot_12345.png"),
            "Screenshot saved: shot_12345.png"
        );
        assert_eq!(screenshot_toast_line(""), "Screenshot saved: ");
        // Deterministic repeat and no newline characters.
        let first = screenshot_toast_line("shot_0001.png");
        let second = screenshot_toast_line("shot_0001.png");
        assert_eq!(first, second);
        assert!(!first.contains('\n') && !first.contains('\r'));
    }

    #[test]
    fn screenshot_toast_alpha_fades_tail_and_guards() {
        assert_eq!(SCREENSHOT_TOAST_S, 1.4);
        assert_eq!(SCREENSHOT_TOAST_FADE_S, 0.4);
        let total = SCREENSHOT_TOAST_S;
        let fade = SCREENSHOT_TOAST_FADE_S;
        assert!(total.is_finite() && total > 0.0);
        assert!(fade.is_finite() && fade > 0.0);
        assert!(fade < total);

        // Guards: zero, negative, NaN and infinities all hide the toast.
        assert_eq!(screenshot_toast_alpha(0.0), 0.0);
        assert_eq!(screenshot_toast_alpha(-0.1), 0.0);
        assert_eq!(screenshot_toast_alpha(f32::NAN), 0.0);
        assert_eq!(screenshot_toast_alpha(f32::INFINITY), 0.0);
        assert_eq!(screenshot_toast_alpha(f32::NEG_INFINITY), 0.0);

        // Full opacity at and above the fade tail.
        assert_eq!(screenshot_toast_alpha(1.4), 1.0);
        assert_eq!(screenshot_toast_alpha(1.0), 1.0);
        assert_eq!(screenshot_toast_alpha(0.4), 1.0);

        // Linear fade below the fade tail.
        assert!((screenshot_toast_alpha(0.2) - 0.5).abs() < 1e-4);
        assert!((screenshot_toast_alpha(0.04) - 0.1).abs() < 1e-4);

        // Sweep: finite, within [0, 1], non-decreasing as the timer rises.
        let mut previous = 0.0_f32;
        for i in 0..=140 {
            let timer = i as f32 * 0.01;
            let alpha = screenshot_toast_alpha(timer);
            assert!(alpha.is_finite());
            assert!((0.0..=1.0).contains(&alpha));
            assert!(alpha >= previous, "alpha decreased at timer {timer}");
            assert_eq!(alpha, screenshot_toast_alpha(timer));
            previous = alpha;
        }
    }

    #[test]
    fn screenshot_toast_pulse_alpha_breathes_within_fade_envelope() {
        let min = SCREENSHOT_TOAST_PULSE_MIN;
        let rate = SCREENSHOT_TOAST_PULSE_RAD_PER_S;
        assert!(min > 0.0 && min < 1.0);
        assert!(rate.is_finite() && rate > 0.0);

        // Invalid or expired timers return exactly zero regardless of t.
        for timer in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for t in [
                0.0_f32,
                0.4,
                1.3,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                assert_eq!(screenshot_toast_pulse_alpha(timer, t), 0.0);
            }
        }

        let timer = SCREENSHOT_TOAST_S;
        let base = screenshot_toast_alpha(timer);
        assert_eq!(base, 1.0);

        // Crest: pulse factor reaches the full envelope.
        let crest_t = 0.5 * std::f32::consts::PI / rate;
        assert!((screenshot_toast_pulse_alpha(timer, crest_t) - base).abs() < 1e-5);

        // Trough: pulse factor bottoms out at SCREENSHOT_TOAST_PULSE_MIN.
        let trough_t = 1.5 * std::f32::consts::PI / rate;
        assert!(
            (screenshot_toast_pulse_alpha(timer, trough_t) - base * min).abs() < 1e-5,
            "trough mismatch"
        );

        // Non-finite t uses midpoint factor: MIN + (1 - MIN) * 0.5.
        let mid = base * (min + (1.0 - min) * 0.5);
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let alpha = screenshot_toast_pulse_alpha(timer, t);
            assert!((alpha - mid).abs() < 1e-5, "non-finite t {t} -> {alpha}");
        }

        // Periodic in t with period TAU / RATE.
        let period = std::f32::consts::TAU / rate;
        for i in 0..=20 {
            let t = i as f32 * 0.037;
            let a = screenshot_toast_pulse_alpha(timer, t);
            let b = screenshot_toast_pulse_alpha(timer, t + period);
            assert!((a - b).abs() < 1e-4, "not periodic at t {t}: {a} vs {b}");
        }

        // Sweep: finite, bounded within the breathing envelope, deterministic.
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let alpha = screenshot_toast_pulse_alpha(timer, t);
            assert!(alpha.is_finite());
            assert!(alpha >= base * min - 1e-5, "below trough at t {t}: {alpha}");
            assert!(alpha <= base + 1e-5, "above crest at t {t}: {alpha}");
            assert_eq!(alpha, screenshot_toast_pulse_alpha(timer, t));
        }

        // Fade tail respected: at half the fade length every sample is in
        // [0.0, 0.5 + 1e-5].
        let tail_timer = SCREENSHOT_TOAST_FADE_S * 0.5;
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let alpha = screenshot_toast_pulse_alpha(tail_timer, t);
            assert!(alpha.is_finite());
            assert!(
                (0.0..=0.5 + 1e-5).contains(&alpha),
                "tail leak at t {t}: {alpha}"
            );
        }
    }

    #[test]
    fn screenshot_toast_pulse_alpha_keeps_fade_envelope_bounds() {
        let rate = SCREENSHOT_TOAST_PULSE_RAD_PER_S;
        let timers = [1.4_f32, 1.0, 0.4, 0.2, 0.05, 0.0, -0.1, f32::NAN];
        let samples = [0.0_f32, 0.3, 1.0, 2.7];
        for timer in timers {
            let envelope = screenshot_toast_alpha(timer);
            for t in samples {
                let alpha = screenshot_toast_pulse_alpha(timer, t);
                assert!(alpha.is_finite(), "non-finite at timer {timer}, t {t}");
                assert!(alpha >= 0.0, "negative at timer {timer}, t {t}: {alpha}");
                assert!(
                    alpha <= envelope + 1e-5,
                    "exceeds envelope at timer {timer}, t {t}: {alpha} > {envelope}"
                );
                assert_eq!(alpha, screenshot_toast_pulse_alpha(timer, t));
            }
        }

        // At and above the fade tail the crest reaches the full envelope 1.0.
        let crest_t = 0.5 * std::f32::consts::PI / rate;
        for timer in [SCREENSHOT_TOAST_S, 1.0, SCREENSHOT_TOAST_FADE_S] {
            assert!(timer >= SCREENSHOT_TOAST_FADE_S);
            let crest = screenshot_toast_pulse_alpha(timer, crest_t);
            assert!(
                (crest - 1.0).abs() < 1e-5,
                "crest at timer {timer}: {crest}"
            );
            assert!((crest - screenshot_toast_alpha(timer)).abs() < 1e-5);
        }
    }

    #[test]
    fn screenshot_toast_eased_alpha_settles_smoothly() {
        use std::f32::consts::{PI, TAU};

        let fade = SCREENSHOT_TOAST_FADE_S;
        let pmin = SCREENSHOT_TOAST_PULSE_MIN;
        let rate = SCREENSHOT_TOAST_PULSE_RAD_PER_S;
        assert!((fade - 0.4).abs() < 1e-6, "fade {fade} != 0.4");
        assert!((pmin - 0.78).abs() < 1e-6, "pmin {pmin} != 0.78");
        assert!((rate - 6.0).abs() < 1e-6, "rate {rate} != 6.0");

        // Guards: non-finite and non-positive timers stay hidden.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.1] {
            assert_eq!(
                screenshot_toast_alpha_eased(timer),
                0.0,
                "guard failed at timer {timer}"
            );
        }

        // Hold: at and above the fade tail the envelope is fully opaque.
        for timer in [fade, 0.8, 1.2] {
            let alpha = screenshot_toast_alpha_eased(timer);
            assert!(
                (alpha - 1.0).abs() < 1e-6,
                "hold alpha at timer {timer}: {alpha}"
            );
        }

        // Cubic smoothstep interior samples: f = 0.5 -> 0.5, f = 0.75 ->
        // 0.84375 (brighter early), f = 0.25 -> 0.15625 (dimmer near expiry).
        assert!((screenshot_toast_alpha_eased(fade * 0.5) - 0.5).abs() < 1e-5);
        assert!((screenshot_toast_alpha_eased(fade * 0.75) - 0.84375).abs() < 1e-5);
        assert!((screenshot_toast_alpha_eased(fade * 0.25) - 0.15625).abs() < 1e-5);

        // Sweep across the fade tail: finite, bounded, non-decreasing as the
        // timer grows, deterministic bits.
        let mut previous = 0.0_f32;
        for i in 0..100 {
            let timer = fade * i as f32 / 99.0;
            let alpha = screenshot_toast_alpha_eased(timer);
            assert!(alpha.is_finite(), "non-finite at timer {timer}");
            assert!(
                (-1e-5..=1.0 + 1e-5).contains(&alpha),
                "out of bounds at timer {timer}: {alpha}"
            );
            assert!(
                alpha >= previous - 1e-5,
                "alpha decreased at timer {timer}: {alpha} < {previous}"
            );
            assert_eq!(
                alpha.to_bits(),
                screenshot_toast_alpha_eased(timer).to_bits(),
                "non-deterministic at timer {timer}"
            );
            previous = alpha;
        }

        // Pulse: eased base at the midpoint is 0.5.
        let timer = fade * 0.5;
        let base = 0.5_f32;
        let mid = base * (pmin + (1.0 - pmin) * 0.5);
        assert!((mid - 0.445).abs() < 1e-6, "mid factor {mid} != 0.445");
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let alpha = screenshot_toast_pulse_alpha_eased(timer, t);
            assert!(
                (alpha - mid).abs() < 1e-5,
                "non-finite t {t} -> {alpha}, want {mid}"
            );
        }

        // Crest: full eased envelope (0.5).
        let crest_t = PI / (2.0 * rate);
        assert!((screenshot_toast_pulse_alpha_eased(timer, crest_t) - base).abs() < 1e-5);

        // Trough: eased envelope scaled by SCREENSHOT_TOAST_PULSE_MIN (0.39).
        let trough_t = 3.0 * PI / (2.0 * rate);
        let trough = screenshot_toast_pulse_alpha_eased(timer, trough_t);
        assert!((trough - base * pmin).abs() < 1e-5, "trough {trough}");
        assert!((trough - 0.39).abs() < 1e-5, "trough {trough} != 0.39");

        // Periodic in t with period TAU / rate.
        let a = screenshot_toast_pulse_alpha_eased(0.2, 0.13);
        let b = screenshot_toast_pulse_alpha_eased(0.2, 0.13 + TAU / rate);
        assert!((a - b).abs() < 1e-4, "not periodic: {a} vs {b}");

        // Sweep over one full period: finite, within [base * pmin, base],
        // deterministic bits.
        let period = TAU / rate;
        for i in 0..100 {
            let t = period * i as f32 / 99.0;
            let alpha = screenshot_toast_pulse_alpha_eased(timer, t);
            assert!(alpha.is_finite(), "non-finite at t {t}");
            assert!(
                alpha >= base * pmin - 1e-5,
                "below trough at t {t}: {alpha}"
            );
            assert!(alpha <= base + 1e-5, "above crest at t {t}: {alpha}");
            assert_eq!(
                alpha.to_bits(),
                screenshot_toast_pulse_alpha_eased(timer, t).to_bits(),
                "non-deterministic at t {t}"
            );
        }

        // Zero alpha for invalid or expired timers regardless of t.
        for timer in [0.0_f32, -0.1, f32::NAN] {
            for t in [0.0_f32, 0.13, 0.31, 1.7, f32::NAN] {
                assert_eq!(
                    screenshot_toast_pulse_alpha_eased(timer, t),
                    0.0,
                    "timer {timer}, t {t}"
                );
            }
        }
    }

    #[test]
    fn screenshot_toast_eased_alpha_matches_legacy_at_ends_and_smoothsteps_interior() {
        let fade = SCREENSHOT_TOAST_FADE_S;
        let pmin = SCREENSHOT_TOAST_PULSE_MIN;
        let rate = SCREENSHOT_TOAST_PULSE_RAD_PER_S;

        // Hold and expiry endpoints match the legacy linear envelope.
        for timer in [0.0_f32, -0.1, fade, 1.2] {
            let eased = screenshot_toast_alpha_eased(timer);
            let legacy = screenshot_toast_alpha(timer);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "endpoint mismatch at timer {timer}: {eased} vs {legacy}"
            );
        }

        // Midpoint preserved exactly.
        let mid_eased = screenshot_toast_alpha_eased(fade * 0.5);
        let mid_legacy = screenshot_toast_alpha(fade * 0.5);
        assert!(
            (mid_eased - mid_legacy).abs() < 1e-5,
            "midpoint mismatch: {mid_eased} vs {mid_legacy}"
        );

        // Early in the fade the smoothstep stays brighter than linear.
        let early_eased = screenshot_toast_alpha_eased(fade * 0.75);
        let early_legacy = screenshot_toast_alpha(fade * 0.75);
        assert!(
            early_eased >= early_legacy + 1e-3,
            "early eased {early_eased} should exceed legacy {early_legacy}"
        );

        // Near expiry the smoothstep is dimmer than linear.
        let late_eased = screenshot_toast_alpha_eased(fade * 0.25);
        let late_legacy = screenshot_toast_alpha(fade * 0.25);
        assert!(
            late_eased <= late_legacy - 1e-3,
            "late eased {late_eased} should trail legacy {late_legacy}"
        );

        // Pulse composition matches the eased envelope times the sine factor
        // and stays within the breathing bounds for every sample.
        let samples = [0.0_f32, 0.13, 0.31, 1.7];
        for timer in [0.1_f32, 0.2, 0.3] {
            let envelope = screenshot_toast_alpha_eased(timer);
            for t in samples {
                let factor = pmin + (1.0 - pmin) * (0.5 + 0.5 * (t * rate).sin());
                let expected = envelope * factor;
                let alpha = screenshot_toast_pulse_alpha_eased(timer, t);
                assert!(
                    (alpha - expected).abs() < 1e-5,
                    "pulse mismatch at timer {timer}, t {t}: {alpha} vs {expected}"
                );
                assert!(alpha.is_finite());
                assert!(
                    alpha >= envelope * pmin - 1e-5,
                    "below trough at timer {timer}, t {t}: {alpha}"
                );
                assert!(
                    alpha <= envelope + 1e-5,
                    "above crest at timer {timer}, t {t}: {alpha}"
                );
            }
        }

        // Deterministic repeated bits.
        assert_eq!(
            screenshot_toast_pulse_alpha_eased(0.3, 0.31).to_bits(),
            screenshot_toast_pulse_alpha_eased(0.3, 0.31).to_bits()
        );
    }

    #[test]
    fn screenshot_toast_font_size_matches_spawn_base() {
        let base = SCREENSHOT_TOAST_BASE_FONT_PX;
        let amp = SCREENSHOT_TOAST_POP_SCALE_AMP;
        let pop_s = SCREENSHOT_TOAST_POP_S;
        assert!((base - 18.0).abs() < 1e-6, "base {base} != 18.0");
        assert!(amp.is_finite() && amp > 0.0 && amp < 0.5, "amp {amp}");
        assert!(pop_s.is_finite() && pop_s > 0.0, "pop_s {pop_s}");
        assert!(pop_s < SCREENSHOT_TOAST_S, "pop window too long: {pop_s}");

        let peak = base * (1.0 + amp);
        assert!(peak.is_finite());
        assert!(peak > base, "peak {peak} not above base {base}");
        assert!(peak < 30.0, "peak {peak} too large");
        assert!((peak - 21.96).abs() < 1e-4, "peak {peak} != 21.96");

        // Invalid/expired timers fall back to the resting base size.
        for timer in [
            0.0_f32,
            -0.0,
            -0.5,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(screenshot_toast_font_size(timer), base, "timer {timer}");
        }

        // Timer above the lifetime clamps elapsed to zero -> peak.
        assert!(
            (screenshot_toast_font_size(3.0) - peak).abs() < 1e-5,
            "timer above lifetime should hold peak"
        );

        // Deterministic repeat.
        assert_eq!(
            screenshot_toast_font_size(SCREENSHOT_TOAST_S),
            screenshot_toast_font_size(SCREENSHOT_TOAST_S)
        );
        assert_eq!(
            screenshot_toast_font_size(0.9),
            screenshot_toast_font_size(0.9)
        );
    }

    #[test]
    fn screenshot_toast_font_size_pops_and_decays() {
        let base = SCREENSHOT_TOAST_BASE_FONT_PX;
        let amp = SCREENSHOT_TOAST_POP_SCALE_AMP;
        let pop_s = SCREENSHOT_TOAST_POP_S;
        let total = SCREENSHOT_TOAST_S;
        let peak = base * (1.0 + amp);

        // Peak at the instant the toast arms.
        assert!(
            (screenshot_toast_font_size(total) - peak).abs() < 1e-5,
            "arm-time size {} != peak {peak}",
            screenshot_toast_font_size(total)
        );

        // Linear midpoint of the pop window.
        let mid = screenshot_toast_font_size(total - pop_s * 0.5);
        assert!(
            (mid - base * (1.0 + amp * 0.5)).abs() < 1e-5,
            "midpoint {mid} != {}",
            base * (1.0 + amp * 0.5)
        );

        // End of the pop window and afterwards rest at base.
        assert!(
            (screenshot_toast_font_size(total - pop_s) - base).abs() < 1e-5,
            "end of pop should equal base"
        );
        assert!((screenshot_toast_font_size(0.6) - base).abs() < 1e-6);
        assert!((screenshot_toast_font_size(0.2) - base).abs() < 1e-6);

        // Sweep the whole lifetime: finite, bounded, non-increasing with age.
        let mut previous = peak;
        for i in 0..=100 {
            let age = total * i as f32 / 100.0;
            let timer = total - age;
            let size = screenshot_toast_font_size(timer);
            assert!(size.is_finite(), "non-finite at age {age}");
            assert!(size >= base - 1e-5, "below base at age {age}: {size}");
            assert!(size <= peak + 1e-5, "above peak at age {age}: {size}");
            assert!(
                size <= previous + 1e-6,
                "size increased at age {age}: {size} > {previous}"
            );
            assert_eq!(size, screenshot_toast_font_size(timer));
            previous = size;
        }

        // Re-arm equality: same timer yields bit-identical size.
        let first = screenshot_toast_font_size(total).to_bits();
        let second = screenshot_toast_font_size(total).to_bits();
        assert_eq!(first, second);
    }

    #[test]
    fn screenshot_toast_slide_px_settles_and_guards() {
        let slide = SCREENSHOT_TOAST_SLIDE_PX;
        let total = SCREENSHOT_TOAST_S;
        let pop = SCREENSHOT_TOAST_POP_S;
        assert!((slide - 8.0).abs() < 1e-6, "slide {slide} != 8.0");
        assert!((total - 1.4).abs() < 1e-6, "total {total} != 1.4");
        assert!((pop - 0.24).abs() < 1e-6, "pop {pop} != 0.24");

        // At arm the toast starts the full distance below rest.
        let arm = screenshot_toast_slide_px(total);
        assert!((arm - slide).abs() < 1e-5, "arm {arm} != slide {slide}");

        // Linear midpoint and end of the pop window.
        let mid = screenshot_toast_slide_px(total - pop * 0.5);
        assert!((mid - slide * 0.5).abs() < 1e-5, "midpoint {mid} != 4.0");
        assert!((mid - 4.0).abs() < 1e-5, "midpoint {mid} != 4.0");
        let end = screenshot_toast_slide_px(total - pop);
        assert!(end.abs() < 1e-5, "end of pop {end} != 0.0");

        // Guards: zero, settled, negative and non-finite timers are at rest.
        for timer in [
            0.0_f32,
            0.5,
            1.0,
            total - pop,
            total - pop - 0.5,
            -0.3,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let offset = screenshot_toast_slide_px(timer);
            assert!(offset.abs() < 1e-6, "timer {timer} -> {offset}, expected 0");
        }

        // Timers longer than the total clamp at the full offset.
        let clamped = screenshot_toast_slide_px(total + 1.0);
        assert!(
            (clamped - slide).abs() < 1e-5,
            "clamped {clamped} != {slide}"
        );

        // Ascending sweep toward arm: finite, bounded, deterministic and
        // non-decreasing as the timer grows.
        let mut previous = screenshot_toast_slide_px(0.0);
        for i in 0..=100 {
            let timer = total * i as f32 / 100.0;
            let offset = screenshot_toast_slide_px(timer);
            assert!(offset.is_finite(), "non-finite at timer {timer}");
            assert!(
                (0.0..=slide + 1e-5).contains(&offset),
                "out of bounds at timer {timer}: {offset}"
            );
            assert_eq!(offset, screenshot_toast_slide_px(timer));
            assert!(
                offset >= previous - 1e-6,
                "slide decreased at timer {timer}: {offset} < {previous}"
            );
            previous = offset;
        }
    }

    #[test]
    fn screenshot_toast_slide_px_syncs_with_pop_window() {
        let slide = SCREENSHOT_TOAST_SLIDE_PX;
        let pop = SCREENSHOT_TOAST_POP_S;
        let base = SCREENSHOT_TOAST_BASE_FONT_PX;
        let amp = SCREENSHOT_TOAST_POP_SCALE_AMP;
        let total = SCREENSHOT_TOAST_S;

        for f in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let timer = total - pop * f;
            let offset = screenshot_toast_slide_px(timer);
            let expected = slide * (1.0 - f);
            assert!(
                (offset - expected).abs() < 1e-5,
                "f {f}: slide {offset} != {expected}"
            );
            assert_eq!(offset, screenshot_toast_slide_px(timer));
        }

        // At arm both the font-size pop and the settle slide start at full.
        let arm_timer = total;
        let arm_size = screenshot_toast_font_size(arm_timer);
        let arm_peak = base * (1.0 + amp);
        assert!(
            (arm_size - arm_peak).abs() < 1e-4,
            "arm size {arm_size} != {arm_peak}"
        );
        assert!(
            (arm_size - 21.96).abs() < 1e-4,
            "arm size {arm_size} != 21.96"
        );
        assert!(
            (screenshot_toast_slide_px(arm_timer) - slide).abs() < 1e-5,
            "arm slide should be full {slide}"
        );

        // At the end of the pop window both settle together.
        let end_timer = total - pop;
        let end_size = screenshot_toast_font_size(end_timer);
        assert!(
            (end_size - base).abs() < 1e-5,
            "end size {end_size} != {base}"
        );
        assert!(
            (end_size - 18.0).abs() < 1e-5,
            "end size {end_size} != 18.0"
        );
        assert!(
            screenshot_toast_slide_px(end_timer).abs() < 1e-5,
            "end slide should be 0.0"
        );

        // Midpoint of the pop window: half slide and half pop.
        let mid_timer = total - pop * 0.5;
        let mid_slide = screenshot_toast_slide_px(mid_timer);
        assert!(
            (mid_slide - 4.0).abs() < 1e-5,
            "mid slide {mid_slide} != 4.0"
        );
        let mid_size = screenshot_toast_font_size(mid_timer);
        assert!(
            (mid_size - 19.98).abs() < 1e-4,
            "mid size {mid_size} != 19.98"
        );
    }

    #[test]
    fn screenshot_toast_eased_pop_and_slide_settle_quadratically() {
        let total = SCREENSHOT_TOAST_S;
        let pop = SCREENSHOT_TOAST_POP_S;
        let base = SCREENSHOT_TOAST_BASE_FONT_PX;
        let amp = SCREENSHOT_TOAST_POP_SCALE_AMP;
        let slide_px = SCREENSHOT_TOAST_SLIDE_PX;
        assert!((total - 1.4).abs() < 1e-5, "total {total} != 1.4");
        assert!((pop - 0.24).abs() < 1e-5, "pop {pop} != 0.24");
        assert!((base - 18.0).abs() < 1e-4, "base {base} != 18");
        assert!((amp - 0.22).abs() < 1e-6, "amp {amp} != 0.22");
        assert!((slide_px - 8.0).abs() < 1e-4, "slide {slide_px} != 8");

        // Guards: non-finite, zero and negative timers sit at the base size
        // exactly and at zero slide exactly.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0_f32, -0.05] {
            assert_eq!(
                screenshot_toast_font_size_eased(timer),
                base,
                "guard font timer {timer}"
            );
            assert_eq!(
                screenshot_toast_slide_px_eased(timer),
                0.0,
                "guard slide timer {timer}"
            );
        }

        // Arm peak and full slide offset.
        let arm_font = screenshot_toast_font_size_eased(total);
        let arm_peak = base * (1.0 + amp);
        assert!(
            (arm_font - arm_peak).abs() < 1e-4,
            "arm font {arm_font} != {arm_peak}"
        );
        let arm_slide = screenshot_toast_slide_px_eased(total);
        assert!(
            (arm_slide - slide_px).abs() < 1e-4,
            "arm slide {arm_slide} != {slide_px}"
        );

        // Half-way through the pop window: quadratic ease-out puts font at
        // 18.99 px and slide at 2.0 px.
        let half = total - pop * 0.5;
        let half_font = screenshot_toast_font_size_eased(half);
        let half_font_want = base * (1.0 + amp * 0.25);
        assert!(
            (half_font - half_font_want).abs() < 1e-3,
            "half font {half_font} != {half_font_want}"
        );
        let half_slide = screenshot_toast_slide_px_eased(half);
        let half_slide_want = slide_px * 0.25;
        assert!(
            (half_slide - half_slide_want).abs() < 1e-4,
            "half slide {half_slide} != {half_slide_want}"
        );

        // Quarter elapsed: 20.2275 px font and 4.5 px slide.
        let quarter = total - pop * 0.25;
        let quarter_font = screenshot_toast_font_size_eased(quarter);
        let quarter_font_want = base * (1.0 + amp * 0.5625);
        assert!(
            (quarter_font - quarter_font_want).abs() < 1e-3,
            "quarter font {quarter_font} != {quarter_font_want}"
        );
        let quarter_slide = screenshot_toast_slide_px_eased(quarter);
        let quarter_slide_want = slide_px * 0.5625;
        assert!(
            (quarter_slide - quarter_slide_want).abs() < 1e-4,
            "quarter slide {quarter_slide} != {quarter_slide_want}"
        );

        // Three-quarters elapsed: 18.2475 px font and 0.5 px slide.
        let three_quarter = total - pop * 0.75;
        let three_font = screenshot_toast_font_size_eased(three_quarter);
        let three_font_want = base * (1.0 + amp * 0.0625);
        assert!(
            (three_font - three_font_want).abs() < 1e-3,
            "three-quarter font {three_font} != {three_font_want}"
        );
        let three_slide = screenshot_toast_slide_px_eased(three_quarter);
        let three_slide_want = slide_px * 0.0625;
        assert!(
            (three_slide - three_slide_want).abs() < 1e-4,
            "three-quarter slide {three_slide} != {three_slide_want}"
        );

        // Settled at the end of the pop window and throughout the tail.
        for timer in [total - pop, 0.2] {
            let font = screenshot_toast_font_size_eased(timer);
            assert!(
                (font - base).abs() < 1e-4,
                "settled font timer {timer}: {font} != {base}"
            );
            let slide = screenshot_toast_slide_px_eased(timer);
            assert!(
                slide.abs() < 1e-6,
                "settled slide timer {timer}: {slide} != 0"
            );
        }

        // Over-armed timers clamp to the arm peak and full slide offset.
        let over = total + 1.0;
        let over_font = screenshot_toast_font_size_eased(over);
        let over_peak = base * (1.0 + amp);
        assert!(
            (over_font - over_peak).abs() < 1e-4,
            "over-armed font {over_font} != {over_peak}"
        );
        let over_slide = screenshot_toast_slide_px_eased(over);
        assert!(
            (over_slide - slide_px).abs() < 1e-4,
            "over-armed slide {over_slide} != {slide_px}"
        );

        // Descending sweep from arm to expiry: finite, bounded, non-increasing
        // as the timer descends, and never above the legacy linear helpers.
        let mut prev_font = f32::INFINITY;
        let mut prev_slide = f32::INFINITY;
        for i in 0..100 {
            let timer = total * (1.0 - i as f32 / 99.0);
            let font = screenshot_toast_font_size_eased(timer);
            assert!(font.is_finite(), "non-finite font at timer {timer}");
            assert!(
                (base - 1e-4..=base * (1.0 + amp) + 1e-3).contains(&font),
                "font out of bounds at timer {timer}: {font}"
            );
            assert!(
                font <= prev_font + 1e-4,
                "font increased at timer {timer}: {font} > {prev_font}"
            );
            assert!(
                font <= screenshot_toast_font_size(timer) + 1e-4,
                "eased font above legacy at timer {timer}: {font}"
            );
            prev_font = font;

            let slide = screenshot_toast_slide_px_eased(timer);
            assert!(slide.is_finite(), "non-finite slide at timer {timer}");
            assert!(
                (-1e-4..=slide_px + 1e-4).contains(&slide),
                "slide out of bounds at timer {timer}: {slide}"
            );
            assert!(
                slide <= prev_slide + 1e-4,
                "slide increased at timer {timer}: {slide} > {prev_slide}"
            );
            assert!(
                slide <= screenshot_toast_slide_px(timer) + 1e-4,
                "eased slide above legacy at timer {timer}: {slide}"
            );
            prev_slide = slide;
        }

        // Deterministic repeated evaluation.
        let probe = total - pop * 0.4;
        assert_eq!(
            screenshot_toast_font_size_eased(probe).to_bits(),
            screenshot_toast_font_size_eased(probe).to_bits()
        );
        assert_eq!(
            screenshot_toast_slide_px_eased(probe).to_bits(),
            screenshot_toast_slide_px_eased(probe).to_bits()
        );
    }

    #[test]
    fn screenshot_toast_eased_matches_legacy_at_ends_and_settles_faster() {
        let total = SCREENSHOT_TOAST_S;
        let pop = SCREENSHOT_TOAST_POP_S;

        // Endpoints and guards match the legacy linear helpers.
        for timer in [total, total - pop, 0.6_f32, 0.2, 0.0, total + 1.0] {
            let eased_font = screenshot_toast_font_size_eased(timer);
            let legacy_font = screenshot_toast_font_size(timer);
            assert!(
                (eased_font - legacy_font).abs() < 1e-4,
                "font mismatch at timer {timer}: eased {eased_font} legacy {legacy_font}"
            );
            let eased_slide = screenshot_toast_slide_px_eased(timer);
            let legacy_slide = screenshot_toast_slide_px(timer);
            assert!(
                (eased_slide - legacy_slide).abs() < 1e-4,
                "slide mismatch at timer {timer}: eased {eased_slide} legacy {legacy_slide}"
            );
        }

        // Inside the pop window the quadratic ease-out settles strictly faster
        // than the linear curve while staying above the resting base.
        let floor_font = screenshot_toast_font_size(total - pop);
        for frac in [0.25_f32, 0.5, 0.75] {
            let timer = total - pop * frac;
            let eased_font = screenshot_toast_font_size_eased(timer);
            let legacy_font = screenshot_toast_font_size(timer);
            assert!(
                eased_font <= legacy_font - 1e-3,
                "frac {frac}: eased font {eased_font} not below legacy {legacy_font}"
            );
            assert!(
                eased_font >= floor_font - 1e-4,
                "frac {frac}: eased font {eased_font} below floor {floor_font}"
            );
            let eased_slide = screenshot_toast_slide_px_eased(timer);
            let legacy_slide = screenshot_toast_slide_px(timer);
            assert!(
                eased_slide <= legacy_slide - 1e-3,
                "frac {frac}: eased slide {eased_slide} not below legacy {legacy_slide}"
            );
            assert!(
                eased_slide >= -1e-4,
                "frac {frac}: eased slide {eased_slide} below rest"
            );
        }

        // Runtime composition at half-pop: the exit-shrink multiplier is still
        // 1.0 there, so the displayed size matches the 18.99 px eased pop.
        let half = total - pop * 0.5;
        let shrink = screenshot_toast_exit_shrink_scale(half);
        assert!((shrink - 1.0).abs() < 1e-6, "shrink at half-pop {shrink}");
        let composed = screenshot_toast_font_size_eased(half) * shrink;
        assert!(
            (composed - 18.99).abs() < 1e-3,
            "composed size {composed} != 18.99"
        );
        assert!(
            (composed - 18.99 * shrink).abs() < 1e-5,
            "composed size {composed} != 18.99 * shrink"
        );

        // Deterministic repeated evaluation at an interior point.
        let probe = total - pop * 0.3;
        assert_eq!(
            screenshot_toast_font_size_eased(probe).to_bits(),
            screenshot_toast_font_size_eased(probe).to_bits()
        );
        assert_eq!(
            screenshot_toast_slide_px_eased(probe).to_bits(),
            screenshot_toast_slide_px_eased(probe).to_bits()
        );
    }

    #[test]
    fn screenshot_toast_exit_px_floats_during_fade_and_guards() {
        let exit = SCREENSHOT_TOAST_EXIT_PX;
        let fade = SCREENSHOT_TOAST_FADE_S;
        let total = SCREENSHOT_TOAST_S;

        // Pinned exit-float distance, fade window, and lifetime.
        assert!((exit - 6.0).abs() < 1e-6, "exit={exit}");
        assert!((fade - 0.4).abs() < 1e-6, "fade={fade}");
        assert!((total - 1.4).abs() < 1e-6, "total={total}");

        // At or above the fade window the toast holds its resting height.
        for timer in [fade, 0.6f32, 1.0, total, total + 1.0] {
            let e = screenshot_toast_exit_px(timer);
            assert!(e.abs() < 1e-6, "timer={timer} e={e}");
        }

        // Through the fade tail: linear float from 0 to the full 6 px.
        let half = screenshot_toast_exit_px(fade * 0.5);
        assert!((half - exit * 0.5).abs() < 1e-5, "half={half}");
        assert!((half - 3.0).abs() < 1e-5, "half={half}");
        let quarter = screenshot_toast_exit_px(fade * 0.25);
        assert!((quarter - exit * 0.75).abs() < 1e-5, "quarter={quarter}");
        assert!((quarter - 4.5).abs() < 1e-5, "quarter={quarter}");
        let expiry = screenshot_toast_exit_px(0.0);
        assert!((expiry - exit).abs() < 1e-5, "expiry={expiry}");
        assert!((expiry - 6.0).abs() < 1e-5, "expiry={expiry}");
        let negative = screenshot_toast_exit_px(-0.2);
        assert!((negative - exit).abs() < 1e-5, "negative={negative}");

        // Non-finite timers return exactly zero drift.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let e = screenshot_toast_exit_px(timer);
            assert_eq!(e, 0.0, "timer={timer} e={e}");
        }

        // Sweep timer 0..=total: finite, bounded, deterministic, non-increasing.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let timer = total * i as f32 / 100.0;
            let e = screenshot_toast_exit_px(timer);
            assert!(e.is_finite(), "i={i} e={e}");
            assert!((0.0..=exit + 1e-5).contains(&e), "i={i} e={e}");
            assert!(
                e <= prev + 1e-6,
                "i={i} prev={prev} e={e}: exit grew with timer"
            );
            prev = e;
            assert_eq!(
                e.to_bits(),
                screenshot_toast_exit_px(timer).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn screenshot_toast_exit_px_composes_with_slide_settle() {
        let total = SCREENSHOT_TOAST_S;
        let pop = SCREENSHOT_TOAST_POP_S;
        let fade = SCREENSHOT_TOAST_FADE_S;
        let slide = SCREENSHOT_TOAST_SLIDE_PX;
        let exit = SCREENSHOT_TOAST_EXIT_PX;

        // At arm: full settle slide below rest, no exit drift yet.
        let arm_slide = screenshot_toast_slide_px(total);
        let arm_exit = screenshot_toast_exit_px(total);
        let arm_combined = arm_slide - arm_exit;
        assert!((arm_slide - slide).abs() < 1e-5, "arm_slide={arm_slide}");
        assert!((slide - 8.0).abs() < 1e-6, "slide={slide}");
        assert!(arm_exit.abs() < 1e-6, "arm_exit={arm_exit}");
        assert!(
            (arm_combined - slide).abs() < 1e-5,
            "arm_combined={arm_combined}"
        );

        // End of the pop window: settled at rest, still no exit drift.
        let settled_slide = screenshot_toast_slide_px(total - pop);
        let settled_exit = screenshot_toast_exit_px(total - pop);
        let settled_combined = settled_slide - settled_exit;
        assert!(settled_slide.abs() < 1e-5, "settled_slide={settled_slide}");
        assert!(settled_exit.abs() < 1e-6, "settled_exit={settled_exit}");
        assert!(
            settled_combined.abs() < 1e-5,
            "settled_combined={settled_combined}"
        );

        // Fade start: still resting at 0, exit float about to begin.
        let fade_slide = screenshot_toast_slide_px(fade);
        let fade_exit = screenshot_toast_exit_px(fade);
        let fade_combined = fade_slide - fade_exit;
        assert!(fade_slide.abs() < 1e-5, "fade_slide={fade_slide}");
        assert!(fade_exit.abs() < 1e-6, "fade_exit={fade_exit}");
        assert!(fade_combined.abs() < 1e-5, "fade_combined={fade_combined}");

        // Mid-fade: half the exit float, upward (negative translation y).
        let mid_slide = screenshot_toast_slide_px(fade * 0.5);
        let mid_exit = screenshot_toast_exit_px(fade * 0.5);
        let mid_combined = mid_slide - mid_exit;
        assert!(mid_slide.abs() < 1e-5, "mid_slide={mid_slide}");
        assert!((mid_exit - exit * 0.5).abs() < 1e-5, "mid_exit={mid_exit}");
        assert!((mid_exit - 3.0).abs() < 1e-5, "mid_exit={mid_exit}");
        assert!(
            (mid_combined - (-3.0)).abs() < 1e-5,
            "mid_combined={mid_combined}"
        );

        // Expiry: full 6 px upward exit float.
        let expiry_slide = screenshot_toast_slide_px(0.0);
        let expiry_exit = screenshot_toast_exit_px(0.0);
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
            let first = screenshot_toast_slide_px(timer) - screenshot_toast_exit_px(timer);
            let second = screenshot_toast_slide_px(timer) - screenshot_toast_exit_px(timer);
            assert_eq!(first.to_bits(), second.to_bits(), "timer={timer}");
        }
    }

    #[test]
    fn screenshot_toast_exit_shrink_scale_shrinks_in_fade_and_guards() {
        let frac = SCREENSHOT_TOAST_EXIT_SHRINK_FRAC;
        let fade = SCREENSHOT_TOAST_FADE_S;
        let ttl = SCREENSHOT_TOAST_S;

        // Pinned recede fraction, fade window, and lifetime.
        assert!((frac - 0.12).abs() < 1e-6, "frac={frac}");
        assert!((fade - 0.4).abs() < 1e-6, "fade={fade}");
        assert!((ttl - 1.4).abs() < 1e-6, "ttl={ttl}");
        assert!(frac > 0.0 && frac < 0.5, "frac out of range: {frac}");
        assert!(fade > 0.0 && fade < ttl, "fade={fade} ttl={ttl}");

        // Non-finite timers return exactly 1.0 (no shrink).
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let s = screenshot_toast_exit_shrink_scale(timer);
            assert_eq!(s, 1.0, "timer={timer} s={s}");
        }

        // At or above the fade window the toast keeps full font size.
        for timer in [ttl, 1.0, fade + 0.2, fade] {
            let s = screenshot_toast_exit_shrink_scale(timer);
            assert!((s - 1.0).abs() < 1e-6, "timer={timer} s={s}");
        }

        // Through the fade tail: linear recede from 1.0 down to 1 - frac.
        let expiry = screenshot_toast_exit_shrink_scale(0.0);
        assert!((expiry - (1.0 - frac)).abs() < 1e-5, "expiry={expiry}");
        let negative = screenshot_toast_exit_shrink_scale(-0.3);
        assert!(
            (negative - (1.0 - frac)).abs() < 1e-5,
            "negative={negative}"
        );
        let three_quarter = screenshot_toast_exit_shrink_scale(fade * 0.75);
        assert!(
            (three_quarter - (1.0 - frac * 0.25)).abs() < 1e-5,
            "three_quarter={three_quarter}"
        );
        let half = screenshot_toast_exit_shrink_scale(fade * 0.5);
        assert!((half - (1.0 - frac * 0.5)).abs() < 1e-5, "half={half}");
        let quarter = screenshot_toast_exit_shrink_scale(fade * 0.25);
        assert!(
            (quarter - (1.0 - frac * 0.75)).abs() < 1e-5,
            "quarter={quarter}"
        );

        // Sweep timer 0..=ttl: finite, bounded, non-decreasing, deterministic.
        let mut prev = 0.0f32;
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let s = screenshot_toast_exit_shrink_scale(timer);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!((1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&s), "i={i} s={s}");
            assert!(
                prev <= s + 1e-6,
                "i={i} prev={prev} s={s}: shrink grew as timer grew"
            );
            prev = s;
            assert_eq!(
                s.to_bits(),
                screenshot_toast_exit_shrink_scale(timer).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn screenshot_toast_exit_shrink_scale_composes_with_font_pop() {
        let base = SCREENSHOT_TOAST_BASE_FONT_PX;
        let amp = SCREENSHOT_TOAST_POP_SCALE_AMP;
        let frac = SCREENSHOT_TOAST_EXIT_SHRINK_FRAC;
        let fade = SCREENSHOT_TOAST_FADE_S;
        let ttl = SCREENSHOT_TOAST_S;
        let pop = SCREENSHOT_TOAST_POP_S;

        // The pop settles at 1.16 s, before the 0.4 s fade tail starts.
        assert!(ttl - pop > fade, "ttl={ttl} pop={pop} fade={fade}");

        let size = |timer: f32| -> f32 {
            screenshot_toast_font_size(timer) * screenshot_toast_exit_shrink_scale(timer)
        };

        // At arm: full pop peak, no recede yet.
        let arm = size(ttl);
        let arm_peak = base * (1.0 + amp);
        assert!((arm - arm_peak).abs() < 1e-4, "arm={arm} peak={arm_peak}");

        // End of the pop window: restored to base, still full size.
        let pop_end = size(ttl - pop);
        assert!(
            (pop_end - base).abs() < 1e-4,
            "pop_end={pop_end} base={base}"
        );

        // Fade start: still at base, recede about to begin.
        let fade_start = size(fade);
        assert!(
            (fade_start - base).abs() < 1e-4,
            "fade_start={fade_start} base={base}"
        );

        // Mid-fade: half the recede.
        let mid = size(fade * 0.5);
        let mid_want = base * (1.0 - frac * 0.5);
        assert!((mid - mid_want).abs() < 1e-4, "mid={mid} want={mid_want}");

        // Expiry: full 12% recede, 18 px -> 15.84 px.
        let expiry = size(0.0);
        let expiry_want = base * (1.0 - frac);
        assert!(
            (expiry - expiry_want).abs() < 1e-4,
            "expiry={expiry} want={expiry_want}"
        );
        assert!((expiry - 15.84).abs() < 1e-4, "expiry={expiry}");

        // Sweep timer 0..=ttl: finite, bounded, deterministic; non-decreasing
        // across the fade tail.
        let lo = base * (1.0 - frac) - 1e-4;
        let hi = base * (1.0 + amp) + 1e-4;
        let mut fade_prev = 0.0f32;
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let s = size(timer);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!((lo..=hi).contains(&s), "i={i} s={s}");
            assert_eq!(s.to_bits(), size(timer).to_bits(), "i={i}");
            if timer <= fade {
                assert!(
                    fade_prev <= s + 1e-6,
                    "i={i} prev={fade_prev} s={s}: size grew as timer grew"
                );
                fade_prev = s;
            }
        }
    }

    #[test]
    fn screenshot_toast_eased_exit_float_and_shrink_settle_smoothly() {
        let fade = SCREENSHOT_TOAST_FADE_S;
        let exit = SCREENSHOT_TOAST_EXIT_PX;
        let frac = SCREENSHOT_TOAST_EXIT_SHRINK_FRAC;

        // Pinned fade window, exit distance, and recede fraction.
        assert!((fade - 0.4).abs() < 1e-6, "fade={fade}");
        assert!((exit - 6.0).abs() < 1e-4, "exit={exit}");
        assert!((frac - 0.12).abs() < 1e-6, "frac={frac}");

        // Non-finite timers return exactly zero drift and no shrink.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let e = screenshot_toast_exit_px_eased(timer);
            let s = screenshot_toast_exit_shrink_scale_eased(timer);
            assert_eq!(e, 0.0, "timer={timer} e={e}");
            assert_eq!(s, 1.0, "timer={timer} s={s}");
        }

        // Hold timers at or above the fade window: resting height, full size.
        for timer in [fade, 1.0_f32, 1.4] {
            let e = screenshot_toast_exit_px_eased(timer);
            let s = screenshot_toast_exit_shrink_scale_eased(timer);
            assert!(e.abs() < 1e-6, "timer={timer} e={e}");
            assert!((s - 1.0).abs() < 1e-6, "timer={timer} s={s}");
        }

        // Expiry and negative timers clamp to the full endpoints.
        for timer in [0.0_f32, -0.2] {
            let e = screenshot_toast_exit_px_eased(timer);
            let s = screenshot_toast_exit_shrink_scale_eased(timer);
            assert!((e - exit).abs() < 1e-6, "timer={timer} e={e}");
            assert!((s - (1.0 - frac)).abs() < 1e-6, "timer={timer} s={s}");
        }

        // Quarter progress (f = 0.25, s = 0.15625): eased exit trails linear.
        let quarter = fade * 0.75;
        let q_exit = screenshot_toast_exit_px_eased(quarter);
        let q_shrink = screenshot_toast_exit_shrink_scale_eased(quarter);
        assert!((q_exit - 0.9375).abs() < 1e-4, "q_exit={q_exit}");
        assert!((q_shrink - 0.98125).abs() < 1e-5, "q_shrink={q_shrink}");

        // Halfway (f = 0.5, s = 0.5): midpoint preserved.
        let halfway = fade * 0.5;
        let h_exit = screenshot_toast_exit_px_eased(halfway);
        let h_shrink = screenshot_toast_exit_shrink_scale_eased(halfway);
        assert!((h_exit - 3.0).abs() < 1e-4, "h_exit={h_exit}");
        assert!((h_shrink - 0.94).abs() < 1e-5, "h_shrink={h_shrink}");

        // Three-quarter progress (f = 0.75, s = 0.84375): eased exit leads.
        let three_quarter = fade * 0.25;
        let tq_exit = screenshot_toast_exit_px_eased(three_quarter);
        let tq_shrink = screenshot_toast_exit_shrink_scale_eased(three_quarter);
        assert!((tq_exit - 5.0625).abs() < 1e-4, "tq_exit={tq_exit}");
        assert!((tq_shrink - 0.89875).abs() < 1e-5, "tq_shrink={tq_shrink}");

        // 100-sample ascending sweep: finite, bounded, monotone, deterministic.
        let mut prev_exit = f32::INFINITY;
        let mut prev_shrink = f32::NEG_INFINITY;
        for i in 0..100 {
            let timer = fade * i as f32 / 99.0;
            let e = screenshot_toast_exit_px_eased(timer);
            let s = screenshot_toast_exit_shrink_scale_eased(timer);
            assert!(e.is_finite(), "i={i} e={e}");
            assert!((-1e-5..=exit + 1e-5).contains(&e), "i={i} e={e}");
            assert!(e <= prev_exit + 1e-5, "i={i} prev={prev_exit} e={e}");
            prev_exit = e;
            assert!(s.is_finite(), "i={i} s={s}");
            assert!((1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&s), "i={i} s={s}");
            assert!(s >= prev_shrink - 1e-5, "i={i} prev={prev_shrink} s={s}");
            prev_shrink = s;
            assert_eq!(e.to_bits(), screenshot_toast_exit_px_eased(timer).to_bits());
            assert_eq!(
                s.to_bits(),
                screenshot_toast_exit_shrink_scale_eased(timer).to_bits()
            );
        }
    }

    #[test]
    fn screenshot_toast_eased_exit_matches_legacy_at_ends_and_smoothsteps_interior() {
        let fade = SCREENSHOT_TOAST_FADE_S;
        let exit = SCREENSHOT_TOAST_EXIT_PX;
        let frac = SCREENSHOT_TOAST_EXIT_SHRINK_FRAC;

        // Endpoints match the legacy linear helpers.
        for timer in [0.0_f32, -0.2, fade, 1.0] {
            let eased_exit = screenshot_toast_exit_px_eased(timer);
            let legacy_exit = screenshot_toast_exit_px(timer);
            let eased_shrink = screenshot_toast_exit_shrink_scale_eased(timer);
            let legacy_shrink = screenshot_toast_exit_shrink_scale(timer);
            assert!(
                (eased_exit - legacy_exit).abs() < 1e-5,
                "timer={timer} eased={eased_exit} legacy={legacy_exit}"
            );
            assert!(
                (eased_shrink - legacy_shrink).abs() < 1e-5,
                "timer={timer} eased={eased_shrink} legacy={legacy_shrink}"
            );
        }

        // Midpoint is preserved exactly by the symmetric smoothstep.
        let half = fade * 0.5;
        let mid_eased = screenshot_toast_exit_px_eased(half);
        let mid_legacy = screenshot_toast_exit_px(half);
        let mid_shrink_eased = screenshot_toast_exit_shrink_scale_eased(half);
        let mid_shrink_legacy = screenshot_toast_exit_shrink_scale(half);
        assert!((mid_eased - mid_legacy).abs() < 1e-5);
        assert!((mid_shrink_eased - mid_shrink_legacy).abs() < 1e-5);
        assert!((mid_eased - exit * 0.5).abs() < 1e-5);
        assert!((mid_shrink_eased - (1.0 - frac * 0.5)).abs() < 1e-5);

        // First half (f = 0.25): the ease-in trails the linear ramp.
        let trail = fade * 0.75;
        let trail_eased_exit = screenshot_toast_exit_px_eased(trail);
        let trail_legacy_exit = screenshot_toast_exit_px(trail);
        let trail_eased_shrink = screenshot_toast_exit_shrink_scale_eased(trail);
        let trail_legacy_shrink = screenshot_toast_exit_shrink_scale(trail);
        assert!(
            trail_eased_exit <= trail_legacy_exit - 1e-3,
            "eased={trail_eased_exit} legacy={trail_legacy_exit}"
        );
        assert!(
            trail_eased_shrink >= trail_legacy_shrink + 1e-4,
            "eased={trail_eased_shrink} legacy={trail_legacy_shrink}"
        );

        // Second half (f = 0.75): the ease-out leads the linear ramp.
        let lead = fade * 0.25;
        let lead_eased_exit = screenshot_toast_exit_px_eased(lead);
        let lead_legacy_exit = screenshot_toast_exit_px(lead);
        let lead_eased_shrink = screenshot_toast_exit_shrink_scale_eased(lead);
        let lead_legacy_shrink = screenshot_toast_exit_shrink_scale(lead);
        assert!(
            lead_eased_exit >= lead_legacy_exit + 1e-3,
            "eased={lead_eased_exit} legacy={lead_legacy_exit}"
        );
        assert!(
            lead_eased_shrink <= lead_legacy_shrink - 1e-4,
            "eased={lead_eased_shrink} legacy={lead_legacy_shrink}"
        );

        // Deterministic repeated evaluation at an interior point.
        let probe = fade * 0.3;
        assert_eq!(
            screenshot_toast_exit_px_eased(probe).to_bits(),
            screenshot_toast_exit_px_eased(probe).to_bits()
        );
        assert_eq!(
            screenshot_toast_exit_shrink_scale_eased(probe).to_bits(),
            screenshot_toast_exit_shrink_scale_eased(probe).to_bits()
        );
    }

    #[test]
    fn screenshot_toast_color_tints_green_with_guarded_alpha() {
        let rgb = SCREENSHOT_TOAST_RGB;
        // The tint itself: finite, in range, soft green (g dominant, r/b high)
        // and clearly not plain white.
        for c in rgb {
            assert!(c.is_finite(), "non-finite channel {c}");
            assert!((0.0..=1.0).contains(&c), "channel out of range: {c}");
        }
        assert!(rgb[1] > rgb[0], "green must dominate red");
        assert!(rgb[1] > rgb[2], "green must dominate blue");
        assert!(rgb[0] > 0.5 && rgb[2] > 0.5, "red/blue kept high");
        assert_ne!(rgb, [1.0, 1.0, 1.0], "tint must not be plain white");

        // Full opacity keeps the exact tint.
        let full = screenshot_toast_color(1.0).to_srgba();
        for (got, want) in [full.red, full.green, full.blue].into_iter().zip(rgb) {
            assert!((got - want).abs() < 1e-5, "channel {got} != {want}");
        }
        assert!((full.alpha - 1.0).abs() < 1e-6);

        // Partial opacity scales only the alpha channel.
        let half = screenshot_toast_color(0.5).to_srgba();
        for (got, want) in [half.red, half.green, half.blue].into_iter().zip(rgb) {
            assert!((got - want).abs() < 1e-5, "channel {got} != {want}");
        }
        assert!((half.alpha - 0.5).abs() < 1e-6);

        // Zero, negative and non-finite alpha are transparent but keep tint.
        for alpha in [0.0_f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let c = screenshot_toast_color(alpha).to_srgba();
            assert_eq!(c.alpha, 0.0, "alpha guard failed for {alpha}");
            for (got, want) in [c.red, c.green, c.blue].into_iter().zip(rgb) {
                assert!((got - want).abs() < 1e-5, "channel {got} != {want}");
            }
        }

        // Above 1.0 clamps to opaque; colours stay finite and bounded.
        assert!((screenshot_toast_color(2.0).to_srgba().alpha - 1.0).abs() < 1e-6);

        // Deterministic repeat.
        let a = screenshot_toast_color(0.63).to_srgba();
        let b = screenshot_toast_color(0.63).to_srgba();
        assert_eq!(a, b);
    }

    #[test]
    fn screenshot_toast_color_keeps_pulse_alpha() {
        let rgb = SCREENSHOT_TOAST_RGB;

        // Pulse alpha is carried onto the green tint.
        let timer = SCREENSHOT_TOAST_S;
        let t = 0.3;
        let alpha = screenshot_toast_pulse_alpha(timer, t);
        let c = screenshot_toast_color(alpha).to_srgba();
        assert!(
            (c.alpha - alpha).abs() < 1e-5,
            "alpha {} != {alpha}",
            c.alpha
        );
        for (got, want) in [c.red, c.green, c.blue].into_iter().zip(rgb) {
            assert!((got - want).abs() < 1e-5, "channel {got} != {want}");
        }

        // In the fade tail the colour alpha stays at most the envelope.
        let tail_timer = SCREENSHOT_TOAST_FADE_S * 0.25;
        let tail_alpha = screenshot_toast_pulse_alpha(tail_timer, t);
        let tail = screenshot_toast_color(tail_alpha).to_srgba();
        assert!(
            tail.alpha <= 0.25 + 1e-5,
            "tail alpha too high: {}",
            tail.alpha
        );

        // Expired timer gates to fully transparent.
        let hidden_alpha = screenshot_toast_pulse_alpha(0.0, t);
        assert_eq!(hidden_alpha, 0.0);
        assert_eq!(screenshot_toast_color(hidden_alpha).to_srgba().alpha, 0.0);
    }

    #[test]
    fn screenshot_toast_tint_at_breathes_and_guards() {
        let base = SCREENSHOT_TOAST_RGB;
        let crest = SCREENSHOT_TOAST_TINT_CREST_RGB;
        for (got, want) in base.into_iter().zip([0.72_f32, 1.0, 0.82]) {
            assert!((got - want).abs() < 1e-6, "base channel {got} != {want}");
        }
        for (got, want) in crest.into_iter().zip([0.88_f32, 1.0, 0.9]) {
            assert!((got - want).abs() < 1e-6, "crest channel {got} != {want}");
        }
        for c in base.into_iter().chain(crest) {
            assert!(c.is_finite(), "non-finite channel {c}");
            assert!((0.0..=1.0).contains(&c), "channel out of range: {c}");
        }
        assert!(crest[0] > base[0], "crest red must brighten");
        assert!(
            (crest[1] - base[1]).abs() < 1e-6,
            "crest green should match base"
        );
        assert!(crest[2] > base[2], "crest blue must brighten");

        let rate = SCREENSHOT_TOAST_PULSE_RAD_PER_S;
        assert!((rate - 6.0).abs() < 1e-6, "rate {rate} != 6.0");

        let at = |t: f32| screenshot_toast_tint_at(t);
        let mid = [0.8_f32, 1.0, 0.86];
        for (got, want) in at(0.0).into_iter().zip(mid) {
            assert!((got - want).abs() < 1e-5, "t=0 channel {got} != {want}");
        }
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        for (got, want) in at(crest_t).into_iter().zip(crest) {
            assert!((got - want).abs() < 1e-5, "crest channel {got} != {want}");
        }
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        for (got, want) in at(trough_t).into_iter().zip(base) {
            assert!((got - want).abs() < 1e-5, "trough channel {got} != {want}");
        }
        let half_period = std::f32::consts::PI / rate;
        for (got, want) in at(half_period).into_iter().zip(mid) {
            assert!(
                (got - want).abs() < 1e-5,
                "half-period channel {got} != {want}"
            );
        }

        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(at(t), base, "non-finite t {t} should return base tint");
        }

        let period = std::f32::consts::TAU / rate;
        for t in [0.05_f32, 0.2, 0.5] {
            let a = at(t);
            let b = at(t + period);
            for c in 0..3 {
                assert!(
                    (b[c] - a[c]).abs() < 1e-4,
                    "not periodic at t {t}, channel {c}: {} vs {}",
                    a[c],
                    b[c]
                );
            }
        }

        for i in 0..100 {
            let t = period * i as f32 / 99.0;
            let tint = at(t);
            for c in 0..3 {
                assert!(tint[c].is_finite(), "non-finite at t {t}, channel {c}");
                let lo = base[c].min(crest[c]) - 1e-5;
                let hi = base[c].max(crest[c]) + 1e-5;
                assert!(
                    tint[c] >= lo && tint[c] <= hi,
                    "out of bounds at t {t}, channel {c}: {}",
                    tint[c]
                );
            }
            assert_eq!(tint, at(t), "non-deterministic at t {t}");
        }
    }

    #[test]
    fn screenshot_toast_color_at_composes_tint_and_alpha_guards() {
        let base = SCREENSHOT_TOAST_RGB;
        let crest = SCREENSHOT_TOAST_TINT_CREST_RGB;
        let crest_t = std::f32::consts::FRAC_PI_2 / 6.0;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / 6.0;
        let alphas = [0.0_f32, 0.5, 1.0, 2.0, -1.0, f32::NAN, f32::INFINITY];
        let times = [0.0_f32, crest_t, trough_t, f32::NAN, f32::INFINITY];

        for alpha in alphas {
            for t in times {
                let c = screenshot_toast_color_at(alpha, t).to_srgba();
                let tint = screenshot_toast_tint_at(t);
                for (got, want) in [c.red, c.green, c.blue].into_iter().zip(tint) {
                    assert!(
                        (got - want).abs() < 1e-5,
                        "alpha {alpha}, t {t}: channel {got} != {want}"
                    );
                }
                if !t.is_finite() {
                    for (got, want) in [c.red, c.green, c.blue].into_iter().zip(base) {
                        assert!(
                            (got - want).abs() < 1e-5,
                            "non-finite t {t}: channel {got} != {want}"
                        );
                    }
                }
                let expected_alpha = screenshot_toast_color(alpha).to_srgba().alpha;
                assert!(
                    (c.alpha - expected_alpha).abs() < 1e-6,
                    "alpha {alpha}, t {t}: alpha {} != {expected_alpha}",
                    c.alpha
                );
                if !alpha.is_finite() || alpha < 0.0 {
                    assert_eq!(c.alpha, 0.0, "alpha guard failed for {alpha}");
                }
                if alpha == 2.0 {
                    assert!(
                        (c.alpha - 1.0).abs() < 1e-6,
                        "alpha 2.0 should clamp to 1.0, got {}",
                        c.alpha
                    );
                }
                for ch in [c.red, c.green, c.blue, c.alpha] {
                    assert!(ch.is_finite(), "non-finite channel {ch}");
                    assert!((0.0..=1.0).contains(&ch), "channel out of range: {ch}");
                }
                let again = screenshot_toast_color_at(alpha, t).to_srgba();
                assert_eq!(c, again, "non-deterministic at alpha {alpha}, t {t}");
            }
        }

        let crest_color = screenshot_toast_color_at(1.0, crest_t).to_srgba();
        for (got, want) in [crest_color.red, crest_color.green, crest_color.blue]
            .into_iter()
            .zip(crest)
        {
            assert!((got - want).abs() < 1e-5, "crest channel {got} != {want}");
        }
        assert!((crest_color.alpha - 1.0).abs() < 1e-6);
    }

    #[test]
    fn screenshot_toast_pulse_breath_eased_matches_legacy_and_bounds() {
        use std::f32::consts::{PI, TAU};

        let min = SCREENSHOT_TOAST_PULSE_MIN;
        let rate = SCREENSHOT_TOAST_PULSE_RAD_PER_S;
        let crest_t = 0.5 * PI / rate;
        let trough_t = 1.5 * PI / rate;
        let crossings = [0.0_f32, PI / rate];

        // Zero, negative, NaN and infinite timers stay hidden exactly.
        for timer in [0.0_f32, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for t in [0.0_f32, crest_t, trough_t, 0.13, f32::NAN] {
                assert_eq!(
                    screenshot_toast_pulse_alpha_breath_eased(timer, t),
                    0.0,
                    "timer {timer}, t {t}"
                );
            }
        }

        for timer in [SCREENSHOT_TOAST_S, 0.2, 0.05] {
            let base = screenshot_toast_alpha_eased(timer);
            assert!(base > 0.0, "active timer {timer} must have positive base");

            // Crest, trough and crossings match the legacy raw-phase helper.
            for t in [crest_t, trough_t, crossings[0], crossings[1]] {
                let eased = screenshot_toast_pulse_alpha_breath_eased(timer, t);
                let legacy = screenshot_toast_pulse_alpha_eased(timer, t);
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "timer {timer}, t {t}: eased {eased} != legacy {legacy}"
                );
                assert!(eased.is_finite());
                assert!(eased >= base * min - 1e-6 && eased <= base + 1e-6);
            }

            // Upper shoulder (w > 0.5): smoothstep leads the raw phase.
            let upper_t = crest_t * 0.5;
            let upper_eased = screenshot_toast_pulse_alpha_breath_eased(timer, upper_t);
            let upper_legacy = screenshot_toast_pulse_alpha_eased(timer, upper_t);
            assert!(
                upper_eased > upper_legacy,
                "timer {timer}: upper shoulder {upper_eased} <= legacy {upper_legacy}"
            );
            assert!(upper_eased <= base + 1e-6, "upper shoulder above base");

            // Lower shoulder (w < 0.5): smoothstep trails the raw phase.
            let lower_t = 7.0 * PI / (4.0 * rate);
            let lower_eased = screenshot_toast_pulse_alpha_breath_eased(timer, lower_t);
            let lower_legacy = screenshot_toast_pulse_alpha_eased(timer, lower_t);
            assert!(
                lower_eased < lower_legacy,
                "timer {timer}: lower shoulder {lower_eased} >= legacy {lower_legacy}"
            );
            assert!(
                lower_eased >= base * min - 1e-6,
                "timer {timer}: lower shoulder below trough"
            );

            // Non-finite t falls back to tt = 0 (midpoint), matching legacy.
            for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let eased = screenshot_toast_pulse_alpha_breath_eased(timer, t);
                let legacy = screenshot_toast_pulse_alpha_eased(timer, t);
                let expected = base * (min + (1.0 - min) * 0.5);
                assert!(
                    (eased - legacy).abs() < 1e-6,
                    "timer {timer}, non-finite t {t}: {eased} vs {legacy}"
                );
                assert!(
                    (eased - expected).abs() < 1e-6,
                    "timer {timer}, non-finite t {t}: {eased} vs midpoint {expected}"
                );
            }

            // Periodicity with TAU / rate.
            let period = TAU / rate;
            for t in [0.05_f32, 0.2, 0.31] {
                let a = screenshot_toast_pulse_alpha_breath_eased(timer, t);
                let b = screenshot_toast_pulse_alpha_breath_eased(timer, t + period);
                assert!(
                    (a - b).abs() < 1e-4,
                    "timer {timer}: not periodic at t {t}: {a} vs {b}"
                );
            }

            // Sweep t across 0..=100: bounded, finite, deterministic bits.
            for i in 0..=200 {
                let t = i as f32 * 0.5;
                let alpha = screenshot_toast_pulse_alpha_breath_eased(timer, t);
                assert!(alpha.is_finite(), "timer {timer}, t {t}: non-finite");
                assert!(
                    alpha >= base * min - 1e-6,
                    "timer {timer}, t {t}: {alpha} below trough {}",
                    base * min
                );
                assert!(
                    alpha <= base + 1e-6,
                    "timer {timer}, t {t}: {alpha} above base {base}"
                );
                assert_eq!(
                    alpha.to_bits(),
                    screenshot_toast_pulse_alpha_breath_eased(timer, t).to_bits(),
                    "timer {timer}, t {t}: non-deterministic"
                );
            }
        }
    }

    #[test]
    fn screenshot_toast_tint_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::{PI, TAU};

        let base = SCREENSHOT_TOAST_RGB;
        let crest = SCREENSHOT_TOAST_TINT_CREST_RGB;
        let rate = SCREENSHOT_TOAST_PULSE_RAD_PER_S;
        let crest_t = 0.5 * PI / rate;
        let trough_t = 1.5 * PI / rate;
        let half_period = PI / rate;

        // Non-finite t returns the base tint exactly.
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                screenshot_toast_tint_at_eased(t),
                base,
                "non-finite t {t} should return base tint"
            );
        }

        // Crest, trough and crossings match legacy per channel.
        let checks: [(f32, &str); 4] = [
            (crest_t, "crest"),
            (trough_t, "trough"),
            (0.0, "t=0 crossing"),
            (half_period, "half-period crossing"),
        ];
        for (t, label) in checks {
            let eased = screenshot_toast_tint_at_eased(t);
            let legacy = screenshot_toast_tint_at(t);
            for c in 0..3 {
                assert!(
                    (eased[c] - legacy[c]).abs() < 1e-6,
                    "{label} channel {c}: eased {} != legacy {}",
                    eased[c],
                    legacy[c]
                );
            }
        }
        // Crest, trough and t=0 endpoints explicitly.
        for (got, want) in screenshot_toast_tint_at_eased(crest_t)
            .into_iter()
            .zip(crest)
        {
            assert!((got - want).abs() < 1e-5, "crest channel {got} != {want}");
        }
        for (got, want) in screenshot_toast_tint_at_eased(trough_t)
            .into_iter()
            .zip(base)
        {
            assert!((got - want).abs() < 1e-5, "trough channel {got} != {want}");
        }
        let mid = [0.8_f32, 1.0, 0.86];
        for (got, want) in screenshot_toast_tint_at_eased(0.0).into_iter().zip(mid) {
            assert!((got - want).abs() < 1e-5, "t=0 channel {got} != {want}");
        }

        // Upper shoulder (w > 0.5): smoothstep leads legacy but stays <= crest.
        let upper_t = crest_t * 0.5;
        let upper_eased = screenshot_toast_tint_at_eased(upper_t);
        let upper_legacy = screenshot_toast_tint_at(upper_t);
        for c in 0..3 {
            assert!(
                upper_eased[c] >= upper_legacy[c] - 1e-6,
                "upper shoulder channel {c}: {} < legacy {}",
                upper_eased[c],
                upper_legacy[c]
            );
            assert!(
                upper_eased[c] <= crest[c].max(base[c]) + 1e-6,
                "upper shoulder channel {c}: {} above crest",
                upper_eased[c]
            );
        }
        assert!(
            (upper_eased[0] - upper_legacy[0]).abs() > 1e-4,
            "expected smoothstep shoulder to differ from raw phase"
        );

        // Lower shoulder (w < 0.5): smoothstep trails legacy but stays >= base.
        let lower_t = 7.0 * PI / (4.0 * rate);
        let lower_eased = screenshot_toast_tint_at_eased(lower_t);
        let lower_legacy = screenshot_toast_tint_at(lower_t);
        for c in 0..3 {
            assert!(
                lower_eased[c] <= lower_legacy[c] + 1e-6,
                "lower shoulder channel {c}: {} > legacy {}",
                lower_eased[c],
                lower_legacy[c]
            );
            assert!(
                lower_eased[c] >= base[c].min(crest[c]) - 1e-6,
                "lower shoulder channel {c}: {} below base",
                lower_eased[c]
            );
        }
        assert!(
            (lower_eased[0] - lower_legacy[0]).abs() > 1e-4,
            "expected smoothstep shoulder to differ from raw phase"
        );

        // Periodicity and sweep across 0..=100: bounded, finite, deterministic.
        let period = TAU / rate;
        for t in [0.05_f32, 0.2, 0.5] {
            let a = screenshot_toast_tint_at_eased(t);
            let b = screenshot_toast_tint_at_eased(t + period);
            for c in 0..3 {
                assert!(
                    (a[c] - b[c]).abs() < 1e-4,
                    "not periodic at t {t}, channel {c}: {} vs {}",
                    a[c],
                    b[c]
                );
            }
        }
        for i in 0..=200 {
            let t = i as f32 * 0.5;
            let tint = screenshot_toast_tint_at_eased(t);
            for c in 0..3 {
                assert!(tint[c].is_finite(), "non-finite at t {t}, channel {c}");
                let lo = base[c].min(crest[c]) - 1e-6;
                let hi = base[c].max(crest[c]) + 1e-6;
                assert!(
                    tint[c] >= lo && tint[c] <= hi,
                    "out of bounds at t {t}, channel {c}: {}",
                    tint[c]
                );
            }
            // Deterministic repeat (bit-identical).
            assert_eq!(
                tint,
                screenshot_toast_tint_at_eased(t),
                "non-deterministic at t {t}"
            );
        }
    }

    #[test]
    fn screenshot_toast_color_eased_and_runtime_composition() {
        use std::f32::consts::{PI, TAU};

        let base = SCREENSHOT_TOAST_RGB;
        let rate = SCREENSHOT_TOAST_PULSE_RAD_PER_S;
        let crest_t = 0.5 * PI / rate;
        let trough_t = 1.5 * PI / rate;
        let crossing_t = PI / rate;
        let alphas = [0.0_f32, 0.3, 0.65, 1.0, -0.5, 1.5, f32::NAN];
        let times = [
            0.0_f32,
            crest_t,
            trough_t,
            crossing_t,
            crest_t * 0.5,
            f32::NAN,
            f32::INFINITY,
        ];

        for alpha in alphas {
            for t in times {
                let c = screenshot_toast_color_at_eased(alpha, t).to_srgba();
                let tint = screenshot_toast_tint_at_eased(t);
                let legacy = screenshot_toast_color_at(alpha, t).to_srgba();
                for (got, want) in [c.red, c.green, c.blue].into_iter().zip(tint) {
                    assert!(
                        (got - want).abs() < 1e-5,
                        "alpha {alpha}, t {t}: channel {got} != eased tint {want}"
                    );
                }
                assert!(
                    (c.alpha - legacy.alpha).abs() < 1e-6,
                    "alpha {alpha}, t {t}: alpha {} != legacy {}",
                    c.alpha,
                    legacy.alpha
                );
                if !t.is_finite() {
                    for (got, want) in [c.red, c.green, c.blue].into_iter().zip(base) {
                        assert!(
                            (got - want).abs() < 1e-5,
                            "non-finite t {t}: channel {got} != base {want}"
                        );
                    }
                }
                if !alpha.is_finite() || alpha < 0.0 {
                    assert_eq!(c.alpha, 0.0, "alpha guard failed for {alpha}");
                }
                if alpha == 1.5 {
                    assert!(
                        (c.alpha - 1.0).abs() < 1e-6,
                        "alpha 1.5 should clamp to 1.0, got {}",
                        c.alpha
                    );
                }
                for ch in [c.red, c.green, c.blue, c.alpha] {
                    assert!(ch.is_finite(), "non-finite channel {ch}");
                    assert!((0.0..=1.0).contains(&ch), "channel out of range: {ch}");
                }
                let again = screenshot_toast_color_at_eased(alpha, t).to_srgba();
                assert_eq!(c, again, "non-deterministic at alpha {alpha}, t {t}");

                // Parity with the legacy raw-phase colour at peaks/crossings.
                if t == 0.0 || t == crest_t || t == trough_t || t == crossing_t {
                    for (got, want) in [c.red, c.green, c.blue, c.alpha].into_iter().zip([
                        legacy.red,
                        legacy.green,
                        legacy.blue,
                        legacy.alpha,
                    ]) {
                        assert!(
                            (got - want).abs() < 1e-5,
                            "legacy parity at alpha {alpha}, t {t}: {got} != {want}"
                        );
                    }
                }
            }
        }

        // Runtime composition: color_at_eased(pulse_alpha_breath_eased(timer, t), t).
        let period = TAU / rate;
        let active_timers = [SCREENSHOT_TOAST_S, 0.2, 0.05];
        for timer in active_timers {
            let base_alpha = screenshot_toast_alpha_eased(timer);
            for i in 0..=100 {
                let t = i as f32 * 3.7;
                let alpha = screenshot_toast_pulse_alpha_breath_eased(timer, t);
                let c = screenshot_toast_color_at_eased(alpha, t).to_srgba();
                let tint = screenshot_toast_tint_at_eased(t);
                assert!(
                    (c.alpha - alpha).abs() < 1e-6,
                    "timer {timer}, t {t}: alpha {} != pulse {alpha}",
                    c.alpha
                );
                for (got, want) in [c.red, c.green, c.blue].into_iter().zip(tint) {
                    assert!(
                        (got - want).abs() < 1e-5,
                        "timer {timer}, t {t}: channel {got} != eased tint {want}"
                    );
                }
                for ch in [c.red, c.green, c.blue, c.alpha] {
                    assert!(ch.is_finite(), "timer {timer}, t {t}: non-finite {ch}");
                    assert!(
                        (0.0..=1.0).contains(&ch),
                        "timer {timer}, t {t}: channel {ch} out of range"
                    );
                }
                assert!(
                    c.alpha <= base_alpha + 1e-6,
                    "timer {timer}, t {t}: alpha {} above envelope {base_alpha}",
                    c.alpha
                );
                assert!(
                    c.alpha >= base_alpha * SCREENSHOT_TOAST_PULSE_MIN - 1e-6,
                    "timer {timer}, t {t}: alpha {} below trough",
                    c.alpha
                );
                let again = screenshot_toast_color_at_eased(alpha, t).to_srgba();
                assert_eq!(c, again, "timer {timer}, t {t}: non-deterministic");
            }

            // Runtime composition matches per-channel tint/legacy at peaks.
            for t in [crest_t, trough_t, 0.0, crossing_t] {
                let alpha = screenshot_toast_pulse_alpha_breath_eased(timer, t);
                let c = screenshot_toast_color_at_eased(alpha, t).to_srgba();
                let legacy = screenshot_toast_color_at(alpha, t).to_srgba();
                for (got, want) in [c.red, c.green, c.blue, c.alpha].into_iter().zip([
                    legacy.red,
                    legacy.green,
                    legacy.blue,
                    legacy.alpha,
                ]) {
                    assert!(
                        (got - want).abs() < 1e-5,
                        "timer {timer}, t {t}: legacy parity {got} != {want}"
                    );
                }
            }

            // Periodicity of the composed runtime colour.
            for t in [0.05_f32, 0.2, 0.53] {
                let a = screenshot_toast_color_at_eased(
                    screenshot_toast_pulse_alpha_breath_eased(timer, t),
                    t,
                )
                .to_srgba();
                let b = screenshot_toast_color_at_eased(
                    screenshot_toast_pulse_alpha_breath_eased(timer, t + period),
                    t + period,
                )
                .to_srgba();
                for (got, want) in [a.red, a.green, a.blue, a.alpha]
                    .into_iter()
                    .zip([b.red, b.green, b.blue, b.alpha])
                {
                    assert!(
                        (got - want).abs() < 1e-4,
                        "timer {timer}, t {t}: not periodic {got} vs {want}"
                    );
                }
            }
        }
    }
}
