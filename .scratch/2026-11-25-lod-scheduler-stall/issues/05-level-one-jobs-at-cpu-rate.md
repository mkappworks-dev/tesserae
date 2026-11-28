# 05: Level-1 Jobs run at the CPU's rate

Status: wontfix

Blocked by: 01

Spec: [LOD scheduler stalls after a teleport](../spec.md).

## What to build

In slow runs level-1 Jobs finish at about 50 a second with 128 in flight and
about 6 ms of CPU each: the three workers are busy a tenth of the time. Fast
runs finish 200 to 400 a second.

Ticket 01's capture narrowed it: in slow runs a level-1 Job's wall time is up
to twice its CPU time, and all stages together use about 1.5 of the three
workers against 2.8 in fast runs. Host load does not explain it. First step: a
sampled trace of the three workers during a slow run, under `screen`, into
`/tmp/lod-stall/`, to find what a level-1 Job waits on. Then a test that
reproduces it, and the fix.

## Acceptance

- [ ] The cause stated from ticket 01's data.
- [ ] A test that reproduces it, then the fix, or `wontfix` with the reason.

## Comments

2026-11-28: moved to `ready-for-agent` by the user, from ticket 01's findings.

2026-11-28: traced, on the branch with tickets 01 to 04 (`48076453`), host load
6 to 7 with another session's tests running. Two sets of eight `teleport`
runs, in `/tmp/lod-stall/fix05-*` and `fix05ps-*`:

| Set                         | L2 / L3 / L4 done after | Worker cores | L1 CPU / wall per job |
| --------------------------- | ----------------------- | ------------ | --------------------- |
| `sample` attached, +23-43 s | 34.9 / 32.6 / 31.4 s    | 1.34 - 2.21  | 6.3 - 7.3 / 12 - 16 ms |
| `ps -M` every 0.5 s         | 27.5 - 30.3 / 24.7 - 27.6 / 23.9 - 26.1 s | 2.80 - 2.92 | 6.2 - 7.7 / 6.4 - 7.9 ms |

- In the sampled runs the three Async Compute workers never park: every
  sample has Job work on the stack, yet they get about 1.35 cores. The Jobs
  are runnable but not on a core; no lock or channel wait shows. That is the
  slow mode's signature from ticket 01 (wall time twice CPU time, about 1.5
  cores), and here `sample` itself causes it.
- Without `sample`, none of the eight runs was slow: wall time is CPU time,
  2.9 cores. `main` was slow in 5 runs of 8 (ticket 01), at load 8 to 36.
- `Drainage::wet` is 32% of worker samples: the cost to cut if Jobs must get
  cheaper, not a wait.
- Not settled: whether 03 and 04 removed the slow mode or these runs missed
  it. Ticket 07's interleaved runs answer that.
- Levels 2 to 4 no longer finish together. Level 2 finishes last, 27.5 to
  30.3 s after the jump: above the 27 s target on all eight runs.

2026-11-28: `wontfix`, by the user's call: the slow mode is runnable workers
kept off a core, nothing in the LOD scheduler waits, and the branch did not
show it. Reopen if ticket 07 shows slow runs on the branch.
