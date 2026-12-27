//! Traders (RC2), after the colony sim's Trade page: caravans arrive on a seeded schedule (about five a
//! 60-day year, six or more days apart, none in the first five days; a friendly neighbourhood sends
//! more), a lead trader the player talks to (`/foundry trade`), the colony sells at 60% of an item's
//! value and buys at 140% (better with the talker's skill), the trader's purse is limited, and the
//! currency is Foundry silver (the stockpile is the treasury). Four kinds of caravan: bulk goods, a
//! combat supplier, exotic wares, a slaver (sells captives into a free prison cell, where the warden
//! can recruit them: the `jail.rs` path). Some visitors can be hired.
//!
//! Traders walk in from the colony's edge as `colonist` entities that are no colonists (the adapter's
//! `guest_*` methods), like the prisoners' entities. Everything here is plain Rust over the `World`
//! trait and is unit-tested with a mock (`trade_tests.rs`).

use std::collections::{BTreeMap, HashSet};

use super::camp::{Camp, ZoneKind};
use super::events::{self, EventState, Guest, Role};
use super::factions::{Status, visit_chance};
use super::inspirations::TRADE_BONUS;
use super::jail::{JailEvent, PRISONER_SOLD};
use super::prison;
use super::recreation::roll;
use super::stock::Category;
use super::{BlockView, ColonistId, Counts, Line, Pos, Vec3, World, dist2, hazard, short};
use crate::line;
use super::utility_gear::Gear;
use serde::{Deserialize, Serialize};

/// One day in ticks.
pub const DAY: u64 = 24_000;
/// A trading year.
pub const YEAR_DAYS: u64 = 60;
/// No caravan comes before this many days of colony life.
pub const FIRST_DAY: u64 = 5;
/// Caravans are at least this many days apart.
pub const MIN_GAP_DAYS: u64 = 6;
/// How long a caravan stays.
pub const STAY: u64 = DAY;
pub use super::silver::{EMERALD, SILVER};
/// The colony sells to a trader at this share of the value, and buys from one at this multiple.
pub const SELL_MULT: f64 = 0.6;
pub const BUY_MULT: f64 = 1.4;
pub const FURNITURE_SELL_MULT: f64 = 0.7;
pub const SCULPTURE_SELL_MULT: f64 = 1.1;
pub const WEAPON_SELL_MULT: f64 = 0.2;
/// Ticks between the trade and guest passes.
pub const SCAN: u64 = 20;

/// What a caravan brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Bulk,
    Combat,
    Exotic,
    Slaver,
    TaxCollector,
    Airship,
}

impl Kind {
    /// The kinds caravans come as; the tax collector and the airship only come by their events.
    pub const ALL: [Kind; 4] = [Kind::Bulk, Kind::Combat, Kind::Exotic, Kind::Slaver];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Bulk => "bulk",
            Kind::Combat => "combat",
            Kind::Exotic => "exotic",
            Kind::Slaver => "slaver",
            Kind::TaxCollector => "tax_collector",
            Kind::Airship => "airship",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(s))
    }

    pub fn title(self) -> Line {
        match self {
            Kind::Bulk => line!("trader.foundry_settlements.bulk", "Bulk goods"),
            Kind::Combat => line!("trader.foundry_settlements.combat", "Combat supplier"),
            Kind::Exotic => line!("trader.foundry_settlements.exotic", "Exotic merchant"),
            Kind::Slaver => line!("trader.foundry_settlements.slaver", "Slaver"),
            Kind::TaxCollector => line!("trader.foundry_settlements.tax_collector", "Tax collector"),
            Kind::Airship => line!("trader.foundry_settlements.airship", "Sky-merchant"),
        }
    }

    /// Silver the trader carries.
    pub fn purse(self, r: u64) -> u32 {
        let (lo, span): (u32, u32) = match self {
            Kind::Bulk => (800, 600),
            Kind::Combat => (600, 500),
            Kind::Exotic => (1_600, 1_000),
            Kind::Slaver => (1_000, 800),
            Kind::TaxCollector => (1_200, 800),
            Kind::Airship => (2_000, 1_200),
        };
        lo + (r % span as u64) as u32
    }

    /// What this kind may offer: item and lot size.
    pub fn pool(self) -> &'static [(&'static str, u32)] {
        match self {
            Kind::TaxCollector => &[],
            Kind::Bulk => &[
                ("minecraft:wheat", 16),
                ("minecraft:bread", 8),
                ("minecraft:oak_log", 16),
                ("minecraft:cobblestone", 32),
                ("minecraft:iron_ingot", 8),
                ("minecraft:coal", 16),
                ("minecraft:leather", 8),
                ("minecraft:string", 8),
                ("minecraft:white_wool", 8),
                ("minecraft:cooked_beef", 8),
                ("minecraft:carrot", 16),
                ("minecraft:potato", 16),
                ("minecraft:copper_ingot", 8),
                ("minecraft:redstone", 8),
                ("foundry_settlements:herbal_medicine", 4),
                ("foundry_settlements:rice_seeds", 8),
                ("foundry_settlements:corn_seeds", 8),
                ("foundry_settlements:strawberry_seeds", 8),
                ("foundry_settlements:soybean_seeds", 8),
                ("foundry_settlements:healing_herb_seeds", 8),
                ("foundry_settlements:brimleaf_seeds", 8),
                ("foundry_settlements:calming_herb_seeds", 8),
                ("foundry_settlements:hearth_ale", 8),
            ],
            Kind::Combat => &[
                ("minecraft:iron_sword", 1),
                ("minecraft:bow", 1),
                ("minecraft:arrow", 16),
                ("minecraft:iron_helmet", 1),
                ("minecraft:iron_chestplate", 1),
                ("minecraft:iron_leggings", 1),
                ("minecraft:iron_boots", 1),
                ("minecraft:shield", 1),
                ("minecraft:crossbow", 1),
                ("minecraft:golden_apple", 1),
                ("minecraft:iron_axe", 1),
                ("minecraft:diamond_sword", 1),
                ("minecraft:cooked_beef", 8),
                ("foundry_settlements:medicine", 2),
                ("foundry_settlements:ward_belt", 1),
                ("foundry_settlements:smoke_satchel", 1),
            ],
            Kind::Exotic | Kind::Airship => &[
                ("minecraft:diamond", 1),
                ("minecraft:ender_pearl", 2),
                ("minecraft:name_tag", 1),
                ("minecraft:saddle", 1),
                ("minecraft:golden_apple", 1),
                ("minecraft:enchanted_golden_apple", 1),
                ("minecraft:totem_of_undying", 1),
                ("minecraft:netherite_scrap", 1),
                ("minecraft:experience_bottle", 4),
                ("minecraft:honey_bottle", 2),
                ("minecraft:slime_ball", 4),
                ("foundry_settlements:medicine", 2),
                ("foundry_settlements:advanced_medicine", 1),
                ("foundry_settlements:feverbane", 2),
                ("foundry_settlements:everflame_elixir", 1),
            ],
            Kind::Slaver => &[
                ("minecraft:iron_sword", 1),
                ("minecraft:arrow", 16),
                ("minecraft:bread", 8),
                ("minecraft:iron_chestplate", 1),
                ("minecraft:leather", 8),
                ("minecraft:crossbow", 1),
            ],
        }
    }

    pub fn accepted_categories(self) -> &'static [Category] {
        match self {
            Kind::TaxCollector => &[],
            Kind::Bulk => &[Category::Food, Category::Materials, Category::Medicine, Category::Misc],
            Kind::Combat => &[Category::Weapons, Category::Apparel, Category::Medicine, Category::Food],
            Kind::Exotic | Kind::Airship => &[Category::Materials, Category::Medicine, Category::BodyParts, Category::Misc, Category::Food],
            Kind::Slaver => &[Category::Weapons, Category::Apparel, Category::Food, Category::Materials],
        }
    }

    pub fn accepts_item(self, item: &str) -> bool {
        if item == SILVER || value(item).is_none() {
            return false;
        }
        if self == Kind::TaxCollector {
            return matches!(item, "minecraft:gold_ingot" | "minecraft:gold_nugget" | "minecraft:gold_block" | "minecraft:raw_gold");
        }
        if is_precious(item) || is_sculpture(item) {
            return true;
        }
        if self.pool().iter().any(|(id, _)| *id == item) {
            return true;
        }
        self.accepted_categories().contains(&Category::of(item))
    }

    pub fn accepts_prisoners(self) -> bool {
        matches!(self, Kind::Slaver | Kind::TaxCollector)
    }

    pub fn accepts_animals(self) -> bool {
        matches!(self, Kind::Bulk | Kind::Exotic | Kind::Slaver)
    }
}

pub fn is_sculpture(item: &str) -> bool {
    short(item).starts_with("sculpture_")
}

pub fn is_weapon(item: &str) -> bool {
    let s = short(item);
    Category::of(item) == Category::Weapons || (s.ends_with("_axe") && !s.ends_with("_pickaxe"))
}

pub fn is_furniture(item: &str) -> bool {
    let s = short(item);
    matches!(
        s,
        "dining_table"
            | "sculptors_table"
            | "butcher_table"
            | "ice_box"
            | "animal_bed"
            | "medium_animal_bed"
            | "large_animal_bed"
            | "feed_trough"
            | "bookshelf"
            | "lectern"
            | "crafting_table"
            | "loom"
            | "cartography_table"
            | "smithing_table"
            | "chest"
            | "barrel"
    ) || s.ends_with("_bed")
        || s.ends_with("_table")
        || s.ends_with("_chair")
        || s.ends_with("_bench")
        || s.ends_with("_stool")
}

pub fn is_precious(item: &str) -> bool {
    if item == SILVER {
        return false;
    }
    let s = short(item);
    matches!(s, "gold_ingot" | "gold_nugget" | "gold_block" | "raw_gold" | "silver_ingot" | "silver_nugget" | "silver_block" | "raw_silver")
        || (s.contains("silver") && !s.contains("silverfish"))
}

pub fn sell_kind_mult(item: &str) -> f64 {
    if is_sculpture(item) {
        SCULPTURE_SELL_MULT
    } else if is_weapon(item) {
        WEAPON_SELL_MULT
    } else if is_furniture(item) {
        FURNITURE_SELL_MULT
    } else {
        1.0
    }
}

/// An item's value in silver; `None`: the trader won't take it.
pub fn value(item: &str) -> Option<u32> {
    let item = parse_book_move(item).map_or(item, |(id, _, _)| id);
    listed(item).or_else(|| super::goods::value(item))
}

/// The items priced by hand or by their ore row.
pub fn listed(item: &str) -> Option<u32> {
    Some(match item {
        SILVER => return None,
        EMERALD => super::silver::PER_EMERALD,
        "minecraft:cobblestone" => 1,
        "minecraft:wheat"
        | "minecraft:carrot"
        | "minecraft:potato"
        | "minecraft:bone"
        | "foundry_settlements:hive_jelly"
        | "foundry_settlements:rice"
        | "foundry_settlements:corn"
        | "foundry_settlements:soybean"
        | "foundry_settlements:rice_seeds"
        | "foundry_settlements:corn_seeds"
        | "foundry_settlements:strawberry_seeds"
        | "foundry_settlements:soybean_seeds"
        | "foundry_settlements:healing_herb_seeds"
        | "foundry_settlements:brimleaf_seeds"
        | "foundry_settlements:calming_herb_seeds" => 2,
        "foundry_settlements:brimleaf" => 3,
        "foundry_settlements:hearth_mash" => 4,
        "foundry_settlements:hearth_ale" | "foundry_settlements:brimleaf_tea" => 12,
        "foundry_settlements:haze_roll" => 16,
        "foundry_settlements:sunpetal" => 30,
        "foundry_settlements:glimmer_dust" => 40,
        "foundry_settlements:spark_tonic" => 55,
        "foundry_settlements:feverbane" => 70,
        "foundry_settlements:vigor_draught" => 160,
        "foundry_settlements:everflame_elixir" => 600,
        "minecraft:apple" | "minecraft:oak_log" | "foundry_settlements:strawberry" | "minecraft:sugar" | "minecraft:brown_mushroom" | "minecraft:red_mushroom" => 3,
        "minecraft:spider_eye" | "foundry_settlements:healing_herb" | "foundry_settlements:calming_herb" => 4,
        "minecraft:string" | "minecraft:white_wool" | "minecraft:bread" | "foundry_settlements:rice_bowl" => 5,
        "minecraft:coal" | "minecraft:redstone" | "minecraft:gunpowder" | "minecraft:glowstone_dust" | "minecraft:lapis_lazuli" | "foundry_settlements:roasted_corn" => 6,
        "minecraft:cooked_beef" | "minecraft:cooked_porkchop" | "minecraft:cooked_mutton" | "minecraft:leather" | "minecraft:copper_ingot" | "minecraft:slime_ball" | "foundry_settlements:soybean_stew" => 8,
        "minecraft:cooked_chicken" => 6,
        "minecraft:arrow" => 2,
        "minecraft:iron_ingot" | "minecraft:honey_bottle" => 15,
        "minecraft:gold_ingot" | "minecraft:book" => 30,
        "minecraft:gold_nugget" => 4,
        "minecraft:raw_gold" => 25,
        "minecraft:gold_block" => 270,
        "foundry_settlements:sculpture_small" => 120,
        "foundry_settlements:sculpture_large" => 240,
        "foundry_settlements:sculpture_grand" => 500,
        "foundry_settlements:dining_table" | "minecraft:bookshelf" => 30,
        "foundry_settlements:sculptors_table" => 40,
        "foundry_settlements:butcher_table" => 35,
        "foundry_settlements:ice_box" => 45,
        "foundry_settlements:animal_bed" | "minecraft:chest" | "minecraft:barrel" => 20,
        "foundry_settlements:medium_animal_bed" => 35,
        "foundry_settlements:large_animal_bed" => 60,
        i if short(i).ends_with("_bed") => 35,
        "minecraft:experience_bottle" => 40,
        "minecraft:shield" => 45,
        "minecraft:bow" => 40,
        "minecraft:iron_sword" | "minecraft:iron_boots" | "minecraft:name_tag" | "minecraft:iron_pickaxe" => 50,
        "minecraft:iron_axe" => 55,
        "minecraft:iron_helmet" | "minecraft:crossbow" | "minecraft:ender_pearl" => 60,
        "minecraft:saddle" => 70,
        "minecraft:iron_leggings" => 90,
        "minecraft:iron_chestplate" => 100,
        "minecraft:diamond" => 120,
        "minecraft:golden_apple" => 150,
        "minecraft:globe_banner_pattern" => 114,
        "minecraft:enchanted_book" => 228,
        "minecraft:diamond_sword" => 280,
        "minecraft:netherite_scrap" => 400,
        "minecraft:totem_of_undying" => 500,
        "minecraft:enchanted_golden_apple" => 600,
        "foundry_settlements:herbal_medicine" => 55,
        "foundry_settlements:medicine" => 150,
        "foundry_settlements:advanced_medicine" => 400,
        // About 900 silver to buy (640 x 1.4).
        i if RELIC_PARTS.contains(&i) => RELIC_VALUE,
        // Revival serum: ~1400 silver to buy, rarer and pricier than relic parts.
        i if i == super::revival::SERUM_ITEM => REVIVAL_SERUM_VALUE,
        STARFALL_SHELL => STARFALL_VALUE,
        "foundry_settlements:smoke_satchel" => 45,
        "foundry_settlements:ward_belt" => 180,
        "foundry_settlements:stun_arc_rod" | "foundry_settlements:frenzy_rod" => 420,
        "foundry_settlements:triple_blast_launcher" | "foundry_settlements:siege_launcher" => 520,
        _ => return super::ores::trade_value(item),
    })
}

/// One exotic caravan in this many brings a rod.
pub const ROD_ONE_IN: u64 = 10;
/// One combat supplier in this many brings a launcher.
pub const LAUNCHER_ONE_IN: u64 = 10;

/// What a relic part is worth, in value units.
const RELIC_VALUE: u32 = 640;
/// The relic parts (`bionics`): only an exotic merchant ever has one.
pub const RELIC_PARTS: [&str; 3] = ["foundry_settlements:relic_arm", "foundry_settlements:relic_leg", "foundry_settlements:relic_eye"];
/// One exotic caravan in this many brings a relic part.
pub const RELIC_ONE_IN: u64 = 8;
/// What a revival serum is worth, in value units (~1400 silver to buy at level 1).
const REVIVAL_SERUM_VALUE: u32 = 1000;
/// One exotic caravan in this many brings a revival serum (rarer than relic parts).
pub const REVIVAL_SERUM_ONE_IN: u64 = 12;
/// DEF3: a mortar shell nobody can make; only an exotic merchant ever has one.
pub const STARFALL_SHELL: &str = "foundry_settlements:starfall_shell";
const STARFALL_VALUE: u32 = 900;
/// One exotic caravan in this many brings a starfall shell.
pub const STARFALL_ONE_IN: u64 = 10;
pub const ENCHANTED_BOOK: &str = "minecraft:enchanted_book";
pub const GLOBE_PATTERN: &str = "minecraft:globe_banner_pattern";

/// Vanilla enchantments an exotic caravan's book can carry, with their max level.
pub const BOOK_ENCHANTS: &[(&str, u32)] = &[
    ("minecraft:mending", 1),
    ("minecraft:unbreaking", 3),
    ("minecraft:efficiency", 5),
    ("minecraft:fortune", 3),
    ("minecraft:silk_touch", 1),
    ("minecraft:sharpness", 5),
    ("minecraft:smite", 5),
    ("minecraft:bane_of_arthropods", 5),
    ("minecraft:looting", 3),
    ("minecraft:fire_aspect", 2),
    ("minecraft:knockback", 2),
    ("minecraft:sweeping_edge", 3),
    ("minecraft:protection", 4),
    ("minecraft:fire_protection", 4),
    ("minecraft:blast_protection", 4),
    ("minecraft:projectile_protection", 4),
    ("minecraft:feather_falling", 4),
    ("minecraft:respiration", 3),
    ("minecraft:aqua_affinity", 1),
    ("minecraft:thorns", 3),
    ("minecraft:depth_strider", 3),
    ("minecraft:frost_walker", 2),
    ("minecraft:power", 5),
    ("minecraft:punch", 2),
    ("minecraft:flame", 1),
    ("minecraft:infinity", 1),
    ("minecraft:luck_of_the_sea", 3),
    ("minecraft:lure", 3),
    ("minecraft:loyalty", 3),
    ("minecraft:impaling", 5),
    ("minecraft:riptide", 3),
    ("minecraft:channeling", 1),
    ("minecraft:multishot", 1),
    ("minecraft:quick_charge", 3),
    ("minecraft:piercing", 4),
];

pub fn book_move(enchant: &str, level: u32) -> String {
    format!("{ENCHANTED_BOOK}#{enchant}={level}")
}

pub fn parse_book_move(spec: &str) -> Option<(&str, &str, u32)> {
    let (item, rest) = spec.split_once('#')?;
    let (ench, lvl) = rest.split_once('=')?;
    Some((item, ench, lvl.parse().ok()?))
}

/// The skill factor of the colonist who talks: 1.0 at level 1, +3% per level.
pub fn social_mult(level: u32) -> f64 {
    1.0 + 0.03 * f64::from(level.clamp(1, 10) - 1)
}

/// What a price depends on beside the goods: the talker's level, and whether an inspired trader is at the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Terms {
    pub level: u32,
    pub inspired: bool,
}

impl From<u32> for Terms {
    fn from(level: u32) -> Terms {
        Terms { level, inspired: false }
    }
}

impl Terms {
    pub fn mult(self) -> f64 {
        social_mult(self.level) * if self.inspired { TRADE_BONUS } else { 1.0 }
    }
}

/// Silver the colony gets for `n` of `item` (rounded down; 0: not worth the trip).
pub fn sell_price(item: &str, n: u32, terms: impl Into<Terms>) -> Option<u32> {
    let v = value(item)?;
    Some((f64::from(v) * f64::from(n) * SELL_MULT * sell_kind_mult(item) * terms.into().mult() + 1e-9).floor() as u32)
}

/// Silver the colony pays for `n` of `item` (rounded up, at least one).
pub fn buy_price(item: &str, n: u32, terms: impl Into<Terms>) -> Option<u32> {
    let v = value(item)?;
    Some(((f64::from(v) * f64::from(n) * BUY_MULT / terms.into().mult() - 1e-9).ceil() as u32).max(1))
}

pub fn unit_sell_value(item: &str, terms: impl Into<Terms>) -> Option<f64> {
    Some(f64::from(value(item)?) * SELL_MULT * sell_kind_mult(item) * terms.into().mult())
}

pub fn unit_buy_value(item: &str, terms: impl Into<Terms>) -> Option<f64> {
    Some(f64::from(value(item)?) * BUY_MULT / terms.into().mult())
}

pub fn prisoner_sell_price(kind: prison::Kind, terms: impl Into<Terms>) -> u32 {
    let base: u32 = match kind {
        prison::Kind::Innocent => 250,
        prison::Kind::Barbarian => 350,
        _ => 300,
    };
    ((f64::from(base) * SELL_MULT * terms.into().mult() + 1e-9).floor() as u32).max(1)
}

pub fn animal_value(kind: &str) -> u32 {
    match short(kind) {
        "horse" | "mule" | "donkey" | "cow" | "mooshroom" | "llama" | "trader_llama" | "camel" => 120,
        "sheep" | "pig" | "goat" | "wolf" | "cat" | "ocelot" | "fox" | "panda" | "polar_bear" => 80,
        "chicken" | "rabbit" | "parrot" | "bee" | "frog" => 40,
        _ => 60,
    }
}

pub fn animal_sell_price(kind: &str, terms: impl Into<Terms>) -> u32 {
    ((f64::from(animal_value(kind)) * SELL_MULT * terms.into().mult() + 1e-9).floor() as u32).max(1)
}

/// How many of `item` one click sells: the fewest that pay at least one silver (all of a dear item is one).
pub fn sell_lot(item: &str) -> u32 {
    (1..=64).find(|n| sell_price(item, *n, 1).is_some_and(|p| p >= 1)).unwrap_or(64)
}

/// The day (counted from the colony's start) the `k`-th caravan comes: the first after
/// [`FIRST_DAY`] and up to four days more, each next one [`MIN_GAP_DAYS`] to twelve days past the one
/// before (so about five a 60-day year).
pub fn arrival_day(seed: u64, k: u32) -> u64 {
    let mut day = FIRST_DAY + roll(seed) % 5;
    for j in 1..=k {
        day += MIN_GAP_DAYS + roll(seed ^ u64::from(j).wrapping_mul(0x9E37_79B9)) % 13;
    }
    day
}

/// A lot a trader sells.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub item: String,
    /// Items per lot.
    pub lot: u32,
    /// Lots left.
    pub left: u32,
}

/// A captive the slaver sells.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Captive {
    pub name: String,
    pub kind: prison::Kind,
    pub price: u32,
}

/// A caravan at the camp.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Caravan {
    pub kind: Kind,
    /// #910: a sky-merchant passing overhead.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sky: bool,
    /// The lead trader's name and entity.
    pub name: String,
    pub uuid: u128,
    pub arrived: u64,
    pub leaves: u64,
    /// Silver the trader has left to pay with.
    pub purse: u32,
    pub offers: Vec<Offer>,
    pub captives: Vec<Captive>,
    /// Where they trade, and where they came from and go back to.
    pub spot: Pos,
    pub edge: Pos,
    pub departing: bool,
    pub met: bool,
    pub missing: u32,
    /// The faction that sent it.
    #[serde(default)]
    pub faction: u8,
    /// MOBS P1: caravan pack animals leashed to the lead trader.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pack_animals: Vec<u128>,
}

/// A caravan the player called: which faction's, and when it sets out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Called {
    pub faction: u8,
    pub at: u64,
}

/// Allies count this many times when a caravan picks its faction.
pub(super) const ALLY_CARAVANS: u64 = 2;

fn legacy_goodwill() -> i32 {
    50
}

/// The camp's saved trade and event state.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TradeState {
    /// Saves from before factions: the neighbourhood's goodwill (0..=100), read once to fill an empty faction book.
    #[serde(rename = "goodwill", default = "legacy_goodwill")]
    pub legacy_goodwill: i32,
    #[serde(default)]
    pub called: Option<Called>,
    /// When the colony started (the first tick that saw it).
    #[serde(default)]
    pub start: Option<u64>,
    /// The next caravan's index in the schedule.
    #[serde(default)]
    pub next: u32,
    #[serde(default)]
    pub caravan: Option<Caravan>,
    /// Visitors, hirables and event people who are no colonists yet.
    #[serde(default)]
    pub guests: Vec<Guest>,
    #[serde(default)]
    pub events: EventState,
    #[serde(default)]
    pub limits: BTreeMap<String, TradeLimit>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TradeLimit {
    pub buy_to: Option<u32>,
    pub sell_to: Option<u32>,
}

impl Default for TradeState {
    fn default() -> TradeState {
        TradeState { legacy_goodwill: legacy_goodwill(), called: None, start: None, next: 0, caravan: None, guests: Vec::new(), events: EventState::default(), limits: BTreeMap::new() }
    }
}

/// What a click in the trade screen does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Buy one lot of the caravan's offer.
    Buy(usize),
    /// Sell a lot (all of it on a right click) of an item from the stockpile.
    Sell(String),
    /// Hire the guest (by uuid).
    Hire(u128),
    /// Buy the slaver's captive.
    Captive(usize),
    /// Switch the visitor list page in the trade window.
    GuestPage(usize),
    /// Adjust pending trade quantity for an item (+ buys, - sells).
    AdjustItem { item: String, delta: i32 },
    AdjustLimit { item: String, buy: bool },
    /// Toggle selling a colony prisoner in the pending trade cart.
    TogglePrisoner(ColonistId),
    /// Toggle selling a tamed colony animal in the pending trade cart.
    ToggleAnimal(u128),
    /// Toggle buying a slaver's captive in the pending trade cart.
    ToggleCaptive(usize),
    /// Execute all pending cart trades (server re-validates every line).
    Accept,
    /// Clear all pending cart amounts.
    Reset,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TradeCart {
    pub items: BTreeMap<String, i32>,
    pub sell_prisoners: Vec<ColonistId>,
    pub sell_animals: Vec<u128>,
    pub buy_captives: Vec<usize>,
}

impl TradeCart {
    pub fn is_empty(&self) -> bool {
        self.items.values().all(|&q| q == 0)
            && self.sell_prisoners.is_empty()
            && self.sell_animals.is_empty()
            && self.buy_captives.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.sell_prisoners.clear();
        self.sell_animals.clear();
        self.buy_captives.clear();
    }

    pub fn item_qty(&self, item: &str) -> i32 {
        self.items.get(item).copied().unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CartSummary {
    pub buy_total: u32,
    pub sell_total: u32,
    pub net: i64,
    pub trader_pays: u32,
    pub gift_excess: u32,
    pub colony_pays: u32,
    pub can_afford: bool,
    pub has_cells: bool,
}

/// The trade's runtime: the stockpile as the trade sees it, and the item moves still to do.
#[derive(Clone, Debug, Default)]
pub struct TradeRt {
    /// Stockpile counts of the sellable items and silver, as of the last pass (clicks adjust it).
    pub stock: Counts,
    /// Moves to make in the stockpile: item and signed count.
    pub moves: Vec<(String, i64)>,
    /// Captives bought and not yet locked in a cell: name, kind, price.
    pub captives: Vec<(String, prison::Kind, u32)>,
    /// Prisoners sold and awaiting world dismissal.
    pub dismiss_prisoners: Vec<ColonistId>,
    /// Pending two-sided trade cart amounts.
    pub cart: TradeCart,
    pub last: Option<u64>,
    /// Debug commands: a caravan and an event now.
    pub force_caravan: Option<Kind>,
    pub force_event: Option<events::Kind>,
    pub force_event_id: Option<(String, Option<Pos>)>,
    pub event_registry: Option<std::sync::Arc<super::event_registry::EventRegistry>>,
    /// Guests who joined: the adapter gives their entity the colonist's plain name.
    pub renames: Vec<(u128, String)>,
    /// Entities to remove on the next pass (they died with their caravan).
    pub despawn: Vec<u128>,
    /// Current page of the visitor list in the trade window.
    pub guest_page: usize,
    /// Deals with a sky-merchant for the next pass.
    pub sky_deals: Vec<super::orbital_trade::SkyDeal>,
    /// Silver in all stores while `stock` holds only what the Trade Beacons list.
    pub home_silver: u32,
    /// Open trade windows show an older stock.
    pub redraw: bool,
}

const NAMES: [&str; 24] = [
    "Aldric", "Brenna", "Corwin", "Dara", "Edric", "Fenna", "Garrick", "Hilda", "Ivor", "Jora", "Kestrel", "Lyra", "Marek", "Nessa", "Osric", "Petra", "Quill", "Rowan", "Sable", "Tobias", "Una", "Varek", "Wren", "Yara",
];

/// A name for a newcomer, not one a colonist or guest already has when one is free.
pub fn pick_name(camp: &Camp, r: u64) -> String {
    let used = |n: &str| {
        camp.colonists.iter().any(|c| c.name == n)
            || camp.kidnapped.iter().any(|k| k.info.name == n)
            || camp.name_held_by_the_dead(n)
            || camp.trade.guests.iter().any(|g| g.name == n)
            || camp.trade.caravan.as_ref().is_some_and(|c| c.name == n)
    };
    let start = (r % NAMES.len() as u64) as usize;
    (0..NAMES.len()).map(|k| NAMES[(start + k) % NAMES.len()]).find(|n| !used(n)).unwrap_or(NAMES[start]).to_owned()
}

/// A standing spot (feet) on the ground of column (`x`, `z`) within a dozen blocks of `y0`.
pub fn ground(w: &dyn World, x: i32, z: i32, y0: i32) -> Option<Pos> {
    for y in (y0 - 12..=y0 + 12).rev() {
        let below = w.block([x, y - 1, z]);
        let solid = matches!(&below, BlockView::Block { id, .. } if !hazard(id) && !id.ends_with("water"));
        if solid && matches!(w.block([x, y, z]), BlockView::Air) && matches!(w.block([x, y + 1, z]), BlockView::Air) {
            return Some([x, y, z]);
        }
    }
    None
}

/// The middle of a block position as an entity position.
pub fn centre(p: Pos) -> Vec3 {
    [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5]
}

impl Camp {
    pub(crate) fn plan_colonist_trade(&self, w: &dyn World, board: &mut Vec<super::jobs::Job>) {
        use super::jobs::{Detail, Job, JobKey};
        let Some(car) = self.trade.caravan.as_ref().filter(|c| c.met && !c.departing) else { return };
        let Some(pos) = w.guest_pos(car.uuid) else { return };
        if !self.rt.trade.moves.is_empty() { return; }
        let containers = self.colonist_trade_containers(w);
        let stock = |item: &str| containers.iter().map(|p| self.available(w, *p, item)).fold(0u32, u32::saturating_add);
        for (item, limit) in &self.trade.limits {
            if item == SILVER || parse_book_move(item).is_some() { continue; }
            if limit.buy_to.zip(limit.sell_to).is_some_and(|(buy, sell)| buy > sell) { continue; }
            let have = stock(item);
            let buy_count = limit.buy_to.unwrap_or(0).saturating_sub(have).min(self.trader_item_count(item)).min(16);
            let buy_count = (1..=buy_count).rev().find(|&n| buy_price(item, n, self.social_level()).is_some_and(|p| p <= stock(SILVER))).unwrap_or(0);
            let sell_count = limit.sell_to.map_or(0, |n| have.saturating_sub(n)).min(16).min(self.seed_spare(w, item));
            let sell_count = (1..=sell_count).rev().find(|&n| car.kind.accepts_item(item) && sell_price(item, n, self.social_level()).is_some_and(|p| p > 0 && p <= car.purse)).unwrap_or(0);
            let (count, buy) = if buy_count > 0 { (buy_count, true) } else { (sell_count, false) };
            if count > 0 {
                board.push(Job { key: JobKey::Trade { trader: car.uuid }, at: super::camp::block_of(pos), urgent: false, detail: Detail::Trade { trader: car.uuid, item: item.clone(), count, buy } });
                break;
            }
        }
    }
    pub(crate) fn colonist_exchange(&mut self, w: &mut dyn World, trader: u128, item: &str, count: u32, buy: bool, now: u64) -> bool {
        if count == 0 || !self.rt.trade.moves.is_empty() || w.guest_pos(trader).is_none() {
            return false;
        }
        let Some(car) = self.trade.caravan.as_ref().filter(|c| c.uuid == trader && c.met && !c.departing) else { return false };
        let Some(limit) = self.trade.limits.get(item) else { return false };
        if limit.buy_to.zip(limit.sell_to).is_some_and(|(buy, sell)| buy > sell) { return false; }
        let containers = self.colonist_trade_containers(w);
        let have = containers.iter().map(|&pos| self.available(w, pos, item)).fold(0u32, u32::saturating_add);
        let allowed = if buy {
            limit.buy_to.is_some_and(|target| count <= target.saturating_sub(have))
        } else {
            limit.sell_to.is_some_and(|target| count <= have.saturating_sub(target)) && count <= self.seed_spare(w, item)
        };
        if !allowed { return false; }
        let level = self.social_level();
        let price = if buy { buy_price(item, count, level) } else { sell_price(item, count, level) };
        let Some(price) = price.filter(|&p| p > 0) else { return false };
        if buy && (self.trader_item_count(item) < count || car.purse.checked_add(price).is_none()) || !buy && (!car.kind.accepts_item(item) || car.purse < price) {
            return false;
        }
        let (input, input_count, output, output_count) = if buy { (SILVER, price, item, count) } else { (item, count, SILVER, price) };
        let mut remaining = input_count;
        let mut take = Vec::new();
        for &pos in &containers {
            let n = self.available(w, pos, input).min(remaining);
            if n > 0 { take.push((pos, input.to_owned(), n)); remaining -= n; }
            if remaining == 0 { break; }
        }
        if remaining != 0 || !containers.iter().any(|&dest| w.stock_exchange(&take, &[(dest, output.to_owned(), output_count)])) {
            return false;
        }
        let car = self.trade.caravan.as_mut().expect("caravan checked before exchange");
        if buy {
            let mut left = count;
            for offer in car.offers.iter_mut().filter(|o| o.item == item && o.left > 0) {
                let total = offer.lot.saturating_mul(offer.left);
                let used = left.min(total);
                let remain = total - used;
                if remain == 0 { offer.left = 0; } else if remain % offer.lot == 0 { offer.left = remain / offer.lot; } else { offer.lot = 1; offer.left = remain; }
                left -= used;
                if left == 0 { break; }
            }
            car.purse = car.purse.saturating_add(price);
        } else {
            car.purse -= price;
        }
        let faction = car.faction;
        self.factions.add_trade(faction, price, now);
        self.trade_stock(w, now);
        true
    }
    /// The camp's seed: its leader and its place.
    pub fn seed(&self) -> u64 {
        roll((self.owner as u64) ^ ((self.owner >> 64) as u64) ^ (self.center[0] as u64).wrapping_mul(31) ^ (self.center[2] as u64).wrapping_mul(131))
    }

    /// A ground spot at the colony's edge (a ring a bit beyond its radius), by a seed: where newcomers walk in from.
    pub fn edge_spot(&self, w: &dyn World, salt: u64) -> Option<Pos> {
        let r = f64::from(self.radius + 10);
        for k in 0..8u64 {
            let a = (roll(self.seed() ^ salt ^ k.wrapping_mul(0x51)) % 3600) as f64 / 3600.0 * std::f64::consts::TAU;
            let (x, z) = (self.center[0] + (a.cos() * r) as i32, self.center[2] + (a.sin() * r) as i32);
            if let Some(p) = ground(w, x, z, self.center[1]) {
                return Some(p);
            }
        }
        None
    }

    /// The finished Tavern's middle, if the camp has one.
    pub fn tavern_spot(&self) -> Option<Pos> {
        let o = self.orders.iter().filter(|o| o.done && o.blueprint.building_id().as_deref() == Some("tavern")).next_back()?;
        let (lo, hi) = o.bounds();
        Some([(lo[0] + hi[0]) / 2, lo[1] + 1, (lo[2] + hi[2]) / 2])
    }

    /// Where visitors gather: the Tavern, else a spot beside the nearest stockpile, else the middle.
    pub fn meeting_spot(&self) -> Pos {
        if let Some(t) = self.tavern_spot() {
            return t;
        }
        if let Some(s) = self.rt.stockpiles.iter().copied().min_by_key(|s| super::manhattan(*s, self.center)) {
            return [s[0] + 2, s[1], s[2] + 2];
        }
        [self.center[0] + 3, self.center[1], self.center[2] + 3]
    }

    /// The colonist who does the talking: the one of the highest level not asleep, sick or locked up.
    pub fn talker(&self) -> Option<(&str, u32)> {
        self.colonists.iter().filter(|c| c.prisoner.is_none() && !c.sick).map(|c| (c.name.as_str(), c.level())).max_by_key(|(_, l)| *l)
    }

    /// The talker's level (1 when nobody can).
    pub fn social_level(&self) -> u32 {
        self.talker().map_or(1, |t| t.1)
    }

    /// Whether anyone lives here who is no prisoner. Without one the colony is as good as empty:
    /// what already runs goes on and people still arrive, but no new threat starts.
    pub(crate) fn has_free_colonist(&self) -> bool {
        self.colonists.iter().any(|c| c.prisoner.is_none())
    }

    /// The terms of the next deal the players make here. The colonists' own restocking gets the plain ones.
    pub fn trade_terms(&self) -> Terms {
        Terms { level: self.social_level(), inspired: self.inspired_trader().is_some() }
    }

    /// One pass of trading: stockpile moves, the caravan, the guests and the random events.
    pub fn trade_tick(&mut self, w: &mut dyn World, now: u64) {
        if self.rt.trade.last.is_some_and(|t| now >= t && now < t + SCAN) {
            return;
        }
        self.rt.trade.last = Some(super::scheduler::mark(now, SCAN, self.rt.stagger, super::scheduler::Pass::Trade));
        if self.trade.start.is_none() {
            self.trade.start = Some(now);
        }
        self.trade_stock(w, now);
        for id in std::mem::take(&mut self.rt.trade.dismiss_prisoners) {
            w.dismiss(id);
        }
        self.caravan_step(w, now);
        self.guests_step(w, now);
        self.captives_step(w, now);
        self.events_step(w, now);
    }

    pub(crate) fn colonist_trade_containers(&self, w: &dyn World) -> Vec<Pos> {
        let claim = super::claims::Claim::of(self);
        let excluded = |part| self.is_open_staging(part) || self.machines.iter().any(|m| m.at == part);
        let mut used = HashSet::new();
        self.rt.stockpiles.iter().copied().filter(|&p| {
            if w.container(p).is_none() || !claim.holds(p) || w.foreign_claim(p, claim.heart())
                || excluded(p) { return false; }
            let in_zone = self.zones.iter().any(|z| z.kind == ZoneKind::Stockpile && z.contains(p));
            let warehouse = self.workplaces.iter().any(|wp| wp.building_id() == "warehouse" && wp.station == p)
                || self.orders.iter().filter(|o| o.done && o.blueprint.building_id().as_deref() == Some("warehouse"))
                    .any(|o| (0..o.blueprint.parts.len()).any(|k| o.part_pos(k) == p));
            let r = self.radius.min(16);
            let dedicated = (p[0] - self.center[0]).abs() <= r && (p[1] - self.center[1]).abs() <= 4
                && (p[2] - self.center[2]).abs() <= r && matches!(w.block(p), BlockView::Block { id, .. }
                    if matches!(super::blueprint::acts_as(&id), super::icebox::ICE_BOX | super::power_machines::ELECTRIC_FREEZER));
            if !in_zone && !warehouse && !dedicated { return false; }
            let storage = w.is_colony_storage(p);
            if storage && !self.may_use_colony_chest(w, p) { return false; }
            let members = if storage { w.storage_members(p) } else { vec![p] };
            if members.iter().any(|part| used.contains(part) || excluded(*part)) { return false; }
            used.extend(members);
            true
        }).collect()
    }

    /// Collects all colony storage containers (stockpiles, ice boxes, freezers, huts) within the colony or near the trade spot.
    pub(super) fn trade_containers(&self) -> Vec<Pos> {
        let spot = self.trade.caravan.as_ref().map(|c| c.spot);
        let in_scope = |p: Pos| {
            let dx = (p[0] - self.center[0]).abs();
            let dz = (p[2] - self.center[2]).abs();
            if dx <= self.radius && dz <= self.radius {
                return true;
            }
            if spot.is_some_and(|s| (p[0] - s[0]).abs() <= 16 && (p[2] - s[2]).abs() <= 16) {
                return true;
            }
            self.zones.iter().any(|z| z.contains(p))
                || self.rt.rooms.rooms.iter().any(|r| r.cells.contains(&p))
                || self.footprint(p).is_some()
        };
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        let mut push = |p: Pos| {
            if in_scope(p) && seen.insert(p) {
                out.push(p);
            }
        };
        for &p in &self.rt.stockpiles {
            push(p);
        }
        for b in &self.freezer.boxes {
            push(b.pos);
        }
        for &p in &self.rt.electric_freezers {
            push(p);
        }
        for wp in &self.workplaces {
            push(wp.station);
        }
        for o in self.orders.iter().filter(|o| o.done) {
            for k in 0..o.blueprint.parts.len() {
                let p = o.part_pos(k);
                if !self.machines.iter().any(|m| m.at == p) {
                    push(p);
                }
            }
        }
        for z in self.zones.iter().filter(|z| z.kind == ZoneKind::Stockpile) {
            for p in z.cells() {
                if !self.machines.iter().any(|m| m.at == p) {
                    push(p);
                }
            }
        }
        out
    }

    /// Does the queued stockpile moves and re-reads what the colony holds of what is traded.
    fn trade_stock(&mut self, w: &mut dyn World, now: u64) {
        let stockpiles = self.rt.stockpiles.clone();
        let containers = self.trade_containers();
        self.exchange_treasury(w, &containers);
        for (item, delta) in std::mem::take(&mut self.rt.trade.moves) {
            if delta < 0 {
                let mut left = (-delta) as u32;
                for &p in &containers {
                    if left == 0 {
                        break;
                    }
                    left -= w.stock_take(p, &item, left).min(left);
                }
            } else {
                let mut left = delta as u32;
                for &p in &stockpiles {
                    if left == 0 {
                        break;
                    }
                    left -= w.stock_give(p, &item, left).min(left);
                }
                if let (true, Some(&p)) = (left > 0, stockpiles.first().or(containers.first())) {
                    left = left.saturating_sub(w.stock_spill(p, &item, left));
                }
                // Moved again at the next pass: nowhere to put it, or the drop was refused.
                if left > 0 {
                    self.rt.trade.moves.push((item, i64::from(left)));
                }
            }
        }
        if self.airship_overhead() {
            self.rt.trade.home_silver = containers.iter().map(|p| self.available(w, *p, SILVER)).fold(0, u32::saturating_add);
            let listed = self.beacon_containers(w);
            self.rt.trade.stock = super::orbital_trade::beacon_stock(self, w, &listed);
            if !self.rt.trade.sky_deals.is_empty() {
                super::orbital_trade::settle(self, w, &listed, now);
                self.rt.trade.stock = super::orbital_trade::beacon_stock(self, w, &listed);
            }
            return;
        }
        self.rt.trade.sky_deals.clear();
        let wanted = self.trade.caravan.is_some() || self.trade.guests.iter().any(|g| g.role.hire_fee().is_some());
        let mut stock = Counts::new();
        if wanted {
            for &p in &containers {
                for (k, v) in w.container(p).unwrap_or_default() {
                    let free = v.saturating_sub(self.rt.reserved.get(&(p, k.clone())).copied().unwrap_or(0));
                    if free > 0 {
                        *stock.entry(k).or_default() += free;
                    }
                }
            }
        }
        self.rt.trade.stock = stock;
    }

    /// Total individual items of `item` offered by the current caravan.
    pub fn trader_item_count(&self, item: &str) -> u32 {
        self.trade
            .caravan
            .as_ref()
            .map_or(0, |car| car.offers.iter().filter(|o| o.item == item).map(|o| o.lot.saturating_mul(o.left)).sum())
    }

    /// Computes totals, net silver balance, trader silver cap, and gift excess for the pending cart.
    pub fn trade_cart_summary(&self) -> CartSummary {
        let terms = self.trade_terms();
        let silver = self.rt.trade.stock.get(SILVER).copied().unwrap_or(0);
        let purse = self.trade.caravan.as_ref().map_or(0, |c| c.purse);
        let mut buy_total: u32 = 0;
        let mut sell_total: u32 = 0;
        for (item, &qty) in &self.rt.trade.cart.items {
            if qty > 0 {
                buy_total = buy_total.saturating_add(buy_price(item, qty as u32, terms).unwrap_or(0));
            } else if qty < 0 {
                sell_total = sell_total.saturating_add(sell_price(item, (-qty) as u32, terms).unwrap_or(0));
            }
        }
        for &pid in &self.rt.trade.cart.sell_prisoners {
            if let Some(p) = self.index(pid).and_then(|i| self.colonists[i].prisoner.as_ref()) {
                sell_total = sell_total.saturating_add(prisoner_sell_price(p.kind, terms));
            }
        }
        for &aid in &self.rt.trade.cart.sell_animals {
            if let Some(a) = self.herd.iter().find(|a| a.uuid == aid && a.data.corpse.is_none()) {
                sell_total = sell_total.saturating_add(animal_sell_price(&a.kind, terms));
            }
        }
        if let Some(car) = self.trade.caravan.as_ref() {
            for &idx in &self.rt.trade.cart.buy_captives {
                if let Some(cap) = car.captives.get(idx) {
                    buy_total = buy_total.saturating_add(cap.price);
                }
            }
        }
        let net = i64::from(sell_total) - i64::from(buy_total);
        let (trader_pays, gift_excess, colony_pays) = if net >= 0 {
            let owed = net as u32;
            let paid = owed.min(purse);
            (paid, owed.saturating_sub(purse), 0)
        } else {
            (0, 0, (-net) as u32)
        };
        let need_cells = self.rt.trade.cart.buy_captives.len();
        let has_cells = if need_cells == 0 {
            true
        } else {
            let cells = self.jail_cells();
            let used = self.prisoners().len() + self.rt.trade.captives.len();
            self.free_cot(&cells).is_some() && cells.len() >= used + need_cells
        };
        CartSummary {
            buy_total,
            sell_total,
            net,
            trader_pays,
            gift_excess,
            colony_pays,
            can_afford: colony_pays <= silver,
            has_cells,
        }
    }

    /// The caravan's arrival, trading stay and departure; the schedule's next arrival.
    fn caravan_step(&mut self, w: &mut dyn World, now: u64) {
        let Some(mut car) = self.trade.caravan.take() else {
            self.caravan_due(w, now);
            return;
        };
        if car.airborne() {
            self.airship_step(car, now);
            return;
        }
        let pos = w.guest_pos(car.uuid);
        match pos {
            None => car.missing += 1,
            Some(p) => {
                car.missing = 0;
                if !car.departing && !car.met && dist2(p, car.spot) < 6.0 * 6.0 {
                    car.met = true;
                    self.rt.jail.notes.push(line!("message.foundry_settlements.caravan_ready", "%s is ready to trade at %s: use /foundry trade.", car.name.clone(), self.name.clone()));
                }
            }
        }
        if car.missing >= 40 {
            // Unloaded for long, or gone: the caravan is over.
            self.end_caravan(w, &car, false);
            return;
        }
        if !car.departing && now >= car.leaves {
            car.departing = true;
            self.rt.jail.notes.push(line!("message.foundry_settlements.caravan_leaving", "The caravan of %s is leaving.", car.name.clone()));
        }
        if car.departing {
            let gone = pos.is_none_or(|p| dist2(p, car.edge) < 5.0 * 5.0) || now > car.leaves + 6_000;
            if gone {
                self.end_caravan(w, &car, true);
                return;
            }
            w.guest_walk(car.uuid, car.edge, 1.0);
        } else {
            w.guest_walk(car.uuid, car.spot, 0.9);
        }
        self.trade.caravan = Some(car);
    }

    /// The caravan is over: its people are removed.
    fn end_caravan(&mut self, w: &mut dyn World, car: &Caravan, left: bool) {
        self.rt.trade.cart.clear();
        w.guest_remove(car.uuid);
        for &a in &car.pack_animals {
            w.guest_remove(a);
        }
        for g in self.trade.guests.iter().filter(|g| g.caravan) {
            w.guest_remove(g.uuid);
        }
        self.trade.guests.retain(|g| !g.caravan);
        if !left {
            self.rt.jail.notes.push(line!("message.foundry_settlements.caravan_lost", "The caravan of %s is gone.", car.name.clone()));
        }
    }

    /// Whether the schedule says a caravan comes now; if so (or when forced) it walks in.
    fn caravan_due(&mut self, w: &mut dyn World, now: u64) {
        let Some(start) = self.trade.start else { return };
        let seed = self.seed();
        if let Some(kind) = self.rt.trade.force_caravan.take() {
            let faction = self.factions.sender_of(kind);
            self.begin_caravan(w, now, kind, faction);
            return;
        }
        if let Some(called) = self.trade.called.filter(|c| now >= c.at) {
            let sender = self.factions.get(called.faction).filter(|f| f.status != Status::Hostile);
            match sender.map(|f| f.kind.trader_kinds()).filter(|k| !k.is_empty()) {
                Some(kinds) => {
                    let kind = kinds[(roll(seed ^ now) % kinds.len() as u64) as usize];
                    if self.begin_caravan(w, now, kind, called.faction) {
                        self.trade.called = None;
                    }
                }
                None => self.trade.called = None,
            }
            return;
        }
        let at = start + arrival_day(seed, self.trade.next) * DAY + 2_000 + roll(seed ^ u64::from(self.trade.next)) % 6_000;
        if now < at {
            return;
        }
        // Long past (the world was away): skip it.
        if now > at + 3 * DAY {
            self.trade.next += 1;
            return;
        }
        let chance = visit_chance(self.factions.non_hostile());
        let roll_ok = (roll(seed ^ 0xCA2A ^ u64::from(self.trade.next)) % 10_000) as f64 / 10_000.0 < chance;
        let r = roll(seed ^ 0x4B1D ^ u64::from(self.trade.next));
        let sender = self.factions.pick_friendly(r, ALLY_CARAVANS).and_then(|id| self.factions.get(id));
        let Some((faction, kinds)) = sender.map(|f| (f.id, f.kind.trader_kinds())).filter(|(_, k)| roll_ok && !k.is_empty()) else {
            self.trade.next += 1;
            return;
        };
        let kind = kinds[(roll(r) % kinds.len() as u64) as usize];
        if self.begin_caravan(w, now, kind, faction) {
            self.trade.next += 1;
        }
    }

    /// A caravan of `kind` from `faction` walks in from the edge. False when there was no place to spawn.
    pub fn begin_caravan(&mut self, w: &mut dyn World, now: u64, kind: Kind, faction: u8) -> bool {
        if self.trade.caravan.is_some() {
            return false;
        }
        let seed = self.seed() ^ now;
        let Some(edge) = self.edge_spot(w, 0xCA2A_0000) else { return false };
        let name = pick_name(self, roll(seed));
        let Ok(uuid) = w.guest_spawn(&format!("{name} ({})", kind.title().to_english()), centre(edge)) else { return false };
        let spot = self.meeting_spot();
        let r = roll(seed ^ 0x77);
        let purse = kind.purse(r >> 8);
        let mut offers = make_offers(kind, r);
        let mut pack_animals = Vec::new();
        if self.rt.mob_rules.caravan_animals {
            let animal_kind = super::mobs::pack::caravan_animal_kind(w.is_desert(edge));
            if super::mobs::traits::event_spawn_allowed(None, self.rt.rules.mobs.get(animal_kind)) {
                let want = super::mobs::pack::caravan_animals(purse);
                for _ in 0..want {
                    if let Ok(au) = w.spawn_caravan_animal(animal_kind, centre(edge), uuid) {
                        pack_animals.push(au);
                    }
                }
            }
        }
        super::mobs::pack::scale_offers(&mut offers, pack_animals.len() as u8);
        let captives = if kind == Kind::Slaver { make_captives(self, r) } else { Vec::new() };
        let car = Caravan { kind, sky: false, name: name.clone(), uuid, arrived: now, leaves: now + STAY, purse, offers, captives, spot, edge, departing: false, met: false, missing: 0, faction, pack_animals };
        w.guest_walk(uuid, spot, 0.9);
        // Two hands to carry the goods, and now and then someone looking for work.
        for k in 0..1 + (r >> 20) % 2 {
            let escort = format!("{} (guard)", pick_name(self, roll(seed ^ 0xE5C0 ^ k)));
            if let Ok(u) = w.guest_spawn(&escort, centre(edge)) {
                self.trade.guests.push(Guest { uuid: u, name: escort, role: Role::Escort, arrived: now, leaves: now + STAY, caravan: true, edge, faction: Some(faction), ..Guest::default() });
                w.guest_walk(u, [spot[0] + 1 + k as i32, spot[1], spot[2] + 1], 0.9);
            }
        }
        if kind != Kind::TaxCollector && roll(seed ^ 0x41E) % 100 < 50 {
            if let Ok(g) = events::hireable(self, w, now, edge, true, roll(seed ^ 0x41F)) {
                self.trade.guests.push(Guest { faction: Some(faction), ..g });
            }
        }
        let sender = self.factions.get(faction).map(|f| f.name.clone()).unwrap_or_default();
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.caravan_came",
            "A caravan of %s came to %s: %s, a %s. Use /foundry trade to talk to them.",
            sender,
            self.name.clone(),
            name,
            kind.title()
        ));
        self.trade.caravan = Some(car);
        true
    }

    pub(crate) fn adopt_trader(&mut self, w: &mut dyn World, now: u64, uuid: u128, name: String, at: Pos) {
        if let Some(car) = self.trade.caravan.as_ref() {
            let (leaves, edge, faction, spot) = (car.leaves, car.edge, car.faction, car.spot);
            self.trade.guests.push(Guest { uuid, name: name.clone(), role: Role::Escort, arrived: now, leaves, caravan: true, edge, faction: Some(faction), ..Guest::default() });
            w.guest_walk(uuid, [spot[0] + 1, spot[1], spot[2] + 1], 0.9);
            self.rt.jail.notes.push(line!("message.foundry_settlements.trader_stayed", "%s the trader has come to %s.", name, self.name.clone()));
            return;
        }
        let kind = Kind::Bulk;
        let faction = self.factions.sender_of(kind);
        let seed = self.seed() ^ now ^ (uuid as u64);
        let edge = self.edge_spot(w, 0xCA2A_0000).unwrap_or(at);
        let spot = self.meeting_spot();
        let r = roll(seed ^ 0x77);
        let offers = make_offers(kind, r);
        let car = Caravan { kind, sky: false, name: name.clone(), uuid, arrived: now, leaves: now + STAY, purse: kind.purse(r >> 8), offers, captives: Vec::new(), spot, edge, departing: false, met: false, missing: 0, faction, pack_animals: Vec::new() };
        w.guest_walk(uuid, spot, 0.9);
        for k in 0..1 + (r >> 20) % 2 {
            let escort = format!("{} (guard)", pick_name(self, roll(seed ^ 0xE5C0 ^ k)));
            if let Ok(u) = w.guest_spawn(&escort, centre(at)) {
                self.trade.guests.push(Guest { uuid: u, name: escort, role: Role::Escort, arrived: now, leaves: now + STAY, caravan: true, edge, faction: Some(faction), ..Guest::default() });
                w.guest_walk(u, [spot[0] + 1 + k as i32, spot[1], spot[2] + 1], 0.9);
            }
        }
        let sender = self.factions.get(faction).map(|f| f.name.clone()).unwrap_or_default();
        self.rt.jail.notes.push(line!(
            "message.foundry_settlements.caravan_came",
            "A caravan of %s came to %s: %s, a %s. Use /foundry trade to talk to them.",
            sender,
            self.name.clone(),
            name,
            kind.title()
        ));
        self.trade.caravan = Some(car);
    }

    /// The trader died: the caravan breaks up (who minds is `goodwill::member_killed`).
    pub fn caravan_lost(&mut self, uuid: u128) -> bool {
        match self.trade.caravan.clone() {
            Some(car) if car.uuid == uuid => {
                self.trade.caravan = None;
                self.rt.trade.cart.clear();
                self.rt.trade.despawn.extend(car.pack_animals.iter().copied());
                self.rt.trade.despawn.extend(self.trade.guests.iter().filter(|g| g.caravan).map(|g| g.uuid));
                self.trade.guests.retain(|g| !g.caravan);
                self.rt.jail.notes.push(line!("message.foundry_settlements.trader_killed", "%s the trader was killed.", car.name));
                true
            }
            _ => false,
        }
    }

    /// Captives bought from a slaver are put in a free cell (a refund when there is none).
    fn captives_step(&mut self, w: &mut dyn World, now: u64) {
        for (name, kind, price) in std::mem::take(&mut self.rt.trade.captives) {
            let cells = self.jail_cells();
            let locked = self.free_cot(&cells).and_then(|cot| w.jail(&name, cot).ok().map(|uuid| (uuid, cot)));
            match locked {
                Some((uuid, cot)) => {
                    self.add_prisoner(uuid, &name, kind, cot, now);
                    self.rt.jail.notes.push(line!("message.foundry_settlements.captive_locked", "%s was led to a cell.", name));
                }
                None => {
                    self.rt.trade.moves.push((SILVER.to_owned(), i64::from(price)));
                    self.rt.trade.stock.entry(SILVER.to_owned()).and_modify(|n| *n += price).or_insert(price);
                    if let Some(c) = self.trade.caravan.as_mut() {
                        c.purse = c.purse.saturating_sub(price);
                    }
                    self.rt.jail.notes.push(line!("message.foundry_settlements.captive_refund", "No cell was free for %s: the silver came back.", name));
                }
            }
        }
    }

    /// Acts on a click in the trade screen. The message goes to the camp's people.
    pub fn trade_act(&mut self, act: &Act, all: bool, now: u64) -> bool {
        match act {
            Act::GuestPage(page) => {
                self.rt.trade.guest_page = *page;
                return false;
            }
            Act::Reset => {
                self.rt.trade.cart.clear();
                return false;
            }
            Act::AdjustItem { item, delta } => {
                if let Err(line) = self.cart_adjust_item(item, *delta) {
                    self.rt.jail.notes.push(line);
                }
                return false;
            }
            Act::AdjustLimit { item, buy } => {
                let limit = self.trade.limits.entry(item.clone()).or_default();
                let target = if *buy { &mut limit.buy_to } else { &mut limit.sell_to };
                *target = if all { target.and_then(|n| n.checked_sub(1)) } else { Some(target.map_or(0, |n| n.saturating_add(1))) };
                return false;
            }
            Act::TogglePrisoner(id) => {
                if let Err(line) = self.cart_toggle_prisoner(*id) {
                    self.rt.jail.notes.push(line);
                }
                return false;
            }
            Act::ToggleAnimal(uuid) => {
                if let Err(line) = self.cart_toggle_animal(*uuid) {
                    self.rt.jail.notes.push(line);
                }
                return false;
            }
            Act::ToggleCaptive(i) => {
                if let Err(line) = self.cart_toggle_captive(*i) {
                    self.rt.jail.notes.push(line);
                }
                return false;
            }
            _ => {}
        }
        if self.airship_overhead() && !matches!(act, Act::Hire(_)) {
            self.sky_ask(act, all);
            return false;
        }
        let haggled = self.haggled(act);
        let inspired = self.inspired_trader().filter(|_| haggled).map(|i| self.colonists[i].id);
        let result = self.trade_act_inner(act, all, now);
        let ok = result.is_ok();
        self.rt.jail.notes.push(match result {
            Ok(line) | Err(line) => line,
        });
        if let Some(i) = inspired.filter(|_| ok).and_then(|id| self.index(id)) {
            self.spend_inspiration(i);
        }
        ok
    }

    /// Whether `act` is a deal whose prices an inspired trader betters.
    pub(super) fn haggled(&self, act: &Act) -> bool {
        let cart = &self.rt.trade.cart;
        match act {
            Act::Buy(_) | Act::Sell(_) => true,
            Act::Accept => cart.items.values().any(|&n| n != 0) || !cart.sell_prisoners.is_empty() || !cart.sell_animals.is_empty(),
            _ => false,
        }
    }

    fn cart_adjust_item(&mut self, item: &str, delta: i32) -> Result<(), Line> {
        let car = self.trade.caravan.as_ref().filter(|c| !c.departing).ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
        if item == SILVER {
            return Err(line!("message.foundry_settlements.trader_refuses", "The trader will not buy that."));
        }
        let max_buy = self.trader_item_count(item) as i32;
        let accepts = car.kind.accepts_item(item);
        let max_sell = if accepts { self.rt.trade.stock.get(item).copied().unwrap_or(0) as i32 } else { 0 };
        let cur = self.rt.trade.cart.item_qty(item);
        if delta < 0 && cur <= 0 && !accepts {
            return Err(line!("message.foundry_settlements.trader_refuses", "The trader will not buy that."));
        }
        let next = cur.saturating_add(delta).clamp(-max_sell, max_buy);
        if next == 0 {
            self.rt.trade.cart.items.remove(item);
        } else {
            self.rt.trade.cart.items.insert(item.to_owned(), next);
        }
        Ok(())
    }

    fn cart_toggle_prisoner(&mut self, id: ColonistId) -> Result<(), Line> {
        let car = self.trade.caravan.as_ref().filter(|c| !c.departing).ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
        if !car.accepts_prisoners() {
            return Err(line!("message.foundry_settlements.trader_refuses", "The trader will not buy that."));
        }
        let is_prisoner = self.index(id).is_some_and(|i| self.colonists[i].prisoner.is_some());
        if !is_prisoner || self.pvp.holds(id) {
            return Err(line!("message.foundry_settlements.nothing_to_sell", "The stockpile has none of that."));
        }
        if let Some(pos) = self.rt.trade.cart.sell_prisoners.iter().position(|&x| x == id) {
            self.rt.trade.cart.sell_prisoners.remove(pos);
        } else {
            self.rt.trade.cart.sell_prisoners.push(id);
        }
        Ok(())
    }

    fn cart_toggle_animal(&mut self, uuid: u128) -> Result<(), Line> {
        let car = self.trade.caravan.as_ref().filter(|c| !c.departing).ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
        if !car.accepts_animals() {
            return Err(line!("message.foundry_settlements.trader_refuses", "The trader will not buy that."));
        }
        if !self.herd.iter().any(|a| a.uuid == uuid && a.data.corpse.is_none()) {
            return Err(line!("message.foundry_settlements.nothing_to_sell", "The stockpile has none of that."));
        }
        if self.animal_on_caravan(uuid) {
            return Err(line!("message.foundry_settlements.animal_on_caravan", "That animal is with a caravan."));
        }
        if let Some(pos) = self.rt.trade.cart.sell_animals.iter().position(|&x| x == uuid) {
            self.rt.trade.cart.sell_animals.remove(pos);
        } else {
            self.rt.trade.cart.sell_animals.push(uuid);
        }
        Ok(())
    }

    fn cart_toggle_captive(&mut self, idx: usize) -> Result<(), Line> {
        let car = self.trade.caravan.as_ref().filter(|c| !c.departing && c.kind == Kind::Slaver).ok_or_else(|| line!("message.foundry_settlements.no_slaver", "No slaver is here."))?;
        if idx >= car.captives.len() {
            return Err(line!("message.foundry_settlements.sold_out", "Sold out."));
        }
        if let Some(pos) = self.rt.trade.cart.buy_captives.iter().position(|&x| x == idx) {
            self.rt.trade.cart.buy_captives.remove(pos);
        } else {
            self.rt.trade.cart.buy_captives.push(idx);
        }
        Ok(())
    }

    pub(super) fn trade_act_inner(&mut self, act: &Act, all: bool, now: u64) -> Result<Line, Line> {
        if let Some(why) = self.sky_refusal().filter(|_| !matches!(act, Act::Hire(_))) {
            return Err(why);
        }
        let terms = self.trade_terms();
        let silver = self.rt.trade.stock.get(SILVER).copied().unwrap_or(0);
        match act {
            Act::Buy(i) => {
                let car = self.trade.caravan.as_ref().filter(|c| !c.departing).ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
                let offer = car.offers.get(*i).filter(|o| o.left > 0).ok_or_else(|| line!("message.foundry_settlements.sold_out", "Sold out."))?.clone();
                let price = buy_price(&offer.item, offer.lot, terms).ok_or_else(|| line!("message.foundry_settlements.not_for_sale", "Not for sale."))?;
                if silver < price {
                    return Err(line!("message.foundry_settlements.cant_afford", "The stockpile does not hold %s silver.", price));
                }
                let car = self.trade.caravan.as_mut().ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
                car.offers[*i].left -= 1;
                car.purse += price;
                let faction = car.faction;
                self.factions.add_trade(faction, price, now);
                self.rt.trade.stock.insert(SILVER.to_owned(), silver - price);
                let base = parse_book_move(&offer.item).map_or(offer.item.as_str(), |(id, _, _)| id);
                *self.rt.trade.stock.entry(base.to_owned()).or_default() += offer.lot;
                self.rt.trade.moves.push((SILVER.to_owned(), -i64::from(price)));
                self.rt.trade.moves.push((offer.item.clone(), i64::from(offer.lot)));
                Ok(line!("message.foundry_settlements.bought", "Bought %s %s for %s silver.", offer.lot, short(base).replace('_', " "), price))
            }
            Act::Sell(item) => {
                let car = self.trade.caravan.as_ref().filter(|c| !c.departing).ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
                if !car.kind.accepts_item(item) {
                    return Err(line!("message.foundry_settlements.trader_refuses", "The trader will not buy that."));
                }
                let have = self.rt.trade.stock.get(item).copied().unwrap_or(0);
                let n = if all { have } else { have.min(sell_lot(item)) };
                if n == 0 {
                    return Err(line!("message.foundry_settlements.nothing_to_sell", "The stockpile has none of that."));
                }
                let price = sell_price(item, n, terms).unwrap_or(0);
                if price == 0 {
                    return Err(line!("message.foundry_settlements.worth_nothing", "That is worth less than one silver."));
                }
                if car.purse < price {
                    return Err(line!("message.foundry_settlements.trader_poor", "%s can't pay %s silver (has %s).", car.name.clone(), price, car.purse));
                }
                let car = self.trade.caravan.as_mut().ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
                car.purse -= price;
                let faction = car.faction;
                self.factions.add_trade(faction, price, now);
                self.rt.trade.stock.insert(item.clone(), have - n);
                *self.rt.trade.stock.entry(SILVER.to_owned()).or_default() += price;
                self.rt.trade.moves.push((item.clone(), -i64::from(n)));
                self.rt.trade.moves.push((SILVER.to_owned(), i64::from(price)));
                Ok(line!("message.foundry_settlements.sold", "Sold %s %s for %s silver.", n, short(item).replace('_', " "), price))
            }
            Act::Captive(i) => {
                let car = self.trade.caravan.as_ref().filter(|c| !c.departing && c.kind == Kind::Slaver).ok_or_else(|| line!("message.foundry_settlements.no_slaver", "No slaver is here."))?;
                let cap = car.captives.get(*i).ok_or_else(|| line!("message.foundry_settlements.sold_out", "Sold out."))?.clone();
                if silver < cap.price {
                    return Err(line!("message.foundry_settlements.cant_afford", "The stockpile does not hold %s silver.", cap.price));
                }
                let cells = self.jail_cells();
                let held = self.rt.trade.captives.len();
                if self.free_cot(&cells).is_none() || cells.len() <= self.prisoners().len() + held {
                    return Err(line!("message.foundry_settlements.no_cell", "No free prison cell for a captive."));
                }
                let car = self.trade.caravan.as_mut().ok_or_else(|| line!("message.foundry_settlements.no_slaver", "No slaver is here."))?;
                car.captives.remove(*i);
                car.purse += cap.price;
                let faction = car.faction;
                self.factions.add_trade(faction, cap.price, now);
                self.rt.trade.stock.insert(SILVER.to_owned(), silver - cap.price);
                self.rt.trade.moves.push((SILVER.to_owned(), -i64::from(cap.price)));
                self.rt.trade.captives.push((cap.name.clone(), cap.kind, cap.price));
                Ok(line!("message.foundry_settlements.captive_bought", "Bought %s for %s silver.", cap.name, cap.price))
            }
            Act::Hire(uuid) => {
                let g = self.trade.guests.iter().find(|g| g.uuid == *uuid).cloned().ok_or_else(|| line!("message.foundry_settlements.no_hireling", "Nobody here is looking for work."))?;
                let fee = g.role.hire_fee().ok_or_else(|| line!("message.foundry_settlements.no_hireling", "Nobody here is looking for work."))?;
                let free = events::stay_done(&g, now);
                let pay = if free { 0 } else { fee };
                let overhead = self.airship_overhead();
                let silver = if overhead { self.rt.trade.home_silver } else { silver };
                if silver < pay {
                    return Err(line!("message.foundry_settlements.cant_afford", "The stockpile does not hold %s silver.", pay));
                }
                if self.colonists.iter().filter(|c| c.prisoner.is_none()).count() >= self.cap() {
                    return Err(line!("message.foundry_settlements.camp_full", "The camp is full."));
                }
                // The roster entry exists now; the adapter renames the entity on its next pass.
                self.join_guest(*uuid, now).ok_or_else(|| line!("message.foundry_settlements.camp_full", "The camp is full."))?;
                if pay > 0 {
                    if overhead {
                        self.rt.trade.home_silver = silver - pay;
                    } else {
                        self.rt.trade.stock.insert(SILVER.to_owned(), silver - pay);
                    }
                    self.rt.trade.moves.push((SILVER.to_owned(), -i64::from(pay)));
                }
                Ok(line!("message.foundry_settlements.guest_hired", "%s will join the camp (%s silver).", g.name, pay))
            }
            Act::Accept => self.accept_cart(now),
            Act::GuestPage(_)
            | Act::AdjustItem { .. }
            | Act::AdjustLimit { .. }
            | Act::TogglePrisoner(_)
            | Act::ToggleAnimal(_)
            | Act::ToggleCaptive(_)
            | Act::Reset => unreachable!(),
        }
    }

    fn accept_cart(&mut self, now: u64) -> Result<Line, Line> {
        let car = self.trade.caravan.as_ref().filter(|c| !c.departing).ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
        if self.rt.trade.cart.is_empty() {
            return Err(line!("message.foundry_settlements.trade_empty", "Nothing selected to trade."));
        }
        let kind = car.kind;
        let (takes_prisoners, takes_animals) = (car.accepts_prisoners(), car.accepts_animals());
        let faction = car.faction;
        let cart = self.rt.trade.cart.clone();
        // Server re-validates every item, prisoner, animal, and captive in the cart.
        for (item, &qty) in &cart.items {
            if qty > 0 {
                if self.trader_item_count(item) < qty as u32 {
                    return Err(line!("message.foundry_settlements.sold_out", "Sold out."));
                }
            } else if qty < 0 {
                if !kind.accepts_item(item) {
                    return Err(line!("message.foundry_settlements.trader_refuses", "The trader will not buy that."));
                }
                let have = self.rt.trade.stock.get(item).copied().unwrap_or(0);
                if have < (-qty) as u32 {
                    return Err(line!("message.foundry_settlements.nothing_to_sell", "The stockpile has none of that."));
                }
            }
        }
        if !cart.sell_prisoners.is_empty() && !takes_prisoners {
            return Err(line!("message.foundry_settlements.trader_refuses", "The trader will not buy that."));
        }
        for &pid in &cart.sell_prisoners {
            if self.pvp.holds(pid) || !self.index(pid).is_some_and(|i| self.colonists[i].prisoner.is_some()) {
                return Err(line!("message.foundry_settlements.nothing_to_sell", "The stockpile has none of that."));
            }
        }
        if !cart.sell_animals.is_empty() && !takes_animals {
            return Err(line!("message.foundry_settlements.trader_refuses", "The trader will not buy that."));
        }
        for &aid in &cart.sell_animals {
            if !self.herd.iter().any(|a| a.uuid == aid && a.data.corpse.is_none()) {
                return Err(line!("message.foundry_settlements.nothing_to_sell", "The stockpile has none of that."));
            }
            if self.animal_on_caravan(aid) {
                return Err(line!("message.foundry_settlements.animal_on_caravan", "That animal is with a caravan."));
            }
        }
        if !cart.buy_captives.is_empty() && kind != Kind::Slaver {
            return Err(line!("message.foundry_settlements.no_slaver", "No slaver is here."));
        }
        for &idx in &cart.buy_captives {
            if idx >= car.captives.len() {
                return Err(line!("message.foundry_settlements.sold_out", "Sold out."));
            }
        }
        let summary = self.trade_cart_summary();
        if !summary.can_afford {
            return Err(line!("message.foundry_settlements.cant_afford", "The stockpile does not hold %s silver.", summary.colony_pays));
        }
        if !summary.has_cells {
            return Err(line!("message.foundry_settlements.no_cell", "No free prison cell for a captive."));
        }

        // Apply item transfers both ways.
        for (item, &qty) in &cart.items {
            if qty > 0 {
                let mut left = qty as u32;
                if let Some(car) = self.trade.caravan.as_mut() {
                    for o in car.offers.iter_mut().filter(|o| o.item == *item && o.left > 0) {
                        if left == 0 {
                            break;
                        }
                        let total = o.lot.saturating_mul(o.left);
                        let take = left.min(total);
                        let rem = total - take;
                        if rem == 0 {
                            o.left = 0;
                        } else if rem % o.lot == 0 {
                            o.left = rem / o.lot;
                        } else {
                            o.lot = 1;
                            o.left = rem;
                        }
                        left -= take;
                    }
                }
                let base = parse_book_move(item).map_or(item.as_str(), |(id, _, _)| id);
                *self.rt.trade.stock.entry(base.to_owned()).or_default() += qty as u32;
                self.rt.trade.moves.push((item.clone(), i64::from(qty)));
            } else if qty < 0 {
                let n = (-qty) as u32;
                let have = self.rt.trade.stock.get(item).copied().unwrap_or(0);
                self.rt.trade.stock.insert(item.clone(), have.saturating_sub(n));
                self.rt.trade.moves.push((item.clone(), -i64::from(n)));
            }
        }

        // Sell prisoners: remove from colony, dismiss entity, apply mood hit.
        for pid in cart.sell_prisoners {
            if let Some(pkind) = self.index(pid).and_then(|i| self.colonists[i].prisoner.as_ref().map(|p| p.kind)) {
                self.remove(pid);
                self.rt.trade.dismiss_prisoners.push(pid);
                self.rt.jail.events.push(JailEvent::Sold { kind: pkind });
                self.thought_all(&PRISONER_SOLD, now);
            }
        }

        // Sell tamed animals: remove from herd, despawn entity.
        for aid in cart.sell_animals {
            if let Some(pos) = self.herd.iter().position(|a| a.uuid == aid) {
                self.herd.remove(pos);
                self.rt.trade.despawn.push(aid);
            }
        }

        // Buy slaver captives (remove in descending index order so indices stay valid).
        let mut cap_indices = cart.buy_captives;
        cap_indices.sort_unstable();
        cap_indices.dedup();
        for idx in cap_indices.into_iter().rev() {
            if let Some(car) = self.trade.caravan.as_mut() {
                if idx < car.captives.len() {
                    let cap = car.captives.remove(idx);
                    self.rt.trade.captives.push((cap.name, cap.kind, cap.price));
                }
            }
        }

        // Settle silver / emeralds and goodwill (excess beyond trader purse becomes a gift).
        let silver = self.rt.trade.stock.get(SILVER).copied().unwrap_or(0);
        if summary.colony_pays > 0 {
            self.rt.trade.stock.insert(SILVER.to_owned(), silver.saturating_sub(summary.colony_pays));
            self.rt.trade.moves.push((SILVER.to_owned(), -i64::from(summary.colony_pays)));
            if let Some(car) = self.trade.caravan.as_mut() {
                car.purse = car.purse.saturating_add(summary.colony_pays);
            }
        } else if summary.trader_pays > 0 {
            self.rt.trade.stock.insert(SILVER.to_owned(), silver.saturating_add(summary.trader_pays));
            self.rt.trade.moves.push((SILVER.to_owned(), i64::from(summary.trader_pays)));
            if let Some(car) = self.trade.caravan.as_mut() {
                car.purse = car.purse.saturating_sub(summary.trader_pays);
            }
        }
        let traded = summary.buy_total.saturating_add(summary.trader_pays);
        if traded > 0 {
            self.factions.add_trade(faction, traded, now);
        }
        if summary.gift_excess > 0 {
            self.factions.gift(faction, summary.gift_excess, now);
        }
        self.rt.trade.cart.clear();
        if summary.gift_excess > 0 {
            Ok(line!("message.foundry_settlements.trade_done_gift", "Trade completed (%s silver as gift).", summary.gift_excess))
        } else {
            Ok(line!("message.foundry_settlements.trade_done", "Trade completed."))
        }
    }
}

/// A caravan's goods: five to eight different items of its pool, one to three lots of each.
pub fn make_offers(kind: Kind, r: u64) -> Vec<Offer> {
    let mut pool: Vec<(String, u32)> = kind.pool().iter().map(|(i, l)| ((*i).to_owned(), *l)).collect();
    pool.extend(super::ores::trader_pool(kind.key()));
    let total = (5 + (r % 4) as usize).min(pool.len());
    let from_pool = if kind == Kind::Exotic { total.saturating_sub(2) } else { total };
    let mut picked: Vec<usize> = Vec::new();
    let mut k = 0u64;
    while picked.len() < from_pool && k < 200 {
        let i = (roll(r ^ k.wrapping_mul(0x9E37)) % pool.len() as u64) as usize;
        if !picked.contains(&i) {
            picked.push(i);
        }
        k += 1;
    }
    picked.sort_unstable();
    let mut offers: Vec<Offer> = picked
        .into_iter()
        .enumerate()
        .map(|(j, i)| Offer { item: pool[i].0.clone(), lot: pool[i].1, left: 1 + (roll(r ^ (j as u64 + 99)) % 3) as u32 })
        .collect();
    if kind == Kind::Exotic {
        offers.push(Offer { item: GLOBE_PATTERN.to_owned(), lot: 1, left: 1 });
        let (ench, max_lvl) = BOOK_ENCHANTS[(roll(r ^ 0xB00C) % BOOK_ENCHANTS.len() as u64) as usize];
        let lvl = 1 + (roll(r ^ 0xB00D) % u64::from(max_lvl)) as u32;
        offers.push(Offer { item: book_move(ench, lvl), lot: 1, left: 1 });
        // Rarely one relic part, a single piece, in place of the first pool item.
        let rare = roll(r ^ 0xA2C0);
        if rare % RELIC_ONE_IN == 0 {
            if let Some(first) = offers.first_mut() {
                let part = RELIC_PARTS[(rare / RELIC_ONE_IN % RELIC_PARTS.len() as u64) as usize];
                *first = Offer { item: part.to_owned(), lot: 1, left: 1 };
            }
        }
        // Very rarely one revival serum (~1 in 12 exotic caravans, at most 1 in stock).
        let serum = roll(r ^ 0x5E20);
        if serum % REVIVAL_SERUM_ONE_IN == 0 {
            offers.push(Offer { item: super::revival::SERUM_ITEM.to_owned(), lot: 1, left: 1 });
        }
        if roll(r ^ 0x57A2) % STARFALL_ONE_IN == 0 {
            offers.push(Offer { item: STARFALL_SHELL.to_owned(), lot: 1, left: 1 });
        }
    }
    let gear = roll(r ^ 0x6EA2);
    let device = match kind {
        Kind::Exotic if gear % ROD_ONE_IN == 0 => Some([Gear::StunRod, Gear::FrenzyRod][(gear / ROD_ONE_IN % 2) as usize]),
        Kind::Combat if gear % LAUNCHER_ONE_IN == 0 => Some([Gear::TripleLauncher, Gear::SiegeLauncher][(gear / LAUNCHER_ONE_IN % 2) as usize]),
        _ => None,
    };
    offers.extend(device.map(|d| Offer { item: d.item().to_owned(), lot: 1, left: 1 }));
    offers
}

/// The slaver's captives: two to four, mostly innocents.
pub fn make_captives(camp: &Camp, r: u64) -> Vec<Captive> {
    let n = 2 + (r >> 4) % 3;
    (0..n)
        .map(|k| {
            let x = roll(r ^ 0xCA97 ^ k);
            let kind = match x % 4 {
                0 | 1 => prison::Kind::Innocent,
                2 => prison::Kind::Barbarian,
                _ => prison::Kind::Raider,
            };
            let base = match kind {
                prison::Kind::Innocent => 250,
                prison::Kind::Barbarian => 350,
                _ => 300,
            };
            let mut name = pick_name(camp, x >> 8);
            name = format!("{name} {}", ["the Quiet", "of the Marsh", "the Tall", "Two-Rivers"][(x >> 16) as usize % 4]);
            Captive { name, kind, price: base + ((x >> 24) % 150) as u32 }
        })
        .collect()
}

impl Caravan {
    /// The `/foundry guests` row for this caravan and the faction that sent it.
    pub fn list_line(&self, sender: Option<&super::factions::Faction>) -> Line {
        let goodwill = super::line::signed(&format!("{:.0}", sender.map_or(0.0, |f| f.goodwill)));
        line!("message.foundry_settlements.guests_caravan", "Caravan: %s (%s), purse %s, from %s, goodwill %s", &self.name, self.title(), self.purse, sender.map(|f| f.name.clone()).unwrap_or_default(), goodwill)
    }
}
