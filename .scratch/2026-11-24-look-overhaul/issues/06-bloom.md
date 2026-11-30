# 06: Bloom

Status: ready-for-agent
Blocked by: 05

Spec: [Look overhaul](../spec.md), Settled in the grilling rounds (Q10, Q29).

## What to build

Bright things glow softly, on Medium and High.

- Bevy's `Bloom::NATURAL` on the World camera when the Graphics preset asks for
  it, its intensity from the Look; Terra's starts at NATURAL's 0.15 and is tuned
  on captures.
- The sun's core, water's glint, lava, lamps and torches exceed white under HDR
  and glow; the sun gets a small halo without raising bloom elsewhere. Block
  light still skips exposure.

## Acceptance criteria

- [ ] Captures at noon toward the sun, the water fixtures' glint, a lava pool
      and a lit village at night, before and after; approved by the user.
- [ ] Off on Low and when Custom turns it off.
- [ ] Cost on `flight` within the preset budgets, in Comments.
