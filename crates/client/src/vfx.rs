//! Combat VFX juice: pooled voxel-chip particles, muzzle-flash quads on the
//! viewmodel pass, hit-confirm pop, death puff, sprint/slide dust, landing
//! dust, remote footstep dust, grapple attach sparks. Emission sites live in
//! `game.rs` (fire / impact / HitConfirm / Death / GrappleConfirm, local
//! landing, remote footstep and landing edges, remote-death edge); this
//! module owns all entities.
//!
//! Pooling contract (plan: no per-frame allocs): every entity is spawned
//! once at Startup into fixed-size pools and recycled round-robin. Runtime
//! code only mutates `Transform`/`Visibility`/`MeshMaterial3d` of pooled
//! entities — no `commands.spawn`/`despawn` after setup, so the entity
//! count is constant (see `VFX_ENTITY_CAP`) and cannot leak.
//!
//! Density: counts scale with `QualitySettings::table().vfx_density`
//! (0.5 Low / 0.75 Medium / 1.0 High from `shared::config`), floored so the
//! 50% preset still shows the effect. `BR_VFX_DENSITY=<0..1>` overrides the
//! preset for screenshots/benches. `BR_TEST_VFX=1` is a screenshot aid:
//! continuous demo bursts + muzzle flash + tracer in front of the camera
//! (the headless screenshot driver has no input to fire with).

use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::material::AlphaMode;
use bevy::prelude::*;
use glam::Vec3;
use shared::movement::{GrapplePhase, MoveState};

use crate::game::{LocalPlayer, VIEWMODEL_LAYER, WorldCamera};
use crate::render::QualitySettings;

/// Hard caps. Total VFX-owned entities = PARTICLE_POOL + tracer pool
/// (game.rs, 32) + HIT_POP_SLOTS + MUZZLE_ENTITIES. All pre-spawned.
pub const PARTICLE_POOL: usize = 192;
pub const HIT_POP_SLOTS: usize = 4;
pub const MUZZLE_ENTITIES: usize = 3;
pub const VFX_ENTITY_CAP: usize = PARTICLE_POOL + HIT_POP_SLOTS + MUZZLE_ENTITIES + 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleKind {
    /// Warm voxel chips flying off an impact point (gravity, tumble).
    ImpactChip,
    /// Pale expanding cubes (gravity-less, drag, grow-then-shrink).
    Dust,
    /// Small bright fast sparks (grapple attach).
    Spark,
    /// Red/dark chips for death puffs (bigger, mixed with dust).
    DeathChip,
}

impl ParticleKind {
    fn idx(self) -> usize {
        match self {
            ParticleKind::ImpactChip => 0,
            ParticleKind::Dust => 1,
            ParticleKind::Spark => 2,
            ParticleKind::DeathChip => 3,
        }
    }
    /// (gravity m/s^2, drag 1/s, grow factor, base size m)
    fn params(self) -> (f32, f32, f32, f32) {
        match self {
            ParticleKind::ImpactChip => (9.8, 0.6, 1.0, 0.055),
            ParticleKind::Dust => (-0.4, 2.2, 2.0, 0.06),
            ParticleKind::Spark => (4.0, 0.8, 1.0, 0.04),
            ParticleKind::DeathChip => (6.0, 1.2, 1.0, 0.08),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Particle {
    pub entity: Entity,
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
    pub life: f32,
    pub size: f32,
    pub spin: Vec3,
    pub kind: ParticleKind,
    pub active: bool,
    pub active_count: u32,
}

impl Default for Particle {
    fn default() -> Self {
        Self {
            entity: Entity::PLACEHOLDER,
            pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            age: 0.0,
            life: 0.0,
            size: 0.0,
            spin: Vec3::ZERO,
            kind: ParticleKind::ImpactChip,
            active: false,
            active_count: 0,
        }
    }
}

#[derive(Resource, Default)]
pub struct VfxPool {
    pub particles: Vec<Particle>,
    pub next: usize,
    /// Pre-made materials per ParticleKind (shared, never cloned per emit).
    pub materials: Vec<Handle<StandardMaterial>>,
    pub muzzle: Vec<Entity>,
    pub hit_pops: Vec<HitPop>,
    pub spawned_totals: Vec<u32>,
}

#[derive(Clone, Copy)]
pub struct HitPop {
    pub entity: Entity,
    pub pos: Vec3,
    pub age: f32,
    pub killed: bool,
    pub active: bool,
}

/// Events queued by gameplay systems; drained once per frame by
/// `update_vfx`. `last_impact` remembers the most recent local shot end
/// point so a server HitConfirm (which carries no position) can pop there.
#[derive(Resource, Default)]
pub struct VfxQueue {
    pub events: Vec<VfxEvent>,
    pub last_impact: Option<Vec3>,
    pub frames_emitted: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum VfxEvent {
    ImpactBurst { pos: Vec3, on_player: bool },
    HitPop { pos: Vec3, killed: bool },
    DeathPuff { pos: Vec3 },
    DustPuff { pos: Vec3, count: u32 },
    GrappleSpark { pos: Vec3 },
}

impl VfxQueue {
    pub fn impact_burst(&mut self, pos: Vec3, on_player: bool) {
        self.last_impact = Some(pos);
        self.events.push(VfxEvent::ImpactBurst { pos, on_player });
    }
    pub fn hit_pop(&mut self, killed: bool) {
        let pos = self.last_impact.unwrap_or(Vec3::ZERO);
        self.events.push(VfxEvent::HitPop { pos, killed });
    }
    pub fn death_puff(&mut self, pos: Vec3) {
        self.events.push(VfxEvent::DeathPuff { pos });
    }
    /// Small ground-contact puff. `count` is a base count; `emit_event`
    /// scales it by `vfx_density` like every other burst.
    pub fn dust_puff(&mut self, pos: Vec3, count: u32) {
        self.events.push(VfxEvent::DustPuff { pos, count });
    }
    pub fn grapple_spark(&mut self, pos: Vec3) {
        self.events.push(VfxEvent::GrappleSpark { pos });
    }
}

#[derive(Resource)]
pub struct VfxState {
    pub rng: u32,
    pub dust_timer: f32,
    pub frame: u32,
    pub test_vfx: bool,
    pub density_override: Option<f32>,
    pub was_grapple_attached: bool,
}

impl Default for VfxState {
    fn default() -> Self {
        Self {
            rng: 0x9e37_79b9,
            dust_timer: 0.0,
            frame: 0,
            test_vfx: std::env::var("BR_TEST_VFX").is_ok(),
            density_override: std::env::var("BR_VFX_DENSITY")
                .ok()
                .and_then(|v| v.parse::<f32>().ok()),
            was_grapple_attached: false,
        }
    }
}

impl VfxState {
    fn rand(&mut self) -> f32 {
        // xorshift32, [0,1). No alloc, deterministic per run.
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x as f32) / u32::MAX as f32
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.rand()
    }
    fn dir_sphere(&mut self) -> Vec3 {
        let z = self.range(-1.0, 1.0);
        let t = self.range(0.0, std::f32::consts::TAU);
        let r = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(r * t.cos(), z, r * t.sin())
    }
}

pub fn install(app: &mut App) {
    app.insert_resource(VfxPool::default())
        .insert_resource(VfxQueue::default())
        .insert_resource(VfxState::default())
        .add_systems(Startup, setup_vfx_pool)
        .add_systems(Update, update_vfx);
}

/// Effective density in [0,1]: env override wins, else the active quality
/// preset table (render.rs `QualitySettings`), else 1.0 pre-install.
fn density(settings: Option<&QualitySettings>, state: &VfxState) -> f32 {
    if let Some(d) = state.density_override {
        return d.clamp(0.0, 1.0);
    }
    settings
        .map(|s| s.table().vfx_density.clamp(0.0, 1.0))
        .unwrap_or(1.0)
}

fn scaled_count(base: u32, density: f32) -> u32 {
    // Floor of 1 keeps effects readable at the 50% Low preset.
    ((base as f32 * density).round() as u32).max(1)
}

/// Vertical speed (m/s, negative = falling) at which a landing starts to
/// raise dust. Walk-off step-downs land around 2 m/s (the audio `LandSoft`
/// threshold) and puffs on every stair would read as noise; -4 m/s sits
/// between the soft and hard landing sounds, so only real falls show.
pub const LANDING_DUST_MIN_VY: f32 = -4.0;
/// Normal jump landings should stay subtle; hard falls top out at 10.
pub const LANDING_DUST_MIN_COUNT: u32 = 5;
pub const LANDING_DUST_MAX_COUNT: u32 = 10;

/// Base dust count for a landing from `prev_vy` (the previous tick/frame's
/// vertical velocity, negative while falling). One cube per m/s of impact:
/// a typical jump landing (~5 m/s) gives 5, a long fall saturates at 10.
/// Rounded and clamped so harder falls never emit fewer cubes and dust
/// never turns into impact chips. Returns 0 when gentler than
/// [`LANDING_DUST_MIN_VY`] and for non-finite input.
pub fn landing_dust_count(prev_vy: f32) -> u32 {
    if !prev_vy.is_finite() || prev_vy > LANDING_DUST_MIN_VY {
        return 0;
    }
    ((-prev_vy).round() as u32).clamp(LANDING_DUST_MIN_COUNT, LANDING_DUST_MAX_COUNT)
}

/// Base dust count for one remote footstep. Two cubes read the contact
/// without leaving a trail; a sprint step kicks up double.
pub fn footstep_dust_count(sprint: bool) -> u32 {
    if sprint { 4 } else { 2 }
}

fn setup_vfx_pool(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut pool: ResMut<VfxPool>,
) {
    let unit = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let mat = |materials: &mut Assets<StandardMaterial>,
               color: Color,
               emissive: Color,
               alpha: AlphaMode,
               base_alpha: f32|
     -> Handle<StandardMaterial> {
        let mut c = color;
        c.set_alpha(base_alpha);
        materials.add(StandardMaterial {
            base_color: c,
            emissive: emissive.into(),
            alpha_mode: alpha,
            unlit: emissive.to_srgba() != Color::BLACK.to_srgba(),
            ..default()
        })
    };
    // Index by ParticleKind::idx: impact chips (warm emissive), dust
    // (pale translucent), sparks (hot additive), death chips (dark red).
    pool.materials = vec![
        mat(
            &mut materials,
            Color::srgb(0.9, 0.62, 0.3),
            Color::srgb(1.2, 0.65, 0.25),
            AlphaMode::Opaque,
            1.0,
        ),
        mat(
            &mut materials,
            Color::srgb(0.78, 0.74, 0.68),
            Color::BLACK,
            AlphaMode::Blend,
            0.55,
        ),
        mat(
            &mut materials,
            Color::srgb(1.0, 0.8, 0.45),
            Color::srgb(1.6, 1.0, 0.4),
            AlphaMode::Add,
            0.9,
        ),
        mat(
            &mut materials,
            Color::srgb(0.55, 0.12, 0.1),
            Color::srgb(0.5, 0.08, 0.05),
            AlphaMode::Opaque,
            1.0,
        ),
    ];
    for i in 0..PARTICLE_POOL {
        let e = commands
            .spawn((
                Mesh3d(unit.clone()),
                MeshMaterial3d(pool.materials[0].clone()),
                Transform::from_xyz(0.0, -100.0, 0.0),
                Visibility::Hidden,
                NotShadowCaster,
                Name::new(format!("VfxParticle{i}")),
            ))
            .id();
        pool.particles.push(Particle {
            entity: e,
            ..Default::default()
        });
    }
    pool.spawned_totals = vec![0; 4];

    // Muzzle flash: two crossed thin quads + hot core, on the dedicated
    // viewmodel layer (FOV 55 pass) so it hugs the gun like the viewmodel
    // parts do. Unlit additive; positioned each frame in update_vfx from
    // the world camera eye (same anchor math as game::update_viewmodel).
    let muzzle_mat = mat(
        &mut materials,
        Color::srgb(1.0, 0.55, 0.15),
        Color::srgb(1.8, 0.85, 0.25),
        AlphaMode::Add,
        0.85,
    );
    let core_mat = mat(
        &mut materials,
        Color::srgb(1.0, 0.9, 0.6),
        Color::srgb(2.0, 1.5, 0.7),
        AlphaMode::Add,
        0.95,
    );
    for (i, m) in [&muzzle_mat, &muzzle_mat, &core_mat].iter().enumerate() {
        pool.muzzle.push(
            commands
                .spawn((
                    Mesh3d(unit.clone()),
                    MeshMaterial3d((*m).clone()),
                    Transform::from_xyz(0.0, -100.0, 0.0),
                    Visibility::Hidden,
                    RenderLayers::layer(VIEWMODEL_LAYER),
                    NotShadowCaster,
                    Name::new(format!("MuzzleFlashQuad{i}")),
                ))
                .id(),
        );
    }

    // Hit-confirm pop: expanding additive cube in world space.
    let pop_mat = mat(
        &mut materials,
        Color::srgb(1.0, 0.85, 0.3),
        Color::srgb(1.8, 1.3, 0.35),
        AlphaMode::Add,
        0.9,
    );
    for i in 0..HIT_POP_SLOTS {
        let e = commands
            .spawn((
                Mesh3d(unit.clone()),
                MeshMaterial3d(pop_mat.clone()),
                Transform::from_xyz(0.0, -100.0, 0.0),
                Visibility::Hidden,
                NotShadowCaster,
                Name::new(format!("HitPop{i}")),
            ))
            .id();
        pool.hit_pops.push(HitPop {
            entity: e,
            pos: Vec3::ZERO,
            age: 0.0,
            killed: false,
            active: false,
        });
    }
    eprintln!(
        "vfx: pooled entities particle={PARTICLE_POOL} muzzle={MUZZLE_ENTITIES} \
         hitpop={HIT_POP_SLOTS} tracer=32 cap={VFX_ENTITY_CAP} (all pre-spawned, no runtime spawn)"
    );
}

#[allow(clippy::too_many_arguments)]
fn update_vfx(
    time: Res<Time>,
    settings: Option<Res<QualitySettings>>,
    mut local: ResMut<LocalPlayer>,
    mut queue: ResMut<VfxQueue>,
    mut pool: ResMut<VfxPool>,
    mut state: ResMut<VfxState>,
    // One Transform query carrying the WorldCamera marker: a separate
    // `Query<&Transform>` for the camera would conflict (B0001) with the
    // pooled `&mut Transform` query (same pattern as game::update_viewmodel).
    mut transforms: Query<(&mut Transform, Option<&WorldCamera>)>,
    mut visibility: Query<&mut Visibility>,
    mut mesh_mats: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    let dt = time.delta_secs().min(0.05);
    state.frame = state.frame.wrapping_add(1);
    let density = density(settings.as_deref(), &state);
    let cam_tf = transforms
        .iter()
        .find_map(|(tf, world)| world.is_some().then_some(*tf));

    // --- drain queued events (emitted by gameplay systems) ---
    // Copy-iterate + clear (events are Copy): keeps the Vec capacity, so
    // the steady-state drain allocates nothing.
    let n_events = queue.events.len();
    for ev in queue.events.iter().copied().take(n_events) {
        emit_event(&ev, density, &mut pool, &mut state, &mut mesh_mats);
    }
    queue.events.clear();
    queue.frames_emitted = queue.frames_emitted.wrapping_add(n_events as u64);

    // --- BR_TEST_VFX screenshot aid: continuous demo in front of camera ---
    if state.test_vfx
        && let Some(tf) = cam_tf
    {
        let fwd = tf.rotation.mul_vec3(Vec3::NEG_Z);
        let anchor = tf.translation + fwd * 5.0 - Vec3::Y * 0.3;
        // Throttled by frame count (not time) so high-refresh runs do
        // not saturate the pool with demo particles.
        if state.frame.is_multiple_of(2) {
            emit_burst(
                &mut pool,
                &mut state,
                &mut mesh_mats,
                anchor,
                ParticleKind::ImpactChip,
                3,
                2.8,
            );
        }
        if state.frame.is_multiple_of(6) {
            emit_burst(
                &mut pool,
                &mut state,
                &mut mesh_mats,
                anchor,
                ParticleKind::Dust,
                1,
                0.7,
            );
        }
        if state.frame.is_multiple_of(54) {
            fire_hit_pop(&mut pool, anchor + Vec3::Y * 0.4, true);
        }
        // Keep the muzzle flash lit and stream tracers so a screenshot
        // at any frame catches muzzle + burst (+ usually a tracer).
        local.muzzle_timer = 0.08;
        local
            .pending_tracers
            .push((tf.translation + fwd * 0.8, anchor + Vec3::Y * 0.4));
    }

    // --- local footstep/slide dust (sprint or sliding, grounded) ---
    let hspeed = Vec3::new(local.state.vel.x, 0.0, local.state.vel.z).length();
    let sliding = local.state.move_state == MoveState::Sliding;
    if local.state.alive
        && local.state.grounded
        && (sliding || (local.state.move_state == MoveState::Sprint && hspeed > 4.5))
    {
        state.dust_timer -= dt;
        if state.dust_timer <= 0.0 {
            state.dust_timer = if sliding { 0.07 } else { 0.16 };
            let feet = local.state.pos + Vec3::Y * 0.08;
            let n = scaled_count(if sliding { 3 } else { 2 }, density);
            emit_burst(
                &mut pool,
                &mut state,
                &mut mesh_mats,
                feet,
                ParticleKind::Dust,
                n,
                0.55,
            );
        }
    } else {
        state.dust_timer = 0.0;
    }

    // --- grapple attach edge spark (also catches predicted attach) ---
    let attached = local.state.grapple.phase == GrapplePhase::Attached;
    if attached && !state.was_grapple_attached {
        emit_burst(
            &mut pool,
            &mut state,
            &mut mesh_mats,
            local.state.grapple.anchor,
            ParticleKind::Spark,
            scaled_count(8, density),
            2.6,
        );
    }
    state.was_grapple_attached = attached;

    // --- step particles (fixed pool, round-robin recycle) ---
    for p in pool.particles.iter_mut() {
        if !p.active {
            continue;
        }
        p.age += dt;
        if p.age >= p.life {
            p.active = false;
            if let Ok(mut v) = visibility.get_mut(p.entity) {
                *v = Visibility::Hidden;
            }
            continue;
        }
        let (grav, drag, grow, _) = p.kind.params();
        p.vel.y -= grav * dt;
        p.vel *= (-drag * dt).exp();
        p.pos += p.vel * dt;
        let t = p.age / p.life;
        let fade = (1.0 - t).clamp(0.0, 1.0);
        let s = if grow > 1.0 {
            // Dust: swell to grow x by mid-life, then shrink away.
            p.size * (1.0 + (grow - 1.0) * (t * 2.0).min(1.0)) * fade.sqrt().max(0.05)
        } else {
            p.size * fade.powf(0.4).max(0.05)
        };
        if let Ok((mut tf, _)) = transforms.get_mut(p.entity) {
            tf.translation = p.pos;
            tf.rotation = Quat::from_euler(
                bevy::math::EulerRot::YXZ,
                p.spin.x * p.age,
                p.spin.y * p.age,
                p.spin.z * p.age,
            );
            tf.scale = Vec3::splat(s.max(0.004));
        }
        if let Ok(mut v) = visibility.get_mut(p.entity) {
            *v = Visibility::Visible;
        }
    }

    // --- hit pops: expand fast, shrink out ---
    for hp in pool.hit_pops.iter_mut() {
        if !hp.active {
            continue;
        }
        hp.age += dt;
        let life = 0.16;
        if hp.age >= life {
            hp.active = false;
            if let Ok(mut v) = visibility.get_mut(hp.entity) {
                *v = Visibility::Hidden;
            }
            continue;
        }
        let t = hp.age / life;
        let base = if hp.killed { 0.85 } else { 0.55 };
        let s = base * (0.3 + 1.1 * t) * (1.0 - t * t).max(0.05);
        if let Ok((mut tf, _)) = transforms.get_mut(hp.entity) {
            tf.translation = hp.pos;
            tf.rotation = Quat::from_euler(bevy::math::EulerRot::YXZ, t * 1.2, t * 2.0, 0.0);
            tf.scale = Vec3::splat(s.max(0.01));
        }
        if let Ok(mut v) = visibility.get_mut(hp.entity) {
            *v = Visibility::Visible;
        }
    }

    // --- muzzle flash quads on the viewmodel layer ---
    update_muzzle(
        &pool,
        &local,
        cam_tf,
        &mut transforms,
        &mut visibility,
        &state,
    );
}

fn update_muzzle(
    pool: &VfxPool,
    local: &LocalPlayer,
    cam_tf: Option<Transform>,
    transforms: &mut Query<(&mut Transform, Option<&WorldCamera>)>,
    visibility: &mut Query<&mut Visibility>,
    state: &VfxState,
) {
    let lit = local.muzzle_timer > 0.0 && local.state.alive;
    let Some(tf) = cam_tf else {
        for e in &pool.muzzle {
            if let Ok(mut v) = visibility.get_mut(*e) {
                *v = Visibility::Hidden;
            }
        }
        return;
    };
    let fwd = tf.rotation.mul_vec3(Vec3::NEG_Z);
    let right = tf.rotation.mul_vec3(Vec3::X);
    let up = tf.rotation.mul_vec3(Vec3::Y);
    // Same anchor family as game::update_viewmodel (right .28 / down .24 /
    // fwd .55) + barrel extension, so the quad sits at the barrel tip in
    // the FOV-55 pass. The PointLight stays in game.rs (layers 0+1).
    // Past the barrel end (~1.1 fwd in viewmodel space): at 0.98-1.05 the
    // quads sat inside the barrel cube and were depth-occluded (verified
    // by screenshot: visible at 0.98 when oversized, gone when shrunk).
    let tip = tf.translation + right * 0.28 - up * 0.16 + fwd * 1.32;
    let t = (local.muzzle_timer / 0.08).clamp(0.0, 1.0);
    // Deterministic per-flash jitter from the frame counter at fire time:
    // spin the cross by an angle that varies with recent frames.
    let spin = (state.frame.wrapping_mul(37) % 360) as f32 * 0.01;
    let s = (0.13 + 0.09 * t) * if lit { 1.0 } else { 0.0 };
    for (i, e) in pool.muzzle.iter().enumerate() {
        if let Ok(mut v) = visibility.get_mut(*e) {
            *v = if lit {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
        if !lit {
            continue;
        }
        if let Ok((mut m, _)) = transforms.get_mut(*e) {
            m.translation = tip + fwd * (i as f32 * 0.03);
            m.rotation = tf.rotation
                * Quat::from_euler(
                    bevy::math::EulerRot::ZXY,
                    0.0,
                    0.0,
                    spin + i as f32 * std::f32::consts::FRAC_PI_2,
                );
            m.scale = match i {
                0 => Vec3::new(s * 1.7, s * 0.6, 0.012),
                1 => Vec3::new(s * 0.6, s * 1.7, 0.012),
                _ => Vec3::splat(s * 0.6),
            };
        }
    }
}

fn emit_event(
    ev: &VfxEvent,
    density: f32,
    pool: &mut VfxPool,
    state: &mut VfxState,
    mesh_mats: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    match *ev {
        VfxEvent::ImpactBurst { pos, on_player } => {
            let chips = scaled_count(if on_player { 12 } else { 8 }, density);
            emit_burst(
                pool,
                state,
                mesh_mats,
                pos,
                ParticleKind::ImpactChip,
                chips,
                2.6,
            );
            let dust = scaled_count(3, density);
            emit_burst(pool, state, mesh_mats, pos, ParticleKind::Dust, dust, 0.8);
        }
        VfxEvent::HitPop { pos, killed } => {
            if pos != Vec3::ZERO {
                fire_hit_pop(pool, pos, killed);
            }
            let sparks = scaled_count(5, density);
            emit_burst(
                pool,
                state,
                mesh_mats,
                pos,
                ParticleKind::Spark,
                sparks,
                1.8,
            );
        }
        VfxEvent::DeathPuff { pos } => {
            let chips = scaled_count(12, density);
            emit_burst(
                pool,
                state,
                mesh_mats,
                pos,
                ParticleKind::DeathChip,
                chips,
                2.4,
            );
            let dust = scaled_count(10, density);
            emit_burst(pool, state, mesh_mats, pos, ParticleKind::Dust, dust, 1.1);
        }
        VfxEvent::DustPuff { pos, count } => {
            let n = scaled_count(count, density);
            emit_burst(pool, state, mesh_mats, pos, ParticleKind::Dust, n, 0.6);
        }
        VfxEvent::GrappleSpark { pos } => {
            let n = scaled_count(8, density);
            emit_burst(pool, state, mesh_mats, pos, ParticleKind::Spark, n, 2.6);
        }
    }
}

fn fire_hit_pop(pool: &mut VfxPool, pos: Vec3, killed: bool) {
    if pool.hit_pops.is_empty() {
        return;
    }
    // Round-robin over the 4 slots: track via a static-ish scan for the
    // oldest inactive/first slot (cheap, 4 entries, no extra state).
    let idx = pool
        .hit_pops
        .iter()
        .position(|h| !h.active)
        .unwrap_or_else(|| {
            pool.hit_pops
                .iter()
                .enumerate()
                .max_by(|a, b| {
                    a.1.age
                        .partial_cmp(&b.1.age)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0)
        });
    pool.hit_pops[idx] = HitPop {
        entity: pool.hit_pops[idx].entity,
        pos,
        age: 0.0,
        killed,
        active: true,
    };
}

fn emit_burst(
    pool: &mut VfxPool,
    state: &mut VfxState,
    mesh_mats: &mut Query<&mut MeshMaterial3d<StandardMaterial>>,
    center: Vec3,
    kind: ParticleKind,
    count: u32,
    speed: f32,
) {
    if pool.particles.is_empty() || pool.materials.is_empty() {
        return;
    }
    let (_, _, _, base_size) = kind.params();
    let life_range = match kind {
        ParticleKind::ImpactChip => (0.25, 0.5),
        ParticleKind::Dust => (0.45, 0.9),
        ParticleKind::Spark => (0.15, 0.35),
        ParticleKind::DeathChip => (0.4, 0.8),
    };
    for _ in 0..count {
        let idx = pool.next % pool.particles.len();
        pool.next = pool.next.wrapping_add(1);
        let dir = state.dir_sphere();
        let vel = dir * speed * state.range(0.35, 1.15)
            + match kind {
                ParticleKind::ImpactChip | ParticleKind::DeathChip => Vec3::Y * 0.8,
                ParticleKind::Dust => Vec3::Y * 0.35,
                ParticleKind::Spark => Vec3::ZERO,
            };
        let entity = pool.particles[idx].entity;
        pool.particles[idx] = Particle {
            entity,
            pos: center + dir * state.range(0.0, 0.08),
            vel,
            age: 0.0,
            life: state.range(life_range.0, life_range.1),
            size: base_size * state.range(0.7, 1.5),
            spin: Vec3::new(
                state.range(-6.0, 6.0),
                state.range(-6.0, 6.0),
                state.range(-6.0, 6.0),
            ),
            kind,
            active: true,
            active_count: pool.particles[idx].active_count + 1,
        };
        if let Ok(mut m) = mesh_mats.get_mut(entity) {
            *m = MeshMaterial3d(pool.materials[kind.idx()].clone());
        }
        pool.spawned_totals[kind.idx()] = pool.spawned_totals[kind.idx()].saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landing_dust_count_scales_from_fall_speed() {
        // Gentler than the threshold (walk-off steps, stairs) or rising.
        assert_eq!(landing_dust_count(0.0), 0);
        assert_eq!(landing_dust_count(3.0), 0);
        assert_eq!(landing_dust_count(-3.9), 0);
        // At the threshold, rounded up into the minimum count.
        assert_eq!(landing_dust_count(-4.0), 5);
        // Typical jump landing (~-5 m/s).
        assert_eq!(landing_dust_count(-5.0), 5);
        // Harder falls give strictly more dust, capped at 10.
        assert!(landing_dust_count(-7.0) > landing_dust_count(-5.0));
        assert!(landing_dust_count(-9.0) > landing_dust_count(-7.0));
        assert_eq!(landing_dust_count(-9.5), 10);
        assert_eq!(landing_dust_count(-40.0), 10);
        // Non-finite input never emits.
        assert_eq!(landing_dust_count(f32::NAN), 0);
        assert_eq!(landing_dust_count(f32::INFINITY), 0);
        assert_eq!(landing_dust_count(f32::NEG_INFINITY), 0);
    }

    #[test]
    fn footstep_dust_count_walk_and_sprint() {
        assert_eq!(footstep_dust_count(false), 2);
        assert_eq!(footstep_dust_count(true), 4);
    }

    #[test]
    fn dust_puff_queues_one_event_with_pos_and_count() {
        let mut q = VfxQueue::default();
        let pos = Vec3::new(1.5, 2.0, -3.25);
        q.dust_puff(pos, 7);
        assert_eq!(q.events.len(), 1);
        match q.events[0] {
            VfxEvent::DustPuff { pos: p, count } => {
                assert_eq!(p, pos);
                assert_eq!(count, 7);
            }
            other => panic!("expected DustPuff, got {other:?}"),
        }
    }

    #[test]
    fn density_scaling_floors_at_one() {
        assert_eq!(scaled_count(8, 0.5), 4);
        assert_eq!(scaled_count(8, 0.75), 6);
        assert_eq!(scaled_count(8, 1.0), 8);
        assert_eq!(scaled_count(2, 0.5), 1);
        assert_eq!(scaled_count(1, 0.0), 1);
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // pinning the compile-time VFX_ENTITY_CAP bound is the test's intent
    fn pool_cap_is_hard() {
        assert_eq!(VFX_ENTITY_CAP, 192 + 4 + 3 + 32);
        assert!(VFX_ENTITY_CAP < 256);
    }

    #[test]
    fn rng_is_deterministic_and_bounded() {
        let mut a = VfxState::default();
        let mut b = VfxState::default();
        for _ in 0..100 {
            let (x, y) = (a.rand(), b.rand());
            assert_eq!(x, y);
            assert!((0.0..=1.0).contains(&x));
        }
    }
}
