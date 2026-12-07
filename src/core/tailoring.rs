//! Sewing orders (the colony sim's tailoring bills): the player orders garments at a tailor's hut or with
//! `/foundry tailor`, and a Tailor sews them one at a time at the bench: takes the materials from the
//! stockpile, crafts (the quality rolls from its skill, [`Camp::garment_crafted`]) and stores the piece.
//! Orders come before the unasked sewing, and the materials a waiting order needs are kept back from it.

use super::camp::{Camp, TaskKind};
use super::garments::{self, GarmentKind, Material};
use super::jobs::{Detail, Job, JobKey};
use super::{Counts, Pos};
use serde::{Deserialize, Serialize};

/// Pieces of one garment an order holds at most.
pub const MAX_PER_ORDER: u32 = 16;

/// One open order: `left` pieces of `item` still to sew.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SewOrder {
    pub id: u32,
    pub item: String,
    pub left: u32,
}

/// The camp's sewing orders, oldest first, one per garment.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SewBills {
    #[serde(default)]
    pub next: u32,
    #[serde(default)]
    pub orders: Vec<SewOrder>,
}

impl SewBills {
    /// Pieces of `item` on order.
    pub fn ordered(&self, item: &str) -> u32 {
        self.orders.iter().find(|o| o.item == item).map_or(0, |o| o.left)
    }
}

impl Camp {
    /// Orders `count` more of the garment (at most [`MAX_PER_ORDER`] waiting); the pieces now on order.
    pub fn order_garment(&mut self, kind: GarmentKind, material: Material, count: u32) -> u32 {
        let item = kind.item_id(material);
        if let Some(o) = self.sewing.orders.iter_mut().find(|o| o.item == item) {
            o.left = o.left.saturating_add(count).min(MAX_PER_ORDER);
            return o.left;
        }
        let left = count.min(MAX_PER_ORDER);
        if left > 0 {
            self.sewing.next += 1;
            self.sewing.orders.push(SewOrder { id: self.sewing.next, item, left });
        }
        left
    }

    /// Takes `count` pieces of the garment off its order; the pieces still on order.
    pub fn cancel_garment(&mut self, kind: GarmentKind, material: Material, count: u32) -> u32 {
        let item = kind.item_id(material);
        let Some(k) = self.sewing.orders.iter().position(|o| o.item == item) else { return 0 };
        let left = self.sewing.orders[k].left.saturating_sub(count);
        if left == 0 {
            self.sewing.orders.remove(k);
        } else {
            self.sewing.orders[k].left = left;
        }
        left
    }

    /// A job for every order the stock can start, and what is left of `stock` once every ordered
    /// piece is set aside (so the unasked sewing never eats the materials an order waits for).
    pub(crate) fn plan_sew_orders(&self, at: Pos, stock: &Counts, board: &mut Vec<Job>) -> Counts {
        let mut spare = stock.clone();
        for o in &self.sewing.orders {
            let Some(recipe) = garments::tailor_recipes().iter().find(|r| r.output == o.item) else { continue };
            if recipe.inputs.iter().all(|(i, n)| spare.get(i).copied().unwrap_or(0) >= *n) {
                board.push(Job { key: JobKey::SewOrder { order: o.id }, at, urgent: false, detail: Detail::Prepare { recipe: recipe.clone(), times: 1 } });
            }
            for (i, n) in &recipe.inputs {
                if let Some(have) = spare.get_mut(i) {
                    *have = have.saturating_sub(n.saturating_mul(o.left));
                }
            }
        }
        spare
    }

    /// Colonist `i` finished crafting `output`: if its task is a sewing order for it, one piece is done.
    pub(crate) fn sew_order_crafted(&mut self, i: usize, output: &str) {
        let Some(TaskKind::Job(JobKey::SewOrder { order })) = self.colonists[i].task.as_ref().map(|t| t.kind.clone()) else { return };
        let Some((kind, material)) = self.sewing.orders.iter().find(|o| o.id == order && o.item == output).and_then(|o| garments::parse_item_id(&o.item)) else { return };
        self.cancel_garment(kind, material, 1);
    }
}
