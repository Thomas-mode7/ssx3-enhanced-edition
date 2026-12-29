// SPDX-License-Identifier: MIT
//! Rail highlights, out-of-bounds warnings, snowflakes and HUD widgets.
//!
//! No out-of-bounds volume was found in the game: its resets come from the
//! rider (`Rider_ForceReset`, `Rider_CheckResetPath`) and world scripts.

use super::{Module, Status, at, config::ModsConfig, no_hooks};

pub const MODULE: Module = Module {
    title: "Aides visuelles",
    summary: "Rails, limites de piste, flocons, Monster Tricks, FS/BS.",
    status: Status::Planned("Jour 3"),
    points: &[
        at(0x0033_4680, "OverlapList_FindNearestRail"),
        at(0x0034_5248, "SplineModifier_EvalPathAtDistance"),
        at(0x0012_35f8, "Rider_ForceReset"),
        at(0x0011_6120, "Rider_CheckResetPath"),
        at(0x0030_b9a0, "WScriptMan_CollectItem"),
        at(0x001e_c3f8, "cOVStateHUD1P_Render"),
        at(0x0038_ed90, "Render2D_DrawLine"),
    ],
    install: no_hooks,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let v = &mut c.visual_aids;
    ui.checkbox(&mut v.rails, "Surbrillance des rails");
    ui.checkbox(&mut v.oob_walls, "Murs d'alerte hors-piste");
    ui.checkbox(&mut v.snowflakes, "Flocons plus visibles");
    ui.checkbox(&mut v.monster_tricks_hud, "HUD des Monster Tricks");
    ui.checkbox(&mut v.stance_indicator, "Indicateur Frontside / Backside");
}
