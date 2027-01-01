# Trip Viz

Palettes, animated skies, a pulse and vibration, in time with the music. Code: `crates/ssx3/src/mods/trip_viz.rs` (settings, timing), `crates/ssx3-gfx/src/grade.rs` and `grade.wgsl` (the picture), `crates/ssx3-audio/src/beat.rs` (beat of songs played by the mods). Page "Trip Viz" of F2, off by default, never switched on by another mode.

Status 2027-01-01: tested without the game (unit tests, and the shader run on a software GPU). **Nothing seen, heard or felt in game yet.**

## The picture
- One pass on the finished 3D image, after the game's fog and colour filter and before the HUD, which keeps its colours. No texture, light, lightmap or track data changes, so it does not compete with what Free Solo does to the lightmaps: that comes first, this reads the result.
- Each pixel's brightness is read in a ramp of five colours. `colour` is the strength, `relief` adds contrast at the bright end: snow fills it, and slopes would otherwise all take the palette's last colour. "Inks" are four flat colours.
- 17 palettes: 5 calm, 6 vivid, 6 inks. The rule, checked by a test: the shadow stays dark and every step is lighter than the one before. The configuration keeps an index, so new palettes go at the end.
- Sky: where the depth buffer is empty (`docs/investigation/flare-occlusion.md`). The camera's rays give each pixel a direction, so aurora and stars stay in place when the view turns; the vortex stays ahead. With several players the sky keeps only the palette, as one camera is known.

## The music
- Game music: every frame of a ride, after `SSXAudioSystem_UpdateMusicIntensity` 0x28c8c8, `SongInstance_GetPositionMs` 0x2b2600 and `_GetBeatMs` 0x2b2690 under the sound's lock, as `MusicPlayer_GetMsToNextBeat` does. The sound already mixed but not heard (`audio_lead_frames`) is taken off.
- Songs of the mods: the player calls `ssx3_audio::beat::set` with its position in beats at each mixed block (`None` when it stops). That comes before the game's song.
- No tempo (full songs without one, music off): nothing pulses, and palettes change every 30 s.
- Palettes change on the first beat of a bar, after `bars` bars (16) and 12 s at least, over two bars, at random among the chosen family.
- The pulse rises over 90 ms and falls slowly, stronger on the first beat; it swells the highlights and zooms by 2% at most. Two pulses are at least 0.34 s apart whatever the tempo: under three a second, for photosensitivity. There is no flash.

## Vibration
On a beat the large motor of the first controller runs 0.1 s. It goes through the game's own `scePadSetActDirect` 0x400190, so that what drives the real controller (`rumble.rs`, PR 1) needs no change and must be on. The stronger of the game's motor and ours wins; the small motor stays the game's. The module must stay last in `MODULES`, for its hook to run first.

## Judging a palette without the game
```
SSX3_GRADE_IMAGE=in.png SSX3_GRADE_OUT=out.png SSX3_GRADE="<29 floats>" \
  cargo test -p ssx3-gfx --lib a_given_picture
```
The floats are the fields of `Grade` in order; transparent pixels are the sky. Captures of the game never go in the repository.

## To check in game
1. The HUD keeps its colours; menus and the lodge are untouched.
2. The sky's mask: does the sky model leave the depth buffer empty on every track? If not, no aurora shows.
3. The beat: whether the position restarts at each slice of a song (the bar count would then be wrong), and the delay between sound and light.
4. Readability on night tracks: lower `relief` if they get too dark.
5. The motor at 0.4, over a cable.

## Ideas for later
- Sections and drops: `song.json` could name them (bar, strength), and `Beat` carry them; the game's songs have a control value (`music.md`) that falls at each wipeout.
- Colours that follow speed, jumps and combos. A palette button during the ride (L3 is taken by the view from the head).
