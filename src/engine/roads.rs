//! Roads (#240): the speed bonus underfoot and the road costs the colonist pathfinder reads.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::*;

use crate::core::Pos;
use crate::core::roads::{DATA_MAP, RoadData, Settings, TAG};

const MODIFIER: &str = "foundry_settlements:road";
const EVERY: u64 = super::filth::SLOW_EVERY;
/// A standing entity is looked at again this often, for a road laid or broken under it.
const RECHECK: u64 = 100;

struct RoadMap;

impl DataMap for RoadMap {
    type Entry = BlockKey;
    type Value = RoadData;

    fn id(&self) -> &str {
        DATA_MAP
    }

    fn decode(&self, value: &Tag) -> Option<RoadData> {
        super::animals::decoded(DATA_MAP, value)
    }
}

pub fn register(r: &mut dyn Registrar) {
    r.register_data_map(RoadMap);
}

/// The rules as last read: paths are planned under the state lock and cannot take it.
static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);
static SEEN: Mutex<Option<Tracker<EntityRef>>> = Mutex::new(None);

pub fn settings() -> Settings {
    SETTINGS.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or_default()
}

pub fn reset() {
    *SETTINGS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The factors of the block at `p` when it is in the road tag.
fn road(host: &dyn Host, level: LevelRef, p: Pos) -> Option<RoadData> {
    let state = level.block_state(host, p)?;
    if host.block_states().is_air(state) == Some(true) {
        return None;
    }
    factors(super::fire::block_in_tag(host, level, p, TAG), || {
        state.block().id(host).and_then(|id| data_map_value(host, "minecraft:block", id, DATA_MAP).ok().flatten())
    })
}

/// Tag membership makes a road, whatever mod the block is from; its data map entry only tunes it.
fn factors<'a>(tagged: bool, data: impl FnOnce() -> Option<&'a Tag>) -> Option<RoadData> {
    tagged.then(|| data().and_then(|tag| super::animals::decoded(DATA_MAP, tag)).unwrap_or_default())
}

/// What a path step onto the colonist cell `p` costs.
pub fn path_cost(host: &dyn Host, level: LevelRef, settings: Settings, p: Pos) -> f32 {
    road(host, level, p).or_else(|| road(host, level, [p[0], p[1] - 1, p[2]])).map_or(1.0, |data| settings.path_cost(data))
}

/// The speed modifier for someone on `road`; players only when the rules say so.
fn bonus(settings: Settings, road: Option<RoadData>, player: bool) -> f64 {
    if player && !settings.players {
        return 0.0;
    }
    road.map_or(0.0, |data| settings.speed_bonus(data))
}

/// Where each entity was last looked at, and what it was given.
struct Tracker<K> {
    rows: HashMap<K, Row>,
}

#[derive(Clone, Copy)]
struct Row {
    cell: Pos,
    settings: Settings,
    checked: u64,
    pass: u64,
    on: bool,
}

impl<K: std::hash::Hash + Eq + Copy> Tracker<K> {
    fn new() -> Self {
        Tracker { rows: HashMap::new() }
    }

    /// Marks `key` present; whether its road has to be looked up again.
    fn due(&mut self, key: K, cell: Pos, settings: Settings, now: u64) -> bool {
        match self.rows.get_mut(&key) {
            Some(row) if row.cell == cell && row.settings == settings && now.saturating_sub(row.checked) < RECHECK => {
                row.pass = now;
                false
            }
            _ => true,
        }
    }

    fn record(&mut self, key: K, cell: Pos, settings: Settings, now: u64, on: bool) {
        self.rows.insert(key, Row { cell, settings, checked: now, pass: now, on });
    }

    /// Forgets the entities this pass did not see; those still holding a bonus.
    fn drop_unseen(&mut self, now: u64) -> Vec<K> {
        let gone = self.rows.iter().filter(|(_, r)| r.pass != now && r.on).map(|(k, _)| *k).collect();
        self.rows.retain(|_, r| r.pass == now);
        gone
    }
}

fn look(host: &mut dyn ServerHost, level: LevelRef, seen: &mut Tracker<EntityRef>, settings: Settings, entity: EntityRef, player: bool, now: u64) {
    let Some(at) = entity.position(&*host) else { return };
    // A hair up reads the road itself where it is lower than a block; a little down reads it under a full one.
    let cell = [at[0].floor() as i32, (at[1] + 0.01).floor() as i32, at[2].floor() as i32];
    if !seen.due(entity, cell, settings, now) {
        return;
    }
    let under = [cell[0], (at[1] - 0.2).floor() as i32, cell[2]];
    let found = road(&*host, level, cell).or_else(|| road(&*host, level, under));
    let want = bonus(settings, found, player);
    super::filth::set_speed_modifier(host, entity, MODIFIER, want);
    seen.record(entity, cell, settings, now, want != 0.0);
}

/// Server only: colonists, colony animals, caravan pack animals (and players, by rule) walk faster on roads.
pub fn speed_pass(host: &mut dyn ServerHost, level: LevelRef, time: u64) {
    if time % EVERY != 0 {
        return;
    }
    let Some((settings, walkers)) = super::state::try_with_state(|s| {
        let mut walkers = Vec::new();
        for camp in &s.camps {
            walkers.extend(camp.colonists.iter().map(|c| c.uuid));
            walkers.extend(camp.herd.iter().map(|a| a.uuid));
            walkers.extend(camp.trade.caravan.iter().flat_map(|c| c.pack_animals.iter().copied()));
        }
        (Settings::of(&s.rules), walkers)
    }) else {
        return;
    };
    *SETTINGS.lock().unwrap_or_else(|e| e.into_inner()) = Some(settings);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_else(Tracker::new);
    for p in host.players().server_players() {
        let Some(body) = p.body(&*host) else { continue };
        if p.level(&*host) == Some(level) {
            look(host, level, &mut seen, settings, body.entity(), true, time);
        }
    }
    for uuid in walkers {
        if let Some(e) = level.entity_by_uuid(&*host, EntityUuid(uuid)) {
            look(host, level, &mut seen, settings, e, false, time);
        }
    }
    // Released animals, departed traders and players gone to another dimension.
    for e in seen.drop_unseen(time) {
        super::filth::set_speed_modifier(host, e, MODIFIER, 0.0);
    }
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(seen);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROAD: Option<RoadData> = Some(RoadData { speed_percent: None, path_cost_percent: None });

    #[test]
    fn the_bonus_is_there_on_a_road_and_gone_off_it() {
        let s = Settings::default();
        assert_eq!(bonus(s, ROAD, false), 0.5);
        assert_eq!(bonus(s, None, false), 0.0);
        assert_eq!(bonus(s, ROAD, true), 0.0);
        assert_eq!(bonus(Settings { players: true, ..s }, ROAD, true), 0.5);
    }

    #[test]
    fn any_tagged_block_is_a_road_and_its_data_map_entry_tunes_it() {
        let s = Settings::default();
        let own = Tag::Compound(Compound::from([(JavaString::from("speed_percent"), Tag::Int(200))]));
        assert_eq!(bonus(s, factors(true, || None), false), 0.5);
        assert_eq!(bonus(s, factors(true, || Some(&own)), false), 1.0);
        assert_eq!(bonus(s, factors(false, || Some(&own)), false), 0.0);
    }

    /// The ids of a block tag once each file is stacked on the ones before, as datapacks are.
    fn stacked(files: &[&str]) -> std::collections::HashSet<String> {
        let mut ids = std::collections::HashSet::new();
        for file in files {
            let tag: serde_json::Value = serde_json::from_str(file).unwrap();
            if tag["replace"] == true {
                ids.clear();
            }
            let values = tag["values"].as_array().unwrap();
            ids.extend(values.iter().filter_map(|v| v.as_str().or_else(|| v["id"].as_str())).map(str::to_owned));
        }
        ids
    }

    #[test]
    fn a_modded_block_added_by_a_tag_file_gets_the_road_speed() {
        const OWN: &str = include_str!("../../data/foundry_settlements/tags/block/road.json");
        const PACK: &str = include_str!("../core/tests/fixtures/road_modded_tag.json");
        let s = Settings::default();
        let speed = |files: &[&str], id: &str| bonus(s, factors(stacked(files).contains(id), || None), false);
        assert_eq!(speed(&[OWN], "examplemod:basalt_paving"), 0.0);
        assert_eq!(speed(&[OWN, PACK], "examplemod:basalt_paving"), 0.5);
        assert_eq!(speed(&[OWN, PACK], "minecraft:gravel"), 0.5, "the pack adds to the mod's roads");
        let cost = factors(stacked(&[OWN, PACK]).contains("examplemod:basalt_paving"), || None).map(|d| s.path_cost(d));
        assert!(cost.is_some_and(|c| c < 1.0));
    }

    #[test]
    fn a_road_is_looked_up_again_only_on_a_new_block_a_new_rule_or_after_a_while() {
        let (mut t, s) = (Tracker::<u32>::new(), Settings::default());
        assert!(t.due(1, [0, 64, 0], s, 5));
        t.record(1, [0, 64, 0], s, 5, true);
        assert!(!t.due(1, [0, 64, 0], s, 10));
        assert!(t.due(1, [1, 64, 0], s, 10));
        assert!(t.due(1, [0, 64, 0], Settings { speed_percent: 200, ..s }, 10));
        assert!(t.due(1, [0, 64, 0], s, 5 + RECHECK));
    }

    #[test]
    fn an_entity_no_longer_tracked_gives_its_bonus_back_once() {
        let (mut t, s) = (Tracker::<u32>::new(), Settings::default());
        t.record(1, [0, 64, 0], s, 5, true);
        t.record(2, [0, 64, 0], s, 5, false);
        assert_eq!(t.drop_unseen(10), [1]);
        assert!(t.drop_unseen(15).is_empty());
    }
}
