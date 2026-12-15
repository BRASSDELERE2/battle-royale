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
//! Wiring (see `main.rs`): `crate::screenshot_key::install(&mut app);`

use bevy::prelude::*;
use bevy::render::view::window::screenshot::{Screenshot, save_to_disk};

/// Directory (relative to the client's working directory) where F12 captures
/// are written.
pub const SCREENSHOT_DIR: &str = "screenshots";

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

/// Update: on F12, allocate the next numbered file under [`SCREENSHOT_DIR`]
/// and queue a primary-window capture to it. Runs on every screen and only
/// on the press edge (`just_pressed`), so holding F12 takes one shot.
fn screenshot_hotkey(
    keys: Res<ButtonInput<KeyCode>>,
    mut counter: ResMut<ScreenshotCounter>,
    mut commands: Commands,
) {
    if !keys.just_pressed(KeyCode::F12) {
        return;
    }
    let dir = std::path::Path::new(SCREENSHOT_DIR);
    let _ = std::fs::create_dir_all(dir);
    let name = screenshot_file_name(counter.next);
    counter.next = counter.next.saturating_add(1);
    let path = dir.join(name);
    eprintln!("screenshot: {}", path.display());
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path.to_string_lossy().into_owned()));
}

/// Wire the F12 screenshot key into the client app.
pub fn install(app: &mut App) {
    app.init_resource::<ScreenshotCounter>()
        .add_systems(Startup, init_screenshot_counter)
        .add_systems(Update, screenshot_hotkey);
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
}
