use crate::core::animals::Owner;
use crate::core::animals::allegiance::{Relations, Side, Stance, relation};
use crate::core::animals::data::AnimalDef;
use crate::core::camp::{Camp, ZoneKind};
use crate::core::claims::Claim;
use crate::core::{Line, Pos};
use serde::{Deserialize, Serialize};

pub const HUNT_PERCENT: u64 = 25;
pub const HUNT_REACH: f64 = 24.0;
pub const ALONE_REACH: f64 = 16.0;
pub const HUNT_TICKS: u64 = 1200;
pub const FOX_REACH: f64 = 32.0;
pub const TAKE_REACH: f64 = 2.5;
pub const FOX_THEFTS_PER_DAY: u8 = 1;
pub const COLONY_THEFTS_PER_NIGHT: u8 = 3;

/// The fox thefts a colony has suffered on one night.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FoxThefts {
    pub night: u64,
    pub count: u8,
}

impl FoxThefts {
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn tonight(&self, night: u64) -> u8 {
        if self.night == night { self.count } else { 0 }
    }

    pub fn record(&mut self, night: u64) {
        self.count = self.tonight(night).saturating_add(1);
        self.night = night;
    }
}

pub fn may_hunt(predator: &AnimalDef, prey_size: f32) -> bool {
    predator.predator().is_some_and(|p| prey_size <= p.max_prey_size)
}

pub fn may_steal(fox_thefts_today: u8, colony_thefts_tonight: u8) -> bool {
    fox_thefts_today < FOX_THEFTS_PER_DAY && colony_thefts_tonight < COLONY_THEFTS_PER_NIGHT
}

/// Whether foxes may rob now.
pub fn robbing_allowed(enabled: bool, peaceful: bool, night: bool, griefing: bool) -> bool {
    enabled && !peaceful && night && griefing
}

/// Whether a loaded fox gives up what it took.
pub fn lets_go(peaceful: bool, tamed: bool, downed: bool) -> bool {
    peaceful || tamed || downed
}

/// The stockpiles a fox may rob: the colony's own, inside its claim.
pub fn own_stockpiles(stockpiles: &[Pos], claim: &Claim) -> Vec<Pos> {
    stockpiles.iter().copied().filter(|&p| claim.holds(p)).collect()
}

/// How much of a stack a fox takes: one piece of food, never gear or the mod's own items.
pub fn fox_amount(item: &str, gear: bool, food: bool) -> u32 {
    u32::from(food && super::enderman::may_steal_item(item, gear))
}

/// The once-a-day roll of one predator.
pub fn hunt_roll(uuid: u128, day: u64) -> bool {
    let mut x = (uuid as u64) ^ ((uuid >> 64) as u64) ^ day.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    x ^= x >> 32;
    x = x.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    x ^= x >> 32;
    x % 100 < HUNT_PERCENT
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prey {
    /// `penned`: a colony animal standing in its own pasture.
    Animal { size: f32, tamed: bool, penned: bool },
    /// A downed colonist with no other colonist near.
    Colonist { colony: u32 },
}

/// `hunter`: `Some` for a tamed predator, with its owner.
pub fn may_take(def: &AnimalDef, hunter: Option<Owner>, prey: Prey, table: &Relations) -> bool {
    if def.predator().is_none() {
        return false;
    }
    match prey {
        Prey::Animal { size, tamed, penned } => may_hunt(def, size) && (!tamed || (penned && hunter.is_none())),
        Prey::Colonist { colony } => hunter.is_none_or(|owner| {
            let (owner, colony) = (Side::from(owner), Side::Colony(colony));
            relation(table, owner, colony) != Stance::Ally && relation(table, colony, owner) != Stance::Ally
        }),
    }
}

pub fn penned(camp: &Camp, owner: Option<Owner>, def: &AnimalDef, pos: Pos) -> bool {
    def.pen()
        && owner == Some(Owner::Colony(camp.colony_id))
        && camp.zones.iter().any(|z| z.kind == ZoneKind::Pasture && z.contains(pos))
}

pub fn alone(at: [f64; 3], others: impl IntoIterator<Item = [f64; 3]>) -> bool {
    others.into_iter().all(|p| super::pets::distance_squared(at, p) > ALONE_REACH * ALONE_REACH)
}

/// The index of the closest point within `reach` of `from`.
pub fn nearest(from: [f64; 3], reach: f64, points: impl IntoIterator<Item = [f64; 3]>) -> Option<usize> {
    points
        .into_iter()
        .map(|p| super::pets::distance_squared(from, p))
        .enumerate()
        .filter(|&(_, d)| d <= reach * reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

pub fn warning(kind: &str) -> Line {
    let name = match kind {
        "minecraft:wolf" => Line::new("entity.minecraft.wolf", "Wolf"),
        "minecraft:polar_bear" => Line::new("entity.minecraft.polar_bear", "Polar Bear"),
        other => Line::lit(crate::core::modules::item_name(other)),
    };
    crate::line!("message.foundry_settlements.mobs_predator_hunt", "A %s is hunting your animals!", name)
}
