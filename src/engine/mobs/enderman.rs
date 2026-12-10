use crate::core::mobs::Note;
use crate::engine::state::State;
use mod_api::*;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn left(_entity: u32) {}

pub fn living_death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) {}

pub fn change_block_pre(host: &mut dyn ServerHost, event: &mut EntityChangeBlockPreEvent<'_>) -> Flow {
    let from_air = event.from.block().id(&*host) == Some("minecraft:air");
    let to_air = event.to.block().id(&*host) == Some("minecraft:air");
    if crate::core::mobs::enderman::blocks_claim_pickup(event.kind, crate::engine::townhall::on_claim(event.pos), from_air, to_air) {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

pub fn change_block(_host: &mut dyn ServerHost, _event: &mut EntityChangeBlockEvent<'_>) {}

pub fn teleport(_context: &dyn LoopContext, _event: &mut EnderEntityTeleportEvent<'_>) -> Flow {
    Flow::Continue
}

pub fn note(_host: &mut dyn ServerHost, _state: &mut State, _note: &Note) {}

pub fn reset() {}
