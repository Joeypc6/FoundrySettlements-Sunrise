//! I4: spawner filtering, infested-stone nest flood-fill and miner avoidance (specs/INFESTATION.md 5).

use super::{Settings, Site, SiteKind, NEST_MAX_CELLS};
use crate::core::{Line, Pos};
use crate::core::camp::Camp;
use crate::line;
use std::collections::{HashSet, VecDeque};

pub fn is_insect_spawner(entity_id: &str) -> bool {
    super::is_insect(entity_id)
}

pub fn register_spawner(camp: &mut Camp, pos: Pos, entity_id: &str, rules: &Settings) -> Option<u32> {
    if !rules.sites || !is_insect_spawner(entity_id) { return None; }
    if let Some(site) = camp.infest_sites.iter().find(|s| s.kind == SiteKind::Spawner && s.pos == pos) { return Some(site.id); }
    let id = next_id(camp);
    camp.infest_sites.push(Site { id, kind: SiteKind::Spawner, pos, ..Default::default() });
    Some(id)
}

pub fn flood_nest(start: Pos, is_infested: &dyn Fn(Pos) -> bool) -> Vec<Pos> {
    let mut queue = VecDeque::from([start]);
    let mut seen = HashSet::from([start]);
    let mut cells = Vec::new();
    while let Some(p) = queue.pop_front() {
        if !is_infested(p) { continue; }
        cells.push(p);
        if cells.len() == NEST_MAX_CELLS { break; }
        for d in [[1,0,0],[-1,0,0],[0,1,0],[0,-1,0],[0,0,1],[0,0,-1]] {
            let q = [p[0].saturating_add(d[0]), p[1].saturating_add(d[1]), p[2].saturating_add(d[2])];
            if seen.insert(q) { queue.push_back(q); }
        }
    }
    cells
}

pub fn register_nest(camp: &mut Camp, cells: Vec<Pos>, rules: &Settings) -> Option<u32> {
    if !rules.sites || cells.is_empty() { return None; }
    if let Some(site) = camp.infest_sites.iter_mut().find(|s| s.kind == SiteKind::Nest && cells.iter().any(|p| s.cells.contains(p))) {
        for p in cells { if site.cells.len() < NEST_MAX_CELLS && !site.cells.contains(&p) { site.cells.push(p); } }
        return Some(site.id);
    }
    let id = next_id(camp);
    let cells: Vec<_> = cells.into_iter().take(NEST_MAX_CELLS).collect();
    camp.infest_sites.push(Site { id, kind: SiteKind::Nest, pos: cells[0], cells, ..Default::default() });
    Some(id)
}

pub fn miner_skip(camp: &Camp, pos: Pos, block: &str) -> bool {
    super::is_infested_block(block) && camp.infest_sites.iter().any(|s| s.kind == SiteKind::Nest && s.cells.contains(&pos))
}

/// A miner about to dig: true leaves the cell standing, recording a nest the scan has not reached yet.
pub(crate) fn meets_nest(camp: &mut Camp, pos: Pos, block: &str, id_at: &dyn Fn(Pos) -> Option<String>) -> bool {
    if miner_skip(camp, pos, block) { return true; }
    let rules = camp.rt.infest_rules;
    if !rules.sites || !super::is_infested_block(block) { return false; }
    let cells = flood_nest(pos, &|p| id_at(p).is_some_and(|id| super::is_infested_block(&id) && !miner_skip(camp, p, &id)));
    register_nest(camp, cells, &rules).is_some()
}

pub fn jade_line(camp: &Camp, pos: Pos) -> Option<Line> {
    camp.infest_sites
        .iter()
        .any(|s| match s.kind {
            SiteKind::Spawner => s.pos == pos,
            SiteKind::Nest => s.cells.contains(&pos),
            SiteKind::Hive => false,
        })
        .then(|| line!("message.foundry_settlements.jade_insect_nest", "Insect nest"))
}

pub(super) fn next_id(camp: &mut Camp) -> u32 {
    loop {
        camp.infest.next_site = camp.infest.next_site.wrapping_add(1);
        if !camp.infest_sites.iter().any(|s| s.id == camp.infest.next_site) { return camp.infest.next_site; }
    }
}
