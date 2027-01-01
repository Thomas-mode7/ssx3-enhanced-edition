// SPDX-License-Identifier: MIT
//! The soundtrack of Free Solo: the player's own songs, in place of the
//! game's music. Details: `docs/mods/free-solo-music.md`.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use ssx3_audio::SpeakerLayout;
use ssx3_audio::beat::{self, Beat};
use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_base::audio::{read_audio, with_audio};
use ssx3_game_base::call::gcall;

use super::config::{self, ModsConfig, WIND_VOLUME_RANGE};
use super::controls::keep_call;
use super::stems::{self, Player, Song};
use super::{Module, Status, at, wind};

pub const MODULE: Module = Module {
    title: "BO Free Solo",
    summary: "Tes morceaux à la place de la musique du jeu, en Free Solo.",
    status: Status::Active,
    points: &[
        at(AUDIO_UPDATE, "SSXAudioSystem_Update"),
        at(
            wind::UPDATE_INTENSITY,
            "SSXAudioSystem_UpdateMusicIntensity",
        ),
        at(SET_CHANNEL_VOLUME, "SSXAudioSystem_SetChannelVolume"),
    ],
    install,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let m = &mut c.free_solo_music;
    ui.checkbox(&mut m.enabled, "Jouer la BO en Free Solo");
    ui.add_enabled(
        m.enabled,
        egui::Slider::new(&mut m.volume, WIND_VOLUME_RANGE).text("Volume de la BO"),
    );
    let mut library = lock(&LIBRARY);
    ui.horizontal(|ui| {
        if ui.button("Morceau suivant").clicked() {
            SKIP.store(true, Ordering::Relaxed);
        }
        if ui.button("Relire le dossier").clicked() {
            library.songs = None;
        }
    });
    ui.label(egui::RichText::new(format!("Dossier : {}", folder().display())).weak());
    if let Some(songs) = &library.songs {
        ui.label(egui::RichText::new(format!("Morceaux trouvés : {}", songs.len())).weak());
    }
    if !library.playing.is_empty() {
        ui.label(format!("Dernier morceau : {}", library.playing));
    }
    for e in &library.errors {
        ui.label(egui::RichText::new(e).color(egui::Color32::from_rgb(255, 130, 40)));
    }
}

/// `SSXAudioSystem_Update(sys, dt)`: every frame, in menus too.
const AUDIO_UPDATE: u32 = 0x0028_5bf8;
/// `SSXAudioSystem_SetChannelVolume(sys, control)`, the volume in `f12`.
const SET_CHANNEL_VOLUME: u32 = 0x0028_7700;
const MUSIC_VOLUME: usize = 1;

static UPDATE: Prev = Prev::new();
static INTENSITY: Prev = Prev::new();

/// The game is in a free ride this frame (its part of the update ran).
static RIDING: AtomicBool = AtomicBool::new(false);
/// The game's own music is silenced.
static MUTED: AtomicBool = AtomicBool::new(false);
static SKIP: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Library {
    /// The songs of the folder, `None` until it is read. Broken ones leave.
    songs: Option<Vec<PathBuf>>,
    next: usize,
    /// The song to play next, read ahead on its own thread.
    ready: Option<Song>,
    loading: bool,
    /// Title of the last song started.
    playing: String,
    errors: Vec<String>,
}

static LIBRARY: Mutex<Library> = Mutex::new(Library {
    songs: None,
    next: 0,
    ready: None,
    loading: false,
    playing: String::new(),
    errors: Vec::new(),
});

struct Deck {
    player: Player,
    /// Mixed blocks since the game last spoke.
    age: u32,
}

static DECK: Mutex<Option<Deck>> = Mutex::new(None);

/// Blocks without news before the song pauses (a third of a second), and
/// before the next ride starts another one (five seconds).
const STALE_BLOCKS: u32 = 32;
const NEW_RIDE_BLOCKS: u32 = 470;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn folder() -> PathBuf {
    ssx3_core::platform_paths::data_file(
        "SSX3_FREE_SOLO_MUSIC",
        "assets/free_solo_music",
        PathBuf::from("assets/free_solo_music"),
    )
}

/// The overlay's volume while the soundtrack is wanted.
fn wanted() -> Option<f32> {
    config::active(|c| {
        (c.free_solo.enabled && c.free_solo_music.enabled).then_some(c.free_solo_music.volume)
    })
    .flatten()
}

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(AUDIO_UPDATE, audio_update, &UPDATE)?;
    h.chain(wind::UPDATE_INTENSITY, update_intensity, &INTENSITY)?;
    ssx3_audio::add_mixer(mix);
    Ok(())
}

/// Read the folder, then the next song, away from the game. False: no song.
fn read_ahead() -> bool {
    let mut l = lock(&LIBRARY);
    if l.songs.is_none() {
        l.songs = Some(stems::find(&folder()));
        l.errors.clear();
        l.next = 0;
        l.ready = None;
    }
    let songs = l.songs.as_deref().unwrap_or_default();
    if songs.is_empty() {
        return false;
    }
    if l.ready.is_none() && !l.loading {
        let path = songs[l.next % songs.len()].clone();
        l.loading = true;
        std::thread::spawn(move || {
            let read = std::panic::catch_unwind(|| Song::load(&path))
                .unwrap_or_else(|_| Err(format!("{}: unreadable", path.display())));
            let mut l = lock(&LIBRARY);
            l.loading = false;
            match read {
                Ok(song) => {
                    l.ready = Some(song);
                    l.next = l.next.wrapping_add(1);
                }
                Err(e) => {
                    eprintln!("[mods] free solo music: {e}");
                    l.errors.push(e);
                    if let Some(s) = &mut l.songs {
                        s.retain(|p| *p != path);
                    }
                }
            }
        });
    }
    true
}

/// The game mode and the game path.
const GAME_MODE: u32 = 0x0053_5c10;
const MODE_FREE_RIDE: u8 = 4;

/// The ride is a plain free ride, not a race nor a challenge.
pub(super) fn free_ride(c: &mut Cpu) -> bool {
    c.bus.read8(GAME_MODE) == MODE_FREE_RIDE && c.bus.read8(GAME_MODE + 1) == 0
}

fn update_intensity(c: &mut Cpu) {
    let (sys, back) = (c.g[A0][0] as u32, c.g[RA][0] as u32);
    INTENSITY.call(c);
    if c.pc != back {
        return;
    }
    if !free_ride(c) {
        return;
    }
    RIDING.store(true, Ordering::Relaxed);
    let Some(volume) = wanted() else { return };
    let rider = keep_call(c, |c| wind::listen(c, sys)).ok().flatten();
    // The player's music setting, without the ducking and our own silence.
    let music = read_audio(c, sys, |a| a.sound_volume[MUSIC_VOLUME].cur_volume);
    let mut deck = lock(&DECK);
    let d = deck.get_or_insert_with(|| Deck {
        player: Player::default(),
        age: 0,
    });
    d.age = 0;
    match rider {
        Some(r) => {
            d.player.aim(r.kmh, r.in_air);
            d.player.set_volume(volume * music);
        }
        None => d.player.set_volume(0.0),
    }
}

/// Around the whole update: in a ride with a soundtrack the game's music is
/// silent, and anywhere else it has its volume back.
fn audio_update(c: &mut Cpu) {
    let (sys, back) = (c.g[A0][0] as u32, c.g[RA][0] as u32);
    RIDING.store(false, Ordering::Relaxed);
    UPDATE.call(c);
    if c.pc != back {
        return;
    }
    if RIDING.load(Ordering::Relaxed) && wanted().is_some() && read_ahead() {
        with_audio(c, sys, |a| {
            a.sound_volume[MUSIC_VOLUME].applied_volume = 0.0
        });
        MUTED.store(true, Ordering::Relaxed);
    } else if MUTED.swap(false, Ordering::Relaxed) {
        // As the game does it itself (`SetupChannelGains`): set it to what it is set to.
        let volume = read_audio(c, sys, |a| a.sound_volume[MUSIC_VOLUME].set_volume);
        let result = c.g[V0];
        let _ = keep_call(c, |c| {
            c.f[12] = volume.to_bits();
            gcall(c, SET_CHANNEL_VOLUME, [sys, MUSIC_VOLUME as u32])
        });
        c.g[V0] = result;
    }
}

fn mix(layout: SpeakerLayout, out: &mut [i16]) {
    beat::set(mix_song(layout, out));
}

/// Returns where the song is at the start of this block.
fn mix_song(layout: SpeakerLayout, out: &mut [i16]) -> Option<Beat> {
    let mut deck = lock(&DECK);
    let d = deck.as_mut()?;
    d.age = d.age.saturating_add(1);
    if d.age > STALE_BLOCKS || wanted().is_none() {
        d.player.set_volume(0.0);
    }
    if d.age > NEW_RIDE_BLOCKS {
        d.player.stop_if_silent();
    }
    if SKIP.swap(false, Ordering::Relaxed) {
        d.player = Player::default();
    }
    if d.player.needs_song() {
        // Never wait for the overlay or the reader here.
        if d.age <= STALE_BLOCKS
            && let Ok(mut l) = LIBRARY.try_lock()
            && let Some(song) = l.ready.take()
        {
            l.playing.clone_from(&song.title);
            d.player.play(song);
        } else {
            return None;
        }
    }
    let beat = d.player.beat();
    for frame in out.chunks_exact_mut(layout.channels()) {
        let sound = d.player.frame();
        wind::add_frame(layout, frame, sound, 0.0);
    }
    beat
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_game_base::difftest::{DATA, RA as BACK, fresh};

    const SYS: u32 = DATA + 0x8000;

    fn returns(c: &mut Cpu) {
        c.pc = c.g[RA][0] as u32;
    }

    #[test]
    fn the_music_comes_back_when_the_ride_ends() {
        UPDATE.set_for_host(returns);
        let mut c = fresh();
        with_audio(&mut c, SYS, |a| {
            let v = &mut a.sound_volume[MUSIC_VOLUME];
            (v.set_volume, v.applied_volume) = (0.75, 0.0);
        });
        // The game's own function computes it again.
        MUTED.store(true, Ordering::Relaxed);
        c.g[A0][0] = SYS as u64;
        c.g[RA][0] = BACK as u64;
        c.pc = AUDIO_UPDATE;
        audio_update(&mut c);
        assert_eq!(c.pc, BACK);
        assert!(!MUTED.load(Ordering::Relaxed));
        let set = read_audio(&mut c, SYS, |a| a.sound_volume[MUSIC_VOLUME].set_volume);
        assert_eq!(set, 0.75, "the player's setting is not changed");
    }
}
