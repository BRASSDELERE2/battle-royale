# Battle Royale (voxel)

A first-person voxel battle royale in Rust with Bevy 0.20. Twenty players
drop onto a static voxel map, loot hitscan weapons, and fight while a zone
shrinks every 90 seconds. Movement is Apex-style — sprint, slide, slide-jump,
mantle, air-strafe — plus a grapple gun everyone carries. No building.

The hard constraint is hardware. This targets integrated graphics (Intel
UHD 620 / Vega 8 class, Vulkan 1.1), 2 cores / 4 threads, 4 GB RAM, 720p at
60 FPS. Everything below (greedy chunk meshing, baked lighting, fixed-tick
simulation, quantized snapshots) follows from that.

Status: playable locally against the authoritative server, and the sim runs
headless with bots. It is not yet tuned or measured on the actual low-end
target GPU — see [Performance](#performance) for what is and isn't known.

## Quick start

You need Rust 1.97.1 or newer (stable works; we build with 1.100) and a
Vulkan driver. On Linux, Mesa's RADV/ANV drivers are fine. `WGPU_BACKEND=gl`
forces the OpenGL fallback if Vulkan isn't available.

```sh
cargo test                       # workspace test suites (shared/server/client/tools)
cargo run -p server -- --bots 4 --seconds 10   # headless sim, no window
```

To play, run the server in one terminal and the client in another:

```sh
cargo run -p server              # UDP 0.0.0.0:7777
cargo run -p client              # windowed, connects to 127.0.0.1:7777
```

Map tooling (headless, no GPU needed):

```sh
cargo run -p tools -- mapcheck --active procedural  # validate the live generated map
cargo run -p tools -- mapbench --json large400      # draw-call/BRMP-size estimates
```

Click the window to capture the mouse. The client spawns you at the same
plateau the server assigns spawn #0, so in the normal case there is nothing
to reconcile at join.

The UDP server starts with 5 live bots in the lobby by default
(`BR_BOTS=0` disables, up to 19; `BOT_SEED` seeds their AI). They ready
up immediately, so Play starts a countdown into a populated match —
bots move, grapple, shoot and reload like anyone else, and render as
the usual remote characters. For the pretty world, add
`BR_MAP=procedural` to both processes (lakes, river, trees, clouds),
or `BR_MAP=large400` for the 400 m upscaled map (1600^2 voxels, slower
startup). Bots pick up loot they walk over and equip it.

Headless bots are the fastest way to sanity-check the sim. They run the
real server code with 75 ms of simulated latency each way, fire at each
other through the lag-compensation path, try grapples, and print a
positions hash. Two runs with the same seed print the same hash.

### Controls

| Input | Action |
|---|---|
| `W A S D` + mouse | move, look |
| `Space` | jump (while sliding: slide-jump) |
| `Shift` | sprint |
| `C` | slide |
| Right mouse or `F` | grapple (hold) |
| Left mouse / gamepad RT | fire (automatic weapons also fire while held since #1151; semi-auto fires on press only) |
| `R` | reload (server-synced per-weapon timer; running a magazine dry auto-reloads; manual reload is ignored while dead since #1128 and an in-flight reload timer is cancelled on death since #1132) |
| `F1` | netcode debug overlay (gameplay only — ignored while any menu screen is open since #1149) |
| `F2` / `F3` / `F4` | quality preset / anti-aliasing mode / sharpening |
| `F5` / `F6` | wireframe / fog |
| `F7` | mute toggle |
| `F8` | audio debug gizmos |
| `F10` | hide/show the whole HUD (clean screenshots; gameplay only — ignored while any menu screen is open since #1153) |
| `F11` | toggle fullscreen/windowed on every screen (reapplies the persisted window mode and resolution immediately and saves settings) |
| `F12` | numbered screenshot to `screenshots/shot_NNNN.png` |
| `H` | help overlay (gameplay only — ignored while any menu screen is open since #1145) |

Pressing `Esc` mid-match unlocks the cursor, and the next left click
recaptures it. With a controller connected, selecting Play on the menu
captures the pointer automatically, and pressing gamepad South (A) in
gameplay recaptures it after `Esc` (holding a stick or button never
recaptures; only an explicit click or South/A press does). While the cursor
is unlocked during a live match, with the
local player alive and the HUD shown, a capture HUD hint appears: keyboard/
mouse-only setups see `CLICK TO CAPTURE MOUSE`, while a connected
controller (#1116) sees `CLICK OR PRESS A TO CAPTURE MOUSE` via
`resume_hint_text` (11 chars longer, single-line deterministic; `update_resume_hint`
reads `Query<&Gamepad>` and only rewrites the `Text` when the label actually
changes, so steady-state frames do no string allocation, and an empty query
keeps the keyboard label). While visible its warm amber `[1.0, 0.88, 0.45]`
colour gently breathes its alpha between 0.65 and 1.0 at 3.0 rad/s
(non-finite time rests at full opacity); since #1176 the runtime uses the
cubic-smoothstep-eased `resume_hint_alpha_eased` / `resume_hint_color_eased`
(zero slope at crest/trough, faster shoulders, matching legacy at
crest/trough/crossings), and it stays hidden when the
cursor is captured, the player is dead, the match is not live, a menu is
open, or the F10 HUD toggle is off (visibility rules unchanged; since #1153
the F10 toggle itself is gated to gameplay, so a menu-open F10 press no
longer flips `hud.hud_hidden` for after the menu closes).

In-match, a controller can open the scoreboard and toggle the help overlay
too (#1118): holding gamepad Select shows the scoreboard alongside keyboard
Tab (`scoreboard_view_held(tab_held, pad_select_held) == (tab_held ||
pad_select_held)`, OR, never cancels), and a gamepad Start just-pressed
toggles the help overlay alongside the rebindable help key
(`help_toggle_requested(key_help, pad_start) == (key_help || pad_start)`,
OR). Both feed the unchanged `scoreboard_visible` live-match rule and help
overlay state. The Controls screen lists them (#1120) as `Gamepad info:
Select: scoreboard / Start: help`, so controller players can discover the
hold-Select scoreboard and Start help toggle in-game, and its pointer line
now reads `Mouse: click to lock / Esc to unlock  |  Gamepad: A locks`
(#1126, see below). The in-game help
overlay itself now lists the controller bindings too (#1124): the 7-line
`help_overlay_text` keeps lines 0-3 (keyboard/mouse and utility keys) and
the final `gfx:` line unchanged and inserts two fixed gamepad lines
immediately before `gfx:`: `pad: LeftStick move  RightStick look  RT fire
  LT grapple  LB sprint  A jump  B slide  X reload  Y pick up` and `pad:
D-pad Left/Right cycle weapons  Select scoreboard  Start help`. Since
#1157 the gamepad labels match the actual `game.rs` bindings
(`RightTrigger`=RT fire, `LeftTrigger`=LT grapple, `LeftTrigger2`=LB
sprint; the line previously mislabeled them `RB fire  LB grapple  LT
sprint`; see the #1157 entry below), and since #1151 holding gamepad RT
also sustains automatic fire for automatic weapons (semi-auto still fires
only on press; see the #1151 entry below). Since
#1139 its pointer line starts `click: lock mouse (or pad A)  Esc:
unlock`, so controller players see that gamepad South (A) also
locks/recaptures the pointer; the rest of line 3 and lines 0-2/4-6 are
unchanged (still 7 lines). Since #1145 the help toggle itself is gated to
gameplay: `update_hud` uses `help_toggle_in_game(key_help, pad_start,
menu_open) == (!menu_open && help_toggle_requested(key_help, pad_start))`
(~line 3361), so H or gamepad Start pressed while any menu screen is open
no longer invisibly flips `hud.help_visible`; existing visibility is
preserved while the menu is open and restored as-is on close. See the
#1145 entry below. Since #1149 the rebindable debug key toggle (default F1)
is gated the same way: `update_hud` uses `debug_toggle_in_game(key_debug,
menu_open) == (!menu_open && key_debug)` (~line 3380), so pressing the
debug key while any menu screen is open no longer invisibly flips
`hud.debug_visible`; existing visibility is preserved across menu
open/close. See the #1149 entry below. Since #1153 the F10 clean-screenshot
HUD toggle is gated the same way: `update_hud` uses
`hud_toggle_in_game(keys.just_pressed(KeyCode::F10), menu_open) ==
(!menu_open && key_f10)` (~line 3405), with `menu_open` moved above the F10
block (~lines 8485-8487), so pressing F10 while any menu screen is open no
longer invisibly flips `hud.hud_hidden`; existing hidden state is preserved
while the menu is open and restored as-is on close. See the #1153 entry
below.

Keys live in a `KeyBindings` resource in `crates/client/src/game.rs`, so
rebinding means editing one struct's `Default` impl. Gamepad input is
polled for movement/sticks/buttons where a pad is present.

Gamepad right-stick look is gated exactly like mouse look and the mouse
wheel: it only rotates the camera while the pointer is locked in gameplay
with no menu screen up (`gamepad_look_allowed(cursor_locked, menu_hidden)`
returns `cursor_locked && menu_hidden`), so a connected controller cannot
turn the view behind the main menu/settings/controls screens or after `Esc`
frees the cursor; gamepad movement and fire in `fixed_tick` were already
gated the same way. The per-frame signed `(dyaw, dpitch)` delta comes from
the pure guarded `gamepad_look_delta(rx, ry, dt, allowed)` helper at
`GAMEPAD_LOOK_RAD_PER_S = 2.4` rad/s (full stick deflection after the 0.15
deadzone): returns `(0.0, 0.0)` exactly when `allowed` is false, any input
is non-finite or `dt` is not positive, else `(-rx * GAMEPAD_LOOK_RAD_PER_S
* dt, ry * GAMEPAD_LOOK_RAD_PER_S * dt)` (Bevy convention: rx right looks
right and decreases yaw, ry up looks up and increases pitch). Examples:
`(1.0, 0.0, 0.5, true)` -> `(-1.2, 0.0)`, `(0.0, 1.0, 0.5, true)` ->
`(0.0, 1.2)`, `(0.0, -0.5, 0.25, true)` -> `(0.0, -0.3)`, `(0.5, 0.5, 0.1,
true)` -> `(-0.12, 0.12)`; disabled, zero stick, `dt <= 0` or non-finite
inputs give `(0.0, 0.0)`. In `camera_input` the gate is
`gamepad_look_allowed(cam.locked, menu.screen == MenuScreen::Hidden)`; when
allowed and a pad is present it deadzones `RightStickX`/`RightStickY`,
calls `gamepad_look_delta(rx, ry, dt, true)`, adds to `cam.yaw`, clamps
pitch to `-1.45..=1.45`, and yaw still goes through the unchanged
`wrap_yaw`. Tests `gamepad_look_allowed_requires_lock_and_hidden_menu`
(truth table) and `gamepad_look_delta_guards_signs_and_when_allowed`
(signs/samples, guards, 100-sample bounds sweep, bit-determinism) added;
1050 tests at merge (1048 baseline + 2).

Gamepad gameplay actions (#1099): besides movement/sticks/fire/jump/slide/
grapple/sprint, a connected controller can now reload, pick up floor loot
and cycle owned weapons in `fixed_tick`. Three documented public pure
helpers right after `gamepad_look_delta` in `crates/client/src/game.rs`:
`reload_input_pressed(key_reload, pad_reload, menu_open) -> bool` returns
`!menu_open && (key_reload || pad_reload)` (keyboard `R` or gamepad West,
X on Xbox; any open menu screen suppresses both),
`interact_input_pressed(key_interact, pad_interact) -> bool` returns
`key_interact || pad_interact` (keyboard `E` or gamepad North, Y on Xbox;
the caller keeps its existing `can_interact` gate: menu hidden and player
alive), and `gamepad_weapon_cycle_steps(prev_pressed, next_pressed) -> i32`
returns `next_pressed as i32 - prev_pressed as i32` (`+1` D-pad Right
next, `-1` D-pad Left previous, `0` when neither or both edges arrive).
In `fixed_tick` reload reads `GamepadButton::West` and keeps the
ammo-below-mag / not-reloading guards (since #1128 folded together with
the alive requirement into `manual_reload_allowed`, since #1132 an
in-flight reload timer is cancelled on death via `reloading_after_death`,
and since #1143 that death cancel is silent via `reload_audio_transition`;
see below), `local.reloading = weapon.reload_s`,
`ReliableClientEvent::Reload`, auto-reload and audio unchanged; pickup
reads `GamepadButton::North` inside `can_interact` with the same
nearest-loot/range check, `PickupLoot` send and `[E] Pick up ...` HUD
prompt; weapon cycle computes D-pad Left/Right through the helper, always
drains the wheel pending count (`wheel_steps = std::mem::take(&mut
scroll.pending)`), gives non-zero D-pad steps precedence over wheel steps
and feeds the existing `can_interact && steps != 0` block so cycling stays
one slot step per fixed tick via `cycle_weapon_index`, optimistic
`equip_weapon_locally`, `SfxEvent::Equip` and the `SwitchWeapon` request
(the else branch still clears stale `scroll.pending`); D-pad edges are
ignored in menus and death through `can_interact`. Keyboard, mouse and
wheel behaviour is unchanged, and the #1099 Controls screen line was
not edited (it still listed sticks move/look, RB fire tap, LB grapple, LT
sprint, A jump, B slide; those mislabeled gamepad labels and the stale
`(tap)` note were later corrected to RT fire / LT grapple / LB sprint in
#1159, and the fixed gamepad actions line arrived in #1103 below). Module header and `fixed_tick` comments updated;
tests `gamepad_action_helpers_combine_key_and_pad_edges` (reload truth
table, all menu-open cases false; pickup OR table; determinism) and
`gamepad_weapon_cycle_steps_direction_and_cancel` (none/prev/next/both
cancel, signs, `cycle_weapon_index` wrap) added; 1054 tests at merge (1052
baseline + 2).

Controls screen gamepad actions line (#1103): PR #1099's controller
actions (West/X reload, North/Y loot pickup, D-pad Left/Right weapon
cycle) were added to `fixed_tick` but not listed on the Controls screen,
so controller players could not discover them in-game. `controls_lines`
in `crates/client/src/menu.rs` (~lines 207-230) now returns 17 lines: one
new entry immediately after the existing gamepad line (~line 225) and
before the `In-game keys:` line (~line 227) reads `Gamepad actions: X
reload / Y pick up / D-pad Left/Right cycle weapons` (~line 226). The
existing gamepad line (`Gamepad: LeftStick move / RightStick look / RB
fire (tap) / LB grapple / LT sprint / A jump / B slide`) is kept verbatim
at this merge (its mislabeled labels and stale `(tap)` note were later
corrected to `RT fire / LT grapple / LB sprint` in #1159; see the #1159
entry below) and all other entries/order are unchanged. Its doc comment (~lines
198-206) now lists the fixed gamepad gameplay actions matching `game.rs`
(X reload, Y loot pickup, D-pad Left/Right weapon cycle) alongside the
fixed in-game graphics/screenshot hotkeys, keeping the fixed-order,
deterministic, one-entry-per-line (never empty) and read-only (no
rebinding UI yet) notes. The Controls panel renders
`controls_lines(&bindings).join("\n")` (~line 2931) inside the auto-sized
`panel_node()` flex column, so the 17th line renders without layout
changes or clipping. No gameplay behavior changed (`game.rs` untouched).
Test `controls_lines_document_gamepad_actions` (~line 4340) checks the
default tokens (`Gamepad actions:`, `X reload`, `Y pick up`, `D-pad
Left/Right cycle weapons`), determinism, and that custom keyboard
bindings leave the fixed gamepad actions line exact-unchanged; existing
tests `controls_lines_lists_every_binding`,
`controls_lines_document_gamepad_mapping`,
`controls_lines_document_f12_screenshot` and
`controls_lines_document_wheel_and_graphics_hotkeys` pass unchanged;
1057 tests at merge (1056 baseline + 1).

Gamepad menu navigation (#1108): controller players could already move,
look, fire and use gameplay actions in-match, but the main
menu/Settings/Credits/Controls screens ignored the controller because
`menu_keyboard` in `crates/client/src/menu.rs` only handled keyboard keys.
Gamepad input is now wired into the same navigation/activation path via
three documented public pure helpers right after `action_for` (~lines
906-928): `menu_gamepad_nav_delta(up, down) -> i32` = `down as i32 - up
as i32` (Up = -1, Down = +1; neither or both = 0, opposites cancel in the
same frame), `menu_gamepad_adjust(left, right) -> i32` = `right as i32 -
left as i32` (Left = -1, Right = +1; neither or both = 0), and
`menu_selection_after_nav(selected, count, delta) -> usize`: `count == 0`
returns 0, else `(selected as i64 + delta as i64).rem_euclid(count as
i64) as usize`, so up from row 0 wraps to the last row and down from the
last row wraps to 0 (values: `(2, 5, 0) -> 2`, `(0, 5, -1) -> 4`, `(4,
5, 1) -> 0`, `(0, 5, 7) -> 2`, `(3, 5, -9) -> 4`, `(1, 5, -11) -> 0`,
empty count -> 0; deterministic and pure). `menu_keyboard` (~lines
930-1025) now takes `gamepads: Query<&Gamepad>` (Bevy 0.20.1; headless/
test Apps without a gamepad entity simply see `None`) and samples
per-frame `just_pressed` edges: DPadUp -> `pad_up`, DPadDown -> `pad_down`,
DPadLeft -> `pad_left`, DPadRight -> `pad_right`, South (Xbox A) ->
`pad_confirm`, East (Xbox B) -> `pad_back`. Selection combines keyboard
and pad: `nav_up = ArrowUp || pad_up`, `nav_down = ArrowDown || pad_down`,
`menu.selected = menu_selection_after_nav(menu.selected, count,
menu_gamepad_nav_delta(nav_up, nav_down))`; D-pad Up/Down moves the
selection with wrap and the hover tick is unchanged
(`menu_nav_tick_needed(before, menu.selected)` -> one `UiHover` on
selection change). Back: `(Escape || pad_back) && menu.screen !=
MenuScreen::Main` sets `pending.0 = Some(MenuAction::Back)` and returns,
so East/B backs out of non-Main screens (no-op on Main, like Escape).
Confirm: `Enter || Space || pad_confirm` runs `action_for(screen,
selected, 1)` into `pending.0` and counts as `clicked` when the action is
`Some`, so South/A activates like Enter across Main Play/Settings/Credits/
Controls/Quit, Settings value +1 and Back rows. Adjust: the keyboard
ArrowRight/ArrowLeft blocks are unchanged here (since #1155 both are gated
by `menu_arrow_row_allowed(menu.screen, menu.selected)`, which allows
Settings value rows 0..=12 only and leaves Main/Credits/Controls arrow
activation on every row unchanged, so keyboard arrows no longer fire
Reset 13 or Back 14); then `pad_adj =
menu_gamepad_adjust(pad_left, pad_right)`; since #1135 the pad branch is
gated by `gamepad_adjust_allowed(menu.screen)` (true only for
`MenuScreen::Settings`), and since #1137 also by
`gamepad_adjust_row_allowed(menu.screen, menu.selected)` (Settings value
rows 0..=10 only; since #1140 rows 0..=12 with UI volume at 11 and
Ambience volume at 12, while Reset 13 and Back 14 stay blocked), so when
`pad_adj != 0 && gamepad_adjust_row_allowed(menu.screen, menu.selected)`
it resolves
`action_for(screen, selected, pad_adj)` into `pending.0` and sets
`clicked` when `Some`: D-pad Left/Right adjusts Settings value rows by
-1/+1 (both cancel) with at most one `UiClick` per frame via the shared
`clicked` flag, never fires Reset (row 13) or Back (row 14) from D-pad
Left/Right (those require explicit A/South confirm, or B/Esc for Back),
and on Main, Credits, Controls and Hidden it does nothing (never
activates Main rows or triggers Back; South/A still activates on every
screen, and keyboard ArrowLeft/ArrowRight still activate Main rows and
adjust Settings value rows only -- since #1155 guarded by
`menu_arrow_row_allowed` so keyboard arrows also skip Reset 13 and Back
14). Hover/click audio semantics are shared and unchanged:
one `UiHover` on selection change, one `UiClick` per frame only when an
activation resolves to a real `MenuAction`, and Back/up-down stay
silent/ticks-only as before. The Controls screen gained its 18th line
(see #1103 notes above): `controls_lines` (~lines 212-236) inserts
`Gamepad menus: D-pad navigate / Left-Right adjust / A select / B back`
(~line 232) immediately after the `Gamepad actions:` line and before
`In-game keys:`; its doc comment (~lines 202-211) mentions gamepad menu
navigation, and all existing lines/tests are unchanged. Module header and
`menu_keyboard` docs (~lines 930-940) list the keyboard+gamepad mapping.
Tests `menu_gamepad_nav_helpers_wrap_and_cancel` (~line 6787: nav/adjust
truth tables, wrap/empty count/negative/large deltas, composed example,
determinism) and `controls_lines_document_gamepad_menu_navigation`
(~line 4435: exact line/tokens, ordering after `Gamepad actions:` and
before `In-game keys:`, custom keyboard bindings leave the fixed line
unchanged, determinism) added; existing tests (`keyboard_tick_app`,
`menu_keyboard_nav_ticks_on_selection_change`,
`menu_keyboard_activation_plays_ui_click`,
`menu_nav_tick_needed_only_when_selection_changes`, controls_lines tests)
pass unchanged; 1063 tests at merge (1061 baseline + 2).

Low-shield bar pulse urgency (#1110): `hud.rs` adds public
`SHIELD_LOW_PULSE_URGENT_RAD_PER_S: f32 = 9.0` right after the unchanged
private `SHIELD_PULSE_RAD_PER_S = 6.0` (base 6.0 rad/s at the
`SHIELD_LOW_FRAC` 0.25 threshold, ~1.05 s cycle; urgent 9.0 rad/s near
empty shield, ~0.70 s cycle, 50% faster), in step with the accelerating
low-health vignette pulse (#1097: 5.0 -> 7.5 rad/s), health bar/readout
pulse (#1101: 6.0 -> 9.0 rad/s) and LowHealth audio warning cadence
(#1093). Documented public pure
`shield_low_pulse_rate_rad_per_s(shield_frac) -> f32` right after
`health_low_pulse_rate_rad_per_s` (~line 3432): non-finite input,
`shield_frac <= 0.0` (`0.0`, `-0.1`) or `shield_frac > SHIELD_LOW_FRAC`
(`low + 0.01`, `0.5`, `1.0`) returns `SHIELD_PULSE_RAD_PER_S` (6.0
exactly, neutral fallback); the low band guard is `0.0 < f <=
SHIELD_LOW_FRAC` (inclusive at the threshold, where depth is zero,
unlike the strict `>=` exclusion in `health_low_pulse_rate_rad_per_s`);
else `d = 1.0 - (shield_frac / SHIELD_LOW_FRAC).clamp(0.0, 1.0)`, cubic
smoothstep depth `s = d * d * (3.0 - 2.0 * d)` and returns `6.0 + (9.0 -
6.0) * s` (`6.0 + 3.0 * s`). Values: `0.75 * SHIELD_LOW_FRAC` (d = 0.25,
s = 0.15625) -> 6.46875, `0.5 * SHIELD_LOW_FRAC` -> 7.5, `0.25 *
SHIELD_LOW_FRAC` (d = 0.75, s = 0.84375) -> 8.53125, near empty `0.01 *
SHIELD_LOW_FRAC` -> ~8.9991, threshold `SHIELD_LOW_FRAC` -> 6.0; bounded
`6.0..=9.0`, non-increasing as `shield_frac` rises (faster as shield
falls), continuous at the threshold from below, finite, deterministic
and pure. Public `shield_fill_color_urgent_at(shield_frac, shield_flash,
t)` right after `shield_fill_color_at` (~line 6918) normalizes
`shield_flash` identically (non-finite -> 0.0, clamp 0..=1); while it
exceeds `SHIELD_FLASH_TINT_MIN` (0.05) returns `shield_flash_tint_at(t)`
unchanged (fresh shield-hit flash pulse stays at 10 rad/s, not
urgency-warped); else mirrors `shield_fill_color` (non-finite fraction
-> 1.0, finite clamp 0..=1; `f <= 0.0 || f > SHIELD_LOW_FRAC` ->
`SHIELD_COLOR`; low band pulses sRGB per channel `SHIELD_LOW_COLOR`
`(0.20, 0.50, 0.95)` -> `SHIELD_LOW_PULSE_COLOR` `(0.55, 0.84, 1.0)`
with `s = 0.5 + 0.5 * sin(t * shield_low_pulse_rate_rad_per_s(f))`),
alpha 1.0. Identical to `shield_fill_color_at` outside the low band, at
the threshold, for non-finite inputs and at `t = 0`; at the legacy base
crest time `PI / 12` deep/mid low shield differs by >1e-3 due to the
faster phase shift; flash branch parity, palette and opacity bounds
unchanged; deterministic. Runtime `update_hud` (~line 8761) wires `let
shield_color = shield_fill_color_urgent_at(sh_frac, sh_flash, t);` in
place of `shield_fill_color_at(...)` with its comment updated for the
6.0 -> 9.0 rad/s acceleration and unchanged 10 rad/s flash pulse; the
old static-tempo `shield_fill_color_at` keeps its unchanged
body/signature now marked `#[allow(dead_code)]` as a compatibility
helper, and `shield_fill_color` / `shield_flash_tint_at` are unchanged.
Module header, `SHIELD_LOW_FRAC`, `SHIELD_LOW_PULSE_COLOR`,
`SHIELD_FLASH_PULSE_COLOR`, `SHIELD_FLASH_TINT_MIN` and
`SHIELD_PULSE_RAD_PER_S` docs updated. Tests
`shield_low_pulse_rate_eases_with_urgency` (~line 24805) and
`shield_fill_color_urgent_matches_base_and_pulses_faster_when_low`
(~line 24864) added (existing shield tests `shield_fill_color_*`,
`shield_flash_tint_at_*`, `shield_fill_color_at_*` and
`shield_ghost_bar_mirrors_health_ghost` pass unchanged; 1065 tests at
merge: 1063 baseline + 2).

Gamepad reload hint in the HUD (#1112): PR #1099 added gamepad West (Xbox
X) manual reload, but the HUD ammo subline reload reminder still showed
only `| R: RELOAD` for keyboard, unlike the loot pickup prompt which shows
`[E / Y]` when a controller is connected (#1106). `crates/client/src/hud.rs`
adds public pure `ammo_reload_hint_for(live, reloading, low_ammo, alive,
gamepad_connected) -> &'static str` (~line 7220) right after the unchanged
`ammo_reload_hint` (~line 7205): it delegates the guard to
`ammo_reload_hint(live, reloading, low_ammo, alive)` and returns that
`base` unchanged when it is empty (not live, dead, already reloading or
magazine not low -> `""` for both input devices); otherwise a connected
controller (`gamepad_connected`) gets `" | R / X: RELOAD"` and
keyboard-only setups keep the exact legacy `" | R: RELOAD"`. The pad hint
is 4 chars longer (`" / X"`); both are single-line deterministic ASCII.
Runtime `update_hud` (~line 8191) adds an explicit `use
bevy::input::gamepad::Gamepad;` import (~line 741), a read-only `gamepads:
Query<&Gamepad>` parameter right after `audio_stats` (~line 8209; the
existing `#[allow(clippy::too_many_arguments, clippy::type_complexity)]`
is kept), computes `let gamepad_connected = gamepads.iter().next().is_some();`
(~line 8951) once before the ammo-subline refresh closure, and calls
`ammo_reload_hint_for(local.lobby_state == 2, local.reloading > 0.0,
low_ammo, local.state.alive, gamepad_connected)` (~line 8962) in place of
`ammo_reload_hint`; headless/test Apps without a gamepad entity see an
empty query and keep the unchanged keyboard hint. Everything else in the
ammo subline/refresh logic and the legacy keyboard-only `ammo_reload_hint`
is unchanged (its module header ammo bullet ~lines 150-156 and the
`update_hud` comment ~lines 8946-8950 document both forms). Test
`ammo_reload_hint_for_shows_gamepad_x_only_when_connected` (~line 24284)
added alongside the unchanged
`ammo_reload_hint_only_live_alive_low_not_reloading` (~line 24246): the
active condition returns `" | R: RELOAD"` equal to `ammo_reload_hint`
without a pad and `" | R / X: RELOAD"` with one (differs, contains `X`),
both deterministic; all four inactive cases return `""` for both pad
states and equal `ammo_reload_hint`; `pad == key + 4` chars and both are
single-line ASCII. 1066 tests at merge (1065 baseline + 1).

Automatic gamepad pointer capture (#1114): after #1108 added gamepad menu
navigation, a controller-only player could select Play with South (A), but
the cursor stayed free and `cam.locked` stayed false, so gamepad look (gated
via `gamepad_look_allowed(cam.locked, menu_hidden)` from #1095) and fire
(gated on `cam.locked` in `fixed_tick`) did not work until the player
clicked the mouse. `crates/client/src/game.rs` adds documented public pure
`pointer_capture_requested(menu_hidden, cursor_locked, mouse_left_click,
entered_gameplay_with_pad, pad_confirm) -> bool` (~line 2396, right before
`gamepad_look_delta`): returns `menu_hidden && !cursor_locked &&
(mouse_left_click || entered_gameplay_with_pad || pad_confirm)`. Pointer
lock only engages while the menu is hidden and the cursor is currently
unlocked; given that gate, capture is requested by any one of: mouse left
click (existing behavior unchanged), `entered_gameplay_with_pad` (the
one-frame edge where the menu transitions from a screen to hidden while a
gamepad is connected, so controller-only Play activation locks without a
mouse click), or `pad_confirm` (a gamepad South/A just-pressed edge in
gameplay, letting a controller recapture after `Esc` freed the cursor). A
stick/button hold alone never requests capture, so `Esc` stays effective
until an explicit mouse click or gamepad South press (and a menu transition
only captures with a gamepad connected). Pure and deterministic. Runtime
wiring in `camera_input` (~lines 6035-6077): adds `mut menu_was_hidden:
Local<bool>`; before the windows loop it computes `menu_hidden =
menu.screen == MenuScreen::Hidden`, `pad = gamepads.iter().next()`,
`pad_connected = pad.is_some()`, `pad_confirm =
pad.is_some_and(|p| p.just_pressed(GamepadButton::South))`,
`entered_gameplay_with_pad = menu_hidden && !*menu_was_hidden &&
pad_connected`, then updates `*menu_was_hidden = menu_hidden`. The window
loop keeps the `Esc` unlock first and unchanged
(`keys.just_pressed(KeyCode::Escape) && cam.locked` unlocks,
`CursorGrabMode::None`, cursor visible); otherwise
`pointer_capture_requested(menu_hidden, cam.locked,
mouse.just_pressed(MouseButton::Left), entered_gameplay_with_pad,
pad_confirm)` sets `cam.locked = true`, `cursor.grab_mode =
CursorGrabMode::Locked` and `cursor.visible = false` (identical grab/visible
writes to before). Mouse look, mouse wheel, the
`gamepad_look_allowed(cam.locked, menu.screen == MenuScreen::Hidden)` gate
and `wrap_yaw` are unchanged. Module header gamepad docs (~lines 366-374)
and inline comments updated. Tests
`pointer_capture_requested_truth_table_and_guards` (~line 11915: false
whenever the menu is not hidden or the cursor is already locked for every
trigger combination, false with no trigger, true for each trigger alone and
combined, determinism) and `pointer_capture_south_recapture_only_in_gameplay`
(~line 11958: South recapture true in gameplay unlocked, false while
locked, false in menus where South is menu confirm, transition capture
true, no trigger false, composed transition/Esc/hold/South sequence) added;
existing tests unchanged; 1068 tests at merge (1066 baseline + 2).

Gamepad recapture hint in the resume prompt (#1116): #1114 added automatic
pointer capture with a controller connected and gamepad South (A) recapture
after `Esc`, but the cursor-unlocked HUD resume hint still always said
`CLICK TO CAPTURE MOUSE`. `crates/client/src/hud.rs` adds documented public
pure `resume_hint_text(gamepad_connected: bool) -> &'static str` (~line
3255, right after the unchanged `resume_hint_color`): returns
`"CLICK OR PRESS A TO CAPTURE MOUSE"` when `gamepad_connected` is true and
the exact original `"CLICK TO CAPTURE MOUSE"` when false. The gamepad
variant only splices in `" OR PRESS A"` (+11 chars); left click still
relocks the cursor, gamepad South (A) recaptures too, and both labels are
single-line deterministic ASCII. Runtime `update_resume_hint` (~lines
9514-9545) adds a read-only `gamepads: Query<&Gamepad>` parameter and
widens the `ResumeHint` query to `(&mut Visibility, &mut TextColor, &mut
Text)`, computes `let label =
resume_hint_text(gamepads.iter().next().is_some());` (~line 9533), and
inside the per-hint loop keeps the visibility and colour writes unchanged
while writing `**text = label.to_string()` only when `**text != label` (no
steady-state string allocation). An empty `Query<&Gamepad>`
(keyboard/mouse-only setups and headless/test apps without gamepad
entities) keeps `CLICK TO CAPTURE MOUSE`. The visibility rule
(`resume_hint_visible`), alpha pulse (`resume_hint_alpha` /
`resume_hint_color`) and spawn text are unchanged. Module header docs
(~lines 650-663), the `update_resume_hint` doc comment (~lines 9498-9513)
and the `spawn_hud` comment (~lines 8127-8132) updated. Test
`resume_hint_text_switches_for_gamepad` (~line 26905: exact labels,
`PRESS A`, single-line, deterministic, length delta 11, printable ASCII)
added; existing tests unchanged; 1069 tests at merge (1068 baseline + 1).

Gamepad scoreboard and help controls (#1118): controller players could play
and navigate menus, but could not open the Tab-held scoreboard (no Tab on a
controller) or toggle the in-game help overlay (H only). `crates/client/src/hud.rs`
adds documented public pure `scoreboard_view_held(tab_held: bool,
pad_select_held: bool) -> bool` (~line 3197, right after the unchanged
`scoreboard_visible`): returns `tab_held || pad_select_held` (true while
keyboard Tab or gamepad Select is held; both cancel never), feeding the
unchanged `scoreboard_visible` live-match rule; and documented public pure
`help_toggle_requested(key_help: bool, pad_start: bool) -> bool` (~line
3301, right after `help_overlay_text`): returns `key_help || pad_start`
(true when the rebindable help key or gamepad Start was just pressed; OR).
Runtime `update_hud` (~lines 8365-8394) reads the first gamepad entity once
(`let pad = gamepads.iter().next(); let pad_select_held =
pad.is_some_and(|p| p.pressed(GamepadButton::Select)); let pad_start =
pad.is_some_and(|p| p.just_pressed(GamepadButton::Start));`), then computes
`let show_board = scoreboard_visible(scoreboard_view_held(keys.pressed(KeyCode::Tab),
pad_select_held), local.lobby_state == 2) && !hide_hud;` (~lines
8375-8378) and originally toggled with `if
help_toggle_requested(keys.just_pressed(bindings.help), pad_start) {
hud.help_visible = !hud.help_visible; }` (~lines 8392-8394; since #1145
the runtime wiring routes through `help_toggle_in_game(..., menu_open)`
so menu-open presses do not flip the hidden help state, see the #1145
entry below). A missing
gamepad entity (keyboard/mouse-only setups and headless/test apps) yields
`None`, keeping keyboard behavior identical; the menu/F10 hide gates,
`scoreboard_visible`, `help_overlay_text` (exact 5-line text at #1118; now
7 lines since #1124, pointer line notes `(or pad A)` since #1139) and
gamepad menu/gameplay mappings are unchanged.
Module header docs (~lines 60-72)
updated. Tests `gamepad_scoreboard_select_held_truth_table_and_visible`
(~line 15385: helper truth table, determinism, composition with
`scoreboard_visible`: Select alone shows the scoreboard when live, not when
not live, and neither held shows nothing) and
`gamepad_start_toggles_help_overlay_request` (~line 15429: helper truth
table, determinism, toggle simulation: Start opens help, no input leaves it
open, help key closes it) added; existing scoreboard/help tests unchanged;
1071 tests at merge (1069 baseline + 2).

Controls screen gamepad utility info line (#1120): #1118 added the HUD
gamepad controls (hold Select for the scoreboard, press Start to toggle the
help overlay) but they were not listed on the Controls screen, so controller
players could not discover them in-game. `controls_lines` in
`crates/client/src/menu.rs` (~lines 214-239) now returns 19 fixed lines,
adding ONE new entry (~line 235) immediately after the `Gamepad menus:
D-pad navigate / Left-Right adjust / A select / B back` line (~line 234)
and before `In-game keys: ...` (~line 236): `Gamepad info: Select:
scoreboard / Start: help`. All existing lines/order are unchanged (Move,
Jump, Slide, Sprint, Grapple, Fire, Reload, Weapons, Pick up, Scoreboard,
Debug, Help, Mouse, Gamepad, Gamepad actions, Gamepad menus, Gamepad info,
In-game keys, Screenshot). The doc comment above `controls_lines` (~lines
202-213) now mentions the fixed gamepad utility actions line matching the
HUD in `hud.rs` (hold Select for the scoreboard, press Start to toggle the
help overlay) next to the existing notes (fixed in-game graphics/screenshot
hotkeys, gamepad gameplay actions X reload/Y pickup/D-pad cycle, gamepad
menu navigation, fixed-order/deterministic/one-entry-per-line/read-only).
The Controls panel renders `controls_lines` joined in the auto-sized
`panel_node()`, so the 19 lines fit without layout changes. No gameplay or
HUD code changed; existing controls_lines tests
(`controls_lines_lists_every_binding`,
`controls_lines_document_gamepad_mapping`,
`controls_lines_document_gamepad_actions`,
`controls_lines_document_gamepad_menu_navigation`,
`controls_lines_document_f12_screenshot`, etc.) pass unchanged. Test
`controls_lines_document_gamepad_info_line` (~line 4503: const `LINE` =
`Gamepad info: Select: scoreboard / Start: help`, default lines contain the
exact line once plus tokens `Gamepad info:`, `Select: scoreboard`,
`Start: help`; position immediately after the line starting with
`Gamepad menus: ` and immediately before the line starting with `In-game
keys: `; deterministic; single-line with no `\n` or `\r`; custom keyboard
bindings (forward KeyI, back KeyK, left KeyJ, right KeyL, jump KeyU, slide
KeyO, sprint ShiftLeft, grapple_alt KeyG, reload KeyR, debug F1, help KeyH)
keep the exact fixed line and the same line count) added; 1072 tests at
merge (1071 baseline + 1).

Gamepad controls in the help overlay (#1124): controller support was
completed across #1099/#1108/#1114/#1118, but the in-game help overlay
(opened by H or gamepad Start since #1118) still listed only keyboard/mouse
controls, so controller players opening help learned nothing about gamepad
bindings. `help_overlay_text` in `crates/client/src/hud.rs` (~lines
3278-3303) now returns 7 newline-separated lines (was 5). Lines 0-3 (move/
jump/slide/sprint, grapple/fire/reload, weapons/pick up/scoreboard,
click/Esc/debug/help/F10-F12) and the final `gfx: F2 quality ... F8 audio
debug` line are byte-identical to before (line 3's prefix later gains the
`(or pad A)` pointer hint in #1139); two new fixed gamepad lines sit
immediately before the final gfx line, after line 3: line 4 `pad:
LeftStick move  RightStick look  RB fire  LB grapple  LT sprint  A jump
  B slide  X reload  Y pick up` (gamepad labels later corrected to `RT
fire  LT grapple  LB sprint` in #1157; see the #1157 entry below) and
line 5 `pad: D-pad Left/Right cycle weapons  Select scoreboard  Start
help`. Two spaces separate items; the
gfx line stays final (line 6) so existing `ends_with` semantics hold. The
doc comment (~lines 3278-3287) and module header help-overlay docs (~lines
61-68) updated for the 7-line layout/two fixed gamepad lines;
`help_toggle_requested`, scoreboard helpers, `update_hud` and the overlay
spawn node are untouched. Existing test
`help_text_mentions_fullscreen_key` (~line 22870) updated minimally for
the intentional layout change (7 lines, `gfx_line = lines[6]`, custom text
has 7 lines and still ends with the exact gfx line); all token/order/
rebinding/`ends_with`/line-3 utility-key assertions kept intact. New test
`help_overlay_text_lists_gamepad_controls` (~line 22932: 7 lines; exact
line 4 and line 5 strings; tokens in order on line 4 (LeftStick move,
RightStick look, RB fire, LB grapple, LT sprint, A jump, B slide, X reload
before Y pick up) and line 5 (D-pad Left/Right cycle weapons, Select
scoreboard before Start help); line 6 starts `gfx: F2 quality`; no `\r`;
deterministic repeated equality; custom bindings keep lines 4/5 identical
with gfx final) added; 1074 tests at merge (1073 baseline + 1).

Controls screen pointer line gamepad lock note (#1126): #1114/#1116 added
automatic pointer capture with a controller connected and gamepad South
(A) recapture after `Esc` (the cursor-unlocked resume hint now says
`CLICK OR PRESS A TO CAPTURE MOUSE` with a controller), but the Controls
screen still said only `Mouse: click to lock / Esc to unlock`.
`controls_lines` in `crates/client/src/menu.rs` (~lines 215-238) now
returns the same 19 lines in the same order, with line ~232 changed from
`Mouse: click to lock / Esc to unlock` to `Mouse: click to lock / Esc to
unlock  |  Gamepad: A locks` (two spaces around `|`; all other 18 lines
and their order are unchanged). The doc comment above `controls_lines`
(~lines 202-214) now notes that the mouse pointer line also mentions
gamepad A locks and recaptures the pointer, keeping all existing notes
(fixed in-game graphics/screenshot hotkeys, gamepad gameplay actions,
gamepad menu navigation, fixed gamepad utility actions, fixed-order,
deterministic, one-entry-per-line, read-only). The Controls panel still
renders `controls_lines(&bindings).join("\n")` (~line 2994) inside the
auto-sized `panel_node()`, so there is no layout change and no gameplay
change. Existing controls tests pass unchanged; new test
`controls_lines_document_pointer_capture_line` (~line 4578) checks the
exact line appears once plus the tokens `Mouse: click to lock`,
`Esc to unlock` and `Gamepad: A locks`, that the line sits after the
`Help: ` line and before the `Gamepad: LeftStick` line, that it is
single-line (no `\n` or `\r`), deterministic repeated equality, and that
custom keyboard `KeyBindings` keep the exact fixed line and the same line
count; 1075 tests at merge (1074 baseline + 1).

Manual reload dead-state guard (#1128): `should_auto_reload` has always
required the local player to be alive, but the manual reload block in
`fixed_tick` checked only `reload_input_pressed` (keyboard R / gamepad
West, X on Xbox, with menu gating), `ammo < mag_size` and `reloading <=
0.0`, not `local.state.alive`. A dead player pressing R or gamepad West
could start the local `local.reloading` prediction, send a Reload request
the server rejects, and emit ReloadStart/ReloadEnd audio while dead.
`crates/client/src/game.rs` adds documented public pure
`manual_reload_allowed(alive: bool, ammo: u32, mag_size: u32, reloading:
f32) -> bool` (~line 2481, right after `should_auto_reload`): `alive &&
ammo < mag_size && reloading <= 0.0`. It is true only when the player is
alive, the magazine is not full and no reload is running; dead always
fails (even with a partial magazine), a positive or NaN `reloading`
fails (`NaN <= 0.0` is false), zero or negative passes, and ammo at or
above `mag_size` fails (including a zero-capacity magazine). Pure and
deterministic. Runtime wiring in `fixed_tick` (~lines 2823-2837):
`reload_input_pressed(keys.just_pressed(bindings.reload), pad_reload,
menu_open) && manual_reload_allowed(local.state.alive, local.ammo,
local.weapon.mag_size, local.reloading)` gates the unchanged body
(`local.reloading = local.weapon.reload_s;` and the
`ReliableClientEvent::Reload` send, once per press). Auto-reload, reload
audio cues, pickup, weapon cycle and the manual reload body are
unchanged; both keyboard R and gamepad West are suppressed while dead.
Module header and `fixed_tick` comments updated. Tests
`manual_reload_allowed_guards_truth_table` (~line 11869: alive, partial
magazine, `reloading` 0.0/-0.1 true; 0.5/NaN false; dead cases false;
ammo 30 == mag and 31 > mag false; mag 0 / ammo 0 false; deterministic
repeated equality) and `manual_reload_dead_guard_blocks_prediction`
(~line 11892: composed `reload_input_pressed` + `manual_reload_allowed`
edge cases: dead R and dead gamepad West suppressed, alive R and West
allowed with a partial magazine, full magazine false, open menu false,
running reload 0.5 false, deterministic) added; existing tests unchanged;
1077 tests at merge (1075 baseline + 2). #1128 only blocked starting new
manual reloads; a reload that was already in flight when the player died
still counted down in the `fixed_tick` Timers block and could complete
while dead, refilling stale predicted ammo. That in-flight case is
cancelled by #1132 below.

Main-menu footer gamepad nav hints (#1130): gamepad menu navigation
(#1108/#1120) worked on the main menu, Settings, Credits and Controls
screens, but the main-menu footer hint (`footer_hint_text`) still listed
only keyboard navigation plus F11/F12, so controller players got no hint
that the pad works in menus. `crates/client/src/menu.rs` now returns the
same single line with one compact gamepad segment appended at the end,
after `F12 screenshot`: `protocol v{protocol} | Up/Down navigate |
Left/Right adjust | Enter select | Esc back | F11 fullscreen | F12
screenshot | Pad: D-pad navigate | A select | B back`. All existing
keyboard segments and their order are unchanged, the hint stays
single-line (no CR/LF) and deterministic, and the new segment appears
exactly once at the end. The doc comment above `footer_hint_text`
(~lines 249-252) now describes the compact gamepad navigation segment
(D-pad navigate/adjust, A select, B back) and the single-line
deterministic guarantee. `controls_lines`, `settings_hotkeys_hint` and
all other menu behavior are untouched; `spawn_menu` still renders
`&footer_hint_text(shared::PROTOCOL_VERSION)` (~line 2597). Existing test
`footer_hint_text_includes_navigation_and_screenshot` (~line 4651)
updated minimally to include tokens `Pad: D-pad navigate`, `A select` and
`B back` and the new exact full string (~line 4676), keeping its
determinism/single-line/token/order checks; new test
`footer_hint_text_mentions_gamepad_nav` (~line 4681) checks the protocol
prefix (`protocol v42 | Up/Down navigate` first), that the gamepad
segment appears exactly once and after `F12 screenshot`, the tokens
`D-pad navigate`, `A select`, `B back`, no CR/LF, determinism and
`ends_with("Pad: D-pad navigate | A select | B back")`; 1078 tests at
merge (1077 baseline + 1).

Cancel in-flight reload prediction on death (#1132): #1128 stopped a dead
player from starting a new reload, but a reload already in progress when
the player died still counted down in the `fixed_tick` Timers block and
could complete while dead, setting `local.ammo = local.weapon.mag_size`
(stale predicted ammo/refill while dead). `crates/client/src/game.rs`
adds documented public pure `reloading_after_death(reloading: f32, alive:
bool) -> f32` (~line 2499, right after `manual_reload_allowed`): if
`!alive || !reloading.is_finite()` it returns exactly `0.0`, else
`reloading.max(0.0)`. Dead clears any in-flight timer (including
non-finite and negative values) to exactly `0.0`; alive preserves finite
positive timers and clamps negatives to `0.0`, clearing NaN/infinities
defensively. Pure and deterministic. Runtime wiring in `fixed_tick`
(~lines 2816-2828): `local.reloading =
reloading_after_death(local.reloading, local.state.alive);` runs at the
top of the Timers block immediately before the unchanged `if
local.reloading > 0.0 { local.reloading = (local.reloading - dt).max(0.0);
if local.reloading <= 0.0 { local.ammo = local.weapon.mag_size; } }`
decrement/refill, so while dead the timer clears to `0.0` and never
refills `local.ammo` on the death tick. The existing `reload_transition`
edge (`local.was_reloading` -> not reloading, ~lines 2873-2878) emits
`ReloadEnd` once, matching a weapon-switch cancel. Auto-reload
(`should_auto_reload`), manual reload
(`manual_reload_allowed`/`reload_input_pressed`), transition/audio
helpers and `was_reloading` handling are unchanged; the module header and
`fixed_tick` comments were updated. Tests
`reloading_after_death_clears_dead_timers_and_guards` (~line 11958:
alive 1.5 -> 1.5, 0.0 -> 0.0, -0.2 -> 0.0, 1e9 -> 1e9; dead 1.5/0.0/-0.2
-> 0.0; non-finite `[NAN, INFINITY, NEG_INFINITY]` alive or dead -> 0.0;
determinism bits) and `dead_player_reload_timer_cannot_refill_ammo`
(~line 11983: simulates the Timers block; dead start reloading 1.0, ammo
0, mag 30 -> one step clears timer and ammo stays 0 over 20 steps; alive
contrast reloading 1.0, ammo 0, mag 30 with dt 0.5 -> 0.5 ammo 0 then dt
0.5 -> 0.0 ammo 30; dead mid-reload clears 1.0 -> 0.0; deterministic)
added; existing tests unchanged; 1080 tests at merge (1078 baseline + 2). That death cancel still emitted `ReloadEnd`
once through the unchanged `reload_transition` edge; #1143 below gates the
reload audio cues on alive via `reload_audio_transition` so the death
cancel clears silently with no `ReloadEnd` cue while `was_reloading` still
resets unconditionally (no phantom `ReloadEnd` on respawn; see the #1143
entry below).

Low-ammo pulse urgency (#1134): the low-ammo warning pulse tempo stayed
fixed per weapon across the whole low band (from the quarter-magazine
threshold down to empty); it now accelerates up to 1.5x as ammo approaches
zero, joining the accelerating low-health vignette pulse (#1097), health
bar/readout pulse (#1101), LowHealth audio cadence (#1093) and low-shield
bar pulse (#1110). `crates/client/src/hud.rs` adds public
`AMMO_LOW_PULSE_URGENT_SCALE: f32 = 1.5` (~line 1270, right after the
unchanged `AMMO_PULSE_RAD_PER_S = 7.0`; max runtime tempo scale near an
empty magazine, 1.0 at the low-band threshold rising to 1.5x at zero
ammo) and documented public pure `ammo_pulse_urgency_scale(ammo: u32,
mag_size: u32) -> f32` (~line 5461, right after
`low_ammo_pulse_rate_for`): `mag_size == 0` returns 1.0; `low =
(mag_size / 4).max(1)` (same threshold as runtime `low_ammo`); `ammo >
low` returns 1.0; else `d = 1.0 - (ammo as f32 / low as f32).clamp(0.0,
1.0)`, cubic smoothstep `s = d * d * (3.0 - 2.0 * d)` and it returns
`1.0 + (AMMO_LOW_PULSE_URGENT_SCALE - 1.0) * s` (`1.0 + 0.5 * s`).
Values: mag 0 -> 1.0 for any ammo; mag 8 (low 2): ammo 0 -> 1.5,
1 -> 1.25, 2 -> 1.0, 3..=8/100 -> 1.0; mag 4 (low 1): 0 -> 1.5,
1+ -> 1.0; mag 1: 0 -> 1.5, 1 -> 1.0; mag 30 (low 7): 7 -> 1.0,
0 -> 1.5, 5 -> 1.0 + 0.5 * s (~1.0991), 8 -> 1.0, 1 in (1.4, 1.5).
Bounded `1.0..=1.5`, non-increasing as ammo rises toward the threshold,
continuous at the threshold, finite, deterministic and pure. Runtime
wiring in `update_hud` computes `let ammo_t = t *
ammo_pulse_urgency_scale(local.ammo, local.weapon.mag_size);` (~line
8907, right after `low_ammo`) and originally passed `ammo_t` instead of
raw `t` to three of the four low-ammo colour calls: `ammo_bar_color_for_eased` (~line 8936,
ammo-panel bar fill), `ammo_sub_color_for` (~line 9341, ammo subline)
and `weapon_slots_color_for` (~line 9374, weapon slot strip); the big
central ammo counter (`ammo_color_for`) was missed until #1142 below.
The reload branch ignores `t`; healthy/not-low colours are unchanged;
the interact-prompt breathing pulse, crosshair, health, shield,
vignette and fonts keep raw `t`; per-weapon pulse rate scales stay
inside the colour helpers; the pure colour helpers
(`ammo_bar_low_color_for`, `ammo_bar_color_for_eased`,
`ammo_sub_color_for`, `weapon_slots_color_for`, `ammo_color_for` and the
base helpers) keep their raw-`t` behavior unchanged. Module docs,
`AMMO_PULSE_RAD_PER_S` / `AMMO_LOW_PULSE_URGENT_SCALE` docs and
`update_hud` comments updated. Tests
`ammo_pulse_urgency_scale_guards_and_values` (~line 28564: all value
cases, thresholds, bounds, monotonic sweep and determinism) and
`ammo_pulse_urgency_accelerates_low_ammo_phase` (~line 28624:
urgency-scaled phase changes the ammo subline/weapon slots/ammo bar
colours at low ammo vs raw `t`, while threshold and healthy parity hold)
added (existing tests unchanged); 1082 tests at merge (1080 baseline +
2). The missed fourth call site (big central ammo counter digits) is
fixed in #1142 below, so all four low-ammo colour calls now receive
`ammo_t` (test `ammo_urgency_accelerates_big_ammo_counter_phase`; 1089
tests at merge).

Gamepad D-pad adjust guard (#1135): the #1108 gamepad menu path ran
`action_for(screen, selected, pad_adj)` whenever D-pad Left/Right was
pressed on any screen, so on Main pressing D-pad Left/Right activated the
selected row (Play could start a match, Quit could exit) and on
Credits/Controls it triggered Back. `crates/client/src/menu.rs` adds
documented public pure `gamepad_adjust_allowed(screen: MenuScreen) ->
bool` (~lines 924-930, right after `menu_gamepad_adjust` and before
`menu_selection_after_nav`): returns `screen == MenuScreen::Settings`,
i.e. true only for Settings (false for Main, Credits, Controls and
Hidden), deterministic. `menu_keyboard` (~lines 1030-1039) gates the pad
adjust block with `if pad_adj != 0 && gamepad_adjust_allowed(menu.screen)
{ ... }` (comment updated), so D-pad Left/Right only adjusts Settings
value rows and never activates a Main row or triggers Back on
Credits/Controls; D-pad Up/Down selection navigation, South (A)
confirm/activation on every screen, East (B) back on non-Main screens and
keyboard ArrowLeft/ArrowRight behavior (activate Main rows, adjust
Settings) are unchanged. `menu_keyboard` docs (~lines 943-956) updated
for Settings-only D-pad adjust. Test
`gamepad_adjust_allowed_only_on_settings` (~line 7039: Settings true;
Main/Credits/Controls/Hidden false; repeated-call determinism and
equality with `screen == MenuScreen::Settings`; Main row 0 D-pad
Right/Left rejected though `menu_gamepad_adjust` returns +1/-1;
Credits/Controls rejected; Settings D-pad Left -1 allowed; both pressed
cancels and neither stays 0) added (existing tests unchanged); 1083 tests
at merge (1082 baseline + 1).

Gamepad D-pad adjust row guard (#1137): #1135 restricted D-pad
Left/Right adjustment to the Settings screen, but on Settings the
non-value rows 11 (Reset to defaults) and 12 (Back) ignore `dir` in
`action_for(Settings, idx, dir)`, so pressing D-pad Left/Right with
Reset or Back selected still fired ResetDefaults / Back. `crates/client/
src/menu.rs` adds documented public pure `gamepad_adjust_row_allowed
(screen: MenuScreen, row: usize) -> bool` (~line 940, right after
`gamepad_adjust_allowed` and before `menu_selection_after_nav`): returns
`gamepad_adjust_allowed(screen) && row <= 10`, i.e. Settings value rows
0..=10 (Quality, AA, Scale, Resolution, Fullscreen toggle, Master,
Music, Sfx, Sensitivity, Fov, Fx density) respond to D-pad Left/Right,
while rows 11/12 (and 13 / `usize::MAX`) and every row 0..=12 on
non-Settings screens (Main, Credits, Controls, Hidden) return false.
`menu_keyboard` (~line 1048) now gates the pad adjust block with `if
pad_adj != 0 && gamepad_adjust_row_allowed(menu.screen, menu.selected) {
... }` (body unchanged; inline comment updated), so D-pad Left/Right
only adjusts Settings value rows 0..=10 and never fires Reset (row 11)
or Back (row 12) -- those require explicit A/South confirm (or B/Esc for
Back); D-pad Up/Down navigation, South (A) confirm/activation, East (B)
back on non-Main screens and keyboard ArrowLeft/ArrowRight behavior
(activate Main rows, adjust Settings) are unchanged. `menu_keyboard`
docs (~lines 958-967) updated. Test
`gamepad_adjust_row_allowed_only_value_rows` (~line 7114: Settings rows
0..=10 true; rows 11/12/13/`usize::MAX` false; Main/Credits/Controls/
Hidden rows 0..=12 false; determinism; composition with
`menu_gamepad_adjust(false, true) == 1` skips Reset (row 11) and Back
(row 12) while Fov (row 9) is still allowed; `gamepad_adjust_allowed
(Settings)` true) added (existing tests unchanged); 1084 tests at merge
(1083 baseline + 1). The `row <= 10` threshold matches the 13-row
Settings layout in effect at #1137 (0..=10 value rows, 11 Reset, 12
Back); #1140 widens it to `row <= 12` with the two new volume rows at
11/12 and Reset/Back moved to 13/14 (see the #1140 entry below). #1137
only guarded the gamepad D-pad; keyboard ArrowLeft/ArrowRight was left
unguarded until #1155 added `menu_arrow_row_allowed` (Settings value rows
0..=12 only, Main/Credits/Controls unchanged, Reset/Back require explicit
Enter/Space confirm or Esc for Back; see the #1155 entry below).

Gamepad pointer-lock hint in the help overlay (#1139): #1114/#1116 added
automatic pointer capture and gamepad South (A) recapture, #1126 updated
the Controls pointer line, and the cursor-unlocked resume hint says
`CLICK OR PRESS A TO CAPTURE MOUSE`, but the in-game help overlay line 3
(click/Esc/debug/help/F10-F12) still said only `click: lock mouse  Esc:
unlock` even though the overlay has had two fixed gamepad lines since
#1124. `help_overlay_text` in `crates/client/src/hud.rs` (~lines
3318-3333, doc comment ~lines 3304-3316) keeps the same 7 lines and
changes only the line-3 prefix from `click: lock mouse  Esc: unlock` to
`click: lock mouse (or pad A)  Esc: unlock`; the rest of line 3
(rebindable `debug`/`help`, `F10: HUD`, `F11: fullscreen`, `F12:
screenshot`), lines 0-2, the two fixed gamepad lines 4-5 and the final
`gfx:` line 6 are byte-identical. Module header help-overlay docs (~lines
61-72) updated to note the pointer line mentions gamepad South (A)
locking/recapturing alongside mouse click and Esc unlock.
`help_toggle_requested` (~line 3340; unchanged by #1145, which adds the
menu-gated `help_toggle_in_game` next to it and rewires `update_hud`), the
overlay spawn node and gameplay are untouched. Existing tests
`help_text_mentions_fullscreen_key` (~line 22937) and
`help_overlay_text_lists_gamepad_controls` (~line 22999) pass unchanged;
new test `help_overlay_text_mentions_gamepad_pointer_lock` (~line 23068:
7 lines; line 3 contains exact `click: lock mouse (or pad A)  Esc:
unlock`; line-3 tokens in order `click: lock mouse (or pad A)`,
`Esc: unlock`, `F1: debug`, `H: help`, `F10: HUD`, `F11: fullscreen`,
`F12: screenshot`; no `\r`; lines 4-6 exact/suffix checks;
deterministic repeated equality; custom bindings keep `(or pad A)` and
`F2: help` with identical lines 4/5 and gfx final) added; 1085 tests at
merge (1084 baseline + 1).

Settings UI and Ambience volume rows (#1140): `PersistedSettings` and
`AudioSettings` already carried `ui` (default 0.8) and `ambience`
(default 0.35) with `AudioBus::Ui`/`AudioBus::Ambience`, but the Settings
screen exposed no rows to adjust them. `crates/client/src/menu.rs` adds
`VolumeKind::Ui`/`VolumeKind::Ambience` (~lines 816-833) mapping to
`AudioBus::Ui`/`AudioBus::Ambience`; `row_count(Settings)` goes 13 -> 15
(~line 868); `action_for` (~lines 877-908) keeps rows 0..=10 unchanged
and maps row 11 to `MenuAction::Volume(VolumeKind::Ui, dir)`, row 12 to
`MenuAction::Volume(VolumeKind::Ambience, dir)`, row 13 to
`MenuAction::ResetDefaults` and row 14 to `MenuAction::Back` (dir
ignored on Reset/Back, as before). `handle_menu_action` (~lines
1210-1222) persists `user.persisted.ui` / `user.persisted.ambience`
alongside setting the live bus volume; `SettingKind` (~lines 1501-1515)
gains `Ui`/`Ambience`, and `setting_value_text` (~lines 3294-3301)
formats `{}%` from the live `AudioSettings` bus value or the persisted
value (80%/35% at defaults). `spawn_menu` (~lines 2909-2951) spawns the
two new rows labelled `UI volume` (row 11, `SettingKind::Ui`) and
`Ambience volume` (row 12, `SettingKind::Ambience`), moving Reset to
defaults to index 13 and Back to 14; to fit the 15-row Settings panel at
720p the panel is compacted (settings panel `row_gap` 7 -> 4 px,
`setting_row` height 36 -> 32 px, inner value button height 34 -> 30 px;
~lines 2088-2122 and 2793-2798). `gamepad_adjust_row_allowed` (~line
947) threshold changes from `row <= 10` to `row <= 12` (~line 948), so
the two new volume rows adjust via D-pad Left/Right while Reset (13) and
Back (14) stay blocked and require explicit A/South (or B/Esc for Back);
`gamepad_adjust_row_allowed` and `menu_keyboard` docs updated for rows
0..=12. Existing tests updated intentionally for the new layout:
`fx_density_action_handler_cycles_and_saves` (~line 3700: row-10 Fx
density, 11/12 volumes, 13 Reset, 14 Back),
`action_map_covers_every_row` (~line 4127: `row_count(Settings) == 15`,
rows 11/12 volumes, 13 Reset, 14 Back, 15 None) and
`gamepad_adjust_row_allowed_only_value_rows` (~line 7297: Settings
0..=12 true; 13/14/15/`usize::MAX` false; non-Settings rows 0..=14
false; composition allows rows 11/12 and Fov 9 while skipping Reset
13/Back 14). New tests
`settings_rows_include_ui_and_ambience_volumes` (~line 4227: row_count
15; row 11 Ui +/-1, row 12 Ambience +/-1, 13 Reset, 14 Back, 15 None;
rows 5..=10 keep original mappings),
`volume_kind_buses_cover_all_audio_buses` (~line 4293: Master, Music,
Sfx, Ui, Ambience map to their matching AudioBus) and
`setting_value_text_formats_ui_and_ambience` (~line 4302: persisted
defaults 80%/35%, persisted overrides 50%/40%, live AudioSettings 20%/60%
wins, deterministic) added; 1088 tests at merge (1085 baseline + 3).

Big ammo counter urgency wiring fix (#1142): #1134 added `ammo_t = t *
ammo_pulse_urgency_scale(local.ammo, local.weapon.mag_size)` and passed
it to three low-ammo colour calls (`ammo_bar_color_for_eased` for the
ammo-panel bar, `ammo_sub_color_for` for the ammo subline and
`weapon_slots_color_for` for the weapon-slot strip), but missed the
fourth low-ammo colour call, the big central ammo counter
(`ammo_color_for`), which still received raw `t`; the big digits did not
accelerate near an empty magazine like the other three HUD elements.
`crates/client/src/hud.rs` fixes the runtime wiring in `update_hud`'s big
ammo branch (~lines 9293-9307): the big ammo colour block now calls
`c.0 = ammo_color_for(local.reloading > 0.0, low_ammo,
local.state.alive, ammo_t, &local.weapon.id);` (~line 9300-9306; the
phase argument at ~line 9304 was raw `t`), and the branch comment notes
the per-frame low-ammo pulse tempo accelerates near empty via `ammo_t =
t * ammo_pulse_urgency_scale` matching the ammo-panel bar, subline and
weapon slots, while the reloading amber and healthy white branches ignore
phase time. The `ammo_t` formula (~line 8907) is unchanged, the other
three call sites are unchanged (bar ~line 8936, subline ~line 9341,
slots ~line 9374), and all four pure colour helpers
(`ammo_color_for`, `ammo_sub_color_for`, `weapon_slots_color_for`,
`ammo_bar_color_for_eased`) still take raw `t` and are unchanged.
Docs and comments corrected from "three low-ammo pulsing elements" to all
four -- big central ammo counter digits, ammo panel bar, ammo subline,
weapon slot strip -- in the module header low-ammo section (~lines
177-184), `AMMO_PULSE_RAD_PER_S` / `AMMO_LOW_PULSE_URGENT_SCALE` docs
(~lines 1256-1277), `ammo_pulse_urgency_scale` docs (~lines 5460-5472),
the `update_hud` `ammo_t` comment (~lines 8901-8907) and the branch
comments. Test `ammo_urgency_accelerates_big_ammo_counter_phase`
(~line 28738: empty mag 0/30 at base rifle crest time `t = PI/2/7`,
`ammo_time = t * scale0` advances past raw `t` and the
`ammo_color_for(false, true, true, ..., "rifle")` colours differ by
`> 1e-3`; threshold ammo 7/30 gives scale 1.0, bit-exact raw `t` and
colour parity; reloading branch and healthy/not-low branch ignore phase
time with parity vs raw `t`; deterministic repeated colour; per-weapon
sanity sniper/smg using each weapon's own crest rate) added; existing
tests unchanged; 1089 tests at merge (1088 baseline + 1).

Dead reload-cue suppression (#1143): #1132 cancelled the in-flight reload
timer on death via `reloading_after_death`, but the unchanged
`reload_transition` edge then emitted `ReloadEnd` while dead (a metal
click on death, and any stale alive-to-dead edge could do the same).
`crates/client/src/game.rs` adds documented public pure
`reload_audio_transition(was_reloading: bool, reloading: f32, alive:
bool) -> Option<bool>` (~line 2557, right after `reload_transition`):
while `!alive` it returns `None` (suppressing the death-cancel `ReloadEnd`
cue and any stale alive-to-dead edge); while alive it returns
`reload_transition(was_reloading, reloading)` exactly, so reload starts,
natural completion, weapon-switch cancels and server AmmoUpdate /
WeaponState resyncs emit `ReloadStart` / `ReloadEnd` as before. Pure and
deterministic; `reload_transition` itself (~line 2541) is unchanged.
Runtime wiring in `fixed_tick`'s reload audio block (~lines 2906-2911):
`match reload_audio_transition(local.was_reloading, local.reloading,
local.state.alive) { Some(true) => audio_q.push_event(SfxEvent::ReloadStart),
Some(false) => audio_q.push_event(SfxEvent::ReloadEnd), None => {} }`;
`local.was_reloading = local.reloading > 0.0;` (~line 2911) is still
updated unconditionally, so a death-cleared timer resets the tracked flag
and no phantom `ReloadEnd` fires on respawn. Auto/manual reload starts,
alive reload finish, weapon-switch cancel, server sync cues and
`reloading_after_death` (~line 2850) are unchanged. Module header,
`LocalPlayer.was_reloading` doc and `reloading_after_death` / `fixed_tick`
comments updated. Tests `reload_audio_transition_suppresses_dead_cues`
(~line 12097: full alive edge table start, in-progress, idle, end and NaN
with exact `reload_transition` parity and expected edges; dead always
`None` even for edges that would be `Some(true)`/`Some(false)` alive;
repeated determinism) and
`death_cancelled_reload_emits_no_audio_and_resets_was_flag` (~line 12136:
in-flight reload 1.0 cleared to 0.0 on the death tick emits `None`;
`was_reloading` resets false; next alive tick emits `None` with no phantom
`ReloadEnd`; alive cancel and alive natural completion still emit
`Some(false)`; stale alive-to-dead edge suppressed) added; existing tests
unchanged; 1091 tests at merge (1089 baseline + 2). The same dead-state
audio gate was later applied to the slide-end cloth foley in #1161 below and
the authoritative equip cue in #1166 below (see those entries).

Help overlay toggle gated to gameplay (#1145): #1118 made gamepad Start
(just-pressed) toggle the in-game help overlay alongside the rebindable
help key, but `update_hud` fed the combined
`help_toggle_requested(key_help, pad_start)` (OR of the help key or
gamepad Start) unconditionally into `hud.help_visible = !hud.help_visible`
even while a menu screen was open. HUD panels are hidden by the menu gate
while any menu is open, so pressing H or gamepad Start in a menu
invisibly flipped `help_visible`; closing the menu then unexpectedly
revealed (or failed to reveal) the help overlay. Gamepad Start is
documented as help only during gameplay, so `crates/client/src/hud.rs`
adds documented public pure
`help_toggle_in_game(key_help: bool, pad_start: bool, menu_open: bool)
-> bool` (~lines 3351-3363, right after `help_toggle_requested`): returns
`!menu_open && help_toggle_requested(key_help, pad_start)`; any open menu
suppresses the toggle completely, and during gameplay it matches
`help_toggle_requested` exactly (combining inputs via that helper keeps
it runtime-used). Runtime wiring in `update_hud` (~line 8481):
`if help_toggle_in_game(keys.just_pressed(bindings.help), pad_start,
menu_open) { hud.help_visible = !hud.help_visible; }`, where `menu_open`
is computed at ~lines 8445-8447 as `menu.as_deref().is_some_and(|m|
m.screen != crate::menu::MenuScreen::Hidden)` and `pad_start` is the first
gamepad's `just_pressed(GamepadButton::Start)` (~line 8458). While a menu
is open the existing `help_visible` is preserved (hidden by the menu gate,
restored as-is when the menu closes) with no hidden state flip;
`help_toggle_requested` (~line 3347) is unchanged and help text/scoreboard/
F10/debug systems are untouched. Module header docs (~lines 61-65) and the
gamepad-edge/toggle comments (~lines 8451-8455, 8477-8480) updated to
document the gameplay-only gate. Test
`help_toggle_blocked_while_menu_open` (~line 15568, right after existing
`gamepad_start_toggles_help_overlay_request` ~line 15532: all four (key,
Start) pairs suppressed with `menu_open` true, gameplay parity with
`help_toggle_requested` and exact truth table, determinism,
runtime-mirroring state simulation where menu-open Start/H leave help
false, gameplay Start opens, menu-open Start preserves the open state and
gameplay H closes) added; existing
`gamepad_start_toggles_help_overlay_request` unchanged; 1092 tests at
merge (1091 baseline + 1).

Volume persistence without audio resource (#1147): `crates/client/src/menu.rs`
bug fix: `MenuAction::Volume(kind, dir)` (~lines 1239-1254) previously
updated the live audio bus and `user.persisted.<bus>` only inside
`if let Some(a) = audio`; when the optional `AudioSettings` resource was
absent (headless, disabled audio or failed audio init) pressing a volume
row was a complete no-op on persisted settings yet still set
`changed = true` and saved the unchanged value (the Settings readout
falls back to persisted values when audio is absent, so rows never
moved). Two new private pure helpers right after `cycle_volume`
(~lines 1080-1084) map each `VolumeKind` to its `PersistedSettings`
field: `fn volume_setting(p: &PersistedSettings, kind: VolumeKind) -> f32`
(~lines 1090-1098: Master -> `p.master`, Music -> `p.music`, Sfx ->
`p.sfx`, Ui -> `p.ui`, Ambience -> `p.ambience`) and
`fn set_volume_setting(p: &mut PersistedSettings, kind: VolumeKind,
v: f32)` (~lines 1104-1112: matching assignment; stores `v` verbatim,
`PersistedSettings::sanitize` handles range/NaN cleanup on save). The
arm now reads `cur` from the live `a.bus_volume(kind.bus())` when audio
is present, else from `volume_setting(&user.persisted, kind)`, computes
`next = cycle_volume(cur, dir)`, always writes persisted via
`set_volume_setting(&mut user.persisted, kind, next)`, and if audio is
present also calls `a.set_bus_volume(kind.bus(), next)`, then sets
`changed = true`. Volume rows therefore always step and save, and live
bus + persisted stay in lockstep when audio exists (behavior with audio
present is unchanged: normal flow persisted == audio bus). `cycle_volume`,
`setting_value_text`, `action_for`, the Settings layout and other arms
are unchanged. Tests added: `volume_setting_helpers_cover_all_kinds`
(~line 4157: defaults master 1.0/music 0.25/sfx 1.0/ui 0.8/ambience 0.35,
per-kind isolation, round-trip, verbatim NaN and 1.5, deterministic
reads), `volume_action_persists_without_audio_resource` (~line 4210:
headless no-audio App, all five kinds with dir -1 give 0.9/0.15/0.9/0.7/
0.25 with per-kind isolation, disk reload, `PendingAction` consumed,
Music 0.25 +1 -> 0.35 with "35%" readout, Master 1.0 +1 wraps to 0.0) and
`volume_action_updates_audio_and_persisted_together` (~line 4305: headless
App with `AudioSettings`, Sfx 0.5 -> 0.6 -> 0.7 -> 0.6 with live bus and
persisted matching, other buses/fields unchanged, disk reload); existing
tests unchanged; 1095 tests at merge (1092 baseline + 3).

Debug overlay toggle gated to gameplay (#1149): exact analogue of the
#1145 help overlay fix. `update_hud` toggled the debug overlay on the raw
`if keys.just_pressed(bindings.debug) { hud.debug_visible =
!hud.debug_visible; }` edge even while a menu screen was open, but the
debug overlay is hidden by the menu gate while any menu is open, so
pressing the debug key (default F1, rebindable) in a menu invisibly flipped
`hud.debug_visible`; closing the menu then unexpectedly revealed (or failed
to reveal) the debug overlay. `crates/client/src/hud.rs` adds documented
public pure `debug_toggle_in_game(key_debug: bool, menu_open: bool) ->
bool` (~lines 3366-3382, right after `help_toggle_in_game` ~line 3365):
returns `!menu_open && key_debug`; any open menu suppresses the toggle
completely, and during gameplay it matches the raw key edge exactly (pure,
deterministic). Runtime wiring in `update_hud` (~line 8497): `if
debug_toggle_in_game(keys.just_pressed(bindings.debug), menu_open) {
hud.debug_visible = !hud.debug_visible; }`, with `menu_open` computed at
~lines 8465-8467 as `menu.as_deref().is_some_and(|m| m.screen !=
crate::menu::MenuScreen::Hidden)`. While a menu is open the existing
`debug_visible` is preserved (hidden by the menu gate, restored as-is when
the menu closes) with no hidden state flip; the `debug_visible: true`
default (~line 1630), debug overlay contents, F10 `hud_hidden` toggle and
help toggle are unchanged. Module header docs (~lines 61-67) and the
debug-overlay spawn comment (~lines 8198-8200) updated to note the
gameplay-only/menu-gated toggle. Test
`debug_toggle_blocked_while_menu_open` (~line 15662, right after existing
`help_toggle_blocked_while_menu_open` ~line 15591: truth table
`(false,false)=false`, `(true,true)=false`, `(false,true)=false`,
`(true,false)=true`; exhaustive gameplay parity
`debug_toggle_in_game(key, false) == key` and menu suppression;
determinism; runtime-mirroring state simulation from both the true default
and a previously hidden false where menu-open presses (one and two) leave
state unchanged, the old ungated toggle contrast flips, a gameplay press
flips, a menu-open press preserves visibility and the close plus gameplay
press flips back) added; existing tests unchanged; 1096 tests at merge
(1095 baseline + 1; rebased onto dfee5ad).

Gamepad trigger held auto-fire for automatic weapons (#1151):
`crates/client/src/game.rs` bug fix: gamepad RightTrigger was sampled only
as a just-pressed edge (`pad_fire_edge`), and `want_fire` checked only
`mouse.pressed(MouseButton::Left)` for automatic weapons, so holding RT with
an automatic weapon (e.g. the default rifle, `automatic: true`) fired one
shot per trigger press instead of sustained automatic fire; mouse and
semi-auto behavior were unchanged. Adds documented public pure
`fire_wanted(fire_edge: bool, automatic: bool, mouse_held: bool, pad_held:
bool) -> bool` (~lines 2583-2585, right after `reload_audio_transition`):
returns `fire_edge || (automatic && (mouse_held || pad_held))`. A fresh edge
always wants to fire (subject to the existing cooldown/ammo/reload/alive/
pointer-lock gates); automatic weapons also fire while mouse LMB or gamepad
RT is held; semi-auto ignores both holds; dry-fire uses only `fire_edge`
(via `dry_fire_edge`), so holding an automatic trigger on an empty or
reloading weapon stays silent. Runtime wiring in `fixed_tick`: input
sampling (~lines 3092-3126) adds `let mut pad_fire_held = false;` beside
`pad_fire_edge` and inside the gamepad block sets `pad_fire_held =
pad.pressed(GamepadButton::RightTrigger) ||
pad.get(GamepadButton::RightTrigger).unwrap_or(0.0) > 0.3` (digital-or-
analog, mirroring sprint LT), with both `pad_fire_edge` and `pad_fire_held`
cleared while dead and while `menu_open`; the fire block (~lines 3297-3315)
computes `let fire_edge = mouse.just_pressed(MouseButton::Left) ||
pad_fire_edge;` and `let want_fire = fire_wanted(fire_edge,
local.weapon.automatic, mouse.pressed(MouseButton::Left), pad_fire_held);`
before the unchanged `cam.locked` / alive / cooldown / reload / `ammo > 0`
gates, and the dry-fire block (~line 3434) still receives only `fire_edge`.
Fire comment and module-header gamepad action docs (~lines 399-407)
updated. Test `fire_wanted_holds_automatic_on_gamepad` (~line 12120: edge
truth table; semi-auto ignores all holds; automatic pad/mouse hold cases;
determinism across all 16 input combinations; 4-tick held-RT simulation
yields 4 fire requests, held mouse 4, semi-auto 1; edge false + RT held
wants fire but `dry_fire_edge` is false so dry-fire stays silent) added;
existing tests unchanged; 1097 tests at merge (1096 baseline + 1; rebased
onto 31fc05e).

F10 HUD-hide toggle gated to gameplay (#1153): exact analogue of the
#1145 help overlay and #1149 debug overlay menu gates. `update_hud` toggled
`hud.hud_hidden` on the raw `if keys.just_pressed(KeyCode::F10)` edge even
while a menu screen was open, but the HUD is already hidden by the menu gate
while any menu is open, so pressing F10 (the clean-screenshot HUD hide/show
toggle) in a menu invisibly flipped `hud.hud_hidden`; closing the menu then
unexpectedly showed the HUD hidden (or failed to restore it), and the state
persisted into the gameplay gates that read `hud.hud_hidden` (`hud_visible`,
resume hint, reload bar). `crates/client/src/hud.rs` adds documented public
pure `hud_toggle_in_game(key_f10: bool, menu_open: bool) -> bool`
(~lines 3391-3407, right after `debug_toggle_in_game` ~line 3387): returns
`!menu_open && key_f10`; any open menu suppresses the toggle completely, and
during gameplay it matches the raw F10 key edge exactly (pure,
deterministic). Runtime wiring in `update_hud`: the existing `let menu_open
= menu.as_deref().is_some_and(|m| m.screen != crate::menu::MenuScreen::Hidden);`
(~lines 8485-8487) was moved above the F10 block (single definition kept,
menu gate unchanged), and the F10 block (~lines 8488-8494) is now `if
hud_toggle_in_game(keys.just_pressed(KeyCode::F10), menu_open) {
hud.hud_hidden = !hud.hud_hidden; }`. `hide_hud = !hud_visible(menu_open,
hud.hud_hidden)` (~line 8497) is unchanged; while a menu is open the existing
`hud_hidden` is preserved (hidden by the menu gate, restored as-is when the
menu closes) with no hidden state flip; the `hud_hidden: false` default is
unchanged and gameplay F10 behavior is unchanged. Module header docs,
`HudState::hud_hidden` field doc, `hud_visible` doc, and the `update_hud`
F10/hide-gate comments updated; no other helpers/gates touched. Test
`hud_toggle_blocked_while_menu_open` (~line 15780, right after existing
`debug_toggle_blocked_while_menu_open` ~line 15689: truth table
`(false,false)=false`, `(true,true)=false`, `(false,true)=false`,
`(true,false)=true`; exhaustive gameplay parity
`hud_toggle_in_game(key, false) == key` and menu suppression; determinism
for every input pair; runtime-mirroring state simulation
`if hud_toggle_in_game(..) { hud.hud_hidden = !.. }` from both
`hud_hidden=false` and `true` where menu-open presses leave state unchanged,
a gameplay press flips, a menu-open press preserves, two menu-open presses
in a row do not toggle, the old ungated flip contrast flips, and a gameplay
press flips back) added; existing tests unchanged; 1098 tests at merge (1097
baseline + 1; rebased onto 4d70923).

Keyboard ArrowLeft/ArrowRight Settings row guard (#1155): keyboard
analogue of #1137. `menu_keyboard` in `crates/client/src/menu.rs` ran
`action_for(menu.screen, menu.selected, ±1)` for keyboard
ArrowLeft/ArrowRight on any row, so on Settings pressing an arrow while
Reset to defaults (row 13) was highlighted immediately fired
ResetDefaults (wiping and saving all settings), and while Back (row 14)
was highlighted immediately left Settings; #1137 had only guarded the
gamepad D-pad. Adds documented public pure `menu_arrow_row_allowed(screen:
MenuScreen, row: usize) -> bool` (~lines 971-976, right after
`gamepad_adjust_row_allowed` ~line 955): returns true for Main, Credits
and Controls on any row (their documented Enter/Space/arrow activation
shortcuts are unchanged), otherwise delegates to
`gamepad_adjust_row_allowed(screen, row)` (Settings value rows 0..=12
only -- rows 13 Reset, 14 Back and any row >= 13 are false; Hidden always
false), so the gamepad guard stays runtime-used. `menu_keyboard` (~lines
1009, ArrowRight/ArrowLeft blocks ~lines 1068-1086) now gates both blocks
with `menu_arrow_row_allowed(menu.screen, menu.selected)` (bodies
unchanged; inline comment added), so keyboard arrows on Settings never
fire Reset (row 13) or Back (row 14) -- Reset requires explicit
Enter/Space confirm and Back requires Enter/Space confirm or Esc; the
Enter/Space/pad_confirm confirm path is unchanged and Back/Esc stays
silent. The stale inline D-pad comment (~lines 1087-1089) was corrected
from the old 13-row layout (value rows 0..=10, Reset 11, Back 12) to the
current 15-row layout: Settings value rows 0..=12; D-pad Left/Right must
never fire Reset (row 13) or Back (row 14); Main/Credits/Controls
unchanged. `menu_keyboard` doc comment (~lines 989-1008) and module
header navigation docs updated. Tests added: `menu_arrow_row_allowed_
guards_settings_reset_and_back` (~line 7628: Settings 0..=12 true;
13/14/15/`usize::MAX` false; Main/Credits/Controls 0..=14 true; Hidden
false; determinism; composition with `gamepad_adjust_row_allowed` --
Reset 13/Back 14 false for both, volume rows 11/12 true for both, Main
row 0 keyboard-arrow true while D-pad false) and
`menu_keyboard_arrows_skip_settings_reset_and_back_rows` (~line 7799:
headless `keyboard_tick_app` App; Settings Reset 13/Back 14 with
ArrowLeft/ArrowRight yield pending `None` and no `UiClick`; UI volume row
11 + ArrowRight -> `Volume(Ui, 1)` and Ambience row 12 + ArrowLeft ->
`Volume(Ambience, -1)` with `UiClick`; Enter on Reset 13 -> ResetDefaults,
Enter/Space on Back 14 -> Back, all with `UiClick`; Escape on Reset 13 ->
silent Back; Main row 0 ArrowRight -> Play, Credits/Controls row 0 arrow
-> Back with `UiClick`). Existing tests unchanged; 1100 tests at merge
(1098 baseline + 2; rebased onto b34450e).

Help overlay gamepad button labels corrected (#1157): `crates/client/src/hud.rs`
bug fix: line 4 of `help_overlay_text` (~lines 3338-3353, format string
~line 3340) listed `RB fire  LB grapple  LT sprint`, but `fixed_tick` in
`game.rs` (~lines 3101-3106) samples `RightTrigger` (RT) for fire,
`LeftTrigger` (LT) for grapple and `LeftTrigger2` (LB, the left bumper)
for sprint under the Bevy/gilrs mapping (analog triggers `LeftTrigger`/
`RightTrigger`, bumpers `LeftTrigger2`/`RightTrigger2`). Controller
players following the overlay pressed RB (unbound), LB (actually sprint)
and LT (actually grapple). Line 4 now reads `pad: LeftStick move
RightStick look  RT fire  LT grapple  LB sprint  A jump  B slide  X
reload  Y pick up` (was `... RB fire  LB grapple  LT sprint ...`); the
rest of line 4, lines 0-3, line 5, line 6, double spacing and the 7-line
layout are byte-identical, and no bindings in `game.rs` changed. Doc
comment above `help_overlay_text` (~lines 3323-3337, now noting the
Bevy/gilrs mapping RightTrigger=RT, LeftTrigger=LT, LeftTrigger2=LB
~lines 3331-3333) and module header (~lines 74-76) updated. Existing tests
`help_overlay_text_lists_gamepad_controls` (~line 23333) and
`help_overlay_text_mentions_gamepad_pointer_lock` (~line 23480) updated
minimally to the corrected line-4 strings/tokens. New test
`help_overlay_text_gamepad_labels_match_bindings` (~line 23402: exact
corrected line 4; `RT fire`/`LT grapple`/`LB sprint` present; mislabeled
`RB fire`/`LB grapple`/`LT sprint`/`RB grapple`/`RT grapple`/`LT fire`
absent; strictly increasing token order; exact line 5 and `gfx:` line 6;
no `\r`; 7 lines; custom-bindings parity; determinism) added; 1101 tests
at merge (1100 baseline + 1; rebased onto 6637421). At this merge the
Controls screen gamepad line in `menu.rs` still read `RB fire (tap) / LB
grapple / LT sprint` (separate PR pending; #1157 did not change it; it
was corrected to `RT fire / LT grapple / LB sprint` in #1159, see the
#1159 entry below).

Controls screen gamepad button labels corrected (#1159): `crates/client/src/menu.rs`
bug fix: the Controls screen gamepad mapping line (~lines 215-245,
format string ~line 245, in `pub fn controls_lines(b: &KeyBindings) ->
Vec<String>` ~lines 215-251) still read `Gamepad: LeftStick move /
RightStick look / RB fire (tap) / LB grapple / LT sprint / A jump / B
slide`, mislabeling the controller bindings and carrying a stale `(tap)`
note. `fixed_tick` in `game.rs` samples `RightTrigger` (RT) for fire,
`LeftTrigger` (LT) for grapple and `LeftTrigger2` (LB, the left bumper)
for sprint under the Bevy/gilrs mapping (analog triggers `LeftTrigger`/
`RightTrigger`, bumpers `LeftTrigger2`/`RightTrigger2`), and since #1151
holding RT auto-fires automatic weapons (semi-auto still fires on press
only), so the `(tap)` note was obsolete. Controller players following
Controls pressed RB (unbound), LB (actually sprint) and LT (actually
grapple). The line now reads `Gamepad: LeftStick move / RightStick look
/ RT fire / LT grapple / LB sprint / A jump / B slide` (was `... RB fire
(tap) / LB grapple / LT sprint ...`); the other 18 lines, order, the
19-line total and all `game.rs` bindings are byte-identical/unchanged
(#1157 already fixed the in-game help overlay labels in `hud.rs`; #1159
completes the Controls screen). The `controls_lines` doc comment
(~lines 210-226) was extended to list the fixed gamepad gameplay actions
matching `game.rs` (RT fire, LT grapple, LB sprint, X reload, Y loot
pickup, D-pad Left/Right weapon cycle) and the Bevy/gilrs names
(`RightTrigger` = RT fire, `LeftTrigger` = LT grapple, `LeftTrigger2` =
LB sprint). Existing tests `controls_lines_lists_every_binding` (~lines
4678-4680: tokens now `RT fire`/`LT grapple`/`LB sprint`) and
`controls_lines_document_gamepad_mapping` (~line 4881: exact new
string) updated minimally; new test
`controls_lines_gamepad_labels_match_bindings` (~lines 4893-4950: 19
lines, exact mapping line, `RT fire`/`LT grapple`/`LB sprint` present,
stale `RB fire`/`LB grapple`/`LT sprint`/`(tap)` absent, strictly
increasing token indices, adjacent `Gamepad actions:`/`Gamepad menus:`/
`Gamepad info:` lines exact-unchanged, custom keyboard bindings keep the
corrected fixed mapping, determinism) added; 1102 tests at merge (1101
baseline + 1; rebased onto f8a41e9).

Slide-end cue suppressed while dead (#1161): `crates/client/src/game.rs`
bug fix: the shared movement dead-step forces `move_state` from `Sliding`
to `Dead` when a player dies mid-slide, so on that fixed tick the raw
condition `local.prev_move_state == MoveState::Sliding &&
predicted.move_state != MoveState::Sliding` was true and `fixed_tick`
pushed `SfxEvent::SlideEnd` (cloth foley, `sfx/rpg_cloth{1..4}.ogg` per
#472) while the player was dead — a dead-state audio cue analogous to the
death-cancelled reload audio fixed in #1143 (and the timer cancel in
#1132), and in the same family as the authoritative equip-cue gate added
later in #1166 below. Adds documented public pure
`slide_end_cue(prev: MoveState, now: MoveState, alive: bool) -> bool`
(~lines 2621-2635, function at ~line
2633 right after `entered_move_state`): returns `alive && prev ==
MoveState::Sliding && now != MoveState::Sliding`. Dead players never emit
`SlideEnd` (Sliding -> Dead and every dead pair return false); alive
players leaving `Sliding` for Walk/Sprint/Airborne/Mantling (even Dead
with `alive = true` in the pure helper) return true; Sliding -> Sliding
and non-slide pairs return false. Pure and deterministic. Runtime wiring
in `fixed_tick` (~lines 3237-3247, explanatory comment): `if
slide_end_cue(local.prev_move_state, predicted.move_state,
local.state.alive) { audio_q.push_event(SfxEvent::SlideEnd); }`;
`local.prev_move_state = predicted.move_state;` (~line 3318) is still
updated unconditionally, so after a death cancel the previous state is
`Dead` and no stale edge fires `SlideEnd` on respawn. Alive slide ends
(releasing slide, stopping, natural slide end and transitions to another
alive move state) still play as before; `entered_move_state`,
`grapple_released` (death remains a documented intentional
`GrappleRelease` case), `grapple_ready`/`grapple_attached`, the reload
audio gate (`reload_audio_transition`, #1143) and other audio are
untouched; no existing docs claimed `SlideEnd` played on death cancel.
Tests `slide_end_cue_suppresses_dead_cancel_and_keeps_alive_edges` (~line
13640: alive exit table to Walk/Sprint/Airborne/Mantling/Dead true,
Sliding -> Sliding and non-slide pairs false, all 36 state pairs with
`alive = false` false including Sliding -> Dead, repeated-call
determinism) and `death_mid_slide_cancel_emits_no_slide_end_and_updates_prev_state`
(~line 13684: alive cancel emits, death mid-slide Sliding -> Dead silent
while the old raw edge is still true, prev updated to Dead, every respawn
edge from Dead silent, alive natural-end parity and staying-in-Sliding
silence) added; existing tests unchanged; 1104 tests at merge (1102
baseline + 2; no rebase needed at d302745).

Eased sun-disc breathing pulse (#1163): `crates/client/src/sky.rs` graphics
polish: the sun-disc slow breathing pulse previously fed the raw sine shapes
(`sun_pulse_scale`, `sun_pulse_tint`) into the runtime composed helpers, so
its crest/trough had abrupt slope shoulders. Runtime now uses
cubic-smoothstep-eased display curves with zero slope at crest and trough,
following the project's "legacy raw helper unchanged, new eased runtime
helper wired into the visual system" pattern. New documented pure public
helpers after `sun_glare_flicker` (~line 682): `sun_breath_weight_eased(t)`
(fn at ~line 709, doc ~695-708): raw `w = 0.5 + 0.5 * sin(t *
SUN_PULSE_RATE)` clamped 0..=1 mapped through `e = w*w*(3 - 2w)`; non-finite
`t` -> 0.5; bounded 0..=1; equals the raw weight at crest/trough/zero
crossings, softens shoulders; symmetric `e(0.5) = 0.5`.
`sun_pulse_scale_eased(t)` (~line 725): non-finite -> 1.0; else `1.0 +
SUN_PULSE_AMP * (2.0 * sun_breath_weight_eased(t) - 1.0)`; bounded
0.985..=1.015; matches legacy `sun_pulse_scale` at crest/trough/crossings.
`sun_pulse_tint_eased(t)` (~line 739): non-finite ->
`SUN_TINT_NEUTRAL_RGB`; else neutral-to-warm lerp using eased `s`; bounded,
`r >= g >= b`. New composed runtime helpers after legacy
`sun_glare_warm_tint_at` (~line 800): `sun_pulse_scale_at_eased(t)` (~line
819): non-finite -> 1.0; else `sun_pulse_scale_eased(t) *
sun_glare_flicker(t)`; bounded ~0.9505..=1.0505.
`sun_glare_warm_tint_at_eased(t)` (~line 838): non-finite ->
`SUN_TINT_NEUTRAL_RGB`; else eased tint (`sun_pulse_tint_eased(t) *
sun_glare_flicker(t)`) plus the same additive warm boost `k =
SUN_GLARE_WARM_AMP * s`, `s = 0.5 + 0.5 * sin(t *
SUN_GLARE_FLICKER_RAD_PER_S)`, channels `[r + k, g + k * 0.5, b + k *
0.15]`. Runtime wiring `pulse_sun_disc` (~lines 1493-1494): `let scale =
Vec3::splat(sun_pulse_scale_at_eased(t)); let tint =
sun_glare_warm_tint_at_eased(t);` (was `sun_pulse_scale_at` /
`sun_glare_warm_tint_at`); doc comment and module header sun-pulse/warm-crest
docs updated. Legacy helpers (`sun_pulse_scale`, `sun_pulse_tint`,
`sun_pulse_scale_at`, `sun_pulse_tint_at`, `sun_glare_warm_tint_at`,
`sun_glare_flicker`) unchanged for compatibility/tests; legacy helpers no
longer called outside tests got `#[allow(dead_code)]` comments matching the
project pattern (~lines 655, 669, 758, 774, 799). Constants, cloud/dome/fog
code untouched. Tests added (3):
`sun_pulse_eased_matches_legacy_at_peaks_and_guards_non_finite` (~line 2581:
parity with legacy at crest/trough/crossings, upper shoulder eased > raw,
non-finite fallbacks, sweep bounds, determinism),
`sun_glare_warm_tint_at_eased_layers_flicker_and_warm_shift` (~line 2692: at
t=0 slow eased s=0.5 -> tint [1.03, 1.0, 0.93], flicker 1.0, warm k=0.06 ->
[1.09, 1.03, 0.939]; flicker crest warm delta ~0.12/0.06/0.018; trough
delta ~0; sweep positivity/r>=g>=b/determinism),
`sun_pulse_eased_composed_scale_stays_in_bounds` (~line 2756: sweep bounds,
t=0 equals 1.0, crest/trough parity with legacy composed, shoulder eased >
legacy, determinism). 1107 tests at merge (1104 baseline + 3; rebased onto
a88a8ee). The same easing pattern was later applied to the zone-wall alpha
breathing pulses in #1165 below (see the #1165 entry).

Eased zone-wall alpha breathing pulses (#1165): `crates/client/src/zone_fx.rs`
graphics polish: the zone-wall material alpha breathing previously used the
raw sine pulses (`wall_alpha_pulse` outside 0.65..=1.0 at
`ZONE_WALL_PULSE_RAD_PER_S` 5.0, `wall_inside_pulse` gentle inside breath
0.88..=1.0 at `ZONE_WALL_INSIDE_RAD_PER_S` 0.9, linearly mixed by
`wall_shimmer_alpha_blend` using the eased danger blend), so crest/trough
had abrupt slope shoulders — the same pattern as the eased sun-disc pulse
in #1163. Runtime now uses cubic-smoothstep-eased display curves
`e = s*s*(3 - 2s)` on the raw normalized sine phase `s = 0.5 + 0.5 *
sin(t * rate)` clamped 0..=1, giving zero slope at crest/trough and a
faster upper shoulder while matching the legacy curves at crest, trough
and midpoint crossings (`s` = 1, 0, 0.5). New documented pure public
helpers right after `wall_shimmer_alpha_blend` (~line 382):
`wall_alpha_pulse_eased(t, outside)` (~line 417): non-finite `t` or
`!outside` -> 1.0; else eased outside pulse bounded [0.65, 1.0], periodic
`TAU / 5.0`, finite, deterministic. `wall_inside_pulse_eased(t)` (~line
439): non-finite `t` -> 1.0; else eased inside breath bounded [0.88, 1.0],
periodic `TAU / 0.9`. `wall_shimmer_alpha_blend_eased(t, blend)` (~line
461): same guards and blend semantics as legacy `wall_shimmer_alpha_blend`
(non-finite `t` -> 1.0 for any blend; non-finite `blend` -> 0.0 inside
eased breath; finite blend clamped 0..=1; `b <= 0` inside eased, `b >= 1`
outside eased, linear interpolation between), bounded [0.65, 1.0]. Runtime
wiring `update_zone_wall` (~line 926):
`wall_shimmer_alpha_blend_eased(time.elapsed_secs(), danger)` for runtime
`alpha` (was `wall_shimmer_alpha_blend`); `wall_base_color_flash_breath`
already takes `alpha` as an argument and has no internal pulse, so no
eased tint helper was needed; tint, flash and height-breath math
unchanged. Module header, `wall_danger_blend_eased` and `update_zone_wall`
docs updated to note eased runtime pulses and the unchanged legacy raw
helpers; legacy helper bodies/signatures and constants unchanged. Tests
added (3):
`wall_alpha_pulse_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 1517), `wall_inside_pulse_eased_bounds_and_guards` (~line 1568),
`wall_shimmer_alpha_blend_eased_blends_bounds_and_guards` (~line 1611);
1110 tests at merge (1107 baseline + 3; rebased onto 761a828).

Dead-state equip cue suppressed (#1166): `crates/client/src/game.rs` bug
fix: the `net_recv` `WeaponState` arm played `SfxEvent::Equip` whenever
the authoritative equipped id differed from the locally predicted weapon
(`weapon_equip_changed`), even while the local player was dead
(`local.state.alive == false`) — e.g. a respawn loadout reset sending
`WeaponState` while dead produced an equip click while dead, the same
dead-state audio family as reload cues (#1128/#1132/#1143) and slide-end
foley (#1161). Adds documented public pure
`equip_audio_cue(prev_id: &str, new_id: &str, alive: bool) -> bool`
(~lines 2614-2628, fn at ~line 2626 right after `weapon_equip_changed`):
returns `alive && weapon_equip_changed(prev_id, new_id)`; dead players
never emit the cue, alive behaviour is exactly `weapon_equip_changed`.
Runtime wiring `net_recv` `WeaponState` arm (~lines 3911-3924):
`let equip_changed = equip_audio_cue(&local.weapon.id, &equipped,
local.state.alive);` before `local.apply_weapon_state(&equipped,
&previous, &slots);`, which still applies the authoritative inventory
unconditionally, then `if equip_changed {
audio_q.push_event(SfxEvent::Equip); }` (was the raw
`weapon_equip_changed` check); comment added. Optimistic equip cues in
`fixed_tick` are already gated by `can_interact = !menu_open && alive`
and alive authoritative syncs are unchanged; `weapon_equip_changed` is
unchanged and its test `weapon_equip_changed_edges` unchanged; docs on
`weapon_equip_changed` / the `WeaponState` arm updated. Tests added (2):
`equip_audio_cue_suppresses_dead_authoritative_equips` (~line 13628),
`dead_weapon_state_sync_is_silent_but_alive_sync_emits` (~line 13659);
1109 tests at merge on its base 761a828 (1107 baseline + 2); main 430a01a
now carries #1165 (+3) + #1166 (+2) = 1112 tests expected.

Eased ambient mote twinkle breath (#1168): `crates/client/src/ambient_fx.rs`
graphics polish: the floating ambient motes' runtime twinkle previously used
raw sine shapes (`mote_twinkle_tempo`, `mote_size_scale_tempo`,
`mote_tint_tempo`) so crests/troughs turned sharply — the same easing pattern
as the eased sun-disc pulse (#1163) and zone-wall alpha pulses (#1165).
Runtime now uses cubic-smoothstep-eased display curves
`e = s*s*(3 - 2s)` on the raw normalized twinkle phase
`s = (0.5 + 0.5 * sin(t * rate + phase)).clamp(0, 1)`, giving zero slope at
crest and trough and a faster upper shoulder while matching the legacy
curves at crests, troughs and crossings (`s` = 1, 0, 0.5). New private
`fn mote_twinkle_phase_tempo(index: usize, t: f32) -> f32` (~lines 585-595):
phase `hash_unit(index, 0x54_00) * TAU`, rate `MOTE_TWINKLE_RATE *
mote_twinkle_rate_scale(index)`. New documented pure public helpers right
after it: `mote_twinkle_tempo_eased(index, t)` (~lines 597-616): non-finite
`t` -> 1.0; else `e = smoothstep01(s)`, returns
`MOTE_TWINKLE_MIN + (1 - MOTE_TWINKLE_MIN) * e`, bounded [0.65, 1.0],
periodic `TAU / rate`, matching legacy `mote_twinkle_tempo` at
crest/trough/crossings. `mote_size_scale_tempo_eased(index, t)` (~lines
618-634): non-finite `t` -> 1.0; else
`MOTE_SIZE_TWINKLE_MIN + (1 - MOTE_SIZE_TWINKLE_MIN) * e`, bounded
[0.8, 1.0], matching legacy `mote_size_scale_tempo` at crest 1.0, trough
`MOTE_SIZE_TWINKLE_MIN` and crossings 0.9. `mote_tint_tempo_eased(index, t)
-> [f32; 3]` (~lines 636-659): non-finite `t` -> `mote_color(index)` base
tint; else `cool_k = MOTE_TINT_COOL_PULL * (1 - e)`, `warm_k =
MOTE_TINT_WARM_PULL * e`, channels
`base + (cool - base) * cool_k + (warm - base) * warm_k`, each finite
0..=1, matching legacy `mote_tint_tempo` at crests/troughs/crossings.
Runtime wiring `update_motes` (~lines 884-892):
`*alpha = a * mote_twinkle_tempo_eased(index, t);`,
`*size = mote_size_scale_tempo_eased(index, t);` and tints
`std::array::from_fn(|index| mote_tint_tempo_eased(index, t))`; positions,
drift/sway/gust/wrap/fade and the mesh loops stay untouched. Module header,
`update_motes` docs and helper docs updated; legacy raw tempo helpers
`mote_twinkle_tempo`, `mote_size_scale_tempo` and `mote_tint_tempo`
unchanged (now `#[allow(dead_code)] // legacy raw tempo helpers kept for
compatibility and tests`), and legacy base-tempo helpers unchanged. Tests
added (3):
`mote_twinkle_tempo_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 2347), `mote_size_and_tint_tempo_eased_match_legacy_at_peaks_and_guard_bounds`
(~line 2445) and `mote_tempo_eased_runtime_stays_in_legacy_bounds` (~line
2547); 1115 tests at merge (1112 baseline + 3; rebased onto 72b7fd6).

Eased loot highlight breathing pulse (#1170): `crates/client/src/loot_visual.rs`
graphics polish: the highlighted floor-loot slot's runtime breathing (hover
lift, crate scale and marker-beam scale) previously used the raw per-weapon
sine (`loot_highlight_pulse_for` and the `_for` wrappers), so crests/troughs
turned sharply — the same easing pattern as the eased ambient mote twinkle
(#1168) and zone-wall pulses (#1165). Runtime now uses cubic-smoothstep-eased
display curves `e = w*w*(3 - 2*w)` on the clamped normalized raw phase
`w = (0.5 + 0.5 * r).clamp(0, 1)` with
`r = sin(t * LOOT_HIGHLIGHT_PULSE_RATE * loot_highlight_rate_scale(weapon_id))`,
giving zero slope at crest and trough and faster shoulders while matching the
legacy pulse at crests, troughs and zero crossings. New documented public
pure helpers right after `loot_highlight_beam_scale_for` (~lines 688-743):
`loot_highlight_pulse_for_eased(weapon_id, t)` (~lines 688-707): non-finite
`t` -> 0.0; else `(2 * e - 1) * LOOT_HIGHLIGHT_PULSE_AMP *
loot_highlight_amp_scale(weapon_id)`, bounded
`+-(LOOT_HIGHLIGHT_PULSE_AMP * amp_scale)`, matching legacy at crest/trough/
crossings, zero slope at extremes, periodic, finite, deterministic.
`loot_highlight_lift_for_eased(weapon_id, highlighted, t)` (~lines 709-720):
non-highlighted -> 0.0; else `LOOT_HIGHLIGHT_LIFT_M * (1 + pulse_eased /
(LOOT_HIGHLIGHT_PULSE_AMP * loot_highlight_amp_scale(weapon_id)))`, bounded
`0..=2*LOOT_HIGHLIGHT_LIFT_M`; non-finite `t` -> static
`LOOT_HIGHLIGHT_LIFT_M`. `loot_highlight_scale_for_eased(weapon_id,
highlighted, t)` (~lines 722-731): non-highlighted -> 1.0; else
`loot_highlight_scale(true) * (1 + pulse_eased)`; non-finite `t` -> static
highlighted scale. `loot_highlight_beam_scale_for_eased(weapon_id, highlighted,
t)` (~lines 733-743): non-highlighted -> `Vec3::ONE`; else
`loot_highlight_beam_scale(true) * (1 + pulse_eased)`; non-finite `t` ->
static highlighted beam scale. Runtime wiring `update_loot_visuals` (~lines
889, 903, 927): uses `loot_highlight_lift_for_eased`,
`loot_highlight_scale_for_eased` and `loot_highlight_beam_scale_for_eased`;
beam keeps the composition `loot_highlight_beam_scale_for_eased *
loot_beam_weapon_scale * Vec3::splat(loot_beam_shimmer_for(...))` so beacon
shimmer, position/float, wobble, spin and visibility are unchanged. Module
header and runtime comments updated; legacy `loot_highlight_*_for`,
`loot_beam_scale_for` and weapon-agnostic raw helpers are unchanged and marked
`#[allow(dead_code)]` where runtime no longer calls them. Tests added (3):
`loot_highlight_pulse_for_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 2835), `loot_highlight_lift_scale_beam_eased_bounds_and_guards`
(~line 2936) and `loot_highlight_eased_parity_and_shimmer_unchanged` (~line
3131); 1118 tests at merge (1115 baseline + 3; rebased onto 5b33201).

Eased grapple marker breathing pulses (#1172): `crates/client/src/grapple_aim.rs`
graphics polish: the grapple aim marker and attached-anchor marker idle size
pulses previously fed raw sine scales (`grapple_aim_marker_scale`,
`grapple_anchor_marker_scale`) into the runtime, so crests/troughs turned
sharply — the same easing pattern as the loot highlight pulse (#1170), ambient
motes (#1168) and zone-wall pulses (#1165). Runtime now maps the clamped
normalized raw phase `w = (0.5 + 0.5 * r).clamp(0, 1)` with
`r = sin(t * rate)` through cubic smoothstep `e = w*w*(3 - 2*w)` and
re-centres `s_e = 2*e - 1`, giving zero slope at crest and trough and faster
shoulders while matching the legacy raw sine at crests, troughs and zero
crossings. New documented public pure helpers right after the legacy helpers:
`grapple_aim_marker_scale_eased(t)` (fn ~line 318, doc ~lines 301-317):
non-finite `t` -> `GRAPPLE_AIM_MARKER_SIZE_M` (0.11) exactly; else
`GRAPPLE_AIM_MARKER_SIZE_M * (1 + GRAPPLE_AIM_PULSE_AMP * s_e)` with rate 6.0
and amp 0.18, bounded `SIZE * (1 - AMP)..=SIZE * (1 + AMP)` (about
0.0902..=0.1298), periodic `TAU / 6.0`, finite, deterministic.
`grapple_anchor_marker_scale_eased(t)` (fn ~line 529, doc ~lines 512-528):
same curve with the anchor constants (`GRAPPLE_ANCHOR_MARKER_SIZE_M` 0.15,
rate 3.2, amp 0.12), non-finite `t` -> `GRAPPLE_ANCHOR_MARKER_SIZE_M`
exactly, bounded 0.132..=0.168, periodic `TAU / GRAPPLE_ANCHOR_PULSE_RATE`,
finite, deterministic. Upper shoulders are pulled toward the crest and lower
shoulders toward the trough. Runtime wiring `update_grapple_aim` (~line 908):
`tf.scale = Vec3::splat(grapple_aim_marker_scale_eased(t) * pop);` (was legacy
raw scale) and `update_grapple_anchor` (~line 1045):
`tf.scale = Vec3::splat(grapple_anchor_marker_scale_eased(t) * pop);`; the
existing eased appear/attach pop, glow, spin and wobble composition stays
untouched. Module header and both update-system doc comments updated; legacy
`grapple_aim_marker_scale` / `grapple_anchor_marker_scale` bodies and
signatures unchanged (now marked `#[allow(dead_code)] // legacy raw pulse
helper kept for compatibility and tests; runtime uses ..._eased`). Tests added
(3): `grapple_aim_marker_scale_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 1195), `grapple_anchor_marker_scale_eased_parity_bounds_and_non_finite`
(~line 1468) and `grapple_marker_pulse_eased_runtime_composes_with_eased_pop`
(~line 1547); 1121 tests at merge (1118 baseline + 3; rebased onto b3702c6).

Eased main-menu splash pulse (#1174): `crates/client/src/menu.rs` graphics
polish: the main-menu splash text's idle pulse group (scale, tint, rotation
tilt, vertical bob) previously fed raw sine helpers (`splash_pulse_scale`,
`splash_pulse_tint`, `splash_pulse_rotation_deg`, `splash_pulse_bob_px`)
into `pulse_splash`, so crests/troughs turned sharply — the same easing
pattern as the grapple marker pulses (#1172), loot highlight pulse (#1170),
ambient motes (#1168) and zone-wall pulses (#1165). Runtime now uses
cubic-smoothstep-eased display curves with zero slope at crest/trough and
faster shoulders. New documented pure public helper right after
`splash_pulse_bob_px` (~lines 2408-2487): `splash_breath_weight_eased(t)`
(~line 2417): non-finite `t` -> 0.5; otherwise raw `w = (0.5 + 0.5 * sin(t *
SPLASH_PULSE_RAD_PER_S)).clamp(0.0, 1.0)` mapped through `e = w*w*(3 - 2*w)`,
bounded 0.0..=1.0, deterministic. `splash_pulse_scale_eased(t)` (~line
2433): non-finite `t` -> 1.0; else `1.0 + SPLASH_PULSE_AMP * (2*e - 1)`,
bounded 0.91..=1.09, matching legacy `splash_pulse_scale` at
crest/trough/crossings. `splash_pulse_tint_eased(t)` (~line 2447):
non-finite `t` -> `SPLASH_TINT_BASE_RGB`; else each channel lerps
`SPLASH_TINT_BASE_RGB` -> `SPLASH_TINT_CREST_RGB` with `s =
splash_breath_weight_eased(t)`, channels bounded base..crest, matching
legacy `splash_pulse_tint` at crest/trough/crossings.
`splash_pulse_rotation_deg_eased(t)` (~line 2467): non-finite `t` ->
`SPLASH_BASE_ROT_DEG` (-14.0); else `SPLASH_BASE_ROT_DEG +
SPLASH_ROT_AMP_DEG * (2*e - 1)` (upright -11.5 deg at crest, flatter -16.5
deg at trough), bounded -16.5..=-11.5, matching legacy
`splash_pulse_rotation_deg` at crest/trough/crossings.
`splash_pulse_bob_px_eased(t)` (~line 2482): non-finite `t` -> 0.0; else
`SPLASH_BOB_AMP_PX * (2*e - 1)` (+2 px at crest, -2 px at trough), bounded
-2.0..=2.0, matching legacy `splash_pulse_bob_px` at crest/trough/crossings.
Runtime wiring `pulse_splash` (~lines 2625-2628): `let scale =
splash_pulse_scale_eased(t);`, `let rot_deg =
splash_pulse_rotation_deg_eased(t);`, `let bob =
splash_pulse_bob_px_eased(t);`, `let tint = splash_pulse_tint_eased(t);`;
transform writes, the `-bob` Y sign and `TextColor` change-gating stay
unchanged. Module header, splash constant docs and the `pulse_splash` doc
comment updated; legacy raw splash helpers unchanged (annotated
`#[allow(dead_code)] // legacy raw splash helpers kept for compatibility and
tests; runtime uses ..._eased`). Wordmark/footer-hint/backdrop systems
(`pulse_wordmark`, `pulse_footer_hint`, `breathe_menu_backdrop` and their
helpers) untouched. Tests added (3):
`splash_pulse_eased_scale_matches_legacy_at_peaks_and_guards_non_finite`
(~line 6086), `splash_pulse_eased_tint_rotation_bob_parity_and_bounds`
(~line 6171) and `splash_pulse_eased_runtime_consistency_and_in_phase_crests`
(~line 6335); 1124 tests at merge (1121 baseline + 3; rebased onto 25ca1f1).

Eased HUD resume hint and interact prompt pulses (#1176): `crates/client/src/hud.rs`
graphics polish: two HUD idle pulses previously fed raw sine shapes into the
runtime (`resume_hint_alpha` alpha breath 0.65..=1.0 at
`RESUME_HINT_PULSE_RATE` 3.0; `interact_prompt_color` subline colour breath
base->crest at `INTERACT_PROMPT_PULSE_RAD_PER_S` 4.0), so crests/troughs
turned sharply -- the same easing pattern as the main-menu splash pulse
(#1174), grapple marker pulses (#1172), loot highlight pulse (#1170),
ambient motes (#1168) and zone-wall pulses (#1165). Runtime now uses
cubic-smoothstep-eased display curves with zero slope at crest/trough and
faster shoulders. New documented public pure helpers:
`resume_hint_alpha_eased(t)` (~lines 3315-3331, right after
`resume_hint_color`): non-finite `t` -> 1.0; else raw `w = (0.5 + 0.5 *
sin(t * RESUME_HINT_PULSE_RATE)).clamp(0.0, 1.0)`, `e = w*w*(3 - 2*w)`,
returns `RESUME_HINT_PULSE_MIN_ALPHA + (1 - MIN) * e`, bounded 0.65..=1.0,
matching legacy `resume_hint_alpha` at crest/trough/crossings.
`resume_hint_color_eased(t)` (~lines 3333-3344): `Color::srgba` of
`RESUME_HINT_RGB` with alpha `resume_hint_alpha_eased(t)`, non-finite `t`
yields full opacity. `interact_prompt_color_eased(t)` (~lines 7016-7034,
right after `interact_prompt_color`): non-finite `t` -> trough
`INTERACT_PROMPT_BASE_RGB` colour exactly; else `w = (0.5 + 0.5 * sin(t *
INTERACT_PROMPT_PULSE_RAD_PER_S)).clamp(0.0, 1.0)`, `e = w*w*(3 - 2*w)`,
each sRGB channel `BASE + (CREST - BASE) * e`; always opaque, finite,
bounded base..crest, `t = 0` midpoint `(0.89, 0.915, 0.81)`, matching
legacy `interact_prompt_color` at crest/trough/crossings. Runtime wiring:
`update_hud` (~line 9479) uses `interact_prompt_color_eased(t)` for the
floor-loot interact prompt subline colour and `update_resume_hint` (~line
9796) uses `resume_hint_color_eased(time.elapsed_secs())`; the spawn
static `resume_hint_color(0.0)` (~line 8362) is unchanged (eased and legacy
both sit at the 0.825 midpoint at `t = 0`); visibility/branch conditions
unchanged. Module header docs, `update_resume_hint` doc comment and
`update_hud` inline comments updated; legacy `resume_hint_alpha` /
`resume_hint_color` and `interact_prompt_color` bodies and signatures
unchanged (latter annotated `#[allow(dead_code)] // legacy raw pulse helper
kept for compatibility and tests`). Tests added (3):
`resume_hint_alpha_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 27844), `resume_hint_color_eased_matches_rgb_and_uses_eased_alpha`
(~line 27904) and
`interact_prompt_color_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 23165); 1127 tests at merge (1124 baseline + 3; rebased onto
2759fd1).

Eased atmosphere fog and daylight breaths (#1178): `crates/client/src/render.rs`
graphics polish: the fog span/tint breath (`fog_breath_scale`,
`fog_breath_span`, `fog_color_at`) and daylight sun/ambient tint breath
(`sun_color_at`, `ambient_color_at`) previously fed raw sine shapes into
`breathe_fog` / `breathe_daylight`, so crests/troughs turned sharply -- the
same easing pattern as the HUD pulses (#1176), main-menu splash pulse
(#1174), grapple marker pulses (#1172), loot highlight pulse (#1170),
ambient motes (#1168) and zone-wall pulses (#1165). Runtime now uses
cubic-smoothstep-eased display curves with zero slope at crest/trough and
faster shoulders. New documented public pure eased fog helpers right after
`fog_color_at` (~lines 621-697): `fog_breath_scale_eased(t)` (~line 633):
non-finite `t` -> 1.0; else `r = sin(t * FOG_BREATH_RAD_PER_S)`, `w =
(0.5 + 0.5 * r).clamp(0.0, 1.0)`, `e = w*w*(3 - 2*w)`, returns `1.0 +
FOG_BREATH_AMP * (2*e - 1)`, bounded 0.985..=1.015 (period `TAU / 0.31`
~20.3 s), matching legacy at crest/trough/crossings.
`fog_breath_span_eased(start, end, t)` (~line 653): same base-span
sanitisation/ordering as legacy `fog_breath_span` (non-finite or negative
`start` -> 0.0; non-finite or below-start `end` -> sanitised start), both
endpoints scaled together by `fog_breath_scale_eased(t)`; non-finite `t`
returns the sanitised base span unchanged. `fog_color_at_eased(t)` (~line
682): non-finite `t` -> static base midpoint colour `(0.72, 0.80, 0.90)`
exactly; else eased weight `e` from `sin(t * FOG_BREATH_RAD_PER_S)` and
per-channel sRGB lerp `FOG_TINT_COOL_RGB` -> `FOG_TINT_WARM_RGB` with `e`;
`t = 0` gives midpoint `e = 0.5`, opaque, bounded cool..warm. New documented
public pure eased daylight helpers right after `ambient_color_at` (~lines
1320-1400): `sun_color_at_eased(t)` (~line 1359): non-finite `t` ->
`sun_color()` exactly; else eased weight `e` from `sin(t *
SUN_LIGHT_BREATH_RAD_PER_S)` (0.37) and sRGB lerp `SUN_LIGHT_COOL_RGB` ->
`SUN_LIGHT_WARM_RGB` with `e`; `t = 0` midpoint equals `sun_color()`.
`ambient_color_at_eased(t)` (~line 1384): non-finite `t` ->
`ambient_color()` exactly; else eased weight `e` from `sin(t *
AMBIENT_LIGHT_BREATH_RAD_PER_S)` (0.27) and sRGB lerp
`AMBIENT_LIGHT_COOL_RGB` -> `AMBIENT_LIGHT_WARM_RGB` with `e`; `t = 0`
midpoint equals `ambient_color()`. Runtime wiring: `breathe_daylight`
(~lines 2794, 2799) uses `let sun = sun_color_at_eased(t);` and `a.color =
ambient_color_at_eased(t);` (illuminance, brightness and transforms
unchanged); `breathe_fog` (~lines 2814-2815) uses `let (s, e) =
fog_breath_span_eased(start, end, t);` and `let color =
fog_color_at_eased(t);` (linear falloff only; non-linear falloffs
unchanged). Module header, fog/daylight constant docs and helper docs
updated; legacy raw helpers unchanged (all five now
`#[allow(dead_code)] // legacy raw fog/daylight atmosphere helper kept for
compatibility and tests; runtime uses ..._eased`). Notes: shoulder checks
are directional per channel (fog blue, sun green/blue, ambient blue move
opposite to the warm direction), since the eased shoulders overtake the
legacy raw sine toward their endpoint. Tests added (3):
`fog_breath_eased_scale_and_span_match_legacy_at_peaks_and_guard_non_finite`
(~line 3525), `fog_color_at_eased_parity_bounds_and_non_finite` (~line
3625) and `daylight_colors_eased_match_legacy_at_peaks_and_guard_non_finite`
(~line 4189); 1130 tests at merge (1127 baseline + 3; rebased onto aea6735).

Eased main-menu wordmark, footer hint and backdrop breaths (#1180):
`crates/client/src/menu.rs` graphics polish: the remaining main-menu idle
breathing overlays -- wordmark tint+scale (`WORDMARK_BREATH_RAD_PER_S` 1.4),
footer hint tint+bob (`FOOTER_HINT_BREATH_RAD_PER_S` 1.75) and backdrop
alpha (`MENU_BACKDROP_BREATH_RAD_PER_S` 0.9) -- previously fed raw sine
helpers (`wordmark_tint`, `wordmark_color`, `wordmark_breath_scale`,
`footer_hint_tint`, `footer_hint_color`, `footer_hint_bob_px`,
`menu_backdrop_alpha`, `menu_backdrop_color`) into `pulse_wordmark` /
`pulse_footer_hint` / `breathe_menu_backdrop`, so crests/troughs turned
sharply -- continuing the main-menu splash pulse easing (#1174) and the
same pattern as the atmosphere breaths (#1178), HUD pulses (#1176), grapple
marker pulses (#1172), loot highlight pulse (#1170), ambient motes (#1168)
and zone-wall pulses (#1165). Runtime now uses cubic-smoothstep-eased
display curves with zero slope at crest/trough and faster shoulders. Added
private `smoothstep01(w)` helper (~line 2636, `w*w*(3 - 2w)`) plus new
documented pure public eased helpers (~lines 2640-2775):
`wordmark_tint_eased(t)` (~line 2651): non-finite `t` ->
`WORDMARK_TINT_BASE_RGB` `[0.90, 0.90, 0.92]`; else `w = (0.5 + 0.5 *
sin(t * 1.4)).clamp(0.0, 1.0)`, `e = smoothstep01(w)`, per-channel sRGB
lerp base -> crest `[1.0, 1.0, 1.0]`, `t = 0` midpoint `(0.95, 0.95, 0.96)`.
`wordmark_color_eased(t)` (~line 2667): `Color::srgb` of the eased tint.
`wordmark_breath_scale_eased(t)` (~line 2680): non-finite `t` -> 1.0; else
`1.0 + WORDMARK_BREATH_SCALE_AMP * (2e - 1)` (`AMP` 0.025), bounded
0.975..=1.025. `footer_hint_tint_eased(t)` (~line 2700): non-finite `t` ->
`FOOTER_HINT_TINT_BASE_RGB` `[0.65, 0.65, 0.68]`; else eased weight `e` at
rate 1.75, per-channel sRGB lerp base -> crest `[0.82, 0.84, 0.90]`, `t = 0`
midpoint `(0.735, 0.745, 0.79)`. `footer_hint_color_eased(t)` (~line 2719):
`Color::srgb` of the eased tint. `footer_hint_bob_px_eased(t)` (~line 2735):
non-finite `t` -> 0.0; else `FOOTER_HINT_BOB_PX * e` (`BOB_PX` 1.5),
bounded 0.0..=1.5 (crest 1.5, trough 0, `t = 0` 0.75).
`menu_backdrop_alpha_eased(t)` (~line 2754): non-finite `t` -> 0.40
exactly; else eased weight `e` at rate 0.9, `0.40 + 0.05 * (2e - 1)`,
bounded 0.35..=0.45. `menu_backdrop_color_eased(t)` (~line 2768):
`Color::srgba` of `MENU_BACKDROP_RGB` `[0.03, 0.02, 0.015]` with the eased
alpha. Each eased helper matches the legacy raw helper at crest/trough/zero
crossings. Runtime wiring: `pulse_wordmark` (~lines 2824-2825) uses
`wordmark_color_eased(t)` / `wordmark_breath_scale_eased(t)`;
`pulse_footer_hint` (~lines 2852-2853) uses `footer_hint_color_eased(t)` /
`footer_hint_bob_px_eased(t)` (keeping the `-bob` Y sign and change-gating);
`breathe_menu_backdrop` (~line 2877) uses
`menu_backdrop_color_eased(time.elapsed_secs())`. The spawn static
`menu_backdrop_color(0.0)` (~line 2947) is unchanged and the splash easing
(#1174) stays untouched. Module header, constant docs and system doc
comments updated; legacy raw helpers unchanged in body/signature/behavior
(the six no longer called by runtime -- `wordmark_tint`, `wordmark_color`,
`wordmark_breath_scale`, `footer_hint_tint`, `footer_hint_color`,
`footer_hint_bob_px` -- annotated `#[allow(dead_code)] // legacy raw
menu-breath helper kept for compatibility and tests`; `menu_backdrop_alpha`
/ `menu_backdrop_color` stay live via `menu_backdrop_color(0.0)`). Tests
added (3):
`wordmark_breath_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 7356), `footer_hint_breath_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 7546) and
`menu_backdrop_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 7729); 1133 tests at merge (1130 baseline + 3; rebased onto
e6e7aa8).

Eased HUD colour pulses (#1182): `crates/client/src/hud.rs` graphics polish:
three HUD state-colour pulses previously fed raw sine shapes into the
runtime -- enemy-target crosshair tick pulse (`crosshair_target_pulse_color`
at `CROSS_TARGET_PULSE_RAD_PER_S` 3.0), compass/status outside-zone warning
pulse (`compass_warn_pulse_color` at `COMPASS_WARN_PULSE_RAD_PER_S` 6.0) and
grapple ready/reject line pulse (`grapple_ready_pulse_color` at
`GRAPPLE_READY_PULSE_RAD_PER_S` 3.0 / rejection pulse inside
`grapple_line_color` at `GRAPPLE_REJECT_PULSE_RAD_PER_S` 9.0) -- so
crests/troughs turned sharply, continuing the same easing pattern as
zone-wall alpha pulses (#1165), HUD resume hint/interact prompt pulses
(#1176), atmosphere breaths (#1178) and main-menu breaths (#1180). Runtime
now uses cubic-smoothstep-eased display curves: clamped raw sine weight `w =
(0.5 + 0.5 * sin(t * rate)).clamp(0.0, 1.0)` eased through `e = w*w*(3 -
2*w)` gives zero slope at crest/trough and faster shoulders while matching
the legacy curves at crest/trough/crossings. Seven new documented pure
public eased helpers: `crosshair_target_pulse_color_eased(t)` (~line 5090):
non-finite `t` -> `CROSS_TARGET_COLOR` exactly; else eased weight at rate
3.0 and per-channel sRGBA lerp `CROSS_TARGET_COLOR` ->
`CROSS_TARGET_PULSE_COLOR` including alpha, `t = 0` midpoint `(1.0, 0.415,
0.30, 0.975)`, alpha bounded 0.95..=1.0.
`crosshair_color_at_eased(reloading, hit, killed, on_enemy, t)` (~line
5137): target case uses the eased pulse; every other case delegates exactly
to unchanged `crosshair_color`. `compass_warn_pulse_color_eased(t)` (~line
6441): non-finite `t` -> `status_color(true)` trough fallback exactly (same
as legacy, not midpoint); else smoothstep weight at rate 6.0 and sRGB lerp
`status_color(true)` (1.0, 0.35, 0.25) -> `COMPASS_WARN_PULSE_COLOR` (1.0,
0.55, 0.38), opaque, `t = 0` midpoint (1.0, 0.45, 0.315).
`compass_color_at_eased(outside, live, t)` (~line 6483): `outside && live`
uses the eased warning pulse, otherwise delegates to legacy `compass_color`.
`status_color_live_at_eased(outside, live, zone_remain, t)` (~line 6568):
`outside && live` uses the eased warning pulse, otherwise delegates to
legacy `status_color_at`. `grapple_ready_pulse_color_eased(t)` (~line 7803):
non-finite `t` -> `GRAPPLE_READY_COLOR` exactly; else eased weight at rate
3.0 and sRGB lerp `GRAPPLE_READY_COLOR` -> `GRAPPLE_READY_PULSE_COLOR`,
opaque. `grapple_line_color_at_eased(phase, rejected_timer, t)` (~line
7849): active rejection (`rejected_timer` finite > 0) uses the eased reject
pulse (`tt = t` if finite else 0.0, rate 9.0, smoothstep weight, sRGB lerp
`GRAPPLE_REJECT_COLOR` -> `GRAPPLE_REJECT_PULSE_COLOR`; non-finite `t` rests
at the midpoint exactly like legacy); non-Ready flat phases delegate to
`grapple_line_color`; Ready without rejection uses
`grapple_ready_pulse_color_eased(t)`. Runtime wiring `update_hud`:
`crosshair_color_at_eased` (~line 9387), `grapple_line_color_at_eased`
(~line 9752), `compass_color_at_eased` (~line 9850) and
`status_color_live_at_eased` (~line 9864). Module header, function docs and
runtime comments updated; legacy raw helpers (`crosshair_target_pulse_color`,
`crosshair_color_at`, `compass_warn_pulse_color`, `compass_color_at`,
`status_color_live_at`, `grapple_ready_pulse_color`, `grapple_line_color_at`)
keep their bodies/signatures and are marked `#[allow(dead_code)]`
compatibility/test helpers (`grapple_line_color_at` ~line 7829). Tests added
(3):
`crosshair_target_pulse_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 15333), `compass_warn_pulse_eased_and_wrappers_match_legacy` (~line
21274) and `grapple_pulse_eased_matches_legacy_for_ready_and_reject` (~line
27163); 1136 tests at merge (1133 baseline + 3; rebased onto 180fe2c).

Eased zone-wall tint and height breaths (#1183):
`crates/client/src/zone_fx.rs` graphics polish continuing the eased
zone-wall alpha pulses (#1165): the zone wall's remaining raw breathing
pulses -- vertical height breath (`zone_wall_height_breath` at
`ZONE_WALL_HEIGHT_BREATH_AMP` 0.012, `ZONE_WALL_HEIGHT_BREATH_RAD_PER_S`
1.7) and outside danger tint breath (`wall_tint_breath_scale` at
`ZONE_WALL_DANGER_TINT_BREATH_AMP` 0.08, `ZONE_WALL_PULSE_RAD_PER_S` 5.0;
composed `wall_tint_rgb_flash_breath` / `wall_base_color_flash_breath`) --
now use cubic-smoothstep-eased display curves at runtime (`w = (0.5 + 0.5 *
sin(t * rate)).clamp(0.0, 1.0)`, `e = w*w*(3 - 2*w)`), zero slope at
crest/trough and faster shoulders, matching the legacy raw helpers at
crest/trough/crossings. Four new documented pure public eased helpers:
`zone_wall_height_breath_eased(t)` (~line 308): non-finite `t` -> 1.0;
smoothstep weight from `sin(t * 1.7)` scaled `1 + AMP * (2e - 1)` (`AMP`
0.012), bounded 0.988..=1.012 (matches legacy at crest/trough/crossings).
`wall_tint_breath_scale_eased(t, blend)` (~line 784): non-finite `t` ->
1.0; `b` = finite `blend` clamped 0..=1 else 0.0; `b <= 0` -> exactly 1.0;
otherwise smoothstep weight from `sin(t * 5.0)` scaled `1 + AMP * b * (2e -
1)` (`AMP` 0.08), bounded 0.92..=1.08 at `b = 1` (matches legacy at
crest/trough/crossings). `wall_tint_rgb_flash_breath_eased(blend, flash,
t)` (~line 824): unchanged `wall_tint_rgb_flash` tint scaled per channel by
`wall_tint_breath_scale_eased`. `wall_base_color_flash_breath_eased(blend,
alpha, flash, t)` (~line 859): eased tint plus identical alpha guards
(non-finite -> 1.0, finite clamped 0..=1), `Color::linear_rgba`. Runtime
wiring `update_zone_wall`: height breath uses
`zone_wall_height_breath_eased(time.elapsed_secs())` (~line 1061) and
material colour uses `wall_base_color_flash_breath_eased(danger, alpha,
flash, time.elapsed_secs())` (~line 1067); eased alpha pulse (#1165), flash
easing, danger blend, transform/visibility/material-write guards untouched.
Module, helper and `update_zone_wall` comments updated; legacy raw helpers
(`zone_wall_height_breath`, `wall_tint_breath_scale`,
`wall_tint_rgb_flash_breath`, `wall_base_color_flash_breath`) keep their
bodies/signatures and are marked `#[allow(dead_code)]` compatibility/test
helpers. Tests added (3):
`zone_wall_height_breath_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 1337), `wall_tint_breath_scale_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 2953) and `zone_wall_flash_breath_eased_parity_bounds_and_alpha_guard`
(~line 3055); 1136 tests at merge on its base 180fe2c (1133 baseline + 3);
main 651dfbc now carries both merged code PRs (#1182 + #1183), expected
1139 tests.

Eased grapple rope pulse and flicker (#1185): `crates/client/src/game.rs`
graphics polish continuing the eased zone-wall (#1165, #1183), HUD (#1176,
#1182) and main-menu (#1180) breathing pulses. While attached, the gizmo rope
line used raw-sine colour helpers -- slow warm base-to-glow pulse
`grapple_rope_color(t)` at `GRAPPLE_ROPE_PULSE_RAD_PER_S` 6.0 and quick
energy hum `grapple_rope_flicker(t)` (`1.0 + GRAPPLE_ROPE_FLICKER_AMP` 0.07
* `sin(t * GRAPPLE_ROPE_FLICKER_RAD_PER_S)` 23.0) composed per sRGB RGB
channel by `grapple_rope_color_at(t)` -- and runtime `draw_grapple` now uses
cubic-smoothstep-eased display curves with zero slope at crest/trough and
faster shoulders, matching legacy at crest/trough/crossings. Three new
documented pure public helpers right after `grapple_rope_color_at` (~lines
7565-7631): `grapple_rope_color_eased(t)` (~line 7581): non-finite `t` ->
`GRAPPLE_ROPE_BASE_COLOR` exactly; `w = (0.5 + 0.5 * sin(t * 6.0)).clamp(0.0,
1.0)`, `e = w*w*(3 - 2*w)`, per-channel sRGB lerp `GRAPPLE_ROPE_BASE_COLOR`
(1.0, 0.62, 0.2) -> `GRAPPLE_ROPE_GLOW_COLOR` (1.0, 0.86, 0.48), opaque,
bounded, `t = 0` midpoint, period `TAU / 6.0`.
`grapple_rope_flicker_eased(t)` (~line 7607): non-finite `t` -> 1.0; `w =
(0.5 + 0.5 * sin(t * 23.0)).clamp(0.0, 1.0)` smoothstep `e`, returns `1.0 +
GRAPPLE_ROPE_FLICKER_AMP * (2 * e - 1.0)` bounded 0.93..=1.07, positive,
`t = 0` -> 1.0. `grapple_rope_color_at_eased(t)` (~line 7624): non-finite `t`
-> `GRAPPLE_ROPE_BASE_COLOR`; `Color::srgba` of eased pulse sRGB channels
multiplied by eased flicker with alpha preserved (channels may exceed 1.0 at
the flicker crest, like legacy). Runtime wiring `draw_grapple` (~line 7662):
`gizmos.line(weapon_tip(cam_tf), local.state.grapple.anchor,
grapple_rope_color_at_eased(time.elapsed_secs()))`; endpoints/geometry
unchanged. Module header, helper and `draw_grapple` docs updated; legacy raw
helpers (`grapple_rope_color`, `grapple_rope_flicker`, `grapple_rope_color_at`)
keep their bodies/signatures and are marked `#[allow(dead_code)]`
compatibility/test helpers. Tests added (3):
`grapple_rope_color_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 19966),
`grapple_rope_flicker_eased_matches_legacy_at_peaks_and_guards_non_finite`
(~line 20065) and
`grapple_rope_color_at_eased_composes_eased_pulse_and_flicker` (~line 20117);
1142 tests at merge (1139 baseline + 3; rebased onto e45bcc0).

### Test matrices and knobs

```sh
AA_TEST=1 cargo run -p client                     # AA test geometry (poles, fences, stairs)
SERVER_FAKE_LAG_MS=150 SERVER_FAKE_JITTER_MS=20 SERVER_FAKE_LOSS_PCT=5 cargo run -p server
BR_SERVER=127.0.0.1:7777 BR_NAME=alice cargo run -p client
BOT_SEED=42 cargo run -p server -- --bots 8 --seconds 20
```

The fake-lag variables wrap the server's UDP send/receive queues, so you
can reproduce the milestone-2/3 acceptance conditions (150 ms ping, jitter,
loss) from a terminal without a proxy in between.

## What works, what doesn't

Working, in the current build:

- One shared voxel test map (64 m, fixed seed) used by the server
  simulation, the renderer, and client prediction. Same grid everywhere,
  which is what makes rollback boring instead of exciting.
- Deterministic 60 Hz movement in a pure function (`shared::step`) shared
  by client and server: sprint/slide/slide-jump (measured 1.22x sprint
  distance over 10 s in the unit benchmark), mantle, step-up, swept
  capsule-vs-voxel collision, and swimming (buoyant sink, jump-to-swim-up,
  horizontal drag; water voxels are pass-through, no drowning in v1).
- Grapple with server validation: range, line of sight, cooldown, cancel
  rules. A spoofed grapple at the sky gets rejected and the client rolls
  back without a rubber-band.
- Server-authoritative UDP netcode: input batches every 2 ticks carrying
  the last 3 unacked inputs, acks at 30 Hz, snapshots at 20 Hz with
  distance-based interest, reconciliation (ignore < 3 cm, replay with a
  decaying visual offset up to 1.1 m, snap beyond that), remote players
  interpolated 100 ms in the past.
- Hitscan combat with lag compensation: fire requests rewind up to 250 ms
  against a 1 s hitbox history, origin validated against the shooter's
  server position, shield-then-health damage from the weapons table.
- Match loop basics server-side: spawn spread, zone shrink and damage,
  death, winner declaration.
- Economy: token balances behind a `Store` trait, daily 6-slot shop
  rotation by server day, purchase validation, and a SQLite store
  (`SqliteStore`, append-only audit) wired into the live server — the
  UDP server persists wallets to `battle.db` (`BR_DB` env to relocate);
  bots/tests use an in-memory store. Joining grants 1000 tokens.
- Lobby flow: Minecraft-style main menu (dirt backdrop, beveled stone
  buttons, angled yellow splash text that re-rolls on each return to the
  main menu — Back from a sub-screen or returning from a match — via
  deterministic seed progression, with the startup splash unchanged; the
  splash's scale pulse comes from the pure guarded `splash_pulse_scale`
  helper with named constants `SPLASH_PULSE_AMP = 0.09` and
  `SPLASH_PULSE_RAD_PER_S = 6.0` (same 1.09 crest / 0.91 trough shape as
  before for finite time, while non-finite time rests at exactly 1.0
  instead of writing NaN into the UI transform). Since #1174 the runtime
  `pulse_splash` (~lines 2625-2628) drives all four splash channels from
  the cubic-smoothstep-eased `splash_pulse_scale_eased`,
  `splash_pulse_tint_eased`, `splash_pulse_rotation_deg_eased` and
  `splash_pulse_bob_px_eased` helpers via the shared
  `splash_breath_weight_eased(t)` weight (zero slope at crest/trough,
  faster shoulders, matching the legacy raw helpers at crests, troughs and
  crossings, with the same bounds and non-finite fallbacks below); the
  legacy raw helpers described below stay unchanged for compatibility and
  tests. Its colour breathes in
  sync with that wobble: pure guarded `splash_pulse_tint(t)` interpolates
  each channel with the same `s = 0.5 + 0.5 * sin(t * SPLASH_PULSE_RAD_PER_S)`
  phase from classic splash yellow `SPLASH_TINT_BASE_RGB` `[1.0, 0.98,
  0.28]` at the trough to paler, brighter gold `SPLASH_TINT_CREST_RGB`
  `[1.0, 1.0, 0.55]` at the crest (so the scale crest is also the
  brightest tint; the midpoint tint sits at `t = 0` / scale 1.0, period
  `TAU / SPLASH_PULSE_RAD_PER_S`), falling back to base yellow for
  non-finite time; `SPLASH_YELLOW` derives from `SPLASH_TINT_BASE_RGB` so
  the spawn colour and trough tint are identical. The splash tilt also
  sways around its resting `SPLASH_BASE_ROT_DEG = -14` deg by
  `SPLASH_ROT_AMP_DEG = 2.5` deg via pure guarded
  `splash_pulse_rotation_deg(t)`: `SPLASH_BASE_ROT_DEG + SPLASH_ROT_AMP_DEG
  * sin(t * SPLASH_PULSE_RAD_PER_S)` (same sine phase as the scale/tint
  pulse, so the tilt is most upright at -11.5 deg on the scale crest and
  flattest at -16.5 deg on the trough, sits at the -14 deg base at `t = 0`
  / scale 1.0, stays bounded -16.5..=-11.5 deg, finite, deterministic with
  period `TAU / SPLASH_PULSE_RAD_PER_S`; non-finite time falls back to the
  resting -14 deg tilt). The splash also floats vertically via pure guarded
  `splash_pulse_bob_px(t)`: `SPLASH_BOB_AMP_PX * sin(t *
  SPLASH_PULSE_RAD_PER_S)` with `SPLASH_BOB_AMP_PX = 2.0` px (same sine
  phase as the scale/tint/rotation pulse, so the splash floats +2 px up on
  screen at the pulse crest and -2 px down at the trough, sits at 0 px at
  zero crossings, stays bounded -2.0..=2.0 px, finite, deterministic with
  period `TAU / SPLASH_PULSE_RAD_PER_S`; non-finite time falls back to
  rest 0.0). `pulse_splash` writes the rotation to the splash
  `UiTransform.rotation` alongside the scale, bob and tint writes, writing
  the bob to `UiTransform.translation` as `(0, -bob)` (screen Y grows
  downward, so a positive bob floats the splash up), and the
  splash spawn uses the same `SPLASH_BASE_ROT_DEG` resting constant;
  `pulse_splash` writes the tint to the splash `TextColor` only when it
  changed. The main-menu wordmark (`BATTLE ROYALE`) now also breathes
  slowly in colour via pure guarded `wordmark_tint(t)` / `wordmark_color(t)`
  legacy helpers (since #1180 the runtime uses the cubic-smoothstep-eased
  `wordmark_tint_eased(t)` / `wordmark_color_eased(t)`, see the #1180 entry
  above): `s = 0.5 + 0.5 * sin(t * WORDMARK_BREATH_RAD_PER_S)` with
  `WORDMARK_BREATH_RAD_PER_S = 1.4` rad/s (~4.5 s per cycle, much slower
  than the splash's 6.0 rad/s wobble) linearly interpolates each channel
  from the calm silver-white trough `WORDMARK_TINT_BASE_RGB = [0.90, 0.90,
  0.92]` to the pure white crest `WORDMARK_TINT_CREST_RGB = [1.0, 1.0,
  1.0]` (`t = 0` sits at the midpoint `[0.95, 0.95, 0.96]`; non-finite
  time returns the base trough tint; always opaque, finite, each channel
  bounded between base and crest, period `TAU / 1.4`, deterministic), and
  `wordmark_color(t)` wraps that tint in `Color::srgb`. The wordmark also
  gently breathes its scale in sync with the colour breath via the pure
  guarded `wordmark_breath_scale(t)` legacy helper (`WORDMARK_BREATH_SCALE_AMP
  = 0.025`): `1.0 + 0.025 * sin(t * 1.4)` (non-finite `t` returns 1.0;
  bounded 0.975..=1.025, always positive, periodic with `TAU / 1.4` (~4.5 s),
  finite and deterministic), so the crest is pure white at 1.025 and the
  trough is silver-white at 0.975 (since #1180 the runtime uses
  `wordmark_breath_scale_eased(t)`; see the #1180 entry above). The spawn
  `shadowed_label` entity is tagged with `(WordmarkText,
  UiTransform::IDENTITY)` and `pulse_wordmark` queries `(&mut TextColor,
  &mut UiTransform), With<WordmarkText>` and writes
  `wordmark_color_eased(t)` to `TextColor` plus `UiTransform.scale =
  Vec2::splat(wordmark_breath_scale_eased(t))` only when changed (translation,
  rotation, shadow and layout untouched), registered right after
  `pulse_splash` in the chained Update tuple; the spawn colour literal
  `Color::srgb(0.97, 0.97, 0.97)`, tint breath helpers and all existing
  splash helpers/constants/system stay unchanged. The footer
  controls hint text (`footer_hint_text`) now also breathes its `TextColor`
  from the muted grey trough `FOOTER_HINT_TINT_BASE_RGB = [0.65, 0.65,
  0.68]` to the brighter, slightly cooler grey crest
  `FOOTER_HINT_TINT_CREST_RGB = [0.82, 0.84, 0.90]` at
  `FOOTER_HINT_BREATH_RAD_PER_S = 1.75` rad/s (~3.6 s cycle, distinct from
  the wordmark's 1.4 rad/s) via pure guarded `footer_hint_tint(t)` /
  `footer_hint_color(t)` legacy helpers (since #1180 the runtime uses the
  cubic-smoothstep-eased `footer_hint_tint_eased(t)` /
  `footer_hint_color_eased(t)`, see the #1180 entry above): non-finite time
  returns
  `FOOTER_HINT_TINT_BASE_RGB` (base trough); otherwise `s = 0.5 + 0.5 *
  sin(t * 1.75)` linearly interpolates each channel from base (`s = 0`
  trough) to crest (`s = 1`), with `t = 0` at the midpoint `(0.735, 0.745,
  0.79)`, always opaque, finite, each channel bounded base..crest, periodic
  with `TAU / 1.75`, deterministic; `footer_hint_color(t)` wraps the tint in
  `Color::srgb`. In `spawn_menu` the footer hint `shadowed_label` return is
  bound as `hint` and tagged with the `FooterHintText` marker, and
  `pulse_footer_hint` writes `footer_hint_color_eased(t)` to its `TextColor`
  only when changed, registered right after `pulse_wordmark` in the chained
  Update tuple; the spawn colour literal `Color::srgb(0.65, 0.65, 0.68)`,
  version label, wordmark/splash helpers and footer layout stay unchanged.
  The footer controls hint now also bobs gently upward in sync with its tint
  breath via the pure guarded `footer_hint_bob_px(t)` legacy helper
  (`FOOTER_HINT_BOB_PX = 1.5`; since #1180 the runtime uses the
  cubic-smoothstep-eased `footer_hint_bob_px_eased(t)`, see the #1180 entry
  above): non-finite `t` returns 0.0 exactly;
  otherwise `s = 0.5 + 0.5 * sin(t * 1.75)` (same phase as the tint breath:
  0 at the trough, 1 at the crest) and it returns `FOOTER_HINT_BOB_PX * s`
  (`1.5 * (0.5 + 0.5 * sin(t * 1.75))`), so the hint sits at 0 px at the
  tint trough and rises to 1.5 px at the tint crest (bounded 0.0..=1.5 px,
  non-negative, periodic with `TAU / 1.75` ~3.59 s, finite deterministic).
  In `spawn_menu` the footer hint entity now inserts `(FooterHintText,
  UiTransform::IDENTITY)` and `pulse_footer_hint` queries `(&mut TextColor,
  &mut UiTransform), With<FooterHintText>`, writing
  `UiTransform.translation = Val2::new(Val::Px(0.0), Val::Px(-bob))`
  (negative Y = upward on screen) alongside the `TextColor` write only when
  changed; translation x/scale/rotation and the tint breath stay unchanged.
  The full-screen dark warm backdrop overlay behind the menu content now
  also gently breathes its alpha around `MENU_BACKDROP_ALPHA_BASE = 0.40`
  by `+/-MENU_BACKDROP_BREATH_AMP` (0.05) at
  `MENU_BACKDROP_BREATH_RAD_PER_S = 0.9` rad/s (~6.98 s cycle) via pure
  guarded `menu_backdrop_alpha(t)` = `0.40 + 0.05 * sin(t * 0.9)` legacy and
  `menu_backdrop_color(t)` helpers (non-finite time returns base alpha 0.40
  exactly; bounded 0.35..=0.45, always positive so it never hides the
  overlay, periodic with `TAU / 0.9`, finite and deterministic);
  `menu_backdrop_color(t)` = `Color::srgba` of fixed `MENU_BACKDROP_RGB =
  [0.03, 0.02, 0.015]` with `menu_backdrop_alpha(t)` (non-finite time gives
  base alpha 0.40 exactly). Since #1180 the runtime breathes via the
  cubic-smoothstep-eased `menu_backdrop_alpha_eased(t)` /
  `menu_backdrop_color_eased(t)` helpers (see the #1180 entry above). The
  existing overlay spawn in `spawn_menu` is tagged with the
  `MenuBackdropOverlay` marker and starts at the unchanged static
  `menu_backdrop_color(0.0)`, and the new `breathe_menu_backdrop` system
  writes `BackgroundColor(menu_backdrop_color_eased(time.elapsed_secs()))`
  only when changed, registered right after `pulse_footer_hint` in the chained Update
  tuple; dirt backdrop, footer, panels and other menu elements stay
  unchanged.
  Splash text,
  re-roll logic
  (`reroll_splash_on_main_open` / `next_splash`), scale pulse, tint
  breath, rotation sway, font, shadow and all buttons/screens are unchanged;
  active, unpressed, hovered or keyboard-selected menu buttons now also
  gently breathe around their hover scale via pure guarded
  `menu_button_pulse_scale(t)` = `1.0 + 0.02 * sin(t * 4.0)` (amplitude
  `MENU_BTN_PULSE_AMP = 0.02`, rate `MENU_BTN_PULSE_RAD_PER_S = 4.0` rad/s,
  non-finite time resting at exactly 1.0; bounded 0.98..=1.02, period
  TAU/4.0, ~1.57 s) through pure
  `menu_button_animated_scale(active, selected, hovered, pressed, t)`,
  which multiplies the static `menu_button_scale` value by the pulse only
  while `active && (selected || hovered) && !pressed` (inactive, resting and
  pressed buttons return the exact static scale); `style_menu_buttons` takes
  `time: Res<Time>` and calls it with `time.elapsed_secs()`, while
  `menu_button_scale`, `btn_color`, hover sound tracking and
  `next_hovered` stay unchanged; the active, hovered or keyboard-selected
  unpressed button's blue-grey fill also breathes in sync with the scale
  pulse from `MENU_BTN_HOVER_RGB = [0.52, 0.57, 0.69]` at the pulse trough
  to `MENU_BTN_HOVER_CREST_RGB = [0.64, 0.70, 0.84]` at the crest via pure
  guarded `menu_button_pulse_color(t)` (`s = 0.5 + 0.5 * sin(t * 4.0)`, so
  `t = 0` sits at the midpoint `[0.58, 0.635, 0.765]`; non-finite time
  returns the base hover fill exactly; always opaque, finite, each channel
  bounded between base and crest, period TAU/4.0), and pure
  `menu_button_color_at(active, selected, hovered, pressed, t)` returns
  that pulse colour only for `active && (selected || hovered) && !pressed`
  and otherwise the exact unchanged `btn_color(false, selected, hovered,
  pressed)` fill (normal/hover/pressed), wired in `style_menu_buttons` as
  `*bg = BackgroundColor(menu_button_color_at(active, selected, hovered.0,
  pressed, t))`; `BTN_HOVER` now derives from `MENU_BTN_HOVER_RGB` (same
  value), `BTN_NORMAL` `[0.44, 0.44, 0.45]` and `BTN_PRESSED` `[0.30,
  0.30, 0.32]` stay untouched, and the `menu_button_scale` /
  `menu_button_pulse_scale` / `menu_button_animated_scale` bodies are
  unchanged; the label text of the active hovered or keyboard-selected
  unpressed button now also warms in sync with the fill/scale pulse from
  its spawn colour toward `MENU_BTN_LABEL_CREST_RGB = [1.0, 0.93, 0.76]`
  (warm sunlit cream) at the same 4.0 rad/s pulse via pure guarded
  `menu_button_label_pulse_color(base, t)` (`s = 0.5 + 0.5 * sin(t * 4.0)`,
  each sRGB channel interpolated linearly from `base` at the trough to the
  crest, preserving `base`'s alpha; non-finite time returns `base`
  exactly; a white base sits at the `t = 0` midpoint `(1.0, 0.965, 0.88)`;
  each channel bounded base..crest, period TAU/4.0, deterministic) and
  `menu_button_label_color_at(base, active, selected, hovered, pressed,
  t)`, which returns the pulse colour only while `active && (selected ||
  hovered) && !pressed` and `base` exactly otherwise; a
  `MenuBtnLabel { button, base }` marker is inserted on each button label
  entity in `menu_button_sized`, and `style_menu_button_labels` (registered
  right after `style_menu_buttons` in the chained Update tuple) writes
  `TextColor` only when changed; pressed, resting and inactive labels keep
  their exact spawn colour, and the existing fill/scale pulses and helpers
  are unchanged; the active hovered or keyboard-selected unpressed button
  also nudges 4 px right of its resting spot via pure
  `menu_button_nudge_px(active, selected, hovered, pressed)` (documented
  `MENU_BTN_HOVER_NUDGE_PX = 4.0`, HUD px, positive = right; returns 4.0
  for the same active set as the scale/fill/label pulse `active &&
  (selected || hovered) && !pressed` and exactly 0.0 for pressed, resting
  and inactive combinations; finite, bounded 0.0..=4.0, deterministic),
  written in `style_menu_buttons` as
  `UiTransform.translation = Val2::new(Val::Px(nudge), Val::Px(0.0))` only
  when changed, so active hovered/selected unpressed buttons sit 4 px right
  of their resting spot while pressed, resting and inactive buttons stay
  at 0; fill colour pulse (`menu_button_color_at`), scale pulse
  (`menu_button_animated_scale`), hover sound edge, label styling and other
  menu systems unchanged;
  rows:
  Play, Settings, Credits, Controls,
  and a Quit row at index 4 that exits the app cleanly) with persistent
  settings (quality/AA/
  render scale/resolution/fullscreen/volumes (Master, Music, Sfx, and UI
  and Ambience rows since #1140; since #1147 every volume row steps and
  saves even when the optional `AudioSettings` resource is absent,
  falling back to the persisted value, and updates live bus + persisted
  together when audio is present)/sensitivity, field of view
  (60-110 deg, the world-camera base the sprint kick adds to), effects
  density (Auto/50%/75%/100% particle multiplier over the quality preset),
  plus a Reset to defaults row, `settings.ron`). The Settings header hint
  and footer summary list the in-game F2-F8 hotkeys (quality, AA, CAS,
  wireframe, fog, mute, audio debug), matching the Controls screen and HUD
  help: the static footer reads `Changes save automatically | In-game:
  F2 preset / F3 AA / F4 CAS / F5 wireframe / F6 fog / F7 mute / F8 audio
  debug`, and the header's fallback branches (before live quality state
  is available) append `(F2 preset / F3 AA / F4 CAS / F5 wireframe / F6
  fog / F7 mute / F8 audio debug also work in game)` on a second line
  (unchanged); once live quality state is available, the single-line
  live-state header instead renders `Quality {..} | AA {..} | scale {:.2}
  | {w}x{h} {fullscreen|windowed} | FOV {:.0} deg | CAS {on|off} |
  wireframe {on|off} | fog {preset|clear|dense} | mute {on|off}`: the live
  world FOV segment (clamped to 60..=110 deg, non-finite values falling
  back to 75 deg) sits between the resolution/windowed segment and the
  live F4/F5/F6 state suffix, which reflects the live CAS/wireframe/fog
  state (fog cycles preset/clear/dense modulo the 3-mode cycle). The live
  header now also appends the live F7 mute state (`| mute on` or
  `| mute off`, from `AudioSettings.muted` via `settings_live_audio_text`;
  a missing audio resource or unmuted renders `mute off`) after that
  CAS/wireframe/fog segment, followed by the live F8 audio-debug gizmos
  state (`| gizmos on` or `| gizmos off`, from `AudioStats.debug_gizmos`
  via `settings_live_debug_text`; a missing stats resource or off renders
  `gizmos off`), while both fallback hint branches ignore the audio and
  stats resources and remain byte-identical (no mute or gizmos segments),
  and the live header stays single-line.
  → Ready → server lobby countdown (inputs frozen) → match start.
  A Controls screen on the main menu lists the live key bindings (with
  mouse-wheel weapon cycling, the in-game F2/F3/F4/F5/F6 graphics hotkeys
  (quality, AA, CAS, wireframe, fog), F7 mute, F8 audio debug, F10 HUD
  toggle, F11 fullscreen, and F12: screenshot) plus the gamepad mapping
  (sticks move/look, RT fire / LT grapple / LB sprint / A jump / B
  slide, labels corrected in #1159 to match `game.rs`; holding RT also
  auto-fires automatic weapons since #1151 and the stale `(tap)` note is
  gone since #1159)
  and the fixed gamepad actions line (`Gamepad actions: X reload / Y pick
  up / D-pad Left/Right cycle weapons`, right after the gamepad mapping
  entry) plus the gamepad menus line (`Gamepad menus: D-pad navigate /
  Left-Right adjust / A select / B back`, right after it) plus the gamepad
  utility info line (`Gamepad info: Select: scoreboard / Start: help`,
  #1120, right after `Gamepad menus:` and before `In-game keys:`; hold
  Select for the scoreboard, press Start to toggle help; 19 lines total in
  the auto-sized panel), and the
  main-menu footer hint line
  lists F11 fullscreen and F12 screenshot too and since #1130 ends with the
  compact gamepad navigation segment `Pad: D-pad navigate | A select | B
  back` after the keyboard hints; pressing F12 on any screen saves
  a numbered screenshot to `screenshots/shot_NNNN.png` (the directory is
  git-ignored) and shows a brief bottom-centre `Screenshot saved:
  shot_NNNN.png` toast for 1.4 s, fading out over its final 0.4 s. Its fade
  alpha is eased by the public pure helper
  `screenshot_toast_alpha_eased(timer)`: non-finite or non-positive timers
  return 0.0; otherwise fade progress
  `f = (timer / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0)`
  (`SCREENSHOT_TOAST_FADE_S = 0.4`) is shaped by the cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `s`. It holds 1.0 for
  timer >= 0.4 and reaches 0.0 at timer <= 0 (negative timers clamp),
  matches the legacy linear `screenshot_toast_alpha` at the endpoints and
  the midpoint (timer 0.2, `f = s = 0.5` -> 0.5), stays brighter early in
  the fade (timer 0.3, `f = 0.75`, `s = 0.84375` vs legacy 0.75) and
  dimmer near expiry (timer 0.1, `f = 0.25`, `s = 0.15625` vs legacy 0.25)
  with zero velocity at the start of the fade tail and at expiry; always
  finite, bounded 0.0..=1.0, non-decreasing as `timer` grows, deterministic
  and pure. While visible, this eased fade envelope is modulated by a
  gentle breathing alpha pulse via the public pure helper
  `screenshot_toast_pulse_alpha_eased(timer, t)`: `base =
  screenshot_toast_alpha_eased(timer)`, returning 0.0 when `base <= 0.0`
  (so the fade tail and hide gate are respected); non-finite `t` uses 0.0,
  otherwise `s = 0.5 + 0.5 * sin(t * SCREENSHOT_TOAST_PULSE_RAD_PER_S)`
  (`SCREENSHOT_TOAST_PULSE_RAD_PER_S = 6.0`, multiplier range
  `SCREENSHOT_TOAST_PULSE_MIN = 0.78`..1.0) and it returns
  `base * (SCREENSHOT_TOAST_PULSE_MIN + (1.0 - SCREENSHOT_TOAST_PULSE_MIN) * s)`,
  so the pulse crest equals `base` and the trough is `base * 0.78` (at
  timer 0.2, eased base 0.5: crest 0.5, trough 0.39, non-finite `t`
  midpoint factor 0.89 -> 0.445), always within `base * 0.78..=base`, zero
  when `base` is zero, periodic with `TAU / 6.0`, finite, deterministic
  and pure. `update_screenshot_toast` reads
  `let alpha = screenshot_toast_pulse_alpha_eased(toast.timer, t);`.
  Its text is tinted a soft success green
  (`SCREENSHOT_TOAST_RGB = [0.72, 1.0, 0.82]`, the trough) whose colour
  now breathes in sync with the alpha pulse: `screenshot_toast_tint_at(t)`
  interpolates each channel from the base green (trough) to the paler,
  brighter crest `SCREENSHOT_TOAST_TINT_CREST_RGB = [0.88, 1.0, 0.9]`
  with `s = 0.5 + 0.5 * sin(t * 6.0)` (same phase as the pulse, so the
  alpha crest and brightest tint coincide; non-finite time returns the
  base tint; t=0 is the midpoint `[0.8, 1.0, 0.86]`; every channel is
  bounded between base and crest; period TAU/6.0), and
  `screenshot_toast_color_at(alpha, t)` composes that tint with the same
  guarded alpha as unchanged `screenshot_toast_color(alpha)` (alpha
  clamped 0..=1, non-finite or negative alpha -> 0), wired in
  `update_screenshot_toast` as `screenshot_toast_color_at(alpha, t)`,
  and its font size now pops at arm time from the 18 px base
  (`SCREENSHOT_TOAST_BASE_FONT_PX`) up to 21.96 px (scale factor 1.22,
  `SCREENSHOT_TOAST_POP_SCALE_AMP = 0.22`) and settles quadratically back
  to 18 px over `SCREENSHOT_TOAST_POP_S = 0.24` s via the public pure
  helper `screenshot_toast_font_size_eased(timer)`: non-finite or
  non-positive timers return 18 px; otherwise `elapsed =
  (SCREENSHOT_TOAST_S - timer).max(0.0)`, `t = (1.0 - elapsed /
  SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0)`, `s = t * t` and it returns
  `18 * (1 + 0.22 * s)`. Arm-time peak 21.96 px (at timer
  `SCREENSHOT_TOAST_S = 1.4`), half-pop 18.99 px, quarter-elapsed
  20.2275 px, three-quarter-elapsed 18.2475 px, settled/tail 18 px;
  over-armed timers (above the 1.4 s lifetime) clamp to the arm peak (the
  pop itself settles at the 18 px base by timer 1.16). Always finite,
  bounded 18..=21.96 px, non-decreasing as `timer` grows toward arm and
  deterministic; it equals the legacy linear `screenshot_toast_font_size`
  at both endpoints, sits strictly inside it (lower font) between, settles
  faster initially and has zero slope at the pop end. Written to the pooled
  text node's `TextFont` only when changed. In sync with that font-size pop
  the toast also slides up into place on arm via the public pure helper
  `screenshot_toast_slide_px_eased(timer)` with
  `SCREENSHOT_TOAST_SLIDE_PX = 8.0`: non-finite timers return 0; otherwise
  `elapsed = (SCREENSHOT_TOAST_S - timer).max(0.0)`,
  `t = (elapsed / SCREENSHOT_TOAST_POP_S).clamp(0.0, 1.0)`, `rest = 1 - t`
  and it returns `8 * rest * rest`. At arm (`SCREENSHOT_TOAST_S = 1.4`) it
  starts 8 px below its resting position and settles quadratically to 0
  over `SCREENSHOT_TOAST_POP_S` (0.24 s; settled by timer 1.16): arm 8 px,
  half-pop 2.0 px, quarter-elapsed 4.5 px, three-quarter-elapsed 0.5 px,
  settled/tail 0 px; negative or settled timers return 0, over-armed timers
  clamp at the full 8 px, always finite, bounded 0..=8 px, non-decreasing
  as the timer grows toward arm time and deterministic; it equals the
  legacy linear `screenshot_toast_slide_px` at the endpoints, sits strictly
  inside it (smaller slide) between, settles faster initially and has zero
  slope at the pop end. `spawn_screenshot_toast` adds `UiTransform::IDENTITY` to the
  pooled toast, and `update_screenshot_toast` writes the offset to the
  node's `UiTransform.translation` y as `+slide` (positive Y = downward,
  since screen Y grows downward) only when changed. The `Screenshot saved:
  shot_NNNN.png` line text, breathing tint, breathing pulse alpha, fade
  envelope, hide gate, stacking position (72 px) and pooling are unchanged.
  During the final `SCREENSHOT_TOAST_FADE_S` (0.4 s) fade-out tail the toast
  also drifts upward by up to `SCREENSHOT_TOAST_EXIT_PX = 6.0` px via pure
  guarded `screenshot_toast_exit_px_eased(timer)`: non-finite timers return
  0, otherwise `remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S)`,
  `f = (1.0 - remaining / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0)` and
  cubic smoothstep `s = f * f * (3.0 - 2.0 * f)`, returning
  `SCREENSHOT_TOAST_EXIT_PX * s`. It is 0 while the timer is at or above 0.4
  (not yet fading), eases from 0 to 6 px with zero velocity at the start of
  the tail and near expiry, and clamps at 6 px for zero/negative timers;
  equal to the legacy linear `screenshot_toast_exit_px` at the hold, expiry
  and midpoint (timer 0.2, `f = s = 0.5` -> 3.0 px), trailing linear in the
  first half (timer 0.3, `f = 0.25`, `s = 0.15625` -> 0.9375 px) and leading
  it in the last quarter (timer 0.1, `f = 0.75`, `s = 0.84375` -> 5.0625 px),
  bounded 0.0..=6.0, non-increasing as the timer grows, finite,
  deterministic and pure. `update_screenshot_toast` computes
  `let exit = screenshot_toast_exit_px_eased(toast.timer);` and writes
  `Val2::new(Val::Px(0.0), Val::Px(slide - exit))` to
  `UiTransform.translation` (positive Y = downward on screen, so subtracting
  `exit` lifts the text upward as it fades; the arm settle slide window and
  the fade-tail exit do not overlap). During that same final
  `SCREENSHOT_TOAST_FADE_S = 0.4` s fade tail the toast font size also recedes
  by up to `SCREENSHOT_TOAST_EXIT_SHRINK_FRAC = 0.12` (12%: 18 px -> 15.84 px
  at expiry) via the pure guarded
  `screenshot_toast_exit_shrink_scale_eased(timer)` helper: non-finite
  `timer` returns 1.0 (no shrink), otherwise
  `remaining = timer.clamp(0.0, SCREENSHOT_TOAST_FADE_S)`,
  `f = (1.0 - remaining / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0)`, cubic
  smoothstep `s = f * f * (3.0 - 2.0 * f)`, returning
  `1.0 - SCREENSHOT_TOAST_EXIT_SHRINK_FRAC * s`. It is 1.0 while
  `timer >= 0.4`, eases to 0.88 with zero velocity at the tail start and near
  expiry and clamps at 0.88 for zero/negative timers; equal to legacy
  `screenshot_toast_exit_shrink_scale` at the midpoint (timer 0.2 -> 0.94)
  and endpoints, trailing linear in the first half (timer 0.3 -> 0.98125)
  and leading in the last quarter (timer 0.1 -> 0.89875), always finite,
  bounded 0.88..=1.0, positive, non-decreasing as `timer` grows,
  deterministic and pure. `update_screenshot_toast` multiplies it with the
  eased `screenshot_toast_font_size_eased(toast.timer)` arm-time pop via
  `FontSize::Px(screenshot_toast_font_size_eased(toast.timer) *
  screenshot_toast_exit_shrink_scale_eased(toast.timer))` and drives the
  slide and exit with `let slide = screenshot_toast_slide_px_eased(toast.timer);`
  and `let exit = screenshot_toast_exit_px_eased(toast.timer);`, so the live
  font size spans 15.84 px..21.96 px (the pop settles at timer 1.16, well
  before the 0.4 s fade tail starts). Font pop, slide, exit float/shrink,
  tint breath, colour composition, fade/exit/hidden-branch logic, hide gate,
  stacking position and pooling are otherwise unchanged.
  The legacy linear helpers `screenshot_toast_alpha`,
  `screenshot_toast_pulse_alpha`, `screenshot_toast_font_size`,
  `screenshot_toast_slide_px`, `screenshot_toast_exit_px` and
  `screenshot_toast_exit_shrink_scale` keep their bodies/signatures unchanged
  and are marked `#[allow(dead_code)]` as compatibility/test curves.
  Pressing F7 mute or F8 audio debug shows a brief bottom-centre toast
  (`AUDIO MUTED`/`AUDIO ON`, `AUDIO DEBUG ON`/`AUDIO DEBUG OFF`) for
  1.2 s, fading out over its final 0.4 s, positioned above the F12
  screenshot toast (bottom 104 px vs 72 px). Its fade alpha is eased by the
  public pure helper `audio_toast_alpha_eased(timer)`: non-finite or
  non-positive timers return 0.0; otherwise fade progress
  `f = (timer / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0)`
  (`AUDIO_TOAST_FADE_S = 0.4`) is shaped by the cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `s`. It holds 1.0 for
  timer >= 0.4 and reaches 0.0 at timer <= 0 (negative timers clamp),
  matches the legacy linear `audio_toast_alpha` at the endpoints and the
  midpoint (timer 0.2, `f = s = 0.5` -> 0.5), stays brighter early in the
  fade (timer 0.3, `f = 0.75`, `s = 0.84375` vs legacy 0.75) and dimmer
  near expiry (timer 0.1, `f = 0.25`, `s = 0.15625` vs legacy 0.25) with
  zero velocity at the start of the fade tail and at expiry; always finite,
  bounded 0.0..=1.0, non-decreasing as `timer` grows, deterministic and
  pure. While visible, that eased fade envelope is modulated by a gentle
  breathing alpha pulse via the public pure helper
  `audio_toast_pulse_alpha_eased(timer, t)`: `base =
  audio_toast_alpha_eased(timer)`, returning 0.0 when `base <= 0.0` (so the
  fade tail and hide gate are respected); non-finite `t` uses 0.0,
  otherwise `s = 0.5 + 0.5 * sin(t * AUDIO_TOAST_PULSE_RAD_PER_S)`
  (`AUDIO_TOAST_PULSE_RAD_PER_S = 6.0`) and it returns
  `base * (AUDIO_TOAST_PULSE_MIN + (1.0 - AUDIO_TOAST_PULSE_MIN) * s)`
  (`AUDIO_TOAST_PULSE_MIN = 0.78`), so the pulse crest equals `base` and the
  trough is `base * 0.78` (at timer 0.2, eased base 0.5: crest 0.5, trough
  0.39, non-finite `t` midpoint factor 0.89 -> 0.445), always within
  `base * 0.78..=base`, zero when `base` is zero, periodic with
  `TAU / 6.0`, finite, deterministic and pure. `update_audio_toast` reads
  `let alpha = audio_toast_pulse_alpha_eased(toast.timer, t);` with the
  fade/exit/slide/pop/tint and hidden branch unchanged. The legacy linear
  `audio_toast_alpha` and `audio_toast_pulse_alpha` keep their
  bodies/signatures unchanged as compatibility/test curves (no dead-code
  attribute needed), and
  its text is now tinted per state via `audio_toast_tint_rgb` (exact-line,
  case-sensitive match: warm coral `[1.0, 0.62, 0.5]` for `AUDIO MUTED`,
  green `[0.62, 1.0, 0.72]` for `AUDIO ON`, cyan `[0.55, 0.9, 1.0]` for
  `AUDIO DEBUG ON`, cool grey `[0.82, 0.86, 0.92]` for `AUDIO DEBUG OFF`,
  and white `[1.0, 1.0, 1.0]` fallback for empty/unrecognised lines),
  composed with that breathing pulse alpha, and that tint now breathes
  toward white in sync with the alpha pulse: `audio_toast_tint_at(text, t)`
  starts from the message base tint `audio_toast_tint_rgb(text)` and pulls
  each channel toward `[1.0, 1.0, 1.0]` by
  `AUDIO_TOAST_TINT_CREST_PULL = 0.35` times the same
  `0.5 + 0.5 * sin(t * 6.0)` pulse phase (trough = base tint unchanged,
  crest = 35% lighter toward white; non-finite time returns the base tint;
  every channel bounded between base and 1.0; white default text stays
  white; period TAU/6.0), wired in `update_audio_toast` as
  `audio_toast_tint_at(&toast.text, t)` in place of
  `audio_toast_tint_rgb(&toast.text)` with `audio_toast_tint_rgb`
  unchanged, and its
  font size now pops at arm time from the 18 px base
  (`AUDIO_TOAST_BASE_FONT_PX`) up to 21.96 px (scale factor 1.22,
  `AUDIO_TOAST_POP_SCALE_AMP = 0.22`) and settles quadratically back to
  18 px over `AUDIO_TOAST_POP_S = 0.24` s via the public pure helper
  `audio_toast_font_size_eased(timer)`: non-finite or non-positive timers
  return 18 px; otherwise `elapsed = (AUDIO_TOAST_S - timer).max(0.0)`,
  `t = (1.0 - elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0)`, `s = t * t`
  and it returns `18 * (1 + 0.22 * s)`. Arm-time peak 21.96 px (at timer
  `AUDIO_TOAST_S = 1.2`), half-pop 18.99 px, quarter-elapsed 20.2275 px,
  three-quarter-elapsed 18.2475 px, settled/tail 18 px; over-armed timers
  (above the 1.2 s lifetime) clamp to the arm peak. Always finite, bounded
  18..=21.96 px, non-decreasing as `timer` grows toward arm and
  deterministic; it equals the legacy linear `audio_toast_font_size` at
  both endpoints, sits strictly inside it (lower font) between, settles
  faster initially and has zero slope at the pop end. Written to the pooled
  text node's `TextFont` only when changed. In sync with that font-size pop
  the toast also slides up into place on arm via the public pure helper
  `audio_toast_slide_px_eased(timer)` with `AUDIO_TOAST_SLIDE_PX = 8.0`:
  non-finite timers return 0; otherwise
  `elapsed = (AUDIO_TOAST_S - timer).max(0.0)`,
  `t = (elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0)`, `rest = 1 - t` and
  it returns `8 * rest * rest`. At arm (`AUDIO_TOAST_S = 1.2`) it starts
  8 px below its resting position and settles quadratically to 0 over
  `AUDIO_TOAST_POP_S = 0.24` s (settled by timer 0.96): arm 8 px, half-pop
  2.0 px, quarter-elapsed 4.5 px, three-quarter-elapsed 0.5 px,
  settled/tail 0 px; negative or settled timers return 0, over-armed timers
  clamp at the full 8 px, always finite, bounded 0..=8 px, non-decreasing
  as the timer grows toward arm time and deterministic; it equals the
  legacy linear `audio_toast_slide_px` at the endpoints, sits strictly
  inside it (smaller slide) between, settles faster initially and has zero
  slope at the pop end. `spawn_audio_toast` adds `UiTransform::IDENTITY`
  to the pooled toast, and `update_audio_toast` writes the offset to the
  node's `UiTransform.translation` y as `+slide` (positive Y = downward,
  since screen Y grows downward) only when changed. During the final
  `AUDIO_TOAST_FADE_S = 0.4` s fade-out tail the toast also drifts upward
  by up to `AUDIO_TOAST_EXIT_PX = 6.0` px via the pure guarded cubic
  smoothstep `audio_toast_exit_px_eased(timer)`: non-finite timers return
  0, otherwise `remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S)`, fade
  progress `f = (1.0 - remaining / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0)`
  and `s = f * f * (3.0 - 2.0 * f)`, returning `6.0 * s`. It holds its
  resting height while timer >= 0.4 (0 px) and reaches 6 px at timer <= 0
  (negative timers clamp there), matching the legacy linear
  `audio_toast_exit_px` at both endpoints and the midpoint (timer 0.2,
  `f = s = 0.5`, 3.0 px), while trailing it early (timer 0.3, `f = 0.25`,
  `s = 0.15625`, 0.9375 px) and leading it late (timer 0.1, `f = 0.75`,
  `s = 0.84375`, 5.0625 px) with zero velocity at the tail start and near
  expiry; always finite, bounded 0.0..=6.0, non-increasing as the timer
  grows, deterministic. `update_audio_toast` composes the two as
  `Val2::new(Val::Px(0.0), Val::Px(slide - exit))` with
  `let exit = audio_toast_exit_px_eased(toast.timer);` (positive Y =
  downward, so subtracting `exit` lifts the text upward as it fades; the
  arm settle slide window and the fade-tail exit do not overlap). During
  that same final `AUDIO_TOAST_FADE_S = 0.4` s fade tail the toast font
  size also recedes by up to `AUDIO_TOAST_EXIT_SHRINK_FRAC = 0.12` (12%:
  18 px -> 15.84 px at expiry) via the pure guarded cubic smoothstep
  `audio_toast_exit_shrink_scale_eased(timer)` helper: non-finite `timer`
  returns 1.0 (no shrink), otherwise `remaining = timer.clamp(0.0,
  AUDIO_TOAST_FADE_S)`, `f = (1.0 - remaining / AUDIO_TOAST_FADE_S)
  .clamp(0.0, 1.0)`, `s = f * f * (3.0 - 2.0 * f)` and it returns
  `1.0 - 0.12 * s`, so it is 1.0 while `timer >= 0.4`, 0.88 at timer <= 0
  (negative timers clamp there), equals the legacy linear helper at the
  endpoints and midpoint (timer 0.2 -> 0.94), trails it at timer 0.3
  (0.98125) and leads at timer 0.1 (0.89875), and is always finite, bounded
  0.88..=1.0, positive, non-decreasing as `timer` grows and deterministic.
  `update_audio_toast` multiplies it with the eased
  `audio_toast_font_size_eased(toast.timer)` arm-time pop via
  `FontSize::Px(audio_toast_font_size_eased(toast.timer) *
  audio_toast_exit_shrink_scale_eased(toast.timer))` and drives the slide
  with `let slide = audio_toast_slide_px_eased(toast.timer);`, so the live
  font size spans 15.84 px..21.96 px (the pop settles at timer 0.96, well
  before the 0.4 s fade tail starts). Pop, slide, tint and hidden-branch
  logic are unchanged (the fade alpha and breathing pulse use the eased
  helpers above). The legacy linear helpers
  `audio_toast_font_size`, `audio_toast_slide_px`,
  `audio_toast_exit_px` and `audio_toast_exit_shrink_scale` keep their
  bodies/signatures unchanged (no dead-code attribute needed) as
  compatibility/test curves. The toast's line text, tint helpers and colour
  composition, hide gate, stacking position (104 px) and pooling are
  unchanged.
  Pressing F2 quality, F3 AA,
  F4 CAS, F5 wireframe or F6 fog shows the same kind of brief pooled
  bottom-centre toast (`QUALITY HIGH`, `AA TAA`, `CAS ON`, `WIREFRAME ON`,
  `FOG DENSE`, etc.) for 1.2 s, fading out over its final 0.4 s,
  positioned above both the audio toast and the screenshot toast (bottom
  136 px vs 104 px and 72 px). While visible, that F2-F6 toast's final
  `RENDER_TOAST_FADE_S` (0.4 s) fade-out tail follows a cubic smoothstep
  via the public pure helper `render_toast_alpha_eased(timer)`:
  non-finite or non-positive timers return 0.0; otherwise fade progress
  `f = (timer / RENDER_TOAST_FADE_S).clamp(0.0, 1.0)`, smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `s`. It holds 1.0 while
  timer >= 0.4 and reaches 0.0 at timer <= 0, matches the legacy linear
  `render_toast_alpha` at both endpoints and the midpoint (timer 0.2,
  `f = s = 0.5` -> 0.5), stays brighter early in the fade (timer 0.3,
  `f = 0.75`, `s = 0.84375` vs legacy 0.75) and fades gently near expiry
  (timer 0.1, `f = 0.25`, `s = 0.15625` vs legacy 0.25) with zero velocity
  at the start of the fade tail and at expiry; always finite, bounded
  0.0..=1.0, non-decreasing as `timer` grows, deterministic. That eased
  fade envelope is modulated by a gentle breathing alpha pulse via the
  public pure helper `render_toast_pulse_alpha_eased(timer, t)`:
  `base = render_toast_alpha_eased(timer)`, returning 0.0 when
  `base <= 0.0`; non-finite `t` uses 0.0, otherwise
  `s = 0.5 + 0.5 * sin(t * RENDER_TOAST_PULSE_RAD_PER_S)`
  (`RENDER_TOAST_PULSE_RAD_PER_S = 6.0`) and it returns
  `base * (RENDER_TOAST_PULSE_MIN + (1.0 - RENDER_TOAST_PULSE_MIN) * s)`
  (`RENDER_TOAST_PULSE_MIN = 0.78`), so the pulse crest equals `base` and
  the trough is `base * 0.78` (at timer 0.2, eased base 0.5: crest 0.5,
  trough 0.39, non-finite `t` midpoint factor 0.89 -> 0.445), always within
  `base * 0.78..=base`, zero when `base` is zero (so the fade tail and hide
  gate are respected), periodic with `TAU / 6.0`, finite and deterministic.
  Wired in `update_render_toast` as `let alpha =
  render_toast_pulse_alpha_eased(toast.timer, t);` in place of
  `render_toast_pulse_alpha(toast.timer, t)`, with the hide gate
  (`alpha <= 0.0` -> hidden) unchanged, and its text is
  now tinted per setting kind via `render_toast_tint_rgb` (gold
  `[1.0, 0.86, 0.45]` for quality, cyan `[0.55, 0.90, 1.0]` for AA, green
  `[0.62, 1.0, 0.68]` for CAS, magenta `[1.0, 0.62, 0.95]` for wireframe,
  pale blue `[0.78, 0.88, 1.0]` for fog, and white fallback for
  empty/unrecognised lines), composed with that breathing pulse alpha, and
  that tint now breathes toward white in sync with the alpha pulse:
  `render_toast_tint_at(text, t)` starts from the setting-kind base tint
  `render_toast_tint_rgb(text)` and pulls each channel toward
  `[1.0, 1.0, 1.0]` by `RENDER_TOAST_TINT_CREST_PULL = 0.35` times the
  same `0.5 + 0.5 * sin(t * 6.0)` pulse phase (trough = base kind tint
  unchanged, crest = 35% lighter toward white; non-finite time returns the
  base tint; every channel bounded between base and 1.0; white default
  text stays white; period TAU/6.0), wired in `update_render_toast` as
  `render_toast_tint_at(&toast.text, t)` in place of
  `render_toast_tint_rgb(&toast.text)` with `render_toast_tint_rgb`
  unchanged (the legacy linear `render_toast_alpha` and
  `render_toast_pulse_alpha` keep their bodies/signatures unchanged and
  are marked `#[allow(dead_code)]` as compatibility/test curves), and
  its font size now pops at arm time from the 18 px base
  (`RENDER_TOAST_BASE_FONT_PX`) up to 21.96 px (scale factor 1.22,
  `RENDER_TOAST_POP_SCALE_AMP = 0.22`) and settles quadratically back to
  18 px over `RENDER_TOAST_POP_S = 0.24` s via the public pure helper
  `render_toast_font_size_eased(timer)`: non-finite or non-positive timers
  return 18 px; otherwise `elapsed = (RENDER_TOAST_S - timer).max(0.0)`,
  `t = (1.0 - elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0)`, `s = t * t`
  and it returns `18 * (1 + 0.22 * s)`. Arm-time peak 21.96 px (at timer
  `RENDER_TOAST_S = 1.2`), half-pop 18.99 px, quarter-elapsed 20.2275 px,
  three-quarter-elapsed 18.2475 px, settled/tail 18 px; over-armed timers
  (above the 1.2 s lifetime) clamp to the arm peak. Always finite, bounded
  18..=21.96 px, non-decreasing as `timer` grows toward arm and
  deterministic; it equals the legacy linear `render_toast_font_size` at
  both endpoints, sits strictly inside it (lower font) between, settles
  faster initially and has zero slope at the pop end. Written to the pooled
  text node's `TextFont` only when changed. In sync with that font-size pop
  the toast also slides up into place on arm via the public pure helper
  `render_toast_slide_px_eased(timer)` with `RENDER_TOAST_SLIDE_PX = 8.0`:
  non-finite timers return 0; otherwise
  `elapsed = (RENDER_TOAST_S - timer).max(0.0)`,
  `t = (elapsed / RENDER_TOAST_POP_S).clamp(0.0, 1.0)`, `rest = 1 - t` and
  it returns `8 * rest * rest`. At arm (`RENDER_TOAST_S = 1.2`) it starts
  8 px below its resting position and settles quadratically to 0 over
  `RENDER_TOAST_POP_S` (0.24 s; settled by timer 0.96): arm 8 px, half-pop
  2.0 px, quarter-elapsed 4.5 px, three-quarter-elapsed 0.5 px,
  settled/tail 0 px; negative or settled timers return 0, over-armed timers
  clamp at the full 8 px, always finite, bounded 0..=8 px, non-decreasing
  as the timer grows toward arm time and deterministic; it equals the
  legacy linear `render_toast_slide_px` at the endpoints, sits strictly
  inside it (smaller slide) between, settles faster initially and has zero
  slope at the pop end. `spawn_render_toast` adds
  `UiTransform::IDENTITY` to the pooled toast, and `update_render_toast`
  writes the translation y as `slide - exit` (positive Y = downward, since
  screen Y grows downward, so subtracting the exit float lifts the text
  upward as it fades) only when changed. During the final
  `RENDER_TOAST_FADE_S` (0.4 s) fade-out tail the toast also drifts upward
  by up to `RENDER_TOAST_EXIT_PX = 6.0` px via the pure guarded cubic
  smoothstep `render_toast_exit_px_eased(timer)`: non-finite timers return
  0, otherwise `remaining = timer.clamp(0.0, RENDER_TOAST_FADE_S)`, fade
  progress `f = (1.0 - remaining / RENDER_TOAST_FADE_S).clamp(0.0, 1.0)`
  and `s = f * f * (3.0 - 2.0 * f)`, returning `6.0 * s`. It holds its
  resting height while timer >= 0.4 (0 px) and reaches 6 px at timer <= 0
  (negative timers clamp there), matching the legacy linear
  `render_toast_exit_px` at both endpoints and the midpoint (timer 0.2,
  `f = s = 0.5`, 3.0 px), while trailing it early (timer 0.3, `f = 0.25`,
  `s = 0.15625`, 0.9375 px) and leading it late (timer 0.1, `f = 0.75`,
  `s = 0.84375`, 5.0625 px) with zero velocity at the tail start and near
  expiry; always finite, bounded 0.0..=6.0, non-increasing as the timer
  grows, deterministic. Wired in `update_render_toast` as
  `let exit = render_toast_exit_px_eased(toast.timer);` and
  `Val2::new(Val::Px(0.0), Val::Px(slide - exit))`; the arm settle slide
  window and the fade-tail exit do not overlap. During that same final
  `RENDER_TOAST_FADE_S` (0.4 s) fade tail the toast font size also recedes
  by up to `RENDER_TOAST_EXIT_SHRINK_FRAC = 0.12` (12%: 18 px -> 15.84 px at
  expiry) via the pure guarded cubic smoothstep
  `render_toast_exit_shrink_scale_eased(timer)` helper: non-finite `timer`
  returns 1.0 (no shrink), otherwise `remaining = timer.clamp(0.0,
  RENDER_TOAST_FADE_S)`, `f = (1.0 - remaining / RENDER_TOAST_FADE_S)
  .clamp(0.0, 1.0)`, `s = f * f * (3.0 - 2.0 * f)` and it returns
  `1.0 - 0.12 * s`, so it is 1.0 while `timer >= 0.4`, 0.88 at timer <= 0
  (negative timers clamp there), equals the legacy linear helper at the
  endpoints and midpoint (timer 0.2 -> 0.94), trails it at timer 0.3
  (0.98125) and leads at timer 0.1 (0.89875), and is always finite, bounded
  0.88..=1.0, positive, non-decreasing as `timer` grows and deterministic.
  `update_render_toast` multiplies it with the eased
  `render_toast_font_size_eased(toast.timer)` arm-time pop via
  `FontSize::Px(render_toast_font_size_eased(toast.timer) *
  render_toast_exit_shrink_scale_eased(toast.timer))` and drives the slide
  with `let slide = render_toast_slide_px_eased(toast.timer);`, so the live
  font size spans 15.84 px..21.96 px (the pop settles at timer 0.96, well
  before the 0.4 s fade tail starts). Pop, slide, exit float/shrink, tint
  and hidden-branch logic are unchanged. The legacy linear helpers
  `render_toast_font_size`, `render_toast_slide_px`,
  `render_toast_exit_px` and `render_toast_exit_shrink_scale` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]` as
  compatibility/test curves. Its line text, tint/colour, hide gate,
  stacking position and pooling are unchanged.
  Credits renders the generated `assets/CREDITS.md`. Menu
  buttons subtly scale up (1.04x) on hover or keyboard selection and dip
  (0.97x) while pressed, staying 1.0x at rest or on inactive screens.
  ArrowUp/ArrowDown row navigation plays the soft `UiHover` tick whenever
  the selected row changes, and keyboard Enter/Space/ArrowLeft/ArrowRight
  activations play the same `UiClick` as pointer clicks (once per frame,
  only when they resolve to a real action; Esc/Back stays silent, and
  single-row screens and screen-change resets stay quiet). Gamepad menu
  navigation (#1108) shares the identical path: D-pad Up/Down moves the
  selection with wrap, D-pad Left/Right adjusts Settings value rows only
  (since #1135, guarded by `gamepad_adjust_allowed` so it never activates
  Main rows or triggers Back on other screens; since #1137, also guarded
  by `gamepad_adjust_row_allowed` for Settings value rows only (0..=10
  at #1137, 0..=12 since #1140 with UI/Ambience volume rows 11/12), so
  Reset/Back require explicit A/South or B/Esc confirm; keyboard
  ArrowLeft/ArrowRight is guarded the same way on Settings since #1155
  via `menu_arrow_row_allowed`, value rows 0..=12 only, Main/Credits/
  Controls arrow activation unchanged), South (A) activates and East (B) backs out of
  non-Main screens, with the same hover/click audio semantics. In-match HUD:
  health/shield with ghost bars, ammo + reload (the ammo counter turns
  amber while reloading and pulses between deep and bright red when the
  magazine is low, and since #1134 the low-ammo pulse tempo accelerates
  up to 1.5x as ammo approaches empty -- since #1142 across all four
  low-ammo colour calls: the big central ammo counter digits
  (`ammo_color_for`), the ammo-panel bar, the subline and the
  weapon-slot strip readouts below; see the #1134 and #1142 entries
  above, and the low-ammo subline appends
  `R: RELOAD` while
  live, alive and not already reloading; since #1112 a connected controller
  instead sees `R / X: RELOAD` (gamepad West/X reload), while keyboard-only
  setups keep `R: RELOAD`; the bottom-right ammo subline
  text (e.g. `/ 30 MAG | RIFLE | R: RELOAD` or, with a controller,
  `/ 30 MAG | RIFLE | R / X: RELOAD` / `RELOADING 1.2s`) now syncs
  its colour with the ammo counter state via `ammo_sub_color` — amber
  `AMMO_RELOAD_COLOR` while reloading, the same red-orange low-ammo pulse
  between `[0.92, 0.28, 0.20]` and `[1.0, 0.48, 0.36]` at 7.0 rad/s
  (multiplied at runtime since #1134 by `ammo_pulse_urgency_scale`, 1.0
  at the threshold up to 1.5x near empty) when
  low on ammo, alive and not reloading (non-finite time settles at the
  midpoint), and the original cool grey-blue `AMMO_SUB_COLOR`
  `[0.8, 0.85, 0.9]` otherwise (including dead players), with reloading
  winning over the low pulse, updated every frame while the text stays
  cached, and the text content, 14 px size, counter colour/font pop,
  reload bar and weapon slot strip unchanged; the bottom-right ammo
  panel's progress bar shares the crosshair reload helpers: while actively
  reloading it fills by `reload_progress`, and the runtime bar colour now
  heats from warm amber `RELOAD_BAR_COLOR` `[1.0, 0.78, 0.32, 0.95]` to
  bright pale gold `RELOAD_BAR_DONE_COLOR` `[1.0, 0.95, 0.72, 1.0]` on the
  cubic smoothstep curve via pure guarded
  `pub fn ammo_bar_color_eased(reloading, reload_s, low_ammo, alive,
  progress, t) -> Color` (right after the legacy `ammo_bar_color`): the
  active-reload branch (guards `reloading.is_finite() && reloading > 0.0 &&
  reload_s.is_finite() && reload_s > 0.0`, winning over the low/dead flags)
  returns `reload_bar_fill_color_eased(progress)`, so progress `0.0` ->
  `RELOAD_BAR_COLOR`, `0.25` -> `(1.0, 0.8065625, 0.3825, 0.9578125)` vs
  legacy linear `(1.0, 0.8225, 0.42, 0.9625)`, `0.5` -> midpoint `(1.0,
  0.865, 0.52, 0.975)` equal to legacy, `0.75` -> `(1.0, 0.9234375,
  0.6575, 0.9921875)` vs legacy `(1.0, 0.9075, 0.62, 0.9875)`, `1.0` ->
  `RELOAD_BAR_DONE_COLOR`; when not actively reloading with valid finite
  positive durations it keeps the magazine-fraction fill: low ammo while
  alive pulses via the unchanged `ammo_bar_low_color(t)` between deep red
  `[0.92, 0.28, 0.20]` and bright red-orange `[1.0, 0.48, 0.36]` at 7.0
  rad/s in sync with the big ammo counter's pulse (same phase/rate,
  non-finite time settles at the midpoint; since #1134 the runtime call
  passes the urgency-scaled `ammo_t` phase, up to 1.5x faster near
  empty), dead players never pulse and
  fall back to idle grey-blue `[0.55, 0.62, 0.72]`, and invalid/non-finite
  reload durations fall through to those low/idle branches exactly like
  legacy (always finite, deterministic, pure). The per-weapon companion
  `pub fn ammo_bar_color_for_eased(..., weapon_id) -> Color` right after
  the legacy `ammo_bar_color_for` delegates exactly to
  `ammo_bar_color_eased` when `low_ammo_pulse_rate_scale(weapon_id) ==
  1.0` (rifle/unknown/empty), else has the same branches with the active
  reload returning `reload_bar_fill_color_eased(progress)`, the low pulse
  via unchanged `ammo_bar_low_color_for(t, weapon_id)` at the per-weapon
  rate (sniper 0.8, shotgun 0.85, lmg 0.9, smg 1.3, rifle/unknown/empty
  1.0; since #1134 the runtime call passes the urgency-scaled `ammo_t`
  instead of raw `t`, up to 1.5x faster near empty) and idle
  `AMMO_BAR_IDLE_COLOR`; `update_hud` now computes
  `let reload_color = ammo_bar_color_for_eased(local.reloading,
  local.weapon.reload_s, low_ammo, local.state.alive, reload_frac, ammo_t,
  &local.weapon.id);` (the pure helper still takes raw `t`), while the
  legacy linear `ammo_bar_color` and
  `ammo_bar_color_for` keep their bodies/signatures unchanged and are
  marked `#[allow(dead_code)]` for compatibility and tests (existing
  `ammo_bar_color_for`, `ammo_bar_low_color_for` and `ammo_bar_color`
  behaviour unchanged); the big bottom-right ammo counter also
  pops its font size from the 42 px base (`AMMO_BASE_FONT_PX`) up to ~50 px
  (`42 * 1.18 = 49.56 px`) when a reload completes, driven by the same
  `reload_flash_timer` as the reload-bar completion flash and now settling
  quadratically back to 42 px over its flash window via the runtime eased
  pure helpers `ammo_font_size_eased(reload_flash_timer)` and
  `ammo_font_size_for_eased(reload_flash_timer, weapon_id)`: non-finite or
  non-positive timers return the 42 px base, otherwise
  `t = (timer / window).clamp(0.0, 1.0)` (base window
  `RELOAD_COMPLETE_FLASH_S = 0.18` s; the per-weapon helper uses
  `reload_flash_duration_for(weapon_id)` unless
  `reload_flash_duration_scale(weapon_id) == 1.0`, in which case it
  delegates exactly to `ammo_font_size_eased`), `s = t * t`, and the size
  is `42 * (1.0 + AMMO_RELOAD_POP_SCALE_AMP * s)` with
  `AMMO_RELOAD_POP_SCALE_AMP = 0.18`; the peak is unchanged at 49.56 px
  at full/over-long timers, while half-window size softens to 43.89 px
  (`s = 0.25`), quarter-window 42.4725 px (`s = 0.0625`), three-quarter
  window 46.2525 px (`s = 0.5625`) and settled 42 px, so the eased curve
  matches the legacy linear helpers at both endpoints, settles faster
  right after reload completion with zero slope as the timer drains to 0,
  stays strictly inside the legacy curve between them, is bounded
  `42.0..=49.56`, non-decreasing in timer and finite/deterministic/pure,
  and that completion flash window is now per-weapon:
  `reload_flash_duration_scale(weapon_id)` returns sniper 1.25, shotgun
  1.15, lmg 1.1, smg 0.85 and rifle/unknown/empty 1.0, and
  `reload_flash_duration_for(weapon_id)` = `RELOAD_COMPLETE_FLASH_S * scale`
  gives the flash lifetime (base 0.18 s; sniper 0.225 s, shotgun 0.207 s,
  lmg 0.198 s, smg 0.153 s; bounds 0.153..=0.225), with
  `reload_flash_alpha_for_eased` / `reload_flash_color_for_eased` handling
  the bar flash opacity/colour on the cubic smoothstep runtime curve (their
  legacy linear counterparts `reload_flash_alpha_for` /
  `reload_flash_color_for` stay unchanged with `#[allow(dead_code)]`) and
  `ammo_font_size_for_eased` giving the big ammo digits the matching
  per-weapon quadratic punch window (peak 49.56 px, base 42 px) - the
  per-weapon runtime helpers (`reload_flash_alpha_for_eased`,
  `reload_flash_color_for_eased`, `ammo_font_size_for_eased`) each delegate
  exactly to their base counterpart (`reload_flash_alpha_eased`,
  `reload_flash_color_eased`, `ammo_font_size_eased`) for
  rifle/unknown/empty ids, and the legacy linear `reload_flash_alpha` /
  `reload_flash_color` / `reload_flash_alpha_for` / `reload_flash_color_for`
  keep their bodies/signatures unchanged and are marked `#[allow(dead_code)]`
  as compatibility/test curves - wired in `update_reload_bar` (which arms
  `reload_flash_timer =
  reload_flash_duration_for(weapon_id)` from `LocalPlayer.weapon.id`) and
  `update_hud`'s ammo branch as `FontSize::Px(ammo_font_size_for_eased(
  hud.reload_flash_timer, &local.weapon.id))`, while the ammo colour/
  low-ammo pulse, reload state text, reload bar, ammo subline text and
  existing base helpers/constants stay unchanged and the legacy linear
  `ammo_font_size` / `ammo_font_size_for` keep their bodies/signatures
  unchanged and are marked `#[allow(dead_code)]` as compatibility/test
  curves), plus an
  owned-weapon slot strip
  on a compact 14 px line under the ammo subline in the bottom-right
  panel, e.g. `[1 RIFLE 30]  2 SMG 18`: one segment per owned weapon in
  1-based slot order with its trimmed upper-cased name (falling back to
  the trimmed id) and cached magazine (falling back to the weapon's mag
  size), the active slot whose id exactly matches the equipped weapon
  bracketed, refreshed on the ~0.1 s HUD tick and hidden with the HUD;
  its font size also pops from the 14 px base up to ~19 px
  (`14 * 1.35 = 18.9 px`) on each weapon switch and settles quadratically
  back to 14 px over 0.25 s (`WEAPON_SLOTS_POP_S`) via the runtime eased
  pure helpers `weapon_slots_font_size_eased(pop_timer)` and
  `weapon_slots_font_size_for_eased(pop_timer, weapon_id)`, armed on the
  same `weapon_changed` trigger as the equip toast (never on the first
  observed frame); non-finite or non-positive timers return the 14 px base
  (`WEAPON_SLOTS_BASE_FONT_PX`) and finite timers use
  `t = (pop_timer / WEAPON_SLOTS_POP_S).clamp(0.0, 1.0)` with quadratic
  ease `s = t * t`, giving base size `14.0 * (1.0 + 0.35 * s)`; that
  switch-punch font pop depth scales per weapon via
  `weapon_slots_pop_weapon_scale(weapon_id)` (sniper 1.25, shotgun 1.15,
  lmg 1.1, smg 0.85, rifle/unknown/empty 1.0) with size
  `14.0 * (1.0 + 0.35 * scale * s)`, and `weapon_slots_font_size_for_eased`
  delegates exactly to `weapon_slots_font_size_eased` for rifle/unknown/
  empty ids; peaks are unchanged (rifle 18.9 px, sniper 20.125 px,
  shotgun 19.635 px, lmg 19.39 px, smg 18.165 px) and half-window sizes
  soften (rifle 15.225 px, sniper 15.53125 px, smg 15.04125 px; rifle
  quarter-window 14.30625 px, three-quarter-window 16.75625 px), so the
  eased curve settles faster right after the switch with zero slope as
  the timer drains to 0, matches the legacy linear helpers at both
  endpoints, stays strictly inside them between, is bounded
  `14.0..=peak` (`14.0..=20.125` overall), non-decreasing in `pop_timer`
  and deterministic, wired in `update_hud`'s weapon-slots row as
  `weapon_slots_font_size_for_eased(hud.weapon_slots_pop_timer,
  &local.weapon.id)`; the strip text/colours and the colour/reload/
  low-ammo pulse logic stay unchanged, and the legacy linear
  `weapon_slots_font_size` / `weapon_slots_font_size_for` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]`;
  the strip colour now syncs with the ammo state via
  `weapon_slots_color` — amber `AMMO_RELOAD_COLOR` while reloading
  (winning over the low pulse), the same red-orange low-ammo pulse
  between `[0.92, 0.28, 0.20]` and `[1.0, 0.48, 0.36]` at 7.0 rad/s
  (up to 1.5x faster near empty since #1134 via the urgency-scaled
  phase) when low on ammo, alive and not reloading (non-finite time
  settles at the midpoint), and the original resting steel-blue
  `WEAPON_SLOTS_COLOR`
  `[0.82, 0.88, 0.96]` at alpha 0.92 otherwise (including dead players),
  written per frame while the strip text stays cached, so the three
  bottom-right readouts share one palette/phase, while the slot text
  format, position, 14 px base, switch font pop and equip toast logic
  stay unchanged; the low-ammo warning pulse tempo now scales per weapon
  via `low_ammo_pulse_rate_scale(weapon_id)` (sniper 0.8, shotgun 0.85,
  lmg 0.9, smg 1.3, rifle/unknown/empty 1.0) and
  `low_ammo_pulse_rate_for(weapon_id)` = `AMMO_PULSE_RAD_PER_S * scale`
  (base 7.0 rad/s; sniper 5.6, shotgun 5.95, lmg 6.3, smg 9.1 rad/s;
  bounds 5.6..=9.1), with `ammo_bar_low_color_for`, `ammo_bar_color_for_eased`,
  `ammo_color_for`, `ammo_sub_color_for` and `weapon_slots_color_for`
  delegating exactly to the unchanged base runtime helpers
  (`ammo_bar_low_color`, `ammo_bar_color_eased`, `ammo_color`,
  `ammo_sub_color`, `weapon_slots_color`)
  for rifle/unknown/empty ids and otherwise pulsing at the per-weapon rate
  with the same branches and palettes (eased amber reload wins, resting colours
  unchanged, non-finite time at the midpoint), while the legacy linear
  per-weapon ammo-bar helper `ammo_bar_color_for` (delegating to legacy
  `ammo_bar_color`) stays unchanged with `#[allow(dead_code)]`, wired at the four
  `update_hud` readout sites (ammo-panel bar, big ammo counter, ammo
  subline, weapon slot strip) with `&local.weapon.id` so all readouts stay
  in sync, while the base helpers and constants
  (`AMMO_PULSE_RAD_PER_S = 7.0` etc.) stay unchanged, and since #1134
  public `AMMO_LOW_PULSE_URGENT_SCALE = 1.5` and pure
  `ammo_pulse_urgency_scale(ammo, mag_size)` (1.0 above the low-band
  threshold and for `mag_size == 0`, else cubic-smoothstep urgency depth
  rising from 1.0 at the threshold to 1.5 at zero ammo; bounded 1.0..=1.5,
  non-increasing as ammo rises, continuous at the threshold) provide a
  runtime tempo multiplier that `update_hud` folds into
  `let ammo_t = t * ammo_pulse_urgency_scale(local.ammo,
  local.weapon.mag_size);` and passes to all four low-ammo colour calls:
  the ammo-panel bar (`ammo_bar_color_for_eased`), the big central ammo
  counter digits (`ammo_color_for`, wired in #1142 after #1134 missed
  it), the ammo subline (`ammo_sub_color_for`) and the weapon-slot strip
  (`weapon_slots_color_for`), so all four pulse phases accelerate near
  empty while the pure colour helpers still take raw `t` (reloading and
  healthy branches ignore phase time), the per-weapon rate scale is
  unchanged, and the interact prompt, crosshair, health, shield, vignette
  and fonts keep raw `t`; see the #1134 and #1142 entries above); while the floor-loot
  interact prompt is present on the bottom-right ammo subline
  (`local.interact_prompt` non-empty) the subline colour switches to a
  gentle breathing pulse between `INTERACT_PROMPT_BASE_RGB = [0.78, 0.90,
  1.0]` (cool pale blue-white trough) and `INTERACT_PROMPT_CREST_RGB = [1.0,
  0.93, 0.62]` (warm pale gold crest) at `INTERACT_PROMPT_PULSE_RAD_PER_S =
  4.0` rad/s (~1.57 s cycle) via pure guarded `interact_prompt_color(t)`
  (`s = 0.5 + 0.5 * sin(t * 4.0)`, per-channel sRGB lerp from base at
  `s = 0` to crest at `s = 1`; `t = 0` sits at the midpoint `(0.89, 0.915,
  0.81)`, non-finite time returns the trough `INTERACT_PROMPT_BASE_RGB`
  colour exactly, always opaque, finite, each channel bounded base..crest
  with red/green rising and blue falling, period `TAU / 4.0`,
  deterministic); since #1176 the runtime instead uses the cubic-smoothstep-
  eased `interact_prompt_color_eased(t)` (same bounds, trough fallback and
  midpoint, zero slope at crest/trough with faster shoulders, legacy helper
  kept unchanged under `#[allow(dead_code)]`), wired in `update_hud`'s
  ammo-subline colour block as
  `c.0 = if !local.interact_prompt.is_empty() { interact_prompt_color_eased(t) }
  else { ammo_sub_color_for(local.reloading > 0.0, low_ammo,
  local.state.alive, t, &local.weapon.id) };`, overriding the
  reload/low-ammo/resting colour only while the prompt shows, with
  `ammo_sub_color_for` and all other helpers unchanged; the local floor-loot pickup
  prompt `[E] Pick up {label} ({mag} mag, {dmg:.0} dmg, {mode}, {reload:.1}s reload, {hs:.1}x head)`,
  e.g. `[E] Pick up Rifle (30 mag, 25 dmg, auto, 1.5s reload, 1.8x head)`, where
  total damage per shot is damage x pellets (pellets treated as at least 1;
  non-finite or negative damage and overflowing products show 0, blank
  names fall back to the trimmed weapon id), `mode` is `auto`/`semi` from
  `fire_mode_label(automatic)`, reload seconds come from
  `pickup_prompt_reload_s` (positive finite values pass through; zero,
  negative, NaN or infinite values render as 0.0), and the trailing
  headshot stat `{hs:.1}` comes from `pickup_prompt_headshot_mult`
  (non-finite values fall back to 1.0, finite values clamp to `1.0..=10.0`
  so e.g. 1.8/2.0/2.5 pass through, 0.5 clamps to 1.0 and 25 to 10.0),
  always single-line
  deterministic ASCII, a bottom-right grapple status
  line (while ready with a valid finite aim anchor it shows the approximate
  anchor range in whole metres, e.g. `GRAPPLE READY 16m`, staying plain
  `GRAPPLE READY` without one, and keeping the `GRAPPLE REJECTED`,
  `GRAPPLE ATTACHED` and `GRAPPLE CD x.xs` states; the line is now coloured
  by state via `grapple_line_color`: gold `[1.0, 0.8, 0.4]` for
  `GRAPPLE READY` (the original spawn colour), cyan `[0.55, 0.9, 1.0]` for
  `GRAPPLE ATTACHED` (matching the attached-anchor marker), dim slate
  `[0.62, 0.68, 0.76]` for `GRAPPLE CD`, and while rejected (finite
  `rejected_timer > 0`, winning regardless of phase) it pulses per sRGB
  channel between deep red-orange `[1.0, 0.32, 0.24]` and bright
  `[1.0, 0.56, 0.42]` at 9.0 rad/s (`s = 0.5 + 0.5 * sin(t * 9.0)`,
  non-finite time treated as 0.0 -> midpoint); while ready with no active
  rejection the gold READY line now gently breathes between
  `GRAPPLE_READY_COLOR` ([1.0, 0.8, 0.4], trough) and
  `GRAPPLE_READY_PULSE_COLOR` ([1.0, 0.9, 0.62], crest) via pure
  `grapple_ready_pulse_color(t)` with `s = 0.5 + 0.5 * sin(t *
  GRAPPLE_READY_PULSE_RAD_PER_S)` (`GRAPPLE_READY_PULSE_RAD_PER_S = 3.0`
  rad/s; non-finite time returns the base gold exactly, t = 0 sits at the
  midpoint `[1.0, 0.85, 0.51]`, every channel bounded base..crest, period
  TAU/3.0, opaque, finite and deterministic), and
  `grapple_line_color_at(phase, rejected_timer, t)` delegates exactly to
  unchanged `grapple_line_color` for active rejections and the
  Attached/Cooldown phases (rejection pulse, cyan attached and slate
  cooldown unchanged) while using `grapple_ready_pulse_color(t)` only for
  Ready without an active rejection; since #1182 the runtime uses the
  cubic-smoothstep-eased `grapple_ready_pulse_color_eased(t)` and
  `grapple_line_color_at_eased(phase, rejected_timer, t)` helpers (see the
  #1182 entry above), wired in `update_hud`'s grapple row as
  `grapple_line_color_at_eased(local.state.grapple.phase,
  local.grapple_rejected_timer, t)` in place of `grapple_line_color` while
  the legacy raw `grapple_ready_pulse_color` / `grapple_line_color_at`
  helpers stay unchanged for compatibility and tests, with the line text
  (`grapple_hud_line`), position, 15 px size and visibility unchanged),
  hitmarker (the centre
  `X` keeps its white body-hit / red-orange kill colours and pops its
  font size from the 34 px `HITMARKER_BASE_FONT_PX` base at hit confirm,
  settling back to 34 px on an eased quadratic curve over the 0.1 s
  `CROSS_HIT_POP_S` hitmarker timer with a non-finite or non-positive
  timer showing the base size, while the `X`'s colour flash (below),
  visibility and the crosshair tick pop are unchanged. The `X` and
  hit-subline font pops have per-weapon amplitude via
  `crosshair_hit_pop_weapon_scale` (sniper 1.25, shotgun 1.15, lmg 1.1,
  smg 0.85, rifle/unknown/empty 1.0) and a kill-confirm boost
  `HIT_KILL_POP_BOOST = 1.25`, and are computed by pure guarded
  `hitmarker_font_size_event_eased(hitmarker_timer, weapon_id, killed)`
  and `hit_sub_font_size_event_eased(hitmarker_timer, weapon_id, killed)`:
  non-positive or non-finite timers return the 34 px / 16 px
  `HIT_SUB_BASE_FONT_PX` bases for every weapon and outcome, otherwise
  `u = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)`, `s = u * u`
  and size = `base * (1.0 + AMP * scale * boost * u * u)` with
  `HITMARKER_POP_SCALE_AMP = HIT_SUB_POP_SCALE_AMP = 0.35` and
  `boost = HIT_KILL_POP_BOOST` (1.25) when `killed` else 1.0. Peaks at hit
  confirm (u = 1) are unchanged: rifle/unknown/empty body 45.9 px (X) /
  21.6 px (subline), rifle kill 48.875 px / 23.0 px, sniper body 48.875 px
  / 23.0 px and kill 52.59375 px / 24.75 px, SMG body 44.115 px / 20.76 px
  and kill 46.64375 px / 21.95 px; bounded 34.0..=53.3375 px (X) and
  16.0..=25.1 px (subline). At half timer (u = 0.5, factor 0.25) the rifle
  body X is 36.975 px, the rifle kill X 37.71875 px and the rifle body
  subline 17.4 px. The `u^2` shape declines faster than the legacy linear
  helpers just after hit confirm, has zero slope as the timer reaches 0 so
  the pop settles gently into rest, equals the legacy curves at endpoints
  u = 0 and u = 1, and stays strictly between rest and the legacy linear
  value inside the window. Both eased helpers are wired into `update_hud`'s
  hitmarker and hit-sub row branches with `local.weapon.id` and
  `local.last_hit_killed`, while the legacy linear helpers
  `hitmarker_font_size`, `hitmarker_font_size_for`, `hitmarker_font_size_event`,
  `hit_sub_font_size`, `hit_sub_font_size_for`, `hit_sub_font_size_event`
  and `hitmarker_flash_color` keep their signatures and bodies unchanged
  and are marked `#[allow(dead_code)]` as compatibility/test curves. The
  centre hitmarker `X` flashes its colour in lockstep via pure guarded
  `hitmarker_flash_color_eased(hitmarker_timer, killed)`: non-finite or
  non-positive timers return the resting base colour (`HITMARKER_BASE_RGB =
  [1.0, 1.0, 1.0]` white for a body hit, `HITMARKER_KILL_BASE_RGB = [1.0,
  0.25, 0.18]` kill red for a kill confirm); otherwise with the same
  `u = (hitmarker_timer / CROSS_HIT_POP_S).clamp(0.0, 1.0)` over the
  `CROSS_HIT_POP_S = 0.1` s window as the font pop and `s = u * u`, each
  sRGB channel lerps from base (u = 0, rest) to crest (u = 1, hit-confirm
  peak, clamping at the crest for longer timers) by `u^2`:
  `HITMARKER_CREST_RGB = [1.0, 0.90, 0.50]` warm gold for body hits and
  `HITMARKER_KILL_CREST_RGB = [1.0, 0.70, 0.32]` hot orange for kill
  confirms (at half timer the body flash is `(1.0, 0.975, 0.875)`); always
  opaque (alpha 1.0), finite, each channel bounded between base and crest,
  deterministic, sharing the same `u^2` envelope as the font pop so the
  two settle in lockstep. It is wired in `update_hud`'s hitmarker branch as
  `hitmarker_flash_color_eased(local.hitmarker_timer, local.last_hit_killed)`
  in place of the static kill-red/white colour write; hitmarker colours
  outside the flash, subline text building and the crosshair tick pop stay
  unchanged.
  The small hit-confirm subline is tinted by outcome: own-kill gold
  `[1.0, 0.84, 0.35]` for `ELIMINATED` and pale warm gold
  `[1.0, 0.85, 0.5]` for body-hit damage numbers, and its font size also
  pops from the 16 px `HIT_SUB_BASE_FONT_PX` base with the same 0.1 s
  window, eased `u^2` shape, per-weapon amplitude and kill boost as the `X`
  pop (non-positive or non-finite timer shows the base size; peaks and
  bounds as above), while its colour, visibility and text stay unchanged), dynamic
  4-tick spread crosshair (opens with speed, recoil, muzzle heat,
  airborne and reload, and pops outward with a bright flash on confirmed
  hits, with the hit-confirm tick pop amplitude now scaled per weapon via
  `crosshair_hit_pop_weapon_scale` (sniper 1.25, shotgun 1.15, lmg 1.1,
  smg 0.85, rifle/unknown 1.0) and eased via
  `crosshair_hit_pop_for_eased(hitmarker_timer, weapon_id)` =
  `crosshair_hit_pop_eased(hitmarker_timer) * scale`; pure guarded
  `crosshair_hit_pop_eased` returns 0.0 for non-finite or non-positive
  timers and otherwise `s * CROSS_HIT_POP_PX` (5.0), where
  `f = (hitmarker_timer / CROSS_HIT_POP_S (0.1 s)).clamp(0.0, 1.0)` and
  the decay is a cubic smoothstep `s = f * f * (3.0 - 2.0 * f)`: the pop
  holds at 5.0 px at and beyond 0.1 s and at 0.0 px at expiry, matches the
  legacy linear ramp at the midpoint (0.05 s -> 2.5 px), stays wider
  early (0.075 s -> 4.21875 px vs legacy 3.75 px) and settles more gently
  near expiry (0.025 s -> 0.78125 px vs legacy 1.25 px), bounded
  0.0..=5.0, non-decreasing in `hitmarker_timer` with zero slope at
  full/hit confirm and at expiry, finite and deterministic; per-weapon
  full pops are unchanged (sniper 6.25 px, smg 4.25 px against the 5 px
  `CROSS_HIT_POP_PX` base), while the gap clamp is scaled by the same
  factor (`CROSS_CAP_PX + CROSS_HIT_POP_PX * scale`) and
  `crosshair_gap`, `crosshair_color`, the base hitmarker/subline font
  pop helpers and the reload bar stay unchanged; kill confirms also boost
  the eased crosshair tick pop by `HIT_KILL_POP_BOOST` (1.25) via pure
  `crosshair_hit_pop_event_eased(hitmarker_timer, weapon_id, killed)`
  (body hits delegate exactly to `crosshair_hit_pop_for_eased`;
  non-positive or non-finite timers still add 0.0 px; kill peaks at the
  full 0.1 s window unchanged: rifle 6.25 px, sniper 7.8125 px, SMG
  5.3125 px; absolute max sniper kill `CROSS_HIT_POP_PX` * 1.3 * 1.25 =
  8.125 px), wired in `update_hud` as the additive `hit_pop =
  crosshair_hit_pop_event_eased(local.hitmarker_timer,
  &local.weapon.id, local.last_hit_killed)` composed with the eased gap
  and clamped with unchanged
  `crosshair_hit_pop_cap_for(&local.weapon.id, local.last_hit_killed)`
  (body cap `CROSS_HIT_POP_PX * scale`, kill cap 1.25x; bounds
  4.0..=8.125), leaving colour logic and all other logic untouched; the
  legacy linear `crosshair_hit_pop`, `crosshair_hit_pop_for` and
  `crosshair_hit_pop_event` keep their signatures/bodies unchanged and are
  marked `#[allow(dead_code)]` as compatibility/test curves. The spread
  curve itself now eases each continuous input through cubic smoothstep:
  pure guarded `crosshair_spread_weight_eased(weight)` returns 0.0 for
  non-finite `weight`; otherwise `w = weight.clamp(0.0, 1.0)` and
  `w * w * (3.0 - 2.0 * w)`. Guards, endpoints and midpoint are preserved
  (non-finite or `<= 0` -> 0.0, `0.5` -> 0.5, `>= 1` -> 1.0), `0.25` ->
  0.15625 and `0.75` -> 0.84375; bounded 0.0..=1.0, non-decreasing, zero
  slope at rest and at full spread, finite, deterministic and pure. Pure
  `crosshair_gap_eased(speed, sprint_speed, recoil, muzzle_timer,
  airborne, reloading)` keeps the legacy `crosshair_gap` guards and
  normalisation (`move01 = speed / sprint_speed` clamped 0..=1 when both
  are finite and `sprint_speed > 0`, else 0; `recoil01 = recoil` clamped
  0..=1 when finite, else 0; `muzzle01 = (muzzle_timer /
  CROSS_MUZZLE_HOT_S (0.08 s)).clamp(0.0, 1.0)` when finite, else 0) but
  maps each of the three continuous inputs through
  `crosshair_spread_weight_eased` before scaling by `CROSS_MOVE_PX` (7.0),
  `CROSS_RECOIL_PX` (6.0) and `CROSS_MUZZLE_PX` (3.0); the flat terms
  (`CROSS_AIR_PX` 4.0 airborne, `CROSS_RELOAD_PX` 8.0 reloading) and the
  `CROSS_BASE_PX..=CROSS_CAP_PX` clamp (6.0..=26.0) are unchanged. Exact
  values: rest 6.0; quarter continuous inputs (`speed = 0.25 *
  sprint_speed`, recoil 0.25, `muzzle_timer = 0.25 * CROSS_MUZZLE_HOT_S`)
  -> `6 + 16 * 0.15625 = 8.5` vs legacy 10.0 (stays tighter near rest);
  half inputs -> 14.0 (equals legacy); three-quarter inputs -> `6 + 16 *
  0.84375 = 19.5` vs legacy 18.0; all-max plus air and reload clamps to
  26.0; air-only 10.0; idle reload 14.0; non-finite or negative inputs ->
  base 6.0; bounded and deterministic. Pure
  `crosshair_gap_for_eased(speed, sprint_speed, recoil, muzzle_timer,
  airborne, reloading, weapon_id)` delegates exactly to
  `crosshair_gap_eased` when `crosshair_rest_scale(weapon_id) == 1.0`
  (rifle/unknown/empty), otherwise repeats the eased calculation with
  `rest = CROSS_BASE_PX * crosshair_rest_scale(weapon_id)`, unchanged flat
  airtime/reload adds and clamp `rest..=CROSS_CAP_PX`. Per-weapon rest
  scales are unchanged (sniper 1.2 = 7.2 px, shotgun 1.15 = 6.9 px, lmg
  1.1 = 6.6 px, smg 0.85 = 5.1 px, rifle/unknown/empty 1.0 = 6.0 px), so
  quarter continuous inputs sit at rest + 2.5 px (sniper 9.7, shotgun 9.4,
  lmg 9.1, smg 7.6, rifle 8.5) and idle reload gaps remain 15.2 px
  (sniper), 14.0 px (rifle) and 13.1 px (smg). `update_hud` computes
  `let gap = (crosshair_gap_for_eased(hs, cfg.sprint_speed, local.recoil,
  local.muzzle_timer, !local.state.grounded, local.reloading > 0.0,
  &local.weapon.id) + hit_pop).min(CROSS_CAP_PX +
  crosshair_hit_pop_cap_for(&local.weapon.id, local.last_hit_killed));`,
  preserving the additive hit-pop composition and scaled cap clamp. Legacy
  `crosshair_gap` and `crosshair_gap_for` keep their bodies/signatures
  unchanged and are marked `#[allow(dead_code)]` as compatibility/test
  curves (`crosshair_rest_scale` is still runtime-used); the tick
  offsets/colours and the per-weapon hit-pop/tick pop stay unchanged; the ticks also turn red-orange when the
  aim ray is on a live enemy
  — within 0.55 m of their centre 0.9 m above their interpolated feet,
  inside weapon range and not blocked by closer world geometry — with
  colour priority reload dim, then hit/kill flash, then enemy-target red,
  then the normal colour; while aiming at a live enemy (not reloading, no
  hit flash) that red-orange target tint now gently breathes between
  `CROSS_TARGET_COLOR` (`[1.0, 0.28, 0.22, 0.95]`, trough) and
  `CROSS_TARGET_PULSE_COLOR` (`[1.0, 0.55, 0.38, 1.0]`, brighter warm
  crest) at `CROSS_TARGET_PULSE_RAD_PER_S = 3.0` rad/s (~2.09 s cycle) via
  pure guarded `crosshair_target_pulse_color(t)`: non-finite time returns
  `CROSS_TARGET_COLOR` exactly, otherwise `s = 0.5 + 0.5 * sin(t * 3.0)`
  and each sRGBA channel (including alpha) lerps linearly from trough to
  crest, so `t = 0` sits at the midpoint `(1.0, 0.415, 0.30, 0.975)` and
  each channel stays bounded base..crest (always finite, periodic with
  `TAU / 3.0`, deterministic); `crosshair_color_at(reloading, hit, killed,
  on_enemy, t)` pulses only for `!reloading && !hit && on_enemy` and
  delegates exactly to the unchanged `crosshair_color` for reloading, hit,
  kill and normal states; since #1182 the runtime uses the
  cubic-smoothstep-eased `crosshair_target_pulse_color_eased(t)` /
  `crosshair_color_at_eased(reloading, hit, killed, on_enemy, t)` helpers
  (see the #1182 entry above), wired in `update_hud` as
  `crosshair_color_at_eased(local.reloading > 0.0, show_hit,
  local.last_hit_killed, on_enemy, t)` while the legacy raw helpers stay
  unchanged for compatibility and tests, with the tick loop, gap logic,
  `on_enemy` raycast and every other HUD branch untouched; a pooled amber
  reload progress bar 46 px wide and
  4 px tall on a dark translucent backdrop appears 24 px below the
  crosshair while reloading, filling left-to-right by `1 - reloading /
  reload_s` and hidden when not reloading, dead, behind a menu, or with the
  F10 HUD hidden; the amber fill brightens from warm amber
  `RELOAD_BAR_COLOR` `[1.0, 0.78, 0.32, 0.95]` toward pale gold
  `RELOAD_BAR_DONE_COLOR` `[1.0, 0.95, 0.72, 1.0]` as progress approaches
  1.0 on the cubic smoothstep runtime curve, resetting to the start amber
  while hidden: pure guarded `reload_bar_color_weight_eased(progress)`
  returns 0.0 for non-finite progress, else `p = progress.clamp(0.0, 1.0)`
  and the cubic smoothstep `p * p * (3.0 - 2.0 * p)` (`0.25` -> `0.15625`,
  `0.5` -> `0.5`, `0.75` -> `0.84375`; guards: non-finite or `<= 0` -> 0.0,
  `>= 1` -> 1.0; zero slope at empty and full reload progress, so `0.01` ->
  ~0.000298 `<= 1e-3` and `0.99` -> ~0.999702 `>= 0.999`; bounded
  `0.0..=1.0`, non-decreasing, finite/deterministic/pure), and pure guarded
  `reload_bar_fill_color_eased(progress)` right after the legacy linear
  `reload_bar_fill_color` sanitises progress exactly like legacy (non-finite
  -> 0.0, finite clamped `0..=1`), takes `w =
  reload_bar_color_weight_eased(progress)`, and per-channel sRGB-lerps
  `lo + (hi - lo) * w` from `RELOAD_BAR_COLOR` to `RELOAD_BAR_DONE_COLOR`
  including alpha: the endpoints (0.0, 1.0) and midpoint (0.5) match the
  legacy linear fill exactly, while at progress `0.25` the eased weight
  gives red `1.0`, green `0.8065625` (legacy `0.8225`), blue `0.3825`
  (legacy `0.42`) and alpha `0.9578125` (legacy `0.9625`), and at `0.75`
  green `0.9234375` (legacy `0.9075`), blue `0.6575` (legacy `0.62`) and
  alpha `0.9921875` (legacy `0.9875`) - the eased ramp holds the warm amber
  a little longer near the start and settles more gently into the bright
  pale gold near completion (non-finite progress -> legacy start colour,
  each channel bounded between the start and done channels,
  finite/deterministic/pure); while visible its RGB also breathes gently in
  brightness via the unchanged pure guarded `reload_bar_breath_scale(t)`:
  `s = 0.5 + 0.5 * sin(t * RELOAD_BAR_BREATH_RAD_PER_S)` and
  `1.0 - RELOAD_BAR_BREATH_AMP * (1.0 - s)` with
  `RELOAD_BAR_BREATH_AMP = 0.10` and `RELOAD_BAR_BREATH_RAD_PER_S = 5.0`
  rad/s, running 0.90x at the trough to exactly 1.0x at the crest with
  `t = 0` at the midpoint 0.95x (non-finite time returns 1.0; always
  finite, positive, bounded `[0.90, 1.0]`, period `TAU / 5.0`,
  deterministic); pure guarded `reload_bar_live_color_eased(progress, t)`
  right after the legacy linear `reload_bar_live_color` takes
  `base = reload_bar_fill_color_eased(progress)` and multiplies each RGB
  channel by that breath scale with alpha preserved (non-finite time ->
  multiplier 1.0 reproduces the eased fill colour exactly, RGB stays
  0.0..=1.0, finite/deterministic/pure; matches the legacy live colour at
  progress 0.0, 0.5 and 1.0 for finite time, while at progress `0.25` with
  `t = 0` the 0.95x breath gives green `0.7662344` vs legacy `0.781375` and
  blue `0.363375` vs legacy `0.399`, and at `0.75` green `0.8772656` vs
  legacy `0.862125` and blue `0.624625` vs legacy `0.589`, alpha preserved)
  and is wired in `update_reload_bar`'s non-flash branch as
  `reload_bar_live_color_eased(progress, time.elapsed_secs())`, while the
  legacy linear `reload_bar_fill_color` helper and the
  `#[allow(dead_code)]` legacy linear `reload_bar_live_color` helper keep
  their bodies/signatures unchanged for compatibility and tests, and the
  legacy linear per-weapon completion flash helpers
  (`reload_flash_alpha_for` / `reload_flash_color_for`) stay unchanged;
  when a visible reload
  completes, the bar briefly
  flashes full (100%) in the pale-gold done colour for a per-weapon window
  `reload_flash_duration_for(weapon_id)` = `RELOAD_COMPLETE_FLASH_S *
  reload_flash_duration_scale(weapon_id)` (base 0.18 s for rifle/unknown/
  empty, sniper 0.225 s, shotgun 0.207 s, lmg 0.198 s, smg 0.153 s; bounds
  0.153..=0.225; scale sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.85,
  rifle/unknown/empty 1.0), now fading its alpha to zero on the cubic
  smoothstep runtime curve via the documented pure helpers
  `reload_flash_alpha_eased(timer)`, `reload_flash_color_eased(timer)`,
  `reload_flash_alpha_for_eased(timer, weapon_id)` and
  `reload_flash_color_for_eased(timer, weapon_id)` (each right after its
  legacy linear counterpart): non-finite or non-positive timers yield
  `0.0`, otherwise `f = (timer / window).clamp(0.0, 1.0)` (base window
  `RELOAD_COMPLETE_FLASH_S = 0.18` s; the per-weapon helper uses
  `reload_flash_duration_for(weapon_id)` unless
  `reload_flash_duration_scale(weapon_id) == 1.0`, in which case it
  delegates exactly to the base eased helper for rifle/unknown/empty ids)
  and the cubic smoothstep `s = f * f * (3.0 - 2.0 * f)`; the hold and
  endpoints are unchanged (timer >= 0.18 -> 1.0, timer <= 0 or non-finite
  -> 0.0), the midpoint is preserved (`timer = 0.09`, `f = 0.5` -> 0.5
  equal to legacy `reload_flash_alpha`), the flash stays brighter early in
  the decay (`timer = 0.135`, `f = 0.75` -> 0.84375 vs legacy 0.75) and
  eases gently to zero near expiry (`timer = 0.045`, `f = 0.25` ->
  0.15625 vs legacy 0.25), bounded `0.0..=1.0`, non-decreasing in timer,
  finite/deterministic/pure with zero slope at expiry and at full flash;
  per-weapon scaling changes only the timer denominator so every weapon
  id keeps the same shape (half-window -> 0.5, three-quarter window ->
  0.84375, quarter window -> 0.15625), the colour helpers keep
  `RELOAD_BAR_DONE_COLOR` RGB with alpha `done.alpha * alpha`, and
  `update_reload_bar` computes `let flash =
  reload_flash_alpha_for_eased(flash_timer, weapon_id);` (driving
  `show = visible || flash > 0.0` and the 100% progress) and uses
  `reload_flash_color_for_eased(flash_timer, weapon_id)` for flash-only
  frames while widths, visible-branch colours, timer arming/decay and
  visibility are untouched; the legacy linear `reload_flash_alpha` /
  `reload_flash_color` / `reload_flash_alpha_for` / `reload_flash_color_for`
  keep their bodies/signatures unchanged and are marked
  `#[allow(dead_code)]` as compatibility/test curves (so heavier weapons
  keep the pale-gold confirmation on screen longer while the SMG's snaps
  past quicker), while menus, the F10-hidden HUD and death clear the
  completion edge so no flash is armed; the ammo-digit punch uses the
  same window via `ammo_font_size_for_eased`), compass, zone timer, a colour-coded kill feed
  (5 pooled rows:
  own kills gold and naming the equipped weapon, e.g.
  `You > RIPPER SMG > kill confirmed` (weapon name trimmed and uppercased;
  an empty or whitespace-only name falls back to `You > kill confirmed`),
  remote eliminations muted red, cyan "Picked up {weapon}"
  lines for the local player's accepted floor-loot pickups, new rows
  fading in over their first 0.15 s from transparent to full alpha along
  a cubic smoothstep (`feed_fade_in_alpha_eased`) and fading out over
  their last second along a cubic smoothstep (`feed_fade_alpha_eased`),
  composed into the row colour by `feed_row_color_eased`, before popping
  at the 6 s TTL; each arriving row now also pops its font size from the 14 px
  base up to ~17 px (`14 * 1.2 = 16.8 px`) at arrival and settles back
  to 14 px over 0.2 s of entry age (`FEED_POP_S`) along the quadratic
  ease of the pure guarded `feed_font_size_eased(age)` helper: non-finite
  `age` returns `FEED_BASE_FONT_PX` (14 px), otherwise
  `t = (1.0 - age / FEED_POP_S).clamp(0.0, 1.0)`, `s = t * t`, returning
  `14 * (1.0 + FEED_POP_SCALE_AMP * s)` with
  `FEED_POP_SCALE_AMP = 0.2`. Peak 16.8 px at arrival (age <= 0, negative
  ages clamp to the peak) unchanged, half arrival age 0.1 s -> 14.7 px,
  quarter age 0.05 s -> 15.575 px, three-quarter age 0.15 s -> 14.175 px,
  settled at age >= 0.2 -> 14 px; equal to the legacy linear
  `feed_font_size(age)` at the endpoints, faster initial settle right as
  the row arrives, strictly inside legacy between, zero slope at the pop
  window end, bounded 14..=16.8 px, non-increasing with age, finite and
  deterministic; `update_hud` composes it with the eased
  `feed_exit_shrink_scale_eased` as
  `FontSize::Px(feed_font_size_eased(*age) * feed_exit_shrink_scale_eased(*age))`
  and the legacy linear `feed_font_size` keeps its body/signature
  unchanged with `#[allow(dead_code)]`; rows
  slide in horizontally from `FEED_SLIDE_PX = 12.0` px left of their resting
  spot to 0 over their first `FEED_FADE_IN_S` (0.15 s) via the pure guarded
  `feed_slide_px_eased(age)` helper (non-finite or settled ages at or past
  the window return 0, ages at or below 0 clamp at the full 12 px,
  otherwise `t = (age / FEED_FADE_IN_S).clamp(0.0, 1.0)`, `rest = 1.0 - t`,
  returning `FEED_SLIDE_PX * rest * rest`: quadratic ease-out, 12 px at
  arrival, 6.75 px at quarter window (age 0.0375 s, legacy linear
  `feed_slide_px` 9.0 px), 3.0 px at half (legacy 6.0 px), 0.75 px at
  three quarters (legacy 3.0 px), 0 px at age >= 0.15 s; matches legacy at
  both window endpoints, settles faster inside with zero slope at the end
  of the slide window, bounded 0..=12 px, non-increasing as age grows,
  deterministic), written to pooled `FeedRow` nodes'
  `UiTransform.translation` x as `-slide` (negative X is left because
  screen X grows rightward) only when changed and in sync with the
  fade-in alpha (`UiTransform::IDENTITY` added to the pooled row spawn and
  the `p4` query); during the final `FEED_FADE_S` (1.0 s) fade-out tail
  (ages 5.0..6.0 s of `FEED_TTL_S` = 6.0) fading rows also drift an extra
  `FEED_EXIT_PX = 8.0` px further left via the pure guarded
  `feed_exit_px_eased(age)` helper (non-finite age -> 0; otherwise
  `fade_start = FEED_TTL_S - FEED_FADE_S` = 5.0,
  `f = ((age - fade_start) / FEED_FADE_S).clamp(0.0, 1.0)`, cubic
  smoothstep `s = f * f * (3.0 - 2.0 * f)`, returning `FEED_EXIT_PX * s`;
  0 px through the first 5.0 s, 1.25 px at age 5.25 s trailing the legacy
  linear `feed_exit_px(age)` at 2.0 px, 4.0 px at the 5.5 s midpoint equal
  to legacy, 6.75 px at age 5.75 s leading legacy 6.0 px, and 8 px at age
  6.0 and older, with zero velocity at tail start and expiry; bounded
  0..=8 px, non-decreasing with age, deterministic), written as
  `-(slide + exit)` on pooled `FeedRow` nodes' `UiTransform.translation` x
  (negative X is left) so rows slide in from 12 px left, rest mid-life,
  then slide out an extra 8 px left while they fade; during that same
  final `FEED_FADE_S` (1.0 s) fade-out tail (ages 5.0..6.0 s of
  `FEED_TTL_S` = 6.0) fading rows also recede their font size by up to
  `FEED_EXIT_SHRINK_FRAC = 0.08` (8%: 14 px -> 12.88 px at age 6.0) via
  the pure guarded `feed_exit_shrink_scale_eased(age)` helper (non-finite
  age -> 1.0; otherwise the same `f` and cubic smoothstep `s`, returning
  `1.0 - 0.08 * s`; 1.0 through the first 5.0 s, 0.9875 at age 5.25 s,
  0.96 at the 5.5 s midpoint equal to the legacy linear
  `feed_exit_shrink_scale(age)`, 0.9325 at age 5.75 s, 0.92 at age 6.0
  and older; bounded 0.92..=1.0, non-increasing with age, deterministic),
  multiplied with the eased `feed_font_size_eased(age)` arrival pop in
  `update_hud` so the live row font size spans 12.88..16.8 px and the
  0.2 s pop settles long before the 5.0 s fade tail starts, while the
  text, row colour hue rules, 6 s TTL, row stacking, visibility and
  pooling stay unchanged; the fade-in intro and fade-out tail alpha now
  ease along cubic smoothstep curves via three documented public pure
  helpers right after their legacy counterparts (`feed_fade_alpha_eased`,
  `feed_fade_in_alpha_eased`, `feed_row_color_eased`):
  `feed_fade_alpha_eased(age, ttl)` returns 0 when `age` or `ttl` is
  non-finite or `ttl <= 0`, else opaque 1.0 while
  `age <= (ttl - FEED_FADE_S).max(0.0)` (5.0 s at `FEED_TTL_S` = 6.0, hold
  unchanged) and `t = ((age - start) / (ttl - start)).clamp(0.0, 1.0)`,
  cubic smoothstep `s = t * t * (3.0 - 2.0 * t)`, returning `1.0 - s` with
  zero velocity at tail start and expiry (opaque through age 5.0 s, 0.84375
  at 5.25 s brighter than legacy 0.75, 0.5 at 5.5 s equal legacy, 0.15625
  at 5.75 s dimmer than legacy 0.25, 0.0 at 6.0 s and older; a short ttl
  at most `FEED_FADE_S` eases from age 0: 0.5 s gives 1.0 at 0.0, 0.84375
  at 0.125, 0.5 at 0.25, 0.15625 at 0.375, 0.0 at 0.5);
  `feed_fade_in_alpha_eased(age)` returns 0.0 for non-finite or
  non-positive age, else `f = (age / FEED_FADE_IN_S).clamp(0.0, 1.0)` and
  cubic smoothstep `s = f * f * (3.0 - 2.0 * f)`: 0 at age 0, 0.15625 at
  0.0375 s (dimmer than legacy 0.25), 0.5 at the 0.075 s midpoint equal
  legacy, 0.84375 at 0.1125 s (brighter than legacy 0.75), 1.0 from 0.15 s
  on, with zero slope at both ends; both alphas are bounded `0.0..=1.0`,
  monotone (fade-out non-increasing in age, intro non-decreasing),
  deterministic and pure;
  `feed_row_color_eased(kind, age)` keeps `feed_color(kind)`'s RGB hue
  channels exactly and sets alpha to
  `feed_fade_alpha_eased(age, FEED_TTL_S) * feed_fade_in_alpha_eased(age)`
  (0.0 at age 0, 0.15625 / 0.5 / 0.84375 over the first 0.15 s at
  0.0375 / 0.075 / 0.1125 s, opaque 1.0 from 0.15 s through 5.0 s, then
  0.84375 / 0.5 / 0.15625 / 0.0 at 5.25 / 5.5 / 5.75 / 6.0 s and 0.0 for
  non-finite age or at/after 6.0 s); `update_hud` writes the pooled rows'
  colour every frame as `color.0 = feed_row_color_eased(*kind, *age);`
  with its comment block and module/helper docs updated for the eased
  smoothstep intro fade and fade-out tail; the legacy linear
  `feed_fade_alpha`, `feed_fade_in_alpha`, `feed_row_color`, `feed_slide_px`,
  `feed_exit_px` and `feed_exit_shrink_scale` helpers keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]`; the
  arrival pop/slide and exit slide/shrink/font/transform/visibility logic
  stay unchanged; the own-kill
  counter resyncs across match resets, so a multi-kill match never
  suppresses the next match's kill confirmations), lobby roster, a Tab- or
  gamepad-Select-held (#1118) scoreboard overlay (alive count, zone radius, next zone-shrink countdown
  as NEXT mm:ss, local kills and per-player health/OUT rows; the alive local
  `YOU` row reads `YOU  HP h/max  SH s/max  KILLS n` with health, shield,
  max health and max shield rounded and sanitized, dead players stay
  `YOU  OUT`, alive remote rows read `#{id}  {hp}/{max}  SH
  {shield}/{max_shield}` with the shield populated from snapshot shields
  tracked in `RemotePlayers`, dead remotes stay `#{id}  OUT`, and the
  header is unchanged), and
  projected nameplates over visible
  remote players (id + health + rounded distance, plus a remote's shield
  pool as `hp+shield` when shield is positive, e.g. `#3  87+50  25m`, while
  shield 0 keeps the plain `#id  hp  distm` label; the label pool is
  136 px wide; nearest 5 m capped at 80 m, colour-coded
  green/amber/red, pooled; low-health nameplates (`hp_frac <=
  NAMEPLATE_LOW_HP = 0.25`) now pulse red-orange per sRGB channel between
  `[1.0, 0.38, 0.20]` and `[1.0, 0.62, 0.38]` at 8.0 rad/s
  (`NAMEPLATE_LOW_PULSE_RAD_PER_S`, non-finite time at the midpoint) via
  `nameplate_color_at(hp_frac, t)`, while green (above 0.5) and amber
  (0.25-0.5) plates stay flat, the low colour sits at the pulse midpoint
  at t = 0, and the text, 136 px box, bucketing, LOS gating, pooling and
  visibility stay unchanged; labels ease from full alpha inside 40 m to the
  55% floor at/beyond 80 m via the cubic smoothstep
  `nameplate_far_alpha_eased(dist)` (non-finite or at/inside
  `NAMEPLATE_FADE_NEAR_M` = 40 m -> 1.0; farther out `t = ((dist - 40) /
  (80 - 40)).clamp(0.0, 1.0)`, `s = t * t * (3.0 - 2.0 * t)`, returns
  `1.0 + (NAMEPLATE_FAR_MIN_ALPHA - 1.0) * s` = `1.0 - 0.45 * s`, i.e. 0.55
  at/beyond `NAMEPLATE_MAX_DIST_M` = 80 m), matching the legacy linear
  `nameplate_far_alpha` at endpoints and midpoint (60 m -> 0.775) while
  holding brighter early (50 m -> 0.9296875 vs legacy 0.8875) and receding
  sooner late (70 m -> 0.6203125 vs legacy 0.6625), bounded 0.55..=1.0,
  non-increasing in dist, zero slope at both thresholds, finite,
  deterministic and pure; `update_nameplates` passes
  `nameplate_far_alpha_eased(c.dist)` into
  `nameplate_with_alpha(nameplate_color_at(hp_frac, t), ...)`, and the
  legacy linear `nameplate_far_alpha` keeps its body/signature unchanged
  and is marked `#[allow(dead_code)]`; when more than 8 remote candidates are
  visible, the nearest 8 by distance fill the slots with ties going to the
  lower id, so low ids never starve nearer players),
  shown only during a live match while the local player is alive (hidden in
  lobby, countdown and ended states, and while the local player is dead),
  line-of-sight gated so walls and other voxel cover hide them.
  The centre death screen (`YOU DIED` plus cause/placement line) now eases
  in over the first 0.45 s (`DEATH_FADE_S`) after local death: its alpha
  ramps 0.0 -> 1.0 via a cubic smoothstep in the pure guarded
  `death_fade_alpha_eased(elapsed)` / `death_color_eased(elapsed)` helpers
  (non-finite or non-positive elapsed is fully transparent; otherwise `f =
  (elapsed / DEATH_FADE_S).clamp(0.0, 1.0)`, `s = f * f * (3.0 - 2.0 * f)`
  returned as alpha), holds fully opaque for `elapsed >= 0.45` and resets
  when alive again, keeping the `YOU DIED` text content, death red
  `[1.0, 0.25, 0.2]` (`DEATH_TEXT_RGB`) hue and visibility rule unchanged.
  Endpoints and midpoint match the legacy linear curve (0.0 at death or
  non-finite, 1.0 at/after 0.45 s, 0.5 at 0.225 s), while the eased curve
  stays dimmer early (0.15625 vs legacy 0.25 at 0.1125 s) and brighter late
  (0.84375 vs legacy 0.75 at 0.3375 s), bounded `0.0..=1.0`,
  non-decreasing in elapsed with zero velocity at death and at full
  opacity, finite, deterministic and pure; `death_color_eased` returns
  `DEATH_TEXT_RGB` at that eased alpha. The death text
  also pops its font size at death on the eased quadratic runtime curve
  `death_font_size_eased(elapsed)`: non-finite elapsed returns the 28 px
  base (`DEATH_BASE_FONT_PX`); otherwise `t = (1.0 - elapsed.max(0.0) /
  DEATH_POP_S).clamp(0.0, 1.0)` (`DEATH_POP_S = 0.45` s), `s = t * t`, and
  it returns `DEATH_BASE_FONT_PX * (1.0 + DEATH_POP_SCALE_AMP * s)` with
  `DEATH_POP_SCALE_AMP = 0.25` (`28 * (1 + 0.25 * s)`): peak 35 px at death
  (`elapsed <= 0`) is unchanged, half-pop 29.75 px, quarter-elapsed
  31.9375 px, three-quarter-elapsed 28.4375 px, settled (elapsed >= 0.45)
  28 px. It settles faster right after death than the legacy linear curve
  with zero slope at the end of the pop window, equals `death_font_size` at
  the endpoints, sits strictly inside it (lower font) between, bounded
  28..=35 px, non-increasing with elapsed, finite, deterministic and pure.
  It is wired in `update_hud`'s death branch with
  `FontSize::Px(death_font_size_eased(hud.death_fade_timer))` alongside the
  unchanged fade colour, and the spawn size uses `DEATH_BASE_FONT_PX`;
  the eased fade helper and colours are unchanged by the pop. The death text
  also slides up
  into place as it fades in via the eased quadratic runtime curve
  `death_slide_px_eased(elapsed)` with `DEATH_SLIDE_PX = 10.0` (right after
  `DEATH_POP_S`): non-finite elapsed returns 0.0 px (settled); otherwise
  `t = (1.0 - elapsed.max(0.0) / DEATH_POP_S).clamp(0.0, 1.0)`, `s = t * t`
  and it returns `DEATH_SLIDE_PX * s` (`10 * s`), so at death (`elapsed <=
  0`) it starts 10 px below its resting position (unchanged), half-pop 2.5
  px, quarter-elapsed 5.625 px, three-quarter-elapsed 0.625 px, settled
  (elapsed >= 0.45) 0 px. It settles faster right after death with zero
  slope at the end of the pop window, equals `death_slide_px` at the
  endpoints, sits strictly inside it (smaller slide) between, bounded
  0..=10 px, non-increasing with elapsed, finite, deterministic and pure.
  It is written to the pooled node's `UiTransform.translation` y as
  `+slide` from `let slide = death_slide_px_eased(hud.death_fade_timer);`
  (positive Y = downward, since screen Y grows downward) only when changed,
  wired via `UiTransform::IDENTITY` on the death text spawn (now a single
  tuple insert with `DeathText` and `Visibility::Hidden`; `text_node` is
  untouched) and an optional `UiTransform` field on the shared `HudTextRow`
  query so only the death row moves; non-death rows have no `UiTransform`
  and are unchanged, as are the existing fade-in, colour and font-size pop.
  The legacy linear `death_font_size` / `death_slide_px` helpers keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]` as
  compatibility/test curves; module docs, constant docs and inline wiring
  comments were updated.
  The death text's colour and alpha also gently breathe after (and during)
  the fade-in via the pure guarded `death_text_color_at_eased(elapsed, t)`
  helper: non-finite `elapsed` or `t` returns the unchanged
  `death_color_eased(elapsed)` exactly (no pulse); otherwise `s = 0.5 + 0.5
  * sin(t * DEATH_TEXT_BREATH_RAD_PER_S)` with
  `DEATH_TEXT_BREATH_RAD_PER_S = 3.2` rad/s (~1.96 s cycle; 0 at the breath
  trough, 1 at the crest), `k = DEATH_TEXT_BREATH_PULL * s`
  (`DEATH_TEXT_BREATH_PULL = 0.35`), each sRGB channel of
  `death_color_eased(elapsed)` is lerped `base + (crest - base) * k`
  toward `DEATH_TEXT_TINT_CREST_RGB = [1.0, 0.52, 0.42]` (hot orange-red,
  documented right after `DEATH_SLIDE_PX`), and the alpha is the eased
  `death_fade_alpha_eased` envelope multiplied by
  `DEATH_TEXT_BREATH_MIN_ALPHA + (1.0 - DEATH_TEXT_BREATH_MIN_ALPHA) * s`
  (`DEATH_TEXT_BREATH_MIN_ALPHA = 0.84`, so 84%..100% of the eased fade
  alpha), so the label warms and brightens at each crest and returns to its
  base red through the trough; at full fade it equals the legacy
  `death_text_color_at` exactly and its RGB channels match it at every
  `(elapsed, t)` (only the envelope alpha differs); always finite, each
  channel bounded between base and crest, alpha in
  `[base_alpha * 0.84, base_alpha]`, periodic with `TAU / 3.2`,
  deterministic. It is wired in `update_hud`'s death text loop as `c.0 =
  death_text_color_at_eased(hud.death_fade_timer, t)`, and `spawn_hud`
  seeds the death text with `death_color_eased(DEATH_FADE_S)`, while the
  eased font-size pop and slide-up, the legacy linear `death_font_size` /
  `death_slide_px` compatibility curves, visibility and alive reset
  (`death_fade_timer = 0.0`) stay unchanged. The legacy linear
  `death_fade_alpha`,
  `death_color` and `death_text_color_at` helpers keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]` as
  compatibility/test curves; module docs, constant docs, helper docs and
  inline wiring comments were updated. In sync with that tint/alpha pulse
  the label's
  `UiTransform.scale` also breathes via the pure guarded
  `death_text_breath_scale(t)` helper (`DEATH_TEXT_BREATH_SCALE_AMP = 0.02`,
  documented right after `DEATH_TEXT_BREATH_RAD_PER_S`): non-finite `t`
  returns 1.0 exactly; otherwise `1.0 + DEATH_TEXT_BREATH_SCALE_AMP *
  sin(t * DEATH_TEXT_BREATH_RAD_PER_S)`, i.e. `1.0 + 0.02 * sin(t * 3.2)`,
  oscillating 0.98..=1.02 at the same 3.2 rad/s phase as the tint/alpha
  breath, so the crest (1.02) lines up with the warm bright tint and full
  fade alpha while the trough (0.98) sits at the base death red and 84% fade
  alpha; always finite and positive, bounded `0.98..=1.02`, periodic with
  `TAU / 3.2` (~1.96 s), deterministic. It is wired in `update_hud`'s death
  text branch (inside `if let Some(mut tr) = tr`, alongside the unchanged
  settle slide translation) as `let scale =
  Vec2::splat(death_text_breath_scale(t)); if tr.scale != scale { tr.scale =
  scale; }`, so `UiTransform.scale` is written only when changed; the
  translation settle slide (`death_slide_px_eased`), colour pulse
  (`death_text_color_at_eased`), eased font pop (`death_font_size_eased`),
  text, visibility and alive reset stay unchanged.
  Shield hits flash the shield bar bright cyan-white and add a blue
  vignette pulse beside the red health vignette; while low health drives
  that red damage vignette its RGB now warms from deep red
  `VIGNETTE_RED_RGB` `[1.0, 0.08, 0.04]` toward hot orange
  `VIGNETTE_LOW_PULSE_RGB` `[1.0, 0.34, 0.12]` at the pulse crest via
  `vignette_red_tint(hp_frac, flash, t)` (weight `pulse * ((low_a -
  flash_a) / low_a).clamp(0.0, 1.0)` with `pulse = 0.5 + 0.5 *
  sin(t * 5.0)` and `low_a`/`flash_a` matching `vignette_alpha`): troughs
  stay deep red, fresh dominating health flashes keep pure red and warmth
  returns smoothly as the flash decays, full/mid/dead/NaN HP stays flat
  red, `t = 0` and non-finite time sit at the midpoint, while
  `vignette_rgba` alphas, shield blue tint and flash timing stay
  unchanged (these linear-depth helpers are now kept unchanged under
  `#[allow(dead_code)]`; runtime uses the urgent helpers below, which
  combine the eased depth with the accelerating pulse tempo); while shield is low
  (above 0 up to 25%) the bar pulses between deep blue and bright cyan,
  with a fresh hit flash still taking precedence, and since #1110 that
  pulse tempo accelerates from 6.0 rad/s at the threshold toward 9.0 rad/s
  near empty shield (see the #1110 entry below). A fresh shield hit's
  flat blue flash now also breathes while it decays: pure guarded
  `shield_flash_tint_at(t)` pulses each sRGB channel between
  `SHIELD_FLASH_COLOR` `[0.55, 0.85, 1.0]` (trough) and
  `SHIELD_FLASH_PULSE_COLOR` `[0.78, 0.94, 1.0]` (icy crest) at
  `SHIELD_FLASH_PULSE_RAD_PER_S = 10.0` rad/s (~0.63 s cycle;
  `s = 0.5 + 0.5 * sin(t * 10.0)`, non-finite `t` returns
  `SHIELD_FLASH_COLOR` exactly, always opaque, finite, each channel
  bounded between base and crest, periodic, deterministic), and pure
  guarded `shield_fill_color_at(shield_frac, shield_flash, t)` returns
  that pulse while the normalized flash exceeds `SHIELD_FLASH_TINT_MIN`
  (0.05), otherwise delegating to the unchanged `shield_fill_color`
  (low-shield pulse and normal colour preserved exactly); since #1110 the
  old static-tempo `shield_fill_color_at` keeps its unchanged
  body/signature under `#[allow(dead_code)]` as a compatibility/test
  helper, and `update_hud` calls
  `shield_fill_color_urgent_at(sh_frac, sh_flash, t)` instead: the
  fresh-hit flash pulse stays at 10 rad/s while the low-shield pulse phase
  accelerates with urgency as shield falls (see the #1110 entry below).
  While health is low
  (above 0 and below 30%) the health bar pulses between deep red and
  warning red-orange, a fresh damage flash takes precedence with a
  pulsing warm red, and an empty bar is shown deep red. The bottom-left
  `HP | SH` readout
  text now mirrors those bar cues via `health_line_color(hp_frac,
  hud.flash, t)`: plain white while healthy (`hp_frac >= LOW_HP_FRAC`,
  0.30), the pulsing damage-flash colour while a damage flash is active
  (finite `hp_flash` above `HEALTH_FLASH_TINT_MIN`),
  deep red `HEALTH_LOW_COLOR` `[0.70, 0.14, 0.10]` at zero (or negative)
  health, and the same red-orange low-HP pulse between deep red and
  bright `[1.0, 0.45, 0.30]` at a base 6.0 rad/s (`s = 0.5 + 0.5 * sin(t *
  rate)`, non-finite time treated as 0.0 -> midpoint; since #1101 the
  runtime rate accelerates toward 9.0 rad/s near death, see below) for
  `0 < hp_frac < 0.30`,
  written per frame (not gated on the ~0.1 s text refresh; the spawn
  colour stays white); non-finite `hp_frac` is treated as full health and
  the result is always opaque, finite and deterministic, while the readout
  text (`HP {:.0} | SH {:.0}`), 16 px size, position, normal/low-HP
  health bar fill colours and shield logic stay unchanged. The fresh
  health damage flash now pulses on BOTH the health bar fill and the
  bottom-left readout: pure guarded `health_flash_tint_at(t)` breathes
  each sRGB channel between `HEALTH_FLASH_COLOR` `[0.92, 0.28, 0.20]`
  (trough) and the warm crest `HEALTH_FLASH_PULSE_COLOR` `[1.0, 0.55,
  0.42]` at `HEALTH_FLASH_PULSE_RAD_PER_S = 10.0` rad/s (~0.63 s cycle;
  `s = 0.5 + 0.5 * sin(t * 10.0)`, non-finite `t` returns
  `HEALTH_FLASH_COLOR` exactly, always opaque, finite, channels bounded
  between base and crest, periodic `TAU / 10`, deterministic). Pure
  guarded `health_fill_color_at(hp_frac, hp_flash, t)` and
  `health_line_color_at(hp_frac, hp_flash, t)` normalize `hp_flash` like
  the legacy helpers (non-finite -> 0.0, clamp 0..=1) and return
  `health_flash_tint_at(t)` while it exceeds `HEALTH_FLASH_TINT_MIN`
  (0.05), otherwise delegating to the unchanged `health_fill_color` /
  `health_line_color` (empty/low-HP pulse, normal green/white and dead
  colours preserved exactly); `update_hud` wires both helpers so bar
  fill and readout pulse together. Since #1101 the old static-tempo
  `health_fill_color_at` / `health_line_color_at` stay unchanged under
  `#[allow(dead_code)]` as compatibility/test helpers, and `update_hud`
  instead calls `health_fill_color_urgent_at` (`let hp_color =
  health_fill_color_urgent_at(hp_frac, hp_flash, t);`, ~line 8641) for
  the bar fill and `health_line_color_urgent_at` (`c.0 =
  health_line_color_urgent_at(hp_frac, hp_flash, t);`, ~line 8999) for
  the readout, whose low-HP pulse accelerates with urgency (see the
  #1101 entry below); the legacy helpers, shield pulse helpers, vignette
  helpers, legacy flash decay and legacy low-HP helpers stay unchanged. Raw health/shield hit flash weights still
  decay linearly per frame at `SHIELD_FLASH_DECAY_PER_S` (2.5/s, armed by
  `hit_flash`), while display weights ease through the pure guarded cubic
  smoothstep `hud_flash_weight_eased(weight)`: non-finite `weight` -> `0.0`;
  otherwise `w = weight.clamp(0.0, 1.0)` and `w * w * (3.0 - 2.0 * w)`.
  Guards, endpoints and midpoint are preserved (non-finite or `<= 0.0` ->
  `0.0`, `0.5` -> `0.5`, `>= 1.0` -> `1.0`), quarter weight eases to
  `0.15625` and three quarters to `0.84375`; bounded `0.0..=1.0`,
  non-decreasing, finite/deterministic/pure with zero slope at rest and
  full flash. `update_hud` computes `hp_flash =
  hud_flash_weight_eased(hud.flash)` and `sh_flash =
  hud_flash_weight_eased(hud.shield_flash)` and passes them to
  `vignette_rgba_urgent`, `health_fill_color_urgent_at`,
  `shield_fill_color_urgent_at` and `health_line_color_urgent_at`, so the
  fill/line tint-pulse thresholds
  (`HEALTH_FLASH_TINT_MIN` / `SHIELD_FLASH_TINT_MIN`, both 0.05) now
  compare against the eased display weight (a raw flash of 0.1 eases to
  ~0.028, below the 0.05 shield threshold, so the fill falls back to its
  resting colour as the weight settles). Low-health vignette depth is also
  cubic-smoothstep-eased instead of linear: pure guarded
  `low_health_depth_eased(hp_frac)` returns 0.0 exactly for non-finite
  input, `hp_frac <= 0` and `hp_frac >= LOW_HP_FRAC` (0.30); otherwise
  `d = 1.0 - (hp_frac / LOW_HP_FRAC).clamp(0.0, 1.0)` mapped through
  `d * d * (3.0 - 2.0 * d)`. Values: `0.75 * LOW_HP_FRAC` (d = 0.25) ->
  0.15625, `0.5 * LOW_HP_FRAC` -> 0.5 (midpoint preserved), `0.25 *
  LOW_HP_FRAC` (d = 0.75) -> 0.84375, near threshold `0.99 * LOW_HP_FRAC`
  -> at most 1e-3, near death `0.01 * LOW_HP_FRAC` -> at least 0.999
  (zero slope at the threshold and approaching death); bounded 0.0..=1.0,
  non-increasing as `hp_frac` rises over the alive low-HP range, finite,
  deterministic and pure (dead/exact-zero still returns 0.0 while near-zero
  alive approaches ~1.0, an intentional discontinuity at death). Private
  `vignette_alpha_eased(hp_frac, flash, t)` right after `vignette_alpha`
  has the same shape and guards (`flash_a = flash.clamp(0.0, 1.0) * 0.35`),
  but inside `hp_frac < LOW_HP_FRAC && hp_frac > 0.0` uses `depth =
  low_health_depth_eased(hp_frac)` in `low_a = (0.10 + 0.22 * depth) *
  (0.75 + 0.25 * (t * 5.0).sin())`; outside that range `low_a = 0.0`, so
  the 0.10 pulse floor never applies at or above the threshold, at zero
  health or for non-finite input, and the return is
  `flash_a.max(low_a).clamp(0.0, 0.5)`. Public
  `vignette_red_tint_eased(hp_frac, flash, t)` right after
  `vignette_red_tint` mirrors the legacy sanitisation (non-finite hp ->
  1.0, flash -> 0.0, t -> 0.0; clamp 0..=1), pulse `0.5 + 0.5 * sin(t *
  5.0)`, flash-dominance weight `pulse * ((low_a - flash_a) /
  low_a).clamp(0.0, 1.0)` and RGB lerp from `VIGNETTE_RED_RGB` toward
  `VIGNETTE_LOW_PULSE_RGB`, but takes depth from `low_health_depth_eased`;
  non-finite/outside-range behaviour equals legacy. Private
  `vignette_rgba_eased(hp_frac, hp_flash, shield_flash, t)` right after
  `vignette_rgba` mirrors the legacy sanitisation and red-vs-blue
  dominance (`blue_a = (shield_flash * VIGNETTE_SHIELD_ALPHA).clamp(0.0,
  0.5)` unchanged) using `vignette_alpha_eased` /
  `vignette_red_tint_eased`. At the `t = PI / 10` pulse crest (`sin(5t) =
  1`, pulse factor 0.75 + 0.25 = 1.0): `hp_frac = 0.25 * LOW_HP_FRAC` ->
  eased depth 0.84375, `low_a = 0.10 + 0.22 * 0.84375 = 0.285625` vs
  legacy linear depth 0.75 -> 0.265; `hp_frac = 0.75 * LOW_HP_FRAC` ->
  depth 0.15625, `low_a = 0.134375` vs legacy 0.155; midpoint `0.5 *
  LOW_HP_FRAC` equals legacy (depth 0.5, `low_a = 0.21` at crest), as do
  outside-range/non-finite inputs and the shield-blue-dominant branch.
  These eased helpers are now marked `#[allow(dead_code)]` and kept
  unchanged as compatibility/test curves (fixed 5.0 rad/s pulse); the
  runtime uses the urgent variants below. The low-health vignette pulse
  tempo now also accelerates with urgency: constants after `LOW_HP_FRAC`
  (0.30) `LOW_HEALTH_PULSE_BASE_RAD_PER_S = 5.0` (base angular rate at
  the threshold, equal to the legacy fixed 5.0 rad/s, ~1.26 s per cycle)
  and `LOW_HEALTH_PULSE_URGENT_RAD_PER_S = 7.5` (near death, 50% faster,
  ~0.84 s per cycle), plus documented public pure
  `low_health_pulse_rate_rad_per_s(hp_frac) -> f32` right after
  `low_health_depth_eased`: non-finite input, `hp_frac <= 0.0` (`0.0`,
  `-0.1`) or `hp_frac >= LOW_HP_FRAC` (0.30, 0.31, 0.5, 1.0) returns
  `LOW_HEALTH_PULSE_BASE_RAD_PER_S` (5.0 exactly, so the pulse phase
  stays at the legacy rate outside the low band and for invalid input);
  otherwise `depth = low_health_depth_eased(hp_frac)` and the rate is
  `LOW_HEALTH_PULSE_BASE_RAD_PER_S + (LOW_HEALTH_PULSE_URGENT_RAD_PER_S -
  LOW_HEALTH_PULSE_BASE_RAD_PER_S) * depth` (= `5.0 + 2.5 * depth`).
  Values: `0.75 * LOW_HP_FRAC` (depth 0.15625) -> 5.390625, `0.5 *
  LOW_HP_FRAC` (depth 0.5) -> 6.25, `0.25 * LOW_HP_FRAC` (depth 0.84375)
  -> 7.109375, near threshold `0.99 * LOW_HP_FRAC` -> ~5.00074 (within
  1e-2 of base), near death `0.01 * LOW_HP_FRAC` -> ~7.49926; bounded
  `5.0..=7.5`, non-increasing as `hp_frac` rises (rate accelerates as
  health falls), continuous at the threshold, finite, deterministic and
  pure, in step with the accelerating LowHealth audio warning cadence
  (#1093: `LOW_HEALTH_WARN_SLOW_S` 2.4 s / `LOW_HEALTH_WARN_FAST_S` 0.8 s
  in game.rs). Private `vignette_alpha_urgent(hp_frac, flash, t)` right
  after `vignette_alpha_eased` mirrors it exactly (sanitisation:
  non-finite hp -> 1.0 clamp 0..=1, non-finite flash -> 0.0 clamp 0..=1,
  non-finite t -> 0.0; `flash_a = flash * 0.35`; inside
  `hp_frac < LOW_HP_FRAC && hp_frac > 0.0` `depth =
  low_health_depth_eased(hp_frac)`, `low_a = (0.10 + 0.22 * depth) *
  (0.75 + 0.25 * phase.sin())`, else 0; returns
  `flash_a.max(low_a).clamp(0.0, 0.5)`) except `phase = t *
  low_health_pulse_rate_rad_per_s(hp_frac)` replaces the fixed `t * 5.0`.
  Public `vignette_red_tint_urgent(hp_frac, flash, t)` right after
  `vignette_red_tint_eased` keeps the same guards, flat `VIGNETTE_RED_RGB`
  outside the low range, flash-dominance weight `pulse * ((low_a -
  flash_a) / low_a).clamp(0.0, 1.0)` (`low_a` as in
  `vignette_alpha_urgent`, `pulse = 0.5 + 0.5 * phase.sin()`, weight 0
  when `low_a <= 0`) and per-channel lerp `VIGNETTE_RED_RGB` ->
  `VIGNETTE_LOW_PULSE_RGB`, with the accelerated `phase`. Private
  `vignette_rgba_urgent(hp_frac, hp_flash, shield_flash, t)` right after
  `vignette_rgba_eased` keeps identical sanitisation, red-vs-blue
  dominance and shield blue alpha (`(shield_flash * VIGNETTE_SHIELD_ALPHA
  0.28).clamp(0.0, 0.5)`), with the red branch using
  `vignette_alpha_urgent` / `vignette_red_tint_urgent` and the blue
  branch unchanged `[VIGNETTE_BLUE_RGB..., blue_a]`. Parity: outside the
  low band, at the threshold, dead/negative/non-finite hp and at `t = 0`
  (both phases zero) the urgent outputs match the eased helpers (rate
  stays base 5.0); the blue-dominant branch is identical; at deep low HP
  (`0.25 * LOW_HP_FRAC`) at `t = PI / 10` the urgent phase differs from
  the base 5.0 rad/s phase so alpha and tint differ from the eased
  helpers by > 1e-3 (and at the midpoint `0.5 * LOW_HP_FRAC`, rate 6.25,
  urgent alpha also diverges); all outputs finite and bounded (alpha
  `0.0..=0.5`, RGB `0.0..=1.0`), guarded, deterministic. `update_hud`
  now calls `vignette_rgba_urgent(hp_frac, hp_flash, sh_flash, t)` in
  place of `vignette_rgba_eased` with `hp_flash` / `sh_flash` still from
  `hud_flash_weight_eased(hud.flash)` /
  `hud_flash_weight_eased(hud.shield_flash)`, and its inline comment
  describes the accelerating 5.0 -> 7.5 rad/s tempo via
  `low_health_pulse_rate_rad_per_s` while the zero-slope depth ramp and
  red/blue dominance stay unchanged. The eased helpers
  `vignette_alpha_eased`, `vignette_red_tint_eased` and
  `vignette_rgba_eased` keep their bodies/signatures unchanged and are
  marked `#[allow(dead_code)]` as compatibility/test curves; legacy
  `vignette_alpha`, `vignette_red_tint` and `vignette_rgba` keep their
  bodies/signatures unchanged under `#[allow(dead_code)]`. Module docs
  (header sections), `LOW_HP_FRAC` / `LOW_HEALTH_PULSE_*` / VIGNETTE
  constant docs, helper docs and the inline comment updated; tests
  `low_health_pulse_rate_eases_with_urgency` and
  `vignette_urgent_matches_eased_at_base_and_pulses_faster_when_low`
  added (existing vignette/eased/legacy tests pass unchanged; 1052 tests
  at merge: 1050 baseline + 2).
  Health/shield damage-trail ghost bars now drain with a cubic-smoothstep
  display ease instead of a linear ramp: `GhostBar` still holds for
  `GHOST_DELAY_S` (0.6 s) after a drop and snaps up immediately on
  heal/regen, but raw linear drain progress (`drain_progress`,
  0.0..=1.0) advances at `GHOST_DRAIN_PER_S / span` per second over the
  current gap `span = drain_from - target` (so total drain duration still
  matches the legacy `GHOST_DRAIN_PER_S = 0.35` value/s rate) while the
  displayed `.value` is derived through the pure guarded public helpers
  `ghost_drain_remaining_eased(progress)` / `ghost_drain_value_eased(from,
  target, progress)`. `ghost_drain_remaining_eased`: non-finite progress ->
  0.0 (safe fully-drained fallback); otherwise `p = progress.clamp(0.0,
  1.0)`, `r = 1.0 - p`, returning `r * r * (3.0 - 2.0 * r)` (equivalent
  to `1.0 - p * p * (3.0 - 2.0 * p)`). Values: `<= 0.0` -> 1.0, `0.25` ->
  0.84375, `0.5` -> 0.5, `0.75` -> 0.15625, `>= 1.0` -> 0.0; bounded
  0.0..=1.0, non-increasing in progress, zero slope at drain start and
  finish, finite, deterministic and pure. `ghost_drain_value_eased`
  sanitises `target` (non-finite -> 0.0, else clamped 0.0..=1.0) and
  `from` (non-finite -> `target`, else clamped 0.0..=1.0), returns
  `target` when `from <= target`, otherwise `target + (from - target) *
  ghost_drain_remaining_eased(progress)`; so negative progress clamps to
  `from`, progress >= 1 or non-finite gives `target`, values stay bounded
  `target..=from` and monotone non-increasing (for `from = 1.0`, `target =
  0.5`: `0.25` -> 0.921875, `0.5` -> 0.75, `0.75` -> 0.578125; to zero:
  `0.84375` / `0.5` / `0.15625`). `GhostBar` carries `value` (eased
  displayed trail), `last_target`, `delay_left`, `drain_from` and
  `drain_progress`; `step(target, dt)` sanitises target (finite -> clamp
  0..=1, non-finite -> `last_target`) and dt (finite and > 0, else 0),
  re-arms the 0.6 s hold on a drop (re-anchoring `drain_from` to the
  current displayed `value` mid-drain so there is no jump), snaps
  `value = target` on heal/regen catch-up, and otherwise drains the eased
  value from `drain_from` toward target once the hold expires, with
  partial heals keeping the segment anchor/progress. Runtime wiring is
  unchanged (`update_hud` still calls `hud.ghost.step(hp_frac, dt)` and
  `hud.shield_ghost.step(sh_frac, dt)`, and the ghost bar widths still
  read `hud.ghost.value` / `hud.shield_ghost.value`), existing tests
  `ghost_holds_then_drains` and `shield_ghost_bar_mirrors_health_ghost`
  pass unchanged, and new tests `ghost_drain_eased_settles_smoothly` and
  `ghost_bar_eased_drain_holds_and_smoothsteps` pin guards/values/bounds
  and the hold, eased quarters, re-anchor continuity and NaN safety.
  Health damage also kicks
  the camera hit flinch beside them (shield-only damage does not flinch);
  the help overlay (H key or gamepad Start, #1118) lists the Tab scoreboard
  and F10: HUD, F11: fullscreen and F12: screenshot, two fixed gamepad
  control lines (#1124: `pad: LeftStick move ...` and `pad: D-pad
  Left/Right cycle weapons ...`; since #1139 its pointer line starts
  `click: lock mouse (or pad A)  Esc: unlock`), and closes with the `gfx:`
  line listing
  the F2-F8 graphics/audio hotkeys (quality, AA, CAS, wireframe, fog,
  mute, audio debug) (7 lines total since #1124; it was 5 before, with
  `gfx:` added as the fifth line); F10 hides and restores the entire HUD (panels, feed,
  banners, toasts, vignette, crosshair and nameplates) for clean
  screenshots (gameplay only — ignored while a menu screen is open since
  #1153).
  A "ZONE SHRINKING | R{radius}m" banner appears for ~2.5 s whenever the
  server drops the zone radius (`ZONE_BANNER_S = 2.5`), its alpha gently
  breathing between 78% and 100% of its smoothstep-eased fade envelope at
  6 rad/s (`ZONE_BANNER_FADE_S = 0.6`, `ZONE_BANNER_PULSE_MIN = 0.78`,
  `ZONE_BANNER_PULSE_RAD_PER_S = 6.0`) without ever exceeding the fade-out,
  and its font size now also pops from the 26 px base up to 31.72 px
  (`26 * 1.22`) when the banner arms and settles back to 26 px over 0.3 s
  of banner age on a quadratic ease via pure guarded
  `zone_banner_font_size_eased(timer, duration)`: non-finite timer or
  duration, or timer <= 0, or duration <= 0, returns the base
  `ZONE_BANNER_BASE_FONT_PX` (26 px); otherwise `elapsed = (duration -
  timer).max(0)`, `t = (1 - elapsed / ZONE_BANNER_POP_S).clamp(0, 1)`
  (`ZONE_BANNER_POP_S = 0.3`), `s = t^2`, returning
  `26 * (1 + ZONE_BANNER_POP_SCALE_AMP * s)` (`ZONE_BANNER_POP_SCALE_AMP
  = 0.22`). Arm-time peak is unchanged at 31.72 px when timer == duration
  (over-armed timers with timer > duration clamp elapsed to 0, staying at
  the peak); values include 27.43 px at half elapsed 0.15 s (`t = 0.5`,
  `s = 0.25`), 29.2175 px at quarter elapsed 0.075 s (`t = 0.75`,
  `s = 0.5625`), 26.3575 px at three-quarter elapsed 0.225 s (`t = 0.25`,
  `s = 0.0625`) and 26 px once settled (elapsed >= 0.3 or timer <= 0).
  The eased curve settles faster right after arming, has zero slope at
  the end of the pop window, equals the legacy linear curve at both
  endpoints and stays strictly inside it between them, always bounded
  26.0..=31.72, non-decreasing as timer grows toward duration, finite and
  deterministic; the legacy linear `zone_banner_font_size` body and
  signature stay unchanged and it is marked `#[allow(dead_code)]`; in
  sync with that
  pop the banner also slides down into place at arm via the pure guarded
  quadratic ease-out `zone_banner_slide_px_eased(timer, duration)`
  (`ZONE_BANNER_SLIDE_PX = 10.0`): non-finite timer or duration, or
  non-positive duration, returns 0; otherwise
  `elapsed = (duration - timer).max(0.0)`,
  `t = (elapsed / ZONE_BANNER_POP_S).clamp(0.0, 1.0)`
  (`ZONE_BANNER_POP_S = 0.3`), `rest = 1.0 - t`, returning
  `10.0 * rest * rest`. At arm/over-armed (`timer >= duration`) it starts
  10 px above rest; quarter elapsed 0.075 s -> 5.625 px (legacy 7.5),
  half elapsed 0.15 s -> 2.5 px (legacy 5.0), three-quarter elapsed 0.225 s
  -> 0.625 px (legacy 2.5), and settled (`elapsed >= 0.3`, timer <= 2.2) ->
  0 px; it equals the legacy linear `zone_banner_slide_px` at both
  endpoints, settles faster right after arming, has zero slope at the end
  of the pop window and sits strictly inside the legacy curve between the
  endpoints, bounded 0.0..=10.0, non-increasing as elapsed grows (as `timer`
  grows toward `duration`), finite and deterministic. During the final
  `ZONE_BANNER_FADE_S` (0.6 s) fade tail the banner also drifts upward by
  up to `ZONE_BANNER_EXIT_PX = 6.0` px via the pure guarded cubic smoothstep
  `zone_banner_exit_px_eased(timer)`: non-finite timer -> 0.0; otherwise
  `remaining = timer.clamp(0.0, 0.6)`,
  `f = (1.0 - remaining / 0.6).clamp(0.0, 1.0)`, `s = f * f * (3.0 - 2.0 * f)`,
  returning `6.0 * s`; 0 px while timer >= 0.6 (hold), 6 px at timer <= 0
  (expiry, negative timers clamp there), matching the legacy linear
  `zone_banner_exit_px` at the endpoints and midpoint (timer 0.3, `f = 0.5`,
  `s = 0.5`, 3.0 px), trailing it at timer 0.45 (`f = 0.25`,
  `s = 0.15625`, 0.9375 px vs legacy 1.5 px) and leading it at timer 0.15
  (`f = 0.75`, `s = 0.84375`, 5.0625 px vs legacy 4.5 px), with zero
  velocity at tail start and expiry; bounded 0.0..=6.0, non-increasing as
  timer grows, finite and deterministic. Composed on the same
  `UiTransform.translation` y as `-(slide + exit)` (negative Y = upward on
  screen) so fading warnings lift away rather than just dissolving in
  place, and during that same final `ZONE_BANNER_FADE_S` (0.6 s) fade tail
  the banner's font size also recedes by up to
  `ZONE_BANNER_EXIT_SHRINK_FRAC = 0.10` (10%: 26 px down to 23.4 px at
  expiry) via the pure guarded cubic smoothstep
  `zone_banner_exit_shrink_scale_eased(timer)`: non-finite timer -> 1.0;
  same `remaining`/`f`/`s` as the exit float, returning
  `1.0 - 0.10 * s`; 1.0 while timer >= 0.6 (hold), 0.90 at timer <= 0
  (expiry, negative timers clamp there), equal to the legacy linear
  `zone_banner_exit_shrink_scale` at the endpoints and midpoint (timer 0.3
  -> 0.95), trailing it at timer 0.45 (0.984375) and leading it at timer
  0.15 (0.915625), with zero velocity at tail start and expiry; bounded
  0.90..=1.0, positive, non-decreasing as timer grows, finite and
  deterministic. In `update_hud` the eased exit shrink multiplies the eased
  `zone_banner_font_size_eased(hud.zone_banner_timer, ZONE_BANNER_S)` pop
  (`FontSize::Px(zone_banner_font_size_eased(hud.zone_banner_timer,
  ZONE_BANNER_S) * zone_banner_exit_shrink_scale_eased(hud.zone_banner_timer))`)
  and the slide/exit drive the transform
  (`let slide = zone_banner_slide_px_eased(hud.zone_banner_timer,
  ZONE_BANNER_S);`, `let exit = zone_banner_exit_px_eased(hud.zone_banner_timer);`,
  `Val2::new(Val::Px(0.0), Val::Px(-(slide + exit)))`), so the live size
  spans 23.4 px (expiry) .. 31.72 px (peak) and the 0.3 s pop settles at
  timer 2.2 before the 0.6 s fade tail starts; the minus-sum composition,
  text and visibility are unchanged, and the legacy linear
  `zone_banner_font_size`,
  `zone_banner_slide_px`, `zone_banner_exit_px` and
  `zone_banner_exit_shrink_scale` bodies/signatures stay unchanged and are
  marked `#[allow(dead_code)]` as compatibility/test curves; the
  0.3 s slide-in pop window (ends at timer 2.2) still never overlaps the
  0.6 s fade tail, and its tint now
  also breathes in sync with that alpha pulse via `zone_banner_tint_at(t)`:
  non-finite `t` returns the base `ZONE_BANNER_RGB = [1.0, 0.55, 0.22]`
  (trough), otherwise `s = 0.5 + 0.5 * sin(t * 6.0)` interpolates each
  channel from base to `ZONE_BANNER_TINT_CREST_RGB = [1.0, 0.76, 0.5]`
  (crest), giving the midpoint `[1.0, 0.655, 0.36]` at t = 0 and a TAU/6.0
  period (bounded base..crest), with the eased runtime wrapper
  `zone_banner_color_at_eased(timer, duration, t)` composing that RGB with
  the alpha of `zone_banner_pulse_alpha_eased(timer, duration, t)`, wired in
  `update_hud`'s zone banner block (`color.0 =
  zone_banner_color_at_eased(hud.zone_banner_timer, ZONE_BANNER_S, t);`) in
  place of the old inline orange colour. The eased fade envelope
  `zone_banner_alpha_eased(timer, duration)` uses the same guards as legacy
  (non-finite timer or duration, or timer <= 0 or duration <= 0 -> 0.0);
  otherwise `fade = (timer / ZONE_BANNER_FADE_S).clamp(0.0, 1.0)`,
  `cap = (duration / ZONE_BANNER_FADE_S).clamp(0.0, 1.0)`,
  `f = fade.min(cap)` and cubic smoothstep `f * f * (3.0 - 2.0 * f)`
  (equivalently the minimum of the smoothstepped fade and cap), so normal
  durations (>= the 0.6 s fade window) hold 1.0 while timer >= 0.6, expire
  at 0.0 at timer 0, equal legacy 0.5 at the midpoint (timer 0.3), stay
  brighter early in the tail (timer 0.45 -> 0.84375 vs legacy 0.75) and dim
  gently late (timer 0.15 -> 0.15625 vs legacy 0.25), with zero velocity at
  the start and expiry of the fade tail; short durations are capped by the
  smoothstepped cap (duration 0.18 s = 0.3 * fade window -> 0.216 at
  timer >= 0.18 vs legacy 0.3, and 0.06075 at timer 0.09), bounded
  0.0..=1.0, non-decreasing in timer, finite, deterministic and pure. The
  eased pulse `zone_banner_pulse_alpha_eased(timer, duration, t)` takes
  `base = zone_banner_alpha_eased(timer, duration)`, returns 0.0 when base
  <= 0.0, treats non-finite `t` as 0.0, computes
  `s = 0.5 + 0.5 * sin(tt * 6.0)` and returns `base * (0.78 + 0.22 * s)`; at
  timer 0.3 (base 0.5) the crest `t = PI / 12` equals 0.5, the trough
  `t = 3 * PI / 12` is 0.39 and non-finite `t` gives 0.445 (midpoint factor
  0.89), bounded `base * 0.78..=base`, periodic with `TAU / 6.0` and zero
  when base is zero. Legacy linear `zone_banner_alpha`,
  `zone_banner_pulse_alpha` and `zone_banner_color_at` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]`; the font
  pop/slide/exit/shrink, text, base position and visibility stay unchanged,
  the big gold centre countdown number now pops its font size on each tick
  change (3 -> 2 -> 1) from the 92 px base (`COUNTDOWN_BASE_FONT_PX`) up
  to 112.24 px (`92 * 1.22`), settling back to 92 px over
  `COUNTDOWN_POP_S = 0.25` s along a quadratic ease-out via the pure guarded
  `countdown_font_size_eased(pop_timer)`: non-finite or non-positive pop
  timers rest at 92 px; otherwise `t = (pop_timer /
  COUNTDOWN_POP_S).clamp(0, 1)`, `s = t * t`, and the size is
  `92 * (1 + 0.22 * s)` (`COUNTDOWN_POP_SCALE_AMP = 0.22`), so the peak is
  unchanged while the pop drops faster right after each tick and settles
  with zero slope as the timer runs out; at half timer 97.06 px, quarter
  timer 93.265 px, three-quarter timer 103.385 px; bounded 92..=112.24 px,
  non-decreasing in timer, finite, deterministic and pure. Its colour also
  flashes on each tick change from the resting gold
  `COUNTDOWN_BASE_RGB = [0.95, 0.85, 0.40]` to the brighter warm-white
  crest `COUNTDOWN_POP_CREST_RGB = [1.0, 0.97, 0.72]` and settles back to
  gold over the same `COUNTDOWN_POP_S` (0.25 s) window via
  `countdown_color_eased(pop_timer)`: same guards returning resting gold,
  otherwise each sRGB channel is `base + (crest - base) * s` on the same
  `s = t^2` (`t = (pop_timer / COUNTDOWN_POP_S).clamp(0, 1)`), always
  opaque (alpha 1.0), bounded between base and crest, with half timer
  `base + 0.25 * (crest - base)` per channel. Both eased curves equal the
  legacy linear `countdown_font_size` / `countdown_color` at the endpoints
  (`t = 0` rest at 92 px / gold, `t = 1` crest at 112.24 px / warm-white,
  over-long timers clamping at the peak/crest), stay strictly between rest
  and the legacy linear curve inside the window, and share the same `t^2`
  envelope in lockstep. Wired in `update_hud`'s countdown branch as
  `FontSize::Px(countdown_font_size_eased(hud.countdown_pop_timer))` and
  `c.0 = countdown_color_eased(hud.countdown_pop_timer)`, with the
  countdown text spawning with `countdown_color(0.0)` (identical RGB to
  the old literal) and existing `countdown_num` unchanged; the legacy
  linear `countdown_font_size` / `countdown_color` keep their
  bodies/signatures unchanged with `#[allow(dead_code)]` compatibility
  comments, while the number text/logic and visibility stay unchanged,
  a "FIGHT!" banner marks the transition
  from countdown to live, its alpha composing the smoothstep-eased fade
  envelope with a gentle breathing pulse (multiplier 0.78..1.0 at 8.0 rad/s,
  non-finite time using the midpoint factor and zero when hidden/expired so
  the fade tail is respected), and its font size now also pops at match start from
  the 84 px base up to the unchanged 105 px peak (`84 * 1.25`) via the
  pure guarded `fight_banner_font_size_eased(timer, duration)` helper,
  settling back to 84 px along a quadratic ease over 0.3 s of banner age
  (`FIGHT_BANNER_POP_S`, `FIGHT_BANNER_POP_SCALE_AMP = 0.25`;
  `FIGHT_BANNER_BASE_FONT_PX = 84`): non-finite `timer` or `duration`, or
  timer <= 0 or duration <= 0, rest at 84 px; otherwise
  `elapsed = (duration - timer).max(0.0)`,
  `t = (1.0 - elapsed / FIGHT_BANNER_POP_S).clamp(0.0, 1.0)` and
  `s = t * t` return `84 * (1.0 + 0.25 * s)` (arm-time peak 105 px with
  over-armed timers clamped at the peak; 89.25 px at 0.15 s elapsed,
  95.8125 px at 0.075 s, 85.3125 px at 0.225 s, 84 px settled at
  elapsed >= 0.3 s or timer <= 0). Equal to the legacy linear
  `fight_banner_font_size` at the endpoints, it settles faster right after
  arming, stays strictly inside the legacy curve between the endpoints,
  and has zero slope at the end of the pop window; bounded 84.0..=105.0,
  non-decreasing as timer grows toward duration, finite and deterministic,
  and its tint now also breathes in sync with that alpha pulse via
  `fight_banner_tint_at(t)`: non-finite `t` returns the base
  `FIGHT_BANNER_RGB = [1.0, 0.85, 0.3]` (trough), otherwise
  `s = 0.5 + 0.5 * sin(t * 8.0)` interpolates each channel from base to
  `FIGHT_BANNER_TINT_CREST_RGB = [1.0, 0.96, 0.62]` (crest), giving the
  midpoint `[1.0, 0.905, 0.46]` at t = 0 and a TAU/8.0 period (bounded
  base..crest), with the eased runtime wrapper
  `fight_banner_color_at_eased(timer, duration, t)` composing that RGB with
  the alpha of `fight_banner_pulse_alpha_eased(timer, duration, t)`, wired in
  `update_hud`'s fight banner block (`color.0 =
  fight_banner_color_at_eased(hud.fight_banner_timer, FIGHT_BANNER_S, t);`)
  in place of the old inline gold colour. The eased fade envelope
  `fight_banner_alpha_eased(timer, duration)` uses the same guards as legacy
  (non-finite timer or duration, or timer <= 0 or duration <= 0 -> 0.0);
  otherwise `f = min((timer / FIGHT_BANNER_FADE_S).clamp(0.0, 1.0),
  (duration / FIGHT_BANNER_FADE_S).clamp(0.0, 1.0))` with
  `FIGHT_BANNER_S = 0.9` and `FIGHT_BANNER_FADE_S = 0.35` is passed through
  cubic smoothstep `f * f * (3.0 - 2.0 * f)`: holds 1.0 while timer >= 0.35
  for normal durations, expires to 0.0 at timer 0, equals legacy 0.5 at the
  midpoint (timer 0.175), stays brighter early in the tail (timer 0.2625 ->
  0.84375 vs legacy 0.75) and dims gently late (timer 0.0875 -> 0.15625 vs
  legacy 0.25) with zero velocity at the tail start and expiry; short
  durations are capped by the smoothstepped cap (duration 0.105 s = 0.3 *
  fade window -> 0.216 at timer >= 0.105 vs legacy 0.3, and 0.06075 at timer
  0.0525), bounded 0.0..=1.0, non-decreasing in timer, finite, deterministic
  and pure. The eased pulse `fight_banner_pulse_alpha_eased(timer, duration,
  t)` takes `base = fight_banner_alpha_eased(timer, duration)`, returns 0.0
  when base <= 0.0, uses `tt = 0.0` for non-finite `t`, otherwise
  `s = 0.5 + 0.5 * sin(tt * 8.0)` and returns `base * (0.78 + 0.22 * s)`
  (`FIGHT_BANNER_PULSE_MIN = 0.78`,
  `FIGHT_BANNER_PULSE_RAD_PER_S = 8.0`); at timer 0.175 (base 0.5) the crest
  `t = PI / 16` equals 0.5, the trough `t = 3 * PI / 16` is 0.39 and
  non-finite `t` gives 0.445 (midpoint factor 0.89), bounded
  `base * 0.78..=base`, periodic with `TAU / 8.0`, zero when base is zero.
  Legacy linear `fight_banner_alpha`, `fight_banner_pulse_alpha` and
  `fight_banner_color_at` keep their bodies/signatures unchanged and are
  marked `#[allow(dead_code)]`; the tint breath, text and visibility stay
  unchanged, and its position also rises into place at arm via the
  public pure `fight_banner_slide_px_eased(timer, duration)` helper with
  `FIGHT_BANNER_SLIDE_PX = 14.0`: same guards as `fight_banner_slide_px`
  (non-finite timer/duration or non-positive duration -> 0.0); otherwise
  `elapsed = (duration - timer).max(0.0)`,
  `t = (elapsed / FIGHT_BANNER_POP_S).clamp(0.0, 1.0)`
  (`FIGHT_BANNER_POP_S = 0.3`), `rest = 1.0 - t`, returning
  `FIGHT_BANNER_SLIDE_PX * rest * rest` (quadratic ease-out). At arm
  (`timer = duration`, base `FIGHT_BANNER_S` = 0.9 s) the banner starts
  14 px below rest and settles quadratically to 0 over `FIGHT_BANNER_POP_S`
  (settled by timer 0.6): timer >= duration (arm/over-armed) -> 14 px,
  elapsed 25% / 50% / 75% of the pop window -> 7.875 / 3.5 / 0.875 px
  (legacy 10.5 / 7.0 / 3.5 px), elapsed >= pop or settled/negative -> 0 px;
  equal to the legacy linear `fight_banner_slide_px` at the endpoints,
  faster initial settle with zero slope at the pop end, strictly inside the
  legacy curve between, bounded 0..=14 px, non-increasing as elapsed grows
  (non-decreasing as timer grows toward duration), finite, deterministic and
  pure, written to the pooled node's `UiTransform.translation` y as `+slide`
  (positive Y = downward because screen Y grows downward) only when changed.
  During the final `FIGHT_BANNER_FADE_S` (0.35 s) fade tail the banner also
  drifts upward by up to `FIGHT_BANNER_EXIT_PX = 6.0` px via the public pure
  `fight_banner_exit_px_eased(timer)` helper: non-finite timer -> 0.0;
  otherwise `remaining = timer.clamp(0.0, FIGHT_BANNER_FADE_S)`,
  `f = (1.0 - remaining / FIGHT_BANNER_FADE_S).clamp(0.0, 1.0)`, cubic
  smoothstep `s = f * f * (3.0 - 2.0 * f)`, returning `6.0 * s`. It holds
  0 px while timer >= 0.35 and reaches 6 px at timer <= 0 (negative timers
  clamp there) with zero velocity at the tail start and expiry, matching
  legacy `fight_banner_exit_px` at the endpoints and midpoint (timer 0.175,
  `f = s = 0.5` -> 3.0 px), trailing it at timer 0.2625 (`f = 0.25`,
  `s = 0.15625` -> 0.9375 px) and leading it at timer 0.0875 (`f = 0.75`,
  `s = 0.84375` -> 5.0625 px); bounded 0.0..=6.0, non-increasing as timer
  grows, finite, deterministic and pure. It is composed on the same
  `UiTransform.translation` y as `slide - exit` (negative Y = upward drift
  on screen during the fade tail) so the fading banner lifts away rather
  than just dissolving in place. During that same final `FIGHT_BANNER_FADE_S`
  (0.35 s) fade tail the banner's font size also recedes by up to
  `FIGHT_BANNER_EXIT_SHRINK_FRAC = 0.10` (10%: 84 px -> 75.6 px at expiry)
  via the public pure `fight_banner_exit_shrink_scale_eased(timer)` helper:
  non-finite timer -> 1.0 (no shrink); otherwise same `remaining`/`f`/
  smoothstep `s` as the exit float, returning `1.0 - 0.10 * s`. It holds
  1.0 while timer >= 0.35 and reaches 0.90 at timer <= 0, matching legacy
  `fight_banner_exit_shrink_scale` at the endpoints and midpoint (timer
  0.175 -> 0.95), staying larger at timer 0.2625 (0.984375) and shrinking
  further at timer 0.0875 (0.915625), with zero velocity at the tail start
  and expiry; bounded 0.90..=1.0, positive, non-decreasing as timer grows,
  finite, deterministic and pure. `update_hud` multiplies it with the eased
  `fight_banner_font_size_eased(hud.fight_banner_timer, FIGHT_BANNER_S)`
  pop via `FontSize::Px(fight_banner_font_size_eased(hud.fight_banner_timer,
  FIGHT_BANNER_S) * fight_banner_exit_shrink_scale_eased(hud.fight_banner_timer))`
  and drives the slide and exit with
  `let slide = fight_banner_slide_px_eased(hud.fight_banner_timer, FIGHT_BANNER_S);`
  and `let exit = fight_banner_exit_px_eased(hud.fight_banner_timer);`, so
  the live size spans 75.6 px (expiry) .. 105 px (peak) and the 0.3 s pop
  settles at timer 0.6 before the 0.35 s fade tail starts (the 0.3 s
  slide-in rise window ends at timer 0.6 and never overlaps the 0.35 s fade
  tail). Tint breath, text and visibility are unchanged. The legacy linear
  `fight_banner_font_size`, `fight_banner_slide_px`, `fight_banner_exit_px`
  and `fight_banner_exit_shrink_scale` keep their bodies/signatures
  unchanged; `fight_banner_font_size` and the three legacy slide/exit
  helpers are marked `#[allow(dead_code)]`, and an "EQUIPPED {weapon}"
  toast confirms weapon
  switches, now appending the weapon's magazine size, total damage per
  shot, fire mode, reload time and headshot multiplier, e.g.
  `EQUIPPED  RIFLE  (30 MAG, 25 DMG, AUTO, 1.6S RELOAD, 1.8X HEAD)`
  (total damage is damage x
  pellets with pellets treated as at least 1, non-finite or non-positive
  damage and overflowing products collapse to 0, the mode is `AUTO`/`SEMI`
  via `equip_toast_mode_label`, reload seconds come from
  `equip_toast_reload_s`, which delegates to
  `crate::game::pickup_prompt_reload_s` so zero, negative, non-finite or NaN
  reloads render as `0.0S RELOAD`, headshot multiplier comes from
  `equip_toast_headshot_mult`, which delegates to
  `crate::game::pickup_prompt_headshot_mult` so the equip toast and pickup
  prompt stay in sync (non-finite -> 1.0, finite clamped `1.0..=10.0`,
  rendered `{hs:.1}X HEAD`), blank names fall back to
  the trimmed weapon id, and the name is upper-cased via
  `equip_toast_line`; the stats now match the floor-loot pickup prompt's
  mode, reload and headshot stats), while its text stays tinted with the equipped
  weapon's tracer base colour (sniper pale cyan, shotgun orange, SMG
  yellow, LMG red-orange, rifle/unknown amber) instead of a fixed warm
  gold, and now composes its smoothstep-eased fade envelope with a gentle
  breathing alpha pulse (multiplier 0.78..1.0, non-finite time using the
  midpoint factor and zero when hidden/expired so the fade tail is
  respected), whose breathing pulse rate scales per weapon via
  `equip_toast_pulse_rate_scale(weapon_id)` (sniper 0.8, shotgun 0.85,
  lmg 0.9, smg 1.3, rifle/unknown/empty 1.0) and
  `equip_toast_pulse_rate_for(weapon_id)` = `EQUIP_TOAST_PULSE_RAD_PER_S *
  scale` (base 6.0 rad/s; sniper 4.8, shotgun 5.1, lmg 5.4, smg 7.8 rad/s;
  bounds 4.8..=7.8). The eased fade envelope
  `equip_toast_alpha_eased(timer, duration)` matches legacy guards
  (non-finite timer or duration, or timer <= 0 or duration <= 0 -> 0.0) and
  otherwise applies cubic smoothstep to
  `f = min((timer / EQUIP_TOAST_FADE_S).clamp(0.0, 1.0),
  (duration / EQUIP_TOAST_FADE_S).clamp(0.0, 1.0))` with
  `EQUIP_TOAST_S = 1.8`, `EQUIP_TOAST_FADE_S = 0.5` and
  `EQUIP_TOAST_PULSE_MIN = 0.78`: holds 1.0 while timer >= 0.5 for normal
  durations, expires to 0.0 at timer 0, equals legacy 0.5 at the midpoint
  (timer 0.25), stays brighter early in the tail (timer 0.375 -> 0.84375 vs
  legacy 0.75) and dims gently late (timer 0.125 -> 0.15625 vs legacy 0.25),
  with zero velocity at the tail start and expiry; short durations are capped
  by the smoothstepped cap (duration 0.15 s = 0.3 * fade window -> 0.216 at
  timer >= 0.15 vs legacy 0.3, and 0.06075 at timer 0.075), bounded
  0.0..=1.0, non-decreasing in timer, finite, deterministic and pure. The
  eased pulse `equip_toast_pulse_alpha_eased(timer, duration, t)` takes
  `base = equip_toast_alpha_eased(timer, duration)`, returns 0.0 when base
  <= 0.0, uses `tt = 0.0` for non-finite `t` and otherwise
  `s = 0.5 + 0.5 * sin(tt * 6.0)` returning `base * (0.78 + 0.22 * s)`; at
  timer 0.25 (base 0.5) the crest `t = PI / 12` equals 0.5, the trough
  `t = 3 * PI / 12` is 0.39 and non-finite `t` gives 0.445 (midpoint factor
  0.89), bounded `base * 0.78..=base`, periodic with `TAU / 6.0` and zero
  when base is zero. `equip_toast_pulse_alpha_for_eased(timer, duration, t,
  weapon_id)` delegates bit-exactly to `equip_toast_pulse_alpha_eased` when
  `equip_toast_pulse_rate_scale(weapon_id) == 1.0` (rifle/unknown/empty)
  and otherwise uses the same eased base with phase rate
  `equip_toast_pulse_rate_for(weapon_id)` and the same breathing factor;
  wired in `update_hud`'s equip-toast row with `&local.weapon.id` as
  `equip_toast_color_at(&local.weapon.id,
  equip_toast_pulse_alpha_for_eased(hud.equip_toast_timer, EQUIP_TOAST_S,
  t, &local.weapon.id), t)`. Legacy linear `equip_toast_alpha`,
  `equip_toast_pulse_alpha` and `equip_toast_pulse_alpha_for` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]`; the
  base constants, font pop, stats line and visibility stay unchanged, and
  the toast tint now
  breathes in sync with the weapon's own pulse rate: `EQUIP_TOAST_TINT_CREST_PULL
  = 0.35` and pure `equip_toast_tint_at(weapon_id, t)` start from the
  weapon's tracer base tint and pull each channel toward white
  `[1.0, 1.0, 1.0]` by `0.35 * s` where
  `s = 0.5 + 0.5 * sin(t * equip_toast_pulse_rate_for(weapon_id))` (trough =
  base weapon tint unchanged, crest = 35% lighter toward white; non-finite
  time returns the base tint exactly; every channel bounded base..=1, finite
  and deterministic), while pure `equip_toast_color_at(weapon_id, alpha, t)`
  (still runtime-used) composes that tint with the same guarded alpha as
  unchanged `equip_toast_color(weapon_id, alpha)` (non-finite/negative ->
  0.0, finite clamped 0..=1); wired in `update_hud`'s equip-toast row in
  place of `equip_toast_color(...)` (the existing pulse/rate/font-size
  helpers stay unchanged), and its font size
  now also pops at arm time from the 20 px
  base up to 24 px (`20 * 1.2`) over 0.25 s of toast age
  (`EQUIP_TOAST_POP_S`) on a quadratic ease via the pure guarded helpers
  `equip_toast_font_size_eased(timer, duration)` and
  `equip_toast_font_size_for_eased(timer, duration, weapon_id)`: non-finite
  or non-positive `timer` or `duration` returns the 20 px base
  (`EQUIP_TOAST_BASE_FONT_PX = 20.0`), otherwise
  `elapsed = (duration - timer).max(0.0)`,
  `t = (1.0 - elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0)`, `s = t * t`,
  base size `20 * (1.0 + 0.2 * s)` (`EQUIP_TOAST_POP_SCALE_AMP = 0.2`) and
  per-weapon size `20 * (1.0 + 0.2 * scale * s)` with pure
  `equip_toast_pop_weapon_scale(weapon_id)` (sniper 1.25, shotgun 1.15,
  lmg 1.1, smg 0.85, rifle/unknown/empty 1.0; finite, positive, bounded
  [0.8, 1.3]); the per-weapon helper delegates exactly to the base eased
  helper when the scale is 1.0 (rifle/unknown/empty). Arm-time peaks are
  unchanged (over-armed timers with timer > duration clamp elapsed to 0):
  rifle 24.0 px, sniper 25.0 px, shotgun 24.6 px, lmg 24.4 px and
  smg 23.4 px; half elapsed (0.125 s, `t = 0.5`, `s = 0.25`) gives base
  21.0 px, sniper 21.25 px, shotgun 21.15 px, lmg 21.1 px, smg 20.85 px;
  quarter elapsed (0.0625 s, `t = 0.75`, `s = 0.5625`) gives base/rifle
  22.25 px; three-quarter elapsed (0.1875 s, `t = 0.25`, `s = 0.0625`)
  gives base/rifle 20.25 px; settled (`elapsed >= 0.25` or `timer <= 0`)
  rests at 20 px. Equal to the legacy linear curves at both endpoints,
  settles faster right after arming, has zero slope at the end of the pop
  window, stays strictly inside legacy between the endpoints, bounded
  `20.0..=peak`, non-decreasing as `timer` grows toward `duration`,
  finite, deterministic and pure. Wired in `update_hud`'s equip toast row
  as `FontSize::Px(equip_toast_font_size_for_eased(
  hud.equip_toast_timer, EQUIP_TOAST_S, &local.weapon.id) *
  equip_toast_exit_shrink_scale_eased(hud.equip_toast_timer))`; the legacy
  linear `equip_toast_font_size` and `equip_toast_font_size_for` keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]`, while
  its breathing alpha pulse, fade envelope, weapon-tinted colour, stats
  text and visibility stay unchanged, and the
  toast also slides up
  into place on arm via pure `equip_toast_slide_px_eased(timer, duration)`,
  a quadratic ease-out with `EQUIP_TOAST_SLIDE_PX = 12.0`: same guards as
  the legacy linear `equip_toast_slide_px` (non-finite timer/duration or
  non-positive duration returns 0), otherwise
  `elapsed = (duration - timer).max(0.0)`,
  `t = (elapsed / EQUIP_TOAST_POP_S).clamp(0.0, 1.0)`, `rest = 1.0 - t`,
  returning `12.0 * rest * rest`; at arm (`timer = duration`, base 1.8 s)
  and over-armed timers it starts 12 px below rest and eases out to 0 over
  `EQUIP_TOAST_POP_S` (0.25 s; settled by timer 1.55; elapsed >= 0.25 or
  settled/expired/negative timers -> 0), written to the pooled node's
  `UiTransform.translation` y as `+slide` (positive Y = downward, screen Y
  grows downward) only when changed; elapsed 25 / 50 / 75% of the pop
  window gives 6.75 / 3.0 / 0.75 px (legacy linear 9.0 / 6.0 / 3.0 px),
  equal to legacy at both endpoints, faster initial settle with zero slope
  at the end of the pop window and strictly smaller than legacy inside,
  bounded 0.0..=12.0 px, non-increasing as elapsed grows (non-decreasing as
  timer grows toward arm), finite and deterministic; `spawn_hud`'s equip
  toast insert adds `UiTransform::IDENTITY` and `update_hud`'s
  `With<EquipToastText>` query (`p6`) gains `&mut UiTransform`, with its
  hidden branch, timer arming and all other writes untouched (alpha pulse,
  fade, tint breath, per-weapon pulse rate and per-weapon font pop
  unchanged); during the final `EQUIP_TOAST_FADE_S` (0.5 s) fade tail the
  toast also drifts upward by up to `EQUIP_TOAST_EXIT_PX = 6.0` px via the
  pure guarded `equip_toast_exit_px_eased(timer)` helper (non-finite timer
  -> 0.0; otherwise `remaining = timer.clamp(0.0, 0.5)`,
  `f = (1.0 - remaining / 0.5).clamp(0.0, 1.0)`, cubic smoothstep
  `s = f * f * (3.0 - 2.0 * f)`, returning `6.0 * s`; 0 while timer >= 0.5,
  easing to 6 px as timer falls to 0 and clamping at 6 px for negative
  timers; equal to the legacy linear `equip_toast_exit_px` at the hold and
  expiry endpoints and at the midpoint timer 0.25 -> 3.0 px, trailing legacy
  at timer 0.375 -> 0.9375 px (legacy 1.5 px) and leading it at timer 0.125
  -> 5.0625 px (legacy 4.5 px), with zero velocity at the start and expiry
  of the tail; bounded 0.0..=6.0, non-increasing as timer grows, finite and
  deterministic),
  subtracted from the slide offset as `slide - exit` on
  `UiTransform.translation` y (negative Y = upward on screen) so fading
  labels lift away rather than just dissolving in place, while the 0.25 s
  slide-in window (settled by timer 1.55) never overlaps the 0.5 s fade
  tail and the alpha pulse, tint breath, font pop, text and visibility
  stay unchanged, and during the final `EQUIP_TOAST_FADE_S` (0.5 s) fade
  tail the equip toast font size also recedes by up to
  `EQUIP_TOAST_EXIT_SHRINK_FRAC = 0.10` (10%, 20 px -> 18 px at expiry) via
  the pure guarded `equip_toast_exit_shrink_scale_eased(timer)` helper
  (non-finite timer -> 1.0; same `remaining`, `f` and cubic smoothstep `s`
  as the exit float, returning `1.0 - 0.10 * s`; 1.0 while timer >= 0.5,
  easing to 0.90 as timer falls to 0 and clamping at 0.90 for negative
  timers; equal to the legacy linear `equip_toast_exit_shrink_scale` at the
  hold and expiry endpoints and at the midpoint timer 0.25 -> 0.95, receding
  less at timer 0.375 -> 0.984375 (legacy 0.975) and more at timer 0.125 ->
  0.915625 (legacy 0.925); bounded 0.90..=1.0, positive, non-decreasing as
  timer grows, finite and deterministic), multiplied with
  the per-weapon eased `equip_toast_font_size_for_eased` pop in `update_hud`
  as `equip_toast_font_size_for_eased(...) *
  equip_toast_exit_shrink_scale_eased(hud.equip_toast_timer)` (the runtime
  `slide` and `exit` locals also call `equip_toast_slide_px_eased` and
  `equip_toast_exit_px_eased`, composed as `slide - exit` unchanged) so the
  live size spans 18.0 px .. 25.0 px (the pop settles at timer 1.55 before
  the 0.5 s fade tail starts) while alpha pulse, tint breath, text,
  visibility, colour and the `slide - exit` composition stay unchanged;
  the legacy linear `equip_toast_slide_px`, `equip_toast_exit_px` and
  `equip_toast_exit_shrink_scale` keep their bodies/signatures unchanged and
  are marked `#[allow(dead_code)]`;
  the live-match status line appends a
  camera-relative safe-zone
  bearing and distance-to-safety hint (e.g. " | ZONE AHEAD-R 34m" outside,
  " | ZONE IN" when inside, " | ZONE ?" on invalid data), the compass strip
  shows a `Z` marker toward the safe-zone centre when you are outside the
  zone and the centre lies within +/-60 degrees of your heading (replacing
  the nearest 15-degree tick; plain strip inside the zone or out of view),
  the compass strip's colour now syncs with the zone state via
  `compass_color(outside, live)`: resting white `COMPASS_COLOR`
  (`Color::WHITE`, matching spawn) inside the zone or outside a live match,
  switching to the status line's red-orange outside-zone warning
  `status_color(true)` while the local player is outside the zone in a live
  match, and while outside in a live match that warning colour now breathes
  via pure `compass_warn_pulse_color(t)`: each sRGB channel is lerped from
  `status_color(true)` (red-orange 1.0, 0.35, 0.25) trough to
  `COMPASS_WARN_PULSE_COLOR` (1.0, 0.55, 0.38) warm crest with
  `s = 0.5 + 0.5 * sin(t * COMPASS_WARN_PULSE_RAD_PER_S)` at
  `COMPASS_WARN_PULSE_RAD_PER_S = 6.0` rad/s (~1.05 s cycle; non-finite `t`
  returns the exact base warning colour; always opaque, channels bounded
  between base and crest, periodic TAU/6, deterministic). Pure
  `compass_color_at(outside, live, t)` returns that pulse while
  `outside && live` and otherwise delegates to the unchanged
  `compass_color(outside, live)` so resting/inside strips stay exactly white.
  The compass row branch in `update_hud` writes `compass_color_at_eased`
  per frame (since #1182; legacy raw `compass_color_at` unchanged for
  compatibility and tests) while the cached strip text (including the `Z`
  marker) stays
  unchanged (`compass_line` / `compass_line_with_zone`, status-line and
  timer-warning helpers and 16 px layout unchanged), and the status line
  below the compass also breathes its outside-zone warning in sync with
  the compass: pure guarded `status_color_live_at(outside, live,
  zone_remain, t)` returns `compass_warn_pulse_color(t)` while `outside &&
  live` (pulsing between the red-orange trough `status_color(true)` and the
  warm crest `COMPASS_WARN_PULSE_COLOR` at `COMPASS_WARN_PULSE_RAD_PER_S =
  6.0` rad/s, ~1.05 s cycle; non-finite `t` -> exact base red-orange, always
  opaque, channels bounded between base and crest, periodic `TAU / 6`,
  deterministic, in lockstep with the compass strip warning) and every other
  combination delegates to the unchanged `status_color_at` (preserving the
  low-zone-timer warning pulse, pale-blue inside colour and flat non-live
  outside red exactly). Since #1182 the runtime uses the cubic-smoothstep
  eased `compass_warn_pulse_color_eased(t)`, `compass_color_at_eased` and
  `status_color_live_at_eased` helpers (see the #1182 entry above); the
  status-row update in `update_hud` calls
  `status_color_live_at_eased(outside_zone, local.lobby_state == 2,
  zone_remain, t)`; `status_color`, `status_color_at`, `compass_color`,
  `compass_color_at` and `compass_warn_pulse_color` are unchanged for
  compatibility and tests,
  the status line
  turns red-orange with " | OUTSIDE ZONE" when
  you are past the zone radius, in the last 10 seconds before the next
  zone shrink while live and inside the zone the status line pulses
  amber/orange (the red-orange outside-zone warning takes precedence, and
  non-live states stay pale blue), and the debug overlay (F1) adds a live
  graphics line (preset, AA mode, CAS on/off, render scale, fog mode) plus
  an audio state line `audio mute on/off gizmos on/off` reflecting the F7
  master mute and F8 audio-debug gizmo state whenever the audio resources
  are present (a missing flag defaults off, and the line is omitted when
  neither resource exists).
- Rendering: greedy meshing per 32³ chunk with baked per-vertex ambient
  occlusion, one shared material, distance culling. Quality presets
  (Low/Medium/High) pick render scale, shadow size/distance, view
  distance, texture cap and voice limits; integrated GPUs start on Low.
  Anti-aliasing offers SMAA, TAA, FXAA, an FSR1 EASU spatial upscaler
  (AMD MIT port, gated mode) and contrast-adaptive sharpening,
  switchable live with F3/F4. Only one temporal mode runs at a time.
  Render scale is a real internal resolution override upscaled by the
  active resolve. CAS strength follows render scale through the pure
  guarded `cas_strength_for_render_scale_eased(render_scale)` helper (cubic
  smoothstep of the normalized legacy linear strength): non-finite
  `render_scale` -> exactly 0.0 (safe no-sharpening fallback instead of
  NaN), else `s = render_scale.clamp(0.5, 1.0)`, `raw = ((1.0 - s) *
  2.4).clamp(0.0, 0.85)`, `w = (raw / 0.85).clamp(0.0, 1.0)` and returns
  `0.85 * w * w * (3.0 - 2.0 * w)` (same 0.85 cap as legacy). Native
  resolution and above (>= 1.0) -> 0.0 exactly with zero slope so
  sharpening stays off and grows softly just below 1.0; saturation at
  `render_scale <= 1 - 0.85 / 2.4 = 0.6458333` -> 0.85 within 1e-5. Exact
  normalized weights: midpoint `w = 0.5` at scale `1.0 - 0.425 / 2.4 =
  0.8229167` -> 0.425 equal to legacy; quarter `w = 0.25` at `1.0 - 0.2125
  / 2.4 = 0.9114583` -> `0.85 * 0.15625 = 0.1328125` vs legacy linear
  0.2125; three-quarter `w = 0.75` at `1.0 - 0.6375 / 2.4 = 0.734375` ->
  `0.85 * 0.84375 = 0.7171875` vs legacy 0.6375. Canonical scales: 0.70 ->
  ~0.7964 vs legacy 0.72 (stronger compensation at aggressive downscale),
  0.85 -> ~0.3283 vs legacy 0.36 (slightly gentler moderate sharpening),
  0.95 -> ~0.046 vs legacy 0.12 (near-native zero-slope suppression), 0.99
  -> > 0.0 and <= 0.01, 1.0 -> 0.0 and 0.5 -> 0.85 matching legacy. Bounded
  0.0..=0.85, continuous, non-increasing in `render_scale`, finite,
  deterministic and pure. Runtime wiring: the F4 toggle info log formats
  `cas_strength_for_render_scale_eased(settings.render_scale)` in `"CAS
  sharpening -> {} (strength {:.2} at render_scale {:.2})"` and
  `apply_quality_to_cameras` uses `let cas_strength =
  cas_strength_for_render_scale_eased(settings.render_scale);` with the
  unchanged `let cas_effective = settings.cas_enabled && cas_strength >
  0.0;` and downstream CAS application. Still F4 opt-in default off, so
  Low's default frame cost is unchanged; the legacy linear
  `cas_strength_for_render_scale` keeps its body/signature unchanged (0.70
  -> 0.72, 0.85 -> 0.36, 1.00 -> 0.0) and is marked
  `#[allow(dead_code)]`. Module docs and both helper docs updated; tests
  `cas_strength_eased_settles_smoothly` and
  `cas_strength_eased_matches_legacy_and_smoothsteps_near_native` added
  (existing `cas_strength_tied_to_render_scale` passes unchanged; 1024
  tests at merge: 1022 baseline + 2). The viewmodel gun renders on its own camera/FOV with
  per-weapon color finishes (rifle/shotgun/sniper/smg/lmg body, barrel
  and grip materials recolored in place on switch, and the shared tracer,
  muzzle flash materials and muzzle light tinted per weapon, with tracer
  thickness scaled per weapon: sniper 1.5x, LMG 1.2x, rifle 1.0x,
  shotgun 0.85x, SMG 0.75x, tracer lifetime also scaled per weapon
  (base 0.12 s; sniper 1.4x longest lingering, LMG 1.15x, shotgun 0.9x,
  SMG 0.8x snappiest, rifle/unknown 1.0x baseline), clamped 0.5..1.5 with a
  non-finite fallback of 1.0 while tint, thickness and taper curve stay
  unchanged and remote/demo shots use the shooter's weapon lifetime too,
  and each live tracer's thickness is also modulated by the eased
  `tracer_spark_scale_eased(t01)` on top of that unchanged taper curve:
  non-finite `t01` returns 1.0, else `t = t01.clamp(0.0, 1.0)`, `rest = 1.0
  - (t / TRACER_HEAD_POP_FRAC).clamp(0.0, 1.0)`, `head = TRACER_HEAD_POP_AMP
  * rest * rest` (`TRACER_HEAD_POP_AMP = 0.35`, `TRACER_HEAD_POP_FRAC =
  0.18`) and the same two-cycle spark shimmer (`shimmer = TRACER_SPARK_AMP *
  sin(t * TRACER_SPARK_CYCLES * TAU)`, `TRACER_SPARK_AMP = 0.10`,
  `TRACER_SPARK_CYCLES = 2.0`), returning `1.0 + head + shimmer`. The brief
  spawn head pop is unchanged at 1.35x at `t = 0.0` (shimmer 0) and fades to
  zero by 18% of life, but settles quadratically: a faster initial drop
  right after spawn and zero slope as the head-pop window ends (and the
  factor ends exactly at 1.0 at the end of life, `t01 = 1.0`). Equal to the
  legacy linear helper at `t = 0.0`, at and beyond `t = 0.18`, and for
  clamped out-of-range input, and strictly below it inside the head window
  (interior head residual 0.196875 vs legacy 0.2625 at 4.5% of life, 0.0875
  vs 0.175 at 9%, 0.021875 vs 0.0875 at 13.5%), with the shimmer identical
  everywhere; bounded 0.90..=1.45x (`1.0 - TRACER_SPARK_AMP ..= 1.0 +
  TRACER_HEAD_POP_AMP + TRACER_SPARK_AMP`), finite, deterministic and pure.
  Wired in `update_tracers` as `thick = TRACER_BASE_WIDTH_M *
  tr.width_scale * (1.0 - t01).powf(1.5).max(0.12) *
  tracer_spark_scale_eased(t01)`, while the legacy linear
  `tracer_spark_scale` keeps its body/signature unchanged and is marked
  `#[allow(dead_code)]`, and the taper base, tail recede,
  visibility/materials and the existing `tracer_tint`,
  `tracer_width_scale`, `tracer_life_scale`, `tracer_life_s` and
  `TRACER_BASE_WIDTH_M` stay unchanged, and the shared additive tracer
  material's tint is also refreshed every frame in `update_viewmodel` via
  the pure guarded `tracer_shimmered_tint(weapon_id, t)` helper, which
  scales each `base` and `emissive` rgb channel of the unchanged
  `tracer_tint(weapon_id)` by `tracer_shimmer(t)` (`1.0 +
  TRACER_SHIMMER_AMP * sin(t * TRACER_SHIMMER_RAD_PER_S)`,
  `TRACER_SHIMMER_AMP = 0.12`, `TRACER_SHIMMER_RAD_PER_S = 29.0`, bounded
  0.88x..=1.12x, non-finite time -> 1.0, ~0.22 s cycle), so flying streaks
  glimmer like hot energy (sRGB values may reach slightly above 1.0 at the
  crest) while static `tracer_tint`/`tint_tracer`/`apply_weapon_finish`
  behavior and the existing taper/width/life/spark helpers stay unchanged,
  muzzle flash quad size scaled per weapon:
  sniper 1.45x, shotgun 1.3x, LMG 1.15x, rifle 1.0x default, SMG 0.75x,
  and muzzle PointLight peak intensity scaled per weapon from a 4000 base:
  sniper 1.4x, shotgun 1.25x, LMG 1.1x, rifle 1.0x default, SMG 0.75x,
  now decaying on the eased quadratic curve `muzzle_light_intensity_eased(
  weapon_id, timer)` (right after legacy `muzzle_light_intensity`):
  non-finite or non-positive timers return 0.0; otherwise `t = (timer /
  muzzle_flash_life_s(weapon_id)).clamp(0.0, 1.0)` and it returns
  `MUZZLE_LIGHT_BASE_INTENSITY * muzzle_light_scale(weapon_id) * t * t`
  (quadratic ease: full guarded peak at the shot for timer >= window,
  falls faster right after the shot than the legacy linear ramp, eases to
  0 with zero slope as the timer reaches 0, bounded 0.0..=peak,
  non-decreasing in timer, finite, deterministic and pure), over the
  per-weapon flash window: base
  `MUZZLE_FLASH_LIFE_S = 0.08` s scaled by `muzzle_flash_life_scale`
  (sniper 1.25, LMG 1.15, shotgun 1.1, SMG 0.85, rifle/unknown 1.0) via
  `muzzle_flash_life_s` (sniper 0.10 s, LMG 0.092 s, shotgun 0.088 s,
  rifle 0.08 s, SMG 0.068 s); the fire site arms
  `local.muzzle_timer = muzzle_flash_life_s(&local.weapon.id)` and both the
  muzzle PointLight (`muzzle_light_intensity_eased`) and the viewmodel flash
  quad (`update_muzzle` / `muzzle_flash_size_eased`) normalize by that window, so
  the full-window peak intensity and quad base size per weapon are unchanged
  (sniper 5600, shotgun 5000, LMG 4400, rifle 4000, SMG 3000; at half timer
  the `t^2` factor is 0.25 -> sniper 1400, shotgun 1250, LMG 1100, rifle
  1000, SMG 750; quarter window factor 0.0625, three-quarter 0.5625, small
  tail at 5% life factor 0.0025), matching the legacy linear
  `muzzle_light_intensity` only at the endpoints (timer <= 0 -> 0, timer >=
  window -> peak) and staying strictly between 0 and the legacy linear value
  inside; the legacy helper keeps its body/signature unchanged and is marked
  `#[allow(dead_code)]` for compatibility/tests, and the flash eases to zero
  over its own window, with the live muzzle PointLight
  intensity also modulated by a deterministic flicker: pure
  `muzzle_light_flicker(t)` returns `0.82 + 0.18 * (0.5 + 0.5 * sin(t *
  110.0))` (amplitude constants `MUZZLE_LIGHT_FLICKER_MIN = 0.82` and
  `MUZZLE_LIGHT_FLICKER_RAD_PER_S = 110.0` rad/s, about 1.4 cycles across
  the rifle's 0.08 s flash; non-finite time returns 1.0; bounded
  0.82..=1.0; period TAU/110, finite and deterministic), multiplied into
  `muzzle_light_intensity_eased(&local.weapon.id, local.muzzle_timer)` in
  `update_viewmodel` so the flash sparkles between 82% and 100% of its
  eased quadratic decay and never exceeds the per-weapon peak, while the
  static `muzzle_light_flicker` and `muzzle_light_flicker_warm_color`
  helpers stay unchanged. The live flicker intensity and warm tint now share
  a per-weapon flicker tempo via pure `muzzle_light_flicker_rate_scale(
  weapon_id)` (sniper 0.8 -> 88 rad/s, shotgun 0.85 -> 93.5, lmg 0.9 -> 99,
  smg 1.3 -> 143, rifle/unknown/empty 1.0 -> 110 rad/s; finite positive
  bounded 0.75..=1.35), used by `muzzle_light_flicker_for(weapon_id, t)`
  (non-finite `t` -> 1.0; otherwise `0.82 + 0.18 * (0.5 + 0.5 * sin(t * 110
  * scale))`; bounded 0.82..=1.0; per-weapon period TAU/(110*scale); rifle
  and unknown/empty ids reproduce `muzzle_light_flicker(t)` exactly) and
  `muzzle_light_flicker_warm_color_for(weapon_id, t)` (non-finite `t` ->
  exact `muzzle_light_color(weapon_id)`; otherwise the same 0.22 sRGB pull
  toward `MUZZLE_LIGHT_FLICKER_WARM_RGB = [1.0, 0.93, 0.78]` driven by the
  per-weapon flicker factor, alpha 1.0; rifle/unknown/empty ids delegate to
  `muzzle_light_flicker_warm_color` exactly), wired in `update_viewmodel`
  as `pl.intensity = muzzle_light_intensity_eased(&local.weapon.id,
  local.muzzle_timer) * muzzle_light_flicker_for(&local.weapon.id,
  time.elapsed_secs())` and `let want =
  muzzle_light_flicker_warm_color_for(&local.weapon.id,
  time.elapsed_secs()); if pl.color != want { pl.color = want; }`, so heavy
  guns flicker a touch lazier and the SMG quicker while intensity flicker
  and warm tint stay in sync; the muzzle
  PointLight range also scales per weapon from an 8.0 m base constant:
  sniper 10.0 m, shotgun 9.0 m, LMG 8.8 m, rifle 8.0 m default, SMG 6.5 m;
  the quad's base flash decays on the eased quadratic curve
  `muzzle_flash_size_eased(t01, weapon_id)` (right after legacy linear
  `muzzle_flash_size`): non-finite `t01` returns 0.0; otherwise
  `t = t01.clamp(0.0, 1.0)` and it returns
  `(MUZZLE_FLASH_BASE_SCALE + MUZZLE_FLASH_GROW_SCALE * t^2) *
  muzzle_flash_scale(weapon_id)` (`MUZZLE_FLASH_BASE_SCALE = 0.13`,
  `MUZZLE_FLASH_GROW_SCALE = 0.09`; per-weapon scale sniper 1.45, shotgun
  1.3, lmg 1.15, smg 0.75, rifle/unknown 1.0). Shot-time peak at `t = 1`
  (0.22 * scale) and expiry floor at `t = 0` (0.13 * scale) are unchanged:
  rifle 0.22 / 0.13, sniper 0.319 / 0.1885, shotgun 0.286 / 0.169, lmg
  0.253 / 0.1495, smg 0.165 / 0.0975; rifle interior values are 0.1525 at
  `t = 0.5`, 0.135625 at `t = 0.25` and 0.180625 at `t = 0.75`. The eased
  curve has a faster initial shrink right after the shot, zero slope at
  expiry, equals the legacy linear helper at both endpoints and sits
  strictly inside it between, is bounded `0.13 * scale..=0.22 * scale`,
  non-decreasing in `t`, non-finite -> 0.0, finite and deterministic/pure.
  The flash quads' size is also multiplied by a
  fast temporal flicker `muzzle_flash_flicker(t)` with
  `MUZZLE_FLASH_FLICKER_AMP = 0.08` and
  `MUZZLE_FLASH_FLICKER_RAD_PER_S = 47.0` (`1.0 + 0.08 * sin(t * 47.0)`,
  bounded 0.92x..=1.08x, positive, non-finite time -> 1.0, period
  TAU/47.0 ~ 0.134 s, finite and deterministic), wired in `update_muzzle`
  as `let s = muzzle_flash_size_eased(t, &local.weapon.id) * flicker * if
  lit { 1.0 } else { 0.0 };` with the
  elapsed time passed from `update_vfx` as the new final `now` parameter
  and the lit gating unchanged, so each shot's flash crackles and shimmers
  while it decays; the legacy linear `muzzle_flash_size` keeps its
  body/signature unchanged and is marked `#[allow(dead_code)]` as a
  compatibility/test curve, and the existing per-weapon flash colours,
  scale, size/life, lifetimes, emitters and quad
  translation/rotation stay unchanged), a reload
  dip/roll animation whose dip and roll amplitude scale per weapon
  (sniper 1.25x deepest, LMG 1.15x, shotgun 1.1x, SMG 0.85x shallowest,
  rifle/unknown 1.0x baseline, with both values exactly 0.0 at rest so the
  resting pose and rotation stay unchanged), a weapon switch raise animation
  whose dip, pull-back and roll amplitude also scale per equipped weapon
  (sniper 1.2x deepest swing, LMG 1.15x, shotgun 1.1x, SMG 0.85x shallowest,
  rifle/unknown 1.0x baseline, with the switch weight exactly 0.0 at rest so
  the resting pose and rotation stay unchanged) and whose raise duration also
  scales per equipped weapon (sniper 1.15x slowest / 0.253 s, LMG 1.1x,
  shotgun 1.05x, SMG 0.85x snappiest / 0.187 s, rifle/unknown 1.0x / 0.22 s
  baseline), while the switch amplitude scale, dip/roll constants and curve
  stay unchanged,
  a camera look sway (the look-sway easing rate now scales per weapon via
  `viewmodel_sway_response_scale(weapon_id)` (sniper 0.85, shotgun 0.9, lmg
  0.95, smg 1.25, rifle/unknown/empty 1.0; bounded [0.8, 1.3]) through
  `sway_step_for(current, target, dt, weapon_id)`, which scales only positive
  finite `dt` and delegates to unchanged `sway_step` (all guards and the
  exact-target landing preserved; easing rate
  `SWAY_RESPONSE_PER_S * scale` = 12.0/s * scale, so heavy weapons' look sway
  follows and settles a little slower while the SMG snaps quicker, and
  rifle/unknown/empty ids reproduce `sway_step` exactly), wired into
  `update_viewmodel` for both sway components (`sway_x`, `sway_y`) as
  `sway_step_for(viewmodel.sway_x, tx, dt, &local.weapon.id)` and
  `sway_step_for(viewmodel.sway_y, ty, dt, &local.weapon.id)`, with sway
  gain/clamp/amplitude (`SWAY_GAIN_M_PER_RAD = 0.25` m per rad,
  `SWAY_MAX_M = 0.035` m, `viewmodel_sway_offsets`) and `viewmodel_lag_scale`
  unchanged, and the runtime sway target now the pure guarded signed cubic
  smoothstep helper `sway_target_eased(dyaw, dpitch)` instead of the legacy
  linear `sway_target`: non-finite on either axis returns exactly
  `(0.0, 0.0)`, otherwise per axis `yaw_r = (dyaw * SWAY_GAIN_M_PER_RAD /
  SWAY_MAX_M).clamp(-1.0, 1.0)`, `right_m = yaw_r * yaw_r.abs() * (3.0 -
  2.0 * yaw_r.abs()) * SWAY_MAX_M`, `pitch_r = (-dpitch * SWAY_GAIN_M_PER_RAD
  / SWAY_MAX_M).clamp(-1.0, 1.0)`, `up_m = pitch_r * pitch_r.abs() * (3.0 -
  2.0 * pitch_r.abs()) * SWAY_MAX_M` (odd-symmetric per axis, sign preserved,
  exactly 0.0 at zero delta, no `signum`). Full deflection is reached at
  `|delta| = SWAY_MAX_M / SWAY_GAIN_M_PER_RAD = 0.14` rad: yaw `(0.0, 0.0)`
  -> `(0.0, 0.0)`; quarter `0.035` rad -> right `0.00546875` vs legacy
  `0.00875`; half `0.07` rad -> `0.0175` matching legacy; three-quarter
  `0.105` rad -> `0.02953125` vs legacy `0.02625`; full `0.14` rad and beyond
  (e.g. `0.7` rad) -> `0.035` matching the legacy clamp; negative yaw
  mirrors with negative right. The pitch axis is negated (mouse up / positive
  `dpitch` -> negative up): `(0.0, 0.035)` -> `-0.00546875`, `(0.0, 0.07)` ->
  `-0.0175`, `(0.0, 0.105)` -> `-0.02953125`, `(0.0, 0.14)` and larger
  deltas -> `-0.035`, negative pitch -> positive up; non-finite pairs `(NAN, 0.05)`,
  `(0.05, NAN)`, `(NAN, NAN)`, `(INFINITY, 0.0)`, `(0.0, NEG_INFINITY)`,
  `(NEG_INFINITY, 0.0)` -> `(0.0, 0.0)` exactly. Zero slope at rest (at
  `0.01 * 0.14` rad `|right| <= 1e-3 * 0.035`) and at the clamp (`0.99 * 0.14`
  rad gives `right` between `0.999 * 0.035` and `0.035 + 1e-6`), bounded per
  component `-0.035..=0.035`, right_m non-decreasing in dyaw, up_m
  non-increasing in dpitch, finite, deterministic and pure. Runtime
  `update_viewmodel` wires `let (tx, ty) = sway_target_eased(dyaw, dpitch);`
  feeding unchanged `sway_step_for(viewmodel.sway_x, tx, dt,
  &local.weapon.id)` / `sway_step_for(viewmodel.sway_y, ty, dt,
  &local.weapon.id)`, with first-frame baseline (`sway_init`), stored state
  and per-weapon `viewmodel_sway_offsets` amplitude scaling unchanged; the
  legacy linear `sway_target` keeps its body/signature unchanged and is
  marked `#[allow(dead_code)]`, with the `update_viewmodel` comment, module
  docs and constant/state docs updated and tests
  `sway_target_eased_settles_smoothly` and
  `sway_target_eased_matches_legacy_and_smoothsteps_interior` added (1022
  tests at merge)) and a subtle
  idle breathing sway, a strafe inertia lag (the weapon
  trails up to 12 mm opposite lateral motion in camera space, eased at
  10/s, exactly zero at rest and when dead; the easing rate now scales per
  weapon via `viewmodel_strafe_lag_response_scale(weapon_id)` (sniper 0.85,
  shotgun 0.9, lmg 0.95, smg 1.25, rifle/unknown/empty 1.0; bounded
  [0.8, 1.3]) through `viewmodel_strafe_lag_step_for(current, target, dt,
  weapon_id)`, which scales only positive finite `dt` and delegates to
  unchanged `viewmodel_strafe_lag_step` (all guards, the
  `-VIEWMODEL_STRAFE_LAG_MAX_M..=VIEWMODEL_STRAFE_LAG_MAX_M` clamp and the
  1e-6 target-zero snap preserved; easing rate
  `VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S * scale` = 10.0/s * scale, so heavy
  weapons trail into and out of the strafe lag a little slower while the
  SMG snaps quicker, and rifle/unknown/empty ids reproduce
  `viewmodel_strafe_lag_step` exactly), with the lag target now the
  signed cubic smoothstep pure helper
  `viewmodel_strafe_lag_target_eased(lateral_speed)` instead of the legacy
  linear `viewmodel_strafe_lag_target`: non-finite speeds return 0.0,
  otherwise `u = (lateral_speed / STRAFE_REF_SPEED_MPS).clamp(-1.0, 1.0)`,
  `a = |u|`, smoothstep magnitude `m = a * a * (3.0 - 2.0 * a)`, signed
  `signed = if u < 0.0 { -m } else { m }` (exact 0.0 at `u == 0.0`), and
  target `-signed * VIEWMODEL_STRAFE_LAG_MAX_M` (`STRAFE_REF_SPEED_MPS =
  5.0`, `VIEWMODEL_STRAFE_LAG_MAX_M = 0.012`), so saturated endpoints are
  unchanged (`|speed| >= STRAFE_REF_SPEED_MPS` -> -MAX at +REF, +MAX at
  -REF, equal to legacy with zero slope at the caps), magnitudes are
  `0.15625 * MAX` at `0.25 * REF` (softer than legacy 0.25), `0.5 * MAX`
  at `0.5 * REF` (equal to legacy) and `0.84375 * MAX` at `0.75 * REF`
  (slightly above legacy 0.75), with zero slope at rest, sign preserved
  (positive lateral -> negative offset), bounded `-MAX..=MAX`,
  finite/deterministic/pure, and the legacy linear
  `viewmodel_strafe_lag_target` keeps its body/signature unchanged and is
  marked `#[allow(dead_code)]`, wired into `update_viewmodel` as
  `viewmodel_strafe_lag_step_for(viewmodel.strafe_lag, lag_target, dt,
  &local.weapon.id)` with `lag_target =
  viewmodel_strafe_lag_target_eased(lateral)` when alive else 0.0, and the
  base `VIEWMODEL_STRAFE_LAG_RESPONSE_PER_S` rate and `viewmodel_lag_scale`
  unchanged), a sprint pose (while
  sprinting the weapon eases down 0.025 m, back 0.010 m and cants 0.08 rad
  about the view axis, returning when not sprinting; the carry pose scales
  per equipped weapon — sniper 1.2x deepest, LMG 1.15x, shotgun 1.1x, SMG
  0.85x shallowest, rifle/unknown 1.0x — with pose weight exactly 0.0 at
  rest so the resting pose and rotation stay unchanged, and the easing rate
  now scales per weapon via `viewmodel_sprint_response_scale(weapon_id)`
  (sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle/unknown/empty 1.0;
  bounded [0.8, 1.3]) through `sprint_pose_step_for(current, target, dt,
  weapon_id)`, which scales only positive finite `dt` and delegates to
  unchanged `sprint_pose_step` (all guards, 0.0..=1.0 clamp and 1e-6 target
  snap preserved; easing rate `SPRINT_POSE_RESPONSE_PER_S * scale` = 8.0/s *
  scale, so heavy weapons ease into and out of the carry pose a little
  slower while the SMG snaps quicker, and rifle/unknown/empty ids reproduce
  `sprint_pose_step` exactly), wired into `update_viewmodel` as
  `sprint_pose_step_for(viewmodel.sprint_pose,
  sprint_pose_target(local.state.move_state), dt, &local.weapon.id)`, with
  the pose amplitude scaling, offsets and roll cant unchanged; the raw
  stored `viewmodel.sprint_pose` weight keeps smoothing via
  `sprint_pose_step_for`, while only the display weight is mapped through
  the pure guarded cubic smoothstep helper
  `viewmodel_sprint_weight_eased(weight)`: non-finite weight -> 0.0 exactly,
  otherwise `w = weight.clamp(0.0, 1.0)` and `w * w * (3.0 - 2.0 * w)`, so
  weight <= 0 -> 0.0 exactly, 0.25 -> 0.15625, 0.5 -> 0.5, 0.75 ->
  0.84375, weight >= 1.0 -> 1.0, near rest 0.01 -> ~0.000298 (<= 1e-3) and
  near full 0.99 -> ~0.999702 (>= 0.999), bounded 0.0..=1.0, non-decreasing,
  zero slope at rest and at full sprint, finite, deterministic and pure.
  `viewmodel_sprint_pose_eased(weight, weapon_id)` applies the same
  non-finite -> 0.0 guard and returns
  `viewmodel_sprint_weight_eased(weight) * viewmodel_sprint_scale(weapon_id)`
  with `viewmodel_sprint_scale` unchanged (sniper 1.2 deepest, LMG 1.15,
  shotgun 1.1, SMG 0.85 shallowest, rifle/unknown/empty 1.0), so weight 0.0
  -> 0.0; 0.25 -> 0.15625 * scale (sniper 0.1875, lmg 0.1796875, shotgun
  0.171875, smg 0.1328125, rifle 0.15625); 0.5 -> 0.5 * scale, parity with
  legacy (sniper 0.6, lmg 0.575, shotgun 0.55, smg 0.425, rifle 0.5); 0.75
  -> 0.84375 * scale (sniper 1.0125, lmg 0.9703125, shotgun 0.928125, smg
  0.7171875, rifle 0.84375); weight >= 1.0 -> scale (sniper 1.2, lmg 1.15,
  shotgun 1.1, smg 0.85, rifle 1.0); non-finite weight or <= 0 -> 0.0
  exactly; bounded 0.0..=1.5, finite, deterministic and pure. Wired into
  `update_viewmodel` as
  `let sp = viewmodel_sprint_pose_eased(viewmodel.sprint_pose, &local.weapon.id);`
  (the raw smoothing call, offsets and roll cant unchanged), while the
  legacy linear `viewmodel_sprint_pose(weight, weapon_id)` keeps its
  body/signature unchanged (non-finite -> 0.0, else
  `weight.clamp(0.0, 1.0) * viewmodel_sprint_scale(weapon_id)`) and is
  marked `#[allow(dead_code)]`), an airborne vertical
  inertia lag (while airborne the weapon trails up to 10 mm opposite
  vertical velocity - jumping lags it down, falling lags it up - eased at
  9/s and exactly zero when grounded or dead; the easing rate now scales per
  weapon via `viewmodel_air_lag_response_scale(weapon_id)` (sniper 0.85,
  shotgun 0.9, lmg 0.95, smg 1.25, rifle/unknown/empty 1.0; bounded
  [0.8, 1.3]) through `viewmodel_air_lag_step_for(current, target, dt,
  weapon_id)`, which scales only positive finite `dt` and delegates to
  unchanged `viewmodel_air_lag_step` (all guards, the
  `-VIEWMODEL_AIR_LAG_MAX_M..=VIEWMODEL_AIR_LAG_MAX_M` clamp and the 1e-6
  target-zero snap preserved; easing rate
  `VIEWMODEL_AIR_LAG_RESPONSE_PER_S * scale` = 9.0/s * scale, so heavy
  weapons trail into and out of airborne lag a little slower while the SMG
  snaps quicker, and rifle/unknown/empty ids reproduce
  `viewmodel_air_lag_step` exactly), with the lag target now the signed
  cubic smoothstep pure helper
  `viewmodel_air_lag_target_eased(vertical_speed, grounded)` instead of
  the legacy linear `viewmodel_air_lag_target`: grounded or non-finite
  speeds return 0.0, otherwise
  `u = (vertical_speed / VIEWMODEL_AIR_LAG_REF_SPEED_MPS).clamp(-1.0, 1.0)`,
  `a = |u|`, smoothstep magnitude `m = a * a * (3.0 - 2.0 * a)`, signed
  `signed = if u < 0.0 { -m } else { m }` (exact 0.0 at `u == 0.0`), and
  target `-signed * VIEWMODEL_AIR_LAG_MAX_M` (max 0.010, ref 8.0 m/s), so
  saturated endpoints are unchanged (`|speed| >= REF` -> -MAX at +REF,
  +MAX at -REF, equal to legacy with zero slope at the caps), magnitudes
  are `0.15625 * MAX` at `0.25 * REF` (softer than legacy 0.25), `0.5 *
  MAX` at `0.5 * REF` (equal to legacy) and `0.84375 * MAX` at `0.75 *
  REF` (slightly above legacy 0.75), with zero slope at rest, sign
  preserved (positive upward speed -> negative offset), bounded
  `-MAX..=MAX`, finite/deterministic/pure, and the legacy linear
  `viewmodel_air_lag_target` keeps its body/signature unchanged and is
  marked `#[allow(dead_code)]`, wired into `update_viewmodel` as
  `viewmodel_air_lag_step_for(viewmodel.air_lag, air_target, dt,
  &local.weapon.id)` with `air_target =
  viewmodel_air_lag_target_eased(local.state.vel.y,
  local.state.grounded)` when alive else 0.0, and `viewmodel_lag_scale`
  unchanged), and dry firing on
  an empty magazine or mid-reload adds a small decaying viewmodel dip/back nudge
  (up to 0.018 m down and 0.012 m back, linear decay 7/s settling in
  ~143 ms) without kicking the camera; the click nudge scales per equipped
  weapon too (sniper 1.25x deepest, LMG 1.15x, shotgun 1.1x, SMG 0.85x
  shallowest, rifle/unknown 1.0x), preserving the kick clamp to 0.0..=1.0
  and exact zero at rest, and the dry-fire kick now recovers at a per-weapon
  rate: `dry_fire_kick_decay_for(kick, dt, weapon_id)` scales positive finite
  `dt` by `dry_fire_recovery_scale` (sniper 0.85, shotgun 0.9, lmg 0.95, smg
  1.25, rifle/unknown/empty 1.0; bounded [0.8, 1.3]) and delegates to
  `dry_fire_kick_decay`, so the `DRY_FIRE_KICK_DECAY_PER_S = 7.0` decay
  settles a little slower for heavy weapons and quicker for the SMG while
  all `dry_fire_kick_decay` guards are preserved (non-finite kick -> 0.0,
  clamp 0.0..=1.0, non-finite or non-positive `dt` returns the clamped kick
  unchanged, floored at 0.0), wired into `update_viewmodel` as
  `local.dry_fire_kick = dry_fire_kick_decay_for(local.dry_fire_kick, dt,
  &local.weapon.id)`, with the dry-fire amplitude scaling
  (`viewmodel_dry_fire_scale`, `viewmodel_dry_fire_offset`) and
  `DRY_FIRE_DIP_M` / `DRY_FIRE_BACK_M` constants unchanged. The raw stored
  kick weight keeps decaying linearly per frame (7/s base, scaled by
  `dry_fire_recovery_scale`), while only the display weight is mapped through
  the pure guarded cubic smoothstep helper `dry_fire_weight_eased(kick)`
  (non-finite -> 0.0; otherwise `k = kick.clamp(0.0, 1.0)` and
  `k * k * (3.0 - 2.0 * k)`: `0.0` -> `0.0`, `0.25` -> `0.15625`, `0.5` ->
  `0.5`, `0.75` -> `0.84375`, `1.0`/`1.5` -> `1.0`; zero slope at rest and
  full weight; bounded 0.0..=1.0, non-decreasing, finite, deterministic),
  wired into `update_viewmodel` as
  `viewmodel_dry_fire_offset(dry_fire_weight_eased(local.dry_fire_kick),
  &local.weapon.id)` so eased quarter-weight rifle sits at (0.0028125,
  0.001875) m down/back and eased three-quarter sniper at (0.018984375,
  0.01265625) m, while the legacy `dry_fire_kick_decay`,
  `dry_fire_kick_decay_for`, `dry_fire_kick_offset` and
  `viewmodel_dry_fire_offset` helpers keep their bodies/signatures unchanged;
  the viewmodel look sway, strafe lag and
  airborne lag offsets all scale per equipped weapon too (sniper 1.2x most
  trailing, LMG 1.15x, shotgun 1.1x, SMG 0.85x snappiest, rifle/unknown 1.0x),
  keeping every easing/target guard and the exact zero resting pose, and the
  viewmodel recoil kick is scaled per weapon (sniper 1.35, shotgun 1.25,
  rifle 1.0 default, lmg 0.8, smg 0.55) and now recovers at a per-weapon
  rate: `viewmodel_kick_decay(recoil, dt, weapon_id)` decays linearly at
  `RECOIL_DECAY_PER_S = 5.0` scaled by `viewmodel_kick_recovery_scale`
  (sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle/unknown/empty 1.0;
  heavy weapons settle a little slower, the SMG snaps back quicker),
  clamping `recoil` to `0.0..=1.5`, mapping non-finite recoil to 0.0,
  leaving the clamped weight unchanged on non-finite or non-positive `dt`
  and flooring at 0.0, wired into `update_viewmodel` as
  `local.recoil = viewmodel_kick_decay(local.recoil, dt, &local.weapon.id)`,
  while the raw stored `local.recoil` weight still decays linearly per frame
  and only the display weight is mapped through the pure guarded piecewise
  smoothstep helper `viewmodel_recoil_weight_eased(recoil)` (non-finite ->
  0.0; otherwise `r = recoil.clamp(0.0, 1.5)`: for `r <= 1.0` returns
  `r * r * (3.0 - 2.0 * r)` with zero slope at rest and at 1.0, and for
  `r > 1.0` returns `r` unchanged so the linear excess preserves the
  heavy-weapon peak amplitudes: `0.0` -> `0.0`, `0.25` -> `0.15625`, `0.5` ->
  0.5, `0.75` -> `0.84375`, `1.0` -> 1.0, `1.25` -> 1.25, `1.35` -> 1.35,
  `1.5` -> 1.5, values above 1.5 clamp to 1.5; bounded 0.0..=1.5,
  non-decreasing, finite, deterministic), wired into `update_viewmodel` as
  `let recoil_w = viewmodel_recoil_weight_eased(local.recoil)` driving
  `- fwd * recoil_w * 0.06` and `+ up * recoil_w * 0.02` while the initial
  kick weight `viewmodel_kick_scale` (sniper 1.35, shotgun 1.25, rifle 1.0,
  lmg 0.8, smg 0.55) and the legacy linear helpers (`viewmodel_kick_decay`,
  `dry_fire_kick_decay`, `dry_fire_kick_offset`, `viewmodel_dry_fire_offset`)
  stay unchanged and the viewmodel recoil pose offsets stay unchanged, the
  viewmodel walk-bob offsets now come from the cubic-smoothstep-eased
  `viewmodel_bob_offsets_eased(bob_phase, speed, weapon_id)` with amplitude
  weight `viewmodel_bob_weight_eased(speed)`: non-finite `speed` -> 0.0,
  else `s = (speed.max(0.0) / 7.0).clamp(0.0, 1.0)` and smoothstep
  `s * s * (3.0 - 2.0 * s)` (non-finite or `speed <= 0` -> 0.0, `speed >=
  7.0 m/s` -> 1.0; `1.75 m/s` -> `0.15625`, `3.5` -> `0.5`, `5.25` ->
  `0.84375`, `0.07` -> ~0.000298, `6.93` -> ~0.999702; bounded 0.0..=1.0,
  non-decreasing, zero slope in speed at rest and at/above 7.0 m/s,
  finite/deterministic/pure). `viewmodel_bob_offsets_eased` keeps the legacy
  guards (non-finite phase or speed, or `speed <= 0` -> exactly
  `(0.0, 0.0)`), uses `amt = viewmodel_bob_weight_eased(speed)`,
  `scale = viewmodel_bob_scale(weapon_id)` (sniper 0.75 steadiest, LMG 0.85,
  shotgun 0.9, SMG 1.15 liveliest, rifle/unknown/empty 1.0) and returns
  `(sin(bob_phase) * 0.008 * amt * scale, sin(bob_phase * 2.0) * 0.012 *
  amt * scale)`, bounded `|bob_x| <= 0.012` and `|bob_y| <= 0.018`,
  finite/deterministic/pure; at `FRAC_PI_2` rifle `bob_x` is `0.00125` at
  1.75 m/s (vs legacy `0.002`), `0.004` at 3.5 (equal to legacy), `0.00675`
  at 5.25 (vs legacy `0.006`), `0.008` at/above 7.0 (equal to legacy), and
  at `FRAC_PI_4` rifle `bob_y` is `0.001875` vs legacy `0.003` at 1.75,
  `0.006` at 3.5 (equal), `0.010125` vs legacy `0.009` at 5.25, `0.012` at
  full speed; quarter-speed `bob_x` per weapon at `FRAC_PI_2` is sniper
  `0.0009375`, LMG `0.0010625`, shotgun `0.001125`, SMG `0.0014375`,
  rifle/unknown/empty `0.00125`. `update_viewmodel` calls
  `viewmodel_bob_offsets_eased(local.bob_phase, speed, &local.weapon.id)`
  feeding the unchanged `right * (0.28 + bob_x) - up * (0.24 - bob_y)`
  pose composition, while the legacy linear `viewmodel_bob_offsets` keeps
  its body/signature unchanged and is marked `#[allow(dead_code)]`; the
  shared camera bob stays unchanged across weapons, the
  idle breathing sway amplitude also scales per equipped weapon (sniper 0.75x
  steadiest, LMG 0.85x, shotgun 0.9x, SMG 1.15x liveliest, rifle/unknown
  1.0x) and its movement fade now uses the pure guarded cubic smoothstep
  `idle_sway_weight_eased(moving_amt)`: non-finite `moving_amt` -> `0.0`
  (treated as fully moving, matching the legacy guard); else `moving =
  moving_amt.clamp(0.0, 1.0)`, `remaining = 1.0 - moving` and returns
  `remaining * remaining * (3.0 - 2.0 * remaining)` (display fade factor:
  1.0 at standstill, 0.0 at full movement). Values: non-finite -> 0.0;
  moving <= 0 (`0.0`, `-3.0`) -> 1.0; `0.25` -> `0.84375` vs legacy linear
  `0.75`; `0.5` -> `0.5` equal to legacy; `0.75` -> `0.15625` vs legacy
  `0.25`; moving >= 1 (`1.0`, `2.0`, `99.0`) -> 0.0; near standstill `0.01`
  -> ~`0.999702` >= 0.999, near full `0.99` -> ~`0.000298` <= 1e-3;
  bounded `0.0..=1.0`, non-increasing, zero slope at standstill and full
  movement, finite/deterministic/pure. `idle_sway_eased(t, moving_amt)`
  keeps the same Lissajous drift (`IDLE_SWAY_RATE_X = 1.3`,
  `IDLE_SWAY_RATE_Y = 1.9`, `IDLE_SWAY_AMP_M = 0.004`,
  `IDLE_SWAY_UP_FACTOR = 0.6`) with `scale = idle_sway_weight_eased(moving_amt)`,
  `right_m = sin(t * 1.3) * 0.004 * scale`, `up_m = sin(t * 1.9) * 0.004 *
  0.6 * scale`: non-finite `t` -> `(0.0, 0.0)`, exactly zero at `t == 0.0`,
  at `moving_amt >= 1.0` and for non-finite `moving_amt`; matches legacy
  `idle_sway` at movement `0.0`, `0.5` and `1.0`, equals `0.84375` of the
  standstill amplitude at `0.25` and `0.15625` at `0.75`, bounded
  `|right_m| <= 0.004` and `|up_m| <= 0.0024`, finite/deterministic/pure.
  `viewmodel_idle_sway_eased(t, moving_amt, weapon_id)` multiplies
  `idle_sway_eased(t, moving_amt)` componentwise by
  `viewmodel_idle_scale(weapon_id)` (sniper 0.75, lmg 0.85, shotgun 0.9, smg
  1.15, rifle/unknown/empty 1.0). The idle-sway rate (tempo) also scales per
  weapon via `viewmodel_idle_rate_scale(weapon_id)` (sniper 0.8, shotgun
  0.85, lmg 0.9, smg 1.3, rifle/unknown/empty 1.0; finite, positive, bounded
  [0.8, 1.3]) through `viewmodel_idle_sway_for_eased(t, moving_amt,
  weapon_id)`, which delegates exactly to `viewmodel_idle_sway_eased` when
  the rate scale is 1.0 (rifle/unknown/empty) and otherwise evaluates
  `idle_sway_eased(t * rate_scale, moving_amt)` multiplied componentwise by
  `viewmodel_idle_scale(weapon_id)` (all guards preserved: non-finite time
  or movement -> (0, 0), zero at t == 0 and when moving >= 1; bounded by
  `IDLE_SWAY_AMP_M * viewmodel_idle_scale` right and
  `IDLE_SWAY_AMP_M * IDLE_SWAY_UP_FACTOR * viewmodel_idle_scale` up; heavy
  weapons breathe slower and calmer while the SMG drifts a little quicker,
  matching the low-ammo/equip-toast pulse-rate mapping; the amplitude
  multiplier `viewmodel_idle_scale` and base `IDLE_SWAY_*` rates/constants
  are unchanged). Wired into `update_viewmodel` (raw `bob_amt = (speed /
  7.0).clamp(0.0, 1.0)` unchanged; walk bob uses its own eased weight) as
  `viewmodel_idle_sway_for_eased(time.elapsed_secs(), bob_amt,
  &local.weapon.id)`, still exactly zero at `bob_amt == 1.0` and `t == 0.0`
  so sprint poses and the first frame are unchanged; legacy linear
  `idle_sway`, `viewmodel_idle_sway` and `viewmodel_idle_sway_for` keep
  their bodies/signatures unchanged and are marked `#[allow(dead_code)]`
  for compatibility and tests, with module docs, constant docs and the
  `update_viewmodel` comment updated and tests
  `idle_sway_weight_eased_settles_smoothly` and
  `viewmodel_idle_sway_eased_matches_legacy_and_smoothsteps_interior` added
  (existing idle-sway tests pass unchanged; 1026 tests at merge: 1024
  baseline + 2), the world
  camera gets a
  +6 deg sprint FOV kick on top of the user FOV (while the grapple is
  attached, the FOV speed input includes vertical velocity — total 3D
  speed — so straight-up and diagonal pulls widen the view, while normal
  walking, sprinting and jumping stay horizontal-only; the world-camera FOV
  smoothing response now scales per weapon via `fov_response_scale(weapon_id)`
  (sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle/unknown/empty 1.0;
  bounded [0.8, 1.3]) through `fov_step_for(current, target, dt, weapon_id)`,
  which scales only positive finite `dt` by that factor and delegates to
  unchanged `fov_step` (all guards preserved: non-finite current snaps to the
  target, non-finite target or non-finite/non-positive dt leaves a finite
  current unchanged; easing rate `FOV_RESPONSE_PER_S * scale` = 8.0/s *
  scale, so heavy weapons widen and settle the speed FOV a little slower
  while the SMG snaps quicker, and rifle/unknown/empty ids reproduce
  `fov_step` exactly), wired in `update_camera` as `fov_step_for(p.fov,
  target, dt, &local.weapon.id)`, and the sprint FOV kick amount now also
  scales per weapon via `fov_kick_scale(weapon_id)` (sniper 1.15, lmg 1.1,
  shotgun 1.05, smg 0.85, rifle/unknown/empty 1.0; finite, positive, bounded
  [0.8, 1.3]) through `speed_fov_for(base_fov, hspeed, walk_speed,
  sprint_speed, weapon_id)`, which delegates bit-identically to unchanged
  `speed_fov(base_fov, hspeed, walk_speed, sprint_speed)` for
  rifle/unknown/empty ids and otherwise applies the same guards (non-finite
  speed inputs or sprint_speed at or below walk speed -> base FOV),
  smoothstep ramp and cap, returning `base_fov + SPRINT_FOV_KICK_RAD *
  fov_kick_scale(weapon_id) * s` (heavy weapons widen the sprint kick a touch
  more while the SMG widens less), wired in `update_camera` as
  `speed_fov_for(base_fov, fov_speed, world.cfg.walk_speed,
  world.cfg.sprint_speed, &local.weapon.id)`; the world-camera FOV target
  now also layers a subtle recoil FOV punch on top of the speed-FOV target
  via pure `fov_recoil_kick(recoil)` with constant
  `FOV_RECOIL_KICK_RAD = 0.006` rad (~0.34 deg at recoil display weight
  1.0; sniper/shotgun peaks add ~0.46 deg): non-finite `recoil` -> `0.0`
  exactly, else `viewmodel_recoil_weight_eased(recoil) * 0.006` (cubic
  smoothstep `r * r * (3.0 - 2.0 * r)` below 1.0 with zero slope at rest
  and at 1.0, linear excess above 1.0 preserving heavy-weapon peak
  amplitudes, clamped at 1.5), so recoil `0.0`/`-0.5` -> `0.0` exactly,
  `0.25` -> `0.0009375`, `0.5` -> `0.003`, `0.75` -> `0.0050625`, `1.0`
  -> `0.006`, `1.25` -> `0.0075`, `1.35` -> `0.0081`, `1.5`/`2.5` ->
  `0.009`, `[NAN, INFINITY, NEG_INFINITY]` -> `0.0` exactly, near rest
  `0.01` -> ~`1.788e-6` and near full `0.99` -> ~`0.005998`, bounded
  `0.0..=0.009`, non-decreasing, finite/deterministic/pure, wired in
  `update_camera` as `let target = speed_fov_for(base_fov, fov_speed,
  world.cfg.walk_speed, world.cfg.sprint_speed, &local.weapon.id) +
  fov_recoil_kick(local.recoil);` feeding the unchanged
  `fov_step_for(p.fov, target, dt, &local.weapon.id)` for world cameras
  (the viewmodel camera keeps its fixed `VIEWMODEL_FOV_RAD` 55 deg, and
  the recoil pulse is zero at rest so the resting/base FOV is unchanged);
  tests `fov_recoil_kick_settles_smoothly` and
  `fov_recoil_kick_adds_to_speed_fov_without_touching_rest` added
  (existing FOV tests pass unchanged; 1042 tests at merge: 1040 baseline +
  2), with `SPRINT_FOV_KICK_RAD`
  (6 deg base), `speed_fov`, `fov_speed_with_grapple`, `user_base_fov`,
  legacy `viewmodel_recoil_weight_eased` / `viewmodel_kick_decay` and the
  viewmodel camera FOV unchanged), a subtle roll lean
  during slides (easing to about -3.4 deg and back at 9/s, exact old
  rotation when not sliding; the slide camera-tilt easing rate now scales
  per weapon via `slide_tilt_response_scale(weapon_id)` (sniper 0.85,
  shotgun 0.9, lmg 0.95, smg 1.25, rifle/unknown/empty 1.0; bounded
  [0.8, 1.3]) through `slide_tilt_step_for(current, target, dt,
  weapon_id)`, which scales only positive finite `dt` and delegates to
  unchanged `slide_tilt_step` (all guards and the 0.0..=1.0 clamp
  preserved; easing rate `SLIDE_TILT_RESPONSE_PER_S * scale` = 9.0/s *
  scale, so heavy weapons lean into and out of the slide roll a little
  slower while the SMG snaps quicker, and rifle/unknown/empty ids
  reproduce `slide_tilt_step` exactly), wired into `update_viewmodel`,
  and the display roll now maps the smoothed raw weight through the
  cubic smoothstep pure helper `slide_camera_roll_eased(tilt)` instead
  of the legacy linear `slide_camera_roll`: non-finite `tilt` -> `0.0`
  exactly; otherwise `t = tilt.clamp(0.0, 1.0)`, `s = t * t * (3.0 - 2.0
  * t)` and `SLIDE_ROLL_RAD * s` (`SLIDE_ROLL_RAD = -0.06` rad / about
  -3.4 deg, negative rolls the view left/clockwise into the slide), so
  tilt <= 0 -> `0.0` exactly and tilt >= 1 -> `-0.06`; quarter tilt
  `0.25` -> `-0.009375` (legacy `-0.015`), half `0.5` -> `-0.03` (equal
  to legacy), three-quarter `0.75` -> `-0.050625` (legacy `-0.045`),
  near upright `0.01` -> ~`-1.788e-5`, near full `0.99` ->
  ~`-0.059982` (zero slope at upright and full slide tilt), bounded
  `-0.06..=0.0`, non-increasing in tilt (more negative as tilt rises),
  finite/deterministic/pure, wired into `update_camera` as
  `+ slide_camera_roll_eased(local.slide_tilt)` in the shared roll next
  to `camera_punch_roll`, with the raw tilt smoothing via
  `slide_tilt_step_for` unchanged and the legacy linear
  `slide_camera_roll` keeping its body/signature unchanged and marked
  `#[allow(dead_code)]`), a slight strafe bank (up to 0.02 rad /
  ~1.15 deg, eased in `update_camera` and shared by the world and
  viewmodel cameras; the strafe-bank easing rate now scales per weapon via
  `strafe_lean_response_scale(weapon_id)` (sniper 0.85, shotgun 0.9, lmg
  0.95, smg 1.25, rifle/unknown/empty 1.0; bounded [0.8, 1.3]) through
  `strafe_lean_step_for(current, target, dt, weapon_id)`, which scales only
  positive finite `dt` and delegates to unchanged `strafe_lean_step` (all
  guards and the `-STRAFE_ROLL_RAD..=STRAFE_ROLL_RAD` clamp preserved;
  easing rate `STRAFE_LEAN_RESPONSE_PER_S * scale` = 9.0/s * scale, so heavy
  weapons bank into and out of strafing a little slower while the SMG banks
  quicker, and rifle/unknown/empty ids reproduce `strafe_lean_step`
  exactly), with the bank target now the cubic smoothstep pure helper
  `strafe_lean_target_eased(lateral_speed)` instead of the legacy linear
  `strafe_lean_target`: non-finite speeds return 0.0, otherwise
  `r = (lateral_speed / STRAFE_REF_SPEED_MPS).clamp(-1.0, 1.0)`,
  `a = |r|`, and result `r * a * (3.0 - 2.0 * a) * STRAFE_ROLL_RAD`
  (`STRAFE_REF_SPEED_MPS = 5.0`, `STRAFE_ROLL_RAD = 0.02` rad / ~1.15 deg),
  an odd-symmetric smoothstep with zero slope at rest and at the clamp
  ends: `0.0` -> `0.0` exactly, `+-1.25 m/s` (`r = +-0.25`) -> `+-0.003125`
  rad, `+-2.5 m/s` -> `+-0.01` rad (midpoint preserved), `+-3.75 m/s`
  (`r = +-0.75`) -> `+-0.016875` rad, `+-5.0 m/s` and beyond -> `+-0.02`
  rad, bounded `-0.02..=0.02` rad, non-decreasing in lateral speed,
  finite/deterministic/pure, wired into `update_camera` as
  `strafe_lean_target_eased(lateral)` inside the alive guard (alive guard
  and `strafe_lean_step_for(local.strafe_lean, lean_target, dt,
  &local.weapon.id)` per-weapon smoothing unchanged), with the roll
  amplitude `STRAFE_ROLL_RAD` and roll application unchanged and the legacy
  linear `strafe_lean_target` keeping its body/signature unchanged and
  marked `#[allow(dead_code)]`), taking health
  damage briefly flinches both cameras
  down (up to 0.012 rad / ~0.69 deg pitch) with a tiny roll (up to 0.008
  rad / ~0.46 deg) that decays linearly at 6/s (~167 ms; shield-only
  damage does not flinch), and the flinch kick weight now scales with the
  size of the authoritative health drop via the cubic-smoothstep runtime
  ramp `hit_flinch_kick_eased(prev_hp, now_hp, max_hp)`: `0.0` for no
  drop/healing, non-finite inputs or non-positive max health; otherwise
  `frac = ((prev_hp - now_hp) / max_hp).max(0.0)`, `t = (frac /
  HIT_FLINCH_FULL_FRAC).clamp(0.0, 1.0)` and the cubic smoothstep
  `s = t * t * (3.0 - 2.0 * t)`, returning
  `HIT_FLINCH_MIN_KICK + (1.0 - HIT_FLINCH_MIN_KICK) * s` with
  `HIT_FLINCH_MIN_KICK = 0.35` and `HIT_FLINCH_FULL_FRAC = 0.25` (25% of
  max health lost in one hit). Endpoints and midpoint are preserved (0.0
  for no drop, 0.35 minimum baseline for the smallest chip, 0.675 at half
  the full fraction = legacy, 1.0 at or past 25% max health lost), while
  small chips stay closer to the minimum (0.4515625 vs legacy 0.5125 at a
  quarter of the full fraction) and heavy hits ramp quickly toward 1.0
  (0.8984375 vs legacy 0.8375 at three quarters); bounded `0.0..=1.0`
  (`0.0` for no drop, else `0.35..=1.0`), non-decreasing in lost health
  fraction, finite/deterministic/pure with zero slope at `t = 0` and
  `t = 1`, wired into the ack health-drop trigger (`local.hit_flinch =
  hit_flinch_kick_eased(prev_hp, local.state.health,
  world.cfg.max_health)`), while the legacy linear `hit_flinch_kick`
  keeps its body/signature unchanged and is marked `#[allow(dead_code)]`
  as a compatibility/test curve, and its recovery rate now
  scales per weapon via `hit_flinch_recovery_scale(weapon_id)` (sniper
  0.85, shotgun 0.9, lmg 0.95, smg 1.25, rifle/unknown/empty 1.0;
  bounded [0.8, 1.3]) through
  `hit_flinch_decay_for(flinch, dt, weapon_id)`, which scales only positive
  finite `dt` and delegates to unchanged `hit_flinch_decay` (all guards
  preserved; linear decay at `HIT_FLINCH_DECAY_PER_S * scale` = 6.0/s *
  scale, so heavy weapons settle a touch slower while the SMG recovers
  quicker, and rifle/unknown/empty ids reproduce `hit_flinch_decay`
  exactly), wired into `update_camera` as
  `hit_flinch_decay_for(local.hit_flinch, dt, &local.weapon.id)` (60 Hz
  frames from full flinch to exact zero: smg 8, rifle 10, sniper 12),
  and the camera rotation maps only the display weight through the
  cubic smoothstep `hit_flinch_weight_eased(flinch)`: non-finite `flinch`
  -> `0.0`; otherwise `f = flinch.clamp(0.0, 1.0)` and
  `f * f * (3.0 - 2.0 * f)`. Guards, endpoints and midpoint are preserved
  (non-finite or `<= 0.0` -> `0.0`, `0.5` -> `0.5`, `>= 1.0` -> `1.0`),
  a quarter weight eases to `0.15625` and three quarters to `0.84375`;
  bounded `0.0..=1.0`, non-decreasing, finite/deterministic/pure with
  zero slope at rest and full weight; the raw `local.hit_flinch` weight
  still decays linearly per frame through `hit_flinch_decay_for` /
  `hit_flinch_decay` (`HIT_FLINCH_DECAY_PER_S = 6.0` base scaled per
  weapon). `update_camera` computes
  `flinch_w = hit_flinch_weight_eased(local.hit_flinch)` and feeds it to
  the unchanged `hit_flinch_pitch(flinch_w)` / `hit_flinch_roll(flinch_w)`
  in the shared two-camera rotation (e.g. flinch 0.25 -> pitch `-0.001875`
  rad, flinch 0.75 -> roll `0.00675` rad), while
  `hit_flinch_pitch` / `hit_flinch_roll`,
  `HIT_FLINCH_PITCH_RAD = 0.012`, `HIT_FLINCH_ROLL_RAD = 0.008`,
  `HIT_FLINCH_DECAY_PER_S = 6.0` base decay and shield-only no-flinch
  behaviour stay unchanged, a subtle first-person camera walk bob (up to
  8 mm vertical eye offset at full sprint, using the matching viewmodel
  bob phase; zero at rest or when dead, shared by the world and viewmodel
  cameras; the amplitude now scales with horizontal speed through the
  cubic smoothstep pure helpers `camera_bob_weight_eased(speed,
  sprint_speed)` and `camera_bob_offset_eased(bob_phase, speed,
  sprint_speed, alive)` instead of the legacy linear `camera_bob_offset`:
  non-finite speed/sprint_speed or `sprint_speed <= 0.0` -> 0.0, otherwise
  `s = (speed.max(0.0) / sprint_speed).clamp(0.0, 1.0)` and weight
  `s * s * (3.0 - 2.0 * s)` (weight `0.0` at `speed <= 0`, `1.0` at
  `speed >= sprint_speed`; `0.25 * sprint` -> `0.15625`, `0.5 * sprint` ->
  0.5, `0.75 * sprint` -> `0.84375`, `0.01 * sprint` -> ~0.000298,
  `0.99 * sprint` -> ~0.999702; bounded 0.0..=1.0, non-decreasing, zero
  slope at rest and full sprint, finite/deterministic/pure), with
  `camera_bob_offset_eased` applying the same guards as legacy (not alive,
  non-finite phase/speed/sprint_speed, or non-positive sprint_speed ->
  exactly 0.0) and returning `(bob_phase * 2.0).sin() * CAMERA_BOB_AMP_M
  (0.008) * camera_bob_weight_eased(speed, sprint_speed)`, bounded
  -0.008..=+0.008 m; at peak phase `FRAC_PI_4` (`sin(2*phase) = 1`) the
  offset is `0.00125` m at quarter sprint (vs legacy `0.002`), `0.004` m
  at half sprint (equal to legacy), `0.00675` m at three-quarter sprint
  (vs legacy `0.006`), `0.008` m at full sprint or above (equal to legacy),
  with the `3*FRAC_PI_4` trough negated; wired into `update_camera` as
  `let bob = camera_bob_offset_eased(local.bob_phase, hspeed,
  world.cfg.sprint_speed, local.state.alive)` feeding `+ Vec3::Y * bob`
  on the shared eye, while the legacy linear `camera_bob_offset` keeps its
  body/signature unchanged and is marked `#[allow(dead_code)]`), the same
  walk bob now also sways the shared eye sideways and gently rolls the
  view (PR #1082): two more pure guarded helpers right after
  `camera_bob_offset_eased` run at the step frequency `sin(bob_phase)`
  (half the vertical bob's `sin(2 * bob_phase)` rate) so the head traces
  a subtle figure-eight in sync with the viewmodel's horizontal bob, with
  constants `CAMERA_BOB_LATERAL_AMP_M = 0.004` (4 mm max lateral eye sway
  at full sprint along the camera right vector `(cos(yaw), 0,
  -sin(yaw))`) and `CAMERA_BOB_ROLL_RAD = 0.004` rad (~0.23 deg gentle
  cant, peaking together with the lateral sway). Both
  `camera_bob_lateral_offset(bob_phase, speed, sprint_speed, alive)` and
  `camera_bob_roll_rad(...)` share `camera_bob_offset_eased`'s guards
  (not alive, non-finite phase/speed/sprint_speed, or `sprint_speed <=
  0.0` -> exactly 0.0) and return `bob_phase.sin() * AMP *
  camera_bob_weight_eased(speed, sprint_speed)` (AMP =
  `CAMERA_BOB_LATERAL_AMP_M` / `CAMERA_BOB_ROLL_RAD`): at peak phase
  `FRAC_PI_2` quarter sprint -> `0.000625`, half -> `0.002`, three-quarter
  -> `0.003375`, full or above -> `0.004`, trough `-FRAC_PI_2` -> `-0.004`
  (metres for lateral, radians for roll); phase `0.0` or PI -> ~0.0, phase
  + PI negates the value (within 1e-6), bounded -0.004..=+0.004, zero
  slope in speed at rest and full sprint, finite/deterministic/pure.
  `update_camera` evaluates `bob_lateral =
  camera_bob_lateral_offset(local.bob_phase, hspeed,
  world.cfg.sprint_speed, local.state.alive)` and `bob_roll =
  camera_bob_roll_rad(...)` beside `bob`, builds `bob_right =
  Vec3::new(cam.yaw.cos(), 0.0, -cam.yaw.sin())`, feeds `+ bob_right *
  bob_lateral` into the shared eye after the unchanged `+ Vec3::Y * bob`
  and adds `+ bob_roll` to the shared rotation roll beside punch roll,
  slide roll, strafe lean and hit-flinch roll; the vertical bob curve is
  unchanged and at rest, zero speed, dead or on non-finite inputs the new
  terms are exactly 0.0 so eye and rotation stay identical. Tests
  `camera_bob_lateral_and_roll_guards_and_phase` and
  `camera_bob_lateral_and_roll_follow_eased_speed_weight` added (1036
  tests at merge: 1034 baseline + 2), and both cameras get a
  brief per-weapon recoil punch on each shot (now recovering at a per-weapon
  rate: `cam_punch_decay(punch, dt, weapon_id)` scales positive finite `dt`
  by `cam_punch_recovery_scale` (sniper 0.85, shotgun 0.9, lmg 0.95,
  smg 1.25, rifle/unknown/empty 1.0; bounded [0.8, 1.3]) and delegates to
  `punch_decay`, so the `CAM_PUNCH_DECAY_PER_S = 7.5` decay rate runs slower
  for heavy weapons and quicker for the SMG while all `punch_decay` guards
  are preserved (non-finite punch -> 0.0, clamp 0.0..=1.0, non-finite or
  non-positive `dt` returns the clamped punch unchanged, floored at 0.0),
  wired into `update_viewmodel` as `local.cam_punch = cam_punch_decay(local.cam_punch,
  dt, &local.weapon.id)`, and the camera rotation maps only the display
  weight through the cubic smoothstep `cam_punch_weight_eased(punch)`:
  non-finite `punch` -> `0.0`; otherwise `p = punch.clamp(0.0, 1.0)` and
  `p * p * (3.0 - 2.0 * p)`. Guards, endpoints and midpoint are preserved
  (non-finite or `<= 0.0` -> `0.0`, `0.5` -> `0.5`, `>= 1.0` -> `1.0`),
  a quarter weight eases to `0.15625` and three quarters to `0.84375`;
  bounded `0.0..=1.0`, non-decreasing, finite/deterministic/pure with
  zero slope at rest and full weight; the raw `local.cam_punch` weight
  still decays linearly per frame through `cam_punch_decay` / `punch_decay`
  (`CAM_PUNCH_DECAY_PER_S = 7.5` base scaled per weapon). `update_camera`
  computes `punch_w = cam_punch_weight_eased(local.cam_punch)` and feeds
  it to the unchanged `camera_punch_pitch(punch_w)` /
  `camera_punch_roll(punch_w)` in the camera rotation (e.g. punch 0.25 ->
  pitch `0.0021875` rad, punch 0.75 -> roll `0.0050625` rad), with the
  initial punch weight `cam_punch_scale`, the pitch/roll amplitudes and
  the shared two-camera rotation unchanged)
  and a landing dip on hard
  landings; the shared camera landing dip's trigger and amplitudes stay
  unchanged (`landing_dip_offset`, `LAND_DIP_MAX_M = 0.07` m) and its
  weight now follows the cubic-smoothstep runtime ramp
  `landing_dip_scale_eased(prev_vy)`: non-finite `prev_vy` or
  `prev_vy > LAND_DIP_MIN_VY` (-4.0 m/s, including upward motion) -> 0.0;
  otherwise `t = ((LAND_DIP_MIN_VY - prev_vy) / (LAND_DIP_MIN_VY -
  LAND_DIP_FULL_VY)).clamp(0.0, 1.0)` (ramping between -4.0 and -12.0 m/s)
  and the cubic smoothstep `s = t * t * (3.0 - 2.0 * t)`. Endpoints and
  midpoint are preserved (0 at -4 m/s or gentler, 0.5 at -8 m/s = legacy,
  1.0 at -12 m/s or harder), gentle impacts soften (0.15625 at -6 m/s vs
  legacy 0.25) and hard impacts ramp sooner (0.84375 at -10 m/s vs legacy
  0.75); bounded `0.0..=1.0`, non-increasing as `prev_vy` rises
  (non-decreasing as descent speed increases), finite/deterministic/pure
  with zero slope at both speed thresholds, wired into the landing edge as
  `local.land_dip = landing_dip_scale_eased(local.prev_vy)` while the
  legacy linear `landing_dip_scale` keeps its body/signature unchanged and
  is marked `#[allow(dead_code)]` as a compatibility/test curve, while
  its recovery rate now scales per weapon via `land_dip_recovery_scale(
  weapon_id)` (sniper 0.85, shotgun 0.9, lmg 0.95, smg 1.25,
  rifle/unknown/empty 1.0; bounded [0.8, 1.3]) through
  `land_dip_decay_for(dip, dt, weapon_id)`, which scales only positive finite
  `dt` and delegates to unchanged `land_dip_decay` (all guards preserved:
  non-finite dip resets to 0.0, non-finite or non-positive `dt` holds the
  clamped dip, finite dip clamps to 0.0..=1.0; linear decay at
  `LAND_DIP_DECAY_PER_S * scale` = 6.5/s * scale, so heavy weapons settle out
  of the dip a touch slower while the SMG recovers quicker, and
  rifle/unknown/empty ids reproduce `land_dip_decay` exactly), wired into
  `update_viewmodel` as `land_dip_decay_for(local.land_dip, dt,
  &local.weapon.id)`, and the display weight for both the camera eye dip
  and viewmodel extra dip is eased through the cubic smoothstep
  `land_dip_weight_eased(dip)`: non-finite `dip` -> `0.0`; otherwise
  `d = dip.clamp(0.0, 1.0)` and `d * d * (3.0 - 2.0 * d)`. Guards,
  endpoints and midpoint are preserved (non-finite or `<= 0.0` -> `0.0`,
  `0.5` -> `0.5`, `>= 1.0` -> `1.0`), a quarter weight eases to `0.15625`
  and three quarters to `0.84375`; bounded `0.0..=1.0`, non-decreasing,
  finite/deterministic/pure with zero slope at rest and full weight; the
  raw `local.land_dip` weight still decays linearly per frame through
  `land_dip_decay_for` / `land_dip_decay` (`LAND_DIP_DECAY_PER_S = 6.5`
  base scaled per weapon). `update_camera` computes
  `dip_w = land_dip_weight_eased(local.land_dip)` and uses
  `landing_dip_offset(dip_w)` in the shared eye offset (dip 0.25 ->
  0.0109375 m, dip 0.75 -> 0.0590625 m), and `update_viewmodel` calls
  `viewmodel_landing_offset(land_dip_weight_eased(local.land_dip),
  &local.weapon.id)` (sniper at 0.75 -> 0.014765625 m, smg at 0.25 ->
  -0.001640625 m), while the viewmodel adds a per-weapon extra
  vertical dip relative to the camera via `viewmodel_landing_offset(dip,
  weapon_id)` = `landing_dip_offset(dip) * (viewmodel_landing_scale(weapon_id)
  - 1.0)` with `viewmodel_landing_scale` sniper 1.25, lmg 1.15, shotgun 1.1,
  smg 0.85, rifle/unknown/empty 1.0: heavy guns dip a little deeper (sniper
  +0.25x = +0.0175 m at full dip), the SMG rides lighter (-0.15x = -0.0105
  m), wired in `update_viewmodel` as `- Vec3::Y * land_extra` on the weapon
  base pose; exactly 0.0 at rest, for rifle/unknown ids and for non-finite
  dip, so those poses stay bit-identical, with the camera eye,
  `landing_dip_offset`, `viewmodel_landing_offset`, `land_dip_decay`,
  `land_dip_decay_for` and all other viewmodel offsets unchanged.
  Shadows actually cast (plan-exact cascades per preset),
  per-preset linear fog whose span and haze tint both drift through the
  subtle breathing overlay (see below), gradient sky dome with baked sun glow
  whose material base colour gently breathes a subtle linear-HDR tint at
  0.23 rad/s (about +/-1.5% red, +/-0.8% green; see below), and an
  additive sun disc that gently pulses its scale by +-1.5% at 0.8 rad/s
  and in sync breathes a subtle warm tint on its material base colour
  (linear RGB neutral `[1.0, 1.0, 1.0]` at the trough to `[1.06, 1.0,
  0.86]` at the crest; baked vertex core/halo colours untouched, rest
  neutral, non-finite clock neutral), with a quick secondary glare
  flicker from `sun_glare_flicker(t)` (`SUN_GLARE_FLICKER_AMP = 0.035`,
  `SUN_GLARE_FLICKER_RAD_PER_S = 4.3`, `1.0 + 0.035 * sin(t * 4.3)`,
  bounded 0.965..=1.035, non-finite time -> 1.0) layered onto both the
  slow scale breathing and the warm tint via the legacy composed
  `sun_pulse_scale_at(t)` (base `sun_pulse_scale(t)` times flicker,
  ~0.9505..=1.0505, non-finite time -> 1.0) and `sun_pulse_tint_at(t)`
  (each channel of base `sun_pulse_tint(t)` times flicker; non-finite
  time -> `SUN_TINT_NEUTRAL_RGB`; at t=0 flicker is 1.0 so it matches the
  base midpoint `[1.03, 1.0, 0.93]`). Since #1163 the runtime instead
  eases the slow breath: `pulse_sun_disc` (~lines 1493-1494) uses
  `sun_pulse_scale_at_eased(t)` (cubic-smoothstep-eased
  `sun_pulse_scale_eased(t)` times `sun_glare_flicker(t)`, same
  ~0.9505..=1.0505 bounds, non-finite -> 1.0) and
  `sun_glare_warm_tint_at_eased(t)` (`sun_pulse_tint_eased(t)` times
  flicker plus the same additive warm boost `k = SUN_GLARE_WARM_AMP * s`,
  non-finite -> `SUN_TINT_NEUTRAL_RGB`; at t=0 `[1.09, 1.03, 0.939]`),
  built on `sun_breath_weight_eased(t)` which maps the raw weight `w`
  through `w*w*(3 - 2w)` (zero slope at crest/trough, equal to raw at
  crest/trough/crossings, non-finite -> 0.5) driving
  `sun_pulse_scale_eased(t)` (0.985..=1.015, non-finite -> 1.0) and
  `sun_pulse_tint_eased(t)` (neutral-to-warm lerp, non-finite ->
  `SUN_TINT_NEUTRAL_RGB`), softening the breathing pulse's shoulders; the
  original `sun_pulse_scale` / `sun_pulse_tint` helpers stay unchanged (as
  do the legacy `sun_pulse_scale_at` / `sun_pulse_tint_at` /
  `sun_glare_warm_tint_at`, now `#[allow(dead_code)]` for
  compatibility/tests), and the sun disc's tint now also gets a warm
  chromatic shift at each fast glare-flicker crest via the pure guarded
  `sun_glare_warm_tint_at_eased(t)` helper (legacy
  `sun_glare_warm_tint_at(t)` stays unchanged): starting from
  `sun_pulse_tint_eased(t)` multiplied by `sun_glare_flicker(t)` (slow
  warm pulse plus uniform flicker brightness) it adds
  `k = SUN_GLARE_WARM_AMP * s`
  (`SUN_GLARE_WARM_AMP = 0.12`) with `s = 0.5 + 0.5 * sin(t *
  SUN_GLARE_FLICKER_RAD_PER_S)` (0 at flicker trough, 1 at crest), split
  `[1.0, 0.5, 0.15]` across red/green/blue so red gains +0.12, green +0.06
  and blue +0.018 at crest with no boost at trough (trough equals the base
  `sun_pulse_tint_eased(t) * sun_glare_flicker(t)` exactly); non-finite
  time returns exact `SUN_TINT_NEUTRAL_RGB` (neutral fallback, no warm
  boost), each channel
  stays bounded between base and base + `SUN_GLARE_WARM_AMP * [1.0, 0.5,
  0.15]` (roughly up to 1.228 red, 1.157 green, 1.115 blue at crest),
  always finite positive and deterministic; the additive warm shift is
  periodic at the flicker period `TAU / 4.3` (~1.46 s) while the full tint
  also carries the slower 0.8 rad/s warm pulse so the full tint is not
  flicker-periodic; wired in `pulse_sun_disc` as `let tint =
  sun_glare_warm_tint_at_eased(t);` with `let scale =
  Vec3::splat(sun_pulse_scale_at_eased(t));` (#1163; previously
  `sun_glare_warm_tint_at(t)` / `sun_pulse_scale_at(t)`), while the
  material write-if-changed and the legacy raw `sun_pulse_tint` /
  `sun_pulse_tint_at` / `sun_glare_flicker` / `sun_pulse_scale_at` /
  `sun_glare_warm_tint_at` helpers stay unchanged (dome + disc = 2 draw
  calls),
  sun-shaded voxel
  clouds plus a high translucent wispy cloud layer drifting at its own
  speed (its base alpha gently breathes between 72% and 100% at 0.6 rad/s
  and in sync its material tint also warms via `high_cloud_tint`, from
  neutral white `[1.0, 1.0, 1.0]` at the trough to subtle warm
  `[1.06, 1.01, 0.94]` at the crest, with non-finite time falling back to
  neutral white at full alpha, while the alpha breath, vertex
  colours/palettes, drift, sky dome and sun disc are untouched; the
  low cloud layer now breathes a slow warm sunset tint via `low_cloud_tint`
  (`breathe_low_clouds`), from neutral white `LOW_CLOUD_TINT_NEUTRAL_RGB`
  `[1.0, 1.0, 1.0]` at the trough to warm `LOW_CLOUD_TINT_WARM_RGB`
  `[1.05, 0.99, 0.90]` at the crest at
  `LOW_CLOUD_TINT_RAD_PER_S = 0.45` rad/s (~13.96 s cycle, slower than the
  high layer so the layers drift out of phase; non-finite time stays
  neutral), while the same layer's material alpha now also breathes in
  sync via the pure guarded `low_cloud_alpha(t)` helper between
  `LOW_CLOUD_BREATH_MIN_ALPHA = 0.90` at the neutral/cool tint trough and
  1.0 at the warm tint crest (`s = 0.5 + 0.5 * sin(t * 0.45)`, returns
  `0.90 + 0.10 * s`, same phase as `low_cloud_tint`; non-finite time ->
  1.0, always finite positive, bounded 0.90..=1.0, periodic `TAU / 0.45`
  ~13.96 s, deterministic), written together with the tint in
  `breathe_low_clouds` as `Color::srgba(tint[0], tint[1], tint[2], alpha)`
  and the shared material written only when changed (drift, float, gust,
  geometry, high layer alpha/tint, dome and sun disc unchanged), while
  both drifting cloud layers now ride a
  gentle sinusoidal wind gust via `cloud_drift_offset` (linear drift plus
  `gust_amp * sin(elapsed * gust_rate)`) and `cloud_drift_x` (same
  `% span - span * 0.5` wrap over the unchanged 320 m span; elapsed-0
  offset still -160 m; guards: non-finite inputs or non-finite/non-positive
  span -> 0.0; negative elapsed clamped to 0.0): low layer 0.4 m/s base +
  0.8 m amplitude at 0.25 rad/s -> instantaneous speed 0.2..0.6 m/s, high
  layer 0.75 m/s base + 1.2 m at 0.3 rad/s -> 0.39..1.11 m/s, both layers
  always drifting forward, wired in `drift_clouds`; mesh data, breath/tint
  phases and wrap span unchanged), and both cloud layers now also float
  gently up and down around their resting height (y = 2.0) via the pure
  guarded `cloud_float_y(t, amp, rate)` (`amp * sin(t * rate)`, non-finite
  `t`/`amp`/`rate` -> 0.0, bounded `[-|amp|, |amp|]`, periodic with
  `TAU / |rate|` and constant 0 when rate is 0): low layer +/- 0.5 m via
  `LOW_CLOUD_FLOAT_AMP_M = 0.5` at `LOW_CLOUD_FLOAT_RAD_PER_S = 0.22` rad/s
  (~28.6 s cycle), high layer +/- 0.85 m via `HIGH_CLOUD_FLOAT_AMP_M = 0.85`
  at `HIGH_CLOUD_FLOAT_RAD_PER_S = 0.18` rad/s (~34.9 s cycle), written in
  `drift_clouds` as `translation.y = 2.0 + float` alongside the existing x
  drift/gust offsets (`translation.x = centre_x + offset`) so the layers
  float out of step, and both layers now also sway gently in depth (z)
  around their spawn baseline `centre.z` via the pure guarded
  `cloud_sway_z(t, amp, rate)` = guarded `amp * cos(t * rate)` (non-finite
  `t`/`amp`/`rate` -> 0.0; starts at +amp at t=0, trough at `PI / |rate|`,
  quarter-cycle zeros, bounded `[-|amp|, |amp|]`, periodic `TAU / |rate|`,
  constant amp when rate is 0, deterministic): low layer +/- 0.35 m via
  `LOW_CLOUD_SWAY_AMP_M = 0.35` at `LOW_CLOUD_SWAY_RAD_PER_S = 0.17` rad/s
  (~37.0 s cycle), high layer +/- 0.55 m via `HIGH_CLOUD_SWAY_AMP_M = 0.55`
  at `HIGH_CLOUD_SWAY_RAD_PER_S = 0.21` rad/s (~29.9 s cycle); cosine is
  quarter-cycle out of phase with the sine `cloud_float_y` so the y float
  and z sway trace a soft ellipse, written in `drift_clouds` as
  `translation.z = centre_z + low_sway` / `translation.z = centre_z +
  high_sway` (with `centre_z` taken from the active grid dims z like
  `centre_x`, falling back to `ARENA_CENTER.z`) alongside the existing x
  drift/gust (`translation.x = centre_x + offset`) and y float writes;
  spawn transforms, breath/tints and wrap unchanged),
  High-only
  bloom/vignette, render-scale-tied CAS, baked per-vertex palette
  variation, a translucent cylindrical zone boundary wall that tracks
  the shrinking radius (live matches only, breathing gently between 88%
  and 100% opacity at 0.9 rad/s while you are inside it and pulsing more
  strongly between 65% and 100% at 5 rad/s while you are outside it, and
  shifting from electric blue to a warm orange-red danger tint while you
  are outside it via an HDR linear RGB multiplier [3.6, 0.75, 0.28] on
  the material base colour, so `ZONE_WALL_RGB * tint` = (0.90, 0.41, 0.28)
  linear; neutral white inside keeps the electric-blue look unchanged;
  the electric-blue <-> warm orange-red danger tint and the wall's shimmer
  alpha pulse both now cross-fade over ~0.25 s (raw blend stepped linearly
  at 4.0 blend-units/s, no overshoot; non-finite/negative dt or blend
  guarded) instead of snapping: the pulse strength blends between the
  gentle inside breath (min alpha 0.88 at 0.9 rad/s) and the stronger
  outside danger pulse (min alpha 0.65 at 5.0 rad/s) via
  `wall_shimmer_alpha_blend` using the same eased danger blend as the tint
  (out-of-range blend clamped, non-finite blend falling back to the inside
  breath, non-finite time constant 1.0), so tint and pulse transition
  together when crossing the zone boundary; since #1165 the runtime alpha
  instead uses `wall_shimmer_alpha_blend_eased(time.elapsed_secs(), danger)`
  (~line 926), which linearly interpolates the cubic-smoothstep-eased
  `wall_inside_pulse_eased(t)` and `wall_alpha_pulse_eased(t, true)` with
  the same guards and blend semantics (non-finite `t` -> 1.0, non-finite
  `blend` -> inside eased breath, clamp 0..=1, bounded [0.65, 1.0],
  `e = s*s*(3 - 2s)` on the clamped raw sine phase `s`, zero slope at
  crest/trough, matching the legacy pulses at crest/trough/midpoint
  crossings), while the legacy raw `wall_shimmer_alpha_blend`,
  `wall_alpha_pulse` and `wall_inside_pulse` helpers stay unchanged for
  compatibility/tests;
  the raw danger blend in the `Local<f32>` state is still stepped linearly
  each frame via `wall_danger_blend_step` at `ZONE_WALL_DANGER_FADE_PER_S`
  (4.0/s, step timing and target unchanged), and `update_zone_wall` now
  maps it through the documented public pure `wall_danger_blend_eased(blend)`
  (cubic smoothstep: non-finite blend -> 0.0, else `b = blend.clamp(0.0,
  1.0)` and returns `b * b * (3.0 - 2.0 * b)`): exact endpoints/clamping
  (0.0 or negative -> 0.0, 1.0 or above -> 1.0), monotone non-decreasing,
  bounded `0.0..=1.0`, finite, deterministic and symmetric about 0.5
  (`eased(0.25) = 0.15625`, `eased(0.5) = 0.5` equal to the identity,
  `eased(0.75) = 0.84375`), staying below the raw blend for `0 < b < 0.5`
  and above it for `0.5 < b < 1`, with zero slope at neutral and at full
  danger so the tint and pulse-strength crossfade eases in and out instead
  of stepping linearly; `update_zone_wall` computes
  `let danger = wall_danger_blend_eased(*blend);` right after the raw step
  and passes `danger` to both
  `wall_shimmer_alpha_blend_eased(time.elapsed_secs(), danger)` (#1165,
  was `wall_shimmer_alpha_blend`) and (since #1183)
  `wall_base_color_flash_breath_eased(danger, alpha, flash,
  time.elapsed_secs())`, so tint and pulse still transition
  together, while hidden-wall handling, height breath, flash timers,
  transform writes and material change checks are untouched and the legacy
  linear helpers (`wall_danger_blend_step`, `wall_tint_rgb_blend`,
  `wall_tint_breath_scale`, `wall_shimmer_alpha_blend`,
  `wall_base_color_flash_breath`, ...) keep their bodies and signatures
  unchanged (the legacy raw pulse helpers `wall_alpha_pulse` /
  `wall_inside_pulse` also stay unchanged);
  while the wall is shown and the zone radius shrinks (a decrease beyond
  `ZONE_WALL_CLOSE_EPS_M = 1e-4` m between shown frames),
  `update_zone_wall` tops up a 0.6 s (`ZONE_WALL_CLOSE_FLASH_S`)
  countdown and `wall_close_flash_eased(timer)` drives a brightness boost
  of `ZONE_WALL_CLOSE_FLASH_AMP = 0.45` eased through the smoothstep
  `t = (timer / S).clamp(0, 1)`, `t * t * (3 - 2 * t)` (`0.0` for
  non-positive/non-finite timer; full peak at `timer >= S`, zero slope at
  both ends so the flash holds near its peak briefly then eases smoothly
  to 0: t=0.25 -> 0.15625*AMP below linear, t=0.5 -> 0.5*AMP, t=0.75 ->
  0.84375*AMP above linear; bounded 0..=AMP, non-decreasing with timer,
  finite, deterministic), and `wall_tint_rgb_flash` /
  `wall_base_color_flash` multiply the linear RGB tint by `1.0 + flash`
  on top of the neutral/danger blend (HDR brightening composing with
  both the electric-blue inside and the warm danger tint, flash clamped
  to 0..=0.45, non-finite flash -> no flash) while alpha, the shimmer
  pulse, the danger blend ease, visibility and wrap stay unchanged; the
  flash stays at peak while the radius keeps shrinking and decays over
  0.6 s after shrinking stops, hidden walls reset the radius tracking and
  timer (the first shown frame never flashes), and at flash 0 the colour
  equals `wall_base_color_blend`,
  and crossing from inside the zone to outside it while the wall is shown
  now fires a separate one-shot boundary-breach flash:
  `wall_breach_edge(prev_outside, outside)` detects the inside-to-outside
  edge (`Some(false)` -> `true`, so the first shown frame or the frame
  after the wall was hidden never fires), `wall_breach_flash_eased(timer)`
  maps the `ZONE_WALL_BREACH_FLASH_S = 0.45` s countdown through the same
  smoothstep `t * t * (3 - 2 * t)` from `ZONE_WALL_BREACH_FLASH_AMP = 0.35`
  (kept below the closing-flash peak) to 0.0 (same guards: 0.0 for
  non-positive/non-finite timer, full peak at `timer >= S`, bounded
  0..=AMP, non-decreasing with timer, finite, deterministic), and
  `wall_flash_combined(close_flash, breach_flash)` takes the larger of the
  closing and breach flashes (each clamped to
  0.0..=ZONE_WALL_CLOSE_FLASH_AMP = 0.45, non-finite -> 0.0), wired in
  `update_zone_wall` as
  `let flash = wall_flash_combined(wall_close_flash_eased(*close_timer), wall_breach_flash_eased(*breach_timer));`
  with unchanged `last_outside` / `breach_timer` locals (armed on
  the edge, decayed by dt, both reset while hidden) before
  `wall_base_color_flash`, so both flashes compose without exceeding the
  existing brightness clamp; timer top-up/decay, danger blend, alpha,
  height breath, pulse, visibility and colour helpers are unchanged,
  the legacy linear `wall_close_flash` / `wall_breach_flash` curves stay
  unchanged for compatibility and tests (`#[allow(dead_code)]`), and
  while the player is outside the zone
  the danger tint rgb now also breathes at the outside pulse rate via
  `wall_tint_breath_scale(t, blend)` = `1.0 +
  ZONE_WALL_DANGER_TINT_BREATH_AMP * blend.clamp(0, 1) * sin(t *
  ZONE_WALL_PULSE_RAD_PER_S)` (`ZONE_WALL_DANGER_TINT_BREATH_AMP = 0.08`,
  kept well below `ZONE_WALL_CLOSE_FLASH_AMP`, so 0.92x..=1.08x at full
  danger blend 1.0 at 5.0 rad/s; non-finite time -> 1.0, non-finite blend
  -> 0.0, and exactly 1.0 at blend 0.0 so the safe inside wall never
  shimmers in colour; always finite, bounded 1 - AMP..=1 + AMP, periodic
  with TAU/5.0), composed by `wall_tint_rgb_flash_breath(blend, flash, t)`
  (scales the unchanged `wall_tint_rgb_flash(blend, flash)` tint per channel)
  and `wall_base_color_flash_breath(blend, alpha, flash, t)` (same alpha
  guards as `wall_base_color_flash`, so only rgb breathes); since #1183 the
  runtime uses the cubic-smoothstep-eased `wall_tint_breath_scale_eased(t,
  blend)`, `wall_tint_rgb_flash_breath_eased(blend, flash, t)` and
  `wall_base_color_flash_breath_eased(blend, alpha, flash, t)` helpers (see
  the #1183 entry above), wired in `update_zone_wall`'s `want` expression as
  `wall_base_color_flash_breath_eased(danger, alpha, flash,
  time.elapsed_secs())`, while the legacy raw helpers stay unchanged for
  compatibility and tests (`#[allow(dead_code)]`);
  with non-finite time or blend 0.0 the breath helpers equal their
  unchanged base helpers exactly, and the existing closing/breach flash,
  tint blend, alpha pulse, transforms, visibility and `wall_base_color_flash`
  helpers stay unchanged (`wall_base_color_flash` now carries
  `#[allow(dead_code)]` as a compatibility/test endpoint), while the
  wall's vertical scale now gently breathes via the pure guarded
  `zone_wall_height_breath(t)` helper (`ZONE_WALL_HEIGHT_BREATH_AMP =
  0.012`, `ZONE_WALL_HEIGHT_BREATH_RAD_PER_S = 1.7`; `1.0 + 0.012 *
  sin(t * 1.7)`, oscillating 0.988..=1.012 = +/-0.48 m over the 40 m
  wall, non-finite time -> 1.0, finite positive, periodic `TAU / 1.7`
  ~3.7 s, deterministic); since #1183 the runtime uses the
  cubic-smoothstep-eased `zone_wall_height_breath_eased(t)` helper (see the
  #1183 entry above) multiplied onto `transform.scale.y` in
  `update_zone_wall` with `scale.x`/`scale.z` kept bit-exact to the
  server zone radius (horizontal boundary unchanged) and
  colour/flash/blend/alpha/timers unchanged, while geometry, visibility
  and the top-to-ground fade are unchanged),
  floating weapon crates over floor loot tinted per weapon with
  glowing additive marker beams above them (each weapon's beam now
  scales per weapon: sniper 1.35x tall / 1.15x wide, LMG 1.2x tall /
  1.1x wide, shotgun 1.1x tall / 1.15x wide, rifle/unknown 1.0x baseline,
  SMG 0.85x tall / 0.9x wide, with the beam centre raised so its base
  stays just above the crate, and beams stay centred on their steady beacon
  height rather than following the crate's bob (plus the gentle float below);
  the crate
  hover-bob amplitude now scales per weapon (sniper 1.25, LMG 1.15,
  shotgun 1.1, SMG 0.85, rifle/unknown 1.0, so the 0.06 m base bob peaks
  at 0.075 m for the sniper and non-finite time/phase rests at the
  anchor, with bob crest/floor/beam clearance pinned) and the crate Y
  hover-spin rate now also scales per weapon via `loot_spin_y_for` /
  `loot_spin_weapon_scale` (sniper 0.8, LMG 0.9, shotgun 0.95, SMG 1.25,
  rifle/unknown 1.0, so heavy weapons turn slowly and the SMG spins
  noticeably faster, with non-finite time/phase returning 0.0 and the
  rifle identical to `loot_spin_y`), while bob amplitude, beam scaling,
  highlight lift/scale, wobble, materials and pooling stay unchanged;
  the nearest crate inside
  pickup range scales up 1.18x and its beacon beam widens to 1.6x to
  highlight it, with that highlight widening and breathe multiplied on
  top of the weapon's base beam scale, and both pulse gently by +-8% at
  4 rad/s; in sync with that pulse the highlighted crate AND its marker
  beam also rise together by a subtle breathing hover lift (0.04 m
  half-amplitude, 0..0.08 m, same sine phase as the scale pulse, peaking
  at the top of the breath) while non-highlighted crates and beams keep
  zero lift and the beam still ignores the crate's walk bob; the highlighted
  crate and its marker beam breathe per weapon via the
  cubic-smoothstep-eased `loot_highlight_pulse_for_eased` (since #1170; zero
  slope at crest and trough, matching the legacy raw `loot_highlight_pulse_for`
  at crests/troughs/crossings), which scales the pulse rate by
  `loot_highlight_rate_scale` (sniper 0.7, lmg 0.85, shotgun 0.9, smg 1.3,
  rifle/unknown/empty 1.0) and the amplitude by `loot_highlight_amp_scale`
  (sniper 1.25, shotgun 1.15, lmg 1.1, smg 0.8, rifle/unknown/empty 1.0),
  bounded by `LOOT_HIGHLIGHT_RATE_SCALE_MIN/MAX` (0.6/1.4) and
  `LOOT_HIGHLIGHT_AMP_SCALE_MIN/MAX` (0.7/1.3), so heavy weapons breathe
  slower and deeper while the SMG breathes quicker and shallower;
  weapon-aware crate scale `loot_highlight_scale_for`, hover lift
  `loot_highlight_lift_for` and beam scale `loot_highlight_beam_scale_for`
  (combined with `loot_beam_weapon_scale` in `loot_beam_scale_for`) define the
  per-weapon curves, with `update_loot_visuals` since #1170 wiring their eased
  counterparts `loot_highlight_lift_for_eased`,
  `loot_highlight_scale_for_eased` and `loot_highlight_beam_scale_for_eased`
  to `item.weapon_id` (legacy `loot_highlight_*_for` helpers unchanged for
  compatibility and tests), while
  rifle/unknown/empty ids reproduce the original non-weapon helpers
  (`loot_highlight_pulse`, `loot_highlight_lift`, `loot_highlight_scale_at`,
  `loot_highlight_beam_scale_at`) exactly, non-highlighted slots stay at
  scale 1.0 with zero lift and unit highlight beam, non-finite time yields
  the static bases (`LOOT_HIGHLIGHT_LIFT_M`, `LOOT_HIGHLIGHT_SCALE`,
  `LOOT_HIGHLIGHT_BEAM_SCALE`), and the old non-weapon helpers keep their
  semantics; every visible loot beacon also
  carries a gentle per-slot
  shimmer via `loot_beam_shimmer(t, phase)` = `1.0 + 0.06 * sin(t * 2.6 +
  phase)` (`LOOT_BEAM_SHIMMER_AMP = 0.06`,
  `LOOT_BEAM_SHIMMER_RATE_RAD_PER_S = 2.6`), returning exactly 1.0 for
  non-finite time or phase, bounded 0.94..=1.06, positive and periodic with
  period ~2.4 s, and each weapon class now also scales the shimmer tempo via
  `loot_beam_shimmer_rate_scale(weapon_id)` (sniper 0.8, shotgun 0.85, lmg
  0.9, smg 1.3, rifle/unknown/empty 1.0; bounds
  `LOOT_BEAM_SHIMMER_RATE_SCALE_MIN = 0.8`,
  `LOOT_BEAM_SHIMMER_RATE_SCALE_MAX = 1.3`) through
  `loot_beam_shimmer_for(weapon_id, t, phase)` =
  `loot_beam_shimmer(t * rate_scale, phase)`, wired in `update_loot_visuals`
  as `loot_highlight_beam_scale_for_eased(&item.weapon_id, highlighted, t) *
  loot_beam_weapon_scale(&item.weapon_id) *
  Vec3::splat(loot_beam_shimmer_for(&item.weapon_id, t, phase))` (was
  `loot_beam_scale_for(...)` before #1170; shimmer composition unchanged)
  with the per-slot `phase = slot_index * 0.9` so neighbouring beacons shimmer
  out of step and heavy beacons shimmer a little slower while the SMG's
  quicker; rifle/unknown/empty ids reproduce `loot_beam_shimmer(t, phase)`
  exactly, non-finite time/phase still return 1.0 and the multiplier stays
  bounded 0.94..=1.06, layered uniformly across X/Y/Z on top of the per-weapon
  base beacon scale and the highlighted-slot breathing, while beam
  position/height centring, crate transforms, highlight
  lift/bob/spin/wobble, the `loot_beam_shimmer` helper body/signature and the
  other existing helpers stay unchanged; every visible marker beam also drifts
  gently vertically around its steady centre via pure guarded
  `loot_beam_float(t, phase)` = `(t * 0.9 + phase).sin() * 0.04`
  (`LOOT_BEAM_FLOAT_AMP_M = 0.04` m, `LOOT_BEAM_FLOAT_RATE_RAD_PER_S = 0.9`
  rad/s, ~6.98 s period) and its per-weapon form
  `loot_beam_float_for(t, phase, weapon_id)` = `loot_beam_float(t, phase) *
  loot_beam_weapon_scale(weapon_id).y` (sniper 1.35, lmg 1.2, shotgun 1.1,
  smg 0.85, rifle/unknown/empty 1.0, so tall heavy beacons drift a little
  more and the SMG less), returning exactly 0.0 (steady centre) for
  non-finite time or phase, bounded +-0.04 m (weapon-scaled up to +-0.054 m
  for the sniper), finite and deterministic, layered in `update_loot_visuals`
  on top of the steady beam centre and highlighted lift as
  `loot_beam_center_y_for(anchor.y, &item.weapon_id) + lift +
  loot_beam_float_for(t, phase, &item.weapon_id)` with per-slot
  `phase = i as f32 * 0.9`, while the steady beam centre helpers still return
  the centre only and crate bob/spin/wobble, highlight lift/scale, beam
  shimmer scale, material swap and visibility stay unchanged; hovering crates
  also wobble gently by up to ~4 degrees per axis at 1.3 rad/s via a
  two-axis phase-shifted tilt composed after the Y spin, and that wobble
  amplitude now scales per weapon via `loot_wobble_for(t, phase, weapon_id)` /
  `loot_wobble_weapon_scale` (sniper 0.8, LMG 0.9, shotgun 0.95, SMG 1.25,
  rifle and unknown/empty ids 1.0), so heavy weapons wobble calmer and the
  SMG wobbles livelier; wired into the `update_loot_visuals` crate tilt,
  non-finite time/phase still return (0, 0), rifle/unknown/empty ids
  reproduce `loot_wobble` exactly, per-weapon bounds are
  `LOOT_WOBBLE_AMP_RAD * scale` on X and `LOOT_WOBBLE_AMP_RAD * 0.7 * scale`
  on Z, while `loot_wobble` itself, bob, spin, beam, highlight breath and
  pooling stay unchanged), and the nearest in-range (highlighted) crate's
  hover wobble tilt amplitude is also boosted by
  `LOOT_HIGHLIGHT_WOBBLE_SCALE = 1.35` via
  `loot_highlight_wobble_scale(highlighted)` (1.35x when highlighted,
  exactly 1.0x for all other slots; always finite, positive, bounded
  `[1.0, 1.35]` and deterministic), wired in `update_loot_visuals` as
  `let wobble_scale = loot_highlight_wobble_scale(highlighted);`
  multiplying both `tilt_x` and `tilt_z` from `loot_wobble_for(t, phase,
  &item.weapon_id)` before the unchanged rotation composition
  `Quat::from_rotation_y(...) * Quat::from_rotation_x(tilt_x) *
  Quat::from_rotation_z(tilt_z)`, with the per-weapon wobble scale
  composing underneath so heavy crates stay calmer than the SMG while the
  crate the `[E]` prompt would pick up rocks 35% livelier than its own
  baseline, and spin angle, bob/hover, highlight lift, highlight scale
  pulse, beam pulse/shimmer/float, materials, visibility and the hidden
  branch stay unchanged, and drifting warm dust motes
  around the camera in live matches (one merged additive mesh rewritten
  per frame, twinkling gently between 65% and 100% opacity at 1.7 rad/s
  with a fixed per-index phase, cubic-smoothstep-eased since #1168 so the
  breath has zero slope at its crest and trough, each mote's cube edge also
  twinkling in
  step with its alpha from 80% of its edge at the twinkle trough to 100%
  at the crest via `mote_size_scale` / `MOTE_SIZE_TWINKLE_MIN = 0.8`
  (non-finite time rests at full size), each mote also layering a gentle
  per-mote Lissajous sway on top of the shared linear drift via
  `mote_sway(index, t)` with amplitude `MOTE_SWAY_AMP_M = 0.12` m on X/Z
  and 60% (`MOTE_SWAY_Y_SCALE = 0.6`) on Y at
  `MOTE_SWAY_RATE_RAD_PER_S = 0.5` rad/s, per-index phases from SplitMix64
  `hash_unit` (salts 0x55_00/0x56_00/0x57_00) and non-finite time
  contributing zero, added in `mote_position` before the existing box
  wrap/fade so the dust meanders instead of sliding in parallel lines
  while wrap, fade, twinkle, size twinkle, colour and the single pooled
  mesh stay unchanged, and all motes now also share one slow wind-gust offset
  via `mote_gust(t)` = `Vec3::new(p.sin(), (p * 2.0 + 0.7).sin() * 0.25,
  (p * 3.0 + 1.9).sin() * 0.35) * 0.22` with `p = t * 0.32`
  (`MOTE_GUST_AMP_M = 0.22`, `MOTE_GUST_Y_FACTOR = 0.25`,
  `MOTE_GUST_Z_FACTOR = 0.35`, `MOTE_GUST_RAD_PER_S = 0.32` rad/s, ~19.6 s
  cycle), zero for non-finite time and bounded to 0.22 m X, 0.055 m Y and
  0.077 m Z, layered into `mote_position` after drift and per-mote sway and
  before wrapping so the whole dust cloud surges gently together, with
  per-mote sway/twinkle/tint and the mesh build unchanged, and each mote's
  linear drift term is now scaled uniformly along `MOTE_DRIFT_MPS` by a
  deterministic per-index factor from `mote_drift_scale(index)` in
  `[MOTE_DRIFT_SCALE_MIN, MOTE_DRIFT_SCALE_MAX]` (0.75..=1.25, hashed from
  the index via SplitMix64 `hash_unit` with salt `0x44_52_49_46`), so
  neighbouring motes slide past one another gradually instead of holding
  formation; the legacy `mote_position_at(index, camera, t)` layers the
  per-mote drift scale with the constant-tempo sway while base
  `mote_position` keeps the constant 1.0 drift for compatibility and tests,
  and per-mote sway, shared gust, wrap, fade, twinkle/size/tint and
  non-finite guards stay unchanged, while each mote still carries a fixed
  deterministic colour temperature interpolated from pale cool blue-white
  `[0.82, 0.93, 1.0]` to warm sunlit gold `[1.0, 0.95, 0.78]` via the
  per-index hash `mote_color`, still combined with fade + twinkle and
  live-match-only visibility; on live frames that tint also breathes gently
  in step with the twinkle via `mote_tint_at(index, t)` with
  `MOTE_TINT_COOL_PULL = 0.30` / `MOTE_TINT_WARM_PULL = 0.25`: non-finite
  time returns the fixed `mote_color(index)` base tint, otherwise the twinkle
  factor (from the `MOTE_TWINKLE_MIN` trough to 1.0 crest) drives a convex
  blend pulling each channel toward `MOTE_COOL_RGB` at the trough and
  `MOTE_WARM_RGB` at the crest while preserving the per-index base variation,
  `update_motes` uses it for the per-frame vertex colours while
  `build_motes_mesh` keeps the fixed base colours, channels stay in 0..=1,
  and sway/wrap/fade/size twinkle/pooling stay unchanged), and each mote
  now also shimmers at its own deterministic tempo: `mote_twinkle_rate_scale(index)`
  hashes the index (SplitMix64 `hash_unit` with salt
  `MOTE_TWINKLE_RATE_SALT = 0x54_01`) into
  `[MOTE_TWINKLE_RATE_SCALE_MIN, MOTE_TWINKLE_RATE_SCALE_MAX]` (0.75..=1.3x
  of `MOTE_TWINKLE_RATE = 1.7` rad/s, ~1.275..=2.21 rad/s), so neighbouring
  motes vary in pace as well as phase; pure `mote_twinkle_tempo(index, t)`
  returns 1.0 for non-finite `t` and otherwise keeps the `mote_twinkle`
  shape at the scaled rate with the same phase
  `hash_unit(index, 0x54_00) * TAU`, bounded 0.65..=1.0 and periodic with
  per-mote period `TAU / (1.7 * scale)`; pure `mote_size_scale_tempo(index, t)`
  maps that tempo twinkle from `MOTE_TWINKLE_MIN` to 1.0 onto
  `[MOTE_SIZE_TWINKLE_MIN, 1.0]` (0.8..=1.0, non-finite `t` returns 1.0)
  and pure `mote_tint_tempo(index, t)` drives the same warm/cool breath as
  `mote_tint_at` from the tempo twinkle (non-finite `t` returns the exact
  base `mote_color(index)` tint, channels stay 0..=1), so alpha, cube size
  and colour breathe in step at each mote's own tempo; `update_motes` now
  uses the cubic-smoothstep-eased `mote_twinkle_tempo_eased` for alpha
  (`e = s*s*(3 - 2s)` on the clamped raw phase `s`, zero slope at crest and
  trough), `mote_size_scale_tempo_eased` for size and `mote_tint_tempo_eased`
  for tints (#1168), while the raw tempo helpers `mote_twinkle_tempo`,
  `mote_size_scale_tempo` and `mote_tint_tempo` and the legacy base-tempo
  `mote_twinkle`, `mote_size_scale` and `mote_tint_at` stay unchanged for
  compatibility and tests (now `#[allow(dead_code)]`), and legacy
  drift/position helpers and
  the pooled mesh build stay unchanged, and each mote now also sways at its
  own deterministic tempo: pure `mote_sway_rate_scale(index)` hashes the
  index (SplitMix64 `hash_unit` with salt `0x53_57_41_59`) into
  `[MOTE_SWAY_RATE_SCALE_MIN, MOTE_SWAY_RATE_SCALE_MAX]` (0.75..=1.3x of
  `MOTE_SWAY_RATE_RAD_PER_S = 0.5` rad/s, 0.375..=0.65 rad/s), finite,
  bounded, deterministic and distinct per mote, so neighbouring motes
  meander at staggered rates instead of one shared tempo; pure
  `mote_sway_tempo(index, t)` returns `Vec3::ZERO` for non-finite `t` and
  otherwise evaluates the same Lissajous sway as `mote_sway` at angular rate
  `t * MOTE_SWAY_RATE_RAD_PER_S * scale`, with the same per-index SplitMix64
  phases (salts 0x55_00/0x56_00/0x57_00) and axis factors (0.8 Y, 1.1 Z),
  equivalently `mote_sway(index, t * mote_sway_rate_scale(index))`, bounded
  `|x|, |z| <= MOTE_SWAY_AMP_M` and `|y| <= MOTE_SWAY_AMP_M *
  MOTE_SWAY_Y_SCALE`, finite, deterministic and pure; the X harmonic repeats
  at `TAU / (MOTE_SWAY_RATE_RAD_PER_S * scale)` while the Y and Z harmonics
  run at 0.8x and 1.1x that rate (4/5 and 11/10), so the full vector repeats
  every ten X periods; the live `update_motes` path now calls
  `mote_position_tempo(index, camera, t)`, which shares a private
  `mote_position_with_sway` helper with `mote_position_with_drift` and
  layers drift scaled by `mote_drift_scale(index)`, the tempo sway and the
  shared `mote_gust(t)`, then wraps each axis into the camera-centred box
  and fades via `mote_alpha(dist)` (non-finite `camera` -> `Vec3::ZERO`,
  non-finite `t` -> 0), while legacy `mote_sway` (body unchanged),
  `mote_position` and `mote_position_at` (body unchanged, now
  `#[allow(dead_code)]`) keep bit-identical behavior for compatibility and
  tests). Combat VFX are
  pooled with a
  hard entity cap and zero runtime spawn: tracer/muzzle/impact/hit/
  death/grapple bursts, killing-blow hit pops last longer (0.24 s vs
  0.16 s), scale larger (1.0 vs 0.55 base), spin faster and burst 12 vs
  5 sparks (still scaled by effects density), hit-pop size and spark
  burst also scale per weapon (sniper 1.35x, shotgun 1.25x, LMG 1.15x,
  SMG 0.85x, rifle/unknown 1.0x), and the pop diamond's lifetime now also
  scales per weapon via `hit_pop_life_weapon_scale` (sniper 1.25, LMG 1.15,
  shotgun 1.1, SMG 0.85, rifle/unknown 1.0), so the 0.16 s hit / 0.24 s kill
  base lifetimes become e.g. 0.30 s for a sniper kill and 0.136 s for an SMG
  hit; the lifetime scale rides `HitPop.life_scale` /
  `VfxEvent::HitPop.life_scale` from `hit_pop_for`, the legacy `hit_pop`
  keeps neutral 1.0 size and life scales, and both scales clamp to 0.5..1.5
  with a non-finite fallback of 1.0, and the pop diamond's tumble spin now
  also scales per weapon via `hit_pop_spin_weapon_scale` (sniper 0.75, LMG
  0.85, shotgun 0.9, SMG 1.25, rifle/unknown 1.0) and
  `hit_pop_spin_rates_for` (kill base (2.2, 3.4) rad/s and hit base
  (1.2, 2.0) rad/s scaled on both axes, e.g. sniper kill (1.65, 2.55) and
  SMG hit (1.5, 2.5)), carried by the new `HitPop.spin_scale` /
  `VfxEvent::HitPop.spin_scale` field from `hit_pop_for` and sanitized to
  0.5..1.5 (non-finite fallback 1.0), with legacy `hit_pop` staying neutral
  at 1.0 while the kill/hit base spin rates, pop scale curve and pooling
  stay unchanged, and the pop diamond's cumulative tumble angle now eases
  along the cubic cumulative curve via pure guarded
  `hit_pop_tumble_angle_scale_eased(t01)` with `HIT_POP_TUMBLE_DECAY = 0.35`
  (non-finite `t01` returns 1.0; otherwise `t = t01.clamp(0.0, 1.0)` and it
  returns `1.0 - HIT_POP_TUMBLE_DECAY * t * t * (2.0 - t)`, i.e. ease-in
  `t^2 * (2 - t)`: `t01 <= 0` -> 1.0, `t01 >= 1` -> 0.65). Multiplying a
  `spin * age` angle by this factor gives the instantaneous spin-rate factor
  `1 - 2 * D * smoothstep(t)` (= `1 - 2D * (3 t^2 - 2 t^3)`): the rate starts
  at 1.0x with zero rate slope at spawn, passes through `1 - D` = 0.65x at
  the midpoint (same as the legacy linear midpoint rate), and ends at the
  same residual `1 - 2D` = 0.3x with zero rate slope at expiry (always
  positive so the tumble never reverses), while cumulative endpoints match
  legacy (`1.0` at t = 0, `0.65` at t = 1) so end orientation is unchanged
  and the eased multiplier stays at or above the legacy linear multiplier
  inside the window (holds spin speed early, sheds more late). Quarter/half/
  three-quarter/end values are 0.96171875 / 0.86875 / 0.75390625 / 0.65 vs
  legacy 0.9125 / 0.825 / 0.7375 / 0.65; bounded [0.65, 1.0], non-increasing,
  finite and deterministic. Wired in `update_vfx`'s hit-pop rotation block as
  `let angle_t = t * hit_pop_tumble_angle_scale_eased(t);` (t = normalized
  life `hp.age / life`) multiplied into both yaw and pitch spin angles
  (`Quat::from_euler(EulerRot::YXZ, angle_t * yaw * spin, angle_t * pitch *
  spin, 0.0)` in place of `t * yaw * spin` / `t * pitch * spin`), so a fresh
  hit pop spins fullest as it punches out and its tumble eases smoothly off
  with zero rate slope at spawn and expiry as it shrinks away; legacy linear
  `hit_pop_tumble_angle_scale` keeps its body/signature unchanged and is
  marked `#[allow(dead_code)]` as a compatibility/test curve; the pop
  diamond's scale also eases over its life along the cubic smoothstep
  time-warped pure guarded `hit_pop_scale_eased(killed, t)` helper right
  after legacy linear `hit_pop_scale`: non-finite `t` -> `0.0`, finite `t`
  clamped to `0.0..=1.0` (same guard/clamp as legacy), then smoothstep
  `s = t * t * (3.0 - 2.0 * t)` is fed to the same expand-and-shrink
  envelope `hit_pop_base_scale(killed) * (0.3 + 1.1 * s) * (1.0 - s * s).max(0.05)`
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
  to legacy; near start `t = 0.01` stays within `base * 0.3` and
  `base * 0.3 + 1e-3 * base`, near end `t = 0.99` within `base * 0.069` and
  `base * 0.07 + 1e-6` (zero slope at placement and floor settle), and at
  `t = 0.96` eased is `base * 0.069743` (below legacy `base * 0.1063`,
  already on the floor); the true curve minimum is at the floor boundary
  `s = sqrt(0.95)` (~0.974679) with `base * 0.068607`, so the 100-sample
  sweep bounds are `base * 0.068 ..= base * 0.64 + 1e-6`; kill-boost ratio
  `hit_pop_scale_eased(true, t) / hit_pop_scale_eased(false, t)` stays
  `1 / 0.55` within 1e-5 across `t` in `[0.0, 0.25, 0.5, 0.75, 1.0]`,
  always finite, positive and deterministic. Wired in `update_vfx`'s
  hit-pop loop as `let s = hit_pop_scale_eased(hp.killed, t) * pop_scale;`
  with `pop_scale = sanitize_impact_scale(hp.size_scale)`,
  `tf.scale = Vec3::splat(s.max(0.01))`, translation, eased tumble rotation
  `angle_t = t * hit_pop_tumble_angle_scale_eased(t)` and spin composition
  unchanged; legacy `hit_pop_scale` keeps its body/signature unchanged and
  is marked `#[allow(dead_code)]`, with module hit-pop docs,
  `VfxEvent::HitPop` and `fire_hit_pop` docs and the hit-pop loop comment
  updated, and tests `hit_pop_scale_eased_settles_smoothly` and
  `hit_pop_scale_eased_matches_legacy_at_ends_and_smoothsteps_interior`
  added (existing hit-pop tests pass unchanged; 1030 tests at merge: 1028
  baseline + 2); spin rates (`hit_pop_spin_rates`), spawn pop, rotation
  formula, per-weapon spin/life scales, spark counts and visibility stay
  unchanged, and the particle counts now also scale per
  weapon via
  `hit_pop_spark_count_for` (12 kill / 5 hit base sparks) and
  `impact_chip_count_for` (12 player / 8 world base chips): both multiply
  the base by `sanitize_impact_scale` of the per-weapon size scale
  (non-finite falls back to 1.0, clamped 0.5..1.5), round to nearest and
  floor at 1, so heavy weapons throw more chips and sparks while the SMG
  throws fewer, rifle/unknown/empty keep the historical counts exactly,
  and results are bounded 1..=18; `update_vfx` applies them before density
  scaling (chips for `ImpactBurst`, sparks for `HitPop`) while the
  size/speed scaling, `hit_pop_spark_base`, `hit_pop_spark_speed` and
  density behaviour stay unchanged, local and remote
  landing/footstep dust (local player strides emit the same ground dust
  puff as remote footsteps: 4 cubes while sprinting, 2 otherwise, +0.05 m
  above the stride position, driven from the existing `FootstepScheduler`
  stride cue with a shared `footstep_sprinting` > 6.0 m/s threshold helper;
  footstep audio, landing dust counts and slide dust are unchanged, and
  sprint stride puffs now also use a larger cube size scale via
  `footstep_dust_scale` (1.2 sprinting vs neutral 1.0 walking, constant
  `FOOTSTEP_SPRINT_DUST_SCALE`) through `dust_puff_scaled` for both local
  (`fixed_tick`) and remote (`update_remotes`) strides, so sprinting still
  kicks up double the cubes (4 vs 2) and slightly larger ones, with the 1.2
  scale surviving the 0.5..1.5 emit sanitization unchanged (non-finite
  fallback 1.0); landing puffs scale their cube size with fall speed via
  the cubic-smoothstep `landing_dust_scale_eased(prev_vy)`: non-finite input
  or `prev_vy > LANDING_DUST_MIN_VY` (-4.0) returns the neutral 1.0 (matching
  `landing_dust_count`'s zero-dust gate); otherwise `speed = (-prev_vy).min(
  LANDING_DUST_FULL_SPEED_MPS)` (12.0), `lo = -LANDING_DUST_MIN_VY` (4.0),
  `t = ((speed - lo) / (12.0 - lo)).clamp(0.0, 1.0)`, cubic smoothstep
  `s = t * t * (3.0 - 2.0 * t)`, returning `LANDING_DUST_MIN_SCALE` (0.85) +
  `(LANDING_DUST_MAX_SCALE` (1.45) - 0.85) * s. Endpoints and midpoint match
  the legacy linear `landing_dust_scale`: 0.85 at -4 m/s, 1.15 at -8 m/s,
  1.45 at -12 m/s and faster (including -40 m/s); gentle landings stay
  near the small size (0.87578125 at -5 m/s vs legacy 0.925; 0.94375 at
  -6 m/s vs legacy 1.0) while hard falls bloom to the full size late
  (1.35625 at -10 m/s vs legacy 1.3), with zero slope at both -4 and -12
  m/s thresholds, bounded 0.85..=1.45 and non-decreasing as the fall gets
  harder for real landings (finite, deterministic, pure). The scale rides
  the `DustPuff.size_scale` field through `dust_puff_scaled` for both local
  (`fixed_tick` landing edge: `landing_dust_scale_eased(local.prev_vy)`) and
  remote (`update_remotes`: `landing_dust_scale_eased(prev_vy)`) landings,
  sanitized to 0.5..1.5 with a non-finite fallback of 1.0, while landing
  counts, emit positions, footstep dust, camera dip and all other logic stay
  unchanged; walk strides, grapple/death dust and the loot-vanish puff stay
  on neutral `dust_puff` at 1.0, and the legacy linear `landing_dust_scale`
  keeps its body/signature unchanged with `#[allow(dead_code)]` as a
  compatibility/test curve), a pooled slide dust trail kicked up
  behind the player while sliding on the ground (a 2-particle puff every
  ~0.08 s, spawned 0.25 m behind along horizontal velocity, still
  density-scaled; each puff's cube size now also scales per equipped weapon
  via pure `slide_dust_scale(weapon_id)`: sniper 1.25, lmg 1.15, shotgun 1.1,
  smg 0.85, rifle/unknown/empty 1.0, matching `viewmodel_reload_scale` and
  always finite in [0.5, 1.5], wired in `fixed_tick` via `dust_puff_scaled`
  with `SLIDE_DUST_COUNT` and `slide_dust_scale(&local.weapon.id)` so heavy
  weapons kick up slightly bigger dust cubes behind the slide while the
  SMG's are smaller, with the cadence (`slide_dust_step`,
  `SLIDE_DUST_INTERVAL_S = 0.08`), count (`SLIDE_DUST_COUNT = 2`) and behind
  offset (`SLIDE_DUST_BEHIND_M = 0.25`) unchanged),
  muzzle
  smoke wisps as their own warm translucent particle kind (one per shot,
  rising and growing over a 0.7 s base lifetime, with the initial size also
  scaled per weapon: sniper 1.35x, shotgun 1.3x, LMG 1.15x, SMG 0.8x,
  rifle/unknown 1.0x default, sanitized and clamped to 0.5..1.5x; the
  wisp's lifetime now also scales per weapon via `muzzle_smoke_life_scale`:
  sniper 1.25, LMG 1.15, shotgun 1.1, SMG 0.85, rifle/unknown 1.0, so the
  0.7 s base becomes 0.875 s for the sniper and 0.595 s for the SMG, carried
  via the new `VfxEvent::MuzzleSmoke.life_scale` field from `muzzle_smoke_for`
  and sanitized to 0.5..1.5 at emit (non-finite falls back to 1.0), while the
  legacy `muzzle_smoke` stays neutral 1.0; the smoke plume velocity (upward
  rise and lateral drift) now also scales per weapon via
  `muzzle_smoke_plume_velocity(vel, size_scale)`: the sampled
  `MUZZLE_SMOKE_RISE` (0.55) / `MUZZLE_SMOKE_DRIFT` (0.25) velocity is
  multiplied component-wise by the sanitised per-weapon smoke size scale
  (sniper 1.35, shotgun 1.3, LMG 1.15, SMG 0.8, rifle/unknown 1.0;
  non-finite scale falls back to 1.0, clamped 0.5..1.5) so heavy guns' bigger
  puffs billow higher and wider while the SMG's tighter wisp rises more
  gently; scale 1.0 returns the sampled velocity exactly, non-finite velocity
  components yield `Vec3::ZERO`, and the sampled tumble spin now also scales
  per weapon via `muzzle_smoke_spin_scaled(spin, size_scale)` =
  `spin * sanitize_impact_scale(size_scale)` (any non-finite spin component
  yields `Vec3::ZERO`; non-finite scale falls back to 1.0 and finite scales
  clamp to 0.5..1.5; scale 1.0 returns `spin` exactly), wired in
  `emit_muzzle_smoke` so heavy guns' bigger puffs tumble a little more while
  the SMG's tighter wisp rolls less, and the wisps' cumulative tumble angle
  now eases along the cubic cumulative curve via pure guarded
  `muzzle_smoke_tumble_angle_scale_eased(t01)` with
  `MUZZLE_SMOKE_TUMBLE_DECAY = 0.45` (non-finite `t01` returns 1.0; otherwise
  `t = t01.clamp(0.0, 1.0)` and it returns `1.0 - MUZZLE_SMOKE_TUMBLE_DECAY *
  t * t * (2.0 - t)`, i.e. ease-in `t^2 * (2 - t)`: `t01 <= 0` -> 1.0,
  `t01 >= 1` -> 0.55). Multiplying a `spin * age` angle by this factor gives
  the instantaneous spin-rate factor `1 - 2 * D * smoothstep(t)`: the rate
  starts at 1.0x with zero rate slope at spawn, passes through `1 - D` = 0.55x
  at the midpoint (same as legacy), and ends at the same residual `1 - 2D` =
  0.1x with zero rate slope at expiry (always positive so the tumble never
  reverses), while cumulative endpoints match legacy (`1.0` at t = 0, `0.55`
  at t = 1) so end orientation is unchanged and the eased multiplier stays at
  or above the legacy linear curve inside the window (holds spin speed early,
  sheds more late). Quarter/half/three-quarter/end values are 0.95078125 /
  0.83125 / 0.68359375 / 0.55 vs legacy 0.8875 / 0.775 / 0.6625 / 0.55;
  bounded [0.55, 1.0], non-increasing, finite and deterministic. Wired in
  `update_vfx`'s `tumble_age` match as
  `ParticleKind::MuzzleSmoke => p.age *
  muzzle_smoke_tumble_angle_scale_eased(p.age / p.life)` while casings,
  chips, dust and hit pops keep their own eased helpers and sparks keep
  constant-rate `p.age` tumble, so fresh gun smoke rolls livelier off the
  muzzle and calms smoothly as it rises; legacy linear
  `muzzle_smoke_tumble_angle_scale` keeps its body/signature unchanged and
  is marked `#[allow(dead_code)]` as a compatibility/test curve, and smoke
  size, lifetime (`MUZZLE_SMOKE_LIFE_S`, `muzzle_smoke_life_scale`), plume
  velocity, rotation formula, spawn pop, particle params and other emitters
  remain unchanged, as do the one-wisp-per-shot rule and pooling; still one
  wisp per local shot and never density-scaled), pooled impact chip bursts
  scaling per weapon too
  (sniper 1.4x, shotgun 1.3x, LMG 1.15x, SMG 0.8x, rifle/unknown 1.0x), which scales
  chip size and throw speed (2.6 m/s baseline) while the dust puff's 3-cube
  size now also follows the per-weapon `size_scale` at half strength via
  `impact_dust_scale` / `IMPACT_DUST_SCALE_DAMP = 0.5`: `1.0 +
  (sanitize_impact_scale(size_scale) - 1.0) * 0.5`, bounded [0.75, 1.25]
  (sniper 1.4 -> 1.2, shotgun 1.3 -> 1.15, lmg 1.15 -> 1.075, smg 0.8 ->
  0.9), rifle/unknown/empty 1.0 stays exactly 1.0 and non-finite falls back
  to 1.0 (always finite, positive, deterministic); its 3-cube dust puff's
  launch speed now also follows the same damped per-weapon scale via
  `impact_dust_speed(size_scale)` = `IMPACT_DUST_BASE_SPEED *
  impact_dust_scale(size_scale)` with `IMPACT_DUST_BASE_SPEED = 0.8` m/s:
  rifle/unknown/empty exactly 0.8, non-finite fallback 0.8, bounded
  0.6..=1.0 (sniper 0.96, shotgun 0.92, lmg 0.86, smg 0.72), wired in
  the `VfxEvent::ImpactBurst` dust emit alongside the dust size scale,
  while its dust count (3, density-scaled) stays unchanged and chip
  count/speed/size and all other VFX emitters stay unchanged; chip/dust
  counts remain density-scaled (remote-fire bursts keep the neutral 1.0x
  scale; scales clamp to 0.5..1.5x with non-finite values falling back to
  1.0x), a sparkle burst where picked-up loot vanishes, ejected
  brass shell casings on local fire (ejection velocity scales per weapon:
  sniper 1.35x, shotgun 1.25x, LMG 1.1x, rifle 1.0x default, SMG 0.8x,
  while the spawn offset stays the same; the ejected casing mesh size also
  scales per weapon: sniper 1.35x, shotgun 1.3x, LMG 1.15x, SMG 0.85x,
  rifle/unknown 1.0x, clamped 0.5..1.5 with a non-finite fallback of 1.0;
  casing tumble spin also scales with that same per-weapon `size_scale`
  multiplier (base spin 5.5/3.0/7.5 rad/s per axis, clamped 0.5..1.5 with
  a non-finite fallback of 1.0), and the casing's cumulative tumble angle
  now eases along the cubic cumulative curve via pure guarded
  `casing_tumble_angle_scale_eased(t01)` with `CASING_TUMBLE_DECAY = 0.35`
  (non-finite `t01` returns 1.0; otherwise `t = t01.clamp(0.0, 1.0)` and it
  returns `1.0 - CASING_TUMBLE_DECAY * t * t * (2.0 - t)`, i.e. ease-in
  `t^2 * (2 - t)`: `t01 <= 0` -> 1.0, `t01 >= 1` -> 0.65). Multiplying a
  `spin * age` angle by this factor gives the instantaneous spin-rate factor
  `1 - 2 * D * smoothstep(t)`: the rate starts at 1.0x with zero rate slope
  at spawn, passes through `1 - D` = 0.65x at the midpoint (same as legacy),
  and ends at the same residual `1 - 2D` = 0.3x with zero rate slope at
  expiry (always positive so the tumble never reverses), while cumulative
  endpoints match legacy (`1.0` at t = 0, `0.65` at t = 1) so end orientation
  is unchanged and the eased multiplier stays at or above the legacy linear
  curve inside the window (holds spin speed early, sheds more late).
  Quarter/half/three-quarter/end values are 0.96171875 / 0.86875 /
  0.75390625 / 0.65 vs legacy 0.9125 / 0.825 / 0.7375 / 0.65; bounded
  [0.65, 1.0], non-increasing, finite and deterministic. Wired in
  `update_vfx`'s `tumble_age` match as
  `ParticleKind::Casing => p.age * casing_tumble_angle_scale_eased(p.age /
  p.life)` while muzzle smoke, chips and dust keep their own eased arms and
  sparks keep constant-rate `p.age` tumble, so brass holds its spin early and
  settles smoothly into a slower roll with zero rate slope at spawn and
  expiry; legacy linear `casing_tumble_angle_scale` keeps its body/signature
  unchanged and is marked `#[allow(dead_code)]` as a compatibility/test
  curve, and the rotation formula, spawn pop, scale and visibility stay
  unchanged, and the ejected casing lifetime also
  scales per weapon via `casing_life_scale` (sniper 1.25x, LMG 1.15x,
  shotgun 1.1x, SMG 0.85x, rifle/unknown 1.0x, so the 0.9 s base lifetime
  becomes 1.125 s for the sniper and 0.765 s for the SMG), carried in the
  new `VfxEvent::Casing.life_scale` field from `casing_for` and sanitized
  at emit to 0.5..1.5 with a non-finite fallback of 1.0, while the legacy
  `casing` queue stays neutral 1.0 and casing size, tumble spin, ejection
  velocity/offset, pool recycling and the one-casing-per-shot
  non-density-scaled rule stay unchanged), and bullet-impact scorch decals
  aligned to the hit surface normal, each with a random in-plane spin
  and +-15% size jitter so repeated hits on the same wall do not look
  stamped; scorch decal size also scales per weapon (sniper 1.35x,
  shotgun 1.3x, LMG 1.15x, SMG 0.85x, rifle/unknown 1.0x), clamped to
  0.5..1.5 with a non-finite fallback of 1.0, still one decal per world
  hit and never density-scaled (remote-fire decals keep the neutral 1.0x
  scale); scorch decals hold full size for 10 s, then melt out on an
  eased curve over 2 s (12 s lifetime) and hide, and scorch-mark lifetime
  also scales per weapon via `decal_life_scale` (sniper 1.25x, LMG 1.15x,
  shotgun 1.1x, SMG 0.85x, rifle/unknown 1.0x): both hold and fade windows
  scale, so the 10 s hold + 2 s fade base becomes 12.5 s + 2.5 s = 15 s
  total for the sniper and 8.5 s + 1.7 s = 10.2 s total for the SMG;
  the scale is carried in the new `VfxEvent::ImpactDecal.life_scale`
  field from `impact_decal_for` and sanitized to 0.5..1.5 at placement
  (non-finite falls back to 1.0). The fade-out now uses the pure guarded
  `decal_fade_scale_scaled_eased(age, life_scale)` helper: same sanitized
  hold/fade windows (`DECAL_HOLD_S * b` = 10 * b s and `DECAL_FADE_S * b`
  = 2 * b s with `b = sanitize_impact_scale(life_scale)`, non-finite ->
  1.0, finite clamp 0.5..1.5); non-finite `age` returns 0.0, `age <=
  hold` returns 1.0, `age >= hold + fade` returns 0.0, and during the
  fade the remaining scale follows `1.0 - t^2` with `t = ((age - hold) /
  fade).clamp(0.0, 1.0)`: decals linger near full size right after the
  hold (`t = 0.5` -> 0.75) then melt away faster toward the end (`t =
  0.75` -> 0.4375), staying at or above the legacy linear curve
  throughout the fade with the same endpoints (1.0 at hold, 0.0 at end of
  fade); bounded 0..=1, non-increasing with age, finite and deterministic.
  Legacy `decal_fade_scale_scaled` (matching base `decal_fade_scale`
  exactly at scale 1.0) and `decal_fade_scale` keep their linear bodies
  unchanged and are now marked `#[allow(dead_code)]` as legacy curves kept
  for compatibility and tests, while legacy
  `impact_decal` stays neutral 1.0 and decal size scale,
  jitter/spin/placement, the one-decal-per-hit rule and pooling stay
  unchanged; each freshly placed scorch decal also plays a brief one-shot
  spawn pop that eases out quadratically via `decal_spawn_pop_eased(age)`
  (`1.0 + 0.25 * (1 - t)^2` with `t = (age / DECAL_SPAWN_POP_S).clamp(0, 1)`,
  amplitude `DECAL_SPAWN_POP_AMP = 0.25`, window `DECAL_SPAWN_POP_S = 0.08`
  s): 1.25x at placement (`age <= 0.0`) settling to 1.0x over 0.08 s with
  zero slope at the window end, a faster initial settle than the legacy
  linear curve (equal at the endpoints and between 1.0 and the linear curve
  inside the window; quarter-phase values 1.140625, 1.0625, 1.015625), and
  1.0 for non-finite `age` or at/after the window, bounded 1.0..=1.25,
  non-increasing as age grows, finite and deterministic. Wired in
  `update_vfx`'s decal loop via `let s =
  decal_fade_scale_scaled_eased(d.age, d.life_scale);` for both hiding
  (`s <= 0.0`) and scale `tf.scale = Vec3::splat(d.base_scale * s *
  decal_spawn_pop_eased(d.age))`, so impacts stamp in with a quick pop
  before settling to their jittered full size, holding, then melting along
  the eased curve; fade ease, placement, pooling and hiding are unchanged,
  legacy linear `decal_spawn_pop(age)` keeps its body and is marked
  `#[allow(dead_code)]` for compatibility and tests, and the legacy linear
  fade helpers are kept unchanged (with `#[allow(dead_code)]`) for
  compatibility and tests. Each freshly placed scorch decal also twists
  in-plane as it appears: it starts rotated by an extra
  `DECAL_SPAWN_SPIN_AMP_RAD = 0.55` rad (~31.5 degrees) about its local +Y
  (the surface normal after `decal_orientation`, so the quad stays flush on
  the wall) and the residual offset eases out via the pure guarded
  `decal_spawn_spin_eased(age)` helper: non-finite `age` or `age >=
  DECAL_SPAWN_POP_S` (0.08 s) -> exactly `0.0`; `age <= 0.0` -> exactly
  `0.55`; else `t = (age / 0.08).clamp(0.0, 1.0)`, `s = t * t * (3.0 - 2.0 *
  t)` (cubic smoothstep) and returns `0.55 * (1.0 - s)` - the twist holds
  near full briefly then settles softly to rest, with zero angular slope at
  both placement and window end and in sync with `decal_spawn_pop_eased`.
  Values: `age <= 0` (`0.0`, `-0.05`) -> 0.55; `age = 0.02` (`t = 0.25`) ->
  `0.55 * 0.84375 = 0.4640625` vs legacy quadratic `decal_spawn_spin` =
  `0.55 * (1 - t)^2` `0.55 * 0.5625 = 0.309375`; `age = 0.04` (`t = 0.5`) ->
  `0.55 * 0.5 = 0.275` vs legacy `0.1375`; `age = 0.06` (`t = 0.75`) ->
  `0.55 * 0.15625 = 0.0859375` vs legacy `0.034375`; `age >= 0.08` (`0.08`,
  `0.12`) and non-finite `age` (`NAN`, `INF`, `NEG_INF`) -> 0.0 exactly;
  near start `age = 0.0008` (`t = 0.01`) >= `0.999 * 0.55` and <= `0.55 +
  1e-6`, near end `age = 0.0792` (`t = 0.99`) <= `1e-3 * 0.55` and >= 0.0;
  stays strictly >= legacy everywhere inside the window (above by >= 0.01
  at `t = 0.25`, `0.5`, `0.75`); bounded `0.0..=0.55`, non-increasing as
  age grows, finite/deterministic/pure. It is composed in `update_vfx`'s
  decal loop as `tf.rotation = d.base_rot *
  Quat::from_rotation_y(decal_spawn_spin_eased(d.age))` alongside the
  existing `decal_spawn_pop_eased` scale pop, with the resting orientation
  stored on the pooled `Decal` slot (`base_rot`, initialised to
  `Quat::IDENTITY` at pool setup) and `place_decal` storing `base_rot =
  rotation` while starting the transform at the full twist (`rotation *
  Quat::from_rotation_y(decal_spawn_spin_eased(0.0))`, the same initial full
  twist) so a fresh decal begins fully twisted on its first frame;
  post-multiplying about local +Y keeps the quad flush in plane. Legacy
  quadratic `decal_spawn_spin(age)` = `0.55 * (1 - t)^2` keeps its
  body/signature unchanged and is marked `#[allow(dead_code)]` for
  compatibility and tests, with module docs, `DECAL_SPAWN_SPIN_AMP_RAD`,
  `Decal` struct and `place_decal` docs updated and tests
  `decal_spawn_spin_eased_settles_smoothly` and
  `decal_spawn_spin_eased_matches_legacy_and_smoothsteps_interior` added
  (existing `decal_spawn_spin_twirls_and_guards` and decal composition tests
  pass unchanged; 1026 tests at merge, main 1028 total after #1074 and
  #1073). Scale pop, hold/shrink fade, sizes, life scaling, materials,
  pooling and other particles/systems stay unchanged. Impact and death voxel chips'
  cumulative tumble angle now eases along the cubic cumulative curve via pure
  guarded `chip_tumble_angle_scale_eased(t01)` with `CHIP_TUMBLE_DECAY = 0.4`
  (non-finite `t01` returns 1.0; otherwise `t = t01.clamp(0.0, 1.0)` and it
  returns `1.0 - CHIP_TUMBLE_DECAY * t * t * (2.0 - t)`, i.e. ease-in
  `t^2 * (2 - t)`: `t01 <= 0` -> 1.0, `t01 >= 1` -> 0.6). Multiplying a
  `spin * age` angle by this factor gives the instantaneous spin-rate factor
  `1 - 2 * D * smoothstep(t)`: the rate starts at 1.0x with zero rate slope
  at spawn, passes through `1 - D` = 0.6x at the midpoint (same as legacy),
  and ends at the same residual `1 - 2D` = 0.2x with zero rate slope at
  expiry (always positive so the tumble never reverses), while cumulative
  endpoints match legacy (`1.0` at t = 0, `0.6` at t = 1) so end orientation
  is unchanged and the eased multiplier stays at or above the legacy linear
  curve inside the window (holds spin speed early, sheds more late).
  Quarter/half/three-quarter/end values are 0.95625 / 0.85 / 0.71875 / 0.6 vs
  legacy 0.9 / 0.8 / 0.7 / 0.6; bounded [0.6, 1.0], non-increasing, finite
  and deterministic. Wired in `update_vfx`'s `tumble_age` match as
  `ParticleKind::ImpactChip | ParticleKind::DeathChip => p.age *
  chip_tumble_angle_scale_eased(p.age / p.life)` while casings, muzzle-smoke
  wisps and dust keep their own eased arms and sparks keep constant-rate
  `p.age` tumble, so debris holds its spin early and settles smoothly as it
  falls; legacy linear `chip_tumble_angle_scale` keeps its body/signature
  unchanged and is marked `#[allow(dead_code)]` as a compatibility/test
  curve, with rotation formula, spawn pop, scale and visibility unchanged,
  and dust puff particles' cumulative tumble angle now also eases along the
  cubic cumulative curve via pure guarded `dust_tumble_angle_scale_eased(t01)`
  with `DUST_TUMBLE_DECAY = 0.45` (non-finite `t01` returns 1.0; otherwise
  `t = t01.clamp(0.0, 1.0)` and it returns `1.0 - DUST_TUMBLE_DECAY * t * t *
  (2.0 - t)`, i.e. ease-in `t^2 * (2 - t)`: `t01 <= 0` -> 1.0, `t01 >= 1` ->
  0.55). Its instantaneous spin-rate factor is `1 - 2 * D * smoothstep(t)`:
  1.0x with zero rate slope at spawn, `1 - D` = 0.55x at the midpoint (same
  as legacy), ending at the same residual `1 - 2D` = 0.1x with zero rate
  slope at expiry (always positive so the tumble never reverses); cumulative
  endpoints match legacy (`1.0` at t = 0, `0.55` at t = 1), the eased
  multiplier stays at or above the legacy linear curve inside the window
  (holds spin speed early, sheds more late), quarter/half/three-quarter/end
  values are 0.95078125 / 0.83125 / 0.68359375 / 0.55 vs legacy 0.8875 /
  0.775 / 0.6625 / 0.55, bounded [0.55, 1.0], non-increasing, finite and
  deterministic. Wired in `update_vfx`'s `tumble_age` match as
  `ParticleKind::Dust => p.age * dust_tumble_angle_scale_eased(p.age /
  p.life)` before `_ => p.age` while casings, muzzle smoke, chips and hit
  pops keep their eased helpers and sparks stay constant-rate, so fresh dust
  puffs hold their spin early and settle smoothly into a calmer roll as they
  swell and fade; legacy linear `dust_tumble_angle_scale` keeps its
  body/signature unchanged and is marked `#[allow(dead_code)]` as a
  compatibility/test curve, and rotation formula, spawn pop, scale and
  visibility stay unchanged. Fresh spark particles also play a brief one-shot spawn scale pop
  via the pure guarded `spark_spawn_pop_eased(age)` helper
  (`SPARK_SPAWN_POP_S = 0.06` s, `SPARK_SPAWN_POP_AMP = 0.35`): 1.35x
  their normal shrink-curve size right at spawn (`age <= 0.0`), settling
  back to 1.0x over 0.06 s along a quadratic ease-out `1.0 +
  SPARK_SPAWN_POP_AMP * rest * rest` with `t = (age / SPARK_SPAWN_POP_S).clamp(0.0, 1.0)`,
  `rest = 1.0 - t` (non-finite `age` or `age >= 0.06` returns 1.0; always
  finite, bounded 1.0..=1.35, non-increasing as `age` grows, deterministic,
  zero slope at the window end); quarter/half/three-quarter window values
  1.196875 / 1.0875 / 1.021875 vs the legacy linear `spark_spawn_pop`
  1.2625 / 1.175 / 1.0875, equal at the endpoints and bounded between 1.0
  and the legacy linear curve inside the window with a faster initial
  settle, multiplied with the unchanged spark shrink curve `p.size *
  fade.powf(0.4).max(0.05)` in `update_vfx`'s particle loop via
  `let spawn_pop = match p.kind { ParticleKind::Spark =>
  spark_spawn_pop_eased(p.age), ParticleKind::Casing =>
  casing_spawn_pop_eased(p.age), ParticleKind::ImpactChip |
  ParticleKind::DeathChip => chip_spawn_pop_eased(p.age),
  ParticleKind::Dust => dust_spawn_pop_eased(p.age),
  ParticleKind::MuzzleSmoke => muzzle_smoke_spawn_pop_eased(p.age) };`
  then `tf.scale = Vec3::splat((s * spawn_pop).max(0.004));`; the legacy
  linear `spark_spawn_pop` / `casing_spawn_pop` / `chip_spawn_pop` /
  `dust_spawn_pop` / `muzzle_smoke_spawn_pop` helpers keep their
  bodies/signatures unchanged and are marked `#[allow(dead_code)]` as
  compatibility/test curves, and tumble easing, physics,
  hide-when-expired, emitters, decals, muzzle flashes and pooling are
  untouched (the decal spawn pop already used its own eased quadratic
  `decal_spawn_pop_eased` before this change and is not part of these five
  particle helpers). Fresh brass casings also play a brief one-shot spawn
  scale pop via the pure guarded `casing_spawn_pop_eased(age)` helper
  (`CASING_SPAWN_POP_S = 0.07` s, `CASING_SPAWN_POP_AMP = 0.22`): 1.22x
  their shrink-curve size at ejection (`age <= 0.0`), settling back to 1.0x
  over 0.07 s via the same quadratic ease-out `1.0 + CASING_SPAWN_POP_AMP *
  rest * rest` (non-finite `age` or `age >= 0.07` returns 1.0; quarter/half/
  three-quarter values 1.12375 / 1.055 / 1.01375 vs legacy linear
  `casing_spawn_pop` 1.165 / 1.11 / 1.055; always finite, bounded
  1.0..=1.22, non-increasing as `age` grows, deterministic, zero slope at
  the window end, equal at the endpoints and bounded between 1.0 and the
  linear curve inside), multiplied with the unchanged casing shrink curve
  `p.size * fade.powf(0.4).max(0.05)` in `update_vfx`'s particle loop for
  `ParticleKind::Casing` only, so dust, muzzle smoke, hit pops, decals,
  physics, tumble easing and emission are unchanged. Fresh voxel chips
  (impact and death debris) also play a brief one-shot spawn scale pop via
  the pure guarded `chip_spawn_pop_eased(age)` helper (`CHIP_SPAWN_POP_S =
  0.05` s, `CHIP_SPAWN_POP_AMP = 0.28`): 1.28x their shrink-curve size at
  spawn (`age <= 0.0`), settling back to 1.0x over 0.05 s via the same
  quadratic ease-out `1.0 + CHIP_SPAWN_POP_AMP * rest * rest` (non-finite
  `age` or `age >= 0.05` returns 1.0; quarter/half/three-quarter values
  1.1575 / 1.07 / 1.0175 vs legacy linear `chip_spawn_pop` 1.21 / 1.14 /
  1.07; bounded 1.0..=1.28, non-increasing as `age` grows, finite and
  deterministic, zero slope at the window end, equal at the endpoints and
  bounded between 1.0 and the linear curve inside), multiplied with the
  unchanged chip shrink curve `p.size * fade.powf(0.4).max(0.05)` in
  `update_vfx`'s particle loop for `ParticleKind::ImpactChip |
  ParticleKind::DeathChip` only, so tumble easing, physics, emission
  and all other particle kinds are unchanged. Fresh dust puff particles
  also play a brief one-shot spawn scale pop via the pure guarded
  `dust_spawn_pop_eased(age)` helper (`DUST_SPAWN_POP_S = 0.06` s,
  `DUST_SPAWN_POP_AMP = 0.25`): 1.25x their normal size at spawn
  (`age <= 0.0`), settling back to 1.0x over 0.06 s via the same quadratic
  ease-out `1.0 + DUST_SPAWN_POP_AMP * rest * rest` (non-finite age or
  `age >= 0.06` returns 1.0; quarter/half/three-quarter values 1.140625 /
  1.0625 / 1.015625 vs legacy linear `dust_spawn_pop` 1.1875 / 1.125 /
  1.0625; bounded 1.0..=1.25, non-increasing as age grows, finite
  deterministic, zero slope at the window end, equal at the endpoints and
  bounded between 1.0 and the linear curve inside), multiplied with the
  eased dust swell-then-shrink curve `particle_swell_size_eased(p.size, t,
  grow)` (grow 2.0; see the eased swell ramp below) in `update_vfx`'s
  particle loop for `ParticleKind::Dust` only via the `spawn_pop` match arm
  `ParticleKind::Dust => dust_spawn_pop_eased(p.age),`, then
  `tf.scale = Vec3::splat((s * spawn_pop).max(0.004));`, so a fresh puff
  starts 1.25x its spawn size then swells and shrinks as before while all
  other particle kinds and decals, physics, tumble easing and emission are
  unchanged. Fresh muzzle-smoke wisps also play a brief one-shot spawn
  scale pop via the pure guarded `muzzle_smoke_spawn_pop_eased(age)` helper
  (`MUZZLE_SMOKE_SPAWN_POP_S = 0.05` s, `MUZZLE_SMOKE_SPAWN_POP_AMP =
  0.20`): 1.20x their normal size right at emission (`age <= 0.0`),
  settling back to 1.0x over 0.05 s via the same quadratic ease-out `1.0 +
  MUZZLE_SMOKE_SPAWN_POP_AMP * rest * rest` (non-finite `age` or `age >=
  0.05` returns 1.0; quarter/half/three-quarter values 1.1125 / 1.05 /
  1.0125 vs legacy linear `muzzle_smoke_spawn_pop` 1.15 / 1.10 / 1.05;
  always finite, bounded 1.0..=1.20, non-increasing as `age` grows,
  deterministic, zero slope at the window end, equal at the endpoints and
  bounded between 1.0 and the linear curve inside), multiplied with the
  eased smoke swell-then-shrink curve `particle_swell_size_eased(p.size, t,
  grow)` (grow 2.2; see the eased swell ramp below) in `update_vfx`'s
  particle loop for `ParticleKind::MuzzleSmoke` only via the exhaustive
  six-variant `spawn_pop` match above (Spark, Casing, ImpactChip |
  DeathChip, Dust, MuzzleSmoke; the previously unreachable `_ => 1.0`
  wildcard arm was removed) with
  `tf.scale = Vec3::splat((s * spawn_pop).max(0.004));`, so a fresh wisp
  starts 1.20x its spawn size then swells and shrinks as before while hit
  pops, decals, physics, tumble easing, emission and all other particle
  kinds are unchanged.
  Grow-then-shrink particles now swell along a cubic-smoothstep eased ramp
  (PR #1084): two documented pure guarded helpers sit just before
  `ParticleKind` in `vfx.rs`. `particle_swell_progress_eased(t01) -> f32`
  returns 0.0 for non-finite `t01`; otherwise `t = t01.clamp(0.0, 1.0)`,
  `p = (t * 2.0).clamp(0.0, 1.0)` (the legacy linear swell completes at
  mid-life) and returns the cubic smoothstep `p * p * (3.0 - 2.0 * p)`:
  `0.0` exactly for `t <= 0.0` (including `0.0` and `-0.5`), `0.15625` at
  `t = 0.125` (vs legacy linear 0.25), `0.5` at `t = 0.25` (parity),
  `0.84375` at `t = 0.375` (vs legacy 0.75) and `1.0` exactly for
  `t >= 0.5` (`0.5`, `0.75`, `1.0`, `2.0`), so the swell completes at
  mid-life and holds full grow through the shrink half; the zero slope at
  `p = 0` and `p = 1` gives soft ease-in near spawn (`t = 0.005` ->
  ~0.000298) and a smooth join near mid-life (`t = 0.495` ->
  ~0.999702); always finite in `0.0..=1.0`, non-decreasing in `t`,
  deterministic, pure. `particle_swell_size_eased(base_size, t01, grow) ->
  f32` replaces the old inline linear swell curve in `update_vfx`: it
  sanitizes `t` = non-finite `0.0` else `t01.clamp(0.0, 1.0)`, `base` =
  non-finite `0.0` else `base_size.max(0.0)`, `g` = non-finite `1.0` else
  `grow.max(1.0)`, sets `fade = (1.0 - t).max(0.0)` and returns `base *
  (1.0 + (g - 1.0) * particle_swell_progress_eased(t)) *
  fade.sqrt().max(0.05)`. For `base_size = 0.06`, `grow = 2.0`: `0.06` at
  `t = 0.0`, ~0.064894 at `t = 0.125` (`0.06 * 1.15625 * sqrt(0.875)`, vs
  legacy linear 0.070156), ~0.077942 at `t = 0.25` (`0.06 * 1.5 *
  sqrt(0.75)`, parity), ~0.087457 at `t = 0.375` (`0.06 * 1.84375 *
  sqrt(0.625)`, vs legacy 0.083010), ~0.084853 at `t = 0.5` (`0.06 * 2.0 *
  sqrt(0.5)`, parity) and `0.006` at `t = 1.0` (`0.06 * 2.0 * 0.05`, floor
  parity); grow 2.2 at `t = 0.25` -> `0.06 * 1.6 * sqrt(0.75)` ~0.083138
  (muzzle smoke). Guards: non-finite base (`NAN`, `INF`, `NEG_INF`) -> 0.0,
  negative base -> 0.0 (clamped), non-finite `t01` -> `t = 0.0` -> base,
  non-finite grow or grow below 1.0 (e.g. 0.5) -> neutral `g = 1.0` (`base
  * sqrt(1 - t).max(0.05)`), negative `t01` -> `t = 0.0` -> base; always
  finite, bounded `0.0..=base * g` for finite inputs, continuous,
  deterministic, pure. Wired in `update_vfx`'s particle loop, where the
  `if grow > 1.0` branch now computes `s = particle_swell_size_eased(p.size,
  t, grow)` for `ParticleKind::Dust` (grow 2.0, base 0.06) and
  `ParticleKind::MuzzleSmoke` (grow 2.2, base 0.035), while the non-grow
  shrink branch `p.size * fade.powf(0.4).max(0.05)`, spawn-pop layering,
  the `(s * spawn_pop).max(0.004)` scale floor, tumble easing,
  gravity/drag, pooling and emission stay unchanged; the legacy linear ramp
  is just the old inline `(t * 2.0).min(1.0)` formula (no named legacy
  helper). Module docs, `ParticleKind::Dust` / `ParticleKind::MuzzleSmoke`
  docs, helper docs and the particle loop comment updated to describe the
  eased ramp (same endpoints, midpoint and mid-life completion; dust puffs
  and muzzle smoke swell in softly and hand off smoothly into the shrink
  half). Tests `particle_swell_progress_eased_settles_smoothly` and
  `particle_swell_size_eased_matches_legacy_ramp_at_ends_and_midpoint`
  added (existing vfx tests pass unchanged; 1038 tests at merge: 1036
  baseline + 2).
  While the grapple is ready,
  a small pulsing gold marker sits
  on the exact surface point the grapple would attach to, using the
  server's `validate_grapple` rule; it only shows during a live match
  (hidden while dead and in the lobby, countdown and ended states), and
  its base and emissive glow pulse toward a brighter warm-white peak in
  sync with its scale pulse and spin. Since #1172 its runtime idle scale pulse
  uses the cubic-smoothstep-eased `grapple_aim_marker_scale_eased(t)` (zero
  slope at crest/trough, matching the legacy raw sine
  `grapple_aim_marker_scale` at peaks and crossings, bounded
  0.0902..=0.1298, non-finite `t` returns 0.11) composed with the existing
  eased appear pop (`grapple_aim_marker_scale_eased(t) * pop` in
  `update_grapple_aim` ~line 908). On the first frame it appears for a
  new aim anchor the aim marker also plays a one-shot appearance scale pop
  via `grapple_aim_appear_pop_eased`: peak 1.30x
  (`GRAPPLE_AIM_APPEAR_POP_AMP = 0.30`) settling quadratically to 1.0 over
  `GRAPPLE_AIM_APPEAR_POP_S = 0.16` s as `1.0 + AMP * rest^2` with `t =
  (age / S).clamp(0.0, 1.0)` and `rest = 1.0 - t` (non-finite age or age
  at or past the window rests at 1.0, age of 0.0 s or less gives 1.30;
  bounded 1.0..=1.30, non-increasing with age, finite and deterministic;
  zero slope at the window end, faster initial settle than the legacy
  linear helper with equal endpoints, quarter values t=0.25 -> 1.16875,
  t=0.5 -> 1.075, t=0.75 -> 1.01875),
  multiplied into the existing pulse scale with `Local` target/age
  tracking in `update_grapple_aim` so it restarts when the crosshair moves
  to a different anchor or the marker reappears after being hidden;
  snappier and slightly subtler than the attached-anchor fresh-attach pop
  (0.22 s / 0.35); in sync with that 1.30x scale pop, the marker's additive
  base and emissive glow colours also flash by 1.35x via
  `grapple_aim_appear_glow_eased(age)` (fractional amplitude
  `GRAPPLE_AIM_APPEAR_GLOW_AMP = 0.35`, same guarded `1.0 + AMP * rest^2`
  curve over `GRAPPLE_AIM_APPEAR_POP_S`: 1.35 at age of 0.0 s or less, 1.0
  for non-finite age or age at or past the window, bounded 1.0..=1.35,
  finite, non-increasing, deterministic, quarter values t=0.25 -> 1.196875,
  t=0.5 -> 1.0875, t=0.75 -> 1.021875; pop and glow share the same
  `rest * rest` envelope and settle in lockstep); `update_grapple_aim`
  computes `pop = grapple_aim_appear_pop_eased(*appear_age)` and
  `glow_boost = grapple_aim_appear_glow_eased(*appear_age)` and multiplies
  the sRGB channels of both `mat.base_color` and `mat.emissive` (from
  `grapple_aim_glow(t)`) by it, so a fresh aim anchor
  flashes brighter then settles into the normal pulsing glow. On first
  appearing for a new aim anchor the marker also twirls in with an eased
  spin-in boost: the steady Y spin receives an extra cumulative angle from
  `grapple_aim_appear_spin_boost_eased(age)` (cubic smoothstep cumulative
  curve) - exactly 0.0 for non-finite `age` (safe fallback); otherwise
  `u = (age / GRAPPLE_AIM_APPEAR_POP_S).clamp(0.0, 1.0)`, `s = u * u * (3.0
  - 2.0 * u)` and returns `GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD * s`
  (`GRAPPLE_AIM_APPEAR_SPIN_AMP_RAD = 1.2` rad over
  `GRAPPLE_AIM_APPEAR_POP_S` = 0.16 s), then keeps that phase offset. Its
  derivative `6.0 * AMP * u * (1.0 - u) / S` is zero at both the start and
  the window end, so the twirl blends smoothly into the steady Y spin
  instead of kicking in abruptly; the 0.5 midpoint gives half the total
  extra angle, and it settles slower than the legacy quadratic inside the
  window with equal endpoints. Values: age 0.0 or younger (`0.0`, `-0.05`)
  -> 0.0 exactly; age 0.04 (u = 0.25) -> `1.2 * 0.15625 = 0.1875` vs legacy
  quadratic `1.2 * 0.4375 = 0.525`; age 0.08 (u = 0.5) -> `1.2 * 0.5 = 0.6`
  vs legacy `0.9`; age 0.12 (u = 0.75) -> `1.2 * 0.84375 = 1.0125` vs legacy
  `1.125`; age 0.16 or older (`0.16`, `0.32`) -> 1.2 within 1e-5; non-finite
  `[NAN, INF, NEG_INF]` -> 0.0 exactly; near start age 0.0016 (u = 0.01)
  within 0.0 and `1e-3 * 1.2 = 0.0012`, near end age 0.1584 (u = 0.99)
  within `0.999 * 1.2 = 1.1988` and `1.2 + 1e-6`; bounded `0.0..=1.2` rad,
  non-decreasing with age, finite, deterministic/pure. `update_grapple_aim`
  computes `let spin_boost = grapple_aim_appear_spin_boost_eased(*appear_age);`
  alongside pop and glow and sets `tf.rotation = Quat::from_rotation_y(t *
  GRAPPLE_AIM_SPIN_RATE + spin_boost)`, while the scale pop, appear-age
  reset/advance, visibility, translation, glow colour writes, hidden branch,
  attached-anchor marker, existing helpers and pooling stay unchanged. The
  legacy ease-out quadratic `grapple_aim_appear_spin_boost(age)` (same
  `u * (2.0 - u)` shape, ~15 rad/s extra spin at appearance tapering
  linearly to 0) keeps its body/signature unchanged and is marked
  `#[allow(dead_code)]` for compatibility and tests; module header,
  constant docs and helper docs updated, and tests
  `grapple_spin_boost_eased_settles_smoothly` and
  `grapple_spin_boost_eased_matches_legacy_and_smoothsteps_interior` added
  covering both eased helpers (existing
  `grapple_aim_appear_spin_boost_twirls_and_guards` and
  `grapple_aim_appear_spin_boost_keeps_rest_and_settles` pass unchanged).
  While the grapple is actually
  attached, a second pooled cyan/ice-blue octahedron marker
  (`GrappleAnchorMarker`, 0.15 m base, slower 3.2 rad/s pulse, reverse
  spin) marks the attached anchor (lifted toward the eye by 0.03 m); it
  only shows during live matches with an alive local player and is hidden
  otherwise, and the existing warm-gold aim marker is unchanged. Since #1172
  its runtime idle scale pulse uses the same cubic-smoothstep-eased curve
  via `grapple_anchor_marker_scale_eased(t)` (anchor rate 3.2 / amp 0.12,
  bounded 0.132..=0.168, non-finite `t` returns 0.15) composed with the
  existing eased attach pop (`grapple_anchor_marker_scale_eased(t) * pop` in
  `update_grapple_anchor` ~line 1045); the legacy raw sine helpers stay
  unchanged. In sync
  with the 1.35x eased attach scale pop from
  `grapple_anchor_attach_pop_eased(age)` (same guarded `1.0 + AMP * rest^2`
  shape over `GRAPPLE_ANCHOR_ATTACH_POP_S = 0.22` s, peak 1.35 via
  `GRAPPLE_ANCHOR_ATTACH_POP_AMP = 0.35`, bounded 1.0..=1.35, finite,
  non-increasing, deterministic, zero slope at the window end, faster
  initial settle than the legacy linear helper with equal endpoints,
  quarter values t=0.25 -> 1.196875, t=0.5 -> 1.0875, t=0.75 -> 1.021875),
  the attached-anchor marker's cyan
  additive base and emissive glow colours also flash by 1.35x via
  `grapple_anchor_attach_glow_eased(age)` (fractional amplitude
  `GRAPPLE_ANCHOR_ATTACH_GLOW_AMP = 0.35`): 1.35 at age of 0.0 s or less,
  settling quadratically as `1.0 + AMP * rest^2` to 1.0 over
  `GRAPPLE_ANCHOR_ATTACH_POP_S` (0.22 s), and resting at 1.0 for non-finite
  age or age at or past that window (bounded 1.0..=1.35, finite,
  non-increasing, deterministic, quarter values 1.196875 / 1.0875 /
  1.021875; pop and glow share the same `rest * rest` envelope and settle in
  lockstep); `update_grapple_anchor`
  computes `pop = grapple_anchor_attach_pop_eased(*attach_age)` and
  `glow_boost = grapple_anchor_attach_glow_eased(*attach_age)` and
  multiplies every channel of both `mat.base_color` and `mat.emissive`
  (from `grapple_anchor_glow(t)`) by it, so a fresh attach briefly flashes
  the cool cyan glow brighter then settles into the normal pulsing glow,
  while the scale pop, transform/spin/visibility/attach-age logic, hidden
  branch, aim marker and existing helpers stay unchanged. The legacy
  linear helpers `grapple_aim_appear_pop`, `grapple_aim_appear_glow`,
  `grapple_anchor_attach_pop` and `grapple_anchor_attach_glow` keep their
  signatures and bodies unchanged and are marked `#[allow(dead_code)]` as
  compatibility/test curves, while wobble, marker scales, glow colour
  helpers, age tracking, placement and visibility are unchanged; the spin
  boosts are likewise eased separately below.
  On a fresh
  attach the cyan anchor marker also plays a brief damped wobble tilt
  via `grapple_anchor_attach_wobble_eased(age)` returning `(tilt_x, tilt_z)`
  radians: exactly `(0.0, 0.0)` for non-finite `age`, `age <= 0.0`, or
  once `age >= GRAPPLE_ANCHOR_ATTACH_POP_S` (0.22 s); otherwise with
  `t = (age / 0.22).clamp(0.0, 1.0)`, `rest = 1.0 - t`,
  `decay = rest * rest` and
  `phase = age * GRAPPLE_ANCHOR_ATTACH_WOBBLE_RATE_RAD_PER_S` (22.0) it
  returns `(0.35 * decay * sin(phase), 0.35 * 0.6 * decay * sin(phase * 1.3))`
  using `GRAPPLE_ANCHOR_ATTACH_WOBBLE_AMP_RAD = 0.35` and
  `GRAPPLE_ANCHOR_ATTACH_WOBBLE_Z_SCALE = 0.6` (Z amplitude 0.21 rad).
  Sharing the phase, amplitudes and window of the legacy linear helper, the
  eased result equals `grapple_anchor_attach_wobble(age)` multiplied
  componentwise by `rest` inside the window: the same oscillation rings down
  faster right after attach, matches at both endpoints and feathers to rest
  with zero slope at the window end (bounded `|tilt_x| <= 0.35 * rest^2 <=
  0.35` and `|tilt_z| <= 0.35 * 0.6 * rest^2 <= 0.21` rad, finite and
  deterministic). `update_grapple_anchor` computes
  `(wobble_x, wobble_z) = grapple_anchor_attach_wobble_eased(*attach_age)`
  next to `pop` and `glow_boost` and sets `tf.rotation =
  Quat::from_rotation_y(t * GRAPPLE_ANCHOR_SPIN_RATE) *
  Quat::from_rotation_x(wobble_x) * Quat::from_rotation_z(wobble_z)`,
  so the anchor rocks quickly as it pops in and rings down to the plain
  reverse Y-spin rest orientation; the legacy linear
  `grapple_anchor_attach_wobble` keeps its body and signature unchanged
  (marked `#[allow(dead_code)]` for compatibility and tests), while attach
  pop/glow/spin, attach-age logic, visibility, translation, marker scale
  and the aim marker stay unchanged.
  On a fresh attach the cyan anchor marker also twirls in with an eased
  spin-in boost via `grapple_anchor_attach_spin_boost_eased(age)` (cubic
  smoothstep cumulative curve, documented public pure helper right after
  the legacy quadratic `grapple_anchor_attach_spin_boost`): exactly 0.0 for
  non-finite `age` (safe fallback); otherwise `u = (age /
  GRAPPLE_ANCHOR_ATTACH_POP_S).clamp(0.0, 1.0)`, `s = u * u * (3.0 - 2.0 *
  u)` and returns `GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD * s` over
  `GRAPPLE_ANCHOR_ATTACH_POP_S = 0.22` s (`GRAPPLE_ANCHOR_ATTACH_SPIN_AMP_RAD
  = 1.2` rad), so the steady reverse Y spin gets the extra cumulative angle
  and then keeps that phase offset. Its derivative `6.0 * AMP * u * (1.0 -
  u) / S` is zero at both the start and the window end, so the twirl blends
  smoothly into the steady reverse Y spin instead of kicking in abruptly;
  the 0.5 midpoint gives half the total extra angle, and it settles slower
  than the legacy quadratic inside the window with equal endpoints. Values:
  age 0.0 or younger (`0.0`, `-0.05`) -> 0.0 exactly; age 0.055 (u = 0.25)
  -> `1.2 * 0.15625 = 0.1875` vs legacy `1.2 * 0.4375 = 0.525`; age 0.11
  (u = 0.5) -> `1.2 * 0.5 = 0.6` vs legacy `0.9`; age 0.165 (u = 0.75) ->
  `1.2 * 0.84375 = 1.0125` vs legacy `1.125`; age 0.22 or older (`0.22`,
  `0.44`) -> 1.2 within 1e-5; non-finite `[NAN, INF, NEG_INF]` -> 0.0
  exactly; near start age 0.0022 (u = 0.01) within 0.0 and `1e-3 * 1.2 =
  0.0012`, near end age 0.2178 (u = 0.99) within `0.999 * 1.2 = 1.1988` and
  `1.2 + 1e-6`; bounded `0.0..=1.2` rad, non-decreasing, finite,
  deterministic/pure. `update_grapple_anchor` computes
  `let spin_boost = grapple_anchor_attach_spin_boost_eased(*attach_age);`
  alongside pop and wobble and sets `tf.rotation =
  Quat::from_rotation_y(t * GRAPPLE_ANCHOR_SPIN_RATE + spin_boost) *
  Quat::from_rotation_x(wobble_x) * Quat::from_rotation_z(wobble_z)`,
  while attach pop/glow/wobble and the aim marker stay unchanged. The
  legacy ease-out quadratic `grapple_anchor_attach_spin_boost(age)` (same
  `u * (2.0 - u)` shape, ~10.9 rad/s extra spin at attach tapering linearly
  to 0) keeps its body/signature unchanged and is marked
  `#[allow(dead_code)]` for compatibility and tests (existing
  `grapple_anchor_attach_spin_boost_twirls_and_guards` and
  `grapple_anchor_attach_spin_boost_keeps_rest_and_settles` pass
  unchanged).
  While attached, the taut gizmo rope
  line between the weapon tip and the anchor pulses between warm orange
  (1.0, 0.62, 0.2) and brighter gold (1.0, 0.86, 0.48) at 6 rad/s via
  unchanged `grapple_rope_color(t)`, and also carries a quick secondary
  energy flicker via pure guarded `grapple_rope_flicker(t)`:
  `1.0 + 0.07 * sin(t * 23.0)` with `GRAPPLE_ROPE_FLICKER_AMP = 0.07` and
  `GRAPPLE_ROPE_FLICKER_RAD_PER_S = 23.0` (bounded 0.93x..=1.07x,
  positive, ~0.27 s period `TAU / 23.0`, non-finite time returns 1.0).
  `grapple_rope_color_at(t)` layers that flicker onto the RGB channels of
  the unchanged `grapple_rope_color(t)` (each sRGB channel multiplied by
  the flicker, alpha preserved, non-finite time returns
  `GRAPPLE_ROPE_BASE_COLOR` exactly; channels may reach slightly above
  1.0 at the crest). Since #1185 the runtime `draw_grapple` instead uses
  the cubic-smoothstep-eased `grapple_rope_color_at_eased` (composing
  `grapple_rope_color_eased` and `grapple_rope_flicker_eased`; same
  fallbacks and bounds, zero slope at crest/trough and faster shoulders;
  legacy raw helpers stay unchanged for compatibility and tests; see the
  #1185 entry above) in its `gizmos.line` call.
  The runtime sun and ambient sky-fill light tints now
  also breathe slowly via pure guarded helpers `sun_color_at(t)` and
  `ambient_color_at(t)`: both return their static base tint (`sun_color()`
  = (1.0, 0.95, 0.87), `ambient_color()` = (0.60, 0.72, 0.95)) exactly on
  non-finite `t`, and otherwise per-channel sRGB lerp between their cool
  trough and warm crest by `s = 0.5 + 0.5 * sin(t * rate)` (so `t = 0` is
  the exact midpoint equal to the static base). Since #1178 the runtime
  `breathe_daylight` instead uses the cubic-smoothstep-eased
  `sun_color_at_eased` / `ambient_color_at_eased` helpers (same fallbacks,
  bounds, tempos and crest/trough values, zero slope at crest/trough and
  faster shoulders; legacy raw helpers stay unchanged for compatibility and
  tests; see the #1178 entry above).
  Sun constants: `SUN_LIGHT_BREATH_RAD_PER_S = 0.37` rad/s (period
  `TAU / 0.37` ~16.98 s), `SUN_LIGHT_COOL_RGB = [1.0, 0.96, 0.90]` at the
  trough (`t = 3 * PI / (2 * 0.37)`), `SUN_LIGHT_WARM_RGB = [1.0, 0.94,
  0.84]` at the crest (`t = PI / (2 * 0.37)`); red stays 1.0, green stays
  >= blue, and each channel is bounded between cool and warm.
  Ambient constants: `AMBIENT_LIGHT_BREATH_RAD_PER_S = 0.27` rad/s (period
  `TAU / 0.27` ~23.27 s, incommensurate with the sun rate so dawn/dusk
  warmth drifts against the sky fill), `AMBIENT_LIGHT_COOL_RGB = [0.58,
  0.70, 0.96]` at the trough (`t = 3 * PI / (2 * 0.27)`),
  `AMBIENT_LIGHT_WARM_RGB = [0.62, 0.74, 0.94]` at the crest (`t = PI /
  (2 * 0.27)`), also bounded per channel and periodic at `TAU / 0.27`.
  Both helpers are finite, deterministic and pure; the drifts are subtle:
  sun deviations from base stay within <= 0.01 green and <= 0.03 blue
  (red fixed 1.0), ambient deviations <= 0.02 red, <= 0.02 green and <=
  0.01 blue, all channels stay positive in 0..=1. The new `breathe_daylight`
  Update system runs every frame after `apply_preset_side_effects`
  (`breathe_daylight.after(apply_preset_side_effects)`), reads
  `time.elapsed_secs()`, sets `DirectionalLight.color` to `sun_color_at(t)`
  for each light and `GlobalAmbientLight.color` to `ambient_color_at(t)`
  when present; it touches only those colours (never illuminance, shadow
  settings, ambient brightness, or transforms) and has zero preset
  dependence (identical on Low/Medium/High so F2 cycling does not pop).
  `apply_preset_side_effects`, the static `sun_color()` / `ambient_color()`
  tints (still used by sky dome setup and tests) and all lighting/CAS/
  tonemap settings stay unchanged; tests
  `daylight_breath_colors_bounded_periodic_and_guarded` and
  `daylight_breath_matches_base_at_t0_and_stays_subtle` added (1034 tests
  at merge: 1032 baseline + 2). The linear distance-fog range now also
  breathes slowly through pure guarded helpers `fog_breath_scale(t) -> f32`
  and `fog_breath_span(start, end, t) -> (f32, f32)` (since #1178 the runtime
  `breathe_fog` uses the cubic-smoothstep-eased `fog_breath_span_eased`,
  zero slope at crest/trough and faster shoulders, with the same base-span
  sanitisation and bounds; legacy helpers stay unchanged for compatibility
  and tests; see the #1178 entry above) with constants
  `FOG_BREATH_RAD_PER_S = 0.31` rad/s (period `TAU / 0.31` ~20.27 s,
  distinct from the daylight sun 0.37 / ambient 0.27 rates so the
  atmosphere drifts independently) and `FOG_BREATH_AMP = 0.015` (fractional
  plus/minus 1.5% span scale): `fog_breath_scale(t)` returns exactly `1.0`
  for non-finite `t`, else `1.0 + FOG_BREATH_AMP * (t *
  FOG_BREATH_RAD_PER_S).sin()`, so `t = 0` is 1.0, the crest at `t = PI /
  (2.0 * 0.31)` is `1.0 + 0.015 = 1.015` (fog pushed out, slightly clearer)
  and the trough at `t = 3.0 * PI / (2.0 * 0.31)` is `0.985` (fog pulled
  in, slightly denser); bounded `0.985..=1.015`, positive, periodic with
  period `TAU / 0.31`, finite, deterministic and pure. `fog_breath_span`
  first sanitises the base span (`base_start = if start.is_finite() {
  start.max(0.0) } else { 0.0 }`, `base_end = if end.is_finite() {
  end.max(base_start) } else { base_start }`) and returns `(base_start * k,
  base_end * k)` with `k = fog_breath_scale(t)`: finite, non-negative,
  ordered `start <= end`, both endpoints scale together by `k` (ratio and
  ordering preserved), non-finite `t` or `t = 0` returns the sanitised base
  unchanged, the crest scales both endpoints by 1.015 and the trough by
  0.985, each component staying within plus/minus 1.5% of its base and the
  span periodic via the scale. Guards: `(NAN, 100.0, 0.0)` ->
  `(0.0, 100.0)`, `(50.0, INFINITY, 0.0)` -> `(50.0, 50.0)`, `(-10.0,
  50.0, 0.0)` -> `(0.0, 50.0)`, `(80.0, 20.0, 0.0)` -> `(80.0, 80.0)`,
  `(NAN, NAN, 0.0)` -> `(0.0, 0.0)`. Base `QualitySettings::fog_falloff()`
  spans are unchanged (Low `50.0..130.0`, F6 clearer `85.0..150.0`, F6
  denser `22.5..78.0`; High `140.0..340.0`), and the F6 cycle still only
  selects those base spans. The new `breathe_fog(time, settings, fogs)`
  Update system is registered in `install` as
  `breathe_fog.after(apply_quality_to_cameras)` (which resets the base fog
  each frame): when `settings.fog_falloff()` is `FogFalloff::Linear {
  start, end }` it computes `fog_breath_span_eased(start, end,
  time.elapsed_secs())` (since #1178; legacy raw `fog_breath_span`
  unchanged) and writes `fog.falloff = FogFalloff::Linear {
  start: s, end: e }` on every `DistanceFog` every frame. Only the linear
  falloff distance span is touched: fog colour and all other camera settings
  stay untouched, non-linear base falloffs are left unchanged (all current
  presets are linear), and the breath has zero preset dependence. Module
  docs, the `FOG_CYCLE_LEN` docs and the fog-match comment in
  `apply_quality_to_cameras` updated; tests
  `fog_breath_scale_bounded_periodic_and_guards` and
  `fog_breath_span_scales_base_and_guards` added (existing fog tests pass
  unchanged; 1040 tests at merge: 1038 baseline + 2). The fog haze tint now
  also breathes in sync with that span through documented public pure helper
  `fog_color_at(t) -> Color` (right after `fog_breath_span`) and constants
  `FOG_TINT_COOL_RGB = [0.70, 0.79, 0.92]` (trough: denser, cooler/bluer
  haze) and `FOG_TINT_WARM_RGB = [0.74, 0.81, 0.88]` (crest: clearer,
  slightly warmer haze) beside `FOG_BREATH_AMP`: their per-channel midpoint
  `(cool + warm) * 0.5` is exactly `[0.72, 0.80, 0.90]`, matching the
  legacy static base fog colour. `fog_color_at(t)` returns the static base
  tint (per-channel midpoint) for non-finite `t`, else `s = 0.5 + 0.5 *
  sin(t * FOG_BREATH_RAD_PER_S)` and per-channel sRGB lerp `cool[i] +
  (warm[i] - cool[i]) * s` via `Color::srgb`: `t = 0` -> base midpoint
  (0.72, 0.80, 0.90), crest `t = PI / (2.0 * 0.31)` -> warm (0.74, 0.81,
  0.88), trough `t = 3.0 * PI / (2.0 * 0.31)` -> cool (0.70, 0.79, 0.92),
  non-finite `[NAN, INFINITY, NEG_INFINITY]` -> static base colour; bounded
  per channel between cool and warm (red < green < blue ordering
  preserved), finite, deterministic, pure and periodic at the shared span
  tempo `TAU / 0.31` (~20.27 s), so the crest is both clearer (span pushed
  out 1.5%) and slightly warmer while the trough is denser (pulled in 1.5%)
  and cooler. `breathe_fog` now computes `let color = fog_color_at_eased(t);`
  inside the `FogFalloff::Linear { start, end }` branch (since #1178; same
  midpoint/crest/trough bounds and non-finite fallback, zero slope at
  crest/trough and faster shoulders; legacy raw `fog_color_at` unchanged)
  and each frame writes both `fog.falloff = FogFalloff::Linear { start: s,
  end: e }` (via `fog_breath_span_eased`) and `fog.color = color` on every
  `DistanceFog`, still
  registered as `breathe_fog.after(apply_quality_to_cameras)`; only the
  linear falloff span and colour are written (all other camera/fog settings
  untouched), non-linear base falloffs are left unchanged, the legacy
  insertion colour `Color::srgb(0.72, 0.80, 0.90)` in
  `apply_quality_to_cameras`, base `fog_falloff()` spans and the F6 cycle
  are unchanged, and the breath has zero preset dependence. Module docs,
  `FOG_BREATH_RAD_PER_S` / `FOG_CYCLE_LEN` docs, `breathe_fog` docs and the
  comment near the `DistanceFog` insertion updated; tests
  `fog_color_breath_bounded_periodic_and_guards` (midpoint vs base,
  non-finite/t0/crest/trough guards, periodic wrap, 100-sample channel
  bounds and determinism) and `fog_color_breath_midpoint_and_formula_match`
  (exact sine formula channels at sample times, opaque alpha, t=0 base
  parity, 200-sample 0..=1 positivity range and determinism) added
  (existing fog/daylight/render tests pass unchanged; 1044 tests at merge:
  1042 baseline + 2). The gradient sky dome's material base colour now also
  breathes a subtle tint through a new `SkyDome` marker component (on the
  dome entity just before `Name::new("SkyDome")`) and the public pure
  guarded helper `sky_dome_tint(t) -> [f32; 3]` (right after
  `cloud_sway_z`), with constants after the cloud breath constants:
  `SKY_DOME_BREATH_RAD_PER_S = 0.23` rad/s (one cool -> warm -> cool cycle
  takes `TAU / 0.23` ~27.3 s, incommensurate with the cloud float/sway/tint
  rates so the dome breathes independently), `SKY_DOME_TINT_COOL_RGB =
  [0.985, 0.992, 1.0]` (trough: slightly dimmer/cooler linear-HDR
  multiplier) and `SKY_DOME_TINT_WARM_RGB = [1.015, 1.008, 1.0]` (crest:
  slightly brighter/warmer); their per-channel midpoint is exactly `[1.0,
  1.0, 1.0]`, matching the static `Color::WHITE` dome material base colour.
  `sky_dome_tint(t)` returns exact neutral `[1.0, 1.0, 1.0]` for non-finite
  `t`; otherwise `s = 0.5 + 0.5 * sin(t * SKY_DOME_BREATH_RAD_PER_S)` and
  per-channel lerp `cool[i] + (warm[i] - cool[i]) * s`: `t = 0` -> neutral
  within 1e-6, crest `t = PI / (2.0 * 0.23)` -> warm `[1.015, 1.008, 1.0]`,
  trough `t = 3.0 * PI / (2.0 * 0.23)` -> cool `[0.985, 0.992, 1.0]`; blue
  channel fixed at 1.0, always finite and positive, bounded per channel
  between cool and warm (about +/-1.5% red and +/-0.8% green), periodic
  `TAU / 0.23` (~27.3 s), deterministic and pure. The new
  `breathe_sky_dome` Update system (after `pulse_sun_disc`) reads
  `time.elapsed_secs()`, computes `want = Color::linear_rgba(tint[0],
  tint[1], tint[2], 1.0)` and writes only `mat.base_color = want` on each
  `SkyDome` entity's shared `StandardMaterial` when it actually changed;
  `Option<ResMut<Assets<StandardMaterial>>>` keeps headless/test Apps
  without an asset plugin safe. Mesh/vertex colours (still carrying the
  horizon/zenith/sun-glow gradient), transform, sun disc, clouds and fog
  stay untouched, the tint is a subtle linear-HDR multiplier over the baked
  vertex gradient with zero preset dependence, and `install` registers
  `(drift_clouds, pulse_sun_disc, breathe_sky_dome, breathe_high_clouds,
  breathe_low_clouds)`. Module docs (dome-breathing paragraph, revised
  sun-pulse note that the dome stays untouched by the sun pulse and
  breathes independently), constant/helper/system docs and the dome
  material comment updated; tests
  `sky_dome_tint_bounded_periodic_and_guards` (midpoint vs neutral,
  non-finite/t0/crest/trough guards, periodic wrap, 100-sample channel
  bounds, blue fixed and determinism) and
  `sky_dome_tint_midpoint_and_formula_match` (exact sine formula samples,
  200-sample sweep bound to <= 0.015 red / <= 0.008 green / <= 1e-6 blue
  deviation from 1.0, determinism) added (existing sky tests pass
  unchanged; 1046 tests at merge: 1044 baseline + 2).
- Audio: spatial manager (attenuation, voxel-DDA occlusion, voice caps
  with stealing, buses/ducking) on `bevy_seedling` 0.9, with playback
  wired to downloaded CC0/CC-BY sounds: footsteps, impacts, UI, hits,
  jingles, and real gunshots (Tabasco, CC-BY 3.0 — see Assets). The
  game emits cues for local/remote footsteps, land/jump/slide, fire,
  dry-fire click on an empty or reloading trigger pull, reload start/end
  on the local timer edges, weapon equip on switches (optimistic local
  switch plus authoritative sync without double-playing), zone warning
  when the zone shrinks (a distinct Kenney interface error tone,
  `sfx/error_001.ogg`, since #1122, while the low-health warning keeps
  the `sfx/bong_001.ogg` bong; both skip variation per #1105 so they play
  at neutral pitch/gain and variant 0 yet stay distinguishable by ear), a
  countdown tick when the lobby enters
  countdown, victory/defeat stingers on match end, impacts, hitmarkers,
  grapple attach, death and purchases, a spatial loot-drop sound where a
  picked-up crate vanishes (local and remote) and a confirmation pluck
  when your own pickup succeeds; also mantle on entering a mantle,
  slide-end on leaving a slide, grapple fire on the ready input edge,
  grapple rope travel when the grapple transitions into attached (layering
  with grapple attach), grapple release and cooldown-ready edges, shield
  break/damage, health damage, a low-health warning at 30% max health and
  an accelerating periodic low-health reminder while alive below it (see
  below), plus a soft hover tick when the pointer enters a menu button on the
  active screen (keyboard row navigation ticks identically and keyboard
  activations click identically). Grapple sounds are
  generic RPG-audio candidates; slide-end, rope-travel and cooldown-ready
  cues now resolve to existing RPG-Audio candidate files in `audio.rs`
  (audition pending) while looping slide/grapple/zone cues and
  small-room/large-hall ambience stay silent. Whiz-by recordings are
  mapped in `audio.rs` and emitted on near misses; the outdoor ambience
  and menu-music loops are mapped and queued once at startup
  (`game::start_ambience_loops`, retained as looping voices by the
  manager; they keep playing through matches until a menu/match
  stop-start seam exists). Stone/metal footsteps use genuine labelled CC0
  sets. Ambience/music ducking under loud events now eases along a cubic
  smoothstep via the documented public pure `duck_gain_eased(loud_recent)`
  helper right after the legacy linear `duck_gain`: non-finite input is
  treated as silence and values are clamped to `0.0..=1.0`, then the cubic
  smoothstep `s = loud * loud * (3.0 - 2.0 * loud)` maps to gain
  `1.0 - 0.75 * s`; endpoints and guards are unchanged (non-finite or
  `<= 0` -> 1.0, `>= 1` -> 0.25), the 0.5 midpoint is preserved
  (`s = 0.5` -> 0.625 equal to legacy `duck_gain`), moderate noise ducks
  less (`0.25`, `s = 0.15625` -> 0.8828125 vs legacy 0.8125) while loud
  events duck deeper (`0.75`, `s = 0.84375` -> 0.3671875 vs legacy
  0.4375), with zero slope at silence and full loudness; bounded
  `0.25..=1.0`, non-increasing as `loud_recent` grows, deterministic and
  pure. `SpatialVoiceManager::current_duck` and
  `SpatialVoiceManager::process` (ambience/music bus) now call
  `duck_gain_eased(self.loud_recent)`, `stats.duck_gain` reports the eased
  `current_duck()`, and `DUCK_TAU_S` (0.8 s), `decay_loud` and
  `loud_recent` decay logic stay unchanged; the legacy linear `duck_gain`
  keeps its body/signature unchanged (documented as the compatibility/test
  curve, without an `allow(dead_code)` attribute). Module and helper docs
  updated. The one-time low-health warning now has an accelerating periodic
  reminder: while the local player stays alive in the low band (`0.0 <
  hp_frac <= LOW_HEALTH_FRAC` 0.30), `fixed_tick` re-emits
  `SfxEvent::LowHealth` through the documented public pure helpers
  `low_health_warn_interval_s(hp_frac) -> f32` and
  `low_health_warn_step(timer, hp_frac, dt) -> (f32, bool)` (right after
  `crossed_into_low_health`), with constants beside `LOW_HEALTH_FRAC`:
  `LOW_HEALTH_WARN_SLOW_S = 2.4` s (slowest, at the threshold) and
  `LOW_HEALTH_WARN_FAST_S = 0.8` s (fastest, near death).
  `low_health_warn_interval_s` returns 0.0 for non-finite, dead
  (`hp_frac <= 0.0`) or above-band (`hp_frac > LOW_HEALTH_FRAC`) fractions
  (the dead/exact-zero guard is deliberately discontinuous with the
  near-zero alive interval); otherwise `d = 1.0 - (hp_frac /
  LOW_HEALTH_FRAC).clamp(0.0, 1.0)`, cubic smoothstep `s = d * d * (3.0 -
  2.0 * d)`, returning `LOW_HEALTH_WARN_SLOW_S + (LOW_HEALTH_WARN_FAST_S -
  LOW_HEALTH_WARN_SLOW_S) * s`. Values: `[NAN, INFINITY, NEG_INFINITY]`,
  `0.0`, `-0.1`, `0.31`, `0.5`, `1.0` -> 0.0; `hp_frac = 0.30` -> 2.4 s;
  0.75 * LOW -> 2.15 s; 0.5 * LOW -> 1.6 s; 0.25 * LOW -> 1.05 s; near
  threshold 0.99 * LOW -> ~2.39952 s and near death 0.01 * LOW -> ~0.80048
  s (zero slope at both ends); finite, deterministic, pure, bounded
  `0.8..=2.4` in band and non-increasing as `hp_frac` rises (so the
  reminder accelerates as health falls). `low_health_warn_step`: interval
  <= 0 -> `(0.0, false)` (clears the timer outside the band, on death or
  for non-finite hp); `dt` is treated as 0.0 unless finite and positive; a
  zero, negative or non-finite `timer` starts a fresh full current
  interval and an oversized timer clamps down to the current interval
  (never stretches up); countdown `next = t - dt` emits `true` and reloads
  the full current interval when `next <= 0.0` (one emission per call even
  for huge `dt`), else returns `(next, false)`; the returned timer is
  always finite, in `0.0..=interval` in band and 0.0 outside. Pinned
  examples: `low_health_warn_step(0.8, 0.15, 0.7)` -> 0.1 (countdown 0.8
  minus 0.7, not 0.9), `low_health_warn_step(0.5, 0.30, 0.1)` -> 0.4
  (remaining timer stays below the current 2.4 s interval rather than
  stretching up) and `low_health_warn_step(2.0, 0.075, 0.1)` -> 0.95
  (oversized-timer clamp). `LocalPlayer::low_health_warn_timer: f32`
  (initialized 0.0) stores the countdown; `fixed_tick` derives `hp_frac`
  from `world.cfg.max_health` while alive (0.0 otherwise), calls
  `low_health_warn_step(local.low_health_warn_timer, hp_frac, dt)`, stores
  the timer and pushes `SfxEvent::LowHealth` to `audio_q` when it fires.
  The initial crossing cue from the unchanged `crossed_into_low_health`
  damage-ack handler stays unchanged and still plays first (a fresh timer
  never duplicates it immediately); reload timers/audio are unchanged.
  Module docs, constant/helper/field docs and the ack-handler comment
  updated; tests `low_health_warn_interval_eases_with_urgency` and
  `low_health_warn_step_cadence_and_guards` added (existing
  `crossed_into_low_health_cases`, `low_health_threshold_matches_hud` and
  fixed-tick/audio tests pass unchanged; 2 tests added; 1046 tests on the
  #1093 branch based on 0453074, and main 1078cc7 totals 1048 client tests
  after merging both #1092 and #1093).
- Gamepad look gate (#1095): `crates/client/src/game.rs` adds
  `GAMEPAD_LOOK_RAD_PER_S = 2.4` (after `deadzone`),
  `gamepad_look_allowed(cursor_locked, menu_hidden) -> bool`
  (`cursor_locked && menu_hidden`), and pure
  `gamepad_look_delta(rx, ry, dt, allowed) -> (f32, f32)`: `(0.0, 0.0)`
  exactly when not allowed, any input non-finite, or `dt <= 0`; else
  `(-rx * GAMEPAD_LOOK_RAD_PER_S * dt, ry * GAMEPAD_LOOK_RAD_PER_S * dt)`.
  Previously `camera_input` ran the right-stick look block unconditionally,
  so a connected controller could rotate the view behind the main
  menu/settings/controls screens and after Esc unlocked the cursor; the
  block is now gated on `gamepad_look_allowed(cam.locked, menu.screen ==
  MenuScreen::Hidden)`, matching the mouse-look and mouse-wheel gates
  (gamepad movement/fire in `fixed_tick` were already gated on menu state
  and pointer lock). While allowed it deadzones
  `GamepadAxis::RightStickX/Y`, applies `gamepad_look_delta(rx, ry, dt,
  true)` to `cam.yaw` (with the unchanged `wrap_yaw` below) and clamps
  pitch to `-1.45..=1.45`. Sample deltas: `(1.0, 0.0, 0.5, true)` ->
  `(-1.2, 0.0)`, `(-1.0, 0.0, 0.5, true)` -> `(1.2, 0.0)`, `(0.0, 1.0,
  0.5, true)` -> `(0.0, 1.2)`, `(0.0, -0.5, 0.25, true)` -> `(0.0, -0.3)`,
  `(0.5, 0.5, 0.1, true)` -> `(-0.12, 0.12)`; disabled, zero stick, `dt <=
  0` or non-finite inputs give `(0.0, 0.0)`. Module/helper docs updated;
  tests `gamepad_look_allowed_requires_lock_and_hidden_menu` and
  `gamepad_look_delta_guards_signs_and_when_allowed` added (existing tests
  unchanged; 1050 tests at merge: 1048 baseline + 2).
- Low-health vignette pulse urgency (#1097): `crates/client/src/hud.rs`
  adds constants after `LOW_HP_FRAC` (0.30):
  `LOW_HEALTH_PULSE_BASE_RAD_PER_S = 5.0` (base pulse angular rate at the
  threshold, equal to the legacy fixed 5.0 rad/s, ~1.26 s per cycle) and
  `LOW_HEALTH_PULSE_URGENT_RAD_PER_S = 7.5` (near death, 50% faster, ~0.84
  s per cycle), and public pure `low_health_pulse_rate_rad_per_s(hp_frac)
  -> f32` right after `low_health_depth_eased`: returns
  `LOW_HEALTH_PULSE_BASE_RAD_PER_S` (5.0 exactly) for non-finite input,
  `hp_frac <= 0.0` (`0.0`, `-0.1`) or `hp_frac >= LOW_HP_FRAC` (0.30,
  0.31, 0.5, 1.0); else `depth = low_health_depth_eased(hp_frac)` and
  `LOW_HEALTH_PULSE_BASE_RAD_PER_S + (LOW_HEALTH_PULSE_URGENT_RAD_PER_S -
  LOW_HEALTH_PULSE_BASE_RAD_PER_S) * depth` (`5.0 + 2.5 * depth`).
  Values: `0.75 * LOW_HP_FRAC` -> 5.390625, `0.5 * LOW_HP_FRAC` -> 6.25,
  `0.25 * LOW_HP_FRAC` -> 7.109375, near threshold `0.99 * LOW_HP_FRAC` ->
  ~5.00074, near death `0.01 * LOW_HP_FRAC` -> ~7.49926; bounded
  `5.0..=7.5`, non-increasing as health rises (accelerates as health
  falls), continuous at the threshold, finite, deterministic, pure; the
  red vignette now throbs faster as health approaches zero in step with
  the accelerating LowHealth audio warning cadence (#1093:
  `LOW_HEALTH_WARN_SLOW_S` 2.4 s / `LOW_HEALTH_WARN_FAST_S` 0.8 s).
  Private `vignette_alpha_urgent(hp_frac, flash, t)` right after
  `vignette_alpha_eased` mirrors it exactly (non-finite hp -> 1.0 /
  flash -> 0.0 / t -> 0.0, clamp 0..=1; `flash_a = flash * 0.35`; inside
  the low range `low_a = (0.10 + 0.22 * depth) * (0.75 + 0.25 *
  phase.sin())`, else 0; returns `flash_a.max(low_a).clamp(0.0, 0.5)`)
  except `phase = t * low_health_pulse_rate_rad_per_s(hp_frac)` replaces
  fixed `t * 5.0`. Public `vignette_red_tint_urgent(hp_frac, flash, t)`
  right after `vignette_red_tint_eased` keeps the same guards, flat
  `VIGNETTE_RED_RGB` outside the low range, flash-dominance weight
  `pulse * ((low_a - flash_a) / low_a).clamp(0.0, 1.0)` and lerp
  `VIGNETTE_RED_RGB` -> `VIGNETTE_LOW_PULSE_RGB`, with `pulse = 0.5 + 0.5
  * phase.sin()` and the accelerated phase. Private
  `vignette_rgba_urgent(hp_frac, hp_flash, shield_flash, t)` right after
  `vignette_rgba_eased` keeps identical sanitisation, red/blue dominance
  and blue alpha `(shield_flash * VIGNETTE_SHIELD_ALPHA 0.28).clamp(0.0,
  0.5)`, red branch using the urgent helpers, blue branch unchanged
  `[VIGNETTE_BLUE_RGB..., blue_a]`. Parity: outside the low range, at
  the threshold, dead/negative/non-finite hp and at `t = 0` urgent and
  eased helpers match; the blue-dominant branch is identical; at deep low
  HP (`0.25 * LOW_HP_FRAC`) at `t = PI / 10` the urgent phase differs
  from the base 5.0 rad/s phase so alpha and tint differ by > 1e-3, and
  at midpoint `0.5 * LOW_HP_FRAC` (rate 6.25) urgent alpha also diverges;
  all outputs bounded (alpha 0..=0.5, RGB 0..=1), guarded, deterministic.
  Runtime `update_hud` calls `vignette_rgba_urgent(hp_frac, hp_flash,
  sh_flash, t)` in place of `vignette_rgba_eased` (inline comment updated
  for the accelerating tempo, unchanged zero-slope depth ramp and
  dominance); `vignette_alpha_eased`, `vignette_red_tint_eased` and
  `vignette_rgba_eased` stay unchanged under `#[allow(dead_code)]` as
  compatibility/test curves, legacy helpers unchanged. Module header,
  constant/helper docs updated; tests
  `low_health_pulse_rate_eases_with_urgency` and
  `vignette_urgent_matches_eased_at_base_and_pulses_faster_when_low`
  added (existing vignette/eased/legacy tests pass unchanged; 1052 tests
  at merge: 1050 baseline + 2).
- Gamepad reload, pickup and weapon cycle (#1099): `crates/client/src/game.rs`
  adds public pure `reload_input_pressed(key_reload, pad_reload, menu_open)
  -> bool` = `!menu_open && (key_reload || pad_reload)` (keyboard R or
  gamepad West/X, any open menu suppresses both),
  `interact_input_pressed(key_interact, pad_interact) -> bool` =
  `key_interact || pad_interact` (keyboard E or gamepad North/Y, caller
  keeps `can_interact`: menu hidden and alive), and
  `gamepad_weapon_cycle_steps(prev_pressed, next_pressed) -> i32` =
  `next_pressed as i32 - prev_pressed as i32` (+1 D-pad Right next, -1
  D-pad Left previous, 0 for neither or both edges cancelling), placed
  right after `gamepad_look_delta`. `fixed_tick` reload reads
  `GamepadButton::West` for `pad_reload` and gates the unchanged manual
  reload block (ammo below mag, not already reloading, timer set,
  `ReliableClientEvent::Reload`) through `reload_input_pressed`;
  pickup inside `can_interact` reads `GamepadButton::North` for
  `pad_interact` and uses `interact_input_pressed` with the unchanged
  nearest_loot/range check and `PickupLoot` send (HUD prompt unchanged,
  still `[E] Pick up ...`); weapon cycle inside `can_interact` maps D-pad
  Left/Right through `gamepad_weapon_cycle_steps`, always drains
  `scroll.pending` into `wheel_steps`, uses non-zero `pad_cycle` ahead of
  `wheel_steps`, and leaves the existing `can_interact && steps != 0`
  block (one slot step per fixed tick via `cycle_weapon_index`,
  optimistic `equip_weapon_locally`, `SfxEvent::Equip`, `SwitchWeapon`
  request) unchanged, with the else branch still clearing
  `scroll.pending`; D-pad edges are ignored in menus/death via
  `can_interact`. Keyboard/mouse/wheel mappings and the Controls screen
  text are unchanged. Module header and `fixed_tick` comments updated;
  tests `gamepad_action_helpers_combine_key_and_pad_edges` (reload truth
  table with every menu-open case false, pickup OR table, determinism)
  and `gamepad_weapon_cycle_steps_direction_and_cancel` (none/prev/next/
  both cancel, signs, `cycle_weapon_index` wrap sanity) added (existing
  tests unchanged; 1054 tests at merge: 1052 baseline + 2).
- Health bar/readout pulse urgency (#1101): `crates/client/src/hud.rs`
  adds public `HEALTH_LOW_PULSE_URGENT_RAD_PER_S: f32 = 9.0` right after
  the unchanged private `HEALTH_PULSE_RAD_PER_S` (6.0 rad/s base, ~1.05 s
  per cycle at the threshold; urgent 9.0 rad/s is 50% faster, ~0.70 s
  per cycle near death), plus documented public pure
  `health_low_pulse_rate_rad_per_s(hp_frac: f32) -> f32` right after
  `low_health_pulse_rate_rad_per_s`: returns `HEALTH_PULSE_RAD_PER_S`
  (6.0 exactly, neutral fallback) for non-finite input, `hp_frac <= 0.0`
  (`0.0`, `-0.1`) or `hp_frac >= LOW_HP_FRAC` (0.30, 0.31, 0.5, 1.0);
  else `depth = low_health_depth_eased(hp_frac)` and returns
  `6.0 + (9.0 - 6.0) * depth` (`6.0 + 3.0 * depth`). Values: `0.75 *
  LOW_HP_FRAC` (depth 0.15625) -> 6.46875, `0.5 * LOW_HP_FRAC` -> 7.5,
  `0.25 * LOW_HP_FRAC` (depth 0.84375) -> 8.53125, near threshold `0.99 *
  LOW_HP_FRAC` -> ~6.0044, near death `0.01 * LOW_HP_FRAC` -> ~8.9991;
  bounded `6.0..=9.0`, non-increasing as health rises (accelerates as
  health falls), continuous at the threshold, finite, deterministic,
  pure. Public `health_fill_color_urgent_at(hp_frac, hp_flash, t)` right
  after `health_fill_color_at` normalizes `hp_flash` identically
  (non-finite -> 0.0, clamp 0..=1); while it exceeds
  `HEALTH_FLASH_TINT_MIN` it returns `health_flash_tint_at(t)` unchanged
  (the fresh-damage flash pulse stays 10 rad/s, not urgency-warped); else
  it mirrors `health_fill_color` (non-finite hp -> 1.0, clamp 0..=1;
  `f <= 0.0` -> `HEALTH_LOW_COLOR` deep red; `f >= LOW_HP_FRAC` ->
  `HEALTH_NORMAL_COLOR` green; low band pulses sRGB per channel
  `HEALTH_LOW_COLOR` -> `HEALTH_LOW_PULSE_COLOR` with `s = 0.5 + 0.5 *
  sin(t * health_low_pulse_rate_rad_per_s(f))`), alpha 1.0. Public
  `health_line_color_urgent_at(hp_frac, hp_flash, t)` right after
  `health_line_color_at` has the same flash branch, hp sanitisation,
  `f <= 0.0` deep red and `f >= LOW_HP_FRAC` `Color::WHITE`, with the
  same accelerated low-band phase and sRGB lerp (opaque), matching the
  urgent fill timing exactly. Identical to the `_at` helpers outside the
  low band, for non-finite inputs and at `t = 0`; palette and bounds
  unchanged, always opaque/finite/deterministic. Runtime `update_hud`
  wires `let hp_color = health_fill_color_urgent_at(hp_frac, hp_flash,
  t);` (~line 8641) and `c.0 = health_line_color_urgent_at(hp_frac,
  hp_flash, t);` (~line 8999) with comments updated; the old
  static-tempo `health_fill_color_at` / `health_line_color_at` keep
  unchanged bodies/signatures now marked `#[allow(dead_code)]` as
  compatibility/test helpers; legacy `health_fill_color`,
  `health_line_color` and `health_flash_tint_at` unchanged. Module
  header, `LOW_HP_FRAC`, `HEALTH_PULSE_RAD_PER_S` and helper docs
  updated; tests `health_low_pulse_rate_eases_with_urgency` and
  `health_colors_urgent_match_base_and_pulse_faster_when_low` added
  (existing health fill/line tests pass unchanged; 1056 tests at merge:
  1054 baseline + 2). Joins the accelerating low-health vignette pulse
  (#1097: 5.0 -> 7.5 rad/s) and LowHealth audio warning cadence (#1093),
  so the health bar fill and readout throb faster as health falls.
- Controls screen gamepad actions line (#1103): `crates/client/src/menu.rs`
  `controls_lines` (~lines 207-230) gains a 17th entry right after the
  existing gamepad mapping line: `Gamepad actions: X reload / Y pick up /
  D-pad Left/Right cycle weapons` (~line 226), making #1099's controller
  actions (West/X reload, North/Y loot pickup, D-pad Left/Right weapon
  cycle) discoverable in-game. The existing gamepad line is kept verbatim
  at this merge (labels later corrected to `RT fire / LT grapple / LB
  sprint` in #1159) and all other entries/order unchanged; the doc comment (~lines 198-206)
  lists the fixed gamepad gameplay actions matching `game.rs` alongside
  the fixed graphics/screenshot hotkeys and keeps the fixed-order/
  deterministic/one-entry-per-line (never empty)/read-only notes. The
  panel renders `controls_lines(&bindings).join("\n")` (~line 2931) in
  the auto-sized `panel_node()` flex column, so the 17th line renders
  without layout changes or clipping; no gameplay behavior changed
  (`game.rs` untouched). Test `controls_lines_document_gamepad_actions`
  (~line 4340) added (existing tests unchanged; 1057 tests at merge: 1056
  baseline + 1).
- Critical alert cues skip variation (#1105): `crates/client/src/audio.rs`
  `SfxEvent::takes_variation` (~lines 363-378) previously excluded only
  loops, `VictoryStinger`, `DefeatStinger` and `Countdown`, so the
  critical warning cues `SfxEvent::LowHealth` (repeated low-health bong,
  accelerating cadence from #1093) and `SfxEvent::ZoneWarning` (zone
  shrink warning; both mapped to `sfx/bong_001.ogg` at the time, ~lines
  1438/1441; #1122 later gives ZoneWarning its own `sfx/error_001.ogg`
  while LowHealth keeps the bong)
  still took random pitch/gain jitter (±5% pitch / ±1 dB gain) and
  variant picks on each play, so repeated warnings could sound slightly
  different and harder to recognise. The match now also excludes
  `SfxEvent::LowHealth` and `SfxEvent::ZoneWarning`: frequent one-shots
  only, not loops, stingers or critical alert cues, which must stay
  immediately recognisable with exact neutral pitch/gain and variant 0
  so repeated warnings sound identical. `VariationTracker::next`
  (~lines 1010-1017) already returns early for non-varying events with
  exact neutral variation (pitch 1.0, gain 0.0 dB, variant 0) without
  consuming RNG or touching the `last` no-repeat history map, so
  LowHealth/ZoneWarning always return neutral, leave `rng_state`
  untouched and do not perturb other events' variation history;
  `is_looping`, `is_loud`, `base_priority` (LowHealth Critical,
  ZoneWarning High), `variation_for`, `Variation` and
  `VariationTracker` logic for all other events are unchanged.
  Module/helper docs (`takes_variation`, `VariationTracker` and `next`,
  ~lines 990-1009) updated. Tests `critical_alert_cues_skip_variation`
  (~line 2846) and `variation_tracker_keeps_alert_cues_consistent`
  (~line 2887) added (existing
  `variation_ranges_deterministic_no_repeat` and all audio tests pass
  unchanged; 1059 tests at merge: 1057 baseline + 2).
- Gamepad pickup prompt hint (#1106): `crates/client/src/game.rs` adds
  public pure `loot_pickup_prompt_hint(def, gamepad_connected)` right
  after the unchanged `loot_pickup_prompt` (~lines 963-980): `false`
  returns `loot_pickup_prompt(def)` unchanged (`[E] Pick up ...`); `true`
  returns the same prompt with the single leading `[E]` prefix replaced
  by `[E / Y]` (`replacen("[E]", "[E / Y]", 1)`), so controller players
  can discover gamepad North (Y on Xbox) pickup. All guards and
  normalisation are inherited from `loot_pickup_prompt` (trimmed name,
  id fallback, damage * pellets, reload/headshot sanitisation); output is
  always single-line deterministic ASCII. Runtime `fixed_tick` (~line
  2837) computes `pad_connected = gamepads.iter().next().is_some()` and
  builds `local.interact_prompt` through
  `loot_pickup_prompt_hint(&local.weapon_def(wid), pad_connected)` when
  `can_interact` and loot is in range, so controller-connected players
  see `[E / Y] Pick up ...` while keyboard-only players keep `[E] Pick up
  ...`; pickup input, range and menu/alive gates unchanged.
  Module/helper/`fixed_tick` comments updated; tests
  `loot_pickup_prompt_hint_shows_gamepad_y_only_when_connected` (~line
  19292) and `loot_pickup_prompt_hint_matches_catalog_weapons` (~line
  19353) added (existing pickup prompt tests pass unchanged; 1061 tests
  at merge: 1059 baseline + 2).
- Gamepad menu navigation (#1108): `crates/client/src/menu.rs` fixes the
  gap where controller players could play in-match but could not navigate
  the main menu/Settings/Credits/Controls screens without mouse/keyboard
  (`menu_keyboard` only handled keyboard keys). Three documented public
  pure helpers right after `action_for` (~lines 906-928):
  `menu_gamepad_nav_delta(up, down) -> i32` = `down as i32 - up as i32`
  (Up = -1, Down = +1, neither or both = 0), `menu_gamepad_adjust(left,
  right) -> i32` = `right as i32 - left as i32` (Left = -1, Right = +1,
  neither or both = 0), and `menu_selection_after_nav(selected, count,
  delta) -> usize`: `count == 0` -> 0, else `(selected as i64 + delta as
  i64).rem_euclid(count as i64) as usize` wrapping within rows (values:
  `(2, 5, 0) -> 2`, `(0, 5, -1) -> 4`, `(4, 5, 1) -> 0`, `(0, 5, 7) -> 2`,
  `(3, 5, -9) -> 4`, `(1, 5, -11) -> 0`; deterministic). `menu_keyboard`
  (~lines 930-1025) now takes `gamepads: Query<&Gamepad>` (headless/test
  Apps without a gamepad entity see `None`) and samples per-frame
  `just_pressed` edges: DPadUp/DPadDown/DPadLeft/DPadRight, South (A) ->
  `pad_confirm`, East (B) -> `pad_back`. Selection combines keyboard and
  pad (`nav_up = ArrowUp || pad_up`, `nav_down = ArrowDown || pad_down`,
  `menu_selection_after_nav(menu.selected, count,
  menu_gamepad_nav_delta(nav_up, nav_down))`; hover tick unchanged via
  `menu_nav_tick_needed` -> one `UiHover`); Back is `(Escape || pad_back)
  && menu.screen != MenuScreen::Main` -> `MenuAction::Back` (East/B backs
  out of non-Main screens, no-op on Main like Escape); Confirm is `Enter
  || Space || pad_confirm` -> `action_for(screen, selected, 1)` (South/A
  activates like Enter, including Main Play/Settings/Credits/Controls/
  Quit, Settings value +1 and Back rows); Adjust keeps the keyboard
  ArrowRight/ArrowLeft blocks unchanged and adds `pad_adj =
  menu_gamepad_adjust(pad_left, pad_right)`, when non-zero feeding
  `action_for(screen, selected, pad_adj)` into `pending.0` (D-pad
  Left/Right adjusts value rows -1/+1, both cancel), with at most one
  `UiClick` per frame through the shared `clicked` flag; Back and up/down
  stay silent/ticks-only (since #1135 the pad adjust branch is guarded by
  `gamepad_adjust_allowed(menu.screen)` and only adjusts Settings rows;
  since #1137 also by `gamepad_adjust_row_allowed(menu.screen,
  menu.selected)` for Settings value rows only (0..=10 at #1137; 0..=12
  since #1140 with UI/Ambience at 11/12), so Reset/Back (13/14 since
  #1140) never fire from D-pad; see the #1135, #1137 and #1140 entries
  above). Controls screen: `controls_lines` (~lines
  212-236) now returns 18 lines, adding `Gamepad menus: D-pad navigate /
  Left-Right adjust / A select / B back` (~line 232) immediately after
  `Gamepad actions:` and before `In-game keys:`; doc comment (~lines
  202-211) mentions gamepad menu navigation, all other lines unchanged.
  Module header and `menu_keyboard` docs (~lines 930-940) updated with
  the keyboard+gamepad mapping. Tests
  `menu_gamepad_nav_helpers_wrap_and_cancel` (~line 6787) and
  `controls_lines_document_gamepad_menu_navigation` (~line 4435) added
  (existing tests pass unchanged; 1063 tests at merge: 1061 baseline +
  2).
- Low-shield bar pulse urgency (#1110): `hud.rs` adds public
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
  there); else `d = 1.0 - (shield_frac / SHIELD_LOW_FRAC).clamp(0.0,
  1.0)`, cubic smoothstep `s = d * d * (3.0 - 2.0 * d)` and returns
  `6.0 + (9.0 - 6.0) * s` (`6.0 + 3.0 * s`). Values: `0.75 *
  SHIELD_LOW_FRAC` (d = 0.25, s = 0.15625) -> 6.46875, `0.5 *
  SHIELD_LOW_FRAC` -> 7.5, `0.25 * SHIELD_LOW_FRAC` (d = 0.75, s =
  0.84375) -> 8.53125, near empty `0.01 * SHIELD_LOW_FRAC` -> ~8.9991,
  threshold `SHIELD_LOW_FRAC` -> 6.0; bounded `6.0..=9.0`,
  non-increasing as shield rises (faster as shield falls), continuous at
  the threshold from below, finite, deterministic, pure. Public
  `shield_fill_color_urgent_at(shield_frac, shield_flash, t)` right after
  `shield_fill_color_at` (~line 6918) normalizes `shield_flash`
  identically (non-finite -> 0.0, clamp 0..=1); while it exceeds
  `SHIELD_FLASH_TINT_MIN` (0.05) returns `shield_flash_tint_at(t)`
  unchanged (fresh-hit flash pulse stays 10 rad/s, not urgency-warped);
  else mirrors `shield_fill_color` (non-finite fraction -> 1.0, clamp
  0..=1; `f <= 0.0 || f > SHIELD_LOW_FRAC` -> `SHIELD_COLOR`; low band
  pulses sRGB per channel `SHIELD_LOW_COLOR` `(0.20, 0.50, 0.95)` ->
  `SHIELD_LOW_PULSE_COLOR` `(0.55, 0.84, 1.0)` with `s = 0.5 + 0.5 *
  sin(t * shield_low_pulse_rate_rad_per_s(f))`), alpha 1.0. Identical to
  `shield_fill_color_at` outside the low band, at the threshold, for
  non-finite inputs and at `t = 0`; at the legacy base crest time `PI /
  12` deep/mid low shield differs by >1e-3 due to the faster phase
  shift; flash-branch parity, palette and opacity bounds unchanged;
  deterministic. Runtime `update_hud` (~line 8761) calls `let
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
  (~line 24864) added (existing shield tests pass unchanged; 1065 tests
  at merge: 1063 baseline + 2).
- Gamepad reload hint in the HUD (#1112): `crates/client/src/hud.rs`
  adds public pure `ammo_reload_hint_for(live, reloading, low_ammo, alive,
  gamepad_connected) -> &'static str` (~line 7220) right after the
  unchanged `ammo_reload_hint` (~line 7205): it delegates the guard to
  `ammo_reload_hint(...)`; when that base is empty (not live, dead,
  already reloading or magazine not low) it returns `""` for both input
  devices; otherwise a connected controller (`gamepad_connected`) gets
  `" | R / X: RELOAD"`, so controller players can discover gamepad West
  (Xbox X) manual reload (#1099), and keyboard-only setups keep the exact
  legacy `" | R: RELOAD"`. Both hints are single-line deterministic ASCII
  and the pad hint is 4 chars longer (`" / X"`). Runtime `update_hud`
  (~line 8191) adds an explicit `use bevy::input::gamepad::Gamepad;`
  import (~line 741), a read-only `gamepads: Query<&Gamepad>` parameter
  right after `audio_stats` (~line 8209; existing
  `#[allow(clippy::too_many_arguments, clippy::type_complexity)]` kept),
  computes `let gamepad_connected = gamepads.iter().next().is_some();`
  (~line 8951) before the ammo-subline refresh closure and calls
  `ammo_reload_hint_for(local.lobby_state == 2, local.reloading > 0.0,
  low_ammo, local.state.alive, gamepad_connected)` (~line 8962) in place of
  `ammo_reload_hint`; headless/test Apps without a gamepad entity see an
  empty query and keep the unchanged keyboard hint. Everything else in the
  ammo subline/refresh logic and the legacy keyboard-only
  `ammo_reload_hint` is unchanged; module header ammo bullet (~lines
  150-156) and `update_hud` comment (~lines 8946-8950) updated. Test
  `ammo_reload_hint_for_shows_gamepad_x_only_when_connected` (~line
  24284) added (existing test
  `ammo_reload_hint_only_live_alive_low_not_reloading` ~line 24246 passes
  unchanged; 1066 tests at merge: 1065 baseline + 1).
- Automatic gamepad pointer capture (#1114): `crates/client/src/game.rs`
  adds documented public pure `pointer_capture_requested(menu_hidden,
  cursor_locked, mouse_left_click, entered_gameplay_with_pad, pad_confirm)
  -> bool` (~line 2396) returning `menu_hidden && !cursor_locked &&
  (mouse_left_click || entered_gameplay_with_pad || pad_confirm)`, and
  `camera_input` (~lines 6035-6077) adds `mut menu_was_hidden:
  Local<bool>` so that with a controller connected, entering gameplay from
  a menu (controller-only Play via South/A) captures the pointer
  automatically, and a South/A just-pressed edge in gameplay recaptures
  after `Esc` freed the cursor. Previously the cursor stayed free and
  `cam.locked` stayed false after gamepad Play, so gamepad look (#1095) and
  fire did not work until a mouse click. Mouse left-click capture and `Esc`
  unlock are unchanged; holding a stick or button never auto-recaptures;
  grab/visible writes are identical (`CursorGrabMode::Locked`,
  `visible = false`). Tests
  `pointer_capture_requested_truth_table_and_guards` (~line 11915) and
  `pointer_capture_south_recapture_only_in_gameplay` (~line 11958) added
  (existing tests unchanged; 1068 tests at merge: 1066 baseline + 2).
- Gamepad recapture hint in the resume prompt (#1116):
  `crates/client/src/hud.rs` adds documented public pure
  `resume_hint_text(gamepad_connected: bool) -> &'static str` (~line 3255)
  returning `"CLICK TO CAPTURE MOUSE"` without a controller and
  `"CLICK OR PRESS A TO CAPTURE MOUSE"` with one (+11 chars:
  `" OR PRESS A"`); both single-line deterministic ASCII, and left click
  still relocks while gamepad South (A) recaptures too. `update_resume_hint`
  (~lines 9514-9545) now takes `gamepads: Query<&Gamepad>` plus `&mut Text`
  on the `ResumeHint` query, picks the label via
  `resume_hint_text(gamepads.iter().next().is_some())` (~line 9533), and
  only rewrites the text when it differs (no steady-state allocation);
  empty gamepad queries keep the keyboard label and visibility/alpha pulse
  are unchanged. Test `resume_hint_text_switches_for_gamepad` (~line 26905)
  added (existing tests unchanged; 1069 tests at merge: 1068 baseline + 1).
- Gamepad scoreboard and help controls (#1118): `crates/client/src/hud.rs`
  adds documented public pure `scoreboard_view_held(tab_held, pad_select_held)
  -> bool` (~line 3197) returning `tab_held || pad_select_held` (keyboard
  Tab or gamepad Select held; OR, never cancels) feeding the unchanged
  `scoreboard_visible` live-match rule, and `help_toggle_requested(key_help,
  pad_start) -> bool` (~line 3301) returning `key_help || pad_start`
  (rebindable help key or gamepad Start just-pressed; OR). `update_hud`
  (~lines 8365-8394) reads the first gamepad once
  (`pad.is_some_and(|p| p.pressed(GamepadButton::Select))` /
  `pad.is_some_and(|p| p.just_pressed(GamepadButton::Start))`), computes
  `show_board = scoreboard_visible(scoreboard_view_held(keys.pressed(KeyCode::Tab),
  pad_select_held), local.lobby_state == 2) && !hide_hud` (~lines
  8375-8378), and originally flipped `hud.help_visible` when
  `help_toggle_requested(keys.just_pressed(bindings.help), pad_start)`
  (~lines 8392-8394; since #1145 the flip is gated to gameplay via
  `help_toggle_in_game(keys.just_pressed(bindings.help), pad_start,
  menu_open)` ~line 8481 so menu-open presses never change the hidden
  state). Missing gamepad entity yields `None`, keeping keyboard
  behavior identical; menu/F10 hide gates, `scoreboard_visible`,
  `help_overlay_text` (exact 5-line text at #1118; now 7 lines since #1124,
  pointer line notes `(or pad A)` since #1139)
  and gamepad menu/gameplay mappings
  are unchanged; module header docs (~lines 60-72) updated. Tests
  `gamepad_scoreboard_select_held_truth_table_and_visible` (~line 15385)
  and `gamepad_start_toggles_help_overlay_request` (~line 15429) added
  (existing scoreboard/help tests unchanged; 1071 tests at merge: 1069
  baseline + 2).
- Controls screen gamepad utility info line (#1120): `crates/client/src/menu.rs`
  `controls_lines` (~lines 214-239) now returns 19 fixed lines, adding one
  entry (~line 235) immediately after the `Gamepad menus: D-pad navigate /
  Left-Right adjust / A select / B back` line (~line 234) and before
  `In-game keys: ...` (~line 236): `Gamepad info: Select: scoreboard /
  Start: help`, making #1118's HUD gamepad controls (hold Select for the
  scoreboard, press Start to toggle the help overlay) discoverable in-game.
  Existing lines/order are unchanged; the doc comment (~lines 202-213)
  mentions the fixed gamepad utility actions line matching `hud.rs` next to
  the existing graphics/screenshot, gamepad gameplay actions, gamepad menu
  navigation and fixed-order/deterministic/one-entry-per-line/read-only
  notes; the auto-sized `panel_node()` Controls panel fits the 19 lines
  without layout changes and no gameplay/HUD code changed. Existing
  controls_lines tests pass unchanged; test
  `controls_lines_document_gamepad_info_line` (~line 4503: exact line,
  tokens, ordering after `Gamepad menus:` and before `In-game keys:`,
  deterministic, single-line, custom keyboard bindings leave it fixed and
  keep the same line count) added; 1072 tests at merge (1071 baseline + 1).
- Distinct zone warning alert sound (#1122): `crates/client/src/audio.rs`
  bug fix: #1105 excluded both critical alerts `SfxEvent::LowHealth` and
  `SfxEvent::ZoneWarning` from variation (always neutral pitch 1.0, gain
  0.0 dB, variant 0), but both still mapped to the same
  `"sfx/bong_001.ogg"` in `ProcessedCue::asset_path`, so the low-health
  warning and the zone-shrink warning were literally indistinguishable by
  ear. `asset_path` (~line 1356) now keeps
  `SfxEvent::LowHealth => "sfx/bong_001.ogg"` unchanged and changes
  `SfxEvent::ZoneWarning => "sfx/error_001.ogg"` (Kenney Interface Sounds
  error tone), with a comment (~lines 1438-1441) explaining that both
  alerts skip variation so each needs its own asset to stay
  distinguishable. `SfxEvent::PurchaseFail => n4("error")` is unchanged
  (variant 0 still resolves to `"sfx/error_001.ogg"`; sharing the generic
  error bank is fine), and priorities/groups/variation/loudness are
  unchanged (LowHealth remains Critical, ZoneWarning High). Test
  `alert_cues_use_distinct_assets` (~line 3299) added: LowHealth asset
  `Some("sfx/bong_001.ogg")`, ZoneWarning asset
  `Some("sfx/error_001.ogg")`, both `Some` and distinct, repeated lookups
  deterministic, variant-independent across variants 0..=5 for both
  alerts, and PurchaseFail still `Some("sfx/error_001.ogg")`. Existing
  audio tests pass unchanged; 1073 tests at merge (1072 baseline + 1).
- Gamepad controls in the help overlay (#1124): `crates/client/src/hud.rs`
  usability gap: the in-game help overlay (opened by H or gamepad Start
  since #1118) listed only keyboard/mouse controls even though controller
  support was completed across #1099/#1108/#1114/#1118, so controller
  players opening help learned nothing about gamepad bindings.
  `help_overlay_text` (~lines 3278-3303) now returns 7 newline-separated
  lines (was 5); lines 0-3 and the final gfx line are byte-identical to
  before, with two new fixed gamepad lines inserted immediately before the
  final gfx line: line 4 `pad: LeftStick move  RightStick look  RB fire  LB
  grapple  LT sprint  A jump  B slide  X reload  Y pick up` (gamepad
  labels later corrected to `RT fire  LT grapple  LB sprint` in #1157)
  and line 5 `pad: D-pad Left/Right cycle weapons  Select scoreboard
  Start help`
  (two spaces between items; gfx stays final at line 6 so existing
  `ends_with` semantics hold). Doc comment (~lines 3278-3287) and module
  header help-overlay docs (~lines 61-68) updated for the 7-line layout/two
  fixed gamepad lines; `help_toggle_requested`, scoreboard helpers,
  `update_hud` and overlay spawn node untouched. Existing test
  `help_text_mentions_fullscreen_key` (~line 22870) updated minimally for
  the intentional layout change (7 lines, `gfx_line = lines[6]`, custom
  text 7 lines with exact gfx suffix; all token/order/rebinding/`ends_with`/
  line-3 utility-key assertions kept); new test
  `help_overlay_text_lists_gamepad_controls` (~line 22932: 7 lines, exact
  lines 4/5, line-4/line-5 token order, line 6 starts `gfx: F2 quality`, no
  `\r`, deterministic, custom bindings keep lines 4/5 identical and gfx
  final) added; 1074 tests at merge (1073 baseline + 1).
- Tools: `.vox` (MagicaVoxel) importer, deterministic replay digest,
  jitter/loss queue, asset fetch + credits scripts.

Caveats and not there yet, honestly:

- Downloaded art is partial: Blocky Characters GLBs are the remote
  player models and the Kenney Voxel Kit is in `assets/models/`, but
  skin-specific archetypes and a weapon viewmodel model are still
  placeholders (`assets/MISSING.md`).
- FSR2 temporal upscaling and CMAA2 are not ported. Re-checked
  2026-12-11 (`docs/FSR_SPIKE.md` addendum): the Rust/WGSL FSR2 port
  `sp-fidelity` needs device features doubtful on UHD 620-class
  Vulkan 1.1 and has Metal-only conformance; CMAA2's reference is a
  multi-kernel HLSL compute port. Both are dedicated milestones, not
  session work. FSR1 spatial + Bevy TAA temporal are in. Frame
  generation remains NO-GO for v1.
- No UHD 620-class measurement exists (no such hardware here): dev
  numbers only (`docs/PERF.md`). Run `tools/bench_lowend.sh` on target
  hardware to fill the budget table.
- The 400 m map exists behind `BR_MAP=large400` (1600² upscaled
  procedural map; slower startup and ~246 MB grid payload — see
  `docs/PERF.md`). The default remains the 64 m test map, with the
  server zone start radius set to 40 m on the 64 m maps and 160 m on
  large400.
- Weapon switching (1/2/3, Q for previous, mouse wheel cycles owned
  slots while pointer-locked, gamepad D-pad Left/Right cycles owned
  slots inside `can_interact`) and floor-loot pickup
  (E or gamepad North, range + line-of-sight validated server-side, 3-slot
  inventory; gamepad West reloads like R, manual reload from either
  input is ignored while dead since #1128, and an in-flight reload timer
  is cancelled on death so it cannot refill ammo while dead since #1132) are
  in, with per-weapon ammo/reload sync; running a magazine dry starts the
  reload locally and sends the server `Reload` request at the same edge,
  so both reload windows stay aligned. Loot placement is a small fixed
  table (snapped to terrain on the procedural map), or the BRMP file's
  authored loot points when it embeds any (server-consumed since
  PR #132; `mapcheck` validates them, PR #133).
- The seeded procedural map (`crates/shared/src/mapgen.rs`, houses/tower/
  plateau, BRMP format, `mapcheck` tool) is live behind
  `BR_MAP=procedural`: one remap layer (`shared::voxel::build_active_map`)
  translates its palette into gameplay ids, and server/renderer/
  prediction all select it together, with spawns/loot snapped to its
  terrain. Default stays the fixed test map. Footstep surfaces key off
  the rendered material id, so they read correctly on both maps.
- Procedural terrain detail: two carved lakes + a meandering south river
  (water fill to y=8 voxels, sand banks/beds), snow caps on high spots,
  ground-texture patches, taller layered-canopy trees in the cover
  scatter, plus rocks/flowers/shrubs on dry grass. Render-side voxel
  clouds (two merged meshes: sun-shaded low layer + thin high wispy
  layer, each drifting at its own speed, +2 draw calls) hang over both
  maps.
  Water is pass-through: you swim (sink slowly, jump to rise), with no
  drowning in v1.

## How it's put together

```
crates/shared   pure simulation. No rendering, no sockets.
  movement.rs     step(): the one function client and server both run
  voxel.rs/world.rs  the grid is the collision world; DDA raycast,
                     swept AABB, ground probes, build_test_map()
  netcode.rs      input queues, reconciliation, interpolation buffer,
                  clock sync, lag-comp history, interest management
  protocol.rs     versioned postcard packets, quantized snapshots,
                  everything under 1200 bytes
  data.rs         weapons/skins tables, daily shop, Store trait
  combat.rs/zone.rs  damage falloff, shield/health, zone shrink curve
crates/server   headless authoritative server (Bevy MinimalPlugins)
  sim.rs          ServerSim: players, queues, firing, zone, bots harness
  store.rs        SqliteStore (rusqlite, bundled)
crates/client   prediction, camera, rendering, HUD, audio
  render.rs       greedy meshing + baked AO, presets, AA modes
  chunk_stream.rs camera-relative chunk spawn/despawn, LOD bands
                  (Far = 2x-decimated meshes), preset-following config
  game.rs         FPS input, prediction/reconciliation, remote players,
                  grapple rope, tracers, viewmodel
  hud.rs          health/shield/ammo, F1 netcode overlay, help
  audio.rs        spatial audio manager, voice pool, occlusion
crates/tools    fake lag, .vox import + dump/BRMP writes, mapcheck
                  validation, mapbench stats/stream-sim, replay, credits
data/           config.ron, weapons.ron, skins.ron — all tuning here
assets/         MANIFEST.csv, MISSING.md, generated CREDITS.md
docs/           decisions, contracts, perf notes, AA test plan
tools/          fetch_assets.py, gen_credits.py, convert_sfx.sh
```

Three rules shape the code:

1. The server never accepts a position. Clients send inputs; the server
   runs the same `step()` and tells clients what happened. Every network
   message is sanitized, range-checked and rate-limited on arrival.
2. Tunables live in `data/config.ron` (mirrored by `Config::default()`),
   weapons in `data/weapons.ron`, skins in `data/skins.ron`. Adding a
   skin is one RON row — rarity, price, palette index — no code change.
   Skin rows are data-only for now: remote players render the downloaded
   Blocky Characters GLBs (four variants rotating by player id), with
   palette-swapped shared cuboid parts as the fallback when the GLBs are
   absent.
3. Assets are downloaded, never made. Code can convert, split and
   re-palette them; nobody draws or synthesizes replacement art. Missing
   pieces are named `PLACEHOLDER_*` and tracked in `assets/MISSING.md`
   with search queries.

The design document is [`plan.md`](plan.md). It is long, and it is the
source of truth for milestone acceptance tests. Where the code deviates
(and it does, knowingly, in a few places), `docs/DECISIONS.md` says so and
why.

## Match flow (current implementation)

Spawn on the plateau → move/shoot with prediction → server validates
grapples and shots (rewound up to 250 ms) → zone shrinks every 90 s and
hurts more each stage → last player alive gets the win event. Shop
purchases are server-validated against the daily rotation; token names,
prices and rarities come from the data files. There is no real-money
purchase path, by design.

## Performance

Budgets from the design: 720p60 on integrated Vulkan 1.1 hardware, under
1500 draw calls, under 15 KB/s down and 3 KB/s up per player, simulation
fixed at 60 Hz in `FixedUpdate`. These are targets, not measurements on
target hardware — nobody here has a UHD 620 on the bench.

What we can say from the dev machine (Ryzen 7 7840HS, Radeon 780M, RADV):
the test map meshes to about 26k triangles across 64 chunks at startup,
so chunk draw calls are nowhere near the budget on this map. The
400 m map now exists behind `BR_MAP=large400`: spawn-everything would
need 2,759 chunk meshes (over the 1500 budget), chunk streaming/LOD
has since landed, and per-frame counts on target hardware remain
unmeasured (`docs/PERF.md`).

To approximate a low-end machine:

```sh
taskset -c 0,1 cargo run --release -p client   # pin to 2 cores
```

plus a 720p window. The F1 overlay shows frame time, ping, pending
inputs, last reconciliation error and bandwidth. `docs/PERF.md` has the
procedure and an empty results table waiting for real hardware numbers.
If you measure, please fill the table in rather than quoting the budgets
here as results.

Release profile notes: thin LTO, `codegen-units = 1`, stripped,
`panic = "abort"`. Dev builds use `opt-level = 1` with dependencies at
`opt-level = 3`, and Bevy is pulled with `default-features = false` plus
only the features each binary needs, which keeps shader/pipeline count
down. Shipped builds should target `x86-64-v2`, never `target-cpu=native`.

## Assets

Everything artistic is fetched, not created (see the policy in
`plan.md`). Downloaded so far (395 files, hashes in
`assets/SHA256SUMS.txt`, evidence in `docs/ASSETS_DOWNLOADED.md`):
Kenney Voxel Kit + Blocky Characters (CC0), Kenney Impact/Interface
Sounds + Music Jingles (CC0, converted via `tools/convert_sfx.sh`),
Tabasco gunshots from OpenGameArt (CC-BY 3.0 by the in-zip license —
attribution required, recorded), and round-3 ambience/whiz-by/
footstep/viewmodel/archetype candidates (CC0/CC-BY, per-file in the
manifest; see Round 3 in `docs/ASSETS_DOWNLOADED.md`). `assets/MANIFEST.csv` is the ledger:
source URL, author, license, attribution flag, whether we modified it.
`tools/gen_credits.py` turns it into `assets/CREDITS.md`, shown on the
in-game credits screen.

`tools/fetch_assets.py` downloads only rows already in the manifest,
verifies SHA-256 when a hash column is present, and refuses to overwrite
a file whose hash changed. It contains no URLs of its own.

`tools/convert_sfx.sh` is the audio prep pipeline (48 kHz, mono for
positional sources, loudness normalization, click-free fades) used to
prepare the converted SFX sets.

Preferred licenses, in order: CC0/public domain, then attribution-only
licenses that allow commercial use. NC/ND/GPL-art and unclear licenses
are rejected. `assets/MISSING.md` lists every needed model and sound
with candidate search queries.

## Editing the data

- `data/config.ron` — movement, grapple, netcode rates, zone, health.
  The file must stay a complete Config map; `cargo test -p shared` checks
  the round-trip.
- `data/weapons.ron` — damage, headshot multiplier, fire interval, mag,
  reload, range, pellets, automatic. The server loads this when present
  and falls back to defaults baked into `crates/server/src/sim.rs`.
- `data/skins.ron` — id, name, archetype, rarity, price in tokens, mesh
  placeholder, palette/atlas index, and `licensed`/`license_ref` fields
  reserved for future collaborations. Cosmetics only; nothing in this
  file may affect stats.

Token currency is called "VOX TOKEN" in config. It is a placeholder name
from the design doc's open bracket, changeable in one place.

## Development

The workspace was built in parallel branches (one per subsystem), each
landing as a pull request. Contracts between crates — frozen signatures
in `shared`, file ownership per branch — are written down in
`docs/CONTRACTS.md`. If you reshape a frozen signature, expect to update
every crate that calls it in the same change.

Useful checks before pushing:

```sh
cargo test
cargo fmt --check
```

Conventional Commits, please (`feat(server): ...`, `fix(shared): ...`).
Clippy should stay clean for the files you touch.

## License

Code: MIT or Apache-2.0, as declared in the workspace `Cargo.toml`.
Downloaded assets keep their own licenses, recorded row-by-row in
`assets/MANIFEST.csv` and rendered into `assets/CREDITS.md`.
