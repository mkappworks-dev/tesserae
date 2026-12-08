# 05: The Look

Status: done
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

- [x] Tests: a data Look decodes to what a component returns; bad values and a
      non-Game Look are refused naming the Mod and field; no Look declared gives
      the neutral Look.
- [x] A Game with no Look draws exactly as after 04.
- [x] A test: editing the `TESSERAE_LOOK` file changes the applied Look without
      a restart.
- [x] The candidates shown side by side; the user's pick and adjustments in
      Comments; Terra's grade approved on captures from ticket 01's Eyes and the
      colour spec's set, against the spec's Look targets.
- [x] A held block beside the same block in the World, graded: if they visibly
      differ, the user decides on rendering the hand to its own HDR image (spec,
      Q39).
- [x] `flight` cost of the grade in Comments.

## Comments

- 2026-12-07. Contract: `look-def` in line `0.3`, extended in place, and a
  `[look]` table for data-only Games. Every field optional; the neutral Look
  fills the rest. Bounds live in `tesserae_core::look`; a Look from a Mod that
  is not the Game, or out of bounds, is refused naming the Mod and field. The
  Server publishes it as `WorldLook`; the Client grades every World camera by
  it and keeps the CPU tonemapper's global part in step, so the sky's
  pre-compensation follows the grade.
- `TESSERAE_LOOK=<file>` under `dev`, polled by modified time; tested by
  `editing_the_look_file_changes_the_applied_look_without_a_restart`.
- A Game with no Look grades as before: `the_neutral_look_grades_as_bevys_default`.
  Its picture still changes on Medium and High, by ticket 06's bloom at 0.15.
- Candidates, as `[look]` files, captured from ticket 01's Eyes and the colour
  spec's set: A natural (+0.1 EV, warmth 0.01, midtones 1.06/1.06), B vivid
  (+0.15 EV, warmth 0.015, post-saturation 1.10, midtones 1.12/1.12, shadow
  contrast 1.04, highlight gain 1.03), C warm and bright (+0.25 EV, warmth
  0.02, highlights desaturated to 0.94), D crisp (+0.1 EV, no warmth, midtone
  contrast 1.16). Bevy's temperature is about ten times stronger than first
  assumed: 0.1 turned A to C pink, so they were re-rendered at 0.01-0.02.
- The user could not choose between A to D and, after a mood board, picked
  **E**: B's saturation, D's contrast, no warmth. Terra declares it: exposure
  +0.1, post-saturation 1.10, shadow contrast 1.06, midtone saturation 1.12 and
  contrast 1.16. Approved on captures; then compared live in the game with the
  Look file.
- Played in the demo, E was too dark at night and dawn and too vivid by day:
  the noon captures it was chosen on did not show it. Against main, the ground
  at night was 7 against 38 mean luma, and dawn saturation 0.90 against 0.32.
  A shadow lift brightened the night but greyed it (saturation 0.18). The user
  picked **F**: exposure +0.1, midtone saturation 1.05 and contrast 1.06,
  nothing else; night 36 luma, dawn saturation 0.46. The neutral Look is itself
  a little darker and more saturated than main, likely from ticket 02's lighter
  near haze.
- Held block: sand at noon, held beside the same sand in the World. The hand
  camera is ungraded, so under E the World's sand turns warmer and more
  saturated (189,175,145 to 198,179,136) while the held block stays
  158,145,116. Part of the gap is lighting and was there before. The user
  chose to leave the hand ungraded (spec Q39).
- Cost of the grade on High: +0.20 ms. GPU frame p50 on `flight`, release `profiling`, 1920 x 1080 offscreen, noon, median of three interleaved rounds, each part taken away alone by a `profiling` switch (`neutral-grade`, `no-bloom`, `no-sway`, `no-shafts`).
