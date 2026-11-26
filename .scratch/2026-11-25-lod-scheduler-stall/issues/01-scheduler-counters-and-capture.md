# 01: LOD scheduler counters and a new capture

Status: ready-for-agent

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

- [ ] The new columns are in `frames.flow.csv` and documented in the
      frame-profiling performance doc; the frame-profiling script and its
      tests read them.
- [ ] Eight `main` runs captured; slow and fast runs named.
- [ ] Both open questions answered in Comments from the data, or a named
      counter that is still missing.
- [ ] Tickets 05 and 06 updated from the findings and moved out of
      `needs-info`, or set to `wontfix` with the reason.

## Comments

2026-11-26: the columns landed: `{stage}_wall_ms`, `given_holes`,
`given_ranked`, `due_ticks`, `starved_ticks`, `lod_ticks`, `lod_busy_ticks`,
`lod_free`. CPU over every stage was already there as each level's `*_cpu_ms`
plus `fluid_cpu_ms`. Not built or tested yet, by the user's choice: tests,
clippy and the capture run once every ticket is written.
