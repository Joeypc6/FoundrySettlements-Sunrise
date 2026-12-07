//! RM1-dining: the dining table, seating stairs and the table score guard, against a mock block grid.

use super::*;
use crate::core::rooms::{Hint, Role, Room, Space, scan};
use crate::core::{BlockView, Pos};
use std::collections::HashMap;

#[derive(Default)]
struct Grid {
    blocks: HashMap<Pos, String>,
    asked: std::cell::Cell<u32>,
}

impl Space for Grid {
    fn block(&self, p: Pos) -> BlockView {
        self.asked.set(self.asked.get() + 1);
        match self.blocks.get(&p) {
            Some(id) => BlockView::Block { id: id.clone(), mature: false },
            None if p[1] < 64 => BlockView::Block { id: "minecraft:stone".into(), mature: false },
            None => BlockView::Air,
        }
    }
}

impl Grid {
    fn set(&mut self, p: Pos, id: &str) {
        self.blocks.insert(p, id.to_owned());
    }
    /// A walled, roofed box: inside x 0..w, z 0..d, y 64..64+h.
    fn hut(&mut self, w: i32, d: i32, h: i32) -> (Pos, Pos) {
        for x in -1..=w {
            for z in -1..=d {
                for y in 64..64 + h {
                    if x == -1 || x == w || z == -1 || z == d {
                        self.set([x, y, z], "minecraft:oak_planks");
                    }
                }
                self.set([x, 64 + h, z], "minecraft:oak_planks");
            }
        }
        ([-1, 64, -1], [w, 64 + h, d])
    }
    fn room(&self, b: (Pos, Pos)) -> Room {
        scan(self, b, Hint::default(), 1).unwrap().rooms.remove(0)
    }
}

const STAIRS: &str = "minecraft:oak_stairs";

#[test]
fn dining_table_is_table() {
    let mut g = Grid::default();
    let b = g.hut(5, 5, 3);
    g.set([1, 64, 1], DINING_TABLE);
    g.set([3, 64, 3], "minecraft:crafting_table");
    g.set([3, 64, 1], "minecraft:smithing_table");
    g.set([1, 64, 3], "minecraft:enchanting_table");
    let r = g.room(b);
    assert_eq!(r.tables, vec![[1, 64, 1]]);
    assert_eq!(r.work.len(), 3);
}

#[test]
fn sculptors_table_is_work_not_table() {
    let mut g = Grid::default();
    let b = g.hut(5, 5, 3);
    g.set([1, 64, 1], "foundry_settlements:sculptors_table");
    let r = g.room(b);
    assert!(r.tables.is_empty());
    assert_eq!(r.work, vec![[1, 64, 1]]);
    assert_eq!(r.role, Role::Workshop);
}

#[test]
fn stairs_beside_table_are_chairs() {
    let mut g = Grid::default();
    let b = g.hut(7, 7, 3);
    g.set([3, 64, 3], DINING_TABLE);
    for p in [[2, 64, 3], [4, 64, 3], [3, 64, 2], [3, 64, 4]] {
        g.set(p, STAIRS);
    }
    g.set([6, 64, 6], STAIRS); // far from the table
    g.set([0, 64, 6], STAIRS); // beside a table, but a solid block above it
    g.set([0, 65, 6], "minecraft:oak_planks");
    g.set([0, 64, 5], DINING_TABLE);
    let r = g.room(b);
    assert_eq!(r.tables.len(), 2);
    let mut c = r.chairs.clone();
    c.sort();
    assert_eq!(c, vec![[2, 64, 3], [3, 64, 2], [3, 64, 4], [4, 64, 3]]);
}

#[test]
fn stairs_not_in_room_ignored() {
    let mut g = Grid::default();
    let b = g.hut(5, 5, 3);
    g.set([2, 64, 2], DINING_TABLE);
    // A stair on the roof edge, above the room's wall, beside a table-like block that is not in the room.
    g.set([2, 68, 2], DINING_TABLE);
    g.set([3, 68, 2], STAIRS);
    // A stair in the wall ring (outside, 2 cells from the room's cells): touches no room cell.
    g.set([-1, 64, 2], STAIRS);
    let r = g.room(b);
    assert!(r.chairs.is_empty());
}

#[test]
fn dining_role_with_table_and_chairs() {
    let mut g = Grid::default();
    let b = g.hut(5, 4, 3);
    g.set([1, 64, 1], DINING_TABLE);
    g.set([3, 64, 1], DINING_TABLE);
    for p in [[0, 64, 1], [2, 64, 1], [4, 64, 1], [1, 64, 2]] {
        g.set(p, "foundry_settlements:chair");
    }
    g.set([0, 64, 3], "foundry_settlements:chess_table");
    let with_chairs = g.room(b);
    assert_eq!(with_chairs.chairs.len(), 4);
    assert_eq!(with_chairs.role, Role::Dining); // 24 > 7
    // Without a chair within 2 cells a table is worth 6: one such table loses to a game (7), a chair makes it 12.
    let mut g = Grid::default();
    let b = g.hut(5, 4, 3);
    g.set([1, 64, 1], DINING_TABLE);
    g.set([0, 64, 3], "foundry_settlements:chess_table");
    assert_eq!(g.room(b).role, Role::Rec);
    g.set([1, 64, 2], "foundry_settlements:chair");
    assert_eq!(g.room(b).role, Role::Dining);
    g.set([3, 64, 1], DINING_TABLE);
    assert_eq!(g.room(b).role, Role::Dining);
}

#[test]
fn scan_cost_unchanged() {
    // Stairs next to the table cost the same queries as plain blocks there: the post-pass asks nothing.
    let queries = |block: &str| {
        let mut g = Grid::default();
        let b = g.hut(10, 10, 3);
        g.set([5, 64, 5], DINING_TABLE);
        for p in [[4, 64, 5], [6, 64, 5], [5, 64, 4], [5, 64, 6]] {
            g.set(p, block);
        }
        scan(&g, b, Hint::default(), 1).unwrap().cost.queries
    };
    assert_eq!(queries(STAIRS), queries("minecraft:oak_planks"));
}

#[test]
fn helpers() {
    assert!(is_stairs("minecraft:oak_stairs"));
    assert!(!is_stairs("minecraft:oak_slab"));
    assert!(is_table_top("minecraft:stone_pressure_plate"));
    assert!(is_table_top("minecraft:red_carpet"));
    assert!(!is_table_top("minecraft:oak_planks"));
    assert_eq!(MAX_TABLES_PER_BLUEPRINT, 12);
}
