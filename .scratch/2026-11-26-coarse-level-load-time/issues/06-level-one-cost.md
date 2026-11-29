# 06: Find where level 1's generate time goes

Status: done

Spec: [Coarse-level load time](../spec.md).

## What to do

A level-1 Chunk that is not uniform costs about 17 ms to generate, against
about 3.6 ms at levels 3 and 4, and level 1 is 42% of the coarse generate
time at High (03). Profile its job on the workers during a fill: the eight
level-0 Chunks it is downsampled from, `agree`, the trees and Structures
stood on it, the seam openings.

## Acceptance

- A breakdown of the job's time in Comments, from a sampled profile of the
  spec's World at High.
- A proposed fix per large part, with what it would change on screen; the
  user picks before any is built.

## Comments
2026-11-28: `sample` of the 3 async workers from 12 to 37 s of a fill on
`main` plus 03's tooling, the spec's World at High, in
`/tmp/coarse-load/sample1`: 26 369 samples, all levels together, each
function counted once per stack.

| Where                                          | Share |
| ---------------------------------------------- | ----- |
| Coarse generate jobs                           | 92%   |
| Standing level 0's content on them             | 76%   |
| - Canopy cover, levels 2 and up                | 41%   |
| - Structures near, levels 1 to 3               | 21%   |
| - Level 1's tree Impostors (`cell_plants`)     | 20%   |
| - Settlement paths (`pave`)                    | 9%    |
| The ground itself (`generate_coarse`)          | 10%   |
| Coarse mesh jobs                               | 8%    |
| Settlement layout (`lay_out`), every caller    | 43%   |
| `Drainage::wet` outside `lay_out`              | 34%   |

- The ground is cheap; the cost is asking level 0 where its Settlements,
  trees and Structures are, Chunk by Chunk. Each ask lays its Settlement out
  again (`lay_out`, `plot`, `surface_height_m`, `Drainage::wet`): the open
  follow-up from the worldgen performance spec, here at every coarse level.
- Level 1's 17 ms is mostly its Impostors and Structures, not its eight
  level-0 Chunks.

Proposed, none built:

- A: keep each laid-out Settlement, by its founding, across jobs. A pure
  function of the seed, so nothing changes on screen and level 0 gains too.
  Bounds: up to 43% of the coarse workers' time.
- B: within one job, keep `surface_height_m` per level-0 column it asks,
  since the canopy, Structure and Impostor passes ask the same columns.
  Nothing changes on screen. Bounds: part of the 34% left after A.
- C: at levels 2 and up, test a canopy column against Settlements only
  where a founding's bounds reach it. Nothing changes on screen if the
  bounds hold every layout; to check against A first.

2026-11-28: the user picked A, built as 07 (spec, Q14). B and C wait on what
07 leaves: level 1, unchanged by A, is still about 40% of the fill.
