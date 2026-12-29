# Visual aids: Out of Bounds, minimap, snowflakes

Requested on 2026-12-29. Nothing is coded: findings read from the code, to be checked with the disc
image.

## Jumps over the void (Intimidator)

- The game has no "wall": the rider is put back when they **touch** a marked surface,
  `is_reset_surface` (row of `surf_prop.rs`) or bit 2 of the surface flags (+0xa).
  `Rider_CheckResetPath` (0x116120) does it. A fall that lasts too long also counts
  (`Rider_UpdateImpacts`, 0x1210b0). No upper limit found so far.
- The game already predicts the path in the air (the rider's `air_predictor`).
- Proposal: during these jumps only, a ring on the ground at the predicted landing point, white if the
  surface is safe, red otherwise; and a light red veil over the forbidden surfaces, which fades in and
  disappears on landing.
- To check: whether the predictor sees the ground far enough ahead, and which surfaces border
  Intimidator.

## Minimap in the pause menu

- The course line exists: `TrackPath` and `AiPath` (`race/paths.rs`), lines of points with their
  bounding box. Enough to draw the track, the shortcuts and the rider from above.
- The game also loads a map picture per peak (`FEAsyncManager_RequestPeakMap`, 0x1a3768): a possible
  background, to be looked at with the disc image.
- "Cheat" option, off at first: snowflakes and challenges. Collected snowflakes:
  `BEMissionInt_IsCollected` (0x1538e8). Their positions come from the disc's scripts, to be read
  there.

## Snowflake halo

- These are not necessarily the lamps' halos (`LensFX_DrawFlareQuad`, 0x2e2868: size 100, 180 or 350 by
  class). The object that draws the snowflake cannot be identified without the disc image.
- Then: a larger halo, visible from farther away, on snowflakes not yet collected only.
