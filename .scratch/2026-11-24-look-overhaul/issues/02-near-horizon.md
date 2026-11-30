# 02: The near horizon reads clearly

Status: done
Blocked by: 01

Spec: [Look overhaul](../spec.md), The near horizon.

## What to build

Past level 0 the near horizon reads hazy and foggy. Tell the three causes apart,
let the user pick, then fix it.

- Switches, each turning off one cause: the reach fog by the existing
  `TESSERAE_FOG_OPACITY=0`; the near haze (`HAZE`) by a new `dev`-only switch;
  and the existing `TESSERAE_DIAG_NO_SHADOWS` (a `profiling` build) as the
  inverse test for light: if the near ground reads as misty unshadowed, flat
  light past the 150 m cascades is the cause.
- Captures from the three horizon Eyes with each switch on in turn, beside
  ticket 01's.
- The user picks the cause. Candidate fixes: a lower `HAZE.most` or one that
  arrives farther out; sun shading on coarse levels in place of the missing
  shadows; a gentler reach fog.
- `render/fog.rs`'s haze tests are edited with the reason if the haze changes.

## Acceptance criteria

- [x] The diagnostic captures, shown to the user, and the user's pick recorded
      in Comments.
- [x] After captures from the horizon Eyes and the colour spec's `{biome}-far`
      views, approved by the user; 100 m still reads farther than 2 m.
- [x] `flight` no worse than `main` beyond noise.

## Comments

- 2026-11-30, diagnosis at the three horizon Eyes, noon, each cause off in turn
  (`TESSERAE_FOG_OPACITY=0`, the new `dev` `TESSERAE_HAZE_MOST=0`,
  `TESSERAE_DIAG_NO_SHADOWS`): the near haze washed out 200-600 m, the reach
  fog the hills past about 1 km (28% at 2 km, 53% at 3 km at a 6 km reach), and
  flat light changed nothing. The user picked both haze and fog.
- The reach fog gains `FogSettings::power`: the chunk shader hands Bevy's
  exponential-squared fog the distance `R (d / R)^(power / 2)`, so the opacity
  at the reach, which hides its edge against the sky, is unchanged at any
  power. The reach and power reach every terrain layer through the view
  uniform (`WaterView::fog`). Under a fluid the camera's fog is the fluid's,
  sized to its range, so the power is held at 2 there. Clouds keep their own
  exponential-squared fade into the horizon.
- The haze gains `Haze::start_m`, metres within which nothing is hazed, growing
  from nothing past it so its start draws no ring. `dev` switches
  `TESSERAE_HAZE_MOST`, `_SCALE`, `_START` and `TESSERAE_FOG_POWER` try values
  on captures without a rebuild.
- Chosen by the user on captures, from three candidates, a mix, a minimal and a
  none variant, all labelled with their haze and fog: haze most 0.06 at three
  times the old distances (1380/990/690 m), from 1.5 km (level 3's end at
  Medium); fog power 8. At Medium: no haze within 1.5 km, about 5% at 3 km and
  6% at the reach; fog 0% to 1.5 km, 1.4% at 3 km, 95% at the reach.
- The acceptance line "100 m still reads farther than 2 m" no longer holds, by
  the user's choice: the near rings are clear. `fog.rs`'s haze tests are
  edited with the reason.
- After captures from the horizon Eyes (noon, dusk) and the colour spec's
  `{biome}-far` views, in `/tmp/tesserae-look-review/02-after/`, shown to the
  user; no edge where the terrain meets the sky.
- `flight`, release `profiling`, 1920 x 1080 offscreen, noon, `--graphics low`
  so ticket 03's AO is off in both, two runner invocations each of three
  interleaved rounds, alternating builds; load 7.6-9.3 from other sessions.
  Ticket 01's build: frame p50 3.73-4.59 ms (median 4.01), p95 8.20-9.09 ms.
  This ticket's: p50 3.88-4.46 ms (median 4.04), p95 8.17-9.01 ms. No worse
  beyond noise. At Medium the new build ran 0.7 ms slower: that is ticket 03
  turning AO on by default, within Medium's budget, which ticket 09 checks.
