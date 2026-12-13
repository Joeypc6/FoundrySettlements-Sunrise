//! Creeper livestock (spec 9B). K1.

use super::knock::is_forced_damage_type;
use super::volatile_oil::{BlastPlan, Source, blast_plan};
use super::{Owner, Settings};
use crate::core::Pos;
use crate::core::claims::Claim;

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

/// Whether a swell blast leaves a body: without one the creeper would come back alive.
pub fn keeps_body(rules: &Settings) -> bool {
    rules.animals && rules.corpses && rules.corpse_cap > 0
}

/// Whether the burst sets its victims on fire.
pub fn burns_victims(rules: &Settings) -> bool {
    rules.creeper_death_fire
}

/// Whether the swell rule keeps blocks: only a live creeper swells, a dying one blasts by the death rule.
pub fn swell_spares_blocks(rules: &Settings, corpse: bool, health: f32) -> bool {
    rules.animals && !rules.creeper_swell_block_damage && !corpse && health > 0.0
}

/// Whose rights a death blast uses: the player behind the kill (their own, or their animal's),
/// else the creeper's colony, else nobody's. `home` is the heart of an owner's colony.
pub fn blast_source(killer: Option<Owner>, creeper: Option<Owner>, home: impl Fn(Owner) -> Option<Pos>) -> Source {
    match killer {
        Some(Owner::Player(player)) => Source::Thrown(Some(player)),
        _ => creeper.and_then(home).map_or(Source::Thrown(None), Source::Stored),
    }
}

/// What the claims and world settings let a death blast of `power` do; its rays reach twice that.
pub fn death_plan(claims: &[Claim], source: Source, at: [f64; 3], power: f32, bypass: bool, burns: bool) -> BlastPlan {
    blast_plan(claims, source, at, power * 2.0, bypass, burns)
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
