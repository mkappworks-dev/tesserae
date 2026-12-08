# 04: HDR with nothing changed on screen

Status: done
Blocked by: 02, 03

Spec: [Look overhaul](../spec.md), HDR.

## What to build

The World camera renders HDR, and the picture is unchanged.

- **Measure first.** `Hdr` alone on `flight` at every preset. If Low misses +0.3
  ms, Low stays LDR (keeping the fog constant, no bloom) and the user is told
  before going on.
- **Pre-compensation.** The tonemapper inverted on the CPU for what skips it
  today, the zenith colour and the stars, and exactly for the fog and horizon
  colour that `TONEMAP_DARKENING_SRGB` lifts today; re-done each time the Sky
  state changes them. A colour it cannot reach clamps to the nearest it can, and
  is reported. The sun and moon discs (above white on purpose), the clouds (lit
  in radiance) and water's body colour are not compensated.
- **The fog.** `TONEMAP_DARKENING_SRGB` and its lift go; the horizon colour is
  the fog colour.
- **The hand camera** stays LDR: clears to transparent, its own textures,
  tonemapped in its shader, blended over the World. The anti-aliasing code drops
  its matching of the hand's MSAA.

## Acceptance criteria

- [x] A test: for every sky, fog and star colour Terra's Biomes and Day curve
      author, tonemapping the compensated colour returns the authored one within
      1/255, or the nearest reachable colour.
- [x] Captures from ticket 01's Eyes at noon, dawn, dusk and night, and the
      colour spec's set, match the commit before this ticket within a
      just-noticeable difference; shown to the user.
- [x] The lake and coast captures re-approved: water's sky reflection now reads
      the compensated zenith.
- [x] No edge where the fogged terrain meets the sky, by day and night.
- [x] The held item looks as before, in first person, with SMAA and with MSAA.
- [x] HDR's cost on `flight` per preset in Comments.

## Comments

- 2026-11-30, measured first: `Hdr` alone on `flight`, release `profiling`,
  1920 x 1080 offscreen, noon, three interleaved rounds per series, load 8-9
  from other sessions. Frame times moved within noise both ways, so the GPU
  series decides. GPU frame p50, median of rounds, off / on:

  | Preset | HDR off | HDR on  | Cost     | Budget  |
  | ------ | ------- | ------- | -------- | ------- |
  | Low    | 4.67 ms | 4.68 ms | +0.01 ms | +0.3 ms |
  | Medium | 5.50 ms | 5.69 ms | +0.19 ms | +1 ms   |
  | High   | 5.84 ms | 5.97 ms | +0.13 ms | +2 ms   |

  Every preset affords it, so HDR is on at all three and Low keeps the full
  grade. `TESSERAE_DIAG_LDR` (`--switches ldr`) turns it off in a `profiling`
  build.

- `render::tonemap::Tonemapper` is TonyMcMapface on the CPU, read from the
  LUT Bevy draws with (Bevy keeps it in the main world), and inverted by
  Gauss-Newton. It exists only under HDR. Pre-compensated: the sky's zenith
  and water's copy of it; the stars, by a per-channel `star_gain` (the
  tonemapper's secant over the zenith), since they add in screen colour; the
  underwater clear and fog colours, replacing `TONEMAP_DARKENING_SRGB` and
  `fog_toward`, which are gone. The air's fog and the sky's horizon go through
  the tonemapper in both modes and are left alone; the sun, moon and clouds
  too. A colour out of reach is clamped to the nearest and warned once.
- Test: all 1,056 of Terra's sky colours (every Biome's pair over the Day
  curve in quarter hours) come back through the tonemapper within 0.5/255,
  none out of reach; a faint star over each comes back within 1/255.
- The hand camera stays LDR: over an HDR World it clears to transparent and
  is alpha-blended over the World's output. Its MSAA still follows the
  setting: no longer needed for shared textures, kept so the held item keeps
  the edges it had under MSAA.
- Captures before (the commit before this ticket) and after, in
  `/tmp/tesserae-look-review/04/`, with CIELAB ΔE per view: land views and
  the held item (SMAA and MSAA) mean ΔE 0.1-0.4, under 3% of pixels past 2.3;
  the only differences are water and hairlines on cloud edges, where the sky
  now mixes before tonemapping. No edge where the terrain meets the sky by
  day or night. Water reflects the compensated zenith, bluer than before; the
  user re-approved the lake and coast.
- Also fixed: a clippy `type_complexity` error in ticket 03's settings page.
