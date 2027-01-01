// SPDX-License-Identifier: MIT
//! The wind: Legacy is the game's own (one loop, in the long jumps only), New
//! is synthesised from the rider's speed. Details: `docs/mods/sfx.md`.

use std::sync::Mutex;

use ssx3_audio::SpeakerLayout;
use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_base::audio::read_audio;
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_game_base::race::read_rider;

use super::config::{self, ModsConfig, WIND_VOLUME_RANGE};
use super::controls::{keep_call, legacy_or_new};
use super::wind_synth::{RATE, WindSynth};
use super::{Module, Status, at};

pub const MODULE: Module = Module {
    title: "Vent",
    summary: "Vent calculé en direct, selon la vitesse et les sauts.",
    status: Status::Active,
    points: &[
        at(UPDATE_INTENSITY, "SSXAudioSystem_UpdateMusicIntensity"),
        at(START_WIND_LOOP, "SSXAudioSystem_StartAmbienceLoop"),
    ],
    install,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let w = &mut c.wind;
    legacy_or_new(ui, "Vent", &mut w.new_wind);
    ui.add_enabled(
        w.new_wind,
        egui::Slider::new(&mut w.volume, WIND_VOLUME_RANGE).text("Volume du vent"),
    );
    ui.label(egui::RichText::new("Legacy : une boucle, dans les grands sauts.").weak());
    ui.label(egui::RichText::new("New suit aussi le volume des effets du jeu.").weak());
}

/// `SSXAudioSystem_UpdateMusicIntensity(sys)`: once per frame while a game is loaded.
pub(super) const UPDATE_INTENSITY: u32 = 0x0028_c8c8;
/// `SSXAudioSystem_StartAmbienceLoop(sys)`: the original wind.
const START_WIND_LOOP: u32 = 0x0029_10e0;
/// `SSXAudioSystem_FindRider(sys, which)`, and the leading local player.
const FIND_RIDER: u32 = 0x0028_5d98;
const LEADING_PLAYER: u32 = 0xffff_ffff;
/// `Rider_GetMainState(rider)`.
const GET_MAIN_STATE: u32 = 0x0011_fe98;
const STATE_AIR: u32 = 1;
const STATE_WIPEOUT: u32 = 2;
/// The chase camera's factor from the game's speed to km/h, below `gp`.
const KMH_GP: u32 = 0x6b28;
/// The volume control of the general effects, which the original wind follows.
const SFX_VOLUME: usize = 5;

static INTENSITY: Prev = Prev::new();
static WIND_LOOP: Prev = Prev::new();

/// What the rider hears, as the game last said.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Rider {
    pub kmh: f32,
    pub in_air: bool,
    pub fallen: bool,
    /// 0 to 1 and above: the effects' volume times the overlay's.
    pub volume: f32,
}

/// Mixed blocks without news of the rider before the wind dies down (a third
/// of a second): the game is loading, in a menu, or stopped.
const STALE_BLOCKS: u32 = 32;

struct Wind {
    rider: Rider,
    age: u32,
    synth: WindSynth,
}

static WIND: Mutex<Option<Wind>> = Mutex::new(None);

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(UPDATE_INTENSITY, update_intensity, &INTENSITY)?;
    h.chain(START_WIND_LOOP, start_wind_loop, &WIND_LOOP)?;
    ssx3_audio::add_mixer(mix);
    Ok(())
}

/// The overlay's wind volume, `None` in Legacy.
fn new_wind() -> Option<f32> {
    config::active(|c| c.wind.new_wind.then_some(c.wind.volume)).flatten()
}

fn hear(rider: Rider) {
    let mut wind = WIND.lock().unwrap_or_else(|e| e.into_inner());
    let w = wind.get_or_insert_with(|| Wind {
        rider,
        age: 0,
        synth: WindSynth::new(),
    });
    (w.rider, w.age) = (rider, 0);
}

/// The original function, then what the wind needs of this frame.
fn update_intensity(c: &mut Cpu) {
    let (sys, back) = (c.g[A0][0] as u32, c.g[RA][0] as u32);
    INTENSITY.call(c);
    if c.pc != back {
        return;
    }
    let Some(volume) = new_wind() else {
        return;
    };
    if let Ok(Some(mut rider)) = keep_call(c, |c| listen(c, sys)) {
        rider.volume *= volume;
        hear(rider);
    }
}

/// The rider now; `None` while the game is paused.
pub(super) fn listen(c: &mut Cpu, sys: u32) -> Result<Option<Rider>, Unwound> {
    let (paused, volume) = read_audio(c, sys, |a| {
        (
            a.audio_paused != 0 || a.sfx_paused != 0,
            a.sound_volume[SFX_VOLUME].applied_volume,
        )
    });
    if paused {
        return Ok(None);
    }
    let rider = gcall(c, FIND_RIDER, [sys, LEADING_PLAYER])?;
    if rider == 0 {
        return Ok(None);
    }
    ride(c, rider, volume).map(Some)
}

fn ride(c: &mut Cpu, rider: u32, volume: f32) -> Result<Rider, Unwound> {
    let state = gcall(c, GET_MAIN_STATE, [rider])?;
    let [x, y, z, _] = read_rider(c, rider, |r| r.velocity);
    let to_kmh = f32::from_bits(c.bus.read32((c.g[GP][0] as u32).wrapping_sub(KMH_GP)));
    Ok(Rider {
        kmh: (x * x + y * y + z * z).sqrt() * to_kmh,
        in_air: state == STATE_AIR,
        fallen: state == STATE_WIPEOUT,
        volume,
    })
}

/// In New, the original loop does not start.
fn start_wind_loop(c: &mut Cpu) {
    if new_wind().is_some() {
        c.pc = c.g[RA][0] as u32;
    } else {
        WIND_LOOP.call(c);
    }
}

/// Add the wind to one block of the game's sound.
fn mix(layout: SpeakerLayout, out: &mut [i16]) {
    mix_wind(new_wind().is_some(), layout, out);
}

fn mix_wind(new: bool, layout: SpeakerLayout, out: &mut [i16]) {
    let mut wind = WIND.lock().unwrap_or_else(|e| e.into_inner());
    let Some(w) = wind.as_mut() else { return };
    let rider = if w.age < STALE_BLOCKS && new {
        w.age += 1;
        w.rider
    } else {
        Rider::default()
    };
    w.synth.aim(rider.kmh, rider.in_air, rider.volume);
    if w.synth.is_silent() {
        return;
    }
    for frame in out.chunks_exact_mut(layout.channels()) {
        let sound = w.synth.frame();
        add_frame(layout, frame, sound, REAR);
    }
}

/// Add a stereo frame (1.0 being full scale) to one of the game's. The rears
/// take the other side at `rear`: wider than two copies.
pub(super) fn add_frame(layout: SpeakerLayout, frame: &mut [i16], [l, r]: [f32; 2], rear: f32) {
    let mut add = |k: usize, v: f32| {
        frame[k] = (frame[k] as f32 + v * 32767.0).clamp(-32768.0, 32767.0) as i16;
    };
    if layout == SpeakerLayout::Mono {
        return add(0, (l + r) * 0.5);
    }
    add(0, l);
    add(1, r);
    let n = layout.channels();
    if n > 2 && rear > 0.0 {
        add(n - 2, r * rear);
        add(n - 1, l * rear);
    }
}

const REAR: f32 = 0.6;
const _: () = assert!(RATE == ssx3_audio::RATE);

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_game_base::audio::with_audio;
    use ssx3_game_base::difftest::{DATA, GAME_GP, fresh};
    use ssx3_game_base::race::rider_handler::RIDER_HANDLER_STATE;
    use ssx3_game_base::race::with_rider;

    const SYS: u32 = DATA + 0x8000;
    const RIDER: u32 = DATA + 0x1000;
    const HANDLER: u32 = DATA + 0x3000;

    #[test]
    fn a_paused_game_gives_no_wind() {
        let mut c = fresh();
        with_audio(&mut c, SYS, |a| a.audio_paused = 1);
        assert_eq!(listen(&mut c, SYS).ok(), Some(None));
    }

    #[test]
    fn mixing_reaches_every_speaker_but_the_centre_and_bass() {
        for layout in SpeakerLayout::ALL {
            let n = layout.channels();
            let mut heard = vec![0i64; n];
            for _ in 0..60 {
                hear(Rider {
                    kmh: 100.0,
                    in_air: false,
                    fallen: false,
                    volume: 1.0,
                });
                let mut block = vec![0i16; 512 * n];
                mix_wind(true, layout, &mut block);
                for (i, s) in block.iter().enumerate() {
                    heard[i % n] += (*s as i64).abs();
                }
            }
            for (k, sum) in heard.iter().enumerate() {
                let silent = n == 6 && (k == 2 || k == 3);
                assert_eq!(*sum == 0, silent, "{layout:?} channel {k}");
            }
        }
        // No news of the rider: the wind dies, and the game's sound is untouched.
        for _ in 0..600 {
            mix_wind(true, SpeakerLayout::Stereo, &mut [0; 1024]);
        }
        let mut block = [1234i16; 1024];
        mix_wind(true, SpeakerLayout::Stereo, &mut block);
        assert_eq!(block, [1234; 1024]);
    }

    #[test]
    fn the_rider_is_read_in_kmh() {
        for state in [0, STATE_AIR, STATE_WIPEOUT] {
            let mut c = fresh();
            c.g[GP][0] = GAME_GP as u64;
            c.bus.write32(GAME_GP - KMH_GP, 0.5f32.to_bits());
            c.bus.write32(HANDLER + RIDER_HANDLER_STATE, state);
            with_rider(&mut c, RIDER, |r| {
                r.velocity = [30.0, 40.0, 0.0, 9.0];
                r.rider_handler = HANDLER;
            });
            let want = Rider {
                kmh: 25.0,
                in_air: state == STATE_AIR,
                fallen: state == STATE_WIPEOUT,
                volume: 0.8,
            };
            assert_eq!(ride(&mut c, RIDER, 0.8).ok(), Some(want));
        }
    }
}
