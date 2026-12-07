//! RM3-wiring: real beauty, wealth and cleanliness in room stats; filth blocks; cheapest fix.

use super::*;
use crate::core::beauty::{self, Quality};
use crate::core::rooms::{Hint, Room, Space, impressiveness_name, scan};
use crate::core::{BlockView, Counts, Pos};
use std::collections::HashMap;

#[derive(Default)]
struct Grid {
    blocks: HashMap<Pos, String>,
    quality: HashMap<Pos, Quality>,
}

impl Space for Grid {
    fn block(&self, p: Pos) -> BlockView {
        match self.blocks.get(&p) {
            Some(id) => BlockView::Block { id: id.clone(), mature: false },
            None if p[1] < 64 => BlockView::Block { id: "minecraft:stone".into(), mature: false },
            None => BlockView::Air,
        }
    }
    fn quality_at(&self, p: Pos) -> Option<Quality> {
        self.quality.get(&p).copied()
    }
}

impl Grid {
    fn set(&mut self, p: Pos, id: &str) {
        self.blocks.insert(p, id.to_owned());
    }
    /// A 5 x 5 x 3 walled, roofed room with the floor at y=63 (25 cells; `weighted` = 32.5).
    fn hut(&mut self) -> (Pos, Pos) {
        for x in -1..=5 {
            for z in -1..=5 {
                for y in 64..67 {
                    if x == -1 || x == 5 || z == -1 || z == 5 {
                        self.set([x, y, z], "minecraft:oak_planks");
                    }
                }
                self.set([x, 67, z], "minecraft:oak_planks");
            }
        }
        ([-1, 64, -1], [5, 67, 5])
    }
    fn room(&self, b: (Pos, Pos)) -> Room {
        scan(self, b, Hint::default(), 1).unwrap().rooms.remove(0)
    }
    fn floor(&mut self, id: &str) {
        for x in 0..5 {
            for z in 0..5 {
                self.set([x, 63, z], id);
            }
        }
    }
}

const WEIGHTED: f32 = 20.0 + 25.0 / 2.0;

#[test]
fn wiki_values_unchanged() {
    for (id, v) in [("foundry_settlements:blood", -30.0), ("foundry_settlements:vomit", -40.0), ("foundry_settlements:filth", -15.0), ("minecraft:dirt", -1.0), ("minecraft:polished_andesite", 2.0)] {
        assert_eq!(beauty::beauty_of(id, None), v, "{id}");
    }
    assert_eq!(beauty::beauty_of("foundry_settlements:sculpture_small", None), 50.0);
    assert_eq!(beauty::beauty_of("foundry_settlements:sculpture_large", None), 100.0);
    assert_eq!(beauty::beauty_of("foundry_settlements:sculpture_grand", None), 400.0);
    // Above 100 the value rounds down to a multiple of 5: large x Good = 200, small x Legendary = 400.
    assert_eq!(beauty::beauty_of("foundry_settlements:sculpture_small", Some(Quality::Legendary)), 400.0);
    assert_eq!(beauty::beauty_of("minecraft:diamond_block", Some(Quality::Legendary)), 96.0);
    assert_eq!(beauty::beauty_of("foundry_settlements:sculpture_grand", Some(Quality::Awful)), 200.0);
}

#[test]
fn room_beauty_uses_real_table() {
    let mut g = Grid::default();
    let b = g.hut();
    g.floor("minecraft:polished_andesite");
    let base = g.room(b).stats.beauty;
    // 25 floor tiles x 2 (the walls are plain planks: 0).
    assert!((base - 50.0 / WEIGHTED).abs() < 1e-4, "{base}");
    g.set([1, 64, 1], "minecraft:red_carpet");
    g.set([2, 64, 1], "minecraft:flower_pot");
    g.set([3, 64, 1], "minecraft:flower_pot");
    let adorned = g.room(b).stats.beauty;
    assert!((adorned - (50.0 + 2.0 + 4.0 + 4.0) / WEIGHTED).abs() < 1e-4, "{adorned}");
    g.set([4, 64, 4], "foundry_settlements:blood");
    let bloody = g.room(b).stats.beauty;
    assert!((adorned - bloody - 30.0 / WEIGHTED).abs() < 1e-4, "{adorned} {bloody}");
    // A decal doesn't wall the room: still one room with the same floor.
    assert_eq!(g.room(b).floor, 25);
}

#[test]
fn sculpture_quality_enters_beauty() {
    let mut g = Grid::default();
    let b = g.hut();
    g.set([2, 64, 2], "foundry_settlements:sculpture_small");
    let plain = g.room(b).stats.beauty;
    assert!((plain - 50.0 / WEIGHTED).abs() < 1e-4, "{plain}");
    g.quality.insert([2, 64, 2], Quality::Good);
    let good = g.room(b).stats.beauty;
    assert!((good - 100.0 / WEIGHTED).abs() < 1e-4, "{good}");
    // It is still one room, and the sculpture takes its tile.
    let r = g.room(b);
    assert_eq!(r.floor, 25);
    assert!((r.stats.space - (1.4 * 25.0 - 0.9)).abs() < 1e-3, "{}", r.stats.space);
}

#[test]
fn wealth_sculpture_scales_with_quality() {
    use crate::core::wealth::value;
    assert_eq!(value("foundry_settlements:sculpture_small", None), 150.0);
    assert_eq!(value("foundry_settlements:sculpture_large", Some(Quality::Good)), 1200.0);
    assert_eq!(value("foundry_settlements:sculpture_grand", Some(Quality::Legendary)), 19_200.0);
    // The old placeholder table, unchanged.
    assert_eq!(value("minecraft:red_bed", None), 60.0);
    assert_eq!(value("foundry_settlements:dining_table", None), 40.0);
    assert_eq!(value("minecraft:oak_door", None), 10.0);
    assert_eq!(value("minecraft:oak_planks", None), 4.0);
    assert_eq!(value("minecraft:emerald_block", None), 400.0);
    assert_eq!(value("minecraft:stone", None), 2.0);
    // Filth is worth nothing.
    assert_eq!(value("foundry_settlements:blood", None), 0.0);
    // And it lands in the room.
    let mut g = Grid::default();
    let b = g.hut();
    let empty = g.room(b).stats.wealth;
    g.set([2, 64, 2], "foundry_settlements:sculpture_large");
    g.quality.insert([2, 64, 2], Quality::Good);
    assert_eq!(g.room(b).stats.wealth - empty, 1200.0);
}

#[test]
fn cleanliness_floor_tiers_unchanged() {
    assert_eq!(beauty::floor_cleanliness("minecraft:dirt"), -1.0);
    assert_eq!(beauty::floor_cleanliness("minecraft:mud"), -2.0);
    assert_eq!(beauty::floor_cleanliness("minecraft:quartz_block"), 0.2);
    assert_eq!(beauty::floor_cleanliness("minecraft:stone"), 0.0);
    let mut g = Grid::default();
    let b = g.hut();
    let clean = g.room(b).stats.cleanliness;
    g.set([1, 64, 1], "foundry_settlements:blood");
    let c = g.room(b).stats.cleanliness;
    assert!((clean - c - 10.0 / 25.0).abs() < 1e-5, "{clean} {c}");
    assert_eq!(g.room(b).filth, 1);
    g.set([1, 63, 1], "minecraft:mud");
    let c2 = g.room(b).stats.cleanliness;
    assert!((c - c2 - 2.0 / 25.0).abs() < 1e-5);
}

#[test]
fn filth_is_litter() {
    for id in beauty::FILTH_BLOCKS {
        assert!(beauty::is_filth(id), "{id}");
        assert!(crate::core::chores::is_litter(id, Some("minecraft:stone")), "{id}");
    }
    assert!(!crate::core::chores::is_litter("minecraft:stone", None));
    let mut g = Grid::default();
    let b = g.hut();
    g.set([1, 64, 1], "foundry_settlements:vomit");
    g.set([2, 64, 1], "foundry_settlements:filth");
    assert_eq!(g.room(b).filth, 2);
}

#[test]
fn impressiveness_with_real_values() {
    // A decent bedroom: a bed, a smoothed floor, a few flowers.
    let mut g = Grid::default();
    let b = g.hut();
    g.floor("minecraft:smooth_stone");
    for (i, x) in (1..4).enumerate() {
        g.set([x, 64, 1], if i % 2 == 0 { "minecraft:poppy" } else { "minecraft:flower_pot" });
    }
    g.set([1, 64, 3], "minecraft:red_bed");
    g.set([1, 64, 4], "minecraft:red_bed");
    let r = g.room(b);
    assert_eq!(r.role, crate::core::rooms::Role::Bedroom);
    // The numbers are the hand sums, and the name follows the formula.
    let name = impressiveness_name(r.stats.impressiveness);
    assert_eq!(name, impressiveness_name(crate::core::rooms::impressiveness(r.stats.wealth, r.stats.beauty, r.stats.space, r.stats.cleanliness)));
    assert!(r.stats.beauty > 1.5, "{}", r.stats.beauty);
    assert!(r.stats.impressiveness > 20.0 && r.stats.impressiveness < 120.0, "{}", r.stats.impressiveness);
}

#[test]
fn cheapest_fix_prefers_ratio() {
    let mut stock = Counts::new();
    stock.insert("minecraft:red_carpet".into(), 4);
    // Carpets alone cover a need of 4 (2 beauty each): a carpet answer.
    assert_eq!(beauty::cheapest_fix(0.0, 4.0, &stock), Some(("minecraft:white_carpet", 2.0)));
    // With a flower pot too, the pot (4 beauty for 3 material, better than 2 for 2) wins.
    stock.insert("minecraft:flower_pot".into(), 1);
    assert_eq!(beauty::cheapest_fix(0.0, 4.0, &stock), Some(("minecraft:flower_pot", 4.0)));
    // Nothing needed: none. A chest is no decor.
    assert_eq!(beauty::cheapest_fix(5.0, 4.0, &stock), None);
    let mut chest = Counts::new();
    chest.insert("minecraft:chest".into(), 3);
    assert_eq!(beauty::cheapest_fix(0.0, 4.0, &chest), None);
    // One carpet cannot cover a need of 6.
    let mut one = Counts::new();
    one.insert("minecraft:red_carpet".into(), 1);
    assert_eq!(beauty::cheapest_fix(0.0, 6.0, &one), None);
}

#[test]
fn blood_block_same_gameplay_both_modes() {
    // The decal's numbers do not depend on any gore option: beauty -30, cleanliness -10, filth, litter.
    let id = "foundry_settlements:blood";
    assert_eq!(beauty::beauty_of(id, None), -30.0);
    assert_eq!(beauty::cleanliness_of(id), -10.0);
    assert!(beauty::is_filth(id) && beauty::is_filth_block(id));
    assert!(crate::core::chores::is_litter(id, None));
}

#[test]
fn a_pasted_building_is_scanned_without_an_order_or_a_block_event() {
    use crate::core::rooms::{Building, RoomBook, pasted_bounds};
    let mut g = Grid::default();
    let b = g.hut();
    // The bounds a paste of the hut's parts gives (parts relative to an origin, turned 0).
    let origin = [10, 64, 10];
    let offsets: Vec<Pos> = vec![[-1, 0, -1], [5, 3, 5]];
    assert_eq!(pasted_bounds(&offsets, origin, 0), ([9, 64, 9], [15, 67, 15]));
    // A book given the building (as `Camp::note_pasted` does) scans it on the next update, no touch().
    let mut book = RoomBook::default();
    book.sync(&[Building { id: u32::MAX, bounds: b, hint: Hint::default() }], 1000);
    assert_eq!(book.update(&g, 1000, 2), 1);
    assert_eq!(book.rooms.len(), 1);
}

const RESIDENCE1: &str = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/residence1.json");

/// The medievaloak residence pasted at (0, 100, 30) on flat ground, as the PC test builds it.
fn residence() -> (Grid, (Pos, Pos)) {
    let bp = crate::core::blueprint::Blueprint::from_import("residence_1", "medievaloak", RESIDENCE1).unwrap();
    let mut g = Grid::default();
    let origin = [0, 100, 30];
    // Flat ground up to y = 98; air above (the Grid's own floor is y < 64, so fill the gap with stone).
    for x in -6..=16 {
        for z in 20..=44 {
            for y in 64..99 {
                g.set([x, y, z], "minecraft:stone");
            }
        }
    }
    let offsets: Vec<Pos> = bp.parts.iter().map(|p| p.at).collect();
    for part in &bp.parts {
        let at = [origin[0] + part.at[0], origin[1] + part.at[1], origin[2] + part.at[2]];
        g.set(at, &part.block);
        // A door is one blueprint part but two blocks (`foundry debug paste` places both).
        if crate::core::blueprint::two_part(&part.block) && part.block.ends_with("_door") {
            g.set([at[0], at[1] + 1, at[2]], &part.block);
        }
    }
    (g, crate::core::rooms::pasted_bounds(&offsets, origin, 0))
}

#[test]
fn the_medievaloak_residence_has_a_bedroom_and_no_one_cell_kitchen() {
    let (g, b) = residence();
    let s = scan(&g, b, Hint::default(), 1).unwrap();
    let report: Vec<String> = s.rooms.iter().map(|r| format!("{:?} floor {} doors {} cells {} min {:?} max {:?}", r.role, r.floor, r.doors.len(), r.cells.len(), r.min, r.max)).collect();
    // The ground floor with its bed is the bedroom; the one-tile chimney niche is no room.
    assert!(s.rooms.iter().any(|r| r.floor >= 20 && r.role == crate::core::rooms::Role::Bedroom), "no bedroom: {report:#?}");
    assert!(s.rooms.iter().all(|r| r.floor > 1), "a pocket became a room: {report:#?}");
}

#[test]
fn a_door_without_its_upper_half_leaks_the_room() {
    // The rooms-101 finding: `foundry debug paste` placed only the lower half of every door, so the
    // pasted residence was open above each door and only its chimney pocket was a "room".
    let mut g = Grid::default();
    let b = g.hut();
    g.blocks.remove(&[-1, 65, 2]);
    g.set([-1, 64, 2], "minecraft:oak_door");
    assert!(scan(&g, b, Hint::default(), 1).unwrap().rooms.is_empty());
    g.set([-1, 65, 2], "minecraft:oak_door");
    assert_eq!(scan(&g, b, Hint::default(), 1).unwrap().rooms.len(), 1);
}

/// B-corpses, RM3: a corpse lying in a room is ugly and dirty for the room (beauty -50, cleanliness -3), and a
/// dessicated or buried one is gone from the count because its block is.
#[test]
fn a_corpse_in_a_room_counts_as_ugly_and_dirty() {
    let mut g = Grid::default();
    let b = g.hut();
    let (beauty0, clean0) = {
        let s = g.room(b).stats;
        (s.beauty, s.cleanliness)
    };
    g.set([2, 64, 2], crate::core::corpses::BLOCK);
    let s = g.room(b).stats;
    assert!((beauty0 - s.beauty - 50.0 / WEIGHTED).abs() < 1e-4, "beauty {beauty0} -> {}", s.beauty);
    assert!((clean0 - s.cleanliness - 3.0 / 25.0).abs() < 1e-4, "cleanliness {clean0} -> {}", s.cleanliness);
    g.blocks.remove(&[2, 64, 2]);
    assert!((g.room(b).stats.beauty - beauty0).abs() < 1e-6, "buried: the room is as it was");
}
