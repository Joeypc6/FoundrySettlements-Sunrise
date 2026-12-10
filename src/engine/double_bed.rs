use crate::core::Pos;
use crate::core::beds::geometry::{self, Cell, Facing};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExactCell {
    pub pos: Pos,
    pub block: &'static str,
    pub facing: &'static str,
    pub part: &'static str,
}

pub(crate) fn exact_cells(anchor: Pos, facing: Facing) -> [ExactCell; 4] {
    let direction = match facing {
        Facing::North => "north",
        Facing::East => "east",
        Facing::South => "south",
        Facing::West => "west",
    };
    Cell::ALL.map(|cell| ExactCell {
        pos: geometry::cell_pos(anchor, facing, cell),
        block: match cell {
            Cell::LeftFoot | Cell::LeftHead => "foundry_settlements:double_bed_left",
            Cell::RightFoot | Cell::RightHead => "foundry_settlements:double_bed_right",
        },
        facing: direction,
        part: match cell {
            Cell::LeftFoot | Cell::RightFoot => "foot",
            Cell::LeftHead | Cell::RightHead => "head",
        },
    })
}
pub(crate) fn resolve_cells<S>(
    anchor: Pos,
    facing: Facing,
    mut resolve: impl FnMut(ExactCell) -> Option<S>,
) -> Option<[(Pos, S); 4]> {
    let [a, b, c, d] = exact_cells(anchor, facing);
    Some([
        (a.pos, resolve(a)?),
        (b.pos, resolve(b)?),
        (c.pos, resolve(c)?),
        (d.pos, resolve(d)?),
    ])
}
pub(crate) fn journal_matches<A: PartialEq, S: PartialEq>(
    actor: A,
    actual_actor: Option<A>,
    expected: &[(Pos, S); 4],
    writes: &[(Pos, S)],
) -> bool {
    actual_actor == Some(actor)
        && writes.len() == 4
        && expected.iter().enumerate().all(|(i, (pos, state))| {
            expected[..i].iter().all(|(other, _)| other != pos)
                && writes
                    .iter()
                    .filter(|(at, value)| at == pos && value == state)
                    .count()
                    == 1
        })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_cells_follow_geometry_and_states_for_every_facing() {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let cells = exact_cells([4, 64, 5], facing);
            for (i, cell) in Cell::ALL.into_iter().enumerate() {
                assert_eq!(cells[i].pos, geometry::cell_pos([4, 64, 5], facing, cell));
                assert_eq!(
                    cells[i].block,
                    if i % 2 == 0 {
                        "foundry_settlements:double_bed_left"
                    } else {
                        "foundry_settlements:double_bed_right"
                    }
                );
                assert_eq!(cells[i].part, if i < 2 { "foot" } else { "head" });
                assert_eq!(
                    cells[i].facing,
                    match facing {
                        Facing::North => "north",
                        Facing::East => "east",
                        Facing::South => "south",
                        Facing::West => "west",
                    }
                );
            }
        }
    }
    #[test]
    fn journal_requires_exact_actor_and_four_unique_exact_writes() {
        let expected = [
            ([0, 0, 0], 1),
            ([1, 0, 0], 2),
            ([0, 0, 1], 3),
            ([1, 0, 1], 4),
        ];
        assert!(journal_matches(7, Some(7), &expected, &expected));
        assert!(!journal_matches(7, None, &expected, &expected));
        assert!(!journal_matches(7, Some(8), &expected, &expected));
        assert!(!journal_matches(7, Some(7), &expected, &expected[..3]));
        let mut wrong = expected;
        wrong[3] = wrong[0];
        assert!(!journal_matches(7, Some(7), &expected, &wrong));
        wrong = expected;
        wrong[3].1 = 9;
        assert!(!journal_matches(7, Some(7), &expected, &wrong));
        let mut extra = expected.to_vec();
        extra.push(([2, 0, 0], 5));
        assert!(!journal_matches(7, Some(7), &expected, &extra));
    }
    #[test]
    fn state_resolution_refuses_a_missing_cell_state() {
        let mut calls = 0;
        let result = resolve_cells([0, 64, 0], Facing::North, |cell| {
            calls += 1;
            (calls != 3).then_some((cell.block, cell.facing, cell.part))
        });
        assert!(result.is_none());
    }
}
