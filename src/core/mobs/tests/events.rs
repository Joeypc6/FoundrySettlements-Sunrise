use crate::core::animals::mobrules::{Behaviour, Group, MobRule};
use crate::core::camp::Camp;
use crate::core::chronicle::What;
use crate::core::event_registry::EventRegistry;
use crate::core::mobs::events::{
    self, DAY, EVENT_SIZE_MAX, EVENT_SIZE_MIN, EventMobAction, MAD_DURATION, MIGRATION_MAX, MIGRATION_MIN, MIN_DAY_TICKS,
    SNIFFER_DURATION, SNIFFER_LEAVE_GRACE,
};
use crate::core::mobs::traits::pick_event_kind;
use crate::core::mobs::{ActiveEventMob, MobEventClock, MobEventKind, Settings};
use crate::core::raids::Active;
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Vec3, World};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct EventWorld {
    night: bool,
    peaceful: bool,
}

impl World for EventWorld {
    fn time(&self) -> u64 { 0 }
    fn is_night(&self) -> bool { self.night }
    fn peaceful(&self) -> bool { self.peaceful }
    fn colonist_pos(&self, _: ColonistId) -> Option<Vec3> { Some([0.0, 64.0, 0.0]) }
    fn walk_to(&mut self, _: ColonistId, _: Pos, _: f64) {}
    fn stop(&mut self, _: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if p[1] < 64 { BlockView::Block { id: "minecraft:grass_block".into(), mature: false } } else { BlockView::Air }
    }
    fn container(&self, _: Pos) -> Option<Counts> { None }
    fn cargo(&self, _: ColonistId) -> Counts { Counts::new() }
    fn take(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { Ok(0) }
    fn put(&mut self, _: ColonistId, _: Pos, _: Face, _: &str, _: u32) -> Result<u32, Reason> { Ok(0) }
    fn place(&mut self, _: ColonistId, _: Pos, _: &str, _: Option<f32>, _: &[(String, String)]) -> Result<(), Reason> { Ok(()) }
    fn harvest(&mut self, _: ColonistId, _: Pos) -> Result<(), Reason> { Ok(()) }
    fn use_on(&mut self, _: ColonistId, _: Pos, _: &str) -> Result<(), Reason> { Ok(()) }
    fn eat(&mut self, _: ColonistId, _: &str) -> Result<u32, Reason> { Ok(0) }
    fn sleep(&mut self, _: ColonistId, _: Option<Pos>) -> Result<(), Reason> { Ok(()) }
}

#[test]
fn event_size_clamps_half_raid_amount() {
    assert_eq!(events::event_size(0), EVENT_SIZE_MIN);
    assert_eq!(events::event_size(5), EVENT_SIZE_MIN);
    assert_eq!(events::event_size(6), 3);
    assert_eq!(events::event_size(14), 7);
    assert_eq!(events::event_size(40), EVENT_SIZE_MAX);
    assert_eq!(events::event_size(100), EVENT_SIZE_MAX);

    let camp = Camp::new(1, "Test", [0, 64, 0]);
    let w = EventWorld::default();
    let amt = events::camp_raid_amount(&camp, &w, 42);
    assert!(amt >= 1);
    assert!((EVENT_SIZE_MIN..=EVENT_SIZE_MAX).contains(&events::event_size(amt)));
}

fn pick(s: &Settings, night: bool, peaceful: bool, seed: u64) -> Option<MobEventKind> {
    events::pick_event(&EventRegistry::shipped(), s, night, peaceful, seed, |_| true)
}

#[test]
fn switches_night_only_undead_and_peaceful_filter() {
    let mut s = Settings::default();
    s.mob_events = false;
    assert_eq!(pick(&s, true, false, 1), None);

    s.mob_events = true;
    let day_picks: BTreeSet<MobEventKind> = (0..200).filter_map(|seed| pick(&s, false, false, seed)).collect();
    assert!(!day_picks.contains(&MobEventKind::Undead));
    assert!(day_picks.contains(&MobEventKind::Rampage));
    assert!(day_picks.contains(&MobEventKind::Insanity));
    assert!(day_picks.contains(&MobEventKind::Migration));
    assert!(day_picks.contains(&MobEventKind::Sniffer));

    let night_picks: BTreeSet<MobEventKind> = (0..200).filter_map(|seed| pick(&s, true, false, seed)).collect();
    assert!(night_picks.contains(&MobEventKind::Undead));

    let peaceful_picks: BTreeSet<MobEventKind> = (0..200).filter_map(|seed| pick(&s, true, true, seed)).collect();
    assert_eq!(peaceful_picks, BTreeSet::from([MobEventKind::Migration, MobEventKind::Sniffer]));

    s.event_rampage = false;
    s.event_insanity = false;
    s.event_migration = false;
    s.event_sniffer = false;
    assert_eq!(pick(&s, false, false, 7), None);
    assert_eq!(pick(&s, true, false, 7), Some(MobEventKind::Undead));
    s.event_undead = false;
    assert_eq!(pick(&s, true, false, 7), None);
}

#[test]
fn mob_event_files_set_the_weights_and_an_override_turns_a_kind_off() {
    let shipped = EventRegistry::shipped();
    let weights: BTreeMap<&str, f64> = shipped.all().filter_map(|d| d.mob_kind().map(|k| (k.key(), d.weight))).collect();
    assert_eq!(weights, BTreeMap::from([("rampage", 3.0), ("insanity", 2.0), ("migration", 3.0), ("sniffer", 1.0), ("undead", 2.0)]));

    let mut reg = EventRegistry::shipped();
    reg.load_json("foundry_settlements:migration", r#"{"category":"neutral","weight":0.0,"effects":[{"type":"mob_event","kind":"migration"}]}"#).unwrap();
    let s = Settings::default();
    let picks: BTreeSet<MobEventKind> = (0..200).filter_map(|seed| events::pick_event(&reg, &s, true, true, seed, |_| true)).collect();
    assert_eq!(picks, BTreeSet::from([MobEventKind::Sniffer]));
}

#[test]
fn the_random_event_schedule_never_takes_a_mob_event() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.recruit(1, "Ann", 0).unwrap(); // a threat needs someone to threaten
    let reg = EventRegistry::shipped();
    let mob: Vec<_> = reg.all().filter(|d| d.mob_kind().is_some()).collect();
    assert_eq!(mob.len(), 5);
    for def in mob {
        assert!(!camp.event_def_ok(def, MIN_DAY_TICKS), "{} would fire from both schedules", def.id);
        assert!(camp.event_conditions_ok(def, MIN_DAY_TICKS), "{} can never fire", def.id);
    }
}

#[test]
fn a_mob_event_fired_by_id_is_booked_once_for_the_mob_pass() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let mut w = EventWorld::default();
    camp.fire_event_by_id(&mut w, MIN_DAY_TICKS, "sniffer", None).unwrap();
    assert_eq!(camp.mob_events.forced, Some(MobEventKind::Sniffer));
    events::tick(&mut camp, &mut w, MIN_DAY_TICKS);
    assert_eq!((camp.mob_events.forced, camp.mob_events.pending), (None, Some(MobEventKind::Sniffer)));

    camp.mob_events.pending = None;
    camp.rt.rules.event_sniffer = false;
    assert!(camp.fire_event_by_id(&mut w, MIN_DAY_TICKS, "sniffer", None).is_err());
    assert!(camp.fire_event_by_id(&mut w, MIN_DAY_TICKS, "undead", None).is_err(), "undead by day");
    assert_eq!(camp.mob_events.forced, None);
}

#[test]
fn a_due_pick_on_day_one_still_obeys_the_switches() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.recruit(1, "Ann", 0).unwrap();
    let mut w = EventWorld { night: false, peaceful: false };
    camp.rt.rules.event_rampage = false;
    camp.rt.rules.event_insanity = false;
    camp.rt.rules.event_sniffer = false;
    camp.rt.rules.event_undead = false;
    events::tick(&mut camp, &mut w, 100);
    camp.mob_events.pending = None;
    camp.mob_events.due = true;
    events::tick(&mut camp, &mut w, 100);
    assert_eq!((camp.mob_events.due, camp.mob_events.pending), (false, Some(MobEventKind::Migration)));

    camp.mob_events.pending = None;
    camp.rt.rules.event_migration = false;
    camp.mob_events.due = true;
    events::tick(&mut camp, &mut w, 100);
    assert_eq!((camp.mob_events.due, camp.mob_events.pending), (false, None));
}

#[test]
fn switched_off_herds_and_undead_nights_are_never_scheduled_or_forced() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.recruit(1, "Ann", 0).unwrap(); // a threat needs someone to threaten
    let mut w = EventWorld { night: true, peaceful: false };
    camp.rt.rules.event_migration = false;
    camp.rt.rules.event_undead = false;
    for kind in [MobEventKind::Migration, MobEventKind::Undead] {
        camp.mob_events.forced = Some(kind);
        events::tick(&mut camp, &mut w, MIN_DAY_TICKS);
        assert_eq!((camp.mob_events.forced, camp.mob_events.pending), (None, None));
    }
    let mut seen = BTreeSet::new();
    for n in 0..200 {
        camp.mob_events.count = n;
        camp.mob_events.next_at = MIN_DAY_TICKS;
        events::tick(&mut camp, &mut w, MIN_DAY_TICKS);
        seen.extend(camp.mob_events.pending.take());
    }
    assert!(seen.contains(&MobEventKind::Rampage));
    assert!(!seen.contains(&MobEventKind::Migration) && !seen.contains(&MobEventKind::Undead), "{seen:?}");
}

#[test]
fn an_unloaded_herd_is_remembered_until_it_can_move_on() {
    let until = 10 * DAY;
    assert!(events::keep_unloaded(until + 5 * DAY, until));
    assert_eq!(events::migrant_action(until + 5 * DAY, until, [0, 64, 0], [-80, 64, 0], false, false), EventMobAction::Discard);
    assert!(!events::keep_unloaded(until + 30 * DAY, until));
}

#[test]
fn spawn_off_and_harmless_species_are_skipped() {
    let mut spawn_off = MobRule::default();
    spawn_off.spawn.insert(Group::Event, false);
    let harmless = MobRule { behaviour: Some(Behaviour::Harmless), spawn: BTreeMap::new() };

    let rampage = events::rampage_candidates(false, false, true);
    let picked = pick_event_kind(
        &rampage,
        |k| match k {
            "minecraft:wolf" => (Some(spawn_off.clone()), None),
            "minecraft:hoglin" => (Some(harmless.clone()), None),
            _ => (None, None),
        },
        true,
        3,
    );
    assert_eq!(picked, Some("minecraft:polar_bear"));

    let migrants = events::migration_candidates(true, false, false);
    let picked = pick_event_kind(
        &migrants,
        |k| if k == "minecraft:goat" { (Some(spawn_off.clone()), None) } else { (None, None) },
        false,
        0,
    );
    assert_eq!(picked, Some("minecraft:llama"));
}

#[test]
fn schedule_respects_day_six_floor_and_fifty_percent_window() {
    for seed in 0..64 {
        let d = events::next_delay(8, seed);
        assert!((4 * DAY..=12 * DAY).contains(&d), "delay {d} outside 8 +/- 50% days");
    }
    assert!(events::schedule_next(0, 1, 1) >= MIN_DAY_TICKS);

    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let mut w = EventWorld::default();
    events::tick(&mut camp, &mut w, 100);
    assert!(camp.mob_events.next_at >= MIN_DAY_TICKS);
    assert_eq!(camp.mob_events.pending, None);

    camp.mob_events.next_at = 1_000;
    events::tick(&mut camp, &mut w, MIN_DAY_TICKS - 1);
    assert_eq!(camp.mob_events.pending, None);

    events::tick(&mut camp, &mut w, MIN_DAY_TICKS);
    assert!(camp.mob_events.pending.is_some());
}

#[test]
fn nothing_fires_during_an_active_raid() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let mut w = EventWorld::default();
    camp.raids.active = Some(Active::default());
    camp.mob_events.next_at = MIN_DAY_TICKS;
    camp.mob_events.forced = Some(MobEventKind::Rampage);
    events::tick(&mut camp, &mut w, MIN_DAY_TICKS + 100);
    assert_eq!(camp.mob_events.pending, None);
    assert_eq!(camp.mob_events.forced, Some(MobEventKind::Rampage));

    camp.raids.active = None;
    events::tick(&mut camp, &mut w, MIN_DAY_TICKS + 120);
    assert_eq!(camp.mob_events.pending, Some(MobEventKind::Rampage));
    assert_eq!(camp.mob_events.forced, None);
}

#[test]
fn save_round_trip_and_old_save_compatibility() {
    let old_json = r#"{"next_at":150000,"count":2,"last":{"rampage":120000}}"#;
    let decoded_old: MobEventClock = serde_json::from_str(old_json).unwrap();
    assert_eq!(decoded_old.next_at, 150_000);
    assert_eq!(decoded_old.count, 2);
    assert_eq!(decoded_old.pending, None);
    assert!(decoded_old.active.is_empty());

    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    camp.mob_events.next_at = 200_000;
    camp.mob_events.pending = Some(MobEventKind::Sniffer);
    events::track_mob(
        &mut camp,
        ActiveEventMob {
            uuid: 0xDEAD_BEEF,
            kind: MobEventKind::Migration,
            started: 120_000,
            until: 168_000,
            dest: Some([64, 64, -64]),
            saw_night: false,
        },
    );
    let saved = serde_json::to_string(&camp).unwrap();
    let loaded: Camp = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.mob_events, camp.mob_events);
}

#[test]
fn mad_animals_calm_and_insanity_pack_roll_works() {
    assert!(!events::should_calm_mad(100, 100 + MAD_DURATION, false, false, false));
    assert!(events::should_calm_mad(100 + MAD_DURATION, 100 + MAD_DURATION, false, false, false));
    assert!(events::should_calm_mad(200, 100 + MAD_DURATION, true, false, false));
    assert!(events::should_calm_mad(200, 100 + MAD_DURATION, false, true, false));
    assert!(events::should_calm_mad(200, 100 + MAD_DURATION, false, false, true));

    let hits = (0..1000).filter(|&s| events::insanity_pack_roll(s)).count();
    assert!((300..=500).contains(&hits), "expected ~40% pack rolls, got {hits}/1000");
}

#[test]
fn migrants_leave_at_far_edge_and_tamed_or_penned_stay() {
    for seed in 0..64 {
        let n = events::migration_count(seed);
        assert!((MIGRATION_MIN..=MIGRATION_MAX).contains(&n));
    }
    let far = events::far_edge([0, 64, 0], [40, 64, 0], 4);
    assert!(far[0] < -40);

    assert_eq!(events::migrant_action(100, 50_000, [0, 64, 0], [-80, 64, 0], false, false), EventMobAction::Walk([-80, 64, 0]));
    assert_eq!(events::migrant_action(100, 50_000, [-75, 64, 0], [-80, 64, 0], false, false), EventMobAction::Discard);
    assert_eq!(events::migrant_action(50_000, 50_000, [0, 64, 0], [-80, 64, 0], false, false), EventMobAction::Discard);
    assert_eq!(events::migrant_action(100, 50_000, [-75, 64, 0], [-80, 64, 0], true, false), EventMobAction::Keep);
    assert_eq!(events::migrant_action(100, 50_000, [-75, 64, 0], [-80, 64, 0], false, true), EventMobAction::Keep);
}

#[test]
fn sniffer_wanders_two_days_then_leaves_unless_tamed() {
    let start = 10_000;
    let until = start + SNIFFER_DURATION;
    let edge = [48, 64, 0];
    assert_eq!(events::sniffer_action(start + DAY, until, [0, 64, 0], edge, false), EventMobAction::Wander);
    assert_eq!(events::sniffer_action(until, until, [0, 64, 0], edge, false), EventMobAction::Walk(edge));
    assert_eq!(events::sniffer_action(until + 100, until, [44, 64, 0], edge, false), EventMobAction::Discard);
    assert_eq!(events::sniffer_action(until + SNIFFER_LEAVE_GRACE, until, [0, 64, 0], edge, false), EventMobAction::Discard);
    assert_eq!(events::sniffer_action(until + SNIFFER_LEAVE_GRACE, until, [0, 64, 0], edge, true), EventMobAction::Keep);
}

#[test]
fn undead_night_kinds_and_dawn_cleanup() {
    assert_eq!(events::undead_kind(false, false), "minecraft:skeleton");
    assert_eq!(events::undead_kind(true, false), "minecraft:stray");
    assert_eq!(events::undead_kind(false, true), "minecraft:bogged");
    assert_eq!(events::undead_kind(true, true), "minecraft:bogged");

    assert!(crate::core::mobs::undead_night::can_start(18_000));
    assert!(!crate::core::mobs::undead_night::can_start(1_000));
    assert!(!crate::core::mobs::undead_night::can_start(12_000));

    assert!(!events::should_discard_undead(18_000, true, false));
    assert!(events::should_discard_undead(1_000, true, false));
    assert!(!events::should_discard_undead(1_000, false, false));
    assert!(events::should_discard_undead(1_000, false, true));
}

#[test]
fn record_fired_status_and_parrot_threat_notice() {
    let mut camp = Camp::new(1, "Test", [0, 64, 0]);
    let settings = Settings::default();
    let now = MIN_DAY_TICKS + 12_500;
    camp.mob_events.next_at = now + 2_000;
    assert!(events::threat_due_tonight(&camp, now));

    events::record_fired(&mut camp, MobEventKind::Rampage, now, "5 wolf", &settings);
    assert_eq!(camp.mob_events.count, 1);
    assert_eq!(camp.mob_events.last.get("rampage"), Some(&now));
    assert!(camp.mob_events.next_at > now);
    assert_eq!(camp.chronicle.last().map(|e| e.what), Some(What::MobEvent(MobEventKind::Rampage)));

    let lines = events::status(&camp, now);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].key, "message.foundry_settlements.mobs_status_next");
}
