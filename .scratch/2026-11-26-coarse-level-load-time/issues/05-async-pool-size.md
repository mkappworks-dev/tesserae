# 05: Size the async pool for the coarse fill

Status: ready-for-agent

Spec: [Coarse-level load time](../spec.md).

## What to do

Bevy's default async pool has 3 threads on the M5 (10 cores), and every
streaming job runs on it (ADR-0007). Measure `TESSERAE_ASYNC_THREADS` at 3
(the default), 4, 5 and 6 in a presented window, `--quality high`, on the
spec's World:

- Time to each level shown and level 0's settle.
- Frame median and p99 during the fill and after it, and the main thread's
  share of a frame, so a cost to the frame is told apart from one to the
  GPU.

## Acceptance

- The numbers in Comments, at least 5 interleaved runs per count.
- The user picks the count; the default changes in the build only then,
  with the measured numbers in the commit.

## Comments
