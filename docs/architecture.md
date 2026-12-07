# Architecture

Three crates. The boundary that matters: `tesserae-core` has no Bevy and no
wgpu, so every expensive algorithm is testable and benchmarkable headlessly.

```mermaid
flowchart TB
    subgraph SANDBOX["WASM sandbox — untrusted"]
        GAME["Game<br/><i>mod with root manifest</i>"]
        MOD["Content mods<br/><i>blocks, entities, recipes</i>"]
    end

    subgraph MODS["tesserae-mods — ours · no Bevy"]
        WIT["WIT contract<br/><i>versioned</i>"]
        HOST["wasmtime host"]
        VALIDATE["Registry + Command validation"]
    end

    subgraph APP["tesserae — ours · the Bevy app"]
        subgraph SRV["Server — sole world authority"]
            TICK["Tick loop"]
            MODJOBS["Owned asynchronous Mod Jobs"]
            QUEUE["Fair pending Command queues"]
            STATE["World state"]
            STREAM["Chunk streaming<br/>+ LOD rings<br/><i>coarse levels derived,<br/>cached, never saved</i>"]
            JOBS["Jobs on the async<br/>compute pool"]
        end
        subgraph CLI["Client — never mutates state"]
            INTENT["Camera · input · UI"]
            UPLOAD["Mesh upload → Mesh3d"]
            MATEXT["MaterialExtension<br/><i>chunk · water · foliage</i>"]
            LOOK["Look<br/><i>the Game's, or a Look pack's<br/>data, no shader code</i>"]
        end
    end

    subgraph CORE["tesserae-core — ours · no Bevy · no wgpu"]
        STORE["Chunk storage + palette"]
        GEN["World generation"]
        MESHER["Greedy mesher<br/><i>2-pass, shaped voxels</i>"]
        LIGHT["Light flood-fill<br/><i>incremental</i>"]
        FLUID["Fluid simulation"]
        COLL["AABB vs voxel collision"]
    end

    subgraph BEVY["Bevy 0.20 — third party"]
        ECS["bevy_ecs · app · asset<br/>winit · audio · input"]
        PBR["bevy_pbr<br/><i>shadows · SSAO · TAA<br/>bloom · volumetrics · tonemapping</i>"]
    end

    GPU["wgpu 30 → Metal · Vulkan · DX12"]

    GAME --> WIT
    MOD --> WIT
    WIT --> HOST --> VALIDATE
    HOST --> MODJOBS --> QUEUE --> TICK
    VALIDATE --> QUEUE

    INTENT -- intent only --> TICK
    TICK --> STATE --> STREAM
    STREAM -- "Arc snapshots in,<br/>owned results out" --> JOBS
    JOBS --> GEN
    JOBS --> LIGHT
    JOBS --> FLUID
    TICK --> COLL
    STATE --> STORE
    JOBS --> MESHER
    STREAM -- "landed on the tick" --> UPLOAD

    LOOK -. grade · effect strengths .-> PBR
    UPLOAD --> PBR
    MATEXT --> PBR
    APP --> ECS
    PBR --> GPU
    ECS --> GPU

    classDef ours fill:#1f6feb22,stroke:#1f6feb,stroke-width:2px
    classDef third fill:#8b949e22,stroke:#8b949e,stroke-width:1px,stroke-dasharray:4 3
    classDef untrusted fill:#d2992222,stroke:#d29922,stroke-width:2px
    class MODS,APP,CORE,SRV,CLI ours
    class BEVY,GPU third
    class SANDBOX untrusted
```

## Where everything sits

Orange is untrusted and sandboxed. Blue is ours. Dashed grey is third party.

| Question                      | Answer                                                                                                                                                                                            |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Where is the engine?**      | All three crates. `tesserae-core` + `tesserae-mods` + `tesserae` _is_ the engine.                                                                                                                 |
| **Where is the game?**        | Outside the repo. A Game is a WASM Mod with a root manifest — orange box, top. One loader for Games and Mods both.                                                                                |
| **Where is Bevy?**            | Dashed grey, bottom. Only `tesserae` touches it: ECS, app, assets, windowing, input, audio, and `bevy_pbr` for all lighting.                                                                      |
| **Where is our custom code?** | Blue. `tesserae-core` holds every expensive algorithm with no edge to Bevy or wgpu — that is what makes it benchmarkable. `tesserae` is thin glue.                                                |
| **Where is the renderer?**    | There isn't one. `bevy_pbr` rasterizes; we supply meshes and `MaterialExtension` WGSL. The decision that saves 12–24 months.                                                                      |
| **How do Mods work?**         | WASM → WIT contract → asynchronous Wasmtime call → validation → Server-owned **batched** queue → Server tick. Never a direct call into core.                                                      |
| **How do Look packs work?**   | As data. A Game declares its Look (grade, exposure, effect strengths); a Player's pack replaces it on their Client. No shader code ([ADR-0041](adr/0041-look-packs-are-data-not-shader-code.md)). |

## Mechanics are the engine's, content is the Game's

The engine owns how things behave; a Mod's Declaration says which Materials
behave that way, and with what numbers. The engine has no water, lava, wood or
mud; those are the Terra Game's. Its only built-in Material is air. The Game
names the rock, soil and surface of its ground and the fluid filling its lakes
([ADR-0016](adr/0016-only-air-is-built-in.md)).

| Behaviour              | The engine decides                                                      | Data that switches it on, and who declares it                 |
| ---------------------- | ----------------------------------------------------------------------- | ------------------------------------------------------------- |
| A fluid flows          | Spreading, falling, receding and waterlogging, in metres and seconds    | A fluid row, from a Mod: Terra's water, lava and mud          |
| A fluid puts out fire  | How touching fuel wets it, puts its fire out and keeps it from igniting | `extinguishes` on the fluid row, from a Mod: Terra's water    |
| Lakes stand in valleys | Filling open air below a level with packed sources, in metres           | The Game's World parameters: a level and a declared fluid     |
| Two fluids react       | How a Contact is found and applied whole or not at all                  | A reaction row, from a Mod: Terra's lava and water make stone |
| Heat sets fuel alight  | Exposure through open space, ignition delay, burning and its residue    | A fluid's or a fuel's heat and a combustion row, from a Mod   |

A World with no Game is empty air: it has no ground, lakes, fluid or fuel. See
[ADR-0013](adr/0013-fluid-and-fire-live-beside-the-voxel.md) and
[ADR-0012](adr/0012-mods-declare-once-and-command-in-batches.md).

The Client sends aim reports beside edit intents. The Server answers with metre
outline bounds and an acceptable ghost cell through the edit resolver. The
Client meshes held Shapes from catalogue geometry and draws the outline, ghost
and the first-person viewmodel (the arm and held Item at the lower right of the
view; the avatar's arm and hand in third person). The Catalogue, hotbar and drag
follower share a cached model atlas from the same geometry. Games supply one
optional, bounded texture per Material through the Declaration's appearance
rows. One GPU texture atlas is shared by World surfaces and item models; the
Client draws it without naming Materials. Greedy terrain faces repeat per Voxel,
and colour, depth and shadow passes use the same texture alpha. Older contract
lines retain colour fallback. Fire uses engine flame artwork. The placement
ghost uses the held model at 75 percent opacity. The Client tracks a bounded
history of aim requests and accepts monotonic Server replies; it retains a
compatible answer for at most 200 ms while waiting for the next. Item changes,
large turns or Eye displacement hide it immediately. Sampling a Voxel is a
separate read-only Server intent, not an Edit; the Client applies a reply only
if its hand selection has not changed. UI atlas images use premultiplied
blending to preserve transparency. No preview reads World storage.

The Server also supplies removal target identity and bounds. The Client draws a
progress bar above it and sends a guarded removal after the Material's hold
time. This is a gesture guard, not a network anti-cheat timer. The unreleased
0.3 Material Declaration carries optional `remove-time-s`, validated from 0.05
to 60 seconds and defaulting to 350 ms, published in the content catalogue. Core
tables and simulation retain no input timing. The Server compares target
identity again before applying the removal. While the Client's progress runs,
its aim report carries a flag that Remove is held; the Server strikes the target
with a `hit` Sound event every 0.25 s while that target is unchanged and in
reach of the Eye. The flag grants nothing and changes no Voxel.

Layout mode (`client/layout.rs`) takes the placement actions while it is on:
Place commits, Remove cancels and the count keys change the active axis. The
Client sends one layout intent and the aim ray; the Server resolves the anchor,
expands the geometry from `tesserae_core::layout`, judges reach and sight once
for the whole layout, then lands its cells through the Edit budget after single
Edits. Its preview is the Server's answer, never World storage. In point to
point, the Client takes each corner from the aimed cell the Server's preview
answer reports and sends the two corners with the shape; the Server judges every
cell of the span itself, so a corner grants nothing. A corner can also be set by
holding Place on A and letting go on B; each corner is drawn as an outlined cell
with the span's size beside it. A span is a flat rectangle from A to B on the
plane they differ most in, given depth by C along the remaining dimension; C
level with A keeps it flat. C needs no surface: it is read from where the view
line passes B, so a height can be set in open sky. The preview draws each cell
as a ghost of the block that would land, tinted where it would not; the cells of
one tint are one merged mesh, so blended ghosts never re-sort against each other
as the view moves, and touching cells draw only their outer surface, so every
cell looks the same. The crosshair, outline and removal work with an empty hand
too, so a walking Player always sees what they would break; the preview needs
something placeable in the hand. The Layout key opens the Layout menu
(`client/layout_menu.rs`), a panel docked over the live game with its own input
context: the cursor is released and the pad navigates it. Its lengths along X, Y
and Z, the way each grows, and the gap apply as they are set and are saved when
it closes.

Undo/redo owns at most 128 groups, 1024 before/after Occupants entries in all,
and 16 queued requests on the integrated Server. A single Edit is a group of
one; a layout (one intent for a line, rectangle or box of at most 256 Voxels,
expanded and judged by the Server per cell) is one group, replayed whole or not
at all. It checks Chunk Lifetime, settled light and exact current Occupants
before replaying through the normal change, light, mesh and simulation wake
path. Successful replay publishes inverse or forward Mod edit events. New
successful changes clear redo; refusals preserve history and World state.
Simulation consequences elsewhere are not rewound. Multiplayer history ownership
remains part of the network transport work.

### The Player, its figure and the camera

Movement and reach are the Server's, presentation is the Client's, and the Game
only declares data once at load: no Mod code runs per tick for movement,
animation or the camera
([ADR-0008](adr/0008-the-server-owns-the-players-pose.md)).

| Concern                                                  | The engine decides                                      | Data the Game declares                               | Where it runs                     |
| -------------------------------------------------------- | ------------------------------------------------------- | ---------------------------------------------------- | --------------------------------- |
| Body: position, collision, gravity, jump, crouch, sprint | All of it, in metres                                    | —                                                    | Server                            |
| Movement modes, flight and physics                       | The mechanics and the switch                            | `movement-policy`: allowed modes, initial mode       | Server enforces                   |
| Body state for animation                                 | Measured from actual travel, published with each Eye    | —                                                    | Server publishes                  |
| Figure shape and skin                                    | Bone/cube renderer; a plain box when none is declared   | `character-def`: bones, pivots, cubes, 64 by 64 skin | Client draws                      |
| Animation                                                | Pose driver, state choice, head leading the body by 50° | Swing angle, rate and arm raise per state            | Client                            |
| View mode and zoom                                       | All of it; 1.5 to 6 m, fixed shoulder offset            | —                                                    | Client, saved in the user profile |
| Camera collision                                         | Sweeps against the Chunk meshes the Client was sent     | —                                                    | Client                            |
| Aim, reach and `Blocked`                                 | All of it; 8 m from the Eye                             | —                                                    | Server                            |
| Controls: view, zoom, wheel chords                       | All of it, remappable per user                          | —                                                    | Client                            |

The Server owns whatever can change the World or reach into it. The Client owns
what only changes the picture: the camera, the view, the zoom, the figure's pose
and the crosshair, none of which can move the Player or add reach. A Game cannot
yet force or forbid a view, change the zoom range or the reach, or run custom
animations or cameras; any of those would arrive as declared data through the
WIT contract, as the movement policy did.

### Use and tools

Use is a separate Server intent, not an Edit. A Client sends `UseIntent` (the
crosshair ray, the Tool held, if any, and the target it was shown) and the
Server answers with `UseOutcome`. The Server resolves it in order: a held Tool
runs; otherwise a Usable Voxel in Edit reach is used; otherwise the selected
Stack is eaten; a Usable Voxel just past reach refuses rather than eats. The aim
answer's `use_aim` previews the Tool's action or the Usable Voxel's verb, or why
not, so the prompt under the reticle can say it before the press. A Tool changes
no Voxel; a Door, a size in metres, toggles every Voxel of it as an Edit group
that never enters the undo journal, and collision (`Tables::blocks`) lets bodies
through its open Material while rays stop on it; a Station opens a session, held
while the Player stays in Edit reach, measured to the Voxel's nearest point, and
the Voxel unchanged, that allows Crafts of the Recipes at its tag; a Container
opens a session too, and the Server sends its Stacks whole to every viewer
whenever they change. A Container's Stacks live outside the Chunk, keyed by
Voxel position, and the Server polls each held one every tick: a Voxel that is
no longer its Container, whatever removed it, spills them as Dropped items. A
target that changed since it was shown is refused rather than re-aimed. The
Server keeps no measurement: the Client holds the corners it was told, so no
Client system reads World state.

A Game declares its Tools once, as `tool-def` rows (a name and a closed kind) in
the Declaration. The Server runs the kind in native code, so no Mod is called
when a Tool is used and nothing crosses the contract per Use or per Voxel
([ADR-0001](adr/0001-wasm-mod-boundary.md)). Usable Voxels are declared the same
way, as `voxel-uses` rows
([ADR-0026](adr/0026-usable-voxels-are-declared-kinds-the-server-runs.md)).

### Plants and growth

A Plant is a `plants` row the Server grows
([ADR-0027](adr/0027-plants-are-declared-kinds-the-server-grows.md)). Its state
is its Material, so the Chunk, the Overlay, the Agenda and the save are
unchanged, and the Client draws a Stage change as an ordinary Chunk edit. Three
places hold the work, each on its own side of the invariants:

- `tesserae-mods` (`plant.rs`) resolves every Mod's rows once, after all have
  declared: names, `#tag`s, the Stage chain and the implicit Items a grown
  Material does not get, into the `PlantTable`.
- `tesserae-core` (`plant.rs`, `plant/tree.rs`, `plant/reach.rs`) holds the pure
  rules, with no Bevy: the table, the Sample kernel (positions and rolls from
  the World seed, a Chunk, a step and an index), the growth, support and Felling
  rules, and the parametric tree and spread, column and vine placement as
  functions of a row, a position in metres and the Voxel size. Worldgen calls
  the same tree and column functions, so generation and growth agree.
- `tesserae` runs them. The Sample tick is `server/fluids/plants.rs`, inline at
  the end of each Logical step of the fluid simulation, after its landings, and
  lands through the same `set_occupants` batch as flow and fire, under
  `PLANTS_LANDED_PER_STEP`, `TREES_PER_STEP` and `FELLED_PER_STEP`. Support and
  Felling are read from the changes a step absorbs, so an idle World reads
  nothing. `server/plants.rs` is the Server's edge: the soil refusal, what a
  removal drops, and the Remove that harvests a ripe crop.

Only held Chunks Sample and nothing catches up, so growth is deterministic from
equal state and events. A Mod Command, burn-out and a Player's Remove all reach
plant Voxels through the one write path, so each starts a Felling the same way.

### The Map and the Compass

The Map is what the Server holds of the ground a Player has explored
([ADR-0028](adr/0028-the-map-is-a-server-held-per-player-capture.md)), never
regenerated from the seed and never read from World storage by the Client. Three
places hold the work:

- `tesserae-core` (`map.rs`, `marker.rs`, `save/map.rs`) holds the pure Map of
  tiles of samples (height, Material id, Biome id), the Marker kinds, the
  Waypoint list and the Map's save section. No Bevy.
- `tesserae` Server (`server/map.rs`, `server/waypoint.rs`) scans loaded, lit
  columns near the Eye under a per-step budget, sends changed tiles under
  another, judges Waypoint intents on the Player's Map and leaves a Waypoint
  where a Player died. The heading is published in the pose.
- `tesserae` Client (`client/map_cache.rs`, `compass.rs`, `minimap.rs`,
  `map_window.rs`, `waypoints.rs`, `waypoint_panel.rs`) keeps every received
  tile, colours it from the Material palette and draws the Compass, the minimap
  and the full-screen Map. It sends only Waypoint intents.

The Map saves as its own commit section, so a save without it opens empty. A
Game may forbid the Map and the Compass; the Server then neither scans nor
accepts intents and the Client draws nothing.

### What the Server confirms, and what the Client animates

The Client never guesses an outcome. A Place or Remove that landed is announced
by the Server (`EditApplied`), so the placed-block settle, the hand's swing and
the break particles play only after it, and nothing plays for a refusal. An undo
says what it did to the Inventory in the same way: `RefundDropped` when a refund
had no room and dropped at the Player's feet, and `HistoryNeedsItems` when it
was refused for missing Items. A meal runs on the Server (`Eating`): the first
bite spends the Item and three bites refill hunger over a second, and a slot
change or death stops it. The hand's one state machine (rest, swing, mining,
bite, slot switch) is Client-only presentation; it feeds the first-person
viewmodel and the avatar's right arm alike and is held still under reduced
motion. Dropping an Item is the Server's `InventoryIntent::Drop`, which throws
it ahead of the Player with a pickup delay, outside the undo journal.

Sound follows the same rule. The Server decides that a Sound event happens; the
Client only plays it. Ambience is the Server's too: each tick it works out the
Eye's context (underwater while the Eye is inside a fluid, underground while the
Eye's Voxel has no sky light, then the Eye's Biome override, else the open
world), and sends the Soundscape that applies (`HereSoundscape`) only when it
changes, as it sends the sky and fog. The Client loops that Soundscape's beds,
crossfading them over 2 s, and plays its music from the core scheduler
(`tesserae_core::audio::Music`), which picks each track and silence from a seed.
Menu, Settings and save modals fade World playback out using real time, pause
background sinks and the music scheduler, and discard action sounds rather than
queueing them for resume. This is a Client playback policy; it does not pause
authoritative simulation.

## The three invariants this diagram exists to protect

Each of these is a mistake that will not look wrong in review.

1. **No arrow from Client to World state.** Only intent.
   ([ADR-0002](adr/0002-client-server-from-day-one.md))
2. **No arrow from Mods to core.** Only the batched queue.
   ([ADR-0001](adr/0001-wasm-mod-boundary.md))
3. **No arrow from core to Bevy or wgpu.** Ever.

## Layout

`▸ step N` refers to the build order in [DESIGN.md](../DESIGN.md).

```
tesserae/
├── GLOSSARY.md                  glossary — the only names used anywhere
├── DESIGN.md                   decisions, build order, open items
├── Cargo.toml                  workspace
├── docs/
│   ├── architecture.md         this file
│   ├── positioning.md          vs Minecraft/Luanti — internal, not README
│   └── adr/                    0001 wasm · 0002 client-server · 0003 voxel size
│                               0004 terra game · 0005 asset root
│                               0006 shapes are table data
│                               0007 streaming jobs · 0008 player pose
│                               0009 materials are table data
│                               0010 connections are derived
│                               0011 coarse LOD levels are derived
│                               0012 Mods declare once, command in batches
│                               0013 fluid and fire beside the Voxel
│                               0014 bounded logical steps
│                               0015 water is Game content
│                               0016 only Air is built in
│                               0017 Worlds open in-process as sessions
│                               0018 Games and Mods install side by side
│                               0027 plants are declared kinds
│                               0028 the Map is a Server-held capture
├── crates/
│   ├── tesserae-core/          NO Bevy, NO wgpu — headless + benchmarkable
│   │   ├── src/
│   │   │   ├── voxel.rs        Voxel = material | shape | orientation       ▸ 1
│   │   │   ├── chunk.rs        palette-compressed 32³ storage               ▸ 1
│   │   │   ├── mesh.rs         mesher: pass 1 cubes, pass 2 shapes        ▸ 1, 5
│   │   │   ├── noise.rs        value noise 2D and 3D, and a range bound     ▸ 3
│   │   │   ├── worldgen.rs     seed + position → Chunk, tuned in metres     ▸ 3
│   │   │   ├── light.rs        incremental flood-fill                       ▸ 4
│   │   │   ├── shape.rs        Shape table, Orientation; derived geometry   ▸ 5
│   │   │   ├── lod.rs          downsample, and the covered-sky coarse light ▸ 6
│   │   │   ├── fluid.rs        fluid table, in metres and metres per second ▸ 8
│   │   │   ├── flow.rs         sources, flow and recession: the kernel      ▸ 8
│   │   │   ├── occupants.rs    fluid and fire beside the Voxel, one reading ▸ 8
│   │   │   ├── agenda.rs       bounded wakes; overflow rescans each Chunk  ▸ 8
│   │   │   ├── reaction.rs     fluid contact rules, canonical, as data      ▸ 8
│   │   │   ├── combustion.rs   heat, fuel and residue, as data              ▸ 8
│   │   │   ├── plant.rs        Plant table, Sample kernel, growth rules      ▸ 18
│   │   │   ├── plant/          tree and Felling region; spread, column, vine ▸ 18
│   │   │   ├── fire.rs         exposure, ignition, burning and residue      ▸ 8
│   │   │   ├── collide.rs      AABB sweep and ray vs grid, in metres        ▸ 5
│   │   │   ├── inventory.rs    Hotbar and backpack: fit, merge, spend, sort ▸ 15
│   │   │   ├── survival.rs     Survival rules and the engine's defaults    ▸ 21
│   │   │   └── layout.rs       line, rectangle, box → Voxel coordinates, ≤256
│   │   └── benches/        criterion — meshing.rs gates step 1          ▸ 1
│   │                       lod.rs: downsample, coarse Chunk, mesh, light  ▸ 6
│   │                       fluids.rs: flow, waterlogging, fire, rescans  ▸ 8
│   ├── tesserae-mods/          NO Bevy, NO wgpu — sandbox + validation     ▸ 7
│   │   ├── wit/0.1/            tesserae:mods@0.1.0, closed, world mod
│   │   ├── wit/0.2/            tesserae:mods@0.2.0: fluids, sources, fire  ▸ 8
│   │   ├── wit/0.3/            tesserae:mods@0.3.0: named lakes, fire Edits ▸ 8.1
│   │   ├── src/                loader, Trust, Registry, async calls, limits
│   │   │   ├── plant.rs        resolves every Mod's Plants against the tables ▸ 18
│   │   │   ├── adapt/          each older line carried one line up and back ▸ 8.1
│   │   │   └── command.rs      pure batch validation, VoxelBox + BoxCursor
│   │   ├── tests/guests/       independent WASI sandbox fixtures
│   │   └── benches/            host crossings + native validation
│   └── tesserae/               the Bevy app
│       └── src/
│           ├── world.rs        Voxel size, seed, the Chunk lattice          ▸ 2
│           ├── server/         the sole authority over World state         ▸ 3
│           │   ├── world_state.rs  Chunk store — mutators Server-private    ▸ 3
│           │   ├── streaming.rs    rings, dispatch and landing              ▸ 3
│           │   ├── lod.rs          coarse levels: derived, cached, LodStore ▸ 6
│           │   ├── lod_rings.rs    one level's shells, with a hole inside   ▸ 6
│           │   ├── jobs.rs         jobs on the async compute pool           ▸ 3
│           │   ├── mods.rs         Mod Jobs, fair queues and tick drain      ▸ 7
│           │   ├── fluids.rs       flow on workers, one step at a time      ▸ 8
│           │   ├── fluids/plants.rs  Sample tick, support and Felling      ▸ 18
│           │   ├── plants.rs       soil refusal, plant drops, crop harvest   ▸ 18
│           │   ├── edit.rs         the Voxel-edit path, queued intents      ▸ 5
│           │   ├── undo.rs         the undo journal, paying in Items        ▸ 15
│           │   ├── inventory.rs    the Player's Inventory and its intents   ▸ 15
│           │   └── vitals.rs       health, hunger and air on the tick       ▸ 21
│           ├── client/         camera, input, UI, mesh upload               ▸ 2
│           │   ├── chunk_view.rs   one entity per Chunk the Server sent     ▸ 3
│           │   ├── edit.rs         place/remove intents, hotbar, crosshair   ▸ 5
│           │   ├── inventory_window.rs  the Inventory and the Catalogue     ▸ 15
│           │   ├── look.rs         grades the World camera by the Look      ▸ 9
│           │   ├── effects.rs      bloom and light shafts, as the preset says ▸ 9
│           │   └── menu.rs         the in-game Menu
│           └── render/         chunk material, distance fog, the Look     ▸ 2, 9
│               ├── chunk_material.rs MaterialExtension and its WESL         ▸ 2
│               ├── fog.rs            live FogSettings → one DistanceFog     ▸ 9
│               ├── tonemap.rs        CPU tonemapper for pre-compensation    ▸ 9
│               └── sway.rs           the per-slot Sway table and its rates  ▸ 9
├── games/terra/                 MIT WASI guest, only the WIT contract       ▸ 7
├── games/{meadow,ember,        small Rust Games on the shared Mods; MIT
│         tidewater,lumen}/
├── mods/                       fifteen shared data-only Mods, no build; MIT
├── assets/                     CC0 placeholder textures
├── LICENSE                     BSL 1.1 — blocked on the Change License check
└── USE-GRANT.md                the most important file in the repo
```

## World persistence

The Server owns opening, checkpoint requests, immutable snapshots and completion
landing in `server/persistence.rs`. Core supplies named durable records,
checkpoints and the recoverable filesystem protocol without Bevy/wgpu. The IO
pool serializes and writes snapshots; workers never read mutable World state.
The Client receives save status and sends lifecycle intents. Mods observe
new/open through WIT, and restored changes also feed coarse derivation. Details
and limits: [World persistence](world-persistence.md).

The launcher (`client/worlds.rs`: the title screen, the World list, Create
World, Edit World and the Mods library) runs with no Server and no open World.
It creates, renames, edits and trashes only closed World folders, through core's
`save::library`, which refuses any folder whose writer lock is held. What it
cannot decide alone, Create World's Biome edits and Edit World's game modes, it
writes to the World's sidecar for the Server to apply when the World opens
([ADR-0024](adr/0024-game-mode-is-per-player-with-a-world-default.md)), so the
Server rule above holds for everything inside a World.

Authors do not need this repository to make a Game or Mod: the
[authoring guide](authoring-guide.md) and the starters are self-contained.
