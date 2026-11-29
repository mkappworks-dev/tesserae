# 01: Measure what a coarse-level cache would cost and save

Status: ready-for-agent

Spec: [Coarse-level cache](../spec.md).

## What to do

With a temporary probe on `b911b3b4`, never committed, on a new World with
the spec's seed at High under `/tmp/coarse-load/`:

- **Disk size**: every coarse Chunk a fill generates, encoded as the cache
  would hold it (palette, packed Voxels, seam openings), compressed and not;
  per level and in all, and how many are uniform.
- **Read speed**: decoding one against generating it, per level, as worker
  CPU, and what that makes of 5 threads' fill.
- **What a return would then wait on**: with generate jobs near free, do the
  in-flight caps, `landed_per_tick` or the mesh jobs bind the fill?
- **Invalidation**: everything a cached Chunk depends on, read from the
  code: generator and coarse code, the Mod set and its id tables, the
  World's pinned generation, and level-0 edits.

## Acceptance

- The numbers in Comments, from at least 3 fills.
- The key and invalidation rules, checked against the code, for 02.

## Comments
