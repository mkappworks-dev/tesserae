# 03: Measure what binds the coarse fill

Status: ready-for-agent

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
