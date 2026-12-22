use crate::core::World;
use crate::core::animals::Flags;
use crate::core::animals::data::AnimalDef;
use crate::core::animals::mobrules::Behaviour;
use crate::core::camp::Camp;
use crate::core::mobs::{TAG_NEUTRAL, TAG_OVERWORLD};
use crate::core::thoughts::DAY;

pub const KIN_REVENGE_RADIUS: f64 = 16.0;
pub const OVERWORLD_HOGLIN_CAP: usize = 4;
pub const OVERWORLD_HOGLIN_CAP_RADIUS: f64 = 128.0;
pub const OVERWORLD_HOGLIN_WEIGHT: u32 = 4;
pub const OVERWORLD_HOGLIN_MIN_GROUP: u32 = 2;
pub const OVERWORLD_HOGLIN_MAX_GROUP: u32 = 3;

pub const HOGLIN: &str = "minecraft:hoglin";
pub const RAVAGER: &str = "minecraft:ravager";
pub const SNIFFER: &str = "minecraft:sniffer";
pub const NETHER: &str = "minecraft:the_nether";

pub const PASSING_SNIFFER_HEALTH: f64 = 100.0;
pub const PASSING_SNIFFER_STAY_TICKS: u64 = 2 * DAY;
pub const PASSING_SNIFFER_LEAVE_GRACE: u64 = 2_400;
pub const PASSING_SNIFFER_LOOT_TABLE: &str = "foundry_settlements:entities/passing_sniffer";

const LEAVE_STEP: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassingAction {
    Stay,
    ClearTag,
    WalkOut,
    Discard,
}

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn distance_squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

pub fn kin_in_range(victim: [f64; 3], kin: [f64; 3]) -> bool {
    distance_squared(victim, kin) <= KIN_REVENGE_RADIUS * KIN_REVENGE_RADIUS
}

pub fn kin_revenge_eligible(
    def: &AnimalDef,
    victim_flags: Flags,
    same_kind: bool,
    behaviour: Behaviour,
    peaceful: bool,
) -> bool {
    !peaceful
        && def.kin_revenge()
        && !same_kind
        && behaviour != Behaviour::Harmless
        && !victim_flags.tamed
        && !victim_flags.downed
        && !victim_flags.corpse
}

pub fn kin_may_join(kin_flags: Flags, behaviour: Behaviour) -> bool {
    behaviour != Behaviour::Harmless
        && !kin_flags.tamed
        && !kin_flags.downed
        && !kin_flags.corpse
        && !kin_flags.baby
}

pub fn is_nether(dimension: &str) -> bool {
    dimension == NETHER
}

pub fn overworld_hoglin_allowed(dimension: &str, enabled: bool, nearby: usize) -> bool {
    if is_nether(dimension) {
        return true;
    }
    enabled && nearby < OVERWORLD_HOGLIN_CAP
}

pub fn overworld_hoglin_tags(dimension: &str) -> &'static [&'static str] {
    if is_nether(dimension) {
        &[]
    } else {
        &[TAG_OVERWORLD, TAG_NEUTRAL]
    }
}

pub fn count_nearby_hoglins(pos: [f64; 3], others: impl IntoIterator<Item = [f64; 3]>) -> usize {
    let limit = OVERWORLD_HOGLIN_CAP_RADIUS * OVERWORLD_HOGLIN_CAP_RADIUS;
    others.into_iter().filter(|&other| distance_squared(pos, other) <= limit).count()
}

pub fn child_inherits_overworld_hoglin(parent_tagged: bool, partner_tagged: bool) -> bool {
    parent_tagged || partner_tagged
}

pub fn keep_from_despawn(has_overworld_tag: bool, has_passing_tag: bool) -> bool {
    has_overworld_tag || has_passing_tag
}

pub fn ravager_griefing_blocked(kind: &str, tamed: bool) -> bool {
    kind == RAVAGER && tamed
}

pub fn passing_sniffer_done(arrived: u64, now: u64, tamed: bool) -> bool {
    !tamed && now.saturating_sub(arrived) >= PASSING_SNIFFER_STAY_TICKS
}

pub fn passing_sniffer_action(arrived: u64, now: u64, tamed: bool, at_edge: bool) -> PassingAction {
    if tamed {
        return PassingAction::ClearTag;
    }
    if !passing_sniffer_done(arrived, now, false) {
        return PassingAction::Stay;
    }
    if at_edge || now.saturating_sub(arrived) >= PASSING_SNIFFER_STAY_TICKS + PASSING_SNIFFER_LEAVE_GRACE {
        PassingAction::Discard
    } else {
        PassingAction::WalkOut
    }
}

pub fn passing_sniffer_bonus_loot(kind: &str, has_passing_tag: bool) -> bool {
    kind == SNIFFER && has_passing_tag
}

pub fn leave_target(pos: [f64; 3], heart: [i32; 3]) -> [f64; 3] {
    let dx = pos[0] - f64::from(heart[0]);
    let dz = pos[2] - f64::from(heart[2]);
    let len = dx.hypot(dz);
    let (ux, uz) = if len < 1e-3 { (1.0, 0.0) } else { (dx / len, dz / len) };
    [pos[0] + ux * LEAVE_STEP, pos[1], pos[2] + uz * LEAVE_STEP]
}
