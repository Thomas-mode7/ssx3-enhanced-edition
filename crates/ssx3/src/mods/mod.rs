// SPDX-License-Identifier: MIT
//! Director's Cut & Free Solo Edition: every added feature lives in this
//! folder. The original code only calls [`hooks`], one line at a time.
//!
//! A module declares what it is ([`Module`]), its switches in the overlay
//! and, once written, the hooks it puts on the game's functions. Hooks go
//! through the plugin interface (`ssx3-plugin`): they wrap a game function
//! by address, so no decompiled file changes. A module whose options are
//! neutral leaves the game exactly as it was.

pub mod audio_engine;
mod breath_synth;
pub mod combo_vfx;
pub mod config;
pub mod controls;
pub mod free_solo;
pub mod free_solo_music;
pub mod free_solo_voice;
pub mod graphics_env;
pub mod hooks;
mod overlay;
pub mod progression;
pub mod qol;
mod raster;
mod stems;
pub mod visual_aids;
pub mod wind;
mod wind_synth;

use ssx3_engine::ssx3_plugin::{HookError, Hooks};

/// A game function a module works on: its guest address and its name in
/// `generated/functions.tsv` or `overrides.txt` (a test checks both, and that
/// it can be hooked).
#[cfg_attr(not(test), allow(dead_code))]
pub struct HookPoint {
    pub addr: u32,
    pub name: &'static str,
}

/// Shorthand for the tables of the modules.
const fn at(addr: u32, name: &'static str) -> HookPoint {
    HookPoint { addr, name }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// The switches act on the game.
    Active,
    /// The switches are kept in the configuration but do nothing yet; the
    /// text names the roadmap day.
    Planned(&'static str),
}

/// One feature module, as the overlay and the installer see it.
pub struct Module {
    pub title: &'static str,
    pub summary: &'static str,
    pub status: Status,
    /// The game functions it wraps (or will wrap, while planned).
    #[cfg_attr(not(test), allow(dead_code))]
    pub points: &'static [HookPoint],
    pub install: fn(&mut Hooks<'_>) -> Result<(), HookError>,
    pub ui: fn(&mut egui::Ui, &mut config::ModsConfig),
}

/// `install` of a module without hooks yet.
fn no_hooks(_: &mut Hooks<'_>) -> Result<(), HookError> {
    Ok(())
}

/// Every module, in the overlay's order.
pub const MODULES: &[&Module] = &[
    &graphics_env::MODULE,
    &controls::MODULE,
    &progression::MODULE,
    &qol::MODULE,
    &combo_vfx::MODULE,
    &visual_aids::MODULE,
    &free_solo::MODULE,
    &audio_engine::MODULE,
    &wind::MODULE,
    &free_solo_music::MODULE,
    &free_solo_voice::MODULE,
];

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_engine::ssx3_plugin::Slots;
    use std::collections::HashMap;

    /// A wrong address would hook another function: check each one against
    /// the function tables, and that the game has an override slot there.
    #[test]
    fn hook_points_are_real_and_hookable() {
        // The functions of the executable, then the ported ones it misses.
        let functions = include_str!("../../../../generated/functions.tsv")
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\t');
                Some((f.next()?, f.nth(1)?))
            });
        let ported = include_str!("../../../ssx3-game/overrides.txt")
            .lines()
            .filter_map(|l| l.split_once(char::is_whitespace));
        let mut names: HashMap<u32, &str> = HashMap::new();
        for (addr, name) in functions.chain(ported) {
            if let Ok(a) = u32::from_str_radix(addr.trim_start_matches("0x"), 16) {
                names.entry(a).or_insert(name.trim());
            }
        }
        let slots = ssx3_game::plugin_host::GameSlots;
        let mut bad = Vec::new();
        for p in MODULES.iter().flat_map(|m| m.points) {
            if names.get(&p.addr) != Some(&p.name) {
                bad.push(format!(
                    "{:#x} {}: {:?}",
                    p.addr,
                    p.name,
                    names.get(&p.addr)
                ));
            } else if slots.get(p.addr).is_none() {
                bad.push(format!("{:#x} {}: no slot", p.addr, p.name));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
