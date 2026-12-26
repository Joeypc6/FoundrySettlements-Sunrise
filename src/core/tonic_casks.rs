//! DRUGS1 (#899): hearth mash put into a barrel of the settlement's stores is ale two days later.

use super::camp::Camp;
use super::timing::MC_DAY;
use super::tonics::{HEARTH_MASH, Tonic};
use super::{BlockView, Pos, World, manhattan};
use serde::{Deserialize, Serialize};

pub const FERMENT: u64 = 2 * MC_DAY;
pub const BARREL: &str = "minecraft:barrel";

/// One lot of mash in a barrel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cask {
    pub pos: Pos,
    pub count: u32,
    pub ready: u64,
}

fn is_barrel(w: &dyn World, p: Pos) -> bool {
    w.block(p).id() == Some(BARREL)
}

impl Camp {
    fn may_store(&self, w: &dyn World, p: Pos) -> bool {
        self.rt.stockpiles.contains(&p) && (!w.is_colony_storage(p) || self.may_use_colony_chest(w, p))
    }

    /// The nearest barrel to `near` that takes `item` for fermenting; `None` for anything but mash.
    pub(crate) fn mash_barrel(&self, w: &dyn World, item: &str, near: Pos) -> Option<Pos> {
        if item != HEARTH_MASH {
            return None;
        }
        let open = |p: &Pos| is_barrel(w, *p) && self.may_store(w, *p) && self.accepts(*p, item) && self.reachable(*p) && w.has_room(*p, item) && !self.rt.no_room.contains_key(&(*p, item.to_owned()));
        self.rt.stockpiles.iter().copied().filter(open).min_by_key(|p| manhattan(*p, near))
    }

    /// Notes the mash put into and taken out of the barrels and turns the ripe lots into ale.
    pub(crate) fn cask_pass(&mut self, w: &mut dyn World, now: u64) {
        let mut barrels: Vec<Pos> = self.rt.stockpiles.iter().copied().chain(self.casks.iter().map(|c| c.pos)).collect();
        barrels.sort_unstable();
        barrels.dedup();
        let stockpiles = &self.rt.stockpiles;
        self.rt.casks_missed.retain(|p| barrels.contains(p) && !stockpiles.contains(p));
        for p in barrels {
            // An unloaded barrel keeps its lots.
            if w.block(p) == BlockView::Unloaded {
                continue;
            }
            // A chunk just loaded: its barrels are no stock until the next plan has seen them.
            if is_barrel(w, p) && !self.rt.stockpiles.contains(&p) && self.rt.casks_missed.insert(p) {
                self.rt.replan = true;
                continue;
            }
            // One broken, taken off the stockpile or kept from the colony loses them.
            let ours = is_barrel(w, p) && self.may_store(w, p);
            let mash = if ours { w.container(p).and_then(|held| held.get(HEARTH_MASH).copied()).unwrap_or(0) } else { 0 };
            let known: u32 = self.casks.iter().filter(|c| c.pos == p).map(|c| c.count).sum();
            if mash > known {
                self.casks.push(Cask { pos: p, count: mash - known, ready: now + FERMENT });
            }
            // What was taken out came from the newest lots.
            let mut gone = known.saturating_sub(mash);
            for c in self.casks.iter_mut().rev().filter(|c| c.pos == p) {
                let n = gone.min(c.count);
                c.count -= n;
                gone -= n;
            }
            self.casks.retain(|c| c.count > 0);
            let ripe: u32 = self.casks.iter().filter(|c| c.pos == p && now >= c.ready).map(|c| c.count).sum();
            if ripe > 0 && w.stock_exchange(&[(p, HEARTH_MASH.to_owned(), ripe)], &[(p, Tonic::HearthAle.item().to_owned(), ripe)]) {
                self.casks.retain(|c| c.pos != p || now < c.ready);
            }
        }
    }
}
