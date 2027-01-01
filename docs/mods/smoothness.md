# Smoothness: ideas and findings

As of 2026-12-29, read from `main`. Parts A and D, and some of C, are written in code. The game has not been
run (that needs the disc image): the findings come from the code, the gains are still to be measured.
See also `controls.md` (punch, rails) and `visual-aids.md` (Out of Bounds, minimap,
snowflakes).

## Already in place, do not redo

- Real 60/120/144/240 Hz without interpolation (`SSX3_TICK_HZ`), pacer locked to the display when the
  game's rate is a multiple or a divisor of it.
- Catch-up when the machine is too slow, without audio gaps (`SSX3_CATCHUP`).
- Shaders precompiled and kept between launches; fallback compilation in the background.
- Intro videos skipped (`SSX3_SKIP_MOVIES=1`), memory card messages shortened.
- Boot straight into an event (`SSX3_EVENT`), without title or menus.

## Requests (2026-12-29)

**A. No cutscene before an event.** The rider takes their place, cut to the screen that announces the
event, Cross, countdown. This is already the game's order, with the cutscene on top:

| Game state | Role | To do |
|---|---|---|
| 1 `PreRaceLoad` | loads the riders, then plays the cutscene (script list 0) | skip it |
| 2 `PreRaceMenu` | announcement screen, world frozen, waits for Cross | keep |
| 3 `Countdown` | countdown, then start | keep |

- Hook: `pre_race_wait_scripts` in `ssx3-game-fe/src/festatesskip.rs` (0x2343b0, phase 3), which
  starts list 0 and waits for its end. Do not skip the rest of the function: it places the riders
  (`AI_RESET_RIDERS_DEFAULT`) and hands over.
- Use the skip the game provides, `ScriptList_SkipCurrent` (0x276f48,
  `ssx3-game-scripter/src/datamanager.rs`), which stops scripts and videos cleanly. It refuses scenes
  marked as not skippable (control bit 0).
- Coded in `crates/ssx3/src/mods/event_intro.rs` (`qol.skip_event_intro`, on by default), not tried in
  game yet: in phase 3, it presses skip as the player would, when the game allows it
  (`ScriptList_CanSkip`, 0x277060, and no skip delay). Scenes marked as not skippable still play.
- Replaces the "flythrough" part of idea 10.

**B. No more conversation with each peak's boss.** Probably the same script list system, but the scene
cannot be identified without the disc data. With the disc image: log `ScriptList_AddChoice` (0x275ed0:
category, script) on the way to the boss, then skip only that entry. Check that the challenge and the
progression still trigger after the skip. Effort: small to medium.

**C. Rules and requests** (coded: the Legacy / New rule, peak intros, M-Comm icons and notifications, part D)

- **Recovery with Select must never save time**, see `select-recovery.md`. Otherwise it does not change.
  Idea 2 only touches event restarts.
- **Everything that touches the controls has a Legacy / New option** (done for `controls.md`, to do
  for idea 4).
- **No more loading screen with the M-Comm animation** (`festateloadscreen.rs`): replace it with a
  fade, keeping the real waits for file reads.
- **No more splash screens**: the videos already have `SSX3_SKIP_MOVIES`, to be on by default.
- **No Conquer the Mountain intro, no cutscene on the first arrival at a peak**: coded in
  `event_intro.rs` (`qol.skip_peak_intro`, on by default), not tried in game. `GameStateReset` starts
  free ride. On a first visit (its word +0x14, peaks are locations 14 to 16) it queues a scene and the
  arrival scripts in script list 1, all marked as skippable, and waits for them in `_Update`
  (0x2357f8). The mod presses skip there. The visit is recorded in `_Exit` (0x235868), watched or not,
  and the game's own music and DJ flow is left alone. Still there: the loading held for at least 3 s
  before the scene (`overlay_step4`). Ordinary arrivals by transport are not touched.
- **Instant save/load in the pause menu**, replacing the Memory Card screen: see part D.
- **Attributes bought in the pause menu**: see part D. The lodge becomes decorative.
- **No more M-Comm question marks or notifications**: coded in `mcomm.rs`, on by default, not tried in
  game. Nothing is written to the save, so switching off brings everything back.
  - `qol.hide_mcomm_notices`: the HUD ignores event 8 (`cOVStateHUD1P_v24`, 0x1ec1f0), which flashes
    the icon, and the unread count (0x1e3408, only used to blink the pause menu entry) is 0. Messages
    are still stored.
  - `qol.hide_mcomm_icons`: the track's scripts ask `MessageCenter_IsNewPlayerFlagClear` (0x1e3570)
    before showing a "?", and call `MessageCenter_ResetNewPlayerFlag` (0x1e3510) when the rider goes
    through one, which opens the message center. The first now says no, the second does nothing.
  - Progression: peaks, rivals, challenges and money set their own flags, apart from the messages. BIG
    Challenges start through `WScriptMan_MissionCommand` (0x30a868), not touched. The M-Comm stays
    readable from the pause menu. So, from the code, nothing becomes out of reach.
- **Create A Rider at the start**: rider, equipment, first name. Building blocks:
  `BENewPlayerInt_SetName` (0x146f40), `cKeyboardPopup_*` (keyboard), `cFEStateCharSelect_*`. It is
  one of the game's riders, dressed and renamed, not a new face.
- **Menu navigation**: to be detailed screen by screen.

## Priority 1: large effect, small job

| # | Idea | Finding in the code | Effort |
|---|---|---|---|
| 1 | **HD textures loaded in the background**: keep the original texture on screen until the HD one is ready | `Renderer::texture` (`ssx3-gfx/src/lib.rs`) reads the PNG, decodes it and builds the mipmaps while rendering, on first appearance. Measured on a cloud machine, per texture: 4 ms at 512², 19 ms at 1024², 83 ms at 2048². A frame at 60 Hz lasts 16.7 ms | medium |
| 2 | **Instant restart** (hold a button) and fixed waits removed | `ssx3-game-main/src/gamestate.rs`: at least 2 s on a restart (`GameStateRestartRace_Update`, 120), at least 3 s on a peak change (`overlay_step4`, 180). Keep the real loading waits that go with them | small |
| 3 | **Fast forward during loading**: stop waiting for the clock | File reads are already immediate (`native_files.rs`), but the loading loops advance one step per game frame (`gameloadjob.rs`, `cx.sleep(1)`), so at the display's pace. To handle: sound during the fast forward | medium |
| 4 | **Lower latency**: a "1 frame ahead" option | `present.rs` keeps wgpu's default, 2 frames. Set `desired_maximum_frame_latency` to 1; may stutter on a machine with little headroom, hence a Legacy / New option | small |
| 5 | **Automatic rate** from the display, at first launch and when the display changes | The display's rate is only read at opening (`ssx3/src/lib.rs`, `resumed`). The game starts at 60 Hz: on a 144 Hz display the frames land unevenly | small |

## Priority 2: fewer interruptions

| # | Idea | Finding | Effort |
|---|---|---|---|
| 6 | **Teleport without loading within a peak** | State 15 `WarpToEvent` already places the rider on a marker with a 1 s fade. Connect it to the map; changing peak needs a real load | medium |
| 7 | **Direct resume**: start the game where it was left | `event_boot.rs` already skips the title and menus, but with the default profile: loading the save must be added | medium |
| 8 | **Shop and save in the pause menu**, no more detour by the lodge | See part D | medium |
| 9 | **Automatic save** after each event, with a backup copy | Written through `ssx3-mc`; never during a race | medium |
| 10 | **Skip everything with one button**: helicopter, flythrough, race card, podium | `event_boot::pad_buttons` already presses for the player on the flythrough and the race card | small |
| 11 | **Return point** in Free Solo: drop a marker, come back to it at once | Same mechanism as idea 6 (`Rider_PlaceAtMarker`) | medium |

## Priority 3: comfort and performance headroom

| # | Idea | Finding | Effort |
|---|---|---|---|
| 12 | **Controller rumble** (coded, see `rumble.md`) | The game still computes the force (`Player_PulseRumble`), but nothing passes it to the controller in the front end | small |
| 13 | **Dynamic resolution**: lower the 3D for a moment rather than drop frames, HUD stays sharp | Needs the 3D and the HUD separated (`docs/investigation/native-upscaling.md`) | large |
| 14 | **Presets per machine** (mini PC, PS5 Linux) with a frame time graph in the overlay | Counters already go to the console: repeated frames, catch-ups, audio gaps | small |
| 15 | **Prefer Vulkan on Windows** | In wgpu 31 the driver's shader cache exists only for Vulkan, not DX12. Compare on the target PC before making it the rule | small |
| 16 | **Compressed textures (BC7)** for HD packs | Everything is uploaded as RGBA8: about 4 times the video memory of BC7 | medium |

## Pitfalls

- The planned panorama preset (LOD x6, `z_far` x4) works against smoothness: measure it on each
  machine, and lower those settings first if the game slows down.
- Fast forward and catch-up change the number of game steps: off for replays and tests, which require
  identical RAM.
- Avoid raw memory save states: part of the game's state now lives in Rust, outside the PS2 RAM.

## Measure before and after

Same race (`SSX3_EVENT=ARA1`), 60 then 120 Hz, with and without an HD pack: slowest frames (1 % and
0.1 %), "repeated images" and "catch-up VSyncs" from the console, times to launch, restart and change
peak.

## Suggested order

A, 2, 4, 5 (quick), then 1 before installing a large HD pack, then 3 and B once the disc image is
available. Ideas A, B and 6 to 10 go into `qol.rs`.

## D. Save/load and attributes in the pause menu

Coded (`crates/ssx3/src/mods/saves.rs`, `saves.quick_save` in `saves/ssx3-mods.json`), not tried in game yet: with the pause menu open, F5 saves
player 1's career and F9 loads it back.
- Same format as the memory card: `BESaveInt_BuildProfileSave` (0x152950) and `LoadProfileSave`
  (0x152de0, checks the checksum). The block of `BELibrary_WriteSaveData` belongs to replays, not to
  the career.
- File `quick-save.profile` beside the card, never inside it. Before a load, the current career is kept
  in `quick-save.before-load`.
- Only the career is loaded back, not the position on the track or the event in progress.
- To do with the disc image: entries in the pause menu and an on-screen message (for now the result
  only goes to the console); check money and outfit after a load.

Attributes: the whole purchase is `BEEconInt_BuyAttribute(self, player, rider, attribute 0 to 6)`
(0x150c20). It checks the money and the maximum (55), then charges. Price: `GetAttributeCost`
(0x150e50). What remains is a purchase screen in the pause menu (model: `cFEStateBuyAttrib`, 0x1f4728),
with the disc image.

Rule (2026-12-29): no purchase during an event or a challenge, only in free ride.
Reloading the rider does not seem necessary, to be confirmed with the disc image:
- gliding, boost, tricks and collisions read the attributes again at each computation
  (`BECharInt_GetAttribNFactor`), from the live table 0x535538;
- the purchase only writes the saved copy (+0xbdf), then calls a virtual function of `BECharInt`.
  Probably `BECharInt_Reset` (0x148098), which copies the saved values to the live table. The virtual
  table is in the executable: without the disc image this link is a guess.
Same rule for F9, coded: the load needs race state 2 (free ride, `Ai::state`) and no current mission
(`WScriptMan_GetCurrentMission`, 0x30aeb8). F5 works everywhere.
