//! NET6: the infrastructure cable's graph; its blocks are tracked, cut and repaired by the power grid.

use super::Pos;
use std::collections::{BTreeSet, VecDeque};

pub const CABLE_BLOCK: &str = "foundry_settlements:infrastructure_cable";

/// Neighbour steps in AE2's side order: down, up, north, south, west, east (side `i ^ 1` faces back).
pub const SIDES: [Pos; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

/// Ticks between two reports of one cable; AE2 drops a node not reported for 40.
pub const REPORT_PERIOD: u64 = 20;

fn step(pos: Pos, d: Pos) -> Pos {
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

/// Bit `i` set where side `i` meets another cable, or a block that takes a cable on its side facing back.
pub fn sides_mask(
    pos: Pos,
    is_cable: impl Fn(Pos) -> bool,
    takes: impl Fn(Pos, usize) -> bool,
) -> u8 {
    SIDES.iter().enumerate().fold(0, |mask, (i, &d)| {
        let next = step(pos, d);
        if is_cable(next) || takes(next, i ^ 1) {
            mask | 1 << i
        } else {
            mask
        }
    })
}

/// The separate runs of touching cables; a cut splits one into several.
pub fn components(cables: &BTreeSet<Pos>) -> Vec<BTreeSet<Pos>> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for &start in cables {
        if !seen.insert(start) {
            continue;
        }
        let mut run = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            for next in SIDES.map(|d| step(at, d)) {
                if cables.contains(&next) && seen.insert(next) {
                    run.insert(next);
                    queue.push_back(next);
                }
            }
        }
        out.push(run);
    }
    out
}

/// Whether the cable at `pos` is reported in the tick `time`: each tick takes its own share of them.
pub fn report_due(pos: Pos, time: u64) -> bool {
    let h = (pos[0] as u64)
        .wrapping_mul(31)
        .wrapping_add(pos[1] as u64)
        .wrapping_mul(31)
        .wrapping_add(pos[2] as u64);
    h % REPORT_PERIOD == time % REPORT_PERIOD
}
