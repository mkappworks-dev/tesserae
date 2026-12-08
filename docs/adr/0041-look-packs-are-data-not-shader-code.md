# Look packs are data, not shader code

Status: accepted.

Supersedes DESIGN.md's former "Look packs" section, architecture.md's former
description of packs, and the line in
[ADR-0005](0005-assets-live-at-the-repository-root.md) that Look packs are Mods.

## Context

DESIGN.md planned a Look pack as a Mod that ships WGSL: a `MaterialExtension`
for the chunk, water and foliage shaders, post-process settings and extra
passes, registered by handle through the WIT contract and trusted like any Mod.
Nothing loads one yet; step 9's API was not started.

The Look overhaul (`.scratch/2026-11-24-look-overhaul/`) gave the World a Look:
a colour grade, exposure, bloom, Sway and light-shaft strengths, declared by the
Game as data and drawn by engine code. Building it settled what a pack needs to
replace. Every effect the community packs for block-based games are known for is
either one of those values or an engine effect a value switches on; none needed
the pack's own shader. Shader code in a pack would also make the engine's
shaders a contract: every `transform_vertex` and `apply_fog` change would break
packs, and a pack could hang the GPU into a device reset.

Separately, cost and look had been one thing in that plan: a lighter pack for
weaker machines.

## Decision

**The Look and the Graphics preset are separate.** The Look holds artistic
values and belongs to the Game: grade, exposure, effect strengths. The Graphics
preset holds cost and belongs to the Player: which effects draw at all. A
lighter look for a weaker machine is the Low preset, never a second Look.

**Three layers.** The engine's neutral Look, replaced by the Game's declared
Look, replaced on one Client by a Look pack. The Game's Look travels with its
Declaration, so in multiplayer every Client sees it unless its Player chose a
pack.

**A Look pack is a Player's Client-side data resource, never a Mod.** It is
installed on one Client, is never in a World's Mod set, never changes what the
World is, and carries no shader code: a Look, and later textures and per-
Material appearance. Games declare per-Material effect traits, such as Sway, as
data that the engine's one `transform_vertex` runs.

**Player shader code waits until after 1.0**, if it comes at all. Loading Look
packs stays in DESIGN.md's step 9, on top of the Look this overhaul built.

## Consequences

- A pack needs no trust prompt and no sandbox: it is values, validated against
  the Look's bounds like a Game's.
- The engine's shaders stay internal and free to change; a Look field, once in
  the contract, is the compatibility surface instead.
- A pack cannot add an effect the engine lacks. A new effect is engine work with
  a Look strength and a Graphics preset row; packs then tune it.
- The `appearance` and `water-look` records say a pack may replace them, as
  data, on one Client.
- A Player's pack can make their Client look unlike the Game's intent; that is
  their choice and changes nothing for other Players.
