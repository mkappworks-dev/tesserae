# 07: Interleaved verification against `main`

Status: ready-for-agent

Blocked by: 02, 03, 04, 05, 06

05 and 06 may end as `wontfix`; that unblocks this ticket as `done` would.

Spec: [LOD scheduler stalls after a teleport](../spec.md).

## What to build

Eight runs of the branch interleaved with eight of `main`, with `long.py`, as
the spec's Reproduction says, into `/tmp/lod-stall/`, under `screen`. Results
in Comments: per run, levels 2 to 4 shown after the jump, host load, and the
coarse settled flag's time.

## Acceptance

- [ ] Levels 2 to 4 shown within 27 s of the jump on 8 runs of 8.
- [ ] Level 0's settle time not worse than `main` beyond noise.
- [ ] The spec's Acceptance ticked from these results.

## Comments
