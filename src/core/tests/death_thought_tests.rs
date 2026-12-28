//! B-4: death, loss, witness and harvest thoughts.

use super::*;
use crate::core::death_thoughts::*;
use crate::core::events::Guest;
use crate::core::people::Trait;
use crate::core::thoughts::DAY;

fn has(camp: &Camp, i: usize, key: &str, now: u64) -> bool {
    camp.colonists[i].thoughts.list.iter().any(|t| t.key == key && t.until > now)
}

fn total(camp: &Camp, i: usize, now: u64) -> i32 {
    camp.colonists[i].thoughts.total(now, &camp.colonists[i].traits)
}

fn span_of(camp: &Camp, i: usize, key: &str) -> u64 {
    camp.colonists[i].thoughts.list.iter().find(|t| t.key == key).map(|t| t.until).unwrap()
}

#[test]
fn colonist_died_hits_all_but_psychopaths() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let dead = camp.colonists[0].id;
    camp.colonists[2].traits = vec![Trait::Psychopath];
    camp.died(dead, "minecraft:zombie", [0, 64, 0], 1000);
    assert_eq!(total(&camp, 0, 1000), -6);
    assert_eq!(span_of(&camp, 0, "colonist_died"), 1000 + 6 * DAY);
    assert_eq!(total(&camp, 1, 1000), 0);
    assert!(!has(&camp, 1, "colonist_died", 1000));
}

#[test]
fn witness_radius_and_stack() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let (dead, near, far) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id);
    camp.rt.last_pos.insert(near, [10, 64, 0]);
    camp.rt.last_pos.insert(far, [40, 64, 0]);
    camp.on_colonist_died(dead, [0, 64, 0], 100);
    let (ni, fi) = (camp.index(near).unwrap(), camp.index(far).unwrap());
    assert!(has(&camp, ni, "witnessed_ally_death", 100));
    assert!(!has(&camp, fi, "witnessed_ally_death", 100));
    assert_eq!(span_of(&camp, ni, "witnessed_ally_death"), 100 + 2 * DAY);
    // Three deaths stack at x0.75: -5, -3.75, -2.8 raw.
    camp.on_colonist_died(dead, [0, 64, 0], 100);
    camp.on_colonist_died(dead, [0, 64, 0], 100);
    let witnessed: f32 = [-5.0f32, -3.75, -2.8125].iter().sum();
    let died: f32 = [-3.0f32, -2.25, -1.6875].iter().sum();
    assert_eq!(total(&camp, ni, 100), ((witnessed + died) * 2.0).round() as i32);
}

#[test]
fn friend_and_rival() {
    let mut m = Mock::default();
    let mut camp = camp_with(4, &mut m);
    let ids: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    camp.colonists[1].bonds.colonists.insert(ids[0].0, 60);
    camp.colonists[2].bonds.colonists.insert(ids[0].0, -60);
    camp.died(ids[0], "minecraft:zombie", [0, 64, 0], 500);
    // Index shifted: the dead one left.
    let f = camp.index(ids[1]).unwrap();
    let r = camp.index(ids[2]).unwrap();
    let s = camp.index(ids[3]).unwrap();
    assert_eq!(span_of(&camp, f, "my_friend_died"), 500 + 20 * DAY);
    assert_eq!(span_of(&camp, r, "my_rival_died"), 500 + 10 * DAY);
    assert_eq!(total(&camp, f, 500), (-10.0f32 - 3.0) as i32 * 2);
    assert_eq!(total(&camp, r, 500), (10.0f32 - 3.0) as i32 * 2);
    assert_eq!(total(&camp, s, 500), -6, "a stranger gets only the colony thought");
}

#[test]
fn guest_death_traveler_thought() {
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.colonists[1].traits = vec![Trait::Psychopath];
    camp.trade.guests.push(Guest { uuid: 77, name: "Ivo".into(), ..Guest::default() });
    camp.rt.last_pos.insert(camp.colonists[0].id, [3, 64, 0]);
    assert!(camp.guest_died(77, Some([0, 64, 0]), 200));
    assert_eq!(span_of(&camp, 0, "traveler_died"), 200 + 10 * DAY);
    assert_eq!(total(&camp, 0, 200), (-12 - 3) * 2);
    assert_eq!(total(&camp, 1, 200), 0);
    assert!(!camp.guest_died(77, None, 200), "only once");
}

#[test]
fn harvest_thoughts() {
    let mut m = Mock::default();
    let mut camp = camp_with(4, &mut m);
    camp.colonists[2].traits = vec![Trait::Psychopath];
    camp.colonists[3].traits = vec![Trait::Bloodlust];
    let (victim, doctor) = (camp.colonists[0].id, camp.colonists[3].id);
    camp.factions.ensure(7, 50);
    let f = camp.factions.list.iter().find(|f| f.status != crate::core::factions::Status::Hostile).unwrap().id;
    let before = camp.factions.get(f).unwrap().goodwill;
    camp.note_harvest(Some(victim), true, Some(f), doctor, 0);
    assert_eq!(total(&camp, 0, 0), (-5 - 30) * 2);
    assert!(has(&camp, 1, "organ_harvested_colony", 0));
    assert!(!has(&camp, 2, "organ_harvested_colony", 0), "psychopath: none");
    assert!(!has(&camp, 3, "organ_harvested_colony", 0), "bloodlust: none");
    assert!(has(&camp, 3, "enjoyed_operation", 0));
    assert_eq!(total(&camp, 3, 0), 8);
    assert_eq!(camp.factions.get(f).unwrap().goodwill, before - 20.0);
    // Stacks to five at 0.75.
    for _ in 0..6 {
        camp.note_harvest(None, false, None, doctor, 0);
    }
    let n = camp.colonists[1].thoughts.list.iter().filter(|t| t.key == "organ_harvested_colony").count();
    assert_eq!(n, 5);
}

#[test]
fn banished_and_lost_and_rescued() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let ids: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    camp.colonists[1].bonds.colonists.insert(ids[0].0, 30);
    camp.colonists[2].bonds.colonists.insert(ids[0].0, -50);
    camp.on_colonist_lost(ids[0], "C0", 10);
    assert_eq!(span_of(&camp, 1, "colonist_lost"), 10 + 6 * DAY);
    assert_eq!(span_of(&camp, 1, "my_friend_lost"), 10 + 20 * DAY);
    assert_eq!(span_of(&camp, 2, "my_rival_lost"), 10 + 10 * DAY);
    assert!(!has(&camp, 0, "colonist_lost", 10));
    camp.on_colonist_rescued(ids[0], 20);
    assert_eq!(total(&camp, 0, 20), 36);
    assert_eq!(span_of(&camp, 0, "rescued"), 20 + 30 * DAY);
    camp.on_colonist_banished(30);
    assert_eq!(span_of(&camp, 1, "colonist_banished"), 30 + 6 * DAY);
}

#[test]
fn outsider_and_family_witness_defs() {
    assert_eq!((WITNESSED_OUTSIDER_DEATH.raw, WITNESSED_OUTSIDER_DEATH.span, WITNESSED_OUTSIDER_DEATH.stack_limit), (-3, DAY, 1));
    assert_eq!((WITNESSED_FAMILY_DEATH.raw, WITNESSED_FAMILY_DEATH.span, WITNESSED_FAMILY_DEATH.stack_limit), (-6, 6 * DAY, 1));
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    camp.trade.guests.push(Guest { uuid: 5, name: "Ana".into(), ..Guest::default() });
    camp.rt.last_pos.insert(camp.colonists[0].id, [1, 64, 0]);
    camp.rt.last_pos.insert(camp.colonists[1].id, [90, 64, 0]);
    camp.guest_died(5, Some([0, 64, 0]), 0);
    assert!(has(&camp, 0, "witnessed_outsider_death", 0));
    assert!(!has(&camp, 1, "witnessed_outsider_death", 0));
}

#[test]
fn every_death_route_mourns_and_prisoners_do_not() {
    // Body death through the kill path, then the entity death hook: one mourning.
    let mut m = Mock::default();
    let mut camp = camp_with(2, &mut m);
    let (a, b) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.kill_colonist(a, crate::core::body::Death::Infection, &mut m);
    assert!(camp.rt.last_pos.contains_key(&b), "positions were read at the kill");
    camp.died(a, "infection", [0, 64, 0], 50);
    assert!(has(&camp, 0, "colonist_died", 50));
    assert_eq!(camp.colonists[0].thoughts.list.iter().filter(|t| t.key == "colonist_died").count(), 1);
    // A prisoner's death mourns nobody.
    let mut camp = camp_with(2, &mut m);
    camp.colonists[0].prisoner = Some(crate::core::prison::Prisoner { id: 1, kind: crate::core::prison::Kind::Raider, resistance: 1.0, order: crate::core::prison::Order::ReduceResistance, mood: 0, food: 1.0, cot: [0, 64, 0], break_in: 1.0, since_talk: 0, faction: None, guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false });
    let p = camp.colonists[0].id;
    camp.died(p, "x", [0, 64, 0], 5);
    assert!(camp.colonists[0].thoughts.list.is_empty());
}

#[test]
fn defs_are_known_and_old_save_loads() {
    for d in DEFS {
        assert!(crate::core::thoughts::find(d.key).is_some(), "{}", d.key);
    }
    let old: crate::core::thoughts::ThoughtBook = serde_json::from_str("{}").unwrap();
    assert!(old.list.is_empty());
}

/// B-4 callers: a downed colonist carried to a bed is "Rescued" (the patient, not the carrier).
#[test]
fn carrying_a_downed_colonist_to_bed_rescues_them() {
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let (carrier, patient) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.rt.downed.push(patient);
    let bed = [4, 64, 4];
    assert_eq!(camp.carry_downed(0, &mut m, patient, bed, 500), Ok(true), "lifted");
    assert!(!has(&camp, 1, "rescued", 500), "not yet laid down");
    assert_eq!(camp.carry_downed(0, &mut m, patient, bed, 510), Ok(true), "laid");
    let (pi, ci) = (camp.index(patient).unwrap(), camp.index(carrier).unwrap());
    assert!(has(&camp, pi, "rescued", 510));
    assert_eq!(span_of(&camp, pi, "rescued"), 510 + 30 * DAY);
    assert!(!has(&camp, ci, "rescued", 510), "the carrier is not rescued");
}

/// B-4 callers: a colonist who gave up or ran wild is lost: the others mourn, friends grieve, rivals rejoice.
#[test]
fn a_walkout_is_a_lost_colonist() {
    let mut m = Mock::default();
    let mut camp = camp_with(4, &mut m);
    let ids: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    camp.colonists[1].bonds.colonists.insert(ids[0].0, 60);
    camp.colonists[2].bonds.colonists.insert(ids[0].0, -60);
    camp.rt.walkouts.push((ids[0], crate::core::mind::BreakKind::GiveUp));
    camp.mind_walkouts(&mut m);
    assert!(camp.index(ids[0]).is_none() && m.dismissed.contains(&ids[0]));
    let now = m.time;
    for k in 0..3 {
        assert!(has(&camp, k, "colonist_lost", now), "everyone left mourns");
    }
    assert!(has(&camp, 0, "my_friend_lost", now));
    assert!(has(&camp, 1, "my_rival_lost", now));
}

#[test]
fn one_who_leaves_takes_its_gear_and_leaves_the_colonys_goods() {
    // A guard's sword is its own; anybody else leaves a spare one with the colony.
    for (banished, guard) in [(true, true), (false, true), (true, false), (false, false)] {
        let mut m = Mock::default();
        let mut camp = camp_with(2, &mut m);
        let id = camp.colonists[0].id;
        camp.colonists[0].hired = guard.then_some(crate::core::Work::Guard);
        m.pos.insert(id, [4.0, 64.0, 4.0]);
        let pack = m.cargo.entry(id).or_default();
        for (item, n) in [("minecraft:wheat", 10), ("minecraft:bread", 3), ("minecraft:iron_sword", 1), ("minecraft:iron_helmet", 1)] {
            pack.insert(item.into(), n);
        }
        if banished {
            camp.rt.banished.push(id);
            camp.banish_pass(&mut m, 900);
        } else {
            camp.rt.walkouts.push((id, crate::core::mind::BreakKind::GiveUp));
            camp.mind_walkouts(&mut m);
        }
        let mut left: Vec<_> = m.loose.iter().map(|l| (l.item.as_str(), l.count)).collect();
        left.sort();
        let mut goods = vec![("minecraft:bread", 3), ("minecraft:wheat", 10)];
        if !guard {
            goods.insert(1, ("minecraft:iron_sword", 1));
        }
        assert_eq!(left, goods, "banished {banished} guard {guard}");
        assert!(m.dismissed.contains(&id));
    }
}

/// RAIDS R6 (KIDNAP 0.1 / 4.1): raiders carrying a downed colonist off gives kidnapped thoughts by strongest tie.
#[test]
fn a_kidnapped_colonist_is_missed() {
    let mut m = Mock::default();
    let mut camp = camp_with(5, &mut m);
    let ids: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    camp.colonists[1].bonds.colonists.insert(ids[0].0, 60);
    camp.colonists[2].bonds.colonists.insert(ids[0].0, -60);
    camp.colonists[4].traits = vec![Trait::Psychopath];
    camp.rt.last_tick = Some(700);
    camp.rt.downed.push(ids[0]);
    camp.colonist_taken(ids[0]);
    assert!(camp.index(ids[0]).is_none() && !camp.colonist_downed(ids[0]));
    let friend = camp.index(ids[1]).unwrap();
    let rival = camp.index(ids[2]).unwrap();
    let neutral = camp.index(ids[3]).unwrap();
    let psycho = camp.index(ids[4]).unwrap();
    assert!(has(&camp, friend, "kidnapped_friend", 700));
    assert!(!has(&camp, friend, "kidnapped_colonist", 700) && !has(&camp, friend, "colonist_lost", 700) && !has(&camp, friend, "my_friend_lost", 700));
    assert_eq!(total(&camp, friend, 700), -16);
    assert!(has(&camp, rival, "my_rival_lost", 700) && !has(&camp, rival, "kidnapped_colonist", 700));
    assert_eq!(total(&camp, rival, 700), 20);
    assert!(has(&camp, neutral, "kidnapped_colonist", 700) && !has(&camp, neutral, "colonist_lost", 700));
    assert_eq!(total(&camp, neutral, 700), -6);
    assert!(!has(&camp, psycho, "kidnapped_colonist", 700) && total(&camp, psycho, 700) == 0);
    assert_eq!(camp.colonists[friend].thoughts.list[0].source, Some(ids[0].0));
}

/// B-4 callers: banish is a server-side action (MANAGE_HUTS) and an op command's core; the banished leave and
/// the rest get "Colonist banished". A prisoner is not banished.
#[test]
fn banishing_a_colonist_shakes_the_camp() {
    use crate::core::screens::{self, Click, Screen};
    let mut m = Mock::default();
    let mut camp = camp_with(3, &mut m);
    let ids: Vec<_> = camp.colonists.iter().map(|c| c.id).collect();
    assert_eq!(screens::click_needs(&Click::Banish { id: ids[0] }), Some(crate::core::permissions::Action::ManageHuts));
    screens::apply(&mut camp, Screen::Camp, &Click::Banish { id: ids[0] }, false);
    assert!(camp.index(ids[0]).is_some(), "the leave happens on the tick");
    camp.banish_pass(&mut m, 900);
    assert!(camp.index(ids[0]).is_none() && m.dismissed.contains(&ids[0]));
    assert!(has(&camp, 0, "colonist_banished", 900) && has(&camp, 1, "colonist_banished", 900));
    assert_eq!(span_of(&camp, 0, "colonist_banished"), 900 + 6 * DAY);
    assert!(camp.rt.jail.notes.iter().any(|l| l.to_english().contains("was banished")));
    // Nobody to banish, or a prisoner: refused.
    assert!(!camp.banish(ids[0]));
    camp.colonists[0].prisoner = Some(crate::core::prison::Prisoner { id: 1, kind: crate::core::prison::Kind::Raider, resistance: 1.0, order: crate::core::prison::Order::ReduceResistance, mood: 0, food: 1.0, cot: [0, 64, 0], break_in: 1.0, since_talk: 0, faction: None, guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false });
    assert!(!camp.banish(camp.colonists[0].id));
}
