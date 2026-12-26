//! RAID2 (#852): the archetypes, their unlocks, sieges, landings and split raids. The digging itself is in
//! `raid_move_tests`, on a world with walls.

use super::*;
use crate::core::raid_tactics::{self, Tactic};
use crate::core::raids::*;
use crate::core::scheduler::Cap;
use crate::core::{claims, raid_pods, raid_run, raid_sappers, raid_siege, rules, siege_camp};

const OWNER: u128 = 0xB0B;

/// A colony of eight with huts and its owner online, on land raiders can cross.
fn colony() -> (Camp, Mock) {
    let mut camp = Camp::new(OWNER, "Raided", [0, 64, 0]);
    camp.hall = Some([0, 64, 0]);
    for i in 0..8u32 {
        camp.enlist(u128::from(i) + 1, &format!("C{i}"), 0);
        let origin = [(i as i32 + 1) * 6, 64, 0];
        camp.workplaces.push(Workplace { id: i + 1, work: Work::Build, tier: 1, origin, rot: 0, station: origin, upgrading: None, style: None, building: String::new() });
    }
    camp.raids.beds = 8;
    let mut m = Mock { online: vec![OWNER], sky: true, time: 1000, ..Mock::default() };
    m.raid.on = true;
    block(&mut m, [0, 64, 0], "minecraft:stone");
    (camp, m)
}

fn sent(tactic: Tactic, n: u32) -> (Camp, Mock) {
    let (mut camp, mut m) = colony();
    assert_eq!(start_as(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(n), Some(tactic)), Start::Started);
    (camp, m)
}

fn active(camp: &Camp) -> &Active {
    camp.raids.active.as_ref().expect("a raid")
}

fn run_at(camp: &mut Camp, m: &mut Mock, time: u64) {
    m.time = time;
    raid_run::tick(camp, m);
}

/// Every raid step up to `until`.
fn run_until(camp: &mut Camp, m: &mut Mock, until: u64) {
    while m.time < until {
        let next = m.time + 20;
        run_at(camp, m, next);
    }
}

fn said(camp: &Camp, key: &str) -> usize {
    camp.rt.jail.notes.iter().filter(|l| l.key == format!("message.foundry_settlements.{key}")).count()
}

fn standing(m: &Mock, id: &str) -> usize {
    m.blocks.values().filter(|b| b.id() == Some(id)).count()
}

#[test]
fn raid_points_unlock_and_weigh_the_archetypes() {
    let all = |points: u32| Tactic::ALL.map(|t| t.weight(points));
    assert_eq!(all(0), [50, 0, 0, 0, 0]);
    assert_eq!(all(479), [50, 0, 0, 0, 0]);
    assert_eq!(all(480), [50, 0, 0, 0, 10], "half its weight where it unlocks");
    assert_eq!(all(600), [50, 8, 0, 0, 12]);
    assert_eq!(all(1_199), [50, 15, 0, 7, 20]);
    assert_eq!(all(10_000), [50, 16, 12, 12, 20]);
    for roll in 0..200 {
        assert_eq!(raid_tactics::choose(400, roll, |_| true), Tactic::Assault);
        assert_eq!(raid_tactics::choose(10_000, roll, |t| t == Tactic::Assault), Tactic::Assault);
    }
    let count = |t| (0..110).filter(|&r| raid_tactics::choose(10_000, r, |_| true) == t).count();
    assert_eq!(Tactic::ALL.map(count), [50, 16, 12, 12, 20], "each as often as it weighs");
    for t in Tactic::ALL {
        assert_eq!(Tactic::from_key(t.key()), Some(t));
    }
}

#[test]
fn rules_and_caps_close_archetypes() {
    let (mut camp, _) = colony();
    let open = |camp: &Camp| Tactic::ALL.map(|t| raid_tactics::allowed(camp, t, 20));
    assert_eq!(open(&camp), [true; 5]);
    assert!(!raid_tactics::allowed(&camp, Tactic::Split, raid_tactics::SPLIT_FROM - 1));
    camp.rt.raid_settings.breach_blocks = 0;
    assert_eq!(open(&camp), [true, false, true, true, true]);
    camp.rt.raid_settings.breach_blocks = 48;
    camp.rt.raid_settings.break_blocks = false;
    assert_eq!(open(&camp), [true, false, false, true, true], "nothing to dig or shell");
    camp.rt.raid_settings.break_blocks = true;
    camp.rt.rules.cap_sieges = 0;
    assert_eq!(open(&camp), [true, true, false, true, true]);
    camp.rt.raid_settings.tactics = false;
    assert_eq!(open(&camp), [true, false, false, false, false]);
}

#[test]
fn the_raid2_rules_set_the_raid_settings() {
    let mut r = rules::Rules::default();
    let s = Settings::of(&r);
    assert_eq!((s.tactics, s.breach_blocks), (true, 48));
    r.set("raid_tactics", "false").unwrap();
    r.set("raid_breach_blocks", "256").unwrap();
    assert!(r.set("raid_breach_blocks", "257").is_err() && r.set("raid_breach_blocks", "-1").is_err());
    let s = Settings::of(&r);
    assert_eq!((s.tactics, s.breach_blocks), (false, 256));
    let old = Settings::of(&rules::Rules::decode("{}"));
    assert_eq!((old.tactics, old.breach_blocks), (true, 48));
}

#[test]
fn a_plain_count_is_an_open_assault_and_a_named_way_is_kept() {
    let (camp, m) = colony();
    for time in 0..40 {
        let m = Mock { time, online: vec![OWNER], ..Mock::default() };
        assert_eq!(plan(&camp, &m, true, None, Some(40), None).unwrap().0.tactic, Tactic::Assault);
    }
    for t in Tactic::ALL {
        assert_eq!(plan(&camp, &m, true, None, Some(40), Some(t)).unwrap().0.tactic, t);
    }
    assert_eq!(plan(&camp, &Mock { peaceful: true, ..Mock::default() }, true, None, Some(9), Some(Tactic::Siege)).unwrap_err(), Start::CannotRaid);
}

#[test]
fn a_siege_keeps_to_the_cap_on_sieges() {
    let (camp, m) = sent(Tactic::Siege, 12);
    assert_eq!(camp.sieges(), 1);
    assert!(!camp.has_room(Cap::Sieges, camp.sieges()), "no siege camp event on top");
    drop(m);
    let (mut camp, mut m) = colony();
    camp.trade.events.siege = Some(serde_json::from_str(r#"{"faction":0,"origin":[0,64,0],"size":[1,1,1],"supplies":[[0,64,0]]}"#).unwrap());
    assert_eq!(start_as(&mut camp, &mut m, true, None, Some(12), Some(Tactic::Siege)), Start::NoSiegeRoom);
    assert!(camp.raids.active.is_none() && m.raid.raiders.is_empty());
}

#[test]
fn a_split_raid_gathers_on_far_sides_and_charges_together() {
    let (mut camp, mut m) = sent(Tactic::Split, 20);
    let a = active(&camp).clone();
    assert!((2..=3).contains(&a.points.len()), "{}", a.points.len());
    for (i, p) in a.points.iter().enumerate() {
        assert!(!p.members.is_empty());
        assert!(a.points[..i].iter().all(|q| raid_tactics::apart([0, 64, 0], p.spawn, q.spawn)));
    }
    assert!((1000 + raid_tactics::MUSTER_MIN..=1000 + raid_tactics::MUSTER_MAX).contains(&a.charge_at), "{}", a.charge_at);
    assert_eq!(said(&camp, "raid_split"), 1);
    run_until(&mut camp, &mut m, a.charge_at - 20);
    assert_eq!((active(&camp).phase, said(&camp, "raid_split_charge")), (Phase::Preparing, 0));
    run_until(&mut camp, &mut m, a.charge_at + 20);
    assert_eq!((active(&camp).phase, said(&camp, "raid_split_charge")), (Phase::Raiding, 1));
}

#[test]
fn sides_are_sixty_degrees_apart() {
    let apart = |a, b| raid_tactics::apart([0, 64, 0], a, b);
    assert!(apart([100, 64, 0], [0, 64, 100]) && apart([100, 64, 0], [-100, 64, 0]));
    assert!(!apart([100, 64, 0], [100, 64, 40]) && !apart([100, 64, 0], [300, 64, 0]));
}

#[test]
fn a_siege_drops_supplies_builds_and_keeps_its_cadence() {
    let (mut camp, mut m) = sent(Tactic::Siege, 20);
    let works = active(&camp).siege.clone().expect("works");
    let own = claims::Claim::of(&camp);
    assert!(!own.holds(works.site), "outside the settlement");
    assert_eq!((works.crates.len(), works.shells, works.next), (2, raid_siege::SALVOS, 1000 + raid_siege::SUPPLY_TICKS));
    assert_eq!(works.build.iter().filter(|p| p.mortar).count(), 2, "one for ten raiders");
    assert_eq!((said(&camp, "raid_siege"), standing(&m, siege_camp::SUPPLY)), (1, 0), "still falling");
    let pieces = works.build.len();
    let built = 1000 + raid_siege::SUPPLY_TICKS + raid_siege::BUILD_TICKS * pieces as u64;
    run_until(&mut camp, &mut m, built);
    assert_eq!((standing(&m, siege_camp::SUPPLY), standing(&m, raid_siege::MORTAR), standing(&m, raid_siege::SANDBAG)), (2, 2, pieces - 2));
    let first = active(&camp).siege.as_ref().unwrap().next;
    assert_eq!(first, built + raid_siege::SALVO_TICKS);
    // One salvo each cadence: one to two a real minute.
    assert!((600..=1_200).contains(&raid_siege::SALVO_TICKS));
    run_until(&mut camp, &mut m, first - 20);
    assert_eq!(active(&camp).siege.as_ref().unwrap().shells, raid_siege::SALVOS);
    run_until(&mut camp, &mut m, first);
    assert_eq!(active(&camp).siege.as_ref().unwrap().shells, raid_siege::SALVOS - 1);
    run_until(&mut camp, &mut m, first + raid_siege::SALVO_TICKS);
    let a = active(&camp);
    assert_eq!((a.siege.as_ref().unwrap().shells, a.phase, said(&camp, "raid_siege_shells")), (raid_siege::SALVOS - 2, Phase::Preparing, 1));
    // The raid's end takes everything they built away.
    raid_run::end(&mut camp, &mut m, raid_run::Ending::Peaceful);
    for _ in 0..50 {
        let next = m.time + 100;
        run_at(&mut camp, &mut m, next);
    }
    assert_eq!(standing(&m, siege_camp::SUPPLY) + standing(&m, raid_siege::MORTAR) + standing(&m, raid_siege::SANDBAG), 0);
}

#[test]
fn a_broken_stormed_or_spent_siege_becomes_an_assault() {
    let ready = || {
        let (mut camp, mut m) = sent(Tactic::Siege, 20);
        run_until(&mut camp, &mut m, 1000 + raid_siege::SUPPLY_TICKS + raid_siege::BUILD_TICKS * 13);
        assert!(!active(&camp).siege.as_ref().unwrap().mortars.is_empty());
        (camp, m)
    };
    let charged = |camp: &mut Camp, m: &mut Mock| {
        let next = m.time + 20;
        run_at(camp, m, next);
        assert_eq!((active(camp).phase, said(camp, "raid_siege_over")), (Phase::Raiding, 1));
        assert!(active(camp).siege.is_none() && camp.sieges() == 0);
    };
    for what in [siege_camp::SUPPLY, raid_siege::MORTAR] {
        let (mut camp, mut m) = ready();
        m.blocks.retain(|_, b| b.id() != Some(what));
        charged(&mut camp, &mut m);
    }
    let (mut camp, mut m) = ready();
    let one = active(&camp).points[0].members[0].uuid;
    assert!(raid_run::hit(&mut camp, one));
    charged(&mut camp, &mut m);
    let (mut camp, mut m) = ready();
    camp.raids.active.as_mut().unwrap().siege.as_mut().unwrap().shells = 0;
    charged(&mut camp, &mut m);
}

#[test]
fn a_siege_holds_its_fire_while_nobody_is_home() {
    let (mut camp, mut m) = sent(Tactic::Siege, 20);
    m.online.clear();
    run_until(&mut camp, &mut m, 8_000);
    assert_eq!(active(&camp).siege.as_ref().unwrap().shells, raid_siege::SALVOS);
    m.online = vec![OWNER];
    run_until(&mut camp, &mut m, 8_040);
    assert_eq!(active(&camp).siege.as_ref().unwrap().shells, raid_siege::SALVOS - 1);
}

#[test]
fn siege_works_stay_off_a_neighbours_land() {
    let (mut camp, mut m) = colony();
    let (plan, _) = plan(&camp, &m, true, Some(Culture::Barbarian), Some(20), Some(Tactic::Siege)).unwrap();
    let site = plan.points[0].spawn;
    for x in -12..=12 {
        for z in -12..=12 {
            for y in 60..70 {
                m.foreign_storage.push([site[0] + x, y, site[2] + z]);
            }
        }
    }
    assert_eq!(start_as(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(20), Some(Tactic::Siege)), Start::Started);
    let a = active(&camp);
    if a.points[0].spawn == site {
        assert!(a.siege.is_none() && a.tactic == Tactic::Assault, "no ground of their own: they attack at once");
    }
    let works = a.siege.iter().flat_map(|s| s.crates.iter().chain(s.build.iter().map(|p| &p.at)));
    assert!(works.into_iter().all(|p| !m.foreign_storage.contains(p)));
}

#[test]
fn a_roof_of_one_block_gives_way_and_two_hold() {
    let (_, mut m) = colony();
    let p = [5, 64, 5];
    assert_eq!(raid_pods::cover(&m, p), Some(None), "open sky");
    block(&mut m, [5, 67, 5], "minecraft:oak_planks");
    assert_eq!(raid_pods::cover(&m, p), Some(Some([5, 67, 5])));
    block(&mut m, [5, 68, 5], "minecraft:stone");
    assert_eq!(raid_pods::cover(&m, p), None, "a thick roof");
    m.blocks.remove(&[5, 68, 5]);
    block(&mut m, [5, 90, 5], "minecraft:stone");
    assert_eq!(raid_pods::cover(&m, p), None, "a floor below a mountain");
    m.sky = false;
    assert_eq!(raid_pods::cover(&m, [9, 64, 9]), None, "no sky at all");
}

#[test]
fn a_skyfall_raid_warns_waits_and_lands_inside() {
    let (mut camp, mut m) = sent(Tactic::Skyfall, 12);
    let landing = active(&camp).landing.clone().expect("a landing");
    assert_eq!((landing.at, landing.spots.len()), (1000 + raid_pods::WARNING_TICKS, 4));
    assert_eq!((said(&camp, "raid_skyfall"), m.raid.raiders.len()), (1, 0));
    let own = claims::Claim::of(&camp);
    assert!(landing.spots.iter().all(|&p| own.holds(p)));
    run_until(&mut camp, &mut m, landing.at - 20);
    raid_fate::tick(&mut camp, &mut m);
    assert_eq!((m.raid.raiders.len(), active(&camp).initial, active(&camp).phase), (0, 12, Phase::Preparing), "not beaten before they came");
    assert_eq!(m.raid.bars.get(&(camp.center, 1000)), Some(&1.0));
    run_until(&mut camp, &mut m, landing.at);
    let a = active(&camp);
    assert_eq!((m.raid.raiders.len(), a.initial, a.phase, a.landing.is_none()), (12, 12, Phase::Raiding, true));
    let near = |at: Vec3| landing.spots.iter().any(|s| (at[0] - f64::from(s[0])).abs() < 1.0 && (at[2] - f64::from(s[2])).abs() < 1.0);
    assert!(m.raid.raiders.values().all(|r| near(r.1)));
    assert_eq!(said(&camp, "raid_skyfall_down"), 1);
    raid_fate::tick(&mut camp, &mut m);
    assert!(m.raid.raiders.keys().all(|&u| !raid_fate::fleeing(&camp, u)), "nobody lands on the run");
}

#[test]
fn no_landing_on_a_neighbours_land_or_under_thick_roofs() {
    let (mut camp, mut m) = colony();
    for x in -80..=80 {
        for z in -80..=80 {
            m.foreign_storage.push([x, 64, z]);
        }
    }
    assert_eq!(start_as(&mut camp, &mut m, true, Some(Culture::Barbarian), Some(12), Some(Tactic::Skyfall)), Start::Started);
    let a = active(&camp);
    assert!(a.landing.is_none() && a.tactic == Tactic::Assault);
    assert_eq!(m.raid.raiders.len(), 12, "they come on foot at once");
    // Roofed over between the warning and the landing.
    let (mut camp, mut m) = sent(Tactic::Skyfall, 12);
    m.sky = false;
    let at = active(&camp).landing.as_ref().unwrap().at;
    run_until(&mut camp, &mut m, at);
    let (a, edge) = (active(&camp), active(&camp).points[0].spawn);
    assert_eq!((a.initial, said(&camp, "raid_skyfall_edge")), (12, 1));
    assert!(m.raid.raiders.values().all(|r| (r.1[0] - f64::from(edge[0])).abs() < 1.0));
}

#[test]
fn a_peaceful_world_ends_a_landing_before_it_comes() {
    let (mut camp, mut m) = sent(Tactic::Skyfall, 12);
    m.peaceful = true;
    run_at(&mut camp, &mut m, 1020);
    assert!(camp.raids.active.is_none() && m.raid.raiders.is_empty());
}

#[test]
fn sappers_go_around_the_towers_and_stay_off_foreign_land() {
    let guns = [raid_sappers::Gun { at: [60, 64, 0], reach: raid_sappers::TOWER_REACH }];
    assert_eq!(raid_sappers::danger(&guns, [60, 64, 40]), 1.0);
    assert!(raid_sappers::danger(&guns, [60, 64, 0]) > raid_sappers::danger(&guns, [60, 64, 20]));
    assert!(raid_sappers::danger(&guns, [60, 64, 20]) > 2.0);
    let (from, to) = ([120, 64, 0], [0, 64, 0]);
    let straight = raid_sappers::route(from, to, &[], |_| false);
    assert!(straight.iter().all(|p| p[2].abs() <= 4), "{straight:?}");
    let round = raid_sappers::route(from, to, &guns, |_| false);
    assert_eq!(round.last(), Some(&to));
    let nearest = |way: &[Pos]| way.iter().map(|p| f64::from(p[0] - 60).hypot(f64::from(p[2]))).fold(f64::MAX, f64::min);
    assert!(nearest(&round) > 20.0 && nearest(&round) > nearest(&straight), "{round:?}");
    let walled = |p: Pos| (40..60).contains(&p[0]) && p[2] > -30;
    let way = raid_sappers::route(from, to, &[], walled);
    assert!(!way.is_empty() && way.iter().all(|&p| !walled(p)));
    assert!(raid_sappers::route(from, to, &[], |p| (40..60).contains(&p[0])).is_empty(), "no way but through a neighbour");
}

#[test]
fn guard_towers_are_the_guns() {
    let (mut camp, _) = colony();
    assert!(raid_sappers::guns(&camp).is_empty());
    camp.workplaces[2].work = Work::Guard;
    camp.workplaces[3].work = Work::Guard;
    camp.workplaces[3].tier = 0;
    assert_eq!(raid_sappers::guns(&camp).iter().map(|g| g.at).collect::<Vec<_>>(), [camp.workplaces[2].origin], "built ones only");
}

#[test]
fn raid2_state_survives_saves_and_older_ones_load() {
    for tactic in Tactic::ALL {
        let (camp, _) = sent(tactic, 20);
        let text = serde_json::to_string(&camp.raids).unwrap();
        assert_eq!(serde_json::from_str::<RaidState>(&text).unwrap(), camp.raids);
    }
    let (camp, _) = sent(Tactic::Assault, 20);
    let mut old = serde_json::to_value(active(&camp)).unwrap();
    for key in ["tactic", "charge_at", "breached", "siege", "landing"] {
        assert!(old.as_object_mut().unwrap().remove(key).is_some(), "{key}");
    }
    assert_eq!(&serde_json::from_value::<Active>(old).unwrap(), active(&camp));
}

#[test]
fn the_state_line_names_the_archetype_and_its_next_step() {
    let (camp, _) = sent(Tactic::Siege, 20);
    let line = raid_tactics::status(active(&camp), 1100);
    assert!(line.to_english().starts_with("Artillery Siege: 0 blocks breached, 0 mortars, 2 supply crates, 12 salvos left, next step in 100"), "{}", line.to_english());
}
