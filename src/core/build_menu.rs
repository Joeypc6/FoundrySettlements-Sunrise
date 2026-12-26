use super::animals;
use super::bionics;
use super::blueprint::{self, MOD_BLOCKS};
use super::building;
use super::camp::{Camp, ZoneKind};
use super::claims;
use super::decor;
use super::furniture;
use super::icebox;
use super::lights;
use super::modules::item_name;
use super::power_machines;
use super::prison;
use super::props;
use super::recreation;
use super::research_effects;
use super::research_tree;
use super::net_hub;
use super::rf_converter;
use super::sculpture;
use super::{Line, Pos, Work};
use crate::line;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Category {
    Structure = 0,
    Production = 1,
    Furniture = 2,
    StorageZones = 3,
    Defence = 4,
    Decor = 5,
    Huts = 6,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Structure,
        Category::Production,
        Category::Furniture,
        Category::StorageZones,
        Category::Defence,
        Category::Decor,
        Category::Huts,
    ];

    pub fn from_u8(v: u8) -> Option<Category> {
        Category::ALL.get(usize::from(v)).copied()
    }

    pub fn title_key(self) -> &'static str {
        match self {
            Category::Structure => "ui.foundry_settlements.build_tab_structure",
            Category::Production => "ui.foundry_settlements.build_tab_production",
            Category::Furniture => "ui.foundry_settlements.build_tab_furniture",
            Category::StorageZones => "ui.foundry_settlements.build_tab_storage",
            Category::Defence => "ui.foundry_settlements.build_tab_defence",
            Category::Decor => "ui.foundry_settlements.build_tab_decor",
            Category::Huts => "ui.foundry_settlements.build_tab_huts",
        }
    }

    pub fn title_line(self) -> Line {
        match self {
            Category::Structure => line!("ui.foundry_settlements.build_tab_structure", "Structure"),
            Category::Production => line!("ui.foundry_settlements.build_tab_production", "Production"),
            Category::Furniture => line!("ui.foundry_settlements.build_tab_furniture", "Furniture"),
            Category::StorageZones => line!("ui.foundry_settlements.build_tab_storage", "Storage & zones"),
            Category::Defence => line!("ui.foundry_settlements.build_tab_defence", "Defence"),
            Category::Decor => line!("ui.foundry_settlements.build_tab_decor", "Decor"),
            Category::Huts => line!("ui.foundry_settlements.build_tab_huts", "Huts"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryTarget {
    Block { block: String, item: String },
    Hut { building_id: String, tier: u8 },
    Zone(ZoneKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LockReason {
    Research(Line),
    Tier { tier: u8, work: Option<Work> },
}

impl LockReason {
    pub fn line(&self) -> Line {
        match self {
            LockReason::Research(name) => line!("ui.foundry_settlements.build_needs", "Needs: %s", name.clone()),
            LockReason::Tier { tier, work: Some(w) } => {
                line!("ui.foundry_settlements.build_needs_work_tier", "Needs: %s tier %s", w.title_line(), *tier)
            }
            LockReason::Tier { tier, work: None } => {
                line!("ui.foundry_settlements.build_needs_tier", "Needs: Tier %s", *tier)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub category: Category,
    pub icon: String,
    pub name: Line,
    pub cost: Vec<(String, u32)>,
    pub locked: Option<LockReason>,
    pub target: EntryTarget,
}

impl Entry {
    pub fn palette_pickable(&self) -> bool {
        !matches!(&self.target, EntryTarget::Block { block, .. } if block.starts_with("minecraft:") || block == blueprint::TIMBER_FRAME || block == blueprint::SHINGLES)
    }

    pub fn hover_details(&self) -> (Option<Line>, Option<[u16; 3]>, bool) {
        let (blueprint, purpose, work_spot) = match &self.target {
            EntryTarget::Block { block, item } => {
                let works = props::station_works(block);
                (Some(props::prop_blueprint(block, item)), works.first().copied(), crate::core::work_spot::is_station(block))
            }
            EntryTarget::Hut { building_id, .. } => {
                let work = building::work_of(building_id);
                (Some(work.map_or_else(blueprint::workshop, |w| blueprint::hut(w, 1))), work, false)
            }
            EntryTarget::Zone(_) => (None, None, false),
        };
        let size = blueprint.map(|bp| {
            let mut min = [i32::MAX; 3];
            let mut max = [i32::MIN; 3];
            for part in &bp.parts {
                for axis in 0..3 {
                    min[axis] = min[axis].min(part.at[axis]);
                    max[axis] = max[axis].max(part.at[axis]);
                }
            }
            if bp.parts.is_empty() { return [0, 0, 0]; }
            std::array::from_fn(|axis| (max[axis] - min[axis] + 1).min(u16::MAX as i32) as u16)
        });
        (purpose.map(Work::title_line), size, work_spot)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildSelection {
    pub camp: (u128, String),
    pub entry_id: String,
    pub target: EntryTarget,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionState {
    by_player: HashMap<u128, BuildSelection>,
}

impl SelectionState {
    pub fn select(&mut self, player: u128, selection: BuildSelection) {
        self.by_player.insert(player, selection);
    }

    pub fn get(&self, player: u128) -> Option<&BuildSelection> {
        self.by_player.get(&player)
    }

    pub fn take(&mut self, player: u128) -> Option<BuildSelection> {
        self.by_player.remove(&player)
    }

    pub fn clear(&mut self, player: u128) {
        self.by_player.remove(&player);
    }
}

pub fn colony_at(camps: &[Camp], player: u128, pos: Pos) -> Option<(u128, String)> {
    claims::own_colony_at(camps, player, pos).map(|i| (camps[i].owner, camps[i].name.clone()))
}

pub fn catalogue_for(camp: &Camp) -> Vec<Entry> {
    catalogue(camp, |id| camp.rt.mods.iter().any(|m| m == id))
}

pub fn by_category(camp: &Camp, category: Category, installed: impl Fn(&str) -> bool) -> Vec<Entry> {
    catalogue(camp, installed).into_iter().filter(|e| e.category == category).collect()
}

pub fn find_entry(camp: &Camp, entry_id: &str, installed: impl Fn(&str) -> bool) -> Option<Entry> {
    catalogue(camp, installed).into_iter().find(|e| e.id == entry_id)
}

pub fn catalogue(camp: &Camp, installed: impl Fn(&str) -> bool) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |entry: Entry| {
        if seen.insert(entry.id.clone()) {
            entries.push(entry);
        }
    };

    // Structure: derived from blueprint::MADE and the structural blocks used by blueprint::hut tiers 1..=5.
    let mut struct_blocks: Vec<String> = blueprint::MADE.iter().map(|(b, _)| (*b).to_owned()).collect();
    for tier in 1..=blueprint::MAX_TIER {
        let bp = blueprint::hut(Work::Build, tier);
        for part in &bp.parts {
            if is_structure_block(&part.block) && !struct_blocks.contains(&part.block) {
                struct_blocks.push(part.block.clone());
            }
        }
    }
    for extra in ["minecraft:oak_slab", "minecraft:oak_stairs"] {
        if !struct_blocks.iter().any(|b| b == extra) {
            struct_blocks.push(extra.to_owned());
        }
    }
    for block in struct_blocks {
        push(block_entry(Category::Structure, &block, props::prop_cost(&block), None));
    }

    // Production: workstations from Work::ALL via blueprint::station_block plus Foundry stations and loaded mod stations.
    let mut prod_blocks: Vec<String> = Vec::new();
    for work in Work::ALL {
        let station = blueprint::station_block(work);
        if matches!(work, Work::Guard | Work::Firefight | Work::Warden | Work::Haul) {
            continue;
        }
        if !prod_blocks.iter().any(|b| b == station) {
            prod_blocks.push(station.to_owned());
        }
    }
    for station in [bionics::BENCH, sculpture::TABLE, animals::BUTCHER_TABLE] {
        if !prod_blocks.iter().any(|b| b == station) {
            prod_blocks.push(station.to_owned());
        }
    }
    prod_blocks.extend(power_machines::ALL_GENERATOR_IDS.into_iter().chain([
        power_machines::ELECTRIC_FURNACE,
        power_machines::ELECTRIC_WORKSHOP,
        super::airship_trader::RADIO_TELEGRAPH,
        power_machines::HYDROPONIC_BASIN,
        super::fertility::RICH_LOAM,
        super::orbital_trade::TRADE_BEACON,
        super::pod_launcher::LAUNCH_TUBE,
        rf_converter::RF_CONVERTER_BLOCK,
    ]).map(str::to_owned));
    prod_blocks.extend(super::power::ALL_CABLE_IDS.into_iter().map(str::to_owned));
    prod_blocks.extend(super::power::ALL_TRANSFORMER_IDS.into_iter().chain(
        super::battery::ALL_BUFFER_IDS.into_iter().filter(|id| id.ends_with("_1")),
    ).map(str::to_owned));
    for block in prod_blocks {
        let lock = if block == rf_converter::RF_CONVERTER_BLOCK {
            research_effects::converter_gate(camp).err().map(|_| LockReason::Research(super::research_text::node_by_id(research_effects::RF_CONVERTER_RESEARCH)))
        } else {
            station_lock(camp, &block)
        };
        push(block_entry(Category::Production, &block, props::prop_cost(&block), lock));
    }
    for part in super::endgame::Part::ALL {
        let lock = (!camp.research.has(part.research())).then(|| LockReason::Research(super::research_text::node_by_id(part.research())));
        push(block_entry(Category::Production, part.block(), props::prop_cost(part.block()), lock));
    }
    for m in MOD_BLOCKS {
        if is_storage_vanilla(m.vanilla) || !installed(m.block) {
            continue;
        }
        push(block_entry(Category::Production, m.block, props::prop_cost(m.block), mod_block_lock(camp, m)));
    }

    // Furniture: dining table, chair, beds (furniture.rs, prison.rs, animals.rs), lights.
    let furniture_blocks = [
        furniture::DINING_TABLE,
        recreation::CHAIR,
        prison::PRISONER_COT,
        "foundry_settlements:single_bed",
        "foundry_settlements:stone_single_bed",
        "foundry_settlements:metal_single_bed",
        super::beds::HOSPITAL_BED,
        "foundry_settlements:sleeping_spot",
        "foundry_settlements:bedroll",
        animals::ANIMAL_BED,
        animals::big_beds::MEDIUM_BED,
        animals::big_beds::LARGE_BED,
        animals::ANIMAL_SLEEPING_SPOT,
        animals::FEED_TROUGH,
        animals::FEEDING_SPOT,
        super::social_events::WEDDING_SPOT,
        recreation::Venue::Billiards.block(),
        recreation::Venue::Chess.block(),
        recreation::Venue::Poker.block(),
        recreation::Venue::Ur.block(),
        lights::TORCH_ITEM,
        lights::LANTERN_ITEM,
        lights::COLORED_LAMP_BLOCK,
        power_machines::ELECTRIC_LIGHT,
        power_machines::SUN_LAMP,
    ];
    for block in furniture_blocks {
        push(block_entry(Category::Furniture, block, props::prop_cost(block), None));
    }

    // Storage & zones: chests, barrels, ice box, loaded mod storage blocks, and every ZoneKind for B5.
    for block in ["minecraft:chest", blueprint::station_block(Work::Haul), icebox::ICE_BOX, power_machines::ELECTRIC_FREEZER] {
        push(block_entry(Category::StorageZones, block, props::prop_cost(block), None));
    }
    for m in MOD_BLOCKS {
        if !is_storage_vanilla(m.vanilla) || !installed(m.block) {
            continue;
        }
        push(block_entry(Category::StorageZones, m.block, props::prop_cost(m.block), mod_block_lock(camp, m)));
    }
    for kind in ZONE_KINDS {
        push(zone_entry(kind));
    }

    // Defence: guard/firefight/warden stations, raid alarm, barriers.
    let defence_blocks = [
        blueprint::station_block(Work::Guard),
        blueprint::station_block(Work::Firefight),
        blueprint::station_block(Work::Warden),
        lights::RAID_ALARM_BLOCK,
        "minecraft:iron_bars",
        "minecraft:iron_door",
        "minecraft:cobblestone_wall",
        "minecraft:oak_fence",
    ];
    for block in defence_blocks {
        let lock = station_lock(camp, block);
        push(block_entry(Category::Defence, block, props::prop_cost(block), lock));
    }
    let traps = super::traps::TrapKind::ALL.map(|k| k.block_id());
    let turrets = super::turrets::TurretKind::ALL.map(|k| k.block_id());
    for block in traps.into_iter().chain(turrets).chain([super::mortars::BLOCK, super::cover::SANDBAGS, super::cover::TIMBER]) {
        push(block_entry(Category::Defence, block, props::prop_cost(block), None));
    }

    // Decor: derived from decor::Kind and sculpture::Size.
    for kind in decor::Kind::ALL {
        match kind {
            decor::Kind::PlantPot => push(block_entry(Category::Decor, "minecraft:flower_pot", props::prop_cost("minecraft:flower_pot"), None)),
            decor::Kind::Carpet => push(block_entry(Category::Decor, "minecraft:white_carpet", props::prop_cost("minecraft:white_carpet"), None)),
            decor::Kind::Sculpture => {
                for size in sculpture::Size::ALL {
                    let block = size.block();
                    push(block_entry(Category::Decor, block, props::prop_cost(block), None));
                }
            }
            decor::Kind::Bed => {}
        }
    }
    push(block_entry(Category::Decor, "minecraft:painting", props::prop_cost("minecraft:painting"), None));

    // Huts: every work with a hut, every building::EXTRA and building::OTHER.
    for work in Work::ALL.into_iter().filter(|w| w.has_hut()) {
        push(hut_entry(camp, work.name(), Some(work)));
    }
    for &(id, work, _) in building::EXTRA {
        // The network hub is not listed while AE2 is absent.
        if id != net_hub::HUB || camp.rt.ae2 {
            push(hut_entry(camp, id, Some(work)));
        }
    }
    for &(id, _) in building::OTHER {
        push(hut_entry(camp, id, None));
    }

    entries
}

const ZONE_KINDS: [ZoneKind; 6] = [
    ZoneKind::Stockpile,
    ZoneKind::Farm,
    ZoneKind::Restricted,
    ZoneKind::Forest,
    ZoneKind::Mine,
    ZoneKind::Pasture,
];

fn is_storage_vanilla(vanilla: &str) -> bool {
    matches!(vanilla, "minecraft:chest" | "minecraft:barrel")
}

fn is_structure_block(block: &str) -> bool {
    !matches!(block, "minecraft:crafting_table" | "minecraft:chest")
}

fn block_entry(category: Category, block: &str, cost: Vec<(String, u32)>, locked: Option<LockReason>) -> Entry {
    Entry {
        id: format!("block:{block}"),
        category,
        icon: block.to_owned(),
        name: Line::lit(capital(&item_name(block))),
        cost,
        locked,
        target: EntryTarget::Block { block: block.to_owned(), item: block.to_owned() },
    }
}

fn zone_entry(kind: ZoneKind) -> Entry {
    let (key, label, slug, icon) = match kind {
        ZoneKind::Stockpile => ("ui.foundry_settlements.build_zone_stockpile", "Stockpile zone", "stockpile", "minecraft:chest"),
        ZoneKind::Farm => ("ui.foundry_settlements.build_zone_farm", "Farm zone", "farm", "minecraft:wheat"),
        ZoneKind::Restricted => ("ui.foundry_settlements.build_zone_restricted", "Restricted zone", "restricted", "minecraft:red_concrete"),
        ZoneKind::Forest => ("ui.foundry_settlements.build_zone_forest", "Forest zone", "forest", "minecraft:oak_sapling"),
        ZoneKind::Mine => ("ui.foundry_settlements.build_zone_mine", "Mine zone", "mine", "minecraft:iron_pickaxe"),
        ZoneKind::Pasture => ("ui.foundry_settlements.build_zone_pasture", "Pasture zone", "pasture", "minecraft:lead"),
    };
    Entry {
        id: format!("zone:{slug}"),
        category: Category::StorageZones,
        icon: icon.to_owned(),
        name: Line::new(key, label),
        cost: Vec::new(),
        locked: None,
        target: EntryTarget::Zone(kind),
    }
}

fn hut_entry(camp: &Camp, id: &str, work: Option<Work>) -> Entry {
    let bp = match work {
        Some(w) => blueprint::hut(w, 1),
        None => blueprint::workshop(),
    };
    let mut cost: Vec<(String, u32)> = bp.bill().into_iter().collect();
    cost.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Entry {
        id: format!("hut:{id}"),
        category: Category::Huts,
        icon: format!("foundry_settlements:hut_{id}"),
        name: Line::lit(building::title(id)),
        cost,
        locked: hut_lock(camp, id),
        target: EntryTarget::Hut { building_id: id.to_owned(), tier: 1 },
    }
}

fn hut_lock(camp: &Camp, building_id: &str) -> Option<LockReason> {
    let canonical = building::canonical(building_id)?;
    if canonical == net_hub::HUB {
        return net_hub::hub_gate(camp).is_err().then(|| LockReason::Research(super::research_text::node_by_id(research_tree::NETWORKED_COLONY)));
    }
    let nodes = research_tree::tree().unlockers(&canonical);
    if nodes.is_empty() || nodes.iter().any(|n| camp.research.done.contains(&n.id)) {
        None
    } else {
        Some(LockReason::Research(super::research_text::node(nodes[0])))
    }
}

fn station_lock(camp: &Camp, block: &str) -> Option<LockReason> {
    let works = props::station_works(block);
    if works.is_empty() {
        return None;
    }
    // Unlocked if any profession using this station is unlocked.
    let mut first_lock = None;
    for w in works {
        match hut_lock(camp, w.name()) {
            None => return None,
            Some(reason) if first_lock.is_none() => first_lock = Some(reason),
            Some(_) => {}
        }
    }
    first_lock
}

fn mod_block_lock(camp: &Camp, m: &blueprint::ModBlock) -> Option<LockReason> {
    if let Some(w) = m.work {
        if let Some(reason) = hut_lock(camp, w.name()) {
            return Some(reason);
        }
    }
    mod_block_tier_lock(camp, m)
}

pub fn mod_block_tier_lock(camp: &Camp, m: &blueprint::ModBlock) -> Option<LockReason> {
    let max_tier = camp
        .workplaces
        .iter()
        .filter(|w| m.work.is_none_or(|want| w.work == want))
        .map(|w| w.tier)
        .max()
        .unwrap_or(0);
    (max_tier < m.tier).then_some(LockReason::Tier { tier: m.tier, work: m.work })
}

pub fn format_cost(cost: &[(String, u32)]) -> Line {
    if cost.is_empty() {
        return line!("ui.foundry_settlements.build_cost_free", "No materials");
    }
    let shown: Vec<String> = cost.iter().take(2).map(|(item, n)| format!("{n} {}", item_name(item))).collect();
    if cost.len() > 2 {
        line!("ui.foundry_settlements.build_cost_more", "%s, +%s more", shown.join(", "), cost.len() - 2)
    } else {
        Line::lit(shown.join(", "))
    }
}

pub fn format_cost_full(cost: &[(String, u32)]) -> String {
    cost.iter().map(|(item, n)| format!("{n} {}", item_name(item))).collect::<Vec<_>>().join(", ")
}

fn capital(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::permissions::Rank;

    fn test_camp() -> Camp {
        Camp::new(1, "Ashford", [0, 64, 0])
    }

    #[test]
    fn owned_blocks_match_registered_recipes_and_are_available_without_research() {
        let entries = catalogue(&test_camp(), |_| false);
        let cases = [
            ("foundry_settlements:transformer_ulv_lv", Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/transformer_ulv_lv.json"), include_str!("../../data/foundry_settlements/recipe/transformer_ulv_lv.json")),
            ("foundry_settlements:transformer_lv_mv", Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/transformer_lv_mv.json"), include_str!("../../data/foundry_settlements/recipe/transformer_lv_mv.json")),
            ("foundry_settlements:transformer_mv_hv", Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/transformer_mv_hv.json"), include_str!("../../data/foundry_settlements/recipe/transformer_mv_hv.json")),
            ("foundry_settlements:battery_buffer_ulv_1", Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/battery_buffer_ulv_1.json"), include_str!("../../data/foundry_settlements/recipe/battery_buffer_ulv_1.json")),
            ("foundry_settlements:battery_buffer_lv_1", Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/battery_buffer_lv_1.json"), include_str!("../../data/foundry_settlements/recipe/battery_buffer_lv_1.json")),
            ("foundry_settlements:battery_buffer_mv_1", Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/battery_buffer_mv_1.json"), include_str!("../../data/foundry_settlements/recipe/battery_buffer_mv_1.json")),
            ("foundry_settlements:battery_buffer_hv_1", Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/battery_buffer_hv_1.json"), include_str!("../../data/foundry_settlements/recipe/battery_buffer_hv_1.json")),
            ("foundry_settlements:single_bed", Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/single_bed.json"), include_str!("../../data/foundry_settlements/recipe/single_bed.json")),
            (super::super::beds::HOSPITAL_BED, Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/hospital_bed.json"), include_str!("../../data/foundry_settlements/recipe/hospital_bed.json")),
            ("foundry_settlements:bedroll", Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/bedroll.json"), include_str!("../../data/foundry_settlements/recipe/bedroll.json")),
            ("foundry_settlements:sleeping_spot", Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/sleeping_spot.json"), include_str!("../../data/foundry_settlements/recipe/sleeping_spot.json")),
            (animals::FEED_TROUGH, Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/feed_trough.json"), include_str!("../../data/foundry_settlements/recipe/feed_trough.json")),
            (animals::ANIMAL_SLEEPING_SPOT, Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/animal_sleeping_spot.json"), include_str!("../../data/foundry_settlements/recipe/animal_sleeping_spot.json")),
            (animals::FEEDING_SPOT, Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/feeding_spot.json"), include_str!("../../data/foundry_settlements/recipe/feeding_spot.json")),
            (crate::core::social_events::WEDDING_SPOT, Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/wedding_spot.json"), include_str!("../../data/foundry_settlements/recipe/wedding_spot.json")),
            (power_machines::STEAM_TURBINE_LV, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/steam_turbine_lv.json"), include_str!("../../data/foundry_settlements/recipe/steam_turbine_lv.json")),
            (power_machines::COMBUSTION_GEN_LV, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/combustion_generator_lv.json"), include_str!("../../data/foundry_settlements/recipe/combustion_generator_lv.json")),
            (power_machines::COMBUSTION_GEN_MV, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/combustion_generator_mv.json"), include_str!("../../data/foundry_settlements/recipe/combustion_generator_mv.json")),
            (power_machines::SOLAR_PANEL_ULV, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/solar_panel_ulv.json"), include_str!("../../data/foundry_settlements/recipe/solar_panel_ulv.json")),
            (power_machines::ELECTRIC_FREEZER, Category::StorageZones, include_str!("../../data/foundry_settlements/sunrise/block/electric_freezer.json"), include_str!("../../data/foundry_settlements/recipe/electric_freezer.json")),
            (power_machines::ELECTRIC_FURNACE, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/electric_furnace.json"), include_str!("../../data/foundry_settlements/recipe/electric_furnace.json")),
            (power_machines::ELECTRIC_WORKSHOP, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/electric_workshop.json"), include_str!("../../data/foundry_settlements/recipe/electric_workshop.json")),
            (power_machines::HYDROPONIC_BASIN, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/hydroponic_basin.json"), include_str!("../../data/foundry_settlements/recipe/hydroponic_basin.json")),
            (power_machines::SUN_LAMP, Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/sun_lamp.json"), include_str!("../../data/foundry_settlements/recipe/sun_lamp.json")),
            (super::super::fertility::RICH_LOAM, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/rich_loam.json"), include_str!("../../data/foundry_settlements/recipe/rich_loam.json")),
            (super::super::airship_trader::RADIO_TELEGRAPH, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/radio_telegraph.json"), include_str!("../../data/foundry_settlements/recipe/radio_telegraph.json")),
            ("foundry_settlements:wood_spike_trap", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/wood_spike_trap.json"), include_str!("../../data/foundry_settlements/recipe/wood_spike_trap.json")),
            ("foundry_settlements:stone_spike_trap", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/stone_spike_trap.json"), include_str!("../../data/foundry_settlements/recipe/stone_spike_trap.json")),
            ("foundry_settlements:steel_spike_trap", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/steel_spike_trap.json"), include_str!("../../data/foundry_settlements/recipe/steel_spike_trap.json")),
            ("foundry_settlements:plasteel_spike_trap", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/plasteel_spike_trap.json"), include_str!("../../data/foundry_settlements/recipe/plasteel_spike_trap.json")),
            ("foundry_settlements:blast_mine_trap", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/blast_mine_trap.json"), include_str!("../../data/foundry_settlements/recipe/blast_mine_trap.json")),
            ("foundry_settlements:flame_mine_trap", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/flame_mine_trap.json"), include_str!("../../data/foundry_settlements/recipe/flame_mine_trap.json")),
            ("foundry_settlements:pulse_mine_trap", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/pulse_mine_trap.json"), include_str!("../../data/foundry_settlements/recipe/pulse_mine_trap.json")),
            ("foundry_settlements:foam_mine_trap", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/foam_mine_trap.json"), include_str!("../../data/foundry_settlements/recipe/foam_mine_trap.json")),
            ("foundry_settlements:quench_popper", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/quench_popper.json"), include_str!("../../data/foundry_settlements/recipe/quench_popper.json")),
            ("foundry_settlements:sentry_turret", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/sentry_turret.json"), include_str!("../../data/foundry_settlements/recipe/sentry_turret.json")),
            ("foundry_settlements:heavy_autocannon", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/heavy_autocannon.json"), include_str!("../../data/foundry_settlements/recipe/heavy_autocannon.json")),
            ("foundry_settlements:longshot_turret", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/longshot_turret.json"), include_str!("../../data/foundry_settlements/recipe/longshot_turret.json")),
            ("foundry_settlements:siege_mortar", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/siege_mortar.json"), include_str!("../../data/foundry_settlements/recipe/siege_mortar.json")),
            ("foundry_settlements:sandbag_barricade", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/sandbag_barricade.json"), include_str!("../../data/foundry_settlements/recipe/sandbag_barricade.json")),
            ("foundry_settlements:timber_barricade", Category::Defence, include_str!("../../data/foundry_settlements/sunrise/block/timber_barricade.json"), include_str!("../../data/foundry_settlements/recipe/timber_barricade.json")),
            (super::super::orbital_trade::TRADE_BEACON, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/trade_beacon.json"), include_str!("../../data/foundry_settlements/recipe/trade_beacon.json")),
            (super::super::pod_launcher::LAUNCH_TUBE, Category::Production, include_str!("../../data/foundry_settlements/sunrise/block/launch_tube.json"), include_str!("../../data/foundry_settlements/recipe/launch_tube.json")),
            (recreation::Venue::Billiards.block(), Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/billiards_table.json"), include_str!("../../data/foundry_settlements/recipe/billiards_table.json")),
            (recreation::Venue::Chess.block(), Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/chess_table.json"), include_str!("../../data/foundry_settlements/recipe/chess_table.json")),
            (recreation::Venue::Poker.block(), Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/poker_table.json"), include_str!("../../data/foundry_settlements/recipe/poker_table.json")),
            (recreation::Venue::Ur.block(), Category::Furniture, include_str!("../../data/foundry_settlements/sunrise/block/game_of_ur_board.json"), include_str!("../../data/foundry_settlements/recipe/game_of_ur_board.json")),
        ];
        for (block, category, registration, recipe) in cases {
            let _: serde_json::Value = serde_json::from_str(registration).expect("valid block registration");
            let entry = entries.iter().find(|entry| entry.id == format!("block:{block}")).expect(block);
            assert_eq!(entry.target, EntryTarget::Block { block: block.into(), item: block.into() });
            assert_eq!(entry.category, category);
            let recipe: serde_json::Value = serde_json::from_str(recipe).expect("valid recipe");
            assert_eq!(recipe["result"]["id"].as_str(), Some(block));
            let mut expected = HashMap::<String, u32>::new();
            for ch in recipe["pattern"].as_array().expect("shaped recipe").iter().flat_map(|row| row.as_str().expect("pattern row").chars()).filter(|ch| *ch != ' ') {
                let ingredient = recipe["key"][ch.to_string()].as_str().expect("ingredient");
                let item = match ingredient {
                    "#minecraft:planks" => "minecraft:oak_planks",
                    "#minecraft:wool" => "minecraft:white_wool",
                    "#minecraft:wooden_slabs" => "minecraft:oak_slab",
                    other => other,
                };
                *expected.entry(item.to_owned()).or_default() += 1;
            }
            let count = recipe["result"]["count"].as_u64().unwrap_or(1) as u32;
            let actual: HashMap<_, _> = entry.cost.iter().cloned().collect();
            assert_eq!(actual, expected.into_iter().map(|(item, n)| (item, n.div_ceil(count))).collect());
            assert_eq!(entry.locked, None);
            assert!(entry.palette_pickable());
            assert_eq!(find_entry(&test_camp(), &entry.id, |_| false).as_ref(), Some(entry));
        }
    }

    #[test]
    fn larger_battery_buffers_are_not_build_palette_entries() {
        let entries = catalogue(&test_camp(), |_| false);
        for block in super::super::battery::ALL_BUFFER_IDS {
            if !block.ends_with("_1") {
                assert!(!entries.iter().any(|entry| entry.id == format!("block:{block}")), "unexpected {block}");
            }
        }
    }

    #[test]
    fn palette_pickability_uses_block_id_and_keeps_other_targets() {
        let camp = test_camp();
        let entries = catalogue(&camp, |_| true);
        assert!(entries.iter().any(|e| matches!(&e.target, EntryTarget::Block { block, .. } if block.starts_with("minecraft:"))));
        assert!(entries.iter().any(|e| matches!(&e.target, EntryTarget::Block { block, .. } if !block.starts_with("minecraft:"))));
        assert!(entries.iter().any(|e| matches!(e.target, EntryTarget::Hut { .. })));
        assert!(entries.iter().any(|e| matches!(e.target, EntryTarget::Zone(_))));
        for entry in entries {
            assert_eq!(entry.palette_pickable(), !matches!(&entry.target, EntryTarget::Block { block, .. } if block.starts_with("minecraft:") || block == blueprint::TIMBER_FRAME || block == blueprint::SHINGLES));
        }
    }

    #[test]
    fn plain_structural_materials_are_not_new_selections() {
        let entries = catalogue(&test_camp(), |_| true);
        for block in [blueprint::TIMBER_FRAME, blueprint::SHINGLES] {
            let entry = entries.iter().find(|entry| entry.id == format!("block:{block}")).unwrap();
            assert!(!entry.palette_pickable());
        }
        assert!(!entries.iter().any(|entry| entry.category == Category::Structure && entry.palette_pickable()));
    }

    #[test]
    fn every_catalogue_entry_has_cost_icon_category_and_unique_id() {
        let camp = test_camp();
        let all = catalogue(&camp, |_| true);
        assert!(!all.is_empty());
        let mut ids = HashSet::new();
        for e in &all {
            assert!(ids.insert(e.id.clone()), "duplicate entry id {}", e.id);
            assert!(!e.icon.is_empty(), "{} has no icon", e.id);
            assert!(Category::ALL.contains(&e.category));
            let cost_line = format_cost(&e.cost);
            assert!(!cost_line.en.is_empty(), "{} has empty cost line", e.id);
            if !matches!(e.target, EntryTarget::Zone(_)) {
                assert!(!e.cost.is_empty(), "{} has no materials", e.id);
            }
        }
        for cat in Category::ALL {
            assert!(all.iter().any(|e| e.category == cat), "category {cat:?} is empty");
        }
    }

    #[test]
    fn storage_and_zones_tab_lists_all_zone_kinds() {
        let camp = test_camp();
        let entries = by_category(&camp, Category::StorageZones, |_| false);
        for kind in ZONE_KINDS {
            assert!(entries.iter().any(|e| e.target == EntryTarget::Zone(kind)), "missing zone {kind:?}");
        }
    }

    #[test]
    fn mod_blocks_show_only_when_mod_is_loaded() {
        let camp = test_camp();
        let without = catalogue(&camp, |_| false);
        for m in MOD_BLOCKS {
            let id = format!("block:{}", m.block);
            assert!(!without.iter().any(|e| e.id == id), "unloaded mod block {} appeared", m.block);
        }
        let target = MOD_BLOCKS[0].block;
        let with_one = catalogue(&camp, |id| id == target);
        assert!(with_one.iter().any(|e| e.id == format!("block:{target}")));
        assert!(!with_one.iter().any(|e| e.id == format!("block:{}", MOD_BLOCKS[1].block)));
    }

    #[test]
    fn mod_block_research_and_tier_gates_are_independent() {
        let camp = Camp::new(1, "Ashford", [0, 64, 0]);
        let block = MOD_BLOCKS.iter().find(|m| m.work.is_some_and(|w| hut_lock(&camp, w.name()).is_some())).expect("research-gated mod block");
        assert!(matches!(mod_block_lock(&camp, block), Some(LockReason::Research(_))));
        assert_eq!(mod_block_tier_lock(&camp, block), Some(LockReason::Tier { tier: block.tier, work: block.work }));
    }

    #[test]
    fn locked_entries_say_why_for_research_and_tier() {
        let mut camp = test_camp();
        let all = catalogue(&camp, |_| true);
        let research_locked: Vec<&Entry> = all.iter().filter(|e| matches!(e.locked, Some(LockReason::Research(_)))).collect();
        assert!(!research_locked.is_empty(), "expected research-gated huts");
        for e in &research_locked {
            let reason = e.locked.as_ref().unwrap().line();
            assert!(!reason.en.is_empty() && !reason.args.is_empty(), "{} lock has no reason", e.id);
        }
        let tier_locked: Vec<&Entry> = all.iter().filter(|e| matches!(e.locked, Some(LockReason::Tier { .. }))).collect();
        assert!(!tier_locked.is_empty(), "expected tier-gated mod blocks");
        for e in &tier_locked {
            let reason = e.locked.as_ref().unwrap().line();
            assert!(!reason.en.is_empty(), "{} tier lock has no reason", e.id);
        }
        // Granting research unlocks the hut.
        let sample_hut = research_locked.iter().find(|e| matches!(e.target, EntryTarget::Hut { .. })).expect("expected research-gated hut");
        let sample_id = match &sample_hut.target {
            EntryTarget::Hut { building_id, .. } => building_id.clone(),
            _ => unreachable!(),
        };
        let canonical = building::canonical(&sample_id).unwrap();
        for node in research_tree::tree().unlockers(&canonical) {
            camp.research.grant(&node.id);
        }
        let unlocked = find_entry(&camp, &sample_hut.id, |_| true).unwrap();
        assert!(unlocked.locked.is_none(), "granting research should unlock {}", unlocked.id);
    }

    #[test]
    fn build_key_colony_check_admits_member_inside_and_refuses_others() {
        let mut camp = test_camp();
        let member = 42u128;
        let outsider = 99u128;
        camp.permissions.set_rank(member, Rank::Friend);
        let camps = vec![camp];
        assert_eq!(colony_at(&camps, 1, [0, 64, 0]), Some((1, "Ashford".into())));
        assert_eq!(colony_at(&camps, member, [2, 64, 2]), Some((1, "Ashford".into())));
        assert_eq!(colony_at(&camps, outsider, [0, 64, 0]), None);
        assert_eq!(colony_at(&camps, 1, [500, 64, 500]), None);
    }

    #[test]
    fn selection_is_stored_per_player() {
        let mut store = SelectionState::default();
        let s1 = BuildSelection {
            camp: (1, "Ashford".into()),
            entry_id: "block:minecraft:oak_planks".into(),
            target: EntryTarget::Block { block: "minecraft:oak_planks".into(), item: "minecraft:oak_planks".into() },
        };
        let s2 = BuildSelection {
            camp: (1, "Ashford".into()),
            entry_id: "zone:stockpile".into(),
            target: EntryTarget::Zone(ZoneKind::Stockpile),
        };
        store.select(10, s1.clone());
        store.select(20, s2.clone());
        assert_eq!(store.get(10), Some(&s1));
        assert_eq!(store.get(20), Some(&s2));
        assert_eq!(store.take(10), Some(s1));
        assert_eq!(store.get(10), None);
        assert_eq!(store.get(20), Some(&s2));
    }
}
