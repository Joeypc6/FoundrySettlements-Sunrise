use crate::core::bandit_camp;
use crate::core::easy_events::{CRATE_FALL, MadState};
use crate::core::war_machine::{self, Affliction, Phase};
use crate::core::jade_view;
use crate::core::camp::Workplace;
use crate::core::siege_camp;
use crate::core::factions::Status as FactionStatus;
use crate::core::sealed_crypt;
use crate::core::fortress;
use crate::core::animals::Owner;
use crate::core::animals::data::AnimalDef;
use crate::core::camp::Camp;
use crate::core::diplomacy::Precept;
use crate::core::event_registry::{
    AnimalChange, EventDef, EventCategory, EventDifficulty, EventLoadError, EventRegistry, EventSettings, MobDisposition, can_schedule_big_threat,
    parse_event, pick_weighted, resource_to_event_id, threat_budget,
};
use crate::core::event_scope::{EventScope, Sky};
use crate::core::events::{
    EventState, PlannedEvent, Role, daylight_level, is_wild_animal_spawn, ticks_until_its_hour, wildlife_roll, wildlife_spawn_kept,
};
use crate::core::factions::{FactionKind, Why};
use crate::core::markers;
use crate::core::prison::Kind as PrisonKind;
use crate::core::rules::Rules;
use crate::core::temperature::{Climate, Dim, outdoor_c};
use crate::core::traders::{
    Act, DAY, EMERALD, SILVER, Kind as TraderKind, TradeState, prisoner_sell_price, sell_price,
};
use crate::core::events::Rescue;
use crate::core::jail::Duty;
use crate::core::wild::TAME_RETRY;
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, Work, World};
use std::path::Path;
use std::sync::Arc;

#[path = "hazards_tests.rs"]
mod hazards_tests;

const WILD_ANIMAL: u128 = 42;

#[derive(Default)]
struct EventMockWorld {
    time: u64,
    next_guest: u128,
    guest_at: Option<Vec3>,
    climate: Option<Climate>,
    spawned_mobs: Vec<(String, Pos, u32, MobDisposition)>,
    spawned_items: Vec<(Pos, Option<String>, Option<String>, u32, bool)>,
    spawned_raiders: u32,
    blocks: std::collections::BTreeMap<Pos, String>,
    /// Water as the engine reports it: `block` reads it as air.
    water: std::collections::BTreeSet<Pos>,
    set_blocks: std::collections::BTreeMap<Pos, String>,
    crates: Vec<(Pos, String)>,
    /// How many fills the next crates are refused.
    refused_fills: u32,
    /// How many drops of a filled crate's leftover are refused, and where leftovers were dropped.
    refused_drops: u32,
    rest_dropped: Vec<Pos>,
    ground_away: bool,
    /// Blocks an event places show up in `block` at once.
    live: bool,
    killed: Vec<ColonistId>,
    persisted: u32,
    weather_accept: bool,
    weather_calls: Vec<(i32, i32, bool, bool)>,
    strikes: Vec<[i32; 2]>,
    structure_size: Option<Pos>,
    structure_blocked: bool,
    placed: Vec<(String, Pos)>,
    queue_structures: bool,
    structure_result: Option<(Pos, bool)>,
    functions: Vec<String>,
    roofed: bool,
    spawners: std::collections::BTreeSet<Pos>,
    crew: Vec<(&'static str, Pos)>,
    unloaded: bool,
    watched: bool,
    dead: std::collections::BTreeSet<u128>,
    missing: std::collections::BTreeSet<u128>,
    removed: Vec<u128>,
    posted: Vec<u128>,
    broken: Vec<Pos>,
    bursts: Vec<Pos>,
    targets: Vec<Vec3>,
    turret_shots: u32,
    away: std::collections::BTreeSet<ColonistId>,
    sky: bool,
    far_off: bool,
    foreign_from_x: Option<i32>,
    /// Every column from this corner on, along both axes, is another settlement's.
    foreign_corner: Option<[i32; 2]>,
    unloaded_from_x: Option<i32>,
    /// A lightning rod every bolt goes to.
    rod: Option<Pos>,
    owned: Vec<(Owner, Pos)>,
    players: Vec<Pos>,
    /// Colonists whose death the hooks no longer cancel.
    unprotected: std::collections::BTreeSet<ColonistId>,
    /// Nothing solid anywhere.
    void: bool,
    wild: bool,
    wild_calls: Vec<(u32, Pos, AnimalChange)>,
    herd_spawns: Vec<(u32, String, u32)>,
    containers: std::collections::BTreeMap<Pos, Counts>,
    night: bool,
    animal: MadState,
    calmed: Vec<u128>,
    falling_from: Vec<Pos>,
    marked: Vec<Pos>,
    biomes: std::collections::BTreeSet<(Pos, String)>,
    biome_unknown: bool,
    letter_sounds: Vec<(Vec<u128>, String)>,
}

impl World for EventMockWorld {
    fn biome_is(&self, p: Pos, selector: &str) -> Option<bool> {
        (!self.biome_unknown).then(|| self.biomes.contains(&(p, selector.to_owned())))
    }
    fn event_letter_sound(&mut self, players: &[u128], sound: &str) {
        self.letter_sounds.push((players.to_vec(), sound.to_owned()));
    }
    fn turret_targets(&self, _at: Pos, _radius: f64) -> Vec<Vec3> {
        self.targets.clone()
    }
    fn turret_shoot(&mut self, _from: Vec3, _velocity: Vec3) -> bool {
        self.turret_shots += 1;
        true
    }
    fn event_structure_size(&mut self, _id: &str, _at: Pos) -> Option<Pos> {
        self.structure_size
    }
    fn event_volume_empty(&self, _at: Pos, _size: Pos) -> bool {
        !self.structure_blocked
    }
    fn event_place_structure(&mut self, id: &str, at: Pos) -> Option<bool> {
        self.placed.push((id.to_owned(), at));
        if self.queue_structures {
            return None;
        }
        if id.starts_with("foundry_settlements:fortress/") {
            for (i, part) in fortress::PARTS.iter().enumerate() {
                self.blocks.insert([at[0] + i as i32, at[1], at[2]], (*part).to_owned());
            }
        }
        if id == bandit_camp::TEMPLATE {
            self.spawners.extend([[at[0] + 1, at[1], at[2] + 1], [at[0] + 3, at[1], at[2] + 3]]);
        }
        if id == siege_camp::TEMPLATE {
            for p in [[5, 0, 5], [7, 0, 7]] {
                self.blocks.insert([at[0] + p[0], at[1] + p[1], at[2] + p[2]], siege_camp::SUPPLY.into());
            }
        }
        Some(true)
    }
    fn event_structure_result(&mut self, at: Pos) -> Option<bool> {
        let (spot, placed) = self.structure_result?;
        (spot == at).then_some(placed)
    }
    fn siege_crew(&mut self, kind: &'static str, at: Pos) -> Option<u128> {
        self.crew.push((kind, at));
        Some(self.crew.len() as u128)
    }
    fn siege_post(&mut self, uuid: u128) {
        self.posted.push(uuid);
    }
    fn player_within(&self, _pos: Pos, _radius: f64) -> bool {
        self.watched
    }
    fn player_near(&self, pos: Pos, radius: f64) -> bool {
        self.players.iter().any(|p| (0..3).map(|i| f64::from(p[i] - pos[i]).powi(2)).sum::<f64>() <= radius * radius)
    }
    fn owners_near(&self, at: Pos, radius: i32) -> Vec<Owner> {
        self.owned.iter().filter(|(_, p)| (0..3).all(|i| (p[i] - at[i]).abs() <= radius)).map(|o| o.0).collect()
    }
    fn surface_y(&self, x: i32, z: i32) -> Option<i32> {
        let top = (-64..320).rev().find(|&y| self.is_water([x, y, z]) || self.block([x, y, z]) != BlockView::Air).unwrap_or(-65);
        (self.block([x, top, z]) != BlockView::Unloaded).then_some(top)
    }
    fn raider_health(&self, uuid: u128) -> Option<(f32, f32)> {
        if self.missing.contains(&uuid) {
            return None;
        }
        Some((if self.dead.contains(&uuid) { 0.0 } else { 20.0 }, 20.0))
    }
    fn raider_remove(&mut self, uuid: u128) {
        self.removed.push(uuid);
    }
    fn raider_break(&mut self, pos: Pos, _drop: bool) -> bool {
        self.broken.push(pos);
        self.blocks.remove(&pos).is_some()
    }
    fn mortar_burst(&mut self, at: Pos) {
        self.bursts.push(at);
    }
    fn full_state(&self, p: Pos) -> Option<(String, Vec<(String, String)>)> {
        self.blocks.get(&p).map(|id| (id.clone(), Vec::new()))
    }
    fn hardness(&self, _pos: Pos) -> Option<f32> {
        Some(2.0)
    }
    fn event_run_function(&mut self, id: &str) -> bool {
        self.functions.push(id.to_owned());
        true
    }
    fn event_lightning_target(&mut self, x: i32, z: i32) -> Option<Pos> {
        Some(self.rod.unwrap_or([x, 64, z]))
    }
    fn event_lightning(&mut self, at: Pos) -> bool {
        self.strikes.push([at[0], at[2]]);
        true
    }
    fn event_set_weather(&mut self, clear: i32, duration: i32, rain: bool, thunder: bool) -> bool {
        self.weather_calls.push((clear, duration, rain, thunder));
        self.weather_accept
    }
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        self.night
    }
    fn climate_at(&self, _p: Pos) -> Option<Climate> {
        self.climate
    }
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
        (!self.away.contains(&c)).then_some(if self.far_off { [200.5, 64.0, 0.5] } else { [0.5, 64.0, 0.5] })
    }
    fn open_sky(&self, _p: Pos) -> bool {
        self.sky
    }
    fn foreign_claim(&self, p: Pos, _own: Pos) -> bool {
        self.foreign_from_x.is_some_and(|x| p[0] >= x) || self.foreign_corner.is_some_and(|c| p[0] >= c[0] && p[2] >= c[1])
    }
    fn event_spawn_herd(&mut self, colony: u32, entity: &str, at: Pos, count: u32) -> u32 {
        self.herd_spawns.push((colony, entity.to_owned(), count));
        self.spawn_event_mobs(entity, at, count, MobDisposition::Tame)
    }
    fn event_wild_animal(&mut self, colony: u32, near: Pos, _radius: u32, change: AnimalChange, _seed: u64) -> Option<u128> {
        if self.wild {
            self.wild_calls.push((colony, near, change));
        }
        self.wild.then_some(WILD_ANIMAL)
    }
    fn mad_animal(&self, _uuid: u128) -> MadState {
        self.animal
    }
    fn calm_animal(&mut self, uuid: u128) {
        self.calmed.push(uuid);
    }
    fn event_falling_crate(&mut self, from: Pos) {
        self.falling_from.push(from);
    }
    fn blight_mark(&mut self, at: Pos) {
        self.marked.push(at);
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if self.ground_away || self.unloaded_from_x.is_some_and(|x| p[0] >= x) {
            return BlockView::Unloaded;
        }
        if self.void {
            return BlockView::Air;
        }
        if self.roofed && p[1] == 70 {
            return BlockView::Block { id: "minecraft:stone".into(), mature: false };
        }
        if self.live && self.blocks.get(&p).is_some_and(|id| id == "minecraft:air") {
            return BlockView::Air;
        }
        if let Some(id) = self.blocks.get(&p) {
            BlockView::Block { id: id.clone(), mature: false }
        } else if self.spawners.contains(&p) {
            if self.unloaded { BlockView::Unloaded } else { BlockView::Block { id: bandit_camp::SPAWNER.into(), mature: false } }
        } else if p[1] < 64 {
            BlockView::Block { id: "minecraft:grass_block".into(), mature: false }
        } else {
            BlockView::Air
        }
    }
    fn is_water(&self, p: Pos) -> bool {
        self.water.contains(&p) || self.blocks.get(&p).is_some_and(|id| id == "minecraft:water")
    }
    fn container(&self, p: Pos) -> Option<Counts> {
        self.containers.get(&p).cloned()
    }
    fn cargo(&self, _c: ColonistId) -> Counts {
        Counts::default()
    }
    fn take(&mut self, _c: ColonistId, _from: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn put(&mut self, _c: ColonistId, _to: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Ok(0)
    }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        Ok(())
    }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Ok(())
    }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
        Ok(())
    }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
        Ok(0)
    }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
        Ok(())
    }
    fn guest_spawn(&mut self, _name: &str, _at: Vec3) -> Result<u128, Reason> {
        self.next_guest += 1;
        Ok(1000 + self.next_guest)
    }
    fn guest_pos(&self, _uuid: u128) -> Option<Vec3> {
        self.guest_at
    }
    fn spawn_raiders(&mut self, _at: Pos, n: u32) -> u32 {
        self.spawned_raiders += n;
        n
    }
    fn spawn_event_mobs(&mut self, entity: &str, at: Pos, count: u32, disposition: MobDisposition) -> u32 {
        self.spawned_mobs.push((entity.to_owned(), at, count, disposition));
        count
    }
    fn spawn_event_items(&mut self, at: Pos, loot_table: Option<&str>, item: Option<&str>, count: u32, crates: bool) -> u32 {
        self.spawned_items.push((at, loot_table.map(str::to_owned), item.map(str::to_owned), count, crates));
        1
    }
    fn event_set_block(&mut self, at: Pos, id: &str) -> bool {
        self.set_blocks.insert(at, id.to_owned());
        if self.live {
            self.blocks.insert(at, id.to_owned());
        }
        true
    }
    fn event_crate(&mut self, at: Pos, loot_table: &str) -> bool {
        if self.refused_fills > 0 {
            self.refused_fills -= 1;
            return false;
        }
        self.crates.push((at, loot_table.to_owned()));
        true
    }
    fn persist_soon(&mut self) {
        self.persisted += 1;
    }
    fn protect_from_death(&mut self, c: ColonistId, on: bool) -> bool {
        if on { self.unprotected.remove(&c) } else { self.unprotected.insert(c) };
        true
    }
    fn kill(&mut self, c: ColonistId, _cause: &crate::core::Line) -> Result<(), Reason> {
        if !self.unprotected.contains(&c) {
            return Err(Reason::Refused("its death is cancelled".into()));
        }
        self.killed.push(c);
        Ok(())
    }
    fn event_crate_rest(&mut self, at: Pos) -> bool {
        if self.refused_drops > 0 {
            self.refused_drops -= 1;
            return false;
        }
        self.rest_dropped.push(at);
        true
    }
}

fn field_and_cable() -> std::collections::BTreeMap<Pos, String> {
    [([2, 64, 0], "minecraft:wheat"), ([3, 64, 0], "minecraft:wheat"), ([-3, 64, 0], "foundry_settlements:copper_cable_1x")]
        .into_iter()
        .map(|(p, id)| (p, id.to_owned()))
        .collect()
}

pub(super) fn test_camp(colonists: usize) -> Camp {
    let mut camp = Camp::new(1, "Testville", [0, 64, 0]);
    camp.factions.ensure(42, 50);
    for i in 0..colonists {
        camp.recruit(10 + i as u128, &format!("Col{i}"), 0);
    }
    camp
}

#[test]
fn ransom_offer_event_requires_an_eligible_captive_and_records_only_success() {
    use crate::core::downed_fate::Kidnapped;
    use crate::core::factions::FactionKind;
    use crate::core::kidnap::{CaptiveState, KidnappedRecord};

    let mut camp = test_camp(1);
    let mut world = EventMockWorld::default();
    let registry = camp.event_registry();
    let def = registry.get("ransom_offer").unwrap();
    assert!(!camp.event_def_ok(def, 100));
    assert!(camp.fire_event_by_id(&mut world, 100, "ransom_offer", None).is_err());
    assert!(camp.trade.events.last.is_empty());

    let colonist = camp.colonists[0].clone();
    let info = Kidnapped {
        record_id: colonist.id.0,
        name: colonist.name.clone(),
        faction: FactionKind::Barbarians.slot(),
        by_kind: "barbarian".into(),
        since: 0,
        ransom: 70,
        demanded: false,
    };
    let look = colonist.look_id();
    camp.kidnapped.push(KidnappedRecord::new(info, colonist, look, 0));
    camp.kidnapped[0].info.faction = u8::MAX;
    assert!(!camp.event_def_ok(def, 100));
    assert!(camp.fire_event_by_id(&mut world, 100, "ransom_offer", None).is_err());
    camp.kidnapped[0].info.faction = FactionKind::Barbarians.slot();
    camp.kidnapped[0].hours = u32::MAX;
    assert!(!camp.event_def_ok(def, 100));
    assert!(camp.fire_event_by_id(&mut world, 100, "ransom_offer", None).is_err());
    camp.kidnapped[0].hours = 0;
    assert!(camp.event_def_ok(def, 100));
    assert!(camp.fire_event_by_id(&mut world, 100, "ransom_offer", None).is_ok());
    let record = &camp.kidnapped[0];
    assert_eq!(record.demand.unwrap().until, record.hours + 24);
    assert!(record.info.demanded);
    assert_eq!(camp.rt.jail.notes.last().unwrap().key, "message.foundry_settlements.ransom_offer");
    assert_eq!(camp.trade.events.last.get("ransom_offer"), Some(&100));
    assert!(camp.fire_event_by_id(&mut world, 101, "ransom_offer", None).is_err());
    assert_eq!(camp.trade.events.last.get("ransom_offer"), Some(&100));

    let saved = serde_json::to_string(&camp.kidnapped).unwrap();
    camp.kidnapped = serde_json::from_str(&saved).unwrap();
    let until = camp.kidnapped[0].demand.unwrap().until;
    camp.kidnapped[0].hours = until;
    assert!(!camp.event_def_ok(def, 100 + 2 * DAY));
    assert!(camp.fire_event_by_id(&mut world, 100 + 2 * DAY, "ransom_offer", None).is_err());
    camp.kidnapped[0].state = CaptiveState::Escaping { arrives: until + 1, safe: true };
    assert!(camp.fire_event_by_id(&mut world, 100 + 2 * DAY, "ransom_offer", None).is_err());
}

#[test]
fn ransom_offer_scheduled_and_old_save_cannot_repeat() {
    use crate::core::downed_fate::Kidnapped;
    use crate::core::factions::FactionKind;
    use crate::core::kidnap::KidnappedRecord;

    let mut camp = test_camp(1);
    let colonist = camp.colonists[0].clone();
    let info = Kidnapped {
        record_id: colonist.id.0,
        name: colonist.name.clone(),
        faction: FactionKind::Barbarians.slot(),
        by_kind: "barbarian".into(),
        since: 0,
        ransom: 70,
        demanded: false,
    };
    let look = colonist.look_id();
    let record = KidnappedRecord::new(info, colonist, look, 0);
    let mut old = serde_json::to_value(&record).unwrap();
    let fields = old.as_object_mut().unwrap();
    for key in ["state", "state_hour", "hours", "rem", "done", "seen_at", "news", "demand", "rumour", "reveal", "flags"] {
        fields.remove(key);
    }
    camp.kidnapped.push(serde_json::from_value(old.clone()).unwrap());
    let mut reg = EventRegistry::empty();
    reg.load_json("foundry_settlements:ransom_offer", include_str!("../../../data/foundry_settlements/foundry_events/ransom_offer.json")).unwrap();
    camp.rt.trade.event_registry = Some(Arc::new(reg));
    let now = 10 * DAY;
    camp.trade.events.next_at = now;
    let mut world = EventMockWorld { time: now, ..Default::default() };
    camp.events_step(&mut world, now);
    assert_eq!(camp.kidnapped[0].demand.unwrap().until, 24);
    assert_eq!(camp.trade.events.count, 1);
    assert_eq!(camp.rt.jail.notes.last().unwrap().key, "message.foundry_settlements.ransom_offer");

    old["info"]["demanded"] = serde_json::json!(true);
    let mut restored: KidnappedRecord = serde_json::from_value(old).unwrap();
    assert!(restored.demand.is_some());
    restored.demand = None;
    restored.flags = 0;
    camp.kidnapped[0] = restored;
    camp.trade.events.next_at = now + 2 * DAY;
    camp.trade.events.planned = None;
    camp.events_step(&mut world, now + 2 * DAY);
    assert!(camp.kidnapped[0].demand.is_none());
    assert_eq!(camp.trade.events.count, 1);
}

#[test]
fn ransom_offer_event_reports_saturated_deadline() {
    use crate::core::downed_fate::Kidnapped;
    use crate::core::factions::FactionKind;
    use crate::core::kidnap::KidnappedRecord;

    let mut camp = test_camp(1);
    let colonist = camp.colonists[0].clone();
    let info = Kidnapped {
        record_id: colonist.id.0,
        name: colonist.name.clone(),
        faction: FactionKind::Barbarians.slot(),
        by_kind: "barbarian".into(),
        since: 0,
        ransom: 70,
        demanded: false,
    };
    let look = colonist.look_id();
    camp.kidnapped.push(KidnappedRecord::new(info, colonist, look, 0));
    camp.kidnapped[0].hours = u32::MAX - 3;
    let mut world = EventMockWorld::default();
    assert!(camp.fire_event_by_id(&mut world, 100, "ransom_offer", None).is_ok());
    assert_eq!(camp.kidnapped[0].demand.unwrap().until, u32::MAX);
    assert!(camp.rt.jail.notes.last().unwrap().to_english().contains("3 h left"));
}

#[test]
fn shipped_event_files_parse_and_validate() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/foundry_events");
    let mut count = 0;
    let mut reg = EventRegistry::empty();
    for entry in std::fs::read_dir(&dir).expect("foundry_events dir exists") {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let id = format!("foundry_settlements:{stem}");
        let raw = std::fs::read_to_string(&path).unwrap();
        reg.load_json(&id, &raw).unwrap_or_else(|e| panic!("shipped file failed: {e}"));
        count += 1;
    }
    assert_eq!(count, 50, "expected 50 shipped events, got {count}");
    let shipped = EventRegistry::shipped();
    assert_eq!(shipped.len(), count);
    for key in [
        "wanderer",
        "eerie_hum",
        "calm_wind",
        "ransom_offer",
        "refugee",
        "crash",
        "visitor",
        "night_lights",
        "colony_feast",
        "animals_join",
        "animal_self_tame",
        "supply_crates",
        "meteorite",
        "masterwork",
        "heat_wave",
        "cold_snap",
        "eclipse",
        "power_storm",
        "short_circuit",
        "mad_animal",
        "crop_blight",
        "social_letter",
        "long_winter",
        "tax_collector",
        "lightning_storm",
        "drought",
        "prison_break",
        "ash_fall",
        "roof_collapse",
        "bandit_camp",
        "war_machine",
        "siege_camp",
        "curse_stone",
        "sealed_crypt",
        "field_fortress",
        "faction_politics",
        "airship_trader",
        "disease_outbreak",
        "faction_demand",
        "peace_talks",
        "wild_person",
        "heart_attack",
        "river_flood",
        "lava_flow",
    ] {
        assert!(shipped.get(key).is_some(), "missing shipped event {key}");
        assert!(shipped.get(&format!("minecraft:{key}")).is_some(), "bare command id lookup failed for {key}");
    }
    assert_eq!(
        resource_to_event_id("example", "foundry_events/cold_snap.json").as_deref(),
        Some("example:cold_snap")
    );
}

#[test]
fn unknown_effect_type_is_rejected_with_clear_error() {
    let bad = r#"{
        "category": "good",
        "effects": [{ "type": "summon_meteor_swarm", "power": 5 }]
    }"#;
    let err = parse_event("test:bad", bad).expect_err("unknown effect must fail");
    assert!(matches!(err, EventLoadError::UnknownEffect { ref effect_type, .. } if effect_type == "summon_meteor_swarm"));
    let msg = err.to_string();
    assert!(msg.contains("summon_meteor_swarm") && msg.contains("unknown effect type"), "{msg}");
}

#[test]
fn invalid_event_parameters_are_rejected() {
    let neg_weight = r#"{"category":"good","weight":-1.0,"effects":[{"type":"temperature_offset","delta_c":-5.0}]}"#;
    assert!(parse_event("test:neg", neg_weight).is_err());

    let bad_dur = r#"{"category":"weather","duration":{"days":[5,2]},"effects":[{"type":"temperature_offset","delta_c":-5.0}]}"#;
    assert!(parse_event("test:dur", bad_dur).is_err());

    let empty_effects = r#"{"category":"good","effects":[]}"#;
    assert!(parse_event("test:empty", empty_effects).is_err());

    let zero_mobs = r#"{"category":"threat_small","effects":[{"type":"spawn_mobs","entity":"minecraft:wolf","count":0}]}"#;
    assert!(parse_event("test:mobs", zero_mobs).is_err());

    let no_item = r#"{"category":"good","effects":[{"type":"spawn_items","crates":true}]}"#;
    assert!(parse_event("test:items", no_item).is_err());
}

#[test]
fn mood_raw_ranges_validate_and_roll_with_the_event_seed() {
    let reversed = r#"{"category":"neutral","effects":[{"type":"mood","thought":"eerie_hum","raw_range":[-12,-40]}]}"#;
    let conflicting = r#"{"category":"neutral","effects":[{"type":"mood","thought":"eerie_hum","raw":-20,"raw_range":[-40,-12]}]}"#;
    assert!(parse_event("test:reversed", reversed).is_err());
    assert!(parse_event("test:conflicting", conflicting).is_err());

    let ranged = r#"{"category":"neutral","duration":{"ticks":[12000,36000]},"effects":[{"type":"mood","thought":"eerie_hum","raw_range":[-40,-12]}]}"#;
    let event = parse_event("test:ranged", ranged).unwrap();
    let mut first = test_camp(1);
    let mut second = test_camp(1);
    let mut world = EventMockWorld::default();
    assert!(first.fire_event_def(&mut world, 123, &event, None, true));
    assert!(second.fire_event_def(&mut world, 123, &event, None, true));
    let first_thought = first.colonists[0].thoughts.list.last().unwrap();
    let second_thought = second.colonists[0].thoughts.list.last().unwrap();
    assert!((-40..=-12).contains(&first_thought.raw));
    assert_eq!(first_thought.raw, second_thought.raw);
    assert_eq!(first_thought.until, second_thought.until);
}

#[test]
fn a_fixed_mood_lasts_the_rolled_event_duration() {
    let event = parse_event("test:calm", r#"{"category":"good","duration":{"ticks":[12000,36000]},"effects":[{"type":"mood","thought":"calm_wind","raw":16}]}"#).unwrap();
    let mut camp = test_camp(1);
    let mut world = EventMockWorld::default();
    assert!(camp.fire_event_def(&mut world, 456, &event, None, true));
    let thought = camp.colonists[0].thoughts.list.last().unwrap();
    assert_eq!(thought.raw, 16);
    assert!((12_000..=36_000).contains(&(thought.until - 456)));
}

#[test]
fn eerie_hum_and_calm_wind_have_english_and_german_text() {
    let en: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/lang/en_us.json")).unwrap();
    let de: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/lang/de_de.json")).unwrap();
    for key in [
        "message.foundry_settlements.event_eerie_hum",
        "message.foundry_settlements.event_calm_wind",
        "thought.foundry_settlements.eerie_hum",
        "thought.foundry_settlements.calm_wind",
    ] {
        assert!(en.get(key).is_some(), "en_us.json missing {key}");
        assert!(de.get(key).is_some(), "de_de.json missing {key}");
    }
}

#[test]
fn pacing_budget_scales_with_population_wealth_days_and_difficulty() {
    let small = threat_budget(2, 100.0, 2, EventDifficulty::Normal);
    let bigger_pop = threat_budget(10, 100.0, 2, EventDifficulty::Normal);
    let bigger_wealth = threat_budget(2, 5000.0, 2, EventDifficulty::Normal);
    let later = threat_budget(2, 100.0, 30, EventDifficulty::Normal);
    assert!(bigger_pop > small);
    assert!(bigger_wealth > small);
    assert!(later > small);

    let easy = threat_budget(6, 1000.0, 10, EventDifficulty::Easy);
    let normal = threat_budget(6, 1000.0, 10, EventDifficulty::Normal);
    let hard = threat_budget(6, 1000.0, 10, EventDifficulty::Hard);
    assert!(easy < normal && normal < hard);
}

#[test]
fn pacing_never_schedules_two_big_threats_inside_min_gap() {
    let big = parse_event(
        "test:big_threat",
        r#"{
            "category": "threat_big",
            "weight": 10.0,
            "cooldown_days": 0,
            "effects": [{ "type": "spawn_mobs", "entity": "minecraft:zombie", "count": 2 }]
        }"#,
    )
    .unwrap();
    let settings = EventSettings { enabled: true, difficulty: EventDifficulty::Hard, min_gap_days: 3, narrator: Default::default() };
    let t0 = 5 * DAY;
    assert!(can_schedule_big_threat(None, t0, settings));
    assert!(!can_schedule_big_threat(Some(t0), t0 + DAY, settings));
    assert!(!can_schedule_big_threat(Some(t0), t0 + 3 * DAY - 1, settings));
    assert!(can_schedule_big_threat(Some(t0), t0 + 3 * DAY, settings));

    let candidates = [&big];
    assert!(pick_weighted(&candidates, 500.0, Some(t0), t0 + 2 * DAY, settings, 123).is_none());
    assert!(pick_weighted(&candidates, 500.0, Some(t0), t0 + 3 * DAY, settings, 123).is_some());

    // End-to-end through Camp::events_step: a second big threat never fires inside min_gap_days.
    let mut reg = EventRegistry::empty();
    reg.insert(big);
    let mut camp = test_camp(6);
    camp.rt.rules.storyteller = false;
    camp.rt.rules.events_min_gap_days = 3;
    camp.rt.rules.events_difficulty = "hard".into();
    camp.rt.trade.event_registry = Some(Arc::new(reg));
    let mut w = EventMockWorld::default();
    w.time = 10 * DAY;
    let t = w.time;
    camp.trade.events.next_at = t;
    camp.events_step(&mut w, t);
    assert_eq!(w.spawned_mobs.len(), 1);
    assert_eq!(camp.trade.events.last_big_threat_at, Some(10 * DAY));

    // Try to trigger again 2 days later (inside 3-day min gap): must be blocked.
    w.time = 12 * DAY;
    let t = w.time;
    camp.trade.events.next_at = t;
    camp.events_step(&mut w, t);
    assert_eq!(w.spawned_mobs.len(), 1, "second big threat must not fire inside min_gap_days");

    // At 3 days later: allowed again.
    w.time = 13 * DAY;
    let t = w.time;
    camp.trade.events.next_at = t;
    camp.events_step(&mut w, t);
    assert_eq!(w.spawned_mobs.len(), 2);
}

#[test]
fn events_enabled_false_pauses_schedule_but_allows_forced_fire() {
    let mut camp = test_camp(3);
    camp.rt.rules.events_enabled = false;
    let mut w = EventMockWorld { time: 10 * DAY, ..Default::default() };
    let t = w.time;
    camp.trade.events.next_at = t;
    camp.events_step(&mut w, t);
    assert_eq!(camp.trade.events.count, 0);
    assert!(camp.trade.guests.is_empty());

    camp.rt.trade.force_event_id = Some(("wanderer".into(), None));
    camp.events_step(&mut w, t);
    assert_eq!(camp.trade.guests.len(), 1);
    assert!(matches!(camp.trade.guests[0].role, Role::Wanderer { .. }));
}

#[test]
fn all_six_effect_steps_execute_and_expire_cleanly() {
    let json = r#"{
        "category": "weather",
        "weight": 1.0,
        "cooldown_days": 2,
        "duration": { "ticks": 4000 },
        "letter": {
            "key": "message.test.combo",
            "fallback": "A strange front swept over the camp.",
            "kind": "neutral"
        },
        "effects": [
            { "type": "mood", "thought": "event_awe", "raw": 5, "duration_days": 1, "targets": "all" },
            { "type": "spawn_mobs", "entity": "minecraft:wolf", "count": [2, 3], "disposition": "frenzied", "at": "point" },
            { "type": "spawn_items", "loot_table": "minecraft:chests/simple_dungeon", "item": "minecraft:bread", "count": 4, "crates": true, "at": "point" },
            { "type": "temperature_offset", "delta_c": -12.0 },
            { "type": "faction_goodwill", "faction": "random_friendly", "delta": 8.0 },
            { "type": "marker", "label_key": "marker.test.front", "label_fallback": "Cold front", "colour": 3447003, "duration_hours": 4, "at": "point" }
        ]
    }"#;
    let mut reg = EventRegistry::shipped();
    reg.load_json("test:combo", json).unwrap();
    let mut camp = test_camp(3);
    camp.rt.trade.event_registry = Some(Arc::new(reg));
    let mut w = EventMockWorld {
        time: 5 * DAY,
        climate: Some(Climate { biome_t: 0.8, frozen: false, raining: false, day_time: 8000, dim: Dim::Overworld, y: 64, season_c: 0.0 }),
        ..Default::default()
    };
    let base_temp = outdoor_c(&w.climate.unwrap());
    let before_goodwill: Vec<f32> = camp.factions.list.iter().map(|f| f.goodwill).collect();

    let t = w.time;
    let fired = camp.fire_event_by_id(&mut w, t, "test:combo", Some([12, 64, -8])).unwrap();
    assert_eq!(fired, "test:combo");

    // 1. Mood applied to all 3 colonists.
    for c in &camp.colonists {
        assert!(c.thoughts.list.iter().any(|t| t.key == "event_awe" && t.raw == 5));
    }
    // 2. Mobs spawned with frenzied disposition at overridden point.
    assert_eq!(w.spawned_mobs.len(), 1);
    assert_eq!(w.spawned_mobs[0].0, "minecraft:wolf");
    assert_eq!(w.spawned_mobs[0].1, [12, 64, -8]);
    assert!((2..=3).contains(&w.spawned_mobs[0].2));
    assert_eq!(w.spawned_mobs[0].3, MobDisposition::Frenzied);
    // 3. Items spawned with crates=true.
    assert_eq!(w.spawned_items.len(), 1);
    assert_eq!(w.spawned_items[0].1.as_deref(), Some("minecraft:chests/simple_dungeon"));
    assert_eq!(w.spawned_items[0].2.as_deref(), Some("minecraft:bread"));
    assert_eq!(w.spawned_items[0].3, 4);
    assert!(w.spawned_items[0].4);
    // 4. Temperature offset active now, gone after 4000 ticks.
    let shifted = camp.temp_at(&w, [0, 64, 0]).unwrap();
    assert!((shifted - (base_temp - 12.0)).abs() < 1e-3, "got {shifted} vs {}", base_temp - 12.0);
    // 5. Faction goodwill moved with Why::Event.
    assert!(camp.factions.list.iter().any(|f| f.recent.iter().any(|ch| ch.why == Why::Event)));
    let after_goodwill: Vec<f32> = camp.factions.list.iter().map(|f| f.goodwill).collect();
    assert_ne!(before_goodwill, after_goodwill);
    // 6. Marker visible in core::markers::markers(&camp).
    let ms = markers::markers(&camp);
    assert!(ms.iter().any(|m| m.pos == [12, 64, -8] && m.colour == 3447003));
    // 7. Letter emitted.
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("strange front")));

    // After duration expires, temperature offset and marker prune cleanly.
    w.time += 4001;
    let t = w.time;
    camp.events_step(&mut w, t);
    assert!((camp.temp_at(&w, [0, 64, 0]).unwrap() - base_temp).abs() < 1e-3);
    assert!(markers::markers(&camp).is_empty());
}

#[test]
fn old_save_without_new_event_fields_loads() {
    let legacy = r#"{"next_at":72000,"count":2,"last":{"wanderer":72000}}"#;
    let state: EventState = serde_json::from_str(legacy).expect("legacy EventState must deserialize");
    assert_eq!(state.next_at, 72000);
    assert_eq!(state.count, 2);
    assert_eq!(state.last_big_threat_at, None);
    assert_eq!(state.planned, None);
    assert!(state.temp_offsets.is_empty());
    assert!(state.markers.is_empty());

    let mut camp = test_camp(3);
    camp.trade.events = state;
    let reg = camp.event_registry();
    let wanderer = reg.get("wanderer").unwrap();
    assert!(camp.event_cooldown_left(wanderer, 72000 + DAY) > 0);
    assert_eq!(camp.event_cooldown_left(wanderer, 72000 + 3 * DAY), 0);
}

#[test]
fn event_rules_validate_choices_and_bounds() {
    let mut r = Rules::default();
    assert_eq!(r.set("events_enabled", "false").unwrap().to_english(), "events_enabled = false");
    assert!(!r.events_enabled);
    assert_eq!(r.set("events_difficulty", "hard").unwrap().to_english(), "events_difficulty = hard");
    assert_eq!(r.events_difficulty, "hard");
    assert!(r.set("events_difficulty", "nightmare").is_err());
    assert_eq!(r.set("events_min_gap_days", "5").unwrap().to_english(), "events_min_gap_days = 5");
    assert!(r.set("events_min_gap_days", "99").is_err());
    let decoded = Rules::decode(r#"{"events_enabled":false}"#);
    assert!(!decoded.events_enabled);
    assert_eq!(decoded.events_difficulty, "normal");
    assert_eq!(decoded.events_min_gap_days, 2);
    for (key, category) in [
        ("events_threat_big", "big threat"),
        ("events_threat_small", "small threat"),
        ("events_good", "good"),
        ("events_neutral", "neutral"),
        ("events_weather", "weather"),
    ] {
        assert_eq!(
            r.set(key, "false").unwrap().to_english(),
            format!("{key} = false. Controls scheduled {category} events.")
        );
        assert_eq!(r.get(key).as_deref(), Some("false"));
        assert!(r.set(key, "maybe").is_err());
    }
    let decoded = Rules::decode(r#"{"events_enabled":false}"#);
    assert!(decoded.events_threat_big && decoded.events_threat_small && decoded.events_good && decoded.events_neutral && decoded.events_weather);
    assert_eq!(EventSettings::of(&r).difficulty, EventDifficulty::Hard);
    assert_eq!(EventCategory::ThreatBig.key(), "threat_big");
}

#[test]
fn disabled_event_category_is_removed_before_scheduled_selection() {
    let categories = [
        (EventCategory::ThreatBig, "events_threat_big"),
        (EventCategory::ThreatSmall, "events_threat_small"),
        (EventCategory::Good, "events_good"),
        (EventCategory::Neutral, "events_neutral"),
        (EventCategory::Weather, "events_weather"),
    ];
    for (category, key) in categories {
        let mut reg = EventRegistry::empty();
        reg.load_json(
            "test:event",
            &format!(r#"{{"category":"{}","effects":[{{"type":"mood","thought":"test"}}]}}"#, category.key()),
        )
        .unwrap();
        let mut camp = test_camp(3);
        camp.rt.trade.event_registry = Some(Arc::new(reg));
        camp.rt.rules.set(key, "false").unwrap();
        let def = camp.event_registry().get("test:event").unwrap().clone();
        assert!(!camp.event_def_ok(&def, 10 * DAY), "{key}");
        let mut w = EventMockWorld { time: 10 * DAY, ..Default::default() };
        let now = w.time;
        camp.trade.events.next_at = now;
        camp.events_step(&mut w, now);
        assert_eq!(camp.trade.events.count, 0, "disabled {key} must not be selected");
        assert!(camp.trade.events.planned.is_none(), "disabled {key} must not be planned");
    }
}

#[test]
fn event_category_switches_default_on_preserve_existing_selection() {
    let mut reg = EventRegistry::empty();
    reg.load_json("test:event", r#"{"category":"neutral","effects":[{"type":"mood","thought":"test"}]}"#)
        .unwrap();
    let mut camp = test_camp(3);
    camp.rt.trade.event_registry = Some(Arc::new(reg));
    let def = camp.event_registry().get("test:event").unwrap().clone();
    assert!(camp.event_def_ok(&def, 10 * DAY));
}

#[test]
fn every_easy_event_fires_with_seeded_rng() {
    let now = 10 * DAY;

    let mut camp = test_camp(3);
    let mut w = EventMockWorld { time: now, sky: true, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "night_lights", None).unwrap(), "foundry_settlements:night_lights");
    assert!(camp.colonists.iter().all(|c| c.thoughts.list.iter().any(|t| t.key == "saw_night_lights" && t.raw == 7)));

    let mut camp = test_camp(3);
    camp.hall = Some([0, 64, 0]);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "colony_feast", None).unwrap(), "foundry_settlements:colony_feast");
    assert!(camp.colonists.iter().all(|c| c.thoughts.list.iter().any(|t| t.key == "attended_feast" && t.raw == 4)));
    let until = camp.trade.events.festivals[0].until;
    assert!((now + 2000..=now + 6000).contains(&until));
    let mut settings = crate::core::lights::Settings::of(&camp.rt.rules);
    settings.colored = true;
    let lights = crate::core::lights::festival_lights(&camp, settings, until - 1);
    assert_eq!(lights.iter().map(|l| (l.kind, l.pos)).collect::<Vec<_>>(), [(crate::core::lights::LightSourceKind::Festival, [0.5, 66.5, 0.5])]);
    assert!(crate::core::lights::festival_lights(&camp, settings, until).is_empty());
    settings.colored = false;
    assert!(crate::core::lights::festival_lights(&camp, settings, now).is_empty());
    let loaded: EventState = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    assert_eq!(loaded.festivals, camp.trade.events.festivals);

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "animals_join", None).unwrap(), "foundry_settlements:animals_join");
    assert_eq!(w.herd_spawns.len(), 1);
    let (colony, kind, n) = w.herd_spawns[0].clone();
    assert_eq!(colony, camp.colony_id);
    assert!(["minecraft:sheep", "minecraft:cow", "minecraft:pig", "minecraft:chicken", "minecraft:wolf"].contains(&kind.as_str()));
    assert!((2..=5).contains(&n));

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, wild: true, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "animal_self_tame", None).unwrap(), "foundry_settlements:animal_self_tame");
    assert_eq!(w.wild_calls, [(camp.colony_id, [0, 64, 0], AnimalChange::Tame)]);
    assert!(w.spawned_mobs.is_empty());

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "supply_crates", None).unwrap(), "foundry_settlements:supply_crates");
    assert!(w.crates.is_empty(), "still in the air");
    camp.crate_step(&mut w, now + CRATE_FALL);
    assert!((3..=6).contains(&w.crates.len()));
    assert!(markers::markers(&camp).iter().any(|m| m.id.starts_with("event-supply_crates") && m.label.to_english() == "Supply crates"));

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "meteorite", None).unwrap(), "foundry_settlements:meteorite");
    assert!(w.set_blocks.values().any(|id| id.ends_with("_ore")));
    assert!(markers::markers(&camp).iter().any(|m| m.id.starts_with("event-meteorite") && m.label.to_english() == "Meteorite"));

    let mut camp = test_camp(3);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "masterwork", None).unwrap(), "foundry_settlements:masterwork");
    let proud = camp.colonists.iter().filter(|c| c.thoughts.list.iter().any(|t| t.key == "crafted_masterwork")).count();
    assert_eq!(proud, 1);

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "heat_wave", None).unwrap(), "foundry_settlements:heat_wave");
    assert!((camp.event_temp_offset(now) - 17.0).abs() < 1e-3);

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "cold_snap", None).unwrap(), "foundry_settlements:cold_snap");
    assert!((camp.event_temp_offset(now) - (-20.0)).abs() < 1e-3);

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "eclipse", None).unwrap(), "foundry_settlements:eclipse");
    assert_eq!(camp.event_light_offset(now), -15);
    camp.events_step(&mut w, now + 31_000);
    assert_eq!(camp.event_light_offset(now + 31_000), 0);

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "power_storm", None).unwrap(), "foundry_settlements:power_storm");
    assert!(camp.event_power_outage(now));
    camp.events_step(&mut w, now + 13_000);
    assert!(!camp.event_power_outage(now + 13_000));

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, blocks: field_and_cable(), ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "short_circuit", None).unwrap(), "foundry_settlements:short_circuit");
    assert_eq!(w.set_blocks.values().filter(|id| *id == "minecraft:fire").count(), 1);

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, wild: true, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "mad_animal", None).unwrap(), "foundry_settlements:mad_animal");
    assert_eq!(w.wild_calls, [(camp.colony_id, [0, 64, 0], AnimalChange::Mad)]);
    assert!(w.spawned_mobs.is_empty());

    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, blocks: field_and_cable(), ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "crop_blight", None).unwrap(), "foundry_settlements:crop_blight");
    assert_eq!(w.set_blocks.values().filter(|id| *id == "minecraft:air").count(), 1);

    let mut camp = test_camp(3);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert_eq!(camp.fire_event_by_id(&mut w, now, "social_letter", None).unwrap(), "foundry_settlements:social_letter");
    let social = camp.colonists.iter().filter(|c| c.thoughts.list.iter().any(|t| t.key == "colony_milestone")).count();
    assert_eq!(social, 2);
}

#[test]
fn cooldowns_enforced_for_blight_short_circuit_and_meteorite() {
    let mut camp = test_camp(3);
    let mut w = EventMockWorld { time: 5 * DAY, blocks: field_and_cable(), ..Default::default() };
    let t0 = w.time;
    let reg = camp.event_registry();

    camp.fire_event_by_id(&mut w, t0, "crop_blight", None).unwrap();
    let blight = reg.get("crop_blight").unwrap();
    assert!(!camp.event_def_ok(blight, t0 + 29 * DAY));
    assert!(camp.event_def_ok(blight, t0 + 30 * DAY));

    camp.fire_event_by_id(&mut w, t0, "short_circuit", None).unwrap();
    let sc = reg.get("short_circuit").unwrap();
    assert!(!camp.event_def_ok(sc, t0 + 7 * DAY));
    assert!(camp.event_def_ok(sc, t0 + 8 * DAY));

    camp.fire_event_by_id(&mut w, t0, "meteorite", None).unwrap();
    let meteor = reg.get("meteorite").unwrap();
    assert!(!camp.event_def_ok(meteor, t0 + 59 * DAY));
    assert!(camp.event_def_ok(meteor, t0 + 60 * DAY), "about once a year");
}

#[test]
fn shipped_events_have_en_and_de_lang_keys() {
    use crate::core::event_registry::EffectStep;
    let en: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/lang/en_us.json")).unwrap();
    let de: serde_json::Value = serde_json::from_str(include_str!("../../../assets/foundry_settlements/lang/de_de.json")).unwrap();
    let reg = EventRegistry::shipped();
    for def in reg.all() {
        if let Some(letter) = &def.letter {
            assert!(en.get(&letter.key).is_some(), "en_us.json missing {}", letter.key);
            assert!(de.get(&letter.key).is_some(), "de_de.json missing {}", letter.key);
        }
        for step in &def.effects {
            match step {
                EffectStep::Marker { label_key, .. } => {
                    assert!(en.get(label_key).is_some(), "en_us.json missing {label_key}");
                    assert!(de.get(label_key).is_some(), "de_de.json missing {label_key}");
                }
                EffectStep::Mood { thought, .. } => {
                    let key = format!("thought.foundry_settlements.{thought}");
                    assert!(en.get(&key).is_some(), "en_us.json missing {key}");
                    assert!(de.get(&key).is_some(), "de_de.json missing {key}");
                }
                _ => {}
            }
        }
    }
}

#[test]
fn weather_and_health_definitions_validate() {
    for effect in [r#"{"type":"weather","kind":"rain","duration_ticks":[1,200]}"#, r#"{"type":"health","kind":"food_poisoning","targets":"all"}"#, r#"{"type":"health","kind":"cut","amount":2.0,"targets":{"random":1}}"#] {
        assert!(parse_event("test:effect", &format!(r#"{{"category":"neutral","effects":[{effect}]}}"#)).is_ok(), "{effect}");
    }
    for effect in [r#"{"type":"weather","kind":"snow","duration_ticks":1}"#, r#"{"type":"weather","kind":"rain","duration_ticks":0}"#, r#"{"type":"weather","kind":"clear","duration_ticks":[5,1]}"#, r#"{"type":"health","kind":"unknown","targets":"all"}"#, r#"{"type":"health","kind":"cut","amount":0}"#, r#"{"type":"health","kind":"cut","amount":2,"targets":{"random":0}}"#] {
        assert!(parse_event("test:effect", &format!(r#"{{"category":"neutral","effects":[{effect}]}}"#)).is_err(), "{effect}");
    }
}

#[test]
fn health_effects_target_colonists_and_change_conditions() {
    let mut camp = test_camp(3);
    let mut world = EventMockWorld::default();
    let poison = parse_event("test:poison", r#"{"category":"neutral","effects":[{"type":"health","kind":"food_poisoning","targets":{"random":1}}]}"#).unwrap();
    assert!(camp.fire_event_def(&mut world, 42, &poison, None, true));
    assert_eq!(camp.colonists.iter().filter(|c| c.poison.is_some()).count(), 1);
    let injury = parse_event("test:injury", r#"{"category":"neutral","effects":[{"type":"health","kind":"cut","amount":2,"targets":"all"}]}"#).unwrap();
    assert!(camp.fire_event_def(&mut world, 42, &injury, None, true));
    assert!(camp.colonists.iter().all(|c| !c.body.is_unhurt()));
    camp.colonists.clear();
    assert!(!camp.fire_event_def(&mut world, 42, &injury, None, true));
    let mut dead = test_camp(1);
    dead.colonists[0].body.slay();
    assert!(!dead.fire_event_def(&mut world, 42, &poison, None, true));
    assert!(dead.colonists[0].poison.is_none());
}

#[test]
fn weather_effect_routes_flags_and_rejection() {
    for (kind, expected) in [("clear", (20, 0, false, false)), ("rain", (0, 20, true, false)), ("thunder", (0, 20, true, true))] {
        let def = parse_event("test:weather", &format!(r#"{{"category":"weather","effects":[{{"type":"weather","kind":"{kind}","duration_ticks":20}}]}}"#)).unwrap();
        let mut camp = test_camp(1);
        let mut world = EventMockWorld { weather_accept: true, ..Default::default() };
        assert!(camp.fire_event_def(&mut world, 42, &def, None, true));
        assert_eq!(world.weather_calls, vec![expected]);
        world.weather_accept = false;
        assert!(!camp.fire_event_def(&mut world, 43, &def, None, true));
    }
}

#[test]
fn structure_and_function_definitions_validate() {
    for effect in [r#"{"type":"structure","template":"pack:camp"}"#, r#"{"type":"structure","template":"pack:a/b","min_distance":4,"max_distance":64}"#, r#"{"type":"run_function","function":"pack:on_event"}"#] {
        assert!(parse_event("test:effect", &format!(r#"{{"category":"neutral","effects":[{effect}]}}"#)).is_ok(), "{effect}");
    }
    for effect in [r#"{"type":"structure","template":"camp"}"#, r#"{"type":"structure","template":"pack:camp","min_distance":9,"max_distance":8}"#, r#"{"type":"structure","template":"pack:camp","max_distance":65}"#, r#"{"type":"structure","template":"pack:camp","max_distance":0}"#, r##"{"type":"structure","template":"#pack:tag"}"##, r#"{"type":"structure"}"#, r#"{"type":"run_function","function":"pack:f run kill @a"}"#, r#"{"type":"run_function","function":"pack:f\nstop"}"#, r##"{"type":"run_function","function":"#pack:tag"}"##, r#"{"type":"run_function","function":""}"#, r#"{"type":"run_function","function":"pack:f","command":"stop"}"#] {
        assert!(parse_event("test:effect", &format!(r#"{{"category":"neutral","effects":[{effect}]}}"#)).is_err(), "{effect}");
    }
}

#[test]
fn structure_effect_places_in_claim_and_records_the_template() {
    let def = parse_event("test:s", r#"{"category":"good","effects":[{"type":"structure","template":"pack:camp"}]}"#).unwrap();
    let mut camp = test_camp(1);
    let mut world = EventMockWorld { structure_size: Some([5, 4, 5]), ..Default::default() };
    assert!(camp.fire_event_def(&mut world, 42, &def, None, true));
    let (id, at) = &world.placed[0];
    assert_eq!(id, "pack:camp");
    let d = f64::from(at[0] * at[0] + at[2] * at[2]).sqrt();
    assert!((6.0..=40.0).contains(&d), "{at:?}");
}

#[test]
fn structure_effect_refuses_occupied_missing_or_far_ground() {
    let def = parse_event("test:s", r#"{"category":"good","effects":[{"type":"structure","template":"pack:camp"}]}"#).unwrap();
    let mut camp = test_camp(1);
    let mut blocked = EventMockWorld { structure_size: Some([5, 4, 5]), structure_blocked: true, ..Default::default() };
    assert!(!camp.fire_event_def(&mut blocked, 42, &def, None, true));
    assert!(blocked.placed.is_empty());
    let mut missing = EventMockWorld::default();
    assert!(!camp.fire_event_def(&mut missing, 42, &def, None, true));
    assert!(missing.placed.is_empty());
    assert!(camp.trade.events.last.is_empty());
    let mut huge = EventMockWorld { structure_size: Some([60, 60, 60]), ..Default::default() };
    assert!(!camp.fire_event_def(&mut huge, 42, &def, None, true));
    let mut far = EventMockWorld { structure_size: Some([3, 3, 3]), ..Default::default() };
    assert!(!camp.fire_event_def(&mut far, 42, &def, Some([5000, 64, 5000]), true));
    assert!(far.placed.is_empty());
}

#[test]
fn structure_effect_stays_off_protected_areas() {
    let def = parse_event("test:s", r#"{"category":"good","effects":[{"type":"structure","template":"pack:camp","min_distance":8,"max_distance":12}]}"#).unwrap();
    let mut camp = test_camp(1);
    camp.zones.push(crate::core::camp::Zone::new(1, crate::core::camp::ZoneKind::Farm, [-40, 60, -40], [40, 80, 40]));
    let mut world = EventMockWorld { structure_size: Some([3, 3, 3]), ..Default::default() };
    assert!(!camp.fire_event_def(&mut world, 42, &def, None, true));
    assert!(world.placed.is_empty());
}

#[test]
fn run_function_effect_queues_exactly_the_function() {
    let def = parse_event("test:f", r#"{"category":"neutral","effects":[{"type":"run_function","function":"pack:events/boom"}]}"#).unwrap();
    let mut camp = test_camp(1);
    let mut world = EventMockWorld::default();
    assert!(camp.fire_event_def(&mut world, 42, &def, None, true));
    assert_eq!(world.functions, vec!["pack:events/boom"]);
}

fn bandit_camp_opened() -> (Camp, EventMockWorld) {
    let mut camp = test_camp(3);
    camp.factions.set(civil(), 0.0);
    let mut world = EventMockWorld { structure_size: Some([5, 4, 5]), ..Default::default() };
    camp.fire_event_by_id(&mut world, 100, "bandit_camp", None).unwrap();
    (camp, world)
}

fn total_goodwill(camp: &Camp) -> f32 {
    camp.factions.list.iter().map(|f| f.goodwill).sum()
}

#[test]
fn bandit_camp_places_marks_and_saves_its_spawners() {
    let (mut camp, mut world) = bandit_camp_opened();
    let quest = camp.trade.events.bandit.clone().unwrap();
    assert_eq!((quest.until, quest.spawners.len()), (100 + bandit_camp::TIME_LIMIT, 2));
    assert!(camp.trade.events.markers.iter().any(|m| m.id == bandit_camp::MARKER_ID));
    assert!(camp.fire_event_by_id(&mut world, 101, "bandit_camp", None).is_err());
    let loaded: EventState = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    assert_eq!(loaded.bandit, camp.trade.events.bandit);
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{}}"#).unwrap();
    assert!(old.bandit.is_none());
}

#[test]
fn bandit_camp_rewards_only_once_every_spawner_is_broken() {
    let (mut camp, mut world) = bandit_camp_opened();
    let goodwill = total_goodwill(&camp);
    world.unloaded = true;
    camp.events_step(&mut world, 200);
    assert_eq!(camp.trade.events.bandit.as_ref().unwrap().spawners.len(), 2);
    world.unloaded = false;
    world.spawners.pop_first();
    camp.events_step(&mut world, 300);
    assert_eq!(camp.trade.events.bandit.as_ref().unwrap().spawners.len(), 1);
    assert!(world.spawned_items.is_empty());
    world.spawners.clear();
    camp.events_step(&mut world, 400);
    assert!(camp.trade.events.bandit.is_none());
    assert!(camp.trade.events.markers.iter().all(|m| m.id != bandit_camp::MARKER_ID));
    assert_eq!(world.spawned_items.len(), 1);
    assert!(total_goodwill(&camp) > goodwill);
}

#[test]
fn bandit_camp_expires_without_reward() {
    let (mut camp, mut world) = bandit_camp_opened();
    let goodwill = total_goodwill(&camp);
    camp.events_step(&mut world, 100 + bandit_camp::TIME_LIMIT);
    assert!(camp.trade.events.bandit.is_none());
    assert!(world.spawned_items.is_empty());
    assert_eq!(total_goodwill(&camp), goodwill);
}

#[test]
fn a_queued_event_structure_is_set_up_once_it_stands() {
    let mut camp = test_camp(3);
    let mut world = EventMockWorld { structure_size: Some([5, 4, 5]), queue_structures: true, ..Default::default() };
    camp.fire_event_by_id(&mut world, 100, "bandit_camp", None).unwrap();
    camp.events_step(&mut world, 200);
    assert!(camp.trade.events.bandit.is_none());
    assert!(camp.fire_event_by_id(&mut world, 201, "bandit_camp", None).is_err());
    let at = world.placed[0].1;
    world.spawners.extend([[at[0] + 1, at[1], at[2] + 1], [at[0] + 3, at[1], at[2] + 3]]);
    world.structure_result = Some((at, true));
    camp.events_step(&mut world, 300);
    assert_eq!(camp.trade.events.bandit.as_ref().unwrap().spawners.len(), 2);
    assert!(camp.trade.events.markers.iter().any(|m| m.id == bandit_camp::MARKER_ID));
}

/// A camp reloaded from its save: what the session knew about the queue is gone.
fn reloaded(camp: &Camp) -> Camp {
    serde_json::from_str(&serde_json::to_string(camp).unwrap()).unwrap()
}

fn queued_bandit_camp() -> (Camp, EventMockWorld, [i32; 3]) {
    let mut camp = test_camp(3);
    let mut world = EventMockWorld { structure_size: Some([5, 4, 5]), queue_structures: true, ..Default::default() };
    camp.fire_event_by_id(&mut world, 100, "bandit_camp", None).unwrap();
    let at = world.placed[0].1;
    world.spawners.extend([[at[0] + 1, at[1], at[2] + 1], [at[0] + 3, at[1], at[2] + 3]]);
    (camp, world, at)
}

#[test]
fn a_queued_big_threat_counts_as_struck_when_it_is_fired() {
    let mut camp = test_camp(5);
    let mut world = EventMockWorld { structure_size: Some([13, 7, 13]), queue_structures: true, ..Default::default() };
    camp.fire_event_by_id(&mut world, 100, "field_fortress", None).unwrap();
    assert!(camp.trade.events.log.is_empty(), "not told yet");
    assert_eq!(camp.story.last, Some(100));
}

#[test]
fn no_bandit_camp_is_raised_against_a_colony_with_nobody_free() {
    let mut camp = test_camp(3);
    let def = camp.event_registry().get("bandit_camp").unwrap().clone();
    assert!(camp.event_def_ok(&def, 100 * DAY));
    let ids: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    for (i, id) in ids.into_iter().enumerate() {
        assert!(camp.imprison(id, [0, 64, 4 + i as i32], 120));
    }
    assert!(!camp.event_def_ok(&def, 100 * DAY));
}

#[test]
fn a_queued_event_structure_is_told_only_once_it_stands() {
    let (mut camp, mut world, at) = queued_bandit_camp();
    assert!(camp.rt.jail.notes.is_empty() && camp.trade.events.log.is_empty());
    world.structure_result = Some((at, true));
    camp.events_step(&mut world, 200);
    assert_eq!(camp.trade.events.log.len(), 1);
}

#[test]
fn a_refused_event_structure_is_tried_elsewhere_then_dropped_without_a_word() {
    let (mut camp, mut world, _) = queued_bandit_camp();
    for now in [200, 300, 400] {
        let at = world.placed.last().unwrap().1;
        world.structure_result = Some((at, false));
        camp.events_step(&mut world, now);
    }
    assert_eq!(world.placed.len(), 3, "three spots");
    assert!(camp.trade.events.structures.is_empty() && camp.trade.events.bandit.is_none());
    assert!(camp.trade.events.log.is_empty() && camp.rt.jail.notes.is_empty());
}

#[test]
fn a_queued_event_structure_lost_with_the_queue_is_asked_for_again_after_a_reload() {
    let (camp, mut world, at) = queued_bandit_camp();
    let mut camp = reloaded(&camp);
    camp.events_step(&mut world, 200);
    assert_eq!((world.placed.len(), world.placed[1].1), (2, at));
    world.structure_result = Some((at, true));
    camp.events_step(&mut world, 300);
    assert!(camp.trade.events.bandit.is_some() && camp.trade.events.structures.is_empty());
}

#[test]
fn a_structure_standing_after_a_reload_gets_its_quest_and_is_not_built_twice() {
    let (camp, mut world, _) = queued_bandit_camp();
    let mut camp = reloaded(&camp);
    world.structure_blocked = true;
    camp.events_step(&mut world, 200);
    assert_eq!(world.placed.len(), 1);
    assert!(camp.trade.events.bandit.is_some() && camp.trade.events.structures.is_empty());
    assert_eq!(camp.trade.events.log.len(), 1);
}

#[test]
fn bandit_camp_without_room_cools_down() {
    let mut camp = test_camp(3);
    let mut world = EventMockWorld { structure_size: Some([5, 4, 5]), structure_blocked: true, ..Default::default() };
    assert!(camp.fire_event_by_id(&mut world, 100, "bandit_camp", None).is_err());
    assert!(camp.trade.events.bandit.is_none());
    let def = camp.event_registry().get("bandit_camp").unwrap().clone();
    assert!(camp.event_cooldown_left(&def, 101) > 0);
}

fn war_machine_landed() -> (Camp, EventMockWorld) {
    let mut camp = test_camp(5);
    let mut world = EventMockWorld::default();
    camp.fire_event_by_id(&mut world, 100, "war_machine", None).unwrap();
    camp.trade.events.war_machine.as_mut().unwrap().affliction = Affliction::Dread;
    world.blocks = world.set_blocks.clone();
    (camp, world)
}

fn fortress_opened() -> (Camp, EventMockWorld) {
    let mut camp = test_camp(5);
    let mut world = EventMockWorld { structure_size: Some([13, 7, 13]), ..Default::default() };
    camp.fire_event_by_id(&mut world, 100, "field_fortress", None).unwrap();
    (camp, world)
}

#[test]
fn war_machine_lands_dormant_marks_and_saves() {
    let (mut camp, mut world) = war_machine_landed();
    let wreck = camp.trade.events.war_machine.clone().unwrap();
    assert_eq!((wreck.phase, wreck.intact.len()), (Phase::Dormant, wreck.hull.parts().len()));
    assert_eq!(world.set_blocks.len(), wreck.hull.parts().len());
    assert!(camp.trade.events.markers.iter().any(|m| m.id == war_machine::MARKER_ID));
    assert!(camp.fire_event_by_id(&mut world, 101, "war_machine", None).is_err());
    camp.events_step(&mut world, 200);
    assert_eq!(camp.trade.events.war_machine.as_ref().unwrap().phase, Phase::Dormant);
    let loaded: EventState = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    assert_eq!(loaded.war_machine, camp.trade.events.war_machine);
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{}}"#).unwrap();
    assert!(old.war_machine.is_none());
}

#[test]
fn war_machine_wakes_when_damaged_and_drops_rare_parts_when_destroyed() {
    let (mut camp, mut world) = war_machine_landed();
    let wreck = camp.trade.events.war_machine.clone().unwrap();
    world.blocks.remove(&wreck.part_pos(1));
    camp.events_step(&mut world, 200);
    let woken = camp.trade.events.war_machine.as_ref().unwrap();
    assert_eq!((woken.phase, woken.intact.len()), (Phase::Awake, wreck.hull.parts().len() - 1));
    assert!(world.spawned_items.is_empty());
    world.blocks.clear();
    camp.events_step(&mut world, 300);
    assert!(camp.trade.events.war_machine.is_none());
    assert!(camp.trade.events.markers.iter().all(|m| m.id != war_machine::MARKER_ID));
    assert_eq!(world.spawned_items.len(), war_machine::RARE_PARTS.len() + 1);
}

fn dreads(camp: &Camp) -> usize {
    camp.colonists
        .iter()
        .filter(|c| c.thoughts.list.iter().any(|t| t.key == "war_machine_dread"))
        .count()
}

#[test]
fn war_machine_saps_mood_while_it_stands() {
    let (mut camp, mut world) = war_machine_landed();
    camp.events_step(&mut world, 200);
    camp.events_step(&mut world, 300);
    assert_eq!(dreads(&camp), camp.colonists.len());
    assert!(camp.colonists.iter().all(|c| c.thoughts.list.iter().filter(|t| t.key == "war_machine_dread").count() == 1));
}

#[test]
fn war_machine_aura_stops_past_its_range() {
    let (mut camp, mut world) = war_machine_landed();
    let machine = camp.trade.events.war_machine.as_mut().unwrap();
    machine.at = [war_machine::AURA_RADIUS + 50, 64, 0];
    for (i, (_, id)) in machine.hull.parts().iter().enumerate() {
        world.blocks.insert(machine.part_pos(i), (*id).to_owned());
    }
    camp.events_step(&mut world, 200);
    assert!(camp.trade.events.war_machine.is_some());
    assert_eq!(dreads(&camp), 0);
}

#[test]
fn war_machine_spawns_guards_once_on_waking() {
    let (mut camp, mut world) = war_machine_landed();
    camp.events_step(&mut world, 200);
    assert!(world.spawned_mobs.is_empty());
    let wreck = camp.trade.events.war_machine.clone().unwrap();
    world.blocks.remove(&wreck.part_pos(1));
    camp.events_step(&mut world, 300);
    let saved = serde_json::to_string(&camp.trade.events).unwrap();
    camp.trade.events = serde_json::from_str(&saved).unwrap();
    camp.events_step(&mut world, 400);
    assert_eq!(world.spawned_mobs.len(), war_machine::GUARDS as usize);
    let columns: std::collections::BTreeSet<[i32; 2]> = world.spawned_mobs.iter().map(|m| [m.1[0], m.1[2]]).collect();
    assert_eq!(columns.len(), war_machine::GUARDS as usize);
    for (mob, at, count, _) in &world.spawned_mobs {
        assert_eq!((mob.as_str(), *count), (war_machine::GUARD, 1));
        assert!(crate::core::camp::standable(&world, *at), "guard in a block at {at:?}");
    }
}

#[test]
fn war_machine_guards_wait_for_room_to_stand() {
    let (mut camp, mut world) = war_machine_landed();
    let wreck = camp.trade.events.war_machine.clone().unwrap();
    let at = wreck.at;
    let parts: Vec<Pos> = (0..wreck.hull.parts().len()).map(|i| wreck.part_pos(i)).collect();
    let mut filled = Vec::new();
    for x in at[0] - 5..=at[0] + 9 {
        for y in at[1] - 3..=at[1] + 4 {
            for z in at[2] - 5..=at[2] + 9 {
                if !parts.contains(&[x, y, z]) {
                    world.blocks.insert([x, y, z], "minecraft:stone".into());
                    filled.push([x, y, z]);
                }
            }
        }
    }
    world.blocks.remove(&wreck.part_pos(1));
    camp.events_step(&mut world, 200);
    assert!(world.spawned_mobs.is_empty());
    assert_eq!(camp.trade.events.war_machine.as_ref().unwrap().guards_left, war_machine::GUARDS);
    let spot = [at[0] - 1, at[1], at[2]];
    world.blocks.remove(&spot);
    world.blocks.remove(&[spot[0], spot[1] + 1, spot[2]]);
    camp.events_step(&mut world, 200 + war_machine::GUARD_RETRY - 1);
    assert!(world.spawned_mobs.is_empty());
    camp.events_step(&mut world, 200 + war_machine::GUARD_RETRY);
    assert_eq!(world.spawned_mobs.iter().map(|m| m.1).collect::<Vec<_>>(), [spot]);
    assert_eq!(camp.trade.events.war_machine.as_ref().unwrap().guards_left, war_machine::GUARDS - 1);
    for p in filled {
        world.blocks.remove(&p);
    }
    camp.events_step(&mut world, 200 + 2 * war_machine::GUARD_RETRY);
    assert_eq!(world.spawned_mobs.len(), war_machine::GUARDS as usize);
    assert_eq!(camp.trade.events.war_machine.as_ref().unwrap().guards_left, 0);
}

#[test]
fn war_machine_aura_skips_unloaded_colonists() {
    let (mut camp, mut world) = war_machine_landed();
    let gone = camp.colonists[0].id;
    world.away.insert(gone);
    camp.events_step(&mut world, 200);
    assert_eq!(dreads(&camp), camp.colonists.len() - 1);
    assert!(camp.colonists[0].thoughts.list.iter().all(|t| t.key != "war_machine_dread"));
    world.away.clear();
    camp.events_step(&mut world, 300);
    assert_eq!(dreads(&camp), camp.colonists.len());
}

#[test]
fn war_machine_saved_without_guard_fields_loads() {
    let old: war_machine::WarMachine = serde_json::from_str(r#"{"at":[20,64,0],"phase":"awake","intact":[0,1]}"#).unwrap();
    assert_eq!((old.guards_left, old.guards_retry_at), (0, 0));
    assert_eq!((old.affliction, old.sweep), (Affliction::Dread, 0));
    assert_eq!((old.hull, old.landed, old.tier), (war_machine::Hull::Wreck, 0, 0));
}

/// Gaps the real scheduler leaves after the first `n` events, with big threats switched off.
fn narrator_gaps(style: &str, n: usize) -> Vec<u64> {
    let mut camp = test_camp(5);
    camp.rt.rules.events_narrator = style.to_owned();
    camp.rt.rules.events_threat_big = false;
    let mut world = EventMockWorld::default();
    camp.trade.events.next_at = 1;
    let mut gaps = Vec::new();
    for _ in 0..n * 20 {
        let (now, before) = (camp.trade.events.next_at, camp.trade.events.count);
        world.time = now;
        camp.events_step(&mut world, now);
        if camp.trade.events.count > before {
            gaps.push(camp.trade.events.next_at - now);
            if gaps.len() == n {
                break;
            }
        }
    }
    assert_eq!(gaps.len(), n, "{style} scheduled too few events");
    gaps
}

#[test]
fn each_narrator_style_paces_the_scheduler_differently() {
    let steady = narrator_gaps("steady", 12);
    assert!(steady.iter().all(|&g| g == 2 * DAY), "{steady:?}");
    let rising = narrator_gaps("rising", 12);
    assert!(rising.windows(2).all(|g| g[0] >= g[1]), "{rising:?}");
    // The first pick may be refused, so the first gap can already be a little shorter than two and a half days.
    assert!(rising[0] > 2 * DAY && rising[0] <= DAY * 5 / 2, "{rising:?}");
    assert_eq!(rising[11], DAY * 5 / 4);
    let chaotic = narrator_gaps("chaotic", 12);
    assert!(chaotic.windows(2).any(|g| g[0] < g[1]) && chaotic.windows(2).any(|g| g[0] > g[1]), "{chaotic:?}");
    assert!(chaotic.iter().all(|g| (DAY / 2..=DAY * 7 / 2).contains(g)), "{chaotic:?}");
}

#[test]
fn a_due_event_fires_at_the_next_pass_and_waits_the_narrators_gap() {
    let mut camp = test_camp(5);
    camp.rt.rules.events_threat_big = false;
    let mut world = EventMockWorld::default();
    camp.trade.events.next_at = 40 * DAY;
    for k in 0..20 {
        let now = 100 + k;
        world.time = now;
        camp.event_due_now(now);
        camp.events_step(&mut world, now);
        if camp.trade.events.count > 0 {
            assert_eq!(camp.trade.events.next_at - now, 2 * DAY);
            return;
        }
    }
    panic!("no event was scheduled");
}

#[test]
fn a_recent_big_threat_slows_the_rising_scheduler() {
    let mut camp = test_camp(5);
    camp.rt.rules.events_narrator = "rising".into();
    camp.rt.rules.events_threat_big = false;
    let mut world = EventMockWorld::default();
    camp.trade.events.next_at = 40 * DAY;
    for _ in 0..20 {
        let (now, before) = (camp.trade.events.next_at, camp.trade.events.count);
        camp.trade.events.last_big_threat_at = Some(now);
        camp.events_step(&mut world, now);
        if camp.trade.events.count > before {
            assert_eq!(camp.trade.events.next_at - now, DAY * 5 / 2);
            return;
        }
    }
    panic!("no event was scheduled");
}

#[test]
fn war_machine_without_room_cools_down() {
    let mut camp = test_camp(5);
    let mut world = EventMockWorld { structure_blocked: true, ..Default::default() };
    assert!(camp.fire_event_by_id(&mut world, 100, "war_machine", None).is_err());
    assert!(camp.trade.events.war_machine.is_none());
    assert!(world.set_blocks.is_empty());
    let def = camp.event_registry().get("war_machine").unwrap().clone();
    assert!(camp.event_cooldown_left(&def, 101) > 0);
}

fn besieged_world() -> EventMockWorld {
    EventMockWorld { structure_size: Some([13, 6, 13]), ..Default::default() }
}

fn hostile_camp() -> Camp {
    let mut camp = test_camp(5);
    camp.factions.set(FactionKind::Barbarians.slot(), -100.0);
    camp
}

#[test]
fn siege_camp_needs_a_hostile_raider_faction() {
    let mut camp = test_camp(5);
    for f in &mut camp.factions.list {
        f.status = FactionStatus::Neutral;
    }
    let mut world = besieged_world();
    assert!(camp.fire_event_by_id(&mut world, 100, "siege_camp", None).is_err());
    assert!(world.placed.is_empty() && camp.trade.events.siege.is_none());
}

#[test]
fn siege_camp_pitches_crewed_and_ends_when_supplies_break() {
    let (mut camp, mut world) = (hostile_camp(), besieged_world());
    camp.fire_event_by_id(&mut world, 100, "siege_camp", None).unwrap();
    let siege = camp.trade.events.siege.clone().unwrap();
    assert_eq!(siege.supplies.len(), 2);
    assert_eq!(world.crew.len(), siege_camp::CREW.len());
    assert!(camp.trade.events.markers.iter().any(|m| m.id == siege_camp::MARKER_ID));
    assert!(camp.fire_event_by_id(&mut world, 101, "siege_camp", None).is_err());
    let loaded: EventState = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    assert_eq!(loaded.siege, camp.trade.events.siege);
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{}}"#).unwrap();
    assert!(old.siege.is_none());

    world.blocks.remove(&siege.supplies[0]);
    camp.events_step(&mut world, 200);
    assert_eq!(camp.trade.events.siege.as_ref().unwrap().supplies.len(), 1);
    world.blocks.clear();
    camp.events_step(&mut world, 300);
    assert!(camp.trade.events.siege.is_none());
    assert!(camp.trade.events.markers.iter().all(|m| m.id != siege_camp::MARKER_ID));
}

#[test]
fn siege_camp_mortars_shell_buildings_into_repair_records() {
    let (mut camp, mut world) = (hostile_camp(), besieged_world());
    camp.fire_event_by_id(&mut world, 100, "siege_camp", None).unwrap();
    let hall = [0, 64, 0];
    camp.hall = Some(hall);
    world.blocks.insert(hall, "minecraft:oak_planks".to_owned());
    camp.events_step(&mut world, 101);
    assert!(world.bursts.is_empty());
    camp.events_step(&mut world, 100 + siege_camp::SHELL_EVERY);
    assert_eq!(world.bursts, [hall]);
    assert_eq!(world.broken, [hall]);
    assert_eq!(camp.damage.ghosts()[0].cause, crate::core::damage::Cause::Explosion);
    assert_eq!(camp.trade.events.siege.as_ref().unwrap().shells, 1);

    world.blocks.clear();
    camp.events_step(&mut world, 100 + 2 * siege_camp::SHELL_EVERY);
    assert!(camp.trade.events.siege.is_none());
    assert_eq!(world.bursts.len(), 1, "a fallen camp stops firing");
}

#[test]
fn siege_camp_keeps_only_its_archers_on_their_posts() {
    let (mut camp, mut world) = (hostile_camp(), besieged_world());
    camp.fire_event_by_id(&mut world, 100, "siege_camp", None).unwrap();
    let archers: Vec<u128> = (1..).zip(siege_camp::CREW).filter(|(_, (role, _))| *role == crate::core::raids::Role::Archer).map(|(id, _)| id).collect();
    assert_eq!(archers.len(), 4);
    assert_eq!(world.posted, archers);
}

#[test]
fn siege_camp_defenders_unloaded_or_missing_are_not_dead() {
    let (mut camp, mut world) = (hostile_camp(), besieged_world());
    camp.fire_event_by_id(&mut world, 100, "siege_camp", None).unwrap();
    world.missing.extend(1..=8);
    world.watched = true;
    for now in [200, 500, 5000, 50_000] {
        camp.events_step(&mut world, now);
    }
    let siege = camp.trade.events.siege.as_ref().unwrap();
    assert_eq!((siege.morale, siege.crew.len()), (siege_camp::MORALE, siege_camp::CREW.len()));
}

#[test]
fn siege_camp_morale_breaks_when_defenders_die() {
    let (mut camp, mut world) = (hostile_camp(), besieged_world());
    camp.fire_event_by_id(&mut world, 100, "siege_camp", None).unwrap();
    let kind = world.crew[0].0;
    world.missing.extend(1..=8);
    // Deaths are reported by the death hook; the chief is the fifth posted.
    for uuid in [5, 1, 2] {
        assert!(crate::core::raid_fate::died(&mut camp, uuid, kind, None, 150));
    }
    assert!(!crate::core::raid_fate::died(&mut camp, 5, kind, None, 151), "a death counts once");
    assert_eq!(camp.trade.events.siege.as_ref().unwrap().morale, siege_camp::MORALE - 70);
    // A dying defender still loaded counts too.
    world.missing.clear();
    world.dead.extend([3, 4]);
    camp.events_step(&mut world, 200);
    assert!(camp.trade.events.siege.is_none(), "chief and four defenders break morale");
    assert_eq!(world.removed, [6, 7, 8]);
    assert!(camp.trade.events.markers.iter().all(|m| m.id != siege_camp::MARKER_ID));
}

#[test]
fn siege_camp_saved_before_mortars_still_loads() {
    let old = r#"{"faction":1,"origin":[0,64,0],"size":[13,6,13],"supplies":[[5,64,5]]}"#;
    let siege: siege_camp::SiegeCamp = serde_json::from_str(old).unwrap();
    assert_eq!((siege.morale, siege.next_shell, siege.crew.len()), (siege_camp::MORALE, 0, 0));
}

#[test]
fn siege_camp_without_room_cools_down() {
    let mut camp = hostile_camp();
    let mut world = EventMockWorld { structure_blocked: true, ..besieged_world() };
    assert!(camp.fire_event_by_id(&mut world, 100, "siege_camp", None).is_err());
    assert!(camp.trade.events.siege.is_none());
    let def = camp.event_registry().get("siege_camp").unwrap().clone();
    assert!(camp.event_cooldown_left(&def, 101) > 0);
}

#[test]
fn field_fortress_drops_its_faction_template_and_saves() {
    let (mut camp, mut world) = fortress_opened();
    let state = camp.trade.events.fortress.clone().unwrap();
    assert_eq!(state.parts.len(), fortress::PARTS.len());
    assert_eq!(world.placed[0].0, fortress::template(state.faction));
    assert!(camp.trade.events.markers.iter().any(|m| m.id == fortress::MARKER_ID));
    assert!(camp.fire_event_by_id(&mut world, 101, "field_fortress", None).is_err());
    let loaded: EventState = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    assert_eq!(loaded.fortress, camp.trade.events.fortress);
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{}}"#).unwrap();
    assert!(old.fortress.is_none());
}

#[test]
fn field_fortress_fights_back_until_its_core_is_broken() {
    let (mut camp, mut world) = fortress_opened();
    let core = *world.blocks.iter().find(|b| b.1 == fortress::CORE).unwrap().0;
    world.targets = vec![[core[0] as f64, 65.0, core[2] as f64 + 5.0]];
    camp.events_step(&mut world, 200);
    assert_eq!(world.turret_shots, 1);
    assert_eq!(world.crew.len() + world.spawned_mobs.len(), 1);
    world.blocks.remove(&core);
    camp.events_step(&mut world, 2000);
    assert_eq!(world.turret_shots, 1);
    assert_eq!(world.crew.len() + world.spawned_mobs.len(), 1);
    camp.events_step(&mut world, 2100);
    let told = camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.field_fortress_unpowered").count();
    assert_eq!(told, 1, "the lost power letter is sent once");
}

#[test]
fn field_fortress_turrets_need_a_clear_line() {
    let (mut camp, mut world) = fortress_opened();
    let turret = *world.blocks.iter().find(|b| b.1 == fortress::TURRET).unwrap().0;
    let [x, y, z] = turret;
    camp.colonists.clear();
    world.targets = vec![[f64::from(x) + 0.5, f64::from(y) + 1.0, f64::from(z) + 8.5]];
    let wall: Vec<Pos> = (-2..=2).flat_map(|dx| (0..4).map(move |dy| [x + dx, y + dy, z + 4])).collect();
    for &p in &wall {
        world.blocks.insert(p, "minecraft:stone".to_owned());
    }
    camp.events_step(&mut world, 200);
    assert_eq!(world.turret_shots, 0, "no shot through a wall");
    for p in &wall {
        world.blocks.remove(p);
    }
    camp.smoke.push(crate::core::utility_gear::Smoke { at: [f64::from(x), f64::from(y), f64::from(z) + 5.0], until: u64::MAX });
    camp.events_step(&mut world, 200 + fortress::SHOT_TICKS);
    assert_eq!(world.turret_shots, 0, "no lock through smoke");
    camp.smoke.clear();
    camp.events_step(&mut world, 200 + 2 * fortress::SHOT_TICKS);
    assert_eq!(world.turret_shots, 1);
}

#[test]
fn field_fortress_ends_only_once_every_part_is_broken() {
    let (mut camp, mut world) = fortress_opened();
    world.blocks.pop_first();
    camp.events_step(&mut world, 200);
    assert_eq!(camp.trade.events.fortress.as_ref().unwrap().parts.len(), 2);
    world.blocks.clear();
    camp.events_step(&mut world, 300);
    assert!(camp.trade.events.fortress.is_none());
    assert!(camp.trade.events.markers.iter().all(|m| m.id != fortress::MARKER_ID));
}

#[test]
fn field_fortress_without_room_cools_down() {
    let mut camp = test_camp(5);
    let mut world = EventMockWorld { structure_size: Some([13, 7, 13]), structure_blocked: true, ..Default::default() };
    assert!(camp.fire_event_by_id(&mut world, 100, "field_fortress", None).is_err());
    assert!(camp.trade.events.fortress.is_none());
    let def = camp.event_registry().get("field_fortress").unwrap().clone();
    assert!(camp.event_cooldown_left(&def, 101) > 0);
}

#[test]
fn every_enemy_faction_has_a_fortress_template_on_disk() {
    for style in fortress::STYLES {
        let id = fortress::template(style);
        let path = id.strip_prefix("foundry_settlements:").unwrap();
        let file = format!("{}/data/foundry_settlements/structure/{path}.nbt", env!("CARGO_MANIFEST_DIR"));
        assert!(std::path::Path::new(&file).is_file(), "{file}");
    }
}

const WINTER_AT: u64 = 1_000;

fn wintered_camp() -> Camp {
    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: WINTER_AT, ..Default::default() };
    camp.fire_event_by_id(&mut w, WINTER_AT, "long_winter", None).unwrap();
    camp
}

#[test]
fn the_reported_outdoor_temperature_includes_event_offsets() {
    let camp = wintered_camp();
    let climate = Climate { biome_t: 0.8, frozen: false, raining: false, day_time: 6000, dim: Dim::Overworld, y: 64, season_c: 0.0 };
    let w = EventMockWorld { time: WINTER_AT, climate: Some(climate), ..Default::default() };
    let plain = crate::core::temperature::outdoor_c(&climate);
    assert!((camp.outdoor_at(&w, [0, 64, 0]).unwrap() - (plain - 7.0)).abs() < 1e-3);
}

const TAX_AT: u64 = 1_000;
const GOLD: &str = "minecraft:gold_ingot";

fn civil() -> u8 {
    FactionKind::CivilSettlement.slot()
}

fn civil_goodwill(camp: &Camp) -> f32 {
    camp.factions.get(civil()).unwrap().goodwill
}

fn taxed_camp() -> Camp {
    let mut camp = test_camp(3);
    camp.factions.set(civil(), 0.0);
    let mut w = EventMockWorld { time: TAX_AT, ..Default::default() };
    camp.fire_event_by_id(&mut w, TAX_AT, "tax_collector", None).unwrap();
    camp
}

#[test]
fn long_winter_offsets_apply_then_expire_together() {
    let mut camp = wintered_camp();
    let until = camp.trade.events.wildlife[0].until;
    assert!((48_000..=96_000).contains(&(until - WINTER_AT)));
    assert_eq!(camp.trade.events.temp_offsets[0].until, until);
    assert_eq!(camp.trade.events.light_offsets[0].until, until);
    assert!((camp.event_temp_offset(until - 1) + 7.0).abs() < 1e-3);
    assert_eq!(camp.event_light_offset(until - 1), -4);
    assert_eq!(camp.event_wildlife_percent(until - 1), Some(50));
    assert_eq!(camp.event_temp_offset(until), 0.0);
    assert_eq!(camp.event_light_offset(until), 0);
    assert_eq!(camp.event_wildlife_percent(until), None);
    assert_eq!(Sky::of(&camp, until, None).wildlife_percent, None);
    let mut w = EventMockWorld { time: until, ..Default::default() };
    camp.events_step(&mut w, until);
    assert!(camp.trade.events.wildlife.is_empty());
}

#[test]
fn long_winter_survives_a_save_and_old_saves_load() {
    let camp = wintered_camp();
    let saved = serde_json::to_string(&camp.trade.events).unwrap();
    let loaded: EventState = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.wildlife, camp.trade.events.wildlife);
    assert_eq!(loaded.temp_offsets, camp.trade.events.temp_offsets);
    assert_eq!(loaded.light_offsets, camp.trade.events.light_offsets);
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{}}"#).unwrap();
    assert!(old.wildlife.is_empty());
}

#[test]
fn long_winter_rejects_a_percent_outside_the_range() {
    for percent in ["101", "-1", "300"] {
        let bad = format!(r#"{{"category":"weather","effects":[{{"type":"wildlife","percent":{percent}}}]}}"#);
        assert!(parse_event("test:wildlife", &bad).is_err(), "{percent}");
    }
    for percent in [0, 100] {
        let good = format!(r#"{{"category":"weather","effects":[{{"type":"wildlife","percent":{percent}}}]}}"#);
        assert!(parse_event("test:wildlife", &good).is_ok(), "{percent}");
    }
}

#[test]
fn long_winter_thins_about_half_of_positions_and_is_repeatable() {
    let kept = |kind: &str, published: u64| -> Vec<bool> {
        (0..10_000)
            .map(|n| wildlife_spawn_kept(50, wildlife_roll([n % 100 - 50, 64, n / 100 - 50], kind, published)))
            .collect()
    };
    let first = kept("minecraft:cow", 200);
    assert_eq!(first, kept("minecraft:cow", 200));
    assert_ne!(first, kept("minecraft:cow", 400));
    assert_ne!(first, kept("minecraft:pig", 200));
    let count = first.iter().filter(|&&k| k).count();
    assert!((4_800..=5_200).contains(&count), "{count}");
    assert!((0..100).all(|x| wildlife_spawn_kept(100, wildlife_roll([x, 64, 0], "minecraft:cow", 200))));
    assert!((0..100).all(|x| !wildlife_spawn_kept(0, wildlife_roll([x, 64, 0], "minecraft:cow", 200))));
}

#[test]
fn long_winter_thins_each_settlements_own_land_and_nothing_far_away() {
    let near = wintered_camp();
    let mut second = wintered_camp();
    second.center = [100, 64, 0];
    second.trade.events.wildlife[0].percent = 30;
    let mut calm = test_camp(2);
    calm.center = [1_000, 64, 0];
    let camps = [near, second, calm];
    let scope = EventScope::of(&camps, WINTER_AT, |_| None);
    let percent = |pos| scope.sky_at(pos).and_then(|s| s.wildlife_percent);
    assert_eq!(percent([40, 64, 0]), Some(50));
    assert_eq!(percent([200, 64, 0]), Some(30));
    assert_eq!(percent([-128, 0, 128]), Some(50));
    assert_eq!(percent([-129, 64, 0]), None);
    assert_eq!(percent([1_000, 64, 0]), None);
}

#[test]
fn long_winter_leaves_mobs_and_hostiles_alone() {
    let hostile: AnimalDef = serde_json::from_str(r#"{"hostile":true}"#).unwrap();
    let tame: AnimalDef = serde_json::from_str(r#"{"hostile":false}"#).unwrap();
    assert!(is_wild_animal_spawn(true, None));
    assert!(is_wild_animal_spawn(true, Some(&tame)));
    assert!(!is_wild_animal_spawn(true, Some(&hostile)));
    assert!(!is_wild_animal_spawn(false, Some(&tame)));
}

#[test]
fn tax_collector_comes_from_a_civil_settlement_and_sells_nothing() {
    let camp = taxed_camp();
    let car = camp.trade.caravan.as_ref().unwrap();
    assert_eq!(car.kind, TraderKind::TaxCollector);
    assert_eq!(car.faction, civil());
    assert!(car.offers.is_empty() && car.captives.is_empty());
    assert!((1_200..2_000).contains(&car.purse), "{}", car.purse);
    assert!(camp.trade.guests.iter().all(|g| g.role == Role::Escort));
    let saved = serde_json::to_string(&camp.trade).unwrap();
    let loaded: TradeState = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.caravan, camp.trade.caravan);
}

#[test]
fn tax_collector_needs_a_peaceful_settlement_three_colonists_and_no_caravan() {
    let registry = EventRegistry::shipped();
    let def = registry.get("tax_collector").unwrap();
    assert_eq!(def.dimensions, ["minecraft:overworld"]);
    let mut camp = test_camp(3);
    camp.factions.set(civil(), 0.0);
    assert!(camp.event_def_ok(def, TAX_AT));

    let mut few = test_camp(2);
    few.factions.set(civil(), 0.0);
    assert!(!few.event_def_ok(def, TAX_AT));

    let mut w = EventMockWorld { time: TAX_AT, ..Default::default() };
    camp.factions.set(civil(), -100.0);
    assert!(!camp.event_def_ok(def, TAX_AT));
    assert!(camp.fire_event_by_id(&mut w, TAX_AT, "tax_collector", None).is_err());
    assert!(camp.trade.caravan.is_none());

    camp.factions.set(civil(), 80.0);
    assert!(camp.begin_caravan(&mut w, TAX_AT, TraderKind::Bulk, civil()));
    let ordinary = camp.trade.caravan.clone();
    assert!(!camp.event_def_ok(def, TAX_AT));
    assert!(camp.fire_event_by_id(&mut w, TAX_AT, "tax_collector", None).is_err());
    assert_eq!(camp.trade.caravan, ordinary);
}

#[test]
fn tax_collector_cooldown_is_twenty_five_days() {
    let mut camp = taxed_camp();
    camp.trade.caravan = None;
    let registry = EventRegistry::shipped();
    let def = registry.get("tax_collector").unwrap();
    // Weight 5 with a 25-day cooldown: at most 3 visits a 60-day year, about 2 in practice.
    assert_eq!(def.weight, 5.0);
    assert_eq!(def.cooldown_days, 25);
    assert_eq!(def.min_colonists, 3);
    assert!(!camp.event_def_ok(def, TAX_AT + 25 * DAY - 1));
    assert!(camp.event_def_ok(def, TAX_AT + 25 * DAY));
}

#[test]
fn tax_collector_gold_sale_raises_goodwill_once() {
    let mut camp = taxed_camp();
    camp.rt.trade.stock.insert(GOLD.to_owned(), 40);
    let purse = camp.trade.caravan.as_ref().unwrap().purse;
    let price = sell_price(GOLD, 40, camp.social_level()).unwrap();
    let factor = if camp.factions.get(civil()).unwrap().has(Precept::Mercantile) { 1.25 } else { 1.0 };
    let before = civil_goodwill(&camp);
    let sell = Act::Sell(GOLD.to_owned());
    assert!(camp.trade_act(&sell, true, TAX_AT));
    assert!((civil_goodwill(&camp) - before - factor).abs() < 1e-3);
    assert_eq!(camp.rt.trade.stock.get(SILVER), Some(&price));
    assert_eq!(camp.trade.caravan.as_ref().unwrap().purse, purse - price);
    assert!(!camp.trade_act(&sell, true, TAX_AT));
    assert_eq!(camp.rt.trade.stock.get(SILVER), Some(&price));
}

#[test]
fn tax_collector_cart_sells_gold_once_and_its_purse_runs_out() {
    let mut camp = taxed_camp();
    camp.rt.trade.stock.insert(GOLD.to_owned(), 1_000);
    let purse = camp.trade.caravan.as_ref().unwrap().purse;
    let all = Act::AdjustItem { item: GOLD.to_owned(), delta: -5_000 };
    camp.trade_act(&all, false, TAX_AT);
    camp.trade_act(&all, false, TAX_AT);
    assert_eq!(camp.rt.trade.cart.item_qty(GOLD), -1_000);
    assert!(camp.trade_act(&Act::Accept, false, TAX_AT));
    assert!(!camp.trade_act(&Act::Accept, false, TAX_AT));
    assert_eq!(camp.rt.trade.stock.get(GOLD), Some(&0));
    assert_eq!(camp.rt.trade.stock.get(SILVER), Some(&purse));
    assert_eq!(camp.trade.caravan.as_ref().unwrap().purse, 0);
    camp.rt.trade.stock.insert(GOLD.to_owned(), 64);
    assert!(!camp.trade_act(&Act::Sell(GOLD.to_owned()), true, TAX_AT));
    assert_eq!(camp.rt.trade.stock.get(GOLD), Some(&64));
}

#[test]
fn tax_collector_takes_each_prisoner_once() {
    let mut camp = taxed_camp();
    let id = camp.add_prisoner(701, "Prisoner", PrisonKind::Raider, [1, 64, 1], TAX_AT);
    let price = prisoner_sell_price(PrisonKind::Raider, camp.social_level());
    let toggle = Act::TogglePrisoner(id);
    camp.trade_act(&toggle, false, TAX_AT);
    camp.trade_act(&toggle, false, TAX_AT);
    assert!(!camp.trade_act(&Act::Accept, false, TAX_AT), "a second click takes the prisoner back out");
    camp.trade_act(&toggle, false, TAX_AT);
    assert!(camp.trade_act(&Act::Accept, false, TAX_AT));
    camp.trade_act(&toggle, false, TAX_AT);
    assert!(!camp.trade_act(&Act::Accept, false, TAX_AT));
    assert_eq!(camp.rt.trade.stock.get(SILVER), Some(&price));
    assert!(camp.colonists.iter().all(|c| c.id != id));
}

#[test]
fn tax_collector_leaves_ordinary_caravans_alone() {
    use TraderKind::{Bulk, Combat, Exotic, Slaver, TaxCollector};
    assert_eq!(TraderKind::ALL, [Bulk, Combat, Exotic, Slaver]);
    for kind in FactionKind::ALL {
        assert!(!kind.trader_kinds().contains(&TaxCollector));
    }
    assert_eq!(FactionKind::CivilSettlement.trader_kinds(), [Bulk, Exotic, Slaver]);
    assert_eq!(TraderKind::ALL.map(|k| k.pool().len()), [23, 16, 15, 6]);
    assert_eq!(TraderKind::ALL.map(TraderKind::accepts_prisoners), [false, false, false, true]);
    assert_eq!(TraderKind::ALL.map(|k| k.purse(0)), [800, 600, 1_600, 1_000]);
    for item in [GOLD, "minecraft:gold_nugget", "minecraft:gold_block", "minecraft:raw_gold"] {
        assert!(TaxCollector.accepts_item(item), "{item}");
    }
    for item in ["minecraft:iron_ingot", "minecraft:diamond", "foundry_settlements:sculpture_small", EMERALD] {
        assert!(!TaxCollector.accepts_item(item), "{item}");
    }
    assert!(!TaxCollector.accepts_animals());
}

fn logged(json: &str) -> crate::core::event_registry::EventDef {
    parse_event("test:logged", json).unwrap()
}

#[test]
fn event_log_keeps_the_newest_thirty_with_letter_and_outcome() {
    use crate::core::event_log::{MAX_ENTRIES, Outcome};
    let whole = logged(
        r#"{"category":"good","letter":{"key":"message.test.x","fallback":"A thing happened.","kind":"good"},
            "effects":[{"type":"mood","thought":"test_mood","raw":2}]}"#,
    );
    let half = logged(
        r#"{"category":"neutral","effects":[{"type":"mood","thought":"test_mood","raw":2},
            {"type":"weather","kind":"clear","duration_ticks":100}]}"#,
    );
    let failed = logged(r#"{"category":"neutral","effects":[{"type":"weather","kind":"clear","duration_ticks":100}]}"#);
    let mut camp = test_camp(1);
    let mut w = EventMockWorld::default();
    assert!(!camp.fire_event_def(&mut w, DAY, &failed, None, true));
    assert!(camp.trade.events.log.is_empty());
    for n in 0..MAX_ENTRIES as u64 + 2 {
        assert!(camp.fire_event_def(&mut w, n, &whole, None, true));
    }
    assert!(camp.fire_event_def(&mut w, 100, &half, None, true));
    let log = &camp.trade.events.log;
    assert_eq!(log.len(), MAX_ENTRIES);
    assert_eq!(log[0].at, 3);
    assert_eq!(log[0].outcome, Outcome::Done);
    assert_eq!(log[0].letter.as_ref().unwrap().fallback, "A thing happened.");
    assert_eq!((log[MAX_ENTRIES - 1].at, log[MAX_ENTRIES - 1].outcome), (100, Outcome::Partial));
}

#[test]
fn event_log_survives_a_save_and_old_saves_load_without_it() {
    let event = logged(r#"{"category":"good","effects":[{"type":"mood","thought":"test_mood","raw":2}]}"#);
    let mut camp = test_camp(1);
    let mut w = EventMockWorld::default();
    assert!(camp.fire_event_def(&mut w, DAY, &event, None, true));
    let mut saved = serde_json::to_value(&camp.trade.events).unwrap();
    assert_eq!(serde_json::from_value::<EventState>(saved.clone()).unwrap(), camp.trade.events);
    saved.as_object_mut().unwrap().remove("log");
    assert!(serde_json::from_value::<EventState>(saved).unwrap().log.is_empty());
}

#[test]
fn events_tab_lists_the_newest_first_in_english_and_german() {
    use crate::core::screens::{Live, Screen};
    use crate::core::ui::view::{Body, Txt};
    use crate::core::ui::{build, event_log, paper::Row, registry};
    let screen = Screen::Tab { window: registry::Window::Colony, target: 0, tab_id: registry::id_of(&event_log::TAB) };
    let rows = |camp: &Camp| match build::view(camp, screen, camp.owner, &Live::default(), 0).unwrap().0.body {
        Body::Zones(p) => p.rows,
        other => panic!("not a paper page: {other:?}"),
    };
    let mut camp = test_camp(1);
    camp.rt.rules.storyteller = false;
    assert!(matches!(&rows(&camp)[..], [Row::Empty { .. }]), "{:?}", rows(&camp));
    let mut w = EventMockWorld::default();
    for (at, id) in [(DAY, "calm_wind"), (2 * DAY, "eerie_hum")] {
        camp.fire_event_by_id(&mut w, at, id, None).unwrap();
    }
    let shown = rows(&camp);
    assert_eq!(shown.len(), 2, "a row for each: {shown:?}");
    let Row::Choice { title, sub: Txt::Template { args: about, .. }, .. } = &shown[0] else { panic!("{:?}", shown[0]) };
    assert_eq!(*title, Txt::key("message.foundry_settlements.event_eerie_hum"));
    // Days count from 1, as in the journal: 2 * DAY is day 3.
    assert!(matches!(&about[0], Txt::Key { args, .. } if *args == vec![Txt::lit("3")]), "{about:?}");
    for lang in [
        include_str!("../../../assets/foundry_settlements/lang/en_us.json"),
        include_str!("../../../assets/foundry_settlements/lang/de_de.json"),
    ] {
        let lang: serde_json::Value = serde_json::from_str(lang).unwrap();
        for name in ["events_tab", "events_empty", "events_day", "events_done", "events_partial", "event_name_crash", "event_name_disease_outbreak", "event_name_heart_attack", "event_name_ransom_offer", "event_name_refugee", "event_name_visitor", "event_name_wanderer"] {
            assert!(lang.get(format!("ui.foundry_settlements.{name}")).is_some(), "missing {name}");
        }
    }
}

fn wild_camp() -> (Camp, EventMockWorld) {
    let mut camp = test_camp(1);
    let mut w = EventMockWorld { time: 10 * DAY, guest_at: Some([0.5, 64.0, 0.5]), ..Default::default() };
    camp.fire_event_by_id(&mut w, 10 * DAY, "wild_person", None).unwrap();
    assert!(matches!(camp.trade.guests[0].role, Role::Wild { .. }));
    (camp, w)
}

#[test]
fn only_a_skilled_handler_tames_a_wild_person() {
    let (mut camp, mut w) = wild_camp();
    camp.colonists[0].priorities.0[Work::Ranch.index()] = 1;
    camp.colonists[0].set_skill(Work::Ranch, 6);
    camp.guests_step(&mut w, 10 * DAY + 1);
    assert!(camp.colonists[0].duty.is_none());
    camp.colonists[0].set_skill(Work::Ranch, 7);
    let uuid = camp.trade.guests[0].uuid;
    let mut now = 10 * DAY + 2;
    for _ in 0..40 {
        camp.guests_step(&mut w, now);
        assert!(matches!(camp.colonists[0].duty, Some(Duty::Tame { guest, .. }) if guest == uuid));
        let (done, next) = camp.tame_round(&mut w, 0, now, uuid, now, Some([0.5, 64.0, 0.5]));
        assert!(done && next.is_none());
        camp.colonists[0].duty = None;
        if camp.trade.guests.is_empty() {
            break;
        }
        now += TAME_RETRY;
    }
    assert!(camp.trade.guests.is_empty());
    assert_eq!(camp.colonists.len(), 2);
}

#[test]
fn a_knocked_down_wild_person_waits_for_rescue() {
    let (mut camp, _) = wild_camp();
    let uuid = camp.trade.guests[0].uuid;
    assert!(camp.knock_down_wild(uuid));
    assert!(matches!(camp.trade.guests[0].role, Role::Survivor { rescue: Rescue::Down, capture: false, .. }));
    assert!(!camp.knock_down_wild(uuid));
}

#[test]
fn a_wild_person_survives_a_save_and_old_guests_still_load() {
    let (camp, _) = wild_camp();
    let saved = serde_json::to_string(&camp.trade).unwrap();
    let loaded: TradeState = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.guests, camp.trade.guests);
    let old: Role = serde_json::from_str(r#"{"Wanderer":{"skill":"Farm","level":3}}"#).unwrap();
    assert!(matches!(old, Role::Wanderer { level: 3, .. }));
}

#[test]
fn lightning_storm_strikes_inside_its_circle_then_ends() {
    let mut camp = test_camp(2);
    let mut w = EventMockWorld::default();
    camp.rt.rules.set("events_enabled", "false").unwrap();
    camp.fire_event_by_id(&mut w, 1_000, "lightning_storm", Some([10, 64, 10])).unwrap();
    for now in (1_000..13_200).step_by(20) {
        camp.events_step(&mut w, now);
    }
    assert!((16..=100).contains(&w.strikes.len()), "{}", w.strikes.len());
    assert!(w.strikes.iter().all(|[x, z]| (x - 10).pow(2) + (z - 10).pow(2) <= 24 * 24));
    assert!(camp.trade.events.storms.is_empty());
}

#[test]
fn lightning_storm_sets_what_it_strikes_alight() {
    let mut camp = test_camp(2);
    let mut w = EventMockWorld::default();
    for x in -20..=40 {
        for z in -20..=40 {
            w.blocks.insert([x, 63, z], "minecraft:hay_block".into());
        }
    }
    camp.rt.rules.set("events_enabled", "false").unwrap();
    camp.fire_event_by_id(&mut w, 1_000, "lightning_storm", Some([10, 64, 10])).unwrap();
    camp.events_step(&mut w, 1_020);
    assert_eq!(w.strikes.len(), 1);
    let [x, z] = w.strikes[0];
    assert!(camp.fires.fires.iter().any(|f| f.at == [x, 63, z]));
}

#[test]
fn drought_holds_the_sky_clear_and_blocks_rain_events() {
    let mut camp = test_camp(2);
    let mut w = EventMockWorld { weather_accept: true, ..Default::default() };
    camp.rt.rules.set("events_enabled", "false").unwrap();
    camp.fire_event_by_id(&mut w, 1_000, "drought", None).unwrap();
    let until = camp.trade.events.droughts[0].until;
    assert!((337_000..=673_000).contains(&until));
    camp.events_step(&mut w, 1_020);
    assert_eq!(w.weather_calls.last(), Some(&((until - 1_020) as i32, 0, false, false)));
    let mut reg = EventRegistry::empty();
    reg.load_json("test:rain", r#"{"category":"weather","effects":[{"type":"weather","kind":"rain","duration_ticks":100}]}"#).unwrap();
    assert!(!camp.event_def_ok(reg.get("test:rain").unwrap(), 2_000));
    assert!(camp.event_def_ok(reg.get("test:rain").unwrap(), until));
    camp.events_step(&mut w, until);
    assert!(camp.trade.events.droughts.is_empty());
}

#[test]
fn drought_halves_only_dry_farmland() {
    use crate::core::weather_events::drought_growth_factor;
    assert_eq!(drought_growth_factor(true, Some(0)), 0.5);
    assert_eq!(drought_growth_factor(true, Some(7)), 1.0);
    assert_eq!(drought_growth_factor(true, None), 1.0);
    assert_eq!(drought_growth_factor(false, Some(0)), 1.0);
}

#[test]
fn weather_event_state_saves_and_old_saves_load() {
    let mut camp = test_camp(2);
    let mut w = EventMockWorld { weather_accept: true, ..Default::default() };
    camp.fire_event_by_id(&mut w, 1_000, "lightning_storm", Some([10, 64, 10])).unwrap();
    camp.fire_event_by_id(&mut w, 1_000, "drought", None).unwrap();
    let mut saved = serde_json::to_value(&camp.trade.events).unwrap();
    let loaded: EventState = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(loaded, camp.trade.events);
    let old = saved.as_object_mut().unwrap();
    old.remove("storms");
    old.remove("droughts");
    let old: EventState = serde_json::from_value(saved).unwrap();
    assert!(old.storms.is_empty() && old.droughts.is_empty());
}

const ASH_AT: u64 = 1_000;

fn ashen(w: &mut EventMockWorld) -> Camp {
    let mut camp = test_camp(2);
    camp.fire_event_by_id(w, ASH_AT, "ash_fall", None).unwrap();
    camp
}

fn has_thought(camp: &Camp, key: &str) -> bool {
    camp.colonists[0].thoughts.list.iter().any(|t| t.key == key)
}

#[test]
fn ash_fall_lasts_between_one_and_a_half_and_three_days() {
    let camp = ashen(&mut EventMockWorld::default());
    assert!((36_000..=72_000).contains(&(camp.trade.events.ash.until - ASH_AT)));
}

#[test]
fn ash_fall_hurts_only_those_without_a_roof() {
    let mut w = EventMockWorld { roofed: true, ..Default::default() };
    let mut camp = ashen(&mut w);
    camp.ash_pass(&mut w, ASH_AT);
    assert_eq!(camp.colonists[0].ash_sickness, 0.0);
    assert!(!has_thought(&camp, "ash_outdoors"));
    w.roofed = false;
    for n in 1..=80 {
        camp.ash_pass(&mut w, ASH_AT + n * 200);
    }
    assert!(has_thought(&camp, "ash_outdoors"));
    assert!(has_thought(&camp, "ash_sickness"));
    let sick = camp.colonists[0].ash_sickness;
    assert!((0.3..0.4).contains(&sick), "{sick}");
    assert!(camp.colonists[0].capacities().breathing < camp.colonists[0].body.capacities().breathing);
    w.roofed = true;
    camp.ash_pass(&mut w, ASH_AT + 81 * 200);
    assert!(camp.colonists[0].ash_sickness < sick);
}

#[test]
fn ash_fall_withers_only_unroofed_farm_crops() {
    let crop = [2, 64, 2];
    for roofed in [true, false] {
        let mut w = EventMockWorld { roofed, ..Default::default() };
        w.blocks.insert(crop, "minecraft:wheat".into());
        let mut camp = ashen(&mut w);
        camp.trade.events.ash.until = u64::MAX;
        camp.zones.push(crate::core::camp::Zone::new(1, crate::core::camp::ZoneKind::Farm, [2, 63, 2], [2, 63, 2]));
        for n in 0..100 {
            camp.ash_pass(&mut w, ASH_AT + n * 1_200);
        }
        assert_eq!(w.set_blocks.get(&crop).map(String::as_str), (!roofed).then_some("minecraft:air"));
        assert_eq!(w.set_blocks.len(), usize::from(!roofed));
    }
}

#[test]
fn ash_fall_withers_outdoor_crops_outside_farm_zones_inside_the_claim() {
    let inside = [30, 64, -20];
    let outside = [500, 64, 0];
    for roofed in [true, false] {
        let mut w = EventMockWorld { roofed, ..Default::default() };
        w.blocks.insert(inside, "minecraft:carrots".into());
        w.blocks.insert(outside, "minecraft:carrots".into());
        let mut camp = ashen(&mut w);
        camp.trade.events.ash.until = u64::MAX;
        // Ten sweeps of a nine-chunk claim at one row a call.
        for n in 0..1440 {
            camp.ash_sweep(&mut w, ASH_AT + n * 50);
        }
        assert_eq!(w.set_blocks.get(&inside).map(String::as_str), (!roofed).then_some("minecraft:air"));
        assert_eq!(w.set_blocks.len(), usize::from(!roofed));
    }
}

#[test]
fn an_ash_save_without_a_sweep_row_loads() {
    let old: crate::core::ash_fall::AshState = serde_json::from_str(r#"{"until":5,"last":1,"next_wither":2}"#).unwrap();
    assert_eq!(old.row, 0);
}

#[test]
fn ash_fall_survives_a_save_and_old_saves_load() {
    let camp = ashen(&mut EventMockWorld::default());
    let saved = serde_json::to_string(&camp.trade.events).unwrap();
    let loaded: EventState = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.ash, camp.trade.events.ash);
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{}}"#).unwrap();
    assert!(!old.ash.active(0));
}

#[test]
fn blight_spreads_over_time_and_stops_where_crops_are_harvested() {
    use crate::core::easy_events::BLIGHT_STEP;
    let now = 5 * DAY;
    let mut camp = test_camp(2);
    let blocks = [0, 3, 6, 40].into_iter().map(|x| ([x, 64, 0], "minecraft:wheat".to_owned())).collect();
    let mut w = EventMockWorld { time: now, blocks, ..Default::default() };
    assert!(camp.start_blight(&mut w, [0, 64, 0], 3, 1, now));
    let dead = |w: &mut EventMockWorld| {
        let gone: Vec<Pos> = w.set_blocks.iter().filter(|(_, id)| *id == "minecraft:air").map(|(p, _)| *p).collect();
        for p in &gone {
            w.blocks.remove(p);
        }
        gone.len()
    };
    assert_eq!(dead(&mut w), 1);
    camp.blight_step(&mut w, now + BLIGHT_STEP - 1);
    assert_eq!(dead(&mut w), 1);
    camp.blight_step(&mut w, now + BLIGHT_STEP);
    assert!((2..=3).contains(&dead(&mut w)));
    let waiting = camp.trade.events.blight.clone().map(|b| b.sick).unwrap_or_default();
    let loaded: EventState = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    assert_eq!(loaded.blight, camp.trade.events.blight);
    for p in &waiting {
        w.blocks.remove(p);
    }
    let before = dead(&mut w);
    for k in 2..6 {
        camp.blight_step(&mut w, now + k * BLIGHT_STEP);
    }
    assert_eq!(dead(&mut w), before);
    assert!(camp.trade.events.blight.is_none());
    assert!(w.blocks.contains_key(&[40, 64, 0]));
}

#[test]
fn crates_fall_first_and_are_filled_once_across_a_reload() {
    let now = 5 * DAY;
    let mut camp = test_camp(1);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert!(camp.drop_crates(&mut w, [0, 64, 0], "loot", 3, now));
    assert_eq!(w.falling_from.len(), 3);
    assert!(w.falling_from.iter().all(|p| p[1] == 88));
    camp.trade.events = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    camp.crate_step(&mut w, now + CRATE_FALL - 1);
    assert!(w.crates.is_empty());
    camp.crate_step(&mut w, now + CRATE_FALL);
    camp.crate_step(&mut w, now + 2 * CRATE_FALL);
    assert_eq!(w.crates.len(), 3);
    assert!(camp.trade.events.falling.is_empty());
}

#[test]
fn a_crate_is_saved_as_it_falls_and_as_it_lands() {
    let now = 5 * DAY;
    let mut camp = test_camp(1);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert!(camp.drop_crates(&mut w, [0, 64, 0], "loot", 2, now));
    assert_eq!(w.persisted, 1);
    camp.crate_step(&mut w, now + CRATE_FALL - 1);
    assert_eq!(w.persisted, 1, "nothing landed yet");
    camp.crate_step(&mut w, now + CRATE_FALL);
    assert_eq!((w.crates.len(), w.persisted), (2, 2), "one save for the batch");
    camp.crate_step(&mut w, now + CRATE_FALL + 1);
    assert_eq!(w.persisted, 2);
}

#[test]
fn a_refused_crate_is_kept_through_a_reload_and_filled_once() {
    use crate::core::easy_events::CRATE_RETRY;
    let now = 5 * DAY;
    let mut camp = test_camp(1);
    let mut w = EventMockWorld { time: now, refused_fills: 2, ..Default::default() };
    assert!(camp.drop_crates(&mut w, [0, 64, 0], "loot", 1, now));
    let due = now + CRATE_FALL;
    camp.crate_step(&mut w, due);
    camp.crate_step(&mut w, due + 1);
    assert_eq!(w.refused_fills, 1, "not every pass");
    camp.trade.events = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    camp.crate_step(&mut w, due + CRATE_RETRY);
    assert!(w.crates.is_empty());
    camp.crate_step(&mut w, due + 2 * CRATE_RETRY);
    camp.crate_step(&mut w, due + 3 * CRATE_RETRY);
    assert_eq!(w.crates.len(), 1);
    assert!(camp.trade.events.falling.is_empty());
}

#[test]
fn a_crate_waits_for_its_ground_to_load_and_a_day_of_refusals_ends_it() {
    let now = 5 * DAY;
    let mut camp = test_camp(1);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    assert!(camp.drop_crates(&mut w, [0, 64, 0], "loot", 1, now));
    w.ground_away = true;
    camp.crate_step(&mut w, now + 3 * DAY);
    camp.crate_step(&mut w, now + 6 * DAY);
    assert_eq!(camp.trade.events.falling.len(), 1);
    w.ground_away = false;
    camp.crate_step(&mut w, now + 7 * DAY);
    assert_eq!(w.crates.len(), 1);
    assert!(camp.drop_crates(&mut w, [0, 64, 0], "loot", 1, now));
    w.refused_fills = u32::MAX;
    for k in 0..200 {
        camp.crate_step(&mut w, now + 8 * DAY + k * 200);
    }
    assert!(camp.trade.events.falling.is_empty());
    let old: crate::core::easy_events::FallingCrate = serde_json::from_str(r#"{"spot":[0,64,0],"table":"loot","due":9}"#).unwrap();
    assert_eq!((old.tries, old.rest), (0, false));
}

#[test]
fn a_leftover_that_cannot_drop_is_kept_and_only_the_drop_is_tried_again() {
    use crate::core::easy_events::CRATE_RETRY;
    let now = 5 * DAY;
    let mut camp = test_camp(1);
    let mut w = EventMockWorld { time: now, refused_drops: 3, ..Default::default() };
    assert!(camp.drop_crates(&mut w, [0, 64, 0], "loot", 1, now));
    let due = now + CRATE_FALL;
    camp.crate_step(&mut w, due);
    assert_eq!((w.crates.len(), camp.trade.events.falling.len()), (1, 1));
    camp.trade.events = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    w.ground_away = true;
    camp.crate_step(&mut w, due + CRATE_RETRY);
    assert_eq!(w.refused_drops, 2, "not tried over unloaded ground");
    w.ground_away = false;
    camp.crate_step(&mut w, due + 2 * CRATE_RETRY);
    camp.crate_step(&mut w, due + 3 * CRATE_RETRY);
    assert!(w.rest_dropped.is_empty());
    camp.crate_step(&mut w, due + 4 * CRATE_RETRY);
    assert_eq!((w.crates.len(), w.rest_dropped.len()), (1, 1), "the loot is rolled once");
    assert!(camp.trade.events.falling.is_empty());
}

#[test]
fn a_refused_fill_is_saved_so_its_count_survives_a_reload() {
    let now = 5 * DAY;
    let mut camp = test_camp(1);
    let mut w = EventMockWorld { time: now, refused_fills: 1, ..Default::default() };
    assert!(camp.drop_crates(&mut w, [0, 64, 0], "loot", 1, now));
    let saved = w.persisted;
    camp.crate_step(&mut w, now + CRATE_FALL);
    assert_eq!((camp.trade.events.falling[0].tries, w.persisted), (1, saved + 1));
}

#[test]
fn a_landed_empty_barrel_is_filled_as_it_stands_and_a_players_barrel_is_left_alone() {
    let now = 5 * DAY;
    let barrel = || -> std::collections::BTreeMap<Pos, String> { [([0, 64, 0], "minecraft:barrel".to_owned())].into_iter().collect() };
    for (held, lands) in [(Counts::default(), [0, 64, 0]), ([("minecraft:dirt".to_owned(), 1)].into_iter().collect(), [0, 65, 0])] {
        let mut camp = test_camp(1);
        let mut w = EventMockWorld { time: now, ..Default::default() };
        assert!(camp.drop_crates(&mut w, [0, 64, 0], "loot", 1, now));
        w.blocks = barrel();
        w.containers = [([0, 64, 0], held)].into_iter().collect();
        camp.crate_step(&mut w, now + CRATE_FALL);
        assert_eq!(w.crates[0].0, lands);
        // Never taken out and set again: in game that left the barrel empty.
        assert!(!w.set_blocks.contains_key(&[0, 64, 0]));
    }
}

#[test]
fn a_refused_crate_on_glass_changes_no_block_until_it_is_filled() {
    use crate::core::easy_events::CRATE_RETRY;
    let now = 5 * DAY;
    let mut camp = test_camp(1);
    let mut w = EventMockWorld { time: now, refused_fills: 2, ..Default::default() };
    assert!(camp.drop_crates(&mut w, [0, 64, 0], "loot", 1, now));
    w.blocks = [([0, 64, 0], "minecraft:barrel".to_owned()), ([0, 63, 0], "minecraft:glass".to_owned())].into_iter().collect();
    w.containers = [([0, 64, 0], Counts::default())].into_iter().collect();
    camp.crate_step(&mut w, now + CRATE_FALL);
    camp.crate_step(&mut w, now + CRATE_FALL + CRATE_RETRY);
    assert!(w.set_blocks.is_empty() && w.crates.is_empty());
    camp.crate_step(&mut w, now + CRATE_FALL + 2 * CRATE_RETRY);
    assert_eq!(w.crates, [([0, 63, 0], "loot".to_owned())]);
    assert_eq!(w.set_blocks.get(&[0, 64, 0]).map(String::as_str), Some("minecraft:air"));
}

#[test]
fn crates_on_their_way_are_limited() {
    use crate::core::easy_events::CRATES_MAX;
    let mut camp = test_camp(1);
    let mut w = EventMockWorld::default();
    for _ in 0..CRATES_MAX {
        camp.drop_crates(&mut w, [0, 64, 0], "loot", 3, 0);
    }
    assert_eq!(camp.trade.events.falling.len(), CRATES_MAX);
    assert!(!camp.drop_crates(&mut w, [0, 64, 0], "loot", 3, 0));
    // An event that cannot send any is not announced.
    let (markers, notes) = (camp.trade.events.markers.len(), camp.rt.jail.notes.len());
    assert!(camp.fire_event_by_id(&mut w, 5 * DAY, "supply_crates", None).is_err());
    assert_eq!((camp.trade.events.markers.len(), camp.rt.jail.notes.len()), (markers, notes));
    assert!(camp.trade.events.log.is_empty() && !camp.trade.events.last.contains_key("supply_crates"));
}

#[test]
fn a_mad_animal_calms_when_night_comes_or_it_falls_asleep() {
    let now = 5 * DAY;
    let mad = |night: bool| {
        let mut camp = test_camp(2);
        let mut w = EventMockWorld { time: now, wild: true, night, animal: MadState::Awake, ..Default::default() };
        camp.fire_event_by_id(&mut w, now, "mad_animal", None).unwrap();
        (camp, w)
    };

    let (mut camp, mut w) = mad(true);
    camp.mad_animal_step(&mut w, now + 20);
    assert!(w.calmed.is_empty(), "maddened at night: awake until the next one");
    w.night = false;
    camp.mad_animal_step(&mut w, now + 40);
    camp.trade.events = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    w.night = true;
    camp.mad_animal_step(&mut w, now + 60);
    assert_eq!(w.calmed, [WILD_ANIMAL]);
    assert!(camp.trade.events.mad.is_empty());

    let (mut camp, mut w) = mad(false);
    w.animal = MadState::Asleep;
    camp.mad_animal_step(&mut w, now + 20);
    assert_eq!(w.calmed, [WILD_ANIMAL]);

    let (mut camp, mut w) = mad(false);
    w.animal = MadState::Unloaded;
    camp.mad_animal_step(&mut w, now + 20);
    assert_eq!(camp.trade.events.mad.len(), 1);
    w.animal = MadState::Gone;
    camp.mad_animal_step(&mut w, now + 40);
    assert!(camp.trade.events.mad.is_empty() && w.calmed.is_empty());
}

#[test]
fn blighted_crops_are_marked_until_they_die() {
    let now = 5 * DAY;
    let mut camp = test_camp(1);
    let blocks = [0, 3].into_iter().map(|x| ([x, 64, 0], "minecraft:wheat".to_owned())).collect();
    let mut w = EventMockWorld { time: now, blocks, ..Default::default() };
    assert!(camp.start_blight(&mut w, [0, 64, 0], 3, 1, now));
    let sick = camp.trade.events.blight.clone().unwrap().sick;
    camp.blight_step(&mut w, now + 20);
    assert_eq!(w.marked, sick);
    camp.blight_harvested(sick[0]);
    w.marked.clear();
    camp.blight_step(&mut w, now + 40);
    assert!(w.marked.is_empty());
}

#[test]
fn an_old_save_has_no_blight_and_plain_festival_lights() {
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{},"festivals":[{"id":"x","until":5}]}"#).unwrap();
    assert!(old.blight.is_none());
    assert_eq!(old.festivals[0].kind, crate::core::events::FestivalKind::Lights);
}

#[test]
fn only_colonists_outdoors_see_the_night_lights_and_the_schedule_waits_for_night() {
    let now = 5 * DAY;
    let saw = |camp: &Camp| camp.colonists.iter().filter(|c| c.thoughts.list.iter().any(|t| t.key == "saw_night_lights")).count();
    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: now, ..Default::default() };
    camp.fire_event_by_id(&mut w, now, "night_lights", None).unwrap();
    assert_eq!(saw(&camp), 0);
    let settings = crate::core::lights::Settings::of(&camp.rt.rules);
    let lights = crate::core::lights::festival_lights(&camp, crate::core::lights::Settings { colored: true, ..settings }, now);
    assert_eq!(lights.len(), 4);
    w.sky = true;
    camp.events_step(&mut w, now + 100);
    assert_eq!(saw(&camp), 2);

    let mut camp = test_camp(2);
    let def = camp.event_registry().get("night_lights").unwrap().clone();
    assert!(!camp.fire_event_def(&mut w, now, &def, None, false));
}

#[test]
fn a_scheduled_feast_waits_for_evening_and_an_eclipse_darkens_the_day() {
    let mut camp = test_camp(3);
    camp.hall = Some([0, 64, 0]);
    camp.rt.rules.events_enabled = true;
    let feast = camp.event_registry().get("colony_feast").unwrap().clone();
    let lights = camp.event_registry().get("night_lights").unwrap().clone();
    assert_eq!((ticks_until_its_hour(&feast, 1_000), ticks_until_its_hour(&feast, 12_000), ticks_until_its_hour(&feast, 17_000)), (10_000, 0, 18_000));
    assert_eq!((ticks_until_its_hour(&lights, 1_000), ticks_until_its_hour(&lights, 15_000)), (12_000, 0));

    let now = 5 * DAY;
    let mut w = EventMockWorld { time: now, ..Default::default() };
    camp.trade.events.next_at = now;
    camp.trade.events.planned = Some(PlannedEvent { id: feast.id.clone(), at: now, deferred: false });
    camp.events_step(&mut w, now);
    assert!(camp.trade.events.festivals.is_empty());
    assert_eq!(camp.trade.events.next_at, now + 11_000);
    w.time = now + 11_000;
    camp.events_step(&mut w, now + 11_000);
    assert!(!camp.trade.events.festivals.is_empty(), "held that evening");

    assert_eq!(daylight_level(0, 15, 0, 0), 15);
    assert_eq!(daylight_level(0, 15, 0, -15), 0);
    assert_eq!(daylight_level(12, 15, 0, -15), 12, "lamps still light");

    assert!(!Sky::of(&camp, now, None).cold_snap);
    let mut cold = test_camp(2);
    cold.fire_event_by_id(&mut w, now, "cold_snap", None).unwrap();
    assert!(Sky::of(&cold, now, None).cold_snap, "crops outside pause");
}

#[test]
fn an_event_whose_hour_never_comes_gives_way_to_another() {
    let mut camp = test_camp(3);
    camp.hall = Some([0, 64, 0]);
    camp.rt.rules.events_enabled = true;
    let now = 5 * DAY;
    // The clock stands still in the morning.
    let mut w = EventMockWorld { time: now, ..Default::default() };
    camp.trade.events.next_at = now;
    let feast = camp.event_registry().get("colony_feast").unwrap().id.clone();
    camp.trade.events.planned = Some(PlannedEvent { id: feast.clone(), at: now, deferred: false });
    camp.events_step(&mut w, now);
    let due = camp.trade.events.next_at;
    assert!(camp.trade.events.planned.as_ref().is_some_and(|p| p.deferred && p.id == feast));

    camp.events_step(&mut w, due);
    assert!(camp.trade.events.festivals.is_empty());
    assert!(camp.trade.events.next_at > due);
    assert!(camp.trade.events.planned.as_ref().is_none_or(|p| !p.deferred), "the schedule moves on");
    let fired = (0..40).any(|_| {
        let at = camp.trade.events.next_at;
        camp.events_step(&mut w, at);
        camp.trade.events.count > 0
    });
    assert!(fired, "other events still come");
    let old: PlannedEvent = serde_json::from_str(r#"{"id":"x","at":7}"#).unwrap();
    assert!(!old.deferred);
}

#[test]
fn only_those_who_come_to_the_feast_get_its_mood() {
    let now = 5 * DAY;
    let fed = |camp: &Camp| camp.colonists.iter().filter(|c| c.thoughts.list.iter().any(|t| t.key == "attended_feast")).count();
    let mut camp = test_camp(3);
    let mut w = EventMockWorld { time: now, far_off: true, ..Default::default() };
    assert!(camp.fire_event_by_id(&mut w, now, "colony_feast", None).is_err(), "no hall or tavern");
    camp.hall = Some([0, 64, 0]);
    camp.fire_event_by_id(&mut w, now, "colony_feast", None).unwrap();
    assert_eq!(fed(&camp), 0);
    let guest = (0..3).find(|&i| camp.colonists[i].task.is_none()).unwrap();
    let task = camp.plan_recreation(guest, &w, now, true).unwrap();
    assert!(matches!(task.kind, crate::core::camp::TaskKind::Recreate { activity: crate::core::recreation::Activity::Feast, .. }));
    w.far_off = false;
    camp.events_step(&mut w, now + 100);
    assert_eq!(fed(&camp), 3);
    assert!(camp.plan_feast(guest, &w, now + 100).is_none(), "already been");
}

#[test]
fn a_meteorite_spares_every_claim_and_crates_smash_glass() {
    let mut camp = test_camp(1);
    let mut w = EventMockWorld { time: 5 * DAY, foreign_from_x: Some(100), ..Default::default() };
    assert!(camp.meteor_strike(&mut w, [100, 64, 0], 3, 1));
    assert!(w.set_blocks.keys().all(|p| p[0] < 100));
    w.foreign_from_x = Some(0);
    let spot = camp.meteor_spot(&w, 3, 7).unwrap();
    assert!(spot[0] + 3 < 0);

    let blocks = [([0, 66, 0], "minecraft:glass".to_owned())].into_iter().collect();
    let mut w = EventMockWorld { time: 5 * DAY, blocks, ..Default::default() };
    assert!(camp.drop_crates(&mut w, [0, 64, 0], "minecraft:chests/village/village_plains_house", 1, 5 * DAY));
    camp.crate_step(&mut w, 5 * DAY + CRATE_FALL);
    assert_eq!(w.crates[0].0, [0, 66, 0]);
}

#[test]
fn a_grass_fire_lights_only_unclaimed_grass() {
    use crate::core::easy_events::grass_fire;
    let camp = test_camp(1);
    let blocks = [([0, 64, 0], "minecraft:short_grass".to_owned()), ([90, 64, 0], "minecraft:short_grass".to_owned())].into_iter().collect();
    let mut w = EventMockWorld { time: 5 * DAY, blocks, ..Default::default() };
    assert!(!grass_fire(&camp, &mut w, [0, 64, 0], 100, 3));
    assert!(!grass_fire(&camp, &mut w, [90, 64, 0], 0, 3));
    assert!(grass_fire(&camp, &mut w, [90, 64, 0], 100, 3));
    assert_eq!(w.set_blocks.get(&[90, 64, 0]).map(String::as_str), Some("minecraft:fire"));
}

#[test]
fn a_couple_formed_on_joining_is_announced() {
    let mut camp = test_camp(1);
    camp.rt.rules.join_couple_percent = 100;
    camp.rt.jail.notes.clear();
    camp.recruit(99, "Newcomer", 0);
    assert!(camp.rt.jail.notes.iter().any(|n| n.to_english().ends_with("became a couple.")));
}

#[test]
fn short_circuit_and_blight_need_a_target() {
    let mut camp = test_camp(2);
    let mut w = EventMockWorld { time: 5 * DAY, ..Default::default() };
    assert!(camp.fire_event_by_id(&mut w, 5 * DAY, "short_circuit", None).is_err());
    assert!(camp.fire_event_by_id(&mut w, 5 * DAY, "crop_blight", None).is_err());
}

#[test]
fn a_short_circuit_burns_a_soaked_cable() {
    let mut camp = test_camp(2);
    let cable = [-3, 64, 0];
    let blocks = std::collections::BTreeMap::from([(cable, "foundry_settlements:copper_cable_1x".to_owned())]);
    let water = [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]].map(|[x, y, z]| [cable[0] + x, cable[1] + y, cable[2] + z]).into();
    let mut w = EventMockWorld { time: 5 * DAY, blocks, water, ..Default::default() };
    camp.fire_event_by_id(&mut w, 5 * DAY, "short_circuit", None).unwrap();
    assert_eq!(w.set_blocks.get(&cable).map(String::as_str), Some("foundry_settlements:burnt_cable"));
    let mut grid = crate::core::power::PowerGrid::default();
    grid.set_node(cable, crate::core::power::PowerNode::from_block("foundry_settlements:copper_cable_1x", None).unwrap());
    grid.note_burnt(cable);
    assert_eq!(grid.repairs_in_range([0, 64, 0], 16).len(), 1, "the Electrician replaces it");
}

#[test]
fn only_excellent_or_better_work_is_announced() {
    use crate::core::garments::Quality;
    let mut camp = test_camp(1);
    camp.masterwork_made(0, Quality::Good, 100);
    assert!(camp.rt.jail.notes.is_empty());
    camp.masterwork_made(0, Quality::Masterwork, 100);
    assert_eq!(camp.rt.jail.notes.len(), 1);
    assert!(camp.colonists[0].thoughts.list.iter().any(|t| t.key == "crafted_masterwork"));
}
#[path = "airship_trader_tests.rs"]
mod airship;

#[test]
fn meteorite_lands_and_is_marked_outside_the_claim() {
    let mut camp = test_camp(1);
    let mut w = EventMockWorld { time: 5 * DAY, ..Default::default() };
    camp.fire_event_by_id(&mut w, 5 * DAY, "meteorite", None).unwrap();
    let claim = crate::core::claims::Claim::of(&camp);
    assert!(w.set_blocks.values().any(|id| id.ends_with("_ore")));
    assert!(w.set_blocks.keys().all(|&p| !claim.holds(p)));
    assert!(camp.trade.events.markers.iter().all(|m| !claim.holds(m.pos)));
    assert_eq!(camp.trade.events.markers.len(), 1);
}

#[test]
fn meteorite_spares_built_blocks() {
    let mut camp = test_camp(1);
    let blocks = (117..=123).flat_map(|x| (-3..=3).map(move |z| ([x, 63, z], "minecraft:oak_planks".to_owned()))).collect();
    let mut w = EventMockWorld { time: 5 * DAY, blocks, ..Default::default() };
    assert!(camp.fire_event_by_id(&mut w, 5 * DAY, "meteorite", Some([120, 64, 0])).is_err());
    assert!(camp.trade.events.markers.is_empty());
    assert!(camp.rt.jail.notes.is_empty());
    assert!(w.set_blocks.is_empty());
}

fn crypt_buried() -> (Camp, EventMockWorld) {
    let mut camp = test_camp(3);
    let mut world = EventMockWorld::default();
    camp.fire_event_by_id(&mut world, 100, "sealed_crypt", None).unwrap();
    world.blocks = world.set_blocks.clone();
    (camp, world)
}

#[test]
fn sealed_crypt_is_buried_once_with_loot_and_stays_quiet() {
    let (mut camp, mut world) = crypt_buried();
    let crypt = camp.trade.events.crypt.clone().unwrap();
    assert!(!crypt.opened);
    assert_eq!(crypt.at[1], 64 - sealed_crypt::COVER - sealed_crypt::SIZE[1]);
    for (p, id) in sealed_crypt::shell(crypt.at) {
        assert_eq!(world.set_blocks.get(&p).map(String::as_str), Some(id));
    }
    assert_eq!(world.crates.len(), 1);
    assert!(camp.trade.events.markers.iter().any(|m| m.id == sealed_crypt::MARKER_ID));
    camp.events_step(&mut world, 101);
    assert!(world.spawned_mobs.is_empty() && camp.trade.guests.is_empty());
    assert!(camp.fire_event_by_id(&mut world, 100 + 40 * DAY, "sealed_crypt", None).is_err());
    let saved = serde_json::to_string(&camp.trade.events).unwrap();
    assert_eq!(serde_json::from_str::<EventState>(&saved).unwrap().crypt, Some(crypt));
}

#[test]
fn opening_the_sealed_crypt_wakes_guards_once_and_may_free_a_survivor() {
    let (mut camp, mut world) = crypt_buried();
    camp.trade.events.crypt.as_mut().unwrap().survivor = true;
    let (breach, _) = sealed_crypt::shell(camp.trade.events.crypt.as_ref().unwrap().at).next().unwrap();
    world.blocks.insert(breach, "minecraft:air".into());
    camp.events_step(&mut world, 101);
    camp.events_step(&mut world, 102);
    assert_eq!(world.spawned_mobs.len(), 1);
    assert_eq!(world.spawned_mobs[0].0, sealed_crypt::GUARD);
    assert_eq!(camp.trade.guests.len(), 1);
    assert!(matches!(camp.trade.guests[0].role, Role::Survivor { rescue: Rescue::Down, .. }));
    let crypt = camp.trade.events.crypt.as_ref().unwrap();
    assert!(crypt.opened && !crypt.survivor);
    assert!(!camp.trade.events.markers.iter().any(|m| m.id == sealed_crypt::MARKER_ID));
}

#[test]
fn sealed_crypt_is_refused_when_another_camp_has_it_or_the_ground_is_built_on() {
    let mut camp = test_camp(3);
    let mut world = EventMockWorld::default();
    camp.rt.crypt_elsewhere = true;
    assert!(camp.fire_event_by_id(&mut world, 100, "sealed_crypt", None).is_err());
    camp.rt.crypt_elsewhere = false;
    let mut camp = test_camp(3);
    let mut world = EventMockWorld::default();
    for x in -40..=40 {
        for z in -40..=40 {
            world.blocks.insert([x, 60, z], "minecraft:oak_planks".into());
        }
    }
    assert!(camp.fire_event_by_id(&mut world, 100, "sealed_crypt", None).is_err());
    assert!(world.set_blocks.is_empty() && camp.trade.events.crypt.is_none());
}

#[test]
fn a_fired_heat_wave_lights_grass_past_the_claim() {
    let blocks: std::collections::BTreeMap<Pos, String> = (-30..=30)
        .flat_map(|x| (-30..=30).map(move |z| ([x * 3, 64, z * 3], "minecraft:short_grass".to_owned())))
        .collect();
    let camp = test_camp(2);
    let claim = crate::core::claims::Claim::of(&camp);
    let lit = (0..200u64).find_map(|n| {
        let mut camp = camp.clone();
        let now = 5 * DAY + n;
        let mut w = EventMockWorld { time: now, blocks: blocks.clone(), ..Default::default() };
        camp.fire_event_by_id(&mut w, now, "heat_wave", None).unwrap();
        w.set_blocks.iter().find(|(_, id)| *id == "minecraft:fire").map(|(p, _)| *p)
    });
    assert!(!claim.holds(lit.expect("a 20 percent chance comes up in 200 tries")));
}

#[test]
fn a_colony_feast_is_named_in_the_log_and_announced_once() {
    let now = 5 * DAY;
    let mut camp = test_camp(2);
    camp.hall = Some([0, 64, 0]);
    camp.rt.jail.notes.clear();
    let mut w = EventMockWorld { time: now, ..Default::default() };
    camp.fire_event_by_id(&mut w, now, "colony_feast", None).unwrap();
    let entry = camp.trade.events.log.last().unwrap();
    assert_eq!(crate::core::ui::event_log::text(entry), crate::core::ui::view::Txt::key("message.foundry_settlements.event_colony_feast"));
    assert_eq!(camp.rt.jail.notes.iter().filter(|n| n.to_english().contains("colony feast")).count(), 1);
}

#[test]
fn a_feast_takes_no_one_off_an_order_a_post_or_a_break() {
    use crate::core::camp::{DirectOrder, Task, TaskKind};
    use crate::core::mind::{ActiveBreak, BreakKind, Cause, Tier};
    let now = 5 * DAY;
    let fires = |busy: &dyn Fn(&mut crate::core::camp::Colonist)| {
        let mut camp = test_camp(2);
        camp.hall = Some([0, 64, 0]);
        camp.colonists.iter_mut().for_each(busy);
        let mut w = EventMockWorld { time: now, ..Default::default() };
        camp.fire_event_by_id(&mut w, now, "colony_feast", None).is_ok()
    };
    assert!(fires(&|_| {}));
    assert!(!fires(&|c| c.order = Some(DirectOrder::MoveTo([4, 64, 4]))));
    assert!(!fires(&|c| c.task = Some(Task::new(TaskKind::Order, vec![], vec![], now))));
    assert!(!fires(&|c| c.task = Some(Task::new(TaskKind::Post, vec![], vec![], now))));
    assert!(!fires(&|c| c.drafted = true));
    assert!(!fires(&|c| c.mind.active = Some(ActiveBreak { kind: BreakKind::SadWander, tier: Tier::Minor, cause: Cause::Mood, started: now, until: now + 100, target: None, acts: 0, next: now })));
}

#[test]
fn events_turn_only_tameable_animals_that_are_not_hostile() {
    use crate::core::animals::data::event_may_turn;
    let def = |json: &str| serde_json::from_str::<AnimalDef>(json).unwrap();
    assert!(event_may_turn(false, &def("{}")));
    assert!(!event_may_turn(true, &def("{}")));
    assert!(!event_may_turn(false, &def(r#"{"hostile":true}"#)));
    assert!(!event_may_turn(false, &def(r#"{"tameable":false}"#)));
    assert!(!event_may_turn(false, &def(r#"{"wildness":1.0}"#)));
}

#[test]
fn the_ash_sweep_reads_one_row_at_a_time_and_spares_a_neighbours_crops() {
    let (ours, theirs) = ([10, 64, 0], [30, 64, 0]);
    let mut w = EventMockWorld { foreign_from_x: Some(20), ..Default::default() };
    w.blocks.insert(ours, "minecraft:carrots".into());
    w.blocks.insert(theirs, "minecraft:carrots".into());
    let mut camp = ashen(&mut w);
    camp.trade.events.ash.until = u64::MAX;
    camp.ash_sweep(&mut w, ASH_AT);
    camp.ash_sweep(&mut w, ASH_AT + 49);
    assert_eq!(camp.trade.events.ash.row, 1);
    camp.ash_sweep(&mut w, ASH_AT + 50);
    assert_eq!(camp.trade.events.ash.row, 2);
    for n in 2..1440 {
        camp.ash_sweep(&mut w, ASH_AT + n * 50);
    }
    assert_eq!(w.set_blocks.keys().copied().collect::<Vec<_>>(), [ours]);
}

// ---- #172: seasons, biomes, required blocks, letter sound, crop steps

const MOOD: &str = r#""effects":[{"type":"mood","thought":"test"}]"#;

/// The camp's registry becomes one data-pack event made of `body`.
fn data_event(camp: &mut Camp, body: &str) -> EventDef {
    let mut reg = EventRegistry::empty();
    let def = reg.load_json("test:filtered", &format!(r#"{{"category":"good",{body}}}"#)).unwrap().clone();
    camp.rt.trade.event_registry = Some(Arc::new(reg));
    def
}

#[test]
fn a_data_pack_event_waits_for_its_season() {
    let mut camp = test_camp(2);
    let def = data_event(&mut camp, &format!(r#""seasons":["winter","summer"],{MOOD}"#));
    assert_eq!([0, 5, 10, 15, 20, 25].map(|d| camp.event_def_ok(&def, d * DAY)), [false, true, false, true, false, true]);
    assert_eq!([4, 9].map(|d| camp.event_def_ok(&def, d * DAY + DAY - 1)), [false, true]);
    assert_eq!(camp.calendar(17 * DAY).report().to_english(), "Season: Winter, day 3 of 5.");
    let bad = format!(r#"{{"category":"good","seasons":["monsoon"],{MOOD}}}"#);
    assert!(parse_event("test:bad", &bad).unwrap_err().to_string().contains("unknown season 'monsoon'"));
}

#[test]
fn a_data_pack_event_asks_for_its_biome_at_the_colony_centre() {
    let mut camp = test_camp(2);
    camp.trade.events.next_at = u64::MAX;
    let def = data_event(&mut camp, &format!(r##""biomes":["minecraft:desert","#minecraft:is_jungle"],{MOOD}"##));
    let mut world = EventMockWorld::default();
    camp.events_step(&mut world, 100);
    assert!(!camp.event_def_ok(&def, 100));
    for selector in ["minecraft:desert", "#minecraft:is_jungle"] {
        world.biomes = [([0, 64, 0], selector.to_owned())].into();
        camp.events_step(&mut world, 200);
        assert!(camp.event_def_ok(&def, 200), "{selector}");
    }
    world.biome_unknown = true;
    camp.events_step(&mut world, 300);
    assert!(camp.event_def_ok(&def, 300));
    world.biome_unknown = false;
    camp.hall = Some([9, 64, 9]);
    camp.events_step(&mut world, 400);
    assert!(!camp.event_def_ok(&def, 400));
    world.biomes = [([9, 64, 9], "minecraft:desert".to_owned())].into();
    camp.events_step(&mut world, 500);
    assert!(camp.event_def_ok(&def, 500));
    let bad = format!(r#"{{"category":"good","biomes":["desert"],{MOOD}}}"#);
    assert!(parse_event("test:bad", &bad).is_err());
}

#[test]
fn a_data_pack_event_needs_every_required_block_the_camp_tracks() {
    let mut camp = test_camp(2);
    let def = data_event(&mut camp, &format!(r#""requires":{{"blocks":["minecraft:beacon","minecraft:bell"]}},{MOOD}"#));
    let mut world = EventMockWorld::default();
    world.blocks.insert([3, 64, 0], "minecraft:beacon".into());
    world.blocks.insert([40, 64, 0], "minecraft:bell".into());
    camp.scan(&world);
    assert!(!camp.event_def_ok(&def, 100));
    camp.workplaces.push(Workplace { id: 99, work: Work::Cook, tier: 1, origin: [40, 64, 0], rot: 0, station: [40, 64, 0], upgrading: None, style: None, building: "baker".into() });
    camp.scan(&world);
    assert!(camp.event_def_ok(&def, 100));
    world.blocks.remove(&[3, 64, 0]);
    camp.scan(&world);
    assert!(!camp.event_def_ok(&def, 100));
    let bad = format!(r#"{{"category":"good","requires":{{"blocks":["beacon"]}},{MOOD}}}"#);
    assert!(parse_event("test:bad", &bad).is_err());
}

#[test]
fn a_stand_in_block_counts_as_the_vanilla_block_it_acts_as() {
    let mut camp = test_camp(2);
    let def = data_event(&mut camp, &format!(r#""requires":{{"blocks":["minecraft:crafting_table"]}},{MOOD}"#));
    let mut world = EventMockWorld::default();
    world.blocks.insert([3, 64, 0], "tconstruct:crafting_station".into());
    camp.scan(&world);
    assert!(camp.event_def_ok(&def, 100));
}

#[test]
fn a_letter_sound_plays_once_for_the_receivers() {
    let mut camp = test_camp(2);
    camp.trade.events.next_at = u64::MAX;
    data_event(&mut camp, &format!(r#""letter":{{"key":"x","sound":"minecraft:block.bell.use"}},{MOOD}"#));
    let mut world = EventMockWorld::default();
    camp.fire_event_by_id(&mut world, 100, "test:filtered", None).unwrap();
    camp.events_step(&mut world, 120);
    assert_eq!(world.letter_sounds, [(vec![1], "minecraft:block.bell.use".to_owned())]);
}

#[test]
fn an_unknown_letter_sound_refuses_the_file() {
    let json = |sound: &str| format!(r#"{{"category":"good","letter":{{"key":"x","sound":"{sound}"}},{MOOD}}}"#);
    let known = |id: &str| id == "minecraft:block.bell.use";
    let mut reg = EventRegistry::empty();
    let err = reg.load_json_checked("test:bad", &json("minecraft:no.such.sound"), &known).unwrap_err();
    assert!(err.to_string().contains("unknown letter sound 'minecraft:no.such.sound'"));
    assert!(reg.load_json_checked("test:bare", &json("raid.raid_alert"), &|_| true).is_err());
    assert!(reg.get("test:bad").is_none() && reg.get("test:bare").is_none());
    assert!(reg.load_json_checked("test:bell", &json("minecraft:block.bell.use"), &known).is_ok());
    assert!(reg.load_json_checked("test:own", &json("foundry_settlements:raid.raid_alert"), &|_| false).is_ok());
}

#[test]
fn a_crop_effect_step_withers_a_planted_patch() {
    let mut camp = test_camp(2);
    data_event(&mut camp, r#""effects":[{"type":"crop_effect","action":"wither"}]"#);
    assert!(camp.fire_event_by_id(&mut EventMockWorld::default(), 100, "test:filtered", None).is_err());
    let mut world = EventMockWorld { blocks: field_and_cable(), ..Default::default() };
    camp.fire_event_by_id(&mut world, 100, "test:filtered", None).unwrap();
    let air = || "minecraft:air".to_owned();
    assert_eq!(world.set_blocks.into_iter().collect::<Vec<_>>(), [([2, 64, 0], air()), ([3, 64, 0], air())]);
}

#[test]
fn a_crop_effect_step_stops_growth_for_a_while() {
    let mut camp = test_camp(2);
    camp.trade.events.next_at = u64::MAX;
    data_event(&mut camp, r#""effects":[{"type":"crop_effect","action":"growth_stop","radius":10,"duration_ticks":2000}]"#);
    let mut world = EventMockWorld::default();
    camp.fire_event_by_id(&mut world, 100, "test:filtered", None).unwrap();
    let sky = Sky::of(&camp, 101, None);
    assert!(sky.growth_stopped([10, 80, -10]));
    assert!(!sky.growth_stopped([11, 64, 0]) && !sky.growth_stopped([0, 64, -11]));
    let loaded: EventState = serde_json::from_str(&serde_json::to_string(&camp.trade.events).unwrap()).unwrap();
    assert_eq!(loaded.growth_stops, camp.trade.events.growth_stops);
    camp.events_step(&mut world, 2099);
    assert_eq!(camp.trade.events.growth_stops.len(), 1);
    camp.events_step(&mut world, 2100);
    assert!(camp.trade.events.growth_stops.is_empty());
    assert!(world.set_blocks.is_empty());
    let old: EventState = serde_json::from_str(r#"{"next_at":1,"count":0,"last":{}}"#).unwrap();
    assert!(old.growth_stops.is_empty());
}

#[test]
fn crop_effect_limits_depend_on_the_action() {
    let parse = |step: &str| parse_event("test:crop", &format!(r#"{{"category":"neutral","effects":[{{"type":"crop_effect",{step}}}]}}"#));
    assert!(parse(r#""action":"growth_stop","radius":128"#).is_ok());
    assert!(parse(r#""action":"growth_stop","radius":129"#).is_err());
    assert!(parse(r#""action":"wither","radius":33"#).is_err());
    assert!(parse(r#""action":"wither","radius":0"#).is_err());
    assert!(parse(r#""action":"wither","duration_ticks":100"#).is_err());
}

// ---- #175: the war machine's two bad effects, and Jade's event lines

#[test]
fn a_falling_war_machine_picks_either_bad_effect() {
    let picked: Vec<Affliction> = (0..32)
        .map(|i| {
            let mut camp = test_camp(1);
            camp.fire_event_by_id(&mut EventMockWorld::default(), 100 + i * 37, "war_machine", None).unwrap();
            camp.trade.events.war_machine.unwrap().affliction
        })
        .collect();
    assert!(picked.contains(&Affliction::Dread) && picked.contains(&Affliction::Wither));
}

/// Long enough after the crash for the ring to have reached its full width.
const RIPE: u64 = 100 + war_machine::BLIGHT_TICKS;

fn withering_wreck() -> (Camp, EventMockWorld, Pos) {
    let (mut camp, mut world) = war_machine_landed();
    camp.trade.events.next_at = u64::MAX;
    let wreck = camp.trade.events.war_machine.as_mut().unwrap();
    wreck.affliction = Affliction::Wither;
    let at = wreck.centre();
    world.set_blocks.clear();
    (camp, world, at)
}

#[test]
fn a_withering_war_machine_takes_only_plants_in_reach_and_outside_foreign_claims() {
    let (mut camp, mut world, at) = withering_wreck();
    let from = |dx: i32, dz: i32| [at[0] + dx, at[1], at[2] + dz];
    world.foreign_from_x = Some(at[0] + 20);
    let taken = [from(5, 0), from(0, -100)];
    world.blocks.insert(taken[0], "minecraft:short_grass".into());
    world.blocks.insert(taken[1], "minecraft:wheat".into());
    world.blocks.insert(from(6, 0), "minecraft:oak_log".into());
    world.blocks.insert(from(-101, 0), "minecraft:poppy".into());
    world.blocks.insert(from(30, 0), "minecraft:dandelion".into());
    for i in 0..400 {
        camp.events_step(&mut world, RIPE + i * 20);
        for p in world.set_blocks.keys() {
            world.blocks.remove(p);
        }
    }
    let mut expected = taken;
    expected.sort();
    assert_eq!(world.set_blocks.keys().copied().collect::<Vec<_>>(), expected);
    assert!(world.set_blocks.values().all(|id| id == "minecraft:air"));
    assert_eq!(dreads(&camp), 0);
}

#[test]
fn a_withering_war_machine_is_bounded_per_pass_and_stops_when_destroyed() {
    let (mut camp, mut world, at) = withering_wreck();
    for dx in [1, 2] {
        for dy in -16..=24 {
            world.blocks.insert([at[0] + dx, at[1] + dy, at[2] + 5], "minecraft:vine".into());
        }
    }
    let mut taken = Vec::new();
    for now in [RIPE, RIPE + 20] {
        camp.events_step(&mut world, now);
        taken.push(world.set_blocks.len());
        for p in std::mem::take(&mut world.set_blocks).keys() {
            world.blocks.remove(p);
        }
    }
    assert_eq!(taken, [war_machine::WITHER_WRITES as usize, 82 - war_machine::WITHER_WRITES as usize]);
    world.blocks.clear();
    camp.events_step(&mut world, RIPE + 40);
    assert!(camp.trade.events.war_machine.is_none());
    world.blocks.insert([at[0] + 5, at[1], at[2]], "minecraft:short_grass".into());
    camp.events_step(&mut world, RIPE + 60);
    assert!(world.set_blocks.is_empty());
}

#[test]
fn the_withering_sweep_covers_every_column_once() {
    let columns: std::collections::BTreeSet<(i32, i32)> = (0..war_machine::sweep_cells(war_machine::AURA_RADIUS)).map(war_machine::sweep_offset).collect();
    assert_eq!(columns.len(), war_machine::sweep_cells(war_machine::AURA_RADIUS) as usize);
    let r = war_machine::AURA_RADIUS;
    assert!(columns.iter().all(|&(x, z)| x.abs() <= r && z.abs() <= r));
}

#[test]
fn plants_are_crops_saplings_flowers_and_bushes_not_wood_or_soil() {
    for id in ["minecraft:wheat", "minecraft:oak_sapling", "minecraft:red_tulip", "minecraft:short_grass", "minecraft:sugar_cane"] {
        assert!(war_machine::is_plant(id), "{id}");
    }
    for id in ["minecraft:grass_block", "minecraft:oak_log", "minecraft:oak_leaves", "minecraft:potted_poppy", "minecraft:dirt"] {
        assert!(!war_machine::is_plant(id), "{id}");
    }
}

#[test]
fn jade_names_the_event_on_its_marked_blocks() {
    let (camp, _) = war_machine_landed();
    let wreck = camp.trade.events.war_machine.clone().unwrap();
    let label = camp.trade.events.markers.iter().find(|m| m.id == war_machine::MARKER_ID).unwrap().label_fallback.clone();
    let line = jade_view::event_block_line(&camp, wreck.part_pos(1)).unwrap();
    assert_eq!(line.english(), format!("Event: {label}"));
    assert!(jade_view::event_block_line(&camp, [500, 64, 500]).is_none());
}

#[test]
fn jade_names_the_event_on_its_marked_entities() {
    let (mut camp, mut world) = (hostile_camp(), besieged_world());
    camp.fire_event_by_id(&mut world, 100, "siege_camp", None).unwrap();
    let crew = camp.trade.events.siege.as_ref().unwrap().crew[0].uuid;
    let label = camp.trade.events.markers.iter().find(|m| m.id == siege_camp::MARKER_ID).unwrap().label_fallback.clone();
    assert_eq!(jade_view::event_entity_line(&camp, crew).unwrap().english(), format!("Event: {label}"));
    assert!(jade_view::event_entity_line(&camp, 999_999).is_none());
}

#[test]
fn a_bandit_camp_saved_without_its_box_loads() {
    let old: bandit_camp::BanditCamp = serde_json::from_str(r#"{"until":5,"spawners":[]}"#).unwrap();
    assert_eq!((old.origin, old.size), ([0; 3], [0; 3]));
}

#[test]
fn the_spec_examples_load() {
    let spec = include_str!("../../../specs/EVENTS.md").replace('\r', "");
    let (_, examples) = spec.split_once("## Worked examples").unwrap();
    let mut reg = EventRegistry::empty();
    for (i, block) in examples.split("```json\n").skip(1).enumerate() {
        let json = block.split_once("```").unwrap().0;
        reg.load_json_checked(&format!("example_pack:{i}"), json, &|id| id == "minecraft:block.bell.use").unwrap();
    }
    assert_eq!(reg.len(), 2);
}


/// A hostile camp whose only colonist sits in a cell.
fn only_a_prisoner_left(world: &mut EventMockWorld) -> Camp {
    let mut camp = hostile_camp();
    camp.fire_event_by_id(world, 100, "siege_camp", None).unwrap();
    camp.colonists.truncate(1);
    assert!(camp.imprison(0, [0, 64, 4], 120));
    camp
}

#[test]
fn with_only_a_prisoner_left_a_siege_ends_and_a_curse_lifts() {
    use crate::core::curse_stone::{CurseKind, CurseStone};
    let mut world = besieged_world();
    let mut camp = only_a_prisoner_left(&mut world);
    camp.trade.events.curse = Some(CurseStone { kind: CurseKind::Weather, at: [120, 64, 0], placed: true, seed: 1, attempt: 0, next_effect: u64::MAX, last: 0 });
    world.blocks.clear();
    camp.trade_tick(&mut world, 200);
    assert!(camp.trade.events.siege.is_none());
    assert!(camp.trade.events.curse.is_none());
}

#[test]
fn a_wanderer_can_come_to_a_colony_with_only_a_prisoner_left() {
    let mut world = besieged_world();
    let mut camp = only_a_prisoner_left(&mut world);
    let reg = camp.event_registry();
    assert!(camp.event_def_ok(reg.get("wanderer").unwrap(), 200));
    camp.rt.trade.force_event_id = Some(("wanderer".to_owned(), None));
    camp.trade_tick(&mut world, 200);
    assert!(camp.trade.guests.iter().any(|g| matches!(g.role, Role::Wanderer { .. })));
}

#[test]
fn no_threat_is_scheduled_against_a_colony_with_nobody_free() {
    let mut camp = hostile_camp();
    let reg = camp.event_registry();
    let threats: Vec<_> = reg.all().filter(|d| d.category.threat_cost() > 0.0 && camp.event_def_ok(d, 100 * DAY)).collect();
    assert!(!threats.is_empty());
    camp.colonists.truncate(1);
    assert!(camp.imprison(0, [0, 64, 4], 120));
    assert!(threats.iter().all(|d| !camp.event_def_ok(d, 100 * DAY)));
    camp.colonists.clear();
    assert!(threats.iter().all(|d| !camp.event_def_ok(d, 100 * DAY)));
}

#[test]
fn an_inspired_handler_wins_a_wild_person_at_the_first_try() {
    use crate::core::inspirations::Kind;
    for k in 0..20 {
        let (mut camp, mut w) = wild_camp();
        let now = 10 * DAY + k;
        camp.colonists[0].priorities.0[Work::Ranch.index()] = 1;
        camp.colonists[0].set_skill(Work::Ranch, 7);
        assert!(camp.inspire(0, Kind::InspiredTaming, now));
        let uuid = camp.trade.guests[0].uuid;
        camp.tame_round(&mut w, 0, now, uuid, now, Some([0.5, 64.0, 0.5]));
        assert_eq!(camp.colonists.len(), 2);
        assert_eq!(camp.colonists[0].inspiration, None);
    }
}
