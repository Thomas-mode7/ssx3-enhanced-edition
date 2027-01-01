# Atmosphere: lights, music, billboards, boards

Asked on 2026-12-29. Nothing is coded: read from the code, to be checked with the disc image.

| Request | Possible? | Basis in the code |
|---|---|---|
| Colours of the spotlight and neon halos | Yes | One colour per halo (+0x10, `docs/investigation/world-lights.md` §6), drawn by `LensFX_DrawFlareQuad` (0x2e2868) |
| Colours of tubes, signs, beams | Yes, longer | Probably textures or colours baked into the scenery: a tint to add in the renderer, object by object |
| Light cast on the rider | Yes | Lamps: colour +0x20, intensity +0x14. They do not light the terrain |
| Reaction to the music | Yes | `MusicPlayer_GetMsToNextBeat` (0x2b4920), `SongInstance_GetBeatIndex` (0x2b2778): the game knows the beat |
| Billboards | Yes | `SSX3_TEX_DUMP=1`, then `textures/replace/<name>.png` (`docs/options.md`, "Texture packs") |
| Board editor | Yes | Same image replacement |

- Songs added by the player: no known beat, the tempo must be analysed.
- A replaced image changes everywhere it is used: a repeated billboard changes everywhere, and a custom
  board appears on every rider with that model.
- Extracted images are game data: never in the repository.
- Lights: set the colour when drawing, not in the track data, so that the original can come back. Avoid
  fast full-screen flashes (photosensitivity), plan an intensity setting.
