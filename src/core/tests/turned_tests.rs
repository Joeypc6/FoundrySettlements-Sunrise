//! KIDNAP K10: turned captives return as named raiders (`KIDNAP.md` 2.5).

use super::*;
use crate::core::body::{Kind as PartKind, Side, State as PartState};
use crate::core::body_look;
use crate::core::captivity::{self, HOURS_PER_DAY};
use crate::core::factions::FactionKind;
use crate::core::kidnap::{CaptiveState, NewsKind};
use crate::core::kinship::{self, Tie, TieKind};
use crate::core::prison::{self, Kind as PrisonKind, Order};
use crate::core::raid_fate;
use crate::core::raid_run::{self, Ending};
use crate::core::raids::{self, Culture, Start};
use crate::core::turned;

const OWNER: u128 = 0x7001;

fn setup_camp() -> (Camp, Mock) {
    let mut camp = Camp::new(OWNER, "TurnedCamp", [0, 64, 0]);
    for i in 0..4 {
        let id = camp.enlist(0xA000 + u128::from(i as u32), &format!("C{i}"), 0);
        let origin = [i * 6, 64, 0];
        camp.workplaces.push(Workplace {
            id: i as u32 + 1,
            work: Work::Build,
            tier: 1,
            origin,
            rot: 0,
            station: origin,
            upgrading: None,
            style: None,
            building: String::new(),
        });
        let _ = id;
    }
    camp.raids.beds = 6;
    let mut m = Mock { online: vec![OWNER], time: 1000, ..Mock::default() };
    m.raid.on = true;
    for (i, c) in camp.colonists.iter().enumerate() {
        m.pos.insert(c.id, [f64::from(i as i32 * 3), 64.0, 0.5]);
    }
    (camp, m)
}

fn take_and_turn(camp: &mut Camp, m: &mut Mock, id: ColonistId, faction: u8, age_hours: u32) -> u32 {
    let now = m.time;
    captivity::take_colonist(camp, m, id, faction, now).unwrap();
    let name = camp.kidnapped.last().unwrap().info.name.clone();
    captivity::set_fate(camp, m, &name, "turn", now).unwrap();
    if age_hours > 0 {
        captivity::age_record(camp, &name, age_hours, 42, now).unwrap();
    }
    id.0
}

fn has_thought(camp: &Camp, id: ColonistId, key: &str, now: u64) -> bool {
    camp.index(id).is_some_and(|i| camp.colonists[i].thoughts.list.iter().any(|t| t.key == key && t.until > now))
}

#[test]
fn replaces_one_unit() {
    // Baseline raid without a turned captive.
    let (mut base_camp, mut base_m) = setup_camp();
    assert_eq!(raids::start(&mut base_camp, &mut base_m, true, Some(Culture::Barbarian), Some(6)), Start::Started);
    let baseline_total = base_camp.raids.active.as_ref().unwrap().initial;
    assert!(baseline_total >= 1);

    // With a turned barbarian captive aged only 47h: not eligible yet.
    let (mut camp, mut m) = setup_camp();
    let target = camp.colonists[0].id;
    let rec_id = take_and_turn(&mut camp, &mut m, target, FactionKind::Barbarians.slot(), 47);
    assert_eq!(turned::pick_for_raid(&camp, FactionKind::Barbarians.slot()), None);
    assert_eq!(raids::start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(6)), Start::Started);
    assert!(m.raid.turned_spawns.is_empty());
    raid_run::end(&mut camp, &mut m, Ending::Defeated);

    // At 48h: wrong faction (Pirates) does not pick them.
    captivity::age_record(&mut camp, "C0", 1, 42, m.time).unwrap();
    assert_eq!(turned::pick_for_raid(&camp, FactionKind::Pirates.slot()), None);
    assert_eq!(turned::pick_for_raid(&camp, FactionKind::Barbarians.slot()), Some(rec_id));

    // Barbarian raid replaces exactly one horde unit (raid is not bigger).
    m.raid.turned_spawns.clear();
    assert_eq!(raids::start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(6)), Start::Started);
    let raid = camp.raids.active.as_ref().unwrap();
    assert_eq!(raid.initial, baseline_total, "turned captive replaces one unit without growing the raid");
    let turned_members: Vec<_> = raid
        .points
        .iter()
        .flat_map(|p| &p.members)
        .filter(|mem| mem.kind == turned::ENTITY)
        .collect();
    assert_eq!(turned_members.len(), 1);
    assert_eq!(turned_members[0].turned_record, Some(rec_id));
    assert_eq!(m.raid.turned_spawns.len(), 1);
}

#[test]
fn same_name_and_body() {
    let (mut camp, mut m) = setup_camp();
    let target = camp.colonists[0].id;
    let orig_look = camp.colonists[0].look_id();
    camp.colonists[0].name = "Aldric".into();
    // Give Aldric a missing left arm and higher Hunt than Guard skill (ranged).
    for part in &mut camp.colonists[0].body.parts {
        if part.kind == PartKind::Arm && part.side == Side::Left {
            part.state = PartState::Missing;
        }
    }
    let want_limbs = body_look::encode(&body_look::limb_states(&camp.colonists[0].body));
    assert!(!body_look::decode(&want_limbs).is_natural(), "missing arm must show in body_look");
    camp.colonists[0].set_skill(Work::Hunt, 8);
    camp.colonists[0].set_skill(Work::Guard, 2);

    take_and_turn(&mut camp, &mut m, target, FactionKind::Barbarians.slot(), 48);
    assert_eq!(raids::start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(5)), Start::Started);

    assert_eq!(m.raid.turned_spawns.len(), 1);
    let ts = &m.raid.turned_spawns[0];
    assert_eq!(ts.name, "Aldric");
    assert_eq!(ts.look, orig_look);
    assert_eq!(ts.limbs, want_limbs);
    assert!(ts.ranged, "best combat skill is hunting -> ranged");

    // Body capacities scale move speed and damage.
    let full = turned::stats(Culture::Barbarian, 100, 1.0, false, 1.0, 1.0);
    let maimed = turned::stats(Culture::Barbarian, 100, 1.0, false, 0.5, 0.5);
    assert!(maimed.speed < full.speed);
    assert!(maimed.damage < full.damage);
}

#[test]
fn capture_keeps_id() {
    assert_eq!(prison::Kind::of_entity(turned::ENTITY), Some(PrisonKind::Raider));

    let (mut camp, mut m) = setup_camp();
    let target = camp.colonists[0].id;
    let lover = camp.colonists[1].id;
    let orig_look = camp.colonists[0].look_id();
    camp.colonists[0].name = "Bram".into();
    camp.colonists[0].set_skill(Work::Smith, 8);
    camp.colonists[0].bonds.colonists.insert(lover.0, 65);
    camp.colonists[1].bonds.colonists.insert(target.0, 65);
    camp.kin.push(Tie { a: target, b: lover, kind: TieKind::Lover });
    for part in &mut camp.colonists[0].body.parts {
        if part.kind == PartKind::Arm && part.side == Side::Right {
            part.state = PartState::Missing;
        }
    }

    let rec_id = take_and_turn(&mut camp, &mut m, target, FactionKind::Barbarians.slot(), 48);
    // Spot them first so the colony has turned thoughts.
    turned::on_spotted(&mut camp, rec_id, m.time);
    assert!(has_thought(&camp, lover, "turned_lover", m.time));

    // Capture the downed turned raider into a prison cot.
    let cot = [10, 64, 10];
    let captured_id = turned::on_captured(&mut camp, rec_id, cot, m.time + 100).expect("captured");
    assert_eq!(captured_id, target, "prisoner keeps the original ColonistId");
    assert!(camp.kidnapped.is_empty(), "captive record closes on capture");
    assert!(!has_thought(&camp, lover, "turned_lover", m.time + 100), "turned thoughts removed");

    let idx = camp.index(target).expect("back in camp as prisoner");
    assert!(camp.colonists[idx].prisoner.is_some());
    assert!(camp.colonists[idx].prisoner.as_ref().unwrap().was_turned_captive);
    assert_eq!(camp.colonists[idx].name, "Bram");
    assert_eq!(camp.colonists[idx].skill(Work::Smith), 8);
    assert_eq!(camp.colonists[idx].bonds.colonists.get(&lover.0), Some(&65));
    assert_eq!(camp.colonists[idx].look_uuid, Some(orig_look));
    assert_eq!(kinship::relation(&camp.kin, lover, target), Some(kinship::Relation::Lover));
    assert!(camp.colonists[idx].body.parts.iter().any(|p| p.kind == PartKind::Arm && p.side == Side::Right && p.state == PartState::Missing));

    // Recruit them back via the warden's recruit order -> 4.2 thoughts without RESCUED.
    camp.colonists[idx].uuid = 0xBEEF;
    m.pos.insert(target, [10.5, 64.0, 10.5]);
    {
        let p = camp.colonists[idx].prisoner.as_mut().unwrap();
        p.order = Order::Recruit;
        p.resistance = 0.0;
        p.mood = 100;
    }
    // Tick jail until recruit roll succeeds (mood 100 -> very high chance).
    let mut recruited = false;
    for step in 1..=40 {
        let now = m.time + 200 + step * 20;
        m.time = now;
        camp.jail_tick(&mut m, now, 20);
        let tidx = camp.index(target).unwrap();
        if camp.colonists[tidx].prisoner.is_none() {
            recruited = true;
            break;
        }
        // Reset resistance if roll refused so we retry cleanly.
        if let Some(p) = camp.colonists[tidx].prisoner.as_mut() {
            p.resistance = 0.0;
            p.mood = 100;
        }
    }
    assert!(recruited, "turned captive prisoner recruited back");
    assert!(has_thought(&camp, lover, "home_lover", m.time), "lover gets 4.2 home_lover thought");
    assert!(!has_thought(&camp, target, "rescued", m.time), "recruited turned captive does not get RESCUED");
    assert_eq!(kinship::relation(&camp.kin, lover, target), Some(kinship::Relation::Lover));
}

#[test]
fn three_raids_then_closed() {
    let (mut camp, mut m) = setup_camp();
    let target = camp.colonists[0].id;
    let rec_id = take_and_turn(&mut camp, &mut m, target, FactionKind::Barbarians.slot(), 48);

    // Raids 1 and 2 end: stays Turned with incremented raid count.
    for expected in 1..=2u8 {
        assert_eq!(raids::start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(5)), Start::Started);
        raid_run::end(&mut camp, &mut m, Ending::Defeated);
        assert_eq!(camp.kidnapped.len(), 1);
        assert_eq!(camp.kidnapped[0].state, CaptiveState::Turned { raids: expected });
    }

    // Raid 3 ends: record closes and moves to camp.past.
    assert_eq!(raids::start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(5)), Start::Started);
    raid_run::end(&mut camp, &mut m, Ending::Defeated);
    assert!(camp.kidnapped.is_empty(), "record closes after 3 raids");
    assert_eq!(camp.past.len(), 1);
    assert_eq!(camp.past[0].id, rec_id);

    // Also verify 40 captive days closes via social_pass.
    let (mut camp2, mut m2) = setup_camp();
    let t2 = camp2.colonists[0].id;
    let r2 = take_and_turn(&mut camp2, &mut m2, t2, FactionKind::Barbarians.slot(), turned::MAX_DAYS * HOURS_PER_DAY);
    let now2 = m2.time + 200;
    captivity::social_pass(&mut camp2, &mut m2, now2);
    assert!(camp2.kidnapped.is_empty(), "record closes after 40 captive days");
    assert!(camp2.past.iter().any(|p| p.id == r2));
}

#[test]
fn first_sight_and_killed_in_raid() {
    let (mut camp, mut m) = setup_camp();
    let target = camp.colonists[0].id;
    let observer = camp.colonists[1].id;
    camp.colonists[0].name = "Cora".into();
    let rec_id = take_and_turn(&mut camp, &mut m, target, FactionKind::Barbarians.slot(), 48);

    assert_eq!(raids::start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(5)), Start::Started);
    let turned_uuid = camp
        .raids
        .active
        .as_ref()
        .unwrap()
        .points
        .iter()
        .flat_map(|p| &p.members)
        .find(|mem| mem.turned_record == Some(rec_id))
        .unwrap()
        .uuid;

    // Far away (> 24 blocks): not spotted yet.
    m.raid.raiders.get_mut(&turned_uuid).unwrap().1 = [100.0, 64.0, 0.0];
    turned::check_sight(&mut camp, &m, m.time);
    assert_ne!(camp.kidnapped[0].news.what, NewsKind::Joined);

    // Within 24 blocks of observer: spotted once, sets news = Joined, turned thought, announcement.
    m.raid.raiders.get_mut(&turned_uuid).unwrap().1 = [10.0, 64.0, 0.5];
    camp.rt.jail.notes.clear();
    turned::check_sight(&mut camp, &m, m.time);
    assert_eq!(camp.kidnapped[0].news.what, NewsKind::Joined);
    assert!(has_thought(&camp, observer, "turned_colonist", m.time));
    assert!(camp.rt.jail.notes.iter().any(|n| n.key == "message.foundry_settlements.turned_raider_spotted"));
    // Second check is idempotent.
    let note_count = camp.rt.jail.notes.len();
    turned::check_sight(&mut camp, &m, m.time + 20);
    assert_eq!(camp.rt.jail.notes.len(), note_count);

    // Killed in raid: corpse with their name, memorial, mourning, record closed.
    let memorials_before = camp.memorials.len();
    assert!(raid_fate::died(&mut camp, turned_uuid, turned::ENTITY, Some([10.0, 64.0, 0.5]), m.time + 40));
    assert!(camp.kidnapped.is_empty());
    assert!(camp.corpses.iter().any(|c| c.name == "Cora"));
    assert_eq!(camp.memorials.len(), memorials_before + 1);
    assert_eq!(camp.memorials.last().unwrap().name, "Cora");
    assert!(camp.past.iter().any(|p| p.id == rec_id && p.news == NewsKind::Dead));
}
