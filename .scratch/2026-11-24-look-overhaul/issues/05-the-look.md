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
- **Terra.** Declares a Look, starting neutral, its values set on captures with
  the user.

## Acceptance criteria

- [ ] Tests: a data Look decodes to what a component returns; bad values and a
      non-Game Look are refused naming the Mod and field; no Look declared gives
      the neutral Look.
- [ ] A Game with no Look draws exactly as after 04.
- [ ] Terra's grade approved by the user on captures from ticket 01's Eyes and
      the colour spec's set.
- [ ] `flight` cost of the grade in Comments.
