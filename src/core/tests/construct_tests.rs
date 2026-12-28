//! MECHS (#862): the Clockwork Remnant's squads and when they come (#921), immunity, shock and husks (#920).

use super::*;
use crate::core::bills::{Bench, BillMode};
use crate::core::camp::Workplace;
use crate::core::fabrication::{self, Product};
use crate::core::factions::FactionKind;
use crate::core::health::{CreatureBody, HealthData, Stage};
use crate::core::mobs::constructs::{self as cx, ADAPT, ARC_MARKSMAN, BLADE_STALKER, COMPONENT, DREADNOUGHT_GOLEM, HEAVY_STUN, MIN_POINTS, MIN_WEALTH, SHOCK_CHARGE, SIEGE_BOMBARD, STUN};
use crate::core::raids::{self, Culture, Horde, Phase, Start};
use crate::core::storyteller::POINTS_PER_RAIDER;
use crate::core::timing::MC_DAY as DAY;
use crate::core::wealth::SettlementWealth;
use crate::core::{prison, raid_fate, raid_run, raiders};

const OWNER: u128 = 0xB0B;
const NOW: u64 = 1_000 * DAY;
const STEEL: &str = "foundry_settlements:steel";
const KINDS: [&str; 4] = [BLADE_STALKER, ARC_MARKSMAN, SIEGE_BOMBARD, DREADNOUGHT_GOLEM];

fn colony(people: u32, wealth: f32) -> Camp {
    let mut camp = Camp::new(OWNER, "Brassfield", [0, 64, 0]);
    for i in 0..people {
        camp.enlist(u128::from(i) + 1, &format!("C{i}"), 0);
        let origin = [i as i32 * 6, 64, 0];
        camp.workplaces.push(Workplace { id: i + 1, work: Work::Build, tier: 1, origin, rot: 0, station: origin, upgrading: None, style: None, building: String::new() });
    }
    camp.raids.beds = people;
    camp.story.since = NOW - 40 * DAY;
    camp.story.adapted_at = NOW;
    camp.story.wealth = SettlementWealth { items: wealth, ..Default::default() };
    camp
}

fn world() -> Mock {
    let mut m = Mock { online: vec![OWNER], time: NOW, ..Mock::default() };
    m.raid.on = true;
    m
}

/// A raid of `n` constructs, fighting.
fn raided(n: u32) -> (Camp, Mock) {
    let (mut camp, mut m) = (colony(8, 0.0), world());
    assert_eq!(raids::start(&mut camp, &mut m, true, Some(Culture::Construct), Some(n)), Start::Started);
    camp.raids.active.as_mut().unwrap().phase = Phase::Raiding;
    (camp, m)
}

fn members(camp: &Camp) -> Vec<(u128, String)> {
    camp.raids.active.as_ref().unwrap().points.iter().flat_map(|p| p.members.iter().map(|m| (m.uuid, m.kind.clone()))).collect()
}

// ---- squads

#[test]
fn a_squad_is_made_up_by_its_size_and_never_costs_more_than_its_points() {
    assert_eq!(cx::squad(1), Horde { melee: 1, archers: 0, chiefs: 0 });
    assert_eq!(cx::squad(16), Horde { melee: 8, archers: 6, chiefs: 2 });
    let kinds: Vec<_> = cx::members(&cx::squad(16)).collect();
    assert_eq!(KINDS.map(|k| kinds.iter().filter(|x| **x == k).count()), [8, 4, 2, 2]);
    for points in (100..12_000).step_by(37) {
        let n = cx::squad_size(points);
        assert!(cx::squad_cost(&cx::squad(n)) <= points, "{points}: {n}");
        assert!(cx::squad_cost(&cx::squad(n + 1)) > points, "{points}: {n} is too few");
    }
    assert_eq!(cx::squad_size(0), 1);
}

#[test]
fn a_planned_raid_buys_constructs_with_its_points_and_keeps_to_the_raider_cap() {
    let (mut camp, m) = (colony(8, 400_000.0), world());
    let points = camp.planned_points(NOW);
    let common = raids::amount_for_points(points, 0, 1.0);
    let (raid, _) = raids::plan(&camp, &m, true, Some(Culture::Construct), None, None).unwrap();
    let paid = cx::squad_size(common * POINTS_PER_RAIDER);
    assert_eq!(raid.amount, paid.min(camp.rt.raid_settings.max_raiders as u32));
    assert!(raid.amount < common, "each costs more than a common raider");
    for p in &raid.points {
        assert_eq!(p.horde, cx::squad(p.horde.total()));
    }
    camp.rt.raid_settings.max_raiders = 5;
    let (capped, adjust) = raids::plan(&camp, &m, true, Some(Culture::Construct), None, None).unwrap();
    assert_eq!(capped.amount, 5);
    assert!(adjust > 1.0, "what the cap keeps out makes the rest stronger");
}

#[test]
fn an_ark_wave_of_constructs_is_bought_with_the_points_of_its_share() {
    let (mut camp, m) = (colony(8, 400_000.0), world());
    camp.rt.raid_settings.max_raiders = 1_000;
    for share in [0.8, 2.0] {
        let (raid, _) = raids::plan_sized(&camp, &m, true, Some(Culture::Construct), raids::Size::Share(share), None).unwrap();
        let common = raids::amount_for_points(camp.raid_points(share, NOW), 0, 1.0);
        assert_eq!(raid.amount, cx::squad_size(common * POINTS_PER_RAIDER), "{share}");
        assert!(raid.points.iter().all(|p| p.horde == cx::squad(p.horde.total())), "{share}");
    }
}

#[test]
fn a_thinned_skyfall_landing_keeps_the_remnants_make_up() {
    use crate::core::raid_tactics::Tactic;
    let (mut camp, mut m) = (colony(8, 0.0), world());
    m.sky = true;
    assert_eq!(raids::start_as(&mut camp, &mut m, true, Some(Culture::Construct), Some(16), Some(Tactic::Skyfall)), Start::Started);
    let landing = camp.raids.active.as_mut().unwrap().landing.as_mut().unwrap();
    landing.thinned = true;
    m.time = landing.at;
    raid_run::tick(&mut camp, &mut m);
    let landed: Vec<String> = members(&camp).into_iter().map(|(_, kind)| kind).collect();
    assert_eq!(landed, cx::members(&cx::squad(12)).collect::<Vec<_>>());
}

#[test]
fn only_a_rich_strong_settlement_draws_them() {
    let rich = colony(8, 400_000.0);
    assert!(rich.planned_points(NOW) >= MIN_POINTS && cx::may_come(&rich, NOW));
    assert!(!cx::may_come(&colony(8, MIN_WEALTH - 1.0), NOW), "not rich enough");
    assert!(!cx::may_come(&colony(4, 0.0), NOW), "a starter colony");
    let small = colony(3, MIN_WEALTH);
    assert!(small.planned_points(NOW) < MIN_POINTS && !cx::may_come(&small, NOW), "rich, but not strong enough");
    let mut plain = colony(8, 400_000.0);
    plain.rt.rules.storyteller = false;
    assert!(!cx::may_come(&plain, NOW), "nothing counts wealth without the storyteller");
    let mut omen = colony(8, 400_000.0);
    omen.illagers.ominous = true;
    assert!(!cx::may_come(&omen, NOW), "a Bad Omen is the Illagers'");
}

#[test]
fn a_raid_in_four_is_theirs_and_none_against_a_poor_settlement() {
    let (rich, poor) = (colony(8, 400_000.0), colony(8, 5_000.0));
    let picked = |c: &Camp| (0..4_000).filter(|&seed| cx::picks(c, NOW, seed)).count();
    assert!((800..1_200).contains(&picked(&rich)), "{}", picked(&rich));
    assert_eq!(picked(&poor), 0);
    let mut m = world();
    let culture = |c: &Camp, m: &Mock| raids::plan(c, m, true, None, None, None).unwrap().0;
    let mut came = 0;
    for day in 0..60 {
        m.time = NOW + day * DAY;
        let raid = culture(&rich, &m);
        if raid.culture == Culture::Construct {
            came += 1;
            assert_eq!(raid.faction, Some(FactionKind::Clockwork.slot()));
        }
        assert_ne!(culture(&poor, &m).culture, Culture::Construct);
    }
    assert!((5..=28).contains(&came), "{came}");
}

#[test]
fn peace_stops_constructs_too() {
    let (camp, mut m) = (colony(8, 400_000.0), world());
    m.peaceful = true;
    assert_eq!(raids::plan(&camp, &m, true, Some(Culture::Construct), None, None).unwrap_err(), Start::CannotRaid);
}

#[test]
fn a_construct_squad_has_no_witches_beasts_or_armour_pieces() {
    let units: Vec<_> = raiders::units(Culture::Construct, &[cx::squad(24)], 5, 24).into_iter().flatten().collect();
    assert_eq!(units.len(), 24);
    assert!(units.iter().all(|u| cx::is_construct(u.kind) && u.rider.is_none() && !u.elite));
    for kind in KINDS {
        assert!(raiders::loadout(kind, 5, true).armour.iter().all(Option::is_none), "{kind}");
    }
}

#[test]
fn each_construct_has_its_own_role() {
    let [stalker, marksman, bombard, golem] = KINDS.map(|k| raiders::stats(k, 0, 1.0, false).unwrap());
    let common = raiders::stats("foundry_settlements:barbarian", 0, 1.0, false).unwrap();
    assert!(stalker.speed > common.speed && stalker.damage > common.damage && stalker.health < common.health);
    assert!(bombard.speed < common.speed && golem.speed < bombard.speed);
    assert!(golem.health >= 5.0 * common.health && golem.armour > bombard.armour && bombard.armour > marksman.armour);
    let [rifle, mortar] = [ARC_MARKSMAN, SIEGE_BOMBARD].map(|k| cx::shot_of(k).unwrap());
    assert!(rifle.speed > mortar.speed && rifle.damage > mortar.damage && rifle.every < mortar.every);
    assert_eq!((cx::shot_of(BLADE_STALKER), cx::shot_of(DREADNOUGHT_GOLEM)), (None, None));
}

#[test]
fn a_construct_shot_lands_where_it_was_aimed() {
    let from = [0.5, 70.0, 0.5];
    for (kind, to) in [(ARC_MARKSMAN, [39.0, 65.0, 3.0]), (SIEGE_BOMBARD, [30.0, 74.0, -12.0]), (SIEGE_BOMBARD, [3.0, 60.0, 0.5])] {
        let speed = cx::shot_of(kind).unwrap().speed;
        let mut v = cx::aim(from, to, speed).unwrap_or_else(|| panic!("{kind} to {to:?}"));
        assert!(v.iter().map(|c| c * c).sum::<f64>().sqrt() <= speed + 1e-9);
        let (mut at, mut nearest) = (from, f64::MAX);
        for _ in 0..120 {
            at = [at[0] + v[0], at[1] + v[1], at[2] + v[2]];
            v = [v[0] * 0.99, v[1] * 0.99 - 0.05, v[2] * 0.99];
            nearest = nearest.min(at.iter().zip(to).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt());
        }
        assert!(nearest < 0.05, "{kind} to {to:?}: {nearest}");
    }
    assert_eq!(cx::aim(from, [400.0, 70.0, 0.0], 1.9), None, "out of reach");
}

// ---- immunity

#[test]
fn construct_health_files_use_the_plan_without_blood_or_pain() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/foundry_health");
    let read = |p: &str| std::fs::read_to_string(root.join(format!("{p}.json"))).unwrap_or_else(|e| panic!("{p}: {e}"));
    let texts: Vec<(String, String)> = std::iter::once("body/golem").chain(KINDS.map(crate::core::short)).map(|p| (p.to_owned(), read(p))).collect();
    let (data, problems) = HealthData::load(texts.iter().map(|(p, t)| ("foundry_settlements", p.as_str(), t.as_str())));
    assert!(problems.is_empty(), "{problems:?}");
    let plan = data.plan("foundry_settlements:golem").unwrap();
    assert!(!plan.bleeds);
    for kind in KINDS {
        let creature = data.creature(kind, || None).unwrap_or_else(|| panic!("{kind}"));
        let body = CreatureBody::from_plan("foundry_settlements:golem", plan, creature.health_scale(Stage::Adult));
        assert!(!body.bleeds, "{kind}");
        assert_eq!(body.pain(), 0.0, "{kind}");
    }
}

#[test]
fn constructs_shrug_off_poison_suffocation_heat_and_cold_but_not_blows() {
    for harm in ["minecraft:magic", "minecraft:wither", "minecraft:drown", "minecraft:in_wall", "minecraft:starve", "minecraft:freeze", "minecraft:on_fire", "minecraft:in_fire", "minecraft:hot_floor"] {
        assert!(cx::unfelt(harm), "{harm}");
    }
    for harm in ["minecraft:mob_attack", "minecraft:arrow", "minecraft:lava", "minecraft:explosion", "minecraft:player_attack", "minecraft:lightning_bolt", "minecraft:generic_kill", "minecraft:out_of_world"] {
        assert!(!cx::unfelt(harm), "{harm}");
    }
    for effect in ["minecraft:poison", "minecraft:wither", "minecraft:hunger", "minecraft:regeneration"] {
        assert!(cx::FLESH_EFFECTS.contains(&effect), "{effect}");
    }
    assert!(!cx::FLESH_EFFECTS.contains(&"minecraft:slowness"));
}

#[test]
fn a_fallen_construct_leaves_no_blood_body_or_captive() {
    let (mut camp, _) = raided(8);
    for (uuid, kind) in members(&camp) {
        assert_eq!(raid_fate::body_name(&kind), None);
        assert_eq!(prison::Kind::of_entity(&kind), None);
        assert!(raid_fate::died(&mut camp, uuid, &kind, Some([30.5, 64.0, 0.5]), NOW));
    }
    assert!(camp.corpses.is_empty());
    let blood = |c: &Camp| c.rt.filth.queue.iter().filter(|p| p.kind == crate::core::filth::Kind::Blood).count();
    assert_eq!(blood(&camp), 0);
    let (mut flesh, mut m) = (colony(8, 0.0), world());
    assert_eq!(raids::start(&mut flesh, &mut m, true, Some(Culture::Barbarian), Some(1)), Start::Started);
    let (uuid, kind) = members(&flesh).remove(0);
    assert!(raid_fate::died(&mut flesh, uuid, &kind, Some([30.5, 64.0, 0.5]), NOW));
    assert_eq!(blood(&flesh), 1, "flesh bleeds on the same ground");
}

#[test]
fn a_construct_shell_reaches_only_residents_colonists_and_attackers() {
    use crate::core::permissions::Rank;
    let mut camp = colony(2, 0.0);
    for (player, rank) in [(2, Rank::Officer), (3, Rank::Member), (4, Rank::Friend), (5, Rank::Visitor), (6, Rank::Hostile)] {
        camp.permissions.set_rank(player, rank);
    }
    let quarry = cx::Quarry::of(&camp, vec![50, 51]);
    let player = |id, uuid| cx::Target { id, living: true, player: Some(uuid) };
    let mob = |id| cx::Target { id, living: true, player: None };
    let thing = |id| cx::Target { id, living: false, player: None };
    let mut caught = vec![player(1, OWNER), player(2, 2), player(3, 3), player(4, 4), player(5, 5), player(6, 6), player(7, 7), mob(50), mob(51), mob(60), mob(61), thing(70), thing(50)];
    // The neutral player 7 and the foreign guard 61 shot at them; so did a cart's rider, not the cart 70.
    caught.retain(|t| quarry.holds(t, [7, 61, 70].contains(&t.id)));
    assert_eq!(caught, [player(1, OWNER), player(2, 2), player(3, 3), player(7, 7), mob(50), mob(51), mob(61)]);
    assert!(!cx::Quarry::default().holds(&player(1, OWNER), false), "a stray far from everyone fights nobody");
}

#[test]
fn a_construct_hunts_the_nearest_fair_foe_past_a_closer_bystander() {
    use crate::core::permissions::Rank;
    let mut camp = colony(1, 0.0);
    camp.permissions.set_rank(2, Rank::Member);
    camp.permissions.set_rank(3, Rank::Friend);
    let quarry = cx::Quarry::of(&camp, vec![50]);
    let player = |id, uuid, x| (cx::Target { id, living: true, player: Some(uuid) }, [x, 64.0, 0.0]);
    let colonist = (cx::Target { id: 50, living: true, player: None }, [12.0, 64.0, 0.0]);
    // A neutral player at 2 blocks, an ally at 4, the colonist at 12, a member at 20, the owner out of range.
    let seen = [player(1, OWNER, raiders::FOLLOW_RANGE + 1.0), player(2, 2, 20.0), colonist, player(3, 3, 4.0), player(4, 4, 2.0)];
    let hunted = |seen: &[(cx::Target, Vec3)], angry: &[u32]| quarry.foes([0.0, 64.0, 0.0], seen, |id| angry.contains(&id)).iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(hunted(&seen, &[]), [50, 2], "the bystanders are passed over");
    assert_eq!(hunted(&[seen[1], seen[3], seen[4]], &[]), [2], "with the colonist gone, the member behind them");
    assert_eq!(hunted(&seen, &[4]), [4, 50, 2], "the neutral one attacked");
    assert!(hunted(&seen[3..], &[]).is_empty(), "bystanders alone are no foes");
}

#[test]
fn the_clockwork_remnant_takes_no_gift_call_or_peace() {
    use crate::core::peace_talks;
    let id = FactionKind::Clockwork.slot();
    let mut camp = colony(4, 0.0);
    camp.factions = crate::core::factions::FactionBook::new(7);
    assert_eq!(camp.factions.gift(id, 10_000, NOW), 0.0);
    assert!(!camp.factions.can_call(id, NOW) && !camp.factions.call(id, NOW));
    assert_eq!(camp.factions.get(id).unwrap().goodwill, -100.0);
    for seed in 0..200 {
        camp.trade.events.peace_talks = None;
        assert!(peace_talks::invite(&mut camp, NOW, seed));
        assert_ne!(camp.trade.events.peace_talks.unwrap().faction, id);
    }
    camp.trade.events.peace_talks = None;
    camp.factions.list.retain(|f| f.id == id);
    assert!(!peace_talks::can_invite(&camp));
}

#[test]
fn constructs_never_lose_heart() {
    let (mut camp, mut m) = raided(12);
    raid_fate::tick(&mut camp, &mut m);
    assert!(camp.raid_ai.groups.is_empty());
    let all = members(&camp);
    for (uuid, kind) in all.iter().take(all.len() - 1) {
        raid_fate::died(&mut camp, *uuid, kind, None, NOW);
    }
    raid_fate::tick(&mut camp, &mut m);
    assert!(!raid_fate::out_of_action(&camp, all.last().unwrap().0), "the last one fights on");
}

// ---- shock

#[test]
fn a_shocked_construct_stops_then_adapts_for_a_while() {
    let mut camp = colony(1, 0.0);
    assert!(cx::shock(&mut camp, 9, BLADE_STALKER, NOW));
    assert!(cx::halted(&camp, 9, NOW) && cx::halted(&camp, 9, NOW + STUN - 1) && !cx::halted(&camp, 9, NOW + STUN));
    assert!(!cx::shock(&mut camp, 9, BLADE_STALKER, NOW + 10), "still stunned");
    assert!(!cx::shock(&mut camp, 9, BLADE_STALKER, NOW + STUN + ADAPT - 1), "adapted");
    assert!(cx::shock(&mut camp, 10, DREADNOUGHT_GOLEM, NOW), "another one is not adapted");
    assert!(!cx::halted(&camp, 10, NOW + HEAVY_STUN), "the heaviest comes to sooner");
    assert!(cx::shock(&mut camp, 9, BLADE_STALKER, NOW + STUN + ADAPT), "the adaptation wore off");
    assert_eq!(camp.shocked.len(), 1, "what wore off is forgotten");
}

#[test]
fn the_construct_tick_holds_the_stunned_then_lets_them_go() {
    let (mut camp, mut m) = (colony(1, 0.0), world());
    cx::shock(&mut camp, 9, BLADE_STALKER, NOW);
    for (after, want) in [(1, vec![]), (20, vec![(9, true)]), (STUN, vec![(9, false)]), (STUN + ADAPT, vec![(9, false)]), (STUN + ADAPT + 20, vec![])] {
        m.time = NOW + after;
        m.raid.halts.clear();
        cx::tick(&mut camp, &mut m);
        assert_eq!(m.raid.halts, want, "{after}");
    }
    assert!(camp.shocked.is_empty());
}

#[test]
fn a_shock_is_kept_by_the_camp_the_construct_raids() {
    let (raided, _) = raided(3);
    let mut near = Camp::new(5, "Near", [500, 64, 0]);
    let uuid = members(&raided)[0].0;
    let reach = f64::from(near.claim_radius) * 16.0 + raiders::FOLLOW_RANGE;
    let far = [500.0 + reach + 1.0, 64.0, 0.0];
    assert_eq!(cx::camp_of(std::slice::from_ref(&near), 0xDEAD, [500.0 + reach, 64.0, 0.0]), Some(0));
    assert_eq!(cx::camp_of(std::slice::from_ref(&near), 0xDEAD, far), None, "too far off to be its business");
    near.clock.paused_since = Some(NOW);
    assert_eq!(cx::camp_of(std::slice::from_ref(&near), 0xDEAD, [500.0, 64.0, 0.0]), None, "a paused settlement takes no strays");
    near.clock.paused_since = None;
    let camps = [near, raided];
    assert_eq!(cx::camp_of(&camps, uuid, [500.0, 64.0, 0.0]), Some(1));
    assert_eq!(cx::camp_of(&camps, 0xDEAD, [490.0, 64.0, 0.0]), Some(0), "a stray one: the nearest");
    assert_eq!(cx::camp_of(&[], uuid, [0.0; 3]), None);
}

#[test]
fn construct_shocks_survive_a_save_and_old_saves_have_none() {
    let mut camp = colony(1, 0.0);
    let mut old = serde_json::to_value(&camp).unwrap();
    old.as_object_mut().unwrap().remove("shocked");
    let loaded: Camp = serde_json::from_value(old).unwrap();
    assert!(loaded.shocked.is_empty());
    cx::shock(&mut camp, 9, BLADE_STALKER, NOW);
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.shocked, camp.shocked);
}

// ---- husks

fn smithy(m: &mut Mock) -> Camp {
    let mut camp = camp_with(1, m);
    for c in &mut camp.colonists {
        Work::ALL.into_iter().for_each(|w| {
            c.priorities.set(w, 0);
        });
        c.priorities.set(Work::Smith, 1);
        c.set_skill(Work::Smith, 4);
    }
    for x in 0..=20 {
        for z in 0..=20 {
            m.blocks.insert([x, 63, z], BlockView::Block { id: "minecraft:stone".into(), mature: false });
        }
    }
    m.blocks.insert([3, 64, 3], BlockView::Block { id: crate::core::bionics::BENCH.into(), mature: false });
    camp.meal_target = 0;
    camp
}

fn husk(kind: &str) -> Product {
    fabrication::find(&format!("{kind}_husk")).unwrap()
}

#[test]
fn every_construct_drops_a_husk_the_bench_takes_apart_into_steel() {
    for (kind, steel) in KINDS.into_iter().zip([3, 3, 5, 10]) {
        let def = husk(kind);
        assert!(def.dismantles() && def.shown() == def.id);
        assert_eq!((def.item(), def.count, def.ingredients), (STEEL, steel, &[(def.id, 1)][..]));
        let path = format!("{}/data/foundry_settlements/loot_table/entities/{}.json", env!("CARGO_MANIFEST_DIR"), crate::core::short(kind));
        assert!(std::fs::read_to_string(path).unwrap().contains(&format!("\"{}\"", def.id)));
    }
    assert!(fabrication::products().filter(|p| p.dismantles()).count() == KINDS.len());
}

#[test]
fn an_ordered_construct_husk_gives_its_metal_and_components() {
    let mut m = Mock::default();
    let mut camp = smithy(&mut m);
    let def = husk(DREADNOUGHT_GOLEM);
    stock(&mut m, def.id, 1);
    camp.order_part(def.id, 1).unwrap();
    assert!(run(&mut camp, &mut m, 12_000, |_, m| in_stock(m, STEEL) == 10 && in_stock(m, COMPONENT) == 3), "{:?} {}", m.containers[&STOCK], camp.colonists[0].status);
    assert_eq!((total(&m, def.id), total(&m, "minecraft:redstone")), (0, 4));
}

#[test]
fn a_bill_takes_construct_husks_apart() {
    let mut m = Mock::default();
    let mut camp = smithy(&mut m);
    let def = husk(ARC_MARKSMAN);
    stock(&mut m, def.id, 2);
    camp.order_production(&m, Bench::Fabrication, def.id, BillMode::DoXTimes(2)).unwrap();
    assert!(run(&mut camp, &mut m, 12_000, |_, m| in_stock(m, STEEL) == 6 && in_stock(m, COMPONENT) == 2), "{:?} {}", m.containers[&STOCK], camp.colonists[0].status);
    assert_eq!(total(&m, def.id), 0);
}

#[test]
fn construct_husk_bills_are_named_by_the_husk() {
    use crate::core::screens::{Live, Screen};
    let mut m = Mock::default();
    let mut camp = smithy(&mut m);
    let ids: Vec<(u32, &str)> = KINDS.map(|k| husk(k).id).into_iter().map(|h| (camp.order_production(&m, Bench::Fabrication, h, BillMode::DoXTimes(1)).unwrap(), h)).collect();
    let shown = |screen| format!("{:?}", crate::core::ui::build::view(&camp, screen, camp.owner, &Live::default(), 0).unwrap().0);
    let list = shown(Screen::Bills(Some(Bench::Fabrication)));
    for (id, husk) in ids {
        let name = format!("fabrication.foundry_settlements.dismantle\", args: [Item(\"{husk}\")]");
        assert!(list.contains(&name), "{husk}: {list}");
        assert!(shown(Screen::Bill(id)).contains(&name), "{husk}");
    }
    assert!(!list.contains("item.foundry_settlements.steel") && !list.contains(&format!("Item(\"{STEEL}\")")));
}

#[test]
fn a_construct_component_makes_three_times_the_shock_charges() {
    let [plain, better] = [SHOCK_CHARGE, "foundry_settlements:clockwork_shock_charge"].map(|id| fabrication::find(id).unwrap());
    assert_eq!((plain.item(), better.item()), (SHOCK_CHARGE, SHOCK_CHARGE));
    assert_eq!((plain.count, better.count), (2, 6));
    assert!(better.ingredients.contains(&(COMPONENT, 1)));
}

#[test]
fn the_bombards_barrel_leans_the_way_it_faces() {
    let data: serde_json::Value = serde_json::from_str(include_str!("../../engine/raider_models.json")).unwrap();
    let parts = data["models"]["siege_bombard"]["parts"].as_array().unwrap();
    let barrel = parts.iter().find(|p| p["name"] == "mortar").unwrap();
    let [root, pitch] = [2, 3].map(|i| barrel["pose"][i].as_f64().unwrap());
    let cube = &barrel["cubes"][0];
    let [low, depth] = [cube["origin"][1].as_f64().unwrap(), cube["size"][2].as_f64().unwrap()];
    // Models face -z with y down: the muzzle is the upper end.
    let muzzle = root + low * pitch.sin() + depth / 2.0 * pitch.cos();
    let foot = root + depth / 2.0 * pitch.cos();
    assert!(low < 0.0 && muzzle < foot - 3.0, "muzzle at {muzzle}, foot at {foot}");
}
