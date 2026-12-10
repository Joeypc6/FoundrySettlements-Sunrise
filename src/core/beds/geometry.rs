use super::super::Pos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    LeftFoot,
    RightFoot,
    LeftHead,
    RightHead,
}

impl Cell {
    pub const ALL: [Self; 4] = [Self::LeftFoot, Self::RightFoot, Self::LeftHead, Self::RightHead];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    fn forward(self) -> (i32, i32) {
        match self {
            Self::North => (0, -1),
            Self::East => (1, 0),
            Self::South => (0, 1),
            Self::West => (-1, 0),
        }
    }

    fn offset(self, cell: Cell) -> (i32, i32) {
        let (dx, dz) = self.forward();
        let right = matches!(cell, Cell::RightFoot | Cell::RightHead) as i32;
        let head = matches!(cell, Cell::LeftHead | Cell::RightHead) as i32;
        (head * dx - right * dz, head * dz + right * dx)
    }
}

/// The anchor is the left foot; left and right follow the unrotated north-facing models.
pub fn cell_pos(anchor: Pos, facing: Facing, cell: Cell) -> Pos {
    let (dx, dz) = facing.offset(cell);
    [anchor[0] + dx, anchor[1], anchor[2] + dz]
}

pub fn anchor_pos(pos: Pos, facing: Facing, cell: Cell) -> Pos {
    let (dx, dz) = facing.offset(cell);
    [pos[0] - dx, pos[1], pos[2] - dz]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_rotations_match_the_models_and_round_trip() {
        let anchor = [10, 64, -5];
        for (facing, expected) in [
            (Facing::North, [[10, 64, -5], [11, 64, -5], [10, 64, -6], [11, 64, -6]]),
            (Facing::East, [[10, 64, -5], [10, 64, -4], [11, 64, -5], [11, 64, -4]]),
            (Facing::South, [[10, 64, -5], [9, 64, -5], [10, 64, -4], [9, 64, -4]]),
            (Facing::West, [[10, 64, -5], [10, 64, -6], [9, 64, -5], [9, 64, -6]]),
        ] {
            for (cell, pos) in Cell::ALL.into_iter().zip(expected) {
                assert_eq!(cell_pos(anchor, facing, cell), pos);
                assert_eq!(anchor_pos(pos, facing, cell), anchor);
            }
        }
    }
}
