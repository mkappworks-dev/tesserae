# 05: Level-1 Jobs run at the CPU's rate

Status: ready-for-agent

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
