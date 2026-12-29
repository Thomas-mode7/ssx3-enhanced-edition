//! Definitive Edition gameplay changes, kept apart from the ported game code:
//! each submodule wraps game functions at their override slots and can be
//! switched off, which leaves the original behaviour.

pub mod controls;
pub mod saves;

use ssx3_ee_rt::Cpu;
use ssx3_ee_rt::cpu::reg::*;
use ssx3_ee_rt::funcs::GuestFn;
use ssx3_game_base::race::read_rider;
use ssx3_plugin::hooks::Prev;

/// Install every wrapper (call once at boot, after the game's installers).
pub fn install() {
    controls::install();
    saves::install();
}

/// The settings of the mods, for runs that must play the original game
/// (scripted headless runs and replays).
pub const KEYS: &[&str] = &[
    controls::AIR_PUNCH,
    controls::RAIL_ASSIST,
    saves::QUICK_SAVE,
];

/// Turn every mod off unless a setting asks for it.
pub fn default_off() {
    for key in KEYS {
        ssx3_core::config::set_default(key, "0");
    }
}

/// On unless the setting says `0`.
fn enabled(key: &str) -> bool {
    ssx3_core::config::var(key).is_none_or(|v| v != "0")
}

fn wrap(addr: u32, f: GuestFn, prev: &Prev) {
    let was = ssx3_ee::get_override(addr).expect("mods: no function to wrap");
    prev.set_for_host(was);
    assert!(
        ssx3_ee::set_override(addr, f),
        "mods: {addr:#x} has no override slot"
    );
}

/// The rider is played on this machine (not a computer rider).
fn is_player(c: &mut Cpu, rider: u32) -> bool {
    read_rider(c, rider, |r| r.is_local != 0 && r.view_index >= 0)
}

/// Run `f` and put back the argument registers and the return address it used.
fn keep_call<T>(c: &mut Cpu, f: impl FnOnce(&mut Cpu) -> T) -> T {
    let saved = [A0, A1, A2, A3, RA].map(|r| (r, c.g[r][0]));
    let pc = c.pc;
    let v = f(c);
    for (r, v) in saved {
        c.g[r][0] = v;
    }
    c.pc = pc;
    v
}
