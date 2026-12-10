//! I4: spawner chunk scan and infested-stone nest discovery (specs/INFESTATION.md 5).

use crate::core::infest::{self, Note, Settings, SiteKind};
use crate::core::claims::{self, Claim};
use crate::core::camp::ZoneKind;
use crate::engine::state::{self, Deferred, State};
use mod_api::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static CURSOR: AtomicUsize = AtomicUsize::new(0);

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
    for camp in &mut state.camps {
        let zones: Vec<_> = camp.zones.iter().filter(|z| z.kind == ZoneKind::Mine).map(|z| (z.min, z.max)).collect();
        for (min, max) in zones {
            for y in min[1]..=max[1] {
                for x in min[0]..=max[0] {
                    for z in min[2]..=max[2] {
                        let pos = [x, y, z];
                        if camp.infest_sites.iter().any(|s| s.kind == SiteKind::Nest && s.cells.contains(&pos)) { continue; }
                        let cells = infest::sites::flood_nest(pos, &|p| !camp.infest_sites.iter().any(|s| s.kind == SiteKind::Nest && s.cells.contains(&p)) && level.block_state(&*host, p).and_then(|s| s.block().id(&*host)).is_some_and(infest::is_infested_block));
                        if !cells.is_empty() {
                            infest::sites::register_nest(camp, cells, &rules);
                            state.dirty = true;
                        }
                    }
                }
            }
        }
    }
    let mut chunks = Vec::new();
    for (i, camp) in state.camps.iter().enumerate() {
        let claim = Claim::of(camp);
        let [cx, cz] = claims::chunk(claim.heart());
        for x in cx - claim.radius..=cx + claim.radius {
            for z in cz - claim.radius..=cz + claim.radius { chunks.push((i, x, z)); }
        }
    }
    if chunks.is_empty() { return; }
    let (index, x, z) = chunks[CURSOR.fetch_add(1, Ordering::Relaxed) % chunks.len()];
    let min = [x * 16, i32::MIN, z * 16];
    let max = [x * 16 + 16, i32::MAX, z * 16 + 16];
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

pub fn reset() { CURSOR.store(0, Ordering::Relaxed); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_spawn_data_but_ignores_other_entities() {
        let spawn = |id: &str| Compound::from([(JavaString::from("SpawnData"), Tag::Compound(Compound::from([
            (JavaString::from("entity"), Tag::Compound(Compound::from([(JavaString::from("id"), Tag::String(JavaString::from(id)))]))),
        ])))]);
        assert_eq!(spawner_id(&spawn("minecraft:cave_spider")).as_deref(), Some("minecraft:cave_spider"));
        assert_eq!(spawner_id(&spawn("minecraft:zombie")), None);
    }
}
