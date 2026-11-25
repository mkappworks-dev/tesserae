# 03: Level 1 gets Jobs while coarser holes wait

Status: ready-for-agent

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

- [ ] A Harness test, counting ticks with the busy limit, that fails on `main`:
      level 1 gets no Job for many ticks while coarser levels have holes.
- [ ] The test passes; level 1 gets a Job within a stated number of ticks.
- [ ] A test still shows that a hole at the coarsest level gets a Job before
      level 1's Chunks after a jump.

## Comments
