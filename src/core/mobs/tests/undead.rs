use crate::core::camp::Camp;
use crate::core::corpses::{self, Gear, Origin};
use crate::core::mobs::risen::{can_rise, candidates, put_back, restore, risen_kind, take_worn, tick, RisenPhase, RisenRecord};
use crate::core::mobs::SAW_RISEN_FRIEND;
use crate::core::temperature::{Climate, Dim};
use crate::core::{BlockView, ColonistId, Counts, Face, Pos, Reason, Slot, Vec3, World};

struct Night {
    time: u64,
    /// How far slept-through nights put the day clock ahead of the world's age.
    slept: u64,
    peaceful: bool,
    biome_t: f32,
    water: Vec<Pos>,
    cleared: Vec<Pos>,
}

impl Night {
    fn at(day_time: u64) -> Night {
        Night { time: 3 * 24_000 + day_time, slept: 0, peaceful: false, biome_t: 0.8, water: Vec::new(), cleared: Vec::new() }
    }
}

impl World for Night {
    fn time(&self) -> u64 { self.time }
    fn day_time(&self) -> u64 { (self.time + self.slept) % 24_000 }
    fn day_clock(&self) -> u64 { self.time + self.slept }
    fn is_night(&self) -> bool { false }
    fn peaceful(&self) -> bool { self.peaceful }
    fn is_water(&self, p: Pos) -> bool { self.water.contains(&p) }
    fn climate_at(&self, _p: Pos) -> Option<Climate> {
        Some(Climate { biome_t: self.biome_t, frozen: false, raining: false, day_time: self.time % 24_000, dim: Dim::Overworld, y: 64, season_c: 0.0 })
    }
    fn colonist_pos(&self, _c: ColonistId) -> Option<Vec3> { None }
    fn walk_to(&mut self, _c: ColonistId, _target: Pos, _speed: f64) {}
    fn stop(&mut self, _c: ColonistId) {}
    fn block(&self, p: Pos) -> BlockView {
        if self.cleared.contains(&p) { BlockView::Air } else { BlockView::Block { id: corpses::BLOCK.into(), mature: false } }
    }
    fn clear_block(&mut self, pos: Pos, _id: &str) -> Result<(), Reason> {
        self.cleared.push(pos);
        Ok(())
    }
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

fn run(camp: &mut Camp, w: &mut Night, plus: u64) {
    let now = w.time + plus;
    tick(camp, w, now);
}

fn camp_with_bodies(n: usize) -> Camp {
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.rt.rules.undead_rise = true;
    camp.rt.rules.undead_rise_percent = 100;
    camp.rt.rules.undead_rise_after_hours = 0;
    camp.rt.rules.undead_rise_cap = 4;
    for i in 0..n {
        camp.add_corpse(format!("Body{i}"), Origin::Colonist, true, None, [i as i32, 64, 0], 0);
        camp.corpses[i].placed = true;
    }
    camp
}

#[test]
fn only_old_unheld_human_bodies_in_warm_places_rise() {
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.add_corpse("Ada".into(), Origin::Colonist, true, None, [1, 64, 0], 100);
    let body = &mut camp.corpses[0];
    body.placed = true;
    assert!(!can_rise(body, 24_099, 10.0, 24));
    assert!(can_rise(body, 24_100, 10.0, 24));
    assert!(!can_rise(body, 24_100, 0.0, 24));
    body.human = false;
    assert!(!can_rise(body, 24_100, 10.0, 24));
    body.human = true;
    body.risen = true;
    assert!(!can_rise(body, 24_100, 10.0, 24));
    body.risen = false;
    body.held_by = Some(1);
    assert!(!can_rise(body, 24_100, 10.0, 24));
}

#[test]
fn risen_record_round_trips_the_original_body_and_gear_key() {
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.add_corpse("Ada".into(), Origin::Colonist, true, None, [1, 64, 0], 100);
    let mut corpse = camp.corpses.remove(0);
    corpse.gear_key = 123;
    corpse.person = Some(42);
    let record = RisenRecord { camp_owner: 1, entity: 2, corpse, phase: RisenPhase::Active };
    let encoded = serde_json::to_string(&record).unwrap();
    let decoded: RisenRecord = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, record);
    let restored = restore(decoded.corpse, [2, 64, 0]);
    assert_eq!((restored.person, restored.gear_key), (Some(42), 123));
    assert!(restored.risen);
}

#[test]
fn recovery_and_death_are_exclusive_and_survive_reload() {
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.add_corpse("Ada".into(), Origin::Colonist, true, None, [1, 64, 0], 100);
    let mut corpse = camp.corpses.remove(0);
    corpse.person = Some(42);
    corpse.gear_key = 123;
    let id = corpse.id;
    let mut record = RisenRecord { camp_owner: 1, entity: 2, corpse, phase: RisenPhase::Active };
    assert!(record.begin_recovery());
    assert!(!record.begin_death());
    let mut record: RisenRecord = serde_json::from_str(&serde_json::to_string(&record).unwrap()).unwrap();
    assert_eq!(record.phase, RisenPhase::Recovering);
    assert!(!record.begin_recovery());
    let record = record.finish_death([2, 64, 0]).unwrap_err();
    let corpse = record.finish_recovery([2, 64, 0]).unwrap();
    assert_eq!((corpse.id, corpse.person, corpse.gear_key), (id, Some(42), 123));
    assert!(corpse.risen);

    let mut record = RisenRecord { camp_owner: 1, entity: 3, corpse, phase: RisenPhase::Active };
    assert!(record.begin_death());
    let record: RisenRecord = serde_json::from_str(&serde_json::to_string(&record).unwrap()).unwrap();
    let corpse = record.finish_death([3, 64, 0]).unwrap();
    assert_eq!((corpse.id, corpse.person, corpse.gear_key), (id, Some(42), 0));
    assert!(corpse.gear.is_empty() && corpse.apparel.is_empty() && corpse.risen);
}

#[test]
fn legacy_record_defaults_to_active() {
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.add_corpse("Ada".into(), Origin::Colonist, true, None, [1, 64, 0], 100);
    let record = RisenRecord { camp_owner: 1, entity: 2, corpse: camp.corpses.remove(0), phase: RisenPhase::Active };
    let mut value = serde_json::to_value(&record).unwrap();
    value.as_object_mut().unwrap().remove("phase");
    assert_eq!(serde_json::from_value::<RisenRecord>(value).unwrap(), record);
}

#[test]
fn kind_prioritizes_water_and_restoration_retains_identity_and_gear_key() {
    assert_eq!(risen_kind(true, true), "minecraft:drowned");
    assert_eq!(risen_kind(false, true), "minecraft:husk");
    assert_eq!(risen_kind(false, false), "minecraft:zombie");
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    camp.add_corpse("Ada".into(), Origin::Colonist, true, Some(2), [1, 64, 0], 100);
    let mut body = camp.corpses.remove(0);
    body.person = Some(42);
    body.gear_key = 123;
    let body = restore(body, [3, 64, 0]);
    assert_eq!((body.name.as_str(), body.person, body.faction, body.gear_key), ("Ada", Some(42), Some(2), 123));
    assert!(body.risen);
    assert!(!can_rise(&body, 100_000, 20.0, 0));
}

#[test]
fn night_roll_picks_warm_human_bodies_up_to_the_cap_once_per_night() {
    let mut camp = camp_with_bodies(6);
    let mut w = Night::at(14_000);
    run(&mut camp, &mut w, 0);
    assert_eq!(camp.rt.rising.len(), 4);
    assert!(camp.rt.rising.iter().all(|r| r.kind == "minecraft:zombie"));
    let first: Vec<u32> = camp.rt.rising.iter().map(|r| r.corpse).collect();
    assert_eq!(first, vec![1, 2, 3, 4]);
    camp.rt.rising.clear();
    run(&mut camp, &mut w, 20);
    assert!(camp.rt.rising.is_empty(), "the night was rolled already");
    let mut next = Night::at(14_000);
    next.time += 24_000;
    run(&mut camp, &mut next, 0);
    assert_eq!(camp.rt.rising.len(), 4, "the next night rolls again");
}

#[test]
fn nothing_rises_by_day_on_peaceful_switched_off_or_in_the_cold() {
    let mut day = Night::at(6_000);
    let mut camp = camp_with_bodies(2);
    run(&mut camp, &mut day, 0);
    assert!(camp.rt.rising.is_empty() && camp.rt.jail.notes.is_empty());
    let mut peaceful = Night { peaceful: true, ..Night::at(14_000) };
    run(&mut camp, &mut peaceful, 0);
    assert!(camp.rt.rising.is_empty() && candidates(&camp, peaceful.time, true).is_empty());
    camp.rt.rules.undead_rise = false;
    let mut night = Night::at(14_000);
    run(&mut camp, &mut night, 0);
    assert!(camp.rt.rising.is_empty());
    camp.rt.rules.undead_rise = true;
    let mut frozen = Night { biome_t: -0.5, ..Night::at(14_000) };
    run(&mut camp, &mut frozen, 0);
    assert!(camp.rt.rising.is_empty(), "a frozen place keeps its dead");
    camp.rt.rules.undead_rise_percent = 0;
    run(&mut camp, &mut night, 0);
    assert!(camp.rt.rising.is_empty());
}

#[test]
fn young_unplaced_held_carried_risen_and_animal_bodies_are_not_candidates() {
    let mut camp = camp_with_bodies(6);
    camp.rt.rules.undead_rise_after_hours = 24;
    camp.corpses[0].died = 40_000;
    camp.corpses[1].placed = false;
    camp.corpses[2].held_by = Some(9);
    camp.corpses[3].risen = true;
    camp.corpses[4].human = false;
    assert_eq!(candidates(&camp, 40_000 + 23_999, false), vec![6]);
    camp.rt.carried_corpse.insert(6, ColonistId(1));
    assert!(candidates(&camp, 40_000 + 23_999, false).is_empty());
}

#[test]
fn dusk_warning_counts_the_bodies_once_a_day() {
    let mut camp = camp_with_bodies(3);
    let mut dusk = Night::at(12_100);
    run(&mut camp, &mut dusk, 0);
    run(&mut camp, &mut dusk, 20);
    assert_eq!(camp.rt.jail.notes.len(), 1);
    assert!(camp.rt.rising.is_empty(), "dusk is not night");
    let mut empty = camp_with_bodies(0);
    run(&mut empty, &mut dusk, 0);
    assert!(empty.rt.jail.notes.is_empty());
}

#[test]
fn kind_follows_where_the_body_lies() {
    let mut camp = camp_with_bodies(1);
    let mut wet = Night { water: vec![[1, 64, 0]], biome_t: 2.0, ..Night::at(14_000) };
    run(&mut camp, &mut wet, 0);
    assert_eq!(camp.rt.rising[0].kind, "minecraft:drowned", "water beats the heat");
    let mut camp = camp_with_bodies(1);
    let mut desert = Night { biome_t: 2.0, ..Night::at(14_000) };
    run(&mut camp, &mut desert, 0);
    assert_eq!(camp.rt.rising[0].kind, "minecraft:husk");
}

#[test]
fn rising_takes_the_block_and_keeps_the_record_and_person_link() {
    let mut camp = camp_with_bodies(1);
    camp.set_corpse_person(camp.corpses[0].id, 42);
    let id = camp.corpses[0].id;
    let mut w = Night::at(14_000);
    assert!(camp.begin_rise(&mut w, id, 77).is_some());
    assert_eq!(w.cleared, vec![[0, 64, 0]]);
    assert!(camp.corpses.is_empty());
    assert_eq!(camp.risen.len(), 1);
    assert_eq!((camp.risen[0].entity, camp.risen[0].corpse.person, camp.risen[0].phase), (77, Some(42), RisenPhase::Active));
    assert!(camp.begin_rise(&mut w, id, 78).is_none(), "the body is gone");
    let encoded = serde_json::to_string(&camp).unwrap();
    let back: Camp = serde_json::from_str(&encoded).unwrap();
    assert_eq!(back.risen, camp.risen);
}

#[test]
fn old_camp_saves_load_without_risen_fields() {
    let camp = camp_with_bodies(1);
    let mut value = serde_json::to_value(&camp).unwrap();
    let object = value.as_object_mut().unwrap();
    for key in ["risen", "risen_warned", "risen_night"] {
        object.remove(key);
    }
    let old: Camp = serde_json::from_value(value).unwrap();
    assert!(old.risen.is_empty() && old.risen_night == 0 && old.risen_warned == 0);
}

#[test]
fn a_killed_risen_one_is_the_same_body_that_cannot_rise_again() {
    let mut camp = camp_with_bodies(1);
    let id = camp.corpses[0].id;
    camp.corpses[0].person = Some(42);
    camp.corpses[0].gear_key = 5;
    camp.corpses[0].apparel.push(crate::core::garments::Garment::new(1, crate::core::garments::GarmentKind::Shirt, crate::core::garments::Material::Cloth, crate::core::garments::Quality::Normal));
    let mut w = Night::at(14_000);
    camp.begin_rise(&mut w, id, 77);
    assert!(camp.risen_died(77, [4, 64, 4]));
    assert!(camp.risen.is_empty());
    let body = &camp.corpses[0];
    assert_eq!((body.id, body.name.as_str(), body.person, body.risen, body.placed, body.pos), (id, "Body0", Some(42), true, false, [4, 64, 4]));
    assert!(body.apparel.is_empty() && body.gear.is_empty() && body.gear_key == 0);
    assert_eq!(camp.limbo.len(), 1, "the garments wait for their items");
    camp.corpses[0].placed = true;
    assert!(candidates(&camp, 1_000_000, false).is_empty());
    assert!(!camp.risen_died(77, [4, 64, 4]), "once only");
}

#[test]
fn peaceful_turns_a_risen_one_back_into_its_body() {
    let mut camp = camp_with_bodies(1);
    let id = camp.corpses[0].id;
    camp.corpses[0].person = Some(42);
    camp.corpses[0].gear_key = 5;
    let mut w = Night::at(14_000);
    camp.begin_rise(&mut w, id, 77);
    assert!(camp.risen_recovered(77, [2, 64, 2]));
    let body = &camp.corpses[0];
    assert_eq!((body.id, body.person, body.risen, body.gear_key, body.pos), (id, Some(42), true, 5, [2, 64, 2]));
    assert!(!camp.risen_recovered(77, [2, 64, 2]));
}

#[test]
fn worn_and_held_stacks_are_conserved_across_rise_recovery_and_kill() {
    let mut camp = camp_with_bodies(1);
    let mut body = camp.corpses.remove(0);
    body.gear = vec![Gear::from_slot("minecraft:iron_helmet", Slot::Head), Gear::from_slot("minecraft:iron_sword", Slot::MainHand)];
    let mut stacks = vec![10u32, 20];
    let worn = take_worn(&mut body, &mut stacks);
    assert_eq!(worn, vec![(Slot::Head, 10), (Slot::MainHand, 20)]);
    assert!(stacks.is_empty() && body.gear.is_empty());
    put_back(&mut body, &mut stacks, vec![(Slot::Head, "minecraft:iron_helmet".into(), 10), (Slot::MainHand, "minecraft:iron_sword".into(), 20)]);
    assert_eq!(stacks, vec![10, 20]);
    assert_eq!(body.gear.iter().map(|g| (g.item.as_str(), g.slot)).collect::<Vec<_>>(), vec![("minecraft:iron_helmet", Some(Slot::Head)), ("minecraft:iron_sword", Some(Slot::MainHand))]);
    assert!(body.gear[0].tainted && body.gear[1].tainted);
}

#[test]
fn only_friends_lovers_and_kin_who_see_it_are_shaken() {
    let mut camp = Camp::new(1, "Camp", [0, 64, 0]);
    let dead = camp.enlist(1, "Ada", 0);
    let friend = camp.enlist(2, "Bo", 0);
    let stranger = camp.enlist(3, "Cy", 0);
    let far = camp.enlist(4, "Di", 0);
    for id in [friend, stranger, far] {
        camp.rt.last_pos.insert(id, [3, 64, 3]);
    }
    camp.rt.last_pos.insert(far, [60, 64, 3]);
    let i = camp.index(friend).unwrap();
    camp.colonists[i].bonds.colonists.insert(dead.0, 60);
    let i = camp.index(far).unwrap();
    camp.colonists[i].bonds.colonists.insert(dead.0, 60);
    camp.risen_seen(dead.0, [0, 64, 0], 100);
    let shaken = |camp: &Camp, id: ColonistId| camp.colonists[camp.index(id).unwrap()].thoughts.list.iter().any(|t| t.key == SAW_RISEN_FRIEND.key);
    assert!(shaken(&camp, friend));
    assert!(!shaken(&camp, stranger));
    assert!(!shaken(&camp, far));
    camp.risen_seen(dead.0, [0, 64, 0], 200);
    assert_eq!(camp.colonists[camp.index(friend).unwrap()].thoughts.list.iter().filter(|t| t.key == SAW_RISEN_FRIEND.key).count(), 1);
}

#[test]
fn night_is_read_from_the_day_clock_after_a_slept_night() {
    // The world's age says noon, the sun says midnight: they rise.
    let mut camp = camp_with_bodies(1);
    let mut w = Night { slept: 8_000, ..Night::at(6_000) };
    run(&mut camp, &mut w, 0);
    assert_eq!(camp.rt.rising.len(), 1);
    // The world's age says midnight, the sun says morning: they lie still.
    let mut camp = camp_with_bodies(1);
    let mut w = Night { slept: 9_000, ..Night::at(18_000) };
    run(&mut camp, &mut w, 0);
    assert!(camp.rt.rising.is_empty());
}

#[test]
fn a_night_after_the_clock_is_set_back_rolls_again() {
    let mut camp = camp_with_bodies(1);
    run(&mut camp, &mut Night::at(14_000), 0);
    assert_eq!(std::mem::take(&mut camp.rt.rising).len(), 1);
    run(&mut camp, &mut Night::at(14_000), 1);
    assert!(camp.rt.rising.is_empty(), "once a night");
    run(&mut camp, &mut Night::at(1_000), 2);
    run(&mut camp, &mut Night::at(14_000), 3);
    assert_eq!(camp.rt.rising.len(), 1);
}

#[test]
fn a_clock_stopped_at_night_still_rolls_once_a_day() {
    let mut camp = camp_with_bodies(1);
    // The game time goes on while the sun's clock stands.
    let mut w = Night { slept: 30_000, ..Night::at(14_000) };
    let pass = |w: &mut Night, ticks: u64| (w.time, w.slept) = (w.time + ticks, w.slept - ticks);
    run(&mut camp, &mut w, 0);
    assert_eq!(std::mem::take(&mut camp.rt.rising).len(), 1);
    pass(&mut w, 23_999);
    run(&mut camp, &mut w, 0);
    assert!(camp.rt.rising.is_empty());
    pass(&mut w, 1);
    run(&mut camp, &mut w, 0);
    assert_eq!(camp.rt.rising.len(), 1);
}

#[test]
fn a_rescue_from_peaceful_runs_every_tick() {
    assert!((0..40).all(|now| crate::core::mobs::peaceful_due(true, now, 20)));
    assert_eq!((0..40).filter(|&now| crate::core::mobs::peaceful_due(false, now, 20)).count(), 2);
}
