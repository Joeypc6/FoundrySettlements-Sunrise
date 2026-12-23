//! #236: orders for new armour, worked by a smith from stored materials.

use super::camp::{Camp, TaskKind};
use super::craft_permission::Station;
use super::jobs::{Detail, Job, JobKey};
use super::smith_orders::SMITHING_TABLE;
use super::{Slot, World};
use serde::{Deserialize, Serialize};

/// Pieces one order holds at most.
pub const MAX_PER_ORDER: u32 = 16;

/// `left` pieces of `item` still to make.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmourOrder {
    pub item: String,
    pub left: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmourOrders {
    #[serde(default)]
    pub orders: Vec<ArmourOrder>,
}

impl ArmourOrders {
    pub fn is_empty(&self) -> bool {
        self.orders.is_empty()
    }
}

impl Camp {
    /// Adds pieces to the order; the pieces now on order, 0 when `item` is not armour a recipe makes.
    pub fn order_make(&mut self, w: &dyn World, item: &str, count: u32) -> u32 {
        if Slot::of_armour(item).is_none() || w.recipes_making(item).is_empty() {
            return 0;
        }
        if let Some(o) = self
            .armour_orders
            .orders
            .iter_mut()
            .find(|o| o.item == item)
        {
            o.left = o.left.saturating_add(count).min(MAX_PER_ORDER);
            return o.left;
        }
        let left = count.min(MAX_PER_ORDER);
        if left > 0 {
            self.armour_orders.orders.push(ArmourOrder {
                item: item.to_owned(),
                left,
            });
        }
        left
    }

    /// Takes pieces off the order; the pieces still on order.
    pub fn cancel_make(&mut self, item: &str, count: u32) -> u32 {
        let Some(k) = self
            .armour_orders
            .orders
            .iter()
            .position(|o| o.item == item)
        else {
            return 0;
        };
        let left = self.armour_orders.orders[k].left.saturating_sub(count);
        if left == 0 {
            self.armour_orders.orders.remove(k);
        } else {
            self.armour_orders.orders[k].left = left;
        }
        left
    }

    /// One job per order the stock can start.
    pub(crate) fn plan_armour_orders(&mut self, w: &dyn World, board: &mut Vec<Job>) {
        if self.armour_orders.is_empty() {
            return;
        }
        let Some(at) = self
            .block_station_at(w, SMITHING_TABLE, &mut None)
            .or_else(|| self.rt.tables.first().copied())
        else {
            return;
        };
        let mut stock = self.craft_stock(w);
        for order in &self.armour_orders.orders {
            let key = JobKey::Craft {
                item: order.item.clone(),
            };
            if board.iter().any(|j| j.key == key) {
                continue;
            }
            let candidates = self
                .rt
                .craft_cache
                .entry(order.item.clone())
                .or_insert_with(|| w.recipes_making(&order.item));
            let Some(recipe) = candidates
                .iter()
                .filter(|c| c.station != Station::Furnace)
                .map(|c| &c.recipe)
                .find(|r| {
                    r.inputs
                        .iter()
                        .all(|(i, n)| stock.get(i).copied().unwrap_or(0) >= *n)
                })
                .cloned()
            else {
                continue;
            };
            for (item, n) in &recipe.inputs {
                if let Some(have) = stock.get_mut(item) {
                    *have = have.saturating_sub(*n);
                }
            }
            board.push(Job {
                key,
                at,
                urgent: false,
                detail: Detail::Prepare { recipe, times: 1 },
            });
        }
    }

    /// Colonist `i` crafted `output`: counts it off the armour order it worked.
    pub(crate) fn armour_order_crafted(&mut self, i: usize, output: &str) {
        let task = self.colonists[i].task.as_ref().map(|t| &t.kind);
        if matches!(task, Some(TaskKind::Job(JobKey::Craft { item })) if item == output) {
            self.cancel_make(output, 1);
        }
    }
}
