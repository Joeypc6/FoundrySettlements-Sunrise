use super::animals;
use super::bionics;
use super::blueprint::{self, Blueprint, MOD_BLOCKS};
use super::placement;
use super::sculpture;
use super::{Pos, Work};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

#[derive(Clone, Debug)]
struct RecipeEntry {
    result_count: u32,
    ingredients: Vec<(String, u32)>,
}

#[derive(Deserialize)]
struct RawRecipe {
    #[serde(default)]
    pattern: Vec<String>,
    #[serde(default)]
    key: HashMap<String, RawIngredient>,
    #[serde(default)]
    ingredients: Vec<RawIngredient>,
    result: RawResult,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawIngredient {
    Id(String),
    Obj {
        #[serde(default)]
        item: Option<String>,
        #[serde(default)]
        tag: Option<String>,
    },
}

impl RawIngredient {
    fn canonical(&self) -> Option<String> {
        match self {
            RawIngredient::Id(s) => Some(resolve_tag(s)),
            RawIngredient::Obj { item: Some(i), .. } => Some(i.clone()),
            RawIngredient::Obj { tag: Some(t), .. } => Some(resolve_tag(&format!("#{t}"))),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct RawResult {
    id: String,
    #[serde(default = "one")]
    count: u32,
}

fn one() -> u32 {
    1
}

fn resolve_tag(spec: &str) -> String {
    match spec {
        "#minecraft:planks" => "minecraft:oak_planks".to_owned(),
        "#minecraft:wool" => "minecraft:white_wool".to_owned(),
        "#minecraft:logs" | "#minecraft:logs_that_burn" => "minecraft:oak_log".to_owned(),
        "#minecraft:stone_crafting_materials" | "#minecraft:stone_tool_materials" => "minecraft:cobblestone".to_owned(),
        "#minecraft:wooden_slabs" => "minecraft:oak_slab".to_owned(),
        other => other.trim_start_matches('#').to_owned(),
    }
}

const FOUNDRY_RECIPE_JSONS: &[&str] = &[
    include_str!("../../data/foundry_settlements/recipe/animal_bed.json"),
    include_str!("../../data/foundry_settlements/recipe/medium_animal_bed.json"),
    include_str!("../../data/foundry_settlements/recipe/large_animal_bed.json"),
    include_str!("../../data/foundry_settlements/recipe/animal_sleeping_spot.json"),
    include_str!("../../data/foundry_settlements/recipe/battery_buffer_ulv_1.json"),
    include_str!("../../data/foundry_settlements/recipe/battery_buffer_lv_1.json"),
    include_str!("../../data/foundry_settlements/recipe/battery_buffer_mv_1.json"),
    include_str!("../../data/foundry_settlements/recipe/battery_buffer_hv_1.json"),
    include_str!("../../data/foundry_settlements/recipe/bell.json"),
    include_str!("../../data/foundry_settlements/recipe/butcher_table.json"),
    include_str!("../../data/foundry_settlements/recipe/billiards_table.json"),
    include_str!("../../data/foundry_settlements/recipe/chair.json"),
    include_str!("../../data/foundry_settlements/recipe/chess_table.json"),
    include_str!("../../data/foundry_settlements/recipe/colored_lamp.json"),
    include_str!("../../data/foundry_settlements/recipe/combustion_generator_lv.json"),
    include_str!("../../data/foundry_settlements/recipe/combustion_generator_mv.json"),
    include_str!("../../data/foundry_settlements/recipe/dining_table.json"),
    include_str!("../../data/foundry_settlements/recipe/electric_light.json"),
    include_str!("../../data/foundry_settlements/recipe/electric_freezer.json"),
    include_str!("../../data/foundry_settlements/recipe/electric_furnace.json"),
    include_str!("../../data/foundry_settlements/recipe/electric_workshop.json"),
    include_str!("../../data/foundry_settlements/recipe/radio_telegraph.json"),
    include_str!("../../data/foundry_settlements/recipe/hydroponic_basin.json"),
    include_str!("../../data/foundry_settlements/recipe/sun_lamp.json"),
    include_str!("../../data/foundry_settlements/recipe/rich_loam.json"),
    include_str!("../../data/foundry_settlements/recipe/wood_spike_trap.json"),
    include_str!("../../data/foundry_settlements/recipe/stone_spike_trap.json"),
    include_str!("../../data/foundry_settlements/recipe/steel_spike_trap.json"),
    include_str!("../../data/foundry_settlements/recipe/plasteel_spike_trap.json"),
    include_str!("../../data/foundry_settlements/recipe/blast_mine_trap.json"),
    include_str!("../../data/foundry_settlements/recipe/flame_mine_trap.json"),
    include_str!("../../data/foundry_settlements/recipe/pulse_mine_trap.json"),
    include_str!("../../data/foundry_settlements/recipe/foam_mine_trap.json"),
    include_str!("../../data/foundry_settlements/recipe/quench_popper.json"),
    include_str!("../../data/foundry_settlements/recipe/sentry_turret.json"),
    include_str!("../../data/foundry_settlements/recipe/heavy_autocannon.json"),
    include_str!("../../data/foundry_settlements/recipe/longshot_turret.json"),
    include_str!("../../data/foundry_settlements/recipe/siege_mortar.json"),
    include_str!("../../data/foundry_settlements/recipe/sandbag_barricade.json"),
    include_str!("../../data/foundry_settlements/recipe/timber_barricade.json"),
    include_str!("../../data/foundry_settlements/recipe/trade_beacon.json"),
    include_str!("../../data/foundry_settlements/recipe/launch_tube.json"),
    include_str!("../../data/foundry_settlements/recipe/cargo_pod.json"),
    include_str!("../../data/foundry_settlements/recipe/structural_keel.json"),
    include_str!("../../data/foundry_settlements/recipe/aether_reactor.json"),
    include_str!("../../data/foundry_settlements/recipe/helm_console.json"),
    include_str!("../../data/foundry_settlements/recipe/sky_thruster.json"),
    include_str!("../../data/foundry_settlements/recipe/stasis_berth.json"),
    include_str!("../../data/foundry_settlements/recipe/fabrication_bench.json"),
    include_str!("../../data/foundry_settlements/recipe/feed_trough.json"),
    include_str!("../../data/foundry_settlements/recipe/feeding_spot.json"),
    include_str!("../../data/foundry_settlements/recipe/wedding_spot.json"),
    include_str!("../../data/foundry_settlements/recipe/fireplace.json"),
    include_str!("../../data/foundry_settlements/recipe/game_of_ur_board.json"),
    include_str!("../../data/foundry_settlements/recipe/hut_warden.json"),
    include_str!("../../data/foundry_settlements/recipe/ice_box.json"),
    include_str!("../../data/foundry_settlements/recipe/prisoner_cot.json"),
    include_str!("../../data/foundry_settlements/recipe/bedroll.json"),
    include_str!("../../data/foundry_settlements/recipe/single_bed.json"),
    include_str!("../../data/foundry_settlements/recipe/stone_single_bed.json"),
    include_str!("../../data/foundry_settlements/recipe/metal_single_bed.json"),
    include_str!("../../data/foundry_settlements/recipe/hospital_bed.json"),
    include_str!("../../data/foundry_settlements/recipe/sleeping_spot.json"),
    include_str!("../../data/foundry_settlements/recipe/poker_table.json"),
    include_str!("../../data/foundry_settlements/recipe/raid_alarm_light.json"),
    include_str!("../../data/foundry_settlements/recipe/sculptors_table.json"),
    include_str!("../../data/foundry_settlements/recipe/sculpture_grand.json"),
    include_str!("../../data/foundry_settlements/recipe/sculpture_large.json"),
    include_str!("../../data/foundry_settlements/recipe/sculpture_small.json"),
    include_str!("../../data/foundry_settlements/recipe/shingles.json"),
    include_str!("../../data/foundry_settlements/recipe/rf_converter.json"),
    include_str!("../../data/foundry_settlements/recipe/solar_panel_ulv.json"),
    include_str!("../../data/foundry_settlements/recipe/steam_turbine_lv.json"),
    include_str!("../../data/foundry_settlements/recipe/timber_frame.json"),
    include_str!("../../data/foundry_settlements/recipe/transformer_ulv_lv.json"),
    include_str!("../../data/foundry_settlements/recipe/transformer_lv_mv.json"),
    include_str!("../../data/foundry_settlements/recipe/transformer_mv_hv.json"),
];

const VANILLA_RECIPES: &[(&str, u32, &[(&str, u32)])] = &[
    ("minecraft:oak_door", 3, &[("minecraft:oak_planks", 6)]),
    ("minecraft:iron_door", 3, &[("minecraft:iron_ingot", 6)]),
    ("minecraft:torch", 4, &[("minecraft:coal", 1), ("minecraft:stick", 1)]),
    ("minecraft:lantern", 1, &[("minecraft:iron_nugget", 8), ("minecraft:torch", 1)]),
    ("minecraft:chest", 1, &[("minecraft:oak_planks", 8)]),
    ("minecraft:barrel", 1, &[("minecraft:oak_planks", 6), ("minecraft:oak_slab", 2)]),
    ("minecraft:crafting_table", 1, &[("minecraft:oak_planks", 4)]),
    ("minecraft:composter", 1, &[("minecraft:oak_slab", 7)]),
    ("minecraft:stonecutter", 1, &[("minecraft:iron_ingot", 1), ("minecraft:stone", 3)]),
    ("minecraft:blast_furnace", 1, &[("minecraft:iron_ingot", 5), ("minecraft:furnace", 1), ("minecraft:smooth_stone", 3)]),
    ("minecraft:smoker", 1, &[("minecraft:oak_log", 4), ("minecraft:furnace", 1)]),
    ("minecraft:target", 1, &[("minecraft:redstone", 4), ("minecraft:hay_block", 1)]),
    ("minecraft:brewing_stand", 1, &[("minecraft:blaze_rod", 1), ("minecraft:cobblestone", 3)]),
    ("minecraft:fletching_table", 1, &[("minecraft:flint", 2), ("minecraft:oak_planks", 4)]),
    ("minecraft:lectern", 1, &[("minecraft:oak_slab", 4), ("minecraft:bookshelf", 1)]),
    ("minecraft:hay_block", 1, &[("minecraft:wheat", 9)]),
    ("minecraft:smithing_table", 1, &[("minecraft:iron_ingot", 2), ("minecraft:oak_planks", 4)]),
    ("minecraft:campfire", 1, &[("minecraft:stick", 3), ("minecraft:coal", 1), ("minecraft:oak_log", 3)]),
    ("minecraft:cauldron", 1, &[("minecraft:iron_ingot", 7)]),
    ("minecraft:loom", 1, &[("minecraft:string", 2), ("minecraft:oak_planks", 2)]),
    ("minecraft:crafter", 1, &[("minecraft:iron_ingot", 5), ("minecraft:crafting_table", 1), ("minecraft:redstone", 2), ("minecraft:dropper", 1)]),
    ("minecraft:cartography_table", 1, &[("minecraft:paper", 2), ("minecraft:oak_planks", 4)]),
    ("minecraft:grindstone", 1, &[("minecraft:stick", 2), ("minecraft:stone_slab", 1), ("minecraft:oak_planks", 2)]),
    ("minecraft:flower_pot", 1, &[("minecraft:brick", 3)]),
    ("minecraft:white_carpet", 3, &[("minecraft:white_wool", 2)]),
    ("minecraft:painting", 1, &[("minecraft:stick", 8), ("minecraft:white_wool", 1)]),
    ("minecraft:iron_bars", 16, &[("minecraft:iron_ingot", 6)]),
    ("minecraft:cobblestone_wall", 6, &[("minecraft:cobblestone", 6)]),
    ("minecraft:oak_fence", 3, &[("minecraft:oak_planks", 4), ("minecraft:stick", 2)]),
    ("minecraft:oak_stairs", 4, &[("minecraft:oak_planks", 6)]),
    ("minecraft:oak_slab", 6, &[("minecraft:oak_planks", 3)]),
    ("minecraft:oak_planks", 4, &[("minecraft:oak_log", 1)]),
    ("minecraft:stone_bricks", 4, &[("minecraft:stone", 4)]),
];

fn sort_cost(mut items: Vec<(String, u32)>) -> Vec<(String, u32)> {
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items
}

fn parse_foundry_recipes() -> HashMap<String, RecipeEntry> {
    let mut map = HashMap::new();
    for text in FOUNDRY_RECIPE_JSONS {
        let raw: RawRecipe = serde_json::from_str(text).expect("valid foundry recipe json");
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        if !raw.pattern.is_empty() {
            for row in &raw.pattern {
                for ch in row.chars() {
                    if ch == ' ' {
                        continue;
                    }
                    if let Some(id) = raw.key.get(&ch.to_string()).and_then(RawIngredient::canonical) {
                        *counts.entry(id).or_default() += 1;
                    }
                }
            }
        } else {
            for ing in &raw.ingredients {
                if let Some(id) = ing.canonical() {
                    *counts.entry(id).or_default() += 1;
                }
            }
        }
        let ingredients = sort_cost(counts.into_iter().collect());
        map.insert(raw.result.id, RecipeEntry { result_count: raw.result.count.max(1), ingredients });
    }
    map
}

fn foundry_recipes() -> &'static HashMap<String, RecipeEntry> {
    static RECIPES: OnceLock<HashMap<String, RecipeEntry>> = OnceLock::new();
    RECIPES.get_or_init(parse_foundry_recipes)
}

pub fn raw_recipe(block: &str) -> Option<(u32, Vec<(String, u32)>)> {
    if let Some(entry) = foundry_recipes().get(block) {
        return Some((entry.result_count, entry.ingredients.clone()));
    }
    if let Some(&(_, count, ings)) = VANILLA_RECIPES.iter().find(|(id, _, _)| *id == block) {
        let ingredients = sort_cost(ings.iter().map(|(i, n)| ((*i).to_owned(), *n)).collect());
        return Some((count.max(1), ingredients));
    }
    if let Some(grid) = blueprint::made(block) {
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        for item in grid {
            *counts.entry((*item).to_owned()).or_default() += 1;
        }
        return Some((1, sort_cost(counts.into_iter().collect())));
    }
    None
}

// Per-unit cost rounds up against recipe output count so building never costs less than crafting.
pub fn recipe_cost(block: &str) -> Option<Vec<(String, u32)>> {
    let (out, ings) = raw_recipe(block)?;
    let out = out.max(1);
    Some(sort_cost(ings.into_iter().map(|(item, n)| (item, n.div_ceil(out))).collect()))
}

pub fn prop_cost(block: &str) -> Vec<(String, u32)> {
    recipe_cost(block).unwrap_or_else(|| vec![(block.to_owned(), 1)])
}

pub fn prop_blueprint(block: &str, item: &str) -> Blueprint {
    placement::block_blueprint(block, item)
}

pub fn station_works(block: &str) -> Vec<Work> {
    let mut works = Vec::new();
    for w in Work::ALL {
        if blueprint::station_block(w) == block && !works.contains(&w) {
            works.push(w);
        }
    }
    if block == bionics::BENCH && !works.contains(&Work::Smith) {
        works.push(Work::Smith);
    } else if block == sculpture::TABLE && !works.contains(&Work::Art) {
        works.push(Work::Art);
    } else if block == animals::BUTCHER_TABLE && !works.contains(&Work::Hunt) {
        works.push(Work::Hunt);
    }
    for m in MOD_BLOCKS {
        if m.block == block {
            if let Some(w) = m.work {
                if !works.contains(&w) {
                    works.push(w);
                }
            }
        }
    }
    works
}

pub fn is_production_station(block: &str) -> bool {
    if matches!(block, bionics::BENCH | sculpture::TABLE | animals::BUTCHER_TABLE) {
        return true;
    }
    if Work::ALL
        .into_iter()
        .filter(|w| !matches!(w, Work::Guard | Work::Firefight | Work::Warden | Work::Haul))
        .any(|w| blueprint::station_block(w) == block)
    {
        return true;
    }
    MOD_BLOCKS.iter().any(|m| m.block == block && !matches!(m.vanilla, "minecraft:chest" | "minecraft:barrel"))
}

pub fn rot_facing(rot: u8) -> &'static str {
    ["north", "east", "south", "west"][(rot % 4) as usize]
}

pub fn facing_step(facing: &str) -> Pos {
    match facing {
        "north" => [0, 0, -1],
        "east" => [1, 0, 0],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        _ => [0, 0, 0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::build_menu::{self, Category, EntryTarget, LockReason};
    use crate::core::camp::{Camp, Workplace};
    use crate::core::jobs::{Detail, JobKey};
    use crate::core::rooms;
    use crate::core::{BlockView, ColonistId, Counts, Face, Reason, Vec3, Work, World};
    use crate::core::{furniture, icebox, lights, power_machines, prison, recreation, research_tree};
    use std::collections::{HashMap, HashSet};

    #[derive(Default)]
    struct TestWorld {
        tick: u64,
        pos: HashMap<ColonistId, Vec3>,
        blocks: HashMap<Pos, String>,
        containers: HashMap<Pos, Counts>,
        cargo: HashMap<ColonistId, Counts>,
    }

    impl World for TestWorld {
        fn time(&self) -> u64 {
            self.tick
        }
        fn is_night(&self) -> bool {
            false
        }
        fn colonist_pos(&self, c: ColonistId) -> Option<Vec3> {
            self.pos.get(&c).copied()
        }
        fn walk_to(&mut self, c: ColonistId, target: Pos, _speed: f64) {
            self.pos.insert(c, [target[0] as f64 + 0.5, target[1] as f64, target[2] as f64 + 0.5]);
        }
        fn stop(&mut self, _c: ColonistId) {}
        fn block(&self, p: Pos) -> BlockView {
            match self.blocks.get(&p) {
                Some(id) => BlockView::Block { id: id.clone(), mature: false },
                None if p[1] < 64 => BlockView::Block { id: "minecraft:stone".to_owned(), mature: false },
                None => BlockView::Air,
            }
        }
        fn container(&self, p: Pos) -> Option<Counts> {
            self.containers.get(&p).cloned()
        }
        fn cargo(&self, c: ColonistId) -> Counts {
            self.cargo.get(&c).cloned().unwrap_or_default()
        }
        fn take(&mut self, c: ColonistId, from: Pos, _face: Face, item: &str, n: u32) -> Result<u32, Reason> {
            let Some(chest) = self.containers.get_mut(&from) else { return Ok(0) };
            let have = chest.get(item).copied().unwrap_or(0);
            let took = have.min(n);
            if took > 0 {
                if have == took {
                    chest.remove(item);
                } else {
                    chest.insert(item.to_owned(), have - took);
                }
                *self.cargo.entry(c).or_default().entry(item.to_owned()).or_default() += took;
            }
            Ok(took)
        }
        fn put(&mut self, _c: ColonistId, _to: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
            Ok(0)
        }
        fn place(&mut self, c: ColonistId, pos: Pos, item: &str, yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
            let bag = self.cargo.entry(c).or_default();
            let have = bag.get(item).copied().unwrap_or(0);
            if have == 0 {
                return Err(Reason::WaitingFor(item.to_owned()));
            }
            if have == 1 {
                bag.remove(item);
            } else {
                bag.insert(item.to_owned(), have - 1);
            }
            self.blocks.insert(pos, item.to_owned());
            if let Some((other, _, _)) = blueprint::second_half(item, pos, yaw.map(|y| ((y / 90.0).round() as i32).rem_euclid(4) as u8)) {
                self.blocks.insert(other, item.to_owned());
            }
            Ok(())
        }
        fn harvest(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
            Ok(())
        }
        fn use_on(&mut self, _c: ColonistId, _pos: Pos, _item: &str) -> Result<(), Reason> {
            Ok(())
        }
        fn eat(&mut self, _c: ColonistId, _item: &str) -> Result<u32, Reason> {
            Ok(0)
        }
        fn sleep(&mut self, _c: ColonistId, _bed: Option<Pos>) -> Result<(), Reason> {
            Ok(())
        }
    }

    fn test_camp() -> Camp {
        Camp::new(1, "Ashford", [8, 64, 8])
    }

    #[test]
    fn every_prop_cost_matches_recipe_and_never_costs_less_than_crafting() {
        let camp = test_camp();
        let all = build_menu::catalogue(&camp, |_| true);
        for entry in &all {
            let EntryTarget::Block { block, .. } = &entry.target else { continue };
            assert_eq!(entry.cost, prop_cost(block), "catalogue cost drifted for {block}");
            assert!(!entry.cost.is_empty(), "{block} has empty cost");
            if let Some((out, raw)) = raw_recipe(block) {
                let cost_map: HashMap<&str, u32> = entry.cost.iter().map(|(k, v)| (k.as_str(), *v)).collect();
                for (ing, need) in &raw {
                    let per_unit = cost_map.get(ing.as_str()).copied().unwrap_or(0);
                    assert!(
                        per_unit.saturating_mul(out) >= *need,
                        "{block}: building {out} costs {} of {ing}, less than recipe's {need}",
                        per_unit.saturating_mul(out)
                    );
                }
            } else {
                assert_eq!(entry.cost, vec![(block.clone(), 1)], "{block} without recipe should cost 1x itself");
            }
        }
    }

    #[test]
    fn required_props_and_every_work_station_are_in_catalogue() {
        let camp = test_camp();
        let all = build_menu::catalogue(&camp, |_| true);
        let ids: HashSet<&str> = all
            .iter()
            .filter_map(|e| match &e.target {
                EntryTarget::Block { block, .. } => Some(block.as_str()),
                _ => None,
            })
            .collect();
        let required = [
            prison::PRISONER_COT,
            animals::ANIMAL_BED,
            animals::big_beds::MEDIUM_BED,
            animals::big_beds::LARGE_BED,
            furniture::DINING_TABLE,
            recreation::CHAIR,
            lights::TORCH_ITEM,
            lights::LANTERN_ITEM,
            lights::COLORED_LAMP_BLOCK,
            power_machines::ELECTRIC_LIGHT,
            "minecraft:oak_door",
            "minecraft:iron_door",
            "foundry_settlements:single_bed",
            "foundry_settlements:stone_single_bed",
            "foundry_settlements:metal_single_bed",
            "foundry_settlements:bedroll",
            "foundry_settlements:sleeping_spot",
            "minecraft:chest",
            "minecraft:barrel",
            icebox::ICE_BOX,
            bionics::BENCH,
            sculpture::TABLE,
            animals::BUTCHER_TABLE,
        ];
        for block in required {
            assert!(ids.contains(block), "missing required prop {block}");
        }
        for work in Work::ALL {
            let station = blueprint::station_block(work);
            assert!(ids.contains(station), "missing work station {station} for {work:?}");
        }
        for m in MOD_BLOCKS {
            assert!(ids.contains(m.block), "missing mod station {}", m.block);
        }
        let furn: Vec<String> = build_menu::by_category(&camp, Category::Furniture, |_| true)
            .into_iter()
            .filter_map(|e| match e.target {
                EntryTarget::Block { block, .. } => Some(block),
                _ => None,
            })
            .collect();
        assert!(furn.iter().any(|b| b == furniture::DINING_TABLE));
        assert!(furn.iter().any(|b| b == recreation::CHAIR));
        assert!(furn.iter().any(|b| b == "foundry_settlements:single_bed"));
        assert!(!furn.iter().any(|b| b.starts_with("minecraft:") && b.ends_with("_bed")));
    }

    #[test]
    fn work_stations_unlock_with_research_and_mod_tier() {
        let mut camp = test_camp();
        // Tailor's station (loom) is research-gated via the tailor hut unlockers.
        let tailor_nodes = research_tree::tree().unlockers("tailor");
        assert!(!tailor_nodes.is_empty(), "expected tailor research unlockers");
        let loom_locked = build_menu::find_entry(&camp, "block:minecraft:loom", |_| true).unwrap();
        assert!(matches!(loom_locked.locked, Some(LockReason::Research(_))), "loom should require research");
        for node in &tailor_nodes {
            camp.research.grant(&node.id);
        }
        let loom_open = build_menu::find_entry(&camp, "block:minecraft:loom", |_| true).unwrap();
        assert!(loom_open.locked.is_none(), "loom should unlock after tailor research");

        // Mod station unlocks once both its work's research and its workplace tier are satisfied.
        let iron_furnace = MOD_BLOCKS.iter().find(|m| m.block == "ironfurnaces:iron_furnace").unwrap();
        let locked = build_menu::find_entry(&camp, &format!("block:{}", iron_furnace.block), |_| true).unwrap();
        assert!(locked.locked.is_some(), "iron furnace should start locked");
        if let Some(work) = iron_furnace.work {
            for node in research_tree::tree().unlockers(work.name()) {
                camp.research.grant(&node.id);
            }
            camp.workplaces.push(Workplace {
                id: 1,
                work,
                tier: iron_furnace.tier,
                origin: [8, 64, 8],
                rot: 0,
                station: [8, 64, 8],
                upgrading: None,
                style: None,
                building: String::new(),
            });
        }
        let unlocked = build_menu::find_entry(&camp, &format!("block:{}", iron_furnace.block), |_| true).unwrap();
        assert!(unlocked.locked.is_none(), "iron furnace should unlock at tier {}", iron_furnace.tier);
    }

    #[test]
    fn every_oriented_prop_is_placed_facing_as_ghost_showed() {
        let origin = [10, 64, 10];
        let props = [
            prison::PRISONER_COT,
            "foundry_settlements:single_bed",
            "foundry_settlements:sleeping_spot",
            animals::ANIMAL_BED,
            furniture::DINING_TABLE,
            recreation::CHAIR,
            "minecraft:oak_door",
            "minecraft:iron_door",
            "minecraft:chest",
            "minecraft:barrel",
            icebox::ICE_BOX,
            "minecraft:smoker",
            "minecraft:blast_furnace",
            "minecraft:stonecutter",
            "minecraft:lectern",
            "minecraft:loom",
            "minecraft:crafter",
            "minecraft:grindstone",
            prison::WARDEN_DESK,
            bionics::BENCH,
            sculpture::TABLE,
            animals::BUTCHER_TABLE,
        ];
        for block in props {
            assert!(placement::has_facing(block), "{block} should have facing");
            let bp = prop_blueprint(block, block);
            for rot in 0..4u8 {
                let expected = rot_facing(rot);
                let plot = placement::footprint(&bp, origin, rot, &[]);
                let g = placement::ghost_of(&bp, origin, rot, plot);
                let mut camp = test_camp();
                let id = camp.place_order(bp.clone(), origin, rot, None, &[], None).unwrap();
                let order = camp.orders.iter().find(|o| o.id == id).unwrap();
                let part = &order.blueprint.parts[0];
                let rotated = blueprint::rotate_props(&part.props, order.rot);
                assert_eq!(g.palette[0].1, rotated, "{block} rot {rot} ghost vs order props");
                assert_eq!(rotated, vec![("facing".to_owned(), expected.to_owned())], "{block} rot {rot} facing");
                let yaw = part.yaw(order.rot).expect("oriented prop yaw");
                let two = block.ends_with("_door") || blueprint::is_two_part_bed(block);
                let turn = ((yaw / 90.0).round() as i32).rem_euclid(4) as usize;
                assert_eq!(["south", "west", "north", "east"][turn], expected, "{block} rot {rot} yaw");
                if two {
                    let step = facing_step(expected);
                    let expected_second = if blueprint::is_two_part_bed(block) {
                        [origin[0] + step[0], origin[1], origin[2] + step[2]]
                    } else {
                        [origin[0], origin[1] + 1, origin[2]]
                    };
                    let positions: Vec<Pos> = g.blocks().map(|(p, _)| p).collect();
                    assert_eq!(positions, vec![origin, expected_second], "{block} rot {rot} two-part ghost");
                    assert_eq!(order.plot(), plot, "{block} rot {rot} order plot covers both halves");
                }
            }
        }
    }

    #[test]
    fn props_get_built_from_stock_and_rooms_pick_them_up() {
        let mut m = TestWorld::default();
        let mut camp = test_camp();
        let builder = camp.recruit(100, "Ada", 0).unwrap();
        m.pos.insert(builder, [8.5, 64.0, 8.5]);
        let stock_pos = [6, 64, 6];
        camp.rt.stockpiles.push(stock_pos);
        let mut chest = Counts::new();
        for item in [
            "foundry_settlements:single_bed",
            furniture::DINING_TABLE,
            recreation::CHAIR,
            lights::LANTERN_ITEM,
            "minecraft:oak_door",
            "minecraft:barrel",
            "minecraft:smoker",
        ] {
            chest.insert(item.to_owned(), 2);
        }
        m.containers.insert(stock_pos, chest);

        let placements: [(&str, Pos, u8); 7] = [
            ("foundry_settlements:single_bed", [10, 64, 10], 1),
            (furniture::DINING_TABLE, [12, 64, 10], 2),
            (recreation::CHAIR, [12, 64, 11], 0),
            (lights::LANTERN_ITEM, [14, 64, 10], 0),
            ("minecraft:oak_door", [10, 64, 13], 2),
            ("minecraft:barrel", [14, 64, 12], 3),
            ("minecraft:smoker", [12, 64, 13], 1),
        ];

        for &(block, pos, rot) in &placements {
            let bp = prop_blueprint(block, block);
            let id = camp.place_order(bp, pos, rot, None, &[], None).unwrap();
            m.tick += crate::core::camp::PLAN_EVERY;
            camp.tick(&mut m);
            let job = camp
                .rt
                .board
                .iter()
                .find(|j| matches!(j.key, JobKey::Place { order, .. } if order == id))
                .cloned()
                .unwrap_or_else(|| panic!("no place job for {block}"));
            let Detail::Place { pos: jpos, item, block: jblock, yaw, props, .. } = &job.detail else {
                panic!("expected Detail::Place for {block}");
            };
            assert_eq!(*jpos, pos);
            assert_eq!(jblock, block);
            if placement::has_facing(block) {
                assert_eq!(*props, vec![("facing".to_owned(), rot_facing(rot).to_owned())]);
                assert!(yaw.is_some());
            }
            let took = m.take(builder, stock_pos, Face::Up, item, 1).unwrap();
            assert_eq!(took, 1);
            m.place(builder, *jpos, item, *yaw, props).unwrap();
            m.tick += crate::core::camp::PLAN_EVERY;
            camp.tick(&mut m);
            assert!(camp.orders.iter().find(|o| o.id == id).unwrap().done, "{block} order should finish");
        }

        // Build an enclosed room around the placed table, chair, bed and smoker and verify rooms::scan picks them up.
        for x in 9..=15 {
            for z in 9..=15 {
                m.blocks.insert([x, 63, z], "minecraft:stone".into());
                m.blocks.insert([x, 67, z], "minecraft:stone".into());
                if x == 9 || x == 15 || z == 9 || z == 15 {
                    for y in 64..=66 {
                        m.blocks.insert([x, y, z], "minecraft:oak_planks".into());
                    }
                }
            }
        }
        let scanned = rooms::scan(&rooms::Of(&m), ([9, 63, 9], [15, 67, 15]), rooms::Hint::default(), 0).expect("loaded room");
        assert!(!scanned.rooms.is_empty(), "expected room to be scanned");
        let room = &scanned.rooms[0];
        assert!(room.beds.contains(&[10, 64, 10]), "room should pick up built bed");
        assert!(room.tables.contains(&[12, 64, 10]), "room should pick up built dining table");
        assert!(room.chairs.contains(&[12, 64, 11]), "room should pick up built chair");
    }

    #[test]
    fn two_part_bed_order_blocks_overlap_on_head_cell() {
        for block in ["foundry_settlements:single_bed", "foundry_settlements:sleeping_spot", "foundry_settlements:bedroll"] {
            for rot in 0..4 {
                let mut camp = test_camp();
                let bed = prop_blueprint(block, block);
                let origin = [10, 64, 10];
                let head = blueprint::second_half(block, origin, Some((2 + rot) % 4)).unwrap().0;
                camp.place_order(bed, origin, rot, None, &[], None).unwrap();
                let chair = prop_blueprint(recreation::CHAIR, recreation::CHAIR);
                assert!(camp.place_order(chair, head, 0, None, &[], None).is_err(), "{block} rot {rot}");
            }
        }
    }
}
