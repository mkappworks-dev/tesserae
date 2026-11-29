# 01: Generate each coarse level's surface band first

Status: wontfix

Blocked by: 03

Spec: [Coarse-level load time](../spec.md).

## Idea

At the High preset a new or returning World shows its land past level 0 only
after 15 to 25 s. Each coarse level holds a block of Chunks 6 up and 6 down
around the Player, and most of them are sky or solid rock: on the user's World
at 25 s, of level 1's 2942 meshed Chunks 83% were uniform and 27% had anything
to draw (levels 2 to 4: 42 to 70% uniform, 19 to 26% drawn). They go through
the same job queue as the surface, which is not ordered surface first, so a
surface Chunk near the Player waits behind sky above it.

Ordering each level's Chunks that cross the ground before the sky and the deep
rock could show most of the landscape in about a quarter of the time.

## Decided

- The surface is read from the coarser level already sent (Q3): the
  children of a coarse Chunk neither all air nor all rock go first; the
  children of a uniform one after, never skipped.
- Across levels (Q4): the surface of levels 5 to 1, coarsest first, then
  their sky and rock, in place of the holes pass's level at a time.
- 06's hold-back rules stay as they are (Q6).

## Acceptance

- A unit test per rule beside `walk`'s, and one that a surface Chunk is sent
  before its sky neighbour is generated.
- 06's and 08's tests pass.
- Time to each level shown, A/B against `main` per the spec, Q1; level 0's
  settle no worse than noise.

## Comments

2026-11-28: 03 measured the ground at about 90% of the generate time, so it
would wait for almost all of it anyway (spec, Q10).
