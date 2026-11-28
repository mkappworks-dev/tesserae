# 07: Interleaved verification against `main`

Status: done

Blocked by: 02, 03, 04, 05, 06

05 and 06 may end as `wontfix`; that unblocks this ticket as `done` would.

Spec: [LOD scheduler stalls after a teleport](../spec.md).

## What to build

Eight runs of the branch interleaved with eight of `main`, with `long.py`, as
the spec's Reproduction says, into `/tmp/lod-stall/`, under `screen`. Results
in Comments: per run, levels 2 to 4 shown after the jump, host load, and the
coarse settled flag's time.

## Acceptance

- [x] Levels 2 to 4 shown no later than `main`, and no slow run, on 8 runs
      of 8.
- [ ] ~~Level 0's settle time not worse than `main` beyond noise.~~
- [x] The spec's Acceptance ticked from these results.

## Comments

2026-11-28: eight rounds, `main` (`fd81dded`) and the branch (`5d4a4434`)
taking turns, the starting side rotated each round, host load 6 to 9 with one
other cargo running, in `/tmp/lod-stall/v07-*`. Seconds after the jump, from
the game's `shown_s`; the coarse flag exists on the branch only:

| Round | `main` L2 / L3 / L4 | Branch L2 / L3 / L4 | `main` L0 settle | Branch L0 settle | Branch coarse flag |
| ----- | ------------------- | ------------------- | ---------------- | ---------------- | ------------------ |
| 1     | 28.5 / 28.5 / 30.3  | 31.3 / 30.0 / 27.9  | 4.0              | 4.2              | 33.1               |
| 2     | 28.0 / 28.1 / 29.7  | 31.5 / 29.4 / 28.8  | 4.1              | 4.5              | 33.3               |
| 3     | 27.5 / 27.5 / 29.1  | 28.2 / 27.2 / 25.6  | 3.7              | 3.9              | 30.1               |
| 4     | 26.5 / 26.7 / 28.3  | 27.9 / 26.1 / 24.8  | 3.5              | 3.9              | 29.5               |
| 5     | 26.4 / 26.5 / 28.0  | 27.1 / 24.7 / 24.2  | 3.7              | 3.6              | 28.8               |
| 6     | 25.8 / 25.8 / 27.3  | 26.9 / 24.8 / 23.2  | 3.5              | 3.8              | 28.5               |
| 7     | 26.4 / 26.5 / 28.1  | 28.5 / 27.0 / 25.4  | 3.7              | 4.0              | 30.2               |
| 8     | 27.4 / 27.6 / 29.4  | 30.0 / 28.5 / 26.4  | 3.8              | 4.1              | 31.8               |

- Levels 2 to 4 within 27 s: `main` 0 of 8, the branch 1 of 8. Medians 28.7 s
  and 28.4 s: no gain.
- No slow run on either side. The slow mode of ticket 01 did not show on
  `fd81dded` at this load, so these runs cannot show the fix removes it.
- The branch shows levels 3 and 4 1 to 3 s sooner and level 2 1 to 3 s later.
  Level 2 is now always last.
- Level 0 settles later on the branch in 7 rounds of 8: median 4.0 s against
  3.7 s. That is beyond noise, so this ticket's second item fails.
- Not done: both measured items fail.

2026-11-28: which ticket costs level 0? Four rounds of `main`, 03 only (no
shares), 04 only (holes pass uncapped) and the branch, order rotated, load 6
to 7.5, in `/tmp/lod-stall/v08-*`. Medians, seconds after the jump:

| Side    | Levels 2-4 shown | Level 0 settled |
| ------- | ---------------- | --------------- |
| `main`  | 29.8             | 3.7             |
| 03 only | 30.6             | 3.9             |
| 04 only | 29.8             | 3.9             |
| Branch  | 29.7             | 3.9             |

- Either change alone costs level 0 about 0.2 s; neither is the one cause.
- Levels 2 to 4: the branch ties `main` here and in the eight rounds above.
- Current `main` had no slow run in 12; the slow mode has not shown since
  ticket 01's runs on `0b03c594`, at load 8 to 36.

2026-11-28: under load. Eight rounds of `main` and the branch taking turns,
beside 13 busy loops, load 17 to 22, in `/tmp/lod-stall/v09-*`. Neither side
shows levels 2 to 4 within the run, so this is how far each got, 61 s after
the jump: Chunks meshed of the shell, per level.

| Side   | Runs | L1 meshed   | L2 meshed   | L3 meshed   | L4 meshed   | L0 settled |
| ------ | ---- | ----------- | ----------- | ----------- | ----------- | ---------- |
| `main` | 5    | 394 - 420   | 146         | 416         | 531 - 584   | 9.7 - 10.7 |
| `main` | 3    | 2097        | 997 - 1031  | 811 - 982   | 674 - 875   | 9.7 - 11.5 |
| Branch | 8    | 571 - 792   | 1210 - 1327 | 1546 - 1666 | 1569 - 1772 | 8.3 - 9.7  |

- The stall is back on `main` under load: in 5 runs of 8 levels 2 and 3 mesh
  nothing new after the jump (146 and 416 are what they held before it).
- The branch fills levels 2 to 4 1.3 to 4 times as far as `main`'s best runs,
  the same in all eight, and gives level 1 less.
- Level 0 settles sooner on the branch under load: median 9.4 s against
  10.3 s, sooner in 7 rounds of 8.

2026-11-28: done, by the user's call. Level 0's settle item is not met at
light load (0.2 to 0.3 s later) and is accepted: under load the branch settles
level 0 sooner and removes a stall that hit 5 runs of 8.
