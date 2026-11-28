# 06: What level 0 being busy means for the limit

Status: wontfix

Blocked by: 01

Spec: [LOD scheduler stalls after a teleport](../spec.md).

## What to build

Today any level-0 Job in flight, one mesh included, drops the coarse limit from
128 to 16. If ticket 01 shows level 0 is rarely idle in slow runs, this rule is
what sets a run slow or fast. Decide from that data whether only level-0
generate Jobs, or some other test, should count as busy.

## Acceptance

- [ ] The decision recorded here with ticket 01's numbers.
- [ ] If the rule changes: a Harness test of the new rule, and level 0's own
      fill not slower beyond noise, interleaved against `main`. Otherwise
      `wontfix` with the reason.

## Comments

2026-11-28: `wontfix`, by the user's call. Runs 1 and 2 spent the most ticks on
the busy limit (67 to 68% against 54 to 62%), but they were worst because the
holes pass took every slot, not because of the limit itself. With tickets 03
and 04, level 1 gets slots on the busy limit too. Reopen only if ticket 07
misses the 27 s target while the workers are idle.
