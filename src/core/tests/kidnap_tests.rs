//! RAIDS R6: kidnapping, the one-day ransom, kidnapped thoughts (`KIDNAP.md` 0.1) and raid thoughts.

use super::*;
use crate::core::captivity::{self, HOUR_TICKS};
use crate::core::downed_fate::{DAY, ransom_cost};
use crate::core::kidnap::{self, KidnappedRecord};
use crate::core::people::Trait;
use crate::core::raid_fate;
use crate::core::raid_run::{self, Ending};
use crate::core::raids::{self, Culture, Phase, Start};
use crate::core::ransom::{self, WALK_HOURS};
use crate::core::traders::EMERALD;

const OWNER: u128 = 0xB0B;
const EXIT: Pos = [60, 64, 0];

fn raided(n: u32) -> (Camp, Mock) {
    let mut camp = Camp::new(OWNER, "Raided", [0, 64, 0]);
    for i in 0..8 {
        let id = camp.enlist(u128::from(i as u32) + 1000, &format!("C{i}"), 0);
        let origin = [i * 6, 64, 0];
        camp.workplaces.push(Workplace { id: i as u32 + 1, work: Work::Build, tier: 1, origin, rot: 0, station: origin, upgrading: None, style: None, building: String::new() });
        let _ = id;
    }
    camp.raids.beds = 8;
    let mut m = Mock { online: vec![OWNER], time: 1000, ..Mock::default() };
    m.raid.on = true;
    for (i, c) in camp.colonists.iter().enumerate() {
        m.pos.insert(c.id, [-10.0 - i as f64 * 5.0, 64.0, 0.5]);
    }
    assert_eq!(raids::start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(n)), Start::Started);
    let raid = camp.raids.active.as_mut().unwrap();
    raid.phase = Phase::Raiding;
    for point in &mut raid.points {
        point.spawn = EXIT;
    }
    for r in m.raid.raiders.values_mut() {
        r.1 = [30.5, 64.0, 0.5];
    }
    // Register morale groups so raid_ai has a group for the raid.
    raid_fate::tick(&mut camp, &mut m);
    (camp, m)
}

fn uuids(camp: &Camp) -> Vec<u128> {
    camp.raids.active.iter().flat_map(|a| &a.points).flat_map(|p| p.members.iter().map(|m| m.uuid)).collect()
}

/// Ensures `uuid` is marked as a kidnapper in its morale group.
fn make_kidnapper(camp: &mut Camp, uuid: u128) {
    let h = raid_fate::handle(uuid);
    for g in &mut camp.raid_ai.groups {
        if g.members.contains(&h) && !g.kidnappers.contains(&h) {
            g.kidnappers.push(h);
        }
    }
}

fn step(camp: &mut Camp, m: &mut Mock, time: u64) {
    m.time = time;
    raid_fate::tick(camp, m);
    kidnap::tick(camp, m);
}

fn has_thought(camp: &Camp, id: ColonistId, key: &str, now: u64) -> bool {
    camp.index(id).is_some_and(|i| camp.colonists[i].thoughts.list.iter().any(|t| t.key == key && t.until > now))
}

fn mood_of(camp: &Camp, id: ColonistId, now: u64) -> i32 {
    let i = camp.index(id).unwrap();
    camp.colonists[i].thoughts.total(now, &camp.colonists[i].traits)
}

#[test]
fn carrier_death_frees_captive() {
    let (mut camp, mut m) = raided(6);
    let carrier = uuids(&camp)[0];
    make_kidnapper(&mut camp, carrier);
    let victim = camp.colonists[0].id;
    camp.rt.downed.push(victim);
    m.pos.insert(victim, [30.5, 64.0, 0.5]);
    step(&mut camp, &mut m, 1020);
    assert!(kidnap::is_carrying(&camp, carrier) && kidnap::is_captive(&camp, victim));
    assert!(camp.index(victim).is_some() && camp.kidnapped.is_empty(), "stays on roster while carried");
    // Carrier dies: captive drops there and is freed, no record created.
    assert!(raid_fate::died(&mut camp, carrier, "foundry_settlements:barbarian", Some([40.5, 64.0, 0.5]), 1025));
    m.raid.raiders.remove(&carrier);
    step(&mut camp, &mut m, 1026);
    assert!(!kidnap::is_carrying(&camp, carrier) && !kidnap::is_captive(&camp, victim));
    assert!(camp.index(victim).is_some() && camp.kidnapped.is_empty());
    assert!(m.raid.kidnapped_dropped.contains(&victim));
    assert!(camp.rt.jail.notes.iter().any(|l| l.key == "message.foundry_settlements.captive_freed"));
    // Carrier downed also frees the captive.
    let carrier2 = uuids(&camp)[0];
    make_kidnapper(&mut camp, carrier2);
    m.raid.raiders.get_mut(&carrier2).unwrap().1 = [30.5, 64.0, 0.5];
    m.raid.kidnapped_dropped.clear();
    camp.rt.jail.notes.clear();
    step(&mut camp, &mut m, 1040);
    assert!(kidnap::is_carrying(&camp, carrier2));
    camp.raid_ai.fates.rolled.insert(carrier2);
    m.raid.health.insert(carrier2, 5.0);
    step(&mut camp, &mut m, 1050);
    assert!(camp.raid_ai.fates.is_down(carrier2));
    assert!(!kidnap::is_carrying(&camp, carrier2) && camp.kidnapped.is_empty());
    assert!(m.raid.kidnapped_dropped.contains(&victim));
    assert!(camp.rt.jail.notes.iter().any(|l| l.key == "message.foundry_settlements.captive_freed"));
    // Raid ending frees any carried captive too.
    let carrier3 = uuids(&camp)[1];
    make_kidnapper(&mut camp, carrier3);
    m.raid.raiders.get_mut(&carrier3).unwrap().1 = [30.5, 64.0, 0.5];
    m.raid.kidnapped_dropped.clear();
    step(&mut camp, &mut m, 1060);
    assert!(kidnap::is_carrying(&camp, carrier3));
    raid_run::end(&mut camp, &mut m, Ending::Defeated);
    assert!(!kidnap::is_captive(&camp, victim) && camp.index(victim).is_some() && camp.kidnapped.is_empty());
    assert!(m.raid.kidnapped_dropped.contains(&victim));
}

#[test]
fn taken_only_on_exit() {
    let (mut camp, mut m) = raided(6);
    let carrier = uuids(&camp)[0];
    make_kidnapper(&mut camp, carrier);
    let victim = camp.colonists[0].id;
    let friend = camp.colonists[1].id;
    camp.colonists[1].bonds.colonists.insert(victim.0, 50);
    camp.colonists[0].set_skill(Work::Mine, 4);
    camp.colonists[0].bed = Some([2, 64, 2]);
    camp.colonists[0].hired = Some(Work::Mine);
    camp.colonists[0].workplace = Some(1);
    camp.colonists[0].thoughts.add(&crate::core::thoughts::SLEPT_OUTSIDE, 1000, &[]);
    camp.rt.downed.push(victim);
    m.pos.insert(victim, [30.5, 64.0, 0.5]);
    m.equipment.entry(victim).or_default().insert(Slot::MainHand, "minecraft:iron_sword".into());
    add(m.cargo.entry(victim).or_default(), "minecraft:bread", 3);
    // Pick up at [30, 64, 0]: walks toward exit, still on roster.
    step(&mut camp, &mut m, 1020);
    assert!(kidnap::is_carrying(&camp, carrier));
    assert!(raid_fate::out_of_action(&camp, carrier));
    assert_eq!(m.raid.walks.get(&carrier), Some(&EXIT));
    assert!(camp.index(victim).is_some() && camp.kidnapped.is_empty());
    assert!(m.raid.spilled.is_empty(), "belongings are not dropped until taken");
    // Move partway: captive follows, still on roster.
    m.raid.raiders.get_mut(&carrier).unwrap().1 = [45.5, 64.0, 0.5];
    step(&mut camp, &mut m, 1021);
    assert_eq!(m.pos.get(&victim), Some(&[45.5, 64.0, 0.5]));
    assert!(camp.index(victim).is_some() && camp.kidnapped.is_empty());
    // Reach the exit: belongings drop at pickup spot, entity discarded, record saved slimmed, carrier leaves.
    m.raid.raiders.get_mut(&carrier).unwrap().1 = [58.5, 64.0, 0.5];
    step(&mut camp, &mut m, 1040);
    assert!(camp.index(victim).is_none() && m.dismissed.contains(&victim));
    assert!(m.raid.removed.contains(&carrier) && !raid_run::on_roster(&camp, carrier));
    assert_eq!(camp.kidnapped.len(), 1);
    let rec = &camp.kidnapped[0];
    assert_eq!(rec.info.record_id, victim.0);
    assert_eq!(rec.info.name, "C0");
    assert_eq!(rec.info.faction, crate::core::factions::FactionKind::Barbarians.slot());
    assert_eq!(rec.info.since, 1040);
    assert_eq!(rec.info.ransom, ransom_cost(rec.colonist.level()));
    assert!(!rec.info.demanded);
    // Slimmed transient fields, preserved skills and bonds.
    assert!(rec.colonist.bed.is_none() && rec.colonist.hired.is_none() && rec.colonist.workplace.is_none() && rec.colonist.thoughts.list.is_empty());
    assert_eq!(rec.colonist.skill(Work::Mine), 4);
    // Belongings dropped at the pickup spot [30, 64, 0].
    assert!(m.raid.spilled.contains(&([30, 64, 0], "minecraft:iron_sword".to_owned(), 1)));
    assert!(m.raid.spilled.contains(&([30, 64, 0], "minecraft:bread".to_owned(), 3)));
    // Friend got the kidnapped thought at 1040.
    assert!(has_thought(&camp, friend, "kidnapped_friend", 1040));
    assert_eq!(camp.raids.active.as_ref().unwrap().lost, 2, "civilian counts 2");
}

#[test]
fn record_round_trip() {
    let (mut camp, mut m) = raided(6);
    let carrier = uuids(&camp)[0];
    make_kidnapper(&mut camp, carrier);
    let victim = camp.colonists[0].id;
    camp.colonists[0].set_skill(Work::Build, 5);
    camp.rt.downed.push(victim);
    m.pos.insert(victim, [30.5, 64.0, 0.5]);
    step(&mut camp, &mut m, 1020);
    m.raid.raiders.get_mut(&carrier).unwrap().1 = [60.5, 64.0, 0.5];
    step(&mut camp, &mut m, 1040);
    assert_eq!(camp.kidnapped.len(), 1);
    let json = serde_json::to_string(&camp.kidnapped).unwrap();
    let back: Vec<KidnappedRecord> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, camp.kidnapped);
    assert_eq!(back[0].colonist.skill(Work::Build), 5);
}

#[test]
fn ransom_restores_with_rescued() {
    let (mut camp, mut m) = raided(6);
    let carrier = uuids(&camp)[0];
    make_kidnapper(&mut camp, carrier);
    let (victim, friend, rival, neutral) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id, camp.colonists[3].id);
    camp.colonists[1].bonds.colonists.insert(victim.0, 60);
    camp.colonists[2].bonds.colonists.insert(victim.0, -60);
    camp.colonists[0].set_skill(Work::Farm, 5);
    // Give friend a 3-day unrelated thought with the same source to verify removal is by key + source.
    camp.colonists[1].thoughts.add_def(&crate::core::thoughts::CATHARSIS, 40, 1000, &[], Some(victim.0));
    camp.rt.downed.push(victim);
    m.pos.insert(victim, [30.5, 64.0, 0.5]);
    step(&mut camp, &mut m, 1020);
    m.raid.raiders.get_mut(&carrier).unwrap().1 = [60.5, 64.0, 0.5];
    step(&mut camp, &mut m, 1040);
    let cost = camp.kidnapped[0].info.ransom;
    camp.rt.rules.captive_demand_from_hour = 24;
    camp.rt.rules.captive_demand_to_hour = 24;
    camp.rt.rules.captive_ransom_hours = 24;
    camp.rt.rules.captive_escape_percent = 0;
    camp.rt.rules.captive_execute_enemy_percent = 0;
    camp.rt.rules.captive_turn_enemy_percent = 0;
    // Before 1 captive day: no demand yet, payment refused.
    assert!(ransom::queue_pay_by_name(&mut camp, "C0", OWNER).is_err());
    // After 1 captive day: demand arrives.
    let t_demand = 1040 + 24 * HOUR_TICKS;
    m.time = t_demand;
    captivity::social_pass(&mut camp, &mut m, t_demand);
    assert!(camp.kidnapped[0].info.demanded);
    assert!(kidnap::demand_open(&camp.kidnapped[0]));
    assert!(camp.rt.jail.notes.iter().any(|l| l.key == "message.foundry_settlements.ransom_demand"));
    // Too few emeralds: refused and demand stays open.
    let stock = [4, 64, 4];
    camp.rt.stockpiles = vec![stock];
    add(m.containers.entry(stock).or_default(), EMERALD, cost - 1);
    assert!(ransom::queue_pay_by_name(&mut camp, "C0", OWNER).is_ok());
    kidnap::tick(&mut camp, &mut m);
    assert_eq!(m.containers[&stock].get(EMERALD), Some(&(cost - 1)), "nothing taken on refusal");
    assert_eq!(camp.kidnapped.len(), 1);
    assert!(kidnap::demand_open(&camp.kidnapped[0]));
    // Add the missing emeralds and pay; fill the camp to cap to prove return ignores population cap.
    add(m.containers.entry(stock).or_default(), EMERALD, 11);
    while camp.colonists.len() < camp.cap() {
        let k = camp.next_id as u128;
        camp.enlist(50_000 + k, &format!("Extra{k}"), 1040);
    }
    assert!(ransom::queue_pay_by_name(&mut camp, "C0", OWNER).is_ok());
    kidnap::tick(&mut camp, &mut m);
    assert_eq!(m.containers[&stock].get(EMERALD), Some(&10), "exact ransom deducted");
    // 6 captive hours later: walks home and restores with same id, skills and thoughts.
    let pay_at = m.time + u64::from(WALK_HOURS) * HOUR_TICKS;
    m.time = pay_at;
    captivity::social_pass(&mut camp, &mut m, pay_at);
    assert!(camp.kidnapped.is_empty());
    assert_eq!(m.raid.spawned_colonists.len(), 1);
    // Same ColonistId, preserved skills, Rescued thought on returnee.
    let idx = camp.index(victim).expect("restored with same id");
    assert_eq!(camp.colonists[idx].skill(Work::Farm), 5);
    assert_eq!(camp.colonists[idx].uuid, m.raid.spawned_colonists[0].0);
    assert!(has_thought(&camp, victim, "rescued", pay_at));
    assert_eq!(mood_of(&camp, victim, pay_at), 36);
    // Kidnapped thoughts removed by key + source; unrelated thought with same source kept; home thoughts added.
    assert!(!has_thought(&camp, friend, "kidnapped_friend", pay_at));
    assert!(has_thought(&camp, friend, "catharsis", pay_at), "unrelated thought with same source untouched");
    assert!(has_thought(&camp, friend, "home_friend", pay_at));
    assert!(!has_thought(&camp, rival, "my_rival_lost", pay_at));
    assert!(!has_thought(&camp, rival, "home_colonist", pay_at) && !has_thought(&camp, rival, "home_friend", pay_at));
    assert!(!has_thought(&camp, neutral, "kidnapped_colonist", pay_at));
    assert!(has_thought(&camp, neutral, "home_colonist", pay_at));
    assert_eq!(mood_of(&camp, neutral, pay_at), 8);
}

#[test]
fn expiry_keeps_record_without_second_demand() {
    let (mut camp, mut m) = raided(6);
    let carrier = uuids(&camp)[0];
    make_kidnapper(&mut camp, carrier);
    let (victim, friend) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.colonists[1].bonds.colonists.insert(victim.0, 60);
    camp.rt.downed.push(victim);
    m.pos.insert(victim, [30.5, 64.0, 0.5]);
    step(&mut camp, &mut m, 1020);
    m.raid.raiders.get_mut(&carrier).unwrap().1 = [60.5, 64.0, 0.5];
    step(&mut camp, &mut m, 1040);
    camp.rt.rules.captive_demand_from_hour = 24;
    camp.rt.rules.captive_demand_to_hour = 24;
    camp.rt.rules.captive_ransom_hours = 24;
    camp.rt.rules.captive_escape_percent = 0;
    camp.rt.rules.captive_execute_enemy_percent = 0;
    camp.rt.rules.captive_turn_enemy_percent = 0;
    let t_demand = 1040 + 24 * HOUR_TICKS;
    m.time = t_demand;
    captivity::social_pass(&mut camp, &mut m, t_demand);
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.ransom_demand").count(), 1);
    let thoughts_before = camp.colonists[camp.index(friend).unwrap()].thoughts.list.len();
    // Past the 1-day open window in captive time: demand closes, record stays, stopped-waiting note once.
    let t_expire = t_demand + 24 * HOUR_TICKS;
    m.time = t_expire;
    captivity::social_pass(&mut camp, &mut m, t_expire);
    assert_eq!(camp.kidnapped.len(), 1, "record lives on past expiry");
    assert!(!kidnap::demand_open(&camp.kidnapped[0]));
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.ransom_expired").count(), 1);
    assert_eq!(camp.colonists[camp.index(friend).unwrap()].thoughts.list.len(), thoughts_before, "no second thought at expiry");
    // Late payment refused even with plenty of emeralds.
    let stock = [4, 64, 4];
    camp.rt.stockpiles = vec![stock];
    add(m.containers.entry(stock).or_default(), EMERALD, 500);
    assert!(ransom::queue_pay_by_name(&mut camp, "C0", OWNER).is_err());
    // Days later: still kept, no second demand, no duplicate expiry note.
    for d in 1..=5 {
        let now = t_expire + d * DAY;
        m.time = now;
        captivity::social_pass(&mut camp, &mut m, now);
    }
    assert_eq!(camp.kidnapped.len(), 1);
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.ransom_demand").count(), 1);
    assert_eq!(camp.rt.jail.notes.iter().filter(|l| l.key == "message.foundry_settlements.ransom_expired").count(), 1);
}

#[test]
fn event_ransom_offer_is_single_persisted_and_expires_in_24_hours() {
    let (mut camp, mut m) = raided(6);
    let carrier = uuids(&camp)[0];
    make_kidnapper(&mut camp, carrier);
    let victim = camp.colonists[0].id;
    camp.rt.downed.push(victim);
    m.pos.insert(victim, [30.5, 64.0, 0.5]);
    step(&mut camp, &mut m, 1020);
    m.raid.raiders.get_mut(&carrier).unwrap().1 = [60.5, 64.0, 0.5];
    step(&mut camp, &mut m, 1040);
    let mut second = camp.kidnapped[0].clone();
    second.info.record_id += 1;
    second.info.name = "Other Captive".to_owned();
    camp.kidnapped.push(second);

    let note = ransom::event_offer(&mut camp, 1).expect("eligible captive receives offer");
    assert_eq!(note.key, "message.foundry_settlements.ransom_offer");
    assert!(camp.kidnapped[0].demand.is_none());
    let offered = &camp.kidnapped[1];
    let demand = offered.demand.expect("existing demand state stores offer");
    let offered_id = offered.info.record_id;
    assert_eq!(demand.amount, offered.info.ransom);
    assert_eq!(demand.until, offered.hours + 24);
    assert_ne!(offered.flags & kidnap::FLAG_DEMAND_MADE, 0);
    assert!(note.to_english().contains(&kidnap::faction_title(&camp, offered.info.faction).to_english()));
    camp.kidnapped[0].state = kidnap::CaptiveState::Escaping { arrives: 1, safe: true };
    assert!(ransom::event_offer(&mut camp, 0).is_none(), "one-time flag prevents a resend");

    let saved = serde_json::to_string(&camp.kidnapped).unwrap();
    let loaded: Vec<KidnappedRecord> = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded, camp.kidnapped, "offer and one-time state survive reload");

    let stock = [4, 64, 4];
    camp.rt.stockpiles = vec![stock];
    assert!(ransom::queue_pay(&mut camp, offered_id, OWNER).is_ok());
    let now = m.time;
    ransom::process_queue(&mut camp, &mut m, now);
    assert!(ransom::is_open(&camp.kidnapped[1]), "payment refusal leaves offer open");
    camp.kidnapped[1].hours = demand.until;
    assert!(ransom::queue_pay(&mut camp, offered_id, OWNER).is_err(), "expired offer refuses payment");
    assert!(ransom::event_offer(&mut camp, 0).is_none(), "expired offer cannot be resent");
}

#[test]
fn kidnapping_off() {
    let (mut camp, mut m) = raided(6);
    camp.rt.raid_settings.kidnapping = false;
    let carrier = uuids(&camp)[0];
    make_kidnapper(&mut camp, carrier);
    let victim = camp.colonists[0].id;
    camp.rt.downed.push(victim);
    m.pos.insert(victim, [30.5, 64.0, 0.5]);
    step(&mut camp, &mut m, 1020);
    assert!(!kidnap::is_carrying(&camp, carrier) && !kidnap::is_captive(&camp, victim));
    assert!(m.raid.kidnapped_carried.is_empty());
}

#[test]
fn defender_within_six_blocks_and_prisoners_never_taken() {
    let (mut camp, mut m) = raided(6);
    let carrier = uuids(&camp)[0];
    make_kidnapper(&mut camp, carrier);
    let (victim, guard) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.rt.downed.push(victim);
    m.pos.insert(victim, [30.5, 64.0, 0.5]);
    // Standing defender 5 blocks away blocks pickup.
    m.pos.insert(guard, [25.5, 64.0, 0.5]);
    step(&mut camp, &mut m, 1020);
    assert!(!kidnap::is_carrying(&camp, carrier));
    // Move defender past 6 blocks: now pickup succeeds.
    m.pos.insert(guard, [20.0, 64.0, 0.5]);
    step(&mut camp, &mut m, 1040);
    assert!(kidnap::is_carrying(&camp, carrier));
    // Prisoners are never taken even when downed and alone.
    let (mut camp2, mut m2) = raided(6);
    let c2 = uuids(&camp2)[0];
    make_kidnapper(&mut camp2, c2);
    let prisoner = camp2.colonists[0].id;
    camp2.colonists[0].prisoner = Some(crate::core::prison::Prisoner {
        id: 1,
        kind: crate::core::prison::Kind::Raider,
        resistance: 1.0,
        order: crate::core::prison::Order::ReduceResistance,
        mood: 0,
        food: 1.0,
        cot: [0, 64, 0],
        break_in: 1.0,
        since_talk: 0,
        faction: None,
        guilty_until: 0,
        was_colonist: false,
        factionless: false,
        was_turned_captive: false,
    });
    camp2.rt.downed.push(prisoner);
    m2.pos.insert(prisoner, [30.5, 64.0, 0.5]);
    step(&mut camp2, &mut m2, 1020);
    assert!(!kidnap::is_carrying(&camp2, c2));
}

#[test]
fn while_held_thoughts_extend_and_colonist_caps_at_six_days() {
    let (mut camp, mut m) = raided(6);
    let carrier = uuids(&camp)[0];
    make_kidnapper(&mut camp, carrier);
    let (victim, friend, neutral) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id);
    camp.colonists[1].bonds.colonists.insert(victim.0, 60);
    camp.colonists[3].traits = vec![Trait::Psychopath];
    camp.rt.downed.push(victim);
    m.pos.insert(victim, [30.5, 64.0, 0.5]);
    step(&mut camp, &mut m, 1020);
    m.raid.raiders.get_mut(&carrier).unwrap().1 = [60.5, 64.0, 0.5];
    step(&mut camp, &mut m, 1040);
    // Run social passes every day for 8 days: friend keeps mourning; neutral stops after 6 days.
    for day in 1..=5 {
        let now = 1040 + day * DAY;
        camp.social(&m, now);
        assert!(has_thought(&camp, friend, "kidnapped_friend", now), "day {day}");
        assert!(has_thought(&camp, neutral, "kidnapped_colonist", now), "day {day}");
    }
    let day7 = 1040 + 7 * DAY;
    camp.social(&m, day7);
    assert!(has_thought(&camp, friend, "kidnapped_friend", day7), "friend still misses them");
    assert!(!has_thought(&camp, neutral, "kidnapped_colonist", day7), "non-friend caps at 6 days");
}

#[test]
fn raid_thoughts_held_off_mercy_and_peaceful() {
    // Defeated with lost == 0 -> "We held off the raid" (+3 raw = +6 mood, 3 days, stack 1).
    let (mut camp, mut m) = raided(6);
    let c0 = camp.colonists[0].id;
    m.time = 2000;
    raid_run::end(&mut camp, &mut m, Ending::Defeated);
    assert!(has_thought(&camp, c0, "held_off_raid", 2000));
    assert_eq!(mood_of(&camp, c0, 2000), 6);
    assert_eq!(camp.colonists[0].thoughts.list.iter().find(|t| t.key == "held_off_raid").unwrap().until, 2000 + 3 * DAY);
    // Ended by 50% mercy rule -> "Raiders broke us" (-4 raw = -8 mood, 3 days).
    let (mut camp, mut m) = raided(6);
    let c0 = camp.colonists[0].id;
    camp.raids.active.as_mut().unwrap().mercy = true;
    camp.raids.active.as_mut().unwrap().lost = 5;
    m.time = 3000;
    raid_run::end(&mut camp, &mut m, Ending::Mercy);
    assert!(has_thought(&camp, c0, "raiders_broke_us", 3000));
    assert!(!has_thought(&camp, c0, "held_off_raid", 3000));
    assert_eq!(mood_of(&camp, c0, 3000), -8);
    assert_eq!(camp.colonists[0].thoughts.list.iter().find(|t| t.key == "raiders_broke_us").unwrap().until, 3000 + 3 * DAY);
    // Ended on peaceful -> neither thought.
    let (mut camp, mut m) = raided(6);
    let c0 = camp.colonists[0].id;
    m.time = 4000;
    raid_run::end(&mut camp, &mut m, Ending::Peaceful);
    assert!(!has_thought(&camp, c0, "held_off_raid", 4000) && !has_thought(&camp, c0, "raiders_broke_us", 4000));
    // Every new thought def is in thoughts::KNOWN.
    for d in kidnap::THOUGHT_DEFS {
        assert!(crate::core::thoughts::find(d.key).is_some(), "{}", d.key);
    }
}
