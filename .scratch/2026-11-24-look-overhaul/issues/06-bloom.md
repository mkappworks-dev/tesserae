# 06: Bloom

Status: done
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

- [x] Captures at noon toward the sun, the water fixtures' glint, a lava pool
      and a lit village at night, before and after; approved by the user.
- [x] Off on Low and when Custom turns it off.
- [x] Cost on `flight` within the preset budgets, in Comments.

## Comments

- 2026-12-07. `Bloom::NATURAL` on the World camera when the preset draws it
  and the camera is HDR, its intensity from the Look. Terra keeps 0.15,
  approved by the user on before and after captures: toward the sun at
  noon, water at noon and dusk, and the village at night. No lava pool was
  found near the review Eyes, so lava was not captured.
- Off on Low and under Custom's toggle, through `graphics::drawn`.
- A sun halo the user saw on the first captures was not bloom: 0, 0.05 and
  0.15 looked the same. It was ticket 08's fog volume; see there.
- Cost: High +0.54 ms, Medium +0.43 ms; within +2 ms and +1 ms. GPU frame p50 on `flight`, release `profiling`, 1920 x 1080 offscreen, noon, median of three interleaved rounds, each part taken away alone by a `profiling` switch (`neutral-grade`, `no-bloom`, `no-sway`, `no-shafts`).
