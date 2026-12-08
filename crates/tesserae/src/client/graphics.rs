//! The Graphics preference: which effects draw, a cost the Player chooses apart from Distance. In
//! `dev` and `profiling` builds `TESSERAE_GRAPHICS=low|medium|high` chooses its preset instead.

use bevy::pbr::ScreenSpaceAmbientOcclusionQualityLevel;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::anti_alias::AntiAliasing;
use super::profile::Preferences;

pub(super) fn plugin(_app: &mut App) {
    #[cfg(any(feature = "dev", feature = "profiling"))]
    if let Ok(var) = std::env::var("TESSERAE_GRAPHICS") {
        match parse(&var) {
            Some(preset) => {
                _app.insert_resource(Switch(preset));
            }
            None => warn!("TESSERAE_GRAPHICS ignored: {var:?} is not low, medium or high"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GraphicsPreset {
    Low,
    #[default]
    Medium,
    High,
    Custom,
}

impl GraphicsPreset {
    pub(crate) const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Custom];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Custom => "Custom",
        }
    }
}

/// Which effects draw. The grade always does, so it has no switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Effects {
    pub bloom: bool,
    pub sway: bool,
    pub ambient_occlusion: bool,
    pub light_shafts: bool,
}

impl Effects {
    const LOW: Self = Self {
        bloom: false,
        sway: false,
        ambient_occlusion: false,
        light_shafts: false,
    };
    const MEDIUM: Self = Self {
        bloom: true,
        sway: true,
        ambient_occlusion: true,
        light_shafts: false,
    };
    const HIGH: Self = Self {
        bloom: true,
        sway: true,
        ambient_occlusion: true,
        light_shafts: true,
    };
}

impl Default for Effects {
    fn default() -> Self {
        Self::MEDIUM
    }
}

/// One of [`Effects`]' switches, as Custom's toggles name them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    Bloom,
    Sway,
    AmbientOcclusion,
    LightShafts,
}

impl Effect {
    fn of(self, effects: &mut Effects) -> &mut bool {
        match self {
            Self::Bloom => &mut effects.bloom,
            Self::Sway => &mut effects.sway,
            Self::AmbientOcclusion => &mut effects.ambient_occlusion,
            Self::LightShafts => &mut effects.light_shafts,
        }
    }
}

/// Absent from a profile saved before it, which reads as Medium.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Graphics {
    pub preset: GraphicsPreset,
    /// Custom's own toggles, kept while a preset is chosen.
    pub custom: Effects,
}

impl Graphics {
    pub(crate) fn effects(self) -> Effects {
        match self.preset {
            GraphicsPreset::Low => Effects::LOW,
            GraphicsPreset::Medium => Effects::MEDIUM,
            GraphicsPreset::High => Effects::HIGH,
            GraphicsPreset::Custom => self.custom,
        }
    }

    /// Turns an effect on or off, which only Custom allows.
    pub(crate) fn set(&mut self, effect: Effect, on: bool) {
        if self.preset == GraphicsPreset::Custom {
            *effect.of(&mut self.custom) = on;
        }
    }
}

/// A switch that overrides the Graphics preference's preset.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(not(any(feature = "dev", feature = "profiling")), allow(dead_code))]
pub(in crate::client) struct Switch(pub GraphicsPreset);

#[cfg(any(feature = "dev", feature = "profiling", test))]
fn parse(var: &str) -> Option<GraphicsPreset> {
    match var {
        "low" => Some(GraphicsPreset::Low),
        "medium" => Some(GraphicsPreset::Medium),
        "high" => Some(GraphicsPreset::High),
        _ => None,
    }
}

/// What draws, from the preference, a switch and the anti-aliasing chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Drawn {
    pub bloom: bool,
    pub sway: bool,
    /// Bevy's SSAO reads single-sampled prepass textures and skips a multisampled camera, so MSAA
    /// turns it off.
    pub ambient_occlusion: Option<ScreenSpaceAmbientOcclusionQualityLevel>,
    pub light_shafts: bool,
}

pub(crate) fn drawn(preferences: &Preferences, switch: Option<&Switch>, aa: AntiAliasing) -> Drawn {
    let graphics = Graphics {
        preset: switch.map_or(preferences.graphics.preset, |s| s.0),
        ..preferences.graphics
    };
    let effects = graphics.effects();
    let quality = match graphics.preset {
        GraphicsPreset::High => ScreenSpaceAmbientOcclusionQualityLevel::Medium,
        GraphicsPreset::Low | GraphicsPreset::Medium | GraphicsPreset::Custom => {
            ScreenSpaceAmbientOcclusionQualityLevel::Low
        }
    };
    Drawn {
        bloom: effects.bloom && !diag("TESSERAE_DIAG_NO_BLOOM"),
        sway: effects.sway && !diag("TESSERAE_DIAG_NO_SWAY"),
        ambient_occlusion: (effects.ambient_occlusion
            && aa.msaa() == Msaa::Off
            && !diag("TESSERAE_DIAG_NO_AO"))
        .then_some(quality),
        light_shafts: effects.light_shafts && !diag("TESSERAE_DIAG_NO_SHAFTS"),
    }
}

/// A `profiling` build's switch that takes one effect away, to measure what it costs alone.
fn diag(_name: &str) -> bool {
    #[cfg(feature = "profiling")]
    return crate::profiling::switch(_name);
    #[cfg(not(feature = "profiling"))]
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use ScreenSpaceAmbientOcclusionQualityLevel as Q;

    fn with(preset: GraphicsPreset) -> Preferences {
        Preferences {
            graphics: Graphics {
                preset,
                ..default()
            },
            ..default()
        }
    }

    #[test]
    fn each_preset_draws_the_specs_table() {
        let table = |preset| drawn(&with(preset), None, AntiAliasing::Smaa);
        let row = |bloom, sway, ambient_occlusion, light_shafts| Drawn {
            bloom,
            sway,
            ambient_occlusion,
            light_shafts,
        };
        assert_eq!(table(GraphicsPreset::Low), row(false, false, None, false));
        assert_eq!(
            table(GraphicsPreset::Medium),
            row(true, true, Some(Q::Low), false)
        );
        assert_eq!(
            table(GraphicsPreset::High),
            row(true, true, Some(Q::Medium), true)
        );
        assert_eq!(
            Preferences::default().graphics.preset,
            GraphicsPreset::Medium
        );
    }

    #[test]
    fn custom_keeps_its_toggles_across_preset_changes_and_only_custom_sets_them() {
        let mut graphics = Graphics::default();
        graphics.set(Effect::Bloom, false);
        assert_eq!(graphics.custom, Effects::MEDIUM, "Medium sets nothing");
        graphics.preset = GraphicsPreset::Custom;
        graphics.set(Effect::Bloom, false);
        graphics.set(Effect::LightShafts, true);
        let mine = graphics.custom;
        for preset in [
            GraphicsPreset::Low,
            GraphicsPreset::High,
            GraphicsPreset::Custom,
        ] {
            graphics.preset = preset;
        }
        assert_eq!(graphics.effects(), mine);
        assert!(!mine.bloom && mine.light_shafts && mine.sway);
    }

    #[test]
    fn msaa_turns_ambient_occlusion_off_at_every_preset() {
        for preset in GraphicsPreset::ALL {
            let p = with(preset);
            assert_eq!(drawn(&p, None, AntiAliasing::Msaa4).ambient_occlusion, None);
        }
    }

    #[test]
    fn the_switch_chooses_the_preset_over_the_preference() {
        let p = with(GraphicsPreset::Low);
        assert_eq!(parse("high"), Some(GraphicsPreset::High));
        assert_eq!(parse("ultra"), None);
        let high = drawn(&p, Some(&Switch(GraphicsPreset::High)), AntiAliasing::Smaa);
        assert!(high.light_shafts);
    }
}
