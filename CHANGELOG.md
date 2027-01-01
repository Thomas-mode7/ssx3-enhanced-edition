# Changelog: Director's Cut & Free Solo Edition

Changes made by this edition, compared with `andersfischernielsen/ssx3-decomp`.

## Unreleased
### Added
- Modules in `crates/ssx3/src/mods/` and their configuration, `saves/ssx3-mods.json`, kept apart from the game's saves.
- Configuration overlay (F2, or L3+R3 on a controller).
- Panoramas: fog, level-of-detail distance, far plane, "PS2 Origine" and "PS5 Panorama HD" presets. Not yet checked in game.
- Controls, as Legacy / New: punch released at take-off, wider rail catch on the ground. Not yet checked in game.
- Free Solo, in free ride: no halos, neons, signs, arches, fireworks, flags or crowd, a switch each (Metro City keeps everything), no DJ or arcade voices, minimal HUD, view from the head with L3, start at the backcountry of peak 1, 2 or 3. Not yet checked in game.
- Free Solo: wide and fish-eye lenses for the view from the head (hold L3), and a boost meter that fills by itself. Not yet checked in game.
- Switches for the modules to come (progression, quality of life, combo, visual aids, audio), with no effect for now.
- `CLAUDE.md`, `ROADMAP.md` and the notes in `docs/mods/`.

### Fixed
- Panoramas: a far plane moved back could overflow the game's lists of what is in view and all but stop the game (Snow Jam with the PS5 preset). The distance now adapts to the room in these lists. Not yet checked in game.
