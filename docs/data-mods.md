# Data-only Mods (contract 0.3)

Install Games under `games/<id>/` and content Mods under `mods/<id>/`. Select
exactly one source in `mod.toml`: existing `wasm = "game.wasm"` or
`declaration = "content.toml"`. Data Declarations require `api = "0.3"`. Trust
authorizes the exact Manifest and Declaration bytes. Saved Worlds require that
exact build again; unrelated files do not affect identity.

A minimal Game's `mod.toml`:

```toml
id = "plain"
version = "0.1.0"
api = "0.3"
root = true
declaration = "content.toml"
```

Its `content.toml`:

```toml
[[materials]]
name = "rock"
emission = 0
dimming = 15
occlusion = "opaque"
render = "opaque"
solid = true

[[appearance]]
material = "rock"
color = [80, 90, 100, 255]

[world.ground]
rock = "plain:rock"
soil = "plain:rock"
surface = "plain:rock"
```

Material rows require the six fields above and accept optional `remove-time-s`
`contact-damage-per-s` and `tags`. `occlusion` is `opaque`, `same-material` or
`never`; `render` is `opaque`, `blend` or `cutout`. Appearance colours are four
RGBA bytes; Material names in appearance are local, while ground names include
the Mod id. Both formats use the same content bounds and validation.

`tags` is a list of at most 8 labels, each `[a-z][a-z0-9-]{0,31}`, such as
`soil`, `sand` or `water`. A Plant's `needs.soil`, a column's `stands-in` and a
`needs.water.fluid` take either a Material's full name or `#<tag>`, which means
every Material of every loaded Mod that carries the tag, solid ones for soil and
fluids for water. A tag that matches none is a load error naming the Plant, so a
shared Mod can say `#soil` and grow in any Game whose ground carries it.

A water Material, a blended Fluid, may add a `[[water-looks]]` row: `material`
(its local name), and optional `absorption-per-m = [r, g, b]` (how fast each
colour fades with depth, per metre), `scatter` and `foam` (three sRGB bytes
each) and `roughness`. Whatever is left out is pure water's; a Material tagged
`water` with no row draws as pure water too. A row naming anything but a blended
Fluid is a load error naming the Mod and row.

A Game may add a `[look]` table: how its finished picture is graded and how
strongly each effect draws, the same at every Graphics preset. `exposure` (EV,
-4 to 4), `temperature` and `tint` (-1 to 1), `hue-deg` (-180 to 180),
`post-saturation` (0 to 2); `[look.shadows]`, `[look.midtones]` and
`[look.highlights]` each with `saturation` (0 to 2), `contrast`, `gamma` and
`gain` (0.5 to 2) and `lift` (-0.5 to 0.5); `bloom` (0 to 1), `sway` and
`shafts` (0 to 2). Whatever is left out is the engine's neutral Look. A `[look]`
from a Mod that is not the Game, or a value out of bounds, is a load error
naming the Mod and the field.

An appearance row may add `texture = "art/rock.png"`: a PNG inside the Mod
directory, exactly 48 by 16 pixels (three 16 by 16 faces), used for Material
surfaces and item previews. A Game's `[world.character]` takes `pixel-m`,
`skin = "skin.png"` (64 by 64), `idle`, `walk`, `sprint`, `airborne` and
`crouch` limb motions (`swing-deg`, `rate-hz`, `arm-raise-deg`) and
`[[world.character.bones]]` rows (`name`, optional `parent`, `role`, `pivot`,
`cubes` of `origin`, `size`, `uv`) under the same limits as the WIT character.
PNGs of any colour type decode to straight-alpha RGBA. A missing, invalid,
wrongly sized or escaping file fails before any World opens, naming the Mod and
field.

Referenced artwork joins build identity with the Manifest and Declaration, and
the bytes that were checked are the bytes decoded. Changing a referenced PNG
needs Trust again and breaks exact-build reopening of saved Worlds; unreferenced
PNGs and editor files do not.

Absent optional values are absent, as in the contract: an omitted `caves`,
`smoothing`, `water`, `ground`, `movement`, `map`, `character`, `view`, `heat`,
`collision`, `connect`, `product`, `receiving` or `residue` means none, never a
default. The one exception is a present `world` table's numeric fields
(`sea-level-m`, `relief-m`, `feature-size-m`, `soil-depth-m`, `octaves`), which
default to the Engine's terrain values. Every omitted list is empty. Field names
are the contract's, in kebab-case; unknown fields and variants at every level
fail naming the Mod. Values go through the same validation as a component
Declaration, so bounds, Game-only restrictions and per-Mod limits are identical.

The complete field list, with a Declaration that uses every table, is in the
[authoring guide](authoring-guide.md#the-declaration-schema). Only Games may
declare `world`, `view`, `tools` and `survival`, except that a Mod may supply
`world.character` and nothing else of `world`
([ADR-0021](adr/0021-a-mod-may-supply-the-character.md)); a World has one
character source, and two fail the load naming both.

Any Mod may add `[[biomes]]` and `[[ores]]` to the Game's World;
`[world.climate]` is the Game's alone. Biomes and ores append in load order
(dependencies first), so a Biome's id is its place in that order, and the World
holds at most 16 Biomes and 32 ores. A Biome row is `name`, `temperature` and
`humidity`, the last two from 0 to 1; its full name is `<mod id>:<name>`, at
most 32 bytes. An ore row is `material` (a solid Material, by full name),
`min-depth-m` and `max-depth-m` (the band below the surface, shallow end first),
`vein-size-m`, `rarity` (above 0, at most 1) and an optional `biomes` list of
full Biome names from any Mod; omitted, the ore is in every Biome.
`[world.climate]` is `temperature-size-m` and `humidity-size-m`, in metres. A
Biome row may add `ground = { rock, soil, surface }`, solid Materials by full
name from any Mod, checked as `[world.ground]` is. A column takes the ground of
its Biome, switching hard at the border, and a Biome without `ground` has the
World's; surface height, relief, sea level and lakes are never a Biome's. A
World with no ground is empty air whatever its Biomes name.

`[world.sky]` is the Game's alone: `day-length-s`, at least 60; `start-hour`,
the hour a new World opens at, from 0 up to 24; `day-share`, how much of the day
the sun is up, above 0 and below 1; and `tilt-deg`, from 0 to 60, how far the
sun's path leans toward the south (+Z), so the noon sun stands that far from
overhead. The clock reads 06:00 at sunrise and 18:00 at sunset whatever the
share. Omitted, the World is held at noon.

`[[world.sky.day-curve]]` rows are the Day curve, 1 to 16 of them in ascending
`hour` from 0 up to 24, eased linearly between and across midnight. Each row is
`hour`; `sun`, `moon` (at full moon; a thinner phase lights less) and `ambient`,
each `{ colour = [r, g, b], strength }`; `sky-tint` and `fog-tint`, each
`{ colour = [r, g, b], amount }`; and `stars`. Colours are linear and every
value is from 0 to 1. A strength is a share of the engine's noon, and each
channel of `ambient`'s colour times its strength is at least 0.0642, the share a
sealed cave keeps at every hour, so open ground is never darker than a cave. A
tint moves a Biome's sky or fog colour toward its colour by its amount, in
linear light; a Cave Biome's air is never tinted. The sun's and moon's light
fade to nothing at the horizon whatever the curve says. Omitted, the engine's
default curve is used.

`[world.sky.clouds]` is the Cloud layer: a slab of cloud whose base is at
`altitude-m`, which must be above the top of the Game's terrain band (Sea level
plus 192 m of landforms and 12 m of overhang), `thickness-m` thick, from 1 to
200; `cover`, how much of the sky is cloud, from 0 to 1; and the wind,
`wind-direction-deg`, where the clouds drift toward in degrees clockwise from
north (-Z), and `wind-speed-m-per-s`, from 0 to 50. The clouds are lit by the
sun or the moon, fade into the distance like the terrain and hide the stars; the
drift is the same for every Player at the same Time of day. Omitted, there are
no clouds.

An ore is a blob of `vein-size-m` metres at most, in a cube of that edge; a
`rarity` fraction of the cubes hold one. It replaces rock only, never soil, the
surface, water or air, inside its depth band and its Biomes. Caves carve the ore
with the rock, and the farthest LOD levels carry none.

A Biome row may also add `sky-fog = { sky = [r, g, b], fog = [r, g, b] }`, sRGB
bytes, both together or neither. `sky` is the colour behind the terrain and
`fog` is what distant terrain fades toward, a little lighter than `sky` because
the tonemapper darkens the fog on its way to the screen. The Server blends the
pairs of the Biomes near the Eye by closeness in Climate, so the air changes
smoothly and never in a step, and sends the Client the pair when it has moved a
visible step; the Client eases to it, sky and fog together, and underwater fog
still wins below a surface. A Biome without `sky-fog` has no say in the blend,
and a World where none has one keeps the Look pack's haze.

A Biome row may also add `cave-scale`, a multiplier from 0 to 4 on the World's
`caves.radius_m`: 2 carves much more rock with wider tunnels, 0.5 less, and 0
switches caves off in that Biome. Omitted, the Biome keeps the World's caves.
Unlike `ground`, it blends smoothly across a Biome's border, so there is no wall
where a cave field meets a solid one. It does nothing in a World without
`[world.caves]`, and caves still only turn solid into air.

A Biome row may also add `cloud-cover`, a multiplier from 0 to 4 on the Game's
`[world.sky.clouds]` cover over that Biome, so a dry Biome can have fewer clouds
and a swamp more; the cover shown is at most 1. Omitted, it is 1. The Server
blends it across Biome borders as it blends `sky-fog`, and the Client eases it.

A Biome row may also add `surface-features`, at most 16
`{ material, spacing-m }` or `{ plant, shape, spacing-m }` entries: exactly one
of `material`, a solid Material by full name from any Mod, and `plant`, a
[Plant](authoring-guide.md#plants) by full name, with an optional `shape` that
overrides the Plant's own, and the mean distance between two of them in metres,
from 1 to 1024. An optional `clump = { scale-m, strength }` (4 to 1024 m, 0
to 1) gathers a feature into groves and clearings, at the same mean spacing. The
Engine stands one, deterministically from the World seed, about once in every
`spacing-m` by `spacing-m` metres of the Biome's surface at any Voxel size, one
Voxel above a column whose top is a full Voxel of the Biome's surface Material
with air above it: never under water or another fluid (a column Plant that
declares `stands-in` stands in the lake), on a smoothed stair or slab, or in a
cave mouth. Chances add up; past a sum of 1 the earlier entries take the column,
so list rare features first. Removing one drops its Item like any Voxel. The
coarse LOD levels leave them out. The World's saved Biome table carries them, so
a World saved before a Game added features keeps its bare ground.

A feature may add `field = { group, scale-m, strays }` so the features of a
Biome that share a group hold one species to a region of the ground, with a few
strays, and a Biome row may add `crop-fields`, at most two entries of
rectangular plots of one crop in rows, with a path between them, a ditch along
the low edge and an optional distance from the lake. Both are pure functions of
the seed and positions in metres. The rules and an example of each are in the
authoring guide's [Fields](authoring-guide.md#fields).

Any Mod may declare `[[templates]]`, buildings as data. A Template row is
`name`, `cell-m` (the grid's cell size in metres), `layers` (from the bottom up,
each a list of rows along +Z, each row a string of palette characters along +X),
`ground-layer` (the layer at ground height, counted from 0), an optional
`foundation` (a solid Material by full name), an optional `level-tolerance-m` (0
to 16, 1 when absent) and an optional `spans` (false when absent: true for a
bridge, which stands only across a gap, a valley or water), with a
`[templates.palette]` table mapping each character to `"keep"`, `"air"`,
`"ground"` or `{ material, shape, orientation }` (a solid Material and an
optional Shape by full name, and an orientation byte from 0 to 23). A Template
is at most 64 m a side and 65,536 cells, and a World holds at most 64. Every
Material a Template names must be Obtainable in the World, and a fluid, a Grown
Material or a Door's open Material is refused; each refusal names the Template
and the palette character.

Any Mod may declare `[[settlements]]`: `name`, `radius-m` (above 0, at most 64),
optional `margin-m` (0 to 64, 16 when absent), optional `centre` (a Template by
full name), `plots` (at most 24), `templates` (1 to 24
`{ template, weight, min, max }`, weight 1, min 0 and max 24 when absent),
optional `minimum` (0 when absent), `path` (a solid, Obtainable Material by full
name), optional `path-shape` and optional `loot`. A World holds at most 16, and
every Template a Settlement names is no wider than its radius. A `templates` row
may carry its own `loot`, which its chests draw from in place of the
Settlement's.

A `loot` table is `rolls-min` (1 when absent), `rolls-max` (`rolls-min` when
absent, at most 27) and `entries`, 1 to 16 `{ item, min, max, weight }`: an Item
by full name, a count from `min` (1 when absent) to `max` (`min` when absent, no
more than the Item's stack), and a weight above 0 (1 when absent). A Biome may
carry `loot` too, for the chests of the wilderness Structures standing in it. An
unknown Item is refused, naming the Settlement or Biome. The rules are in the
authoring guide's [Loot](authoring-guide.md#loot).

A Biome row may add `structures`, at most 4 `{ template, spacing-m, chance }`
entries: a Template by full name, a spacing from twice the Template's longer
side to 4096 m, and a chance above 0 and at most 1. It may add `settlements`, at
most 2 `{ settlement, spacing-m, chance, near-spawn }` entries: a Settlement by
full name, a spacing from twice its radius and margin to 4096 m, a chance above
0 and at most 1 that defaults to 1 when left out, and `near-spawn`, false when
left out, which always stands one in the four lattice cells round the origin.

Worldgen stands them from the World seed alone, whole across Chunk borders and
the same in metres at every Voxel size, and the World's saved Biome table
freezes the Templates and Settlements they name, so a World saved before keeps
its bare ground. The rules, a worked example of each and the `place` Tool are in
the authoring guide's
[Templates and Settlements](authoring-guide.md#templates-and-settlements).

Tables that are absent change nothing: a World with no Biomes generates as it
always did.

Any Mod may declare `[[sounds]]`, `[[sound-sets]]` and `[[material-sounds]]`. A
Sound row is `name`, `category` (`effects`, `ambient` or `music`), `recordings`
(one or more `{ file, weight }`, each `file` an Ogg Vorbis path inside the Mod
directory, read by the same rules as artwork), `volume` and `pitch` (each
`{ min, max }`, drawn from each time it plays; pitch is a playback speed) and,
for `effects` only, `distance = { reference-m, max-m }`: whole within
`reference-m`, fading to silence at `max-m`, in metres at any Voxel size. An
`effects` Sound is heard from where it happens, so each recording must be mono;
ambient and music may be stereo, and a `distance` on them is refused. A Sound
set row is a `name` and an optional `effects` Sound, by full name, for each
Voxel Cause: `break`, `place`, `hit`, `step` and `land`; a Cause left out is
silent. A `material-sounds` row gives a Material, by full name, a Sound set, by
full name, from any Mod, so a sound-only Mod can voice a Game; a Material has at
most one Sound set in a World, and a second fails the load naming both Mods.
Names resolve after every Mod has declared. A recording that is not Ogg Vorbis,
a stereo `effects` recording, an unknown name or an ambient Sound in a set slot
fails before any World opens, naming the Mod and field.

Sounds have limits, each refused naming the Mod and field. A Mod declares at
most 64 Sounds and 16 Sound sets; a Sound holds at most 8 recordings. An
`effects` recording is at most 512 KiB, an `ambient` one 4 MiB, and a `music`
one 8 MiB, and a file over its limit is refused from its size, before it is
read. A World holds at most 32 MiB of recordings across all its Mods, each
reference counted, so a file named twice counts twice. A recording has 1 or 2
channels at 8 to 96 kHz. `weight` is 1 to 16; `volume` lies in 0 to 1 and
`pitch` in 0.5 to 2, each with `min` not above `max`; `reference-m` is 0.25 to
16 and `max-m` above it and at most 128.

Referenced recordings join build identity like artwork: changing one needs Trust
again and breaks exact-build reopening of saved Worlds, and unreferenced audio
files do not.

Any Mod may declare `[[soundscapes]]`: what is heard around the Player rather
than at a point. A row is `name`, optional `context` (`default`, `underground`
or `underwater`), `beds` (at most 8 `{ sound, volume }`, each an `ambient` Sound
by full name looped at `volume`, 0 to 1), `music` (at most 8 `music` Sounds by
full name) and optional `silence-s = { min, max }`, the silence before each
track in seconds, from 0 to 3600 and 60 to 180 when absent. Only the Game's
Soundscapes may carry a `context`, at most one for each; a Mod's exists to be
named by a Biome. The Server picks the Soundscape for where the Player's Eye is:
`underwater` while the Eye is inside a fluid, else `underground` while the Eye's
Voxel receives no sky light, else `default`, passing over a context the Game
gave none, so a Game with only a `default` hears it everywhere and one with none
is silent. On a change the old beds fade out and the new fade in over 2 s, and
the playing track fades out over 4 s while the new Soundscape's silence begins.
After each silence one track plays, never the one just heard while there are two
or more. Ambient and music play at the Player's Ambient and Music volumes, never
by distance. A Sound of the wrong category as a bed or track, an unknown name, a
`context` from a Mod or a second one for a context fails the load naming the
Mod, the Soundscape and the field.

A bed may add `when`: `day`, `night` or `always`, the default. A day bed plays
at its volume times Daylight and a night bed times one minus it, so birds give
way to crickets through dusk and back at dawn; an `always` bed ignores the hour.
A Soundscape may add `night-music`, at most 8 `music` Sounds by full name: when
it is set, each track starts from `music` while Daylight is at least 0.5 and
from `night-music` otherwise, and a playing track is never cut by the hour. An
empty `night-music` is silence by night. Without it `music` plays at every hour.
A World whose Game declares no `sky` is held at noon, so its day beds play whole
and its night beds not at all. The Server still names only the Soundscape; the
Client mixes it by the hour.

```toml
[[soundscapes]]
name = "open"
context = "default"
beds = [
  { sound = "plain:wind", volume = 0.6 },
  { sound = "plain:birds", volume = 0.5, when = "day" },
  { sound = "plain:crickets", volume = 0.4, when = "night" },
]
music = ["plain:morning", "plain:dusk"]
night-music = ["plain:nocturne"]
silence-s = { min = 90.0, max = 240.0 }
```

The Server makes a `break` when a Player's own Remove takes a solid out of the
World, never for undo, redo, a Layout, fluid, fire or a Mod's Commands, and only
when the Player is within the Sound's `max-m`.

A combustion `end` is `"permanent"` or
`{ after = { seconds = 8, residue = "mod:ash" } }`; `residue` omitted removes
the solid. Fluid, reaction, combustion, ground and water names are full
`<mod id>:<name>` names and resolve after every Mod has declared, in dependency
order, whether their Material came from data or a component. Data-only Mods have
no guest instances, `start` or `tick` callbacks. Dependencies use the existing
`depends` Manifest field and load before their consumers, regardless of
Declaration format. Paths must be relative and stay inside the installed
directory after symlink resolution.

A Game's Manifest may list `suggests = ["wanderer"]`: Create World ticks those
Mods when the Game is picked, but they can be unticked or swapped, unlike
`depends`, which is locked on. Nothing loads a suggestion unless the World
records it.

A Manifest may also carry two display-only fields, which Create World uses to
list a Mod under a section with a line about it: `category` (1 to 24 characters,
for example `"Fire & light"`) and `description` (1 to 80 characters). Neither
changes what the Mod does, but both are part of the Manifest, so editing one
asks for Trust again like any other change.

A Manifest may also name a `thumbnail`: a PNG inside the Mod's folder, exactly
512 by 288 pixels and at most 512 KiB, which menus show for the Mod or Game even
before it is trusted. The scan refuses a folder whose thumbnail is outside it,
not a PNG, the wrong size or too large, naming the file and the reason. The file
is not part of the build, so a new picture asks for no new Trust and keeps saved
Worlds opening; the `thumbnail` line is Manifest bytes, so adding it is a new
build. A Mod without one is shown by one swatch per declared Material, and every
data Mod is listed with what its Declaration adds, such as
`2 Materials · 2 Shapes · 1 fluid`. See
[ADR-0037](adr/0037-a-thumbnail-is-display-data-outside-the-build.md).

## Validating and packaging projects

Both commands run without opening a World and take project folders (each holds a
`mod.toml`), wherever they are:

```sh
tesserae validate <project>... [--mods <dir>] [--trust-for-run]
tesserae package <project>... --out <dir> [--mods <dir>] [--trust-for-run] [--force]
```

`--mods` is the installed `mods` folder (default `TESSERAE_MODS_DIR`, then the
user data directory). It supplies dependencies the projects do not include, and
the `games` folder beside it supplies a Game, as at startup. A project shadows
an installed item of its id.

Validation loads the projects and their dependencies through the code a World
uses: Manifest, dependency order, Trust, Declaration (data or component),
artwork and name resolution. It stops before any component's `start`, so no
World exists. It prints one `ok:` line per Mod, or exits 1 with an error naming
the Mod and the field or file; a usage error exits 2.

Trust is unchanged. A data Declaration runs no code, so it needs no grant to be
checked. A component needs a recorded grant, or `--trust-for-run` for the
projects named on the command line (never for installed dependencies); the flag
writes nothing.

`package` writes `games/<id>/` or `mods/<id>/` under `--out`, holding exactly
`mod.toml`, the Declaration or component, and the referenced PNGs and
recordings, at the same relative paths. Source, development configuration and
unreferenced files are left out. The bytes written are the bytes that were
checked; the copy is then loaded again, in place of the source, and must have
the same build before anything is installed, so a project that changes or fails
during the run produces no output. An existing folder needs `--force`, and only
a packaged Mod is replaced. Select the result with `--mods <dir>/mods`.

## Watching a project

```sh
tesserae dev <project>... [--mods <dir>] [--seed <n>]
```

Opens a disposable World ("Disposable development World" in the window title and
terminal) from the named Game and Mods, and watches them. Nothing is saved and
no Trust record is written: the named projects are trusted for this run only,
while installed dependencies load as usual and an installed component still
needs a recorded grant. `--seed` fixes the seed (otherwise the Engine's
default). No build command runs unless a project enables one (see below);
otherwise rebuild a component yourself and the new `.wasm` is picked up like any
other file.

Each saved change is prepared and validated off the main thread through the same
code as `validate`, as one consistent candidate:

- A valid candidate closes the running session by the ordinary teardown and
  opens a fresh World with the same seed. The Player returns to the Game's
  initial spawn; Edits and simulation progress are discarded, not migrated. A
  change that loads as the identical build (an editor file, a re-save of the
  same bytes) restarts nothing.
- An invalid candidate (malformed data, missing, invalid or wrongly sized
  artwork, rejected content, an untrusted installed component) leaves the World
  running and prints the Mod and field. Repeated identical reports are printed
  once. The next valid save recovers without restarting the command.
- A burst of saves is read once after the files stop changing; a candidate that
  was prepared while a newer edit landed is dropped and the newer state
  prepared, so a stale version never replaces a newer one.
- If the replacement World stops while starting, the session ends in the
  ordinary error state with the reason, and the next valid save, even of the
  same bytes, opens another.

### Building before a restart

A component project opts in to automatic building with a `dev.toml` beside its
`mod.toml`:

```toml
[build]
enabled = true
command = ["cargo", "build", "--target", "wasm32-wasip2", "--release"]
output = "target/wasm32-wasip2/release/my_game.wasm"
```

`command` is a program and arguments (no shell), run in the project folder.
`output` is the component it produces, a relative path inside the project; on
success it is copied over the `wasm` file `mod.toml` names. Only this file
enables a build: `enabled` defaults to false, installed Mods are never built,
`package` leaves `dev.toml` out, and a project without one, or a data-only
project, is only loaded. Enabling a build on a project whose `mod.toml` has no
`wasm`, or a malformed `dev.toml`, is refused naming the project.

The build is the first step of preparing a candidate, so the rules above still
hold:

- Each enabled project is built when its sources changed since its last
  successful build (files other than dot-folders, `target` and the `wasm` file
  the build writes, which are not watched, so generated output starts no further
  build). A change to a data-only project or to a project without a build does
  not rebuild the others.
- A failed build (non-zero exit, or no `output`) is refused naming the project
  and printing the end of the build's diagnostics. The `wasm` file on disk is
  not replaced, the current World keeps running, and the next source edit builds
  again.
- A build that succeeds is then validated like any candidate; invalid content
  after a successful build also leaves the World running.
- An edit that lands during a build lets that build finish, drops its result and
  builds the newer sources, so an older output never replaces a newer one.

The build runs with your user's permissions, so enable it only for projects you
trust.

Only the named projects are watched (everything inside them except dot-folders
and `target`); other local projects and installed Mods are not. Saved Worlds are
never opened, written or checked against the build.

An item row is `name`, `size-m` (the dropped cube's edge, 0.05 to 0.5 m),
`color` and an optional `material`: a solid Material, `<mod id>:<name>`, whose
removed Voxels drop it. Any Mod may declare items, at most 64 per Mod and 256 in
a World; two items may not name one Material. Lines 0.1 and 0.2 declare none. An
item may also set `max-stack`, the most one Inventory slot holds (1 to 64,
omitted is 64), and `food`, the hunger eating one restores. A `texture`, a path
to a 16 by 16 PNG in the Mod directory, draws the Item as a flat sprite in the
hand, the hotbar, the Inventory and on the ground; without one an Item with no
placeable Material is a cube of `color`. A wrong size is a load error naming
`items[n].texture`, and the PNG joins build identity like any artwork.

A `[[voxel-uses]]` row makes a Material a Usable Voxel, which Use acts on. Its
`kind` is `door`, with a closed `material` and an `open` one, both solid
Materials by full name, and an optional `width-m` (0.5 to 4, 1 when omitted) and
`height-m` (1 to 4, 2 when omitted): a Door is a size in metres, as many Voxels
as that takes at the World's Voxel size, one Voxel thick. One Item places the
whole Door across the Player's facing, refused if any of it is blocked; Use
toggles all of it, and removing any Voxel of it removes it all and drops one
closed Item. Any row may also set `shape`, a Shape by full name that placing its
Material always uses. A Door's Shape is drawn closed against its own +Z; placing
turns it to face the Player, hinged on the half of the cell aimed at, and Use
turns it a quarter about that hinge edge. Bodies collide with what is drawn,
except that an open Door with no `shape`, or wider than one Voxel, lets them
through; aim stops on it either way. The open Material gets no implicit Item and
cannot be placed. Or it is `station`, with a solid `material` and a `tag`: Use
opens the Recipes whose `station` is that tag, craftable while the Player stays
in reach. Materials may share a tag, so another Mod's bench opens the same
Recipes; `hand` is reserved. Any Mod may declare them, at most 64 per Mod, and a
Material is in at most one row, as either state.

A `container` row gives its `material` Stacks of its own in `slots` slots, from
1 to 54, 27 when omitted. Use opens it beside the Inventory. A Player cannot
break one that holds Stacks; anything else that removes it spills them as
Dropped items.

```toml
[[voxel-uses]]
kind = "door"
material = "plain:door"
open = "plain:door_open"
width-m = 1.0
height-m = 2.0

[[voxel-uses]]
kind = "container"
material = "plain:chest"
slots = 27

[[voxel-uses]]
kind = "station"
material = "plain:workbench"
tag = "workbench"
```

A `[[recipes]]` row is what one Craft spends and makes: `inputs`, 1 to 9
different Items each with a `count` of at least 1; one `output`, an Item and a
`count` from 1 to its `max-stack`; and a required `station`. `station = "hand"`
is crafted from the Crafting tab anywhere; any other value is a Station's tag,
crafted only while the Player has that Station open. Item names are full names
and may be a Material's implicit Item, which has the Material's full name. Any
Mod may declare Recipes, for its own or another Mod's Items and Stations, at
most 256 per Mod and 1024 in a World; names resolve after every Mod has
declared, and an unknown Item or tag is a load error naming the Recipe.

```toml
[[recipes]]
inputs = [{ item = "plain:rock", count = 4 }]
output = { item = "plain:workbench", count = 1 }
station = "hand"

[[recipes]]
inputs = [{ item = "plain:rock", count = 8 }]
output = { item = "plain:chest", count = 1 }
station = "workbench"
```

A Craft is instant, takes its inputs from the Inventory and gives to it, drops
what does not fit at the Player, and never enters the undo journal. The
[authoring guide](authoring-guide.md#recipes-and-usable-voxels) sets hand and
Station Recipes side by side.

A `[[shapes]]` row may add `form = "cross"` or `"plane"`, flat forms for plants:
its `boxes` still decide selection and where fluid can stand, it is walked
through unless it declares `collision`, and it seals no face, cannot `connect`
and does not count against the Chunk's shaped-Voxel cap. A Material may add
`tags`, which a Plant's soil and water can name as `#tag`.

A `[[marker-kinds]]` row declares a kind of mark for the Map and the Compass: a
local `name`, an `icon` and a `color`. The `icon` is one of `home`, `camp`,
`mine`, `farm`, `landmark`, `death`, `flag`, `pin` or `star`, shapes the Engine
draws, so no font is needed; the `color` is four RGBA bytes. A Mod may
declare 16. The Game may also set a top-level
`death-marker-kind = "<mod id>:<name>"`, which must name a declared Marker kind
or the load fails, naming the Mod, the row and the reason. No Mod is called and
no host call is added.

```toml
death-marker-kind = "plain:grave"

[[marker-kinds]]
name = "grave"
icon = "death"
color = [217, 100, 92, 255]
```

The Game may add a `[world.map]` table with `enabled = false` to forbid the Map
and the Compass in its Worlds; absent, they are permitted. While forbidden the
Server neither scans nor accepts Waypoints, the Client draws no Compass or
minimap and opens no Map, and Settings list their switches and keys as not
available in this World. A saved Map is kept and returns when the Game permits
it. A Mod that is not the Game cannot set it.

A `[[plants]]` row declares a Plant the Server grows, of kind `crop`, `tree`,
`column`, `spreader` or `climber`, with its needs in `[plants.needs]`. A `tree`
may add a `branching` record (limbs, fork, lean and lobes, in metres) and a
`crowding-m`, how near a stronger tree's trunk keeps it from generating (1.5
crown radii when absent), a list of `canopy` variants and weighted `storeys`. A
crop or fruit Stage may add a `shape` of its own, a crop may add a `fruit-vine`
that its ripe Stage bears on the ground, and a `spreader` may add
`min-neighbours`. Every field, an example of each kind and the rules for grown
Materials, tags and Biome placement are in the authoring guide's
[Plants](authoring-guide.md#plants). A crop in full, which any Game can copy
(the data-only starter declares one like it):

```toml
[[items]]
name = "seeds"
size-m = 0.2
color = [150, 140, 70, 255]
material = "plain:sprout"

[[items]]
name = "grain"
size-m = 0.2
color = [214, 178, 70, 255]
food = 2.0

[[plants]]
name = "grain"
kind = "crop"
seed = "plain:seeds"
shape = "plain:cross"
stages = [
    { material = "plain:sprout", mean-seconds = 30.0 },
    { material = "plain:young", mean-seconds = 30.0 },
    { material = "plain:ripe", yields = [{ item = "plain:grain", count = [1, 2] }] },
]

[plants.needs]
soil = ["plain:turf"]
light-min = 9
```

### Non-Voxel Causes and Biome audio

Only the Game declares `cause-sounds`: each row binds `cause` to a Sound's full
name in `sound`. The closed Causes are `splash`, `burn`, `swimming`, `floating`,
`pickup`, `use-measured`, `use-refused`, `eat`, `hurt`, `death`, `door-open`,
`door-close`, `container-open`, `container-close` and `craft`. Unbound Causes
are silent; duplicate bindings and non-Effects Sounds are refused. The Server
emits these events. `door-open` and `door-close` sound at the Door,
`container-open` and `container-close` at the Container, and `craft` at the
Player, once per landed action and never for a refusal.

A Biome may set `soundscape` to a loaded Soundscape's full name, including one
from a data-only Mod without a context. Unknown names are refused. The Eye
selects underwater, underground, its Biome, then default, falling through
missing contexts. Leaving `soundscape` out preserves the default selection.

The unreleased 0.3 `sound-cause` enum also includes `swimming` and `floating`.
The Game binds them through `cause-sounds`, like `splash`. Swimming strokes
require roughly 3 m of travel and a seeded 1.6–2.2 s cooldown, including while
moving at the surface. Gentle idle floating sounds occur at seeded 6–12 s
intervals. Neither is emitted while grounded, flying, dead or paused. Unbound
Causes remain silent.

Audio preferences include per-action trims for footsteps, landings, breaking and
striking, placing, eating, swimming, floating water, pickups, tools, and
hurt/death. They multiply the Effects and Master settings and apply to playing
sounds on Apply. Older profiles default every trim to 100. These preferences add
no Mod contract fields. Ambient recordings have a separate 4 MiB ceiling;
Effects keep 512 KiB, Music 8 MiB and referenced World audio 32 MiB.

Continuous damage applies every simulation tick, while `hurt` feedback is
limited to one Sound every 0.75 s to prevent overlapping short clips. Death
emits once at the health transition; it is not a repeating damage Sound. The
damage-feedback interval changes neither damage amounts nor hazard rules.

The unreleased 0.3 `sound-cause` enum appends `burn`: the Server emits it once
when the body enters a fluid whose declaration has `heat`, including a direct
cold-to-hot fluid transition. Bind it through Game `cause-sounds`, including in
data declarations; an unbound Cause is silent. Cold-fluid entry/exit uses
`splash`; hot-fluid exit is quiet. Hot fluids do not emit `swimming`/`floating`
or select the underwater water Soundscape. Burn uses the Vitals detail trim.
Health damage and hurt/death timing are unchanged. Older 0.1/0.2 declarations
retain their existing adaptation without Cause bindings.
