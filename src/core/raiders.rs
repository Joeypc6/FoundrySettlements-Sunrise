//! RAIDS R1: what a raider is born with, ported from MineColonies (GPL-3.0; see NOTICE): its stats
//! (`RaiderMobUtils.java` and each unit's `initStatsFor`), hand and armour (`RaiderMobUtils.setEquipment`),
//! the evolution tier's gear and extra units (FACTIONS-EVO 2.4), and which model and texture draw it
//! (`core/client/render/mobs`). Pure: no engine type.

use super::beauty::Quality;
use super::body::Rng;
use super::evolution::{Armour, extras, gear};
use super::mobs::constructs::{self, is_construct};
use super::mobs::illagers::{PILLAGER, UNITS, VINDICATOR};
use super::raids::{Culture, Horde, RAIDERS, Role, member, raider};

/// Experience a raider drops (`BARBARIAN_EXP_DROP`).
pub const XP: i32 = 5;
/// `FOLLOW_RANGE * 2`.
pub const FOLLOW_RANGE: f64 = 70.0;
/// Movement speed, and the difficulty modifier from which it is a fifth faster.
const SPEED: f64 = 0.25;
const FAST_FROM: f64 = 2.4;
/// Ticks a raider cannot be hurt after it appears.
pub const SPAWN_PROTECTION: i32 = 40;
/// Reach of the locator-bar marker on a chief (RAIDS 3.5).
pub const MARKER_RANGE: f64 = 512.0;
/// The chiefs' marker colour (red).
pub const MARKER_COLOUR: u32 = 0xFF3030;

/// The extra units a tier adds.
pub const WITCH: &str = "minecraft:witch";
pub const EVOKER: &str = "minecraft:evoker";
pub const RAVAGER: &str = "minecraft:ravager";
/// An Illager raid brings one ravager for this many raiders.
const RAIDERS_PER_RAVAGER: u32 = 12;

/// The static id of anything a raid spawns: a raider type, a turned captive, or a tier's extra (hooks carry a borrowed one).
pub fn unit_id(kind: &str) -> Option<&'static str> {
    super::raids::raider_id(kind)
        .or_else(|| (kind == super::turned::ENTITY).then_some(super::turned::ENTITY))
        .or_else(|| [WITCH, EVOKER, RAVAGER, PILLAGER, VINDICATOR].into_iter().find(|&k| k == kind))
}

/// [`unit_id`] for a body in a fight: a tamed ravager is the colony's animal, not a raider.
pub fn unit_of(kind: &str, tamed: bool) -> Option<&'static str> {
    unit_id(kind).filter(|&k| !(tamed && k == RAVAGER))
}

/// Raider kinds no tame or downing rule may take. The ravager marches with raids but is a beast (MOBS section 3):
/// only one a raid has tagged is refused.
pub fn is_people(kind: &str) -> bool {
    kind != RAVAGER && unit_id(kind).is_some()
}

/// The raider type of a culture and role.
pub fn kind_of(culture: Culture, role: Role) -> &'static str {
    RAIDERS.iter().chain(&UNITS).find(|r| r.1 == culture && r.2 == role).map_or(RAIDERS[0].0, |r| r.0)
}

/// The id without the mod's namespace.
fn short(kind: &str) -> &str {
    kind.rsplit(':').next().unwrap_or(kind)
}

// ---------------------------------------------------------------------------------------------
// Stats (RAIDS 2.4)
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub health: f64,
    pub armour: f64,
    /// All of its melee damage: a raider's weapon adds none (`RaiderMeleeAI`).
    pub damage: f64,
    pub speed: f64,
    pub follow_range: f64,
}

/// The stats of a raider type at a colony raid level and difficulty modifier; `elite` doubles its
/// health (a tier 4+ chief). None for anything that is not a raid's own unit (the tier's extras keep theirs).
pub fn stats(kind: &str, level: u32, diff_mod: f64, elite: bool) -> Option<Stats> {
    member(kind)?;
    // Only the Illager boss evoker is elite; a tier's extra evoker stays vanilla.
    if kind == EVOKER && !elite {
        return None;
    }
    let health = (10.0 + f64::from(level) * 0.025).max(10.0) * diff_mod;
    let armour = diff_mod;
    let damage = 2.0 + diff_mod * f64::from((level / 400).min(3));
    let (health, armour, damage) = match short(kind) {
        "chiefbarbarian" => (health * 1.5, 2.0 * diff_mod, damage + 1.0),
        "chiefpirate" => (health * 1.3, -1.0, damage + 2.0),
        "pharao" => (health * 4.5, 2.0 * diff_mod, damage + 1.0),
        "norsemenchief" => (health, 2.0 * diff_mod + 15.0, damage + 1.0),
        "amazonchief" => (health * 1.5, 4.0 * diff_mod, damage + 1.0),
        "norsemenarcher" => (health / 1.25, armour, damage),
        "shieldmaiden" => (health / 1.25, 15.0, damage),
        "evoker" => (health * 1.5, 2.0 * diff_mod, damage + 1.0),
        "blade_stalker" => (health * 0.8, armour, damage + 2.0),
        "arc_marksman" => (health * 0.9, armour + 2.0, damage),
        "siege_bombard" => (health * 1.6, armour + 6.0, damage),
        "dreadnought_golem" => (health * 5.0, 2.0 * diff_mod + 18.0, damage + 5.0),
        _ => (health, armour, damage),
    };
    let pace = match kind {
        constructs::BLADE_STALKER => 1.35,
        constructs::SIEGE_BOMBARD => 0.7,
        constructs::DREADNOUGHT_GOLEM => 0.6,
        _ => 1.0,
    };
    Some(Stats {
        health: (health * if elite { 2.0 } else { 1.0 }).max(1.0),
        armour: armour.max(0.0),
        damage: damage.clamp(1.0, 20.0),
        speed: if diff_mod < FAST_FROM { SPEED } else { SPEED * 1.2 } * pace,
        follow_range: FOLLOW_RANGE,
    })
}

/// The share of a blow vanilla's armour formula stops (`CombatRules.getDamageAfterAbsorb`).
fn vanilla_share(blow: f32, armour: f32, toughness: f32) -> f32 {
    let lowered = armour - blow / (2.0 + toughness / 4.0);
    // Java's clamp: the floor wins over the cap of 20.
    let points = if lowered < armour * 0.2 { armour * 0.2 } else { lowered.min(20.0) };
    points / 25.0
}

/// Vanilla's `reduction` cut down to the raider's own armour stat: worn pieces only count in the armour roll.
pub fn innate_reduction(reduction: f32, blow: f32, innate: f32, total: f32, toughness: f32) -> f32 {
    let all = vanilla_share(blow, total, toughness);
    if reduction <= 0.0 || all <= 0.0 {
        return 0.0;
    }
    (reduction * (vanilla_share(blow, innate, 0.0) / all)).clamp(0.0, reduction)
}

// ---------------------------------------------------------------------------------------------
// Gear (RAIDS 2.2 and 1.5)
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hand {
    pub item: &'static str,
    /// An item model drawn in place of the item's own (the pharaoh's scepter is a bow, which the
    /// skeleton's goal shoots, wearing the scepter's model).
    pub model: Option<&'static str>,
    pub enchant: Option<(&'static str, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub item: &'static str,
    /// Set on the pieces a tier adds.
    pub quality: Option<Quality>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loadout {
    pub hand: Option<Hand>,
    /// Head, chest, legs, feet.
    pub armour: [Option<Piece>; 4],
}

const CHAINMAIL: [&str; 4] = ["minecraft:chainmail_helmet", "minecraft:chainmail_chestplate", "minecraft:chainmail_leggings", "minecraft:chainmail_boots"];
const IRON: [&str; 4] = ["minecraft:iron_helmet", "minecraft:iron_chestplate", "minecraft:iron_leggings", "minecraft:iron_boots"];
const DIAMOND: [&str; 4] = ["minecraft:diamond_helmet", "minecraft:diamond_chestplate", "minecraft:diamond_leggings", "minecraft:diamond_boots"];
const NETHERITE: [&str; 4] = ["minecraft:netherite_helmet", "minecraft:netherite_chestplate", "minecraft:netherite_leggings", "minecraft:netherite_boots"];
/// The two captain's sets.
pub const PIRATE_SETS: [[&str; 4]; 2] = [
    ["foundry_settlements:pirate_hat", "foundry_settlements:pirate_top", "foundry_settlements:pirate_leggins", "foundry_settlements:pirate_boots"],
    ["foundry_settlements:pirate_cap", "foundry_settlements:pirate_chest", "foundry_settlements:pirate_legs", "foundry_settlements:pirate_shoes"],
];

/// How good a material is; a tier's piece replaces a raid's only if better.
fn rank(item: &str) -> u8 {
    for (r, set) in [(1, CHAINMAIL), (2, IRON), (3, DIAMOND), (4, NETHERITE)] {
        if set.contains(&item) {
            return r;
        }
    }
    0
}

/// MineColonies' hand item of a type.
fn base_hand(kind: &str) -> Option<(&'static str, Option<&'static str>)> {
    Some(match short(kind) {
        "barbarian" | "shieldmaiden" | "norsemenchief" => ("minecraft:stone_axe", None),
        "chiefbarbarian" => ("foundry_settlements:chief_sword", None),
        "pirate" | "chiefpirate" => ("foundry_settlements:scimitar", None),
        "pharao" => ("minecraft:bow", Some("foundry_settlements:pharaoh_scepter")),
        "archerbarbarian" | "archerpirate" | "archermummy" | "norsemenarcher" | "amazon" | "amazonchief" | "arc_marksman" | "siege_bombard" => ("minecraft:bow", None),
        "amazonspearman" => ("minecraft:iron_spear", None),
        _ => return None,
    })
}

/// The hand and armour of a raider type at evolution tier `tier`; `second_set` picks the captain's
/// other armour.
pub fn loadout(kind: &str, tier: u8, second_set: bool) -> Loadout {
    let Some((_, role)) = raider(kind) else { return Loadout::default() };
    // A construct is its own plate and blade; the bow only drives the template's goal.
    if is_construct(kind) {
        return Loadout { hand: base_hand(kind).map(|(item, model)| Hand { item, model, enchant: None }), ..Loadout::default() };
    }
    let chief = role == Role::Chief;
    let tier_gear = gear(tier);
    let mut out = Loadout::default();

    let raid_set = match short(kind) {
        "chiefbarbarian" => Some(CHAINMAIL),
        "chiefpirate" => Some(PIRATE_SETS[usize::from(second_set)]),
        _ => None,
    };
    if let Some(set) = raid_set {
        out.armour = set.map(|item| Some(Piece { item, quality: None }));
    }
    // The captains keep their sets at every tier.
    if short(kind) != "chiefpirate" {
        let (set, slots): (_, usize) = match tier_gear.armour {
            Armour::None => (None, 0),
            Armour::Chainmail => (Some(CHAINMAIL), 2),
            Armour::Iron => (Some(IRON), 2),
            Armour::FullIron => (Some(IRON), 4),
            Armour::Diamond => (Some(DIAMOND), 4),
            Armour::DiamondNetheriteChiefs => (Some(if chief { NETHERITE } else { DIAMOND }), 4),
        };
        let quality = Some(if chief { tier_gear.chief_quality } else { tier_gear.quality });
        if let Some(set) = set {
            for (slot, item) in set.into_iter().enumerate().take(slots) {
                if out.armour[slot].is_none_or(|p| rank(p.item) < rank(item)) {
                    out.armour[slot] = Some(Piece { item, quality });
                }
            }
        }
    }

    out.hand = base_hand(kind).map(|(item, model)| {
        // Axes follow the tier's material; every other weapon is MineColonies' own.
        let item = match item {
            "minecraft:stone_axe" => match tier {
                0 | 1 => item,
                2 | 3 => "minecraft:iron_axe",
                5 if chief => "minecraft:netherite_axe",
                _ => "minecraft:diamond_axe",
            },
            other => other,
        };
        let enchant = tier_gear.enchanted_weapons.then(|| {
            let what = if item == "minecraft:bow" { "minecraft:power" } else { "minecraft:sharpness" };
            (what, if tier >= 5 { 2 } else { 1 })
        });
        Hand { item, model, enchant }
    });
    out
}

// ---------------------------------------------------------------------------------------------
// Who spawns (RAIDS 2.3 and 1.5)
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    pub kind: &'static str,
    /// A chief with double health.
    pub elite: bool,
    /// Rides this unit.
    pub rider: Option<&'static str>,
}

fn unit(kind: &'static str) -> Unit {
    Unit { kind, elite: false, rider: None }
}

/// Every unit of a raid, one list per spawn point: each point's horde, then the tier's extras (once
/// per raid of `amount` raiders, at the first point) and its elite chiefs (the hordes' own).
pub fn units(culture: Culture, hordes: &[Horde], tier: u8, amount: u32) -> Vec<Vec<Unit>> {
    // No witch or ravager marches with machines.
    if culture == Culture::Construct {
        return hordes.iter().map(|h| constructs::members(h).map(unit).collect()).collect();
    }
    let more = extras(tier, amount);
    let mut elites = more.elite_chiefs;
    let mut out: Vec<Vec<Unit>> = hordes
        .iter()
        .map(|h| {
            let mut list = Vec::new();
            for i in 0..h.chiefs {
                let elite = i < elites || culture == Culture::Illager;
                list.push(Unit { elite, ..unit(kind_of(culture, Role::Chief)) });
            }
            elites = elites.saturating_sub(h.chiefs);
            list.extend((0..h.archers).map(|_| unit(kind_of(culture, Role::Archer))));
            list.extend((0..h.melee).map(|_| unit(kind_of(culture, Role::Melee))));
            list
        })
        .collect();
    if let Some(first) = out.first_mut() {
        if culture == Culture::Illager {
            let rider = Some(kind_of(culture, Role::Archer));
            first.extend((0..amount / RAIDERS_PER_RAVAGER).map(|_| Unit { rider, ..unit(RAVAGER) }));
        }
        first.extend((0..more.witches).map(|_| unit(WITCH)));
        first.extend((0..more.evokers).map(|_| unit(EVOKER)));
        let rider = more.ravager_riders.then(|| kind_of(culture, Role::Archer));
        first.extend((0..more.ravagers).map(|_| Unit { rider, ..unit(RAVAGER) }));
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Looks
// ---------------------------------------------------------------------------------------------

/// The plain humanoid, grown as vanilla's outer and inner armour layers are (barbarians and pirates;
/// the pirate captain, whose armour is worn over the inner one).
pub const HUMANOID_OUTER: &str = "humanoid_outer";
pub const HUMANOID_INNER: &str = "humanoid_inner";

/// The model key (`engine/raider_models.json`, or a humanoid) and the texture names a type picks from.
pub fn look(kind: &str) -> Option<(&'static str, &'static [&'static str])> {
    raider(kind)?;
    Some(match short(kind) {
        "barbarian" | "archerbarbarian" => (HUMANOID_OUTER, &["barbarian1"]),
        "chiefbarbarian" => (HUMANOID_OUTER, &["barbarianchief1"]),
        "pirate" => (HUMANOID_OUTER, &["pirate1", "pirate2", "pirate3", "pirate4"]),
        "archerpirate" => (HUMANOID_OUTER, &["pirate5", "pirate6", "pirate7", "pirate8"]),
        "chiefpirate" => (HUMANOID_INNER, &["pirate_nude1", "pirate_nude2", "pirate_nude3", "pirate_nude4"]),
        "mummy" => ("mummy", &["mummy"]),
        "archermummy" => ("archer_mummy", &["archer_mummy"]),
        "pharao" => ("pharao", &["pharao"]),
        "shieldmaiden" => ("shieldmaiden", &["norsemen_shieldmaiden1", "norsemen_shieldmaiden2"]),
        "norsemenarcher" => ("norsemen_archer", &["norsemen_archer1", "norsemen_archer2"]),
        "norsemenchief" => ("norsemen_chief", &["norsemen_chief"]),
        "amazonspearman" => ("amazon_spearman", &["amazon_spearman"]),
        "amazon" => ("amazon", &["amazon"]),
        "amazonchief" => ("amazon_chief", &["amazon_chief"]),
        "blade_stalker" => ("blade_stalker", &["blade_stalker"]),
        "arc_marksman" => ("arc_marksman", &["arc_marksman"]),
        "siege_bombard" => ("siege_bombard", &["siege_bombard"]),
        "dreadnought_golem" => ("dreadnought_golem", &["dreadnought_golem"]),
        _ => return None,
    })
}

/// MineColonies' height scatter (`initHeight`): 1 with a standard deviation of 0.05, within 0.85..1.15.
pub fn height(seed: u64) -> f32 {
    let mut rng = Rng::new(seed);
    let (a, b) = (f64::from(rng.f32()).max(1e-9), f64::from(rng.f32()));
    let gaussian = (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos();
    (1.0 + gaussian * 0.05).clamp(0.85, 1.15) as f32
}

#[cfg(test)]
#[path = "tests/raiders_tests.rs"]
mod raiders_tests;
