//! RM1-dining: the dining table block and which blocks seat a table. Pure helpers, no state: rooms are
//! rescanned, so `Room.tables` / `Room.chairs` are never saved.
//!
//! Vanilla stairs next to a table are chairs, but a block id alone cannot tell a seat from a roof or a
//! step, so `rooms::scan` decides it in a post-pass: the stair touches the room, has air or soft decor
//! above it, and a table beside it (see [`seats_for`]).

use super::Pos;

/// The dining table block.
pub const DINING_TABLE: &str = "foundry_settlements:dining_table";
/// Most tables the blueprint importer makes in one blueprint (mirrored here for the tests).
pub const MAX_TABLES_PER_BLUEPRINT: usize = 12;

fn short(id: &str) -> &str {
    id.rsplit(':').next().unwrap_or(id)
}

/// Whether a block is a (vanilla) stair.
pub fn is_stairs(id: &str) -> bool {
    short(id).ends_with("_stairs")
}

/// What the importer puts on a fence post to make a table top: a plate, a carpet, a slab or a trapdoor.
pub fn is_table_top(id: &str) -> bool {
    let s = short(id);
    s.ends_with("_pressure_plate") || s.ends_with("_carpet") || s.ends_with("_slab") || s.ends_with("_trapdoor")
}

/// Adds to `chairs` every stair of `stairs` (already known to touch the room and to have air or soft
/// decor above) that has a table of `room_tables` on one of its four horizontal sides.
pub fn seats_for(room_tables: &[Pos], stairs: &[Pos], chairs: &mut Vec<Pos>) {
    for &s in stairs {
        if chairs.contains(&s) {
            continue;
        }
        let beside = [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| room_tables.contains(&[s[0] + d[0], s[1], s[2] + d[1]]));
        if beside {
            chairs.push(s);
        }
    }
}

#[cfg(test)]
#[path = "tests/furniture_tests.rs"]
mod furniture_tests;
