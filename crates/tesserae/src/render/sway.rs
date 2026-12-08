//! Plants that lean in the World's Wind: which Material slots sway, and the rates `chunk_vertex`'s
//! `sway_offset` moves them at. Only a cross's top moves, so the base stays rooted and no quad
//! shears against a neighbour.

use bevy::prelude::*;
use bevy::render::render_resource::ShaderType;
use bevy::shader::ShaderDefVal;
use std::f32::consts::TAU;
use tesserae_core::MaterialId;

use super::chunk_material::PALETTE_LEN;

/// One bit a Material slot, four words a vector.
pub const SWAY_VECS: usize = PALETTE_LEN.div_ceil(128);

/// The sway's rates as whole cycles an hour, so it repeats exactly where Bevy's `globals.time`
/// wraps at 3600 s and a plant never jumps: about 0.35 Hz, 0.73 Hz, and a 0.09 Hz gust.
pub const CYCLES_PER_HOUR: [u32; 3] = [1260, 2628, 324];

/// How far a top leans in metres in a full Wind under open sky, at the Look's strength 1.
pub const AMPLITUDE_M: f32 = 0.12;

/// Mirrors `SwayView` in `chunk_vertex.wesl`.
#[derive(Reflect, ShaderType, Debug, Clone, Copy, Default, PartialEq)]
pub struct SwayView {
    /// x and y: where the Wind blows toward; z: its strength, 0 to 1; w: the lean in metres, 0
    /// when the Graphics preset, Reduced motion or the Look turns sway off.
    pub wind: Vec4,
}

/// The slots whose crosses sway, as `chunk_vertex.wesl`'s `sways` reads them.
pub fn table(materials: &[MaterialId]) -> [UVec4; SWAY_VECS] {
    let mut table = [UVec4::ZERO; SWAY_VECS];
    for &id in materials {
        let id = usize::from(id);
        if id < PALETTE_LEN {
            table[id / 128][(id / 32) % 4] |= 1 << (id % 32);
        }
    }
    table
}

pub fn rate(cycles_per_hour: u32) -> f32 {
    cycles_per_hour as f32 * TAU / 3600.0
}

pub fn shader_defs() -> Vec<ShaderDefVal> {
    let mut defs = vec![ShaderDefVal::UInt(
        "CHUNK_SWAY_VECS".into(),
        SWAY_VECS as u32,
    )];
    for (i, cycles) in CYCLES_PER_HOUR.into_iter().enumerate() {
        defs.push(ShaderDefVal::UInt(
            format!("CHUNK_SWAY_RATE_{i}").into(),
            rate(cycles).to_bits(),
        ));
    }
    defs
}

/// What the lean is in metres: the Look's strength, nothing when an effect setting or Reduced
/// motion stills plants.
pub fn lean_m(look: f32, drawn: bool, reduced_motion: bool) -> f32 {
    if drawn && !reduced_motion {
        AMPLITUDE_M * look
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rate_repeats_a_whole_number_of_times_an_hour() {
        for cycles in CYCLES_PER_HOUR {
            let turns = rate(cycles) * 3600.0 / TAU;
            assert!((turns - turns.round()).abs() < 1e-3, "{cycles}: {turns}");
            assert!(turns >= 1.0);
        }
    }

    #[test]
    fn the_table_marks_exactly_the_swaying_slots() {
        let table = table(&[1, 31, 32, 200]);
        let sways = |id: usize| table[id / 128][(id / 32) % 4] >> (id % 32) & 1 == 1;
        for id in 0..PALETTE_LEN {
            assert_eq!(sways(id), [1, 31, 32, 200].contains(&id), "{id}");
        }
    }

    #[test]
    fn reduced_motion_and_the_setting_still_every_plant() {
        assert_eq!(lean_m(1.0, true, false), AMPLITUDE_M);
        assert_eq!(lean_m(1.0, false, false), 0.0);
        assert_eq!(lean_m(1.0, true, true), 0.0);
        assert_eq!(lean_m(0.0, true, false), 0.0);
    }
}
