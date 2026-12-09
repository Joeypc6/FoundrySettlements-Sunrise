//! Traders (RC2), after the colony sim's Trade page: caravans arrive on a seeded schedule (about five a
//! 60-day year, six or more days apart, none in the first five days; a friendly neighbourhood sends
//! more), a lead trader the player talks to (`/foundry trade`), the colony sells at 60% of an item's
//! value and buys at 140% (better with the talker's skill), the trader's purse is limited, and the
//! currency is vanilla emeralds (the stockpile is the treasury). Four kinds of caravan: bulk goods, a
//! combat supplier, exotic wares, a slaver (sells captives into a free prison cell, where the warden
//! can recruit them: the `jail.rs` path). Some visitors can be hired.
//!
//! Traders walk in from the colony's edge as `colonist` entities that are no colonists (the adapter's
//! `guest_*` methods), like the prisoners' entities. Everything here is plain Rust over the `World`
//! trait and is unit-tested with a mock (`trade_tests.rs`).

use super::camp::Camp;
use super::events::{self, EventState, Guest, Role};
use super::factions::{Status, visit_chance};
use super::prison;
use super::recreation::roll;
use super::{BlockView, Counts, Line, Pos, Vec3, World, dist2, hazard, short};
use crate::line;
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
/// The currency.
pub const EMERALD: &str = "minecraft:emerald";
/// Value units in one emerald.
pub const UNITS: u32 = 10;
/// The colony sells to a trader at this share of the value, and buys from one at this multiple.
pub const SELL_MULT: f64 = 0.6;
pub const BUY_MULT: f64 = 1.4;
/// Ticks between the trade and guest passes.
pub const SCAN: u64 = 20;

/// What a caravan brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Bulk,
    Combat,
    Exotic,
    Slaver,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Bulk, Kind::Combat, Kind::Exotic, Kind::Slaver];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Bulk => "bulk",
            Kind::Combat => "combat",
            Kind::Exotic => "exotic",
            Kind::Slaver => "slaver",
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
        }
    }

    /// Emeralds the trader carries.
    pub fn purse(self, r: u64) -> u32 {
        let (lo, span): (u32, u32) = match self {
            Kind::Bulk => (80, 60),
            Kind::Combat => (60, 50),
            Kind::Exotic => (160, 100),
            Kind::Slaver => (100, 80),
        };
        lo + (r % span as u64) as u32
    }

    /// What this kind may offer: item and lot size.
    pub fn pool(self) -> &'static [(&'static str, u32)] {
        match self {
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
            ],
            Kind::Exotic => &[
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
}

/// An item's value in units (ten make an emerald); `None`: the trader won't take it.
pub fn value(item: &str) -> Option<u32> {
    let item = parse_book_move(item).map_or(item, |(id, _, _)| id);
    Some(match item {
        "minecraft:cobblestone" => 1,
        "minecraft:wheat"
        | "minecraft:carrot"
        | "minecraft:potato"
        | "minecraft:bone"
        | "foundry_settlements:rice"
        | "foundry_settlements:corn"
        | "foundry_settlements:soybean"
        | "foundry_settlements:rice_seeds"
        | "foundry_settlements:corn_seeds"
        | "foundry_settlements:strawberry_seeds"
        | "foundry_settlements:soybean_seeds" => 2,
        "minecraft:apple" | "minecraft:oak_log" | "foundry_settlements:strawberry" => 3,
        "minecraft:string" | "minecraft:white_wool" | "minecraft:bread" | "foundry_settlements:rice_bowl" => 5,
        "minecraft:coal" | "minecraft:redstone" | "minecraft:gunpowder" | "minecraft:glowstone_dust" | "minecraft:lapis_lazuli" | "foundry_settlements:roasted_corn" => 6,
        "minecraft:cooked_beef" | "minecraft:cooked_porkchop" | "minecraft:cooked_mutton" | "minecraft:leather" | "minecraft:copper_ingot" | "minecraft:slime_ball" | "foundry_settlements:soybean_stew" => 8,
        "minecraft:cooked_chicken" => 6,
        "minecraft:arrow" => 2,
        "minecraft:iron_ingot" | "minecraft:honey_bottle" => 15,
        "minecraft:gold_ingot" | "minecraft:book" => 30,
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
        // The colony sim's 2 800 silver at 30 to the emerald is about 90 emeralds to buy (640 x 1.4 / 10).
        i if RELIC_PARTS.contains(&i) => RELIC_VALUE,
        // Revival serum: ~140 emeralds to buy (1000 x 1.4 / 10), rarer and pricier than relic parts.
        i if i == super::revival::SERUM_ITEM => REVIVAL_SERUM_VALUE,
        _ => return super::ores::trade_value(item),
    })
}

/// What a relic part is worth, in value units.
const RELIC_VALUE: u32 = 640;
/// The relic parts (`bionics`): only an exotic merchant ever has one.
pub const RELIC_PARTS: [&str; 3] = ["foundry_settlements:relic_arm", "foundry_settlements:relic_leg", "foundry_settlements:relic_eye"];
/// One exotic caravan in this many brings a relic part.
pub const RELIC_ONE_IN: u64 = 8;
/// What a revival serum is worth, in value units (~140 emeralds to buy at level 1).
const REVIVAL_SERUM_VALUE: u32 = 1000;
/// One exotic caravan in this many brings a revival serum (rarer than relic parts).
pub const REVIVAL_SERUM_ONE_IN: u64 = 12;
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

/// Emeralds the colony gets for `n` of `item` (rounded down; 0: not worth the trip).
pub fn sell_price(item: &str, n: u32, level: u32) -> Option<u32> {
    let v = value(item)?;
    Some((f64::from(v) * f64::from(n) * SELL_MULT * social_mult(level) / f64::from(UNITS) + 1e-9).floor() as u32)
}

/// Emeralds the colony pays for `n` of `item` (rounded up, at least one).
pub fn buy_price(item: &str, n: u32, level: u32) -> Option<u32> {
    let v = value(item)?;
    Some(((f64::from(v) * f64::from(n) * BUY_MULT / social_mult(level) / f64::from(UNITS) - 1e-9).ceil() as u32).max(1))
}

/// How many of `item` one click sells: the fewest that pay at least an emerald (all of a dear item is one).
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
    /// The lead trader's name and entity.
    pub name: String,
    pub uuid: u128,
    pub arrived: u64,
    pub leaves: u64,
    /// Emeralds the trader has left to pay with.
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
const ALLY_CARAVANS: u64 = 2;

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
}

impl Default for TradeState {
    fn default() -> TradeState {
        TradeState { legacy_goodwill: legacy_goodwill(), called: None, start: None, next: 0, caravan: None, guests: Vec::new(), events: EventState::default() }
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
}

/// The trade's runtime: the stockpile as the trade sees it, and the item moves still to do.
#[derive(Clone, Debug, Default)]
pub struct TradeRt {
    /// Stockpile counts of the sellable items and emeralds, as of the last pass (clicks adjust it).
    pub stock: Counts,
    /// Moves to make in the stockpile: item and signed count.
    pub moves: Vec<(String, i64)>,
    /// Captives bought and not yet locked in a cell: name, kind, price.
    pub captives: Vec<(String, prison::Kind, u32)>,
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
}

const NAMES: [&str; 24] = [
    "Aldric", "Brenna", "Corwin", "Dara", "Edric", "Fenna", "Garrick", "Hilda", "Ivor", "Jora", "Kestrel", "Lyra", "Marek", "Nessa", "Osric", "Petra", "Quill", "Rowan", "Sable", "Tobias", "Una", "Varek", "Wren", "Yara",
];

/// A name for a newcomer, not one a colonist or guest already has when one is free.
pub fn pick_name(camp: &Camp, r: u64) -> String {
    let used = |n: &str| {
        camp.colonists.iter().any(|c| c.name == n)
            || camp.kidnapped.iter().any(|k| k.info.name == n)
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

    /// One pass of trading: stockpile moves, the caravan, the guests and the random events.
    pub fn trade_tick(&mut self, w: &mut dyn World, now: u64) {
        if !self.colonists.is_empty() && self.colonists.iter().all(|c| c.prisoner.is_some()) {
            return;
        }
        if self.rt.trade.last.is_some_and(|t| now >= t && now < t + SCAN) {
            return;
        }
        self.rt.trade.last = Some(now);
        if self.trade.start.is_none() {
            self.trade.start = Some(now);
        }
        self.trade_stock(w);
        self.caravan_step(w, now);
        self.guests_step(w, now);
        self.captives_step(w, now);
        self.events_step(w, now);
    }

    /// Does the queued stockpile moves and re-reads what the stockpile holds of what is traded.
    fn trade_stock(&mut self, w: &mut dyn World) {
        let stockpiles = self.rt.stockpiles.clone();
        for (item, delta) in std::mem::take(&mut self.rt.trade.moves) {
            if delta < 0 {
                let mut left = (-delta) as u32;
                for &p in &stockpiles {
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
                if let (true, Some(&p)) = (left > 0, stockpiles.first()) {
                    w.stock_spill(p, &item, left);
                }
            }
        }
        let wanted = self.trade.caravan.is_some() || self.trade.guests.iter().any(|g| g.role.hire_fee().is_some());
        let mut stock = Counts::new();
        if wanted {
            for &p in &stockpiles {
                for (k, v) in w.container(p).unwrap_or_default() {
                    if k == EMERALD || value(&k).is_some() {
                        let free = v.saturating_sub(self.rt.reserved.get(&(p, k.clone())).copied().unwrap_or(0));
                        if free > 0 {
                            *stock.entry(k).or_default() += free;
                        }
                    }
                }
            }
        }
        self.rt.trade.stock = stock;
    }

    /// The caravan's arrival, trading stay and departure; the schedule's next arrival.
    fn caravan_step(&mut self, w: &mut dyn World, now: u64) {
        let Some(mut car) = self.trade.caravan.take() else {
            self.caravan_due(w, now);
            return;
        };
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
        let car = Caravan { kind, name: name.clone(), uuid, arrived: now, leaves: now + STAY, purse, offers, captives, spot, edge, departing: false, met: false, missing: 0, faction, pack_animals };
        w.guest_walk(uuid, spot, 0.9);
        // Two hands to carry the goods, and now and then someone looking for work.
        for k in 0..1 + (r >> 20) % 2 {
            let escort = format!("{} (guard)", pick_name(self, roll(seed ^ 0xE5C0 ^ k)));
            if let Ok(u) = w.guest_spawn(&escort, centre(edge)) {
                self.trade.guests.push(Guest { uuid: u, name: escort, role: Role::Escort, arrived: now, leaves: now + STAY, caravan: true, edge, faction: Some(faction), ..Guest::default() });
                w.guest_walk(u, [spot[0] + 1 + k as i32, spot[1], spot[2] + 1], 0.9);
            }
        }
        if roll(seed ^ 0x41E) % 100 < 50 {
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
        let car = Caravan { kind, name: name.clone(), uuid, arrived: now, leaves: now + STAY, purse: kind.purse(r >> 8), offers, captives: Vec::new(), spot, edge, departing: false, met: false, missing: 0, faction, pack_animals: Vec::new() };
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
                    self.rt.trade.moves.push((EMERALD.to_owned(), i64::from(price)));
                    self.rt.trade.stock.entry(EMERALD.to_owned()).and_modify(|n| *n += price).or_insert(price);
                    if let Some(c) = self.trade.caravan.as_mut() {
                        c.purse = c.purse.saturating_sub(price);
                    }
                    self.rt.jail.notes.push(line!("message.foundry_settlements.captive_refund", "No cell was free for %s: the emeralds came back.", name));
                }
            }
        }
    }

    /// Acts on a click in the trade screen. The message goes to the camp's people.
    pub fn trade_act(&mut self, act: &Act, all: bool, now: u64) -> bool {
        if let Act::GuestPage(page) = act {
            self.rt.trade.guest_page = *page;
            return false;
        }
        let result = self.trade_act_inner(act, all, now);
        let ok = result.is_ok();
        self.rt.jail.notes.push(match result {
            Ok(line) | Err(line) => line,
        });
        ok
    }

    fn trade_act_inner(&mut self, act: &Act, all: bool, now: u64) -> Result<Line, Line> {
        let level = self.social_level();
        let emeralds = self.rt.trade.stock.get(EMERALD).copied().unwrap_or(0);
        match act {
            Act::Buy(i) => {
                let car = self.trade.caravan.as_ref().filter(|c| !c.departing).ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
                let offer = car.offers.get(*i).filter(|o| o.left > 0).ok_or_else(|| line!("message.foundry_settlements.sold_out", "Sold out."))?.clone();
                let price = buy_price(&offer.item, offer.lot, level).ok_or_else(|| line!("message.foundry_settlements.not_for_sale", "Not for sale."))?;
                if emeralds < price {
                    return Err(line!("message.foundry_settlements.cant_afford", "The stockpile does not hold %s emeralds.", price));
                }
                let car = self.trade.caravan.as_mut().ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
                car.offers[*i].left -= 1;
                car.purse += price;
                let faction = car.faction;
                self.factions.add_trade(faction, price, now);
                self.rt.trade.stock.insert(EMERALD.to_owned(), emeralds - price);
                let base = parse_book_move(&offer.item).map_or(offer.item.as_str(), |(id, _, _)| id);
                *self.rt.trade.stock.entry(base.to_owned()).or_default() += offer.lot;
                self.rt.trade.moves.push((EMERALD.to_owned(), -i64::from(price)));
                self.rt.trade.moves.push((offer.item.clone(), i64::from(offer.lot)));
                Ok(line!("message.foundry_settlements.bought", "Bought %s %s for %s emeralds.", offer.lot, short(base).replace('_', " "), price))
            }
            Act::Sell(item) => {
                let car = self.trade.caravan.as_ref().filter(|c| !c.departing).ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
                let have = self.rt.trade.stock.get(item).copied().unwrap_or(0);
                let n = if all { have } else { have.min(sell_lot(item)) };
                if n == 0 {
                    return Err(line!("message.foundry_settlements.nothing_to_sell", "The stockpile has none of that."));
                }
                let price = sell_price(item, n, level).unwrap_or(0);
                if price == 0 {
                    return Err(line!("message.foundry_settlements.worth_nothing", "That is worth less than an emerald."));
                }
                if car.purse < price {
                    return Err(line!("message.foundry_settlements.trader_poor", "%s can't pay %s emeralds (has %s).", car.name.clone(), price, car.purse));
                }
                let car = self.trade.caravan.as_mut().ok_or_else(|| line!("message.foundry_settlements.no_caravan", "No trader is here."))?;
                car.purse -= price;
                let faction = car.faction;
                self.factions.add_trade(faction, price, now);
                self.rt.trade.stock.insert(item.clone(), have - n);
                *self.rt.trade.stock.entry(EMERALD.to_owned()).or_default() += price;
                self.rt.trade.moves.push((item.clone(), -i64::from(n)));
                self.rt.trade.moves.push((EMERALD.to_owned(), i64::from(price)));
                Ok(line!("message.foundry_settlements.sold", "Sold %s %s for %s emeralds.", n, short(item).replace('_', " "), price))
            }
            Act::Captive(i) => {
                let car = self.trade.caravan.as_ref().filter(|c| !c.departing && c.kind == Kind::Slaver).ok_or_else(|| line!("message.foundry_settlements.no_slaver", "No slaver is here."))?;
                let cap = car.captives.get(*i).ok_or_else(|| line!("message.foundry_settlements.sold_out", "Sold out."))?.clone();
                if emeralds < cap.price {
                    return Err(line!("message.foundry_settlements.cant_afford", "The stockpile does not hold %s emeralds.", cap.price));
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
                self.rt.trade.stock.insert(EMERALD.to_owned(), emeralds - cap.price);
                self.rt.trade.moves.push((EMERALD.to_owned(), -i64::from(cap.price)));
                self.rt.trade.captives.push((cap.name.clone(), cap.kind, cap.price));
                Ok(line!("message.foundry_settlements.captive_bought", "Bought %s for %s emeralds.", cap.name, cap.price))
            }
            Act::Hire(uuid) => {
                let g = self.trade.guests.iter().find(|g| g.uuid == *uuid).cloned().ok_or_else(|| line!("message.foundry_settlements.no_hireling", "Nobody here is looking for work."))?;
                let fee = g.role.hire_fee().ok_or_else(|| line!("message.foundry_settlements.no_hireling", "Nobody here is looking for work."))?;
                let free = events::stay_done(&g, now);
                let pay = if free { 0 } else { fee };
                if emeralds < pay {
                    return Err(line!("message.foundry_settlements.cant_afford", "The stockpile does not hold %s emeralds.", pay));
                }
                if self.colonists.iter().filter(|c| c.prisoner.is_none()).count() >= self.cap() {
                    return Err(line!("message.foundry_settlements.camp_full", "The camp is full."));
                }
                // The roster entry exists now; the adapter renames the entity on its next pass.
                self.join_guest(*uuid, now).ok_or_else(|| line!("message.foundry_settlements.camp_full", "The camp is full."))?;
                if pay > 0 {
                    self.rt.trade.stock.insert(EMERALD.to_owned(), emeralds - pay);
                    self.rt.trade.moves.push((EMERALD.to_owned(), -i64::from(pay)));
                }
                Ok(line!("message.foundry_settlements.hired", "%s will join the camp (%s emeralds).", g.name, pay))
            }
            Act::GuestPage(_) => unreachable!(),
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
    }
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
                prison::Kind::Innocent => 25,
                prison::Kind::Barbarian => 35,
                _ => 30,
            };
            let mut name = pick_name(camp, x >> 8);
            name = format!("{name} {}", ["the Quiet", "of the Marsh", "the Tall", "Two-Rivers"][(x >> 16) as usize % 4]);
            Captive { name, kind, price: base + ((x >> 24) % 15) as u32 }
        })
        .collect()
}
