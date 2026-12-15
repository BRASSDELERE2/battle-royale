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
//! [`SCREENSHOT_TOAST_S`] seconds, and [`update_screenshot_toast`] shows it at
//! full opacity before fading linearly over the final [`SCREENSHOT_TOAST_FADE_S`]
//! seconds and hiding it again (no runtime spawn/despawn).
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
/// fades linearly to zero alpha over the last [`SCREENSHOT_TOAST_FADE_S`]
/// seconds.
pub const SCREENSHOT_TOAST_FADE_S: f32 = 0.4;

/// Text shown in the screenshot toast for a capture file name, e.g.
/// `shot_0001.png` -> `Screenshot saved: shot_0001.png`.
pub fn screenshot_toast_line(file_name: &str) -> String {
    format!("Screenshot saved: {file_name}")
}

/// Opacity of the screenshot toast for the remaining `timer` seconds (as a
/// value in `[0.0, 1.0]`). Non-finite or non-positive timers yield `0.0`.
/// While `timer` is at or above [`SCREENSHOT_TOAST_FADE_S`] the toast is fully
/// opaque; below that it fades linearly to zero at `timer == 0.0`.
pub fn screenshot_toast_alpha(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    (timer / SCREENSHOT_TOAST_FADE_S).clamp(0.0, 1.0)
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
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::WHITE),
        TextShadow {
            offset: Vec2::splat(2.0),
            color: Color::srgba(0.0, 0.0, 0.0, 0.8),
        },
        TextLayout::justify(Justify::Center),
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
/// armed line while visible, and fade its alpha out over the final
/// [`SCREENSHOT_TOAST_FADE_S`] seconds. Hidden whenever the timer is zero.
fn update_screenshot_toast(
    time: Res<Time>,
    mut toast: ResMut<ScreenshotToast>,
    mut nodes: Query<(&mut Text, &mut Visibility, &mut TextColor), With<ScreenshotToastText>>,
) {
    let dt = time.delta_secs();
    if dt.is_finite() && dt > 0.0 {
        toast.timer = (toast.timer - dt).max(0.0);
    }
    if !toast.timer.is_finite() {
        toast.timer = 0.0;
    }
    let alpha = screenshot_toast_alpha(toast.timer);
    if alpha <= 0.0 {
        for (_, mut vis, _) in &mut nodes {
            *vis = Visibility::Hidden;
        }
        return;
    }
    for (mut text, mut vis, mut color) in &mut nodes {
        if **text != toast.text {
            **text = toast.text.clone();
        }
        color.0 = Color::srgba(1.0, 1.0, 1.0, alpha);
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
}
