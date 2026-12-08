# Look overhaul

Status: done (2026-12-08): every ticket is done (9). Terra's Look was changed from E to F after play; see ticket 05.

Source: branch `feat/look-overhaul`, on `main` at `bce1c88a`, after the colour
(#75), day and night (#77) and water (#78) work merged. Decisions settled in
five grilling rounds from 2026-11-24 to 2026-11-30 (Q1 to Q39 below). Tickets:
[issues/](issues/).

## Problem Statement

Asked on 2026-11-23: would the picture look like the popular community shader
packs for block-based voxel games? No. The colour spec gave Terra a natural,
calm base: the palette, light balance, a near haze, tile variation, screen-space
AO and tree variety. The packs add a cinematic layer on top of a base like that,
and Tesserae has none of it.

Reported on 2026-11-30: past level 0 the near horizon reads hazy and foggy,
close by and not only at the far reach.

Read from Bevy 0.20.1 source and our own:

- **The cameras are not HDR.** Bevy then tonemaps inside each material's shader
  and skips a separate pass, so of `ColorGrading` only global exposure and
  post-saturation apply. Bloom, the shadows, midtones and highlights grade,
  white balance and hue all need `Hdr`.
- **`Hdr` is always `Rgba16Float`**, 8 bytes a pixel against today's 4, on both
  main textures, and adds one full-screen tonemap pass. The packs keep HDR at 4
  bytes in an 11/11/10 float buffer; Bevy has no such option.
- **The sky and fog assume LDR.** `sky.wesl` shows its zenith untonemapped, as
  authored, and its horizon through the tonemapper so it meets the fogged
  terrain; `TONEMAP_DARKENING_SRGB` in `render/fog.rs` exists because the fog is
  tonemapped and the clear colour is not. Under `Hdr` one pass tonemaps every
  pixel, sky included: the constant falls to zero, and every authored sky colour
  comes out darker and greyer than authored.
- **The hand camera shares the World camera's textures.** Bevy shares main
  textures between cameras on one target when their format matches. If both were
  HDR, the hand camera would load the already tonemapped World and tonemap it
  again, and the HUD with it at 100% render scale.
- **Nothing sways.** Plants, grass and crops stand rigid. Cross quads are one
  cell each and can move per vertex; leaf cubes and water tops are
  greedy-merged, so moving their corners would shear whole quads and open cracks
  at T-junctions. `transform_vertex` is shared by the colour, depth and shadow
  passes, so a displacement written there reaches all three.
- **No light shafts.** Bevy's `VolumetricFog` raymarches the shadow map, as the
  packs do, at 64 steps and full resolution by default. Our cascades end at 150
  m and only level 0 casts.
- **Cost and distance are one setting.** SSAO's quality follows the Distance
  preset (`client/ambient_occlusion.rs`); there is no setting for which effects
  draw.
- **The Look pack is planned as shader code.** DESIGN.md's "Look packs" section,
  architecture.md and ADR-0005 describe a Mod shipping WGSL. Step 9's API is not
  started, and nothing loads a pack.
- **The near horizon** has three causes that stack past level 0 (Terra's view
  distance, 160 m, under every curve), not yet told apart on captures: the near
  haze (`HAZE`) is 12% in blue and 7% in red at 200 m and nears its 20% ceiling
  from about 600 m, blue first, a flat wash from there on; shadows end at 150 m,
  so terrain past them is lit flat; and the reach fog adds about 8% at 1 km and
  28% at 2 km at the default 6 km reach.

## Solution

A cinematic layer, ranked by what it does for the picture against its cost, each
measured on `flight` and switched by a new Graphics preset:

1. **Fixtures and a baseline.**
2. **The near horizon:** told apart on captures, then fixed, before anything is
   graded on top of it.
3. **The Graphics preset:** Low, Medium, High or Custom, beside Distance. SSAO
   moves onto it.
4. **HDR:** the World camera renders HDR; authored sky and fog colours are
   pre-compensated through the tonemapper so turning HDR on changes nothing on
   screen; the hand camera stays LDR over it.
5. **The Look:** a Game declares its grade, exposure, bloom and effect strengths
   as data, with Bevy's full colour grade.
6. **Bloom:** Bevy's threshold-free bloom at a low blend; the sun, water's glint
   and emissive Materials glow.
7. **Sway:** cross plants lean with the World's Wind.
8. **Light shafts:** on High only, if they fit the budget.
9. **Wrap-up:** two ADRs, the docs, and a budget run at every preset.

Clouds, the sun and moon and their movement belong to the day and night cycle;
water's surface belongs to the water look. Both have merged; this spec builds on
them.

## User Stories

1. As a player, I want the near horizon to read clearly past the full-detail
   ring, so that hills a few hundred metres off do not look misted.
2. As a player, I want bright things (the sun, glinting water, lava, a lamp at
   night) to glow softly, so that light reads as light.
3. As a player, I want grass, flowers and crops to sway in the wind, so that the
   World feels alive.
4. As a player, I want plants to lean the same way as the sea's waves, so that
   the World has one wind.
5. As a player, I want a plant under a roof to stand still, so that indoors
   reads as sheltered.
6. As a player who turns on Reduced motion, I want plants to stop swaying, so
   that the screen does not move under me.
7. As a player, I want shafts of sunlight through leaves and gaps, so that a
   forest at a low sun looks deep.
8. As a player, I want the picture graded gently, so that it looks filmic
   without undoing the calm palette.
9. As a player on a weaker machine, I want a Low preset that costs almost
   nothing, so that my frame rate holds.
10. As a player, I want to choose effect cost apart from view distance, so that
    I can see far with few effects or near with many.
11. As a player choosing Custom, I want a toggle for each effect, so that I can
    drop the one my machine cannot afford.
12. As a player, I want the held item to look the same with HDR as without, so
    that nothing in my hand changes colour.
13. As a Game author, I want to declare my Game's Look as data, so that my Game
    has its own default picture.
14. As a Game author declaring no Look, I want a neutral one, so that my Game
    looks as authored.
15. As a Game author, I want sky and fog colours to stay what is seen, so that
    the colours I chose are the colours on screen under any tonemapper.
16. As a Mod author, I want to mark a plant as swaying in its appearance, so
    that my plants move like the Game's.
17. As a future Look pack author, I want a Look to be plain data, so that a pack
    can replace it without engine code.
18. As a developer, I want each effect measured alone on `flight`, so that its
    cost is known before it lands.
19. As a developer, I want sway's clock to repeat exactly at Bevy's hourly time
    wrap, so that plants never jump.
20. As a reviewer, I want each look change shown as captures, and motion as
    recordings, before and after, so that I approve looks, not code.

## Implementation Decisions

### Settled in the grilling rounds

- **Look and Graphics preset are separate (Q1, Q6).** The Look holds artistic
  values and belongs to the Game; the Graphics preset holds cost and belongs to
  the Player. A lighter look for weaker machines is the Low preset, not a second
  Look.
- **Three layers of Look (Q2, Q24, Q31).** The engine's neutral Look, replaced
  by the Game's declared Look, replaced on one Client by a Look pack. The Game's
  Look travels with its Declaration, so in multiplayer every Client sees it by
  default.
- **Look packs are data (Q23, Q24).** A Look pack is a resource a Player
  installs on their own Client; it is never in a World's Mod set, never changes
  what the World is, and carries no shader code. Games declare per-Material
  effect traits (Sway now) as data that the engine's one `transform_vertex`
  runs. Player shader code waits until after 1.0, if ever. Loading Look packs
  stays in step 9; this spec builds the Look they will replace.
- **Restraint (Q3).** A filmic curve, a low bloom blend, soft shafts. The grade
  does not undo the colour spec's palette.
- **Scope (Q4, Q22, Q34).** The near horizon, HDR and the grade, bloom, Sway,
  light shafts. Clouds are the day and night spec's; water is the water spec's.
  Swaying leaves is its own spec.
- **Budget (Q5).** GPU frame on the M5 at 1080p offscreen on `flight`, against
  `main`'s median: High within +2 ms, Medium within +1 ms, Low within +0.3 ms.
  Each effect measured alone with the interleaved method.
- **Time of day is not ours (Q17).** One daytime Look with manual exposure. The
  grade and exposure are values a later change to the Day curve may drive; auto
  exposure is out.
- **HDR at every preset (Q7)**, unless ticket 04's measurement says Low cannot
  afford it; Low alone then stays LDR, keeps the fog constant and draws no
  bloom.
- **HDR alone changes nothing (Q8, Q30, Q38).** The sky is composed in screen
  colour, so what skips the tonemapper today is pre-compensated through it: the
  zenith colour and the stars. The fog and horizon colour, lifted today by
  `TONEMAP_DARKENING_SRGB` to make up for the tonemapper's darkening, is
  compensated exactly instead. The sun and moon discs are above white on purpose
  and keep going through the tonemapper; the clouds are lit in radiance and
  tonemapped like terrain; Material textures are albedo; water's body colour
  comes from absorption: none of these is compensated. Water's sky reflection
  reads the compensated zenith, so it matches the sky where it greyed a little
  before. A colour the tonemapper cannot reach is clamped to the nearest it can
  and reported. The "after HDR" captures match the commit before HDR within a
  just-noticeable difference.
- **The tonemapper stays TonyMcMapface (Q9)**, as the colour spec left it. The
  packs' own curves are not ported.
- **Bloom (Q10, Q29).** Bevy's `Bloom::NATURAL`: threshold-free and
  energy-conserving, as the packs do it. Intensity starts at NATURAL's 0.15 and
  is tuned on captures; the packs' 0.12 to 0.2 is a blend factor on another
  scale. Under HDR the sun's core, water's glint and lava, lamps and torches
  exceed white, so they glow; block light still skips exposure.
- **Sway (Q11, Q12, Q28, Q18).** Cross quads only: the one Plane plant,
  `flora:vine`, climbs a wall and has no free top. A closed per-Material field,
  `sway: none | rooted`, on `appearance` in contract line 0.3, extended in
  place, and in the data-only TOML. The plant leans along the World's Wind,
  scaled by its strength, and calms with low sky light. Reduced motion stills
  it.
- **No TAA (Q16).** Chunks write no motion vectors, and our gradient sampling
  ignores `MipBias`. Every effect is tuned clean under SMAA or MSAA.
- **The Graphics preset (Q25, Q26).** One Graphics row beside Distance; Custom
  shows a toggle per effect. The mockup lands first and is approved.

  |              | Low | Medium (default) | High   |
  | ------------ | --- | ---------------- | ------ |
  | Grade        | on  | on               | on     |
  | Bloom        | off | on               | on     |
  | Sway         | off | on               | on     |
  | SSAO         | off | Low              | Medium |
  | Light shafts | off | off              | on     |

  Shadows stay outside it, as today. MSAA still turns SSAO off. If Low stays LDR
  (Q7), its grade is global exposure and post-saturation only.

- **The hand camera stays LDR (Q27, Q39).** It clears to transparent, has its
  own textures by the format mismatch, tonemaps in its shader and alpha-blends
  over the World: one 8-bit texture pair and one full-screen blend. Being LDR,
  the held item takes only the Look's global exposure and post-saturation, not
  the sectional grade; accepted while the grade is gentle. If a held block
  visibly differs from the same block in the World, the hand renders to its own
  HDR image, graded and composited, instead.
- **The grade (Q32).** Bevy's full `ColorGrading` as data: global exposure,
  temperature, tint, hue and post-saturation; per shadows, midtones and
  highlights, saturation, contrast, gamma, gain and lift. No LUTs. Terra starts
  neutral; its values are set on captures.
- **Two ADRs (Q33).** "Look packs are data, not shader code" (Look, Graphics
  preset, pack ownership), superseding DESIGN.md's "Look packs" section,
  architecture.md's description and ADR-0005's line that Look packs are Mods.
  "Display-referred colours are pre-compensated through the tonemapper".
- **Order (Q35).** The tickets below, in order.
- **A mood board before code (Q36).** The user marks reference stills (the
  packs' own screenshots and landscape photographs) as liked, partly liked or
  not; the marks become the Look targets below, and ticket 05 is judged against
  them. The stills stay in `/tmp` and are never committed.
- **Chosen from candidates, tuned live (Q37).** After HDR, three or four
  candidate Looks built from the targets are captured side by side from ticket
  01's Eyes; the user picks one and adjusts it live, and those values become
  Terra's Look. Bloom and shafts are chosen the same way; Sway on recordings.

### Look targets

From the user's marks and notes on 2026-12-01 on twenty stills (twelve pack
screenshots, eight landscape photographs), read back to the user and confirmed:

- **Saturation:** vivid greens, but natural; a moderate lift, not a punchy one.
- **Contrast and shadows:** dark where things meet, from AO and contact
  shadows, while shadows keep their detail: more midtone contrast, no crushed
  blacks, no lifted pastel shadows.
- **Distance:** the near ground crisp and far ridges fading softly blue, as
  ticket 02 left it.
- **Light:** bright and lively; dull, flat light was marked down.
- **Warmth:** slightly warm; never an orange or golden wash over everything.
- **Pastel:** a pastel sky is fine; no pink or lilac grade on the land.
- **Bloom:** some glow round the sun and bright things, smaller and softer
  than a big sun bloom.
- **Light shafts:** between trunks and through gaps, from subtle to strong
  beams, but with no mist or fog round them: every still marked down for fog
  or haze had it as the fault.
- **Fog and haze:** none added. The one mist liked lies low between jungle
  crowns; fog that greys or hides the distance is out.

### The near horizon

- Captures at ground level toward the near horizon in three Biomes, each with
  one cause switched off: the reach fog by the existing
  `TESSERAE_FOG_OPACITY=0`; the near haze by a new `dev`-only switch; and, for
  the light, the existing `TESSERAE_DIAG_NO_SHADOWS` in a `profiling` build, the
  inverse test: if the near ground reads as misty unshadowed, flat light is the
  cause. The user picks the cause before any fix.
- Candidate fixes, chosen on those captures: a lower `HAZE.most` or one that
  arrives farther out; sun shading on coarse levels in place of the missing
  shadows; a gentler reach fog. `fog.rs`'s haze tests are edited with the
  reason, as they ask.

### HDR

- `Hdr` on the World camera. The tonemap pass, not the shader, tonemaps every
  pixel; `TONEMAP_IN_SHADER` falls away for the World and the sky.
- Pre-compensation inverts the tonemapper on the CPU for the handful of colour
  uniforms that change with the Sky state, each time they change, not per pixel.
  The sky's gradient mixes in radiance before tonemapping; any change in its
  shape is judged on captures.
- `TONEMAP_DARKENING_SRGB` and `fog_toward`'s lift go; the fog colour equals the
  sky's horizon colour, which comes out as the sky.
- The hand camera as above. The anti-aliasing code no longer needs the hand's
  MSAA to match the World's.

### The Look

- One `look` record in the `0.3` Declaration, and a `[look]` table for data-only
  Games: the grade, exposure, bloom intensity, Sway strength, shaft strength.
  Every field is optional; the engine's neutral value fills the rest. Bounds are
  validated like `appearance`.
- A Look declared by a Mod that is not the World's Game is refused, naming the
  Mod.
- The Server publishes the resolved Look with the Declaration; the Client
  applies it to the World camera's `ColorGrading`, `Bloom` and the effect
  uniforms. A Look pack later replaces the same record on one Client.
- For tuning, a `dev`-only `TESSERAE_LOOK=<file>` points the Client at a TOML
  file shaped like the `[look]` table, which it re-reads when the file changes
  and applies over the Game's Look. Terra is a guest-code Game, so its own
  Declaration does not reload; this file stands in for it, and for a Look pack.

### Sway

- The Client fills a per-slot Sway table (one row a Material slot) from the
  published appearance, as the water look's table is filled; no face-word bit,
  since bits 30 and 31 are taken.
- In `transform_vertex`, a rooted cross vertex at the top of its cell moves
  horizontally along the Wind; its base does not. The displacement reaches the
  colour, depth and shadow passes alike.
- Every frequency is a whole multiple of 2π/3600 s, so Sway repeats exactly at
  Bevy's hourly time wrap. A per-cell phase from position in metres keeps
  neighbours apart. Amplitude scales with the Wind's strength and with the
  vertex's sky light.
- Reduced motion and the Graphics preset's Sway toggle set the amplitude to
  zero.

### Light shafts

- Bevy's `VolumetricFog` on the World camera, `VolumetricLight` on the sun, and
  a `FogVolume` kept 150 m round the Eye (Bevy draws volumetric fog only inside
  one), on High. Its ambient term is 0, not Bevy's 0.1, and its density low, so
  it adds shafts and not a grey haze of its own. `step_count` from 64 down to
  about 16, tuned on captures against banding. A custom half-resolution pass
  only if it misses the budget.
- Shafts end where level 0's cascades end (150 m); they are a near effect. Their
  strength fades as the sun nears the horizon and is zero at night.

## Testing Decisions

A good test checks what a setting or Declaration resolves to, not how it is
drawn. Looks are judged on captures.

- **The Graphics preset**: each preset resolves to the table above; Custom keeps
  its toggles across preset changes; MSAA turns SSAO off; a profile saved before
  it reads as Medium.
- **The Look**: a data Look decodes to what a component returns; bad values and
  a Look from a non-Game Mod are refused naming the Mod and field; with none
  declared the neutral Look applies.
- **Pre-compensation**: for every sky, fog and star colour Terra's Biomes and
  Day curve author, the tonemapper applied to the compensated colour returns the
  authored one within 1/255; an unreachable colour clamps to the nearest
  reachable one.
- **Sway**: every frequency is a whole multiple of 2π/3600 s; a Material with
  `sway: none` draws exactly as before; the field round-trips through the
  data-only TOML.
- **Captures**, `TESSERAE_SCREENSHOT_OFFSCREEN=1`, with `TESSERAE_TIME_OF_DAY`
  pinned, from fixed Eyes off whole metres, before and after every look ticket;
  motion as short recordings from fixed Eyes. One `/tmp` folder, never
  committed, deleted after review.
- **Budget**: `scripts/profile-frames`, release `profiling` builds, interleaved
  rounds on a quiet host, mirrored order, against `main`. Each effect alone,
  then every preset at ticket 09.
- Demo Game tests run on Terra only.

## Out of Scope

- Loading Look packs, and Player shader code (step 9, and after 1.0).
- Swaying leaves, which needs their faces unmerged near the Eye.
- Clouds, the sun and moon, the Day curve and auto exposure (day and night).
- Water's surface, reflections and waves (water look).
- TAA, motion blur and depth of field.
- Screen-space reflections of terrain: Bevy's needs deferred rendering.
- A physically based atmosphere.
- LUT grading.

## Further Notes

- Findings from the research, in our own words:
  - The packs keep the scene in a 4-byte float buffer and run one final pass:
    bloom, then their own tonemap curve, then saturation. Exposure is fixed by
    default.
  - Their bloom has no threshold: several blurred mip levels summed and blended
    into the scene at about 0.12 to 0.2, on in every profile.
  - Their sway is vertex animation in the terrain and shadow programs, keyed by
    a block class, moving only the top vertices, with noise or summed sines of
    position and time, damped indoors by sky light.
  - Their light shafts raymarch the shadow map with 7 to 10 dithered samples and
    are off in low profiles.
- The measured `flight` median is 5.6 ms on the M5 at 1080p offscreen (water
  spec).
