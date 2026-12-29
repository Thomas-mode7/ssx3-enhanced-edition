# World: rails, out of bounds, snowflakes, scenery (from the code)

- Rails: `OverlapList_FindNearestRail` 0x334680, `Rail_FindNearestPoint` 0x335128, `SplineModifier_EvalPathAtDistance` 0x345248. Effect kinds: 1 rail, 2 RailModifier, 3 FlexRail (`docs/investigation/world-lights.md`).
- Drawing lines: `Render2D_DrawLine` 0x38ed90, `PS2GraphicsMan_v73` 0x381ad0 (DrawLineStrip).
- Out of bounds: no volume found. Resets: `Rider_ForceReset` 0x1235f8, `Rider_CheckResetPath` 0x116120, `WScriptFn_ResetRiderAtObject` 0x300770. The warning walls will have to start from these paths.
- Snowflakes: `WScriptMan_CollectItem` 0x30b9a0.
- Scenery for Free Solo: `Nash_CollectInstances` 0x22a5a0, `Nash_CollectEffects` 0x22a770, halos `GameModule_RenderLensFlares` 0x22c790.
- Loading: `GameModule_LoadWorld` 0x22f6b0.
