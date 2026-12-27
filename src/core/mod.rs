//! The colony simulation, free of any engine type.
//!
//! Everything here is plain Rust: the camp, its colonists, zones, blueprints, the job board, stock
//! reservations and the dispatcher. The game is reached only through the [`World`] trait, which the
//! Sunrise adapter (`crate::engine`) implements and the unit tests mock. The engine API is expected to
//! change (a planned Sunrise API change), so nothing in this module may name a `mod_api` type.

pub mod abandon;
pub mod ai_counters;
#[cfg(test)]
mod abandon_tests;
pub mod animals;
pub mod backstories;
pub mod battery;
#[cfg(test)]
mod battery_tests;
pub mod mobs;
pub mod alchemy;
pub mod apparel;
pub mod armour_orders;
pub mod ballistics;
pub mod blueprint;
pub mod beauty;
pub mod bed_feeding;
pub mod bed_place;
pub mod bed_convert;
pub mod beds;
pub mod reach;
pub mod bionics;
pub mod body;
pub(crate) mod body_armour;
pub mod body_debug;
pub mod wound_debug;
pub mod body_look;
pub mod body_sheet;
mod body_spill;
pub mod hand_use;
pub mod hitboxes;
pub mod break_visual;
pub mod build_menu;
pub mod build_supply;
pub mod build_orders;
pub mod placement;
pub mod props;
pub mod areas;
pub mod building;
pub mod burns;
pub mod camp;
pub mod caravan;
pub mod caravan_battle;
pub mod caravan_gear;
pub mod caravan_rescue;
pub mod caravan_route;
pub mod caravan_trade;
pub mod caravan_travel;
pub mod attack_speed;
pub mod ground_stock;
pub mod loose_items;
// KIDNAP (begin)
pub mod births;
pub mod bills;
pub mod captive_quests;
pub mod captive_thoughts;
pub mod captivity;
pub mod kinship;
pub mod markers;
pub mod prison_camp;
pub mod ransom;
pub mod river_flood;
pub mod social_days;
pub mod social_events;
pub mod lava_flow;
pub mod rumour;
pub mod turned;
// KIDNAP (end)
pub mod carried;
pub mod claims;
pub mod colony_chests;
#[cfg(test)]
mod colony_chests_tests;
pub mod map;
pub mod mentor;
pub mod area_titles;
pub mod materials;
pub mod mine_ask;
pub mod mine_hazard;
pub mod mine_shaft;
pub mod mine_site;
pub mod quarry;
pub mod colonist_requests;
pub mod colony_needs;
#[cfg(test)]
mod colony_needs_tests;
pub mod colony_build;
pub mod colony_distance;
pub mod chores;
pub mod chronic;
pub mod idle_work;
pub mod loiter;
pub mod chronicle;
pub mod benefits;
pub mod construction;
pub mod corpses;
pub mod craft_orders;
pub mod furnace_orders;
pub mod craft_permission;
pub mod crawl;
pub mod endgame;
pub mod escape;
pub mod crops;
pub mod death_thoughts;
pub mod decor;
pub mod deteriorate;
pub mod diplomacy;
pub mod downed;
pub mod downed_fate;
pub mod easy_events;
pub mod bandit_camp;
pub mod war_machine;
pub mod hazards;
pub mod ruin_vaults;
pub mod siege_camp;
pub mod curse_stone;
pub mod sealed_crypt;
pub mod fortress;
pub mod event_log;
pub mod faction_demand;
pub mod faction_politics;
pub mod event_registry;
pub mod narrator_styles;
pub mod storyteller;
pub mod event_structures;
pub mod event_ground;
pub mod seasons;
pub mod evolution;
pub mod expansion;
pub mod exposure;
pub mod factions;
pub mod peace_talks;
pub mod quest_sites;
pub mod quests;
pub mod diet;
pub mod food;
pub mod goodwill;
pub mod recipes;
pub mod tutorial;
pub mod world_file;
pub mod fabrication;
// FILTH-FL1
pub mod filth;
pub mod filth_sources;
// REPAIR-RP1
pub mod damage;
pub mod damage_repair;
// FIRE-F5
pub mod fire_aftermath;
// FIRE-F1
pub mod fire;
// FIRE-F4
pub mod fire_fighting;
pub mod fire_materials;
pub mod fire_weather;
pub mod fishing;
pub mod fletching;
pub mod furniture;
pub mod gore;
pub mod goods;
pub mod armour_data;
pub mod garments;
pub mod hall;
pub mod health;
pub mod damage_types;
pub mod unarmed;
pub mod weapon_profiles;
#[cfg(test)]
mod health_tests;
pub mod disease_outbreak;
pub mod heart_attack;
pub mod hearth;
pub mod heating;
pub mod hostility;
pub mod draft;
pub mod bow_draw;
pub mod ranged;
pub mod self_tend;
pub mod shield;
mod shield_camp;
pub mod icebox;
pub mod infection;
pub mod infest;
pub mod inspirations;
pub mod jade_view;
pub mod jail;
pub mod journal;
pub mod dig_time;
pub mod jobs;
pub mod cable_orders;
pub mod live_wires;
pub mod lights;
pub mod line;
pub mod medical_policy;
pub mod loadout;
pub mod medicine_pack;
mod guest_care;
pub mod mind;
pub mod modules;
pub mod net_cells;
pub mod operations;
pub mod part_items;
pub mod legacy_bodies;
pub mod corpse_ops;
pub mod part_models;
pub mod part_spoil;
pub mod pack_food;
mod pack_gear;
pub mod passions;
pub mod pathing;
pub mod people;
pub mod perish;
pub mod permissions;
pub mod timing;
pub mod tonic_casks;
pub mod tonic_dependence;
pub mod tonic_policy;
pub mod tonics;
pub mod scheduler;
pub mod event_scope;
// DEF (#851)
pub mod cover;
pub mod defences;
pub mod mortars;
pub mod traps;
pub mod turrets;
#[cfg(test)]
mod scale_tests;
#[cfg(test)]
mod pause_tests;
pub mod poison;
pub mod power;
pub mod pvp;
pub mod pvp_battle;
pub mod power_machines;
pub mod work_spot;
pub mod workstation_rule;
pub mod zone_tool;
#[cfg(test)]
mod power_machines_tests;
#[cfg(test)]
mod power_tests;
pub mod rf_converter;
#[cfg(test)]
mod rf_converter_tests;
pub mod presence;
pub mod prison;
pub mod prison_break;
pub mod net_cable;
pub mod net_hub;
pub mod net_road;
pub mod net_stock;
pub mod ores;
pub mod quality_stack;
pub mod research_effects;
pub mod research_queue;
pub mod research_text;
pub mod research_tree;
pub mod preview;
pub mod build_contribution;
pub mod raid_ai;
pub mod raid_camp;
// RAIDS: R0 owns `raids`; the others are the later slices' (stubs until then).
pub mod defence;
pub mod kidnap;
pub mod raid_fate;
pub mod raider_body;
pub mod raid_fire;
// RAIDS-R4B
pub mod raid_fire_units;
pub mod raid_move;
pub mod raid_pods;
pub mod raid_run;
pub mod raid_sappers;
pub mod raid_ships;
pub mod raid_siege;
pub mod raid_tactics;
pub mod raiders;
pub mod raids;
pub mod recreation;
pub mod revival;
pub mod room_info;
pub mod room_mood;
pub mod roads;
pub mod roof_collapse;
pub mod rooms;
pub mod rules;
pub mod schedule;
pub mod screens;
pub mod sculpture;
pub mod sculpture_materials;
pub mod site;
pub mod silver;
pub mod sites;
pub mod stack_limits;
pub mod station_contention;
pub mod stock;
pub mod task_queue;
mod trip_load;
pub mod surgery;
pub mod tailoring;
pub mod taint;
pub mod arcana_orders;
pub mod smith_orders;
pub mod loom_orders;
pub mod temperature;
pub mod thoughts;
pub mod traits;
pub mod ui;
// VILLAGES-V1 / V2
pub mod infected;
pub mod strays;
pub mod vehicle;
pub mod village_convert;
pub mod village_rules;
pub mod wardrobe;
pub mod shield_belt;
pub mod utility_gear;
pub mod wealth;
pub mod wood_permission;
pub mod work;
pub mod work_orders_ui;

#[cfg(test)]
mod colony_distance_tests;
#[cfg(test)]
mod map_tests;
#[cfg(test)]
mod garments_tests;
#[cfg(test)]
mod block_sounds_tests;
#[cfg(test)]
mod body_tests;
#[cfg(test)]
mod jail_tests;
#[cfg(test)]
mod lang_tests;
#[cfg(test)]
mod modules_tests;
#[cfg(test)]
mod ores_tests;
#[cfg(test)]
mod permissions_tests;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
#[path = "tests/events_framework_tests.rs"]
mod events_framework_tests;
#[cfg(test)]
#[path = "tests/peace_talks_tests.rs"]
mod peace_talks_tests;
#[cfg(test)]
#[path = "tests/river_flood_tests.rs"]
mod river_flood_tests;
#[cfg(test)]
#[path = "tests/social_days_tests.rs"]
mod social_days_tests;
#[cfg(test)]
#[path = "tests/lava_flow_tests.rs"]
mod lava_flow_tests;
#[cfg(test)]
#[path = "tests/cable_safety_tests.rs"]
mod cable_safety_tests;
#[cfg(test)]
#[path = "tests/power_tab_tests.rs"]
mod power_tab_tests;
#[cfg(test)]
pub(crate) mod tests;

pub use line::{Arg, Line};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A block position.
pub type Pos = [i32; 3];
/// An entity position.
pub type Vec3 = [f64; 3];

/// A colonist's identity inside the camp. Stable across saves; the entity UUID is kept beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ColonistId(pub u32);

/// The work columns of the roster grid, in the proposal's order. One per profession.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Work {
    Build,
    Farm,
    Mine,
    Haul,
    Smith,
    Cook,
    Guard,
    Doctor,
    Lumber,
    Research,
    Ranch,
    Operate,
    // The colony sim's work types Foundry lacked (appended so older saves keep their columns).
    Firefight,
    Hunt,
    Clean,
    Tailor,
    Craft,
    Art,
    // RC1: the prison's warden (feeds and talks down prisoners).
    Warden,
    // H1: the fisherman's catch.
    Fish,
    Electrician,
}

/// How many work columns there are.
pub const WORKS: usize = 21;

impl Work {
    pub const ALL: [Work; WORKS] = [
        Work::Build,
        Work::Farm,
        Work::Mine,
        Work::Haul,
        Work::Smith,
        Work::Cook,
        Work::Guard,
        Work::Doctor,
        Work::Lumber,
        Work::Research,
        Work::Ranch,
        Work::Operate,
        Work::Firefight,
        Work::Hunt,
        Work::Clean,
        Work::Tailor,
        Work::Craft,
        Work::Art,
        Work::Warden,
        Work::Fish,
        Work::Electrician,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Work::Build => "build",
            Work::Farm => "farm",
            Work::Mine => "mine",
            Work::Haul => "haul",
            Work::Smith => "smith",
            Work::Cook => "cook",
            Work::Guard => "guard",
            Work::Doctor => "doctor",
            Work::Lumber => "lumber",
            Work::Research => "research",
            Work::Ranch => "ranch",
            Work::Operate => "operate",
            Work::Firefight => "firefight",
            Work::Hunt => "hunt",
            Work::Clean => "clean",
            Work::Tailor => "tailor",
            Work::Craft => "craft",
            Work::Art => "art",
            Work::Warden => "warden",
            Work::Fish => "fish",
            Work::Electrician => "electrician",
        }
    }

    /// The roster grid's column letters.
    pub fn letter(self) -> &'static str {
        match self {
            Work::Build => "B",
            Work::Farm => "F",
            Work::Mine => "M",
            Work::Haul => "H",
            Work::Smith => "S",
            Work::Cook => "Co",
            Work::Guard => "G",
            Work::Doctor => "D",
            Work::Lumber => "L",
            Work::Research => "R",
            Work::Ranch => "Ra",
            Work::Operate => "O",
            Work::Firefight => "Fi",
            Work::Hunt => "Hu",
            Work::Clean => "Cl",
            Work::Tailor => "T",
            Work::Craft => "Cr",
            Work::Art => "A",
            Work::Warden => "Wa",
            Work::Fish => "Fs",
            Work::Electrician => "El",
        }
    }

    /// The profession's title, for the roster and hiring.
    pub fn title(self) -> &'static str {
        match self {
            Work::Build => "Builder",
            Work::Farm => "Farmer",
            Work::Mine => "Miner",
            Work::Haul => "Hauler",
            Work::Smith => "Smith",
            Work::Cook => "Cook",
            Work::Guard => "Guard",
            Work::Doctor => "Doctor",
            Work::Lumber => "Lumberjack",
            Work::Research => "Researcher",
            Work::Ranch => "Rancher",
            Work::Operate => "Machine Operator",
            Work::Firefight => "Firefighter",
            Work::Hunt => "Hunter",
            Work::Clean => "Cleaner",
            Work::Tailor => "Tailor",
            Work::Craft => "Crafter",
            Work::Art => "Artist",
            Work::Warden => "Warden",
            Work::Fish => "Fisher",
            Work::Electrician => "Electrician",
        }
    }

    /// The profession's title as a translatable line (English: [`Work::title`]).
    pub fn title_line(self) -> Line {
        let key = match self {
            Work::Build => "work.foundry_settlements.build",
            Work::Farm => "work.foundry_settlements.farm",
            Work::Mine => "work.foundry_settlements.mine",
            Work::Haul => "work.foundry_settlements.haul",
            Work::Smith => "work.foundry_settlements.smith",
            Work::Cook => "work.foundry_settlements.cook",
            Work::Guard => "work.foundry_settlements.guard",
            Work::Doctor => "work.foundry_settlements.doctor",
            Work::Lumber => "work.foundry_settlements.lumber",
            Work::Research => "work.foundry_settlements.research",
            Work::Ranch => "work.foundry_settlements.ranch",
            Work::Operate => "work.foundry_settlements.operate",
            Work::Firefight => "work.foundry_settlements.firefight",
            Work::Hunt => "work.foundry_settlements.hunt",
            Work::Clean => "work.foundry_settlements.clean",
            Work::Tailor => "work.foundry_settlements.tailor",
            Work::Craft => "work.foundry_settlements.craft",
            Work::Art => "work.foundry_settlements.art",
            Work::Warden => "work.foundry_settlements.warden",
            Work::Fish => "work.foundry_settlements.fish",
            Work::Electrician => "work.foundry_settlements.electrician",
        };
        Line::new(key, self.title())
    }

    pub fn parse(s: &str) -> Option<Work> {
        let s = s.to_ascii_lowercase();
        Work::ALL.into_iter().find(|w| w.name() == s || w.title().eq_ignore_ascii_case(&s)).or(match s.as_str() {
            "medicine" | "medical" => Some(Work::Doctor),
            "crafting" => Some(Work::Craft),
            "firefighting" | "fire" => Some(Work::Firefight),
            "hunting" => Some(Work::Hunt),
            "cleaning" => Some(Work::Clean),
            "tailoring" => Some(Work::Tailor),
            "artistic" => Some(Work::Art),
            "prison" | "jailer" | "wardening" => Some(Work::Warden),
            "fishing" | "fisherman" | "fisher" => Some(Work::Fish),
            "electric" | "power" | "wiring" => Some(Work::Electrician),
            "lumberjack" | "wood" => Some(Work::Lumber),
            "operator" | "machines" => Some(Work::Operate),
            _ => None,
        })
    }

    /// The building its hut is: the blueprint files' name (`<style>/<building><level>.json`). The
    /// warden's hut is the prison.
    pub fn building(self) -> &'static str {
        match self {
            Work::Warden => "prison",
            w => w.name(),
        }
    }

    pub const fn has_hut(self) -> bool {
        !matches!(self, Work::Electrician)
    }

    /// The tool kind a job of this work needs in hand, if any (checked per job; see `jobs::JobKey::tool`).
    pub fn tool(self) -> Option<ToolKind> {
        match self {
            Work::Mine => Some(ToolKind::Pickaxe),
            Work::Lumber => Some(ToolKind::Axe),
            _ => None,
        }
    }
}

/// A colonist's priority for each work type: 1 (highest) through 4, or off. Saved as a list so a save
/// with fewer columns (older) still loads, with the new columns at the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<u8>", into = "Vec<u8>")]
pub struct Priorities(pub [u8; WORKS]);

impl Default for Priorities {
    fn default() -> Self {
        Priorities::starting()
    }
}

impl From<Vec<u8>> for Priorities {
    fn from(v: Vec<u8>) -> Self {
        let mut p = Priorities::starting();
        for (i, x) in v.into_iter().take(WORKS).enumerate() {
            p.0[i] = x.min(4);
        }
        p
    }
}

impl From<Priorities> for Vec<u8> {
    fn from(p: Priorities) -> Self {
        p.0.to_vec()
    }
}

impl Priorities {
    /// The camp's starting grid: everyday work at 3; guarding and machine work are opted into (0 = off).
    pub fn starting() -> Self {
        let mut p = [3; WORKS];
        p[Work::Guard.index()] = 0;
        p[Work::Operate.index()] = 0;
        // Hunting kills wild animals: opted into, like guarding.
        p[Work::Hunt.index()] = 0;
        // Guarding prisoners is opted into too (RC1).
        p[Work::Warden.index()] = 0;
        // Firefighting comes first, as in the colony sim.
        p[Work::Firefight.index()] = 1;
        Priorities(p)
    }

    /// `None` when the colonist does not take this work.
    pub fn get(&self, w: Work) -> Option<u8> {
        match self.0[w.index()] {
            0 => None,
            p => Some(p),
        }
    }

    /// Sets a priority. `p` is 1..=4, or 0 for off; anything else is refused.
    pub fn set(&mut self, w: Work, p: u8) -> bool {
        if p > 4 {
            return false;
        }
        self.0[w.index()] = p;
        true
    }
}

/// Tool kinds jobs ask for. Any item whose id ends in the kind's suffix counts (vanilla and mod tools).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ToolKind {
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
    Shears,
    Sword,
    /// A fishing rod (F57: the fisher needs one).
    Rod,
}

impl ToolKind {
    pub const ALL: [ToolKind; 7] = [Self::Pickaxe, Self::Axe, Self::Shovel, Self::Hoe, Self::Shears, Self::Sword, Self::Rod];

    pub fn suffix(self) -> &'static str {
        match self {
            ToolKind::Pickaxe => "_pickaxe",
            ToolKind::Axe => "_axe",
            ToolKind::Shovel => "_shovel",
            ToolKind::Hoe => "_hoe",
            ToolKind::Shears => "shears",
            ToolKind::Sword => "_sword",
            ToolKind::Rod => "fishing_rod",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ToolKind::Pickaxe => "pickaxe",
            ToolKind::Axe => "axe",
            ToolKind::Shovel => "shovel",
            ToolKind::Hoe => "hoe",
            ToolKind::Shears => "shears",
            ToolKind::Sword => "sword",
            ToolKind::Rod => "fishing rod",
        }
    }

    pub fn matches(self, item: &str) -> bool {
        let path = short(item);
        match self {
            // "_axe" must not match "_pickaxe".
            ToolKind::Axe => path.ends_with("_axe") && !path.ends_with("_pickaxe"),
            ToolKind::Rod => path == "fishing_rod",
            k => path.ends_with(k.suffix()),
        }
    }
}

/// Material rank of a tool, weapon or armour piece: better gear first (vanilla tiers; unknown = 1).
pub fn gear_rank(item: &str) -> u32 {
    let path = short(item);
    for (prefix, rank) in [
        ("netherite_", 7),
        ("diamond_", 6),
        ("turtle_", 4),
        ("iron_", 4),
        ("chainmail_", 3),
        ("golden_", 2),
        ("stone_", 2),
        ("copper_", 3),
        ("leather_", 1),
        ("wooden_", 1),
    ] {
        if path.starts_with(prefix) {
            return rank;
        }
    }
    1
}

/// Equipment slots a colonist fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Slot {
    Head,
    Chest,
    Legs,
    Feet,
    MainHand,
    OffHand,
}

impl Slot {
    pub const ARMOUR: [Slot; 4] = [Slot::Head, Slot::Chest, Slot::Legs, Slot::Feet];

    /// The armour slot an item goes in, by its vanilla naming (helmets, chestplates, leggings, boots,
    /// turtle shell, elytra excluded: it isn't armour). Mod armour named the same way counts too.
    pub fn of_armour(item: &str) -> Option<Slot> {
        let path = short(item);
        if path.ends_with("_helmet") || path == "turtle_helmet" {
            Some(Slot::Head)
        } else if path.ends_with("_chestplate") {
            Some(Slot::Chest)
        } else if path.ends_with("_leggings") {
            Some(Slot::Legs)
        } else if path.ends_with("_boots") {
            Some(Slot::Feet)
        } else {
            ARMOUR_SLOTS.lock().ok().and_then(|m| m.get(item).copied())
        }
    }

    /// The slot a player may put `item` on by hand: armour, and the game's other wearables.
    pub fn of_worn(item: &str) -> Option<Slot> {
        Slot::of_armour(item).or_else(|| Slot::of_curio(item))
    }

    /// The game's wearables that are not armour. Colonists never take one from stock, and keep on
    /// one a player put on them.
    pub fn of_curio(item: &str) -> Option<Slot> {
        match item.strip_prefix("minecraft:")? {
            "carved_pumpkin" | "player_head" | "zombie_head" | "creeper_head" | "skeleton_skull" | "wither_skeleton_skull" | "dragon_head" | "piglin_head" => Some(Slot::Head),
            "elytra" => Some(Slot::Chest),
            _ => None,
        }
    }

    /// Records the armour slot of an item named otherwise (a mod's armour, by its `equippable`
    /// component, as the adapter reads it), so colonists wear it too. The game's own armour is all
    /// known by name; its other wearables (pumpkins, heads, the elytra) stay goods in stock.
    pub fn learn_armour(item: &str, slot: Slot) {
        if item.starts_with("minecraft:") || !item.contains(':') {
            return;
        }
        if let Ok(mut m) = ARMOUR_SLOTS.lock() {
            m.insert(item.to_owned(), slot);
        }
    }
}

/// Armour slots learnt from items' components, by item id.
static ARMOUR_SLOTS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, Slot>>> =
    std::sync::LazyLock::new(Default::default);

/// A colonist's motion state, as far as the game tells it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    pub fall_distance: f64,
    pub on_ground: bool,
    pub climbing: bool,
    pub in_water: bool,
}

/// One blow a colonist took, as the engine reports it (BP1).
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// Damage before armour.
    pub raw: f32,
    /// Vanilla damage after armour: what the entity would lose.
    pub fin: f32,
    /// The vanilla damage type id (`minecraft:mob_attack`).
    pub source: String,
    /// The attacker's main-hand item id, if any.
    pub weapon: Option<String>,
    /// The attacker's entity type id, if known (animal bites).
    pub attacker: Option<String>,
    /// Exact body part resolved by hit-scan (melee aim ray or arrow impact); `None` falls back to coverage roll.
    pub part: Option<(body::Kind, body::Side)>,
    pub ray: Option<hitboxes::HitRay>,
    /// An NPC attacker's aim skill (1..=10); it picks the part when no contact point did.
    pub aim: Option<u32>,
    /// Where the attacker stood when the blow landed, if it was known (#529: which side a shield guards).
    pub from: Option<Vec3>,
    /// The attacker's top against the victim's height (1.0: level and the same size), if known.
    pub height: Option<f32>,
    /// The damage type rolled when the strike was captured; None: the source and weapon tell it.
    pub struck_as: Option<String>,
}

/// A living thing near the camp, as the camp sees it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Creature {
    /// The adapter's handle for it (stable for this tick only).
    pub handle: u64,
    /// Entity type id.
    pub kind: String,
    pub pos: Vec3,
    /// Hostile to colonists (monsters).
    pub hostile: bool,
    /// An adult animal that can breed now.
    pub can_breed: bool,
    /// A sheep with wool.
    pub woolly: bool,
    // ANIMALS: from the live flag table.
    pub tamed: bool,
    pub downed: bool,
    pub corpse: bool,
    pub baby: bool,
    pub owner: Option<animals::Owner>,
    pub calm: bool,
    pub mad: bool,
    pub carrying_loot: bool,
    /// Whom a piglin is going for.
    pub prey: Option<mobs::piglins::Prey>,
}

impl Creature {
    /// Threat: not downed, not corpse, not tamed, and mad, carrying stolen loot, or hostile and not calm.
    pub fn is_threat(&self) -> bool {
        !self.downed && !self.corpse && !self.tamed && (self.mad || self.carrying_loot || (self.hostile && !self.calm))
    }
}

/// An item lying on the ground near the camp.
#[derive(Clone, Debug, PartialEq)]
pub struct Loose {
    pub handle: u64,
    pub item: String,
    pub count: u32,
    pub pos: Vec3,
}

/// One recipe the smith or an operator can run at a station: inputs by id and count, one output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    pub inputs: Vec<(String, u32)>,
    pub output: String,
    pub count: u32,
    #[serde(default)]
    pub execution: Option<RecipeExecution>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RecipeExecution {
    Crafting(CraftingRecipe),
    Stonecutting(StonecutterRecipe),
    Looming(LoomRecipe),
    Brewing(BrewRecipe),
    Enchanting(EnchantRecipe),
    Smithing(SmithRecipe),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmithRecipe {
    pub upgrade: bool,
    #[serde(default)]
    pub station: Option<Pos>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrewRecipe {
    pub potion: String,
    pub fuel: bool,
    #[serde(default)]
    pub station: Option<Pos>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnchantRecipe {
    pub tier: u8,
    #[serde(default)]
    pub station: Option<Pos>,
}

/// One loom step: a banner and a dye (and the pattern item, which stays) become the banner with one more layer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoomRecipe {
    pub pattern: String,
    pub color: String,
    #[serde(default)]
    pub pattern_item: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<LoomLayer>,
    #[serde(default)]
    pub station: Option<Pos>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LoomLayer {
    pub pattern: String,
    pub color: String,
    #[serde(default)]
    pub pattern_item: Option<String>,
}

impl LoomRecipe {
    /// Every layer of the step, bottom first, as (pattern, colour, pattern item).
    pub fn layers(&self) -> impl Iterator<Item = (&str, &str, Option<&str>)> {
        std::iter::once((self.pattern.as_str(), self.color.as_str(), self.pattern_item.as_deref()))
            .chain(self.more.iter().map(|l| (l.pattern.as_str(), l.color.as_str(), l.pattern_item.as_deref())))
    }

    /// The pattern items the step needs and gives back, each once.
    pub fn kept_items(&self) -> std::collections::BTreeSet<&str> {
        self.layers().filter_map(|(_, _, item)| item).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StonecutterRecipe {
    pub id: String,
    pub input: String,
    #[serde(default)]
    pub station: Option<Pos>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CraftingRecipe {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub slots: Vec<Option<String>>,
}

/// Item counts by item id. Stacks themselves (with their components) stay in real inventories; the
/// camp only counts.
pub type Counts = BTreeMap<String, u32>;

/// The cell a decal spilled at `at` lands on: `at` itself, then its four sides, then the corners, the
/// first that is open air over a block that is neither a hazard nor another decal. `None` when every
/// one is taken or unloaded.
pub fn spill_cell(w: &dyn World, at: Pos) -> Option<Pos> {
    const NEAR: [[i32; 2]; 9] = [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [1, -1], [-1, 1], [-1, -1]];
    NEAR.iter().map(|d| [at[0] + d[0], at[1], at[2] + d[1]]).find(|c| {
        w.block(*c) == BlockView::Air
            && match w.block([c[0], c[1] - 1, c[2]]) {
                BlockView::Block { id, .. } => !hazard(&id) && !beauty::is_filth_block(&id) && id != corpses::BLOCK,
                _ => false,
            }
    })
}

/// Whether a block's shape follows its neighbours: fences, gates, walls, panes and bars.
pub fn joins_neighbours(block: &str) -> bool {
    ["_fence", "_fence_gate", "_wall", "_pane", "_bars"].iter().any(|s| block.ends_with(s))
}

/// Whether the camp reads a block as open air: air and what a placement replaces (grass, water). Not the
/// hazards (lava and fire are replaceable, but no place to stand), nor the filth decals, which are
/// replaceable but there to be seen and cleaned.
pub fn reads_as_air(id: &str, air: bool, replaceable: bool) -> bool {
    !hazard(id) && !beauty::is_filth_block(id) && id != corpses::BLOCK && (air || replaceable)
}

/// Blocks that hurt whoever stands in or on them: colonists never stand there or dig toward them.
pub fn hazard(id: &str) -> bool {
    matches!(
        short(id),
        "lava" | "event_lava" | "fire" | "soul_fire" | "magma_block" | "campfire" | "soul_campfire" | "cactus" | "sweet_berry_bush" | "wither_rose" | "powder_snow" | "pointed_dripstone"
    )
}

/// What a block looks like to the camp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockView {
    /// The chunk is not loaded: nothing may be decided about it.
    Unloaded,
    /// Air or another replaceable block.
    Air,
    /// A block, by id. `mature` is set for a crop at its last age.
    Block { id: String, mature: bool },
}

impl BlockView {
    pub fn id(&self) -> Option<&str> {
        match self {
            BlockView::Block { id, .. } => Some(id),
            _ => None,
        }
    }
}

/// The side of a block an inventory transfer goes through (vanilla furnace faces matter).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Face {
    Up,
    Down,
    Side,
}

/// Why a colonist can't do something. Shown to the player as is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    NoPath,
    NoTool(String),
    WaitingFor(String),
    NoStorageSpace,
    Protected,
    Unloaded,
    NoStation,
    /// A powered machine got no energy.
    NoPower,
    /// No side of the bench is free and reachable.
    NoBenchRoom,
    /// The cell in front of the station, where a colonist works it, is blocked.
    WorkSpotBlocked,
    NoBed,
    NoFood,
    Refused(String),
    /// A natural part an Install bill needs is nowhere: no part block, ice box cell or hand has it.
    MissingPart(String),
    /// Every part of that kind in reach is too rotten to fit.
    PartRotten(String),
    NeedsTwoGuards,
    GuardsNoWeapons,
    NoPathToHive,
    InsectsInRock,
    HiveNearby,
    /// The gateway on the way holds too few gates for this animal's width.
    GateTooNarrow(String),
    OutsideArea,
}

impl Reason {
    /// The reason as a translatable line.
    pub fn line(&self) -> Line {
        match self {
            Reason::GateTooNarrow(kind) => Line::new("status.foundry_settlements.gate_too_narrow", "The gate is too narrow for the %s").with(Arg::entity(kind.clone())),
            Reason::NoPath => Line::new("status.foundry_settlements.no_path", "No Path"),
            Reason::NoTool(t) => Line::new("status.foundry_settlements.no_tool", "No Tool (%s)").with(short(t)),
            Reason::WaitingFor(i) => Line::new("status.foundry_settlements.waiting_for", "Waiting for %s").with(Arg::item(i)),
            Reason::NoStorageSpace => Line::new("status.foundry_settlements.no_storage_space", "No Storage Space"),
            Reason::Protected => Line::new("status.foundry_settlements.protected", "Protected"),
            Reason::Unloaded => Line::new("status.foundry_settlements.site_unloaded", "Site Unloaded"),
            Reason::NoStation => Line::new("status.foundry_settlements.no_station", "No Station"),
            Reason::NoPower => Line::new("status.foundry_settlements.no_power", "No power"),
            Reason::NoBenchRoom => Line::new("status.foundry_settlements.no_bench_room", "No room to work at the bench"),
            Reason::WorkSpotBlocked => Line::new("status.foundry_settlements.work_spot_blocked", "Work spot blocked"),
            Reason::NoBed => Line::new("status.foundry_settlements.no_bed", "No Bed"),
            Reason::NoFood => Line::new("status.foundry_settlements.no_food", "No Food"),
            Reason::MissingPart(i) => Line::new("status.foundry_settlements.missing_part", "Missing part: %s").with(Arg::item(i)),
            Reason::PartRotten(i) => Line::new("status.foundry_settlements.part_rotten", "Part rotten: %s").with(Arg::item(i)),
            Reason::NeedsTwoGuards => Line::new("status.foundry_settlements.needs_two_guards", "Needs 2 guards"),
            Reason::GuardsNoWeapons => Line::new("status.foundry_settlements.guards_no_weapons", "Guards have no weapons"),
            Reason::NoPathToHive => Line::new("status.foundry_settlements.no_path_to_hive", "No path to the hive"),
            Reason::InsectsInRock => Line::new("status.foundry_settlements.insects_in_rock", "Insects in the rock"),
            Reason::HiveNearby => Line::new("status.foundry_settlements.hive_nearby", "Keeping away from the hive"),
            Reason::OutsideArea => Line::new("status.foundry_settlements.outside_area", "Outside its allowed area"),
            Reason::Refused(why) => mobs::cure::refusal_line(why)
                .unwrap_or_else(|| Line::new("status.foundry_settlements.refused", "Refused: %s").with(refusal(why))),
        }
    }
}

/// The known refusal reasons as translatable lines; anything else (engine debug text) stays as is.
fn refusal(why: &str) -> Line {
    let key = match why {
        "already ordered" => "status.foundry_settlements.why_already_ordered",
        "attacks unsupported" => "status.foundry_settlements.why_attacks_unsupported",
        "bare" => "status.foundry_settlements.why_bare",
        "can't wear that" => "status.foundry_settlements.why_cant_wear",
        "cannot be broken" => "status.foundry_settlements.why_cannot_break",
        "consuming unsupported" => "status.foundry_settlements.why_consuming_unsupported",
        "couldn't heal" => "status.foundry_settlements.why_couldnt_heal",
        "crafting unsupported" => "status.foundry_settlements.why_crafting_unsupported",
        "equipment unsupported" => "status.foundry_settlements.why_equipment_unsupported",
        "gone" => "status.foundry_settlements.why_gone",
        "medicine policy forbids surgery" => "status.foundry_settlements.why_medicine_policy",
        "interactions unsupported" => "status.foundry_settlements.why_interactions_unsupported",
        "no cable may go there" => "status.foundry_settlements.why_no_cable",
        "no crew hands" => "status.foundry_settlements.why_no_crew_hands",
        "no known tool" => "status.foundry_settlements.why_no_known_tool",
        "no machine" => "status.foundry_settlements.why_no_machine",
        "no patient" => "status.foundry_settlements.why_no_patient",
        "no sheep" => "status.foundry_settlements.why_no_sheep",
        "not a fight" => "status.foundry_settlements.why_not_a_fight",
        "not a seed" => "status.foundry_settlements.why_not_a_seed",
        "not authorized" => "status.foundry_settlements.why_not_authorized",
        "not now" => "status.foundry_settlements.why_not_now",
        "not ripe" => "status.foundry_settlements.why_not_ripe",
        "not tillable" => "status.foundry_settlements.why_not_tillable",
        "nothing placed" => "status.foundry_settlements.why_nothing_placed",
        "nothing there" => "status.foundry_settlements.why_nothing_there",
        "nothing to load" => "status.foundry_settlements.why_nothing_to_load",
        "nothing to build against" => "status.foundry_settlements.why_nothing_to_build_against",
        "occupied" => "status.foundry_settlements.why_occupied",
        "order withdrawn" => "status.foundry_settlements.why_order_withdrawn",
        "part of the colony" => "status.foundry_settlements.why_part_of_colony",
        "patrolled" => "status.foundry_settlements.why_patrolled",
        "pickup unsupported" => "status.foundry_settlements.why_pickup_unsupported",
        "research needed" => "status.foundry_settlements.why_research_needed",
        "restricted" => "status.foundry_settlements.why_restricted",
        "standing there" => "status.foundry_settlements.why_standing_there",
        "target changed" => "status.foundry_settlements.why_target_changed",
        "too many orders" => "status.foundry_settlements.why_too_many_orders",
        "treatment unsupported" => "status.foundry_settlements.why_treatment_unsupported",
        "unknown job" => "status.foundry_settlements.why_unknown_job",
        "unknown output" => "status.foundry_settlements.why_unknown_output",
        _ => return Line::lit(why),
    };
    Line::new(key, why)
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.line().to_english())
    }
}

/// An item id without its namespace, for messages.
pub fn short(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, p)| p)
}

/// The game, as the camp sees it. Reads are cheap; actions run the game's own rules and say what
/// actually happened. Implemented by `crate::engine` and by the tests' mock.
pub trait World {
    fn material_data(&self) -> std::sync::Arc<materials::MaterialData> { std::sync::Arc::new(materials::MaterialData::default()) }
    fn set_traversal(&mut self, _c: ColonistId, _traversal: pathing::Traversal) {}
    /// Whether the colonist may slow to a crouch beside a drop; see `camp::may_crouch`.
    fn set_careful(&mut self, _c: ColonistId, _careful: bool) {}
    /// The cells the colonist's walks stay in while a way inside them exists.
    fn set_bounds(&mut self, _c: ColonistId, _cells: Option<std::sync::Arc<areas::Cells>>) {}
    /// What the colonist's walk may cross: water, climbable blocks.
    fn traversal(&self, _c: ColonistId) -> pathing::Traversal { pathing::Traversal::default() }
    /// Atomically consume the doctor's serum and restore the corpse using the player revival policy; failure must change nothing.
    fn revive_doctor(&mut self, _camp: &mut camp::Camp, _doctor: ColonistId, _corpse: u32, _pos: Pos, _now: u64) -> Result<(), Reason> {
        Err(Reason::Refused("revival backend unavailable".into()))
    }
    /// Game time in ticks.
    fn time(&self) -> u64;
    /// Loaded generator positions in the claim around `heart`.
    fn battery_swap_candidates(&self, _center: Pos, _radius: i32) -> Vec<jobs::BatterySwap> {
        Vec::new()
    }
    fn battery_swap_pickup(&mut self, _courier: u128, _swap: &jobs::BatterySwap) -> Result<(), Reason> {
        Err(Reason::Refused("battery swap unavailable".into()))
    }
    fn battery_swap(&mut self, _courier: u128, _swap: &jobs::BatterySwap) -> Result<(), Reason> {
        Err(Reason::Refused("battery swap unavailable".into()))
    }
    fn battery_swap_return(&mut self, _courier: u128, _swap: &jobs::BatterySwap) -> Result<(), Reason> {
        Err(Reason::Refused("battery swap unavailable".into()))
    }
    fn service_converter(&mut self, _pos: Pos) -> Result<(), Reason> {
        Err(Reason::Refused("converter repair unavailable".into()))
    }
    fn raid_generators(&self, _heart: Pos, _radius: i32) -> Vec<Pos> { Vec::new() }
    /// Whether colonists should be asleep.
    fn is_night(&self) -> bool;
    /// The climate at `p` (biome temperature, rain, time of day...), None where unknown.
    fn climate_at(&self, _p: Pos) -> Option<temperature::Climate> {
        None
    }
    /// Whether the biome at `p` is `selector` (an id, or a `#` tag); None where unknown.
    fn biome_is(&self, _p: Pos, _selector: &str) -> Option<bool> {
        None
    }
    /// An event letter's sound for `players`.
    fn event_letter_sound(&mut self, _players: &[u128], _sound: &str) {}
    /// Whether the open sky is above `p` (None where unknown).
    fn sky_over(&self, _p: Pos) -> Option<bool> {
        None
    }
    /// The light at `p` as the game reads it (`getMaxLocalRawBrightness`: the brighter of block light
    /// and sky light less the sky darkening), 0..=15; `None` where unknown (unloaded, mock).
    fn light_level(&self, _p: Pos) -> Option<u8> {
        None
    }
    /// Where the colonist's entity is; `None` when it isn't loaded.
    fn colonist_pos(&self, c: ColonistId) -> Option<Vec3>;
    /// Whether the loaded colonist is currently seated on another entity.
    fn colonist_is_passenger(&self, _c: ColonistId) -> bool { false }
    /// A current reserved horse approach has a validated route and recent progress.
    fn progressing_horse_approach(&self, _c: ColonistId, _goal: Pos) -> bool { false }
    /// Steer the colonist's own navigation toward `target` (it opens doors itself).
    fn walk_to(&mut self, c: ColonistId, target: Pos, speed: f64);
    /// Walk straight at a point, which may lie between blocks; for the last few blocks of open floor.
    fn step_to(&mut self, c: ColonistId, at: Vec3) {
        self.walk_to(c, camp::block_of(at), camp::SPEED);
    }
    /// Moves an animal straight at a point, where its own path finder finds no way.
    fn step_animal(&mut self, animal: u64, at: Vec3) {
        self.walk_animal(animal, camp::block_of(at));
    }
    /// Walk urgently, using the entity's sprint state where available.
    fn sprint_to(&mut self, c: ColonistId, target: Pos, speed: f64) {
        self.walk_to(c, target, speed);
    }
    /// Release the colonist's steering.
    fn stop(&mut self, c: ColonistId);
    /// When the colonist last gained new ground along its own path; `None` while it has none.
    fn walk_progress(&self, _c: ColonistId) -> Option<u64> {
        None
    }
    /// Consume a request to try the ordinary stuck-colonist recovery.
    fn take_stuck_recovery_request(&mut self, _c: ColonistId) -> bool {
        false
    }
    /// Searches the colonist's path again.
    fn repath(&mut self, _c: ColonistId) {}
    /// The last cell of the colonist's own path, when that path reaches its goal.
    fn path_end(&self, _c: ColonistId) -> Option<Vec3> {
        None
    }
    fn block(&self, p: Pos) -> BlockView;
    /// Canonical block state at a loaded position, or None when unavailable.
    fn block_state(&self, _p: Pos) -> Option<String> { None }
    /// Whether block `id` is in the block tag `tag`.
    fn block_tagged(&self, _block: &str, _tag: &str) -> bool { false }
    /// Whether block `id` drops nothing without a correct tool.
    fn requires_correct_tool(&self, _block: &str) -> bool { false }
    /// Whether the game's tool rules let a plain `item` get drops from `block`; None where the host can't ask.
    fn tool_harvests(&self, _item: &str, _block: &str) -> Option<bool> { None }
    /// The block at `p` as a walker meets it (collision shape, doors, ladders); `None` when only the id is known.
    fn walk_cell(&self, _p: Pos) -> Option<pathing::Cell> { None }
    /// Sets the corpse marker [`corpses::BLOCK`] on a free floor cell at or next to `pos`
    /// ([`spill_cell`]: air above a block, never over another block, so nothing is overwritten).
    /// `Refused` for any other block or when no cell is free.
    fn spill(&mut self, _pos: Pos, _block: &str) -> Result<(), Reason> {
        Err(Reason::Refused("no decals here".into()))
    }
    // ---- FILTH-FL1
    /// The filth lying at `p` (an old decal counts, one level thick).
    fn filth_at(&self, p: Pos) -> Option<(filth::Kind, u8)> {
        self.block(p).id().and_then(filth::Kind::of_block).map(|k| (k, 1))
    }
    /// Sets the filth block at `p` (over air or filth), or removes the filth there (`None`).
    fn set_filth(&mut self, _p: Pos, _filth: Option<(filth::Kind, u8)>) -> Result<(), Reason> {
        Err(Reason::Refused("no filth here".into()))
    }
    /// Whether `p` is air itself, not a plant, water or other replaceable the camp reads as air.
    fn plain_air(&self, p: Pos) -> bool {
        self.block(p) == BlockView::Air
    }
    /// Whether the block at `p` has a full top face to carry a decal.
    fn sturdy_top(&self, _p: Pos) -> bool {
        true
    }
    // ---- end FILTH-FL1
    /// Removes the block at `pos` when it is `id` (a corpse block lifted or gone); `Err` when it is not
    /// there or the world cannot.
    fn clear_block(&mut self, _pos: Pos, _id: &str) -> Result<(), Reason> {
        Err(Reason::Refused("clearing unsupported".into()))
    }
    /// Whether `spill_gear` can work now: the game refuses it inside a host transaction, which the camp step is.
    fn can_drop(&self) -> bool {
        true
    }
    /// Drops a body's garments and the stacks under `key` at `at`; on `Err` what did not land stays (`Unloaded`: all of it).
    fn spill_gear(&mut self, _key: u128, _at: Pos, _apparel: &mut Vec<garments::Garment>, _gear: &[corpses::Gear]) -> Result<corpses::Spilled, Reason> {
        Err(Reason::Refused("dropping unsupported".into()))
    }
    /// The particles and chime of a revival at `pos`.
    fn revival_burst(&mut self, _pos: Pos) {}
    /// Sets a named gravestone at `pos` facing `facing` (0 south, 1 west, 2 north, 3 east).
    fn lay_grave(&mut self, _pos: Pos, _facing: u8, _name: &str, _day: u64) -> Result<(), Reason> {
        Err(Reason::Refused("gravestones unsupported".into()))
    }
    /// Positions where blocks changed since the reader's last call (the game's break and place hooks),
    /// for the rooms' lazy rescans. `read` is the reader's own place in the log: every settlement sees
    /// every change. Empty where the world doesn't report.
    fn block_changes(&self, _read: &mut u64) -> Vec<Pos> {
        Vec::new()
    }
    /// The counts in a container, `None` when there's no container there.
    fn storage_in_chunk(&self, _chunk: [i32; 2]) -> Option<Vec<Pos>> { None }
    fn is_colony_storage(&self, _pos: Pos) -> bool { false }
    fn storage_members(&self, pos: Pos) -> Vec<Pos> { vec![pos] }
    fn container(&self, p: Pos) -> Option<Counts>;
    /// The stacks without component changes; a world without item components has only those.
    fn plain_container(&self, p: Pos) -> Option<Counts> { self.container(p) }
    /// The most uses left on a stack of `item` in `p`; `None` where it does not wear out.
    fn durability_left(&self, _p: Pos, _item: &str) -> Option<u32> { None }
    /// `take`, the stacks with the most uses left first.
    fn take_sturdiest(&mut self, c: ColonistId, from: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason> { self.take(c, from, face, item, n) }
    /// The stacks in `p` that have lost durability; a world without item components has none.
    fn worn_container(&self, _p: Pos) -> Option<Counts> { None }
    fn worn_cargo(&self, _c: ColonistId, _item: &str) -> u32 { 0 }
    fn take_worn(&mut self, _c: ColonistId, _from: Pos, _face: Face, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::Refused("no durability here".into()))
    }
    /// Whether the container at `p` can take one more of `item`.
    fn has_room(&self, _p: Pos, _item: &str) -> bool { true }
    /// A furnace-type container's input, fuel and output slots read apart; `None` where the world cannot.
    fn furnace_slots(&self, _p: Pos) -> Option<furnace_orders::FurnaceSlots> {
        None
    }
    /// How long one `item` burns as furnace fuel; the engine asks the server, so mod fuels count.
    fn burn_ticks(&self, item: &str) -> Option<u32> {
        recipes::fuel::vanilla_burn_ticks(item)
    }
    /// The stacks in the container at `p` that carry a quality other than Normal, as
    /// `(item, Quality::index, count)` (the ledger's `Lot::q`); empty where the world has none.
    fn container_quality(&self, _p: Pos) -> Vec<(String, u8, u32)> {
        Vec::new()
    }
    /// What the colonist carries.
    fn cargo(&self, c: ColonistId) -> Counts;
    /// Empty inventory slots.
    fn cargo_free_slots(&self, _c: ColonistId) -> usize { usize::MAX }
    /// How many of `item` one slot holds.
    fn max_stack(&self, _item: &str) -> u32 { 64 }
    fn plain_cargo(&self, c: ColonistId, item: &str) -> u32 { self.cargo(c).get(item).copied().unwrap_or(0) }
    fn has_material_sculpture(&self, _c: ColonistId, _item: &str, _material_id: &str) -> bool { false }
    fn cargo_overflow(&self, _c: ColonistId) -> Vec<(String, Option<Vec<u8>>)> { Vec::new() }
    fn put_overflow(&mut self, _c: ColonistId, _to: Pos, _index: usize, _identity: &[u8]) -> Result<u32, Reason> { Err(Reason::NoStorageSpace) }
    /// Moves up to `n` of `item` from the container into the colonist's cargo; the count moved.
    fn take(&mut self, c: ColonistId, from: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason>;
    /// `take`, but only stacks without component changes.
    fn take_plain(&mut self, c: ColonistId, from: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason> { self.take(c, from, face, item, n) }
    /// Takes out of `slots` of a mod machine, past its automation rules, as a player's hand does.
    fn take_by_hand(&mut self, _c: ColonistId, _from: Pos, _slots: &[u32], _item: &str, _n: u32) -> Result<u32, Reason> { Ok(0) }
    /// Moves up to `n` of `item` from the colonist's cargo into the container; the count moved.
    fn put(&mut self, c: ColonistId, to: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason>;
    /// `put`, one item to an empty slot (the energizing orb counts slots); a world without slots just puts.
    fn put_apart(&mut self, c: ColonistId, to: Pos, face: Face, item: &str, n: u32) -> Result<u32, Reason> { self.put(c, to, face, item, n) }
    /// What lies in `slots` of the machine at `p`; a world without slots answers the whole container.
    fn slot_contents(&self, p: Pos, _slots: &[u32]) -> Option<Counts> { self.container(p) }
    /// `put` (`apart`: `put_apart`) into `slots` of a machine; a world without slots puts by `face`.
    fn put_slots(&mut self, c: ColonistId, to: Pos, _slots: &[u32], face: Face, item: &str, n: u32, apart: bool) -> Result<u32, Reason> {
        if apart { self.put_apart(c, to, face, item, n) } else { self.put(c, to, face, item, n) }
    }
    /// Takes up to `n` of `item` out of `slots` of a machine; what no slot gives up is taken by hand.
    fn take_slots(&mut self, c: ColonistId, from: Pos, slots: &[u32], item: &str, n: u32) -> Result<u32, Reason> {
        let mut got = 0;
        for face in [Face::Down, Face::Up, Face::Side] {
            if got < n {
                match self.take(c, from, face, item, n - got) {
                    Ok(taken) => got += taken,
                    Err(Reason::NoStation) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        if got < n {
            // Presses in an inscriber, ingredients in an orb: no face gives them up.
            got += self.take_by_hand(c, from, slots, item, n - got)?;
        }
        Ok(got)
    }
    /// Places one `item` from cargo at `pos` by a click, as a player would (support, reach, protection,
    /// placement rules), looking along `yaw` (degrees) when the block is oriented, then sets the
    /// block-state properties `props` on what it placed.
    fn place(&mut self, c: ColonistId, pos: Pos, item: &str, yaw: Option<f32>, props: &[(String, String)]) -> Result<(), Reason>;
    /// Sets `block` at `pos` in its exact state (`props`, facing from `yaw` where they say none) for
    /// one `item` from cargo, as MineColonies' builders do: no click, so no support, reach or aim rules.
    /// Protected land still refuses, and the placement is announced like any other.
    fn set_exact(&mut self, c: ColonistId, pos: Pos, item: &str, block: &str, yaw: Option<f32>, props: &[(String, String)]) -> Result<(), Reason> {
        let _ = block;
        self.place(c, pos, item, yaw, props)
    }
    fn place_material_sculpture(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _material_id: &str, _yaw: Option<f32>, _props: &[(String, String)]) -> Result<(), Reason> {
        Err(Reason::Refused("material sculpture placement unsupported".into()))
    }
    /// Plays the place sound of the block now at `pos`, as vanilla's `BlockItem` placement does.
    fn place_sound(&mut self, _pos: Pos) {}
    /// Breaks the block at `pos` as a player would; drops go into cargo where they fit.
    fn harvest(&mut self, c: ColonistId, pos: Pos) -> Result<(), Reason>;
    /// Uses `item` from cargo on the block at `pos` (planting a seed).
    fn use_on(&mut self, c: ColonistId, pos: Pos, item: &str) -> Result<(), Reason>;
    /// Eats one `item` from cargo; the hunger it restores.
    fn eat(&mut self, c: ColonistId, item: &str) -> Result<u32, Reason>;
    /// The (effect id, ticks) carried by the `item` that [`World::eat`] would take next (suspicious stew).
    fn stew_effects(&self, _c: ColonistId, _item: &str) -> Vec<(String, i32)> {
        Vec::new()
    }
    /// Gives colonist `c` a status effect.
    fn apply_effect(&mut self, _c: ColonistId, _effect: &str, _ticks: i32, _amplifier: i32) {}
    /// Puts the colonist to bed at `bed`, or wakes it (`None`).
    fn sleep(&mut self, c: ColonistId, bed: Option<Pos>) -> Result<(), Reason>;

    // ---- tools and equipment
    /// Breaks the block at `pos` as a player would, with the carried `tool` in hand (it wears and may
    /// break); drops go into cargo. `harvest` is this with no tool.
    fn break_with(&mut self, c: ColonistId, pos: Pos, tool: Option<&str>) -> Result<(), Reason> {
        let _ = tool;
        self.harvest(c, pos)
    }
    /// What vanilla's break timing needs for colonist `c` breaking the block at `pos` with `held` in hand;
    /// None where the block's destroy time is unknown.
    fn dig_env(&self, c: ColonistId, pos: Pos, held: Option<&str>) -> Option<dig_time::DigEnv> {
        let _ = (c, held);
        self.hardness(pos).map(dig_time::DigEnv::plain)
    }
    /// Sets the active colonist's Mining skill while breaking an ore block so `block_drops` can scale yield.
    fn set_active_mining_skill(&mut self, _skill: Option<u32>) {}
    /// Ticks between melee attacks, using an estimate when item attributes are unavailable.
    fn melee_attack_pace(&self, c: ColonistId) -> u64 {
        camp::attack_pace(self.equipment(c).get(&Slot::MainHand).map(String::as_str))
    }
    /// What the colonist wears and holds, by slot.
    fn equipment(&self, c: ColonistId) -> std::collections::BTreeMap<Slot, String> {
        let _ = c;
        Default::default()
    }
    /// The equipment slots whose piece is tainted (taken off a body).
    fn tainted_worn(&self, c: ColonistId) -> std::collections::BTreeSet<Slot> {
        let _ = c;
        Default::default()
    }
    /// How many of the `item` in the container at `pos` are tainted; [`World::take`] takes these last.
    fn tainted_in(&self, pos: Pos, item: &str) -> u32 {
        let _ = (pos, item);
        0
    }
    /// How many of the `item` the colonist carries are tainted; [`World::equip`] puts these on last.
    fn tainted_cargo(&self, c: ColonistId, item: &str) -> u32 {
        let _ = (c, item);
        0
    }
    /// Moves one `item` from cargo into `slot` (what was there goes back to cargo), or empties the slot
    /// into cargo (`None`).
    fn equip(&mut self, c: ColonistId, slot: Slot, item: Option<&str>) -> Result<(), Reason> {
        let _ = (c, slot, item);
        Err(Reason::Refused("equipment unsupported".into()))
    }
    fn stow_ranged_for_melee(&mut self, _c: ColonistId, _melee: &str) -> Result<(), Reason> {
        Err(Reason::Refused("ranged stowing unsupported".into()))
    }
    fn restore_stowed_ranged(&mut self, _c: ColonistId) -> Result<(), Reason> {
        Err(Reason::Refused("ranged restoration unsupported".into()))
    }
    fn stowed_ranged(&self, _c: ColonistId) -> Option<String> { None }
    /// Takes what is held in `slot` off, components and all, into the inventory, else dropped; whether it did.
    fn release_held(&mut self, c: ColonistId, slot: Slot) -> Result<bool, Reason> {
        let _ = (c, slot);
        Err(Reason::Refused("equipment unsupported".into()))
    }

    // ---- health and fighting
    /// Current and maximum health.
    fn health(&self, c: ColonistId) -> Option<(f32, f32)> {
        let _ = c;
        None
    }
    /// The blows the colonist took since the last call (BP1). Where the game cannot say, the engine
    /// polls the entity's health and reports each drop as one `minecraft:generic` blow.
    fn drain_hits(&mut self, c: ColonistId) -> Vec<Hit> {
        let _ = c;
        Vec::new()
    }
    fn hit_kind(&self, hit: &Hit) -> body::HitKind {
        body::damage_kind(&hit.source, hit.weapon.as_deref(), hit.attacker.as_deref())
    }
    /// Armour penetration (0..=1) of the weapon or natural attack behind a hit.
    fn penetration(&self, hit: &Hit) -> f32 {
        let _ = hit;
        0.0
    }
    /// The ratings of the worn armour pieces; `None` where unknown (a hit then lands with the vanilla
    /// result).
    fn armour(&self, c: ColonistId) -> Option<body_armour::Armour> {
        let _ = c;
        None
    }
    /// Wears the one worn armour item covering `part` for a blow that cost it `damage`.
    fn wear_armour(&mut self, c: ColonistId, part: body::Kind, damage: f32) {
        let _ = (c, part, damage);
    }
    /// Sets the entity's health (the body's share of its maximum); whether it was set.
    fn set_health(&mut self, c: ColonistId, health: f32) -> bool {
        let _ = (c, health);
        false
    }
    /// Scales the entity's walk speed (1.0 = unhurt); whether it was set.
    fn set_move_speed(&mut self, c: ColonistId, factor: f32) -> bool {
        let _ = (c, factor);
        false
    }
    /// Sets the hit points the HEALTH_BOOST research adds to the colonist's maximum (0 takes it away).
    /// One modifier with a stable id, replaced rather than stacked; whether it was set.
    fn set_health_bonus(&mut self, c: ColonistId, bonus: f32) -> bool {
        let _ = (c, bonus);
        false
    }
    /// Plays the totem's effects after the colonist spends one from cargo.
    fn show_totem(&mut self, _c: ColonistId) {}
    /// Kills the colonist's entity; `cause` is what the death message says.
    fn kill(&mut self, c: ColonistId, cause: &Line) -> Result<(), Reason> {
        let _ = (c, cause);
        Err(Reason::Refused("killing unsupported".into()))
    }
    /// C-downed-colonists: asks the engine to cancel a lethal hurt on the colonist's entity (after the hit
    /// went to `drain_hits`), so only the body can end it; whether the hook is there. Without it the camp
    /// keeps the entity's health in `[0.5, 1.0] x max` (`downed::entity_health`).
    fn protect_from_death(&mut self, c: ColonistId, on: bool) -> bool {
        let _ = (c, on);
        false
    }
    /// C-downed-colonists: lays the (downed) colonist in the bed at `bed`, as the sleep teleport does.
    fn lay_in_bed(&mut self, c: ColonistId, bed: Pos) -> Result<(), Reason> {
        self.sleep(c, Some(bed))
    }
    /// C-downed-colonists: the body pose number (`recreation::Pose`: 0 stand, 3 lie); whether it was set.
    /// The client reads it from the colonist's look, so the default needs nothing.
    fn set_pose(&mut self, c: ColonistId, pose: u8) -> bool {
        let _ = (c, pose);
        false
    }
    /// A downed colonist's body as the entity has it: `prone` gives it a low hitbox, `crawling` stops it
    /// jumping and pathing through water.
    fn set_downed_body(&mut self, c: ColonistId, prone: bool, crawling: bool) {
        let _ = (c, prone, crawling);
    }
    /// C-downed-colonists: moves the colonist's entity to `at` (a downed colonist being carried).
    fn place_colonist(&mut self, c: ColonistId, at: Vec3) {
        let _ = (c, at);
    }
    /// Heals the colonist by `amount`, using one `item` from the healer's cargo.
    fn treat(&mut self, healer: ColonistId, patient: ColonistId, item: &str, amount: f32) -> Result<(), Reason> {
        let _ = (healer, patient, item, amount);
        Err(Reason::Refused("treatment unsupported".into()))
    }
    /// DEF: the living things whose bodies touch the cells from `min` to `max`.
    fn bodies_in(&self, _min: Pos, _max: Pos) -> Vec<defences::Body> {
        Vec::new()
    }
    /// Whether no block's shape lies between two points.
    fn clear_between(&self, _from: Vec3, _to: Vec3) -> bool {
        true
    }
    /// Creatures within `radius` blocks of `around`.
    fn creatures(&self, around: Pos, radius: i32) -> Vec<Creature> {
        let _ = (around, radius);
        Vec::new()
    }
    fn cure_patients_in_claim(&self, _claim: &claims::Claim) -> Vec<Creature> {
        Vec::new()
    }
    fn ranged_target_uuid(&self, _handle: u64) -> Option<u128> { None }
    fn ranged_ammo(&self, c: ColonistId) -> Option<String> {
        let cargo = self.cargo(c);
        ranged::AMMO.into_iter().find(|id| cargo.get(*id).is_some_and(|n| *n > 0)).map(str::to_owned)
    }
    /// Whether nothing solid is between the colonist's eyes and the creature.
    fn sees(&self, c: ColonistId, target: u64) -> bool {
        let _ = (c, target);
        true
    }
    /// Looses one `arrow` from the colonist's cargo at `from` with `velocity` (blocks per tick).
    fn ranged_profile(&self, _item: &str) -> Option<weapon_profiles::Profile> { None }
    /// The items bound to a bow row, strongest first.
    fn bows(&self) -> Vec<String> { Vec::new() }

    fn shoot(&mut self, c: ColonistId, from: Vec3, velocity: Vec3, arrow: &str, weapon: &str, wear: i32) -> Result<(), Reason> {
        let _ = (c, from, velocity, arrow, weapon, wear);
        Err(Reason::Refused("shooting unsupported".into()))
    }
    /// Where the colonist looks (degrees, Minecraft yaw); `None` where unknown.
    fn facing_yaw(&self, c: ColonistId) -> Option<f32> {
        let _ = c;
        None
    }
    /// How the colonist moves right now (#529 crits); `None` where unknown.
    fn motion(&self, c: ColonistId) -> Option<Motion> {
        let _ = c;
        None
    }
    /// The colonist hops (its own jump path); whether it was asked to.
    fn hop(&mut self, c: ColonistId) -> bool {
        let _ = c;
        false
    }
    /// The colonist raises the shield in its offhand; whether it is up.
    fn raise_shield(&mut self, c: ColonistId) -> bool {
        let _ = c;
        false
    }
    /// Lowers the raised shield; whether the game did.
    fn lower_shield(&mut self, c: ColonistId) -> bool {
        let _ = c;
        false
    }
    /// Wears the offhand item by `amount` as the game wears it; whether it broke.
    fn wear_offhand(&mut self, c: ColonistId, amount: i32) -> Result<bool, Reason> {
        let _ = (c, amount);
        Err(Reason::Refused("equipment unsupported".into()))
    }
    /// Whether the crossbow in the colonist's hand holds a charged projectile.
    fn crossbow_loaded(&self, c: ColonistId) -> bool { let _ = c; false }
    /// The Quick Charge level of the crossbow in the colonist's hand.
    fn crossbow_quick_charge(&self, c: ColonistId) -> u32 { let _ = c; 0 }
    /// A number that tells the crossbow in hand from another one (item and components).
    fn crossbow_stamp(&self, c: ColonistId) -> u64 { let _ = c; 0 }
    /// Takes one arrow from the colonist and loads it into the crossbow in hand.
    fn crossbow_load(&mut self, c: ColonistId) -> Result<(), Reason> {
        let _ = c;
        Err(Reason::Refused("crossbow loading unsupported".into()))
    }
    /// Fires the loaded crossbow in hand from `from` along `velocity`, as a player's use would.
    fn crossbow_shoot(&mut self, c: ColonistId, from: Vec3, velocity: Vec3, weapon: &str, wear: i32) -> Result<(), Reason> {
        let _ = (c, from, velocity, weapon, wear);
        Err(Reason::Refused("crossbow shooting unsupported".into()))
    }
    /// The colonist hits the creature with what it holds; whether the hit landed.
    fn attack(&mut self, c: ColonistId, target: u64) -> Result<bool, Reason> {
        let _ = (c, target);
        Err(Reason::Refused("attacks unsupported".into()))
    }
    fn attack_with_body(&mut self, c: ColonistId, target: u64, _body: &crate::core::body::Body, _min_efficiency: f32) -> Result<bool, Reason> {
        self.attack(c, target)
    }
    /// Uses one `item` from cargo (or the held tool, e.g. shears) on a creature: feeding to breed,
    /// shearing. Products go into cargo.
    fn interact(&mut self, c: ColonistId, target: u64, item: &str) -> Result<(), Reason> {
        let _ = (c, target, item);
        Err(Reason::Refused("interactions unsupported".into()))
    }

    /// Uses a bone meal of its own on the block at `pos`; cargo is not touched and nothing is left over.
    fn apply_bone_meal(&mut self, _c: ColonistId, _pos: Pos) -> Result<(), Reason> {
        Err(Reason::Refused("fertilising unsupported".into()))
    }

    /// Whether this grown animal is off its breeding cooldown and not already in love.
    fn ready_to_breed(&self, _handle: u64) -> bool {
        false
    }

    /// Bats (uuid, position) on the claim's loaded chunks.
    fn bats_in_claim(&self, _claim: &claims::Claim) -> Vec<(u128, Vec3)> {
        Vec::new()
    }

    /// Items lying within `radius` blocks of `around`.
    fn items(&self, around: Pos, radius: i32) -> Vec<Loose> {
        let _ = (around, radius);
        Vec::new()
    }
    /// Whether a lying item may be taken by a colonist (old enough, no pickup delay, no target or owner).
    fn ground_pickable(&self, _handle: u64) -> bool { true }
    /// [`World::pick_up`] with the reach measured from `from`: the middle of the cell the colonist stands in.
    fn pick_up_from(&mut self, c: ColonistId, handle: u64, _from: Vec3) -> Result<u32, Reason> { self.pick_up(c, handle) }
    /// The current position of an explicitly assigned loose stack.
    fn loose_position(&self, handle: u64, near: Pos) -> Option<Vec3> {
        self.items(near, 3).into_iter().find(|l| l.handle == handle).map(|l| l.pos)
    }
    /// Picks up a lying item into cargo (the colonist must be beside it); how many it took.
    fn pick_up(&mut self, c: ColonistId, handle: u64) -> Result<u32, Reason> {
        let _ = (c, handle);
        Err(Reason::Refused("pickup unsupported".into()))
    }

    /// Collect one unreserved nearby stack during an existing route.
    fn route_pick_up(&mut self, _c: ColonistId, _handle: u64, _own: Pos) -> bool { false }

    /// Whether an item exists in this game (another mod installed it): optional mod buildings use it.
    fn installed(&self, item: &str) -> bool {
        let _ = item;
        false
    }

    // ---- recipes
    /// The vanilla (or data-pack) recipe of `kind` (`smelting`, `blasting`, `smoking`, `crafting`) for
    /// these inputs. Crafting inputs are a row-major grid of `width` columns (`""` = empty).
    fn recipe(&self, kind: &str, inputs: &[&str], width: u32) -> Option<Recipe> {
        let _ = (kind, inputs, width);
        None
    }
    fn melee_recipes(&self) -> Vec<Recipe> {
        Vec::new()
    }
    /// The server's recipe graph, once captured.
    fn recipe_registry(&self) -> Option<std::sync::Arc<recipes::RecipeRegistry>> {
        None
    }
    /// #706: the machine rows in force. The server answers from its last reload, captured recipes or not.
    fn machines(&self) -> std::sync::Arc<recipes::machines::Machines> {
        self.recipe_registry().map_or_else(
            || std::sync::Arc::clone(recipes::machines::Machines::builtin()),
            |r| std::sync::Arc::clone(r.machines()),
        )
    }
    /// The recipes (crafting, smelting) that make `output`, with the station each needs.
    fn recipes_making(&self, output: &str) -> Vec<craft_permission::Candidate> {
        let _ = output;
        Vec::new()
    }
    /// Atomically replaces one input with one output; on failure cargo is unchanged.
    fn replace_cargo_item(&mut self, _c: ColonistId, _input: &str, _output: &str) -> Result<(), Reason> {
        Err(Reason::Refused("cargo replacement unsupported".into()))
    }
    /// Uses up one `item` from the colonist's cargo (paper for study).
    fn consume(&mut self, c: ColonistId, item: &str) -> Result<(), Reason> {
        let _ = (c, item);
        Err(Reason::Refused("consuming unsupported".into()))
    }
    fn cure_patient_in_claim(&self, _handle: u64, _claim: &claims::Claim) -> bool {
        true
    }
    fn cure_target_uuid(&self, _handle: u64) -> Option<u128> {
        None
    }
    fn cure_patient_at_bed(&self, _handle: u64, _bed: Pos) -> bool {
        false
    }
    fn consume_cure_items(&mut self, _c: ColonistId, _medicine: &str) -> Result<(), Reason> {
        Err(Reason::Refused("cure supplies unsupported".into()))
    }
    /// Crafts `recipe` once from the colonist's cargo (inputs out, output in), by the game's recipe.
    fn craft(&mut self, c: ColonistId, recipe: &Recipe) -> Result<(), Reason> {
        let _ = (c, recipe);
        Err(Reason::Refused("crafting unsupported".into()))
    }
    /// Crafts a sculpture carrying the canonical material identity.
    fn craft_material_sculpture(&mut self, c: ColonistId, recipe: &Recipe, material_id: &str) -> Result<(), Reason> {
        let _ = (c, recipe, material_id);
        Err(Reason::Refused("material sculpture crafting unsupported".into()))
    }

    // ---- fishing (H1)
    /// Casts a line into the water at `water` (the colonist stands beside it, `tool` is his rod): rolls the
    /// vanilla fishing table with `luck`; what bites goes into cargo and is returned (item, count).
    fn fish(&mut self, c: ColonistId, water: Pos, luck: f32, tool: &str) -> Result<Vec<(String, u32)>, Reason> {
        let _ = (c, water, luck, tool);
        Err(Reason::Refused("fishing unsupported".into()))
    }
    /// Catches an ink sac (or glow ink sac when a glow squid is near) at `water` into cargo.
    fn fish_ink(&mut self, c: ColonistId, water: Pos) -> Result<Vec<(String, u32)>, Reason> {
        let _ = (c, water);
        Err(Reason::Refused("fishing unsupported".into()))
    }
    /// Water life counted within 12 blocks of `water` (MOBS P6).
    fn water_life_near(&self, _water: Pos) -> mobs::water::WaterCounts {
        mobs::water::WaterCounts::default()
    }
    /// Wears the colonist's `tool` stack by `amount` as the game wears an item (enchantments' durability
    /// effects apply); the damage stays on the stack. Whether it broke: a broken tool is gone from hand
    /// and cargo.
    fn wear_tool(&mut self, c: ColonistId, tool: &str, amount: i32) -> Result<bool, Reason> {
        let _ = (c, tool, amount);
        Err(Reason::Refused("equipment unsupported".into()))
    }

    // ---- recreation
    /// The block's id even where the camp sees air (snow layers, water, grass); `None` for air or an
    /// unloaded chunk.
    fn block_id(&self, p: Pos) -> Option<String> {
        self.block(p).id().map(str::to_owned)
    }
    /// Where between `lo` and `hi` (both included) blocks stand whose [`World::block_id`] is `wanted`, by
    /// height, then x, then z: for looking through much ground at once. `wanted` must depend on the id alone.
    fn find_blocks(&self, lo: Pos, hi: Pos, wanted: &dyn Fn(&str) -> bool) -> Vec<Pos> {
        let mut found = Vec::new();
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                found.extend((lo[2]..=hi[2]).map(|z| [x, y, z]).filter(|&p| self.block_id(p).is_some_and(|id| wanted(&id))));
            }
        }
        found
    }
    /// Begins (`true`) and ends a pass that changes nothing in the world, so what stores hold may be
    /// remembered meanwhile.
    fn stand_still(&self, _on: bool) {}
    // REPAIR-RP1
    /// The block's id and every state property (world-oriented), replaceable blocks included; `None` for
    /// an unloaded chunk or where unknown.
    fn full_state(&self, _pos: Pos) -> Option<(String, Vec<(String, String)>)> {
        None
    }
    /// Writes `block` at `pos` with `props` over it (over what stands there if it is that block), no neighbour updates.
    fn restore_block(&mut self, _pos: Pos, _block: &str, _props: &[(String, String)]) -> bool {
        false
    }
    /// Joins the fence, pane, bar or wall at `pos` to what stands around it. `restore_block` runs no shape
    /// updates, so a structure calls this for its connecting blocks once all of them stand.
    fn join_block(&mut self, _pos: Pos) {}
    /// Whether `p` is in a ticking, writable chunk (not a non-ticking border chunk).
    fn chunk_ticking(&self, p: Pos) -> bool {
        self.block(p) != BlockView::Unloaded
    }
    /// A block-state property's value (a chair's `facing`).
    fn property(&self, p: Pos, key: &str) -> Option<String> {
        let _ = (p, key);
        None
    }
    /// The animal's own width and height now.
    fn animal_hitbox(&self, _handle: u64) -> Option<[f32; 2]> {
        None
    }
    fn event_set_weather(&mut self, _clear_ticks: i32, _weather_ticks: i32, _raining: bool, _thundering: bool) -> bool {
        false
    }
    /// The weather where `p` is.
    fn weather(&self, p: Pos) -> recreation::Weather {
        let _ = p;
        recreation::Weather::default()
    }
    /// Whether nothing is overhead at `p`.
    fn open_sky(&self, p: Pos) -> bool {
        let _ = p;
        false
    }
    /// Turns the colonist to look at `at`, swinging its arm when `swing`.
    fn gesture(&mut self, c: ColonistId, at: Vec3, swing: bool) {
        let _ = (c, at, swing);
    }
    /// Puts the colonist on a seat: its feet at `at`, facing `face` (sitting on a chair it can't walk into).
    fn sit(&mut self, c: ColonistId, at: Vec3, face: Vec3) {
        let _ = (c, at, face);
    }
    /// Builds a snowman on the ground snow at `at` (two snow blocks, the snow layer used up).
    fn snowman(&mut self, c: ColonistId, at: Pos) -> Result<(), Reason> {
        let _ = (c, at);
        Err(Reason::Refused("not now".into()))
    }
    /// Heals the colonist by `amount` on its own (bed rest); whether it healed.
    fn heal(&mut self, c: ColonistId, amount: f32) -> bool {
        let _ = (c, amount);
        false
    }
    /// Throws one `item` from cargo toward `at` (it lands in the world).
    fn throw(&mut self, c: ColonistId, item: &str, at: Vec3) -> Result<(), Reason> {
        let _ = (c, item, at);
        Err(Reason::Refused("not now".into()))
    }

    // ---- prisoners (RC1)
    /// Whether the creature with this handle is downed (a raider at a third of its health or less).
    fn downed(&self, handle: u64) -> bool {
        let _ = handle;
        false
    }
    /// The colonist picks the downed creature up: it leaves the world (it is carried).
    fn capture(&mut self, c: ColonistId, handle: u64) -> Result<(), Reason> {
        let _ = (c, handle);
        Err(Reason::Refused("not now".into()))
    }
    /// Puts a prisoner (an entity named `name`, in the uniform) in the cell at `cot`; its entity's UUID.
    fn jail(&mut self, name: &str, cot: Pos) -> Result<u128, Reason> {
        let _ = (name, cot);
        Err(Reason::Refused("not now".into()))
    }
    /// Puts one `item` in a colonist's cargo (a garment taken off); `label` names the stack (tainted).
    fn give(&mut self, _c: ColonistId, _item: &str, _label: Option<&str>) -> Result<(), Reason> {
        Err(Reason::Refused("cannot give items".into()))
    }
    /// [`World::give`] with the garment quality on the stack (`foundry_settlements:quality`; Normal is
    /// no component). A world that keeps no stack components gives the plain item.
    fn give_quality(&mut self, c: ColonistId, item: &str, quality: garments::Quality, label: Option<&str>) -> Result<(), Reason> {
        let _ = quality;
        self.give(c, item, label)
    }
    /// Takes one combat device out of the colonist's cargo: its quality and the charges already used.
    fn consume_gear(&mut self, c: ColonistId, item: &str) -> Result<(garments::Quality, u32), Reason> {
        self.consume(c, item).map(|()| (garments::Quality::Normal, 0))
    }
    /// Puts a combat device back into the colonist's cargo.
    fn give_gear(&mut self, c: ColonistId, item: &str, quality: garments::Quality, used: u32) -> Result<(), Reason> {
        let _ = used;
        self.give_quality(c, item, quality, None)
    }
    /// Drops a combat device at `at`.
    fn spill_gear_item(&mut self, at: Pos, item: &str, quality: garments::Quality, used: u32) -> Result<(), Reason> {
        let _ = (quality, used);
        match self.stock_spill(at, item, 1) {
            0 => Err(Reason::Refused("no room".into())),
            _ => Ok(()),
        }
    }
    /// Shows and sounds a combat device at `at`.
    fn gear_fx(&mut self, fx: utility_gear::GearFx, at: Vec3) {
        let _ = (fx, at);
    }
    /// Sets off a rocket: it breaks no block and hurts only whom `utility_gear::rocket_hurts` allows.
    fn rocket_burst(&mut self, blast: utility_gear::Blast) {
        let _ = blast;
    }
    /// The players within `radius` of `at`, spectators aside.
    fn players_around(&self, at: Vec3, radius: f64) -> Vec<u128> {
        let _ = (at, radius);
        Vec::new()
    }
    /// Whom the raider is going for, and where they are.
    fn raider_mark(&self, uuid: u128) -> Option<(Vec3, utility_gear::Struck)> {
        let _ = uuid;
        None
    }
    /// Sets a frenzied raider on `foe`, or lets it come to its senses.
    fn raider_turn_on(&mut self, uuid: u128, frenzied: bool, foe: Option<u128>) {
        let _ = (uuid, frenzied, foe);
    }
    /// Burns the raider's brain a little.
    fn raider_brain_burn(&mut self, uuid: u128) {
        let _ = uuid;
    }
    /// Replaces one plain cargo garment with the same garment carrying `quality`.
    fn replace_garment_quality(&mut self, _c: ColonistId, _item: &str, _quality: garments::Quality) -> Result<(), Reason> {
        Err(Reason::Refused("cannot replace garment quality".into()))
    }
    /// The garment items in the stockpile containers and the colonists' cargo as `(item, quality,
    /// tainted by component, count)`; items without the quality component are Normal. Other items may be listed too.
    fn garment_stock(&self, stockpiles: &[Pos], colonists: &[ColonistId]) -> Vec<(String, garments::Quality, bool, u32)> {
        quality_stack::stock_from_counts(self, stockpiles, colonists)
    }
    // ---- operations (BP2)
    /// The part items in the container at `pos`, with the data their stacks carry (stacks with no
    /// component are fresh parts and list `data: None`). Worlds that keep no stack components list none.
    fn stack_components(&self, pos: Pos) -> Vec<part_items::StackPart> {
        let _ = pos;
        Vec::new()
    }
    /// Stores `data` as the part component of the stack in slot `slot` of the container at `pos`;
    /// whether it was stored.
    fn set_stack_component(&mut self, pos: Pos, slot: usize, data: part_items::PartData) -> bool {
        let _ = (pos, slot, data);
        false
    }
    /// The part items the colonist carries and the data of their stacks (`(item, data, count)`).
    fn cargo_parts(&self, c: ColonistId) -> Vec<(String, Option<part_items::PartData>, u32)> {
        let _ = c;
        Vec::new()
    }
    /// TS4: the placed body-part blocks of the world (the camp-independent ledger).
    fn placed_parts(&self) -> Vec<part_spoil::PlacedPart> {
        Vec::new()
    }

    /// TS4: set `part` down as a block at `pos` (the ledger row is made) for colonist `c`.
    fn place_part(&mut self, _c: ColonistId, _pos: Pos, _part: &part_spoil::HeldPart) -> Result<(), Reason> {
        Err(Reason::Refused("no part blocks here".into()))
    }

    /// TS4: pick the placed part at `pos` up (the block and its row go); what it was.
    fn take_part(&mut self, _c: ColonistId, _pos: Pos) -> Result<part_spoil::HeldPart, Reason> {
        Err(Reason::Refused("no part blocks here".into()))
    }

    /// Puts one part `item` with `data` in the colonist's cargo. A world that keeps no stack components
    /// gives the plain item.
    fn give_part(&mut self, c: ColonistId, item: &str, data: part_items::PartData) -> Result<(), Reason> {
        let _ = data;
        self.give(c, item, None)
    }
    fn can_store_part_after(&self, _c: ColonistId, _consumed: &[(&str, u32)], _item: &str, _data: part_items::PartData) -> bool {
        true
    }
    fn spill_part(&mut self, at: Pos, item: &str, _data: part_items::PartData) -> Result<(), Reason> {
        match self.stock_spill(at, item, 1) {
            0 => Err(Reason::Refused("no room".into())),
            _ => Ok(()),
        }
    }
    /// Drops a body item (`item`: `colonist_body` or `stranger_body`) carrying `data` at `at`.
    fn spawn_body_item(&mut self, at: Vec3, item: &str, data: &part_items::BodyData) -> Result<(), Reason> {
        let _ = (at, item, data);
        Err(Reason::Refused("body items unsupported".into()))
    }
    /// The light at `p` as a share of full light (0 dark .. 1 bright); `None` where the world cannot say.
    fn light_at(&self, p: Pos) -> Option<f32> {
        let _ = p;
        None
    }
    /// Takes the uniform off the colonist (it was recruited).
    fn undress(&mut self, c: ColonistId) {
        let _ = c;
    }
    /// Kills the colonist (an execution).
    fn execute(&mut self, c: ColonistId) {
        let _ = c;
    }
    /// Removes the colonist's entity from the world (released or escaped far away).
    fn dismiss(&mut self, c: ColonistId) {
        let _ = c;
    }
    /// Removes a colonist who left for good: the body, in the world or kept out of it, and what it carried.
    fn see_off(&mut self, c: ColonistId, _uuid: u128) {
        self.dismiss(c);
    }
    /// Opens (or closes) the door at `pos`, both halves.
    fn set_door(&mut self, pos: Pos, open: bool) {
        let _ = (pos, open);
    }

    /// Living things, players too, whose box touches the cells from `min` to `max`, with their feet.
    fn living_in(&self, _min: Pos, _max: Pos) -> Vec<(u128, Vec3)> {
        Vec::new()
    }

    // ---- guests and trade (RC2, RC3)
    /// Spawns a guest (a `colonist` entity that is no colonist: a trader, a wanderer, a survivor)
    /// named `name` at `at`; its entity's UUID.
    fn guest_spawn(&mut self, name: &str, at: Vec3) -> Result<u128, Reason> {
        let _ = (name, at);
        Err(Reason::Refused("not now".into()))
    }
    /// Where the guest's entity is; `None` when it isn't loaded (or died).
    fn guest_pos(&self, uuid: u128) -> Option<Vec3> {
        let _ = uuid;
        None
    }
    /// Arms the guest as a fighter in the faction's `colour`.
    fn guest_arm(&mut self, uuid: u128, colour: &str) {
        let _ = (uuid, colour);
    }
    /// The guest strikes: its arm swings.
    fn guest_swing(&mut self, uuid: u128) {
        let _ = uuid;
    }
    /// Steers the guest toward `target`.
    fn guest_walk(&mut self, uuid: u128, target: Pos, speed: f64) {
        let _ = (uuid, target, speed);
    }
    /// Puts the guest down at `at` (carried, or laid in a bed).
    fn guest_place(&mut self, uuid: u128, at: Vec3) {
        let _ = (uuid, at);
    }
    /// Gives the guest's entity the plain `name` (it joined the camp).
    fn guest_rename(&mut self, uuid: u128, name: &str) {
        let _ = (uuid, name);
    }
    /// The guest turns on `victim` (a failed arrest): the game's attack target is set where the guest's
    /// brain takes one, and the first blow lands under the game's own hurt rules (difficulty, armour).
    /// Whether anything was done.
    fn guest_attack(&mut self, uuid: u128, victim: ColonistId, damage: f32) -> bool {
        let _ = (uuid, victim, damage);
        false
    }
    /// Removes the guest's entity (it left).
    fn guest_remove(&mut self, uuid: u128) {
        let _ = uuid;
    }
    /// Spawns up to `n` raiders at `at` (they chase a refugee); how many came.
    fn spawn_raiders(&mut self, at: Pos, n: u32) -> u32 {
        let _ = (at, n);
        0
    }
    /// Posts one persistent, equipped siege camp defender (no raid ties); its entity UUID.
    fn siege_crew(&mut self, kind: &'static str, at: Pos) -> Option<u128> {
        let _ = (kind, at);
        None
    }
    /// Keeps a posted defender where it stands: it cannot walk or be knocked off its deck.
    fn siege_post(&mut self, uuid: u128) {
        let _ = uuid;
    }
    /// The sound of a mortar shell landing at `at`.
    fn mortar_burst(&mut self, at: Pos) {
        let _ = at;
    }
    /// Chest positions of players in this level a turret may shoot, within `radius` of `at`.
    fn turret_targets(&self, at: Pos, radius: f64) -> Vec<Vec3> {
        let _ = (at, radius);
        Vec::new()
    }
    /// Looses an unowned arrow that cannot be picked up; whether it was accepted.
    fn turret_shoot(&mut self, from: Vec3, velocity: Vec3) -> bool {
        let _ = (from, velocity);
        false
    }
    /// Spawns up to `count` mobs of `entity` at `at` for a random event; how many came.
    fn spawn_event_mobs(&mut self, entity: &str, at: Pos, count: u32, disposition: event_registry::MobDisposition) -> u32 {
        let _ = (entity, at, count, disposition);
        0
    }
    /// Tame animals that walk in and join colony `colony`'s herd.
    fn event_spawn_herd(&mut self, colony: u32, entity: &str, at: Pos, count: u32) -> u32 {
        let _ = colony;
        self.spawn_event_mobs(entity, at, count, event_registry::MobDisposition::Tame)
    }
    /// Tames into the herd, or maddens, one wild animal within `radius` of `near`; its uuid, or `None` when there is none.
    fn event_wild_animal(&mut self, colony: u32, near: Pos, radius: u32, change: event_registry::AnimalChange, seed: u64) -> Option<u128> {
        let _ = (colony, near, radius, change, seed);
        None
    }
    fn mad_animal(&self, uuid: u128) -> easy_events::MadState {
        let _ = uuid;
        easy_events::MadState::Unloaded
    }
    fn calm_animal(&mut self, uuid: u128) {
        let _ = uuid;
    }
    /// A crate seen falling from `from`; the barrel itself is placed by `event_crate` once it is down.
    fn event_falling_crate(&mut self, from: Pos) {
        let _ = from;
    }
    /// Smoke from the sky where raiders or their supplies are about to land.
    fn skyfall_smoke(&mut self, _at: Pos) {}
    /// Marks a blighted crop for players to see.
    fn blight_mark(&mut self, at: Pos) {
        let _ = at;
    }
    /// Spawns event items at `at` from `loot_table` or `item` (with optional `count` and sky `crates`); how many stacks dropped.
    fn spawn_event_items(&mut self, at: Pos, loot_table: Option<&str>, item: Option<&str>, count: u32, crates: bool) -> u32 {
        let _ = (at, loot_table, item, count, crates);
        0
    }
    /// Has this pass's mod state and world changes saved on the next tick.
    fn persist_soon(&mut self) {}
    /// The nearest river-biome water surface block within `radius` of `center`.
    fn event_flood_river(&self, _center: Pos, _radius: i32) -> Option<Pos> {
        None
    }
    fn event_flood_probe(&self, _p: Pos) -> river_flood::FloodProbe {
        river_flood::FloodProbe::Keep
    }
    /// Whether lava may break out of the ground at `p`.
    fn event_volcanic(&self, _p: Pos) -> bool {
        false
    }
    /// Puts a source of an event's own fluid into a cell.
    fn event_fluid_put(&mut self, _p: Pos, _fluid: river_flood::Fluid) {}
    /// Takes the fluid out of a cell and leaves `leave` or air; false when it has to be tried again.
    fn event_fluid_clear(&mut self, _p: Pos, _leave: Option<&str>) -> bool {
        false
    }
    /// The loaded chunks whose event fluid record has something due.
    fn event_fluid_chunks(&mut self, _now: u64) -> Vec<[i32; 2]> {
        Vec::new()
    }
    /// The event fluid record of a loaded chunk, empty when it has none; None when it can't be read now.
    fn event_fluid_record(&mut self, _chunk: [i32; 2]) -> Option<river_flood::FloodRecord> {
        None
    }
    /// Keeps `record` with the chunk's blocks, in the same save; an empty one is removed. Whether it was taken.
    fn set_event_fluid_record(&mut self, _chunk: [i32; 2], _record: &river_flood::FloodRecord) -> bool {
        false
    }
    /// At most `max` event fluid blocks that are due for a look, each once.
    fn event_fluid_strays(&mut self, _max: usize) -> Vec<Pos> {
        Vec::new()
    }
    /// Where lightning over column (`x`, `z`) would hit: a lightning rod, somebody under the open sky, else the
    /// surface; None when unloaded.
    fn event_lightning_target(&mut self, x: i32, z: i32) -> Option<Pos> {
        let _ = (x, z);
        None
    }
    /// Lightning at `at`; whether it struck.
    fn event_lightning(&mut self, at: Pos) -> bool {
        let _ = at;
        false
    }
    /// Whose players, colonists and tamed animals are within `radius` blocks of `at` on every axis.
    fn owners_near(&self, at: Pos, radius: i32) -> Vec<animals::Owner> {
        let _ = (at, radius);
        Vec::new()
    }
    /// The highest solid or fluid block of a column, leaves aside; None when unloaded.
    fn surface_y(&self, x: i32, z: i32) -> Option<i32> {
        let _ = (x, z);
        None
    }
    /// Sets the default state of block `id` at `at` for an event; whether it changed.
    fn event_set_block(&mut self, at: Pos, id: &str) -> bool {
        let _ = (at, id);
        false
    }
    /// Places a barrel at `at` (or takes the empty one there) and fills it from `loot_table`; what does not fit
    /// is held for `event_crate_rest`. False when it must be tried again: then the world is as it was.
    fn event_crate(&mut self, at: Pos, loot_table: &str) -> bool {
        let _ = (at, loot_table);
        false
    }
    /// Drops what the filled crate at `at` had no room for; false while some of it is still held back.
    fn event_crate_rest(&mut self, at: Pos) -> bool {
        let _ = at;
        true
    }
    /// The size of structure template `id` placed at `at`, when it is loadable and holds no command, jigsaw or structure block.
    fn event_structure_size(&mut self, id: &str, at: Pos) -> Option<Pos> {
        let _ = (id, at);
        None
    }
    /// Whether the volume at `at` of `size` is loaded, inside the world border and all air.
    fn event_volume_empty(&self, at: Pos, size: Pos) -> bool {
        let _ = (at, size);
        false
    }
    /// Places structure template `id` at `at` (the caller has checked the volume): whether it was placed, or
    /// `None` when it was queued for the server tick and `event_structure_result` answers later.
    fn event_place_structure(&mut self, id: &str, at: Pos) -> Option<bool> {
        let _ = (id, at);
        Some(false)
    }
    /// Once the queued placement at `at` has run, whether it was placed.
    fn event_structure_result(&mut self, at: Pos) -> Option<bool> {
        let _ = at;
        Some(false)
    }
    /// Queues datapack function `id` to run once the colony state is free; whether it was queued.
    fn event_run_function(&mut self, id: &str) -> bool {
        let _ = id;
        false
    }
    /// Takes up to `n` of `item` out of the stockpile container at `at` (traded away); the count taken.
    fn stock_take(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        let _ = (at, item, n);
        0
    }
    /// `stock_take` limited to stacks without component changes, so an item id describes what was taken.
    fn stock_take_plain(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        self.stock_take(at, item, n)
    }
    /// Puts up to `n` of `item` into the stockpile container at `at` (traded for); the count that fit.
    fn stock_give(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        let _ = (at, item, n);
        0
    }
    fn stock_exchange(&mut self, _take: &[(Pos, String, u32)], _give: &[(Pos, String, u32)]) -> bool {
        false
    }
    /// Villagers and wandering traders within `radius` blocks of `around`, with their offers.
    fn merchants(&self, _around: Pos, _radius: i32) -> Vec<village_trade::Merchant> {
        Vec::new()
    }
    /// Trades `deal` once: takes `take`, stores the result in `into` and counts the use; all or nothing.
    fn merchant_trade(&mut self, _merchant: u128, _deal: &village_trade::Deal, _take: &[(Pos, String, u32)], _into: &[Pos]) -> bool {
        false
    }
    /// Drops what no stockpile container had room for at `at`, in stacks the item allows. Returns how
    /// many landed; the rest is still the caller's to keep.
    fn stock_spill(&mut self, at: Pos, item: &str, n: u32) -> u32 {
        let _ = (at, item);
        n
    }
    /// #910: the smoke and sound of a cargo pod that comes down at `at`.
    fn pod_land(&mut self, at: Pos) {
        let _ = at;
    }
    /// #911: pods rise from the Launch Tubes at `tubes`.
    fn pod_launch(&mut self, tubes: &[Pos]) {
        let _ = tubes;
    }
    /// The height of the ground in a loaded column.
    fn surface(&self, x: i32, z: i32) -> Option<i32> {
        let _ = (x, z);
        None
    }
    // ---- AE2 network (NET11); a world without AE2 has none
    /// Whether the terminal at `at` is on a powered network.
    fn network_ready(&self, _at: Pos) -> bool {
        false
    }
    /// The network's plain items, seen through the terminal at `at`.
    fn network_items(&mut self, _at: Pos) -> Counts {
        Counts::new()
    }
    /// Moves up to `n` of `item` from the network into the colonist's cargo; the count moved.
    fn network_take(&mut self, _c: ColonistId, _at: Pos, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::NoStation)
    }
    /// Moves up to `n` of `item` from the colonist's cargo into the network; the count it accepted.
    fn network_put(&mut self, _c: ColonistId, _at: Pos, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::NoStorageSpace)
    }
    /// Takes up to `n` of `item` out of the network (spent on a colony purchase); the count taken.
    fn network_remove(&mut self, _at: Pos, _item: &str, _n: u32) -> u32 {
        0
    }
    /// Puts up to `n` of `item` into the network (paid to the colony); the count it accepted.
    fn network_add(&mut self, _at: Pos, _item: &str, _n: u32) -> u32 {
        0
    }
    // ---- mental breaks (MB1)
    /// Where the leader (the camp's owner) is, when online and in this world.
    fn leader_pos(&self, owner: u128) -> Option<Vec3> {
        let _ = owner;
        None
    }
    /// Whether the world is on peaceful difficulty (nobody is hurt by a colonist's blows).
    fn peaceful(&self) -> bool {
        false
    }
    /// Like [`strike`](Self::strike), with bare fists whatever the colonist holds.
    fn punch(&mut self, c: ColonistId, victim: ColonistId, damage: f32) -> bool {
        self.strike(c, victim, damage)
    }
    /// The colonist hits another colonist for `damage`; whether the blow landed.
    fn strike(&mut self, c: ColonistId, victim: ColonistId, damage: f32) -> bool {
        let _ = (c, victim, damage);
        false
    }
    /// The colonist hits the leader for `damage` under the game's own rules (difficulty, armour,
    /// creative mode); whether it landed.
    fn hit_player(&mut self, c: ColonistId, owner: u128, damage: f32) -> Result<bool, Reason> {
        let _ = (c, owner, damage);
        Err(Reason::Refused("not now".into()))
    }
    /// The colonist sets fire to the free block at `pos`.
    fn ignite(&mut self, c: ColonistId, pos: Pos) -> Result<(), Reason> {
        let _ = (c, pos);
        Err(Reason::Refused("not now".into()))
    }

    // ---- raids (RAIDS; the slice that fills each one is named)
    /// The level's day time (0 is sunrise).
    fn day_time(&self) -> u64 {
        self.time() % 24_000
    }
    /// The world's days in ticks; unlike [`World::time`] it jumps when a night is slept through.
    fn day_clock(&self) -> u64 {
        self.time()
    }
    /// The world difficulty: peaceful 0, easy 1, normal 2, hard 3.
    fn difficulty_id(&self) -> u8 {
        if self.peaceful() { 0 } else { 2 }
    }
    /// Whether any of `players` is online.
    fn any_online(&self, players: &[u128]) -> bool {
        let _ = players;
        false
    }
    /// How many of `players` are in the claim of `chunks` chunks around `heart` and not spectating.
    fn colony_players(&self, players: &[u128], heart: Pos, chunks: i32) -> u32 {
        let _ = (players, heart, chunks);
        0
    }
    /// Whether `p` is on the land of a colony other than the one whose claim centre is `own`.
    fn foreign_claim(&self, p: Pos, own: Pos) -> bool {
        let _ = (p, own);
        false
    }
    /// The biome tags at `p` the culture table reads.
    fn raid_biome(&self, p: Pos) -> raids::Biome {
        let _ = p;
        Default::default()
    }
    /// R1: spawns a raid's raider and its rider, if it has one; their UUIDs in that order.
    fn raider_spawn(&mut self, raider: &raids::Spawn) -> Vec<u128> {
        let _ = raider;
        Vec::new()
    }
    /// KIDNAP K10: spawns one turned captive as a `foundry_settlements:turned_raider`.
    fn turned_spawn(&mut self, raider: &turned::TurnedSpawn) -> Option<u128> {
        let _ = raider;
        None
    }
    /// R2: where the raider is; None when it isn't loaded.
    fn raider_pos(&self, uuid: u128) -> Option<Vec3> {
        let _ = uuid;
        None
    }
    /// R2: removes the raider (no death, no drops).
    fn raider_remove(&mut self, uuid: u128) {
        let _ = uuid;
    }
    /// R2: outlines the raider (the last few of a raid).
    fn raider_glow(&mut self, uuid: u128) {
        let _ = uuid;
    }
    /// PvP: for a moment this raider's own walk leaves the door at `door` shut, as the raider is there to break it.
    fn raider_leaves_shut(&mut self, uuid: u128, door: Pos) {
        let _ = (uuid, door);
    }
    /// R2: a raid sound (`sounds.json` id) for `players`.
    fn raid_sound(&mut self, players: &[u128], sound: &str) {
        let _ = (players, sound);
    }
    /// R2: shows or updates a raid's boss bar.
    fn raid_bar(&mut self, bar: &raids::Bar) {
        let _ = bar;
    }
    /// R2: takes a raid's boss bar down.
    fn raid_bar_remove(&mut self, key: (Pos, u64)) {
        let _ = key;
    }
    /// R5: a raid's raider as a creature `attack` can reach; None when it isn't loaded and alive.
    fn raider_creature(&self, uuid: u128) -> Option<Creature> {
        let _ = uuid;
        None
    }
    /// R3: walks the raider toward `target`.
    fn raider_walk(&mut self, uuid: u128, target: Pos, speed: f64) {
        let _ = (uuid, target, speed);
    }
    /// Moves a raider that must ignore fights (approaching or carrying off a captive).
    fn raider_carry_walk(&mut self, uuid: u128, target: Pos, speed: f64) {
        self.raider_walk(uuid, target, speed);
    }
    /// R3: walks the raider by its camp fires; it only chases what comes close.
    fn raider_stroll(&mut self, uuid: u128, target: Pos, speed: f64) {
        let _ = (uuid, target, speed);
    }
    /// R3: where the raider's attack target is.
    fn raider_foe(&self, uuid: u128) -> Option<Vec3> {
        let _ = uuid;
        None
    }
    /// R3: breaks the block at `pos` (`drop`: its items fall); false when it stays.
    fn raider_break(&mut self, pos: Pos, drop: bool) -> bool {
        let _ = (pos, drop);
        false
    }
    /// R3: hurts the raider (a stuck raider's last resort).
    fn raider_hurt(&mut self, uuid: u128, amount: f32) {
        let _ = (uuid, amount);
    }
    /// R3: the block's destroy speed (`getDestroySpeed`); None where unknown.
    fn hardness(&self, pos: Pos) -> Option<f32> {
        let _ = pos;
        None
    }
    /// R4: the raider's current and maximum health.
    fn raider_health(&self, uuid: u128) -> Option<(f32, f32)> {
        let _ = uuid;
        None
    }
    /// R4: hits captured synchronously for this raider since the last check.
    fn raider_hits(&mut self, uuid: u128) -> Vec<downed_fate::HitCtx> {
        let _ = uuid;
        Vec::new()
    }
    /// #93: a blow for the op hit overlay.
    fn hit_report(&mut self, report: &body_armour::HitReport) {
        let _ = report;
    }
    /// #218: whether the raider's body (pain, blood loss, a lost leg) keeps it from standing.
    fn raider_body_down(&mut self, uuid: u128) -> bool {
        let _ = uuid;
        false
    }
    /// R4: downs the raider (no AI, lying) or lets it up.
    fn raider_down(&mut self, uuid: u128, down: bool) {
        let _ = (uuid, down);
    }
    /// MECHS: stops a shocked construct where it stands, or lets it go on.
    fn construct_halt(&mut self, uuid: u128, halt: bool) {
        let _ = (uuid, halt);
    }
    /// R4: kills the raider (the death hook, corpse and drops follow).
    fn raider_kill(&mut self, uuid: u128) {
        let _ = uuid;
    }
    /// R4: what the surroundings may do to the raider: nothing while it waits, else never below `floor`.
    fn raider_rules(&mut self, uuid: u128, walking: bool, floor: f32) {
        let _ = (uuid, walking, floor);
    }
    /// R4: Speed II for `ticks`.
    fn raider_speed(&mut self, uuid: u128, ticks: i32) {
        let _ = (uuid, ticks);
    }
    /// R4: the raider takes up a downed ally; false when either is gone.
    fn raider_carry(&mut self, carrier: u128, ally: u128) -> bool {
        let _ = (carrier, ally);
        false
    }
    /// R4: dismounts a carried ally when its carrier falls or it heals.
    fn raider_dismount(&mut self, ally: u128) {
        let _ = ally;
    }
    /// R4: takes up to `stacks` whole stacks out of the stockpile container at `at`, as `(item, count)`.
    fn raider_loot(&mut self, at: Pos, stacks: usize) -> Vec<(String, u32)> {
        let _ = (at, stacks);
        Vec::new()
    }
    // RAIDS-R4B: equips or clears a raider's off-hand item (torch carriers).
    fn raider_offhand(&mut self, uuid: u128, item: Option<&str>) {
        let _ = (uuid, item);
    }
    /// #582: a light beside a weapon takes two working hands.
    fn raider_both_hands(&self, uuid: u128) -> bool {
        let _ = uuid;
        true
    }
    /// R6: keeps the captive with the raider carrying it; false when either is gone.
    fn kidnap_carry(&mut self, carrier: u128, captive: ColonistId) -> bool {
        let _ = (carrier, captive);
        false
    }
    /// R6: sets a carried captive back down where they are.
    fn kidnap_drop(&mut self, captive: ColonistId) {
        let _ = captive;
    }
    // KIDNAP (begin)
    fn managers_online(&self, perms: &permissions::Permissions, owner: u128) -> bool {
        let managers = perms.managers(owner);
        self.any_online(&managers)
    }
    fn world_seed(&self) -> u64 {
        0
    }
    /// K7a: whether any non-spectator overworld player is within `radius` blocks of `pos`, at any height.
    fn player_within(&self, pos: Pos, radius: f64) -> bool {
        let _ = (pos, radius);
        false
    }
    /// Like [`World::player_within`], with the height counted.
    fn player_near(&self, pos: Pos, radius: f64) -> bool {
        let _ = (pos, radius);
        false
    }
    /// K7a: position of an online non-spectator overworld player; `None` if offline, elsewhere, or spectating.
    fn player_pos(&self, player: u128) -> Option<Vec3> {
        let _ = player;
        None
    }
    /// #85: a player of this world who can be fought (online, survival or adventure), as a creature.
    fn player_foe(&self, player: u128) -> Option<Creature> {
        let _ = player;
        None
    }
    /// K7a: whether `pos` holds a block entity (never overwritten when building an outpost).
    fn has_block_entity(&self, pos: Pos) -> bool {
        let _ = pos;
        false
    }
    /// K7a: spawns a tagged outpost guard with `raid_mods` gear; its entity UUID.
    fn outpost_spawn_guard(&mut self, camp_center: Pos, record_id: u32, spawn: &raids::Spawn) -> Option<u128> {
        let _ = (camp_center, record_id, spawn);
        None
    }
    /// K7a: spawns a tagged outpost captive entity in the cage (no AI/trading, locator range 512); its UUID.
    fn outpost_spawn_captive(&mut self, camp_center: Pos, record_id: u32, name: &str, at: Vec3, downed: bool) -> Option<u128> {
        let _ = (camp_center, record_id, name, at, downed);
        None
    }
    /// K7a: enables (`free = true`) or disables AI on a captive entity when freed for escort.
    fn outpost_set_captive_free(&mut self, uuid: u128, free: bool) {
        let _ = (uuid, free);
    }
    /// K7b: spawns a hostile betrayed sleeper as a `turned_raider` keeping their gear; its entity UUID.
    fn spawn_betrayed_sleeper(&mut self, camp_center: Pos, colonist_uuid: u128, spawn: &turned::TurnedSpawn) -> Option<u128> {
        let _ = (camp_center, colonist_uuid, spawn);
        None
    }
    /// K7a: removes outpost tags from an escorted captive entity once it rejoins the colony roster.
    fn outpost_clear_tags(&mut self, uuid: u128) {
        let _ = uuid;
    }
    /// K4: sets a loaded colonist's entity scale (0.5 while a child, 1.0 as an adult).
    fn set_child_scale(&mut self, c: ColonistId, child: bool) {
        let _ = (c, child);
    }
    // KIDNAP (end)

    // ---- FIRE-F5: what burning containers hold
    /// The stacks the block at `p` itself holds (of a double chest, only that half's slots).
    fn stored_stacks(&self, p: Pos) -> Vec<fire_aftermath::Stored> {
        let _ = p;
        Vec::new()
    }
    /// Destroys up to `n` of the stack in `slot` of the container at `p`; how many went.
    fn burn_stack(&mut self, p: Pos, slot: usize, n: u32) -> u32 {
        let _ = (p, slot, n);
        0
    }
    /// Whether the item is in the item tag `tag`.
    /// None for an unknown banner pattern; Some(None) when it needs no pattern item, else the item it needs.
    fn banner_pattern(&self, pattern: &str) -> Option<Option<String>> {
        let _ = pattern;
        None
    }
    /// How colonists order pieces of armour; the higher is worn.
    fn armour_rank(&self, item: &str) -> u32 {
        armour_data::shipped().rank(item)
    }
    fn registered_melee_rank(&self, _item: &str) -> Option<u32> {
        None
    }

    fn item_in_tag(&self, item: &str, tag: &str) -> bool {
        let _ = (item, tag);
        false
    }
    /// Whether the game has an item tag of this name.
    fn item_tag_exists(&self, _tag: &str) -> bool {
        false
    }
    /// Whether crafting with `item` leaves something behind, as a bucket or a bottle.
    fn leaves_container(&self, _item: &str) -> bool {
        false
    }
    /// Drops one `item` where the block at `p` was.
    fn drop_item(&mut self, p: Pos, item: &str) -> bool {
        let _ = (p, item);
        false
    }
    /// Lays up to `n` of `item` from a colonist's cargo on the ground at `at`, the stacks as they are; how many.
    fn drop_cargo(&mut self, _c: ColonistId, _at: Pos, _item: &str, _n: u32) -> Result<u32, Reason> {
        Err(Reason::Refused("cannot drop items".into()))
    }
    // ---- end FIRE-F5

    // ---- fire (FIRE-F1; the adapter's half is F2's)
    /// Whether the block at `p` is in the block tag `tag`.
    fn block_in_tag(&self, p: Pos, tag: &str) -> bool {
        let _ = (p, tag);
        false
    }
    /// The block at `p`'s vanilla fire odds `(ignite, burn)`; `None` where unknown.
    fn fire_odds(&self, p: Pos) -> Option<(i32, i32)> {
        let _ = p;
        None
    }
    /// Whether the cell is water or holds some.
    fn is_water(&self, p: Pos) -> bool {
        matches!(self.block_id(p).as_deref(), Some("minecraft:water" | "minecraft:bubble_column")) || self.property(p, "waterlogged").is_some_and(|v| v == "true")
    }
    /// Rain or snow falling into the cell at `p`.
    fn rain_on(&self, p: Pos) -> Option<fire_weather::Precip> {
        let sky = self.weather(p);
        if !(sky.raining && sky.precipitation && self.open_sky(p)) {
            return None;
        }
        Some(if sky.temperature < 0.15 { fire_weather::Precip::Snow } else { fire_weather::Precip::Rain })
    }
    /// Whether fire at `p` advances now: loaded, and a player within the game rule's fire radius.
    fn fire_ticking(&self, p: Pos) -> bool {
        self.block(p) != BlockView::Unloaded
    }
    /// Shows the fire on `fuel`: puts (or finds) a vanilla fire block in a free cell beside it (above
    /// first, then the sides) and says where; `None` where none can stand.
    fn ignite_visual(&mut self, fuel: Pos) -> Option<Pos> {
        let _ = fuel;
        None
    }
    /// Takes the fire block at `at` away.
    fn clear_fire(&mut self, at: Pos) {
        if self.clear_block(at, "minecraft:fire").is_err() {
            let _ = self.clear_block(at, "minecraft:soul_fire");
        }
    }
    /// Removes the burnt-out `block` at `pos` without drops (both halves of beds, doors, tall plants);
    /// whether it did.
    fn burn_away(&mut self, pos: Pos, block: &str) -> bool {
        let _ = (pos, block);
        false
    }
    /// Turns the TNT block at `pos` into primed TNT; whether it did.
    fn prime_tnt(&mut self, pos: Pos) -> bool {
        let _ = pos;
        false
    }

    // ---- ANIMALS (S0): `crate::engine` answers each from `engine::animals`.
    /// The data-map values of a kind; `None` when it is not tameable.
    fn animal_def(&self, _kind: &str) -> Option<animals::data::AnimalDef> {
        None
    }
    /// The saved data of a loaded animal.
    fn animal_data(&self, _handle: u64) -> Option<animals::AnimalData> {
        None
    }
    fn set_animal_data(&mut self, _handle: u64, _data: &animals::AnimalData) -> bool {
        false
    }
    /// The next blow on `handle` kills with no knock-out roll; `corpse` says whether a body stays.
    fn mark_kill(&mut self, _handle: u64, _corpse: bool) {}
    /// One taming attempt with a carried `item` (`sure`: it can't fail); whether it was won over.
    fn tame_animal(&mut self, _c: ColonistId, _handle: u64, _item: &str, _sure: bool) -> Result<bool, Reason> {
        Err(Reason::Refused("interactions unsupported".into()))
    }
    /// One training attempt with a carried `item`; whether the step was learnt.
    fn train_animal(&mut self, _c: ColonistId, _handle: u64, _item: &str, _trainable: animals::Trainable) -> Result<bool, Reason> {
        Err(Reason::Refused("interactions unsupported".into()))
    }
    fn feed_animal(&mut self, _c: ColonistId, _handle: u64, _item: &str) -> Result<(), Reason> {
        Err(Reason::Refused("interactions unsupported".into()))
    }
    /// Takes up to `count` carried `item` for the trough or feeding spot at `pos`; how many went in.
    fn stock_feed(&mut self, _c: ColonistId, _pos: Pos, _item: &str, _count: u32) -> Result<u32, Reason> {
        Err(Reason::Refused("interactions unsupported".into()))
    }
    /// Takes product number `product` of the kind's data into cargo.
    fn gather_product(&mut self, _c: ColonistId, _handle: u64, _product: u8, _item: &str) -> Result<(), Reason> {
        Err(Reason::Refused("interactions unsupported".into()))
    }
    fn leash_animal(&mut self, _c: ColonistId, _handle: u64, _on: bool) -> Result<(), Reason> {
        Err(Reason::Refused("interactions unsupported".into()))
    }
    /// Whether the colonist still has the animal on its lead.
    fn holds_lead(&self, _c: ColonistId, _handle: u64) -> bool { true }
    /// Where the animal is now; `None` leaves the last scan to answer.
    fn creature_pos(&self, _handle: u64) -> Option<Vec3> { None }
    /// The doors and gates the colonist's walk opened and has not shut; the caller shuts them.
    fn take_opened_ways(&mut self, _c: ColonistId) -> Vec<Pos> { Vec::new() }
    /// Orders an animal that is on no lead to walk to `to`; its own goals may replace the order.
    fn walk_animal(&mut self, _handle: u64, _to: Pos) {}
    /// Whether the animal is on a lead, or fights, hauls or rescues now.
    fn animal_busy(&self, _handle: u64) -> bool { false }
    /// Shuts a door or gate; false while it is not loaded.
    fn shut_way(&mut self, _p: Pos) -> bool { true }
    /// Whether a colonist, and no player, shut the way at `p` within the last few ticks.
    fn shut_by_colonist(&self, _p: Pos) -> bool { false }
    /// Opens a gate; false while it is not loaded.
    fn open_way(&mut self, _p: Pos) -> bool { false }
    fn slaughter_animal(&mut self, _c: ColonistId, _handle: u64) -> Result<(), Reason> {
        Err(Reason::Refused("interactions unsupported".into()))
    }
    /// Lifts the animal (`to` none) or sets it down at `to`.
    fn carry_animal(&mut self, _c: ColonistId, _handle: u64, _to: Option<Pos>) -> Result<(), Reason> {
        Err(Reason::Refused("interactions unsupported".into()))
    }
    /// Butchers the body at `handle`: `factor` of its drops land at `table`.
    fn butcher_animal(&mut self, _c: ColonistId, _handle: u64, _table: Pos, _factor: f32) -> Result<(), Reason> {
        Err(Reason::Refused("interactions unsupported".into()))
    }
    /// Keeps the animal within `radius` of a centre, or frees it.
    fn restrict_animal(&mut self, _handle: u64, _area: Option<(Pos, i32)>) {}
    /// Wild again: tags, data and restrictions go.
    fn release_animal(&mut self, _handle: u64) {}
    // MOBS P1: pack animals and caravan animals.
    fn pack_load(&mut self, _handle: u64, _from: Pos, _item: &str, _count: u32) -> Result<u32, Reason> {
        Err(Reason::Refused("pack load unsupported".into()))
    }
    fn pack_unload(&mut self, _handle: u64, _to: Pos) -> Result<u32, Reason> {
        Err(Reason::Refused("pack unload unsupported".into()))
    }
    fn is_desert(&self, _pos: Pos) -> bool {
        false
    }
    /// The land at `p` for a caravan route: the loaded biome, else the generator's; `None` where unknown.
    fn terrain_at(&self, _p: Pos) -> Option<caravan::Terrain> {
        None
    }
    /// Puts a chest on a loaded pack animal or takes it off again; true when that state holds now.
    fn set_saddlebags(&mut self, _uuid: u128, _on: bool) -> bool {
        false
    }
    /// Walks an expedition's pack animal toward `to`, or puts it there.
    fn escort_animal(&mut self, _uuid: u128, _to: Vec3, _place: bool) {}
    /// Where a loaded pack animal stands.
    fn animal_pos(&self, _uuid: u128) -> Option<Vec3> {
        None
    }
    /// Force-loads or releases the chunk of `at`; true when that changed anything.
    fn hold_chunk(&mut self, _at: Pos, _hold: bool) -> bool {
        false
    }
    /// Keeps the loaded entity `uuid` whole and takes it out of the world; false when it is not loaded.
    fn stow_entity(&mut self, _uuid: u128) -> bool {
        false
    }
    /// Puts entity `uuid` at `at`, the one still in the world or else the kept one; false to try again.
    fn restore_entity(&mut self, _uuid: u128, _at: Vec3) -> bool {
        false
    }
    fn spawn_caravan_animal(&mut self, _kind: &str, _at: Vec3, _leader: u128) -> Result<u128, ()> {
        Err(())
    }
    fn colony_golems(&self, _colony_id: u32, _claim: &claims::Claim) -> Vec<(u64, String, Vec3, f32, f32)> {
        Vec::new()
    }
    fn build_golem(&mut self, _c: ColonistId, _colony_id: u32, _claim: &claims::Claim, _kind: mobs::GolemKind, _pos: Pos) -> Result<(), Reason> {
        Err(Reason::Refused("golem building unsupported".into()))
    }
    fn repair_golem(&mut self, _c: ColonistId, _target: u64, _amount: f32) -> Result<(), Reason> {
        Err(Reason::Refused("golem repair unsupported".into()))
    }
}

/// Squared distance from an entity position to a block centre.
pub fn dist2(a: Vec3, b: Pos) -> f64 {
    let dx = a[0] - (b[0] as f64 + 0.5);
    let dy = a[1] - b[1] as f64;
    let dz = a[2] - (b[2] as f64 + 0.5);
    dx * dx + dy * dy + dz * dz
}

/// Coarse distance between blocks, for ranking.
pub fn manhattan(a: Pos, b: Pos) -> u32 {
    (a[0] - b[0]).unsigned_abs() + (a[1] - b[1]).unsigned_abs() + (a[2] - b[2]).unsigned_abs()
}

/// Hunger restored by foods a cook makes or a stockpile holds (legacy integer values; see `core::food` for rebalanced values).
pub fn nutrition(item: &str) -> Option<u32> {
    food::colonist_nutrition(item, false).map(|n| n.round().max(1.0) as u32)
}

/// Raw foods a cook smelts, and what they become (vanilla and survival crop smoker/furnace recipes).
pub const COOKABLE: [(&str, &str); 10] = [
    ("minecraft:potato", "minecraft:baked_potato"),
    ("minecraft:beef", "minecraft:cooked_beef"),
    ("minecraft:porkchop", "minecraft:cooked_porkchop"),
    ("minecraft:chicken", "minecraft:cooked_chicken"),
    ("minecraft:mutton", "minecraft:cooked_mutton"),
    ("minecraft:cod", "minecraft:cooked_cod"),
    ("minecraft:salmon", "minecraft:cooked_salmon"),
    ("foundry_settlements:rice", "foundry_settlements:rice_bowl"),
    ("foundry_settlements:corn", "foundry_settlements:roasted_corn"),
    ("foundry_settlements:soybean", "foundry_settlements:soybean_stew"),
];

/// Furnace fuels a cook uses, in the order it prefers them.
pub const FUELS: [&str; 5] = ["minecraft:coal", "minecraft:charcoal", "minecraft:oak_log", "minecraft:oak_planks", animals::volatile_oil::VOLATILE_OIL];

/// Crops a grower plants: seed item, crop block.
pub const CROPS: [(&str, &str); 11] = [
    ("minecraft:wheat_seeds", "minecraft:wheat"),
    ("minecraft:potato", "minecraft:potatoes"),
    ("minecraft:carrot", "minecraft:carrots"),
    ("minecraft:beetroot_seeds", "minecraft:beetroots"),
    ("foundry_settlements:rice_seeds", "foundry_settlements:rice"),
    ("foundry_settlements:corn_seeds", "foundry_settlements:corn"),
    ("foundry_settlements:strawberry_seeds", "foundry_settlements:strawberry"),
    ("foundry_settlements:soybean_seeds", "foundry_settlements:soybean"),
    ("foundry_settlements:healing_herb_seeds", "foundry_settlements:healing_herb"),
    ("foundry_settlements:brimleaf_seeds", "foundry_settlements:brimleaf"),
    ("foundry_settlements:calming_herb_seeds", "foundry_settlements:calming_herb"),
];

// RC2 traders and RC3 events.
pub mod events;
pub mod wild;
pub mod weather_events;
pub mod ash_fall;
pub mod traders;
pub mod fertility;
pub mod hydroponics;
pub mod airship_trader;
pub mod comms;
pub mod orbital_trade;
pub mod pod_launcher;
pub mod titles;
pub mod village_trade;

#[cfg(test)]
mod trade_tests;
