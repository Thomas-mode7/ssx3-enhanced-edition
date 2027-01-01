# Controls: punch and rails

Requested on 2026-12-29. Coded in `crates/ssx3/src/mods/controls.rs`, tested without the game (no
disc image): **the feel is still to be checked in game**. Local players only, computer riders keep the
original. Legacy / New settings in the F2 overlay, applied at once.

Project rule: every change to the controls has a Legacy / New option.

## Punch at take-off (`controls.air_punch`, `false` = Legacy)

- Cause: in the air, `RiderNaturalAirSub_HandleInput` (0x12f730) stops as long as the button is held
  (`is_punch_held`). No rail, no handplant, no move to the Spin state (5), the one for tricks.
- Fix: on the first step in the air, the punch is released and its animation plays. Tricks open when it
  ends (animation layer 1, entries 3 and 0xd).
- Trick used: `init_grab_held = 0x7f`, a trick that does not exist, holds back the Spin state during
  the punch.
- One press gives one punch. On a run of small bumps the rider lands with the button still held; the
  punch used to wind up again on each landing, and each take-off held the tricks back for another strike.
  After a release by take-off, the two punch buttons are now ignored until both are let go. They are
  dropped from the input record (`Player_GetControlInput`, 0x127998) before the replay cache takes it
  (0x26d178), so the replay stores what the rider got.
- The Bump state (3, a knock against an obstacle, `RiderBumpSub_HandleInput` 0x12e778) never looks at the
  punch. One held through it is now let go there if the rider is in the air.
- To try it: hold the punch before a run of bumps and keep it held. One punch should fire at the first
  take-off, and tricks should work on the next jumps. Suggested: Ruthless Ridge (`SSX3_EVENT=CRA3`), then
  Intimidator (`DRA4`). This is a guess: no track note says which Peak 2 race is the bumpiest. The only
  mogul field in the notes is on The Throne (backcountry of Peak 3, `EBC3`).
- An ollie goes through another state (Prewind) and is not changed.

## Rail catch on the ground (`controls.rail_assist`, `false` = Legacy)

- Cause: the board catches a rail within 30 units (`Rider_ProbeRail`, 0x1086b8), but the body hits it
  within 50 (`Rider_HandleWallRailContact`, 0x106f78). In between, the rider trips.
- Fix: on the ground, if the catch fails, a second try at 50 units, with the formula the game already
  uses once on the rail (channel `slewed[9]`). The reach along the board also goes from 100 to 170. In
  the air nothing changes.
- To tune it: `GROUND_RAIL_BLEND` (0 = 30 units, 1 = 50).

## Tests

`cargo test -p ssx3 --lib mods::`. Headless runs play the original by default
(unless `SSX3_MODS_CONFIG` names a configuration), so that replays stay identical.
