//! Knock-outs (spec 2). A1.

use super::Settings;

pub const LOW_HEALTH_SHARE: f32 = 0.25;
pub const WAKE_HEALTH_SHARE: f32 = 0.30;
pub const BED_TICK_STEP: u64 = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blow {
    pub health_after: f32,
    pub max: f32,
    pub blunt: bool,
    pub lethal: bool,
    pub already_down: bool,
    pub forced_death: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Hurt,
    Down,
    Die,
}

pub fn knock(blow: &Blow, rules: &Settings, roll: u32) -> Hit {
    if !rules.animals || !rules.downed || blow.forced_death || blow.already_down {
        return if blow.lethal { Hit::Die } else { Hit::Hurt };
    }
    if blow.lethal {
        if blow.blunt {
            return Hit::Down;
        }
        let pct = rules.death_down_percent.clamp(0, 100) as u32;
        return if roll < pct { Hit::Down } else { Hit::Die };
    }
    let low = blow.max > 0.0
        && blow.health_after.is_finite()
        && blow.max.is_finite()
        && blow.health_after <= blow.max * LOW_HEALTH_SHARE;
    if low {
        if blow.blunt {
            return Hit::Down;
        }
        let pct = rules.low_health_down_percent.clamp(0, 100) as u32;
        return if roll < pct { Hit::Down } else { Hit::Hurt };
    }
    Hit::Hurt
}

pub fn wake_at(now: u64, rules: &Settings, on_bed: bool) -> u64 {
    let ticks = (rules.downed_seconds.max(0) as u64).saturating_mul(20);
    now.saturating_add(if on_bed { ticks / 2 } else { ticks })
}

pub fn wake_health(current: f32, max: f32) -> f32 {
    if !(max > 0.0) || !max.is_finite() {
        return 1.0;
    }
    let floor = (max * WAKE_HEALTH_SHARE).max(1.0).min(max);
    let cur = if current.is_finite() { current } else { 0.0 };
    cur.max(floor).min(max)
}

pub fn downed_box(width: f32) -> [f32; 3] {
    [width.max(0.6), 0.5, 0.3]
}

pub fn is_forced_damage_type(damage_type: &str) -> bool {
    matches!(crate::core::short(damage_type), "generic_kill" | "out_of_world")
}

pub fn is_hard_excluded_kind(kind: &str) -> bool {
    matches!(
        kind,
        "minecraft:player"
            | "foundry_settlements:colonist"
            | "minecraft:ender_dragon"
            | "minecraft:wither"
            | "minecraft:warden"
    ) || crate::core::raids::raider(kind).is_some()
}
