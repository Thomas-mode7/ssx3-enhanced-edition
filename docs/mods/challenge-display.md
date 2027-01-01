# Challenge instructions: trick inputs and slalom arrow

Requested on 2026-12-29. Studied in the code, nothing is coded or seen in game.
The inputs come from `tricks.md` and `challenges.md` (PR 2). Show nothing for those marked `?`. The full
list of the 88 challenges is in `challenges.md`, with the help that fits each one (input or arrow).

## A. Input under the requested trick

Goal: under the name in red, a line with the buttons to press and to hold.

- `BEMissionInt_GetMissionText1..3` (0x153c88, 0x153cd8, 0x153d28): a challenge's texts.
- `Trick_BuildName` (0x116950): a trick's name from its id.
- `Trick_GetBonusTrickName` (0x116e08): name of a requested Monster Trick (table of 24 entries).
- `HUD_LayoutIconText` (0x1e92a8) and `HUD_DrawIconText` (0x1e95a0): text with pictures, `@name` is
  replaced by a picture. The names of the button pictures are to be read from the disc.
- `beintbagt.rs`: tricks equipped per rider, 0x530ec0. To check: if the button is there, read it there,
  because the same trick can change button with the equipment.

Method: recognise the trick's name in the instruction, look up its input, add the line. Unknown trick or
uncertain button: show nothing rather than wrong help.

To find with the disc image: the call that draws the red text, probably made by a script on the disc.

## B. Slalom arrow

- `WScriptMan_CheckRiderGate(who, previous, gate, next)` (0x30bfc0): the script passes it the gate to
  go through and its neighbours. Answer: 1 passed, 0 approaching, -1 missed.
- Position of a gate: `RECORD_POINT` of its instance (`wscriptman.rs`, `vector_at`).
- The game's own `PathArrow` cannot be used: `Update` (0x396918) and `Render` (0x396920) are empty. Only
  its settings menu is left. We have to draw our own.

Method: wrap 0x30bfc0 (player only), remember the gate, draw an arrow above the rider turned towards it.
It points at the next gate once this one is passed and disappears when the calls stop (challenge over,
left or restarted).

To check with the disc image: which slaloms use this function, and whether it is called continuously.

According to the guides: gates in challenges 21, 30 to 32, 41 to 43, 53 to 55, 68 to 70; hoops in 11,
12, 50 to 52, 63. On Gravitude, some gates are behind Out of Bounds signs: the arrow must lead there all
the same, and the Out of Bounds aid must not contradict it.
Dizzy Spells, Tight Rope Artist and Trick Sergeant: tricks to be read from the game, no guide lists them.

## Planned settings

Two separate switches in the overlay. Neither touches the controls or the outcome of the challenge.

## Credits

The challenge numbers, gates and hoops above are facts restated from these guides:
- [Guide and Walkthrough (PS2)](https://gamefaqs.gamespot.com/ps2/914646-ssx-3/faqs/26460) by gondee
- [Game Checklist (PS2)](https://gamefaqs.gamespot.com/ps2/914646-ssx-3/faqs/26740) by vix

The trick inputs come from the guides credited in `credits.md` (PR 2). When inputs go into the code, credit
their guides, with links, beside the data.
