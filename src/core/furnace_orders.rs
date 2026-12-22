//! #524: explicit furnace, smoker and blast furnace orders: smelt N of an item with any recipe the station accepts.

use super::camp::Camp;
use super::jobs::{Detail, Job, JobKey};
use super::work::cooking_recipe_cached;
use super::{FUELS, Pos, World};
use serde::{Deserialize, Serialize};

/// Orders open at once.
pub const MAX_ORDERS: usize = 16;
/// Most items one order may ask for.
pub const MAX_COUNT: u32 = 4096;

/// Put `count` of `item` through a furnace; counted down as colonists load it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FurnaceOrder {
    pub item: String,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocker {
    NoStation,
    NoStock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoStation,
    NoRecipe,
    TooMany,
}

/// The furnace's three slots, read apart (vanilla order: input, fuel, output).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FurnaceSlots {
    pub input: Option<(String, u32)>,
    pub fuel: Option<(String, u32)>,
    pub output: Option<(String, u32)>,
}

/// Whether a station of this block type takes `item` as its input; the electric furnace only what its machine smelts.
pub(crate) fn accepts(
    w: &dyn World,
    block: Option<&str>,
    item: &str,
    cache: &mut std::collections::HashMap<(String, String), Option<super::Recipe>>,
) -> bool {
    if block == Some(super::power_machines::ELECTRIC_FURNACE) {
        return super::power_machines::smelt_recipe(item).is_some();
    }
    cooking_recipe_cached(w, block, item, cache).is_some()
}

/// Whether the electric furnace can run this craft itself (#754); food stays manual, smiths do not unload it.
pub(crate) fn machine_runs(recipe: &super::Recipe) -> bool {
    matches!(recipe.inputs.as_slice(), [(input, 1)] if recipe.count == 1
        && super::power_machines::smelt_recipe(input) == Some(recipe.output.as_str()))
        && super::nutrition(&recipe.output).is_none()
        && !super::perish::is_food(&recipe.output)
}

impl Camp {
    pub(crate) fn takes_handoff(&self, w: &dyn World, at: Pos, recipe: &super::Recipe) -> bool {
        machine_runs(recipe)
            && self.rt.powered_furnaces.contains(&at)
            && w.block(at).id() == Some(super::power_machines::ELECTRIC_FURNACE)
    }

    /// An electric furnace already holds `output` or an input that becomes it, powered or not.
    pub(crate) fn machine_owes(&self, w: &dyn World, output: &str) -> bool {
        self.rt.smelters.iter().any(|&p| {
            w.block(p).id() == Some(super::power_machines::ELECTRIC_FURNACE)
                && w.container(p).unwrap_or_default().keys().any(|i| {
                    i == output || super::power_machines::smelt_recipe(i) == Some(output)
                })
        })
    }

    /// An empty, powered electric furnace nothing else is heading to.
    pub(crate) fn idle_machine(&self, w: &dyn World, recipe: &super::Recipe, board: &[Job]) -> Option<Pos> {
        self.rt.smelters.iter().copied().find(|&p| {
            self.takes_handoff(w, p, recipe)
                && w.container(p).is_some_and(|c| c.is_empty())
                && !board.iter().any(|j| j.at == p)
                && !self.colonists.iter().filter_map(|c| c.task.as_ref()).flat_map(|t| t.stages.iter())
                    .any(|s| matches!(&s.action, super::jobs::Action::Put { to, .. } if *to == p))
        })
    }

    fn furnace_stations(&self) -> Vec<Pos> {
        let mut all = self.rt.smelters.clone();
        all.extend(
            self.rt
                .stations
                .iter()
                .copied()
                .filter(|p| !self.rt.smelters.contains(p)),
        );
        all
    }

    /// Orders `count` of `item` smelted; the same item again replaces its count, zero withdraws it.
    pub fn order_smelt(&mut self, w: &dyn World, item: &str, count: u32) -> Result<(), Refusal> {
        if count == 0 {
            self.furnace_orders.retain(|o| o.item != item);
            return Ok(());
        }
        let stations = self.furnace_stations();
        if stations.is_empty() {
            return Err(Refusal::NoStation);
        }
        let mut cache = std::collections::HashMap::new();
        if !stations
            .iter()
            .any(|&p| accepts(w, w.block(p).id(), item, &mut cache))
        {
            return Err(Refusal::NoRecipe);
        }
        let count = count.min(MAX_COUNT);
        if let Some(o) = self.furnace_orders.iter_mut().find(|o| o.item == item) {
            o.count = count;
        } else if self.furnace_orders.len() >= MAX_ORDERS {
            return Err(Refusal::TooMany);
        } else {
            self.furnace_orders.push(FurnaceOrder {
                item: item.to_owned(),
                count,
            });
        }
        Ok(())
    }

    /// What is still ordered of `item`.
    pub(crate) fn ordered_left(&self, item: &str) -> Option<u32> {
        let order = self.furnace_orders.iter().find(|o| o.item == item)?;
        let on_the_way: u32 = self
            .colonists
            .iter()
            .filter_map(|c| c.task.as_ref())
            .flat_map(|t| t.stages.iter())
            .map(|s| match &s.action {
                super::jobs::Action::Put {
                    face: super::Face::Up,
                    item: i,
                    count,
                    ..
                } if i == item => *count,
                _ => 0,
            })
            .sum();
        Some(order.count.saturating_sub(on_the_way))
    }

    /// Why an open order cannot run now: no station takes the recipe, or none of it is in stock.
    pub fn order_blocker(&self, w: &dyn World, item: &str) -> Option<Blocker> {
        let mut cache = std::collections::HashMap::new();
        if !self
            .furnace_stations()
            .iter()
            .any(|&p| accepts(w, w.block(p).id(), item, &mut cache))
        {
            return Some(Blocker::NoStation);
        }
        (self.stock(w, item) == 0).then_some(Blocker::NoStock)
    }

    /// A colonist put `n` of `item` into a furnace's input slot.
    pub(crate) fn note_furnace_loaded(&mut self, item: &str, n: u32) {
        if let Some(o) = self.furnace_orders.iter_mut().find(|o| o.item == item) {
            o.count = o.count.saturating_sub(n);
        }
        self.furnace_orders.retain(|o| o.count > 0);
    }

    /// Loads for the ordered items on idle furnaces, smokers and blast furnaces that accept the recipe.
    pub(crate) fn plan_furnace_orders(&self, w: &dyn World, board: &mut Vec<Job>) {
        if self.furnace_orders.is_empty() {
            return;
        }
        let mut cache = std::collections::HashMap::new();
        let mut planned: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
        for station in self.furnace_stations() {
            let Some(inside) = w.container(station) else {
                continue;
            };
            let block = w.block(station);
            let block_id = block.id();
            let electric = block_id == Some(super::power_machines::ELECTRIC_FURNACE);
            if electric && !self.rt.powered_furnaces.contains(&station) {
                continue;
            }
            let busy = match w.furnace_slots(station) {
                Some(s) => s.input.is_some() || s.output.is_some(),
                None => inside.keys().any(|i| !FUELS.contains(&i.as_str())),
            };
            if busy {
                continue;
            }
            let Some(item) = self
                .furnace_orders
                .iter()
                .find(|o| {
                    self.stock(w, &o.item) > 0
                        && self.ordered_left(&o.item).unwrap_or(0)
                            > planned.get(&o.item).copied().unwrap_or(0)
                        && accepts(w, block_id, &o.item, &mut cache)
                })
                .map(|o| o.item.clone())
            else {
                continue;
            };
            let fuel = if electric {
                Some(String::new())
            } else {
                FUELS
                    .iter()
                    .find(|f| self.stock(w, f) > 0 || inside.contains_key(**f))
                    .map(|f| (*f).to_owned())
            };
            let Some(fuel) = fuel else { continue };
            let cap = if self.rt.smelters.contains(&station) {
                16
            } else {
                8
            };
            let share = cap.min(self.stock(w, &item)).min(
                self.ordered_left(&item)
                    .unwrap_or(0)
                    .saturating_sub(planned.get(&item).copied().unwrap_or(0)),
            );
            *planned.entry(item.clone()).or_default() += share;
            if self.rt.smelters.contains(&station) {
                board.push(Job {
                    key: JobKey::SmeltLoad { station },
                    at: station,
                    urgent: false,
                    detail: Detail::SmeltLoad {
                        ore: item,
                        fuel,
                        blast: block_id == Some("minecraft:blast_furnace"),
                    },
                });
            } else {
                board.push(Job {
                    key: JobKey::CookLoad { station },
                    at: station,
                    urgent: false,
                    detail: Detail::CookLoad { raw: item, fuel },
                });
            }
        }
    }
}
