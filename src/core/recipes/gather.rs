//! #706: what the colony can fetch from the world for a craft order, and the orders that wait for it.

use std::collections::BTreeMap;

use super::jobs::CraftError;
use super::plan::{Gatherable, Stack};
use super::{Ingredient, Metadata};
use crate::core::camp::{Camp, ZoneKind};
use crate::core::line::{Arg, Line};
use crate::core::ores::ToolTier;
use crate::core::wood_permission::{Answer as Wood, Scope, is_wild_tree};
use crate::core::work::{is_log, is_ore};
use crate::core::{CROPS, Pos, Work, World, mine_shaft, mine_site, quarry};

/// The most of one item a source is counted for: more than the largest order can take.
pub(super) const GATHER_CAP: u32 = 16_384;
/// What a mine shaft's tunnels are trusted to give; they are dug as far as they go, not counted ahead.
const SHAFT_STONE: u32 = 2_048;
/// Past this many of one drop, the cells that give more are counted without the costly checks.
const ENOUGH: u32 = 2_048;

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
        "minecraft:beetroots" => "minecraft:beetroot",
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
    pub(super) fn someone_does(&self, work: Work) -> bool {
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

    /// What a fired furnace holds comes out once someone unloads it: finished items, and what an input turns into.
    fn count_furnaces(&self, w: &dyn World, out: &mut BTreeMap<String, u32>) {
        let (cooks, smiths) = (
            self.someone_does(Work::Cook),
            self.someone_does(Work::Smith),
        );
        let ordered = |p: Pos| {
            self.machine_runs
                .iter()
                .any(|r| r.occupies() && r.at == Some(p))
        };
        for &p in self.rt.smelters.iter().filter(|&&p| !ordered(p)) {
            let inside = w.container(p).unwrap_or_default();
            let fired = w.property(p, "lit").as_deref() == Some("true")
                || match w.furnace_slots(p) {
                    Some(slots) => slots.fuel.is_some(),
                    None => inside.keys().any(|item| w.burn_ticks(item).is_some()),
                };
            for (item, n) in inside {
                let (out_item, ready) = match crate::core::power_machines::smelt_recipe(&item) {
                    Some(cooked) => (cooked.to_owned(), fired),
                    // A fuel lying there burns away.
                    None => (item.clone(), w.burn_ticks(&item).is_none()),
                };
                let unloader = if crate::core::nutrition(&out_item).is_some() {
                    cooks
                } else {
                    smiths
                };
                if ready && unloader {
                    count(out, &out_item, n);
                }
            }
        }
    }

    fn count_mines(&self, w: &dyn World, out: &mut BTreeMap<String, u32>) {
        let skip_ores = self.mining.skip_ores;
        // A block no pickaxe of the colony's takes is not to be had; wood-tier ones it can always tool up for.
        let takes = |id: &str| {
            crate::core::dig_time::break_rule(w, id)
                .drop_tier
                .is_none_or(|t| t <= ToolTier::Wood)
                || mine_shaft::pick_for(self, w, id)
                // One a miner has claimed and is walking to fetch is still the colony's; one an order holds is not.
                || self.supply_containers(w).into_iter().any(|p| {
                    self.contents(w, p).unwrap_or_default().iter().any(|(item, &n)| {
                        mine_shaft::good_pick(w, id, item) && self.unordered_at(p, item, n) && self.takeable(p, item)
                    })
                })
        };
        let known = std::cell::RefCell::new(BTreeMap::<String, bool>::new());
        let listed = |id: &str| {
            block_drop(id).is_some_and(|drop| {
                !(skip_ores && (is_ore(id) || crate::core::ores::is_ore_block(id) || is_ore(&drop)))
            })
        };
        let wanted = |id: &str| {
            listed(id) && *known.borrow_mut().entry(id.to_owned()).or_insert_with(|| takes(id))
        };
        for z in self.zones.iter().filter(|z| z.kind == ZoneKind::Mine) {
            // `takes` asks the world, which `find_blocks` forbids its filter to do.
            for p in w.find_blocks(z.min, z.max, &listed) {
                let Some(drop) = w.block(p).id().filter(|id| wanted(id)).and_then(block_drop)
                else {
                    continue;
                };
                if out.get(&drop).is_some_and(|&n| n >= ENOUGH) || self.mine_skips(w, z, p).is_none()
                {
                    count(out, &drop, 1);
                }
            }
        }
        let staffed = |id: u32| self.colonists.iter().any(|c| c.workplace == Some(id));
        for wp in self.workplaces.iter().filter(|wp| {
            staffed(wp.id) && !mine_site::site(self, wp.id).is_some_and(|s| s.closed || s.paused)
        }) {
            // A shaft's tunnels are sure to give stone; what else they cross is not known ahead.
            if let Some(shaft) = mine_shaft::geometry(self, wp) {
                let site = mine_site::load(self, wp.id);
                let open = |level: u8| site.resting & (1 << (level - 1)) == 0;
                let digging = match (1..=shaft.levels).contains(&site.chosen) {
                    true => open(site.chosen),
                    false => (1..=shaft.levels).any(open),
                };
                if digging {
                    let stone = out.entry("minecraft:cobblestone".to_owned()).or_default();
                    *stone = stone.saturating_add(SHAFT_STONE).min(GATHER_CAP);
                }
            }
            if let Some(pit) = quarry::geometry(self, wp) {
                self.count_quarry(w, wp, &pit, &wanted, out);
            }
        }
    }

    /// The quarry cells its miners may still dig, by the rule they plan each layer with.
    fn count_quarry(
        &self,
        w: &dyn World,
        wp: &crate::core::camp::Workplace,
        pit: &quarry::Pit,
        wanted: &dyn Fn(&str) -> bool,
        out: &mut BTreeMap<String, u32>,
    ) {
        let site = mine_site::load(self, wp.id);
        let own = self
            .orders
            .iter()
            .rev()
            .find(|o| o.done && o.origin == wp.origin)
            .map(|o| o.bounds());
        for layer in site.layer..quarry::depth_of(pit, &site) {
            let y = pit.top - i32::from(layer);
            let ours = |q: Pos| {
                q[1] >= y && pit.dist.contains_key(&[q[0], q[2]])
                    || own.is_some_and(|(lo, hi)| (0..3).all(|i| q[i] >= lo[i] && q[i] <= hi[i]))
            };
            for &col in pit.dist.keys().filter(|&&col| col != pit.ladder) {
                let p = [col[0], y, col[1]];
                let Some(drop) = w.block(p).id().filter(|id| wanted(id)).and_then(block_drop)
                else {
                    continue;
                };
                if out.get(&drop).is_some_and(|&n| n >= ENOUGH)
                    || mine_site::fluid_hazard(w, p).is_none()
                        && mine_site::blocked(self, w, p, wp.origin, pit.top + 1, &ours).is_none()
                {
                    count(out, &drop, 1);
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

    /// Whether a waiting order still lacks an item that `wanted` picks; a stuck order asks for nothing.
    pub(crate) fn order_wants(&self, wanted: impl Fn(&str) -> bool) -> bool {
        self.craft_jobs
            .iter()
            .filter(|j| !j.stuck)
            .any(|j| j.wants.keys().any(|item| wanted(item)))
    }

    /// Whether miners may rest: the player's stone target is met and no waiting order needs more dug.
    pub(crate) fn stone_target_met(&self, w: &dyn World) -> bool {
        self.mining
            .satisfied(self.stock_and_packs(w, "minecraft:cobblestone"))
            && !self.order_wants(|item| STONES.contains(&item))
    }

    pub(crate) fn missing_error(missing: Option<Vec<(String, u32)>>) -> CraftError {
        match missing {
            Some(list) if !list.is_empty() => CraftError::Missing(list),
            _ => CraftError::NoPlan,
        }
    }
}

/// Things an order may name as lacking even where a recipe could also make them.
pub(super) fn natural(id: &str) -> bool {
    NATURAL.contains(&id)
        || is_log(id)
        || CROPS.iter().any(|(_, crop)| harvest_of(crop) == Some(id))
}
