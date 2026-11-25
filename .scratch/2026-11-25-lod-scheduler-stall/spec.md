Status: ready-for-agent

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

Open questions, which the work answers first:

1. Why does level 1 get no Job during the first 21 s of some runs?
2. Why do level-1 Jobs spend most of their time off the CPU in those runs?

## Reproduction

`teleport` fixture, release `profiling` build, offscreen 2560x1440, with
`TESSERAE_SCREENSHOT_FLY_S=62` so the run lasts about 61 s after the jump at
about 21.7 s. Per-level times from the game's `shown_s` less the jump time,
checked against `meshed` in `frames.flow.csv`. About half the runs are slow.
Evidence, untracked: `/tmp/colour-teleport/` (`s2.log`, `s2-table.txt`,
`s2/teleport-main-1/` shows the slow mode clearly; runner `long.py`).

## Acceptance

- [ ] Both open questions answered, each with a test that reproduces it.
- [ ] No LOD level with Chunks waiting goes without a Job while another level
      takes the whole limit.
- [ ] Levels 2 to 4 shown within 27 s of the jump on 8 runs of 8, interleaved
      against `main` with `long.py`.
- [ ] A flag, separate from `streaming_settled`, that is true only when no
      coarse LOD level has Chunks waiting or Jobs in flight.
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
