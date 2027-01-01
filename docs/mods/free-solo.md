# Free Solo

A relaxed free ride: the mountain without the show. Code: `crates/ssx3/src/mods/free_solo.rs`, page "Free Solo" of the F2 overlay, off by default.

**When.** Mods on, `free_solo.enabled`, and a free ride being played: mode byte `0x535c10` = 4 and path byte `0x535c11` not 2 (0: career, 1: single event, 2: several players). Races and other modes are untouched. Other modules ask `free_solo::playing(c)`.

**What it does**
- Halos of spots and neons: `LensFX_AddSources` 0x2e2ff8 is skipped. The sun is drawn from elsewhere and stays.
- **Metro City (`BRA2`) keeps its scenery as it is**, by request. The track is read from `0x535c08` and from the section manager (`+0x1bc`), as free ride goes from one track to the next.
- Voices: `IsDJSpeechOn` 0x29f0d8 and `IsArcadeSpeechOn` 0x29f160 answer no. Music is left to the music module.
- Minimal HUD: during `cOVStateHUD1P_Render` 0x1ec3f8 only, the game's own "HUD hidden" option (top bits of `0x535610`) is set, then put back, so it never reaches a save. The song box ("EA Radio Big", `HUD_DrawFadingText` 0x2204a0) goes too. Messages remain. During a challenge the HUD stays, for its counters.
- View from the head: **only L3 turns it on**, and L3 again turns it off; each ride starts with the game's camera. It counts when L3 is released, and not if R3 was pressed too (L3+R3 opens the overlay). L3 alone has no function in the original game according to gondee's guide (credits below).

**The view.** After `GameCamera_ComputeView` 0x15e668, on the chase camera only (scripts and finish keep theirs). Eyes 20 units ahead of the head bone (`bone_head`) and 8 above. With the horizon locked it looks along the smoothed velocity, without roll; slowly, along the board, in the sense of the last heading (riding switch does not turn the view). Unlocked, it follows the body, flips included. The game's `CameraBase_UpdateMatrices` 0x15d928 makes the matrix; its quaternion is the inverse of the usual one, on axes x forward, y left, z up. The field of view is the game's.

**Scenery removed** (`free_solo_scenery.rs`), a switch per family in F2: neons; searchlights, lasers and flashes; signs and screens; arches and gates; fireworks; flags; crowd, towers, blimps and balloons; arrows and markings.
- Every instance has a name on the disc: `DATA/WORLDS/BAM.BIG` (a plain `BIGF`), `bam.psm` (names) and `bam.phm` (ids), same order, section 1. The id is the instance's `+0x78`: number << 8 | section; checked in game on Snow Jam. They are read from the player's disc at start; the repository only has the families' patterns.
- Hidden when drawn, nothing is written in the object: `PS2GraphicsMan_v95` (DrawModel) 0x37e238 (static ones) and `ModObj_Render` 0x356298 (scripted ones, and the particles they throw: `Particle` nodes have no drawing of their own). Effects thrown at a list of instances (`MultiParticle_EmitAtInstances` 0x358260) get the list without the hidden ones for that call. Flags, sprite crowds and model crowds have managers of their own, skipped whole. Hidden things cast no sun shadow (`world_casters::set_hidden_hook`).
- **Solid things**: an instance is hit when its flags (`+0x8`) have 0x20 (static) or 0x40 (through its object), as `Cell_CollideObject` 0x335b90 tests; the shape at `+0x88` is never null, so it tells nothing. Solid searchlights, signs and blimps are hidden all the same (`solid_show`, on): the obstacle stays, unseen. Except those within 5 m of the line of a test descent (`ON_THE_WAY`, by id). The other families, neons included (a tube may be ridden like a rail), keep their solid things in sight unless `solid_too` is on. F2 names both kinds near the rider. An emitter without a model (`+8` & 4 clear) hides nothing solid, so it always goes.
- An obstacle could go with its picture: every contact with an instance goes through `Collide_VolumeObject` 0x334888 (query, instance), called by address, so a hook answering 0 contacts for a hidden instance would let riders through, in Free Solo only and without writing in the object. Not done: it changes what the rider can touch. Rails are records of their own (`OverlapList_FindNearestRail` 0x334680) and would remain.
- `glass_tube*` always stays: it may be ridden. `fence*` too: its collision is in separate, invisible instances.
- Arches, flags and markings come back during a challenge.
- Metro City (sections 14 and 16) keeps everything, seen from any track.
- "Décor au centre de l'image" lists what is ahead by name, nearest to the centre first; ticking a name removes that kind (`free_solo.hide_names`).

**Light at night.** Nothing here darkens the snow: the terrain's light is baked in its colours, and the lights that shine on riders are records of their own, apart from the lamp models and the halos (`docs/investigation/world-lights.md`).

**Marks painted on the snow** (`free_solo_marks.rs`, the "arrows and markings" switch). They are terrain patches with a picture of their own, not instances; hiding one would leave a hole.
- A mark: shine texture (`+0x1a4`) 62 and shine flags (`+0xc` & 0x600000), or no shine but the same picture (`+0x1a0`) shown once (UVs 0 to 1). Only what is listed in `known`, by section and picture: all of Snow Jam, Ruthless Ridge and Gravitude, six pictures of Crow's Nest, one of Style Mile, one of Kick Doubt. Elsewhere shine 62 is also blue ice (Intimidator 541 and 544), with the same ground type, layer flags and UVs, so its marks stay. Other shines (198, 297) are not touched: probably ice.
- It takes the texture, UVs (`+0x20`), flags and shine of the nearest plain snow patch in sight (no shine, repeated texture; same surface and section first), and keeps its own lightmap (`+0x1a2`).
- Only while `PS2BezierMan_v18` 0x38b370 draws the queues: the patch is put back right after, so the physics never sees it. The same swap is made during `WorldPainter_UpdateView` 0x2ed490: the colours of the trail, spray and sparks are sampled from the picture of the patch under the board, and an erased orange mark left an orange trail. UVs are cached with the tessellation: when a patch changes, its cache entries are aged so that the game's own `BezierPatchCache_ReleaseUnused` 0x374b38 frees them and tessellates again.
- To add to `known`: look at the picture in game first. To confirm: Schizophrenia (section 23) 461 and 463, blue bands. Not looked at: Intimidator (32) 565, 569, 570, 572, 576, 579, 582; other pictures of Style Mile, Kick Doubt and Schizophrenia; section 38, 660; section 30, 541, 544, 546. No patch has shine 62 on ASS1, CBA2, EBA3, BHP1, ABC1 and EBC3.
- With no plain snow in sight the mark stays.

**What is left on the whole mountain**: `python3 tools/free_solo_survey.py GAME.iso OUT_DIR` reads it from the disc, without running the game. `report.html` lists by track the kinds of scenery no family takes, nearest to a race or AI line first, and the pictures of the patches that may be painted, to tell paint from ice by eye. Its output holds names and pictures of the game: keep it out of the repository.
- `bam.ssb` is groups of blocks (tag, size, RefPack), the last of each tagged `CEND`; a group unpacks to resources behind 8 bytes: kind (u8), size (u24), id (number << 8 | section). Kinds used: 1 patch, 3 instance, 9 picture (one EA shape; its number is what a patch's `+0x1a0` and `+0x1a4` hold), 14 AI and race lines. `bam.sdb` has the sections' names (`+0x50`, 0x58 each).
- What is solid is not in the instance on the disc: the flags are set when it is loaded.

**Not done**: fireworks keep their sound.

**To check in game**: the eyes' position (head or hat in the picture?), comfort of the smoothing, the HUD during a challenge, L3+R3 not changing the view; each family on the three peaks, what stays because it is solid, night tracks, Metro City untouched.

## Credits
Button list: gondee, [SSX 3 Complete FAQ](https://gamefaqs.gamespot.com/ps2/914646-ssx-3/faqs/26460), GameFAQs.
