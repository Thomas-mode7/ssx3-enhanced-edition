// SPDX-License-Identifier: MIT
//! Comfort: cutscene skips, travel from the map, free camera, DJ language.

use super::{Module, Status, at, config::DjLanguage, config::ModsConfig, no_hooks};

pub const MODULE: Module = Module {
    title: "Confort (QoL)",
    summary: "Cinématiques, téléportation, Free Cam, langue du DJ.",
    status: Status::Planned("Jours 2 et 5"),
    points: &[
        at(0x0027_ac60, "ScriptEngine_QueueRaceCutscene"),
        at(0x0027_aaf8, "ScriptEngine_QueueIntroScripts"),
        at(0x001f_7198, "OVScreenEnterLodge_Init"),
        at(0x0023_6058, "GameStateWarpToEvent_Enter"),
        at(0x0020_0d00, "EventSelect_IsEventUnlocked"),
        at(0x0015_df98, "GameCamera_Update"),
        at(0x002b_03b8, "Speech_GetLanguageFromSuffix"),
    ],
    install: no_hooks,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let q = &mut c.qol;
    ui.checkbox(
        &mut q.skip_cutscenes,
        "Passer les cinématiques (hélico, lodge)",
    );
    ui.checkbox(
        &mut q.global_teleport,
        "Téléportation depuis la carte globale",
    );
    ui.checkbox(&mut q.free_cam, "Free Cam en pause");
    ui.horizontal(|ui| {
        ui.label("Voix de DJ Atomika");
        ui.selectable_value(&mut q.dj_language, DjLanguage::En, "Anglais");
        ui.selectable_value(&mut q.dj_language, DjLanguage::Fr, "Français (PAL)");
    });
}
