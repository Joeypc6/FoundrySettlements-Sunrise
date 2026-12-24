//! Loom orders: the player orders banners with a pattern layer in a dye colour; a Tailor takes a banner, the
//! dye and (for patterns that need one) the pattern item from the stockpile, works a real colony loom and stores
//! the banner. The pattern item is not used up, as in the game.

use super::camp::{Camp, TaskKind};
use super::jobs::{Detail, Job, JobKey};
use super::{LoomLayer, LoomRecipe, Recipe, RecipeExecution, World};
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

/// Layers one banner can carry, as at the game's loom.
pub const MAX_LAYERS: usize = 6;

/// `left` banners still to get the `pattern` layer in `color`, then the `more` layers on top.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoomOrder {
    pub id: u32,
    pub pattern: String,
    pub color: String,
    pub left: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<(String, String)>,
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

/// "pattern color [pattern color ...]", bottom layer first; bare patterns are vanilla ones.
pub fn parse_layers(text: &str) -> Option<Vec<(String, String)>> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() || !words.len().is_multiple_of(2) || words.len() / 2 > MAX_LAYERS {
        return None;
    }
    words
        .chunks(2)
        .map(|layer| {
            let pattern = if layer[0].contains(':') { layer[0].to_owned() } else { format!("minecraft:{}", layer[0]) };
            COLORS.contains(&layer[1]).then(|| (pattern, layer[1].to_owned()))
        })
        .collect()
}

impl LoomOrder {
    /// Every layer of the order, bottom first, as (pattern, colour).
    pub fn layers(&self) -> impl Iterator<Item = (&str, &str)> {
        std::iter::once((self.pattern.as_str(), self.color.as_str()))
            .chain(self.more.iter().map(|(p, c)| (p.as_str(), c.as_str())))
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
            .find(|o| o.pattern == pattern && o.color == color && o.more.is_empty())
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
                more: Vec::new(),
            });
            return left;
        }
        0
    }

    /// Adds one more layer to every banner of the newest order; its layer count, or None without room or an order.
    pub fn add_banner_layer(&mut self, pattern: &str, color: &str) -> Option<usize> {
        let o = self.looming.orders.last_mut()?;
        if !COLORS.contains(&color) || o.more.len() + 1 >= MAX_LAYERS {
            return None;
        }
        o.more.push((pattern.to_owned(), color.to_owned()));
        Some(o.more.len() + 1)
    }

    /// Takes `count` banners off the orders with exactly these layers; the banners still on order, None when none match.
    pub fn cancel_banner(&mut self, layers: &[(&str, &str)], mut count: u32) -> Option<u32> {
        let mut left = None;
        self.looming.orders.retain_mut(|o| {
            if !o.layers().eq(layers.iter().copied()) {
                return true;
            }
            let taken = o.left.min(count);
            o.left -= taken;
            count -= taken;
            *left.get_or_insert(0) += o.left;
            o.left > 0
        });
        left
    }

    /// Banners the orders may use: in stock and without patterns, a name or any other component change.
    fn plain_banners(&self, w: &dyn World, stock: &super::Counts) -> super::Counts {
        let mut plain = super::Counts::new();
        for p in self.supply_containers(w).into_iter().filter(|p| self.is_stock(*p)) {
            let held = if self.is_terminal(p) { self.contents(w, p) } else { w.plain_container(p) };
            for item in held.unwrap_or_default().into_keys().filter(|i| is_banner(i)) {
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
            let Some(more) = o
                .more
                .iter()
                .map(|(pattern, color)| {
                    let pattern_item = w.banner_pattern(pattern)?;
                    Some(LoomLayer { pattern: pattern.clone(), color: color.clone(), pattern_item })
                })
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let Some(banner) = banners
                .iter()
                .find(|(_, n)| **n > 0)
                .map(|(i, _)| i.clone())
            else {
                continue;
            };
            let execution = LoomRecipe {
                pattern: o.pattern.clone(),
                color: o.color.clone(),
                pattern_item,
                more,
                station: Some(at),
            };
            let mut dyes = super::Counts::new();
            for (_, color, _) in execution.layers() {
                *dyes.entry(format!("minecraft:{color}_dye")).or_default() += 1;
            }
            let mut inputs = vec![(banner.clone(), 1)];
            inputs.extend(dyes);
            inputs.extend(execution.kept_items().into_iter().map(|i| (i.to_owned(), 1)));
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
            .find(|o| o.id == order && o.layers().eq(step.layers().map(|(p, c, _)| (p, c))))
        else {
            return;
        };
        let id = o.id;
        self.looming.orders.retain_mut(|o| {
            if o.id == id {
                o.left = o.left.saturating_sub(1);
            }
            o.left > 0
        });
    }
}
