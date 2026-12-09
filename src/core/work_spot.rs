use super::blueprint::{self, Blueprint, MOD_BLOCKS};
use super::camp::Camp;
use super::{BlockView, Pos, World};

/// Station blocks that have a work spot (the huts' workstations, mod swaps and the bench blocks).
pub fn is_station(block: &str) -> bool {
    use super::Work::*;
    const WORKS: [super::Work; 21] = [
        Build, Farm, Mine, Haul, Smith, Cook, Guard, Doctor, Lumber, Research, Ranch, Operate, Firefight, Hunt, Clean, Tailor, Craft, Art, Warden, Fish,
        Electrician,
    ];
    WORKS.iter().any(|w| blueprint::station_block(*w) == block)
        || MOD_BLOCKS.iter().any(|m| m.block == block)
        || matches!(block, "foundry_settlements:fabrication_bench" | "foundry_settlements:sculptors_table")
}

/// The cell a colonist works `station` from: one block in front, turned `rot` quarter turns with the building.
pub fn spot_of(station: Pos, rot: u8) -> Pos {
    let f = blueprint::rotate([0, 0, -1], rot);
    [station[0] + f[0], station[1] + f[1], station[2] + f[2]]
}

/// Every (station, work spot) pair `bp` makes (a single placed station block; a hut keeps its own layout) at `origin` turned `rot`.
pub fn spots_of(bp: &Blueprint, origin: Pos, rot: u8) -> Vec<(Pos, Pos)> {
    if bp.parts.len() != 1 {
        return Vec::new();
    }
    bp.parts
        .iter()
        .filter(|p| is_station(&p.block))
        .map(|p| {
            let r = blueprint::rotate(p.at, rot);
            let at = [origin[0] + r[0], origin[1] + r[1], origin[2] + r[2]];
            (at, spot_of(at, rot))
        })
        .collect()
}

/// Whether a colonist can stand on `p`: feet and head free, a floor that does not hurt.
pub fn standable(w: &dyn World, p: Pos) -> bool {
    let feet = match w.block(p) {
        BlockView::Air => true,
        BlockView::Block { id, .. } => id.ends_with("_carpet") || id.ends_with("torch"),
        BlockView::Unloaded => false,
    };
    feet && w.block([p[0], p[1] + 1, p[2]]) == BlockView::Air && w.block([p[0], p[1] - 1, p[2]]).id().is_some_and(|id| !super::hazard(id))
}

impl Camp {
    /// The work spot of the station block at `at`, from the order that built it.
    pub fn work_spot_of(&self, at: Pos) -> Option<Pos> {
        self.orders.iter().flat_map(|o| spots_of(&o.blueprint, o.origin, o.rot)).find(|(s, _)| *s == at).map(|(_, spot)| spot)
    }

    /// Whether the station at `at` has a work spot a colonist cannot stand on.
    pub fn work_spot_blocked(&self, w: &dyn World, at: Pos) -> bool {
        self.work_spot_of(at).is_some_and(|spot| !standable(w, spot))
    }

    /// The stations whose work spot is blocked, for the window and Jade.
    pub fn blocked_stations(&self, w: &dyn World) -> Vec<Pos> {
        self.orders.iter().flat_map(|o| spots_of(&o.blueprint, o.origin, o.rot)).filter(|(_, s)| !standable(w, *s)).map(|(a, _)| a).collect()
    }
}
