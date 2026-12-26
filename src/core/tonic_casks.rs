//! DRUGS1 (#899): hearth mash put into a barrel of the settlement's stores is ale two days later.

use super::camp::Camp;
use super::timing::MC_DAY;
use super::tonics::{HEARTH_MASH, Tonic};
use super::{Pos, World};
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
    /// Leaves only the barrels of `stores` for mash, if there is any.
    pub(crate) fn mash_to_barrels(&self, w: &dyn World, item: &str, stores: &mut Vec<Pos>) {
        if item == HEARTH_MASH && stores.iter().any(|p| is_barrel(w, *p)) {
            stores.retain(|p| is_barrel(w, *p));
        }
    }

    /// Notes the mash put into and taken out of the barrels and turns the ripe lots into ale.
    pub(crate) fn cask_pass(&mut self, w: &mut dyn World, now: u64) {
        let mut barrels: Vec<Pos> = self.rt.stockpiles.iter().copied().chain(self.casks.iter().map(|c| c.pos)).collect();
        barrels.sort_unstable();
        barrels.dedup();
        for p in barrels {
            // An unloaded barrel keeps its lots.
            let Some(held) = w.container(p) else { continue };
            let mash = if is_barrel(w, p) { held.get(HEARTH_MASH).copied().unwrap_or(0) } else { 0 };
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
