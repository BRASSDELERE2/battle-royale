//! Battle-royale zone: shrinks every 90 s, damage grows per stage.
//! Server-authoritative; client renders the wall it is told about.

use crate::config::Config;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneState {
    pub center: Vec3,
    pub current_radius: f32,
    pub target_radius: f32,
    pub stage: u32,
    pub timer_s: f32,
    /// seconds spent shrinking this stage (for smooth interpolation client-side)
    pub shrink_progress: f32,
}

impl ZoneState {
    pub fn new(cfg: &Config, center: Vec3) -> Self {
        Self {
            center,
            current_radius: cfg.zone_start_radius,
            target_radius: cfg.zone_start_radius,
            stage: 0,
            timer_s: 0.0,
            shrink_progress: 0.0,
        }
    }
    /// Advance one tick. Radius shrinks linearly to the next target over
    /// half the interval, then waits (simple, readable v1 curve).
    pub fn update(&mut self, dt: f32, cfg: &Config) {
        // A negative/NaN/inf dt (bad caller, paused sim) must not rewind or
        // poison the zone; treat it as no time passing.
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        self.timer_s += dt;
        let interval = cfg.zone_shrink_interval_s.max(0.01);
        // `while`, not `if`: one large dt (server hitch) spanning several
        // intervals must advance every elapsed stage in this tick, not lag
        // one stage per tick behind simulated time. Iteration-capped so a
        // pathological dt/config pair cannot spin forever.
        let mut guard = 0u32;
        while self.timer_s >= interval {
            self.timer_s -= interval;
            self.stage += 1;
            let frac = 0.75f32.powi(self.stage as i32);
            self.target_radius = (cfg.zone_start_radius * frac).max(cfg.zone_end_radius);
            self.shrink_progress = 0.0;
            guard += 1;
            if guard >= 100_000 {
                break;
            }
        }
        if self.current_radius > self.target_radius {
            let shrink_time = interval * 0.5;
            self.shrink_progress = (self.shrink_progress + dt / shrink_time).min(1.0);
            let from = self.prev_radius(cfg);
            self.current_radius = from + (self.target_radius - from) * self.shrink_progress;
        }
    }
    fn prev_radius(&self, cfg: &Config) -> f32 {
        let frac = 0.75f32.powi((self.stage.max(1) - 1) as i32);
        (cfg.zone_start_radius * frac).max(cfg.zone_end_radius)
    }
    pub fn damage_per_second(&self, cfg: &Config) -> f32 {
        cfg.zone_damage_per_stage * (1.0 + self.stage as f32)
    }
    pub fn is_outside(&self, pos: Vec3) -> bool {
        let d = Vec3::new(pos.x - self.center.x, 0.0, pos.z - self.center.z).length();
        d > self.current_radius
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(z: &mut ZoneState, cfg: &Config, secs: f32) {
        let dt = 1.0 / 60.0;
        for _ in 0..(secs / dt) as u64 {
            z.update(dt, cfg);
        }
    }

    #[test]
    fn zone_shrinks_after_interval() {
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 91.0);
        assert_eq!(z.stage, 1);
        assert!(z.current_radius < cfg.zone_start_radius);
        assert!(z.current_radius >= z.target_radius);
    }

    #[test]
    fn damage_scales_with_stage() {
        let cfg = Config::default(); // zone_damage_per_stage = 5.0
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        // damage = 5 * (1 + stage): 5, 10, 15, ...
        assert_eq!(z.damage_per_second(&cfg), 5.0);
        z.stage = 1;
        assert_eq!(z.damage_per_second(&cfg), 10.0);
        z.stage = 2;
        assert_eq!(z.damage_per_second(&cfg), 15.0);
        z.stage = 9;
        assert_eq!(z.damage_per_second(&cfg), 50.0);
        // Scaling follows the configured per-stage value, not a literal.
        let cfg2 = Config {
            zone_damage_per_stage: 2.5,
            ..Config::default()
        };
        z.stage = 3;
        assert_eq!(z.damage_per_second(&cfg2), 10.0);
    }

    #[test]
    fn damage_scaling_through_real_updates() {
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 91.0); // crosses first 90 s interval
        assert_eq!(z.stage, 1);
        assert_eq!(z.damage_per_second(&cfg), 10.0);
        run(&mut z, &cfg, 90.0); // crosses second interval
        assert_eq!(z.stage, 2);
        assert_eq!(z.damage_per_second(&cfg), 15.0);
    }

    #[test]
    fn shrink_completes_to_target_then_holds() {
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        // Interval (90 s) + shrink window (half interval = 45 s) < 136 s.
        run(&mut z, &cfg, 136.0);
        assert_eq!(z.stage, 1);
        assert!(
            (z.current_radius - z.target_radius).abs() < 0.01,
            "current {} target {}",
            z.current_radius,
            z.target_radius
        );
        // Stage 1 target = 200 * 0.75 = 150.
        assert!((z.target_radius - 150.0).abs() < 0.01);
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // still before next interval at 180 s
        assert_eq!(z.stage, 1);
        assert_eq!(z.current_radius, settled);
    }

    #[test]
    fn mid_shrink_radius_is_linear_midpoint() {
        // Halfway through the shrink window (stage 1 starts at
        // 90 s, window is half the 90 s interval), current radius
        // sits at the linear midpoint of start and target.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 112.5);
        assert_eq!(z.stage, 1);
        assert!((z.target_radius - 150.0).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 175.0).abs() < 0.05,
            "current {} want ~175.0",
            z.current_radius
        );
    }

    #[test]
    fn stage2_mid_shrink_radius_is_linear_midpoint() {
        // Second-stage midpoint: prev_radius for stage 2 is the
        // stage-1 target (150), target is 200*0.75^2 = 112.5, and
        // halfway through the shrink window (t=180+22.5 s) the
        // radius sits at their linear midpoint, damage at stage 2.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 202.5);
        assert_eq!(z.stage, 2);
        assert!((z.target_radius - 112.5).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 131.25).abs() < 0.05,
            "current {} want ~131.25",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 15.0);
    }

    #[test]
    fn stage2_shrink_settles_to_target_then_holds() {
        // Stage-2 settled plateau (cf. stage-1 settle/hold above):
        // stage 2 starts at 180 s (2 * 90 s interval), target is
        // max(200 * 0.75^2, 5) = 112.5, prev_radius for stage 2 is
        // 200 * 0.75^(2-1) = 150, and the shrink window is
        // interval * 0.5 = 45 s (2700 ticks at dt = 1/60, each adding
        // dt/45 to progress, clamped by `.min(1.0)`), so at
        // 180 + 45 = 225 s progress has clamped at 1.0 and
        // current = 150 + (112.5 - 150) * 1.0 = 112.5. The > 0.99 /
        // 0.05 m bounds only cover f32 accumulation over 13500 ticks
        // (one tick short of the clamp would be 2699/2700 ~= 0.9996,
        // 0.014 m off); measured settling here is exact (1.0, 112.5).
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 225.0);
        assert_eq!(z.stage, 2);
        assert!(
            (z.target_radius - 112.5).abs() < 0.01,
            "target {} want ~112.5",
            z.target_radius
        );
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 112.5).abs() < 0.05,
            "current {} want ~112.5",
            z.current_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=255, before stage 3 at 270 s
        assert_eq!(z.stage, 2);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 15.0); // 5 * (1 + 2)
    }

    #[test]
    fn stage3_mid_shrink_radius_is_linear_midpoint() {
        // Stage-3 midpoint (t = 270 + 22.5 s): prev_radius is
        // 200 * 0.75^2 = 112.5, target is 200 * 0.75^3 = 84.375,
        // halfway through the shrink window the radius sits at
        // their linear midpoint, damage at stage 3.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 292.5);
        assert_eq!(z.stage, 3);
        assert!((z.target_radius - 84.375).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 98.4375).abs() < 0.05,
            "current {} want ~98.4375",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 20.0); // 5 * (1 + 3)
    }

    #[test]
    fn stage3_shrink_settles_to_target_then_holds() {
        // Stage-3 settled plateau (cf. stage-2 settle/hold):
        // stage 3 starts at 270 s, target is max(200 * 0.75^3, 5)
        // = 84.375, prev_radius is 112.5, and at 270 + 45 = 315 s
        // progress has clamped at 1.0 so current == target; it
        // then holds until stage 4 at 360 s.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 315.0);
        assert_eq!(z.stage, 3);
        assert!(
            (z.target_radius - 84.375).abs() < 0.01,
            "target {} want ~84.375",
            z.target_radius
        );
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 84.375).abs() < 0.05,
            "current {} want ~84.375",
            z.current_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=345, before stage 4 at 360 s
        assert_eq!(z.stage, 3);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 20.0); // 5 * (1 + 3)
    }

    #[test]
    fn stage4_mid_shrink_settles_to_target_then_holds() {
        // Stage-4 midpoint, settle, and hold (cf. stage-2/3 tests):
        // stage 4 starts at 360 s (4 * 90 s interval), target is
        // max(200 * 0.75^4, 5) = 63.28125, prev_radius is
        // 200 * 0.75^(4-1) = 84.375, and the shrink window is
        // interval * 0.5 = 45 s (2700 ticks at dt = 1/60, each adding
        // dt/45 to progress, clamped by `.min(1.0)`), so halfway at
        // 360 + 22.5 = 382.5 s progress is 0.5 and current is the
        // linear midpoint (84.375 + 63.28125) / 2 = 73.828125, while
        // at 360 + 45 = 405 s progress has clamped at 1.0 and
        // current = 84.375 + (63.28125 - 84.375) * 1.0 = 63.28125.
        // `run` ticks `(secs / dt) as u64` times: 382.5 s is 22950
        // ticks, the next 22.5 s adds 1350 (24300 total to t=405),
        // and a further 30 s (1800 ticks) reaches t=435, before
        // stage 5 at 450 s. The 0.01 progress / 0.05 m bounds only
        // cover f32 accumulation over those 24300 ticks (one tick
        // short of the clamp would be 2699/2700 ~= 0.9996 progress,
        // ~(84.375 - 63.28125) / 2700 ~= 0.008 m off target),
        // mirroring the stage-2/3 tolerance rationale.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 382.5);
        assert_eq!(z.stage, 4);
        assert!(
            (z.target_radius - 63.28125).abs() < 0.01,
            "target {} want ~63.28125",
            z.target_radius
        );
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 73.828125).abs() < 0.05,
            "current {} want ~73.828125",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 25.0); // 5 * (1 + 4)

        run(&mut z, &cfg, 22.5); // t=405, end of the shrink window
        assert_eq!(z.stage, 4);
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 63.28125).abs() < 0.05,
            "current {} want ~63.28125",
            z.current_radius
        );
        let settled = z.current_radius;

        run(&mut z, &cfg, 30.0); // t=435, before stage 5 at 450 s
        assert_eq!(z.stage, 4);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 25.0); // 5 * (1 + 4)
    }

    #[test]
    fn large_dt_advances_multiple_stages() {
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        z.update(200.0, &cfg); // > 2 intervals of 90 s
        assert_eq!(z.stage, 2, "both elapsed stages applied in one tick");
        assert!(z.timer_s < cfg.zone_shrink_interval_s);
        // Radius has moved off the start radius toward the stage-2 target.
        assert!(z.current_radius < cfg.zone_start_radius);
        assert!(z.current_radius >= z.target_radius);
    }

    #[test]
    fn bad_dt_is_noop() {
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        for dt in [-1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0] {
            z.update(dt, &cfg);
            assert_eq!(z.stage, 0, "dt={dt}");
            assert_eq!(z.timer_s, 0.0, "dt={dt}");
            assert_eq!(z.current_radius, cfg.zone_start_radius, "dt={dt}");
        }
    }

    #[test]
    fn outside_check_edges() {
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::new(10.0, 0.0, -20.0));
        let r = cfg.zone_start_radius; // 200
        // Center and interior are inside.
        assert!(!z.is_outside(Vec3::new(10.0, 0.0, -20.0)));
        assert!(!z.is_outside(Vec3::new(10.0, 0.0, -20.0 + r - 0.01)));
        // Exactly on the boundary is still inside (strict `>` check).
        assert!(!z.is_outside(Vec3::new(10.0 + r, 0.0, -20.0)));
        assert!(!z.is_outside(Vec3::new(10.0, 0.0, -20.0 - r)));
        // Just past the boundary (axis and diagonal) is outside.
        assert!(z.is_outside(Vec3::new(10.0 + r + 0.01, 0.0, -20.0)));
        let d = r * 0.8;
        assert!(z.is_outside(Vec3::new(10.0 + d, 0.0, -20.0 + d))); // diag dist ~1.13r
        assert!(!z.is_outside(Vec3::new(10.0 + d * 0.7, 0.0, -20.0 + d * 0.7)));
        // Y is ignored: the zone is a vertical cylinder.
        assert!(!z.is_outside(Vec3::new(10.0, 9999.0, -20.0)));
        assert!(z.is_outside(Vec3::new(10.0 + r + 1.0, -9999.0, -20.0)));

        // Shrinking: points near the old edge become outside once the
        // current radius passes them.
        z.current_radius = 50.0;
        assert!(z.is_outside(Vec3::new(10.0 + 50.01, 0.0, -20.0)));
        assert!(!z.is_outside(Vec3::new(10.0 + 49.99, 0.0, -20.0)));
    }

    #[test]
    fn huge_dt_hits_iteration_guard() {
        // One absurd finite dt would span ~11M intervals; the loop cap
        // stops at 100k stages instead of spinning, leaving the radius
        // parked at the end radius with timer still backed up.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        z.update(1e9, &cfg);
        assert_eq!(z.stage, 100_000);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert!(z.timer_s >= cfg.zone_shrink_interval_s);
    }

    #[test]
    fn damage_at_iteration_guard_stage_is_exact() {
        // At the 100k-stage guard cap, damage is still exact
        // linear: 5 * (1 + 100000) = 500005 (f32 integer-exact).
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        z.update(1e9, &cfg);
        assert_eq!(z.stage, 100_000);
        assert_eq!(z.damage_per_second(&cfg), 500_005.0);
    }

    #[test]
    fn stage13_target_floors_at_end_radius() {
        // Target floor activation tick-wise: stage 12 target is
        // 200*0.75^12 = 6.33 (above the 5.0 floor), stage 13 would
        // be 4.75 but clamps to zone_end_radius exactly; by the
        // end of its shrink window (1170 + 45 s) current settles
        // at the floor.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1215.0);
        assert_eq!(z.stage, 13);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert!(
            (z.current_radius - cfg.zone_end_radius).abs() < 0.05,
            "current {} want ~{}",
            z.current_radius,
            cfg.zone_end_radius
        );
    }

    #[test]
    fn stage13_mid_shrink_radius_is_linear_midpoint() {
        // Stage-13 midpoint (t = 1170 + 22.5 s): stage 13 starts
        // at 1170 s (13 * 90 s interval), prev_radius is
        // 200 * 0.75^12 = 6.335270404815674, target is
        // max(200 * 0.75^13, 5) = max(4.7514529296875, 5) = 5.0
        // exactly (floor-activated: first stage where the pure
        // geometric ladder falls below the end radius), and
        // halfway through the shrink window (interval * 0.5 =
        // 45 s) the radius sits at their linear midpoint
        // 6.335270404815674 - 0.667635202407837 = 5.667635202407837,
        // damage at stage 13. `run` ticks `(secs / dt) as u64`
        // times: 1192.5 s is 71550 ticks, so the 0.01 progress /
        // 0.05 m bounds only cover f32 accumulation over those
        // ticks (a few ticks' worth), mirroring the stage-12 test.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1192.5);
        assert_eq!(z.stage, 13);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 5.6676).abs() < 0.05,
            "current {} want ~5.6676",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 70.0); // 5 * (1 + 13)
    }

    #[test]
    fn stage13_shrink_settles_to_target_then_holds() {
        // Stage-13 settled plateau (cf. stage-7/10/11 settle/hold):
        // stage 13 starts at 1170 s (13 * 90 s interval), target is
        // max(200 * 0.75^13, 5) = 5.0 exactly (floor-activated: the
        // geometric value ~4.7515 falls below the 5.0 end radius),
        // prev_radius is 200 * 0.75^12 = 6.3353, and the shrink
        // window is interval * 0.5 = 45 s (2700 ticks at dt = 1/60,
        // each adding dt/45 to progress, clamped by `.min(1.0)`),
        // so at 1170 + 45 = 1215 s progress has clamped at 1.0 and
        // current = 6.3353 + (5.0 - 6.3353) * 1.0 = 5.0. `run` ticks
        // `(secs / dt) as u64` times: 1215 s is 72900 ticks, and a
        // further 30 s (1800 ticks) reaches t=1245, before stage 14
        // at 1260 s. The > 0.99 / 0.05 m bounds only cover f32
        // accumulation over those 72900 ticks (one tick short of
        // the clamp would be 2699/2700 ~= 0.9996 progress,
        // ~(6.3353 - 5.0) / 2700 ~= 0.0005 m off target), mirroring
        // the stage-7/10 tolerance rationale.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1215.0);
        assert_eq!(z.stage, 13);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - cfg.zone_end_radius).abs() < 0.05,
            "current {} want ~{}",
            z.current_radius,
            cfg.zone_end_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=1245, before stage 14 at 1260 s
        assert_eq!(z.stage, 13);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 70.0); // 5 * (1 + 13)
    }

    #[test]
    fn stage14_mid_shrink_is_pinned_at_floor() {
        // Stage-14 midpoint (t = 1260 + 22.5 s): stage 14 starts
        // at 1260 s (14 * 90 s interval), target is
        // max(200 * 0.75^14, 5) = max(3.5636, 5) = 5.0 exactly,
        // and prev_radius is likewise floored:
        // max(200 * 0.75^13, 5) = max(4.7515, 5) = 5.0, because
        // `prev_radius` applies the same `.max(cfg.zone_end_radius)`
        // floor as the target (not the unfloored 4.7515 ladder
        // value). So there is no rise toward the floor and no
        // 4.8757 midpoint: after stage 13 settles at 5.0 the
        // `current_radius > target_radius` guard in `update` is
        // false, shrink_progress stays at the 0.0 reset when the
        // stage advanced, and current stays pinned at the floor
        // halfway through stage 14's nominal shrink window.
        // `run` ticks `(secs / dt) as u64` times (~76950 ticks
        // to t=1282.5), but the exact asserts need no tolerance
        // because no f32 accumulation happens once the guard
        // stops advancing progress.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1282.5);
        assert_eq!(z.stage, 14);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert!(
            z.current_radius > 4.7515,
            "current {} want pinned at floor above unfloored 200*0.75^13",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 75.0); // 5 * (1 + 14)
    }

    #[test]
    fn stage14_shrink_settles_to_target_then_holds() {
        // Stage-14 settled plateau (cf. stage-13 settle/hold and the
        // stage-14 midpoint pin above): stage 14 starts at 1260 s
        // (14 * 90 s interval), target is
        // max(200 * 0.75^14, 5) = max(3.5636, 5) = 5.0 exactly
        // (zone.rs target floor), and prev_radius is likewise
        // floored: max(200 * 0.75^13, 5) = max(4.7515, 5) = 5.0.
        // After stage 13 settles at 5.0, current == target == 5.0,
        // so the `current_radius > target_radius` guard is false:
        // shrink_progress stays at the 0.0 reset when the stage
        // advanced and no f32 accumulation happens at all. That
        // contrasts the geometric stages, where current > target
        // initially, progress accumulates dt/45 per tick and clamps
        // at 1.0 (hence their > 0.99 tolerance). At the nominal
        // settle point 1260 + 45 = 1305 s (half-interval shrink
        // window) progress is therefore still exactly 0.0 and
        // current is still exactly the floor, and it holds to
        // t=1335, before stage 15 at 1350 s. Exact asserts need no
        // tolerance because the guard stops accumulation entirely,
        // as in the stage-14 midpoint test. `run` ticks
        // `(secs / dt) as u64` times: 1305 s is 78300 ticks, and a
        // further 30 s (1800 ticks) reaches t=1335.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1305.0);
        assert_eq!(z.stage, 14);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 75.0); // 5 * (1 + 14)
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=1335, before stage 15 at 1350 s
        assert_eq!(z.stage, 14);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, settled);
        assert_eq!(z.damage_per_second(&cfg), 75.0); // 5 * (1 + 14)
    }

    #[test]
    fn stage15_mid_shrink_is_pinned_at_floor() {
        // Stage-15 midpoint (t = 1350 + 22.5 s): stage 15 starts
        // at 1350 s (15 * 90 s interval), target is
        // max(200 * 0.75^15, 5) = max(2.6727, 5) = 5.0 exactly,
        // and prev_radius is likewise floored:
        // max(200 * 0.75^14, 5) = max(3.5636, 5) = 5.0, because
        // `prev_radius` applies the same `.max(cfg.zone_end_radius)`
        // floor as the target. After stage 14 settles at 5.0,
        // current == target == 5.0, so the
        // `current_radius > target_radius` guard in `update` is
        // false: shrink_progress stays at the 0.0 reset when the
        // stage advanced, and current stays pinned at the floor
        // halfway through stage 15's nominal shrink window
        // (interval * 0.5 = 45 s). That contrasts the geometric
        // midpoints, where current > target initially and progress
        // accumulates to ~0.5 halfway through the window. `run`
        // ticks `(secs / dt) as u64` times (1372.5 s is 82350
        // ticks), but the exact asserts need no tolerance because
        // the guard stops f32 accumulation entirely, as in the
        // stage-14 floor tests.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1372.5);
        assert_eq!(z.stage, 15);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 80.0); // 5 * (1 + 15)
    }

    #[test]
    fn stage15_shrink_settles_to_target_then_holds() {
        // Stage-15 settled plateau at the floor (cf. stage-13
        // settle/hold and stage-14 pinned-at-floor midpoint):
        // stage 15 starts at 1350 s (15 * 90 s interval), so its
        // nominal settle point is 1350 + 45 = 1395 s (shrink window
        // is interval * 0.5) and stage 16 starts at 1440 s. Target
        // is max(200 * 0.75^15, 5) = 5.0 exactly, and prev_radius
        // is likewise floored: max(200 * 0.75^14, 5) = 5.0, since
        // both apply `.max(cfg.zone_end_radius)`. After stage 13
        // settles at 5.0, `current_radius == target_radius == 5.0`,
        // so the `current > target` guard is false and
        // shrink_progress stays at its 0.0 reset on stage advance
        // instead of accumulating to the 1.0 clamp seen at
        // geometric (unfloored) stages. Exact equality is
        // therefore sound: no f32 accumulation happens once the
        // guard stops progress, mirroring the stage-14 midpoint.
        // `run` ticks `(secs / dt) as u64` times: 1395 s is 83700
        // ticks, and a further 30 s (1800 ticks) reaches t=1425,
        // before stage 16 at 1440 s.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1395.0);
        assert_eq!(z.stage, 15);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 80.0); // 5 * (1 + 15)
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=1425, before stage 16 at 1440 s
        assert_eq!(z.stage, 15);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, settled);
        assert_eq!(z.damage_per_second(&cfg), 80.0); // 5 * (1 + 15)
    }

    #[test]
    fn stage16_mid_shrink_is_pinned_at_floor() {
        // Stage-16 midpoint (t = 1440 + 22.5 s): stage 16 starts
        // at 1440 s (16 * 90 s interval), shrink window is
        // interval * 0.5 = 45 s, so midpoint is t=1462.5 s.
        // Target is max(200 * 0.75^16, 5) = max(2.0045, 5) = 5.0
        // exactly, and prev_radius is likewise floored:
        // max(200 * 0.75^15, 5) = max(2.6727, 5) = 5.0, because
        // both apply `.max(cfg.zone_end_radius)`. After stage 13
        // settles at 5.0, `current_radius == target_radius == 5.0`,
        // so the `current_radius > target_radius` guard is false:
        // shrink_progress stays at its 0.0 reset on stage advance
        // instead of accumulating to the ~0.5 midpoint seen at
        // geometric (unfloored) stages, and current stays pinned
        // at the floor. Exact equality is therefore sound: no
        // f32 accumulation happens once the guard stops progress,
        // mirroring the stage-14/15 floor tests. `run` ticks
        // `(secs / dt) as u64` times: 1462.5 s is 87750 ticks.
        // Damage keeps scaling despite the radius floor pinning.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1462.5);
        assert_eq!(z.stage, 16);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 85.0); // 5 * (1 + 16)
    }

    #[test]
    fn stage16_shrink_settles_to_target_then_holds() {
        // Stage-16 settled plateau at the floor (cf. stage-15
        // settle/hold and stage-14 pinned-at-floor midpoint):
        // stage 16 starts at 1440 s (16 * 90 s interval), so its
        // nominal settle point is 1440 + 45 = 1485 s (shrink window
        // is interval * 0.5) and stage 17 starts at 1530 s. Target
        // is max(200 * 0.75^16, 5) = max(2.0045, 5) = 5.0 exactly,
        // and prev_radius is likewise floored: max(200 * 0.75^15, 5)
        // = max(2.6727, 5) = 5.0, since both apply
        // `.max(cfg.zone_end_radius)`. After stage 13 settles at
        // 5.0, `current_radius == target_radius == 5.0`, so the
        // `current > target` guard is false and shrink_progress
        // stays at its 0.0 reset on stage advance instead of
        // accumulating to the 1.0 clamp seen at geometric
        // (unfloored) stages. Exact equality is therefore sound:
        // no f32 accumulation happens once the guard stops
        // progress, mirroring the stage-14/15 floor tests. Damage
        // keeps scaling at the floor: 5 * (1 + 16) = 85.0. `run`
        // ticks `(secs / dt) as u64` times: 1485 s is 89100 ticks,
        // and a further 30 s (1800 ticks) reaches t=1515, before
        // stage 17 at 1530 s.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1485.0);
        assert_eq!(z.stage, 16);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 85.0); // 5 * (1 + 16)
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=1515, before stage 17 at 1530 s
        assert_eq!(z.stage, 16);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, settled);
        assert_eq!(z.damage_per_second(&cfg), 85.0); // 5 * (1 + 16)
    }

    #[test]
    fn stage17_mid_shrink_is_pinned_at_floor() {
        // Stage-17 midpoint (t = 1530 + 22.5 s): stage 17 starts
        // at 1530 s (17 * 90 s interval), shrink window is
        // interval * 0.5 = 45 s, so midpoint is t=1552.5 s.
        // Target is max(200 * 0.75^17, 5) = max(1.5034, 5) = 5.0
        // exactly, and prev_radius is likewise floored:
        // max(200 * 0.75^16, 5) = max(2.0045, 5) = 5.0, because
        // both apply `.max(cfg.zone_end_radius)`. After stage 13
        // settles at 5.0, `current_radius == target_radius == 5.0`,
        // so the `current_radius > target_radius` guard is false:
        // shrink_progress stays at its 0.0 reset on stage advance
        // instead of accumulating to the ~0.5 midpoint seen at
        // geometric (unfloored) stages, and current stays pinned
        // at the floor. Exact equality is therefore sound: no
        // f32 accumulation happens once the guard stops progress,
        // mirroring the stage-14/15/16 floor tests. `run` ticks
        // `(secs / dt) as u64` times: 1552.5 s is 93150 ticks.
        // Damage keeps scaling despite the radius floor pinning.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1552.5);
        assert_eq!(z.stage, 17);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 90.0); // 5 * (1 + 17)
    }

    #[test]
    fn stage18_mid_shrink_is_pinned_at_floor() {
        // Stage-18 midpoint (t = 1620 + 22.5 s): stage 18 starts
        // at 1620 s (18 * 90 s interval), shrink window is
        // interval * 0.5 = 45 s, so midpoint is t=1642.5 s.
        // Target is max(200 * 0.75^18, 5) = max(1.1275, 5) = 5.0
        // exactly, and prev_radius is likewise floored:
        // max(200 * 0.75^17, 5) = max(1.5034, 5) = 5.0, because
        // both apply `.max(cfg.zone_end_radius)`. After stage 13
        // settles at 5.0, `current_radius == target_radius == 5.0`,
        // so the `current_radius > target_radius` guard is false:
        // shrink_progress stays at its 0.0 reset on stage advance
        // instead of accumulating to the ~0.5 midpoint seen at
        // geometric (unfloored) stages, and current stays pinned
        // at the floor. Exact equality is therefore sound: no
        // f32 accumulation happens once the guard stops progress,
        // mirroring the stage-14/15/16 floor tests. `run` ticks
        // `(secs / dt) as u64` times: 1642.5 s is 98550 ticks.
        // Damage keeps scaling despite the radius floor pinning.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1642.5);
        assert_eq!(z.stage, 18);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 95.0); // 5 * (1 + 18)
    }

    #[test]
    fn stage18_shrink_settles_to_target_then_holds() {
        // Stage-18 settled plateau at the floor (cf. stage-17
        // settle/hold and stage-18 pinned-at-floor midpoint):
        // stage 18 starts at 1620 s (18 * 90 s interval), so its
        // nominal settle point is 1620 + 45 = 1665 s (shrink window
        // is interval * 0.5) and stage 19 starts at 1710 s. Target
        // is max(200 * 0.75^18, 5) = max(1.1275, 5) = 5.0 exactly,
        // and prev_radius is likewise floored: max(200 * 0.75^17, 5)
        // = max(1.5034, 5) = 5.0, since both apply
        // `.max(cfg.zone_end_radius)`. After stage 13 settles at
        // 5.0, `current_radius == target_radius == 5.0`, so the
        // `current > target` guard is false and shrink_progress
        // stays at its 0.0 reset on stage advance instead of
        // accumulating to the 1.0 clamp seen at geometric
        // (unfloored) stages. Exact equality is therefore sound:
        // no f32 accumulation happens once the guard stops
        // progress, mirroring the stage-17 floor tests. Damage
        // keeps scaling at the floor: 5 * (1 + 18) = 95.0. `run`
        // ticks `(secs / dt) as u64` times: 1665 s is 99900 ticks,
        // and a further 30 s (1800 ticks) reaches t=1695, before
        // stage 19 at 1710 s.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1665.0);
        assert_eq!(z.stage, 18);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 95.0); // 5 * (1 + 18)
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=1695, before stage 19 at 1710 s
        assert_eq!(z.stage, 18);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, settled);
        assert_eq!(z.damage_per_second(&cfg), 95.0); // 5 * (1 + 18)
    }

    #[test]
    fn stage19_mid_shrink_is_pinned_at_floor() {
        // Stage-19 midpoint (t = 1710 + 22.5 s): stage 19 starts
        // at 1710 s (19 * 90 s interval), shrink window is
        // interval * 0.5 = 45 s, so midpoint is t=1732.5 s.
        // Target is max(200 * 0.75^19, 5) = max(0.8457, 5) = 5.0
        // exactly, and prev_radius is likewise floored:
        // max(200 * 0.75^18, 5) = max(1.1275, 5) = 5.0, because
        // both apply `.max(cfg.zone_end_radius)`. After stage 13
        // settles at 5.0, `current_radius == target_radius == 5.0`,
        // so the `current_radius > target_radius` guard is false:
        // shrink_progress stays at its 0.0 reset on stage advance
        // instead of accumulating to the ~0.5 midpoint seen at
        // geometric (unfloored) stages, and current stays pinned
        // at the floor. Exact equality is therefore sound: no
        // f32 accumulation happens once the guard stops progress,
        // mirroring the stage-14/15/16/17/18 floor tests. `run`
        // ticks `(secs / dt) as u64` times: 1732.5 s is 103950
        // ticks. Damage keeps scaling despite the radius floor
        // pinning: 5 * (1 + 19) = 100.0.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1732.5);
        assert_eq!(z.stage, 19);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 100.0); // 5 * (1 + 19)
    }

    #[test]
    fn stage19_shrink_settles_to_target_then_holds() {
        // Stage-19 settled plateau at the floor (cf. stage-17
        // settle/hold and the stage-19 pinned-at-floor midpoint
        // above): stage 19 starts at 1710 s (19 * 90 s interval),
        // so its nominal settle point is 1710 + 45 = 1755 s
        // (shrink window is interval * 0.5) and stage 20 starts
        // at 1800 s. Target is max(200 * 0.75^19, 5) = max(0.8457,
        // 5) = 5.0 exactly, and prev_radius is likewise floored:
        // max(200 * 0.75^18, 5) = max(1.1275, 5) = 5.0, since both
        // apply `.max(cfg.zone_end_radius)`. After stage 13
        // settles at 5.0, `current_radius == target_radius == 5.0`,
        // so the `current > target` guard is false and
        // shrink_progress stays at its 0.0 reset on stage advance
        // instead of accumulating to the 1.0 clamp seen at
        // geometric (unfloored) stages. Exact equality is
        // therefore sound: no f32 accumulation happens once the
        // guard stops progress, mirroring the stage-14/15/16/17
        // floor tests. Damage keeps scaling at the floor:
        // 5 * (1 + 19) = 100.0. `run` ticks `(secs / dt) as u64`
        // times: 1755 s is 105300 ticks, and a further 30 s
        // (1800 ticks) reaches t=1785, before stage 20 at 1800 s.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1755.0);
        assert_eq!(z.stage, 19);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 100.0); // 5 * (1 + 19)
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=1785, before stage 20 at 1800 s
        assert_eq!(z.stage, 19);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, settled);
        assert_eq!(z.damage_per_second(&cfg), 100.0); // 5 * (1 + 19)
    }

    #[test]
    fn stage20_shrink_settles_to_target_then_holds() {
        // Stage-20 settled plateau at the floor (cf. stage-19
        // settle/hold and the stage-19 pinned-at-floor midpoint):
        // stage 20 starts at 1800 s (20 * 90 s interval), so its
        // nominal settle point is 1800 + 45 = 1845 s (shrink window
        // is interval * 0.5) and stage 21 starts at 1890 s. Target
        // is max(200 * 0.75^20, 5) = max(0.6342, 5) = 5.0 exactly,
        // and prev_radius is likewise floored:
        // max(200 * 0.75^19, 5) = max(0.8457, 5) = 5.0, since both
        // apply `.max(cfg.zone_end_radius)`. After stage 13
        // settles at 5.0, `current_radius == target_radius == 5.0`,
        // so the `current > target` guard is false and
        // shrink_progress stays at its 0.0 reset on stage advance
        // instead of accumulating to the 1.0 clamp seen at
        // geometric (unfloored) stages. Exact equality is
        // therefore sound: no f32 accumulation happens once the
        // guard stops progress, mirroring the stage-14/15/16/17/18/19
        // floor tests. Damage keeps scaling at the floor:
        // 5 * (1 + 20) = 105.0. `run` ticks `(secs / dt) as u64`
        // times: 1845 s is 110700 ticks, and a further 30 s
        // (1800 ticks) reaches t=1875, before stage 21 at 1890 s.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1845.0);
        assert_eq!(z.stage, 20);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 105.0); // 5 * (1 + 20)
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=1875, before stage 21 at 1890 s
        assert_eq!(z.stage, 20);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, settled);
        assert_eq!(z.damage_per_second(&cfg), 105.0); // 5 * (1 + 20)
    }

    #[test]
    fn stage20_mid_shrink_is_pinned_at_floor() {
        // Stage-20 midpoint (t = 1800 + 22.5 s): stage 20 starts
        // at 1800 s (20 * 90 s interval), shrink window is
        // interval * 0.5 = 45 s, so midpoint is t=1822.5 s.
        // Target is max(200 * 0.75^20, 5) = max(0.6342, 5) = 5.0
        // exactly, and prev_radius is likewise floored:
        // max(200 * 0.75^19, 5) = max(0.8457, 5) = 5.0, because
        // both apply `.max(cfg.zone_end_radius)`. After stage 13
        // settles at 5.0, `current_radius == target_radius == 5.0`,
        // so the `current_radius > target_radius` guard is false:
        // shrink_progress stays at its 0.0 reset on stage advance
        // instead of accumulating to the ~0.5 midpoint seen at
        // geometric (unfloored) stages, and current stays pinned
        // at the floor. Exact equality is therefore sound: no
        // f32 accumulation happens once the guard stops progress,
        // mirroring the stage-14/15/16/17/18/19 floor tests. `run`
        // ticks `(secs / dt) as u64` times: 1822.5 s is 109350
        // ticks. Damage keeps scaling despite the radius floor
        // pinning: 5 * (1 + 20) = 105.0.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1822.5);
        assert_eq!(z.stage, 20);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 105.0); // 5 * (1 + 20)
    }

    #[test]
    fn stage21_mid_shrink_is_pinned_at_floor() {
        // Stage-21 midpoint (t = 1890 + 22.5 s): stage 21 starts
        // at 1890 s (21 * 90 s interval), shrink window is
        // interval * 0.5 = 45 s, so midpoint is t=1912.5 s.
        // Target is max(200 * 0.75^21, 5) = max(0.4757, 5) = 5.0
        // exactly, and prev_radius is likewise floored:
        // max(200 * 0.75^20, 5) = max(0.6342, 5) = 5.0, because
        // both apply `.max(cfg.zone_end_radius)`. After stage 13
        // settles at 5.0, `current_radius == target_radius == 5.0`,
        // so the `current_radius > target_radius` guard is false:
        // shrink_progress stays at its 0.0 reset on stage advance
        // instead of accumulating to the ~0.5 midpoint seen at
        // geometric (unfloored) stages, and current stays pinned
        // at the floor. Exact equality is therefore sound: no
        // f32 accumulation happens once the guard stops progress,
        // mirroring the stage-14/15/16/17/18/19/20 floor tests. `run`
        // ticks `(secs / dt) as u64` times: 1912.5 s is 114750
        // ticks. Damage keeps scaling despite the radius floor
        // pinning: 5 * (1 + 21) = 110.0.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1912.5);
        assert_eq!(z.stage, 21);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 110.0); // 5 * (1 + 21)
    }

    #[test]
    fn stage17_shrink_settles_to_target_then_holds() {
        // Stage-17 settled plateau at the floor (cf. stage-16
        // settle/hold and stage-14/15/16 pinned-at-floor midpoints):
        // stage 17 starts at 1530 s (17 * 90 s interval), so its
        // nominal settle point is 1530 + 45 = 1575 s (shrink window
        // is interval * 0.5) and stage 18 starts at 1620 s. Target
        // is max(200 * 0.75^17, 5) = max(1.5034, 5) = 5.0 exactly,
        // and prev_radius is likewise floored: max(200 * 0.75^16, 5)
        // = max(2.0045, 5) = 5.0, since both apply
        // `.max(cfg.zone_end_radius)`. After stage 13 settles at
        // 5.0, `current_radius == target_radius == 5.0`, so the
        // `current > target` guard is false and shrink_progress
        // stays at its 0.0 reset on stage advance instead of
        // accumulating to the 1.0 clamp seen at geometric
        // (unfloored) stages. Exact equality is therefore sound:
        // no f32 accumulation happens once the guard stops
        // progress, mirroring the stage-14/15/16 floor tests. Damage
        // keeps scaling at the floor: 5 * (1 + 17) = 90.0. `run`
        // ticks `(secs / dt) as u64` times: 1575 s is 94500 ticks,
        // and a further 30 s (1800 ticks) reaches t=1605, before
        // stage 18 at 1620 s.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1575.0);
        assert_eq!(z.stage, 17);
        assert_eq!(z.target_radius, cfg.zone_end_radius);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, cfg.zone_end_radius);
        assert_eq!(z.damage_per_second(&cfg), 90.0); // 5 * (1 + 17)
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=1605, before stage 18 at 1620 s
        assert_eq!(z.stage, 17);
        assert_eq!(z.shrink_progress, 0.0);
        assert_eq!(z.current_radius, settled);
        assert_eq!(z.damage_per_second(&cfg), 90.0); // 5 * (1 + 17)
    }

    #[test]
    fn stage9_mid_shrink_radius_is_linear_midpoint() {
        // Stage-9 midpoint (t = 810 + 22.5 s): prev_radius is
        // 200 * 0.75^8 = 20.0225830078125, target is 200 * 0.75^9 =
        // 15.016937225585938, halfway through the shrink window
        // the radius sits at their linear midpoint, damage at
        // stage 9.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 832.5);
        assert_eq!(z.stage, 9);
        assert!((z.target_radius - 15.0169).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 17.5198).abs() < 0.05,
            "current {} want ~17.5198",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 50.0); // 5 * (1 + 9)
    }

    #[test]
    fn stage9_shrink_settles_to_target_then_holds() {
        // Stage-9 settled plateau (cf. stage-8 settle/hold):
        // stage 9 starts at 810 s, target is max(200 * 0.75^9, 5)
        // = 15.016937225585938, prev_radius is 200 * 0.75^8, and
        // at 810 + 45 = 855 s progress has clamped at 1.0 so
        // current == target; it then holds until stage 10 at 900 s.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 855.0);
        assert_eq!(z.stage, 9);
        assert!(
            (z.target_radius - 15.0169).abs() < 0.01,
            "target {} want ~15.0169",
            z.target_radius
        );
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 15.0169).abs() < 0.05,
            "current {} want ~15.0169",
            z.current_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=885, before stage 10 at 900 s
        assert_eq!(z.stage, 9);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 50.0); // 5 * (1 + 9)
    }

    #[test]
    fn stage10_mid_shrink_radius_is_linear_midpoint() {
        // Stage-10 midpoint (t = 900 + 22.5 s): prev_radius is
        // 200 * 0.75^9 = 15.016937225585938, target is 200 * 0.75^10
        // = 11.262702941894531, halfway through the shrink window
        // the radius sits at their linear midpoint, damage at
        // stage 10.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 922.5);
        assert_eq!(z.stage, 10);
        assert!((z.target_radius - 11.2627).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 13.1398).abs() < 0.05,
            "current {} want ~13.1398",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 55.0); // 5 * (1 + 10)
    }

    #[test]
    fn stage10_shrink_settles_to_target_then_holds() {
        // Stage-10 settled plateau (cf. stage-9 settle/hold):
        // stage 10 starts at 900 s, target is max(200 * 0.75^10, 5)
        // = 11.262702941894531, prev_radius is 200 * 0.75^9, and
        // at 900 + 45 = 945 s progress has clamped at 1.0 so
        // current == target; it then holds until stage 11 at 990 s.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 945.0);
        assert_eq!(z.stage, 10);
        assert!(
            (z.target_radius - 11.2627).abs() < 0.01,
            "target {} want ~11.2627",
            z.target_radius
        );
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 11.2627).abs() < 0.05,
            "current {} want ~11.2627",
            z.current_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=975, before stage 11 at 990 s
        assert_eq!(z.stage, 10);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 55.0); // 5 * (1 + 10)
    }

    #[test]
    fn stage11_mid_shrink_radius_is_linear_midpoint() {
        // Stage-11 midpoint (t = 990 + 22.5 s): prev_radius is
        // 200 * 0.75^10 = 11.262702941894531, target is 200 * 0.75^11
        // = 8.447027206420898, halfway through the shrink window
        // the radius sits at their linear midpoint, damage at
        // stage 11.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1012.5);
        assert_eq!(z.stage, 11);
        assert!((z.target_radius - 8.447).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 9.8549).abs() < 0.05,
            "current {} want ~9.8549",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 60.0); // 5 * (1 + 11)
    }

    #[test]
    fn stage11_shrink_settles_to_target_then_holds() {
        // Stage-11 settled plateau (cf. stage-7/10 settle/hold):
        // stage 11 starts at 990 s (11 * 90 s interval), target is
        // max(200 * 0.75^11, 5) = 8.447027206420898, prev_radius is
        // 200 * 0.75^10 = 11.262702941894531, and the shrink window is
        // interval * 0.5 = 45 s (2700 ticks at dt = 1/60, each adding
        // dt/45 to progress, clamped by `.min(1.0)`), so at
        // 990 + 45 = 1035 s progress has clamped at 1.0 and
        // current = 11.262702941894531 + (8.447027206420898
        // - 11.262702941894531) * 1.0 = 8.447027206420898. `run`
        // ticks `(secs / dt) as u64` times: 1035 s is 62100 ticks,
        // and a further 30 s (1800 ticks) reaches t=1065, before
        // stage 12 at 1080 s. The > 0.99 / 0.05 m bounds only cover
        // f32 accumulation over those 62100 ticks (one tick short
        // of the clamp would be 2699/2700 ~= 0.9996 progress,
        // ~(11.262702941894531 - 8.447027206420898) / 2700
        // ~= 0.001 m off target), mirroring the stage-7/10
        // tolerance rationale.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1035.0);
        assert_eq!(z.stage, 11);
        assert!(
            (z.target_radius - 8.447).abs() < 0.01,
            "target {} want ~8.447",
            z.target_radius
        );
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 8.447).abs() < 0.05,
            "current {} want ~8.447",
            z.current_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=1065, before stage 12 at 1080 s
        assert_eq!(z.stage, 11);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 60.0); // 5 * (1 + 11)
    }

    #[test]
    fn stage12_shrink_settles_to_target_then_holds() {
        // Stage-12 settled plateau (cf. stage-11 settle/hold):
        // stage 12 starts at 1080 s, target is max(200 * 0.75^12, 5)
        // = 6.335270404815674, prev_radius is 200 * 0.75^11, and
        // at 1080 + 45 = 1125 s progress has clamped at 1.0 so
        // current == target; it then holds until stage 13 at 1170 s.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1125.0);
        assert_eq!(z.stage, 12);
        assert!(
            (z.target_radius - 6.3353).abs() < 0.01,
            "target {} want ~6.3353",
            z.target_radius
        );
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 6.3353).abs() < 0.05,
            "current {} want ~6.3353",
            z.current_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=1155, before stage 13 at 1170 s
        assert_eq!(z.stage, 12);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 65.0); // 5 * (1 + 12)
    }

    #[test]
    fn stage12_mid_shrink_radius_is_linear_midpoint() {
        // Stage-12 midpoint (t = 1080 + 22.5 s): stage 12 starts
        // at 1080 s (12 * 90 s interval), prev_radius is
        // 200 * 0.75^11 = 8.447027206420898, target is
        // max(200 * 0.75^12, 5) = 6.335270404815674 (above the
        // 5.0 floor), and halfway through the shrink window
        // (interval * 0.5 = 45 s) the radius sits at their linear
        // midpoint 8.447027206420898 - 1.055878400802612
        // = 7.391148805618286, damage at stage 12. `run` ticks
        // `(secs / dt) as u64` times: 1102.5 s is 66150 ticks, so
        // the 0.01 progress / 0.05 m bounds only cover f32
        // accumulation over those ticks (a few ticks' worth),
        // mirroring the stage-11 test.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 1102.5);
        assert_eq!(z.stage, 12);
        assert!((z.target_radius - 6.3353).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 7.3911).abs() < 0.05,
            "current {} want ~7.3911",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 65.0); // 5 * (1 + 12)
    }

    #[test]
    fn stage5_mid_shrink_radius_is_linear_midpoint() {
        // Stage-5 midpoint (t = 450 + 22.5 s): prev_radius is
        // 200 * 0.75^4 = 63.28125, target is 200 * 0.75^5 =
        // 47.4609375, halfway through the shrink window the
        // radius sits at their linear midpoint, damage at stage 5.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 472.5);
        assert_eq!(z.stage, 5);
        assert!((z.target_radius - 47.460_938).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 55.371_094).abs() < 0.05,
            "current {} want ~55.371_094",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 30.0); // 5 * (1 + 5)
    }

    #[test]
    fn stage5_shrink_settles_to_target_then_holds() {
        // Stage-5 settled plateau (cf. stage-2/3/4 settle/hold):
        // stage 5 starts at 450 s (5 * 90 s interval), target is
        // max(200 * 0.75^5, 5) = 47.4609375, prev_radius is
        // 200 * 0.75^(5-1) = 63.28125, and the shrink window is
        // interval * 0.5 = 45 s (2700 ticks at dt = 1/60, each adding
        // dt/45 to progress, clamped by `.min(1.0)`), so at
        // 450 + 45 = 495 s progress has clamped at 1.0 and
        // current = 63.28125 + (47.4609375 - 63.28125) * 1.0
        // = 47.4609375. `run` ticks `(secs / dt) as u64` times:
        // 495 s is 29700 ticks, and a further 30 s (1800 ticks)
        // reaches t=525, before stage 6 at 540 s. The > 0.99 /
        // 0.05 m bounds only cover f32 accumulation over those
        // 29700 ticks (one tick short of the clamp would be
        // 2699/2700 ~= 0.9996 progress, ~(63.28125 - 47.4609375)
        // / 2700 ~= 0.006 m off target), mirroring the stage-2/3/4
        // tolerance rationale.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 495.0);
        assert_eq!(z.stage, 5);
        assert!(
            (z.target_radius - 47.460_938).abs() < 0.01,
            "target {} want ~47.460_938",
            z.target_radius
        );
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 47.460_938).abs() < 0.05,
            "current {} want ~47.460_938",
            z.current_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=525, before stage 6 at 540 s
        assert_eq!(z.stage, 5);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 30.0); // 5 * (1 + 5)
    }

    #[test]
    fn stage6_mid_shrink_radius_is_linear_midpoint() {
        // Stage-6 midpoint (t = 540 + 22.5 s): prev_radius is
        // 200 * 0.75^5 = 47.4609375, target is 200 * 0.75^6 =
        // 35.595703125, halfway through the shrink window the
        // radius sits at their linear midpoint, damage at stage 6.
        // `run` ticks `(secs / dt) as u64` times: 562.5 s is 33750
        // ticks, so the 0.01 progress / 0.05 m bounds only cover f32
        // accumulation over those ticks, mirroring the stage-5 test.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 562.5);
        assert_eq!(z.stage, 6);
        assert!((z.target_radius - 35.5957).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 41.5283).abs() < 0.05,
            "current {} want ~41.5283",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 35.0); // 5 * (1 + 6)
    }

    #[test]
    fn stage7_mid_shrink_radius_is_linear_midpoint() {
        // Stage-7 midpoint (t = 630 + 22.5 s): prev_radius is
        // 200 * 0.75^6 = 35.595703125, target is 200 * 0.75^7 =
        // 26.69677734375, halfway through the shrink window the
        // radius sits at their linear midpoint, damage at stage 7.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 652.5);
        assert_eq!(z.stage, 7);
        assert!((z.target_radius - 26.6968).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 31.1462).abs() < 0.05,
            "current {} want ~31.1462",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 40.0); // 5 * (1 + 7)
    }

    #[test]
    fn stage7_shrink_settles_to_target_then_holds() {
        // Stage-7 settled plateau (cf. stage-2/3/4/5/6 settle/hold):
        // stage 7 starts at 630 s (7 * 90 s interval), target is
        // max(200 * 0.75^7, 5) = 26.69677734375, prev_radius is
        // 200 * 0.75^(7-1) = 35.595703125, and the shrink window is
        // interval * 0.5 = 45 s (2700 ticks at dt = 1/60, each adding
        // dt/45 to progress, clamped by `.min(1.0)`), so at
        // 630 + 45 = 675 s progress has clamped at 1.0 and
        // current = 35.595703125 + (26.69677734375 - 35.595703125) * 1.0
        // = 26.69677734375. `run` ticks `(secs / dt) as u64` times:
        // 675 s is 40500 ticks, and a further 30 s (1800 ticks)
        // reaches t=705, before stage 8 at 720 s. The > 0.99 /
        // 0.05 m bounds only cover f32 accumulation over those
        // 40500 ticks (one tick short of the clamp would be
        // 2699/2700 ~= 0.9996 progress, ~(35.595703125 - 26.69677734375)
        // / 2700 ~= 0.003 m off target), mirroring the stage-6
        // tolerance rationale.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 675.0);
        assert_eq!(z.stage, 7);
        assert!(
            (z.target_radius - 26.6968).abs() < 0.01,
            "target {} want ~26.6968",
            z.target_radius
        );
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 26.6968).abs() < 0.05,
            "current {} want ~26.6968",
            z.current_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=705, before stage 8 at 720 s
        assert_eq!(z.stage, 7);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 40.0); // 5 * (1 + 7)
    }

    #[test]
    fn stage8_mid_shrink_radius_is_linear_midpoint() {
        // Stage-8 midpoint (t = 720 + 22.5 s): prev_radius is
        // 200 * 0.75^7 = 26.69677734375, target is
        // max(200 * 0.75^8, 5) = 20.0225830078125, halfway through
        // the shrink window the radius sits at their linear
        // midpoint 26.69677734375 - 3.33709716796875 = 23.35968...,
        // damage at stage 8. `run` ticks `(secs / dt) as u64`
        // times: 742.5 s is 44550 ticks, so the 0.01 progress /
        // 0.05 m bounds only cover f32 accumulation over those
        // ticks (a few ticks' worth), mirroring the stage-7 test.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 742.5);
        assert_eq!(z.stage, 8);
        assert!((z.target_radius - 20.0226).abs() < 0.01);
        assert!(
            (z.shrink_progress - 0.5).abs() < 0.01,
            "progress {} want ~0.5",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 23.3597).abs() < 0.05,
            "current {} want ~23.3597",
            z.current_radius
        );
        assert_eq!(z.damage_per_second(&cfg), 45.0); // 5 * (1 + 8)
    }

    #[test]
    fn stage8_shrink_settles_to_target_then_holds() {
        // Stage-8 settled plateau (cf. stage-7/9/13 settle/hold):
        // stage 8 starts at 720 s (8 * 90 s interval), target is
        // max(200 * 0.75^8, 5) = 20.0225830078125 (above the 5.0
        // floor), prev_radius is 200 * 0.75^(8-1) = 26.69677734375,
        // and the shrink window is interval * 0.5 = 45 s (2700
        // ticks at dt = 1/60, each adding dt/45 to progress,
        // clamped by `.min(1.0)`), so at 720 + 45 = 765 s progress
        // has clamped at 1.0 and current = 26.69677734375
        // + (20.0225830078125 - 26.69677734375) * 1.0
        // = 20.0225830078125. `run` ticks `(secs / dt) as u64`
        // times: 765 s is 45900 ticks, and a further 30 s (1800
        // ticks) reaches t=795, before stage 9 at 810 s. The
        // > 0.99 / 0.05 m bounds only cover f32 accumulation over
        // those 45900 ticks (one tick short of the clamp would be
        // 2699/2700 ~= 0.9996 progress, ~(26.69677734375
        // - 20.0225830078125) / 2700 ~= 0.002 m off target),
        // mirroring the stage-7/9/13 tolerance rationale.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 765.0);
        assert_eq!(z.stage, 8);
        assert!(
            (z.target_radius - 20.0226).abs() < 0.01,
            "target {} want ~20.0226",
            z.target_radius
        );
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 20.0226).abs() < 0.05,
            "current {} want ~20.0226",
            z.current_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=795, before stage 9 at 810 s
        assert_eq!(z.stage, 8);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 45.0); // 5 * (1 + 8)
    }

    #[test]
    fn stage6_shrink_settles_to_target_then_holds() {
        // Stage-6 settled plateau (cf. stage-2/3/4/5 settle/hold):
        // stage 6 starts at 540 s (6 * 90 s interval), target is
        // max(200 * 0.75^6, 5) = 35.595703125, prev_radius is
        // 200 * 0.75^(6-1) = 47.4609375, and the shrink window is
        // interval * 0.5 = 45 s (2700 ticks at dt = 1/60, each adding
        // dt/45 to progress, clamped by `.min(1.0)`), so at
        // 540 + 45 = 585 s progress has clamped at 1.0 and
        // current = 47.4609375 + (35.595703125 - 47.4609375) * 1.0
        // = 35.595703125. `run` ticks `(secs / dt) as u64` times:
        // 585 s is 35100 ticks, and a further 30 s (1800 ticks)
        // reaches t=615, before stage 7 at 630 s. The > 0.99 /
        // 0.05 m bounds only cover f32 accumulation over those
        // 35100 ticks (one tick short of the clamp would be
        // 2699/2700 ~= 0.9996 progress, ~(47.4609375 - 35.595703125)
        // / 2700 ~= 0.004 m off target), mirroring the stage-4/5
        // tolerance rationale.
        let cfg = Config::default();
        let mut z = ZoneState::new(&cfg, Vec3::ZERO);
        run(&mut z, &cfg, 585.0);
        assert_eq!(z.stage, 6);
        assert!(
            (z.target_radius - 35.5957).abs() < 0.01,
            "target {} want ~35.5957",
            z.target_radius
        );
        assert!(
            z.shrink_progress > 0.99,
            "progress {} want clamped at 1.0",
            z.shrink_progress
        );
        assert!(
            (z.current_radius - 35.5957).abs() < 0.05,
            "current {} want ~35.5957",
            z.current_radius
        );
        let settled = z.current_radius;
        run(&mut z, &cfg, 30.0); // t=615, before stage 7 at 630 s
        assert_eq!(z.stage, 6);
        assert!(
            (z.current_radius - settled).abs() < 0.01,
            "held {} settled {}",
            z.current_radius,
            settled
        );
        assert_eq!(z.damage_per_second(&cfg), 35.0); // 5 * (1 + 6)
    }

    #[test]
    fn nan_position_is_not_outside() {
        // NaN XZ distance compares false against the radius, so a
        // non-finite position reads as inside (no zone damage);
        // +inf distance is outside as expected.
        let cfg = Config::default();
        let z = ZoneState::new(&cfg, Vec3::ZERO);
        assert!(!z.is_outside(Vec3::NAN));
        assert!(z.is_outside(Vec3::new(f32::INFINITY, 0.0, 0.0)));
    }
}
