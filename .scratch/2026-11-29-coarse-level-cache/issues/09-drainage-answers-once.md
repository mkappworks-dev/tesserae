# 09: A column's drainage is worked out once

Status: ready-for-agent

Blocked by: 04

Spec: [Coarse-level cache](../spec.md).

## What to do

Candidate A of 04 (Q33, Q34). `Drainage::wet` is 46% of the coarse generate
time. A probe on a new World's fill at High (in `/tmp/coarse-load/s09-wet`)
found it asked 155 million times in 45 s, about 0.7 us each:

- Only 24% of asks see no stream in their stencil, about 20% of its time,
  so a flag for a dry column (A as 04 put it) bounds about 9%.
- About 80% of asks repeat an earlier one exactly: the same column, ground
  and solve. A per-thread table indexed by a hash of the ask, keeping the
  last answer in each slot, answers 42% of asks at 4 096 slots, 60% at 65
  536 (about 2.3 MB a thread) and 66% at a million.

Build the per-thread table at 65 536 slots: an ask whose column, ground and
solve match its slot's takes the answer kept there. Exact: `wet` is a pure
function of those. Level 0's generation and the map gain too.

## Acceptance

- Test: every ask over a grid of a river World's columns, in two orders,
  with the table and without it, bit-identical.
- The `structures` and `worldgen_v3` benches at every Voxel size they
  cover, and an A/B of a new World against `340859fc` per the spec.
