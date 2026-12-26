//! What the colony has now, for the goals of promises and the conditions of requests (#684).

use crate::core::camp::Camp;
use crate::core::Work;

fn has_worker(camp: &Camp, workplace: u32) -> bool {
    camp.colonists.iter().any(|c| c.workplace == Some(workplace) && c.prisoner.is_none())
}

pub fn buildings(camp: &Camp, building: &str) -> u32 {
    camp.workplaces.iter().filter(|w| w.building_id() == building).count() as u32
}

/// Huts of `building` that have a worker.
pub fn staffed(camp: &Camp, building: &str) -> u32 {
    camp.workplaces.iter().filter(|w| w.building_id() == building && has_worker(camp, w.id)).count() as u32
}

/// The highest level among the huts of `building`.
pub fn tier(camp: &Camp, building: &str) -> u8 {
    camp.workplaces.iter().filter(|w| w.building_id() == building).map(|w| w.tier).max().unwrap_or(0)
}

/// Colonists hired for `work`.
pub fn workers(camp: &Camp, work: &str) -> u32 {
    let Some(work) = Work::parse(work) else {
        return 0;
    };
    camp.colonists.iter().filter(|c| c.prisoner.is_none() && c.hired == Some(work)).count() as u32
}

pub fn beds(camp: &Camp) -> u32 {
    camp.rt.home_beds.len().saturating_sub(camp.hospital_beds().len()) as u32
}

pub fn storage(camp: &Camp) -> u32 {
    camp.rt.stockpiles.len() as u32
}

pub fn adults(camp: &Camp) -> u32 {
    camp.colonists.iter().filter(|c| c.prisoner.is_none() && c.child_until.is_none()).count() as u32
}

/// The free adult who would do `work` best, if a hut of it has room.
pub fn hire_candidate(camp: &Camp, work: &str) -> Option<crate::core::ColonistId> {
    let work = Work::parse(work).filter(|w| w.has_hut())?;
    let room = camp.workplaces.iter().filter(|p| p.work == work).any(|p| camp.colonists.iter().filter(|c| c.workplace == Some(p.id)).count() < crate::core::blueprint::workers(p.tier));
    if !room {
        return None;
    }
    camp.colonists.iter().filter(|c| c.prisoner.is_none() && c.child_until.is_none() && c.hired.is_none() && !c.sick && !c.incapable(work)).max_by_key(|c| (c.skill(work), std::cmp::Reverse(c.id.0))).map(|c| c.id)
}

/// The highest hut of `building`, when it may take its next level now: the tier goal is its level + 1.
pub fn upgradable(camp: &Camp, building: &str) -> Option<u32> {
    let top = camp.workplaces.iter().filter(|w| w.building_id() == building).max_by_key(|w| (w.tier, std::cmp::Reverse(w.id)))?;
    crate::core::screens::hut_upgrade_gate(camp, top.id).is_ok().then_some(top.id)
}
