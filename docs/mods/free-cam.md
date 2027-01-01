# Free Cam: proposal

As of 2027-01-01, read from the code. Nothing is coded; the switch `qol.free_cam` has no effect yet.

## What the engine already has

- **A free-fly camera** left from development: `ManualCamAlgo_Update` 0x15fd50 (look, move, speed, pitch
  clamped), reached with `GameCamera_SetController` 0x15dfd8 mode 1. Its speed is per frame, so it would
  change with the frame rate. Better: our own pose, written after `GameCamera_ComputeView` 0x15e668 as
  Free Solo does, in units per second.
- **Cameras are updated while paused.** `gameload_2.rs`: when the pause bit is set, `gmu_simulate`
  (riders, world scripts, crowd, particles) is skipped, and the views are still updated (0x22e840).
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
  minimum height above the snow (a ground query is still to be chosen), pass through the rest.
- The camera must not reach scripts, triggers or the rider, and must be left on any scene, event end or load.

## Proposal

1. **Photo, in the pause menu, everywhere.** All frozen, menu and HUD hidden. R3 in the pause menu, on
   release and not with L3 (L3+R3 is the overlay, L3 the view from the head). Left stick moves, right stick
   looks, R2 / L2 up and down, R1 fast, L1 slow, D-pad up / down field of view, Square picture, Circle
   back. During an event, 100 m around the rider at most.
2. **Stroll, in Free Solo.** Same controls, Triangle lets the mountain live (snow, crowd, sounds, music)
   while the rider is held in place. No distance limit. Circle returns to the rider.
3. **Filming a descent**, later: one cannot ride and hold the camera. The game's replay is the place for
   it; what its data allows is still to be studied.
