# 07: Plants sway in the Wind

Status: ready-for-agent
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

- [ ] Tests: every frequency is a whole multiple of 2π/3600 s; `sway`
      round-trips through the TOML; a `none` Material's vertices are unchanged.
- [ ] Recordings from the sway Eyes, before and after, approved by the user;
      shadows sway with their plants; a plant under a roof is still.
- [ ] Still with Reduced motion on.
- [ ] Cost on `flight` within the preset budgets, in Comments.
