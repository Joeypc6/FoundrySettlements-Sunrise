//! The 2x2 and 3x3 animal beds: one structure, known to the colony by its origin cell (index 0).

use super::rescue::{BedSize, is_on_bed};
use crate::core::bed_place::{self, BedState, Facing, Size};
use crate::core::camp::Camp;
use crate::core::{Pos, Vec3, World};
use std::collections::BTreeMap;

pub const MEDIUM_BED: &str = "foundry_settlements:medium_animal_bed";
pub const LARGE_BED: &str = "foundry_settlements:large_animal_bed";

/// How high an animal lies over the floor of a bed.
pub const LIE_HEIGHT: f64 = 0.35;

pub fn is_big(block: &str) -> bool {
    block == MEDIUM_BED || block == LARGE_BED
}

/// The bed grows away from its front: a state's `facing` is the front, as for other placed furniture.
pub fn extend(front: &str) -> Option<Facing> {
    Some(match front {
        "north" => Facing::South,
        "east" => Facing::West,
        "south" => Facing::North,
        "west" => Facing::East,
        _ => return None,
    })
}

pub fn state_of(block: &str, front: &str, index: &str) -> Option<BedState> {
    let back = BedState::new(Size::Medium, extend(front)?, 0)?;
    BedState::decode(block, back.facing_name(), index)
}

/// The other cells of a bed planned with its origin at `at`, facing `turn` (0 south, 1 west, 2 north,
/// 3 east), and the `index` each takes. Nothing for another block.
pub fn others(block: &str, at: Pos, turn: Option<u8>) -> Vec<(Pos, &'static str, String)> {
    let front = ["south", "west", "north", "east"][usize::from(turn.unwrap_or(2) % 4)];
    let Some(state) = state_of(block, front, "0") else {
        return Vec::new();
    };
    bed_place::footprint(at, state.size, state.facing)
        .into_iter()
        .flatten()
        .skip(1)
        .map(|c| (c.pos, "index", c.index.to_string()))
        .collect()
}

/// Every cell of the bed `state` at `pos` belongs to, the origin first.
pub fn cells(pos: Pos, state: BedState) -> Option<Vec<Pos>> {
    let origin = bed_place::origin(pos, state.size, state.facing, state.index())?;
    Some(
        bed_place::footprint(origin, state.size, state.facing)?
            .into_iter()
            .map(|c| c.pos)
            .collect(),
    )
}

/// The whole bed `pos` is a cell of, when every cell stands: its origin and the origin's state.
/// `read` gives a cell's block id, `facing` and `index`.
pub fn intact(
    pos: Pos,
    mut read: impl FnMut(Pos) -> Option<(String, String, String)>,
) -> Option<(Pos, BedState)> {
    let (block, front, index) = read(pos)?;
    let state = state_of(&block, &front, &index)?;
    let origin = bed_place::origin(pos, state.size, state.facing, state.index())?;
    for cell in bed_place::footprint(origin, state.size, state.facing)? {
        let (b, f, i) = read(cell.pos)?;
        if b != block || f != front || i != cell.index.to_string() {
            return None;
        }
    }
    Some((origin, BedState::new(state.size, state.facing, 0)?))
}

/// What a placement check knows about one cell; `own` is this bed's own block already there.
#[derive(Clone, Copy, Debug)]
pub struct Ground {
    pub loaded: bool,
    pub own: bool,
    pub replaceable: bool,
    pub sturdy: bool,
}

/// Whether every cell is free, or already this bed's, and stands on solid ground.
pub fn fits(cells: &[bed_place::Cell], mut ground: impl FnMut(&bed_place::Cell) -> Ground) -> bool {
    bed_place::preflight(cells, |cell| {
        let g = ground(cell);
        g.loaded && (g.own || g.replaceable) && g.sturdy
    })
    .is_ok()
}

/// Whether a cell is gone, so the whole bed goes; `stands` answers `None` for an unloaded cell.
pub fn torn(
    cells: &[bed_place::Cell],
    stands: impl FnMut(&bed_place::Cell) -> Option<bool>,
) -> bool {
    cells.iter().map(stands).any(|s| s == Some(false))
}

/// Adds the intact bed `p` is a cell of to the camp's beds, once, by its origin.
pub fn scan(w: &dyn World, p: Pos, beds: &mut Vec<Pos>, big: &mut BTreeMap<Pos, BedState>) {
    let read = |c| {
        Some((
            w.block(c).id()?.to_owned(),
            w.property(c, "facing")?,
            w.property(c, "index")?,
        ))
    };
    if let Some((origin, state)) = intact(p, read) {
        if big.insert(origin, state).is_none() {
            beds.push(origin);
        }
    }
}

pub fn size_of(camp: &Camp, bed: Pos) -> BedSize {
    match camp.rt.animal_big_beds.get(&bed).map(|s| s.size) {
        Some(Size::Medium) => BedSize::Medium,
        Some(Size::Large) => BedSize::Large,
        None => BedSize::Small,
    }
}

pub fn cells_of(camp: &Camp, bed: Pos) -> Vec<Pos> {
    camp.rt
        .animal_big_beds
        .get(&bed)
        .and_then(|s| cells(bed, *s))
        .unwrap_or_else(|| vec![bed])
}

pub fn lies_on(camp: &Camp, pos: Vec3, bed: Pos) -> bool {
    cells_of(camp, bed)
        .into_iter()
        .any(|cell| is_on_bed(pos, cell))
}

/// The middle of a bed made of `cells`, `height` over their floor.
pub fn middle(cells: &[Pos], height: f64) -> Vec3 {
    let n = cells.len().max(1) as f64;
    let sum = cells.iter().fold([0.0, 0.0], |a, c| {
        [a[0] + f64::from(c[0]), a[1] + f64::from(c[2])]
    });
    let y = cells.first().map_or(0, |c| c[1]);
    [sum[0] / n + 0.5, f64::from(y) + height, sum[1] / n + 0.5]
}
