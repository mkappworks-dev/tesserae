# 09: ADRs, docs and the budget

Status: ready-for-agent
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

- [ ] Both ADRs accepted by the user.
- [ ] Each preset within its budget, with the numbers in Comments.
- [ ] No planning doc names the game the packs are made for.
