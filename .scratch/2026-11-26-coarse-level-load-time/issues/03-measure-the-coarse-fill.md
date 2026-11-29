# 03: Measure what binds the coarse fill

Status: done

Spec: [Coarse-level load time](../spec.md).

## What to do

On `main` (with #79), a `profiling` release build at
`TESSERAE_QUALITY=high`, on a new World with seed 16752804544220520129 under
`/tmp/coarse-load/`, opened new and then reopened from its save:

- Time to each level shown (the capture's per-level shown time, and the
  first frame with no fill hole in the view) and `coarse_settle_s`.
- Per level: Chunks generated, how many uniform (air, rock), how many with
  anything drawn, and the worker CPU they took.
- Whether the in-flight caps or the CPU bind: `lod_free`, `starved_ticks`,
  `generate_wall_ms` against `generate_cpu_ms`, and runs with
  `TESSERAE_LOD_BUDGET` raised.

## Acceptance

- The numbers above in Comments, from at least 5 runs each, with spread.
- A call on 01 and 04: which is expected to win, and by roughly how much.

## Comments
2026-11-28: measured on `main` (`dcf63f45`) plus this ticket's tooling, a
`profiling` release build, a new World with the seed above at High, the
stationary fixture offscreen, sides taking turns with the first rotated each
round, host load 4 to 8, in `/tmp/coarse-load/s1` and `s2`. Seconds from
start; "shown" is every Chunk of the level's mesh shell sent, which level 1
never reaches (those under level 0 are not sent), so its fill ends with the
others.

| Side, 5 runs each          | Levels 2-4 shown | Level 0 settled | Frame median / p99, 10-40 s |
| -------------------------- | ---------------- | --------------- | --------------------------- |
| `main`, 3 async threads    | 60 - 77          | 8.6 - 10.7      | 5.7 - 6.8 / 13.4 - 15.0 ms  |
| `main`, return to the save | 58 - 74          | 7.2 - 9.2       |                             |
| `TESSERAE_ASYNC_THREADS=6` | 40 - 45          | 5.8 - 8.1       | 10.7 - 11.9 / 20.2 - 26.2   |
| `TESSERAE_LOD_BUDGET` x4   | 64 - 72          | 19.5 - 21.8     |                             |

- The workers bind, not the caps: 170 to 200 s of coarse generate time on
  the workers per load, on 3 threads. Four times the caps saves 0 to 8% and
  doubles level 0's settle; six threads save 30 s and double the frame.
- Level 1 is 42% of it, about 17 ms per Chunk that is not uniform; levels 3
  and 4, made from columns, about 3.6 ms.
- Uniform Chunks are 56% of level 1's jobs and 18 to 20% of its time, 7 to
  10% at level 2, none above: about 9% in all. That bounds 04, and 01 still
  waits for the other 90%.
- A return takes as long as a new World: nothing coarse is kept.
- The `main` side slowed from round to round (60 to 77 s), likely heat; the
  rotation shares it.

Tooling: the capture's fill timeout waits for a later
`TESSERAE_SCREENSHOT_FLY_AFTER_S`, so a run outlasts the 30 s coarse fill,
and `capture_lod_cost` reports the generate time of uniform Chunks.
