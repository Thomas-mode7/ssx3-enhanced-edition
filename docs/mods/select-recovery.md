# Recovery with Select: never a way to gain time

Requested on 2026-12-29. Studied in the code, nothing is coded or seen in game.

## Rule

- Select must never save time.
- It may complete a failed jump over the void, at a cost.
- It must not skip a tunnel or a whole section.
- Everything else stays as in the original. Legacy / New option, like any change to the controls.

## Why it can move the rider forward

`Rider_SnapToNearestAIPath` (0x112d58) looks at the AI paths near the rider's **current** position, in
the air or falling, and keeps the one whose nearest point, and the point 796 units further along, are
closest. Neither the last place on the ground nor the distance gained is taken into account. A rider who
falls off next to a lower part of the track is therefore put back on that lower part.

Original cost (`put_rider_back` in `ai_14.rs`, `RiderMetrix_OnRiderReset` 0x119368): a fade, the points of
the trick and combo in progress, and part of the boost meter. No time is added.

## Method (New)

1. Remember the last safe point on the ground: AI path, distance along it, distance left to the finish, tick.
2. On a reset, let the game choose its point, then compare the distance left to the finish.
3. No ground gained: keep the original result.
4. Ground gained over a void jump: accept it, up to the end of that jump. The AI paths carry jump events
   with a start and a length (used by `ComputerActorRider_ThinkPrewind`, 0x10aa70). The fade then lasts
   long enough for the recovery to cost more than the clean jump: its normal duration plus 2 s (to be tuned).
5. Ground gained any other way: put the rider back at the last safe point.

Applies to Select and to the automatic reset, otherwise falling on purpose would be the way round it.
Computer riders and replays keep the original.

## Bugs fixed on the way

The Snow Jam recoveries listed in `known-bugs.md` (PR 2) also land too far ahead or outside the event:
step 5 should cover them. To be confirmed.

## To check with the disc image

- Whether every void jump (Intimidator, Gravitude...) has a jump event on its AI path.
- Shortcuts: the distance left to the finish must not treat a real shortcut as a gain.
- The 11 places listed in `known-bugs.md` (PR 2, guides credited there). Two set the limits: the
  Intimidator spiral skips a section and must be refused; the first gap on Metro-City looks like a plain
  void jump and should be allowed at a cost.
