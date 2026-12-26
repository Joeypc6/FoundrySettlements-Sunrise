//! Hydroponics: which powered basins and sun lamps feed crops, and when a dry basin's crop wilts.

use super::Pos;
use super::crops;
use super::power::{PowerGrid, PowerNode};
use super::power_machines::ConsumerKind;
use std::collections::HashSet;

/// How much faster than on moist farmland a crop grows in a powered basin with sun.
pub const BASIN_SPEED: f32 = 2.8;
/// The share of that speed left without sun or a sun lamp.
pub const DIM_SHARE: f32 = 0.3;
/// Steps a sun lamp reaches; its light still lets crops grow there.
pub const LAMP_REACH: u32 = 6;
/// Crops under a running sun lamp are at least this warm.
pub const LAMP_C: f32 = 18.0;
/// How long a crop stands in a basin without power before the first ones wilt (15 minutes).
pub const DRY_TICKS: u32 = 18_000;
/// The last ones wilt this much later.
const WILT_SPREAD: u32 = 6_000;

/// When the crop of the basin at `pos` wilts: not all of them at once.
pub fn wilts_after(pos: Pos) -> u32 {
    DRY_TICKS + (crops::roll_at(pos, 7) * WILT_SPREAD as f32) as u32
}

/// The running basins and sun lamps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Greenhouse {
    pub basins: HashSet<Pos>,
    pub lamps: Vec<Pos>,
    /// At night the lamps only glow.
    pub night: bool,
}

impl Greenhouse {
    pub fn of(grid: &PowerGrid) -> Greenhouse {
        Greenhouse {
            basins: grid.powered_consumers(ConsumerKind::HydroponicBasin).into_iter().collect(),
            lamps: grid.powered_consumers(ConsumerKind::SunLamp),
            night: grid.is_night(),
        }
    }

    /// Whether a running sun lamp keeps the crop at `pos` warm.
    pub fn warms(&self, pos: Pos) -> bool {
        self.lamps.iter().any(|l| super::manhattan(*l, pos) <= LAMP_REACH)
    }

    /// Whether the crop at `pos` stands in a sun lamp's daylight.
    pub fn shines_on(&self, pos: Pos) -> bool {
        !self.night && self.warms(pos)
    }

    /// The growth speed of the basin at `basin`; `sunny` is whether the sun reaches its crop.
    pub fn basin_speed(&self, basin: Pos, sunny: bool) -> f32 {
        if !self.basins.contains(&basin) {
            0.0
        } else if sunny || self.shines_on([basin[0], basin[1] + 1, basin[2]]) {
            BASIN_SPEED
        } else {
            BASIN_SPEED * DIM_SHARE
        }
    }
}

impl PowerGrid {
    /// Every basin that has gone without power, and whether its crop wilts now.
    pub fn dry_basins(&self) -> Vec<(Pos, bool)> {
        self.nodes()
            .filter_map(|(&pos, node)| match node {
                PowerNode::Consumer(c) if c.kind == ConsumerKind::HydroponicBasin && c.dry_ticks > 0 && self.ticks(pos) => Some((pos, c.dry_ticks >= wilts_after(pos))),
                _ => None,
            })
            .collect()
    }

    /// Nothing stands in the basin (any more): the wait starts over.
    pub fn refresh_basin(&mut self, pos: Pos) {
        if let Some(PowerNode::Consumer(c)) = self.node_mut(pos) {
            c.dry_ticks = 0;
        }
    }
}
