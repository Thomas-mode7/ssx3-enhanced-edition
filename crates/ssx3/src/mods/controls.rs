// SPDX-License-Identifier: MIT
//! Rider controls: the punch released at take-off, and an easier catch of the
//! rails met on the ground. Details: `docs/mods/controls.md`.

use std::sync::atomic::{AtomicU32, Ordering};

use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_game_base::race::rider_handler::{read_natural_air_control, with_natural_air_control};
use ssx3_game_base::race::rider_owner::{OWN_FIELDS, read_player_fields};
use ssx3_game_base::race::{read_rider, with_rider};
use ssx3_game_base::vbase::vbase;

use super::config::{self, Controls, ModsConfig};
use super::{Module, Status, at};

pub const MODULE: Module = Module {
    title: "Contrôles",
    summary: "Coup de poing au décollage et accroche des rails.",
    status: Status::Active,
    points: &[
        at(NATURAL_AIR_INPUT, "RiderNaturalAirSub_HandleInput"),
        at(BUMP_INPUT, "RiderBumpSub_HandleInput"),
        at(CONTROL_INPUT, "Player_GetControlInput"),
        at(REPLAY_CACHE_UPDATE, "ReplayCache_Update"),
        at(TRY_START_RAILSLIDE, "Rider_TryStartRailslide"),
        at(PROBE_RAIL, "Rider_ProbeRail"),
    ],
    install,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let k = &mut c.controls;
    legacy_or_new(ui, "Coup de poing au décollage", &mut k.air_punch);
    legacy_or_new(ui, "Accroche des rails au sol", &mut k.rail_assist);
    ui.label(egui::RichText::new("Legacy : le comportement d'origine.").weak());
}

/// Every change to the controls is offered as Legacy (the original) or New.
fn legacy_or_new(ui: &mut egui::Ui, label: &str, new: &mut bool) {
    ui.horizontal(|ui| {
        ui.radio_value(new, false, "Legacy");
        ui.radio_value(new, true, "New");
        ui.label(label);
    });
}

/// One of the switches, off with the mods.
fn enabled(f: impl FnOnce(&Controls) -> bool) -> bool {
    config::active(|c| f(&c.controls)).unwrap_or(false)
}

/// The rider is played on this machine (not a computer rider).
fn is_player(c: &mut Cpu, rider: u32) -> bool {
    read_rider(c, rider, |r| r.is_local != 0 && r.view_index >= 0)
}

/// `RiderNaturalAirSub_HandleInput(self, pad)`.
const NATURAL_AIR_INPUT: u32 = 0x0012_f730;
/// `RiderBumpSub_HandleInput(self, pad)`: after a knock against an obstacle.
const BUMP_INPUT: u32 = 0x0012_e778;
/// `Player_GetControlInput(player, input)`: a local player's input record of the tick.
const CONTROL_INPUT: u32 = 0x0012_7998;
/// Records the input for the replay, or plays it back over the record.
const REPLAY_CACHE_UPDATE: u32 = 0x0026_d178;
/// `InputBinding_EvalBool(binding, id)`.
const EVAL_BOOL: u32 = 0x0032_0c48;
/// `Rider_UpdateTweakLayerAnim(rider, left, right)`: the punch.
const UPDATE_PUNCH: u32 = 0x0011_63b0;
const GET_SUB_STATE: u32 = 0x0011_fee8;
/// `Rider_TryStartRailslide(rider)`.
const TRY_START_RAILSLIDE: u32 = 0x0010_6848;
/// `Rider_ProbeRail(rider, target, dir)`.
const PROBE_RAIL: u32 = 0x0010_86b8;
/// `Rider_GetMainState(rider)`.
const GET_MAIN_STATE: u32 = 0x0011_fe98;
/// `AnimController_GetLayerEntry(anim, layer)`, `..._IsLayerFinished(anim, layer)`.
const ANIM_LAYER_ENTRY: u32 = 0x0031_1ae8;
const ANIM_LAYER_FINISHED: u32 = 0x0031_2ae8;

/// The rider word of the natural-air part, and the trick byte of its pad record.
const NAT_RIDER: u32 = 0x14;
const PAD_TRICK: u32 = 2;

const PLAYER_RIDER: u32 = 0x18;
/// The two punch buttons, and their bits in the records of Cruise and NaturalAir.
const PUNCH_BUTTONS: [u32; 2] = [5, 6];
const SUB_CRUISE: u32 = 0;
const SUB_NATURAL_AIR: u32 = 4;
const CRUISE_PUNCH_BITS: u32 = 3 << 18;
const AIR_PUNCH_BITS: u32 = 3 << 14;

const PUNCH_LAYER: u32 = 1;
/// Layer 1 entries of the two-handed and one-handed punches.
const PUNCH_BOTH: u32 = 3;
const PUNCH_ONE: u32 = 0xd;
/// The held trick while the punch plays: no trick has this number (they are -1 to 14).
const PUNCHING: i8 = 0x7f;

/// The rail blend on the ground: 0 in the original (catch within 30 units of
/// the board), 1 is within 50, the distance at which the body hits the rail.
const GROUND_RAIL_BLEND: f32 = 1.0;
const RAIL_BLEND_SLEW: usize = 9;
const STATE_GROUND: u32 = 0;
const STATE_AIR: u32 = 1;

static NATURAL_AIR: Prev = Prev::new();
static BUMP: Prev = Prev::new();
static INPUT: Prev = Prev::new();
static REPLAY: Prev = Prev::new();
/// Riders whose held punch has been released by a take-off, one bit per view:
/// the button does nothing more until it is let go.
static SPENT: AtomicU32 = AtomicU32::new(0);
/// The player whose input is being read, during its `GetControlInput` only.
static READING: AtomicU32 = AtomicU32::new(0);
static RAILSLIDE: Prev = Prev::new();
static PROBE: Prev = Prev::new();
/// The rider whose rail catch is widened, during its `TryStartRailslide` only.
static CATCHING: AtomicU32 = AtomicU32::new(0);

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(NATURAL_AIR_INPUT, natural_air_input, &NATURAL_AIR)?;
    h.chain(BUMP_INPUT, bump_input, &BUMP)?;
    h.chain(CONTROL_INPUT, control_input, &INPUT)?;
    h.chain(REPLAY_CACHE_UPDATE, replay_update, &REPLAY)?;
    h.chain(TRY_START_RAILSLIDE, try_start_railslide, &RAILSLIDE)?;
    h.chain(PROBE_RAIL, probe_rail, &PROBE)
}

/// Run `f` and put back the argument registers and the return address it used.
pub(super) fn keep_call<T>(c: &mut Cpu, f: impl FnOnce(&mut Cpu) -> T) -> T {
    let saved = [A0, A1, A2, A3, RA].map(|r| (r, c.g[r][0]));
    let pc = c.pc;
    let v = f(c);
    for (r, v) in saved {
        c.g[r][0] = v;
    }
    c.pc = pc;
    v
}

/// Layer 1 still plays a punch (its wind-up or its strike).
fn punch_plays(c: &mut Cpu, rider: u32) -> Result<bool, Unwound> {
    let anim = read_rider(c, rider, |r| r.rider_anim);
    let entry = gcall(c, ANIM_LAYER_ENTRY, [anim, PUNCH_LAYER])?;
    if entry != PUNCH_BOTH && entry != PUNCH_ONE {
        return Ok(false);
    }
    Ok(gcall(c, ANIM_LAYER_FINISHED, [anim, PUNCH_LAYER])? == 0)
}

/// A punch still held in the air is let go: the game then plays its strike. The
/// "trick held since the ground" state keeps the rider out of the trick state
/// until the strike ends, with every other air input working.
fn natural_air_input(c: &mut Cpu) {
    let (this, pad) = (c.g[A0][0] as u32, c.g[A1][0] as u32);
    let rider = vbase(c, this + NAT_RIDER);
    if !is_player(c, rider) || !enabled(|k| k.air_punch) {
        return NATURAL_AIR.call(c);
    }
    let Ok(plays) = keep_call(c, |c| punch_plays(c, rider)) else {
        return;
    };
    if plays && read_natural_air_control(c, this, |n| n.is_punch_held) != 0 {
        spend(c, rider);
        with_natural_air_control(c, this, |n| {
            n.is_punch_held = 0;
            n.is_grab_held = 1;
            n.init_grab_held = PUNCHING as i32;
        });
    }
    let punching = plays
        && read_natural_air_control(c, this, |n| {
            n.is_grab_held != 0 && n.init_grab_held == PUNCHING as i32
        });
    if !punching {
        return NATURAL_AIR.call(c);
    }
    let trick = c.bus.read8(pad + PAD_TRICK);
    c.bus.write8(pad + PAD_TRICK, PUNCHING as u8);
    NATURAL_AIR.call(c);
    c.bus.write8(pad + PAD_TRICK, trick);
}

/// The bump state never looks at the punch: one held through it in the air
/// is let go there too.
fn bump_input(c: &mut Cpu) {
    let rider = vbase(c, c.g[A0][0] as u32);
    if is_player(c, rider) && enabled(|k| k.air_punch) {
        let released = keep_call(c, |c| -> Result<(), Unwound> {
            if gcall(c, GET_MAIN_STATE, [rider])? == STATE_AIR && punch_plays(c, rider)? {
                spend(c, rider);
                gcall(c, UPDATE_PUNCH, [rider, 0, 0])?;
            }
            Ok(())
        });
        if released.is_err() {
            return;
        }
    }
    BUMP.call(c);
}

fn view_bit(c: &mut Cpu, rider: u32) -> u32 {
    1 << (read_rider(c, rider, |r| r.view_index) & 31)
}

fn spend(c: &mut Cpu, rider: u32) {
    let bit = view_bit(c, rider);
    SPENT.fetch_or(bit, Ordering::Relaxed);
}

/// On a run of small bumps the rider lands with the button still held. Without
/// this the punch would wind up again on every landing, and every take-off
/// would hold the tricks back for another strike.
fn control_input(c: &mut Cpu) {
    let (player, input) = (c.g[A0][0] as u32, c.g[A1][0] as u32);
    let back = c.g[RA][0] as u32;
    READING.store(player, Ordering::Relaxed);
    INPUT.call(c);
    // Still set: no replay cache took the record.
    if READING.swap(0, Ordering::Relaxed) == player && c.pc == back {
        let _ = keep_call(c, |c| hold_back_spent_punch(c, player, input));
    }
}

/// The replay records the input as the rider gets it, so that it plays back alike.
fn replay_update(c: &mut Cpu) {
    let input = c.g[A1][0] as u32;
    let player = READING.swap(0, Ordering::Relaxed);
    if player != 0 && keep_call(c, |c| hold_back_spent_punch(c, player, input)).is_err() {
        return;
    }
    REPLAY.call(c);
}

fn hold_back_spent_punch(c: &mut Cpu, player: u32, input: u32) -> Result<(), Unwound> {
    let rider = vbase(c, player + PLAYER_RIDER);
    if SPENT.load(Ordering::Relaxed) & view_bit(c, rider) == 0 {
        return Ok(());
    }
    let binding = read_player_fields(c, player + OWN_FIELDS, |p| p.input);
    let mut held = false;
    for id in PUNCH_BUTTONS {
        held |= gcall(c, EVAL_BOOL, [binding, id])? != 0;
    }
    drop_spent_punch(c, rider, input, held)
}

fn drop_spent_punch(c: &mut Cpu, rider: u32, input: u32, held: bool) -> Result<(), Unwound> {
    if !held || !enabled(|k| k.air_punch) {
        let bit = view_bit(c, rider);
        SPENT.fetch_and(!bit, Ordering::Relaxed);
        return Ok(());
    }
    let bits = match gcall(c, GET_SUB_STATE, [rider])? {
        SUB_CRUISE => CRUISE_PUNCH_BITS,
        SUB_NATURAL_AIR => AIR_PUNCH_BITS,
        _ => return Ok(()),
    };
    let word = c.bus.read32(input);
    c.bus.write32(input, word & !bits);
    Ok(())
}

fn try_start_railslide(c: &mut Cpu) {
    let rider = c.g[A0][0] as u32;
    if !is_player(c, rider) || !enabled(|k| k.rail_assist) {
        return RAILSLIDE.call(c);
    }
    let Ok(state) = keep_call(c, |c| gcall(c, GET_MAIN_STATE, [rider])) else {
        return;
    };
    if state == STATE_GROUND {
        CATCHING.store(rider, Ordering::Relaxed);
    }
    RAILSLIDE.call(c);
    CATCHING.store(0, Ordering::Relaxed);
}

/// A rail just out of the original reach is probed again with the reach the
/// game itself uses once the rider is on a rail.
fn probe_rail(c: &mut Cpu) {
    let args = [A0, A1, A2, RA].map(|r| (r, c.g[r][0]));
    let (rider, entry) = (args[0].1 as u32, c.pc);
    PROBE.call(c);
    let back = args[3].1 as u32;
    if CATCHING.load(Ordering::Relaxed) != rider || c.pc != back || c.g[V0][0] as u32 != 0 {
        return;
    }
    let blend = read_rider(c, rider, |r| r.slewed[RAIL_BLEND_SLEW].cur);
    if blend >= GROUND_RAIL_BLEND {
        return;
    }
    for (r, v) in args {
        c.g[r][0] = v;
    }
    c.pc = entry;
    with_rider(c, rider, |r| {
        r.slewed[RAIL_BLEND_SLEW].cur = GROUND_RAIL_BLEND
    });
    PROBE.call(c);
    with_rider(c, rider, |r| r.slewed[RAIL_BLEND_SLEW].cur = blend);
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use ssx3_engine::ssx3_plugin::Slots;
    use ssx3_game_base::race::rider_handler::RIDER_HANDLER_STATE;

    use ssx3_game_base::difftest::{DATA, GAME_GP, RA as BACK, fresh, put_vec};

    const RIDER: u32 = DATA + 0x1000;
    const SELF: u32 = DATA + 0x3000;
    const PAD: u32 = DATA + 0x3100;
    const MODEL: u32 = DATA + 0x3200;
    const BONES: u32 = DATA + 0x3300;
    const LIST: u32 = DATA + 0x4000;
    const POINT: u32 = DATA + 0x5000;
    const DIR: u32 = DATA + 0x5010;

    fn machine(player: bool) -> Box<Cpu> {
        config::set(ModsConfig::default());
        let mut c = fresh();
        c.g[GP][0] = GAME_GP as u64;
        with_rider(&mut c, RIDER, |r| {
            r.is_local = player as i32;
            r.view_index = 0;
        });
        c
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

    // --- The rail catch. ---

    /// Stands for the game's `TryStartRailslide`: asks `Rider_ProbeRail` once.
    fn asks_the_probe(c: &mut Cpu) {
        let back = c.g[RA][0];
        let rider = c.g[A0][0] as u32;
        for (r, v) in [(A0, rider), (A1, POINT), (A2, DIR)] {
            c.g[r][0] = v as u64;
        }
        c.g[RA][0] = 0x0010_0004;
        c.pc = PROBE_RAIL;
        probe_rail(c);
        assert_eq!(c.pc, 0x0010_0004);
        c.g[RA][0] = back;
        c.pc = back as u32;
    }

    /// Whether a rail `gap` units beside the board, parallel to it, is caught.
    fn catches(player: bool, state: u32, gap: f32) -> bool {
        PROBE.set_for_host(ssx3_game::plugin_host::GameSlots.get(PROBE_RAIL).unwrap());
        RAILSLIDE.set_for_host(asks_the_probe);
        let mut c = machine(player);
        c.note_block(BONES, 0x20);
        c.bus.write32(MODEL + 0x2c, BONES);
        put_vec(&mut c, BONES + 0x10, [0, 0, 0, 1.0f32.to_bits()]);
        put_vec(&mut c, POINT, [0, gap.to_bits(), 0, 0]);
        put_vec(&mut c, DIR, [1.0f32.to_bits(), 0, 0, 0]);
        c.bus.write32(GAME_GP - 0x7e3c, 0.001f32.to_bits());
        with_rider(&mut c, RIDER, |r| {
            r.anim_model = MODEL;
            r.rider_handler = SELF;
            r.overlap_list = LIST;
        });
        set_main_state(&mut c, state);
        enter(&mut c, TRY_START_RAILSLIDE, &[RIDER], try_start_railslide);
        assert_eq!(
            read_rider(&mut c, RIDER, |r| r.slewed[RAIL_BLEND_SLEW].cur),
            0.0,
            "the game's own blend is put back"
        );
        assert_eq!(CATCHING.load(Ordering::Relaxed), 0);
        c.g[V0][0] != 0
    }

    fn set_main_state(c: &mut Cpu, state: u32) {
        c.bus.write32(SELF + RIDER_HANDLER_STATE, state);
        assert_eq!(gcall(c, GET_MAIN_STATE, [RIDER]).ok(), Some(state));
    }

    #[test]
    fn a_player_on_the_ground_catches_rails_the_body_would_hit() {
        assert!(catches(true, 0, 25.0), "within the original reach");
        assert!(catches(true, 0, 45.0), "where the rider used to trip");
        assert!(!catches(true, 0, 55.0), "past the body's own reach");
        assert!(!catches(true, 1, 45.0), "in the air: the original reach");
        assert!(!catches(false, 0, 45.0), "a computer rider: the original");
    }

    // --- The punch. ---

    thread_local! {
        /// What the wrapped input handler saw: the held-punch, held-trick and
        /// trick words, and the pad's trick byte.
        static SEEN: Cell<(i32, i32, i32, i8)> = const { Cell::new((0, 0, 0, 0)) };
    }

    fn sees_the_input(c: &mut Cpu) {
        let (this, pad) = (c.g[A0][0] as u32, c.g[A1][0] as u32);
        let n = read_natural_air_control(c, this, |n| {
            (n.is_punch_held, n.is_grab_held, n.init_grab_held)
        });
        let trick = c.bus.read8(pad + PAD_TRICK) as i8;
        SEEN.with(|s| s.set((n.0, n.1, n.2, trick)));
        c.pc = c.g[RA][0] as u32;
    }

    const ANIM: u32 = DATA + 0x6000;
    const LISTS: u32 = DATA + 0x6100;
    const SEQUENCE: u32 = DATA + 0x6200;

    /// Layer 1's animation 5, of table entry `entry`, ended or not.
    fn play_on_layer_1(c: &mut Cpu, entry: u32, finished: bool) {
        c.bus.write32(ANIM + 4 * PUNCH_LAYER, 5);
        c.bus.write32(0x0044_6990 + 5 * 0x1c, entry);
        c.bus.write32(ANIM + 0x50, LISTS);
        c.bus.write32(LISTS + 8 * PUNCH_LAYER + 4, SEQUENCE);
        c.bus.write32(SEQUENCE + 0xc0, finished as u32);
    }

    /// One tick of natural air with the punch button held and the trick
    /// button of trick 4; `entry`: what layer 1 plays.
    fn air_tick(c: &mut Cpu, entry: u32, finished: bool) -> (i32, i32, i32, i8) {
        NATURAL_AIR.set_for_host(sees_the_input);
        c.bus.write32(SELF + NAT_RIDER, RIDER);
        c.bus.write32(PAD, 0x4000);
        c.bus.write8(PAD + PAD_TRICK, 4);
        with_rider(c, RIDER, |r| r.rider_anim = ANIM);
        play_on_layer_1(c, entry, finished);
        enter(c, NATURAL_AIR_INPUT, &[SELF, PAD], natural_air_input);
        assert_eq!(c.bus.read8(PAD + PAD_TRICK), 4, "the pad is put back");
        SEEN.with(|s| s.get())
    }

    fn take_off(c: &mut Cpu) {
        with_natural_air_control(c, SELF, |n| {
            n.is_punch_held = 1;
            n.is_grab_held = 1;
            n.init_grab_held = -1;
        });
    }

    #[test]
    fn a_punch_held_at_take_off_is_released_then_tricks_open() {
        for entry in [PUNCH_BOTH, PUNCH_ONE] {
            let mut c = machine(true);
            take_off(&mut c);
            // Let go at once; tricks wait while the strike plays.
            assert_eq!(air_tick(&mut c, entry, false), (0, 1, 0x7f, 0x7f));
            assert_eq!(air_tick(&mut c, entry, false), (0, 1, 0x7f, 0x7f));
            // The strike ended: the game sees the trick button.
            assert_eq!(air_tick(&mut c, entry, true), (0, 1, 0x7f, 4));
        }
    }

    /// The punch bits left in a record with every button down.
    fn punch_left(c: &mut Cpu, sub_state: u32, held: bool) -> u32 {
        c.bus.write32(SELF + RIDER_HANDLER_STATE + 4, sub_state);
        assert_eq!(gcall(c, GET_SUB_STATE, [RIDER]).ok(), Some(sub_state));
        c.bus.write32(PAD, u32::MAX);
        let view = view_bit(c, RIDER);
        if SPENT.load(Ordering::Relaxed) & view != 0 {
            assert!(drop_spent_punch(c, RIDER, PAD, held).is_ok());
        }
        !c.bus.read32(PAD)
    }

    #[test]
    fn one_press_gives_one_punch_over_a_run_of_small_bumps() {
        let mut c = machine(true);
        with_rider(&mut c, RIDER, |r| {
            r.view_index = 7;
            r.rider_handler = SELF;
        });
        assert_eq!(punch_left(&mut c, SUB_CRUISE, true), 0, "it winds up");
        for _ in 0..3 {
            take_off(&mut c);
            air_tick(&mut c, PUNCH_ONE, false);
            // Down again after a few ticks, the button still held.
            assert_eq!(punch_left(&mut c, SUB_NATURAL_AIR, true), AIR_PUNCH_BITS);
            assert_eq!(punch_left(&mut c, SUB_CRUISE, true), CRUISE_PUNCH_BITS);
            assert_eq!(punch_left(&mut c, 5, true), 0, "no other state is touched");
        }
        // Let go, then pressed again: a new punch.
        punch_left(&mut c, SUB_CRUISE, false);
        assert_eq!(punch_left(&mut c, SUB_CRUISE, true), 0);
    }

    #[test]
    fn a_punch_held_through_a_knock_is_released_in_the_air_only() {
        for (state, released) in [(STATE_GROUND, false), (STATE_AIR, true)] {
            let mut c = machine(true);
            with_rider(&mut c, RIDER, |r| {
                r.view_index = 8;
                r.rider_handler = SELF;
                r.rider_anim = ANIM;
            });
            set_main_state(&mut c, state);
            play_on_layer_1(&mut c, PUNCH_ONE, false);
            BUMP.set_for_host(|c| c.pc = c.g[RA][0] as u32);
            c.bus.write32(SELF + 0x100, RIDER);
            enter(&mut c, BUMP_INPUT, &[SELF + 0x100, PAD], bump_input);
            let spent = SPENT.fetch_and(!(1 << 8), Ordering::Relaxed) & (1 << 8) != 0;
            assert_eq!(spent, released);
        }
    }

    #[test]
    fn other_take_offs_and_computer_riders_keep_the_original_input() {
        let mut c = machine(true);
        take_off(&mut c);
        assert_eq!(air_tick(&mut c, 9, false), (1, 1, -1, 4));
        let mut c = machine(false);
        take_off(&mut c);
        assert_eq!(air_tick(&mut c, PUNCH_ONE, false), (1, 1, -1, 4));
    }
}
