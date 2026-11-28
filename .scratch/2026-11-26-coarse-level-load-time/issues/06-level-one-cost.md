# 06: Find where level 1's generate time goes

Status: ready-for-agent

Spec: [Coarse-level load time](../spec.md).

## What to do

A level-1 Chunk that is not uniform costs about 17 ms to generate, against
about 3.6 ms at levels 3 and 4, and level 1 is 42% of the coarse generate
time at High (03). Profile its job on the workers during a fill: the eight
level-0 Chunks it is downsampled from, `agree`, the trees and Structures
stood on it, the seam openings.

## Acceptance

- A breakdown of the job's time in Comments, from a sampled profile of the
  spec's World at High.
- A proposed fix per large part, with what it would change on screen; the
  user picks before any is built.

## Comments
