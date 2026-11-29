# 03: Keep the coarse levels with the World

Status: done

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

## Comments

2026-11-29: five rounds of `e979948f` (on `main` at `96f8ed92`) against
`lazy` (the same code without the cache), a new World and a return to a
template World on each side, the four taking turns with the first rotated
each round, offscreen, 5 threads, host load 5 to 7, in
`/tmp/coarse-load/s03`. The return with the cache read a cache warmed by
one earlier return to the same template. Seconds from start, range and
median.

| Side           | Levels 2-4 shown   | Level 0 settled | Coarse settled     |
| -------------- | ------------------ | --------------- | ------------------ |
| `lazy`, return | 30.9 - 32.8 (31.7) | 4.1 - 4.4 (4.2) | 32.0 - 33.4 (32.5) |
| cache, return  | 8.4 - 9.0 (8.8)    | 3.5 - 4.0 (3.6) | 8.8 - 9.3 (9.1)    |
| `lazy`, new    | 31.7 - 33.5 (32.4) | 3.9 - 4.3 (3.9) | 32.7 - 34.6 (33.4) |
| cache, new     | 31.9 - 33.5 (32.2) | 3.8 - 4.2 (4.0) | 32.7 - 34.5 (33.3) |

- A return's far land is whole 72% sooner, and level 0 settles 0.6 s
  sooner. A new World pays nothing measurable to write the cache.
- The cache on disk: 10.5 MB after a return, 12.7 MB after a new World's
  fill and its 80 s of standing still; five packs and a key.
- **The frame while a cached return fills is dearer** (Q29), from 4 to 9 s:
  median 8.2 - 13.6 ms against 5.6 - 6.6, p99 26 - 39 against 11 - 14. The
  main thread's wall time is the difference, all of it in the Server's
  tick (`server_wall_ms` 4.9 - 8.0 against 1.3 - 1.5), while its CPU is
  alike (about 1 ms): 14 to 20 uploads a frame against none. After the
  fill, and through a new World's fill, the frame is alike.
- Tests: `a_cached_coarse_chunk_reads_back_as_its_job_made_it` (Terra, every
  level, 1 m and 0.5 m, with Structures and trees),
  `the_coarse_cache_version_moves_with_what_coarse_jobs_make`,
  `a_chunk_over_a_change_neither_reads_nor_writes_the_cache`, and the
  pack's own in `coarse_cache`.
