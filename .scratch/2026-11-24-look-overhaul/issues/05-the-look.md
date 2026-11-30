# 05: The Look

Status: ready-for-agent
Blocked by: 04

Spec: [Look overhaul](../spec.md), The Look.

## What to build

A Game declares its Look as data; the Client grades the picture by it.

- **Contract.** A `look` record in contract line `0.3`, extended in place, and a
  `[look]` table for data-only Games: Bevy's full colour grade (global exposure,
  temperature, tint, hue, post-saturation; per shadows, midtones and highlights,
  saturation, contrast, gamma, gain, lift), bloom intensity, Sway strength,
  shaft strength. Every field optional; the engine's neutral Look fills the
  rest.
- **Validation.** Bounds as for `appearance`; a Look from a Mod that is not the
  World's Game is refused naming the Mod.
- **Delivery.** The Server publishes the resolved Look with the Declaration; the
  Client applies it to the World camera's `ColorGrading` and to the effect
  uniforms.
- **Live tuning.** A `dev`-only `TESSERAE_LOOK=<file>`: a TOML file shaped like
  the `[look]` table, re-read when it changes and applied over the Game's Look.
- **Terra.** Three or four candidate Looks built from the spec's Look targets,
  captured side by side from ticket 01's Eyes. The user picks one and adjusts it
  live; those values become Terra's declared Look.

## Acceptance criteria

- [ ] Tests: a data Look decodes to what a component returns; bad values and a
      non-Game Look are refused naming the Mod and field; no Look declared gives
      the neutral Look.
- [ ] A Game with no Look draws exactly as after 04.
- [ ] A test: editing the `TESSERAE_LOOK` file changes the applied Look without
      a restart.
- [ ] The candidates shown side by side; the user's pick and adjustments in
      Comments; Terra's grade approved on captures from ticket 01's Eyes and the
      colour spec's set, against the spec's Look targets.
- [ ] A held block beside the same block in the World, graded: if they visibly
      differ, the user decides on rendering the hand to its own HDR image (spec,
      Q39).
- [ ] `flight` cost of the grade in Comments.
