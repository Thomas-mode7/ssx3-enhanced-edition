// SPDX-License-Identifier: MIT
//! Free Solo: the mountain without the show, and the view from the head
//! (bone `head`, index at `Rider+0x8a8`).

use super::{Module, Status, at, config::ModsConfig, no_hooks};

pub const MODULE: Module = Module {
    title: "Free Solo",
    summary: "Sans néons ni feux d'artifice, HUD minimal, vue subjective.",
    status: Status::Planned("Jour 4"),
    points: &[
        at(0x0022_c790, "GameModule_RenderLensFlares"),
        at(0x0022_a5a0, "Nash_CollectInstances"),
        at(0x0022_a770, "Nash_CollectEffects"),
        at(0x0027_92e0, "ScriptEngine_IsHUDAllowed"),
        at(0x0015_e668, "GameCamera_ComputeView"),
        at(0x0029_f0d8, "SSXAudioSystem_IsDJSpeechOn"),
        at(0x0029_f160, "SSXAudioSystem_IsArcadeSpeechOn"),
    ],
    install: no_hooks,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let f = &mut c.free_solo;
    ui.checkbox(&mut f.enabled, "Mode Free Solo");
    ui.checkbox(&mut f.minimal_hud, "HUD minimal");
    ui.checkbox(&mut f.first_person, "Vue subjective");
    ui.checkbox(&mut f.horizon_lock, "Verrouiller l'horizon");
    ui.add(egui::Slider::new(&mut f.smoothing, 0.0..=1.0).text("Lissage"));
}
