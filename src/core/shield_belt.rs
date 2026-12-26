//! GEAR1 (#893): the ward of a Ward Belt, its energy worked out from one saved stamp (pure: no world, no camp).
//!
//! The ward eats shots and blasts until its energy is gone; the shot that empties it is still stopped. It then
//! stays down for [`DOWNTIME`] and comes back weak. Blows pass through, and a surge of current breaks it at once.

use super::Hit;
use super::garments::Quality;
use serde::{Deserialize, Serialize};

/// Damage a normal belt's full ward stops.
pub const CAPACITY: f32 = 20.0;
/// Energy a normal belt regains a tick.
pub const RECHARGE: f32 = 0.025;
/// Ticks without a hit before the ward recharges.
pub const REST: u64 = 100;
/// Ticks a broken ward stays down.
pub const DOWNTIME: u64 = 600;
/// The share of its capacity a ward starts from when it comes up.
const START: f32 = 0.2;
pub const SURGE: &str = "foundry_settlements:static_surge";

/// Whether a ward stops this damage: shots, and blasts such as a rocket's.
pub fn stops(source: &str) -> bool {
    super::shield::is_projectile(source) || matches!(super::short(source), "fireworks" | "explosion" | "player_explosion")
}

/// Whether this damage breaks a ward at once.
pub fn is_surge(source: &str) -> bool {
    source == SURGE || super::short(source) == "lightning_bolt"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Passed,
    Absorbed,
    /// The ward stopped the shot and broke of it.
    Broke,
    /// The ward broke and the damage goes on to the wearer.
    Shorted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ward {
    /// What it held at `since`.
    pub energy: f32,
    /// When it recharges from; before that a broken ward is down.
    pub since: u64,
    pub broken: bool,
}

impl Ward {
    /// The ward of a belt just put on.
    pub fn fresh(quality: Quality, now: u64) -> Ward {
        Ward { energy: capacity(quality) * START, since: now, broken: false }
    }

    pub fn level(&self, quality: Quality, now: u64) -> f32 {
        if now < self.since {
            return if self.broken { 0.0 } else { self.energy };
        }
        (self.energy + RECHARGE * quality.factor() * (now - self.since) as f32).min(capacity(quality))
    }

    pub fn is_up(&self, quality: Quality, now: u64) -> bool {
        self.level(quality, now) > 0.0
    }

    pub fn take(&mut self, quality: Quality, hit: &Hit, now: u64) -> Outcome {
        if is_surge(&hit.source) {
            self.shatter(quality, now);
            return Outcome::Shorted;
        }
        let level = self.level(quality, now);
        if level <= 0.0 || !stops(&hit.source) {
            return Outcome::Passed;
        }
        let left = level - hit.raw.max(hit.fin).max(0.0);
        if left > 0.0 {
            *self = Ward { energy: left, since: now + REST, broken: false };
            return Outcome::Absorbed;
        }
        self.shatter(quality, now);
        Outcome::Broke
    }

    fn shatter(&mut self, quality: Quality, now: u64) {
        *self = Ward { energy: capacity(quality) * START, since: now + DOWNTIME, broken: true };
    }
}

pub fn capacity(quality: Quality) -> f32 {
    CAPACITY * quality.factor()
}

#[cfg(test)]
mod gear_ward_tests {
    use super::*;

    fn hit(source: &str, raw: f32) -> Hit {
        Hit { raw, fin: raw, source: source.into(), weapon: None, attacker: None, part: None, ray: None, aim: None, from: None, height: None, struck_as: None }
    }

    fn full(quality: Quality) -> Ward {
        Ward { energy: capacity(quality), since: 0, broken: false }
    }

    #[test]
    fn it_stops_shots_until_it_is_empty() {
        let q = Quality::Normal;
        let mut w = full(q);
        for _ in 0..3 {
            assert_eq!(w.take(q, &hit("minecraft:arrow", 6.0), 1_000), Outcome::Absorbed);
        }
        assert_eq!(w.level(q, 1_000), 2.0);
        assert_eq!(w.take(q, &hit("minecraft:arrow", 6.0), 1_000), Outcome::Broke);
        assert_eq!(w.take(q, &hit("minecraft:arrow", 6.0), 1_001), Outcome::Passed);
    }

    #[test]
    fn blows_pass_and_cost_nothing() {
        let q = Quality::Normal;
        let mut w = full(q);
        for source in ["minecraft:mob_attack", "minecraft:player_attack", "minecraft:fall"] {
            assert_eq!(w.take(q, &hit(source, 9.0), 50), Outcome::Passed);
        }
        assert_eq!(w, full(q));
    }

    #[test]
    fn a_surge_breaks_it_at_once() {
        let q = Quality::Legendary;
        for source in [SURGE, "minecraft:lightning_bolt"] {
            let mut w = full(q);
            assert_eq!(w.take(q, &hit(source, 0.5), 50), Outcome::Shorted);
            assert!(!w.is_up(q, 50 + DOWNTIME - 1) && w.is_up(q, 50 + DOWNTIME));
        }
    }

    #[test]
    fn it_recharges_out_of_fire_and_comes_back_weak() {
        let q = Quality::Normal;
        let mut w = full(q);
        w.take(q, &hit("minecraft:arrow", 10.0), 0);
        assert_eq!(w.level(q, REST), 10.0);
        assert_eq!(w.level(q, REST + 200), 15.0);
        assert_eq!(w.level(q, REST + 100_000), CAPACITY);
        w.take(q, &hit("minecraft:arrow", 99.0), REST);
        assert_eq!(w.level(q, REST + DOWNTIME - 1), 0.0);
        assert_eq!(w.level(q, REST + DOWNTIME), CAPACITY * START);
    }

    #[test]
    fn quality_scales_capacity_and_recharge() {
        let (bad, good) = (Quality::Awful, Quality::Legendary);
        assert!(capacity(bad) < capacity(Quality::Normal) && capacity(Quality::Normal) < capacity(good));
        let gain = |q| Ward::fresh(q, 0).level(q, 100) - Ward::fresh(q, 0).level(q, 0);
        assert!(gain(bad) < gain(good));
    }
}
