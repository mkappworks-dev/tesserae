# 04: No LOD level takes the whole limit

Status: ready-for-agent

Blocked by: 03

Spec: [LOD scheduler stalls after a teleport](../spec.md).

## What to build

After a jump, every coarse LOD level with Chunks waiting gets Jobs, even while
level 1's near Chunks outrank all of theirs. Today level 1 takes the whole
limit until about 2300 of its Chunks are held, and levels 2 to 4 wait about 8 s
even in fast runs. Blocked by 03 because both change how the LOD scheduler
hands out the limit, not because this needs 03's result.

## Acceptance

- [ ] A Harness test, counting ticks, that fails on `main`: after a jump, a
      level with Chunks waiting gets no Job for many ticks.
- [ ] The test passes; every level with waiting Chunks gets a Job within a
      stated number of ticks.
- [ ] Nearer Chunks still come first within a level.

## Comments

2026-11-26: after the holes pass, a shared pass gives each level that is due
or has jobs in flight up to an even share of the limit, by priority; then the
rest go by priority alone, so a level alone still fills the limit. Two Harness
tests, not yet run: level 1's eight nearest Chunks and four far level-3 Chunks
regenerating under a limit of 4 split it, and level 1 alone takes all 4.
