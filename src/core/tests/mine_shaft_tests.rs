use super::*;
use crate::core::mine_hazard::Hazard;
use crate::core::mine_shaft::{self, Shaft, TUNNEL};
use crate::core::mine_site::{self, State, Stop};
use crate::core::pathing;
use std::collections::BTreeSet;

const HUT: Pos = [0, 64, 20];

fn air() -> BlockView {
    BlockView::Air
}

fn solid(id: &str) -> BlockView {
    BlockView::Block {
        id: id.into(),
        mature: false,
    }
}

/// A finished mine hut at `HUT`, its blocks in the world and a barrel for its chest.
fn mine(m: &mut Mock, camp: &mut Camp, bp: Blueprint) -> u32 {
    mine_turned(m, camp, bp, 0)
}

fn mine_turned(m: &mut Mock, camp: &mut Camp, mut bp: Blueprint, rot: u8) -> u32 {
    for p in &mut bp.parts {
        if p.block == "minecraft:chest" {
            p.block = "minecraft:barrel".into();
            p.item = "minecraft:barrel".into();
        }
    }
    let order = camp.place_order(bp, HUT, rot, None, &[], None).unwrap();
    let placed: Vec<(Pos, String)> = {
        let o = camp.orders.iter().find(|o| o.id == order).unwrap();
        (0..o.blueprint.parts.len())
            .map(|k| (o.part_pos(k), o.blueprint.parts[k].block.clone()))
            .collect()
    };
    for (p, id) in placed {
        if id == "minecraft:barrel" {
            m.containers.insert(p, Counts::new());
        }
        m.blocks.insert(p, solid(&id));
    }
    camp.finish_order(order, 1);
    camp.workplaces.last().unwrap().id
}

fn setup(colonists: usize, tier: u8) -> (Camp, Mock, Shaft) {
    let mut m = Mock::default();
    let mut camp = camp_with(colonists, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    camp.research.grant("Masonry");
    mine(&mut m, &mut camp, blueprint::hut(Work::Mine, tier));
    let shaft = mine_shaft::geometry(&camp, &camp.workplaces[0]).unwrap();
    (camp, m, shaft)
}

fn supplies(m: &mut Mock) {
    for (item, n) in [
        ("minecraft:ladder", 64),
        ("minecraft:torch", 64),
        ("minecraft:oak_planks", 256),
        ("minecraft:iron_pickaxe", 2),
        ("minecraft:iron_shovel", 2),
        ("minecraft:bread", 64),
    ] {
        stock(m, item, n);
    }
}

/// Ladders down to `level`, as miners would have left them.
fn sunk(m: &mut Mock, shaft: &Shaft, level: u8) {
    for y in shaft.level_y(level)..shaft.head {
        m.blocks.insert(shaft.at(y), solid("minecraft:ladder"));
    }
}

fn board(camp: &mut Camp, m: &Mock) -> Vec<jobs::Job> {
    let mut board = Vec::new();
    mine_shaft::plan(camp, m, &mut board);
    board
}

fn digs(board: &[jobs::Job]) -> BTreeSet<Pos> {
    board
        .iter()
        .filter_map(|j| {
            if let JobKey::Dig { pos } = j.key {
                Some(pos)
            } else {
                None
            }
        })
        .collect()
}

fn built_stops(camp: &Camp) -> usize {
    camp.mine_sites[0]
        .stops
        .iter()
        .filter(|s| s.2 == Stop::Built)
        .count()
}

/// Ladders run unbroken from the top; under the first cell without one nothing is open.
fn way_out(m: &Mock, shaft: &Shaft) {
    let mut ended = false;
    // The mock's ground ends under the hut's floor, so the topmost cell may stay open.
    let open = m.block(shaft.at(shaft.head - 1)) == air();
    for y in (shaft.level_y(shaft.levels)..shaft.head - i32::from(open)).rev() {
        match m.block(shaft.at(y)).id() {
            Some("minecraft:ladder") => assert!(!ended, "a ladder under a gap at {y}"),
            None => {
                assert!(!ended, "two cells without a ladder at {y}");
                ended = true;
            }
            Some(_) => ended = true,
        }
    }
}

/// Whether a colonist in `from` can climb out and walk away from the shaft.
fn climbs_out(m: &Mock, shaft: &Shaft, from: Pos) -> bool {
    let read = |p: Pos| match m.block(p) {
        BlockView::Unloaded => pathing::Cell::UNKNOWN,
        BlockView::Air => pathing::Cell::AIR,
        BlockView::Block { id, .. } if id.ends_with("torch") => pathing::Cell::AIR,
        BlockView::Block { id, .. } if id == "minecraft:ladder" => {
            pathing::Cell::of(&id, false, &[])
        }
        BlockView::Block { id, .. } => {
            pathing::Cell::of(&id, false, &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]])
        }
    };
    let at = [
        f64::from(from[0]) + 0.5,
        f64::from(from[1]),
        f64::from(from[2]) + 0.5,
    ];
    let [x, _, z] = shaft.cell(shaft.facing, 3, 0, 0);
    pathing::find(&read, at, [x, shaft.head - 1, z]).is_some_and(|p| p.complete)
}

fn level_done(m: &Mock, shaft: &Shaft, level: u8) -> bool {
    shaft.tunnels().into_iter().all(|dir| {
        (1..=TUNNEL).all(|s| {
            shaft
                .slice(level, dir, s)
                .into_iter()
                .all(|(p, want)| mine_site::state(m, p, want) == State::Done)
        })
    })
}

/// Ticks until `level` is dug, checking the way out after every tick.
fn dig_level(
    camp: &mut Camp,
    m: &mut Mock,
    shaft: &Shaft,
    level: u8,
    stop: impl Fn(&Camp, &Mock) -> bool,
) -> bool {
    for t in 0..120_000u64 {
        camp.tick(m);
        way_out(m, shaft);
        if t % 200 == 0 {
            for dir in shaft.tunnels() {
                for s in 1..TUNNEL {
                    let p = shaft.cell(dir, s, 0, shaft.level_y(level));
                    if m.block(p) == air() && m.block([p[0], p[1] + 1, p[2]]) == air() {
                        assert!(climbs_out(m, shaft, p), "no way out from {p:?} at tick {t}");
                    }
                }
            }
        }
        if stop(camp, m) || level_done(m, shaft, level) {
            return true;
        }
        m.advance();
    }
    false
}

#[test]
fn a_mine_hut_without_a_ladder_sinks_its_shaft_behind_its_largest_tier() {
    let (_, _, shaft) = setup(0, 1);
    // Half width 6 at level 5: the cell behind that back wall, facing away from it, from level 1 on.
    assert_eq!(
        (shaft.col, shaft.head, shaft.facing, shaft.levels),
        ([0, 13], 65, [0, -1], 1)
    );
    let (_, _, deep) = setup(0, 5);
    assert_eq!((deep.col, deep.levels), ([0, 13], 5));
    assert_eq!(deep.level_y(5), 35);
}

#[test]
fn a_blueprint_ladder_going_under_the_floor_is_the_shaft() {
    let mut m = Mock::default();
    let mut camp = camp_with(0, &mut m);
    let mut bp = blueprint::hut(Work::Mine, 1);
    for y in [-1, -2] {
        bp.parts.push(blueprint::Part {
            at: [1, y, 1],
            block: "minecraft:ladder".into(),
            item: "minecraft:ladder".into(),
            facing: None,
            props: vec![("facing".into(), "east".into())],
        });
    }
    mine(&mut m, &mut camp, bp);
    let shaft = mine_shaft::geometry(&camp, &camp.workplaces[0]).unwrap();
    assert_eq!((shaft.col, shaft.head, shaft.facing), ([1, 21], 62, [1, 0]));
}

#[test]
fn miners_dig_a_ladder_shaft_then_framed_and_lit_tunnels_and_nothing_is_lost() {
    let (mut camp, mut m, shaft) = setup(2, 1);
    supplies(&mut m);
    let before: Vec<u32> = [
        "minecraft:ladder",
        "minecraft:torch",
        "minecraft:oak_planks",
    ]
    .map(|i| total(&m, i))
    .to_vec();
    assert!(
        dig_level(&mut camp, &mut m, &shaft, 1, |_, _| false),
        "level 1 unfinished: {:?}",
        camp.mine_sites
    );
    assert_eq!(m.block(shaft.at(shaft.head - 1)), air());
    for y in shaft.level_y(1)..shaft.head - 1 {
        assert_eq!(m.block(shaft.at(y)).id(), Some("minecraft:ladder"), "y {y}");
        assert_eq!(
            m.props
                .get(&(shaft.at(y), "facing".into()))
                .map(String::as_str),
            Some("north")
        );
    }
    let y = shaft.level_y(1);
    for dir in shaft.tunnels() {
        for s in [4, 8, 12] {
            for (side, up) in [(-1, 0), (-1, 1), (-1, 2), (0, 2), (1, 0), (1, 1), (1, 2)] {
                assert_eq!(
                    m.block(shaft.cell(dir, s, side, y + up)).id(),
                    Some("minecraft:oak_planks"),
                    "{dir:?} {s} {side} {up}"
                );
            }
            assert_eq!(
                m.block(shaft.cell(dir, s, 0, y)),
                air(),
                "the way through the frame stays open"
            );
        }
    }
    for dir in shaft.tunnels() {
        assert_eq!(
            m.block(shaft.cell(dir, 7, -1, y)).id(),
            Some("minecraft:torch"),
            "{dir:?}"
        );
    }
    // Every ladder, torch and plank is in the world, a chest or a pack; every block broken dropped once.
    let after: Vec<u32> = [
        "minecraft:ladder",
        "minecraft:torch",
        "minecraft:oak_planks",
    ]
    .map(|i| total(&m, i))
    .to_vec();
    assert_eq!(after, before);
    let held = |i: &str| {
        m.containers
            .values()
            .chain(m.cargo.values())
            .map(|c| c.get(i).copied().unwrap_or(0))
            .sum::<u32>()
    };
    assert_eq!(held("minecraft:dirt") as usize, m.broken.len());
    // The progress is read from the blocks on the next look at the mine.
    assert!(
        run(&mut camp, &mut m, 7000, |c, _| c.mine_sites[0].reached
            == [36]),
        "{:?}",
        camp.mine_sites
    );
}

#[test]
fn a_save_in_the_middle_of_a_tunnel_goes_on_where_the_blocks_stand() {
    let (mut camp, mut m, shaft) = setup(2, 1);
    supplies(&mut m);
    let y = shaft.level_y(1);
    let third = shaft.cell(shaft.facing, 3, 0, y);
    assert!(dig_level(&mut camp, &mut m, &shaft, 1, |_, m| m
        .block(third)
        == air()));
    assert!(
        !level_done(&m, &shaft, 1),
        "saved too late to show anything"
    );
    let mut loaded = camp::decode(&camp::encode(&camp)).unwrap();
    assert!(
        dig_level(&mut loaded, &mut m, &shaft, 1, |_, _| false),
        "{:?}",
        loaded.mine_sites
    );
    way_out(&m, &shaft);
}

#[test]
fn a_save_from_before_mine_buildings_dug_loads_without_sites() {
    let old = camp::encode(&Camp::new(7, "t", [0, 64, 0]));
    assert!(!old.contains("mine_sites"));
    assert!(camp::decode(&old).unwrap().mine_sites.is_empty());
}

#[test]
fn the_shaft_is_dug_one_cell_at_a_time_and_each_gets_its_ladder_before_the_next() {
    let (mut camp, mut m, shaft) = setup(1, 1);
    // The top cell is open air over the ground: the dig starts in the ground.
    let first = shaft.at(shaft.head - 2);
    assert_eq!(digs(&board(&mut camp, &m)), [first].into());
    m.blocks.insert(first, air());
    let jobs = board(&mut camp, &m);
    assert_eq!(
        jobs.iter().map(|j| j.key.clone()).collect::<Vec<_>>(),
        [JobKey::MineSet { pos: first }]
    );
    m.blocks.insert(first, solid("minecraft:ladder"));
    assert_eq!(
        digs(&board(&mut camp, &m)),
        [shaft.at(shaft.head - 3)].into()
    );
}

#[test]
fn a_hut_floor_set_into_the_ground_gets_a_ladder_at_floor_height() {
    let (mut camp, mut m, shaft) = setup(1, 1);
    let top = shaft.head - 1;
    let beside = shaft.cell(shaft.facing, 1, 0, top);
    m.blocks.insert(beside, solid("minecraft:dirt"));
    // Earth in the cell, the yard behind it open: it is dug, and then left open as the way out.
    m.blocks.insert(shaft.at(top), solid("minecraft:dirt"));
    assert_eq!(digs(&board(&mut camp, &m)), [shaft.at(top)].into());
    m.blocks.insert(shaft.at(top), air());
    assert_eq!(digs(&board(&mut camp, &m)), [shaft.at(top - 1)].into());
    assert!(camp.mine_sites.iter().all(|s| s.stops.is_empty()), "open air is no cave");
    // Earth on both sides: a ladder.
    m.blocks.insert(shaft.wall(top), solid("minecraft:dirt"));
    let jobs = board(&mut camp, &m);
    assert_eq!(
        jobs.iter().map(|j| j.key.clone()).collect::<Vec<_>>(),
        [JobKey::MineSet { pos: shaft.at(top) }]
    );
}

#[test]
fn a_tunnel_stops_at_water_and_says_where_once_while_the_others_go_on() {
    let (mut camp, mut m, shaft) = setup(1, 1);
    sunk(&mut m, &shaft, 1);
    let y = shaft.level_y(1);
    let east = [1, 0];
    let water = shaft.cell(east, 1, 2, y + 1);
    m.blocks.insert(water, solid("minecraft:water"));
    let dug = digs(&board(&mut camp, &m));
    assert!(dug.contains(&shaft.cell(shaft.facing, 1, 0, y)), "{dug:?}");
    assert!(dug.contains(&shaft.cell([-1, 0], 1, 0, y)), "{dug:?}");
    assert!(
        !dug.contains(&shaft.cell(east, 1, 0, y)),
        "the wet tunnel is left: {dug:?}"
    );
    board(&mut camp, &m);
    assert_eq!(camp.rt.notices.len(), 1, "{:?}", camp.rt.notices);
    assert!(
        camp.mine_sites[0]
            .stops
            .contains(&(1, water, Stop::Hazard(Hazard::Water)))
    );
}

#[test]
fn lava_beside_the_shaft_stops_it_over_the_ladders_and_a_cave_stops_a_tunnel() {
    let (mut camp, mut m, shaft) = setup(1, 1);
    for y in shaft.head - 2..shaft.head {
        m.blocks.insert(shaft.at(y), solid("minecraft:ladder"));
    }
    let lava = [1, shaft.head - 3, shaft.col[1]];
    m.blocks.insert(lava, solid("minecraft:lava"));
    assert!(board(&mut camp, &m).is_empty());
    assert!(
        camp.mine_sites[0]
            .stops
            .contains(&(1, lava, Stop::Hazard(Hazard::Lava)))
    );
    way_out(&m, &shaft);

    let (mut camp, mut m, shaft) = setup(1, 1);
    sunk(&mut m, &shaft, 1);
    let y = shaft.level_y(1);
    let hollow = shaft.cell(shaft.facing, 2, 0, y);
    m.blocks.insert(hollow, air());
    m.roofed.insert(hollow);
    let dug = digs(&board(&mut camp, &m));
    assert!(!dug.contains(&shaft.cell(shaft.facing, 1, 0, y)), "{dug:?}");
    assert!(
        camp.mine_sites[0]
            .stops
            .contains(&(1, hollow, Stop::Hazard(Hazard::Cave)))
    );
}

#[test]
fn nothing_is_dug_under_a_building_in_a_claim_or_through_a_players_block() {
    let barred: [fn(&mut Camp, &mut Mock, Pos); 3] = [
        |camp, _, at| {
            camp.place_order(
                blueprint::hut(Work::Haul, 1),
                [at[0] + 2, 64, at[2] - 2],
                0,
                None,
                &[],
                None,
            )
            .unwrap();
        },
        |_, m, at| m.foreign_storage.push(at),
        |_, m, at| {
            m.blocks.insert(at, solid("minecraft:cobblestone"));
        },
    ];
    for (k, bar) in barred.into_iter().enumerate() {
        let (mut camp, mut m, shaft) = setup(1, 1);
        sunk(&mut m, &shaft, 1);
        let at = shaft.cell([1, 0], 1, 0, shaft.level_y(1));
        bar(&mut camp, &mut m, at);
        let dug = digs(&board(&mut camp, &m));
        assert!(!dug.contains(&at), "case {k}: {dug:?}");
        assert!(
            dug.contains(&shaft.cell([-1, 0], 1, 0, shaft.level_y(1))),
            "case {k}: the other tunnel goes on"
        );
        assert!(built_stops(&camp) > 0, "case {k}");
    }
}

#[test]
fn an_unloaded_mine_waits() {
    let (mut camp, mut m, shaft) = setup(1, 1);
    m.blocks
        .insert(shaft.at(shaft.head - 1), BlockView::Unloaded);
    assert!(board(&mut camp, &m).is_empty());
    sunk(&mut m, &shaft, 1);
    m.blocks.insert(
        shaft.cell(shaft.facing, 1, 0, shaft.level_y(1)),
        BlockView::Unloaded,
    );
    assert!(board(&mut camp, &m).is_empty());
    assert!(camp.mine_sites[0].stops.is_empty() && camp.rt.notices.is_empty());
}

#[test]
fn a_pass_over_a_full_depth_mine_reads_a_bounded_number_of_blocks() {
    let (mut camp, mut m, shaft) = setup(1, 5);
    sunk(&mut m, &shaft, 5);
    let wp = camp.workplaces[0].id;
    mine_shaft::choose_level(&mut camp, wp, 5);
    let before = m.block_reads.get();
    assert!(!board(&mut camp, &m).is_empty());
    let reads = m.block_reads.get() - before;
    assert!(reads < 2_000, "{reads}");
}

#[test]
fn ore_in_a_tunnel_wall_is_followed_only_with_a_pickaxe_that_takes_it() {
    let (mut camp, mut m, shaft) = setup(1, 1);
    sunk(&mut m, &shaft, 1);
    let y = shaft.level_y(1);
    let dug_cell = shaft.cell([1, 0], 2, 1, y);
    let ore = shaft.cell([1, 0], 2, 2, y);
    m.blocks.insert(ore, solid("minecraft:diamond_ore"));
    m.blocks.insert(dug_cell, air());
    m.blocks.insert([dug_cell[0], y + 1, dug_cell[2]], air());
    mine_shaft::dug(&mut camp, &m, dug_cell, "minecraft:dirt");
    assert_eq!(camp.mine_sites[0].veins, [ore]);
    stock(&mut m, "minecraft:stone_pickaxe", 1);
    assert!(
        !digs(&board(&mut camp, &m)).contains(&ore),
        "stone does not take diamond ore"
    );
    stock(&mut m, "minecraft:iron_pickaxe", 1);
    assert!(digs(&board(&mut camp, &m)).contains(&ore));
    m.blocks.insert(ore, air());
    mine_shaft::dug(&mut camp, &m, ore, "minecraft:diamond_ore");
    assert_eq!(
        camp.mine_sites[0].finds.get("minecraft:diamond_ore"),
        Some(&1)
    );
    assert!(camp.mine_sites[0].veins.is_empty());
}

#[test]
fn the_hut_window_chooses_the_level_the_miners_work() {
    let (mut camp, mut m, shaft) = setup(1, 2);
    sunk(&mut m, &shaft, 1);
    let wp = camp.workplaces[0].id;
    let first = digs(&board(&mut camp, &m));
    assert!(first.iter().all(|p| p[1] >= shaft.level_y(1)), "{first:?}");
    let live = screens::Live::default();
    let (_, targets) =
        crate::core::ui::build::view(&camp, screens::Screen::Hut(wp), camp.owner, &live, 0)
            .unwrap();
    let choose = targets
        .clicks()
        .find(|c| matches!(c, screens::Click::Custom { arg: 2, .. }))
        .cloned()
        .expect("a button for level 2");
    // The server refuses the click before core sees it: it asks `click_needs`.
    let need = screens::click_needs(&choose).expect("choosing is a change");
    assert!(!camp.can(0x5712A, need) && camp.can(camp.owner, need));
    screens::apply(&mut camp, screens::Screen::Hut(wp), &choose, false);
    assert_eq!(camp.mine_sites[0].chosen, 2);
    assert_eq!(
        digs(&board(&mut camp, &m)),
        [shaft.at(shaft.level_y(1) - 1)].into()
    );
}

#[test]
fn the_miner_unloads_into_the_hut_chest_and_a_hauler_empties_it() {
    let (mut camp, mut m, _) = setup(1, 1);
    let wp = camp.workplaces[0].id;
    let miner = camp.colonists[0].id;
    let chest = *mine_site::chests(&camp, &m, &camp.workplaces[0])
        .first()
        .expect("the hut has a chest");
    camp.colonists[0].workplace = Some(wp);
    assert_eq!(
        mine_site::unload_into(&camp, &m, miner, "minecraft:dirt"),
        Some(chest)
    );
    assert_eq!(
        mine_site::unload_into(&camp, &m, miner, "minecraft:ladder"),
        None,
        "supplies go back to stock"
    );
    camp.colonists[0].workplace = None;
    camp.colonists[0].hired = None;
    assert_eq!(
        mine_site::unload_into(&camp, &m, miner, "minecraft:dirt"),
        None
    );
    add(m.containers.get_mut(&chest).unwrap(), "minecraft:dirt", 32);
    assert!(run(&mut camp, &mut m, 4_000, |_, m| m.containers[&STOCK]
        .get("minecraft:dirt")
        == Some(&32)));
    assert_eq!(total(&m, "minecraft:dirt"), 32);
}

#[test]
fn a_miner_with_a_full_pack_unloads_into_the_hut_chest_before_digging_on() {
    let (mut camp, mut m, _) = setup(1, 1);
    supplies(&mut m);
    let wp = camp.workplaces[0].id;
    let miner = camp.colonists[0].id;
    camp.hire_at(miner, wp).unwrap();
    let chest = mine_site::chests(&camp, &m, &camp.workplaces[0])[0];
    add(m.cargo.entry(miner).or_default(), "minecraft:dirt", 32);
    m.free_slots.insert(miner, 0);
    assert!(run(&mut camp, &mut m, 4_000, |_, m| m.containers[&chest]
        .get("minecraft:dirt")
        == Some(&32)));
    assert_eq!(total(&m, "minecraft:dirt"), 32);
}

/// The blocks of order `id` stand in the world, its chest a barrel as `mine` makes it.
fn stand(m: &mut Mock, camp: &Camp, id: u32) {
    let o = camp.orders.iter().find(|o| o.id == id).unwrap();
    for (k, part) in o.blueprint.parts.iter().enumerate() {
        let p = o.part_pos(k);
        if part.block == "minecraft:chest" {
            m.containers.entry(p).or_default();
            m.blocks.insert(p, solid("minecraft:barrel"));
        } else {
            m.blocks.insert(p, solid(&part.block));
        }
    }
}

#[test]
fn the_built_in_mine_keeps_one_shaft_and_its_tunnels_through_an_upgrade_in_every_turn() {
    for rot in 0..4 {
        let mut m = Mock::default();
        let mut camp = camp_with(2, &mut m);
        camp.rt.stockpiles = vec![STOCK];
        camp.research.grant("Masonry");
        let wp = mine_turned(&mut m, &mut camp, blueprint::hut(Work::Mine, 1), rot);
        let shaft = mine_shaft::geometry(&camp, &camp.workplaces[0]).unwrap();
        supplies(&mut m);
        assert!(dig_level(&mut camp, &mut m, &shaft, 1, |_, _| false), "rot {rot}: {:?}", camp.mine_sites);
        let first: Vec<(Pos, BlockView)> = shaft
            .tunnels()
            .into_iter()
            .flat_map(|dir| (1..=TUNNEL).flat_map(move |s| shaft.slice(1, dir, s)))
            .map(|(p, _)| (p, m.block(p)))
            .collect();

        let up = camp.upgrade(wp, None, |_, _, _| None).unwrap();
        assert_eq!(mine_shaft::geometry(&camp, &camp.workplaces[0]).unwrap().col, shaft.col, "rot {rot}: ordered");
        stand(&mut m, &camp, up);
        camp.finish_order(up, 2);
        let grown = mine_shaft::geometry(&camp, &camp.workplaces[0]).unwrap();
        assert_eq!(
            (grown.col, grown.head, grown.facing, grown.levels),
            (shaft.col, shaft.head, shaft.facing, 2),
            "rot {rot}"
        );
        for tier in 1..=blueprint::MAX_TIER {
            let built = preview_cells(&blueprint::hut(Work::Mine, tier), rot);
            assert!(!built.contains(&grown.col), "rot {rot}: tier {tier} covers the shaft");
        }

        supplies(&mut m);
        let kept = ["minecraft:ladder", "minecraft:torch", "minecraft:oak_planks"];
        let before = kept.map(|i| total(&m, i));
        mine_shaft::choose_level(&mut camp, wp, 2);
        assert!(dig_level(&mut camp, &mut m, &grown, 2, |_, _| false), "rot {rot}: {:?}", camp.mine_sites);
        assert_eq!(kept.map(|i| total(&m, i)), before, "rot {rot}: nothing is lost");
        for y in grown.level_y(2)..grown.head - 1 {
            assert_eq!(m.block(grown.at(y)).id(), Some("minecraft:ladder"), "rot {rot} y {y}");
        }
        for (p, was) in first {
            assert!(m.block(p) == was || m.filth_at(p).is_some(), "rot {rot}: level 1 at {p:?}, but for dirt trodden in");
        }
    }
}

/// The x and z a blueprint at `HUT` turned `rot` stands on.
fn preview_cells(bp: &Blueprint, rot: u8) -> BTreeSet<[i32; 2]> {
    bp.parts
        .iter()
        .map(|q| {
            let r = blueprint::rotate(q.at, rot);
            [HUT[0] + r[0], HUT[2] + r[2]]
        })
        .collect()
}

#[test]
fn a_mine_dug_behind_its_own_tier_stays_there_until_the_upgrade_covers_it() {
    let (mut camp, mut m, lasting) = setup(1, 1);
    let old = [HUT[0], HUT[2] - 3];
    for y in HUT[1] - 4..HUT[1] {
        m.blocks.insert([old[0], y, old[1]], solid("minecraft:ladder"));
    }
    board(&mut camp, &m);
    assert_eq!(camp.mine_sites[0].column, Some(old));
    assert_eq!(mine_shaft::geometry(&camp, &camp.workplaces[0]).unwrap().col, old);
    let wp = camp.workplaces[0].id;
    let up = camp.upgrade(wp, None, |_, _, _| None).unwrap();
    assert_eq!(mine_shaft::geometry(&camp, &camp.workplaces[0]).unwrap().col, lasting.col);
    stand(&mut m, &camp, up);
    camp.finish_order(up, 2);
    assert_eq!(mine_shaft::geometry(&camp, &camp.workplaces[0]).unwrap().col, lasting.col);
}

#[test]
fn a_mine_site_saved_without_a_shaft_column_loads() {
    let site: mine_site::SiteState = serde_json::from_str(r#"{"workplace":3,"chosen":2}"#).unwrap();
    assert_eq!((site.workplace, site.chosen, site.column), (3, 2, None));
}

#[test]
fn stone_in_the_miners_packs_counts_toward_the_target() {
    let (mut camp, mut m, _) = setup(1, 1);
    supplies(&mut m);
    camp.mining.keep_cobblestone = 16;
    camp.mining.skip_ores = true;
    assert!(!digs(&board(&mut camp, &m)).is_empty());
    let id = camp.colonists[0].id;
    add(m.cargo.entry(id).or_default(), "minecraft:cobblestone", 16);
    assert!(digs(&board(&mut camp, &m)).is_empty());
}

#[test]
fn an_order_does_not_wait_for_a_shaft_whose_levels_all_rest() {
    let (mut camp, m, _) = setup(1, 1);
    camp.colonists[0].priorities.set(Work::Mine, 1);
    camp.colonists[0].workplace = Some(camp.workplaces[0].id);
    let stone = |camp: &Camp| camp.can_gather(&m).get("minecraft:cobblestone").copied().unwrap_or(0);
    assert!(stone(&camp) > 1_000);
    let workplace = camp.workplaces[0].id;
    mine_site::store(&mut camp, mine_site::SiteState { workplace, resting: u8::MAX, ..Default::default() });
    assert_eq!(stone(&camp), 0);
}
