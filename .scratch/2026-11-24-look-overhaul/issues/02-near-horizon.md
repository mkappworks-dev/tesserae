# 02: The near horizon reads clearly

Status: ready-for-agent
Blocked by: 01

Spec: [Look overhaul](../spec.md), The near horizon.

## What to build

Past level 0 the near horizon reads hazy and foggy. Tell the three causes apart,
let the user pick, then fix it.

- `dev`-only switches, each turning off one cause: the near haze's ceiling
  (`HAZE`), the reach fog, and the limit that only level 0 is shadowed.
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
