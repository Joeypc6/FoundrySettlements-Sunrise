//! M1-work-orders: the work-order list's order (priority up/down, cancel with a second click, the builder)
//! and the chat lines of `/foundry orders`. The window is `ui::orders`. The model is B3-construction's
//! (`BuildOrder.priority/kind/stage/claimed_by`).

use super::camp::{BuildOrder, Camp, TaskKind};
use super::jobs::JobKey;
use super::screens::Live;
use super::{Line, Pos};
use crate::line;

/// Ticks a cancel stays armed for its confirming click (5 seconds).
pub const CONFIRM_TICKS: u64 = 100;
/// The list's priority range (MineColonies' plus and minus buttons).
pub const MIN_PRIORITY: i32 = -9;
pub const MAX_PRIORITY: i32 = 99;

/// What a cancel click did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cancel {
    /// First click: asks for another.
    Armed,
    /// Second click: the order is gone.
    Done,
    /// No such open order.
    Missing,
}

/// The unfinished orders, highest priority first, then by id.
pub fn sorted(camp: &Camp) -> Vec<&BuildOrder> {
    let mut list: Vec<&BuildOrder> = camp.orders.iter().filter(|o| !o.done).collect();
    list.sort_by_key(|o| (std::cmp::Reverse(o.rank()), o.id));
    list
}

/// The first item of the order's bill the camp still lacks, with how many.
pub fn first_missing(camp: &Camp, order: &BuildOrder) -> Option<(String, u32)> {
    if camp.rt.last_plan.is_some() {
        return camp.order_missing(order.id).first().cloned();
    }
    order.blueprint.bill().into_iter().find_map(|(item, n)| {
        let need = camp.rt.build_need.get(&item).copied().unwrap_or(0);
        (need > 0).then(|| (item, n.min(need)))
    })
}

/// The builder's name, if the order is claimed.
pub(crate) fn builder(camp: &Camp, order: &BuildOrder) -> Option<(super::ColonistId, String)> {
    let id = order.claimed_by?;
    camp.index(id).map(|i| (id, camp.colonists[i].name.clone()))
}

/// The order's heading: "#id name (level n)".
pub(crate) fn title(order: &BuildOrder) -> Line {
    let label = order.blueprint.name.replace('_', " ");
    match order.blueprint.workplace() {
        Some((_, tier)) => line!("screen.foundry_settlements.wo_name_level", "#%s %s (level %s)", order.id, label, tier),
        None => line!("screen.foundry_settlements.wo_name", "#%s %s", order.id, label),
    }
}

pub(crate) fn armed(camp: &Camp, id: u32) -> bool {
    let now = camp.rt.last_tick.unwrap_or(0);
    matches!(camp.rt.cancel_armed, Some((a, t)) if a == id && now <= t + CONFIRM_TICKS)
}

/// A priority button: one step up or down; the list clamps to -9..=99. Returns the new value.
pub fn step_priority(camp: &mut Camp, id: u32, up: bool) -> Option<i32> {
    let now = camp.orders.iter().find(|o| o.id == id && !o.done)?.priority;
    camp.set_priority(id, (now + if up { 1 } else { -1 }).clamp(MIN_PRIORITY, MAX_PRIORITY)).ok()
}

/// A click on an order's barrier: the first arms it, a second on the same one within 5 seconds cancels.
pub fn click_cancel(camp: &mut Camp, id: u32) -> Cancel {
    if !camp.orders.iter().any(|o| o.id == id && !o.done) {
        return Cancel::Missing;
    }
    let now = camp.rt.last_tick.unwrap_or(0);
    if armed(camp, id) {
        camp.rt.cancel_armed = None;
        return if camp.cancel_by_player(id) { Cancel::Done } else { Cancel::Missing };
    }
    camp.rt.cancel_armed = Some((id, now));
    Cancel::Armed
}

fn job_order(key: &JobKey) -> Option<u32> {
    match key {
        JobKey::Place { order, .. } | JobKey::Deliver { order, .. } | JobKey::Clear { order, .. } | JobKey::Fill { order, .. } => Some(*order),
        _ => None,
    }
}

impl Camp {
    /// Cancels an open order: the parts not yet placed are dropped, blocks already placed stay, the
    /// plot is released, a cancelled upgrade leaves the previous level standing, the colonists on its
    /// jobs stop (what they carry is put away when they are idle) and what its staging container holds
    /// goes back to the stockpile on the next tick.
    pub fn cancel_order(&mut self, id: u32) -> bool {
        let Some(at) = self.orders.iter().position(|o| o.id == id && !o.done) else { return false };
        let order = self.orders.remove(at);
        self.rt.build_supply.release_order(id);
        self.forget_demand(id);
        if let Some(staging) = order.staging {
            self.rt.returns.push(staging);
        }
        for wp in &mut self.workplaces {
            if wp.upgrading == Some(id) {
                wp.upgrading = None;
            }
        }
        let on_it = |k: &JobKey| job_order(k) == Some(id);
        for i in 0..self.colonists.len() {
            let hit = self.colonists[i].task.as_ref().is_some_and(|t| matches!(&t.kind, TaskKind::Job(k) if on_it(k)) || t.extra.iter().any(on_it));
            if hit {
                self.abort(i);
            }
        }
        self.rt.board.retain(|j| !on_it(&j.key));
        self.rt.last_plan = None;
        true
    }

    /// Moves what cancelled orders left in their staging containers back to the stockpile.
    pub(super) fn pay_returns(&mut self, w: &mut dyn super::World) {
        if self.rt.returns.is_empty() {
            return;
        }
        let stockpiles = self.rt.stockpiles.clone();
        for from in std::mem::take(&mut self.rt.returns) {
            for (item, n) in w.container(from).unwrap_or_default() {
                let mut left = w.stock_take(from, &item, n).min(n);
                for &p in stockpiles.iter().filter(|p| **p != from) {
                    if left == 0 {
                        break;
                    }
                    left -= w.stock_give(p, &item, left).min(left);
                }
                if let (true, Some(&p)) = (left > 0, stockpiles.first()) {
                    left = left.saturating_sub(w.stock_spill(p, &item, left));
                }
                if left > 0 {
                    let left = left.saturating_sub(w.stock_give(from, &item, left));
                    if left > 0 {
                        self.drop_or_queue(w, from, &item, left);
                    }
                }
            }
        }
    }
}

/// The list as chat lines (`/foundry orders`).
pub fn lines(camp: &Camp, live: &Live) -> Vec<Line> {
    let list = sorted(camp);
    if list.is_empty() {
        return vec![line!("message.foundry_settlements.wo_none", "No open orders.")];
    }
    list.into_iter()
        .map(|o| {
            let (placed, total) = live.orders.iter().find(|x| x.0 == o.id).map_or((0, o.blueprint.parts.len() as u32), |x| (x.1, x.2));
            let who = builder(camp, o).map_or_else(|| line!("screen.foundry_settlements.wo_waiting", "Waiting for a builder"), |(_, n)| line!("screen.foundry_settlements.wo_builder", "Builder: %s", n));
            line!("message.foundry_settlements.wo_row", "#%s %s [%s, %s %s/%s, priority %s] %s", o.id, o.blueprint.name.replace('_', " "), o.kind.title(), o.stage.title(), placed, total, o.priority, who)
        })
        .collect()
}
