# 08: Ask each level-0 column's surface once per level-1 job

Status: ready-for-agent

Blocked by: 05

Spec: [Coarse-level load time](../spec.md).

## What to do

Proposal B of 06. After 07, level 1 is about 40% of the coarse fill at
High, and its job spends most of its time in its tree Impostors
(`tree_parts`, `cell_plants`) and the Structures near it, which ask level 0
for the same columns' surface (`surface_height_m`, `Drainage::wet`) again.
Keep each column's answer for the length of one job, so a column is asked
once. Nothing changes on screen.

Profile first with `/tmp/coarse-load/tools/sample-run.sh` and
`sample-tree.py`, as 06 did, to confirm the repeats before building.

## Acceptance

- Coarse Chunks bit-identical with and without the change: a test.
- Level 1's generate time per Chunk, and time to each level shown, A/B
  against the branch before it per the spec, Q1, at the thread count 05
  chose.

## Comments

2026-11-29: `sample` of the 5 async workers from 12 to 37 s of a fill at
`a9b8da01`, the spec's World at High, in `/tmp/coarse-load/sample08`: 45 155
samples in coarse jobs.

| Where                                               | Share |
| --------------------------------------------------- | ----- |
| Bridge searches (`crossing`), every caller          | 35%   |
| - asked by level 1's Impostors (`cell_plants`)      | 29%   |
| - their `Drainage::wet`                             | 30%   |
| Canopy cover, levels 2 and up                       | 26%   |
| Settlement layout (`lay_out`), every caller         | 22%   |
| The ground itself (`generate_coarse`)               | 19%   |

- The repeats are not across a job's passes: `tree_parts` already keeps
  each column's ground, and a cell's Structure is worked out once
  (`Layouts::structure`). A probe counted 11 000 bridge cells worked out per
  fill, 9 300 of them distinct (two workers on one cell at once), about 7.5
  ms each, 82 s of worker time, none forgotten.
- Inside one bridge search each 1 m point's drainage is asked about six
  times: its own column, as each of its four neighbours' water reach in
  `contained_of`, and again for its water level (`level_m`). The search
  keeps heights (`Heights`) but not water levels or columns.

2026-11-29: the user picked keeping each column for one bridge search, then
canopy cover laying out only the Settlements near a column it asks (Q20 to
Q22). The first, five rounds against `a9b8da01`, 5 threads, offscreen, sides
taking turns, host load 5 to 11, in `/tmp/coarse-load/s08a`:

| Side      | Levels 2-4 shown   | Level 0 settled | Level 1 generate   |
| --------- | ------------------ | --------------- | ------------------ |
| before    | 43.6 - 48.9 (46.9) | 6.8 - 7.8 (7.1) | 100 - 115 s (110)  |
| one asked | 35.2 - 40.0 (37.0) | 4.1 - 4.6 (4.3) | 71 - 81 s (74)     |

| Side      | Frame median / p99, 10-40 s | After the fill |
| --------- | --------------------------- | -------------- |
| before    | 6.7 - 7.9 / 16.0 - 18.8 ms  | 6.2 / 12.3 ms  |
| one asked | 7.6 - 9.8 / 18.3 - 30.8 ms  | 6.3 / 12.3 ms  |

- The fill ends 21% sooner and level 0 settles 2.8 s sooner; level 1's
  generate time falls by a third, the workers' CPU by 9%.
- The frame is 0.8 ms slower at the median and 3 ms at the p99 while the
  fill runs, in every round, as more lands each second (07); the main
  thread's CPU share falls, so it is the render side. After the fill it is
  unchanged.
- Test: `keeping_a_searchs_columns_changes_no_bridge`, every bridge cell of
  a river World at 1 m and 0.5 m searched with each column kept and asked
  afresh.
