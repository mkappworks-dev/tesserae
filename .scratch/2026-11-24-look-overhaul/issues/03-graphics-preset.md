# 03: The Graphics preset

Status: ready-for-agent
Blocked by: 01

Spec: [Look overhaul](../spec.md), Settled in the grilling rounds.

## What to build

A Player preference choosing which effects draw, apart from Distance.

- **Mockup first.** A Graphics row beside Distance in `mockup/`: Low, Medium,
  High, Custom; Custom shows a toggle each for Bloom, Sway, Ambient occlusion
  and Light shafts. The user approves it before the Client changes.
- **The preference.** `Preferences` gains the preset and Custom's toggles; a
  profile saved before it reads as Medium. The preset resolves to the effects
  table in the spec.
- **SSAO moves** from the Distance preset (`client/ambient_occlusion.rs`) to the
  Graphics preset: off on Low, Low on Medium, Medium on High. MSAA still turns
  it off.
- Effects not built yet resolve but draw nothing until their ticket.

## Acceptance criteria

- [ ] The mockup approved by the user.
- [ ] Tests: each preset resolves to the spec's table; Custom keeps its toggles
      across preset changes; an old profile reads as Medium; MSAA turns SSAO
      off.
- [ ] SSAO follows the Graphics preset and no longer the Distance preset.
