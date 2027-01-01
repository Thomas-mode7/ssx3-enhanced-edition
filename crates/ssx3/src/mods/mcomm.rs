// SPDX-License-Identifier: MIT
//! No M-Comm interruptions: no flashing icon when a message arrives, no "?"
//! icons on the slope and no message center opening by itself. The messages
//! are still received and can be read from the pause menu. Nothing here
//! writes to the save. Details: `docs/mods/smoothness.md`, part C.

use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};

use super::config;

/// `cOVStateHUD1P::handleEvent(this, message, param)`; message 8 starts the
/// flashing icon.
pub const HUD_EVENT: u32 = 0x001e_c1f0;
const MESSAGE_ARRIVED: u32 = 8;
/// `MessageCenter_GetUnreadCount()`: makes the pause menu's M-Comm entry blink.
pub const UNREAD_COUNT: u32 = 0x001e_3408;
/// What the track's scripts ask before showing a "?" icon.
pub const CAN_OPEN: u32 = 0x001e_3570;
/// What they call when the rider goes through one: it opens the message
/// center and marks the help as seen in the profile.
pub const REQUEST: u32 = 0x001e_3510;

static HUD: Prev = Prev::new();
static UNREAD: Prev = Prev::new();
static OPEN: Prev = Prev::new();
static ASK: Prev = Prev::new();

pub fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(HUD_EVENT, hud_event, &HUD)?;
    h.chain(UNREAD_COUNT, unread_count, &UNREAD)?;
    h.chain(CAN_OPEN, can_open, &OPEN)?;
    h.chain(REQUEST, request, &ASK)
}

fn no_notices() -> bool {
    config::active(|c| c.qol.hide_mcomm_notices).unwrap_or(false)
}

fn no_icons() -> bool {
    config::active(|c| c.qol.hide_mcomm_icons).unwrap_or(false)
}

/// Return 0 to the caller, without running the game's function.
fn answer_zero(c: &mut Cpu) {
    c.g[V0][0] = 0;
    c.pc = c.g[RA][0] as u32;
}

fn hud_event(c: &mut Cpu) {
    if c.g[A1][0] as u32 == MESSAGE_ARRIVED && no_notices() {
        return answer_zero(c);
    }
    HUD.call(c);
}

fn unread_count(c: &mut Cpu) {
    if no_notices() {
        return answer_zero(c);
    }
    UNREAD.call(c);
}

fn can_open(c: &mut Cpu) {
    if no_icons() {
        return answer_zero(c);
    }
    OPEN.call(c);
}

fn request(c: &mut Cpu) {
    if no_icons() {
        return answer_zero(c);
    }
    ASK.call(c);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::config::ModsConfig;
    use ssx3_game_base::difftest::{RA as BACK, fresh};

    const GAME: u64 = 77;

    fn stands_for_the_game(c: &mut Cpu) {
        c.g[V0][0] = GAME;
        c.pc = c.g[RA][0] as u32;
    }

    fn answer(f: fn(&mut Cpu), a1: u32) -> u64 {
        let mut c = fresh();
        c.g[A1][0] = a1 as u64;
        c.g[RA][0] = BACK as u64;
        f(&mut c);
        assert_eq!(c.pc, BACK);
        c.g[V0][0]
    }

    #[test]
    fn only_the_mcomm_calls_are_silenced() {
        config::set(ModsConfig::default());
        for prev in [&HUD, &UNREAD, &OPEN, &ASK] {
            prev.set_for_host(stands_for_the_game);
        }
        assert_eq!(answer(hud_event, MESSAGE_ARRIVED), 0);
        for message in (0..16).filter(|m| *m != MESSAGE_ARRIVED) {
            assert_eq!(answer(hud_event, message), GAME, "message {message}");
        }
        for f in [unread_count, can_open, request] {
            assert_eq!(answer(f, 0), 0);
        }
    }
}
