# Saves and progression (from the code)

- Memory card: `saves/ssx3-mc0.ps2` (`crates/ssx3-mc`). Contents: `BESaveInt_*` in `crates/ssx3-game-be/src/beintsavefile.rs`.
- Outfits, boards and accessories are "Bolts": `BEBoltInt_GetBoltState` 0x14ada8, `GetRiderBoltState` 0x14add8, `SetBoltEquipped` 0x14afb0, `UnlockBolt` 0x14b560.
- Uber Tricks: `BEBAGTInt_TestUberTrickBitA` 0x14ffb8 and `BitB` 0x150048. Rewards: `BERewardInt_IsRewardUnlocked` 0x157468.
- Rule: change the answer when it is read, never call the `Unlock*` functions, which write to the career. Model: `crates/ssx3-game/src/career_guard.rs`.
