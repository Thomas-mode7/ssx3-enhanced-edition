# Known bugs and exploits of the original game

Source: gondee's FAQ v1.0 and Monster Tricks v1.0 (PS2), reworded. Not reproduced.
Fixing an exploit changes the balance of the game: offer it as an option, never by default.

| Bug | Where | Trigger and effect | Verdict |
|---|---|---|---|
| **Game freeze** | Snow Jam | leave the world, then press Select too late: respawn outside the event, the game freezes | to fix |
| Hole in the boundary | Snow Jam | after the small pit, before the blue rail: the mound with trees on the right lets you jump the boundary. Endless fall; Select after 12 to 14 s puts you back further down | to fix with the previous one |
| Progress display | Snow Jam | during that fall, the percentage goes from 24% to 30% | same cause |
| Select moves you forward | Ruthless Ridge, Ruthless, Intimidator, Gravitude, Metro-City | in some places the reset point is ahead (see the list below) | to fix (Mode7): Select may complete a missed jump over a void, always with a penalty, but must never save time or skip a whole tunnel or section |
| Air time through Select | challenge 82 (Much-2-Much) | repeated Select: each drop counts towards the 23 s | leave alone (Select) |
| Grinds counted several times | challenges 25 to 27 and 64 | jumping and landing on the same rail counts one more object | option |
| Same bag counted several times | challenges 77 to 79 | staying close to a single bag is enough | option |
| Risk-free points | score challenges without a timer | spinning press, handstand or 180 on the spot | option |
| **Smurphy Trick** | freestyle | Monster Trick, short pause, then a 180 or another Monster Trick: full bonus despite the repeat | **keep** in Legacy, no effect in New (Mode7) |
| 180 counted twice | fences | a 180 also counts as "180 to rail"; x3 with a nose press | option |
| Wired 180 | rails | jump and direction in rhythm during a nose press: x5 or more per landing | option |
| Combo from repeated presses | rails | flick the right stick quickly: hundreds of small tricks (826x reported) | option |
| Faster rotation by tapping | in the air | auto-correction finishes the turn faster than normal rotation | keep |
| Landing without slowdown | race | a press, or Cross held on landing, skips the animation | keep |
| Prewind cannot be cancelled | on the ground | once Cross is held, you have to jump | Legacy / New option |
| Shove against a rival | race | hitting at the moment of the rival's blow gives boost and speed | keep |
| Unstable camera | Schizophrenia | in the side pipes, mostly around 2/5 of the way down | to investigate |

Holes and Select shortcuts are banned for Twin Galaxies records.

## Repeated trick penalty (decided by Mode7, 2026-12-29)

The Smurphy Trick, which bypasses it with one extra input, is the foundation of the scoring experience:
it stays active by default. Requested setting, not coded:

- **Legacy** (default): original penalty and bypass.
- **New**: the Smurphy Trick has no effect, a repeated trick is always penalised.
  Two identical Monster Tricks in the same jump: the second one is penalised.

## Where Select moves you forward (test cases)

Approximate places from the walkthroughs in the Complete FAQ, in downhill order. "Ends at" is where the
rider is put back.

| Track | Press Select | Ends at | Reported by |
|---|---|---|---|
| Ruthless Ridge | after the cannon jump and falling rocks, halfway along the second rock overhang | main path, before a left turn | laidback0378 |
| Ruthless Ridge | on the high road, just before hitting the rocks under the house | main path, past the snow overpass | laidback0378 |
| Ruthless Ridge | near the end, after cutting hard left at the turn, by the strip of light on the snow | a little ahead, one jump left | laidback0378 |
| Ruthless | after the waterfall logs, on reaching the cliff edge | bottom of the gully | laidback0378 |
| Ruthless | end of the middle path, off the last big jump to the left, after about 2 s | bottom of the jump, near the finish | laidback0378 |
| Intimidator | after the rail that follows the bridge, when about to land out of bounds | start of the tube | LLCoolDave |
| Intimidator | jumping right over the spiral | end of the spiral, which is skipped | LLCoolDave |
| Gravitude | after the diagonal jump over the right wall, on touching the ground past the lower jump | before the next left turn | laidback0378 |
| Gravitude | gate challenge, on hitting the second collapsing bridge | far side of the bridge, facing the gate | not named |
| Metro-City | Grinding Tin challenge, just before the first gap | just before a left turn, past the gap | WaPiTi |
| Snow Jam | in the endless fall described above, after 12 to 14 s | further down the track; too late freezes the game | gondee |

## Credits

The facts in this note come from the work of these GameFAQs authors:

- [SSX 3 Complete FAQ](https://gamefaqs.gamespot.com/ps2/914646-ssx-3/faqs/26460) by **gondee** (v1.0, PS2)
- [Monster Tricks FAQ](https://gamefaqs.gamespot.com/ps2/914646-ssx-3/faqs/28941) by **gondee** (v1.0, PS2)

Techniques inside the Complete FAQ are credited there to their discoverers: L12 SmURphY and NDogg6 (Smurphy
Trick), igloo (Wired 180), AOSO and Frost (landing without slowdown), Cpd4224 (shove against a rival).
