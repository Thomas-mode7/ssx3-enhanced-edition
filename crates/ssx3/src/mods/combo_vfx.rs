// SPDX-License-Identifier: MIT
//! Flames that follow the combo multiplier.
//!
//! The game has no `Bone_L_Hand` style names: the bones are `handleft`,
//! `handright`, `head` and `board_childg`, their indices kept in the rider
//! (`+0x8b0`, `+0x8b8`, `+0x8a8`, `+0x8a4`; `docs/investigation/structs/rider.md`).

use super::{Module, Status, at, config::ModsConfig, no_hooks};

pub const MODULE: Module = Module {
    title: "Combo VFX",
    summary: "Flammes sur les mains, la tête et la planche selon le combo.",
    status: Status::Planned("Jour 3"),
    points: &[
        at(0x0011_7638, "RiderMetrix_AddComboPoints"),
        at(0x0011_75f8, "RiderMetrix_ResetCombo"),
        at(0x0011_9b08, "RiderMetrix_OnWipeout"),
        at(0x002e_cc28, "cBoltOnFXInterface_CreateEmitter"),
        at(0x002e_ccb8, "cBoltOnFXInterface_RefreshEmitters"),
        at(0x002f_1a08, "AttachedEmitterFX_Update"),
    ],
    install: no_hooks,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let v = &mut c.combo_vfx;
    ui.checkbox(&mut v.enabled, "Flammes asservies au multiplicateur");
    for (at, what) in [
        (&mut v.hands_at, "Mains"),
        (&mut v.head_at, "Tête"),
        (&mut v.board_at, "Planche"),
    ] {
        ui.add(egui::Slider::new(at, 2..=99).prefix("x").text(what));
    }
}
