use crate::core::World;
use crate::core::animals::mobrules::{Behaviour, MobRule};
use crate::core::camp::Camp;
use crate::core::mobs::traits::{event_spawn_allowed, kind_behaviour};
use crate::core::thoughts::DAY;

pub const MAX_PHANTOMS: usize = 4;
pub const SPAWN_INTERVAL: u64 = 1200;
pub const WARD_RADIUS: f64 = 16.0;
pub const SPAWN_HEIGHT: f64 = 20.0;

pub(crate) fn tick(camp: &mut Camp, _w: &mut dyn World, now: u64) {
    let enabled = camp.rt.rules.sleepless_phantoms;
    let after_days = camp.rt.rules.phantom_after_days;
    for c in &mut camp.colonists {
        if c.last_slept == 0 || c.asleep {
            c.last_slept = now;
        } else if enabled && is_sleepless(c.last_slept, now, after_days) {
            c.thoughts.add(&super::SLEEPLESS, now, &c.traits);
        }
    }
}

pub fn is_sleepless(last_slept: u64, now: u64, after_days: i32) -> bool {
    if last_slept == 0 {
        return false;
    }
    let threshold = (after_days.max(1) as u64).saturating_mul(DAY);
    now.saturating_sub(last_slept) >= threshold
}

pub fn may_spawn(sleepless: bool, night: bool, open_sky: bool, warded: bool, alive: usize) -> bool {
    sleepless && night && open_sky && !warded && alive < MAX_PHANTOMS
}

pub fn phantom_allowed(data: Option<&MobRule>, saved: Option<&MobRule>) -> bool {
    event_spawn_allowed(data, saved) && kind_behaviour(data, saved) != Behaviour::Harmless
}

pub fn is_night_time(day_time: u64) -> bool {
    (13_000..23_000).contains(&(day_time % DAY))
}

pub fn should_discard(night: bool, target_asleep: bool, target_alive: bool) -> bool {
    !night || target_asleep || !target_alive
}

pub fn spawn_roll(camp_owner: u128, colonist_id: u32, now: u64) -> Option<u8> {
    let mut x = (camp_owner as u64)
        ^ ((camp_owner >> 64) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (colonist_id as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9)
        ^ now.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    if x % 100 < 25 {
        Some(1 + ((x >> 8) % 2) as u8)
    } else {
        None
    }
}
