# Free Solo (from the code, not yet seen in game)

A relaxed free ride: the mountain without the show. Code: `crates/ssx3/src/mods/free_solo.rs`, page "Free Solo" of the F2 overlay, off by default.

**When.** Mods on, `free_solo.enabled`, and a free ride being played: mode byte `0x535c10` = 4 and kind byte `0x535c11` = 0. Races and other modes are untouched. Other modules ask `free_solo::playing(c)`.

**What it does**
- Halos of spots and neons: `LensFX_AddSources` 0x2e2ff8 is skipped. The sun is drawn from elsewhere and stays.
- **Metro City (`BRA2`) keeps its scenery as it is**, by request. The track is read from `0x535c08` and from the section manager (`+0x1bc`), as free ride goes from one track to the next.
- Voices: `IsDJSpeechOn` 0x29f0d8 and `IsArcadeSpeechOn` 0x29f160 answer no. Music is left to the music module.
- Minimal HUD: during `cOVStateHUD1P_Render` 0x1ec3f8 only, the game's own "HUD hidden" option (top bits of `0x535610`) is set, then put back, so it never reaches a save. Messages remain. During a challenge the HUD stays, for its counters.
- View from the head: **only L3 turns it on**, and L3 again turns it off; each ride starts with the game's camera. It counts when L3 is released, and not if R3 was pressed too (L3+R3 opens the overlay). L3 alone has no function in the original game according to gondee's guide (credits below).

**The view.** After `GameCamera_ComputeView` 0x15e668, on the chase camera only (scripts and finish keep theirs). Eyes 20 units ahead of the head bone (`bone_head`) and 8 above. With the horizon locked it looks along the smoothed velocity, without roll; slowly, along the board, in the sense of the last heading (riding switch does not turn the view). Unlocked, it follows the body, flips included. The game's `CameraBase_UpdateMatrices` 0x15d928 makes the matrix; its quaternion is the inverse of the usual one, on axes x forward, y left, z up. The field of view is the game's.

**Not done**
- Neon tubes, signs, arches, fireworks and ground markings are ordinary world instances, without names in the code: listing them needs the game running.
- Lights the renderer takes from lamps (`crates/ssx3-render/src/world_casters.rs`) still reach the snow.

**To check in game**: the eyes' position (head or hat in the picture?), comfort of the smoothing, halos off outside Metro City and on inside, the HUD during a challenge, L3+R3 not changing the view.

## Credits
Button list: gondee, [SSX 3 Complete FAQ](https://gamefaqs.gamespot.com/ps2/914646-ssx-3/faqs/26460), GameFAQs.
