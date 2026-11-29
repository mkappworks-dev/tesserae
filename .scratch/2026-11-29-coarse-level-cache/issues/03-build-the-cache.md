# 03: Keep the coarse levels with the World

Status: ready-for-agent

Blocked by: 02

Spec: [Coarse-level cache](../spec.md).

## What to do

Build the cache 02's ADR describes. A generate job that nothing changed
reaches reads its Chunk from the cache, and on a miss generates it and
writes it there; the rest is as before. Reads and writes stay off the main
thread (ADR-0007). An ephemeral World has no cache.

## Acceptance

- Test: coarse Chunks read back bit-identical to generated ones, at every
  level, at 1 m and below, over a World with Settlements, bridges and trees.
- Test: a key that differs in any one part drops the cache; a corrupt or
  truncated cache is a miss, not an error.
- Test: a Chunk with an edited or saved child under it neither reads nor
  writes the cache.
- A/B of a return against `b911b3b4`, 5 rounds per the spec: time to each
  level shown, level 0's settle, the frame during the fill. A new World on
  both sides too, so the cost of writing is seen.
- The cache's size on disk for the spec's World at High, in Comments.
