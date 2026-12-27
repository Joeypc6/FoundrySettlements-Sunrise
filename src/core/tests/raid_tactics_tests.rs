//! RAID2 (#852): the archetypes, their unlocks, sieges, landings and split raids. The digging itself is in
//! `raid_move_tests`, on a world with walls.

use super::*;
use crate::core::body::Rng;
use crate::core::defences::{self, Device};
use crate::core::mortars::{self, Flight, Shell};
use crate::core::raid_tactics::{self, Tactic};
use crate::core::raids::*;
use crate::core::scheduler::Cap;
use crate::core::turrets::TurretKind;
use crate::core::{claims, raid_pods, raid_run, raid_sappers, raid_siege, raiders, rules, siege_camp};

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
    assert_eq!((said(&camp, "raid_siege"), standing(&m, raid_siege::CRATE)), (1, 0), "still falling");
    let pieces = works.build.len();
    let built = 1000 + raid_siege::SUPPLY_TICKS + raid_siege::BUILD_TICKS * pieces as u64;
    run_until(&mut camp, &mut m, built);
    assert_eq!((standing(&m, raid_siege::CRATE), standing(&m, raid_siege::MORTAR), standing(&m, raid_siege::SANDBAG)), (2, 2, pieces - 2));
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
    assert_eq!(standing(&m, raid_siege::CRATE) + standing(&m, raid_siege::MORTAR) + standing(&m, raid_siege::SANDBAG), 0);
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
    for what in [raid_siege::CRATE, raid_siege::MORTAR] {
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
    let (camp, mut m) = colony();
    let mut raid = sent(Tactic::Siege, 20).0.raids.active.unwrap();
    let site = [120, 64, 0];
    raid.siege = None;
    raid.points[0] = Point { spawn: site, ..Point::default() };
    let works = |raid: &Active| -> Vec<Pos> { raid.siege.iter().flat_map(|s| s.crates.iter().copied().chain(s.build.iter().map(|p| p.at))).collect() };
    let mut free = raid.clone();
    assert!(raid_siege::pitch(&camp, &mut m, &mut free, &mut Rng::new(1)));
    let theirs = |p: &Pos| p[2] > 0;
    assert!(works(&free).iter().any(theirs), "without a neighbour they would build there");
    for x in 100..140 {
        for z in 1..20 {
            m.foreign_storage.extend((58..72).map(|y| [x, y, z]));
        }
    }
    assert!(raid_siege::pitch(&camp, &mut m, &mut raid, &mut Rng::new(1)));
    let built = works(&raid);
    assert!(!built.is_empty() && !built.iter().any(theirs), "{built:?}");
    let s = raid.siege.as_ref().unwrap();
    assert!(!s.crates.is_empty() && s.build.iter().any(|p| p.mortar) && s.build.iter().any(|p| !p.mortar));
}

#[test]
fn shells_land_on_the_raided_land_only() {
    let (mut camp, mut m) = colony();
    let hall = [0, 64, 0];
    assert_eq!(camp.shell_targets(&m), [hall]);
    m.foreign_storage.push(hall);
    assert!(camp.shell_targets(&m).is_empty());
    assert!(!camp.mortar_shell(&mut m, &[], 0, 1000), "nothing to shoot at");
    // The blast around a hit checks each block again.
    assert!(camp.mortar_shell(&mut m, &[hall], 0, 1000));
    assert!(m.raid.broken.is_empty() && camp.damage.ghosts().is_empty());
    m.foreign_storage.clear();
    camp.mortar_shell(&mut m, &[hall], 0, 1000);
    assert_eq!(m.raid.broken, [hall]);
}

/// A siege of 20 with everything raised.
fn besieged() -> (Camp, Mock) {
    let (mut camp, mut m) = sent(Tactic::Siege, 20);
    run_until(&mut camp, &mut m, 1000 + raid_siege::SUPPLY_TICKS + raid_siege::BUILD_TICKS * 13);
    assert!(active(&camp).siege.as_ref().unwrap().build.is_empty());
    (camp, m)
}

#[test]
fn the_settlements_mortars_break_a_sieges_mortars_and_they_charge() {
    let (camp, mut m) = besieged();
    let works = active(&camp).siege.clone().unwrap();
    let mut camps = vec![camp];
    assert!(camps[0].defences.track([30, 64, 4], Device::Mortar));
    let mut land = |camps: &mut Vec<Camp>, m: &mut Mock, shell, at| {
        camps[0].defences.flights.push(Flight { at, shell, lands_at: m.time });
        let now = m.time;
        defences::step(camps, m, Vec::new(), now);
    };
    for _ in 0..mortars::AIM_EVERY {
        m.time += 1;
        let now = m.time;
        defences::step(&mut camps, &mut m, Vec::new(), now);
    }
    assert_eq!(camps[0].rt.defences.mortar_target, Some(works.mortars[0]));
    let all = works_standing(&m);
    land(&mut camps, &mut m, Shell::Flame, works.mortars[0]);
    land(&mut camps, &mut m, Shell::Blast, [works.site[0], 64, works.site[2] + 40]);
    assert_eq!(works_standing(&m), all, "fire breaks nothing, nor does a wide shot");
    for &at in &works.mortars {
        land(&mut camps, &mut m, Shell::Blast, at);
    }
    assert!(works.mortars.iter().all(|p| m.blocks.get(p).is_none_or(|b| b.id() != Some(raid_siege::MORTAR))));
    let next = m.time + 20;
    run_at(&mut camps[0], &mut m, next);
    assert_eq!((active(&camps[0]).phase, said(&camps[0], "raid_siege_over")), (Phase::Raiding, 1));
}

#[test]
fn mortars_wait_when_the_siege_works_chunk_is_not_ticking() {
    let (camp, mut m) = besieged();
    let works = active(&camp).siege.clone().unwrap();
    for &at in works.mortars.iter().chain(&works.crates) {
        m.blocks.insert(at, BlockView::Unloaded);
    }
    let mut camps = vec![camp];
    assert!(camps[0].defences.track([30, 64, 4], Device::Mortar));
    for _ in 0..mortars::AIM_EVERY {
        m.time += 1;
        let now = m.time;
        defences::step(&mut camps, &mut m, Vec::new(), now);
    }
    assert_eq!(camps[0].rt.defences.mortar_target, None, "non-ticking siege works must not be targeted");
    assert!(camps[0].defences.flights.is_empty(), "no shell should be fired at a non-ticking chunk");
}

fn works_standing(m: &Mock) -> usize {
    m.blocks.values().filter(|b| b.id().is_some_and(|id| id == raid_siege::CRATE || id == raid_siege::SANDBAG || raid_siege::is_mortar(id))).count()
}

fn after(camp: &mut Camp, m: &mut Mock) {
    let next = m.time + 100 - m.time % 100;
    run_at(camp, m, next);
}

#[test]
fn a_filled_mortar_stands_and_is_cleared_away() {
    for filled in ["minecraft:water_cauldron", "minecraft:lava_cauldron", "minecraft:powder_snow_cauldron"] {
        let (mut camp, mut m) = besieged();
        let mortars = active(&camp).siege.as_ref().unwrap().mortars.clone();
        for &at in &mortars {
            block(&mut m, at, filled);
        }
        let next = m.time + 20;
        run_at(&mut camp, &mut m, next);
        assert_eq!(active(&camp).siege.as_ref().map(|s| s.mortars.clone()), Some(mortars), "{filled}");
        raid_run::end(&mut camp, &mut m, raid_run::Ending::Defeated);
        after(&mut camp, &mut m);
        assert_eq!((works_standing(&m), camp.raids.restore.len()), (0, 0), "{filled}");
    }
}

#[test]
fn siege_works_in_unloaded_ground_are_cleared_once_it_loads() {
    let (mut camp, mut m) = besieged();
    let away: Vec<(Pos, BlockView)> = active(&camp).points[0].restore.iter().map(|r| (r.pos, m.block(r.pos))).collect();
    for (at, _) in &away {
        m.blocks.insert(*at, BlockView::Unloaded);
    }
    let next = m.time + 20;
    run_at(&mut camp, &mut m, next);
    assert!(active(&camp).siege.is_some(), "unseen is not broken");
    raid_run::end(&mut camp, &mut m, raid_run::Ending::Defeated);
    after(&mut camp, &mut m);
    assert_eq!(camp.raids.restore.len(), away.len(), "waits for the ground");
    for (at, was) in away {
        m.blocks.insert(at, was);
    }
    assert!(works_standing(&m) > 0);
    after(&mut camp, &mut m);
    assert_eq!((works_standing(&m), camp.raids.restore.len()), (0, 0));
}

#[test]
fn a_siege_goes_on_after_a_reload_and_is_still_cleared_away() {
    let (mut camp, mut m) = besieged();
    let text = serde_json::to_string(&camp.raids).unwrap();
    let before = active(&camp).clone();
    camp.raids = serde_json::from_str(&text).unwrap();
    assert_eq!(active(&camp), &before);
    let next = before.siege.as_ref().unwrap().next;
    run_until(&mut camp, &mut m, next);
    assert_eq!(active(&camp).siege.as_ref().unwrap().shells, raid_siege::SALVOS - 1);
    raid_run::end(&mut camp, &mut m, raid_run::Ending::Defeated);
    after(&mut camp, &mut m);
    assert_eq!(works_standing(&m), 0);
}

#[test]
fn what_players_put_in_place_of_siege_works_stays() {
    let (mut camp, mut m) = besieged();
    let s = active(&camp).siege.clone().unwrap();
    let (chest, hay, pot) = (s.crates[0], s.crates[1], s.mortars[0]);
    block(&mut m, chest, "minecraft:barrel");
    m.blocks.remove(&hay);
    m.blocks.remove(&pot);
    let next = m.time + 20;
    run_at(&mut camp, &mut m, next);
    // Now the same blocks as the raiders', but the player's own.
    block(&mut m, hay, raid_siege::CRATE);
    block(&mut m, pot, "minecraft:water_cauldron");
    raid_run::end(&mut camp, &mut m, raid_run::Ending::Defeated);
    after(&mut camp, &mut m);
    let left = |p: Pos| m.block(p).id().map(str::to_owned);
    assert_eq!([left(chest), left(hay), left(pot)].map(|b| b.unwrap_or_default()), ["minecraft:barrel", raid_siege::CRATE, "minecraft:water_cauldron"]);
    assert_eq!(works_standing(&m), 2, "the rest is gone");
}

#[test]
fn a_block_on_a_supply_cell_is_left_alone() {
    let (mut camp, mut m) = sent(Tactic::Siege, 20);
    let crates = active(&camp).siege.as_ref().unwrap().crates.clone();
    block(&mut m, crates[0], "minecraft:barrel");
    run_until(&mut camp, &mut m, 1000 + raid_siege::SUPPLY_TICKS);
    assert_eq!(active(&camp).siege.as_ref().unwrap().crates, [crates[1]]);
    raid_run::end(&mut camp, &mut m, raid_run::Ending::Defeated);
    after(&mut camp, &mut m);
    assert_eq!(m.block(crates[0]).id(), Some("minecraft:barrel"));
}

#[test]
fn hazards_and_tight_places_are_no_landing_ground() {
    let (_, mut m) = colony();
    let (p, small, ravager, ridden) = ([40, 64, 40], (0, 2), (1, 3), (1, 4));
    assert!([small, ravager, ridden].into_iter().all(|size| raid_pods::fits(&m, p, size)));
    for floor in ["magma_block", "lava", "campfire", "cactus", "pointed_dripstone"] {
        block(&mut m, [40, 63, 40], &format!("minecraft:{floor}"));
        assert!(!raid_pods::fits(&m, p, small), "{floor}");
    }
    m.blocks.remove(&[40, 63, 40]);
    block(&mut m, [41, 64, 40], "minecraft:stone");
    assert!(raid_pods::fits(&m, p, small) && !raid_pods::fits(&m, p, ravager), "a wall beside it");
    m.blocks.remove(&[41, 64, 40]);
    block(&mut m, [40, 67, 40], "minecraft:stone");
    assert!(raid_pods::fits(&m, p, ravager) && !raid_pods::fits(&m, p, ridden), "the rider's head");
    block(&mut m, [40, 66, 40], "minecraft:stone");
    assert!(!raid_pods::fits(&m, p, ravager));
}

/// How many raiders came down on each block.
fn crowd(m: &Mock) -> std::collections::BTreeMap<Pos, usize> {
    let mut on = std::collections::BTreeMap::new();
    for (_, at) in m.raid.raiders.values() {
        *on.entry([at[0].floor() as i32, at[1] as i32, at[2].floor() as i32]).or_default() += 1;
    }
    on
}

#[test]
fn landing_raiders_spread_out_and_ravagers_get_room() {
    let (mut camp, mut m) = colony();
    camp.rt.raid_settings.max_raiders = 80;
    // Pillars every third block leave no room for a ravager but in the south.
    for x in -80..=80 {
        for z in -80..20 {
            if x % 3 == 0 && z % 3 == 0 {
                block(&mut m, [x, 64, z], "minecraft:stone");
                block(&mut m, [x, 65, z], "minecraft:stone");
            }
        }
    }
    assert_eq!(start_as(&mut camp, &mut m, true, Some(Culture::Illager), Some(60), Some(Tactic::Skyfall)), Start::Started);
    let at = active(&camp).landing.as_ref().unwrap().at;
    run_until(&mut camp, &mut m, at);
    assert!(m.raid.raiders.len() >= 60, "{}", m.raid.raiders.len());
    let on = crowd(&m);
    assert!(on.values().all(|&n| n <= 8), "{on:?}");
    assert!(on.len() >= 20, "{}", on.len());
    let ravagers: Vec<Vec3> = m.raid.raiders.values().filter(|r| r.0 == raiders::RAVAGER).map(|r| r.1).collect();
    assert!(!ravagers.is_empty());
    for r in ravagers {
        assert!(raid_pods::fits(&m, [r[0].floor() as i32, r[1] as i32, r[2].floor() as i32], (1, 3)), "{r:?}");
    }
}

/// A skyfall of 12 lands on open ground beside a hall of `layers` of stone roof, open towards it; who is under the roof.
fn beside_a_hall(layers: i32, breaks: bool) -> (Mock, Vec<Pos>) {
    let (mut camp, mut m) = sent(Tactic::Skyfall, 12);
    camp.rt.raid_settings.break_blocks = breaks;
    let landing = camp.raids.active.as_mut().unwrap().landing.as_mut().unwrap();
    (landing.spots, landing.thinned) = (vec![[20, 64, 40]], false);
    let at = landing.at;
    for x in 21..=30 {
        for z in 30..=50 {
            for y in 68..68 + layers {
                block(&mut m, [x, y, z], "minecraft:stone");
            }
        }
    }
    run_until(&mut camp, &mut m, at);
    assert_eq!((m.raid.raiders.len(), said(&camp, "raid_skyfall_down")), (12, 1));
    let on = crowd(&m);
    assert!(on.keys().all(|p| (p[0] - 20).abs() <= 3 && (p[2] - 40).abs() <= 3), "around the spot: {on:?}");
    let under = on.into_keys().filter(|p| p[0] >= 21).collect();
    (m, under)
}

#[test]
fn nobody_lands_under_a_thick_overhang_beside_the_spot() {
    let (m, under) = beside_a_hall(2, true);
    assert!(under.is_empty(), "{under:?}");
    assert!(m.raid.broken.is_empty());
}

#[test]
fn a_thin_roof_beside_the_spot_holds_when_raiders_break_nothing() {
    let (m, under) = beside_a_hall(1, false);
    assert!(under.is_empty() && m.raid.broken.is_empty(), "{under:?}");
}

#[test]
fn a_thin_roof_gives_way_over_everyone_who_lands_under_it() {
    let (m, under) = beside_a_hall(1, true);
    assert!(!under.is_empty());
    let mut broken = m.raid.broken.clone();
    broken.sort_unstable();
    assert_eq!(broken, under.iter().map(|p| [p[0], 68, p[2]]).collect::<Vec<_>>());
}

#[test]
fn an_unsized_skyfall_reports_the_number_that_lands() {
    let (mut camp, mut m) = colony();
    camp.rt.rules.storyteller = false;
    let planned = plan(&camp, &m, true, Some(Culture::Barbarian), None, Some(Tactic::Skyfall)).unwrap().0.amount;
    assert_eq!(start_as(&mut camp, &mut m, true, Some(Culture::Barbarian), None, Some(Tactic::Skyfall)), Start::Started);
    let (told, recorded) = (active(&camp).initial, camp.raids.history.last().unwrap().amount);
    assert!(recorded < planned, "{recorded} of {planned}");
    let at = active(&camp).landing.as_ref().unwrap().at;
    run_until(&mut camp, &mut m, at);
    assert_eq!((m.raid.raiders.len() as u32, active(&camp).initial), (told, told));
    assert_eq!((active(&camp).amount, camp.raids.history.last().unwrap().amount), (recorded, recorded));
}

#[test]
fn raiders_kept_out_by_roofs_spread_at_the_edge() {
    let (mut camp, mut m) = sent(Tactic::Skyfall, 40);
    m.sky = false;
    let (at, edge) = (active(&camp).landing.as_ref().unwrap().at, active(&camp).points[0].spawn);
    run_until(&mut camp, &mut m, at);
    let on = crowd(&m);
    assert!(on.len() >= 10 && on.values().all(|&n| n <= 8), "{on:?}");
    assert!(on.keys().all(|p| (p[0] - edge[0]).abs() <= 4 && (p[2] - edge[2]).abs() <= 4));
}

#[test]
fn only_a_raid_that_lands_is_thinned() {
    let landed = |thinned: bool, roofed: bool| {
        let (mut camp, mut m) = sent(Tactic::Skyfall, 20);
        assert!(!active(&camp).landing.as_ref().unwrap().thinned, "an operator's count stands");
        camp.raids.active.as_mut().unwrap().landing.as_mut().unwrap().thinned = thinned;
        m.sky = !roofed;
        let at = active(&camp).landing.as_ref().unwrap().at;
        run_until(&mut camp, &mut m, at);
        active(&camp).initial
    };
    assert_eq!((landed(false, false), landed(true, false), landed(true, true)), (20, 15, 20));
}

#[test]
fn a_landing_nobody_comes_to_is_called_off_without_a_victory() {
    let (mut camp, mut m) = sent(Tactic::Skyfall, 12);
    let at = active(&camp).landing.as_ref().unwrap().at;
    run_until(&mut camp, &mut m, at - 20);
    m.raid.on = false;
    camp.rt.advancements.clear();
    let horns = m.raid.horns.len();
    run_until(&mut camp, &mut m, at + 40);
    assert!(camp.raids.active.is_none() && m.raid.bars.is_empty() && camp.rt.advancements.is_empty());
    assert_eq!((said(&camp, "raid_called_off"), said(&camp, "raid_skyfall_down"), m.raid.horns.len()), (1, 0, horns), "no victory fanfare");
    assert!(["raid_won_0", "raid_won_1", "raid_won_2", "raid_beaten_barbarian"].iter().all(|k| said(&camp, k) == 0));
}

#[test]
fn a_split_raid_with_one_way_in_is_a_plain_assault() {
    let (camp, mut m) = colony();
    // A neighbour owns every place but those in the east, so no two sides are left.
    let (sites, east) = (buildings(&camp), [100, 64, 0]);
    let mut rng = Rng::new(5);
    loop {
        let found: std::collections::BTreeSet<Pos> = (0..4_000).filter_map(|_| spawn_point(&m, [0, 64, 0], &sites, &mut rng)).filter(|&p| p[0] < 0 || p[2].abs() * 2 > p[0]).collect();
        if found.is_empty() {
            break;
        }
        m.foreign_storage.extend(found);
    }
    assert!((0..200).any(|_| spawn_point(&m, [0, 64, 0], &sites, &mut rng).is_some_and(|p| !raid_tactics::apart([0, 64, 0], p, east))));
    let mut plain = 0;
    for time in 1000..1040 {
        m.time = time;
        let Ok((a, _)) = plan(&camp, &m, true, Some(Culture::Barbarian), Some(9), Some(Tactic::Split)) else { continue };
        if a.tactic == Tactic::Assault {
            plain += 1;
            assert_eq!((a.points.len() as u32, a.charge_at), (spawn_points_wanted(9), 0));
        }
    }
    assert!(plain > 0, "the fallback was never taken");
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
    let near = |at: Vec3| landing.spots.iter().any(|s| (at[0] - f64::from(s[0])).abs() < 4.0 && (at[2] - f64::from(s[2])).abs() < 4.0);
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
    assert!(m.raid.raiders.values().all(|r| (r.1[0] - f64::from(edge[0])).abs() <= 5.0));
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
fn sappers_go_around_the_turrets_that_would_shoot_at_them() {
    let (mut camp, m) = colony();
    let at = [60, 64, 0];
    assert!(camp.defences.track(at, Device::Turret(TurretKind::Autocannon)));
    let nearest = |camp: &Camp| {
        let way = raid_sappers::waypoints(camp, &m, [120, 64, 0]);
        way.iter().map(|p| f64::from(p[0] - at[0]).hypot(f64::from(p[2]))).fold(f64::MAX, f64::min)
    };
    let straight = nearest(&camp);
    assert!(straight < 10.0, "without power and rounds it is no danger: {straight}");
    camp.defences.turrets[0].ammo = 5;
    camp.rt.defences.powered.push(at);
    assert_eq!(raid_sappers::guns(&camp), [raid_sappers::Gun { at, reach: TurretKind::Autocannon.gun().range }]);
    assert!(nearest(&camp) > 20.0, "{}", nearest(&camp));
    camp.defences.toggle(at);
    assert_eq!(nearest(&camp), straight, "switched off");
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
