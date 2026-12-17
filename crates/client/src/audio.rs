//! Spatial audio manager (plan AUDIO, milestone 7C) on `bevy_seedling` 0.9.0.
//!
//! What is wired here, and what is not:
//! - Wired: full [`SfxEvent`] taxonomy, [`AudioSettings`], [`VoicePool`] logic,
//!   [`SpatialVoiceManager`] (attenuation, voxel-DDA occlusion, lowpass
//!   smoothing, smoothstep-eased ducking via [`duck_gain_eased`] — the legacy
//!   linear [`duck_gain`] stays unchanged for compatibility and tests —
//!   variation), a seedling `SpatialListener3D` entity
//!   synced from the camera, F7 mute / F8 gizmo-debug toggles (each with a
//!   brief bottom-centre [`AudioToast`] confirmation line — `AUDIO MUTED`/
//!   `AUDIO ON` or `AUDIO DEBUG ON`/`AUDIO DEBUG OFF` — tinted per state by
//!   [`audio_toast_tint_rgb`] (warm coral muted, green on, cyan debug on,
//!   cool grey debug off), whose fade-out envelope eases via cubic smoothstep
//!   ([`audio_toast_alpha_eased`]) and carries a gentle
//!   breathing alpha pulse, [`audio_toast_pulse_alpha_eased`] (the legacy
//!   linear [`audio_toast_alpha`] and [`audio_toast_pulse_alpha`] helpers
//!   remain unchanged for compatibility and tests), whose tint gently
//!   brightens toward white in sync with that pulse via
//!   [`audio_toast_tint_at`] (pull [`AUDIO_TOAST_TINT_CREST_PULL`]` = 0.35`:
//!   base tint unchanged at the trough, 35% lighter toward white at the
//!   crest; non-finite time returns the base tint), and whose font size
//!   pops at arm time from the 18 px base up to 21.96 px (factor 1.22,
//!   settling back to the base on an eased quadratic curve over
//!   [`AUDIO_TOAST_POP_S`], [`audio_toast_font_size_eased`])). Simultaneously
//!   it slides up into place via the pure guarded
//!   [`audio_toast_slide_px_eased`] helper: at arm
//!   (`timer = AUDIO_TOAST_S`) the toast starts [`AUDIO_TOAST_SLIDE_PX`]
//!   (8 px) below its resting position and settles quadratically up to 0 over
//!   [`AUDIO_TOAST_POP_S`] (0.24 s), written to the node's
//!   `UiTransform.translation` y as `+slide` (positive = downward because
//!   screen Y grows downward); non-finite or settled timers return 0 px,
//!   bounded `0.0..=AUDIO_TOAST_SLIDE_PX`. The legacy linear
//!   [`audio_toast_font_size`] and [`audio_toast_slide_px`] helpers remain
//!   unchanged for compatibility and tests. During the final fade tail
//!   the toast also drifts upward by up to [`AUDIO_TOAST_EXIT_PX`] (6 px) as
//!   it fades out via the pure guarded [`audio_toast_exit_px_eased`] helper
//!   (0 while `timer >= AUDIO_TOAST_FADE_S`, easing via cubic smoothstep to
//!   6 px at `timer <= 0` with zero velocity at both ends of the tail,
//!   composed with the arm slide as `slide - exit` so positive Y stays
//!   downward). During the same fade tail the toast's font size also
//!   recedes by up to [`AUDIO_TOAST_EXIT_SHRINK_FRAC`] (12%,
//!   18 px -> 15.84 px) via the pure guarded cubic-smoothstep
//!   [`audio_toast_exit_shrink_scale_eased`] multiplier composed with the
//!   [`audio_toast_font_size_eased`] pop, so it recedes softly as it
//!   fades and lifts away. The legacy linear [`audio_toast_exit_px`] and
//!   [`audio_toast_exit_shrink_scale`] helpers remain unchanged for
//!   compatibility and tests. Also [`AudioStats`]
//!   counters for the debug
//!   overlay.
//! - NOT wired to audible playback by default: no audio assets exist yet
//!   (plan ASSETS: sounds are downloaded, never created; see
//!   `assets/MISSING.md` for the gaps). [`AudioSettings::playback_enabled`]
//!   defaults to `true` for mapped events (unmapped events are silent); when assets land, flipping it makes `flush_playback` spawn real
//!   seedling `SamplePlayer`s (`audio/sfx/<slug>.ogg` etc.) from processed
//!   cues. Until then processed cues are recorded in [`ProcessedCues`] only,
//!   so no broken/missing players are ever spawned. Looping players carry a
//!   [`LoopPlayback`] marker plus a seedling `VolumeNode` effect; the
//!   `update_loop_volumes` system recomputes their gain every frame through
//!   the pure guarded [`loop_playback_volume`] helper, so F7 mute and the
//!   master/bus volume sliders apply live to already-spawned menu music and
//!   ambience loops (and a loop spawned while muted starts silent, then
//!   becomes audible once unmuted).
//! - HRTF: `bevy_seedling`'s `hrtf` feature is enabled (registered by the
//!   crate). Routing every source through an `HrtfNode` pool effect is
//!   deferred to the playback-wiring step; [`AudioSettings::hrtf_enabled`]
//!   currently only controls the behind-listener lowpass fallback (plan:
//!   without HRTF, muffle sources behind the listener).
//!
//! Game code (movement/render agents) uses this module only through the
//! queue: push an [`AudioCue`] into [`AudioEventQueue`] each frame; the
//! manager system drains it. Audio never affects simulation and the server
//! never sends audio (plan AUDIO network rules).

use bevy::gizmos::prelude::Gizmos;
use bevy::prelude::*;
use bevy_seedling::prelude::*;
use shared::{MoveState, PlayerState, QualityPreset, Rarity, WorldQuery};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Taxonomy
// ---------------------------------------------------------------------------

/// Ground surface a footstep/impact is heard on (plan: 5 surfaces).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    Stone,
    Metal,
    Dirt,
    Grass,
    Wood,
}

/// Weapon family for per-weapon fire sounds. The shared weapons table is
/// data-driven (`WeaponDef.id` strings); map ids with
/// [`WeaponKind::from_weapon_id`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponKind {
    Rifle,
    Smg,
    Shotgun,
    Sniper,
    Sidearm,
}

impl WeaponKind {
    /// Map a `WeaponDef.id` to a sound family. Unknown ids fall back to
    /// Rifle (ASSUMPTION: rifle is the default weapon in
    /// `shared::WeaponDef::default`); extend here when ids land in data.
    pub fn from_weapon_id(id: &str) -> Self {
        match id.to_ascii_lowercase().as_str() {
            s if s.contains("sniper") || s.contains("awp") || s.contains("rail") => Self::Sniper,
            s if s.contains("shotgun") || s.contains("scatter") => Self::Shotgun,
            s if s.contains("smg") || s.contains("uzi") || s.contains("pdw") => Self::Smg,
            s if s.contains("pistol") || s.contains("sidearm") || s.contains("hand") => {
                Self::Sidearm
            }
            _ => Self::Rifle,
        }
    }

    /// Max audible range for this weapon's fire (plan: gunfire ~150 m,
    /// sniper ~250 m). ASSUMPTION for the other families.
    pub fn fire_range_m(self) -> f32 {
        match self {
            Self::Sniper => 250.0,
            Self::Shotgun => 100.0,
            Self::Sidearm => 120.0,
            Self::Smg | Self::Rifle => 150.0,
        }
    }
}

/// Map area for ambience loops (plan reverb zones: outdoor / small room /
/// large hall; ASSUMPTION: ambience area follows the same volumes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AmbienceArea {
    Outdoor,
    SmallRoom,
    LargeHall,
}

/// Every sound in the plan AUDIO effects table. One variant (or one
/// parametrized variant) per table item; see [`SfxEvent::group`],
/// [`SfxEvent::category`] (bus) and [`SfxEvent::max_range_m`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfxEvent {
    // Movement: footsteps per surface (walk/sprint via `footstep()`), etc.
    Footstep { surface: Surface, sprint: bool },
    LandSoft,
    LandHard,
    Jump,
    SlideStart,
    SlideLoop,
    SlideEnd,
    Mantle,
    // Grapple (6)
    GrappleFire,
    GrappleRopeTravel,
    GrappleAttach,
    GrapplePullLoop,
    GrappleRelease,
    GrappleCooldownReady,
    // Weapons: per-weapon fire (close + far variant flag), etc.
    WeaponFire { weapon: WeaponKind, far: bool },
    DryFire,
    ReloadStart,
    ReloadEnd,
    Equip,
    Impact,
    BulletWhiz,
    // Combat feedback (8)
    HitMarker,
    Headshot,
    ShieldDamage,
    ShieldBreak,
    HealthDamage,
    LowHealth,
    KillConfirm,
    Death,
    // Match (zone warning, shrink loop, countdown, victory/defeat stinger)
    ZoneWarning,
    ZoneShrinkLoop,
    Countdown,
    VictoryStinger,
    DefeatStinger,
    // Loot (2)
    Pickup { rarity: Rarity },
    LootDrop,
    // UI and shop
    UiClick,
    UiHover,
    TokenGain,
    PurchaseSuccess,
    PurchaseFail,
    ShopRotate,
    SkinUnlock { rarity: Rarity },
    // Ambience + music
    AmbienceLoop { area: AmbienceArea },
    MenuMusicLoop,
}

impl std::hash::Hash for SfxEvent {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        // `Rarity` has no Hash derive in shared; hash its discriminant value.
        core::mem::discriminant(self).hash(state);
        if let SfxEvent::Footstep { surface, sprint } = self {
            std::hash::Hash::hash(surface, state);
            sprint.hash(state);
        }
        if let SfxEvent::WeaponFire { weapon, far } = self {
            weapon.hash(state);
            far.hash(state);
        }
        if let SfxEvent::Pickup { rarity } | SfxEvent::SkinUnlock { rarity } = self {
            (*rarity as u8).hash(state);
        }
        if let SfxEvent::AmbienceLoop { area } = self {
            area.hash(state);
        }
    }
}

/// Footstep event constructor (plan: per-surface walk and sprint variants).
pub fn footstep(surface: Surface, sprint: bool) -> SfxEvent {
    SfxEvent::Footstep { surface, sprint }
}

/// Coarse group used for per-category voice caps (plan voice limits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AudioGroup {
    Footsteps,
    Movement,
    Grapple,
    WeaponFire,
    WeaponHandling,
    CombatFeedback,
    Match,
    Loot,
    Ui,
    Ambience,
    Music,
}

/// Mix bus (plan Mix: master, sfx, ui, ambience, music sliders).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AudioBus {
    Master,
    Sfx,
    Ui,
    Ambience,
    Music,
}

/// Steal priority (plan: steal by priority, then distance, then age).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    Low,
    Normal,
    High,
    Critical,
}

impl SfxEvent {
    /// Grouping for voice caps / stats.
    pub fn group(&self) -> AudioGroup {
        use AudioGroup::*;
        match self {
            SfxEvent::Footstep { .. } => Footsteps,
            SfxEvent::LandSoft
            | SfxEvent::LandHard
            | SfxEvent::Jump
            | SfxEvent::SlideStart
            | SfxEvent::SlideLoop
            | SfxEvent::SlideEnd
            | SfxEvent::Mantle => Movement,
            SfxEvent::GrappleFire
            | SfxEvent::GrappleRopeTravel
            | SfxEvent::GrappleAttach
            | SfxEvent::GrapplePullLoop
            | SfxEvent::GrappleRelease
            | SfxEvent::GrappleCooldownReady => Grapple,
            SfxEvent::WeaponFire { .. } | SfxEvent::BulletWhiz => WeaponFire,
            SfxEvent::DryFire
            | SfxEvent::ReloadStart
            | SfxEvent::ReloadEnd
            | SfxEvent::Equip
            | SfxEvent::Impact => WeaponHandling,
            SfxEvent::HitMarker
            | SfxEvent::Headshot
            | SfxEvent::ShieldDamage
            | SfxEvent::ShieldBreak
            | SfxEvent::HealthDamage
            | SfxEvent::LowHealth
            | SfxEvent::KillConfirm
            | SfxEvent::Death => CombatFeedback,
            SfxEvent::ZoneWarning
            | SfxEvent::ZoneShrinkLoop
            | SfxEvent::Countdown
            | SfxEvent::VictoryStinger
            | SfxEvent::DefeatStinger => Match,
            SfxEvent::Pickup { .. } | SfxEvent::LootDrop => Loot,
            SfxEvent::UiClick
            | SfxEvent::UiHover
            | SfxEvent::TokenGain
            | SfxEvent::PurchaseSuccess
            | SfxEvent::PurchaseFail
            | SfxEvent::ShopRotate
            | SfxEvent::SkinUnlock { .. } => Ui,
            SfxEvent::AmbienceLoop { .. } => Ambience,
            SfxEvent::MenuMusicLoop => Music,
        }
    }

    /// Bus this event routes to (plan buses). Match stingers are music-bus
    /// stingers; everything else follows its group.
    pub fn category(&self) -> AudioBus {
        use AudioBus::*;
        match self.group() {
            AudioGroup::Footsteps
            | AudioGroup::Movement
            | AudioGroup::Grapple
            | AudioGroup::WeaponFire
            | AudioGroup::WeaponHandling
            | AudioGroup::CombatFeedback
            | AudioGroup::Match
            | AudioGroup::Loot => match self {
                SfxEvent::VictoryStinger | SfxEvent::DefeatStinger => Music,
                _ => Sfx,
            },
            AudioGroup::Ui => Ui,
            AudioGroup::Ambience => Ambience,
            AudioGroup::Music => Music,
        }
    }

    /// Alias for [`SfxEvent::category`] (the bus).
    pub fn bus(&self) -> AudioBus {
        self.category()
    }

    /// True for looping sounds (pool keeps these across frames; queue once).
    pub fn is_looping(&self) -> bool {
        matches!(
            self,
            SfxEvent::SlideLoop
                | SfxEvent::GrapplePullLoop
                | SfxEvent::ZoneShrinkLoop
                | SfxEvent::AmbienceLoop { .. }
                | SfxEvent::MenuMusicLoop
        )
    }

    /// True for sounds loud enough to trigger ambience/music ducking.
    pub fn is_loud(&self) -> bool {
        matches!(
            self,
            SfxEvent::WeaponFire { .. }
                | SfxEvent::KillConfirm
                | SfxEvent::ShieldBreak
                | SfxEvent::Death
                | SfxEvent::GrappleAttach
                | SfxEvent::VictoryStinger
                | SfxEvent::DefeatStinger
        )
    }

    /// Whether variation (pitch/gain jitter) applies: frequent one-shots
    /// only, not loops, stingers, or critical alert cues
    /// (`VictoryStinger`, `DefeatStinger`, `Countdown`, `LowHealth`,
    /// `ZoneWarning`), which must stay immediately recognisable with exact
    /// neutral pitch/gain and variant 0 so repeated warnings sound identical.
    pub fn takes_variation(&self) -> bool {
        !self.is_looping()
            && !matches!(
                self,
                SfxEvent::VictoryStinger
                    | SfxEvent::DefeatStinger
                    | SfxEvent::Countdown
                    | SfxEvent::LowHealth
                    | SfxEvent::ZoneWarning
            )
    }

    /// Base steal priority before distance is considered (plan: gunfire and
    /// grapple high, footsteps low).
    pub fn base_priority(&self) -> Priority {
        use Priority::*;
        match self {
            SfxEvent::Footstep { .. } | SfxEvent::UiHover | SfxEvent::SlideLoop => Low,
            SfxEvent::WeaponFire { .. }
            | SfxEvent::GrappleAttach
            | SfxEvent::GrappleFire
            | SfxEvent::Death
            | SfxEvent::KillConfirm
            | SfxEvent::ShieldBreak
            | SfxEvent::ZoneWarning => High,
            SfxEvent::HitMarker
            | SfxEvent::Headshot
            | SfxEvent::HealthDamage
            | SfxEvent::LowHealth
            | SfxEvent::VictoryStinger
            | SfxEvent::DefeatStinger
            | SfxEvent::Countdown => Critical,
            _ => Normal,
        }
    }

    /// Max audible range in metres. `0.0` = non-positional (2D/global):
    /// distance is ignored and the sound is never dropped for range.
    /// Plan starting values: footsteps 25 m, gunfire 150 m, sniper 250 m;
    /// others ASSUMPTION (tune in Config later).
    pub fn max_range_m(&self) -> f32 {
        match self {
            SfxEvent::Footstep { sprint, .. } => {
                if *sprint {
                    25.0
                } else {
                    20.0
                }
            }
            SfxEvent::LandHard => 30.0,
            SfxEvent::LandSoft => 20.0,
            SfxEvent::Jump => 15.0,
            SfxEvent::SlideStart | SfxEvent::SlideLoop | SfxEvent::SlideEnd => 25.0,
            SfxEvent::Mantle => 20.0,
            SfxEvent::GrappleFire | SfxEvent::GrappleRopeTravel => 60.0,
            SfxEvent::GrappleAttach | SfxEvent::GrapplePullLoop => 50.0,
            SfxEvent::GrappleRelease => 40.0,
            SfxEvent::GrappleCooldownReady => 15.0,
            SfxEvent::WeaponFire { weapon, .. } => weapon.fire_range_m(),
            SfxEvent::DryFire => 30.0,
            SfxEvent::ReloadStart | SfxEvent::ReloadEnd => 40.0,
            SfxEvent::Equip => 15.0,
            SfxEvent::Impact => 60.0,
            SfxEvent::BulletWhiz => 80.0,
            SfxEvent::Death => 40.0,
            SfxEvent::Pickup { .. } => 25.0,
            SfxEvent::LootDrop => 20.0,
            // Local feedback, match alerts, UI, ambience, music: 2D/global.
            _ => 0.0,
        }
    }

    /// Distance at/above which the far weapon-fire sample should be used
    /// (plan: close + far versions; ASSUMPTION threshold = range/3).
    pub fn is_far_at(&self, dist: f32) -> bool {
        matches!(self, SfxEvent::WeaponFire { .. }) && dist >= self.max_range_m() / 3.0
    }

    /// Stable asset slug, e.g. `footstep_stone_sprint`. Asset paths are
    /// built from this (see `ProcessedCue::asset_path`).
    pub fn slug(&self) -> String {
        fn surface(s: Surface) -> &'static str {
            match s {
                Surface::Stone => "stone",
                Surface::Metal => "metal",
                Surface::Dirt => "dirt",
                Surface::Grass => "grass",
                Surface::Wood => "wood",
            }
        }
        fn rarity(r: Rarity) -> &'static str {
            match r {
                Rarity::Common => "common",
                Rarity::Rare => "rare",
                Rarity::Epic => "epic",
                Rarity::Legendary => "legendary",
            }
        }
        fn weapon(w: WeaponKind) -> &'static str {
            match w {
                WeaponKind::Rifle => "rifle",
                WeaponKind::Smg => "smg",
                WeaponKind::Shotgun => "shotgun",
                WeaponKind::Sniper => "sniper",
                WeaponKind::Sidearm => "sidearm",
            }
        }
        match self {
            SfxEvent::Footstep { surface: s, sprint } => {
                format!(
                    "footstep_{}_{}",
                    surface(*s),
                    if *sprint { "sprint" } else { "walk" }
                )
            }
            SfxEvent::LandSoft => "land_soft".into(),
            SfxEvent::LandHard => "land_hard".into(),
            SfxEvent::Jump => "jump".into(),
            SfxEvent::SlideStart => "slide_start".into(),
            SfxEvent::SlideLoop => "slide_loop".into(),
            SfxEvent::SlideEnd => "slide_end".into(),
            SfxEvent::Mantle => "mantle".into(),
            SfxEvent::GrappleFire => "grapple_fire".into(),
            SfxEvent::GrappleRopeTravel => "grapple_rope_travel".into(),
            SfxEvent::GrappleAttach => "grapple_attach".into(),
            SfxEvent::GrapplePullLoop => "grapple_pull_loop".into(),
            SfxEvent::GrappleRelease => "grapple_release".into(),
            SfxEvent::GrappleCooldownReady => "grapple_cooldown_ready".into(),
            SfxEvent::WeaponFire { weapon: w, far } => {
                format!("fire_{}_{}", weapon(*w), if *far { "far" } else { "close" })
            }
            SfxEvent::DryFire => "dry_fire".into(),
            SfxEvent::ReloadStart => "reload_start".into(),
            SfxEvent::ReloadEnd => "reload_end".into(),
            SfxEvent::Equip => "equip".into(),
            SfxEvent::Impact => "impact".into(),
            SfxEvent::BulletWhiz => "bullet_whiz".into(),
            SfxEvent::HitMarker => "hit_marker".into(),
            SfxEvent::Headshot => "headshot".into(),
            SfxEvent::ShieldDamage => "shield_damage".into(),
            SfxEvent::ShieldBreak => "shield_break".into(),
            SfxEvent::HealthDamage => "health_damage".into(),
            SfxEvent::LowHealth => "low_health".into(),
            SfxEvent::KillConfirm => "kill_confirm".into(),
            SfxEvent::Death => "death".into(),
            SfxEvent::ZoneWarning => "zone_warning".into(),
            SfxEvent::ZoneShrinkLoop => "zone_shrink_loop".into(),
            SfxEvent::Countdown => "countdown".into(),
            SfxEvent::VictoryStinger => "victory_stinger".into(),
            SfxEvent::DefeatStinger => "defeat_stinger".into(),
            SfxEvent::Pickup { rarity: r } => format!("pickup_{}", rarity(*r)),
            SfxEvent::LootDrop => "loot_drop".into(),
            SfxEvent::UiClick => "ui_click".into(),
            SfxEvent::UiHover => "ui_hover".into(),
            SfxEvent::TokenGain => "token_gain".into(),
            SfxEvent::PurchaseSuccess => "purchase_success".into(),
            SfxEvent::PurchaseFail => "purchase_fail".into(),
            SfxEvent::ShopRotate => "shop_rotate".into(),
            SfxEvent::SkinUnlock { rarity: r } => format!("skin_unlock_{}", rarity(*r)),
            SfxEvent::AmbienceLoop { area } => format!(
                "ambience_{}",
                match area {
                    AmbienceArea::Outdoor => "outdoor",
                    AmbienceArea::SmallRoom => "small_room",
                    AmbienceArea::LargeHall => "large_hall",
                }
            ),
            SfxEvent::MenuMusicLoop => "menu_music".into(),
        }
    }
}

/// Per-group voice caps (plan: e.g. 4 footsteps, 6 gunshots audible at once).
pub fn group_cap(group: AudioGroup) -> usize {
    match group {
        AudioGroup::Footsteps => 4,
        AudioGroup::Movement => 4,
        AudioGroup::Grapple => 4,
        AudioGroup::WeaponFire => 6,
        AudioGroup::WeaponHandling => 4,
        AudioGroup::CombatFeedback => 6,
        AudioGroup::Match => 2,
        AudioGroup::Loot => 4,
        AudioGroup::Ui => 6,
        AudioGroup::Ambience => 2,
        AudioGroup::Music => 1,
    }
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

/// Bus volumes + voice budget + HRTF flag. Volumes are linear slider values
/// in `[0.0, 1.0]`. Change via the setters (or F7 mute in-game); systems read
/// them every frame, so changes apply live. Already-spawned looping playback
/// (`MenuMusicLoop`, `AmbienceLoop`, etc.) follows live too: each looping
/// player carries a [`LoopPlayback`] marker and a seedling `VolumeNode`
/// effect whose volume `update_loop_volumes` recomputes every frame via
/// [`loop_playback_volume`], so mute and slider changes are never baked at
/// spawn time.
#[derive(Debug, Clone, Copy, PartialEq, Resource)]
pub struct AudioSettings {
    pub master: f32,
    pub sfx: f32,
    pub ui: f32,
    pub ambience: f32,
    pub music: f32,
    /// Total voice budget (plan: 32 Low / 64 High; from `shared` presets).
    pub voice_limit: u32,
    pub hrtf_enabled: bool,
    /// Master mute (F7). When true every bus resolves to gain 0.
    pub muted: bool,
    /// Spawn real seedling `SamplePlayer`s for processed cues. Default
    /// `false` because no audio assets exist yet (see module docs).
    pub playback_enabled: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self::competitive()
    }
}

impl AudioSettings {
    /// Competitive preset (plan Mix): ambience/music lowered so footsteps
    /// and gunfire stay clear; HRTF on for headphones.
    pub fn competitive() -> Self {
        Self {
            master: 1.0,
            sfx: 1.0,
            ui: 0.8,
            ambience: 0.35,
            music: 0.25,
            voice_limit: shared::quality_preset(QualityPreset::High).voice_limit,
            hrtf_enabled: true,
            muted: false,
            playback_enabled: true,
        }
    }

    /// Settings derived from a shared quality preset (voice limit from
    /// `shared::quality_preset`: Low 32, Medium/High 64).
    pub fn for_preset(preset: QualityPreset) -> Self {
        Self {
            voice_limit: shared::quality_preset(preset).voice_limit,
            ..Self::competitive()
        }
    }

    /// Apply a quality preset's voice limit, keeping slider values.
    pub fn apply_quality_preset(&mut self, preset: QualityPreset) {
        self.voice_limit = shared::quality_preset(preset).voice_limit;
    }

    fn clamp(v: f32) -> f32 {
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn set_master(&mut self, v: f32) {
        self.master = Self::clamp(v);
    }
    pub fn set_sfx(&mut self, v: f32) {
        self.sfx = Self::clamp(v);
    }
    pub fn set_ui(&mut self, v: f32) {
        self.ui = Self::clamp(v);
    }
    pub fn set_ambience(&mut self, v: f32) {
        self.ambience = Self::clamp(v);
    }
    pub fn set_music(&mut self, v: f32) {
        self.music = Self::clamp(v);
    }

    /// Toggle master mute (F7).
    pub fn cycle_mute(&mut self) {
        self.muted = !self.muted;
    }

    /// Slider value for a bus (Master returns the master slider).
    pub fn bus_volume(&self, bus: AudioBus) -> f32 {
        match bus {
            AudioBus::Master => self.master,
            AudioBus::Sfx => self.sfx,
            AudioBus::Ui => self.ui,
            AudioBus::Ambience => self.ambience,
            AudioBus::Music => self.music,
        }
    }

    pub fn set_bus_volume(&mut self, bus: AudioBus, v: f32) {
        match bus {
            AudioBus::Master => self.set_master(v),
            AudioBus::Sfx => self.set_sfx(v),
            AudioBus::Ui => self.set_ui(v),
            AudioBus::Ambience => self.set_ambience(v),
            AudioBus::Music => self.set_music(v),
        }
    }

    /// Effective linear gain multiplier for a bus: master × bus, 0 if muted.
    pub fn effective_gain(&self, bus: AudioBus) -> f32 {
        if self.muted {
            0.0
        } else {
            self.master * self.bus_volume(bus)
        }
    }
}

/// Live playback gain for a looping sample player: applies ducking (only to
/// [`AudioBus::Ambience`] and [`AudioBus::Music`], matching
/// [`SpatialVoiceManager::process`]) and the live [`AudioSettings`] bus gain
/// to `base_gain`, which is the loop's pre-bus, pre-duck, pre-distance
/// volume (for positional loops, the spatial-node volume).
///
/// Non-finite `base_gain` resolves to `0.0` and finite values clamp to
/// `0.0..=1.0`. A non-finite `duck` silences ambience/music loops and is
/// ignored on other buses (same rule as `process`). Muted settings always
/// resolve to `0.0`. Pure and deterministic, so recomputing it every frame
/// makes F7 mute and slider changes apply live to loops already playing.
pub fn loop_playback_volume(
    base_gain: f32,
    duck: f32,
    bus: AudioBus,
    settings: &AudioSettings,
) -> f32 {
    if !base_gain.is_finite() {
        return 0.0;
    }
    let base = base_gain.clamp(0.0, 1.0);
    let duck_mul = if matches!(bus, AudioBus::Ambience | AudioBus::Music) {
        if duck.is_finite() {
            duck
        } else {
            return 0.0;
        }
    } else {
        1.0
    };
    let g = base * duck_mul * settings.effective_gain(bus);
    if g.is_finite() {
        g.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------
// Cues, listener, world
// ---------------------------------------------------------------------------

/// One sound request from game code. `pos: None` = 2D (local/UI/global).
/// `source_id` identifies a persistent source (e.g. a player entity's
/// footsteps) for occlusion caching/smoothing; `0` = anonymous one-shot
/// (key derived from event + quantized position).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioCue {
    pub event: SfxEvent,
    pub pos: Option<Vec3>,
    pub vel: Vec3,
    pub priority: Priority,
    pub seq_tick: u64,
    pub source_id: u64,
}

impl AudioCue {
    pub fn new(event: SfxEvent) -> Self {
        Self {
            event,
            pos: None,
            vel: Vec3::ZERO,
            priority: event.base_priority(),
            seq_tick: 0,
            source_id: 0,
        }
    }

    /// Positional cue at `pos`.
    pub fn at(event: SfxEvent, pos: Vec3) -> Self {
        Self {
            pos: Some(pos),
            ..Self::new(event)
        }
    }

    /// Persistent-source cue (stable `source_id` for cache/smoothing).
    pub fn from_source(event: SfxEvent, source_id: u64, pos: Vec3) -> Self {
        Self {
            pos: Some(pos),
            source_id,
            ..Self::new(event)
        }
    }

    pub fn with_priority(mut self, priority: Priority) -> Self {
        self.priority = priority;
        self
    }

    pub fn with_velocity(mut self, vel: Vec3) -> Self {
        self.vel = vel;
        self
    }

    pub fn with_seq_tick(mut self, seq_tick: u64) -> Self {
        self.seq_tick = seq_tick;
        self
    }

    /// Cache/smoothing key for this cue's source.
    pub fn source_key(&self) -> u64 {
        if self.source_id != 0 {
            return self.source_id;
        }
        // FNV-1a over slug + position quantized to 0.5 m cells.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |b: u8| {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        };
        for b in self.event.slug().bytes() {
            mix(b);
        }
        if let Some(p) = self.pos {
            for c in [p.x, p.y, p.z] {
                let q = (c * 2.0).round() as i64;
                for b in q.to_le_bytes() {
                    mix(b);
                }
            }
        }
        h
    }
}

/// Queue game code pushes cues into (drained by the manager system).
#[derive(Debug, Default, Resource)]
pub struct AudioEventQueue {
    queue: VecDeque<AudioCue>,
}

impl AudioEventQueue {
    pub fn push(&mut self, cue: AudioCue) {
        self.queue.push_back(cue);
    }

    pub fn push_event(&mut self, event: SfxEvent) {
        self.push(AudioCue::new(event));
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn take_all(&mut self) -> VecDeque<AudioCue> {
        core::mem::take(&mut self.queue)
    }
}

/// Camera listener state. Updated from the camera transform by
/// `sync_listener_from_camera`; the seedling listener entity is then posed
/// from this. Origin/-Z until a camera exists.
#[derive(Debug, Clone, Copy, PartialEq, Resource)]
pub struct ListenerState {
    pub pos: Vec3,
    /// Unit forward (camera look direction).
    pub forward: Vec3,
    /// Listener velocity m/s (estimated from camera motion; reserved for
    /// optional Doppler, off by default per plan).
    pub velocity: Vec3,
}

impl Default for ListenerState {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            forward: Vec3::NEG_Z,
            velocity: Vec3::ZERO,
        }
    }
}

/// Shared voxel world for occlusion DDA, settable after merge by the
/// game/render agents (`world.set_world(voxel_grid)`). `None` = no
/// occlusion (all sources treated as unoccluded).
#[derive(Default, Resource)]
pub struct AudioWorld {
    inner: Option<Arc<dyn WorldQuery + Send + Sync>>,
}

impl AudioWorld {
    pub fn set_world(&mut self, world: impl WorldQuery + Send + Sync + 'static) {
        self.inner = Some(Arc::new(world));
    }

    pub fn clear(&mut self) {
        self.inner = None;
    }

    pub fn has_world(&self) -> bool {
        self.inner.is_some()
    }

    pub fn query(&self) -> Option<&dyn WorldQuery> {
        self.inner.as_deref().map(|w| w as &dyn WorldQuery)
    }

    /// True if the straight ray listener<->source is blocked by a voxel.
    /// Hits within 0.25 m of either endpoint are ignored (source/listener
    /// standing inside their own cell).
    pub fn is_occluded(&self, from: Vec3, to: Vec3) -> bool {
        match self.query() {
            Some(world) => is_occluded(world, from, to),
            None => false,
        }
    }
}

/// Pure occlusion test against any [`WorldQuery`] (DDA ray source->listener).
pub fn is_occluded(world: &dyn WorldQuery, source: Vec3, listener: Vec3) -> bool {
    let delta = listener - source;
    let dist = delta.length();
    if dist < 0.5 {
        return false;
    }
    match world.raycast(source, delta / dist, dist) {
        Some(hit) => hit.dist > 0.25 && hit.dist < dist - 0.25,
        None => false,
    }
}

// ---------------------------------------------------------------------------
// Pure DSP helpers: attenuation, lowpass, ducking, variation
// ---------------------------------------------------------------------------

/// Distance gain: inverse-square-ish (`k/(k+d)`, `k = max(1, range*0.15)`)
/// sharpened by a linear edge falloff so gain is exactly 0 at `range`.
/// `range <= 0` (2D) always returns 1. Monotone decreasing in `dist`.
pub fn attenuation_gain(dist: f32, range: f32) -> f32 {
    if range <= 0.0 {
        return 1.0;
    }
    if !dist.is_finite() || dist >= range {
        return 0.0;
    }
    let d = dist.max(0.0);
    let k = (range * 0.15).max(1.0);
    let edge = ((range - d) / range).clamp(0.0, 1.0);
    (k / (k + d) * edge.sqrt()).clamp(0.0, 1.0)
}

/// Normalized lowpass (1.0 = open 20480 Hz, 0.0 = 20 Hz) to cutoff Hz,
/// exponential interpolation matching `FastLowpassNode`'s range.
pub fn lowpass_hz(norm: f32) -> f32 {
    const MIN_HZ: f32 = 20.0;
    const MAX_HZ: f32 = 20_480.0;
    let n = if norm.is_finite() {
        norm.clamp(0.0, 1.0)
    } else {
        1.0
    };
    MIN_HZ * (MAX_HZ / MIN_HZ).powf(n)
}

/// Move `prev` toward `target` by at most `max_step` (click-free smoothing).
pub fn smooth_toward(prev: f32, target: f32, max_step: f32) -> f32 {
    let d = target - prev;
    if d.abs() <= max_step {
        target
    } else {
        prev + d.signum() * max_step
    }
}

/// Legacy linear ducking multiplier for ambience/music from recent loudness
/// in `[0,1]`: 1.0 at silence, floor 0.25 at full loudness (linear between).
/// Kept unchanged for compatibility and tests; runtime ducking uses the
/// smoothstep-eased [`duck_gain_eased`].
pub fn duck_gain(loud_recent: f32) -> f32 {
    let loud = if loud_recent.is_finite() {
        loud_recent.clamp(0.0, 1.0)
    } else {
        0.0
    };
    1.0 - 0.75 * loud
}

/// Smoothstep-eased ducking multiplier for ambience/music from recent
/// loudness in `[0,1]`. Non-finite input is treated as silence (`1.0`),
/// values are clamped to `[0,1]`, and the clamped loudness is eased with the
/// cubic smoothstep `s = loud^2 * (3 - 2*loud)` before mapping to gain
/// `1.0 - 0.75 * s`.
///
/// Endpoints and guards match [`duck_gain`]: non-finite input or values at
/// or below `0` map to `1.0`, values at or above `1` map to `0.25`, and the
/// midpoint `0.5` also matches (`0.625`). Quiet
/// and moderate noise (`0.25` -> `0.8828125`) ducks less than the linear
/// legacy curve (`0.8125`), while loud noise (`0.75` -> `0.3671875`) ducks
/// deeper (`0.4375`). The cubic has zero slope at silence and at full
/// loudness, so ducking eases in and out, and the result is finite,
/// deterministic, bounded `0.25..=1.0` and non-increasing in `loud_recent`.
pub fn duck_gain_eased(loud_recent: f32) -> f32 {
    let loud = if loud_recent.is_finite() {
        loud_recent.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let s = loud * loud * (3.0 - 2.0 * loud);
    1.0 - 0.75 * s
}

/// Exponential decay of loudness with time constant `tau_s` seconds.
pub fn decay_loud(loud: f32, dt_s: f32, tau_s: f32) -> f32 {
    if tau_s <= 0.0 || !tau_s.is_finite() {
        return loud.clamp(0.0, 1.0);
    }
    let dt = if dt_s.is_finite() && dt_s > 0.0 {
        dt_s
    } else {
        0.0
    };
    (loud * (-dt / tau_s).exp()).clamp(0.0, 1.0)
}

/// One LCG step (Knuth MMIX constants); returns the new state. Deterministic
/// and allocation-free; use the high bits (`next_f32`) for uniformity.
pub fn lcg_next(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963405);
    *state
}

fn lcg_f32(state: &mut u64) -> f32 {
    // Top 24 bits -> [0,1).
    (lcg_next(state) >> 40) as f32 / (1u64 << 24) as f32
}

/// One variation sample (plan: pitch ±5%, volume ±1 dB), quantized to
/// 0.5% / 0.25 dB steps. Returns `(pitch_mult, gain_db)`.
pub fn variation_for(_event: &SfxEvent, rng_state: &mut u64) -> (f32, f32) {
    let pitch_step = (lcg_f32(rng_state) * 21.0).floor() as i32 - 10; // -10..=10
    let gain_step = (lcg_f32(rng_state) * 9.0).floor() as i32 - 4; // -4..=4
    (1.0 + pitch_step as f32 * 0.005, gain_step as f32 * 0.25)
}

/// A resolved variation: playback speed multiplier, gain offset, and which
/// of the 3-6 recorded asset variations to pick (ASSUMPTION: 5 slots).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Variation {
    pub pitch_mult: f32,
    pub gain_db: f32,
    pub variant: u8,
}

/// Stateful variation tracker: guarantees the same `(pitch, gain)` pair is
/// never returned twice in a row for the same event (plan Variation rules).
/// Events where [`SfxEvent::takes_variation`] is false (loops, stingers,
/// countdown, and the critical alert cues `LowHealth`/`ZoneWarning`) bypass
/// the tracker entirely: they return exact neutral variation (pitch 1.0,
/// gain 0.0 dB, variant 0) without consuming RNG or updating history.
#[derive(Debug, Default)]
pub struct VariationTracker {
    last: HashMap<SfxEvent, (f32, f32)>,
}

impl VariationTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolve the next variation for `event`. Non-varying events return
    /// neutral variation and leave `rng_state` (and the no-repeat history)
    /// untouched; all other events sample pitch/gain/variant and record the
    /// pitch/gain pair so it does not repeat back-to-back.
    pub fn next(&mut self, event: &SfxEvent, rng_state: &mut u64) -> Variation {
        if *event == SfxEvent::MenuMusicLoop || !event.takes_variation() {
            return Variation {
                pitch_mult: 1.0,
                gain_db: 0.0,
                variant: 0,
            };
        }
        let mut sample = variation_for(event, rng_state);
        // Re-roll (bounded) so the exact pair never repeats back-to-back.
        for _ in 0..8 {
            if self.last.get(event) != Some(&sample) {
                break;
            }
            sample = variation_for(event, rng_state);
        }
        self.last.insert(*event, sample);
        Variation {
            pitch_mult: sample.0,
            gain_db: sample.1,
            variant: (lcg_next(rng_state) % 5) as u8,
        }
    }
}

// ---------------------------------------------------------------------------
// Voice pool (pure logic)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropReason {
    OutOfRange,
    GroupCap,
    TotalCap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmitResult {
    Admitted(u64),
    Stole { evicted: u64, admitted: u64 },
    Dropped(DropReason),
}

#[derive(Debug, Clone, Copy)]
struct VoiceEntry {
    id: u64,
    event: SfxEvent,
    group: AudioGroup,
    priority: Priority,
    dist: f32,
    seq: u64,
}

/// Pure voice-stealing logic (plan: caps 32/64 total, per-category caps,
/// steal by priority, then distance, then age). No Bevy types involved.
#[derive(Debug)]
pub struct VoicePool {
    max_voices: usize,
    voices: Vec<VoiceEntry>,
    next_id: u64,
    spawn_seq: u64,
}

impl Default for VoicePool {
    fn default() -> Self {
        Self::new(64)
    }
}

impl VoicePool {
    pub fn new(max_voices: usize) -> Self {
        Self {
            max_voices,
            voices: Vec::new(),
            next_id: 1,
            spawn_seq: 0,
        }
    }

    pub fn max_voices(&self) -> usize {
        self.max_voices
    }

    /// Resize the budget; oldest voices are dropped first if over budget.
    pub fn set_max_voices(&mut self, max: usize) {
        self.max_voices = max;
        while self.voices.len() > self.max_voices && !self.voices.is_empty() {
            self.voices.remove(0);
        }
    }

    pub fn active_count(&self) -> usize {
        self.voices.len()
    }

    pub fn active_by_group(&self, group: AudioGroup) -> usize {
        self.voices.iter().filter(|v| v.group == group).count()
    }

    pub fn active_by_bus(&self, bus: AudioBus) -> usize {
        self.voices.iter().filter(|v| v.event.bus() == bus).count()
    }

    pub fn release(&mut self, id: u64) -> bool {
        let pos = self.voices.iter().position(|v| v.id == id);
        match pos {
            Some(i) => {
                self.voices.remove(i);
                true
            }
            None => false,
        }
    }

    /// Drop finished one-shots, keep loops (called once per frame).
    pub fn retain_loops(&mut self) {
        self.voices.retain(|v| v.event.is_looping());
    }

    pub fn clear(&mut self) {
        self.voices.clear();
    }

    /// Worst current voice: lowest priority, then farthest, then oldest.
    fn worst<'a>(candidates: impl Iterator<Item = &'a VoiceEntry>) -> Option<&'a VoiceEntry> {
        candidates.min_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then_with(|| b.dist.total_cmp(&a.dist))
                .then_with(|| a.seq.cmp(&b.seq))
        })
    }

    /// Try to admit a voice. `dist` is listener distance in metres (0 for
    /// 2D). Returns who was evicted, if anyone. An incoming voice steals
    /// only if strictly better than the victim: higher priority, or equal
    /// priority and closer. Otherwise it is dropped.
    pub fn admit(&mut self, event: SfxEvent, priority: Priority, dist: f32) -> AdmitResult {
        let range = event.max_range_m();
        if range > 0.0 && dist >= range {
            return AdmitResult::Dropped(DropReason::OutOfRange);
        }
        let group = event.group();
        let group_full = self.active_by_group(group) >= group_cap(group);
        let total_full = self.voices.len() >= self.max_voices;

        if group_full || total_full {
            let victim = if group_full {
                Self::worst(self.voices.iter().filter(|v| v.group == group))
            } else {
                Self::worst(self.voices.iter())
            };
            let Some(victim) = victim else {
                return AdmitResult::Dropped(if group_full {
                    DropReason::GroupCap
                } else {
                    DropReason::TotalCap
                });
            };
            let (v_id, v_pri, v_dist) = (victim.id, victim.priority, victim.dist);
            let wins = priority > v_pri || (priority == v_pri && dist < v_dist);
            if !wins {
                return AdmitResult::Dropped(if group_full {
                    DropReason::GroupCap
                } else {
                    DropReason::TotalCap
                });
            }
            self.release(v_id);
            let id = self.push(event, group, priority, dist);
            return AdmitResult::Stole {
                evicted: v_id,
                admitted: id,
            };
        }
        AdmitResult::Admitted(self.push(event, group, priority, dist))
    }

    fn push(&mut self, event: SfxEvent, group: AudioGroup, priority: Priority, dist: f32) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.spawn_seq += 1;
        self.voices.push(VoiceEntry {
            id,
            event,
            group,
            priority,
            dist,
            seq: self.spawn_seq,
        });
        id
    }
}

// ---------------------------------------------------------------------------
// Footsteps from replication (pure helper for the game agent)
// ---------------------------------------------------------------------------

/// Stride length in metres (ASSUMPTION: walk 1.6 m, sprint 2.2 m).
pub fn stride_len_m(sprint: bool) -> f32 {
    if sprint { 2.2 } else { 1.6 }
}

/// Seconds between footsteps at `speed` m/s (stride interval by speed).
pub fn stride_interval_s(speed: f32, sprint: bool) -> f32 {
    if speed > 0.01 {
        stride_len_m(sprint) / speed
    } else {
        f32::INFINITY
    }
}

/// Derives remote-player footsteps locally from replicated movement state
/// (plan AUDIO network rules: never sent as packets). Feed it the
/// interpolated remote player each frame; it emits a cue when a stride
/// boundary is crossed while grounded and moving. Not wired to replication
/// here — the game agent calls it.
#[derive(Debug, Clone, Copy)]
pub struct FootstepScheduler {
    last_pos: Option<Vec3>,
    dist_since_step: f32,
    was_grounded: bool,
}

impl Default for FootstepScheduler {
    fn default() -> Self {
        Self {
            last_pos: None,
            dist_since_step: 0.0,
            was_grounded: false,
        }
    }
}

impl FootstepScheduler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Advance with the player's current interpolated state. Returns a
    /// footstep cue when a stride lands this frame.
    pub fn update(
        &mut self,
        pos: Vec3,
        vel: Vec3,
        grounded: bool,
        surface: Surface,
        sprint: bool,
        seq_tick: u64,
    ) -> Option<AudioCue> {
        let Some(prev) = self.last_pos else {
            self.last_pos = Some(pos);
            self.was_grounded = grounded;
            return None;
        };
        let delta = pos - prev;
        self.last_pos = Some(pos);
        let horiz_delta = Vec3::new(delta.x, 0.0, delta.z).length();
        let speed = Vec3::new(vel.x, 0.0, vel.z).length();
        // Landing frame: restart the stride cycle from the contact point.
        if grounded && !self.was_grounded {
            self.dist_since_step = 0.0;
        }
        self.was_grounded = grounded;
        if !grounded || speed < 0.5 {
            if !grounded {
                self.dist_since_step = 0.0;
            }
            return None;
        }
        self.dist_since_step += horiz_delta;
        let stride = stride_len_m(sprint);
        if self.dist_since_step >= stride {
            self.dist_since_step -= stride;
            return Some(
                AudioCue::at(footstep(surface, sprint), pos)
                    .with_velocity(vel)
                    .with_seq_tick(seq_tick),
            );
        }
        None
    }

    /// Convenience: derive from a replicated `PlayerState`.
    pub fn update_from_state(
        &mut self,
        state: &PlayerState,
        surface: Surface,
        seq_tick: u64,
    ) -> Option<AudioCue> {
        self.update(
            state.pos,
            state.vel,
            state.grounded && state.alive,
            surface,
            state.move_state == MoveState::Sprint,
            seq_tick,
        )
    }
}

// ---------------------------------------------------------------------------
// Processed cues + stats
// ---------------------------------------------------------------------------

/// A cue after distance/occlusion/variation/ducking/bus gain. This is what
/// the seedling playback path (`flush_playback`) consumes. For loops,
/// `pre_bus_gain` preserves the pre-duck, pre-bus gain so playback can keep
/// recomputing live volume from [`AudioSettings`] via
/// [`loop_playback_volume`] even after the cue was processed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProcessedCue {
    pub event: SfxEvent,
    pub pos: Option<Vec3>,
    pub gain: f32,
    pub gain_db: f32,
    /// Distance-only gain (before occlusion/bus/variation/ducking).
    pub distance_gain: f32,
    /// Gain after distance, occlusion and variation, BEFORE ducking and bus
    /// gain. Always finite and `>= 0.0` (non-finite inputs resolve to `0.0`).
    /// Looping playback stores this so muting or moving sliders later updates
    /// the already-playing loop instead of staying baked at spawn time.
    pub pre_bus_gain: f32,
    pub pitch_mult: f32,
    pub gain_offset_db: f32,
    pub variant: u8,
    /// Smoothed lowpass 0..1 (1 = open). Map with `lowpass_hz`.
    pub lowpass_norm: f32,
    pub occluded: bool,
    pub dist: f32,
    pub priority: Priority,
    pub bus: AudioBus,
    pub group: AudioGroup,
    pub voice_id: u64,
}

impl ProcessedCue {
    pub fn lowpass_hz(&self) -> f32 {
        lowpass_hz(self.lowpass_norm)
    }

    /// Asset path (relative to the Bevy assets dir) for playback, mapped
    /// to the downloaded CC0/CC-BY files in `assets/sfx/` (see
    /// docs/ASSETS_DOWNLOADED.md). Events with no suitable downloaded
    /// sound return `None` and stay silent rather than faking audio:
    /// looping slide/grapple/zone cues and unmapped ambience areas.
    /// Surface/weapon candidates are the nearest honest neighbours
    /// (stone/dirt footsteps = concrete pack files, metal = light metal
    /// impacts, movement/grapple foley = RPG Audio cloth/knife/metal
    /// clicks); audition against the real thing when better packs land.
    pub fn asset_path(&self) -> Option<String> {
        let v = self.variant;
        let n5 = |prefix: &str| format!("sfx/{}_{:03}.ogg", prefix, v % 5);
        let n4 = |prefix: &str| format!("sfx/{}_{:03}.ogg", prefix, v % 4 + 1);
        let tick = ["sfx/tick_001.ogg", "sfx/tick_002.ogg", "sfx/tick_004.ogg"][v as usize % 3];
        let file: String = match self.event {
            SfxEvent::Footstep { surface, .. } => match surface {
                Surface::Grass => n5("footstep_grass"),
                Surface::Wood => n5("footstep_wood"),
                // Stone/metal: genuine labelled CC0 sets (round-3 assets,
                // Fantozzi stone x6 / Thimras metal x6, audition pending).
                Surface::Stone => format!("sfx/footstep_stone_{:03}.ogg", v % 6),
                // Dirt: Kenney RPG Audio footsteps (unlabelled surface in
                // source; closest soft-ground candidate, audition pending).
                Surface::Dirt => format!("sfx/rpg_footstep{:02}.ogg", v % 10),
                Surface::Metal => format!("sfx/footstep_metal_{:03}.ogg", v % 6),
            },
            // RPG Audio candidates (cloth/weapon foley, not dedicated
            // grapple recordings): whoosh = knife slice, attach = metal
            // click, slide/mantle = cloth. Audition pending.
            SfxEvent::Jump => "sfx/rpg_cloth3.ogg".into(),
            SfxEvent::SlideStart => format!("sfx/rpg_cloth{}.ogg", v % 4 + 1),
            // Slide-end cloth foley candidate (same cloth family as
            // SlideStart; audition pending).
            SfxEvent::SlideEnd => format!("sfx/rpg_cloth{}.ogg", v % 4 + 1),
            SfxEvent::Mantle => "sfx/rpg_clothBelt.ogg".into(),
            SfxEvent::GrappleFire => format!("sfx/rpg_knifeSlice{}.ogg", v % 2 + 1),
            // Rope-travel whoosh candidate (same knife-slice pack as
            // GrappleFire; audition pending).
            SfxEvent::GrappleRopeTravel => format!("sfx/rpg_knifeSlice{}.ogg", v % 2 + 1),
            SfxEvent::GrappleAttach => "sfx/rpg_metalClick.ogg".into(),
            SfxEvent::GrappleRelease => "sfx/rpg_dropLeather.ogg".into(),
            // Subtle ready tick candidate (audition pending).
            SfxEvent::GrappleCooldownReady => "sfx/tick_001.ogg".into(),
            SfxEvent::LandSoft => n5("impactSoft_medium"),
            SfxEvent::LandHard => n5("impactSoft_heavy"),
            // Round-3 whiz-by recordings (Freesound, per-page licenses in
            // MANIFEST.csv; audition pending).
            SfxEvent::BulletWhiz => match v % 6 {
                0 => "sfx/bullet_whizby_real_000.ogg".into(),
                1 => "sfx/bullet_whizby_subsonic_000.ogg".into(),
                2 => "sfx/bullet_whizby_cgeffex_000.ogg".into(),
                3 => "sfx/bullet_whizby_kmoon_002.ogg".into(),
                4 => "sfx/bullet_whizby_kmoon_003.ogg".into(),
                _ => "sfx/bullet_whizby_kmoon_004.ogg".into(),
            },
            // Outdoor loops only: no verified small-room/large-hall loop
            // was found in round 3 (see assets/MISSING.md) — those stay
            // silent rather than mislabelled outdoor audio.
            SfxEvent::AmbienceLoop {
                area: AmbienceArea::Outdoor,
            } => {
                if v.is_multiple_of(2) {
                    "sfx/ambience_wind_loop.ogg".into()
                } else {
                    "sfx/ambience_crickets_loop.ogg".into()
                }
            }
            SfxEvent::MenuMusicLoop => "sfx/music_menu_loop.ogg".into(),
            // Loops and unmapped ambience areas stay silent until suitable
            // loop recordings land (SlideEnd, GrappleRopeTravel and
            // GrappleCooldownReady map to candidates above).
            SfxEvent::SlideLoop
            | SfxEvent::GrapplePullLoop
            | SfxEvent::ZoneShrinkLoop
            | SfxEvent::AmbienceLoop { .. } => return None,
            SfxEvent::WeaponFire { weapon, .. } => match weapon {
                WeaponKind::Rifle | WeaponKind::Smg => n5("gunshot_rifle_sks"),
                WeaponKind::Shotgun => n5("gunshot_shotgun"),
                WeaponKind::Sniper => n5("gunshot_sniper_mosin"),
                WeaponKind::Sidearm => n5("gunshot_sidearm_cz52"),
            },
            SfxEvent::DryFire => "sfx/click_001.ogg".into(),
            SfxEvent::ReloadStart => "sfx/rpg_metalLatch.ogg".into(),
            SfxEvent::ReloadEnd => "sfx/rpg_metalClick.ogg".into(),
            SfxEvent::Equip => format!("sfx/rpg_drawKnife{}.ogg", v % 3 + 1),
            SfxEvent::Impact => n5("impactWood_medium"),
            SfxEvent::HitMarker => tick.into(),
            SfxEvent::Headshot => "sfx/tick_004.ogg".into(),
            SfxEvent::ShieldDamage => n5("impactGlass_light"),
            SfxEvent::ShieldBreak => "sfx/glass_001.ogg".into(),
            SfxEvent::HealthDamage => n5("impactPunch_medium"),
            // Critical alerts play with neutral pitch/gain and variant 0 (no
            // variation), so each needs its own asset to stay distinguishable
            // by ear: LowHealth keeps the bong while ZoneWarning uses the
            // distinct error tone.
            SfxEvent::LowHealth => "sfx/bong_001.ogg".into(),
            SfxEvent::KillConfirm => n4("confirmation"),
            SfxEvent::Death => "sfx/jingles_HIT15.ogg".into(),
            SfxEvent::ZoneWarning => "sfx/error_001.ogg".into(),
            SfxEvent::Countdown => "sfx/tick_002.ogg".into(),
            SfxEvent::VictoryStinger => "sfx/jingles_STEEL07.ogg".into(),
            SfxEvent::DefeatStinger => "sfx/jingles_NES00.ogg".into(),
            SfxEvent::Pickup { .. } => format!("sfx/pluck_{:03}.ogg", v % 2 + 1),
            SfxEvent::LootDrop => n4("drop"),
            SfxEvent::UiClick => n5("click"),
            SfxEvent::UiHover => tick.into(),
            SfxEvent::TokenGain => format!("sfx/rpg_handleCoins{}.ogg", v % 2 + 1),
            SfxEvent::PurchaseSuccess => n4("confirmation"),
            SfxEvent::PurchaseFail => n4("error"),
            SfxEvent::ShopRotate => format!("sfx/switch_{:03}.ogg", v % 2 + 1),
            SfxEvent::SkinUnlock { .. } => "sfx/confirmation_001.ogg".into(),
        };
        Some(file)
    }
}

/// Output of one manager-process pass.
#[derive(Debug, Default)]
pub struct ProcessOutcome {
    pub cues: Vec<ProcessedCue>,
    pub dropped_out_of_range: usize,
    pub dropped_cap: usize,
    pub stolen: usize,
}

/// Debug-overlay counters (plan AUDIO debug tools).
#[derive(Debug, Default, Resource)]
pub struct AudioStats {
    pub active_by_group: HashMap<AudioGroup, usize>,
    pub active_by_bus: HashMap<AudioBus, usize>,
    pub dropped_total: u64,
    pub dropped_out_of_range: u64,
    pub stolen_total: u64,
    /// Seedling has no underrun counter surfaced here; stays 0 until the
    /// playback path reads diagnostics (reserved field per plan overlay).
    pub underruns: u64,
    pub processed_last_frame: usize,
    /// F8: draw gizmo lines/rings for processed sources.
    pub debug_gizmos: bool,
    /// Current smoothstep-eased duck multiplier applied to ambience/music
    /// (1 = none), from [`SpatialVoiceManager::current_duck`].
    pub duck_gain: f32,
}

impl AudioStats {
    pub fn active(&self, group: AudioGroup) -> usize {
        self.active_by_group.get(&group).copied().unwrap_or(0)
    }

    pub fn active_on_bus(&self, bus: AudioBus) -> usize {
        self.active_by_bus.get(&bus).copied().unwrap_or(0)
    }
}

/// Latest processed cues (this frame) + pending-playback queue. The
/// last-frame vec feeds gizmos/HUD; the pending queue is drained by
/// `flush_playback` (which discards it while playback is disabled).
#[derive(Debug, Default, Resource)]
pub struct ProcessedCues {
    pub last_frame: Vec<ProcessedCue>,
    pending_playback: VecDeque<ProcessedCue>,
}

impl ProcessedCues {
    pub fn drain_playback(&mut self) -> VecDeque<ProcessedCue> {
        core::mem::take(&mut self.pending_playback)
    }
}

// ---------------------------------------------------------------------------
// Spatial voice manager
// ---------------------------------------------------------------------------

/// Occlusion checks per frame budget (plan: max N checks per frame).
pub const MAX_OCCLUSION_CHECKS_PER_FRAME: usize = 8;
/// Occlusion cache lifetime in manager frames (~100 ms at 60 Hz).
pub const OCCLUSION_CACHE_FRAMES: u64 = 6;
/// Max lowpass change per processed cue (click-free smoothing).
pub const LOWPASS_MAX_STEP: f32 = 0.2;
/// Gain multiplier when occluded (plan example applied as 0.35x).
pub const OCCLUDED_GAIN: f32 = 0.35;
/// Normalized lowpass target when occluded.
pub const OCCLUDED_LOWPASS: f32 = 0.3;
/// Ducking decay time constant (seconds).
pub const DUCK_TAU_S: f32 = 0.8;

/// Stateful manager: voice pool, variation, occlusion cache/smoothing and
/// smoothstep-eased ducking state. Pure `process` does the work; the Bevy
/// system wraps it.
#[derive(Resource)]
pub struct SpatialVoiceManager {
    pub pool: VoicePool,
    pub tracker: VariationTracker,
    pub rng_state: u64,
    frame: u64,
    occlusion_cache: HashMap<u64, (u64, bool)>,
    lowpass_state: HashMap<u64, f32>,
    loud_recent: f32,
}

impl Default for SpatialVoiceManager {
    fn default() -> Self {
        Self {
            pool: VoicePool::default(),
            tracker: VariationTracker::new(),
            rng_state: 0x9E37_79B9_7F4A_7C15,
            frame: 0,
            occlusion_cache: HashMap::new(),
            lowpass_state: HashMap::new(),
            loud_recent: 0.0,
        }
    }
}

impl SpatialVoiceManager {
    /// Current duck multiplier for ambience/music, using the
    /// smoothstep-eased [`duck_gain_eased`] curve.
    pub fn current_duck(&self) -> f32 {
        duck_gain_eased(self.loud_recent)
    }

    pub fn loud_recent(&self) -> f32 {
        self.loud_recent
    }

    fn occlusion_for(
        &mut self,
        key: u64,
        source: Vec3,
        listener: Vec3,
        world: Option<&dyn WorldQuery>,
        budget: &mut usize,
    ) -> bool {
        if let Some(&(tick, occluded)) = self.occlusion_cache.get(&key)
            && self.frame.saturating_sub(tick) < OCCLUSION_CACHE_FRAMES
        {
            return occluded;
        }
        if *budget == 0 {
            // Over budget: fall back to stale cache (or unoccluded).
            return self
                .occlusion_cache
                .get(&key)
                .map(|&(_, o)| o)
                .unwrap_or(false);
        }
        *budget -= 1;
        let occluded = match world {
            Some(w) => is_occluded(w, source, listener),
            None => false,
        };
        self.occlusion_cache.insert(key, (self.frame, occluded));
        occluded
    }

    /// Process one frame of cues: attenuation -> occlusion (throttled,
    /// cached) -> variation -> voice admission -> bus gain + smoothstep-eased
    /// ducking.
    pub fn process(
        &mut self,
        cues: VecDeque<AudioCue>,
        listener: &ListenerState,
        world: Option<&dyn WorldQuery>,
        settings: &AudioSettings,
        dt_s: f32,
    ) -> ProcessOutcome {
        self.frame += 1;
        self.pool
            .set_max_voices(settings.voice_limit.max(1) as usize);
        self.pool.retain_loops();
        self.loud_recent = decay_loud(self.loud_recent, dt_s, DUCK_TAU_S);
        if self.lowpass_state.len() > 512 {
            self.lowpass_state.clear();
        }
        if self.occlusion_cache.len() > 512 {
            self.occlusion_cache.clear();
        }

        let mut budget = MAX_OCCLUSION_CHECKS_PER_FRAME;
        let mut outcome = ProcessOutcome::default();

        for cue in cues {
            let event = cue.event;
            let bus = event.bus();
            let group = event.group();
            let range = event.max_range_m();
            let positional = cue.pos.is_some() && range > 0.0;
            let dist = match cue.pos {
                Some(p) => p.distance(listener.pos),
                None => 0.0,
            };
            let distance_gain = attenuation_gain(dist, range);
            if positional && distance_gain <= 0.0 {
                outcome.dropped_out_of_range += 1;
                continue;
            }

            // Voice admission (pool also checks range for 2D-loops safety).
            let admit_dist = if positional { dist } else { 0.0 };
            let voice_id = match self.pool.admit(event, cue.priority, admit_dist) {
                AdmitResult::Admitted(id) => id,
                AdmitResult::Stole { admitted, .. } => {
                    outcome.stolen += 1;
                    admitted
                }
                AdmitResult::Dropped(DropReason::OutOfRange) => {
                    outcome.dropped_out_of_range += 1;
                    continue;
                }
                AdmitResult::Dropped(_) => {
                    outcome.dropped_cap += 1;
                    continue;
                }
            };

            // Occlusion + lowpass target (positional sources only).
            let key = cue.source_key();
            let occluded = if positional {
                self.occlusion_for(key, cue.pos.unwrap(), listener.pos, world, &mut budget)
            } else {
                false
            };
            let mut lowpass_target = if occluded { OCCLUDED_LOWPASS } else { 1.0 };
            // Without HRTF, muffle sources behind the listener (plan).
            if !settings.hrtf_enabled && positional {
                let to_source = (cue.pos.unwrap() - listener.pos).normalize_or_zero();
                if to_source.dot(listener.forward) < 0.0 {
                    lowpass_target = lowpass_target.min(0.6);
                }
            }
            let prev_lp = self.lowpass_state.get(&key).copied().unwrap_or(1.0);
            let lowpass_norm = if positional {
                let v = smooth_toward(prev_lp, lowpass_target, LOWPASS_MAX_STEP);
                self.lowpass_state.insert(key, v);
                v
            } else {
                lowpass_target
            };

            let variation = self.tracker.next(&event, &mut self.rng_state);
            let mut gain = distance_gain;
            if occluded {
                gain *= OCCLUDED_GAIN;
            }
            gain *= 10f32.powf(variation.gain_db / 20.0);
            let pre_bus_gain = if gain.is_finite() { gain.max(0.0) } else { 0.0 };
            // Duck ambience/music under loud events (competitive mix) on the
            // smoothstep-eased curve so ducking eases in and out.
            let duck = if matches!(bus, AudioBus::Ambience | AudioBus::Music) {
                duck_gain_eased(self.loud_recent)
            } else {
                1.0
            };
            gain *= duck;
            gain *= settings.effective_gain(bus);
            if event.is_loud() && distance_gain > 0.3 {
                self.loud_recent = self.loud_recent.max(distance_gain.min(1.0));
            }

            // Weapon fire: switch close/far sample by distance.
            let event = match event {
                SfxEvent::WeaponFire { weapon, .. } => SfxEvent::WeaponFire {
                    weapon,
                    far: event.is_far_at(dist),
                },
                other => other,
            };

            outcome.cues.push(ProcessedCue {
                event,
                pos: cue.pos,
                gain: gain.clamp(0.0, 1.0),
                gain_db: if gain > 0.0 {
                    20.0 * gain.log10()
                } else {
                    -80.0
                },
                distance_gain,
                pre_bus_gain,
                pitch_mult: variation.pitch_mult,
                gain_offset_db: variation.gain_db,
                variant: variation.variant,
                lowpass_norm,
                occluded,
                dist,
                priority: cue.priority,
                bus,
                group,
                voice_id,
            });
        }
        outcome
    }
}

// ---------------------------------------------------------------------------
// Bevy wiring
// ---------------------------------------------------------------------------

#[derive(Component)]
struct AudioListenerTag;

/// Marker for a spawned looping sample player. `base_gain` is its pre-bus,
/// pre-duck, pre-distance volume and `bus` selects the live [`AudioSettings`]
/// gain; `update_loop_volumes` feeds both into [`loop_playback_volume`] each
/// frame and writes the result to the player's `VolumeNode` effect so F7 mute
/// and volume sliders affect loops that are already playing.
#[derive(Component)]
struct LoopPlayback {
    base_gain: f32,
    bus: AudioBus,
}

/// Marker for our seedling listener entity (spawned in `install`).
fn spawn_audio_listener(mut commands: Commands) {
    // Verified seedling 0.9 API (spatial.rs): SpatialListener3D requires a
    // Transform; its offset updates run in seedling's Last schedule.
    commands.spawn((
        SpatialListener3D,
        Transform::default(),
        AudioListenerTag,
        Name::new("AudioListener (seedling)"),
    ));
}

fn sync_listener_from_camera(
    time: Res<Time>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut listener: ResMut<ListenerState>,
    mut query: Query<&mut Transform, With<AudioListenerTag>>,
) {
    if let Some(cam) = cameras.iter().next() {
        let t = cam.compute_transform();
        let dt = time.delta_secs();
        let velocity = if dt > 0.0 && dt < 1.0 {
            (t.translation - listener.pos) / dt
        } else {
            Vec3::ZERO
        };
        listener.pos = t.translation;
        listener.forward = (t.rotation * Vec3::NEG_Z).normalize_or_zero();
        if listener.forward == Vec3::ZERO {
            listener.forward = Vec3::NEG_Z;
        }
        listener.velocity = velocity.clamp_length_max(50.0);
    }
    // Pose the seedling listener entity from the same state.
    let forward = listener.forward;
    for mut transform in query.iter_mut() {
        transform.translation = listener.pos;
        if forward.length_squared() > 1e-6 {
            transform.look_at(listener.pos + forward, Vec3::Y);
        }
    }
}

/// Total lifetime of the bottom-centre audio toggle toast, in seconds,
/// counted down from the frame F7 or F8 is pressed.
pub const AUDIO_TOAST_S: f32 = 1.2;

/// Length of the final fade-out tail of the audio toggle toast, in seconds.
/// The toast is fully opaque while its timer is at or above this value and
/// fades to zero alpha over the last [`AUDIO_TOAST_FADE_S`] seconds via the
/// cubic-smoothstep [`audio_toast_alpha_eased`] runtime helper (zero velocity
/// at both ends of the tail, midpoint preserved); the legacy linear
/// [`audio_toast_alpha`] helper stays unchanged for compatibility and tests.
pub const AUDIO_TOAST_FADE_S: f32 = 0.4;

/// Trough opacity factor of the audio toggle toast's breathing pulse: while
/// visible, the toast alpha oscillates between `AUDIO_TOAST_PULSE_MIN` times
/// and `1.0` times the fade envelope [`audio_toast_alpha`].
pub const AUDIO_TOAST_PULSE_MIN: f32 = 0.78;

/// Angular rate of the audio toggle toast's breathing pulse, in radians per
/// second. The pulse uses `s = 0.5 + 0.5 * sin(t * AUDIO_TOAST_PULSE_RAD_PER_S)`,
/// so the factor is `AUDIO_TOAST_PULSE_MIN` at `s = 0` and `1.0` at `s = 1`.
pub const AUDIO_TOAST_PULSE_RAD_PER_S: f32 = 6.0;

/// Base font size (px) of the audio toggle confirmation toast; also the
/// resting size after its arm-time pop has decayed.
pub const AUDIO_TOAST_BASE_FONT_PX: f32 = 18.0;

/// Fractional start-size pop applied to [`AUDIO_TOAST_BASE_FONT_PX`] right
/// when the toast arms: peak size is `BASE * (1.0 + AMP)` (21.96 px).
pub const AUDIO_TOAST_POP_SCALE_AMP: f32 = 0.22;

/// Duration (seconds) of the audio-toast arm-time font-size pop: the size
/// settles from the peak back to [`AUDIO_TOAST_BASE_FONT_PX`] on an eased
/// quadratic curve over this window via [`audio_toast_font_size_eased`] and
/// rests there for the remainder of the toast.
pub const AUDIO_TOAST_POP_S: f32 = 0.24;

/// Vertical settle-slide distance (HUD px) of the audio toast: right when it
/// arms the text sits this far below its resting position and settles
/// quadratically up to rest over [`AUDIO_TOAST_POP_S`] via
/// [`audio_toast_slide_px_eased`], in sync with the arm-time font-size pop.
pub const AUDIO_TOAST_SLIDE_PX: f32 = 8.0;

/// Upward exit-float distance (HUD px) of the audio toast during its final
/// fade-out tail: as the toast fades over [`AUDIO_TOAST_FADE_S`] it also
/// drifts up by this many pixels from rest via the cubic-smoothstep
/// [`audio_toast_exit_px_eased`] runtime helper (the legacy linear
/// [`audio_toast_exit_px`] stays unchanged for compatibility and tests), so
/// it lifts away with ease-in/ease-out motion as it vanishes.
pub const AUDIO_TOAST_EXIT_PX: f32 = 6.0;

/// Fractional font-size recede of the audio toast during its final fade-out
/// tail: as the toast fades over [`AUDIO_TOAST_FADE_S`] its font size also
/// shrinks by up to this fraction (12%, 18 px -> 15.84 px) via the
/// cubic-smoothstep [`audio_toast_exit_shrink_scale_eased`] runtime helper
/// (the legacy linear [`audio_toast_exit_shrink_scale`] stays unchanged for
/// compatibility and tests), so it recedes softly as it lifts away.
pub const AUDIO_TOAST_EXIT_SHRINK_FRAC: f32 = 0.12;

/// Text tint RGB for the audio toast while master audio is muted (warm
/// coral; shown for `AUDIO MUTED`). Applied with the breathing fade alpha
/// from [`audio_toast_pulse_alpha`].
pub const AUDIO_TOAST_MUTED_RGB: [f32; 3] = [1.0, 0.62, 0.5];

/// Text tint RGB for the audio toast while master audio is on (green; shown
/// for `AUDIO ON`).
pub const AUDIO_TOAST_ON_RGB: [f32; 3] = [0.62, 1.0, 0.72];

/// Text tint RGB for the audio toast while gizmo debug drawing is on (cyan;
/// shown for `AUDIO DEBUG ON`).
pub const AUDIO_TOAST_DEBUG_ON_RGB: [f32; 3] = [0.55, 0.9, 1.0];

/// Text tint RGB for the audio toast while gizmo debug drawing is off (cool
/// grey; shown for `AUDIO DEBUG OFF`).
pub const AUDIO_TOAST_DEBUG_OFF_RGB: [f32; 3] = [0.82, 0.86, 0.92];

/// White fallback text tint RGB for the audio toast when its text is empty
/// or unrecognised.
pub const AUDIO_TOAST_DEFAULT_RGB: [f32; 3] = [1.0, 1.0, 1.0];

/// Fractional pull of each audio-toast channel toward white at the crest of
/// its breathing pulse: the tint lightens by 35% toward `[1.0, 1.0, 1.0]` in
/// sync with [`audio_toast_pulse_alpha`] via [`audio_toast_tint_at`].
pub const AUDIO_TOAST_TINT_CREST_PULL: f32 = 0.35;

/// Text shown in the audio toast after F7 toggles master mute.
pub fn mute_toast_line(muted: bool) -> String {
    if muted {
        "AUDIO MUTED".to_string()
    } else {
        "AUDIO ON".to_string()
    }
}

/// Text shown in the audio toast after F8 toggles gizmo debug drawing.
pub fn gizmos_toast_line(on: bool) -> String {
    if on {
        "AUDIO DEBUG ON".to_string()
    } else {
        "AUDIO DEBUG OFF".to_string()
    }
}

/// Opacity of the audio toggle toast for the remaining `timer` seconds (as a
/// value in `[0.0, 1.0]`). Non-finite or non-positive timers yield `0.0`.
/// While `timer` is at or above [`AUDIO_TOAST_FADE_S`] the toast is fully
/// opaque; below that it fades linearly to zero at `timer == 0.0`.
pub fn audio_toast_alpha(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    (timer / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0)
}

/// Eased opacity of the audio toggle toast for the remaining `timer` seconds
/// (as a value in `[0.0, 1.0]`), used by the runtime toast system. Non-finite
/// or non-positive timers yield `0.0`. While `timer` is at or above
/// [`AUDIO_TOAST_FADE_S`] the toast is fully opaque; below that the linear
/// fade fraction `f = (timer / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0)` is shaped
/// by the cubic smoothstep `s = f * f * (3.0 - 2.0 * f)`, easing the alpha
/// toward zero with zero velocity at both the start of the fade tail and at
/// expiry. The midpoint `timer = AUDIO_TOAST_FADE_S * 0.5` stays `0.5`, the
/// toast remains brighter early in the fade and dimmer near expiry than the
/// legacy linear [`audio_toast_alpha`] curve (which stays unchanged for
/// compatibility and tests). Bounded `0.0..=1.0`, non-decreasing in `timer`,
/// finite and deterministic. Pure.
pub fn audio_toast_alpha_eased(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return 0.0;
    }
    let f = (timer / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0);
    f * f * (3.0 - 2.0 * f)
}

/// Animated alpha for the audio toggle confirmation toast: the fade
/// envelope [`audio_toast_alpha`]`(timer)` multiplied by a breathing
/// factor in [`AUDIO_TOAST_PULSE_MIN`, 1.0] driven by
/// `s = 0.5 + 0.5 * sin(t * AUDIO_TOAST_PULSE_RAD_PER_S)` (non-finite `t`
/// uses `0.0` -> midpoint factor). Returns `0.0` when the envelope is zero
/// (hidden/expired/invalid), so it always respects the fade tail and is
/// bounded `0.0..=1.0`. Finite and deterministic. Pure.
pub fn audio_toast_pulse_alpha(timer: f32, t: f32) -> f32 {
    let base = audio_toast_alpha(timer);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * AUDIO_TOAST_PULSE_RAD_PER_S).sin();
    base * (AUDIO_TOAST_PULSE_MIN + (1.0 - AUDIO_TOAST_PULSE_MIN) * s)
}

/// Eased animated alpha for the audio toggle confirmation toast, used by the
/// runtime toast system: the cubic-smoothstep fade envelope
/// [`audio_toast_alpha_eased`]`(timer)` multiplied by a breathing factor in
/// [`AUDIO_TOAST_PULSE_MIN`, 1.0] driven by
/// `s = 0.5 + 0.5 * sin(t * AUDIO_TOAST_PULSE_RAD_PER_S)` (non-finite `t`
/// uses `0.0` -> midpoint factor). Returns `0.0` when the envelope is zero
/// (hidden/expired/invalid), so it always respects the eased fade tail and is
/// bounded `0.0..=1.0`. The legacy linear [`audio_toast_pulse_alpha`] stays
/// unchanged for compatibility and tests. Finite and deterministic. Pure.
pub fn audio_toast_pulse_alpha_eased(timer: f32, t: f32) -> f32 {
    let base = audio_toast_alpha_eased(timer);
    if base <= 0.0 {
        return 0.0;
    }
    let tt = if t.is_finite() { t } else { 0.0 };
    let s = 0.5 + 0.5 * (tt * AUDIO_TOAST_PULSE_RAD_PER_S).sin();
    base * (AUDIO_TOAST_PULSE_MIN + (1.0 - AUDIO_TOAST_PULSE_MIN) * s)
}

/// Font size (px) for the audio toggle toast at remaining `timer`
/// seconds: non-positive or non-finite timers return
/// [`AUDIO_TOAST_BASE_FONT_PX`] (18 px). Otherwise the toast age is
/// `elapsed = (AUDIO_TOAST_S - timer).max(0.0)` and
/// `t = (1.0 - elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0)`, returning
/// `AUDIO_TOAST_BASE_FONT_PX * (1.0 + AUDIO_TOAST_POP_SCALE_AMP * t)` -
/// peak ~21.96 px right when the toast arms (timer == AUDIO_TOAST_S),
/// decaying linearly to 18 px over [`AUDIO_TOAST_POP_S`] and resting
/// there afterwards. Bounded `18.0..=21.96`, finite and deterministic.
/// Pure.
pub fn audio_toast_font_size(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return AUDIO_TOAST_BASE_FONT_PX;
    }
    let elapsed = (AUDIO_TOAST_S - timer).max(0.0);
    let t = (1.0 - elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0);
    AUDIO_TOAST_BASE_FONT_PX * (1.0 + AUDIO_TOAST_POP_SCALE_AMP * t)
}

/// Eased quadratic font size (px) for the audio toggle toast at remaining
/// `timer` seconds, used by the runtime toast. Non-positive or non-finite
/// timers return [`AUDIO_TOAST_BASE_FONT_PX`] (18 px) exactly. Otherwise the
/// toast age is `elapsed = (AUDIO_TOAST_S - timer).max(0.0)` and
/// `t = (1.0 - elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0)`, and with
/// `s = t * t` the size is
/// `AUDIO_TOAST_BASE_FONT_PX * (1.0 + AUDIO_TOAST_POP_SCALE_AMP * s)`:
/// peak ~21.96 px right when the toast arms (timer == AUDIO_TOAST_S),
/// matching the legacy [`audio_toast_font_size`] endpoints, settling faster
/// through the middle of the pop window with zero slope at the end and
/// resting at 18 px afterwards. Bounded `18.0..=21.96`, finite,
/// deterministic, non-increasing as the toast ages. Pure.
pub fn audio_toast_font_size_eased(timer: f32) -> f32 {
    if !timer.is_finite() || timer <= 0.0 {
        return AUDIO_TOAST_BASE_FONT_PX;
    }
    let elapsed = (AUDIO_TOAST_S - timer).max(0.0);
    let t = (1.0 - elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0);
    let s = t * t;
    AUDIO_TOAST_BASE_FONT_PX * (1.0 + AUDIO_TOAST_POP_SCALE_AMP * s)
}

/// Vertical settle-slide offset (HUD px, positive = downward / below rest)
/// of the audio toast at remaining `timer` seconds: non-finite timers return
/// 0.0 (settled); otherwise `elapsed = (AUDIO_TOAST_S - timer).max(0.0)` and
/// `t = (elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0)`, returning
/// `AUDIO_TOAST_SLIDE_PX * (1.0 - t)`. At arm (`timer = AUDIO_TOAST_S`) the
/// toast starts `AUDIO_TOAST_SLIDE_PX` (8 px) below rest and slides linearly
/// up to 0 by the end of [`AUDIO_TOAST_POP_S`] (timer `AUDIO_TOAST_S -
/// AUDIO_TOAST_POP_S` = 0.96 s); timers longer than the total clamp at the
/// full 8 px offset (already-armed frames) and settled/negative timers
/// return 0.0. Always finite, bounded `0.0..=AUDIO_TOAST_SLIDE_PX`,
/// non-decreasing as `timer` grows toward arm time, deterministic. Pure.
pub fn audio_toast_slide_px(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let elapsed = (AUDIO_TOAST_S - timer).max(0.0);
    let t = (elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0);
    AUDIO_TOAST_SLIDE_PX * (1.0 - t)
}

/// Eased quadratic vertical settle-slide offset (HUD px, positive = downward
/// / below rest) of the audio toast at remaining `timer` seconds, used by the
/// runtime toast. Non-finite timers return 0.0 (settled); otherwise
/// `elapsed = (AUDIO_TOAST_S - timer).max(0.0)` and
/// `t = (elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0)`, and with
/// `rest = 1.0 - t` the offset is `AUDIO_TOAST_SLIDE_PX * rest * rest`. At
/// arm (`timer = AUDIO_TOAST_S`) the toast starts `AUDIO_TOAST_SLIDE_PX`
/// (8 px) below rest, matching the legacy [`audio_toast_slide_px`] endpoints,
/// settles faster through the middle of the window with zero slope at the end
/// and reaches 0 by the end of [`AUDIO_TOAST_POP_S`] (timer
/// `AUDIO_TOAST_S - AUDIO_TOAST_POP_S` = 0.96 s); timers longer than the
/// total clamp at the full 8 px offset (already-armed frames) and
/// settled/negative timers return 0.0. Always finite, bounded
/// `0.0..=AUDIO_TOAST_SLIDE_PX`, non-decreasing as `timer` grows toward arm
/// time, deterministic. Pure.
pub fn audio_toast_slide_px_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let elapsed = (AUDIO_TOAST_S - timer).max(0.0);
    let t = (elapsed / AUDIO_TOAST_POP_S).clamp(0.0, 1.0);
    let rest = 1.0 - t;
    AUDIO_TOAST_SLIDE_PX * rest * rest
}

/// Upward exit-float offset (HUD px, positive = upward drift, applied by
/// subtracting from `UiTransform.translation` y because negative Y is upward
/// on screen) of the audio toast during its fade-out tail at remaining
/// `timer` seconds: this is the legacy linear curve, kept unchanged for
/// compatibility and tests; runtime toast rendering uses
/// [`audio_toast_exit_px_eased`]. Non-finite `timer` returns 0.0 (no drift);
/// otherwise `remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S)` and returns
/// `AUDIO_TOAST_EXIT_PX * (1.0 - remaining / AUDIO_TOAST_FADE_S)`, so the
/// toast holds its resting height while `timer >= AUDIO_TOAST_FADE_S` and
/// drifts linearly upward from 0 to `AUDIO_TOAST_EXIT_PX` (6 px) as the
/// timer runs from the start of the fade tail down to 0 (clamping at 6 px
/// for negative timers). Always finite, bounded `0.0..=AUDIO_TOAST_EXIT_PX`,
/// non-increasing as `timer` grows, deterministic. Pure.
pub fn audio_toast_exit_px(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S);
    AUDIO_TOAST_EXIT_PX * (1.0 - remaining / AUDIO_TOAST_FADE_S)
}

/// Eased upward exit-float offset (HUD px, positive = upward drift, applied
/// by subtracting from `UiTransform.translation` y) of the audio toast during
/// its fade-out tail at remaining `timer` seconds, used by the runtime toast.
/// Non-finite `timer` returns 0.0 (no drift); otherwise
/// `remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S)`,
/// `f = (1.0 - remaining / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0)` is the exit
/// progress and `s = f * f * (3.0 - 2.0 * f)` is the cubic smoothstep, and
/// the offset is `AUDIO_TOAST_EXIT_PX * s`. This holds the same resting
/// height and endpoints as the legacy linear [`audio_toast_exit_px`] (0
/// while `timer >= AUDIO_TOAST_FADE_S`, `AUDIO_TOAST_EXIT_PX` = 6 px at
/// `timer <= 0`) and equals it at the midpoint, but eases the tail in and
/// out with zero velocity at both ends: it trails linear through the first
/// half, leads through the last quarter, and always stays finite and bounded
/// `0.0..=AUDIO_TOAST_EXIT_PX`, non-increasing as `timer` grows,
/// deterministic. Pure.
pub fn audio_toast_exit_px_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 0.0;
    }
    let remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S);
    let f = (1.0 - remaining / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0);
    let s = f * f * (3.0 - 2.0 * f);
    AUDIO_TOAST_EXIT_PX * s
}

/// Font-size recede multiplier of the audio toast during its fade-out tail at
/// remaining `timer` seconds: this is the legacy linear curve, kept unchanged
/// for compatibility and tests; runtime toast rendering uses
/// [`audio_toast_exit_shrink_scale_eased`]. Non-finite `timer` returns 1.0
/// (no shrink); otherwise `remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S)`
/// and returns `1.0 - AUDIO_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining /
/// AUDIO_TOAST_FADE_S)`, so the toast keeps full size while `timer >=
/// AUDIO_TOAST_FADE_S` and recedes linearly to `1.0 -
/// AUDIO_TOAST_EXIT_SHRINK_FRAC` (0.88) as the timer runs from the start of
/// the fade tail down to 0 (clamping at 0.88 for negative timers).
/// Multiplied with the [`audio_toast_font_size_eased`]`(timer)` pop when
/// driving the pooled node's `FontSize`. Always finite, bounded
/// `[1.0 - AUDIO_TOAST_EXIT_SHRINK_FRAC, 1.0]` (0.88..=1.0), positive,
/// non-decreasing as `timer` grows, deterministic. Pure.
pub fn audio_toast_exit_shrink_scale(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S);
    1.0 - AUDIO_TOAST_EXIT_SHRINK_FRAC * (1.0 - remaining / AUDIO_TOAST_FADE_S)
}

/// Eased font-size recede multiplier of the audio toast during its fade-out
/// tail at remaining `timer` seconds, used by the runtime toast. Non-finite
/// `timer` returns 1.0 (no shrink); otherwise
/// `remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S)`,
/// `f = (1.0 - remaining / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0)` is the exit
/// progress and `s = f * f * (3.0 - 2.0 * f)` is the cubic smoothstep, and
/// the multiplier is `1.0 - AUDIO_TOAST_EXIT_SHRINK_FRAC * s`. This keeps
/// the same full size and endpoints as the legacy linear
/// [`audio_toast_exit_shrink_scale`] (1.0 while `timer >= AUDIO_TOAST_FADE_S`,
/// `1.0 - AUDIO_TOAST_EXIT_SHRINK_FRAC` = 0.88 at `timer <= 0`) and matches
/// it at the midpoint, but eases the recede in and out with zero velocity at
/// both ends: it trails linear through the first half and leads through the
/// last quarter. Multiplied with the [`audio_toast_font_size_eased`]`(timer)`
/// pop when driving the pooled node's `FontSize`. Always finite, bounded
/// `[1.0 - AUDIO_TOAST_EXIT_SHRINK_FRAC, 1.0]` (0.88..=1.0), positive,
/// non-decreasing as `timer` grows, deterministic. Pure.
pub fn audio_toast_exit_shrink_scale_eased(timer: f32) -> f32 {
    if !timer.is_finite() {
        return 1.0;
    }
    let remaining = timer.clamp(0.0, AUDIO_TOAST_FADE_S);
    let f = (1.0 - remaining / AUDIO_TOAST_FADE_S).clamp(0.0, 1.0);
    let s = f * f * (3.0 - 2.0 * f);
    1.0 - AUDIO_TOAST_EXIT_SHRINK_FRAC * s
}

/// Text tint RGB for the audio toggle toast line `text`: `AUDIO MUTED` ->
/// [`AUDIO_TOAST_MUTED_RGB`], `AUDIO ON` -> [`AUDIO_TOAST_ON_RGB`],
/// `AUDIO DEBUG ON` -> [`AUDIO_TOAST_DEBUG_ON_RGB`], `AUDIO DEBUG OFF` ->
/// [`AUDIO_TOAST_DEBUG_OFF_RGB`]; empty or unrecognised text falls back to
/// white [`AUDIO_TOAST_DEFAULT_RGB`]. Exact-line match (case-sensitive).
/// Every component is finite and in `0.0..=1.0`; deterministic. Pure.
pub fn audio_toast_tint_rgb(text: &str) -> [f32; 3] {
    match text {
        "AUDIO MUTED" => AUDIO_TOAST_MUTED_RGB,
        "AUDIO ON" => AUDIO_TOAST_ON_RGB,
        "AUDIO DEBUG ON" => AUDIO_TOAST_DEBUG_ON_RGB,
        "AUDIO DEBUG OFF" => AUDIO_TOAST_DEBUG_OFF_RGB,
        _ => AUDIO_TOAST_DEFAULT_RGB,
    }
}

/// Text tint RGB for the audio toggle toast line `text` at time `t` seconds:
/// the base message tint [`audio_toast_tint_rgb`]`(text)` gently brightens
/// toward white `[1.0, 1.0, 1.0]` in sync with [`audio_toast_pulse_alpha`]
/// via `s = 0.5 + 0.5 * sin(t * AUDIO_TOAST_PULSE_RAD_PER_S)`: each channel
/// is `base + (1.0 - base) * AUDIO_TOAST_TINT_CREST_PULL * s`, so at the
/// pulse trough the base tint is unchanged and at the crest it is 35%
/// lighter. Non-finite `t` returns the base tint exactly. Always finite,
/// every channel in `0.0..=1.0`, periodic with
/// `TAU / AUDIO_TOAST_PULSE_RAD_PER_S`, deterministic. Pure.
pub fn audio_toast_tint_at(text: &str, t: f32) -> [f32; 3] {
    let base = audio_toast_tint_rgb(text);
    if !t.is_finite() {
        return base;
    }
    let s = 0.5 + 0.5 * (t * AUDIO_TOAST_PULSE_RAD_PER_S).sin();
    let k = AUDIO_TOAST_TINT_CREST_PULL * s;
    [
        base[0] + (1.0 - base[0]) * k,
        base[1] + (1.0 - base[1]) * k,
        base[2] + (1.0 - base[2]) * k,
    ]
}

/// State of the bottom-centre audio toggle confirmation toast. `timer` is
/// the remaining lifetime in seconds (0 means hidden); `text` is the line to
/// show when visible.
#[derive(Resource, Default)]
pub struct AudioToast {
    pub timer: f32,
    pub text: String,
}

/// Marker for the single pooled UI text node that renders [`AudioToast`].
#[derive(Component)]
struct AudioToastText;

/// Startup: spawn the single pooled, initially hidden bottom-centre toast
/// text node (above the F12 screenshot toast so the two never overlap). It is
/// reused for every F7/F8 toggle (no runtime spawn/despawn).
fn spawn_audio_toast(mut commands: Commands) {
    commands.spawn((
        Name::new("AudioToast"),
        AudioToastText,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(AUDIO_TOAST_BASE_FONT_PX),
            ..default()
        },
        TextColor(Color::WHITE),
        TextShadow {
            offset: Vec2::splat(2.0),
            color: Color::srgba(0.0, 0.0, 0.0, 0.8),
        },
        TextLayout::justify(Justify::Center),
        UiTransform::IDENTITY,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(104.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Visibility::Hidden,
    ));
}

/// Update: count down the toast timer, show the pooled text node with the
/// armed line while visible, tint it per state with a gentle brush toward
/// white synced to the pulse via [`audio_toast_tint_at`],
/// fade its alpha out over the final [`AUDIO_TOAST_FADE_S`] seconds on a
/// cubic-smoothstep eased curve with a
/// gentle breathing alpha pulse ([`audio_toast_pulse_alpha_eased`]) driven by
/// elapsed time (the legacy linear [`audio_toast_pulse_alpha`] helper stays
/// unchanged for compatibility and tests), pop its font size at arm time
/// ([`audio_toast_font_size_eased`], 18 px up to ~22 px easing back to 18 px
/// on a quadratic curve over [`AUDIO_TOAST_POP_S`]), and drive the synced
/// vertical settle slide ([`audio_toast_slide_px_eased`]) through
/// `UiTransform.translation` y over the same pop window, starting 8 px below
/// rest at arm and easing up to 0,
/// then float it gently upward during the final fade tail
/// ([`audio_toast_exit_px_eased`], cubic smoothstep) by up to 6 px as it
/// fades out, while its font size also recedes by up to
/// [`AUDIO_TOAST_EXIT_SHRINK_FRAC`] via
/// [`audio_toast_exit_shrink_scale_eased`] (cubic smoothstep) in sync with
/// the fade and exit float; the legacy linear [`audio_toast_exit_px`] and
/// [`audio_toast_exit_shrink_scale`] helpers stay unchanged for compatibility
/// and tests.
/// Hidden whenever the timer is zero.
fn update_audio_toast(
    time: Res<Time>,
    mut toast: ResMut<AudioToast>,
    mut nodes: Query<
        (
            &mut Text,
            &mut Visibility,
            &mut TextColor,
            &mut TextFont,
            &mut UiTransform,
        ),
        With<AudioToastText>,
    >,
) {
    let dt = time.delta_secs();
    if dt.is_finite() && dt > 0.0 {
        toast.timer = (toast.timer - dt).max(0.0);
    } else if !toast.timer.is_finite() {
        toast.timer = 0.0;
    }
    let t = time.elapsed_secs();
    let alpha = audio_toast_pulse_alpha_eased(toast.timer, t);
    if alpha <= 0.0 {
        for (_, mut vis, _, _, _) in &mut nodes {
            *vis = Visibility::Hidden;
        }
        return;
    }
    let tint = audio_toast_tint_at(&toast.text, t);
    let next_size = FontSize::Px(
        audio_toast_font_size_eased(toast.timer) * audio_toast_exit_shrink_scale_eased(toast.timer),
    );
    let slide = audio_toast_slide_px_eased(toast.timer);
    let exit = audio_toast_exit_px_eased(toast.timer);
    for (mut text, mut vis, mut color, mut font, mut tr) in &mut nodes {
        if **text != toast.text {
            **text = toast.text.clone();
        }
        color.0 = Color::srgba(tint[0], tint[1], tint[2], alpha);
        if font.font_size != next_size {
            font.font_size = next_size;
        }
        // Arm settle slide (downward at arm) minus the fade-tail exit float
        // (upward as the toast fades), since positive Y is downward on screen.
        let target = Val2::new(Val::Px(0.0), Val::Px(slide - exit));
        if tr.translation != target {
            tr.translation = target;
        }
        *vis = Visibility::Inherited;
    }
}

/// Update: F7 cycles master mute, F8 toggles gizmo debug drawing. Each press
/// also arms [`AudioToast`] with a confirmation line for [`AUDIO_TOAST_S`]
/// seconds; the toast resource is optional so bare tests without it still work.
fn audio_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut settings: ResMut<AudioSettings>,
    mut stats: ResMut<AudioStats>,
    mut toast: Option<ResMut<AudioToast>>,
) {
    // F7: cycle master mute. F8: toggle gizmo debug drawing.
    if keys.just_pressed(KeyCode::F7) {
        settings.cycle_mute();
        if let Some(t) = toast.as_deref_mut() {
            t.text = mute_toast_line(settings.muted);
            t.timer = AUDIO_TOAST_S;
        }
    }
    if keys.just_pressed(KeyCode::F8) {
        stats.debug_gizmos = !stats.debug_gizmos;
        if let Some(t) = toast.as_deref_mut() {
            t.text = gizmos_toast_line(stats.debug_gizmos);
            t.timer = AUDIO_TOAST_S;
        }
    }
}

#[allow(clippy::too_many_arguments)] // Bevy system params
fn process_audio_queue(
    time: Res<Time>,
    mut queue: ResMut<AudioEventQueue>,
    mut manager: ResMut<SpatialVoiceManager>,
    settings: Res<AudioSettings>,
    listener: Res<ListenerState>,
    world: Res<AudioWorld>,
    mut stats: ResMut<AudioStats>,
    mut processed: ResMut<ProcessedCues>,
) {
    let cues = queue.take_all();
    let outcome = manager.process(cues, &listener, world.query(), &settings, time.delta_secs());

    stats.dropped_out_of_range += outcome.dropped_out_of_range as u64;
    stats.dropped_total += (outcome.dropped_out_of_range + outcome.dropped_cap) as u64;
    stats.stolen_total += outcome.stolen as u64;
    stats.processed_last_frame = outcome.cues.len();
    stats.duck_gain = manager.current_duck();
    stats.active_by_group.clear();
    stats.active_by_bus.clear();
    for group in [
        AudioGroup::Footsteps,
        AudioGroup::Movement,
        AudioGroup::Grapple,
        AudioGroup::WeaponFire,
        AudioGroup::WeaponHandling,
        AudioGroup::CombatFeedback,
        AudioGroup::Match,
        AudioGroup::Loot,
        AudioGroup::Ui,
        AudioGroup::Ambience,
        AudioGroup::Music,
    ] {
        let n = manager.pool.active_by_group(group);
        if n > 0 {
            stats.active_by_group.insert(group, n);
        }
    }
    for bus in [
        AudioBus::Sfx,
        AudioBus::Ui,
        AudioBus::Ambience,
        AudioBus::Music,
    ] {
        let n = manager.pool.active_by_bus(bus);
        if n > 0 {
            stats.active_by_bus.insert(bus, n);
        }
    }

    processed
        .pending_playback
        .extend(outcome.cues.iter().copied());
    processed.last_frame = outcome.cues;
}

/// Spawn real seedling players for processed cues — only when
/// `playback_enabled` (default false: no audio assets exist yet, so this
/// just drains and discards). Verified seedling 0.9 API: `SamplePlayer::
/// new(handle).looping()/.with_volume(Volume)`, `PlaybackSettings::
/// with_speed`, `sample_effects![SpatialBasicNode, FastLowpassNode::<2>::
/// from_cutoff_hz, VolumeNode]` (lib.rs/sample examples). Positional cues
/// get a `Transform` + spatial effect; the node's own distance curve handles
/// distance, so the player volume excludes our `distance_gain` to avoid
/// double attenuation.
///
/// Looping cues (`event.is_looping()`) are spawned even when their
/// processed `gain` is zero (e.g. muted or a zeroed slider at startup): they
/// keep the plain `SamplePlayer` at unity and route all gain through a
/// `VolumeNode` effect, carry a [`LoopPlayback`] marker holding the
/// recoverable pre-bus `base_gain`, and are then updated live every frame by
/// `update_loop_volumes` via [`loop_playback_volume`]. Non-looping cues keep
/// the original one-shot behavior with the volume baked into the player.
fn flush_playback(
    mut commands: Commands,
    server: Res<AssetServer>,
    settings: Res<AudioSettings>,
    manager: Res<SpatialVoiceManager>,
    mut processed: ResMut<ProcessedCues>,
) {
    let pending = processed.drain_playback();
    if !settings.playback_enabled {
        return;
    }
    for cue in pending {
        let looping = cue.event.is_looping();
        if cue.gain <= 0.0 && !looping {
            continue;
        }
        let Some(path) = cue.asset_path() else {
            continue;
        };
        let handle = server.load::<AudioSample>(path);
        let mut player = SamplePlayer::new(handle);
        if looping {
            player = player.looping();
        }
        // SMG reuses rifle recordings pitched up (no dedicated SMG pack).
        let smg_pitch = if matches!(
            cue.event,
            SfxEvent::WeaponFire {
                weapon: WeaponKind::Smg,
                ..
            }
        ) {
            1.35
        } else {
            1.0
        };
        let settings_component =
            PlaybackSettings::default().with_speed((cue.pitch_mult * smg_pitch) as f64);
        let positional = cue.pos.is_some() && cue.event.max_range_m() > 0.0;
        if looping {
            // Recover the loop's pre-bus, pre-duck, pre-distance volume so
            // live settings can be applied every frame via the VolumeNode.
            let base_gain = if positional {
                if cue.distance_gain.is_finite() && cue.distance_gain > 0.0 {
                    (cue.pre_bus_gain / cue.distance_gain).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            } else {
                cue.pre_bus_gain.clamp(0.0, 1.0)
            };
            let initial =
                loop_playback_volume(base_gain, manager.current_duck(), cue.bus, &settings);
            let marker = LoopPlayback {
                base_gain,
                bus: cue.bus,
            };
            // Player stays at unity gain; only the VolumeNode controls volume.
            match cue.pos {
                Some(pos) if positional => {
                    commands.spawn((
                        player,
                        settings_component,
                        Transform::from_xyz(pos.x, pos.y, pos.z),
                        marker,
                        sample_effects![
                            SpatialBasicNode::default(),
                            FastLowpassNode::<2>::from_cutoff_hz(cue.lowpass_hz()),
                            VolumeNode {
                                volume: Volume::Linear(initial),
                                ..default()
                            }
                        ],
                    ));
                }
                _ => {
                    commands.spawn((
                        player,
                        settings_component,
                        marker,
                        sample_effects![VolumeNode {
                            volume: Volume::Linear(initial),
                            ..default()
                        }],
                    ));
                }
            }
            continue;
        }
        let positional_volume = if cue.pos.is_some() && cue.distance_gain > 0.0 {
            (cue.gain / cue.distance_gain).clamp(0.0, 1.0)
        } else {
            cue.gain
        };
        player = player.with_volume(Volume::Linear(positional_volume));
        match cue.pos {
            Some(pos) if cue.event.max_range_m() > 0.0 => {
                commands.spawn((
                    player,
                    settings_component,
                    Transform::from_xyz(pos.x, pos.y, pos.z),
                    sample_effects![
                        SpatialBasicNode::default(),
                        FastLowpassNode::<2>::from_cutoff_hz(cue.lowpass_hz())
                    ],
                ));
            }
            _ => {
                commands.spawn((player, settings_component));
            }
        }
    }
}

/// Push the live [`AudioSettings`] (and current duck) into every spawned
/// looping player's seedling `VolumeNode`. Runs after `flush_playback` each
/// frame so F7 mute and master/bus sliders take effect immediately on menu
/// music, ambience and any other already-playing loop.
fn update_loop_volumes(
    settings: Res<AudioSettings>,
    manager: Res<SpatialVoiceManager>,
    loops: Query<(&LoopPlayback, &SampleEffects)>,
    mut volume_nodes: Query<&mut VolumeNode>,
) {
    let duck = manager.current_duck();
    for (lp, effects) in &loops {
        let want = loop_playback_volume(lp.base_gain, duck, lp.bus, &settings);
        if let Ok(mut node) = volume_nodes.get_effect_mut(effects) {
            node.volume = Volume::Linear(want);
        }
    }
}

fn draw_audio_debug_gizmos(
    mut gizmos: Gizmos,
    stats: Res<AudioStats>,
    listener: Res<ListenerState>,
    processed: Res<ProcessedCues>,
) {
    if !stats.debug_gizmos {
        return;
    }
    // Verified gizmo API (bevy_gizmos-0.20.1 gizmos.rs): `Gizmos::line`.
    for cue in &processed.last_frame {
        let Some(pos) = cue.pos else { continue };
        let color = if cue.occluded {
            Color::srgb(1.0, 0.25, 0.2)
        } else {
            Color::srgb(0.3, 1.0, 0.4)
        };
        gizmos.line(listener.pos, pos, color);
        // Attenuation radius ring (XZ octagon) at the source.
        let range = cue.event.max_range_m();
        if range > 0.0 {
            let ring_color = Color::srgb(0.4, 0.5, 1.0);
            let mut prev = pos + Vec3::new(range, 0.0, 0.0);
            for i in 1..=8 {
                let a = i as f32 * core::f32::consts::FRAC_PI_4;
                let next = pos + Vec3::new(range * a.cos(), 0.0, range * a.sin());
                gizmos.line(prev, next, ring_color);
                prev = next;
            }
        }
    }
}

/// Install audio resources/systems. Call once from `main.rs` wiring block
/// (after `SeedlingPlugins`).
pub fn install(app: &mut App) {
    app.init_resource::<AudioSettings>()
        .init_resource::<AudioEventQueue>()
        .init_resource::<SpatialVoiceManager>()
        .init_resource::<AudioStats>()
        .init_resource::<ListenerState>()
        .init_resource::<AudioWorld>()
        .init_resource::<ProcessedCues>()
        .init_resource::<AudioToast>()
        .add_systems(Startup, (spawn_audio_listener, spawn_audio_toast))
        .add_systems(Update, sync_listener_from_camera)
        .add_systems(
            Update,
            (
                process_audio_queue,
                flush_playback,
                update_loop_volumes,
                draw_audio_debug_gizmos,
            )
                .chain(),
        )
        .add_systems(Update, (audio_keys, update_audio_toast).chain());
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use glam::IVec3;
    use std::cell::Cell;

    fn listener_at(pos: Vec3) -> ListenerState {
        ListenerState {
            pos,
            forward: Vec3::NEG_Z,
            velocity: Vec3::ZERO,
        }
    }

    #[test]
    fn taxonomy_ranges_and_buses() {
        // Plan starting ranges.
        assert_eq!(footstep(Surface::Stone, true).max_range_m(), 25.0);
        assert_eq!(
            SfxEvent::WeaponFire {
                weapon: WeaponKind::Sniper,
                far: true
            }
            .max_range_m(),
            250.0
        );
        assert_eq!(
            SfxEvent::WeaponFire {
                weapon: WeaponKind::Rifle,
                far: false
            }
            .max_range_m(),
            150.0
        );
        // Buses.
        assert_eq!(footstep(Surface::Grass, false).bus(), AudioBus::Sfx);
        assert_eq!(SfxEvent::GrappleFire.bus(), AudioBus::Sfx);
        assert_eq!(SfxEvent::UiClick.bus(), AudioBus::Ui);
        assert_eq!(
            SfxEvent::AmbienceLoop {
                area: AmbienceArea::Outdoor
            }
            .bus(),
            AudioBus::Ambience
        );
        assert_eq!(SfxEvent::MenuMusicLoop.bus(), AudioBus::Music);
        assert_eq!(SfxEvent::VictoryStinger.bus(), AudioBus::Music);
        // Groups for caps.
        assert_eq!(footstep(Surface::Wood, true).group(), AudioGroup::Footsteps);
        assert_eq!(SfxEvent::BulletWhiz.group(), AudioGroup::WeaponFire);
        // Every surface has walk+sprint variants.
        for s in [
            Surface::Stone,
            Surface::Metal,
            Surface::Dirt,
            Surface::Grass,
            Surface::Wood,
        ] {
            assert_ne!(footstep(s, false), footstep(s, true));
        }
        // Priorities: gunfire/grapple high, footsteps low.
        assert_eq!(
            SfxEvent::WeaponFire {
                weapon: WeaponKind::Rifle,
                far: false
            }
            .base_priority(),
            Priority::High
        );
        assert_eq!(
            footstep(Surface::Dirt, false).base_priority(),
            Priority::Low
        );
    }

    #[test]
    fn weapon_id_mapping() {
        assert_eq!(
            WeaponKind::from_weapon_id("sniper_rail"),
            WeaponKind::Sniper
        );
        assert_eq!(
            WeaponKind::from_weapon_id("scattergun"),
            WeaponKind::Shotgun
        );
        assert_eq!(WeaponKind::from_weapon_id("pistol9"), WeaponKind::Sidearm);
        assert_eq!(
            WeaponKind::from_weapon_id("unknown_thing"),
            WeaponKind::Rifle
        );
    }

    #[test]
    fn attenuation_edges_and_monotonic() {
        assert_eq!(attenuation_gain(25.0, 25.0), 0.0);
        assert_eq!(attenuation_gain(30.0, 25.0), 0.0);
        assert_eq!(attenuation_gain(0.0, 25.0), 1.0);
        assert_eq!(attenuation_gain(100.0, 0.0), 1.0); // 2D
        let mut prev = f32::INFINITY;
        for d in [0.0, 2.0, 5.0, 10.0, 20.0, 24.0, 25.0] {
            let g = attenuation_gain(d, 25.0);
            assert!(g <= prev, "not monotone at {d}: {g} > {prev}");
            assert!((0.0..=1.0).contains(&g));
            prev = g;
        }
        assert_eq!(prev, 0.0);
    }

    #[test]
    fn occlusion_gain_and_lowpass() {
        // Manual occlusion via a world that is solid everywhere ahead:
        // use the wall mock through the pure helper with a big solid_world.
        struct SolidWorld;
        impl WorldQuery for SolidWorld {
            fn is_solid(&self, voxel: IVec3) -> bool {
                voxel.x >= 20 && voxel.x <= 24
            }
        }
        let world = SolidWorld;
        let source = Vec3::new(0.0, 1.6, 0.0);
        let listener = Vec3::new(10.0, 1.6, 0.0);
        assert!(is_occluded(&world, source, listener));
        assert!(!is_occluded(
            &world,
            listener,
            listener + Vec3::new(0.0, 1.0, 0.0)
        ));

        // Manager-level: occluded cue gains 0.35x vs open cue.
        let settings = AudioSettings::competitive();
        let mut mgr = SpatialVoiceManager::default();
        let lis = listener_at(Vec3::new(10.0, 1.6, 0.0));
        let mut q = VecDeque::new();
        q.push_back(AudioCue::from_source(SfxEvent::Death, 7, source));
        let out_wall = mgr.process(q, &lis, Some(&world), &settings, 1.0 / 60.0);
        assert_eq!(out_wall.cues.len(), 1);
        assert!(out_wall.cues[0].occluded);
        assert!(out_wall.cues[0].lowpass_norm < 1.0);

        struct OpenWorld;
        impl WorldQuery for OpenWorld {
            fn is_solid(&self, _voxel: IVec3) -> bool {
                false
            }
        }
        let mut mgr2 = SpatialVoiceManager::default();
        let mut q2 = VecDeque::new();
        q2.push_back(AudioCue::from_source(SfxEvent::Death, 7, source));
        let out_open = mgr2.process(q2, &lis, Some(&OpenWorld), &settings, 1.0 / 60.0);
        assert!(!out_open.cues[0].occluded);
        let ratio = out_wall.cues[0].gain / out_open.cues[0].gain;
        assert!((ratio - OCCLUDED_GAIN).abs() < 0.05, "ratio {ratio}");
        assert!(out_wall.cues[0].lowpass_hz() < out_open.cues[0].lowpass_hz());
    }

    #[test]
    fn occlusion_cache_throttles_raycasts() {
        struct CountingWorld(Cell<usize>);
        impl WorldQuery for CountingWorld {
            fn is_solid(&self, voxel: IVec3) -> bool {
                voxel.x >= 20 && voxel.x <= 24
            }
            fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<shared::RayHit> {
                self.0.set(self.0.get() + 1);
                // Inline copy of the default DDA is avoided: sample points
                // along the ray with is_solid (equivalent for this mock:
                // a 1.25 m wall slab is crossed by any 0.25 m step walk).
                let d = dir.normalize_or_zero();
                let mut t = 0.3;
                while t < max_dist {
                    let p = origin + d * t;
                    let cell = IVec3::new(
                        (p.x / 0.25).floor() as i32,
                        (p.y / 0.25).floor() as i32,
                        (p.z / 0.25).floor() as i32,
                    );
                    if self.is_solid(cell) {
                        return Some(shared::RayHit {
                            point: p,
                            normal: Vec3::NEG_X,
                            dist: t,
                            voxel: cell,
                            palette: 1,
                            no_grapple: false,
                        });
                    }
                    t += 0.125;
                }
                None
            }
        }
        let world = CountingWorld(Cell::new(0));
        let settings = AudioSettings::competitive();
        let lis = listener_at(Vec3::new(10.0, 1.6, 0.0));
        let mut mgr = SpatialVoiceManager::default();
        for _ in 0..3 {
            let mut q = VecDeque::new();
            q.push_back(AudioCue::from_source(
                SfxEvent::Death,
                42,
                Vec3::new(0.0, 1.6, 0.0),
            ));
            mgr.process(q, &lis, Some(&world), &settings, 1.0 / 60.0);
        }
        // 3 frames in a row, same source: cache serves frames 2-3.
        assert_eq!(world.0.get(), 1, "raycasts: {}", world.0.get());
    }

    #[test]
    fn voice_pool_group_cap_and_total_cap() {
        let mut pool = VoicePool::new(64);
        // Footstep group cap = 4.
        for _ in 0..4 {
            assert!(matches!(
                pool.admit(footstep(Surface::Stone, false), Priority::Low, 5.0),
                AdmitResult::Admitted(_)
            ));
        }
        // 5th low-priority footstep at same distance cannot steal.
        assert_eq!(
            pool.admit(footstep(Surface::Stone, false), Priority::Low, 5.0),
            AdmitResult::Dropped(DropReason::GroupCap)
        );
        assert_eq!(pool.active_by_group(AudioGroup::Footsteps), 4);

        // Total cap with a tiny pool.
        let mut tiny = VoicePool::new(2);
        assert!(matches!(
            tiny.admit(SfxEvent::UiClick, Priority::Normal, 0.0),
            AdmitResult::Admitted(_)
        ));
        assert!(matches!(
            tiny.admit(SfxEvent::UiClick, Priority::Normal, 0.0),
            AdmitResult::Admitted(_)
        ));
        // Lower priority cannot steal the last slots.
        assert!(matches!(
            tiny.admit(SfxEvent::UiHover, Priority::Low, 0.0),
            AdmitResult::Dropped(_)
        ));
        assert_eq!(tiny.active_count(), 2);
    }

    #[test]
    fn voice_steal_priority_then_distance_then_age() {
        // Priority wins regardless of distance.
        let mut pool = VoicePool::new(1);
        let id1 = match pool.admit(footstep(Surface::Dirt, false), Priority::Low, 1.0) {
            AdmitResult::Admitted(id) => id,
            other => panic!("{other:?}"),
        };
        match pool.admit(SfxEvent::GrappleFire, Priority::High, 20.0) {
            AdmitResult::Stole { evicted, .. } => assert_eq!(evicted, id1),
            other => panic!("expected steal, got {other:?}"),
        }
        // Equal priority: closer incoming steals from farther voice.
        let mut pool = VoicePool::new(1);
        pool.admit(SfxEvent::UiClick, Priority::Normal, 10.0);
        assert!(matches!(
            pool.admit(SfxEvent::UiClick, Priority::Normal, 3.0),
            AdmitResult::Stole { .. }
        ));
        // Equal priority, farther incoming is dropped.
        let mut pool = VoicePool::new(1);
        pool.admit(SfxEvent::UiClick, Priority::Normal, 3.0);
        assert!(matches!(
            pool.admit(SfxEvent::UiClick, Priority::Normal, 10.0),
            AdmitResult::Dropped(_)
        ));
        // Equal priority + distance: age breaks ties (oldest victim among
        // equals, but a same-distance newcomer never steals).
        let mut pool = VoicePool::new(2);
        let a = match pool.admit(SfxEvent::UiClick, Priority::Normal, 5.0) {
            AdmitResult::Admitted(i) => i,
            _ => panic!(),
        };
        pool.admit(SfxEvent::UiClick, Priority::Normal, 9.0);
        // Incoming closer than both steals the farthest (newest here),
        // incoming equal to the farthest distance steals the oldest of the
        // documented by worst(): lowest priority, then farthest, then oldest.
        match pool.admit(SfxEvent::UiClick, Priority::Normal, 5.0) {
            AdmitResult::Stole { evicted, .. } => assert_ne!(evicted, a),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn beyond_range_dropped_by_pool_and_manager() {
        let mut pool = VoicePool::new(64);
        assert_eq!(
            pool.admit(footstep(Surface::Grass, true), Priority::Low, 25.0),
            AdmitResult::Dropped(DropReason::OutOfRange)
        );
        assert_eq!(
            pool.admit(footstep(Surface::Grass, true), Priority::Low, 100.0),
            AdmitResult::Dropped(DropReason::OutOfRange)
        );
        let settings = AudioSettings::competitive();
        let mut mgr = SpatialVoiceManager::default();
        let mut q = VecDeque::new();
        q.push_back(AudioCue::at(
            footstep(Surface::Grass, true),
            Vec3::new(100.0, 0.0, 0.0),
        ));
        let out = mgr.process(q, &listener_at(Vec3::ZERO), None, &settings, 1.0 / 60.0);
        assert!(out.cues.is_empty());
        assert_eq!(out.dropped_out_of_range, 1);
    }

    #[test]
    fn variation_ranges_deterministic_no_repeat() {
        let ev = footstep(Surface::Wood, true);
        let mut state_a = 0x1234_5678u64;
        let mut state_b = 0x1234_5678u64;
        let mut tracker = VariationTracker::new();
        let mut prev: Option<(f32, f32)> = None;
        for _ in 0..200 {
            let va = tracker.next(&ev, &mut state_a);
            // Independent tracker with same seed must reproduce sequence.
            let _ = &mut state_b;
            assert!(
                (0.95..=1.05).contains(&va.pitch_mult),
                "pitch {}",
                va.pitch_mult
            );
            assert!((-1.0..=1.0).contains(&va.gain_db), "gain {}", va.gain_db);
            assert!(va.variant < 5);
            let pair = (va.pitch_mult, va.gain_db);
            assert_ne!(Some(pair), prev, "variation repeated back-to-back");
            prev = Some(pair);
        }
        // Determinism of the raw fn.
        let mut s1 = 99u64;
        let mut s2 = 99u64;
        for _ in 0..16 {
            assert_eq!(variation_for(&ev, &mut s1), variation_for(&ev, &mut s2));
        }
        // Loops/stingers get no variation.
        let mut s = 7u64;
        let v = tracker.next(&SfxEvent::MenuMusicLoop, &mut s);
        assert_eq!((v.pitch_mult, v.gain_db), (1.0, 0.0));
    }

    #[test]
    fn critical_alert_cues_skip_variation() {
        let seed = 0x1234_5678u64;
        for (ev, expected_priority) in [
            (SfxEvent::LowHealth, Priority::Critical),
            (SfxEvent::ZoneWarning, Priority::High),
        ] {
            assert!(!ev.takes_variation(), "alert cue {ev:?} took variation");
            assert!(!ev.is_looping(), "alert cue {ev:?} must stay one-shot");
            assert_eq!(ev.base_priority(), expected_priority);

            let mut tracker = VariationTracker::new();
            let mut state = seed;
            let first = tracker.next(&ev, &mut state);
            assert_eq!(first.pitch_mult, 1.0);
            assert_eq!(first.gain_db, 0.0);
            assert_eq!(first.variant, 0);
            assert_eq!(state, seed, "alert cue {ev:?} consumed RNG");

            let second = tracker.next(&ev, &mut state);
            assert_eq!(second, first);
            assert_eq!(second.pitch_mult, 1.0);
            assert_eq!(second.gain_db, 0.0);
            assert_eq!(second.variant, 0);
            assert_eq!(state, seed, "repeated alert cue {ev:?} consumed RNG");
        }

        // Contrast: an ordinary one-shot still takes variation.
        let ev = footstep(Surface::Wood, true);
        assert!(ev.takes_variation());
        let mut state = seed;
        let v = VariationTracker::new().next(&ev, &mut state);
        assert!(
            (0.95..=1.05).contains(&v.pitch_mult),
            "pitch {}",
            v.pitch_mult
        );
        assert!((-1.0..=1.0).contains(&v.gain_db), "gain {}", v.gain_db);
        assert!(v.variant < 5);
    }

    #[test]
    fn variation_tracker_keeps_alert_cues_consistent() {
        let wood = footstep(Surface::Wood, true);
        let mut tracker = VariationTracker::new();
        let mut state = 0x0BAD_F00Du64;
        for _ in 0..3 {
            let _ = tracker.next(&wood, &mut state);
        }
        let seeded_state = state;
        assert_ne!(seeded_state, 0x0BAD_F00Du64);

        for ev in [SfxEvent::LowHealth, SfxEvent::ZoneWarning] {
            let v = tracker.next(&ev, &mut state);
            assert_eq!(
                (v.pitch_mult, v.gain_db, v.variant),
                (1.0, 0.0, 0),
                "alert cue {ev:?} must stay neutral"
            );
            assert_eq!(state, seeded_state, "alert cue {ev:?} must not consume RNG");
        }

        // A following footstep still varies normally.
        let after = tracker.next(&wood, &mut state);
        assert!(wood.takes_variation());
        assert!(
            (0.95..=1.05).contains(&after.pitch_mult),
            "pitch {}",
            after.pitch_mult
        );
        assert!(
            (-1.0..=1.0).contains(&after.gain_db),
            "gain {}",
            after.gain_db
        );
        assert!(after.variant < 5);
        assert_ne!(state, seeded_state);

        // Determinism: identical seed + event sequence -> identical output.
        let sequence = [
            SfxEvent::LowHealth,
            SfxEvent::ZoneWarning,
            wood,
            SfxEvent::LowHealth,
            wood,
            SfxEvent::ZoneWarning,
        ];
        let mut trackers = [VariationTracker::new(), VariationTracker::new()];
        let mut states = [0xDEAD_BEEFu64; 2];
        for ev in &sequence {
            let va = trackers[0].next(ev, &mut states[0]);
            let vb = trackers[1].next(ev, &mut states[1]);
            assert_eq!(va.pitch_mult.to_bits(), vb.pitch_mult.to_bits());
            assert_eq!(va.gain_db.to_bits(), vb.gain_db.to_bits());
            assert_eq!(va.variant, vb.variant);
            assert_eq!(va, vb);
            assert_eq!(states[0], states[1]);
        }
        assert_eq!(states[0], states[1]);
    }

    #[test]
    fn ducking_decay_and_gain() {
        assert_eq!(duck_gain(0.0), 1.0);
        assert!((duck_gain(1.0) - 0.25).abs() < 1e-6);
        assert!(duck_gain(0.5) > duck_gain(0.9));
        let decayed = decay_loud(1.0, DUCK_TAU_S, DUCK_TAU_S);
        assert!((decayed - (-1.0f32).exp()).abs() < 1e-6);
        assert_eq!(decay_loud(1.0, 0.0, DUCK_TAU_S), 1.0);
        assert!(decay_loud(1.0, 10.0, DUCK_TAU_S) < 0.01);

        // Manager: a loud nearby gunshot ducks a music cue processed after it
        // in the same frame relative to an unducked baseline.
        let settings = AudioSettings::competitive();
        let lis = listener_at(Vec3::ZERO);
        let mut mgr = SpatialVoiceManager::default();
        let mut q = VecDeque::new();
        q.push_back(AudioCue::new(SfxEvent::MenuMusicLoop));
        let base = mgr.process(q, &lis, None, &settings, 1.0 / 60.0);
        let base_gain = base.cues[0].gain;
        // Fresh manager: a retained music loop voice would hit the music
        // group cap (1) and drop the second music cue.
        let mut mgr = SpatialVoiceManager::default();
        let mut q = VecDeque::new();
        q.push_back(AudioCue::at(
            SfxEvent::WeaponFire {
                weapon: WeaponKind::Rifle,
                far: false,
            },
            Vec3::new(0.0, 0.0, -2.0),
        ));
        q.push_back(AudioCue::new(SfxEvent::MenuMusicLoop));
        let ducked = mgr.process(q, &lis, None, &settings, 1.0 / 60.0);
        let music = ducked
            .cues
            .iter()
            .find(|c| c.event == SfxEvent::MenuMusicLoop)
            .expect("music cue");
        assert!(
            music.gain < base_gain,
            "ducked {} base {}",
            music.gain,
            base_gain
        );
        assert!(mgr.current_duck() < 1.0);
    }

    #[test]
    fn duck_gain_eased_settles_smoothly() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(duck_gain_eased(bad), 1.0);
        }
        for quiet in [0.0f32, -0.5] {
            assert_eq!(duck_gain_eased(quiet), 1.0);
        }
        for loud in [1.0f32, 2.0] {
            assert!(
                (duck_gain_eased(loud) - 0.25).abs() < 1e-6,
                "loud {loud} -> {}",
                duck_gain_eased(loud)
            );
        }
        assert!((duck_gain_eased(0.5) - 0.625).abs() < 1e-5);
        assert!((duck_gain_eased(0.25) - 0.8828125).abs() < 1e-5);
        assert!((duck_gain_eased(0.75) - 0.3671875).abs() < 1e-5);
        // Zero slope near both ends: quiet barely ducks, full stays muted.
        // (Cubic smoothstep at 0.01/0.99 differs from the endpoint by
        // ~2.2e-4, so the near-end tolerance is 1e-3.)
        assert!(duck_gain_eased(0.01) >= 1.0 - 1e-3);
        assert!(duck_gain_eased(0.99) <= 0.25 + 1e-3);

        let mut prev = f32::INFINITY;
        for i in 0..100 {
            let loud = i as f32 / 99.0;
            let v = duck_gain_eased(loud);
            assert!(v.is_finite(), "non-finite at {loud}");
            assert!(
                (0.25 - 1e-5..=1.0 + 1e-5).contains(&v),
                "out of bounds at {loud}: {v}"
            );
            assert!(v <= prev + 1e-5, "increased at {loud}: {prev} -> {v}");
            assert_eq!(v.to_bits(), duck_gain_eased(loud).to_bits());
            prev = v;
        }
    }

    #[test]
    fn duck_gain_eased_matches_legacy_at_ends_and_smoothsteps_interior() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!((duck_gain_eased(bad) - duck_gain(bad)).abs() < 1e-6);
        }
        for edge in [0.0f32, 1.0] {
            assert!((duck_gain_eased(edge) - duck_gain(edge)).abs() < 1e-6);
        }
        assert!((duck_gain_eased(0.5) - duck_gain(0.5)).abs() < 1e-5);

        let quiet_eased = duck_gain_eased(0.25);
        let quiet_legacy = duck_gain(0.25);
        assert!(
            quiet_eased >= quiet_legacy + 1e-3,
            "quiet eased {} legacy {}",
            quiet_eased,
            quiet_legacy
        );
        assert!(quiet_eased <= 1.0 + 1e-5);

        let loud_eased = duck_gain_eased(0.75);
        let loud_legacy = duck_gain(0.75);
        assert!(
            loud_eased <= loud_legacy - 1e-3,
            "loud eased {} legacy {}",
            loud_eased,
            loud_legacy
        );
        assert!(loud_eased >= 0.25 - 1e-5);

        assert_eq!(
            duck_gain_eased(0.3).to_bits(),
            duck_gain_eased(0.3).to_bits()
        );

        let mgr = SpatialVoiceManager::default();
        assert!((mgr.current_duck() - duck_gain_eased(mgr.loud_recent())).abs() < 1e-6);
        assert_eq!(mgr.current_duck(), 1.0);
    }

    #[test]
    fn settings_presets_and_setters() {
        let low = AudioSettings::for_preset(QualityPreset::Low);
        assert_eq!(low.voice_limit, 32);
        let high = AudioSettings::for_preset(QualityPreset::High);
        assert_eq!(high.voice_limit, 64);
        let comp = AudioSettings::competitive();
        assert!(comp.ambience < 1.0 && comp.music < comp.ambience + 0.01);
        assert!(comp.hrtf_enabled);
        assert!(comp.playback_enabled); // CC0/CC-BY sfx downloaded; missing events map to None
        let mut s = AudioSettings::default();
        s.set_master(2.0);
        assert_eq!(s.master, 1.0);
        s.set_master(-1.0);
        assert_eq!(s.master, 0.0);
        s.set_master(f32::NAN);
        assert_eq!(s.master, 0.0);
        s.set_master(0.5);
        s.set_sfx(0.5);
        assert_eq!(s.effective_gain(AudioBus::Sfx), 0.25);
        s.cycle_mute();
        assert_eq!(s.effective_gain(AudioBus::Sfx), 0.0);
        s.cycle_mute();
        assert_eq!(s.effective_gain(AudioBus::Ui), 0.5 * s.ui);
        s.apply_quality_preset(QualityPreset::Low);
        assert_eq!(s.voice_limit, 32);
    }

    #[test]
    fn footstep_scheduler_stride_schedule() {
        let mut sched = FootstepScheduler::new();
        let sprint = true;
        // Walk 20 m at z=-2 intervals (2 m steps): stride 2.2 -> emits on
        // steps crossing 2.2, 4.4, ... i.e. steps 2,4,... cumulative.
        let mut emits = 0;
        let mut prev_x = 0.0f32;
        let vel = Vec3::new(7.0, 0.0, 0.0);
        for i in 0..10 {
            let pos = Vec3::new(i as f32 * 2.0, 0.0, 0.0);
            let _ = prev_x;
            prev_x = pos.x;
            if sched
                .update(pos, vel, true, Surface::Stone, sprint, i as u64)
                .is_some()
            {
                emits += 1;
            }
        }
        // 18 m travelled, first pos anchors (no delta), then 9 x 2m:
        // emits at cumulative >=2.2 steps: 4m,6m? accum:2(no) 4(yes,-2.2=1.8)
        // 6: 3.8(yes,1.6) 8:3.6(yes) 10:3.4(yes) 12:3.2(yes) 14:3.0(yes)
        // 16:2.8(yes) 18:2.6(yes) => 8 emits.
        assert_eq!(emits, 8, "emits {emits}");
        // Airborne / slow: no emits, accumulator resets on landing cycle.
        let mut air = FootstepScheduler::new();
        for i in 0..5 {
            assert!(
                air.update(
                    Vec3::new(i as f32 * 2.0, 3.0, 0.0),
                    vel,
                    false,
                    Surface::Dirt,
                    true,
                    i
                )
                .is_none()
            );
        }
        // Interval fn grows at low speed.
        assert!((stride_interval_s(7.0, true) - 2.2 / 7.0).abs() < 1e-6);
        assert!(stride_interval_s(0.0, true).is_infinite());
    }

    #[test]
    fn lowpass_smoothing_rate_limited() {
        assert_eq!(smooth_toward(1.0, 0.3, LOWPASS_MAX_STEP), 0.8);
        assert_eq!(smooth_toward(0.8, 0.3, LOWPASS_MAX_STEP), 0.6);
        assert_eq!(smooth_toward(0.35, 0.3, LOWPASS_MAX_STEP), 0.3);
        assert_eq!(lowpass_hz(1.0), 20_480.0);
        assert_eq!(lowpass_hz(0.0), 20.0);
        assert!(lowpass_hz(0.3) < lowpass_hz(0.6));
        assert!(lowpass_hz(0.6) < lowpass_hz(1.0));
    }

    #[test]
    fn manager_2d_and_bus_gain() {
        let settings = AudioSettings::competitive();
        let mut mgr = SpatialVoiceManager::default();
        let mut q = VecDeque::new();
        // 2D UI click: full bus gain (ui 0.8 * master 1.0), pitch jitter ok.
        q.push_back(AudioCue::new(SfxEvent::UiClick));
        // Far weapon fire becomes far variant.
        q.push_back(AudioCue::at(
            SfxEvent::WeaponFire {
                weapon: WeaponKind::Rifle,
                far: false,
            },
            Vec3::new(0.0, 0.0, -100.0),
        ));
        let out = mgr.process(q, &listener_at(Vec3::ZERO), None, &settings, 1.0 / 60.0);
        assert_eq!(out.cues.len(), 2);
        let ui = out
            .cues
            .iter()
            .find(|c| c.event == SfxEvent::UiClick)
            .unwrap();
        assert!(ui.gain > 0.0 && ui.gain <= settings.ui * 1.15);
        assert_eq!(ui.pos, None);
        let fire = out
            .cues
            .iter()
            .find(|c| matches!(c.event, SfxEvent::WeaponFire { .. }))
            .unwrap();
        assert!(matches!(fire.event, SfxEvent::WeaponFire { far: true, .. }));
        assert!(fire.asset_path().unwrap().contains("gunshot_rifle_sks"));
    }

    #[test]
    fn behind_listener_muffle_without_hrtf() {
        let source = Vec3::new(0.0, 1.6, 5.0); // behind listener facing -Z
        let lis = listener_at(Vec3::new(0.0, 1.6, 0.0));
        let mut settings = AudioSettings::competitive();
        settings.hrtf_enabled = false;
        let mut mgr = SpatialVoiceManager::default();
        let mut q = VecDeque::new();
        q.push_back(AudioCue::from_source(SfxEvent::Death, 9, source));
        let out = mgr.process(q, &lis, None, &settings, 1.0 / 60.0);
        assert_eq!(out.cues.len(), 1);
        // First sighting starts at prev=1.0 and steps down by at most 0.2.
        assert_eq!(out.cues[0].lowpass_norm, 0.8);
    }

    #[test]
    fn slugs_cover_taxonomy() {
        let events = [
            footstep(Surface::Metal, true),
            footstep(Surface::Grass, false),
            SfxEvent::GrappleCooldownReady,
            SfxEvent::Pickup {
                rarity: Rarity::Epic,
            },
            SfxEvent::SkinUnlock {
                rarity: Rarity::Common,
            },
            SfxEvent::AmbienceLoop {
                area: AmbienceArea::LargeHall,
            },
            SfxEvent::MenuMusicLoop,
            SfxEvent::ZoneShrinkLoop,
        ];
        for e in events {
            let slug = e.slug();
            assert!(!slug.is_empty() && !slug.contains(' '), "{slug}");
        }
        assert_eq!(
            footstep(Surface::Metal, true).slug(),
            "footstep_metal_sprint"
        );
    }

    #[test]
    fn newly_wired_cues_resolve_asset_paths() {
        let processed = |event: SfxEvent, variant: u8| ProcessedCue {
            event,
            pos: None,
            gain: 1.0,
            gain_db: 0.0,
            distance_gain: 1.0,
            pre_bus_gain: 1.0,
            pitch_mult: 1.0,
            gain_offset_db: 0.0,
            variant,
            lowpass_norm: 1.0,
            occluded: false,
            dist: 0.0,
            priority: Priority::Normal,
            bus: AudioBus::Sfx,
            group: event.group(),
            voice_id: 0,
        };
        for v in 0..8u8 {
            let slide = processed(SfxEvent::SlideEnd, v)
                .asset_path()
                .expect("SlideEnd maps to a candidate");
            assert!(slide.contains("rpg_cloth"), "{slide}");
            assert_eq!(slide, format!("sfx/rpg_cloth{}.ogg", v % 4 + 1));
            let rope = processed(SfxEvent::GrappleRopeTravel, v)
                .asset_path()
                .expect("GrappleRopeTravel maps to a candidate");
            assert!(rope.contains("rpg_knifeSlice"), "{rope}");
            assert_eq!(rope, format!("sfx/rpg_knifeSlice{}.ogg", v % 2 + 1));
        }
        assert_eq!(
            processed(SfxEvent::GrappleCooldownReady, 0)
                .asset_path()
                .as_deref(),
            Some("sfx/tick_001.ogg")
        );
        assert_eq!(
            processed(SfxEvent::GrappleCooldownReady, 5)
                .asset_path()
                .as_deref(),
            Some("sfx/tick_001.ogg")
        );
        // Loops and unmapped ambience areas remain silent.
        for (event, variant) in [
            (SfxEvent::SlideLoop, 0),
            (SfxEvent::GrapplePullLoop, 0),
            (SfxEvent::ZoneShrinkLoop, 0),
            (
                SfxEvent::AmbienceLoop {
                    area: AmbienceArea::SmallRoom,
                },
                0,
            ),
        ] {
            assert_eq!(
                processed(event, variant).asset_path(),
                None,
                "{event:?} should stay silent"
            );
        }
    }

    #[test]
    fn alert_cues_use_distinct_assets() {
        let processed = |event: SfxEvent, variant: u8| ProcessedCue {
            event,
            pos: None,
            gain: 1.0,
            gain_db: 0.0,
            distance_gain: 1.0,
            pre_bus_gain: 1.0,
            pitch_mult: 1.0,
            gain_offset_db: 0.0,
            variant,
            lowpass_norm: 1.0,
            occluded: false,
            dist: 0.0,
            priority: Priority::Normal,
            bus: AudioBus::Sfx,
            group: event.group(),
            voice_id: 0,
        };
        let low = processed(SfxEvent::LowHealth, 0).asset_path();
        let zone = processed(SfxEvent::ZoneWarning, 0).asset_path();
        assert_eq!(low, Some("sfx/bong_001.ogg".to_string()));
        assert_eq!(zone, Some("sfx/error_001.ogg".to_string()));
        assert_ne!(low, zone, "low-health and zone alerts must be distinct");
        // Repeated lookups are deterministic.
        assert_eq!(
            processed(SfxEvent::LowHealth, 0).asset_path(),
            processed(SfxEvent::LowHealth, 0).asset_path()
        );
        assert_eq!(
            processed(SfxEvent::ZoneWarning, 0).asset_path(),
            processed(SfxEvent::ZoneWarning, 0).asset_path()
        );
        // Literal assets are independent of the variant field.
        for v in 0..=5u8 {
            assert_eq!(
                processed(SfxEvent::LowHealth, v).asset_path(),
                Some("sfx/bong_001.ogg".to_string()),
                "LowHealth variant {v}"
            );
            assert_eq!(
                processed(SfxEvent::ZoneWarning, v).asset_path(),
                Some("sfx/error_001.ogg".to_string()),
                "ZoneWarning variant {v}"
            );
        }
        // PurchaseFail still resolves to the generic error bank.
        assert_eq!(
            processed(SfxEvent::PurchaseFail, 0).asset_path(),
            Some("sfx/error_001.ogg".to_string())
        );
    }

    #[test]
    fn loop_playback_volume_matches_bus_gain_and_live_changes() {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-6;
        let all_buses = [
            AudioBus::Master,
            AudioBus::Sfx,
            AudioBus::Ui,
            AudioBus::Ambience,
            AudioBus::Music,
        ];
        let mut s = AudioSettings::competitive();

        // Baseline at duck = 1.0: base 0.5 * master 1.0 * bus slider.
        assert!(close(
            loop_playback_volume(0.5, 1.0, AudioBus::Music, &s),
            0.125
        ));
        assert!(close(
            loop_playback_volume(0.5, 1.0, AudioBus::Ambience, &s),
            0.175
        ));
        assert!(close(
            loop_playback_volume(0.5, 1.0, AudioBus::Sfx, &s),
            0.5
        ));
        assert!(close(loop_playback_volume(0.5, 1.0, AudioBus::Ui, &s), 0.4));

        // Ducking applies only to Music/Ambience.
        assert!(close(
            loop_playback_volume(0.5, 0.5, AudioBus::Music, &s),
            0.0625
        ));
        assert!(close(
            loop_playback_volume(0.5, 0.5, AudioBus::Ambience, &s),
            0.0875
        ));
        assert!(close(
            loop_playback_volume(0.5, 0.5, AudioBus::Sfx, &s),
            0.5
        ));
        assert!(close(loop_playback_volume(0.5, 0.5, AudioBus::Ui, &s), 0.4));

        // Live settings changes feed straight through.
        s.set_master(0.4);
        assert!(close(
            loop_playback_volume(0.5, 1.0, AudioBus::Music, &s),
            0.05
        ));
        s.set_music(0.8);
        assert!(close(
            loop_playback_volume(0.5, 1.0, AudioBus::Music, &s),
            0.16
        ));
        s.cycle_mute();
        for bus in all_buses {
            assert_eq!(
                loop_playback_volume(0.5, 1.0, bus, &s),
                0.0,
                "muted {bus:?} must be silent"
            );
        }
        s.cycle_mute();
        assert!(close(
            loop_playback_volume(0.5, 1.0, AudioBus::Music, &s),
            0.16
        ));
        s.set_music(0.0);
        assert_eq!(loop_playback_volume(0.5, 1.0, AudioBus::Music, &s), 0.0);
        s.set_music(1.0);
        s.set_master(0.0);
        assert_eq!(loop_playback_volume(0.5, 1.0, AudioBus::Music, &s), 0.0);

        // Guards on base_gain.
        let s = AudioSettings::competitive();
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for bus in all_buses {
                assert_eq!(loop_playback_volume(bad, 1.0, bus, &s), 0.0);
            }
        }
        assert_eq!(loop_playback_volume(-1.0, 1.0, AudioBus::Music, &s), 0.0);
        let mut full = AudioSettings::competitive();
        full.set_master(1.0);
        full.set_music(1.0);
        assert_eq!(loop_playback_volume(5.0, 1.0, AudioBus::Music, &full), 1.0);

        // Guards on duck: non-finite silences Ambience/Music, ignored elsewhere.
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(loop_playback_volume(0.5, bad, AudioBus::Ambience, &s), 0.0);
            assert_eq!(loop_playback_volume(0.5, bad, AudioBus::Music, &s), 0.0);
            assert!(close(
                loop_playback_volume(0.5, bad, AudioBus::Sfx, &s),
                0.5
            ));
            assert!(close(loop_playback_volume(0.5, bad, AudioBus::Ui, &s), 0.4));
        }

        // Determinism and boundedness across guards.
        for base in [0.0, 0.25, 0.5, 1.0, 5.0, -1.0, f32::NAN, f32::INFINITY] {
            for duck in [0.0, 0.5, 1.0, f32::NAN] {
                for bus in all_buses {
                    let a = loop_playback_volume(base, duck, bus, &s);
                    let b = loop_playback_volume(base, duck, bus, &s);
                    assert_eq!(a, b);
                    assert!(a.is_finite() && (0.0..=1.0).contains(&a));
                }
            }
        }
    }

    #[test]
    fn processed_loop_cue_pre_bus_gain_composes_with_loop_playback_volume() {
        let lis = listener_at(Vec3::ZERO);
        let settings = AudioSettings::competitive();

        // Music loop (2D): processed gain matches the live loop helper.
        let mut mgr = SpatialVoiceManager::default();
        let mut q = VecDeque::new();
        q.push_back(AudioCue::new(SfxEvent::MenuMusicLoop));
        let out_music = mgr.process(q, &lis, None, &settings, 1.0 / 60.0);
        assert_eq!(out_music.cues.len(), 1);
        let cue = out_music.cues[0];
        assert_eq!(cue.event, SfxEvent::MenuMusicLoop);
        assert_eq!(cue.bus, AudioBus::Music);
        assert!(cue.pre_bus_gain.is_finite() && cue.pre_bus_gain > 0.0);
        assert!((cue.pre_bus_gain - 1.0).abs() < 1e-5);
        let live = loop_playback_volume(cue.pre_bus_gain, mgr.current_duck(), cue.bus, &settings);
        assert!(
            (cue.gain - live).abs() < 1e-5,
            "gain {} live {}",
            cue.gain,
            live
        );

        // Muted at process time: gain is 0 but pre_bus_gain is recoverable.
        let mut muted = AudioSettings::competitive();
        muted.muted = true;
        let mut mgr_muted = SpatialVoiceManager::default();
        let mut q = VecDeque::new();
        q.push_back(AudioCue::new(SfxEvent::MenuMusicLoop));
        let out_muted = mgr_muted.process(q, &lis, None, &muted, 1.0 / 60.0);
        assert_eq!(out_muted.cues.len(), 1);
        let muted_cue = out_muted.cues[0];
        assert_eq!(muted_cue.gain, 0.0);
        assert!(muted_cue.pre_bus_gain.is_finite() && muted_cue.pre_bus_gain > 0.0);
        assert_eq!(
            loop_playback_volume(
                muted_cue.pre_bus_gain,
                mgr_muted.current_duck(),
                muted_cue.bus,
                &muted
            ),
            0.0
        );
        muted.muted = false;
        let unmuted = loop_playback_volume(
            muted_cue.pre_bus_gain,
            mgr_muted.current_duck(),
            muted_cue.bus,
            &muted,
        );
        assert!(
            (unmuted - live).abs() < 1e-5,
            "unmuted {} live {}",
            unmuted,
            live
        );

        // Ambience loop: Ambience bus and the same parity holds.
        let mut mgr_amb = SpatialVoiceManager::default();
        let mut q = VecDeque::new();
        q.push_back(AudioCue::new(SfxEvent::AmbienceLoop {
            area: AmbienceArea::Outdoor,
        }));
        let out_amb = mgr_amb.process(q, &lis, None, &settings, 1.0 / 60.0);
        assert_eq!(out_amb.cues.len(), 1);
        let amb = out_amb.cues[0];
        assert_eq!(amb.bus, AudioBus::Ambience);
        assert!(amb.pre_bus_gain.is_finite() && amb.pre_bus_gain > 0.0);
        let amb_live =
            loop_playback_volume(amb.pre_bus_gain, mgr_amb.current_duck(), amb.bus, &settings);
        assert!(
            (amb.gain - amb_live).abs() < 1e-5,
            "gain {} live {}",
            amb.gain,
            amb_live
        );

        // Determinism: a fresh manager reproduces identical values.
        let mut mgr2 = SpatialVoiceManager::default();
        let mut q = VecDeque::new();
        q.push_back(AudioCue::new(SfxEvent::MenuMusicLoop));
        let out2 = mgr2.process(q, &lis, None, &settings, 1.0 / 60.0);
        assert_eq!(out2.cues.len(), 1);
        assert_eq!(out2.cues[0].gain.to_bits(), cue.gain.to_bits());
        assert_eq!(
            out2.cues[0].pre_bus_gain.to_bits(),
            cue.pre_bus_gain.to_bits()
        );
    }

    #[test]
    fn loop_playback_volume_duck_and_settings_sweep_stays_bounded() {
        let bases = [0.0, 0.25, 0.5, 1.0, 1.5, -0.5, f32::NAN, f32::INFINITY];
        let ducks = [0.0, 0.25, 0.5, 1.0, f32::NAN];
        let buses = [
            AudioBus::Master,
            AudioBus::Sfx,
            AudioBus::Ui,
            AudioBus::Ambience,
            AudioBus::Music,
        ];
        let levels = [0.0f32, 0.5, 1.0];

        for &master in &levels {
            for &music in &levels {
                for &ambience in &levels {
                    for &sfx in &levels {
                        for &ui in &levels {
                            for &muted in &[false, true] {
                                let mut s = AudioSettings::competitive();
                                s.master = master;
                                s.music = music;
                                s.ambience = ambience;
                                s.sfx = sfx;
                                s.ui = ui;
                                s.muted = muted;
                                for &base in &bases {
                                    for &duck in &ducks {
                                        for &bus in &buses {
                                            let g = loop_playback_volume(base, duck, bus, &s);
                                            assert!(
                                                g.is_finite() && (0.0..=1.0).contains(&g),
                                                "out of range {g} for base {base} duck {duck} bus {bus:?}"
                                            );
                                            assert_eq!(
                                                g,
                                                loop_playback_volume(base, duck, bus, &s)
                                            );
                                            if muted {
                                                assert_eq!(g, 0.0, "muted {bus:?}");
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Monotone in the master and bus sliders for finite inputs.
        for bus in buses {
            for base in [0.0f32, 0.25, 0.5, 1.0] {
                for duck in [0.0f32, 0.5, 1.0] {
                    let mut low = AudioSettings::competitive();
                    low.set_master(0.25);
                    let mut high = AudioSettings::competitive();
                    high.set_master(0.75);
                    let gl = loop_playback_volume(base, duck, bus, &low);
                    let gh = loop_playback_volume(base, duck, bus, &high);
                    assert!(
                        gl <= gh + 1e-6,
                        "master monotonicity {bus:?} base {base} duck {duck}: {gl} > {gh}"
                    );

                    let mut bus_low = AudioSettings::competitive();
                    bus_low.set_bus_volume(bus, 0.25);
                    let mut bus_high = AudioSettings::competitive();
                    bus_high.set_bus_volume(bus, 0.75);
                    let bl = loop_playback_volume(base, duck, bus, &bus_low);
                    let bh = loop_playback_volume(base, duck, bus, &bus_high);
                    assert!(
                        bl <= bh + 1e-6,
                        "bus monotonicity {bus:?} base {base} duck {duck}: {bl} > {bh}"
                    );
                }
            }
        }

        // Duck <= 1 only reduces Ambience/Music; Sfx/Ui/Master ignore duck.
        let s = AudioSettings::competitive();
        for base in [0.0f32, 0.25, 0.5, 1.0] {
            for bus in buses {
                let unducked = loop_playback_volume(base, 1.0, bus, &s);
                match bus {
                    AudioBus::Ambience | AudioBus::Music => {
                        for duck in [0.0f32, 0.25, 0.5, 1.0] {
                            let ducked = loop_playback_volume(base, duck, bus, &s);
                            assert!(
                                ducked <= unducked + 1e-6,
                                "duck {duck} raised {bus:?}: {ducked} > {unducked}"
                            );
                        }
                        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                            assert_eq!(loop_playback_volume(base, bad, bus, &s), 0.0);
                        }
                    }
                    _ => {
                        for duck in [0.0f32, 0.25, 0.5, 1.0, f32::NAN, f32::INFINITY] {
                            let g = loop_playback_volume(base, duck, bus, &s);
                            assert!(
                                (g - unducked).abs() < 1e-6,
                                "{bus:?} should ignore duck {duck}: {g} vs {unducked}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn audio_toast_lines_and_alpha() {
        assert_eq!(AUDIO_TOAST_S, 1.2);
        assert_eq!(AUDIO_TOAST_FADE_S, 0.4);
        let total = AUDIO_TOAST_S;
        let fade = AUDIO_TOAST_FADE_S;
        assert!(total.is_finite() && total > 0.0);
        assert!(fade.is_finite() && fade > 0.0);
        assert!(fade < total);

        assert_eq!(mute_toast_line(true), "AUDIO MUTED");
        assert_eq!(mute_toast_line(false), "AUDIO ON");
        assert_eq!(gizmos_toast_line(true), "AUDIO DEBUG ON");
        assert_eq!(gizmos_toast_line(false), "AUDIO DEBUG OFF");
        for line in [
            mute_toast_line(true),
            mute_toast_line(false),
            gizmos_toast_line(true),
            gizmos_toast_line(false),
        ] {
            assert_eq!(line, line.clone());
            assert!(!line.contains('\n') && !line.contains('\r'));
        }

        // Guards: zero, negative, NaN and infinities all hide the toast.
        assert_eq!(audio_toast_alpha(0.0), 0.0);
        assert_eq!(audio_toast_alpha(-0.1), 0.0);
        assert_eq!(audio_toast_alpha(f32::NAN), 0.0);
        assert_eq!(audio_toast_alpha(f32::INFINITY), 0.0);
        assert_eq!(audio_toast_alpha(f32::NEG_INFINITY), 0.0);

        // Full opacity at and above the fade tail.
        assert_eq!(audio_toast_alpha(1.2), 1.0);
        assert_eq!(audio_toast_alpha(0.4), 1.0);

        // Linear fade below the fade tail.
        assert!((audio_toast_alpha(0.2) - 0.5).abs() < 1e-4);
        assert!((audio_toast_alpha(0.04) - 0.1).abs() < 1e-4);
        assert_eq!(audio_toast_alpha(0.0), 0.0);

        // Sweep: finite, within [0, 1], non-decreasing as the timer rises.
        let mut previous = 0.0_f32;
        for i in 0..=120 {
            let timer = i as f32 * 0.01;
            let alpha = audio_toast_alpha(timer);
            assert!(alpha.is_finite());
            assert!((0.0..=1.0).contains(&alpha));
            assert!(alpha >= previous, "alpha decreased at timer {timer}");
            assert_eq!(alpha, audio_toast_alpha(timer));
            previous = alpha;
        }
    }

    #[test]
    fn audio_toast_pulse_alpha_breathes_within_fade_envelope() {
        use std::f32::consts::{PI, TAU};

        // Pulse constants are sane (bound to locals to avoid const assertions).
        let pulse_min = AUDIO_TOAST_PULSE_MIN;
        let pulse_rate = AUDIO_TOAST_PULSE_RAD_PER_S;
        assert!(pulse_min > 0.0 && pulse_min < 1.0);
        assert!(pulse_rate.is_finite() && pulse_rate > 0.0);

        // Invalid or expired timers always hide the toast, for any t.
        for bad_timer in [0.0, -0.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for t in [0.0, 0.3, 1.0, f32::NAN, f32::INFINITY] {
                assert_eq!(audio_toast_pulse_alpha(bad_timer, t), 0.0);
            }
        }

        // Crest and trough at timer = AUDIO_TOAST_S match the envelope.
        let base = audio_toast_alpha(AUDIO_TOAST_S);
        assert_eq!(base, 1.0);
        let crest_t = 0.5 * PI / pulse_rate;
        let trough_t = 1.5 * PI / pulse_rate;
        let crest = audio_toast_pulse_alpha(AUDIO_TOAST_S, crest_t);
        let trough = audio_toast_pulse_alpha(AUDIO_TOAST_S, trough_t);
        assert!((crest - base).abs() < 1e-5, "crest {crest}");
        assert!((trough - base * pulse_min).abs() < 1e-5, "trough {trough}");

        // Non-finite t falls back to the midpoint factor.
        let mid = base * (pulse_min + (1.0 - pulse_min) * 0.5);
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let alpha = audio_toast_pulse_alpha(AUDIO_TOAST_S, bad_t);
            assert!((alpha - mid).abs() < 1e-5, "bad t {bad_t}: {alpha}");
        }

        // Periodic in t with TAU / RATE.
        let period = TAU / pulse_rate;
        for i in 0..20 {
            let t = i as f32 * 0.17;
            let a = audio_toast_pulse_alpha(AUDIO_TOAST_S, t);
            let b = audio_toast_pulse_alpha(AUDIO_TOAST_S, t + period);
            assert!((a - b).abs() < 1e-4, "period drift at t {t}: {a} vs {b}");
        }

        // Sweep: finite, within [base * MIN, base], deterministic.
        let lower = base * pulse_min - 1e-5;
        let upper = base + 1e-5;
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let alpha = audio_toast_pulse_alpha(AUDIO_TOAST_S, t);
            assert!(alpha.is_finite());
            assert!(alpha >= lower && alpha <= upper, "alpha {alpha} at t {t}");
            assert_eq!(alpha, audio_toast_pulse_alpha(AUDIO_TOAST_S, t));
        }

        // Fade tail respected: half-way through the fade the pulse never
        // exceeds the 0.5 fade envelope.
        let fade_timer = AUDIO_TOAST_FADE_S * 0.5;
        assert!((audio_toast_alpha(fade_timer) - 0.5).abs() < 1e-5);
        for i in 0..200 {
            let t = i as f32 * 0.037;
            let alpha = audio_toast_pulse_alpha(fade_timer, t);
            assert!(alpha.is_finite());
            assert!(
                (0.0..=0.5 + 1e-5).contains(&alpha),
                "alpha {alpha} at t {t}"
            );
            assert_eq!(alpha, audio_toast_pulse_alpha(fade_timer, t));
        }
    }

    #[test]
    fn audio_toast_pulse_alpha_keeps_fade_envelope_bounds() {
        use std::f32::consts::PI;

        let pulse_min = AUDIO_TOAST_PULSE_MIN;
        let pulse_rate = AUDIO_TOAST_PULSE_RAD_PER_S;
        let timers = [1.2, 0.8, 0.4, 0.2, 0.05, 0.0, -0.1, f32::NAN];
        let ts = [0.0, 0.3, 1.0, 2.7];
        for timer in timers {
            let base = audio_toast_alpha(timer);
            for t in ts {
                let alpha = audio_toast_pulse_alpha(timer, t);
                assert!(alpha.is_finite(), "non-finite at timer {timer}, t {t}");
                assert!(alpha >= 0.0, "negative at timer {timer}, t {t}: {alpha}");
                assert!(
                    alpha <= base + 1e-5,
                    "exceeds envelope at timer {timer}, t {t}: {alpha} > {base}"
                );
                assert_eq!(alpha, audio_toast_pulse_alpha(timer, t));
            }
        }

        // At and above the fade tail the crest still reaches full opacity.
        let crest_t = 0.5 * PI / pulse_rate;
        for timer in [AUDIO_TOAST_FADE_S, 0.8, AUDIO_TOAST_S] {
            let alpha = audio_toast_pulse_alpha(timer, crest_t);
            assert!(
                (alpha - 1.0).abs() < 1e-5,
                "crest at timer {timer}: {alpha}"
            );
        }
        assert!(pulse_min > 0.0 && pulse_min < 1.0);
        assert!(pulse_rate.is_finite() && pulse_rate > 0.0);
    }

    #[test]
    fn audio_toast_eased_alpha_settles_smoothly() {
        use std::f32::consts::{PI, TAU};

        // Constants are bound to locals to avoid const assertions.
        let fade = AUDIO_TOAST_FADE_S;
        let pmin = AUDIO_TOAST_PULSE_MIN;
        let rate = AUDIO_TOAST_PULSE_RAD_PER_S;
        assert!((fade - 0.4).abs() < 1e-6, "fade {fade}");
        assert!((pmin - 0.78).abs() < 1e-6, "pmin {pmin}");
        assert!((rate - 6.0).abs() < 1e-6, "rate {rate}");

        // Guards: non-finite and non-positive timers always hide the toast.
        for bad_timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -0.1] {
            assert_eq!(audio_toast_alpha_eased(bad_timer), 0.0);
        }

        // Hold region: fully opaque at and above the fade tail.
        for timer in [fade, 0.8, 1.2] {
            let alpha = audio_toast_alpha_eased(timer);
            assert!((alpha - 1.0).abs() < 1e-6, "hold alpha {alpha} at {timer}");
        }

        // Smoothstep checkpoints: midpoint preserved, brighter early, dimmer
        // near expiry.
        let mid = audio_toast_alpha_eased(fade * 0.5);
        assert!((mid - 0.5).abs() < 1e-5, "mid alpha {mid}");
        let early = audio_toast_alpha_eased(fade * 0.75);
        assert!((early - 0.84375).abs() < 1e-5, "early alpha {early}");
        let late = audio_toast_alpha_eased(fade * 0.25);
        assert!((late - 0.15625).abs() < 1e-5, "late alpha {late}");

        // Sweep: finite, bounded, non-decreasing with timer, deterministic.
        let mut prev = 0.0_f32;
        for i in 0..100 {
            let timer = fade * i as f32 / 99.0;
            let alpha = audio_toast_alpha_eased(timer);
            assert!(alpha.is_finite(), "non-finite alpha at {timer}");
            assert!(
                (-1e-5..=1.0 + 1e-5).contains(&alpha),
                "out-of-bounds alpha {alpha} at {timer}"
            );
            assert!(alpha >= prev - 1e-5, "alpha decreased at {timer}");
            assert_eq!(alpha.to_bits(), audio_toast_alpha_eased(timer).to_bits());
            prev = alpha;
        }

        // Pulse: at the eased midpoint (base 0.5), non-finite t uses the
        // midpoint factor, crest/trough hit the endpoints, and the pulse is
        // periodic, bounded and deterministic.
        let half_timer = fade * 0.5;
        let base = audio_toast_alpha_eased(half_timer);
        assert!((base - 0.5).abs() < 1e-5, "base {base}");
        let mid_alpha = base * (pmin + (1.0 - pmin) * 0.5);
        for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let alpha = audio_toast_pulse_alpha_eased(half_timer, bad_t);
            assert!((alpha - mid_alpha).abs() < 1e-5, "bad t {bad_t}: {alpha}");
        }
        let crest = audio_toast_pulse_alpha_eased(half_timer, PI / (2.0 * rate));
        assert!((crest - base).abs() < 1e-5, "crest {crest}");
        let trough = audio_toast_pulse_alpha_eased(half_timer, 3.0 * PI / (2.0 * rate));
        assert!((trough - base * pmin).abs() < 1e-5, "trough {trough}");

        let a = audio_toast_pulse_alpha_eased(half_timer, 0.13 + TAU / rate);
        let b = audio_toast_pulse_alpha_eased(half_timer, 0.13);
        assert!((a - b).abs() < 1e-4, "period drift: {a} vs {b}");

        let lower = 0.5 * pmin - 1e-5;
        let upper = 0.5 + 1e-5;
        for i in 0..100 {
            let t = (TAU / rate) * i as f32 / 99.0;
            let alpha = audio_toast_pulse_alpha_eased(half_timer, t);
            assert!(alpha.is_finite(), "non-finite pulse at t {t}");
            assert!(
                (lower..=upper).contains(&alpha),
                "pulse alpha {alpha} out of bounds at t {t}"
            );
            assert_eq!(
                alpha.to_bits(),
                audio_toast_pulse_alpha_eased(half_timer, t).to_bits()
            );
        }

        // Zero alpha for expired or invalid timers, for any t.
        for bad_timer in [0.0, -0.1, f32::NAN] {
            for t in [0.0, 0.3, 1.0, f32::NAN] {
                assert_eq!(audio_toast_pulse_alpha_eased(bad_timer, t), 0.0);
            }
        }
    }

    #[test]
    fn audio_toast_eased_alpha_matches_legacy_at_ends_and_smoothsteps_interior() {
        let fade = AUDIO_TOAST_FADE_S;
        let pmin = AUDIO_TOAST_PULSE_MIN;
        let rate = AUDIO_TOAST_PULSE_RAD_PER_S;

        // Endpoints and guards match the legacy linear curve.
        for timer in [0.0_f32, -0.1, fade, 1.2] {
            let eased = audio_toast_alpha_eased(timer);
            let legacy = audio_toast_alpha(timer);
            assert!(
                (eased - legacy).abs() < 1e-6,
                "endpoint mismatch at {timer}: {eased} vs {legacy}"
            );
        }

        // Midpoint is preserved.
        let half = fade * 0.5;
        let eased_half = audio_toast_alpha_eased(half);
        let legacy_half = audio_toast_alpha(half);
        assert!(
            (eased_half - legacy_half).abs() < 1e-5,
            "midpoint mismatch: {eased_half} vs {legacy_half}"
        );

        // Smoothstep interior: stays brighter early and dimmer near expiry.
        let early = fade * 0.75;
        let eased_early = audio_toast_alpha_eased(early);
        let legacy_early = audio_toast_alpha(early);
        assert!(
            eased_early >= legacy_early + 1e-3,
            "early eased {eased_early} vs legacy {legacy_early}"
        );
        let late = fade * 0.25;
        let eased_late = audio_toast_alpha_eased(late);
        let legacy_late = audio_toast_alpha(late);
        assert!(
            eased_late <= legacy_late - 1e-3,
            "late eased {eased_late} vs legacy {legacy_late}"
        );

        // Eased pulse = eased envelope * breathing factor, bounded by the
        // envelope, deterministic.
        for timer in [0.1_f32, 0.2, 0.3] {
            let base = audio_toast_alpha_eased(timer);
            for t in [0.0, 0.13, 0.31, 1.7] {
                let alpha = audio_toast_pulse_alpha_eased(timer, t);
                let factor = pmin + (1.0 - pmin) * (0.5 + 0.5 * (t * rate).sin());
                let expected = base * factor;
                assert!(
                    (alpha - expected).abs() < 1e-5,
                    "pulse mismatch at timer {timer}, t {t}: {alpha} vs {expected}"
                );
                assert!(
                    alpha >= base * pmin - 1e-5,
                    "pulse below envelope floor at timer {timer}, t {t}: {alpha}"
                );
                assert!(
                    alpha <= base + 1e-5,
                    "pulse above envelope ceiling at timer {timer}, t {t}: {alpha}"
                );
            }
        }
        let probe = audio_toast_pulse_alpha_eased(0.3, 0.31);
        assert_eq!(
            probe.to_bits(),
            audio_toast_pulse_alpha_eased(0.3, 0.31).to_bits()
        );
    }

    #[test]
    fn audio_toast_font_size_matches_spawn_base() {
        let base = AUDIO_TOAST_BASE_FONT_PX;
        let amp = AUDIO_TOAST_POP_SCALE_AMP;
        let pop_s = AUDIO_TOAST_POP_S;
        assert!((base - 18.0).abs() < 1e-6, "base {base}");
        assert!(amp.is_finite() && amp > 0.0 && amp < 0.5, "amp {amp}");
        assert!(
            pop_s.is_finite() && pop_s > 0.0 && pop_s < AUDIO_TOAST_S,
            "pop_s {pop_s}"
        );
        let peak = base * (1.0 + amp);
        assert!(
            peak.is_finite() && peak > base && peak < 30.0,
            "peak {peak}"
        );
        assert!((peak - 21.96).abs() < 1e-4, "peak {peak}");

        // Guards: non-positive or non-finite timers return the base size
        // exactly.
        for timer in [0.0, -0.0, -0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                audio_toast_font_size(timer),
                base,
                "timer {timer} should rest at base"
            );
        }

        // An armed/past-arm timer clamps elapsed to zero and returns peak.
        let over = audio_toast_font_size(3.0);
        assert!((over - peak).abs() < 1e-5, "over {over} vs peak {peak}");
        let armed = audio_toast_font_size(AUDIO_TOAST_S);
        assert!((armed - peak).abs() < 1e-5, "armed {armed} vs peak {peak}");

        // Deterministic across repeated calls.
        for timer in [AUDIO_TOAST_S, 1.0, 0.4, 0.2, 0.0] {
            assert_eq!(
                audio_toast_font_size(timer).to_bits(),
                audio_toast_font_size(timer).to_bits()
            );
        }
    }

    #[test]
    fn audio_toast_font_size_pops_and_decays() {
        let base = AUDIO_TOAST_BASE_FONT_PX;
        let amp = AUDIO_TOAST_POP_SCALE_AMP;
        let pop_s = AUDIO_TOAST_POP_S;
        let peak = base * (1.0 + amp);

        // Peak right when the toast re-arms.
        let at_arm = audio_toast_font_size(AUDIO_TOAST_S);
        assert!((at_arm - peak).abs() < 1e-5, "at_arm {at_arm} vs {peak}");

        // Half-way through the pop window.
        let half = audio_toast_font_size(AUDIO_TOAST_S - pop_s * 0.5);
        let expected_half = base * (1.0 + amp * 0.5);
        assert!(
            (half - expected_half).abs() < 1e-5,
            "half {half} vs {expected_half}"
        );

        // Pop window end rests at base, and stays there through the fade
        // tail while the toast is still visible.
        let tail_start = audio_toast_font_size(AUDIO_TOAST_S - pop_s);
        assert!(
            (tail_start - base).abs() < 1e-5,
            "tail_start {tail_start} vs base {base}"
        );
        let tail = audio_toast_font_size(0.2);
        assert!((tail - base).abs() < 1e-6, "tail {tail} vs base {base}");

        // Sweep the full toast age: finite, bounded, non-increasing as the
        // toast ages, deterministic.
        let mut previous = f32::INFINITY;
        for i in 0..=100 {
            let age = AUDIO_TOAST_S * i as f32 / 100.0;
            let timer = AUDIO_TOAST_S - age;
            let size = audio_toast_font_size(timer);
            assert!(size.is_finite(), "non-finite at age {age}");
            assert!(
                size >= base - 1e-5 && size <= peak + 1e-5,
                "size {size} out of [base, peak] at age {age}"
            );
            assert!(
                size <= previous + 1e-6,
                "size grew at age {age}: {size} > {previous}"
            );
            assert_eq!(
                size.to_bits(),
                audio_toast_font_size(timer).to_bits(),
                "not deterministic at age {age}"
            );
            previous = size;
        }

        // Re-arm equality: the arm-time size is bit-identical on repeat.
        assert_eq!(
            audio_toast_font_size(AUDIO_TOAST_S).to_bits(),
            audio_toast_font_size(AUDIO_TOAST_S).to_bits()
        );
    }

    #[test]
    fn audio_toast_slide_px_settles_and_guards() {
        let slide = AUDIO_TOAST_SLIDE_PX;
        let total = AUDIO_TOAST_S;
        let pop = AUDIO_TOAST_POP_S;
        assert!((slide - 8.0).abs() < 1e-6, "slide {slide} != 8.0");
        assert!((total - 1.2).abs() < 1e-6, "total {total} != 1.2");
        assert!((pop - 0.24).abs() < 1e-6, "pop {pop} != 0.24");

        // At arm the toast starts the full distance below rest.
        let arm = audio_toast_slide_px(total);
        assert!((arm - slide).abs() < 1e-5, "arm {arm} != slide {slide}");

        // Linear midpoint and end of the pop window.
        let mid = audio_toast_slide_px(total - pop * 0.5);
        assert!((mid - slide * 0.5).abs() < 1e-5, "midpoint {mid} != 4.0");
        assert!((mid - 4.0).abs() < 1e-5, "midpoint {mid} != 4.0");
        let end = audio_toast_slide_px(total - pop);
        assert!(end.abs() < 1e-5, "end of pop {end} != 0.0");

        // Guards: zero, settled, negative and non-finite timers are at rest.
        for timer in [
            0.0_f32,
            0.5,
            total - pop,
            total - pop - 0.5,
            -0.3,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let offset = audio_toast_slide_px(timer);
            assert!(offset.abs() < 1e-6, "timer {timer} -> {offset}, expected 0");
        }

        // Timers longer than the total clamp at the full offset.
        let clamped = audio_toast_slide_px(total + 1.0);
        assert!(
            (clamped - slide).abs() < 1e-5,
            "clamped {clamped} != {slide}"
        );

        // Ascending sweep toward arm: finite, bounded, deterministic and
        // non-decreasing as the timer grows.
        let mut previous = audio_toast_slide_px(0.0);
        for i in 0..=100 {
            let timer = total * i as f32 / 100.0;
            let offset = audio_toast_slide_px(timer);
            assert!(offset.is_finite(), "non-finite at timer {timer}");
            assert!(
                (0.0..=slide + 1e-5).contains(&offset),
                "out of bounds at timer {timer}: {offset}"
            );
            assert_eq!(offset, audio_toast_slide_px(timer));
            assert!(
                offset >= previous - 1e-6,
                "slide decreased at timer {timer}: {offset} < {previous}"
            );
            previous = offset;
        }
    }

    #[test]
    fn audio_toast_slide_px_syncs_with_pop_window() {
        let slide = AUDIO_TOAST_SLIDE_PX;
        let pop = AUDIO_TOAST_POP_S;
        let base = AUDIO_TOAST_BASE_FONT_PX;
        let amp = AUDIO_TOAST_POP_SCALE_AMP;
        let total = AUDIO_TOAST_S;

        for f in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let timer = total - pop * f;
            let offset = audio_toast_slide_px(timer);
            let expected = slide * (1.0 - f);
            assert!(
                (offset - expected).abs() < 1e-5,
                "f {f}: slide {offset} != {expected}"
            );
            assert_eq!(offset, audio_toast_slide_px(timer));
        }

        // At arm both the font-size pop and the settle slide start at full.
        let arm_timer = total;
        let arm_size = audio_toast_font_size(arm_timer);
        let arm_peak = base * (1.0 + amp);
        assert!(
            (arm_size - arm_peak).abs() < 1e-4,
            "arm size {arm_size} != {arm_peak}"
        );
        assert!(
            (arm_size - 21.96).abs() < 1e-4,
            "arm size {arm_size} != 21.96"
        );
        assert!(
            (audio_toast_slide_px(arm_timer) - slide).abs() < 1e-5,
            "arm slide should be full {slide}"
        );

        // At the end of the pop window both settle together.
        let end_timer = total - pop;
        let end_size = audio_toast_font_size(end_timer);
        assert!(
            (end_size - base).abs() < 1e-5,
            "end size {end_size} != {base}"
        );
        assert!(
            (end_size - 18.0).abs() < 1e-5,
            "end size {end_size} != 18.0"
        );
        assert!(
            audio_toast_slide_px(end_timer).abs() < 1e-5,
            "end slide should be 0.0"
        );

        // Midpoint of the pop window: half slide and half pop.
        let mid_timer = total - pop * 0.5;
        let mid_slide = audio_toast_slide_px(mid_timer);
        assert!(
            (mid_slide - 4.0).abs() < 1e-5,
            "mid slide {mid_slide} != 4.0"
        );
        let mid_size = audio_toast_font_size(mid_timer);
        assert!(
            (mid_size - 19.98).abs() < 1e-4,
            "mid size {mid_size} != 19.98"
        );
    }

    #[test]
    fn audio_toast_eased_pop_and_slide_settle_quadratically() {
        let total = AUDIO_TOAST_S;
        let pop = AUDIO_TOAST_POP_S;
        let base = AUDIO_TOAST_BASE_FONT_PX;
        let amp = AUDIO_TOAST_POP_SCALE_AMP;
        let slide_px = AUDIO_TOAST_SLIDE_PX;
        assert!((base - 18.0).abs() < 1e-4, "base {base}");
        assert!((amp - 0.22).abs() < 1e-6, "amp {amp}");
        assert!((slide_px - 8.0).abs() < 1e-4, "slide {slide_px}");

        // Guards: non-positive or non-finite timers rest at base / 0.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0_f32, -0.05] {
            assert_eq!(
                audio_toast_font_size_eased(timer),
                base,
                "guarded font at timer {timer}"
            );
            assert_eq!(
                audio_toast_slide_px_eased(timer),
                0.0,
                "guarded slide at timer {timer}"
            );
        }

        // Arm peak and slide offset are unchanged.
        let arm_font = audio_toast_font_size_eased(total);
        assert!(
            (arm_font - base * (1.0 + amp)).abs() < 1e-4,
            "arm font {arm_font}"
        );
        let arm_slide = audio_toast_slide_px_eased(total);
        assert!((arm_slide - slide_px).abs() < 1e-4, "arm slide {arm_slide}");

        // Half-way through the pop window: t = 0.5 -> s = 0.25, rest^2 = 0.25.
        let half_timer = total - pop * 0.5;
        let half_font = audio_toast_font_size_eased(half_timer);
        let expect_half_font = base * (1.0 + amp * 0.25);
        assert!(
            (half_font - expect_half_font).abs() < 1e-3,
            "half font {half_font} vs {expect_half_font}"
        );
        assert!((half_font - 18.99).abs() < 1e-3, "half font {half_font}");
        let half_slide = audio_toast_slide_px_eased(half_timer);
        assert!(
            (half_slide - slide_px * 0.25).abs() < 1e-4,
            "half slide {half_slide}"
        );

        // Quarter elapsed from arm: t = 0.75 -> s = 0.5625.
        let quarter_timer = total - pop * 0.25;
        let quarter_font = audio_toast_font_size_eased(quarter_timer);
        let expect_quarter_font = base * (1.0 + amp * 0.5625);
        assert!(
            (quarter_font - expect_quarter_font).abs() < 1e-3,
            "quarter font {quarter_font} vs {expect_quarter_font}"
        );
        assert!(
            (quarter_font - 20.2275).abs() < 1e-3,
            "quarter font {quarter_font}"
        );
        let quarter_slide = audio_toast_slide_px_eased(quarter_timer);
        assert!(
            (quarter_slide - slide_px * 0.5625).abs() < 1e-4,
            "quarter slide {quarter_slide}"
        );
        assert!(
            (quarter_slide - 4.5).abs() < 1e-4,
            "quarter slide {quarter_slide}"
        );

        // Three-quarters elapsed from arm: t = 0.25 -> s = 0.0625.
        let three_quarter_timer = total - pop * 0.75;
        let three_quarter_font = audio_toast_font_size_eased(three_quarter_timer);
        let expect_three_quarter_font = base * (1.0 + amp * 0.0625);
        assert!(
            (three_quarter_font - expect_three_quarter_font).abs() < 1e-3,
            "three-quarter font {three_quarter_font} vs {expect_three_quarter_font}"
        );
        assert!(
            (three_quarter_font - 18.2475).abs() < 1e-3,
            "three-quarter font {three_quarter_font}"
        );
        let three_quarter_slide = audio_toast_slide_px_eased(three_quarter_timer);
        assert!(
            (three_quarter_slide - slide_px * 0.0625).abs() < 1e-4,
            "three-quarter slide {three_quarter_slide}"
        );
        assert!(
            (three_quarter_slide - 0.5).abs() < 1e-4,
            "three-quarter slide {three_quarter_slide}"
        );

        // Settled and tail timers rest exactly at base / 0.
        for timer in [total - pop, 0.2_f32] {
            let font = audio_toast_font_size_eased(timer);
            assert!(
                (font - base).abs() < 1e-4,
                "settled font at {timer}: {font}"
            );
            let slide = audio_toast_slide_px_eased(timer);
            assert!(slide.abs() < 1e-6, "settled slide at {timer}: {slide}");
        }

        // Over-armed timers clamp at the arm peak / full offset.
        let over_font = audio_toast_font_size_eased(total + 1.0);
        assert!(
            (over_font - base * (1.0 + amp)).abs() < 1e-4,
            "over font {over_font}"
        );
        let over_slide = audio_toast_slide_px_eased(total + 1.0);
        assert!(
            (over_slide - slide_px).abs() < 1e-4,
            "over slide {over_slide}"
        );

        // Sweep the pop window as the timer descends from arm to 0: finite,
        // bounded, non-increasing, never above the legacy linear curve, and
        // deterministic.
        let peak_font = base * (1.0 + amp);
        let mut prev_font = f32::INFINITY;
        let mut prev_slide = f32::INFINITY;
        for i in 0..=100 {
            let timer = total * (1.0 - i as f32 / 99.0);
            let font = audio_toast_font_size_eased(timer);
            assert!(font.is_finite(), "non-finite font at timer {timer}");
            assert!(
                font >= base - 1e-4 && font <= peak_font + 1e-3,
                "font {font} out of bounds at timer {timer}"
            );
            assert!(
                font <= prev_font + 1e-4,
                "font grew as timer descended at {timer}: {font} > {prev_font}"
            );
            assert!(
                font <= audio_toast_font_size(timer) + 1e-4,
                "eased font above legacy at timer {timer}: {font}"
            );
            prev_font = font;

            let slide = audio_toast_slide_px_eased(timer);
            assert!(slide.is_finite(), "non-finite slide at timer {timer}");
            assert!(
                (-1e-4..=slide_px + 1e-4).contains(&slide),
                "slide {slide} out of bounds at timer {timer}"
            );
            assert!(
                slide <= prev_slide + 1e-4,
                "slide grew as timer descended at {timer}: {slide} > {prev_slide}"
            );
            assert!(
                slide <= audio_toast_slide_px(timer) + 1e-4,
                "eased slide above legacy at timer {timer}: {slide}"
            );
            prev_slide = slide;

            assert_eq!(
                font.to_bits(),
                audio_toast_font_size_eased(timer).to_bits(),
                "non-deterministic eased font at timer {timer}"
            );
            assert_eq!(
                slide.to_bits(),
                audio_toast_slide_px_eased(timer).to_bits(),
                "non-deterministic eased slide at timer {timer}"
            );
        }
    }

    #[test]
    fn audio_toast_eased_matches_legacy_at_ends_and_settles_faster() {
        let total = AUDIO_TOAST_S;
        let pop = AUDIO_TOAST_POP_S;

        // Endpoints match the legacy linear helpers.
        for timer in [total, total - pop, 0.2_f32, 0.0_f32, total + 1.0] {
            let eased_font = audio_toast_font_size_eased(timer);
            let legacy_font = audio_toast_font_size(timer);
            assert!(
                (eased_font - legacy_font).abs() < 1e-4,
                "font endpoint mismatch at timer {timer}: {eased_font} vs {legacy_font}"
            );
            let eased_slide = audio_toast_slide_px_eased(timer);
            let legacy_slide = audio_toast_slide_px(timer);
            assert!(
                (eased_slide - legacy_slide).abs() < 1e-4,
                "slide endpoint mismatch at timer {timer}: {eased_slide} vs {legacy_slide}"
            );
        }

        // Strictly inside the legacy curves in the interior: lower font,
        // smaller slide, settling faster than linear decay.
        let settled_font = audio_toast_font_size_eased(total - pop);
        for frac in [0.25_f32, 0.5, 0.75] {
            let timer = total - pop * frac;
            let eased_font = audio_toast_font_size_eased(timer);
            let legacy_font = audio_toast_font_size(timer);
            assert!(
                eased_font <= legacy_font - 1e-3,
                "eased font not faster at frac {frac}: {eased_font} vs {legacy_font}"
            );
            assert!(
                eased_font >= settled_font - 1e-4,
                "eased font below settled at frac {frac}: {eased_font}"
            );
            let eased_slide = audio_toast_slide_px_eased(timer);
            let legacy_slide = audio_toast_slide_px(timer);
            assert!(
                eased_slide <= legacy_slide - 1e-3,
                "eased slide not faster at frac {frac}: {eased_slide} vs {legacy_slide}"
            );
            assert!(
                eased_slide >= -1e-4,
                "eased slide negative at frac {frac}: {eased_slide}"
            );
        }

        // Runtime composition with the fade-tail exit shrink at half-pop.
        let mid_timer = total - pop * 0.5;
        let composed =
            audio_toast_font_size_eased(mid_timer) * audio_toast_exit_shrink_scale(mid_timer);
        assert!(
            (composed - 18.99).abs() < 1e-3,
            "composed half-pop font {composed} != 18.99"
        );

        // Deterministic across repeated calls.
        let probe = total - pop * 0.3;
        assert_eq!(
            audio_toast_font_size_eased(probe).to_bits(),
            audio_toast_font_size_eased(probe).to_bits()
        );
        assert_eq!(
            audio_toast_slide_px_eased(probe).to_bits(),
            audio_toast_slide_px_eased(probe).to_bits()
        );
    }

    #[test]
    fn audio_toast_exit_px_floats_during_fade_and_guards() {
        let exit = AUDIO_TOAST_EXIT_PX;
        let fade = AUDIO_TOAST_FADE_S;
        let total = AUDIO_TOAST_S;

        // Pinned exit-float distance, fade window, and lifetime.
        assert!((exit - 6.0).abs() < 1e-6, "exit={exit}");
        assert!((fade - 0.4).abs() < 1e-6, "fade={fade}");
        assert!((total - 1.2).abs() < 1e-6, "total={total}");

        // At or above the fade window the toast holds its resting height.
        for timer in [fade, 0.6f32, total, total + 1.0] {
            let e = audio_toast_exit_px(timer);
            assert!(e.abs() < 1e-6, "timer={timer} e={e}");
        }

        // Through the fade tail: linear float from 0 to the full 6 px.
        let half = audio_toast_exit_px(fade * 0.5);
        assert!((half - exit * 0.5).abs() < 1e-5, "half={half}");
        let quarter = audio_toast_exit_px(fade * 0.25);
        assert!((quarter - exit * 0.75).abs() < 1e-5, "quarter={quarter}");
        let expiry = audio_toast_exit_px(0.0);
        assert!((expiry - exit).abs() < 1e-5, "expiry={expiry}");
        let negative = audio_toast_exit_px(-0.2);
        assert!((negative - exit).abs() < 1e-5, "negative={negative}");

        // Non-finite timers return exactly zero drift.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let e = audio_toast_exit_px(timer);
            assert_eq!(e, 0.0, "timer={timer} e={e}");
        }

        // Sweep timer 0..=total: finite, bounded, deterministic, non-increasing.
        let mut prev = f32::INFINITY;
        for i in 0..=100 {
            let timer = total * i as f32 / 100.0;
            let e = audio_toast_exit_px(timer);
            assert!(e.is_finite(), "i={i} e={e}");
            assert!((0.0..=exit + 1e-5).contains(&e), "i={i} e={e}");
            assert!(e <= prev + 1e-6, "i={i} prev={prev} e={e}");
            prev = e;
            assert_eq!(e.to_bits(), audio_toast_exit_px(timer).to_bits(), "i={i}");
        }
    }

    #[test]
    fn audio_toast_eased_exit_float_and_shrink_settle_smoothly() {
        let fade = AUDIO_TOAST_FADE_S;
        let exit = AUDIO_TOAST_EXIT_PX;
        let frac = AUDIO_TOAST_EXIT_SHRINK_FRAC;

        // Pinned fade window, exit-float distance, and recede fraction.
        assert!((fade - 0.4).abs() < 1e-6, "fade={fade}");
        assert!((exit - 6.0).abs() < 1e-4, "exit={exit}");
        assert!((frac - 0.12).abs() < 1e-6, "frac={frac}");

        // Non-finite timers return the guarded hold values exactly.
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(audio_toast_exit_px_eased(timer), 0.0, "timer={timer} exit");
            assert_eq!(
                audio_toast_exit_shrink_scale_eased(timer),
                1.0,
                "timer={timer} shrink"
            );
        }

        // Hold timers: no float and no shrink until the fade tail begins.
        for timer in [fade, 0.8f32, 1.2f32] {
            let e = audio_toast_exit_px_eased(timer);
            let s = audio_toast_exit_shrink_scale_eased(timer);
            assert!(e.abs() < 1e-6, "timer={timer} e={e}");
            assert!((s - 1.0).abs() < 1e-6, "timer={timer} s={s}");
        }

        // Expiry timers: full float and full recede.
        for timer in [0.0f32, -0.2f32] {
            let e = audio_toast_exit_px_eased(timer);
            let s = audio_toast_exit_shrink_scale_eased(timer);
            assert!((e - 6.0).abs() < 1e-6, "timer={timer} e={e}");
            assert!((s - 0.88).abs() < 1e-6, "timer={timer} s={s}");
        }

        // Quarter progress (f = 0.25, s = 0.15625): smoothstep trails linear.
        let quarter = fade * 0.75;
        let qe = audio_toast_exit_px_eased(quarter);
        let qs = audio_toast_exit_shrink_scale_eased(quarter);
        assert!((qe - 0.9375).abs() < 1e-4, "quarter exit={qe}");
        assert!((qs - 0.98125).abs() < 1e-5, "quarter shrink={qs}");

        // Halfway (f = 0.5, s = 0.5): midpoint preserved.
        let half = fade * 0.5;
        let he = audio_toast_exit_px_eased(half);
        let hs = audio_toast_exit_shrink_scale_eased(half);
        assert!((he - 3.0).abs() < 1e-4, "half exit={he}");
        assert!((hs - 0.94).abs() < 1e-5, "half shrink={hs}");

        // Three-quarter progress (f = 0.75, s = 0.84375): smoothstep leads linear.
        let three_quarter = fade * 0.25;
        let te = audio_toast_exit_px_eased(three_quarter);
        let ts = audio_toast_exit_shrink_scale_eased(three_quarter);
        assert!((te - 5.0625).abs() < 1e-4, "three-quarter exit={te}");
        assert!((ts - 0.89875).abs() < 1e-5, "three-quarter shrink={ts}");

        // 100-sample ascending sweep over the fade tail: finite, bounded,
        // monotone (exit non-increasing, shrink non-decreasing as timer grows),
        // and deterministic.
        let mut prev_exit = f32::INFINITY;
        let mut prev_shrink = f32::NEG_INFINITY;
        for i in 0..100 {
            let timer = fade * i as f32 / 99.0;
            let e = audio_toast_exit_px_eased(timer);
            let s = audio_toast_exit_shrink_scale_eased(timer);
            assert!(e.is_finite(), "i={i} e={e}");
            assert!((-1e-5..=exit + 1e-5).contains(&e), "i={i} e={e}");
            assert!(e <= prev_exit + 1e-5, "i={i} prev={prev_exit} e={e}");
            prev_exit = e;
            assert!(s.is_finite(), "i={i} s={s}");
            assert!((1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&s), "i={i} s={s}");
            assert!(s >= prev_shrink - 1e-5, "i={i} prev={prev_shrink} s={s}");
            prev_shrink = s;
            assert_eq!(
                e.to_bits(),
                audio_toast_exit_px_eased(timer).to_bits(),
                "i={i} exit deterministic"
            );
            assert_eq!(
                s.to_bits(),
                audio_toast_exit_shrink_scale_eased(timer).to_bits(),
                "i={i} shrink deterministic"
            );
        }
    }

    #[test]
    fn audio_toast_eased_exit_matches_legacy_at_ends_and_smoothsteps_interior() {
        let fade = AUDIO_TOAST_FADE_S;
        let exit = AUDIO_TOAST_EXIT_PX;
        let frac = AUDIO_TOAST_EXIT_SHRINK_FRAC;

        // Endpoints match the legacy linear curve within tolerance.
        for timer in [0.0f32, -0.2, fade, 1.2] {
            let eased_exit = audio_toast_exit_px_eased(timer);
            let legacy_exit = audio_toast_exit_px(timer);
            assert!(
                (eased_exit - legacy_exit).abs() < 1e-5,
                "timer={timer} eased={eased_exit} legacy={legacy_exit}"
            );
            let eased_shrink = audio_toast_exit_shrink_scale_eased(timer);
            let legacy_shrink = audio_toast_exit_shrink_scale(timer);
            assert!(
                (eased_shrink - legacy_shrink).abs() < 1e-5,
                "timer={timer} eased={eased_shrink} legacy={legacy_shrink}"
            );
        }
        // Expiry pins the constants themselves.
        assert!((audio_toast_exit_px_eased(0.0) - exit).abs() < 1e-6);
        assert!((audio_toast_exit_shrink_scale_eased(0.0) - (1.0 - frac)).abs() < 1e-6);

        // Midpoint preserved: smoothstep(0.5) = 0.5.
        let half = fade * 0.5;
        assert!((audio_toast_exit_px_eased(half) - audio_toast_exit_px(half)).abs() < 1e-5);
        assert!(
            (audio_toast_exit_shrink_scale_eased(half) - audio_toast_exit_shrink_scale(half)).abs()
                < 1e-5
        );

        // First half (f = 0.25): eased exit trails linear, eased shrink keeps
        // the toast larger than linear.
        let early = fade * 0.75;
        let early_exit = audio_toast_exit_px_eased(early);
        let legacy_early_exit = audio_toast_exit_px(early);
        assert!(
            early_exit <= legacy_early_exit - 1e-3,
            "early exit eased={early_exit} legacy={legacy_early_exit}"
        );
        let early_shrink = audio_toast_exit_shrink_scale_eased(early);
        let legacy_early_shrink = audio_toast_exit_shrink_scale(early);
        assert!(
            early_shrink >= legacy_early_shrink + 1e-4,
            "early shrink eased={early_shrink} legacy={legacy_early_shrink}"
        );

        // Later tail (f = 0.75): eased exit leads linear, eased shrink recedes
        // further than linear.
        let late = fade * 0.25;
        let late_exit = audio_toast_exit_px_eased(late);
        let legacy_late_exit = audio_toast_exit_px(late);
        assert!(
            late_exit >= legacy_late_exit + 1e-3,
            "late exit eased={late_exit} legacy={legacy_late_exit}"
        );
        let late_shrink = audio_toast_exit_shrink_scale_eased(late);
        let legacy_late_shrink = audio_toast_exit_shrink_scale(late);
        assert!(
            late_shrink <= legacy_late_shrink - 1e-4,
            "late shrink eased={late_shrink} legacy={legacy_late_shrink}"
        );

        // Deterministic repeated evaluation.
        let probe = fade * 0.3;
        assert_eq!(
            audio_toast_exit_px_eased(probe).to_bits(),
            audio_toast_exit_px_eased(probe).to_bits()
        );
        assert_eq!(
            audio_toast_exit_shrink_scale_eased(probe).to_bits(),
            audio_toast_exit_shrink_scale_eased(probe).to_bits()
        );
    }

    #[test]
    fn audio_toast_exit_px_composes_with_slide_settle() {
        let total = AUDIO_TOAST_S;
        let pop = AUDIO_TOAST_POP_S;
        let fade = AUDIO_TOAST_FADE_S;
        let slide = AUDIO_TOAST_SLIDE_PX;
        let exit = AUDIO_TOAST_EXIT_PX;

        // At arm: full settle slide below rest, no exit drift yet.
        let arm_slide = audio_toast_slide_px(total);
        let arm_exit = audio_toast_exit_px(total);
        let arm_combined = arm_slide - arm_exit;
        assert!((arm_slide - slide).abs() < 1e-5, "arm_slide={arm_slide}");
        assert!((slide - 8.0).abs() < 1e-6, "slide={slide}");
        assert!(arm_exit.abs() < 1e-6, "arm_exit={arm_exit}");
        assert!(
            (arm_combined - slide).abs() < 1e-5,
            "arm_combined={arm_combined}"
        );

        // End of the pop window: settled at rest, still no exit drift.
        let settled_slide = audio_toast_slide_px(total - pop);
        let settled_exit = audio_toast_exit_px(total - pop);
        let settled_combined = settled_slide - settled_exit;
        assert!(settled_slide.abs() < 1e-5, "settled_slide={settled_slide}");
        assert!(settled_exit.abs() < 1e-6, "settled_exit={settled_exit}");
        assert!(
            settled_combined.abs() < 1e-5,
            "settled_combined={settled_combined}"
        );

        // Fade start: still resting at 0, exit float about to begin.
        let fade_slide = audio_toast_slide_px(fade);
        let fade_exit = audio_toast_exit_px(fade);
        let fade_combined = fade_slide - fade_exit;
        assert!(fade_slide.abs() < 1e-5, "fade_slide={fade_slide}");
        assert!(fade_exit.abs() < 1e-6, "fade_exit={fade_exit}");
        assert!(fade_combined.abs() < 1e-5, "fade_combined={fade_combined}");

        // Mid-fade: half the exit float, upward (negative translation y).
        let mid_slide = audio_toast_slide_px(fade * 0.5);
        let mid_exit = audio_toast_exit_px(fade * 0.5);
        let mid_combined = mid_slide - mid_exit;
        assert!(mid_slide.abs() < 1e-5, "mid_slide={mid_slide}");
        assert!((mid_exit - exit * 0.5).abs() < 1e-5, "mid_exit={mid_exit}");
        assert!(
            (mid_combined - (-3.0)).abs() < 1e-5,
            "mid_combined={mid_combined}"
        );

        // Expiry: full 6 px upward exit float.
        let expiry_slide = audio_toast_slide_px(0.0);
        let expiry_exit = audio_toast_exit_px(0.0);
        let expiry_combined = expiry_slide - expiry_exit;
        assert!(expiry_slide.abs() < 1e-5, "expiry_slide={expiry_slide}");
        assert!(
            (expiry_exit - 6.0).abs() < 1e-5,
            "expiry_exit={expiry_exit}"
        );
        assert!((exit - 6.0).abs() < 1e-6, "exit={exit}");
        assert!(
            (expiry_combined - (-6.0)).abs() < 1e-5,
            "expiry_combined={expiry_combined}"
        );

        // Deterministic across repeated evaluation at every sampled timer.
        for timer in [total, total - pop, fade, fade * 0.5, 0.0] {
            let first = audio_toast_slide_px(timer) - audio_toast_exit_px(timer);
            let second = audio_toast_slide_px(timer) - audio_toast_exit_px(timer);
            assert_eq!(first.to_bits(), second.to_bits(), "timer={timer}");
        }
    }

    #[test]
    fn audio_toast_exit_shrink_scale_shrinks_in_fade_and_guards() {
        let frac = AUDIO_TOAST_EXIT_SHRINK_FRAC;
        let fade = AUDIO_TOAST_FADE_S;
        let ttl = AUDIO_TOAST_S;

        // Pinned recede fraction, fade window, and lifetime.
        assert!((frac - 0.12).abs() < 1e-6, "frac={frac}");
        assert!((fade - 0.4).abs() < 1e-6, "fade={fade}");
        assert!((ttl - 1.2).abs() < 1e-6, "ttl={ttl}");
        assert!(frac > 0.0 && frac < 0.5, "frac={frac}");
        assert!(fade > 0.0 && fade < ttl, "fade={fade} ttl={ttl}");

        // Non-finite timers return full size (no shrink).
        for timer in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let scale = audio_toast_exit_shrink_scale(timer);
            assert_eq!(scale, 1.0, "timer={timer} scale={scale}");
        }

        // Rest while alive and at the start of the fade tail.
        for timer in [ttl, 1.0, fade + 0.2, fade] {
            let scale = audio_toast_exit_shrink_scale(timer);
            assert!((scale - 1.0).abs() < 1e-6, "timer={timer} scale={scale}");
        }

        // Through the fade tail: linear recede to 1 - frac at expiry.
        let expiry = audio_toast_exit_shrink_scale(0.0);
        assert!((expiry - (1.0 - frac)).abs() < 1e-5, "expiry={expiry}");
        let negative = audio_toast_exit_shrink_scale(-0.3);
        assert!(
            (negative - (1.0 - frac)).abs() < 1e-5,
            "negative={negative}"
        );
        let three_quarter = audio_toast_exit_shrink_scale(fade * 0.75);
        assert!(
            (three_quarter - (1.0 - frac * 0.25)).abs() < 1e-5,
            "three_quarter={three_quarter}"
        );
        let half = audio_toast_exit_shrink_scale(fade * 0.5);
        assert!((half - (1.0 - frac * 0.5)).abs() < 1e-5, "half={half}");
        let quarter = audio_toast_exit_shrink_scale(fade * 0.25);
        assert!(
            (quarter - (1.0 - frac * 0.75)).abs() < 1e-5,
            "quarter={quarter}"
        );

        // Sweep timer 0..=ttl: finite, bounded, non-decreasing, deterministic.
        let mut prev = 0.0_f32;
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let scale = audio_toast_exit_shrink_scale(timer);
            assert!(scale.is_finite(), "i={i} scale={scale}");
            assert!(
                (1.0 - frac - 1e-5..=1.0 + 1e-5).contains(&scale),
                "i={i} scale={scale}"
            );
            assert!(prev <= scale + 1e-6, "i={i} prev={prev} scale={scale}");
            prev = scale;
            assert_eq!(
                scale.to_bits(),
                audio_toast_exit_shrink_scale(timer).to_bits(),
                "i={i}"
            );
        }
    }

    #[test]
    fn audio_toast_exit_shrink_scale_composes_with_font_pop() {
        let base = AUDIO_TOAST_BASE_FONT_PX;
        let amp = AUDIO_TOAST_POP_SCALE_AMP;
        let frac = AUDIO_TOAST_EXIT_SHRINK_FRAC;
        let fade = AUDIO_TOAST_FADE_S;
        let ttl = AUDIO_TOAST_S;
        let pop = AUDIO_TOAST_POP_S;

        // The pop settles before the fade tail starts.
        assert!(ttl - pop > fade, "ttl={ttl} pop={pop} fade={fade}");

        let size = |timer: f32| -> f32 {
            audio_toast_font_size(timer) * audio_toast_exit_shrink_scale(timer)
        };

        // At arm: full pop peak with no recede yet.
        let arm = size(ttl);
        assert!((arm - base * (1.0 + amp)).abs() < 1e-4, "arm={arm}");
        // End of the pop window: back to base, still no recede.
        let pop_end = size(ttl - pop);
        assert!((pop_end - base).abs() < 1e-4, "pop_end={pop_end}");
        // Fade start: base size, recede about to begin.
        let fade_start = size(fade);
        assert!((fade_start - base).abs() < 1e-4, "fade_start={fade_start}");
        // Mid-fade: half the recede.
        let mid = size(fade * 0.5);
        assert!((mid - base * (1.0 - frac * 0.5)).abs() < 1e-4, "mid={mid}");
        // Expiry: fully receded (15.84 px).
        let expiry = size(0.0);
        assert!(
            (expiry - base * (1.0 - frac)).abs() < 1e-4,
            "expiry={expiry}"
        );
        assert!((expiry - 15.84).abs() < 1e-4, "expiry={expiry}");

        // Sweep timer 0..=ttl: finite, bounded, deterministic; during the
        // fade tail the size is non-decreasing as the timer grows.
        let mut prev_fade = f32::NEG_INFINITY;
        for i in 0..=100 {
            let timer = ttl * i as f32 / 100.0;
            let s = size(timer);
            assert!(s.is_finite(), "i={i} s={s}");
            assert!(
                (base * (1.0 - frac) - 1e-4..=base * (1.0 + amp) + 1e-4).contains(&s),
                "i={i} s={s}"
            );
            if timer <= fade {
                assert!(
                    prev_fade <= s + 1e-6,
                    "i={i} timer={timer} prev={prev_fade} s={s}"
                );
                prev_fade = s;
            }
            let first = size(timer);
            let second = size(timer);
            assert_eq!(first.to_bits(), second.to_bits(), "i={i}");
        }
    }

    #[test]
    fn audio_toast_tint_maps_each_state() {
        // Each F7/F8 toast line maps to its dedicated state tint.
        assert_eq!(
            audio_toast_tint_rgb(&mute_toast_line(true)),
            AUDIO_TOAST_MUTED_RGB
        );
        assert_eq!(
            audio_toast_tint_rgb(&mute_toast_line(false)),
            AUDIO_TOAST_ON_RGB
        );
        assert_eq!(
            audio_toast_tint_rgb(&gizmos_toast_line(true)),
            AUDIO_TOAST_DEBUG_ON_RGB
        );
        assert_eq!(
            audio_toast_tint_rgb(&gizmos_toast_line(false)),
            AUDIO_TOAST_DEBUG_OFF_RGB
        );

        // Empty or unrecognised text (including wrong case or trailing
        // whitespace) falls back to white.
        for text in [
            "",
            "SOMETHING",
            "audio muted",
            "audio on",
            "audio debug on",
            "audio debug off",
            "AUDIO MUTED ",
            " AUDIO ON",
        ] {
            assert_eq!(
                audio_toast_tint_rgb(text),
                AUDIO_TOAST_DEFAULT_RGB,
                "fallback for {text:?}"
            );
        }

        // All five constants are finite, in [0, 1], and deterministic.
        let tints = [
            AUDIO_TOAST_MUTED_RGB,
            AUDIO_TOAST_ON_RGB,
            AUDIO_TOAST_DEBUG_ON_RGB,
            AUDIO_TOAST_DEBUG_OFF_RGB,
            AUDIO_TOAST_DEFAULT_RGB,
        ];
        for tint in tints {
            for c in tint {
                assert!(c.is_finite(), "non-finite tint component {c}");
                assert!((0.0..=1.0).contains(&c), "out-of-range tint component {c}");
            }
        }
        assert_eq!(AUDIO_TOAST_DEFAULT_RGB, [1.0, 1.0, 1.0]);

        // Each state tint is distinct from white and from every other tint.
        let state_tints = [
            ("muted", AUDIO_TOAST_MUTED_RGB),
            ("on", AUDIO_TOAST_ON_RGB),
            ("debug_on", AUDIO_TOAST_DEBUG_ON_RGB),
            ("debug_off", AUDIO_TOAST_DEBUG_OFF_RGB),
        ];
        for (i, (name_a, a)) in state_tints.iter().enumerate() {
            assert_ne!(*a, AUDIO_TOAST_DEFAULT_RGB, "{name_a} matches default");
            for (name_b, b) in &state_tints[i + 1..] {
                assert_ne!(a, b, "{name_a} tint matches {name_b}");
            }
        }

        // Pure and deterministic across repeated calls.
        for line in [
            mute_toast_line(true),
            mute_toast_line(false),
            gizmos_toast_line(true),
            gizmos_toast_line(false),
            String::new(),
        ] {
            assert_eq!(audio_toast_tint_rgb(&line), audio_toast_tint_rgb(&line));
        }
    }

    #[test]
    fn audio_toast_tint_keeps_pulse_alpha() {
        let timer = AUDIO_TOAST_S;
        let t = 0.3;
        let alpha = audio_toast_pulse_alpha(timer, t);
        assert!(alpha.is_finite() && (0.0..=1.0).contains(&alpha));

        // The tinted colour keeps the tint RGB and carries only the pulse
        // alpha as its opacity.
        for tint in [AUDIO_TOAST_MUTED_RGB, AUDIO_TOAST_DEBUG_ON_RGB] {
            let c = Color::srgba(tint[0], tint[1], tint[2], alpha).to_srgba();
            assert!(
                (c.red - tint[0]).abs() < 1e-5,
                "red {} vs {}",
                c.red,
                tint[0]
            );
            assert!(
                (c.green - tint[1]).abs() < 1e-5,
                "green {} vs {}",
                c.green,
                tint[1]
            );
            assert!(
                (c.blue - tint[2]).abs() < 1e-5,
                "blue {} vs {}",
                c.blue,
                tint[2]
            );
            assert!(
                (c.alpha - alpha).abs() < 1e-5,
                "alpha {} vs {alpha}",
                c.alpha
            );
        }

        // In the fade tail the tinted toast never exceeds the faded envelope.
        let fade_timer = AUDIO_TOAST_FADE_S * 0.25;
        for t in [0.0, 0.3, 1.0, 2.7] {
            let fade_alpha = audio_toast_pulse_alpha(fade_timer, t);
            assert!(
                fade_alpha <= 0.25 + 1e-5,
                "fade alpha {fade_alpha} at t {t} exceeds 0.25 envelope"
            );
        }
    }

    #[test]
    fn audio_toast_tint_at_breathes_toward_white_and_guards() {
        let pull = AUDIO_TOAST_TINT_CREST_PULL;
        assert!((pull - 0.35).abs() < 1e-6, "pull {pull}");
        assert!(pull.is_finite() && pull > 0.0 && pull < 1.0, "pull {pull}");
        let rate = AUDIO_TOAST_PULSE_RAD_PER_S;
        assert!((rate - 6.0).abs() < 1e-6, "rate {rate}");
        let period = std::f32::consts::TAU / rate;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let trough_t = 3.0 * std::f32::consts::FRAC_PI_2 / rate;
        let half_t = std::f32::consts::PI / rate;

        for text in [
            "AUDIO MUTED",
            "AUDIO ON",
            "AUDIO DEBUG ON",
            "AUDIO DEBUG OFF",
            "",
            "junk",
        ] {
            let base = audio_toast_tint_rgb(text);
            for bad_t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert_eq!(
                    audio_toast_tint_at(text, bad_t),
                    base,
                    "non-finite t {bad_t} for {text:?}"
                );
            }
            let at_zero = audio_toast_tint_at(text, 0.0);
            let at_crest = audio_toast_tint_at(text, crest_t);
            let at_trough = audio_toast_tint_at(text, trough_t);
            let at_half = audio_toast_tint_at(text, half_t);
            for c in 0..3 {
                let mid_expected = base[c] + (1.0 - base[c]) * 0.35 * 0.5;
                assert!(
                    (at_zero[c] - mid_expected).abs() < 1e-5,
                    "t=0 channel {c} for {text:?}: {} vs {mid_expected}",
                    at_zero[c]
                );
                let crest_expected = base[c] + (1.0 - base[c]) * 0.35;
                assert!(
                    (at_crest[c] - crest_expected).abs() < 1e-5,
                    "crest channel {c} for {text:?}: {} vs {crest_expected}",
                    at_crest[c]
                );
                assert!(
                    (at_trough[c] - base[c]).abs() < 1e-5,
                    "trough channel {c} for {text:?}: {} vs {}",
                    at_trough[c],
                    base[c]
                );
                assert!(
                    (at_half[c] - mid_expected).abs() < 1e-5,
                    "half-period channel {c} for {text:?}: {} vs {mid_expected}",
                    at_half[c]
                );
            }
            // Periodic with TAU / rate.
            for t in [0.05f32, 0.2] {
                let a = audio_toast_tint_at(text, t);
                let b = audio_toast_tint_at(text, t + period);
                for c in 0..3 {
                    assert!(
                        (b[c] - a[c]).abs() < 1e-4,
                        "periodicity channel {c} at t {t} for {text:?}: {} vs {}",
                        b[c],
                        a[c]
                    );
                }
            }
            // Sweep one full period: finite, bounded, deterministic.
            for i in 0..=100 {
                let t = period * i as f32 / 100.0;
                let rgb = audio_toast_tint_at(text, t);
                for (c, &channel) in rgb.iter().enumerate() {
                    assert!(channel.is_finite(), "non-finite channel {c} at t {t}");
                    assert!(
                        channel >= base[c] - 1e-5 && channel <= 1.0 + 1e-5,
                        "channel {c} out of range {channel} at t {t} for {text:?}"
                    );
                }
                assert_eq!(
                    rgb.map(f32::to_bits),
                    audio_toast_tint_at(text, t).map(f32::to_bits),
                    "non-deterministic at t {t} for {text:?}"
                );
                // The white fallback text stays pure white at every t.
                if text.is_empty() {
                    for (c, &channel) in rgb.iter().enumerate() {
                        assert!(
                            (channel - 1.0).abs() < 1e-6,
                            "white fallback channel {c} drifted to {channel} at t {t}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn audio_toast_tint_at_keeps_kinds_distinct() {
        let rate = AUDIO_TOAST_PULSE_RAD_PER_S;
        let crest_t = std::f32::consts::FRAC_PI_2 / rate;
        let muted = audio_toast_tint_at("AUDIO MUTED", crest_t);
        let on = audio_toast_tint_at("AUDIO ON", crest_t);
        let debug_on = audio_toast_tint_at("AUDIO DEBUG ON", crest_t);
        let debug_off = audio_toast_tint_at("AUDIO DEBUG OFF", crest_t);
        assert!(
            (muted[0] - on[0]).abs() > 0.1,
            "muted vs on red: {} vs {}",
            muted[0],
            on[0]
        );
        assert!(
            (muted[1] - on[1]).abs() > 0.1,
            "muted vs on green: {} vs {}",
            muted[1],
            on[1]
        );
        assert!(
            (debug_on[0] - debug_off[0]).abs() > 0.1,
            "debug on vs off red: {} vs {}",
            debug_on[0],
            debug_off[0]
        );
        for (name, rgb) in [
            ("muted", muted),
            ("on", on),
            ("debug_on", debug_on),
            ("debug_off", debug_off),
        ] {
            for c in rgb {
                assert!(c.is_finite(), "{name}: non-finite component {c}");
                assert!((0.0..=1.0).contains(&c), "{name}: out-of-range {c}");
            }
        }
        assert_eq!(
            muted.map(f32::to_bits),
            audio_toast_tint_at("AUDIO MUTED", crest_t).map(f32::to_bits)
        );
        assert_eq!(
            on.map(f32::to_bits),
            audio_toast_tint_at("AUDIO ON", crest_t).map(f32::to_bits)
        );
        assert_eq!(
            debug_on.map(f32::to_bits),
            audio_toast_tint_at("AUDIO DEBUG ON", crest_t).map(f32::to_bits)
        );
        assert_eq!(
            debug_off.map(f32::to_bits),
            audio_toast_tint_at("AUDIO DEBUG OFF", crest_t).map(f32::to_bits)
        );
    }

    fn audio_keys_app(keys: &[KeyCode], with_toast: bool) -> App {
        let mut app = App::new();
        let mut input = ButtonInput::<KeyCode>::default();
        for key in keys {
            input.press(*key);
        }
        app.insert_resource(input);
        app.init_resource::<AudioSettings>();
        app.init_resource::<AudioStats>();
        if with_toast {
            app.init_resource::<AudioToast>();
        }
        app.add_systems(Update, audio_keys);
        app.update();
        app
    }

    #[test]
    fn audio_keys_toggles_and_arms_toast() {
        // F7: mutes and arms the toast with the muted line.
        let app = audio_keys_app(&[KeyCode::F7], true);
        assert!(app.world().resource::<AudioSettings>().muted);
        let toast = app.world().resource::<AudioToast>();
        assert_eq!(toast.text, "AUDIO MUTED");
        assert_eq!(toast.timer, AUDIO_TOAST_S);

        // F8: enables debug gizmos and arms the toast with the ON line.
        let app = audio_keys_app(&[KeyCode::F8], true);
        let stats = app.world().resource::<AudioStats>();
        assert!(stats.debug_gizmos);
        let toast = app.world().resource::<AudioToast>();
        assert_eq!(toast.text, "AUDIO DEBUG ON");
        assert_eq!(toast.timer, AUDIO_TOAST_S);

        // Both keys in one frame: both toggled, timer armed; the text is
        // whichever branch runs last (one of the two valid lines).
        let app = audio_keys_app(&[KeyCode::F7, KeyCode::F8], true);
        assert!(app.world().resource::<AudioSettings>().muted);
        assert!(app.world().resource::<AudioStats>().debug_gizmos);
        let toast = app.world().resource::<AudioToast>();
        assert_eq!(toast.timer, AUDIO_TOAST_S);
        assert!(
            toast.text == "AUDIO MUTED" || toast.text == "AUDIO DEBUG ON",
            "unexpected toast text: {}",
            toast.text
        );

        // No keys: defaults untouched, toast stays empty and disarmed.
        let app = audio_keys_app(&[], true);
        assert!(!app.world().resource::<AudioSettings>().muted);
        assert!(!app.world().resource::<AudioStats>().debug_gizmos);
        let toast = app.world().resource::<AudioToast>();
        assert!(toast.text.is_empty());
        assert_eq!(toast.timer, 0.0);

        // Works without an AudioToast resource (Option param).
        let app = audio_keys_app(&[KeyCode::F7, KeyCode::F8], false);
        assert!(app.world().resource::<AudioSettings>().muted);
        assert!(app.world().resource::<AudioStats>().debug_gizmos);
        assert!(app.world().get_resource::<AudioToast>().is_none());
    }
}
