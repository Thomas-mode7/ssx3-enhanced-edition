// SPDX-License-Identifier: MIT
//! Wind out of filtered noise. The filters, the noises, the gusts and the way
//! they combine are a Rust port of the wind of stormsynth
//! (<https://github.com/mrmario2202/stormsynth>), under its licence:
//!
//! MIT License
//!
//! Copyright (c) 2026 NieRWeather contributors
//! Copyright (c) 2026 stormsynth contributors
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.
//!
//! The mapping from the rider's speed and jumps ([`Target::of`]) is ours.

use std::f32::consts::PI;

pub const RATE: u32 = 48_000;
const FS: f32 = RATE as f32;
/// Frames between two updates of the filters.
const CHUNK: usize = 64;
const DT: f32 = CHUNK as f32 / FS;

const WIND_NORM: f32 = 0.54;
const LOW_NORM: f32 = 0.55;
/// The rumble's gain at full wind (-8 dB from the wind band).
const LOW_MAX: f32 = 0.398;

pub(super) struct Rng(pub(super) u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    /// 0 to 1.
    fn uni(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }

    /// -1 to 1.
    pub(super) fn bi(&mut self) -> f32 {
        self.next() as i32 as f32 / 2_147_483_648.0
    }
}

/// Trapezoidal state-variable filter.
#[derive(Default)]
pub(super) struct Svf {
    ic1: f32,
    ic2: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl Svf {
    pub(super) fn set(&mut self, fc: f32, q: f32) {
        let g = (PI * fc.clamp(10.0, 0.45 * FS) / FS).tan();
        self.k = 1.0 / q.max(0.05);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    /// Low-pass and band-pass outputs.
    fn tick(&mut self, v0: f32) -> (f32, f32) {
        let v3 = v0 - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1)
    }

    fn low(&mut self, x: f32) -> f32 {
        self.tick(x).0
    }

    /// Band-pass with a peak of 1.
    pub(super) fn band(&mut self, x: f32) -> f32 {
        self.tick(x).1 * self.k
    }
}

#[derive(Default)]
struct Pink(f32, f32, f32);

impl Pink {
    fn tick(&mut self, w: f32) -> f32 {
        self.0 = 0.99765 * self.0 + w * 0.099_046;
        self.1 = 0.963 * self.1 + w * 0.296_516_4;
        self.2 = 0.57 * self.2 + w * 1.052_691_3;
        (self.0 + self.1 + self.2 + w * 0.1848) * 0.25
    }
}

#[derive(Default)]
struct Brown(f32);

impl Brown {
    fn tick(&mut self, w: f32) -> f32 {
        self.0 = 0.9985 * self.0 + 0.0545 * w;
        self.0
    }
}

/// A random level, smoothed twice, in about 0.12 to 1.
struct Gust {
    target: f32,
    s1: f32,
    s2: f32,
    timer: f32,
}

impl Gust {
    const fn new() -> Self {
        Gust {
            target: 0.5,
            s1: 0.5,
            s2: 0.5,
            timer: 0.0,
        }
    }

    fn step(&mut self, rate: f32, r: &mut Rng) {
        self.timer -= DT;
        if self.timer <= 0.0 {
            self.target = 0.12 + 0.88 * r.uni().powf(0.9);
            self.timer = (0.4 + 1.2 * r.uni()) / rate;
        }
        let a = 1.0 - (-DT * rate * 2.5).exp();
        self.s1 += (self.target - self.s1) * a;
        self.s2 += (self.s1 - self.s2) * a;
    }
}

/// One ear.
#[derive(Default)]
struct Side {
    pink: Pink,
    brown: Brown,
    band: Svf,
    band2: Svf,
    rumble: Svf,
    /// The gust envelope: now, and its step per frame.
    env: f32,
    env_step: f32,
}

impl Side {
    fn aim(&mut self, gust: f32, t: &Target) {
        let fc = t.freq * (0.65 + 0.7 * gust);
        self.band.set(fc, t.q);
        self.band2.set(fc * 2.3, t.q * 1.6);
        self.rumble.set(60.0 + 220.0 * gust, 0.7);
        let env = (1.0 - t.gust) + t.gust * gust * 1.67;
        self.env_step = (env - self.env) / CHUNK as f32;
    }

    fn frame(&mut self, r: &mut Rng, gain: f32, low: f32, q2: f32) -> f32 {
        self.env += self.env_step;
        let p = self.pink.tick(r.bi());
        let w = self.band.band(p) + q2 * self.band2.band(p);
        let b = self.rumble.low(self.brown.tick(r.bi()));
        (w * gain * WIND_NORM + b * low * LOW_NORM * self.env) * self.env
    }
}

/// What the wind should sound like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Target {
    /// Gain of the wind band, and of the rumble.
    gain: f32,
    low: f32,
    /// Centre of the band (Hz) and its resonance (the whistle).
    freq: f32,
    q: f32,
    /// Depth (0 to 1) and speed (Hz) of the gusts.
    gust: f32,
    gust_rate: f32,
}

/// The speed at which the wind is at its strongest.
const FULL_KMH: f32 = 130.0;

impl Target {
    /// `air`: 0 on the ground to 1 well into a jump.
    fn of(kmh: f32, air: f32, volume: f32) -> Self {
        let speed = (kmh / FULL_KMH).clamp(0.0, 1.0);
        // The loudness slider of stormsynth: its cube is the gain.
        let x = (0.38 + 0.46 * speed + 0.14 * air * speed.sqrt()).min(1.0);
        let gain = x * x * x;
        Target {
            gain: gain * volume,
            low: gain * volume * LOW_MAX,
            freq: 260.0 + 520.0 * speed + 160.0 * air,
            q: 0.6 + 0.5 * speed + 1.1 * air,
            gust: 0.4 + 0.3 * air,
            gust_rate: 0.08 + 0.35 * speed + 0.35 * air,
        }
    }

    fn approach(&mut self, to: &Target, a: f32) {
        for (v, to) in [
            (&mut self.gain, to.gain),
            (&mut self.low, to.low),
            (&mut self.freq, to.freq),
            (&mut self.q, to.q),
            (&mut self.gust, to.gust),
            (&mut self.gust_rate, to.gust_rate),
        ] {
            *v += (to - *v) * a;
        }
    }
}

/// Below this gain (-80 dB) with nothing to come, no sound is made.
const SILENT: f32 = 1e-4;

pub struct WindSynth {
    rng: Rng,
    gusts: [Gust; 2],
    flutter: Gust,
    sides: [Side; 2],
    kmh: f32,
    in_air: bool,
    volume: f32,
    /// 0 on the ground to 1 in the air, late enough for small bumps not to count.
    air: f32,
    now: Target,
    gain: (f32, f32),
    gain_step: (f32, f32),
    left: usize,
}

impl WindSynth {
    pub fn new() -> Self {
        WindSynth {
            rng: Rng(0x9E37_79B9),
            gusts: [Gust::new(), Gust::new()],
            flutter: Gust::new(),
            sides: [Side::default(), Side::default()],
            kmh: 0.0,
            in_air: false,
            volume: 0.0,
            air: 0.0,
            now: Target::of(0.0, 0.0, 0.0),
            gain: (0.0, 0.0),
            gain_step: (0.0, 0.0),
            left: 0,
        }
    }

    /// Follow this rider from now on; `volume` 0 lets the wind die down.
    pub fn aim(&mut self, kmh: f32, in_air: bool, volume: f32) {
        let sane = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        self.kmh = sane(kmh);
        self.in_air = in_air;
        self.volume = sane(volume).min(4.0);
    }

    pub fn is_silent(&self) -> bool {
        self.volume == 0.0 && self.now.gain < SILENT
    }

    fn step(&mut self) {
        let smooth = |tau: f32| 1.0 - (-DT / tau).exp();
        let (to, tau) = if self.in_air { (1.0, 0.7) } else { (0.0, 0.25) };
        self.air += (to - self.air) * smooth(tau);
        let target = Target::of(self.kmh, self.air, self.volume);
        self.now.approach(&target, smooth(0.25));
        let t = self.now;

        let r = &mut self.rng;
        self.gusts[0].step(t.gust_rate, r);
        self.gusts[1].step(t.gust_rate * 1.13, r);
        self.flutter.step(t.gust_rate * 6.0, r);
        let flutter = (self.flutter.s2 - 0.5) * 0.25;
        let (a, b) = (self.gusts[0].s2, self.gusts[1].s2);
        for (side, g) in self
            .sides
            .iter_mut()
            .zip([0.75 * a + 0.25 * b, 0.25 * a + 0.75 * b])
        {
            side.aim((g + flutter).clamp(0.0, 1.2), &t);
        }
        let n = CHUNK as f32;
        self.gain_step = ((t.gain - self.gain.0) / n, (t.low - self.gain.1) / n);
        self.left = CHUNK;
    }

    /// The next stereo frame, 1.0 being full scale.
    pub fn frame(&mut self) -> [f32; 2] {
        if self.left == 0 {
            self.step();
        }
        self.left -= 1;
        self.gain.0 += self.gain_step.0;
        self.gain.1 += self.gain_step.1;
        let q2 = if self.now.q > 1.2 { 0.35 } else { 0.2 };
        let [l, r] = &mut self.sides;
        [
            l.frame(&mut self.rng, self.gain.0, self.gain.1, q2),
            r.frame(&mut self.rng, self.gain.0, self.gain.1, q2),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut WindSynth, seconds: f32) -> Vec<[f32; 2]> {
        (0..(seconds * FS) as usize).map(|_| s.frame()).collect()
    }

    fn db(frames: &[[f32; 2]]) -> f32 {
        let sum: f64 = frames.iter().flatten().map(|v| (*v as f64).powi(2)).sum();
        10.0 * ((sum / (2 * frames.len()) as f64).max(1e-20)).log10() as f32
    }

    /// The level of a steady ride, and its highest sample.
    fn level(kmh: f32, in_air: bool) -> (f32, f32) {
        let mut s = WindSynth::new();
        s.aim(kmh, in_air, 1.0);
        run(&mut s, 3.0);
        let f = run(&mut s, 20.0);
        let peak = f.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
        (db(&f), peak)
    }

    #[test]
    fn the_wind_grows_with_speed_and_in_the_air_and_never_clips() {
        let steps = [(0.0, false), (50.0, false), (100.0, false), (100.0, true)];
        let levels = steps.map(|(v, air)| level(v, air));
        println!("{levels:?}");
        for w in levels.windows(2) {
            assert!(w[1].0 > w[0].0 + 1.0, "{levels:?}");
        }
        let (_, peak) = level(1000.0, true);
        assert!(peak < 1.0, "{peak}");
    }

    #[test]
    fn it_dies_down_and_starts_without_a_click() {
        let mut s = WindSynth::new();
        assert!(s.is_silent());
        s.aim(120.0, true, 1.0);
        assert!(!s.is_silent());
        let start = run(&mut s, 0.01);
        assert!(start.iter().flatten().all(|v| v.abs() < 0.02));
        run(&mut s, 3.0);
        s.aim(0.0, false, 0.0);
        run(&mut s, 4.0);
        assert!(s.is_silent());
    }

    #[test]
    fn broken_values_stay_harmless() {
        let mut s = WindSynth::new();
        for v in [f32::NAN, f32::INFINITY, -5.0, 1e30] {
            s.aim(v, true, v);
            assert!(run(&mut s, 0.5).iter().flatten().all(|x| x.is_finite()));
        }
    }

    /// `SSX3_WIND_DEMO=<file.wav>`: a start, a run, a jump, a landing, a stop.
    #[test]
    fn demo() {
        let Some(path) = std::env::var_os("SSX3_WIND_DEMO") else {
            return;
        };
        let mut s = WindSynth::new();
        let mut pcm = Vec::new();
        for i in 0..30 * 100 {
            let t = i as f32 / 100.0;
            let kmh = match t {
                t if t < 4.0 => 0.0,
                t if t < 14.0 => (t - 4.0) * 11.0,
                t if t < 24.0 => 110.0,
                t => (110.0 - (t - 24.0) * 40.0).max(0.0),
            };
            s.aim(kmh, (16.0..20.0).contains(&t), 1.0);
            for v in run(&mut s, 0.01).iter().flatten() {
                pcm.extend(((v * 32767.0) as i16).to_le_bytes());
            }
        }
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + pcm.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 2, 0]);
        wav.extend(RATE.to_le_bytes());
        wav.extend((RATE * 4).to_le_bytes());
        wav.extend([4, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend((pcm.len() as u32).to_le_bytes());
        wav.extend(pcm);
        std::fs::write(path, wav).unwrap();
    }
}
