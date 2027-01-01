// SPDX-License-Identifier: MIT
//! The rider's breath, out of filtered noise: no recording. It follows their
//! effort, holds in jumps, and bursts out on landings and falls.

use super::wind_synth::{RATE, Rng, Svf};

const FS: f32 = RATE as f32;
/// Frames between two updates of the breath.
const CHUNK: usize = 64;
const DT: f32 = CHUNK as f32 / FS;

/// Breaths a minute at rest (the pace of the view from the head) and at full effort.
const CALM: f32 = 15.0;
const HARD: f32 = 36.0;
/// The speed of full effort, and how slowly the body follows it (s).
const FULL_KMH: f32 = 90.0;
const TIRE: f32 = 8.0;
const RECOVER: f32 = 14.0;
/// Shorter hops change nothing (s).
const SHORT_HOP: f32 = 0.3;

/// Centre (Hz), resonance and gain of the mouth's bands.
type Mouth = [(f32, f32, f32); 4];
const IN: Mouth = [
    (1100.0, 2.0, 0.5),
    (2300.0, 3.0, 0.8),
    (4200.0, 3.0, 0.6),
    (7000.0, 1.5, 0.22),
];
const OUT: Mouth = [
    (550.0, 1.6, 0.9),
    (1250.0, 3.0, 0.8),
    (2600.0, 3.5, 0.4),
    (4800.0, 2.0, 0.13),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    In,
    Out,
    Rest,
    /// A short breath in, before holding it.
    Gasp,
    Hold,
    /// The breath let out on landing, and knocked out by a fall.
    Puff,
    Knocked,
}

/// What the rider does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub kmh: f32,
    pub in_air: bool,
    pub fallen: bool,
}

pub struct BreathSynth {
    rng: Rng,
    body: Body,
    volume: f32,
    effort: f32,
    /// Time spent in the air so far.
    air: f32,
    /// Already lying there.
    down: bool,
    part: Part,
    time: f32,
    length: f32,
    strength: f32,
    /// This breath's own shift of the bands.
    shift: f32,
    flutter: f32,
    /// Breath in and out: level, and step per frame.
    level: [f32; 2],
    step: [f32; 2],
    bands: [[Svf; 4]; 2],
    gains: [[f32; 4]; 2],
    left: usize,
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// A rise and a fall over 0 to 1, with a peak of 1 at `a / (a + b)`.
fn swell(x: f32, a: f32, b: f32) -> f32 {
    let peak = a / (a + b);
    (x / peak).powf(a) * ((1.0 - x) / (1.0 - peak)).powf(b)
}

impl BreathSynth {
    pub fn new() -> Self {
        BreathSynth {
            rng: Rng(0x2545_F491),
            body: Body::default(),
            volume: 0.0,
            effort: 0.0,
            air: 0.0,
            down: false,
            part: Part::Rest,
            time: 0.0,
            length: 0.3,
            strength: 1.0,
            shift: 1.0,
            flutter: 0.0,
            level: [0.0; 2],
            step: [0.0; 2],
            bands: Default::default(),
            gains: [[0.0; 4]; 2],
            left: 0,
        }
    }

    /// Follow this body from now on; `volume` 0 fades out and stops time.
    pub fn aim(&mut self, body: Body, volume: f32) {
        let sane = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        self.body = Body {
            kmh: sane(body.kmh),
            ..body
        };
        self.volume = sane(volume).min(4.0);
    }

    pub fn is_silent(&self) -> bool {
        self.volume == 0.0 && self.level.iter().all(|v| *v < 1e-4)
    }

    fn start(&mut self, part: Part, strength: f32) {
        let period = 60.0 / mix(CALM, HARD, self.effort);
        let length = match part {
            Part::In => period * 0.41,
            Part::Out => period * mix(0.44, 0.49, self.effort),
            Part::Rest => period * mix(0.15, 0.10, self.effort),
            Part::Gasp => 0.28,
            Part::Hold => f32::INFINITY,
            Part::Puff => mix(0.4, 0.7, strength),
            Part::Knocked => 0.32,
        };
        self.part = part;
        self.time = 0.0;
        self.length = length * (1.0 + 0.08 * self.rng.bi());
        self.strength = strength * (1.0 + 0.12 * self.rng.bi());
        self.shift = 1.0 + 0.05 * self.rng.bi();
    }

    /// The body's news, then the next part of the breath.
    fn live(&mut self) {
        let aim = 0.85 * (self.body.kmh / FULL_KMH).min(1.0).powf(0.8);
        let tau = if aim > self.effort { TIRE } else { RECOVER };
        self.effort += (aim - self.effort) * DT / tau;

        let before = self.air;
        self.air = if self.body.in_air { before + DT } else { 0.0 };
        let fell = self.body.fallen && !self.down;
        self.down = self.body.fallen;
        if fell {
            self.effort = (self.effort + 0.5).min(1.0);
            self.start(Part::Knocked, 1.0);
        } else if before < SHORT_HOP && self.air >= SHORT_HOP {
            // A breath already coming in is held too.
            if self.part != Part::In {
                self.start(Part::Gasp, 0.7);
            }
        } else if before >= SHORT_HOP && !self.body.in_air && !self.body.fallen {
            let long = (before / 3.0).min(1.0);
            self.effort = (self.effort + 0.2 * long).min(1.0);
            self.start(Part::Puff, mix(0.4, 1.0, long));
        }

        self.time += DT;
        if self.time >= self.length {
            let next = match self.part {
                Part::In | Part::Gasp if self.air >= SHORT_HOP => Part::Hold,
                Part::In | Part::Gasp => Part::Out,
                Part::Out | Part::Puff => Part::Rest,
                Part::Rest | Part::Hold => Part::In,
                Part::Knocked => Part::Gasp,
            };
            self.start(next, 1.0);
        }
    }

    fn update(&mut self) {
        if self.volume > 0.0 {
            self.live();
        }
        let x = (self.time / self.length).clamp(0.0, 1.0);
        let (e, s) = (self.effort, self.strength);
        // Breathing through the nose at rest, the mouth wide open at the end.
        let (side, flow) = match self.part {
            Part::In => (0, swell(x, 0.9, 0.5) * s * mix(0.2, 0.62, e)),
            Part::Out => (1, swell(x, 0.4, 1.3) * s * mix(0.22, 0.75, e)),
            Part::Gasp => (0, swell(x, 0.9, 0.5) * s * mix(0.5, 0.8, e)),
            Part::Puff => (1, swell(x, 0.12, 1.6) * s),
            Part::Knocked => (1, swell(x, 0.08, 1.4) * s * 1.3),
            Part::Rest | Part::Hold => (0, 0.0),
        };
        self.flutter += (self.rng.bi() - self.flutter) * 0.2;
        let flow = flow * (1.0 + 0.5 * self.flutter) * self.volume * LEVEL;
        let open = match self.part {
            Part::Puff | Part::Knocked | Part::Gasp => 1.0,
            _ => e,
        };
        let bend = if side == 0 {
            mix(0.95, 1.06, x)
        } else {
            mix(1.06, 0.92, x)
        };
        for (k, mouth) in [IN, OUT].iter().enumerate() {
            let to = if k == side { flow } else { 0.0 };
            // 12 ms: a part cut short does not click.
            self.step[k] = (to - self.level[k]) * (DT / 0.012) / CHUNK as f32;
            // The bands stay where they were while the breath dies down.
            if k != side {
                continue;
            }
            for (i, (fc, q, gain)) in mouth.iter().enumerate() {
                self.bands[k][i].set(fc * self.shift * bend, *q);
                let high = if i == 0 { 1.0 } else { mix(0.45, 1.0, open) };
                // Neighbours cancel out halfway unless one is turned over.
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                self.gains[k][i] = gain * high * side;
            }
        }
        self.left = CHUNK;
    }

    /// The next frame, the same for both ears: it is in the rider's head.
    pub fn frame(&mut self) -> f32 {
        if self.left == 0 {
            self.update();
        }
        self.left -= 1;
        let noise = self.rng.bi();
        let mut out = 0.0;
        for k in 0..2 {
            self.level[k] += self.step[k];
            let air = noise * self.level[k];
            for (band, gain) in self.bands[k].iter_mut().zip(self.gains[k]) {
                out += band.band(air) * gain;
            }
        }
        out
    }
}

/// From a flow of 1 to full scale.
const LEVEL: f32 = 0.72;

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut BreathSynth, seconds: f32) -> Vec<f32> {
        (0..(seconds * FS) as usize).map(|_| s.frame()).collect()
    }

    fn db(f: &[f32]) -> f32 {
        let sum: f64 = f.iter().map(|v| (*v as f64).powi(2)).sum();
        10.0 * ((sum / f.len() as f64).max(1e-20)).log10() as f32
    }

    fn ride(kmh: f32) -> Body {
        Body {
            kmh,
            ..Body::default()
        }
    }

    fn synth(kmh: f32, effort: f32) -> BreathSynth {
        let mut s = BreathSynth::new();
        s.aim(ride(kmh), 1.0);
        s.effort = effort;
        s
    }

    /// Breaths in over a minute.
    fn breaths(s: &mut BreathSynth) -> usize {
        let (mut n, mut last) = (0, s.part);
        for _ in 0..(60.0 / DT) as usize {
            run(s, DT);
            n += (s.part == Part::In && last != Part::In) as usize;
            last = s.part;
        }
        n
    }

    #[test]
    fn the_breath_quickens_and_deepens_with_effort() {
        let (mut calm, mut hard) = (synth(0.0, 0.0), synth(120.0, 0.85));
        let (a, b) = (db(&run(&mut calm, 20.0)), db(&run(&mut hard, 20.0)));
        println!("calm {a} dB, hard {b} dB");
        assert!(b > a + 8.0, "{a} {b}");
        let (a, b) = (breaths(&mut calm), breaths(&mut hard));
        assert!((13..=17).contains(&a) && (29..=37).contains(&b), "{a} {b}");
    }

    #[test]
    fn it_is_held_in_a_jump_and_let_out_on_landing() {
        for seconds in [1.5, 5.0] {
            let mut s = synth(80.0, 0.6);
            run(&mut s, 4.3);
            let air = Body {
                in_air: true,
                ..ride(80.0)
            };
            s.aim(air, 1.0);
            // At worst a whole breath in has to end first.
            run(&mut s, 1.4);
            let held = db(&run(&mut s, seconds - 1.4));
            assert!(held < -70.0, "{held}");
            s.aim(ride(80.0), 1.0);
            let out = db(&run(&mut s, 0.3));
            assert_eq!(s.part, Part::Puff);
            assert!(out > -32.0, "{out}");
        }
        // A small hop is nothing.
        let mut s = synth(80.0, 0.6);
        let air = Body {
            in_air: true,
            ..ride(80.0)
        };
        for _ in 0..50 {
            s.aim(air, 1.0);
            run(&mut s, 0.2);
            s.aim(ride(80.0), 1.0);
            run(&mut s, 0.1);
            assert!(matches!(s.part, Part::In | Part::Out | Part::Rest));
        }
    }

    #[test]
    fn a_fall_knocks_it_out_once() {
        let mut s = synth(60.0, 0.3);
        let down = Body {
            fallen: true,
            ..ride(20.0)
        };
        run(&mut s, 2.0);
        s.aim(down, 1.0);
        run(&mut s, 0.1);
        assert_eq!(s.part, Part::Knocked);
        assert!(s.effort > 0.7);
        run(&mut s, 0.4);
        for _ in 0..40 {
            run(&mut s, 0.1);
            assert_ne!(s.part, Part::Knocked);
        }
    }

    #[test]
    fn it_never_clips_nor_clicks_and_stops_in_pause() {
        let mut s = synth(150.0, 1.0);
        let mut peak = 0.0f32;
        for i in 0..40 {
            let body = Body {
                kmh: 150.0,
                in_air: i % 4 == 1,
                fallen: i % 8 == 6,
            };
            s.aim(body, 2.0);
            peak = run(&mut s, 0.7).iter().fold(peak, |m, v| m.max(v.abs()));
        }
        println!("peak {peak} at twice the volume");
        assert!(peak < 1.0, "{peak}");
        s.aim(ride(150.0), 0.0);
        run(&mut s, 0.3);
        assert!(s.is_silent());
        for v in [f32::NAN, f32::INFINITY, -5.0, 1e30] {
            s.aim(ride(v), v);
            assert!(run(&mut s, 0.5).iter().all(|x| x.is_finite()));
        }
    }

    /// `SSX3_BREATH_DEMO=<file.wav>`: rest, a run, two jumps, a fall, rest.
    #[test]
    fn demo() {
        let Some(path) = std::env::var_os("SSX3_BREATH_DEMO") else {
            return;
        };
        let mut s = BreathSynth::new();
        let mut pcm = Vec::new();
        for i in 0..48 * 100 {
            let t = i as f32 / 100.0;
            let kmh = match t {
                t if t < 8.0 => 0.0,
                t if t < 32.0 => ((t - 8.0) * 12.0).min(100.0),
                t if t < 34.0 => 20.0,
                _ => 0.0,
            };
            let body = Body {
                kmh,
                in_air: (18.0..19.5).contains(&t) || (25.0..28.5).contains(&t),
                fallen: (32.0..34.0).contains(&t),
            };
            s.aim(body, 1.0);
            for v in run(&mut s, 0.01) {
                pcm.extend(((v * 32767.0) as i16).to_le_bytes());
            }
        }
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + pcm.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(RATE.to_le_bytes());
        wav.extend((RATE * 2).to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend((pcm.len() as u32).to_le_bytes());
        wav.extend(pcm);
        std::fs::write(path, wav).unwrap();
    }
}
