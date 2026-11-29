# 04: Profile the new-World fill again

Status: ready-for-agent

Blocked by: 03, 08

Spec: [Coarse-level cache](../spec.md).

## What to do

`sample` the async workers during a new World's fill on this branch, with
`/tmp/coarse-load/tools/sample-run.sh` and `sample-tree.py`, as tickets 06
and 08 of the load-time spec did: the spec's World at High, 5 threads.
Break the coarse generate time down by level and by pass, and list savings
that change nothing on screen, with what each bounds. Candidates from the
load-time spec:

- An exact early-out for bridge cells that cannot hold a gap (05).
- Level 1's remaining cost (06).

## Acceptance

- The breakdown and the candidates in Comments; the user picks before any is
  built, as Q25 onwards.
