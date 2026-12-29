// SPDX-License-Identifier: MIT
//! HD sound replacements and custom playlists. The mixer already runs at
//! 48 kHz (`ssx3-snd`, `ssx3-audio`).

use super::{Module, Status, at, config::ModsConfig, no_hooks};

pub const MODULE: Module = Module {
    title: "Audio HD",
    summary: "Sons 48 kHz par profil et playlists personnelles.",
    status: Status::Planned("Jour 5"),
    points: &[
        at(0x0028_9520, "SSXAudioSystem_LoadPlaylist"),
        at(0x002b_35a0, "MusicPlayer_PlaySong"),
        at(0x002b_42b8, "MusicPlayer_SelectNextSong"),
        at(0x002b_04d8, "SpeechInstance_PlayEvent"),
    ],
    install: no_hooks,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let a = &mut c.audio_engine;
    ui.checkbox(&mut a.hd_audio, "Sons HD (assets/audio_hd)");
    ui.checkbox(
        &mut a.custom_playlist,
        "Playlist personnelle (assets/custom_music)",
    );
}
