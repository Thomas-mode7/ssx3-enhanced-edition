// SPDX-License-Identifier: MIT
//! Free Solo: free ride without the show, and the view from the head on L3.
//! Details: `docs/mods/free-solo.md`.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use ssx3_engine::ssx3_plugin::reg::{A0, GP, RA, V0};
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_animation::animmodel::{MODEL_SKEL, skel_matrix};
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_game_base::camera_target::target_rider;
use ssx3_game_base::race::camera::GameCamera;
use ssx3_game_base::race::game_module::GameModule;
use ssx3_game_base::race::read_rider;
use ssx3_game_base::race::rider_handler::{RIDER_HANDLER_STATE, read_rider_handler_state};
use ssx3_game_base::wscript_state::the_wscript_man;

#[cfg(not(test))]
use super::config;
use super::config::{FreeSolo, Lens, ModsConfig};
use super::free_solo_marks as marks;
use super::free_solo_rider::{self as own_rider, Player};
use super::free_solo_scenery::{self as scenery, Sight};
use super::free_solo_start as start;
use super::free_solo_view::{Body, Motion, NEAR, Shot, V3, View};
use super::{HookPoint, Module, Status, at, graphics_env};

const COMPUTE_VIEW: u32 = 0x0015_e668;
const HUD_RENDER: u32 = 0x001e_c3f8;
const HUD_SONG: u32 = 0x0022_04a0;
const DJ_SPEECH_ON: u32 = 0x0029_f0d8;
const ARCADE_SPEECH_ON: u32 = 0x0029_f160;
const ADD_HALOS: u32 = 0x002e_2ff8;
const SET_PERSPECTIVE: u32 = 0x0037_6c58;

const POINTS: [HookPoint; 27] = {
    let [a, b, c, d, e, f, g, h, i] = scenery::POINTS;
    let [q, r, y] = own_rider::POINTS;
    let [m, n] = marks::POINTS;
    let [s, t, u, v, w, x] = start::POINTS;
    [
        at(COMPUTE_VIEW, "GameCamera_ComputeView"),
        at(HUD_RENDER, "cOVStateHUD1P_Render"),
        at(HUD_SONG, "HUD_DrawFadingText"),
        at(DJ_SPEECH_ON, "SSXAudioSystem_IsDJSpeechOn"),
        at(ARCADE_SPEECH_ON, "SSXAudioSystem_IsArcadeSpeechOn"),
        at(ADD_HALOS, "LensFX_AddSources"),
        at(SET_PERSPECTIVE, "PS2GraphicsMan_SetPerspective"),
        a,
        b,
        c,
        d,
        e,
        f,
        g,
        h,
        i,
        m,
        n,
        q,
        r,
        s,
        t,
        u,
        v,
        w,
        x,
        y,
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
    h.chain(SET_PERSPECTIVE, set_perspective, &PREV_PERSPECTIVE)?;
    scenery::install(h)?;
    own_rider::install(h)?;
    start::install(h)?;
    marks::install(h)
}

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    egui::ScrollArea::vertical().show(ui, |ui| page(ui, c));
}

fn page(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let f = &mut c.free_solo;
    ui.checkbox(&mut f.enabled, "Mode Free Solo (en balade libre)");
    ui.add_enabled_ui(f.enabled, |ui| {
        start::ui(ui, &mut f.ask_start);
        ui.add_space(4.0);
        ui.checkbox(&mut f.minimal_hud, "HUD minimal");
        ui.horizontal(|ui| {
            ui.label("Rotations et saltos :");
            ui.radio_value(&mut f.slow_spins, false, "Legacy");
            ui.radio_value(&mut f.slow_spins, true, "New");
        });
        ui.add_enabled(
            f.slow_spins,
            egui::Slider::new(&mut f.spin_speed, 0.25..=1.0).text("Vitesse de rotation"),
        );
        ui.label(
            egui::RichText::new("Plus vite si le saut est trop court ; normales dans un défi.")
                .weak(),
        );
        ui.horizontal(|ui| {
            ui.label("Jauge de turbo :");
            ui.radio_value(&mut f.boost_refill, false, "Legacy (figures)");
            ui.radio_value(&mut f.boost_refill, true, "New (toute seule)");
        });
        ui.add_enabled(
            f.boost_refill,
            egui::Slider::new(&mut f.boost_fill, 5.0..=60.0).text("Secondes pour la remplir"),
        );
        ui.add_space(4.0);
        ui.strong("Couleurs plus neutres");
        for (value, text) in [
            (&mut f.calm_snow, "Neige et glace"),
            (&mut f.calm_lights, "Néons, spots, panneaux et barrières"),
        ] {
            ui.add(egui::Slider::new(value, 0.0..=1.0).text(text));
        }
        ui.add_space(4.0);
        ui.strong("Vue subjective : appuyer sur L3");
        view_ui(ui, f);
        ui.add_space(4.0);
        scenery::ui(ui, &mut f.remove, &mut f.hide_names);
    });
    ui.label(egui::RichText::new("Metro City garde tout son décor.").weak());
}

/// The view's settings. Every change to the controls is Legacy or New.
fn view_ui(ui: &mut egui::Ui, f: &mut FreeSolo) {
    ui.horizontal(|ui| {
        ui.label("Objectif :");
        for (lens, name) in Lens::ALL {
            ui.radio_value(&mut f.lens, lens, name);
        }
    });
    ui.horizontal(|ui| {
        ui.label("Changer d'objectif en gardant L3 appuyé :");
        ui.radio_value(&mut f.lens_on_hold, false, "Legacy");
        ui.radio_value(&mut f.lens_on_hold, true, "New");
    });
    ui.add_enabled(
        f.lens != Lens::Natural,
        egui::Slider::new(&mut f.lens_strength, 0.0..=1.0).text("Force de l'objectif"),
    );
    ui.horizontal(|ui| {
        ui.label("Regard au stick droit (gauche / droite) :");
        ui.radio_value(&mut f.free_look, false, "Legacy");
        ui.radio_value(&mut f.free_look, true, "New");
    });
    ui.horizontal(|ui| {
        ui.label("Tête au stick gauche (haut / bas) :");
        ui.radio_value(&mut f.left_stick_nod, false, "Legacy");
        ui.radio_value(&mut f.left_stick_nod, true, "New");
    });
    ui.label(
        egui::RichText::new(
            "Le stick gauche garde son rôle, et le droit ses presses (haut / bas).",
        )
        .weak(),
    );
    ui.checkbox(&mut f.nod_inverted, "Inverser haut et bas de la tête");
    ui.checkbox(&mut f.hide_head, "Ne pas dessiner sa propre tête");
    let mut slider = |value: &mut f32, range, text| {
        ui.add(egui::Slider::new(value, range).text(text));
    };
    slider(&mut f.neck_limit, 30.0..=90.0, "Limite du cou (degrés)");
    slider(&mut f.smoothing, 0.0..=1.0, "Lissage");
    slider(
        &mut f.nod_range,
        10.0..=50.0,
        "Inclinaison de la tête (degrés)",
    );
    slider(&mut f.steady_spins, 0.0..=1.0, "Horizon stable en rotation");
    slider(&mut f.knees, 0.0..=1.0, "Genoux qui amortissent");
    slider(&mut f.lean, 0.0..=2.0, "Inertie dans les virages");
    slider(&mut f.landings, 0.0..=2.0, "Sauts, réceptions et chutes");
    slider(&mut f.breathing, 0.0..=2.0, "Respiration");
    slider(&mut f.vibration, 0.0..=2.0, "Vibrations de la neige");
    slider(&mut f.speed_fov, 0.0..=2.0, "Champ élargi par la vitesse");
    ui.checkbox(&mut f.horizon_lock, "Verrouiller l'horizon");
    if ui.button("Réglages de départ de la vue").clicked() {
        f.reset_view();
    }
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

/// The `GameModule`, 0 without one.
fn game_module(c: &mut Cpu) -> u32 {
    match c.bus.read32((c.g[GP][0] as u32).wrapping_sub(GP_APP)) {
        0 => 0,
        app => c.bus.read32(app + APP_GAME),
    }
}

/// Metro City keeps its scenery as it is.
pub(super) fn in_metro_city(c: &mut Cpu) -> bool {
    let track = c.bus.read32(RACE_TRACK);
    if is_metro_city(c, track) {
        return true;
    }
    let game = game_module(c);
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

/// Presses of L3 alone. A short one counts when released, so that L3+R3 (the
/// overlay) never changes the view; a long one while still held.
struct StickClick {
    held: f32,
    /// Nothing more to expect of this press.
    spent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    None,
    Short,
    Long,
}

/// How long is long (s).
const HOLD: f32 = 0.45;

impl StickClick {
    const fn new() -> Self {
        StickClick {
            held: 0.0,
            spent: false,
        }
    }

    /// `dt` seconds later; `long`: whether a long press means something now.
    fn press(&mut self, buttons: u16, dt: f32, long: bool) -> Press {
        if buttons & L3 != 0 {
            self.spent |= buttons & R3 != 0;
            self.held += dt.max(1e-6);
            if long && !self.spent && self.held >= HOLD {
                self.spent = true;
                return Press::Long;
            }
            return Press::None;
        }
        let short = self.held > 0.0 && !self.spent;
        *self = Self::new();
        if short { Press::Short } else { Press::None }
    }
}

/// The next lens, kept for the next rides.
#[cfg(not(test))]
fn next_lens() {
    let mut c = config::get();
    c.free_solo.lens = c.free_solo.lens.next();
    config::set(c);
    config::save();
}

#[cfg(test)]
use tests::next_lens;

pub(super) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the sticks ask of the head: right and up, -1 to 1.
static LOOK: Mutex<[f32; 2]> = Mutex::new([0.0; 2]);
const CENTRE: u8 = 0x80;
const DEAD_ZONE: f32 = 0.15;

/// A stick's two bytes (right and down are 0xff), gentle near the centre.
fn stick_push(x: u8, y: u8) -> [f32; 2] {
    let axis = |v: u8| (v as f32 - 127.5) / 127.5;
    let (x, y) = (axis(x), -axis(y));
    let n = x.hypot(y);
    if n <= DEAD_ZONE {
        return [0.0; 2];
    }
    let pushed = ((n - DEAD_ZONE) / (1.0 - DEAD_ZONE)).min(1.0);
    [x, y].map(|v| v / n * pushed.powf(1.5))
}

/// Pad 1, once a frame (`sticks`: right x and y, left x and y).
/// `overlay_open`: the press belongs to the overlay.
pub fn pad_state(buttons: u16, sticks: &mut [u8; 4], overlay_open: bool) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let now = Instant::now();
    let dt = (lock(&LAST).replace(now)).map_or(0.0, |t| (now - t).as_secs_f32());
    pad_step(buttons, sticks, overlay_open, dt.min(0.1));
}

fn pad_step(buttons: u16, sticks: &mut [u8; 4], overlay_open: bool, dt: f32) {
    let since = SINCE_RIDE.load(Ordering::Relaxed).saturating_add(1);
    SINCE_RIDE.store(since, Ordering::Relaxed);
    let seen = since < RIDE_ENDED && FIRST_PERSON.load(Ordering::Relaxed);
    let long = seen && buttons & L3 != 0 && chosen().is_some_and(|f| f.lens_on_hold);
    let press = {
        let mut stick = lock(&STICK);
        stick.spent |= overlay_open;
        stick.press(buttons, dt, long)
    };
    match press {
        Press::Short if since < RIDE_ENDED => {
            FIRST_PERSON.fetch_xor(true, Ordering::Relaxed);
        }
        Press::Long => next_lens(),
        _ => {}
    }
    let on = since < RIDE_ENDED && FIRST_PERSON.load(Ordering::Relaxed);
    let chosen = if on { chosen() } else { None };
    *lock(&LOOK) = chosen.map_or([0.0; 2], |f| head_sticks(sticks, &f));
}

/// The right stick's sides are the head's alone; its up and down stay the
/// nose and tail presses. The left stick's up and down do both: what the game
/// makes of them, and the head's tilt.
fn head_sticks(sticks: &mut [u8; 4], f: &FreeSolo) -> [f32; 2] {
    let mut look = [0.0; 2];
    if f.free_look {
        look[0] = stick_push(std::mem::replace(&mut sticks[0], CENTRE), CENTRE)[0];
    }
    if f.left_stick_nod {
        let up = stick_push(CENTRE, sticks[3])[1];
        look[1] = if f.nod_inverted { -up } else { up };
    }
    look
}

// --- The view from the head. ---

const UPDATE_MATRICES: u32 = 0x0015_d928;
/// The chase controller: its rider target, the algorithm a script put on it
/// and its mode flags (bit 1: a script holds it).
const CHASE_TARGET: u32 = 0x20;
const CHASE_SCRIPT: u32 = 0x2c;
const CHASE_FLAGS: u32 = 0x30;
/// Script algorithms of ordinary riding.
const RIDING_SCRIPTS: [u32; 2] = [0x5d, 0x3c];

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
static HEAD: Mutex<Option<View>> = Mutex::new(None);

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
    let read = read_rider(c, rider, |r| {
        (
            r.matrix,
            // (The one the skeleton hangs from: with the spin, flip and lean.)
            r.rider_root,
            r.velocity,
            r.ground_normal,
            r.last_land_speed,
            r.anim_model,
            r.bone_head,
            r.rider_handler,
        )
    });
    let (matrix, root, velocity, ground, landing, model, bone, handler) = read;
    let bone = u32::try_from(bone).ok()?;
    if model == 0 || handler == 0 {
        return None;
    }
    let head = skel_matrix(c, model, MODEL_SKEL, bone)?;
    let state = read_rider_handler_state(c, handler + RIDER_HANDLER_STATE, |s| s.motion_state);
    Some(Body {
        head: [head[12], head[13], head[14]].map(f32::from_bits),
        position: xyz(matrix[3]),
        velocity: xyz(velocity),
        forward: xyz(matrix[1]),
        up: xyz(matrix[2]),
        pose: [xyz(root[1]), xyz(root[2])],
        ground: xyz(ground),
        motion: match state {
            0 => Motion::Snow,
            1 => Motion::Air,
            2 => Motion::Fall,
            4 => Motion::Rail,
            _ => Motion::Other,
        },
        landing,
    })
    .filter(Body::finite)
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
        no_lens();
        scenery::frame(None);
        own_rider::frame(None);
        start::no_ride();
        ssx3_render::direct::set_neutral(0.0, 0.0);
        return;
    };
    let Ok(challenge) = in_challenge(c) else {
        return; // The game left this call.
    };
    let rider = followed_rider(c, camera);
    let seen = first_person(c, camera, rider, &f);
    if !seen {
        no_lens();
    }
    let headless = seen && f.hide_head;
    if let Some(rider) = rider {
        if f.boost_refill && !challenge {
            let dt = ssx3_game_base::tick::dt(c);
            own_rider::refill_boost(c, rider, f.boost_fill, dt);
        }
        // A challenge is played by the game's rules.
        let spins = if f.slow_spins && !challenge {
            f.spin_speed
        } else {
            1.0
        };
        own_rider::frame(Some(Player {
            rider,
            spins,
            headless,
        }));
    } else {
        own_rider::frame(None);
    }
    if in_metro_city(c) {
        ssx3_render::direct::set_neutral(0.0, 0.0);
    } else {
        ssx3_render::direct::set_neutral(f.calm_snow, f.calm_lights);
    }
    let (eye, direction) = c.read_object::<GameCamera, _>(camera, |g| (g.eye, g.direction));
    let xyz = |v: [u32; 4]| [v[0], v[1], v[2]].map(f32::from_bits);
    let sight = Sight {
        eye: xyz(eye),
        forward: xyz(direction),
    };
    scenery::frame(Some((&f.remove, &f.hide_names, challenge, sight)));
    let game = game_module(c);
    if rider.is_some() && !challenge && game != 0 {
        let _ = keep_call(c, |c| start::frame(c, game, f.ask_start));
    }
}

/// The view from the head, when it is on and the camera follows a rider;
/// whether the camera is there now.
fn first_person(c: &mut Cpu, camera: u32, rider: Option<u32>, f: &FreeSolo) -> bool {
    let Some(rider) = rider else {
        return false;
    };
    SINCE_RIDE.store(0, Ordering::Relaxed);
    let body = if FIRST_PERSON.load(Ordering::Relaxed) {
        body(c, rider)
    } else {
        None
    };
    let Some(body) = body else {
        *lock(&HEAD) = None;
        return false;
    };
    let dt = ssx3_game_base::tick::dt(c);
    let look_to = *lock(&LOOK);
    let shot = {
        let mut last = lock(&HEAD);
        let next = View::next(*last, camera, &body, f, look_to, dt);
        last.insert(next).shot(f)
    };
    look(c, camera, &shot);
    true
}

// --- The lens. ---

/// No lens sees further to the sides than this (the tangent of the game's
/// half angle; a wide window adds its share).
const WIDEST: f32 = 1.5;

/// The game's field of view (half of it, in radians) through a lens that sees
/// `reach` times further to the sides.
fn lens_fov(fov: f32, reach: f32) -> f32 {
    let side = fov.tan();
    (side * reach).min(WIDEST.max(side)).atan()
}

/// The picture to curve: the one drawn with this field of view.
struct Curved {
    fov: u32,
    curve: f32,
    /// Other pictures set up since.
    others: u32,
}

static LENS: Mutex<Option<Curved>> = Mutex::new(None);
static PREV_PERSPECTIVE: Prev = Prev::new();
/// Past this many others the view is gone (a menu, a loading screen). It
/// still holds in a pause, where the ride is drawn but no camera computed.
const GONE: u32 = 40;

fn no_lens() {
    graphics_env::set_wide_view(None);
    *lock(&LENS) = None;
    ssx3_gfx::fisheye::set(0.0);
}

/// The game sets up a picture, its field of view in `f12`.
fn set_perspective(c: &mut Cpu) {
    let fov = c.f[12];
    let mut lens = lock(&LENS);
    let curve = match lens.as_mut() {
        None => 0.0,
        Some(l) => {
            l.others = if l.fov == fov { 0 } else { l.others + 1 };
            if l.others < GONE { l.curve } else { 0.0 }
        }
    };
    if curve == 0.0 {
        *lens = None;
    }
    drop(lens);
    ssx3_gfx::fisheye::set(curve);
    PREV_PERSPECTIVE.call(c);
}

/// Put the camera at the eyes; the game's own function makes its matrix.
fn look(c: &mut Cpu, camera: u32, shot: &Shot) {
    let words = |v: V3, w: f32| [v[0], v[1], v[2], w].map(f32::to_bits);
    let g = c.object::<GameCamera>(camera);
    g.eye = words(shot.eye, 1.0);
    g.orientation = orientation(shot.axes).map(f32::to_bits);
    g.direction = words(shot.axes[0], 0.0);
    // (The game sets these two again each frame.)
    let (fov, most) = (f32::from_bits(g.fov), f32::from_bits(g.max_fov));
    let own = (fov * shot.wide).min(most.max(fov));
    g.near = f32::from_bits(g.near).min(NEAR).to_bits();
    let wider = shot.reach > 1.0 && graphics_env::set_wide_view(Some(g.far));
    let (fov, curve) = if wider {
        (lens_fov(own, shot.reach), shot.curve)
    } else {
        graphics_env::set_wide_view(None);
        (own, 0.0)
    };
    g.fov = fov.to_bits();
    *lock(&LENS) = (curve > 0.0).then_some(Curved {
        fov: fov.to_bits(),
        curve,
        others: 0,
    });
    // (It calls nothing: it always comes back.)
    let _ = keep_call(c, |c| gcall(c, UPDATE_MATRICES, [camera]));
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::super::free_solo_view::{UP, add, cross, length};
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

    pub fn next_lens() {
        CHOSEN.with_borrow_mut(|f| f.lens = f.lens.next());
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
            let short = |b: &&u16| s.press(**b, 0.01, true) == Press::Short;
            presses.iter().filter(short).count()
        };
        assert_eq!(clicks(&[0, L3, L3, 0, 0]), 1);
        assert_eq!(clicks(&[L3, L3]), 0, "still held");
        assert_eq!(clicks(&[L3, L3 | R3, L3, 0]), 0, "the overlay's chord");
        assert_eq!(clicks(&[R3, L3 | R3, 0]), 0);
        assert_eq!(clicks(&[L3, 0, L3, 0]), 2);
    }

    #[test]
    fn holding_l3_changes_the_lens_once_and_not_the_view() {
        let presses = |long: bool, frames: usize| {
            let mut s = StickClick::new();
            let mut all: Vec<Press> = (0..frames).map(|_| s.press(L3, 0.1, long)).collect();
            all.push(s.press(0, 0.1, long));
            all.retain(|p| *p != Press::None);
            all
        };
        assert_eq!(presses(true, 3), [Press::Short]);
        assert_eq!(presses(true, 20), [Press::Long]);
        assert_eq!(presses(false, 20), [Press::Short], "Legacy");
        let mut lens = Lens::Natural;
        for _ in Lens::ALL {
            lens = lens.next();
        }
        assert_eq!(lens, Lens::Natural, "all around");
    }

    #[test]
    fn a_lens_sees_further_and_the_curve_ends_with_the_view() {
        let side = |fov: f32, reach| lens_fov(fov, reach).tan();
        assert!((side(0.6, 1.5) / 0.6f32.tan() - 1.5).abs() < 1e-4);
        assert!((side(0.75, 9.0) - WIDEST).abs() < 1e-4);
        assert!((side(1.2, 2.0) - 1.2f32.tan()).abs() < 1e-3, "never less");
        PREV_PERSPECTIVE.set_for_host(ran);
        let set_up = |c: &mut Cpu, fov: u32| {
            c.f[12] = fov;
            enter(c, set_perspective);
            lock(&LENS).is_some()
        };
        let mut c = fresh();
        *lock(&LENS) = Some(Curved {
            fov: 7,
            curve: 0.5,
            others: 0,
        });
        for _ in 0..3 {
            assert!((1..GONE).all(|_| set_up(&mut c, 9)));
            assert!(set_up(&mut c, 7), "the ride is still drawn");
        }
        assert!((1..GONE).all(|_| set_up(&mut c, 9)));
        assert!(!set_up(&mut c, 9));
        assert!(!set_up(&mut c, 7));
    }

    #[test]
    fn l3_does_nothing_outside_a_ride() {
        let click = |since: u32| {
            FIRST_PERSON.store(false, Ordering::Relaxed);
            SINCE_RIDE.store(since, Ordering::Relaxed);
            pad_step(L3, &mut [CENTRE; 4], false, 0.01);
            pad_step(0, &mut [CENTRE; 4], false, 0.01);
            FIRST_PERSON.swap(false, Ordering::Relaxed)
        };
        assert!(click(0));
        assert!(!click(RIDE_ENDED));
        assert!(!click(u32::MAX), "before any ride");
    }

    #[test]
    fn the_sticks_move_the_head_only_in_the_view_and_with_new() {
        let push = |new: bool, seen: bool| {
            CHOSEN.with_borrow_mut(|f| (f.free_look, f.left_stick_nod) = (new, new));
            FIRST_PERSON.store(seen, Ordering::Relaxed);
            SINCE_RIDE.store(0, Ordering::Relaxed);
            let mut sticks = [0xff, 3, 1, 0];
            pad_step(0, &mut sticks, false, 0.01);
            FIRST_PERSON.store(false, Ordering::Relaxed);
            (sticks, *lock(&LOOK))
        };
        let own = [0xff, 3, 1, 0];
        assert_eq!(push(false, true), (own, [0.0; 2]));
        assert_eq!(push(true, false), (own, [0.0; 2]));
        let (sticks, look) = push(true, true);
        assert_eq!(sticks, [CENTRE, 3, 1, 0], "the game keeps the rest");
        assert!(look[0] > 0.99 && look[1] > 0.99);
        let over = FreeSolo {
            nod_inverted: true,
            ..FreeSolo::default()
        };
        assert!(head_sticks(&mut [CENTRE, CENTRE, 1, 0], &over)[1] < -0.99);
        assert_eq!(stick_push(CENTRE, CENTRE), [0.0; 2]);
        assert!(stick_push(CENTRE, 0)[1] > 0.99, "up");
    }

    fn near(a: V3, b: V3) -> bool {
        length(add(a, b, -1.0)) < 1e-3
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
            ([0.6, -0.64, -0.48], [0.328_378, -0.350_270, 0.877_187_5]),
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
            let left = cross(up, forward);
            let shot = Shot {
                eye: [100.0, 200.0, 450.0],
                axes: [forward, left, cross(forward, left)],
                wide: 1.1,
                reach: 1.0,
                curve: 0.0,
            };
            {
                let g = c.object::<GameCamera>(CAMERA);
                g.near = 30.0f32.to_bits();
                (g.fov, g.max_fov) = (60.0f32.to_bits(), 64.0f32.to_bits());
            }
            look(&mut c, CAMERA, &shot);
            let fov = c.read_object::<GameCamera, _>(CAMERA, |g| f32::from_bits(g.fov));
            assert_eq!(fov, 64.0, "wider, up to the game's own limit");
            let near_plane = c.read_object::<GameCamera, _>(CAMERA, |g| f32::from_bits(g.near));
            assert_eq!(near_plane, NEAR);
            let m = c
                .read_object::<GameCamera, _>(CAMERA, |g| g.view_matrix)
                .map(f32::from_bits);
            let seen = |p: V3| -> V3 {
                std::array::from_fn(|i| p[0] * m[i] + p[1] * m[4 + i] + p[2] * m[8 + i] + m[12 + i])
            };
            let (eye, [f, l, u]) = (shot.eye, shot.axes);
            assert!(near(seen(eye), [0.0; 3]), "{forward:?}");
            assert!(near(seen(add(eye, f, 1.0)), [0.0, 0.0, 1.0]), "{forward:?}");
            assert!(near(seen(add(eye, l, 1.0)), [-1.0, 0.0, 0.0]));
            assert!(near(seen(add(eye, u, 1.0)), [0.0, 1.0, 0.0]));
        }
    }
}
