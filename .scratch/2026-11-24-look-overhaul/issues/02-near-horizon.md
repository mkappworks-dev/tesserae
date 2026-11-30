# 02: The near horizon reads clearly

Status: ready-for-agent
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

- [ ] The diagnostic captures, shown to the user, and the user's pick recorded
      in Comments.
- [ ] After captures from the horizon Eyes and the colour spec's `{biome}-far`
      views, approved by the user; 100 m still reads farther than 2 m.
- [ ] `flight` no worse than `main` beyond noise.
