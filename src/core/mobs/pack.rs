use crate::core::animals::data::AnimalDef;
use crate::core::animals::{self, Owner};
use crate::core::camp::{Camp, Colonist, block_of};
use crate::core::jobs::{Action, Detail, Job, JobKey, Stage};
use crate::core::traders::Offer;
use crate::core::{Counts, Creature, Line, Pos, Reason, Work, World, manhattan};
use crate::line;
use std::collections::{BTreeMap, HashSet};

pub const MIN_HAUL_DIST: u32 = 24;
pub const ONE_LOAD: u32 = 64;
pub const STACK_SIZE: u32 = 64;
const LEASH_DWELL: u32 = 5;
const PACK_DWELL: u32 = 10;
const XP_PACK_HAUL: u32 = 4;

pub fn effective_pack_slots(def: &AnimalDef, breed: u8) -> u8 {
    let bonus = breed
        .checked_sub(1)
        .and_then(|i| def.breeds().get(usize::from(i)))
        .map_or(0, |b| b.pack_slots);
    def.pack_slots().saturating_add(bonus).min(9)
}

pub fn eligible_for_haul(kind: &str, slots: u8) -> bool {
    slots > 0 && kind != "minecraft:strider"
}

fn creature_of(camp: &Camp, w: &dyn World, handle: u64) -> Option<Creature> {
    if let Some(c) = animals::seen(camp, handle) {
        return Some(c.clone());
    }
    let r = camp.radius.min(64);
    w.creatures(camp.center, r).into_iter().find(|c| c.handle == handle)
}

fn free_pack_animals(camp: &Camp, w: &dyn World, busy: &HashSet<u64>) -> Vec<(u64, Pos, u8)> {
    let mut seen_handles = HashSet::new();
    let mut out = Vec::new();
    let mut consider = |creature: &Creature, fallback_breed: Option<u8>, fallback_owner: Option<Owner>, slaughtered: bool| {
        if slaughtered || !seen_handles.insert(creature.handle) || busy.contains(&creature.handle) {
            return;
        }
        if !creature.tamed || creature.baby || creature.downed || creature.corpse {
            return;
        }
        let Some(def) = w.animal_def(&creature.kind) else { return };
        let data = w.animal_data(creature.handle);
        let owner = data.as_ref().and_then(|d| d.owner).or(fallback_owner);
        if !matches!(owner, Some(Owner::Colony(cid)) if cid == camp.colony_id) {
            return;
        }
        let breed = data.as_ref().map_or(fallback_breed.unwrap_or(0), |d| d.breed);
        let slots = effective_pack_slots(&def, breed);
        if !eligible_for_haul(&creature.kind, slots) {
            return;
        }
        out.push((creature.handle, block_of(creature.pos), slots));
    };
    for row in &camp.herd {
        if row.data.corpse.is_some() {
            continue;
        }
        let handle = animals::handle_of(row.uuid);
        if let Some(creature) = creature_of(camp, w, handle) {
            consider(&creature, Some(row.data.breed), row.data.owner, row.marks.slaughter);
        }
    }
    for creature in w.creatures(camp.center, camp.radius.min(64)) {
        consider(&creature, None, None, false);
    }
    out
}

pub fn pick_animal(camp: &Camp, w: &dyn World, from: Pos, busy: &HashSet<u64>) -> Option<(u64, Pos, u8)> {
    free_pack_animals(camp, w, busy)
        .into_iter()
        .min_by_key(|(h, pos, _)| (manhattan(*pos, from), *h))
}

fn busy_animals(camp: &Camp, board: &[Job]) -> HashSet<u64> {
    let mut busy = HashSet::new();
    for key in camp.rt.claims.keys() {
        if let JobKey::PackHaul { animal } = key {
            busy.insert(*animal);
        }
    }
    for job in board {
        if let JobKey::PackHaul { animal } = job.key {
            busy.insert(animal);
        }
    }
    busy
}

pub(crate) fn plan(camp: &Camp, w: &dyn World, board: &mut Vec<Job>) {
    if !camp.rt.mob_rules.pack_animals || camp.rt.stockpiles.is_empty() {
        return;
    }
    let mut busy = busy_animals(camp, board);
    let mut requests: Vec<(Pos, Pos, String, u32)> = Vec::new();
    let mut deliver_need: BTreeMap<(Pos, String), u32> = BTreeMap::new();
    for job in board.iter() {
        if let Detail::Deliver { item, count, to } = &job.detail {
            *deliver_need.entry((*to, item.clone())).or_default() += *count;
        }
    }
    for ((to, item), need) in deliver_need {
        let Some((from, have)) = camp
            .rt
            .stockpiles
            .iter()
            .filter_map(|&p| {
                let held = w.container(p).and_then(|c| c.get(&item).copied()).unwrap_or(0);
                let res = camp.rt.reserved.get(&(p, item.clone())).copied().unwrap_or(0);
                let free = held.saturating_sub(res);
                (free > ONE_LOAD && manhattan(p, to) >= MIN_HAUL_DIST).then_some((p, free))
            })
            .min_by_key(|(p, _)| manhattan(*p, to))
        else {
            continue;
        };
        if need > 16 {
            requests.push((from, to, item, have.min(need.max(ONE_LOAD + 1))));
        }
    }
    for order in camp.orders.iter().filter(|o| o.done) {
        let Some(from) = order.staging else { continue };
        if camp.rt.stockpiles.contains(&from) {
            continue;
        }
        let Some(&to) = camp.rt.stockpiles.iter().min_by_key(|&&s| manhattan(from, s)) else { continue };
        if manhattan(from, to) < MIN_HAUL_DIST {
            continue;
        }
        let Some(contents) = w.container(from) else { continue };
        for (item, held) in contents {
            let res = camp.rt.reserved.get(&(from, item.clone())).copied().unwrap_or(0);
            let free = held.saturating_sub(res);
            if free > ONE_LOAD {
                requests.push((from, to, item, free));
            }
        }
    }
    for (from, to, item, available) in requests {
        let Some((animal, _, slots)) = pick_animal(camp, w, from, &busy) else {
            break;
        };
        let count = available.min(u32::from(slots) * STACK_SIZE);
        if count == 0 {
            continue;
        }
        busy.insert(animal);
        board.push(Job {
            key: JobKey::PackHaul { animal },
            at: from,
            urgent: false,
            detail: Detail::PackHaul { animal, from, to, item, count },
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stage(
    camp: &mut Camp,
    _i: usize,
    job: &Job,
    w: &dyn World,
    _cargo: &Counts,
    stages: &mut Vec<Stage>,
    reserved: &mut Vec<(Pos, String, u32)>,
) -> Result<(), Reason> {
    let Detail::PackHaul { animal, from, to, item, count } = &job.detail else {
        return Err(Reason::Refused("not a pack haul".into()));
    };
    let Some(creature) = creature_of(camp, w, *animal) else {
        return Err(Reason::Refused("pack animal gone".into()));
    };
    if !creature.tamed || creature.downed || creature.corpse || creature.kind == "minecraft:strider" {
        return Err(Reason::Refused("pack animal unavailable".into()));
    }
    let home = block_of(creature.pos);
    let pen = camp.herd.iter().find(|r| animals::handle_of(r.uuid) == *animal).and_then(|r| r.pen).unwrap_or(0);
    reserved.push((*from, item.clone(), *count));
    stages.push(Stage::timed(home, Action::Leash { target: *animal }, LEASH_DWELL));
    stages.push(Stage::timed(*from, Action::PackLoad { target: *animal, from: *from, item: item.clone(), count: *count }, PACK_DWELL));
    stages.push(Stage::timed(*to, Action::PackUnload { target: *animal, to: *to }, PACK_DWELL));
    stages.push(Stage::timed(home, Action::Unleash { target: *animal, pen }, LEASH_DWELL));
    Ok(())
}

pub(crate) fn act(camp: &mut Camp, i: usize, w: &mut dyn World, action: &Action, now: u64) -> Result<bool, Reason> {
    match action {
        Action::PackLoad { target, from, item, count } => {
            w.pack_load(*target, *from, item, *count)?;
            Ok(true)
        }
        Action::PackUnload { target, to } => {
            w.pack_unload(*target, *to)?;
            camp.gain(i, Work::Haul, XP_PACK_HAUL, now);
            Ok(true)
        }
        _ => Ok(true),
    }
}

pub(crate) fn permitted(camp: &Camp, _c: &Colonist, _job: &Job) -> bool {
    camp.rt.mob_rules.pack_animals
}

pub(crate) fn describe(_job: &Job) -> Line {
    line!("job.foundry_settlements.pack_haul", "Haul with a pack animal")
}

pub fn caravan_animals(purse: u32) -> u8 {
    (1 + purse / 400).min(3) as u8
}

pub fn stock_factor(animals: u8) -> f32 {
    1.0 + 0.15 * f32::from(animals)
}

pub fn caravan_animal_kind(is_desert: bool) -> &'static str {
    if is_desert { "minecraft:camel" } else { "minecraft:llama" }
}

pub fn scale_offers(offers: &mut [Offer], animals: u8) {
    if animals == 0 {
        return;
    }
    let factor = stock_factor(animals);
    for offer in offers {
        if offer.left > 0 {
            offer.left = ((offer.left as f32) * factor).round().max(1.0) as u32;
        }
    }
}
