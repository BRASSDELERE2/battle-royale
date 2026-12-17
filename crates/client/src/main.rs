//! Client binary: Bevy app/window/render setup, module wiring (the
//! `*::install` calls in `main`), the performance overlay, and the
//! `BR_SCREENSHOT` capture driver. Gameplay, rendering, audio and UI live
//! in the sibling `crates/client/src/*.rs` modules installed from here.

use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{Backends, RenderCreation, WgpuSettings};
use bevy::render::view::window::screenshot::{Screenshot, save_to_disk};
use bevy::window::WindowResolution;
use bevy_seedling::prelude::*;

mod ambient_fx;
#[allow(dead_code)] // module exposes a pub API of which the client consumes only part
mod audio;
mod chunk_stream;
mod fsr1;
mod game;
mod grapple_aim;
mod hud;
mod loot_visual;
mod menu;
mod render;
mod screenshot_key;
mod sky;
mod vfx;
mod zone_fx;
#[derive(Resource, Default)]
struct PerfOverlay {
    frames: u32,
    acc: f32,
    fps: f32,
}

fn spawn_scene(mut commands: Commands) {
    // Lighting
    commands.spawn((
        DirectionalLight::default(),
        Transform::from_xyz(20.0, 40.0, 20.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // World camera: initial transform only; game.rs adopts it as `WorldCamera`
    // and drives it from the predicted player state every frame.
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(8.0, 6.0, 12.0).looking_at(Vec3::new(0.0, 1.0, 0.0), Vec3::Y),
    ));
}

fn spawn_overlay(mut commands: Commands) {
    commands.spawn((
        Text::new("starting…"),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(12.0),
            top: Val::Px(12.0),
            ..default()
        },
        TextFont {
            font_size: FontSize::Px(16.0),
            ..default()
        },
        PerfOverlayText,
        Name::new("PerfOverlay"),
    ));
}

fn alloc_placeholder_mesh(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // PLACEHOLDER_* cube — real voxel chunk meshing replaces this.
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.45, 0.65, 0.95))),
        Transform::from_xyz(0.0, 0.5, 0.0),
        Name::new("PLACEHOLDER_cube"),
    ));
}

fn update_overlay(
    time: Res<Time>,
    mut perf: ResMut<PerfOverlay>,
    mut texts: Query<&mut Text, With<PerfOverlayText>>,
) {
    perf.frames += 1;
    perf.acc += time.delta_secs();
    if perf.acc >= 0.5 {
        perf.fps = perf.frames as f32 / perf.acc;
        perf.frames = 0;
        perf.acc = 0.0;
        let frame_ms = if perf.fps > 0.0 {
            1000.0 / perf.fps
        } else {
            0.0
        };
        let label = format!(
            "{:.0} FPS  {:.2} ms/frame\nbackend: Vulkan|GL requested (wgpu picks adapter)",
            perf.fps, frame_ms
        );
        for mut text in texts.iter_mut() {
            **text = label.clone();
        }
    }
}

#[derive(Component)]
struct PerfOverlayText;

/// `BR_SCREENSHOT=<path.png>` capture driver (see `screenshot_tick`).
#[derive(Resource)]
struct ScreenshotRequest {
    path: String,
    frames: u32,
    menu_shot: bool,
    world_shot: bool,
    exit_sent: bool,
}

/// Derives the main-menu capture path from the `BR_SCREENSHOT` world path.
///
/// If `path` ends in `.png`, the suffix is replaced with `_menu.png`, so
/// `shots/run.png` becomes `shots/run_menu.png` and a bare `.png` becomes
/// `_menu.png`. Any other path (including one with a non-png extension or no
/// extension at all) gets `.menu.png` appended instead, so `shots/run`
/// becomes `shots/run.menu.png` and `run.jpg` becomes `run.jpg.menu.png`.
/// Pure and deterministic.
pub fn screenshot_capture_menu_path(path: &str) -> String {
    if let Some(prefix) = path.strip_suffix(".png") {
        format!("{prefix}_menu.png")
    } else {
        format!("{path}.menu.png")
    }
}

/// Returns the destination parent directory that must exist before writing a
/// screenshot to `path`.
///
/// An empty `path` yields `None`, as does a path with no parent component,
/// such as a bare relative file name like `run.png` or `run`, or one whose
/// parent component is empty. Otherwise the non-empty parent is returned as
/// an owned `PathBuf`, so `shots/run.png` yields `Some(PathBuf::from("shots"))`
/// and `a/b/c.png` yields `Some(PathBuf::from("a/b"))`. Pure and
/// deterministic.
pub fn screenshot_parent_dir(path: &str) -> Option<std::path::PathBuf> {
    if path.is_empty() {
        return None;
    }
    let parent = std::path::Path::new(path).parent()?;
    if parent.as_os_str().is_empty() {
        None
    } else {
        Some(parent.to_path_buf())
    }
}

/// Creates the parent directory for a screenshot path, if it has one.
///
/// Failures are reported on stderr and never panic, so a capture attempt can
/// still proceed and report its own error.
fn ensure_screenshot_parent(path: &str) {
    if let Some(dir) = screenshot_parent_dir(path)
        && let Err(e) = std::fs::create_dir_all(&dir)
    {
        eprintln!("BR_SCREENSHOT: cannot create {}: {e}", dir.display());
    }
}

#[cfg(test)]
mod screenshot_path_tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn screenshot_capture_menu_path_splits_png_and_other_paths() {
        assert_eq!(
            screenshot_capture_menu_path("shots/run.png"),
            "shots/run_menu.png"
        );
        assert_eq!(screenshot_capture_menu_path("run.png"), "run_menu.png");
        assert_eq!(
            screenshot_capture_menu_path("shots/run"),
            "shots/run.menu.png"
        );
        assert_eq!(screenshot_capture_menu_path("run.jpg"), "run.jpg.menu.png");
        assert_eq!(screenshot_capture_menu_path(".png"), "_menu.png");
        assert_eq!(screenshot_capture_menu_path("a.png.png"), "a.png_menu.png");
        for path in [
            "shots/run.png",
            "run.png",
            "shots/run",
            "run.jpg",
            ".png",
            "a.png.png",
        ] {
            assert_eq!(
                screenshot_capture_menu_path(path),
                screenshot_capture_menu_path(path)
            );
        }
    }

    #[test]
    fn screenshot_parent_dir_extracts_non_empty_parents() {
        assert_eq!(
            screenshot_parent_dir("shots/run.png"),
            Some(PathBuf::from("shots"))
        );
        assert_eq!(
            screenshot_parent_dir("a/b/c.png"),
            Some(PathBuf::from("a/b"))
        );
        assert_eq!(
            screenshot_parent_dir("shots/sub/run"),
            Some(PathBuf::from("shots/sub"))
        );
        for path in ["shots/run.png", "a/b/c.png", "shots/sub/run"] {
            assert_eq!(screenshot_parent_dir(path), screenshot_parent_dir(path));
        }
        assert_eq!(
            screenshot_parent_dir(&screenshot_capture_menu_path("shots/run.png")),
            Some(PathBuf::from("shots"))
        );
    }

    #[test]
    fn screenshot_parent_dir_none_for_bare_and_empty_paths() {
        assert_eq!(screenshot_parent_dir("run.png"), None);
        assert_eq!(screenshot_parent_dir("run"), None);
        assert_eq!(screenshot_parent_dir(""), None);
        assert_eq!(
            screenshot_parent_dir(&screenshot_capture_menu_path("run.png")),
            None
        );
        for path in ["run.png", "run", ""] {
            assert_eq!(screenshot_parent_dir(path), screenshot_parent_dir(path));
        }
    }
}

/// Frame-counted screenshot for headless render verification:
/// frame 150 captures the main menu to `<path>_menu.png` (or
/// `<path>.menu.png` fallback), frame 160 hides the menu
/// (screenshot mode only), frame 210 captures again to `<path>` so
/// that file shows world + viewmodel, and frame 240 exits. Parent
/// directories are created automatically before each capture, and
/// all captures log `Screenshot saved to …`.
fn screenshot_tick(
    mut commands: Commands,
    mut shot: ResMut<ScreenshotRequest>,
    mut exit: MessageWriter<AppExit>,
    mut menu: Option<ResMut<menu::MenuState>>,
) {
    shot.frames += 1;
    if shot.frames.is_multiple_of(50) {
        eprintln!("BR_SCREENSHOT frame {}", shot.frames);
    }
    if shot.frames == 150 && !shot.menu_shot {
        let menu_path = screenshot_capture_menu_path(&shot.path);
        ensure_screenshot_parent(&menu_path);
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(menu_path));
        shot.menu_shot = true;
    }
    if shot.frames == 160
        && let Some(m) = menu.as_deref_mut()
    {
        m.screen = menu::MenuScreen::Hidden;
        m.ready_sent = true;
    }
    if shot.frames == 210 && !shot.world_shot {
        ensure_screenshot_parent(&shot.path);
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(shot.path.clone()));
        shot.world_shot = true;
    }
    if shot.frames >= 240 && !shot.exit_sent {
        shot.exit_sent = true;
        exit.write(AppExit::Success);
    }
}

fn main() {
    eprintln!(
        "battle-royale client: Bevy 0.20.1, backends=VULKAN|GL, protocol v{}",
        shared::PROTOCOL_VERSION
    );
    // Assets live in <repo>/assets. Bevy 0.20 resolves the asset folder
    // relative to the executable by default (target/debug/assets), which
    // breaks `cargo run` from the workspace root. Point it at the repo
    // assets dir (compile-time manifest path; BR_ASSETS overrides).
    let asset_folder = std::env::var("BR_ASSETS")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").to_string());
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(bevy::asset::AssetPlugin {
                file_path: asset_folder,
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Battle Royale (voxel)".into(),
                    resolution: WindowResolution::new(1280, 720),
                    ..default()
                }),
                ..default()
            })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: Some(Backends::VULKAN | Backends::GL),
                    power_preference: bevy::render::settings::PowerPreference::HighPerformance,
                    ..default()
                })),
                ..default()
            }),
    )
    .add_plugins(SeedlingPlugins)
    .init_resource::<PerfOverlay>()
    .add_systems(
        Startup,
        (spawn_scene, spawn_overlay, alloc_placeholder_mesh),
    )
    .add_systems(Update, update_overlay);
    // Module wiring: each client module hooks its systems/resources in here.
    render::install(&mut app);
    chunk_stream::install(&mut app);
    game::install(&mut app);
    grapple_aim::install(&mut app);
    zone_fx::install(&mut app);
    vfx::install(&mut app);
    ambient_fx::install(&mut app);
    loot_visual::install(&mut app);
    hud::install(&mut app);
    audio::install(&mut app);
    app.add_plugins(fsr1::Fsr1Plugin);
    install_bench(&mut app);
    menu::install(&mut app);
    screenshot_key::install(&mut app);
    if let Ok(path) = std::env::var("BR_SCREENSHOT")
        && !path.is_empty()
    {
        app.insert_resource(ScreenshotRequest {
            path,
            frames: 0,
            menu_shot: false,
            world_shot: false,
            exit_sent: false,
        })
        .add_systems(Update, screenshot_tick);
    }
    app.run();
}

/// `BR_BENCH_SECONDS=20` — collect frame-time samples for N seconds, print
/// avg/p50/p95/max + FPS to stderr, then exit. Used by docs/PERF.md
/// low-end simulation runs (`taskset -c 0,1`, 720p window).
#[derive(Resource)]
struct BenchState {
    deadline_s: f32,
    elapsed_s: f32,
    samples_ms: Vec<f32>,
}

fn install_bench(app: &mut App) {
    let Ok(secs) = std::env::var("BR_BENCH_SECONDS") else {
        return;
    };
    let Ok(secs) = secs.parse::<f32>() else {
        return;
    };
    if secs <= 0.0 {
        return;
    }
    eprintln!("[bench] running {secs}s, collecting frame times...");
    app.insert_resource(BenchState {
        deadline_s: secs,
        elapsed_s: 0.0,
        samples_ms: Vec::new(),
    })
    .add_systems(Update, bench_tick);
}

fn bench_tick(time: Res<Time>, mut bench: ResMut<BenchState>, mut exit: MessageWriter<AppExit>) {
    let dt_ms = time.delta_secs() * 1000.0;
    bench.elapsed_s += time.delta_secs();
    // Skip warm-up first 0.5 s (pipeline compile, world spawn).
    if bench.elapsed_s > 0.5 {
        bench.samples_ms.push(dt_ms);
    }
    if bench.elapsed_s >= bench.deadline_s {
        let mut s = bench.samples_ms.clone();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = s.len();
        if n > 0 {
            let avg = s.iter().sum::<f32>() / n as f32;
            let pct = |p: f32| s[((p * n as f32) as usize).min(n - 1)];
            eprintln!(
                "[bench] frames={} avg_ms={:.3} p50_ms={:.3} p95_ms={:.3} max_ms={:.3} avg_fps={:.1}",
                n,
                avg,
                pct(0.50),
                pct(0.95),
                s[n - 1],
                1000.0 / avg.max(0.001)
            );
        } else {
            eprintln!("[bench] no samples collected");
        }
        exit.write(AppExit::Success);
    }
}
