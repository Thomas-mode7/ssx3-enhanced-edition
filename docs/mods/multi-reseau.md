---
name: multi-reseau
description: Network sandbox - plan, choices, steps, hooks in the code
---
# Network multiplayer as a sandbox

Plan drawn from reading the code (PS2 base). Step 0 is coded in `crates/ssx3/src/mods/multiplayer.rs`, not yet seen in
game: that needs the ISO. The rest is not coded.

Mode7's request (2026-12-29): network play rather than split screen; a sandbox where players meet or team up, on an
event or a peak.

## Principle

Everyone runs **their own** game, with their own ISO, save and frame rate. Each game sends the state of its rider; the
others show it as a "puppet". The session is open: players come and go as they like, without interrupting anyone.

Rejected: the PS2 game's input exchange (two players, simulations must stay identical, each waits for the other). The
original transport is inactive (`ssx3-game-sys/src/dirtyrpc.rs`).

## Proposed rules

| Topic | Proposal |
|---|---|
| Players | up to 6: the game has 6 rider slots (`Ai.riders`), 5 of them usable by actors |
| Distance between riders | unlimited: the mountain is a single world (`BAM`), so one coordinate system, and each game loads its own area |
| Rider in an area not loaded locally | hidden, but still on the map and in the list |
| Collisions | none at first: the game already ignores actors (`Rider_CheckRiderCollisions` 0x107888). An option later |
| Shared | position, pose, speed, tricks and score, character and outfit, name, current event |
| Local to each player | snow, avalanches, broken objects, snowflakes, money, progress, pause, settings |
| Disconnection | the rider disappears after a few seconds of silence; the session goes on |

Teaming up: a player list with locations, a marker above riders, a "Join" button, a meeting point, short preset
messages, and event invitations that each player accepts or declines.

Shared event: everyone loads, the start waits until all are ready, then happens at a common time. The time and score
that count are those measured **by the player who made them**, not what the others see. At 120 km/h, a display delay of
100 ms puts a rider about 3 m behind. CPU riders are not shared, so they are off in these events at first. Options that
change the physics (punch, rails) are compared before the start.

## Steps, and what each one lets us try

| # | Content | To try |
|---|---|---|
| 0 | a second rider replays my positions from 3 s ago, no network | a "ghost" follows me in free ride |
| 1 | two games on the same PC | see the other rider move, lose sight of them, find them again |
| 2 | local network, 2 to 6 players, name, character, outfit | ride with a second PC at home |
| 3 | list, markers, "Join", meeting point, short messages | meet on a peak |
| 4 | Internet | invite a remote friend |
| 5 | shared event, ranking | a race, then a slopestyle, together |
| 6 | optional collisions and punches; shared CPU riders | shove each other |

Step 0 settles the main risk: one more rider in free ride (model, memory). If it fails, the rest of the plan changes.
Steps 1 to 3 need no outside service.

## Step 0: the ghost, as coded

F2, "Multijoueur (essai)", off by default, delay 1 to 10 s. All from the code, not yet seen in game.

- **Creation**: in free ride, alone, once the delay is recorded: `AI_CreateActorRiders` with the player's character, then
  one `Rider_LoadStep` (0x11c298) per tick. The game normally does this behind a loading screen: expect a hitch.
- **Outfit**: `Rider_GetEquippedBolts` (0x11bbe8) answers with the player's list, so both models have the same parts.
  Bones are copied by number: if the part lists differ, the ghost stays hidden and the log says so.
- **Each tick**: position, rotation, matrices and bones are written before `AI_Update`; the player's are recorded after it.
  A jump of more than 500 units in a tick, or a cutscene, starts the recording afresh and hides the ghost meanwhile.
- **Removal**: render slot given back, then `AI_RemoveActorRiders` once `AI_ActorRidersHaveRenderSlots` answers 1.
- **Events**: up to five CPU riders for six places. `AI_SetupComputerRiders` (0x128958) and `AI_CreateMissionRider`
  (0x129c00) remove the ghost first. This path does not wait for the render slot.
- **Instant replay**: `AI_SaveState` (0x12b7f0) and `AI_LoadState` (0x12b948) write one block per listed actor, with no
  count: the ghost is taken off the list during both, else older frames would be misread.
- **Known side effects**: one of the trigger cameras stands farther back when `riders_allocated` is 2 or more
  (`cameratriggerfactory_5.rs`). A failed memory allocation is not caught and would stop the game.

Look for `[mods] ghost:` in the log: created, loaded (same skeleton or not), removed.

To try: (1) ride for 10 s; (2) let the game put the rider back on the track; (3) start an event from free ride, then come
back; (4) instant replay; (5) switch it off and on again while riding; (6) all of these with a secret character.

## Internet (step 4)

- Mode7's choice (2026-12-29): among friends, with an invite code. No public list.
- Proposed means: a direct encrypted connection, with a relay as fallback. Candidate:
  [iroh](https://docs.iroh.computer/about/faq) (Rust), which claims about 9 in 10 connections go direct.
- Its [public relays](https://docs.iroh.computer/iroh-services/relays/public) are free, but rate-limited, without
  guarantee, and meant for development and hobby use only. A wide release would need a relay of our own.
- To tell players: a direct connection reveals their IP address to the others; a relay sees everyone's.

## Hooks in the code

- **Puppet**: an actor (`AI_CreateActorRiders` 0x129ff8) with `is_in_nis` (+0xac4) set to 1. The game then skips its
  animation, skeleton and race progress (`rider_frame.rs`). Model to follow: `Rider_AttachToScript` (`rider_24.rs`, main
  state 3, sub-state 13), without the script.
- **Display**: `AI_Update` (0x128af0) and `AI_Render` (0x1291e0) only handle actors when `Ai.computer_actors_active`
  (+0x8c) is 1. Cinematics use actors too: step 0 hides the ghost while
  the player is in one.
- **Sending**: read the local rider after `AI_Update`. **Receiving**: write the pose before it.
- **Packet**: our own versioned format: position, rotation, velocity, bones (`cAnimModel::bones`, position and rotation,
  32 bytes a bone), effect flags. Do not send the replay state (`RiderBase_SaveState` 0x111ac0): it is over 2 KB a frame,
  and loading it (0x111d98) overwrites local relations, paths and counters and assumes the surfaces are loaded.
- **Bandwidth**: 20 sends a second, compressed bones. Estimate, assuming about 60 bones: 0.4 KB a send, 8 KB/s to each
  player, 40 KB/s with six players. To be measured.
- **Smoothness**: interpolate about 100 ms behind; do not interpolate across a reset or a teleport.
- **Threads**: networking in its own thread, exchange through a queue; never block a frame.
- **Safety**: every received value is checked (size, finite numbers, indices) before it reaches game memory.
- **Joining**: same area, `Rider_Place` (0x11d660); another area, `SectionMan_RequestEvent` (0x22cea8) first.
- **Common start**: `Ai.countdown_ticks_left` (+0x1c) counts ticks: go through a common clock.
- **Two games on one PC**: a memory card and a log each (`SSX3_MEMCARD`, `SSX3_LOG`), sound off on one
  (`SSX3_AUDIO=0`). Check that the controller does not drive both windows.

Location: `crates/ssx3/src/mods/` on `directors-cut`, settings in the F2 overlay, off by default.

## To check with the ISO

1. Memory: 32 MB as on PS2, and free ride plans for no other rider. How many models fit?
2. Does an actor created outside an event load, with the right outfit?
3. Bone count, and an actor's trails, shadows and sounds (some sounds test `is_human` and `is_local`).
4. What else uses actors in free ride (cinematics, missions)?

Never send or commit game data. Related: `ai-riders.md`, Winter Games mode.
