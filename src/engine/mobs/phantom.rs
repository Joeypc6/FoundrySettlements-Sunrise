use crate::core::ColonistId;
use crate::core::animals::data::WardKind;
use crate::core::mobs::TAG_NIGHTMARE;
use crate::core::mobs::pets::has_phantom_ward;
use crate::core::mobs::phantom::{
    MAX_PHANTOMS, SPAWN_HEIGHT, SPAWN_INTERVAL, WARD_RADIUS, is_night_time, is_sleepless, may_spawn, phantom_allowed,
    should_discard, spawn_roll,
};
use crate::engine::animals::{self, table};
use crate::engine::mobs::target::drive_target;
use crate::engine::state::State;
use mod_api::*;
use std::ops::ControlFlow;
use std::sync::{Mutex, OnceLock};

const PHANTOM_KIND: &str = "minecraft:phantom";

#[derive(Clone, Copy)]
struct Nightmare {
    entity_id: u32,
    camp_owner: u128,
    colonist_id: ColonistId,
}

fn active() -> &'static Mutex<Vec<Nightmare>> {
    static ACTIVE: OnceLock<Mutex<Vec<Nightmare>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn register(_r: &mut dyn Registrar) {}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    let day_time = level.day_time(&*host).unwrap_or(0).max(0) as u64;
    let night = is_night_time(day_time);
    let enabled = state.rules.sleepless_phantoms;

    if now % 20 == 0 {
        let mut tracked = active().lock().unwrap_or_else(|e| e.into_inner());
        tracked.retain(|n| {
            let Some(entity) = host.entity(n.entity_id) else {
                return false;
            };
            if entity.is_alive(&*host) != Some(true) || entity.level(&*host) != Some(level) {
                return false;
            }
            let colonist = state
                .camps
                .iter()
                .find(|c| c.owner == n.camp_owner)
                .and_then(|camp| camp.colonists.iter().find(|c| c.id == n.colonist_id));
            let target_alive = colonist.is_some();
            let target_asleep = colonist.is_some_and(|c| c.asleep);
            if !enabled || should_discard(night, target_asleep, target_alive) {
                let _ = entity.discard(host);
                return false;
            }
            if let Some(c) = colonist {
                if let Some(target_entity) = level.entity_by_uuid(&*host, EntityUuid(c.uuid)) {
                    if let Some(target_living) = host.living(target_entity) {
                        drive_target(host, entity, target_living);
                    }
                }
            }
            true
        });
    }

    if now == 0 || now % SPAWN_INTERVAL != 0 || !enabled || !night {
        return;
    }
    if level.difficulty(&*host) == Some("peaceful") {
        return;
    }
    let data_rule = animals::mob_rule(&*host, PHANTOM_KIND);
    let saved_rule = state.rules.mobs.get(PHANTOM_KIND);
    if !phantom_allowed(data_rule.as_ref(), saved_rule) {
        return;
    }

    let after_days = state.rules.phantom_after_days;
    let mut tracked = active().lock().unwrap_or_else(|e| e.into_inner());
    for camp in &state.camps {
        let mut alive = tracked.iter().filter(|n| n.camp_owner == camp.owner).count();
        if alive >= MAX_PHANTOMS {
            continue;
        }
        for c in &camp.colonists {
            if alive >= MAX_PHANTOMS {
                break;
            }
            if c.asleep {
                continue;
            }
            let sleepless = is_sleepless(c.last_slept, now, after_days);
            if !sleepless {
                continue;
            }
            let Some(col_entity) = level.entity_by_uuid(&*host, EntityUuid(c.uuid)) else {
                continue;
            };
            let Some(pos) = col_entity.position(&*host) else {
                continue;
            };
            let block = [pos[0].floor() as i32, pos[1].floor() as i32 + 1, pos[2].floor() as i32];
            let open_sky = level.can_see_sky(&*host, block).unwrap_or(false);
            let warded = has_phantom_ward(camp, pos) || live_ward_near(host, level, pos);
            if !may_spawn(sleepless, night, open_sky, warded, alive) {
                continue;
            }
            let Some(count) = spawn_roll(camp.owner, c.id.0, now) else {
                continue;
            };
            let to_spawn = (count as usize).min(MAX_PHANTOMS - alive);
            let target_living = host.living(col_entity);
            for idx in 0..to_spawn {
                let offset = if idx == 0 { 0.0 } else { 2.0 };
                let spawn_pos = [pos[0] + offset, pos[1] + SPAWN_HEIGHT, pos[2] + offset];
                if let Some(phantom) = level.spawn_mob(host, PHANTOM_KIND, spawn_pos, SpawnReason::Event) {
                    let _ = phantom.add_tag(host, TAG_NIGHTMARE);
                    if let Some(target) = target_living {
                        drive_target(host, phantom, target);
                    }
                    tracked.push(Nightmare { entity_id: phantom.id(), camp_owner: camp.owner, colonist_id: c.id });
                    alive += 1;
                }
            }
        }
    }
}

fn live_ward_near(host: &dyn ServerHost, level: LevelRef, at: [f64; 3]) -> bool {
    let r = WARD_RADIUS;
    let min = [at[0] - r, at[1] - r, at[2] - r];
    let max = [at[0] + r, at[1] + r, at[2] + r];
    let mut found = false;
    let _ = level.visit_entities_in(host, min, max, &mut |other| {
        if other.is_alive(host) == Some(true) && table::get(other.id()).tamed {
            let kind = crate::engine::kind_of(host, other);
            if animals::def(host, &kind).and_then(|d| d.ward()) == Some(WardKind::Phantom) {
                if let Some(op) = other.position(host) {
                    let d2 = (op[0] - at[0]).powi(2) + (op[1] - at[1]).powi(2) + (op[2] - at[2]).powi(2);
                    if d2 <= r * r {
                        found = true;
                        return ControlFlow::Break(());
                    }
                }
            }
        }
        ControlFlow::Continue(())
    });
    found
}

pub fn player_spawn_phantoms(_host: &mut dyn ServerHost, _event: &mut PlayerSpawnPhantomsEvent<'_>) -> Option<PhantomSpawnResult> {
    None
}

pub fn reset() {
    active().lock().unwrap_or_else(|e| e.into_inner()).clear();
}
