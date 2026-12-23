use super::blueprint::{self, Blueprint, MOD_BLOCKS};
use super::camp::Camp;
use super::{BlockView, Pos, World};
use serde::{Deserialize, Serialize};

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

/// The (station, spot) pair of a hand-placed station: the cell its front faces, else the top of the station itself.
pub fn hand_spot(at: Pos, facing: Option<&str>) -> (Pos, Pos) {
    let step = facing.map_or([0, 0, 0], super::props::facing_step);
    let step = if step == [0, 0, 0] { [0, 1, 0] } else { step };
    (at, [at[0] + step[0], at[1] + step[1], at[2] + step[2]])
}

pub const COLOR: u32 = 0xFFFF_70C0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkArea {
    pub spot: Pos,
    pub station: String,
}

/// The areas of the candidates whose station block stands in the world.
pub fn placed_areas(candidates: &[(Pos, Pos)], block_at: impl Fn(Pos) -> Option<String>) -> Vec<WorkArea> {
    candidates
        .iter()
        .filter_map(|&(at, spot)| block_at(at).filter(|id| is_station(id)).map(|station| WorkArea { spot, station }))
        .collect()
}

impl Camp {
    /// Every (station, work spot) pair of the orders, one per station position.
    pub fn spot_candidates(&self) -> Vec<(Pos, Pos)> {
        let mut seen = std::collections::HashSet::new();
        self.orders.iter().rev().flat_map(|o| spots_of(&o.blueprint, o.origin, o.rot)).filter(|(at, _)| seen.insert(*at)).collect()
    }

    /// Station blocks the camp's scan found that no order built.
    pub fn hand_stations(&self) -> Vec<Pos> {
        let rt = &self.rt;
        let mut found: Vec<Pos> = [&rt.stations, &rt.smelters, &rt.tables, &rt.desks, &rt.sculpt_tables, &rt.benches, &rt.butcher_tables]
            .into_iter()
            .flatten()
            .copied()
            .chain(rt.production.iter().map(|p| p.0))
            .collect();
        found.sort_unstable();
        found.dedup();
        let ordered: std::collections::HashSet<Pos> = self.orders.iter().flat_map(|o| (0..o.blueprint.parts.len()).map(move |k| o.part_pos(k))).collect();
        found.retain(|p| !ordered.contains(p));
        found
    }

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
