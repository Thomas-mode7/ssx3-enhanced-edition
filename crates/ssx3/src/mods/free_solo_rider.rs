// SPDX-License-Identifier: MIT
//! Free Solo: the player's rider. Spins and flips at their own speed, and a
//! head that is not drawn while the camera is in it. Both act for the length
//! of one call of the game's and put back what they changed.
//! Details: `docs/mods/free-solo.md`.

use std::sync::Mutex;

use ssx3_engine::ssx3_plugin::reg::{A0, GP};
use ssx3_engine::ssx3_plugin::{Cpu, HookError, Hooks, Prev};
use ssx3_game_animation::animmodel::{BoneMatrix, MODEL_SKEL_SCALED, set_skel_matrix, skel_matrix};
use ssx3_game_base::anim_model::{ModelPart, read_model, read_record};
use ssx3_game_base::race::air_predictor::read_air_predictor;
use ssx3_game_base::race::read_rider;
use ssx3_game_base::race::rider_handler::read_spin_control;
use ssx3_game_base::vbase::vbase;

use super::free_solo::lock;
use super::{HookPoint, at};

const SPIN_INPUT: u32 = 0x0013_3308;
const MODEL_RENDER: u32 = 0x0031_0640;

pub const POINTS: [HookPoint; 2] = [
    at(SPIN_INPUT, "RiderSpinSub_HandleInput"),
    at(MODEL_RENDER, "RiderModel_Render"),
];

pub fn install(h: &mut Hooks<'_>) -> Result<(), HookError> {
    h.chain(SPIN_INPUT, spin_input, &PREV_SPIN)?;
    h.chain(MODEL_RENDER, model_render, &PREV_RENDER)
}

/// The rider these act on, set once a frame.
#[derive(Clone, Copy)]
pub struct Player {
    pub rider: u32,
    /// Spins and flips, as a share of the game's speed.
    pub spins: f32,
    /// The camera is in the head.
    pub headless: bool,
}

static PLAYER: Mutex<Option<Player>> = Mutex::new(None);

pub fn frame(player: Option<Player>) {
    *lock(&PLAYER) = player;
}

// --- Spins and flips. ---

static PREV_SPIN: Prev = Prev::new();

/// The spin control's rider (a virtual base).
const SPIN_RIDER: u32 = 0x58;
/// From `gp`: the length of a step (s) the game turns the spin and the flip
/// by, which nothing else reads.
const STEPS: [u32; 2] = [0x7458, 0x744c];
/// The turn under way is over by this share of the flight left.
const IN_TIME: f32 = 0.8;

fn spin_input(c: &mut Cpu) {
    let this = c.g[A0][0] as u32;
    let player = *lock(&PLAYER);
    let Some(p) = player.filter(|p| p.spins != 1.0) else {
        return PREV_SPIN.call(c);
    };
    if vbase(c, this + SPIN_RIDER) != p.rider {
        return PREV_SPIN.call(c);
    }
    let share = spin_share(c, this, &p);
    let gp = c.g[GP][0] as u32;
    let steps = STEPS.map(|at| gp.wrapping_sub(at));
    let own = steps.map(|at| c.bus.read32(at));
    for (at, step) in steps.iter().zip(own) {
        let slow = f32::from_bits(step) * share;
        c.bus.write32(*at, slow.to_bits());
    }
    PREV_SPIN.call(c);
    for (at, step) in steps.iter().zip(own) {
        c.bus.write32(*at, step);
    }
}

/// How fast to turn now: as chosen, or up to the game's own speed when the
/// turn under way would not be over at the landing.
fn spin_share(c: &mut Cpu, this: u32, p: &Player) -> f32 {
    let left = read_spin_control(c, this, |s| {
        [s.des_spin - s.cur_spin, s.des_flip - s.cur_flip].map(f32::abs)
    });
    let (rates, predictor) = read_rider(c, p.rider, |r| {
        ([r.spin_rate, r.flip_rate].map(f32::abs), r.air_predictor)
    });
    if predictor == 0 {
        return p.spins;
    }
    let flight = read_air_predictor(c, predictor, |a| {
        // (1: it knows where the rider lands; 3: it stopped looking.)
        matches!(a.sim_state, 1 | 3).then_some(a.total_air_time - a.cur_air_time)
    });
    let Some(flight) = flight.filter(|t| t.is_finite()) else {
        return p.spins;
    };
    let needed = left
        .iter()
        .zip(rates)
        .filter(|(_, rate)| *rate > 0.0)
        .map(|(angle, rate)| angle / rate)
        .fold(0.0, f32::max);
    in_time(p.spins, needed, flight)
}

/// `needed`: the time the turn takes at the game's speed.
fn in_time(chosen: f32, needed: f32, flight: f32) -> f32 {
    let hurry = needed / (flight.max(1e-3) * IN_TIME);
    if hurry.is_finite() {
        chosen.max(hurry.min(1.0))
    } else {
        chosen
    }
}

// --- The head. ---

static PREV_RENDER: Prev = Prev::new();

/// Of a bone's record: its parent's number, below 0 for none.
const BONE_RECORD: u32 = 0x50;
const PARENT: u32 = 0x12;
/// More bones than any rider has.
const MOST_BONES: usize = 128;
/// The head is drawn this small, where it meets the neck: what is skinned to
/// both closes the neck.
const SHRUNK: f32 = 1e-3;

fn model_render(c: &mut Cpu) {
    let model = c.g[A0][0] as u32;
    let Some(p) = lock(&PLAYER).filter(|p| p.headless) else {
        return PREV_RENDER.call(c);
    };
    let (own, head) = read_rider(c, p.rider, |r| (r.anim_model, r.bone_head));
    let head = match u32::try_from(head) {
        Ok(h) if own == model && model != 0 => h,
        _ => return PREV_RENDER.call(c),
    };
    let Some(neck) = skel_matrix(c, model, MODEL_SKEL_SCALED, head) else {
        return PREV_RENDER.call(c);
    };
    let gone: Vec<(u32, BoneMatrix)> = carried(&parents(c, model), head)
        .into_iter()
        .filter_map(|b| Some((b, skel_matrix(c, model, MODEL_SKEL_SCALED, b)?)))
        .collect();
    let point = shrunk(&neck);
    for (bone, _) in &gone {
        set_skel_matrix(c, model, MODEL_SKEL_SCALED, *bone, point);
    }
    PREV_RENDER.call(c);
    for (bone, matrix) in gone {
        set_skel_matrix(c, model, MODEL_SKEL_SCALED, bone, matrix);
    }
}

fn shrunk(neck: &BoneMatrix) -> BoneMatrix {
    std::array::from_fn(|i| {
        if i < 12 {
            (f32::from_bits(neck[i]) * SHRUNK).to_bits()
        } else {
            neck[i]
        }
    })
}

/// The parent of each bone of the model.
fn parents(c: &mut Cpu, model: u32) -> Vec<i16> {
    let (bones, count, parts) = read_model(c, model, |m| (m.num_bones, m.num_parts, m.parts));
    let bones = (bones.max(0) as usize).min(MOST_BONES);
    let mut all = vec![-1; bones];
    for i in 0..count.max(0) as u32 {
        let part =
            read_record::<ModelPart, _>(c, parts, i, |p| (p.first_bone, p.num_bones, p.bone_names));
        let Some((first, n, names)) = part else {
            break;
        };
        for j in 0..n.clamp(0, MOST_BONES as i32) as u32 {
            let bone = first.max(0) as usize + j as usize;
            if let Some(parent) = all.get_mut(bone) {
                *parent = c.bus.read16(names + BONE_RECORD * j + PARENT) as i16;
            }
        }
    }
    all
}

/// The head and all it carries: hair, hat, goggles.
fn carried(parents: &[i16], head: u32) -> Vec<u32> {
    let on_head = |mut bone: usize| {
        // (As many steps as there are bones: a damaged list ends too.)
        for _ in 0..=parents.len() {
            if bone as u32 == head {
                return true;
            }
            match parents.get(bone).map(|p| usize::try_from(*p)) {
                Some(Ok(parent)) => bone = parent,
                _ => return false,
            }
        }
        false
    };
    let mut all: Vec<u32> = (0..parents.len())
        .filter(|b| on_head(*b))
        .map(|b| b as u32)
        .collect();
    if all.is_empty() {
        all.push(head);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssx3_engine::ssx3_plugin::reg::RA;
    use ssx3_game_base::difftest::{DATA, GAME_GP, RA as BACK, fresh};
    use ssx3_game_base::race::air_predictor::AirPredictor;
    use ssx3_game_base::race::rider::Rider;
    use ssx3_game_base::race::rider_handler::SpinControl;

    const RIDER: u32 = DATA + 0x8000;
    const SPIN: u32 = DATA + 0x1000;
    const PREDICTOR: u32 = DATA + 0x2000;

    #[test]
    fn a_turn_is_slow_unless_the_landing_comes_first() {
        assert_eq!(in_time(0.5, 0.4, 2.0), 0.5);
        assert_eq!(in_time(0.5, 0.0, 0.0), 0.5, "nothing to turn");
        assert!((in_time(0.5, 0.6, 1.0) - 0.75).abs() < 1e-6);
        assert_eq!(in_time(0.5, 0.6, 0.2), 1.0, "never past the game's");
        assert_eq!(in_time(0.5, 0.6, -1.0), 1.0);
        assert_eq!(in_time(0.5, f32::NAN, 1.0), 0.5);
    }

    /// (One test: the player is the process's.)
    #[test]
    fn only_the_players_spin_is_slowed_and_the_game_gets_its_steps_back() {
        static SAW: Mutex<[f32; 2]> = Mutex::new([0.0; 2]);
        fn turn(c: &mut Cpu) {
            *lock(&SAW) = STEPS.map(|at| f32::from_bits(c.bus.read32(GAME_GP - at)));
            c.pc = c.g[RA][0] as u32;
        }
        PREV_SPIN.set_for_host(turn);
        let step = 1.0f32 / 60.0;
        let spin = |player: Option<Player>, flight: f32| {
            let mut c = fresh();
            c.g[GP][0] = GAME_GP as u64;
            for at in STEPS {
                c.bus.write32(GAME_GP - at, step.to_bits());
            }
            c.bus.write32(SPIN + SPIN_RIDER, RIDER);
            c.object::<SpinControl>(SPIN).des_spin = 3.0;
            let r = c.object::<Rider>(RIDER);
            (r.spin_rate, r.air_predictor) = (6.0, PREDICTOR);
            let a = c.object::<AirPredictor>(PREDICTOR);
            (a.sim_state, a.total_air_time) = (1, flight);
            c.g[A0][0] = SPIN as u64;
            c.g[RA][0] = BACK as u64;
            frame(player);
            spin_input(&mut c);
            frame(None);
            for at in STEPS {
                assert_eq!(c.bus.read32(GAME_GP - at), step.to_bits());
            }
            let [s, f] = *lock(&SAW);
            assert_eq!(s, f);
            s / step
        };
        let player = |rider: u32| {
            Some(Player {
                rider,
                spins: 0.5,
                headless: false,
            })
        };
        assert!((spin(player(RIDER), 3.0) - 0.5).abs() < 1e-4);
        assert!((spin(player(RIDER), 0.5) - 1.0).abs() < 1e-4, "short jump");
        assert!((spin(player(RIDER + 0x100), 3.0) - 1.0).abs() < 1e-4);
        assert!((spin(None, 3.0) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn the_head_takes_along_what_it_carries_only() {
        // hips, spine, head, hair, hair's end, arm.
        let parents = [-1, 0, 1, 2, 3, 1];
        assert_eq!(carried(&parents, 2), [2, 3, 4]);
        assert_eq!(carried(&[1, 0], 5), [5], "a loop ends");
        let neck: BoneMatrix = std::array::from_fn(|i| (i as f32).to_bits());
        let point = shrunk(&neck).map(f32::from_bits);
        assert_eq!(point[12..], [12.0, 13.0, 14.0, 15.0], "where it was");
        assert!(point[..12].iter().all(|v| *v < 0.02));
    }
}
