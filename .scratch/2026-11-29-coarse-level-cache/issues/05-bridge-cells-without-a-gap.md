# 05: Skip the bridge search where no gap can be

Status: wontfix

Blocked by: 04, 09

Spec: [Coarse-level cache](../spec.md).

## What to do

The bridge search (`crossing`) is about 35% of the coarse generate time
(08 of the load-time spec), and most cells it searches have no gap to
bridge. Find a test, cheaper than the search, that proves a cell holds no
bridge, and skip the search there. Exact: the bridges are the same.

## Acceptance

- Test: every bridge cell of a river World at every Voxel size the
  `structures` bench covers, with and without the early-out, bit-identical.
- The `structures` bench at every Voxel size, and an A/B of a new World
  against the commit before, per the spec.

## Comments

2026-11-29: picked after 09 (Q33, Q34); bridge searches were 25% of the
coarse generate time in 04, 21% of it asked by level 1's tree Impostors.

2026-11-29: `sample` again after 09, 12 to 37 s of a new World's fill at
`41684029`, host load 16 to 21, in `/tmp/coarse-load/s05-sample`: of the
coarse generate jobs, generating the level-0 and level-1 children levels 1
and 2 are downsampled from is 42%, standing level 0's content 46%, bridge
searches 19% (86% of that sampling the ground under the cell, through
`KeptColumns`), canopy cover 8% and Settlement layout 7%.

No exact early-out found. A search keeps a try whose middle stands under
water or 2 m under both its ends, less the level tolerance; to prove a cell
has none it would need the cell's lowest and highest ground and whether
water stands anywhere in it, and the generator gives no bound on those
cheaper than sampling the ground, which is what the search costs. The
drainage could say a cell holds no water, but a dry valley still takes a
bridge.

2026-11-29: closed, with no exact early-out to build (Q36).
