// SPDX-License-Identifier: MIT
//! The mods' global state: one JSON file (`saves/ssx3-mods.json`, or
//! `SSX3_MODS_CONFIG=<path>`), apart from the game's own saves, which no
//! module writes. Every value read from the file is checked and brought
//! back into range; an unreadable file is kept aside, never overwritten.

use std::path::{Path, PathBuf};
use std::sync::{RwLock, RwLockReadGuard};

use serde::{Deserialize, Serialize};

/// Raised with a migration when a change breaks older files.
pub const FORMAT_VERSION: u32 = 1;

/// A section of the configuration: all fields optional in the file.
macro_rules! section {
    ($(#[$doc:meta])* $name:ident { $($(#[$fdoc:meta])* $field:ident: $ty:ty = $default:expr,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct $name { $($(#[$fdoc])* pub $field: $ty,)* }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DjLanguage {
    #[default]
    En,
    Fr,
}

section! {
    /// `controls.rs`: on unless switched off.
    Controls {
        air_punch: bool = true,
        rail_assist: bool = true,
    }
}

/// How good the computer riders are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Original,
    /// Two levels above the player.
    #[default]
    Hard,
    /// Four levels above the player, and the best lines.
    Expert,
    /// Every attribute and skill at its maximum, on every event.
    Legend,
}

/// The change of a computer rider's speed with its distance to the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RubberBand {
    Original,
    Off,
    /// None on the speed; a little more or less risk instead.
    #[default]
    Fair,
}

/// Which profiles the computer riders get.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Field {
    Originals,
    #[default]
    Mixed,
    Speeders,
    Freestylers,
    Technicians,
    Brawlers,
    Blockers,
}

/// How often a blocker gets in the player's way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Blockers {
    Never,
    #[default]
    Sometimes,
    Often,
    Always,
}

section! {
    /// `ai_riders.rs`: on unless switched off.
    AiRiders {
        difficulty: Difficulty = Difficulty::Hard,
        rubber_band: RubberBand = RubberBand::Fair,
        /// Wins and losses no longer change the hidden difficulty.
        freeze_difficulty: bool = false,
        personalities: bool = true,
        field: Field = Field::Mixed,
        blockers: Blockers = Blockers::Sometimes,
    }
}

section! {
    /// `progression.rs`.
    Progression {
        unlock_all: bool = false,
        uber_tricks_from_start: bool = false,
        skin_presets: bool = false,
    }
}

section! {
    /// `qol.rs`.
    Qol {
        skip_cutscenes: bool = false,
        global_teleport: bool = false,
        free_cam: bool = false,
        dj_language: DjLanguage = DjLanguage::En,
    }
}

section! {
    /// `combo_vfx.rs`: the multipliers the flames start at.
    ComboVfx {
        enabled: bool = false,
        hands_at: u32 = 10,
        head_at: u32 = 20,
        board_at: u32 = 30,
    }
}

section! {
    /// `visual_aids.rs`.
    VisualAids {
        rails: bool = false,
        oob_walls: bool = false,
        snowflakes: bool = false,
        monster_tricks_hud: bool = false,
        stance_indicator: bool = false,
    }
}

section! {
    /// `free_solo.rs`.
    FreeSolo {
        enabled: bool = false,
        minimal_hud: bool = true,
        first_person: bool = false,
        horizon_lock: bool = true,
        smoothing: f32 = 0.5,
    }
}

section! {
    /// `audio_engine.rs`.
    AudioEngine {
        hd_audio: bool = false,
        custom_playlist: bool = false,
    }
}

section! {
    /// `graphics_env.rs`: factors on the game's own values; 1.0 is the
    /// original.
    GraphicsEnv {
        fog_start: f32 = 1.0,
        fog_end: f32 = 1.0,
        fog_density: f32 = 1.0,
        lod_distance_multiplier: f32 = 1.0,
        force_lod0: bool = false,
        z_far_multiplier: f32 = 1.0,
        /// The far plane also moves back at least as much as the fog's end.
        z_far_follows_fog: bool = true,
    }
}

section! {
    /// Everything the overlay edits.
    ModsConfig {
        version: u32 = FORMAT_VERSION,
        /// Off: no module acts, whatever its own switches say.
        enabled: bool = true,
        controls: Controls = Controls::default(),
        ai_riders: AiRiders = AiRiders::default(),
        progression: Progression = Progression::default(),
        qol: Qol = Qol::default(),
        combo_vfx: ComboVfx = ComboVfx::default(),
        visual_aids: VisualAids = VisualAids::default(),
        free_solo: FreeSolo = FreeSolo::default(),
        audio_engine: AudioEngine = AudioEngine::default(),
        graphics_env: GraphicsEnv = GraphicsEnv::default(),
    }
}

pub const FOG_RANGE: std::ops::RangeInclusive<f32> = 0.1..=10.0;
pub const DISTANCE_RANGE: std::ops::RangeInclusive<f32> = 1.0..=10.0;

fn clamp(v: &mut f32, range: std::ops::RangeInclusive<f32>, default: f32) {
    *v = if v.is_finite() {
        v.clamp(*range.start(), *range.end())
    } else {
        default
    };
}

impl ModsConfig {
    /// Bring every value back into its range.
    pub fn sanitise(&mut self) {
        let g = &mut self.graphics_env;
        clamp(&mut g.fog_start, FOG_RANGE, 1.0);
        clamp(&mut g.fog_end, FOG_RANGE, 1.0);
        clamp(&mut g.fog_density, FOG_RANGE, 1.0);
        clamp(&mut g.lod_distance_multiplier, DISTANCE_RANGE, 1.0);
        clamp(&mut g.z_far_multiplier, DISTANCE_RANGE, 1.0);
        clamp(&mut self.free_solo.smoothing, 0.0..=1.0, 0.5);
        let v = &mut self.combo_vfx;
        for at in [&mut v.hands_at, &mut v.head_at, &mut v.board_at] {
            *at = (*at).clamp(2, 99);
        }
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let mut c: ModsConfig = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if c.version > FORMAT_VERSION {
            return Err(format!(
                "format {} is newer than this build's {FORMAT_VERSION}",
                c.version
            ));
        }
        c.version = FORMAT_VERSION;
        c.sanitise();
        Ok(c)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("plain data") + "\n"
    }
}

static STATE: RwLock<Option<ModsConfig>> = RwLock::new(None);

fn read() -> RwLockReadGuard<'static, Option<ModsConfig>> {
    STATE.read().unwrap_or_else(|e| e.into_inner())
}

/// A copy of the whole configuration.
pub fn get() -> ModsConfig {
    read().clone().unwrap_or_default()
}

/// Read something of the configuration for a hook; `None` while the mods are
/// switched off (or before [`load`]).
pub fn active<R>(f: impl FnOnce(&ModsConfig) -> R) -> Option<R> {
    read().as_ref().filter(|c| c.enabled).map(f)
}

/// Replace the configuration (in memory).
pub fn set(mut c: ModsConfig) {
    c.sanitise();
    *STATE.write().unwrap_or_else(|e| e.into_inner()) = Some(c);
}

pub fn path() -> PathBuf {
    ssx3_core::platform_paths::save_file(
        "SSX3_MODS_CONFIG",
        "ssx3-mods.json",
        PathBuf::from("saves/ssx3-mods.json"),
    )
}

/// The configuration in `path`. A file that cannot be used is moved to
/// `<name>.invalid` first, so that the next save does not destroy it.
fn load_from(path: &Path) -> ModsConfig {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return ModsConfig::default(),
        Err(e) => {
            eprintln!("[mods] {}: {e}", path.display());
            String::new()
        }
    };
    ModsConfig::from_json(&text).unwrap_or_else(|e| {
        let aside = path.with_extension("json.invalid");
        eprintln!(
            "[mods] {} ignored ({e}); kept as {}",
            path.display(),
            aside.display()
        );
        if let Err(e) = std::fs::rename(path, &aside) {
            eprintln!("[mods] {}: {e}", aside.display());
        }
        ModsConfig::default()
    })
}

/// Write through a temporary file: a crash leaves the old one whole.
fn save_to(path: &Path, c: &ModsConfig) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, c.to_json())?;
    std::fs::rename(&tmp, path)
}

pub fn load() {
    set(load_from(&path()));
}

pub fn save() {
    let path = path();
    if let Err(e) = save_to(&path, &get()) {
        eprintln!("[mods] {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssx3-mods-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_saved_configuration_comes_back() {
        let d = dir("roundtrip");
        let p = d.join("mods.json");
        let mut c = ModsConfig::default();
        c.qol.dj_language = DjLanguage::Fr;
        c.graphics_env.fog_end = 4.0;
        save_to(&p, &c).unwrap();
        assert_eq!(load_from(&p), c);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn missing_fields_take_defaults_and_values_are_clamped() {
        let c = ModsConfig::from_json(
            r#"{"graphics_env": {"fog_start": 1000, "z_far_multiplier": 0}, "unknown": 1}"#,
        )
        .unwrap();
        assert_eq!(c.graphics_env.fog_start, 10.0);
        assert_eq!(c.graphics_env.z_far_multiplier, 1.0);
        assert_eq!(c.combo_vfx, ComboVfx::default());
        let mut c = ModsConfig::default();
        c.graphics_env.fog_end = f32::NAN;
        c.sanitise();
        assert_eq!(c, ModsConfig::default());
    }

    #[test]
    fn a_broken_or_newer_file_is_kept_aside() {
        for text in ["{ nope", r#"{"version": 99}"#] {
            let d = dir("broken");
            let p = d.join("mods.json");
            std::fs::write(&p, text).unwrap();
            assert_eq!(load_from(&p), ModsConfig::default());
            assert!(!p.exists());
            let kept = std::fs::read_to_string(d.join("mods.json.invalid")).unwrap();
            assert_eq!(kept, text);
            std::fs::remove_dir_all(d).unwrap();
        }
    }
}
