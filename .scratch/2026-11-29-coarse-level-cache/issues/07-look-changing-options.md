# 07: The look-changing options, if the exact savings run out

Status: wontfix

Blocked by: 05, 09

Spec: [Coarse-level cache](../spec.md).

## What to do

Only if 05 and 06 leave the new-World fill short of the load-time spec's Q2
target and no exact saving is left (Q24). Two options from that spec:

- Skip the bridge search on the coarse levels: a river at distance shows no
  bridge until level 0 reaches it.
- Clear whole Settlement outlines in canopy cover, rather than the columns a
  Settlement's layout covers: no tree stands anywhere inside a town's
  outline at distance.
- Build level 1 from columns, as levels 3 and up are (04's C, Q34): no cave
  mouth or overhang is drawn past level 0, about 128 m out.

## Acceptance

- Before/after captures of a bridge and of a town at distance, for the user
  to approve, before either is built.
- Then, for each the user approves: a test of what it changes and what it
  does not, and its own A/B per the spec.

## Comments

2026-11-29: dropped (Q36). Each option draws something wrong at distance
that changes as the Player nears it, in every session, to shorten a wait
paid once per new World and on flying into land not seen before; the cache
(03) already took the one that repeats, a return, from 32.5 s to 12.3 s.
Skipping bridges leaves a road ending at a river until level 0 reaches it,
whole outlines show a town's clearing wider than the town, and level 1 from
columns draws no cave mouth or overhang about 128 m past level 0.
