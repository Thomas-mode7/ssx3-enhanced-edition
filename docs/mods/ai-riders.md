# AI riders: profiles, rubber banding, multi-rider events

From reading the code (PS2 base). The first part is coded in `crates/ssx3/src/mods/ai_riders.rs` (F2, "Adversaires");
its hooks have unit tests. First try in game: the rivals work, but were far too easy for an expert on Snow Jam, hence the
difficulty setting (not tried in game yet).

## Coded

| Setting (`ai_riders` in `ssx3-mods.json`) | Values (default first) |
|---|---|
| `difficulty` | `hard`, `original`, `expert`, `legend` |
| `rubber_band` | `fair`, `off`, `original` |
| `freeze_difficulty` | `false`, `true`: wins and losses no longer change the hidden difficulty |
| `personalities` | `true`, `false`: profiles on or off |
| `field` | `mixed`, `originals`, `speeders`, `freestylers`, `technicians`, `brawlers`, `blockers` |
| `blockers` | `sometimes` (3 s out of 15), `often` (5 s out of 10), `always`, `never` |

- **Difficulty** (no speed is faked, only what a player could also have):

| | Attributes | Boost (above 50) | Trick skill | Lines |
|---|---|---|---|---|
| Hard | 2 levels above the peak's or the player's mean, whichever is higher | at least 60 | +0.15 | class 1 at least |
| Expert | 4 levels above | at least 80 | +0.3 | class 2 for riders 1 and 2, else 1; shortcuts |
| Legend | the character's maximum everywhere | 100 | 1 | as Expert |

  In Expert and Legend, the Fair mode no longer makes a leading rider ease off. The lines are those of the game's "max AI"
  cheat. Scores that the game draws without a rider on the course (freestyle) are not affected.
- Why the early events are easy: on the first peak the game puts all seven attributes of every CPU rider at level 1 of
  about 11 (0x10c9a8), whatever the player's own. Fair and Off do not make it easier: the original only slows down riders
  that are ahead; its speed-up is kept for a cheat.
- **The game's line-up is never changed**: bodies, outfits and names stay those of its own draw. A profile only answers
  for a CPU rider when the game asks for its attributes or skills. Nothing goes into the save.
- Which profile: from the character (or the hidden appearance, matched by its short name in 0x43fa38) and a draw number
  taken from the race's line-up, so a rider keeps its profile through the heats. An unknown hidden rider stays neutral.
- A field of one role gives that role to every CPU rider, whatever its body. Another module, such as Winter Games, only
  has to set `field` and `blockers`.
- CPU rider: `BE_GetRiderProfile` 0x14a0e0 answers 2.
- Fair: the gap to the player adds at most 15 to the aggression (0 to 100) and 0.15 to the trick skill (0 to 1), full at
  500 m; it fades out between 1500 m and 500 m from the finish. The speed is never touched.
- Blocking: the player less than 20 m behind, more than 300 m from the finish. The rider gets the game's own grudge
  (`pissed_off`), which makes it target the player; then `GetSteerTarget` 0x100610 is moved onto the player's line, by
  5 m at most. One blocker at a time, except with `always`.
- Attribute numbers, **deduced** from what each one acts on: 0 edging, 1 speed, 2 acceleration, 3 spin, 4 stability,
  5 toughness (the rider's mass), 6 tricks. To be confirmed on the attribute screen.
- Skills are not re-centred on the riders drawn: a field of brawlers is more aggressive than the original.

Not coded, waiting for the disc: outfits and names of the invented riders, and Ombre, who stays out of the draw until he
has his looks and effects.

To check in game first: that blockers really cut in (the target search has limits stored in the game's data), then the
attribute numbers, then the feel of the Fair mode.

## Today

- A CPU rider's character depends on its **starting slot** (1 to 5), not on who it is: `ApplyDifficulty` 0x10c4f8
  (`ssx3-game-ai/src/computer_2.rs`). Aggression 0 to 100 (boosts above 50), trick skill 0 to 1.
- All seven attributes of a CPU rider share one level, 1, 4 or 7 by peak: `SetAttribsForPeak` 0x10c9a8
  (`computer_10.rs`).
- Equipment: `Rider_GetEquippedBolts` 0x11bbe8 reads the rider's profile. A CPU rider uses profile 2, so probably
  the default outfit (to be confirmed).

## Profiles: a field of 50

Goal: 40 to 50 riders, F-Zero style, told apart by name, equipment and attributes; an all-black Mac with a balaclava,
like the black car in Ridge Racer; and "blockers" that get in the way.

Data: `rider-profiles.json`: the 10 originals, the 20 hidden riders (list in PR 2) and 20 invented ones. Roles, `base`,
and the invented names and outfits are starting choices, not game data.

- `base`: the character that lends its body, animations and voice. `outfit`: the intended look, in words.
  `equipment`: empty until the item ids can be read from the disc.
- `attributes`: offset from the peak's level, applied at 1/3, 2/3 then 3/3 (peaks 1, 2, 3), rounded. They add up to
  zero on every peak, except for `boss`. Clamp to the character's maximum (0x5308e0).
- `aggression`, `trick_skill`: offsets from the starting slot's values, to be re-centred on the 5 riders drawn so the
  average difficulty stays the same. `retaliation`: chance to hit back (0.25 in the original, 0x10da10).
- `effects` (optional): palette and when it shows, see Ombre below.
- `shortcuts`: `should_take_shortcuts`. `blocking`: 0 to 1, how much the rider wants to block the way.

### Hidden riders are skins

- Every rider has a character (0 to 9) and an appearance (`iCheatCharacters`, 10 to 29, 0 for none). The appearance
  replaces all accessories (`Rider_GetEquippedBolts`), the displayed name (table 0x43fa38) and the size
  (`BE_GetRiderSizeScale` 0x14efa8).
- The game **already races them as CPU riders**: `GMHandler1_PickOpponents` 0x23a4f0 draws two, from 10 to 17, for the
  career heats. `SetupRiderSlots` 0x23a668 then gives them the player's character as their base.
- So for the field: draw the profiles in 0x23a4f0, then set character and appearance in 0x23a668. An invented profile
  would be one more appearance, above 29. To read from the disc: which number has which name.

### What the code allows

| Need | Hook |
|---|---|
| Two different Macs in one race | attributes are stored per character, so shared: answer per rider |
| Outfit per rider | `Rider_GetEquippedBolts` 0x11bbe8 takes the rider: return the profile's list |
| Displayed name | `BE_GetRiderDisplayName` 0x14ee58, per rider. See also 0x14ee28 and 0x14ef00 |
| Skills | after 0x10c758 in `ai_create_computer_riders` 0x129e20 (`ai_15.rs`) |

Attributes per rider: `BECharInt_GetAttrib0..6` (0x148410 to 0x1488f0) and `..Factor` (0x148d80 to 0x149690) take the
rider's index. Skills: start from the original values, since 0x10c758 is called several times.

Looks (board, clothes) are loaded per rider, but the memory cost of 5 different outfits has yet to be measured.
Commentary and voice lines will keep the base character's name.

### Blockers

In the original, no CPU rider was found to block the way: `CruiseChaseRider` 0x100f88 follows another CPU rider, and
`CruiseChaseRival` 0x100b90 aims 3 m ahead of its rival. Blocking is therefore new behaviour: aim at a point ahead of
the player, on their line, when they are close behind. Proposed safeguards: one blocker per race, a few seconds of
blocking then a pause, nothing in the last metres, and a Never / Sometimes / Often setting.
Coded, see above.

### Ombre, the black Mac

Stronger everywhere (+3 on peak 3), no rubber banding. Proposed as a rare appearance, with the outfit as a reward for
winning. It needs an appearance of its own, like a hidden rider: all black takes its own textures or a tint, because
replacement textures (`textures/replace`) would affect every Mac.

#### Black-light effects

Wanted: flames and effects in black light (ultraviolet) on Ombre. Proposed look: a black flame core, violet edges,
fluorescent violet and blue sparks and trail.

| Ombre is | Effects |
|---|---|
| a CPU rider | always on, stronger while boosting |
| the player, once unlocked | follow the combo: hands at x10, head at x20, board at x30, out when the combo ends |

What the code offers, to be tried in game:

- `cBoltOnFXInterface_RefreshEmitters` 0x2eccb8 creates the particle emitters tied to worn items, for any rider, CPU
  riders included. An item gives an attachment kind (+0x11) and up to two effect ids (+0x12, +0x13); a rider has room
  for 15 emitters. The game sells flaming head, hands and board items, which probably go through here.
- `RiderBase_UpdatePowerUpTrail` 0x2eadd0 adds a coloured light around the rider (blue today) and a board trail: a
  violet light would tint the snow and the rider.
- The effect needs its own colours for this one rider: recolouring the shared flame effect would change it for all.
- An additive particle cannot be black, so the dark core needs a subtractive or alpha-blended pass. The renderer
  already supports subtraction.
- Combo level: `ridermetrix` (`RiderMetrix_AddComboPoints` 0x117638, `RiderMetrix_BankCombo` 0x117718). The x10 / x20 /
  x30 steps are those planned for `combo_vfx.rs`, which should take a palette per rider: "blacklight" is Ombre's.

### In Winter Games mode, everything is adjustable

These settings can be unlocked in Winter Games mode, for example for a race with only blockers. The safeguards above
are only defaults (career). Another module must be able to choose the field. Proposed settings, per event or playlist:

| Setting | Values |
|---|---|
| Field | mixed, a single `role`, hidden riders only, five times the same rider, five chosen riders |
| Blockers | Never, Sometimes, Often, Always (no limit on their number) |
| CPU level | by peak, or fixed, up to the maximum |
| Rubber banding | Original, Off, Fair |

## Rubber banding

`compute_rubber_band` 0x10def0 (`computer_7.rs`) changes the CPU rider's time scale.

- Slot 1: no effect. Slots 2 to 5: slowed down when more than 500 m ahead of the player (0.91 at 500 m, about 0.45 at
  1 km). Speed-up: only with the "max AI" cheat.
- Nothing within 500 m of the finish, nor in multiplayer.
- The per-slot thresholds are overwritten with ±500 m in `ai_update_rider_relations` 0x10f560: probably an original
  bug.
- Hidden difficulty 0 to 2: goes up or down after two wins or two losses (0x147d20, 0x147e18).

Proposed setting:

| Position | Effect |
|---|---|
| Original | unchanged |
| Off | 0x10def0 always returns 1.0 |
| Fair | like Off, plus small capped offsets on risk-taking and mistakes, fading to zero near the finish |

Separate option: freeze the hidden difficulty. The capped offsets come from E. Jimenez, "The Pure Advantage".

## Multi-rider events and free ride

- Types: 0 race, 1 slopestyle, 2 big air, 3 half-pipe. `number_ai - sim_ai` = rivals really on the course.
- Single event: one real rival in slopestyle, none in big air and half-pipe; the other scores are drawn from
  thresholds (`GMHandler0_InitStandings` 0x239aa0).
- Slopestyle with 6 riders: `sim_ai` at 0, real scores in the standings. Half-pipe: rather 2 or 3 CPU riders, staggered
  starts, no collisions.
- Two humans: freestyle is already supported (`cGMMPSlopeHandler`, slot 9).
- Free ride (`GMHandler2_Reset` 0x23b170): `number_ai` = 0, no two-player entry. CPU riders need a cruising behaviour.

To check with the disc: AI paths on these courses and outside events, memory, results screens.

## Sources

- Hidden rider names: SSX 3 guides by vix (v1.6), gondee (v1.0) and E. Robertson (v0.1, GameCube) on GameFAQs.
  Details and links belong with the unlock list in PR 2.
- "Fair" rubber banding: Eduardo Jimenez,
  [The Pure Advantage: Advanced Racing Game AI](https://gamedeveloper.com/design/the-pure-advantage-advanced-racing-game-ai).
- Everything else: this repository's code.
