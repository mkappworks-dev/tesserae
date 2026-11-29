# 08: The frame while a cached return fills

Status: ready-for-agent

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
