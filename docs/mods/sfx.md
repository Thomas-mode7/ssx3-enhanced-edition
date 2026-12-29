# Sound effects

What the game plays today and what could be improved. PS2 build, facts read in this repository's
code. Only the wind is coded; nothing has been checked in game yet.

## Today

| Family | What the game does | Where |
|---|---|---|
| Wind (Legacy) | One looped sample, only in jumps predicted above 2 s; only its volume changes | `StartAmbienceLoop` 0x2910e0, `UpdateMusicIntensity` 0x28c8c8 |
| Board | Three loops per rider: base glide, surface, edge; volume and pitch follow speed, pressure, edging, braking | `ssx3-game-sound/src/board_loops.rs` |
| Takeoff, landing | One sample per surface for the takeoff; landing volume from a curve | 0x294170, 0x2948d0 |
| Rails | Rail slides use the surface loop with a rail sound type; one sample on a rail change | 0x292da0, 0x299b70 |
| Falls, walls | Impact (pitch follows force), slide, wall hit | 0x29e590, 0x29e970, 0x296088 |
| Boost, tricks | Boost start and empty, trick meter, landed trick, multiplier | 0x298d90, 0x299368, 0x29b0e0, 0x29b430, 0x29ced8 |
| Crowd | Anticipates jumps over 2 s, reacts to landings in three sizes | `CrowdAudio_*` 0x2a4ba8-0x2a77c8 |
| World | Avalanche rumble (volume from the avalanche's state), thunder, up to 30 object loops | 0x29def0, 0x291438, 0x297fa0 |
| Race | Countdown beep, start gate, first-place sting | 0x29c420, 0x29c7b0, 0x299e28 |
| Voices | Effort grunts, scaled by speed | 0x29f660 |

- Volume controls: 5 general effects, 6 board loops, 9 arcade effects (rail change, trick meter).
  `SetSfxSubChannelsEnabled` (0x2875d0) mutes 9 and 10 alone.
- SPU2 reverb seems to be off for the whole game (`docs/investigation/phase3-sound.md`, inferred).
- The rider's speed is available to the audio code: `GetRiderSpeedVolume` 0x290c40.

## The New wind

F2 overlay, "Vent": Legacy (default) or New, with a volume. `wind.rs` holds the hooks, `wind_synth.rs`
the sound, a Rust port of the wind of stormsynth (commit `c8eb183`).

- After `UpdateMusicIntensity` (each frame with a game loaded), it reads the leading local rider's
  speed, whether they are in the air, and effects control 5, which the original wind follows too.
- Speed raises the level, the pitch and the pace of the gusts, up to 130 km/h. A jump adds gusts and
  whistle over 0.7 s, so small bumps do not count. At rest, a breeze.
- In New, `StartAmbienceLoop` does nothing, so the two winds never play together.
- `ssx3_audio::mix` adds it at 48 kHz just before the sink, in every speaker layout but the 5.1 centre
  and bass. It fades out in pause, in menus and while loading.
- Two players: one wind, that of the leading player.
- `SSX3_WIND_DEMO=out.wav cargo test -p ssx3 --lib wind_synth::tests::demo` writes a 30 s ride.

To settle in game: level against the music and the board, `FULL_KMH`, the whistle, replays.

## Ideas, in suggested order

1. **Free Solo mix**: arcade effects, crowd and countdown off; wind, board and voices kept.
2. **Volumes per family** in the F2 overlay.
3. **Reverb by place**: tunnels, forest, open peak. Needs a map of the zones.
4. **HD replacements** of samples from a user folder. No game sound goes in the repository.

Each one is a Legacy / New option, in `crates/ssx3/src/mods/audio_engine.rs`. A 48 kHz source can be
mixed where `ssx3-ps2/src/snd_native.rs::run_tick` pushes its frames.

## Open source for the wind

| Project | Licence | Use |
|---|---|---|
| [stormsynth](https://github.com/mrmario2202/stormsynth) | MIT | Used. C++ single header, no samples; its wind is ported to Rust, notice in `wind_synth.rs` |
| [fundsp](https://github.com/SamiPerttu/fundsp) | MIT or Apache-2.0 | Not needed |
| [Sound Design Toolkit](https://github.com/SkAT-VG/SDT) | GPLv3 | Not used: this repository is MIT |
| [garjan](https://github.com/MacCracken/garjan) | GPLv3 | Not used, same reason |
