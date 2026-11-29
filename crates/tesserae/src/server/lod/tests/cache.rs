//! ADR-0040: a coarse Chunk read from the cache is the Chunk its job makes.

use super::*;
use crate::server::mods::runtime::tests::terra_loaded;
use crate::server::persistence::content;
use tesserae_core::coarse_cache::{self, Store};

/// Coarse Chunks of every level over Terra's ground round the origin, with the names of the
/// Materials their ids stand for.
fn terra_chunks(voxel_size: f32) -> (Vec<(u32, ChunkCoord, Coarse)>, Vec<String>, LodGenerators) {
    let loaded = terra_loaded(voxel_size);
    let world = WorldSettings {
        voxel_size,
        ..WorldSettings::default()
    };
    let params = loaded.world.expect("Terra declares its World");
    let full = Worldgen::new(world.seed, world.voxel_size, params)
        .with_templates(&loaded.tables.templates)
        .with_settlements(&loaded.tables.settlements)
        .with_loot(&loaded.biome_loot);
    let generators = LodGenerators::new(&world, &full, 6);
    let mut chunks = Vec::new();
    for level in 1..generators.levels() {
        let side_m = CHUNK_SIZE as f32 * voxel_size * level_scale(level);
        for x in -2..2 {
            for z in -2..2 {
                let centre = [x, z].map(|c| (c as f32 + 0.5) * side_m);
                let ground = full.surface_height_m(centre[0], centre[1]);
                let y = (ground / side_m).floor() as i32;
                for y in y - 1..=y + 1 {
                    let coord = ChunkCoord::new(x, y, z);
                    let made = make_coarse(
                        level,
                        coord,
                        generators.makers(level),
                        &Default::default(),
                        &loaded.tables,
                    );
                    chunks.push((level, coord, made));
                }
            }
        }
    }
    let (_, mapping) = content(&loaded);
    let names = (0..=u16::MAX)
        .map_while(|id| mapping.materials.get(&id).cloned())
        .collect();
    (chunks, names, generators)
}

struct Directory(std::path::PathBuf);
impl Directory {
    fn new() -> Self {
        Directory(std::env::temp_dir().join(format!(
            "tesserae-lod-cache-{}",
            tesserae_core::save::WorldId::new().as_str()
        )))
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_cached_coarse_chunk_reads_back_as_its_job_made_it() {
    for voxel_size in [1.0, 0.5] {
        let (chunks, _, generators) = terra_chunks(voxel_size);
        let has = |set: &dyn Fn(MaterialId) -> bool| {
            chunks
                .iter()
                .filter(|(_, _, c)| c.chunk.kinds().iter().any(|v| set(v.material())))
                .count()
        };
        let built: HashSet<MaterialId> = generators.built.iter().copied().collect();
        let leaves: HashSet<MaterialId> = generators
            .trees
            .trunks
            .iter()
            .chain(&generators.trees.canopies)
            .copied()
            .collect();
        assert!(
            has(&|m| built.contains(&m)) > 0,
            "{voxel_size} m: no Structure"
        );
        assert!(has(&|m| leaves.contains(&m)) > 0, "{voxel_size} m: no tree");

        let dir = Directory::new();
        let store = Store::new(dir.0.clone(), "terra".into(), u64::MAX);
        for (level, coord, made) in &chunks {
            store.put(
                *level,
                [coord.x, coord.y, coord.z],
                &made.chunk,
                &made.openings,
            );
        }
        drop(store);
        let store = Store::new(dir.0.clone(), "terra".into(), u64::MAX);
        for (level, coord, made) in &chunks {
            let (chunk, openings) = store
                .get(*level, [coord.x, coord.y, coord.z])
                .unwrap_or_else(|| panic!("{voxel_size} m: level {level} {coord} not kept"));
            assert!(
                chunk.same_packing(&made.chunk) && openings == made.openings,
                "{voxel_size} m: level {level} {coord} read back otherwise"
            );
        }
    }
}

/// The digest is of the packed bytes and the Materials' names: a change to either, or to what
/// a coarse job makes, fails here until the version moves with it.
#[test]
fn the_coarse_cache_version_moves_with_what_coarse_jobs_make() {
    let (chunks, names, _) = terra_chunks(1.0);
    let mut bytes = Vec::new();
    for (level, coord, made) in &chunks {
        bytes.extend_from_slice(&level.to_le_bytes());
        for c in [coord.x, coord.y, coord.z] {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
        coarse_cache::encode(&made.chunk, &made.openings, &mut bytes);
    }
    let names = names.join("\n");
    let digest = coarse_cache::key(&[&bytes, names.as_bytes()]);
    assert_eq!(
        (COARSE_CACHE_VERSION, digest.as_str()),
        (
            1,
            "7bfb95a08fe6f91becdecfffb8d092468b2a4aee69d838e7f40e94d3922f7fea"
        ),
        "what coarse jobs make changed: move COARSE_CACHE_VERSION with this digest"
    );
}
