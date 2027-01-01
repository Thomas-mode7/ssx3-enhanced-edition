// SPDX-License-Identifier: MIT
//! Photo mode: a free camera over the pause menu. R3 in the pause menu enters
//! it, Circle goes back to the menu. The world stays frozen; the menu and the
//! HUD are hidden, and the game sees neither buttons nor sticks meanwhile.
//!
//! In free ride, Triangle lets the mountain live (snowfall, flags, moving
//! scenery, crowd, sounds, music) while the riders and the scripts stay held.
//!
//! The view is the game's own manual camera (left from its development), so
//! that the far plane, the fog and the loading of the world follow it as they
//! follow the chase camera. Only its pad reading is replaced.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use ssx3_core::platform_paths::memory_card;
use ssx3_engine::Engine;
use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_base::call::{Unwound, gcall};
use ssx3_game_base::camera_target::target_rider;
use ssx3_game_base::race::camera::{GameCamera, algorithm_base, read_algorithm_base};
use ssx3_game_base::race::game_module::GameModule;
use ssx3_game_base::race::read_rider;
use ssx3_game_base::view_man::{view_camera, view_count};

use super::config;
use super::controls::keep_call;
use super::saves::{IS_PAUSE_MENU_OPEN, in_free_ride};

/// `GameModule_Update(game)`: the game module's frame, paused or not.
pub const GAME_UPDATE: u32 = 0x0023_06b8;
/// `ManualCamAlgo_Update(algorithm)`: reads the developers' pad.
pub const MANUAL_UPDATE: u32 = 0x0015_fd50;
/// `UIEngine_Render(engine)`: the menus and the HUD.
pub const UI_RENDER: u32 = 0x0039_7df8;
/// `GameViewMan_UpdateCameras(views)`.
const UPDATE_CAMERAS: u32 = 0x0022_e840;
/// `GameCamera_SetController(camera, mode)`, and its manual mode.
const SET_CONTROLLER: u32 = 0x0015_dfd8;
const MANUAL: u32 = 1;
/// The manual controller's list of algorithms, the first one in use.
const CONTROLLER_LIST: u32 = 8;
/// The manual algorithm's position, pitch and heading.
const POSITION: u32 = 0x20;
const PITCH: u32 = 0x30;
const HEADING: u32 = 0x34;
/// The chase controller's target.
const CHASE_TARGET: u32 = 0x20;

/// `SSXAudioSystem_GetInstance()`, `..._PauseGameAudio(audio)`,
/// `..._ResumeGameAudio(audio)`, `..._StopRiderLoops(audio)`.
const AUDIO: u32 = 0x0028_b180;
const PAUSE_AUDIO: u32 = 0x0028_9b70;
const RESUME_AUDIO: u32 = 0x0028_9bb8;
const STOP_RIDER_LOOPS: u32 = 0x0029_ed18;
/// `ProcessList_UpdatePriority(list, priority)`, `..._PostUpdatePriority`,
/// `..._MergePending`, and the game's list, from `gp`.
const UPDATE_PROCESSES: u32 = 0x0035_4f98;
const POST_UPDATE_PROCESSES: u32 = 0x0035_5028;
const MERGE_PROCESSES: u32 = 0x0035_4c98;
const PROCESS_LIST: u32 = 0x2898;
/// The priorities that live without the riders: the objects of the world;
/// snowfall, flags and splashes; visual effects. Not 4 (the statistics) nor 6
/// (the riders' effects).
const WORLD_OBJECTS: u32 = 1;
const WEATHER: u32 = 2;
const EFFECTS: u32 = 3;
const UPDATE_CROWD_2D: u32 = 0x0022_94c8;
const UPDATE_CROWD_3D: u32 = 0x0034_40c8;
const UPDATE_PARTICLES: u32 = 0x0035_7bf8;
/// `cWorldSound_Update(sounds, listener, view)`, and the camera's eye.
const UPDATE_WORLD_SOUND: u32 = 0x002b_7848;
const EYE: u32 = 0x20;

// The pad's buttons (libpad bits).
const L3: u16 = 1 << 1;
const R3: u16 = 1 << 2;
const UP: u16 = 1 << 4;
const DOWN: u16 = 1 << 6;
const L2: u16 = 1 << 8;
const R2: u16 = 1 << 9;
const L1: u16 = 1 << 10;
const R1: u16 = 1 << 11;
const TRIANGLE: u16 = 1 << 12;
const CIRCLE: u16 = 1 << 13;
const SQUARE: u16 = 1 << 15;
const CENTRE: [u8; 4] = [0x80; 4];

/// Centimetres per second, then the factors of R1 and L1.
const SPEED: f32 = 1500.0;
const FAST: f32 = 4.0;
const SLOW: f32 = 0.2;
/// Radians per second.
const TURN: f32 = 1.6;
const MAX_PITCH: f32 = 1.5;
/// How much the field of view changes in a second, and its bounds.
const ZOOM: f32 = 0.6;
const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.35..=1.5;
const DEAD_ZONE: f32 = 0.15;
/// During an event: 100 m around the rider.
const LEASH: f32 = 10_000.0;
/// UI frames drawn without a game frame: the game is elsewhere (a load).
const LOST: u32 = 4;

/// Pad 1 as the camera sees it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Pad {
    buttons: u16,
    sticks: [u8; 4],
}

impl Pad {
    const IDLE: Self = Pad {
        buttons: 0,
        sticks: CENTRE,
    };
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Pose {
    at: [f32; 3],
    pitch: f32,
    heading: f32,
    zoom: f32,
}

/// -1 to 1 (right, up), nothing near the centre.
fn stick(x: u8, y: u8) -> [f32; 2] {
    let axis = |v: u8| ((v as f32 - 128.0) / 127.0).max(-1.0);
    let (x, y) = (axis(x), -axis(y));
    let push = x.hypot(y);
    if push < DEAD_ZONE {
        return [0.0; 2];
    }
    let k = (push.min(1.0) - DEAD_ZONE) / (1.0 - DEAD_ZONE) / push;
    [x * k, y * k]
}

impl Pose {
    /// Looking along `direction` (any length) from `at`.
    fn looking(at: [f32; 3], direction: [f32; 3]) -> Self {
        let [x, y, z] = direction;
        Pose {
            at,
            pitch: z.atan2(x.hypot(y)).clamp(-MAX_PITCH, MAX_PITCH),
            heading: y.atan2(x),
            zoom: 1.0,
        }
    }

    /// `dt` seconds of `pad`; `leash`: the centre not to go far from.
    fn moved(mut self, pad: Pad, dt: f32, leash: Option<[f32; 3]>) -> Self {
        let held = |b: u16| (pad.buttons & b != 0) as u8 as f32;
        let [rx, ry, lx, ly] = pad.sticks;
        let ([look_x, look_y], [side, ahead]) = (stick(rx, ry), stick(lx, ly));
        // A tighter field of view turns more slowly on screen.
        let turn = TURN * self.zoom.min(1.0) * dt;
        self.pitch = (self.pitch + look_y * turn).clamp(-MAX_PITCH, MAX_PITCH);
        self.heading = (self.heading - look_x * turn).rem_euclid(std::f32::consts::TAU);
        self.zoom = (self.zoom * (1.0 + (held(DOWN) - held(UP)) * ZOOM * dt))
            .clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());

        let mut step = SPEED * dt;
        if pad.buttons & R1 != 0 {
            step *= FAST;
        }
        if pad.buttons & L1 != 0 {
            step *= SLOW;
        }
        let ((sin_p, cos_p), (sin_h, cos_h)) = (self.pitch.sin_cos(), self.heading.sin_cos());
        let forward = [cos_p * cos_h, cos_p * sin_h, sin_p];
        let right = [sin_h, -cos_h, 0.0];
        let rise = [0.0, 0.0, held(R2) - held(L2)];
        for i in 0..3 {
            self.at[i] += (forward[i] * ahead + right[i] * side + rise[i]) * step;
        }
        if let Some(centre) = leash {
            let away: [f32; 3] = std::array::from_fn(|i| self.at[i] - centre[i]);
            let far = away.iter().map(|v| v * v).sum::<f32>().sqrt();
            if far > LEASH {
                self.at = std::array::from_fn(|i| centre[i] + away[i] * LEASH / far);
            }
        }
        self
    }
}

/// The flight in progress.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Flight {
    camera: u32,
    /// The controller to give back.
    chase: u32,
    algorithm: u32,
    /// The algorithm's own field of view, near and far planes.
    lens: [u32; 3],
    /// The field of view at zoom 1.
    fov: f32,
    pose: Pose,
    /// None in free ride, where the mountain may also live.
    leash: Option<[f32; 3]>,
    /// The mountain lives.
    live: bool,
}

/// What the front end and the game's frame tell each other.
struct Link {
    /// R3 was clicked; the next game frame decides.
    asked: bool,
    flight: Option<Flight>,
    pad: Pad,
    /// Buttons still down when the flight began or ended: unseen until released.
    stale: u16,
    r3_held: bool,
    chord: bool,
    /// Circle, or the game went elsewhere: the next game frame ends it.
    leave: bool,
    /// Triangle: the mountain lives, or freezes again.
    toggle: bool,
}

static LINK: Mutex<Link> = Mutex::new(Link::new());
static UI_FRAMES: AtomicU32 = AtomicU32::new(0);
static PHOTOS: Mutex<u64> = Mutex::new(0);
static UPDATE: Prev = Prev::new();
static MANUAL_ALGORITHM: Prev = Prev::new();
static RENDER: Prev = Prev::new();

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(GAME_UPDATE, game_update, &UPDATE)?;
    h.chain(MANUAL_UPDATE, manual_update, &MANUAL_ALGORITHM)?;
    h.chain(UI_RENDER, ui_render, &RENDER)
}

impl Link {
    const fn new() -> Self {
        Link {
            asked: false,
            flight: None,
            pad: Pad::IDLE,
            stale: 0,
            r3_held: false,
            chord: false,
            leave: false,
            toggle: false,
        }
    }

    /// Read pad 1 and hide from the game what belongs to the camera. True:
    /// take a picture.
    fn pad(&mut self, buttons: &mut u16, sticks: &mut [u8; 4]) -> bool {
        self.stale &= *buttons;
        if self.flight.is_none() || self.leave {
            // A click counts when released, so that L3+R3 stays the overlay's.
            if *buttons & R3 != 0 {
                self.chord |= *buttons & L3 != 0;
                self.r3_held = true;
            } else {
                self.asked |= self.r3_held && !self.chord;
                (self.r3_held, self.chord) = (false, false);
            }
            *buttons &= !self.stale;
            return false;
        }
        let now = *buttons & !self.stale;
        let pressed = now & !self.pad.buttons;
        self.pad = Pad {
            buttons: now,
            sticks: *sticks,
        };
        if pressed & CIRCLE != 0 {
            self.leave = true;
            self.stale = u16::MAX;
        }
        self.toggle |= pressed & TRIANGLE != 0;
        (*buttons, *sticks) = (0, CENTRE);
        pressed & SQUARE != 0
    }

    fn begin(&mut self, flight: Flight) {
        self.flight = Some(flight);
        self.pad = Pad::IDLE;
        self.stale = u16::MAX;
        (self.leave, self.toggle) = (false, false);
    }

    fn end(&mut self) -> Option<Flight> {
        self.stale = u16::MAX;
        self.leave = false;
        self.flight.take()
    }
}

/// Pad 1, before the game reads it.
pub fn pad_state((buttons, sticks): &mut (u16, [u8; 4]), engine: &Engine) {
    if lock(&LINK).pad(buttons, sticks) {
        match take_picture(engine) {
            Ok(path) => eprintln!("[photo] {}", path.display()),
            Err(e) => eprintln!("[photo] failed: {e}"),
        }
    }
}

/// The image on screen, in `photos` beside the memory card.
fn take_picture(engine: &Engine) -> io::Result<PathBuf> {
    let (w, h, px) = engine
        .read_image()
        .ok_or_else(|| io::Error::other("no image to read"))?;
    let card = memory_card();
    let folder = card.parent().unwrap_or(&card).join("photos");
    std::fs::create_dir_all(&folder)?;
    crate::screenshot::save(&folder, &mut lock(&PHOTOS), w, h, &px)
}

fn game_update(c: &mut Cpu) {
    let game = c.g[A0][0] as u32;
    UI_FRAMES.store(0, Ordering::Relaxed);
    let busy = {
        let l = lock(&LINK);
        l.asked || l.flight.is_some()
    };
    if busy && keep_call(c, |c| frame(c, game)).is_err() {
        return;
    }
    UPDATE.call(c);
}

/// Begin, move or end the flight, before the game's own frame.
fn frame(c: &mut Cpu, game: u32) -> Result<(), Unwound> {
    let (asked, flight, pad, leave, toggle) = {
        let mut l = lock(&LINK);
        let asked = std::mem::take(&mut l.asked);
        let toggle = std::mem::take(&mut l.toggle);
        (asked, l.flight, l.pad, l.leave, toggle)
    };
    let paused = gcall(c, IS_PAUSE_MENU_OPEN, [])? != 0;
    let allowed = paused && config::active(|c| c.qol.photo_mode).unwrap_or(false);
    let views = c.read_object::<GameModule, _>(game, |g| g.view_man);
    let Some(mut f) = flight else {
        if asked && allowed {
            let Some(f) = take_off(c, game, views)? else {
                return Ok(());
            };
            lock(&LINK).begin(f);
            gcall(c, UPDATE_CAMERAS, [views])?;
        }
        return Ok(());
    };
    // Another camera, or someone else drives it: a load or a scene.
    let same = view_count(c, views) == 1 && view_camera(c, views, 0) == f.camera && {
        let (now, manual) =
            c.read_object::<GameCamera, _>(f.camera, |g| (g.controller, g.manual_controller));
        now == manual
    };
    if leave || !allowed || !same {
        lock(&LINK).end();
        // (A menu that closed has given the sound back already.)
        if f.live && paused {
            set_sound(c, false)?;
        }
        if same {
            land(c, &f);
            gcall(c, UPDATE_CAMERAS, [views])?;
        }
        return Ok(());
    }
    if toggle && f.leash.is_none() {
        f.live = !f.live;
        set_sound(c, f.live)?;
    }
    // The game waits for the world around the camera: do not outrun it.
    let ready = c.read_object::<GameCamera, _>(f.camera, |g| g.stream_ready) != 0;
    if ready {
        f.pose = f.pose.moved(pad, ssx3_game_base::tick::dt(c), f.leash);
    }
    if let Some(now) = lock(&LINK).flight.as_mut() {
        (now.pose, now.live) = (f.pose, f.live);
    }
    gcall(c, UPDATE_CAMERAS, [views])?;
    if ready && f.live {
        live(c, game, f.camera)?;
    }
    Ok(())
}

/// The sounds and the music of the ride, which the pause menu stopped.
fn set_sound(c: &mut Cpu, on: bool) -> Result<(), Unwound> {
    let audio = gcall(c, AUDIO, [])?;
    if on {
        gcall(c, RESUME_AUDIO, [audio])?;
        gcall(c, STOP_RIDER_LOOPS, [audio])?;
    } else {
        gcall(c, PAUSE_AUDIO, [audio])?;
    }
    Ok(())
}

/// One frame of the mountain: the game's own (`gmu_simulate` in
/// `gameload_2.rs`, in its order) without the riders, their effects, the
/// scripts and the statistics.
fn live(c: &mut Cpu, game: u32, camera: u32) -> Result<(), Unwound> {
    let list = (c.g[GP][0] as u32).wrapping_add(PROCESS_LIST);
    gcall(c, UPDATE_PROCESSES, [list, WORLD_OBJECTS])?;
    gcall(c, POST_UPDATE_PROCESSES, [list, WORLD_OBJECTS])?;
    gcall(c, UPDATE_PROCESSES, [list, WEATHER])?;
    gcall(c, UPDATE_PROCESSES, [list, EFFECTS])?;
    let (crowd_2d, crowd_3d, particles, sounds) = c.read_object::<GameModule, _>(game, |g| {
        (
            g.crowd_man_2d,
            g.crowd_man_3d,
            g.multi_particle_man,
            g.world_sound,
        )
    });
    gcall(c, UPDATE_CROWD_2D, [crowd_2d])?;
    gcall(c, UPDATE_CROWD_3D, [crowd_3d])?;
    gcall(c, UPDATE_PARTICLES, [particles])?;
    gcall(c, MERGE_PROCESSES, [list, WORLD_OBJECTS])?;
    gcall(c, UPDATE_WORLD_SOUND, [sounds, camera + EYE, 0])?;
    Ok(())
}

/// Hand the view to the manual camera, where the chase camera stands.
fn take_off(c: &mut Cpu, game: u32, views: u32) -> Result<Option<Flight>, Unwound> {
    if view_count(c, views) != 1 {
        return Ok(None);
    }
    let camera = view_camera(c, views, 0);
    let (now, chase, manual, eye, direction, fov) = c.read_object::<GameCamera, _>(camera, |g| {
        (
            g.controller,
            g.chase_controller,
            g.manual_controller,
            g.eye,
            g.direction,
            g.fov,
        )
    });
    // Not over a scene.
    if now != chase {
        return Ok(None);
    }
    let first = |c: &mut Cpu, controller: u32| {
        let list = c.bus.read32(controller + CONTROLLER_LIST);
        let node = c.bus.read32(list);
        c.bus.read32(node)
    };
    let (algorithm, followed) = (first(c, manual), first(c, chase));
    let xyz = |v: [u32; 4]| [v[0], v[1], v[2]].map(f32::from_bits);
    let pose = Pose::looking(xyz(eye), xyz(direction));
    let leash = if in_free_ride(c, game)? {
        None
    } else {
        let target = c.bus.read32(chase + CHASE_TARGET);
        let rider = target_rider(c, target);
        let p = read_rider(c, rider, |r| r.position);
        Some([p[0], p[1], p[2]])
    };
    let lens = read_algorithm_base(c, algorithm, |b| [b.fov, b.near, b.far]);
    // The planes of the chase algorithm, before any setting of the panoramas.
    let (near, far) = read_algorithm_base(c, followed, |b| (b.near, b.far));
    algorithm_base(c, algorithm, |b| (b.near, b.far) = (near, far));
    gcall(c, SET_CONTROLLER, [camera, MANUAL])?;
    Ok(Some(Flight {
        camera,
        chase,
        algorithm,
        lens,
        fov: f32::from_bits(fov),
        pose,
        leash,
        live: false,
    }))
}

/// Give the view back to the chase camera.
fn land(c: &mut Cpu, f: &Flight) {
    algorithm_base(c, f.algorithm, |b| [b.fov, b.near, b.far] = f.lens);
    c.object::<GameCamera>(f.camera).controller = f.chase;
}

/// The manual camera takes the flight's pose instead of its pad's.
fn manual_update(c: &mut Cpu) {
    let this = c.g[A0][0] as u32;
    let Some(f) = lock(&LINK).flight.filter(|f| f.algorithm == this) else {
        return MANUAL_ALGORITHM.call(c);
    };
    for (i, v) in f.pose.at.into_iter().chain([1.0]).enumerate() {
        c.bus.write32(this + POSITION + 4 * i as u32, v.to_bits());
    }
    c.bus.write32(this + PITCH, f.pose.pitch.to_bits());
    c.bus.write32(this + HEADING, f.pose.heading.to_bits());
    let fov = (f.fov * f.pose.zoom).to_bits();
    algorithm_base(c, this, |b| b.fov = fov);
    c.pc = c.g[RA][0] as u32;
}

/// No menu and no HUD in the picture.
fn ui_render(c: &mut Cpu) {
    let mut l = lock(&LINK);
    if l.flight.is_some() {
        if UI_FRAMES.fetch_add(1, Ordering::Relaxed) < LOST {
            c.pc = c.g[RA][0] as u32;
            return;
        }
        l.leave = true;
    }
    drop(l);
    RENDER.call(c);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::config::ModsConfig;
    use ssx3_game_base::difftest::{DATA, RA as BACK, fresh};

    const START: Pose = Pose {
        at: [0.0; 3],
        pitch: 0.0,
        heading: 0.0,
        zoom: 1.0,
    };

    fn pad(buttons: u16, sticks: [u8; 4]) -> Pad {
        Pad { buttons, sticks }
    }

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0)
    }

    #[test]
    fn the_sticks_move_and_turn_the_way_they_are_pushed() {
        let go = |b, s| START.moved(pad(b, s), 1.0, None);
        assert_eq!(go(0, CENTRE), START, "at rest");
        // Facing +x: the right is -y.
        assert!(near(go(0, [0x80, 0x80, 0x80, 0]).at, [SPEED, 0.0, 0.0]));
        assert!(near(go(0, [0x80, 0x80, 0xff, 0x80]).at, [0.0, -SPEED, 0.0]));
        assert!(near(go(R2, CENTRE).at, [0.0, 0.0, SPEED]));
        assert!(near(go(L2 | R1, CENTRE).at, [0.0, 0.0, -SPEED * FAST]));
        assert!(go(0, [0x80, 0, 0x80, 0x80]).pitch > 1.0, "looks up");
        let right = Pose::looking([0.0; 3], [0.0, -2.0, 0.0]);
        let turned = START.moved(
            pad(0, [0xff, 0x80, 0x80, 0x80]),
            std::f32::consts::FRAC_PI_2 / TURN,
            None,
        );
        let gap = (turned.heading - right.heading).rem_euclid(std::f32::consts::TAU);
        assert!(gap < 0.02 || gap > std::f32::consts::TAU - 0.02, "{gap}");
        assert!(go(UP, CENTRE).zoom < 1.0 && go(DOWN, CENTRE).zoom > 1.0);
    }

    #[test]
    fn speed_does_not_depend_on_the_frame_rate() {
        let ahead = pad(0, [0x80, 0x80, 0x80, 0]);
        let run = |rate: usize| {
            (0..rate)
                .fold(START, |p, _| p.moved(ahead, 1.0 / rate as f32, None))
                .at
        };
        assert!(near(run(60), run(240)));
    }

    #[test]
    fn an_event_keeps_the_camera_near_the_rider() {
        let centre = [500.0, 0.0, 0.0];
        let ahead = pad(R1, [0x80, 0x80, 0x80, 0]);
        let p = (0..100).fold(START, |p, _| p.moved(ahead, 1.0, Some(centre)));
        assert!(near(p.at, [centre[0] + LEASH, 0.0, 0.0]));
    }

    fn flight(algorithm: u32) -> Flight {
        Flight {
            camera: 0,
            chase: 0,
            algorithm,
            lens: [0; 3],
            fov: 2.0,
            pose: START,
            leash: None,
            live: false,
        }
    }

    /// Feed `frames` of buttons; what the game sees, and the pictures taken.
    fn feed(l: &mut Link, frames: &[u16]) -> (Vec<u16>, usize) {
        let mut photos = 0;
        let seen = frames
            .iter()
            .map(|b| {
                let (mut b, mut s) = (*b, [0xff; 4]);
                photos += l.pad(&mut b, &mut s) as usize;
                b
            })
            .collect();
        (seen, photos)
    }

    #[test]
    fn only_r3_alone_asks_for_the_camera() {
        let asks = |frames: &[u16]| {
            let mut l = Link::new();
            let (seen, _) = feed(&mut l, frames);
            assert_eq!(seen, frames, "the game keeps its pad");
            l.asked
        };
        assert!(asks(&[R3, R3, 0]));
        assert!(!asks(&[R3]), "still held");
        assert!(!asks(&[R3, L3 | R3, R3, 0]), "the overlay's chord");
        assert!(!asks(&[L3, 0, CIRCLE, 0]));
    }

    #[test]
    fn no_button_of_the_camera_reaches_the_menu() {
        let mut l = Link::new();
        l.begin(flight(0));
        // Square held since the menu takes no picture; then one per press.
        let (seen, photos) = feed(&mut l, &[SQUARE, 0, SQUARE, SQUARE, 0, SQUARE, 0]);
        assert_eq!((seen, photos), (vec![0; 7], 2));
        let (seen, _) = feed(&mut l, &[CIRCLE]);
        assert!(l.leave && seen == [0]);
        // The flight ends a frame later, Circle still down.
        assert_eq!(feed(&mut l, &[CIRCLE]).0, [0]);
        l.end();
        assert_eq!(
            feed(&mut l, &[CIRCLE, CIRCLE | UP, 0, CIRCLE]).0,
            [0, UP, 0, CIRCLE]
        );
    }

    #[test]
    fn triangle_is_kept_for_the_next_frame_of_a_flight_only() {
        let mut l = Link::new();
        assert_eq!(feed(&mut l, &[TRIANGLE, 0]).0, [TRIANGLE, 0]);
        assert!(!l.toggle);
        l.begin(flight(0));
        feed(&mut l, &[0, TRIANGLE, TRIANGLE]);
        assert!(std::mem::take(&mut l.toggle));
        feed(&mut l, &[TRIANGLE, 0]);
        assert!(!l.toggle, "once per press");
    }

    #[test]
    fn every_game_function_used_is_installed() {
        use ssx3_engine::ssx3_plugin::Slots;
        for f in [
            UPDATE_CAMERAS,
            SET_CONTROLLER,
            AUDIO,
            PAUSE_AUDIO,
            RESUME_AUDIO,
            STOP_RIDER_LOOPS,
            UPDATE_PROCESSES,
            POST_UPDATE_PROCESSES,
            MERGE_PROCESSES,
            UPDATE_CROWD_2D,
            UPDATE_CROWD_3D,
            UPDATE_PARTICLES,
            UPDATE_WORLD_SOUND,
        ] {
            let slot = ssx3_game::plugin_host::GameSlots.get(f);
            assert!(slot.is_some(), "{f:#x}");
        }
    }

    #[test]
    fn the_games_manual_camera_takes_the_pose_and_the_menu_is_hidden() {
        fn stands_for_the_game(c: &mut Cpu) {
            c.g[V0][0] = 77;
            c.pc = c.g[RA][0] as u32;
        }
        for prev in [&MANUAL_ALGORITHM, &RENDER] {
            prev.set_for_host(stands_for_the_game);
        }
        config::set(ModsConfig::default());
        const ALGORITHM: u32 = DATA + 0x1000;
        let mut c = fresh();
        let played = |c: &mut Cpu, f: fn(&mut Cpu), a0: u32| {
            c.g[A0][0] = a0 as u64;
            c.g[V0][0] = 0;
            c.g[RA][0] = BACK as u64;
            f(c);
            assert_eq!(c.pc, BACK);
            c.g[V0][0] == 77
        };
        assert!(played(&mut c, manual_update, ALGORITHM));
        assert!(played(&mut c, ui_render, 0));
        let mut f = flight(ALGORITHM);
        f.pose = Pose {
            at: [1.0, 2.0, 3.0],
            pitch: 0.5,
            heading: 0.25,
            zoom: 1.5,
        };
        lock(&LINK).begin(f);
        assert!(!played(&mut c, manual_update, ALGORITHM));
        assert!(
            played(&mut c, manual_update, ALGORITHM + 0x100),
            "another one"
        );
        let word = |c: &mut Cpu, at| f32::from_bits(c.bus.read32(ALGORITHM + at));
        let pose = [0x20, 0x24, 0x28, 0x2c, PITCH, HEADING, 0].map(|at| word(&mut c, at));
        assert_eq!(pose, [1.0, 2.0, 3.0, 1.0, 0.5, 0.25, 3.0]);
        UI_FRAMES.store(0, Ordering::Relaxed);
        for _ in 0..LOST {
            assert!(!played(&mut c, ui_render, 0));
        }
        // No game frame any more: a load screen must show.
        assert!(played(&mut c, ui_render, 0));
        assert!(lock(&LINK).leave);
        lock(&LINK).end();
    }
}
