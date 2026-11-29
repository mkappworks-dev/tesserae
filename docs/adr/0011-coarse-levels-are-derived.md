# Coarse LOD levels are derived, never stored and never edited

Status: accepted.

## Context

A Chunk is 32³ at every LOD level, so a level N+1 Chunk covers eight of level N.
The Server holds level 0 only within `evict` of the Eye (288 m at the defaults),
so the finer Chunks a distant coarse one would be made from do not exist. There
is also no save yet, so nothing durable says what an Edit changed.

## Decision

**A Chunk of level 1 or above is a pure function of the seed, the parameters and
the level-0 Chunks the Server holds that an Edit changed.** It is not save data
and no Edit is ever applied to it.
`Worldgen::new(seed, voxel_size * 2^j, params)` is the level-j source generator,
because worldgen is tuned in metres. A level-k Chunk is the downsample of eight
level-(k-1) Chunks generated for the purpose; level 1 takes the held level-0
Chunks instead of generating them.

**Fluid and fire at level 1.** A held Chunk something changed is read with its
fluid and fire (`downsample_changed` in `lod.rs`), a picture of that state and
never a simulation of it. Fluid weighs the volume it fills and competes with
solids by volume as generated water does. Water the generator could have made, a
packed source below its waterline, stays packed lake water; a coarse Voxel whose
fluid is mostly any other is air with that fluid beside it, standing at the
share of the coarse Voxel its contents fill and at least a sixteenth. A coarse
solid burns when half its Material's volume does, and is drawn with flames.

The `ChunkStore`, light, relight and `MeshState` stay level 0 only. Coarse
Chunks live in a Server-private `LodStore`, so
[ADR-0002](0002-client-server-from-day-one.md) holds as it did for `ChunkStore`:
the Server is the only writer and the Client receives meshes and nothing else.
Jobs follow [ADR-0007](0007-streaming-jobs-run-on-bevy-task-pools.md).

**Invalidation.** An Edit marks its level-1 cover stale, if it is held. So does
every other change through the one World change, a Mod Command or landed flow,
fire or reaction, including one that leaves the packed Voxel as it was. A held
level-0 Chunk that has been edited marks its cover stale when it leaves the
store, because the Edit is about to stop existing. An unedited Chunk leaves with
no mark: the generator reproduces it exactly, and a test pins that. A change
under a level-1 Chunk whose eight children level 0 draws marks it only once
level 0 stops drawing one of them, since until then the Client discards all of
it ([ADR-0019](0019-a-level-is-drawn-until-another-replaces-it.md)); its mesh is
unloaded meanwhile, so the Client keeps level 0 drawn there until the caught-up
mesh arrives. Levels 2 and above read the generator alone and are never
invalidated; an Edit is metres from the Eye and level 2 starts at 256 m.

## Consequences

- **An Edit is visible at levels 0 and 1 only**, and only while its level-0
  Chunk is held. Both are already true of level 0, which has no save. Fluid and
  fire are the same: from level 2 out, and at level 1 once their level-0 Chunk
  is evicted, the water is where the generator put it, so a breached lake is
  whole again, a waterfall and a placed pool are gone and nothing burns. The
  step is at level 2's inner edge, 256 m at the defaults, inside the 288 m that
  level 0 is held to.
- **Emitters vanish at distance.** A coarse Voxel is its dominant Material and
  carries no block light. Nothing generates an emitter today. Lava and fire at
  level 1 are drawn and emit nothing; there is no coarse emitter flood, and
  fluid beside a coarse Voxel is lit as the air it stands in.
- **Only the lake meets level 0's waterline.** The mesh job moves a coarse lake
  surface to the top of level 0's highest water Voxel, so a Chunk boundary
  cannot fall between the two. Fluid that moved is never moved: its level-0
  surface is wherever it flowed, and its coarse surface stays in the coarse
  Voxel holding it, which lies in the level-0 Chunk holding that water. Where
  four level-0 columns of one coarse column end on both sides of a level-0
  Chunk's floor, one coarse surface cannot sit on both.
- **Coarse light is two-valued.** A level above 0 stores no light. The mesh job
  lights a face open sky unless it looks into air more than one Voxel under
  `Worldgen::surface_height_m`, which it lights dark. The rule is `coarse_light`
  in `lod.rs`, a column rule from the generator and not a flood, which is why
  `light.rs` takes no new rule. What it gets wrong: a pit open to the sky is
  dark below its top Voxel where level 0 lights it, a sideways opening is dark
  from its first covered Voxel where level 0 grades over about 15 m, and the
  dark value does not depend on depth. A capture of the default seed's mouth at
  250 m found the difference a few dozen pixels, so the rule is small on
  purpose. See `.scratch/2026-10-14-lod-coarse-light/spec.md`.
- **The save format is unchanged.** It has been LOD-aware since step 1. A later
  save step stores level 0 only and rebuilds the rest, as this does.
- **Thin features vanish at the next level.** A one-Voxel pane is under half a
  coarse Voxel; this is what a mip does.

## Revisit when a save step makes level 0 durable

The coarse levels then read it instead of the generator and need no other
change, which lifts the first loss above. Placed lanterns being durable is also
when "a coarse Voxel holding an emitter keeps its Material if it passes the
half-volume test" becomes worth its one line.

## Persistent Worlds

The save step resolves the deferred loss above for persistent Worlds. Saved
level-0 changes are a source even while evicted. At every coarse level, Jobs
recursively derive only branches containing saved changes, while untouched
branches use their existing level-specific generator. Invalidation follows all
affected ancestors one level at a time: a level is marked only when the Chunk
below it was rebuilt different, and a rebuild reads the held coarse Chunk of a
finer level for a branch with saved changes rather than deriving it again.
Fluid/fire Overlays are carried through the same volume vote at those levels;
natural thin-feature loss remains. Coarse Chunks are still derived data and
never saved or edited. Ephemeral Worlds retain the original generator-only
policy above level 1.

## Columns from level 3

Amended 2026-11-01, from the streaming-performance spec's ticket 06. From level
3 up, a coarse Chunk no Edit or saved change reaches is not the downsample of
eight generated children: it is `Worldgen::chunk` at its own Voxel size, with no
caves and no smoothing, its surface and lake lowered by half a Voxel so each
Voxel is asked about its middle as the downsample's vote does. That is one
height and the ground Materials per column. It is still a pure function of the
seed and the parameters, so everything above about coarse levels being derived
holds.

- **Why.** It costs about a thirtieth of the downsample's worker CPU per coarse
  Chunk (3 to 4 us against 88 to 113), and in review captures at 256 m, 1 km and
  2.5 km on the default seed no cave was visible past level 2 and the picture
  was no worse.
- **What it loses.** A cave mouth or overhang beyond level 2, about 640 m in the
  terra, is not drawn. Levels 1 and 2 keep the downsample and its caves.
- **What does not change.** A job whose children hold an Edit or a saved change
  still takes the downsample at every level, so a change shows wherever it did.
  A level-3-up Chunk made this way keeps every seam wall, having no finer
  children to read openings from.

## Amended by ADR-0035

From step 22 a coarse column answers water or land and its top Material as level
0 does at its centre, replacing the half-Voxel lowering above, and coarse levels
stand trees and Structures as Impostors or Canopy cover. See
[ADR-0035](0035-a-coarse-level-draws-level-0s-answer.md).

## Amended by ADR-0040

A coarse Chunk that nothing changed reaches is read from a disposable cache
beside the World instead of generated again on a return, and is still never
saved or edited. See
[ADR-0040](0040-coarse-chunks-nothing-changed-are-cached-beside-the-world.md).
