# Free Cam

As of 2027-01-01. Steps 1 (photo mode) and 2 (stroll) are coded, from the code only: not tried in
game yet. Step 3 is not coded.

## Photo mode (`crates/ssx3/src/mods/free_cam.rs`, `qol.photo_mode`, on by default)

R3 in the pause menu, on release and not with L3 (L3+R3 is the overlay, L3 the view from the head). Left
stick moves, right stick looks, R2 / L2 up and down, R1 fast, L1 slow, D-pad up / down field of view, Square
picture (`photos/`, beside the memory card), Circle back to the menu. During an event or a challenge: 100 m
around the rider at most. One player view only, and not over a scene. Controller only: the keyboard has no
R3 nor sticks.

- **Camera**: the game's own manual camera (`GameCamera_SetController` 0x15dfd8, mode 1).
  `ManualCamAlgo_Update` 0x15fd50 is replaced while flying and given our pose, in units per second. Near and
  far planes are those of the chase algorithm. `GameCamera_ComputeView` and the panorama settings then work
  as usual. On the way back the chase controller and the manual algorithm's lens are restored.
- **Frame**: `GameModule_Update` 0x2306b8 is wrapped. The pose moves, then `GameViewMan_UpdateCameras`
  0x22e840 is called, because the game does not update its cameras while the pause menu is open.
- **Loading**: the camera stops moving while its `stream_ready` is 0. The game's own hold (`gmu_hold`) keeps
  the ride from resuming before the world around the chase camera is back.
- **Menu and HUD**: `UIEngine_Render` 0x397df8 is skipped while flying, and runs again if the game draws
  without updating (a load screen).
- **Pad**: the game sees nothing while flying; a button held at the end stays unseen until released.

## Stroll: Triangle while flying, in free ride

Triangle lets the mountain live or freezes it again; refused during an event or a challenge. The riders are
held throughout, and there is no distance limit. `live()` repeats the game's own frame (`gmu_simulate`), in
its order, with only: process priorities 1 (world objects), 2 (snowfall, flags, splashes) and 3 (visual
effects), both crowds, the particles, and the world's sounds placed at the camera. Left out: the riders, their
effects (priority 6), the statistics (4) and the scripts, which could start a scene or a challenge.
Sounds and music come back with `SSXAudioSystem_ResumeGameAudio` 0x289bb8 and are paused again on return.

To check in game: what moves and what does not; no board sound left looping while the rider is held; menu
sound and music as usual after Circle, then after resuming; a replay made after a stroll (the scenery moved
while the riders did not).

The view from the head's lens effects (fish-eye) must not apply here: with the manual camera,
`GameCamera::controller` is not `chase_controller`, which is the test the head view already makes.

`GameModule_UpdatePauseAndUI` 0x244b48 looks like the right hook but nothing calls it: `GameModule_Update`
has its own copy of that code. Quick save was on it and could not have worked; it is on 0x2306b8 now.
**Before hooking a function, check that something calls it** (a caller in `crates/`, or a vtable slot).

To check in game: the frozen world is drawn from the moving camera, without menu or HUD; Circle returns to
the same pause menu and the ride resumes on its ground; no button leaks into the menu; the 100 m limit;
what a fast flight does when a section is not loaded yet; the picture file; L3+R3 still opens the overlay.

Limits: no collision, so the camera passes through the snow and the scenery.

## What the engine already has

- **A free-fly camera** left from development: `ManualCamAlgo_Update` 0x15fd50 (look, move, speed, pitch
  clamped), reached with `GameCamera_SetController` 0x15dfd8 mode 1. Its speed is per frame.
- **Cameras are not updated while the pause menu is open**: `gmu_update_state` (`gameload_2.rs`) ends the
  frame first. They are in `gmu_hold`, while the world loads.
- **The world loads around the camera, not the rider**: `GameCamera_UpdateStreamView` 0x15ec98 centres
  the streamer on the camera's eye, radius 1.5 x far plane. The image should follow a long flight. When
  a section is not ready the game holds (`gmu_frame`), so a fast flight may hitch.
- The world's sounds are also placed from the camera's eye.
- In `gmu_simulate` the riders are one call (`gameload_2.rs`, `ai` slot 0x18), apart from the scripts,
  crowd and particles: holding the rider while the mountain lives looks possible.

## Risks

- Far from the rider, the ground under them may be unloaded. Before giving the game back: put the camera
  back, wait for `stream_ready`, then resume.
- `far` bounds the loading and the view; the lists of what is in view are fixed in size (`view_limit.rs`).
- Scenery has no back or inside, and there is nothing beyond the track. No camera collision: keep a
  minimum height above the snow would need a ground query, still to be chosen.
- The camera must not reach scripts, triggers or the rider, and must be left on any scene, event end or load.

## Proposal

1. **Photo, in the pause menu, everywhere**: coded, see above.
2. **Stroll, in free ride and so in Free Solo**: coded, see above.
3. **Filming a descent**, later: one cannot ride and hold the camera. The game's replay is the place for
   it; what its data allows is still to be studied.
