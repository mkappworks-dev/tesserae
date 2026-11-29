# 02: An ADR that amends ADR-0011 for the coarse-level cache

Status: done

Blocked by: 01

Spec: [Coarse-level cache](../spec.md).

## What to do

Write a new ADR in `docs/adr/`, `Status: proposed`, from 01's numbers: a
coarse Chunk nothing changed reaches may be read from a disposable cache
beside the World instead of generated, keyed by everything it depends on.
ADR-0011 gains a short "Amended by" section pointing at it. It says where
the cache lives, what its key is, what it costs on disk, and what it does
not change: coarse Chunks are still derived, never saved and never edited.

## Acceptance

- The user approves the ADR (`Status: accepted`) before 03 is built.

## Comments

2026-11-29: ADR-0040, accepted by the user with Q25 to Q29 (spec).
