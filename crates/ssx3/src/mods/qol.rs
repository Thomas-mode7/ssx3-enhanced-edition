// SPDX-License-Identifier: MIT
//! Comfort: cutscene skips, travel from the map, free camera, DJ language.

use ssx3_engine::ssx3_plugin::{HookError, Hooks};

use super::{
    Module, Status, at, config::DjLanguage, config::ModsConfig, event_intro, free_cam, mcomm,
};

pub const MODULE: Module = Module {
    title: "Confort (QoL)",
    summary: "Cinématiques, téléportation, Free Cam, langue du DJ.",
    status: Status::Active,
    points: &[
        at(event_intro::PRE_RACE_LOAD, "GameStatePreRaceLoad_Update"),
        at(event_intro::RESET_UPDATE, "GameStateReset_Update"),
        at(mcomm::HUD_EVENT, "cOVStateHUD1P_v24"),
        at(mcomm::UNREAD_COUNT, "MessageCenter_GetUnreadCount"),
        at(mcomm::CAN_OPEN, "MessageCenter_IsNewPlayerFlagClear"),
        at(mcomm::REQUEST, "MessageCenter_ResetNewPlayerFlag"),
        at(free_cam::GAME_UPDATE, "GameModule_Update"),
        at(free_cam::MANUAL_UPDATE, "ManualCamAlgo_Update"),
        at(free_cam::UI_RENDER, "UIEngine_Render"),
        at(0x0027_ac60, "ScriptEngine_QueueRaceCutscene"),
        at(0x0027_aaf8, "ScriptEngine_QueueIntroScripts"),
        at(0x001f_7198, "OVScreenEnterLodge_Init"),
        at(0x0023_6058, "GameStateWarpToEvent_Enter"),
        at(0x0020_0d00, "EventSelect_IsEventUnlocked"),
        at(0x002b_03b8, "Speech_GetLanguageFromSuffix"),
    ],
    install,
    ui,
};

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    event_intro::install(h)?;
    mcomm::install(h)?;
    free_cam::install(h)
}

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let q = &mut c.qol;
    ui.checkbox(
        &mut q.skip_event_intro,
        "Passer la cinématique d'avant épreuve",
    );
    ui.checkbox(
        &mut q.skip_peak_intro,
        "Passer l'intro de Conquer the Mountain et des sommets",
    );
    ui.checkbox(
        &mut q.hide_mcomm_notices,
        "Masquer les notifications M-Comm",
    );
    ui.checkbox(
        &mut q.hide_mcomm_icons,
        "Retirer les « ? » M-Comm de la piste",
    );
    ui.checkbox(&mut q.photo_mode, "Mode photo : R3 dans le menu pause");
    ui.label(
        egui::RichText::new(
            "Sticks : bouger et regarder. R2 / L2 : monter et descendre. R1 / L1 : vite et \
             lentement. Haut / bas : zoom. Carré : photo (dossier « photos » des sauvegardes). \
             Rond : retour. En épreuve, 100 m autour du rider. En balade libre, Triangle \
             relance la neige, les sons et la musique.",
        )
        .weak(),
    );
    ui.label(egui::RichText::new("Prévu, sans effet pour l'instant :").weak());
    ui.checkbox(
        &mut q.skip_cutscenes,
        "Passer les cinématiques (hélico, lodge)",
    );
    ui.checkbox(
        &mut q.global_teleport,
        "Téléportation depuis la carte globale",
    );
    ui.horizontal(|ui| {
        ui.label("Voix de DJ Atomika");
        ui.selectable_value(&mut q.dj_language, DjLanguage::En, "Anglais");
        ui.selectable_value(&mut q.dj_language, DjLanguage::Fr, "Français (PAL)");
    });
}
