//! Room scan at camp level: a finished medievaloak residence is a room the camp finds by itself
//! (a debug paste and a block-by-block build), so `/foundry temp` and the room reports work.

use super::*;
use crate::core::blueprint::{self, Blueprint};
use crate::core::rooms::{Hint, Role, Space, scan};

const RESIDENCE1: &str = include_str!("../../../data/foundry_settlements/foundry_blueprints/medievaloak/residence1.json");
const ORIGIN: Pos = [0, 100, 30];

/// The PC test's flat site: dirt up to y = 98, grass at y = 99, air above.
fn ground(m: &mut Mock) {
    for x in -6..=16 {
        for z in 20..=44 {
            for y in 64..99 {
                m.blocks.insert([x, y, z], BlockView::Block { id: "minecraft:dirt".into(), mature: false });
            }
            m.blocks.insert([x, 99, z], BlockView::Block { id: "minecraft:grass_block".into(), mature: false });
        }
    }
}

/// Places a part as the game does: a door's upper half and a bed's head come with it.
fn put(m: &mut Mock, at: Pos, block: &str, turn: Option<u8>) {
    m.blocks.insert(at, BlockView::Block { id: block.to_owned(), mature: false });
    if let Some((p, _, _)) = blueprint::second_half(block, at, turn) {
        m.blocks.insert(p, BlockView::Block { id: block.to_owned(), mature: false });
    }
}

fn residence() -> Blueprint {
    Blueprint::from_import("residence_1", "medievaloak", RESIDENCE1).unwrap()
}

/// A cell inside the residence's bedroom, found by the isolated scan of the finished building.
fn inside(m: &Mock, bp: &Blueprint) -> Pos {
    let offsets: Vec<Pos> = bp.parts.iter().map(|p| p.at).collect();
    let b = crate::core::rooms::pasted_bounds(&offsets, ORIGIN, 0);
    struct M<'a>(&'a Mock);
    impl Space for M<'_> {
        fn block(&self, p: Pos) -> BlockView {
            self.0.block(p)
        }
    }
    let s = scan(&M(m), b, Hint::default(), 1).unwrap();
    let room = s.rooms.iter().find(|r| r.role == Role::Bedroom).expect("the standing residence has a bedroom");
    let mut cells: Vec<Pos> = room.cells.iter().copied().collect();
    cells.sort_unstable();
    cells[cells.len() / 2]
}

#[test]
fn a_finished_residence_is_a_room_the_camp_finds_by_itself() {
    let bp = residence();
    let mut m = Mock::default();
    m.time = 1_000_000;
    ground(&mut m);
    for part in &bp.parts {
        let at = [ORIGIN[0] + part.at[0], ORIGIN[1] + part.at[1], ORIGIN[2] + part.at[2]];
        put(&mut m, at, &part.block, part.facing);
    }
    let mut camp = camp_with(1, &mut m);
    let id = camp.add_order(bp.clone(), ORIGIN, 0, None).unwrap();
    let cell = inside(&m, &bp);
    assert!(camp.finish_order(id, m.time));
    let found = run(&mut camp, &mut m, 400, |c, _| c.rt.rooms.room_at(cell).is_some());
    assert!(found, "no room at {cell:?}: {} rooms, {} scans, {} pending", camp.rt.rooms.rooms.len(), camp.rt.rooms.scans, camp.rt.rooms.pending());
}

/// The PC `temp` round stood at (4.5, 100, 25.5): one block south of the residence's wall (its room
/// spans z 26..=34), so "you are not in a room of the camp" was the right answer there.
#[test]
fn the_room_is_inside_the_walls_not_at_the_pc_tests_standing_spot() {
    let bp = residence();
    let mut m = Mock::default();
    m.time = 1_000_000;
    ground(&mut m);
    for part in &bp.parts {
        let at = [ORIGIN[0] + part.at[0], ORIGIN[1] + part.at[1], ORIGIN[2] + part.at[2]];
        put(&mut m, at, &part.block, part.facing);
    }
    let mut camp = camp_with(1, &mut m);
    let id = camp.add_order(bp.clone(), ORIGIN, 0, None).unwrap();
    assert!(camp.finish_order(id, m.time));
    let inside_cell = inside(&m, &bp);
    assert!(run(&mut camp, &mut m, 400, |c, _| c.rt.rooms.room_at(inside_cell).is_some()));
    assert!(camp.rt.rooms.room_at([4, 100, 25]).is_none(), "outside the south wall");
    assert!(camp.rt.rooms.room_at([2, 100, 30]).is_some(), "inside the residence");
}

/// A builder's way: parts go in a few at a time while the camp ticks; the order completes itself and
/// the rooms scan the finished building without any block-change event or debug command.
#[test]
fn a_residence_built_block_by_block_becomes_a_room_when_the_order_completes() {
    let bp = residence();
    let mut reference = Mock::default();
    ground(&mut reference);
    for part in &bp.parts {
        let at = [ORIGIN[0] + part.at[0], ORIGIN[1] + part.at[1], ORIGIN[2] + part.at[2]];
        put(&mut reference, at, &part.block, part.facing);
    }
    let cell = inside(&reference, &bp);
    let mut m = Mock::default();
    m.time = 1_000_000;
    ground(&mut m);
    let mut camp = camp_with(1, &mut m);
    let id = camp.add_order(bp.clone(), ORIGIN, 0, None).unwrap();
    let order = camp.orders.iter().find(|o| o.id == id).unwrap().clone();
    for p in camp.survey(&order, &m).dig {
        m.blocks.insert(p, BlockView::Air);
    }
    for chunk in bp.parts.chunks(25) {
        for part in chunk {
            let at = [ORIGIN[0] + part.at[0], ORIGIN[1] + part.at[1], ORIGIN[2] + part.at[2]];
            put(&mut m, at, &part.block, part.facing);
        }
        for _ in 0..50 {
            camp.tick(&mut m);
            m.advance();
        }
    }
    assert!(run(&mut camp, &mut m, 600, |c, _| c.orders.iter().any(|o| o.id == id && o.done)), "the order never completed");
    assert!(run(&mut camp, &mut m, 600, |c, _| c.rt.rooms.room_at(cell).is_some()), "no room at {cell:?} after the order completed");
}

/// A scan's view of the mock world.
struct Sp<'a>(&'a Mock);
impl Space for Sp<'_> {
    fn block(&self, p: Pos) -> BlockView {
        self.0.block(p)
    }
}

fn solid(id: &str) -> BlockView {
    BlockView::Block { id: id.into(), mature: false }
}

/// A 5 x 5 cobblestone hut on the flat site: floor y = 99, walls y = 100..=101, a roof at y = 102 laid
/// over everything. The room is x 9..=11, z 31..=33, y 100..=101.
fn roofed_hut(m: &mut Mock, roof: &str) -> (Pos, Pos) {
    for x in 8..=12 {
        for z in 30..=34 {
            // The grass is soft decor to a scan: the hut has a plank floor of its own.
            m.blocks.insert([x, 99, z], solid("minecraft:oak_planks"));
            let edge = x == 8 || x == 12 || z == 30 || z == 34;
            for y in 100..=101 {
                if edge {
                    m.blocks.insert([x, y, z], solid("minecraft:cobblestone"));
                }
            }
            m.blocks.insert([x, 102, z], solid(roof));
        }
    }
    ([8, 100, 30], [12, 102, 34])
}

/// The rooms book of one building, scanned at `now`.
fn book_of(m: &Mock, bounds: (Pos, Pos), now: u64) -> crate::core::rooms::RoomBook {
    use crate::core::rooms::{Building, RoomBook};
    let mut book = RoomBook::default();
    book.sync(&[Building { id: 1, bounds, hint: Hint::default() }], now);
    book.update(&Sp(m), now, 4);
    book
}

/// The colony sim's rule: a roof with a hole is no roof, so the room under it is outdoors on the next scan. This
/// holds for each kind of roof block (a stair, a slab, a full block), through the same path the game takes:
/// the break marks the building, the rescan runs after the debounce. Putting the block back restores the room.
#[test]
fn a_hole_in_a_single_layer_roof_unrooms_the_room_and_restoring_it_brings_it_back() {
    use crate::core::rooms::DEBOUNCE;
    let hole = [10, 102, 32];
    let cell = [10, 100, 32];
    for roof in ["minecraft:oak_stairs", "minecraft:oak_slab", "minecraft:oak_planks"] {
        let mut m = Mock::default();
        ground(&mut m);
        let bounds = roofed_hut(&mut m, roof);
        let mut book = book_of(&m, bounds, 1_000);
        assert!(book.room_at(cell).is_some(), "{roof}: the sealed hut is a room");
        // The break: the building is marked, and rescanned once the debounce has passed.
        m.blocks.remove(&hole);
        book.touch(hole, 2_000);
        book.update(&Sp(&m), 2_000, 4);
        assert!(book.room_at(cell).is_some(), "{roof}: still the old rooms inside the debounce");
        book.update(&Sp(&m), 2_000 + DEBOUNCE, 4);
        assert!(book.room_at(cell).is_none(), "{roof}: the room has a hole in its roof and is gone");
        // The block back.
        m.blocks.insert(hole, solid(roof));
        book.touch(hole, 3_000);
        book.update(&Sp(&m), 3_000 + DEBOUNCE, 4);
        assert!(book.room_at(cell).is_some(), "{roof}: the room is back");
    }
}

/// The same through `rescan_rooms` (the `/foundry rooms` command), which rescans without waiting.
#[test]
fn rescan_rooms_sees_a_roof_hole_at_once() {
    for roof in ["minecraft:oak_stairs", "minecraft:oak_slab", "minecraft:oak_planks"] {
        let mut m = Mock::default();
        m.time = 1_000_000;
        ground(&mut m);
        let bounds = roofed_hut(&mut m, roof);
        let mut camp = camp_with(1, &mut m);
        camp.rt.rooms.extra.push(crate::core::rooms::Building { id: u32::MAX, bounds, hint: Hint::default() });
        camp.rescan_rooms(&m);
        assert!(camp.rt.rooms.room_at([10, 100, 32]).is_some(), "{roof}: a room");
        m.blocks.remove(&[10, 102, 32]);
        camp.rescan_rooms(&m);
        assert!(camp.rt.rooms.room_at([10, 100, 32]).is_none(), "{roof}: no room with the hole");
        m.blocks.insert([10, 102, 32], solid(roof));
        camp.rescan_rooms(&m);
        assert!(camp.rt.rooms.room_at([10, 100, 32]).is_some(), "{roof}: the room again");
    }
}

/// The finished medievaloak residence has a double-layer stair roof with a ridge of slabs two high: no single
/// roof stair or slab opens its bedroom (round 106's roof break at 1,103,30 was an inside stair, which only
/// makes the room bigger). The blocks that do open it above the walls are the gable ends' logs, planks and
/// cobblestone; breaking one un-rooms the bedroom and putting it back restores it.
#[test]
fn no_single_roof_stair_or_slab_of_the_residence_opens_it_but_a_gable_block_does() {
    let bp = residence();
    let mut m = Mock::default();
    ground(&mut m);
    let mut parts: Vec<(Pos, String)> = Vec::new();
    for part in &bp.parts {
        let at = [ORIGIN[0] + part.at[0], ORIGIN[1] + part.at[1], ORIGIN[2] + part.at[2]];
        put(&mut m, at, &part.block, part.facing);
        parts.push((at, part.block.clone()));
    }
    let offsets: Vec<Pos> = bp.parts.iter().map(|p| p.at).collect();
    let bounds = crate::core::rooms::pasted_bounds(&offsets, ORIGIN, 0);
    let cell = inside(&m, &bp);
    let has_room = |m: &Mock| scan(&Sp(m), bounds, Hint::default(), 1).unwrap().rooms.iter().any(|r| r.contains(cell));
    assert!(has_room(&m));
    let mut roof_openers = 0;
    for (at, block) in &parts {
        if at[1] < 103 || !(block.ends_with("_stairs") || block.ends_with("_slab")) {
            continue;
        }
        let old = m.blocks.remove(at);
        assert!(has_room(&m), "breaking the {block} at {at:?} should leave the double-layer roof closed");
        m.blocks.extend(old.map(|o| (*at, o)));
    }
    for gable in [[2, 104, 25], [2, 105, 25], [2, 104, 35]] {
        let old = m.blocks.remove(&gable);
        assert!(old.is_some(), "a block at {gable:?}");
        if !has_room(&m) {
            roof_openers += 1;
            m.blocks.extend(old.map(|o| (gable, o)));
            assert!(has_room(&m), "restoring {gable:?} brings the room back");
        } else {
            m.blocks.extend(old.map(|o| (gable, o)));
        }
    }
    assert!(roof_openers >= 1, "at least one gable block above the walls opens the residence");
}

/// Round 106's doors run: the residence's foundation lies under the grass, so its Clear jobs are on buried
/// blocks. The builder's stage stands on the open cell above the column, never inside the ground.
#[test]
fn a_buried_clear_job_is_worked_from_the_open_cell_above_it() {
    let bp = residence();
    let mut m = Mock::default();
    m.time = 1_000_000;
    ground(&mut m);
    for x in -6..=16 {
        for z in 20..=44 {
            m.blocks.insert([x, 98, z], solid("minecraft:dirt"));
        }
    }
    let mut camp = camp_with(1, &mut m);
    let id = camp.colonists[0].id;
    m.pos.insert(id, [10.5, 100.0, 40.5]);
    camp.colonists[0].priorities.set(Work::Build, 1);
    camp.add_order(bp, ORIGIN, 0, Some([-12, 100, 40])).unwrap();
    camp.tick(&mut m);
    let t = camp.colonists[0].task.as_ref().expect("the builder took a job");
    assert!(matches!(t.kind, TaskKind::Job(JobKey::Clear { .. })), "first job: {:?}", t.kind);
    let stage = t.stages.back().unwrap();
    assert!(m.block(stage.at) == BlockView::Air, "stands in open air, not at {:?} inside the ground", stage.at);
}
