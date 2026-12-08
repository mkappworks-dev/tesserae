# 07: Plants sway in the Wind

Status: done
Blocked by: 03

Spec: [Look overhaul](../spec.md), Sway.

## What to build

Grass, flowers and crops lean with the World's Wind.

- **Contract.** `sway: none | rooted` on `appearance` in contract line `0.3`,
  extended in place, and in the data-only TOML. `flora` and `crops` set `rooted`
  on their cross plants; Plane plants (`flora:vine`) stay `none`.
- **Table.** The Client fills a per-slot Sway table from the published
  appearance, beside the water look's; no face-word bit.
- **Shader.** In `transform_vertex`, the top vertices of a rooted cross quad
  move horizontally along the Wind; the base stays. Amplitude from the Wind's
  strength, the Look's Sway strength (a default until ticket 05 lands) and the
  quad's sky light; a per-cell phase from position in metres. Every frequency a
  whole multiple of 2π/3600 s.
- **Off.** Reduced motion, Low and Custom's toggle set the amplitude to zero.

## Acceptance criteria

- [x] Tests: every frequency is a whole multiple of 2π/3600 s; `sway`
      round-trips through the TOML; a `none` Material's vertices are unchanged.
- [x] Recordings from the sway Eyes, before and after, approved by the user;
      shadows sway with their plants; a plant under a roof is still.
- [x] Still with Reduced motion on.
- [x] Cost on `flight` within the preset budgets, in Comments.

## Comments

- 2026-12-07. `sway: none | rooted` on `appearance` in line `0.3` and the
  TOML; `flora` and `crops` set `rooted` on their cross plants, `flora:vine`
  stays `none`. The Client fills a per-slot table from `MaterialSway`.
- Tests: `every_rate_repeats_a_whole_number_of_times_an_hour`,
  `the_table_marks_exactly_the_swaying_slots` (a `none` slot is unmarked, so
  its vertices are untouched), `reduced_motion_and_the_setting_still_every_plant`,
  and the data fixture decoding `rooted` and `none`.
- The lean scales with the quad's sky light, so a plant under a roof is still
  (`lean_m` at sky light 0 is 0).
- Recordings from the sway Eyes, before and after, approved by the user:
  between frames 0 and 60 of the meadow, 4.1% of pixels change, against 0.3%
  before; shadows sway with their plants.
- Cost: High +0.14 ms, Medium about 0. GPU frame p50 on `flight`, release `profiling`, 1920 x 1080 offscreen, noon, median of three interleaved rounds, each part taken away alone by a `profiling` switch (`neutral-grade`, `no-bloom`, `no-sway`, `no-shafts`).
