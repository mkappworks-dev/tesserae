# Coarse Chunks nothing changed are cached beside the World

Status: accepted.

Amends [ADR-0011](0011-coarse-levels-are-derived.md).

## Context

ADR-0011 makes every coarse Chunk derived data, never stored, so reopening a
World generates all of them again. At the High preset that is about 30 000
coarse Chunks and 170 s of worker time, and the land past level 0 is whole 36 to
41 s after a return, as long as after creating the World. Each Chunk is 2.7 to
8.6 ms to generate, almost all of it asking level 0 where its trees, bridges,
Structures and Settlements are, and 56 to 140 us to read back from disk. See
`.scratch/2026-11-29-coarse-level-cache/`.

## Decision

**A coarse Chunk that nothing changed reaches is read from a cache beside the
World, and written there when it is generated.** "Nothing changed" is the
condition a job already tests: no held, edited level-0 child and no saved change
under it. Such a Chunk is a pure function of the World's generation and the
engine, so the cache holds exactly what generating it again would make, with the
same packing; a test pins that at every level. A job over a change is derived as
before and neither reads nor writes the cache, so an Edit, saved or not, never
invalidates an entry: it stops the Chunks above it asking.

**It is a cache, not save data.** It lives in a `coarse-cache` folder inside the
World's folder, which the save does not read, and it can be deleted at any time;
a missing, torn or corrupt record, or a whole missing cache, is a miss and the
Chunk is generated. An ephemeral World has none. It is one append-only pack per
level and a key file; a record is the Chunk's palette, packed Voxels and seam
openings, deflated in a zlib stream whose checksum tells a torn write from a
record. The overlay is not stored: it is empty wherever nothing changed.

**The key is everything a Chunk depends on.** The seed, the Voxel size, the
level-0 generator's parameters, Templates and Settlements, the Mod set with each
Mod's build hash, the Material and Shape ids by name, and
`COARSE_CACHE_VERSION`, a constant for the engine's coarse code. A World that
opens with a different key deletes the cache and starts a new one. A golden
digest of coarse Chunks of every level, over a World with Settlements, bridges
and trees, sits beside the constant in one assertion, so a change to what the
coarse code makes fails a test until the constant moves with it. A development
probe that changes the coarse generators (`TESSERAE_FAR_PROBE`) uses no cache.

**Reads and writes happen on the workers**, inside the generate job (ADR-0007);
nothing on the main thread waits on the disk.

## Consequences

- **A return reads instead of generating**: at High the land past level 0 is
  whole after about 12 s against 33 s, and a new World pays nothing measurable
  to write. Coarse meshes are not cached, and meshing is most of what a return
  still costs the workers.
- **A cached return would land faster than the frame affords**: at the idle
  caps' 8 times, its frame median was 1 to 2 ms over an uncached return's while
  it filled. Coarse Chunks therefore land at 4 times while level 0 is idle, and
  still fly at 8; a new World, whose fill the workers bind, is alike either way.
- **About 11 MB on disk per High fill around one place**, more as the Player
  explores; past about 256 MB the cache starts again, with no eviction of single
  Chunks. A key that changes, a new engine release whose coarse output differs,
  costs one full fill on the next opening.
- **Coarse Chunks are still never saved and never edited**; everything in
  ADR-0011 about what an Edit reaches holds. A World copied with its folder
  takes its cache with it, which stays valid, since nothing in the key names the
  folder.
- **A forgotten version bump would show stale far land**, wrong until the cache
  is deleted. The golden digest is what keeps that from shipping; it does not
  cover the Mods' own code, which their build hashes in the key do.
