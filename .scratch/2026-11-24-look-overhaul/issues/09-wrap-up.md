# 09: ADRs, docs and the budget

Status: done
Blocked by: 06, 07, 08

Spec: [Look overhaul](../spec.md).

## What to build

- **ADR: Look packs are data, not shader code.** The Look and the Graphics
  preset are separate; a Look pack is a Player's Client-side data resource,
  never a Mod; Player shader code waits until after 1.0. Supersedes DESIGN.md's
  "Look packs" section, architecture.md's description of packs and ADR-0005's
  line that Look packs are Mods; the WIT `appearance` comment that a Look pack
  replaces the colour is updated.
- **ADR: display-referred colours are pre-compensated through the tonemapper.**
- DESIGN.md's step 9 and render notes, and architecture.md, updated.
- The budget run at Low, Medium and High on `flight` against `main`.
- `.scratch/2026-11-24-look-overhaul/research.md` deleted (never committed).

## Acceptance criteria

- [x] Both ADRs accepted by the user.
- [x] Each preset within its budget, with the numbers in Comments.
- [x] No planning doc names the game the packs are made for.

## Comments

- 2026-12-07. ADR-0041 (Look packs are data, not shader code) and ADR-0042
  (display-referred colours are pre-compensated) accepted by the user.
  DESIGN.md's Look packs section, its fog note and step 9, architecture.md's
  diagram, table and tree, ADR-0005's line on packs, and the `appearance` and
  `water-look` comments in contract line 0.3 updated.
- Budget: GPU frame p50 on `flight`, release `profiling`, 1920 x 1080
  offscreen, noon, median of three interleaved rounds. The baseline is
  `3365e1fd`, `main` with only the held clock and fixtures added, since `main`
  cannot hold the time of day; built with its own guests.

  | Preset | Baseline | Branch  | Over     | Without SSAO | Over     | Budget  |
  | ------ | -------- | ------- | -------- | ------------ | -------- | ------- |
  | Low    | 4.51 ms  | 4.79 ms | +0.28 ms | n/a          | +0.28 ms | +0.3 ms |
  | Medium | 4.51 ms  | 6.26 ms | +1.75 ms | 5.18 ms      | +0.67 ms | +1 ms   |
  | High   | 4.51 ms  | 8.15 ms | +3.64 ms | 6.76 ms      | +2.25 ms | +2 ms   |

- SSAO costs 1.08 ms at Medium and 1.39 ms at High. On `main` it was a setting
  off by default; ticket 03 put it on the preset. The user ruled that it does
  not count against this budget, which covers the Look's effects. The new
  `no-ao` profiling switch measures without it.
- High is 0.25 ms over without SSAO: each effect fit alone, and their sum on
  High (shafts 1.5, bloom 0.54, grade 0.2, sway 0.14, HDR about 0.1 ms) does
  not. The user accepted +2.25 ms for High.
- No planning doc of this spec, the tickets, the ADRs or the glossary names
  the game the community packs are made for.
- `research.md` deleted, never committed.
