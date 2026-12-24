//! Food in the pack: what eating gives (hunger, saturation, effects), keeping meals and restocking.

use super::camp::{Camp, Colonist, FULL, HUNGRY, Task, TaskKind, block_of};
use super::jobs::Stage;
use super::food::{self, PACK_MEALS};
use super::{Counts, Pos, World, manhattan};

/// A food store this close is eaten from, and refills the pack.
pub const HOME_RANGE: u32 = 24;

impl Colonist {
    /// Adds hunger and saturation (camp scale); saturation never passes hunger, as for a player.
    pub(crate) fn feed(&mut self, hunger: f32, saturation: f32) {
        self.hunger = (self.hunger + hunger).min(FULL);
        self.saturation = (self.saturation + saturation).min(self.hunger);
    }

    /// Uses saturation up before hunger.
    pub(crate) fn drain_hunger(&mut self, amount: f32) {
        let spared = amount.min(self.saturation);
        self.hunger = (self.hunger - (amount - spared)).max(0.0);
        self.saturation = (self.saturation - spared).min(self.hunger);
    }
}

/// Hunger an active hunger effect takes per tick and level: exhaustion 0.005, 4 to a food point of 5 camp hunger.
const HUNGER_EFFECT_PER_TICK: f32 = 0.005 / 4.0 * 5.0;

impl Colonist {
    /// Starts a hunger effect; as for a player, a stronger one or a longer one of equal strength replaces it.
    fn start_hunger_effect(&mut self, ticks: u32, amplifier: u8) {
        if self.hunger_effect.is_none_or(|(left, amp)| amplifier > amp || (amplifier == amp && ticks > left)) {
            self.hunger_effect = Some((ticks, amplifier));
        }
    }

    /// Drains what the running hunger effect takes over `ticks`.
    pub(crate) fn tick_hunger_effect(&mut self, ticks: u32) {
        let Some((left, amplifier)) = self.hunger_effect else { return };
        let used = ticks.min(left);
        self.drain_hunger(HUNGER_EFFECT_PER_TICK * f32::from(amplifier + 1) * used as f32);
        self.hunger_effect = (left > used).then_some((left - used, amplifier));
    }
}

/// Leaves up to `room` meals out of what a colonist is about to put away.
pub(crate) fn keep_pack(cargo: &mut Counts, mut room: u32) {
    cargo.retain(|item, n| {
        if food::is_pack_meal(item) {
            let kept = room.min(*n);
            room -= kept;
            *n -= kept;
        }
        *n > 0
    });
}

impl Camp {
    /// The effects of the `item` colonist `i` just ate; `stew` are those its stack carried.
    pub(crate) fn food_effects(&mut self, i: usize, w: &mut dyn World, item: &str, stew: Vec<(String, i32)>) {
        let id = self.colonists[i].id;
        for e in food::effects(item) {
            if e.chance < 1.0 && !self.colonists[i].body_rng.chance(e.chance) {
                continue;
            }
            if e.id == "minecraft:hunger" {
                self.colonists[i].start_hunger_effect(e.ticks.max(0) as u32, e.amplifier.clamp(0, 254) as u8);
            }
            w.apply_effect(id, e.id, e.ticks, e.amplifier);
        }
        for (effect, ticks) in stew {
            // The game's saturation effect only feeds players: one food point and two saturation a tick.
            if effect == "minecraft:saturation" {
                let points = ticks.max(0) as f32 * 5.0;
                self.colonists[i].feed(points, points * 2.0);
            }
            w.apply_effect(id, &effect, ticks, 0);
        }
    }

    /// The meals colonist `i`'s pack lacks and a store at home can spare.
    fn meals_to_fetch(&self, i: usize, w: &dyn World) -> Option<(Pos, String, u32)> {
        let c = &self.colonists[i];
        if c.prisoner.is_some() || c.child_until.is_some() || c.hunger < HUNGRY {
            return None;
        }
        let id = c.id;
        let hunger = c.hunger;
        let carried: u32 = w.cargo(id).iter().filter(|(k, _)| food::is_pack_meal(k)).map(|(_, n)| *n).sum();
        let want = u32::from(self.loadout_of(i).meals);
        // Refill from a third or less, so a single bite does not send it back.
        if want == 0 || carried > want / 3 || w.cargo_free_slots(id) == 0 {
            return None;
        }
        let here = block_of(w.colonist_pos(id)?);
        let stock: Vec<(Pos, String, u32)> = self
            .food_supply_containers(w)
            .into_iter()
            .flat_map(|p| self.contents(w, p).unwrap_or_default().into_keys().map(move |k| (p, k)))
            .filter(|(_, k)| food::is_pack_meal(k) && food::pack_rank(k) == Some(0) && super::diet::takes(self, k, hunger))
            .map(|(p, k)| {
                let n = self.available(w, p, &k).min(self.seed_spare(w, &k));
                (p, k, n)
            })
            .filter(|(_, _, n)| *n > 0)
            .collect();
        // Only a surplus is pocketed: the colony's shared meals come first.
        if stock.iter().map(|s| s.2).sum::<u32>() <= self.colonists.len() as u32 * PACK_MEALS {
            return None;
        }
        let (src, item, n) = stock
            .into_iter()
            .filter(|(p, ..)| manhattan(*p, here) <= HOME_RANGE && !self.rt.reach.blocks(id, *p) && !self.rt.no_path.contains_key(&(id, *p)))
            .filter(|(p, ..)| !super::infest::forbids(self, c, *p))
            .min_by_key(|(p, ..)| manhattan(*p, here))?;
        Some((src, item, n.min(want - carried)))
    }

    /// A task that refills colonist `i`'s pack from a store at home, when stock can spare it.
    pub(crate) fn plan_restock(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let (src, item, count) = self.meals_to_fetch(i, w)?;
        let stage = self.supply_take_stage(w, src, item.clone(), count);
        self.reserve(src, &item, count);
        super::infest::hive_free(self, i, Task::new(TaskKind::Gear, vec![stage], vec![(src, item, count)], now))
    }

    /// Refills the pack before a job away from the food stores, so a colonist with steady work is not left without.
    pub(crate) fn restock_meals(&self, i: usize, w: &dyn World, job_at: Pos, planned: &[Stage], stages: &mut Vec<Stage>, reserved: &mut Vec<(Pos, String, u32)>) {
        let Some((src, item, count)) = self.meals_to_fetch(i, w) else { return };
        let loads = planned.iter().chain(stages.iter()).filter(|s| matches!(s.action, super::jobs::Action::Take { .. } | super::jobs::Action::TakeSturdiest { .. } | super::jobs::Action::PickUp { .. })).count();
        if w.cargo_free_slots(self.colonists[i].id) <= loads {
            return;
        }
        if manhattan(src, job_at) <= HOME_RANGE || reserved.iter().any(|r| r.0 == src && r.1 == item) {
            return;
        }
        stages.push(Stage { optional: true, ..self.supply_take_stage(w, src, item.clone(), count) });
        reserved.push((src, item, count));
    }
}
