// SPDX-License-Identifier: MIT
//! Unlocks from the start of a career and outfit presets.
//!
//! Outfits, boards and accessories are the "bolts" of the save library. The
//! answers are to be changed when read (`Get...`, `Test...`, `Is...`), never
//! stored, so that the standard saves stay as the game writes them
//! (`crates/ssx3-game/src/career_guard.rs` does the same).

use super::{Module, Status, at, config::ModsConfig, no_hooks};

pub const MODULE: Module = Module {
    title: "Progression",
    summary: "Tenues, planches et Uber Tricks dès 0 %, presets de skins.",
    status: Status::Planned("Jour 2"),
    points: &[
        at(0x0014_ada8, "BEBoltInt_GetBoltState"),
        at(0x0014_add8, "BEBoltInt_GetRiderBoltState"),
        at(0x0014_afb0, "BEBoltInt_SetBoltEquipped"),
        at(0x0014_ffb8, "BEBAGTInt_TestUberTrickBitA"),
        at(0x0015_0048, "BEBAGTInt_TestUberTrickBitB"),
        at(0x0015_7468, "BERewardInt_IsRewardUnlocked"),
    ],
    install: no_hooks,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let p = &mut c.progression;
    ui.checkbox(
        &mut p.unlock_all,
        "Débloquer planches, tenues et accessoires",
    );
    ui.checkbox(&mut p.uber_tricks_from_start, "Uber Tricks dès le départ");
    ui.checkbox(&mut p.skin_presets, "Presets de skins par personnage");
}
