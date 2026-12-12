use crate::core::mobs::{DangerKind, dangers::{self, Deed}};
use crate::core::Pos;
use crate::engine::commands::Answer;
use crate::engine::state::State;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const KINDS: [DangerKind; 3] = [DangerKind::Monument, DangerKind::TrialChambers, DangerKind::AncientCity];

/// Filled by hooks, which never lock the state; drained by the tick.
#[derive(Default)]
struct Queue {
    clicks: HashMap<Pos, u128>,
    deeds: Vec<(Deed, Pos)>,
}

static QUEUE: LazyLock<Mutex<Queue>> = LazyLock::new(|| Mutex::new(Queue::default()));

fn queue() -> std::sync::MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn register(_r: &mut dyn Registrar) {}

/// A vault names nobody when it unlocks, so remember who clicked the block.
pub fn right_click_block(event: &RightClickBlockEvent<'_>) {
    if event.click.dimension == LevelDimension::Overworld {
        queue().clicks.insert(event.click.pos, event.click.player);
    }
}

pub fn vault_change_state(dimension: &str, pos: Pos, state: &str) {
    if dimension != crate::engine::DIMENSION || state != "unlocking" {
        return;
    }
    let mut q = queue();
    if let Some(player) = q.clicks.remove(&pos) {
        q.deeds.push((Deed::VaultOpened(player), pos));
    }
}

pub fn living_death(host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) {
    if !matches!(event.kind, "minecraft:elder_guardian" | "minecraft:warden") {
        return;
    }
    let Some(entity) = host.entity(event.entity) else { return };
    if entity.level(&*host) != host.level(crate::engine::DIMENSION) {
        return;
    }
    let Some(at) = entity.position(&*host) else { return };
    let deed = if event.kind == "minecraft:warden" {
        let killer = u32::try_from(event.source.causing).ok().filter(|id| *id > 0).and_then(|id| host.entity(id));
        killer.and_then(|k| k.uuid(host)).map(Deed::WardenSlain)
    } else {
        entity.uuid(host).map(Deed::ElderDown)
    };
    if let Some(deed) = deed {
        queue().deeds.push((deed, at.map(|v| v.floor() as i32)));
    }
}

fn clear(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, deed: Deed, at: Pos, now: u64) {
    if level.structures_at(&*host, at, deed.kind().structure()).is_none_or(|found| found.is_empty()) {
        return;
    }
    state.dirty = true;
    for camp in &mut state.camps {
        let Some(id) = dangers::progress(camp, deed, at, now) else { continue };
        let Some(site) = camp.dangers.iter().find(|d| d.id == id).map(|d| d.pos) else { continue };
        let direction = crate::core::raid_run::direction(crate::core::claims::Claim::of(camp).heart(), site);
        crate::engine::tell(host, camp, || crate::trx!("message.foundry_settlements.mobs_old_danger_cleared", "The old danger %s is gone. Colonists may go there again.", crate::engine::lang::text(&direction)));
    }
}

fn scan(host: &mut dyn ServerHost, level: LevelRef, state: &mut State) -> i32 {
    if !state.rules.old_dangers { return 0; }
    let mut found = 0;
    for camp in &mut state.camps {
        let claim = crate::core::claims::Claim::of(camp);
        let origin = claim.heart();
        for kind in KINDS {
            let Some(site) = level.find_nearest_structure(&*host, kind.structure(), StructureSearch::new(origin, 2)) else { continue };
            if !crate::core::map::near_claim_border(&claim, site.position, 256) || !dangers::record_danger(camp, kind, site.position) { continue; }
            let direction = crate::core::raid_run::direction(origin, site.position);
            crate::engine::tell(host, camp, || crate::trx!("message.foundry_settlements.mobs_old_danger", "Something old and dangerous lies %s. Leave it sealed until you are ready.", crate::engine::lang::text(&direction)));
            camp.dangers.last_mut().unwrap().warned = true;
            state.dirty = true;
            found += 1;
        }
    }
    found
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if host.level(crate::engine::DIMENSION) != Some(level) {
        return;
    }
    let deeds = {
        let mut q = queue();
        q.clicks.clear();
        std::mem::take(&mut q.deeds)
    };
    if state.rules.old_dangers {
        for (deed, at) in deeds {
            clear(host, level, state, deed, at, now);
        }
    }
    if now % crate::core::thoughts::DAY == 0 {
        scan(host, level, state);
    }
}

pub fn debug_scan(host: &mut dyn ServerHost, _source: &CommandSource) -> Answer {
    let Some(level) = host.level(crate::engine::DIMENSION) else { return Ok(0) };
    Ok(crate::engine::state::with_state(|state| scan(host, level, state)))
}

pub fn reset() {
    *queue() = Queue::default();
}
