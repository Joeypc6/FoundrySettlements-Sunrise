//! Geometry for one multi-cell animal bed; index zero is the clicked corner.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Medium,
    Large,
}

impl Size {
    pub fn width(self) -> i32 {
        match self {
            Self::Medium => 2,
            Self::Large => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BedState {
    pub size: Size,
    pub facing: Facing,
    index: u8,
}

impl BedState {
    pub fn new(size: Size, facing: Facing, index: u8) -> Option<Self> {
        offset(size, facing, index)?;
        Some(Self {
            size,
            facing,
            index,
        })
    }

    pub fn index(self) -> u8 {
        self.index
    }

    pub fn block_id(self) -> &'static str {
        match self.size {
            Size::Medium => "foundry_settlements:medium_animal_bed",
            Size::Large => "foundry_settlements:large_animal_bed",
        }
    }

    pub fn facing_name(self) -> &'static str {
        match self.facing {
            Facing::North => "north",
            Facing::East => "east",
            Facing::South => "south",
            Facing::West => "west",
        }
    }

    pub fn decode(block: &str, facing: &str, index: &str) -> Option<Self> {
        let size = match block {
            "foundry_settlements:medium_animal_bed" => Size::Medium,
            "foundry_settlements:large_animal_bed" => Size::Large,
            _ => return None,
        };
        let facing = match facing {
            "north" => Facing::North,
            "east" => Facing::East,
            "south" => Facing::South,
            "west" => Facing::West,
            _ => return None,
        };
        let value = index.parse::<u8>().ok()?;
        if index != value.to_string() {
            return None;
        }
        Self::new(size, facing, value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub pos: [i32; 3],
    pub index: u8,
}

fn offset(size: Size, facing: Facing, index: u8) -> Option<[i32; 2]> {
    let width = size.width();
    let index = i32::from(index);
    if index >= width * width {
        return None;
    }
    let (right, forward) = (index % width, index / width);
    Some(match facing {
        Facing::North => [right, -forward],
        Facing::East => [forward, -right],
        Facing::South => [-right, forward],
        Facing::West => [-forward, right],
    })
}

pub fn origin(pos: [i32; 3], size: Size, facing: Facing, index: u8) -> Option<[i32; 3]> {
    let [dx, dz] = offset(size, facing, index)?;
    Some([pos[0].checked_sub(dx)?, pos[1], pos[2].checked_sub(dz)?])
}

pub fn footprint(origin: [i32; 3], size: Size, facing: Facing) -> Option<Vec<Cell>> {
    (0..(size.width() * size.width()) as u8)
        .map(|index| {
            let [dx, dz] = offset(size, facing, index)?;
            Some(Cell {
                pos: [
                    origin[0].checked_add(dx)?,
                    origin[1],
                    origin[2].checked_add(dz)?,
                ],
                index,
            })
        })
        .collect()
}

fn spawn_distance(pos: [i32; 3], spawn: [i32; 3]) -> u32 {
    pos[0].abs_diff(spawn[0]).max(pos[2].abs_diff(spawn[2]))
}

pub fn protected_footprint(
    origin: [i32; 3],
    hit: [i32; 3],
    size: Size,
    preferred: Facing,
    spawn: Option<[i32; 3]>,
) -> Option<(Facing, Vec<Cell>)> {
    let directions = [Facing::North, Facing::East, Facing::South, Facing::West];
    let start = directions
        .iter()
        .position(|direction| *direction == preferred)?;
    for turn in 0..4 {
        let facing = directions[(start + turn) % 4];
        if spawn.is_none() && turn != 0 {
            break;
        }
        let Some(cells) = footprint(origin, size, facing) else {
            continue;
        };
        // The checked hit lies outside the spawn square, so cells no closer cannot enter it.
        if spawn.is_none_or(|at| {
            cells
                .iter()
                .all(|cell| spawn_distance(cell.pos, at) >= spawn_distance(hit, at))
        }) {
            return Some((facing, cells));
        }
    }
    None
}

pub fn preflight(cells: &[Cell], mut allowed: impl FnMut(&Cell) -> bool) -> Result<(), Cell> {
    cells
        .iter()
        .copied()
        .find(|cell| !allowed(cell))
        .map_or(Ok(()), Err)
}

pub fn teardown(cells: &[Cell], mut matches: impl FnMut(&Cell) -> bool) -> Option<Vec<Cell>> {
    cells
        .iter()
        .all(|cell| matches(cell))
        .then(|| cells.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cell_round_trips_in_four_directions() {
        for size in [Size::Medium, Size::Large] {
            for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
                let cells = footprint([12, 64, -5], size, facing).unwrap();
                assert_eq!(cells.len(), size.width() as usize * size.width() as usize);
                for cell in &cells {
                    assert_eq!(
                        origin(cell.pos, size, facing, cell.index),
                        Some([12, 64, -5])
                    );
                }
            }
        }
    }

    #[test]
    fn preflight_requires_every_cell_and_teardown_refuses_orphans() {
        let cells = footprint([0, 2, 0], Size::Medium, Facing::South).unwrap();
        assert!(preflight(&cells, |cell| cell.index != 3).is_err());
        assert!(teardown(&cells, |cell| cell.index != 2).is_none());
        assert_eq!(teardown(&cells, |_| true), Some(cells));
    }

    #[test]
    fn invalid_index_and_coordinate_overflow_are_refused() {
        assert_eq!(origin([0, 0, 0], Size::Medium, Facing::North, 4), None);
        assert!(footprint([i32::MAX, 0, 0], Size::Large, Facing::North).is_none());
    }

    #[test]
    fn indices_advance_right_then_forward_in_each_facing() {
        for (facing, right, forward) in [
            (Facing::North, [1, 0, 0], [0, 0, -1]),
            (Facing::East, [0, 0, -1], [1, 0, 0]),
            (Facing::South, [-1, 0, 0], [0, 0, 1]),
            (Facing::West, [0, 0, 1], [-1, 0, 0]),
        ] {
            let cells = footprint([0, 0, 0], Size::Large, facing).unwrap();
            assert_eq!(cells[1].pos, right);
            assert_eq!(cells[3].pos, forward);
        }
    }

    #[test]
    fn serialized_state_round_trips_and_rejects_invalid_values() {
        for size in [Size::Medium, Size::Large] {
            for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
                for index in 0..(size.width() * size.width()) as u8 {
                    let state = BedState::new(size, facing, index).unwrap();
                    assert_eq!(
                        BedState::decode(state.block_id(), state.facing_name(), &index.to_string()),
                        Some(state)
                    );
                }
            }
        }
        assert!(BedState::decode("foundry_settlements:medium_animal_bed", "north", "4").is_none());
        assert!(BedState::decode("foundry_settlements:large_animal_bed", "up", "0").is_none());
        assert!(BedState::decode("foundry_settlements:animal_bed", "north", "0").is_none());
        assert!(BedState::decode("foundry_settlements:large_animal_bed", "north", "00").is_none());
    }

    #[test]
    fn spawn_rule_reorients_all_four_sides_and_preserves_exempt_placements() {
        let cases = [
            ([5, 0, 0], Facing::South),
            ([-5, 0, 0], Facing::East),
            ([0, 0, 5], Facing::North),
            ([0, 0, -5], Facing::West),
        ];
        for (hit, preferred) in cases {
            let selected =
                protected_footprint(hit, hit, Size::Large, preferred, Some([0, 0, 0])).unwrap();
            assert!(
                selected
                    .1
                    .iter()
                    .all(|cell| spawn_distance(cell.pos, [0, 0, 0]) >= 5)
            );
            let exempt = protected_footprint(hit, hit, Size::Large, preferred, None).unwrap();
            assert_eq!(exempt.0, preferred);
        }
    }

    #[test]
    fn spawn_rule_compares_the_hit_not_the_origin() {
        assert!(
            protected_footprint(
                [4, 0, 0],
                [5, 0, 0],
                Size::Medium,
                Facing::East,
                Some([0, 0, 0])
            )
            .is_none()
        );
    }
}
