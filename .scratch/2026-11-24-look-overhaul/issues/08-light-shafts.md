# 08: Light shafts

Status: done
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

- [x] Captures from the shafts Eye at morning and noon, before and after,
      approved by the user.
- [x] Off below High and when Custom turns it off; none at night.
- [x] Cost on `flight` within High's budget. If it misses, report the cost and
      stop; the user decides on a custom half-resolution pass.

## Comments

- 2026-12-07. `VolumetricFog` on the World camera, `VolumetricLight` on the
  sun and a `FogVolume` round the Eye, on High only and under Custom's toggle;
  none at night, and faded in between about 5 and 20 degrees of sun
  (`the_shafts_fade_toward_the_horizon_and_are_gone_at_night`).
- The first fog was too thick and absorbed light: no beams, and the sky behind
  the canopy went black. Now density 0.004, absorption 0, forward scattering
  0.8, ambient 0; the Look's strength brightens the light instead of
  thickening the fog.
- Halo: as a 300 m cube, any ray into open sky crossed the whole lit volume
  and glowed round the sun. The volume is now a slab 300 m wide and 24 m tall
  (+-12 m, about a canopy), lit at 4 per unit of strength: beams through trees
  at 09:00, a light glow at noon. Sky 160 px from the sun at noon: 180,185,202
  without shafts, 229,224,227 with the cube, 210,208,216 with the slab. The
  user's pick. `TESSERAE_SHAFT_HALF_HEIGHT_M` and `TESSERAE_SHAFT_LIGHT` tune
  it under `dev`.
- Steps: every pixel in the volume marches all of them, and the slab fills the
  screen, so the cost follows the step count and not the reach. On High:

  | Steps | Shaft cost |
  | ----- | ---------- |
  | 16    | +2.85 ms   |
  | 12    | +2.10 ms   |
  | 8     | +1.50 ms   |

  16 missed High's +2 ms, so this was reported and stopped. On captures, 8
  shows no banding and only a slightly mottled glow; the user chose 8. GPU frame p50 on `flight`, release `profiling`, 1920 x 1080 offscreen, noon, median of three interleaved rounds, each part taken away alone by a `profiling` switch (`neutral-grade`, `no-bloom`, `no-sway`, `no-shafts`).
