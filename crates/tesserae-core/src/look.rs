//! A Game's Look: the values that grade the finished picture and set how strongly each effect
//! draws. Plain data, so a Look pack can later replace it on one Client without code. Which
//! effects draw at all is the Player's Graphics preset, never the Look.

use crate::worldgen::ParamError;

/// One tonal range's part of the grade, as Bevy's `ColorGradingSection`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Section {
    pub saturation: f32,
    pub contrast: f32,
    pub gamma: f32,
    pub gain: f32,
    pub lift: f32,
}

impl Section {
    pub const NEUTRAL: Section = Section {
        saturation: 1.0,
        contrast: 1.0,
        gamma: 1.0,
        gain: 1.0,
        lift: 0.0,
    };
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    /// In EV: +1 doubles the light.
    pub exposure: f32,
    /// White balance, -1 (cool) to 1 (warm), and green to magenta.
    pub temperature: f32,
    pub tint: f32,
    /// A turn of every hue, in degrees.
    pub hue_deg: f32,
    /// Saturation after the tonemapper.
    pub post_saturation: f32,
    pub shadows: Section,
    pub midtones: Section,
    pub highlights: Section,
    /// Bloom's intensity, as Bevy's `Bloom::intensity`.
    pub bloom: f32,
    /// How far plants lean in the Wind, 1 the engine's.
    pub sway: f32,
    /// How strongly the sun's shafts show, 1 the engine's.
    pub shafts: f32,
}

impl Look {
    /// The picture as authored: no grade, and each effect at the engine's strength.
    pub const NEUTRAL: Look = Look {
        exposure: 0.0,
        temperature: 0.0,
        tint: 0.0,
        hue_deg: 0.0,
        post_saturation: 1.0,
        shadows: Section::NEUTRAL,
        midtones: Section::NEUTRAL,
        highlights: Section::NEUTRAL,
        bloom: 0.15,
        sway: 1.0,
        shafts: 1.0,
    };

    /// Every field inside its bounds; `field` names it as a Mod author writes it.
    pub fn validate(&self) -> Result<(), ParamError> {
        let check = |value: f32, range: std::ops::RangeInclusive<f32>, field, rule| {
            if range.contains(&value) {
                Ok(())
            } else {
                Err(ParamError { field, rule })
            }
        };
        check(
            self.exposure,
            -4.0..=4.0,
            "look.exposure",
            "must be from -4 to 4",
        )?;
        check(
            self.temperature,
            -1.0..=1.0,
            "look.temperature",
            "must be from -1 to 1",
        )?;
        check(self.tint, -1.0..=1.0, "look.tint", "must be from -1 to 1")?;
        check(
            self.hue_deg,
            -180.0..=180.0,
            "look.hue-deg",
            "must be from -180 to 180",
        )?;
        check(
            self.post_saturation,
            0.0..=2.0,
            "look.post-saturation",
            "must be from 0 to 2",
        )?;
        for (section, names) in [
            (&self.shadows, SHADOWS),
            (&self.midtones, MIDTONES),
            (&self.highlights, HIGHLIGHTS),
        ] {
            check(
                section.saturation,
                0.0..=2.0,
                names[0],
                "must be from 0 to 2",
            )?;
            check(
                section.contrast,
                0.5..=2.0,
                names[1],
                "must be from 0.5 to 2",
            )?;
            check(section.gamma, 0.5..=2.0, names[2], "must be from 0.5 to 2")?;
            check(section.gain, 0.5..=2.0, names[3], "must be from 0.5 to 2")?;
            check(
                section.lift,
                -0.5..=0.5,
                names[4],
                "must be from -0.5 to 0.5",
            )?;
        }
        check(self.bloom, 0.0..=1.0, "look.bloom", "must be from 0 to 1")?;
        check(self.sway, 0.0..=2.0, "look.sway", "must be from 0 to 2")?;
        check(self.shafts, 0.0..=2.0, "look.shafts", "must be from 0 to 2")
    }
}

impl Default for Look {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

const SHADOWS: [&str; 5] = [
    "look.shadows.saturation",
    "look.shadows.contrast",
    "look.shadows.gamma",
    "look.shadows.gain",
    "look.shadows.lift",
];
const MIDTONES: [&str; 5] = [
    "look.midtones.saturation",
    "look.midtones.contrast",
    "look.midtones.gamma",
    "look.midtones.gain",
    "look.midtones.lift",
];
const HIGHLIGHTS: [&str; 5] = [
    "look.highlights.saturation",
    "look.highlights.contrast",
    "look.highlights.gamma",
    "look.highlights.gain",
    "look.highlights.lift",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_neutral_look_is_valid_and_each_bound_names_its_field() {
        assert_eq!(Look::NEUTRAL.validate(), Ok(()));
        let field = |look: Look| look.validate().unwrap_err().field;
        assert_eq!(
            field(Look {
                exposure: 5.0,
                ..Look::NEUTRAL
            }),
            "look.exposure"
        );
        assert_eq!(
            field(Look {
                highlights: Section {
                    lift: 0.9,
                    ..Section::NEUTRAL
                },
                ..Look::NEUTRAL
            }),
            "look.highlights.lift"
        );
        assert_eq!(
            field(Look {
                bloom: f32::NAN,
                ..Look::NEUTRAL
            }),
            "look.bloom"
        );
    }
}
