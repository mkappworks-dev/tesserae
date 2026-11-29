# 05: Size the async pool for the coarse fill

Status: done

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

2026-11-29: five rounds of `keep512` (`de2d2088`), counts taking turns with
the first rotated each round, presented borderless at 2560x1440 on the 144 Hz
monitor, the spec's World at High, host load 3 to 6, in
`/tmp/coarse-load/s05b`. Seconds from start, range and median; frames at 10
to 40 s; "main" is the main thread's wall and CPU time as a share of the
frame.

| Threads | Level 5 shown    | Levels 2-4 shown | Level 0 settled |
| ------- | ---------------- | ---------------- | --------------- |
| 3       | 17.5 - 24.0 (23) | 44 - 56 (55.0)   | 6.5 - 8.4 (7.8) |
| 4       | 16.4 - 20.4 (20) | 37 - 48 (46.7)   | 6.3 - 7.2 (6.9) |
| 5       | 16.5 - 19.3 (19) | 40 - 44 (43.5)   | 5.9 - 7.4 (7.2) |
| 6       | 12.4 - 16.1 (16) | 31 - 37 (36.2)   | 5.1 - 6.9 (6.7) |

| Threads | Frame median / p99 | Main, wall / CPU | After the fill |
| ------- | ------------------ | ---------------- | -------------- |
| 3       | 7.3 / 13.9 ms      | 85% / 14%        | 8.4 / 9.5 ms   |
| 4       | 7.6 / 14.5 ms      | 82% / 13%        | 8.4 / 9.5 ms   |
| 5       | 7.7 / 15.7 ms      | 88% / 13%        | 8.3 / 9.6 ms   |
| 6       | 11.4 / 20.9 ms     | 88% / 10%        | 8.5 / 14.4 ms  |

- Level 1 is never shown: those of its Chunks under level 0 are not sent, so
  its fill ends with the others (03).
- Six threads end the fill 19 s sooner but add 4 ms to the median frame and
  7 ms to its p99, and the p99 stays 5 ms worse after the fill. The main
  thread's CPU share falls as the frame grows: the threads take the time from
  the render thread and the GPU's feed, not from the main thread.
- Five end it 12 s sooner (21%) for 0.4 ms at the median and 1.8 ms at the
  p99 during the fill, nothing after it. Four save 8 s at no measurable frame
  cost, with the widest spread.
- Level 0's settle is within noise at every count.
- Rounds 4 and 5 were rerun: a locked screen makes the borderless window
  1280x720 and the run stop at startup.

2026-11-29: the user picked 5 (Q19). The async compute pool takes half the
cores, at most 5, in every build; `TESSERAE_ASYNC_THREADS` still pins it in
`dev` and `profiling`.
