//! HUD: health/shield bars (ghost trail + damage flash), ammo counter +
//! reload bar, dynamic spread crosshair, hitmarker, kill feed, compass,
//! zone/alive status, token line, countdown, low-HP/damage/shield-hit
//! vignette, death screen, F1 debug, H help.
//! All Bevy 0.20 UI nodes/text (native window res; render scale only
//! affects the 3D pass). Text refreshes at ~10 Hz; bar widths/colours are
//! per-frame `Val`/`Color` writes with no allocation.
//!
//! Data sources (existing client-side protocol state only — no fabricated
//! values; `game.rs` HUD-state feed feeds the counters):
//! - HP/shield: `LocalPlayer.state` (Ack scalars) vs `LocalWorld.cfg` maxes.
//! - Ammo: `LocalPlayer.ammo`/`reloading` (AmmoUpdate + HitConfirm carry
//!   the authoritative counts; reload duration from the weapon def).
//! - Hitmarker: `hitmarker_timer` + last HitConfirm (damage/killed).
//! - Compass: `CameraState.yaw` (local camera heading).
//! - Zone/alive: ZoneWarning radius (`LocalPlayer.zone_radius`) + cfg
//!   shrink interval counted from the local Live transition; alive =
//!   snapshot remotes with health > 0 plus self (interest-managed
//!   snapshots may undercount distant players — labelled as observed).
//! - Kill feed: own HitConfirm kills + remote snapshot health -> 0
//!   transitions (protocol carries no killer/victim ids for others).
//! - Token: balance is NOT in the protocol (server wallet only); shows
//!   the last server-revealed balance parsed from a failed-purchase
//!   ShopResult reason, else "—". Kills beside it are real.
//! - Damage direction indicator: intentionally absent. `HitConfirm`
//!   is outbound-only {seq, damage, killed, ammo_left} — no attacker
//!   or direction — and inbound damage has no event (Ack health delta
//!   only), so a direction arrow would be invented data.

use bevy::prelude::*;
use shared::movement::GrapplePhase;
use std::collections::{HashMap, VecDeque};

use crate::game::{CameraState, KeyBindings, LocalPlayer, LocalWorld, NetClient, RemotePlayers};

/// Server countdown length: 180 ticks at 60 Hz (server `COUNTDOWN_TICKS`).
/// `LobbyUpdate` carries no ticks-remaining field, so the big countdown
/// numbers count down locally from the state-1 broadcast and end when
/// `MatchStart`/state 2 arrives.
const COUNTDOWN_S: f32 = 3.0;
const GHOST_DELAY_S: f32 = 0.6;
const GHOST_DRAIN_PER_S: f32 = 0.35;
const FEED_MAX: usize = 5;
const FEED_TTL_S: f32 = 6.0;
const LOW_HP_FRAC: f32 = 0.30;
/// Shield hit feedback: flash decays at the same 2.5/s rate as the health
/// `flash`, a drop of more than 0.5 shield points triggers it, the fill
/// pulses bright while `shield_flash > 0.05`, and the bar's ghost trail
/// reuses the health `GhostBar` timing (`GHOST_DELAY_S` / drain rate).
const SHIELD_FLASH_DECAY_PER_S: f32 = 2.5;
const SHIELD_HIT_DROP: f32 = 0.5;
const SHIELD_FLASH_TINT_MIN: f32 = 0.05;
const SHIELD_COLOR: Color = Color::srgb(0.35, 0.75, 1.0);
const SHIELD_FLASH_COLOR: Color = Color::srgb(0.55, 0.85, 1.0);
const SHIELD_GHOST_COLOR: Color = Color::srgb(0.82, 0.95, 1.0);
/// Vignette palette. Health damage and the low-HP pulse stay red
/// (`vignette_alpha`, up to 0.35 on a fresh hit); a shield-only hit tints
/// the frame blue at up to 0.28 alpha, and red wins whenever its alpha is
/// at least the blue one (so a health hit always dominates a shield hit).
const VIGNETTE_RED_RGB: [f32; 3] = [1.0, 0.08, 0.04];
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

#[derive(Resource)]
pub struct HudState {
    debug_visible: bool,
    help_visible: bool,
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
    feed: VecDeque<(String, f32)>,
    prev_remote_health: HashMap<u16, u8>,
    prev_kills: u32,
    prev_lobby_state: u8,
    state_elapsed: f32,
    live_elapsed: f32,
    countdown_shown: u32,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            debug_visible: true,
            help_visible: false,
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
            prev_lobby_state: 2,
            state_elapsed: 0.0,
            live_elapsed: 0.0,
            countdown_shown: u32::MAX,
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
/// ±60°, centre bracketed. Pure (unit-tested).
fn compass_line(yaw: f32) -> String {
    let heading = bearing_deg(yaw);
    let mut strip = String::with_capacity(48);
    for off in -4..=4i32 {
        let b = (heading + off as f32 * 15.0).rem_euclid(360.0);
        let snapped = (b / 15.0).round() * 15.0;
        let sym: &str = match snapped.rem_euclid(360.0) as u32 {
            0 => "N",
            90 => "E",
            180 => "S",
            270 => "W",
            v if v % 45 == 0 => "+",
            _ => ".",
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
        [
            VIGNETTE_RED_RGB[0],
            VIGNETTE_RED_RGB[1],
            VIGNETTE_RED_RGB[2],
            red_a,
        ]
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

/// Top-left pixel offset `(left, top)` of one crosshair tick relative to
/// the centre anchor, for the current `gap`. Pure; shared by `spawn_hud`
/// (rest pose) and `update_hud` so the first rendered frame already
/// matches the driven layout.
fn crosshair_tick_offset(vertical: bool, positive: bool, gap: f32) -> (f32, f32) {
    let axis = if positive { gap } else { -gap - CROSS_TICK_LEN };
    let half = -CROSS_TICK_W * 0.5;
    if vertical { (half, axis) } else { (axis, half) }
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

fn feed_push(feed: &mut VecDeque<(String, f32)>, msg: String) {
    feed.push_front((msg, 0.0));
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
/// One of the four centre crosshair ticks. `vertical` picks a tall thin
/// bar (top/bottom), `positive` picks the +side of the axis.
#[derive(Component)]
struct CrosshairTick {
    vertical: bool,
    positive: bool,
}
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
#[derive(Component)]
struct TokenText;
#[derive(Component)]
struct CompassText;
#[derive(Component)]
struct StatusText;
#[derive(Component)]
struct CountdownText;
#[derive(Component)]
struct KillFeedText;
/// Fill bars + vignette pieces (single &mut Node/BackgroundColor query).
#[derive(Component)]
struct UiFill;

/// Marker on the bottom-left/right HUD panel containers (bars + their
/// numeric texts). Hidden while a menu screen is open.
#[derive(Component)]
struct HudPanel;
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
    health: Option<&'w HealthText>,
    ammo: Option<&'w AmmoText>,
    ammo_sub: Option<&'w AmmoSubText>,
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
    feed: Option<&'w KillFeedText>,
    vis: Option<&'w mut Visibility>,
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
        .add_systems(Update, update_hud);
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
    let e = child_text(&mut commands, br, "--", 42.0, Color::WHITE);
    commands.entity(e).insert(AmmoText);
    let e = child_text(&mut commands, br, "", 14.0, Color::srgb(0.8, 0.85, 0.9));
    commands.entity(e).insert(AmmoSubText);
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
        34.0,
        Color::WHITE,
    );
    commands.entity(e).insert(HitmarkerText);
    commands.entity(e).insert(Visibility::Hidden);
    let e = text_node(
        &mut commands,
        "",
        abs(Val::Percent(48.6), Val::Percent(40.0), Val::Auto, Val::Auto),
        16.0,
        Color::srgb(1.0, 0.85, 0.5),
    );
    commands.entity(e).insert(HitSubText);
    commands.entity(e).insert(Visibility::Hidden);
    // Big centre countdown (lobby state 1 only).
    let e = text_node(
        &mut commands,
        "",
        abs(Val::Percent(46.5), Val::Percent(33.0), Val::Auto, Val::Auto),
        92.0,
        Color::srgb(0.95, 0.85, 0.40),
    );
    commands.entity(e).insert(CountdownText);
    commands.entity(e).insert(Visibility::Hidden);
    // Above ammo: grapple state/cooldown.
    let e = text_node(
        &mut commands,
        "grapple",
        abs(Val::Auto, Val::Auto, Val::Px(16.0), Val::Px(96.0)),
        15.0,
        Color::srgb(1.0, 0.8, 0.4),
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
        Color::WHITE,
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
    let e = text_node(
        &mut commands,
        "",
        abs(Val::Auto, Val::Px(168.0), Val::Px(12.0), Val::Auto),
        14.0,
        Color::srgb(1.0, 0.8, 0.55),
    );
    commands.entity(e).insert(KillFeedText);
    commands.entity(e).insert(Visibility::Hidden);
    // Centre death screen (hidden while alive).
    let e = text_node(
        &mut commands,
        "death",
        abs(Val::Percent(40.0), Val::Percent(40.0), Val::Auto, Val::Auto),
        28.0,
        Color::srgb(1.0, 0.25, 0.2),
    );
    commands.entity(e).insert(DeathText);
    commands.entity(e).insert(Visibility::Hidden);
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
    // Panels + text rows both fetch Visibility mutably -> ParamSet.
    // The crosshair ticks join in for the same reason (Node/BackgroundColor
    // are also touched by `fills`, so they need disjoint access).
    mut panels_texts: ParamSet<
        '_,
        '_,
        (
            Query<&mut Visibility, With<HudPanel>>,
            Query<HudTextRow>,
            Query<CrosshairTickRow>,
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
    // Menu gate: HUD panels + sibling texts hide while any menu screen
    // is open (in-game HUD must not render over the main/settings UI).
    let menu_open = menu
        .as_deref()
        .is_some_and(|m| m.screen != crate::menu::MenuScreen::Hidden);
    for mut v in &mut panels_texts.p0() {
        *v = if menu_open {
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
    let countdown: Option<u32> = if local.lobby_state == 1 {
        Some(countdown_num(hud.state_elapsed, COUNTDOWN_S))
    } else {
        None
    };

    // Kill feed ageing + events (own kills, observed remote deaths).
    for (_, age) in hud.feed.iter_mut() {
        *age += dt;
    }
    while hud.feed.back().is_some_and(|(_, a)| *a > FEED_TTL_S) {
        hud.feed.pop_back();
    }
    if local.kills > hud.prev_kills {
        hud.prev_kills = local.kills;
        feed_push(&mut hud.feed, "You > kill confirmed".to_string());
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
            feed_push(&mut hud.feed, format!("#{id} eliminated"));
        }
    }

    // Bar fills (per frame Val writes, no alloc).
    let reload_frac = if local.reloading > 0.0 && local.weapon.reload_s > 0.0 {
        (1.0 - local.reloading / local.weapon.reload_s).clamp(0.0, 1.0)
    } else {
        frac(local.ammo as f32, local.weapon.mag_size as f32)
    };
    // Frame vignette: red for health damage / low HP, blue for shield-only
    // hits (see vignette_rgba for the palette and dominance rule). Zero
    // alpha while any menu is open.
    let vig = if menu_open {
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
    let hp_color = if hud.flash > 0.05 || hp_frac < LOW_HP_FRAC {
        Color::srgb(0.92, 0.28, 0.20)
    } else {
        Color::srgb(0.25, 0.85, 0.35)
    };
    // Shield fill pulses bright cyan-white while a shield hit is fresh,
    // then settles back to the spawn colour SHIELD_COLOR.
    let shield_color = if hud.shield_flash > SHIELD_FLASH_TINT_MIN {
        SHIELD_FLASH_COLOR
    } else {
        SHIELD_COLOR
    };
    let reload_color = if local.reloading > 0.0 {
        Color::srgb(0.95, 0.75, 0.30)
    } else if low_ammo && local.state.alive {
        Color::srgb(0.92, 0.28, 0.20)
    } else {
        Color::srgb(0.55, 0.62, 0.72)
    };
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

    // Dynamic crosshair: spread from horizontal speed, recoil/muzzle heat
    // and airtime; wider + dimmed while reloading, hidden with a menu open
    // or while dead. Only Val/Color writes, no allocation.
    let hs = if local.state.vel.x.is_finite() && local.state.vel.z.is_finite() {
        local.state.vel.x.hypot(local.state.vel.z)
    } else {
        0.0
    };
    let gap = crosshair_gap(
        hs,
        cfg.sprint_speed,
        local.recoil,
        local.muzzle_timer,
        !local.state.grounded,
        local.reloading > 0.0,
    );
    let cross_show = !menu_open && local.state.alive;
    let cross_color = if local.reloading > 0.0 {
        CROSS_RELOAD_COLOR
    } else {
        CROSS_COLOR
    };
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
        if !local.interact_prompt.is_empty() {
            sub.push('\n');
            sub.push_str(&local.interact_prompt);
        }
        sub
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
        if local.grapple_rejected_timer > 0.0 {
            "GRAPPLE REJECTED".to_string()
        } else {
            match local.state.grapple.phase {
                GrapplePhase::Attached => "GRAPPLE ATTACHED".to_string(),
                GrapplePhase::Cooldown => {
                    format!("GRAPPLE CD {:.1}s", local.state.grapple.cooldown_timer)
                }
                GrapplePhase::Ready => "GRAPPLE READY".to_string(),
            }
        }
    });
    let frame_ms = if hud.fps > 0.0 { 1000.0 / hud.fps } else { 0.0 };
    let debug_line: Option<String> = refresh.then(|| {
        format!(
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
        )
    });
    let help_line: Option<String> = if hud.help_visible && refresh {
        Some(format!(
            "move {:?}/{:?}/{:?}/{:?}  jump {:?}  slide {:?}  sprint {:?}\ngrapple RMB/{:?}  fire LMB  reload {:?}\nweapons 1/2/3  Q: prev weapon  E: pick up loot\nclick: lock mouse  Esc: unlock  {:?}: debug  {:?}: help",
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
        ))
    } else {
        None
    };
    let remote_alive = remotes.health.values().filter(|h| **h > 0).count();
    let alive = alive_count(remote_alive, local.state.alive);
    let token_line: Option<String> = refresh.then(|| match local.token_balance {
        Some(b) => format!("{} {b} | KILLS {}", cfg.token_display_name, local.kills),
        None => format!("{} - | KILLS {}", cfg.token_display_name, local.kills),
    });
    let compass: Option<String> = refresh.then(|| compass_line(cam.yaw));
    let status: Option<String> = refresh.then(|| {
        format_status(
            local.lobby_state,
            zone_remaining(hud.live_elapsed, cfg.zone_shrink_interval_s),
            local.zone_radius,
            alive,
            local.lobby_total,
            local.lobby_ready.len(),
        )
    });
    let feed_line: Option<String> = refresh.then(|| {
        hud.feed
            .iter()
            .map(|(m, _)| m.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    });

    // Apply to rows in one pass. Text writes only on change.
    for row in panels_texts.p1().iter_mut() {
        let HudTextRowItem {
            mut text,
            color,
            health,
            ammo,
            ammo_sub: ammo_sub_m,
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
            feed: feed_m,
            vis,
        } = row;
        let mut show = !menu_open;
        if health.is_some() {
            if let Some(s) = &health_line
                && **text != *s
            {
                **text = s.clone();
            }
        } else if ammo.is_some() {
            if let Some(s) = &ammo_line
                && **text != *s
            {
                **text = s.clone();
            }
            if let Some(mut c) = color {
                c.0 = if local.reloading > 0.0 {
                    Color::srgb(0.95, 0.75, 0.30)
                } else if low_ammo && local.state.alive {
                    Color::srgb(0.92, 0.28, 0.20)
                } else {
                    Color::WHITE
                };
            }
        } else if ammo_sub_m.is_some() {
            if let Some(s) = &ammo_sub
                && **text != *s
            {
                **text = s.clone();
            }
        } else if grapple.is_some() {
            if let Some(s) = &grapple_line
                && **text != *s
            {
                **text = s.clone();
            }
        } else if hit.is_some() {
            show = show && show_hit;
            if let Some(mut c) = color {
                c.0 = if local.last_hit_killed {
                    Color::srgb(1.0, 0.25, 0.18)
                } else {
                    Color::WHITE
                };
            }
        } else if hit_sub_m.is_some() {
            show = show && show_hit;
            if let Some(s) = &hit_sub
                && **text != *s
            {
                **text = s.clone();
            }
        } else if countdown_m.is_some() {
            let cd_show = countdown.is_some();
            show = show && cd_show;
            if cd_show && hud.countdown_shown != countdown.unwrap_or(0) {
                hud.countdown_shown = countdown.unwrap_or(0);
                **text = countdown.unwrap().to_string();
            }
            if !cd_show {
                hud.countdown_shown = u32::MAX;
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
        } else if status_m.is_some() {
            if let Some(s) = &status
                && **text != *s
            {
                **text = s.clone();
            }
        } else if feed_m.is_some() {
            show = show && !hud.feed.is_empty();
            if let Some(s) = &feed_line
                && **text != *s
            {
                **text = s.clone();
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
        for i in 0..(FEED_MAX + 3) {
            feed_push(&mut feed, format!("m{i}"));
        }
        assert_eq!(feed.len(), FEED_MAX);
        assert_eq!(feed.front().unwrap().0, format!("m{}", FEED_MAX + 2));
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
}
