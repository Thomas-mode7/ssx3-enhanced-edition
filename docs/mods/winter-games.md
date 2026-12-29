# "Winter Games" mode

Requested on 2026-12-29. Studied in the code, nothing is coded or seen in game.
From the title screen: one event or a playlist, chosen settings, a podium after each event, several
players taking turns.

## What already exists

- **Direct start**: `event_boot.rs` (`SSX3_EVENT`, `SSX3_RIDER`) sets the event and the rider, skips the
  menus and passes the screens up to the countdown. To be made callable during a session, not only at
  launch: the playlist calls `start` again after each event.
- **Events**: 5 races, 3 slopestyles, 3 big airs, 3 superpipes; plus the backcountry.
- **Podium**: `ScriptEngine_QueueRaceCutscene` (0x27ac60) starts the scene with the first 3. The game
  keeps it for career mode, the last heat, a single view and a human in the first 3.
- **Title menu**: `cFEStateMainMenu_OnWidgetAction` (0x194ea8). The menu entry is to be added.

## Settings

| Setting | Where | Effort |
|---|---|---|
| Attributes | `BECharInt_SetAttrib0..6` (0x1483a0...): live table, the save is not touched | small |
| Meter at the start, meter always full | the rider's `boost_power_bar` (0 to 1), `Rider_AddBoost` (0x10e098) | small |
| Equipped Ubers | `BEBAGTInt_SetUberTrickButton` (0x14fd80) | small |
| Monster Tricks | table of 24 (0x116e08); trigger conditions to be read | medium |
| Timer | `AI_UpdateRaceTimeLimit` (0x12bb20) for races; other events to be read | medium |
| Hyper rotation | the rider's `spin_rate`, `flip_rate`; may make landings impossible | medium |
| Permanent turbo | `boost_mode`, `boost_max_speed`; may go through the scenery | medium |
| Forbidden tricks | trick reported to the scripts by `PostTrickEvent` (0x309918); better: 0 points rather than blocking the button | medium |

## Rules to keep

- Riders and settings belong to the mode: money, records and career do not change. Cut the recording of
  results (`BEScoreInt_SubmitRaceResult` 0x154ab8, `RecordEventResult` 0x1559a8).
- Excessive settings are shown on the podium and have their own ranking.
- The podium stays here, even if the other cutscenes are removed. Cross skips it.
- Controls: Legacy / New options unchanged.

## Taking turns

2 to 8 players, one or more controllers. Each player goes alone on the same event: "Your turn" screen,
Cross, countdown. Ranked by time or score, medals and points added up over the playlist.
The game's podium takes its actors from the riders present in the event: with solo runs, the other
players are not there. To be tested; otherwise, a podium screen of our own.

## Freestyle rivals

Details: `ai-riders.md` (PR 3). In a single event most rivals are simulated: only 1 real one on the
track in slopestyle, none in big air and half-pipe. Their scores are drawn at random. The game's podium
may therefore lack actors there, even with a single player.
Freestyle with two humans already exists (`cGMMPSlopeHandler`).

## Rival settings

All rival settings can be changed here, up to a field made only of blockers. The limit of one blocker
per race only applies outside this mode. Proposed values, not confirmed yet:
- field: mixed, a single role, hidden characters, five times the same rider, five chosen riders;
- blockers: Never, Sometimes, Often, Always;
- CPU level, and rubber banding: Original, Off, Fair.

Profiles, roles and behaviour: `rider-profiles.json` and `ai-riders.md` (PR 3, "In Winter Games mode,
everything is adjustable"); this mode only exposes them.

Coded in PR 3 (`crates/ssx3/src/mods/ai_riders.rs`, not tried in game yet), `ai_riders` section of the
configuration, with `personalities` on:
- `field`: `Originals`, `Mixed`, `Speeders`, `Freestylers`, `Technicians`, `Brawlers`, `Blockers`;
- `blockers`: up to `Always`; `rubber_band`: `Original`, `Off`, `Fair`;
- only blockers: `field = Field::Blockers` and `blockers = Blockers::Always`.

Not done there: five times the same rider, hidden characters only, a fixed CPU level.

## Steps

1. One event started from a menu, with attributes and meter.
2. Playlist, points and medal table.
3. Podium after each event.
4. Taking turns.
5. Excessive settings, forbidden tricks, timer.
6. Rival settings: set the `ai_riders` section for the event, then put the player's own back.

The code goes into `crates/ssx3/src/mods/` (branch `directors-cut`).
