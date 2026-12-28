//! Animal corpses and rot (spec 3). A2.

use super::knock::is_forced_damage_type;
use super::{CorpseState, Settings};
use crate::core::camp::Camp;
use crate::core::corpses;
use crate::core::health::CreatureBody;

/// The item a dessicated body still gives (spec 3.2).
pub const BONES_ITEM: &str = "minecraft:bone";
/// Bones a dessicated body gives: one or two.
pub const BONES_MIN: u32 = 1;
pub const BONES_MAX: u32 = 2;
/// A rotting body gives half the death drops (spec 3.2).
pub const ROTTING_YIELD: f32 = 0.5;
/// Ticks between two rot passes of one loaded body, staggered by entity id.
pub const ROT_STEP: u64 = 200;
/// Ticks a camp's kill mark or a butchering waits for its blow before it is forgotten.
pub const MARK_TTL: u64 = 1200;
/// How much faster the body of a frenzied pack's animal rots (#174).
pub const FRENZIED_ROT: f32 = 2.0;
/// A body's rot is set by `/foundry animal rot <n>` as `n / 1000`.
pub const ROT_PERMILLE: f32 = 1000.0;
pub const DEFAULT_CORPSE_HP: f32 = 100.0;
pub const MECHANICAL_DAMAGE_FACTOR: f32 = 0.5;
pub const DAMAGED_MISSING_THRESHOLD: f32 = 0.20;
pub const DAMAGED_YIELD_MULT: f32 = 0.66;
pub const ROT_DETERIORATE_PER_DAY: f32 = 2.0;
pub const DESICCATED_DETERIORATE_CHANCE: f32 = 0.70;
pub const DESICCATED_DETERIORATE_HP: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorpseHitKind {
    ForcedKill,
    Fire,
    Explosion,
    Projectile,
    Melee,
    Ignored,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CorpseDamageResult {
    pub applied: f32,
    pub destroyed: bool,
    pub destroyed_parts: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Fresh,
    Rotting,
    Dessicated,
    Gone,
}

/// One stack of a body's drops as the butchering sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub count: u32,
    /// Worn or held gear: never scaled.
    pub equipment: bool,
}

/// The stage of a rot value.
pub fn stage(corpse: &CorpseState) -> Stage {
    if corpse.rot >= corpses::GONE_AT {
        return Stage::Gone;
    }
    match corpses::stage_of(corpse.rot) {
        corpses::Stage::Fresh => Stage::Fresh,
        corpses::Stage::Rotting => Stage::Rotting,
        corpses::Stage::Dessicated => Stage::Dessicated,
    }
}

/// Advances the rot to `now` at `rate` (through `corpses::advance`, so a body unloaded for days catches up).
pub fn advance(corpse: &mut CorpseState, rate: f32, now: u64) {
    let rate = if corpse.frenzied { rate * FRENZIED_ROT } else { rate };
    corpses::advance(&mut corpse.rot, rate, now.saturating_sub(corpse.last));
    corpse.last = corpse.last.max(now);
}

/// The share of the drops butchering gives at this stage, before efficiency.
pub fn yield_factor(stage: Stage) -> f32 {
    match stage {
        Stage::Fresh => 1.0,
        Stage::Rotting => ROTTING_YIELD,
        Stage::Dessicated | Stage::Gone => 0.0,
    }
}

/// The bones a body gives at this stage; `roll` is any random number.
pub fn bones_for(stage: Stage, roll: u32) -> u32 {
    if stage == Stage::Dessicated { BONES_MIN + roll % (BONES_MAX - BONES_MIN + 1) } else { 0 }
}

/// A new body: died now, not rotted, `burnt` when it was on fire.
pub fn fresh(now: u64, burnt: bool) -> CorpseState {
    fresh_with(now, burnt, DEFAULT_CORPSE_HP, false, 0.0)
}

pub fn fresh_with(now: u64, burnt: bool, max_hp: f32, mechanical: bool, missing_parts: f32) -> CorpseState {
    let max_hp = if max_hp.is_finite() && max_hp > 0.0 { max_hp } else { DEFAULT_CORPSE_HP };
    let damage_factor = if mechanical { MECHANICAL_DAMAGE_FACTOR } else { 1.0 };
    CorpseState {
        died: now,
        rot: 0.0,
        last: now,
        burnt,
        hp: max_hp,
        max_hp,
        damage_factor,
        missing_parts: missing_parts.clamp(0.0, 1.0),
        mechanical,
        frenzied: false,
    }
}

pub fn classify_damage(damage_type: &str) -> CorpseHitKind {
    match crate::core::short(damage_type) {
        "generic_kill" | "out_of_world" | "lava" => CorpseHitKind::ForcedKill,
        "on_fire" | "in_fire" | "campfire" | "hot_floor" => CorpseHitKind::Fire,
        "explosion" | "player_explosion" | "bad_respawn_point" | "fireworks" => CorpseHitKind::Explosion,
        "arrow" | "trident" | "mob_projectile" | "thrown" | "spit" | "wither_skull" | "fireball" | "unattributed_fireball" => CorpseHitKind::Projectile,
        "drown" | "starve" | "freeze" | "fall" | "fly_into_wall" | "cramming" | "magic" | "indirect_magic" | "wither" | "dry_out" | "in_wall" => CorpseHitKind::Ignored,
        _ => CorpseHitKind::Melee,
    }
}

pub fn apply_damage(corpse: &mut CorpseState, body: Option<&mut CreatureBody>, raw_amount: f32, damage_type: &str, seed: u64) -> CorpseDamageResult {
    if !(raw_amount > 0.0) || !raw_amount.is_finite() {
        return CorpseDamageResult::default();
    }
    let kind = classify_damage(damage_type);
    if kind == CorpseHitKind::Ignored || (kind == CorpseHitKind::Fire && corpse.mechanical) {
        return CorpseDamageResult::default();
    }
    if kind == CorpseHitKind::ForcedKill {
        let applied = corpse.hp.max(0.0);
        corpse.hp = 0.0;
        return CorpseDamageResult { applied, destroyed: true, destroyed_parts: Vec::new() };
    }
    let factor = if corpse.damage_factor > 0.0 { corpse.damage_factor } else { 1.0 };
    let applied = (raw_amount * factor).min(corpse.hp.max(0.0));
    corpse.hp = (corpse.hp - applied).max(0.0);
    let mut destroyed_parts = Vec::new();
    if applied > 0.0 {
        if let Some(b) = body {
            let sharp = matches!(kind, CorpseHitKind::Melee | CorpseHitKind::Projectile);
            if let Some(outcome) = b.hit_raw(applied, sharp, seed) {
                destroyed_parts = outcome.destroyed;
                corpse.missing_parts = b.missing_fraction();
            }
        }
    }
    CorpseDamageResult { applied, destroyed: corpse.hp <= 1e-4, destroyed_parts }
}

pub fn parts_yield_factor(missing_parts: f32) -> f32 {
    let missing = missing_parts.clamp(0.0, 1.0);
    let remaining = 1.0 - missing;
    if missing >= DAMAGED_MISSING_THRESHOLD {
        remaining * DAMAGED_YIELD_MULT
    } else {
        remaining
    }
}

pub fn deteriorate(corpse: &mut CorpseState, dt_ticks: u64, sheltered: bool, temp_c: f32, seed: u64) -> bool {
    if sheltered || temp_c <= 0.0 || dt_ticks == 0 {
        return false;
    }
    let cold_rate = crate::core::perish::rate(temp_c);
    if !(cold_rate > 0.0) {
        return false;
    }
    let days = (dt_ticks as f32 / crate::core::perish::DAY) * cold_rate;
    match stage(corpse) {
        Stage::Fresh => {}
        Stage::Rotting => {
            corpse.hp = (corpse.hp - ROT_DETERIORATE_PER_DAY * days).max(0.0);
        }
        Stage::Dessicated => {
            let whole = days.floor() as u64;
            let frac = days - whole as f32;
            for i in 0..whole {
                let roll = f64::from(mix(seed, i) % 1000) / 1000.0;
                if roll < f64::from(DESICCATED_DETERIORATE_CHANCE) {
                    corpse.hp = (corpse.hp - DESICCATED_DETERIORATE_HP).max(0.0);
                }
            }
            if frac > 0.0 {
                let roll = f64::from(mix(seed, whole) % 1000) / 1000.0;
                if roll < f64::from(DESICCATED_DETERIORATE_CHANCE * frac) {
                    corpse.hp = (corpse.hp - DESICCATED_DETERIORATE_HP).max(0.0);
                }
            }
        }
        Stage::Gone => {
            corpse.hp = 0.0;
        }
    }
    corpse.hp <= 1e-4
}

/// The rot value `/foundry animal rot <permille>` sets (the number is rot x 1000, up to the whole span).
pub fn rot_of_permille(permille: u32) -> f32 {
    (permille as f32 / ROT_PERMILLE).min(corpses::GONE_AT)
}

/// Whether a camp's kill keeps a body: corpses on, and a hunt only when the camp has a butcher table
/// (spec 5.7: a colony without a table keeps its meat).
pub fn keeps_corpse(camp: &Camp, hunt: bool) -> bool {
    let rules = &camp.rt.animal_rules;
    rules.animals && rules.corpses && rules.corpse_cap > 0 && (!hunt || !camp.rt.butcher_tables.is_empty())
}

/// Whether a death by this damage type, with no camp mark, leaves a body: `/kill`, the void and lava do not.
pub fn death_keeps_body(damage_type: &str) -> bool {
    !is_forced_damage_type(damage_type) && crate::core::short(damage_type) != "lava"
}

/// Whether a death may leave a body. A boss dies as the game has it, with its drops and no lingering boss
/// bar (MOBS 12), whatever other mobs do; a boss body an old save holds stays one (`is_corpse_eligible_kind`).
/// A risen colonist (`risen`) leaves none either: their own body is laid where they fall.
pub fn leaves_body(kind: &str, risen: bool) -> bool {
    !risen && is_corpse_eligible_kind(kind) && !crate::core::mobs::traits::HARD_BOSSES.contains(&kind)
}

/// Whether this entity kind uses the mob corpse system (players die normally; colonists have their own; a construct falls apart into its husk).
pub fn is_corpse_eligible_kind(kind: &str) -> bool {
    !matches!(kind, "minecraft:player" | "foundry_settlements:colonist") && !crate::core::mobs::constructs::is_construct(kind)
}

/// Whether incoming damage of this type is allowed to hurt and destroy a corpse.
pub fn corpse_damage_passes(damage_type: &str) -> bool {
    matches!(crate::core::short(damage_type), "generic_kill" | "out_of_world" | "lava" | "on_fire" | "in_fire")
}

/// Which loaded corpse (index into death ticks) goes first when one more body would pass the cap.
pub fn over_cap(died: &[u64], rules: &Settings) -> Option<usize> {
    let cap = rules.corpse_cap.max(0) as usize;
    if died.is_empty() || died.len() < cap {
        return None;
    }
    died.iter().enumerate().min_by_key(|(_, t)| **t).map(|(i, _)| i)
}

/// A drop count scaled by `factor`, the fraction rounded up with that chance (`roll` is 0..999 permille).
pub fn scaled(count: u32, factor: f32, roll: u32) -> u32 {
    let exact = f64::from(count) * f64::from(factor.max(0.0));
    let whole = exact.floor();
    let fraction = exact - whole;
    whole as u32 + u32::from(f64::from(roll % 1000) / 1000.0 < fraction)
}

/// The new counts of a body's stacks: equipment stays, the rest is scaled by `factor` with a roll per stack.
pub fn scale_drops(stacks: &[Stack], factor: f32, seed: u64) -> Vec<u32> {
    stacks
        .iter()
        .enumerate()
        .map(|(i, s)| if s.equipment { s.count } else { scaled(s.count, factor, mix(seed, i as u64)) })
        .collect()
}

fn mix(seed: u64, i: u64) -> u32 {
    let mut z = seed.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 32) as u32
}
