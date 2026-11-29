# 10: How many laid-out Settlements to keep, measured again

Status: wontfix

Blocked by: 05, 09

Spec: [Coarse-level cache](../spec.md).

## What to do

Candidate D of 04 (Q34). Settlement layout is 18% of the coarse generate
time; the coarse placement generator keeps 512 laid out (Q15 of the
load-time spec), and 2048 cut the misses from about 2500 a fill to 1000 for
136 MB against 50. After 09 and 05 make the rest cheaper, measure 512
against 2048 again: the fill, the misses and the memory.

## Acceptance

- The numbers in Comments, five rounds per the spec, and the memory put to
  the user before the count changes.

## Comments

2026-11-29: dropped (Q36): after 09, Settlement layout is 7% of the coarse
generate time (05's profile), so keeping 2048 could save about 4% of it for
86 MB more.
