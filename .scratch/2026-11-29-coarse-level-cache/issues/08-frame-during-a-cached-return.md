# 08: The frame while a cached return fills

Status: done

Spec: [Coarse-level cache](../spec.md).

## What to do

With the cache (03), a return's coarse levels land in about 5 s instead of
30, and the frame over those seconds is dearer: median 8 to 14 ms against 6,
p99 26 to 39 against 11 to 14. The main thread's wall time in the Server's
tick is the difference while its CPU is alike, so it waits on something.
Sample the main thread over that window on a cached return, find what it
waits on, and fix that: fewer coarse Chunks landed a frame, or the waited-on
work off the main thread, whichever the profile shows (Q29, Q31).

## Acceptance

- What the main thread waits on, from a sampled profile, in Comments.
- The frame from 4 to 9 s of a cached return no more than about 1 ms over
  `lazy`'s at the median, and the fill no more than about 1 s later than
  03's 9.1 s, A/B per the spec; or the trade-off for the user if both
  cannot hold.

## Comments

2026-11-29: `sample` of a cached return from 4 to 9 s, then per-stage timers
in `stream_lod` (a probe, not committed), in `/tmp/coarse-load/s08-main`.
The main thread parks on the Server's systems; in them the generate
`dispatch` took 3.4 to 4.0 ms a tick against 0.3 to 0.7 without the cache,
and `dispatch_meshes` 1.4 against 0.6. A cached job lands within the tick,
so a tick dispatches about 95 jobs against 10, and each job cloned two
whole `Worldgen`s and each mesh job one, about 30 us a clone. The LOD
generators now hold them behind an `Arc`: the clones fell from 2.8 ms a
tick to 0.04, nothing else changed. What is left of `dispatch` is walking
the load order, about 1 ms at the peak.

Five rounds against `lazy`, a new World and a return a side, host load 6 to
12, in `/tmp/coarse-load/s08`: the cached return settles at 8.8 - 9.5 s
(9.4), and from 4 to 9 s its frame median is 7.0 - 8.9 ms (8.8) against
5.8 - 7.6 (6.5), p99 18 - 26 against 12 - 16; before, 8.2 - 13.6 and 26 -
39. The Server's tick is 2.7 - 3.6 ms against 1.4 - 2.0. A new World is
alike on both sides. Still 2.3 ms over at the median, against about 1.

The idle scale of `LodBudget` (8: up to 128 coarse jobs in flight and
landed a tick while level 0 is idle) swept with `TESSERAE_LOD_BUDGET`,
three rounds of a cached return each, in `/tmp/coarse-load/s08-scale`:

| Idle scale  | Coarse settled | Frame 4-9 s, median | p99         |
| ----------- | -------------- | ------------------- | ----------- |
| 8 (as now)  | 8.8 - 9.7      | 7.9 - 9.1 ms        | 17 - 29 ms  |
| 4           | 12.7 - 13.0    | 5.2 - 6.3 ms        | 14 - 15 ms  |
| 2           | 22.4 - 23.2    | 4.7 - 5.5 ms        | 13 - 14 ms  |

At 4 the frame is `lazy`'s, for 3.5 s more fill. The scale is the one the
Low preset's fill was tuned at (5.8 s at 8 against 10.2), so a change is
for the user (Q32).

2026-11-29: the user picked halving the landing scale alone (Q32):
`idle_landed_scale` 4, `idle_scale` still 8 for the in-flight caps. Five
rounds against `24dcc491` of a cached return, a new World at High and one
at Low, the six taking turns, host load 5 to 8 (one round 20), in
`/tmp/coarse-load/s08b`. Seconds from start and frame medians, the return's
from 4 to 9 s, a new World's from 10 to 30:

| Side                  | Coarse settled     | Frame median      | p99        |
| --------------------- | ------------------ | ----------------- | ---------- |
| return, landing 8     | 9.1 - 9.4 (9.4)    | 7.2 - 8.4 (7.6)   | 16 - 21 ms |
| return, landing 4     | 12.2 - 12.6 (12.3) | 5.9 - 6.8 (6.0)   | 14 - 15 ms |
| High new, landing 8   | 34.3 - 36.1 (34.5) | 8.4 - 8.7 (8.6)   | 16 - 29 ms |
| High new, landing 4   | 33.9 - 36.9 (35.1) | 7.1 - 8.8 (8.0)   | 14 - 18 ms |
| Low new, landing 8    | 10.3 - 12.0 (11.1) | 5.1 - 6.0 (5.4)   | 10 - 12 ms |
| Low new, landing 4    | 11.1 - 11.4 (11.3) | 5.1 - 5.6 (5.3)   | 10 - 11 ms |

- A cached return's frame is now an uncached one's (6.5 ms median, 12 to 16
  p99, above), and its far land is whole at 12.3 s against 32.5 uncached.
- New Worlds at High and Low are alike within the spread: their fill is
  bound by the workers, not by how many land a tick.
