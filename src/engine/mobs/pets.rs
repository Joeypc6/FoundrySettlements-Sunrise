use crate::engine::state::State;
use mod_api::*;
use std::ops::ControlFlow;

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(_host: &mut dyn ServerHost, _level: LevelRef, _state: &mut State, _now: u64) {}

pub fn player_spawn_phantoms(host: &mut dyn ServerHost, event: &mut PlayerSpawnPhantomsEvent<'_>) -> Option<PhantomSpawnResult> {
    let player = host.player(event.player)?;
    let level = player.level(&*host)?;
    let at = player.body(&*host)?.entity().position(&*host)?;
    let r = crate::core::mobs::phantom::WARD_RADIUS;
    let min = [at[0] - r, at[1] - r, at[2] - r];
    let max = [at[0] + r, at[1] + r, at[2] + r];
    let mut warded = false;
    let _ = level.visit_entities_in(&*host, min, max, &mut |animal| {
        if animal.is_alive(&*host) == Some(true) && crate::engine::animals::table::get(animal.id().get()).tamed {
            let kind = crate::engine::kind_of(&*host, animal);
            if crate::engine::animals::def(&*host, &kind).and_then(|d| d.ward()) == Some(crate::core::animals::data::WardKind::Phantom)
                && animal.position(&*host).is_some_and(|pos| crate::core::mobs::pets::distance_squared(at, pos) <= r * r) {
                warded = true;
                return ControlFlow::Break(());
            }
        }
        ControlFlow::Continue(())
    });
    warded.then_some(PhantomSpawnResult::Deny)
}

pub fn reset() {}
