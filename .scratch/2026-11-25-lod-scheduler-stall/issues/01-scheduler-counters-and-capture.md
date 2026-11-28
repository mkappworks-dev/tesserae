# 01: LOD scheduler counters and a new capture

Status: done

Blocked by: none

Spec: [LOD scheduler stalls after a teleport](../spec.md).

## What to build

The flow capture shows what the LOD scheduler did each tick, and eight new
`main` runs answer both of the spec's open questions from data.

New columns, `dev` and `profiling` only, like the existing ones:

- Per tick: free slots in the limit when the scheduler starts, which levels
  were due, whether level 0 had any Job in flight, and Jobs given per level by
  the holes pass and by the priority pass.
- Per level: wall time per generate Job beside its CPU time.
- CPU summed over every worker stage (level 0, LOD generate and mesh, fluids),
  so a busy pool is told from an idle one.

Capture eight runs of the `teleport` fixture as the spec's Reproduction says,
into `/tmp/lod-stall/`, under `screen`. Write the findings in Comments: for each
open question, the cause the data shows, the runs and numbers that show it, and
whether the spec's likely answer held.

## Acceptance

- [x] The new columns are in `frames.flow.csv` and documented in the
      frame-profiling performance doc; the frame-profiling script and its
      tests read them.
- [x] Eight `main` runs captured; slow and fast runs named.
- [x] Both open questions answered in Comments from the data, or a named
      counter that is still missing.
- [x] Tickets 05 and 06 updated from the findings and moved out of
      `needs-info`, or set to `wontfix` with the reason.

## Comments

2026-11-26: the columns landed: `{stage}_wall_ms`, `given_holes`,
`given_ranked`, `due_ticks`, `starved_ticks`, `lod_ticks`, `lod_busy_ticks`,
`lod_free`. CPU over every stage was already there as each level's `*_cpu_ms`
plus `fluid_cpu_ms`. Not built or tested yet, by the user's choice: tests,
clippy and the capture run once every ticket is written.

2026-11-26: captured. Eight `teleport` runs of `a18cdf25` (the counters, none
of the fixes), release `profiling`, 2560x1440 offscreen, `FLY_S=62`, host load
8 to 36, in `/tmp/lod-stall/main01-1` to `-8`. Not through `profile-frames`,
which drops `FLY_S` and refuses to run beside another session's cargo. Levels
2 to 4 had nothing waiting or in flight this long after the jump:

| Run | L1 held at jump | Levels 2-4 done | Worker cores, jump to +20 s | L1 CPU / wall per job |
| --- | --------------- | --------------- | --------------------------- | --------------------- |
| 1   | 0               | never (60 s)    | 1.45                        | 9.3 / 19.2 ms         |
| 2   | 0               | 34.1 s          | 2.24                        | 7.5 / 8.3 ms          |
| 3   | 1847            | 26.7 s          | 2.82                        | 6.6 / 6.8 ms          |
| 4   | 4045            | 26.3 s          | 2.84                        | 6.6 / 6.9 ms          |
| 5   | 4320            | 26.0 s          | 2.87                        | 6.2 / 6.5 ms          |
| 6   | 5071            | 29.8 s          | 2.54                        | 7.0 / 7.7 ms          |
| 7   | 3523            | 52.1 s          | 1.61                        | 8.9 / 16.9 ms         |
| 8   | 4863            | 48.0 s          | 2.25                        | 7.6 / 10.9 ms         |

Open question 1, answered. Before the jump `given_ranked` is 0 at every level
in every run: the priority pass never ran, because the holes pass filled the
limit on every tick. Level 1 got only its own holes. In runs 1 and 2 it got
none: due 1366 and 1358 ticks, starved on every one. Those two runs also spent
the most ticks on the busy limit (67 to 68% against 54 to 62%). Ticket 03's
cap is the fix, and its tests reproduce the cause.

Open question 2, narrowed, not answered. Level 1 held at the jump no longer
predicts the slow mode (runs 7 and 8 held 3500 to 4900 and were slow). What
does predict it: in the slow runs a level-1 job's wall time is up to twice its
CPU time, and all stages together use about 1.5 of the three workers against
2.8 in fast runs. Host load does not explain it (run 7 started at load 8). A
job waiting inside itself, on a lock or on memory, fits; a sampled trace of
the workers in a slow run is what would show it.

2026-11-28: the frame-profiling script's tests now read the scheduler counts,
`wall_ms` and `coarse_settle_s`. Left: tickets 05 and 06, which wait on the
user's call.

2026-11-28: done. Ticket 05 moved to `ready-for-agent` with a trace as its
first step; ticket 06 set to `wontfix`.
