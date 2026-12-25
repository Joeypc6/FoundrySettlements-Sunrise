use crate::core::Pos;
use crate::core::lava_flow::volcanic_biome;
use mod_api::*;

const LAVA: &str = "minecraft:lava";

/// How far lava runs here, or None outside volcanic and nether ground.
pub fn reach(host: &dyn Host, level: LevelRef, p: Pos) -> Option<u8> {
    if level.dimension() == DimensionKey::NETHER {
        return Some(7);
    }
    level
        .biome_at(host, p)
        .is_some_and(|b| volcanic_biome(&b.to_string()))
        .then_some(3)
}

fn set(host: &mut dyn ServerHost, level: LevelRef, p: Pos, id: &str) -> bool {
    let states = host.block_states();
    let Some(state) = states
        .metadata()
        .and_then(|meta| meta.default_state(meta.key(id)?).ok())
    else {
        return false;
    };
    matches!(
        level.set_block(
            host,
            p,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
        ),
        Ok(true)
    )
}

pub fn pour(host: &mut dyn ServerHost, level: LevelRef, p: Pos) -> bool {
    level.is_loaded(&*host, p) && set(host, level, p, LAVA)
}

/// Whether a state is a lava source, not lava that runs from one.
pub fn is_source(meta: &dyn BlockMetadata, state: BlockState) -> bool {
    matches!(meta.name(state.block()), Ok(LAVA))
        && state.property(meta, "level").ok().flatten() == Some("0")
}

pub fn held(host: &dyn Host, level: LevelRef, p: Pos) -> bool {
    level.is_loaded(host, p)
        && level.block_state(host, p).is_some_and(|state| {
            host.block_states()
                .metadata()
                .is_some_and(|meta| is_source(&*meta, state))
        })
}

/// Turns a lava source to basalt; false when the cell has to be tried again later.
pub fn cool(host: &mut dyn ServerHost, level: LevelRef, p: Pos) -> bool {
    if !level.is_loaded(&*host, p) {
        return false;
    }
    !held(&*host, level, p) || set(host, level, p, "minecraft:basalt")
}
