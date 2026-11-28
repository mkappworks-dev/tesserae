# Coarse-level load time

Status: ready-for-agent

Source: branch `tech/coarse-level-load-time`, on `main` at `dcf63f45` (#79).
Raised by ticket 08 of
[Colour, art and light](../2026-11-23-colour-art-and-shader/spec.md), whose
stand-in fix (`lod::bare`) is on `main`. Follows
[LOD scheduler stall](../2026-11-25-lod-scheduler-stall/spec.md) (#79), whose
counters and coarse settled flag this spec measures with. Tickets:
[issues/](issues/).

## Problem Statement

At the High preset (reach 7 km) the land past level 0 shows only 15 to 25 s
after a World opens, new or returning. Measured on a copy of the user's World
(seed 16752804544220520129): levels 1 to 4 are about 27 000 Chunks; at 12 s
level 0 was done at 3.2 s and level 5 at 7.2 s, and level 1 had 16 of 3084
meshed. Until then level 5 stands in for levels 1 to 4, bare of trees.

Read from source:

- **Coarse levels go first.** The holes pass hands out holes coarsest level
  first. Since #79 it takes at most half the free slots and every level gets
  a share of the rest; the numbers above are from before #79, so ticket 03
  measures again.
- **Most of the work draws nothing.** About three quarters of those Chunks are
  uniform sky or solid rock (level 1: 83% uniform, 27% with anything to draw).
  The order does not know the surface: it ranks by distance and view alone.
- **Each Chunk costs a job slot.** `LodBudget`'s note: the in-flight caps, not
  the CPU, set how soon the field fills. A sky Chunk that `agree` already knows
  from the surface bounds still takes a slot and a tick like a surface one.
- **Nothing coarse is kept.** ADR-0011: coarse levels are derived, never
  stored, so a return generates them all again.

## Solution

Measure first: what binds the coarse fill (the caps, the CPU, or the order)
and the time to each level shown, opening a new World with the seed above at
High and returning to it. Then send each level's surface band before its sky and
rock, across levels, and make a Chunk the bounds prove uniform without a job.
Keeping the coarse levels with the World waits on those results.

## Decisions

- **Q1. Shown** is, per level, the first frame with no fill hole in the view
  (`fill_holes`), the capture's per-level shown time, and `coarse_settle_s`
  for the whole fill. `profiling`
  release build, `TESSERAE_QUALITY=high`, interleaved CPU-time A/B against
  `main`, at least 5 pairs, under host load as it is; one wall-clock run is
  never evidence.
- **Q2. Target:** the ground of levels 1 to 4 drawn within 5 s of level 0
  settling at High on the M5; trees may follow. Level 0's settle no worse
  than noise.
- **Q3. The surface is read from the coarser level already sent:** a
  coarse Chunk neither all air nor all rock has children that cross the
  ground, and they go first. Children of a uniform parent are generated
  after, not skipped: they can still hold a few blocks of ground or trees.
  The world-wide `surface_bounds_m` is too wide on hilly ground to order by.
- **Q4. Across levels:** the surface of levels 5 to 1, coarsest first, then
  their sky and rock. Not every Chunk of level 5, then of level 4.
- **Q5. Known-uniform Chunks without a job** are in scope, limited to what
  `agree`'s early-out already proves (no Structures, no changed child), if
  ticket 03 shows the caps bind.
- **Q6. Ticket 06's hold-back rules** (`send_withheld`, `hand_over`) stay as
  they are; a test pins that a surface Chunk is sent before its sky
  neighbour is generated, as the coarser level draws that neighbour.
- **Q7. Keeping coarse levels** is `needs-info` until 01 and 04 are
  measured. If a return still takes over 5 s, it is a disposable cache beside
  the World, not in the save, keyed by generator version and Mod set, and a
  new ADR amends ADR-0011.
- **Q8. Test World:** a new World with seed 16752804544220520129 at High,
  under `/tmp/coarse-load/`; the user's saved Worlds are never written. Coarse
  levels from level 2 out read the generator alone, so a new World matches
  the user's there.

## Out of scope

- The budget caps themselves (`LodBudget`), unless 03 shows a cap change
  alone meets the target; then that is a decision for the user.
- Level 0's fill and order.

## Testing

- A unit test per ordering rule in `server/lod.rs` beside `walk`'s.
- Ticket 06's and 08's tests keep passing
  (`a_stand_in_draws_its_ground_and_none_of_its_trees`).
- Captures and CSVs in `/tmp/coarse-load/`, never committed.
