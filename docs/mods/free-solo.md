# Free Solo

A relaxed free ride: the mountain without the show. Code: `crates/ssx3/src/mods/free_solo.rs`, page "Free Solo" of the F2 overlay, off by default.

**When.** Mods on, `free_solo.enabled`, and a free ride being played: mode byte `0x535c10` = 4 and path byte `0x535c11` not 2 (0: career, 1: single event, 2: several players). Races and other modes are untouched. Other modules ask `free_solo::playing(c)`.

**What it does**
- Halos of spots and neons: `LensFX_AddSources` 0x2e2ff8 is skipped. The sun is drawn from elsewhere and stays.
- **Metro City (`BRA2`) keeps its scenery as it is**, by request. The track is read from `0x535c08` and from the section manager (`+0x1bc`), as free ride goes from one track to the next.
- Voices: `IsDJSpeechOn` 0x29f0d8 and `IsArcadeSpeechOn` 0x29f160 answer no. Music is left to the music module.
- Minimal HUD: during `cOVStateHUD1P_Render` 0x1ec3f8 only, the game's own "HUD hidden" option (top bits of `0x535610`) is set, then put back, so it never reaches a save. The song box ("EA Radio Big", `HUD_DrawFadingText` 0x2204a0) goes too. Messages remain. During a challenge the HUD stays, for its counters.
- View from the head: **only L3 turns it on**, and L3 again turns it off; each ride starts with the game's camera. It counts when L3 is released, and not if R3 was pressed too (L3+R3 opens the overlay). L3 alone has no function in the original game according to gondee's guide (credits below).

**The view** (`free_solo_view.rs`, arithmetic only: it reads the rider and never writes). After `GameCamera_ComputeView` 0x15e668, on the chase camera only (scripts and finish keep theirs). The game's `CameraBase_UpdateMatrices` 0x15d928 makes the matrix; its quaternion is the inverse of the usual one, on axes x forward, y left, z up. Each part has its setting in F2; 0 removes it.
1. *The body.* Eyes 35 units ahead of the head bone and 8 above, never less than 35 above the snow; the near plane goes from the game's 30 to 10, or the snow is cut open at the foot of the picture (seen on Schizophrenia). The game writes it again each frame, so it is back as soon as the view is off. With the horizon locked it looks along the smoothed velocity, level; slowly, along the board, in the sense of the last heading (riding switch does not turn the view). The knees are a spring on the height (`knees`): bumps are damped, slopes are not lagged behind, at most 25 units. In the air, `spin_horizon` (0.85) says how steady the horizon is: 1 ignores spins and flips, 0 turns with the body; in between the view starts with the spin and settles. Without the lock the view follows the body, flips included.
2. *The head.* `free_look`, New by default: the right stick turns the head, `neck_limit` (80 degrees) to each side at once, then the upper body up to 50 more, slower; 50 up and down; let go, it looks ahead again. Meanwhile the game gets a centred right stick, so there is no nose or tail press in this view. Legacy: the stick keeps its presses and the head does not turn. Outside the view nothing changes.
3. *What the rider feels*, added on springs that do not depend on the frame rate: leaning into turns (up to 12 degrees) and being left a little behind (`lean`); a dip on landing, from the speed the game notes (`last_land_speed`), deeper in a fall (`landings`); breathing at rest (`breathing`), replaced by smooth noise that grows with speed, on snow and less on rails, never in the air (`vibration`); a wider field of view with speed and in a drop, up to 14%, within the camera's own limit (`speed_fov`).

What the rider is doing is the handler's motion state (`+0xde0`: 0 snow, 1 air, 2 wipeout, 4 rail).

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
- A mark is known by its picture (`+0x1a0`), from the list in `paint`: each was looked at with the survey below, and the same number is the same picture on every track. Nothing else in the patch tells paint from ice: shine 62 is both (Intimidator 541 and 544 are ice).
- Paint on snow becomes snow. Paint on ice becomes that ice: the same patch with the picture of the same ice without paint (109 to 108, 437 / 442 / 444 / 449 to 439, 461 / 463 / 464 to 470, 479 to 375, 579 to 541, 682 / 696 to 683).
- Plain ice stays, blue or turquoise (90, 91, 108, 113, 212, 236, 242, 243...), and so does the landing circle of the helipads (15). 280, orange stripes 14 m off the line of EBA3, was not identified and stays.
- Only the pictures in `snow` are borrowed, each looked at too: planks and paving (336, 337 on The Junction), rock, bark and ice repeat like snow.
- On snow it takes the texture, UVs (`+0x20`), flags and shine of the nearest plain snow patch in sight (no shine, repeated texture; same surface and section first), and keeps its own lightmap (`+0x1a2`).
- Only while `PS2BezierMan_v18` 0x38b370 draws the queues: the patch is put back right after, so the physics never sees it. The same swap is made during `WorldPainter_UpdateView` 0x2ed490: the colours of the trail, spray and sparks are sampled from the picture of the patch under the board, and an erased orange mark left an orange trail. UVs are cached with the tessellation: when a patch changes, its cache entries are aged so that the game's own `BezierPatchCache_ReleaseUnused` 0x374b38 frees them and tessellates again.
- With no plain snow in sight the mark stays.

**What is left on the whole mountain**: `python3 tools/free_solo_survey.py GAME.iso OUT_DIR` reads it from the disc, without running the game. `grounds.html` shows the repeated pictures, `report.html` lists by track the kinds of scenery no family takes, nearest to a race or AI line first, and the pictures of the patches that may be painted, to tell paint from ice by eye. Its output holds names and pictures of the game: keep it out of the repository.
- `bam.ssb` is groups of blocks (tag, size, RefPack), the last of each tagged `CEND`; a group unpacks to resources behind 8 bytes: kind (u8), size (u24), id (number << 8 | section). Kinds used: 1 patch, 3 instance, 9 picture (one EA shape; its number is what a patch's `+0x1a0` and `+0x1a4` hold), 14 AI and race lines. `bam.sdb` has the sections' names (`+0x50`, 0x58 each).
- What is solid is not in the instance on the disc: the flags are set when it is loaded.
- Run on the real disc: every instance has a name and every picture decodes. About a hundred path files are empty; the sections without lines are only skies and the lifts.
- Left on purpose: buildings, start and finish modules, tents, street lights, the signposts of the stations between tracks (`hubsign*`), rails, and fences.

**Not done**: fireworks keep their sound.

**To check in game**: the view's springs and the free head with a controller in hand, the eyes' position (head or hat in the picture?), the HUD during a challenge, L3+R3 not changing the view; each family on the three peaks, what stays because it is solid, night tracks, Metro City untouched.

## Credits
Button list: gondee, [SSX 3 Complete FAQ](https://gamefaqs.gamespot.com/ps2/914646-ssx-3/faqs/26460), GameFAQs.
