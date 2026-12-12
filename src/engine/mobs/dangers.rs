use crate::core::mobs::{DangerKind, dangers::{self, Deed, ElderDeath}};
use crate::core::camp::Camp;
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
    elders: Vec<ElderDeath>,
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
    let pos = at.map(|v| v.floor() as i32);
    if event.kind == "minecraft:elder_guardian" {
        if let Some(uuid) = entity.uuid(host) {
            queue().elders.push(ElderDeath { uuid, pos });
        }
        return;
    }
    let killer = u32::try_from(event.source.causing).ok().filter(|id| *id > 0).and_then(|id| host.entity(id));
    if let Some(player) = killer.and_then(|k| k.uuid(host)) {
        queue().deeds.push((Deed::WardenSlain(player), pos));
    }
}

fn tell_cleared(host: &mut dyn ServerHost, camp: &Camp, id: u32) {
    let Some(site) = camp.dangers.iter().find(|d| d.id == id).map(|d| d.pos) else { return };
    let direction = crate::core::raid_run::direction(crate::core::claims::Claim::of(camp).heart(), site);
    crate::engine::tell(host, camp, || crate::trx!("message.foundry_settlements.mobs_old_danger_cleared", "The old danger %s is gone. Colonists may go there again.", crate::engine::lang::text(&direction)));
}

fn clear(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, deed: Deed, at: Pos, now: u64) {
    if level.structures_at(&*host, at, deed.kind().structure()).is_none_or(|found| found.is_empty()) {
        return;
    }
    for camp in &mut state.camps {
        if let Some(id) = dangers::progress(camp, deed, at, now) {
            state.dirty = true;
            tell_cleared(host, camp, id);
        }
    }
}

fn clear_monuments(host: &mut dyn ServerHost, state: &mut State, now: u64) {
    for camp in &mut state.camps {
        for id in dangers::count_elders(camp, &state.elder_deaths, now) {
            state.dirty = true;
            tell_cleared(host, camp, id);
        }
    }
}

fn scan(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) -> i32 {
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
    clear_monuments(host, state, now);
    found
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, now: u64) {
    if host.level(crate::engine::DIMENSION) != Some(level) {
        return;
    }
    let (deeds, elders) = {
        let mut q = queue();
        q.clicks.clear();
        (std::mem::take(&mut q.deeds), std::mem::take(&mut q.elders))
    };
    let mut fell = false;
    for elder in elders {
        fell |= dangers::record_elder(&mut state.elder_deaths, elder);
    }
    state.dirty |= fell;
    if state.rules.old_dangers {
        for (deed, at) in deeds {
            clear(host, level, state, deed, at, now);
        }
        if fell {
            clear_monuments(host, state, now);
        }
    }
    if now % crate::core::thoughts::DAY == 0 {
        scan(host, level, state, now);
    }
}

pub fn debug_scan(host: &mut dyn ServerHost, _source: &CommandSource) -> Answer {
    let Some(level) = host.level(crate::engine::DIMENSION) else { return Ok(0) };
    let now = level.game_time(&*host).unwrap_or(0).max(0) as u64;
    Ok(crate::engine::state::with_state(|state| scan(host, level, state, now)))
}

pub fn reset() {
    *queue() = Queue::default();
}
