# 01: Fixtures and a baseline

Status: done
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

- [x] The fixtures run through `scripts/profile-frames` and are listed in the
      frame-profiling doc.
- [x] Captures from each and from `flight`, `TESSERAE_SCREENSHOT_OFFSCREEN=1`,
      in one `/tmp` folder (never committed), shown to the user.
- [x] Short recordings from the sway Eyes as the motion baseline.
- [x] `flight` frame timing and a `--instruments gpu` series on `main`, in
      Comments with the load average and commit.

## Comments

- 2026-11-30: six fixtures, their Eyes found by asking Terra's Generator and
  checked on captures, in `FIXED_EYES_M` beside the water fixtures' (renamed
  from `WATER_EYES_M`): `horizon-temperate`, `horizon-dry`, `horizon-savanna`,
  `sway-meadow`, `sway-crops` and `shafts`. Temperate and cold ground near spawn
  is wooded, so no ground-level Eye there sees past its trees; the horizon Eyes
  stand where the ground in view is clear for 80 m, toward 40 m or more of
  relief between 200 m and 2 km. The temperate one is on a hilltop.
- `scripts/profile-frames --time-of-day` holds the clock, since the runner
  strips `TESSERAE_*`. `scripts/capture-fixtures` takes review pictures from any
  fixture at noon, dawn (06:00), dusk (18:00) or a full-moon midnight, and with
  `--record` a recording. Two capture variables back it:
  `TESSERAE_SCREENSHOT_WAIT_COARSE` holds the shutter until every coarse level
  holds its load extent and has settled (about 24 s at these Eyes; settled alone
  reads true before the levels queue anything), and
  `TESSERAE_SCREENSHOT_RECORD_S`/`_FPS` write numbered frames, which the script
  joins with ffmpeg.
- Captures and recordings in `/tmp/tesserae-look-review/01-baseline/`, shown to
  the user: the horizon Eyes at noon, dawn, dusk and night, the sway and shafts
  Eyes and `flight` at noon, and 4 s at 30 fps from both sway Eyes, no frame
  late.
- Timing, release `profiling` builds at 0829b752 plus this ticket's changes,
  which touch only the capture and fixture code, so the frame is `main`'s
  (bce1c88a). 1920 x 1080 offscreen, clock held at noon, three interleaved
  rounds each. Load average 7.0-8.3 from other sessions; no build or benchmark
  ran beside them.

  | Fixture           | Frame p50 (range) | Frame p95 (range) |
  | ----------------- | ----------------- | ----------------- |
  | flight            | 3.78-4.17 ms      | 8.14-8.28 ms      |
  | horizon-temperate | 4.66-4.72 ms      | 7.50-8.61 ms      |
  | horizon-dry       | 3.28-3.37 ms      | 6.35-6.89 ms      |
  | horizon-savanna   | 4.84-4.96 ms      | 6.58-6.86 ms      |
  | sway-meadow       | 3.74-3.75 ms      | 6.89-7.21 ms      |
  | sway-crops        | 3.00-3.11 ms      | 6.03-6.17 ms      |
  | shafts            | 5.37-5.50 ms      | 9.56-9.90 ms      |

  The `--instruments gpu` series on `flight`: GPU frame p50 4.35-4.40 ms, p95
  4.92-4.97 ms, the World camera's view 0.75-0.78 ms; frame p50 under the
  instrument 3.97-5.01 ms. Only 35-55% of frames have a `frame_end` timestamp,
  as before; the percentiles are over those.
- Found, not fixed: the `profiling`-only test
  `the_cave_eye_is_in_open_air_under_cover_with_room_to_turn` fails ("a cave
  near the origin") with this ticket's changes nowhere near it. CI tests with
  `dev` only, so it has not run there since the generator changed.
