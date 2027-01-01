// SPDX-License-Identifier: MIT
//! Songs made of tracks that play together (stems), and the player that lets
//! them in and out with the ride. Folder format: `docs/mods/free-solo-music.md`.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use ssx3_audio::beat::Beat;
use symphonia::core::errors::Error;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;

pub const RATE: u32 = 48_000;

/// What a track does in a jump.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Air {
    /// Plays on as on the ground.
    #[default]
    Keep,
    /// Leaves until the landing.
    Drop,
    /// Plays in the air only.
    Only,
}

#[derive(Debug, Deserialize)]
struct SongFile {
    title: Option<String>,
    bpm: f64,
    #[serde(default = "four")]
    beats_per_bar: u32,
    /// Times the song goes round before the next one.
    #[serde(default = "two")]
    loops: u32,
    /// Where the next rounds start, in seconds: what comes before is an intro.
    #[serde(default)]
    loop_start: f64,
    layers: Vec<LayerFile>,
}

#[derive(Debug, Deserialize)]
struct LayerFile {
    file: String,
    /// The energy (0 to 1) the track comes in at.
    #[serde(default)]
    from: f32,
    #[serde(default)]
    air: Air,
    #[serde(default = "unity")]
    gain: f32,
}

fn four() -> u32 {
    4
}

fn two() -> u32 {
    2
}

fn unity() -> f32 {
    1.0
}

pub struct Layer {
    pcm: Vec<[i16; 2]>,
    from: f32,
    air: Air,
    gain: f32,
    /// Heard now, and wanted (0 or 1).
    level: f32,
    target: f32,
}

pub struct Song {
    pub title: String,
    layers: Vec<Layer>,
    frames: usize,
    /// Frames per beat.
    beat: f64,
    beats_per_bar: u64,
    loops: u32,
    loop_start: usize,
    /// The tempo is the song's own, not a stand-in.
    has_tempo: bool,
}

/// Longest song read (all its tracks are in memory).
const MAX_SECONDS: usize = 900;
const EXTENSIONS: [&str; 4] = ["wav", "flac", "ogg", "mp3"];

/// A whole sound file at [`RATE`].
fn read_pcm(path: &Path) -> Result<Vec<[i16; 2]>, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let (rate, pcm) = decode(path).map_err(|e| format!("{name}: {e}"))?;
    if pcm.is_empty() {
        return Err(format!("{name}: no sound"));
    }
    Ok(if rate == RATE {
        pcm
    } else {
        resample(&pcm, rate)
    })
}

fn decode(path: &Path) -> Result<(u32, Vec<[i16; 2]>), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, Default::default(), Default::default())
        .map_err(|e| e.to_string())?;
    let track = format.default_track(TrackType::Audio).ok_or("no sound")?;
    let id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio());
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params.ok_or("no sound")?, &Default::default())
        .map_err(|e| e.to_string())?;
    let (mut rate, mut pcm) = (0, Vec::new());
    let mut block: Vec<i16> = Vec::new();
    while let Some(packet) = format.next_packet().map_err(|e| e.to_string())? {
        if packet.track_id != id {
            continue;
        }
        let sound = match decoder.decode(&packet) {
            Ok(s) => s,
            // A damaged packet is skipped, as players do.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let channels = sound.spec().channels().count();
        rate = sound.spec().rate();
        sound.copy_to_vec_interleaved(&mut block);
        match channels {
            1 => pcm.extend(block.iter().map(|v| [*v, *v])),
            2 => pcm.extend(block.chunks_exact(2).map(|v| [v[0], v[1]])),
            n => return Err(format!("{n} channels, 1 or 2 expected")),
        }
        if !(8_000..=192_000).contains(&rate) || pcm.len() > MAX_SECONDS * rate as usize {
            return Err(format!("{rate} Hz, or over {MAX_SECONDS} s"));
        }
    }
    Ok((rate, pcm))
}

/// Windowed-sinc conversion to [`RATE`].
fn resample(pcm: &[[i16; 2]], rate: u32) -> Vec<[i16; 2]> {
    const HALF: i64 = 16;
    const PHASES: usize = 512;
    let step = rate as f64 / RATE as f64;
    let cut = (1.0 / step).min(1.0) * 0.96;
    let table: Vec<[f32; 2 * HALF as usize]> = (0..PHASES)
        .map(|p| {
            std::array::from_fn(|k| {
                let x = k as f64 - (HALF - 1) as f64 - p as f64 / PHASES as f64;
                let a = std::f64::consts::PI * x;
                let sinc = if x == 0.0 { cut } else { (a * cut).sin() / a };
                let window = 0.5 + 0.5 * (a / HALF as f64).cos();
                (sinc * window) as f32
            })
        })
        .collect();
    let frames = (pcm.len() as f64 / step).round() as usize;
    (0..frames)
        .map(|i| {
            let at = i as f64 * step;
            let taps = &table[((at.fract() * PHASES as f64) as usize).min(PHASES - 1)];
            let first = at as i64 - (HALF - 1);
            let mut sum = [0.0f32; 2];
            for (k, t) in taps.iter().enumerate() {
                let n = usize::try_from(first + k as i64).ok();
                if let Some(v) = n.and_then(|n| pcm.get(n)) {
                    sum[0] += v[0] as f32 * t;
                    sum[1] += v[1] as f32 * t;
                }
            }
            sum.map(|v| v.round() as i16)
        })
        .collect()
}

fn is_sound(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The songs of a folder, by name: folders with a `song.json`, and lone files.
pub fn find(dir: &Path) -> Vec<PathBuf> {
    let mut songs: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.join("song.json").is_file() || (p.is_file() && is_sound(p)))
        .collect();
    songs.sort();
    songs
}

impl Song {
    pub fn load(path: &Path) -> Result<Song, String> {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        if path.is_file() {
            let layer = Layer::new(read_pcm(path)?, 0.0, Air::Keep, 1.0);
            // Without a tempo, one-second "bars" pace the fades.
            let mut song = Song::new(name.into(), 60.0, 1, 1, vec![layer])?;
            song.has_tempo = false;
            return Ok(song);
        }
        let text = std::fs::read_to_string(path.join("song.json"))
            .map_err(|e| format!("{name}/song.json: {e}"))?;
        let f: SongFile =
            serde_json::from_str(&text).map_err(|e| format!("{name}/song.json: {e}"))?;
        let mut layers = Vec::new();
        for l in f.layers {
            // A name, not a path: nothing outside the song's folder is read.
            if Path::new(&l.file).components().count() != 1 || l.file.contains(['/', '\\', ':']) {
                return Err(format!("{name}: \"{}\" is not a file name", l.file));
            }
            let pcm = read_pcm(&path.join(&l.file)).map_err(|e| format!("{name}/{e}"))?;
            layers.push(Layer::new(pcm, l.from, l.air, l.gain));
        }
        let title = f.title.unwrap_or_else(|| name.to_string());
        let mut song = Song::new(title, f.bpm, f.beats_per_bar, f.loops, layers)
            .map_err(|e| format!("{name}: {e}"))?;
        song.loop_start = (f.loop_start.max(0.0) * RATE as f64).round() as usize;
        if song.loop_start >= song.frames {
            return Err(format!("{name}: the loop starts after the end"));
        }
        Ok(song)
    }

    fn new(
        title: String,
        bpm: f64,
        beats_per_bar: u32,
        loops: u32,
        layers: Vec<Layer>,
    ) -> Result<Song, String> {
        let frames = layers.first().ok_or("no track")?.pcm.len();
        if let Some(i) = layers.iter().position(|l| l.pcm.len() != frames) {
            return Err(format!(
                "track {} has {} samples and the first {frames}: they must be equal",
                i + 1,
                layers[i].pcm.len()
            ));
        }
        if !(20.0..=400.0).contains(&bpm) {
            return Err(format!("{bpm} BPM"));
        }
        Ok(Song {
            title,
            layers,
            frames,
            beat: 60.0 * RATE as f64 / bpm,
            beats_per_bar: beats_per_bar.clamp(1, 16) as u64,
            loops: loops.max(1),
            loop_start: 0,
            has_tempo: true,
        })
    }
}

impl Layer {
    fn new(pcm: Vec<[i16; 2]>, from: f32, air: Air, gain: f32) -> Layer {
        let sane = |v: f32, d: f32| if v.is_finite() { v } else { d };
        Layer {
            pcm,
            from: sane(from, 0.0).clamp(0.0, 1.0),
            air,
            gain: sane(gain, 1.0).clamp(0.0, 4.0),
            level: 0.0,
            target: 0.0,
        }
    }

    fn wanted(&self, energy: f32, in_air: bool) -> bool {
        // A track already in stays until the energy is clearly lower.
        let on = self.from == 0.0 || energy >= self.from - 0.08 * self.target;
        match self.air {
            Air::Keep => on,
            Air::Drop => on && !in_air,
            Air::Only => on && in_air,
        }
    }
}

/// The speed at which every track is in, and how fast the energy follows (s).
const FULL_KMH: f32 = 90.0;
const RISE: f32 = 8.0;
const FALL: f32 = 10.0;
/// Fade when the game pauses or comes back.
const GATE: f32 = 0.08;

#[derive(Default)]
pub struct Player {
    song: Option<Song>,
    pos: usize,
    pass: u32,
    beat: u64,
    energy: f32,
    kmh: f32,
    in_air: bool,
    /// The volume heard, and wanted (0: paused).
    gate: f32,
    volume: f32,
}

impl Player {
    pub fn play(&mut self, song: Song) {
        (self.pos, self.pass, self.beat) = (0, 0, u64::MAX);
        self.song = Some(song);
    }

    pub fn needs_song(&self) -> bool {
        self.song.is_none()
    }

    /// Drop the song once it is inaudible: the next one starts instead.
    pub fn stop_if_silent(&mut self) {
        if self.gate == 0.0 {
            self.song = None;
        }
    }

    pub fn aim(&mut self, kmh: f32, in_air: bool) {
        self.kmh = if kmh.is_finite() { kmh } else { 0.0 };
        self.in_air = in_air;
    }

    /// Where the next frame is in the song; `None` in pause or without a tempo.
    pub fn beat(&self) -> Option<Beat> {
        let song = self.song.as_ref().filter(|s| s.has_tempo)?;
        if self.gate == 0.0 && self.volume == 0.0 {
            return None;
        }
        // Whole beats a round, so that each one starts on a beat.
        let round = ((song.frames - song.loop_start) as f64 / song.beat).round();
        Some(Beat {
            beats: self.pass as f64 * round + self.pos as f64 / song.beat,
            beat_ms: (song.beat * 1000.0 / RATE as f64) as f32,
            bar: song.beats_per_bar as u32,
        })
    }

    /// 0 holds the song where it is.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = if volume.is_finite() {
            volume.clamp(0.0, 4.0)
        } else {
            0.0
        };
    }

    /// The next stereo frame, 1.0 being full scale.
    pub fn frame(&mut self) -> [f32; 2] {
        let step = 1.0 / (GATE * RATE as f32);
        self.gate += (self.volume - self.gate).clamp(-step, step);
        let Some(song) = &mut self.song else {
            return [0.0; 2];
        };
        if self.gate == 0.0 {
            return [0.0; 2];
        }
        let to = (self.kmh / FULL_KMH).clamp(0.0, 1.0);
        let tau = if to > self.energy { RISE } else { FALL };
        self.energy += (to - self.energy) / (tau * RATE as f32);

        // Tracks come in on the bar; a jump and its landing act on the beat.
        let beat = (self.pos as f64 / song.beat) as u64;
        if beat != self.beat {
            let first = self.beat == u64::MAX;
            let bar = beat.is_multiple_of(song.beats_per_bar);
            self.beat = beat;
            for l in &mut song.layers {
                if bar || l.air != Air::Keep {
                    let was_in = l.target > 0.0;
                    let on = l.wanted(self.energy, self.in_air);
                    // Off the bar, only the jump may bring a track in.
                    if bar || !on || was_in || l.air == Air::Only || self.energy >= l.from {
                        l.target = on as u32 as f32;
                    }
                }
                if first {
                    l.level = l.target;
                }
            }
        }
        // Slow, soft changes: a bar on the ground, two beats around a jump.
        let bar = (1.0 / (song.beat * song.beats_per_bar as f64)) as f32;
        let jump = (0.5 / song.beat) as f32;
        let mut out = [0.0f32; 2];
        for l in &mut song.layers {
            let fade = if l.air == Air::Keep { bar } else { jump };
            l.level += (l.target - l.level).clamp(-fade, fade);
            if l.level > 0.0 {
                let [a, b] = l.pcm[self.pos];
                let g = l.level * l.gain / 32768.0;
                out[0] += a as f32 * g;
                out[1] += b as f32 * g;
            }
        }
        // The last bar of the last round fades out.
        let left = song.frames - self.pos;
        let tail = (song.beat * song.beats_per_bar as f64) as usize;
        let mut g = self.gate;
        if self.pass + 1 == song.loops && left < tail {
            g *= left as f32 / tail as f32;
        }
        self.pos += 1;
        if self.pos == song.frames {
            self.pos = song.loop_start;
            self.pass += 1;
            if self.pass == song.loops {
                self.song = None;
            }
        }
        out.map(|v| v * g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEAT: usize = RATE as usize / 2;
    const BAR: usize = 4 * BEAT;

    fn layer(v: f32, from: f32, air: Air) -> Layer {
        let v = (v * 32768.0) as i16;
        Layer::new(vec![[v, -v]; 4 * BAR], from, air, 1.0)
    }

    /// 120 BPM, 4 bars: a base (0.1), drums from half the energy (0.2) that
    /// leave in the air, and an air track (0.4).
    fn player(loops: u32) -> Player {
        let layers = vec![
            layer(0.1, 0.0, Air::Keep),
            layer(0.2, 0.5, Air::Drop),
            layer(0.4, 0.0, Air::Only),
        ];
        let mut p = Player::default();
        p.play(Song::new("t".into(), 120.0, 4, loops, layers).unwrap());
        p.set_volume(1.0);
        p
    }

    fn run(p: &mut Player, frames: usize) -> f32 {
        (0..frames).fold(0.0, |_, _| p.frame()[0])
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} for {b}");
    }

    #[test]
    fn tracks_follow_the_ride_on_the_bar_and_the_beat() {
        let mut p = player(100);
        near(run(&mut p, BAR), 0.1);
        // Fast: the drums wait for a bar after the energy has risen.
        p.aim(200.0, false);
        near(run(&mut p, BAR), 0.1);
        near(run(&mut p, 5 * BAR), 0.3);
        // A jump: drums out and air in, softly from the next beat.
        run(&mut p, BEAT / 2);
        p.aim(200.0, true);
        near(run(&mut p, BEAT / 4), 0.3);
        let middle = run(&mut p, BEAT);
        assert!(middle > 0.31 && middle < 0.49, "{middle}");
        near(run(&mut p, 2 * BEAT), 0.5);
        // The landing brings the drums back.
        p.aim(200.0, false);
        near(run(&mut p, 3 * BEAT), 0.3);
        // Stopped: only the base stays.
        p.aim(0.0, false);
        near(run(&mut p, 12 * BAR), 0.1);
    }

    #[test]
    fn the_beat_goes_on_over_the_rounds_and_stops_in_pause() {
        let mut p = player(2);
        run(&mut p, 4 * BAR + BEAT / 2);
        let b = p.beat().unwrap();
        assert!((b.beats - 16.5).abs() < 1e-9, "{b:?}");
        assert_eq!(b.bar, 4);
        assert!((b.beat_ms - BEAT as f32 / 48.0).abs() < 1e-3);
        p.set_volume(0.0);
        run(&mut p, BEAT);
        assert_eq!(p.beat(), None);
        p.set_volume(1.0);
        p.song.as_mut().unwrap().has_tempo = false;
        assert_eq!(p.beat(), None);
    }

    #[test]
    fn an_intro_is_heard_once() {
        let mut p = player(2);
        p.song.as_mut().unwrap().loop_start = 3 * BAR;
        run(&mut p, 4 * BAR);
        assert_eq!((p.pos, p.pass), (3 * BAR, 1));
        run(&mut p, BAR);
        assert!(p.needs_song());
    }

    #[test]
    fn a_pause_holds_the_song_and_the_end_frees_the_player() {
        let mut p = player(1);
        run(&mut p, BEAT);
        p.set_volume(0.0);
        near(run(&mut p, BEAT), 0.0);
        let held = p.pos;
        run(&mut p, BEAT);
        assert_eq!(p.pos, held);
        p.set_volume(1.0);
        run(&mut p, 3 * BAR);
        assert!(!p.needs_song());
        run(&mut p, BAR);
        assert!(p.needs_song());
        assert_eq!(p.frame(), [0.0; 2]);
    }

    #[test]
    fn the_loop_has_no_gap() {
        let mut p = player(3);
        run(&mut p, BAR);
        for _ in 0..6 * BAR {
            near(p.frame()[0], 0.1);
        }
    }

    /// A 16-bit stereo file of `f(i)` on both sides.
    fn wav(path: &Path, rate: u32, frames: usize, f: impl Fn(usize) -> f64) {
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + 4 * frames as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend([1, 0, 2, 0]);
        b.extend(rate.to_le_bytes());
        b.extend((rate * 4).to_le_bytes());
        b.extend([4, 0, 16, 0]);
        b.extend(b"data");
        b.extend((4 * frames as u32).to_le_bytes());
        for i in 0..frames {
            let v = ((f(i) * 32767.0) as i16).to_le_bytes();
            b.extend(v);
            b.extend(v);
        }
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn another_rate_keeps_its_length_and_pitch() {
        let tone = |rate: f64| {
            move |i: usize| (i as f64 * 1000.0 * std::f64::consts::TAU / rate).sin() / 2.0
        };
        let path = std::env::temp_dir().join(format!("ssx3-rate-{}.wav", std::process::id()));
        wav(&path, 44_100, 44_100, tone(44_100.0));
        let pcm = read_pcm(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(pcm.len(), RATE as usize);
        for (i, v) in pcm.iter().enumerate().skip(100).take(47_000) {
            let want = tone(RATE as f64)(i) * 32767.0;
            assert!(
                (v[0] as f64 - want).abs() < 200.0,
                "{i}: {} for {want}",
                v[0]
            );
        }
    }

    /// `SSX3_SONG=<file>`: read a real one (MP3, Ogg, FLAC).
    #[test]
    fn a_given_song_is_read() {
        if let Some(path) = std::env::var_os("SSX3_SONG") {
            let song = Song::load(Path::new(&path)).unwrap();
            println!("{}: {} frames", song.title, song.frames);
        }
    }

    #[test]
    fn a_folder_is_read_and_its_mistakes_are_named() {
        let dir = std::env::temp_dir().join(format!("ssx3-stems-{}", std::process::id()));
        let song = dir.join("b song");
        std::fs::create_dir_all(&song).unwrap();
        wav(&dir.join("a.wav"), RATE, 100, |_| 0.5);
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        wav(&song.join("one.wav"), RATE, 100, |_| 0.5);
        wav(&song.join("two.wav"), RATE, 101, |_| 0.5);
        let json = |files: &[&str]| {
            let l: Vec<_> = files
                .iter()
                .map(|f| format!(r#"{{"file": "{f}"}}"#))
                .collect();
            let text = format!(r#"{{"bpm": 168, "layers": [{}]}}"#, l.join(","));
            std::fs::write(song.join("song.json"), text).unwrap();
            Song::load(&song)
        };
        let s = json(&["one.wav"]).unwrap();
        assert_eq!((s.title.as_str(), s.frames), ("b song", 100));
        assert_eq!(s.layers[0].pcm[0], [16383; 2]);
        for (files, says) in [
            (vec!["one.wav", "two.wav"], "equal"),
            (vec!["song.json"], "song.json"),
            (vec!["../a.wav"], "not a file name"),
            (vec!["none.wav"], "none.wav"),
            (vec![], "no track"),
        ] {
            let e = json(&files).err().unwrap();
            assert!(e.contains(says), "{e}");
        }
        assert_eq!(find(&dir), [dir.join("a.wav"), song]);
        assert!(Song::load(&dir.join("a.wav")).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
