# 04: Profile the new-World fill again

Status: done

Blocked by: 03, 08

Spec: [Coarse-level cache](../spec.md).

## What to do

`sample` the async workers during a new World's fill on this branch, with
`/tmp/coarse-load/tools/sample-run.sh` and `sample-tree.py`, as tickets 06
and 08 of the load-time spec did: the spec's World at High, 5 threads.
Break the coarse generate time down by level and by pass, and list savings
that change nothing on screen, with what each bounds. Candidates from the
load-time spec:

- An exact early-out for bridge cells that cannot hold a gap (05).
- Level 1's remaining cost (06).

## Acceptance

- The breakdown and the candidates in Comments; the user picks before any is
  built, as Q25 onwards.

## Comments

2026-11-29: `sample` of the 5 async workers from 12 to 37 s of a new World's
fill at `340859fc`, the spec's World at High, host load 7 to 13, in
`/tmp/coarse-load/s04-sample`: 50 210 samples, 44 838 (89%) in coarse
generate jobs, 4 063 (8%) in coarse mesh jobs. Each function counted once
per stack, so the shares overlap; of the generate jobs:

| Where                                                  | Share |
| ------------------------------------------------------ | ----- |
| Standing level 0's content on the ground               | 61%   |
| - bridge searches (`crossing`), every caller           | 25%   |
| -- asked by level 1's tree Impostors (`cell_plants`)   | 21%   |
| - canopy cover, levels 2 and up                        | 20%   |
| - Settlement layout (`lay_out`), every caller          | 18%   |
| The ground itself (`generate_coarse`)                  | 33%   |
| - level 0 and 1 children generated (`Worldgen::chunk`) | 29%   |
| `Drainage::wet`, every caller                          | 46%   |

Candidates that change nothing on screen, for the user to pick (Q33):

- **A. A dry column answers `Drainage::wet` at once.** Each ask walks a
  stencil of drainage nodes round the column for channels and lakes, and
  most columns have none near. A per-node flag, worked out once per region
  when it is solved, would let a column with nothing within its stencil
  return dry without the walk. Exact: the same answer from the same nodes.
  Bounds: up to 46% of the coarse generate time, and level 0's generation,
  map and spawn ask it too.
- **B. A bridge cell that cannot hold a gap is not searched** (05). A gap is
  water under the middle third, or ground 2 m below both landings. The
  search samples every column of its cell; an exact early-out needs a
  bound on the cell's water and relief cheaper than that, which is not
  read yet. Bounds: up to 25%.
- **C. Level 1's children** (06): 29% is generating the level-0 Chunks it is
  downsampled from, caves and all, which ADR-0011 keeps on purpose (Q12 of
  the load-time spec); nothing exact found beyond A's share of it.
- **D. Settlement layout in canopy cover**: 18%, and what would move it is
  keeping more Settlements, which Q15 of the load-time spec declined.
