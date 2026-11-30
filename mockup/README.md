# World and menu design prototype

Run `python3 server.py` from this directory, then open <http://127.0.0.1:8133>.
Use `--port` to choose another port. No dependencies or network services are
required. Use the server so direct page URLs work on reload.

Screens: title screen, Worlds, create World (Game, World, Mods, Biomes, Review),
edit World, Mods, Biomes, Review, in-game menu, settings and an illustrative
gameplay backdrop. Cinematic is the only theme. It uses neutral charcoal
surfaces, warm-white text and a muted sage accent. The canvas landscape is
illustrative; no external assets are required.

Menus follow game conventions rather than web ones: no header bar or
breadcrumbs, a title over the scenery, at most one main button, and Back and the
other actions as prompts in the bottom bar (clickable, and letter and Delete
prompts answer their key). Every menu opens with an item highlighted, and the
mouse moves that same highlight. Worlds are save-slot tiles; Settings uses ◀
value ▶ selectors and one help panel; Inventory uses slot tooltips and input
actions; the Map is full screen; Quick layout is a bottom toolbar. Shared shell
styles are in `menus.css`, with one stylesheet per area.

World cards, Create World and Edit World show a terrain thumbnail, and Create
World, Review and Edit World list the Mods in the World with their material
swatches and what each adds. The thumbnail is a seeded noise illustration in
`preview.js`, not the engine's generator; it redraws live as the Game, seed and
biomes change. The Mod swatches and counts are sample data.

Drafts, created Worlds and preferences survive reload in this browser tab
through session storage. They are not real game saves. Clear this site's session
storage or open a fresh browser session to reset the samples.

New biome names, the expanded Terra set and other Games' names are design
proposals. Material pickers, package availability and dependencies are
illustrative. The three original Terra climate points, cave values and colours
are based on the current declarations. Existing Worlds only allow renaming;
generation changes create a new World. Review is named Review. Existing engine
trust requirements still apply separately when this flow is implemented.

This prototype does not modify the engine, access save files or grant trust to
any Game or Mod. Gamepad hints and actual engine rendering require later engine
implementation. Keyboard Tab, Enter and Escape work in the browser prototype.

Settings now shares one category-based screen between the title and in-game
menus: Behavior, Key bindings, Controller (including touch), Display, Graphics,
Audio and Accessibility. The first five reflect current engine settings;
Graphics holds the Distance preset (step 22, implemented), with Low the Game's
own rings, Medium the default and High each level held twice as far, and the
proposed Graphics preset (the Look overhaul): Low, Medium or High choose which
effects draw (bloom, sway, ambient occlusion and light shafts), and Custom
unlocks a toggle for each. Ambient occlusion moves there from Display. Audio and
Accessibility remain proposed additions. Each change applies at once; a display
change asks to be kept within ten seconds or reverts. Reset and keyboard
rebinding are interactive in this prototype. Navigation containers fit their
contents and scroll if needed.

Direct URLs include `/worlds`, `/worlds/new` (Game), `/worlds/new/world`,
`/worlds/new/mods`, `/worlds/new/biomes`, `/worlds/new/review`,
`/worlds/1/edit`, `/mods`, `/menu`, `/settings/behavior`,
`/settings/key-bindings`, `/settings/controller`, `/settings/display`,
`/settings/graphics`, `/settings/audio`, `/settings/accessibility`, `/layout`,
`/structures` and `/place` (the Place Tool overlay). Browser Back and Forward
navigate between screens while retaining the draft. Reloading restores the
screen and the session draft.

Cinematic refinements include keyboard arrows, simulated controller D-pad/A/B
and shoulder handling, persistent field validation, modal focus isolation and
return, 100–200% text, reduced motion and a solid-background option. Actual
device, narration, localisation and engine performance tests remain necessary.

Menu containers use black surfaces over the brighter scenery. Sidebars use
consistent inline SVG icons and reserved icon/label/arrow columns. Settings
categories have fixed row geometry. Focus scrolls only its own content region.
Settings dropdowns use a custom listbox with keyboard arrows, Home/End,
typeahead, Enter, Escape, outside-click dismissal and simulated controller
navigation.

Catalogue now has a separate `/catalogue` screen with search, categories,
Material/Shape inspection and an Add to inventory action. `/inventory` is a
step-15 personal-storage preview with finite sample stacks. The proposed
gameplay keys are Tab → Menu, I → Inventory, C → Catalogue and F10 → Settings.
Escape backs out of overlays. Inside a menu, Tab still navigates focus. These
changes apply to the browser prototype only; engine defaults remain unchanged.
See [catalogue-inventory.md](catalogue-inventory.md) for current behavior, the
key-map proposal and the scope boundary with Inventory and Crafting.

Branding uses the current engine mosaic T, recreated as `brand.svg` from
`menu_ui.rs::make_logo`. Its five tiles use the theme's sage tones with a
charcoal grout line, and the wordmark uses the repository's Aileron SemiBold
font. The header and favicon share this mark. This replaces the mockup's generic
grid glyph; it is not a new logo design.

Inventory and Catalogue share one window with tabs. Inventory owns the hotbar;
Catalogue adds items to the backpack for arranging there. Inventory holds Items,
so a slot can differ from the Material it places: Terra's `rock` Item places
`terra:stone`, as declared for dropped items in step 12. The **Preview access**
control switches between Creative and Survival. Survival keeps the Catalogue as
a read-only reference and disables taking Materials, following Minetest Game's
creative check. It is a preview, not an engine permission system.

`/layout` is the quick layout overlay, opened with L during play. It mirrors the
engine's two layout kinds, Direction and count and Point to point, the 15-Voxel
gap limit and the 256-Voxel total. The preview shape is illustrative and edits
no terrain. Backspace leaves layout mode.

There is no separate Catalogue screen. In Creative, the Catalogue opens beside
Inventory: search or filter, then drag a Material onto any backpack or hotbar
slot, or pick a count (1–64) and send it to the backpack or the selected hotbar
slot. Double-click sends to the hotbar slot; Shift-click sends to the backpack.
A stack displaced from a slot moves to the backpack. C opens Inventory with the
Catalogue search focused, and `/catalogue` redirects there. Survival shows
Inventory alone.

Slots use a recessed bevel, a bright inner rim on hover and a lit frame for the
selected slot, in Inventory and in the in-game hotbar. The hotbar shows the held
item's name above it.

Shared fixes live in `polish.css`: themed checkboxes, locked-field styling,
range sliders, game-style frames, and no menu header inside the game.

## Survival extension (proposed, awaiting approval)

Added after the menus were approved, for DESIGN.md steps 15 and 21. The
decisions it illustrates are in
[decisions.md](../.scratch/2026-11-05-phase-15-menus-and-inventory-ui/decisions.md).
Code is in `survival.js` and `survival.css`, and is throwaway.

- `/play` in Survival shows health and hunger as mosaic tiles over the hotbar,
  health on the left and hunger on the right, a half point split on the
  diagonal. Air appears above hunger underwater; its row is always reserved, so
  the HUD does not jump. A vignette marks low health. Creative shows no vitals.
- `/death` centres the cause, what it means, where your items are and for how
  long, then Respawn and Return to Worlds. Enter respawns; Escape does nothing
  there. The World behind greys and darkens, and the HUD hides.
- `/play` and `/death` show no footer: it belongs to the launcher and the menus.
  The hotbar sits 12 px above the window's edge.
- Create World has a Game mode picker; Edit World has the World's default mode
  and your own mode. The bar's **Your mode** control mirrors your mode in the
  open World.
- The dashed **Simulate** panel on `/play` is prototype chrome, not design. It
  places (also right-click), breaks, undoes (Z), picks up, fills every slot,
  falls, dives, drowns, touches lava, sprints, waits and eats (G), and toggles
  the Game's `keep_inventory`. It prints the full state after each action.
- Survival states: placing spends one Item; an empty slot refuses to place;
  undoing a placement refunds the Item, or drops it at your feet when there is
  no room; undoing a removal needs the Item and is refused without it; Pickup
  into a full Inventory takes what fits and leaves the rest on the ground, with
  a HUD notice; a full backpack reads "Full".
- Illustrative numbers: 20 health, 20 hunger, 10 air, falls over 3 m hurt 1 per
  metre, lava 4 per second, regeneration at hunger 18 or more, 5-minute despawn
  (the engine's step-12 value), regeneration 0.25 health per second (the Game
  declares it). `Melon` is Terra's food Item: a placeable solid worth 6 hunger,
  eaten with G, generated on grass.

In play, routine success shows no message: the hotbar count, the slots and the
vitals already change. Pickup shows a feed at the bottom right (same Item
merges, rows fade after 3 s). Refusals and the respawn message use the engine's
existing top-right notice card (`menu_ui::notify`); a refused Pickup uses the
notice above the hotbar. The bottom toast stays for menus only. The Simulate
panel moved to the top left and shows the last action.

Three HUD and three death-screen variants were compared; the tiles and the
centred screen were chosen, and the others removed.

Resolved: Survival hides the Catalogue, as the prototype does; the earlier
"read-only reference" wording is superseded.

## Engine parity additions

Added for ticket 23 so every engine screen has a mockup to compare against. They
reuse the existing components and tokens.

- Key bindings: every engine action, a primary and an alternative binding (empty
  reads "Add binding"), search, Movement / Building / Interface tabs, a reset
  per changed action, and the "Binding already in use" dialog.
- Controller: the controller button table and its help paragraph.
- Display: SMAA, a 1000 FPS cap, the sync notice, the frame-pacing summary and
  the footnote. Accessibility: 175% text.
- Create World: the resolved seed with Copy, and the cost of each Voxel size.
  Worlds: "No Worlds yet" when the list is empty.
- Edit World: Copy seed, locked Mods and Biomes, "Mode changes take effect when
  the World next opens.", Show folder and the folder line.
- `/worlds/new/trust` (the Trust sheet) and `/opening` (Opening a World).
- Inventory: the Shape picker in the inspector.
- Quick layout: the placement status line and the key-hint footer.
- Simulate (prototype chrome) gains Starve, Die with items despawned, and an
  "Engine states" group: Hold remove (break progress), Place hint, Measure tool,
  Hold Fire (a hand outside the hotbar) and the four save-status states.

## Crafting, Stations, Containers and Doors (step 16)

Approved, and implemented in DESIGN.md step 16. Illustrates that step. Code is
in `crafting.js` and `crafting.css`. The Wood, Glass, Brick, Workbench, Chest
and Door Items and every Recipe are illustrative Terra content, not
declarations.

Every Recipe names where it is crafted: `station = "hand"` or a Station's tag.
The field is required, and `hand` is reserved, so no Station may declare it.

|                  | Hand Recipe                                      | Station Recipe                                   |
| ---------------- | ------------------------------------------------ | ------------------------------------------------ |
| Example (mock)   | Workbench, Brick                                 | Chest, Door, Lamp                                |
| Declared as      | `station = "hand"`                               | `station = "workbench"`                          |
| Block needed     | None: craftable anywhere, any time               | A Workbench placed in the World                  |
| Opened by        | I, then the Crafting tab (`/inventory/crafting`) | Aim at the Workbench and press G (`/station`)    |
| Where you can be | Anywhere                                         | Within reach of it; walking away closes the pane |
| Lists            | Hand Recipes only                                | That Station's Recipes only                      |

Crafting works the same in both panes:

- Inputs come from the Inventory only, never from an open Container; output goes
  to the Inventory, and what does not fit drops at your feet with a notice.
- One craft makes at most one output Stack. It is instant: no time, fuel or
  progress. It is not an Edit, so undo (Z) does not reverse it.
- A Recipe you cannot afford is dimmed and its missing inputs are tinted. Click
  selects; the footer shows what you have against what it needs. Craft 1, or
  Craft N for as many as you can afford. Double-click crafts one; Shift-click
  crafts N.
- In Creative the Crafting tab sits beside the Catalogue; in Survival the side
  pane is Crafting alone.

- `/container`: Use on a Chest opens its 27 slots beside the Inventory.
  Click-to-move, drag and drop and Shift-click quick transfer cross between the
  Chest and the Inventory; Take all and Sort act on the Chest.
- `/play`: aimed at a Usable Voxel, a prompt under the reticle names what Use
  (G) would do: Open or Close a Door, Open Chest, Use Workbench. Out of reach,
  it says so before the press. Aimed at one, G uses it instead of eating.
- Refusals use the notice card: "Empty the Chest first." when breaking a Chest
  that holds Stacks, "You are standing there." when closing a Door on yourself,
  "Out of reach of the Chest." when walking away closes it.
- The **Use on Voxels** group in the Simulate panel aims at each kind, steps out
  of reach, stands in a doorway and breaks the Chest. The dashed "walk out of
  reach" button in a Station or Container pane is prototype chrome too.

## Block gallery

`/blocks` previews every Material each demo Game declares as a textured block,
drawn from the Game's own textures and grouped by Game, so a look can be judged
before it ships. It shows each Material's cube and its top, side and bottom
faces, every placeable Shape in a chosen Material, the Door closed and open
beside a 1.8 m Player silhouette, and the Gate the same in a fence run, at 1,
0.5 or 0.25 m Voxels. Code is in `blocks.js` and `blocks.css`.

The textures under `blocks/` are generated; do not edit them by hand. After
changing a Game's textures, regenerate them from the repository root:

```sh
scripts/build-guests && cargo run -p tesserae-mods --example export-blocks
```

The example loads each built Game component through the Mod loader and writes
each of its own Materials' faces as PNG under `blocks/<game>/`, plus
`blocks/index.json`, which lists the Games, the Materials, their render class
and Use, and Terra's Shapes' boxes. Lighting in the gallery is illustrative:
sides are darkened by a fixed amount, and a translucent block shows only its
three near faces.

## Plants and flat sprites (step 18, proposed, awaiting approval)

`/plants` shows the Client's look for DESIGN.md step 18: a Seed, a sapling and
produce as flat sprites (one upright textured quad) in the hotbar, Inventory
grid, item details, Crafting and the hand, beside a solid Material's cube; a
Dropped item as an upright turning sprite beside a dropped cube; the placement
ghost of a `cross` Plant and of a Layout of Seeds; one crop's four Stages as
crossed quads over farmland, an apple tree and a vine on a wall as one flat
quad; and a Breaking fruit panel: a ripe apple on a branch lobe, the break (a
leaf left and the apple dropping) and a new unripe apple on the tree's other
lobe later, since harvest is breaking and Use harvests nothing. Code is in
`plants.js` and `plants.css`. The sprites are drawn in the page from small pixel
grids and are throwaway; the engine's Stage art comes from
`scripts/generate-mod-art`. Reach it from the **Jump to mockup screen** picker
("Plants (step 18)").

## Vegetation (step 18b, proposed, awaiting approval)

`/vegetation` extends the step 18 look to every Biome of every Game: ten tree
species (oak, birch, snowy pine, palm with flat fronds and 3D coconuts, jungle
and swamp trees with hanging vines, and apple, orange and cherry with ripe and
unripe 3D voxel fruit), four crops as four-Stage crossed-quad strips, ground and
water plants (tall grass, flowers, mushrooms, cane, a boxed cactus, kelp, a
pad), a vine curtain and a vine-covered ruin wall, jungle and swamp scenes, the
shared plant library (`flora`, `crops`, `aquatic`), a Game by Biome matrix of
what each Biome grows (eight to twelve species each, new jungle, swamp and
savanna Biomes tagged), and a legend. Code is in `vegetation.js` and
`vegetation.css`, reusing `scene()` and `apple3d` from `plants.js`. Reach it
from the picker ("Vegetation (step 18b)").

Step 18c adds two sections. **Branching trees** (`branching.js`) redraws every
tree as an isometric voxel scene with forking leaders, limbs and leaf lobes at
the tips, a before and after oak, and a label of each tree's branching in
metres. **Density and spacing** (`density.js`) is a 48 m plan view per Biome
type at one scale, with grove clumping from a low-frequency field, and the Biome
matrix cells carry a dense, moderate or sparse tag with the main tree's spacing.

Step 19 adds `/map`: the Map, a centred window over the live scene, with fog of
war, Biome tint and height shading, 2 to 16 m per pixel zoom, drag to pan, and
Waypoints (a Marker kind and a name; the death marker is automatic). The side
panel switches between Waypoints (the list) and Explore (area and legend). The
icon toolbar in the view's top-right corner (zoom, centre, add Waypoint, close;
each with a tooltip) holds the controls, and its add Waypoint button arms add
mode: click explored ground to open a small popover (Name, Marker kind, Cancel
and Add; Enter adds, Esc cancels), or use "At my position" in the hint pill.
Clicking a Waypoint on the map or in the list opens the same popover to edit or
remove it, and the death marker's is read-only. The gameplay HUD gains the
Compass and a minimap, both off by default; both are Display settings and toggle
in play with `B` and `N` (the minimap carries the Biome name and the coordinates
in a strip inside its face), with no toast. Press `M` to open or close the Map,
and Left and Right in play to turn the heading. `H` toggles the placement ghost
(Behavior > Placement ghost; only the setting, the key and the toast "Placement
ghost on" are mocked), and `O` takes the next tool (Cycle tool, "Take tool" in
Key bindings). The Simulate panel's Map policy checkbox, "Game forbids the Map",
shows the engine's state: the Map, Compass and minimap keys do nothing, the
Compass and minimap are hidden, the Menu has no Map button, and the switches and
bindings stay in Settings marked "Not available in this World." The terrain and
the explored route are drawn from noise here, not from the engine.

## Structures and the Place Tool (step 20, proposed, awaiting approval)

Illustrates step 20; ticket 01 of `.scratch/2026-11-15-phase-20-structures`.
Code is in `structures.js`, `structure-materials.js` and `structures.css`,
reusing the Layout workspace. Each Game has fifteen Templates (Terra, Tidewater,
Ember, Lumen, Meadow): ten Settlement buildings (homes, an inn, a warehouse, a
blacksmith, a bakery, a market stall, a barn and a well) and five wilderness
Structures. The panel's example Game switch shows each set. The stage switches
between Outside and Inside, drawn with the textures each Game exports, and
Placing, the in-game ghost; Inside lifts the roof and near walls and picks a
floor (Cellar, Ground, Upper). The smithy's anvil and forge and the bakery's
oven are the Game's own Stations.

The builders here are the Templates' source: `node mockup/export-templates.mjs`
writes each Game's cells to `mockup/templates/<game>.json` and to
`games/<game>/src/templates.rs`, which declares them, and a test checks the
declared cells against the JSON. Run it after changing a builder or a style;
`--check` fails if either output is out of date. Reach the screen at
`/structures`, or hold the tool from Simulate (Engine states, "Place tool") on
`/play`.

Each building kind has its own shape: a steep thatched cottage, a jettied
half-timbered family house, an L-shaped farmhouse with a porch, an inn with a
hipped roof, a long warehouse, a lean-to smithy with a forge chimney, a brick
bakery with its oven at the back, a striped market stall and a two-pitch barn.
Their Materials differ per building and per Game: each Game declares about
sixteen building Materials (planks, logs, plaster, cobble, ashlar, tiles,
thatch, slate, shingles, cloth) and its anvil, forge and oven, and
`structure-materials.js` draws them from the Block gallery's exported textures.
Each Game also declares its own door, chest, workbench, glass and lamp. Every
Game maps Terra's choices to its own Materials, so a Meadow farmhouse is birch,
fieldstone and moss shingles where Terra's is spruce, cobblestone and shingles.

The bridges each have their own build: Terra's stone bridge humps over a low
brick-ringed arch between parapets with lamps at the ends; Meadow's footbridge
steps up onto log trestles with posts and plank rails; Tidewater's rope bridge
sags between two raised log landings with rope rails and lamp posts. The preview
runs a stream under every column a bridge spans in the open.

- A Tool, not an Item: it takes a hand slot beside the hotbar. Use (G) opens the
  Template list, R turns the Structure a quarter, and Place (right mouse) lays
  the whole Structure or nothing. Z removes it in one step.
- One panel for the Tool, docked right while it is in hand: full size to pick a
  Template (`/place`, K from play), compact while aiming in play with the
  Template, its facing, size, Voxel count, outcome and K Edit, Esc Exit, RMB
  Place, but no buttons: the cursor is grabbed, so keys and right mouse do those
  jobs. Building a Structure unselects the Template and reopens the full panel.
  Quick layout's panel works the same way with L. The list window
  (`/structures`) keeps its Place here and Put the Tool away buttons.
- The ghost tints each cell by what placing it does: free, replaces ground,
  replaces water, or blocked. The Voxel tallies are for this World's Voxel size;
  a Template is authored on a 1.0 m grid and sampled to it.
- Air cells that carve ground or water show as outlines, so a cellar reads as
  cut into the ground. Keep cells are not drawn.
- Refusals use the existing top-right notice card: "The place Tool is Creative
  only.", "Out of reach." (only the anchor must be in reach), "You are standing
  inside it." and "Waiting for Chunks to load…", which then places or refuses.
- The panel's example aim (Level, Hillside, Shore; In reach, Too far, Inside,
  Loading) is prototype chrome: in the game the aim decides these. Worldgen's
  level rule does not apply to a Player's placement.
