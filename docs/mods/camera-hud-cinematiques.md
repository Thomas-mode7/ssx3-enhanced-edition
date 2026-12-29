# Camera, HUD and cutscenes (from the code)

- Camera: `GameCamera_Update` 0x15df98, `GameCamera_ComputeView` 0x15e668. Eye at +0x20, orientation (quaternion) at +0x30, matrix at +0x40 (`docs/investigation/structs/camera.md`).
- HUD: `cOVStateHUD1P_Update` 0x1ea930, `_Render` 0x1ec3f8, `ScriptEngine_IsHUDAllowed` 0x2792e0.
- Cutscenes: `ScriptEngine_QueueRaceCutscene` 0x27ac60, `QueueIntroScripts` 0x27aaf8. Lodge: `OVScreenEnterLodge_Init` 0x1f7198.
- Global map: `GameStateWarpToEvent_Enter` 0x236058, `EventSelect_IsEventUnlocked` 0x200d00.
- Pause: `GameUI_OpenPauseMenu` 0x20ca10.
