//! I4: spawner chunk scan and infested-stone nest discovery (specs/INFESTATION.md 5).

use crate::core::infest::{self, Note, Settings, SiteKind};
use crate::core::claims::{self, Claim};
use crate::core::camp::ZoneKind;
use crate::engine::state::{self, Deferred, State};
use mod_api::*;
use std::sync::atomic::{AtomicU64, Ordering};

const MINE_BUDGET: u64 = 64;
static MINE_CURSOR: AtomicU64 = AtomicU64::new(0);
static CHUNK_CURSOR: AtomicU64 = AtomicU64::new(0);

fn span(min: [i32; 3], max: [i32; 3]) -> Option<[u64; 3]> {
    let mut size = [0; 3];
    for i in 0..3 { size[i] = u64::try_from(i64::from(max[i]) - i64::from(min[i]) + 1).ok()?; }
    size[0].checked_mul(size[1])?.checked_mul(size[2])?;
    Some(size)
}

fn rotating_indices(cursor: &AtomicU64, total: u64, budget: u64) -> impl Iterator<Item = u64> {
    let count = total.min(budget);
    let start = if total == 0 { 0 } else { cursor.fetch_add(count, Ordering::Relaxed) % total };
    (0..count).map(move |i| (start + i) % total)
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef, state: &mut State, _now: u64) {
    let rules = Settings::of(&state.rules);
    if !rules.sites {
        for camp in &mut state.camps {
            let before = camp.infest_sites.len();
            camp.infest_sites.retain(|s| s.kind == SiteKind::Hive);
            state.dirty |= before != camp.infest_sites.len();
        }
        return;
    }
    let total = state.camps.iter().flat_map(|c| &c.zones).filter(|z| z.kind == ZoneKind::Mine)
        .filter_map(|z| span(z.min, z.max)).fold(0u64, |n, s| n.saturating_add(s[0] * s[1] * s[2]));
    for mut offset in rotating_indices(&MINE_CURSOR, total, MINE_BUDGET) {
        'find: for camp in &mut state.camps {
            for zone in camp.zones.iter().filter(|z| z.kind == ZoneKind::Mine) {
                let Some(s) = span(zone.min, zone.max) else { continue };
                let volume = s[0] * s[1] * s[2];
                if offset >= volume { offset -= volume; continue; }
                let pos = [
                    (i64::from(zone.min[0]) + (offset % s[0]) as i64) as i32,
                    (i64::from(zone.min[1]) + ((offset / s[0]) % s[1]) as i64) as i32,
                    (i64::from(zone.min[2]) + (offset / (s[0] * s[1])) as i64) as i32,
                ];
                if !level.is_loaded(&*host, pos) || camp.infest_sites.iter().any(|s| s.kind == SiteKind::Nest && s.cells.contains(&pos)) { break 'find; }
                let cells = infest::sites::flood_nest(pos, &|p| level.is_loaded(&*host, p) && !camp.infest_sites.iter().any(|s| s.kind == SiteKind::Nest && s.cells.contains(&p)) && level.block_state(&*host, p).and_then(|s| s.block().id(&*host)).is_some_and(infest::is_infested_block));
                if !cells.is_empty() {
                    infest::sites::register_nest(camp, cells, &rules);
                    state.dirty = true;
                }
                break 'find;
            }
        }
    }
    let count = |camp: &crate::core::camp::Camp| {
        let radius = i64::from(camp.claim_radius).max(0) as u64;
        (radius * 2 + 1).saturating_pow(2)
    };
    let total = state.camps.iter().fold(0u64, |n, c| n.saturating_add(count(c)));
    let Some(mut offset) = rotating_indices(&CHUNK_CURSOR, total, 1).next() else { return };
    let mut selected = None;
    for (index, camp) in state.camps.iter().enumerate() {
        let n = count(camp);
        if offset >= n { offset -= n; continue; }
        let claim = Claim::of(camp);
        let [cx, cz] = claims::chunk(claim.heart());
        let radius = i64::from(claim.radius).max(0);
        let width = (radius * 2 + 1) as u64;
        let x = i64::from(cx) - radius + (offset / width) as i64;
        let z = i64::from(cz) - radius + (offset % width) as i64;
        if let (Ok(x), Ok(z)) = (i32::try_from(x), i32::try_from(z)) { selected = Some((index, x, z)); }
        break;
    }
    let Some((index, x, z)) = selected else { return };
    let (Some(bx), Some(bz)) = (x.checked_mul(16), z.checked_mul(16)) else { return };
    if !level.is_loaded(&*host, [bx, 0, bz]) { return; }
    let min = [bx, i32::MIN, bz];
    let max = [bx.saturating_add(16), i32::MAX, bz.saturating_add(16)];
    let Some(entities) = level.block_entities(&*host, min, max) else { return };
    let camp = &mut state.camps[index];
    let before = camp.infest_sites.len();
    camp.infest_sites.retain(|s| {
        if s.kind != SiteKind::Spawner || claims::chunk(s.pos) != [x, z] || !level.is_loaded(&*host, s.pos) { return true; }
        level.block_state(&*host, s.pos).and_then(|b| b.block().id(&*host)).is_none_or(|id| matches!(id, "minecraft:spawner" | "minecraft:trial_spawner"))
    });
    state.dirty |= before != camp.infest_sites.len();
    for entry in entities {
        if !matches!(entry.kind.id(&*host), Some("minecraft:mob_spawner" | "minecraft:trial_spawner")) { continue; }
        let Some(data) = host.block_entity(level, entry.pos).and_then(|e| e.data(&*host)) else { continue };
        let Some(id) = spawner_id(&data) else { continue };
        let before = state.camps[index].infest_sites.len();
        infest::sites::register_spawner(&mut state.camps[index], entry.pos, &id, &rules);
        state.dirty |= before != state.camps[index].infest_sites.len();
    }
}

fn spawner_id(data: &Compound) -> Option<String> {
    fn find(tag: &Tag) -> Option<String> {
        match tag {
            Tag::Compound(c) => {
                if let Some(Tag::String(id)) = c.get(&JavaString::from("id")) {
                    if let Ok(id) = id.to_string() { if infest::sites::is_insect_spawner(&id) { return Some(id); } }
                }
                c.values().find_map(find)
            }
            Tag::List(list) => list.iter().find_map(find),
            _ => None,
        }
    }
    ["SpawnData", "normal_config", "ominous_config"].iter().find_map(|key| data.get(&JavaString::from(*key)).and_then(find))
}

pub fn break_block(host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) {
    if event.cancelled { return; }
    let Some(level) = host.level(super::super::DIMENSION) else { return };
    let Some(player) = host.players().acting_player() else { return };
    if player.body(&*host).and_then(|b| b.entity().level(&*host)) != Some(level) { return; }
    let Some(block) = event.state.block().id(&*host) else { return };
    if infest::is_infested_block(block) || matches!(block, "minecraft:spawner" | "minecraft:trial_spawner") {
        state::defer(Deferred::Infest(Note::BlockMined { pos: event.pos, block: block.to_owned(), by_colonist: false }));
    }
}

pub fn note(host: &mut dyn ServerHost, state: &mut State, note: &Note) {
    let Note::BlockMined { pos, block, .. } = note else { return };
    let Some(level) = host.level(super::super::DIMENSION) else { return };
    if level.block_state(&*host, *pos).and_then(|s| s.block().id(&*host)) == Some(block.as_str()) { return; }
    let rules = Settings::of(&state.rules);
    for camp in &mut state.camps {
        if !Claim::of(camp).holds(*pos) { continue; }
        state.dirty |= infest::drop_site_at(camp, *pos);
        if rules.sites && infest::is_infested_block(block) {
            for d in [[1,0,0],[-1,0,0],[0,1,0],[0,-1,0],[0,0,1],[0,0,-1]] {
                let start = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
                let cells = infest::sites::flood_nest(start, &|p| level.block_state(&*host, p).and_then(|s| s.block().id(&*host)).is_some_and(infest::is_infested_block));
                let before = camp.infest_sites.clone();
                infest::sites::register_nest(camp, cells, &rules);
                state.dirty |= before != camp.infest_sites;
            }
        }
    }
}

pub fn reset() { MINE_CURSOR.store(0, Ordering::Relaxed); CHUNK_CURSOR.store(0, Ordering::Relaxed); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotating_scans_stay_within_budget_and_cover_all_positions() {
        let cursor = AtomicU64::new(0);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..3 {
            let batch: Vec<_> = rotating_indices(&cursor, 150, MINE_BUDGET).collect();
            assert!(batch.len() <= MINE_BUDGET as usize);
            seen.extend(batch);
        }
        assert_eq!(seen.len(), 150);
        assert_eq!(rotating_indices(&cursor, 0, MINE_BUDGET).count(), 0);
    }

    #[test]
    fn reads_spawn_data_but_ignores_other_entities() {
        let spawn = |id: &str| Compound::from([(JavaString::from("SpawnData"), Tag::Compound(Compound::from([
            (JavaString::from("entity"), Tag::Compound(Compound::from([(JavaString::from("id"), Tag::String(JavaString::from(id)))]))),
        ])))]);
        assert_eq!(spawner_id(&spawn("minecraft:cave_spider")).as_deref(), Some("minecraft:cave_spider"));
        assert_eq!(spawner_id(&spawn("minecraft:zombie")), None);
    }
}
