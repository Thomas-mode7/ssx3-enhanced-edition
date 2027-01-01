// SPDX-License-Identifier: MIT
//! Trip Viz: the mountain in other colours, with lights in the sky, in time
//! with the music. Off by default. The picture is graded before the HUD by
//! `ssx3_gfx::grade`: no texture, light nor track data changes.
//! Details: `docs/mods/trip-viz.md`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::time::Instant;

use egui::{Color32, RichText, Sense, Slider, vec2};
use ssx3_audio::beat::{self, Beat};
use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_base::audio::{MUSIC_SYS, read_audio};
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_game_base::scratch::lend;
use ssx3_gfx::grade::{self, Grade, Rgb};

use super::config::{self, ModsConfig, Pool, Sky, TripViz};
use super::controls::keep_call;
use super::{Module, Status, at};

pub const MODULE: Module = Module {
    title: "Trip Viz",
    summary: "Palettes, ciels animés et pulsation, en rythme avec la musique.",
    status: Status::Active,
    points: &[
        at(AUDIO_UPDATE, "SSXAudioSystem_Update"),
        at(UPDATE_INTENSITY, "SSXAudioSystem_UpdateMusicIntensity"),
        at(SET_ACT_DIRECT, "scePadSetActDirect"),
    ],
    install,
    ui,
};

/// `SSXAudioSystem_Update(sys, dt)`: every frame, in menus too.
const AUDIO_UPDATE: u32 = 0x0028_5bf8;
/// `SSXAudioSystem_UpdateMusicIntensity(sys)`: every frame of a loaded track.
const UPDATE_INTENSITY: u32 = 0x0028_c8c8;
/// `scePadSetActDirect(port, slot, data)`: the two motors, in `data[0..2]`.
const SET_ACT_DIRECT: u32 = 0x0040_0190;
/// `SongInstance_GetPositionMs` and `_GetBeatMs`, under the sound's lock.
const SONG_POSITION_MS: u32 = 0x002b_2600;
const SONG_BEAT_MS: u32 = 0x002b_2690;
const SND_LOCK: u32 = 0x003b_58a0;
const SND_UNLOCK: u32 = 0x003b_58d8;
/// In the song's record: beats in a measure.
const BEATS_PER_MEASURE: u32 = 0x64;
const MUSIC_VOLUME: usize = 1;
/// The game path byte, 2 with several players on the screen.
const GAME_PATH: u32 = 0x0053_5c11;

// ---------------------------------------------------------------- palettes

/// Shadow to light, then the glow: five colours, or four flat inks.
struct Palette {
    name: &'static str,
    ramp: &'static [u32],
    glow: u32,
    pool: Pool,
    sky: Sky,
}

const fn palette(
    name: &'static str,
    pool: Pool,
    sky: Sky,
    ramp: &'static [u32],
    glow: u32,
) -> Palette {
    Palette {
        name,
        ramp,
        glow,
        pool,
        sky,
    }
}

/// (The configuration keeps an index: new ones go at the end.)
#[rustfmt::skip]
const PALETTES: &[Palette] = &[
    palette("Bleu nuit", Pool::Calm, Sky::Aurora, &[0x04060f, 0x0d1b3a, 0x2a4f8c, 0x86b6f2, 0xf0f7ff], 0xfda856),
    palette("Aurore glaciaire", Pool::Calm, Sky::Aurora, &[0x020612, 0x0f2c4c, 0x247d74, 0x7db4ff, 0xf0ffff], 0xfda856),
    palette("Améthyste", Pool::Calm, Sky::Vortex, &[0x100026, 0x33095e, 0x8d45d2, 0xc684ff, 0xecccff], 0xdebb19),
    palette("Braise", Pool::Calm, Sky::Aurora, &[0x0f0808, 0x432433, 0xb84a0c, 0xecd2a4, 0xfff2e0], 0x2cd1fe),
    palette("Vortex", Pool::Calm, Sky::Vortex, &[0x080f2a, 0x1b2447, 0x3c5274, 0x5cc0c0, 0xe0ffff], 0xfda856),
    palette("Lagon citron", Pool::Vivid, Sky::Vortex, &[0x06021f, 0x231a96, 0x00aecb, 0xb4ff3e, 0xfffde0], 0xffb056),
    palette("Nuit fuchsia", Pool::Vivid, Sky::Vortex, &[0x0b0330, 0x3f12b8, 0xb62cff, 0xff9bea, 0xfff6d8], 0x7dff9a),
    palette("Jungle néon", Pool::Vivid, Sky::Aurora, &[0x02091f, 0x07427a, 0x00c485, 0xd6ff5a, 0xffffff], 0xc98bff),
    palette("Soleil violet", Pool::Vivid, Sky::Vortex, &[0x120034, 0x5a1fae, 0xf57c1c, 0xffe04a, 0xfffbe6], 0x35e0ff),
    palette("Mirage", Pool::Vivid, Sky::Aurora, &[0x130545, 0x2947e0, 0x2ad8e0, 0xffc8f4, 0xffffff], 0xffd23c),
    palette("Aurore acide", Pool::Vivid, Sky::Aurora, &[0x001626, 0x0a5f8c, 0x7a5cff, 0x5cffd0, 0xfbffd6], 0xffb056),
    palette("Encre bleue", Pool::Inks, Sky::Vortex, &[0x000000, 0x10287c, 0x2a8cff, 0xe8f6ff], 0xffb056),
    palette("Encre arcade", Pool::Inks, Sky::Vortex, &[0x12002e, 0x1f4fe0, 0xff8ad8, 0xfff26b], 0x7dff9a),
    palette("Encre verte", Pool::Inks, Sky::Aurora, &[0x000000, 0x0f5428, 0x3dff6a, 0xf0ffe0], 0xc98bff),
    palette("Encre bord de mer", Pool::Inks, Sky::Vortex, &[0x041a2e, 0x007f8c, 0xff9a3c, 0xfff4c8], 0xc98bff),
    palette("Encre ambre", Pool::Inks, Sky::Aurora, &[0x000000, 0x634600, 0xffb000, 0xfff8e0], 0x35e0ff),
    palette("Encre acide", Pool::Inks, Sky::Vortex, &[0x180038, 0x7a2cff, 0x2effc8, 0xf6ff6b], 0xffb056),
];

fn rgb(c: u32) -> Rgb {
    [16, 8, 0].map(|s| (c >> s & 0xff) as f32 / 255.0)
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn mix3(a: Rgb, b: Rgb, k: f32) -> Rgb {
    std::array::from_fn(|i| mix(a[i], b[i], k))
}

/// What a palette asks of the grade; two of them fade into each other.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    ramp: [Rgb; 5],
    glow: Rgb,
    inks: f32,
    aurora: f32,
    vortex: f32,
}

impl Look {
    fn of(palette: usize, sky: Sky) -> Look {
        let p = &PALETTES[palette % PALETTES.len()];
        let ramp = match *p.ramp {
            // The grade draws the steps 0, 1, 3 and 4.
            [a, b, c, d] => [rgb(a), rgb(b), mix3(rgb(b), rgb(c), 0.5), rgb(c), rgb(d)],
            _ => std::array::from_fn(|i| rgb(p.ramp[i])),
        };
        let sky = if sky == Sky::Auto { p.sky } else { sky };
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        Look {
            ramp,
            glow: rgb(p.glow),
            inks: on(p.pool == Pool::Inks),
            aurora: on(sky == Sky::Aurora),
            vortex: on(sky == Sky::Vortex),
        }
    }

    fn towards(&self, to: &Look, k: f32) -> Look {
        Look {
            ramp: std::array::from_fn(|i| mix3(self.ramp[i], to.ramp[i], k)),
            glow: mix3(self.glow, to.glow, k),
            inks: mix(self.inks, to.inks, k),
            aurora: mix(self.aurora, to.aurora, k),
            vortex: mix(self.vortex, to.vortex, k),
        }
    }
}

// ---------------------------------------------------------------- the show

/// A palette stays at least this long, and changes after [`NO_BEAT`] when the
/// music has no known tempo (seconds).
const LEAST: f32 = 12.0;
const NO_BEAT: f32 = 30.0;
/// Seconds to come in and go out with the option.
const ENTER: f32 = 1.0;
/// The pulse: a soft rise, then a slow fall (seconds).
const RISE: f32 = 0.09;
const FALL: f32 = 0.16;
/// Least time between two pulses, so that the picture never beats more than
/// three times a second (photosensitivity).
const PULSE_GAP: f32 = 0.34;
/// The controller's large motor: how long a beat drives it, and the range it
/// answers to.
const KICK: f32 = 0.1;
const MOTOR: std::ops::RangeInclusive<f32> = 50.0..=255.0;

struct Show {
    /// How much of the effect is in, 0 to 1.
    level: f32,
    from: Look,
    to: Look,
    /// Progress from one look to the other, and the seconds it takes.
    fade: f32,
    fade_time: f32,
    palette: usize,
    /// The palette and the sky of the settings when last looked at.
    asked: Option<(u32, Sky)>,
    /// Seconds since the palette changed, and bars.
    held: f32,
    bars: u32,
    /// The last beat seen, and the pulse it gave.
    beat: Option<i64>,
    pulse_age: f32,
    pulse_size: f32,
    time: f32,
    random: u32,
    /// The last settings, to go out with.
    settings: TripViz,
}

/// What one frame gives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Out {
    grade: Option<Grade>,
    /// The large motor, 0 to 255.
    motor: u8,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Show {
    fn new(random: u32) -> Show {
        let look = Look::of(0, Sky::Off);
        Show {
            level: 0.0,
            from: look,
            to: look,
            fade: 1.0,
            fade_time: 1.0,
            palette: 0,
            asked: None,
            held: 0.0,
            bars: 0,
            beat: None,
            pulse_age: f32::MAX,
            pulse_size: 0.0,
            time: 0.0,
            random: random | 1,
            settings: TripViz::default(),
        }
    }

    fn look(&self) -> Look {
        self.from.towards(&self.to, smooth(self.fade))
    }

    fn change(&mut self, palette: usize, sky: Sky, seconds: f32) {
        self.from = self.look();
        self.to = Look::of(palette, sky);
        self.palette = palette;
        (self.fade, self.fade_time) = (0.0, seconds.max(0.05));
        (self.held, self.bars) = (0.0, 0);
    }

    /// Another palette of the pool, at random.
    fn next_palette(&mut self, pool: Pool) -> usize {
        let others: Vec<usize> = (0..PALETTES.len())
            .filter(|i| *i != self.palette && (pool == Pool::All || PALETTES[*i].pool == pool))
            .collect();
        // (xorshift)
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        others[self.random as usize % others.len()]
    }

    /// A new beat: a pulse, and every so many bars another palette.
    fn on_beat(&mut self, t: &TripViz, b: &Beat) {
        let whole = b.beats.floor();
        let seen = self.beat.replace(whole as i64);
        // (The first one seen may be half over.)
        if seen.is_none() || seen == self.beat {
            return;
        }
        let first = (whole as i64).rem_euclid(b.bar.max(1) as i64) == 0;
        if self.pulse_age >= PULSE_GAP {
            self.pulse_age = (b.beats - whole) as f32 * b.beat_ms / 1000.0;
            self.pulse_size = if first { 1.0 } else { 0.6 };
        }
        if first {
            self.bars += 1;
            if t.follow_music && self.bars >= t.bars && self.held >= LEAST {
                let next = self.next_palette(t.pool);
                let two_bars = 2.0 * b.bar as f32 * b.beat_ms / 1000.0;
                self.change(next, t.sky, two_bars.clamp(2.0, 8.0));
            }
        }
    }

    /// One frame: `dt` seconds later, with the beat now heard. `settings` is
    /// `None` when the option is off; `at_once`: the overlay changed something
    /// and shows a few frames only.
    fn step(
        &mut self,
        settings: Option<&TripViz>,
        beat: Option<Beat>,
        dt: f32,
        at_once: bool,
    ) -> Out {
        let goal = if settings.is_some() { 1.0 } else { 0.0 };
        let way = if at_once { 1.0 } else { dt / ENTER };
        self.level += (goal - self.level).clamp(-way, way);
        let Some(t) = settings else {
            if self.level <= 0.0 {
                // Start afresh the next time.
                (self.asked, self.beat) = (None, None);
                return Out::default();
            }
            // Going out: the colours only.
            let grade = self.grade(&self.settings, 0.0);
            return Out {
                grade: Some(grade),
                motor: 0,
            };
        };
        self.settings.clone_from(t);
        if self.asked != Some((t.palette, t.sky)) {
            let (same, first) = match self.asked {
                Some((p, _)) => (p == t.palette, false),
                None => (false, true),
            };
            self.asked = Some((t.palette, t.sky));
            let palette = if same {
                self.palette
            } else {
                t.palette as usize
            };
            self.change(palette, t.sky, 1.0);
            if first || at_once {
                self.fade = 1.0;
            }
        }
        self.time += dt;
        self.held += dt;
        self.pulse_age += dt;
        self.fade = (self.fade + dt / self.fade_time).min(1.0);
        match &beat {
            Some(b) => self.on_beat(t, b),
            None => {
                self.beat = None;
                if t.follow_music && self.held >= NO_BEAT {
                    let next = self.next_palette(t.pool);
                    self.change(next, t.sky, 4.0);
                }
            }
        }
        let pulse = self.pulse();
        let kick = t.rumble > 0.0 && self.pulse_age < KICK;
        Out {
            grade: Some(self.grade(t, pulse)),
            motor: if kick {
                mix(*MOTOR.start(), *MOTOR.end(), t.rumble * self.pulse_size) as u8
            } else {
                0
            },
        }
    }

    fn pulse(&self) -> f32 {
        let a = self.pulse_age;
        let shape = if a < RISE {
            smooth(a / RISE)
        } else {
            (-(a - RISE) / FALL).exp()
        };
        shape * self.pulse_size
    }

    fn grade(&self, t: &TripViz, pulse: f32) -> Grade {
        let look = self.look();
        let level = smooth(self.level);
        Grade {
            ramp: look.ramp,
            glow: look.glow,
            drain: level * t.colour,
            tint: level * t.colour * 0.9,
            relief: t.relief,
            inks: look.inks,
            beat: level * t.pulse * pulse,
            zoom: level * t.zoom * pulse * 0.02,
            aurora: look.aurora,
            vortex: look.vortex,
            // (No stars without a sky.)
            stars: look.aurora.max(look.vortex),
            sky: level * t.sky_light,
            time: self.time,
        }
    }
}

// ---------------------------------------------------------------- the game

static UPDATE: Prev = Prev::new();
static INTENSITY: Prev = Prev::new();
static ACT_DIRECT: Prev = Prev::new();

/// The track's part of the audio update ran this frame.
static RIDING: AtomicBool = AtomicBool::new(false);
/// The overlay changed the settings: show them without a fade.
static AT_ONCE: AtomicBool = AtomicBool::new(false);
/// The motor asked for by the show, and the one last sent.
static MOTOR_WANTED: AtomicU8 = AtomicU8::new(0);
static MOTOR_SENT: AtomicU8 = AtomicU8::new(0);
/// The game's own six motor bytes for the first controller (the first four
/// are enough: only two are used).
static GAME_MOTORS: AtomicU32 = AtomicU32::new(0);
/// Our own call to the pad library is running.
static SENDING: AtomicBool = AtomicBool::new(false);

struct Stage {
    show: Show,
    last: Option<Instant>,
}

static STAGE: Mutex<Option<Stage>> = Mutex::new(None);

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(AUDIO_UPDATE, audio_update, &UPDATE)?;
    h.chain(UPDATE_INTENSITY, update_intensity, &INTENSITY)?;
    h.chain(SET_ACT_DIRECT, set_act_direct, &ACT_DIRECT)
}

/// The next frames show the new settings at once (the overlay pauses the
/// game and runs only a few).
pub(super) fn settings_changed() {
    AT_ONCE.store(true, Ordering::Relaxed);
}

fn settings() -> Option<TripViz> {
    config::active(|c| c.trip_viz.enabled.then(|| c.trip_viz.clone())).flatten()
}

/// The beat of the game's own music; `None` while it is silent or stopped.
fn game_beat(c: &mut Cpu, sys: u32) -> Result<Option<Beat>, Unwound> {
    let (playing, song, volume) = read_audio(c, sys, |a| {
        (
            a.music_song_playing != 0,
            a.music_song_instance,
            a.sound_volume[MUSIC_VOLUME].applied_volume,
        )
    });
    // (Also silent while the Free Solo soundtrack plays instead.)
    if !playing || song == 0 || volume <= 0.0 {
        return Ok(None);
    }
    gcall(c, SND_LOCK, [sys.wrapping_add(MUSIC_SYS)])?;
    gcall(c, SONG_POSITION_MS, [song])?;
    let position = f32::from_bits(c.f[0]);
    gcall(c, SONG_BEAT_MS, [song])?;
    let beat_ms = f32::from_bits(c.f[0]);
    gcall(c, SND_UNLOCK, [])?;
    let record = c.bus.read32(song);
    let bar = c.bus.read32(record.wrapping_add(BEATS_PER_MEASURE));
    Ok(
        (position > 0.0 && (150.0..=3000.0).contains(&beat_ms)).then(|| Beat {
            beats: position as f64 / beat_ms as f64,
            beat_ms,
            bar: if (2..=16).contains(&bar) { bar } else { 4 },
        }),
    )
}

/// What is mixed now is heard once the sound ahead of it has played.
fn heard(mut b: Beat) -> Beat {
    let lead_ms = ssx3_ps2::machine::audio_lead_frames() as f64 / 48.0;
    b.beats -= lead_ms / b.beat_ms as f64;
    b
}

fn update_intensity(c: &mut Cpu) {
    let (sys, back) = (c.g[A0][0] as u32, c.g[RA][0] as u32);
    INTENSITY.call(c);
    if c.pc != back {
        return;
    }
    RIDING.store(true, Ordering::Relaxed);
    let settings = settings();
    let mut stage = STAGE.lock().unwrap_or_else(|e| e.into_inner());
    if settings.is_none() && stage.is_none() {
        return;
    }
    let beat = match (&settings, beat::get()) {
        (None, _) => None,
        (_, Some(b)) => Some(b),
        _ => keep_call(c, |c| game_beat(c, sys)).ok().flatten(),
    };
    let now = Instant::now();
    let s = stage.get_or_insert_with(|| Stage {
        show: Show::new(c.cycles as u32 ^ 0x9e37_79b9),
        last: None,
    });
    let dt = s.last.map_or(0.0, |l| (now - l).as_secs_f32().min(0.1));
    s.last = Some(now);
    let at_once = AT_ONCE.swap(false, Ordering::Relaxed);
    let mut out = s.show.step(settings.as_ref(), beat.map(heard), dt, at_once);
    if out.grade.is_none() {
        *stage = None;
    }
    if let Some(g) = &mut out.grade
        && c.bus.read8(GAME_PATH) == 2
    {
        // One camera is known, and the screen shows several.
        g.sky = 0.0;
        g.zoom = 0.0;
    }
    grade::set(out.grade);
    MOTOR_WANTED.store(out.motor, Ordering::Relaxed);
}

/// Around the whole update: off the track, the picture is the game's.
fn audio_update(c: &mut Cpu) {
    let back = c.g[RA][0] as u32;
    RIDING.store(false, Ordering::Relaxed);
    UPDATE.call(c);
    if c.pc != back {
        return;
    }
    if !RIDING.load(Ordering::Relaxed) {
        let mut stage = STAGE.lock().unwrap_or_else(|e| e.into_inner());
        if stage.take().is_some() {
            grade::set(None);
            MOTOR_WANTED.store(0, Ordering::Relaxed);
        }
    }
    let wanted = MOTOR_WANTED.load(Ordering::Relaxed);
    if MOTOR_SENT.swap(wanted, Ordering::Relaxed) != wanted {
        let result = c.g[V0];
        send_motors(c, wanted);
        c.g[V0] = result;
    }
}

/// The stronger of the game's large motor and ours; the small one is the game's.
fn together(game: [u8; 4], ours: u8) -> [u8; 4] {
    [game[0], game[1].max(ours), game[2], game[3]]
}

/// The game only speaks when its own motors change: tell the pad library of
/// ours ourselves, by the same function, whatever drives the controller then.
fn send_motors(c: &mut Cpu, ours: u8) {
    let data = together(GAME_MOTORS.load(Ordering::Relaxed).to_le_bytes(), ours);
    SENDING.store(true, Ordering::Relaxed);
    let _ = keep_call(c, |c| {
        lend(c, 16, |c, at| {
            c.bus.write32(at, u32::from_le_bytes(data));
            c.bus.write32(at + 4, 0);
            gcall(c, SET_ACT_DIRECT, [0, 0, at])
        })
    });
    SENDING.store(false, Ordering::Relaxed);
}

fn set_act_direct(c: &mut Cpu) {
    let [port, slot, data] = [A0, A1, A2].map(|r| c.g[r][0] as u32);
    if port != 0 || slot != 0 || SENDING.load(Ordering::Relaxed) {
        return ACT_DIRECT.call(c);
    }
    let game: [u8; 4] = std::array::from_fn(|i| c.bus.read8(data.wrapping_add(i as u32)));
    GAME_MOTORS.store(u32::from_le_bytes(game), Ordering::Relaxed);
    let large = data.wrapping_add(1);
    c.bus
        .write8(large, together(game, MOTOR_SENT.load(Ordering::Relaxed))[1]);
    ACT_DIRECT.call(c);
    c.bus.write8(large, game[1]);
}

// ---------------------------------------------------------------- overlay

fn swatch(ui: &mut egui::Ui, p: &Palette) {
    let (area, _) = ui.allocate_exact_size(vec2(190.0, 14.0), Sense::hover());
    let n = p.ramp.len() + 1;
    let step = area.width() / n as f32;
    for (i, c) in p.ramp.iter().chain([&p.glow]).enumerate() {
        let corner = area.min + vec2(i as f32 * step, 0.0);
        let [_, r, g, b] = c.to_be_bytes();
        ui.painter().rect_filled(
            egui::Rect::from_min_size(corner, vec2(step, area.height())),
            0.0,
            Color32::from_rgb(r, g, b),
        );
    }
}

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    ui.spacing_mut().item_spacing.y = 3.0;
    let t = &mut c.trip_viz;
    ui.horizontal(|ui| {
        ui.checkbox(&mut t.enabled, "Trip Viz");
        swatch(ui, &PALETTES[t.palette as usize % PALETTES.len()]);
    });
    ui.add_enabled_ui(t.enabled, |ui| {
        let n = PALETTES.len() as u32;
        ui.horizontal(|ui| {
            if ui.button("Précédente").clicked() {
                t.palette = (t.palette + n - 1) % n;
            }
            if ui.button("Suivante").clicked() {
                t.palette = (t.palette + 1) % n;
            }
            let p = &PALETTES[(t.palette % n) as usize];
            ui.label(RichText::new(p.name).strong());
        });
        let share = |ui: &mut egui::Ui, v: &mut f32, text: &str| {
            ui.add(
                Slider::new(v, 0.0..=1.0)
                    .step_by(0.05)
                    .fixed_decimals(2)
                    .text(text),
            );
        };
        share(ui, &mut t.colour, "Force des couleurs");
        share(ui, &mut t.relief, "Relief de la neige");
        ui.checkbox(&mut t.follow_music, "Changer de palette avec la musique");
        ui.add_enabled_ui(t.follow_music, |ui| {
            ui.horizontal(|ui| {
                for (pool, name) in [
                    (Pool::All, "Toutes"),
                    (Pool::Calm, "Calmes"),
                    (Pool::Vivid, "Vives"),
                    (Pool::Inks, "Encres"),
                ] {
                    ui.radio_value(&mut t.pool, pool, name);
                }
            });
            ui.add(Slider::new(&mut t.bars, config::BARS_RANGE).text("Mesures par palette"));
        });
        ui.horizontal(|ui| {
            ui.label("Ciel");
            for (sky, name) in [
                (Sky::Auto, "Selon la palette"),
                (Sky::Aurora, "Aurore"),
                (Sky::Vortex, "Vortex"),
                (Sky::Off, "Aucun"),
            ] {
                ui.radio_value(&mut t.sky, sky, name);
            }
        });
        share(ui, &mut t.sky_light, "Lumière du ciel");
        share(ui, &mut t.pulse, "Pulsation de la lumière");
        share(ui, &mut t.zoom, "Pulsation du zoom");
        share(ui, &mut t.rumble, "Vibration en rythme");
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_game_base::difftest::{DATA, RA as BACK, fresh};

    fn on() -> TripViz {
        TripViz {
            enabled: true,
            rumble: 1.0,
            ..TripViz::default()
        }
    }

    /// Runs `seconds` of a song at `bpm`, `fps` frames a second.
    fn run(show: &mut Show, t: &TripViz, bpm: f64, fps: u32, seconds: u32) -> Vec<Out> {
        (0..fps * seconds)
            .map(|i| {
                let beat = Beat {
                    beats: i as f64 / fps as f64 * bpm / 60.0,
                    beat_ms: (60_000.0 / bpm) as f32,
                    bar: 4,
                };
                show.step(Some(t), Some(beat), 1.0 / fps as f32, false)
            })
            .collect()
    }

    /// Shadows stay dark and each step is lighter than the one before.
    #[test]
    fn every_palette_climbs_from_dark_to_light() {
        let light = |c: u32| {
            let [r, g, b] = rgb(c);
            0.299 * r + 0.587 * g + 0.114 * b
        };
        for p in PALETTES {
            assert!(matches!(p.ramp.len(), 4 | 5), "{}", p.name);
            assert_eq!(p.ramp.len() == 4, p.pool == Pool::Inks, "{}", p.name);
            assert!(light(p.ramp[0]) < 0.12, "{}", p.name);
            assert!(
                p.ramp.is_sorted_by(|a, b| light(*a) < light(*b)),
                "{}",
                p.name
            );
        }
        for pool in [Pool::Calm, Pool::Vivid, Pool::Inks] {
            assert!(PALETTES.iter().filter(|p| p.pool == pool).count() > 1);
        }
    }

    #[test]
    fn palettes_change_on_a_bar_after_the_bars_asked_for() {
        let t = TripViz { bars: 8, ..on() };
        // 120 a minute: 8 bars are 16 s.
        let mut s = Show::new(7);
        run(&mut s, &t, 120.0, 60, 15);
        assert_eq!(s.palette, t.palette as usize);
        let mut s = Show::new(7);
        run(&mut s, &t, 120.0, 60, 19);
        assert_ne!(s.palette, t.palette as usize);
        assert!((2.5..3.5).contains(&s.held), "on the bar: {}", s.held);
        // Not asked to follow: never.
        let t = TripViz {
            follow_music: false,
            ..t
        };
        let mut s = Show::new(7);
        run(&mut s, &t, 120.0, 60, 40);
        assert_eq!(s.palette, t.palette as usize);
    }

    #[test]
    fn without_a_tempo_palettes_change_by_the_clock_and_nothing_pulses() {
        let t = on();
        let mut s = Show::new(3);
        for _ in 0..31 * 60 {
            let out = s.step(Some(&t), None, 1.0 / 60.0, false);
            assert_eq!((out.motor, out.grade.unwrap().beat), (0, 0.0));
        }
        assert_ne!(s.palette, t.palette as usize);
    }

    /// At any tempo and frame rate: no more than three pulses a second, none
    /// of them a jump from one frame to the next.
    #[test]
    fn the_pulse_is_never_a_strobe() {
        let t = TripViz { pulse: 1.0, ..on() };
        for (bpm, fps) in [(90.0, 60), (174.0, 60), (174.0, 240), (300.0, 120)] {
            let out = run(&mut Show::new(1), &t, bpm, fps, 10);
            let light: Vec<f32> = out.iter().map(|o| o.grade.unwrap().beat).collect();
            let peaks = light
                .windows(3)
                .filter(|w| w[1] > w[0] && w[1] >= w[2])
                .count();
            assert!((10..=30).contains(&peaks), "{bpm} at {fps}: {peaks}");
            let jump = light.windows(2).map(|w| w[1] - w[0]).fold(0.0, f32::max);
            assert!(jump < 0.35, "{bpm} at {fps}: {jump}");
        }
    }

    #[test]
    fn beats_drive_the_motor_the_first_of_the_bar_harder() {
        let out = run(&mut Show::new(1), &on(), 120.0, 60, 10);
        let kicks: Vec<u8> = out
            .windows(2)
            .filter(|w| w[0].motor == 0 && w[1].motor > 0)
            .map(|w| w[1].motor)
            .collect();
        assert_eq!(kicks[2..7].iter().filter(|k| **k == 255).count(), 1);
        assert!(kicks.iter().all(|k| *k >= 50));
        let still = TripViz {
            rumble: 0.0,
            ..on()
        };
        let out = run(&mut Show::new(1), &still, 120.0, 60, 5);
        assert!(out.iter().all(|o| o.motor == 0));
    }

    #[test]
    fn it_fades_out_then_leaves_the_picture_alone() {
        let mut s = Show::new(1);
        let t = on();
        run(&mut s, &t, 120.0, 60, 3);
        assert_eq!(
            s.step(Some(&t), None, 0.0, false).grade.unwrap().drain,
            t.colour
        );
        let mut frames = 0;
        while s.step(None, None, 1.0 / 60.0, false).grade.is_some() {
            frames += 1;
            assert!(frames < 65);
        }
        assert!(frames > 50);
        assert_eq!(s.step(None, None, 0.1, false), Out::default());
        // The overlay, paused, shows its changes at once.
        let out = s.step(Some(&t), None, 0.016, true).grade.unwrap();
        assert_eq!(out.drain, t.colour);
        assert_eq!(out.ramp, Look::of(t.palette as usize, t.sky).ramp);
    }

    static HEARD: AtomicU32 = AtomicU32::new(0);

    fn stands_for_the_pad(c: &mut Cpu) {
        let data = c.g[A2][0] as u32;
        HEARD.store(c.bus.read32(data), Ordering::Relaxed);
        c.pc = c.g[RA][0] as u32;
    }

    /// The game's motors pass, ours only adds to the large one, and the
    /// game's data is put back.
    #[test]
    fn our_motor_adds_to_the_games() {
        ACT_DIRECT.set_for_host(stands_for_the_pad);
        let mut c = fresh();
        let mut game = |small: u8, large: u8, ours: u8| {
            MOTOR_SENT.store(ours, Ordering::Relaxed);
            c.bus.write8(DATA, small);
            c.bus.write8(DATA + 1, large);
            for (r, v) in [(A0, 0), (A1, 0), (A2, DATA), (RA, BACK)] {
                c.g[r][0] = v as u64;
            }
            c.pc = SET_ACT_DIRECT;
            set_act_direct(&mut c);
            assert_eq!((c.pc, c.bus.read8(DATA + 1)), (BACK, large));
            let [s, l, ..] = HEARD.load(Ordering::Relaxed).to_le_bytes();
            (s, l)
        };
        assert_eq!(game(1, 180, 0), (1, 180));
        assert_eq!(game(0, 60, 200), (0, 200));
        assert_eq!(game(1, 255, 200), (1, 255));
        MOTOR_SENT.store(0, Ordering::Relaxed);
    }
}
