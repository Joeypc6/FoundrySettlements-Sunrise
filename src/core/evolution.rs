//! FACTIONS-EVO E1: the world-wide evolution factor, Factorio's shape
//! (<https://wiki.factorio.com/enemies#Evolution>). The weighted raw sums are saved, never the factor:
//! `evo = S / (1 + S)`, so a small increase `dS` raises it by `(1 - evo)^2 x dS`. It only grows and never
//! reaches 1. Pure: the world feeds the inputs (slice WS) and the raid code reads [`raid_mods`].

use super::beauty::Quality;
use super::camp::Camp;
use super::rules::Rules;
use super::{Line, Pos, World};
use crate::line;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Game ticks of one evolution day (`game_time`: sleeping and `/time set` don't count).
pub const DAY: u64 = 24_000;
/// Industry points: a block placed on a claim, a smelt on a claim, a colonist with a job (per day).
pub const PLACE_POINTS: u32 = 1;
pub const SMELT_POINTS: u32 = 2;
pub const WORKER_POINTS: u32 = 20;
/// The most block positions remembered in one day, whatever the daily cap says; past it a placement
/// counts nothing.
pub const MAX_PLACED_POSITIONS: usize = 65_536;
/// The factor where each tier starts (tiers 0..=5).
pub const THRESHOLDS: [f64; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 0.9];

/// The weighted raw sums, one per source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Evolution {
    pub time: f64,
    pub colony: f64,
    pub industry: f64,
    pub fighting: f64,
}

/// What one game day adds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DayInput {
    /// At least one colony exists (time counts only then).
    pub has_colony: bool,
    /// [`colony_points`] of all camps.
    pub colony_points: f64,
    /// Industry points of the day (the daily cap is applied here too).
    pub industry_points: u32,
    /// Faction colonies and camps destroyed.
    pub destroyed: u32,
    /// Faction members killed by a player or colonist.
    pub kills: u32,
}

impl Evolution {
    /// `S`, the sum of the sources.
    pub fn sum(&self) -> f64 {
        self.time + self.colony + self.industry + self.fighting
    }

    /// The evolution factor, 0 up to (never reaching) 1.
    pub fn factor(&self) -> f64 {
        let s = self.sum();
        if s > 0.0 { s / (1.0 + s) } else { 0.0 }
    }

    /// The factor split over its sources (time, colony, industry, fighting); adds up to [`Self::factor`].
    pub fn breakdown(&self) -> [f64; 4] {
        let s = self.sum();
        if s <= 0.0 {
            return [0.0; 4];
        }
        let evo = self.factor();
        [self.time, self.colony, self.industry, self.fighting].map(|v| evo * v / s)
    }

    /// Adds one day's input with the weights of `rules` (millionths). Nothing when evolution is off.
    pub fn add_day(&mut self, rules: &Rules, input: &DayInput) {
        if !rules.evolution_enabled {
            return;
        }
        let w = |weight: i32| f64::from(weight.max(0)) * 1e-6;
        if input.has_colony {
            self.time += w(rules.evolution_time_weight);
        }
        if input.colony_points > 0.0 && input.colony_points.is_finite() {
            self.colony += w(rules.evolution_colony_weight) * input.colony_points / 10.0;
        }
        let industry = input.industry_points.min(industry_cap(rules));
        self.industry += w(rules.evolution_industry_weight) * f64::from(industry) / 1000.0;
        self.fighting += w(rules.evolution_destroy_weight) * f64::from(input.destroyed) + w(rules.evolution_kill_weight) * f64::from(input.kills);
    }

    /// Debug (tests only, may lower): scales the sources so the factor is `permille / 1000` (at most 999);
    /// with nothing gathered yet, it all counts as time.
    pub fn set_permille(&mut self, permille: u32) {
        let target = f64::from(permille.min(999)) / 1000.0;
        let sum = target / (1.0 - target);
        let now = self.sum();
        if now > 0.0 {
            let k = sum / now;
            self.time *= k;
            self.colony *= k;
            self.industry *= k;
            self.fighting *= k;
        } else {
            self.time = sum;
        }
    }

    /// `Evolution 0.372 (Medieval): time 0.152, ...`
    pub fn describe(&self) -> Line {
        let f = |v: f64| format!("{v:.3}");
        let [time, colony, industry, fighting] = self.breakdown();
        line!(
            "message.foundry_settlements.evolution_report",
            "Evolution %s (%s): time %s, colony %s, industry %s, fighting %s",
            f(self.factor()),
            tier_name(tier(self.factor())),
            f(time),
            f(colony),
            f(industry),
            f(fighting)
        )
    }
}

fn industry_cap(rules: &Rules) -> u32 {
    rules.evolution_industry_daily_cap.max(0) as u32
}

/// One camp's colony points: adult colonists + building levels + wealth in emeralds / 100.
pub fn camp_points(adults: usize, building_levels: u32, wealth_emeralds: f64) -> f64 {
    adults as f64 + f64::from(building_levels) + wealth_emeralds.max(0.0) / 100.0
}

/// One camp's share of a day: its [`camp_points`] and its colonists with a job.
pub fn camp_day(camp: &Camp, w: &dyn World) -> (f64, u32) {
    let free = || camp.colonists.iter().filter(|c| c.prisoner.is_none());
    let levels: u32 = super::raids::buildings(camp).iter().map(|b| b.level).sum();
    let stock: f64 = (camp.rt.stockpiles.iter())
        .filter_map(|&p| w.container(p))
        .flatten()
        .filter_map(|(item, n)| Some(f64::from(super::traders::value(&item)?) * f64::from(n)))
        .sum();
    let rooms: f64 = camp.rt.rooms.rooms.iter().map(|r| f64::from(r.stats.wealth)).sum();
    let emeralds = (stock + rooms) / f64::from(super::factions::SILVER_PER_EMERALD);
    (camp_points(free().count(), levels, emeralds), free().filter(|c| c.hired.is_some()).count() as u32)
}

/// All camps' points: the largest counts fully, every other one a quarter.
pub fn colony_points(camps: &[f64]) -> f64 {
    let largest = camps.iter().copied().fold(0.0, f64::max);
    let total: f64 = camps.iter().map(|p| p.max(0.0)).sum();
    largest + 0.25 * (total - largest)
}

/// Today's gathered inputs, applied at the end of the day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Today {
    pub industry: u32,
    pub kills: u32,
    pub destroyed: u32,
    /// Positions that already counted today (not saved).
    #[serde(skip)]
    placed: HashSet<Pos>,
}

impl Today {
    fn add_industry(&mut self, rules: &Rules, points: u32) {
        self.industry = self.industry.saturating_add(points).min(industry_cap(rules));
    }

    /// A block placed on a claim, by a player or a colonist. Each position counts once a day, so placing
    /// and breaking one block does nothing more. Whether it counted.
    pub fn placed(&mut self, rules: &Rules, at: Pos) -> bool {
        if !rules.evolution_enabled || self.industry >= industry_cap(rules) || self.placed.len() >= MAX_PLACED_POSITIONS || !self.placed.insert(at) {
            return false;
        }
        self.add_industry(rules, PLACE_POINTS);
        true
    }

    /// A furnace, blast furnace or smoker smelt on a claim.
    pub fn smelted(&mut self, rules: &Rules) {
        if rules.evolution_enabled {
            self.add_industry(rules, SMELT_POINTS);
        }
    }

    /// A faction member killed by a player or colonist (raiders included).
    pub fn killed(&mut self, rules: &Rules) {
        if rules.evolution_enabled {
            self.kills = self.kills.saturating_add(1);
        }
    }

    /// A faction colony or camp destroyed.
    pub fn destroyed(&mut self, rules: &Rules) {
        if rules.evolution_enabled {
            self.destroyed = self.destroyed.saturating_add(1);
        }
    }
}

/// What the world saves: the factor's sums, today's inputs and the day they belong to. Older saves have
/// none of it and start at 0.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EvoState {
    pub evolution: Evolution,
    pub today: Today,
    /// `game_time / DAY` of today; `None` until the first tick sees the world.
    pub day: Option<u64>,
}

impl EvoState {
    /// Whether a day has ended at `game_time` (call [`Self::end_day`] then). The first call only notes the
    /// day; the day never goes back.
    pub fn new_day(&mut self, game_time: u64) -> bool {
        let day = game_time / DAY;
        match self.day {
            Some(d) if day <= d => false,
            before => {
                self.day = Some(day);
                before.is_some()
            }
        }
    }

    /// Closes the day: today's inputs, the camps' points and their `workers` (colonists with a job) go into
    /// the factor, and today starts empty. The tier reached, if one was crossed.
    pub fn end_day(&mut self, rules: &Rules, has_colony: bool, colony_points: f64, workers: u32) -> Option<u8> {
        let mut today = std::mem::take(&mut self.today);
        if rules.evolution_enabled {
            today.add_industry(rules, workers.saturating_mul(WORKER_POINTS));
        }
        let before = tier(self.evolution.factor());
        let input = DayInput { has_colony, colony_points, industry_points: today.industry, destroyed: today.destroyed, kills: today.kills };
        self.evolution.add_day(rules, &input);
        let after = tier(self.evolution.factor());
        (after > before).then_some(after)
    }

    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("evolution always serializes")
    }

    /// Decodes a saved state; unreadable text starts at 0.
    pub fn decode(text: &str) -> EvoState {
        serde_json::from_str(text).unwrap_or_default()
    }
}

/// The tier (0..=5) of a factor.
pub fn tier(evo: f64) -> u8 {
    THRESHOLDS.iter().skip(1).filter(|t| evo >= **t).count() as u8
}

/// A faction's tech tier: tribes and barbarians (`primitive`) run one behind.
pub fn faction_tier(evo: f64, primitive: bool) -> u8 {
    tier(evo).saturating_sub(u8::from(primitive))
}

pub fn tier_name(tier: u8) -> Line {
    match tier {
        0 => line!("message.foundry_settlements.evolution_tier_rough", "Rough"),
        1 => line!("message.foundry_settlements.evolution_tier_medieval", "Medieval"),
        2 => line!("message.foundry_settlements.evolution_tier_iron", "Iron"),
        3 => line!("message.foundry_settlements.evolution_tier_veteran", "Veteran"),
        4 => line!("message.foundry_settlements.evolution_tier_elite", "Elite"),
        _ => line!("message.foundry_settlements.evolution_tier_apex", "Apex"),
    }
}

/// The line everyone sees when a tier is crossed.
pub fn tier_crossed(tier: u8) -> Line {
    line!("message.foundry_settlements.evolution_tier_up", "The factions grow stronger: %s.", tier_name(tier))
}

/// The armour a tier adds to faction fighters (a piece the raid already sets is only replaced by a better one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Armour {
    None,
    /// Chainmail helmet and chestplate.
    Chainmail,
    /// Iron helmet and chestplate.
    Iron,
    /// Full iron.
    FullIron,
    Diamond,
    /// Diamond, chiefs in netherite.
    DiamondNetheriteChiefs,
}

/// A tier's gear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gear {
    pub armour: Armour,
    /// Quality of the pieces the tier adds.
    pub quality: Quality,
    /// Quality of the chiefs' pieces.
    pub chief_quality: Quality,
    pub enchanted_weapons: bool,
}

pub fn gear(tier: u8) -> Gear {
    let (armour, quality) = match tier {
        0 => (Armour::None, Quality::Poor),
        1 => (Armour::Chainmail, Quality::Normal),
        2 => (Armour::Iron, Quality::Good),
        3 => (Armour::FullIron, Quality::Excellent),
        4 => (Armour::Diamond, Quality::Masterwork),
        _ => (Armour::DiamondNetheriteChiefs, Quality::Masterwork),
    };
    let chief_quality = if tier >= 5 { Quality::Legendary } else { quality };
    Gear { armour, quality, chief_quality, enchanted_weapons: tier >= 3 }
}

/// What a tier adds to a MineColonies horde. The culture's own units and shares stay at every tier;
/// these join on top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    pub witches: u32,
    pub evokers: u32,
    pub ravagers: u32,
    /// The ravagers carry riders.
    pub ravager_riders: bool,
    /// How many of the horde's own chiefs get double health.
    pub elite_chiefs: u32,
}

/// The extras of a horde of `amount` raiders at `tier` (RAIDS 1.5).
pub fn extras(tier: u8, amount: u32) -> Extras {
    let casters = u32::from(tier >= 2 && amount >= 10);
    let ravagers = if tier >= 3 { amount / 12 } else { 0 };
    let elite_chiefs = match tier {
        _ if amount == 0 => 0,
        0..=3 => 0,
        4 => (amount / 20).max(1),
        _ => (amount / 10).max(1),
    };
    Extras { witches: casters, evokers: casters, ravagers, ravager_riders: tier >= 4 && ravagers > 0, elite_chiefs }
}

/// Evolution does not shorten raid spacing below these many nights (a lower configured value is kept).
const AVERAGE_NIGHTS_FLOOR: u32 = 5;
const MIN_NIGHTS_FLOOR: u32 = 3;

/// How evolution changes a raid (RAIDS 1.5). At `evo = 0` it changes nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaidMods {
    /// Multiplies inside the amount formula's `floor`, before the raider cap.
    pub size_mult: f64,
    /// Multiplies the nights between raids; use [`Self::average_nights`] and [`Self::min_nights`].
    pub nights_mult: f64,
    pub tier: u8,
}

pub fn raid_mods(evo: f64) -> RaidMods {
    let evo = if evo.is_finite() { evo.clamp(0.0, 1.0) } else { 0.0 };
    RaidMods { size_mult: 1.0 + 1.5 * evo, nights_mult: 1.0 - 0.5 * evo, tier: tier(evo) }
}

impl RaidMods {
    fn shortened(&self, configured: u32, floor: u32) -> u32 {
        let short = (f64::from(configured) * self.nights_mult).round() as u32;
        // The floor itself is capped at the configured value, so it never lengthens a low setting.
        short.max(floor.min(configured))
    }

    /// The average nights between raids, from the configured value.
    pub fn average_nights(&self, configured: u32) -> u32 {
        self.shortened(configured, AVERAGE_NIGHTS_FLOOR)
    }

    /// The least nights between raids, from the configured value.
    pub fn min_nights(&self, configured: u32) -> u32 {
        self.shortened(configured, MIN_NIGHTS_FLOOR)
    }
}

#[cfg(test)]
#[path = "tests/evolution_tests.rs"]
mod evolution_tests;
