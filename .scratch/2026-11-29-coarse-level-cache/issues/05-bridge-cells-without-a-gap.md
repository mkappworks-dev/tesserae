# 05: Skip the bridge search where no gap can be

Status: ready-for-agent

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
