// SPDX-License-Identifier: MIT
//! First step of the network sandbox: a second rider in free ride, the
//! "ghost", that replays the player's own run a few seconds late. No network
//! yet; a remote rider will be driven the same way. Plan and findings:
//! `docs/mods/multi-reseau.md`.
//!
//! The ghost is one of the game's own actor riders (the ones of its cutscenes),
//! kept in the scripted state: the game loads, lights and draws it, but neither
//! animates nor moves it. Its place and its bones come from [`Trail`].

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use ssx3_engine::ssx3_plugin::reg::*;
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_animation::animmodel::{BoneRecord, set_skel_bone, skel_bone};
use ssx3_game_base::anim_model::{ModelPart, read_model, read_record};
use ssx3_game_base::call::{Unwound, gcall, gvcall};
use ssx3_game_base::race::{Ai, read_rider, with_rider};
use ssx3_game_base::tick::ticks_from_frames60;
use ssx3_game_base::vbase::vbase;

use super::config::{self, ModsConfig};
use super::{Module, Status, at};

pub const MODULE: Module = Module {
    title: "Multijoueur (essai)",
    summary: "Un second rider en free ride, avant le jeu en réseau.",
    status: Status::Active,
    points: &[
        at(AI_UPDATE, "AI_Update"),
        at(AI_SETUP_COMPUTER_RIDERS, "AI_SetupComputerRiders"),
        at(AI_CREATE_MISSION_RIDER, "AI_CreateMissionRider"),
        at(AI_DESTROY_ACTOR_RIDERS, "AI_DestroyActorRiders"),
        at(AI_SAVE_STATE, "AI_SaveState"),
        at(AI_LOAD_STATE, "AI_LoadState"),
        at(GET_EQUIPPED_BOLTS, "Rider_GetEquippedBolts"),
    ],
    install,
    ui,
};

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let m = &mut c.multiplayer;
    ui.checkbox(&mut m.ghost, "Fantôme en free ride");
    ui.add_enabled(
        m.ghost,
        egui::Slider::new(&mut m.ghost_delay, config::GHOST_DELAY_RANGE)
            .text("Retard")
            .suffix(" s"),
    );
    ui.label(
        egui::RichText::new(
            "Expérimental : un rider de plus peut manquer de mémoire et arrêter le jeu.",
        )
        .weak(),
    );
}

// --- The game's functions. ---

/// `AI_Update(ai)`: one tick of every rider.
const AI_UPDATE: u32 = 0x0012_8af0;
const AI_SETUP_COMPUTER_RIDERS: u32 = 0x0012_8958;
const AI_CREATE_MISSION_RIDER: u32 = 0x0012_9c00;
const AI_CREATE_ACTOR_RIDERS: u32 = 0x0012_9ff8;
const AI_DESTROY_ACTOR_RIDERS: u32 = 0x0012_aed0;
const AI_REMOVE_ACTOR_RIDERS: u32 = 0x0012_b000;
const AI_RESET_ACTOR_RENDER_SLOTS: u32 = 0x0012_ac48;
const AI_ACTOR_RIDERS_HAVE_RENDER_SLOTS: u32 = 0x0012_acf8;
/// `AI_SaveState(ai, frame)`, `AI_LoadState(ai, frame)`: the instant replay.
const AI_SAVE_STATE: u32 = 0x0012_b7f0;
const AI_LOAD_STATE: u32 = 0x0012_b948;
/// `Rider_GetEquippedBolts(rider, list)`.
const GET_EQUIPPED_BOLTS: u32 = 0x0011_bbe8;
/// `Rider_LoadStep(rider)`; `Rider_Load(rider, 0)` waits for the end.
const RIDER_LOAD_STEP: u32 = 0x0011_c298;
const RIDER_LOAD: u32 = 0x0011_c230;
const RIDER_UPDATE_BOUNDS: u32 = 0x0011_e150;
const SET_MAIN_STATE: u32 = 0x0011_fe78;
const GET_MAIN_STATE: u32 = 0x0011_fe98;
const SET_SUB_STATE: u32 = 0x0011_fec8;
const GET_SUB_STATE: u32 = 0x0011_fee8;
/// The back end, and its interface 1: the character of each rider index.
const BE_GET_INSTANCE: u32 = 0x0014_dc80;
const BE_GET_INTERFACE: u32 = 0x0014_dd58;
const BE_GET_CHARACTER: u32 = 0x0014_7398;
const BE_SET_ALT_CHARACTER: u32 = 0x0014_73d0;
const BE_GET_ALT_CHARACTER: u32 = 0x0014_7410;

/// The game mode byte (4: free ride) and, after it, the "quick, split-screen
/// or network game" byte.
const GAME_MODE: u32 = 0x0053_5c10;
const FREE_RIDE: u8 = 4;

/// The rider word of a controller (`_vb$6cRider`).
const CONTROLLER_RIDER: u32 = 0x18;
const LOADED: i32 = 7;
/// The states the game gives a rider played by a cutscene.
const MAIN_STATIC: u32 = 3;
const SUB_VOID: u32 = 13;

/// Farther than any rider goes in one tick (top speed is under 100 units):
/// the player was put back on the track or taken elsewhere.
const JUMP: f32 = 500.0;

// --- What is replayed. ---

/// A rider as it was drawn at one tick: all that a remote player has to send.
#[derive(Clone, Debug, PartialEq)]
struct Pose {
    position: [f32; 4],
    rotation: [f32; 4],
    root: [[f32; 4]; 4],
    matrix: [[f32; 4]; 4],
    bones: Vec<BoneRecord>,
}

/// The last poses of the player, one per tick.
#[derive(Default)]
struct Trail(VecDeque<Pose>);

impl Trail {
    /// Add this tick's pose, keeping `delay` ticks before it. A jump starts
    /// the trail afresh: the ghost never flies across the mountain.
    fn push(&mut self, pose: Pose, delay: usize) {
        if let Some(last) = self.0.back() {
            let d: f32 = (0..3)
                .map(|i| (pose.position[i] - last.position[i]).powi(2))
                .sum();
            // Also true of a distance that is not a number.
            if !(d <= JUMP * JUMP) || pose.bones.len() != last.bones.len() {
                self.0.clear();
            }
        }
        self.0.push_back(pose);
        while self.0.len() > delay.max(1) {
            self.0.pop_front();
        }
    }

    /// The pose of `delay` ticks ago, once there is one.
    fn due(&self, delay: usize) -> Option<&Pose> {
        (self.0.len() >= delay.max(1)).then(|| &self.0[0])
    }
}

/// The ghost in the game: its controller (the entry of the AI's actor list)
/// and its rider.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Ghost {
    controller: u32,
    rider: u32,
    /// Its model has the player's bones; `None` until it is loaded.
    fits: Option<bool>,
    /// Its render slot is being given back.
    leaving: bool,
}

#[derive(Default)]
struct State {
    trail: Trail,
    /// The rider the trail is of.
    player: u32,
    ghost: Option<Ghost>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Work on the state without holding its lock during game calls, which can
/// come back to this module's hooks.
fn take() -> State {
    STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .unwrap_or_default()
}

fn put(s: State) {
    let g = s.ghost.map_or(0, |g| g.rider);
    GHOST.store(g, Ordering::Relaxed);
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
}

/// The ghost's rider (0: none) and the rider it copies, for the hooks that
/// only have to recognise it.
static GHOST: AtomicU32 = AtomicU32::new(0);
static MODEL: AtomicU32 = AtomicU32::new(0);

static UPDATE: Prev = Prev::new();
static SETUP_COMPUTERS: Prev = Prev::new();
static CREATE_MISSION: Prev = Prev::new();
static DESTROY_ACTORS: Prev = Prev::new();
static SAVE_STATE: Prev = Prev::new();
static LOAD_STATE: Prev = Prev::new();
static EQUIPPED: Prev = Prev::new();

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(AI_UPDATE, ai_update, &UPDATE)?;
    h.chain(AI_SETUP_COMPUTER_RIDERS, setup_computers, &SETUP_COMPUTERS)?;
    h.chain(AI_CREATE_MISSION_RIDER, create_mission, &CREATE_MISSION)?;
    h.chain(AI_DESTROY_ACTOR_RIDERS, destroy_actors, &DESTROY_ACTORS)?;
    h.chain(AI_SAVE_STATE, save_state, &SAVE_STATE)?;
    h.chain(AI_LOAD_STATE, load_state, &LOAD_STATE)?;
    h.chain(GET_EQUIPPED_BOLTS, equipped_bolts, &EQUIPPED)
}

type R<T> = Result<T, Unwound>;

/// Run `f` and put back the argument registers and the return address it used.
fn keep_call<T>(c: &mut Cpu, f: impl FnOnce(&mut Cpu) -> R<T>) -> R<T> {
    let saved = [A0, A1, A2, A3, RA].map(|r| (r, c.g[r][0]));
    let pc = c.pc;
    let v = f(c)?;
    for (r, v) in saved {
        c.g[r][0] = v;
    }
    c.pc = pc;
    Ok(v)
}

fn ai<T>(c: &mut Cpu, ai: u32, f: impl FnOnce(&Ai) -> T) -> T {
    c.read_object::<Ai, _>(ai, f)
}

/// The rider of the only player, once loaded.
fn player_of(c: &mut Cpu, this: u32) -> Option<u32> {
    let (n, controller) = ai(c, this, |a| (a.players_allocated, a.players[0]));
    if n != 1 || controller == 0 {
        return None;
    }
    let rider = vbase(c, controller + CONTROLLER_RIDER);
    (rider != 0 && read_rider(c, rider, |r| r.load_step) == LOADED).then_some(rider)
}

/// A free ride alone, with none of the game's own extra riders around.
fn alone_in_free_ride(c: &mut Cpu, this: u32) -> bool {
    c.bus.read8(GAME_MODE) == FREE_RIDE
        && c.bus.read8(GAME_MODE + 1) == 0
        && ai(c, this, |a| {
            a.computers_allocated <= 0 && a.mission_riders_loaded <= 0
        })
}

// --- The tick. ---

fn ai_update(c: &mut Cpu) {
    let seconds = config::active(|c| c.multiplayer.clone())
        .filter(|m| m.ghost)
        .map(|m| m.ghost_delay);
    update(c, seconds);
}

/// One tick, with the ghost `seconds` behind (`None`: no ghost).
fn update(c: &mut Cpu, seconds: Option<u32>) {
    let this = c.g[A0][0] as u32;
    let mut s = take();
    let delay = seconds.map(|n| ticks_from_frames60(c, n * 60) as usize);
    let before = keep_call(c, |c| before_update(c, this, &mut s, delay));
    put(s);
    if before.is_err() {
        return;
    }
    let back = c.g[RA][0] as u32;
    UPDATE.call(c);
    if c.pc != back {
        return;
    }
    let mut s = take();
    record(c, this, &mut s, delay);
    put(s);
}

fn before_update(c: &mut Cpu, this: u32, s: &mut State, delay: Option<usize>) -> R<()> {
    // The game may have removed the ghost with its own actors.
    if s.ghost.is_some_and(|g| !is_listed(c, this, g)) {
        s.ghost = None;
    }
    let player = player_of(c, this).filter(|_| alone_in_free_ride(c, this));
    let Some((delay, player)) = delay.zip(player) else {
        s.trail = Trail::default();
        return leave(c, this, s);
    };
    if player != s.player || read_rider(c, player, |r| r.is_in_nis) != 0 {
        // Another rider, or a cutscene: start again after it.
        s.trail = Trail::default();
        s.player = player;
    }
    MODEL.store(player, Ordering::Relaxed);
    if s.ghost.is_some_and(|g| g.leaving) {
        return leave(c, this, s);
    }
    let due = s.trail.due(delay);
    let Some(mut g) = s.ghost else {
        if due.is_some() && ai(c, this, |a| a.actors_allocated) == 0 {
            s.ghost = create(c, this)?;
        }
        return Ok(());
    };
    if read_rider(c, g.rider, |r| r.load_step) != LOADED {
        show(c, this, false);
        gcall(c, RIDER_LOAD_STEP, [g.rider])?;
        return Ok(());
    }
    let fits = *g
        .fits
        .get_or_insert_with(|| same_skeleton(c, player, g.rider));
    s.ghost = Some(g);
    match due {
        Some(pose) if fits => {
            drive(c, g.rider, pose)?;
            show(c, this, true);
        }
        _ => show(c, this, false),
    }
    Ok(())
}

/// The game updates and draws its actor riders only while this is set.
fn show(c: &mut Cpu, this: u32, on: bool) {
    c.object::<Ai>(this).computer_actors_active = on as i32;
}

fn is_listed(c: &mut Cpu, this: u32, g: Ghost) -> bool {
    ai(c, this, |a| {
        a.actors_allocated == 1 && a.actors[0] == g.controller
    })
}

/// Create the ghost as the game creates an actor rider, with the player's
/// character. Its files then load one step per tick.
fn create(c: &mut Cpu, this: u32) -> R<Option<Ghost>> {
    let be = gcall(c, BE_GET_INSTANCE, [])?;
    let riders = gcall(c, BE_GET_INTERFACE, [be, 1])?;
    let character = gcall(c, BE_GET_CHARACTER, [riders, 0])?;
    let secret = gcall(c, BE_GET_ALT_CHARACTER, [riders, 0])?;
    let a = c.object::<Ai>(this);
    let kept = (a.podium_actors, a.actors_required);
    a.podium_actors[0] = character;
    a.actors_required = 1;
    gcall(c, AI_CREATE_ACTOR_RIDERS, [this])?;
    let a = c.object::<Ai>(this);
    (a.podium_actors, a.actors_required) = kept;
    let (n, controller) = (a.actors_allocated, a.actors[0]);
    if n != 1 || controller == 0 {
        return Ok(None);
    }
    let rider = vbase(c, controller + CONTROLLER_RIDER);
    if secret != 0 {
        // A secret character is an outfit over a normal one.
        let index = read_rider(c, rider, |r| r.ai_index) as u32;
        gcall(c, BE_SET_ALT_CHARACTER, [riders, index, secret])?;
        gvcall(c, riders, 0xc, 1, &[])?;
    }
    show(c, this, false);
    eprintln!("[mods] ghost: rider created");
    Ok(Some(Ghost {
        controller,
        rider,
        fits: None,
        leaving: false,
    }))
}

/// Remove the ghost the way the game removes its riders between two events:
/// stop drawing it, and free it once no frame in flight uses it.
fn leave(c: &mut Cpu, this: u32, s: &mut State) -> R<()> {
    let Some(mut g) = s.ghost else {
        return Ok(());
    };
    if !g.leaving {
        gcall(c, AI_RESET_ACTOR_RENDER_SLOTS, [this])?;
        g.leaving = true;
        s.ghost = Some(g);
    } else if gcall(c, AI_ACTOR_RIDERS_HAVE_RENDER_SLOTS, [this])? != 0 {
        s.ghost = None;
        finish_load(c, g.rider)?;
        gcall(c, AI_REMOVE_ACTOR_RIDERS, [this])?;
        eprintln!("[mods] ghost: rider removed");
    }
    Ok(())
}

/// A rider must not be destroyed while its files are still being read.
fn finish_load(c: &mut Cpu, rider: u32) -> R<()> {
    if read_rider(c, rider, |r| r.load_step) != LOADED {
        gcall(c, RIDER_LOAD, [rider, 0])?;
    }
    Ok(())
}

/// The parts of a model: number, first bone, bones.
fn skeleton(c: &mut Cpu, rider: u32) -> Option<Vec<(i32, i32, i32)>> {
    let model = read_rider(c, rider, |r| r.anim_model);
    let (parts, n) = read_model(c, model, |m| (m.parts, m.num_parts));
    (0..n.max(0) as u32)
        .map(|i| read_record::<ModelPart, _>(c, parts, i, |p| (p.id, p.first_bone, p.num_bones)))
        .collect()
}

/// The bones are copied by number: both models must have the same ones.
fn same_skeleton(c: &mut Cpu, player: u32, ghost: u32) -> bool {
    let (a, b) = (skeleton(c, player), skeleton(c, ghost));
    let same = a.is_some() && a == b;
    eprintln!(
        "[mods] ghost: loaded, {}",
        if same {
            "same skeleton as the player"
        } else {
            "NOT the player's skeleton, stays hidden"
        }
    );
    same
}

/// Put the ghost where the pose says, before the game's own update builds its
/// matrices, light and shadow from it.
fn drive(c: &mut Cpu, rider: u32, pose: &Pose) -> R<()> {
    if gcall(c, GET_SUB_STATE, [rider])? != SUB_VOID {
        gcall(c, SET_SUB_STATE, [rider, SUB_VOID])?;
    }
    if gcall(c, GET_MAIN_STATE, [rider])? != MAIN_STATIC {
        gcall(c, SET_MAIN_STATE, [rider, MAIN_STATIC])?;
    }
    with_rider(c, rider, |r| {
        r.is_in_nis = 1;
        r.hidden_nis = 0;
        r.on_ground_nis = 1;
        r.nis_show_board_visual_fx = 0;
        r.velocity = [0.0; 4];
        r.position = pose.position;
        r.rotation = pose.rotation;
        r.rider_root = pose.root;
        r.matrix = pose.matrix;
    });
    let model = read_rider(c, rider, |r| r.anim_model);
    for (i, bone) in pose.bones.iter().enumerate() {
        set_skel_bone(c, model, i as u32, *bone);
    }
    gcall(c, RIDER_UPDATE_BOUNDS, [rider, 0])?;
    Ok(())
}

/// Keep the player's pose of this tick.
fn record(c: &mut Cpu, this: u32, s: &mut State, delay: Option<usize>) {
    let Some((delay, player)) = delay.zip(player_of(c, this)) else {
        return;
    };
    if player != s.player || read_rider(c, player, |r| r.is_in_nis) != 0 {
        return;
    }
    if let Some(pose) = pose_of(c, player) {
        s.trail.push(pose, delay);
    }
}

fn pose_of(c: &mut Cpu, rider: u32) -> Option<Pose> {
    let model = read_rider(c, rider, |r| r.anim_model);
    let n = read_model(c, model, |m| m.num_bones);
    let bones = (0..n.max(0) as u32)
        .map(|i| skel_bone(c, model, i))
        .collect::<Option<Vec<_>>>()?;
    Some(read_rider(c, rider, |r| Pose {
        position: r.position,
        rotation: r.rotation,
        root: r.rider_root,
        matrix: r.matrix,
        bones,
    }))
}

// --- Keeping the ghost out of the game's way. ---

/// An event brings up to five computer riders and the roster has six places:
/// the ghost gives its own back first.
fn setup_computers(c: &mut Cpu) {
    make_room(c, &SETUP_COMPUTERS);
}

fn create_mission(c: &mut Cpu) {
    make_room(c, &CREATE_MISSION);
}

fn make_room(c: &mut Cpu, prev: &Prev) {
    let this = c.g[A0][0] as u32;
    let mut s = take();
    let ghost = s.ghost.take().filter(|g| is_listed(c, this, *g));
    put(s);
    if let Some(g) = ghost {
        let done = keep_call(c, |c| {
            finish_load(c, g.rider)?;
            gcall(c, AI_REMOVE_ACTOR_RIDERS, [this])
        });
        if done.is_err() {
            return;
        }
    }
    prev.call(c);
}

/// The game removes its actors, the ghost with them.
fn destroy_actors(c: &mut Cpu) {
    let this = c.g[A0][0] as u32;
    let mut s = take();
    let ghost = s.ghost.take().filter(|g| is_listed(c, this, *g));
    put(s);
    if let Some(g) = ghost
        && keep_call(c, |c| finish_load(c, g.rider)).is_err()
    {
        return;
    }
    DESTROY_ACTORS.call(c);
}

/// The instant replay keeps a fixed list of riders for its whole length: the
/// ghost, which comes and goes, is not in it.
fn save_state(c: &mut Cpu) {
    without_ghost(c, &SAVE_STATE);
}

fn load_state(c: &mut Cpu) {
    let this = c.g[A0][0] as u32;
    if GHOST.load(Ordering::Relaxed) != 0 {
        // Not shown while a replay plays; the next live tick brings it back.
        show(c, this, false);
    }
    without_ghost(c, &LOAD_STATE);
}

fn without_ghost(c: &mut Cpu, prev: &Prev) {
    let this = c.g[A0][0] as u32;
    let ghost = GHOST.load(Ordering::Relaxed);
    let n = ai(c, this, |a| a.actors_allocated);
    if ghost == 0 || n != 1 {
        return prev.call(c);
    }
    c.object::<Ai>(this).actors_allocated = 0;
    prev.call(c);
    c.object::<Ai>(this).actors_allocated = n;
}

/// The ghost wears what the player wears: same parts, so same bones.
fn equipped_bolts(c: &mut Cpu) {
    let ghost = GHOST.load(Ordering::Relaxed);
    if ghost != 0 && c.g[A0][0] as u32 == ghost {
        c.g[A0][0] = MODEL.load(Ordering::Relaxed) as u64;
    }
    EQUIPPED.call(c);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_game_base::difftest::{DATA, GAME_GP, RA as BACK, fresh};
    use ssx3_game_base::race::rider_handler::RIDER_HANDLER_STATE;
    use ssx3_game_base::vbase::set_vbase;
    use std::cell::Cell;
    use std::sync::MutexGuard;

    const AI: u32 = DATA + 0x1000;
    const PLAYER: u32 = DATA + 0x2000;
    const ACTOR: u32 = DATA + 0x2100;
    const RIDER: u32 = DATA + 0x3000;
    const GHOST_RIDER: u32 = DATA + 0x5000;
    const HANDLER: u32 = DATA + 0x7000;
    const MODELS: [u32; 2] = [DATA + 0x8000, DATA + 0x8200];
    const BONES: [u32; 2] = [DATA + 0x9000, DATA + 0x9100];
    const PARTS: [u32; 2] = [DATA + 0xa000, DATA + 0xa100];
    const DELAY: u32 = 60;

    /// The module's state is the process's.
    fn alone() -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn pose(x: f32) -> Pose {
        Pose {
            position: [x, 0.0, 0.0, 1.0],
            rotation: [0.0; 4],
            root: [[0.0; 4]; 4],
            matrix: [[0.0; 4]; 4],
            bones: vec![[x.to_bits(); 8]; 2],
        }
    }

    #[test]
    fn the_trail_gives_the_pose_of_delay_ticks_ago() {
        let mut t = Trail::default();
        for i in 0..10 {
            assert_eq!(t.due(4).is_some(), i >= 4);
            t.push(pose(i as f32), 4);
        }
        assert_eq!(t.due(4), Some(&pose(6.0)), "the tick to come is the 10th");
        t.push(pose(10.0), 2);
        assert_eq!(t.due(2), Some(&pose(9.0)), "a shorter delay acts at once");
    }

    #[test]
    fn a_jump_or_a_bad_position_starts_the_trail_afresh() {
        for far in [1000.0, f32::NAN] {
            let mut t = Trail::default();
            (0..5).for_each(|_| t.push(pose(0.0), 4));
            t.push(pose(far), 4);
            assert!(t.due(4).is_none());
            assert_eq!(t.0.len(), 1);
        }
    }

    /// Free ride with a loaded player at `x` and a loaded ghost.
    fn machine() -> Box<Cpu> {
        let mut c = fresh();
        c.g[GP][0] = GAME_GP as u64;
        c.bus.write8(GAME_MODE, FREE_RIDE);
        {
            let a = c.object::<Ai>(AI);
            (a.players_allocated, a.players[0]) = (1, PLAYER);
            (a.actors_allocated, a.actors[0]) = (1, ACTOR);
            a.riders_allocated = 2;
            (a.riders[0], a.riders[1]) = (RIDER, GHOST_RIDER);
        }
        set_vbase(&mut c, PLAYER + CONTROLLER_RIDER, RIDER);
        set_vbase(&mut c, ACTOR + CONTROLLER_RIDER, GHOST_RIDER);
        for (i, r) in [RIDER, GHOST_RIDER].into_iter().enumerate() {
            c.note_block(BONES[i], 0x40);
            c.note_block(PARTS[i], 0x58);
            c.bus.write32(MODELS[i] + 8, 1);
            c.bus.write32(MODELS[i] + 0xc, PARTS[i]);
            c.bus.write32(MODELS[i] + 0x10, 2);
            c.bus.write32(MODELS[i] + 0x2c, BONES[i]);
            c.bus.write32(PARTS[i] + 0x44, 2);
            with_rider(&mut c, r, |x| {
                x.load_step = LOADED;
                x.anim_model = MODELS[i];
                x.rider_handler = HANDLER;
            });
        }
        c.bus.write32(HANDLER + RIDER_HANDLER_STATE, MAIN_STATIC);
        c.bus.write32(HANDLER + RIDER_HANDLER_STATE + 4, SUB_VOID);
        assert_eq!(gcall(&mut c, GET_MAIN_STATE, [RIDER]).ok(), Some(3));
        assert_eq!(gcall(&mut c, GET_SUB_STATE, [RIDER]).ok(), Some(13));
        put(State {
            ghost: Some(Ghost {
                controller: ACTOR,
                rider: GHOST_RIDER,
                fits: None,
                leaving: false,
            }),
            ..State::default()
        });
        c
    }

    fn enter(c: &mut Cpu, addr: u32, a0: u32, f: fn(&mut Cpu)) {
        c.g[A0][0] = a0 as u64;
        c.g[RA][0] = BACK as u64;
        c.pc = addr;
        f(c);
        assert_eq!(c.pc, BACK, "returns to the caller");
    }

    /// Stands for the game's tick: the player goes 10 units on.
    fn moves_the_player(c: &mut Cpu) {
        assert_eq!(c.g[A0][0] as u32, AI, "the argument is kept");
        let x = with_rider(c, RIDER, |r| {
            r.position[0] += 10.0;
            r.position[0]
        });
        for i in 0..2 {
            set_skel_bone(c, MODELS[0], i, [x.to_bits() + i; 8]);
        }
        c.pc = c.g[RA][0] as u32;
    }

    fn tick(c: &mut Cpu) {
        UPDATE.set_for_host(moves_the_player);
        enter(c, AI_UPDATE, AI, |c| update(c, Some(1)));
    }

    fn shown(c: &mut Cpu) -> bool {
        ai(c, AI, |a| a.computer_actors_active) != 0
    }

    #[test]
    fn the_ghost_follows_with_the_delay_then_waits_after_a_cutscene() {
        let _one = alone();
        let mut c = machine();
        for _ in 0..DELAY {
            tick(&mut c);
            assert!(!shown(&mut c), "nothing to replay yet");
        }
        for _ in 0..5 {
            tick(&mut c);
        }
        assert!(shown(&mut c));
        let x = read_rider(&mut c, RIDER, |r| r.position[0]);
        let g = read_rider(&mut c, GHOST_RIDER, |r| (r.position[0], r.is_in_nis));
        assert_eq!(g, (x - 10.0 * DELAY as f32, 1));
        assert_eq!(
            skel_bone(&mut c, MODELS[1], 1),
            Some([g.0.to_bits() + 1; 8]),
            "the bones of the same tick"
        );
        with_rider(&mut c, RIDER, |r| r.is_in_nis = 1);
        tick(&mut c);
        assert!(!shown(&mut c), "hidden during a cutscene");
        with_rider(&mut c, RIDER, |r| r.is_in_nis = 0);
        tick(&mut c);
        assert!(!shown(&mut c), "the trail starts again");
    }

    #[test]
    fn a_ghost_with_other_bones_stays_hidden() {
        let _one = alone();
        let mut c = machine();
        c.bus.write32(PARTS[1] + 0x44, 1);
        (0..DELAY + 5).for_each(|_| tick(&mut c));
        assert!(!shown(&mut c));
        assert_eq!(read_rider(&mut c, GHOST_RIDER, |r| r.position[0]), 0.0);
    }

    #[test]
    fn switched_off_the_ghost_gives_its_render_slot_back_first() {
        let _one = alone();
        let mut c = machine();
        c.object::<Ai>(AI).computer_actors_active = 1;
        UPDATE.set_for_host(moves_the_player);
        enter(&mut c, AI_UPDATE, AI, |c| update(c, None));
        assert!(!shown(&mut c), "no longer drawn");
        assert!(take().ghost.is_some_and(|g| g.leaving), "not freed yet");
    }

    thread_local! {
        static SEEN: Cell<(i32, u32)> = const { Cell::new((0, 0)) };
    }

    fn looks(c: &mut Cpu) {
        let a0 = c.g[A0][0] as u32;
        let n = if a0 == AI {
            ai(c, AI, |a| a.actors_allocated)
        } else {
            -1
        };
        SEEN.with(|s| s.set((n, a0)));
        c.pc = c.g[RA][0] as u32;
    }

    #[test]
    fn the_replay_never_sees_the_ghost_but_sees_the_game_s_actors() {
        let _one = alone();
        SAVE_STATE.set_for_host(looks);
        LOAD_STATE.set_for_host(looks);
        let mut c = machine();
        for (addr, f) in [
            (AI_SAVE_STATE, save_state as fn(&mut Cpu)),
            (AI_LOAD_STATE, load_state),
        ] {
            enter(&mut c, addr, AI, f);
            assert_eq!(SEEN.get().0, 0);
            assert_eq!(ai(&mut c, AI, |a| a.actors_allocated), 1, "put back");
        }
        put(State::default());
        enter(&mut c, AI_SAVE_STATE, AI, save_state);
        assert_eq!(SEEN.get().0, 1);
    }

    #[test]
    fn only_the_ghost_wears_the_player_s_outfit() {
        let _one = alone();
        EQUIPPED.set_for_host(looks);
        let mut c = machine();
        MODEL.store(RIDER, Ordering::Relaxed);
        for (rider, wears) in [(GHOST_RIDER, RIDER), (RIDER, RIDER), (0x1234, 0x1234)] {
            enter(&mut c, GET_EQUIPPED_BOLTS, rider, equipped_bolts);
            assert_eq!(SEEN.get().1, wears);
        }
    }

    #[test]
    fn an_event_finds_the_ghost_s_place_free() {
        let _one = alone();
        SETUP_COMPUTERS.set_for_host(looks);
        let mut c = machine();
        // Every virtual method of the riders stands on one that only answers.
        let vtable = DATA + 0xb000;
        for slot in 0..0x20 {
            c.bus.write16(vtable + 8 * slot, 0u16.wrapping_sub(0x6c0));
            c.bus.write32(vtable + 8 * slot + 4, GET_MAIN_STATE);
        }
        c.bus.write32(RIDER + 0x6c0, vtable);
        c.bus.write32(GHOST_RIDER + 0x6c0, vtable);
        enter(&mut c, AI_SETUP_COMPUTER_RIDERS, AI, setup_computers);
        assert_eq!(SEEN.get(), (0, AI), "removed before the computer riders");
        assert_eq!(ai(&mut c, AI, |a| a.riders_allocated), 1);
        assert!(take().ghost.is_none());
    }
}
