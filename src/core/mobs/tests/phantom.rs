//! `mobs_tests::phantom`.

use crate::core::animals::mobrules::{Behaviour, Group, MobRule};
use crate::core::camp::Camp;
use crate::core::mobs::SLEEPLESS;
use crate::core::mobs::phantom::{
    MAX_PHANTOMS, is_night_time, is_sleepless, may_spawn, phantom_allowed, should_discard, spawn_roll, tick,
};
use crate::core::thoughts::DAY;
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};
use std::collections::BTreeMap;

struct EmptyWorld;

impl World for EmptyWorld {
    fn time(&self) -> u64 { 0 }
    fn is_night(&self) -> bool { false }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> { None }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, _p: Pos) -> BlockView { BlockView::Air }
    fn container(&self, _p: Pos) -> Option<Counts> { None }
    fn cargo(&self, _c: ColonistId) -> Counts { Counts::new() }
    fn take(&mut self, _c: ColonistId, _from: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> { Ok(0) }
    fn put(&mut self, _c: ColonistId, _to: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> { Ok(0) }
    fn place(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> { Ok(()) }
    fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> { Ok(()) }
    fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> { Ok(()) }
    fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> { Ok(0) }
    fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> { Ok(()) }
}

#[test]
fn day_threshold() {
    let start = 10_000;
    assert!(!is_sleepless(0, start + 10 * DAY, 3));
    assert!(!is_sleepless(start, start + 3 * DAY - 1, 3));
    assert!(is_sleepless(start, start + 3 * DAY, 3));
    assert!(is_sleepless(start, start + 5 * DAY, 3));
    assert!(!is_sleepless(start, start + DAY - 1, 1));
    assert!(is_sleepless(start, start + DAY, 1));
}

#[test]
fn ward_sky_and_cap() {
    assert!(may_spawn(true, true, true, false, 0));
    assert!(may_spawn(true, true, true, false, MAX_PHANTOMS - 1));
    assert!(!may_spawn(false, true, true, false, 0));
    assert!(!may_spawn(true, false, true, false, 0));
    assert!(!may_spawn(true, true, false, false, 0));
    assert!(!may_spawn(true, true, true, true, 0));
    assert!(!may_spawn(true, true, true, false, MAX_PHANTOMS));
}

#[test]
fn mob_rule_blocks_event_off_and_harmless() {
    assert!(phantom_allowed(None, None));
    let mut event_off = MobRule::default();
    event_off.spawn.insert(Group::Event, false);
    assert!(!phantom_allowed(Some(&event_off), None));
    assert!(!phantom_allowed(None, Some(&event_off)));

    let harmless = MobRule { behaviour: Some(Behaviour::Harmless), spawn: BTreeMap::new() };
    assert!(!phantom_allowed(Some(&harmless), None));
    assert!(!phantom_allowed(None, Some(&harmless)));

    let neutral = MobRule { behaviour: Some(Behaviour::Neutral), spawn: BTreeMap::new() };
    assert!(phantom_allowed(Some(&neutral), None));
}

#[test]
fn night_and_discard_rules() {
    assert!(!is_night_time(0));
    assert!(!is_night_time(12_999));
    assert!(is_night_time(13_000));
    assert!(is_night_time(18_000));
    assert!(!is_night_time(23_000));
    assert!(is_night_time(DAY + 15_000));

    assert!(!should_discard(true, false, true));
    assert!(should_discard(false, false, true));
    assert!(should_discard(true, true, true));
    assert!(should_discard(true, false, false));
}

#[test]
fn spawn_roll_produces_one_or_two() {
    let mut hits = 0u32;
    for step in 0..400u64 {
        if let Some(n) = spawn_roll(42, 1, step * 1200) {
            assert!(n == 1 || n == 2);
            hits += 1;
        }
    }
    assert!(hits > 50 && hits < 150, "expected ~25% of 400 rolls, got {hits}");
}

#[test]
fn tick_resets_clock_on_sleep_and_applies_sleepless_thought() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.recruit(10, "Ada", 100);
    let mut w = EmptyWorld;

    let now = 100 + 3 * DAY;
    tick(&mut camp, &mut w, now);
    assert!(camp.colonists[0].thoughts.list.iter().any(|e| e.key == SLEEPLESS.key));

    camp.colonists[0].asleep = true;
    tick(&mut camp, &mut w, now + 20);
    assert_eq!(camp.colonists[0].last_slept, now + 20);

    camp.colonists[0].asleep = false;
    camp.colonists[0].thoughts.list.clear();
    tick(&mut camp, &mut w, now + 40);
    assert!(!camp.colonists[0].thoughts.list.iter().any(|e| e.key == SLEEPLESS.key));

    camp.rt.rules.sleepless_phantoms = false;
    tick(&mut camp, &mut w, now + 40 + 4 * DAY);
    assert!(!camp.colonists[0].thoughts.list.iter().any(|e| e.key == SLEEPLESS.key));
}

#[test]
fn old_save_without_last_slept_loads_and_initializes() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.recruit(10, "Ada", 500);
    let mut val = serde_json::to_value(&camp).unwrap();
    val["colonists"][0].as_object_mut().unwrap().remove("last_slept");
    let mut loaded: Camp = serde_json::from_value(val).unwrap();
    assert_eq!(loaded.colonists[0].last_slept, 0);

    let mut w = EmptyWorld;
    let now = 5 * DAY;
    tick(&mut loaded, &mut w, now);
    assert_eq!(loaded.colonists[0].last_slept, now);
    assert!(!loaded.colonists[0].thoughts.list.iter().any(|e| e.key == SLEEPLESS.key));
}
