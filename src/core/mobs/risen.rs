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

const DUSK: u64 = 12_000;
const NIGHT: u64 = 13_000;
const DAWN: u64 = 23_000;
/// Blocks within which a colonist sees a risen one.
pub const SEE_RADIUS: i32 = 12;

/// A body chosen to rise: the engine spawns `kind` where it lies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rise {
    pub corpse: u32,
    pub kind: &'static str,
}

pub(crate) fn tick(camp: &mut Camp, w: &mut dyn World, now: u64) {
    if !camp.rt.rules.undead_rise || w.peaceful() {
        return;
    }
    // The sun's clock: it jumps over a slept-through night, the age of the world (`now`) does not.
    let (day, day_time) = (w.day_clock() / 24_000 + 1, w.day_time());
    if !(DUSK..DAWN).contains(&day_time) {
        // Daylight ends the night, so the next one rolls even if the clock was set back to the same day.
        (camp.risen_warned, camp.risen_night) = (0, 0);
        return;
    }
    let (after, percent, cap) = (camp.rt.rules.undead_rise_after_hours, camp.rt.rules.undead_rise_percent, camp.rt.rules.undead_rise_cap);
    let ready = candidates(camp, now, false).into_iter().filter(|id| camp.corpse_can_rise(w, *id, now, after)).collect::<Vec<_>>();
    if camp.risen_warned != day && !ready.is_empty() {
        camp.risen_warned = day;
        camp.rt.jail.notes.push(crate::line!("message.foundry_settlements.risen_dusk_warning", "%s bodies lie unburied. Bury them before they rise.", ready.len()));
    }
    if day_time < NIGHT {
        return;
    }
    // A clock stopped at night makes it last for ever: a day of game time later it counts as a new one.
    let stopped = camp.risen_night == day && now.saturating_sub(*camp.rt.risen_rolled.get_or_insert(now)) >= 24_000;
    if camp.risen_night == day && !stopped {
        return;
    }
    camp.risen_night = day;
    camp.rt.risen_rolled = Some(now);
    let seed = if stopped { day ^ (now / 24_000) << 32 } else { day };
    let owner = camp.owner;
    let mut chosen = Vec::new();
    for id in ready {
        if chosen.len() >= cap.max(0) as usize {
            break;
        }
        if roll(owner, id, seed) < percent.clamp(0, 100) as u64 {
            let at = camp.corpses.iter().find(|c| c.id == id).map(|c| c.pos).unwrap_or(camp.center);
            let kind = risen_kind(near_water(w, at), hot_dry(w, at));
            chosen.push(Rise { corpse: id, kind });
        }
    }
    camp.rt.rising = chosen;
}

/// Human, lying, unheld bodies not yet risen and old enough (the world checks come after).
pub fn candidates(camp: &Camp, now: u64, peaceful: bool) -> Vec<u32> {
    if peaceful || !camp.rt.rules.undead_rise {
        return Vec::new();
    }
    let after = camp.rt.rules.undead_rise_after_hours;
    let mut ids: Vec<u32> = camp.corpses.iter().filter(|c| old_enough(c, now, after) && c.human && !c.risen && c.placed && !camp.corpse_aloft(c)).map(|c| c.id).collect();
    ids.sort_unstable();
    ids
}

fn old_enough(corpse: &Corpse, now: u64, after_hours: i32) -> bool {
    now.saturating_sub(corpse.died) >= (after_hours.max(0) as u64).saturating_mul(1_000)
}

/// A deterministic 0..100 roll for a body on a night.
pub fn roll(owner: u128, corpse: u32, day: u64) -> u64 {
    let mut x = (owner as u64) ^ ((owner >> 64) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ u64::from(corpse).wrapping_mul(0xbf58_476d_1ce4_e5b9) ^ day.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    x % 100
}

fn near_water(w: &dyn World, at: crate::core::Pos) -> bool {
    [[0, 0, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]].iter().any(|d| w.is_water([at[0] + d[0], at[1] + d[1], at[2] + d[2]]))
}

fn hot_dry(w: &dyn World, at: crate::core::Pos) -> bool {
    w.climate_at(at).is_some_and(|c| c.biome_t >= 1.5 && !c.raining)
}

impl Camp {
    /// Whether the body `id` is warm enough (a freezer room stops it) and may rise.
    fn corpse_can_rise(&self, w: &dyn World, id: u32, now: u64, after_hours: i32) -> bool {
        let Some(c) = self.corpses.iter().find(|c| c.id == id) else { return false };
        can_rise(c, now, self.temp_at(w, c.pos).unwrap_or(15.0), after_hours) && !self.corpse_aloft(c)
    }

    /// The body `corpse` stands up as `entity`: its block goes and its record is kept; `None` when it is gone.
    pub fn begin_rise(&mut self, w: &mut dyn World, corpse: u32, entity: u128) -> Option<&mut RisenRecord> {
        let k = self.corpses.iter().position(|c| c.id == corpse && c.placed && !self.corpse_aloft(c))?;
        let body = self.corpses.remove(k);
        if w.block(body.pos).id() == Some(crate::core::corpses::BLOCK) {
            let _ = w.clear_block(body.pos, crate::core::corpses::BLOCK);
        }
        self.risen.push(RisenRecord { camp_owner: self.owner, entity, corpse: body, phase: RisenPhase::Active });
        self.risen.last_mut()
    }

    /// The index of the record of the mob `entity`.
    pub fn risen_index(&self, entity: u128) -> Option<usize> {
        self.risen.iter().position(|r| r.entity == entity)
    }

    /// A risen mob of `person` stands at `at`: bonded colonists who see it are shaken.
    pub fn risen_seen(&mut self, person: u32, at: crate::core::Pos, now: u64) {
        let dead = crate::core::ColonistId(person);
        let seers: Vec<crate::core::ColonistId> = self
            .colonists
            .iter()
            .filter(|c| c.id != dead && c.prisoner.is_none() && !c.asleep && c.capacities().sight > 0.0)
            .filter(|c| self.rt.last_pos.get(&c.id).is_some_and(|p| (0..3).all(|i| (p[i] - at[i]).abs() <= SEE_RADIUS)))
            .filter(|c| self.bonded_to(c.id, dead))
            .map(|c| c.id)
            .collect();
        for id in seers {
            if let Some(i) = self.index(id) {
                let traits = self.colonists[i].traits.clone();
                self.colonists[i].thoughts.add(&super::SAW_RISEN_FRIEND, now, &traits);
            }
        }
    }

    /// Whether `a` was a friend, lover or kin of `b`.
    pub fn bonded_to(&self, a: crate::core::ColonistId, b: crate::core::ColonistId) -> bool {
        let score = self.index(a).and_then(|i| self.colonists[i].bonds.colonists.get(&b.0).copied()).unwrap_or(0);
        crate::core::kinship::relation(&self.kin, a, b).is_some() || matches!(crate::core::people::standing(score), crate::core::people::Standing::Friend | crate::core::people::Standing::Friendly)
    }

    /// The killed risen `entity` is the same body again at `pos` (it cannot rise again); its garments wait in limbo.
    pub fn risen_died(&mut self, entity: u128, pos: crate::core::Pos) -> bool {
        let Some(i) = self.risen_index(entity) else { return false };
        self.risen[i].begin_death();
        if self.risen[i].phase != RisenPhase::Dying {
            return false;
        }
        let apparel = std::mem::take(&mut self.risen[i].corpse.apparel);
        self.keep_in_limbo(apparel);
        match self.risen.remove(i).finish_death(pos) {
            Ok(body) => {
                self.corpses.push(body);
                true
            }
            Err(_) => false,
        }
    }

    /// The risen `entity` is turned back into its body at `pos` (Peaceful).
    pub fn risen_recovered(&mut self, entity: u128, pos: crate::core::Pos) -> bool {
        let Some(i) = self.risen_index(entity) else { return false };
        self.risen[i].begin_recovery();
        match self.risen.remove(i).finish_recovery(pos) {
            Ok(body) => {
                self.corpses.push(body);
                true
            }
            Err(back) => {
                self.risen.insert(i, back);
                false
            }
        }
    }
}

/// Takes what the body wore and held (its slots) out of its stacks, in `gear` order.
pub fn take_worn<S>(corpse: &mut Corpse, stacks: &mut Vec<S>) -> Vec<(crate::core::Slot, S)> {
    let mut out = Vec::new();
    for k in (0..corpse.gear.len().min(stacks.len())).rev() {
        if let Some(slot) = corpse.gear[k].slot {
            corpse.gear.remove(k);
            out.push((slot, stacks.remove(k)));
        }
    }
    out.reverse();
    out
}

/// Puts what a risen mob wore back with the rest of the body's stacks, so nothing is lost.
pub fn put_back<S>(corpse: &mut Corpse, stacks: &mut Vec<S>, worn: Vec<(crate::core::Slot, String, S)>) {
    for (slot, item, stack) in worn {
        stacks.insert(corpse.gear.len().min(stacks.len()), stack);
        corpse.gear.push(crate::core::corpses::Gear::from_slot(&item, slot));
    }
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
