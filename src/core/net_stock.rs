//! NET11: the colony's AE2 network as stock, reached through the terminals of its networked huts.

use super::camp::Camp;
use super::{BlockView, ColonistId, Counts, Pos, Reason, World, manhattan};
use std::collections::BTreeSet;

/// Reservation key for everything in the network, so all terminals share one count.
pub const POOL: Pos = [i32::MIN; 3];
/// Ticks between two reads of the network list.
pub const REFRESH: u64 = 20;

#[derive(Clone, Debug, Default)]
pub struct NetStock {
    /// The network's plain items at the last read.
    pub items: Counts,
    /// Terminals that answered at the last read.
    pub ready: Vec<Pos>,
    /// Every terminal position seen since load: a position here is never read as a chest.
    pub seen: BTreeSet<Pos>,
    pub read: Option<u64>,
}

impl Camp {
    pub(crate) fn refresh_network(&mut self, w: &mut dyn World, now: u64) {
        if self
            .rt
            .net
            .read
            .is_some_and(|t| now >= t && now - t < REFRESH)
        {
            return;
        }
        self.rt.net.read = Some(now);
        let terminals: Vec<Pos> = if self.network_online() {
            self.workplaces
                .iter()
                .filter_map(|wp| self.network_terminal(wp.station))
                .collect()
        } else {
            Vec::new()
        };
        // A terminal that was taken away is an ordinary place again.
        self.rt.net.seen.retain(|&p| match w.block(p) {
            BlockView::Unloaded => true,
            view => view.id() == Some(super::net_hub::TERMINAL_BLOCK),
        });
        self.rt.net.seen.extend(terminals.iter().copied());
        self.rt.net.ready = terminals
            .into_iter()
            .filter(|t| w.network_ready(*t))
            .collect();
        self.rt.net.items = match self.rt.net.ready.first() {
            Some(&t) => w.network_items(t),
            None => Counts::new(),
        };
    }

    pub(crate) fn is_terminal(&self, p: Pos) -> bool {
        self.rt.net.seen.contains(&p)
    }

    /// A stockpile container or a network terminal.
    pub(crate) fn is_stock(&self, p: Pos) -> bool {
        self.rt.stockpiles.contains(&p) || self.is_terminal(p)
    }

    /// The terminals a colonist may fetch from: its own hut's, else every one that answers.
    pub(crate) fn source_terminals(&self) -> Vec<Pos> {
        match self.rt.acting.and_then(|id| self.hut_terminal(id)) {
            Some(t) => vec![t],
            None => self.rt.net.ready.clone(),
        }
    }

    pub(crate) fn pool(&self, p: Pos) -> Pos {
        if self.is_terminal(p) { POOL } else { p }
    }

    /// The terminal of colonist `id`'s own hut, while it answers.
    pub(crate) fn hut_terminal(&self, id: ColonistId) -> Option<Pos> {
        let workplace = self.colonists.iter().find(|c| c.id == id)?.workplace?;
        let station = self
            .workplaces
            .iter()
            .find(|wp| wp.id == workplace)?
            .station;
        self.network_terminal(station)
            .filter(|t| self.rt.net.ready.contains(t))
    }

    /// Where the acting colonist (or the camp) reaches the network: its own hut first.
    pub(crate) fn net_access(&self) -> Option<Pos> {
        self.rt
            .acting
            .and_then(|id| self.hut_terminal(id))
            .or_else(|| self.rt.net.ready.first().copied())
    }

    /// The stockpiles, and the network once.
    pub(crate) fn stock_places(&self) -> impl Iterator<Item = Pos> + '_ {
        self.rt.stockpiles.iter().copied().chain(self.net_access())
    }

    /// Adds the network's items to a count of the stockpiles.
    pub(crate) fn add_network(&self, have: &mut Counts) {
        for (item, n) in &self.rt.net.items {
            let total = have.entry(item.clone()).or_default();
            *total = total.saturating_add(*n);
        }
    }

    /// How much of `item` the container or terminal at `p` holds.
    pub(crate) fn held(&self, w: &dyn World, p: Pos, item: &str) -> u32 {
        if self.is_terminal(p) {
            return if self.rt.net.ready.contains(&p) {
                self.rt.net.items.get(item).copied().unwrap_or(0)
            } else {
                0
            };
        }
        w.container(p)
            .and_then(|c| c.get(item).copied())
            .unwrap_or(0)
    }

    /// What the container or terminal at `p` holds.
    pub(crate) fn contents(&self, w: &dyn World, p: Pos) -> Option<Counts> {
        if self.is_terminal(p) {
            return self
                .rt
                .net
                .ready
                .contains(&p)
                .then(|| self.rt.net.items.clone());
        }
        w.container(p)
    }

    /// The terminal colonist `id` stores `item` in: its own hut's, unless the network just refused it.
    pub(crate) fn net_store(&self, id: ColonistId, item: &str) -> Option<Pos> {
        let t = self.hut_terminal(id)?;
        let full = self.rt.no_room.contains_key(&(t, item.to_owned()));
        (!full
            && !super::part_spoil::is_loose_part(item)
            && self.accepts(t, item)
            && self.reachable(t))
        .then_some(t)
    }

    /// Where colonist `id` takes what it made at `at`: its networked hut, else the nearest stockpile with room.
    pub(crate) fn product_store(&self, w: &dyn World, id: ColonistId, item: &str, at: Pos) -> Option<Pos> {
        self.net_store(id, item).or_else(|| {
            let mut all: Vec<Pos> = self.rt.stockpiles.iter().copied().filter(|p| !self.hive_hides(*p)).collect();
            all.sort_by_key(|p| manhattan(*p, at));
            let room = |p: &Pos| !self.rt.no_room.contains_key(&(*p, item.to_owned())) && w.has_room(*p, item);
            all.iter().copied().find(room).or(all.first().copied())
        })
    }

    pub(crate) fn take_network(
        &mut self,
        w: &mut dyn World,
        id: ColonistId,
        at: Pos,
        item: &str,
        n: u32,
    ) -> Result<u32, Reason> {
        let got = w.network_take(id, at, item, n)?;
        self.net_took(item, got);
        Ok(got)
    }

    pub(crate) fn put_network(
        &mut self,
        w: &mut dyn World,
        id: ColonistId,
        at: Pos,
        item: &str,
        n: u32,
    ) -> Result<u32, Reason> {
        let moved = w.network_put(id, at, item, n)?;
        if moved > 0 {
            let held = self.rt.net.items.entry(item.to_owned()).or_default();
            *held = held.saturating_add(moved);
        }
        Ok(moved)
    }

    /// The stockpiles and the network once, only those the camp may use for `item`; a double chest counts once.
    pub(crate) fn open_stock(&self, w: &dyn World, item: &str) -> Vec<Pos> {
        self.supply_containers(w).into_iter().filter(|p| self.is_stock(*p) && self.takeable(*p, item)).collect()
    }

    /// Unreserved `item` at a place of the open stock; what is set aside at a chest's other half counts too.
    pub(crate) fn open_count(&self, w: &dyn World, p: Pos, item: &str) -> u32 {
        let free = self.available(w, p, item);
        if free == 0 || self.is_terminal(p) || !w.is_colony_storage(p) {
            return free;
        }
        let others = w.storage_members(p).into_iter().filter(|m| *m != p);
        free.saturating_sub(others.map(|m| self.held(w, m, item).saturating_sub(self.available(w, m, item))).sum())
    }

    /// Takes `n` unreserved `item` out of the open stock for good; the count taken.
    pub(crate) fn spend_stock(&mut self, w: &mut dyn World, item: &str, n: u32) -> u32 {
        let mut left = n;
        for p in self.open_stock(w, item) {
            let want = self.open_count(w, p, item).min(left);
            if want == 0 {
                continue;
            }
            left -= if self.is_terminal(p) {
                let got = w.network_remove(p, item, want).min(want);
                self.net_took(item, got);
                got
            } else {
                w.stock_take(p, item, want).min(want)
            };
        }
        n - left
    }

    /// Puts up to `n` of `item` into the open stock; the count that found room.
    pub(crate) fn store_stock(&mut self, w: &mut dyn World, item: &str, n: u32) -> u32 {
        let mut left = n;
        for p in self.open_stock(w, item) {
            if left == 0 {
                break;
            }
            if !self.accepts(p, item) {
                continue;
            }
            left -= self.put_stock(w, p, item, left);
        }
        n - left
    }

    /// Puts up to `n` of `item` into the chest or network at `p`; the count that found room.
    pub(crate) fn put_stock(&mut self, w: &mut dyn World, p: Pos, item: &str, n: u32) -> u32 {
        if !self.is_terminal(p) {
            return w.stock_give(p, item, n).min(n);
        }
        let got = w.network_add(p, item, n).min(n);
        if got > 0 {
            let held = self.rt.net.items.entry(item.to_owned()).or_default();
            *held = held.saturating_add(got);
        }
        got
    }

    /// Keeps the cached list true after a take; nothing moved means the item is gone.
    pub(crate) fn net_took(&mut self, item: &str, got: u32) {
        let Some(n) = self.rt.net.items.get_mut(item) else {
            return;
        };
        *n = if got == 0 { 0 } else { n.saturating_sub(got) };
        if *n == 0 {
            self.rt.net.items.remove(item);
        }
    }
}
