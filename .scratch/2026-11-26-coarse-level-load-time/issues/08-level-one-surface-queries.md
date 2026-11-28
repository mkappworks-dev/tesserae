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
