//! How the LOD scheduler hands the generate limit to the levels, and when the
//! coarse levels count as settled.

use super::*;

#[test]
fn the_coarse_levels_settle_once_every_level_is_held_and_meshed() {
    let mut h = harness();
    assert!(!h.coarse_settled(), "nothing is held before the first tick");
    h.lod_tick();
    assert!(
        !h.coarse_settled(),
        "jobs are in flight after the first tick"
    );
    h.lod_settle();
    assert!(h.coarse_settled());
    let coord = *h.mesh_shell(2).iter().next().expect("a shell");
    h.mark_dirty(2, coord, false);
    assert!(
        !h.coarse_settled(),
        "a mesh out of date in the shell is waiting"
    );
}

#[test]
fn a_level_one_chunk_held_back_under_level_zero_leaves_the_coarse_levels_settled() {
    let mut h = harness();
    h.lod_settle();
    let coord = *h.mesh_shell(1).iter().next().expect("a shell");
    h.mark_dirty(1, coord, true);
    assert!(h.coarse_settled());
}

#[test]
fn level_one_gets_jobs_in_an_opening_tick_the_coarser_levels_holes_could_fill() {
    let mut h = harness_with(lod_settings(), limited(8));
    h.app
        .world_mut()
        .resource_mut::<LodJobs>()
        .generate
        .hold
        .hold();
    h.lod_tick();
    let by_level = h.generating();
    assert_eq!(by_level.iter().sum::<usize>(), 8, "{by_level:?}");
    assert!(
        by_level[1] > 0,
        "level 1 got none of the limit: {by_level:?}"
    );
    assert!(
        by_level[LEVELS as usize - 1] > 0,
        "the coarsest level's holes still come first: {by_level:?}"
    );
}

#[test]
fn the_first_tick_after_a_jump_gives_the_coarsest_levels_holes_jobs_and_level_one_some() {
    let mut h = harness();
    h.settled_then_held(limited(8));
    let cell = h
        .app
        .world()
        .resource::<WorldSettings>()
        .cell_size_at(LEVELS - 1);
    h.anchor_at(Vec3::new(20.0 * cell, 0.0, 0.0));
    h.lod_tick();
    let by_level = h.generating();
    assert!(
        by_level[LEVELS as usize - 1] > 0,
        "the coarsest level's holes come first: {by_level:?}"
    );
    assert!(
        by_level[1] > 0,
        "level 1 got none of the limit: {by_level:?}"
    );
}

#[test]
fn no_level_takes_the_whole_limit_while_another_has_chunks_waiting() {
    let mut h = harness();
    h.settled_then_held(limited(4));
    let near: Vec<ChunkCoord> = h
        .load_set(1)
        .into_iter()
        .filter(|c| [c.x, c.y, c.z].iter().all(|v| (-1..=0).contains(v)))
        .collect();
    assert_eq!(near.len(), 8, "the eight level-1 Chunks around the Eye");
    let anchor = h.anchor_of(3);
    let far: Vec<ChunkCoord> = h
        .load_set(3)
        .into_iter()
        .filter(|&c| delta(anchor, c).abs().max_element() >= 2)
        .take(4)
        .collect();
    {
        let mut state = h.app.world_mut().resource_mut::<LodState>();
        for &c in &near {
            state.invalidate(1, c, LodCause::Edit);
        }
        for &c in &far {
            state.invalidate(3, c, LodCause::Edit);
        }
    }
    h.lod_tick();
    let by_level = h.generating();
    assert_eq!(by_level.iter().sum::<usize>(), 4, "{by_level:?}");
    assert!(
        by_level[3] > 0,
        "level 1's nearer Chunks took the whole limit: {by_level:?}"
    );
    assert!(by_level[1] > 0, "{by_level:?}");
}

#[test]
fn a_level_alone_with_chunks_waiting_takes_the_whole_limit() {
    let mut h = harness();
    h.settled_then_held(limited(4));
    let near: Vec<ChunkCoord> = h
        .load_set(1)
        .into_iter()
        .filter(|c| [c.x, c.y, c.z].iter().all(|v| (-1..=0).contains(v)))
        .collect();
    {
        let mut state = h.app.world_mut().resource_mut::<LodState>();
        for &c in &near {
            state.invalidate(1, c, LodCause::Edit);
        }
    }
    h.lod_tick();
    assert_eq!(h.generating()[1], 4, "alone, a level takes the whole limit");
}

#[test]
fn a_held_chunk_waiting_to_regenerate_keeps_the_coarse_levels_unsettled() {
    let mut h = harness();
    h.lod_settle();
    let coord = *h.load_set(2).iter().next().expect("a load extent");
    h.app
        .world_mut()
        .resource_mut::<LodState>()
        .invalidate(2, coord, LodCause::Edit);
    assert!(!h.coarse_settled());
}
