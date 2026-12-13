use super::cure::claimed_chunk;
use crate::core::Vec3;
use crate::core::claims::Claim;
use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn reset() {}

pub(crate) fn bats_in_claim(host: &mut dyn ServerHost, level: LevelRef, claim: &Claim) -> Vec<(u128, Vec3)> {
    let Some((min_y, height)) = level.height(&*host) else { return Vec::new() };
    let mut chunks = Vec::new();
    let _ = level.visit_loaded_chunks(&*host, &mut |chunk| {
        if claimed_chunk(claim, chunk.pos()) && chunk.loaded(&*host) && chunk.status(&*host) == Some(ChunkStatus::Full) {
            chunks.push(chunk.pos());
        }
        std::ops::ControlFlow::Continue(())
    });
    let mut bats = Vec::new();
    for chunk in chunks {
        let (x, z) = (f64::from(chunk[0]) * 16.0, f64::from(chunk[1]) * 16.0);
        let max = [x + 16.0, f64::from(min_y) + f64::from(height), z + 16.0];
        let _ = level.visit_entities_in(&*host, [x, f64::from(min_y), z], max, &mut |entity| {
            if entity.is_alive(&*host) == Some(true)
                && entity.kind(&*host).and_then(|kind| kind.id(&*host)).is_some_and(|kind| kind.as_str() == "minecraft:bat")
                && let Some(pos) = entity.position(&*host)
                && crate::core::claims::chunk(pos.map(|v| v.floor() as i32)) == chunk
            {
                bats.push((entity, pos));
            }
            std::ops::ControlFlow::Continue(())
        });
    }
    bats.into_iter().filter_map(|(entity, pos)| Some((entity.uuid(host)?, pos))).collect()
}
