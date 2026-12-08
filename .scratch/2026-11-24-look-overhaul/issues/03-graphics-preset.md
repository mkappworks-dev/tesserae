# 03: The Graphics preset

Status: done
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

- [x] The mockup approved by the user.
- [x] Tests: each preset resolves to the spec's table; Custom keeps its toggles
      across preset changes; an old profile reads as Medium; MSAA turns SSAO
      off.
- [x] SSAO follows the Graphics preset and no longer the Distance preset.

## Comments

- 2026-11-30: the mockup approved by the user as shown. The Distance tab is
  renamed Graphics (`/settings/distance` still opens it) and holds the Graphics
  preset over the Distance preset. The four effect toggles show what the preset
  draws and change only under Custom, which keeps its own, as Distance's sliders
  do. Ambient occlusion moves there from Display.
- The user chose to read an old profile as Medium, as the spec says, AO on at
  Low quality: a saved `ambient_occlusion: false` cannot tell a choice from the
  default most players have, and reading it as Custom would put them on Custom
  without their choosing it.
- `client::graphics` holds `Graphics` (preset and Custom's `Effects`) and
  `drawn`, which resolves the preset, a `dev`/`profiling` `TESSERAE_GRAPHICS`
  switch and the anti-aliasing into what draws. SSAO reads it; Custom's AO is
  the Low quality, as it was under the Distance preset. Bloom, sway and light
  shafts resolve and draw nothing until tickets 06, 07 and 08.
- `scripts/profile-frames --graphics low|medium|high` times a preset.
- Captured the in-engine page beside the mockup; it matches.
