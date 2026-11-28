# 02: A flag for the coarse levels being settled

Status: done

Blocked by: none

Spec: [LOD scheduler stalls after a teleport](../spec.md).

## What to build

A flag that is true only when no coarse LOD level has a Chunk waiting to
generate or to mesh, or a Job in flight, exported in the frame capture beside
`streaming_settled`. A level-1 Chunk held back while level 0 draws all eight of
its Children does not count as waiting: by ADR-0019 it may wait for as long as
level 0 draws there, and the flag would never be true.
`streaming_settled` keeps its level-0 meaning. `long.py` and the Harness can
then time the coarse fill without reading per-level counts.

## Acceptance

- [x] A Harness test: the flag is false while any coarse level has a Chunk
      waiting to generate or mesh, or a Job in flight, and true once every
      level is shown.
- [x] A Harness test: a level-1 Chunk held back under level 0 does not keep
      the flag false.
- [x] The flag is in the frame capture; `streaming_settled` is unchanged.

## Comments

2026-11-26: `streaming_coarse_settled` in `frames.csv`, after
`streaming_settled`; `profile-frames` reports `coarse_settle_s` per move beside
`settle_s`. Two Harness tests written, not yet run: tests, clippy and cargo-ci
run once every ticket is written, by the user's choice.

2026-11-28: done. Both Harness tests and a third (a held Chunk waiting to
regenerate keeps the flag false) pass on the branch rebased on `fd81dded`.
