# 08: Light shafts

Status: ready-for-agent
Blocked by: 05

Spec: [Look overhaul](../spec.md), Light shafts.

## What to build

Shafts of sunlight on High, landed only if they fit the budget.

- Bevy's `VolumetricFog` on the World camera, `VolumetricLight` on the sun and a
  `FogVolume` kept 150 m round the Eye (Bevy draws volumetric fog only inside
  one), when the Graphics preset asks for them; strength from the Look.
- The fog's ambient term 0, not Bevy's 0.1, and its density low, so it adds
  shafts and no grey haze of its own.
- `step_count` from 64 down to about 16, tuned on captures against banding.
- Strength fades as the sun nears the horizon and is zero at night.
- Shafts end at level 0's last cascade (150 m).

## Acceptance criteria

- [ ] Captures from the shafts Eye at morning and noon, before and after,
      approved by the user.
- [ ] Off below High and when Custom turns it off; none at night.
- [ ] Cost on `flight` within High's budget. If it misses, report the cost and
      stop; the user decides on a custom half-resolution pass.
