//! Terra's sky colours keep what is seen under HDR: what `sky.wesl` composes in screen colour,
//! pre-compensated, comes back through the tonemapper as authored.

use tesserae_core::SkyFog;
use tesserae_core::sky::{Air, SkyInputs, sky_state};

use super::loaded;
use crate::render::sky::zenith;
use crate::render::tonemap::{self, srgb_apart};

#[test]
fn every_terra_sky_and_star_comes_back_through_the_tonemapper_as_authored() {
    let (_install, loaded) = loaded("terra", 1.0);
    let sky = loaded.sky.expect("Terra declares a sky");
    let world = loaded.world.expect("Terra declares its World");
    let t = tonemap::for_tests();
    let linear = |c: [f32; 3]| {
        let l = bevy::color::Color::srgb(c[0], c[1], c[2]).to_linear();
        [l.red, l.green, l.blue]
    };
    let srgb = |b: [u8; 3]| b.map(|v| f32::from(v) / 255.0);
    let airs: Vec<SkyFog> = std::iter::once(SkyFog::DEFAULT)
        .chain(world.biomes.as_slice().iter().filter_map(|b| b.sky_fog))
        .collect();
    let (mut checked, mut out_of_reach, mut worst) = (0, Vec::new(), 0.0f32);
    for air in &airs {
        for step in 0..96 {
            let state = sky_state(&SkyInputs {
                hour: step as f32 * 0.25,
                moon_phase: 0,
                seconds: 0.0,
                sky: Some(&sky),
                air: Air {
                    sky: srgb(air.sky),
                    fog: srgb(air.fog),
                    underground: 0.0,
                    cloud_scale: 1.0,
                },
            });
            let authored = linear(state.sky);
            let given = zenith(state.sky, Some(&t)).truncate().to_array();
            let apart = srgb_apart(t.apply(given), authored);
            checked += 1;
            if apart > 1.0 / 255.0 {
                // Out of reach: the nearest it reaches, which the inverse's own check reports.
                assert!(!t.inverse(authored).reached, "{:?} at {step}", state.sky);
                out_of_reach.push((state.sky, apart));
            }
            worst = worst.max(apart);
            if state.stars > 0.0 {
                // A faint star, added after the tonemapper before and before it now.
                let star = 0.02 * state.stars;
                let before = authored.map(|c| c + star);
                let gain = t.gain_over(given);
                let now = t.apply([0, 1, 2].map(|c| given[c] + star * gain[c]));
                assert!(
                    srgb_apart(now, before) <= 1.0 / 255.0,
                    "a star over {:?} at {step}: {:.2}/255, stars {}",
                    state.sky,
                    srgb_apart(now, before) * 255.0,
                    state.stars
                );
            }
        }
    }
    eprintln!(
        "{checked} skies, {} out of reach, worst {:.2}/255: {:?}",
        out_of_reach.len(),
        worst * 255.0,
        out_of_reach.iter().take(5).collect::<Vec<_>>()
    );
    assert!(out_of_reach.len() * 20 <= checked, "most are reached");
}
