//! The effects the Graphics preset chooses and the Look sets the strength of: bloom on the World
//! camera, and light shafts through the sun's shadow map near the Eye.

use bevy::light::{FogVolume, VolumetricFog, VolumetricLight};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use tesserae_core::sky::LightSource;

use super::anti_alias;
use super::camera::MainCamera;
use super::graphics::{self, Switch};
use super::look::CurrentLook;
use super::profile::Preferences;
use super::sky::SkyNow;
use crate::session::SessionApp;

/// Shafts are a near effect: they raymarch the sun's shadow map, whose last cascade ends here.
const SHAFT_REACH_M: f32 = 150.0;
/// How far the volume reaches above and below the Eye: about a canopy. A ray into open sky crosses
/// all of the lit volume and glows round the sun; a flat slab keeps that path short.
const SHAFT_HALF_HEIGHT_M: f32 = 12.0;
/// Every pixel in the volume marches all of them: 16 cost 2.85 ms on High's `flight`, over its
/// 2 ms budget, and 8 cost 1.5 ms with no banding, only a slightly mottled glow.
const SHAFT_STEPS: u32 = 8;
/// Thin: scattering blocks light as it lends it, and across the volume's width any thicker fog
/// hides the sky behind a canopy. The Look's strength brightens the shafts instead of thickening them.
const SHAFT_DENSITY: f32 = 0.004;
/// How brightly the sun lights that thin fog at strength 1, chosen on captures: beams through a
/// canopy, and a light glow round the sun in open sky.
const SHAFT_LIGHT: f32 = 4.0;
/// The sun's height, as the sine of its elevation, over which the shafts fade in: none below
/// about 5° and all from about 20°.
const SHAFT_FADE: [f32; 2] = [0.087, 0.342];

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<ShaftTuning>()
        .add_session_systems(PostUpdate, (bloom, shafts));
}

/// The volume's half height and light, overridable under `dev` by `TESSERAE_SHAFT_HALF_HEIGHT_M`
/// and `TESSERAE_SHAFT_LIGHT` for tuning on captures.
#[derive(Resource)]
struct ShaftTuning {
    half_height_m: f32,
    light: f32,
}

impl Default for ShaftTuning {
    fn default() -> Self {
        #[allow(unused_mut)]
        let mut tuning = Self {
            half_height_m: SHAFT_HALF_HEIGHT_M,
            light: SHAFT_LIGHT,
        };
        #[cfg(feature = "dev")]
        {
            let read = |name| std::env::var(name).ok().and_then(|v| v.parse().ok());
            if let Some(v) = read("TESSERAE_SHAFT_HALF_HEIGHT_M") {
                tuning.half_height_m = v;
            }
            if let Some(v) = read("TESSERAE_SHAFT_LIGHT") {
                tuning.light = v;
            }
        }
        tuning
    }
}

fn drawn(preferences: &Preferences, switch: Option<&Switch>, hdr: bool) -> graphics::Drawn {
    let mut drawn = graphics::drawn(preferences, switch, anti_alias::chosen(preferences));
    // Bloom reads the HDR main texture; an LDR camera has none.
    drawn.bloom &= hdr;
    drawn
}

type BloomCamera<'a> = (Entity, Option<&'a Bloom>, Has<bevy::camera::Hdr>);

fn bloom(
    mut commands: Commands,
    (preferences, switch, look): (Res<Preferences>, Option<Res<Switch>>, Res<CurrentLook>),
    camera: Option<Single<BloomCamera, With<MainCamera>>>,
) {
    let Some(camera) = camera else {
        return;
    };
    let (entity, now, hdr) = *camera;
    // At intensity 0 Bevy would still run the whole mip chain for nothing.
    let wanted =
        (drawn(&preferences, switch.as_deref(), hdr).bloom && look.0.bloom > 0.0).then(|| Bloom {
            intensity: look.0.bloom,
            ..Bloom::NATURAL
        });
    match (wanted, now) {
        (Some(wanted), Some(now)) if now.intensity == wanted.intensity => {}
        (Some(wanted), _) => {
            commands.entity(entity).insert(wanted);
        }
        (None, Some(_)) => {
            commands.entity(entity).remove::<Bloom>();
        }
        (None, None) => {}
    }
}

/// The fog volume the shafts are drawn inside, kept round the Eye.
#[derive(Component)]
struct ShaftVolume;

/// How strongly the sun's shafts show now: the Look's strength, faded as the sun nears the
/// horizon, and none by the moon's light.
pub(crate) fn shaft_strength(look: f32, sky: &tesserae_core::sky::SkyState) -> f32 {
    if sky.light_source != LightSource::Sun {
        return 0.0;
    }
    let [from, to] = SHAFT_FADE;
    let t = ((sky.toward_sun[1] - from) / (to - from)).clamp(0.0, 1.0);
    look * t * t * (3.0 - 2.0 * t)
}

#[allow(
    clippy::type_complexity,
    reason = "one system owns the camera's fog, the sun's flag and the volume together"
)]
fn shafts(
    mut commands: Commands,
    (preferences, switch, look, sky, tuning): (
        Res<Preferences>,
        Option<Res<Switch>>,
        Res<CurrentLook>,
        Option<Res<SkyNow>>,
        Res<ShaftTuning>,
    ),
    camera: Option<Single<(Entity, &GlobalTransform, Has<VolumetricFog>), With<MainCamera>>>,
    lights: Query<(Entity, Has<VolumetricLight>), With<DirectionalLight>>,
    mut volumes: Query<(Entity, &mut Transform, &mut FogVolume), With<ShaftVolume>>,
) {
    let Some(camera) = camera else {
        return;
    };
    let (entity, eye, has_fog) = *camera;
    let strength = sky.map_or(0.0, |sky| shaft_strength(look.0.shafts, &sky.0));
    let on = drawn(&preferences, switch.as_deref(), true).light_shafts && strength > 0.0;
    if !on {
        if has_fog {
            commands.entity(entity).remove::<VolumetricFog>();
        }
        for (light, flagged) in &lights {
            if flagged {
                commands.entity(light).remove::<VolumetricLight>();
            }
        }
        for (volume, ..) in &volumes {
            commands.entity(volume).despawn();
        }
        return;
    }
    if !has_fog {
        commands.entity(entity).insert(VolumetricFog {
            // Bevy's 0.1 lights the whole volume grey; shafts want only the sun's light.
            ambient_intensity: 0.0,
            step_count: SHAFT_STEPS,
            jitter: 0.5,
            ..default()
        });
    }
    for (light, flagged) in &lights {
        if !flagged {
            commands.entity(light).insert(VolumetricLight);
        }
    }
    let place = Transform::from_translation(eye.translation()).with_scale(Vec3::new(
        2.0 * SHAFT_REACH_M,
        2.0 * tuning.half_height_m,
        2.0 * SHAFT_REACH_M,
    ));
    let light = tuning.light * strength;
    match volumes.single_mut() {
        Ok((_, mut transform, mut volume)) => {
            transform.set_if_neq(place);
            if volume.light_intensity != light {
                volume.light_intensity = light;
            }
        }
        Err(_) => {
            commands.spawn((
                ShaftVolume,
                FogVolume {
                    density_factor: SHAFT_DENSITY,
                    // Scattering only: absorbing fog darkens the shade between the shafts.
                    absorption: 0.0,
                    // Mostly forward, so the shafts show looking toward the sun.
                    scattering_asymmetry: 0.8,
                    light_intensity: light,
                    ..default()
                },
                place,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tesserae_core::sky::SkyState;

    fn sky(source: LightSource, sun_y: f32) -> SkyState {
        SkyState {
            light_source: source,
            toward_sun: [0.0, sun_y, (1.0 - sun_y * sun_y).sqrt()],
            ..super::super::sky::SkyNow::default().0
        }
    }

    #[test]
    fn the_shafts_fade_toward_the_horizon_and_are_gone_at_night() {
        assert_eq!(shaft_strength(1.0, &sky(LightSource::Moon, 0.9)), 0.0);
        assert_eq!(shaft_strength(1.0, &sky(LightSource::Sun, 0.05)), 0.0);
        assert_eq!(shaft_strength(1.0, &sky(LightSource::Sun, 0.9)), 1.0);
        let low = shaft_strength(1.0, &sky(LightSource::Sun, 0.2));
        assert!(low > 0.0 && low < 1.0);
        assert_eq!(shaft_strength(0.5, &sky(LightSource::Sun, 0.9)), 0.5);
    }
}
