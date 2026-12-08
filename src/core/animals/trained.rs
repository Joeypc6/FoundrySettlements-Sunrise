//! Pure logic for trained animal behaviours: follow arbitration, guard, release, rescue and haul (spec 5.8, 9.2). H6.

use super::allegiance::{self, Relations, Side, Stance};
use super::{AnimalData, Order, Owner, Trainable, train};
use crate::core::{ColonistId, Pos};
use std::collections::HashMap;

pub const STEP_TICKS: u64 = 10;
pub const GUARD_RANGE: f64 = 16.0;
pub const RELEASE_RANGE: f64 = 24.0;
pub const COMBAT_LEASH_RANGE: f64 = 24.0;
pub const RETALIATION_WINDOW: u64 = 200;
pub const ATTACK_COOLDOWN: u64 = 20;
pub const RESCUE_SEEK_RANGE: f64 = 32.0;
pub const RESCUE_REACH: f64 = 2.5;
pub const RESCUE_TIMEOUT: u64 = 600;
pub const HAUL_SEEK_RANGE: f64 = 16.0;
pub const HAUL_PICKUP_REACH: f64 = 2.2;
pub const HAUL_DROP_REACH: f64 = 2.5;
pub const HAUL_TIMEOUT: u64 = 600;
pub const MEMORY_CAP: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombatStep {
    End,
    Chase,
    Strike,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RescuePatient {
    Colonist(ColonistId),
    Animal(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RescuePhase {
    Approaching,
    Carrying,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RescueStep {
    Abort,
    MoveToPatient,
    PickUp,
    CarryToBed,
    LayDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HaulPhase {
    Seeking,
    Delivering,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HaulStep {
    Abort,
    MoveToItem,
    PickUp,
    MoveToStockpile,
    Deposit,
}

#[derive(Clone, Copy, Debug)]
pub struct TargetCandidate {
    pub entity_id: u32,
    pub dist_sq_from_anchor: f64,
    pub is_hostile: bool,
    pub is_ally: bool,
    pub downed_or_corpse: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CombatMemory {
    hurt_by: HashMap<u32, (u32, u64)>,
    melee_target: HashMap<u32, (u32, u64)>,
}

impl CombatMemory {
    pub fn record_hit(&mut self, victim: u32, attacker: u32, melee: bool, now: u64) {
        if victim == 0 || attacker == 0 || victim == attacker {
            return;
        }
        if self.hurt_by.len() >= MEMORY_CAP {
            self.prune(now);
        }
        if self.hurt_by.len() < MEMORY_CAP {
            self.hurt_by.insert(victim, (attacker, now));
        }
        if melee {
            if self.melee_target.len() >= MEMORY_CAP {
                self.prune(now);
            }
            if self.melee_target.len() < MEMORY_CAP {
                self.melee_target.insert(attacker, (victim, now));
            }
        }
    }

    pub fn recent_attacker(&self, victim: u32, now: u64) -> Option<u32> {
        let &(attacker, at) = self.hurt_by.get(&victim)?;
        (now.saturating_sub(at) <= RETALIATION_WINDOW).then_some(attacker)
    }

    pub fn recent_melee_target(&self, attacker: u32, now: u64) -> Option<u32> {
        let &(victim, at) = self.melee_target.get(&attacker)?;
        (now.saturating_sub(at) <= RETALIATION_WINDOW).then_some(victim)
    }

    pub fn prune(&mut self, now: u64) {
        self.hurt_by.retain(|_, &mut (_, at)| now.saturating_sub(at) <= RETALIATION_WINDOW);
        self.melee_target.retain(|_, &mut (_, at)| now.saturating_sub(at) <= RETALIATION_WINDOW);
    }

    pub fn forget(&mut self, entity: u32) {
        self.hurt_by.remove(&entity);
        self.melee_target.remove(&entity);
        self.hurt_by.retain(|_, &mut (a, _)| a != entity);
        self.melee_target.retain(|_, &mut (v, _)| v != entity);
    }

    pub fn clear(&mut self) {
        self.hurt_by.clear();
        self.melee_target.clear();
    }
}

pub fn is_melee_damage(causing: i32, direct: i32, damage_type: &str) -> bool {
    if causing <= 0 || direct != causing {
        return false;
    }
    !matches!(
        crate::core::short(damage_type),
        "thorns"
            | "explosion"
            | "player_explosion"
            | "magic"
            | "indirect_magic"
            | "on_fire"
            | "in_fire"
            | "lava"
            | "fall"
            | "generic_kill"
            | "out_of_world"
            | "arrow"
            | "trident"
            | "fireball"
            | "wither_skull"
            | "thrown"
    )
}

pub fn can_guard(data: &AnimalData, guards_inherent: bool) -> bool {
    data.owner.is_some() && data.corpse.is_none() && (train::learnt(data, Trainable::Obedience) || guards_inherent)
}

pub fn can_release(data: &AnimalData) -> bool {
    data.owner.is_some() && data.corpse.is_none() && train::learnt(data, Trainable::Obedience) && train::learnt(data, Trainable::Release)
}

pub fn can_rescue(data: &AnimalData) -> bool {
    matches!(data.owner, Some(Owner::Colony(_)))
        && data.corpse.is_none()
        && train::learnt(data, Trainable::Obedience)
        && train::learnt(data, Trainable::Rescue)
}

pub fn can_haul(data: &AnimalData) -> bool {
    matches!(data.owner, Some(Owner::Colony(_)))
        && data.corpse.is_none()
        && train::learnt(data, Trainable::Obedience)
        && train::learnt(data, Trainable::Haul)
}

// Active trained tasks pause Follow/Stay movement overrides until the task completes or aborts.
pub fn should_apply_order(order: Order, busy_trained: bool) -> bool {
    !busy_trained && matches!(order, Order::Follow | Order::Stay)
}

pub fn is_ally(relations: &Relations, owner: Owner, other: Side, same_colony_colonist: bool, same_owner: bool) -> bool {
    if same_owner || same_colony_colonist {
        return true;
    }
    allegiance::relation(relations, Side::from(owner), other) == Stance::Ally
}

pub fn pick_combat_target(
    self_id: u32,
    release_target: Option<TargetCandidate>,
    retaliation_targets: &[TargetCandidate],
    nearby_hostiles: &[TargetCandidate],
) -> Option<u32> {
    let valid = |c: &TargetCandidate, max_range: f64| {
        c.entity_id != 0
            && c.entity_id != self_id
            && !c.is_ally
            && !c.downed_or_corpse
            && c.dist_sq_from_anchor <= max_range * max_range
    };

    if let Some(rel) = release_target.filter(|c| valid(c, RELEASE_RANGE)) {
        return Some(rel.entity_id);
    }

    if let Some(ret) = retaliation_targets
        .iter()
        .filter(|c| valid(c, COMBAT_LEASH_RANGE))
        .min_by(|a, b| a.dist_sq_from_anchor.total_cmp(&b.dist_sq_from_anchor))
    {
        return Some(ret.entity_id);
    }

    nearby_hostiles
        .iter()
        .filter(|c| c.is_hostile && valid(c, GUARD_RANGE))
        .min_by(|a, b| a.dist_sq_from_anchor.total_cmp(&b.dist_sq_from_anchor))
        .map(|c| c.entity_id)
}

pub fn combat_step(now: u64, last_strike: u64, dist_sq_from_anchor: f64, in_reach: bool, target_invalid: bool) -> CombatStep {
    if target_invalid || dist_sq_from_anchor > COMBAT_LEASH_RANGE * COMBAT_LEASH_RANGE {
        CombatStep::End
    } else if in_reach && now.saturating_sub(last_strike) >= ATTACK_COOLDOWN {
        CombatStep::Strike
    } else {
        CombatStep::Chase
    }
}

pub fn dist_sq_pos(a: [f64; 3], b: Pos) -> f64 {
    let dx = a[0] - (f64::from(b[0]) + 0.5);
    let dy = a[1] - f64::from(b[1]);
    let dz = a[2] - (f64::from(b[2]) + 0.5);
    dx * dx + dy * dy + dz * dz
}

pub fn dist_sq_3(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

pub fn pick_colonist_bed(
    patient_pos: [f64; 3],
    own_bed: Option<Pos>,
    hospital_beds: &[Pos],
    all_beds: &[Pos],
    occupied: &[Pos],
) -> Option<Pos> {
    let is_free = |b: &Pos| !occupied.contains(b);
    if let Some(&b) = hospital_beds
        .iter()
        .filter(|b| is_free(b))
        .min_by(|a, b| dist_sq_pos(patient_pos, **a).total_cmp(&dist_sq_pos(patient_pos, **b)))
    {
        return Some(b);
    }
    if let Some(b) = own_bed.filter(|b| is_free(b)) {
        return Some(b);
    }
    all_beds
        .iter()
        .copied()
        .filter(|b| is_free(b))
        .min_by(|a, b| dist_sq_pos(patient_pos, *a).total_cmp(&dist_sq_pos(patient_pos, *b)))
}

pub fn pick_animal_bed(patient_pos: [f64; 3], animal_beds: &[Pos], occupied: &[Pos]) -> Option<Pos> {
    animal_beds
        .iter()
        .copied()
        .filter(|b| !occupied.contains(b))
        .min_by(|a, b| dist_sq_pos(patient_pos, *a).total_cmp(&dist_sq_pos(patient_pos, *b)))
}

pub fn rescue_step(
    phase: RescuePhase,
    now: u64,
    started: u64,
    dist_sq_to_target: f64,
    patient_valid: bool,
) -> RescueStep {
    if !patient_valid || now.saturating_sub(started) > RESCUE_TIMEOUT {
        return RescueStep::Abort;
    }
    match phase {
        RescuePhase::Approaching => {
            if dist_sq_to_target <= RESCUE_REACH * RESCUE_REACH {
                RescueStep::PickUp
            } else {
                RescueStep::MoveToPatient
            }
        }
        RescuePhase::Carrying => {
            if dist_sq_to_target <= RESCUE_REACH * RESCUE_REACH {
                RescueStep::LayDown
            } else {
                RescueStep::CarryToBed
            }
        }
    }
}

pub fn pick_stockpile(from: [f64; 3], stockpiles: &[Pos]) -> Option<Pos> {
    stockpiles
        .iter()
        .copied()
        .min_by(|a, b| dist_sq_pos(from, *a).total_cmp(&dist_sq_pos(from, *b)))
}

pub fn haul_step(
    phase: HaulPhase,
    now: u64,
    started: u64,
    dist_sq_to_target: f64,
    target_valid: bool,
) -> HaulStep {
    if !target_valid || now.saturating_sub(started) > HAUL_TIMEOUT {
        return HaulStep::Abort;
    }
    match phase {
        HaulPhase::Seeking => {
            if dist_sq_to_target <= HAUL_PICKUP_REACH * HAUL_PICKUP_REACH {
                HaulStep::PickUp
            } else {
                HaulStep::MoveToItem
            }
        }
        HaulPhase::Delivering => {
            if dist_sq_to_target <= HAUL_DROP_REACH * HAUL_DROP_REACH {
                HaulStep::Deposit
            } else {
                HaulStep::MoveToStockpile
            }
        }
    }
}
