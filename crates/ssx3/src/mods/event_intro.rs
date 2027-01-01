// SPDX-License-Identifier: MIT
//! No cutscene before an event: the riders are placed, then straight to the
//! event's card and the countdown. None either on the first arrival at a peak,
//! the first one being the start of Conquer the Mountain.
//! Details: `docs/mods/smoothness.md`, parts A and C.

use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_game_base::script_engine::ScriptEngine;

use super::config;
use super::controls::keep_call;

/// `GameStatePreRaceLoad_Update(this)`.
pub const PRE_RACE_LOAD: u32 = 0x0023_43b0;
/// Its phase word, and the phase that plays the cutscene once all is loaded.
const PHASE: u32 = 0x1c;
const PHASE_CUTSCENE: u32 = 3;
/// `GameStateReset_Update(this)`: the start of free ride, which waits for the
/// scenes it queued in the second list.
pub const RESET_UPDATE: u32 = 0x0023_57f8;
/// Its word saying that the rider comes to this peak for the first time. The
/// game records the visit when it leaves this state, scene watched or not.
const FIRST_VISIT: u32 = 0x14;
/// `ScriptList_CanSkip(list)`, `ScriptList_SkipCurrent(list)`: what the game
/// does when the player presses the skip button.
const CAN_SKIP: u32 = 0x0027_7060;
const SKIP_CURRENT: u32 = 0x0027_6f48;
/// The script engine's pointer, below `gp`.
const GP_ENGINE: u32 = 0x84c;
/// The size of one script list.
const LIST_SIZE: u32 = 0xcc;

static LOAD: Prev = Prev::new();
static RESET: Prev = Prev::new();

pub fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(PRE_RACE_LOAD, pre_race_load, &LOAD)?;
    h.chain(RESET_UPDATE, reset_update, &RESET)
}

fn pre_race_load(c: &mut Cpu) {
    let this = c.g[A0][0] as u32;
    if config::active(|c| c.qol.skip_event_intro).unwrap_or(false)
        && c.bus.read32(this + PHASE) == PHASE_CUTSCENE
        && keep_call(c, |c| skip(c, 0)).is_err()
    {
        return;
    }
    LOAD.call(c);
}

fn reset_update(c: &mut Cpu) {
    let this = c.g[A0][0] as u32;
    if config::active(|c| c.qol.skip_peak_intro).unwrap_or(false)
        && c.bus.read32(this + FIRST_VISIT) != 0
        && keep_call(c, |c| skip(c, 1)).is_err()
    {
        return;
    }
    RESET.call(c);
}

/// Press the skip button for the player, in the engine's list `index`. A scene the game marks as not
/// skippable plays as usual.
fn skip(c: &mut Cpu, index: u32) -> Result<(), Unwound> {
    let engine = c.bus.read32((c.g[GP][0] as u32).wrapping_sub(GP_ENGINE));
    let (list, delay) =
        c.read_object::<ScriptEngine, _>(engine, |e| (e.nis_lists, e.num_frames_no_skip));
    let list = list + index * LIST_SIZE;
    if delay == 0 && gcall(c, CAN_SKIP, [list])? != 0 {
        gcall(c, SKIP_CURRENT, [list])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::config::ModsConfig;
    use ssx3_game_base::difftest::{DATA, GAME_GP, RA as BACK, fresh};

    const STATE: u32 = DATA + 0x1000;
    const ENGINE: u32 = DATA + 0x2000;
    const LIST: u32 = DATA + 0x4000;
    const Q_TAIL: u32 = 0x90;
    const PLAYING: u32 = 3;

    fn stands_for_the_game(c: &mut Cpu) {
        c.pc = c.g[RA][0] as u32;
    }

    fn skipped(phase: u32, control: u32, delay: i32) -> bool {
        LOAD.set_for_host(stands_for_the_game);
        frame(pre_race_load, 0, (PHASE, phase), control, delay)
    }

    /// Whether the scene in list `index` (its control word) is being skipped
    /// after one frame of `hook`.
    fn frame(hook: fn(&mut Cpu), index: u32, state: (u32, u32), control: u32, delay: i32) -> bool {
        let list = LIST + index * LIST_SIZE;
        let queue = list + 0xc;
        let mut c = fresh();
        c.g[GP][0] = GAME_GP as u64;
        c.bus.write32(STATE + state.0, state.1);
        c.bus.write32(GAME_GP - GP_ENGINE, ENGINE);
        c.bus.write32(ENGINE + 0x54c, LIST);
        c.bus.write32(ENGINE + 0x554, delay as u32);
        // One entry in the queue, playing, none after it.
        c.bus.write32(list, ENGINE);
        c.bus.write32(queue + Q_TAIL, 1);
        c.bus.write32(queue + 8, control);
        c.bus.write32(list + 0xa4, PLAYING);
        c.bus.write32(list + 0xbc, u32::MAX);
        c.g[A0][0] = STATE as u64;
        c.g[RA][0] = BACK as u64;
        hook(&mut c);
        assert_eq!((c.pc, c.g[A0][0] as u32), (BACK, STATE));
        c.bus.read32(list + 0xc8) != 0
    }

    #[test]
    fn only_a_skippable_scene_is_skipped_once_all_is_loaded() {
        config::set(ModsConfig::default());
        assert!(skipped(PHASE_CUTSCENE, 1, 0));
        assert!(!skipped(2, 1, 0), "still loading the riders");
        assert!(!skipped(PHASE_CUTSCENE, 0, 0), "not skippable");
        assert!(!skipped(PHASE_CUTSCENE, 1, 5), "the game's own delay");
    }

    #[test]
    fn only_the_scene_of_a_first_visit_is_skipped() {
        config::set(ModsConfig::default());
        RESET.set_for_host(stands_for_the_game);
        assert!(frame(reset_update, 1, (FIRST_VISIT, 1), 3, 0));
        assert!(!frame(reset_update, 1, (FIRST_VISIT, 0), 3, 0), "known");
        assert!(!frame(reset_update, 1, (FIRST_VISIT, 1), 2, 0), "locked");
    }
}
