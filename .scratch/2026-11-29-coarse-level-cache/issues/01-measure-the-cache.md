# 01: Measure what a coarse-level cache would cost and save

Status: done

Spec: [Coarse-level cache](../spec.md).

## What to do

With a temporary probe on `b911b3b4`, never committed, on a new World with
the spec's seed at High under `/tmp/coarse-load/`:

- **Disk size**: every coarse Chunk a fill generates, encoded as the cache
  would hold it (palette, packed Voxels, seam openings), compressed and not;
  per level and in all, and how many are uniform.
- **Read speed**: decoding one against generating it, per level, as worker
  CPU, and what that makes of 5 threads' fill.
- **What a return would then wait on**: with generate jobs near free, do the
  in-flight caps, `landed_per_tick` or the mesh jobs bind the fill?
- **Invalidation**: everything a cached Chunk depends on, read from the
  code: generator and coarse code, the Mod set and its id tables, the
  World's pinned generation, and level-0 edits.

## Acceptance

- The numbers in Comments, from at least 3 fills.
- The key and invalidation rules, checked against the code, for 02.

## Comments

2026-11-29: a temporary probe on `6be1c5e3` (= `b911b3b4`, docs only)
wrote each coarse Chunk nothing changed reaches to its own file on a miss
and read it back on a hit, checking the packing came back the same. Three
rounds: a new World (cold, writing), then a return to the template World
with that cache (warm) and without (`lazy`), in a rotated order, offscreen,
5 threads, host load 6 to 17, in `/tmp/coarse-load/c01`.

| Per fill at High | Chunks | Uniform | Raw    | zlib 1  | zlib 6 |
| ---------------- | ------ | ------- | ------ | ------- | ------ |
| Level 1          | 6 737  | 4 280   | 38 MB  | 4.1 MB  | 2.4 MB |
| Levels 2 to 4    | 20 228 | 15 927  | 77 MB  | 5.9 MB  | 3.8 MB |
| Level 5          | 3 487  | 2 853   | 11 MB  | 0.7 MB  | 0.5 MB |
| In all           | 30 452 | 23 060  | 127 MB | 10.6 MB | 6.7 MB |

- **Disk**: about 11 MB a fill at zlib level 1, packed. A file a Chunk took
  122 MB on disk, 4 KB blocks for records of a few hundred bytes, so the
  cache must be a pack, not a folder of files.
- **Read**: 56 to 140 us a Chunk to open, read and inflate its file, against
  2.7 to 8.6 ms to generate it (level 1 8.6, level 2 3.2, levels 3 and 4
  2.7, level 5 8.4): 1 to 4% of the generate time. Writing costs about 25
  us to deflate and 140 us to write, about 1.5 s of worker time a fill
  against 170 s; the new-World fill moved within noise.

| Side, 3 rounds        | Levels 2-4 shown | Level 0 settled | Coarse settled |
| --------------------- | ---------------- | --------------- | -------------- |
| `lazy`, return        | 34.3 - 39.5      | 4.3 - 4.7       | 35.6 - 41.1    |
| warm cache, return    | 8.5 - 16.3       | 3.4 - 6.4       | 9.1 - 16.7     |
| cold cache, new World | 34.6 - 64.8      | 4.2 - 8.6       | 35.6 - 66.2    |

- **What a return then waits on: the mesh jobs.** Worker time to generate
  falls from about 170 s to 13 s, most of it about 1 000 level-1 jobs over
  the template's saved changes, derived as before. Meshing rises from about
  19 s to 40 s: level 1 meshes 9 450 times against 7 640, as neighbours land
  in a different order, and each mesh job takes longer while more run at
  once. 40 s on 5 threads is the 8 to 9 s the light-load round took; the
  in-flight caps did not bind.
- **The frame while it fills** is dearer: median 15.6 to 16.8 ms against 9.7
  to 10.0 in the two loaded rounds, as more lands each second (07, 08 of the
  load-time spec); the light-load round's fill was too short to measure.
  After the fill, alike.
- The cold round 2 ran at host load 16 and is an outlier on time; its
  sizes match the others to 0.1%.

**What a cached Chunk depends on**, read from `LodGenerators::new`,
`make_coarse` and `open_world`: the seed and Voxel size; the level-0
generator's `WorldgenParams`, Templates and Settlements, which a saved World
pins (ADR-0022) and a new one takes from its Mods; the Material and Shape
ids the Voxels hold, which the Mod set's registration order fixes; the
engine's own coarse code (`generate_coarse`, `stand_on_ground`, the
downsample, Impostors, canopy cover, `agree`); and, under `dev` and
`profiling`, `TESSERAE_FAR_PROBE`. Level-0 edits are not in it: a job with a
held, edited child or a saved change under it takes the derive path, which
never asks the cache, so an edit needs no invalidation. The save ignores
files it does not name (`save::inspect` reads `*.commit`, the writer
`*.commit`, `*.pack`, `*.pending`), so a folder inside the World is safe.
