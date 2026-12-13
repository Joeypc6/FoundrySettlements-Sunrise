//! MOBS D4b: the neutral witch trader; her window and settlement are `seller`'s.

use super::seller::SellerData;
use crate::core::animals::mobrules::{Behaviour, MobRule, Reason, TAG_HOSTILE, behaviour, entity_behaviour};
use crate::core::fishing::mix;
use crate::core::mobs::TAG_RAID;
use crate::core::thoughts::DAY;
use crate::core::traders::Offer;

pub const KIND: &str = "minecraft:witch";
/// How long a hurt witch will not trade; her anger is the neutral mob rule's.
pub const PROVOKE_TICKS: u64 = DAY;
pub const RESTOCK_DAYS: u64 = 3;

/// Raid, patrol and reinforcement witches are tagged hostile and behave as vanilla.
pub fn hostile_spawn(reason: Reason) -> bool {
    matches!(reason, Reason::Event | Reason::Patrol | Reason::Reinforcement)
}

/// Raid witches saved before the hostile tag carry only the raid tag.
pub fn hostile_tagged(has: impl Fn(&str) -> bool) -> bool {
    has(TAG_HOSTILE) || has(TAG_RAID)
}

/// Only a witch whose effective behaviour is neutral trades.
pub fn trades(data: Option<&MobRule>, saved: Option<&MobRule>, tag_hostile: bool, tag_neutral: bool) -> bool {
    entity_behaviour(behaviour(data, saved), tag_hostile, tag_neutral) == Behaviour::Neutral
}

/// The saved `rolled_day` is one past the roll's day, so a witch never rolled reads 0.
pub fn stamp(day: u64) -> u64 {
    day.saturating_add(1)
}

pub fn restock_due(rolled: u64, day: u64) -> bool {
    rolled == 0 || stamp(day) >= rolled.saturating_add(RESTOCK_DAYS)
}

/// Each pool row with one to `left` lots, and a purse in range, from her uuid and the day.
pub fn roll(pool: &[Offer], purse: [u32; 2], uuid: u128, day: u64) -> (Vec<Offer>, u32) {
    let seed = mix((uuid as u64) ^ ((uuid >> 64) as u64)) ^ mix(day);
    let stock = pool
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let left = 1 + mix(seed.wrapping_add(i as u64 + 1)) % u64::from(o.left.max(1));
            Offer { item: o.item.clone(), lot: o.lot, left: left as u32 }
        })
        .collect();
    let [lo, hi] = purse;
    let purse = lo.saturating_add((mix(seed) % (u64::from(hi.saturating_sub(lo)) + 1)) as u32);
    (stock, purse)
}

pub fn is_provoked(until: u64, now: u64) -> bool {
    now < until
}

pub fn provoke(data: &mut SellerData, now: u64) {
    data.closed_until = data.closed_until.max(now.saturating_add(PROVOKE_TICKS));
}
