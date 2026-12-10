use crate::engine::commands::Answer;
use crate::engine::state::State;
use mod_api::*;
use crate::core::mobs::{DangerKind, dangers};

const STRUCTURES: [(DangerKind, &str); 3] = [
    (DangerKind::Monument, "minecraft:monument"),
    (DangerKind::TrialChambers, "minecraft:trial_chambers"),
    (DangerKind::AncientCity, "minecraft:ancient_city"),
];

pub fn register(_r: &mut dyn Registrar) {}

fn scan(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) -> i32 {
    if !state.rules.old_dangers { return 0; }
    let mut found = 0;
    for camp in &mut state.camps {
        let claim = crate::core::claims::Claim::of(camp);
        let origin = claim.heart();
        for (kind, structure) in STRUCTURES {
            let Some(site) = level.find_nearest_structure(&*host, structure, StructureSearch::new(origin, 2)) else { continue };
            if !crate::core::map::near_claim_border(&claim, site.position, 256) || !dangers::record_danger(camp, kind, site.position) { continue; }
            let direction = crate::core::raid_run::direction(origin, site.position);
            let line = crate::trx!("message.foundry_settlements.mobs_old_danger", "Something old and dangerous lies %s. Leave it sealed until you are ready.", crate::engine::lang::text(&direction));
            let _ = host.messages().broadcast(line);
            camp.dangers.last_mut().unwrap().warned = true;
            state.dirty = true;
            found += 1;
        }
    }
    found
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if now % crate::core::thoughts::DAY == 0 && host.level(crate::engine::DIMENSION) == Some(level) {
        scan(host, level, state);
    }
}

pub fn living_death(_host: &mut dyn ServerHost, _event: &mut LivingDeathEvent<'_>) {}

pub fn debug_scan(host: &mut dyn ServerHost, _source: &CommandSource) -> Answer {
    let Some(level) = host.level(crate::engine::DIMENSION) else { return Ok(0) };
    Ok(crate::engine::state::with_state(|state| scan(host, level, state)))
}

pub fn reset() {}
