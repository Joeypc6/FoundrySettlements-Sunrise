//! B-corpses: a death leaves a corpse, it rots through the TS2 stages, stinks, is buried or carried out,
//! is seen (observed_corpse, throttled) and survives a save.

use super::*;
use crate::core::camp::Workplace;
use crate::core::corpses::{self, AWFUL_AT, BLOCK, Corpse, GRAVE, Gear, NAMED_GRAVE, Origin, Stage};
use crate::core::garments::{Garment, GarmentKind, Material, Quality};
use crate::core::jobs::Detail;
use crate::core::people::Trait;
use crate::core::perish;
use crate::core::temperature::{Climate, Dim};

const DAY: u64 = 24_000;

fn solid(id: &str) -> BlockView {
    BlockView::Block { id: id.into(), mature: false }
}

fn warm() -> Climate {
    Climate { biome_t: 0.8, frozen: false, raining: false, day_time: 6000, dim: Dim::Overworld, y: 64, season_c: 0.0 }
}

fn thought(camp: &Camp, i: usize, key: &str, now: u64) -> usize {
    camp.colonists[i].thoughts.list.iter().filter(|t| t.key == key && t.until > now).count()
}

/// A camp of `n` colonists; nobody has hauling work unless a test gives it.
fn setup(n: usize) -> (Mock, Camp) {
    let mut m = Mock::default();
    m.time = 1_000_000;
    m.climate = Some(warm());
    let mut camp = camp_with(n, &mut m);
    for c in camp.colonists.iter_mut() {
        c.priorities = Priorities::starting();
        c.priorities.set(Work::Haul, 0);
    }
    (m, camp)
}

fn lay(camp: &mut Camp, m: &mut Mock, pos: Pos) -> u32 {
    camp.add_corpse("Ada".into(), Origin::Colonist, true, None, pos, m.time);
    camp.corpse_pass(m);
    camp.corpses.last().unwrap().id
}

fn rot_pass(camp: &mut Camp, m: &mut Mock, ticks: u64) {
    m.time += ticks;
    camp.rt.last_ledger = None;
    camp.step_corpses(m);
}

#[test]
fn death_leaves_a_corpse_with_name_time_and_a_block() {
    let (mut m, mut camp) = setup(3);
    let dead = camp.colonists[0].id;
    let name = camp.colonists[0].name.clone();
    camp.died(dead, "minecraft:zombie", [5, 64, 5], 1000);
    assert_eq!(camp.corpses.len(), 1);
    let c = camp.corpses[0].clone();
    assert_eq!((c.name.as_str(), c.origin, c.human, c.died, c.rot, c.placed), (name.as_str(), Origin::Colonist, true, 1000, 0.0, false));
    camp.corpse_pass(&mut m);
    let c = &camp.corpses[0];
    assert!(c.placed);
    assert_eq!(m.block(c.pos).id(), Some(BLOCK), "the marker block lies where it fell");
    assert!(camp.index(dead).is_none(), "the colonist left the roster; the corpse stays");
}

#[test]
fn prisoners_guests_and_raiders_leave_corpses_too() {
    let (mut m, mut camp) = setup(2);
    let (pris, other) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.colonists[0].prisoner = Some(crate::core::prison::Prisoner { id: 1, kind: crate::core::prison::Kind::Raider, resistance: 1.0, order: crate::core::prison::Order::ReduceResistance, mood: 0, food: 1.0, cot: [0, 64, 0], break_in: 100.0, since_talk: 0, faction: Some(2), guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false });
    camp.died(pris, "minecraft:zombie", [3, 64, 3], 50);
    camp.trade.guests.push(crate::core::events::Guest { uuid: 77, name: "Wanderer".into(), ..Default::default() });
    assert!(camp.guest_died(77, Some([7, 64, 7]), 60));
    camp.raider_died("Marauder", Some(3), [9, 64, 9], 70);
    let kinds: Vec<(Origin, Option<u8>)> = camp.corpses.iter().map(|c| (c.origin, c.faction)).collect();
    assert_eq!(kinds, vec![(Origin::Prisoner, Some(2)), (Origin::Guest, None), (Origin::Raider, Some(3))]);
    assert!(camp.corpses.iter().all(|c| c.human));
    camp.corpse_pass(&mut m);
    assert!(camp.corpses.iter().all(|c| c.placed));
    assert!(camp.index(other).is_some());
}

#[test]
fn a_corpse_rots_fresh_rotting_dessicated_then_is_gone() {
    let (mut m, mut camp) = setup(1);
    let id = lay(&mut camp, &mut m, [5, 64, 5]);
    let at = camp.corpses[0].pos;
    assert_eq!(camp.corpses[0].stage(), Stage::Fresh);
    rot_pass(&mut camp, &mut m, 2 * DAY);
    assert_eq!(camp.corpses[0].stage(), Stage::Fresh, "2 days is still fresh");
    rot_pass(&mut camp, &mut m, DAY);
    assert_eq!(camp.corpses[0].stage(), Stage::Rotting, "past 2.5 days at 15 C");
    rot_pass(&mut camp, &mut m, 2 * DAY + DAY / 2 + 100);
    assert_eq!(camp.corpses[0].stage(), Stage::Dessicated);
    rot_pass(&mut camp, &mut m, 10 * DAY);
    assert!(camp.corpses.iter().all(|c| c.id != id), "the remains are gone");
    camp.corpse_pass(&mut m);
    assert_eq!(m.block(at), BlockView::Air, "and so is the marker block");
}

#[test]
fn cold_stops_the_rot_and_warmth_runs_it_at_the_ledger_rate() {
    assert_eq!((perish::rate(-5.0), perish::rate(0.0), perish::rate(5.0), perish::rate(20.0)), (0.0, 0.0, 0.5, 1.0));
    let mut c = Corpse { id: 1, name: "x".into(), origin: Origin::Colonist, human: true, faction: None, died: 0, pos: [0, 64, 0], rot: 0.0, placed: true, last: 0, apparel: vec![], gear: vec![], gear_key: 0, risen: false, person: None, held_by: None, snapshot: None, look: None, ops: Vec::new(), cut: None, dont_strip: None, exhumed: false };
    c.advance(0.0, 100 * DAY);
    assert_eq!(c.rot, 0.0);
    c.advance(0.5, (corpses::FRESH_DAYS * DAY as f32) as u64);
    assert!((c.rot - 0.5).abs() < 1e-3, "half rate: half the way after the fresh time");
    // In a frozen biome the camp's pass leaves the corpse as it is.
    let (mut m, mut camp) = setup(1);
    m.climate = Some(Climate { biome_t: -0.5, frozen: true, ..warm() });
    lay(&mut camp, &mut m, [5, 64, 5]);
    rot_pass(&mut camp, &mut m, 20 * DAY);
    assert_eq!(camp.corpses[0].rot, 0.0);
}

#[test]
fn rot_stink_is_a_mood_debuff_for_those_near_and_in_the_room_not_far_off() {
    let (mut m, mut camp) = setup(3);
    let (near, far) = (camp.colonists[0].id, camp.colonists[1].id);
    m.pos.insert(near, [6.5, 64.0, 5.5]);
    m.pos.insert(far, [60.5, 64.0, 5.5]);
    m.pos.insert(camp.colonists[2].id, [5.5, 64.0, 6.5]);
    camp.colonists[2].prisoner = Some(crate::core::prison::Prisoner { id: 1, kind: crate::core::prison::Kind::Raider, resistance: 1.0, order: crate::core::prison::Order::ReduceResistance, mood: 0, food: 1.0, cot: [0, 64, 0], break_in: 100.0, since_talk: 0, faction: None, guilty_until: 0, was_colonist: false, factionless: false, was_turned_captive: false });
    lay(&mut camp, &mut m, [5, 64, 5]);
    camp.observe_corpses(&m, m.time);
    assert_eq!(thought(&camp, 0, "rot_stink", m.time), 0, "a fresh corpse does not stink");
    rot_pass(&mut camp, &mut m, 3 * DAY);
    camp.observe_corpses(&m, m.time);
    assert_eq!(thought(&camp, 0, "rot_stink", m.time), 1);
    assert_eq!(camp.colonists[0].thoughts.total(m.time, &camp.colonists[0].traits) <= -20, true, "-10 raw is -20 on Foundry's scale");
    assert_eq!(thought(&camp, 1, "rot_stink", m.time), 0, "60 blocks away smells nothing");
    assert_eq!(thought(&camp, 2, "rot_stink", m.time), 0, "prisoners are not asked");
    // Same room, beyond the radius: it still stinks; frozen or dessicated it does not.
    assert!(corpses::stinks([0, 64, 0], [30, 64, 0], true));
    assert!(!corpses::stinks([0, 64, 0], [30, 64, 0], false));
}

#[test]
fn three_rotting_corpses_in_reach_stink_awfully() {
    let (mut m, mut camp) = setup(1);
    m.pos.insert(camp.colonists[0].id, [6.5, 64.0, 7.5]);
    for k in 0..AWFUL_AT {
        let _ = lay(&mut camp, &mut m, [5, 64, 5 + 2 * k as i32]);
    }
    rot_pass(&mut camp, &mut m, 3 * DAY);
    camp.observe_corpses(&m, m.time);
    assert_eq!(thought(&camp, 0, "awful_rot_stink", m.time), 1);
    assert_eq!(thought(&camp, 0, "rot_stink", m.time), 0, "awful replaces plain stink");
    assert_eq!(camp.colonists[0].thoughts.total(m.time, &camp.colonists[0].traits) <= -32, true, "-16 raw is -32 on Foundry's scale");
}

fn grave_setup() -> (Mock, Camp, Pos) {
    let (mut m, mut camp) = setup(1);
    let grave = [6, 64, 3];
    m.blocks.insert(grave, solid(GRAVE));
    m.pos.insert(camp.colonists[0].id, [4.5, 64.0, 4.5]);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    camp.plan(&m);
    assert_eq!(camp.rt.graves, vec![grave], "a placed grave block is found by the scan");
    (m, camp, grave)
}

#[test]
fn a_colonist_buries_a_corpse_in_a_grave() {
    let (mut m, mut camp, grave) = grave_setup();
    camp.memorials.push(crate::core::people::Memorial { name: "Ada".into(), died: m.time, at: [8, 64, 8], cause: "x".into(), level: 1, profession: None, remembered: vec![], apparel: crate::core::apparel::Apparel::starting(), buried: None, revived: None, funeral: false });
    let id = lay(&mut camp, &mut m, [8, 64, 8]);
    let at = camp.corpses[0].pos;
    assert!(run(&mut camp, &mut m, 600, |c, _| c.corpses.is_empty()), "{} / {:?}", camp.colonists[0].status, camp.rt.board.iter().map(|j| &j.key).collect::<Vec<_>>());
    assert_eq!(m.block(at), BlockView::Air, "the body was lifted off the floor");
    assert!(camp.burials.iter().any(|b| b.grave == grave && b.name == "Ada"));
    assert_eq!(camp.memorials[0].buried, Some(grave), "the memorial knows its grave");
    assert!(camp.rt.carried_corpse.is_empty());
    assert!(camp.rt.claims.is_empty());
    let _ = id;
    // The grave holds one: the next body waits (no second job for it, no grave left).
    lay(&mut camp, &mut m, [8, 64, 8]);
    camp.plan(&m);
    assert!(camp.rt.board.iter().all(|j| !matches!(&j.key, JobKey::Bury { to, .. } if *to == grave)), "a taken grave is not offered again");
}

#[test]
fn two_corpses_get_two_graves_not_one() {
    let (mut m, mut camp, g1) = grave_setup();
    let g2 = [7, 64, 3];
    m.blocks.insert(g2, solid(GRAVE));
    camp.plan(&m);
    lay(&mut camp, &mut m, [8, 64, 8]);
    lay(&mut camp, &mut m, [12, 64, 8]);
    camp.plan(&m);
    let mut to: Vec<Pos> = camp.rt.board.iter().filter_map(|j| if let JobKey::Bury { to, .. } = &j.key { Some(*to) } else { None }).collect();
    to.sort();
    assert_eq!(to, vec![g1, g2]);
}

#[test]
fn no_grave_a_corpse_in_a_room_is_carried_out_of_it() {
    let (mut m, mut camp) = setup(1);
    // A 5 x 5 hut with a floor at y = 63, walls and a roof; the corpse lies inside it.
    for x in 20..=24 {
        for z in 20..=24 {
            m.blocks.insert([x, 63, z], solid("minecraft:oak_planks"));
            m.blocks.insert([x, 67, z], solid("minecraft:oak_planks"));
            if x == 20 || x == 24 || z == 20 || z == 24 {
                for y in 64..67 {
                    m.blocks.insert([x, y, z], solid("minecraft:cobblestone"));
                }
            }
        }
    }
    camp.rt.rooms.extra.push(crate::core::rooms::Building { id: u32::MAX, bounds: ([20, 64, 20], [24, 66, 24]), hint: Default::default() });
    camp.rescan_rooms(&m);
    m.pos.insert(camp.colonists[0].id, [22.5, 64.0, 22.5]);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    lay(&mut camp, &mut m, [22, 64, 22]);
    assert!(camp.rt.rooms.room_at(camp.corpses[0].pos).is_some(), "it lies in a room");
    camp.plan(&m);
    assert!(camp.rt.board.iter().any(|j| matches!(&j.detail, Detail::Bury { grave: false, .. })), "no grave: a dump job");
    assert!(run(&mut camp, &mut m, 800, |c, _| c.corpses.first().is_some_and(|k| k.placed && c.rt.rooms.room_at(k.pos).is_none() && (k.pos[0] - c.center[0]).abs().max((k.pos[2] - c.center[2]).abs()) > c.radius)), "{} {:?}", camp.colonists[0].status, camp.corpses);
    assert_eq!(camp.burials.len(), 0);
}

#[test]
fn a_hauler_that_gives_up_sets_the_corpse_down_again() {
    let (mut m, mut camp, _) = grave_setup();
    lay(&mut camp, &mut m, [8, 64, 8]);
    assert!(run(&mut camp, &mut m, 200, |c, _| !c.rt.carried_corpse.is_empty()), "lifted");
    assert!(!camp.corpses[0].placed);
    camp.abort(0);
    assert!(camp.rt.carried_corpse.is_empty());
    camp.corpse_pass(&mut m);
    assert!(camp.corpses[0].placed, "it is laid back down and never lost");
    assert_eq!(m.block(camp.corpses[0].pos).id(), Some(BLOCK));
}

#[test]
fn a_block_the_world_lost_is_laid_again() {
    let (mut m, mut camp) = setup(1);
    lay(&mut camp, &mut m, [5, 64, 5]);
    let at = camp.corpses[0].pos;
    m.blocks.insert(at, BlockView::Air);
    rot_pass(&mut camp, &mut m, 200);
    assert!(!camp.corpses[0].placed, "the pass noticed");
    camp.corpse_pass(&mut m);
    assert_eq!(m.block(at).id(), Some(BLOCK));
}

#[test]
fn observed_corpse_fires_within_range_not_outside_and_is_throttled() {
    let (mut m, mut camp) = setup(4);
    let (near, edge, far, blind) = (camp.colonists[0].id, camp.colonists[1].id, camp.colonists[2].id, camp.colonists[3].id);
    lay(&mut camp, &mut m, [5, 64, 5]);
    m.pos.insert(near, [7.5, 64.0, 5.5]);
    m.pos.insert(edge, [5.5, 64.0, 10.5]);
    m.pos.insert(far, [5.5, 64.0, 5.5 + 12.0]);
    m.pos.insert(blind, [6.5, 64.0, 5.5]);
    camp.colonists[3].asleep = true;
    camp.colonists[0].priorities.set(Work::Haul, 4);
    camp.observe_corpses(&m, m.time);
    assert_eq!(thought(&camp, 0, "observed_corpse", m.time), 1, "2 blocks away sees it");
    assert_eq!(thought(&camp, 1, "observed_corpse", m.time), 0, "5 blocks is out of the 4-block range");
    assert_eq!(thought(&camp, 2, "observed_corpse", m.time), 0);
    assert_eq!(thought(&camp, 3, "observed_corpse", m.time), 0, "a sleeper sees nothing");
    assert_eq!(camp.colonists[0].thoughts.total(m.time, &camp.colonists[0].traits), -8);
    // Throttled: the same corpse does not stack every pass, only once per half day.
    for _ in 0..20 {
        m.time += crate::core::camp::SOCIAL_EVERY;
        camp.observe_corpses(&m, m.time);
    }
    assert_eq!(thought(&camp, 0, "observed_corpse", m.time), 1, "20 social passes within half a day: still one stack");
    m.time += DAY / 2;
    camp.observe_corpses(&m, m.time);
    let stacks = camp.colonists[0].thoughts.list.iter().filter(|t| t.key == "observed_corpse").count();
    assert_eq!(stacks, 2, "after half a day it is seen again");
}

#[test]
fn the_scan_runs_with_the_social_pass_not_every_tick() {
    let (mut m, mut camp) = setup(1);
    camp.colonists[0].priorities = Priorities::default();
    lay(&mut camp, &mut m, [5, 64, 5]);
    m.pos.insert(camp.colonists[0].id, [6.5, 64.0, 5.5]);
    camp.tick(&mut m);
    let first = thought(&camp, 0, "observed_corpse", m.time);
    for _ in 0..100 {
        m.advance();
        camp.tick(&mut m);
    }
    assert_eq!(first, 1);
    assert_eq!(thought(&camp, 0, "observed_corpse", m.time), 1);
}

#[test]
fn psychopaths_bloodlusters_and_the_buried_or_carried_do_not_mind() {
    let (mut m, mut camp) = setup(3);
    for k in 0..3 {
        m.pos.insert(camp.colonists[k].id, [6.5, 64.0, 5.5 + k as f64 * 0.1]);
    }
    camp.colonists[0].traits = vec![Trait::Psychopath];
    camp.colonists[1].traits = vec![Trait::Bloodlust];
    let id = lay(&mut camp, &mut m, [5, 64, 5]);
    camp.rt.carried_corpse.insert(id, camp.colonists[2].id);
    camp.observe_corpses(&m, m.time);
    assert_eq!((0..3).map(|i| thought(&camp, i, "observed_corpse", m.time)).sum::<usize>(), 0, "a carried corpse is not lying about");
    camp.rt.carried_corpse.clear();
    camp.observe_corpses(&m, m.time);
    assert_eq!([0, 1, 2].map(|i| thought(&camp, i, "observed_corpse", m.time)), [0, 0, 1]);
    // Rotting: Bloodlust is the only one that shrugs it off.
    rot_pass(&mut camp, &mut m, 3 * DAY);
    m.time += DAY;
    camp.observe_corpses(&m, m.time);
    assert_eq!([0, 1, 2].map(|i| thought(&camp, i, "observed_rotting_corpse", m.time)), [1, 0, 1]);
}

#[test]
fn a_dessicated_corpse_is_not_minded() {
    let (mut m, mut camp) = setup(1);
    m.pos.insert(camp.colonists[0].id, [6.5, 64.0, 5.5]);
    lay(&mut camp, &mut m, [5, 64, 5]);
    camp.corpses[0].rot = 2.1;
    assert_eq!(camp.corpses[0].stage(), Stage::Dessicated);
    camp.observe_corpses(&m, m.time);
    let seen = |camp: &Camp| ["observed_corpse", "observed_rotting_corpse"].map(|k| thought(camp, 0, k, m.time));
    assert_eq!(seen(&camp), [0, 0]);
    // The same colonist does mind that body while it still rots.
    camp.corpses[0].rot = 1.5;
    camp.observe_corpses(&m, m.time);
    assert_eq!(seen(&camp), [0, 1]);
}

#[test]
fn corpses_and_burials_survive_a_save_and_old_saves_load() {
    let (mut m, mut camp, _) = grave_setup();
    lay(&mut camp, &mut m, [8, 64, 8]);
    camp.corpses[0].rot = 1.3;
    camp.burials.push(corpses::Burial { name: "Bram".into(), grave: [1, 64, 1], died: 5, buried: 9, hut: Some(40), body: None });
    let v = serde_json::to_value(&camp).unwrap();
    let back: Camp = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(back.corpses, camp.corpses);
    assert_eq!(back.burials, camp.burials);
    assert_eq!(back.next_corpse, camp.next_corpse);
    assert_eq!(back.corpses[0].stage(), Stage::Rotting);
    let mut old = v;
    for k in ["corpses", "burials", "next_corpse", "body_piles"] {
        old.as_object_mut().unwrap().remove(k);
    }
    let old: Camp = serde_json::from_value(old).unwrap();
    assert!(old.corpses.is_empty() && old.burials.is_empty());
    // A loaded camp lays a corpse whose block was never placed.
    let mut loaded = back;
    loaded.corpses[0].placed = false;
    let mut fresh = Mock::default();
    fresh.time = m.time;
    loaded.corpse_pass(&mut fresh);
    assert!(loaded.corpses[0].placed);
}

#[test]
fn the_corpse_cap_drops_remains_then_strangers_before_a_colonists() {
    let (mut m, mut camp) = setup(1);
    camp.add_corpse("Mine".into(), Origin::Colonist, true, None, [1, 64, 1], 0);
    for k in 0..corpses::MAX_CORPSES {
        camp.add_corpse(format!("R{k}"), Origin::Raider, true, None, [2, 64, 2], 0);
    }
    assert_eq!(camp.corpses.len(), corpses::MAX_CORPSES);
    assert!(camp.corpses.iter().any(|c| c.name == "Mine"), "the colonist's body stays");
    let _ = &mut m;
}

// ---------------------------------------------------------------- graveyard and gear

const SPOTS: [(Pos, u8); 2] = [([4, 64, 8], 1), ([4, 64, 10], 3)];

/// A built graveyard with two named-grave spots; colonist 0 is its Undertaker, nobody hauls.
fn graveyard_setup() -> (Mock, Camp) {
    let (mut m, mut camp) = setup(2);
    camp.workplaces.push(Workplace { id: 40, work: Work::Clean, tier: 1, origin: [2, 64, 12], rot: 0, station: [2, 64, 12], upgrading: None, style: None, building: "graveyard".into() });
    camp.grave_spots.insert(40, SPOTS.to_vec());
    let undertaker = camp.colonists[0].id;
    camp.hire_at(undertaker, 40).unwrap();
    m.pos.insert(undertaker, [4.5, 64.0, 4.5]);
    m.pos.insert(camp.colonists[1].id, [6.5, 64.0, 4.5]);
    (m, camp)
}

#[test]
fn the_undertaker_buries_into_a_graveyard_spot_and_lays_a_named_grave() {
    let (mut m, mut camp) = graveyard_setup();
    let (undertaker, other) = (camp.colonists[0].id, camp.colonists[1].id);
    camp.colonists[1].priorities.set(Work::Clean, 1);
    camp.colonists[1].priorities.set(Work::Haul, 1);
    camp.memorials.push(crate::core::people::Memorial { name: "Ada".into(), died: m.time, at: [8, 64, 8], cause: "x".into(), level: 1, profession: None, remembered: vec![], apparel: crate::core::apparel::Apparel::starting(), buried: None, revived: None, funeral: false });
    let died = m.time;
    lay(&mut camp, &mut m, [8, 64, 8]);
    camp.plan(&m);
    let job = camp.rt.board.iter().find(|j| matches!(j.key, JobKey::Undertake { .. })).expect("the graveyard's job").clone();
    assert!(camp.rt.board.iter().all(|j| !matches!(j.key, JobKey::Bury { .. })), "one burial per corpse");
    assert!(camp.undertakes(undertaker, match job.key { JobKey::Undertake { to, .. } => to, _ => unreachable!() }));
    assert!(camp.choose(1, &m).is_none_or(|j| !matches!(j.key, JobKey::Undertake { .. })), "only the Undertaker takes it: {other:?}");
    assert!(run(&mut camp, &mut m, 1500, |c, _| c.corpses.is_empty()), "{} / {:?}", camp.colonists[0].status, camp.rt.board.iter().map(|j| &j.key).collect::<Vec<_>>());
    let (at, facing) = m.gravestones[0];
    assert!(SPOTS.contains(&(at, facing)), "a spot of the blueprint, facing its way");
    assert_eq!(m.block(at).id(), Some(NAMED_GRAVE));
    assert_eq!(camp.memorials[0].buried, Some(at));
    let b = camp.burial_at(at).unwrap();
    assert_eq!((b.name.as_str(), b.died, b.hut), ("Ada", died, Some(40)));
    assert_eq!(m.inscribed, [("Ada".to_owned(), died / DAY)]);
    let lines: Vec<String> = crate::core::jade_view::block_card(&camp, at, crate::core::jade_view::BlockShow::ALL).iter().map(|l| l.english()).collect();
    assert!(lines.contains(&"Here lies Ada".to_owned()) && lines.contains(&format!("Died on day {}", died / DAY)), "{lines:?}");
    // The next body gets the other spot; with both taken the graveyard offers none.
    lay(&mut camp, &mut m, [8, 64, 8]);
    assert!(run(&mut camp, &mut m, 1500, |c, _| c.corpses.is_empty()), "{}", camp.colonists[0].status);
    assert_ne!(m.gravestones[1].0, at);
    lay(&mut camp, &mut m, [8, 64, 8]);
    camp.plan(&m);
    assert!(camp.rt.board.iter().all(|j| !matches!(j.key, JobKey::Undertake { .. })));
}

#[test]
fn the_craftable_grave_is_the_fallback_without_an_undertaker() {
    let (mut m, mut camp) = graveyard_setup();
    camp.fire(camp.colonists[0].id);
    let grave = [6, 64, 3];
    m.blocks.insert(grave, solid(GRAVE));
    camp.colonists[0].priorities.set(Work::Haul, 1);
    lay(&mut camp, &mut m, [8, 64, 8]);
    assert!(run(&mut camp, &mut m, 600, |c, _| c.corpses.is_empty()), "{}", camp.colonists[0].status);
    assert_eq!((camp.burials[0].grave, camp.burials[0].hut), (grave, None));
    assert!(m.gravestones.is_empty(), "no gravestone: nobody works the graveyard");
}

fn dressed_death(camp: &mut Camp, m: &mut Mock) -> u32 {
    let dead = camp.colonists[1].id;
    camp.colonists[1].apparel.dress(Garment::new(950, GarmentKind::Shirt, Material::Wool, Quality::Good));
    let body = camp.died(dead, "minecraft:zombie", [8, 64, 8], m.time).unwrap();
    let gear = vec![Gear::from_slot("minecraft:iron_chestplate", Slot::Chest), Gear::from_slot("minecraft:iron_sword", Slot::MainHand), Gear::from_slot("minecraft:shield", Slot::OffHand)];
    camp.set_corpse_gear(body, 99, gear);
    camp.corpse_pass(m);
    body
}

#[test]
fn what_the_dead_wore_and_held_stays_on_the_corpse() {
    let (mut m, mut camp) = setup(2);
    dressed_death(&mut camp, &mut m);
    let c = &camp.corpses[0];
    assert!(c.apparel.len() == 1 && c.apparel[0].tainted);
    assert_eq!(c.gear.len(), 3);
    assert!(m.dropped_gear.is_empty() && camp.limbo.is_empty(), "nothing fell");
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.corpses, camp.corpses, "the gear survives a save");
}

#[test]
fn stripping_gives_tainted_apparel_and_tools() {
    let (mut m, mut camp) = setup(2);
    let body = dressed_death(&mut camp, &mut m);
    let at = camp.corpses[0].pos;
    assert_eq!(camp.strippable_near(at, 8), Some(body));
    assert_eq!(camp.strip_body(body, &mut m), Ok(4));
    let tainted: Vec<(&str, bool)> = m.dropped_gear.iter().map(|(i, t, _)| (i.as_str(), *t)).collect();
    let shirt = GarmentKind::Shirt.item_id(Material::Wool);
    assert_eq!(tainted, [(shirt.as_str(), true), ("minecraft:iron_chestplate", true), ("minecraft:iron_sword", true), ("minecraft:shield", true)]);
    assert!(!camp.corpses[0].dressed() && camp.limbo.len() == 1);
    assert_eq!(camp.strippable_near(at, 8), None);
    assert_eq!(camp.strip_body(body, &mut m), Ok(0), "nothing twice");
}

#[test]
fn burial_drops_what_was_not_looted_beside_the_grave() {
    let (mut m, mut camp) = setup(2);
    let grave = [6, 64, 3];
    m.blocks.insert(grave, solid(GRAVE));
    dressed_death(&mut camp, &mut m);
    m.pos.insert(camp.colonists[0].id, [4.5, 64.0, 4.5]);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    assert!(run(&mut camp, &mut m, 600, |c, _| c.corpses.is_empty()), "{}", camp.colonists[0].status);
    assert_eq!(m.dropped_gear.len(), 4, "the clothes drop too");
    assert!(m.dropped_gear.iter().all(|(.., at)| *at == [grave[0], grave[1] + 1, grave[2]]));
    assert_eq!(camp.limbo.len(), 1, "the garment waits for its item to reach stock");
}

/// What landed so far, as item ids in order.
fn landed(m: &Mock) -> Vec<String> {
    let mut items: Vec<String> = m.dropped_gear.iter().map(|(i, ..)| i.clone()).collect();
    items.sort();
    items
}

#[test]
fn a_refused_drop_after_burial_is_saved_and_lands_once() {
    let (mut m, mut camp) = setup(2);
    let grave = [6, 64, 3];
    m.blocks.insert(grave, solid(GRAVE));
    let body = dressed_death(&mut camp, &mut m);
    let pack = ["minecraft:iron_chestplate", "minecraft:iron_sword", "minecraft:shield", "minecraft:bread"];
    m.corpse_cargo.insert(99, pack.map(String::from).to_vec());
    let shirt = crate::core::wardrobe::item_of(&camp.corpses[0].apparel[0]);
    m.refused_drops = [shirt.clone(), "minecraft:bread".to_owned()].into();
    camp.rt.corpse_delivered.push((body, grave));
    camp.corpse_pass(&mut m);
    assert!(camp.corpses.is_empty() && camp.burials.len() == 1, "buried despite the refusal");
    assert_eq!(camp.pending_drops.len(), 1);
    assert_eq!(m.corpse_cargo[&99], ["minecraft:bread"], "only what did not land is kept");
    assert!(camp.limbo.is_empty(), "the shirt has not landed");

    let saved = serde_json::to_value(&camp).unwrap();
    let mut old = saved.clone();
    old.as_object_mut().unwrap().remove("pending_drops");
    assert!(serde_json::from_value::<Camp>(old).unwrap().pending_drops.is_empty(), "older saves have none");
    let mut camp: Camp = serde_json::from_value(saved).unwrap();
    m.refused_drops.clear();
    camp.corpse_pass(&mut m);
    assert_eq!(camp.pending_drops.len(), 1, "it waits before trying again");
    m.time += corpses::DROP_RETRY;
    camp.corpse_pass(&mut m);
    camp.corpse_pass(&mut m);
    assert!(camp.pending_drops.is_empty() && camp.limbo.len() == 1);
    let mut want: Vec<String> = pack.iter().map(|s| (*s).to_owned()).chain([shirt]).collect();
    want.sort();
    assert_eq!(landed(&m), want, "each landed once");
}

#[test]
fn refused_drops_take_turns_and_leave_no_pile() {
    let (mut m, mut camp) = setup(1);
    m.refused_drops = ["minecraft:apple".to_owned()].into();
    for key in 1..=10u128 {
        m.corpse_cargo.insert(key, vec![if key == 10 { "minecraft:bread" } else { "minecraft:apple" }.to_owned()]);
        camp.pending_drops.push(corpses::PendingDrop { key, at: [key as i32, 64, 0], apparel: Vec::new(), gear: Vec::new(), next_try: 0 });
    }
    let piles = camp.body_piles.clone();
    camp.corpse_pass(&mut m);
    assert_eq!(camp.pending_drops.iter().filter(|d| d.next_try > m.time).count(), 4, "a few in one tick");
    assert!(camp.body_piles == piles && !camp.rt.drops_landed, "nothing landed");
    camp.corpse_pass(&mut m);
    camp.corpse_pass(&mut m);
    assert_eq!(landed(&m), ["minecraft:bread"], "the last one's turn came behind nine refused ones");
    assert_eq!(camp.pending_drops.len(), 9, "the refused ones are kept");
    assert!(camp.rt.drops_landed && camp.body_piles.contains(&[10, 64, 0]));
}

#[test]
fn a_destroyed_body_keeps_what_did_not_land_through_a_reload() {
    let (mut m, mut camp) = setup(2);
    dressed_death(&mut camp, &mut m);
    m.corpse_cargo.insert(99, vec!["minecraft:bread".to_owned(), "minecraft:apple".to_owned()]);
    m.refused_drops = ["minecraft:apple".to_owned()].into();
    let at = camp.corpses[0].pos;
    let shirt = crate::core::wardrobe::item_of(&camp.corpses[0].apparel[0]);
    rot_pass(&mut camp, &mut m, 30 * DAY);
    assert!(camp.corpses.is_empty());
    m.blocks.insert(at, BlockView::Unloaded);
    camp.corpse_pass(&mut m);
    assert!(m.dropped_gear.is_empty() && camp.pending_drops.len() == 1, "an unloaded place waits");
    assert!(!camp.rt.drops_landed, "nothing moved, nothing to save");

    let mut camp: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    m.blocks.insert(at, BlockView::Air);
    m.time += corpses::DROP_RETRY;
    camp.corpse_pass(&mut m);
    assert_eq!(m.corpse_cargo[&99], ["minecraft:apple"]);
    assert!(std::mem::take(&mut camp.rt.drops_landed), "a partial drop is saved at once");
    m.refused_drops.clear();
    m.time += corpses::DROP_RETRY;
    camp.corpse_pass(&mut m);
    assert!(camp.pending_drops.is_empty() && m.corpse_cargo[&99].is_empty());
    assert!(camp.rt.drops_landed, "a retried drop is saved at once");
    let mut want = vec!["minecraft:apple".to_owned(), "minecraft:bread".to_owned(), shirt];
    want.sort();
    assert_eq!(landed(&m), want, "each landed once");
}

/// In the game the camp step runs inside a host transaction, where the world refuses to drop an item; only the
/// server tick end is free. The Mock could always drop, which hid that nothing taken off a body ever landed.
fn game_ticks(camp: &mut Camp, m: &mut Mock, ticks: u64, until: impl Fn(&Camp, &Mock) -> bool) -> bool {
    for _ in 0..ticks {
        m.busy = true;
        camp.tick(m);
        m.busy = false;
        camp.retry_drops(m);
        if until(camp, m) {
            return true;
        }
        m.advance();
    }
    false
}

#[test]
fn a_haulers_strip_lands_although_the_camp_step_cannot_drop() {
    let (mut m, mut camp) = setup(2);
    let body = dressed_death(&mut camp, &mut m);
    assert!(camp.set_corpse_dont_strip(body, false));
    camp.colonists[0].priorities.set(Work::Haul, 1);
    m.pos.insert(camp.colonists[0].id, [8.5, 64.0, 7.5]);
    assert!(game_ticks(&mut camp, &mut m, 600, |_, m| !m.dropped_gear.is_empty()), "{}", camp.colonists[0].status);
    game_ticks(&mut camp, &mut m, 300, |_, _| false);
    assert_eq!(m.dropped_gear.len(), 4, "the shirt, chestplate, sword and shield, none twice");
    assert!(camp.pending_drops.is_empty());
}

#[test]
fn a_burial_shed_and_vanished_remains_land_from_inside_the_camp_step() {
    let (mut m, mut camp) = setup(2);
    let grave = [6, 64, 3];
    m.blocks.insert(grave, solid(GRAVE));
    dressed_death(&mut camp, &mut m);
    m.pos.insert(camp.colonists[0].id, [4.5, 64.0, 4.5]);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    assert!(game_ticks(&mut camp, &mut m, 600, |c, m| c.corpses.is_empty() && m.dropped_gear.len() == 4), "{}", camp.colonists[0].status);

    let (mut m, mut camp) = setup(2);
    dressed_death(&mut camp, &mut m);
    rot_pass(&mut camp, &mut m, 30 * DAY);
    assert!(camp.corpses.is_empty());
    assert!(game_ticks(&mut camp, &mut m, 5, |_, m| m.dropped_gear.len() == 4), "the remains are gone, their things are not");
    assert!(camp.pending_drops.is_empty());
}

#[test]
fn a_drop_refused_in_the_camp_step_is_kept_and_due_the_same_tick() {
    let (mut m, mut camp) = setup(2);
    let body = dressed_death(&mut camp, &mut m);
    m.busy = true;
    assert_eq!(camp.strip_body(body, &mut m), Ok(4));
    camp.corpse_pass(&mut m);
    assert!(m.dropped_gear.is_empty() && camp.pending_drops.len() == 1, "kept, not lost");
    assert!(camp.pending_drops[0].next_try <= m.time, "due at this tick's end, not after the retry delay");

    // A drop already waiting in a save comes out too, however often the camp step passes it.
    camp.pending_drops[0].next_try = m.time + corpses::DROP_RETRY;
    let mut camp: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert!(game_ticks(&mut camp, &mut m, corpses::DROP_RETRY + 5, |_, m| m.dropped_gear.len() == 4));
    assert!(camp.pending_drops.is_empty() && camp.limbo.len() == 1);
}

#[test]
fn stripped_things_far_from_the_camp_are_still_hauled() {
    let (mut m, mut camp) = setup(2);
    m.ranged_loose = true;
    let body = dressed_death(&mut camp, &mut m);
    let far = [camp.center[0] + 60, 64, camp.center[2]];
    camp.corpses[0].pos = far;
    m.loose.push(Loose { handle: 71, item: "minecraft:iron_sword".into(), count: 1, pos: [f64::from(far[0]) + 0.5, 64.0, f64::from(far[2]) + 0.5] });
    assert!(camp.collectable(&m).is_empty(), "out of hauling range");
    camp.strip_body(body, &mut m).unwrap();
    assert_eq!(camp.collectable(&m).iter().map(|l| l.handle).collect::<Vec<_>>(), [71]);
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert_eq!(back.body_piles, [far], "the spot survives a save");
    m.loose.clear();
    rot_pass(&mut camp, &mut m, 1);
    assert!(camp.body_piles.is_empty(), "nothing left there");
}

#[test]
fn burial_does_not_wait_when_nobody_can_strip() {
    let (mut m, mut camp) = setup(2);
    m.blocks.insert([6, 64, 3], solid(GRAVE));
    let body = dressed_death(&mut camp, &mut m);
    camp.rt.graves = vec![[6, 64, 3]];
    assert!(camp.set_corpse_dont_strip(body, false));
    let burying = |camp: &Camp, m: &Mock| {
        let mut board = Vec::new();
        camp.plan_burials(m, &mut board);
        !board.is_empty()
    };
    assert!(burying(&camp, &m), "no hauler to strip it");
    camp.colonists[0].priorities.set(Work::Haul, 1);
    assert!(!burying(&camp, &m), "a hauler strips it first");
}

#[test]
fn remains_that_vanish_leave_their_gear() {
    let (mut m, mut camp) = setup(2);
    dressed_death(&mut camp, &mut m);
    rot_pass(&mut camp, &mut m, 30 * DAY);
    rot_pass(&mut camp, &mut m, 30 * DAY);
    rot_pass(&mut camp, &mut m, 30 * DAY);
    assert!(camp.corpses.is_empty());
    camp.corpse_pass(&mut m);
    assert_eq!(m.dropped_gear.len(), 4);
}

#[test]
fn the_graveyard_blueprint_keeps_its_grave_spots_and_the_hut_needs_remembrance() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/foundry_settlements/foundry_blueprints/medievaloak");
    for (level, spots) in [(1u8, 8usize), (2, 12), (3, 22), (4, 32), (5, 42)] {
        let text = std::fs::read_to_string(root.join(format!("graveyard{level}.json"))).unwrap();
        let bp = crate::core::blueprint::Blueprint::from_import(&format!("graveyard_hut_{level}"), "medievaloak", &text).unwrap();
        assert_eq!(bp.graves.len(), spots, "level {level}");
        assert!(bp.graves.iter().all(|(p, f)| *f < 4 && bp.parts.iter().all(|part| part.at != *p)), "the builder leaves the spots empty");
    }
    // A finished graveyard order registers its spots, turned with the building.
    let (mut m, mut camp) = setup(1);
    let text = std::fs::read_to_string(root.join("graveyard1.json")).unwrap();
    let mut bp = crate::core::blueprint::Blueprint::from_import("graveyard_hut_1", "medievaloak", &text).unwrap();
    bp.parts.truncate(1);
    bp.volume = None;
    let first = bp.graves[0];
    let part = (bp.parts[0].at, bp.parts[0].block.clone());
    camp.research.grant_huts("graveyard");
    let order = camp.add_order(bp, [200, 64, 200], 1, None).unwrap();
    let at = camp.orders.iter().find(|o| o.id == order).unwrap().at(part.0);
    m.blocks.insert(at, solid(&part.1));
    camp.plan(&m);
    let wp = camp.workplaces.iter().find(|w| w.building_id() == "graveyard").expect("built").id;
    let turned = crate::core::blueprint::rotate(first.0, 1);
    assert_eq!(camp.grave_spots[&wp][0], ([200 + turned[0], 64 + turned[1], 200 + turned[2]], (first.1 + 1) % 4));
    let (_, fresh) = setup(1);
    assert!(crate::core::modules::gate(&fresh, "graveyard", 1).is_err(), "Remembrance first");
    let mut done = fresh;
    done.research.grant("civilian/remembrance");
    assert!(crate::core::modules::gate(&done, "graveyard", 1).is_ok());
}

#[test]
fn corpse_block_does_not_read_as_air() {
    assert!(!crate::core::reads_as_air(BLOCK, false, true));
}

#[test]
fn area_temp_override_stops_corpse_rot() {
    let (mut m, mut camp) = setup(1);
    let pos = [5, 64, 5];
    lay(&mut camp, &mut m, pos);
    camp.set_temp_override(crate::core::temperature::TempWho::Area(pos), -5.0, Some(60000), m.time);
    assert_eq!(camp.temp_at(&m, pos), Some(-5.0));
    rot_pass(&mut camp, &mut m, 5 * DAY);
    assert_eq!(camp.corpses[0].stage(), Stage::Fresh);
    assert_eq!(camp.corpses[0].rot, 0.0);
}

#[test]
fn colonist_missing_leg_leaves_corpse_draw_data_with_no_leg() {
    use crate::core::body::{Kind, Side, State};
    use crate::core::body_look::{self, Len};
    use crate::engine::corpse_render::corpse_looks_for;

    let (mut m, mut camp) = setup(1);
    let id = camp.colonists[0].id;
    let leg = camp.colonists[0].body.find(Kind::Leg, Side::Left).unwrap();
    camp.colonists[0].body.parts[leg].state = State::Missing;
    camp.colonists[0].apparel.dress(Garment::new(951, GarmentKind::Shirt, Material::Wool, Quality::Normal));

    let cid = camp.died(id, "wolf", [5, 64, 5], m.time).unwrap();
    camp.corpse_pass(&mut m);
    let looks = corpse_looks_for(&camp, |_| Vec::new());
    assert_eq!(looks.len(), 1);
    let look = &looks[0];
    assert_eq!(look.pos, [5, 64, 5]);
    assert_eq!(look.stage, 0);
    assert_eq!(look.garments.len(), 1);

    let sig = body_look::decode(&look.limbs);
    let dims = body_look::dims(&sig);
    assert_eq!(dims.leg[1], Len::Hidden, "missing left leg must be hidden in draw data");
    assert_eq!(dims.leg[0], Len::Px(body_look::FULL), "intact right leg stays full length");

    assert_eq!(camp.strip_body(cid, &mut m).unwrap(), 1);
    assert!(corpse_looks_for(&camp, |_| Vec::new())[0].garments.is_empty());
}

#[test]
fn corpse_draw_link_spawn_reload_haul_burial_and_rot() {
    use crate::engine::corpse_render::corpse_looks_for;

    let (mut m, mut camp) = setup(2);
    let dead = camp.colonists[0].id;
    let carrier = camp.colonists[1].id;

    // 1. Spawn
    let cid = camp.died(dead, "fall", [3, 64, 3], m.time).unwrap();
    camp.corpse_pass(&mut m);
    assert_eq!(m.block([3, 64, 3]).id(), Some(BLOCK));
    let before_reload = corpse_looks_for(&camp, |_| Vec::new());
    assert_eq!(before_reload.len(), 1);

    // 2. Rot stages
    camp.corpses[0].rot = 1.5;
    assert_eq!(corpse_looks_for(&camp, |_| Vec::new())[0].stage, 1);
    camp.corpses[0].rot = 2.5;
    assert_eq!(corpse_looks_for(&camp, |_| Vec::new())[0].stage, 2);
    camp.corpses[0].rot = 0.0;

    // 3. Unload/reload
    let json = serde_json::to_string(&camp).unwrap();
    let mut camp: Camp = serde_json::from_str(&json).unwrap();
    m.blocks.remove(&[3, 64, 3]);
    camp.corpses[0].placed = false;
    camp.corpse_pass(&mut m);
    assert_eq!(m.block([3, 64, 3]).id(), Some(BLOCK));
    assert_eq!(corpse_looks_for(&camp, |_| Vec::new()), before_reload);

    // 4. Haul to dump
    let t = m.time;
    let dump = [10, 64, 10];
    camp.haul_corpse(carrier, &mut m, cid, dump, false, t).unwrap();
    assert_ne!(m.block([3, 64, 3]).id(), Some(BLOCK));
    assert!(corpse_looks_for(&camp, |_| Vec::new()).is_empty());
    camp.haul_corpse(carrier, &mut m, cid, dump, false, t + 20).unwrap();
    camp.corpse_pass(&mut m);
    assert_eq!(m.block(dump).id(), Some(BLOCK));
    let moved = corpse_looks_for(&camp, |_| Vec::new());
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].pos, dump);
    assert_eq!(moved[0].female, before_reload[0].female);
    assert_eq!(moved[0].suffix, before_reload[0].suffix);

    // 5. Burial removes record, block, and draw entry
    let grave = [6, 64, 6];
    m.blocks.insert(grave, solid(GRAVE));
    camp.haul_corpse(carrier, &mut m, cid, grave, true, t + 40).unwrap();
    camp.haul_corpse(carrier, &mut m, cid, grave, true, t + 60).unwrap();
    camp.corpse_pass(&mut m);
    assert!(camp.corpses.is_empty());
    assert_ne!(m.block(dump).id(), Some(BLOCK));
    assert!(corpse_looks_for(&camp, |_| Vec::new()).is_empty());
}

#[test]
fn a_hauler_strips_a_body_before_burial() {
    let (mut m, mut camp) = setup(2);
    m.blocks.insert([6, 64, 3], solid(GRAVE));
    let body = dressed_death(&mut camp, &mut m);
    camp.set_corpse_dont_strip(body, false);
    m.pos.insert(camp.colonists[0].id, [4.5, 64.0, 4.5]);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    assert!(run(&mut camp, &mut m, 900, |c, _| c.corpses.iter().all(|x| !x.dressed())), "{}", camp.colonists[0].status);
    assert!(camp.burials.is_empty(), "stripped before burial");
    assert!(m.dropped_gear.iter().any(|(i, _, _)| i == "minecraft:iron_sword"));
}

#[test]
fn the_strip_rule_and_dont_strip_stop_the_job_and_let_burial_go_on() {
    let (mut m, mut camp) = setup(2);
    m.blocks.insert([6, 64, 3], solid(GRAVE));
    let body = dressed_death(&mut camp, &mut m);
    camp.rt.graves = vec![[6, 64, 3]];
    camp.colonists[0].priorities.set(Work::Haul, 1);
    let jobs = |camp: &Camp, m: &Mock| {
        let mut board = Vec::new();
        camp.plan_stripping(&mut board);
        camp.plan_burials(m, &mut board);
        board.into_iter().map(|j| j.detail).collect::<Vec<_>>()
    };
    assert!(matches!(jobs(&camp, &m)[..], [Detail::Bury { .. }]), "colonists keep their gear by default");
    assert!(camp.set_corpse_dont_strip(body, false));
    assert!(matches!(jobs(&camp, &m)[..], [Detail::Strip]));
    camp.strip_before_bury = false;
    assert!(matches!(jobs(&camp, &m)[..], [Detail::Bury { .. }]));
    assert_eq!(camp.finish_strip(body, &mut m), Ok(true));
    assert!(camp.corpses[0].dressed(), "a rule turned off mid-job leaves the body dressed");
    camp.strip_before_bury = true;
    camp.set_corpse_dont_strip(body, true);
    assert!(matches!(jobs(&camp, &m)[..], [Detail::Bury { .. }]));
    let back: Camp = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert!(back.corpses[0].kept_dressed() && back.strip_before_bury);
}

#[test]
fn the_corpse_window_toggles_the_rule_and_dont_strip() {
    use crate::core::screens::{Click, Live, Screen};
    let (mut m, mut camp) = setup(2);
    let body = dressed_death(&mut camp, &mut m);
    let view = |camp: &Camp| crate::core::ui::build::view(camp, Screen::Corpse(body), camp.owner, &Live::default(), 0).unwrap().1.rows;
    let rows = view(&camp);
    assert!(rows.contains(&Click::StripRule { on: false }) && rows.contains(&Click::DontStrip { corpse: body, on: false }));
    assert_eq!(crate::core::screens::click_needs(&Click::StripRule { on: false }), Some(crate::core::permissions::Action::ManageHuts));
    camp.strip_before_bury = false;
    camp.set_corpse_dont_strip(body, false);
    let rows = view(&camp);
    assert!(rows.contains(&Click::StripRule { on: true }) && rows.contains(&Click::DontStrip { corpse: body, on: true }));
}

/// The dressed body of `dressed_death`, buried by colonist 0 in a grave block at `[6, 64, 3]`.
fn bury_the_dressed(camp: &mut Camp, m: &mut Mock) -> Pos {
    let grave = [6, 64, 3];
    m.blocks.insert(grave, solid(GRAVE));
    dressed_death(camp, m);
    m.pos.insert(camp.colonists[0].id, [4.5, 64.0, 4.5]);
    camp.colonists[0].priorities.set(Work::Haul, 1);
    assert!(run(camp, m, 600, |c, _| c.corpses.is_empty()), "{}", camp.colonists[0].status);
    grave
}

#[test]
fn burial_then_exhuming_gives_each_gear_item_exactly_once() {
    use crate::core::body::{Kind, Side, State};
    let (mut m, mut camp) = setup(2);
    let arm = camp.colonists[1].body.find(Kind::Arm, Side::Left).unwrap();
    camp.colonists[1].body.parts[arm].state = State::Missing;
    let name = camp.colonists[1].name.clone();
    let grave = bury_the_dressed(&mut camp, &mut m);
    let kept = camp.burials[0].body.as_deref().expect("the record keeps the body").clone();
    rot_pass(&mut camp, &mut m, DAY);
    assert!(camp.corpses.is_empty() && camp.burials.len() == 1, "a standing grave keeps its body");

    m.blocks.remove(&grave);
    rot_pass(&mut camp, &mut m, perish::PASS);
    rot_pass(&mut camp, &mut m, perish::PASS);
    assert!(camp.burials.is_empty());
    assert_eq!(camp.corpses.len(), 1, "one body, once");
    let c = &camp.corpses[0];
    assert_eq!((c.id, c.name.as_str(), c.stage()), (kept.id, name.as_str(), kept.stage()));
    let snap = c.snapshot.as_ref().expect("snapshot");
    assert_eq!(snap.colonist.body.parts[arm].state, State::Missing);
    assert!(c.gear.is_empty() && c.apparel.is_empty(), "what fell at the burial stays fallen");
    let mut dropped: Vec<&str> = m.dropped_gear.iter().map(|(i, ..)| i.as_str()).collect();
    dropped.sort_unstable();
    let shirt = GarmentKind::Shirt.item_id(Material::Wool);
    let mut want = vec![shirt.as_str(), "minecraft:iron_chestplate", "minecraft:iron_sword", "minecraft:shield"];
    want.sort_unstable();
    assert_eq!(dropped, want);
    assert!(camp.memorials.iter().any(|x| x.name == name && x.buried.is_none()));
}

#[test]
fn an_exhumed_body_can_be_revived_and_is_not_buried_again_by_itself() {
    let (mut m, mut camp) = setup(2);
    let grave = bury_the_dressed(&mut camp, &mut m);
    let id = camp.burials[0].body.as_ref().unwrap().id;
    assert!(camp.can_revive_corpse(id).is_err(), "a buried body is out of reach");
    m.blocks.remove(&grave);
    rot_pass(&mut camp, &mut m, perish::PASS);
    camp.corpse_pass(&mut m);
    assert!(camp.corpses[0].placed);
    assert!(camp.can_revive_corpse(id).is_ok());
    m.blocks.insert([8, 64, 3], solid(GRAVE));
    assert!(!run(&mut camp, &mut m, 600, |c, _| c.corpses.is_empty()), "nobody takes it back to a grave");
    let out = camp.revive_corpse(id, 0xD, m.time, &mut m).expect("revived");
    assert_eq!(camp.colonists.len(), 2);
    assert!(camp.colonists.iter().any(|c| c.id == out.id));
}

#[test]
fn a_grave_saved_without_its_body_loads_and_stays_shut() {
    let (mut m, mut camp) = setup(2);
    let grave = bury_the_dressed(&mut camp, &mut m);
    let mut val: serde_json::Value = serde_json::from_str(&serde_json::to_string(&camp).unwrap()).unwrap();
    assert!(val["burials"][0].as_object_mut().unwrap().remove("body").is_some());
    let mut camp: Camp = serde_json::from_str(&val.to_string()).unwrap();
    assert!(camp.burials[0].body.is_none());
    m.blocks.remove(&grave);
    rot_pass(&mut camp, &mut m, perish::PASS);
    assert!(camp.corpses.is_empty());
    assert_eq!(camp.burials.len(), 1);
}

#[test]
fn the_loot_window_names_the_items_and_offers_take_and_take_all() {
    use crate::core::screens::{Click, Live, Screen};
    use crate::core::ui::{build, paper::Row, view::{Body, Txt}};
    let (mut camp, ..) = crate::core::ui::paper_tests::camp();
    camp.raider_died("Ada", None, [0, 64, 0], 0);
    let body = camp.corpses.last().unwrap().id;
    camp.corpses.last_mut().unwrap().placed = true;
    camp.set_corpse_gear(body, 7, vec![crate::core::corpses::Gear::from_slot("minecraft:iron_sword", crate::core::Slot::MainHand)]);
    let live = Live { corpse_loot: vec![("minecraft:iron_sword".into(), 1, Some(vec![1])), ("minecraft:bread".into(), 3, Some(vec![2]))], ..Default::default() };
    let (view, targets) = build::view(&camp, Screen::Corpse(body), camp.owner, &live, 0).unwrap();
    let Body::Bench(page) = view.body else { panic!("a paper page") };
    let titles: Vec<&Txt> = page.rows.iter().filter_map(|r| match r { Row::Goods { title, .. } => Some(title), _ => None }).collect();
    assert_eq!(titles, [&Txt::item("minecraft:iron_sword"), &Txt::item("minecraft:bread")]);
    let empty = Txt::key("ui.foundry_settlements.inventory_empty");
    let free = page.rows.iter().filter(|r| matches!(r, Row::Pair { right, .. } if *right == empty)).count();
    assert_eq!(free, 5 + 14, "five free gear slots and fourteen free pack slots");
    assert_eq!(targets.rows.iter().filter(|c| matches!(c, Click::CorpseTakeAll { .. })).count(), 1);
    assert_eq!(targets.rows.iter().filter(|c| matches!(c, Click::CorpseTake { .. })).count(), 2);
}
