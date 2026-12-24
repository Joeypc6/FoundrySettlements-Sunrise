//! Bare wires that carried power lately: what shocks (#148) and what colonists walk around.

use std::collections::BTreeMap;

use super::power::{CableSpec, PowerGrid, PowerNode, shock_damage};
use super::rules::Rules;
use super::{Pos, Vec3};

/// Machines draw in bursts, so a wire stays live this long after its last packet.
pub const HOLD_TICKS: u64 = 200;

/// Position to volts and the tick the charge is forgotten.
#[derive(Clone, Debug, Default)]
pub struct LiveWires {
    wires: BTreeMap<Pos, (u32, u64)>,
}

/// Whether blocks `id` are a cable without insulation.
pub fn is_bare_wire(id: &str) -> bool {
    CableSpec::from_block_id(id).is_some_and(|spec| spec.can_shock())
}

fn still_bare(grid: &PowerGrid, p: Pos) -> bool {
    matches!(grid.node(p), Some(PowerNode::Cable { spec, .. }) if spec.can_shock())
        && grid.is_pos_loaded(p)
}

impl LiveWires {
    pub const fn new() -> Self {
        Self {
            wires: BTreeMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.wires.is_empty()
    }

    pub fn contains(&self, p: Pos) -> bool {
        self.wires.contains_key(&p)
    }

    /// Takes this tick's powered bare wires and drops cold, cut or burnt ones; true when the set of cells changed.
    pub fn update(&mut self, grid: &PowerGrid, rules: &Rules, now: u64) -> bool {
        if !rules.power_enabled || !rules.power_shock_damage {
            return self.clear();
        }
        let before = self.wires.len();
        self.wires
            .retain(|p, (_, until)| now < *until && still_bare(grid, *p));
        let mut changed = self.wires.len() != before;
        for (p, volts) in grid.energized_bare_wires(rules) {
            changed |= self.wires.insert(p, (volts, now + HOLD_TICKS)).is_none();
        }
        changed
    }

    /// Every wire goes cold; true when one was live.
    pub fn clear(&mut self) -> bool {
        let had = !self.wires.is_empty();
        self.wires.clear();
        had
    }

    /// The damage a body with its feet at `at` takes from a wire in that cell or the one below.
    pub fn shock_for(&self, at: Vec3) -> Option<f32> {
        let feet = at.map(|n| n.floor() as i32);
        let volts = [feet, [feet[0], feet[1] - 1, feet[2]]]
            .iter()
            .filter_map(|p| self.wires.get(p))
            .map(|w| w.0)
            .max()?;
        Some(shock_damage(volts)).filter(|d| *d > 0.0)
    }

    /// One box per chunk column that holds live wires, wide enough for any body touching one.
    pub fn areas(&self) -> Vec<([f64; 3], [f64; 3])> {
        let mut chunks: BTreeMap<[i32; 2], (Pos, Pos)> = BTreeMap::new();
        for &p in self.wires.keys() {
            let (lo, hi) = chunks.entry([p[0] >> 4, p[2] >> 4]).or_insert((p, p));
            for axis in 0..3 {
                lo[axis] = lo[axis].min(p[axis]);
                hi[axis] = hi[axis].max(p[axis]);
            }
        }
        chunks
            .into_values()
            .map(|(lo, hi)| {
                (
                    lo.map(f64::from),
                    [
                        f64::from(hi[0]) + 1.0,
                        f64::from(hi[1]) + 2.0,
                        f64::from(hi[2]) + 1.0,
                    ],
                )
            })
            .collect()
    }
}
