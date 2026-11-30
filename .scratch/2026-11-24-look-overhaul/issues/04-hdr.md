# 04: HDR with nothing changed on screen

Status: ready-for-agent
Blocked by: 02, 03

Spec: [Look overhaul](../spec.md), HDR.

## What to build

The World camera renders HDR, and the picture is unchanged.

- **Measure first.** `Hdr` alone on `flight` at every preset. If Low misses +0.3
  ms, Low stays LDR (keeping the fog constant, no bloom) and the user is told
  before going on.
- **Pre-compensation.** The tonemapper inverted on the CPU for the authored
  unlit colours meant as seen: the sky's zenith and horizon (fog) colours, the
  moon disc, the stars and the clouds, re-done each time the Sky state changes
  them. The sun's core stays above white.
- **The fog.** `TONEMAP_DARKENING_SRGB` and its lift go; the horizon colour is
  the fog colour.
- **The hand camera** stays LDR: clears to transparent, its own textures,
  tonemapped in its shader, blended over the World. The anti-aliasing code drops
  its matching of the hand's MSAA.

## Acceptance criteria

- [ ] A test: for colours sampled across the gamut, tonemapping the compensated
      colour returns the authored one within 1/255.
- [ ] Captures from ticket 01's Eyes, the colour spec's set and the day and
      night spec's dawn, noon, dusk and night views match before within a
      just-noticeable difference; shown to the user.
- [ ] No edge where the fogged terrain meets the sky, by day and night.
- [ ] The held item looks as before, in first person, with SMAA and with MSAA.
- [ ] HDR's cost on `flight` per preset in Comments.
