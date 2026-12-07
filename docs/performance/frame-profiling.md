# Reproducible frame profiling

The native runner currently targets macOS. Build once, then run sequentially.
The `profiling` feature shares capture and statistics plumbing with `dev`,
without shader/asset watchers or the diagnostics HUD. Normal builds have
neither. No quality reduction or optimization is applied. The runner disables
the dev gallery in both profiles and adds identical fixtures through bounded
Server edits using declared Game content. No Client reads storage.

```sh
export CARGO_TARGET_DIR=/Users/mk/.cache/cargo-target
caffeinate -i env RUSTFLAGS="-D warnings" cargo build --locked \
  -p tesserae --features profiling --release
# Point --game at an already built terra distribution. No WIT/Game changes here.
# Use a fresh path: the runner refuses an existing output directory.
scripts/profile-frames --binary "$CARGO_TARGET_DIR/release/tesserae" \
  --profile release --features profiling --game /path/to/games/terra/dist/mods \
  /tmp/tesserae-release-unique
```

For matched dev evidence, build with `--features dev,profiling` without
`--release` and pass `--profile dev --features dev,profiling`. Record both
binaries before comparison; builds never overlap captures. The default series
has three interleaved rounds of all four fixtures, each with logging on and off.
A global runner lock and process checks reject competing Cargo, engine and known
bench processes. This cannot reserve the host against unrelated external
activity; inspect logs and reject contended rounds rather than deleting tail
samples.

`--view third` measures the over-the-shoulder camera; the default is
first-person, and an engine without views ignores the option, so one runner
serves an A/B against an older build.

Use `--presented` for native presentation; default is 1920 x 1080 offscreen and
works with a locked display. This is rendered throughput, not headless
throughput or display latency. Requested `AutoNoVsync` is recorded;
backend-resolved fallback and actual present elapsed time are unavailable.
Presented window dimensions are recorded at runtime. Do not pool presented and
offscreen measurements.

`--size WxH` sets the offscreen target (default 1920x1080) and is recorded as
the physical target. `--switches` turns on diagnostic switches of a `profiling`
build, each changing one cost and the image, so they are for attribution and
never for a timing baseline: `no-coverage-discard` (the coverage test is
compiled out of the chunk shader), `level0-only` (coarse levels are not drawn),
`no-shadows` (the sun casts no shadow map) and five that replace the
anti-aliasing setting, one at a time: `msaa-off`, `msaa-4`, `msaa-2`, `fxaa` and
`smaa` (the last two with MSAA off), and `ldr`, which renders the World camera
without HDR and draws its colours uncompensated. Four take one part of the Look
away, to measure it alone: `neutral-grade` (no colour grade, the effects at the
Look's strengths), `no-bloom`, `no-sway` and `no-shafts`; `no-ao` takes away the
preset's ambient occlusion. The hand camera takes the Player camera's sample
count. A normal build compiles none of them.

`--graphics low`, `medium` or `high` chooses the Graphics preset, which effects
draw, over the profile's, as `--quality` chooses the Distance preset; it is
recorded in `provenance.json`. A preset's effects that are not built yet resolve
and draw nothing.

`--time-of-day` holds the World's clock (`"12:00"`, or a night and an hour,
`"0 00:00"`), since the sun moves the sky, the fog and the shadows with it; it
is recorded in `provenance.json`. Without it the clock runs from the Game's
start hour.

`--render-scale` (100, 85, 75 or 67) overrides the render scale setting and
`--sharpen on` or `off` overrides contrast-adaptive sharpening of the upscale,
on by default below 100%. Each run's `run.json` records the anti-aliasing, scale
and sharpening the engine reports using, under `engine_presentation`; never pool
runs that differ in them.

`--presented --monitor-hz 144 --size 2560x1440` selects the unique monitor whose
OS-reported refresh is within 1 Hz of 144 Hz, then sizes the window in physical
pixels after it reaches that monitor. It fails if the display is missing or
ambiguous, or the window does not arrive within five seconds. Each process logs
confirmation, including logging-off references. The runner checks that
confirmation and, when present, the final monitor metadata. Keep the window on
the selected display; this requests placement, not a refresh-rate or
present-mode change. Without `--monitor-hz`, presented window sizing and
placement retain their existing behavior.

Add `--borderless` with `--presented --monitor-hz` when the requested content
size fills the selected monitor. This explicitly uses borderless fullscreen on
that monitor to avoid macOS shrinking a decorated window to its work area. The
requested size must equal the monitor's physical size. Fullscreen is requested
separately from resizing: after a two-second transition grace period, one
corrective size request is allowed if needed. The requested monitor, mode and
physical size must then remain correct for a second before confirmation. The
runner records the request in provenance and checks the final size and window
mode when metadata is available. Treat this as a distinct presentation
condition; do not pool it with windowed measurements. It changes neither the
normal window default nor the requested present mode.

Use `--monitor-probe` with the presented monitor options for a short geometry
check before a full series. It runs one logging-on stationary process and exits
after setup confirms stable geometry; it skips fixture-window validation and
analysis and makes no performance claim. The same exact-size and mode checks
still apply. For borderless profiling on macOS, the window is created with a
full-size content view and transparent titlebar so content can occupy the whole
native frame. These creation-time attributes apply only to the explicit
borderless profiling request.

`--instruments waits` adds exclusive CPU timestamp markers around window
preparation (including swapchain acquisition), the root render graph (including
its command submissions), and renderer finalization after the graph (the final
submission, presentation scheduling and screenshot collection). Columns in
`frames.render.csv` end in `_interval_ms` and are summarized by phase alongside
the existing render samples. They enclose schedule work and may include other
systems and scheduling delays; they do not isolate an individual driver call,
GPU execution, or display latency. The exclusive markers serialize work and may
change frame time, so use them for attribution in a separate series, never as an
optimization acceptance baseline. Missing boundaries export empty cells, not
zero. GPU timestamps remain a separate attribution series.

Each run's `run.json` retains load averages, UTC, `pmset -g batt` and
`pmset -g therm` observations before and after the engine process. Failed or
unsupported host queries retain their errors; the observations run outside the
measured process. Metadata reports the window monitor's OS-reported refresh rate
in millihertz when available; it does not measure physical scanout or variable
refresh behavior. Keep the window on one monitor throughout a series.

Each run retains its PNG, log, environment, executable hash and raw samples. The
series retains a copied executable, Engine source hashes, source revision/diff,
Game file hashes, build profile/features and host identity. Keep native
artifacts in the unique `/tmp` review folder; never commit them. Record
AC/thermal state, physical display and other host activity alongside accepted
comparisons.

## Clocks and phases

`frames.csv` IDs identify a First-to-next-First interval with its own main
schedule span and costs. Both use monotonic `Instant`; no virtual-time delta is
used for measurement. Startup before the first First is separately retained in
metadata; startup stalls are never clamped to 250 ms. The final incomplete
interval is excluded. Scheduling phases use real time; intentional movement
still uses Bevy's virtual delta and the existing Client pose report/Server
validation path.

Boundaries are 0–16 s startup, 16–20 s stationary, 20–22 s transition, 22–32 s
fixture, then settle. Flight starts at 20 s after readiness (or the existing 30
s fill timeout); reject flight results when streaming was not settled by 20 s.
Stationary, transparency and active fixtures have zero flight speed. Transparent
geometry is six 12 x 6 blended planes ahead of spawn. Active geometry is a fluid
curtain with a separate burning declared fuel cell. Construction is 24 edits per
tick, through the existing diagnostic builder. Two distinct fuel cells ignite at
20 and 26 seconds, preserving existing burn timers while keeping fire active
throughout the measurement window. The runner rejects a logging-on active run if
any measured frame lacks burning fuel. Logs mark completion; reject a run whose
fixture was not constructed before its measurement window. Seeds and geometry
are fixed; asynchronous readiness and simulation progress are observations, not
promised identical frame counts. These fixtures explicitly use free flight and
first person; later controllers must keep this diagnostic path or introduce a
separately identified equivalent fixture.

`streaming_shown` means the Server delivered initial mesh coverage; it does not
prove GPU pipeline readiness. Native captures verify loaded visible output.
Streaming shown/settled and Server simulation step, idle, running, awaiting,
suspended, timers, cumulative landed and deferred counters are distinct columns.
Idle means no running step or Agenda work; timers/awaiting may still exist. A
stationary view does not imply idle simulation. Fixture readiness, ignition
counts and actual burning state are also exported. Active windows must show
actual simulation progress/work, rather than merely a scene named “active”.

Main wall is First to Last; it includes waits and excludes extraction/render.
Main CPU uses the current thread clock on Unix, empty when unsupported. Existing
Server tick, mesh construction/upload and blended sort hooks measure wall time;
upload does not claim GPU transfer time. Catch-up tick totals and longest tick
are separate. `render.csv` records the render schedule from before
ExtractCommands to after PostCleanup with the extracted main frame ID, including
scheduling waits. It records that thread's CPU independently. Render and main
may overlap. Never add their percentiles, per-view spans or nested spans to
obtain frame elapsed. Extraction and presentation elapsed remain explicitly
unavailable; the failed historical Metal trace supplies no timing evidence. GPU
elapsed comes from `frames.gpu.csv`; see Streaming fixtures below. Render export
may omit the final in-flight render frame at shutdown.

The profiler buffers at most 250,000 frames plus 250,000 render rows, exports
once at shutdown or the limit, and marks limit exhaustion. There is no per-frame
disk logging. Existing dev statistics still run independently of HUD visibility.
`TESSERAE_PROFILE_CSV` alone opts into sampling; continuous update is separately
matched by the runner for on/off comparisons. Reused raw output names fail.

## Evidence gates

`summary.json` derives nearest-rank p50/p95/p99/max per phase from retained raw
rows. Reanalyze with `scripts/profile-frames --analyze-only /tmp/run-folder`.
Compare per-run distributions across at least three interleaved rounds; retain
startup/transition tails separately. Logging-off legacy capture summaries use
real time but are rounded: use their ranges to bound overhead, never claim
sub-rounding improvements. If overhead exceeds 3% of median or 6% of p99, or the
run ranges overlap that bound, collect a longer independent reference before
using the profiler to accept an optimization.

Select later optimization gates only from uncontended matched release evidence.
Require an effect exceeding both the logging overhead bound and between-run
variation, with no regression in p99, streaming readiness or simulation
progress. The historical 6.99 ms dev/offscreen median and 12.66 ms p99 are
context, not a release gate; 1,000+ FPS remains a stretch investigation. Quality
probes cannot count as equal-quality improvements. GPU/per-view optimizations
are attributed by `frames.gpu.csv` within the limits below; static atlas/UI
changes require equivalent output evidence.

Core algorithm comparisons retain phase-8.2 ticket 13's 115-row methodology:
separate temporary targets and copied executable hashes, foreground QoS,
thread-CPU time, at least three interleaved rounds and equal-output assertions.
Exclude aliased targets and contended runs. Preserve its documented
binary-layout, id-move and allocation/hash-state exceptions; percentages on
nanosecond rows do not establish frame savings. These rendered fixtures do not
replace that A/B.

The
[P0 validation record](../../.scratch/2026-10-27-gameplay-performance-and-controls/implementation-validation.md)
retains the initial release evidence and exclusions. Its stable follow-up flight
reference has observed conservative logging bounds of 2% median and 6% p99 after
summary rounding. Use a 5% median improvement gate, beyond matched run
variation, with non-overlapping run ranges, no consistent p99 regression and
preserved streaming/simulation progress. Rebaseline other fixtures before
accepting small effects; the broad series was noisy.

For the focused reference, keep the same executable/profile/Game arguments and
pass `--fixtures flight -- /tmp/fresh-flight-reference` to the runner. The `--`
terminates the fixture list before the output path. Three interleaved rounds
remain mandatory.

## World save events

Persistent fixtures append `save_snapshots`, `save_snapshot_ms`,
`save_worker_ms` and `save_chunks` to the raw frame rows. An explicit disposable
`TESSERAE_WORLD_DIR` enables saves for a capture; `restart` and `revisit`
require one, and other fixtures otherwise remain ephemeral.
`TESSERAE_EPHEMERAL=1` always disables persistence.

The snapshot counter increments when the Server dispatches an immutable save.
Snapshot milliseconds measure its capture work on the Server, already included
in the full tick/frame spans. Worker milliseconds describe the latest completed
encoding/validation/checksum/write task, including filesystem waits; they are
wall time, not worker CPU. Values persist across rows until the next event, so
select counter changes to identify snapshots rather than treating each row as a
new save. A worker result can appear on a later frame than its snapshot; check
the retained commit files and native diagnostics for successful writes. These
fields do not establish power-loss safety, GPU cost or present latency.

## Streaming fixtures

`--fixtures` also accepts eight streaming fixtures, seven water fixtures and six
look fixtures, all on Terra's default seed and measured in the same 22–32 s
phase:

- `sprint-flight`: noclip at 64 m/s, the flight sprint cap, along the default
  heading.
- `sprint-walk`: physics sprint at 8 m/s along the default heading, which stays
  on walkable ground for the whole run.
- `dive`: noclip straight up 320 m over 22–27 s and straight back down over
  27–32 s, both at 64 m/s, so both directions of a fast vertical move are
  measured from the same ground.
- `teleport`: the Server moves the Player 2 km along x at 22 s, keeping its
  height above the generated ground; `streaming_settled` gives the time to
  refill.
- `cave`: the Server puts the Eye in a cave within 128 m of spawn on its first
  tick, under at least 8 m of ground, and the camera turns through 360 degrees
  level with the horizon over 22–32 s.
- `hidden-hill`: built, not moved. The Server stands the Eye two Cells above the
  highest ground over spawn and builds a ridge, a hill behind it and a floor the
  hill shadows, so that the sight walk does not enter the hill's Chunk while its
  shadow lies on floor in view.
- `revisit`: the same jump on a Persistent World, then back to the start as soon
  as the far side has settled, so the return refills ground the World held a
  moment ago.
- `restart`: at 22 s the World saves and quits the way a player's Save and quit
  does, then reopens from its save in the same process, as the World list would.
  The reopen's GPU pipelines are already compiled, so it measures the World
  opening and refilling, not a cold launch.

The water fixtures stand the Eye still at a fixed place on Terra's default seed,
set by the Server on its first tick (`FIXED_EYES_M`) and aimed by the runner, so
captures before and after a water change compare the same view:

- `lake`: 2 m over a lake at 67.25 m, 60 m from its 19 m deep middle, looking
  low across it so the far side shows the sky's reflection.
- `river`: 3 m over a pool at 37.6 m, looking downstream over a lip and pools
  falling to 32.4 m, about 4 km west of spawn.
- `coast`: at the water's edge of a beach 8 km west of spawn, looking out over
  the sea at 24 m.
- `underwater`: 4 m under the `lake` fixture's lake, over its deepest Voxel,
  looking across its floor.
- `slope`: 15 m over the head of a brook on a mountain 5 km north-east of spawn,
  looking down it as it falls 40 m to the valley.
- `estuary` and `delta`: 46 m over two river mouths, 2.7 km and 9 km from spawn,
  looking down on the channels where they meet the sea.

The look fixtures stand the Eye still in the same way, for the Look overhaul's
before-and-after captures:

- `horizon-temperate`, `horizon-dry` and `horizon-savanna`: standing where the
  ground in view is clear of trees for 80 m, toward 40 m or more of relief
  between 200 m and 2 km, past level 0. Over a lake from a hilltop 3.3 km
  north-east of spawn, across water to a wooded hill from a shore by spawn, and
  across a lake to a village 2.7 km south.
- `sway-meadow` and `sway-crops`: over the densest temperate flowers and grass
  within 1.3 km of spawn, and at the foot of a settlement's wheat field, close
  enough that single plants read.
- `shafts`: under the canopy of the leafiest temperate wood within 1.3 km of
  spawn, looking south and up toward the noon sun.

`scripts/capture-fixtures` takes the review pictures from these Eyes at noon,
09:00, dawn, dusk or a full-moon midnight, offscreen, once every level has
filled; with `--record` it takes a short recording instead. Captures are for
review only: keep them in one folder under `/tmp`, never in the repository.

`restart` and `revisit` need a `TESSERAE_WORLD_DIR` that does not exist yet and
refuse to start otherwise; the runner gives each run a `world` folder inside its
own. `frames.csv`'s `fixture_moves` counts the jumps and reopens so far, and for
each one `streaming.json`'s `moves` reports:

- `settle_s`: from the move's first frame to the first `streaming_settled` frame
  after an unsettled one, since stats published before a jump still read
  settled. `blank_s` is the time before that first frame with no frame at all:
  the save, teardown and load of a reopen, zero for a jump.
- `coarse_settle_s`: the same for `streaming_coarse_settled`, which is true once
  no coarse level has a Chunk waiting to generate or mesh, or a job in flight; a
  level-1 Chunk held back while level 0 draws all eight of its children does not
  count. Absent for a capture made before the column existed.
- `worker_cpu_ms` per level and stage, `fluid_cpu_ms` and
  `coarse_generate_share` (levels 1 and up's generation over all of it) from the
  move until settled. `streaming_settled` is level 0's, and level 0 has the
  workers first, so coarse levels have barely started by then.
- `coarse_generated`: the same, until the first fixed tick at which no coarse
  level has a Chunk of its load extent waiting to generate, with its time in
  `s`; empty when that did not happen before the next move. A stationary Eye
  still regenerates a few coarse Chunks a second, so this waits for the load
  extent, not for idle workers.

Frame times run from the profiler's start, about 0.1 s after the process clock
the fixtures move by, so a move falls just before 22 s in `frames.csv`;
`settle_s` is measured from the move's own frame.

Each run adds up to four files beside `frames.csv`, and the runner summarises
them in `streaming.json`. The instruments are opt-in through `--instruments`,
which sets `TESSERAE_PROFILE_HOLES`, `TESSERAE_PROFILE_LAG`,
`TESSERAE_PROFILE_GPU` and so on for the logging-on runs: in matched on/off
rounds the GPU markers added 16 to 21% to the median frame, far over the bound,
so a timing series leaves `gpu` off and attributes GPU time in a separate
series. The hole count added nothing measurable over logging alone, which was
itself about 3.7% of median.

- `frames.csv` gains `rule_holes` and `fill_holes` with per-level columns (empty
  unless `--instruments holes`), `chunk_entities` and
  `visible_meshes_camera<order>`. A hole is a Cell of a level's mesh shell that
  intersects the Player camera's frustum, out to the LOD reach, and that nothing
  draws: a _rule hole_ where some level delivered the region but the draw rule
  in force discards it, a _fill hole_ where no level delivered it. It is counted
  on the Client from what it was sent, never from World storage. The rule in
  force is the metre cut; a Cell the cut's edge crosses is split up to three
  levels finer, then tested at its centre. A hole hidden behind nearer terrain
  still counts. Then comes `rescore_ms`: main-thread time the Server's ticks in
  that frame spent rebuilding dispatch orders (`server::priority`), every level.
  Last, empty unless `--instruments visibility`, come two walks over each
  Chunk's face-to-face connectivity, which nothing culls or reorders by:
  `sight_drawn0` is the level-0 Chunks with geometry in the frustum;
  `sight_culled0` is those a walk from the camera's Chunk does not enter and
  `sight_retained_hidden0` the retained ones among them, which culling would
  still draw. `mesh_reach_run`, `mesh_reach_cpu_ms`, `mesh_unreach_run` and
  `mesh_unreach_cpu_ms` split level-0 mesh jobs and their worker CPU since the
  World opened by whether a walk from the Eye through open space reaches the
  Chunk. The Server walk runs on the tick, so leave it out of a timing series.
  Last, empty unless `--instruments lag`, `level0_missing_m` is the distance
  from the Eye to the nearest point of the nearest Cell of level 0's mesh shell
  in the frustum that level 0 does not draw, whatever coarser level covers it;
  `inf` when level 0 draws every one. Like the holes, it is counted on the
  Client from what it was sent. `streaming.json` reports it as
  `level0_missing_m`: the frames with something missing and the minimum, p1, p5
  and median over the measured phase, nearer being worse, `null` where that
  percentile falls on a frame with nothing missing. Last, `draws_camera<order>`
  is the indirect draws each camera's opaque, cutout and blended passes issue:
  one per distinct mesh and material among its visible meshes, a bin, and one
  per blended mesh, which a sorted pass draws alone. On Metal each bin is a draw
  even when GPU culling empties it. Then `shadow_casters_cascade<i>` and
  `shadow_draws_cascade<i>` give the same for each of the sun's cascades of the
  Player camera. `streaming.json` reports them under `draws` and `shadow`.
- `frames.fill.csv`, under `--instruments lag` only, has a row per level-0 Chunk
  entering the mesh extent: when, its coordinate, its distance from the Eye as
  it entered, and how long after that the Client drew its mesh, an empty mesh
  included; zero when it was still drawn, empty when it never was. The Server's
  streaming stats record the entries, the Client the Chunks it starts and stops
  drawing, and the profiler joins them as it saves. `streaming.json` reports the
  entries of the measured phase in `fill`, per 32 m band of that distance: how
  many, how many were never drawn, and the percentiles of the rest.
- `frames.flow.csv` has one row per level per fixed tick: Chunks held and
  meshed, and per stage (generate, relight, mesh) the Chunks waiting to
  dispatch, in flight, and since the World opened the jobs run and their worker
  thread CPU, plus fluid jobs run and their worker CPU, and above level 0 the
  mesh jobs whose mesh was empty (`mesh_empty`). `streaming.json` reports worker
  milliseconds per second over the measured phase, and per level the relight and
  mesh jobs run per Chunk generated (`relight_per_chunk`, `mesh_per_chunk`) and
  above level 0 the empty meshes and their share of the mesh jobs (`mesh_empty`,
  `mesh_empty_share`); each move's `jobs_per_chunk` gives the same from the move
  until settled. The rest count, since the World opened, the jobs each level
  dispatched by cause. At level 0, `relight_first` is a Chunk's first solve
  after it lands, `relight_neighbour` a solve again because a neighbour's solve
  moved the plane across their shared face, and `relight_fluid` and
  `relight_edit` a solve again because a write dropped the last one, which ran
  while it landed: the fluid simulation's step (fluid and fire), or any other
  write (an Edit, a Command, an undo, a plant). An Edit or a fluid relights
  incrementally and never queues a solve itself. Above level 0, `generate_*` and
  `mesh_*`: `first` for a Chunk that was not held and the mesh it then needs;
  `fluid` and `edit` for one regenerated because that writer changed a level-0
  Chunk under it, and the meshes of it and its face neighbours that follow;
  `reload` the same for an edited level-0 Chunk leaving level 0's store or
  coming back from the save; `finer` for a finer level's Chunk under it
  regenerated and changed, which happens only in a saved World; and `mesh_moved`
  for a mesh released, cancelled or landed outside `keep` as the anchor moved,
  built again. A neighbour arriving queues no coarse mesh: the mesh waits for
  all six and is counted once, as `first`. At level 1, `children_generated` is
  the level-0 Chunks its jobs generated because level 0 did not hold them,
  `children_in_load` those of them inside level 0's load extent, which level 0
  generates again, and `jobs_in_load` the jobs that generated at least one. They
  are counted as dispatched, so a job a move cancels before it runs is counted
  here and not in `*_run`. `streaming.json` reports each, per level, under
  `counts`: over the measured phase, per second and per Chunk generated at that
  level. Above level 0, `generate_wall_ms` and `mesh_wall_ms` are the jobs' wall
  time on their worker since the World opened, which `*_cpu_ms` falls short of
  when a worker waits; they are empty at level 0. `given_holes` and
  `given_ranked` count the generate jobs the LOD scheduler gave the level in its
  holes pass, coarsest level first, and by priority; `due_ticks` the ticks the
  level was due, and `starved_ticks` those of them in which the limit ran out
  and it got no job, whether or not it had work left. `streaming.json` reports
  these four under `counts` too. `lod_ticks`, `lod_busy_ticks` and `lod_free`,
  the same on every row, are the LOD scheduler's ticks since the World opened,
  those of them that began with a level-0 job in flight and so ran on the busy
  limit, and the generate slots free as the last tick's dispatch began. Worker
  CPU across every stage is each level's `*_cpu_ms` plus `fluid_cpu_ms`.
- `frames.gpu.csv`, under `--instruments gpu` only, has GPU timestamps per
  frame: `frame_start`, `frame_end`, and per camera order `view_start`,
  `prepass_end`, `main_start`, `opaque_end`, `main_end` and `view_end`, in
  milliseconds since `frame_start`. Apple GPUs sample timestamps only at encoder
  boundaries, so each marker is an empty compute pass dispatching one workgroup
  between two of Bevy's passes. A marker is ordered by the schedule: work the
  GPU overlaps across one is charged to whichever side it ends on, and systems
  outside Bevy's sets can fall on either side of `view_start`, so shared work
  can land in either camera's view. The sun's cascades are drawn inside the
  prepass set, before `prepass_end`, but the GPU overlaps them with what
  follows, so no marker pair can bracket them: their cost is the GPU frame's
  difference under the `no-shadows` switch. `prepass_end` to `main_start`,
  `setup_ms` in `streaming.json`, is indirect parameter builds and the shadow
  work that overlaps into them. About 20% of frames return an earlier frame's
  value for the last markers; those cells are left empty, and `streaming.json`
  reports how many frames have a `frame_end`.
