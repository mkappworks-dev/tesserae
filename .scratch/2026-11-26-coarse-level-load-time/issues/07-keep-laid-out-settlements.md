# 07: Keep laid-out Settlements across coarse jobs

Status: done

Spec: [Coarse-level load time](../spec.md).

## What to do

Proposal A of 06, the user's pick. The coarse placement generator keeps its
laid-out Settlements (`Layouts::laid`), but only 32, and forgets them all
once full; the coarse levels at High reach far more, so each is laid out
again and again. Keep enough for the coarse levels' reach, bounded in
memory, so a Settlement is laid out about once per fill.

## Acceptance

- Coarse and level-0 Chunks bit-identical with and without the change: a
  test on a generator with Settlements.
- Layout misses per fill and the cache's memory, before and after, in
  Comments.
- Time to each level shown and level 0's settle, A/B against `main` per the
  spec, Q1.

## Comments

2026-11-28: sized with a temporary probe on the spec's World at High. One
fill asks for about 1450 lattice cells, about 700 of them a Settlement, and
a laid-out Settlement holds about 195 KB on average (the comment said 85 KB
at most): its road grid and grade, a metre cell each over its square.

| Kept, 2 rounds each | Levels 2-4 shown | Layout misses | Held at most |
| ------------------- | ---------------- | ------------- | ------------ |
| 32 (as before)      | 71 - 80          | about 4500    | 6 MB         |
| 512                 | 56 - 60          | about 2500    | 50 MB        |
| 2048                | 52 - 54          | about 1000    | 136 MB       |

The user picked 512 (Q15, A), for the coarse placement generator only;
level 0 keeps 32. Five rounds, `main` plus 03's tooling against the same
with 512 kept, sides taking turns, host load 7 to 13, in
`/tmp/coarse-load/s07`:

| Side     | Levels 2-4 shown   | Level 0 settled  | Frame median / p99, 10-40 s |
| -------- | ------------------ | ---------------- | --------------------------- |
| `main`   | 65.6 - 71.0 (67.0) | 8.2 - 9.6 (8.5)  | 5.8 - 6.7 / 13.7 - 14.9 ms  |
| 512 kept | 57.0 - 64.2 (58.3) | 6.9 - 8.6 (7.6)  | 6.4 - 7.4 / 14.8 - 16.7 ms  |

- The fill ends 13% sooner (medians in brackets); levels 3 to 5 generate
  about 25% faster, level 1 not at all: its time is its Impostors and
  Structures, not Settlement layout.
- The frame is 0.3 to 0.7 ms slower at the median in every round while the
  fill runs, as more of it lands each second.
- Test: `how_many_laid_out_settlements_are_kept_changes_no_voxel`, one
  kept against 4096 over Settlements, in both orders.
