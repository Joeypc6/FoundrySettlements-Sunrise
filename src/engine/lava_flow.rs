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

/// Turns a lava source to basalt; false when the cell has to be tried again later.
pub fn cool(host: &mut dyn ServerHost, level: LevelRef, p: Pos) -> bool {
    if !level.is_loaded(&*host, p) {
        return false;
    }
    let lava = level
        .block_state(&*host, p)
        .is_some_and(|s| s.block().id(&*host) == Some(LAVA));
    !lava || set(host, level, p, "minecraft:basalt")
}
