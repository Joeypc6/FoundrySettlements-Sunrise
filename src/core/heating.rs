//! TS1-temperature: the fireplace fuel ledger and the placed-ice cooler list (pure).

use super::temperature::{Source, FIREPLACE_TARGET_C};
use super::Pos;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ticks a fireplace burns per coal/charcoal.
pub const COAL_TICKS: u64 = 12_000;
/// Ticks a fireplace burns per log/plank.
pub const WOOD_TICKS: u64 = 6_000;
/// A furnace heats a room this long after its last job.
pub const ACTIVE_TICKS: u64 = 200;

/// Burn ticks one fuel item gives, if it is a fireplace fuel.
pub fn fuel_ticks(item: &str) -> Option<u64> {
    if item == super::animals::volatile_oil::VOLATILE_OIL { return Some(24_000); }
    let s = item.rsplit(':').next().unwrap_or(item);
    match s {
        "coal" | "charcoal" => Some(COAL_TICKS),
        _ if s.ends_with("_planks") || s.ends_with("_log") || s.ends_with("_wood") => Some(WOOD_TICKS),
        _ => None,
    }
}

/// How long a placed cooler lasts: ice 2.5 days, packed ice 5 days [wiki passive cooler], blue ice 10.
pub fn cooler_life(s: Source) -> u64 {
    match s {
        Source::Ice => 60_000,
        Source::PackedIce => 120_000,
        _ => 240_000,
    }
}

/// "Burning: 3 h of fuel left" (1000 ticks = 1 hour).
pub fn fuel_line(ticks: u64) -> String {
    if ticks == 0 {
        "Out of fuel".into()
    } else {
        format!("Burning: {} h of fuel left", ticks.div_ceil(1000))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Heating {
    /// Placed ice: where, what, tick first seen.
    #[serde(default)]
    pub coolers: Vec<(Pos, Source2, u64)>,
    /// Fireplace fuel left, in ticks.
    #[serde(default)]
    pub fuel: BTreeMap<String, u64>,
    /// Ice blocks to turn to air (the engine drains this).
    #[serde(default, skip)]
    pub melted: Vec<Pos>,
    /// Furnace position -> tick of its last job.
    #[serde(default, skip)]
    pub active: BTreeMap<String, u64>,
}

/// Serialisable stand-in for the cooler kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source2 {
    Ice,
    PackedIce,
    BlueIce,
}

impl Source2 {
    pub fn source(self) -> Source {
        match self {
            Source2::Ice => Source::Ice,
            Source2::PackedIce => Source::PackedIce,
            Source2::BlueIce => Source::BlueIce,
        }
    }
}

fn key(p: Pos) -> String {
    format!("{},{},{}", p[0], p[1], p[2])
}

fn unkey(k: &str) -> Option<Pos> {
    let mut it = k.split(',').map(|n| n.parse::<i32>().ok());
    Some([it.next()??, it.next()??, it.next()??])
}

impl Heating {
    /// Notes a placed cooler the first time it is seen.
    pub fn see_cooler(&mut self, p: Pos, s: Source, now: u64) {
        let k = match s {
            Source::Ice => Source2::Ice,
            Source::PackedIce => Source2::PackedIce,
            Source::BlueIce => Source2::BlueIce,
            _ => return,
        };
        if !self.coolers.iter().any(|c| c.0 == p) {
            self.coolers.push((p, k, now));
        }
    }

    /// Removes coolers past their life and queues them to melt; returns how many melted.
    pub fn expire_coolers(&mut self, now: u64) -> usize {
        let mut gone = Vec::new();
        self.coolers.retain(|(p, k, born)| {
            let dead = now >= born + cooler_life(k.source());
            if dead {
                gone.push(*p);
            }
            !dead
        });
        let n = gone.len();
        self.melted.extend(gone);
        n
    }

    /// Forgets a cooler whose block is gone (broken by the player).
    pub fn forget_cooler(&mut self, p: Pos) {
        self.coolers.retain(|c| c.0 != p);
    }

    pub fn add_fuel(&mut self, p: Pos, item: &str, n: u32) -> bool {
        let Some(t) = fuel_ticks(item) else { return false };
        *self.fuel.entry(key(p)).or_default() += t * n as u64;
        true
    }

    pub fn fuel_left(&self, p: Pos) -> u64 {
        self.fuel.get(&key(p)).copied().unwrap_or(0)
    }

    /// One pass of `dt` ticks at room temperature `t`: burns fuel while the room is below the
    /// thermostat; whether it burned.
    pub fn burn(&mut self, p: Pos, t: f32, dt: u64) -> bool {
        let left = self.fuel_left(p);
        if left == 0 || t >= FIREPLACE_TARGET_C {
            return false;
        }
        self.fuel.insert(key(p), left.saturating_sub(dt));
        true
    }

    /// A furnace did a job at `p`.
    pub fn note_activity(&mut self, p: Pos, now: u64) {
        self.active.insert(key(p), now);
    }

    /// Whether the source at `p` heats/cools now: campfires always (lit assumed), furnaces for
    /// [`ACTIVE_TICKS`] after a job, fireplaces while fuelled, ice always.
    pub fn is_on(&self, p: Pos, s: Source, now: u64) -> bool {
        match s {
            Source::Campfire | Source::Hive | Source::Ice | Source::PackedIce | Source::BlueIce => true,
            Source::Furnace => self.active.get(&key(p)).is_some_and(|t| now < t + ACTIVE_TICKS),
            Source::Fireplace => self.fuel_left(p) > 0,
            Source::Door => false,
        }
    }
}

/// Fuel the camp feeds a fireplace, best first.
pub const REFILL_FUELS: [&str; 5] = ["minecraft:coal", "minecraft:charcoal", "minecraft:oak_log", "minecraft:oak_planks", super::animals::volatile_oil::VOLATILE_OIL];
/// A fireplace with less than this left (ticks) is topped up.
pub const REFILL_BELOW: u64 = 6_000;
/// Refuel jobs on the board at once.
const REFILLS: usize = 4;

/// Every fireplace the camps' ledgers know and whether it is lit: it is while any camp has fuel in it.
/// The engine writes this to the block's `lit` property, which its light follows.
pub fn lit_fireplaces<'a>(ledgers: impl Iterator<Item = &'a Heating>) -> BTreeMap<Pos, bool> {
    let mut lit = BTreeMap::new();
    for ledger in ledgers {
        for (k, &left) in &ledger.fuel {
            if let Some(p) = unkey(k) {
                *lit.entry(p).or_insert(false) |= left > 0;
            }
        }
    }
    lit
}

impl super::camp::Camp {
    /// The fireplaces in the camp's rooms that are running low, while the camp has fuel in stock.
    pub(crate) fn plan_heating(&self, w: &dyn super::World, board: &mut Vec<super::jobs::Job>) {
        use super::jobs::{Detail, Job, JobKey};
        let Some(fuel) = REFILL_FUELS.iter().find(|f| self.stock(w, f) > 0) else { return };
        let mut seen: Vec<Pos> = Vec::new();
        for room in &self.rt.rooms.rooms {
            for &(pos, src) in &room.thermal.sources {
                if src == Source::Fireplace && !seen.contains(&pos) {
                    seen.push(pos);
                }
            }
        }
        seen.retain(|p| self.heating.fuel_left(*p) < REFILL_BELOW);
        seen.sort_by_key(|p| (super::manhattan(*p, self.center), *p));
        for pos in seen.into_iter().take(REFILLS) {
            board.push(Job { key: JobKey::Refuel { pos }, at: pos, urgent: false, detail: Detail::Refuel { fuel: (*fuel).to_owned() } });
        }
    }

    /// A player feeds the fireplace at `pos` one `item`. Its building is rescanned at once: a fireplace
    /// set by a command raised no place event, so no room may know of it yet.
    pub(crate) fn feed_fireplace(&mut self, pos: Pos, item: &str) -> bool {
        self.rt.rooms.touch(pos, 0);
        self.heating.add_fuel(pos, item, 1)
    }

    /// Fetch one fuel item, walk to the fireplace, feed it.
    pub(crate) fn stage_refuel(&self, pos: Pos, fuel: &str, w: &dyn super::World, cargo: &super::Counts, stages: &mut Vec<super::jobs::Stage>, reserved: &mut Vec<(Pos, String, u32)>) -> Result<(), super::Reason> {
        use super::jobs::{Action, Stage};
        self.fetch(w, fuel, 1, pos, cargo, stages, reserved)?;
        stages.push(Stage::timed(pos, Action::Refuel { pos, item: fuel.to_owned() }, 10));
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/heating_tests.rs"]
mod tests;
