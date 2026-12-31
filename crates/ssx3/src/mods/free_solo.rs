// SPDX-License-Identifier: MIT
//! Free Solo: free ride without the show, and the view from the head on L3.
//! Details: `docs/mods/free-solo.md`.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use ssx3_engine::ssx3_plugin::reg::{A0, GP, RA, V0};
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_animation::animmodel::{MODEL_SKEL, skel_matrix};
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_game_base::camera_target::target_rider;
use ssx3_game_base::race::camera::GameCamera;
use ssx3_game_base::race::game_module::GameModule;
use ssx3_game_base::race::read_rider;
use ssx3_game_base::wscript_state::the_wscript_man;

#[cfg(not(test))]
use super::config;
use super::config::{FreeSolo, ModsConfig};
use super::free_solo_marks as marks;
use super::free_solo_scenery::{self as scenery, Sight};
use super::{HookPoint, Module, Status, at};

const COMPUTE_VIEW: u32 = 0x0015_e668;
const HUD_RENDER: u32 = 0x001e_c3f8;
const HUD_SONG: u32 = 0x0022_04a0;
const DJ_SPEECH_ON: u32 = 0x0029_f0d8;
const ARCADE_SPEECH_ON: u32 = 0x0029_f160;
const ADD_HALOS: u32 = 0x002e_2ff8;

const POINTS: [HookPoint; 14] = {
    let [a, b, c, d, e, f] = scenery::POINTS;
    let [m, n] = marks::POINTS;
    [
        at(COMPUTE_VIEW, "GameCamera_ComputeView"),
        at(HUD_RENDER, "cOVStateHUD1P_Render"),
        at(HUD_SONG, "HUD_DrawFadingText"),
        at(DJ_SPEECH_ON, "SSXAudioSystem_IsDJSpeechOn"),
        at(ARCADE_SPEECH_ON, "SSXAudioSystem_IsArcadeSpeechOn"),
        at(ADD_HALOS, "LensFX_AddSources"),
        a,
        b,
        c,
        d,
        e,
        f,
        m,
        n,
    ]
};

pub const MODULE: Module = Module {
    title: "Free Solo",
    summary: "La montagne en balade libre, sans halos, voix ni HUD.",
    status: Status::Active,
    points: &POINTS,
    install,
    ui,
};

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(COMPUTE_VIEW, compute_view, &PREV_VIEW)?;
    h.chain(HUD_RENDER, hud_render, &PREV_HUD)?;
    h.chain(HUD_SONG, hud_song, &PREV_SONG)?;
    h.chain(DJ_SPEECH_ON, dj_speech_on, &PREV_DJ)?;
    h.chain(ARCADE_SPEECH_ON, arcade_speech_on, &PREV_ARCADE)?;
    h.chain(ADD_HALOS, add_halos, &PREV_HALOS)?;
    scenery::install(h)?;
    marks::install(h)
}

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    egui::ScrollArea::vertical().show(ui, |ui| page(ui, c));
}

fn page(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let f = &mut c.free_solo;
    ui.checkbox(&mut f.enabled, "Mode Free Solo (en balade libre)");
    ui.add_enabled_ui(f.enabled, |ui| {
        ui.checkbox(&mut f.minimal_hud, "HUD minimal");
        ui.add_space(4.0);
        ui.strong("Vue subjective : appuyer sur L3");
        ui.checkbox(&mut f.horizon_lock, "Verrouiller l'horizon");
        ui.add(egui::Slider::new(&mut f.smoothing, 0.0..=1.0).text("Lissage"));
        ui.add_space(4.0);
        scenery::ui(ui, &mut f.remove, &mut f.hide_names);
    });
    ui.label(egui::RichText::new("Metro City garde tout son décor.").weak());
}

// --- When it applies. ---

/// The race about to run or running: its track, its mode (4: free ride) and
/// its path (0: career, 1: single event, 2: several players).
const RACE_TRACK: u32 = 0x0053_5c08;
const RACE_MODE: u32 = 0x0053_5c10;
const RACE_PATH: u32 = 0x0053_5c11;
const FREE_RIDE: u8 = 4;
const SEVERAL_PLAYERS: u8 = 2;

/// The player's settings, `None` with the mods off.
#[cfg(not(test))]
fn chosen() -> Option<FreeSolo> {
    config::active(|c| c.free_solo.clone())
}

/// (The configuration is the process's, and tests run side by side.)
#[cfg(test)]
use tests::chosen;

/// The settings while Free Solo is on and a free ride is being played.
fn settings(c: &mut Cpu) -> Option<FreeSolo> {
    let on = chosen().filter(|f| f.enabled)?;
    (c.bus.read8(RACE_MODE) == FREE_RIDE && c.bus.read8(RACE_PATH) != SEVERAL_PLAYERS).then_some(on)
}

/// Whether Free Solo is being played, for the other modules (its music).
pub(super) fn playing(c: &mut Cpu) -> bool {
    settings(c).is_some()
}

/// The 17 tracks, 100 bytes each, with their code at `+0x34`.
const TRACKS: u32 = 0x0043_d950;
const METRO_CITY: [u8; 4] = *b"BRA2";
/// The track the rider is on, in the section manager: free ride goes from
/// one to the next.
const SECTION_TRACK: u32 = 0x1bc;
/// `*(gp - 0x848)`: the application; its `GameModule` is at `+0x84`.
const GP_APP: u32 = 0x848;
const APP_GAME: u32 = 0x84;

fn is_metro_city(c: &mut Cpu, track: u32) -> bool {
    track < 17 && c.bus.read32(TRACKS + 100 * track + 0x34).to_le_bytes() == METRO_CITY
}

/// Metro City keeps its scenery as it is.
pub(super) fn in_metro_city(c: &mut Cpu) -> bool {
    let track = c.bus.read32(RACE_TRACK);
    if is_metro_city(c, track) {
        return true;
    }
    let app = c.bus.read32((c.g[GP][0] as u32).wrapping_sub(GP_APP));
    if app == 0 {
        return false;
    }
    let game = c.bus.read32(app + APP_GAME);
    if game == 0 {
        return false;
    }
    let sections = c.read_object::<GameModule, _>(game, |g| g.section_man);
    if sections == 0 {
        return false;
    }
    let track = c.bus.read32(sections + SECTION_TRACK);
    is_metro_city(c, track)
}

/// Leave the function without running it.
pub(super) fn skip(c: &mut Cpu) {
    c.pc = c.g[RA][0] as u32;
}

// --- The show. ---

static PREV_DJ: Prev = Prev::new();
static PREV_ARCADE: Prev = Prev::new();
static PREV_HALOS: Prev = Prev::new();

/// The game asks these two before each line: no is an answer it handles.
fn dj_speech_on(c: &mut Cpu) {
    speech_on(c, &PREV_DJ);
}

fn arcade_speech_on(c: &mut Cpu) {
    speech_on(c, &PREV_ARCADE);
}

fn speech_on(c: &mut Cpu, prev: &Prev) {
    if playing(c) {
        c.g[V0][0] = 0;
        skip(c);
    } else {
        prev.call(c);
    }
}

/// The halos of the spots and neons, added to the list each frame. (The sun
/// is drawn from elsewhere and stays.)
fn add_halos(c: &mut Cpu) {
    if playing(c) && !in_metro_city(c) {
        skip(c);
    } else {
        PREV_HALOS.call(c);
    }
}

// --- The HUD. ---

static PREV_HUD: Prev = Prev::new();
static PREV_SONG: Prev = Prev::new();

/// The game's options word: its two top bits at 2 hide the race HUD.
const OPTIONS: u32 = 0x0053_5610;
const HUD_BITS: u32 = 0xc000_0000;
const HUD_HIDDEN: u32 = 0x8000_0000;
const CURRENT_MISSION: u32 = 0x0030_aeb8;

/// Run `f` with the argument register and return address put back after it.
fn keep_call<T>(c: &mut Cpu, f: impl FnOnce(&mut Cpu) -> Result<T, Unwound>) -> Result<T, Unwound> {
    let (a, ra, pc) = (c.g[A0], c.g[RA], c.pc);
    let v = f(c)?;
    (c.g[A0], c.g[RA], c.pc) = (a, ra, pc);
    Ok(v)
}

/// A challenge needs its counters: the HUD stays while one runs.
fn in_challenge(c: &mut Cpu) -> Result<bool, Unwound> {
    match the_wscript_man(c) {
        0 => Ok(false),
        man => keep_call(c, |c| gcall(c, CURRENT_MISSION, [man])).map(|m| m != 0),
    }
}

fn hud_render(c: &mut Cpu) {
    if !settings(c).is_some_and(|f| f.minimal_hud) {
        return PREV_HUD.call(c);
    }
    match in_challenge(c) {
        Err(_) => return, // The game left this call: nothing to go on with.
        Ok(true) => return PREV_HUD.call(c),
        Ok(false) => {}
    }
    // The player's own option is back before anything can save it.
    let own = c.bus.read32(OPTIONS);
    c.bus.write32(OPTIONS, own & !HUD_BITS | HUD_HIDDEN);
    HUD_IS_HIDDEN.store(true, Ordering::Relaxed);
    PREV_HUD.call(c);
    HUD_IS_HIDDEN.store(false, Ordering::Relaxed);
    let now = c.bus.read32(OPTIONS);
    c.bus.write32(OPTIONS, now & !HUD_BITS | own & HUD_BITS);
}

/// The minimal HUD is being drawn.
static HUD_IS_HIDDEN: AtomicBool = AtomicBool::new(false);

/// The song's title (the "EA Radio Big" box), which the game's option leaves.
fn hud_song(c: &mut Cpu) {
    if HUD_IS_HIDDEN.load(Ordering::Relaxed) {
        skip(c);
    } else {
        PREV_SONG.call(c);
    }
}

// --- L3. ---

/// libpad bits.
const L3: u16 = 1 << 1;
const R3: u16 = 1 << 2;

/// The view from the head is on.
static FIRST_PERSON: AtomicBool = AtomicBool::new(false);
/// Pad readings since the last camera of a Free Solo ride.
static SINCE_RIDE: AtomicU32 = AtomicU32::new(u32::MAX);
/// Past this many the game is elsewhere (a menu): L3 does nothing.
const RIDE_ENDED: u32 = 30;
static STICK: Mutex<StickClick> = Mutex::new(StickClick::new());

/// One press of L3 alone. It counts when released, so that L3+R3 (the
/// overlay) never changes the view.
struct StickClick {
    held: bool,
    chord: bool,
}

impl StickClick {
    const fn new() -> Self {
        StickClick {
            held: false,
            chord: false,
        }
    }

    fn clicked(&mut self, buttons: u16) -> bool {
        if buttons & L3 != 0 {
            self.chord |= buttons & R3 != 0;
            self.held = true;
            return false;
        }
        let clicked = self.held && !self.chord;
        *self = Self::new();
        clicked
    }
}

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Pad 1, once a frame. `overlay_open`: the press belongs to the overlay.
pub fn pad_state(buttons: u16, overlay_open: bool) {
    let mut stick = lock(&STICK);
    stick.chord |= overlay_open;
    let clicked = stick.clicked(buttons);
    let since = SINCE_RIDE.load(Ordering::Relaxed).saturating_add(1);
    SINCE_RIDE.store(since, Ordering::Relaxed);
    if clicked && since < RIDE_ENDED {
        FIRST_PERSON.fetch_xor(true, Ordering::Relaxed);
    }
}

// --- The view from the head. ---

type V3 = [f32; 3];

const UP: V3 = [0.0, 0.0, 1.0];
/// From the head bone to the eyes, in units (cm).
const EYES_FORWARD: f32 = 20.0;
const EYES_UP: f32 = 8.0;
/// Below this speed (units a second) the board gives the heading.
const SLOW: f32 = 100.0;
/// The most the view climbs or dives (the sine): it never flips.
const STEEPEST: f32 = 0.85;
/// The time constant (s) of the slider's end.
const LONGEST: f32 = 0.5;
/// A move longer than this in a frame is a reset, not a ride.
const TELEPORT: f32 = 2000.0;

const UPDATE_MATRICES: u32 = 0x0015_d928;
/// The chase controller: its rider target, the algorithm a script put on it
/// and its mode flags (bit 1: a script holds it).
const CHASE_TARGET: u32 = 0x20;
const CHASE_SCRIPT: u32 = 0x2c;
const CHASE_FLAGS: u32 = 0x30;
/// Script algorithms of ordinary riding.
const RIDING_SCRIPTS: [u32; 2] = [0x5d, 0x3c];

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `a + b * k`.
fn add(a: V3, b: V3, k: f32) -> V3 {
    std::array::from_fn(|i| a[i] + b[i] * k)
}

fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}

fn unit(a: V3) -> Option<V3> {
    let n = length(a);
    (n.is_finite() && n > 1e-4).then(|| a.map(|v| v / n))
}

/// From `from` towards `to` by `k`; `to` when they cancel out.
fn turn(from: V3, to: V3, k: f32) -> V3 {
    unit(add(from.map(|v| v * (1.0 - k)), to, k)).unwrap_or(to)
}

/// What the view is made of, in the world.
#[derive(Clone, Copy)]
struct Body {
    head: V3,
    position: V3,
    velocity: V3,
    forward: V3,
    up: V3,
}

/// The smoothed view of one camera.
#[derive(Clone, Copy)]
struct Head {
    camera: u32,
    position: V3,
    /// The head from the rider's position.
    offset: V3,
    forward: V3,
    up: V3,
}

/// The heading with a level horizon. `None`: straight up or down.
fn level(f: V3) -> Option<V3> {
    let flat = unit([f[0], f[1], 0.0])?;
    let z = f[2].clamp(-STEEPEST, STEEPEST);
    let h = (1.0 - z * z).sqrt();
    Some([flat[0] * h, flat[1] * h, z])
}

impl Head {
    /// Where the rider looks. Slow or stopped the board says it, in the
    /// sense of the last heading: riding switch does not turn the view.
    fn heading(last: Option<V3>, b: &Body, locked: bool) -> V3 {
        let board = unit(b.forward).unwrap_or([0.0, 1.0, 0.0]);
        if !locked {
            return board;
        }
        let heading = if length(b.velocity) > SLOW {
            unit(b.velocity).unwrap_or(board)
        } else if last.is_some_and(|l| dot(l, board) < 0.0) {
            board.map(|v| -v)
        } else {
            board
        };
        level(heading).or(last).unwrap_or([0.0, 1.0, 0.0])
    }

    fn next(last: Option<Head>, camera: u32, b: &Body, f: &FreeSolo, dt: f32) -> Head {
        let last = last
            .filter(|l| l.camera == camera && length(add(b.position, l.position, -1.0)) < TELEPORT);
        let forward = Self::heading(last.map(|l| l.forward), b, f.horizon_lock);
        let up = if f.horizon_lock {
            UP
        } else {
            unit(b.up).unwrap_or(UP)
        };
        let offset = add(b.head, b.position, -1.0);
        let now = Head {
            camera,
            position: b.position,
            offset,
            forward,
            up,
        };
        let Some(last) = last else { return now };
        let time = f.smoothing * LONGEST;
        let k = if time > 0.0 {
            1.0 - (-dt / time).exp()
        } else {
            1.0
        };
        Head {
            offset: add(last.offset, add(offset, last.offset, -1.0), k),
            forward: turn(last.forward, forward, k),
            up: turn(last.up, up, k),
            ..now
        }
    }

    /// Forward, left and up, square to each other.
    fn axes(&self) -> [V3; 3] {
        let left = unit(cross(self.up, self.forward))
            .or_else(|| unit(cross(UP, self.forward)))
            .unwrap_or([1.0, 0.0, 0.0]);
        [self.forward, left, cross(self.forward, left)]
    }

    fn eye(&self) -> V3 {
        let [forward, _, up] = self.axes();
        let head = add(self.position, self.offset, 1.0);
        add(add(head, forward, EYES_FORWARD), up, EYES_UP)
    }

    fn orientation(&self) -> [f32; 4] {
        orientation(self.axes())
    }
}

/// The game's camera quaternion: it takes the world to the camera's own
/// axes (x forward, y left, z up).
fn orientation([f, l, u]: [V3; 3]) -> [f32; 4] {
    let trace = f[0] + l[1] + u[2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [
            (l[2] - u[1]) / s,
            (u[0] - f[2]) / s,
            (f[1] - l[0]) / s,
            s / 4.0,
        ]
    } else if f[0] > l[1] && f[0] > u[2] {
        let s = (1.0 + f[0] - l[1] - u[2]).sqrt() * 2.0;
        [
            s / 4.0,
            (l[0] + f[1]) / s,
            (u[0] + f[2]) / s,
            (l[2] - u[1]) / s,
        ]
    } else if l[1] > u[2] {
        let s = (1.0 + l[1] - f[0] - u[2]).sqrt() * 2.0;
        [
            (l[0] + f[1]) / s,
            s / 4.0,
            (u[1] + l[2]) / s,
            (u[0] - f[2]) / s,
        ]
    } else {
        let s = (1.0 + u[2] - f[0] - l[1]).sqrt() * 2.0;
        [
            (u[0] + f[2]) / s,
            (u[1] + l[2]) / s,
            s / 4.0,
            (f[1] - l[0]) / s,
        ]
    };
    [-q[0], -q[1], -q[2], q[3]]
}

static PREV_VIEW: Prev = Prev::new();
static HEAD: Mutex<Option<Head>> = Mutex::new(None);

/// The rider of a camera that follows one; `None` for the others (menus,
/// scripts, finish).
fn followed_rider(c: &mut Cpu, camera: u32) -> Option<u32> {
    let (current, chase) =
        c.read_object::<GameCamera, _>(camera, |g| (g.controller, g.chase_controller));
    if chase == 0 || current != chase {
        return None;
    }
    let scripted = c.bus.read32(chase + CHASE_FLAGS) & 2 != 0
        && !RIDING_SCRIPTS.contains(&c.bus.read32(chase + CHASE_SCRIPT));
    let target = c.bus.read32(chase + CHASE_TARGET);
    if scripted || target == 0 {
        return None;
    }
    Some(target_rider(c, target)).filter(|r| *r != 0)
}

fn body(c: &mut Cpu, rider: u32) -> Option<Body> {
    let xyz = |v: [f32; 4]| [v[0], v[1], v[2]];
    let (matrix, velocity, model, bone) = read_rider(c, rider, |r| {
        (r.matrix, r.velocity, r.anim_model, r.bone_head)
    });
    let bone = u32::try_from(bone).ok()?;
    if model == 0 {
        return None;
    }
    let head = skel_matrix(c, model, MODEL_SKEL, bone)?;
    let b = Body {
        head: [head[12], head[13], head[14]].map(f32::from_bits),
        position: xyz(matrix[3]),
        velocity: xyz(velocity),
        forward: xyz(matrix[1]),
        up: xyz(matrix[2]),
    };
    [b.head, b.position, b.velocity, b.forward, b.up]
        .iter()
        .flatten()
        .all(|v| v.is_finite())
        .then_some(b)
}

fn compute_view(c: &mut Cpu) {
    let camera = c.g[A0][0] as u32;
    let ra = c.g[RA][0] as u32;
    PREV_VIEW.call(c);
    if c.pc != ra {
        return;
    }
    let Some(f) = settings(c) else {
        // The next ride starts with the game's camera.
        FIRST_PERSON.store(false, Ordering::Relaxed);
        *lock(&HEAD) = None;
        scenery::frame(None);
        return;
    };
    let Ok(challenge) = in_challenge(c) else {
        return; // The game left this call.
    };
    let rider = followed_rider(c, camera);
    first_person(c, camera, rider, &f);
    let (eye, direction) = c.read_object::<GameCamera, _>(camera, |g| (g.eye, g.direction));
    let xyz = |v: [u32; 4]| [v[0], v[1], v[2]].map(f32::from_bits);
    let sight = Sight {
        eye: xyz(eye),
        forward: xyz(direction),
    };
    scenery::frame(Some((&f.remove, &f.hide_names, challenge, sight)));
}

/// The view from the head, when it is on and the camera follows a rider.
fn first_person(c: &mut Cpu, camera: u32, rider: Option<u32>, f: &FreeSolo) {
    let Some(rider) = rider else {
        return;
    };
    SINCE_RIDE.store(0, Ordering::Relaxed);
    let body = if FIRST_PERSON.load(Ordering::Relaxed) {
        body(c, rider)
    } else {
        None
    };
    let Some(body) = body else {
        *lock(&HEAD) = None;
        return;
    };
    let dt = ssx3_game_base::tick::dt(c);
    let head = {
        let mut last = lock(&HEAD);
        let next = Head::next(*last, camera, &body, f, dt);
        *last.insert(next)
    };
    look(c, camera, &head);
}

/// Put the camera at the eyes; the game's own function makes its matrix.
fn look(c: &mut Cpu, camera: u32, head: &Head) {
    let words = |v: V3, w: f32| [v[0], v[1], v[2], w].map(f32::to_bits);
    let g = c.object::<GameCamera>(camera);
    g.eye = words(head.eye(), 1.0);
    g.orientation = head.orientation().map(f32::to_bits);
    g.direction = words(head.axes()[0], 0.0);
    // (It calls nothing: it always comes back.)
    let _ = keep_call(c, |c| gcall(c, UPDATE_MATRICES, [camera]));
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use ssx3_game_base::difftest::{DATA, GAME_GP, RA as BACK, fresh, put_vec};

    const CAMERA: u32 = DATA + 0x1000;
    const AXES: u32 = 0x004c_53a0;

    thread_local! {
        static CHOSEN: RefCell<FreeSolo> = RefCell::new(FreeSolo::default());
    }

    pub fn chosen() -> Option<FreeSolo> {
        Some(CHOSEN.with_borrow(|f| f.clone()))
    }

    fn machine(enabled: bool, mode: u8, track: u32) -> Box<Cpu> {
        CHOSEN.with_borrow_mut(|f| f.enabled = enabled);
        let mut c = fresh();
        c.g[GP][0] = GAME_GP as u64;
        c.bus.write32(GAME_GP - GP_APP, 0);
        c.bus.write32(GAME_GP + 0xce8, 0);
        c.bus.write8(RACE_MODE, mode);
        c.bus.write8(RACE_PATH, 0);
        c.bus.write32(RACE_TRACK, track);
        c.bus
            .write32(TRACKS + 100 * 5 + 0x34, u32::from_le_bytes(METRO_CITY));
        c.bus
            .write32(TRACKS + 100 * 6 + 0x34, u32::from_le_bytes(*b"CRA3"));
        c
    }

    fn enter(c: &mut Cpu, f: fn(&mut Cpu)) -> u32 {
        c.g[RA][0] = BACK as u64;
        f(c);
        assert_eq!(c.pc, BACK, "returns to the caller");
        c.g[V0][0] as u32
    }

    /// Stands for a wrapped function: returns 1.
    fn ran(c: &mut Cpu) {
        c.g[V0][0] = 1;
        c.pc = c.g[RA][0] as u32;
    }

    /// Stands for the HUD: returns whether its option hides it.
    fn hidden(c: &mut Cpu) {
        let back = c.g[RA][0];
        c.g[V0][0] = 0;
        hud_song(c);
        let song = c.g[V0][0] == 1;
        c.g[RA][0] = back;
        assert_eq!(song, c.bus.read32(OPTIONS) & HUD_BITS != HUD_HIDDEN);
        c.g[V0][0] = (c.bus.read32(OPTIONS) & HUD_BITS == HUD_HIDDEN) as u64;
        c.pc = c.g[RA][0] as u32;
    }

    #[test]
    fn the_show_stops_in_free_ride_only_and_metro_city_keeps_its_halos() {
        for p in [&PREV_DJ, &PREV_ARCADE, &PREV_HALOS] {
            p.set_for_host(ran);
        }
        // (enabled, mode, track) -> voices run, halos run.
        for ((enabled, mode, track), want) in [
            ((true, FREE_RIDE, 6), (0, 0)),
            ((true, FREE_RIDE, 5), (0, 1)),
            ((true, 0, 6), (1, 1)),
            ((false, FREE_RIDE, 6), (1, 1)),
        ] {
            let mut c = machine(enabled, mode, track);
            assert_eq!(enter(&mut c, dj_speech_on), want.0);
            assert_eq!(enter(&mut c, arcade_speech_on), want.0);
            c.g[V0][0] = 0;
            assert_eq!(enter(&mut c, add_halos), want.1);
        }
    }

    #[test]
    fn a_free_ride_counts_alone_in_a_career_or_not() {
        for (path, want) in [(0, true), (1, true), (2, false)] {
            let mut c = machine(true, FREE_RIDE, 6);
            c.bus.write8(RACE_PATH, path);
            assert_eq!(playing(&mut c), want);
        }
    }

    #[test]
    fn the_hud_hides_and_the_players_option_is_put_back() {
        PREV_HUD.set_for_host(hidden);
        PREV_SONG.set_for_host(ran);
        for (mode, want) in [(FREE_RIDE, 1), (0, 0)] {
            let mut c = machine(true, mode, 6);
            c.bus.write32(OPTIONS, 0x4000_1234);
            assert_eq!(enter(&mut c, hud_render), want);
            assert_eq!(c.bus.read32(OPTIONS), 0x4000_1234);
        }
    }

    #[test]
    fn only_l3_alone_changes_the_view_when_released() {
        let clicks = |presses: &[u16]| {
            let mut s = StickClick::new();
            presses.iter().filter(|b| s.clicked(**b)).count()
        };
        assert_eq!(clicks(&[0, L3, L3, 0, 0]), 1);
        assert_eq!(clicks(&[L3, L3]), 0, "still held");
        assert_eq!(clicks(&[L3, L3 | R3, L3, 0]), 0, "the overlay's chord");
        assert_eq!(clicks(&[R3, L3 | R3, 0]), 0);
        assert_eq!(clicks(&[L3, 0, L3, 0]), 2);
    }

    #[test]
    fn l3_does_nothing_outside_a_ride() {
        let click = |since: u32| {
            FIRST_PERSON.store(false, Ordering::Relaxed);
            SINCE_RIDE.store(since, Ordering::Relaxed);
            pad_state(L3, false);
            pad_state(0, false);
            FIRST_PERSON.swap(false, Ordering::Relaxed)
        };
        assert!(click(0));
        assert!(!click(RIDE_ENDED));
        assert!(!click(u32::MAX), "before any ride");
    }

    fn riding(velocity: V3) -> Body {
        Body {
            head: [10.0, 20.0, 180.0],
            position: [10.0, 20.0, 30.0],
            velocity,
            forward: [0.0, 1.0, 0.0],
            up: [0.6, 0.0, 0.8],
        }
    }

    fn near(a: V3, b: V3) -> bool {
        length(add(a, b, -1.0)) < 1e-3
    }

    #[test]
    fn the_horizon_stays_level_and_switch_does_not_turn_the_view() {
        let f = FreeSolo {
            smoothing: 0.0,
            ..FreeSolo::default()
        };
        let next = |last, b: &Body| Head::next(last, 1, b, &f, 1.0 / 60.0);
        let fast = next(None, &riding([0.0, -3000.0, -1000.0]));
        let [forward, left, up] = fast.axes();
        assert!(forward[1] < 0.0 && forward[2] < 0.0);
        assert!(left[2].abs() < 1e-6 && up[2] > 0.0, "no roll");
        // Stopped with the board the other way: the same side.
        let stopped = next(Some(fast), &riding([0.0; 3]));
        assert!(near(stopped.forward, [0.0, -1.0, 0.0]));
        // A sheer drop keeps the heading.
        let drop = next(Some(stopped), &riding([0.0, 0.0, -5000.0]));
        assert!(near(drop.forward, stopped.forward));
        // Unlocked: the body's roll.
        let free = FreeSolo {
            horizon_lock: false,
            ..f.clone()
        };
        let free = Head::next(None, 1, &riding([0.0; 3]), &free, 1.0 / 60.0);
        assert!(near(free.axes()[2], [0.6, 0.0, 0.8]));
    }

    #[test]
    fn smoothing_does_not_depend_on_the_frame_rate_and_stops_at_a_reset() {
        let f = FreeSolo::default();
        let ahead = riding([0.0, 3000.0, 0.0]);
        let aside = riding([3000.0, 0.0, 0.0]);
        let after = |hz: u32| {
            let mut h = Head::next(None, 1, &ahead, &f, 0.0);
            for _ in 0..hz / 10 {
                h = Head::next(Some(h), 1, &aside, &f, 1.0 / hz as f32);
            }
            h
        };
        let (slow, quick) = (after(60), after(240));
        assert!(slow.forward[1] > 0.1, "still turning");
        assert!(length(add(slow.forward, quick.forward, -1.0)) < 0.05);
        let mut far = aside;
        far.position[0] += 1e5;
        far.head[0] += 1e5;
        assert!(near(
            Head::next(Some(slow), 1, &far, &f, 1.0 / 60.0).forward,
            [1.0, 0.0, 0.0]
        ));
    }

    /// Against the game's own matrix: what is ahead lands on +z, what is on
    /// the left on -x, what is above on +y, for headings all around.
    #[test]
    fn the_games_matrix_looks_where_the_head_does() {
        for (forward, up) in [
            ([0.0, 1.0, 0.0], UP),
            ([0.0, -1.0, 0.0], UP),
            ([1.0, 0.0, 0.0], UP),
            ([-1.0, 0.0, 0.0], UP),
            ([0.6, -0.64, -0.48], UP),
            ([0.0, 1.0, 0.0], [0.6, 0.0, -0.8]),
            ([-0.6, 0.8, 0.0], [0.0, 0.0, -1.0]),
        ] {
            let mut c = fresh();
            c.g[GP][0] = GAME_GP as u64;
            for (i, row) in [[0, 0, 1, 0], [-1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 0, 1]]
                .iter()
                .enumerate()
            {
                let row = row.map(|v| (v as f32).to_bits());
                put_vec(&mut c, AXES + 16 * i as u32, row);
            }
            let head = Head {
                camera: CAMERA,
                position: [100.0, 200.0, 300.0],
                offset: [0.0, 0.0, 150.0],
                forward,
                up,
            };
            look(&mut c, CAMERA, &head);
            let m = c
                .read_object::<GameCamera, _>(CAMERA, |g| g.view_matrix)
                .map(f32::from_bits);
            let seen = |p: V3| -> V3 {
                std::array::from_fn(|i| p[0] * m[i] + p[1] * m[4 + i] + p[2] * m[8 + i] + m[12 + i])
            };
            let (eye, [f, l, u]) = (head.eye(), head.axes());
            assert!(near(seen(eye), [0.0; 3]), "{forward:?}");
            assert!(near(seen(add(eye, f, 1.0)), [0.0, 0.0, 1.0]), "{forward:?}");
            assert!(near(seen(add(eye, l, 1.0)), [-1.0, 0.0, 0.0]));
            assert!(near(seen(add(eye, u, 1.0)), [0.0, 1.0, 0.0]));
        }
    }
}
