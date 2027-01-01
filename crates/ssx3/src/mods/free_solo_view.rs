// SPDX-License-Identifier: MIT
//! Free Solo's view from the head, in three layers: the body carried by the
//! board, the head free on its neck, and springs for what the rider feels.
//! Only arithmetic here: it reads the rider, never changes it.
//! Details: `docs/mods/free-solo.md`.

use std::f32::consts::{PI, TAU};

use super::config::{FreeSolo, Lens};

pub type V3 = [f32; 3];
type Quat = [f32; 4];

pub const UP: V3 = [0.0, 0.0, 1.0];
const GRAVITY: f32 = 981.0;
/// From the head bone to the eyes, in units (cm).
const EYES_FORWARD: f32 = 12.0;
const EYES_UP: f32 = 10.0;
/// The most the knees, the springs and the smoothing take the eyes away from
/// the rider's own head: past it the body would come apart from the view.
const AWAY: f32 = 12.0;
/// The eyes stay this far above the snow. Nothing nearer than `NEAR` is
/// drawn: with the game's 30 the snow was cut open at the foot of the picture.
const EYES_LOWEST: f32 = 35.0;
pub const NEAR: f32 = 10.0;
/// Below this speed (units a second) the board gives the heading.
const SLOW: f32 = 100.0;
/// The most the view climbs or dives (the sine): it never flips.
const STEEPEST: f32 = 0.85;
/// The time constant (s) of the smoothing slider's end.
const LONGEST: f32 = 0.5;
/// A move longer than this in a frame is a reset, not a ride.
const TELEPORT: f32 = 2000.0;
/// The longest frame the springs follow (s).
const LONGEST_FRAME: f32 = 0.1;

/// The knees: how stiff, and how far they give.
const KNEES: f32 = 9.0;
const KNEES_GIVE: f32 = 25.0;

/// What the upper body adds past the neck.
const TORSO: f32 = 50.0 * PI / 180.0;
/// Looking up or down, the whole view stops short of the vertical.
const HIGHEST: f32 = 80.0 * PI / 180.0;

/// What speed adds to the view's width, and the widest lenses: how much
/// further to the sides they see at full strength.
const RUSH: f32 = 0.1;
const WIDE_LENS: f32 = 1.35;
const FISHEYE_LENS: f32 = 1.6;
/// The share of a lens there is at rest: speed brings the rest.
const LENS_AT_REST: f32 = 0.6;

const MAX_ROLL: f32 = 12.0 * PI / 180.0;
/// Accelerations past this (a wall, a landing) count as this.
const MAX_G: f32 = 3.0 * GRAVITY;
const MAX_SWAY: f32 = 8.0;

/// The landing: how deep (units) the hardest one goes, its speed, a fall's
/// depth, and the spring that brings the head back.
const DEEPEST: f32 = 35.0;
const HARD_LANDING: f32 = 1500.0;
const FALL: f32 = 45.0;
const DIP: f32 = 9.0;
const DIP_DAMPING: f32 = 0.45;
/// Radians of nod for a unit of dip.
const DIP_NOD: f32 = 0.002;

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `a + b * k`.
pub fn add(a: V3, b: V3, k: f32) -> V3 {
    std::array::from_fn(|i| a[i] + b[i] * k)
}

pub fn length(a: V3) -> f32 {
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

/// `v` turned around the unit `axis`.
fn around(v: V3, axis: V3, angle: f32) -> V3 {
    let (s, c) = angle.sin_cos();
    add(
        add(v.map(|x| x * c), cross(axis, v), s),
        axis,
        dot(axis, v) * (1.0 - c),
    )
}

/// The share of the way done in `dt` at `rate` a second.
fn share(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

/// 0 to 1, eased, as `v` goes from `from` to `to`.
fn ramp(v: f32, from: f32, to: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

const STILL: Quat = [0.0, 0.0, 0.0, 1.0];

fn q_around(axis: V3, angle: f32) -> Quat {
    let (s, c) = (angle / 2.0).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

/// `b` then `a`.
fn q_mul(a: Quat, b: Quat) -> Quat {
    let (u, v) = ([a[0], a[1], a[2]], [b[0], b[1], b[2]]);
    let [x, y, z] = add(add(cross(u, v), v, a[3]), u, b[3]);
    [x, y, z, a[3] * b[3] - dot(u, v)]
}

fn q_apply(q: Quat, v: V3) -> V3 {
    let u = [q[0], q[1], q[2]];
    let t = cross(u, v).map(|x| x * 2.0);
    add(add(v, t, q[3]), cross(u, t), 1.0)
}

/// `q` back towards no rotation by `k`, the short way.
fn q_settle(q: Quat, k: f32) -> Quat {
    let sign = if q[3] < 0.0 { -1.0 } else { 1.0 };
    let mut q = q.map(|v| v * sign * (1.0 - k));
    q[3] += k;
    let n = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    if n > 1e-4 { q.map(|v| v / n) } else { STILL }
}

/// A spring with a damper, the same at any frame rate.
#[derive(Clone, Copy, Debug, Default)]
struct Spring {
    at: f32,
    speed: f32,
}

impl Spring {
    /// Towards `to`, itself moving at `to_speed`; `w` is the stiffness
    /// (rad/s), and `damping` 1 does not overshoot.
    fn follow(&mut self, to: f32, to_speed: f32, w: f32, damping: f32, dt: f32) {
        let steps = (dt * 240.0).ceil().max(1.0);
        let h = dt / steps;
        for i in 0..steps as u32 {
            let goal = to - to_speed * (dt - h * i as f32);
            let push = w * w * (goal - self.at) + 2.0 * damping * w * (to_speed - self.speed);
            self.speed += push * h;
            self.at += self.speed * h;
        }
    }

    fn go(&mut self, to: f32, w: f32, damping: f32, dt: f32) {
        self.follow(to, 0.0, w, damping, dt);
    }
}

/// Smooth noise, -1 to 1 (gradient noise on a line, repeating every 256).
fn noise(t: f32) -> f32 {
    let slope = |i: i32| {
        let h = (i.rem_euclid(256) as u32)
            .wrapping_add(1)
            .wrapping_mul(0x9e37_79b1);
        let h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
        (h >> 16) as f32 / 32768.0 - 1.0
    };
    let (i, f) = (t.floor(), t - t.floor());
    let fade = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let (a, b) = (slope(i as i32) * f, slope(i as i32 + 1) * (f - 1.0));
    ((a + (b - a) * fade) * 2.0).clamp(-1.0, 1.0)
}

/// What the rider is doing, as far as the view cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Snow,
    Air,
    Fall,
    Rail,
    Other,
}

/// What the view is made of, in the world.
#[derive(Clone, Copy)]
pub struct Body {
    pub head: V3,
    pub position: V3,
    pub velocity: V3,
    /// Along the board, and out of it.
    pub forward: V3,
    pub up: V3,
    /// The same two of the body as it is drawn: with its spins and flips.
    pub pose: [V3; 2],
    pub ground: V3,
    pub motion: Motion,
    /// The speed the last landing hit the snow at.
    pub landing: f32,
}

impl Body {
    pub fn finite(&self) -> bool {
        self.landing.is_finite()
            && [
                self.head,
                self.position,
                self.velocity,
                self.forward,
                self.up,
                self.pose[0],
                self.pose[1],
                self.ground,
            ]
            .iter()
            .flatten()
            .all(|v| v.is_finite())
    }

    /// The body's axes, square to each other.
    fn frame(&self) -> [V3; 3] {
        let [f, up] = self.pose;
        let f = unit(f).unwrap_or([0.0, 1.0, 0.0]);
        let l = unit(cross(up, f)).unwrap_or([1.0, 0.0, 0.0]);
        [f, l, cross(f, l)]
    }
}

/// How the body turned between two frames: the axis and the angle.
fn turned(from: &[V3; 3], to: &[V3; 3]) -> Option<(V3, f32)> {
    let sum = (0..3).fold([0.0; 3], |s, i| add(s, cross(from[i], to[i]), 0.5));
    let trace: f32 = (0..3).map(|i| dot(from[i], to[i])).sum();
    let angle = length(sum).atan2((trace - 1.0) / 2.0);
    Some((unit(sum)?, angle))
}

/// The heading with a level horizon. `None`: straight up or down.
fn level(f: V3) -> Option<V3> {
    let flat = unit([f[0], f[1], 0.0])?;
    let z = f[2].clamp(-STEEPEST, STEEPEST);
    let h = (1.0 - z * z).sqrt();
    Some([flat[0] * h, flat[1] * h, z])
}

/// The view of one camera, from a frame to the next.
#[derive(Clone, Copy)]
pub struct View {
    camera: u32,
    body: Body,
    frame: [V3; 3],
    // The body.
    /// The head from the rider's position.
    offset: V3,
    forward: V3,
    up: V3,
    /// The height the knees hold.
    knees: Spring,
    /// What a spin or a flip has turned the view by.
    spin: Quat,
    // The head.
    neck: Spring,
    torso: Spring,
    nod: Spring,
    // What the rider feels.
    roll: Spring,
    sway: [Spring; 2],
    dip: Spring,
    wide: Spring,
    shaking: f32,
    breath: f32,
    shake: f32,
}

/// Where the camera goes: the eyes, its axes (forward, left, up), a factor on
/// the game's field of view, and the lens.
pub struct Shot {
    pub eye: V3,
    pub axes: [V3; 3],
    pub wide: f32,
    /// How much further to the sides the lens sees (1: as the game), and how
    /// much it curves the picture, 0 to 1.
    pub reach: f32,
    pub curve: f32,
}

impl View {
    /// Where the rider looks. Slow or stopped the board says it, in the
    /// sense of the last heading: riding switch does not turn the view.
    fn heading(last: Option<V3>, b: &Body, locked: bool) -> V3 {
        let board = unit(b.forward).unwrap_or([0.0, 1.0, 0.0]);
        if !locked {
            return unit(b.pose[0]).unwrap_or(board);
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

    fn start(camera: u32, b: &Body, f: &FreeSolo) -> View {
        View {
            camera,
            body: *b,
            frame: b.frame(),
            offset: add(b.head, b.position, -1.0),
            forward: Self::heading(None, b, f.horizon_lock),
            up: Self::upright(b, f),
            knees: Spring {
                at: b.position[2],
                speed: b.velocity[2],
            },
            spin: STILL,
            neck: Spring::default(),
            torso: Spring::default(),
            nod: Spring::default(),
            roll: Spring::default(),
            sway: [Spring::default(); 2],
            dip: Spring::default(),
            wide: Spring::default(),
            shaking: 0.0,
            breath: 0.0,
            shake: 0.0,
        }
    }

    fn upright(b: &Body, f: &FreeSolo) -> V3 {
        if f.horizon_lock {
            UP
        } else {
            unit(b.pose[1]).unwrap_or(UP)
        }
    }

    /// The view one frame later. `look`: the stick, right and up, -1 to 1.
    pub fn next(
        last: Option<View>,
        camera: u32,
        b: &Body,
        f: &FreeSolo,
        look: [f32; 2],
        dt: f32,
    ) -> View {
        let last = last.filter(|l| {
            l.camera == camera && length(add(b.position, l.body.position, -1.0)) < TELEPORT
        });
        let Some(last) = last else {
            return Self::start(camera, b, f);
        };
        if dt <= 0.0 {
            return last;
        }
        let mut v = last;
        let dt = dt.min(LONGEST_FRAME);
        v.body = *b;
        v.frame = b.frame();
        v.carry(&last, f, dt);
        v.look(f, look, dt);
        v.feel(&last, dt);
        v
    }

    /// The body: the heading, the knees, and the spins it lets through.
    fn carry(&mut self, last: &View, f: &FreeSolo, dt: f32) {
        let b = self.body;
        let time = f.smoothing * LONGEST;
        let k = if time > 0.0 {
            share(1.0 / time, dt)
        } else {
            1.0
        };
        let offset = add(b.head, b.position, -1.0);
        self.offset = add(last.offset, add(offset, last.offset, -1.0), k);
        let forward = Self::heading(Some(last.forward), &b, f.horizon_lock);
        self.forward = turn(last.forward, forward, k);
        self.up = turn(last.up, Self::upright(&b, f), k);

        let z = b.position[2];
        let climb = (z - last.body.position[2]) / dt;
        self.knees.follow(z, climb, KNEES, 1.0, dt);
        let held = self.knees.at.clamp(z - KNEES_GIVE, z + KNEES_GIVE);
        if held != self.knees.at {
            self.knees = Spring {
                at: held,
                speed: climb,
            };
        }

        let flying = |m: Motion| m == Motion::Air;
        let free = 1.0 - f.steady_spins;
        let mut settle = 4.0;
        if flying(b.motion) && flying(last.body.motion) {
            settle *= f.steady_spins;
            if let Some((axis, angle)) = turned(&last.frame, &self.frame) {
                self.spin = q_mul(q_around(axis, angle * free), self.spin);
            }
        }
        self.spin = q_settle(self.spin, share(settle, dt));
        if !f.horizon_lock {
            self.spin = STILL; // The view already turns with the body.
        }
    }

    /// The head on its neck; past the neck's limit the upper body follows,
    /// slower.
    fn look(&mut self, f: &FreeSolo, look: [f32; 2], dt: f32) {
        let limit = f.neck_limit.to_radians();
        let side = look[0] * (limit + TORSO);
        let neck = side.clamp(-limit, limit);
        self.neck.go(neck, 10.0, 1.0, dt);
        self.torso.go(side - neck, 3.5, 1.0, dt);
        self.nod
            .go(look[1] * f.nod_range.to_radians(), 10.0, 1.0, dt);
    }

    fn feel(&mut self, last: &View, dt: f32) {
        let b = self.body;
        let held = matches!(b.motion, Motion::Snow | Motion::Rail);
        let speed = length(b.velocity);

        // Turns: the head leans in, and is left behind a little.
        let push = add(b.velocity, last.body.velocity, -1.0).map(|v| v / dt);
        let ahead = unit([self.forward[0], self.forward[1], 0.0]).unwrap_or([0.0, 1.0, 0.0]);
        let left = cross(UP, ahead);
        let [aside, along] = [left, ahead].map(|axis| {
            if held {
                dot(push, axis).clamp(-MAX_G, MAX_G)
            } else {
                0.0
            }
        });
        let roll = ((aside / GRAVITY).atan() * 0.3).clamp(-MAX_ROLL, MAX_ROLL);
        self.roll.go(roll, 5.0, 0.8, dt);
        for (spring, a) in self.sway.iter_mut().zip([aside, along]) {
            let to = (-a * 0.004).clamp(-MAX_SWAY, MAX_SWAY);
            spring.go(to, 8.0, 0.5, dt);
        }

        // Jumps, landings and falls: one push down, and the spring returns.
        let depth = match (last.body.motion, b.motion) {
            (Motion::Fall, _) => 0.0,
            (_, Motion::Fall) => FALL,
            (Motion::Air, Motion::Snow) => DEEPEST * (b.landing / HARD_LANDING).clamp(0.0, 1.0),
            (Motion::Air, Motion::Rail) => 8.0,
            (Motion::Snow | Motion::Rail, Motion::Air) => -6.0,
            _ => 0.0,
        };
        // (0.573: how far this damping lets a push go, without it 1.)
        self.dip.speed -= depth * DIP / 0.573;
        self.dip.go(0.0, DIP, DIP_DAMPING, dt);

        // At rest the rider breathes; at speed the snow shakes them.
        let on = match b.motion {
            Motion::Snow => 1.0,
            Motion::Rail => 0.6,
            Motion::Fall => 1.5,
            Motion::Air | Motion::Other => 0.0,
        };
        let shaking = on * (speed / 4000.0).min(1.0);
        self.shaking += (shaking - self.shaking) * share(12.0, dt);
        self.shake = (self.shake + dt * 14.0) % 256.0;
        self.breath = (self.breath + dt * TAU * 0.25) % (2.0 * TAU);

        let falling = (-b.velocity[2]).max(0.0);
        let mut wide = RUSH * ramp(speed, 1500.0, 4500.0);
        if b.motion == Motion::Air {
            wide += 0.04 * ramp(falling, 500.0, 3000.0);
        }
        self.wide.go(wide, 3.0, 1.0, dt);
    }

    pub fn shot(&self, f: &FreeSolo) -> Shot {
        let b = &self.body;
        let calm = 1.0 - ramp(length(b.velocity), 200.0, 1500.0);
        let breath = self.breath.sin() * calm * f.breathing;
        let rock = (self.breath / 2.0).sin() * calm * f.breathing;
        let shake = |channel: f32| noise(self.shake + channel * 37.4) * self.shaking * f.vibration;
        let dip = self.dip.at * f.landings;

        // The body's axes, leaning in the turn.
        let fwd = q_apply(self.spin, self.forward);
        let up = q_apply(self.spin, self.up);
        let left = unit(cross(up, fwd))
            .or_else(|| unit(cross(UP, fwd)))
            .unwrap_or([1.0, 0.0, 0.0]);
        let up = cross(fwd, left);
        let roll = self.roll.at * f.lean + rock * 0.004 + shake(0.0) * 0.006;
        let (lean_left, lean_up) = (around(left, fwd, -roll), around(up, fwd, -roll));

        // The head on top of it. (Left is positive around up.)
        let yaw = -(self.neck.at + self.torso.at) + shake(1.0) * 0.004;
        let fwd = around(fwd, lean_up, yaw);
        let left = around(lean_left, lean_up, yaw);
        let mut nod = self.nod.at;
        if f.horizon_lock {
            let now = fwd[2].clamp(-1.0, 1.0).asin();
            nod = nod.clamp((-HIGHEST - now).min(0.0), (HIGHEST - now).max(0.0));
        }
        nod += dip * DIP_NOD + breath * 0.005 + shake(2.0) * 0.006;
        let fwd = around(fwd, left, -nod);
        let axes = [fwd, left, cross(fwd, left)];

        // The eyes.
        let mut eye = add(b.position, self.offset, 1.0);
        eye[2] += (self.knees.at - b.position[2]) * f.knees;
        eye[2] += dip + breath * 1.5 + shake(3.0) * 0.8;
        let ahead = unit([self.forward[0], self.forward[1], 0.0]).unwrap_or([0.0, 1.0, 0.0]);
        eye = add(eye, cross(UP, ahead), self.sway[0].at * f.lean);
        eye = add(eye, ahead, self.sway[1].at * f.lean);
        let away = add(eye, b.head, -1.0);
        if let Some(way) = unit(away) {
            eye = add(b.head, way, AWAY * (length(away) / AWAY).tanh());
        }
        eye = add(add(eye, axes[0], EYES_FORWARD), axes[2], EYES_UP);
        if matches!(b.motion, Motion::Snow | Motion::Fall)
            && let Some(ground) = unit(b.ground)
        {
            let height = dot(add(eye, b.position, -1.0), ground);
            eye = add(eye, ground, (EYES_LOWEST - height).max(0.0));
        }
        let rush = (self.wide.at / RUSH * f.speed_fov).clamp(0.0, 1.0);
        let lens = f.lens_strength * (LENS_AT_REST + (1.0 - LENS_AT_REST) * rush);
        let (reach, curve) = match f.lens {
            Lens::Natural => (1.0, 0.0),
            Lens::Wide => (WIDE_LENS, 0.0),
            Lens::Fisheye => (FISHEYE_LENS, lens),
        };
        Shot {
            eye,
            axes,
            reach: 1.0 + (reach - 1.0) * lens,
            curve,
            wide: 1.0 + (self.wide.at + self.dip.at * 0.001).max(-0.05) * f.speed_fov,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn riding(velocity: V3) -> Body {
        Body {
            head: [10.0, 20.0, 180.0],
            position: [10.0, 20.0, 30.0],
            velocity,
            forward: [0.0, 1.0, 0.0],
            up: UP,
            pose: [[0.0, 1.0, 0.0], UP],
            ground: UP,
            motion: Motion::Snow,
            landing: 0.0,
        }
    }

    /// Nothing but the head.
    fn bare() -> FreeSolo {
        FreeSolo {
            smoothing: 0.0,
            lean: 0.0,
            breathing: 0.0,
            vibration: 0.0,
            landings: 0.0,
            speed_fov: 0.0,
            knees: 0.0,
            ..FreeSolo::default()
        }
    }

    fn near(a: V3, b: V3) -> bool {
        length(add(a, b, -1.0)) < 1e-3
    }

    /// `seconds` at `hz`, the body moving and changing as `at` says (time).
    fn ride(f: &FreeSolo, hz: u32, seconds: f32, look: [f32; 2], at: impl Fn(f32) -> Body) -> View {
        let dt = 1.0 / hz as f32;
        let mut v = View::next(None, 1, &at(0.0), f, look, dt);
        for i in 1..=(seconds * hz as f32).round() as u32 {
            v = View::next(Some(v), 1, &at(i as f32 * dt), f, look, dt);
        }
        v
    }

    fn degrees(a: V3, b: V3) -> f32 {
        dot(a, b).clamp(-1.0, 1.0).acos().to_degrees()
    }

    #[test]
    fn the_horizon_stays_level_and_switch_does_not_turn_the_view() {
        let f = bare();
        let next = |last, b: &Body| View::next(last, 1, b, &f, [0.0; 2], 1.0 / 60.0);
        let fast = next(None, &riding([0.0, -3000.0, -1000.0]));
        let [forward, left, up] = fast.shot(&f).axes;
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
        let mut tilted = riding([0.0; 3]);
        tilted.pose[1] = [0.6, 0.0, 0.8];
        let free_view = View::next(None, 1, &tilted, &free, [0.0; 2], 1.0 / 60.0);
        assert!(near(free_view.shot(&free).axes[2], [0.6, 0.0, 0.8]));
    }

    #[test]
    fn the_view_does_not_depend_on_the_frame_rate_and_starts_again_at_a_reset() {
        let f = FreeSolo {
            vibration: 0.0,
            ..FreeSolo::default()
        };
        // A turn to the right on a slope, then a landing.
        let turning = |t: f32| {
            let (s, c) = (t * 1.5).sin_cos();
            let mut b = riding([2000.0 * s, 2000.0 * c, -600.0]);
            b.position[2] -= 600.0 * t;
            b.head[2] -= 600.0 * t;
            if (0.3..0.6).contains(&t) {
                b.motion = Motion::Air;
            }
            b.landing = 900.0;
            b
        };
        let after = |hz| ride(&f, hz, 0.8, [0.5, 0.2], turning).shot(&f);
        let (slow, quick) = (after(60), after(240));
        assert!(degrees(slow.axes[0], quick.axes[0]) < 1.5);
        assert!(length(add(slow.eye, quick.eye, -1.0)) < 3.0);
        assert!((slow.wide - quick.wide).abs() < 0.005);
        let view = ride(&f, 60, 0.8, [0.0; 2], turning);
        let mut far = riding([3000.0, 0.0, 0.0]);
        far.position[0] += 1e5;
        far.head[0] += 1e5;
        let again = View::next(Some(view), 1, &far, &f, [0.0; 2], 1.0 / 60.0);
        assert!(near(again.forward, [1.0, 0.0, 0.0]));
        assert_eq!(again.dip.at, 0.0);
    }

    #[test]
    fn the_knees_take_the_bumps_and_not_the_slope() {
        let f = FreeSolo {
            knees: 1.0,
            ..bare()
        };
        // Down a steep slope, with bumps 10 units high 8 times a second.
        let slope = |bump: f32| {
            move |t: f32| {
                let mut b = riding([0.0, 2000.0, -1000.0]);
                let z = -1000.0 * t + bump * (t * 8.0 * TAU).sin();
                b.position[2] += z;
                b.head[2] += z;
                b
            }
        };
        let eye = |t: f32, bump: f32| ride(&f, 120, t, [0.0; 2], slope(bump)).shot(&f).eye[2];
        let most = (0..15)
            .map(|i| 2.0 + i as f32 / 120.0)
            .map(|t| (eye(t, 10.0) - eye(t, 0.0)).abs())
            .fold(0.0, f32::max);
        assert!((0.5..6.0).contains(&most), "{most} units left of 10");
        let lag = eye(2.0, 0.0) - View::start(1, &slope(0.0)(2.0), &f).shot(&f).eye[2];
        assert!(lag.abs() < 1.0, "{lag} behind on the slope");
    }

    #[test]
    fn the_neck_stops_and_the_upper_body_goes_on() {
        let f = bare();
        let still = |_: f32| riding([0.0, 2000.0, 0.0]);
        let to = |look, seconds| ride(&f, 60, seconds, look, still);
        let quick = to([1.0, 0.0], 0.6);
        assert!(quick.neck.at.to_degrees() > 75.0 && quick.neck.at.to_degrees() < 80.5);
        assert!(quick.torso.at < 0.7 * TORSO, "the body comes after");
        let end = to([1.0, 0.0], 4.0).shot(&f).axes;
        assert!((degrees(end[0], [0.0, 1.0, 0.0]) - 130.0).abs() < 0.5);
        assert!(end[0][0] > 0.0, "stick right, view right");
        assert!(end[1][2].abs() < 1e-5, "level");
        assert!(to([0.0, 1.0], 2.0).shot(&f).axes[0][2] > 0.45, "up is up");
        // Never past the vertical, on the steepest slope.
        let down = ride(&f, 60, 2.0, [0.0, -1.0], |_| riding([0.0, 1000.0, -5000.0]));
        assert!(down.shot(&f).axes[2][2] > 0.15);
        // Let go: ahead again.
        let mut v = to([1.0, 0.0], 2.0);
        for _ in 0..180 {
            v = View::next(Some(v), 1, &still(0.0), &f, [0.0; 2], 1.0 / 60.0);
        }
        assert!(degrees(v.shot(&f).axes[0], [0.0, 1.0, 0.0]) < 1.0);
    }

    #[test]
    fn the_head_leans_into_the_turn() {
        let f = FreeSolo {
            lean: 1.0,
            ..bare()
        };
        for right in [1.0, -1.0] {
            let axes = ride(&f, 60, 1.0, [0.0; 2], |t| {
                let (s, c) = t.sin_cos();
                riding([right * 2000.0 * s, 2000.0 * c, 0.0])
            })
            .shot(&f)
            .axes;
            let roll = axes[1][2].asin().to_degrees() * right;
            assert!((3.0..12.5).contains(&roll), "{roll}");
        }
    }

    #[test]
    fn a_spin_turns_the_view_and_a_steady_horizon_does_not() {
        // One turn and a half in the air, then the snow.
        let spin = |t: f32| {
            let (s, c) = (t.min(1.0) * 1.5 * TAU).sin_cos();
            let mut b = riding([0.0, 2000.0, 0.0]);
            b.pose[0] = [s, c, 0.0];
            b.motion = if t <= 1.0 { Motion::Air } else { Motion::Snow };
            b
        };
        let off = |steady: f32, seconds: f32| {
            let f = FreeSolo {
                steady_spins: steady,
                ..bare()
            };
            let axes = ride(&f, 60, seconds, [0.0; 2], spin).shot(&f).axes;
            degrees(axes[0], [0.0, 1.0, 0.0])
        };
        assert!(off(1.0, 0.5) < 0.1);
        let some = off(0.85, 0.5);
        assert!((5.0..45.0).contains(&some), "{some}");
        assert!((off(0.0, 1.0) - 180.0).abs() < 1.0, "with the body");
        assert!(off(0.0, 3.0) < 2.0, "back ahead on the snow");
        assert!((off(FreeSolo::default().steady_spins, 1.0) - 180.0).abs() < 1.0);
    }

    #[test]
    fn a_flip_goes_over_with_the_rider_and_the_eyes_stay_on_the_head() {
        let f = FreeSolo {
            smoothing: 0.5,
            knees: 1.0,
            landings: 1.0,
            ..bare()
        };
        // One flip forward in a second, the head 150 above the board.
        let flip = |t: f32| {
            let (s, c) = (t * TAU).sin_cos();
            let mut b = riding([0.0, 2000.0, 0.0]);
            b.pose = [[0.0, c, -s], [0.0, s, c]];
            b.head = add(b.position, b.pose[1], 150.0);
            b.motion = Motion::Air;
            b
        };
        let half = ride(&f, 60, 0.5, [0.0; 2], flip).shot(&f);
        assert!(half.axes[2][2] < -0.99, "upside down");
        for i in 1..60 {
            let t = i as f32 / 60.0;
            let shot = ride(&f, 60, t, [0.0; 2], flip).shot(&f);
            let eyes = add(shot.eye, shot.axes[0], -EYES_FORWARD);
            let eyes = add(eyes, shot.axes[2], -EYES_UP);
            assert!(length(add(eyes, flip(t).head, -1.0)) <= AWAY + 1e-2);
        }
    }

    #[test]
    fn a_landing_dips_and_comes_back_and_the_eyes_stay_over_the_snow() {
        let f = FreeSolo {
            landings: 1.0,
            ..bare()
        };
        let land = |speed: f32| {
            move |t: f32| {
                let mut b = riding([0.0, 2000.0, 0.0]);
                b.motion = if t < 0.5 { Motion::Air } else { Motion::Snow };
                b.landing = speed;
                b
            }
        };
        let dip = |speed, t| ride(&f, 60, t, [0.0; 2], land(speed)).dip.at;
        let deepest = |speed| {
            (30..60)
                .map(|i| dip(speed, i as f32 / 60.0))
                .fold(0.0, f32::min)
        };
        assert!(
            (-36.0..-25.0).contains(&deepest(1500.0)),
            "{}",
            deepest(1500.0)
        );
        assert!(deepest(100.0) > -3.0);
        assert!(dip(1500.0, 2.0).abs() < 1.0);
        // A fall with the head on the snow.
        let fall = ride(&f, 60, 0.7, [0.0, -1.0], |t| {
            let mut b = riding([0.0, 500.0, 0.0]);
            b.head[2] = b.position[2] + 10.0;
            b.motion = if t < 0.5 { Motion::Snow } else { Motion::Fall };
            b
        });
        assert!(fall.dip.at < -10.0);
        assert!(fall.shot(&f).eye[2] >= 30.0 + EYES_LOWEST - 1e-2);
    }

    #[test]
    fn breathing_is_for_rest_and_shaking_for_speed() {
        let (mut most, mut before) = (0.0f32, noise(0.0));
        for i in 0..25_600 {
            let n = noise(i as f32 / 100.0);
            assert!((n - before).abs() < 0.06, "smooth");
            (most, before) = (most.max(n.abs()), n);
        }
        assert!((0.5..=1.0).contains(&most));
        assert!((noise(255.999) - noise(0.0)).abs() < 0.01, "it repeats");

        let moved = |f: &FreeSolo, b: Body| {
            let at = |i: u32| ride(f, 60, i as f32 / 60.0, [0.0; 2], |_| b).shot(f).eye[2];
            let all: Vec<f32> = (100..340).step_by(7).map(at).collect();
            all.iter().copied().fold(f32::MIN, f32::max)
                - all.iter().copied().fold(f32::MAX, f32::min)
        };
        let breathing = FreeSolo {
            breathing: 1.0,
            ..bare()
        };
        let shaking = FreeSolo {
            vibration: 1.0,
            ..bare()
        };
        let (rest, fast) = (riding([0.0; 3]), riding([0.0, 4000.0, 0.0]));
        let flying = Body {
            motion: Motion::Air,
            ..fast
        };
        assert!(moved(&breathing, rest) > 1.0);
        assert!(moved(&breathing, fast) < 1e-3);
        assert!(moved(&shaking, rest) < 1e-3);
        assert!(moved(&shaking, fast) > 0.1);
        assert!(moved(&shaking, flying) < 1e-3);
    }
}
