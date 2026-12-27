//! #706: what the colony can fetch from the world for a craft order, and the orders that wait for it.

use std::collections::{BTreeMap, BTreeSet};

use super::jobs::{CraftError, Planned};
use super::plan::{self, Gatherable, Machine, Stack};
use super::{Ingredient, Metadata, RecipeRegistry};
use crate::core::camp::{Camp, ZoneKind};
use crate::core::line::{Arg, Line};
use crate::core::wood_permission::{Answer as Wood, Scope, is_wild_tree};
use crate::core::work::{is_log, is_ore};
use crate::core::{CROPS, Pos, Work, World, mine_shaft, mine_site, quarry};

/// The most of one item a source is counted for.
const GATHER_CAP: u32 = 256;
/// How often a waiting order is planned again.
const RECHECK_TICKS: u64 = 100;
/// The most plans spent on finding which raw material an order lacks.
const MISSING_PLANS: usize = 32;

/// Things the world gives, which an order may name as lacking even where a recipe could also make them.
const NATURAL: [&str; 30] = [
    "minecraft:coal",
    "minecraft:cobblestone",
    "minecraft:cobbled_deepslate",
    "minecraft:sand",
    "minecraft:red_sand",
    "minecraft:gravel",
    "minecraft:dirt",
    "minecraft:clay_ball",
    "minecraft:flint",
    "minecraft:raw_iron",
    "minecraft:raw_copper",
    "minecraft:raw_gold",
    "minecraft:diamond",
    "minecraft:emerald",
    "minecraft:redstone",
    "minecraft:lapis_lazuli",
    "minecraft:quartz",
    "minecraft:netherrack",
    "minecraft:andesite",
    "minecraft:diorite",
    "minecraft:granite",
    "minecraft:wheat",
    "minecraft:carrot",
    "minecraft:potato",
    "minecraft:beetroot",
    "minecraft:sugar_cane",
    "minecraft:leather",
    "minecraft:feather",
    "minecraft:string",
    "minecraft:white_wool",
];

/// What miners bring up without breaking an ore.
const STONES: [&str; 14] = [
    "minecraft:cobblestone",
    "minecraft:cobbled_deepslate",
    "minecraft:sand",
    "minecraft:red_sand",
    "minecraft:gravel",
    "minecraft:dirt",
    "minecraft:clay_ball",
    "minecraft:flint",
    "minecraft:netherrack",
    "minecraft:andesite",
    "minecraft:diorite",
    "minecraft:granite",
    "minecraft:tuff",
    "minecraft:calcite",
];

/// What one dug block gives at least, for the blocks an order can plan on.
pub(crate) fn block_drop(id: &str) -> Option<String> {
    if let Some(ore) = crate::core::ores::registry().block(id) {
        return Some(ore.material_id.clone());
    }
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    if namespace != "minecraft" {
        return None;
    }
    let drop = match path.strip_prefix("deepslate_").unwrap_or(path) {
        "stone" => "cobblestone",
        "deepslate" => "cobbled_deepslate",
        "grass_block" => "dirt",
        "clay" => "clay_ball",
        "coal_ore" => "coal",
        "iron_ore" => "raw_iron",
        "copper_ore" => "raw_copper",
        "gold_ore" => "raw_gold",
        "diamond_ore" => "diamond",
        "emerald_ore" => "emerald",
        "redstone_ore" => "redstone",
        "lapis_ore" => "lapis_lazuli",
        "nether_quartz_ore" => "quartz",
        same @ ("cobblestone" | "sand" | "red_sand" | "gravel" | "dirt" | "netherrack"
        | "andesite" | "diorite" | "granite" | "tuff" | "calcite") => same,
        _ => return None,
    };
    Some(format!("minecraft:{drop}"))
}

/// The item a harvest of the crop block `id` gives.
fn harvest_of(id: &str) -> Option<&'static str> {
    let (seed, crop) = CROPS.iter().find(|(_, crop)| *crop == id)?;
    Some(match *crop {
        "minecraft:potatoes" | "minecraft:carrots" => *seed,
        other => other,
    })
}

fn count(out: &mut BTreeMap<String, u32>, item: &str, n: u32) {
    let have = out.entry(item.to_owned()).or_default();
    *have = have.saturating_add(n).min(GATHER_CAP);
}

/// "Raw iron x3, oak log x1", each item named in the viewer's language.
pub fn amounts_line<'a>(list: impl IntoIterator<Item = (&'a String, &'a u32)>) -> Line {
    let mut line = Line::lit("");
    for (item, n) in list {
        line.args.push(
            Line::lit("%s x%s")
                .with(Arg::item(item.clone()))
                .with(n.to_string())
                .into(),
        );
    }
    line.en = vec!["%s"; line.args.len()].join(", ");
    line
}

fn exact(id: &str) -> Ingredient {
    Ingredient::Item {
        id: id.to_owned(),
        metadata: Metadata::Exact {
            components: None,
            damage: None,
        },
    }
}

pub(crate) fn gatherables(found: &BTreeMap<String, u32>) -> Vec<Gatherable> {
    found
        .iter()
        .filter(|(_, n)| **n > 0)
        .map(|(id, n)| Gatherable {
            id: id.clone(),
            stack: Stack {
                ingredient: exact(id),
                amount: u64::from(*n),
            },
            eligible: Some(true),
        })
        .collect()
}

impl Camp {
    fn someone_does(&self, work: Work) -> bool {
        self.colonists.iter().any(|c| {
            c.prisoner.is_none()
                && c.child_until.is_none()
                && (c.priorities.get(work).is_some() || c.hired == Some(work))
        })
    }

    /// The raw materials the colony's own jobs would bring in, and those already on their way to a stockpile.
    pub(crate) fn can_gather(&self, w: &dyn World) -> BTreeMap<String, u32> {
        let mut out = BTreeMap::new();
        if self.someone_does(Work::Mine) {
            self.count_mines(w, &mut out);
        }
        if self.someone_does(Work::Lumber) {
            self.count_trees(w, &mut out);
        }
        if self.someone_does(Work::Farm) {
            for z in self.zones.iter().filter(|z| z.kind == ZoneKind::Farm) {
                // The wand marks the soil, so the crops stand one above it.
                let (lo, hi) = (z.min, [z.max[0], z.max[1] + 1, z.max[2]]);
                for p in w.find_blocks(lo, hi, &|id| harvest_of(id).is_some()) {
                    if let Some(item) = w.block(p).id().and_then(harvest_of) {
                        count(&mut out, item, 1);
                    }
                }
            }
        }
        for loose in self.collectable(w) {
            count(&mut out, &loose.item, loose.count);
        }
        for c in &self.colonists {
            for (item, n) in w.cargo(c.id) {
                count(&mut out, &item, n);
            }
        }
        self.count_furnaces(w, &mut out);
        for wp in self
            .workplaces
            .iter()
            .filter(|wp| mine_site::digs(wp.building_id()))
        {
            for chest in mine_site::chests(self, w, wp) {
                for (item, n) in w.container(chest).unwrap_or_default() {
                    if !mine_site::is_supply(&item) {
                        count(&mut out, &item, n);
                    }
                }
            }
        }
        out
    }

    /// What the furnaces hold comes out on its own: finished items, and what an input turns into.
    fn count_furnaces(&self, w: &dyn World, out: &mut BTreeMap<String, u32>) {
        let ordered = |p: Pos| {
            self.machine_runs
                .iter()
                .any(|r| r.occupies() && r.at == Some(p))
        };
        for &p in self.rt.smelters.iter().filter(|&&p| !ordered(p)) {
            for (item, n) in w.container(p).unwrap_or_default() {
                match crate::core::power_machines::smelt_recipe(&item) {
                    Some(cooked) => count(out, cooked, n),
                    // A fuel lying there burns away.
                    None if w.burn_ticks(&item).is_none() => count(out, &item, n),
                    None => {}
                }
            }
        }
    }

    fn count_mines(&self, w: &dyn World, out: &mut BTreeMap<String, u32>) {
        let skip_ores = self.mining.skip_ores;
        let wanted = |id: &str| {
            block_drop(id).is_some_and(|drop| {
                !(skip_ores && (is_ore(id) || crate::core::ores::is_ore_block(id) || is_ore(&drop)))
            })
        };
        let dug = |p: Pos, out: &mut BTreeMap<String, u32>| {
            if let Some(drop) = w.block(p).id().filter(|id| wanted(id)).and_then(block_drop) {
                count(out, &drop, 1);
            }
        };
        for z in self.zones.iter().filter(|z| z.kind == ZoneKind::Mine) {
            for p in w.find_blocks(z.min, z.max, &wanted) {
                if self.mine_skips(w, z, p).is_none() {
                    dug(p, out);
                }
            }
        }
        let staffed = |id: u32| self.colonists.iter().any(|c| c.workplace == Some(id));
        for wp in self.workplaces.iter().filter(|wp| {
            staffed(wp.id) && !mine_site::site(self, wp.id).is_some_and(|s| s.closed || s.paused)
        }) {
            // A shaft's tunnels are sure to give stone; what else they cross is not known ahead.
            if mine_shaft::geometry(self, wp).is_some() {
                count(out, "minecraft:cobblestone", GATHER_CAP);
            }
            if let Some(pit) = quarry::geometry(self, wp) {
                let site = mine_site::load(self, wp.id);
                for layer in site.layer..quarry::depth_of(&pit, &site) {
                    for &col in pit.dist.keys().filter(|&&col| col != pit.ladder) {
                        dug([col[0], pit.top - i32::from(layer), col[1]], out);
                    }
                }
            }
        }
    }

    fn count_trees(&self, w: &dyn World, out: &mut BTreeMap<String, u32>) {
        let trunk = |base: Pos, out: &mut BTreeMap<String, u32>| {
            for dy in 0..24 {
                let Some(id) = w
                    .block([base[0], base[1] + dy, base[2]])
                    .id()
                    .filter(|id| is_log(id))
                    .map(str::to_owned)
                else {
                    break;
                };
                count(out, &id, 1);
            }
        };
        let lowest = |p: Pos| !w.block([p[0], p[1] - 1, p[2]]).id().is_some_and(is_log);
        let zones: Vec<_> = self
            .zones
            .iter()
            .filter(|z| z.kind == ZoneKind::Forest)
            .collect();
        for z in &zones {
            for p in w
                .find_blocks(z.min, z.max, &is_log)
                .into_iter()
                .filter(|&p| lowest(p))
            {
                trunk(p, out);
            }
        }
        let claim = crate::core::claims::Claim::of(self);
        for &p in &self.rt.wood_found {
            let scope = if claim.holds(p) {
                Scope::Inside
            } else {
                Scope::Outside
            };
            if self.wood.answer(scope) != Wood::Never
                && !zones
                    .iter()
                    .any(|z| (0..3).all(|i| (z.min[i]..=z.max[i]).contains(&p[i])))
                && is_wild_tree(w, p)
            {
                trunk(p, out);
            }
        }
    }

    /// Whether a waiting order still lacks an item that `wanted` picks.
    pub(crate) fn order_wants(&self, wanted: impl Fn(&str) -> bool) -> bool {
        self.craft_jobs
            .iter()
            .any(|j| j.wants.keys().any(|item| wanted(item)))
    }

    /// Whether miners may rest: the player's stone target is met and no waiting order needs more dug.
    pub(crate) fn stone_target_met(&self, w: &dyn World) -> bool {
        self.mining
            .satisfied(self.stock_and_packs(w, "minecraft:cobblestone"))
            && !self.order_wants(|item| STONES.contains(&item))
    }

    /// Plans waiting orders again; one that has all it needs in stock gets its steps.
    pub(crate) fn plan_waiting_crafts(&mut self, w: &dyn World) {
        let now = self.rt.last_tick.unwrap_or(0);
        // One order a pass keeps the search inside its budget.
        let Some((id, item, count)) = self
            .craft_jobs
            .iter()
            .find(|j| {
                j.waiting()
                    && self
                        .rt
                        .craft_retry
                        .get(&wait_key(j.id))
                        .is_none_or(|&t| t <= now)
            })
            .map(|j| (j.id, j.item.clone(), j.count))
        else {
            return;
        };
        self.rt
            .craft_retry
            .insert(wait_key(id), now + RECHECK_TICKS);
        self.rt.craft_acting = Some(id);
        let planned = self.plan_order(w, &item, count, true, false);
        self.rt.craft_acting = None;
        let Some(job) = self.craft_jobs.iter_mut().find(|j| j.id == id) else {
            return;
        };
        match planned {
            Ok(Planned { steps, held, wants }) => {
                job.stuck = false;
                job.held = held;
                job.wants = wants;
                if job.wants.is_empty() {
                    job.steps = steps;
                    self.rt.last_plan = None;
                }
            }
            Err(_) => job.stuck = true,
        }
        self.hold_craft_stock(w);
    }

    /// The raw materials, and how many, that would have to turn up for `item` to be planned.
    pub(crate) fn missing_raw(
        registry: &RecipeRegistry,
        item: &str,
        count: u32,
        stock: &[Stack],
        found: &BTreeMap<String, u32>,
        stations: &[Machine],
    ) -> Option<Vec<(String, u32)>> {
        let ids = plan::ids_wanted(registry, item);
        let unmade = |id: &str| {
            !registry.graph().recipes.iter().any(|r| {
                r.outputs.iter().flatten().any(
                    |o| matches!(&o.ingredient, Ingredient::Item { id: made, .. } if made == id),
                )
            })
        };
        let natural = |id: &str| {
            NATURAL.contains(&id)
                || is_log(id)
                || CROPS.iter().any(|(_, crop)| harvest_of(crop) == Some(id))
        };
        // Natural things first, so a modded dead end or an ore block is only named when nothing else explains it.
        for any_unmade in [false, true] {
            let mut what_if: BTreeSet<&str> = ids
                .iter()
                .map(String::as_str)
                .filter(|&id| {
                    id != item && (natural(id) || any_unmade && unmade(id) && !is_ore(id))
                })
                .collect();
            let lacking = |what_if: &BTreeSet<&str>| -> Option<BTreeMap<String, u32>> {
                let mut with = found.clone();
                for &id in what_if {
                    let have = with.entry(id.to_owned()).or_default();
                    *have = have.saturating_add(GATHER_CAP);
                }
                let gathered = Camp::preview_order(
                    registry,
                    item,
                    count,
                    stock,
                    &gatherables(&with),
                    stations,
                )?
                .1;
                Some(
                    gathered
                        .into_iter()
                        .filter_map(|(id, n)| {
                            let short = n.saturating_sub(found.get(&id).copied().unwrap_or(0));
                            (short > 0).then_some((id, short))
                        })
                        .collect(),
                )
            };
            let Some(mut missing) = lacking(&what_if) else {
                continue;
            };
            let mut plans = 0;
            // Drop every stand-in the order can do without, so only what it truly lacks is named.
            let mut tried = BTreeSet::new();
            while plans < MISSING_PLANS {
                let Some(next) = missing.keys().find(|id| !tried.contains(*id)).cloned() else {
                    break;
                };
                tried.insert(next.clone());
                let mut fewer = what_if.clone();
                if !fewer.remove(next.as_str()) {
                    continue;
                }
                plans += 1;
                if let Some(other) = lacking(&fewer) {
                    what_if = fewer;
                    missing = other;
                }
            }
            return Some(missing.into_iter().collect());
        }
        None
    }

    pub(crate) fn missing_error(missing: Option<Vec<(String, u32)>>) -> CraftError {
        match missing {
            Some(list) if !list.is_empty() => CraftError::Missing(list),
            _ => CraftError::NoPlan,
        }
    }
}

fn wait_key(id: u32) -> String {
    format!("wait:{id}")
}
