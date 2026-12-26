//! GEAR (#853): the combat devices in a camp: who wears them, wards and smoke under fire, rods, launchers, rocketeers.

use super::*;
use crate::core::draft::DraftOrder;
use crate::core::garments::Quality;
use crate::core::jobs::Action;
use crate::core::raid_fate;
use crate::core::raids::{self, Culture, Phase, Start};
use crate::core::shield_belt::{self, Ward};
use crate::core::traders;
use crate::core::utility_gear::*;

const OWNER: u128 = 7;
const NOW: u64 = 1_000;

fn wear(camp: &mut Camp, i: usize, gear: Gear) {
    let ward = Ward { energy: shield_belt::CAPACITY, since: 0, broken: false };
    camp.colonists[i].utility = Some(Worn { gear, quality: Quality::Normal, used: 0, ward });
}

fn camp(n: usize) -> (Camp, Mock) {
    let mut m = Mock { online: vec![OWNER], time: NOW, ..Mock::default() };
    let camp = camp_with(n, &mut m);
    (camp, m)
}

fn blow(source: &str, raw: f32, from: Vec3) -> Hit {
    Hit { raw, fin: raw, source: source.into(), weapon: None, attacker: None, part: None, ray: None, height: None, aim: None, from: Some(from), struck_as: None }
}

/// The first colonist drafted, ten blocks from a raid of `n` barbarians.
fn raided(n: u32) -> (Camp, Mock, Vec<u128>) {
    let (mut camp, mut m) = camp(3);
    for i in 0..8 {
        let origin = [i * 6, 64, 0];
        camp.workplaces.push(Workplace { id: i as u32 + 1, work: Work::Build, tier: 1, origin, rot: 0, station: origin, upgrading: None, style: None, building: String::new() });
    }
    camp.raids.beds = 8;
    m.raid.on = true;
    assert_eq!(raids::start(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(n)), Start::Started);
    camp.raids.active.as_mut().unwrap().phase = Phase::Raiding;
    for r in m.raid.raiders.values_mut() {
        r.1 = [10.5, 64.0, 0.5];
    }
    m.pos.insert(camp.colonists[0].id, [0.5, 64.0, 0.5]);
    camp.draft(OWNER, camp.colonists[0].id, true, false).unwrap();
    let all = camp.raids.active.iter().flat_map(|a| &a.points).flat_map(|p| p.members.iter().map(|m| m.uuid)).collect();
    (camp, m, all)
}

/// A finished building of `blocks`, standing in the world.
fn standing(camp: &mut Camp, m: &mut Mock, blocks: &[(Pos, &str)]) {
    let parts = blocks.iter().map(|(at, block)| crate::core::blueprint::Part { at: *at, block: (*block).into(), item: (*block).into(), facing: None, props: Vec::new() }).collect();
    let blueprint = crate::core::blueprint::Blueprint { name: "test".into(), parts, style: None, graves: Vec::new(), volume: None };
    camp.orders.push(crate::core::camp::BuildOrder {
        id: 900,
        blueprint,
        origin: [0, 0, 0],
        rot: 0,
        staging: None,
        urgent: false,
        done: true,
        clear: false,
        builders: Vec::new(),
        reserve: None,
        stage: Default::default(),
        kind: crate::core::construction::Kind::Build,
        priority: 0,
        claimed_by: None,
        claimed_hut: None,
        ghosts: false,
        clear_total: 0,
        fill_total: 0,
    });
    for (at, block) in blocks {
        m.blocks.insert(*at, BlockView::Block { id: (*block).into(), mature: false });
        assert!(camp.footprint(*at).is_some());
    }
}

fn order(camp: &mut Camp, uuid: u128) {
    camp.colonists[0].draft_order = Some(DraftOrder::Attack { uuid, handle: uuid as u64 });
}

fn run(camp: &mut Camp, m: &mut Mock, ticks: u64) {
    for _ in 0..ticks {
        m.time += 1;
        let now = m.time;
        camp.gear_tick(m, now);
    }
}

// ---- The ward

#[test]
fn a_ward_keeps_shots_out_and_lets_blows_in() {
    let (mut camp, mut m) = camp(1);
    wear(&mut camp, 0, Gear::WardBelt);
    camp.apply_hits(0, &mut m, vec![blow("minecraft:arrow", 6.0, [9.0, 64.0, 0.0])], NOW);
    assert!(camp.colonists[0].body.is_unhurt());
    camp.apply_hits(0, &mut m, vec![blow("minecraft:mob_attack", 6.0, [1.0, 64.0, 0.0])], NOW);
    assert!(!camp.colonists[0].body.is_unhurt());
    assert_eq!(camp.colonists[0].utility.as_ref().unwrap().ward.energy, 14.0, "the blow cost it nothing");
}

#[test]
fn a_broken_ward_lets_shots_in_until_it_is_back() {
    let (mut camp, mut m) = camp(1);
    wear(&mut camp, 0, Gear::WardBelt);
    camp.apply_hits(0, &mut m, vec![blow("minecraft:arrow", 25.0, [9.0, 64.0, 0.0])], NOW);
    assert!(camp.colonists[0].body.is_unhurt(), "the breaking shot is still stopped");
    assert!(!camp.warded(0, NOW + 1) && camp.warded(0, NOW + shield_belt::DOWNTIME));
    camp.apply_hits(0, &mut m, vec![blow("minecraft:arrow", 3.0, [9.0, 64.0, 0.0])], NOW + 1);
    assert!(!camp.colonists[0].body.is_unhurt());
    assert!(m.gear_fx.iter().any(|f| f.0 == GearFx::WardBreak));
}

#[test]
fn a_surge_breaks_the_ward_and_reaches_the_wearer() {
    let (mut camp, mut m) = camp(1);
    wear(&mut camp, 0, Gear::WardBelt);
    camp.apply_hits(0, &mut m, vec![blow(shield_belt::SURGE, 2.0, [1.0, 64.0, 0.0])], NOW);
    assert!(!camp.warded(0, NOW) && !camp.colonists[0].body.is_unhurt());
}

#[test]
fn a_ward_keeps_its_wearer_from_shooting_until_it_breaks() {
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:bow".into());
    m.cargo.entry(id).or_default().insert("minecraft:arrow".into(), 8);
    let foe = creature(9, "minecraft:zombie", [10.0, 64.0, 0.0], true);
    m.creatures.push(foe.clone());
    camp.rt.threats = vec![foe.clone()];
    camp.rt.last_tick = Some(NOW);
    camp.engage(0, &foe, NOW);
    wear(&mut camp, 0, Gear::WardBelt);
    let at = m.pos[&id];
    assert!(!camp.shoot_stage(0, &mut m, at, 9, NOW));
    assert!(!camp.shootable(0, &m, &foe) && camp.bow_draw_cue(id, NOW).is_none());
    camp.colonists[0].utility.as_mut().unwrap().ward = Ward { energy: 4.0, since: NOW + 600, broken: true };
    assert!(camp.shoot_stage(0, &mut m, at, 9, NOW));
    assert!(camp.shootable(0, &m, &foe) && camp.bow_draw_cue(id, NOW).is_some());
}

// ---- Smoke

#[test]
fn a_shot_bursts_the_satchel_once_and_smoke_spoils_the_next_ones() {
    let (mut camp, mut m) = camp(1);
    wear(&mut camp, 0, Gear::SmokeSatchel);
    let from = [12.0, 64.0, 0.0];
    camp.apply_hits(0, &mut m, vec![blow("minecraft:mob_attack", 0.1, from)], NOW);
    assert!(camp.smoke.is_empty(), "a blow does not burst it");
    camp.apply_hits(0, &mut m, vec![blow("minecraft:arrow", 0.1, from)], NOW);
    assert!(camp.colonists[0].utility.is_none(), "single use");
    assert_eq!(camp.smoke.len(), 1);
    let missed = (0..1_000).filter(|t| camp.gear_stops(0, &mut m, &blow("minecraft:arrow", 1.0, from), NOW + t)).count() as u64;
    assert!((SMOKE_MISS * 10 - 60..=SMOKE_MISS * 10 + 60).contains(&missed), "{missed}");
    run(&mut camp, &mut m, SMOKE_TICKS + 10);
    assert!(camp.smoke.is_empty(), "it blows away");
}

#[test]
fn a_drafted_colonist_bursts_the_satchel_on_order() {
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    wear(&mut camp, 0, Gear::SmokeSatchel);
    assert_eq!(camp.use_gear(&mut m, OWNER, id, false, NOW), Err(GearRefusal::NotDrafted));
    camp.draft(OWNER, id, true, false).unwrap();
    assert_eq!(camp.use_gear(&mut m, 0xBAD, id, false, NOW), Err(GearRefusal::NotAllowed));
    camp.ask_gear(OWNER, id);
    run(&mut camp, &mut m, 1);
    assert!(camp.smoke.len() == 1 && camp.colonists[0].utility.is_none());
}

#[test]
fn smoke_on_the_line_spoils_a_colonists_aim() {
    let (mut camp, _) = camp(1);
    camp.smoke.push(Smoke { at: [10.0, 65.0, 0.0], until: NOW + 100 });
    assert_eq!(camp.smoke_steady([0.0, 65.0, 0.0], [20.0, 65.0, 0.0]), SMOKE_AIM);
    assert_eq!(camp.smoke_steady([0.0, 65.0, 0.0], [5.0, 65.0, 0.0]), 1.0, "the cloud is behind the target");
    assert_eq!(camp.smoke_steady([0.0, 65.0, 9.0], [20.0, 65.0, 9.0]), 1.0, "and beside this one");
}

// ---- Rods

#[test]
fn a_stun_rod_downs_its_target_for_a_while_and_has_two_charges() {
    let (mut camp, mut m, all) = raided(4);
    let id = camp.colonists[0].id;
    wear(&mut camp, 0, Gear::StunRod);
    assert_eq!(camp.use_gear(&mut m, OWNER, id, false, NOW), Err(GearRefusal::NoTarget));
    for (k, &foe) in all[..2].iter().enumerate() {
        order(&mut camp, foe);
        let now = m.time;
        camp.use_gear(&mut m, OWNER, id, false, now).unwrap();
        assert_eq!(camp.use_gear(&mut m, OWNER, id, false, now), Err(GearRefusal::Busy));
        run(&mut camp, &mut m, 41);
        assert!(camp.raid_ai.fates.is_down(foe) && m.raid.down.contains(&foe));
        assert_eq!(camp.colonists[0].utility.as_ref().map(|u| u.used), (k == 0).then_some(1));
    }
    let up = camp.raid_ai.fates.downed[1].stunned.unwrap();
    m.time = up - up % 10 - 10;
    raid_fate::tick(&mut camp, &mut m);
    assert!(camp.raid_ai.fates.is_down(all[1]), "healthy, but still stunned");
    m.time = up + 10 - up % 10;
    raid_fate::tick(&mut camp, &mut m);
    assert!(!camp.raid_ai.fates.is_down(all[1]) && !m.raid.down.contains(&all[1]));
}

#[test]
fn a_rod_that_loses_its_target_keeps_the_charge() {
    let (mut camp, mut m, all) = raided(4);
    let id = camp.colonists[0].id;
    wear(&mut camp, 0, Gear::StunRod);
    order(&mut camp, all[0]);
    camp.use_gear(&mut m, OWNER, id, false, NOW).unwrap();
    m.raid.raiders.get_mut(&all[0]).unwrap().1 = [60.0, 64.0, 0.0];
    run(&mut camp, &mut m, 50);
    assert!(!camp.raid_ai.fates.is_down(all[0]) && !camp.gear_aiming(id));
    assert_eq!(camp.colonists[0].utility.as_ref().unwrap().used, 0);
    assert_eq!(camp.use_gear(&mut m, OWNER, id, false, NOW), Err(GearRefusal::OutOfReach));
}

#[test]
fn a_frenzy_rod_turns_a_raider_on_its_own_for_a_time() {
    let (mut camp, mut m, all) = raided(4);
    let id = camp.colonists[0].id;
    wear(&mut camp, 0, Gear::FrenzyRod);
    order(&mut camp, all[0]);
    camp.use_gear(&mut m, OWNER, id, false, NOW).unwrap();
    run(&mut camp, &mut m, 60);
    let foe = m.turned[&all[0]].expect("someone to fight");
    assert!(foe != all[0] && all.contains(&foe));
    assert!(raid_fate::out_of_action(&camp, all[0]), "it no longer marches");
    run(&mut camp, &mut m, FRENZY_TICKS);
    assert!(camp.raid_ai.frenzied.is_empty() && !m.turned.contains_key(&all[0]));
}

#[test]
fn a_burnt_brain_is_no_deadly_wound() {
    let mut wounds = crate::core::raider_body::Wounds::new();
    wounds.burn_brain();
    assert!(!wounds.body.is_unhurt() && wounds.body.death().is_none());
}

// ---- Launchers

#[test]
fn a_launcher_is_used_up_and_its_rockets_go_off_at_the_target() {
    for (gear, blasts) in [(Gear::TripleLauncher, 3), (Gear::SiegeLauncher, 1)] {
        let (mut camp, mut m, all) = raided(4);
        let (id, uuid) = (camp.colonists[0].id, camp.colonists[0].uuid);
        standing(&mut camp, &mut m, &[([10, 64, 1], "minecraft:stone"), ([10, 64, -1], "minecraft:stone")]);
        wear(&mut camp, 0, gear);
        order(&mut camp, all[0]);
        camp.use_gear(&mut m, OWNER, id, false, NOW).unwrap();
        assert!(m.gear_fx.iter().any(|f| f.0 == GearFx::RocketWarning));
        run(&mut camp, &mut m, 61);
        assert!(camp.colonists[0].utility.is_none(), "single use");
        run(&mut camp, &mut m, 60);
        assert_eq!(m.blasts.len(), blasts);
        let broken = m.raid.broken.len();
        assert!(camp.rt.gear.rockets.is_empty());
        assert!(m.blasts.iter().all(|b| (b.at[0] - 10.5).abs() < 5.0 && b.shooter == uuid && b.colony == camp.colony_id && !b.hostile), "{:?}", m.blasts);
        assert_eq!(broken, 0, "a colonist's rocket breaks no building");
        camp.rt.gear.rockets = rockets(gear, [0.5, 65.0, 0.5], [10.5, 64.8, 0.5], all[0], true);
        run(&mut camp, &mut m, 60);
        assert!(!m.raid.broken.is_empty(), "a raider's does, at the same spot");
    }
}

#[test]
fn a_wall_stops_a_rocket() {
    let (mut camp, mut m, all) = raided(4);
    let id = camp.colonists[0].id;
    wear(&mut camp, 0, Gear::SiegeLauncher);
    order(&mut camp, all[0]);
    camp.use_gear(&mut m, OWNER, id, false, NOW).unwrap();
    for y in 64..68 {
        for z in -2..3 {
            m.blocks.insert([5, y, z], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
    run(&mut camp, &mut m, 120);
    assert!(m.blasts.len() == 1 && m.blasts[0].at[0] < 5.0, "{:?}", m.blasts);
}

#[test]
fn a_big_raid_brings_a_rocketeer_who_warns_before_firing() {
    let (mut small, mut m, _) = raided(ROCKETEER_RAID - 1);
    run(&mut small, &mut m, 1);
    assert!(small.raid_ai.rockets.list.is_empty());

    let (mut camp, mut m, _) = raided(ROCKETEER_RAID);
    run(&mut camp, &mut m, 1);
    let who = camp.raid_ai.rockets.list[0].uuid;
    camp.rt.jail.notes.clear();
    for other in [Struck::Player(0xBAD), Struck::Colonist(0xBAD), Struck::Faction(1), Struck::Guest] {
        m.foes.insert(who, ([0.5, 64.0, 0.5], other));
        run(&mut camp, &mut m, 10);
        assert!(camp.raid_ai.rockets.list[0].aim.is_none(), "{other:?} is no part of this raid");
    }
    m.foes.insert(who, ([0.5, 64.0, 0.5], Struck::Player(OWNER)));
    run(&mut camp, &mut m, 10);
    let aim = camp.raid_ai.rockets.list[0].aim.expect("it aims");
    assert!(m.raid.glowing.contains(&who) && camp.rt.jail.notes.iter().any(|n| n.key == "message.foundry_settlements.rocket_warning"));
    let wait = aim.fire_at - m.time - 1;
    assert!(wait + 1 >= ROCKETEER_WARMUP - 1);
    run(&mut camp, &mut m, wait);
    assert!(camp.rt.gear.rockets.is_empty() && m.blasts.is_empty());
    run(&mut camp, &mut m, 60);
    assert!(!m.blasts.is_empty() && m.blasts.iter().all(|b| b.shooter == who && b.hostile));
    assert!(camp.raid_ai.rockets.list.is_empty(), "one shot each");
}

#[test]
fn a_fallen_rocketeer_drops_the_launcher() {
    let (mut camp, mut m, _) = raided(ROCKETEER_RAID);
    run(&mut camp, &mut m, 1);
    let r = camp.raid_ai.rockets.list[0].clone();
    raid_fate::died(&mut camp, r.uuid, "foundry_settlements:barbarian", Some([10.5, 64.0, 0.5]), m.time);
    assert!(camp.raid_ai.rockets.list.is_empty());
    run(&mut camp, &mut m, 10);
    assert!(camp.gear_drops.is_empty());
    assert_eq!(m.raid.spilled, [([10, 64, 0], r.gear.item().to_owned(), 1)]);
}

#[test]
fn a_raiders_rocket_breaks_only_what_raiders_may_break_of_the_colony() {
    let (mut camp, mut m, all) = raided(4);
    standing(&mut camp, &mut m, &[([10, 64, 1], "minecraft:stone"), ([10, 64, -1], "minecraft:obsidian"), ([11, 64, 1], "minecraft:ender_chest")]);
    // The neighbour's wall: no building of this settlement.
    m.blocks.insert([9, 64, 1], BlockView::Block { id: "minecraft:stone".into(), mature: false });
    camp.rt.gear.rockets = rockets(Gear::SiegeLauncher, [0.5, 65.0, 0.5], [10.5, 64.8, 0.5], all[0], true);
    run(&mut camp, &mut m, 60);
    assert_eq!(m.raid.broken, [[10, 64, 1]]);
}

#[test]
fn a_launcher_waits_for_players_who_are_no_enemies_to_clear_the_blast() {
    const STRANGER: u128 = 0xBAD;
    let (mut camp, mut m, all) = raided(4);
    let id = camp.colonists[0].id;
    wear(&mut camp, 0, Gear::SiegeLauncher);
    order(&mut camp, all[0]);
    m.bystanders = vec![(STRANGER, [14.0, 64.0, 0.5])];
    assert_eq!(camp.use_gear(&mut m, OWNER, id, false, NOW), Err(GearRefusal::Bystander));
    camp.rt.gear.enemies.insert(STRANGER);
    camp.use_gear(&mut m, OWNER, id, false, NOW).unwrap();
    m.bystanders.push((OWNER, [8.0, 64.0, 0.5]));
    run(&mut camp, &mut m, 120);
    assert!(m.blasts.is_empty() && camp.colonists[0].utility.is_some(), "called off, the launcher kept");
}

#[test]
fn a_target_out_of_the_loaded_world_costs_no_charge() {
    let (mut camp, mut m, all) = raided(ROCKETEER_RAID);
    let id = camp.colonists[0].id;
    wear(&mut camp, 0, Gear::SiegeLauncher);
    order(&mut camp, all[0]);
    camp.use_gear(&mut m, OWNER, id, false, NOW).unwrap();
    run(&mut camp, &mut m, 1);
    let rocketeer = camp.raid_ai.rockets.list[0].uuid;
    m.raid.raiders.clear();
    run(&mut camp, &mut m, 120);
    assert!(m.blasts.is_empty() && !camp.gear_aiming(id) && camp.colonists[0].utility.is_some());
    let now = m.time;
    assert_eq!(camp.use_gear(&mut m, OWNER, id, false, now), Err(GearRefusal::NoTarget));
    assert_eq!(camp.raid_ai.rockets.list[0].uuid, rocketeer, "an unloaded raider keeps its launcher");
}

#[test]
fn a_new_order_calls_a_warm_up_off() {
    let (mut camp, mut m, all) = raided(4);
    let id = camp.colonists[0].id;
    wear(&mut camp, 0, Gear::StunRod);
    order(&mut camp, all[0]);
    camp.use_gear(&mut m, OWNER, id, false, NOW).unwrap();
    camp.order_attack(&m, OWNER, all[0], false).unwrap();
    assert!(camp.gear_aiming(id), "the same target again changes nothing");
    camp.order_move(&m, OWNER, [2, 64, 0], false).unwrap();
    assert!(!camp.gear_aiming(id));
    assert_eq!(camp.colonists[0].utility.as_ref().unwrap().used, 0);
}

#[test]
fn the_stunned_leave_with_the_raid_and_the_wounded_stay() {
    let (mut camp, mut m, all) = raided(4);
    for &u in &all[..2] {
        raid_fate::stun(&mut camp, &mut m, u, NOW);
    }
    m.raid.health.insert(all[1], 1.0);
    crate::core::raid_run::end(&mut camp, &mut m, crate::core::raid_run::Ending::Defeated);
    assert!(m.raid.removed.contains(&all[0]) && !camp.raid_ai.fates.is_down(all[0]));
    assert!(!m.raid.removed.contains(&all[1]) && camp.raid_ai.fates.is_down(all[1]));
}

// ---- Wearing them

#[test]
fn guards_fetch_a_belt_or_a_satchel_and_give_it_back() {
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    camp.colonists[0].priorities.set(Work::Guard, 0);
    stock(&mut m, Gear::WardBelt.item(), 1);
    stock(&mut m, Gear::SmokeSatchel.item(), 1);
    camp.rt.stockpiles = vec![STOCK];
    m.gear_data.insert(Gear::WardBelt.item().into(), (Quality::Excellent, 0));
    assert!(camp.plan_device(0, &m, NOW).is_none(), "no guard, no device");
    camp.colonists[0].hired = Some(Work::Guard);
    let task = camp.plan_device(0, &m, NOW).unwrap();
    assert!(task.stages.iter().any(|s| s.action == Action::WearGear { gear: Gear::WardBelt }));
    m.cargo.entry(id).or_default().insert(Gear::WardBelt.item().into(), 1);
    camp.do_wear_gear(0, &mut m, Gear::WardBelt, NOW).unwrap();
    let worn = camp.colonists[0].utility.clone().unwrap();
    assert_eq!((worn.gear, worn.quality), (Gear::WardBelt, Quality::Excellent));
    assert!(worn.ward.level(worn.quality, NOW) < shield_belt::capacity(worn.quality) / 2.0, "a belt just put on is not full");
    m.equipment.entry(id).or_default().insert(Slot::MainHand, "minecraft:bow".into());
    let task = camp.plan_device(0, &m, NOW).unwrap();
    assert!(task.stages.iter().any(|s| s.action == Action::WearGear { gear: Gear::SmokeSatchel }), "an archer takes smoke");
    camp.choose_gear(id, GearChoice::Nothing).unwrap();
    let task = camp.plan_device(0, &m, NOW).unwrap();
    assert_eq!(task.stages[0].action, Action::ShedGear);
    camp.do_shed_gear(0, &mut m).unwrap();
    assert!(camp.colonists[0].utility.is_none() && m.cargo[&id][Gear::WardBelt.item()] == 1);
}

#[test]
fn a_used_rod_keeps_its_count_when_put_away() {
    let (mut camp, mut m) = camp(1);
    wear(&mut camp, 0, Gear::StunRod);
    camp.colonists[0].utility.as_mut().unwrap().used = 1;
    camp.do_shed_gear(0, &mut m).unwrap();
    camp.do_wear_gear(0, &mut m, Gear::StunRod, NOW).unwrap();
    assert_eq!(camp.colonists[0].utility.as_ref().unwrap().used, 1);
}

#[test]
fn those_incapable_of_violence_take_only_what_protects() {
    let (mut camp, _) = camp(1);
    let id = camp.colonists[0].id;
    camp.colonists[0].disabled_work = 1 << Work::Guard.index();
    assert!(camp.colonists[0].incapable_of_violence());
    for choice in GearChoice::ALL {
        let harmful = matches!(choice, GearChoice::Only(g) if g.is_weapon());
        assert_eq!(camp.choose_gear(id, choice).is_err(), harmful, "{choice:?}");
    }
    camp.colonists[0].gear_choice = GearChoice::Auto;
    for _ in 0..GearChoice::ALL.len() {
        camp.cycle_gear(id, false);
        assert!(!matches!(camp.colonists[0].gear_choice, GearChoice::Only(g) if g.is_weapon()));
    }
}

#[test]
fn the_dead_drop_their_device() {
    let (mut camp, mut m) = camp(2);
    wear(&mut camp, 0, Gear::FrenzyRod);
    camp.colonists[0].utility.as_mut().unwrap().used = 1;
    camp.died(camp.colonists[0].id, "minecraft:arrow", [3, 64, 3], NOW);
    assert_eq!(camp.gear_drops, [GearDrop { at: [3, 64, 3], gear: Gear::FrenzyRod, quality: Quality::Normal, used: 1 }]);
    run(&mut camp, &mut m, 10);
    assert_eq!(m.raid.spilled, [([3, 64, 3], Gear::FrenzyRod.item().to_owned(), 1)]);
}

#[test]
fn a_used_or_dropped_device_is_saved_at_once() {
    let changed = |camp: &mut Camp| std::mem::take(&mut camp.rt.gear.changed);
    let (mut camp, mut m, all) = raided(4);
    let id = camp.colonists[0].id;
    wear(&mut camp, 0, Gear::StunRod);
    order(&mut camp, all[0]);
    camp.use_gear(&mut m, OWNER, id, false, NOW).unwrap();
    assert!(!changed(&mut camp), "nothing is spent yet");
    run(&mut camp, &mut m, 41);
    assert!(changed(&mut camp), "a charge");
    wear(&mut camp, 0, Gear::SmokeSatchel);
    let now = m.time;
    camp.use_gear(&mut m, OWNER, id, false, now).unwrap();
    assert!(changed(&mut camp), "a satchel");
    wear(&mut camp, 0, Gear::FrenzyRod);
    camp.drop_gear(0, [3, 64, 3]);
    assert!(changed(&mut camp));
    // The camp step cannot drop anything; the server tick end can.
    m.busy = true;
    run(&mut camp, &mut m, 20);
    assert!(camp.gear_drops.len() == 1 && !changed(&mut camp));
    m.busy = false;
    camp.land_gear(&mut m);
    assert!(camp.gear_drops.is_empty() && changed(&mut camp));
}

#[test]
fn a_kept_out_chest_gives_no_device() {
    let (mut camp, mut m) = camp(1);
    let chest = [2, 64, 2];
    m.blocks.insert(chest, BlockView::Block { id: "minecraft:chest".into(), mature: false });
    add(m.containers.entry(chest).or_default(), Gear::WardBelt.item(), 1);
    camp.colony_chests.known.insert(chest);
    camp.rt.stockpiles = vec![chest];
    camp.colonists[0].hired = Some(Work::Guard);
    assert!(camp.plan_device(0, &m, NOW).is_some());
    camp.rt.reserved.clear();
    camp.rt.gear.checked.clear();
    camp.colony_chests.toggle_keep_out(chest);
    assert!(camp.plan_device(0, &m, NOW).is_none());
}

#[test]
fn only_those_who_may_command_choose_and_use_devices_and_they_alone_hear_a_refusal() {
    use crate::core::permissions::Rank;
    use crate::core::screens::{Click, may_click};
    const FRIEND: u128 = 0xF00;
    let (mut camp, mut m) = camp(1);
    let id = camp.colonists[0].id;
    camp.permissions.set_rank(FRIEND, Rank::Friend);
    assert!(!may_click(&camp, FRIEND, &Click::Device { id }) && may_click(&camp, OWNER, &Click::Device { id }));
    wear(&mut camp, 0, Gear::SmokeSatchel);
    camp.draft(OWNER, id, true, false).unwrap();
    camp.ask_gear(FRIEND, id);
    assert!(camp.rt.gear.asked.is_empty());
    assert_eq!(camp.rt.gear.answers, [(FRIEND, GearRefusal::NotAllowed.line())]);
    run(&mut camp, &mut m, 10);
    assert!(camp.smoke.is_empty() && camp.rt.jail.notes.is_empty());
}

// ---- Trade, save, data

#[test]
fn rods_and_launchers_are_rare_and_with_the_right_trader() {
    let brings = |kind, seed| traders::make_offers(kind, seed).into_iter().filter_map(|o| Gear::of_item(&o.item)).filter(|g| g.is_weapon()).collect::<Vec<_>>();
    let (mut rods, mut launchers) = (Vec::new(), Vec::new());
    for k in 0..800u64 {
        let seed = k.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        rods.extend(brings(traders::Kind::Exotic, seed));
        launchers.extend(brings(traders::Kind::Combat, seed));
        assert!(brings(traders::Kind::Bulk, seed).is_empty() && brings(traders::Kind::Slaver, seed).is_empty());
    }
    assert!((40..=130).contains(&rods.len()) && rods.iter().all(|g| !g.is_launcher()), "{}", rods.len());
    assert!((40..=130).contains(&launchers.len()) && launchers.iter().all(|g| g.is_launcher()), "{}", launchers.len());
    for gear in Gear::ALL {
        assert!(traders::buy_price(gear.item(), 1, 1).is_some(), "{gear:?}");
    }
}

#[test]
fn a_save_from_before_devices_loads_and_a_new_one_keeps_them() {
    let (mut camp, _) = camp(1);
    let plain = serde_json::to_value(&camp).unwrap();
    for key in ["smoke", "gear_drops"] {
        assert!(plain.get(key).is_none(), "{key}");
    }
    assert!(plain["colonists"][0].get("utility").is_none() && plain["colonists"][0].get("gear_choice").is_none());
    let mut old = plain.clone();
    let ai = old["raid_ai"].as_object_mut().unwrap();
    ai.remove("rockets");
    let old: Camp = serde_json::from_value(old).unwrap();
    assert!(old.colonists[0].utility.is_none() && old.smoke.is_empty() && old.raid_ai.rockets == Rocketeers::default());

    wear(&mut camp, 0, Gear::StunRod);
    camp.colonists[0].gear_choice = GearChoice::Only(Gear::StunRod);
    camp.smoke.push(Smoke { at: [1.0; 3], until: 5 });
    camp.gear_drops.push(GearDrop { at: [1; 3], gear: Gear::WardBelt, quality: Quality::Good, used: 0 });
    camp.raid_ai.frenzied.push(Frenzy { uuid: 4, until: 9 });
    camp.raid_ai.rockets.list.push(Rocketeer { uuid: 5, gear: Gear::SiegeLauncher, aim: Some(RocketAim { to: [2.0; 3], fire_at: 8 }) });
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.colonists[0].utility, camp.colonists[0].utility);
    assert_eq!(back.colonists[0].gear_choice, camp.colonists[0].gear_choice);
    assert_eq!((back.smoke, back.gear_drops, back.raid_ai), (camp.smoke, camp.gear_drops, camp.raid_ai));
}

#[test]
fn gear_data_assets_and_lang_exist() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    let tab = read("data/foundry_settlements/sunrise/creative_tab/main.json");
    let langs = ["en_us", "de_de", "ar_sa", "tr_tr"].map(|l| read(&format!("assets/foundry_settlements/lang/{l}.json")));
    for gear in Gear::ALL {
        let id = super::short(gear.item());
        let item: serde_json::Value = serde_json::from_str(&read(&format!("data/foundry_settlements/sunrise/item/{id}.json"))).unwrap();
        if let Some(n) = gear.charges().filter(|n| *n > 1) {
            assert_eq!(item["components"]["minecraft:max_damage"], n, "{id}");
        }
        read(&format!("assets/foundry_settlements/items/{id}.json"));
        read(&format!("assets/foundry_settlements/models/item/{id}.json"));
        assert!(root.join(format!("assets/foundry_settlements/textures/item/{id}.png")).is_file(), "{id}");
        assert!(tab.contains(gear.item()));
        assert!(langs.iter().all(|l| l.contains(&format!("\"item.foundry_settlements.{id}\""))));
        assert_eq!(GearChoice::parse(id), Some(GearChoice::Only(gear)));
    }
    for made in ["ward_belt", "smoke_satchel"] {
        read(&format!("data/foundry_settlements/recipe/{made}.json"));
        assert!(crate::core::fabrication::product(&format!("foundry_settlements:{made}")).is_some());
    }
    read("data/foundry_settlements/damage_type/static_surge.json");
}
