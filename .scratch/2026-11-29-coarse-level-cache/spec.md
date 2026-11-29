# Coarse-level cache and the fill's remaining cost

Status: done

Source: branch `tech/coarse-level-cache`, on `main` at `96f8ed92` (#80, the
load-time branch, whose code is `b911b3b4`'s). Follows
[Coarse-level load time](../2026-11-26-coarse-level-load-time/spec.md)
(Decisions Q1 to Q23), whose ticket 02 moves here as tickets 01 to 03.
[ADR-0040](../../docs/adr/0040-coarse-chunks-nothing-changed-are-cached-beside-the-world.md)
amends [ADR-0011](../../docs/adr/0011-coarse-levels-are-derived.md). Tickets:
[issues/](issues/).

## Problem Statement

At the High preset the land past level 0 of the spec's World (seed
16752804544220520129) is whole about 36.5 s after the World opens (08 of the
load-time spec, 5 async threads). That is now the median for a new World and
for a return alike:

- **A return redoes the whole fill.** ADR-0011: coarse levels are derived and
  never stored, so reopening a World generates about 27 000 coarse Chunks
  again, with the same 170 s or so of worker time it took the first time.
- **A new World still misses the target** of the load-time spec's Q2 (the
  ground of levels 1 to 4 within 5 s of level 0 settling). Level 1 is the
  largest share; its job spends most of its time asking level 0 where trees,
  bridges and Settlements are, not making its ground.

## Solution

The user's decision Q24: all three, in this order.

1. **Keep the coarse levels with the World** (tickets 01 to 03): a disposable
   cache beside the World, not in the save, keyed by what makes a coarse
   Chunk (load-time spec, Q7 and Q13). Measure first, then a new ADR that
   amends ADR-0011 for the user to approve, then build it.
2. **Exact savings in the new-World fill** (04 to 06): profile this code
   again and remove work that changes nothing on screen, each with a
   bit-identical test and its own A/B.
3. **Only if 2 runs out of exact savings** (07): the look-changing options of
   the load-time spec's Q20 to Q22, skipping the bridge search on the coarse
   levels and clearing whole Settlement outlines in canopy cover, shown to the
   user in before/after captures before either is built.

### What the cache holds (proposed, for 01 to measure and 02 to settle)

- Only a coarse Chunk that nothing changed reaches: no saved change under it
  and no held, edited level-0 child. That Chunk is a pure function of the
  seed, the Voxel size, the World's pinned generation, the Mod set and the
  engine's coarse code, so it is the same every time it is made.
- A Chunk over a change is derived as today and never read from or written
  to the cache. An edit therefore never invalidates an entry; it makes the
  Chunks above it stop asking the cache.
- What it stores is what a generate job hands back: the Chunk's palette and
  packed Voxels, and its seam openings. The overlay is always empty there.
- The whole cache is dropped when its key differs from what the World opens
  with: seed, Voxel size, generator version, the World's `Generation`, the Mod
  set with each Mod's build hash, the Material and Shape id tables, and an
  identity for the engine's coarse code, which 01 and 02 settle.
- A missing, partial or corrupt cache is a miss, never an error: the job
  generates the Chunk instead.

## Decisions

- **Q24. All three, in this order** (the user, 2026-11-29): the cache, then
  exact savings in the new-World fill, then the look-changing options only
  if the exact savings run out.
- **Q1 of the load-time spec holds** for every A/B here: `profiling` release
  build, `TESSERAE_QUALITY=high`, interleaved CPU-time A/B, at least 5
  rounds, under host load as it is; one wall-clock run is never evidence.
  The base is `main` at `96f8ed92`, the code of `b911b3b4`
  (`/tmp/coarse-load/bin/lazy`), unless a ticket says
  otherwise.
- **Q25. The cache lives in a `coarse-cache` folder inside the World's
  folder**, deleted and copied with it; the save does not read it.
- **Q26. The engine's coarse code is `COARSE_CACHE_VERSION`**, held in one
  assertion with a golden digest of coarse Chunks of every level, so a
  change to what the coarse code makes fails a test until it moves.
- **Q27. At most about 256 MB a World**: past it the cache starts again,
  with no eviction of single Chunks.
- **Q28. Chunks only, not meshes**, though meshing now binds a return (01);
  meshes are measured again after 03's A/B.
- **Q29. The dearer frame during a shorter fill is accepted for now** and
  measured again in 03; if it holds, the fix is landing fewer coarse Chunks a
  frame on a return.
- **Q30. ADR-0040 accepted** with Q25 to Q29.
- **Q31. The frame during a cached return is fixed next** (08), before 04:
  profiled first, then fewer Chunks landed a frame or the work moved, as the
  profile shows.
- **Q32. The idle landing scale halves to 4, the in-flight scale stays 8**
  (08): the frame of a cached return at `lazy`'s for about 3.5 s more fill,
  checked on new Worlds at High and Low; if those pay, the order walk
  instead.
- **Q33 and Q34. Of 04's candidates, A and B, exact, in that order** (09,
  05); C, building level 1 from columns, moves to 07 as a look change; D,
  keeping more Settlements, is measured again after A and B and its memory
  put to the user (10).
- **Q35. Level 0's 1 to 1.5% in the `worldgen_v3` bench is accepted** for
  09's coarse fill 19% sooner, level 0 settling sooner in the game too.
- **Q36. The branch stops at the exact savings:** 05 finds no exact
  early-out, 07's look changes and 10 are dropped, and the PR goes up with
  the cache (03), the frame during a cached return (08) and the kept
  drainage answers (09).

## Out of scope

- Level 0's fill, and saving level 0's unedited Chunks.
- The budget caps (`LodBudget`) and the async pool's size (load-time Q19),
  unless 01 shows that a return with the cache is bound by them; then that
  is a question for the user.
- Coarse meshes: the cache holds Chunks, and mesh jobs still run, unless 01
  shows they bind a return.

## Testing

- A cached coarse Chunk reads back bit-identical to a generated one, at
  every level and at more than one Voxel size, over a World with
  Settlements, bridges and trees.
- A key that differs in any one part drops the cache; a corrupt or
  truncated cache is a miss.
- A Chunk with an edited or saved child under it never reads the cache.
- Each exact saving: bit-identical with and without it, at every Voxel size
  the `structures` bench covers.
- Captures, CSVs and caches in `/tmp/coarse-load/`, never committed; the
  user's saved Worlds are never written.
