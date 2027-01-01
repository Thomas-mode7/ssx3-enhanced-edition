// SPDX-License-Identifier: MIT
//! Free Solo: where the ride starts. A question when it begins, and buttons
//! in F2: stay, or go to the top of a peak's backcountry by the game's own
//! transport. A peak the player has never been to stays as it was in the
//! career. Details: `docs/mods/free-solo.md`.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use ssx3_engine::ssx3_plugin::reg::{A1, A3, GP};
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_game_base::race::game_module::GameModule;

use super::free_solo::skip;
use super::{HookPoint, at};

/// The backcountry tracks (`ABC1`, `DBC2`, `EBC3`), which are also the bits
/// of the profile that say a peak has been visited.
pub const PEAKS: [(u32, &str); 3] = [
    (14, "Sommet 1 : Happiness"),
    (15, "Sommet 2 : Ruthless"),
    (16, "Sommet 3 : The Throne"),
];
const TRACKS: u32 = 17;

const LOAD_WORLD: u32 = 0x0022_f6b0;
const TRANSPORT_ENTER: u32 = 0x0023_6250;
const SET_VISITED: u32 = 0x0014_5dd0;
const COLLECTED: u32 = 0x0015_99a0;
const MISSION_DONE: u32 = 0x0015_9b08;
const EVENT_TRIGGER: u32 = 0x0022_d6c8;

pub const POINTS: [HookPoint; 6] = [
    at(LOAD_WORLD, "GameModule_LoadWorld"),
    at(TRANSPORT_ENTER, "GameStateEventSelect_Enter"),
    at(SET_VISITED, "BENewPlayerInt_SetCharProfileFlag"),
    at(COLLECTED, "BERewardInt_OnCollectibleCollected"),
    at(MISSION_DONE, "BERewardInt_OnMissionCompleted"),
    at(EVENT_TRIGGER, "SectionMan_OnEventTrigger"),
];

static PREV_LOAD: Prev = Prev::new();
static PREV_TRANSPORT: Prev = Prev::new();
static PREV_VISITED: Prev = Prev::new();
static PREV_COLLECTED: Prev = Prev::new();
static PREV_MISSION: Prev = Prev::new();
static PREV_EVENT: Prev = Prev::new();

pub fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(LOAD_WORLD, load_world, &PREV_LOAD)?;
    h.chain(TRANSPORT_ENTER, transport_enter, &PREV_TRANSPORT)?;
    h.chain(SET_VISITED, set_visited, &PREV_VISITED)?;
    h.chain(COLLECTED, collected, &PREV_COLLECTED)?;
    h.chain(MISSION_DONE, mission_done, &PREV_MISSION)?;
    h.chain(EVENT_TRIGGER, event_trigger, &PREV_EVENT)
}

/// The mountain was loaded and its first Free Solo ride has not asked yet.
static NEW_RIDE: AtomicBool = AtomicBool::new(false);
/// The question is to be shown.
static ASKING: AtomicBool = AtomicBool::new(false);
/// The track to go to, 0 for none.
static WANTED: AtomicU32 = AtomicU32::new(0);
/// The next transport is this module's.
static OURS: AtomicBool = AtomicBool::new(false);
/// The rider was sent to a peak the career has not reached: until the next
/// transport, load or event, nothing is recorded.
static GUEST: AtomicBool = AtomicBool::new(false);

// --- The question. ---

/// Whether to show the question now; it is asked once.
pub fn take_question() -> bool {
    ASKING.swap(false, Relaxed)
}

/// Ask for a start; it happens when the game runs again.
fn choose(track: u32) {
    WANTED.store(track, Relaxed);
}

/// The question's page. True once answered.
pub fn question(ui: &mut egui::Ui) -> bool {
    let size = egui::vec2(300.0, 34.0);
    let mut answered = false;
    ui.vertical_centered(|ui| {
        ui.add_space(50.0);
        ui.label(egui::RichText::new("Free Solo").size(26.0).strong());
        ui.label("D'où partir ?");
        ui.add_space(12.0);
        let here = ui.add(egui::Button::new("Ici").min_size(size));
        if ui.memory(|m| m.focused()).is_none() {
            here.request_focus();
        }
        answered |= here.clicked();
        for (track, name) in PEAKS {
            let text = format!("{name}, hors-piste");
            if ui.add(egui::Button::new(text).min_size(size)).clicked() {
                choose(track);
                answered = true;
            }
        }
        ui.add_space(10.0);
        ui.label(egui::RichText::new(GUEST_NOTE).weak());
    });
    answered
}

const GUEST_NOTE: &str = "Sommet jamais visité : rien n'y est débloqué ni enregistré.";

/// Its part of the F2 page.
pub fn ui(ui: &mut egui::Ui, ask: &mut bool) {
    ui.strong("Départ en haut du hors-piste");
    ui.checkbox(ask, "Demander au début de la balade");
    for (track, name) in PEAKS {
        if ui
            .selectable_label(WANTED.load(Relaxed) == track, name)
            .clicked()
        {
            let other = WANTED.load(Relaxed) != track;
            choose(if other { track } else { 0 });
        }
    }
    ui.label(egui::RichText::new("Le départ se fait en fermant ce menu, en balade libre.").weak());
    ui.label(egui::RichText::new(GUEST_NOTE).weak());
}

// --- Going there. ---

/// `GameModule`'s states: riding, and the transport.
const RIDING: i32 = 4;
const TRANSPORT: u32 = 0xe;
const REQUEST_STATE: u32 = 0x0023_1250;
/// A state's "done" word.
const STATE_DONE: u32 = 0x8;
/// Below `gp`: where a transport goes.
const DESTINATION: u32 = 0x1f34;
const GET_LIBRARY: u32 = 0x0014_dc80;
const GET_INTERFACE: u32 = 0x0014_dd58;
const PLAYERS: u32 = 1;
const NEVER_VISITED: u32 = 0x0014_5d38;
const AUDIO: u32 = 0x0028_b180;
const AUDIO_STOP_MENU_MUSIC: u32 = 0x0028_f520;
const AUDIO_SET_PEAK: u32 = 0x0028_f558;

/// Once a frame of a Free Solo ride, outside challenges.
pub fn frame(c: &mut Cpu, game: u32, ask: bool) -> Result<(), Unwound> {
    let (state, next) =
        c.read_object::<GameModule, _>(game, |g| (g.current_state_id, g.pending_state_id));
    if state != RIDING || next != 0 {
        return Ok(());
    }
    if NEW_RIDE.swap(false, Relaxed) {
        // (For runs without a window, where nobody can answer.)
        let told = ssx3_core::config::var("SSX3_FREE_SOLO_START")
            .and_then(|v| v.parse::<usize>().ok())
            .and_then(|n| PEAKS.get(n.wrapping_sub(1)));
        match told {
            Some((track, _)) => choose(*track),
            None => ASKING.store(ask, Relaxed),
        }
    }
    let track = WANTED.swap(0, Relaxed);
    if track == 0 {
        return Ok(());
    }
    let library = gcall(c, GET_LIBRARY, [])?;
    let players = gcall(c, GET_INTERFACE, [library, PLAYERS])?;
    let guest = gcall(c, NEVER_VISITED, [players, 0, track])? != 0;
    depart(c, game, track, guest)?;
    let audio = gcall(c, AUDIO, [])?;
    gcall(c, AUDIO_STOP_MENU_MUSIC, [audio])?;
    gcall(c, AUDIO_SET_PEAK, [audio, track])?;
    Ok(())
}

/// Nothing to ask or do outside a ride.
pub fn no_ride() {
    ASKING.store(false, Relaxed);
    WANTED.store(0, Relaxed);
}

/// What the Transport map of the pause menu does for a free ride
/// (`EventSelect_OnWidgetAction` 0x2018a8, its confirm button).
fn depart(c: &mut Cpu, game: u32, track: u32, guest: bool) -> Result<(), Unwound> {
    let gp = c.g[GP][0] as u32;
    c.bus.write32(gp.wrapping_sub(DESTINATION), track);
    gcall(c, REQUEST_STATE, [game, TRANSPORT, 1, 0])?;
    let riding = c.read_object::<GameModule, _>(game, |g| g.current_state);
    c.bus.write32(riding + STATE_DONE, 1);
    OURS.store(true, Relaxed);
    GUEST.store(guest, Relaxed);
    Ok(())
}

// --- A guest leaves no trace. ---

fn load_world(c: &mut Cpu) {
    if c.pc == LOAD_WORLD {
        NEW_RIDE.store(true, Relaxed);
        OURS.store(false, Relaxed);
        GUEST.store(false, Relaxed);
        no_ride();
    }
    PREV_LOAD.call(c);
}

fn transport_enter(c: &mut Cpu) {
    // The player goes elsewhere by the game's own map: no longer a guest.
    if c.pc == TRANSPORT_ENTER && !OURS.swap(false, Relaxed) {
        GUEST.store(false, Relaxed);
    }
    PREV_TRANSPORT.call(c);
}

/// `(players, clear, rider, bit)`: the arrival notes the visit, which is what
/// opens a peak on the map.
fn set_visited(c: &mut Cpu) {
    let visit = c.g[A1][0] as u32 == 0 && (c.g[A3][0] as u32) < TRACKS;
    if visit && GUEST.load(Relaxed) {
        return skip(c);
    }
    PREV_VISITED.call(c);
}

fn unless_guest(c: &mut Cpu, prev: &Prev) {
    if GUEST.load(Relaxed) {
        c.g[ssx3_engine::ssx3_plugin::reg::V0][0] = 0;
        skip(c);
    } else {
        prev.call(c);
    }
}

fn collected(c: &mut Cpu) {
    unless_guest(c, &PREV_COLLECTED);
}

fn mission_done(c: &mut Cpu) {
    unless_guest(c, &PREV_MISSION);
}

/// The gate of an event would start it, and record its result.
fn event_trigger(c: &mut Cpu) {
    unless_guest(c, &PREV_EVENT);
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use ssx3_engine::ssx3_plugin::reg::{RA, V0};
    use ssx3_game_base::difftest::{DATA, GAME_GP, RA as BACK, fresh};
    use std::sync::{Mutex, MutexGuard};

    const GAME: u32 = DATA + 0x1000;
    const STATE: u32 = GAME + 0xf0;

    /// (The module's state is the process's: one test at a time.)
    pub fn alone() -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        let guard = super::super::free_solo::lock(&ONE);
        for f in [&NEW_RIDE, &ASKING, &OURS, &GUEST] {
            f.store(false, Relaxed);
        }
        WANTED.store(0, Relaxed);
        guard
    }

    pub fn wanted() -> u32 {
        WANTED.swap(0, Relaxed)
    }

    fn machine(state: i32) -> Box<Cpu> {
        let mut c = fresh();
        c.g[GP][0] = GAME_GP as u64;
        let g = c.object::<GameModule>(GAME);
        (g.current_state_id, g.pending_state_id, g.current_state) = (state, 0, STATE);
        c.release_object(GAME);
        c.bus.write32(STATE + STATE_DONE, 0);
        c
    }

    fn ran(c: &mut Cpu) {
        c.g[V0][0] = 77;
        c.pc = c.g[RA][0] as u32;
    }

    fn enter(f: fn(&mut Cpu), addr: u32, args: [u64; 2]) -> bool {
        let mut c = fresh();
        (c.g[A1][0], c.g[A3][0]) = (args[0], args[1]);
        c.g[RA][0] = BACK as u64;
        c.pc = addr;
        f(&mut c);
        assert_eq!(c.pc, BACK);
        c.g[V0][0] == 77
    }

    #[test]
    fn the_question_comes_once_per_mountain_and_only_while_riding() {
        let _one = alone();
        PREV_LOAD.set_for_host(ran);
        assert!(enter(load_world, LOAD_WORLD, [0; 2]));
        assert!(frame(&mut machine(0xa), GAME, true).is_ok());
        assert!(!take_question(), "still arriving");
        assert!(frame(&mut machine(RIDING), GAME, true).is_ok());
        assert!(take_question());
        assert!(frame(&mut machine(RIDING), GAME, true).is_ok());
        assert!(!take_question());
        enter(load_world, LOAD_WORLD, [0; 2]);
        assert!(frame(&mut machine(RIDING), GAME, false).is_ok());
        assert!(!take_question(), "switched off");
    }

    #[test]
    fn a_start_asks_the_game_for_its_own_transport() {
        let _one = alone();
        let mut c = machine(RIDING);
        assert!(depart(&mut c, GAME, 16, true).is_ok());
        c.flush_objects();
        assert_eq!(c.bus.read32(GAME_GP - DESTINATION), 16);
        assert_eq!(c.bus.read32(STATE + STATE_DONE), 1);
        let asked =
            c.read_object::<GameModule, _>(GAME, |g| (g.pending_state_id, g.pending_state_startup));
        assert_eq!(asked, (TRANSPORT as i32, 1));
    }

    #[test]
    fn a_guest_records_nothing_until_the_games_own_transport() {
        let _one = alone();
        for p in [
            &PREV_TRANSPORT,
            &PREV_VISITED,
            &PREV_COLLECTED,
            &PREV_MISSION,
            &PREV_EVENT,
        ] {
            p.set_for_host(ran);
        }
        let records = || {
            [
                enter(set_visited, SET_VISITED, [0, 16]),
                enter(collected, COLLECTED, [0; 2]),
                enter(mission_done, MISSION_DONE, [0; 2]),
                enter(event_trigger, EVENT_TRIGGER, [0; 2]),
            ]
        };
        assert_eq!(records(), [true; 4]);
        assert!(depart(&mut machine(RIDING), GAME, 16, true).is_ok());
        assert!(enter(transport_enter, TRANSPORT_ENTER, [0; 2]));
        assert_eq!(records(), [false; 4]);
        assert!(enter(set_visited, SET_VISITED, [1, 14]), "another use");
        assert!(enter(transport_enter, TRANSPORT_ENTER, [0; 2]));
        assert_eq!(records(), [true; 4]);
        // A peak the career knows is ridden as usual.
        assert!(depart(&mut machine(RIDING), GAME, 14, false).is_ok());
        assert!(enter(transport_enter, TRANSPORT_ENTER, [0; 2]));
        assert_eq!(records(), [true; 4]);
    }
}
