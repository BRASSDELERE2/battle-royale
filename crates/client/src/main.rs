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
