# 03: Level 1 gets Jobs while coarser holes wait

Status: done

Blocked by: 01

Spec: [LOD scheduler stalls after a teleport](../spec.md).

## What to build

During a World session's opening, level 1 gets Jobs even while levels 2 to 5
still have holes. Holes first, coarsest first, stays: right after a jump the
far horizon still shows something soonest. The holes pass takes only part of
the limit, so it ends.

Confirm the cause against ticket 01's findings first. If the data names a
different cause for open question 1, fix that one instead and record why here.

## Acceptance

- [x] A Harness test, counting ticks with the busy limit, that fails on `main`:
      level 1 gets no Job for many ticks while coarser levels have holes.
- [x] The test passes; level 1 gets a Job within a stated number of ticks.
- [x] A test still shows that in the first tick after a jump, the coarsest
      level's holes get Jobs.

## Comments

2026-11-26: written ahead of ticket 01's capture, by the user's choice to run
everything at the end; the capture still has to confirm the cause. The holes
pass takes at most half the tick's free slots, rounded down, and the rest go
by priority. `walk` became a stepper, `Walk`, so dispatch can leave the holes
early; mesh dispatch still walks it whole. Two Harness tests, not yet run: an
opening tick and the first tick after a jump, each with 8 slots and jobs held.

2026-11-28: done. Ticket 01's capture confirmed the cause. Both tests fail
with `main`'s rule (holes pass uncapped, no shares) put back by hand, and pass
with the cap: level 1 gets Jobs in the opening tick itself.
