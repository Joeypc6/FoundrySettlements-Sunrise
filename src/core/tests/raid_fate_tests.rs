//! RAIDS R4: damage rules, bodies, the downed roll, bleed-out, capture and flight.

use super::*;
use crate::core::downed_fate::{BLEED_OUT, HitCtx};
use crate::core::prison::Kind;
use crate::core::raid_fate::{self, CORPSE_CAP};
use crate::core::raid_run;
use crate::core::raids::{self, Culture, Phase, Start};

const OWNER: u128 = 0xB0B;
const EXIT: Pos = [60, 64, 0];

/// A camp with a raid of `n` barbarians that has left its fires; the world's time is a raid step.
fn raided(n: u32) -> (Camp, Mock) {
    let mut camp = Camp::new(OWNER, "Raided", [0, 64, 0]);
    for i in 0..8 {
        camp.enlist(u128::from(i as u32) + 1000, &format!("C{i}"), 0);
        let origin = [i * 6, 64, 0];
        camp.workplaces.push(Workplace { id: i as u32 + 1, work: Work::Build, tier: 1, origin, rot: 0, station: origin, upgrading: None, style: None, building: String::new() });
    }
    camp.raids.beds = 8;
    let mut m = Mock { online: vec![OWNER], time: 1000, ..Mock::default() };
    m.raid.on = true;
    assert_eq!(raids::start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(n)), Start::Started);
    let raid = camp.raids.active.as_mut().unwrap();
    raid.phase = Phase::Raiding;
    for point in &mut raid.points {
        point.spawn = EXIT;
    }
    // Everyone stands on the way in, clear of the way out.
    for r in m.raid.raiders.values_mut() {
        r.1 = [30.5, 64.0, 0.5];
    }
    (camp, m)
}

fn uuids(camp: &Camp) -> Vec<u128> {
    camp.raids.active.iter().flat_map(|a| &a.points).flat_map(|p| p.members.iter().map(|m| m.uuid)).collect()
}

fn at(camp: &mut Camp, m: &mut Mock, time: u64) {
    m.time = time;
    raid_fate::tick(camp, m);
}

/// Lays raider `uuid` down without leaving it to the roll.
fn lay(camp: &mut Camp, m: &mut Mock, uuid: u128) {
    camp.raid_ai.fates.rolled.insert(uuid);
    m.raid.health.insert(uuid, 5.0);
    at(camp, m, m.time);
    assert!(camp.raid_ai.fates.is_down(uuid));
}

#[test]
fn player_damage_scaling() {
    assert_eq!(raid_fate::player_hit(7.0, 100.0), 21.0);
    assert_eq!(raid_fate::player_hit(10.0, 100.0), 24.0, "only seven points scale");
    assert_eq!(raid_fate::player_hit(7.0, 10.0), 7.0, "never less than the hit itself");
    assert_eq!(raid_fate::thorns(30.0, 0), None);
    assert_eq!(raid_fate::thorns(40.0, 5), Some(20.0));
    assert_eq!(raid_fate::thorns(40.0, 6), None, "one in five");
}

#[test]
fn env_floor() {
    assert!((raid_fate::env_floor(1.0) - 0.3).abs() < 1e-6);
    assert!((raid_fate::env_floor(9.0) - 0.6).abs() < 1e-6, "capped");
    assert_eq!(raid_fate::env_hit(50.0, 20.0, 20.0, 0.5), 10.0);
    assert_eq!(raid_fate::env_hit(50.0, 8.0, 20.0, 0.5), 0.0);
    assert_eq!(raid_fate::env_hit(2.0, 20.0, 20.0, 0.5), 2.0);
    let (mut camp, mut m) = raided(6);
    at(&mut camp, &mut m, 1020);
    let floor = raid_fate::env_floor(camp.raids.active.as_ref().unwrap().diff_mod);
    assert_eq!(m.raid.rules.len(), 6);
    assert!(m.raid.rules.values().all(|r| *r == (true, floor)));
}

#[test]
fn raiders_are_captives() {
    for (kind, culture, _) in raids::RAIDERS {
        let want = match culture {
            Culture::Construct => None,
            Culture::Pirate => Some(Kind::Raider),
            _ => Some(Kind::Barbarian),
        };
        assert_eq!(Kind::of_entity(kind), want, "{kind}");
    }
    assert_eq!(Kind::of_entity("minecraft:ravager"), None);
}

#[test]
fn death_leaves_corpse_once_and_caps() {
    let (mut camp, _) = raided(6);
    let all = uuids(&camp);
    let fell = Some([30.5, 64.0, 0.5]);
    assert!(raid_fate::died(&mut camp, all[0], "foundry_settlements:barbarian", fell, 1100));
    assert!(!raid_fate::died(&mut camp, all[0], "foundry_settlements:barbarian", fell, 1100), "once");
    assert_eq!(camp.corpses.len(), 1);
    assert_eq!((camp.corpses[0].name.as_str(), camp.corpses[0].pos, camp.corpses[0].human), ("Barbarian", [30, 64, 0], true));
    assert_eq!(camp.raids.active.as_ref().unwrap().dead_raiders, 1, "counted once");
    assert!(!raid_fate::died(&mut camp, 999_999, "foundry_settlements:barbarian", fell, 1100), "a stranger's raider leaves none");
    // A ravager is no body to bury.
    raid_fate::died(&mut camp, all[1], "minecraft:ravager", fell, 1100);
    assert_eq!(camp.corpses.len(), 1);
    camp.add_corpse("Ann".into(), crate::core::corpses::Origin::Colonist, true, None, [1, 64, 1], 0);
    for i in 0..CORPSE_CAP as u128 + 5 {
        let uuid = 50_000 + i;
        camp.raid_ai.fates.downed.push(raid_fate::Down { uuid, kind: "foundry_settlements:pirate".into(), faction: None, since: 0, turned_record: None, stunned: None });
        assert!(raid_fate::died(&mut camp, uuid, "foundry_settlements:pirate", fell, 2000 + i as u64));
    }
    let raiders: Vec<_> = camp.corpses.iter().filter(|c| c.origin == crate::core::corpses::Origin::Raider).collect();
    assert_eq!(raiders.len(), CORPSE_CAP);
    assert!(raiders.iter().all(|c| c.name == "Pirate"), "the oldest went");
    assert!(camp.corpses.iter().any(|c| c.name == "Ann"));
}

#[test]
fn roll_once_per_handle() {
    let (mut camp, mut m) = raided(20);
    let all = uuids(&camp);
    for &u in &all {
        raid_fate::hurt(&mut camp, u, HitCtx::new(None, 3.0, crate::core::body::Damage::Blunt));
        m.raid.health.insert(u, 5.0);
    }
    at(&mut camp, &mut m, 1010);
    let down = camp.raid_ai.fates.downed.len();
    assert_eq!(down + m.raid.killed.len(), 20);
    assert!(down > m.raid.killed.len(), "bare hands mostly knock out: {down}");
    assert_eq!(m.raid.down.len(), down);
    let killed = m.raid.killed.clone();
    for t in 2..40 {
        at(&mut camp, &mut m, 1000 + t * 10);
    }
    assert_eq!(m.raid.killed, killed, "no second roll");
    // Healed it stands up, and down again it only lies.
    let lying = camp.raid_ai.fates.downed[0].uuid;
    m.raid.health.insert(lying, 20.0);
    at(&mut camp, &mut m, 1500);
    assert!(!camp.raid_ai.fates.is_down(lying) && !m.raid.down.contains(&lying));
    m.raid.health.insert(lying, 4.0);
    at(&mut camp, &mut m, 1510);
    assert!(camp.raid_ai.fates.is_down(lying));
    assert_eq!(m.raid.killed, killed);
}

#[test]
fn a_downed_raider_bleeds_out_even_after_the_raid() {
    let (mut camp, mut m) = raided(20);
    let all = uuids(&camp);
    lay(&mut camp, &mut m, all[0]);
    // The rest die: the raid is over and the one lying stays in the world.
    for &u in &all[1..] {
        raid_fate::died(&mut camp, u, "foundry_settlements:barbarian", Some([30.5, 64.0, 0.5]), 1000);
        m.raid.raiders.remove(&u);
    }
    m.time = 1020;
    raid_run::tick(&mut camp, &mut m);
    assert_eq!(camp.raids.active, None);
    assert!(m.raid.raiders.contains_key(&all[0]) && m.raid.removed.is_empty());
    at(&mut camp, &mut m, 1000 + BLEED_OUT - 10);
    assert!(m.raid.killed.is_empty());
    at(&mut camp, &mut m, 1000 + BLEED_OUT);
    assert_eq!(m.raid.killed, [all[0]]);
    let bodies = camp.corpses.len();
    assert!(raid_fate::died(&mut camp, all[0], "foundry_settlements:barbarian", Some([30.5, 64.0, 0.5]), 9000));
    assert_eq!(camp.corpses.len(), bodies + 1);
    assert!(camp.raid_ai.fates.downed.is_empty());
}

#[test]
fn captured_leaves_roster() {
    let (mut camp, mut m) = raided(10);
    let all = uuids(&camp);
    lay(&mut camp, &mut m, all[0]);
    assert!(raid_run::captured(&mut camp, all[0]) && raid_fate::captured(&mut camp, all[0]));
    m.raid.raiders.remove(&all[0]);
    assert!(!raid_run::on_roster(&camp, all[0]) && !camp.raid_ai.fates.is_down(all[0]));
    at(&mut camp, &mut m, 1000 + BLEED_OUT);
    assert!(m.raid.killed.is_empty() && camp.corpses.is_empty(), "no bleeding, no body");
    m.time = 1500;
    raid_run::tick(&mut camp, &mut m);
    assert_eq!(m.raid.next, 10, "never respawned");
}

#[test]
fn flee_exit_despawns() {
    let (mut camp, mut m) = raided(20);
    let all = uuids(&camp);
    at(&mut camp, &mut m, 1000);
    assert!(!raid_fate::fleeing(&camp, all[19]) && m.raid.walks.is_empty());
    // Three quarters of the party fall: the rest run.
    for &u in &all[..15] {
        raid_fate::died(&mut camp, u, "foundry_settlements:barbarian", None, 1000);
        m.raid.raiders.remove(&u);
    }
    at(&mut camp, &mut m, 1020);
    assert!(raid_fate::fleeing(&camp, all[19]) && raid_fate::out_of_action(&camp, all[19]));
    assert!(all[15..].iter().all(|u| m.raid.walks.get(u) == Some(&EXIT)));
    // One reaches the way out, one is far from the colony.
    m.raid.raiders.get_mut(&all[15]).unwrap().1 = [58.0, 64.0, 0.5];
    m.raid.raiders.get_mut(&all[16]).unwrap().1 = [0.5, 64.0, 170.0];
    at(&mut camp, &mut m, 1040);
    assert_eq!(m.raid.removed, [all[15], all[16]]);
    assert!(!raid_run::on_roster(&camp, all[15]) && !raid_run::on_roster(&camp, all[16]));
    assert_eq!(camp.raids.active.as_ref().unwrap().dead_raiders, 15, "who ran is not dead");
}

#[test]
fn a_fleeing_raider_takes_two_stacks_and_an_ally() {
    let (mut camp, mut m) = raided(10);
    let all = uuids(&camp);
    at(&mut camp, &mut m, 1000);
    let store = [35, 64, 0];
    camp.rt.stockpiles = vec![store];
    for (item, n) in [("minecraft:bread", 100), ("minecraft:coal", 5), ("minecraft:oak_log", 7)] {
        add(m.containers.entry(store).or_default(), item, n);
    }
    lay(&mut camp, &mut m, all[0]);
    for &u in &all[1..9] {
        raid_fate::died(&mut camp, u, "foundry_settlements:barbarian", None, 1000);
        m.raid.raiders.remove(&u);
    }
    let runner = all[9];
    at(&mut camp, &mut m, 1020);
    assert_eq!(camp.raid_ai.fates.loot.len(), 1);
    assert_eq!(camp.raid_ai.fates.loot[0].items, [("minecraft:bread".to_owned(), 64), ("minecraft:coal".to_owned(), 5)]);
    assert_eq!(m.raid.carried, [(runner, all[0])], "the ally lies right there");
    at(&mut camp, &mut m, 1040);
    assert_eq!(m.containers[&store].get("minecraft:oak_log"), Some(&7), "once each");
    m.raid.raiders.get_mut(&runner).unwrap().1 = [60.5, 64.0, 0.5];
    at(&mut camp, &mut m, 1060);
    assert_eq!(m.raid.removed, [all[0], runner], "both are gone");
    assert!(camp.raid_ai.fates.downed.is_empty() && camp.raid_ai.fates.loot.is_empty());
    assert!(camp.rt.jail.notes.iter().any(|l| l.key == "message.foundry_settlements.raid_got_away"));
}

#[test]
fn a_dead_looter_drops_what_it_took() {
    let (mut camp, mut m) = raided(10);
    let all = uuids(&camp);
    camp.raid_ai.fates.loot.push(raid_fate::Loot { carrier: all[0], items: vec![("minecraft:bread".into(), 9)] });
    raid_fate::died(&mut camp, all[0], "foundry_settlements:barbarian", Some([30.5, 64.0, 0.5]), 1000);
    at(&mut camp, &mut m, 1010);
    assert_eq!(m.raid.spilled, [([30, 64, 0], "minecraft:bread".to_owned(), 9)]);
}

#[test]
fn the_downed_left_behind_do_not_hold_the_raid_open() {
    let (mut camp, mut m) = raided(10);
    let all = uuids(&camp);
    at(&mut camp, &mut m, 1000);
    lay(&mut camp, &mut m, all[0]);
    m.raid.raiders.get_mut(&all[0]).unwrap().1 = [-30.0, 64.0, 0.5];
    for &u in &all[1..] {
        raid_fate::died(&mut camp, u, "foundry_settlements:barbarian", None, 1000);
        m.raid.raiders.remove(&u);
    }
    at(&mut camp, &mut m, 1020);
    assert_eq!(uuids(&camp), [0u128; 0]);
    assert!(camp.raid_ai.fates.is_down(all[0]), "it still lies there");
}

#[test]
fn a_chief_barbarian_cries_on() {
    let (mut camp, mut m) = raided(10);
    camp.raids.active.as_mut().unwrap().diff_mod = 2.5;
    let all = uuids(&camp);
    at(&mut camp, &mut m, 1080);
    assert!(!m.raid.sped.is_empty(), "within seven blocks of the chief");
    m.raid.sped.clear();
    camp.raids.active.as_mut().unwrap().diff_mod = 1.0;
    at(&mut camp, &mut m, 1200);
    assert!(m.raid.sped.is_empty());
    assert_eq!(all.len(), 10);
}

#[test]
fn fates_survive_a_save() {
    let (mut camp, mut m) = raided(10);
    let all = uuids(&camp);
    lay(&mut camp, &mut m, all[0]);
    let saved = serde_json::to_string(&camp.raid_ai).unwrap();
    let back: crate::core::raid_ai::RaidAi = serde_json::from_str(&saved).unwrap();
    assert_eq!(back.fates.downed, camp.raid_ai.fates.downed);
    let old: crate::core::raid_ai::RaidAi = serde_json::from_str("{\"groups\":[]}").unwrap();
    assert_eq!(old.fates, Default::default());
}

#[test]
fn the_downed_stay_in_sight_after_their_raid() {
    let (mut camp, mut m) = raided(10);
    let all = uuids(&camp);
    lay(&mut camp, &mut m, all[0]);
    camp.raids.active = None;
    crate::core::defence::threats(&mut camp, &m);
    assert_eq!(camp.rt.threats.iter().map(|c| c.handle).collect::<Vec<_>>(), [raid_fate::handle(all[0])]);
}

#[test]
fn same_tick_sword_hits_apply_before_downed_roll() {
    let (mut camp, mut m) = raided(20);
    let all = uuids(&camp);
    for &u in &all {
        m.raid.hits.insert(u, vec![HitCtx { weapon: Some("minecraft:diamond_sword".into()), kind: crate::core::body::Damage::Cut, amount: 8.0, enchanted: true }]);
        m.raid.health.insert(u, 5.0);
    }
    at(&mut camp, &mut m, 1010);
    assert!(m.raid.killed.len() > camp.raid_ai.fates.downed.len(), "diamond sword kills most: {}", m.raid.killed.len());
    assert!(m.raid.hits.is_empty());
}

#[test]
fn carried_ally_does_not_bleed_out_and_dismounts_on_heal_or_carrier_down() {
    let (mut camp, mut m) = raided(4);
    let all = uuids(&camp);
    let (carrier, ally, carrier2, ally2) = (all[0], all[1], all[2], all[3]);
    lay(&mut camp, &mut m, ally);
    lay(&mut camp, &mut m, ally2);
    camp.raid_ai.fates.carrying.push((carrier, ally));
    camp.raid_ai.fates.carrying.push((carrier2, ally2));

    // Past BLEED_OUT: neither carried ally bleeds out while carried.
    at(&mut camp, &mut m, 1000 + BLEED_OUT + 10);
    assert!(m.raid.killed.is_empty());

    // Healing ally dismounts it and clears its carrying entry.
    m.raid.health.insert(ally, 20.0);
    at(&mut camp, &mut m, 1000 + BLEED_OUT + 20);
    assert!(!camp.raid_ai.fates.is_down(ally));
    assert!(!camp.raid_ai.fates.carrying.iter().any(|c| c.1 == ally));
    assert!(m.raid.dismounted.contains(&ally));

    // Downing carrier2 dismounts ally2 and clears carrying so ally2 can now bleed out.
    camp.raid_ai.fates.rolled.insert(carrier2);
    m.raid.health.insert(carrier2, 5.0);
    at(&mut camp, &mut m, 1000 + BLEED_OUT + 30);
    assert!(camp.raid_ai.fates.is_down(carrier2));
    assert!(camp.raid_ai.fates.carrying.is_empty());
    assert!(m.raid.dismounted.contains(&ally2));
    assert!(m.raid.killed.contains(&ally2));
}

#[test]
fn loot_spills_on_capture_and_raid_end() {
    let (mut camp, mut m) = raided(4);
    let all = uuids(&camp);
    lay(&mut camp, &mut m, all[0]);
    camp.raid_ai.fates.loot.push(raid_fate::Loot { carrier: all[0], items: vec![("minecraft:bread".into(), 12)] });
    assert!(raid_fate::captured(&mut camp, all[0]));
    at(&mut camp, &mut m, 1010);
    assert_eq!(m.raid.spilled, [(camp.center, "minecraft:bread".to_owned(), 12)]);

    m.raid.spilled.clear();
    m.raid.raiders.get_mut(&all[1]).unwrap().1 = [18.5, 64.0, 2.5];
    camp.raid_ai.fates.loot.push(raid_fate::Loot { carrier: all[1], items: vec![("minecraft:coal".into(), 7)] });
    raid_run::end(&mut camp, &mut m, raid_run::Ending::Nightfall);
    assert_eq!(m.raid.spilled, [([18, 64, 2], "minecraft:coal".to_owned(), 7)]);
    assert!(camp.raid_ai.fates.loot.is_empty());
}

#[test]
fn raider_death_leaves_blood_3_once() {
    use crate::core::filth::Kind as Filth;

    let (mut camp, mut m) = raided(4);
    let all = uuids(&camp);
    let fell = Some([30.5, 64.0, 0.5]);
    assert!(raid_fate::died(&mut camp, all[0], "foundry_settlements:barbarian", fell, 1100));
    assert!(!raid_fate::died(&mut camp, all[0], "foundry_settlements:barbarian", fell, 1100));
    camp.filth_tick(&mut m);
    assert_eq!(m.filth_at([30, 64, 0]), Some((Filth::Blood, raid_fate::DEATH_BLOOD)));
    assert!(!raid_fate::died(&mut camp, 999_999, "foundry_settlements:barbarian", fell, 1100));
    camp.filth_tick(&mut m);
    assert_eq!(m.filth_at([30, 64, 0]), Some((Filth::Blood, raid_fate::DEATH_BLOOD)));
}

#[test]
fn torch_carrier_death_leaves_fuel_and_blood() {
    use crate::core::filth::Kind as Filth;
    use crate::core::raid_fire_units::TorchCarrier;

    let (mut camp, mut m) = raided(4);
    let all = uuids(&camp);
    camp.raid_ai.fire.torches.push(TorchCarrier { uuid: all[0], ..TorchCarrier::default() });
    assert!(raid_fate::died(&mut camp, all[0], "foundry_settlements:barbarian", Some([30.5, 64.0, 0.5]), 1100));
    camp.filth_tick(&mut m);
    assert_eq!(m.filth_at([30, 64, 0]), Some((Filth::Fuel, 1)));
    assert_eq!(m.filth_at([31, 64, 0]), Some((Filth::Blood, raid_fate::DEATH_BLOOD)));
}

#[test]
fn raider_hits_leave_blood_about_thirty_five_percent_of_the_time() {
    use crate::core::filth::Kind as Filth;

    let (mut camp, mut m) = raided(4);
    let u = uuids(&camp)[0];
    let cell = [30, 64, 0];
    let mut drops = 0u32;
    for i in 0..200u64 {
        m.blocks.remove(&cell);
        m.thickness.remove(&cell);
        camp.filth.remove(cell);
        m.raid.hits.insert(u, vec![HitCtx::new(None, 4.0, crate::core::body::Damage::Blunt)]);
        at(&mut camp, &mut m, 1010 + i * 10);
        if m.filth_at(cell) == Some((Filth::Blood, 1)) {
            drops += 1;
        }
    }
    assert!((45..=95).contains(&drops), "drops={drops}");
}

#[test]
fn a_raider_leaves_one_body_in_a_raid_and_a_mob_body_outside_it() {
    use crate::core::raid_fate::lays_body;
    for kind in ["foundry_settlements:barbarian", "foundry_settlements:archerbarbarian", "minecraft:witch", crate::core::turned::ENTITY] {
        assert!(lays_body(kind, true), "{kind}");
        assert!(!lays_body(kind, false), "{kind}");
    }
    assert!(!lays_body("minecraft:cow", true));
}

#[test]
fn a_raider_its_wounds_put_down_lies_until_they_let_it_up() {
    let (mut camp, mut m) = raided(20);
    let lying = uuids(&camp)[0];
    camp.raid_ai.fates.rolled.insert(lying);
    m.raid.body_down.insert(lying);
    at(&mut camp, &mut m, 1010);
    assert!(camp.raid_ai.fates.is_down(lying) && m.raid.down.contains(&lying));
    at(&mut camp, &mut m, 1100);
    assert!(camp.raid_ai.fates.is_down(lying), "full health does not lift it");
    m.raid.body_down.remove(&lying);
    at(&mut camp, &mut m, 1110);
    assert!(!camp.raid_ai.fates.is_down(lying) && !m.raid.down.contains(&lying));
}
