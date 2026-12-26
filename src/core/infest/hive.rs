//! I2: hive clocks, dormancy, spread and jelly production (specs/INFESTATION.md 3).

use super::{Hive, Settings};
use crate::core::Pos;
use crate::core::body::Rng;
use crate::core::timing::Shift;

pub const INSECT_TICKS: u64 = 6_000;
pub const SPREAD_TICKS: u64 = 48_000;
/// A spread that found no eligible cell tries again after this.
pub const SPREAD_RETRY_TICKS: u64 = 1_200;
pub const SPREAD_RADIUS: i32 = 10;
pub const JELLY_MIN_TICKS: u64 = 10_400;
pub const JELLY_MAX_TICKS: u64 = 12_000;
pub const JELLY_DROP: u32 = 20;
/// No more jelly while this much lies next to the hive.
pub const JELLY_CROWD: u32 = 40;
pub const INSECTS_PER_HIVE: usize = 2;
/// The longest life `item_expire` can give a dropped item: two jelly drops pile up within it.
pub const JELLY_LIFE_TICKS: i32 = 32_766;
pub const DORMANT_TEMP_C: f32 = -17.0;
pub const HEAT_TARGET_C: f32 = 38.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HiveStep {
    pub spawn_insect: bool,
    pub spread: bool,
    pub drop_jelly: u32,
}

fn jelly_interval(now: u64, outbreak: u32) -> u64 {
    let seed = now ^ u64::from(outbreak).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    JELLY_MIN_TICKS + Rng::new(seed).next_u64() % (JELLY_MAX_TICKS - JELLY_MIN_TICKS + 1)
}

/// `held`: whose ground it stands on, as in [`Hive::held`].
pub fn new_hive(now: u64, outbreak: u32, held: (u32, u64)) -> Hive {
    let mut hive = Hive { born: now, outbreak, held: Some(held), ..Hive::default() };
    schedule(&mut hive, now);
    hive
}

/// A clock of 0 has never been set (a `/setblock` hive or a save from before the clocks).
pub fn schedule(hive: &mut Hive, now: u64) {
    if hive.born == 0 {
        hive.born = now;
    }
    if hive.next_insect == 0 {
        hive.next_insect = now + INSECT_TICKS;
    }
    if hive.next_spread == 0 {
        hive.next_spread = now + SPREAD_TICKS;
    }
    if hive.next_jelly == 0 {
        hive.next_jelly = now + jelly_interval(now, hive.outbreak);
    }
}

pub fn is_dormant(temp_c: f32) -> bool {
    temp_c.is_nan() || temp_c <= DORMANT_TEMP_C
}

/// Whether the hive acts at all; only then are its counts worth gathering.
pub fn is_awake(temp_c: f32, rules: &Settings) -> bool {
    rules.enabled && !is_dormant(temp_c)
}

/// Extra life for a dropped item whose lifespan ran out.
pub fn jelly_extra_life(is_jelly: bool, beside_hive: bool) -> i32 {
    if is_jelly && beside_hive { JELLY_LIFE_TICKS } else { 0 }
}

pub fn due(clock: u64, now: u64) -> bool {
    clock != 0 && now >= clock
}

/// At most one action of each kind, however long the hive slept unloaded. The counts only matter when their clock is due.
#[allow(clippy::too_many_arguments)]
pub fn step(
    hive: &mut Hive,
    now: u64,
    temp_c: f32,
    hive_insects: usize,
    outbreak_insects: usize,
    total_hives: usize,
    nearby_jelly: u32,
    rules: &Settings,
) -> HiveStep {
    let mut out = HiveStep::default();
    if !rules.enabled {
        return out;
    }
    schedule(hive, now);
    if is_dormant(temp_c) {
        return out;
    }
    if due(hive.next_insect, now) {
        hive.next_insect = now + INSECT_TICKS;
        out.spawn_insect = hive_insects < INSECTS_PER_HIVE && outbreak_insects < rules.insect_cap.max(0) as usize;
    }
    if due(hive.next_spread, now) {
        hive.next_spread = now + SPREAD_TICKS;
        out.spread = rules.spread && total_hives < rules.max_hives.max(0) as usize;
    }
    if due(hive.next_jelly, now) {
        hive.next_jelly = now + jelly_interval(now, hive.outbreak);
        out.drop_jelly = if nearby_jelly < JELLY_CROWD { JELLY_DROP } else { 0 };
    }
    out
}

/// Whether `pos` is not among the 26 cells around any hive.
pub fn spread_clear(pos: Pos, others: &[Pos]) -> bool {
    others.iter().all(|q| (0..3).any(|i| pos[i].abs_diff(q[i]) > 1))
}

/// Moves the clocks past the time the settlement it stands on stood still since the hive was last looked at,
/// loaded or not. A hive on ground that changed hands only takes the new owner's count.
pub fn thaw(hive: &mut Hive, held: (u32, u64)) {
    let since = match hive.held {
        Some((colony, seen)) if colony == held.0 => seen,
        None if held.0 != 0 => 0,
        _ => held.1,
    };
    hive.held = Some(held);
    Shift(held.1.saturating_sub(since)).all([&mut hive.born, &mut hive.next_insect, &mut hive.next_spread, &mut hive.next_jelly]);
}

pub fn age(hive: &mut Hive, ticks: u64) {
    for clock in [&mut hive.next_insect, &mut hive.next_spread, &mut hive.next_jelly] {
        if *clock != 0 {
            *clock = clock.saturating_sub(ticks).max(1);
        }
    }
}
