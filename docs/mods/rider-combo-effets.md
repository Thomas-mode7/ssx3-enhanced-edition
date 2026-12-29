# Rider, combo and effects (from the code)

- Bones: `handleft` (index at `Rider+0x8b0`), `handright` (+0x8b8), `head` (+0x8a8), `board_childg` (+0x8a4), `hips` (+0x89c). The `Bone_*` names do not exist. Lookup by name: `RiderModel_FindBone` 0x310c48. Structure: `docs/investigation/structs/rider.md`.
- Bone positions: animation model +0x2c, 0x20 bytes per bone; updated by `Rider_UpdateSkeleton` 0x11eb98.
- Combo: `RiderMetrix` is at `Rider+0x790`; f32 multiplier at +0x18, counter at +0x130. `AddComboPoints` 0x117638, `ResetCombo` 0x1175f8, `OnWipeout` 0x119b08.
- Effects tied to outfits: `cBoltOnFXInterface_CreateEmitter` 0x2ecc28, `_RefreshEmitters` 0x2eccb8; emitters attached to bones: `AttachedEmitterFX_Update` 0x2f1a08.
- Stance: `Rider+0x320` (current), +0x324 (natural); different = switch. Rail style: +0x328.
