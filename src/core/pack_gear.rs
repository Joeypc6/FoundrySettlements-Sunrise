//! What of its pack a colonist keeps and what it puts away: gear it picked up and has no use for goes to stock.

use std::collections::{BTreeMap, BTreeSet};

use super::camp::{Camp, keeps, keeps_profiled_melee, melee_rank};
use super::fire_fighting::{BUCKET, WATER_BUCKET};
use super::hostility::Response;
use super::ranged::{AMMO, BUNDLE, is_ranged};
use super::{Counts, Slot, ToolKind, Work, World, gear_rank};

/// One armour slot as gear planning ranks it: clean beats tainted, then the material.
pub(crate) struct ArmourSlot<'a> {
    /// What it wears there.
    pub have: Option<(bool, u32)>,
    /// The best piece its pack holds that it may put on.
    pub carried: Option<((bool, u32), &'a String)>,
}

fn work_tools(work: Option<Work>) -> &'static [ToolKind] {
    match work {
        Some(Work::Mine) => &[ToolKind::Pickaxe, ToolKind::Shovel],
        Some(Work::Lumber) => &[ToolKind::Axe],
        Some(Work::Farm) => &[ToolKind::Hoe],
        Some(Work::Ranch) => &[ToolKind::Shears],
        Some(Work::Fish) => &[ToolKind::Rod],
        _ => &[],
    }
}

impl Camp {
    /// How colonist `i` ranks an armour piece; `None` for a tainted one its outfit forbids.
    pub(crate) fn armour_value(&self, i: usize, w: &dyn World, clean: bool, item: &str) -> Option<(bool, u32)> {
        (clean || self.colonists[i].outfit.allow_tainted).then(|| (clean, w.armour_rank(item)))
    }

    /// `None` where no armour from stock or pack goes: no foot for a boot, or a head or elytra put on by hand.
    pub(crate) fn armour_slot<'a>(&self, i: usize, w: &dyn World, slot: Slot, worn: &BTreeMap<Slot, String>, tainted: &BTreeSet<Slot>, cargo: &'a Counts) -> Option<ArmourSlot<'a>> {
        let c = &self.colonists[i];
        // BN2: no boots without a foot to wear them, no leggings without a leg.
        if !super::body_look::can_wear(&c.body, slot) || worn.get(&slot).is_some_and(|a| Slot::of_curio(a).is_some()) {
            return None;
        }
        let have = worn.get(&slot).map(|a| (!tainted.contains(&slot), w.armour_rank(a)));
        let carried = cargo
            .iter()
            .filter(|(k, _)| Slot::of_armour(k) == Some(slot))
            .filter_map(|(k, n)| Some((self.armour_value(i, w, *n > w.tainted_cargo(c.id, k), k)?, k)))
            .max();
        Some(ArmourSlot { have, carried })
    }

    /// The gear colonist `i` holds on to in its pack: armour it is about to put on, its work's tools, the weapon it
    /// switches to and that weapon's arrows. Every other piece is spare.
    fn gear_to_keep(&self, i: usize, w: &dyn World, cargo: &Counts) -> Counts {
        let c = &self.colonists[i];
        let worn = w.equipment(c.id);
        let held = worn.get(&Slot::MainHand);
        let mut keep = Counts::new();
        let mut one = |item: &str| {
            keep.insert(item.to_owned(), 1);
        };
        let tainted = w.tainted_worn(c.id);
        for slot in Slot::ARMOUR {
            let Some(s) = self.armour_slot(i, w, slot, &worn, &tainted, cargo) else { continue };
            if let Some((_, item)) = s.carried.filter(|(rank, _)| Some(*rank) > s.have) {
                one(item);
            }
        }
        for kind in work_tools(c.hired) {
            if held.is_some_and(|h| kind.matches(h)) {
                continue;
            }
            if let Some(item) = cargo.keys().filter(|k| kind.matches(k)).max_by_key(|k| gear_rank(k)) {
                one(item);
            }
        }
        if c.hired == Some(Work::Firefight) {
            for bucket in [BUCKET, WATER_BUCKET].into_iter().filter(|b| cargo.contains_key(*b)) {
                one(bucket);
            }
        }
        // With threats about, whoever would attack them keeps what it has to do it with.
        let fighter = c.drafted || c.guards() || c.hired == Some(Work::Hunt) || (!self.rt.threats.is_empty() && self.response_of(c) == Response::Attack);
        let stowed = w.stowed_ranged(c.id);
        let bow_in_hand = held.is_some_and(|h| is_ranged(w, h));
        let has_bow = bow_in_hand || stowed.is_some();
        let blade_in_hand = held.filter(|_| !bow_in_hand).and_then(|h| melee_rank(w, h));
        // The bow it put aside for a blade is still its weapon.
        if let Some(bow) = stowed.as_ref().filter(|b| cargo.contains_key(*b)) {
            one(bow);
        }
        // A blade beside the bow, or for a fighter a better one than it holds.
        if fighter || has_bow {
            let best = cargo.keys().filter(|k| !is_ranged(w, k)).filter_map(|k| melee_rank(w, k).map(|rank| (rank, k))).max();
            if let Some((rank, item)) = best {
                if blade_in_hand.is_none_or(|held| rank > held) {
                    one(item);
                }
            }
        }
        let mut shoots = has_bow;
        // A bow for a fighter with neither a bow nor a blade in hand.
        if fighter && !has_bow && blade_in_hand.is_none() {
            if let Some(bow) = cargo.keys().find(|k| is_ranged(w, k)) {
                one(bow);
                shoots = true;
            }
        }
        if fighter || shoots {
            let mut room = BUNDLE;
            for (arrow, n) in AMMO.into_iter().filter_map(|a| cargo.get(a).map(|n| (a, *n))) {
                let kept = room.min(n);
                if kept > 0 {
                    keep.insert(arrow.to_owned(), kept);
                    room -= kept;
                }
            }
        }
        keep
    }

    /// What colonist `i` has no use for in its pack, gear included. A prisoner keeps all its gear.
    pub(crate) fn unwanted_cargo(&self, i: usize, w: &dyn World) -> Counts {
        let c = &self.colonists[i];
        let cargo = w.cargo(c.id);
        if cargo.is_empty() {
            return cargo;
        }
        if c.prisoner.is_some() {
            let gear = |k: &str| keeps(k, c.hired, c.guards()) || self.keeps_ranged(i, w, k) || keeps_profiled_melee(w, k, c.hired, c.guards());
            return cargo.into_iter().filter(|(k, _)| !gear(k)).collect();
        }
        let keep = self.gear_to_keep(i, w, &cargo);
        cargo
            .into_iter()
            .filter_map(|(item, n)| {
                let n = n.saturating_sub(keep.get(&item).copied().unwrap_or(0));
                (n > 0).then_some((item, n))
            })
            .collect()
    }
}
