//! Loom orders: the player orders banners with a pattern layer in a dye colour; a Tailor takes a banner, the
//! dye and (for patterns that need one) the pattern item from the stockpile, works a real colony loom and stores
//! the banner. The pattern item is not used up, as in the game.

use super::camp::{Camp, TaskKind};
use super::jobs::{Detail, Job, JobKey};
use super::{LoomRecipe, Recipe, RecipeExecution, World};
use serde::{Deserialize, Serialize};

/// Banners one order holds at most.
pub const MAX_PER_ORDER: u32 = 16;

/// The sixteen dye colours a layer can take.
pub const COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// `left` banners still to get the `pattern` layer in `color`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoomOrder {
    pub id: u32,
    pub pattern: String,
    pub color: String,
    pub left: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoomBills {
    #[serde(default)]
    pub next: u32,
    #[serde(default)]
    pub orders: Vec<LoomOrder>,
}

impl LoomBills {
    pub fn is_empty(&self) -> bool {
        self.orders.is_empty() && self.next == 0
    }
}

fn is_banner(item: &str) -> bool {
    item.starts_with("minecraft:") && item.ends_with("_banner")
}

impl Camp {
    /// Orders `count` more banners with this layer (at most [`MAX_PER_ORDER`] waiting); the banners now on order.
    pub fn order_banner(&mut self, pattern: &str, color: &str, count: u32) -> u32 {
        if let Some(o) = self
            .looming
            .orders
            .iter_mut()
            .find(|o| o.pattern == pattern && o.color == color)
        {
            o.left = o.left.saturating_add(count).min(MAX_PER_ORDER);
            return o.left;
        }
        let left = count.min(MAX_PER_ORDER);
        if left > 0 && COLORS.contains(&color) {
            self.looming.next += 1;
            self.looming.orders.push(LoomOrder {
                id: self.looming.next,
                pattern: pattern.to_owned(),
                color: color.to_owned(),
                left,
            });
            return left;
        }
        0
    }

    /// Takes `count` banners off the order; the banners still on order.
    pub fn cancel_banner(&mut self, pattern: &str, color: &str, count: u32) -> u32 {
        let Some(k) = self
            .looming
            .orders
            .iter()
            .position(|o| o.pattern == pattern && o.color == color)
        else {
            return 0;
        };
        let left = self.looming.orders[k].left.saturating_sub(count);
        if left == 0 {
            self.looming.orders.remove(k);
        } else {
            self.looming.orders[k].left = left;
        }
        left
    }

    /// Banners the orders may use: in stock and without patterns, a name or any other component change.
    fn plain_banners(&self, w: &dyn World, stock: &super::Counts) -> super::Counts {
        let mut plain = super::Counts::new();
        for p in self.supply_containers(w).into_iter().filter(|p| self.rt.stockpiles.contains(p)) {
            for item in w.plain_container(p).unwrap_or_default().into_keys().filter(|i| is_banner(i)) {
                *plain.entry(item.clone()).or_default() += self.available_plain(w, p, &item);
            }
        }
        for (item, n) in plain.iter_mut() {
            *n = (*n).min(stock.get(item).copied().unwrap_or(0));
        }
        plain
    }

    /// One job per order the stock can start (one banner each, so the kept pattern item is fetched once per trip).
    pub(crate) fn plan_loom_orders(&self, w: &dyn World, board: &mut Vec<Job>) {
        if self.looming.orders.is_empty() {
            return;
        }
        let mut stock = self.craft_stock(w);
        let mut banners = self.plain_banners(w, &stock);
        let mut loom = None;
        let Some(at) = self.block_station_at(w, "minecraft:loom", &mut loom) else {
            return;
        };
        for o in &self.looming.orders {
            let Some(pattern_item) = w.banner_pattern(&o.pattern) else {
                continue;
            };
            let dye = format!("minecraft:{}_dye", o.color);
            let Some(banner) = banners
                .iter()
                .find(|(_, n)| **n > 0)
                .map(|(i, _)| i.clone())
            else {
                continue;
            };
            let mut inputs = vec![(banner.clone(), 1), (dye, 1)];
            inputs.extend(pattern_item.clone().map(|i| (i, 1)));
            if !inputs
                .iter()
                .all(|(i, n)| stock.get(i).copied().unwrap_or(0) >= *n)
            {
                continue;
            }
            if let Some(have) = banners.get_mut(&banner) {
                *have -= 1;
            }
            for (i, n) in &inputs {
                if let Some(have) = stock.get_mut(i) {
                    *have -= n;
                }
            }
            let execution = LoomRecipe {
                pattern: o.pattern.clone(),
                color: o.color.clone(),
                pattern_item,
                station: Some(at),
            };
            let recipe = Recipe {
                inputs,
                output: banner,
                count: 1,
                execution: Some(RecipeExecution::Looming(execution)),
            };
            board.push(Job {
                key: JobKey::LoomOrder { order: o.id },
                at,
                urgent: false,
                detail: Detail::Prepare { recipe, times: 1 },
            });
        }
    }

    /// Colonist `i` finished a loom step: if its task is a loom order, one banner is done.
    pub(crate) fn loom_order_crafted(&mut self, i: usize, recipe: &Recipe) {
        let Some(RecipeExecution::Looming(step)) = &recipe.execution else {
            return;
        };
        let Some(TaskKind::Job(JobKey::LoomOrder { order })) =
            self.colonists[i].task.as_ref().map(|t| t.kind.clone())
        else {
            return;
        };
        let Some(o) = self
            .looming
            .orders
            .iter()
            .find(|o| o.id == order && o.pattern == step.pattern && o.color == step.color)
        else {
            return;
        };
        let (pattern, color) = (o.pattern.clone(), o.color.clone());
        self.cancel_banner(&pattern, &color, 1);
    }
}
