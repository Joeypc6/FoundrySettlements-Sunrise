//! Volatile Oil (spec 9C). F1.

use super::Settings;
use std::collections::HashMap;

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

#[derive(Default)]
pub struct Fuses {
    active: HashMap<u64, (u64, [f64; 3], f32)>,
}

impl Fuses {
    pub fn consume_and_ignite(&mut self, id: u64, at: [f64; 3], count: u32, now: u64, rules: &Settings, consume: impl FnOnce() -> bool) -> bool {
        if self.active.contains_key(&id) || blast_radius(count, rules).is_none() || !consume() { return false; }
        self.ignite(id, at, count, now, rules)
    }

    pub fn ignite(&mut self, id: u64, at: [f64; 3], count: u32, now: u64, rules: &Settings) -> bool {
        let Some(radius) = blast_radius(count, rules) else { return false };
        if self.active.contains_key(&id) { return false; }
        let delay = 28 + (id.wrapping_mul(0x9e3779b9) ^ now) % 33;
        self.active.insert(id, (now.saturating_add(delay), at, radius));
        true
    }

    pub fn due(&mut self, now: u64) -> Vec<([f64; 3], f32)> {
        let mut due = Vec::new();
        self.active.retain(|_, (time, at, radius)| {
            if *time <= now { due.push((*at, *radius)); false } else { true }
        });
        due
    }
}
