# Rendering: fog, LOD, far plane, textures (from the code)

## Fog
- A pass over the finished image, not a uniform: `PS2GraphicsMan_RenderDepthFog` 0x36ac00, native version `crates/ssx3-game/src/packetless/fog.rs`. An opacity ramp over depth, 256 steps.
- Chain: `WorldPainter_GetFog08/10/18` (0x2ee9c0 density, 0x2eea08 start, 0x2eea50 end), read by `PS2VisualEffectsMan_ApplyWorldPainter` 0x2f00a0 (`renderstateman_2.rs`), stored at `gp+0x1248/0x123c/0x1240`, then copied by `ResetDepthFogParams` 0x36aba0 to `gm+0x6c64+view*0x20`.

## Terrain LOD
- Tessellation of 8, 6 or 4 per patch depending on distance, between `PS2BezierMan_GetLodNearDist` 0x394bd0 and `GetLodFarDist` 0x394bd8 (read by `begin_bezier_pass`, `crates/ssx3-game-main/src/game.rs`).
- `PS2BezierMan_v22` 0x38b190 sorts the patches into four lists: 900 (level 4), 220 (6), 50 (8), 75 (mixed). When a list is full, the patch is not drawn. Hence the fallback and the governor in `graphics_env.rs`.

## Other LODs
- Riders: `Rider_ComputeLOD` 0x121f30, thresholds 6 and 10 on the apparent size (factor at `gp-0x78c4`).
- Scenery (trees, rocks, buildings): no distance LOD (`docs/investigation/world-instances.md`).

## Far plane
- `GameCamera+0x08`, 30000 at most, recomputed by `GameCamera_ComputeView` 0x15e668.
- `GameCamera_UpdateStreamView` 0x15ec98 derives the loading radius from it (1.5 times): `graphics_env.rs` gives it the original value back.
- `Nash_GatherVisible` 0x22add8 (`crates/ssx3-game-main/src/nash_culling.rs`) files the cells in view, then their items, in fixed lists that nothing checks:

| List | Whole | Across the edge |
| --- | --- | --- |
| Cells | 512 (+0x94) | 512 (+0x1098) |
| Instances | 2048 (+0x209c) | 1024 (+0x40a0) |
| Patches | 2048 (+0x50a8) | 512 (+0x70ac) |
| Emitters | 128 (+0x78b4) | 64 (+0x7abc) |
| Lights | 256 (+0x7bc0), both | |

- Seen on Snow Jam with `z_far` x4: 586 cells. The entries past 512 overwrote the next count (5,566,295), and the game went through that many entries: three frames a minute.
- `view_limit.rs` does the same walk beforehand, only counting and without the occluders (so never less than the game), and brings the far plane of the gathering nearer until every list stays under 97%. The drawing keeps the far plane asked for. The game's own distance is the floor. At 1x nothing is counted or changed.

## HD textures and resolution
- `crates/ssx3-gfx/src/pack.rs`: `textures/replace/<hash>.png`. `SSX3_TEX_DUMP=1` extracts, `tools/upscale-textures.py` upscales.
- `SSX3_RENDER_SIZE`, `SSX3_RENDER_SCALE`, `SSX3_FOV`, `SSX3_TICK_HZ` (60, 120, 144, 240).

## To check in game
- The visible effect of each slider, the seams between patches that fell back, the edge of the loaded sectors with `z_far` x4.
- Snow Jam with the "PS5 Panorama HD" preset: steady speed, and no scenery that blinks at the far edge.
