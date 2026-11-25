# 02: A flag for the coarse levels being settled

Status: ready-for-agent

Blocked by: none

Spec: [LOD scheduler stalls after a teleport](../spec.md).

## What to build

A flag that is true only when no coarse LOD level has Chunks waiting or Jobs in
flight, exported in the frame capture beside `streaming_settled`.
`streaming_settled` keeps its level-0 meaning. `long.py` and the Harness can
then time the coarse fill without reading per-level counts.

## Acceptance

- [ ] A Harness test: the flag is false while any coarse level has Chunks
      waiting or Jobs in flight, and true once every level is filled.
- [ ] The flag is in the frame capture; `streaming_settled` is unchanged.

## Comments
