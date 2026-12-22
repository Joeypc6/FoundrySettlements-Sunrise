//! EV7: the lightning storm and the drought.

use super::camp::Camp;
use super::fire::{Cause, PROJECTILE_SIZE};
use super::recreation::roll;
use super::{Pos, World};
use serde::{Deserialize, Serialize};

pub const STORM_TICKS: u64 = 2_000;
pub const DROUGHT_TICKS: u64 = 14 * 24_000;
pub const STORM_RADIUS: u32 = 24;
pub const MAX_STORM_RADIUS: u32 = 64;
const STRIKE_GAP: u64 = 60;
const STRIKE_JITTER: u64 = 120;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StormEffect {
    pub id: String,
    pub pos: Pos,
    pub radius: u32,
    pub until: u64,
    pub next: u64,
    pub seed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DroughtEffect {
    pub id: String,
    pub until: u64,
}

/// The column of the next strike, inside the storm's circle.
pub fn strike_column(center: Pos, radius: u32, seed: u64) -> [i32; 2] {
    let r = i64::from(radius);
    let width = (2 * r + 1) as u64;
    let mut s = roll(seed);
    for _ in 0..8 {
        let dx = (s % width) as i64 - r;
        let dz = ((s >> 32) % width) as i64 - r;
        if dx * dx + dz * dz <= r * r {
            return [center[0] + dx as i32, center[2] + dz as i32];
        }
        s = roll(s);
    }
    [center[0], center[2]]
}

/// Growth multiplier in a drought; `moisture` is None for crops that don't stand on farmland.
pub fn drought_growth_factor(drought: bool, moisture: Option<u8>) -> f32 {
    if drought && moisture == Some(0) {
        0.5
    } else {
        1.0
    }
}

impl Camp {
    pub fn event_drought(&self, now: u64) -> bool {
        self.trade.events.droughts.iter().any(|d| d.until > now)
    }

    pub(crate) fn weather_events_step(&mut self, w: &mut dyn World, now: u64) {
        self.trade.events.droughts.retain(|d| d.until > now);
        self.trade.events.storms.retain(|s| s.until > now);
        if let Some(until) = self.trade.events.droughts.iter().map(|d| d.until).max() {
            let left = (until - now).min(i32::MAX as u64) as i32;
            let _ = w.event_set_weather(left, 0, false, false);
        }
        let mut struck = Vec::new();
        for storm in &mut self.trade.events.storms {
            if now < storm.next {
                continue;
            }
            storm.seed = roll(storm.seed);
            storm.next = now + STRIKE_GAP + storm.seed % STRIKE_JITTER;
            let [x, z] = strike_column(storm.pos, storm.radius, storm.seed);
            struck.extend(w.event_lightning(x, z));
        }
        for pos in struck {
            self.ignite_at(w, pos, PROJECTILE_SIZE, Cause::Lightning);
        }
    }
}
