# Sound effects

What the game plays today and what could be improved. Study only: nothing here is coded or checked
in game. PS2 build, facts read in this repository's code; ideas are marked as such.

## Today

| Family | What the game does | Where |
|---|---|---|
| Wind | One looped sample, only in jumps predicted above 2 s; only its volume changes | `StartAmbienceLoop` 0x2910e0, `UpdateMusicIntensity` 0x28c8c8 |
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

## Ideas, in suggested order

1. **Wind** that follows real speed, with gusts and whistle in the air and a light breeze at rest.
2. **Free Solo mix**: arcade effects, crowd and countdown off; wind, board and voices kept.
3. **Volumes per family** in the F2 overlay.
4. **Reverb by place**: tunnels, forest, open peak. Needs a map of the zones.
5. **HD replacements** of samples from a user folder. No game sound goes in the repository.

Each one is a Legacy / New option, in `crates/ssx3/src/mods/audio_engine.rs`. A 48 kHz source can be
mixed where `ssx3-ps2/src/snd_native.rs::run_tick` pushes its frames.

## Open source for the wind

| Project | Licence | Use |
|---|---|---|
| [stormsynth](https://github.com/mrmario2202/stormsynth) | MIT | Recommended. C++ single header, no samples; wind speed, gusts, whistle, `Snow` preset. Port the wind part to Rust |
| [fundsp](https://github.com/SamiPerttu/fundsp) | MIT or Apache-2.0 | Rust audio library, to write our own |
| [Sound Design Toolkit](https://github.com/SkAT-VG/SDT) | GPLv3 | Not used: this repository is MIT |
| [garjan](https://github.com/MacCracken/garjan) | GPLv3 | Not used, same reason |

A port of stormsynth must keep its MIT notice and be credited here.
