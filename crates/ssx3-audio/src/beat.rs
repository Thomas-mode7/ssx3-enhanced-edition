//! Where a song that the front end plays itself is, in beats, for whatever
//! follows it (lights, vibration). The player says it as it mixes; readers
//! get it brought up to the present.

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    /// Beats since the song began.
    pub beats: f64,
    pub beat_ms: f32,
    /// Beats in a bar.
    pub bar: u32,
}

/// Without news for this long, the song has stopped.
const STALE: Duration = Duration::from_millis(300);

static BEAT: Mutex<Option<(Beat, Instant)>> = Mutex::new(None);

/// The song's position in the sound being mixed now; `None`: nothing with a
/// known tempo is playing.
pub fn set(beat: Option<Beat>) {
    let beat = beat.filter(|b| b.beats.is_finite() && b.beat_ms > 0.0);
    *BEAT.lock().unwrap_or_else(|e| e.into_inner()) = beat.map(|b| (b, Instant::now()));
}

/// The position now, in the sound being mixed (heard a little later).
pub fn get() -> Option<Beat> {
    let (b, at) = (*BEAT.lock().unwrap_or_else(|e| e.into_inner()))?;
    let age = at.elapsed();
    (age < STALE).then_some(Beat {
        beats: b.beats + age.as_secs_f64() * 1000.0 / b.beat_ms as f64,
        ..b
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_position_moves_on_and_ends() {
        let b = Beat {
            beats: 8.0,
            beat_ms: 500.0,
            bar: 4,
        };
        set(Some(b));
        let now = get().unwrap().beats;
        assert!((8.0..8.6).contains(&now), "{now}");
        set(Some(Beat { beat_ms: 0.0, ..b }));
        assert_eq!(get(), None);
    }
}
