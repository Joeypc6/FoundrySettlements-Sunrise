//! Food in the pack: what eating gives (hunger, saturation, effects), keeping meals and restocking.

use super::camp::{Camp, Colonist, FULL, HUNGRY, Task, TaskKind, block_of};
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
                // Vanilla exhaustion, 4 to a food point of 5 camp hunger.
                self.colonists[i].drain_hunger(0.005 * (e.amplifier + 1) as f32 * e.ticks as f32 / 4.0 * 5.0);
            }
            w.apply_effect(id, e.id, e.ticks, e.amplifier);
        }
        for (effect, ticks) in stew {
            w.apply_effect(id, &effect, ticks, 0);
        }
    }

    /// A task that refills colonist `i`'s pack from a store at home, when stock can spare it.
    pub(crate) fn plan_restock(&mut self, i: usize, w: &dyn World, now: u64) -> Option<Task> {
        let c = &self.colonists[i];
        if c.prisoner.is_some() || c.child_until.is_some() || c.hunger < HUNGRY {
            return None;
        }
        let id = c.id;
        let hunger = c.hunger;
        let carried: u32 = w.cargo(id).iter().filter(|(k, _)| food::is_pack_meal(k)).map(|(_, n)| *n).sum();
        let want = u32::from(self.loadout_of(i).meals);
        // Refill from a third or less, so a single bite does not send it back.
        if want == 0 || carried > want / 3 {
            return None;
        }
        let here = block_of(w.colonist_pos(id)?);
        let stock: Vec<(Pos, String, u32)> = self
            .food_supply_containers(w)
            .into_iter()
            .flat_map(|p| w.container(p).unwrap_or_default().into_keys().map(move |k| (p, k)))
            .filter(|(_, k)| food::is_pack_meal(k) && food::pack_rank(k) == Some(0) && super::diet::takes(self, k, hunger))
            .map(|(p, k)| {
                let n = self.available(w, p, &k);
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
            .min_by_key(|(p, ..)| manhattan(*p, here))?;
        let count = n.min(want - carried);
        let stage = self.supply_take_stage(w, src, item.clone(), count);
        self.reserve(src, &item, count);
        Some(Task::new(TaskKind::Gear, vec![stage], vec![(src, item, count)], now))
    }
}
