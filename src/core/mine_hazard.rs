//! #515: a marked mine stops short of water, lava and caves, and says where.

use super::camp::{Zone, ZoneKind};
use serde::{Deserialize, Serialize};
use super::{BlockView, Line, Pos, World};
use crate::line;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Hazard {
    Water,
    Lava,
    Cave,
}

fn inside(z: &Zone, p: Pos) -> bool {
    (0..3).all(|i| p[i] >= z.min[i] && p[i] <= z.max[i])
}

/// The first water, lava or cave that digging `p` would open, and its cell.
pub fn opened_by(zones: &[Zone], z: &Zone, p: Pos, w: &dyn World) -> Option<(Hazard, Pos)> {
    [
        [0, 0, 0],
        [1, 0, 0],
        [-1, 0, 0],
        [0, 0, 1],
        [0, 0, -1],
        [0, 1, 0],
        [0, -1, 0],
    ]
    .iter()
    .find_map(|d| {
        let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
        if w.is_water(q) {
            return Some((Hazard::Water, q));
        }
        if w.block_id(q).as_deref() == Some("minecraft:lava") {
            return Some((Hazard::Lava, q));
        }
        // Covered air below the zone's top and outside every mine: open air at the surface is not a cave.
        let cave = q[1] < z.max[1]
            && !zones
                .iter()
                .any(|m| m.kind == ZoneKind::Mine && inside(m, q))
            && w.block(q) == BlockView::Air
            && w.sky_over(q) == Some(false);
        cave.then_some((Hazard::Cave, q))
    })
}

pub fn notice(hazard: Hazard, at: Pos) -> Line {
    let [x, y, z] = at;
    match hazard {
        Hazard::Water => line!(
            "message.foundry_settlements.mine_stopped_water",
            "The miners stopped at water (%s %s %s)",
            x,
            y,
            z
        ),
        Hazard::Lava => line!(
            "message.foundry_settlements.mine_stopped_lava",
            "The miners stopped at lava (%s %s %s)",
            x,
            y,
            z
        ),
        Hazard::Cave => line!(
            "message.foundry_settlements.mine_stopped_cave",
            "The miners stopped at a cave (%s %s %s)",
            x,
            y,
            z
        ),
    }
}
