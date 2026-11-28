Status: done

# LOD scheduler stalls after a teleport

Found while measuring the colour, art and light branch; present on `main`
(0b03c594) as well, so it is not that branch's regression. Related:
[Terrain fill latency](../2026-11-20-terrain-fill-latency/spec.md),
[ADR-0007](../../docs/adr/0007-streaming-jobs-run-on-bevy-task-pools.md),
[ADR-0019](../../docs/adr/0019-a-level-is-drawn-until-another-replaces-it.md).

## Problem Statement

After a teleport, LOD levels 2 to 4 sometimes take twice as long to show, and
in one run of eight never show within 60 s:

| Seconds after the jump until fully shown | Fast    | Slow    |
| ---------------------------------------- | ------- | ------- |
| Levels 2 to 4, `main`                    | 25 - 26 | 55 - 60 |

The LOD scheduler does not go idle. In eight `main` runs:

- The limit on coarse Jobs in flight is full throughout, but one LOD level
  takes all of it at a time. The others wait with thousands of Chunks queued.
- After the jump, level 1's Chunks near the Eye rank ahead of every Chunk of
  levels 2 to 4, so level 1 takes every Job until about 2300 of its Chunks are
  held. Even fast runs give levels 2 to 4 no Job for about 8 s.
- A run is slow exactly when level 1 held no Chunk before the jump (runs 1, 2,
  3, 6, 8: 0 held at 21 s; runs 4, 5, 7: 2925 to 4000). The mode is set during
  the World session's opening, not by the teleport.
- In slow runs level-1 Jobs finish at about 50 a second, with 128 in flight and
  about 6 ms of CPU each: the three workers are busy a tenth of the time. Fast
  runs finish 200 to 400 a second.

Open questions:

1. Why does level 1 get no Job during the first 21 s of some runs? Likely, from
   the code alone: every tick the holes pass hands out the holes of levels 5
   to 2, coarsest first, and fills the whole limit before it reaches level 1.
   A level left over when the limit runs out stays due, so level 1 is not
   forgotten; it is just never reached.
2. Why do level-1 Jobs spend most of their time off the CPU in those runs?
   Likely: the three workers are busy with LOD meshes, fluids and Mod ticks
   that the generate counters do not include. Lock contention looks unlikely.

The capture that showed this is gone; both answers are unchecked until a new
one is made.

## Solution

1. **Counters and a new capture.** The flow capture gains the LOD scheduler's
   own numbers, and eight new `main` runs answer both open questions from data.
2. **A coarse settled flag.** A signal, separate from `streaming_settled`, that
   says every coarse LOD level is filled.
3. **Level 1 is not starved by holes.** The holes pass keeps coarsest first but
   takes only part of the limit.
4. **No level takes the whole limit.** Every level with waiting Chunks gets
   Jobs while another level has many queued.
5. **Level-1 Jobs at the CPU's rate**, and **what a busy level 0 means for the
   limit**: both decided from the new capture.
6. **Verification** against `main`, interleaved.

## User Stories

1. As a Player who teleports, I want the far LOD levels to fill in about 25 s
   every time, so that the horizon does not stay empty for a minute.
2. As a Player, I want every coarse LOD level to fill at the same time as the
   others, so that no ring stays empty while a nearer one finishes.
3. As a Player opening a World, I want level 1 to fill during the opening, so
   that the World is not left half drawn when I first move far.
4. As a Player, I want the far horizon to show something right after a jump,
   so that I never look into empty space.
5. As a developer measuring a branch, I want one flag that says the coarse
   levels are filled, so that I can time the fill without reading per-level
   counts.
6. As a developer measuring a branch, I want `streaming_settled` to keep its
   meaning, so that earlier settle times stay comparable.
7. As a developer, I want the capture to show which pass gave each Job and how
   long Jobs took on the wall clock, so that a starved level is visible at once.
8. As a developer, I want a test that fails when a level waits too many ticks,
   so that a starved level cannot return unnoticed.

## Decisions

- The LOD scheduler is the Server's choice, each tick, of which coarse Chunks
  get a Job (GLOSSARY).
- Holes first, coarsest first, stays: right after a jump it puts something on
  the far horizon soonest. Its share of the limit is capped so it ends.
- No level waits without a Job while another takes the whole limit. Even fast
  runs leave levels 2 to 4 without a Job for 8 s today; that is part of the bug.
- `streaming_settled` keeps its level-0 meaning. The coarse levels get their
  own flag, exported beside it.
- New counters are `dev` and `profiling` only, like the existing flow columns.
- Whether a level-0 mesh or light Job in flight drops the coarse limit from 128
  to 16 is decided from the new capture, not now.
- Captures go to `/tmp/lod-stall/`, review-only, never committed.

## Testing

- The highest seam is the LOD streaming system driven by the `lod` test
  Harness, with a chosen budget and settings. Each starvation test counts
  ticks, never wall-clock time, so host load cannot flake it.
- Prior art: the Harness tests that settle the levels and count Jobs in flight.
- A test fails on `main` for each open question before its fix lands.
- The coarse settled flag gets a Harness test: false while any level waits,
  true once all are filled.
- The fill target is a measurement only, interleaved against `main`, per the
  benchmarking notes.

## Out of Scope

- Level 0's own streaming order and its budget. The coarse limit's rule for
  when level 0 counts as busy is in scope.
- The Quality curve and the Distance presets.
- Making a level-1 Job cheaper by reusing held level-0 Chunks, unless the new
  capture shows that is what binds.
- A second task pool to add CPU for coarse Jobs: the budget's notes measured
  that it does not help. A change to which work shares the workers stays open
  if the new capture shows they are busy with other stages.

## Reproduction

`teleport` fixture, release `profiling` build, offscreen 2560x1440, with
`TESSERAE_SCREENSHOT_FLY_S=62` so the run lasts about 61 s after the jump at
about 21.7 s. Per-level times from the game's `shown_s` less the jump time,
checked against `meshed` in `frames.flow.csv`. About half the runs are slow.

## Acceptance

- [x] Both open questions answered: with a test that reproduces the cause
      where it is in the Server's logic, otherwise with the capture that shows
      it.
- [x] No LOD level with Chunks waiting goes without a Job while another level
      takes the whole limit.
- [x] Levels 2 to 4 shown no later than `main` and no slow run, on 8 runs of
      8 interleaved against `main`.
- [x] A flag, separate from `streaming_settled`, that is true only when no
      coarse LOD level has Chunks waiting to generate or mesh, or Jobs in
      flight.
      `streaming_settled` keeps its level-0 meaning, so earlier settle times
      stay comparable.

## Comments

2026-11-25, grilling, round 2:

- The capture in `/tmp/colour-teleport/` is gone. First step: add `dev` and
  `profiling` columns to `frames.flow.csv` (per tick: free slots, levels due,
  Jobs given per level by the holes pass and by the priority pass; per level:
  wall time per Job; CPU summed over every worker stage), then capture 8 new
  `main` runs into `/tmp/lod-stall/`.
- Coarsest holes first stays; the fix caps the holes pass's share of the limit
  so it cannot starve level 1.
- Each open question gets a tick-counting test in the `lod.rs` Harness, not a
  wall-clock one. The 27 s target is a `long.py` measurement only.
- Whether a level-0 mesh or light Job in flight should drop the coarse limit
  from 128 to 16 is decided after the new capture.

2026-11-25: split into tickets 01 to 07 under `issues/`.

2026-11-28: the 27 s target came from the older `main`'s fast runs; current
`main` (`fd81dded`) takes 28.7 s at load 7 with no slow run. By the user's
call, the target is now: levels 2 to 4 no later than `main`, and no slow run.

2026-11-28: done. Question 1 is reproduced by the scheduler tests (ticket 03);
question 2 by the capture and trace (ticket 05): the workers are runnable but
kept off a core. Under load `main` stalls in 5 runs of 8 and the branch in
none (ticket 07).
