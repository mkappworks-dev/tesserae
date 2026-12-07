//! TonyMcMapface on the CPU, read from the very LUT Bevy draws with, so the few colours that are
//! composed in screen colour can be pre-compensated through it: under HDR one pass tonemaps every
//! pixel, and a colour that skipped the tonemapper before would otherwise come out darker and
//! greyer than authored.

use bevy::core_pipeline::tonemapping::TonemappingLuts;
use bevy::image::Image;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

/// The LUT's side, as `tonemapping.wesl`'s `TONY_MC_MAPFACE_LUT_DIMS`.
const DIMS: usize = 48;

/// What `in` comes out as through Bevy's `tone_mapping` with TonyMcMapface, before the target's
/// sRGB encoding: global exposure, the LUT, then post-saturation. The sectional grade and white
/// balance are left out; a Look that sets them is not pre-compensated for.
#[derive(Resource, Clone)]
pub struct Tonemapper {
    lut: Vec<[f32; 3]>,
    /// `ColorGrading::global`'s exposure, in EV.
    pub exposure: f32,
    pub post_saturation: f32,
}

/// What [`Tonemapper::inverse`] found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inverse {
    pub colour: [f32; 3],
    /// Whether the tonemapper reaches the colour asked for within 1/255 of sRGB; if not, `colour`
    /// is the nearest it does.
    pub reached: bool,
}

pub(super) fn plugin(app: &mut App) {
    if hdr() {
        app.add_systems(Update, build.run_if(not(resource_exists::<Tonemapper>)));
    }
}

/// Whether the World camera renders HDR, so one pass tonemaps every pixel and what is composed
/// in screen colour is pre-compensated: [`Tonemapper`] exists only then. `TESSERAE_DIAG_LDR` in a
/// `profiling` build turns it off, to measure what it costs.
pub fn hdr() -> bool {
    #[cfg(feature = "profiling")]
    return !crate::profiling::switch("TESSERAE_DIAG_LDR");
    #[cfg(not(feature = "profiling"))]
    true
}

/// `srgb` as authored, or, under HDR, what the tonemapper must be given to show it, still
/// sRGB-encoded (and so possibly past 1). One out of the tonemapper's reach is the nearest it
/// reaches, and is reported once.
pub fn shown_as(tonemapper: Option<&Tonemapper>, srgb: [f32; 3]) -> [f32; 3] {
    let Some(tonemapper) = tonemapper else {
        return srgb;
    };
    let [r, g, b] = srgb;
    let linear = Color::srgb(r, g, b).to_linear();
    let inverse = tonemapper.inverse([linear.red, linear.green, linear.blue]);
    if !inverse.reached {
        warn_once!("The tonemapper cannot show {srgb:?}; drawing the nearest colour it can");
    }
    let [r, g, b] = inverse.colour;
    let out = Color::linear_rgb(r, g, b).to_srgba();
    [out.red, out.green, out.blue]
}

/// Once Bevy's LUT is in the main world, which Bevy keeps for render recovery.
fn build(mut commands: Commands, luts: Option<Res<TonemappingLuts>>, images: Res<Assets<Image>>) {
    let Some(image) = luts.and_then(|luts| images.get(&luts.tony_mc_mapface)) else {
        return;
    };
    match Tonemapper::from_lut(image) {
        Some(tonemapper) => commands.insert_resource(tonemapper),
        None => {
            warn_once!("TonyMcMapface's LUT is not a 48³ Rgb9e5 image; colours go uncompensated")
        }
    }
}

impl Tonemapper {
    pub fn from_lut(image: &Image) -> Option<Self> {
        let size = image.texture_descriptor.size;
        if image.texture_descriptor.format != TextureFormat::Rgb9e5Ufloat
            || [size.width, size.height, size.depth_or_array_layers] != [DIMS as u32; 3]
        {
            return None;
        }
        let data = image.data.as_ref()?;
        let lut = data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&texel| rgb9e5(u32::from_le_bytes(texel)))
            .collect::<Vec<_>>();
        (lut.len() == DIMS * DIMS * DIMS).then_some(Self {
            lut,
            exposure: 0.0,
            post_saturation: 1.0,
        })
    }

    /// Linear in, linear out, as the shader's `tone_mapping`.
    pub fn apply(&self, colour: [f32; 3]) -> [f32; 3] {
        let gain = 2f32.powf(self.exposure);
        let stimulus = colour.map(|c| c.max(0.0) * gain);
        let uv = stimulus.map(|s| {
            let compressed = s / (s + 1.0);
            (compressed * (DIMS as f32 - 1.0) / DIMS as f32 + 0.5 / DIMS as f32).clamp(0.0, 1.0)
        });
        let mapped = self.sample(uv);
        let luma = luminance(mapped);
        mapped.map(|c| luma + (c - luma) * self.post_saturation)
    }

    /// The linear colour the tonemapper shows as `seen`, linear: Gauss-Newton from a Reinhard
    /// guess, never below zero. A colour out of its reach comes back as the nearest it reaches.
    pub fn inverse(&self, seen: [f32; 3]) -> Inverse {
        let target = seen.map(|c| c.clamp(0.0, 1.0));
        let mut x = target.map(|c| (c / (1.0 - c).max(1e-3)).max(0.0));
        let error = |x: [f32; 3]| {
            let got = self.apply(x);
            [0, 1, 2].map(|i| got[i] - target[i])
        };
        let mut best = (x, size(error(x)));
        for _ in 0..64 {
            let e = error(x);
            if srgb_apart(self.apply(x), target) <= 0.5 / 255.0 {
                break;
            }
            // Forward differences; the LUT is piecewise linear, so a step spans a texel or two.
            let step = x.map(|c| (c * 1e-2).max(1e-4));
            let mut jacobian = [[0.0f32; 3]; 3];
            for j in 0..3 {
                let mut moved = x;
                moved[j] += step[j];
                let de = error(moved);
                for i in 0..3 {
                    jacobian[i][j] = (de[i] - e[i]) / step[j];
                }
            }
            let Some(delta) = solve(jacobian, e) else {
                break;
            };
            x = [0, 1, 2].map(|i| (x[i] - delta[i]).max(0.0));
            let now = size(error(x));
            if now < best.1 {
                best = (x, now);
            }
        }
        let colour = best.0;
        Inverse {
            colour,
            reached: srgb_apart(self.apply(colour), target) <= 1.0 / 255.0,
        }
    }

    /// Per channel, how much brighter a faint light added over `under` (linear, before
    /// tonemapping) must be to show as bright as it did added after it: the tonemapper's slope.
    pub fn gain_over(&self, under: [f32; 3]) -> [f32; 3] {
        // A faint star's own size, so the slope is the secant it rides, not the tangent.
        const STEP: f32 = 1e-2;
        let before = self.apply(under);
        [0, 1, 2].map(|c| {
            let mut moved = under;
            moved[c] += STEP;
            let slope = (self.apply(moved)[c] - before[c]) / STEP;
            if slope > 1e-6 { 1.0 / slope } else { 1.0 }
        })
    }

    /// Trilinear, as the GPU's linear sampler with clamp-to-edge.
    fn sample(&self, uv: [f32; 3]) -> [f32; 3] {
        let at = uv.map(|u| (u * DIMS as f32 - 0.5).clamp(0.0, DIMS as f32 - 1.0));
        let lo = at.map(|a| (a.floor() as usize).min(DIMS - 2));
        let f = [0, 1, 2].map(|i| at[i] - lo[i] as f32);
        let texel = |x: usize, y: usize, z: usize| self.lut[(z * DIMS + y) * DIMS + x];
        let mut out = [0.0; 3];
        for (dz, wz) in [(0, 1.0 - f[2]), (1, f[2])] {
            for (dy, wy) in [(0, 1.0 - f[1]), (1, f[1])] {
                for (dx, wx) in [(0, 1.0 - f[0]), (1, f[0])] {
                    let t = texel(lo[0] + dx, lo[1] + dy, lo[2] + dz);
                    for c in 0..3 {
                        out[c] += t[c] * wx * wy * wz;
                    }
                }
            }
        }
        out
    }
}

/// `tonemapping.wesl`'s `tonemapping_luminance`.
fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn size(v: [f32; 3]) -> f32 {
    v.iter().map(|c| c * c).sum()
}

/// The largest difference between two linear colours once sRGB-encoded, 0 to 1.
pub fn srgb_apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    let encode = |c: f32| Color::linear_rgb(c, c, c).to_srgba().red;
    (0..3)
        .map(|i| (encode(a[i]) - encode(b[i])).abs())
        .fold(0.0, f32::max)
}

fn solve(m: [[f32; 3]; 3], v: [f32; 3]) -> Option<[f32; 3]> {
    let det = |m: [[f32; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(m);
    if d.abs() < 1e-12 {
        return None;
    }
    Some([0, 1, 2].map(|col| {
        let mut replaced = m;
        for row in 0..3 {
            replaced[row][col] = v[row];
        }
        det(replaced) / d
    }))
}

/// A shared-exponent float: nine bits of mantissa each, five of exponent biased by 15.
fn rgb9e5(word: u32) -> [f32; 3] {
    let exponent = (word >> 27) as i32 - 15 - 9;
    let scale = 2f32.powi(exponent);
    [0, 9, 18].map(|shift| ((word >> shift) & 0x1ff) as f32 * scale)
}

#[cfg(test)]
pub(crate) fn for_tests() -> Tonemapper {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        bevy::image::ImagePlugin::default(),
    ));
    app.init_asset::<bevy::shader::Shader>();
    app.add_plugins(bevy::core_pipeline::tonemapping::TonemappingPlugin);
    let luts = app.world().resource::<TonemappingLuts>();
    let images = app.world().resource::<Assets<Image>>();
    Tonemapper::from_lut(images.get(&luts.tony_mc_mapface).unwrap()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb9e5_decodes_its_shared_exponent() {
        assert_eq!(rgb9e5(0), [0.0; 3]);
        // Exponent 15 + 9 makes a mantissa an integer: 1, 2 and 511.
        let word = (24 << 27) | (511 << 18) | (2 << 9) | 1;
        assert_eq!(rgb9e5(word), [1.0, 2.0, 511.0]);
    }

    #[test]
    fn the_tonemapper_darkens_mid_grey_and_rises_with_its_input() {
        let t = for_tests();
        let grey = t.apply([0.18; 3]);
        assert!(grey[0] < 0.18 && grey[0] > 0.05, "{grey:?}");
        let mut last = 0.0;
        for step in 1..200 {
            let out = luminance(t.apply([step as f32 * 0.05; 3]));
            assert!(out >= last - 2e-3, "{step}: {out} after {last}");
            last = out;
        }
        let red = t.apply([1.0, 0.0, 0.0]);
        assert!(
            red[0] > 2.0 * red[2],
            "the LUT's axes are red, green, blue: {red:?}"
        );
        assert!(t.apply([0.0; 3]).iter().all(|&c| c < 1e-3));
    }

    #[test]
    fn the_inverse_round_trips_what_the_tonemapper_reaches_and_clamps_what_it_does_not() {
        let t = for_tests();
        for seen in [
            [0.05, 0.1, 0.4],
            [0.3, 0.45, 0.7],
            [0.6, 0.6, 0.6],
            [0.01, 0.01, 0.03],
        ] {
            let inv = t.inverse(seen);
            assert!(inv.reached, "{seen:?} -> {inv:?}");
            assert!(srgb_apart(t.apply(inv.colour), seen) <= 1.0 / 255.0);
        }
        // White only at a stimulus no sky asks for; a laser blue never.
        assert!(t.inverse([1.0; 3]).colour[0] > 100.0);
        let blue = t.inverse([0.0, 0.0, 1.0]);
        assert!(!blue.reached && t.apply(blue.colour)[2] > 0.5, "{blue:?}");
    }
}
