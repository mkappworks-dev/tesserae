# 01: Fixtures and a baseline

Status: ready-for-agent
Blocked by: none

Spec: [Look overhaul](../spec.md).

## What to build

The Eyes and the baseline every later ticket is judged against.

- **horizon**: three ground-level Eyes on Terra's default seed, in three Biomes,
  each looking toward hills 200 m to 2 km away, past level 0.
- **sway**: an Eye over a meadow of grass and flowers, and one over a crop
  field, close enough that single plants read.
- **shafts**: an Eye in a forest looking toward the sun through gaps in the
  canopy.
- Every capture pins `TESSERAE_TIME_OF_DAY`, since the sun moves: noon for every
  Eye, and dawn, dusk and night for the horizon Eyes, which ticket 04 compares
  against.
- Eyes sit off whole metres. `scripts/profile-frames` strips `TESSERAE_*`, so
  the Server places them as the existing fixtures do.

## Acceptance criteria

- [ ] The fixtures run through `scripts/profile-frames` and are listed in the
      frame-profiling doc.
- [ ] Captures from each and from `flight`, `TESSERAE_SCREENSHOT_OFFSCREEN=1`,
      in one `/tmp` folder (never committed), shown to the user.
- [ ] Short recordings from the sway Eyes as the motion baseline.
- [ ] `flight` frame timing and a `--instruments gpu` series on `main`, in
      Comments with the load average and commit.
