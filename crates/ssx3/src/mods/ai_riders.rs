// SPDX-License-Identifier: MIT
//! Computer riders: rubber banding, one personality per rider (attributes and
//! skills), and blockers. Details: `docs/mods/ai-riders.md`.
//!
//! The game's line-ups, bodies and saves are never changed: a profile is only
//! an answer given for a computer rider when the game asks for its attributes
//! or its skills.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use serde::Deserialize;
use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_game_base::gamemode::read_race_handler;
use ssx3_game_base::race::rider_owner::{OWN_FIELDS, read_computer_fields, with_computer_fields};
use ssx3_game_base::race::{read_rider, with_rider};
use ssx3_game_base::tick;
use ssx3_game_base::vbase::vbase;

#[cfg(not(test))]
use super::config;
use super::config::{AiRiders, Blockers, Difficulty, Field, ModsConfig, RubberBand};
use super::controls::keep_call;
use super::{Module, Status, at};

pub const MODULE: Module = Module {
    title: "Adversaires",
    summary: "Rubber banding, caractère de chaque rider et gêneurs.",
    status: Status::Active,
    points: &[
        at(COMPUTE_RUBBER_BAND, "ComputerActorRider_ComputeRubberBand"),
        at(INIT_DIFFICULTY, "ComputerActorRider_InitDifficulty"),
        at(GET_STEER_TARGET, "ComputerActorRider_GetSteerTarget"),
        at(SHOULD_ATTACK_BACK, "ComputerActorRider_ShouldAttackBack"),
        at(PICK_OPPONENTS, "GMHandler1_PickOpponents"),
        at(RAISE_DIFFICULTY, "BENewPlayerInt_RaiseDifficulty"),
        at(LOWER_DIFFICULTY, "BENewPlayerInt_LowerDifficulty"),
        at(0x0014_8410, "BECharInt_GetAttrib0"),
        at(0x0014_84e0, "BECharInt_GetAttrib1"),
        at(0x0014_85b0, "BECharInt_GetAttrib2"),
        at(0x0014_8680, "BECharInt_GetAttrib3"),
        at(0x0014_8750, "BECharInt_GetAttrib4"),
        at(0x0014_8820, "BECharInt_GetAttrib5"),
        at(0x0014_88f0, "BECharInt_GetAttrib6"),
        at(0x0014_94c0, "BECharInt_GetAttrib0Factor"),
        at(0x0014_93d8, "BECharInt_GetAttrib1Factor"),
        at(0x0014_9690, "BECharInt_GetAttrib2Factor"),
        at(0x0014_8d80, "BECharInt_GetAttrib3Factor"),
        at(0x0014_8e68, "BECharInt_GetAttrib3Factor_2"),
        at(0x0014_95a8, "BECharInt_GetAttrib4Factor"),
        at(0x0014_8f50, "BECharInt_GetAttrib5Factor"),
        at(0x0014_9038, "BECharInt_GetAttrib5Factor_2"),
        at(0x0014_9120, "BECharInt_GetAttrib6Factor"),
        at(0x0014_9208, "BECharInt_GetAttrib6Factor_2"),
        at(0x0014_92f0, "BECharInt_GetAttrib6Factor_3"),
    ],
    install,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let a = &mut c.ai_riders;
    choice(
        ui,
        "Difficulté",
        &mut a.difficulty,
        &[
            (Difficulty::Original, "Original"),
            (Difficulty::Hard, "Difficile"),
            (Difficulty::Expert, "Expert"),
            (Difficulty::Legend, "Légende"),
        ],
    );
    ui.label(
        egui::RichText::new(
            "Difficile et Expert suivent ton niveau d'attributs ; en Légende, tous les \
             adversaires sont au maximum. Compte à partir de la prochaine épreuve.",
        )
        .weak(),
    );
    ui.separator();
    choice(
        ui,
        "Rubber banding",
        &mut a.rubber_band,
        &[
            (RubberBand::Original, "Original"),
            (RubberBand::Off, "Désactivé"),
            (RubberBand::Fair, "Équitable"),
        ],
    );
    ui.label(
        egui::RichText::new(
            "Équitable : la vitesse n'est jamais truquée ; un rider à la traîne prend \
             seulement un peu plus de risques.",
        )
        .weak(),
    );
    ui.checkbox(&mut a.freeze_difficulty, "Figer la difficulté cachée");
    ui.separator();
    ui.checkbox(&mut a.personalities, "Un caractère par rider");
    ui.add_enabled_ui(a.personalities, |ui| {
        choice(
            ui,
            "Peloton",
            &mut a.field,
            &[
                (Field::Originals, "Originaux"),
                (Field::Mixed, "Varié"),
                (Field::Speeders, "Fonceurs"),
                (Field::Freestylers, "Freestylers"),
                (Field::Technicians, "Techniciens"),
                (Field::Brawlers, "Bagarreurs"),
                (Field::Blockers, "Gêneurs"),
            ],
        );
        choice(
            ui,
            "Les gêneurs barrent la route",
            &mut a.blockers,
            &[
                (Blockers::Never, "Jamais"),
                (Blockers::Sometimes, "Parfois"),
                (Blockers::Often, "Souvent"),
                (Blockers::Always, "Toujours"),
            ],
        );
    });
    ui.label(egui::RichText::new("Le peloton change à la prochaine épreuve.").weak());
}

fn choice<T: PartialEq + Copy>(ui: &mut egui::Ui, label: &str, v: &mut T, all: &[(T, &str)]) {
    ui.label(label);
    ui.horizontal_wrapped(|ui| {
        for (value, name) in all {
            ui.radio_value(v, *value, *name);
        }
    });
}

/// Something of the settings; `None` with the mods off.
#[cfg(not(test))]
fn setting<R>(f: impl FnOnce(&AiRiders) -> R) -> Option<R> {
    config::active(|c| f(&c.ai_riders))
}

/// The tests have settings of their own: the configuration is shared by all.
#[cfg(test)]
fn setting<R>(f: impl FnOnce(&AiRiders) -> R) -> Option<R> {
    tests::SETTINGS.with_borrow(|s| s.as_ref().map(f))
}

// --- The game's functions. ---

/// `float ComputerActorRider_ComputeRubberBand(actor)`: called by each
/// computer rider at each tick, just before it thinks.
const COMPUTE_RUBBER_BAND: u32 = 0x0010_def0;
/// `ComputerActorRider_InitDifficulty(actor)`: sets the skills afresh.
const INIT_DIFFICULTY: u32 = 0x0010_c758;
/// `ComputerActorRider_GetSteerTarget(out, actor)`.
const GET_STEER_TARGET: u32 = 0x0010_0610;
/// `ComputerActorRider_ShouldAttackBack(actor)`.
const SHOULD_ATTACK_BACK: u32 = 0x0010_da10;
/// `GMHandler1_PickOpponents(handler)`: the draw of a single-player race.
const PICK_OPPONENTS: u32 = 0x0023_a4f0;
/// `BENewPlayerInt_RaiseDifficulty(self, which)` and `LowerDifficulty`.
const RAISE_DIFFICULTY: u32 = 0x0014_7d20;
const LOWER_DIFFICULTY: u32 = 0x0014_7e18;
/// `ComputerActorRider_GetHumanRider(actor)`: 0 when there is none.
const GET_HUMAN_RIDER: u32 = 0x0010_deb0;
/// `BE_GetRiderProfile(player)`: whose record holds the attributes; 2 for a
/// computer rider.
const GET_PROFILE: u32 = 0x0014_a0e0;
const COMPUTER: u32 = 2;
/// `BE_GetRiderCharacter(player)` and `BE_GetRiderAltCharacter(player)`.
const GET_CHARACTER: u32 = 0x0014_a080;
const GET_APPEARANCE: u32 = 0x0014_a0b0;

/// The rider word of a computer actor.
const ACTOR_RIDER: u32 = 0x18;
/// `BENewPlayerInt_GetHumanRider(self, second)`: negative when there is none.
const GET_HUMAN_PLAYER: u32 = 0x0014_6e98;
/// `BECharInt_GetOverallRating(self, player)`: the mean level, 1 at least.
const GET_OVERALL_RATING: u32 = 0x0014_8950;
/// The race's own choice of lines for the computer riders; 4 or 5 imposes it.
const PATH_OVERRIDE: u32 = 0x0053_5bc8 + 0x4a;
/// The play mode byte; 2: several players.
const PLAY_MODE: u32 = 0x0053_5c11;
const SEVERAL_PLAYERS: u8 = 2;
/// Cheat bits; bit 2 maxes the computer riders.
const CHEATS: u32 = 0x0053_08d0;
const CHEAT_MAX_AI: u32 = 1 << 2;
/// The short names of the hidden riders (appearances 10 to 29), 8 bytes each.
const HIDDEN_NAMES: u32 = 0x0043_fa38;
const HIDDEN: std::ops::Range<u32> = 10..30;
/// The characters' best level of each attribute, 15 bytes per character.
const BEST_LEVELS: u32 = 0x0053_08e0;

/// One metre in the game's units.
const METRE: f32 = 100.0;

// --- The profiles. ---

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Origin {
    Original,
    Hidden,
    Invented,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    Original,
    Speeder,
    Freestyler,
    Technician,
    Brawler,
    Blocker,
    Boss,
}

/// The ten characters, in the game's order.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Base {
    Moby,
    Kaori,
    Allegra,
    Mac,
    Zoe,
    Griff,
    Elise,
    Nate,
    Psymon,
    Viggo,
}

/// Levels added to the seven attributes on the last peak.
#[derive(Clone, Copy, Debug, Deserialize)]
struct Attributes {
    acceleration: i32,
    edging: i32,
    speed: i32,
    spin: i32,
    stability: i32,
    toughness: i32,
    tricks: i32,
}

impl Attributes {
    /// The game numbers them this way: read from what each one acts on, to be
    /// confirmed on the attribute screen.
    fn get(&self, index: usize) -> i32 {
        [
            self.edging,
            self.speed,
            self.acceleration,
            self.spin,
            self.stability,
            self.toughness,
            self.tricks,
        ][index]
    }
}

#[derive(Debug, Deserialize)]
struct Profile {
    name: String,
    origin: Origin,
    base: Base,
    role: Role,
    attributes: Attributes,
    aggression: f32,
    trick_skill: f32,
    retaliation: f32,
    blocking: f32,
    shortcuts: bool,
}

#[derive(Deserialize)]
struct Profiles {
    riders: Vec<Profile>,
}

static PROFILES: LazyLock<Vec<Profile>> = LazyLock::new(|| {
    let text = include_str!("../../../../docs/mods/rider-profiles.json");
    let p: Profiles = serde_json::from_str(text).expect("a test reads this file");
    p.riders
});

/// A well-mixed number out of two (splitmix64's finaliser).
fn mix(a: u32, b: u32) -> u32 {
    let mut z = ((a as u64) << 32 | b as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)) as u32
}

/// Which draw of profiles is in use; a new one with each race's line-up.
static DRAW: AtomicU32 = AtomicU32::new(0);

fn pick(of: impl Fn(&Profile) -> bool, id: u32) -> Option<&'static Profile> {
    let n = PROFILES.iter().filter(|p| of(p)).count();
    let k = mix(DRAW.load(Ordering::Relaxed), id) as usize % n.max(1);
    PROFILES.iter().filter(|p| of(p)).nth(k)
}

/// Letters and digits only, in lower case.
fn plain(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The hidden rider the game calls `short` (its names are cut to 7 letters).
fn hidden_named(short: &str) -> Option<&'static Profile> {
    let short = plain(short);
    let mut found = PROFILES
        .iter()
        .filter(|p| p.origin == Origin::Hidden && plain(&p.name).starts_with(&short));
    match (short.len() >= 2, found.next(), found.next()) {
        (true, Some(p), None) => Some(p),
        _ => None,
    }
}

/// The profile of a rider, by its character and its hidden appearance (whose
/// short name is `hidden`). The same rider keeps it through an event's heats.
fn profile_of(
    field: Field,
    character: u32,
    appearance: u32,
    hidden: Option<&str>,
) -> Option<&'static Profile> {
    let id = if hidden.is_some() {
        appearance
    } else {
        character
    };
    let role = match field {
        Field::Originals | Field::Mixed => {
            if let Some(name) = hidden {
                return hidden_named(name);
            }
            return pick(
                |p| {
                    p.base as u32 == character
                        && match p.origin {
                            Origin::Original => true,
                            // The boss waits for his looks: nothing would tell
                            // the player who he is.
                            Origin::Invented => field == Field::Mixed && p.role != Role::Boss,
                            Origin::Hidden => false,
                        }
                },
                id,
            );
        }
        Field::Speeders => Role::Speeder,
        Field::Freestylers => Role::Freestyler,
        Field::Technicians => Role::Technician,
        Field::Brawlers => Role::Brawler,
        Field::Blockers => Role::Blocker,
    };
    // The bodies stay those of the game's draw: one of this role on the same
    // character if there is one, else any of this role.
    let own = |p: &Profile| p.role == role && p.base as u32 == character;
    match hidden {
        None => pick(own, id).or_else(|| pick(|p| p.role == role, id)),
        Some(_) => pick(|p| p.role == role, id),
    }
}

fn is_computer(c: &mut Cpu, player: u32) -> Result<bool, Unwound> {
    Ok(gcall(c, GET_PROFILE, [player])? == COMPUTER)
}

/// The profile of player slot `player`; `None` for a human, or switched off.
fn profile(c: &mut Cpu, player: u32) -> Result<Option<&'static Profile>, Unwound> {
    let Some(field) = setting(|a| a.personalities.then_some(a.field)).flatten() else {
        return Ok(None);
    };
    if !is_computer(c, player)? {
        return Ok(None);
    }
    let character = gcall(c, GET_CHARACTER, [player])?;
    let appearance = gcall(c, GET_APPEARANCE, [player])?;
    let name = HIDDEN.contains(&appearance).then(|| {
        (0..8)
            .map(|i| c.bus.read8(HIDDEN_NAMES + 8 * appearance + i))
            .take_while(|b| *b != 0)
            .map(char::from)
            .collect::<String>()
    });
    Ok(profile_of(field, character, appearance, name.as_deref()))
}

// --- What a tick keeps for each rider. ---

#[derive(Clone, Copy)]
struct Tick {
    /// What the fair mode has added to the aggression and the trick skill.
    added: (f32, f32),
    /// Seconds spent with the human in reach, for the blocking windows.
    clock: f32,
    /// Blocking the human now.
    blocking: bool,
    /// The grudge the game had against someone when the blocking began.
    grudge: (i32, i32),
}

impl Tick {
    const NEW: Tick = Tick {
        added: (0.0, 0.0),
        clock: 0.0,
        blocking: false,
        grudge: (0, -1),
    };
}

static TICKS: Mutex<[Tick; 6]> = Mutex::new([Tick::NEW; 6]);

fn ticks() -> MutexGuard<'static, [Tick; 6]> {
    TICKS.lock().unwrap_or_else(|e| e.into_inner())
}

fn actor_rider(c: &mut Cpu, actor: u32) -> (u32, usize) {
    let rider = vbase(c, actor + ACTOR_RIDER);
    (rider, read_rider(c, rider, |r| r.ai_index) as usize)
}

// --- The hooks. ---

static RUBBER_BAND: Prev = Prev::new();
static INIT: Prev = Prev::new();
static STEER_TARGET: Prev = Prev::new();
static ATTACK_BACK: Prev = Prev::new();
static OPPONENTS: Prev = Prev::new();
static RAISE: Prev = Prev::new();
static LOWER: Prev = Prev::new();

macro_rules! attribute_hooks {
    ($($addr:literal $prev:ident $name:ident $body:ident $index:literal;)*) => {
        $(
            static $prev: Prev = Prev::new();
            fn $name(c: &mut Cpu) {
                $body(c, $index, &$prev)
            }
        )*

        fn install_attributes(h: &mut Hooks<'_>) -> Result<(), HookError> {
            $(h.chain($addr, $name, &$prev)?;)*
            Ok(())
        }
    };
}

attribute_hooks! {
    0x0014_8410 LEVEL_0 level_0 level 0;
    0x0014_84e0 LEVEL_1 level_1 level 1;
    0x0014_85b0 LEVEL_2 level_2 level 2;
    0x0014_8680 LEVEL_3 level_3 level 3;
    0x0014_8750 LEVEL_4 level_4 level 4;
    0x0014_8820 LEVEL_5 level_5 level 5;
    0x0014_88f0 LEVEL_6 level_6 level 6;
    0x0014_94c0 FACTOR_0 factor_0 factor 0;
    0x0014_93d8 FACTOR_1 factor_1 factor 1;
    0x0014_9690 FACTOR_2 factor_2 factor 2;
    0x0014_8d80 FACTOR_3 factor_3 factor 3;
    0x0014_8e68 FACTOR_3B factor_3b factor 3;
    0x0014_95a8 FACTOR_4 factor_4 factor 4;
    0x0014_8f50 FACTOR_5 factor_5 factor 5;
    0x0014_9038 FACTOR_5B factor_5b factor 5;
    0x0014_9120 FACTOR_6 factor_6 factor 6;
    0x0014_9208 FACTOR_6B factor_6b factor 6;
    0x0014_92f0 FACTOR_6C factor_6c factor 6;
}

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(COMPUTE_RUBBER_BAND, rubber_band, &RUBBER_BAND)?;
    h.chain(INIT_DIFFICULTY, init_difficulty, &INIT)?;
    h.chain(GET_STEER_TARGET, steer_target, &STEER_TARGET)?;
    h.chain(SHOULD_ATTACK_BACK, attack_back, &ATTACK_BACK)?;
    h.chain(PICK_OPPONENTS, pick_opponents, &OPPONENTS)?;
    h.chain(RAISE_DIFFICULTY, raise_difficulty, &RAISE)?;
    h.chain(LOWER_DIFFICULTY, lower_difficulty, &LOWER)?;
    install_attributes(h)
}

/// Run the wrapped function; false when it did not come back to its caller.
fn returned(c: &mut Cpu, prev: &Prev) -> bool {
    let back = c.g[RA][0] as u32;
    prev.call(c);
    c.pc == back
}

fn go_back(c: &mut Cpu) {
    c.pc = c.g[RA][0] as u32;
}

/// Each line-up the game draws brings another draw of the profiles, without
/// touching the game's own random numbers.
fn pick_opponents(c: &mut Cpu) {
    let handler = c.g[A0][0] as u32;
    if returned(c, &OPPONENTS) {
        let seed = read_race_handler(c, handler, |h| {
            h.lineup.iter().flatten().fold(0, |s, v| mix(s, *v as u32))
        });
        DRAW.store(seed, Ordering::Relaxed);
    }
}

// --- The difficulty. ---

/// What a difficulty asks of every computer rider.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Demand {
    /// Levels above the peak's or the player's own, whichever is higher.
    levels: i32,
    /// The least aggression: a rider boosts above 50.
    aggression: f32,
    /// Added to the trick skill.
    tricks: f32,
    /// Shortcuts and the best lines, and no easing off when ahead.
    merciless: bool,
}

fn demand(d: Difficulty) -> Option<Demand> {
    let (levels, aggression, tricks, merciless) = match d {
        Difficulty::Original => return None,
        Difficulty::Hard => (2, 60.0, 0.15, false),
        Difficulty::Expert => (4, 80.0, 0.3, true),
        // Past every maximum, even with a profile's worst offset.
        Difficulty::Legend => (14, 100.0, 1.0, true),
    };
    Some(Demand {
        levels,
        aggression,
        tricks,
        merciless,
    })
}

fn demanded() -> Option<Demand> {
    setting(|a| demand(a.difficulty)).flatten()
}

/// The player's mean level at the start of the event; 0 before any.
static PLAYER_LEVEL: AtomicU32 = AtomicU32::new(0);

/// Read again for each rider the game sets up: the answer is the same.
fn read_player_level(c: &mut Cpu) -> Result<(), Unwound> {
    let player = gcall(c, GET_HUMAN_PLAYER, [0, 0])?;
    let level = if (player as i32) < 0 {
        0
    } else {
        gcall(c, GET_OVERALL_RATING, [0, player])?
    };
    PLAYER_LEVEL.store(level, Ordering::Relaxed);
    Ok(())
}

/// An attribute byte of a computer rider with the difficulty in force.
fn raised(value: i32) -> i32 {
    let player = PLAYER_LEVEL.load(Ordering::Relaxed) as i32;
    demanded().map_or(value, |d| value.max(5 * player) + 5 * d.levels)
}

// --- Attributes. ---

/// An attribute byte (five per level) with a profile's offset: a third of it
/// on the first peak, two thirds on the second. Never under half a level.
fn shaped(value: i32, offset: i32, best: i32) -> i32 {
    let thirds = match value / 5 {
        i32::MIN..=2 => 1,
        3..=5 => 2,
        _ => 3,
    };
    let levels = (offset as f32 * thirds as f32 / 3.0 + 0.5).floor() as i32;
    (value + 5 * levels).clamp(2, (5 * best).max(2))
}

fn best_level(c: &mut Cpu, player: u32, index: usize) -> Result<i32, Unwound> {
    let character = gcall(c, GET_CHARACTER, [player])?;
    Ok(c.bus.read8(BEST_LEVELS + 15 * character + index as u32) as i8 as i32)
}

/// The attribute byte `value` of `player`, as the settings make it.
fn attribute(c: &mut Cpu, player: u32, index: usize, value: i32) -> Result<i32, Unwound> {
    if !is_computer(c, player)? {
        return Ok(value);
    }
    let base = raised(value);
    let offset = profile(c, player)?.map_or(0, |p| p.attributes.get(index));
    if base == value && offset == 0 {
        return Ok(value);
    }
    Ok(shaped(base, offset, best_level(c, player, index)?))
}

/// `int BECharInt_GetAttribN(self, player)`.
fn level(c: &mut Cpu, index: usize, prev: &Prev) {
    let player = c.g[A1][0] as u32;
    if !returned(c, prev) {
        return;
    }
    let value = c.g[V0][0] as u32 as i32;
    let new = keep_call(c, |c| attribute(c, player, index, value));
    if let Ok(new) = new {
        c.g[V0][0] = new as i64 as u64;
    }
}

/// `float BECharInt_GetAttribNFactor(self, player, value)`: the share of the
/// character's best level. A positive `value` replaces the rider's own.
fn factor(c: &mut Cpu, index: usize, prev: &Prev) {
    let (player, given) = (c.g[A1][0] as u32, c.g[A2][0] as i64);
    if !returned(c, prev) || given > 0 {
        return;
    }
    let (share, answer) = (f32::from_bits(c.f[0]), c.g[V0][0]);
    let new = keep_call(c, |c| {
        let best = best_level(c, player, index)?;
        if best <= 0 {
            return Ok::<_, Unwound>(share);
        }
        let value = (share * best as f32).round() as i32 * 5;
        let new = attribute(c, player, index, value)?;
        if new == value {
            return Ok(share);
        }
        Ok(new as f32 / (5 * best) as f32)
    });
    if let Ok(new) = new {
        c.f[0] = new.to_bits();
        c.g[V0][0] = answer;
    }
}

// --- Skills. ---

fn init_difficulty(c: &mut Cpu) {
    let actor = c.g[A0][0] as u32;
    if !returned(c, &INIT) {
        return;
    }
    let answer = c.g[V0][0];
    let (rider, player) = actor_rider(c, actor);
    if let Some(t) = ticks().get_mut(player) {
        if t.blocking {
            set_grudge(c, rider, t.grudge);
        }
        *t = Tick::NEW;
    }
    let maxed = c.bus.read32(CHEATS) & CHEAT_MAX_AI != 0;
    let Ok(own) = keep_call(c, |c| {
        read_player_level(c)?;
        profile(c, player as u32)
    }) else {
        return;
    };
    if !maxed {
        if let Some(p) = own {
            with_computer_fields(c, actor + OWN_FIELDS, |f| {
                f.rider_difficulty = (f.rider_difficulty + p.aggression).clamp(0.0, 100.0);
                f.trick_difficulty = (f.trick_difficulty + p.trick_skill).clamp(0.0, 1.0);
                f.should_take_shortcuts |= p.shortcuts as i32;
            });
        }
        harden(c, actor, player);
    }
    c.g[V0][0] = answer;
}

/// The skills the difficulty asks for. The lines are those of the game's own
/// "best riders" cheat: class 2 for the first two, class 1 for the others.
fn harden(c: &mut Cpu, actor: u32, player: usize) {
    let Some(d) = demanded() else {
        return;
    };
    let imposed = matches!(c.bus.read8(PATH_OVERRIDE), 4 | 5);
    let line = if d.merciless && player <= 2 { 2 } else { 1 };
    with_computer_fields(c, actor + OWN_FIELDS, |f| {
        f.rider_difficulty = f.rider_difficulty.max(d.aggression);
        f.trick_difficulty = (f.trick_difficulty + d.tricks).min(1.0);
        if !imposed {
            f.path_difficulty = f.path_difficulty.max(line);
        }
        f.should_take_shortcuts |= d.merciless as i32;
    });
}

/// The game decides to hit back one time out of four and keeps the decision
/// for two seconds: decide again with the rider's own chance.
fn attack_back(c: &mut Cpu) {
    let own = c.g[A0][0] as u32 + OWN_FIELDS;
    let actor = c.g[A0][0] as u32;
    let before = read_computer_fields(c, own, |f| f.block_timer);
    if !returned(c, &ATTACK_BACK) {
        return;
    }
    let after = read_computer_fields(c, own, |f| f.block_timer);
    if before > 0.0 || after <= 0.0 {
        return;
    }
    let (_, player) = actor_rider(c, actor);
    let Ok(Some(p)) = keep_call(c, |c| profile(c, player as u32)) else {
        return;
    };
    static ROLLS: AtomicU32 = AtomicU32::new(0);
    let n = ROLLS.fetch_add(1, Ordering::Relaxed);
    let roll = mix(DRAW.load(Ordering::Relaxed), n) % 100;
    let hit = ((roll as f32) < p.retaliation * 100.0) as i32;
    with_computer_fields(c, own, |f| f.should_i_block = hit);
}

fn raise_difficulty(c: &mut Cpu) {
    difficulty_step(c, &RAISE)
}

fn lower_difficulty(c: &mut Cpu) {
    difficulty_step(c, &LOWER)
}

/// The hidden difficulty follows the player's wins and losses, unless frozen.
fn difficulty_step(c: &mut Cpu, prev: &Prev) {
    if setting(|a| a.freeze_difficulty) == Some(true) {
        return go_back(c);
    }
    prev.call(c)
}

// --- Each tick: rubber banding and blocking. ---

/// The most the fair mode adds to or takes from the aggression (0 to 100) and
/// the trick skill (0 to 1), with a gap of `FAIR_GAP`.
const FAIR_MOST: (f32, f32) = (15.0, 0.15);
const FAIR_GAP: f32 = 500.0 * METRE;
/// The fair mode fades out between these distances to the finish.
const FAIR_FADE: (f32, f32) = (500.0 * METRE, 1500.0 * METRE);

/// How much bolder (1) or more careful (-1) a rider gets: `gap` is how far it
/// is ahead of the human, `to_finish` what it has left to ride.
fn boldness(gap: f32, to_finish: f32) -> f32 {
    let (none, full) = FAIR_FADE;
    let fade = ((to_finish - none) / (full - none)).clamp(0.0, 1.0);
    -(gap / FAIR_GAP).clamp(-1.0, 1.0) * fade
}

fn rubber_band(c: &mut Cpu) {
    let actor = c.g[A0][0] as u32;
    let mode = setting(|a| a.rubber_band).unwrap_or(RubberBand::Original);
    if keep_call(c, |c| tick_rider(c, actor, mode)).is_err() {
        return;
    }
    if mode == RubberBand::Original {
        return RUBBER_BAND.call(c);
    }
    c.f[0] = 1.0f32.to_bits();
    go_back(c);
}

fn tick_rider(c: &mut Cpu, actor: u32, mode: RubberBand) -> Result<(), Unwound> {
    let (rider, player) = actor_rider(c, actor);
    let Some(mut t) = ticks().get(player).copied() else {
        return Ok(());
    };
    let alone = c.bus.read8(PLAY_MODE) != SEVERAL_PLAYERS;
    let human = if alone {
        gcall(c, GET_HUMAN_RIDER, [actor])?
    } else {
        0
    };
    let mut bold = 0.0;
    let mut block = false;
    if human != 0 {
        let to_finish = read_rider(c, rider, |r| r.dist_to_finish);
        let gap = read_rider(c, human, |r| r.dist_to_finish) - to_finish;
        if mode == RubberBand::Fair {
            bold = boldness(gap, to_finish);
            if demanded().is_some_and(|d| d.merciless) {
                bold = bold.max(0.0);
            }
        }
        block = wants_to_block(c, rider, human, player, gap, to_finish, &mut t)?;
    }
    lean(c, actor, bold, &mut t);
    if human != 0 {
        hold_grudge(c, rider, human, block, &mut t);
    }
    ticks()[player] = t;
    Ok(())
}

/// Bring what the fair mode adds to the skills to its value for `bold`.
fn lean(c: &mut Cpu, actor: u32, bold: f32, t: &mut Tick) {
    let want = (bold * FAIR_MOST.0, bold * FAIR_MOST.1);
    let settled = (want.0 - t.added.0).abs() < 0.5 && (want.1 - t.added.1).abs() < 0.005;
    if settled && bold != 0.0 || want == t.added {
        return;
    }
    let added = t.added;
    t.added = with_computer_fields(c, actor + OWN_FIELDS, |f| {
        let base = (f.rider_difficulty - added.0, f.trick_difficulty - added.1);
        f.rider_difficulty = (base.0 + want.0).clamp(0.0, 100.0);
        f.trick_difficulty = (base.1 + want.1).clamp(0.0, 1.0);
        (f.rider_difficulty - base.0, f.trick_difficulty - base.1)
    });
}

// --- Blocking. ---

/// A blocker acts on a human this close behind it.
const BLOCK_REACH: f32 = 20.0 * METRE;
/// Nothing in the last metres.
const BLOCK_NOT_NEAR_FINISH: f32 = 300.0 * METRE;
/// The furthest a blocker leaves its own line, and how far ahead it aims.
const BLOCK_SIDE: f32 = 5.0 * METRE;

/// Seconds of blocking, then of rest.
fn window(b: Blockers) -> Option<(f32, f32)> {
    match b {
        Blockers::Never => None,
        Blockers::Sometimes => Some((3.0, 12.0)),
        Blockers::Often => Some((5.0, 5.0)),
        Blockers::Always => Some((1.0, 0.0)),
    }
}

fn wants_to_block(
    c: &mut Cpu,
    rider: u32,
    human: u32,
    player: usize,
    gap: f32,
    to_finish: f32,
    t: &mut Tick,
) -> Result<bool, Unwound> {
    let Some((on, off)) = setting(|a| window(a.blockers)).flatten() else {
        return Ok(false);
    };
    let other = read_rider(c, human, |r| r.ai_index) as usize;
    let distance = read_rider(c, rider, |r| r.relations.get(other).map(|p| p.distance));
    let behind = gap > 0.0 && distance.is_some_and(|d| d < BLOCK_REACH);
    if !behind || to_finish < BLOCK_NOT_NEAR_FINISH {
        return Ok(false);
    }
    let Some(p) = profile(c, player as u32)? else {
        return Ok(false);
    };
    if p.blocking <= 0.0 {
        return Ok(false);
    }
    t.clock += tick::dt(c);
    if off == 0.0 {
        return Ok(true);
    }
    // One blocker at a time, except with "always".
    let taken = (ticks().iter().enumerate()).any(|(i, o)| i != player && o.blocking);
    Ok(!taken && t.clock % (on + off) < on * p.blocking)
}

fn set_grudge(c: &mut Cpu, rider: u32, (on, against): (i32, i32)) {
    with_rider(c, rider, |r| {
        r.pissed_off = on;
        r.pissed_ai_index = against;
    });
}

/// While it blocks, a rider holds a grudge against the human: the game's own
/// word for a rival, which makes it pick them as its target.
fn hold_grudge(c: &mut Cpu, rider: u32, human: u32, block: bool, t: &mut Tick) {
    if block {
        if !t.blocking {
            t.grudge = read_rider(c, rider, |r| (r.pissed_off, r.pissed_ai_index));
        }
        let human = read_rider(c, human, |r| r.ai_index);
        set_grudge(c, rider, (1, human));
    } else if t.blocking {
        set_grudge(c, rider, t.grudge);
    }
    t.blocking = block;
}

/// The point of the human's line next to `target`, at most `BLOCK_SIDE` away
/// from it. `None` when the human hardly moves.
fn on_their_line(target: [f32; 4], position: [f32; 4], velocity: [f32; 4]) -> Option<[f32; 4]> {
    let speed = velocity[0].hypot(velocity[1]);
    if speed < METRE {
        return None;
    }
    let dir = [velocity[0] / speed, velocity[1] / speed];
    let to = [target[0] - position[0], target[1] - position[1]];
    let along = to[0] * dir[0] + to[1] * dir[1];
    let side = [along * dir[0] - to[0], along * dir[1] - to[1]];
    let far = side[0].hypot(side[1]);
    let k = if far > BLOCK_SIDE {
        BLOCK_SIDE / far
    } else {
        1.0
    };
    Some([
        target[0] + side[0] * k,
        target[1] + side[1] * k,
        target[2],
        target[3],
    ])
}

/// With its rival behind, the game steers a computer rider back to its path:
/// a blocker goes for the human's line instead.
fn steer_target(c: &mut Cpu) {
    let (out, actor) = (c.g[A0][0] as u32, c.g[A1][0] as u32);
    if !returned(c, &STEER_TARGET) {
        return;
    }
    let (_, player) = actor_rider(c, actor);
    if !ticks().get(player).is_some_and(|t| t.blocking) {
        return;
    }
    let answer = c.g[V0][0];
    let human = keep_call(c, |c| gcall(c, GET_HUMAN_RIDER, [actor]));
    if let Ok(human) = human
        && human != 0
    {
        let (position, velocity) = read_rider(c, human, |r| (r.position, r.velocity));
        let target = [0, 4, 8, 12].map(|i| f32::from_bits(c.bus.read32(out + i)));
        if let Some(line) = on_their_line(target, position, velocity) {
            for (i, v) in line.iter().enumerate() {
                c.bus.write32(out + 4 * i as u32, v.to_bits());
            }
        }
    }
    c.g[V0][0] = answer;
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use ssx3_engine::ssx3_plugin::Slots;
    use ssx3_game_base::difftest::{DATA, GAME_GP, RA as BACK, fresh};
    use ssx3_game_base::gamemode::with_race_handler;
    use ssx3_game_base::race::{Ai, GameModule};

    thread_local! {
        pub(super) static SETTINGS: RefCell<Option<AiRiders>> = const { RefCell::new(None) };
    }

    /// The draw and the ticks are shared: one machine at a time.
    static ONE: Mutex<()> = Mutex::new(());

    const ACTOR: u32 = DATA + 0x1000;
    const RIDER: u32 = DATA + 0x3000;
    const HUMAN: u32 = DATA + 0x5000;
    const OUT: u32 = DATA + 0x7000;
    const APP: u32 = DATA + 0x7100;
    const MODULE_AT: u32 = DATA + 0x7400;
    const AI: u32 = DATA + 0x7800;
    const CPU_PLAYER: u32 = 3;
    const PSYMON: u32 = Base::Psymon as u32;
    const TOUGHNESS: usize = 5;
    const TRICKS: usize = 6;

    fn named(name: &str) -> &'static Profile {
        PROFILES.iter().find(|p| p.name == name).unwrap()
    }

    fn settings(field: Field) -> AiRiders {
        AiRiders {
            difficulty: Difficulty::Original,
            field,
            ..AiRiders::default()
        }
    }

    /// Player 0 is the human (Mac), player 3 a computer riding as Psymon on
    /// the last peak.
    fn machine(s: Option<AiRiders>) -> (MutexGuard<'static, ()>, Box<Cpu>) {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        SETTINGS.set(s);
        *ticks() = [Tick::NEW; 6];
        DRAW.store(0, Ordering::Relaxed);
        PLAYER_LEVEL.store(0, Ordering::Relaxed);
        let mut c = fresh();
        c.g[GP][0] = GAME_GP as u64;
        for (player, character, owner) in [(0, Base::Mac as u32, 0), (CPU_PLAYER, PSYMON, u32::MAX)]
        {
            c.bus.write32(0x0053_05b0 + 4 * player, player);
            let record = 0x0053_5b20 + 0x1c * player;
            c.bus.write32(record + 0xc, owner);
            c.bus.write32(0x0053_4fe0 + 0x1c * player + 0xc, owner);
            c.bus.write32(record + 0x10, 0);
            c.bus.write8(record + 0x11, character as u8);
            c.bus.write8(record + 0x12, 0);
            for i in 0..7 {
                let profile = if owner == 0 { 0 } else { COMPUTER };
                c.bus
                    .write8(0x0053_5538 + 70 * profile + 7 * character + i, 7 * 5);
                c.bus.write8(BEST_LEVELS + 15 * character + i, 11);
            }
        }
        c.bus.write32(ACTOR + ACTOR_RIDER, RIDER);
        for (rider, player) in [(RIDER, CPU_PLAYER), (HUMAN, 0)] {
            with_rider(&mut c, rider, |r| {
                r.ai_index = player as i32;
                r.pissed_ai_index = -1;
            });
        }
        (one, c)
    }

    fn enter(c: &mut Cpu, addr: u32, args: &[u32], f: fn(&mut Cpu)) {
        for (i, a) in args.iter().enumerate() {
            c.g[A0 + i][0] = *a as u64;
        }
        c.g[RA][0] = BACK as u64;
        c.pc = addr;
        f(c);
        assert_eq!(c.pc, BACK, "returns to the caller");
    }

    fn real(addr: u32) -> fn(&mut Cpu) {
        ssx3_game::plugin_host::GameSlots.get(addr).unwrap()
    }

    // --- The profiles. ---

    #[test]
    fn the_fifty_profiles_are_sound() {
        assert_eq!(PROFILES.len(), 50);
        for (i, p) in PROFILES.iter().enumerate() {
            let same = PROFILES.iter().filter(|q| q.name == p.name).count();
            assert_eq!(same, 1, "{}", p.name);
            assert!((0.0..=1.0).contains(&p.retaliation) && (0.0..=1.0).contains(&p.blocking));
            if i < 10 {
                assert_eq!((p.origin, p.base as usize), (Origin::Original, i));
            }
            if p.role == Role::Boss {
                continue;
            }
            // As strong as the original on each peak: only the shape changes.
            for level in [1, 4, 7] {
                let sum: i32 = (0..7)
                    .map(|k| {
                        let by = p.attributes.get(k);
                        // Far from both ends, where nothing is cut.
                        let thirds = (level + 2) / 3;
                        (by as f32 * thirds as f32 / 3.0 + 0.5).floor() as i32
                    })
                    .sum();
                assert_eq!(sum, 0, "{} at level {level}", p.name);
            }
        }
    }

    #[test]
    fn offsets_grow_with_the_peak_and_stay_in_range() {
        assert_eq!([5, 20, 35].map(|v| shaped(v, 3, 11)), [10, 30, 50]);
        assert_eq!([5, 20, 35].map(|v| shaped(v, -3, 11)), [2, 10, 20]);
        assert_eq!(shaped(35, 3, 8), 40, "never over the character's best");
    }

    #[test]
    fn each_field_draws_the_right_profiles() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut mixed = std::collections::HashSet::new();
        for draw in 0..200 {
            DRAW.store(draw, Ordering::Relaxed);
            for ch in 0..10 {
                let of = |field| profile_of(field, ch, 0, None).unwrap();
                assert_eq!(of(Field::Originals).name, PROFILES[ch as usize].name);
                assert_eq!(of(Field::Blockers).role, Role::Blocker);
                let p = of(Field::Mixed);
                assert_eq!(p.base as u32, ch);
                assert!(p.role != Role::Boss && p.origin != Origin::Hidden);
                assert_eq!(p.name, of(Field::Mixed).name, "kept through the heats");
                mixed.insert(&p.name);
            }
        }
        assert_eq!(mixed.len(), 29, "all but the hidden ones and the boss");
    }

    #[test]
    fn hidden_riders_are_known_by_their_short_name() {
        let of = |n| hidden_named(n).map(|p| p.name.as_str());
        assert_eq!(of("HIRO"), Some("Hiro"));
        assert_eq!(of("Unknown"), Some("Unknown Rider"));
        assert_eq!(of("Mac"), None, "not a hidden rider");
        assert_eq!(of(""), None);
    }

    // --- Attributes. ---

    fn read_level(c: &mut Cpu, player: u32, k: usize) -> i32 {
        let hooks: [(u32, &Prev, fn(&mut Cpu)); 7] = [
            (0x0014_8410, &LEVEL_0, level_0),
            (0x0014_84e0, &LEVEL_1, level_1),
            (0x0014_85b0, &LEVEL_2, level_2),
            (0x0014_8680, &LEVEL_3, level_3),
            (0x0014_8750, &LEVEL_4, level_4),
            (0x0014_8820, &LEVEL_5, level_5),
            (0x0014_88f0, &LEVEL_6, level_6),
        ];
        let (addr, prev, hook) = hooks[k];
        prev.set_for_host(real(addr));
        enter(c, addr, &[0, player], hook);
        c.g[V0][0] as i32
    }

    fn read_factor(c: &mut Cpu, player: u32, given: u32) -> f32 {
        FACTOR_5.set_for_host(real(0x0014_8f50));
        enter(c, 0x0014_8f50, &[0, player, given], factor_5);
        f32::from_bits(c.f[0])
    }

    #[test]
    fn a_computer_rider_has_its_own_attributes() {
        let (_one, mut c) = machine(Some(settings(Field::Originals)));
        let p = named("Psymon").attributes;
        for k in 0..7 {
            assert_eq!(read_level(&mut c, CPU_PLAYER, k), 35 + 5 * p.get(k));
            assert_eq!(read_level(&mut c, 0, k), 35, "the player's stay theirs");
        }
        assert_eq!((p.get(TOUGHNESS), p.get(TRICKS)), (3, 2));
        assert_eq!(read_factor(&mut c, CPU_PLAYER, 0), 10.0 / 11.0);
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-6, "{a} {b}");
        near(read_factor(&mut c, CPU_PLAYER, 4), 4.0 / 11.0);
        near(read_factor(&mut c, 0, 0), 7.0 / 11.0);
    }

    #[test]
    fn switched_off_the_attributes_are_the_original_ones() {
        let off = AiRiders {
            personalities: false,
            ..settings(Field::Mixed)
        };
        for s in [None, Some(off)] {
            let (_one, mut c) = machine(s);
            assert_eq!(read_level(&mut c, CPU_PLAYER, TOUGHNESS), 35);
            assert_eq!(read_factor(&mut c, CPU_PLAYER, 0), 7.0 / 11.0);
        }
    }

    // --- Skills. ---

    fn skills(c: &mut Cpu) -> (f32, f32) {
        read_computer_fields(c, ACTOR + OWN_FIELDS, |f| {
            (f.rider_difficulty, f.trick_difficulty)
        })
    }

    fn sets_the_skills(c: &mut Cpu) {
        with_computer_fields(c, c.g[A0][0] as u32 + OWN_FIELDS, |f| {
            (f.rider_difficulty, f.trick_difficulty) = (60.0, 0.5);
        });
        go_back(c);
    }

    #[test]
    fn skills_start_from_the_original_ones_each_time() {
        let (_one, mut c) = machine(Some(settings(Field::Originals)));
        INIT.set_for_host(sets_the_skills);
        for _ in 0..3 {
            enter(&mut c, INIT_DIFFICULTY, &[ACTOR], init_difficulty);
            assert_eq!(skills(&mut c), (85.0, 0.45));
        }
        c.bus.write32(CHEATS, CHEAT_MAX_AI);
        enter(&mut c, INIT_DIFFICULTY, &[ACTOR], init_difficulty);
        assert_eq!(skills(&mut c), (60.0, 0.5), "the cheat stays whole");
    }

    /// Every attribute of a player's character at `level`.
    fn put_levels(c: &mut Cpu, profile: u32, character: u32, level: u8) {
        for i in 0..7 {
            let at = 0x0053_5538 + 70 * profile + 7 * character + i;
            c.bus.write8(at, 5 * level);
        }
    }

    #[test]
    fn a_difficulty_follows_the_players_level() {
        INIT.set_for_host(sets_the_skills);
        // An early event: the computers at level 1, the player at `own`.
        let level = |difficulty, own| {
            let (_one, mut c) = machine(Some(AiRiders {
                difficulty,
                personalities: false,
                ..AiRiders::default()
            }));
            put_levels(&mut c, COMPUTER, PSYMON, 1);
            put_levels(&mut c, 0, Base::Mac as u32, own);
            enter(&mut c, INIT_DIFFICULTY, &[ACTOR], init_difficulty);
            let cpu = read_level(&mut c, CPU_PLAYER, 1);
            assert_eq!(read_level(&mut c, 0, 1), 5 * own as i32, "the player");
            let share = read_factor(&mut c, CPU_PLAYER, 0);
            assert!((share - cpu as f32 / 55.0).abs() < 1e-6);
            cpu / 5
        };
        for (difficulty, levels) in [
            (Difficulty::Original, [1, 1, 1]),
            (Difficulty::Hard, [3, 7, 11]),
            (Difficulty::Expert, [5, 9, 11]),
            (Difficulty::Legend, [11, 11, 11]),
        ] {
            assert_eq!([1, 5, 10].map(|own| level(difficulty, own)), levels);
        }
    }

    #[test]
    fn a_legend_has_no_weak_point() {
        let (_one, mut c) = machine(Some(AiRiders {
            difficulty: Difficulty::Legend,
            field: Field::Originals,
            ..AiRiders::default()
        }));
        put_levels(&mut c, COMPUTER, PSYMON, 1);
        for k in 0..7 {
            assert_eq!(read_level(&mut c, CPU_PLAYER, k), 55);
        }
    }

    #[test]
    fn a_difficulty_raises_the_skills_once() {
        INIT.set_for_host(sets_the_skills);
        let play = |difficulty, imposed| {
            let (_one, mut c) = machine(Some(AiRiders {
                difficulty,
                personalities: false,
                ..AiRiders::default()
            }));
            c.bus.write8(PATH_OVERRIDE, imposed);
            for _ in 0..3 {
                with_computer_fields(&mut c, ACTOR + OWN_FIELDS, |f| f.path_difficulty = 0);
                enter(&mut c, INIT_DIFFICULTY, &[ACTOR], init_difficulty);
            }
            let (a, t) = skills(&mut c);
            read_computer_fields(&mut c, ACTOR + OWN_FIELDS, |f| {
                (a, t, f.path_difficulty, f.should_take_shortcuts)
            })
        };
        assert_eq!(play(Difficulty::Original, 0), (60.0, 0.5, 0, 0));
        assert_eq!(play(Difficulty::Hard, 0), (60.0, 0.65, 1, 0));
        assert_eq!(play(Difficulty::Expert, 0), (80.0, 0.8, 1, 1));
        assert_eq!(play(Difficulty::Legend, 0), (100.0, 1.0, 1, 1));
        assert_eq!(play(Difficulty::Legend, 4).2, 0, "the race's own lines");
    }

    fn decides_to_wait(c: &mut Cpu) {
        with_computer_fields(c, c.g[A0][0] as u32 + OWN_FIELDS, |f| {
            (f.block_timer, f.should_i_block) = (2.0, 0);
        });
        go_back(c);
    }

    #[test]
    fn a_brute_hits_back_more_often() {
        let (_one, mut c) = machine(Some(settings(Field::Originals)));
        ATTACK_BACK.set_for_host(decides_to_wait);
        let mut hits = 0;
        for _ in 0..1000 {
            with_computer_fields(&mut c, ACTOR + OWN_FIELDS, |f| f.block_timer = 0.0);
            enter(&mut c, SHOULD_ATTACK_BACK, &[ACTOR], attack_back);
            hits += read_computer_fields(&mut c, ACTOR + OWN_FIELDS, |f| f.should_i_block);
            // The decision under way is left alone.
            let kept = hits;
            enter(&mut c, SHOULD_ATTACK_BACK, &[ACTOR], attack_back);
            assert_eq!(kept, hits);
        }
        assert!((750..850).contains(&hits), "{hits} out of 1000");
    }

    #[test]
    fn the_hidden_difficulty_moves_unless_frozen() {
        fn moves(c: &mut Cpu) {
            let n = c.bus.read32(OUT);
            c.bus.write32(OUT, n + 1);
            go_back(c);
        }
        RAISE.set_for_host(moves);
        for (freeze, steps) in [(false, 1), (true, 0)] {
            let (_one, mut c) = machine(Some(AiRiders {
                freeze_difficulty: freeze,
                ..AiRiders::default()
            }));
            enter(&mut c, RAISE_DIFFICULTY, &[0, 0], raise_difficulty);
            assert_eq!(c.bus.read32(OUT), steps);
        }
    }

    #[test]
    fn a_line_up_brings_a_new_draw_and_stays_as_it_is() {
        fn draws(c: &mut Cpu) {
            with_race_handler(c, c.g[A0][0] as u32, |h| h.lineup[0][1] = 17);
            go_back(c);
        }
        let (_one, mut c) = machine(Some(AiRiders::default()));
        OPPONENTS.set_for_host(draws);
        enter(&mut c, PICK_OPPONENTS, &[OUT], pick_opponents);
        assert_ne!(DRAW.load(Ordering::Relaxed), 0);
        let lineup = read_race_handler(&mut c, OUT, |h| h.lineup);
        assert_eq!(lineup[0], [0, 17, 0, 0, 0, 0]);
    }

    // --- The ticks. ---

    #[test]
    fn the_fair_mode_is_small_and_fades_out() {
        let far = 5000.0 * METRE;
        assert_eq!(boldness(-FAIR_GAP, far), 1.0);
        assert_eq!(boldness(-10.0 * FAIR_GAP, far), 1.0);
        assert_eq!(boldness(FAIR_GAP / 2.0, far), -0.5);
        assert_eq!(boldness(-FAIR_GAP, 1000.0 * METRE), 0.5);
        assert_eq!(boldness(-FAIR_GAP, 400.0 * METRE), 0.0);
    }

    /// Stands for the original rubber banding.
    fn slows_down(c: &mut Cpu) {
        c.f[0] = 0.5f32.to_bits();
        go_back(c);
    }

    /// One tick `gap` metres ahead of the human; the time scale.
    fn ride(c: &mut Cpu, gap: f32) -> f32 {
        RUBBER_BAND.set_for_host(slows_down);
        c.bus.write32(GAME_GP - 0x848, APP);
        c.bus.write32(APP + 0x84, MODULE_AT);
        c.object::<GameModule>(MODULE_AT).ai = AI;
        c.object::<Ai>(AI).riders = [HUMAN, 0, 0, RIDER, 0, 0];
        with_rider(c, RIDER, |r| {
            r.dist_to_finish = 3000.0 * METRE;
            r.relations[0].valid = 1;
            r.relations[0].is_human = 1;
            r.relations[0].distance = gap.abs() * METRE;
        });
        with_rider(c, HUMAN, |r| r.dist_to_finish = (3000.0 + gap) * METRE);
        enter(c, COMPUTE_RUBBER_BAND, &[ACTOR], rubber_band);
        f32::from_bits(c.f[0])
    }

    #[test]
    fn only_the_original_mode_changes_the_speed() {
        for (mode, scale) in [
            (RubberBand::Original, 0.5),
            (RubberBand::Off, 1.0),
            (RubberBand::Fair, 1.0),
        ] {
            let (_one, mut c) = machine(Some(AiRiders {
                rubber_band: mode,
                ..AiRiders::default()
            }));
            assert_eq!(ride(&mut c, 800.0), scale, "{mode:?}");
        }
        let (_one, mut c) = machine(None);
        assert_eq!(ride(&mut c, 800.0), 0.5, "mods off");
    }

    #[test]
    fn a_trailing_rider_dares_more_and_gives_it_back() {
        let (_one, mut c) = machine(Some(AiRiders::default()));
        with_computer_fields(&mut c, ACTOR + OWN_FIELDS, |f| {
            (f.rider_difficulty, f.trick_difficulty) = (90.0, 0.5);
        });
        for _ in 0..3 {
            ride(&mut c, -800.0);
            assert_eq!(skills(&mut c), (100.0, 0.65), "at most 100");
        }
        ride(&mut c, 800.0);
        assert_eq!(skills(&mut c), (75.0, 0.35));
        // Several players: no change, and nothing left behind.
        c.bus.write8(PLAY_MODE, SEVERAL_PLAYERS);
        ride(&mut c, 800.0);
        let (a, t) = skills(&mut c);
        assert!((a - 90.0).abs() < 1e-3 && (t - 0.5).abs() < 1e-5);
    }

    fn grudge(c: &mut Cpu) -> (i32, i32) {
        read_rider(c, RIDER, |r| (r.pissed_off, r.pissed_ai_index))
    }

    #[test]
    fn merciless_riders_never_ease_off() {
        for (difficulty, eased) in [(Difficulty::Hard, 45.0), (Difficulty::Legend, 60.0)] {
            let (_one, mut c) = machine(Some(AiRiders {
                difficulty,
                ..AiRiders::default()
            }));
            with_computer_fields(&mut c, ACTOR + OWN_FIELDS, |f| f.rider_difficulty = 60.0);
            ride(&mut c, 800.0);
            assert_eq!(skills(&mut c).0, eased);
            ride(&mut c, -800.0);
            assert_eq!(skills(&mut c).0, 75.0);
        }
    }

    /// Ticks (of 1500) spent blocking a human `gap` metres behind.
    fn blocked(field: Field, blockers: Blockers, gap: f32) -> usize {
        let (_one, mut c) = machine(Some(AiRiders {
            field,
            blockers,
            ..AiRiders::default()
        }));
        set_grudge(&mut c, RIDER, (1, 2));
        let mut n = 0;
        for _ in 0..1500 {
            ride(&mut c, gap);
            match grudge(&mut c) {
                (1, 0) => n += 1,
                other => assert_eq!(other, (1, 2), "the game's own grudge is back"),
            }
        }
        n
    }

    #[test]
    fn blockers_work_by_windows() {
        let of = |b, gap| blocked(Field::Blockers, b, gap);
        assert_eq!(of(Blockers::Never, 5.0), 0);
        // 3 s out of 15, at a blocking of 0.9; the 25 s hold two windows.
        assert!((300..350).contains(&of(Blockers::Sometimes, 5.0)));
        assert!((750..850).contains(&of(Blockers::Often, 5.0)));
        assert_eq!(of(Blockers::Always, 5.0), 1500);
        assert_eq!(of(Blockers::Always, -5.0), 0, "the human is ahead");
        assert_eq!(of(Blockers::Always, 50.0), 0, "too far");
        assert_eq!(blocked(Field::Technicians, Blockers::Always, 5.0), 0);
    }

    #[test]
    fn a_blocker_steers_for_the_humans_line() {
        let at = |x| on_their_line([x, 900.0, 7.0, 1.0], [0.0; 4], [0.0, 2000.0, -500.0, 0.0]);
        assert_eq!(at(300.0), Some([0.0, 900.0, 7.0, 1.0]));
        assert_eq!(at(800.0), Some([300.0, 900.0, 7.0, 1.0]), "5 m at most");
        assert_eq!(on_their_line([0.0; 4], [0.0; 4], [0.0; 4]), None);

        fn to_the_path(c: &mut Cpu) {
            let out = c.g[A0][0] as u32;
            for (i, v) in [300.0f32, 900.0, 7.0, 1.0].iter().enumerate() {
                c.bus.write32(out + 4 * i as u32, v.to_bits());
            }
            go_back(c);
        }
        STEER_TARGET.set_for_host(to_the_path);
        for (gap, x) in [(5.0, 0.0), (50.0, 300.0)] {
            let (_one, mut c) = machine(Some(AiRiders {
                field: Field::Blockers,
                blockers: Blockers::Always,
                ..AiRiders::default()
            }));
            ride(&mut c, gap);
            with_rider(&mut c, HUMAN, |r| r.velocity = [0.0, 2000.0, 0.0, 0.0]);
            enter(&mut c, GET_STEER_TARGET, &[OUT, ACTOR], steer_target);
            assert_eq!(f32::from_bits(c.bus.read32(OUT)), x);
        }
    }
}
