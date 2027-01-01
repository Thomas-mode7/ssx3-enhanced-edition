// SPDX-License-Identifier: MIT
//! Backgrounds and panoramas: fog, level of detail and far plane.
//!
//! What the game really has, and where each setting acts:
//!
//! - **Fog** is a pass over the finished image (a ramp over depth,
//!   `packetless/fog.rs`), not a shader uniform. Its start, end and density
//!   come each frame from the world painter's getters: those are scaled.
//! - **Terrain** patches take one of three tessellations by distance, fitted
//!   between two distances of the patch manager: those are scaled. The
//!   manager's lists are short (50 fine, 220 medium, 75 mixed) and drop what
//!   does not fit, which would leave holes: a patch without room falls back
//!   to a coarser list, and [`Governor`] lowers the factor until all fits.
//! - **Riders** have three models by apparent size: the size is scaled.
//! - **Trees, rocks and buildings** have no distance level of detail in the
//!   game; they only end with the far plane.
//! - **Far plane**: the camera's, after the game has computed it. The world
//!   streamer keeps the original distance (its memory is sized for it). The
//!   lists of what is in view are short too: `view_limit.rs` gathers for a
//!   nearer plane when they would overflow.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev, reg};
use ssx3_game_base::race::camera::GameCamera;

use super::config::{self, DISTANCE_RANGE, FOG_RANGE, GraphicsEnv, ModsConfig};
use super::{HookPoint, Module, Status, at, view_limit};

const FOG_DENSITY: u32 = 0x002e_e9c0;
const FOG_NEAR: u32 = 0x002e_ea08;
const FOG_FAR: u32 = 0x002e_ea50;
const COMPUTE_VIEW: u32 = 0x0015_e668;
const UPDATE_STREAM_VIEW: u32 = 0x0015_ec98;
const GATHER_VISIBLE: u32 = 0x0022_add8;
const RIDER_LOD: u32 = 0x0012_1f30;
const LOD_NEAR_DIST: u32 = 0x0039_4bd0;
const LOD_FAR_DIST: u32 = 0x0039_4bd8;
const QUEUE_PATCH: u32 = 0x0038_b190;

const POINTS: &[HookPoint] = &[
    at(FOG_DENSITY, "WorldPainter_GetFog08"),
    at(FOG_NEAR, "WorldPainter_GetFog10"),
    at(FOG_FAR, "WorldPainter_GetFog18"),
    at(COMPUTE_VIEW, "GameCamera_ComputeView"),
    at(UPDATE_STREAM_VIEW, "GameCamera_UpdateStreamView"),
    at(GATHER_VISIBLE, "Nash_GatherVisible"),
    at(RIDER_LOD, "Rider_ComputeLOD"),
    at(LOD_NEAR_DIST, "PS2BezierMan_GetLodNearDist"),
    at(LOD_FAR_DIST, "PS2BezierMan_GetLodFarDist"),
    at(QUEUE_PATCH, "PS2BezierMan_v22"),
];

pub const MODULE: Module = Module {
    title: "Panoramas",
    summary: "Brouillard, niveau de détail et distance d'affichage.",
    status: Status::Active,
    points: POINTS,
    install,
    ui,
};

/// The factor "Force LOD 0" asks for: past any distance the game draws.
const FORCED: f32 = 20.0;

impl GraphicsEnv {
    /// "Preset PS2 Origine".
    pub fn ps2() -> Self {
        Self::default()
    }

    /// "Preset PS5 Panorama HD". The fog's end moves with its start: left in
    /// place it would hide everything the far plane gains.
    pub fn ps5() -> Self {
        GraphicsEnv {
            fog_start: 4.0,
            fog_end: 4.0,
            lod_distance_multiplier: 6.0,
            z_far_multiplier: 4.0,
            ..Self::default()
        }
    }

    /// The factor on the camera's far plane.
    fn z_far(&self) -> f32 {
        if self.z_far_follows_fog {
            self.z_far_multiplier.max(self.fog_end)
        } else {
            self.z_far_multiplier
        }
    }

    fn lod(&self) -> f32 {
        if self.force_lod0 {
            FORCED
        } else {
            self.lod_distance_multiplier
        }
    }
}

/// The settings a hook works with, `None` when `neutral` says that they
/// change nothing (the game's own path then runs alone).
fn setting(f: impl Fn(&GraphicsEnv) -> f32) -> Option<f32> {
    config::active(|c| f(&c.graphics_env)).filter(|k| *k != 1.0)
}

/// Scale a distance. One behind the camera moves nearer to it: "further"
/// always means less fog.
fn scale_distance(d: f32, k: f32) -> f32 {
    if d < 0.0 { d / k } else { d * k }
}

fn arg(c: &Cpu, n: usize) -> u32 {
    c.g[reg::A0 + n][0] as u32
}

/// Run what was in the slot; false when the call has not returned to the
/// caller (the game left the function some other way): nothing to change.
fn returned(c: &mut Cpu, prev: &Prev) -> bool {
    let ra = c.g[reg::RA][0] as u32;
    prev.call(c);
    c.pc == ra
}

/// A getter hook: the float it returns, through `f`.
fn change_result(c: &mut Cpu, prev: &Prev, f: impl FnOnce(f32) -> f32) {
    if returned(c, prev) {
        c.f[0] = f(f32::from_bits(c.f[0])).to_bits();
    }
}

static PREV_DENSITY: Prev = Prev::new();
static PREV_NEAR: Prev = Prev::new();
static PREV_FAR: Prev = Prev::new();

fn fog_density(c: &mut Cpu) {
    let k = setting(|g| g.fog_density).unwrap_or(1.0);
    change_result(c, &PREV_DENSITY, |v| v * k);
}

fn fog_near(c: &mut Cpu) {
    let k = setting(|g| g.fog_start).unwrap_or(1.0);
    change_result(c, &PREV_NEAR, |v| scale_distance(v, k));
}

fn fog_far(c: &mut Cpu) {
    let k = setting(|g| g.fog_end).unwrap_or(1.0);
    change_result(c, &PREV_FAR, |v| scale_distance(v, k));
}

static PREV_VIEW: Prev = Prev::new();
static PREV_STREAM: Prev = Prev::new();

/// Per camera changed: its address, the far plane set here and the game's.
static FAR_PLANES: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());

fn compute_view(c: &mut Cpu) {
    let camera = arg(c, 0);
    let factor = setting(GraphicsEnv::z_far).filter(|_| !UNKNOWN_VIEW.load(Ordering::Relaxed));
    let done = returned(c, &PREV_VIEW);
    let mut planes = FAR_PLANES.lock().unwrap_or_else(|e| e.into_inner());
    planes.retain(|p| p.0 != camera);
    if let (true, Some(k)) = (done, factor) {
        // The game computes the plane anew each time: no build-up.
        let g = c.object::<GameCamera>(camera);
        let own = g.far;
        g.far = (f32::from_bits(own) * k).to_bits();
        planes.push((camera, g.far, own));
    }
}

fn update_stream_view(c: &mut Cpu) {
    let camera = arg(c, 0);
    let far = c.read_object::<GameCamera, _>(camera, |g| g.far);
    let own = FAR_PLANES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|p| p.0 == camera && p.1 == far)
        .map(|p| p.2);
    let Some(own) = own else {
        return PREV_STREAM.call(c);
    };
    c.object::<GameCamera>(camera).far = own;
    PREV_STREAM.call(c);
    c.object::<GameCamera>(camera).far = far;
}

static PREV_GATHER: Prev = Prev::new();

/// The far plane of a view wider than the game's (Free Solo's lenses): it
/// shows more, so its lists are watched too.
static WIDE_VIEW: Mutex<Option<u32>> = Mutex::new(None);
/// The nearest its far plane comes to fit in them, as a share of its own.
const WIDE_FLOOR: f32 = 0.05;

fn wide_view() -> Option<u32> {
    *WIDE_VIEW.lock().unwrap_or_else(|e| e.into_inner())
}

/// A wide view with this far plane is about to be drawn (`None`: no more).
/// False when its lists cannot be watched: it must stay the game's.
pub(super) fn set_wide_view(far: Option<u32>) -> bool {
    let far = far.filter(|_| !UNKNOWN_VIEW.load(Ordering::Relaxed));
    *WIDE_VIEW.lock().unwrap_or_else(|e| e.into_inner()) = far;
    far.is_some()
}

/// Set when the view's matrix was not the expected one while too much was in
/// view: the far plane then stays the game's for the rest of the run.
static UNKNOWN_VIEW: AtomicBool = AtomicBool::new(false);

/// The factor asked for and the one that fitted, per view.
static REACH: Mutex<[(f32, f32); 4]> = Mutex::new([(1.0, 1.0); 4]);

/// `gp - 0x854`: the graphics manager. In it: the world-to-clip matrix (valid
/// here, the game has just used it), the far plane, the view's number and the
/// views, 0x230 bytes each, with their near plane.
const GRAPHICS: u32 = 0x854;
const WORLD_TO_CLIP: u32 = 0x58a0;
const VIEW_FAR: u32 = 0x590c;
const VIEW: u32 = 0x10dc;
const VIEW_NEAR: u32 = 0x6d30;
const VIEW_SIZE: u32 = 0x230;
/// The counts of the lists of the visible set.
const VISIBLE_COUNTS: [u32; 10] = [
    0x94, 0x1098, 0x209c, 0x40a0, 0x50a8, 0x70ac, 0x78b4, 0x7abc, 0x7bc0, 0x7fc4,
];

/// The game gathers what is in view: for a nearer far plane when the one asked
/// for shows more than its lists hold.
fn gather_visible(c: &mut Cpu) {
    let gfx = c
        .bus
        .read32((c.g[reg::GP][0] as u32).wrapping_sub(GRAPHICS));
    let far = c.bus.read32(gfx.wrapping_add(VIEW_FAR));
    let own = FAR_PLANES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|p| p.1 == far && p.1 != p.2)
        .map(|p| f32::from_bits(p.2));
    let wide = wide_view() == Some(far);
    if own.is_none() && !wide {
        return PREV_GATHER.call(c);
    }
    let far = f32::from_bits(far);
    let own = own.unwrap_or(far) * if wide { WIDE_FLOOR } else { 1.0 };
    let view = c.bus.read32(gfx.wrapping_add(VIEW));
    let near = gfx.wrapping_add(VIEW_NEAR + VIEW_SIZE.wrapping_mul(view));
    let near = f32::from_bits(c.bus.read32(near));
    let word = |row: usize, k: usize| gfx.wrapping_add(WORLD_TO_CLIP + (16 * row + 4 * k) as u32);
    let m: view_limit::Matrix = std::array::from_fn(|row| {
        std::array::from_fn(|k| f32::from_bits(c.bus.read32(word(row, k))))
    });
    let (roots, wanted) = (arg(c, 1), far / own);
    let mut reach = REACH.lock().unwrap_or_else(|e| e.into_inner());
    let slot = &mut reach[view as usize % 4];
    // A new wish is tried whole at once (the overlay shows a few frames only).
    let same = (slot.0 - wanted).abs() < 1e-3 * wanted;
    let last = if same { slot.1 } else { wanted };
    let Some((nearer, k)) = view_limit::fit(c, roots, &m, [near, own, far], last) else {
        drop(reach);
        if view_limit::fits(c, roots, &m) {
            return PREV_GATHER.call(c);
        }
        // Nothing to bring nearer: one image without the world rather than an
        // overflow.
        eprintln!("[mods] unknown view matrix: the far plane stays the game's");
        UNKNOWN_VIEW.store(true, Ordering::Relaxed);
        let set = arg(c, 0);
        for at in VISIBLE_COUNTS {
            c.bus.write32(set.wrapping_add(at), 0);
        }
        c.g[reg::V0][0] = c.g[reg::A0][0];
        c.pc = c.g[reg::RA][0] as u32;
        return;
    };
    *slot = (wanted, k);
    drop(reach);
    for row in 0..4 {
        c.bus.write32(word(row, 2), nearer[row][2].to_bits());
    }
    PREV_GATHER.call(c);
    for row in 0..4 {
        c.bus.write32(word(row, 2), m[row][2].to_bits());
    }
}

static PREV_RIDER: Prev = Prev::new();

/// `gp - 0x78c4`: the factor of a rider's apparent size (the levels change
/// at 6 and 10).
const RIDER_SCALE: u32 = 0x78c4;

fn rider_lod(c: &mut Cpu) {
    let Some(k) = setting(GraphicsEnv::lod) else {
        return PREV_RIDER.call(c);
    };
    let at = (c.g[reg::GP][0] as u32).wrapping_sub(RIDER_SCALE);
    let own = c.bus.read32(at);
    c.bus.write32(at, (f32::from_bits(own) / k).to_bits());
    PREV_RIDER.call(c);
    c.bus.write32(at, own);
}

/// The patch manager's lists: tessellation, offset of the count, capacity.
/// The last one takes the patches whose edges differ.
const LISTS: [(u8, u32, u32); 4] = [
    (4, 0x458, 900),
    (6, 0x3c9c, 220),
    (8, 0x4a60, 50),
    (0, 0x4d84, 75),
];

/// The list the game puts a patch in, by its four edges.
fn list_of(edges: [u8; 4]) -> Option<usize> {
    if edges.iter().all(|e| *e == edges[0]) {
        LISTS[..3].iter().position(|l| l.0 == edges[0])
    } else {
        Some(3)
    }
}

/// The edges to queue a patch with instead when its list is full: the finest
/// whole level below its own that has room, else any that has.
fn fallback(edges: [u8; 4], counts: [u32; 4]) -> Option<[u8; 4]> {
    let room = |i: usize| counts[i] < LISTS[i].2;
    let own = list_of(edges)?;
    if room(own) {
        return None;
    }
    let below = if own == 3 { 2 } else { own };
    let list = (0..below)
        .rev()
        .find(|i| room(*i))
        .or_else(|| (0..3).find(|i| room(*i)))?;
    Some([LISTS[list].0; 4])
}

/// Finds the largest terrain factor, up to the one asked for, whose patches
/// fit in the lists.
struct Governor {
    factor: f32,
    /// The fullest list of the pass, 0 to 1.
    fill: f32,
    overflow: bool,
}

impl Governor {
    const fn new() -> Self {
        Governor {
            factor: 1.0,
            fill: 0.0,
            overflow: false,
        }
    }

    /// Start a pass: the factor to use, from how the last one went.
    fn next(&mut self, wanted: f32) -> f32 {
        if self.overflow {
            self.factor *= 0.85;
        } else if self.fill < 0.8 {
            self.factor *= 1.05;
        }
        self.factor = self.factor.clamp(1.0, wanted.max(1.0));
        self.fill = 0.0;
        self.overflow = false;
        self.factor
    }

    fn queued(&mut self, counts: [u32; 4], overflow: bool) {
        // (The coarse list is what a lower factor fills: not a limit.)
        for i in 1..4 {
            self.fill = self.fill.max(counts[i] as f32 / LISTS[i].2 as f32);
        }
        self.overflow |= overflow;
    }
}

static GOVERNOR: Mutex<Governor> = Mutex::new(Governor::new());

fn governor<R>(f: impl FnOnce(&mut Governor) -> R) -> R {
    f(&mut GOVERNOR.lock().unwrap_or_else(|e| e.into_inner()))
}

static PREV_LOD_NEAR: Prev = Prev::new();
static PREV_LOD_FAR: Prev = Prev::new();
static PREV_QUEUE: Prev = Prev::new();

/// The game asks for the near distance, then the far one, as a pass begins.
fn lod_near_dist(c: &mut Cpu) {
    let k = setting(GraphicsEnv::lod).map_or(1.0, |k| governor(|g| g.next(k)));
    change_result(c, &PREV_LOD_NEAR, |v| v * k);
}

fn lod_far_dist(c: &mut Cpu) {
    let k = setting(GraphicsEnv::lod).map_or(1.0, |_| governor(|g| g.factor));
    change_result(c, &PREV_LOD_FAR, |v| v * k);
}

fn queue_patch(c: &mut Cpu) {
    if setting(GraphicsEnv::lod).is_none() && wide_view().is_none() {
        return PREV_QUEUE.call(c);
    }
    let (manager, types) = (arg(c, 0), arg(c, 2));
    let counts = LISTS.map(|l| c.bus.read32(manager.wrapping_add(l.1)));
    let edge = |i: u32| types.wrapping_add(i);
    let edges = [0, 1, 2, 3].map(|i| c.bus.read8(edge(i)));
    let other = fallback(edges, counts);
    governor(|g| g.queued(counts, other.is_some()));
    let Some(other) = other else {
        return PREV_QUEUE.call(c);
    };
    for i in 0..4 {
        c.bus.write8(edge(i), other[i as usize]);
    }
    PREV_QUEUE.call(c);
    for i in 0..4 {
        c.bus.write8(edge(i), edges[i as usize]);
    }
}

fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(FOG_DENSITY, fog_density, &PREV_DENSITY)?;
    h.chain(FOG_NEAR, fog_near, &PREV_NEAR)?;
    h.chain(FOG_FAR, fog_far, &PREV_FAR)?;
    h.chain(COMPUTE_VIEW, compute_view, &PREV_VIEW)?;
    h.chain(UPDATE_STREAM_VIEW, update_stream_view, &PREV_STREAM)?;
    h.chain(GATHER_VISIBLE, gather_visible, &PREV_GATHER)?;
    h.chain(RIDER_LOD, rider_lod, &PREV_RIDER)?;
    h.chain(LOD_NEAR_DIST, lod_near_dist, &PREV_LOD_NEAR)?;
    h.chain(LOD_FAR_DIST, lod_far_dist, &PREV_LOD_FAR)?;
    h.chain(QUEUE_PATCH, queue_patch, &PREV_QUEUE)
}

fn ui(ui: &mut egui::Ui, c: &mut ModsConfig) {
    let g = &mut c.graphics_env;
    ui.horizontal(|ui| {
        for (name, preset) in [
            ("Preset PS2 Origine", GraphicsEnv::ps2()),
            ("Preset PS5 Panorama HD", GraphicsEnv::ps5()),
        ] {
            if ui
                .add(egui::Button::selectable(*g == preset, name))
                .clicked()
            {
                *g = preset;
            }
        }
    });
    ui.add_space(4.0);
    let slider = |ui: &mut egui::Ui, v: &mut f32, range, text: &str| {
        ui.add(
            egui::Slider::new(v, range)
                .step_by(0.1)
                .fixed_decimals(1)
                .suffix("x")
                .text(text),
        );
    };
    ui.strong("Brouillard");
    slider(ui, &mut g.fog_start, FOG_RANGE, "Début");
    slider(ui, &mut g.fog_end, FOG_RANGE, "Fin");
    slider(ui, &mut g.fog_density, FOG_RANGE, "Densité");
    ui.add_space(2.0);
    ui.strong("Niveau de détail (terrain et riders)");
    ui.add_enabled_ui(!g.force_lod0, |ui| {
        slider(
            ui,
            &mut g.lod_distance_multiplier,
            DISTANCE_RANGE,
            "Distance LOD",
        );
    });
    ui.checkbox(&mut g.force_lod0, "Forcer le LOD 0");
    ui.add_space(2.0);
    ui.strong("Plan de coupe lointain");
    slider(ui, &mut g.z_far_multiplier, DISTANCE_RANGE, "z_far");
    ui.checkbox(&mut g.z_far_follows_fog, "Suivre le recul du brouillard");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_match_the_specification() {
        let (ps2, ps5) = (GraphicsEnv::ps2(), GraphicsEnv::ps5());
        assert_eq!((ps2.z_far(), ps2.lod(), ps2.fog_start), (1.0, 1.0, 1.0));
        assert_eq!((ps5.z_far(), ps5.lod(), ps5.fog_start), (4.0, 6.0, 4.0));
    }

    #[test]
    fn the_far_plane_follows_the_fog_only_when_asked() {
        let mut g = GraphicsEnv {
            fog_end: 3.0,
            ..GraphicsEnv::default()
        };
        assert_eq!(g.z_far(), 3.0);
        g.z_far_follows_fog = false;
        assert_eq!(g.z_far(), 1.0);
    }

    #[test]
    fn further_always_means_less_fog() {
        assert_eq!(scale_distance(100.0, 4.0), 400.0);
        assert_eq!(scale_distance(-100.0, 4.0), -25.0);
    }

    #[test]
    fn a_patch_without_room_is_drawn_coarser_never_dropped() {
        assert_eq!(fallback([8; 4], [0, 0, 49, 0]), None);
        assert_eq!(fallback([8; 4], [0, 0, 50, 0]), Some([6; 4]));
        assert_eq!(fallback([8; 4], [0, 220, 50, 0]), Some([4; 4]));
        assert_eq!(fallback([8, 6, 8, 6], [0, 0, 0, 75]), Some([6; 4]));
        // The coarse list full: a finer one takes the patch.
        assert_eq!(fallback([4; 4], [900, 0, 0, 0]), Some([6; 4]));
        assert_eq!(fallback([4; 4], [900, 220, 50, 75]), None);
    }

    /// The hook as a whole: the game's gathering gets a view that fits, and the
    /// matrix the image is drawn with is as before afterwards.
    #[test]
    fn the_game_gathers_only_what_fits() {
        use crate::mods::view_limit::tests::{NEAR, OWN, ROOTS, view, world};
        use ssx3_game_base::difftest::{DATA, GAME_GP};
        const GFX: u32 = DATA + 0x800_000;
        static GATHERED: AtomicBool = AtomicBool::new(false);
        fn read(c: &mut Cpu) -> view_limit::Matrix {
            std::array::from_fn(|row| {
                std::array::from_fn(|k| {
                    let at = GFX + WORLD_TO_CLIP + (16 * row + 4 * k) as u32;
                    f32::from_bits(c.bus.read32(at))
                })
            })
        }
        fn game(c: &mut Cpu) {
            let m = read(c);
            assert!(view_limit::fits(c, ROOTS, &m));
            GATHERED.store(true, Ordering::Relaxed);
        }
        PREV_GATHER.set_for_host(game);
        let mut c = world(13);
        let far = OWN * 10.0;
        c.g[reg::GP][0] = GAME_GP as u64;
        c.g[reg::A0 + 1][0] = ROOTS as u64;
        c.bus.write32(GAME_GP - GRAPHICS, GFX);
        c.bus.write32(GFX + VIEW_FAR, far.to_bits());
        c.bus.write32(GFX + VIEW_NEAR, NEAR.to_bits());
        for (row, words) in view(far).iter().enumerate() {
            for (k, v) in words.iter().enumerate() {
                let at = GFX + WORLD_TO_CLIP + (16 * row + 4 * k) as u32;
                c.bus.write32(at, v.to_bits());
            }
        }
        FAR_PLANES
            .lock()
            .unwrap()
            .push((0x10, far.to_bits(), OWN.to_bits()));
        assert!(!view_limit::fits(&mut c, ROOTS, &view(far)));
        gather_visible(&mut c);
        assert!(GATHERED.swap(false, Ordering::Relaxed));
        assert_eq!(read(&mut c), view(far));

        // The same for a view that is only wider: its own far plane gives way.
        FAR_PLANES.lock().unwrap().clear();
        assert!(set_wide_view(Some(far.to_bits())));
        gather_visible(&mut c);
        set_wide_view(None);
        assert!(GATHERED.load(Ordering::Relaxed));
        assert_eq!(read(&mut c), view(far));
    }

    /// A scene whose fine patches grow with the square of the factor: the
    /// governor settles where they fit, and goes up to the wish when they do.
    #[test]
    fn the_governor_settles_below_the_limit() {
        let run = |base: f32, wanted: f32| {
            let mut g = Governor::new();
            for _ in 0..300 {
                let n = (base * g.factor * g.factor) as u32;
                g.queued([0, 0, n.min(50), 0], n > 50);
                g.next(wanted);
            }
            g.factor
        };
        let f = run(10.0, 6.0);
        assert!((1.6..2.4).contains(&f), "{f}");
        assert_eq!(run(1.0, 6.0), 6.0);
        assert_eq!(run(200.0, 6.0), 1.0);
    }
}
