# Coarse-level load time

Status: done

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
High and returning to it. Ticket 03 found the workers bind: 170 to 200 s of
generate time on 3 threads, 42% of it level 1, 9% uniform Chunks. So the
work is the pool's size (05) and level 1's cost (06), then keeping the coarse
levels with the World (02). Reordering (01) and skipping uniform jobs (04)
are dropped.

## Decisions

- **Q1. Shown** is, per level, the first frame with no fill hole in the view
  (`fill_holes`), the capture's per-level shown time, and `coarse_settle_s`
  for the whole fill. `profiling` release build, `TESSERAE_QUALITY=high`,
  interleaved CPU-time A/B against `main`, at least 5 pairs, under host load
  as it is; one wall-clock run is never evidence.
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
- **Q10. 01 and 04 are `wontfix`:** uniform Chunks are 9% of the generate
  time, and the ground holds the other 90%, so neither order nor a skip
  moves the fill much (03).
- **Q11. The async pool's size** is ticket 05: 4, 5 and 6 threads in a
  presented window, with what costs the frame; the user picks the count.
  Six threads offscreen: levels 2 to 4 at 40 to 45 s against 60 to 77, the
  frame's median 6 to 11 ms.
- **Q12. Level 1's cost** is ticket 06: where its 17 ms per Chunk goes,
  profiled before a fix is chosen. Columns, as from level 3, are not a
  given: level 1 stands near enough for caves to show.
- **Q13. Keeping coarse levels (02)** is `ready-for-human`, after 05 and 06:
  a return costs the whole fill again, which neither fixes. It needs the
  ADR-0011 amendment and its disk cost measured first.
- **Q14. Of 06's proposals, A first:** keep laid-out Settlements across
  coarse jobs (07), measured before B or C is decided.
- **Q15. 512 Settlements kept** by the coarse placement generator, about
  50 MB, not all of them (136 MB on the spec's World) and not a smaller
  Settlement first.
- **Q16. Order from here:** 05 (the pool's size, in a presented window),
  then 08 (B: level 1's repeated surface queries), then the PR, on this
  branch, in a new session.
- **Q17. A second place** checks the chosen thread count and 08 after both:
  3 rounds each, same seed, a spawn in dense forest with a Settlement in
  reach.
- **Q18. Ticket 05's runs** are presented borderless on the 144 Hz monitor at
  2560x1440, with the screen unlocked.
- **Q19. 5 async threads:** half the cores, at most 5. The fill at High ends
  21% sooner for 0.4 ms of frame median; 6 cost 4 ms and a lasting p99.
- **Q20 to Q22. 08 makes two searches cheaper, the picture unchanged:**
  the bridge search (`crossing`) asks each column's drainage once, not about
  six times, then canopy cover lays a Settlement out only where a column is
  inside its outline (06's C). Each with a bit-identical test and its own
  A/B. Skipping bridges or clearing whole outlines on the coarse levels
  waits on those numbers and before/after captures.
- **Q23. Canopy cover's outline check is dropped:** within noise over five
  rounds (08), so it is not worth its code.
- **Q24. After this branch,** on `tech/coarse-level-cache`: keeping the
  coarse levels (02) first, then exact savings from a new profile, then the
  look changes of Q21 only if those run out. See
  [Coarse-level cache](../2026-11-29-coarse-level-cache/spec.md).

## Out of scope

- The budget caps themselves (`LodBudget`), unless 03 shows a cap change
  alone meets the target; then that is a decision for the user.
- Level 0's fill and order.

## Testing

- A unit test per ordering rule in `server/lod.rs` beside `walk`'s.
- Ticket 06's and 08's tests keep passing
  (`a_stand_in_draws_its_ground_and_none_of_its_trees`).
- Captures and CSVs in `/tmp/coarse-load/`, never committed.
