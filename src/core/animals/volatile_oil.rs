//! Volatile Oil (spec 9C). F1.

use super::Settings;
use crate::core::claims::{self, Claim};
use crate::core::permissions::Action;
use crate::core::{Pos, filth};
use std::collections::{HashMap, HashSet, VecDeque};

/// The item's one spelling in code (spec Naming).
pub const VOLATILE_OIL: &str = "foundry_settlements:volatile_oil";

/// Furnace burn ticks of one item. Filled by F1.
pub fn burn_ticks() -> u32 {
    3200
}

/// The blast radius of a stack of `count`; `None` when the rule is off. Filled by F1.
pub fn blast_radius(count: u32, rules: &Settings) -> Option<f32> {
    if !rules.volatile_oil_explodes || !(1..=64).contains(&count) {
        return None;
    }
    Some(1.1 + 2.35 * (((count - 1) as f32) / 63.0).sqrt())
}

/// Where a blast's oil came from: the claim rules ask it before anything burns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Thrown(Option<u128>),
    Stored(Pos),
}

/// Whether the oil may burn `cell`: unclaimed land is free; a claim asks the thrower's right to
/// build there, and stored oil burns only the claim that stored it.
pub fn may_burn(claims: &[Claim], source: Source, cell: Pos, bypass: bool) -> bool {
    let Some(i) = claims::claimed_by(claims, cell) else { return true };
    match source {
        Source::Thrown(Some(player)) => {
            bypass || [Action::PlaceBlocks, Action::BreakBlocks].into_iter().all(|a| claims::may(claims, player, cell, a))
        }
        Source::Thrown(None) => false,
        Source::Stored(at) => claims::claimed_by(claims, at) == Some(i),
    }
}

/// Every column a blast's rays can reach: the square out to `radius`, rounded outward.
pub fn reach_columns(at: [f64; 3], radius: f32) -> Vec<Pos> {
    let r = f64::from(radius);
    let span = |c: f64| (c - r).floor() as i32..=(c + r).floor() as i32;
    let y = at[1].floor() as i32;
    span(at[0]).flat_map(|x| span(at[2]).map(move |z| [x, y, z])).collect()
}

/// What one blast may do. A refused blast keeps its blocks, sets no fire and spills nothing.
#[derive(Debug, PartialEq)]
pub struct BlastPlan {
    pub allowed: bool,
    pub fire: bool,
    pub puddles: Vec<Pos>,
}

pub fn blast_plan(claims: &[Claim], source: Source, at: [f64; 3], radius: f32, bypass: bool, burns: bool) -> BlastPlan {
    let allowed = reach_columns(at, radius).into_iter().all(|c| may_burn(claims, source, c, bypass));
    let fire = allowed && burns;
    BlastPlan { allowed, fire, puddles: if fire { puddle_cells(at, radius) } else { Vec::new() } }
}

/// Whether the world and colony settings let the oil leave fire behind.
pub fn fire_allowed(mob_griefing: bool, fire_radius: i32, fire_spread: bool) -> bool {
    mob_griefing && fire_radius != 0 && fire_spread
}

/// The UUID a saved entity's four-int `Thrower` holds.
pub fn thrower_uuid(ints: &[i32]) -> Option<u128> {
    let [a, b, c, d] = ints else { return None };
    Some([a, b, c, d].iter().fold(0u128, |acc, n| (acc << 32) | u128::from(**n as u32)))
}

#[derive(Default)]
pub struct Fuses {
    active: HashMap<u64, (u64, [f64; 3], f32, Source)>,
    pending: HashSet<u64>,
}

impl Fuses {
    pub fn reserve(&mut self, id: u64, count: u32, rules: &Settings) -> bool {
        blast_radius(count, rules).is_some() && !self.active.contains_key(&id) && self.pending.insert(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finish(&mut self, id: u64, at: [f64; 3], count: u32, now: u64, rules: &Settings, removed: bool, source: Source) -> bool {
        if !self.pending.remove(&id) || !removed { return false; }
        self.ignite(id, at, count, now, rules, source)
    }

    pub fn ignite(&mut self, id: u64, at: [f64; 3], count: u32, now: u64, rules: &Settings, source: Source) -> bool {
        let Some(radius) = blast_radius(count, rules) else { return false };
        if self.active.contains_key(&id) { return false; }
        let delay = 28 + (id.wrapping_mul(0x9e3779b9) ^ now) % 33;
        self.active.insert(id, (now.saturating_add(delay), at, radius, source));
        true
    }

    pub fn due(&mut self, now: u64) -> Vec<([f64; 3], f32, Source)> {
        let mut due = Vec::new();
        self.active.retain(|_, (time, at, radius, source)| {
            if *time <= now { due.push((*at, *radius, *source)); false } else { true }
        });
        due
    }
}

/// Ticks between queuing a puddle and first lighting it.
const LIGHT_AFTER: u64 = 2;
const LIGHT_FOR: u64 = 20;
const PUDDLES_MAX: usize = 256;

/// The floor cells within `radius` of the blast at `at`, at its height.
pub fn puddle_cells(at: [f64; 3], radius: f32) -> Vec<Pos> {
    let r = f64::from(radius);
    let y = at[1].floor() as i32;
    let span = |c: f64| (c - r - 1.0).floor() as i32..=(c + r).ceil() as i32;
    span(at[0])
        .flat_map(|x| span(at[2]).map(move |z| [x, y, z]))
        .filter(|c| (f64::from(c[0]) + 0.5 - at[0]).hypot(f64::from(c[2]) + 0.5 - at[2]) <= r)
        .collect()
}

/// Only a fuel puddle may be lit: lighting any other filth would set its neighbours alight.
pub fn is_fuel_puddle(filth: Option<(filth::Kind, u8)>) -> bool {
    matches!(filth, Some((filth::Kind::Fuel, _)))
}

/// Fuel puddles waiting to be written and lit.
#[derive(Default)]
pub struct Puddles {
    waiting: Vec<(Pos, u64)>,
}

impl Puddles {
    pub fn add(&mut self, cell: Pos, now: u64) {
        if self.waiting.len() < PUDDLES_MAX && !self.waiting.iter().any(|w| w.0 == cell) {
            self.waiting.push((cell, now));
        }
    }

    /// Asks `light` for every due puddle and drops those lit or too old.
    pub fn step(&mut self, now: u64, mut light: impl FnMut(Pos) -> bool) {
        self.waiting.retain(|&(cell, queued)| {
            let age = now.saturating_sub(queued);
            age < LIGHT_AFTER || (!light(cell) && age < LIGHT_FOR)
        });
    }
}

#[derive(Default)]
pub struct OilItems {
    queued: HashSet<u32>,
    waiting: VecDeque<u32>,
    tracked: HashSet<u32>,
}

impl OilItems {
    pub fn joined(&mut self, id: u32) {
        if !self.tracked.contains(&id) && self.queued.insert(id) { self.waiting.push_back(id); }
    }

    pub fn classify_batch(&mut self, limit: usize) -> Vec<u32> {
        let mut batch = Vec::new();
        for _ in 0..limit {
            let Some(id) = self.waiting.pop_front() else { break };
            self.queued.remove(&id);
            batch.push(id);
        }
        batch
    }

    pub fn classified(&mut self, id: u32, oil: bool) {
        if oil { self.tracked.insert(id); } else { self.tracked.remove(&id); }
    }

    pub fn left(&mut self, id: u32) {
        self.tracked.remove(&id);
        if self.queued.remove(&id) { self.waiting.retain(|n| *n != id); }
    }

    pub fn tracked(&self) -> Vec<u32> { self.tracked.iter().copied().collect() }
}
