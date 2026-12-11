use crate::core::camp::Camp;
use crate::core::corpses::Corpse;
use crate::core::World;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RisenRecord {
    pub camp_owner: u128,
    pub entity: u128,
    pub corpse: Corpse,
    #[serde(default)]
    pub phase: RisenPhase,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RisenPhase {
    #[default]
    Active,
    Recovering,
    Dying,
}

impl RisenRecord {
    pub fn begin_recovery(&mut self) -> bool {
        if self.phase != RisenPhase::Active { return false; }
        self.phase = RisenPhase::Recovering;
        true
    }

    pub fn begin_death(&mut self) -> bool {
        if self.phase != RisenPhase::Active { return false; }
        self.phase = RisenPhase::Dying;
        true
    }

    /// Call only after all worn and held stacks have returned to the corpse's cargo key.
    pub fn finish_recovery(self, pos: crate::core::Pos) -> Result<Corpse, Self> {
        if self.phase != RisenPhase::Recovering { return Err(self); }
        Ok(restore(self.corpse, pos))
    }

    /// Call only after equipment and all remaining cargo have been dropped exactly once.
    pub fn finish_death(self, pos: crate::core::Pos) -> Result<Corpse, Self> {
        if self.phase != RisenPhase::Dying { return Err(self); }
        let mut corpse = restore(self.corpse, pos);
        corpse.gear_key = 0;
        corpse.gear.clear();
        corpse.apparel.clear();
        Ok(corpse)
    }
}

pub(crate) fn tick(_camp: &mut Camp, _w: &mut dyn World, _now: u64) {}

pub fn candidates(_camp: &Camp, _now: u64, _peaceful: bool) -> Vec<u32> {
    Vec::new()
}

pub fn risen_kind(in_water: bool, hot_dry: bool) -> &'static str {
    if in_water { "minecraft:drowned" } else if hot_dry { "minecraft:husk" } else { "minecraft:zombie" }
}

pub fn can_rise(corpse: &Corpse, now: u64, temp_c: f32, after_hours: i32) -> bool {
    corpse.human && !corpse.risen && corpse.placed && corpse.held_by.is_none() && !corpse.gone()
        && temp_c > 0.0 && now.saturating_sub(corpse.died) >= (after_hours.max(0) as u64).saturating_mul(1_000)
}

pub fn restore(mut corpse: Corpse, pos: crate::core::Pos) -> Corpse {
    corpse.pos = pos;
    corpse.risen = true;
    corpse.placed = false;
    corpse.held_by = None;
    corpse
}
