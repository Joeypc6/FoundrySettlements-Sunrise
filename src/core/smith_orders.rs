//! #525: repairs at a real anvil and netherite upgrades at a real smithing table; the gear keeps its components.

use super::camp::{Camp, TaskKind};
use super::jobs::{Detail, Job, JobKey};
use super::{Pos, Recipe, RecipeExecution, SmithRecipe, World};
use serde::{Deserialize, Serialize};

/// Pieces one order holds at most.
pub const MAX_PER_ORDER: u32 = 16;
/// Material units one anvil visit may use; each restores a quarter of the maximum durability.
pub const MAX_UNITS: u32 = 4;
pub const ANVILS: [&str; 3] = [
    "minecraft:anvil",
    "minecraft:chipped_anvil",
    "minecraft:damaged_anvil",
];
pub const SMITHING_TABLE: &str = "minecraft:smithing_table";
pub const TEMPLATE: &str = "minecraft:netherite_upgrade_smithing_template";
pub const NETHERITE: &str = "minecraft:netherite_ingot";

const GEAR: [&str; 9] = [
    "sword",
    "pickaxe",
    "axe",
    "shovel",
    "hoe",
    "helmet",
    "chestplate",
    "leggings",
    "boots",
];

/// The item an anvil repairs `item` with: vanilla gear by its name, armour of a material by its goods row.
pub fn repair_material(item: &str) -> Option<String> {
    vanilla_material(item)
        .map(str::to_owned)
        .or_else(|| super::Slot::of_armour(item).and_then(|_| super::goods::ingredient(item)))
}

fn vanilla_material(item: &str) -> Option<&'static str> {
    let path = item.strip_prefix("minecraft:")?;
    match path {
        "shield" => return Some("minecraft:oak_planks"),
        "elytra" => return Some("minecraft:phantom_membrane"),
        "turtle_helmet" => return Some("minecraft:turtle_scute"),
        _ => {}
    }
    let (material, kind) = path.split_once('_')?;
    if !GEAR.contains(&kind) {
        return None;
    }
    Some(match material {
        "wooden" => "minecraft:oak_planks",
        "stone" => "minecraft:cobblestone",
        "iron" | "chainmail" => "minecraft:iron_ingot",
        "golden" => "minecraft:gold_ingot",
        "diamond" => "minecraft:diamond",
        "netherite" => NETHERITE,
        "leather" => "minecraft:leather",
        _ => return None,
    })
}

/// What a smithing table turns diamond gear into.
pub fn upgraded(item: &str) -> Option<String> {
    let kind = item.strip_prefix("minecraft:diamond_")?;
    GEAR.contains(&kind)
        .then(|| format!("minecraft:netherite_{kind}"))
}

/// `left` pieces of `item` to repair, or to upgrade when `upgrade`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmithOrder {
    pub id: u32,
    pub item: String,
    pub upgrade: bool,
    pub left: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmithBills {
    #[serde(default)]
    pub next: u32,
    #[serde(default)]
    pub orders: Vec<SmithOrder>,
}

impl SmithBills {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Camp {
    /// Whether `who` may order or withdraw smithy work.
    pub fn may_order_smithy(&self, who: u128) -> bool {
        self.admits(who) && self.can(who, super::permissions::Action::ManageHuts)
    }

    /// Adds pieces to the order; the pieces now on order, 0 when `item` cannot be worked that way.
    pub fn order_smith(&mut self, item: &str, upgrade: bool, count: u32) -> u32 {
        let workable = if upgrade {
            upgraded(item).is_some()
        } else {
            repair_material(item).is_some()
        };
        if !workable {
            return 0;
        }
        if let Some(o) = self
            .smithy
            .orders
            .iter_mut()
            .find(|o| o.item == item && o.upgrade == upgrade)
        {
            o.left = o.left.saturating_add(count).min(MAX_PER_ORDER);
            return o.left;
        }
        let left = count.min(MAX_PER_ORDER);
        if left > 0 {
            self.smithy.next += 1;
            self.smithy.orders.push(SmithOrder {
                id: self.smithy.next,
                item: item.to_owned(),
                upgrade,
                left,
            });
        }
        left
    }

    /// Takes pieces off the order; the pieces still on order.
    pub fn cancel_smith(&mut self, item: &str, upgrade: bool, count: u32) -> u32 {
        let Some(k) = self
            .smithy
            .orders
            .iter()
            .position(|o| o.item == item && o.upgrade == upgrade)
        else {
            return 0;
        };
        let left = self.smithy.orders[k].left.saturating_sub(count);
        if left == 0 {
            self.smithy.orders.remove(k);
        } else {
            self.smithy.orders[k].left = left;
        }
        left
    }

    /// One job per order the stock can start.
    pub(crate) fn plan_smith_orders(&self, w: &dyn World, board: &mut Vec<Job>) {
        if self.smithy.orders.is_empty() {
            return;
        }
        let mut stock = self.craft_stock(w);
        let (mut table, mut anvil) = (None, [None; 3]);
        let stockpiles: Vec<Pos> = self
            .supply_containers(w)
            .into_iter()
            .filter(|p| self.rt.stockpiles.contains(p))
            .collect();
        for o in &self.smithy.orders {
            let has = |s: &super::Counts, i: &str| s.get(i).copied().unwrap_or(0);
            let (at, inputs, output) = if o.upgrade {
                let Some(output) = upgraded(&o.item) else {
                    continue;
                };
                if [o.item.as_str(), NETHERITE, TEMPLATE]
                    .iter()
                    .any(|i| has(&stock, i) == 0)
                {
                    continue;
                }
                let Some(at) = self.block_station_at(w, SMITHING_TABLE, &mut table) else {
                    continue;
                };
                (
                    at,
                    vec![
                        (o.item.clone(), 1),
                        (NETHERITE.to_owned(), 1),
                        (TEMPLATE.to_owned(), 1),
                    ],
                    output,
                )
            } else {
                let Some(material) = repair_material(&o.item) else {
                    continue;
                };
                let units = has(&stock, &material).min(MAX_UNITS);
                if units == 0
                    || !stockpiles
                        .iter()
                        .any(|&p| self.available_worn(w, p, &o.item) > 0)
                {
                    continue;
                }
                let Some(at) = ANVILS
                    .iter()
                    .zip(&mut anvil)
                    .find_map(|(block, found)| self.block_station_at(w, block, found))
                else {
                    continue;
                };
                (
                    at,
                    vec![(o.item.clone(), 1), (material, units)],
                    o.item.clone(),
                )
            };
            for (item, n) in &inputs {
                if let Some(have) = stock.get_mut(item) {
                    *have = have.saturating_sub(*n);
                }
            }
            let execution = SmithRecipe {
                upgrade: o.upgrade,
                station: Some(at),
            };
            let recipe = Recipe {
                inputs,
                output,
                count: 1,
                execution: Some(RecipeExecution::Smithing(execution)),
            };
            board.push(Job {
                key: JobKey::SmithOrder { order: o.id },
                at,
                urgent: false,
                detail: Detail::Prepare { recipe, times: 1 },
            });
        }
    }

    /// Colonist `i` finished a craft step: counts it off the smith order it worked.
    pub(crate) fn smith_crafted(&mut self, i: usize, recipe: &Recipe) {
        let Some(TaskKind::Job(JobKey::SmithOrder { order })) =
            self.colonists[i].task.as_ref().map(|t| t.kind.clone())
        else {
            return;
        };
        if !matches!(recipe.execution, Some(RecipeExecution::Smithing(_))) {
            return;
        }
        if let Some((item, upgrade)) = self
            .smithy
            .orders
            .iter()
            .find(|o| o.id == order)
            .map(|o| (o.item.clone(), o.upgrade))
        {
            self.cancel_smith(&item, upgrade, 1);
        }
    }
}
