# Display-referred colours are pre-compensated through the tonemapper

Status: accepted.

## Context

Until the Look overhaul the cameras were LDR, and Bevy tonemapped inside each
material's shader. Some colours skipped it: the sky's zenith was shown as
authored, and the stars added in screen colour. The fog went through it, so
`TONEMAP_DARKENING_SRGB` lifted the fog colour to make up for the tonemapper's
darkening and meet the untonemapped clear colour.

Bloom, white balance and the sectional grade need an HDR camera, and under `Hdr`
one full-screen pass tonemaps every pixel, sky included. Every colour authored
as what the eye should see, the Biomes' sky pairs over the Day curve, the stars,
the underwater clear and fog colours, would come out darker and greyer than
authored. Turning HDR on would change the picture before any Look was applied,
and every approved sky capture would need tuning again.

## Decision

**A colour authored as seen on screen is pre-compensated: the engine feeds the
tonemapper the colour that comes out as the authored one.** `render::tonemap`
holds TonyMcMapface on the CPU, read from the very LUT Bevy draws with, with the
Look's global exposure and post-saturation, and inverts it by Gauss-Newton. It
is re-run whenever the Sky state or the Look changes the colours or the curve.

- **Compensated:** the sky's zenith and water's copy of it; the stars, by a
  per-channel gain over the zenith, since they add in screen colour; the
  underwater clear and fog colours. `TONEMAP_DARKENING_SRGB` is gone.
- **Not compensated:** whatever is meant as light or albedo. The sun and moon
  discs, above white on purpose; the clouds, lit in radiance; Material textures;
  water's body colour, which comes from absorption. The air's fog and the sky's
  horizon already went through the tonemapper and are unchanged.
- **Out of reach:** a colour the tonemapper cannot produce is clamped to the
  nearest it can and warned once.
- **The hand camera stays LDR**, tonemapped in its own shader and blended over
  the World, and is not graded.

## Consequences

- HDR changed nothing on screen: Terra's 1,056 sky colours come back within
  0.5/255, and the land views measured mean CIELAB ΔE 0.1 to 0.4 against the LDR
  picture.
- Authors keep authoring sky and fog colours as they want them seen, at every
  Graphics preset.
- The compensation follows the global grade but not white balance or the
  sectional grade; a Look that sets those shifts the sky with the land, which is
  the grade's point.
- A new screen-composed colour must go through `render::tonemap` or it comes out
  darker than authored; a test over every colour Terra authors catches drift for
  the existing ones.
- Changing the tonemapper means changing the CPU copy with it. Reading the LUT
  Bevy uses keeps the two from diverging silently.
