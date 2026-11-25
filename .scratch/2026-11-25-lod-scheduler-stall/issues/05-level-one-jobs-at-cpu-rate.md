# 05: Level-1 Jobs run at the CPU's rate

Status: needs-info

Blocked by: 01

Spec: [LOD scheduler stalls after a teleport](../spec.md).

## What to build

In slow runs level-1 Jobs finish at about 50 a second with 128 in flight and
about 6 ms of CPU each: the three workers are busy a tenth of the time. Fast
runs finish 200 to 400 a second. What to build waits on ticket 01's answer to
open question 2.

## Acceptance

- [ ] The cause stated from ticket 01's data.
- [ ] A test that reproduces it, then the fix, or `wontfix` with the reason.

## Comments
