//! #526: potion orders for a real brewing stand and gear orders for a real enchanting table.

use super::camp::{Camp, TaskKind};
use super::jobs::{Detail, Job, JobKey};
use super::recipes::jobs::Requester;
use super::{BlockView, BrewRecipe, Counts, EnchantRecipe, Pos, Recipe, RecipeExecution, World};
use serde::{Deserialize, Serialize};

/// Brews (of three bottles) or pieces of gear one order holds at most.
pub const MAX_PER_ORDER: u32 = 16;
/// Bottles one brew fills.
pub const BOTTLES: u32 = 3;
/// Brews one blaze powder fuels.
pub const BREWS_PER_POWDER: u32 = 20;

pub const BOTTLE: &str = "minecraft:glass_bottle";
pub const WART: &str = "minecraft:nether_wart";
pub const POWDER: &str = "minecraft:blaze_powder";
pub const LAPIS: &str = "minecraft:lapis_lazuli";
pub const POTION: &str = "minecraft:potion";

/// Who orders the bottles and powder of potion orders: a player's order, so it may gather.
pub(crate) const SUPPLY: Requester = Requester::Player(0);
pub(crate) const SUPPLY_RETRY: &str = "brew:supplies";
const SUPPLY_TICKS: u64 = 100;

/// Potion name and the reagent that turns an awkward potion into it.
pub const POTIONS: [(&str, &str); 10] = [
    ("healing", "minecraft:glistering_melon_slice"),
    ("regeneration", "minecraft:ghast_tear"),
    ("strength", POWDER),
    ("swiftness", "minecraft:sugar"),
    ("fire_resistance", "minecraft:magma_cream"),
    ("night_vision", "minecraft:golden_carrot"),
    ("water_breathing", "minecraft:pufferfish"),
    ("poison", "minecraft:spider_eye"),
    ("leaping", "minecraft:rabbit_foot"),
    ("slow_falling", "minecraft:phantom_membrane"),
];

pub fn reagent(potion: &str) -> Option<&'static str> {
    let name = potion.strip_prefix("minecraft:").unwrap_or(potion);
    POTIONS.iter().find(|(p, _)| *p == name).map(|(_, r)| *r)
}

/// Bookshelves the table needs for enchanting tier 1 to 3.
pub fn shelves_needed(tier: u8) -> u32 {
    match tier {
        0 | 1 => 0,
        2 => 5,
        _ => 15,
    }
}

/// The enchantments and levels tier 1 to 3 puts on `item`; empty when the table cannot enchant it.
pub fn enchants_for(item: &str, tier: u8) -> Vec<(&'static str, i32)> {
    let Some(path) = item.strip_prefix("minecraft:") else {
        return Vec::new();
    };
    if !(1..=3).contains(&tier) {
        return Vec::new();
    }
    let t = usize::from(tier - 1);
    let has = |suffix: &str| path.ends_with(suffix);
    let (main, levels): (&str, [i32; 3]) = if has("_sword") {
        ("minecraft:sharpness", [1, 2, 4])
    } else if has("_pickaxe") || has("_axe") || has("_shovel") || has("_hoe") {
        ("minecraft:efficiency", [1, 2, 4])
    } else if has("_helmet") || has("_chestplate") || has("_leggings") || has("_boots") {
        ("minecraft:protection", [1, 2, 3])
    } else {
        match path {
            "bow" => ("minecraft:power", [1, 2, 4]),
            "crossbow" => ("minecraft:quick_charge", [1, 1, 2]),
            "trident" => ("minecraft:impaling", [1, 2, 4]),
            "mace" => ("minecraft:density", [1, 2, 4]),
            "fishing_rod" => ("minecraft:lure", [1, 2, 3]),
            _ => return Vec::new(),
        }
    };
    let mut out = vec![(main, levels[t])];
    if tier > 1 {
        out.push(("minecraft:unbreaking", i32::from(tier)));
    }
    out
}

/// `left` brews of `potion`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrewOrder {
    pub id: u32,
    pub potion: String,
    pub left: u32,
}

/// `left` pieces of `item` to enchant at `tier`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnchantOrder {
    pub id: u32,
    pub item: String,
    pub tier: u8,
    pub left: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArcanaBills {
    #[serde(default)]
    pub next: u32,
    #[serde(default)]
    pub brews: Vec<BrewOrder>,
    #[serde(default)]
    pub enchants: Vec<EnchantOrder>,
    /// Brews left in the stand's last blaze powder.
    #[serde(default)]
    pub fuel: u32,
}

impl ArcanaBills {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A water source or filled cauldron a bottle can be filled from near the stand.
fn water_near(w: &dyn World, at: Pos) -> bool {
    (-2..=2).any(|y| {
        (-8..=8).any(|x| {
            (-8..=8).any(|z| {
                matches!(w.block([at[0] + x, at[1] + y, at[2] + z]), BlockView::Block { id, .. } if id == "minecraft:water" || id == "minecraft:water_cauldron")
            })
        })
    })
}

/// Bookshelves in the ring two blocks out from the table, on its level and one above, as vanilla reads them.
fn bookshelves(w: &dyn World, at: Pos) -> u32 {
    let mut n = 0;
    for y in 0..=1 {
        for x in -2i32..=2 {
            for z in -2i32..=2 {
                if x.abs().max(z.abs()) == 2
                    && w.block([at[0] + x, at[1] + y, at[2] + z]).id()
                        == Some("minecraft:bookshelf")
                {
                    n += 1;
                }
            }
        }
    }
    n
}

fn take_all(stock: &mut Counts, inputs: &[(String, u32)]) -> bool {
    if !inputs
        .iter()
        .all(|(i, n)| stock.get(i).copied().unwrap_or(0) >= *n)
    {
        return false;
    }
    for (i, n) in inputs {
        if let Some(have) = stock.get_mut(i) {
            *have -= n;
        }
    }
    true
}

impl Camp {
    /// Adds brews of `potion` (at most [`MAX_PER_ORDER`] waiting); the brews now on order.
    pub fn order_brew(&mut self, potion: &str, count: u32) -> u32 {
        if reagent(potion).is_none() {
            return 0;
        }
        let potion = format!(
            "minecraft:{}",
            potion.strip_prefix("minecraft:").unwrap_or(potion)
        );
        self.rt.craft_retry.remove(SUPPLY_RETRY);
        if let Some(o) = self.arcana.brews.iter_mut().find(|o| o.potion == potion) {
            o.left = o.left.saturating_add(count).min(MAX_PER_ORDER);
            return o.left;
        }
        let left = count.min(MAX_PER_ORDER);
        if left > 0 {
            self.arcana.next += 1;
            self.arcana.brews.push(BrewOrder {
                id: self.arcana.next,
                potion,
                left,
            });
        }
        left
    }

    /// Takes brews off the order; the brews still on order.
    pub fn cancel_brew(&mut self, potion: &str, count: u32) -> u32 {
        let potion = potion.strip_prefix("minecraft:").unwrap_or(potion);
        let Some(k) = self
            .arcana
            .brews
            .iter()
            .position(|o| o.potion.strip_prefix("minecraft:") == Some(potion))
        else {
            return 0;
        };
        let left = self.arcana.brews[k].left.saturating_sub(count);
        if left == 0 {
            self.arcana.brews.remove(k);
        } else {
            self.arcana.brews[k].left = left;
        }
        if self.arcana.brews.is_empty() {
            self.rt.brew_short.clear();
            let supplies: Vec<u32> = self.craft_jobs.iter().filter(|j| j.requester == SUPPLY).map(|j| j.id).collect();
            for id in supplies {
                self.cancel_player_craft(id);
            }
        }
        left
    }

    /// #706: what potion orders still need and do not have is ordered like any player's craft.
    pub(crate) fn request_brew_supplies(&mut self, w: &dyn World) {
        let brews: u32 = self.arcana.brews.iter().map(|o| o.left).sum();
        let now = w.time();
        if brews == 0 {
            let supplies: Vec<u32> = self.craft_jobs.iter().filter(|j| j.requester == SUPPLY).map(|j| j.id).collect();
            for id in supplies {
                self.cancel_player_craft(id);
            }
            return;
        }
        if self.rt.craft_retry.get(SUPPLY_RETRY).is_some_and(|&t| t > now) {
            return;
        }
        let mut stand = None;
        let Some(at) = self.block_station_at(w, "minecraft:brewing_stand", &mut stand) else {
            return;
        };
        if !water_near(w, at) {
            return;
        }
        self.rt.craft_retry.insert(SUPPLY_RETRY.to_owned(), now + SUPPLY_TICKS);
        if !self.rt.brew_short.is_empty() && self.rt.craft_plans.brew_seen == Some(self.craft_signature(w)) {
            return;
        }
        self.rt.brew_short.clear();
        let stock = self.craft_stock(w);
        let powder = brews.saturating_sub(self.arcana.fuel).div_ceil(BREWS_PER_POWDER);
        for (item, need) in [(BOTTLE, brews * BOTTLES), (POWDER, powder)] {
            // Only when not even the next brew can start.
            let next = if item == BOTTLE { BOTTLES } else { need.min(1) };
            let have = stock.get(item).copied().unwrap_or(0);
            if have >= next || self.craft_jobs.iter().any(|j| j.item == item) {
                continue;
            }
            if let Err(why) = self.request_craft_job(w, item, need - have, SUPPLY) {
                self.rt.brew_short.push((item.to_owned(), why));
                // Finding out what is missing is costly; ask again in a minute.
                self.rt.craft_retry.insert(SUPPLY_RETRY.to_owned(), now + 1200);
                self.rt.craft_plans.brew_seen = Some(self.craft_signature(w));
            }
        }
    }

    pub fn order_enchant(&mut self, item: &str, tier: u8, count: u32) -> u32 {
        if enchants_for(item, tier).is_empty() {
            return 0;
        }
        if let Some(o) = self
            .arcana
            .enchants
            .iter_mut()
            .find(|o| o.item == item && o.tier == tier)
        {
            o.left = o.left.saturating_add(count).min(MAX_PER_ORDER);
            return o.left;
        }
        let left = count.min(MAX_PER_ORDER);
        if left > 0 {
            self.arcana.next += 1;
            self.arcana.enchants.push(EnchantOrder {
                id: self.arcana.next,
                item: item.to_owned(),
                tier,
                left,
            });
        }
        left
    }

    pub fn cancel_enchant(&mut self, item: &str, tier: u8, count: u32) -> u32 {
        let Some(k) = self
            .arcana
            .enchants
            .iter()
            .position(|o| o.item == item && o.tier == tier)
        else {
            return 0;
        };
        let left = self.arcana.enchants[k].left.saturating_sub(count);
        if left == 0 {
            self.arcana.enchants.remove(k);
        } else {
            self.arcana.enchants[k].left = left;
        }
        left
    }

    /// One job per order the stock can start.
    pub(crate) fn plan_arcana_orders(&self, w: &dyn World, board: &mut Vec<Job>) {
        if self.arcana.brews.is_empty() && self.arcana.enchants.is_empty() {
            return;
        }
        let mut stock = self.craft_stock(w);
        let mut stand = None;
        if !self.arcana.brews.is_empty()
            && let Some(at) = self.block_station_at(w, "minecraft:brewing_stand", &mut stand)
            && water_near(w, at)
        {
            for o in &self.arcana.brews {
                let Some(extra) = reagent(&o.potion) else {
                    continue;
                };
                let fuel = self.arcana.fuel == 0;
                let mut inputs = Counts::new();
                for (item, n) in [(BOTTLE, BOTTLES), (WART, 1), (extra, 1)] {
                    *inputs.entry(item.to_owned()).or_default() += n;
                }
                if fuel {
                    *inputs.entry(POWDER.to_owned()).or_default() += 1;
                }
                let inputs: Vec<_> = inputs.into_iter().collect();
                if !take_all(&mut stock, &inputs) {
                    continue;
                }
                let execution = BrewRecipe {
                    potion: o.potion.clone(),
                    fuel,
                    station: Some(at),
                };
                let recipe = Recipe {
                    inputs,
                    output: POTION.to_owned(),
                    count: BOTTLES,
                    execution: Some(RecipeExecution::Brewing(execution)),
                };
                board.push(Job {
                    key: JobKey::BrewOrder { order: o.id },
                    at,
                    urgent: false,
                    detail: Detail::Prepare { recipe, times: 1 },
                });
            }
        }
        let mut table = None;
        if self.arcana.enchants.is_empty() {
            return;
        }
        let Some(at) = self.block_station_at(w, "minecraft:enchanting_table", &mut table) else {
            return;
        };
        let shelves = bookshelves(w, at);
        let stockpiles: Vec<Pos> = self
            .supply_containers(w)
            .into_iter()
            .filter(|p| self.is_stock(*p))
            .collect();
        for o in &self.arcana.enchants {
            if shelves < shelves_needed(o.tier)
                || !stockpiles
                    .iter()
                    .any(|&p| self.available_plain(w, p, &o.item) > 0)
            {
                continue;
            }
            let inputs = vec![(o.item.clone(), 1), (LAPIS.to_owned(), u32::from(o.tier))];
            if !take_all(&mut stock, &inputs) {
                continue;
            }
            let execution = EnchantRecipe {
                tier: o.tier,
                station: Some(at),
            };
            let recipe = Recipe {
                inputs,
                output: o.item.clone(),
                count: 1,
                execution: Some(RecipeExecution::Enchanting(execution)),
            };
            board.push(Job {
                key: JobKey::EnchantOrder { order: o.id },
                at,
                urgent: false,
                detail: Detail::Prepare { recipe, times: 1 },
            });
        }
    }

    /// Colonist `i` finished a craft step: counts it off the brew or enchant order it worked.
    pub(crate) fn arcana_crafted(&mut self, i: usize, recipe: &Recipe) {
        let Some(TaskKind::Job(key)) = self.colonists[i].task.as_ref().map(|t| t.kind.clone())
        else {
            return;
        };
        match (key, &recipe.execution) {
            (JobKey::BrewOrder { order }, Some(RecipeExecution::Brewing(step))) => {
                if step.fuel {
                    self.arcana.fuel += BREWS_PER_POWDER;
                }
                self.arcana.fuel = self.arcana.fuel.saturating_sub(1);
                if let Some(potion) = self
                    .arcana
                    .brews
                    .iter()
                    .find(|o| o.id == order && o.potion == step.potion)
                    .map(|o| o.potion.clone())
                {
                    self.cancel_brew(&potion, 1);
                }
            }
            (JobKey::EnchantOrder { order }, Some(RecipeExecution::Enchanting(step))) => {
                if let Some(item) = self
                    .arcana
                    .enchants
                    .iter()
                    .find(|o| o.id == order && o.tier == step.tier)
                    .map(|o| o.item.clone())
                {
                    self.cancel_enchant(&item, step.tier, 1);
                }
            }
            _ => {}
        }
    }
}
