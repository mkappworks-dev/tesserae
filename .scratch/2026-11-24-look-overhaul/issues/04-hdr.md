# 04: HDR with nothing changed on screen

Status: ready-for-agent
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

- [ ] A test: for every sky, fog and star colour Terra's Biomes and Day curve
      author, tonemapping the compensated colour returns the authored one within
      1/255, or the nearest reachable colour.
- [ ] Captures from ticket 01's Eyes at noon, dawn, dusk and night, and the
      colour spec's set, match the commit before this ticket within a
      just-noticeable difference; shown to the user.
- [ ] The lake and coast captures re-approved: water's sky reflection now reads
      the compensated zenith.
- [ ] No edge where the fogged terrain meets the sky, by day and night.
- [ ] The held item looks as before, in first person, with SMAA and with MSAA.
- [ ] HDR's cost on `flight` per preset in Comments.
