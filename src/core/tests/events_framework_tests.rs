use crate::core::camp::Camp;
use crate::core::event_registry::{
    EventCategory, EventDifficulty, EventLoadError, EventRegistry, EventSettings, MobDisposition, can_schedule_big_threat,
    parse_event, pick_weighted, resource_to_event_id, threat_budget,
};
use crate::core::events::{EventState, Role};
use crate::core::factions::Why;
use crate::core::markers;
use crate::core::rules::Rules;
use crate::core::temperature::{Climate, Dim, outdoor_c};
use crate::core::traders::DAY;
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};
use std::path::Path;
use std::sync::Arc;

#[derive(Default)]
struct EventMockWorld {
    time: u64,
    next_guest: u128,
    climate: Option<Climate>,
    spawned_mobs: Vec<(String, Pos, u32, MobDisposition)>,
    spawned_items: Vec<(Pos, Option<String>, Option<String>, u32, bool)>,
    spawned_raiders: u32,
}

impl World for EventMockWorld {
    fn time(&self) -> u64 {
        self.time
    }
    fn is_night(&self) -> bool {
        false
    }
    fn climate_at(&self, _p: Pos) -> Option<Climate> {
        self.climate
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> {
        Some([0.5, 64.0, 0.5])
    }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if p[1] < 64 {
            BlockView::Block { id: "minecraft:grass_block".into(), mature: false }
        } else {
            BlockView::Air
        }
    }
    fn container(&self, _p: Pos) -> Option<Counts> {
        None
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
}

fn test_camp(colonists: usize) -> Camp {
    let mut camp = Camp::new(1, "Testville", [0, 64, 0]);
    camp.factions.ensure(42, 50);
    for i in 0..colonists {
        camp.recruit(10 + i as u128, &format!("Col{i}"), 0);
    }
    camp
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
    assert!(count >= 4, "expected at least 4 shipped events, got {count}");
    let shipped = EventRegistry::shipped();
    assert_eq!(shipped.len(), count);
    for key in ["wanderer", "refugee", "crash", "visitor"] {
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
    let settings = EventSettings { enabled: true, difficulty: EventDifficulty::Hard, min_gap_days: 3 };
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
        climate: Some(Climate { biome_t: 0.8, frozen: false, raining: false, day_time: 8000, dim: Dim::Overworld, y: 64 }),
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
    assert_eq!(EventSettings::of(&r).difficulty, EventDifficulty::Hard);
    assert_eq!(EventCategory::ThreatBig.key(), "threat_big");
}
