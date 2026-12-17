//! Client binary: Bevy app/window/render setup, module wiring (the
//! `*::install` calls in `main`), the always-on performance overlay (which
//! follows the F10 clean-screenshot HUD toggle through `hud::HudState`), and
//! the `BR_SCREENSHOT` capture driver. Gameplay, rendering, audio and UI live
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
/// Rolling frame counter backing the always-on perf overlay: `frames` and
/// `acc` accumulate between refreshes and `fps` holds the last measurement
/// formatted for display by [`perf_overlay_label`].
#[derive(Resource, Default)]
struct PerfOverlay {
    frames: u32,
    acc: f32,
    fps: f32,
}

/// Whether the always-on top-left performance overlay should be visible for
/// the current clean-screenshot HUD toggle state.
///
/// F10 flips `hud::HudState::hud_hidden` to hide the whole in-game HUD for
/// clean screenshots, but the overlay is spawned by this client binary rather
/// than by the HUD module, so it must follow the same toggle explicitly.
/// Returns `true` while the HUD is shown and `false` while it is hidden. Pure
/// and deterministic.
pub fn perf_overlay_visible(hud_hidden: bool) -> bool {
    !hud_hidden
}

/// Frame time in milliseconds for an FPS reading, preserving the legacy
/// `1000.0 / fps` formula for normal positive readings.
///
/// Non-finite, zero and negative FPS guard to exactly `0.0`, and the quotient
/// is checked for finiteness so extreme inputs can never leak an infinite
/// frame time into the overlay label. Pure and deterministic.
pub fn perf_overlay_frame_ms(fps: f32) -> f32 {
    if !fps.is_finite() || fps <= 0.0 {
        return 0.0;
    }
    let frame_ms = 1000.0 / fps;
    if frame_ms.is_finite() { frame_ms } else { 0.0 }
}

/// Formats the full two-line perf overlay label for an FPS reading, keeping
/// the exact legacy layout (`{fps:.0} FPS  {frame_ms:.2} ms/frame` followed by
/// the backend line) for finite non-negative FPS.
///
/// Non-finite or negative FPS fall back to `0` FPS so the label can never
/// display `NaN`, `inf` or a negative rate. Pure and deterministic.
pub fn perf_overlay_label(fps: f32) -> String {
    let f = if fps.is_finite() && fps >= 0.0 {
        fps
    } else {
        0.0
    };
    format!(
        "{:.0} FPS  {:.2} ms/frame\nbackend: Vulkan|GL requested (wgpu picks adapter)",
        f,
        perf_overlay_frame_ms(f)
    )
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

/// Spawns the single pooled top-left perf overlay text entity. [`update_overlay`]
/// refreshes its label every ~0.5 s and toggles its `Visibility` to follow
/// `hud::HudState::hud_hidden`, so the F10 clean-screenshot HUD toggle also
/// clears the overlay. The explicit `Visibility::Inherited` guarantees the
/// entity matches `update_overlay`'s `&mut Visibility` query.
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
        Visibility::Inherited,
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

/// Refreshes the always-on perf overlay label every ~0.5 s and syncs the
/// overlay entity's `Visibility` with the F10 clean-screenshot HUD toggle
/// (`hud::HudState::hud_hidden`) every frame. When no `HudState` resource
/// exists (bare tests / headless setups) the overlay stays visible. Frame,
/// accumulator and FPS semantics match the original implementation; labels
/// are built through [`perf_overlay_label`].
fn update_overlay(
    time: Res<Time>,
    mut perf: ResMut<PerfOverlay>,
    hud: Option<Res<crate::hud::HudState>>,
    mut texts: Query<(&mut Text, &mut Visibility), With<PerfOverlayText>>,
) {
    let hud_hidden = hud.as_deref().is_some_and(|h| h.hud_hidden);
    let visible = perf_overlay_visible(hud_hidden);
    let want = if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for (_, mut vis) in texts.iter_mut() {
        if *vis != want {
            *vis = want;
        }
    }
    perf.frames += 1;
    perf.acc += time.delta_secs();
    if perf.acc >= 0.5 {
        perf.fps = perf.frames as f32 / perf.acc;
        perf.frames = 0;
        perf.acc = 0.0;
        let label = perf_overlay_label(perf.fps);
        for (mut text, _) in texts.iter_mut() {
            **text = label.clone();
        }
    }
}

/// Marker for the single pooled top-left perf overlay text entity spawned by
/// [`spawn_overlay`] and refreshed by [`update_overlay`].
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

/// Frame-counted screenshot for headless render verification:
/// frame 150 captures the main menu to `<path>_menu.png` (or
/// `<path>.menu.png` fallback), frame 160 hides the menu
/// (screenshot mode only), frame 210 captures again to `<path>` so
/// that file shows world + viewmodel, and frame 240 exits. All
/// captures log `Screenshot saved to …`.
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
        let menu_path = shot
            .path
            .strip_suffix(".png")
            .map(|p| format!("{p}_menu.png"))
            .unwrap_or_else(|| format!("{}.menu.png", shot.path));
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const ZERO_PERF_LABEL: &str =
        "0 FPS  0.00 ms/frame\nbackend: Vulkan|GL requested (wgpu picks adapter)";

    #[test]
    fn perf_overlay_visible_follows_hud_toggle() {
        assert!(perf_overlay_visible(false));
        assert!(!perf_overlay_visible(true));
        // Truth table plus determinism across repeated calls.
        for hidden in [false, true] {
            let expected = !hidden;
            for _ in 0..4 {
                assert_eq!(
                    perf_overlay_visible(hidden),
                    expected,
                    "hud_hidden={hidden}"
                );
            }
        }
    }

    #[test]
    fn perf_overlay_label_formats_and_guards_non_finite() {
        // Frame-time helper keeps legacy 1000/fps for normal readings.
        assert!((perf_overlay_frame_ms(60.0) - 16.6667).abs() < 1e-3);
        assert!((perf_overlay_frame_ms(144.0) - 6.9444).abs() < 1e-3);
        assert_eq!(perf_overlay_frame_ms(2.0), 500.0);
        assert_eq!(perf_overlay_frame_ms(0.5), 2000.0);
        // Non-finite and non-positive inputs guard to exactly +0.0.
        for fps in [
            0.0f32,
            -1.0,
            -0.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert_eq!(
                perf_overlay_frame_ms(fps).to_bits(),
                0.0f32.to_bits(),
                "fps={fps}"
            );
        }
        // Dense sweep: finite and deterministic.
        for i in 0..=1000 {
            let fps = i as f32;
            let frame_ms = perf_overlay_frame_ms(fps);
            assert!(frame_ms.is_finite(), "fps={fps} frame_ms={frame_ms}");
            assert_eq!(
                frame_ms.to_bits(),
                perf_overlay_frame_ms(fps).to_bits(),
                "deterministic fps={fps}"
            );
        }

        // Exact legacy label strings for finite non-negative FPS.
        assert_eq!(
            perf_overlay_label(60.0),
            "60 FPS  16.67 ms/frame\nbackend: Vulkan|GL requested (wgpu picks adapter)"
        );
        assert_eq!(
            perf_overlay_label(144.0),
            "144 FPS  6.94 ms/frame\nbackend: Vulkan|GL requested (wgpu picks adapter)"
        );
        assert_eq!(perf_overlay_label(0.0), ZERO_PERF_LABEL);
        // Non-finite and negative FPS never display NaN/inf/negative rates.
        for fps in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0] {
            let label = perf_overlay_label(fps);
            assert_eq!(label, ZERO_PERF_LABEL, "fps={fps}");
            assert!(!label.contains("NaN"), "fps={fps} label={label}");
            assert!(!label.contains("inf"), "fps={fps} label={label}");
        }
        // Legacy layout checks: rounded FPS prefix with two spaces before the
        // ms value, one space before "ms/frame", newline before the backend
        // line, and determinism.
        for fps in [0.0f32, 30.0, 60.0, 144.0, 240.5, 1000.0] {
            let label = perf_overlay_label(fps);
            assert!(
                label.starts_with(&format!("{fps:.0} FPS  ")),
                "fps={fps} label={label}"
            );
            assert!(
                label.contains(" ms/frame\nbackend: Vulkan|GL requested (wgpu picks adapter)"),
                "fps={fps} label={label}"
            );
            assert_eq!(label, perf_overlay_label(fps), "deterministic fps={fps}");
        }
    }

    #[test]
    fn update_overlay_hides_perf_text_when_hud_hidden() {
        // App with HudState: the F10 toggle hides and restores the overlay.
        let mut app = App::new();
        app.init_resource::<Time>();
        app.init_resource::<PerfOverlay>();
        app.insert_resource(crate::hud::HudState::default());
        let entity = app
            .world_mut()
            .spawn((
                Text::new("starting"),
                Visibility::Inherited,
                PerfOverlayText,
            ))
            .id();
        app.add_systems(Update, update_overlay);
        let visibility = |app: &App| -> Visibility {
            *app.world()
                .entity(entity)
                .get::<Visibility>()
                .expect("perf overlay entity keeps Visibility")
        };
        let text = |app: &App| -> String {
            app.world()
                .entity(entity)
                .get::<Text>()
                .expect("perf overlay entity keeps Text")
                .0
                .clone()
        };

        app.update();
        assert_eq!(visibility(&app), Visibility::Inherited);

        app.world_mut()
            .resource_mut::<crate::hud::HudState>()
            .hud_hidden = true;
        app.update();
        assert_eq!(visibility(&app), Visibility::Hidden);

        app.world_mut()
            .resource_mut::<crate::hud::HudState>()
            .hud_hidden = false;
        app.update();
        assert_eq!(visibility(&app), Visibility::Inherited);

        assert!(!text(&app).is_empty());

        // Advancing the bare App's Time reaches the 0.5 s refresh window and
        // rewrites the label through perf_overlay_label.
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(1));
        app.update();
        assert!(text(&app).contains("FPS"), "text={}", text(&app));
        assert_eq!(visibility(&app), Visibility::Inherited);

        // Bare App without HudState: the overlay stays visible as before.
        let mut app = App::new();
        app.init_resource::<Time>();
        app.init_resource::<PerfOverlay>();
        let entity = app
            .world_mut()
            .spawn((
                Text::new("starting"),
                Visibility::Inherited,
                PerfOverlayText,
            ))
            .id();
        app.add_systems(Update, update_overlay);
        app.update();
        app.update();
        assert_eq!(
            *app.world()
                .entity(entity)
                .get::<Visibility>()
                .expect("perf overlay entity keeps Visibility"),
            Visibility::Inherited
        );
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
