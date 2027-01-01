// SPDX-License-Identifier: MIT
//! The rider in Free Solo: no voice, a breath instead (`breath_synth.rs`).
//! Details: `docs/mods/sfx.md`.

use std::sync::Mutex;

use ssx3_audio::SpeakerLayout;
use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};

use super::breath_synth::{Body, BreathSynth};
use super::config::{self, FreeSoloVoice, ModsConfig, WIND_VOLUME_RANGE};
use super::controls::keep_call;
use super::{Module, Status, at, free_solo_music, wind};

pub const MODULE: Module = Module {
    title: "Voix et souffle Free Solo",
    summary: "Le rider ne parle plus, il respire.",
    status: Status::Active,
    points: &[
        at(GRUNT, "SSXAudioSystem_PlayRiderGrunt"),
        at(LINES[0].0, "SSXAudioSystem_RiderSay2083"),
        at(LINES[1].0, "SSXAudioSystem_RiderSay2082"),
        at(LINES[2].0, "SSXAudioSystem_SpeechWipeoutRecover"),
        at(LINES[3].0, "SSXAudioSystem_RiderSay207D"),
        at(LINES[4].0, "SSXAudioSystem_SpeechRiderCollision"),
        at(LINES[5].0, "SSXAudioSystem_RiderSay2077"),
        at(LINES[6].0, "SSXAudioSystem_RiderSay20D3"),
        at(LINES[7].0, "SSXAudioSystem_RiderSay20D4"),
        at(LINES[8].0, "SSXAudioSystem_RiderSay20B9"),
        at(LINES[9].0, "SSXAudioSystem_RiderSay20B8"),
        at(
            wind::UPDATE_INTENSITY,
            "SSXAudioSystem_UpdateMusicIntensity",
        ),
    ],
    install,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let v = &mut c.free_solo_voice;
    ui.checkbox(&mut v.mute_voice, "Couper la voix du rider en Free Solo");
    ui.checkbox(&mut v.breath, "Respiration en Free Solo");
    ui.add_enabled(
        v.breath,
        egui::Slider::new(&mut v.volume, WIND_VOLUME_RANGE).text("Volume de la respiration"),
    );
    ui.label(egui::RichText::new("Suit aussi le volume des effets du jeu.").weak());
}

/// The effort grunts: `SSXAudioSystem_PlayRiderGrunt(sys, rider, kind, force)`.
const GRUNT: u32 = 0x0029_f660;

static GRUNT_PREV: Prev = Prev::new();
static LINE_PREV: [Prev; 10] = [const { Prev::new() }; 10];

/// The original function `N` of [`LINES`], unless the voice is off.
fn line<const N: usize>(c: &mut Cpu) {
    speak(c, &LINE_PREV[N]);
}

/// Everything a rider says during a ride. None of these returns a value nor
/// does anything but speak. (Lines 0x20bc and 0x20bd are the menus'.)
const LINES: [(u32, fn(&mut Cpu)); 10] = [
    (0x0029_fcc8, line::<0>),
    (0x0029_ff80, line::<1>),
    (0x002a_02d8, line::<2>),
    (0x002a_0560, line::<3>),
    (0x002a_0a30, line::<4>),
    (0x002a_0e70, line::<5>),
    (0x002a_1138, line::<6>),
    (0x002a_1280, line::<7>),
    (0x002a_1400, line::<8>),
    (0x002a_1560, line::<9>),
];

fn grunt(c: &mut Cpu) {
    speak(c, &GRUNT_PREV);
}

static INTENSITY: Prev = Prev::new();

/// Mixed blocks without news before the breath fades (a third of a second).
const STALE_BLOCKS: u32 = 32;

struct Breath {
    body: Body,
    volume: f32,
    age: u32,
    synth: BreathSynth,
}

static BREATH: Mutex<Option<Breath>> = Mutex::new(None);

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(GRUNT, grunt, &GRUNT_PREV)?;
    for ((at, f), prev) in LINES.into_iter().zip(&LINE_PREV) {
        h.chain(at, f, prev)?;
    }
    h.chain(wind::UPDATE_INTENSITY, update_intensity, &INTENSITY)?;
    ssx3_audio::add_mixer(mix);
    Ok(())
}

/// The settings while Free Solo is being played.
fn settings(c: &mut Cpu) -> Option<FreeSoloVoice> {
    let on = config::active(|c| c.free_solo.enabled.then(|| c.free_solo_voice.clone())).flatten();
    on.filter(|_| free_solo_music::free_ride(c))
}

fn speak(c: &mut Cpu, original: &Prev) {
    let quiet = settings(c).is_some_and(|s| s.mute_voice);
    say(c, original, quiet);
}

fn say(c: &mut Cpu, original: &Prev, quiet: bool) {
    if quiet {
        c.pc = c.g[RA][0] as u32;
    } else {
        original.call(c);
    }
}

/// The original function, then what the breath needs of this frame.
fn update_intensity(c: &mut Cpu) {
    let (sys, back) = (c.g[A0][0] as u32, c.g[RA][0] as u32);
    INTENSITY.call(c);
    if c.pc != back {
        return;
    }
    let Some(s) = settings(c).filter(|s| s.breath) else {
        return;
    };
    if let Ok(Some(r)) = keep_call(c, |c| wind::listen(c, sys)) {
        let body = Body {
            kmh: r.kmh,
            in_air: r.in_air,
            fallen: r.fallen,
        };
        hear(body, r.volume * s.volume);
    }
}

fn hear(body: Body, volume: f32) {
    let mut breath = BREATH.lock().unwrap_or_else(|e| e.into_inner());
    let b = breath.get_or_insert_with(|| Breath {
        body,
        volume,
        age: 0,
        synth: BreathSynth::new(),
    });
    (b.body, b.volume, b.age) = (body, volume, 0);
}

fn mix(layout: SpeakerLayout, out: &mut [i16]) {
    let mut breath = BREATH.lock().unwrap_or_else(|e| e.into_inner());
    let Some(b) = breath.as_mut() else { return };
    b.age = b.age.saturating_add(1);
    // In pause the body stays as it was, and its breath with it.
    let volume = if b.age > STALE_BLOCKS { 0.0 } else { b.volume };
    b.synth.aim(b.body, volume);
    if b.synth.is_silent() {
        return;
    }
    for frame in out.chunks_exact_mut(layout.channels()) {
        let v = b.synth.frame();
        wind::add_frame(layout, frame, [v; 2], 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_game_base::difftest::{RA as BACK, fresh};

    static SPOKEN: Prev = Prev::new();

    #[test]
    fn a_quiet_rider_says_nothing_and_the_game_goes_on() {
        SPOKEN.set_for_host(|c| {
            c.g[V0][0] = 77;
            c.pc = c.g[RA][0] as u32;
        });
        for quiet in [false, true] {
            let mut c = fresh();
            c.g[RA][0] = BACK as u64;
            c.g[V0][0] = 0;
            c.pc = GRUNT;
            say(&mut c, &SPOKEN, quiet);
            assert_eq!(c.pc, BACK);
            assert_eq!(c.g[V0][0] == 77, !quiet);
        }
    }

    #[test]
    fn the_breath_is_mixed_then_fades_in_pause() {
        let stereo = SpeakerLayout::Stereo;
        let moving = Body {
            kmh: 90.0,
            ..Body::default()
        };
        let mut heard = 0i64;
        for _ in 0..400 {
            hear(moving, 1.0);
            let mut block = [0i16; 1024];
            mix(stereo, &mut block);
            heard += block.iter().map(|v| (*v as i64).abs()).sum::<i64>();
        }
        assert!(heard > 0);
        for _ in 0..100 {
            mix(stereo, &mut [0; 1024]);
        }
        let mut block = [1234i16; 1024];
        mix(stereo, &mut block);
        assert_eq!(block, [1234; 1024]);
    }
}
