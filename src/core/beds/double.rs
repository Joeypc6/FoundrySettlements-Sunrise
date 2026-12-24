use super::geometry::{self, Cell, Facing};
use crate::core::{ColonistId, Pos, World, kinship::{self, Relation, Tie}};

/// The double bed family: the item and its two block halves.
pub struct Kind {
    pub item: &'static str,
    pub left: &'static str,
    pub right: &'static str,
}

pub const KINDS: [Kind; 7] = [
    Kind { item: "foundry_settlements:double_bed", left: "foundry_settlements:double_bed_left", right: "foundry_settlements:double_bed_right" },
    Kind { item: "foundry_settlements:double_bedroll", left: "foundry_settlements:double_bedroll_left", right: "foundry_settlements:double_bedroll_right" },
    Kind { item: "foundry_settlements:royal_bed", left: "foundry_settlements:royal_bed_left", right: "foundry_settlements:royal_bed_right" },
    Kind { item: "foundry_settlements:stone_double_bed", left: "foundry_settlements:stone_double_bed_left", right: "foundry_settlements:stone_double_bed_right" },
    Kind { item: "foundry_settlements:stone_royal_bed", left: "foundry_settlements:stone_royal_bed_left", right: "foundry_settlements:stone_royal_bed_right" },
    Kind { item: "foundry_settlements:metal_double_bed", left: "foundry_settlements:metal_double_bed_left", right: "foundry_settlements:metal_double_bed_right" },
    Kind { item: "foundry_settlements:metal_royal_bed", left: "foundry_settlements:metal_royal_bed_left", right: "foundry_settlements:metal_royal_bed_right" },
];

/// The kind a block id belongs to, and whether it is the left half.
pub fn kind_of(block: &str) -> Option<(&'static Kind, bool)> {
    KINDS.iter().find_map(|k| if block == k.left { Some((k, true)) } else if block == k.right { Some((k, false)) } else { None })
}

pub fn footprint(world: &dyn World, pos: Pos) -> Option<[Pos; 2]> {
    let [_, _, left, right] = cells(world, pos)?;
    Some([left, right])
}

/// All four cells in `Cell::ALL` order (left foot, right foot, left head, right head).
pub fn cells(world: &dyn World, pos: Pos) -> Option<[Pos; 4]> {
    resolve(pos, |p| Some((world.block(p).id()?.to_owned(), world.property(p, "part")?, world.property(p, "facing")?)))
}

pub fn resolve(pos: Pos, mut read: impl FnMut(Pos) -> Option<(String, String, String)>) -> Option<[Pos; 4]> {
    let (block, part, direction) = read(pos)?;
    let facing = match direction.as_str() { "north" => Facing::North, "east" => Facing::East, "south" => Facing::South, "west" => Facing::West, _ => return None };
    let (kind, left) = kind_of(&block)?;
    let cell = match (left, part.as_str()) {
        (true, "foot") => Cell::LeftFoot,
        (false, "foot") => Cell::RightFoot,
        (true, "head") => Cell::LeftHead,
        (false, "head") => Cell::RightHead,
        _ => return None,
    };
    if pos[0] <= i32::MIN + 1 || pos[0] >= i32::MAX - 1 || pos[2] <= i32::MIN + 1 || pos[2] >= i32::MAX - 1 { return None; }
    let anchor = geometry::anchor_pos(pos, facing, cell);
    for cell in Cell::ALL {
        let (block, part, actual_direction) = read(geometry::cell_pos(anchor, facing, cell))?;
        let expected_block = if matches!(cell, Cell::LeftFoot | Cell::LeftHead) { kind.left } else { kind.right };
        let expected_part = if matches!(cell, Cell::LeftHead | Cell::RightHead) { "head" } else { "foot" };
        if block != expected_block || part != expected_part || actual_direction != direction { return None; }
    }
    Some(Cell::ALL.map(|cell| geometry::cell_pos(anchor, facing, cell)))
}

pub fn select_slot(claimants: [Option<ColonistId>; 2], requester: ColonistId, ties: &[Tie]) -> Option<usize> {
    if let Some(existing) = claimants.iter().position(|claimant| *claimant == Some(requester)) { return Some(existing); }
    if claimants.iter().flatten().any(|&claimant| kinship::relation(ties, claimant, requester) != Some(Relation::Lover)) { return None; }
    claimants.iter().position(Option::is_none)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::kinship::{Tie, TieKind};
    use std::collections::HashMap;

    #[test]
    fn intact_footprint_resolves_from_every_piece_and_facing() {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let anchor = [10, 64, -5];
            let cells = make_cells(anchor, facing);
            let expected = Cell::ALL.map(|cell| geometry::cell_pos(anchor, facing, cell));
            for pos in cells.keys() {
                assert_eq!(resolve(*pos, |p| cells.get(&p).cloned()), Some(expected));
            }
        }
    }

    #[test]
    fn damaged_mixed_and_unloaded_pieces_are_rejected() {
        let anchor = [2, 64, 3];
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let intact = make_cells(anchor, facing);
            for cell in Cell::ALL {
                let pos = geometry::cell_pos(anchor, facing, cell);
                let mut cells = intact.clone();
                cells.remove(&pos);
                for start in intact.keys() { assert_eq!(resolve(*start, |p| cells.get(&p).cloned()), None); }
                for replacement in [("minecraft:stone", "foot", "north"), ("foundry_settlements:double_bed_left", "wrong", "north"), ("foundry_settlements:double_bed_left", "foot", "invalid")] {
                    let mut cells = intact.clone();
                    cells.insert(pos, (replacement.0.into(), replacement.1.into(), replacement.2.into()));
                    assert_eq!(resolve(anchor, |p| cells.get(&p).cloned()), None);
                }
                let mut cells = intact.clone();
                let entry = cells.get_mut(&pos).unwrap();
                entry.0 = if entry.0.ends_with("_left") { "foundry_settlements:double_bed_right" } else { "foundry_settlements:double_bed_left" }.into();
                assert_eq!(resolve(anchor, |p| cells.get(&p).cloned()), None);
                let mut cells = intact.clone();
                cells.get_mut(&pos).unwrap().2 = if facing == Facing::North { "east" } else { "north" }.into();
                assert_eq!(resolve(anchor, |p| cells.get(&p).cloned()), None);
            }
        }
    }

    #[test]
    fn every_kind_resolves_and_kinds_never_mix() {
        let anchor = [3, 64, 3];
        for kind in &KINDS {
            assert_eq!(kind_of(kind.left).map(|(k, left)| (k.item, left)), Some((kind.item, true)));
            assert_eq!(kind_of(kind.right).map(|(k, left)| (k.item, left)), Some((kind.item, false)));
            let cells = make_kind_cells(kind, anchor, Facing::East);
            let expected = Cell::ALL.map(|cell| geometry::cell_pos(anchor, Facing::East, cell));
            for pos in cells.keys() {
                assert_eq!(resolve(*pos, |p| cells.get(&p).cloned()), Some(expected));
            }
            for other in KINDS.iter().filter(|o| o.item != kind.item) {
                let mut mixed = cells.clone();
                let head = geometry::cell_pos(anchor, Facing::East, Cell::RightHead);
                mixed.get_mut(&head).unwrap().0 = other.right.into();
                assert_eq!(resolve(head, |p| mixed.get(&p).cloned()), None);
                assert_eq!(resolve(anchor, |p| mixed.get(&p).cloned()), None);
            }
        }
        assert!(kind_of("foundry_settlements:single_bed").is_none());
    }

    #[test]
    fn partners_keep_distinct_slots_and_third_requester_is_refused() {
        let a = ColonistId(1); let b = ColonistId(2); let c = ColonistId(3);
        let ties = [Tie { a, b, kind: TieKind::Lover }];
        assert_eq!(select_slot([None, None], a, &ties), Some(0));
        assert_eq!(select_slot([Some(a), None], a, &[]), Some(0));
        assert_eq!(select_slot([Some(a), None], b, &ties), Some(1));
        assert_eq!(select_slot([Some(a), None], c, &ties), None);
        assert_eq!(select_slot([Some(a), None], b, &[Tie { a, b, kind: TieKind::Sibling }]), None);
        assert_eq!(select_slot([Some(a), Some(b)], c, &ties), None);
        assert_eq!(select_slot([Some(a), Some(b)], b, &[]), Some(1));
        assert_eq!(select_slot([None, Some(a)], b, &ties), Some(0));
    }

    fn make_cells(anchor: Pos, facing: Facing) -> HashMap<Pos, (String, String, String)> {
        make_kind_cells(&KINDS[0], anchor, facing)
    }

    fn make_kind_cells(kind: &Kind, anchor: Pos, facing: Facing) -> HashMap<Pos, (String, String, String)> {
        let (left, right) = (kind.left, kind.right);
        let direction = match facing { Facing::North => "north", Facing::East => "east", Facing::South => "south", Facing::West => "west" };
        Cell::ALL.into_iter().map(|cell| (geometry::cell_pos(anchor, facing, cell), ((if matches!(cell, Cell::LeftFoot | Cell::LeftHead) { left } else { right }).into(), (if matches!(cell, Cell::LeftHead | Cell::RightHead) { "head" } else { "foot" }).into(), direction.into()))).collect()
    }
}
