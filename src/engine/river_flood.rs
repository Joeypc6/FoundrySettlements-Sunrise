use crate::core::Pos;
use crate::core::river_flood::FloodProbe;
use mod_api::*;
use std::ops::ControlFlow;

const GROUND_COVER: [&str; 3] = [
    "minecraft:short_grass",
    "minecraft:fern",
    "minecraft:dead_bush",
];
const STEP: usize = 4;

/// The nearest sampled river-biome column within `radius` whose surface is water.
pub fn river(host: &dyn Host, level: LevelRef, center: Pos, radius: i32) -> Option<Pos> {
    let mut columns = Vec::new();
    for dx in (-radius..=radius).step_by(STEP) {
        for dz in (-radius..=radius).step_by(STEP) {
            columns.push((center[0] + dx, center[2] + dz));
        }
    }
    columns.sort_by_key(|&(x, z)| (x - center[0]).pow(2) + (z - center[2]).pow(2));
    let mut tops = Vec::with_capacity(columns.len());
    let _ = level.visit_surface_heights(
        host,
        &columns,
        Heightmap::MotionBlocking,
        &mut |column, h| {
            tops.push((column, h));
            ControlFlow::Continue(())
        },
    );
    tops.into_iter().find_map(|((x, z), h)| {
        let p = [x, h? - 1, z];
        let river = level
            .biome_at(host, p)
            .is_some_and(|b| b.ends_with("river"));
        (river && probe(host, level, p) == FloodProbe::Water).then_some(p)
    })
}

pub fn probe(host: &dyn Host, level: LevelRef, p: Pos) -> FloodProbe {
    if !level.is_loaded(host, p) {
        return FloodProbe::Keep;
    }
    let Some(state) = level.block_state(host, p) else {
        return FloodProbe::Keep;
    };
    let states = host.block_states();
    if states.is_air(state) == Some(true) {
        return FloodProbe::Air;
    }
    match state.block().id(host) {
        Some("minecraft:water") => FloodProbe::Water,
        Some(id) if GROUND_COVER.contains(&id) => FloodProbe::Plant(id.to_owned()),
        Some(_) if states.collision_is_full_block(state) == Some(true) => FloodProbe::Solid,
        _ => FloodProbe::Keep,
    }
}

fn set(
    host: &mut dyn ServerHost,
    level: LevelRef,
    p: Pos,
    id: &str,
    flags: BlockUpdateFlags,
) -> bool {
    let states = host.block_states();
    let Some(state) = states
        .metadata()
        .and_then(|meta| meta.default_state(meta.key(id)?).ok())
    else {
        return false;
    };
    matches!(level.set_block(host, p, state, flags), Ok(true))
}

pub fn fill(host: &mut dyn ServerHost, level: LevelRef, p: Pos) -> bool {
    matches!(
        probe(&*host, level, p),
        FloodProbe::Air | FloodProbe::Plant(_)
    ) && set(
        host,
        level,
        p,
        "minecraft:water",
        // No fluid tick: the water stands still instead of running or making new sources.
        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE | BlockUpdateFlags::SKIP_ON_PLACE,
    )
}

/// Removes flood water and puts ground cover back; a cell someone else changed is left alone.
pub fn drain(host: &mut dyn ServerHost, level: LevelRef, p: Pos, plant: Option<&str>) -> bool {
    if !level.is_loaded(&*host, p) {
        return false;
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    match (probe(&*host, level, p), plant) {
        (FloodProbe::Water | FloodProbe::Air, Some(id)) => set(host, level, p, id, flags),
        (FloodProbe::Water, None) => set(host, level, p, "minecraft:air", flags),
        _ => true,
    }
}
