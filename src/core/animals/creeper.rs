//! Creeper livestock (spec 9B). K1.

use super::knock::is_forced_damage_type;
use super::{Owner, Settings};

pub const KIND: &str = "minecraft:creeper";
pub const BURST: &str = "foundry_settlements:creeper_burst";
pub const BURST_DAMAGE: f32 = 6.0;
pub const BURST_FIRE_TICKS: i32 = 60;
pub const DEATH_POWER: f32 = 2.5;
/// Death blasts and swell bodies waiting for their tick.
pub const QUEUE_MAX: usize = 64;
pub const PER_TICK: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    pub power: f32,
    pub fire: bool,
    pub break_blocks: bool,
}

/// The death blast, `None` when the rules or the damage type give none.
pub fn death_blast(damage_type: &str, charged: bool, rules: &Settings) -> Option<Blast> {
    if !rules.animals || !rules.creeper_death_explosion || is_forced_damage_type(damage_type) {
        return None;
    }
    Some(Blast {
        power: if charged { DEATH_POWER * 2.0 } else { DEATH_POWER },
        fire: rules.creeper_death_fire,
        break_blocks: rules.creeper_death_block_damage,
    })
}

/// Who may set a creeper off by hand: anyone while wild, only its owner once tamed.
pub fn may_light(owner: Option<Owner>, player: u128, manages: impl FnOnce(u32) -> bool) -> bool {
    match owner {
        None => true,
        Some(Owner::Player(id)) => id == player,
        Some(Owner::Colony(id)) => manages(id),
    }
}

pub fn is_lighter(item: &str) -> bool {
    matches!(item, "minecraft:flint_and_steel" | "minecraft:fire_charge")
}
