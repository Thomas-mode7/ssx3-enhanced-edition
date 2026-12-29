# Music: how a song is built and driven

Status 2026-12-29. **[code]**: read in this port. **[xbox]**: measured by koenhendriks on the Xbox
PAL version. Not checked against the PS2 disc yet.

## Structure

- A song is a map (`.mpf`) of one-measure slices (`.mus`). At the end of a slice, the first branch
  whose range holds the control value (0-127) picks the next one [xbox].
- Typical ranges: 0-50, 50-100, 100-127 [xbox]. They replace each other; they are not stacked stems.
- Second layer: a loop bank ("airloop") of 16-64 one-beat sounds plus two stingers of 4-9 beats, on
  its own PATH track `0x11000002` [xbox; track also in code].
- Third layer: the wind loop (`wind_volume`) [code].

## Control value [code]

`SSXAudioSystem_UpdateMusicFadeIn` (0x28f000), `audio_update.rs`: a ramp over 800, 1000 or 1200
frames at 60 Hz, by the rider's overall rating (below 4, 4-7, 8 and up). Score does not feed it.
Reset by a wipeout (0x2961f0), a rider reset (0x29a220) and a song start (0x28cf98).

## Events

| Event | When | Source |
|---|---|---|
| 0 / 36 / 10 | start / load / run ends | xbox |
| N, N+1 | enter and leave a course music zone (0x28d630, 0x28d7d8) | code, xbox |
| 7, 8 | take-off and landing of a long jump | code |
| 18 | switch to the next song, after a 2 s fade | code |

`SSXAudioSystem_UpdateMusicIntensity` (0x28c8c8), `bankmanager_2.rs`: for a jump predicted above
2 s, the song's volume drops while the loops and the wind rise. The loops also need `DUCKTOLOOPS`,
no active zone, neither of two event groups, and an air time above a threshold kept in game data
(0x49eb1c). The Xbox research saw the loops in the pause menu, not in the air: **to settle in game**.

## Beat

`MusicPlayer_GetMsToNextBeat` (0x2b4920) uses the `BPM` of `music.inf`; added songs need their own.

## Output

The EE mixes at 36 kHz and is resampled to 48 kHz (`ssx3-snd/src/output.rs`). A native player for
custom songs can mix at 48 kHz where `snd_native.rs::run_tick` pushes frames to `ssx3_audio::Sink`,
following the control value and the events above.

## DJ and language [code]

- The DJ is off when volume control 2 is zero (`is_dj_speech_on`, 0x29f0d8).
- `SSXAudioSystem_SetLanguage` (0x29ed90) mounts one of four speech archives, if it exists on disc.
- Song announcements use `SEDVALUE`; an added song has no line.

## Credits

- [koenhendriks, SSX3-recomp, `music-research` branch](https://github.com/koenhendriks/SSX3-recomp/tree/music-research)
  (`docs/MUSIC.md`): map format, events, loop bank.
- [DouglasHalse, SSX3SongCreator](https://github.com/DouglasHalse/SSX3SongCreator) (MIT): song
  arrangement tool built on that research.
