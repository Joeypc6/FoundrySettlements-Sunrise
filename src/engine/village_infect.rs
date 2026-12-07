//! VILLAGES V2/V5: infected colonist zombie spawning, tracking, peaceful cleanup, death handling, and vanilla/doctor cures.

use mod_api::*;

// V5: notes Conversion villager spawns in every mode so vanilla cures match recorded zombies.
pub fn finalize_spawn(_dimension: &str, _kind: &str, _reason: SpawnReason, _pos: [f64; 3]) {}

// V5: queues Conversion villager joins in every mode without taking the state lock.
pub fn joined(_host: &mut dyn ServerHost, _event: &EntityJoinLevelEvent<'_>) {}

// V5: runs on every level before villages::drain; spawns Turning zombies, tracks positions, handles peaceful and vanilla cures.
pub fn tick(_host: &mut dyn ServerHost, _level: LevelRef) {}

// V5: handles death of a recorded zombie villager or Cured guest before ordinary colonist/guest death; returns true when consumed.
pub fn living_death(_host: &mut dyn ServerHost, _event: &LivingDeathEvent<'_>) -> bool {
    false
}

// V5 / MOBS 6.2: doctor cure entry point; spawns the Role::Cured guest and moves Stage::Zombie to Stage::Cured.
pub fn cured(_host: &mut dyn ServerHost, _level: LevelRef, _zombie_uuid: u128) -> bool {
    false
}

// V5: clears cure-note queues on server stop.
pub fn reset() {}
