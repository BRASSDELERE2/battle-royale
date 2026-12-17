//! Main menu, settings and credits screens (plan milestone 8 polish).
//!
//! Bevy 0.20 UI notes (verified against registry sources
//! `bevy_ui-0.20.1`, `bevy_ui_widgets-0.20.1` and the
//! `examples/ui/widgets/button.rs` example): the classic
//! `bevy_ui::Button`/`Interaction` pair is deprecated in 0.20 in favour of
//! the headless `bevy::ui_widgets::Button` widget, which tracks
//! `Pressed`/`Hovered` itself and fires an `Activate` event on a completed
//! click. This module uses that modern widget with per-button observers
//! (`On<Activate>`), plain `Node`/`Text`/`TextFont` styling like the HUD,
//! and no deprecated types. The client's `ui` feature already enables
//! `bevy_ui_widgets` + picking (see `crates/client/Cargo.toml` and
//! bevy 0.20.1's `ui` feature), and `DefaultPlugins` registers the
//! button/picking plugins.
//!
//! Flow: Play hides the menu (`screen = Hidden`, `play_pressed = true`);
//! `game.rs` then sends one reliable `Ready` (see `menu_ready_tick` there)
//! and the server's `LobbyUpdate` events, handled in `game.rs::net_recv`,
//! fill in the lobby counts shown by [`MenuState::lobby_status_line`]. While
//! any menu
//! screen is up, this module forces the cursor visible/unlocked and
//! clears `CameraState::locked`, so the buttons are clickable; clicking
//! Play therefore does *not* lock the pointer itself - the next left
//! click re-locks via `game.rs::camera_input`, which is gated on
//! `screen == Hidden`.
//!
//! Navigation: mouse (click/hover) plus keyboard and gamepad - ↑/↓ (or ←/→
//! on a settings row) moves the selection, Enter/Space activates, Esc goes
//! back. On a controller the D-pad Up/Down moves the selection, D-pad
//! Left/Right adjusts a settings row, South (A) activates and East (B) goes
//! back. The selected row is gold-highlighted by `style_menu_buttons`;
//! mouse, keyboard and gamepad all funnel into [`MenuAction`] so there is
//! one apply+save path ([`handle_menu_action`]). Pointer hover plays the
//! soft `SfxEvent::UiHover` tick, and ArrowUp/ArrowDown (or D-pad Up/Down)
//! selection changes in [`menu_keyboard`] play the same tick when the
//! selected row actually changes (wraps included; silent on single-row
//! screens, screen-change resets and non-navigation inputs).
//! On Settings, keyboard ArrowLeft/ArrowRight only adjust value rows 0..=12
//! (guarded by [`menu_arrow_row_allowed`], which delegates the Settings row
//! check to [`gamepad_adjust_row_allowed`]): Reset (row 13) and Back (row
//! 14) never fire from a stray arrow and require Enter/Space confirm (Back
//! also accepts Esc). On Main, Credits and Controls the arrow keys keep
//! their existing row-activation shortcuts. Gamepad D-pad Left/Right keeps
//! its stricter Settings-only rule ([`gamepad_adjust_row_allowed`] /
//! [`gamepad_adjust_allowed`]) and never activates a row or triggers Back
//! on Main, Credits or Controls. Enter/Space/ArrowLeft/ArrowRight or gamepad
//! South/D-pad Left/Right activations play the classic `UiClick` just like
//! pointer clicks whenever they resolve to a real [`MenuAction`] (at most
//! once per frame); Esc/East/Back shortcuts stay silent.
//!
//! Settings persistence: [`PersistedSettings`] (RON, via the workspace
//! `ron`/`serde` deps - no new crates) is loaded in [`install`] *before*
//! the first `Update`, i.e. before render.rs's adapter probe can pick a
//! preset, and applied to `QualitySettings`/`AudioSettings`/the primary
//! window. Explicit quality choices pin the probe off
//! (`adapter_resolved = true`); `Auto` leaves the probe free and the
//! settle-pin in [`sync_quality_with_user`] re-applies an explicit AA /
//! render-scale after the probe resolves. Every settings change (menu
//! rows and the in-game F2-F8 graphics/audio hotkeys alike) is written back immediately;
//! when both live quality settings and persisted settings are present, the
//! Settings header also shows the live F4 CAS, F5 wireframe and F6 fog state
//! via [`settings_live_hotkey_line`] alongside quality, AA, render scale,
//! resolution, the live world FOV via [`settings_live_fov_text`], the live
//! F7 mute state via [`settings_live_audio_text`] (`mute on`/`mute off`) and
//! the live F8 audio-debug gizmos state via [`settings_live_debug_text`]
//! (`gizmos on`/`gizmos off`);
//! F11 toggles borderless fullscreen/windowed on every screen (including
//! while the menu is `Hidden`) and saves the settings right away.
//! A missing or corrupt file falls back to defaults without panicking.
//! Path: `$BR_SETTINGS_PATH`, else `$XDG_CONFIG_HOME/battle-royale/
//! settings.ron` (or `~/.config/...`), else `./settings.ron`.
//!
//! Presentation (Minecraft-style, all original/procedural - no Mojang
//! assets): tiled procedural dirt backdrop + dark overlay (the live
//! world camera is owned by game.rs, so no panorama pan here), huge
//! shadowed wordmark, angled pulsing yellow splash picked per open and
//! re-rolled on every return to the main menu (`next_splash` /
//! `reroll_splash_on_main_open`), whose pulse scale comes from the pure
//! guarded cubic-smoothstep-eased `splash_pulse_scale_eased` helper (wired
//! into `pulse_splash`) with public `SPLASH_PULSE_AMP` /
//! `SPLASH_PULSE_RAD_PER_S` constants (non-finite time falls back to rest
//! scale 1.0); the legacy raw `splash_pulse_scale` helper stays unchanged for
//! compatibility and tests; its colour now also breathes in
//! sync from classic splash yellow (`SPLASH_TINT_BASE_RGB`) at the scale
//! trough to a paler, brighter sunlit gold (`SPLASH_TINT_CREST_RGB`) at
//! the crest via the pure smoothstep-eased `splash_pulse_tint_eased` helper
//! (non-finite time falls back to the base tint; legacy raw
//! `splash_pulse_tint` unchanged for compatibility/tests); its -14 degree
//! tilt also sways gently in sync with the same eased phase via the pure
//! `splash_pulse_rotation_deg_eased` helper and the `SPLASH_BASE_ROT_DEG` /
//! `SPLASH_ROT_AMP_DEG` constants (upright at the crest, flatter at the
//! trough; non-finite time falls back to the resting -14 degree tilt; legacy
//! raw `splash_pulse_rotation_deg` unchanged for compatibility/tests); in
//! sync with the same eased phase the splash also floats gently up and down
//! via the pure `splash_pulse_bob_px_eased` helper and the `SPLASH_BOB_AMP_PX`
//! constant (2 px up at the pulse crest, 2 px down at the trough, 0 at zero
//! crossings; non-finite time falls back to rest 0 px; legacy raw
//! `splash_pulse_bob_px` unchanged for compatibility/tests; the easing weight
//! comes from the pure guarded `splash_breath_weight_eased` helper, a cubic
//! smoothstep with zero slope at crest/trough and faster shoulders), written to the
//! splash `UiTransform.translation` y as `-bob` since screen Y grows
//! downward, while the wordmark's text colour also breathes gently from a
//! calm silver-white trough (`WORDMARK_TINT_BASE_RGB`) to a pure white
//! crest (`WORDMARK_TINT_CREST_RGB`) at `WORDMARK_BREATH_RAD_PER_S` (1.4
//! rad/s, ~4.5 s per cycle) via the pure guarded cubic-smoothstep-eased
//! `wordmark_tint_eased(t)` / `wordmark_color_eased(t)` helpers (zero slope
//! at the crest and trough, faster shoulders; non-finite time falls back to
//! the base tint; `t = 0` sits at the midpoint 0.95, 0.95, 0.96), written to
//! the wordmark `TextColor` per frame in `pulse_wordmark` only when it
//! changed; the legacy raw `wordmark_tint` / `wordmark_color` helpers stay
//! unchanged for compatibility and tests; in sync with that tint breath the
//! wordmark also gently breathes its scale via the pure guarded
//! cubic-smoothstep-eased `wordmark_breath_scale_eased(t)` helper (`1.0 +
//! WORDMARK_BREATH_SCALE_AMP * (2 * e - 1)` with the smoothstep-eased phase
//! weight `e`, `WORDMARK_BREATH_SCALE_AMP = 0.025`, so 0.975 at the trough to
//! 1.025 at the crest, non-finite time falls back to 1.0 exactly, periodic
//! with `TAU / 1.4` ~4.5 s, positive, finite, deterministic; legacy raw
//! `wordmark_breath_scale` unchanged for compatibility/tests), written to the
//! wordmark `UiTransform.scale` in `pulse_wordmark` only when it changed;
//! translation and rotation stay untouched; the main-menu footer controls
//! hint text (`footer_hint_text`) also
//! breathes its `TextColor` from the muted grey trough
//! (`FOOTER_HINT_TINT_BASE_RGB`, 0.65, 0.65, 0.68) to a brighter, slightly
//! cooler grey crest (`FOOTER_HINT_TINT_CREST_RGB`, 0.82, 0.84, 0.90) at
//! `FOOTER_HINT_BREATH_RAD_PER_S` (1.75 rad/s, ~3.6 s per cycle, distinct
//! from the wordmark's 1.4 rad/s) via the pure guarded cubic-smoothstep-eased
//! `footer_hint_tint_eased(t)` / `footer_hint_color_eased(t)` helpers
//! (non-finite time falls back to the base tint; `t = 0` sits at the midpoint
//! 0.735, 0.745, 0.79; legacy raw `footer_hint_tint` / `footer_hint_color`
//! unchanged for compatibility/tests), written to the
//! hint `TextColor` per frame in `pulse_footer_hint` only when it changed;
//! in sync with that tint breath the hint also gently bobs upward via the
//! pure guarded cubic-smoothstep-eased `footer_hint_bob_px_eased(t)` helper
//! (`FOOTER_HINT_BOB_PX * e` with the smoothstep-eased phase weight `e`,
//! `FOOTER_HINT_BOB_PX = 1.5`, 0..=1.5 px: 0 at the tint trough cresting to
//! 1.5 px at the tint crest, non-finite time -> 0.0 exactly, periodic with
//! `TAU / 1.75` ~3.6 s, finite and deterministic; legacy raw
//! `footer_hint_bob_px` unchanged for compatibility/tests), written to the
//! hint `UiTransform.translation = Val2::new(Val::Px(0.0), Val::Px(-bob))`
//! (negative Y = upward on screen) in `pulse_footer_hint` only when changed;
//! translation x, scale and rotation stay at rest and the tint breath is
//! unchanged; the full-screen dark warm overlay behind the menu content
//! (`MenuBackdropOverlay`) also breathes its alpha around
//! `MENU_BACKDROP_ALPHA_BASE` (0.40) by plus/minus `MENU_BACKDROP_BREATH_AMP`
//! (0.05) at `MENU_BACKDROP_BREATH_RAD_PER_S` (0.9 rad/s, ~6.98 s per cycle,
//! `TAU / 0.9`) via the pure guarded cubic-smoothstep-eased
//! `menu_backdrop_alpha_eased(t)` / `menu_backdrop_color_eased(t)` helpers
//! (zero slope at the alpha crest and trough, faster shoulders; non-finite
//! time falls back to base alpha 0.40 exactly; alpha bounded 0.35..=0.45,
//! always positive, periodic and deterministic; RGB fixed at
//! `[0.03, 0.02, 0.015]`; legacy raw `menu_backdrop_alpha` /
//! `menu_backdrop_color` unchanged for compatibility/tests and still used by
//! the static spawn colour), written to the overlay
//! `BackgroundColor` per frame in `breathe_menu_backdrop` only when it
//! changed,
//! stone-bevel buttons (2px black border, light top/dark bottom bevel
//! strips, blue-grey hover, inset pressed, subtle `UiTransform` scale pop
//! on hover/keyboard-selection and dip on press, with the active hovered or
//! keyboard-selected unpressed button also gently breathing around its
//! hover scale via the pure guarded cubic-smoothstep-eased
//! `menu_button_pulse_scale_eased(t)` /
//! `menu_button_animated_scale_eased(...)` runtime helpers (0.98x..1.02x at
//! `MENU_BTN_PULSE_RAD_PER_S` = 4.0 rad/s; zero slope at the crest and
//! trough with faster shoulders, matching the legacy raw helpers at peaks
//! and crossings; inactive/rest/pressed buttons keep their exact static
//! scale); the same active hovered or
//! keyboard-selected unpressed button also nudges 4 px to the right via the
//! pure guarded `menu_button_nudge_px(active, selected, hovered, pressed)`
//! helper (`MENU_BTN_HOVER_NUDGE_PX = 4.0`), written as
//! `UiTransform.translation = Val2::new(Val::Px(nudge), Val::Px(0.0))` only
//! when changed, while pressed, resting and inactive buttons return exactly
//! 0 px and scale/fill/label pulses stay unchanged; the same active hovered or
//! keyboard-selected unpressed button's blue-grey fill also breathes in
//! sync from `MENU_BTN_HOVER_RGB` (0.52, 0.57, 0.69) at the pulse trough to
//! a brighter `MENU_BTN_HOVER_CREST_RGB` (0.64, 0.70, 0.84) at the crest via
//! the pure guarded cubic-smoothstep-eased `menu_button_pulse_color_eased(t)`
//! helper (non-finite time falls back to the base hover colour; t = 0
//! midpoint 0.58, 0.635, 0.765) and `menu_button_color_at_eased(...)`,
//! while pressed, resting and inactive buttons keep their exact `btn_color`
//! values; the same button's label
//! text also warms in sync from its spawn colour toward the warm
//! sunlit-cream crest `MENU_BTN_LABEL_CREST_RGB` (1.0, 0.93, 0.76) via the
//! pure guarded cubic-smoothstep-eased
//! `menu_button_label_pulse_color_eased(base, t)` /
//! `menu_button_label_color_at_eased(base, active, selected, hovered,
//! pressed, t)` helpers (non-finite time returns the base colour; eased
//! weight from sin(t * 4.0); t = 0 midpoint 1.0, 0.965, 0.88 for a white
//! base; alpha preserved; per-channel bounded between base and crest), written
//! per frame in `style_menu_button_labels` only when it changed, while
//! pressed, resting and inactive buttons keep their exact spawn label
//! colour; the legacy raw `menu_button_pulse_scale`,
//! `menu_button_pulse_color`, `menu_button_animated_scale`,
//! `menu_button_color_at`, `menu_button_label_pulse_color` and
//! `menu_button_label_color_at` helpers stay unchanged for compatibility
//! and tests, UiClick sound
//! on pointer
//! activation and on Enter/Space/ArrowLeft/ArrowRight keyboard activations
//! (Esc stays silent), soft UiHover tick on pointer entry and on keyboard
//! row moves), corner footer
//! (version bottom-left, hints bottom-right).
//!
//! Screenshot aid: `BR_MENU_SCREEN=settings|credits|controls` starts on
//! that screen (combined with `BR_SCREENSHOT` in main.rs to capture it).
//! The Controls screen lists the active [`KeyBindings`] (read-only; no
//! rebinding here) and returns to Main via Back / Esc like Settings.
//!
//! Wiring: `menu::install(&mut app);` in `main.rs` module wiring block.

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image as BevyImage, ImageAddressMode, ImageSampler};
use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::widget::{ImageNode, NodeImageMode, TextShadow};
use bevy::ui::{BorderColor, Pressed};
use bevy::ui_widgets::{Activate, Button as UiButton};
use bevy::window::{CursorGrabMode, CursorOptions, MonitorSelection, PrimaryWindow, WindowMode};
use serde::{Deserialize, Serialize};
use shared::QualityPreset;
use std::path::{Path, PathBuf};

use crate::audio::{AudioBus, AudioSettings, AudioStats};
use crate::game::KeyBindings;
use crate::render::{AaMode, QualitySettings};

/// Which menu screen is showing. `Hidden` = in game (no panel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuScreen {
    #[default]
    Main,
    Settings,
    Credits,
    Controls,
    Hidden,
}

/// Lines shown by the Controls screen, derived from the live
/// [`KeyBindings`] resource so the panel always matches what the game
/// actually reads, including the fixed in-game graphics/screenshot
/// hotkeys (F2 quality, F3 AA, F4 CAS, F5 wireframe, F6 fog, F7 mute,
/// F8 audio debug, F10 HUD, F11 fullscreen, F12 screenshot) and the
/// fixed gamepad gameplay actions matching `game.rs` (RT fire, LT grapple,
/// LB sprint, X reload, Y loot pickup, D-pad Left/Right weapon cycle), plus
/// the fixed gamepad menu
/// navigation line (D-pad navigate, Left/Right adjust, A select, B back)
/// and the fixed gamepad utility actions line matching the HUD in `hud.rs`
/// (hold Select for the scoreboard, press Start to toggle the help
/// overlay). The mouse pointer line also notes that gamepad A locks and
/// recaptures the pointer. Gamepad labels follow the Bevy/gilrs button
/// names used in `game.rs`: RightTrigger is RT (fire), LeftTrigger is LT
/// (grapple) and LeftTrigger2 is LB (sprint). Fixed-order, deterministic,
/// one entry per display line (never empty); read-only (no rebinding UI
/// yet).
pub fn controls_lines(b: &KeyBindings) -> Vec<String> {
    vec![
        format!(
            "Move: {:?} / {:?} / {:?} / {:?}",
            b.forward, b.back, b.left, b.right
        ),
        format!("Jump: {:?}", b.jump),
        format!("Slide: {:?}", b.slide),
        format!("Sprint: {:?}", b.sprint),
        format!("Grapple: RMB / {:?}", b.grapple_alt),
        "Fire: LMB".to_string(),
        format!("Reload: {:?}", b.reload),
        "Weapons: 1 / 2 / 3  (Q: previous, Wheel: cycle)".to_string(),
        "Pick up loot: E".to_string(),
        "Scoreboard: hold Tab".to_string(),
        format!("Debug: {:?}", b.debug),
        format!("Help: {:?}", b.help),
        "Mouse: click to lock / Esc to unlock  |  Gamepad: A locks".to_string(),
        "Gamepad: LeftStick move / RightStick look / RT fire / LT grapple / LB sprint / A jump / B slide".to_string(),
        "Gamepad actions: X reload / Y pick up / D-pad Left/Right cycle weapons".to_string(),
        "Gamepad menus: D-pad navigate / Left-Right adjust / A select / B back".to_string(),
        "Gamepad info: Select: scoreboard / Start: help".to_string(),
        "In-game keys: F2 quality / F3 AA / F4 CAS / F5 wireframe / F6 fog / F7 mute / F8 audio debug / F10 HUD / F11 fullscreen".to_string(),
        "Screenshot: F12".to_string(),
    ]
}

/// Compact list of the in-game graphics/audio hotkeys shown in the
/// Settings screen hint, in key order F2..F8: quality, AA, CAS, wireframe,
/// fog, mute, audio debug.
pub fn settings_hotkeys_hint() -> &'static str {
    "F2 preset / F3 AA / F4 CAS / F5 wireframe / F6 fog / F7 mute / F8 audio debug"
}

/// Single-line hint shown in the main menu footer: navigation keys plus the
/// F11 fullscreen toggle and the F12 screenshot key, prefixed with the network
/// protocol version, followed by a compact gamepad navigation segment (D-pad
/// navigate/adjust, A select, B back). Always single-line and deterministic.
pub fn footer_hint_text(protocol: u16) -> String {
    format!(
        "protocol v{protocol} | Up/Down navigate | Left/Right adjust | Enter select | Esc back | F11 fullscreen | F12 screenshot | Pad: D-pad navigate | A select | B back"
    )
}

/// Menu + lobby state shared with `game.rs`.
///
/// Lobby fields are written from the server's `LobbyUpdate` events in
/// `game.rs::net_recv`: `lobby_ready_count` becomes `ready.len()`,
/// `lobby_total` the server `total`, and `lobby_state`
/// 0=lobby / 1=countdown / 2=live / 3=ended. Before the first
/// `LobbyUpdate` they stay at their defaults and the status line shows
/// the plain waiting text.
#[derive(Resource, Debug, Clone)]
pub struct MenuState {
    pub screen: MenuScreen,
    pub play_pressed: bool,
    pub ready_sent: bool,
    pub lobby_ready_count: u32,
    pub lobby_total: u32,
    pub lobby_state: u8,
    /// Keyboard/mouse selection index within the current screen.
    pub selected: usize,
    /// Screen the selection was last reset for (change detection).
    pub seen_screen: MenuScreen,
    /// Set by the Quit action; consumed by [`quit_on_request`], which
    /// writes `AppExit::Success`.
    pub quit_requested: bool,
    /// Seed used for the next splash re-roll. `Default` starts at the
    /// fixed non-zero constant `0x9E37_79B9_7F4A_7C15`; the startup spawn
    /// keeps its own `SystemTime` seed, and every later return to the
    /// main menu advances from this seed via [`next_splash`].
    pub splash_seed: u64,
    /// Screen observed on the previous check, for splash transition
    /// detection in [`reroll_splash_on_main_open`]. Starts as
    /// `MenuScreen::Main`; `install` syncs it to the initial screen so
    /// startup never counts as a transition.
    pub splash_screen: MenuScreen,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            screen: MenuScreen::Main,
            play_pressed: false,
            ready_sent: false,
            lobby_ready_count: 0,
            lobby_total: 0,
            lobby_state: 0,
            selected: 0,
            seen_screen: MenuScreen::Main,
            quit_requested: false,
            splash_seed: 0x9E37_79B9_7F4A_7C15,
            splash_screen: MenuScreen::Main,
        }
    }
}

impl MenuState {
    /// One-line lobby status shown under the title / while waiting.
    pub fn lobby_status_line(&self) -> String {
        match self.lobby_state {
            1 => format!(
                "Match starting... ({}/{} ready) (F1 for net stats)",
                self.lobby_ready_count, self.lobby_total
            ),
            2 => "Match live (F1 for net stats)".to_string(),
            3 => "Match ended - press Play again (F1 for net stats)".to_string(),
            _ => {
                if self.lobby_total > 0 {
                    format!(
                        "Waiting for players... ({}/{} ready) (F1 for net stats)",
                        self.lobby_ready_count, self.lobby_total
                    )
                } else {
                    "Waiting for players... (F1 for net stats)".to_string()
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Persisted settings (RON file)
// ---------------------------------------------------------------------------

/// On-disk format version. Unknown *higher* versions are still read
/// field-by-field (`#[serde(default)]` fills gaps); version 0 (never
/// written by this code) resets to defaults.
pub const SETTINGS_VERSION: u32 = 1;

/// Quality preset choice as offered in the settings screen: `Auto` lets
/// render.rs's adapter probe pick, the rest pin an explicit preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum QualityChoice {
    #[default]
    Auto,
    Low,
    Medium,
    High,
}

impl QualityChoice {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Low, Self::Medium, Self::High];

    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }

    pub fn to_preset(self) -> Option<QualityPreset> {
        match self {
            Self::Auto => None,
            Self::Low => Some(QualityPreset::Low),
            Self::Medium => Some(QualityPreset::Medium),
            Self::High => Some(QualityPreset::High),
        }
    }

    pub fn from_preset(p: QualityPreset) -> Self {
        match p {
            QualityPreset::Low => Self::Low,
            QualityPreset::Medium => Self::Medium,
            QualityPreset::High => Self::High,
        }
    }

    /// Cycle through `ALL` (wrapping); `dir` is +1 (next) or -1 (prev).
    pub fn cycle(self, dir: i32) -> Self {
        let idx = Self::ALL.iter().position(|&c| c == self).unwrap_or(0) as i32;
        let n = Self::ALL.len() as i32;
        Self::ALL[((idx + dir).rem_euclid(n)) as usize]
    }
}

/// Particle/VFX density choice offered in the settings screen: `Auto`
/// follows the active quality preset's `vfx_density` (Low 0.5 / Medium
/// 0.75 / High 1.0); the rest pin an explicit multiplier over that
/// preset default. Read by `vfx::density` (the `BR_VFX_DENSITY` env
/// override still wins for screenshots/benches).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FxDensityChoice {
    #[default]
    Auto,
    Low,
    Medium,
    High,
}

impl FxDensityChoice {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Low, Self::Medium, Self::High];

    /// Value label shown on the Settings row.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Low => "50%",
            Self::Medium => "75%",
            Self::High => "100%",
        }
    }

    /// Explicit VFX density multiplier, or `None` for `Auto` (defer to
    /// the active quality preset).
    pub fn to_multiplier(self) -> Option<f32> {
        match self {
            Self::Auto => None,
            Self::Low => Some(0.5),
            Self::Medium => Some(0.75),
            Self::High => Some(1.0),
        }
    }

    /// Cycle through `ALL` (wrapping); `dir` is +1 (next) or -1 (prev).
    pub fn cycle(self, dir: i32) -> Self {
        let idx = Self::ALL.iter().position(|&c| c == self).unwrap_or(0) as i32;
        let n = Self::ALL.len() as i32;
        Self::ALL[((idx + dir).rem_euclid(n)) as usize]
    }
}

/// Mirror of `render::AaMode` for serde (render.rs has no serde derive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AaChoice {
    Off,
    Fsr1,
    Smaa,
    #[default]
    Taa,
    Fxaa,
}

impl AaChoice {
    pub fn from_mode(m: AaMode) -> Self {
        match m {
            AaMode::Off => Self::Off,
            AaMode::Fsr1 => Self::Fsr1,
            AaMode::Smaa => Self::Smaa,
            AaMode::Taa => Self::Taa,
            AaMode::Fxaa => Self::Fxaa,
        }
    }

    pub fn to_mode(self) -> AaMode {
        match self {
            Self::Off => AaMode::Off,
            Self::Fsr1 => AaMode::Fsr1,
            Self::Smaa => AaMode::Smaa,
            Self::Taa => AaMode::Taa,
            Self::Fxaa => AaMode::Fxaa,
        }
    }

    pub fn name(self) -> &'static str {
        self.to_mode().name()
    }

    /// Cycle Off → Fsr1 → Smaa → Taa → Fxaa (same order as
    /// `AaMode::next`), reversed for `dir = -1`.
    pub fn cycle(self, dir: i32) -> Self {
        let mut m = self.to_mode();
        if dir >= 0 {
            m = m.next();
        } else {
            // `AaMode` has no `prev`; step forward through the 5-cycle.
            for _ in 0..4 {
                m = m.next();
            }
        }
        Self::from_mode(m)
    }
}

/// Render-scale values offered in the settings screen. Preset scales
/// (0.70/0.85/1.0) sit between steps; cycling snaps to the nearest step.
pub const RENDER_SCALES: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
/// Window resolutions offered (physical pixels). Default: 1280x720,
/// matching main.rs's `WindowPlugin` primary window.
pub const RESOLUTIONS: [(u32, u32); 4] = [(1280, 720), (1600, 900), (1920, 1080), (2560, 1440)];

/// The RON-serialised settings file contents. Missing fields fall back
/// to [`Default`] field values, so a partial/hand-edited file still loads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedSettings {
    pub version: u32,
    pub quality: QualityChoice,
    /// `None` until the user (or F3) picks an AA mode - the adapter
    /// probe / preset default then decides.
    pub aa: Option<AaChoice>,
    /// `None` until the user (or a preset/F2) picks a render scale.
    pub render_scale: Option<f32>,
    pub fullscreen: bool,
    pub res_w: u32,
    pub res_h: u32,
    // Bus volumes are linear 0..1 sliders. Defaults mirror
    // `AudioSettings::competitive()` (audio.rs).
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
    pub ui: f32,
    pub ambience: f32,
    /// Mouse-look multiplier over game.rs's base `MOUSE_SENS`.
    pub mouse_sensitivity: f32,
    /// Base vertical/horizontal world camera FOV in degrees (60..=110,
    /// default 75). game.rs applies the sprint FOV kick on top of this.
    pub world_fov_deg: f32,
    /// VFX particle density: Auto follows the quality preset, the rest
    /// pin 50/75/100% (see [`FxDensityChoice`]).
    pub vfx_density: FxDensityChoice,
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            quality: QualityChoice::Auto,
            aa: None,
            render_scale: None,
            fullscreen: false,
            res_w: 1280,
            res_h: 720,
            master: 1.0,
            music: 0.25,
            sfx: 1.0,
            ui: 0.8,
            ambience: 0.35,
            mouse_sensitivity: 1.0,
            world_fov_deg: WORLD_FOV_DEFAULT_DEG,
            vfx_density: FxDensityChoice::Auto,
        }
    }
}

/// World camera base FOV bounds and step (degrees) exposed on the
/// Settings screen. The sprint FOV kick in game.rs adds on top.
pub const WORLD_FOV_MIN_DEG: f32 = 60.0;
pub const WORLD_FOV_MAX_DEG: f32 = 110.0;
pub const WORLD_FOV_DEFAULT_DEG: f32 = 75.0;
pub const WORLD_FOV_STEP_DEG: f32 = 5.0;

/// One Settings-screen FOV step: non-finite values fall back to the
/// default 75°, then `dir` moves in 5° steps clamped to 60..=110.
fn step_world_fov(cur: f32, dir: i32) -> f32 {
    let base = if cur.is_finite() {
        cur
    } else {
        WORLD_FOV_DEFAULT_DEG
    };
    (base + dir as f32 * WORLD_FOV_STEP_DEG).clamp(WORLD_FOV_MIN_DEG, WORLD_FOV_MAX_DEG)
}

fn clamp01_or(v: f32, default: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        default
    }
}

impl PersistedSettings {
    /// Bring every field into a sane range (hand-edited files can hold
    /// anything RON parses). Unknown version 0 resets to defaults.
    pub fn sanitize(&mut self) {
        if self.version == 0 {
            *self = Self::default();
            return;
        }
        self.version = SETTINGS_VERSION;
        if let Some(s) = self.render_scale {
            self.render_scale = Some(if s.is_finite() {
                s.clamp(0.5, 2.0)
            } else {
                1.0
            });
        }
        if self.res_w == 0 || self.res_h == 0 {
            self.res_w = 1280;
            self.res_h = 720;
        }
        self.res_w = self.res_w.clamp(320, 7680);
        self.res_h = self.res_h.clamp(200, 4320);
        let d = Self::default();
        self.master = clamp01_or(self.master, d.master);
        self.music = clamp01_or(self.music, d.music);
        self.sfx = clamp01_or(self.sfx, d.sfx);
        self.ui = clamp01_or(self.ui, d.ui);
        self.ambience = clamp01_or(self.ambience, d.ambience);
        self.mouse_sensitivity = if self.mouse_sensitivity.is_finite() {
            self.mouse_sensitivity.clamp(0.25, 3.0)
        } else {
            1.0
        };
        self.world_fov_deg = if self.world_fov_deg.is_finite() {
            self.world_fov_deg
                .clamp(WORLD_FOV_MIN_DEG, WORLD_FOV_MAX_DEG)
        } else {
            WORLD_FOV_DEFAULT_DEG
        };
    }

    /// One-line human summary for log lines / the settings summary row.
    pub fn describe(&self) -> String {
        let aa = self
            .aa
            .map(|a| a.name().to_string())
            .unwrap_or_else(|| "preset-default".to_string());
        let scale = self
            .render_scale
            .map(|s| format!("{s:.2}"))
            .unwrap_or_else(|| "preset-default".to_string());
        format!(
            "quality={} aa={} render_scale={scale} fullscreen={} res={}x{} master={:.2} music={:.2} sfx={:.2} sens=x{:.2} fov={:.0}deg fx={}",
            self.quality.name(),
            aa,
            self.fullscreen,
            self.res_w,
            self.res_h,
            self.master,
            self.music,
            self.sfx,
            self.mouse_sensitivity,
            self.world_fov_deg,
            self.vfx_density.name(),
        )
    }
}

/// Pure path resolution (unit-testable without touching env):
/// explicit override > `$XDG_CONFIG_HOME/battle-royale/` >
/// `$HOME/.config/battle-royale/` > `./settings.ron`.
pub fn settings_path_from(
    explicit: Option<String>,
    xdg_config_home: Option<String>,
    home: Option<String>,
) -> PathBuf {
    if let Some(p) = explicit
        && !p.is_empty()
    {
        return PathBuf::from(p);
    }
    if let Some(x) = xdg_config_home
        && !x.is_empty()
    {
        return PathBuf::from(x).join("battle-royale").join("settings.ron");
    }
    if let Some(h) = home
        && !h.is_empty()
    {
        return PathBuf::from(h)
            .join(".config")
            .join("battle-royale")
            .join("settings.ron");
    }
    PathBuf::from("settings.ron")
}

pub fn settings_path() -> PathBuf {
    settings_path_from(
        std::env::var("BR_SETTINGS_PATH").ok(),
        std::env::var("XDG_CONFIG_HOME").ok(),
        std::env::var("HOME").ok(),
    )
}

/// Parse RON text; any failure (or unusable content) yields defaults.
pub fn parse_persisted(text: &str) -> PersistedSettings {
    match ron::from_str::<PersistedSettings>(text) {
        Ok(mut s) => {
            s.sanitize();
            s
        }
        Err(e) => {
            eprintln!("[settings] corrupt settings file ({e}); falling back to defaults");
            PersistedSettings::default()
        }
    }
}

/// Load from `path`; a missing/unreadable file yields defaults.
pub fn load_persisted(path: &Path) -> PersistedSettings {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let s = parse_persisted(&text);
            eprintln!(
                "[settings] loaded settings from {}: {}",
                path.display(),
                s.describe()
            );
            s
        }
        Err(_) => {
            eprintln!(
                "[settings] no settings file at {}; using defaults",
                path.display()
            );
            PersistedSettings::default()
        }
    }
}

/// Write `s` to `path` (creating parent dirs). Never panics; returns
/// success. Logs the saved summary so runs are greppable.
pub fn save_persisted(s: &PersistedSettings, path: &Path) -> bool {
    let text = match ron::ser::to_string_pretty(s, ron::ser::PrettyConfig::default()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[settings] failed to serialise settings: {e}");
            return false;
        }
    };
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        eprintln!("[settings] cannot create {}: {e}", parent.display());
        return false;
    }
    match std::fs::write(path, text) {
        Ok(()) => {
            eprintln!(
                "[settings] saved settings to {}: {}",
                path.display(),
                s.describe()
            );
            true
        }
        Err(e) => {
            eprintln!("[settings] cannot write {}: {e}", path.display());
            false
        }
    }
}

/// Live user-settings resource: persisted fields + where they came from.
/// `game.rs::camera_input` reads `mouse_sensitivity` from here.
#[derive(Resource, Debug, Clone)]
pub struct UserSettings {
    pub persisted: PersistedSettings,
    pub path: PathBuf,
}

impl UserSettings {
    pub fn load_default() -> Self {
        let path = settings_path();
        let persisted = load_persisted(&path);
        Self { persisted, path }
    }

    /// Persist current fields to the file this was loaded from.
    pub fn save(&self) -> bool {
        save_persisted(&self.persisted, &self.path)
    }
}

fn apply_quality_choice(q: &mut QualitySettings, p: &PersistedSettings) {
    if let Some(preset) = p.quality.to_preset() {
        q.preset = preset;
        // Pin: render.rs's adapter probe returns early once resolved,
        // so an explicit persisted choice survives it.
        q.adapter_resolved = true;
    }
    if let Some(aa) = p.aa {
        q.aa_mode = aa.to_mode();
    }
    if let Some(s) = p.render_scale {
        q.render_scale = s;
    }
}

fn apply_audio(a: &mut AudioSettings, p: &PersistedSettings) {
    a.set_master(p.master);
    a.set_music(p.music);
    a.set_sfx(p.sfx);
    a.set_ui(p.ui);
    a.set_ambience(p.ambience);
}

/// Window mode for the persisted fullscreen flag: borderless fullscreen on
/// the primary monitor when true, windowed when false. Pure.
fn window_mode_for(fullscreen: bool) -> WindowMode {
    if fullscreen {
        WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
    } else {
        WindowMode::Windowed
    }
}

fn apply_window(window: &mut Window, p: &PersistedSettings) {
    window.mode = window_mode_for(p.fullscreen);
    window.resolution.set_physical_resolution(p.res_w, p.res_h);
}

// ---------------------------------------------------------------------------
// Menu actions / navigation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VolumeKind {
    Master,
    Music,
    Sfx,
    Ui,
    Ambience,
}

impl VolumeKind {
    fn bus(self) -> AudioBus {
        match self {
            Self::Master => AudioBus::Master,
            Self::Music => AudioBus::Music,
            Self::Sfx => AudioBus::Sfx,
            Self::Ui => AudioBus::Ui,
            Self::Ambience => AudioBus::Ambience,
        }
    }
}

/// One menu activation. Mouse observers and the keyboard system both
/// enqueue these; [`handle_menu_action`] is the single apply+save path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Play,
    OpenSettings,
    OpenCredits,
    OpenControls,
    Quit,
    Back,
    Quality(i32),
    Aa(i32),
    Scale(i32),
    Resolution(i32),
    ToggleFullscreen,
    Volume(VolumeKind, i32),
    Sensitivity(i32),
    Fov(i32),
    FxDensity(i32),
    ResetDefaults,
}

#[derive(Resource, Default)]
struct PendingAction(Option<MenuAction>);

fn row_count(screen: MenuScreen) -> usize {
    match screen {
        // Play, Settings, Credits, Controls, Quit
        MenuScreen::Main => 5,
        // Quality, AA, Scale, Resolution, Fullscreen, Master, Music,
        // Sfx, Sensitivity, Field of view, Effects density, UI volume,
        // Ambience volume, Reset to defaults, Back
        MenuScreen::Settings => 15,
        MenuScreen::Credits => 1,
        MenuScreen::Controls => 1,
        MenuScreen::Hidden => 0,
    }
}

/// Map (screen, selection index, direction) to an action. `dir` only
/// matters for value rows (+1 = Enter/click/Right, -1 = Left).
fn action_for(screen: MenuScreen, idx: usize, dir: i32) -> Option<MenuAction> {
    match screen {
        MenuScreen::Main => match idx {
            0 => Some(MenuAction::Play),
            1 => Some(MenuAction::OpenSettings),
            2 => Some(MenuAction::OpenCredits),
            3 => Some(MenuAction::OpenControls),
            4 => Some(MenuAction::Quit),
            _ => None,
        },
        MenuScreen::Settings => match idx {
            0 => Some(MenuAction::Quality(dir)),
            1 => Some(MenuAction::Aa(dir)),
            2 => Some(MenuAction::Scale(dir)),
            3 => Some(MenuAction::Resolution(dir)),
            4 => Some(MenuAction::ToggleFullscreen),
            5 => Some(MenuAction::Volume(VolumeKind::Master, dir)),
            6 => Some(MenuAction::Volume(VolumeKind::Music, dir)),
            7 => Some(MenuAction::Volume(VolumeKind::Sfx, dir)),
            8 => Some(MenuAction::Sensitivity(dir)),
            9 => Some(MenuAction::Fov(dir)),
            10 => Some(MenuAction::FxDensity(dir)),
            11 => Some(MenuAction::Volume(VolumeKind::Ui, dir)),
            12 => Some(MenuAction::Volume(VolumeKind::Ambience, dir)),
            13 => Some(MenuAction::ResetDefaults),
            14 => Some(MenuAction::Back),
            _ => None,
        },
        MenuScreen::Credits => match idx {
            0 => Some(MenuAction::Back),
            _ => None,
        },
        MenuScreen::Controls => match idx {
            0 => Some(MenuAction::Back),
            _ => None,
        },
        MenuScreen::Hidden => None,
    }
}

/// Signed row step for menu navigation from the up/down inputs (keyboard
/// arrows or gamepad D-pad): Up = -1, Down = +1; neither or both = 0
/// (opposite inputs cancel in the same frame).
pub fn menu_gamepad_nav_delta(up: bool, down: bool) -> i32 {
    down as i32 - up as i32
}

/// Signed value-row adjust direction from the left/right inputs (keyboard
/// arrows or gamepad D-pad): Left = -1, Right = +1; neither or both = 0.
pub fn menu_gamepad_adjust(left: bool, right: bool) -> i32 {
    right as i32 - left as i32
}

/// Whether gamepad D-pad Left/Right may adjust a value row on `screen`.
/// Only the Settings screen has adjustable rows; Main, Credits, Controls
/// and Hidden never activate a row or trigger Back from D-pad Left/Right
/// (South/A still activates the selected row on every screen).
pub fn gamepad_adjust_allowed(screen: MenuScreen) -> bool {
    screen == MenuScreen::Settings
}

/// Whether gamepad D-pad Left/Right may adjust `row` on `screen`. Settings
/// rows 0..=12 are value rows (Quality, AA, Scale, Resolution, Fullscreen
/// toggle, Master, Music, Sfx, Sensitivity, Fov, Fx density, UI volume,
/// Ambience volume) and respond to D-pad Left/Right. Rows 13 (Reset to
/// defaults) and 14 (Back) -- and any row index 13 or above -- never fire
/// from D-pad Left/Right: Reset requires explicit A/South confirm and Back
/// requires A/South confirm or B/Esc. Non-Settings screens always return
/// false. Keyboard ArrowLeft/ArrowRight uses its own guard,
/// [`menu_arrow_row_allowed`]. Pure and deterministic.
pub fn gamepad_adjust_row_allowed(screen: MenuScreen, row: usize) -> bool {
    gamepad_adjust_allowed(screen) && row <= 12
}

/// Whether keyboard ArrowLeft/ArrowRight may adjust (or activate) `row` on
/// `screen`. On Settings only value rows 0..=12 (Quality, AA, Scale,
/// Resolution, Fullscreen toggle, Master, Music, Sfx, Sensitivity, Fov, Fx
/// density, UI volume, Ambience volume) respond to the arrow keys: rows 13
/// (Reset to defaults) and 14 (Back) -- and any row index 13 or above -- are
/// skipped, so a stray arrow can never wipe every setting or leave the
/// screen. Reset requires explicit Enter/Space confirm and Back requires
/// Enter/Space confirm or Esc. Main, Credits and Controls keep their
/// existing arrow activation on every row (documented Enter/Space/arrow
/// activation shortcuts), and Hidden always returns false. The gamepad
/// D-pad keeps its stricter Settings-only rule via
/// [`gamepad_adjust_row_allowed`]. Pure and deterministic.
pub fn menu_arrow_row_allowed(screen: MenuScreen, row: usize) -> bool {
    matches!(
        screen,
        MenuScreen::Main | MenuScreen::Credits | MenuScreen::Controls
    ) || gamepad_adjust_row_allowed(screen, row)
}

/// Selection after a signed navigation step wrapped within `count` rows.
/// Empty screens (`count == 0`) always return 0; otherwise the result is
/// `(selected + delta).rem_euclid(count)`, so stepping up from row 0 wraps
/// to the last row and stepping down from the last row wraps to 0.
pub fn menu_selection_after_nav(selected: usize, count: usize, delta: i32) -> usize {
    if count == 0 {
        return 0;
    }
    (selected as i64 + delta as i64).rem_euclid(count as i64) as usize
}

/// Menu navigation for keyboard and gamepad while any menu screen is up.
/// Keyboard: ArrowUp/ArrowDown move the selection, Enter/Space activate,
/// ArrowLeft/ArrowRight adjust Settings value rows 0..=12 only via
/// [`menu_arrow_row_allowed`] (which delegates the Settings row check to
/// [`gamepad_adjust_row_allowed`]), so keyboard arrows never fire Reset
/// (row 13) or Back (row 14) — Reset requires Enter/Space confirm and Back
/// requires Enter/Space confirm or Esc; on Main, Credits and Controls the
/// arrow keys keep their existing row activation on every row. Esc backs
/// out of non-Main screens. Gamepad: D-pad Up/Down moves the selection and
/// is combined with the keyboard arrows through [`menu_gamepad_nav_delta`]
/// / [`menu_selection_after_nav`]; D-pad Left/Right adjusts Settings value
/// rows 0..=12 only (guarded by [`gamepad_adjust_row_allowed`] /
/// [`gamepad_adjust_allowed`]) via [`menu_gamepad_adjust`], never fires
/// Reset (row 13) or Back (row 14) from Left/Right — those require explicit
/// A/South confirm (or B/Esc for Back) — and never activates or backs out of
/// Main, Credits or Controls; South (A) activates and East (B) backs out of
/// non-Main screens. Hover/click audio semantics are shared: selection
/// changes play one soft `UiHover` tick, actions that resolve to a real
/// [`MenuAction`] play one `UiClick` per frame, and Back/up-down stay
/// silent/ticks-only.
fn menu_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut menu: ResMut<MenuState>,
    mut pending: ResMut<PendingAction>,
    mut audio_q: Option<ResMut<crate::audio::AudioEventQueue>>,
) {
    if menu.screen == MenuScreen::Hidden {
        return;
    }
    if menu.seen_screen != menu.screen {
        menu.seen_screen = menu.screen;
        menu.selected = 0;
    }
    let count = row_count(menu.screen);
    if count == 0 {
        return;
    }
    // Headless/test Apps without a gamepad entity simply see None.
    let pad = gamepads.iter().next();
    let pad_up = pad.is_some_and(|p| p.just_pressed(GamepadButton::DPadUp));
    let pad_down = pad.is_some_and(|p| p.just_pressed(GamepadButton::DPadDown));
    let pad_left = pad.is_some_and(|p| p.just_pressed(GamepadButton::DPadLeft));
    let pad_right = pad.is_some_and(|p| p.just_pressed(GamepadButton::DPadRight));
    let pad_confirm = pad.is_some_and(|p| p.just_pressed(GamepadButton::South));
    let pad_back = pad.is_some_and(|p| p.just_pressed(GamepadButton::East));
    // Recorded after the screen-change reset so the reset itself is
    // silent; ArrowUp/ArrowDown and D-pad Up/Down play the soft UiHover
    // tick only when they actually move the selection (e.g. not on
    // single-row screens, and not when opposite inputs cancel out).
    let before = menu.selected;
    let nav_up = keys.just_pressed(KeyCode::ArrowUp) || pad_up;
    let nav_down = keys.just_pressed(KeyCode::ArrowDown) || pad_down;
    menu.selected = menu_selection_after_nav(
        menu.selected,
        count,
        menu_gamepad_nav_delta(nav_up, nav_down),
    );
    if menu_nav_tick_needed(before, menu.selected)
        && let Some(q) = audio_q.as_mut()
    {
        q.push_event(crate::audio::SfxEvent::UiHover);
    }
    if (keys.just_pressed(KeyCode::Escape) || pad_back) && menu.screen != MenuScreen::Main {
        pending.0 = Some(MenuAction::Back);
        return;
    }
    // Keyboard/gamepad activations play the classic UiClick like pointer
    // clicks, but only when they resolve to a real action and at most once
    // per frame (even if several activation inputs fire together).
    // Esc/East/Back and up/down navigation stay silent/ticks-only.
    let mut clicked = false;
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) || pad_confirm {
        let action = action_for(menu.screen, menu.selected, 1);
        if action.is_some() {
            clicked = true;
        }
        pending.0 = action;
    }
    // Keyboard ArrowLeft/ArrowRight adjust Settings value rows 0..=12 only
    // via menu_arrow_row_allowed: Reset (row 13) and Back (row 14) require
    // explicit Enter/Space confirm (Back also accepts Esc). On Main, Credits
    // and Controls the arrow keys keep their existing row activation.
    if keys.just_pressed(KeyCode::ArrowRight) && menu_arrow_row_allowed(menu.screen, menu.selected)
    {
        let action = action_for(menu.screen, menu.selected, 1);
        if action.is_some() {
            clicked = true;
        }
        pending.0 = action;
    }
    if keys.just_pressed(KeyCode::ArrowLeft) && menu_arrow_row_allowed(menu.screen, menu.selected) {
        let action = action_for(menu.screen, menu.selected, -1);
        if action.is_some() {
            clicked = true;
        }
        pending.0 = action;
    }
    // D-pad Left/Right only adjusts Settings value rows 0..=12; it must
    // never fire Reset (row 13) or Back (row 14), and on Main, Credits and
    // Controls it must not activate a row or trigger Back.
    let pad_adj = menu_gamepad_adjust(pad_left, pad_right);
    if pad_adj != 0 && gamepad_adjust_row_allowed(menu.screen, menu.selected) {
        let action = action_for(menu.screen, menu.selected, pad_adj);
        if action.is_some() {
            clicked = true;
        }
        pending.0 = action;
    }
    if clicked && let Some(q) = audio_q.as_mut() {
        q.push_event(crate::audio::SfxEvent::UiClick);
    }
}

/// Tracks the (preset, AA, scale) the user settings were last synced
/// with, so `sync_quality_with_user` can tell F2/F3 changes apart from
/// the adapter probe's own initial pick.
#[derive(Resource, Default)]
struct RuntimeSync {
    snapshot: Option<(QualityPreset, AaMode, u32)>,
    settle_pending: bool,
}

fn quality_snapshot(q: &QualitySettings) -> (QualityPreset, AaMode, u32) {
    (q.preset, q.aa_mode, q.render_scale.to_bits())
}

fn cycle_volume(current: f32, dir: i32) -> f32 {
    let pct = (current * 100.0).round() as i32;
    let next = ((pct + dir * 10).rem_euclid(110)) as f32 / 100.0;
    next.clamp(0.0, 1.0)
}

/// Read the persisted linear 0..1 volume field for `kind` from `p`.
/// Maps each [`VolumeKind`] to its matching `PersistedSettings` field so
/// menu volume actions can still update settings when the live
/// `AudioSettings` resource is absent (headless or failed audio init).
fn volume_setting(p: &PersistedSettings, kind: VolumeKind) -> f32 {
    match kind {
        VolumeKind::Master => p.master,
        VolumeKind::Music => p.music,
        VolumeKind::Sfx => p.sfx,
        VolumeKind::Ui => p.ui,
        VolumeKind::Ambience => p.ambience,
    }
}

/// Write the persisted linear 0..1 volume field for `kind` on `p`. Pairs
/// with [`volume_setting`] so volume actions persist with or without the
/// live `AudioSettings` resource. Stores `v` verbatim (no clamping here;
/// [`PersistedSettings::sanitize`] handles range/NaN cleanup on save).
fn set_volume_setting(p: &mut PersistedSettings, kind: VolumeKind, v: f32) {
    match kind {
        VolumeKind::Master => p.master = v,
        VolumeKind::Music => p.music = v,
        VolumeKind::Sfx => p.sfx = v,
        VolumeKind::Ui => p.ui = v,
        VolumeKind::Ambience => p.ambience = v,
    }
}

fn cycle_in_list<T: Copy + PartialEq>(
    list: &[T],
    current: T,
    dir: i32,
    eq: impl Fn(T, T) -> bool,
) -> T {
    if list.is_empty() {
        return current;
    }
    let idx = list.iter().position(|&v| eq(v, current)).unwrap_or(0) as i32;
    list[((idx + dir).rem_euclid(list.len() as i32)) as usize]
}

fn handle_menu_action(
    mut pending: ResMut<PendingAction>,
    mut menu: ResMut<MenuState>,
    mut user: ResMut<UserSettings>,
    mut sync: ResMut<RuntimeSync>,
    mut quality: Option<ResMut<QualitySettings>>,
    mut audio: Option<ResMut<AudioSettings>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let Some(action) = pending.0.take() else {
        return;
    };
    let mut changed = false;
    match action {
        MenuAction::Play => {
            menu.screen = MenuScreen::Hidden;
            menu.play_pressed = true;
            menu.ready_sent = false;
        }
        MenuAction::OpenSettings => menu.screen = MenuScreen::Settings,
        MenuAction::OpenCredits => menu.screen = MenuScreen::Credits,
        MenuAction::OpenControls => menu.screen = MenuScreen::Controls,
        MenuAction::Quit => {
            // Consumed by `quit_on_request` later in the same chain,
            // which writes `AppExit::Success`.
            menu.quit_requested = true;
        }
        MenuAction::Back => {
            // Apply-exit: flush settings even if the last change came
            // from a path that reshaped `persisted` without saving.
            menu.screen = MenuScreen::Main;
            user.save();
        }
        MenuAction::Quality(dir) => {
            let choice = user.persisted.quality.cycle(dir);
            user.persisted.quality = choice;
            if let Some(q) = quality.as_deref_mut() {
                match choice.to_preset() {
                    // Explicit: pin the probe off, reset AA/scale to the
                    // preset defaults (existing F2/menu behaviour).
                    Some(p) => {
                        q.preset = p;
                        q.adapter_resolved = true;
                        q.aa_mode = crate::render::default_aa_for_preset(p);
                        q.render_scale = shared::quality_preset(p).render_scale;
                        user.persisted.aa = Some(AaChoice::from_mode(q.aa_mode));
                        user.persisted.render_scale = Some(q.render_scale);
                        sync.snapshot = Some(quality_snapshot(q));
                        sync.settle_pending = false;
                    }
                    // Auto: free the probe to re-pick; settle-pin will
                    // re-apply explicit AA/scale once it resolves.
                    None => {
                        q.adapter_resolved = false;
                        sync.snapshot = None;
                        sync.settle_pending = true;
                    }
                }
            }
            changed = true;
        }
        MenuAction::Aa(dir) => {
            let cur = quality
                .as_deref()
                .map(|q| AaChoice::from_mode(q.aa_mode))
                .or(user.persisted.aa)
                .unwrap_or_default();
            let next = cur.cycle(dir);
            user.persisted.aa = Some(next);
            if let Some(q) = quality.as_deref_mut() {
                q.aa_mode = next.to_mode();
                sync.snapshot = Some(quality_snapshot(q));
            }
            changed = true;
        }
        MenuAction::Scale(dir) => {
            let cur = quality
                .as_deref()
                .map(|q| q.render_scale)
                .or(user.persisted.render_scale)
                .unwrap_or(1.0);
            // Snap: nearest step, then move.
            let nearest = RENDER_SCALES
                .iter()
                .min_by_key(|&&s| (s - cur).abs().to_bits())
                .copied()
                .unwrap_or(1.0);
            let next = cycle_in_list(&RENDER_SCALES, nearest, dir, |a, b| a == b);
            user.persisted.render_scale = Some(next);
            if let Some(q) = quality.as_deref_mut() {
                q.render_scale = next;
                sync.snapshot = Some(quality_snapshot(q));
            }
            changed = true;
        }
        MenuAction::Resolution(dir) => {
            let cur = (user.persisted.res_w, user.persisted.res_h);
            let next = cycle_in_list(&RESOLUTIONS, cur, dir, |a, b| a == b);
            user.persisted.res_w = next.0;
            user.persisted.res_h = next.1;
            for mut w in windows.iter_mut() {
                apply_window(&mut w, &user.persisted);
            }
            changed = true;
        }
        MenuAction::ToggleFullscreen => {
            user.persisted.fullscreen = !user.persisted.fullscreen;
            for mut w in windows.iter_mut() {
                apply_window(&mut w, &user.persisted);
            }
            changed = true;
        }
        MenuAction::Volume(kind, dir) => {
            // Fall back to the persisted value when the optional
            // AudioSettings resource is absent so the row still steps
            // and saves. With audio present, live bus and persisted
            // field stay in lockstep.
            let cur = audio
                .as_deref()
                .map(|a| a.bus_volume(kind.bus()))
                .unwrap_or_else(|| volume_setting(&user.persisted, kind));
            let next = cycle_volume(cur, dir);
            set_volume_setting(&mut user.persisted, kind, next);
            if let Some(a) = audio.as_deref_mut() {
                a.set_bus_volume(kind.bus(), next);
            }
            changed = true;
        }
        MenuAction::Sensitivity(dir) => {
            let cur = user.persisted.mouse_sensitivity;
            user.persisted.mouse_sensitivity = (cur + dir as f32 * 0.25).clamp(0.25, 3.0);
            changed = true;
        }
        MenuAction::Fov(dir) => {
            user.persisted.world_fov_deg = step_world_fov(user.persisted.world_fov_deg, dir);
            changed = true;
        }
        MenuAction::FxDensity(dir) => {
            user.persisted.vfx_density = user.persisted.vfx_density.cycle(dir);
            changed = true;
        }
        MenuAction::ResetDefaults => {
            user.persisted = PersistedSettings::default();
            if let Some(q) = quality.as_deref_mut() {
                // Defaults are quality=Auto with no pinned AA/scale, so
                // mirror the Quality arm's Auto branch: free the adapter
                // probe to re-pick and let settle-pin re-apply anything
                // explicit (nothing, for defaults).
                q.adapter_resolved = false;
                sync.snapshot = None;
                sync.settle_pending = true;
            }
            if let Some(a) = audio.as_deref_mut() {
                apply_audio(a, &user.persisted);
            }
            for mut w in windows.iter_mut() {
                apply_window(&mut w, &user.persisted);
            }
            changed = true;
        }
    }
    if changed {
        user.persisted.sanitize();
        user.save();
    }
}

/// Writes `AppExit::Success` once after the Quit action set
/// `MenuState::quit_requested`. Runs after `handle_menu_action` (chain
/// order in [`install`]).
fn quit_on_request(mut menu: ResMut<MenuState>, mut exit: MessageWriter<AppExit>) {
    if menu.quit_requested {
        menu.quit_requested = false;
        exit.write(AppExit::Success);
    }
}

/// F11 toggles fullscreen/windowed on every screen, applies the persisted
/// window mode and resolution immediately, and saves settings.
fn fullscreen_hotkey(
    keys: Res<ButtonInput<KeyCode>>,
    mut user: ResMut<UserSettings>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    if !keys.just_pressed(KeyCode::F11) {
        return;
    }
    user.persisted.fullscreen = !user.persisted.fullscreen;
    for mut w in windows.iter_mut() {
        apply_window(&mut w, &user.persisted);
    }
    user.save();
}

/// Post-probe settle-pin + F2/F3 capture. Runs after
/// `handle_menu_action` (chain order in [`install`]).
fn sync_quality_with_user(
    mut user: ResMut<UserSettings>,
    mut sync: ResMut<RuntimeSync>,
    quality: Option<ResMut<QualitySettings>>,
) {
    let Some(mut q) = quality else { return };
    if !q.adapter_resolved {
        sync.settle_pending = true;
        sync.snapshot = None;
        return;
    }
    let env_aa = std::env::var_os("BR_AA").is_some();
    if sync.settle_pending {
        // First settled frame (initial probe, or our Auto re-probe):
        // re-apply explicit AA/scale the probe just overwrote. BR_AA
        // (screenshot/bench override in render.rs) wins over the file.
        if !env_aa && let Some(aa) = user.persisted.aa {
            q.aa_mode = aa.to_mode();
        }
        if let Some(s) = user.persisted.render_scale {
            q.render_scale = s;
        }
        sync.snapshot = Some(quality_snapshot(&q));
        sync.settle_pending = false;
        return;
    }
    // Settled: any divergence is an external change (F2/F3 in
    // render.rs handle_keys, which runs unordered vs this system but
    // is picked up here within a frame). Capture + persist it.
    let cur = quality_snapshot(&q);
    if sync.snapshot != Some(cur) {
        user.persisted.quality = QualityChoice::from_preset(q.preset);
        if !env_aa {
            user.persisted.aa = Some(AaChoice::from_mode(q.aa_mode));
        }
        user.persisted.render_scale = Some(q.render_scale);
        sync.snapshot = Some(cur);
        user.save();
    }
}

#[derive(Component)]
struct MenuRoot;
#[derive(Component)]
struct MainPanel;
#[derive(Component)]
struct SettingsPanel;
#[derive(Component)]
struct CreditsPanel;
#[derive(Component)]
struct ControlsPanel;
#[derive(Component)]
struct LobbyStatusText;
#[derive(Component)]
struct SettingsText;
// Lobby-flow presentation (menus #2): roster / match-end lines under the
// lobby status in the main panel, fed from game.rs HUD-state fields.
#[derive(Component)]
struct LobbyListText;
#[derive(Component)]
struct MatchEndText;
#[derive(Component)]
struct CreditsPageText;

/// Credits pagination state (credits block only; page text is rebuilt
/// only when the page changes).
#[derive(Resource, Default)]
struct CreditsState {
    page: usize,
    /// Lazily built once (embedded text is static); empty = unbuilt.
    pages_cache: Vec<String>,
    rendered_page: Option<usize>,
}

/// Roster line block from `LobbyUpdate` data. The protocol broadcasts
/// only the *ready* player ids plus a total count, so still-waiting
/// players are shown as a count (their ids are not sent). Pure.
fn format_lobby_list(ready: &[u16], total: u16, self_id: Option<u16>) -> String {
    if total == 0 {
        return "No lobby yet - waiting for the server...".to_string();
    }
    let mut sorted: Vec<u16> = ready.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut out = format!("Players ({total}):");
    for id in sorted.iter().take(12) {
        out.push_str(&format!("\n* #{id}"));
        if self_id == Some(*id) {
            out.push_str(" (you)");
        }
    }
    if sorted.len() > 12 {
        out.push_str(&format!("\n... +{} more ready", sorted.len() - 12));
    }
    let waiting = (total as usize).saturating_sub(sorted.len());
    if waiting > 0 {
        out.push_str(&format!("\n- {waiting} waiting"));
    }
    out
}

/// Match-end summary line (main panel, shown once MatchEnd landed).
/// Placement is the snapshot-based estimate from game.rs, labelled ~.
/// Pure (unit-tested).
fn match_end_line(
    winner: Option<u16>,
    self_id: Option<u16>,
    placement: Option<u32>,
    kills: u32,
) -> Option<String> {
    let w = winner?;
    if Some(w) == self_id {
        Some(format!(
            "#1 WINNER | {kills} kills | press Play for a rematch"
        ))
    } else {
        match placement {
            Some(p) => Some(format!(
                "Winner #{w} | you placed ~#{p} | {kills} kills | press Play for a rematch"
            )),
            None => Some(format!(
                "Winner #{w} | {kills} kills | press Play for a rematch"
            )),
        }
    }
}

const CREDITS_PATH: &str = include_str!("../../../assets/CREDITS.md");
const CREDITS_WRAP_CHARS: usize = 92;
/// 15 visual lines: heading + subline + page + 3 buttons must fit 720p.
const CREDITS_LINES_PER_PAGE: usize = 15;

/// Wrap a credits line to `width` chars on word boundaries (long paths
/// hard-split). Pure helper for pagination.
fn wrap_line(line: &str, width: usize, out: &mut Vec<String>) {
    if line.is_empty() {
        out.push(String::new());
        return;
    }
    let mut cur = String::new();
    for word in line.split_whitespace() {
        if word.chars().count() > width {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            let mut rest = word;
            while rest.chars().count() > width {
                let cut: usize = rest
                    .char_indices()
                    .nth(width)
                    .map(|(i, _)| i)
                    .unwrap_or(rest.len());
                out.push(rest[..cut].to_string());
                rest = &rest[cut..];
            }
            cur = rest.to_string();
            continue;
        }
        if cur.is_empty() {
            cur = word.to_string();
        } else if cur.chars().count() + 1 + word.chars().count() <= width {
            cur.push(' ');
            cur.push_str(word);
        } else {
            out.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() || out.is_empty() {
        out.push(cur);
    }
}

/// Paginate `assets/CREDITS.md` into wrapped pages: markdown headings
/// become uppercase section titles, list markers are dropped. Pure
/// (unit-tested); called on page changes only.
fn credits_pages(text: &str) -> Vec<String> {
    let mut visual: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let cleaned = if let Some(h) = line.strip_prefix("## ") {
            h.to_uppercase()
        } else if let Some(h) = line.strip_prefix("# ") {
            h.to_uppercase()
        } else if let Some(b) = line.strip_prefix("- ") {
            b.to_string()
        } else {
            line.to_string()
        };
        // Default UI font lacks em-dash/middot glyphs (tofu boxes in
        // shots); ASCII-substitute those two in generated md content.
        let cleaned = cleaned.replace('—', "-").replace('·', "|");
        wrap_line(&cleaned, CREDITS_WRAP_CHARS, &mut visual);
    }
    if visual.is_empty() {
        return vec![String::new()];
    }
    visual
        .chunks(CREDITS_LINES_PER_PAGE)
        .map(|c| c.join("\n"))
        .collect()
}

/// Which settings row a value label shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingKind {
    Quality,
    Aa,
    Scale,
    Resolution,
    Fullscreen,
    Master,
    Music,
    Sfx,
    Sensitivity,
    Fov,
    FxDensity,
    Ui,
    Ambience,
    ResetDefaults,
}

#[derive(Component)]
struct SettingValueText(SettingKind);

/// Selectable menu button: screen + row index + primary styling.
#[derive(Component)]
struct MenuBtn {
    screen: MenuScreen,
    idx: usize,
    primary: bool,
}

/// Text label child of a menu button: remembers its parent button entity and
/// resting spawn colour so the hovered / keyboard-selected label can warm
/// toward the crest tint in sync with the button's scale and fill pulse.
#[derive(Component)]
struct MenuBtnLabel {
    button: Entity,
    base: Color,
}

/// Menu buttons the pointer was hovering on the previous frame, used by
/// `style_menu_buttons` to play one `SfxEvent::UiHover` tick per pointer
/// entry onto a button of the active screen.
#[derive(Resource, Default)]
pub struct HoverTracker {
    hovered: std::collections::HashSet<Entity>,
}

/// Splash yellow (Minecraft signature splash text colour), matching the
/// trough tint [`SPLASH_TINT_BASE_RGB`].
const SPLASH_YELLOW: Color = Color::srgb(
    SPLASH_TINT_BASE_RGB[0],
    SPLASH_TINT_BASE_RGB[1],
    SPLASH_TINT_BASE_RGB[2],
);
/// Fractional scale swing of the main-menu splash pulse around 1.0: the
/// splash wobbles between `1.0 - SPLASH_PULSE_AMP` and
/// `1.0 + SPLASH_PULSE_AMP` via [`splash_pulse_scale_eased`] at runtime (and
/// via the legacy raw [`splash_pulse_scale`] helper kept for compatibility
/// and tests).
pub const SPLASH_PULSE_AMP: f32 = 0.09;
/// Angular rate of the main-menu splash pulse in radians per second, fed
/// into the sine by [`splash_pulse_scale_eased`] / [`splash_breath_weight_eased`]
/// at runtime (and by the legacy raw [`splash_pulse_scale`] helper).
pub const SPLASH_PULSE_RAD_PER_S: f32 = 6.0;
/// sRGB colour of the main-menu splash text at the trough of its pulse
/// (the classic splash yellow).
pub const SPLASH_TINT_BASE_RGB: [f32; 3] = [1.0, 0.98, 0.28];
/// sRGB colour of the main-menu splash text at the crest of its pulse: a
/// paler, brighter sunlit gold so the wobble's scale crest also reads as
/// a soft glow.
pub const SPLASH_TINT_CREST_RGB: [f32; 3] = [1.0, 1.0, 0.55];
/// Resting rotation (degrees) of the main-menu splash text: angled up and to
/// the right like a classic splash.
pub const SPLASH_BASE_ROT_DEG: f32 = -14.0;
/// Amplitude (degrees) of the splash rotation sway around
/// [`SPLASH_BASE_ROT_DEG`], synced to the same eased pulse phase as
/// [`splash_pulse_scale_eased`] and [`splash_pulse_tint_eased`]: the splash
/// leans 2.5 degrees further upright at the crest and 2.5 degrees flatter at
/// the trough.
pub const SPLASH_ROT_AMP_DEG: f32 = 2.5;
/// Vertical float amplitude (HUD px, positive = up on screen) of the
/// main-menu splash text, synced to the same eased pulse phase as
/// [`splash_pulse_scale_eased`], [`splash_pulse_tint_eased`] and
/// [`splash_pulse_rotation_deg_eased`]: the splash floats 2 px up at the
/// pulse crest and 2 px down at the trough via [`splash_pulse_bob_px_eased`].
pub const SPLASH_BOB_AMP_PX: f32 = 2.0;
/// sRGB colour of the main-menu wordmark at the trough of its slow colour
/// breath: a calm silver-white with a faintly cool cast.
pub const WORDMARK_TINT_BASE_RGB: [f32; 3] = [0.90, 0.90, 0.92];
/// sRGB colour of the main-menu wordmark at the crest of its slow colour
/// breath: pure crisp white, so the title gently brightens like a sunlit
/// sheen.
pub const WORDMARK_TINT_CREST_RGB: [f32; 3] = [1.0, 1.0, 1.0];
/// Angular rate (radians per second) of the main-menu wordmark colour
/// breath (~4.5 s per full cycle at 1.4 rad/s, calm and much slower than the
/// splash's 6.0 rad/s wobble).
pub const WORDMARK_BREATH_RAD_PER_S: f32 = 1.4;
/// Fractional scale-breath amplitude of the main-menu wordmark: its
/// `UiTransform.scale` oscillates between `1.0 - WORDMARK_BREATH_SCALE_AMP`
/// (0.975) and `1.0 + WORDMARK_BREATH_SCALE_AMP` (1.025) at
/// [`WORDMARK_BREATH_RAD_PER_S`] in sync with its colour breath via the
/// cubic-smoothstep-eased [`wordmark_breath_scale_eased`] runtime helper
/// (legacy raw [`wordmark_breath_scale`] unchanged), so the title swells
/// slightly as it brightens with zero slope at the crest and trough.
pub const WORDMARK_BREATH_SCALE_AMP: f32 = 0.025;
/// sRGB colour of the main-menu footer controls hint at the trough of its
/// slow colour breath: the classic muted grey (matches the spawn colour).
pub const FOOTER_HINT_TINT_BASE_RGB: [f32; 3] = [0.65, 0.65, 0.68];
/// sRGB colour of the main-menu footer controls hint at the crest of its
/// slow colour breath: a brighter, slightly cooler grey so the controls hint
/// softly glows beneath the wordmark sheen.
pub const FOOTER_HINT_TINT_CREST_RGB: [f32; 3] = [0.82, 0.84, 0.90];
/// Angular rate (radians per second) of the main-menu footer hint colour
/// breath (~3.6 s per full cycle at 1.75 rad/s, distinct from the wordmark's
/// 1.4 rad/s so the two texts do not breathe in lockstep).
pub const FOOTER_HINT_BREATH_RAD_PER_S: f32 = 1.75;
/// Peak upward bob distance (HUD px) of the main-menu footer controls hint:
/// in sync with its tint breath via the cubic-smoothstep-eased
/// [`footer_hint_bob_px_eased`] runtime helper (legacy raw
/// [`footer_hint_bob_px`] unchanged), the hint sits at rest (0 px) at the
/// tint trough and lifts up to this many pixels at the tint crest, so it
/// floats gently as it brightens with zero slope at both extremes.
pub const FOOTER_HINT_BOB_PX: f32 = 1.5;
/// Base sRGB channels of the full-screen dark warm menu backdrop overlay
/// behind the menu content (`MenuBackdropOverlay`): near-black with a
/// faint warm brown cast. Alpha is layered by [`menu_backdrop_color`] /
/// [`menu_backdrop_color_eased`].
pub const MENU_BACKDROP_RGB: [f32; 3] = [0.03, 0.02, 0.015];
/// Base alpha of the menu backdrop overlay (0.40) around which the gentle
/// breathing pulse oscillates, via the cubic-smoothstep-eased
/// [`menu_backdrop_alpha_eased`] runtime helper (legacy raw
/// [`menu_backdrop_alpha`] unchanged).
pub const MENU_BACKDROP_ALPHA_BASE: f32 = 0.40;
/// Half-amplitude of the menu backdrop overlay alpha breath: alpha swings
/// between `0.40 - 0.05` (0.35) at the trough and `0.40 + 0.05` (0.45) at
/// the crest via [`menu_backdrop_alpha_eased`] (legacy raw
/// [`menu_backdrop_alpha`] unchanged), so the overlay never hides.
pub const MENU_BACKDROP_BREATH_AMP: f32 = 0.05;
/// Angular rate (radians per second) of the menu backdrop overlay alpha
/// breath: ~6.98 s per cycle at 0.9 rad/s (`TAU / 0.9`).
pub const MENU_BACKDROP_BREATH_RAD_PER_S: f32 = 0.9;
/// Stone-button palette (procedural approximation of the classic
/// bevelled stone button - no Mojang textures): mid-grey fill, lighter
/// blue-grey on hover/keyboard-select, darker inset when pressed.
const BTN_NORMAL: Color = Color::srgb(0.44, 0.44, 0.45);
/// sRGB base (trough) fill of a hovered or keyboard-selected menu button.
pub const MENU_BTN_HOVER_RGB: [f32; 3] = [0.52, 0.57, 0.69];
/// sRGB crest fill of a hovered or keyboard-selected unpressed active menu
/// button at the top of its breathing pulse: a slightly brighter blue-grey
/// that keeps the hovered fill lively in step with the scale pulse.
pub const MENU_BTN_HOVER_CREST_RGB: [f32; 3] = [0.64, 0.70, 0.84];
/// sRGB crest tint of a hovered / keyboard-selected unpressed active menu
/// button label at the top of its breathing pulse: a warm sunlit cream that
/// visibly warms the label in step with the scale and fill pulses.
pub const MENU_BTN_LABEL_CREST_RGB: [f32; 3] = [1.0, 0.93, 0.76];
const BTN_HOVER: Color = Color::srgb(
    MENU_BTN_HOVER_RGB[0],
    MENU_BTN_HOVER_RGB[1],
    MENU_BTN_HOVER_RGB[2],
);
const BTN_PRESSED: Color = Color::srgb(0.30, 0.30, 0.32);
/// Bevel strip colours: light top/left edge, dark bottom/right edge.
const BEVEL_LIGHT: Color = Color::srgb(0.68, 0.68, 0.68);
const BEVEL_DARK: Color = Color::srgb(0.22, 0.22, 0.22);
/// Hard text drop-shadow colour (classic UI text shadow).
const TEXT_SHADOW: Color = Color::srgb(0.16, 0.16, 0.16);

/// Subtle `UiTransform` scale pop for a hovered or keyboard-selected
/// menu button on the active screen.
pub const MENU_BTN_SCALE_HOVER: f32 = 1.04;
/// Subtle `UiTransform` dip for a pressed menu button on the active screen.
pub const MENU_BTN_SCALE_PRESSED: f32 = 0.97;
/// Fractional breathing amplitude of the hovered / keyboard-selected menu
/// button pulse: active hovered-or-selected unpressed buttons breathe
/// between `1.0 - MENU_BTN_PULSE_AMP` (0.98x) and `1.0 + MENU_BTN_PULSE_AMP`
/// (1.02x) around their hover scale via the cubic-smoothstep-eased
/// [`menu_button_pulse_scale_eased`] runtime helper (legacy raw
/// [`menu_button_pulse_scale`] unchanged).
pub const MENU_BTN_PULSE_AMP: f32 = 0.02;
/// Angular rate (radians per second) of the hovered / keyboard-selected menu
/// button breathing pulse (~1.57 s per full cycle at 4.0 rad/s).
pub const MENU_BTN_PULSE_RAD_PER_S: f32 = 4.0;
/// Horizontal nudge (HUD px, positive = right) applied to an active menu
/// button while it is hovered or keyboard-selected and unpressed: the button
/// shifts this far right of its resting spot via [`menu_button_nudge_px`],
/// complementing the hover scale/fill/label pulses; pressed, resting and
/// inactive buttons stay at 0 px.
pub const MENU_BTN_HOVER_NUDGE_PX: f32 = 4.0;

fn btn_color(_primary: bool, selected: bool, hovered: bool, pressed: bool) -> Color {
    if pressed {
        BTN_PRESSED
    } else if selected || hovered {
        BTN_HOVER
    } else {
        BTN_NORMAL
    }
}

/// Scale multiplier for a menu button: 1.0 for any button on an inactive
/// screen or at rest; MENU_BTN_SCALE_PRESSED when pressed on the active
/// screen; MENU_BTN_SCALE_HOVER when hovered or keyboard-selected on the
/// active screen (pressed wins over hover/selection). Always finite, in
/// [0.9, 1.1].
pub fn menu_button_scale(active: bool, selected: bool, hovered: bool, pressed: bool) -> f32 {
    if !active {
        return 1.0;
    }
    if pressed {
        MENU_BTN_SCALE_PRESSED
    } else if hovered || selected {
        MENU_BTN_SCALE_HOVER
    } else {
        1.0
    }
}

/// Legacy raw breathing scale multiplier for a hovered / keyboard-selected
/// menu button at time `t` seconds: `1.0 + MENU_BTN_PULSE_AMP * sin(t *
/// MENU_BTN_PULSE_RAD_PER_S)` (non-finite `t` returns 1.0). Bounded
/// `[1.0 - MENU_BTN_PULSE_AMP, 1.0 + MENU_BTN_PULSE_AMP]` (0.98..=1.02),
/// positive, periodic with `TAU / MENU_BTN_PULSE_RAD_PER_S`, finite and
/// deterministic. Unchanged for compatibility and tests; runtime uses
/// [`menu_button_pulse_scale_eased`]. Pure.
#[allow(dead_code)] // legacy raw menu button pulse helper kept for compatibility and tests
pub fn menu_button_pulse_scale(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + MENU_BTN_PULSE_AMP * (t * MENU_BTN_PULSE_RAD_PER_S).sin()
}

/// Legacy raw breathing fill colour for a hovered / keyboard-selected
/// unpressed active menu button at time `t` seconds, synced to the same sine
/// phase as [`menu_button_pulse_scale`]: non-finite `t` returns the base hover
/// fill [`MENU_BTN_HOVER_RGB`] exactly; otherwise `s = 0.5 + 0.5 * sin(t *
/// MENU_BTN_PULSE_RAD_PER_S)` and each sRGB channel interpolates linearly
/// from [`MENU_BTN_HOVER_RGB`] (s = 0, pulse trough) to
/// [`MENU_BTN_HOVER_CREST_RGB`] (s = 1, pulse crest, in step with the scale
/// crest), so t = 0 sits at the midpoint (0.58, 0.635, 0.765). Always
/// opaque, finite, each channel bounded between base and crest, periodic
/// with `TAU / MENU_BTN_PULSE_RAD_PER_S`, deterministic. Unchanged for
/// compatibility and tests; runtime uses [`menu_button_pulse_color_eased`].
/// Pure.
#[allow(dead_code)] // legacy raw menu button pulse helper kept for compatibility and tests
pub fn menu_button_pulse_color(t: f32) -> Color {
    if !t.is_finite() {
        return Color::srgb(
            MENU_BTN_HOVER_RGB[0],
            MENU_BTN_HOVER_RGB[1],
            MENU_BTN_HOVER_RGB[2],
        );
    }
    let s = 0.5 + 0.5 * (t * MENU_BTN_PULSE_RAD_PER_S).sin();
    Color::srgb(
        MENU_BTN_HOVER_RGB[0] + (MENU_BTN_HOVER_CREST_RGB[0] - MENU_BTN_HOVER_RGB[0]) * s,
        MENU_BTN_HOVER_RGB[1] + (MENU_BTN_HOVER_CREST_RGB[1] - MENU_BTN_HOVER_RGB[1]) * s,
        MENU_BTN_HOVER_RGB[2] + (MENU_BTN_HOVER_CREST_RGB[2] - MENU_BTN_HOVER_RGB[2]) * s,
    )
}

/// Legacy raw final animated scale for a menu button at time `t` seconds: the
/// static [`menu_button_scale`]`(active, selected, hovered, pressed)`
/// multiplied by [`menu_button_pulse_scale`]`(t)` only while the button is on
/// the active screen, unpressed and hovered or keyboard-selected (`active &&
/// (selected || hovered) && !pressed`); every other combination (inactive,
/// rest, pressed) returns the static scale exactly. Always finite and
/// positive, deterministic. Unchanged for compatibility and tests; runtime
/// uses [`menu_button_animated_scale_eased`]. Pure.
#[allow(dead_code)] // legacy raw menu button pulse helper kept for compatibility and tests
pub fn menu_button_animated_scale(
    active: bool,
    selected: bool,
    hovered: bool,
    pressed: bool,
    t: f32,
) -> f32 {
    let base = menu_button_scale(active, selected, hovered, pressed);
    if active && (selected || hovered) && !pressed {
        base * menu_button_pulse_scale(t)
    } else {
        base
    }
}

/// Horizontal nudge (HUD px, positive = right) for a menu button: an active
/// button that is hovered or keyboard-selected and not pressed returns
/// `MENU_BTN_HOVER_NUDGE_PX` (4 px), while pressed, resting and inactive
/// combinations return exactly 0.0 px, mirroring the same active set as
/// [`menu_button_animated_scale`]'s pulse. Always finite, bounded
/// `0.0..=MENU_BTN_HOVER_NUDGE_PX`, deterministic. Pure.
pub fn menu_button_nudge_px(active: bool, selected: bool, hovered: bool, pressed: bool) -> f32 {
    if active && (selected || hovered) && !pressed {
        MENU_BTN_HOVER_NUDGE_PX
    } else {
        0.0
    }
}

/// Legacy raw final fill colour for a menu button at time `t` seconds: the
/// active hovered-or-selected unpressed combination (`active && (selected ||
/// hovered) && !pressed`) returns [`menu_button_pulse_color`]`(t)`, while
/// every other combination (inactive, rest, pressed) returns the unchanged
/// [`btn_color`]`(false, selected, hovered, pressed)` value exactly (normal,
/// hover or pressed fill). Always opaque, finite, deterministic. Unchanged
/// for compatibility and tests; runtime uses [`menu_button_color_at_eased`].
/// Pure.
#[allow(dead_code)] // legacy raw menu button pulse helper kept for compatibility and tests
pub fn menu_button_color_at(
    active: bool,
    selected: bool,
    hovered: bool,
    pressed: bool,
    t: f32,
) -> Color {
    if active && (selected || hovered) && !pressed {
        menu_button_pulse_color(t)
    } else {
        btn_color(false, selected, hovered, pressed)
    }
}

/// Legacy raw breathing label colour for a hovered / keyboard-selected
/// unpressed active menu button at time `t` seconds: non-finite `t` returns
/// `base` exactly (no pulse); otherwise `s = 0.5 + 0.5 * sin(t *
/// MENU_BTN_PULSE_RAD_PER_S)` and each sRGB channel interpolates linearly
/// from `base` (s = 0, pulse trough) to [`MENU_BTN_LABEL_CREST_RGB`] (s = 1,
/// pulse crest, in step with the scale and fill pulses), preserving `base`'s
/// alpha, so a white label sits at the midpoint (1.0, 0.965, 0.88) at t = 0
/// and warms to sunlit cream at the crest. Always finite, each channel
/// bounded between base and crest, periodic with
/// `TAU / MENU_BTN_PULSE_RAD_PER_S`, deterministic. Unchanged for
/// compatibility and tests; runtime uses
/// [`menu_button_label_pulse_color_eased`]. Pure.
#[allow(dead_code)] // legacy raw menu button pulse helper kept for compatibility and tests
pub fn menu_button_label_pulse_color(base: Color, t: f32) -> Color {
    if !t.is_finite() {
        return base;
    }
    let s = 0.5 + 0.5 * (t * MENU_BTN_PULSE_RAD_PER_S).sin();
    let b = base.to_srgba();
    Color::srgba(
        b.red + (MENU_BTN_LABEL_CREST_RGB[0] - b.red) * s,
        b.green + (MENU_BTN_LABEL_CREST_RGB[1] - b.green) * s,
        b.blue + (MENU_BTN_LABEL_CREST_RGB[2] - b.blue) * s,
        b.alpha,
    )
}

/// Legacy raw final label colour for a menu button at time `t` seconds: the
/// active hovered-or-selected unpressed combination (`active && (selected ||
/// hovered) && !pressed`) returns [`menu_button_label_pulse_color`]`(base,
/// t)`, while every other combination (inactive, rest, pressed) returns
/// `base` exactly. Always finite and deterministic. Unchanged for
/// compatibility and tests; runtime uses
/// [`menu_button_label_color_at_eased`]. Pure.
#[allow(dead_code)] // legacy raw menu button pulse helper kept for compatibility and tests
pub fn menu_button_label_color_at(
    base: Color,
    active: bool,
    selected: bool,
    hovered: bool,
    pressed: bool,
    t: f32,
) -> Color {
    if active && (selected || hovered) && !pressed {
        menu_button_label_pulse_color(base, t)
    } else {
        base
    }
}

/// Cubic-smoothstep-eased breathing scale multiplier for a hovered /
/// keyboard-selected menu button at time `t` seconds: non-finite `t` returns
/// 1.0; otherwise `w = (0.5 + 0.5 * sin(t * MENU_BTN_PULSE_RAD_PER_S))
/// .clamp(0.0, 1.0)`, `e = w * w * (3.0 - 2.0 * w)` and the result is
/// `1.0 + MENU_BTN_PULSE_AMP * (2.0 * e - 1.0)`. Has zero slope at the crest
/// and trough and moves faster through the shoulders than the legacy raw
/// [`menu_button_pulse_scale`], while matching it at the crest (1.02),
/// trough (0.98) and crossings (1.0 at t = 0). Bounded `0.98..=1.02`,
/// positive, periodic with `TAU / MENU_BTN_PULSE_RAD_PER_S`, finite and
/// deterministic. Pure.
pub fn menu_button_pulse_scale_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let w = (0.5 + 0.5 * (t * MENU_BTN_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = smoothstep01(w);
    1.0 + MENU_BTN_PULSE_AMP * (2.0 * e - 1.0)
}

/// Cubic-smoothstep-eased breathing fill colour for a hovered /
/// keyboard-selected unpressed active menu button at time `t` seconds:
/// non-finite `t` returns the base hover fill [`MENU_BTN_HOVER_RGB`] exactly
/// (same fallback as the legacy raw [`menu_button_pulse_color`]); otherwise
/// `w = (0.5 + 0.5 * sin(t * MENU_BTN_PULSE_RAD_PER_S)).clamp(0.0, 1.0)` is
/// mapped through the cubic smoothstep `e = w * w * (3.0 - 2.0 * w)` and each
/// sRGB channel interpolates linearly from [`MENU_BTN_HOVER_RGB`] (e = 0,
/// trough) to [`MENU_BTN_HOVER_CREST_RGB`] (e = 1, crest). Has zero slope at
/// the crest and trough and faster shoulders than the legacy raw helper,
/// while matching it at the crest, trough and crossings (t = 0 sits at the
/// midpoint 0.58, 0.635, 0.765). Always opaque, finite, each channel bounded
/// between base and crest, periodic with `TAU / MENU_BTN_PULSE_RAD_PER_S`,
/// deterministic. Pure.
pub fn menu_button_pulse_color_eased(t: f32) -> Color {
    if !t.is_finite() {
        return Color::srgb(
            MENU_BTN_HOVER_RGB[0],
            MENU_BTN_HOVER_RGB[1],
            MENU_BTN_HOVER_RGB[2],
        );
    }
    let w = (0.5 + 0.5 * (t * MENU_BTN_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = smoothstep01(w);
    Color::srgb(
        MENU_BTN_HOVER_RGB[0] + (MENU_BTN_HOVER_CREST_RGB[0] - MENU_BTN_HOVER_RGB[0]) * e,
        MENU_BTN_HOVER_RGB[1] + (MENU_BTN_HOVER_CREST_RGB[1] - MENU_BTN_HOVER_RGB[1]) * e,
        MENU_BTN_HOVER_RGB[2] + (MENU_BTN_HOVER_CREST_RGB[2] - MENU_BTN_HOVER_RGB[2]) * e,
    )
}

/// Cubic-smoothstep-eased final animated scale for a menu button at time `t`
/// seconds: the same static [`menu_button_scale`]`(active, selected, hovered,
/// pressed)` as the legacy raw wrapper multiplied by
/// [`menu_button_pulse_scale_eased`]`(t)` only while the button is on the
/// active screen, unpressed and hovered or keyboard-selected (`active &&
/// (selected || hovered) && !pressed`); every other combination (inactive,
/// rest, pressed) returns the static scale exactly. Always finite and
/// positive, deterministic. Pure.
pub fn menu_button_animated_scale_eased(
    active: bool,
    selected: bool,
    hovered: bool,
    pressed: bool,
    t: f32,
) -> f32 {
    let base = menu_button_scale(active, selected, hovered, pressed);
    if active && (selected || hovered) && !pressed {
        base * menu_button_pulse_scale_eased(t)
    } else {
        base
    }
}

/// Cubic-smoothstep-eased final fill colour for a menu button at time `t`
/// seconds: the active hovered-or-selected unpressed combination (`active &&
/// (selected || hovered) && !pressed`) returns
/// [`menu_button_pulse_color_eased`]`(t)`, while every other combination
/// (inactive, rest, pressed) returns the unchanged [`btn_color`]`(false,
/// selected, hovered, pressed)` value exactly (normal, hover or pressed
/// fill). Always opaque, finite, deterministic. Pure.
pub fn menu_button_color_at_eased(
    active: bool,
    selected: bool,
    hovered: bool,
    pressed: bool,
    t: f32,
) -> Color {
    if active && (selected || hovered) && !pressed {
        menu_button_pulse_color_eased(t)
    } else {
        btn_color(false, selected, hovered, pressed)
    }
}

/// Cubic-smoothstep-eased breathing label colour for a hovered /
/// keyboard-selected unpressed active menu button at time `t` seconds:
/// non-finite `t` returns `base` exactly; otherwise `w = (0.5 + 0.5 *
/// sin(t * MENU_BTN_PULSE_RAD_PER_S)).clamp(0.0, 1.0)` is mapped through the
/// cubic smoothstep `e = w * w * (3.0 - 2.0 * w)` and each sRGB channel
/// interpolates linearly from `base` (e = 0, trough) to
/// [`MENU_BTN_LABEL_CREST_RGB`] (e = 1, crest), preserving `base`'s alpha
/// exactly. Has zero slope at the crest and trough and faster shoulders than
/// the legacy raw [`menu_button_label_pulse_color`], while matching it at the
/// crest, trough and crossings (a white label sits at the midpoint 1.0,
/// 0.965, 0.88 at t = 0). Always finite, each channel bounded between base
/// and crest, periodic with `TAU / MENU_BTN_PULSE_RAD_PER_S`, deterministic.
/// Pure.
pub fn menu_button_label_pulse_color_eased(base: Color, t: f32) -> Color {
    if !t.is_finite() {
        return base;
    }
    let w = (0.5 + 0.5 * (t * MENU_BTN_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = smoothstep01(w);
    let b = base.to_srgba();
    Color::srgba(
        b.red + (MENU_BTN_LABEL_CREST_RGB[0] - b.red) * e,
        b.green + (MENU_BTN_LABEL_CREST_RGB[1] - b.green) * e,
        b.blue + (MENU_BTN_LABEL_CREST_RGB[2] - b.blue) * e,
        b.alpha,
    )
}

/// Cubic-smoothstep-eased final label colour for a menu button at time `t`
/// seconds: the active hovered-or-selected unpressed combination (`active &&
/// (selected || hovered) && !pressed`) returns
/// [`menu_button_label_pulse_color_eased`]`(base, t)`, while every other
/// combination (inactive, rest, pressed) returns `base` exactly. Always
/// finite and deterministic. Pure.
pub fn menu_button_label_color_at_eased(
    base: Color,
    active: bool,
    selected: bool,
    hovered: bool,
    pressed: bool,
    t: f32,
) -> Color {
    if active && (selected || hovered) && !pressed {
        menu_button_label_pulse_color_eased(base, t)
    } else {
        base
    }
}

/// Whether keyboard row navigation moved the selection and should play the
/// soft `UiHover` tick (same cue as pointer hover). Pure: true only when
/// the selected index before and after the ArrowUp/ArrowDown handling
/// differ (wraps included), so single-row screens, opposite arrows that
/// net out and screen-change resets stay silent.
pub fn menu_nav_tick_needed(before: usize, after: usize) -> bool {
    before != after
}

pub fn install(app: &mut App) {
    app.init_resource::<MenuState>();
    app.init_resource::<CreditsState>();
    app.init_resource::<HoverTracker>();
    // Load BEFORE the first Update - i.e. before render.rs's adapter
    // probe system can overwrite QualitySettings - and apply to the
    // resources render/audio install() already inserted (main.rs wires
    // render → game → hud → audio → ... → menu last).
    let user = UserSettings::load_default();
    if let Some(mut q) = app.world_mut().get_resource_mut::<QualitySettings>() {
        apply_quality_choice(&mut q, &user.persisted);
    }
    if let Some(mut a) = app.world_mut().get_resource_mut::<AudioSettings>() {
        apply_audio(&mut a, &user.persisted);
    }
    // Screenshot aid: BR_MENU_SCREEN=settings|credits|controls starts there.
    let initial_screen = match std::env::var("BR_MENU_SCREEN").as_deref() {
        Ok("settings") => MenuScreen::Settings,
        Ok("credits") => MenuScreen::Credits,
        Ok("controls") => MenuScreen::Controls,
        _ => MenuScreen::Main,
    };
    if let Some(mut m) = app.world_mut().get_resource_mut::<MenuState>() {
        m.screen = initial_screen;
        m.seen_screen = initial_screen;
        m.splash_screen = initial_screen;
    }
    app.insert_resource(user)
        .insert_resource(PendingAction::default())
        .insert_resource(RuntimeSync {
            snapshot: None,
            settle_pending: true,
        })
        .add_systems(Startup, (spawn_menu, apply_initial_window).chain())
        .add_systems(
            Update,
            (
                menu_keyboard,
                handle_menu_action,
                quit_on_request,
                fullscreen_hotkey,
                reroll_splash_on_main_open,
                sync_quality_with_user,
                sync_menu_visibility,
                sync_menu_cursor,
                update_menu_texts,
                style_menu_buttons,
                style_menu_button_labels,
                pulse_splash,
                pulse_wordmark,
                pulse_footer_hint,
                breathe_menu_backdrop,
            )
                .chain(),
        );
}

fn apply_initial_window(
    user: Res<UserSettings>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    for mut w in windows.iter_mut() {
        apply_window(&mut w, &user.persisted);
    }
}

fn panel_node() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        row_gap: Val::Px(12.0),
        ..default()
    }
}

fn label(
    commands: &mut Commands,
    parent: Entity,
    text: &str,
    font_size: f32,
    color: Color,
) -> Entity {
    commands
        .spawn((
            Text::new(text.to_string()),
            TextFont {
                font_size: FontSize::Px(font_size),
                ..default()
            },
            TextColor(color),
            ChildOf(parent),
            Name::new(text.to_string()),
        ))
        .id()
}

/// Label with the classic hard drop shadow (`TextShadow`, verified in
/// bevy_ui 0.20.1 `widget/text.rs`).
fn shadowed_label(
    commands: &mut Commands,
    parent: Entity,
    text: &str,
    font_size: f32,
    color: Color,
    shadow_px: f32,
) -> Entity {
    let e = label(commands, parent, text, font_size, color);
    commands.entity(e).insert(TextShadow {
        offset: Vec2::splat(shadow_px),
        color: TEXT_SHADOW,
    });
    e
}

fn observe_action(commands: &mut Commands, entity: Entity, action: MenuAction) {
    commands.entity(entity).observe(
        move |_: On<Activate>,
              mut p: ResMut<PendingAction>,
              queue: Option<ResMut<crate::audio::AudioEventQueue>>| {
            p.0 = Some(action);
            // Classic UI click (audio.rs maps UiClick → click_*.ogg).
            if let Some(mut q) = queue {
                q.push_event(crate::audio::SfxEvent::UiClick);
            }
        },
    );
}

/// One menu button: headless `ui_widgets::Button` + `Hovered` (picking
/// state the example bundle carries) styled with `Node`/`BackgroundColor`
/// and a centred `Text` child. Click handling is attached by the caller
/// as an `On<Activate>` observer (via [`observe_action`]). Returns
/// `(button, text label)` so settings rows can tag the label.
fn menu_button(
    commands: &mut Commands,
    parent: Entity,
    text: &str,
    screen: MenuScreen,
    idx: usize,
    primary: bool,
) -> Entity {
    menu_button_sized(
        commands,
        parent,
        text,
        screen,
        idx,
        primary,
        320.0,
        48.0,
        Color::WHITE,
    )
    .0
}

#[allow(clippy::too_many_arguments)]
fn menu_button_sized(
    commands: &mut Commands,
    parent: Entity,
    text: &str,
    screen: MenuScreen,
    idx: usize,
    primary: bool,
    width: f32,
    height: f32,
    text_color: Color,
) -> (Entity, Entity) {
    // Stone button: square corners, 2px black border, bevel strips
    // (light top edge, dark bottom edge) approximated with child nodes.
    let btn = commands
        .spawn((
            UiButton,
            Hovered::default(),
            MenuBtn {
                screen,
                idx,
                primary,
            },
            Node {
                width: Val::Px(width),
                height: Val::Px(height),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(0.0)),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BorderColor {
                top: Color::BLACK,
                right: Color::BLACK,
                bottom: Color::BLACK,
                left: Color::BLACK,
            },
            BackgroundColor(btn_color(primary, false, false, false)),
            UiTransform::IDENTITY,
            ChildOf(parent),
            Name::new(format!("MenuButton_{text}")),
        ))
        .id();
    let bevel = |commands: &mut Commands, top: bool, color: Color| {
        let mut node = Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Px(2.0),
            ..default()
        };
        if top {
            node.top = Val::Px(0.0);
        } else {
            node.bottom = Val::Px(0.0);
        }
        commands.spawn((
            node,
            BackgroundColor(color),
            ChildOf(btn),
            Name::new(if top { "BevelTop" } else { "BevelBottom" }),
        ));
    };
    bevel(commands, true, BEVEL_LIGHT);
    bevel(commands, false, BEVEL_DARK);
    let text_entity = label(commands, btn, text, 18.0, text_color);
    commands.entity(text_entity).insert(TextShadow {
        offset: Vec2::splat(2.0),
        color: TEXT_SHADOW,
    });
    commands.entity(text_entity).insert(MenuBtnLabel {
        button: btn,
        base: text_color,
    });
    (btn, text_entity)
}

/// Settings row: label on the left, value button on the right. The
/// value label is refreshed every frame by `update_menu_texts`.
/// Compact 32px row / 30px button height keeps the 15-row Settings panel
/// within 720p alongside the heading, summary, hint and Back button.
#[allow(clippy::too_many_arguments)]
fn setting_row(
    commands: &mut Commands,
    parent: Entity,
    row_label: &str,
    kind: SettingKind,
    idx: usize,
    action: MenuAction,
) {
    let row = commands
        .spawn((
            Node {
                width: Val::Px(540.0),
                height: Val::Px(32.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: Val::Px(16.0),
                ..default()
            },
            ChildOf(parent),
            Name::new(format!("SettingRow_{row_label}")),
        ))
        .id();
    shadowed_label(commands, row, row_label, 17.0, Color::WHITE, 2.0);
    let (btn, value) = menu_button_sized(
        commands,
        row,
        "...",
        MenuScreen::Settings,
        idx,
        false,
        230.0,
        30.0,
        Color::WHITE,
    );
    observe_action(commands, btn, action);
    commands.entity(value).insert(SettingValueText(kind));
}

/// Deterministic per-pixel hash for the procedural dirt backdrop.
fn dirt_hash(x: u32, y: u32) -> u32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE3D);
    h ^ (h >> 16)
}

/// Procedural dirt-noise pixels (RGBA8): browns with darker clods and
/// rare light pebbles. Original generated art - no extracted game
/// textures. Pure fn so tests can verify size/non-uniformity.
fn dirt_pixels(width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let h = dirt_hash(x, y);
            let bucket = h % 100;
            let (r, g, b): (u8, u8, u8) = if bucket < 10 {
                (92, 64, 42) // dark clod
            } else if bucket > 93 {
                (172, 134, 94) // light pebble
            } else {
                let t = ((h >> 8) % 1000) as f32 / 1000.0;
                let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
                (lerp(116, 150), lerp(82, 114), lerp(55, 78))
            };
            let i = ((y * width + x) * 4) as usize;
            out[i] = r;
            out[i + 1] = g;
            out[i + 2] = b;
            out[i + 3] = 255;
        }
    }
    out
}

/// Build the tiling dirt backdrop texture (nearest + repeat wrap so
/// `NodeImageMode::Tiled` repeats cleanly).
fn dirt_texture(images: &mut Assets<BevyImage>) -> Handle<BevyImage> {
    let size = 64;
    let mut img = BevyImage::new_fill(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &dirt_pixels(size, size),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::nearest();
    let desc = img.sampler.get_or_init_descriptor();
    desc.address_mode_u = ImageAddressMode::Repeat;
    desc.address_mode_v = ImageAddressMode::Repeat;
    images.add(img)
}

/// Angled splash lines (original jokes in the classic yellow-splash
/// slot). One is picked per menu open, and a fresh one is re-rolled
/// whenever the menu transitions back into [`MenuScreen::Main`] via
/// [`next_splash`] / [`reroll_splash_on_main_open`].
const SPLASHES: [&str; 18] = [
    "100% voxel!",
    "Also try grappling!",
    "Now with 20% more zone!",
    "Punch trees responsibly!",
    "Loot responsibly!",
    "Every block counts!",
    "Watch your six!",
    "Now 64 metres wide!",
    "Drop. Loot. Survive.",
    "Aim for the head!",
    "Terms and conditions apply!",
    "100% creeper free!",
    "Runs on Vulkan!",
    "No blocks were harmed!",
    "Splashes! Splashes everywhere!",
    "Now with dust motes!",
    "Sunbeams included!",
    "Zone wall says hi!",
];

fn pick_splash(seed: u64) -> &'static str {
    let mut s = seed;
    let idx = (crate::audio::lcg_next(&mut s) as usize) % SPLASHES.len();
    SPLASHES[idx]
}

/// Advances `seed` with the shared LCG and returns `(next_seed, line)` for
/// the next splash re-roll: `lcg_next` of `seed`, and `pick_splash` of that
/// new seed. Deterministic; the line is always one of [`SPLASHES`].
pub fn next_splash(seed: u64) -> (u64, &'static str) {
    let mut s = seed;
    let next = crate::audio::lcg_next(&mut s);
    (next, pick_splash(next))
}

#[derive(Component)]
struct SplashText;

#[derive(Component)]
struct WordmarkText;

#[derive(Component)]
struct FooterHintText;

/// Marker on the full-screen dark warm overlay behind menu content whose
/// alpha breathes via [`breathe_menu_backdrop`].
#[derive(Component)]
struct MenuBackdropOverlay;

/// Re-roll the splash text whenever the menu transitions back into
/// [`MenuScreen::Main`] from another screen (Back from Settings/Credits/
/// Controls, or returning from a match via `Hidden`). Startup and
/// intra-Main frames leave the splash and seed untouched. Runs after
/// `handle_menu_action` so Back -> Main re-rolls in the same frame.
fn reroll_splash_on_main_open(
    mut menu: ResMut<MenuState>,
    mut splashes: Query<&mut Text, With<SplashText>>,
) {
    if menu.screen == menu.splash_screen {
        return;
    }
    let prev = menu.splash_screen;
    menu.splash_screen = menu.screen;
    if menu.screen == MenuScreen::Main && prev != MenuScreen::Main {
        let (seed, line) = next_splash(menu.splash_seed);
        menu.splash_seed = seed;
        for mut text in &mut splashes {
            text.0 = line.to_string();
        }
    }
}

/// Scale of the main-menu splash text at time `t` seconds: a sine pulse
/// around 1.0 with amplitude [`SPLASH_PULSE_AMP`] at
/// [`SPLASH_PULSE_RAD_PER_S`]. Non-finite `t` returns 1.0 (rest scale, no
/// NaN in the UI transform). Always finite, bounded `1.0 - AMP ..= 1.0 +
/// AMP`, deterministic. Pure.
#[allow(dead_code)] // legacy raw splash helpers kept for compatibility and tests; runtime uses splash_pulse_scale_eased
pub fn splash_pulse_scale(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + SPLASH_PULSE_AMP * (t * SPLASH_PULSE_RAD_PER_S).sin()
}

/// sRGB colour of the main-menu splash text at time `t` seconds: a sine
/// pulse in sync with [`splash_pulse_scale`] via
/// `s = 0.5 + 0.5 * sin(t * SPLASH_PULSE_RAD_PER_S)` (same phase, so the
/// scale crest and the brightest tint coincide), interpolating each
/// channel from [`SPLASH_TINT_BASE_RGB`] (s = 0, trough) to
/// [`SPLASH_TINT_CREST_RGB`] (s = 1, crest). Non-finite `t` returns the
/// base tint. Always finite, every channel bounded between base and
/// crest, deterministic. Pure.
#[allow(dead_code)] // legacy raw splash helpers kept for compatibility and tests; runtime uses splash_pulse_tint_eased
pub fn splash_pulse_tint(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return SPLASH_TINT_BASE_RGB;
    }
    let s = 0.5 + 0.5 * (t * SPLASH_PULSE_RAD_PER_S).sin();
    [
        SPLASH_TINT_BASE_RGB[0] + (SPLASH_TINT_CREST_RGB[0] - SPLASH_TINT_BASE_RGB[0]) * s,
        SPLASH_TINT_BASE_RGB[1] + (SPLASH_TINT_CREST_RGB[1] - SPLASH_TINT_BASE_RGB[1]) * s,
        SPLASH_TINT_BASE_RGB[2] + (SPLASH_TINT_CREST_RGB[2] - SPLASH_TINT_BASE_RGB[2]) * s,
    ]
}

/// Rotation (degrees) of the main-menu splash text at time `t` seconds:
/// [`SPLASH_BASE_ROT_DEG`] plus
/// `SPLASH_ROT_AMP_DEG * sin(t * SPLASH_PULSE_RAD_PER_S)`, so the tilt
/// sways in phase with the scale and tint pulse (upright at the crest,
/// flatter at the trough). Non-finite `t` returns the resting
/// [`SPLASH_BASE_ROT_DEG`]. Bounded `-16.5..=-11.5`, finite and
/// deterministic. Pure.
#[allow(dead_code)] // legacy raw splash helpers kept for compatibility and tests; runtime uses splash_pulse_rotation_deg_eased
pub fn splash_pulse_rotation_deg(t: f32) -> f32 {
    if !t.is_finite() {
        return SPLASH_BASE_ROT_DEG;
    }
    SPLASH_BASE_ROT_DEG + SPLASH_ROT_AMP_DEG * (t * SPLASH_PULSE_RAD_PER_S).sin()
}

/// Vertical bob (HUD px, positive = up on screen) of the main-menu splash
/// text at time `t` seconds: `SPLASH_BOB_AMP_PX * sin(t *
/// SPLASH_PULSE_RAD_PER_S)`, so the splash floats up in phase with the
/// scale/tint crest and down at the trough. Non-finite `t` returns `0.0`
/// (rest). Bounded `-SPLASH_BOB_AMP_PX..=SPLASH_BOB_AMP_PX` (2 px),
/// periodic with `TAU / SPLASH_PULSE_RAD_PER_S`, finite and deterministic.
/// Pure.
#[allow(dead_code)] // legacy raw splash helpers kept for compatibility and tests; runtime uses splash_pulse_bob_px_eased
pub fn splash_pulse_bob_px(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    SPLASH_BOB_AMP_PX * (t * SPLASH_PULSE_RAD_PER_S).sin()
}

/// Cubic-smoothstep-eased breath weight of the main-menu splash pulse at
/// time `t` seconds: non-finite `t` returns 0.5 (midpoint fallback, matching
/// eased scale 1.0, zero rotation bob and neutral tint); otherwise the raw
/// sine weight `w = (0.5 + 0.5 * sin(t * SPLASH_PULSE_RAD_PER_S)).clamp(0.0,
/// 1.0)` is mapped through the cubic smoothstep `e = w * w * (3.0 - 2.0 * w)`,
/// so the curve has zero slope at the crest and trough and moves faster
/// through the shoulders than the raw sine. Equals the raw weight at the
/// crest, trough and zero crossings, bounded `0.0..=1.0`, deterministic.
/// Pure.
pub fn splash_breath_weight_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.5;
    }
    let w = (0.5 + 0.5 * (t * SPLASH_PULSE_RAD_PER_S).sin()).clamp(0.0, 1.0);
    w * w * (3.0 - 2.0 * w)
}

/// Smoothstep-eased scale of the main-menu splash text at time `t` seconds:
/// non-finite `t` returns 1.0 (rest scale); otherwise the formula is `1.0 +
/// SPLASH_PULSE_AMP * (2.0 * splash_breath_weight_eased(t) - 1.0)`, bounded
/// between `1.0 - SPLASH_PULSE_AMP` and `1.0 + SPLASH_PULSE_AMP` (0.91..=1.09).
/// Matches the legacy [`splash_pulse_scale`] at the pulse crest, trough and
/// zero crossings, with zero slope at the crest/trough and a faster, stronger
/// shoulder on the upper half of the pulse. Always finite, deterministic.
/// Pure.
pub fn splash_pulse_scale_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + SPLASH_PULSE_AMP * (2.0 * splash_breath_weight_eased(t) - 1.0)
}

/// Smoothstep-eased sRGB colour of the main-menu splash text at time `t`
/// seconds: non-finite `t` returns [`SPLASH_TINT_BASE_RGB`]; otherwise each
/// channel interpolates from [`SPLASH_TINT_BASE_RGB`] (neutral, weight 0) to
/// [`SPLASH_TINT_CREST_RGB`] (crest, weight 1) using
/// `s = splash_breath_weight_eased(t)`. Matches the legacy [`splash_pulse_tint`]
/// at the crest, trough and zero crossings; every channel bounded between
/// base and crest, always finite, deterministic. Pure.
pub fn splash_pulse_tint_eased(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return SPLASH_TINT_BASE_RGB;
    }
    let s = splash_breath_weight_eased(t);
    [
        SPLASH_TINT_BASE_RGB[0] + (SPLASH_TINT_CREST_RGB[0] - SPLASH_TINT_BASE_RGB[0]) * s,
        SPLASH_TINT_BASE_RGB[1] + (SPLASH_TINT_CREST_RGB[1] - SPLASH_TINT_BASE_RGB[1]) * s,
        SPLASH_TINT_BASE_RGB[2] + (SPLASH_TINT_CREST_RGB[2] - SPLASH_TINT_BASE_RGB[2]) * s,
    ]
}

/// Smoothstep-eased rotation (degrees) of the main-menu splash text at time
/// `t` seconds: non-finite `t` returns [`SPLASH_BASE_ROT_DEG`]; otherwise
/// `SPLASH_BASE_ROT_DEG + SPLASH_ROT_AMP_DEG * (2.0 *
/// splash_breath_weight_eased(t) - 1.0)`, so the tilt sways in phase with the
/// eased scale and tint pulse (upright -11.5 degrees at the crest, flatter
/// -16.5 degrees at the trough). Matches the legacy
/// [`splash_pulse_rotation_deg`] at the crest, trough and zero crossings;
/// bounded `-16.5..=-11.5`, finite, deterministic. Pure.
pub fn splash_pulse_rotation_deg_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return SPLASH_BASE_ROT_DEG;
    }
    SPLASH_BASE_ROT_DEG + SPLASH_ROT_AMP_DEG * (2.0 * splash_breath_weight_eased(t) - 1.0)
}

/// Smoothstep-eased vertical bob (HUD px, positive = up on screen) of the
/// main-menu splash text at time `t` seconds: non-finite `t` returns `0.0`;
/// otherwise `SPLASH_BOB_AMP_PX * (2.0 * splash_breath_weight_eased(t) -
/// 1.0)`, so the splash floats up +2 px at the eased crest and down -2 px at
/// the trough, in phase with the eased scale, tint and rotation. Matches the
/// legacy [`splash_pulse_bob_px`] at the crest, trough and zero crossings;
/// bounded `-SPLASH_BOB_AMP_PX..=SPLASH_BOB_AMP_PX`, finite, deterministic.
/// Pure.
pub fn splash_pulse_bob_px_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    SPLASH_BOB_AMP_PX * (2.0 * splash_breath_weight_eased(t) - 1.0)
}

/// sRGB tint of the main-menu wordmark at time `t` seconds: non-finite `t`
/// returns the base trough tint [`WORDMARK_TINT_BASE_RGB`]; otherwise
/// `s = 0.5 + 0.5 * sin(t * WORDMARK_BREATH_RAD_PER_S)` and each channel
/// interpolates linearly from base (s = 0, trough) to crest (s = 1, crest),
/// so the title breathes gently between silver-white and pure white with
/// t = 0 at the midpoint (0.95, 0.95, 0.96). Always opaque, finite, each
/// channel bounded between base and crest, periodic with
/// `TAU / WORDMARK_BREATH_RAD_PER_S`, deterministic. Pure.
#[allow(dead_code)] // legacy raw menu-breath helper kept for compatibility and tests
pub fn wordmark_tint(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return WORDMARK_TINT_BASE_RGB;
    }
    let s = 0.5 + 0.5 * (t * WORDMARK_BREATH_RAD_PER_S).sin();
    [
        WORDMARK_TINT_BASE_RGB[0] + (WORDMARK_TINT_CREST_RGB[0] - WORDMARK_TINT_BASE_RGB[0]) * s,
        WORDMARK_TINT_BASE_RGB[1] + (WORDMARK_TINT_CREST_RGB[1] - WORDMARK_TINT_BASE_RGB[1]) * s,
        WORDMARK_TINT_BASE_RGB[2] + (WORDMARK_TINT_CREST_RGB[2] - WORDMARK_TINT_BASE_RGB[2]) * s,
    ]
}

/// Opaque sRGB [`Color`] of the main-menu wordmark at time `t` seconds:
/// wraps [`wordmark_tint`]`(t)` in `Color::srgb`. Non-finite `t` returns the
/// base trough tint colour. Pure.
#[allow(dead_code)] // legacy raw menu-breath helper kept for compatibility and tests
pub fn wordmark_color(t: f32) -> Color {
    let c = wordmark_tint(t);
    Color::srgb(c[0], c[1], c[2])
}

/// Scale multiplier for the main-menu wordmark's gentle breath at time `t`
/// seconds: non-finite `t` returns 1.0 (resting scale); otherwise `1.0 +
/// WORDMARK_BREATH_SCALE_AMP * sin(t * WORDMARK_BREATH_RAD_PER_S)`,
/// oscillating between 0.975 (trough, in step with the base silver-white
/// tint) and 1.025 (crest, in step with the pure-white wordmark tint).
/// Always finite and positive, bounded `[1.0 - WORDMARK_BREATH_SCALE_AMP,
/// 1.0 + WORDMARK_BREATH_SCALE_AMP]` (0.975..=1.025), periodic with
/// `TAU / WORDMARK_BREATH_RAD_PER_S`, deterministic. Pure.
#[allow(dead_code)] // legacy raw menu-breath helper kept for compatibility and tests
pub fn wordmark_breath_scale(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    1.0 + WORDMARK_BREATH_SCALE_AMP * (t * WORDMARK_BREATH_RAD_PER_S).sin()
}

/// sRGB tint of the main-menu footer controls hint at time `t` seconds:
/// non-finite `t` returns the base trough tint [`FOOTER_HINT_TINT_BASE_RGB`];
/// otherwise `s = 0.5 + 0.5 * sin(t * FOOTER_HINT_BREATH_RAD_PER_S)` and
/// each channel interpolates linearly from base (s = 0, trough) to crest
/// (s = 1, crest), so the hint breathes gently between muted grey and a
/// brighter cool grey with t = 0 at the midpoint (0.735, 0.745, 0.79).
/// Always opaque, finite, each channel bounded between base and crest,
/// periodic with `TAU / FOOTER_HINT_BREATH_RAD_PER_S`, deterministic. Pure.
#[allow(dead_code)] // legacy raw menu-breath helper kept for compatibility and tests
pub fn footer_hint_tint(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return FOOTER_HINT_TINT_BASE_RGB;
    }
    let s = 0.5 + 0.5 * (t * FOOTER_HINT_BREATH_RAD_PER_S).sin();
    [
        FOOTER_HINT_TINT_BASE_RGB[0]
            + (FOOTER_HINT_TINT_CREST_RGB[0] - FOOTER_HINT_TINT_BASE_RGB[0]) * s,
        FOOTER_HINT_TINT_BASE_RGB[1]
            + (FOOTER_HINT_TINT_CREST_RGB[1] - FOOTER_HINT_TINT_BASE_RGB[1]) * s,
        FOOTER_HINT_TINT_BASE_RGB[2]
            + (FOOTER_HINT_TINT_CREST_RGB[2] - FOOTER_HINT_TINT_BASE_RGB[2]) * s,
    ]
}

/// Opaque sRGB [`Color`] of the main-menu footer controls hint at time `t`
/// seconds: wraps [`footer_hint_tint`]`(t)` in `Color::srgb`. Non-finite `t`
/// returns the base trough tint colour. Pure.
#[allow(dead_code)] // legacy raw menu-breath helper kept for compatibility and tests
pub fn footer_hint_color(t: f32) -> Color {
    let c = footer_hint_tint(t);
    Color::srgb(c[0], c[1], c[2])
}

/// Upward bob offset (HUD px, positive = upward; applied as `-bob` on
/// `UiTransform.translation` y because negative Y is upward on screen) of
/// the main-menu footer controls hint at time `t` seconds: non-finite `t`
/// returns 0.0 (rest); otherwise `s = 0.5 + 0.5 * sin(t *
/// FOOTER_HINT_BREATH_RAD_PER_S)` (same phase as the tint breath, 0 at the
/// trough, 1 at the crest) and returns `FOOTER_HINT_BOB_PX * s`, rising from
/// 0 px at the tint trough to `FOOTER_HINT_BOB_PX` (1.5 px) at the tint
/// crest. Always finite, bounded `0.0..=FOOTER_HINT_BOB_PX`, non-negative,
/// periodic with `TAU / FOOTER_HINT_BREATH_RAD_PER_S` (~3.6 s),
/// deterministic. Pure.
#[allow(dead_code)] // legacy raw menu-breath helper kept for compatibility and tests
pub fn footer_hint_bob_px(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let s = 0.5 + 0.5 * (t * FOOTER_HINT_BREATH_RAD_PER_S).sin();
    FOOTER_HINT_BOB_PX * s
}

/// Alpha of the full-screen menu backdrop overlay at time `t` seconds: non-finite `t`
/// returns `MENU_BACKDROP_ALPHA_BASE` (0.40) exactly; otherwise
/// `MENU_BACKDROP_ALPHA_BASE + MENU_BACKDROP_BREATH_AMP * (t * MENU_BACKDROP_BREATH_RAD_PER_S).sin()`,
/// a slow alpha breath bounded `[0.35, 0.45]`, always positive, periodic with period
/// `TAU / MENU_BACKDROP_BREATH_RAD_PER_S` (~6.98 s), finite and deterministic. Pure.
pub fn menu_backdrop_alpha(t: f32) -> f32 {
    if !t.is_finite() {
        return MENU_BACKDROP_ALPHA_BASE;
    }
    MENU_BACKDROP_ALPHA_BASE + MENU_BACKDROP_BREATH_AMP * (t * MENU_BACKDROP_BREATH_RAD_PER_S).sin()
}

/// Full `BackgroundColor` for the menu backdrop overlay at time `t` seconds: the fixed
/// sRGB channels `MENU_BACKDROP_RGB` with alpha [`menu_backdrop_alpha`]`(t)`
/// (non-finite `t` gives base alpha 0.40 exactly). RGB channels always keep the
/// original `(0.03, 0.02, 0.015)`; alpha bounded `[0.35, 0.45]`; periodic with
/// `TAU / MENU_BACKDROP_BREATH_RAD_PER_S`; finite and deterministic. Pure.
pub fn menu_backdrop_color(t: f32) -> Color {
    Color::srgba(
        MENU_BACKDROP_RGB[0],
        MENU_BACKDROP_RGB[1],
        MENU_BACKDROP_RGB[2],
        menu_backdrop_alpha(t),
    )
}

/// Cubic smoothstep of a weight already clamped to `0.0..=1.0`: maps the raw
/// sine breath `w` through `w * w * (3.0 - 2.0 * w)` so the display curve has
/// zero slope at the crest and trough and moves faster through the shoulders.
/// Pure.
fn smoothstep01(w: f32) -> f32 {
    w * w * (3.0 - 2.0 * w)
}

/// Cubic-smoothstep-eased sRGB tint of the main-menu wordmark at time `t`
/// seconds: non-finite `t` returns the base trough tint
/// [`WORDMARK_TINT_BASE_RGB`]; otherwise `w = (0.5 + 0.5 * sin(t *
/// WORDMARK_BREATH_RAD_PER_S)).clamp(0.0, 1.0)` is mapped through the cubic
/// smoothstep `e = w * w * (3.0 - 2.0 * w)` and each channel interpolates
/// linearly from base (e = 0, trough) to crest (e = 1, crest). Has zero slope
/// at the crest and trough and moves faster through the shoulders than the
/// legacy raw [`wordmark_tint`], while matching it at the crest, trough and
/// zero crossings (t = 0 sits at the midpoint 0.95, 0.95, 0.96). Always
/// opaque, finite, each channel bounded between base and crest, deterministic.
/// Pure.
pub fn wordmark_tint_eased(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return WORDMARK_TINT_BASE_RGB;
    }
    let w = (0.5 + 0.5 * (t * WORDMARK_BREATH_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = smoothstep01(w);
    [
        WORDMARK_TINT_BASE_RGB[0] + (WORDMARK_TINT_CREST_RGB[0] - WORDMARK_TINT_BASE_RGB[0]) * e,
        WORDMARK_TINT_BASE_RGB[1] + (WORDMARK_TINT_CREST_RGB[1] - WORDMARK_TINT_BASE_RGB[1]) * e,
        WORDMARK_TINT_BASE_RGB[2] + (WORDMARK_TINT_CREST_RGB[2] - WORDMARK_TINT_BASE_RGB[2]) * e,
    ]
}

/// Opaque sRGB [`Color`] of the smoothstep-eased main-menu wordmark tint at
/// time `t` seconds: wraps [`wordmark_tint_eased`]`(t)` in `Color::srgb`.
/// Non-finite `t` returns the base trough tint colour. Pure.
pub fn wordmark_color_eased(t: f32) -> Color {
    let c = wordmark_tint_eased(t);
    Color::srgb(c[0], c[1], c[2])
}

/// Cubic-smoothstep-eased scale multiplier for the main-menu wordmark at time
/// `t` seconds: non-finite `t` returns 1.0 (resting scale); otherwise the
/// formula is `1.0 + WORDMARK_BREATH_SCALE_AMP * (2.0 * e - 1.0)` with the
/// smoothstep-eased weight `e` from [`wordmark_tint_eased`], bounded
/// `0.975..=1.025` (trough at 0.975, crest at 1.025). Has zero slope at the
/// crest and trough and moves faster through the shoulders than the legacy raw
/// [`wordmark_breath_scale`], while matching it at the crest, trough and zero
/// crossings (1.0 at t = 0). Always finite and positive, deterministic. Pure.
pub fn wordmark_breath_scale_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 1.0;
    }
    let w = (0.5 + 0.5 * (t * WORDMARK_BREATH_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = smoothstep01(w);
    1.0 + WORDMARK_BREATH_SCALE_AMP * (2.0 * e - 1.0)
}

/// Cubic-smoothstep-eased sRGB tint of the main-menu footer controls hint at
/// time `t` seconds: non-finite `t` returns the base trough tint
/// [`FOOTER_HINT_TINT_BASE_RGB`]; otherwise `w = (0.5 + 0.5 * sin(t *
/// FOOTER_HINT_BREATH_RAD_PER_S)).clamp(0.0, 1.0)` is mapped through the cubic
/// smoothstep `e = w * w * (3.0 - 2.0 * w)` and each channel interpolates
/// linearly from base (e = 0, trough) to crest (e = 1, crest). Has zero slope
/// at the crest and trough and moves faster through the shoulders than the
/// legacy raw [`footer_hint_tint`], while matching it at the crest, trough and
/// zero crossings (t = 0 sits at the midpoint 0.735, 0.745, 0.79). Always
/// opaque, finite, each channel bounded between base and crest, deterministic.
/// Pure.
pub fn footer_hint_tint_eased(t: f32) -> [f32; 3] {
    if !t.is_finite() {
        return FOOTER_HINT_TINT_BASE_RGB;
    }
    let w = (0.5 + 0.5 * (t * FOOTER_HINT_BREATH_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = smoothstep01(w);
    [
        FOOTER_HINT_TINT_BASE_RGB[0]
            + (FOOTER_HINT_TINT_CREST_RGB[0] - FOOTER_HINT_TINT_BASE_RGB[0]) * e,
        FOOTER_HINT_TINT_BASE_RGB[1]
            + (FOOTER_HINT_TINT_CREST_RGB[1] - FOOTER_HINT_TINT_BASE_RGB[1]) * e,
        FOOTER_HINT_TINT_BASE_RGB[2]
            + (FOOTER_HINT_TINT_CREST_RGB[2] - FOOTER_HINT_TINT_BASE_RGB[2]) * e,
    ]
}

/// Opaque sRGB [`Color`] of the smoothstep-eased main-menu footer controls
/// hint tint at time `t` seconds: wraps [`footer_hint_tint_eased`]`(t)` in
/// `Color::srgb`. Non-finite `t` returns the base trough tint colour. Pure.
pub fn footer_hint_color_eased(t: f32) -> Color {
    let c = footer_hint_tint_eased(t);
    Color::srgb(c[0], c[1], c[2])
}

/// Cubic-smoothstep-eased upward bob offset (HUD px, positive = upward; the
/// runtime applies it as `-bob` on `UiTransform.translation` y because
/// negative Y is upward on screen) of the main-menu footer controls hint at
/// time `t` seconds: non-finite `t` returns 0.0 (rest); otherwise `w = (0.5 +
/// 0.5 * sin(t * FOOTER_HINT_BREATH_RAD_PER_S)).clamp(0.0, 1.0)` is mapped
/// through the cubic smoothstep `e = w * w * (3.0 - 2.0 * w)` and the result
/// is `FOOTER_HINT_BOB_PX * e`, rising from 0 px at the trough to 1.5 px at
/// the crest with zero slope at both extremes, faster through the shoulders,
/// and matching the legacy raw [`footer_hint_bob_px`] at the crest, trough and
/// zero crossings (0.75 px at t = 0). Always finite, bounded
/// `0.0..=FOOTER_HINT_BOB_PX`, non-negative, deterministic. Pure.
pub fn footer_hint_bob_px_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let w = (0.5 + 0.5 * (t * FOOTER_HINT_BREATH_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = smoothstep01(w);
    FOOTER_HINT_BOB_PX * e
}

/// Cubic-smoothstep-eased alpha of the full-screen menu backdrop overlay at
/// time `t` seconds: non-finite `t` returns `MENU_BACKDROP_ALPHA_BASE` (0.40)
/// exactly; otherwise `w = (0.5 + 0.5 * sin(t *
/// MENU_BACKDROP_BREATH_RAD_PER_S)).clamp(0.0, 1.0)` is mapped through the
/// cubic smoothstep `e = w * w * (3.0 - 2.0 * w)` and the result is
/// `MENU_BACKDROP_ALPHA_BASE + MENU_BACKDROP_BREATH_AMP * (2.0 * e - 1.0)`,
/// bounded `0.35..=0.45`, always positive. Has zero slope at the crest and
/// trough and moves faster through the shoulders than the legacy raw
/// [`menu_backdrop_alpha`], while matching it at the crest (0.45), trough
/// (0.35) and zero crossings (0.40 at t = 0). Finite, deterministic. Pure.
pub fn menu_backdrop_alpha_eased(t: f32) -> f32 {
    if !t.is_finite() {
        return MENU_BACKDROP_ALPHA_BASE;
    }
    let w = (0.5 + 0.5 * (t * MENU_BACKDROP_BREATH_RAD_PER_S).sin()).clamp(0.0, 1.0);
    let e = smoothstep01(w);
    MENU_BACKDROP_ALPHA_BASE + MENU_BACKDROP_BREATH_AMP * (2.0 * e - 1.0)
}

/// Full `BackgroundColor` for the smoothstep-eased menu backdrop overlay at
/// time `t` seconds: the fixed sRGB channels `MENU_BACKDROP_RGB` with alpha
/// [`menu_backdrop_alpha_eased`]`(t)` (non-finite `t` gives base alpha 0.40
/// exactly). RGB channels always keep the original `(0.03, 0.02, 0.015)`;
/// alpha bounded `[0.35, 0.45]`; finite and deterministic. Pure.
pub fn menu_backdrop_color_eased(t: f32) -> Color {
    Color::srgba(
        MENU_BACKDROP_RGB[0],
        MENU_BACKDROP_RGB[1],
        MENU_BACKDROP_RGB[2],
        menu_backdrop_alpha_eased(t),
    )
}

/// Pulse the splash scale (classic wobble), rotation sway, vertical bob and
/// tint while the menu is up, driven by the pure guarded cubic-smoothstep-eased
/// [`splash_pulse_scale_eased`], [`splash_pulse_rotation_deg_eased`],
/// [`splash_pulse_bob_px_eased`] and [`splash_pulse_tint_eased`] helpers and
/// the `SPLASH_PULSE_*` / `SPLASH_BASE_ROT_DEG` / `SPLASH_ROT_AMP_DEG` /
/// `SPLASH_BOB_AMP_PX` / `SPLASH_TINT_*` constants (same phase, so the scale
/// crest is also the most upright tilt, the highest float and the brightest
/// tint, with zero slope at the crest and trough and faster shoulders). The
/// legacy raw [`splash_pulse_scale`], [`splash_pulse_rotation_deg`],
/// [`splash_pulse_bob_px`] and [`splash_pulse_tint`] helpers stay unchanged
/// for compatibility and tests. The bob is written to
/// `UiTransform.translation` y as `-bob` because screen Y grows downward.
/// Writes the `TextColor` only when it changed.
fn pulse_splash(
    time: Res<Time>,
    mut q: Query<(&mut UiTransform, &mut TextColor), With<SplashText>>,
) {
    let t = time.elapsed_secs();
    let scale = splash_pulse_scale_eased(t);
    let rot_deg = splash_pulse_rotation_deg_eased(t);
    let bob = splash_pulse_bob_px_eased(t);
    let tint = splash_pulse_tint_eased(t);
    let want = Color::srgb(tint[0], tint[1], tint[2]);
    for (mut tr, mut color) in q.iter_mut() {
        tr.scale = Vec2::splat(scale);
        tr.rotation = Rot2::degrees(rot_deg);
        tr.translation = Val2::new(Val::Px(0.0), Val::Px(-bob));
        if color.0 != want {
            color.0 = want;
        }
    }
}

/// Gently breathe the main-menu wordmark: its colour between the
/// silver-white trough and pure white crest via [`wordmark_color_eased`] and
/// its scale between `1.0 - WORDMARK_BREATH_SCALE_AMP` and `1.0 +
/// WORDMARK_BREATH_SCALE_AMP` via [`wordmark_breath_scale_eased`], both at the
/// current elapsed time in sync, with zero slope at the crest and trough and
/// faster shoulders from the cubic smoothstep easing. The legacy raw
/// [`wordmark_color`] / [`wordmark_breath_scale`] helpers stay unchanged for
/// compatibility and tests. Writes `TextColor` and `UiTransform.scale` only
/// when they changed; translation/rotation and layout stay untouched.
fn pulse_wordmark(
    time: Res<Time>,
    mut q: Query<(&mut TextColor, &mut UiTransform), With<WordmarkText>>,
) {
    let t = time.elapsed_secs();
    let want = wordmark_color_eased(t);
    let scale = Vec2::splat(wordmark_breath_scale_eased(t));
    for (mut color, mut tr) in q.iter_mut() {
        if color.0 != want {
            color.0 = want;
        }
        if tr.scale != scale {
            tr.scale = scale;
        }
    }
}

/// Gently breathe the main-menu footer controls hint: its colour between
/// the muted grey trough and brighter cool grey crest via
/// [`footer_hint_color_eased`] and its gentle bob between 0 px at the trough
/// and `FOOTER_HINT_BOB_PX` upward at the crest via
/// [`footer_hint_bob_px_eased`], both at the current elapsed time in sync,
/// with zero slope at the crest and trough and faster shoulders from the
/// cubic smoothstep easing. The legacy raw [`footer_hint_color`] /
/// [`footer_hint_bob_px`] helpers stay unchanged for compatibility and tests.
/// Writes `TextColor` and `UiTransform.translation` (as `-bob` on y, negative
/// = upward on screen) only when they changed; scale, rotation and layout stay
/// untouched.
fn pulse_footer_hint(
    time: Res<Time>,
    mut q: Query<(&mut TextColor, &mut UiTransform), With<FooterHintText>>,
) {
    let t = time.elapsed_secs();
    let want = footer_hint_color_eased(t);
    let bob = footer_hint_bob_px_eased(t);
    let target = Val2::new(Val::Px(0.0), Val::Px(-bob));
    for (mut color, mut tr) in q.iter_mut() {
        if color.0 != want {
            color.0 = want;
        }
        if tr.translation != target {
            tr.translation = target;
        }
    }
}

/// Gently breathe the full-screen dark menu backdrop overlay's alpha via
/// [`menu_backdrop_color_eased`] at the current elapsed time, with zero slope
/// at the alpha crest and trough and faster shoulders from the cubic
/// smoothstep easing. The legacy raw [`menu_backdrop_color`] helper stays
/// unchanged for compatibility and tests (and still supplies the static spawn
/// colour). Writes `BackgroundColor` only when it actually changed. RGB stays
/// fixed warm near-black; menu content, dirt backdrop and all other UI stay
/// untouched.
fn breathe_menu_backdrop(
    time: Res<Time>,
    mut overlays: Query<&mut BackgroundColor, With<MenuBackdropOverlay>>,
) {
    let want = menu_backdrop_color_eased(time.elapsed_secs());
    for mut bg in &mut overlays {
        if bg.0 != want {
            bg.0 = want;
        }
    }
}

fn spawn_menu(
    mut commands: Commands,
    mut images: ResMut<Assets<BevyImage>>,
    bindings: Option<Res<KeyBindings>>,
) {
    let bindings = bindings.map(|b| *b).unwrap_or_default();
    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(12.0),
                ..default()
            },
            MenuRoot,
            Name::new("MenuRoot"),
        ))
        .id();

    // --- Backdrop: tiled procedural dirt + dark overlay -------------------
    // (Live-world panorama was dropped: game.rs owns the world camera
    // every frame, so a menu-only panorama would fight it. Dirt +
    // overlay is the classic-menu look and spec-sanctioned fallback.)
    let dirt = dirt_texture(&mut images);
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        ImageNode {
            image: dirt,
            image_mode: NodeImageMode::Tiled {
                tile_x: true,
                tile_y: true,
                // Each tile drawn ~4x upscale: chunky pixels.
                stretch_value: 4.0,
            },
            color: Color::srgb(0.42, 0.40, 0.38),
            ..default()
        },
        ChildOf(root),
        Name::new("MenuDirtBackdrop"),
    ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(menu_backdrop_color(0.0)),
        MenuBackdropOverlay,
        ChildOf(root),
        Name::new("MenuBackdropOverlay"),
    ));

    // --- Footer bar (hints left, version right) ---------------------------
    let footer = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                bottom: Val::Px(0.0),
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect {
                    left: Val::Px(20.0),
                    right: Val::Px(20.0),
                    top: Val::Px(12.0),
                    bottom: Val::Px(12.0),
                },
                ..default()
            },
            ChildOf(root),
            Name::new("MenuFooter"),
        ))
        .id();
    shadowed_label(
        &mut commands,
        footer,
        &format!("Battle Royale {} (Bevy 0.20)", env!("CARGO_PKG_VERSION")),
        14.0,
        Color::srgb(0.85, 0.85, 0.85),
        1.0,
    );
    let hint = shadowed_label(
        &mut commands,
        footer,
        &footer_hint_text(shared::PROTOCOL_VERSION),
        14.0,
        Color::srgb(0.65, 0.65, 0.68),
        1.0,
    );
    commands
        .entity(hint)
        .insert((FooterHintText, UiTransform::IDENTITY));

    // --- Main panel -------------------------------------------------------
    // Classic layout: huge wordmark top-centre, splash angled beside
    // it, button column below, footer in the corners. No card.
    let main = commands
        .spawn((panel_node(), MainPanel, Name::new("MenuMainPanel")))
        .id();
    commands.entity(root).add_child(main);

    // Title wrapper (relative) so the splash can overlap its corner.
    let title_wrap = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
            ChildOf(main),
            Name::new("TitleWrap"),
        ))
        .id();
    let wordmark = shadowed_label(
        &mut commands,
        title_wrap,
        "BATTLE ROYALE",
        64.0,
        Color::srgb(0.97, 0.97, 0.97),
        4.0,
    );
    commands
        .entity(wordmark)
        .insert((WordmarkText, UiTransform::IDENTITY));
    // Initial splash seed (fresh per launch); later returns to the main
    // menu re-roll from `MenuState::splash_seed` via `next_splash`.
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9)
        ^ (std::process::id() as u64) << 32;
    let splash = commands
        .spawn((
            Text::new(pick_splash(seed).to_string()),
            TextFont {
                font_size: FontSize::Px(20.0),
                ..default()
            },
            TextColor(SPLASH_YELLOW),
            TextShadow {
                offset: Vec2::splat(2.0),
                color: Color::srgb(0.25, 0.23, 0.0),
            },
            UiTransform {
                rotation: Rot2::degrees(SPLASH_BASE_ROT_DEG),
                ..UiTransform::IDENTITY
            },
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(345.0),
                top: Val::Px(30.0),
                ..default()
            },
            SplashText,
            ChildOf(title_wrap),
            Name::new("SplashText"),
        ))
        .id();
    let _ = splash;
    shadowed_label(
        &mut commands,
        main,
        "A voxel battle royale - drop in, loot up, last one standing",
        16.0,
        Color::srgb(0.78, 0.78, 0.78),
        2.0,
    );
    let lobby = shadowed_label(
        &mut commands,
        main,
        "Waiting for players... (F1 for net stats)",
        15.0,
        Color::srgb(0.88, 0.88, 0.88),
        2.0,
    );
    commands.entity(lobby).insert(LobbyStatusText);
    // Lobby roster + match-end summary (menus #2 lobby block). The Play
    // button below is the rematch action (Play -> Ready; server resets
    // Ended -> Lobby when everyone readies again).
    let roster = shadowed_label(
        &mut commands,
        main,
        "",
        14.0,
        Color::srgb(0.8, 0.88, 0.95),
        2.0,
    );
    commands.entity(roster).insert(LobbyListText);
    let ended = shadowed_label(
        &mut commands,
        main,
        "",
        17.0,
        Color::srgb(0.95, 0.85, 0.40),
        2.0,
    );
    commands.entity(ended).insert(MatchEndText);
    // Breathing room between status line and the button column.
    commands.spawn((
        Node {
            height: Val::Px(22.0),
            ..default()
        },
        ChildOf(main),
        Name::new("MainSpacer"),
    ));

    let play = menu_button_sized(
        &mut commands,
        main,
        "Play",
        MenuScreen::Main,
        0,
        true,
        360.0,
        48.0,
        Color::WHITE,
    )
    .0;
    observe_action(&mut commands, play, MenuAction::Play);
    let settings_btn = menu_button(&mut commands, main, "Settings", MenuScreen::Main, 1, false);
    observe_action(&mut commands, settings_btn, MenuAction::OpenSettings);
    let credits_btn = menu_button(&mut commands, main, "Credits", MenuScreen::Main, 2, false);
    observe_action(&mut commands, credits_btn, MenuAction::OpenCredits);
    let controls_btn = menu_button(&mut commands, main, "Controls", MenuScreen::Main, 3, false);
    observe_action(&mut commands, controls_btn, MenuAction::OpenControls);
    let quit_btn = menu_button(&mut commands, main, "Quit", MenuScreen::Main, 4, false);
    observe_action(&mut commands, quit_btn, MenuAction::Quit);

    // --- Settings panel ---------------------------------------------------
    // QualitySettings is a pub resource in render.rs, so these rows
    // cycle the same fields the F2/F3 keys drive (render::handle_keys);
    // every change persists via handle_menu_action.
    // Compact panel: 15 rows (14 setting rows + Back) must fit 720p
    // with the heading, summary and hint; 4px gap + 32px rows keeps the
    // whole panel comfortably inside 720px.
    let settings_panel = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(4.0),
                ..default()
            },
            SettingsPanel,
            Name::new("MenuSettingsPanel"),
        ))
        .id();
    commands.entity(root).add_child(settings_panel);
    shadowed_label(
        &mut commands,
        settings_panel,
        "Settings",
        30.0,
        Color::WHITE,
        3.0,
    );
    let summary = shadowed_label(
        &mut commands,
        settings_panel,
        "Quality: ...",
        15.0,
        Color::srgb(0.88, 0.88, 0.88),
        2.0,
    );
    commands.entity(summary).insert(SettingsText);

    setting_row(
        &mut commands,
        settings_panel,
        "Quality preset",
        SettingKind::Quality,
        0,
        MenuAction::Quality(1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Anti-aliasing",
        SettingKind::Aa,
        1,
        MenuAction::Aa(1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Render scale",
        SettingKind::Scale,
        2,
        MenuAction::Scale(1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Resolution",
        SettingKind::Resolution,
        3,
        MenuAction::Resolution(1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Display mode",
        SettingKind::Fullscreen,
        4,
        MenuAction::ToggleFullscreen,
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Master volume",
        SettingKind::Master,
        5,
        MenuAction::Volume(VolumeKind::Master, 1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Music volume",
        SettingKind::Music,
        6,
        MenuAction::Volume(VolumeKind::Music, 1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "SFX volume",
        SettingKind::Sfx,
        7,
        MenuAction::Volume(VolumeKind::Sfx, 1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Mouse sensitivity",
        SettingKind::Sensitivity,
        8,
        MenuAction::Sensitivity(1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Field of view",
        SettingKind::Fov,
        9,
        MenuAction::Fov(1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Effects density",
        SettingKind::FxDensity,
        10,
        MenuAction::FxDensity(1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "UI volume",
        SettingKind::Ui,
        11,
        MenuAction::Volume(VolumeKind::Ui, 1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Ambience volume",
        SettingKind::Ambience,
        12,
        MenuAction::Volume(VolumeKind::Ambience, 1),
    );
    setting_row(
        &mut commands,
        settings_panel,
        "Reset to defaults",
        SettingKind::ResetDefaults,
        13,
        MenuAction::ResetDefaults,
    );
    label(
        &mut commands,
        settings_panel,
        &format!(
            "Changes save automatically | In-game: {}",
            settings_hotkeys_hint()
        ),
        13.0,
        Color::srgb(0.60, 0.66, 0.78),
    );
    let settings_back = menu_button(
        &mut commands,
        settings_panel,
        "Back",
        MenuScreen::Settings,
        14,
        false,
    );
    observe_action(&mut commands, settings_back, MenuAction::Back);

    // --- Credits panel ----------------------------------------------------
    // NOTE: task text said include_str!("../../assets/CREDITS.md"), but
    // from crates/client/src/ that resolves to crates/assets/ (missing);
    // the manifest-generated file lives at the workspace root, hence
    // "../../../assets/CREDITS.md".
    let credits_panel = commands
        .spawn((panel_node(), CreditsPanel, Name::new("MenuCreditsPanel")))
        .id();
    commands.entity(root).add_child(credits_panel);
    shadowed_label(
        &mut commands,
        credits_panel,
        "Credits",
        32.0,
        Color::WHITE,
        3.0,
    );
    shadowed_label(
        &mut commands,
        credits_panel,
        "Asset attributions (assets/CREDITS.md) - page with Prev / Next",
        13.0,
        Color::srgb(0.7, 0.78, 0.88),
        2.0,
    );
    let page_text = commands
        .spawn((
            Text::new(String::new()),
            Node {
                width: Val::Px(640.0),
                ..default()
            },
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(Color::srgb(0.85, 0.85, 0.85)),
            ChildOf(credits_panel),
            Name::new("CreditsText"),
        ))
        .id();
    commands.entity(page_text).insert(CreditsPageText);
    // Page buttons: mouse-click observers only (keyboard row nav stays
    // M1's single-row Credits screen; rows 1/2 are never "selected").
    let prev_btn = menu_button(
        &mut commands,
        credits_panel,
        "< Prev",
        MenuScreen::Credits,
        1,
        false,
    );
    commands
        .entity(prev_btn)
        .observe(|_: On<Activate>, mut c: ResMut<CreditsState>| {
            c.page = c.page.saturating_sub(1);
        });
    let next_btn = menu_button(
        &mut commands,
        credits_panel,
        "Next >",
        MenuScreen::Credits,
        2,
        false,
    );
    commands
        .entity(next_btn)
        .observe(|_: On<Activate>, mut c: ResMut<CreditsState>| {
            let last = credits_pages(CREDITS_PATH).len().saturating_sub(1);
            c.page = (c.page + 1).min(last);
        });
    let credits_back = menu_button(
        &mut commands,
        credits_panel,
        "Back",
        MenuScreen::Credits,
        0,
        false,
    );
    observe_action(&mut commands, credits_back, MenuAction::Back);

    // --- Controls panel ---------------------------------------------------
    // Read-only key list built from the live KeyBindings resource (falls
    // back to defaults in bare test Apps without game::install).
    let controls_panel = commands
        .spawn((panel_node(), ControlsPanel, Name::new("MenuControlsPanel")))
        .id();
    commands.entity(root).add_child(controls_panel);
    shadowed_label(
        &mut commands,
        controls_panel,
        "Controls",
        32.0,
        Color::WHITE,
        3.0,
    );
    shadowed_label(
        &mut commands,
        controls_panel,
        &controls_lines(&bindings).join("\n"),
        16.0,
        Color::srgb(0.90, 0.90, 0.92),
        2.0,
    );
    label(
        &mut commands,
        controls_panel,
        "Keys are read-only here | Esc or Back returns to the main menu",
        13.0,
        Color::srgb(0.60, 0.66, 0.78),
    );
    let controls_back = menu_button(
        &mut commands,
        controls_panel,
        "Back",
        MenuScreen::Controls,
        0,
        false,
    );
    observe_action(&mut commands, controls_back, MenuAction::Back);
}

/// Show exactly one panel (or none, when `Hidden`) via `Display::None`
/// so hidden panels take no layout space and are not interactable.
#[allow(clippy::type_complexity)] // Bevy system Query tuple (ECS-injected params)
fn sync_menu_visibility(
    menu: Res<MenuState>,
    mut nodes: Query<(
        &mut Node,
        Option<&MenuRoot>,
        Option<&MainPanel>,
        Option<&SettingsPanel>,
        Option<&CreditsPanel>,
        Option<&ControlsPanel>,
    )>,
) {
    for (mut node, root, main, settings, credits, controls) in nodes.iter_mut() {
        node.display = if root.is_some() {
            if menu.screen == MenuScreen::Hidden {
                Display::None
            } else {
                Display::Flex
            }
        } else if main.is_some() {
            if menu.screen == MenuScreen::Main {
                Display::Flex
            } else {
                Display::None
            }
        } else if settings.is_some() {
            if menu.screen == MenuScreen::Settings {
                Display::Flex
            } else {
                Display::None
            }
        } else if credits.is_some() {
            if menu.screen == MenuScreen::Credits {
                Display::Flex
            } else {
                Display::None
            }
        } else if controls.is_some() {
            if menu.screen == MenuScreen::Controls {
                Display::Flex
            } else {
                Display::None
            }
        } else {
            continue;
        };
    }
}

/// While any menu screen is up, keep the cursor visible and the pointer
/// unlocked (and `CameraState::locked` clear, which also gates mouse
/// look / fire in game.rs) so buttons are clickable. When the menu hides
/// this system stops touching the cursor; `game.rs::camera_input` then
/// re-locks on the next left click (gated on `screen == Hidden` there).
fn sync_menu_cursor(
    menu: Res<MenuState>,
    mut cam: ResMut<crate::game::CameraState>,
    mut windows: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if menu.screen == MenuScreen::Hidden {
        return;
    }
    cam.locked = false;
    for mut cursor in windows.iter_mut() {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}

/// True exactly on the frame the pointer enters a button (`!was && now`)
/// that belongs to the currently visible screen. Pure edge rule behind the
/// `SfxEvent::UiHover` tick.
pub fn hover_sound_edge(was_hovered: bool, now_hovered: bool, active_screen: bool) -> bool {
    !was_hovered && now_hovered && active_screen
}

/// Hover / keyboard-selected / pressed button colours. `Pressed` is
/// the marker bevy_ui_widgets' Button inserts while held (verified in
/// bevy_ui_widgets-0.20.1 button.rs), giving the inset look.
///
/// An active hovered or keyboard-selected unpressed button also gets a
/// gentle time-based breathing pulse around its hover scale and fill via the
/// cubic-smoothstep-eased runtime helpers [`menu_button_animated_scale_eased`]
/// / [`menu_button_pulse_scale_eased`] and [`menu_button_color_at_eased`] /
/// [`menu_button_pulse_color_eased`] (zero slope at the crest and trough,
/// faster shoulders), plus a synced 4 px rightward horizontal nudge via
/// [`menu_button_nudge_px`]; inactive, resting and pressed buttons keep their
/// exact static scale, fill and 0 px nudge. The legacy raw helpers stay
/// unchanged for compatibility and tests.
///
/// Also emits one `SfxEvent::UiHover` tick when the pointer enters a
/// button on the active screen. This system ticks pointer hover only
/// (keyboard selection changes `menu.selected`, not `Hovered`); the
/// matching tick for ArrowUp/ArrowDown row moves in `menu_keyboard` is
/// emitted there via [`menu_nav_tick_needed`]. [`HoverTracker`] is rebuilt
/// each frame from the currently hovered active-screen buttons, so
/// entities on hidden screens are dropped and cannot leave stale state
/// behind when switching screens.
#[allow(clippy::type_complexity)] // Bevy system Query tuple
fn style_menu_buttons(
    menu: Res<MenuState>,
    time: Res<Time>,
    mut tracker: ResMut<HoverTracker>,
    mut audio_q: Option<ResMut<crate::audio::AudioEventQueue>>,
    mut buttons: Query<(
        Entity,
        &mut BackgroundColor,
        &mut UiTransform,
        &MenuBtn,
        &Hovered,
        Has<Pressed>,
    )>,
) {
    let t = time.elapsed_secs();
    let mut next_hovered = std::collections::HashSet::new();
    for (entity, mut bg, mut xf, btn, hovered, pressed) in buttons.iter_mut() {
        let active = menu.screen == btn.screen;
        let selected = active && menu.selected == btn.idx;
        // `primary` only tints the spawn-time resting fill; keep reading it
        // here so the component field stays live for clippy's dead-code lint.
        let _ = btn.primary;
        *bg = BackgroundColor(menu_button_color_at_eased(
            active, selected, hovered.0, pressed, t,
        ));
        let scale = menu_button_animated_scale_eased(active, selected, hovered.0, pressed, t);
        let target = Vec2::splat(scale);
        if xf.scale != target {
            xf.scale = target;
        }
        let nudge = menu_button_nudge_px(active, selected, hovered.0, pressed);
        let nudge_target = Val2::new(Val::Px(nudge), Val::Px(0.0));
        if xf.translation != nudge_target {
            xf.translation = nudge_target;
        }
        let now_hovered = hovered.0 && active;
        let was = tracker.hovered.contains(&entity);
        if hover_sound_edge(was, now_hovered, active)
            && let Some(q) = audio_q.as_mut()
        {
            q.push_event(crate::audio::SfxEvent::UiHover);
        }
        if now_hovered {
            next_hovered.insert(entity);
        }
    }
    tracker.hovered = next_hovered;
}

/// Warm-pulse the label text of every active hovered or keyboard-selected
/// unpressed menu button in step with the button scale/fill pulse via the
/// cubic-smoothstep-eased [`menu_button_label_color_at_eased`] /
/// [`menu_button_label_pulse_color_eased`] helpers (zero slope at the crest
/// and trough, faster shoulders; legacy raw helpers unchanged for
/// compatibility and tests), writing `TextColor` only when it changed;
/// pressed, resting and inactive labels keep their exact spawn colour.
fn style_menu_button_labels(
    menu: Res<MenuState>,
    time: Res<Time>,
    buttons: Query<(&MenuBtn, &Hovered, Has<Pressed>)>,
    mut labels: Query<(&MenuBtnLabel, &mut TextColor)>,
) {
    let t = time.elapsed_secs();
    for (label, mut color) in &mut labels {
        let Ok((btn, hovered, pressed)) = buttons.get(label.button) else {
            continue;
        };
        let active = menu.screen == btn.screen;
        let selected = active && menu.selected == btn.idx;
        let want =
            menu_button_label_color_at_eased(label.base, active, selected, hovered.0, pressed, t);
        if color.0 != want {
            color.0 = want;
        }
    }
}

fn setting_value_text(
    kind: SettingKind,
    user: Option<&PersistedSettings>,
    quality: Option<&QualitySettings>,
    audio: Option<&AudioSettings>,
) -> String {
    let p = user.cloned().unwrap_or_default();
    match kind {
        SettingKind::Quality => match p.quality.to_preset() {
            Some(_) => p.quality.name().to_string(),
            None => match quality {
                Some(q) => format!("Auto ({})", crate::render::preset_name(q.preset)),
                None => "Auto".to_string(),
            },
        },
        SettingKind::Aa => quality
            .map(|q| q.aa_mode.name().to_string())
            .unwrap_or_else(|| {
                p.aa.map(|a| a.name().to_string())
                    .unwrap_or_else(|| "...".to_string())
            }),
        SettingKind::Scale => format!(
            "{:.2}",
            quality
                .map(|q| q.render_scale)
                .unwrap_or(p.render_scale.unwrap_or(1.0))
        ),
        SettingKind::Resolution => format!("{}x{}", p.res_w, p.res_h),
        SettingKind::Fullscreen => {
            if p.fullscreen {
                "Fullscreen".to_string()
            } else {
                "Windowed".to_string()
            }
        }
        SettingKind::Master => format!(
            "{}%",
            (audio.map(|a| a.master).unwrap_or(p.master) * 100.0).round() as i32
        ),
        SettingKind::Music => format!(
            "{}%",
            (audio.map(|a| a.music).unwrap_or(p.music) * 100.0).round() as i32
        ),
        SettingKind::Sfx => format!(
            "{}%",
            (audio.map(|a| a.sfx).unwrap_or(p.sfx) * 100.0).round() as i32
        ),
        SettingKind::Ui => format!(
            "{}%",
            (audio.map(|a| a.ui).unwrap_or(p.ui) * 100.0).round() as i32
        ),
        SettingKind::Ambience => format!(
            "{}%",
            (audio.map(|a| a.ambience).unwrap_or(p.ambience) * 100.0).round() as i32
        ),
        SettingKind::Sensitivity => format!("x{:.2}", p.mouse_sensitivity),
        SettingKind::Fov => format!("{:.0} deg", p.world_fov_deg),
        SettingKind::FxDensity => p.vfx_density.name().to_string(),
        SettingKind::ResetDefaults => "Reset".to_string(),
    }
}

/// Live F4/F5/F6 hotkey state for the Settings header: `CAS {on|off} |
/// wireframe {on|off} | fog {preset|clear|dense}` where the fog index
/// wraps modulo [`crate::render::FOG_CYCLE_LEN`] (0 preset, 1 clear, 2
/// dense). Single-line, deterministic, no allocation beyond the returned
/// string. Pure.
pub fn settings_live_hotkey_line(q: &QualitySettings) -> String {
    let fog = match q.fog_density_idx % crate::render::FOG_CYCLE_LEN {
        0 => "preset",
        1 => "clear",
        _ => "dense",
    };
    format!(
        "CAS {} | wireframe {} | fog {fog}",
        if q.cas_enabled { "on" } else { "off" },
        if q.wireframe { "on" } else { "off" },
    )
}

/// Live FOV text for the Settings header: `FOV {:.0} deg` using `fov_deg`
/// clamped to [`WORLD_FOV_MIN_DEG`]`..=`[`WORLD_FOV_MAX_DEG`], with
/// non-finite values falling back to [`WORLD_FOV_DEFAULT_DEG`]. Single-line,
/// deterministic. Pure.
pub fn settings_live_fov_text(fov_deg: f32) -> String {
    let fov = if fov_deg.is_finite() {
        fov_deg.clamp(WORLD_FOV_MIN_DEG, WORLD_FOV_MAX_DEG)
    } else {
        WORLD_FOV_DEFAULT_DEG
    };
    format!("FOV {fov:.0} deg")
}

/// Live F7 mute state for the Settings header: `mute on` when `muted`,
/// otherwise `mute off`. Single-line, deterministic, ASCII. Pure.
pub fn settings_live_audio_text(muted: bool) -> String {
    if muted {
        "mute on".to_string()
    } else {
        "mute off".to_string()
    }
}

/// Live F8 audio-debug gizmos state for the Settings header: `gizmos on`
/// when `gizmos`, otherwise `gizmos off`. Single-line, deterministic, ASCII.
/// Pure.
pub fn settings_live_debug_text(gizmos: bool) -> String {
    if gizmos {
        "gizmos on".to_string()
    } else {
        "gizmos off".to_string()
    }
}

/// Header line shown at the top of the Settings screen. Pure (unit-tested):
/// with both live quality settings and persisted settings it shows the
/// current state values (quality, AA, render scale, resolution and the live
/// world FOV from [`settings_live_fov_text`]) followed by the live F4/F5/F6
/// CAS, wireframe and fog state suffix from [`settings_live_hotkey_line`],
/// the live F7 mute segment from [`settings_live_audio_text`]
/// (`audio: Option<&AudioSettings>`; a missing audio resource or
/// `muted == false` renders `mute off`) and finally the live F8 audio-debug
/// gizmos segment from [`settings_live_debug_text`]
/// (`stats: Option<&AudioStats>`; a missing stats resource or
/// `debug_gizmos == false` renders `gizmos off`); otherwise it spells out
/// the in-game F2-F8 graphics/audio hotkey hint from [`settings_hotkeys_hint`]
/// on a second line (both fallback branches ignore `audio` and `stats`).
fn settings_header_line(
    quality: Option<&QualitySettings>,
    persisted: Option<&PersistedSettings>,
    audio: Option<&AudioSettings>,
    stats: Option<&AudioStats>,
) -> String {
    match (quality, persisted) {
        (Some(q), Some(p)) => format!(
            "Quality {} | AA {} | scale {:.2} | {}x{} {} | {} | {} | {} | {}",
            setting_value_text(SettingKind::Quality, Some(p), Some(q), None),
            q.aa_mode.name(),
            q.render_scale,
            p.res_w,
            p.res_h,
            if p.fullscreen {
                "fullscreen"
            } else {
                "windowed"
            },
            settings_live_fov_text(p.world_fov_deg),
            settings_live_hotkey_line(q),
            settings_live_audio_text(audio.is_some_and(|a| a.muted)),
            settings_live_debug_text(stats.is_some_and(|s| s.debug_gizmos)),
        ),
        (Some(q), None) => format!(
            "Quality: {}  AA: {}  render scale: {:.2}\n({} also work in game)",
            crate::render::preset_name(q.preset),
            q.aa_mode.name(),
            q.render_scale,
            settings_hotkeys_hint()
        ),
        (None, _) => format!(
            "Quality: F2 cycle preset, F3 cycle AA\n({} also work in game)",
            settings_hotkeys_hint()
        ),
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)] // Bevy system params / Query tuple
fn update_menu_texts(
    menu: Res<MenuState>,
    user: Option<Res<UserSettings>>,
    quality: Option<Res<QualitySettings>>,
    audio: Option<Res<AudioSettings>>,
    stats: Option<Res<AudioStats>>,
    local: Res<crate::game::LocalPlayer>,
    net: Res<crate::game::NetClient>,
    mut credits: ResMut<CreditsState>,
    mut texts: Query<(
        &mut Text,
        Option<&LobbyStatusText>,
        Option<&SettingsText>,
        Option<&SettingValueText>,
        Option<&LobbyListText>,
        Option<&MatchEndText>,
        Option<&CreditsPageText>,
    )>,
) {
    let lobby_line = menu.lobby_status_line();
    let roster_line = format_lobby_list(&local.lobby_ready, local.lobby_total, net.player_id);
    let ended_line = match_end_line(
        local.match_winner,
        net.player_id,
        local.placement_est,
        local.kills,
    );
    // Credits pages built once, page line rebuilt only on page change.
    if credits.pages_cache.is_empty() {
        credits.pages_cache = credits_pages(CREDITS_PATH);
    }
    let page = credits
        .page
        .min(credits.pages_cache.len().saturating_sub(1));
    let page_line = if credits.rendered_page == Some(page) {
        String::new()
    } else {
        credits.rendered_page = Some(page);
        format!(
            "{}\n- page {}/{} -",
            credits
                .pages_cache
                .get(page)
                .map(|s| s.as_str())
                .unwrap_or(""),
            page + 1,
            credits.pages_cache.len()
        )
    };
    let persisted = user.as_deref().map(|u| &u.persisted);
    let settings_line = settings_header_line(
        quality.as_deref(),
        persisted,
        audio.as_deref(),
        stats.as_deref(),
    );
    for (mut text, lobby, settings, value, roster, ended, credits_page) in texts.iter_mut() {
        if lobby.is_some() {
            if **text != lobby_line {
                **text = lobby_line.clone();
            }
        } else if settings.is_some() {
            if **text != settings_line {
                **text = settings_line.clone();
            }
        } else if let Some(v) = value {
            let s = setting_value_text(v.0, persisted, quality.as_deref(), audio.as_deref());
            if **text != s {
                **text = s;
            }
        } else if roster.is_some() {
            if **text != roster_line {
                **text = roster_line.clone();
            }
        } else if ended.is_some() {
            let s = ended_line.as_deref().unwrap_or("");
            if **text != s {
                **text = s.to_string();
            }
        } else if credits_page.is_some() && !page_line.is_empty() && **text != page_line {
            **text = page_line.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_main_and_waiting() {
        let m = MenuState::default();
        assert_eq!(m.screen, MenuScreen::Main);
        assert!(!m.play_pressed && !m.ready_sent);
        assert_eq!(
            m.lobby_status_line(),
            "Waiting for players... (F1 for net stats)"
        );
    }

    #[test]
    fn lobby_status_tracks_counts_and_states() {
        let mut m = MenuState {
            lobby_ready_count: 3,
            lobby_total: 20,
            ..Default::default()
        };
        assert_eq!(
            m.lobby_status_line(),
            "Waiting for players... (3/20 ready) (F1 for net stats)"
        );
        m.lobby_state = 1;
        assert_eq!(
            m.lobby_status_line(),
            "Match starting... (3/20 ready) (F1 for net stats)"
        );
        m.lobby_state = 2;
        assert!(m.lobby_status_line().starts_with("Match live"));
        m.lobby_state = 3;
        assert!(m.lobby_status_line().starts_with("Match ended"));
    }

    #[test]
    fn ron_roundtrip_preserves_all_fields() {
        let mut s = PersistedSettings {
            quality: QualityChoice::High,
            aa: Some(AaChoice::Fsr1),
            render_scale: Some(1.25),
            fullscreen: true,
            res_w: 1920,
            res_h: 1080,
            master: 0.7,
            music: 0.4,
            sfx: 0.9,
            ui: 0.5,
            ambience: 0.2,
            mouse_sensitivity: 1.75,
            world_fov_deg: 95.0,
            ..Default::default()
        };
        s.sanitize();
        let text = ron::ser::to_string_pretty(&s, ron::ser::PrettyConfig::default()).unwrap();
        let back = parse_persisted(&text);
        assert_eq!(back, s);
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults() {
        for garbage in ["{not ron!!", "", "(", "quality: [1,2", "\u{0}\u{1}"] {
            assert_eq!(
                parse_persisted(garbage),
                PersistedSettings::default(),
                "input: {garbage:?}"
            );
        }
    }

    #[test]
    fn partial_file_uses_field_defaults() {
        let s = parse_persisted("(master: 0.42)");
        assert_eq!(s.master, 0.42);
        assert_eq!(s.quality, QualityChoice::Auto);
        assert_eq!((s.res_w, s.res_h), (1280, 720));
        assert_eq!(s.mouse_sensitivity, 1.0);
        assert_eq!(s.world_fov_deg, 75.0);
    }

    #[test]
    fn default_world_fov_deg_is_75() {
        assert_eq!(PersistedSettings::default().world_fov_deg, 75.0);
    }

    #[test]
    fn old_file_without_fov_field_defaults_to_75() {
        let s = parse_persisted("(version: 4, quality: High, master: 0.5, mouse_sensitivity: 1.5)");
        assert_eq!(s.world_fov_deg, 75.0);
        assert_eq!(s.mouse_sensitivity, 1.5);
    }

    #[test]
    fn persisted_fov_roundtrips_through_file() {
        let dir =
            std::env::temp_dir().join(format!("br-menu-test-{}-fov-roundtrip", std::process::id()));
        let path = dir.join("settings.ron");
        let mut s = PersistedSettings {
            world_fov_deg: 95.0,
            ..Default::default()
        };
        s.sanitize();
        assert!(save_persisted(&s, &path));
        let back = load_persisted(&path);
        assert_eq!(back.world_fov_deg, 95.0);
        assert_eq!(back, s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_fov_clamps_and_resets_non_finite() {
        let mut s = PersistedSettings {
            world_fov_deg: 10.0,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.world_fov_deg, 60.0);
        s.world_fov_deg = 400.0;
        s.sanitize();
        assert_eq!(s.world_fov_deg, 110.0);
        s.world_fov_deg = 110.0;
        s.sanitize();
        assert_eq!(s.world_fov_deg, 110.0);
        s.world_fov_deg = f32::NAN;
        s.sanitize();
        assert_eq!(s.world_fov_deg, 75.0);
        s.world_fov_deg = f32::INFINITY;
        s.sanitize();
        assert_eq!(s.world_fov_deg, 75.0);
    }

    #[test]
    fn step_world_fov_moves_in_5_deg_steps_and_clamps() {
        assert_eq!(step_world_fov(75.0, 1), 80.0);
        assert_eq!(step_world_fov(75.0, -1), 70.0);
        assert_eq!(step_world_fov(60.0, -1), 60.0);
        assert_eq!(step_world_fov(110.0, 1), 110.0);
        assert_eq!(step_world_fov(108.0, 1), 110.0);
        assert_eq!(step_world_fov(f32::NAN, 1), 80.0);
        assert_eq!(step_world_fov(f32::NAN, -1), 70.0);
        assert_eq!(step_world_fov(f32::INFINITY, -1), 70.0);
    }

    #[test]
    fn summary_contains_fov() {
        let s = PersistedSettings {
            world_fov_deg: 95.0,
            ..Default::default()
        };
        assert!(s.describe().contains("fov=95deg"), "{}", s.describe());
    }

    #[test]
    fn fx_density_choice_maps_and_cycles() {
        assert_eq!(FxDensityChoice::default(), FxDensityChoice::Auto);
        assert_eq!(FxDensityChoice::Auto.to_multiplier(), None);
        assert_eq!(FxDensityChoice::Low.to_multiplier(), Some(0.5));
        assert_eq!(FxDensityChoice::Medium.to_multiplier(), Some(0.75));
        assert_eq!(FxDensityChoice::High.to_multiplier(), Some(1.0));
        assert_eq!(FxDensityChoice::Auto.name(), "Auto");
        assert_eq!(FxDensityChoice::Low.name(), "50%");
        assert_eq!(FxDensityChoice::Medium.name(), "75%");
        assert_eq!(FxDensityChoice::High.name(), "100%");
        // Forward and backward cycling wrap through all four choices.
        assert_eq!(FxDensityChoice::Auto.cycle(1), FxDensityChoice::Low);
        assert_eq!(FxDensityChoice::Low.cycle(1), FxDensityChoice::Medium);
        assert_eq!(FxDensityChoice::Medium.cycle(1), FxDensityChoice::High);
        assert_eq!(FxDensityChoice::High.cycle(1), FxDensityChoice::Auto);
        assert_eq!(FxDensityChoice::Auto.cycle(-1), FxDensityChoice::High);
        assert_eq!(FxDensityChoice::Medium.cycle(-1), FxDensityChoice::Low);
        assert_eq!(FxDensityChoice::Low.cycle(0), FxDensityChoice::Low);
    }

    #[test]
    fn fx_density_defaults_parses_missing_field_and_roundtrips() {
        assert_eq!(
            PersistedSettings::default().vfx_density,
            FxDensityChoice::Auto
        );
        assert_eq!(
            parse_persisted("(master: 0.42)").vfx_density,
            FxDensityChoice::Auto
        );
        assert!(PersistedSettings::default().describe().contains("fx=Auto"));
        let dir =
            std::env::temp_dir().join(format!("br-menu-test-{}-fx-roundtrip", std::process::id()));
        let path = dir.join("settings.ron");
        let s = PersistedSettings {
            vfx_density: FxDensityChoice::High,
            ..Default::default()
        };
        assert!(s.describe().contains("fx=100%"), "{}", s.describe());
        assert!(save_persisted(&s, &path));
        let back = load_persisted(&path);
        assert_eq!(back.vfx_density, FxDensityChoice::High);
        assert_eq!(back, s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fx_density_action_handler_cycles_and_saves() {
        let dir =
            std::env::temp_dir().join(format!("br-menu-test-{}-fx-action", std::process::id()));
        let path = dir.join("settings.ron");
        let mut app = App::new();
        app.insert_resource(MenuState {
            screen: MenuScreen::Settings,
            ..Default::default()
        });
        app.insert_resource(UserSettings {
            persisted: PersistedSettings::default(),
            path: path.clone(),
        });
        app.insert_resource(RuntimeSync::default());
        app.add_systems(Update, handle_menu_action);
        let send = |app: &mut App, dir: i32| {
            app.insert_resource(PendingAction(Some(MenuAction::FxDensity(dir))));
            app.update();
        };
        send(&mut app, 1);
        assert_eq!(
            app.world().resource::<UserSettings>().persisted.vfx_density,
            FxDensityChoice::Low
        );
        assert!(path.exists());
        assert_eq!(load_persisted(&path).vfx_density, FxDensityChoice::Low);
        send(&mut app, -1);
        assert_eq!(
            app.world().resource::<UserSettings>().persisted.vfx_density,
            FxDensityChoice::Auto
        );
        // Row 10 is the Effects density row; UI volume, Ambience volume,
        // Reset to defaults and Back follow.
        assert_eq!(
            action_for(MenuScreen::Settings, 10, 1),
            Some(MenuAction::FxDensity(1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 11, 1),
            Some(MenuAction::Volume(VolumeKind::Ui, 1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 12, 1),
            Some(MenuAction::Volume(VolumeKind::Ambience, 1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 13, 1),
            Some(MenuAction::ResetDefaults)
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 14, 1),
            Some(MenuAction::Back)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_defaults_action_restores_and_persists_defaults() {
        let dir = std::env::temp_dir().join(format!(
            "br-menu-test-{}-reset-defaults",
            std::process::id()
        ));
        let path = dir.join("settings.ron");
        let custom = PersistedSettings {
            quality: QualityChoice::High,
            aa: Some(AaChoice::Off),
            render_scale: Some(1.5),
            fullscreen: true,
            res_w: 1920,
            res_h: 1080,
            master: 0.1,
            music: 0.05,
            sfx: 0.2,
            mouse_sensitivity: 2.5,
            world_fov_deg: 100.0,
            vfx_density: FxDensityChoice::High,
            ..Default::default()
        };
        let mut app = App::new();
        app.insert_resource(MenuState {
            screen: MenuScreen::Settings,
            ..Default::default()
        });
        app.insert_resource(UserSettings {
            persisted: custom,
            path: path.clone(),
        });
        app.insert_resource(RuntimeSync {
            snapshot: Some((QualityPreset::High, AaMode::Off, 1.5f32.to_bits())),
            settle_pending: false,
        });
        app.insert_resource(QualitySettings {
            preset: QualityPreset::High,
            aa_mode: AaMode::Off,
            render_scale: 1.5,
            adapter_resolved: true,
            ..Default::default()
        });
        app.insert_resource(AudioSettings {
            master: 0.1,
            music: 0.05,
            ..Default::default()
        });
        app.insert_resource(PendingAction(Some(MenuAction::ResetDefaults)));
        app.add_systems(Update, handle_menu_action);
        app.update();

        assert_eq!(
            app.world().resource::<UserSettings>().persisted,
            PersistedSettings::default()
        );
        assert!(path.exists(), "reset must persist settings.ron");
        assert_eq!(load_persisted(&path), PersistedSettings::default());
        assert_eq!(
            app.world().resource::<PendingAction>().0,
            None,
            "action must be consumed"
        );
        let sync = app.world().resource::<RuntimeSync>();
        assert!(sync.settle_pending);
        assert_eq!(sync.snapshot, None);
        let q = app.world().resource::<QualitySettings>();
        assert!(!q.adapter_resolved, "Auto must free the adapter probe");
        let a = app.world().resource::<AudioSettings>();
        assert_eq!(a.master, PersistedSettings::default().master);
        assert_eq!(a.music, PersistedSettings::default().music);
        assert_eq!(a.sfx, PersistedSettings::default().sfx);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fov_action_handler_updates_clamps_and_saves() {
        let dir =
            std::env::temp_dir().join(format!("br-menu-test-{}-fov-action", std::process::id()));
        let path = dir.join("settings.ron");
        let mut app = App::new();
        app.insert_resource(MenuState {
            screen: MenuScreen::Settings,
            ..Default::default()
        });
        app.insert_resource(UserSettings {
            persisted: PersistedSettings::default(),
            path: path.clone(),
        });
        app.insert_resource(RuntimeSync::default());
        app.add_systems(Update, handle_menu_action);

        let send = |app: &mut App, dir: i32| {
            app.insert_resource(PendingAction(Some(MenuAction::Fov(dir))));
            app.update();
        };
        send(&mut app, 1);
        assert_eq!(
            app.world()
                .resource::<UserSettings>()
                .persisted
                .world_fov_deg,
            80.0
        );
        assert!(path.exists());
        assert_eq!(load_persisted(&path).world_fov_deg, 80.0);
        send(&mut app, -1);
        assert_eq!(
            app.world()
                .resource::<UserSettings>()
                .persisted
                .world_fov_deg,
            75.0
        );
        // Drive down to the lower clamp and up past the upper clamp.
        let mut app2 = App::new();
        app2.insert_resource(MenuState {
            screen: MenuScreen::Settings,
            ..Default::default()
        });
        app2.insert_resource(UserSettings {
            persisted: PersistedSettings {
                world_fov_deg: 60.0,
                ..Default::default()
            },
            path: dir.join("low.ron"),
        });
        app2.insert_resource(RuntimeSync::default());
        app2.add_systems(Update, handle_menu_action);
        app2.insert_resource(PendingAction(Some(MenuAction::Fov(-1))));
        app2.update();
        assert_eq!(
            app2.world()
                .resource::<UserSettings>()
                .persisted
                .world_fov_deg,
            60.0
        );
        // action_for(Settings, 9, +1) is the same Fov(+1) a click enqueues.
        assert_eq!(
            action_for(MenuScreen::Settings, 9, 1),
            Some(MenuAction::Fov(1))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_clamps_out_of_range_values() {
        let mut s = PersistedSettings {
            render_scale: Some(9.0),
            res_w: 0,
            res_h: 0,
            master: 2.5,
            music: -1.0,
            sfx: f32::NAN,
            mouse_sensitivity: 99.0,
            world_fov_deg: 999.0,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.world_fov_deg, 110.0);
        assert_eq!(s.render_scale, Some(2.0));
        assert_eq!((s.res_w, s.res_h), (1280, 720));
        assert_eq!(s.master, 1.0);
        assert_eq!(s.music, 0.0);
        assert_eq!(s.sfx, 1.0);
        assert_eq!(s.mouse_sensitivity, 3.0);
    }

    #[test]
    fn save_then_load_roundtrip_via_real_file() {
        let dir = std::env::temp_dir().join(format!(
            "br-menu-test-{}-{}",
            std::process::id(),
            "roundtrip"
        ));
        let path = dir.join("nested").join("settings.ron");
        let s = PersistedSettings {
            quality: QualityChoice::Low,
            aa: Some(AaChoice::Smaa),
            master: 0.33,
            ..Default::default()
        };
        assert!(save_persisted(&s, &path));
        assert!(path.exists());
        assert_eq!(load_persisted(&path), s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_loads_defaults() {
        let path = std::env::temp_dir().join("br-menu-test-definitely-absent-xyz/settings.ron");
        assert_eq!(load_persisted(&path), PersistedSettings::default());
    }

    #[test]
    fn quality_choice_cycles_including_auto() {
        assert_eq!(QualityChoice::Auto.cycle(1), QualityChoice::Low);
        assert_eq!(QualityChoice::High.cycle(1), QualityChoice::Auto);
        assert_eq!(QualityChoice::Auto.cycle(-1), QualityChoice::High);
        assert_eq!(QualityChoice::Low.to_preset(), Some(QualityPreset::Low));
        assert_eq!(QualityChoice::Auto.to_preset(), None);
    }

    // --- Producer side of the chunk_stream preset-sync chain -------------
    //
    // `chunk_stream::sync_config_from_preset` reads the shared
    // `QualitySettings` resource; these tests prove the menu producers
    // mutate that same resource (not a copy/local). Driving a real
    // click headless would need `spawn_menu` (Assets<Image>, the
    // UiButton/picking plugins and a PrimaryWindow), so instead we
    // enqueue the exact `PendingAction` a click/keypress produces and
    // run the real `handle_menu_action` system `install` registers:
    // mouse clicks set it in `observe_action` (wired to
    // `MenuAction::Quality(1)` by `setting_row` for the Quality row)
    // and keyboard Enter/Right/Left set it in `menu_keyboard` via
    // `action_for(Settings, 0, dir)`; `handle_menu_action` consumes it.
    #[test]
    fn menu_quality_action_mutates_shared_quality_settings_to_high() {
        let dir = std::env::temp_dir().join(format!(
            "br-menu-preset-test-{}-quality-high",
            std::process::id()
        ));
        let path = dir.join("settings.ron");

        let mut app = App::new();
        // Exactly what render::install inserts (Medium default, probe
        // unresolved) - the same resource sync_config_from_preset reads.
        app.insert_resource(QualitySettings::default());
        app.insert_resource(MenuState {
            screen: MenuScreen::Settings,
            ..Default::default()
        });
        app.insert_resource(UserSettings {
            persisted: PersistedSettings {
                quality: QualityChoice::Medium,
                ..Default::default()
            },
            path,
        });
        // Medium.cycle(1) == High: the +1 step a Quality-row click enqueues.
        app.insert_resource(PendingAction(Some(MenuAction::Quality(1))));
        app.insert_resource(RuntimeSync::default());
        app.add_systems(Update, handle_menu_action);

        let before = app
            .world()
            .get_resource::<QualitySettings>()
            .expect("QualitySettings inserted");
        assert_eq!(before.preset, QualityPreset::Medium);
        assert_eq!(before.view_distance(), 250.0);

        app.update();

        let q = app
            .world()
            .get_resource::<QualitySettings>()
            .expect("QualitySettings inserted")
            .clone();
        assert_eq!(q.preset, QualityPreset::High);
        assert_eq!(q.view_distance(), 400.0);
        assert_eq!(
            q.view_distance(),
            shared::quality_preset(QualityPreset::High).view_distance_m
        );
        // Explicit choice pins the adapter probe off and resets AA/scale
        // to the High defaults (handle_menu_action Quality arm).
        assert!(q.adapter_resolved);
        assert_eq!(
            q.aa_mode,
            crate::render::default_aa_for_preset(QualityPreset::High)
        );
        assert_eq!(
            q.render_scale,
            shared::quality_preset(QualityPreset::High).render_scale
        );

        let user = app
            .world()
            .get_resource::<UserSettings>()
            .expect("UserSettings inserted");
        assert_eq!(user.persisted.quality, QualityChoice::High);
        assert_eq!(
            app.world().get_resource::<PendingAction>().unwrap().0,
            None,
            "action must be consumed"
        );
        let sync = app
            .world()
            .get_resource::<RuntimeSync>()
            .expect("RuntimeSync inserted");
        assert_eq!(sync.snapshot, Some(quality_snapshot(&q)));
        assert!(!sync.settle_pending);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn persisted_high_quality_choice_applies_to_shared_quality_settings() {
        // The startup producer: menu::install loads UserSettings and
        // applies it via get_resource_mut::<QualitySettings>() +
        // apply_quality_choice. Reproduce that exact call against the
        // world resource render::install inserted.
        let mut app = App::new();
        app.insert_resource(QualitySettings::default());
        let persisted = PersistedSettings {
            quality: QualityChoice::High,
            ..Default::default()
        };
        if let Some(mut q) = app.world_mut().get_resource_mut::<QualitySettings>() {
            apply_quality_choice(&mut q, &persisted);
        }
        let q = app
            .world()
            .get_resource::<QualitySettings>()
            .expect("QualitySettings inserted");
        assert_eq!(q.preset, QualityPreset::High);
        assert_eq!(q.view_distance(), 400.0);
        assert_eq!(
            q.view_distance(),
            shared::quality_preset(QualityPreset::High).view_distance_m
        );
        // Pinned so render's adapter probe cannot overwrite it.
        assert!(q.adapter_resolved);
    }

    #[test]
    fn aa_choice_cycle_matches_aamode_next() {
        for c in [
            AaChoice::Off,
            AaChoice::Fsr1,
            AaChoice::Smaa,
            AaChoice::Taa,
            AaChoice::Fxaa,
        ] {
            assert_eq!(c.cycle(1).to_mode(), c.to_mode().next());
            assert_eq!(c.cycle(-1).to_mode().next(), c.to_mode());
        }
    }

    #[test]
    fn settings_path_resolution_order() {
        assert_eq!(
            settings_path_from(
                Some("/tmp/x.ron".into()),
                Some("/xdg".into()),
                Some("/h".into())
            ),
            PathBuf::from("/tmp/x.ron")
        );
        assert_eq!(
            settings_path_from(None, Some("/xdg".into()), Some("/h".into())),
            PathBuf::from("/xdg/battle-royale/settings.ron")
        );
        assert_eq!(
            settings_path_from(None, None, Some("/h".into())),
            PathBuf::from("/h/.config/battle-royale/settings.ron")
        );
        assert_eq!(
            settings_path_from(Some("".into()), None, None),
            PathBuf::from("settings.ron")
        );
    }

    #[test]
    fn volume_cycle_wraps_and_snaps() {
        assert_eq!(cycle_volume(1.0, 1), 0.0);
        assert_eq!(cycle_volume(0.0, -1), 1.0);
        assert_eq!(cycle_volume(0.5, 1), 0.6);
    }

    #[test]
    fn volume_setting_helpers_cover_all_kinds() {
        let kinds = [
            VolumeKind::Master,
            VolumeKind::Music,
            VolumeKind::Sfx,
            VolumeKind::Ui,
            VolumeKind::Ambience,
        ];
        let p = PersistedSettings::default();
        assert_eq!(volume_setting(&p, VolumeKind::Master), 1.0);
        assert_eq!(volume_setting(&p, VolumeKind::Music), 0.25);
        assert_eq!(volume_setting(&p, VolumeKind::Sfx), 1.0);
        assert_eq!(volume_setting(&p, VolumeKind::Ui), 0.8);
        assert_eq!(volume_setting(&p, VolumeKind::Ambience), 0.35);
        // Deterministic reads.
        for kind in kinds {
            assert_eq!(volume_setting(&p, kind), volume_setting(&p, kind));
        }
        // Setter touches only the matching field, round-trips, and stores
        // its value verbatim (sanitize, not the setter, handles range/NaN).
        for kind in kinds {
            let mut q = PersistedSettings::default();
            set_volume_setting(&mut q, kind, 0.4);
            assert_eq!(volume_setting(&q, kind), 0.4);
            for other in kinds {
                if other != kind {
                    assert_eq!(
                        volume_setting(&q, other),
                        volume_setting(&p, other),
                        "setting {kind:?} must not move {other:?}"
                    );
                }
            }
            assert_eq!(q.version, p.version);
            assert_eq!(q.quality, p.quality);
            assert_eq!(q.aa, p.aa);
            assert_eq!(q.render_scale, p.render_scale);
            assert_eq!(q.fullscreen, p.fullscreen);
            assert_eq!(q.res_w, p.res_w);
            assert_eq!(q.res_h, p.res_h);
            assert_eq!(q.mouse_sensitivity, p.mouse_sensitivity);
            assert_eq!(q.world_fov_deg, p.world_fov_deg);
            assert_eq!(q.vfx_density, p.vfx_density);
            let mut n = PersistedSettings::default();
            set_volume_setting(&mut n, kind, f32::NAN);
            assert!(volume_setting(&n, kind).is_nan());
            let mut hi = PersistedSettings::default();
            set_volume_setting(&mut hi, kind, 1.5);
            assert_eq!(volume_setting(&hi, kind), 1.5);
        }
    }

    #[test]
    fn volume_action_persists_without_audio_resource() {
        let dir = std::env::temp_dir().join(format!(
            "br-menu-test-{}-volume-no-audio",
            std::process::id()
        ));
        let path = dir.join("settings.ron");
        let mut app = App::new();
        assert!(
            app.world().get_resource::<AudioSettings>().is_none(),
            "test must exercise the audio-less handler path"
        );
        app.insert_resource(MenuState {
            screen: MenuScreen::Settings,
            ..Default::default()
        });
        app.insert_resource(UserSettings {
            persisted: PersistedSettings::default(),
            path: path.clone(),
        });
        app.insert_resource(RuntimeSync::default());
        app.add_systems(Update, handle_menu_action);
        let send = |app: &mut App, kind: VolumeKind, dir: i32| {
            app.insert_resource(PendingAction(Some(MenuAction::Volume(kind, dir))));
            app.update();
            assert_eq!(
                app.world().resource::<PendingAction>().0,
                None,
                "volume action must be consumed"
            );
        };
        let mut expected = PersistedSettings::default();
        for (kind, from, to) in [
            (VolumeKind::Master, 1.0f32, 0.9f32),
            (VolumeKind::Music, 0.25, 0.15),
            (VolumeKind::Sfx, 1.0, 0.9),
            (VolumeKind::Ui, 0.8, 0.7),
            (VolumeKind::Ambience, 0.35, 0.25),
        ] {
            assert_eq!(volume_setting(&expected, kind), from);
            assert_eq!(to, cycle_volume(from, -1));
            let before = expected.clone();
            send(&mut app, kind, -1);
            let got = app.world().resource::<UserSettings>().persisted.clone();
            assert_eq!(volume_setting(&got, kind), to, "{kind:?} must step");
            for other in [
                VolumeKind::Master,
                VolumeKind::Music,
                VolumeKind::Sfx,
                VolumeKind::Ui,
                VolumeKind::Ambience,
            ] {
                if other != kind {
                    assert_eq!(
                        volume_setting(&got, other),
                        volume_setting(&before, other),
                        "{kind:?} must not move {other:?}"
                    );
                }
            }
            set_volume_setting(&mut expected, kind, to);
            assert_eq!(got, expected);
            assert_eq!(load_persisted(&path), expected, "change must be saved");
        }
        // +1 on a mid value: Music 0.25 -> 0.35.
        app.world_mut()
            .resource_mut::<UserSettings>()
            .persisted
            .music = 0.25;
        expected.music = 0.25;
        send(&mut app, VolumeKind::Music, 1);
        expected.music = cycle_volume(0.25, 1);
        assert_eq!(expected.music, 0.35);
        let got = app.world().resource::<UserSettings>().persisted.clone();
        assert_eq!(got, expected);
        assert_eq!(load_persisted(&path), expected);
        assert_eq!(
            setting_value_text(SettingKind::Music, Some(&got), None, None),
            "35%"
        );
        // Wrap: Master 1.0 with +1 wraps to 0.0.
        app.world_mut()
            .resource_mut::<UserSettings>()
            .persisted
            .master = 1.0;
        expected.master = 1.0;
        send(&mut app, VolumeKind::Master, 1);
        expected.master = 0.0;
        let got = app.world().resource::<UserSettings>().persisted.clone();
        assert_eq!(volume_setting(&got, VolumeKind::Master), 0.0);
        assert_eq!(got, expected);
        assert_eq!(load_persisted(&path), expected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn volume_action_updates_audio_and_persisted_together() {
        let dir =
            std::env::temp_dir().join(format!("br-menu-test-{}-volume-audio", std::process::id()));
        let path = dir.join("settings.ron");
        let mut app = App::new();
        app.insert_resource(MenuState {
            screen: MenuScreen::Settings,
            ..Default::default()
        });
        app.insert_resource(UserSettings {
            persisted: PersistedSettings {
                sfx: 0.5,
                ..Default::default()
            },
            path: path.clone(),
        });
        app.insert_resource(RuntimeSync::default());
        let mut audio = AudioSettings::default();
        audio.set_bus_volume(AudioBus::Sfx, 0.5);
        app.insert_resource(audio);
        app.add_systems(Update, handle_menu_action);
        let send = |app: &mut App, dir: i32| {
            app.insert_resource(PendingAction(Some(MenuAction::Volume(
                VolumeKind::Sfx,
                dir,
            ))));
            app.update();
            assert_eq!(
                app.world().resource::<PendingAction>().0,
                None,
                "volume action must be consumed"
            );
        };
        let defaults = AudioSettings::default();
        let mut expected = PersistedSettings {
            sfx: 0.5,
            ..Default::default()
        };
        let mut expected_sfx = 0.5f32;
        for (dir, next) in [(1, 0.6f32), (1, 0.7), (-1, 0.6)] {
            expected_sfx = cycle_volume(expected_sfx, dir);
            assert_eq!(expected_sfx, next);
            send(&mut app, dir);
            expected.sfx = expected_sfx;
            let a = app.world().resource::<AudioSettings>();
            assert_eq!(a.bus_volume(AudioBus::Sfx), expected_sfx);
            assert_eq!(a.master, defaults.master);
            assert_eq!(a.music, defaults.music);
            assert_eq!(a.ui, defaults.ui);
            assert_eq!(a.ambience, defaults.ambience);
            let got = app.world().resource::<UserSettings>().persisted.clone();
            assert_eq!(got, expected);
            assert_eq!(load_persisted(&path), expected);
        }
        assert_eq!(expected_sfx, 0.6);
        assert_eq!(expected.sfx, 0.6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn action_map_covers_every_row() {
        assert_eq!(row_count(MenuScreen::Main), 5);
        assert_eq!(row_count(MenuScreen::Settings), 15);
        assert_eq!(row_count(MenuScreen::Credits), 1);
        assert_eq!(row_count(MenuScreen::Controls), 1);
        assert_eq!(action_for(MenuScreen::Main, 0, 1), Some(MenuAction::Play));
        assert_eq!(
            action_for(MenuScreen::Main, 1, 1),
            Some(MenuAction::OpenSettings)
        );
        assert_eq!(
            action_for(MenuScreen::Main, 2, 1),
            Some(MenuAction::OpenCredits)
        );
        assert_eq!(
            action_for(MenuScreen::Main, 3, 1),
            Some(MenuAction::OpenControls)
        );
        assert_eq!(
            action_for(MenuScreen::Main, 3, -1),
            Some(MenuAction::OpenControls)
        );
        assert_eq!(action_for(MenuScreen::Main, 4, 1), Some(MenuAction::Quit));
        assert_eq!(action_for(MenuScreen::Main, 4, -1), Some(MenuAction::Quit));
        assert_eq!(action_for(MenuScreen::Main, 5, 1), None);
        assert_eq!(action_for(MenuScreen::Main, 5, -1), None);
        assert_eq!(
            action_for(MenuScreen::Controls, 0, 1),
            Some(MenuAction::Back)
        );
        assert_eq!(
            action_for(MenuScreen::Controls, 0, -1),
            Some(MenuAction::Back)
        );
        assert_eq!(action_for(MenuScreen::Controls, 1, 1), None);
        for idx in 0..row_count(MenuScreen::Settings) {
            assert!(action_for(MenuScreen::Settings, idx, 1).is_some());
            assert!(action_for(MenuScreen::Settings, idx, -1).is_some());
        }
        assert_eq!(
            action_for(MenuScreen::Settings, 4, 1),
            Some(MenuAction::ToggleFullscreen)
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 8, -1),
            Some(MenuAction::Sensitivity(-1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 9, 1),
            Some(MenuAction::Fov(1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 9, -1),
            Some(MenuAction::Fov(-1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 10, 1),
            Some(MenuAction::FxDensity(1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 10, -1),
            Some(MenuAction::FxDensity(-1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 11, 1),
            Some(MenuAction::Volume(VolumeKind::Ui, 1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 11, -1),
            Some(MenuAction::Volume(VolumeKind::Ui, -1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 12, 1),
            Some(MenuAction::Volume(VolumeKind::Ambience, 1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 12, -1),
            Some(MenuAction::Volume(VolumeKind::Ambience, -1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 13, 1),
            Some(MenuAction::ResetDefaults)
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 13, -1),
            Some(MenuAction::ResetDefaults)
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 14, 1),
            Some(MenuAction::Back)
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 14, -1),
            Some(MenuAction::Back)
        );
        assert_eq!(action_for(MenuScreen::Settings, 15, 1), None);
        assert_eq!(action_for(MenuScreen::Settings, 15, -1), None);
    }

    #[test]
    fn settings_rows_include_ui_and_ambience_volumes() {
        assert_eq!(row_count(MenuScreen::Settings), 15);
        // New volume rows at 11 (UI) and 12 (Ambience).
        assert_eq!(
            action_for(MenuScreen::Settings, 11, 1),
            Some(MenuAction::Volume(VolumeKind::Ui, 1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 11, -1),
            Some(MenuAction::Volume(VolumeKind::Ui, -1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 12, 1),
            Some(MenuAction::Volume(VolumeKind::Ambience, 1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 12, -1),
            Some(MenuAction::Volume(VolumeKind::Ambience, -1))
        );
        // Reset to defaults moved to 13, Back to 14.
        assert_eq!(
            action_for(MenuScreen::Settings, 13, 1),
            Some(MenuAction::ResetDefaults)
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 13, -1),
            Some(MenuAction::ResetDefaults)
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 14, 1),
            Some(MenuAction::Back)
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 14, -1),
            Some(MenuAction::Back)
        );
        assert_eq!(action_for(MenuScreen::Settings, 15, 1), None);
        assert_eq!(action_for(MenuScreen::Settings, 15, -1), None);
        // Rows 0..=10 keep their original mappings.
        assert_eq!(
            action_for(MenuScreen::Settings, 5, 1),
            Some(MenuAction::Volume(VolumeKind::Master, 1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 6, 1),
            Some(MenuAction::Volume(VolumeKind::Music, 1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 7, 1),
            Some(MenuAction::Volume(VolumeKind::Sfx, 1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 8, 1),
            Some(MenuAction::Sensitivity(1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 9, 1),
            Some(MenuAction::Fov(1))
        );
        assert_eq!(
            action_for(MenuScreen::Settings, 10, 1),
            Some(MenuAction::FxDensity(1))
        );
    }

    #[test]
    fn volume_kind_buses_cover_all_audio_buses() {
        assert_eq!(VolumeKind::Master.bus(), AudioBus::Master);
        assert_eq!(VolumeKind::Music.bus(), AudioBus::Music);
        assert_eq!(VolumeKind::Sfx.bus(), AudioBus::Sfx);
        assert_eq!(VolumeKind::Ui.bus(), AudioBus::Ui);
        assert_eq!(VolumeKind::Ambience.bus(), AudioBus::Ambience);
    }

    #[test]
    fn setting_value_text_formats_ui_and_ambience() {
        // Persisted defaults (0.8 UI, 0.35 ambience) without live audio.
        assert_eq!(setting_value_text(SettingKind::Ui, None, None, None), "80%");
        assert_eq!(
            setting_value_text(SettingKind::Ambience, None, None, None),
            "35%"
        );
        // Persisted overrides when no live AudioSettings resource is present.
        let p = PersistedSettings {
            ui: 0.5,
            ambience: 0.4,
            ..Default::default()
        };
        assert_eq!(
            setting_value_text(SettingKind::Ui, Some(&p), None, None),
            "50%"
        );
        assert_eq!(
            setting_value_text(SettingKind::Ambience, Some(&p), None, None),
            "40%"
        );
        // Live AudioSettings wins over persisted values.
        let mut a = AudioSettings::default();
        a.set_bus_volume(AudioBus::Ui, 0.2);
        a.set_bus_volume(AudioBus::Ambience, 0.6);
        assert_eq!(
            setting_value_text(SettingKind::Ui, Some(&p), None, Some(&a)),
            "20%"
        );
        assert_eq!(
            setting_value_text(SettingKind::Ambience, Some(&p), None, Some(&a)),
            "60%"
        );
        // Deterministic: repeated calls agree.
        assert_eq!(
            setting_value_text(SettingKind::Ui, Some(&p), None, Some(&a)),
            setting_value_text(SettingKind::Ui, Some(&p), None, Some(&a))
        );
        assert_eq!(
            setting_value_text(SettingKind::Ambience, Some(&p), None, Some(&a)),
            setting_value_text(SettingKind::Ambience, Some(&p), None, Some(&a))
        );
    }

    #[test]
    fn controls_lines_lists_every_binding() {
        let custom = KeyBindings {
            forward: KeyCode::KeyI,
            back: KeyCode::KeyK,
            left: KeyCode::KeyJ,
            right: KeyCode::KeyL,
            jump: KeyCode::KeyU,
            slide: KeyCode::KeyO,
            sprint: KeyCode::ShiftLeft,
            grapple_alt: KeyCode::KeyG,
            reload: KeyCode::KeyR,
            debug: KeyCode::F1,
            help: KeyCode::KeyH,
        };
        let lines = controls_lines(&custom);
        assert!(!lines.is_empty());
        assert!(lines.iter().all(|l| !l.trim().is_empty()));
        assert_eq!(lines, controls_lines(&custom), "deterministic");
        let joined = lines.join("\n");
        for token in [
            "KeyI",
            "KeyK",
            "KeyJ",
            "KeyL",
            "KeyU",
            "KeyO",
            "ShiftLeft",
            "KeyG",
            "KeyR",
            "F1",
            "KeyH",
            "Tab",
            "RMB",
            "LMB",
            "E",
            "1 / 2 / 3",
            "Wheel",
            "F2",
            "F3",
            "F4",
            "F5",
            "wireframe",
            "F6",
            "F7",
            "mute",
            "F8",
            "audio debug",
            "F10",
            "F11",
            "F12",
            "Gamepad",
            "LeftStick",
            "RightStick",
            "RT fire",
            "LT grapple",
            "LB sprint",
            "A jump",
            "B slide",
        ] {
            assert!(joined.contains(token), "missing {token} in:\n{joined}");
        }
        let default_lines = controls_lines(&KeyBindings::default());
        assert_eq!(default_lines.len(), lines.len());
        let joined_default = default_lines.join("\n");
        for token in ["KeyW", "KeyS", "KeyA", "KeyD", "Space", "KeyC", "KeyF"] {
            assert!(
                joined_default.contains(token),
                "missing default {token} in:\n{joined_default}"
            );
        }
    }

    #[test]
    fn controls_lines_document_wheel_and_graphics_hotkeys() {
        let lines = controls_lines(&KeyBindings::default());
        let joined = lines.join("\n");
        for token in [
            "Wheel: cycle",
            "F2 quality",
            "F3 AA",
            "F4 CAS",
            "F5 wireframe",
            "F6 fog",
            "F7 mute",
            "F8 audio debug",
            "F10 HUD",
            "F11 fullscreen",
        ] {
            assert!(joined.contains(token), "missing {token} in:\n{joined}");
        }
        let in_game = "In-game keys: F2 quality / F3 AA / F4 CAS / F5 wireframe / F6 fog / F7 mute / F8 audio debug / F10 HUD / F11 fullscreen";
        assert!(
            joined.contains(in_game),
            "in-game keys line must document F5 wireframe, F7 mute, F8 audio debug and F11 fullscreen:\n{joined}"
        );
        let in_game_line = lines
            .iter()
            .find(|line| line.starts_with("In-game keys:"))
            .expect("in-game keys line present");
        assert_eq!(in_game_line, in_game);
        let pos = |token: &str| {
            in_game_line
                .find(token)
                .unwrap_or_else(|| panic!("missing {token} in: {in_game_line}"))
        };
        assert!(
            pos("F4 CAS") < pos("F5 wireframe")
                && pos("F5 wireframe") < pos("F6 fog")
                && pos("F6 fog") < pos("F7 mute")
                && pos("F7 mute") < pos("F8 audio debug")
                && pos("F8 audio debug") < pos("F10 HUD")
                && pos("F10 HUD") < pos("F11 fullscreen"),
            "F5 wireframe, F7 mute and F8 audio debug must sit in numeric order between F4 CAS and F10 HUD: {in_game_line}"
        );
    }

    #[test]
    fn window_mode_for_maps_fullscreen_and_windowed() {
        assert!(matches!(
            window_mode_for(true),
            WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
        ));
        assert!(matches!(window_mode_for(false), WindowMode::Windowed));
        assert!(
            matches!(
                window_mode_for(true),
                WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
            ),
            "deterministic"
        );
        assert!(matches!(window_mode_for(false), WindowMode::Windowed));
    }

    fn fullscreen_hotkey_app(
        persisted: PersistedSettings,
        path: &std::path::Path,
        press_f11: bool,
    ) -> App {
        let mut app = App::new();
        let mut keys = ButtonInput::<KeyCode>::default();
        if press_f11 {
            keys.press(KeyCode::F11);
        }
        app.insert_resource(keys);
        app.insert_resource(UserSettings {
            persisted,
            path: path.to_path_buf(),
        });
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.add_systems(Update, fullscreen_hotkey);
        app
    }

    fn window_state(app: &mut App) -> (WindowMode, u32, u32) {
        let world = app.world_mut();
        let mut query = world.query_filtered::<&Window, With<PrimaryWindow>>();
        let window = query.single(world).expect("primary window");
        (
            window.mode,
            window.resolution.physical_width(),
            window.resolution.physical_height(),
        )
    }

    #[test]
    fn fullscreen_hotkey_toggles_window_and_persists() {
        let dir = std::env::temp_dir().join(format!(
            "br-menu-test-{}-f11-fullscreen",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.ron");

        // Windowed -> F11 -> borderless fullscreen, resolution applied, saved.
        let persisted = PersistedSettings {
            fullscreen: false,
            res_w: 1600,
            res_h: 900,
            ..Default::default()
        };
        let mut app = fullscreen_hotkey_app(persisted, &path, true);
        app.update();
        assert!(app.world().resource::<UserSettings>().persisted.fullscreen);
        let (mode, w, h) = window_state(&mut app);
        assert!(matches!(
            mode,
            WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
        ));
        assert_eq!((w, h), (1600, 900));
        let saved = load_persisted(&path);
        assert!(saved.fullscreen);
        assert_eq!((saved.res_w, saved.res_h), (1600, 900));

        // Fullscreen -> F11 -> windowed, saved back as false.
        let persisted = PersistedSettings {
            fullscreen: true,
            res_w: 1920,
            res_h: 1080,
            ..Default::default()
        };
        let mut app = fullscreen_hotkey_app(persisted, &path, true);
        app.update();
        assert!(!app.world().resource::<UserSettings>().persisted.fullscreen);
        let (mode, w, h) = window_state(&mut app);
        assert!(matches!(mode, WindowMode::Windowed));
        assert_eq!((w, h), (1920, 1080));
        let saved = load_persisted(&path);
        assert!(!saved.fullscreen);
        assert_eq!((saved.res_w, saved.res_h), (1920, 1080));

        // No F11: stays windowed, no save, no resource changes.
        let persisted = PersistedSettings {
            fullscreen: false,
            res_w: 2560,
            res_h: 1440,
            ..Default::default()
        };
        let mut app = fullscreen_hotkey_app(persisted.clone(), &path, false);
        app.update();
        assert_eq!(
            app.world().resource::<UserSettings>().persisted,
            persisted,
            "no F11 leaves persisted settings untouched"
        );
        let (mode, w, h) = window_state(&mut app);
        assert!(matches!(mode, WindowMode::Windowed));
        let default_window = Window::default();
        assert_eq!(
            (w, h),
            (
                default_window.resolution.physical_width(),
                default_window.resolution.physical_height()
            ),
            "no F11 leaves the window untouched"
        );
        let saved = load_persisted(&path);
        assert!(
            !saved.fullscreen,
            "no F11 must not rewrite the saved settings"
        );
        assert_eq!((saved.res_w, saved.res_h), (1920, 1080));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn controls_lines_document_f12_screenshot() {
        let lines = controls_lines(&KeyBindings::default());
        let joined = lines.join("\n");
        assert!(
            joined.contains("Screenshot: F12"),
            "missing Screenshot: F12 in:\n{joined}"
        );
    }

    #[test]
    fn controls_lines_document_gamepad_mapping() {
        let lines = controls_lines(&KeyBindings::default());
        let joined = lines.join("\n");
        assert!(
            joined.contains(
                "Gamepad: LeftStick move / RightStick look / RT fire / LT grapple / LB sprint / A jump / B slide"
            ),
            "missing gamepad mapping in:\n{joined}"
        );
    }

    #[test]
    fn controls_lines_gamepad_labels_match_bindings() {
        const MAPPING: &str = "Gamepad: LeftStick move / RightStick look / RT fire / LT grapple / LB sprint / A jump / B slide";
        let lines = controls_lines(&KeyBindings::default());
        assert_eq!(lines.len(), 19);
        let mapping_line = lines
            .iter()
            .find(|l| l.starts_with("Gamepad: LeftStick move"))
            .expect("Gamepad LeftStick mapping line present");
        assert_eq!(mapping_line, MAPPING);
        let joined = lines.join("\n");
        for token in ["RT fire", "LT grapple", "LB sprint"] {
            assert!(joined.contains(token), "missing {token} in:\n{joined}");
        }
        for stale in ["RB fire", "LB grapple", "LT sprint", "(tap)"] {
            assert!(
                !joined.contains(stale),
                "stale gamepad label {stale} still present in:\n{joined}"
            );
        }
        let tokens = [
            "LeftStick move",
            "RightStick look",
            "RT fire",
            "LT grapple",
            "LB sprint",
            "A jump",
            "B slide",
        ];
        let mut prev = None;
        for token in tokens {
            let idx = mapping_line
                .find(token)
                .unwrap_or_else(|| panic!("missing {token} in: {mapping_line}"));
            if let Some(prev_idx) = prev {
                assert!(
                    prev_idx < idx,
                    "{token} out of order in gamepad mapping: {mapping_line}"
                );
            }
            prev = Some(idx);
        }
        for line in [
            "Gamepad actions: X reload / Y pick up / D-pad Left/Right cycle weapons",
            "Gamepad menus: D-pad navigate / Left-Right adjust / A select / B back",
            "Gamepad info: Select: scoreboard / Start: help",
        ] {
            assert!(
                lines.iter().any(|l| l == line),
                "missing adjacent gamepad line {line:?} in: {lines:?}"
            );
        }
        let custom = KeyBindings {
            jump: KeyCode::KeyJ,
            help: KeyCode::F2,
            ..Default::default()
        };
        let custom_lines = controls_lines(&custom);
        assert_eq!(custom_lines, controls_lines(&custom), "deterministic");
        assert_eq!(custom_lines.len(), 19);
        assert!(
            custom_lines.iter().any(|l| l == MAPPING),
            "custom bindings must not alter fixed gamepad mapping line: {custom_lines:?}"
        );
    }

    #[test]
    fn controls_lines_document_gamepad_actions() {
        let lines = controls_lines(&KeyBindings::default());
        let joined = lines.join("\n");
        for token in [
            "Gamepad actions:",
            "X reload",
            "Y pick up",
            "D-pad Left/Right cycle weapons",
        ] {
            assert!(joined.contains(token), "missing {token} in:\n{joined}");
        }
        let custom = KeyBindings {
            forward: KeyCode::KeyI,
            back: KeyCode::KeyK,
            left: KeyCode::KeyJ,
            right: KeyCode::KeyL,
            jump: KeyCode::KeyU,
            slide: KeyCode::KeyO,
            sprint: KeyCode::ShiftLeft,
            grapple_alt: KeyCode::KeyG,
            reload: KeyCode::KeyR,
            debug: KeyCode::F1,
            help: KeyCode::KeyH,
        };
        let custom_lines = controls_lines(&custom);
        assert_eq!(custom_lines, controls_lines(&custom), "deterministic");
        assert!(
            custom_lines
                .iter()
                .any(|l| l
                    == "Gamepad actions: X reload / Y pick up / D-pad Left/Right cycle weapons"),
            "custom bindings must not alter fixed gamepad actions line: {custom_lines:?}"
        );
    }

    #[test]
    fn controls_lines_document_gamepad_menu_navigation() {
        const LINE: &str = "Gamepad menus: D-pad navigate / Left-Right adjust / A select / B back";
        let lines = controls_lines(&KeyBindings::default());
        let joined = lines.join("\n");
        for token in [
            "Gamepad menus:",
            "D-pad navigate",
            "Left-Right adjust",
            "A select",
            "B back",
        ] {
            assert!(joined.contains(token), "missing {token} in:\n{joined}");
        }
        assert!(
            lines.iter().any(|l| l == LINE),
            "missing exact gamepad menu navigation line in:\n{joined}"
        );
        let actions_idx = lines
            .iter()
            .position(|l| l.starts_with("Gamepad actions:"))
            .expect("Gamepad actions line present");
        let menus_idx = lines
            .iter()
            .position(|l| l == LINE)
            .expect("Gamepad menus line present");
        let in_game_idx = lines
            .iter()
            .position(|l| l.starts_with("In-game keys:"))
            .expect("In-game keys line present");
        assert_eq!(
            menus_idx,
            actions_idx + 1,
            "gamepad menus line must immediately follow gamepad actions: {lines:?}"
        );
        assert!(
            menus_idx < in_game_idx,
            "gamepad menus line must precede In-game keys: {lines:?}"
        );
        let custom = KeyBindings {
            forward: KeyCode::KeyI,
            back: KeyCode::KeyK,
            left: KeyCode::KeyJ,
            right: KeyCode::KeyL,
            jump: KeyCode::KeyU,
            slide: KeyCode::KeyO,
            sprint: KeyCode::ShiftLeft,
            grapple_alt: KeyCode::KeyG,
            reload: KeyCode::KeyR,
            debug: KeyCode::F1,
            help: KeyCode::KeyH,
        };
        let custom_lines = controls_lines(&custom);
        assert_eq!(custom_lines, controls_lines(&custom), "deterministic");
        assert!(
            custom_lines.iter().any(|l| l == LINE),
            "custom bindings must not alter fixed gamepad menus line: {custom_lines:?}"
        );
        assert_eq!(
            lines.iter().filter(|l| l.as_str() == LINE).count(),
            1,
            "gamepad menus line must appear once: {lines:?}"
        );
    }

    #[test]
    fn controls_lines_document_gamepad_info_line() {
        const LINE: &str = "Gamepad info: Select: scoreboard / Start: help";
        let lines = controls_lines(&KeyBindings::default());
        let joined = lines.join("\n");
        for token in ["Gamepad info:", "Select: scoreboard", "Start: help"] {
            assert!(joined.contains(token), "missing {token} in:\n{joined}");
        }
        assert!(
            lines.iter().any(|l| l == LINE),
            "missing exact gamepad info line in:\n{joined}"
        );
        let menus_idx = lines
            .iter()
            .position(|l| l.starts_with("Gamepad menus: "))
            .expect("Gamepad menus line present");
        let info_idx = lines
            .iter()
            .position(|l| l == LINE)
            .expect("Gamepad info line present");
        let in_game_idx = lines
            .iter()
            .position(|l| l.starts_with("In-game keys: "))
            .expect("In-game keys line present");
        assert_eq!(
            info_idx,
            menus_idx + 1,
            "gamepad info line must immediately follow gamepad menus: {lines:?}"
        );
        assert_eq!(
            info_idx + 1,
            in_game_idx,
            "gamepad info line must immediately precede In-game keys: {lines:?}"
        );
        assert_eq!(
            lines,
            controls_lines(&KeyBindings::default()),
            "deterministic"
        );
        assert_eq!(
            lines.iter().filter(|l| l.as_str() == LINE).count(),
            1,
            "gamepad info line must appear once: {lines:?}"
        );
        let info_line = &lines[info_idx];
        assert!(
            !info_line.contains('\n') && !info_line.contains('\r'),
            "gamepad info line must be a single line: {info_line:?}"
        );
        let custom = KeyBindings {
            forward: KeyCode::KeyI,
            back: KeyCode::KeyK,
            left: KeyCode::KeyJ,
            right: KeyCode::KeyL,
            jump: KeyCode::KeyU,
            slide: KeyCode::KeyO,
            sprint: KeyCode::ShiftLeft,
            grapple_alt: KeyCode::KeyG,
            reload: KeyCode::KeyR,
            debug: KeyCode::F1,
            help: KeyCode::KeyH,
        };
        let custom_lines = controls_lines(&custom);
        assert!(
            custom_lines.iter().any(|l| l == LINE),
            "custom bindings must not alter fixed gamepad info line: {custom_lines:?}"
        );
        assert_eq!(
            custom_lines.len(),
            lines.len(),
            "custom bindings must not change line count"
        );
    }

    #[test]
    fn controls_lines_document_pointer_capture_line() {
        const LINE: &str = "Mouse: click to lock / Esc to unlock  |  Gamepad: A locks";
        let lines = controls_lines(&KeyBindings::default());
        let joined = lines.join("\n");
        for token in ["Mouse: click to lock", "Esc to unlock", "Gamepad: A locks"] {
            assert!(joined.contains(token), "missing {token} in:\n{joined}");
        }
        assert!(
            lines.iter().any(|l| l == LINE),
            "missing exact pointer capture line in:\n{joined}"
        );
        assert_eq!(
            lines.iter().filter(|l| l.as_str() == LINE).count(),
            1,
            "pointer capture line must appear once: {lines:?}"
        );
        let pointer_idx = lines
            .iter()
            .position(|l| l == LINE)
            .expect("pointer capture line present");
        let help_idx = lines
            .iter()
            .position(|l| l.starts_with("Help: "))
            .expect("Help line present");
        let gamepad_idx = lines
            .iter()
            .position(|l| l.starts_with("Gamepad: LeftStick"))
            .expect("Gamepad LeftStick line present");
        assert!(
            pointer_idx > help_idx,
            "pointer capture line must follow Help line: {lines:?}"
        );
        assert!(
            pointer_idx < gamepad_idx,
            "pointer capture line must precede Gamepad LeftStick line: {lines:?}"
        );
        let pointer_line = &lines[pointer_idx];
        assert!(
            !pointer_line.contains('\n') && !pointer_line.contains('\r'),
            "pointer capture line must be a single line: {pointer_line:?}"
        );
        assert_eq!(
            lines,
            controls_lines(&KeyBindings::default()),
            "deterministic"
        );
        let custom = KeyBindings {
            forward: KeyCode::KeyI,
            back: KeyCode::KeyK,
            left: KeyCode::KeyJ,
            right: KeyCode::KeyL,
            jump: KeyCode::KeyU,
            slide: KeyCode::KeyO,
            sprint: KeyCode::ShiftLeft,
            grapple_alt: KeyCode::KeyG,
            reload: KeyCode::KeyR,
            debug: KeyCode::F1,
            help: KeyCode::KeyH,
        };
        let custom_lines = controls_lines(&custom);
        assert!(
            custom_lines.iter().any(|l| l == LINE),
            "custom bindings must not alter fixed pointer capture line: {custom_lines:?}"
        );
        assert_eq!(
            custom_lines.len(),
            lines.len(),
            "custom bindings must not change line count"
        );
    }

    #[test]
    fn footer_hint_text_includes_navigation_and_screenshot() {
        for (protocol, version_token) in [(1u16, "protocol v1"), (300u16, "protocol v300")] {
            let hint = footer_hint_text(protocol);
            for token in [
                version_token,
                "Up/Down navigate",
                "Left/Right adjust",
                "Enter select",
                "Esc back",
                "F11 fullscreen",
                "F12 screenshot",
                "Pad: D-pad navigate",
                "A select",
                "B back",
            ] {
                assert!(hint.contains(token), "missing {token} in:\n{hint}");
            }
            assert_eq!(hint, footer_hint_text(protocol), "deterministic");
            assert!(
                !hint.contains('\n') && !hint.contains('\r'),
                "footer hint must be a single line:\n{hint}"
            );
        }
        assert_eq!(
            footer_hint_text(1),
            "protocol v1 | Up/Down navigate | Left/Right adjust | Enter select | Esc back | F11 fullscreen | F12 screenshot | Pad: D-pad navigate | A select | B back"
        );
    }

    #[test]
    fn footer_hint_text_mentions_gamepad_nav() {
        let hint = footer_hint_text(42);
        assert!(
            hint.starts_with("protocol v42 | Up/Down navigate"),
            "protocol prefix and keyboard nav must stay first:\n{hint}"
        );
        assert_eq!(
            hint.matches("Pad: D-pad navigate | A select | B back")
                .count(),
            1,
            "gamepad segment must appear exactly once:\n{hint}"
        );
        assert!(
            hint.find("F12 screenshot").unwrap() < hint.find("Pad: D-pad navigate").unwrap(),
            "gamepad segment must follow the keyboard hints:\n{hint}"
        );
        for token in ["D-pad navigate", "A select", "B back"] {
            assert!(hint.contains(token), "missing {token} in:\n{hint}");
        }
        assert!(
            !hint.contains('\n') && !hint.contains('\r'),
            "footer hint must be a single line:\n{hint}"
        );
        assert_eq!(hint, footer_hint_text(42), "deterministic");
        assert!(
            hint.ends_with("Pad: D-pad navigate | A select | B back"),
            "gamepad segment must close the footer hint:\n{hint}"
        );
    }

    fn controls_nav_app(dir: &std::path::Path) -> App {
        let mut app = App::new();
        app.insert_resource(MenuState::default());
        app.insert_resource(UserSettings {
            persisted: PersistedSettings::default(),
            path: dir.join("settings.ron"),
        });
        app.insert_resource(RuntimeSync::default());
        app.insert_resource(PendingAction(None));
        app.add_systems(Update, handle_menu_action);
        app
    }

    #[test]
    fn controls_open_and_back_actions_switch_screens() {
        let dir =
            std::env::temp_dir().join(format!("br-menu-test-{}-controls-nav", std::process::id()));
        let mut app = controls_nav_app(&dir);
        assert_eq!(app.world().resource::<MenuState>().screen, MenuScreen::Main);
        // Main row 3 (Controls) -> Controls screen.
        app.insert_resource(PendingAction(action_for(MenuScreen::Main, 3, 1)));
        app.update();
        assert_eq!(
            app.world().resource::<MenuState>().screen,
            MenuScreen::Controls
        );
        assert_eq!(app.world().resource::<PendingAction>().0, None);
        // Back -> Main (and persists settings on the way out).
        app.insert_resource(PendingAction(action_for(MenuScreen::Controls, 0, 1)));
        app.update();
        assert_eq!(app.world().resource::<MenuState>().screen, MenuScreen::Main);
        assert!(dir.join("settings.ron").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quit_action_requests_exit_and_system_sends_app_exit() {
        let dir = std::env::temp_dir().join(format!("br-menu-test-{}-quit", std::process::id()));
        let mut app = App::new();
        app.add_message::<AppExit>();
        app.insert_resource(MenuState::default());
        app.insert_resource(UserSettings {
            persisted: PersistedSettings::default(),
            path: dir.join("settings.ron"),
        });
        app.insert_resource(RuntimeSync::default());
        app.insert_resource(PendingAction(None));
        app.add_systems(Update, (handle_menu_action, quit_on_request).chain());
        assert_eq!(app.world().resource::<MenuState>().screen, MenuScreen::Main);
        assert!(!app.world().resource::<MenuState>().quit_requested);
        // Main row 4 (Quit) -> request flag, then quit_on_request writes AppExit.
        app.insert_resource(PendingAction(action_for(MenuScreen::Main, 4, 1)));
        app.update();
        let menu = app.world().resource::<MenuState>();
        assert_eq!(
            menu.screen,
            MenuScreen::Main,
            "Quit must not switch screens"
        );
        assert!(
            !menu.quit_requested,
            "quit_on_request must clear the flag after handling it"
        );
        assert_eq!(app.world().resource::<PendingAction>().0, None);
        let exits = app.world().resource::<Messages<AppExit>>();
        assert_eq!(exits.len(), 1);
        assert_eq!(
            exits.iter_current_update_messages().next(),
            Some(&AppExit::Success)
        );
        assert_eq!(exits.iter_current_update_messages().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn escape_from_controls_enqueues_back() {
        let mut app = App::new();
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Escape);
        app.insert_resource(keys);
        app.insert_resource(MenuState {
            screen: MenuScreen::Controls,
            seen_screen: MenuScreen::Controls,
            ..Default::default()
        });
        app.insert_resource(PendingAction(None));
        app.add_systems(Update, menu_keyboard);
        app.update();
        assert_eq!(
            app.world().resource::<PendingAction>().0,
            Some(MenuAction::Back)
        );
    }

    #[test]
    fn dirt_pixels_sized_and_nonuniform() {
        let px = dirt_pixels(64, 64);
        assert_eq!(px.len(), 64 * 64 * 4);
        assert!(px.chunks(4).all(|p| p[3] == 255));
        let first = &px[0..4];
        assert!(px.chunks(4).any(|p| p != first), "dirt must vary per pixel");
    }

    #[test]
    fn splash_pick_is_deterministic_per_seed_and_in_list() {
        assert_eq!(pick_splash(42), pick_splash(42));
        for seed in [0u64, 1, 7, 123_456, u64::MAX] {
            assert!(SPLASHES.contains(&pick_splash(seed)));
        }
    }

    #[test]
    fn splash_list_has_eighteen_entries_with_originals_first() {
        assert_eq!(SPLASHES.len(), 18);
        assert_eq!(SPLASHES[0], "100% voxel!");
        for line in [
            "Now with dust motes!",
            "Sunbeams included!",
            "Zone wall says hi!",
        ] {
            assert!(SPLASHES.contains(&line), "missing splash {line}");
        }
    }

    #[test]
    fn stone_button_states_order() {
        // normal < hover tone, pressed darkest (inset look).
        let n = btn_color(false, false, false, false);
        let h = btn_color(false, true, false, false);
        let p = btn_color(false, false, true, true);
        assert_ne!(n, h);
        assert_ne!(h, p);
    }

    #[test]
    fn lobby_list_from_ready_ids() {
        assert_eq!(
            format_lobby_list(&[], 0, None),
            "No lobby yet - waiting for the server..."
        );
        let s = format_lobby_list(&[3, 1, 1], 20, Some(3));
        assert!(s.starts_with("Players (20):"), "{s}");
        assert!(s.contains("* #1"), "{s}");
        assert!(s.contains("* #3 (you)"), "{s}");
        assert!(s.contains("- 18 waiting"), "{s}");
        let full = format_lobby_list(&[1, 2], 2, None);
        assert!(!full.contains("waiting"), "{full}");
    }

    #[test]
    fn match_end_line_cases() {
        assert_eq!(match_end_line(None, Some(1), None, 0), None);
        let win = match_end_line(Some(1), Some(1), Some(1), 4).unwrap();
        assert!(
            win.contains("#1 WINNER") && win.contains("4 kills"),
            "{win}"
        );
        let placed = match_end_line(Some(9), Some(1), Some(5), 2).unwrap();
        assert!(placed.contains("Winner #9"), "{placed}");
        assert!(placed.contains("~#5"), "{placed}");
        let unknown = match_end_line(Some(9), Some(1), None, 0).unwrap();
        assert!(
            unknown.contains("Winner #9") && !unknown.contains('~'),
            "{unknown}"
        );
    }

    #[test]
    fn credits_pagination_wraps_and_splits() {
        let pages = credits_pages(CREDITS_PATH);
        assert!(pages.len() > 1, "credits should paginate: {}", pages.len());
        for p in &pages {
            assert!(p.lines().count() <= CREDITS_LINES_PER_PAGE, "page overflow");
        }
        let all = pages.join("\n");
        assert!(all.contains("CC-BY-3.0"), "license section kept");
        assert!(all.contains("CC0"), "cc0 section kept");
        assert!(all.contains("Vincent Sevedge"), "attribution kept");
        assert!(all.contains("Kenney"), "attribution kept");
        let mut out = Vec::new();
        wrap_line(&"x".repeat(300), 92, &mut out);
        assert!(out.len() >= 4 && out.iter().all(|l| l.chars().count() <= 92));
    }

    #[test]
    fn hover_sound_edge_truth_table() {
        assert!(hover_sound_edge(false, true, true));
        assert!(!hover_sound_edge(true, true, true));
        assert!(!hover_sound_edge(false, false, true));
        assert!(!hover_sound_edge(false, true, false));
        assert!(!hover_sound_edge(true, false, false));
    }

    #[test]
    fn next_splash_advances_seed_and_picks_in_list() {
        let seeds = [0u64, 1, 7, 42, 123_456, u64::MAX];
        for seed in seeds {
            let first = next_splash(seed);
            let again = next_splash(seed);
            assert_eq!(first, again, "next_splash must be deterministic");
            let (new_seed, line) = first;
            assert_ne!(new_seed, seed, "LCG must advance the seed");
            assert!(SPLASHES.contains(&line), "line {line} not in SPLASHES");
            assert_eq!(line, pick_splash(new_seed));
        }
        // Across the seed set, the second re-roll is not simply the same
        // sequence of lines as the first (fresh picks, no collision claim
        // for any single seed).
        let first_lines: Vec<&str> = seeds.iter().map(|&s| next_splash(s).1).collect();
        let second_lines: Vec<&str> = seeds
            .iter()
            .map(|&s| {
                let (seed1, _) = next_splash(s);
                next_splash(seed1).1
            })
            .collect();
        assert_ne!(first_lines, second_lines);
    }

    #[test]
    fn splash_pulse_scale_pulses_and_guards() {
        let amp = SPLASH_PULSE_AMP;
        let rate = SPLASH_PULSE_RAD_PER_S;
        assert!(amp.is_finite() && amp > 0.0);
        assert!(rate.is_finite() && rate > 0.0);
        assert!(amp > 0.0 && amp < 0.5, "amp {amp} out of (0.0, 0.5)");

        // Non-finite time falls back to the exact rest scale (no NaN).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(splash_pulse_scale(bad), 1.0, "t={bad}");
        }

        // Rest at t = 0 (sin 0 = 0) is exactly 1.0.
        assert_eq!(splash_pulse_scale(0.0), 1.0);

        // Crest and trough of the sine wave.
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crest = splash_pulse_scale(crest_t);
        let trough = splash_pulse_scale(trough_t);
        assert!((crest - (1.0 + amp)).abs() < 1e-4, "crest {crest}");
        assert!((crest - 1.09).abs() < 1e-4, "crest {crest}");
        assert!((trough - (1.0 - amp)).abs() < 1e-4, "trough {trough}");
        assert!((trough - 0.91).abs() < 1e-4, "trough {trough}");

        // Periodic with TAU / rate.
        let period = std::f32::consts::TAU / rate;
        for t in [0.0_f32, 0.13, 0.75, 2.4] {
            let a = splash_pulse_scale(t);
            let b = splash_pulse_scale(t + period);
            assert!((a - b).abs() < 1e-4, "period t={t}: {a} vs {b}");
        }

        // Numerically identical to the legacy inline formula for finite t.
        for t in [0.1_f32, 0.37, 1.0, 2.5, 4.2] {
            let legacy = 1.0 + 0.09 * (t * 6.0).sin();
            let got = splash_pulse_scale(t);
            assert!(
                (got - legacy).abs() < 1e-6,
                "legacy t={t}: got {got}, want {legacy}"
            );
            assert_eq!(got.to_bits(), splash_pulse_scale(t).to_bits());
        }

        // Sweep: always finite, bounded around 1.0, deterministic.
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let got = splash_pulse_scale(t);
            assert!(got.is_finite(), "non-finite at t={t}");
            assert!(
                (1.0 - amp - 1e-5..=1.0 + amp + 1e-5).contains(&got),
                "out of bounds at t={t}: {got}"
            );
            assert_eq!(got.to_bits(), splash_pulse_scale(t).to_bits());
        }
    }

    #[test]
    fn splash_pulse_scale_matches_legacy_amplitude() {
        let amp = SPLASH_PULSE_AMP;
        let rate = SPLASH_PULSE_RAD_PER_S;
        assert_eq!(amp, 0.09);
        assert_eq!(rate, 6.0);

        // Rest, crest and trough bounds.
        let rest = splash_pulse_scale(0.0);
        let crest = splash_pulse_scale(std::f32::consts::FRAC_PI_2 / rate);
        let trough = splash_pulse_scale(3.0 * std::f32::consts::FRAC_PI_2 / rate);
        assert_eq!(rest, 1.0);
        assert!(rest >= 1.0 - amp && rest <= 1.0 + amp);
        assert!(crest >= 1.0 + amp - 1e-4 && crest <= 1.0 + amp + 1e-4);
        assert!(trough >= 1.0 - amp - 1e-4 && trough <= 1.0 - amp + 1e-4);

        // Output stays strictly positive across the sweep (valid UI scale).
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let got = splash_pulse_scale(t);
            assert!(got > 0.5, "unexpectedly small scale at t={t}: {got}");
        }
    }

    #[test]
    fn splash_pulse_tint_breathes_between_base_and_crest() {
        let base = SPLASH_TINT_BASE_RGB;
        let crest = SPLASH_TINT_CREST_RGB;
        let amp = SPLASH_PULSE_AMP;
        let rate = SPLASH_PULSE_RAD_PER_S;

        // Palette anchors: classic splash yellow at trough, paler gold at crest.
        let want_base = [1.0_f32, 0.98, 0.28];
        let want_crest = [1.0_f32, 1.0, 0.55];
        for ch in 0..3 {
            assert!(
                (base[ch] - want_base[ch]).abs() < 1e-6,
                "base ch {ch}: {} vs {}",
                base[ch],
                want_base[ch]
            );
            assert!(
                (crest[ch] - want_crest[ch]).abs() < 1e-6,
                "crest ch {ch}: {} vs {}",
                crest[ch],
                want_crest[ch]
            );
            assert!(base[ch].is_finite() && (0.0..=1.0).contains(&base[ch]));
            assert!(crest[ch].is_finite() && (0.0..=1.0).contains(&crest[ch]));
        }
        assert_ne!(base, crest, "base and crest tints must differ");

        // Non-finite time falls back to the exact base tint (no NaN).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = splash_pulse_tint(bad);
            for ch in 0..3 {
                assert!(
                    (got[ch] - base[ch]).abs() < 1e-6,
                    "non-finite t={bad} ch {ch}: {} vs {}",
                    got[ch],
                    base[ch]
                );
            }
        }

        // Per-channel midpoint helper.
        let mid = [
            (base[0] + crest[0]) * 0.5,
            (base[1] + crest[1]) * 0.5,
            (base[2] + crest[2]) * 0.5,
        ];
        let assert_near = |got: [f32; 3], want: [f32; 3], tol: f32, what: &str| {
            for ch in 0..3 {
                assert!(
                    (got[ch] - want[ch]).abs() < tol,
                    "{what} ch {ch}: {} vs {}",
                    got[ch],
                    want[ch]
                );
            }
        };
        // t = 0 (sin 0 = 0) sits at the per-channel midpoint.
        assert_near(splash_pulse_tint(0.0), mid, 1e-5, "t=0 midpoint");

        // Scale crest and brightest tint coincide; trough and base coincide.
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        assert_near(splash_pulse_tint(crest_t), crest, 1e-5, "crest tint");
        assert!(
            (splash_pulse_scale(crest_t) - (1.0 + amp)).abs() < 1e-5,
            "crest scale {}",
            splash_pulse_scale(crest_t)
        );
        assert_near(splash_pulse_tint(trough_t), base, 1e-5, "trough tint");
        assert!(
            (splash_pulse_scale(trough_t) - (1.0 - amp)).abs() < 1e-5,
            "trough scale {}",
            splash_pulse_scale(trough_t)
        );

        // Periodic with TAU / rate.
        let period = std::f32::consts::TAU / rate;
        for t in [0.0_f32, 0.37, 1.2, 2.9] {
            let a = splash_pulse_tint(t);
            let b = splash_pulse_tint(t + period);
            for ch in 0..3 {
                assert!(
                    (a[ch] - b[ch]).abs() < 1e-4,
                    "period t={t} ch {ch}: {} vs {}",
                    a[ch],
                    b[ch]
                );
            }
        }

        // Sweep: finite, bounded, deterministic, and in phase with scale.
        let lo = [
            base[0].min(crest[0]) - 1e-5,
            base[1].min(crest[1]) - 1e-5,
            base[2].min(crest[2]) - 1e-5,
        ];
        let hi = [
            base[0].max(crest[0]) + 1e-5,
            base[1].max(crest[1]) + 1e-5,
            base[2].max(crest[2]) + 1e-5,
        ];
        for i in 0..100 {
            let t = i as f32 * 4.0 / 100.0;
            let got = splash_pulse_tint(t);
            let again = splash_pulse_tint(t);
            for ch in 0..3 {
                assert!(got[ch].is_finite(), "non-finite at t={t} ch {ch}");
                assert!(
                    (lo[ch]..=hi[ch]).contains(&got[ch]),
                    "out of bounds at t={t} ch {ch}: {}",
                    got[ch]
                );
                assert_eq!(got[ch].to_bits(), again[ch].to_bits());
            }
            let scale = splash_pulse_scale(t);
            let dist_to_base = (got[2] - base[2]).abs();
            let dist_to_crest = (got[2] - crest[2]).abs();
            if scale > 1.0 + 1e-4 {
                // Scale above rest: tint blue rises past the midpoint toward crest.
                assert!(
                    got[2] > mid[2],
                    "rising t={t}: blue {} not above midpoint {}",
                    got[2],
                    mid[2]
                );
                assert!(
                    dist_to_crest < dist_to_base,
                    "rising t={t}: tint not closer to crest ({dist_to_crest} vs {dist_to_base})"
                );
            } else if scale < 1.0 - 1e-4 {
                // Scale below rest: tint blue dips below the midpoint toward base.
                assert!(
                    got[2] < mid[2],
                    "falling t={t}: blue {} not below midpoint {}",
                    got[2],
                    mid[2]
                );
                assert!(
                    dist_to_base < dist_to_crest,
                    "falling t={t}: tint not closer to base ({dist_to_base} vs {dist_to_crest})"
                );
            }
        }

        // Scale crosses 1.0 at t = 0 and t = PI / rate: tint sits at midpoint.
        let half_t = std::f32::consts::PI / rate;
        assert!((splash_pulse_scale(0.0) - 1.0).abs() < 1e-6);
        assert!((splash_pulse_scale(half_t) - 1.0).abs() < 1e-5);
        assert_near(splash_pulse_tint(0.0), mid, 1e-5, "t=0 rest midpoint");
        assert_near(
            splash_pulse_tint(half_t),
            mid,
            1e-5,
            "half-period rest midpoint",
        );
    }

    #[test]
    fn splash_pulse_tint_base_matches_splash_yellow() {
        let base = SPLASH_TINT_BASE_RGB;
        let spawn = SPLASH_YELLOW.to_srgba();
        assert!((spawn.red - base[0]).abs() < 1e-6, "red {}", spawn.red);
        assert!(
            (spawn.green - base[1]).abs() < 1e-6,
            "green {}",
            spawn.green
        );
        assert!((spawn.blue - base[2]).abs() < 1e-6, "blue {}", spawn.blue);
        assert_eq!(spawn.alpha, 1.0, "splash yellow is opaque");
    }

    #[test]
    fn splash_pulse_rotation_deg_syncs_with_scale_pulse() {
        let base = SPLASH_BASE_ROT_DEG;
        let amp = SPLASH_ROT_AMP_DEG;
        let rate = SPLASH_PULSE_RAD_PER_S;
        assert!((base - (-14.0)).abs() < 1e-6, "base {base}");
        assert!((amp - 2.5).abs() < 1e-6, "amp {amp}");
        assert!(base.is_finite() && amp.is_finite());
        assert!(amp > 0.0 && amp < 10.0, "amp {amp} out of (0.0, 10.0)");

        // Non-finite time falls back to the exact resting tilt.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = splash_pulse_rotation_deg(bad);
            assert!(
                (got - base).abs() < 1e-6,
                "non-finite t={bad}: got {got}, want {base}"
            );
        }

        // Scale crossings at t = 0 and t = PI / rate sit at the resting tilt.
        assert!((splash_pulse_rotation_deg(0.0) - base).abs() < 1e-5);
        let half_t = std::f32::consts::PI / rate;
        assert!(
            (splash_pulse_rotation_deg(half_t) - base).abs() < 1e-5,
            "half-period t={half_t}: {}",
            splash_pulse_rotation_deg(half_t)
        );

        // Phase sync: at the scale crest the tilt is most upright
        // (base + amp = -11.5), at the trough most flat (base - amp = -16.5).
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crest_rot = splash_pulse_rotation_deg(crest_t);
        assert!(
            (crest_rot - (base + amp)).abs() < 1e-5,
            "crest rot {crest_rot}"
        );
        assert!((crest_rot - -11.5).abs() < 1e-5, "crest rot {crest_rot}");
        assert!(
            (splash_pulse_scale(crest_t) - (1.0 + SPLASH_PULSE_AMP)).abs() < 1e-5,
            "crest scale {}",
            splash_pulse_scale(crest_t)
        );
        let trough_rot = splash_pulse_rotation_deg(trough_t);
        assert!(
            (trough_rot - (base - amp)).abs() < 1e-5,
            "trough rot {trough_rot}"
        );
        assert!((trough_rot - -16.5).abs() < 1e-5, "trough rot {trough_rot}");
        assert!(
            (splash_pulse_scale(trough_t) - (1.0 - SPLASH_PULSE_AMP)).abs() < 1e-5,
            "trough scale {}",
            splash_pulse_scale(trough_t)
        );

        // Periodic with TAU / rate.
        let period = std::f32::consts::TAU / rate;
        for t in [0.0_f32, 0.37, 1.2, 2.9] {
            let a = splash_pulse_rotation_deg(t);
            let b = splash_pulse_rotation_deg(t + period);
            assert!((a - b).abs() < 1e-4, "period t={t}: {a} vs {b}");
        }

        // Sweep: finite, bounded, deterministic, and in phase with scale.
        let lo = base - amp - 1e-4;
        let hi = base + amp + 1e-4;
        for i in 0..100 {
            let t = i as f32 * 4.0 / 100.0;
            let got = splash_pulse_rotation_deg(t);
            let again = splash_pulse_rotation_deg(t);
            assert!(got.is_finite(), "non-finite at t={t}");
            assert!(
                (lo..=hi).contains(&got),
                "out of bounds at t={t}: {got} not in {lo}..={hi}"
            );
            assert_eq!(got.to_bits(), again.to_bits());
            let scale = splash_pulse_scale(t);
            if scale > 1.0 + 1e-4 {
                assert!(got > base, "rising t={t}: rot {got} not above base {base}");
            } else if scale < 1.0 - 1e-4 {
                assert!(got < base, "falling t={t}: rot {got} not below base {base}");
            }
        }
    }

    #[test]
    fn splash_pulse_rotation_deg_constants_and_spawn_tilt() {
        let base = SPLASH_BASE_ROT_DEG;
        let amp = SPLASH_ROT_AMP_DEG;
        let spawn_tilt_deg = -14.0_f32;
        assert!(
            (base - spawn_tilt_deg).abs() < 1e-6,
            "base {base} does not match spawn tilt {spawn_tilt_deg}"
        );
        assert!(
            base > -90.0 && base < 0.0,
            "base {base} out of (-90.0, 0.0)"
        );
        assert!(amp > 0.0 && amp < 10.0, "amp {amp} out of (0.0, 10.0)");
        assert!(
            (splash_pulse_rotation_deg(0.0) - base).abs() < 1e-6,
            "rest pose not preserved at t = 0: {} vs {base}",
            splash_pulse_rotation_deg(0.0)
        );
    }

    #[test]
    fn splash_pulse_bob_px_follows_phase_and_guards() {
        let amp = SPLASH_BOB_AMP_PX;
        let rate = SPLASH_PULSE_RAD_PER_S;
        assert!((amp - 2.0).abs() < 1e-6, "amp {amp}");
        assert!((rate - 6.0).abs() < 1e-6, "rate {rate}");
        assert!(amp.is_finite() && amp > 0.0, "amp {amp}");
        assert!(amp > 0.0 && amp < 10.0, "amp {amp} out of (0.0, 10.0)");

        // Rest at t = 0 (sin 0 = 0).
        assert!(
            splash_pulse_bob_px(0.0).abs() < 1e-6,
            "t=0 bob {}",
            splash_pulse_bob_px(0.0)
        );

        // Crest floats up by +amp, trough sinks by -amp, half period rests.
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let half_t = std::f32::consts::PI / rate;
        let crest = splash_pulse_bob_px(crest_t);
        assert!((crest - amp).abs() < 1e-5, "crest bob {crest}, want {amp}");
        let trough = splash_pulse_bob_px(trough_t);
        assert!(
            (trough - (-amp)).abs() < 1e-5,
            "trough bob {trough}, want {}",
            -amp
        );
        let half = splash_pulse_bob_px(half_t);
        assert!(half.abs() < 1e-5, "half-period bob {half}, want 0.0");

        // Non-finite time falls back to the exact rest bob (no NaN).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(splash_pulse_bob_px(bad), 0.0, "t={bad}");
        }

        // Sweep: finite, bounded, deterministic.
        let period = std::f32::consts::TAU / rate;
        let lo = -amp - 1e-5;
        let hi = amp + 1e-5;
        for i in 0..100 {
            let t = i as f32 * period / 100.0;
            let got = splash_pulse_bob_px(t);
            let again = splash_pulse_bob_px(t);
            assert!(got.is_finite(), "non-finite at t={t}");
            assert!(
                (lo..=hi).contains(&got),
                "out of bounds at t={t}: {got} not in {lo}..={hi}"
            );
            assert_eq!(got.to_bits(), again.to_bits());
        }

        // Periodic with TAU / rate.
        for t in [0.05_f32, 0.3, 0.7] {
            let a = splash_pulse_bob_px(t);
            let b = splash_pulse_bob_px(t + period);
            assert!(
                (a - b).abs() < 1e-4,
                "period t={t}: {a} vs {b} (period {period})"
            );
        }
    }

    #[test]
    fn splash_pulse_bob_px_same_phase_as_scale_tint_and_tilt() {
        let amp = SPLASH_BOB_AMP_PX;
        let rate = SPLASH_PULSE_RAD_PER_S;
        let rot_base = SPLASH_BASE_ROT_DEG;
        let rot_amp = SPLASH_ROT_AMP_DEG;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let half_t = std::f32::consts::PI / rate;

        // Crest: highest float, largest scale, most upright tilt.
        let crest_bob = splash_pulse_bob_px(crest_t);
        let crest_scale = splash_pulse_scale(crest_t);
        let crest_rot = splash_pulse_rotation_deg(crest_t);
        assert!(
            (crest_bob - amp).abs() < 1e-5,
            "crest bob {crest_bob}, want {amp}"
        );
        assert!(
            (crest_scale - (1.0 + SPLASH_PULSE_AMP)).abs() < 1e-5,
            "crest scale {crest_scale}"
        );
        assert!(
            (crest_rot - (rot_base + rot_amp)).abs() < 1e-5,
            "crest rot {crest_rot}"
        );

        // Trough: lowest float, smallest scale, flattest tilt.
        let trough_bob = splash_pulse_bob_px(trough_t);
        let trough_scale = splash_pulse_scale(trough_t);
        let trough_rot = splash_pulse_rotation_deg(trough_t);
        assert!(
            (trough_bob - (-amp)).abs() < 1e-5,
            "trough bob {trough_bob}, want {}",
            -amp
        );
        assert!(
            (trough_scale - (1.0 - SPLASH_PULSE_AMP)).abs() < 1e-5,
            "trough scale {trough_scale}"
        );
        assert!(
            (trough_rot - (rot_base - rot_amp)).abs() < 1e-5,
            "trough rot {trough_rot}"
        );

        // Half period: everything back at rest.
        let half_bob = splash_pulse_bob_px(half_t);
        let half_scale = splash_pulse_scale(half_t);
        let half_rot = splash_pulse_rotation_deg(half_t);
        assert!(half_bob.abs() < 1e-5, "half bob {half_bob}, want 0.0");
        assert!(
            (half_scale - 1.0).abs() < 1e-5,
            "half scale {half_scale}, want 1.0"
        );
        assert!(
            (half_rot - rot_base).abs() < 1e-5,
            "half rot {half_rot}, want {rot_base}"
        );

        // Deterministic: repeated calls agree bit-for-bit.
        for t in [crest_t, trough_t, half_t, 0.42_f32] {
            assert_eq!(
                splash_pulse_bob_px(t).to_bits(),
                splash_pulse_bob_px(t).to_bits(),
                "bob not deterministic at t={t}"
            );
            assert_eq!(
                splash_pulse_scale(t).to_bits(),
                splash_pulse_scale(t).to_bits(),
                "scale not deterministic at t={t}"
            );
            assert_eq!(
                splash_pulse_rotation_deg(t).to_bits(),
                splash_pulse_rotation_deg(t).to_bits(),
                "tilt not deterministic at t={t}"
            );
        }
    }

    #[test]
    fn splash_pulse_eased_scale_matches_legacy_at_peaks_and_guards_non_finite() {
        let amp = SPLASH_PULSE_AMP;
        let rate = SPLASH_PULSE_RAD_PER_S;
        let min_scale = 1.0 - amp;
        let max_scale = 1.0 + amp;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crossing_t = std::f32::consts::PI / rate;

        // Eased scale equals the legacy raw scale at crest, trough and both
        // zero crossings.
        for t in [crest_t, trough_t, 0.0_f32, crossing_t] {
            let eased = splash_pulse_scale_eased(t);
            let legacy = splash_pulse_scale(t);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "peak/crossing t={t}: eased {eased} vs legacy {legacy}"
            );
        }

        // Exact crest, trough and crossing anchors.
        let crest = splash_pulse_scale_eased(crest_t);
        assert!((crest - max_scale).abs() < 1e-5, "crest {crest}");
        let trough = splash_pulse_scale_eased(trough_t);
        assert!((trough - min_scale).abs() < 1e-5, "trough {trough}");
        assert!((splash_pulse_scale_eased(0.0) - 1.0).abs() < 1e-6);
        assert!((splash_pulse_scale_eased(crossing_t) - 1.0).abs() < 1e-5);

        // Smoothstep shoulders: faster through the upper shoulder (eased >
        // legacy) and lower shoulder (eased < legacy), still in bounds.
        let upper_t = std::f32::consts::FRAC_PI_4 / rate;
        let upper_eased = splash_pulse_scale_eased(upper_t);
        let upper_legacy = splash_pulse_scale(upper_t);
        assert!(
            upper_eased > upper_legacy,
            "upper shoulder t={upper_t}: eased {upper_eased} not above legacy {upper_legacy}"
        );
        assert!(
            upper_eased <= max_scale + 1e-5,
            "upper shoulder out of bounds: {upper_eased}"
        );
        let lower_t = -std::f32::consts::FRAC_PI_4 / rate;
        let lower_eased = splash_pulse_scale_eased(lower_t);
        let lower_legacy = splash_pulse_scale(lower_t);
        assert!(
            lower_eased < lower_legacy,
            "lower shoulder t={lower_t}: eased {lower_eased} not below legacy {lower_legacy}"
        );
        assert!(
            lower_eased >= min_scale - 1e-5,
            "lower shoulder out of bounds: {lower_eased}"
        );

        // Non-finite time falls back to the exact midpoint weight and rest
        // scale 1.0 (no NaN).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                splash_breath_weight_eased(bad),
                0.5,
                "weight fallback t={bad}"
            );
            assert_eq!(splash_pulse_scale_eased(bad), 1.0, "scale fallback t={bad}");
        }

        // Sweep: finite, bounded, deterministic.
        for i in 0..=100 {
            let t = i as f32;
            let got = splash_pulse_scale_eased(t);
            let again = splash_pulse_scale_eased(t);
            let weight = splash_breath_weight_eased(t);
            assert!(got.is_finite(), "non-finite scale at t={t}");
            assert!(weight.is_finite(), "non-finite weight at t={t}");
            assert!(
                (0.0..=1.0).contains(&weight),
                "weight out of bounds at t={t}: {weight}"
            );
            assert!(
                (min_scale - 1e-5..=max_scale + 1e-5).contains(&got),
                "scale out of bounds at t={t}: {got}"
            );
            assert_eq!(got.to_bits(), again.to_bits(), "not deterministic t={t}");
        }
    }

    #[test]
    fn splash_pulse_eased_tint_rotation_bob_parity_and_bounds() {
        let base_tint = SPLASH_TINT_BASE_RGB;
        let crest_tint = SPLASH_TINT_CREST_RGB;
        let rot_base = SPLASH_BASE_ROT_DEG;
        let rot_amp = SPLASH_ROT_AMP_DEG;
        let bob_amp = SPLASH_BOB_AMP_PX;
        let rate = SPLASH_PULSE_RAD_PER_S;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crossing_t = std::f32::consts::PI / rate;

        // Parity with the legacy raw helpers at crest, trough and crossings.
        for t in [crest_t, trough_t, 0.0_f32, crossing_t] {
            let eased_tint = splash_pulse_tint_eased(t);
            let legacy_tint = splash_pulse_tint(t);
            for ch in 0..3 {
                assert!(
                    (eased_tint[ch] - legacy_tint[ch]).abs() < 1e-6,
                    "tint t={t} ch {ch}: eased {} vs legacy {}",
                    eased_tint[ch],
                    legacy_tint[ch]
                );
            }
            let eased_rot = splash_pulse_rotation_deg_eased(t);
            let legacy_rot = splash_pulse_rotation_deg(t);
            assert!(
                (eased_rot - legacy_rot).abs() < 1e-6,
                "rot t={t}: eased {eased_rot} vs legacy {legacy_rot}"
            );
            let eased_bob = splash_pulse_bob_px_eased(t);
            let legacy_bob = splash_pulse_bob_px(t);
            assert!(
                (eased_bob - legacy_bob).abs() < 1e-6,
                "bob t={t}: eased {eased_bob} vs legacy {legacy_bob}"
            );
        }

        // Anchors: crest tint, upright tilt -11.5, +2 px float; trough base
        // tint, flatter -16.5, -2 px; crossings at midpoint/rest.
        let crest_tint_got = splash_pulse_tint_eased(crest_t);
        for ch in 0..3 {
            assert!(
                (crest_tint_got[ch] - crest_tint[ch]).abs() < 1e-5,
                "crest tint ch {ch}: {} vs {}",
                crest_tint_got[ch],
                crest_tint[ch]
            );
        }
        let trough_tint_got = splash_pulse_tint_eased(trough_t);
        for ch in 0..3 {
            assert!(
                (trough_tint_got[ch] - base_tint[ch]).abs() < 1e-5,
                "trough tint ch {ch}: {} vs {}",
                trough_tint_got[ch],
                base_tint[ch]
            );
        }
        assert!((splash_pulse_rotation_deg_eased(crest_t) - -11.5).abs() < 1e-5);
        assert!((splash_pulse_rotation_deg_eased(trough_t) - -16.5).abs() < 1e-5);
        assert!((splash_pulse_rotation_deg_eased(0.0) - rot_base).abs() < 1e-5);
        assert!((splash_pulse_rotation_deg_eased(crossing_t) - rot_base).abs() < 1e-5);
        assert!((splash_pulse_bob_px_eased(crest_t) - bob_amp).abs() < 1e-5);
        assert!((splash_pulse_bob_px_eased(trough_t) - (-bob_amp)).abs() < 1e-5);
        assert!(splash_pulse_bob_px_eased(0.0).abs() < 1e-6);
        assert!(splash_pulse_bob_px_eased(crossing_t).abs() < 1e-5);

        // Smoothstep shoulders: upper eased tint/rot/bob >= legacy; lower <=.
        let upper_t = std::f32::consts::FRAC_PI_4 / rate;
        let upper_tint = splash_pulse_tint_eased(upper_t);
        let upper_tint_legacy = splash_pulse_tint(upper_t);
        for ch in 0..3 {
            assert!(
                upper_tint[ch] >= upper_tint_legacy[ch] - 1e-6,
                "upper tint ch {ch}: {} < legacy {}",
                upper_tint[ch],
                upper_tint_legacy[ch]
            );
        }
        assert!(
            splash_pulse_rotation_deg_eased(upper_t) > splash_pulse_rotation_deg(upper_t),
            "upper rotation not eased above legacy"
        );
        assert!(
            splash_pulse_bob_px_eased(upper_t) > splash_pulse_bob_px(upper_t),
            "upper bob not eased above legacy"
        );
        let lower_t = -std::f32::consts::FRAC_PI_4 / rate;
        let lower_tint = splash_pulse_tint_eased(lower_t);
        let lower_tint_legacy = splash_pulse_tint(lower_t);
        for ch in 0..3 {
            assert!(
                lower_tint[ch] <= lower_tint_legacy[ch] + 1e-6,
                "lower tint ch {ch}: {} > legacy {}",
                lower_tint[ch],
                lower_tint_legacy[ch]
            );
        }
        assert!(
            splash_pulse_rotation_deg_eased(lower_t) < splash_pulse_rotation_deg(lower_t),
            "lower rotation not eased below legacy"
        );
        assert!(
            splash_pulse_bob_px_eased(lower_t) < splash_pulse_bob_px(lower_t),
            "lower bob not eased below legacy"
        );

        // Non-finite time falls back to exact base tint / base tilt / zero bob.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let tint = splash_pulse_tint_eased(bad);
            for ch in 0..3 {
                assert_eq!(tint[ch], base_tint[ch], "tint fallback t={bad} ch {ch}");
            }
            assert_eq!(
                splash_pulse_rotation_deg_eased(bad),
                rot_base,
                "rot fallback t={bad}"
            );
            assert_eq!(splash_pulse_bob_px_eased(bad), 0.0, "bob fallback t={bad}");
        }

        // Sweep: finite, bounded, deterministic.
        let rot_lo = rot_base - rot_amp - 1e-4;
        let rot_hi = rot_base + rot_amp + 1e-4;
        for i in 0..=100 {
            let t = i as f32;
            let tint = splash_pulse_tint_eased(t);
            let tint_again = splash_pulse_tint_eased(t);
            for ch in 0..3 {
                let lo = base_tint[ch].min(crest_tint[ch]) - 1e-5;
                let hi = base_tint[ch].max(crest_tint[ch]) + 1e-5;
                assert!(tint[ch].is_finite(), "non-finite tint at t={t} ch {ch}");
                assert!(
                    (lo..=hi).contains(&tint[ch]),
                    "tint out of bounds t={t} ch {ch}: {}",
                    tint[ch]
                );
                assert_eq!(tint[ch].to_bits(), tint_again[ch].to_bits());
            }
            let rot = splash_pulse_rotation_deg_eased(t);
            let rot_again = splash_pulse_rotation_deg_eased(t);
            assert!(rot.is_finite(), "non-finite rot at t={t}");
            assert!(
                (rot_lo..=rot_hi).contains(&rot),
                "rot out of bounds t={t}: {rot}"
            );
            assert_eq!(rot.to_bits(), rot_again.to_bits());
            let bob = splash_pulse_bob_px_eased(t);
            let bob_again = splash_pulse_bob_px_eased(t);
            assert!(bob.is_finite(), "non-finite bob at t={t}");
            assert!(
                (-bob_amp - 1e-5..=bob_amp + 1e-5).contains(&bob),
                "bob out of bounds t={t}: {bob}"
            );
            assert_eq!(bob.to_bits(), bob_again.to_bits());
        }

        // Wordmark/footer/backdrop helpers remain untouched and sane.
        assert!(wordmark_tint(0.0).iter().all(|c| c.is_finite()));
        assert!(wordmark_breath_scale(0.0).is_finite());
        assert!(footer_hint_tint(0.0).iter().all(|c| c.is_finite()));
        assert!(menu_backdrop_alpha(0.0).is_finite());
    }

    #[test]
    fn splash_pulse_eased_runtime_consistency_and_in_phase_crests() {
        let rate = SPLASH_PULSE_RAD_PER_S;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let amp = SPLASH_PULSE_AMP;
        let rot_base = SPLASH_BASE_ROT_DEG;
        let rot_amp = SPLASH_ROT_AMP_DEG;
        let bob_amp = SPLASH_BOB_AMP_PX;

        // Crest: largest scale, most upright tilt, highest float, crest tint.
        assert!((splash_pulse_scale_eased(crest_t) - (1.0 + amp)).abs() < 1e-5);
        assert!((splash_pulse_rotation_deg_eased(crest_t) - (rot_base + rot_amp)).abs() < 1e-5);
        assert!((splash_pulse_bob_px_eased(crest_t) - bob_amp).abs() < 1e-5);
        let crest_tint = splash_pulse_tint_eased(crest_t);
        for ch in 0..3 {
            assert!((crest_tint[ch] - SPLASH_TINT_CREST_RGB[ch]).abs() < 1e-5);
        }

        // Trough: smallest scale, flattest tilt, lowest float, base tint.
        assert!((splash_pulse_scale_eased(trough_t) - (1.0 - amp)).abs() < 1e-5);
        assert!((splash_pulse_rotation_deg_eased(trough_t) - (rot_base - rot_amp)).abs() < 1e-5);
        assert!((splash_pulse_bob_px_eased(trough_t) - (-bob_amp)).abs() < 1e-5);
        let trough_tint = splash_pulse_tint_eased(trough_t);
        for ch in 0..3 {
            assert!((trough_tint[ch] - SPLASH_TINT_BASE_RGB[ch]).abs() < 1e-5);
        }

        // Legacy helpers still return their legacy crest/trough values.
        assert!((splash_pulse_scale(crest_t) - (1.0 + amp)).abs() < 1e-4);
        assert!((splash_pulse_scale(trough_t) - (1.0 - amp)).abs() < 1e-4);
        assert!((splash_pulse_rotation_deg(crest_t) - -11.5).abs() < 1e-4);
        assert!((splash_pulse_rotation_deg(trough_t) - -16.5).abs() < 1e-4);
        assert!((splash_pulse_bob_px(crest_t) - bob_amp).abs() < 1e-4);
        assert!((splash_pulse_bob_px(trough_t) - (-bob_amp)).abs() < 1e-4);

        // Sweep: all four eased channels rise and fall in phase around the
        // shared midpoint, and stay deterministic.
        let half_rot = rot_base;
        let mid_tint = [
            (SPLASH_TINT_BASE_RGB[0] + SPLASH_TINT_CREST_RGB[0]) * 0.5,
            (SPLASH_TINT_BASE_RGB[1] + SPLASH_TINT_CREST_RGB[1]) * 0.5,
            (SPLASH_TINT_BASE_RGB[2] + SPLASH_TINT_CREST_RGB[2]) * 0.5,
        ];
        for i in 0..=100 {
            let t = i as f32;
            let weight = splash_breath_weight_eased(t);
            let scale = splash_pulse_scale_eased(t);
            let rot = splash_pulse_rotation_deg_eased(t);
            let bob = splash_pulse_bob_px_eased(t);
            let tint = splash_pulse_tint_eased(t);

            // Determinism across all four channels.
            assert_eq!(scale.to_bits(), splash_pulse_scale_eased(t).to_bits());
            assert_eq!(rot.to_bits(), splash_pulse_rotation_deg_eased(t).to_bits());
            assert_eq!(bob.to_bits(), splash_pulse_bob_px_eased(t).to_bits());
            assert_eq!(
                tint.map(f32::to_bits),
                splash_pulse_tint_eased(t).map(f32::to_bits)
            );

            // Phase sync via the shared eased weight.
            if weight > 0.5 + 1e-4 {
                assert!(scale > 1.0, "rising t={t}: scale {scale}");
                assert!(rot > half_rot, "rising t={t}: rot {rot}");
                assert!(bob > 0.0, "rising t={t}: bob {bob}");
                assert!(tint[2] > mid_tint[2], "rising t={t}: blue {}", tint[2]);
            } else if weight < 0.5 - 1e-4 {
                assert!(scale < 1.0, "falling t={t}: scale {scale}");
                assert!(rot < half_rot, "falling t={t}: rot {rot}");
                assert!(bob < 0.0, "falling t={t}: bob {bob}");
                assert!(tint[2] < mid_tint[2], "falling t={t}: blue {}", tint[2]);
            }
        }
    }

    #[test]
    fn wordmark_tint_breathes_between_base_and_crest() {
        let base = WORDMARK_TINT_BASE_RGB;
        let crest = WORDMARK_TINT_CREST_RGB;
        let rate = WORDMARK_BREATH_RAD_PER_S;

        // Palette anchors: silver-white trough, pure white crest, calm rate.
        let want_base = [0.90_f32, 0.90, 0.92];
        let want_crest = [1.0_f32, 1.0, 1.0];
        for ch in 0..3 {
            assert!(
                (base[ch] - want_base[ch]).abs() < 1e-6,
                "base ch {ch}: {} vs {}",
                base[ch],
                want_base[ch]
            );
            assert!(
                (crest[ch] - want_crest[ch]).abs() < 1e-6,
                "crest ch {ch}: {} vs {}",
                crest[ch],
                want_crest[ch]
            );
            assert!(base[ch].is_finite() && (0.0..=1.0).contains(&base[ch]));
            assert!(crest[ch].is_finite() && (0.0..=1.0).contains(&crest[ch]));
            assert!(
                crest[ch] >= base[ch],
                "crest ch {ch} {} below base {}",
                crest[ch],
                base[ch]
            );
        }
        assert!((rate - 1.4).abs() < 1e-6, "rate {rate}");

        // Non-finite time falls back to the exact base tint (no NaN).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = wordmark_tint(bad);
            let color = wordmark_color(bad).to_srgba();
            for ch in 0..3 {
                assert!(
                    (got[ch] - base[ch]).abs() < 1e-6,
                    "non-finite t={bad} ch {ch}: {} vs {}",
                    got[ch],
                    base[ch]
                );
            }
            assert!((color.red - base[0]).abs() < 1e-6, "t={bad} red");
            assert!((color.green - base[1]).abs() < 1e-6, "t={bad} green");
            assert!((color.blue - base[2]).abs() < 1e-6, "t={bad} blue");
            assert!((color.alpha - 1.0).abs() < 1e-6, "t={bad} alpha");
        }

        // Per-channel comparison helper.
        let assert_near = |got: [f32; 3], want: [f32; 3], tol: f32, what: &str| {
            for ch in 0..3 {
                assert!(
                    (got[ch] - want[ch]).abs() < tol,
                    "{what} ch {ch}: {} vs {}",
                    got[ch],
                    want[ch]
                );
            }
        };

        // t = 0 (sin 0 = 0) sits at the midpoint (0.95, 0.95, 0.96).
        assert_near(wordmark_tint(0.0), [0.95, 0.95, 0.96], 1e-5, "t=0 midpoint");

        // Crest and trough times of the sine breath.
        let crest_t = std::f32::consts::TAU / (4.0 * rate);
        let trough_t = 3.0 * std::f32::consts::TAU / (4.0 * rate);
        assert_near(wordmark_tint(crest_t), crest, 1e-5, "crest tint");
        assert_near(wordmark_tint(trough_t), base, 1e-5, "trough tint");

        // Sweep over one full period: finite, bounded, deterministic.
        let period = std::f32::consts::TAU / rate;
        for i in 0..100 {
            let t = i as f32 * period / 100.0;
            let got = wordmark_tint(t);
            let again = wordmark_tint(t);
            for ch in 0..3 {
                let lo = base[ch].min(crest[ch]) - 1e-5;
                let hi = base[ch].max(crest[ch]) + 1e-5;
                assert!(got[ch].is_finite(), "non-finite at t={t} ch {ch}");
                assert!(
                    (lo..=hi).contains(&got[ch]),
                    "out of bounds at t={t} ch {ch}: {}",
                    got[ch]
                );
                assert_eq!(got[ch].to_bits(), again[ch].to_bits());
            }
        }

        // wordmark_color matches wordmark_tint channel-for-channel, opaque.
        for t in [0.0_f32, 0.31, 1.2, crest_t] {
            let tint = wordmark_tint(t);
            let color = wordmark_color(t).to_srgba();
            assert!((color.red - tint[0]).abs() < 1e-6, "t={t} red");
            assert!((color.green - tint[1]).abs() < 1e-6, "t={t} green");
            assert!((color.blue - tint[2]).abs() < 1e-6, "t={t} blue");
            assert!((color.alpha - 1.0).abs() < 1e-6, "t={t} alpha");
        }
    }

    #[test]
    fn wordmark_tint_slower_than_splash_pulse() {
        let rate = WORDMARK_BREATH_RAD_PER_S;
        let splash_rate = SPLASH_PULSE_RAD_PER_S;
        assert!(
            rate < splash_rate,
            "rate {rate} not slower than {splash_rate}"
        );

        // Period ~4.49 s at 1.4 rad/s, much longer than the splash's ~1.05 s.
        let period = std::f32::consts::TAU / rate;
        let want_period = std::f32::consts::TAU / 1.4;
        assert!(
            (period - want_period).abs() < 1e-5,
            "period {period} vs {want_period}"
        );
        assert!(period > 4.487 && period < 4.489, "period {period}");
        let splash_period = std::f32::consts::TAU / splash_rate;
        assert!(
            period > splash_period,
            "wordmark period {period} not longer than splash period {splash_period}"
        );

        // Periodic with TAU / rate.
        let a = wordmark_tint(0.31);
        let b = wordmark_tint(0.31 + period);
        for ch in 0..3 {
            assert!(
                (a[ch] - b[ch]).abs() < 1e-4,
                "period ch {ch}: {} vs {}",
                a[ch],
                b[ch]
            );
        }

        // Wordmark crest is tuned independently of the splash wobble.
        let crest = WORDMARK_TINT_CREST_RGB;
        let crest_t = std::f32::consts::TAU / (4.0 * rate);
        let got = wordmark_tint(crest_t);
        for ch in 0..3 {
            assert!(
                (got[ch] - crest[ch]).abs() < 1e-5,
                "crest ch {ch}: {} vs {}",
                got[ch],
                crest[ch]
            );
        }

        // Deterministic: repeated calls agree bit-for-bit.
        for t in [0.0_f32, 0.31, 1.2, crest_t] {
            assert_eq!(
                wordmark_tint(t).map(f32::to_bits),
                wordmark_tint(t).map(f32::to_bits),
                "tint not deterministic at t={t}"
            );
            assert_eq!(
                wordmark_color(t).to_srgba(),
                wordmark_color(t).to_srgba(),
                "color not deterministic at t={t}"
            );
        }
    }

    #[test]
    fn wordmark_breath_scale_breathes_bounded_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let amp = WORDMARK_BREATH_SCALE_AMP;
        let rate = WORDMARK_BREATH_RAD_PER_S;
        assert!((amp - 0.025).abs() < 1e-6, "amp {amp}");
        assert!((rate - 1.4).abs() < 1e-6, "rate {rate}");
        assert!(amp > 0.0 && amp < 0.2, "amp {amp}");
        assert!(rate > 0.0, "rate {rate}");

        // Non-finite time falls back to the exact resting scale 1.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = wordmark_breath_scale(bad);
            assert_eq!(got, 1.0, "non-finite t={bad}: {got}");
        }

        // t = 0 sits at the midpoint.
        assert!(
            (wordmark_breath_scale(0.0) - 1.0).abs() < 1e-6,
            "t=0: {}",
            wordmark_breath_scale(0.0)
        );

        // Crest and trough of the sine breath.
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let crest_scale = wordmark_breath_scale(crest_t);
        let trough_scale = wordmark_breath_scale(trough_t);
        assert!(
            (crest_scale - (1.0 + amp)).abs() < 1e-5,
            "crest scale {crest_scale}"
        );
        assert!(
            (crest_scale - 1.025).abs() < 1e-5,
            "crest scale {crest_scale}"
        );
        assert!(
            (trough_scale - (1.0 - amp)).abs() < 1e-5,
            "trough scale {trough_scale}"
        );
        assert!(
            (trough_scale - 0.975).abs() < 1e-5,
            "trough scale {trough_scale}"
        );

        // Sync with the tint breath: crest pure white at largest scale,
        // trough base silver-white at smallest scale.
        let crest_tint = wordmark_tint(crest_t);
        let base_tint = wordmark_tint(trough_t);
        for ch in 0..3 {
            assert!(
                (crest_tint[ch] - WORDMARK_TINT_CREST_RGB[ch]).abs() < 1e-5,
                "crest tint ch {ch}: {}",
                crest_tint[ch]
            );
            assert!(
                (base_tint[ch] - WORDMARK_TINT_BASE_RGB[ch]).abs() < 1e-5,
                "trough tint ch {ch}: {}",
                base_tint[ch]
            );
        }
        assert!((crest_scale - (1.0 + amp)).abs() < 1e-5);
        assert!((trough_scale - (1.0 - amp)).abs() < 1e-5);

        // Sweep over one full period: finite, positive, bounded, deterministic.
        let period = TAU / rate;
        let lo = 1.0 - amp - 1e-5;
        let hi = 1.0 + amp + 1e-5;
        for i in 0..120 {
            let t = period * i as f32 / 119.0;
            let got = wordmark_breath_scale(t);
            let again = wordmark_breath_scale(t);
            assert!(got.is_finite(), "non-finite at t={t}: {got}");
            assert!(got > 0.9, "not positive at t={t}: {got}");
            assert!(
                (lo..=hi).contains(&got),
                "out of bounds at t={t}: {got} not in {lo}..={hi}"
            );
            assert_eq!(got.to_bits(), again.to_bits(), "not deterministic at t={t}");
        }
    }

    #[test]
    fn wordmark_breath_scale_is_periodic_and_centered() {
        use std::f32::consts::TAU;
        let rate = WORDMARK_BREATH_RAD_PER_S;
        let amp = WORDMARK_BREATH_SCALE_AMP;
        let period = TAU / rate;

        // Periodic with TAU / rate and bit-deterministic.
        for t in [0.0_f32, 0.31, 1.0, 2.7] {
            let a = wordmark_breath_scale(t);
            let b = wordmark_breath_scale(t + period);
            assert!((a - b).abs() < 1e-4, "period t={t}: {a} vs {b}");
            assert_eq!(
                wordmark_breath_scale(t).to_bits(),
                wordmark_breath_scale(t).to_bits(),
                "not deterministic at t={t}"
            );
        }

        // Two-period sweep: centered around 1.0, finite positive, deterministic.
        let mut max = f32::MIN;
        let mut min = f32::MAX;
        for i in 0..100 {
            let t = (2.0 * TAU / rate) * i as f32 / 99.0;
            let got = wordmark_breath_scale(t);
            let again = wordmark_breath_scale(t);
            assert!(got.is_finite() && got > 0.0, "bad value at t={t}: {got}");
            assert!(
                (got - 1.0).abs() <= amp + 1e-5,
                "off-center at t={t}: {got}"
            );
            assert_eq!(got.to_bits(), again.to_bits(), "not deterministic at t={t}");
            max = max.max(got);
            min = min.min(got);
        }

        // Midpoint checks where sin = 0.
        for t in [0.0_f32, TAU / rate] {
            let got = wordmark_breath_scale(t);
            assert!((got - 1.0).abs() < 1e-5, "midpoint t={t}: {got}");
        }

        // The sweep actually reaches near the crest and trough.
        assert!(max >= 1.0 + amp - 1e-3, "max {max}");
        assert!(min <= 1.0 - amp + 1e-3, "min {min}");
    }

    #[test]
    fn footer_hint_tint_breathes_between_base_and_crest() {
        let base = FOOTER_HINT_TINT_BASE_RGB;
        let crest = FOOTER_HINT_TINT_CREST_RGB;
        let rate = FOOTER_HINT_BREATH_RAD_PER_S;

        // Palette anchors: muted grey trough, brighter cool grey crest.
        let want_base = [0.65_f32, 0.65, 0.68];
        let want_crest = [0.82_f32, 0.84, 0.90];
        for ch in 0..3 {
            assert!(
                (base[ch] - want_base[ch]).abs() < 1e-6,
                "base ch {ch}: {} vs {}",
                base[ch],
                want_base[ch]
            );
            assert!(
                (crest[ch] - want_crest[ch]).abs() < 1e-6,
                "crest ch {ch}: {} vs {}",
                crest[ch],
                want_crest[ch]
            );
            assert!(base[ch].is_finite() && (0.0..=1.0).contains(&base[ch]));
            assert!(crest[ch].is_finite() && (0.0..=1.0).contains(&crest[ch]));
            assert!(
                crest[ch] >= base[ch],
                "crest ch {ch} {} below base {}",
                crest[ch],
                base[ch]
            );
        }
        assert!((rate - 1.75).abs() < 1e-6, "rate {rate}");

        // Non-finite time falls back to the exact base tint (no NaN).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = footer_hint_tint(bad);
            let color = footer_hint_color(bad).to_srgba();
            for ch in 0..3 {
                assert!(
                    (got[ch] - base[ch]).abs() < 1e-6,
                    "non-finite t={bad} ch {ch}: {} vs {}",
                    got[ch],
                    base[ch]
                );
            }
            assert!((color.red - base[0]).abs() < 1e-6, "t={bad} red");
            assert!((color.green - base[1]).abs() < 1e-6, "t={bad} green");
            assert!((color.blue - base[2]).abs() < 1e-6, "t={bad} blue");
            assert!((color.alpha - 1.0).abs() < 1e-6, "t={bad} alpha");
        }

        // Per-channel comparison helper.
        let assert_near = |got: [f32; 3], want: [f32; 3], tol: f32, what: &str| {
            for ch in 0..3 {
                assert!(
                    (got[ch] - want[ch]).abs() < tol,
                    "{what} ch {ch}: {} vs {}",
                    got[ch],
                    want[ch]
                );
            }
        };

        // t = 0 (sin 0 = 0) sits at the midpoint (0.735, 0.745, 0.79).
        assert_near(
            footer_hint_tint(0.0),
            [0.735, 0.745, 0.79],
            1e-5,
            "t=0 midpoint",
        );

        // Crest and trough times of the sine breath.
        let crest_t = std::f32::consts::TAU / (4.0 * rate);
        let trough_t = 3.0 * std::f32::consts::TAU / (4.0 * rate);
        assert_near(footer_hint_tint(crest_t), crest, 1e-5, "crest tint");
        assert_near(footer_hint_tint(trough_t), base, 1e-5, "trough tint");

        // Sweep over one full period: finite, bounded, deterministic.
        let period = std::f32::consts::TAU / rate;
        for i in 0..100 {
            let t = i as f32 * period / 100.0;
            let got = footer_hint_tint(t);
            let again = footer_hint_tint(t);
            for ch in 0..3 {
                let lo = base[ch].min(crest[ch]) - 1e-5;
                let hi = base[ch].max(crest[ch]) + 1e-5;
                assert!(got[ch].is_finite(), "non-finite at t={t} ch {ch}");
                assert!(
                    (lo..=hi).contains(&got[ch]),
                    "out of bounds at t={t} ch {ch}: {}",
                    got[ch]
                );
                assert_eq!(got[ch].to_bits(), again[ch].to_bits());
            }
        }

        // footer_hint_color matches footer_hint_tint channel-for-channel, opaque.
        for t in [0.0_f32, 0.31, 1.2, crest_t] {
            let tint = footer_hint_tint(t);
            let color = footer_hint_color(t).to_srgba();
            assert!((color.red - tint[0]).abs() < 1e-6, "t={t} red");
            assert!((color.green - tint[1]).abs() < 1e-6, "t={t} green");
            assert!((color.blue - tint[2]).abs() < 1e-6, "t={t} blue");
            assert!((color.alpha - 1.0).abs() < 1e-6, "t={t} alpha");
        }
    }

    #[test]
    fn footer_hint_tint_distinct_tempo_from_wordmark() {
        let rate = FOOTER_HINT_BREATH_RAD_PER_S;
        let word = WORDMARK_BREATH_RAD_PER_S;
        assert!(rate.is_finite() && rate > 0.0, "hint rate {rate}");
        assert!(word.is_finite() && word > 0.0, "wordmark rate {word}");
        assert!(
            (rate - word).abs() > 0.1,
            "footer hint rate {rate} too close to wordmark rate {word}"
        );

        // ~3.6 s period at 1.75 rad/s, faster than the wordmark's ~4.5 s.
        let period = std::f32::consts::TAU / rate;
        assert!(period > 3.58 && period < 3.60, "period {period}");
        let word_period = std::f32::consts::TAU / word;
        assert!(
            period < word_period,
            "hint period {period} not shorter than wordmark period {word_period}"
        );

        // Periodic with TAU / rate.
        let a = footer_hint_tint(0.31);
        let b = footer_hint_tint(0.31 + period);
        for ch in 0..3 {
            assert!(
                (a[ch] - b[ch]).abs() < 1e-4,
                "period ch {ch}: {} vs {}",
                a[ch],
                b[ch]
            );
        }

        // At the hint crest time the hint is at its crest while the wordmark
        // (different tempo) is not at its own crest.
        let crest = FOOTER_HINT_TINT_CREST_RGB;
        let crest_t = std::f32::consts::TAU / (4.0 * rate);
        let got = footer_hint_tint(crest_t);
        let color = footer_hint_color(crest_t).to_srgba();
        let want_rgb = [color.red, color.green, color.blue];
        for ch in 0..3 {
            assert!(
                (got[ch] - crest[ch]).abs() < 1e-5,
                "crest ch {ch}: {} vs {}",
                got[ch],
                crest[ch]
            );
            assert!(
                (want_rgb[ch] - crest[ch]).abs() < 1e-5,
                "crest color ch {ch}: {} vs {}",
                want_rgb[ch],
                crest[ch]
            );
        }
        let word_tint = wordmark_tint(crest_t);
        let word_crest = WORDMARK_TINT_CREST_RGB;
        let word_max_diff = (0..3)
            .map(|ch| (word_tint[ch] - word_crest[ch]).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            word_max_diff > 1e-3,
            "wordmark unexpectedly at its crest at hint crest time: {word_tint:?}"
        );

        // Wordmark midpoint at t = 0 untouched by the footer hint helper.
        let word_mid = wordmark_tint(0.0);
        for ch in 0..3 {
            assert!(
                (word_mid[ch] - [0.95_f32, 0.95, 0.96][ch]).abs() < 1e-5,
                "wordmark midpoint ch {ch}: {}",
                word_mid[ch]
            );
        }

        // Deterministic: repeated calls agree bit-for-bit.
        for t in [0.0_f32, 0.31, 1.2, crest_t] {
            assert_eq!(
                footer_hint_tint(t).map(f32::to_bits),
                footer_hint_tint(t).map(f32::to_bits),
                "tint not deterministic at t={t}"
            );
            assert_eq!(
                footer_hint_color(t).to_srgba(),
                footer_hint_color(t).to_srgba(),
                "color not deterministic at t={t}"
            );
        }
    }

    #[test]
    fn footer_hint_bob_px_rises_bounded_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};

        let bob_amp = FOOTER_HINT_BOB_PX;
        let rate = FOOTER_HINT_BREATH_RAD_PER_S;
        assert!((bob_amp - 1.5).abs() < 1e-6, "bob amp {bob_amp}");
        assert!((rate - 1.75).abs() < 1e-6, "rate {rate}");
        assert!(bob_amp > 0.0 && bob_amp < 5.0, "bob amp {bob_amp}");
        assert!(rate > 0.0, "rate {rate}");

        // Non-finite time falls back to exact rest (0.0 px).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                footer_hint_bob_px(bad).to_bits(),
                0.0_f32.to_bits(),
                "non-finite t={bad}"
            );
        }

        // t = 0 sits at the midpoint (0.75 px).
        let mid = footer_hint_bob_px(0.0);
        assert!(
            (mid - bob_amp * 0.5).abs() < 1e-5,
            "t=0 midpoint: {mid} vs {}",
            bob_amp * 0.5
        );

        // Crest and trough times of the sine breath.
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let crest_bob = footer_hint_bob_px(crest_t);
        let trough_bob = footer_hint_bob_px(trough_t);
        assert!(
            (crest_bob - bob_amp).abs() < 1e-5,
            "crest bob: {crest_bob} vs {bob_amp}"
        );
        assert!((trough_bob - 0.0).abs() < 1e-5, "trough bob: {trough_bob}");

        // Sweep over one full period: finite, bounded, deterministic.
        let period = TAU / rate;
        for i in 0..120 {
            let t = period * i as f32 / 119.0;
            let got = footer_hint_bob_px(t);
            let again = footer_hint_bob_px(t);
            assert!(got.is_finite(), "non-finite at t={t}: {got}");
            assert!(
                (-1e-6..=bob_amp + 1e-5).contains(&got),
                "out of bounds at t={t}: {got}"
            );
            assert_eq!(got.to_bits(), again.to_bits(), "not deterministic at t={t}");
        }

        // Synchronised with the tint breath: crest tint at peak bob, base
        // tint at rest.
        let crest = FOOTER_HINT_TINT_CREST_RGB;
        let base = FOOTER_HINT_TINT_BASE_RGB;
        let crest_tint = footer_hint_tint(crest_t);
        let trough_tint = footer_hint_tint(trough_t);
        for ch in 0..3 {
            assert!(
                (crest_tint[ch] - crest[ch]).abs() < 1e-5,
                "crest tint ch {ch}: {} vs {}",
                crest_tint[ch],
                crest[ch]
            );
            assert!(
                (trough_tint[ch] - base[ch]).abs() < 1e-5,
                "trough tint ch {ch}: {} vs {}",
                trough_tint[ch],
                base[ch]
            );
        }
        assert!(
            (crest_bob - bob_amp).abs() < 1e-5,
            "crest bob sync: {crest_bob}"
        );
        assert!(
            (trough_bob - 0.0).abs() < 1e-5,
            "trough bob sync: {trough_bob}"
        );
    }

    #[test]
    fn footer_hint_bob_px_is_periodic_and_bounded() {
        use std::f32::consts::TAU;

        let rate = FOOTER_HINT_BREATH_RAD_PER_S;
        let bob_amp = FOOTER_HINT_BOB_PX;
        let period = TAU / rate;

        // Periodic with TAU / rate, deterministic bit-for-bit.
        for t in [0.0_f32, 0.31, 1.2, 2.7] {
            let a = footer_hint_bob_px(t);
            let b = footer_hint_bob_px(t + period);
            assert!((a - b).abs() < 1e-4, "not periodic at t={t}: {a} vs {b}");
            assert_eq!(
                a.to_bits(),
                footer_hint_bob_px(t).to_bits(),
                "not deterministic at t={t}"
            );
        }

        // Sweep across two periods: finite, bounded, deterministic, and
        // actually reaching near both extremes.
        let mut max = f32::NEG_INFINITY;
        let mut min = f32::INFINITY;
        for i in 0..100 {
            let t = (2.0 * TAU / rate) * i as f32 / 99.0;
            let got = footer_hint_bob_px(t);
            let again = footer_hint_bob_px(t);
            assert!(got.is_finite(), "non-finite at t={t}: {got}");
            assert!(got >= -1e-6, "below rest at t={t}: {got}");
            assert!(got <= bob_amp + 1e-5, "above amp at t={t}: {got}");
            assert_eq!(got.to_bits(), again.to_bits(), "not deterministic at t={t}");
            max = max.max(got);
            min = min.min(got);
        }
        assert!(
            max >= bob_amp - 1e-3,
            "max {max} never reached crest {bob_amp}"
        );
        assert!(min <= 1e-3, "min {min} never reached trough");

        // Midpoint at t = 0 and one full period later.
        for t in [0.0_f32, TAU / rate] {
            let got = footer_hint_bob_px(t);
            assert!(
                (got - bob_amp * 0.5).abs() < 1e-5,
                "midpoint t={t}: {got} vs {}",
                bob_amp * 0.5
            );
        }
    }

    #[test]
    fn menu_backdrop_alpha_breathes_bounded_and_guards() {
        use std::f32::consts::{FRAC_PI_2, TAU};

        let base = MENU_BACKDROP_ALPHA_BASE;
        let amp = MENU_BACKDROP_BREATH_AMP;
        let rate = MENU_BACKDROP_BREATH_RAD_PER_S;

        assert!((base - 0.40).abs() < 1e-6, "base {base}");
        assert!((amp - 0.05).abs() < 1e-6, "amp {amp}");
        assert!((rate - 0.9).abs() < 1e-6, "rate {rate}");
        assert!(base > 0.0 && base < 1.0, "base {base}");
        assert!(amp > 0.0 && amp < base, "amp {amp} base {base}");
        assert!(rate > 0.0, "rate {rate}");

        // Non-finite time returns the base alpha exactly (no NaN).
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = menu_backdrop_alpha(bad);
            assert_eq!(got, base, "non-finite t={bad} got {got}");
        }

        // t = 0 (sin 0 = 0) sits at the base alpha.
        assert!(
            (menu_backdrop_alpha(0.0) - base).abs() < 1e-6,
            "t=0 alpha {}",
            menu_backdrop_alpha(0.0)
        );

        // Crest and trough of the sine breath.
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        assert!(
            (menu_backdrop_alpha(crest_t) - (base + amp)).abs() < 1e-5,
            "crest alpha {}",
            menu_backdrop_alpha(crest_t)
        );
        assert!(
            (menu_backdrop_alpha(trough_t) - (base - amp)).abs() < 1e-5,
            "trough alpha {}",
            menu_backdrop_alpha(trough_t)
        );

        // Sweep over one full period: finite, bounded, positive, deterministic.
        let period = TAU / rate;
        for i in 0..120 {
            let t = period * i as f32 / 119.0;
            let got = menu_backdrop_alpha(t);
            let again = menu_backdrop_alpha(t);
            assert!(got.is_finite(), "non-finite at t={t}");
            assert!(
                (base - amp - 1e-5..=base + amp + 1e-5).contains(&got),
                "out of bounds at t={t}: {got}"
            );
            assert!(got > 0.30, "too faint at t={t}: {got}");
            assert_eq!(got.to_bits(), again.to_bits(), "not deterministic t={t}");
        }
    }

    #[test]
    fn menu_backdrop_color_keeps_rgb_and_is_periodic() {
        use std::f32::consts::{FRAC_PI_2, TAU};

        let rgb = MENU_BACKDROP_RGB;
        let base = MENU_BACKDROP_ALPHA_BASE;
        let rate = MENU_BACKDROP_BREATH_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;

        for t in [0.0_f32, 0.31, 1.0, crest_t, trough_t] {
            let got = menu_backdrop_color(t).to_srgba();
            assert!((got.red - 0.03).abs() < 1e-6, "t={t} red {}", got.red);
            assert!((got.green - 0.02).abs() < 1e-6, "t={t} green {}", got.green);
            assert!((got.blue - 0.015).abs() < 1e-6, "t={t} blue {}", got.blue);
            assert!(
                (got.alpha - menu_backdrop_alpha(t)).abs() < 1e-6,
                "t={t} alpha {}",
                got.alpha
            );
        }

        // Non-finite time keeps the fixed RGB and falls back to base alpha.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = menu_backdrop_color(bad).to_srgba();
            assert!((got.red - rgb[0]).abs() < 1e-6, "t={bad} red {}", got.red);
            assert!(
                (got.green - rgb[1]).abs() < 1e-6,
                "t={bad} green {}",
                got.green
            );
            assert!(
                (got.blue - rgb[2]).abs() < 1e-6,
                "t={bad} blue {}",
                got.blue
            );
            assert!(
                (got.alpha - base).abs() < 1e-6,
                "t={bad} alpha {}",
                got.alpha
            );
        }

        // Periodic with TAU / rate.
        let a = menu_backdrop_color(0.31).to_srgba();
        let b = menu_backdrop_color(0.31 + TAU / rate).to_srgba();
        assert!(
            (a.red - b.red).abs() < 1e-4,
            "period red {} vs {}",
            a.red,
            b.red
        );
        assert!(
            (a.green - b.green).abs() < 1e-4,
            "period green {} vs {}",
            a.green,
            b.green
        );
        assert!(
            (a.blue - b.blue).abs() < 1e-4,
            "period blue {} vs {}",
            a.blue,
            b.blue
        );
        assert!(
            (a.alpha - b.alpha).abs() < 1e-4,
            "period alpha {} vs {}",
            a.alpha,
            b.alpha
        );

        // Deterministic: repeated calls agree bit-for-bit.
        for t in [0.0_f32, 0.31, 1.0, crest_t, trough_t] {
            let first = menu_backdrop_color(t).to_srgba();
            let second = menu_backdrop_color(t).to_srgba();
            assert_eq!(first.red.to_bits(), second.red.to_bits(), "t={t} red");
            assert_eq!(first.green.to_bits(), second.green.to_bits(), "t={t} green");
            assert_eq!(first.blue.to_bits(), second.blue.to_bits(), "t={t} blue");
            assert_eq!(first.alpha.to_bits(), second.alpha.to_bits(), "t={t} alpha");
        }
    }

    #[test]
    fn wordmark_breath_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let base = WORDMARK_TINT_BASE_RGB;
        let crest = WORDMARK_TINT_CREST_RGB;
        let amp = WORDMARK_BREATH_SCALE_AMP;
        let rate = WORDMARK_BREATH_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let crossing_t = PI / rate;

        // Parity with the legacy raw helpers at crest, trough and crossings.
        for t in [crest_t, trough_t, 0.0_f32, crossing_t] {
            let eased_tint = wordmark_tint_eased(t);
            let legacy_tint = wordmark_tint(t);
            let eased_color = wordmark_color_eased(t).to_srgba();
            let legacy_color = wordmark_color(t).to_srgba();
            for ch in 0..3 {
                assert!(
                    (eased_tint[ch] - legacy_tint[ch]).abs() < 1e-6,
                    "tint t={t} ch {ch}: eased {} vs legacy {}",
                    eased_tint[ch],
                    legacy_tint[ch]
                );
            }
            assert!(
                (eased_color.red - legacy_color.red).abs() < 1e-6,
                "t={t} red: eased {} vs legacy {}",
                eased_color.red,
                legacy_color.red
            );
            assert!(
                (eased_color.green - legacy_color.green).abs() < 1e-6,
                "t={t} green: eased {} vs legacy {}",
                eased_color.green,
                legacy_color.green
            );
            assert!(
                (eased_color.blue - legacy_color.blue).abs() < 1e-6,
                "t={t} blue: eased {} vs legacy {}",
                eased_color.blue,
                legacy_color.blue
            );
            let eased_scale = wordmark_breath_scale_eased(t);
            let legacy_scale = wordmark_breath_scale(t);
            assert!(
                (eased_scale - legacy_scale).abs() < 1e-6,
                "scale t={t}: eased {eased_scale} vs legacy {legacy_scale}"
            );
        }

        // Exact anchors: crest pure white at 1.025, trough base at 0.975,
        // crossings at midpoint tint and scale 1.0.
        let crest_tint = wordmark_tint_eased(crest_t);
        let trough_tint = wordmark_tint_eased(trough_t);
        for ch in 0..3 {
            assert!(
                (crest_tint[ch] - crest[ch]).abs() < 1e-5,
                "crest tint ch {ch}: {} vs {}",
                crest_tint[ch],
                crest[ch]
            );
            assert!(
                (trough_tint[ch] - base[ch]).abs() < 1e-5,
                "trough tint ch {ch}: {} vs {}",
                trough_tint[ch],
                base[ch]
            );
            assert!(
                (wordmark_tint_eased(0.0)[ch] - [0.95_f32, 0.95, 0.96][ch]).abs() < 1e-5,
                "t=0 midpoint ch {ch}: {}",
                wordmark_tint_eased(0.0)[ch]
            );
            assert!(
                (wordmark_tint_eased(crossing_t)[ch] - [0.95_f32, 0.95, 0.96][ch]).abs() < 1e-5,
                "crossing midpoint ch {ch}: {}",
                wordmark_tint_eased(crossing_t)[ch]
            );
        }
        assert!(
            (wordmark_breath_scale_eased(crest_t) - 1.025).abs() < 1e-5,
            "crest scale {}",
            wordmark_breath_scale_eased(crest_t)
        );
        assert!(
            (wordmark_breath_scale_eased(crest_t) - (1.0 + amp)).abs() < 1e-6,
            "crest scale vs amp"
        );
        assert!(
            (wordmark_breath_scale_eased(trough_t) - 0.975).abs() < 1e-5,
            "trough scale {}",
            wordmark_breath_scale_eased(trough_t)
        );
        assert!(
            (wordmark_breath_scale_eased(trough_t) - (1.0 - amp)).abs() < 1e-6,
            "trough scale vs amp"
        );
        assert!(
            (wordmark_breath_scale_eased(crossing_t) - 1.0).abs() < 1e-6,
            "crossing scale {}",
            wordmark_breath_scale_eased(crossing_t)
        );

        // Smoothstep shoulders: upper eased tint/scale >= legacy, lower <=.
        let upper_t = FRAC_PI_4 / rate;
        let upper_tint = wordmark_tint_eased(upper_t);
        let upper_tint_legacy = wordmark_tint(upper_t);
        for ch in 0..3 {
            assert!(
                upper_tint[ch] >= upper_tint_legacy[ch] - 1e-6,
                "upper tint ch {ch}: {} < legacy {}",
                upper_tint[ch],
                upper_tint_legacy[ch]
            );
        }
        assert!(
            wordmark_breath_scale_eased(upper_t) > wordmark_breath_scale(upper_t),
            "upper scale not eased above legacy"
        );
        let lower_t = -FRAC_PI_4 / rate;
        let lower_tint = wordmark_tint_eased(lower_t);
        let lower_tint_legacy = wordmark_tint(lower_t);
        for ch in 0..3 {
            assert!(
                lower_tint[ch] <= lower_tint_legacy[ch] + 1e-6,
                "lower tint ch {ch}: {} > legacy {}",
                lower_tint[ch],
                lower_tint_legacy[ch]
            );
        }
        assert!(
            wordmark_breath_scale_eased(lower_t) < wordmark_breath_scale(lower_t),
            "lower scale not eased below legacy"
        );

        // Non-finite time falls back to exact base tint, base colour and 1.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let tint = wordmark_tint_eased(bad);
            let color = wordmark_color_eased(bad).to_srgba();
            for ch in 0..3 {
                assert_eq!(tint[ch], base[ch], "tint fallback t={bad} ch {ch}");
            }
            assert_eq!(color.red, base[0], "color fallback t={bad} red");
            assert_eq!(color.green, base[1], "color fallback t={bad} green");
            assert_eq!(color.blue, base[2], "color fallback t={bad} blue");
            assert_eq!(
                wordmark_breath_scale_eased(bad),
                1.0,
                "scale fallback t={bad}"
            );
        }

        // Sweep: finite, bounded, colour matches eased tint, deterministic.
        for i in 0..=150 {
            let t = i as f32;
            let tint = wordmark_tint_eased(t);
            let tint_again = wordmark_tint_eased(t);
            let color = wordmark_color_eased(t).to_srgba();
            for ch in 0..3 {
                let lo = base[ch].min(crest[ch]) - 1e-5;
                let hi = base[ch].max(crest[ch]) + 1e-5;
                assert!(tint[ch].is_finite(), "non-finite tint at t={t} ch {ch}");
                assert!(
                    (lo..=hi).contains(&tint[ch]),
                    "tint out of bounds t={t} ch {ch}: {}",
                    tint[ch]
                );
                assert_eq!(tint[ch].to_bits(), tint_again[ch].to_bits());
            }
            let rgb = [color.red, color.green, color.blue];
            for ch in 0..3 {
                assert!(
                    (rgb[ch] - tint[ch]).abs() < 1e-5,
                    "color vs tint t={t} ch {ch}: {} vs {}",
                    rgb[ch],
                    tint[ch]
                );
            }
            assert!((color.alpha - 1.0).abs() < 1e-6, "alpha t={t}");
            let scale = wordmark_breath_scale_eased(t);
            let scale_again = wordmark_breath_scale_eased(t);
            assert!(scale.is_finite(), "non-finite scale at t={t}");
            assert!(
                (0.975 - 1e-5..=1.025 + 1e-5).contains(&scale),
                "scale out of bounds at t={t}: {scale}"
            );
            assert_eq!(scale.to_bits(), scale_again.to_bits());
        }
    }

    #[test]
    fn footer_hint_breath_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let base = FOOTER_HINT_TINT_BASE_RGB;
        let crest = FOOTER_HINT_TINT_CREST_RGB;
        let bob_amp = FOOTER_HINT_BOB_PX;
        let rate = FOOTER_HINT_BREATH_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let crossing_t = PI / rate;

        // Parity with the legacy raw helpers at crest, trough and crossings.
        for t in [crest_t, trough_t, 0.0_f32, crossing_t] {
            let eased_tint = footer_hint_tint_eased(t);
            let legacy_tint = footer_hint_tint(t);
            let eased_color = footer_hint_color_eased(t).to_srgba();
            let legacy_color = footer_hint_color(t).to_srgba();
            for ch in 0..3 {
                assert!(
                    (eased_tint[ch] - legacy_tint[ch]).abs() < 1e-6,
                    "tint t={t} ch {ch}: eased {} vs legacy {}",
                    eased_tint[ch],
                    legacy_tint[ch]
                );
            }
            assert!(
                (eased_color.red - legacy_color.red).abs() < 1e-6,
                "t={t} red: eased {} vs legacy {}",
                eased_color.red,
                legacy_color.red
            );
            assert!(
                (eased_color.green - legacy_color.green).abs() < 1e-6,
                "t={t} green: eased {} vs legacy {}",
                eased_color.green,
                legacy_color.green
            );
            assert!(
                (eased_color.blue - legacy_color.blue).abs() < 1e-6,
                "t={t} blue: eased {} vs legacy {}",
                eased_color.blue,
                legacy_color.blue
            );
            let eased_bob = footer_hint_bob_px_eased(t);
            let legacy_bob = footer_hint_bob_px(t);
            assert!(
                (eased_bob - legacy_bob).abs() < 1e-6,
                "bob t={t}: eased {eased_bob} vs legacy {legacy_bob}"
            );
        }

        // Exact anchors: crest cool grey at 1.5 px, trough muted grey at
        // 0 px, crossings at midpoint tint and 0.75 px.
        let crest_tint = footer_hint_tint_eased(crest_t);
        let trough_tint = footer_hint_tint_eased(trough_t);
        for ch in 0..3 {
            assert!(
                (crest_tint[ch] - crest[ch]).abs() < 1e-5,
                "crest tint ch {ch}: {} vs {}",
                crest_tint[ch],
                crest[ch]
            );
            assert!(
                (trough_tint[ch] - base[ch]).abs() < 1e-5,
                "trough tint ch {ch}: {} vs {}",
                trough_tint[ch],
                base[ch]
            );
            assert!(
                (footer_hint_tint_eased(0.0)[ch] - [0.735_f32, 0.745, 0.79][ch]).abs() < 1e-5,
                "t=0 midpoint ch {ch}: {}",
                footer_hint_tint_eased(0.0)[ch]
            );
            assert!(
                (footer_hint_tint_eased(crossing_t)[ch] - [0.735_f32, 0.745, 0.79][ch]).abs()
                    < 1e-5,
                "crossing midpoint ch {ch}: {}",
                footer_hint_tint_eased(crossing_t)[ch]
            );
        }
        assert!(
            (footer_hint_bob_px_eased(crest_t) - 1.5).abs() < 1e-5,
            "crest bob {}",
            footer_hint_bob_px_eased(crest_t)
        );
        assert!(
            (footer_hint_bob_px_eased(crest_t) - bob_amp).abs() < 1e-6,
            "crest bob vs amp"
        );
        assert!(
            footer_hint_bob_px_eased(trough_t).abs() < 1e-6,
            "trough bob {}",
            footer_hint_bob_px_eased(trough_t)
        );
        assert!(
            (footer_hint_bob_px_eased(crossing_t) - 0.75).abs() < 1e-6,
            "crossing bob {}",
            footer_hint_bob_px_eased(crossing_t)
        );

        // Smoothstep shoulders: upper eased tint/bob >= legacy, lower <=.
        let upper_t = FRAC_PI_4 / rate;
        let upper_tint = footer_hint_tint_eased(upper_t);
        let upper_tint_legacy = footer_hint_tint(upper_t);
        for ch in 0..3 {
            assert!(
                upper_tint[ch] >= upper_tint_legacy[ch] - 1e-6,
                "upper tint ch {ch}: {} < legacy {}",
                upper_tint[ch],
                upper_tint_legacy[ch]
            );
        }
        assert!(
            footer_hint_bob_px_eased(upper_t) > footer_hint_bob_px(upper_t),
            "upper bob not eased above legacy"
        );
        let lower_t = -FRAC_PI_4 / rate;
        let lower_tint = footer_hint_tint_eased(lower_t);
        let lower_tint_legacy = footer_hint_tint(lower_t);
        for ch in 0..3 {
            assert!(
                lower_tint[ch] <= lower_tint_legacy[ch] + 1e-6,
                "lower tint ch {ch}: {} > legacy {}",
                lower_tint[ch],
                lower_tint_legacy[ch]
            );
        }
        assert!(
            footer_hint_bob_px_eased(lower_t) < footer_hint_bob_px(lower_t),
            "lower bob not eased below legacy"
        );

        // Non-finite time falls back to exact base tint, base colour and 0.0.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let tint = footer_hint_tint_eased(bad);
            let color = footer_hint_color_eased(bad).to_srgba();
            for ch in 0..3 {
                assert_eq!(tint[ch], base[ch], "tint fallback t={bad} ch {ch}");
            }
            assert_eq!(color.red, base[0], "color fallback t={bad} red");
            assert_eq!(color.green, base[1], "color fallback t={bad} green");
            assert_eq!(color.blue, base[2], "color fallback t={bad} blue");
            assert_eq!(footer_hint_bob_px_eased(bad), 0.0, "bob fallback t={bad}");
        }

        // Sweep: finite, bounded, colour matches eased tint, deterministic.
        for i in 0..=150 {
            let t = i as f32;
            let tint = footer_hint_tint_eased(t);
            let tint_again = footer_hint_tint_eased(t);
            let color = footer_hint_color_eased(t).to_srgba();
            for ch in 0..3 {
                let lo = base[ch].min(crest[ch]) - 1e-5;
                let hi = base[ch].max(crest[ch]) + 1e-5;
                assert!(tint[ch].is_finite(), "non-finite tint at t={t} ch {ch}");
                assert!(
                    (lo..=hi).contains(&tint[ch]),
                    "tint out of bounds t={t} ch {ch}: {}",
                    tint[ch]
                );
                assert_eq!(tint[ch].to_bits(), tint_again[ch].to_bits());
            }
            let rgb = [color.red, color.green, color.blue];
            for ch in 0..3 {
                assert!(
                    (rgb[ch] - tint[ch]).abs() < 1e-5,
                    "color vs tint t={t} ch {ch}: {} vs {}",
                    rgb[ch],
                    tint[ch]
                );
            }
            assert!((color.alpha - 1.0).abs() < 1e-6, "alpha t={t}");
            let bob = footer_hint_bob_px_eased(t);
            let bob_again = footer_hint_bob_px_eased(t);
            assert!(bob.is_finite(), "non-finite bob at t={t}");
            assert!(
                (-1e-6..=bob_amp + 1e-5).contains(&bob),
                "bob out of bounds at t={t}: {bob}"
            );
            assert_eq!(bob.to_bits(), bob_again.to_bits());
        }
    }

    #[test]
    fn menu_backdrop_eased_matches_legacy_at_peaks_and_guards_non_finite() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let rgb = MENU_BACKDROP_RGB;
        let base = MENU_BACKDROP_ALPHA_BASE;
        let amp = MENU_BACKDROP_BREATH_AMP;
        let rate = MENU_BACKDROP_BREATH_RAD_PER_S;
        let crest_t = FRAC_PI_2 / rate;
        let trough_t = 3.0 * FRAC_PI_2 / rate;
        let crossing_t = PI / rate;

        // Parity with the legacy raw helpers at crest, trough and crossings.
        for t in [crest_t, trough_t, 0.0_f32, crossing_t] {
            let eased_alpha = menu_backdrop_alpha_eased(t);
            let legacy_alpha = menu_backdrop_alpha(t);
            assert!(
                (eased_alpha - legacy_alpha).abs() < 1e-6,
                "alpha t={t}: eased {eased_alpha} vs legacy {legacy_alpha}"
            );
            let eased_color = menu_backdrop_color_eased(t).to_srgba();
            let legacy_color = menu_backdrop_color(t).to_srgba();
            assert!(
                (eased_color.alpha - legacy_color.alpha).abs() < 1e-6,
                "color alpha t={t}: eased {} vs legacy {}",
                eased_color.alpha,
                legacy_color.alpha
            );
            assert!(
                (eased_color.alpha - eased_alpha).abs() < 1e-6,
                "color vs alpha t={t}: {} vs {}",
                eased_color.alpha,
                eased_alpha
            );
        }

        // Exact anchors: crest 0.45, trough 0.35, t=0/crossing 0.40.
        assert!(
            (menu_backdrop_alpha_eased(crest_t) - 0.45).abs() < 1e-5,
            "crest alpha {}",
            menu_backdrop_alpha_eased(crest_t)
        );
        assert!(
            (menu_backdrop_alpha_eased(crest_t) - (base + amp)).abs() < 1e-6,
            "crest alpha vs base+amp"
        );
        assert!(
            (menu_backdrop_alpha_eased(trough_t) - 0.35).abs() < 1e-5,
            "trough alpha {}",
            menu_backdrop_alpha_eased(trough_t)
        );
        assert!(
            (menu_backdrop_alpha_eased(trough_t) - (base - amp)).abs() < 1e-6,
            "trough alpha vs base-amp"
        );
        assert!(
            (menu_backdrop_alpha_eased(0.0) - 0.40).abs() < 1e-6,
            "t=0 alpha {}",
            menu_backdrop_alpha_eased(0.0)
        );
        assert!(
            (menu_backdrop_alpha_eased(crossing_t) - 0.40).abs() < 1e-6,
            "crossing alpha {}",
            menu_backdrop_alpha_eased(crossing_t)
        );

        // Fixed RGB channels survive the eased wrapper, alpha stays layered.
        for t in [0.0_f32, 0.31, crest_t, trough_t, crossing_t] {
            let color = menu_backdrop_color_eased(t).to_srgba();
            assert!((color.red - rgb[0]).abs() < 1e-6, "t={t} red {}", color.red);
            assert!(
                (color.green - rgb[1]).abs() < 1e-6,
                "t={t} green {}",
                color.green
            );
            assert!(
                (color.blue - rgb[2]).abs() < 1e-6,
                "t={t} blue {}",
                color.blue
            );
            assert!(
                (color.alpha - menu_backdrop_alpha_eased(t)).abs() < 1e-6,
                "t={t} alpha {} vs {}",
                color.alpha,
                menu_backdrop_alpha_eased(t)
            );
        }

        // Smoothstep shoulders: upper eased alpha above legacy and bounded,
        // lower eased alpha below legacy and bounded.
        let upper_t = FRAC_PI_4 / rate;
        let upper_eased = menu_backdrop_alpha_eased(upper_t);
        let upper_legacy = menu_backdrop_alpha(upper_t);
        assert!(
            upper_eased > upper_legacy,
            "upper shoulder t={upper_t}: eased {upper_eased} not above legacy {upper_legacy}"
        );
        assert!(
            upper_eased <= 0.45 + 1e-5,
            "upper shoulder out of bounds: {upper_eased}"
        );
        let lower_t = -FRAC_PI_4 / rate;
        let lower_eased = menu_backdrop_alpha_eased(lower_t);
        let lower_legacy = menu_backdrop_alpha(lower_t);
        assert!(
            lower_eased < lower_legacy,
            "lower shoulder t={lower_t}: eased {lower_eased} not below legacy {lower_legacy}"
        );
        assert!(
            lower_eased >= 0.35 - 1e-5,
            "lower shoulder out of bounds: {lower_eased}"
        );

        // Non-finite time falls back to exact base alpha 0.40 and base RGB.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                menu_backdrop_alpha_eased(bad),
                base,
                "alpha fallback t={bad}"
            );
            let color = menu_backdrop_color_eased(bad).to_srgba();
            assert_eq!(color.red, rgb[0], "color fallback t={bad} red");
            assert_eq!(color.green, rgb[1], "color fallback t={bad} green");
            assert_eq!(color.blue, rgb[2], "color fallback t={bad} blue");
            assert_eq!(color.alpha, base, "color fallback t={bad} alpha");
        }

        // Sweep: finite, bounded, deterministic.
        for i in 0..=200 {
            let t = i as f32;
            let got = menu_backdrop_alpha_eased(t);
            let again = menu_backdrop_alpha_eased(t);
            assert!(got.is_finite(), "non-finite alpha at t={t}");
            assert!(
                (0.35 - 1e-5..=0.45 + 1e-5).contains(&got),
                "alpha out of bounds at t={t}: {got}"
            );
            assert_eq!(got.to_bits(), again.to_bits(), "not deterministic t={t}");
        }

        // Spawn parity: the static spawn colour equals the eased colour at
        // t = 0 (both sit at base alpha 0.40).
        let spawn = menu_backdrop_color(0.0).to_srgba();
        let eased = menu_backdrop_color_eased(0.0).to_srgba();
        assert!(
            (spawn.alpha - 0.40).abs() < 1e-6,
            "spawn alpha {}",
            spawn.alpha
        );
        assert!(
            (eased.alpha - 0.40).abs() < 1e-6,
            "eased alpha {}",
            eased.alpha
        );
        assert_eq!(spawn.red.to_bits(), eased.red.to_bits(), "spawn red");
        assert_eq!(spawn.green.to_bits(), eased.green.to_bits(), "spawn green");
        assert_eq!(spawn.blue.to_bits(), eased.blue.to_bits(), "spawn blue");
        assert_eq!(spawn.alpha.to_bits(), eased.alpha.to_bits(), "spawn alpha");
    }

    #[test]
    fn splash_rerolls_only_when_entering_main() {
        let mut app = App::new();
        app.insert_resource(MenuState::default());
        app.add_systems(Update, reroll_splash_on_main_open);
        let splash = app
            .world_mut()
            .spawn((Text::new("Original"), SplashText))
            .id();
        let splash_text = |app: &App| -> String {
            app.world()
                .entity(splash)
                .get::<Text>()
                .expect("splash entity keeps its Text")
                .0
                .clone()
        };
        let seed = |app: &App| app.world().resource::<MenuState>().splash_seed;
        let set_screen = |app: &mut App, screen: MenuScreen| {
            app.world_mut().resource_mut::<MenuState>().screen = screen;
        };
        let initial_seed = seed(&app);
        assert_eq!(initial_seed, 0x9E37_79B9_7F4A_7C15);

        // Startup on Main: no transition, text and seed untouched.
        app.update();
        assert_eq!(splash_text(&app), "Original");
        assert_eq!(seed(&app), initial_seed);

        // Leaving Main -> Settings does not touch the splash or seed.
        set_screen(&mut app, MenuScreen::Settings);
        app.update();
        assert_eq!(splash_text(&app), "Original");
        assert_eq!(seed(&app), initial_seed);

        // Back -> Main rerolls from the advanced seed.
        set_screen(&mut app, MenuScreen::Main);
        app.update();
        let seed1 = seed(&app);
        assert_ne!(seed1, initial_seed);
        assert_eq!(seed1, next_splash(initial_seed).0);
        assert_eq!(splash_text(&app), pick_splash(seed1).to_string());

        // Further intra-Main frames stay put.
        app.update();
        assert_eq!(seed(&app), seed1);
        assert_eq!(splash_text(&app), pick_splash(seed1).to_string());

        // Hidden (in match) leaves the splash alone.
        set_screen(&mut app, MenuScreen::Hidden);
        app.update();
        assert_eq!(seed(&app), seed1);
        assert_eq!(splash_text(&app), pick_splash(seed1).to_string());

        // Hidden -> Main (returning from a match) rerolls again.
        set_screen(&mut app, MenuScreen::Main);
        app.update();
        let seed2 = seed(&app);
        assert_ne!(seed2, seed1);
        assert_eq!(seed2, next_splash(seed1).0);
        assert_eq!(splash_text(&app), pick_splash(seed2).to_string());

        // Intra-Main round trip Main -> Settings -> Main advances the seed.
        set_screen(&mut app, MenuScreen::Settings);
        app.update();
        assert_eq!(seed(&app), seed2);
        assert_eq!(splash_text(&app), pick_splash(seed2).to_string());
        set_screen(&mut app, MenuScreen::Main);
        app.update();
        let seed3 = seed(&app);
        assert_ne!(seed3, seed2);
        assert_eq!(seed3, next_splash(seed2).0);
        assert_eq!(splash_text(&app), pick_splash(seed3).to_string());
    }

    #[test]
    fn menu_button_scale_tracks_active_pressed_and_hover() {
        // Constants are well-formed and bracket 1.0 (read through the helper
        // so clippy's assertions_on_constants lint does not fire).
        let hover = menu_button_scale(true, true, false, false);
        let pressed = menu_button_scale(true, false, false, true);
        assert!((hover - MENU_BTN_SCALE_HOVER).abs() < 1e-6);
        assert!((pressed - MENU_BTN_SCALE_PRESSED).abs() < 1e-6);
        assert!((hover - 1.04).abs() < 1e-6);
        assert!((pressed - 0.97).abs() < 1e-6);
        assert!(hover.is_finite() && hover > 0.0);
        assert!(pressed.is_finite() && pressed > 0.0);
        assert!(pressed < 1.0 && 1.0 < hover);

        // Full 16-row truth table over (active, selected, hovered, pressed).
        for active in [false, true] {
            for selected in [false, true] {
                for hovered in [false, true] {
                    for pressed in [false, true] {
                        let got = menu_button_scale(active, selected, hovered, pressed);
                        let want = if !active {
                            1.0
                        } else if pressed {
                            MENU_BTN_SCALE_PRESSED
                        } else if selected || hovered {
                            MENU_BTN_SCALE_HOVER
                        } else {
                            1.0
                        };
                        assert!(
                            (got - want).abs() < 1e-6,
                            "active={active} selected={selected} hovered={hovered} \
                             pressed={pressed}: got {got}, want {want}"
                        );
                        // Deterministic and always finite in the safe range.
                        let again = menu_button_scale(active, selected, hovered, pressed);
                        assert_eq!(got.to_bits(), again.to_bits());
                        assert!(got.is_finite());
                        assert!((0.9..=1.1).contains(&got));
                        if !active {
                            assert_eq!(got, 1.0);
                        } else if pressed {
                            assert!((got - MENU_BTN_SCALE_PRESSED).abs() < 1e-6);
                        } else if selected || hovered {
                            assert!((got - MENU_BTN_SCALE_HOVER).abs() < 1e-6);
                        } else {
                            assert_eq!(got, 1.0);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn menu_button_pulse_scale_bounded_periodic_and_guards() {
        let amp = MENU_BTN_PULSE_AMP;
        let rate = MENU_BTN_PULSE_RAD_PER_S;
        assert!((amp - 0.02).abs() < 1e-6);
        assert!((rate - 4.0).abs() < 1e-6);
        assert!(amp.is_finite() && amp > 0.0);
        assert!(rate.is_finite() && rate > 0.0);

        let at_zero = menu_button_pulse_scale(0.0);
        assert!((at_zero - 1.0).abs() < 1e-6, "at zero {at_zero}");

        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crest = menu_button_pulse_scale(crest_t);
        assert!((crest - (1.0 + amp)).abs() < 1e-6, "crest {crest}");
        assert!((crest - 1.02).abs() < 1e-6, "crest {crest} vs 1.02");
        let trough = menu_button_pulse_scale(trough_t);
        assert!((trough - (1.0 - amp)).abs() < 1e-6, "trough {trough}");
        assert!((trough - 0.98).abs() < 1e-6, "trough {trough} vs 0.98");

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(menu_button_pulse_scale(bad), 1.0, "t={bad}");
        }

        // Sweep: finite, bounded, positive, deterministic.
        let period = std::f32::consts::TAU / rate;
        let lo = 1.0 - amp - 1e-6;
        let hi = 1.0 + amp + 1e-6;
        for i in 0..100 {
            let t = i as f32 * period / 100.0;
            let got = menu_button_pulse_scale(t);
            let again = menu_button_pulse_scale(t);
            assert!(got.is_finite(), "non-finite at t={t}");
            assert!(got > 0.0, "non-positive at t={t}: {got}");
            assert!(
                (lo..=hi).contains(&got),
                "out of bounds at t={t}: {got} not in {lo}..={hi}"
            );
            assert_eq!(got.to_bits(), again.to_bits());
        }

        // Periodic with TAU / rate.
        for t in [0.05_f32, 0.2, 0.5] {
            let a = menu_button_pulse_scale(t);
            let b = menu_button_pulse_scale(t + period);
            assert!(
                (a - b).abs() < 1e-4,
                "period t={t}: {a} vs {b} (period {period})"
            );
        }
    }

    #[test]
    fn menu_button_animated_scale_pulses_only_active_unpressed() {
        let rate = MENU_BTN_PULSE_RAD_PER_S;
        let amp = MENU_BTN_PULSE_AMP;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        for active in [false, true] {
            for selected in [false, true] {
                for hovered in [false, true] {
                    for pressed in [false, true] {
                        let base = menu_button_scale(active, selected, hovered, pressed);
                        let breathing = active && (selected || hovered) && !pressed;
                        for t in [0.0_f32, crest_t, trough_t, f32::NAN] {
                            let got =
                                menu_button_animated_scale(active, selected, hovered, pressed, t);
                            let again =
                                menu_button_animated_scale(active, selected, hovered, pressed, t);
                            assert!(got.is_finite() && got > 0.0, "bad scale {got}");
                            assert_eq!(got.to_bits(), again.to_bits(), "not deterministic");
                            if breathing {
                                let want = base * menu_button_pulse_scale(t);
                                assert!(
                                    (got - want).abs() < 1e-6,
                                    "active={active} selected={selected} hovered={hovered} \
                                     pressed={pressed} t={t}: got {got}, want {want}"
                                );
                                if t == 0.0 {
                                    assert!((got - base).abs() < 1e-6);
                                } else if t == crest_t {
                                    assert!((got - base * 1.02).abs() < 1e-6);
                                } else if t == trough_t {
                                    assert!((got - base * 0.98).abs() < 1e-6);
                                } else {
                                    assert!(
                                        (got - base).abs() < 1e-6,
                                        "non-finite t must give base {base}, got {got}"
                                    );
                                }
                            } else {
                                assert_eq!(
                                    got.to_bits(),
                                    base.to_bits(),
                                    "active={active} selected={selected} hovered={hovered} \
                                     pressed={pressed} t={t}: static scale changed"
                                );
                            }
                        }
                        // Sanity: crest/trough amplitudes really are +-amp of base.
                        if breathing {
                            let crest = menu_button_animated_scale(
                                active, selected, hovered, pressed, crest_t,
                            );
                            let trough = menu_button_animated_scale(
                                active, selected, hovered, pressed, trough_t,
                            );
                            assert!((crest - base * (1.0 + amp)).abs() < 1e-6);
                            assert!((trough - base * (1.0 - amp)).abs() < 1e-6);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn menu_button_nudge_px_nudges_only_active_hover_or_selected() {
        let nudge = MENU_BTN_HOVER_NUDGE_PX;
        assert!((nudge - 4.0).abs() < 1e-6);
        assert!(nudge > 0.0 && nudge <= 8.0);
        assert!((menu_button_nudge_px(true, true, false, false) - nudge).abs() < 1e-6);
        assert!((menu_button_nudge_px(true, false, true, false) - nudge).abs() < 1e-6);
        assert!((menu_button_nudge_px(true, true, true, false) - nudge).abs() < 1e-6);
        let mut zero_count = 0;
        for active in [false, true] {
            for selected in [false, true] {
                for hovered in [false, true] {
                    for pressed in [false, true] {
                        let want_nudge = active && (selected || hovered) && !pressed;
                        if want_nudge {
                            continue;
                        }
                        let got = menu_button_nudge_px(active, selected, hovered, pressed);
                        assert_eq!(
                            got, 0.0,
                            "active={active} selected={selected} hovered={hovered} \
                             pressed={pressed}: expected exactly 0 px"
                        );
                        zero_count += 1;
                    }
                }
            }
        }
        assert_eq!(zero_count, 13);
        for active in [false, true] {
            for selected in [false, true] {
                for hovered in [false, true] {
                    for pressed in [false, true] {
                        let got = menu_button_nudge_px(active, selected, hovered, pressed);
                        let again = menu_button_nudge_px(active, selected, hovered, pressed);
                        assert_eq!(got.to_bits(), again.to_bits(), "not deterministic");
                        assert!(got.is_finite(), "non-finite nudge {got}");
                        assert!(got >= 0.0 && got <= nudge + 1e-6, "out of range {got}");
                    }
                }
            }
        }
    }

    #[test]
    fn menu_button_nudge_px_matches_animated_scale_active_set() {
        let nudge = MENU_BTN_HOVER_NUDGE_PX;
        for active in [false, true] {
            for selected in [false, true] {
                for hovered in [false, true] {
                    for pressed in [false, true] {
                        let pred = active && (selected || hovered) && !pressed;
                        let got = menu_button_nudge_px(active, selected, hovered, pressed);
                        let scale_animated =
                            menu_button_animated_scale(active, selected, hovered, pressed, 0.37);
                        let scale_static = menu_button_scale(active, selected, hovered, pressed);
                        assert_eq!(
                            got > 0.0,
                            pred,
                            "active={active} selected={selected} hovered={hovered} \
                             pressed={pressed}: active set mismatch"
                        );
                        if pred {
                            assert!(
                                (got - nudge).abs() < 1e-6,
                                "expected nudge {nudge}, got {got}"
                            );
                        } else {
                            assert_eq!(got, 0.0, "expected exactly 0 px");
                            assert!(
                                (scale_animated - scale_static).abs() < 1e-6,
                                "inactive/rest/pressed scale pulse changed"
                            );
                        }
                        assert!(got.is_finite(), "non-finite nudge {got}");
                        assert!(got >= 0.0 && got <= nudge + 1e-6, "out of range {got}");
                    }
                }
            }
        }
    }

    fn rgba(c: Color) -> [f32; 4] {
        let s = c.to_srgba();
        [s.red, s.green, s.blue, s.alpha]
    }

    fn rgb_close(got: [f32; 4], want: [f32; 3], tol: f32) -> bool {
        (got[0] - want[0]).abs() <= tol
            && (got[1] - want[1]).abs() <= tol
            && (got[2] - want[2]).abs() <= tol
            && (got[3] - 1.0).abs() <= 1e-6
    }

    #[test]
    fn menu_button_pulse_color_breathes_and_guards() {
        let base = MENU_BTN_HOVER_RGB;
        let crest = MENU_BTN_HOVER_CREST_RGB;
        let rate = MENU_BTN_PULSE_RAD_PER_S;
        let amp = MENU_BTN_PULSE_AMP;
        let want_base = [0.52_f32, 0.57, 0.69];
        let want_crest = [0.64_f32, 0.70, 0.84];
        for ((b, c), (wb, wc)) in base
            .iter()
            .zip(crest.iter())
            .zip(want_base.iter().zip(want_crest.iter()))
        {
            assert!((*b - *wb).abs() < 1e-6, "base {b} vs {wb}");
            assert!((*c - *wc).abs() < 1e-6, "crest {c} vs {wc}");
            assert!(b.is_finite() && (0.0..=1.0).contains(b));
            assert!(c.is_finite() && (0.0..=1.0).contains(c));
            assert!(*c >= *b, "crest {c} below base {b}");
        }

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = rgba(menu_button_pulse_color(bad));
            assert!(rgb_close(got, base, 1e-6), "t={bad}: got {got:?}");
        }

        let at_zero = rgba(menu_button_pulse_color(0.0));
        let mid = [0.58_f32, 0.635, 0.765];
        assert!(rgb_close(at_zero, mid, 1e-5), "t=0: got {at_zero:?}");

        let crest_t = std::f32::consts::TAU / (4.0 * rate);
        let trough_t = 3.0 * std::f32::consts::TAU / (4.0 * rate);
        let at_crest = rgba(menu_button_pulse_color(crest_t));
        assert!(rgb_close(at_crest, crest, 1e-5), "crest: {at_crest:?}");
        let at_trough = rgba(menu_button_pulse_color(trough_t));
        assert!(rgb_close(at_trough, base, 1e-5), "trough: {at_trough:?}");

        // Fill crest is in phase with the scale crest.
        let scale_crest = menu_button_pulse_scale(crest_t);
        assert!(
            (scale_crest - (1.0 + amp)).abs() < 1e-5,
            "scale {scale_crest}"
        );

        let period = std::f32::consts::TAU / rate;
        for i in 0..100 {
            let t = i as f32 * period / 100.0;
            let got = rgba(menu_button_pulse_color(t));
            let again = rgba(menu_button_pulse_color(t));
            assert_eq!(got, again, "not deterministic at t={t}");
            for (c, v) in got.iter().enumerate() {
                assert!(v.is_finite(), "non-finite channel {c} at t={t}");
            }
            assert!((got[3] - 1.0).abs() < 1e-6, "alpha at t={t}: {got:?}");
            for (g, (lo, hi)) in got.iter().zip(base.iter().zip(crest.iter())) {
                let low = lo.min(*hi) - 1e-5;
                let high = lo.max(*hi) + 1e-5;
                assert!(*g >= low && *g <= high, "t={t}: {g} not in {low}..={high}");
            }
        }
    }

    #[test]
    fn menu_button_color_at_breathes_only_active_hover_selected() {
        let rate = MENU_BTN_PULSE_RAD_PER_S;
        let crest_t = std::f32::consts::TAU / (4.0 * rate);
        let trough_t = 3.0 * std::f32::consts::TAU / (4.0 * rate);
        let base = MENU_BTN_HOVER_RGB;
        let crest = MENU_BTN_HOVER_CREST_RGB;
        let normal = [0.44_f32, 0.44, 0.45];
        let pressed = [0.30_f32, 0.30, 0.32];

        for (t, want) in [(crest_t, crest), (trough_t, base)] {
            let pulses = rgba(menu_button_pulse_color(t));
            // Active hovered unpressed.
            let got = rgba(menu_button_color_at(true, false, true, false, t));
            assert!(rgb_close(got, want, 1e-5), "hover t={t}: {got:?}");
            assert_eq!(got, pulses, "hover t={t}");
            // Active keyboard-selected unpressed.
            let got = rgba(menu_button_color_at(true, true, false, false, t));
            assert!(rgb_close(got, want, 1e-5), "selected t={t}: {got:?}");
            assert_eq!(got, pulses, "selected t={t}");
            // Active selected AND hovered unpressed still breathes.
            let got = rgba(menu_button_color_at(true, true, true, false, t));
            assert!(rgb_close(got, want, 1e-5), "both t={t}: {got:?}");
            // Pressed wins over hover and selection.
            let got = rgba(menu_button_color_at(true, false, true, true, t));
            assert!(
                rgb_close(got, pressed, 1e-6),
                "hover+pressed t={t}: {got:?}"
            );
            let got = rgba(menu_button_color_at(true, true, false, true, t));
            assert!(rgb_close(got, pressed, 1e-6), "sel+pressed t={t}: {got:?}");
            let got = rgba(menu_button_color_at(true, true, true, true, t));
            assert!(rgb_close(got, pressed, 1e-6), "all+pressed t={t}: {got:?}");
            // Inactive and resting stay normal at both times.
            let got = rgba(menu_button_color_at(false, false, false, false, t));
            assert!(rgb_close(got, normal, 1e-6), "inactive t={t}: {got:?}");
            let got = rgba(menu_button_color_at(true, false, false, false, t));
            assert!(rgb_close(got, normal, 1e-6), "resting t={t}: {got:?}");
        }

        // Non-finite time on an active hovered unpressed button gives base.
        let got = rgba(menu_button_color_at(true, false, true, false, f32::NAN));
        assert!(rgb_close(got, base, 1e-6), "nan hover: {got:?}");

        // Deterministic across the full truth table.
        for active in [false, true] {
            for selected in [false, true] {
                for hovered in [false, true] {
                    for pressed in [false, true] {
                        let a = rgba(menu_button_color_at(
                            active, selected, hovered, pressed, crest_t,
                        ));
                        let b = rgba(menu_button_color_at(
                            active, selected, hovered, pressed, crest_t,
                        ));
                        assert_eq!(a, b, "not deterministic");
                        assert!((a[3] - 1.0).abs() < 1e-6, "alpha {a:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn menu_button_label_pulse_color_warms_and_guards() {
        let crest = MENU_BTN_LABEL_CREST_RGB;
        let want_crest = [1.0_f32, 0.93, 0.76];
        for (c, w) in crest.iter().zip(want_crest.iter()) {
            assert!((*c - *w).abs() < 1e-6, "crest {c} vs {w}");
            assert!(c.is_finite() && (0.0..=1.0).contains(c));
        }
        let rate = MENU_BTN_PULSE_RAD_PER_S;
        assert!((rate - 4.0).abs() < 1e-6, "rate {rate}");

        let white = Color::WHITE;
        let white_rgb = [1.0_f32, 1.0, 1.0];
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = rgba(menu_button_label_pulse_color(white, bad));
            assert!(
                rgb_close(got, white_rgb, 1e-6),
                "white t={bad}: got {got:?}"
            );
        }
        let cooler = Color::srgb(0.8, 0.9, 1.0);
        let cooler_rgb = [0.8_f32, 0.9, 1.0];
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = rgba(menu_button_label_pulse_color(cooler, bad));
            assert!(
                rgb_close(got, cooler_rgb, 1e-6),
                "cooler t={bad}: got {got:?}"
            );
        }

        let at_zero = rgba(menu_button_label_pulse_color(white, 0.0));
        let mid = [1.0_f32, 0.965, 0.88];
        assert!(rgb_close(at_zero, mid, 1e-5), "t=0: got {at_zero:?}");

        let crest_t = std::f32::consts::TAU / (4.0 * rate);
        let trough_t = 3.0 * std::f32::consts::TAU / (4.0 * rate);
        let at_crest = rgba(menu_button_label_pulse_color(white, crest_t));
        assert!(
            rgb_close(at_crest, crest, 1e-5),
            "white crest: {at_crest:?}"
        );
        let cooler_crest = rgba(menu_button_label_pulse_color(cooler, crest_t));
        assert!(
            rgb_close(cooler_crest, crest, 1e-5),
            "cooler crest: {cooler_crest:?}"
        );
        let at_trough = rgba(menu_button_label_pulse_color(white, trough_t));
        assert!(
            rgb_close(at_trough, white_rgb, 1e-5),
            "white trough: {at_trough:?}"
        );
        let cooler_trough = rgba(menu_button_label_pulse_color(cooler, trough_t));
        assert!(
            rgb_close(cooler_trough, cooler_rgb, 1e-5),
            "cooler trough: {cooler_trough:?}"
        );

        // Alpha is preserved through the pulse.
        let translucent = Color::srgba(1.0, 1.0, 1.0, 0.7);
        let faded_crest = rgba(menu_button_label_pulse_color(translucent, crest_t));
        assert!(
            (faded_crest[3] - 0.7).abs() < 1e-6,
            "alpha: {faded_crest:?}"
        );
        for c in 0..3 {
            assert!(
                (faded_crest[c] - crest[c]).abs() < 1e-5,
                "faded channel {c}: {faded_crest:?}"
            );
        }

        let period = std::f32::consts::TAU / rate;
        for i in 0..100 {
            let t = i as f32 * period / 100.0;
            let got = rgba(menu_button_label_pulse_color(white, t));
            let again = rgba(menu_button_label_pulse_color(white, t));
            assert_eq!(got, again, "not deterministic at t={t}");
            for (c, v) in got.iter().enumerate() {
                assert!(v.is_finite(), "non-finite channel {c} at t={t}");
                if c < 3 {
                    let lo = white_rgb[c].min(crest[c]) - 1e-5;
                    let hi = white_rgb[c].max(crest[c]) + 1e-5;
                    assert!(*v >= lo && *v <= hi, "t={t}: {v} not in {lo}..={hi}");
                }
            }
            assert!((got[3] - 1.0).abs() < 1e-6, "alpha at t={t}: {got:?}");
        }
    }

    #[test]
    fn menu_button_label_color_at_pulses_only_hovered_selected() {
        let rate = MENU_BTN_PULSE_RAD_PER_S;
        let tc = std::f32::consts::TAU / (4.0 * rate);
        let tt = 3.0 * tc;
        let base = Color::WHITE;
        let base_rgb = [1.0_f32, 1.0, 1.0];
        let crest = MENU_BTN_LABEL_CREST_RGB;

        for (t, want) in [(tc, crest), (tt, base_rgb)] {
            let pulses = rgba(menu_button_label_pulse_color(base, t));
            for (selected, hovered) in [(false, true), (true, false), (true, true)] {
                let got = rgba(menu_button_label_color_at(
                    base, true, selected, hovered, false, t,
                ));
                assert!(
                    rgb_close(got, want, 1e-6),
                    "active sel={selected} hov={hovered} t={t}: {got:?}"
                );
                assert_eq!(got, pulses, "sel={selected} hov={hovered} t={t}");
            }
            for (selected, hovered) in [(false, true), (true, false)] {
                let got = rgba(menu_button_label_color_at(
                    base, true, selected, hovered, true, t,
                ));
                assert!(
                    rgb_close(got, base_rgb, 1e-6),
                    "pressed sel={selected} hov={hovered} t={t}: {got:?}"
                );
            }
            let got = rgba(menu_button_label_color_at(
                base, false, false, false, false, t,
            ));
            assert!(rgb_close(got, base_rgb, 1e-6), "inactive t={t}: {got:?}");
            let got = rgba(menu_button_label_color_at(
                base, false, true, true, false, t,
            ));
            assert!(
                rgb_close(got, base_rgb, 1e-6),
                "inactive sel+hov t={t}: {got:?}"
            );
            let got = rgba(menu_button_label_color_at(
                base, true, false, false, false, t,
            ));
            assert!(rgb_close(got, base_rgb, 1e-6), "resting t={t}: {got:?}");
        }

        let nan = rgba(menu_button_label_color_at(
            base,
            true,
            false,
            true,
            false,
            f32::NAN,
        ));
        assert!(rgb_close(nan, base_rgb, 1e-6), "nan hover: {nan:?}");

        let cooler = Color::srgb(0.8, 0.9, 1.0);
        let cooler_crest = rgba(menu_button_label_color_at(
            cooler, true, false, true, false, tc,
        ));
        assert!(
            rgb_close(cooler_crest, crest, 1e-5),
            "cooler crest: {cooler_crest:?}"
        );

        for active in [false, true] {
            for selected in [false, true] {
                for hovered in [false, true] {
                    for pressed in [false, true] {
                        let a = rgba(menu_button_label_color_at(
                            base, active, selected, hovered, pressed, tc,
                        ));
                        let b = rgba(menu_button_label_color_at(
                            base, active, selected, hovered, pressed, tc,
                        ));
                        assert_eq!(a, b, "not deterministic");
                        assert!((a[3] - 1.0).abs() < 1e-6, "alpha {a:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn menu_button_pulse_eased_scale_and_color_match_legacy_at_peaks_and_guards_non_finite() {
        let amp = MENU_BTN_PULSE_AMP;
        let rate = MENU_BTN_PULSE_RAD_PER_S;
        let min_scale = 1.0 - amp;
        let max_scale = 1.0 + amp;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crossing_t = std::f32::consts::PI / rate;
        let base = MENU_BTN_HOVER_RGB;
        let crest = MENU_BTN_HOVER_CREST_RGB;

        // Eased scale equals the legacy raw scale at crest, trough and both
        // zero crossings.
        for t in [crest_t, trough_t, 0.0_f32, crossing_t] {
            let eased = menu_button_pulse_scale_eased(t);
            let legacy = menu_button_pulse_scale(t);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "scale peak/crossing t={t}: eased {eased} vs legacy {legacy}"
            );
        }
        let crest_scale = menu_button_pulse_scale_eased(crest_t);
        assert!(
            (crest_scale - 1.02).abs() < 1e-6,
            "scale crest {crest_scale}"
        );
        let trough_scale = menu_button_pulse_scale_eased(trough_t);
        assert!(
            (trough_scale - 0.98).abs() < 1e-6,
            "scale trough {trough_scale}"
        );
        assert!((menu_button_pulse_scale_eased(0.0) - 1.0).abs() < 1e-6);
        assert!((menu_button_pulse_scale_eased(crossing_t) - 1.0).abs() < 1e-5);

        // Smoothstep shoulders: faster through the upper shoulder (eased >
        // legacy) and lower shoulder (eased < legacy), still in bounds.
        let upper_t = std::f32::consts::FRAC_PI_4 / rate;
        let upper_eased = menu_button_pulse_scale_eased(upper_t);
        let upper_legacy = menu_button_pulse_scale(upper_t);
        assert!(
            upper_eased > upper_legacy,
            "upper scale t={upper_t}: eased {upper_eased} not above legacy {upper_legacy}"
        );
        assert!(
            upper_eased <= max_scale + 1e-5,
            "upper scale out of bounds: {upper_eased}"
        );
        let lower_t = -std::f32::consts::FRAC_PI_4 / rate;
        let lower_eased = menu_button_pulse_scale_eased(lower_t);
        let lower_legacy = menu_button_pulse_scale(lower_t);
        assert!(
            lower_eased < lower_legacy,
            "lower scale t={lower_t}: eased {lower_eased} not below legacy {lower_legacy}"
        );
        assert!(
            lower_eased >= min_scale - 1e-5,
            "lower scale out of bounds: {lower_eased}"
        );

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                menu_button_pulse_scale_eased(bad),
                1.0,
                "scale fallback t={bad}"
            );
        }

        // Eased fill colour equals the legacy raw colour within tolerance per
        // sRGBA channel at peaks and crossings.
        for t in [crest_t, trough_t, 0.0_f32, crossing_t] {
            let eased = rgba(menu_button_pulse_color_eased(t));
            let legacy = rgba(menu_button_pulse_color(t));
            for ch in 0..4 {
                assert!(
                    (eased[ch] - legacy[ch]).abs() < 1e-5,
                    "color t={t} ch {ch}: eased {} vs legacy {}",
                    eased[ch],
                    legacy[ch]
                );
            }
        }
        let color_crest = rgba(menu_button_pulse_color_eased(crest_t));
        assert!(
            rgb_close(color_crest, crest, 1e-5),
            "crest: {color_crest:?}"
        );
        let color_trough = rgba(menu_button_pulse_color_eased(trough_t));
        assert!(
            rgb_close(color_trough, base, 1e-5),
            "trough: {color_trough:?}"
        );
        let color_zero = rgba(menu_button_pulse_color_eased(0.0));
        assert!(
            rgb_close(color_zero, [0.58, 0.635, 0.765], 1e-5),
            "t=0: {color_zero:?}"
        );

        // Smoothstep shoulders: upper eased channels >= legacy, bounded by
        // crest; lower <= legacy, bounded by base.
        let upper_color = rgba(menu_button_pulse_color_eased(upper_t));
        let upper_color_legacy = rgba(menu_button_pulse_color(upper_t));
        for ch in 0..3 {
            assert!(
                upper_color[ch] >= upper_color_legacy[ch] - 1e-6,
                "upper color ch {ch}: {} < legacy {}",
                upper_color[ch],
                upper_color_legacy[ch]
            );
            assert!(
                upper_color[ch] <= crest[ch] + 1e-5,
                "upper color ch {ch}: {} > crest {}",
                upper_color[ch],
                crest[ch]
            );
        }
        let lower_color = rgba(menu_button_pulse_color_eased(lower_t));
        let lower_color_legacy = rgba(menu_button_pulse_color(lower_t));
        for ch in 0..3 {
            assert!(
                lower_color[ch] <= lower_color_legacy[ch] + 1e-6,
                "lower color ch {ch}: {} > legacy {}",
                lower_color[ch],
                lower_color_legacy[ch]
            );
            assert!(
                lower_color[ch] >= base[ch] - 1e-5,
                "lower color ch {ch}: {} < base {}",
                lower_color[ch],
                base[ch]
            );
        }

        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let got = rgba(menu_button_pulse_color_eased(bad));
            assert!(
                rgb_close(got, base, 1e-6),
                "color fallback t={bad}: {got:?}"
            );
        }

        // Sweep: finite, bounded, deterministic.
        for i in 0..=100 {
            let t = i as f32;
            let scale = menu_button_pulse_scale_eased(t);
            let scale_again = menu_button_pulse_scale_eased(t);
            assert!(scale.is_finite() && scale > 0.0, "bad scale t={t}: {scale}");
            assert!(
                (min_scale - 1e-5..=max_scale + 1e-5).contains(&scale),
                "scale out of bounds t={t}: {scale}"
            );
            assert_eq!(
                scale.to_bits(),
                scale_again.to_bits(),
                "scale not deterministic t={t}"
            );
            let color = rgba(menu_button_pulse_color_eased(t));
            let color_again = rgba(menu_button_pulse_color_eased(t));
            assert_eq!(color, color_again, "color not deterministic t={t}");
            for (ch, v) in color.iter().enumerate() {
                assert!(v.is_finite(), "non-finite color ch {ch} t={t}");
            }
            assert!((color[3] - 1.0).abs() < 1e-6, "alpha t={t}: {color:?}");
            for (g, (lo, hi)) in color.iter().zip(base.iter().zip(crest.iter())) {
                let low = lo.min(*hi) - 1e-5;
                let high = lo.max(*hi) + 1e-5;
                assert!(*g >= low && *g <= high, "t={t}: {g} not in {low}..={high}");
            }
        }
    }

    #[test]
    fn menu_button_animated_scale_and_color_eased_preserve_gating() {
        let rate = MENU_BTN_PULSE_RAD_PER_S;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crossing_t = std::f32::consts::PI / rate;
        let times = [
            0.0_f32,
            crest_t,
            trough_t,
            crossing_t,
            std::f32::consts::FRAC_PI_4 / rate,
            -std::f32::consts::FRAC_PI_4 / rate,
            0.37,
            f32::NAN,
        ];
        for active in [false, true] {
            for selected in [false, true] {
                for hovered in [false, true] {
                    for pressed in [false, true] {
                        let base_scale = menu_button_scale(active, selected, hovered, pressed);
                        let static_color = rgba(btn_color(false, selected, hovered, pressed));
                        let breathing = active && (selected || hovered) && !pressed;
                        for t in times {
                            let got_scale = menu_button_animated_scale_eased(
                                active, selected, hovered, pressed, t,
                            );
                            let got_color = rgba(menu_button_color_at_eased(
                                active, selected, hovered, pressed, t,
                            ));
                            let legacy_scale =
                                menu_button_animated_scale(active, selected, hovered, pressed, t);
                            let legacy_color =
                                rgba(menu_button_color_at(active, selected, hovered, pressed, t));
                            // Determinism.
                            assert_eq!(
                                got_scale.to_bits(),
                                menu_button_animated_scale_eased(
                                    active, selected, hovered, pressed, t
                                )
                                .to_bits(),
                                "scale not deterministic"
                            );
                            assert_eq!(
                                got_color,
                                rgba(menu_button_color_at_eased(
                                    active, selected, hovered, pressed, t
                                )),
                                "color not deterministic"
                            );
                            assert!(got_scale.is_finite() && got_scale > 0.0);
                            assert!((got_color[3] - 1.0).abs() < 1e-6);
                            if breathing {
                                let want_scale = base_scale * menu_button_pulse_scale_eased(t);
                                assert!(
                                    (got_scale - want_scale).abs() < 1e-6,
                                    "breathing scale a={active} s={selected} h={hovered} \
                                     p={pressed} t={t}: {got_scale} vs {want_scale}"
                                );
                                assert_eq!(
                                    got_color,
                                    rgba(menu_button_pulse_color_eased(t)),
                                    "breathing color a={active} s={selected} h={hovered} \
                                     p={pressed} t={t}"
                                );
                                for peak_t in [crest_t, trough_t, 0.0_f32, crossing_t] {
                                    let eased_s = menu_button_animated_scale_eased(
                                        active, selected, hovered, pressed, peak_t,
                                    );
                                    let raw_s = menu_button_animated_scale(
                                        active, selected, hovered, pressed, peak_t,
                                    );
                                    assert!(
                                        (eased_s - raw_s).abs() < 1e-5,
                                        "scale parity t={peak_t}: {eased_s} vs {raw_s}"
                                    );
                                    let eased_c = rgba(menu_button_color_at_eased(
                                        active, selected, hovered, pressed, peak_t,
                                    ));
                                    let raw_c = rgba(menu_button_color_at(
                                        active, selected, hovered, pressed, peak_t,
                                    ));
                                    for ch in 0..4 {
                                        assert!(
                                            (eased_c[ch] - raw_c[ch]).abs() < 1e-5,
                                            "color parity t={peak_t} ch {ch}"
                                        );
                                    }
                                }
                            } else {
                                assert_eq!(
                                    got_scale.to_bits(),
                                    base_scale.to_bits(),
                                    "static scale changed a={active} s={selected} h={hovered} \
                                     p={pressed} t={t}"
                                );
                                assert_eq!(
                                    got_color, static_color,
                                    "static color changed a={active} s={selected} h={hovered} \
                                     p={pressed} t={t}"
                                );
                                assert_eq!(
                                    got_scale.to_bits(),
                                    legacy_scale.to_bits(),
                                    "legacy scale mismatch a={active} s={selected} h={hovered} \
                                     p={pressed} t={t}"
                                );
                                assert_eq!(
                                    got_color, legacy_color,
                                    "legacy color mismatch a={active} s={selected} h={hovered} \
                                     p={pressed} t={t}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn menu_button_label_pulse_eased_matches_legacy_and_preserves_alpha() {
        let rate = MENU_BTN_PULSE_RAD_PER_S;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let crossing_t = std::f32::consts::PI / rate;
        let upper_t = std::f32::consts::FRAC_PI_4 / rate;
        let lower_t = -std::f32::consts::FRAC_PI_4 / rate;
        let crest = MENU_BTN_LABEL_CREST_RGB;
        let bases = [
            Color::WHITE,
            Color::srgba(0.8, 0.7, 0.5, 0.6),
            Color::srgb(0.5, 0.5, 0.5),
        ];
        for base in bases {
            let b = base.to_srgba();
            let base_srgb = [b.red, b.green, b.blue];
            // Parity with the legacy raw helper at crest, trough and crossings.
            for t in [crest_t, trough_t, 0.0_f32, crossing_t] {
                let eased = rgba(menu_button_label_pulse_color_eased(base, t));
                let legacy = rgba(menu_button_label_pulse_color(base, t));
                for ch in 0..4 {
                    assert!(
                        (eased[ch] - legacy[ch]).abs() < 1e-5,
                        "label t={t} ch {ch}: eased {} vs legacy {}",
                        eased[ch],
                        legacy[ch]
                    );
                }
                assert_eq!(eased[3], b.alpha, "alpha changed at t={t}");
            }
            // Smoothstep shoulders move faster toward the crest (upper) and
            // toward the base (lower), per channel direction.
            let upper = rgba(menu_button_label_pulse_color_eased(base, upper_t));
            let upper_legacy = rgba(menu_button_label_pulse_color(base, upper_t));
            let lower = rgba(menu_button_label_pulse_color_eased(base, lower_t));
            let lower_legacy = rgba(menu_button_label_pulse_color(base, lower_t));
            for ch in 0..3 {
                let toward_crest = crest[ch] - base_srgb[ch];
                if toward_crest >= 0.0 {
                    assert!(
                        upper[ch] >= upper_legacy[ch] - 1e-6,
                        "upper label ch {ch}: {} < legacy {}",
                        upper[ch],
                        upper_legacy[ch]
                    );
                    assert!(
                        upper[ch] <= crest[ch] + 1e-5,
                        "upper label ch {ch}: {} > crest {}",
                        upper[ch],
                        crest[ch]
                    );
                    assert!(
                        lower[ch] <= lower_legacy[ch] + 1e-6,
                        "lower label ch {ch}: {} > legacy {}",
                        lower[ch],
                        lower_legacy[ch]
                    );
                    assert!(
                        lower[ch] >= base_srgb[ch] - 1e-5,
                        "lower label ch {ch}: {} < base {}",
                        lower[ch],
                        base_srgb[ch]
                    );
                } else {
                    assert!(
                        upper[ch] <= upper_legacy[ch] + 1e-6,
                        "upper label ch {ch}: {} > legacy {}",
                        upper[ch],
                        upper_legacy[ch]
                    );
                    assert!(
                        upper[ch] >= crest[ch] - 1e-5,
                        "upper label ch {ch}: {} < crest {}",
                        upper[ch],
                        crest[ch]
                    );
                    assert!(
                        lower[ch] >= lower_legacy[ch] - 1e-6,
                        "lower label ch {ch}: {} < legacy {}",
                        lower[ch],
                        lower_legacy[ch]
                    );
                    assert!(
                        lower[ch] <= base_srgb[ch] + 1e-5,
                        "lower label ch {ch}: {} > base {}",
                        lower[ch],
                        base_srgb[ch]
                    );
                }
            }
            // Non-finite time returns base exactly.
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let got = menu_button_label_pulse_color_eased(base, bad);
                assert_eq!(rgba(got), rgba(base), "label fallback t={bad}");
            }
            // Sweep: finite, bounded, deterministic, alpha preserved.
            for i in 0..=100 {
                let t = i as f32;
                let got = rgba(menu_button_label_pulse_color_eased(base, t));
                let again = rgba(menu_button_label_pulse_color_eased(base, t));
                assert_eq!(got, again, "label not deterministic t={t}");
                assert_eq!(got[3], b.alpha, "label alpha t={t}");
                for (ch, v) in got.iter().enumerate() {
                    assert!(v.is_finite(), "non-finite label ch {ch} t={t}");
                    if ch < 3 {
                        let lo = base_srgb[ch].min(crest[ch]) - 1e-5;
                        let hi = base_srgb[ch].max(crest[ch]) + 1e-5;
                        assert!(
                            *v >= lo && *v <= hi,
                            "t={t} ch {ch}: {v} not in {lo}..={hi}"
                        );
                    }
                }
            }
            // Full gating truth table for the final label colour wrapper.
            for active in [false, true] {
                for selected in [false, true] {
                    for hovered in [false, true] {
                        for pressed in [false, true] {
                            let breathing = active && (selected || hovered) && !pressed;
                            for t in [0.0_f32, crest_t, trough_t, crossing_t, f32::NAN] {
                                let got = rgba(menu_button_label_color_at_eased(
                                    base, active, selected, hovered, pressed, t,
                                ));
                                let legacy = rgba(menu_button_label_color_at(
                                    base, active, selected, hovered, pressed, t,
                                ));
                                if breathing {
                                    assert_eq!(
                                        got,
                                        rgba(menu_button_label_pulse_color_eased(base, t)),
                                        "breathing label a={active} s={selected} h={hovered} \
                                         p={pressed} t={t}"
                                    );
                                } else {
                                    assert_eq!(
                                        got,
                                        rgba(base),
                                        "static label changed a={active} s={selected} \
                                         h={hovered} p={pressed} t={t}"
                                    );
                                    assert_eq!(
                                        got, legacy,
                                        "legacy label mismatch a={active} s={selected} \
                                         h={hovered} p={pressed} t={t}"
                                    );
                                }
                                assert_eq!(
                                    got,
                                    rgba(menu_button_label_color_at_eased(
                                        base, active, selected, hovered, pressed, t
                                    )),
                                    "label not deterministic"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// Bare App with just the resources `menu_keyboard` reads, including an
    /// `AudioEventQueue` so the `UiHover` tick can be observed.
    fn keyboard_tick_app(
        screen: MenuScreen,
        seen_screen: MenuScreen,
        selected: usize,
        keys: &[KeyCode],
    ) -> App {
        let mut input = ButtonInput::<KeyCode>::default();
        for &k in keys {
            input.press(k);
        }
        let mut app = App::new();
        app.insert_resource(input);
        app.insert_resource(MenuState {
            screen,
            seen_screen,
            selected,
            ..Default::default()
        });
        app.insert_resource(PendingAction(None));
        app.init_resource::<crate::audio::AudioEventQueue>();
        app.add_systems(Update, menu_keyboard);
        app
    }

    #[test]
    fn menu_keyboard_nav_ticks_on_selection_change() {
        use crate::audio::{AudioEventQueue, SfxEvent};
        let selected = |app: &App| app.world().resource::<MenuState>().selected;
        let pending = |app: &App| app.world().resource::<PendingAction>().0;
        let queue_len = |app: &App| app.world().resource::<AudioEventQueue>().len();
        let all_ticks_are_hover = |app: &mut App, want: usize| {
            let cues = app.world_mut().resource_mut::<AudioEventQueue>().take_all();
            assert_eq!(cues.len(), want);
            assert!(cues.iter().all(|c| c.event == SfxEvent::UiHover));
        };

        // ArrowDown on Main (5 rows): 0 -> 1, one hover tick, no action.
        let mut app =
            keyboard_tick_app(MenuScreen::Main, MenuScreen::Main, 0, &[KeyCode::ArrowDown]);
        app.update();
        assert_eq!(selected(&app), 1);
        assert_eq!(pending(&app), None);
        assert_eq!(queue_len(&app), 1);
        all_ticks_are_hover(&mut app, 1);

        // ArrowUp from the first row wraps to the last: 0 -> 4, one tick.
        let mut app = keyboard_tick_app(MenuScreen::Main, MenuScreen::Main, 0, &[KeyCode::ArrowUp]);
        app.update();
        assert_eq!(selected(&app), 4);
        assert_eq!(pending(&app), None);
        assert_eq!(queue_len(&app), 1);
        all_ticks_are_hover(&mut app, 1);

        // Both arrows in the same frame net out: selection unchanged, silent.
        let mut app = keyboard_tick_app(
            MenuScreen::Main,
            MenuScreen::Main,
            2,
            &[KeyCode::ArrowUp, KeyCode::ArrowDown],
        );
        app.update();
        assert_eq!(selected(&app), 2);
        assert_eq!(queue_len(&app), 0);

        // Single-row Credits screen: ArrowDown keeps 0 -> 0, silent.
        let mut app = keyboard_tick_app(
            MenuScreen::Credits,
            MenuScreen::Credits,
            0,
            &[KeyCode::ArrowDown],
        );
        app.update();
        assert_eq!(selected(&app), 0);
        assert_eq!(queue_len(&app), 0);

        // Hidden screen: navigation ignored and silent.
        let mut app = keyboard_tick_app(
            MenuScreen::Hidden,
            MenuScreen::Hidden,
            0,
            &[KeyCode::ArrowDown],
        );
        app.update();
        assert_eq!(selected(&app), 0);
        assert_eq!(queue_len(&app), 0);

        // Screen-change reset (Controls opened from Main with stale selection
        // 5): selection resets to 0 silently, even with no nav keys.
        let mut app = keyboard_tick_app(MenuScreen::Controls, MenuScreen::Main, 5, &[]);
        app.update();
        assert_eq!(selected(&app), 0);
        assert_eq!(
            app.world().resource::<MenuState>().seen_screen,
            MenuScreen::Controls
        );
        assert_eq!(queue_len(&app), 0);

        // Enter on Main row 0 activates Play and plays the UiClick (no hover
        // tick).
        let mut app = keyboard_tick_app(MenuScreen::Main, MenuScreen::Main, 0, &[KeyCode::Enter]);
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Play));
        let cues = app.world_mut().resource_mut::<AudioEventQueue>().take_all();
        assert_eq!(cues.len(), 1);
        assert!(cues.iter().all(|c| c.event == SfxEvent::UiClick));

        // Escape on Controls goes Back, no hover tick.
        let mut app = keyboard_tick_app(
            MenuScreen::Controls,
            MenuScreen::Controls,
            0,
            &[KeyCode::Escape],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Back));
        assert_eq!(queue_len(&app), 0);
    }

    #[test]
    fn menu_nav_tick_needed_only_when_selection_changes() {
        assert!(!menu_nav_tick_needed(0, 0));
        assert!(menu_nav_tick_needed(0, 1));
        assert!(menu_nav_tick_needed(4, 0));
        assert!(!menu_nav_tick_needed(1, 1));
        assert!(menu_nav_tick_needed(0, usize::MAX));
        assert!(!menu_nav_tick_needed(usize::MAX, usize::MAX));
        // Deterministic: repeated calls agree.
        for (before, after) in [(0usize, 0usize), (0, 1), (4, 0), (1, 1), (0, usize::MAX)] {
            assert_eq!(
                menu_nav_tick_needed(before, after),
                menu_nav_tick_needed(before, after)
            );
            assert_eq!(menu_nav_tick_needed(before, after), before != after);
        }
    }

    #[test]
    fn menu_gamepad_nav_helpers_wrap_and_cancel() {
        // D-pad Up/Down -> signed row step; neither or both cancel.
        assert_eq!(menu_gamepad_nav_delta(false, false), 0);
        assert_eq!(menu_gamepad_nav_delta(true, false), -1);
        assert_eq!(menu_gamepad_nav_delta(false, true), 1);
        assert_eq!(menu_gamepad_nav_delta(true, true), 0);
        // D-pad Left/Right -> signed adjust direction; neither or both cancel.
        assert_eq!(menu_gamepad_adjust(false, false), 0);
        assert_eq!(menu_gamepad_adjust(true, false), -1);
        assert_eq!(menu_gamepad_adjust(false, true), 1);
        assert_eq!(menu_gamepad_adjust(true, true), 0);
        // Empty screens always resolve to 0 regardless of selection/delta.
        for (selected, delta) in [(0usize, 0i32), (3, 1), (0, -5)] {
            assert_eq!(menu_selection_after_nav(selected, 0, delta), 0);
        }
        // Wrap within 5 rows.
        assert_eq!(menu_selection_after_nav(2, 5, 0), 2);
        assert_eq!(menu_selection_after_nav(0, 5, -1), 4);
        assert_eq!(menu_selection_after_nav(4, 5, 1), 0);
        assert_eq!(menu_selection_after_nav(0, 5, 7), 2);
        assert_eq!(menu_selection_after_nav(3, 5, -9), 4);
        assert_eq!(menu_selection_after_nav(1, 5, -11), 0);
        // Deterministic: repeated calls agree.
        for (selected, count, delta) in [
            (0usize, 0usize, 0i32),
            (3, 0, 1),
            (0, 0, -5),
            (2, 5, 0),
            (0, 5, -1),
            (4, 5, 1),
            (0, 5, 7),
            (3, 5, -9),
            (1, 5, -11),
        ] {
            assert_eq!(
                menu_selection_after_nav(selected, count, delta),
                menu_selection_after_nav(selected, count, delta)
            );
        }
        // Composed with the nav delta: Up wraps 0 -> 4, Down returns 4 -> 0.
        let up = menu_selection_after_nav(0, 5, menu_gamepad_nav_delta(true, false));
        assert_eq!(up, 4);
        assert_eq!(
            menu_selection_after_nav(up, 5, menu_gamepad_nav_delta(false, true)),
            0
        );
        // Canceled inputs leave the selection unchanged.
        assert_eq!(
            menu_selection_after_nav(2, 5, menu_gamepad_nav_delta(true, true)),
            2
        );
    }

    #[test]
    fn gamepad_adjust_allowed_only_on_settings() {
        // Only Settings may adjust value rows with D-pad Left/Right.
        assert!(gamepad_adjust_allowed(MenuScreen::Settings));
        assert!(!gamepad_adjust_allowed(MenuScreen::Main));
        assert!(!gamepad_adjust_allowed(MenuScreen::Credits));
        assert!(!gamepad_adjust_allowed(MenuScreen::Controls));
        assert!(!gamepad_adjust_allowed(MenuScreen::Hidden));
        // Deterministic: repeated calls agree for every screen.
        for screen in [
            MenuScreen::Main,
            MenuScreen::Settings,
            MenuScreen::Credits,
            MenuScreen::Controls,
            MenuScreen::Hidden,
        ] {
            assert_eq!(
                gamepad_adjust_allowed(screen),
                gamepad_adjust_allowed(screen)
            );
            assert_eq!(
                gamepad_adjust_allowed(screen),
                screen == MenuScreen::Settings
            );
        }
        // Main row 0 with D-pad Right: the adjust delta is nonzero, but the
        // guard rejects the screen so the activation branch is skipped.
        assert_eq!(menu_gamepad_adjust(false, true), 1);
        assert!(
            !(gamepad_adjust_allowed(MenuScreen::Main) && menu_gamepad_adjust(false, true) != 0)
        );
        // Same for D-pad Left on Main and for Credits/Controls Back rows.
        assert!(
            !(gamepad_adjust_allowed(MenuScreen::Main) && menu_gamepad_adjust(true, false) != 0)
        );
        assert!(
            !(gamepad_adjust_allowed(MenuScreen::Credits) && menu_gamepad_adjust(false, true) != 0)
        );
        assert!(
            !(gamepad_adjust_allowed(MenuScreen::Controls)
                && menu_gamepad_adjust(true, false) != 0)
        );
        // Settings: D-pad Left produces -1 and is allowed.
        assert!(gamepad_adjust_allowed(MenuScreen::Settings));
        assert_eq!(menu_gamepad_adjust(true, false), -1);
        assert!(
            gamepad_adjust_allowed(MenuScreen::Settings) && menu_gamepad_adjust(true, false) != 0
        );
        // Both pressed cancels even on Settings; neither pressed stays 0.
        assert_eq!(menu_gamepad_adjust(true, true), 0);
        assert!(
            !(gamepad_adjust_allowed(MenuScreen::Settings) && menu_gamepad_adjust(true, true) != 0)
        );
        assert_eq!(menu_gamepad_adjust(false, false), 0);
        assert!(
            !(gamepad_adjust_allowed(MenuScreen::Settings)
                && menu_gamepad_adjust(false, false) != 0)
        );
    }

    #[test]
    fn gamepad_adjust_row_allowed_only_value_rows() {
        // Settings value rows 0..=12 respond to D-pad Left/Right.
        for row in 0..=12usize {
            assert!(
                gamepad_adjust_row_allowed(MenuScreen::Settings, row),
                "Settings row {row} should allow D-pad adjust"
            );
        }
        // Reset (13), Back (14) and any row >= 13 never adjust via D-pad.
        for row in [13usize, 14, 15, usize::MAX] {
            assert!(
                !gamepad_adjust_row_allowed(MenuScreen::Settings, row),
                "Settings row {row} must not allow D-pad adjust"
            );
        }
        // Non-Settings screens reject every row.
        for screen in [
            MenuScreen::Main,
            MenuScreen::Credits,
            MenuScreen::Controls,
            MenuScreen::Hidden,
        ] {
            for row in 0..=14usize {
                assert!(
                    !gamepad_adjust_row_allowed(screen, row),
                    "{screen:?} row {row} must not allow D-pad adjust"
                );
            }
        }
        // Deterministic: repeated calls agree.
        for screen in [
            MenuScreen::Main,
            MenuScreen::Settings,
            MenuScreen::Credits,
            MenuScreen::Controls,
            MenuScreen::Hidden,
        ] {
            for row in [0usize, 4, 9, 10, 11, 12, 13, 14, 15, usize::MAX] {
                assert_eq!(
                    gamepad_adjust_row_allowed(screen, row),
                    gamepad_adjust_row_allowed(screen, row)
                );
            }
        }
        // Composed with the D-pad adjust delta: UI volume (row 11) and
        // Ambience volume (row 12) adjust, D-pad Right on the Reset (row 13)
        // and Back (row 14) rows is skipped, while Fov (row 9) still adjusts.
        assert_eq!(menu_gamepad_adjust(false, true), 1);
        assert!(gamepad_adjust_row_allowed(MenuScreen::Settings, 11));
        assert!(gamepad_adjust_row_allowed(MenuScreen::Settings, 12));
        assert!(!gamepad_adjust_row_allowed(MenuScreen::Settings, 13));
        assert!(!gamepad_adjust_row_allowed(MenuScreen::Settings, 14));
        assert!(gamepad_adjust_row_allowed(MenuScreen::Settings, 9));
        assert!(gamepad_adjust_allowed(MenuScreen::Settings));
    }

    #[test]
    fn menu_arrow_row_allowed_guards_settings_reset_and_back() {
        // Settings value rows 0..=12 respond to keyboard ArrowLeft/ArrowRight.
        for row in 0..=12usize {
            assert!(
                menu_arrow_row_allowed(MenuScreen::Settings, row),
                "Settings row {row} should allow keyboard arrow adjust"
            );
        }
        // Reset (13), Back (14) and any row >= 13 never fire from arrows.
        for row in [13usize, 14, 15, usize::MAX] {
            assert!(
                !menu_arrow_row_allowed(MenuScreen::Settings, row),
                "Settings row {row} must not allow keyboard arrow adjust"
            );
        }
        // Main, Credits and Controls keep keyboard arrow activation on every
        // real row; Hidden rejects every row.
        for screen in [MenuScreen::Main, MenuScreen::Credits, MenuScreen::Controls] {
            for row in 0..=14usize {
                assert!(
                    menu_arrow_row_allowed(screen, row),
                    "{screen:?} row {row} should allow keyboard arrow activation"
                );
            }
        }
        for row in 0..=14usize {
            assert!(
                !menu_arrow_row_allowed(MenuScreen::Hidden, row),
                "Hidden row {row} must not allow keyboard arrow activation"
            );
        }
        // Deterministic: repeated calls agree.
        for screen in [
            MenuScreen::Main,
            MenuScreen::Settings,
            MenuScreen::Credits,
            MenuScreen::Controls,
            MenuScreen::Hidden,
        ] {
            for row in [0usize, 4, 9, 10, 11, 12, 13, 14, 15, usize::MAX] {
                assert_eq!(
                    menu_arrow_row_allowed(screen, row),
                    menu_arrow_row_allowed(screen, row)
                );
            }
        }
        // Composition with the gamepad row guard: Settings Reset (13) and
        // Back (14) are false for both, Settings UI volume (11) and Ambience
        // volume (12) are true for both, and Main row 0 still activates via
        // keyboard arrows while D-pad Left/Right stays off.
        for row in [13usize, 14] {
            assert!(!menu_arrow_row_allowed(MenuScreen::Settings, row));
            assert!(!gamepad_adjust_row_allowed(MenuScreen::Settings, row));
        }
        for row in [11usize, 12] {
            assert!(menu_arrow_row_allowed(MenuScreen::Settings, row));
            assert!(gamepad_adjust_row_allowed(MenuScreen::Settings, row));
        }
        assert!(menu_arrow_row_allowed(MenuScreen::Main, 0));
        assert!(!gamepad_adjust_row_allowed(MenuScreen::Main, 0));
    }

    #[test]
    fn menu_keyboard_activation_plays_ui_click() {
        use crate::audio::{AudioEventQueue, SfxEvent};
        let pending = |app: &App| app.world().resource::<PendingAction>().0;
        let selected = |app: &App| app.world().resource::<MenuState>().selected;
        let take_events = |app: &mut App| -> Vec<SfxEvent> {
            app.world_mut()
                .resource_mut::<AudioEventQueue>()
                .take_all()
                .into_iter()
                .map(|c| c.event)
                .collect()
        };
        let assert_events = |app: &mut App, want: &[SfxEvent]| {
            assert_eq!(take_events(app), want);
        };

        // Main row 0 + Enter -> Play, exactly one UiClick.
        let mut app = keyboard_tick_app(MenuScreen::Main, MenuScreen::Main, 0, &[KeyCode::Enter]);
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Play));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        // Main row 1 + Space -> OpenSettings, exactly one UiClick.
        let mut app = keyboard_tick_app(MenuScreen::Main, MenuScreen::Main, 1, &[KeyCode::Space]);
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::OpenSettings));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        // Settings row 0 (Quality) + ArrowRight -> Quality(1), one UiClick.
        let mut app = keyboard_tick_app(
            MenuScreen::Settings,
            MenuScreen::Settings,
            0,
            &[KeyCode::ArrowRight],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Quality(1)));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        // Settings row 0 (Quality) + ArrowLeft -> Quality(-1), one UiClick.
        let mut app = keyboard_tick_app(
            MenuScreen::Settings,
            MenuScreen::Settings,
            0,
            &[KeyCode::ArrowLeft],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Quality(-1)));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        // Main row 4 + Enter -> Quit, exactly one UiClick.
        let mut app = keyboard_tick_app(MenuScreen::Main, MenuScreen::Main, 4, &[KeyCode::Enter]);
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Quit));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        // Main row 0 + ArrowDown -> selection 1, pending None, one UiHover
        // tick and no UiClick.
        let mut app =
            keyboard_tick_app(MenuScreen::Main, MenuScreen::Main, 0, &[KeyCode::ArrowDown]);
        app.update();
        assert_eq!(selected(&app), 1);
        assert_eq!(pending(&app), None);
        assert_events(&mut app, &[SfxEvent::UiHover]);

        // Controls + Escape -> Back, queue stays empty (Esc stays silent).
        let mut app = keyboard_tick_app(
            MenuScreen::Controls,
            MenuScreen::Controls,
            0,
            &[KeyCode::Escape],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Back));
        assert_events(&mut app, &[]);

        // Hidden + Enter -> pending None, queue stays empty.
        let mut app =
            keyboard_tick_app(MenuScreen::Hidden, MenuScreen::Hidden, 0, &[KeyCode::Enter]);
        app.update();
        assert_eq!(pending(&app), None);
        assert_events(&mut app, &[]);

        // Credits row 0 + Enter -> Back, exactly one UiClick.
        let mut app = keyboard_tick_app(
            MenuScreen::Credits,
            MenuScreen::Credits,
            0,
            &[KeyCode::Enter],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Back));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        // Enter + ArrowLeft on Settings row 0 in the same frame: pending
        // keeps the last assignment (Quality(-1)) and only one UiClick plays.
        let mut app = keyboard_tick_app(
            MenuScreen::Settings,
            MenuScreen::Settings,
            0,
            &[KeyCode::Enter, KeyCode::ArrowLeft],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Quality(-1)));
        assert_events(&mut app, &[SfxEvent::UiClick]);
    }

    #[test]
    fn menu_keyboard_arrows_skip_settings_reset_and_back_rows() {
        use crate::audio::{AudioEventQueue, SfxEvent};
        let pending = |app: &App| app.world().resource::<PendingAction>().0;
        let take_events = |app: &mut App| -> Vec<SfxEvent> {
            app.world_mut()
                .resource_mut::<AudioEventQueue>()
                .take_all()
                .into_iter()
                .map(|c| c.event)
                .collect()
        };
        let assert_events = |app: &mut App, want: &[SfxEvent]| {
            assert_eq!(take_events(app), want);
        };

        // Settings row 13 (Reset to defaults) never fires from ArrowRight or
        // ArrowLeft: no pending action, no UiClick, nothing queued.
        for key in [KeyCode::ArrowRight, KeyCode::ArrowLeft] {
            let mut app = keyboard_tick_app(MenuScreen::Settings, MenuScreen::Settings, 13, &[key]);
            app.update();
            assert_eq!(pending(&app), None, "Reset row + {key:?}");
            assert_events(&mut app, &[]);
        }

        // Settings row 14 (Back) never fires from ArrowRight or ArrowLeft.
        for key in [KeyCode::ArrowRight, KeyCode::ArrowLeft] {
            let mut app = keyboard_tick_app(MenuScreen::Settings, MenuScreen::Settings, 14, &[key]);
            app.update();
            assert_eq!(pending(&app), None, "Back row + {key:?}");
            assert_events(&mut app, &[]);
        }

        // New volume rows 11 (UI) and 12 (Ambience) still adjust via
        // keyboard arrows.
        let mut app = keyboard_tick_app(
            MenuScreen::Settings,
            MenuScreen::Settings,
            11,
            &[KeyCode::ArrowRight],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Volume(VolumeKind::Ui, 1)));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        let mut app = keyboard_tick_app(
            MenuScreen::Settings,
            MenuScreen::Settings,
            12,
            &[KeyCode::ArrowLeft],
        );
        app.update();
        assert_eq!(
            pending(&app),
            Some(MenuAction::Volume(VolumeKind::Ambience, -1))
        );
        assert_events(&mut app, &[SfxEvent::UiClick]);

        // Explicit confirm still works on Reset (row 13) and Back (row 14).
        let mut app = keyboard_tick_app(
            MenuScreen::Settings,
            MenuScreen::Settings,
            13,
            &[KeyCode::Enter],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::ResetDefaults));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        let mut app = keyboard_tick_app(
            MenuScreen::Settings,
            MenuScreen::Settings,
            14,
            &[KeyCode::Enter],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Back));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        let mut app = keyboard_tick_app(
            MenuScreen::Settings,
            MenuScreen::Settings,
            14,
            &[KeyCode::Space],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Back));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        let mut app = keyboard_tick_app(
            MenuScreen::Settings,
            MenuScreen::Settings,
            13,
            &[KeyCode::Escape],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Back));
        assert_events(&mut app, &[]);

        // Non-Settings parity: Main, Credits and Controls arrows still
        // activate their rows and play one UiClick.
        let mut app = keyboard_tick_app(
            MenuScreen::Main,
            MenuScreen::Main,
            0,
            &[KeyCode::ArrowRight],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Play));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        let mut app = keyboard_tick_app(
            MenuScreen::Credits,
            MenuScreen::Credits,
            0,
            &[KeyCode::ArrowLeft],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Back));
        assert_events(&mut app, &[SfxEvent::UiClick]);

        let mut app = keyboard_tick_app(
            MenuScreen::Controls,
            MenuScreen::Controls,
            0,
            &[KeyCode::ArrowRight],
        );
        app.update();
        assert_eq!(pending(&app), Some(MenuAction::Back));
        assert_events(&mut app, &[SfxEvent::UiClick]);
    }

    #[test]
    fn settings_hotkeys_hint_lists_f2_to_f8_in_order() {
        let hint = settings_hotkeys_hint();
        assert_eq!(
            hint,
            "F2 preset / F3 AA / F4 CAS / F5 wireframe / F6 fog / F7 mute / F8 audio debug"
        );
        let expected = [
            "F2 preset",
            "F3 AA",
            "F4 CAS",
            "F5 wireframe",
            "F6 fog",
            "F7 mute",
            "F8 audio debug",
        ];
        let mut cursor = 0usize;
        for token in expected {
            let rel = hint[cursor..]
                .find(token)
                .unwrap_or_else(|| panic!("missing {token} in: {hint}"));
            cursor += rel + token.len();
        }
        let mut key_cursor = 0usize;
        for key in ["F2", "F3", "F4", "F5", "F6", "F7", "F8"] {
            let rel = hint[key_cursor..]
                .find(key)
                .unwrap_or_else(|| panic!("missing {key} in: {hint}"));
            key_cursor += rel + key.len();
        }
        assert!(hint.is_ascii(), "hotkey hint must be ASCII: {hint}");
        assert!(
            !hint.contains('\n') && !hint.contains('\r'),
            "hotkey hint must be a single line: {hint}"
        );
        assert_eq!(hint, settings_hotkeys_hint(), "deterministic");
    }

    #[test]
    fn settings_header_hint_lists_f2_to_f8_in_each_fallback_branch() {
        let hint = settings_hotkeys_hint();
        let second_line = format!("({hint} also work in game)");
        let q = QualitySettings::default();
        let p = PersistedSettings::default();

        let fallback = settings_header_line(None, None, None, None);
        assert_eq!(
            fallback,
            format!("Quality: F2 cycle preset, F3 cycle AA\n{second_line}")
        );
        assert_eq!(
            fallback,
            settings_header_line(None, Some(&p), None, None),
            "quality-absent branch ignores persisted settings"
        );
        assert_eq!(
            fallback,
            settings_header_line(None, None, None, None),
            "deterministic"
        );
        assert!(
            fallback.ends_with(&second_line),
            "fallback second line must list all F2-F8 hotkeys: {fallback}"
        );
        let fallback_pos = |token: &str| {
            fallback
                .find(token)
                .unwrap_or_else(|| panic!("missing {token} in: {fallback}"))
        };
        assert!(
            fallback_pos("F2 preset") < fallback_pos("F3 AA")
                && fallback_pos("F3 AA") < fallback_pos("F4 CAS")
                && fallback_pos("F4 CAS") < fallback_pos("F5 wireframe")
                && fallback_pos("F5 wireframe") < fallback_pos("F6 fog")
                && fallback_pos("F6 fog") < fallback_pos("F7 mute")
                && fallback_pos("F7 mute") < fallback_pos("F8 audio debug"),
            "fallback hint must list F2-F8 in order: {fallback}"
        );

        let quality_only = settings_header_line(Some(&q), None, None, None);
        let expected_first = format!(
            "Quality: {}  AA: {}  render scale: {:.2}",
            crate::render::preset_name(q.preset),
            q.aa_mode.name(),
            q.render_scale
        );
        assert_eq!(
            quality_only,
            format!("{expected_first}\n{second_line}"),
            "quality-only branch must share the F2-F8 hotkey second line"
        );
        assert_eq!(
            quality_only,
            settings_header_line(Some(&q), None, None, None),
            "deterministic"
        );

        // With both resources present the header shows live state values
        // and stays one line (no hotkey list).
        let both = settings_header_line(Some(&q), Some(&p), None, None);
        assert!(
            both.starts_with("Quality ") && both.contains("| AA "),
            "state header must show quality and AA values: {both}"
        );
        assert!(
            both.contains(&format!("| {}x{} ", p.res_w, p.res_h)),
            "state header must show resolution: {both}"
        );
        assert!(
            !both.contains('\n'),
            "state header must stay a single line: {both}"
        );
    }

    #[test]
    fn settings_live_hotkey_line_reflects_toggles_and_fog_wrap() {
        let mut q = QualitySettings::default();
        assert_eq!(
            settings_live_hotkey_line(&q),
            "CAS off | wireframe off | fog preset",
            "defaults show all three toggles off and preset fog"
        );

        q.cas_enabled = true;
        assert_eq!(
            settings_live_hotkey_line(&q),
            "CAS on | wireframe off | fog preset",
            "F4 CAS toggle is reflected live"
        );

        q.wireframe = true;
        assert_eq!(
            settings_live_hotkey_line(&q),
            "CAS on | wireframe on | fog preset",
            "F5 wireframe toggle is reflected live"
        );

        // F6 fog cycle: 0 preset, 1 clear, 2 dense, wrapping modulo
        // FOG_CYCLE_LEN.
        for (idx, expected) in [
            (0usize, "fog preset"),
            (1, "fog clear"),
            (2, "fog dense"),
            (crate::render::FOG_CYCLE_LEN, "fog preset"),
            (crate::render::FOG_CYCLE_LEN + 1, "fog clear"),
            (crate::render::FOG_CYCLE_LEN + 2, "fog dense"),
            (crate::render::FOG_CYCLE_LEN * 2, "fog preset"),
        ] {
            q.fog_density_idx = idx;
            let line = settings_live_hotkey_line(&q);
            assert!(
                line.ends_with(expected),
                "fog index {idx} must render `{expected}`: {line}"
            );
        }

        // Always single-line, ASCII, non-empty, deterministic and made of
        // valid tokens.
        for cas_enabled in [false, true] {
            for wireframe in [false, true] {
                for fog_density_idx in 0..=crate::render::FOG_CYCLE_LEN * 2 {
                    q.cas_enabled = cas_enabled;
                    q.wireframe = wireframe;
                    q.fog_density_idx = fog_density_idx;
                    let a = settings_live_hotkey_line(&q);
                    let b = settings_live_hotkey_line(&q);
                    assert_eq!(a, b, "deterministic");
                    assert!(!a.is_empty(), "non-empty");
                    assert!(a.is_ascii(), "ASCII only: {a}");
                    assert!(!a.contains('\n') && !a.contains('\r'), "single line: {a}");
                    assert_eq!(a.matches(" | ").count(), 2, "three fields: {a}");
                    assert!(
                        a.starts_with(if cas_enabled { "CAS on" } else { "CAS off" }),
                        "CAS token: {a}"
                    );
                    assert!(
                        a.contains(if wireframe {
                            "| wireframe on "
                        } else {
                            "| wireframe off "
                        }),
                        "wireframe token: {a}"
                    );
                    let fog = match fog_density_idx % crate::render::FOG_CYCLE_LEN {
                        0 => "preset",
                        1 => "clear",
                        _ => "dense",
                    };
                    assert!(a.ends_with(&format!("| fog {fog}")), "fog token: {a}");
                    assert!(a.len() <= 64, "compact: {a}");
                }
            }
        }
    }

    #[test]
    fn settings_header_line_live_branch_includes_hotkey_state() {
        let mut q = QualitySettings::default();
        let p = PersistedSettings::default();
        let prefix = format!(
            "Quality {} | AA {} | scale {:.2} | {}x{} {}",
            setting_value_text(SettingKind::Quality, Some(&p), Some(&q), None),
            q.aa_mode.name(),
            q.render_scale,
            p.res_w,
            p.res_h,
            if p.fullscreen {
                "fullscreen"
            } else {
                "windowed"
            },
        );

        let defaults_suffix = " | CAS off | wireframe off | fog preset | mute off | gizmos off";
        let both = settings_header_line(Some(&q), Some(&p), None, None);
        assert!(both.starts_with("Quality "), "starts with Quality: {both}");
        assert!(both.contains("| AA "), "contains AA: {both}");
        assert!(
            both.contains(&format!("| {}x{} ", p.res_w, p.res_h)),
            "contains resolution: {both}"
        );
        assert!(
            both.contains(defaults_suffix),
            "live branch must include CAS/wireframe/fog state: {both}"
        );
        assert!(
            both.ends_with(defaults_suffix),
            "hotkey state must be the header suffix: {both}"
        );
        assert!(
            both.starts_with(&prefix),
            "live branch keeps quality/AA/scale/resolution prefix: {both}"
        );
        assert!(
            !both.contains('\n') && !both.contains('\r'),
            "live branch stays a single line: {both}"
        );
        assert_eq!(
            both,
            settings_header_line(Some(&q), Some(&p), None, None),
            "deterministic"
        );

        q.cas_enabled = true;
        q.wireframe = true;
        q.fog_density_idx = 2;
        let toggled_suffix = " | CAS on | wireframe on | fog dense | mute off | gizmos off";
        let both_toggled = settings_header_line(Some(&q), Some(&p), None, None);
        assert!(
            both_toggled.contains(toggled_suffix),
            "live branch must track F4/F5/F6 toggles: {both_toggled}"
        );
        assert!(
            both_toggled.ends_with(toggled_suffix),
            "toggled hotkey state must be the header suffix: {both_toggled}"
        );
        assert!(
            both_toggled.starts_with(&prefix),
            "toggled header keeps the same prefix: {both_toggled}"
        );
        assert!(
            !both_toggled.contains('\n') && !both_toggled.contains('\r'),
            "toggled header stays a single line: {both_toggled}"
        );
        assert_eq!(
            both_toggled,
            settings_header_line(Some(&q), Some(&p), None, None),
            "deterministic toggled"
        );

        // Fallback branches stay byte-identical hotkey hints: no live CAS /
        // wireframe tokens leak into them.
        let quality_only = settings_header_line(Some(&q), None, None, None);
        let no_quality = settings_header_line(None, Some(&p), None, None);
        for fallback in [&quality_only, &no_quality] {
            assert!(
                !fallback.contains("| CAS "),
                "fallback branch must not show live CAS state: {fallback}"
            );
            assert!(
                !fallback.contains("| wireframe "),
                "fallback branch must not show live wireframe state: {fallback}"
            );
            assert!(
                !fallback.contains("| fog preset")
                    && !fallback.contains("| fog clear")
                    && !fallback.contains("| fog dense"),
                "fallback branch must not show live fog state: {fallback}"
            );
            assert!(
                !fallback.contains(" | CAS ")
                    && !fallback.contains(" | wireframe ")
                    && !fallback.contains(" | fog "),
                "fallback branch must not gain the live hotkey suffix: {fallback}"
            );
        }
    }

    #[test]
    fn settings_live_fov_text_clamps_and_formats() {
        assert_eq!(settings_live_fov_text(75.0), "FOV 75 deg");
        assert_eq!(settings_live_fov_text(60.0), "FOV 60 deg");
        assert_eq!(settings_live_fov_text(110.0), "FOV 110 deg");
        assert_eq!(settings_live_fov_text(30.0), "FOV 60 deg");
        assert_eq!(settings_live_fov_text(-10.0), "FOV 60 deg");
        assert_eq!(settings_live_fov_text(200.0), "FOV 110 deg");
        assert_eq!(settings_live_fov_text(f32::NAN), "FOV 75 deg");
        assert_eq!(settings_live_fov_text(f32::INFINITY), "FOV 75 deg");
        assert_eq!(settings_live_fov_text(f32::NEG_INFINITY), "FOV 75 deg");
        assert_eq!(settings_live_fov_text(72.6), "FOV 73 deg");
        let (min, default, max) = (
            std::hint::black_box(WORLD_FOV_MIN_DEG),
            std::hint::black_box(WORLD_FOV_DEFAULT_DEG),
            std::hint::black_box(WORLD_FOV_MAX_DEG),
        );
        assert!(
            min < default && default < max,
            "FOV bounds must bracket the default"
        );
        for fov in [-50.0_f32, 0.0, 75.0, 110.0, 500.0, f32::NAN] {
            let text = settings_live_fov_text(fov);
            assert!(!text.is_empty(), "non-empty FOV text");
            assert!(text.is_ascii(), "ASCII FOV text: {text}");
            assert!(
                !text.contains('\n') && !text.contains('\r'),
                "single-line FOV text: {text}"
            );
            assert_eq!(text, settings_live_fov_text(fov), "deterministic");
        }
    }

    #[test]
    fn settings_header_line_live_branch_includes_fov() {
        let q = QualitySettings::default();
        let mut p = PersistedSettings::default();
        let suffix = " | CAS off | wireframe off | fog preset | mute off | gizmos off";
        let both = settings_header_line(Some(&q), Some(&p), None, None);
        assert!(both.starts_with("Quality "), "starts with Quality: {both}");
        assert!(
            both.contains(" | FOV 75 deg | "),
            "live branch must include the live FOV segment: {both}"
        );
        assert!(
            both.contains(suffix),
            "live branch must include CAS/wireframe/fog state: {both}"
        );
        assert!(
            both.ends_with(suffix),
            "hotkey state must remain the header suffix: {both}"
        );
        assert_eq!(
            both.matches(" | FOV ").count(),
            1,
            "exactly one FOV segment: {both}"
        );
        assert!(
            !both.contains('\n') && !both.contains('\r'),
            "live branch stays a single line: {both}"
        );
        assert_eq!(
            both,
            settings_header_line(Some(&q), Some(&p), None, None),
            "deterministic"
        );

        p.world_fov_deg = 90.0;
        let fov_90 = settings_header_line(Some(&q), Some(&p), None, None);
        assert!(
            fov_90.contains(" | FOV 90 deg | "),
            "live branch tracks persisted FOV: {fov_90}"
        );

        p.world_fov_deg = 200.0;
        let fov_clamped = settings_header_line(Some(&q), Some(&p), None, None);
        assert!(
            fov_clamped.contains(" | FOV 110 deg | "),
            "live branch clamps high FOV: {fov_clamped}"
        );

        p.world_fov_deg = f32::NAN;
        let fov_nan = settings_header_line(Some(&q), Some(&p), None, None);
        assert!(
            fov_nan.contains(" | FOV 75 deg | "),
            "live branch falls back to default for non-finite FOV: {fov_nan}"
        );

        // Fallback branches stay byte-identical hotkey hints: no live FOV
        // token leaks into them.
        let quality_only = settings_header_line(Some(&q), None, None, None);
        let no_quality = settings_header_line(None, Some(&p), None, None);
        for fallback in [&quality_only, &no_quality] {
            assert!(
                !fallback.contains("FOV "),
                "fallback branch must not show live FOV state: {fallback}"
            );
        }
    }

    #[test]
    fn settings_live_audio_text_formats_mute_state() {
        assert_eq!(settings_live_audio_text(true), "mute on");
        assert_eq!(settings_live_audio_text(false), "mute off");
        for muted in [false, true] {
            let text = settings_live_audio_text(muted);
            assert!(!text.is_empty(), "non-empty audio text");
            assert!(text.is_ascii(), "ASCII audio text: {text}");
            assert!(
                !text.contains('\n') && !text.contains('\r'),
                "single-line audio text: {text}"
            );
            assert_eq!(text, text.trim(), "no leading/trailing spaces: {text}");
            assert_eq!(
                text,
                settings_live_audio_text(muted),
                "deterministic audio text"
            );
        }
    }

    #[test]
    fn settings_header_line_live_branch_includes_audio_state() {
        let q = QualitySettings::default();
        let p = PersistedSettings::default();
        let audio_muted = AudioSettings {
            muted: true,
            ..AudioSettings::default()
        };
        let audio_on = AudioSettings::default();

        // Missing audio resource: live branch still appends `mute off`, then
        // the trailing F8 gizmos segment (`gizmos off` when stats are absent).
        let missing = settings_header_line(Some(&q), Some(&p), None, None);
        assert!(
            missing.ends_with(" | mute off | gizmos off"),
            "missing audio: {missing}"
        );
        assert!(
            missing.contains(" | CAS off | wireframe off | fog preset | mute off | gizmos off"),
            "full hotkey+audio+gizmos suffix: {missing}"
        );
        assert_eq!(
            missing,
            settings_header_line(Some(&q), Some(&p), None, None),
            "deterministic missing-audio header"
        );

        // Muted audio resource: trailing `mute on`, exactly one mute segment.
        let muted = settings_header_line(Some(&q), Some(&p), Some(&audio_muted), None);
        assert!(
            muted.ends_with(" | mute on | gizmos off"),
            "muted audio: {muted}"
        );
        assert_eq!(
            muted.matches(" | mute ").count(),
            1,
            "exactly one mute segment: {muted}"
        );
        assert!(
            !muted.contains('\n') && !muted.contains('\r'),
            "muted header stays a single line: {muted}"
        );
        assert_eq!(
            muted,
            settings_header_line(Some(&q), Some(&p), Some(&audio_muted), None),
            "deterministic muted header"
        );

        // Unmuted audio resource: trailing `mute off`.
        let unmuted = settings_header_line(Some(&q), Some(&p), Some(&audio_on), None);
        assert!(
            unmuted.ends_with(" | mute off | gizmos off"),
            "unmuted audio: {unmuted}"
        );
        assert_eq!(
            unmuted.matches(" | mute ").count(),
            1,
            "exactly one mute segment: {unmuted}"
        );
        assert_eq!(unmuted, missing, "unmuted matches missing audio");

        // Fallback branches ignore audio entirely and stay byte-identical to
        // the old 2-line fallback strings.
        let quality_only_expected = settings_header_line(Some(&q), None, None, None);
        let no_quality_expected = settings_header_line(None, Some(&p), None, None);
        for (fallback, expected) in [
            (
                settings_header_line(Some(&q), None, Some(&audio_muted), None),
                quality_only_expected.as_str(),
            ),
            (
                settings_header_line(None, Some(&p), Some(&audio_muted), None),
                no_quality_expected.as_str(),
            ),
        ] {
            assert_eq!(
                fallback, expected,
                "fallback branch must ignore audio settings"
            );
            assert!(
                !fallback.contains(" | mute "),
                "fallback branch must not show live mute state: {fallback}"
            );
        }
        assert!(
            !quality_only_expected.contains(" | mute ")
                && !no_quality_expected.contains(" | mute "),
            "fallback branches must not show mute state"
        );
        assert_eq!(
            settings_header_line(Some(&q), None, Some(&audio_muted), None),
            settings_header_line(Some(&q), None, None, None),
            "quality-only fallback byte-identical with audio resource"
        );
        assert_eq!(
            settings_header_line(None, Some(&p), Some(&audio_muted), None),
            settings_header_line(None, Some(&p), None, None),
            "no-quality fallback byte-identical with audio resource"
        );
    }

    #[test]
    fn settings_live_debug_text_formats_gizmos_state() {
        assert_eq!(settings_live_debug_text(true), "gizmos on");
        assert_eq!(settings_live_debug_text(false), "gizmos off");
        for gizmos in [false, true] {
            let text = settings_live_debug_text(gizmos);
            assert!(!text.is_empty(), "non-empty debug text");
            assert!(text.is_ascii(), "ASCII debug text: {text}");
            assert!(
                !text.contains('\n') && !text.contains('\r'),
                "single-line debug text: {text}"
            );
            assert_eq!(text, text.trim(), "no leading/trailing spaces: {text}");
            assert_eq!(
                text,
                settings_live_debug_text(gizmos),
                "deterministic debug text"
            );
        }
    }

    #[test]
    fn settings_header_line_live_branch_includes_debug_gizmos_state() {
        let q = QualitySettings::default();
        let p = PersistedSettings::default();
        let audio_muted = AudioSettings {
            muted: true,
            ..AudioSettings::default()
        };
        let stats_on = AudioStats {
            debug_gizmos: true,
            ..Default::default()
        };
        let stats_off = AudioStats::default();

        // Missing audio and stats resources: trailing `mute off | gizmos off`.
        let none = settings_header_line(Some(&q), Some(&p), None, None);
        assert!(
            none.ends_with(" | mute off | gizmos off"),
            "missing audio and stats: {none}"
        );
        assert!(
            none.contains(" | CAS off | wireframe off | fog preset | mute off | gizmos off"),
            "full hotkey+audio+gizmos suffix: {none}"
        );
        assert_eq!(
            none,
            settings_header_line(Some(&q), Some(&p), None, None),
            "deterministic missing-resource header"
        );

        // Muted audio + F8 gizmos on: trailing `mute on | gizmos on`, exactly
        // one gizmos segment, single line.
        let both_on = settings_header_line(Some(&q), Some(&p), Some(&audio_muted), Some(&stats_on));
        assert!(
            both_on.ends_with(" | mute on | gizmos on"),
            "muted audio with gizmos: {both_on}"
        );
        assert_eq!(
            both_on.matches(" | gizmos ").count(),
            1,
            "exactly one gizmos segment: {both_on}"
        );
        assert!(
            !both_on.contains('\n') && !both_on.contains('\r'),
            "gizmos header stays a single line: {both_on}"
        );
        assert_eq!(
            both_on,
            settings_header_line(Some(&q), Some(&p), Some(&audio_muted), Some(&stats_on)),
            "deterministic gizmos header"
        );

        // Default stats (debug_gizmos = false) with muted audio.
        let stats_default_off =
            settings_header_line(Some(&q), Some(&p), Some(&audio_muted), Some(&stats_off));
        assert!(
            stats_default_off.ends_with(" | mute on | gizmos off"),
            "muted audio with default stats: {stats_default_off}"
        );
        assert_eq!(
            stats_default_off.matches(" | gizmos ").count(),
            1,
            "exactly one gizmos segment: {stats_default_off}"
        );

        // Gizmos on with missing audio: trailing `mute off | gizmos on`.
        let gizmos_no_audio = settings_header_line(Some(&q), Some(&p), None, Some(&stats_on));
        assert!(
            gizmos_no_audio.ends_with(" | mute off | gizmos on"),
            "missing audio with gizmos: {gizmos_no_audio}"
        );
        assert_eq!(
            gizmos_no_audio.matches(" | gizmos ").count(),
            1,
            "exactly one gizmos segment: {gizmos_no_audio}"
        );

        // Fallback branches ignore stats entirely and stay byte-identical to
        // the old 2-line fallback strings.
        let quality_only_expected = settings_header_line(Some(&q), None, None, None);
        let no_quality_expected = settings_header_line(None, Some(&p), None, None);
        for (fallback, expected) in [
            (
                settings_header_line(Some(&q), None, Some(&audio_muted), Some(&stats_on)),
                quality_only_expected.as_str(),
            ),
            (
                settings_header_line(None, Some(&p), Some(&audio_muted), Some(&stats_on)),
                no_quality_expected.as_str(),
            ),
        ] {
            assert_eq!(
                fallback, expected,
                "fallback branch must ignore stats and audio"
            );
            assert!(
                !fallback.contains(" | mute ") && !fallback.contains(" | gizmos "),
                "fallback branch must not show live mute or gizmos state: {fallback}"
            );
        }
        assert!(
            !quality_only_expected.contains(" | mute ")
                && !quality_only_expected.contains(" | gizmos ")
                && !no_quality_expected.contains(" | mute ")
                && !no_quality_expected.contains(" | gizmos "),
            "fallback branches must not show mute or gizmos state"
        );
        assert!(
            !quality_only_expected.contains("gizmos ") && !no_quality_expected.contains("gizmos "),
            "fallback branches must not contain any gizmos token"
        );
    }
}
