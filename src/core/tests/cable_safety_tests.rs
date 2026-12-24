//! #148: live bare wires shock, go cold when power or wire is gone, and colonists walk around them.

use std::collections::HashMap;

use super::live_wires::{HOLD_TICKS, LiveWires, is_bare_wire};
use super::pathing::{Cell, Kind, find};
use super::power::{
    CableMaterial, CableSpec, CableThickness, Face, MachineNode, Packet, PowerGrid, PowerNode,
    VoltageTier,
};
use super::rules::Rules;
use super::{Pos, Vec3};

fn bare() -> CableSpec {
    CableSpec::new(CableMaterial::Tin, CableThickness::X1, false)
}

/// Source at x 0, a bare wire at x 1, an insulated one at x 2 and a machine at x 3, all at y 64.
fn line() -> PowerGrid {
    let mut grid = PowerGrid::default();
    grid.on_chunk_load([0, 0]);
    grid.set_node([1, 64, 0], PowerNode::cable(bare()));
    grid.set_node(
        [2, 64, 0],
        PowerNode::cable(CableSpec::new(CableMaterial::Tin, CableThickness::X1, true)),
    );
    grid.set_node(
        [3, 64, 0],
        PowerNode::Machine(MachineNode::new(VoltageTier::Lv, 1, 100_000)),
    );
    grid
}

fn power(grid: &mut PowerGrid, rules: &Rules) {
    grid.begin_tick();
    assert_eq!(
        grid.inject_packet(
            [0, 64, 0],
            Face::East,
            Packet::new(32, 1),
            rules,
            &mut Vec::new()
        ),
        1
    );
}

#[test]
fn a_bare_wire_stays_live_between_bursts_and_goes_cold_with_power_cut_or_rule() {
    let mut rules = Rules::default();
    let mut grid = line();
    let mut live = LiveWires::new();

    power(&mut grid, &rules);
    assert!(
        live.update(&grid, &rules, 100),
        "a wire going live is a change"
    );
    assert!(live.contains([1, 64, 0]));
    assert!(
        !live.contains([2, 64, 0]),
        "insulated cable never goes live"
    );

    grid.begin_tick();
    assert!(
        !live.update(&grid, &rules, 101),
        "a quiet tick changes nothing"
    );
    assert!(live.contains([1, 64, 0]));
    assert!(live.update(&grid, &rules, 100 + HOLD_TICKS));
    assert!(
        live.is_empty(),
        "it goes cold when no packet came for the whole hold"
    );

    power(&mut grid, &rules);
    live.update(&grid, &rules, 500);
    grid.on_chunk_unload([0, 0]);
    assert!(live.update(&grid, &rules, 501), "an unloaded wire is cold");
    assert!(live.is_empty());
    grid.on_chunk_load([0, 0]);

    power(&mut grid, &rules);
    live.update(&grid, &rules, 600);
    assert!(grid.cut_cable([1, 64, 0]));
    assert!(
        live.update(&grid, &rules, 601),
        "a cut wire is cold at once"
    );
    assert!(live.is_empty());

    let mut grid = line();
    power(&mut grid, &rules);
    live.update(&grid, &rules, 700);
    rules.power_shock_damage = false;
    assert!(live.update(&grid, &rules, 701));
    assert!(
        live.is_empty(),
        "no shocks and no detour with shock damage off"
    );
}

#[test]
fn shocks_reach_bodies_in_or_over_the_wire_only() {
    let rules = Rules::default();
    let mut grid = line();
    power(&mut grid, &rules);
    let mut live = LiveWires::new();
    live.update(&grid, &rules, 100);

    // Standing on the small wire box puts the feet in its cell; a full block over it is the cell above.
    assert_eq!(live.shock_for([1.5, 64.625, 0.5]), Some(2.0));
    assert_eq!(live.shock_for([1.5, 65.0, 0.5]), Some(2.0));
    assert_eq!(live.shock_for([1.5, 66.0, 0.5]), None);
    assert_eq!(live.shock_for([2.5, 64.625, 0.5]), None);
    assert_eq!(live.shock_for([1.5, 64.625, 1.5]), None);
    assert_eq!(live.areas(), vec![([1.0, 64.0, 0.0], [2.0, 66.0, 1.0])]);

    assert!(is_bare_wire(bare().block_id()));
    assert!(!is_bare_wire(
        CableSpec::new(CableMaterial::Tin, CableThickness::X1, true).block_id()
    ));
    assert!(!is_bare_wire("minecraft:stone"));
}

/// A stone floor at y 0 from -12 to 12 with a live wire along x 3 for `z` in `reach`.
fn wired_floor(reach: std::ops::RangeInclusive<i32>) -> HashMap<Pos, Cell> {
    let stone = Cell::of("minecraft:stone", false, &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]);
    let mut cells = HashMap::new();
    for x in -12..=12 {
        for z in -12..=12 {
            cells.insert([x, 0, z], stone);
        }
    }
    for z in reach {
        cells.insert(
            [3, 1, z],
            Cell {
                kind: Kind::Live,
                solid: Some((0.375, 0.625)),
                shut: false,
            },
        );
    }
    cells
}

fn walk(cells: &HashMap<Pos, Cell>, from: Vec3) -> Vec<Pos> {
    let read = |p: Pos| cells.get(&p).copied().unwrap_or(Cell::AIR);
    let path = find(&read, from, [6, 1, 0]).expect("a way");
    assert!(path.complete);
    path.nodes
}

fn crosses(nodes: &[Pos], reach: std::ops::RangeInclusive<i32>) -> bool {
    nodes.iter().any(|p| p[0] == 3 && reach.contains(&p[2]))
}

#[test]
fn colonists_walk_around_a_live_wire_and_still_cross_one_with_no_way_round() {
    let around = walk(&wired_floor(-4..=4), [0.5, 1.0, 0.5]);
    assert!(!crosses(&around, -4..=4), "{around:?}");

    let wall = walk(&wired_floor(-12..=12), [0.5, 1.0, 0.5]);
    assert!(
        crosses(&wall, -12..=12),
        "a danger cost, not a wall: {wall:?}"
    );

    // Already standing on the wire: it still finds a way off.
    walk(&wired_floor(-12..=12), [3.5, 1.625, 0.5]);
}
