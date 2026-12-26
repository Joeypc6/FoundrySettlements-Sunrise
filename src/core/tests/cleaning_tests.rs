//! Cleaning work: idle colonists with a cleaning priority scrub blood, vomit and dirt decals, rooms first.

use super::*;
use crate::core::chores::{CLEAN_BOARD, clean_dwell, clean_rank, tidy_rank};
use crate::core::filth::Kind;
use crate::core::rooms::{Building, Hint, Role};

const BLOOD: &str = "foundry_settlements:filth_blood";
const VOMIT: &str = "foundry_settlements:filth_vomit";

fn count(m: &Mock) -> usize {
    m.blocks.keys().filter(|p| m.filth_at(**p).is_some()).count()
}

fn solid(id: &str) -> BlockView {
    BlockView::Block { id: id.into(), mature: false }
}

/// A 5 x 5 cobblestone hut on a plank floor (y = 99), roofed at y = 102: the room is x 9..=11, z 31..=33.
fn hut(m: &mut Mock) -> (Pos, Pos) {
    for x in 8..=12 {
        for z in 30..=34 {
            m.blocks.insert([x, 99, z], solid("minecraft:oak_planks"));
            let edge = x == 8 || x == 12 || z == 30 || z == 34;
            for y in 100..=101 {
                if edge {
                    m.blocks.insert([x, y, z], solid("minecraft:cobblestone"));
                }
            }
            m.blocks.insert([x, 102, z], solid("minecraft:oak_planks"));
        }
    }
    // The yard south of the hut: a plank apron, so the outdoor decal has a floor.
    for x in 8..=12 {
        for z in 35..=38 {
            m.blocks.insert([x, 99, z], solid("minecraft:oak_planks"));
        }
    }
    ([8, 100, 30], [12, 102, 34])
}

/// A camp centred on the yard (so the outdoor decal is nearer the centre than the room's) with the hut
/// scanned as a room, and one cleaner standing in the yard.
fn setup(m: &mut Mock) -> Camp {
    m.time = 1_000_000;
    let bounds = hut(m);
    let mut camp = camp_with(1, m);
    camp.center = [10, 100, 36];
    camp.rt.rooms.extra.push(Building { id: u32::MAX, bounds, hint: Hint::default() });
    camp.colonists[0].priorities.set(Work::Clean, 1);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [10.5, 100.0, 37.5]);
    camp.rescan_rooms(m);
    assert!(camp.rt.rooms.room_at([10, 100, 32]).is_some(), "the hut is a room");
    camp
}

#[test]
fn filth_in_a_camp_room_is_cleaned_by_an_idle_colonist_and_the_decal_is_gone() {
    let mut m = Mock::default();
    let mut camp = setup(&mut m);
    let spot = [10, 100, 32];
    m.blocks.insert(spot, solid(BLOOD));
    assert!(run(&mut camp, &mut m, 800, |_, m| m.filth_at(spot).is_none()), "{}", camp.colonists[0].status);
    assert_eq!(m.block(spot), BlockView::Air);
    camp.tick(&mut m);
    assert!(camp.colonists[0].xp.0[Work::Clean.index()] > 0, "cleaning earns Cleaner xp");
}

#[test]
fn rooms_come_first_and_the_home_areas_open_ground_last() {
    let mut m = Mock::default();
    let mut camp = setup(&mut m);
    let (inside, outside) = ([10, 100, 32], [10, 100, 37]);
    m.blocks.insert(inside, solid(VOMIT));
    m.blocks.insert(outside, solid(BLOOD));
    assert!(run(&mut camp, &mut m, 800, |_, m| m.filth_at(inside).is_none() || m.filth_at(outside).is_none()));
    assert!(m.filth_at(inside).is_none() && m.filth_at(outside).is_some(), "the room's first, though the yard's is nearer the camp's centre");
    assert!(run(&mut camp, &mut m, 800, |_, m| m.filth_at(outside).is_none()));
}

#[test]
fn the_six_places_rank_in_order() {
    let places = [Some(Role::Hospital), Some(Role::Kitchen), Some(Role::Dining), Some(Role::Bedroom), Some(Role::Storeroom)];
    let ranks: Vec<u8> = places.iter().map(|r| clean_rank(*r)).chain([clean_rank(None)]).collect();
    assert_eq!(ranks, [0, 1, 2, 3, 4, 5]);
    for sleeping in [Role::Barracks, Role::PrisonCell, Role::PrisonBarracks] {
        assert_eq!(clean_rank(Some(sleeping)), 3);
    }
}

/// A camp with one-cell rooms of each role plus filth in the stockpile zone and past the home area.
fn ranked(m: &mut Mock) -> (Camp, [Pos; 7]) {
    let mut camp = setup(m);
    let hut = camp.rt.rooms.rooms[0].clone();
    camp.rt.rooms.rooms.clear();
    let roles = [Role::Hospital, Role::Kitchen, Role::Dining, Role::Bedroom, Role::Room];
    let mut cells = [[10, 64, 10]; 7];
    for (k, role) in roles.into_iter().enumerate() {
        let p = [20 - k as i32 * 3, 64, 36];
        let mut room = hut.clone();
        (room.role, room.cells, room.min, room.max) = (role, std::sync::Arc::new([p].into()), p, p);
        camp.rt.rooms.rooms.push(room);
        cells[k] = p;
    }
    cells[6] = [40, 64, 0];
    for p in cells {
        m.set_filth(p, Some((Kind::Dirt, 1))).unwrap();
        camp.filth.insert(p);
    }
    camp.center = [10, 64, 36];
    camp.rt.litter.clear();
    (camp, cells)
}

fn tidy_jobs(camp: &mut Camp, m: &Mock) -> Vec<(Pos, u8, bool)> {
    let mut board = Vec::new();
    camp.plan_chores(m, &mut board);
    board.iter().filter_map(|j| Some((j.at, tidy_rank(j)?, j.urgent))).collect()
}

#[test]
fn the_board_ranks_places_and_leaves_what_is_past_the_home_area() {
    let mut m = Mock::default();
    let (mut camp, cells) = ranked(&mut m);
    let jobs = tidy_jobs(&mut camp, &m);
    let want: Vec<(Pos, u8, bool)> = (0..6).map(|k| (cells[k], k as u8, k < 5)).collect();
    assert_eq!(jobs, want);
    for p in &cells[..6] {
        m.set_filth(*p, None).unwrap();
    }
    assert!(tidy_jobs(&mut camp, &m).is_empty(), "past the home area");
    camp.area_paint(crate::core::areas::Target::Home, cells[6], cells[6], false).unwrap();
    assert_eq!(tidy_jobs(&mut camp, &m), vec![(cells[6], 5, false)], "painted into it");
    assert_eq!(camp.filth.len(), 1, "cleaned entries left the index");
}

#[test]
fn the_home_area_has_edges_and_restricted_zones_are_never_cleaned() {
    let mut m = Mock::default();
    let mut camp = setup(&mut m);
    camp.rt.litter.clear();
    // The stockpile zone is x 9..=11, z 9..=11; the home area reaches 4 blocks past it.
    camp.center = [10, 64, 40];
    let (stock, beside, edge, past) = ([11, 64, 11], [12, 64, 11], [15, 64, 10], [16, 64, 10]);
    for p in [stock, beside, edge, past] {
        m.set_filth(p, Some((Kind::Dirt, 1))).unwrap();
        camp.filth.insert(p);
    }
    let mut found = tidy_jobs(&mut camp, &m);
    found.sort_unstable();
    assert_eq!(found, vec![(stock, 5, false), (beside, 5, false), (edge, 5, false)]);
    camp.add_zone(ZoneKind::Restricted, stock, stock).unwrap();
    let mut found = tidy_jobs(&mut camp, &m);
    found.sort_unstable();
    assert_eq!(found, vec![(beside, 5, false), (edge, 5, false)]);
}

#[test]
fn the_board_holds_twelve_cleaning_jobs() {
    let mut m = Mock::default();
    let mut camp = setup(&mut m);
    camp.rt.litter.clear();
    camp.area_paint(crate::core::areas::Target::Home, [0, 64, 20], [19, 64, 20], false).unwrap();
    for x in 0..20 {
        m.set_filth([x, 64, 20], Some((Kind::Dirt, 1))).unwrap();
        camp.filth.insert([x, 64, 20]);
    }
    assert_eq!(tidy_jobs(&mut camp, &m).len(), CLEAN_BOARD);
}

#[test]
fn cleaning_takes_each_levels_work_and_a_partial_clean_stays() {
    assert_eq!(clean_dwell(Kind::Blood, Some("minecraft:oak_planks")), 28);
    assert_eq!(clean_dwell(Kind::Dirt, None), 14);
    assert_eq!(clean_dwell(Kind::Bile, Some("foundry_settlements:sterile_tile")), 16);
    assert_eq!(clean_dwell(Kind::Blood, Some("minecraft:iron_block")), 21);
    let mut m = Mock::default();
    let mut camp = setup(&mut m);
    let spot = [10, 100, 32];
    m.set_filth(spot, Some((Kind::Blood, 5))).unwrap();
    camp.filth.insert(spot);
    let level = |m: &Mock| m.filth_at(spot).map_or(0, |f| f.1);
    assert!(run(&mut camp, &mut m, 1000, |_, m| level(m) == 4));
    let first = m.time;
    assert!(run(&mut camp, &mut m, 1000, |_, m| level(m) == 3));
    let speed = camp.colonists[0].speed(Work::Clean) * camp.colonists[0].capacities().work_speed(body::work_class(Work::Clean));
    let took = (m.time - first) as f32;
    assert!((took - 28.0 / speed).abs() <= 3.0, "{took} at speed {speed}");
    // Called away: what is left stays.
    camp.colonists[0].priorities.set(Work::Clean, 0);
    camp.abort(0);
    assert!(!run(&mut camp, &mut m, 300, |_, m| level(m) != 3));
    camp.colonists[0].priorities.set(Work::Clean, 1);
    let xp = camp.colonists[0].xp.0[Work::Clean.index()];
    assert!(run(&mut camp, &mut m, 1000, |_, m| level(m) == 0));
    camp.tick(&mut m);
    assert!(camp.colonists[0].xp.0[Work::Clean.index()] >= xp + 3, "once a level");
}

#[test]
fn a_busy_colonist_does_not_clean() {
    let mut m = Mock::default();
    let mut camp = setup(&mut m);
    let spot = [10, 100, 32];
    m.blocks.insert(spot, solid(BLOOD));
    let held = [10, 100, 37];
    camp.colonists[0].order = Some(crate::core::camp::DirectOrder::MoveTo(held));
    assert!(!run(&mut camp, &mut m, 600, |_, m| m.filth_at(spot).is_none()), "a colonist on a move order stays put");
    assert_eq!(m.block(spot), solid(BLOOD));
    // Once released, the colonist cleans.
    camp.colonists[0].order = None;
    camp.colonists[0].task = None;
    assert!(run(&mut camp, &mut m, 800, |_, m| m.filth_at(spot).is_none()));
}

#[test]
fn a_colonist_who_turned_cleaning_off_leaves_the_filth() {
    let mut m = Mock::default();
    let mut camp = setup(&mut m);
    camp.colonists[0].priorities.set(Work::Clean, 0);
    let spot = [10, 100, 32];
    m.blocks.insert(spot, solid(BLOOD));
    assert!(!run(&mut camp, &mut m, 600, |_, m| m.filth_at(spot).is_none()));
}

#[test]
fn cleaning_a_room_raises_its_cleanliness_and_the_next_scan_sees_it() {
    let mut m = Mock::default();
    let mut camp = setup(&mut m);
    let cell = [10, 100, 32];
    let clean = camp.rt.rooms.room_at(cell).unwrap().stats.cleanliness;
    for spot in [[10, 100, 32], [9, 100, 33], [11, 100, 31]] {
        m.blocks.insert(spot, solid(BLOOD));
    }
    camp.rescan_rooms(&m);
    let dirty = camp.rt.rooms.room_at(cell).unwrap();
    assert_eq!(dirty.filth, 3);
    assert!(dirty.stats.cleanliness < clean, "filth lowers it: {} vs {clean}", dirty.stats.cleanliness);
    let dirty_stat = dirty.stats.cleanliness;
    assert!(run(&mut camp, &mut m, 3000, |_, m| count(m) == 0));
    camp.rescan_rooms(&m);
    let after = camp.rt.rooms.room_at(cell).unwrap();
    assert_eq!(after.filth, 0);
    assert!(after.stats.cleanliness > dirty_stat, "{} vs {dirty_stat}", after.stats.cleanliness);
    assert!((after.stats.cleanliness - clean).abs() < 1e-4, "back to the clean value");
}
