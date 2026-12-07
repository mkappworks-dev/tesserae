# Assets live at the repository root and ship beside the binary

Bevy resolves its asset root as `BEVY_ASSET_ROOT`, else `CARGO_MANIFEST_DIR`,
else the directory holding the executable. For a workspace binary the middle
rule is wrong: under `cargo run -p tesserae` it resolves to `crates/tesserae`,
which would put `assets/` inside a crate directory. Assets are **CC0, not BSL**
— for the reason [ADR-0004](0004-terra-game-in-repo-real-game-out.md) exempts
`games/terra`: placeholder art a game developer cannot reuse is placeholder art
that does its job badly.

So `assets/` sits at the repository root, beside `crates/`. `.cargo/config.toml`
pins `BEVY_ASSET_ROOT` to the workspace root for every cargo-invoked run, and a
shipped binary, which has neither variable set, falls through to its own
directory and needs no configuration at all.

## Consequences

The decision lives in three places at once: the directory, the environment
variable in `.cargo/config.toml`, and the release archive's layout in
`build-and-publish.yml`. Changing any one alone produces a build that works in
development and finds nothing when shipped, or the reverse — and a release
archive is the last thing anyone tests. That coupling, not the directory choice,
is why this is an ADR.

Release archives therefore stage the binary and `assets/` under one top-level
directory rather than packing the binary flat. Extracting must not scatter two
entries into the user's working directory.

`cargo install tesserae` does not get assets, because they sit outside the crate
directory, and DESIGN.md lists crates.io as a distribution channel. Either the
crate `include`s them or crates.io becomes a source-only channel. Unresolved,
and it must be answered before the first release.

Look packs are not covered by this. They are a Player's Client-side data, never
Mods, and ship no shader code
([ADR-0041](0041-look-packs-are-data-not-shader-code.md)). `assets/` is the
engine's own default content only.

The engine's own shaders are not assets either — they are embedded in the binary
with `embedded_asset!`, as `bevy_pbr`'s are, so they are watched by
`embedded_watcher` rather than `file_watcher`. A shader that stops hot-reloading
after being moved between the two is the expected form of this mistake.

## Bundled UI fonts (2026-10-29)

Aileron Regular, SemiBold and Bold are bundled unchanged under `assets/fonts/`
and embedded for deterministic UI startup. The designer dedicates these fonts to
the public domain under CC0, consistent with this directory's existing rule. The
menu reference uses the same faces. The default Font asset is also replaced with
Aileron Regular so HUD and save dialogs use the same family. See
[asset provenance](../../assets/README.md#bundled-ui-fonts).

## Fonts under the SIL Open Font License

Amended 2026-11-06, from the phase 15 spec's ticket 23. `assets/` may also hold
fonts under the SIL Open Font License 1.1, each with its licence text in a file
beside it, as the licence requires of every copy. Everything else in `assets/`
stays CC0. The OFL permits bundling, modification and commercial use, and binds
only the font itself, so a Game built on Tesserae is not bound by it; a modified
font must not reuse a Reserved Font Name, and Inter declares none.

The interface's body face is Inter 4.1's variable font, `InterVariable.ttf`,
unchanged from the official release and embedded as Aileron was, so every weight
the approved prototype uses renders exactly. It also replaces Bevy's default
Font asset for HUD text and save dialogs. Aileron SemiBold stays for the
wordmark only, and Aileron Regular and Bold are no longer bundled. See
[asset provenance](../../assets/README.md#bundled-ui-fonts).
