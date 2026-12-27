use super::*;
use crate::core::mine_hazard::Hazard;
use crate::core::mine_site::{self, SiteState, Stop};
use crate::core::pathing;
use crate::core::quarry::{self, Pit};
use std::collections::BTreeSet;

const HUT: Pos = [0, 64, 20];
const DONE: &str = "message.foundry_settlements.quarry_done";

fn air() -> BlockView {
    BlockView::Air
}

fn solid(id: &str) -> BlockView {
    BlockView::Block {
        id: id.into(),
        mature: false,
    }
}

fn part(at: Pos, block: &str) -> blueprint::Part {
    blueprint::Part {
        at,
        block: block.into(),
        item: block.into(),
        facing: None,
        props: Vec::new(),
    }
}

/// A 5 by 4 pit in front of the hut inside a fence with one gap in the middle of its front.
fn tiny() -> Blueprint {
    let mut parts = vec![
        part([0, 0, 0], "foundry_settlements:hut_quarry"),
        part([2, 0, 1], "minecraft:barrel"),
    ];
    for x in -3..=3 {
        parts.push(part([x, 0, -7], "minecraft:oak_fence"));
        if x != 0 {
            parts.push(part([x, 0, -2], "minecraft:oak_fence"));
        }
    }
    for z in -6..=-3 {
        parts.push(part([-3, 0, z], "minecraft:oak_fence"));
        parts.push(part([3, 0, z], "minecraft:oak_fence"));
    }
    let mut bp = blueprint::hut(Work::Mine, 1);
    bp.name = "quarry_hut_1".into();
    bp.parts = parts;
    bp
}

fn shipped(kind: &str) -> Blueprint {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "data/foundry_settlements/foundry_blueprints/medievaloak/{kind}1.json"
    ));
    let text = std::fs::read_to_string(path).unwrap();
    Blueprint::from_import(&format!("{kind}_hut_1"), "medievaloak", &text).unwrap()
}

/// A finished quarry hut at `HUT`, its blocks in the world.
fn build(m: &mut Mock, camp: &mut Camp, bp: Blueprint, rot: u8) -> u32 {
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

fn setup_with(colonists: usize, bp: Blueprint, rot: u8) -> (Camp, Mock, Pit) {
    let mut m = Mock::default();
    let mut camp = camp_with(colonists, &mut m);
    camp.rt.stockpiles = vec![STOCK];
    build(&mut m, &mut camp, bp, rot);
    let pit = quarry::geometry(&camp, &camp.workplaces[0]).unwrap();
    (camp, m, pit)
}

fn setup(colonists: usize) -> (Camp, Mock, Pit) {
    setup_with(colonists, tiny(), 0)
}

fn supplies(m: &mut Mock) {
    for (item, n) in [
        ("minecraft:ladder", 64),
        ("minecraft:oak_fence_gate", 4),
        ("minecraft:oak_fence", 4),
        ("minecraft:iron_pickaxe", 2),
        ("minecraft:iron_shovel", 2),
        ("minecraft:bread", 64),
    ] {
        stock(m, item, n);
    }
}

fn set_lowest(camp: &mut Camp, lowest: u8) {
    let workplace = camp.workplaces[0].id;
    mine_site::store(
        camp,
        SiteState {
            workplace,
            lowest,
            ..Default::default()
        },
    );
}

fn board(camp: &mut Camp, m: &Mock) -> Vec<jobs::Job> {
    let mut board = Vec::new();
    quarry::plan(camp, m, &mut board);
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

fn cells(pit: &Pit, layer: u8) -> impl Iterator<Item = Pos> + '_ {
    let y = pit.top - i32::from(layer);
    pit.dist.keys().map(move |&[x, z]| [x, y, z])
}

/// Every cell of `layer` is open, the ladder column holding its ladder.
fn layer_done(m: &Mock, pit: &Pit, layer: u8) -> bool {
    cells(pit, layer).all(|p| {
        if p == pit.ladder_at(layer) {
            m.block(p).id() == Some("minecraft:ladder")
        } else {
            m.block(p) == air()
        }
    })
}

fn walk_cell(m: &Mock, p: Pos) -> pathing::Cell {
    match m.block(p) {
        BlockView::Unloaded => pathing::Cell::UNKNOWN,
        BlockView::Air => pathing::Cell::AIR,
        BlockView::Block { id, .. } if id == "minecraft:ladder" => {
            pathing::Cell::of(&id, false, &[])
        }
        BlockView::Block { id, .. } if id.ends_with("_fence") => {
            pathing::Cell::of(&id, false, &[[0.0, 0.0, 0.0, 1.0, 1.5, 1.0]])
        }
        BlockView::Block { id, .. } => {
            pathing::Cell::of(&id, false, &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]])
        }
    }
}

/// From every open cell of the pit a colonist can walk back to the ground by the hut.
fn way_out(m: &Mock, pit: &Pit, layers: u8, tick: u64) {
    let goal = [1, HUT[1], HUT[2] - 1];
    for p in (0..layers).flat_map(|layer| cells(pit, layer)) {
        let below = [p[0], p[1] - 1, p[2]];
        if m.block(p) != air() || m.block(below) == air() {
            continue;
        }
        let at = [
            f64::from(p[0]) + 0.5,
            f64::from(p[1]),
            f64::from(p[2]) + 0.5,
        ];
        assert!(
            pathing::find(&|q| walk_cell(m, q), at, goal).is_some_and(|path| path.complete),
            "no way out from {p:?} at tick {tick}"
        );
    }
}

/// Ticks until `layers` layers are open, checking the layer order and the way out on the way.
/// Returns whether two miners ever held dig jobs on different cells of the pit.
fn dig(camp: &mut Camp, m: &mut Mock, pit: &Pit, layers: u8) -> bool {
    let mut shared = false;
    for t in 0..120_000u64 {
        camp.tick(m);
        let held: Vec<Pos> = camp
            .colonists
            .iter()
            .filter_map(|c| match c.task.as_ref().map(|t| &t.kind) {
                Some(TaskKind::Job(JobKey::Dig { pos })) if pit.contains(*pos) => Some(*pos),
                _ => None,
            })
            .collect();
        if held.len() > 1 {
            assert_ne!(held[0], held[1], "two miners on one cell at tick {t}");
            shared |= held[0][1] == held[1][1];
        }
        for layer in 1..layers {
            if cells(pit, layer).any(|p| m.block(p) == air()) {
                assert!(
                    layer_done(m, pit, layer - 1),
                    "layer {layer} opened before the one over it at tick {t}"
                );
            }
        }
        if t % 50 == 0 {
            way_out(m, pit, layers, t);
        }
        if (0..layers).all(|layer| layer_done(m, pit, layer)) {
            way_out(m, pit, layers, t);
            return shared;
        }
        m.advance();
    }
    panic!("{layers} layers unfinished: {:?}", camp.mine_sites);
}

fn held(m: &Mock, item: &str) -> u32 {
    m.containers
        .values()
        .chain(m.cargo.values())
        .map(|c| c.get(item).copied().unwrap_or(0))
        .sum()
}

fn done_notices(camp: &Camp) -> usize {
    camp.rt.notices.iter().filter(|l| l.key == DONE).count()
}

fn button(camp: &Camp, code: u16) -> Option<screens::Click> {
    let live = screens::Live::default();
    let hut = screens::Screen::Hut(camp.workplaces[0].id);
    let (_, targets) = crate::core::ui::build::view(camp, hut, camp.owner, &live, 0).unwrap();
    targets
        .clicks()
        .find(|c| matches!(c, screens::Click::Custom { code: found, .. } if *found == code))
        .cloned()
}

fn press(camp: &mut Camp, code: u16) {
    let click = button(camp, code).unwrap_or_else(|| panic!("no button {code}"));
    let hut = screens::Screen::Hut(camp.workplaces[0].id);
    screens::apply(camp, hut, &click, false);
}

#[test]
fn the_pit_is_the_free_ground_inside_the_fence_with_the_ladder_on_the_hut_side() {
    let (_, _, pit) = setup(0);
    assert_eq!(pit.dist.len(), 20);
    assert_eq!(
        (pit.top, pit.depth, pit.ladder, pit.out),
        (63, 24, [0, 17], [0, 1])
    );
    assert_eq!(pit.rim, [([0, 18], [0, -1])]);
    assert_eq!((pit.dist[&[0, 17]], pit.dist[&[-2, 14]]), (0, 5));
}

#[test]
fn a_quarry_is_not_upgraded_into_another_building() {
    let (mut camp, _, _) = setup(0);
    let wp = camp.workplaces[0].id;
    assert!(screens::hut_upgrade_gate(&camp, wp).is_err());
    assert!(camp.upgrade(wp, None, |_, _, _| None).is_err());
    assert_eq!(camp.orders.iter().filter(|o| !o.done).count(), 0);
}

#[test]
fn a_turned_quarry_turns_its_pit_ladder_and_gates_with_it() {
    for rot in 0..4 {
        let (_, _, pit) = setup_with(0, tiny(), rot);
        assert_eq!(pit.dist.len(), 20, "rot {rot}");
        let wall = [pit.ladder[0] + pit.out[0], pit.ladder[1] + pit.out[1]];
        assert!(!pit.dist.contains_key(&wall), "rot {rot}");
        for &(gap, into) in &pit.rim {
            assert!(
                pit.dist.contains_key(&[gap[0] + into[0], gap[1] + into[1]]),
                "rot {rot}: {gap:?}"
            );
        }
    }
}

#[test]
fn every_shipped_medieval_oak_quarry_has_a_pit_a_ladder_wall_and_gates() {
    for ((kind, depth), least) in quarry::KINDS.into_iter().zip([200, 900, 1500]) {
        let blueprint = shipped(kind);
        for edge in [["_fence", "_wall"], ["torch", "lantern"]] {
            assert!(
                blueprint
                    .parts
                    .iter()
                    .any(|q| edge.iter().any(|end| q.block.ends_with(end))),
                "{kind}: no {edge:?}"
            );
        }
        let (camp, _, pit) = setup_with(0, blueprint, 0);
        assert_eq!(camp.workplaces[0].building_id(), kind);
        assert_eq!(pit.depth, depth, "{kind}");
        assert!(pit.dist.len() >= least, "{kind}: {}", pit.dist.len());
        assert!(!pit.rim.is_empty(), "{kind}");
        let wall = [pit.ladder[0] + pit.out[0], pit.ladder[1] + pit.out[1]];
        assert!(!pit.dist.contains_key(&wall), "{kind}");
        assert!(!pit.dist.contains_key(&[HUT[0], HUT[2]]), "{kind}");
    }
}

#[test]
fn two_miners_take_the_pit_down_layer_by_layer_and_nothing_is_lost_or_doubled() {
    let (mut camp, mut m, pit) = setup(2);
    supplies(&mut m);
    set_lowest(&mut camp, 4);
    let wp = camp.workplaces[0].id;
    for k in 0..2 {
        let id = camp.colonists[k].id;
        camp.hire_at(id, wp).unwrap();
    }
    let ore = [1, 62, 15];
    m.blocks.insert(ore, solid("minecraft:iron_ore"));
    let kept = [
        "minecraft:ladder",
        "minecraft:oak_fence_gate",
        "minecraft:oak_fence",
    ];
    let before = kept.map(|i| total(&m, i));
    assert!(
        dig(&mut camp, &mut m, &pit, 4),
        "the two miners never worked the same layer at once"
    );
    for layer in 0..4 {
        let rung = pit.ladder_at(layer);
        assert_eq!(
            m.props.get(&(rung, "facing".into())).map(String::as_str),
            Some("north")
        );
    }
    assert_eq!(m.block([0, 64, 18]).id(), Some("minecraft:oak_fence_gate"));
    assert!(m.broken.iter().all(|p| pit.contains(*p)), "{:?}", m.broken);
    assert_eq!(kept.map(|i| total(&m, i)), before);
    assert_eq!(
        (held(&m, "minecraft:dirt") + held(&m, "minecraft:iron_ore")) as usize,
        m.broken.len()
    );
    assert_eq!(m.broken.len(), 80);
    assert_eq!(camp.mine_sites[0].finds.get("minecraft:iron_ore"), Some(&1));
    board(&mut camp, &m);
    assert!(digs(&board(&mut camp, &m)).is_empty());
    assert_eq!(done_notices(&camp), 1);
}

#[test]
fn filth_tracked_into_the_pit_does_not_keep_its_layer_open() {
    let (mut camp, mut m, pit) = setup(0);
    set_lowest(&mut camp, 1);
    for p in cells(&pit, 0) {
        m.blocks.insert(p, air());
    }
    m.blocks.insert(pit.ladder_at(0), solid("minecraft:ladder"));
    let floor = cells(&pit, 0).find(|p| *p != pit.ladder_at(0)).unwrap();
    m.blocks.insert(floor, solid("foundry_settlements:filth_blood"));
    assert!(digs(&board(&mut camp, &m)).is_empty());
    assert!(camp.mine_sites[0].stops.is_empty(), "{:?}", camp.mine_sites[0].stops);
    assert_eq!(done_notices(&camp), 1);
}

#[test]
fn rubble_in_the_ladder_cell_is_built_over() {
    let (mut camp, mut m, pit) = setup(1);
    for p in cells(&pit, 0) {
        m.blocks.insert(p, air());
    }
    let rung = pit.ladder_at(0);
    m.blocks.insert(rung, solid("foundry_settlements:filth_rock_rubble"));
    assert!(crate::core::beauty::is_filth_block(m.block(rung).id().unwrap()));
    let board = board(&mut camp, &m);
    let job = board
        .iter()
        .find(|j| j.at == rung && matches!(j.detail, jobs::Detail::MineSet { .. }))
        .expect("no ladder job");
    assert!(crate::core::camp::still_open(job, &m), "the ladder job is dropped");
    let miner = camp.colonists[0].id;
    m.cargo.entry(miner).or_default().insert("minecraft:ladder".into(), 1);
    let props = [("facing".to_owned(), "north".to_owned())];
    let ladder = crate::core::construction::Placing {
        pos: rung,
        item: "minecraft:ladder",
        block: "minecraft:ladder",
        yaw: None,
        props: &props,
    };
    crate::core::construction::put_block(&mut m, miner, false, &ladder).unwrap();
    assert_eq!(m.block(rung).id(), Some("minecraft:ladder"));
    assert!(!crate::core::camp::still_open(job, &m));
}

#[test]
fn a_save_in_the_middle_of_a_layer_goes_on_where_the_blocks_stand() {
    let (mut camp, mut m, pit) = setup(2);
    supplies(&mut m);
    set_lowest(&mut camp, 3);
    assert!(run(&mut camp, &mut m, 60_000, |_, m| {
        cells(&pit, 1).filter(|p| m.block(*p) == air()).count() >= 2
    }));
    assert!(!layer_done(&m, &pit, 1), "saved too late to show anything");
    let mut loaded = camp::decode(&camp::encode(&camp)).unwrap();
    assert_eq!(loaded.mine_sites, camp.mine_sites);
    dig(&mut loaded, &mut m, &pit, 3);
}

#[test]
fn a_site_saved_before_quarries_loads_at_the_top_layer_and_open() {
    let old = r#"{"workplace":3,"chosen":2,"finds":{},"veins":[],"dug":[],"stops":[],"told":[],"reached":[4],"resting":0,"revisit":0}"#;
    let site: SiteState = serde_json::from_str(old).unwrap();
    assert_eq!((site.workplace, site.chosen), (3, 2));
    assert_eq!(
        (site.layer, site.done, site.paused, site.lowest, site.closed),
        (0, 0, false, 0, false)
    );
}

#[test]
fn an_unloaded_quarry_waits() {
    let (mut camp, mut m, pit) = setup(1);
    m.blocks.insert(pit.ladder_at(0), BlockView::Unloaded);
    assert!(digs(&board(&mut camp, &m)).is_empty());
    m.blocks.insert(pit.ladder_at(0), solid("minecraft:ladder"));
    m.blocks.insert([2, 63, 14], BlockView::Unloaded);
    assert!(digs(&board(&mut camp, &m)).is_empty());
    assert!(camp.mine_sites[0].stops.is_empty() && camp.rt.notices.is_empty());
    assert_eq!(camp.mine_sites[0].layer, 0);
}

#[test]
fn the_ladder_cell_is_dug_and_set_before_the_layer_and_the_farthest_cells_come_first() {
    let (mut camp, mut m, pit) = setup(1);
    let rung = pit.ladder_at(0);
    assert_eq!(digs(&board(&mut camp, &m)), [rung].into());
    m.blocks.insert(rung, air());
    let jobs = board(&mut camp, &m);
    assert!(jobs.iter().any(|j| j.key == JobKey::MineSet { pos: rung }));
    assert!(digs(&jobs).is_empty(), "no ladder, no layer");
    m.blocks.insert(rung, solid("minecraft:ladder"));
    assert_eq!(
        digs(&board(&mut camp, &m)),
        [[-2, 63, 14], [2, 63, 14]].into()
    );
}

#[test]
fn water_in_a_layer_or_lava_behind_the_ladder_stops_the_quarry_there_and_says_where_once() {
    let (mut camp, mut m, pit) = setup(1);
    m.blocks.insert(pit.ladder_at(0), solid("minecraft:ladder"));
    let water = [2, 63, 14];
    m.blocks.insert(water, solid("minecraft:water"));
    let dug = digs(&board(&mut camp, &m));
    assert!(!dug.contains(&water), "{dug:?}");
    assert!(dug.contains(&[-2, 63, 14]), "{dug:?}");
    board(&mut camp, &m);
    assert_eq!(camp.rt.notices.len(), 1, "{:?}", camp.rt.notices);
    assert!(
        camp.mine_sites[0]
            .stops
            .contains(&(1, water, Stop::Hazard(Hazard::Water)))
    );

    let (mut camp, mut m, _) = setup(1);
    let lava = [0, 63, 18];
    m.blocks.insert(lava, solid("minecraft:lava"));
    assert!(digs(&board(&mut camp, &m)).is_empty());
    assert!(
        camp.mine_sites[0]
            .stops
            .contains(&(1, lava, Stop::Hazard(Hazard::Lava)))
    );
}

#[test]
fn a_cave_under_the_layer_is_left_closed_and_reported() {
    let (mut camp, mut m, pit) = setup(1);
    m.blocks.insert(pit.ladder_at(0), solid("minecraft:ladder"));
    let hollow = [2, 62, 14];
    m.blocks.insert(hollow, air());
    m.roofed.insert(hollow);
    let dug = digs(&board(&mut camp, &m));
    assert!(!dug.contains(&[2, 63, 14]), "{dug:?}");
    assert!(
        camp.mine_sites[0]
            .stops
            .contains(&(1, hollow, Stop::Hazard(Hazard::Cave)))
    );
}

#[test]
fn nothing_is_dug_in_a_keep_out_zone_a_claim_or_through_a_players_block() {
    let barred: [fn(&mut Camp, &mut Mock, Pos); 3] = [
        |camp, _, at| {
            camp.add_zone(ZoneKind::Restricted, at, at).unwrap();
        },
        |_, m, at| m.foreign_storage.push(at),
        |_, m, at| {
            m.blocks.insert(at, solid("minecraft:cobblestone"));
        },
    ];
    for (k, bar) in barred.into_iter().enumerate() {
        let (mut camp, mut m, pit) = setup(1);
        m.blocks.insert(pit.ladder_at(0), solid("minecraft:ladder"));
        let at = [2, 63, 14];
        bar(&mut camp, &mut m, at);
        let dug = digs(&board(&mut camp, &m));
        assert!(!dug.contains(&at), "case {k}: {dug:?}");
        assert!(dug.contains(&[-2, 63, 14]), "case {k}: the rest goes on");
        assert!(
            camp.mine_sites[0].stops.iter().any(|s| s.2 == Stop::Built),
            "case {k}"
        );
    }
}

#[test]
fn a_pass_over_a_deep_large_quarry_reads_one_layer_and_posts_a_bounded_number_of_digs() {
    let (mut camp, mut m, pit) = setup_with(0, shipped("largequarry"), 0);
    for layer in 0..=40 {
        m.blocks
            .insert(pit.ladder_at(layer), solid("minecraft:ladder"));
    }
    let wp = camp.workplaces[0].id;
    mine_site::store(
        &mut camp,
        SiteState {
            workplace: wp,
            layer: 40,
            ..Default::default()
        },
    );
    let before = m.block_reads.get();
    let dug = digs(&board(&mut camp, &m));
    let reads = m.block_reads.get() - before;
    assert!(!dug.is_empty() && dug.len() <= 16, "{}", dug.len());
    assert!((reads as usize) < 3 * pit.dist.len(), "{reads}");
}

#[test]
fn the_hut_window_pauses_the_quarry_and_sets_its_lowest_layer() {
    let (mut camp, mut m, pit) = setup(1);
    m.blocks.insert(pit.ladder_at(0), solid("minecraft:ladder"));
    assert!(!digs(&board(&mut camp, &m)).is_empty());
    let pause = button(&camp, 10).expect("a pause button");
    // The server refuses the click before core sees it: it asks `click_needs`.
    let need = screens::click_needs(&pause).expect("pausing is a change");
    assert!(!camp.can(0x5712A, need) && camp.can(camp.owner, need));
    press(&mut camp, 10);
    assert!(camp.mine_sites[0].paused);
    assert!(digs(&board(&mut camp, &m)).is_empty());
    press(&mut camp, 10);
    assert!(!digs(&board(&mut camp, &m)).is_empty());
    press(&mut camp, 11);
    assert_eq!(camp.mine_sites[0].lowest, 20);
    press(&mut camp, 11);
    assert_eq!(camp.mine_sites[0].lowest, 16);
    press(&mut camp, 12);
    assert_eq!(camp.mine_sites[0].lowest, 20);
    press(&mut camp, 12);
    assert_eq!(camp.mine_sites[0].lowest, 0, "the full depth again");
    assert!(button(&camp, 13).is_none(), "only a finished quarry closes");
}

#[test]
fn a_finished_quarry_closes_only_with_nobody_inside_and_stays_closed() {
    let (mut camp, mut m, pit) = setup(2);
    supplies(&mut m);
    set_lowest(&mut camp, 1);
    dig(&mut camp, &mut m, &pit, 1);
    assert!(run(&mut camp, &mut m, 2_000, |c, _| done_notices(c) == 1));
    assert!(!crate::core::mine_ask::has_mining_site(&camp));
    press(&mut camp, 13);
    assert!(camp.mine_sites[0].closed);

    let gate = [0, 64, 18];
    let miner = camp.colonists[0].id;
    let other = camp.colonists[1].id;
    for c in [miner, other] {
        m.pos.insert(c, [0.5, 64.0, 0.5]);
    }
    m.pos.insert(miner, [0.5, 63.0, 14.5]);
    let waiting = board(&mut camp, &m);
    assert!(waiting.iter().all(|j| j.at != gate), "someone is inside");
    m.pos.insert(miner, [0.5, 64.0, 0.5]);
    let gates = total(&m, "minecraft:oak_fence_gate");
    let fences = total(&m, "minecraft:oak_fence");
    assert!(run(&mut camp, &mut m, 20_000, |c, m| {
        m.block(gate).id() == Some("minecraft:oak_fence")
            && c.colonists.iter().all(|c| c.workplace.is_none())
    }));
    assert_eq!(total(&m, "minecraft:oak_fence_gate"), gates);
    assert_eq!(total(&m, "minecraft:oak_fence"), fences);
    let wp = camp.workplaces[0].id;
    assert!(camp.hire_at(miner, wp).is_err());
    assert!(camp.hire(miner, Work::Mine).is_err());
    assert!(button(&camp, 10).is_none() && button(&camp, 11).is_none());
}

#[test]
fn the_miner_unloads_into_the_quarry_chest_and_a_hauler_empties_it() {
    let (mut camp, mut m, _) = setup(1);
    let wp = camp.workplaces[0].id;
    let miner = camp.colonists[0].id;
    camp.hire_at(miner, wp).unwrap();
    set_lowest(&mut camp, 1);
    camp.mine_sites[0].paused = true;
    let chest = mine_site::chests(&camp, &m, &camp.workplaces[0])[0];
    assert_eq!(
        mine_site::unload_into(&camp, &m, miner, "minecraft:dirt"),
        Some(chest)
    );
    assert_eq!(
        mine_site::unload_into(&camp, &m, miner, "minecraft:oak_fence_gate"),
        None,
        "supplies go back to stock"
    );
    add(m.containers.get_mut(&chest).unwrap(), "minecraft:dirt", 32);
    assert!(run(&mut camp, &mut m, 4_000, |_, m| m.containers[&STOCK]
        .get("minecraft:dirt")
        == Some(&32)));
    assert_eq!(total(&m, "minecraft:dirt"), 32);
}

#[test]
fn stone_in_the_miners_packs_counts_toward_the_target() {
    let (mut camp, mut m, _) = setup(1);
    supplies(&mut m);
    camp.mining.keep_cobblestone = 16;
    camp.mining.skip_ores = true;
    assert!(!digs(&board(&mut camp, &m)).is_empty());
    let id = camp.colonists[0].id;
    add(m.cargo.entry(id).or_default(), "minecraft:cobblestone", 16);
    assert!(digs(&board(&mut camp, &m)).is_empty());
}

#[test]
fn an_order_does_not_wait_for_cells_nobody_may_dig() {
    let (mut camp, mut m, pit) = setup(1);
    camp.colonists[0].priorities.set(Work::Mine, 1);
    camp.colonists[0].workplace = Some(camp.workplaces[0].id);
    let dirt = |camp: &Camp, m: &Mock| camp.can_gather(m).get("minecraft:dirt").copied().unwrap_or(0);
    let all = dirt(&camp, &m);
    m.foreign_storage.push([2, pit.top, 14]);
    assert_eq!(dirt(&camp, &m), all - 1);
}
