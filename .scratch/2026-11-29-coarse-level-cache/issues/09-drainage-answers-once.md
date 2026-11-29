# 09: A column's drainage is worked out once

Status: done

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

## Comments

2026-11-29: built as 04 described, but kept to the coarse levels: the
placement generator's terrain, which every coarse source shares, asks
`Drainage::wet_kept`; level 0's asks `wet` as before. Asked through the
table on every thread, level 0 was 2 to 21% slower a Chunk in the
`worldgen_v3` bench (each case is a fresh process: the table's first
touches and misses, with almost no repeats); with a thread-local switch
round the coarse jobs, 1 to 2%; as a field on the terrain, 1.0 to 1.5% over
15 rounds, against an A/A of the old build within 0.7%. The user accepted
that (Q35). The `structures` bench, five alternating rounds at 1, 0.5 and
0.25 m with the table on every thread, was unchanged to 12% faster.

Five rounds of a new World at High against `340859fc`, sides taking turns,
host load 8 to 12, in `/tmp/coarse-load/s09`:

| Side   | Coarse settled     | Level 0 settled | CPU s     | Frame median |
| ------ | ------------------ | --------------- | --------- | ------------ |
| before | 36.2 - 39.9 (37.1) | 4.1 - 5.2 (4.5) | 293 - 312 | 8.1 - 9.2 ms |
| kept   | 29.0 - 31.6 (30.2) | 3.6 - 4.1 (3.8) | 271 - 284 | 8.2 - 9.0 ms |

- The far land is whole 19% sooner and level 0 settles 0.7 s sooner; the
  process's CPU is 8% less; the frame, 10 to 40 s, alike.
- Test: `a_kept_answer_is_the_answer_worked_out_afresh`, about 170 000
  asks in three passes and two orders, kept and afresh bit-identical, with
  another solve sharing the table.
