//! RAIDS R0: MineColonies' raid scheduler (`core/colony/events/raid/RaidManager.java` and
//! `barbarianEvent/Horde.java`, GPL-3.0; see NOTICE): the colony raid level, the raider count, the
//! nightly schedule, adaptive difficulty, the culture choice, horde composition, the spawn point and
//! the saved state. Pure: no engine type.
//!
//! [`raid_run`](super::raid_run) (R2) launches and runs a raid; [`raid_ships`](super::raid_ships) (R8)
//! answers the ship tests.

use super::evolution::raid_mods;
use super::body::Rng;
use super::camp::{Camp, MAX_COLONISTS};
use super::factions::FactionBook;
use super::line::Line;
use super::mobs::{constructs, illagers};
use super::raid_tactics::{self, Tactic};
use super::{BlockView, ColonistId, Pos, Vec3, Work, World, manhattan};
use crate::line;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------------------------
// Numbers (RM = RaidManager.java)
// ---------------------------------------------------------------------------------------------

/// Below this colony raid level nothing raids (`MIN_REQUIRED_RAIDLEVEL`, RM:115).
pub const MIN_RAID_LEVEL: u32 = 75;
/// The adaptive difficulty starts here and stays within 1..=14.
pub const START_DIFFICULTY: u8 = 7;
pub const MIN_DIFFICULTY: u8 = 1;
pub const MAX_DIFFICULTY: u8 = 14;
/// `LOST_CITIZEN_DIFF_REDUCE_PCT` / `..._INCREASE_PCT`.
const LOST_REDUCE: f64 = 0.15;
const LOST_INCREASE: f64 = 0.05;
/// Losses above this share end a raid at once (mercy).
const MERCY: f64 = 0.5;
/// `SPAWN_MODIFIER`, `INCREASE_PER_PLAYER`, `MIN_DIFFICULTY_MODIFIER`.
const SPAWN_MODIFIER: f64 = 60.0;
const PER_PLAYER: f64 = 0.05;
const MIN_DIFF_MOD: f64 = 0.2;
/// A raid of this many splits into several spawn points (`BIG_HORDE_SIZE`).
pub const BIG_HORDE: u32 = 20;
const SPAWN_RETRIES: u32 = 10;
/// Tries to find a split raid's sides.
const SPLIT_TRIES: u32 = 16;
/// `MIN_BUILDING_SPAWN_DIST`.
const SPAWN_DIST: u32 = 35;
/// The nightfalls a horde raid has after the one it started at; below zero it is over (HRE:293-300).
pub const NIGHTS_LEFT: i8 = 3;
/// Raid history entries a save keeps.
pub const HISTORY: usize = 8;
/// A day, and the day time at which Foundry's night begins (`engine::level_tick`).
const DAY: u64 = 24_000;
const NIGHTFALL: u64 = 13_000;

// ---------------------------------------------------------------------------------------------
// Settings and the evolution seam
// ---------------------------------------------------------------------------------------------

/// The raid rules the camp reads this tick (the world copies them from [`super::rules::Rules`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub enabled: bool,
    /// 0..=10, 5 is MineColonies' default.
    pub difficulty: i32,
    pub max_raiders: i32,
    pub night_only: bool,
    pub kidnapping: bool,
    pub min_nights: i32,
    pub average_nights: i32,
    pub break_blocks: bool,
    pub break_doors: bool,
    pub doctors_shelter: bool,
    /// RAID2: raids may come in other ways than an open assault.
    pub tactics: bool,
    /// The most blocks the breachers of one raid dig away.
    pub breach_blocks: u32,
}

impl Settings {
    pub fn of(r: &super::rules::Rules) -> Settings {
        Settings {
            enabled: r.raids_enabled,
            difficulty: r.raid_difficulty,
            max_raiders: r.raid_max_raiders,
            night_only: r.raid_night_only,
            kidnapping: r.raid_kidnapping,
            min_nights: r.raid_min_nights,
            average_nights: r.raid_average_nights,
            break_blocks: r.raid_break_blocks,
            break_doors: r.raid_break_doors,
            doctors_shelter: r.raid_doctors_shelter,
            tactics: r.raid_tactics,
            breach_blocks: r.raid_breach_blocks.max(0) as u32,
        }
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings::of(&super::rules::Rules::default())
    }
}

// ---------------------------------------------------------------------------------------------
// Cultures, raider ids, factions
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Culture {
    #[default]
    Barbarian,
    Pirate,
    Egyptian,
    Norsemen,
    Amazon,
    Illager,
    Construct,
}

impl Culture {
    pub const ALL: [Culture; 7] = [Culture::Barbarian, Culture::Pirate, Culture::Egyptian, Culture::Norsemen, Culture::Amazon, Culture::Illager, Culture::Construct];

    pub fn key(self) -> &'static str {
        match self {
            Culture::Barbarian => "barbarian",
            Culture::Pirate => "pirate",
            Culture::Egyptian => "egyptian",
            Culture::Norsemen => "norsemen",
            Culture::Amazon => "amazon",
            Culture::Illager => "illager",
            Culture::Construct => "construct",
        }
    }

    pub fn from_key(key: &str) -> Option<Culture> {
        Culture::ALL.into_iter().find(|c| c.key() == key)
    }

    pub fn title(self) -> Line {
        match self {
            Culture::Barbarian => line!("raid.foundry_settlements.barbarian", "Barbarians"),
            Culture::Pirate => line!("raid.foundry_settlements.pirate", "Pirates"),
            Culture::Egyptian => line!("raid.foundry_settlements.egyptian", "Egyptians"),
            Culture::Norsemen => line!("raid.foundry_settlements.norsemen", "Norsemen"),
            Culture::Amazon => line!("raid.foundry_settlements.amazon", "Amazons"),
            Culture::Illager => line!("raid.foundry_settlements.illager", "Illagers"),
            Culture::Construct => line!("raid.foundry_settlements.construct", "Clockwork Remnant"),
        }
    }

    /// Whether this culture comes by ship when one fits.
    pub fn sails(self) -> bool {
        matches!(self, Culture::Pirate | Culture::Norsemen)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Melee,
    Archer,
    Chief,
}

/// The raider entity types: MineColonies' 15 in this mod's namespace, then the constructs.
pub const RAIDERS: [(&str, Culture, Role); 19] = [
    ("foundry_settlements:barbarian", Culture::Barbarian, Role::Melee),
    ("foundry_settlements:archerbarbarian", Culture::Barbarian, Role::Archer),
    ("foundry_settlements:chiefbarbarian", Culture::Barbarian, Role::Chief),
    ("foundry_settlements:pirate", Culture::Pirate, Role::Melee),
    ("foundry_settlements:archerpirate", Culture::Pirate, Role::Archer),
    ("foundry_settlements:chiefpirate", Culture::Pirate, Role::Chief),
    ("foundry_settlements:mummy", Culture::Egyptian, Role::Melee),
    ("foundry_settlements:archermummy", Culture::Egyptian, Role::Archer),
    ("foundry_settlements:pharao", Culture::Egyptian, Role::Chief),
    ("foundry_settlements:shieldmaiden", Culture::Norsemen, Role::Melee),
    ("foundry_settlements:norsemenarcher", Culture::Norsemen, Role::Archer),
    ("foundry_settlements:norsemenchief", Culture::Norsemen, Role::Chief),
    ("foundry_settlements:amazonspearman", Culture::Amazon, Role::Melee),
    ("foundry_settlements:amazon", Culture::Amazon, Role::Archer),
    ("foundry_settlements:amazonchief", Culture::Amazon, Role::Chief),
    (constructs::BLADE_STALKER, Culture::Construct, Role::Melee),
    (constructs::ARC_MARKSMAN, Culture::Construct, Role::Archer),
    (constructs::SIEGE_BOMBARD, Culture::Construct, Role::Archer),
    (constructs::DREADNOUGHT_GOLEM, Culture::Construct, Role::Chief),
];

/// The culture and role of a raider entity type; None for anything else.
pub fn raider(kind: &str) -> Option<(Culture, Role)> {
    RAIDERS.iter().find(|r| r.0 == kind).map(|r| (r.1, r.2))
}

/// The culture and role of anything a raid counts as its own unit, the vanilla cultures included.
pub fn member(kind: &str) -> Option<(Culture, Role)> {
    raider(kind).or_else(|| illagers::UNITS.iter().find(|r| r.0 == kind).map(|r| (r.1, r.2)))
}

/// The culture a faction sends (FACTIONS-EVO 3.4); None: the table of RAIDS 2.1 decides.
pub fn culture_of_faction(id: u8) -> Option<Culture> {
    Some(match id {
        3 => Culture::Pirate,
        5 => Culture::Amazon,
        6 => Culture::Barbarian,
        7 => Culture::Egyptian,
        8 => Culture::Norsemen,
        10 => Culture::Illager,
        11 => Culture::Construct,
        _ => return None,
    })
}

/// **The faction seam** (RAIDS 1.5): the hostile faction chosen before the culture roll. Until
/// FACTIONS-EVO F1 there is none; its raid slice replaces this body with its pick from `_book`.
pub fn pick_faction(_book: &FactionBook, _seed: u64) -> Option<u8> {
    None
}

/// The faction a raid of `culture` belongs to: the picked one, else pirates are faction 3 and the
/// others have none.
pub fn raid_faction(picked: Option<u8>, culture: Culture) -> Option<u8> {
    use super::factions::FactionKind;
    picked.or_else(|| match culture {
        Culture::Pirate => Some(FactionKind::Pirates.slot()),
        Culture::Illager => Some(FactionKind::Illagers.slot()),
        Culture::Construct => Some(FactionKind::Clockwork.slot()),
        _ => None,
    })
}

// ---------------------------------------------------------------------------------------------
// Culture choice (RAIDS 2.1, RM:363-445)
// ---------------------------------------------------------------------------------------------

/// The biome tags at the camp centre the table reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Biome {
    /// `minecraft:is_taiga`.
    pub taiga: bool,
    /// `minecraft:has_structure/desert_pyramid`.
    pub desert: bool,
    /// `minecraft:is_jungle`.
    pub jungle: bool,
}

/// The culture of a spawn point and whether it comes by ship. `want`: a culture already decided (a
/// faction's or a command's); `rand` is 0..100; `coin` (0..1) splits barbarians and Norsemen; `fits`
/// says whether that culture's ship fits at the point.
pub fn choose_culture(want: Option<Culture>, biome: Biome, rand: u32, coin: f64, fits: impl Fn(Culture) -> bool) -> (Culture, bool) {
    let norse_by_sea = want.map_or(biome.taiga || rand < 2, |c| c == Culture::Norsemen);
    if norse_by_sea && fits(Culture::Norsemen) {
        return (Culture::Norsemen, true);
    }
    if want.is_none_or(|c| c == Culture::Pirate) && fits(Culture::Pirate) {
        return (Culture::Pirate, true);
    }
    if let Some(c) = want {
        return (c, false);
    }
    let c = if biome.desert || rand == 3 {
        Culture::Egyptian
    } else if biome.jungle || rand == 5 {
        Culture::Amazon
    } else if biome.taiga || rand == 7 {
        Culture::Norsemen
    } else if coin > 0.33 {
        Culture::Barbarian
    } else {
        Culture::Norsemen
    };
    (c, false)
}

// ---------------------------------------------------------------------------------------------
// Level, size, composition (RAIDS 1.1, 1.2, 2.3)
// ---------------------------------------------------------------------------------------------

/// The colony raid level (RM:823-854). `skills`: each adult colonist's skill sum; `buildings`: the
/// levels of the buildings; `research`: finished researches; `max_colonists`: home beds.
pub fn level_of(skills: &[u32], buildings: &[u32], research: usize, max_colonists: u32) -> u32 {
    let people: u32 = skills.iter().map(|s| 5 + s / 100).sum();
    let built: u32 = buildings.iter().filter(|&&l| l > 0).map(|l| 5 + l * l / 5).sum();
    let sum = people + built + research as u32 * 3;
    let factor = (skills.len() as f64 / f64::from(max_colonists.max(1))).min(1.0);
    (f64::from(sum) * factor) as u32
}

/// `getRaidDifficultyModifier` (RM:931-938). `world`: easy 1, normal 2, hard 3; `spawn_adjust`: see
/// [`spawn_adjust`].
pub fn diff_mod(difficulty: u8, configured: i32, world: u8, spawn_adjust: f64) -> f64 {
    (f64::from(difficulty) / 10.0 + MIN_DIFF_MOD) * (f64::from(configured) / 5.0) * (f64::from(world) / 2.0) * spawn_adjust
}

/// The raider count (RM:702-718). `rand` is 0..1; `size_mult` is evolution's (1 without).
pub fn amount(level: u32, diff: f64, players: u32, rand: f64, max: i32, size_mult: f64) -> u32 {
    let n = (f64::from(level) / SPAWN_MODIFIER) * diff * (1.0 + f64::from(players) * PER_PLAYER) * (rand * 0.3 + 0.85) * size_mult;
    1 + (n.max(0.0) as u32).min(max.max(0) as u32)
}

/// The difficulty factor for the raiders the cap kept out (RM:280-285).
pub fn spawn_adjust(amount: u32, max: i32) -> f64 {
    let max = max.max(1);
    if amount >= max as u32 { f64::from(amount) / f64::from(max) } else { 1.0 }
}

/// The raiders STORY's points pay for, before the cap.
pub fn amount_for_points(points: u32, players: u32, size_mult: f64) -> u32 {
    let n = f64::from(points) / f64::from(super::storyteller::POINTS_PER_RAIDER) * (1.0 + f64::from(players) * PER_PLAYER) * size_mult;
    (n as u32).max(1)
}

/// Spawn points a raid of `amount` asks for.
pub fn spawn_points_wanted(amount: u32) -> u32 {
    (amount / BIG_HORDE).max(1)
}

/// Raiders at each of `points` spawn points.
pub fn per_point(amount: u32, points: u32) -> u32 {
    amount.div_ceil(points.max(1))
}

/// A horde's make-up (`Horde.java:50-58`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Horde {
    pub melee: u32,
    pub archers: u32,
    pub chiefs: u32,
}

impl Horde {
    pub fn of(n: u32) -> Horde {
        let chiefs = (f64::from(n) * 0.1) as u32;
        let archers = (f64::from(n) * 0.3) as u32;
        let (chiefs, archers) = (chiefs.max(1), archers.max(1));
        Horde { melee: n.saturating_sub(chiefs + archers), archers, chiefs }
    }

    /// The make-up of `n` raiders of `culture`: the Remnant's squads have their own.
    pub fn of_culture(culture: Culture, n: u32) -> Horde {
        if culture == Culture::Construct { constructs::squad(n) } else { Horde::of(n) }
    }

    /// At least one chief and one archer: a horde of one is two.
    pub fn total(&self) -> u32 {
        self.melee + self.archers + self.chiefs
    }

    /// The size word of the warning: 1 small, 2 medium, 3 big, 4 huge.
    pub fn size(&self) -> u8 {
        match self.total() {
            0..5 => 1,
            5..10 => 2,
            10..20 => 3,
            _ => 4,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Buildings and beds
// ---------------------------------------------------------------------------------------------

/// How a building pushes spawn points away (`isValidSpawnPoint`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    GuardTower,
    Home,
    TownHall,
    Other,
}

/// A building with its level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    pub at: Pos,
    pub level: u32,
    pub class: Class,
}

fn class_of(building: &str) -> Class {
    match building {
        "guard" => Class::GuardTower,
        "townhall" => Class::TownHall,
        "residence" | "tavern" | "barracks" | "barrackstower" => Class::Home,
        _ => Class::Other,
    }
}

/// Every building with a level above 0: the workplaces, and the finished residences, taverns and
/// town hall (the highest level at each place).
pub fn buildings(camp: &Camp) -> Vec<Site> {
    let mut out: Vec<Site> = camp.workplaces.iter().filter(|w| w.tier > 0).map(|w| Site { at: w.origin, level: u32::from(w.tier), class: class_of(w.building_id()) }).collect();
    for o in camp.orders.iter().filter(|o| o.done) {
        let Some((name, level)) = o.blueprint.name.rsplit_once('_') else { continue };
        let Ok(level) = level.parse::<u32>() else { continue };
        if !matches!(name, "residence" | "townhall" | "tavern") || level == 0 {
            continue;
        }
        match out.iter_mut().find(|s| s.at == o.origin) {
            Some(s) => s.level = s.level.max(level),
            None => out.push(Site { at: o.origin, level, class: class_of(name) }),
        }
    }
    out
}

/// Colonist beds in homes: not the hospital's, not the prison's (MineColonies' `getMaxCitizens`).
pub fn home_beds(camp: &Camp) -> u32 {
    let hospital = camp.hospital_beds();
    let cots: Vec<Pos> = camp.jail_cells().iter().map(|c| c.cot).collect();
    camp.rt.beds.iter().filter(|&&b| !hospital.contains(&b) && !cots.iter().any(|&c| manhattan(b, c) <= 1)).count() as u32
}

/// Beds clamped to `1..=MAX_COLONISTS`.
pub fn max_colonists(beds: u32) -> u32 {
    beds.clamp(1, MAX_COLONISTS as u32)
}

/// Foundry's mapping of MineColonies' skill sum: the levels learnt above the first, times 5.
fn skill_sum(c: &super::camp::Colonist) -> u32 {
    Work::ALL.iter().map(|&w| c.skill(w).saturating_sub(1)).sum::<u32>() * 5
}

/// The camp's raid level now; `beds` from [`home_beds`].
pub fn colony_level(camp: &Camp, beds: u32) -> u32 {
    let skills: Vec<u32> = camp.colonists.iter().filter(|c| c.prisoner.is_none() && c.child_until.is_none()).map(skill_sum).collect();
    let built: Vec<u32> = buildings(camp).iter().map(|s| s.level).collect();
    level_of(&skills, &built, camp.research.done.len(), max_colonists(beds))
}

// ---------------------------------------------------------------------------------------------
// The spawn point (RAIDS 3.1, RM:483-682)
// ---------------------------------------------------------------------------------------------

/// Whether `p` is far enough (|dx| + |dz|, as MineColonies measures) from every building.
pub fn spawn_allowed(buildings: &[Site], p: Pos) -> bool {
    buildings.iter().filter(|s| s.level > 0).all(|s| {
        let per = match s.class {
            Class::GuardTower => 7,
            Class::Home => 4,
            Class::TownHall => 8,
            Class::Other => 2,
        };
        let d = (s.at[0] - p[0]).unsigned_abs() + (s.at[2] - p[2]).unsigned_abs();
        d >= SPAWN_DIST + per * s.level
    })
}

fn loaded(w: &dyn World, p: Pos) -> bool {
    w.block(p) != BlockView::Unloaded && w.chunk_ticking(p)
}

fn ticking_with_margin(w: &dyn World, p: Pos) -> bool {
    loaded(w, p)
        && [[16, 0], [-16, 0], [0, 16], [0, -16]].into_iter().all(|[dx, dz]| w.chunk_ticking([p[0] + dx, p[1], p[2] + dz]))
}

/// Steps 48 blocks at a time from `start` toward `toward` through loaded ground (10 steps); the last
/// valid step once there were three, or past the third step.
fn walk_out(w: &dyn World, own: Pos, start: Pos, toward: Pos, buildings: &[Site]) -> Option<Pos> {
    let (dx, dz) = (f64::from(toward[0] - start[0]), f64::from(toward[2] - start[2]));
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1.0 {
        return None;
    }
    let (sx, sz) = ((16.0 * (dx / len * 3.0)) as i32, (16.0 * (dz / len * 3.0)) as i32);
    let (mut at, mut found, mut valid) = (start, None, 0);
    for i in 0..10 {
        if !loaded(w, at) {
            break;
        }
        at = [at[0] + sx, at[1], at[2] + sz];
        if !ticking_with_margin(w, at) {
            break;
        }
        if spawn_allowed(buildings, at) && !w.foreign_claim(at, own) {
            found = Some(at);
            valid += 1;
            if valid > 2 || i > 2 {
                break;
            }
        }
    }
    found
}

/// A cell to stand in (solid below, air at it and above) at most `out` blocks from `p` and `up` blocks
/// above or below it, nearest first.
pub(super) fn floor_near(w: &dyn World, p: Pos, out: i32, up: i32) -> Option<Pos> {
    let stand = |q: Pos| {
        matches!(w.block([q[0], q[1] - 1, q[2]]), BlockView::Block { .. }) && w.block(q) == BlockView::Air && w.block([q[0], q[1] + 1, q[2]]) == BlockView::Air
    };
    for r in 0..=out {
        for dx in -r..=r {
            for dz in -r..=r {
                if dx.abs().max(dz.abs()) != r {
                    continue;
                }
                for i in 0..=up * 2 {
                    let dy = if i % 2 == 1 { (i + 1) / 2 } else { -(i / 2) };
                    let q = [p[0] + dx, p[1] + dy, p[2] + dz];
                    if stand(q) {
                        return Some(q);
                    }
                }
            }
        }
    }
    None
}

/// A raid spawn point past the buildings in a random direction, off other colonies' land (`own`: this
/// colony's claim centre); None when none is loaded and valid.
pub fn spawn_point(w: &dyn World, own: Pos, buildings: &[Site], rng: &mut Rng) -> Option<Pos> {
    let seen: Vec<&Site> = buildings.iter().filter(|s| loaded(w, s.at)).collect();
    if seen.is_empty() {
        return None;
    }
    let n = seen.len() as i64;
    let sum = seen.iter().fold([0i64; 3], |a, s| [a[0] + i64::from(s.at[0]), a[1] + i64::from(s.at[1]), a[2] + i64::from(s.at[2])]);
    let center = [(sum[0] / n) as i32, (sum[1] / n) as i32, (sum[2] / n) as i32];
    let angle = (rng.next_u64() % 360) as f64;
    let toward = [center[0] + (500.0 * angle.to_radians().cos()).round() as i32, center[1], center[2] + (500.0 * angle.to_radians().sin()).round() as i32];
    let nearest = buildings.iter().min_by_key(|s| manhattan(s.at, toward))?.at;
    // MineColonies tries the same walk eight times; nothing in it is random, so once is the same.
    let out = walk_out(w, own, [nearest[0], center[1], nearest[2]], toward, buildings)?;
    floor_near(w, out, 0, 3).or_else(|| super::raid_ships::water_surface(w, out, 4)).or_else(|| floor_near(w, out, 30, 3))
}

// ---------------------------------------------------------------------------------------------
// State (saved on the camp)
// ---------------------------------------------------------------------------------------------

/// A raid waiting to start.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pending {
    /// An operator or a Bad Omen asked for it: the rank, switch and level checks are skipped.
    pub forced: bool,
    /// A Bad Omen did: the server's raid cap still holds.
    pub omen: bool,
    /// With `raid_night_only` off: the day time (0..13000) it comes at.
    pub day_at: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// At the camp fires.
    #[default]
    Preparing,
    Raiding,
}

/// A block the raid replaced (a camp fire, ladder, ship block), put back when it ends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replaced {
    pub pos: Pos,
    pub block: String,
    #[serde(default)]
    pub props: Vec<(String, String)>,
    /// What the raid put there: anything else found later is somebody's and stays.
    #[serde(default)]
    pub placed: String,
}

impl Replaced {
    /// Whether the block `now` standing there is the raid's: a filled cauldron is still its mortar.
    pub fn is_placed(&self, now: &str) -> bool {
        now == self.placed || (self.placed == super::raid_siege::MORTAR && super::raid_siege::is_mortar(now))
    }
}

/// A raider in the raid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub uuid: u128,
    /// Its entity type, for the respawn.
    pub kind: String,
    #[serde(default)]
    pub elite: bool,
    /// KIDNAP K10: captive record id when this member is a turned colonist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turned_record: Option<u32>,
}

/// One spawn point of a raid.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Point {
    pub spawn: Pos,
    pub waypoints: Vec<Pos>,
    pub horde: Horde,
    /// By ship (R8).
    pub ship: bool,
    /// The raiders neither dead nor captured, loaded or not.
    pub members: Vec<Member>,
    pub campfires: Vec<Pos>,
    /// Ship spawners (R8).
    pub spawners: Vec<Pos>,
    pub ship_amount: u32,
    pub spawners_initial: u32,
    pub ship_kills: u32,
    pub clear_spawners: Vec<Pos>,
    pub ship_blocks: Vec<Replaced>,
    pub restore: Vec<Replaced>,
}

/// The raid under way (one per camp).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Active {
    pub culture: Culture,
    pub faction: Option<u8>,
    pub started: u64,
    /// The start tick its boss bar is named by, once a pause has moved `started` (0: it has not).
    #[serde(skip_serializing_if = "super::animals::is_zero")]
    pub bar: u64,
    pub nights_left: i8,
    pub phase: Phase,
    /// The rolled raider count.
    pub amount: u32,
    pub level: u32,
    /// The difficulty modifier the raiders' stats use.
    pub diff_mod: f64,
    pub tier: u8,
    /// Home beds at the start (the share of colonists lost is of this).
    pub beds: u32,
    pub points: Vec<Point>,
    /// A guard lost counts 1, anyone else 2.
    pub lost: u32,
    pub dead_raiders: u32,
    /// More than half were lost: the raid ends at once.
    pub mercy: bool,
    /// Raiders that came.
    pub initial: u32,
    /// The last raid event update (respawns).
    pub updated: u64,
    /// "Only %s raiders left" was said.
    pub few_said: bool,
    pub tactic: Tactic,
    /// When all of them leave their camp fires; 0: each raid's usual preparation.
    pub charge_at: u64,
    /// Blocks its breachers have dug away.
    pub breached: u32,
    /// The siege works, until the besiegers charge.
    pub siege: Option<super::raid_siege::Works>,
    /// The landing still to come.
    pub landing: Option<super::raid_pods::Landing>,
}

impl Active {
    /// What names its boss bar: the tick it began at, whatever pauses came after.
    pub fn bar_id(&self) -> u64 {
        if self.bar == 0 { self.started } else { self.bar }
    }

    /// Its deadlines, for a settlement whose time stood still.
    pub(super) fn stamps(&mut self) -> impl Iterator<Item = &mut u64> {
        [&mut self.started, &mut self.updated, &mut self.charge_at]
            .into_iter()
            .chain(self.siege.iter_mut().map(|s| &mut s.next))
            .chain(self.landing.iter_mut().map(|l| &mut l.at))
    }
}

/// A past raid.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub at: u64,
    pub amount: u32,
    pub culture: Culture,
    pub lost: u32,
    pub dead_raiders: u32,
    pub beds: u32,
    /// Whether the difficulty already followed it, or must not (ended by peaceful).
    pub settled: bool,
}

/// How a finished raid went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Ended by the mercy rule.
    pub mercy: bool,
    /// Nobody was lost.
    pub held_off: bool,
}

/// What a nightfall does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NightCx {
    pub can_raid: bool,
    pub night_only: bool,
    /// Evolution's nights ([`raid_mods`]).
    pub min_nights: u32,
    pub average_nights: u32,
    /// Home beds now.
    pub beds: u32,
    /// 0..1, for the night's chance.
    pub roll: f64,
    /// A day time for a daytime raid.
    pub day_at: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RaidState {
    pub difficulty: u8,
    pub nights_since: u32,
    pub extra_days: u32,
    pub next: Option<Pending>,
    /// The colony's own switch (`/foundry raids on|off`).
    pub enabled: bool,
    pub history: Vec<Record>,
    pub active: Option<Active>,
    /// The last raid's cap factor (MineColonies keeps it for the next count).
    pub spawn_adjust: f64,
    /// Whether it was night at the last tick (None: not yet seen).
    pub night: Option<bool>,
    /// Home beds as last seen with the camp loaded.
    pub beds: u32,
    /// Blocks of ended raids still to put back (their ground was not loaded).
    pub restore: Vec<Replaced>,
    /// Ship blocks of defeated raids waiting for the next nightfall before removal.
    pub ship_restore: Vec<Replaced>,
}

impl Default for RaidState {
    fn default() -> RaidState {
        RaidState { difficulty: START_DIFFICULTY, nights_since: 0, extra_days: 0, next: None, enabled: true, history: Vec::new(), active: None, spawn_adjust: 1.0, night: None, beds: 0, restore: Vec::new(), ship_restore: Vec::new() }
    }
}

/// `raidThisNight` (RM:863-877); `roll` is 0..1.
pub fn raid_this_night(nights_since: u32, min: u32, average: u32, extra: u32, roll: f64) -> bool {
    if nights_since < min + extra {
        return false;
    }
    if nights_since > average + 2 {
        return true;
    }
    roll < chance_in_window(min, average)
}

fn chance_in_window(min: u32, average: u32) -> f64 {
    1.0 / f64::from(average.saturating_sub(min).max(1))
}

impl RaidState {
    /// The adaptive step (RM:742-758) on the last raid.
    fn adapt(&mut self, average: u32, beds: u32) {
        let Some(r) = self.history.last_mut().filter(|r| !r.settled) else { return };
        r.settled = true;
        let max = max_colonists(if r.beds > 0 { r.beds } else { beds });
        let share = f64::from(r.lost) / f64::from(max);
        if share > LOST_REDUCE {
            let down = (share / LOST_REDUCE) as u8;
            self.difficulty = self.difficulty.saturating_sub(down).max(MIN_DIFFICULTY);
            // Never shortens the mercy delay of 2 x average a lost raid set (spec 1.4).
            self.extra_days = self.extra_days.max((f64::from(average) * 0.4).ceil() as u32);
        } else if share < LOST_INCREASE {
            self.difficulty = (self.difficulty + 1).min(MAX_DIFFICULTY);
        }
    }

    /// `onNightFall` (RM:737-760). Returns the raid to start now; the caller reports how that went to
    /// [`RaidState::settle`].
    pub fn nightfall(&mut self, cx: &NightCx) -> Option<Pending> {
        if self.active.is_none() {
            if self.nights_since == 0 {
                self.adapt(cx.average_nights, cx.beds);
            }
            self.nights_since = self.nights_since.saturating_add(1);
        } else {
            self.nights_since = 0;
        }
        match self.next.as_mut() {
            Some(p) if cx.night_only => {
                p.day_at = None;
                Some(p.clone())
            }
            Some(p) => {
                p.day_at = Some(cx.day_at);
                None
            }
            None => {
                if cx.can_raid && raid_this_night(self.nights_since, cx.min_nights, cx.average_nights, self.extra_days, cx.roll) {
                    self.next = Some(Pending::default());
                }
                None
            }
        }
    }

    /// A waiting raid was tried: success and "too small" use it up; anything else keeps it.
    pub fn settle(&mut self, result: Start) {
        if matches!(result, Start::Started | Start::TooSmall) {
            self.next = None;
            self.extra_days = 0;
        }
    }

    /// A raid starts (RM:321-325): history, the nights count from zero, nothing waits.
    pub fn begin(&mut self, active: Active) {
        self.history.push(Record { at: active.started, amount: active.amount, culture: active.culture, beds: active.beds, ..Record::default() });
        let extra = self.history.len().saturating_sub(HISTORY);
        self.history.drain(..extra);
        self.nights_since = 0;
        self.next = None;
        self.active = Some(active);
    }

    /// A colonist was lost (died or carried off) during a raid (RM:940-973); true once the losses call
    /// for mercy.
    pub fn lost_colonist(&mut self, guard: bool) -> bool {
        let Some(a) = self.active.as_mut() else { return false };
        a.lost += if guard { 1 } else { 2 };
        a.mercy = a.mercy || f64::from(a.lost) / f64::from(max_colonists(a.beds)) > MERCY;
        a.mercy
    }

    /// A raider of the active raid died.
    pub fn raider_dead(&mut self) {
        if let Some(a) = self.active.as_mut() {
            a.dead_raiders += 1;
        }
    }

    /// The active raid is over (R2 calls this once everything is cleared). `adapt`: false when the
    /// difficulty must not follow it (peaceful).
    pub fn finish(&mut self, average: u32, adapt: bool) -> Option<Outcome> {
        let a = self.active.take()?;
        if let Some(r) = self.history.last_mut() {
            r.lost = a.lost;
            r.dead_raiders = a.dead_raiders;
            r.settled = !adapt;
        }
        if a.mercy && adapt {
            self.extra_days = 2 * average;
        }
        Some(Outcome { mercy: a.mercy, held_off: a.lost == 0 })
    }

    /// The chance (0..1) that the next nightfall books a raid (it comes the nightfall after); 1 when
    /// one already waits.
    pub fn chance(&self, can_raid: bool, min: u32, average: u32) -> f64 {
        if self.next.is_some() {
            return 1.0;
        }
        let nights = if self.active.is_some() { 0 } else { self.nights_since + 1 };
        if !can_raid || nights < min + self.extra_days {
            0.0
        } else if nights > average + 2 {
            1.0
        } else {
            chance_in_window(min, average)
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The camp side
// ---------------------------------------------------------------------------------------------

/// How starting a raid went (`RaidSpawnResult`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Started,
    TooSmall,
    CannotRaid,
    NoSpawnPoint,
    /// A siege was asked for, but the settlement's cap holds no more.
    NoSiegeRoom,
}

/// `canRaid` (RM): not peaceful, raids on in the world and the colony, the owner or an officer online.
pub fn can_raid(camp: &Camp, w: &dyn World) -> bool {
    !w.peaceful() && camp.has_free_colonist() && camp.rt.raid_settings.enabled && camp.raids.enabled && camp.has_room(super::scheduler::Cap::Threats, camp.active_threats()) && server_has_room(camp) && w.any_online(&camp.permissions.managers(camp.owner))
}

/// Whether the server's cap leaves room for one more raid.
pub(super) fn server_has_room(camp: &Camp) -> bool {
    i64::from(camp.rt.raids_elsewhere) < i64::from(camp.rt.rules.cap_raids_server)
}

fn seed(camp: &Camp, now: u64) -> u64 {
    (camp.owner as u64) ^ ((camp.owner >> 64) as u64) ^ now.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (camp.center[0] as u64).rotate_left(17) ^ (camp.center[2] as u64).rotate_left(41)
}

/// How big a raid is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// What the settlement calls for.
    Own,
    /// A command's count.
    Count(u32),
    /// A share of what the settlement calls for.
    Share(f32),
}

impl From<Option<u32>> for Size {
    fn from(count: Option<u32>) -> Size {
        count.map_or(Size::Own, Size::Count)
    }
}

pub fn plan(camp: &Camp, w: &dyn World, forced: bool, culture: Option<Culture>, count: Option<u32>, tactic: Option<Tactic>) -> Result<(Active, f64), Start> {
    plan_sized(camp, w, forced, culture, count.into(), tactic)
}

/// What a raid will be, before any raider exists (RM `raiderEvent`). `forced` skips the rank, switch
/// and level checks, never peaceful; `culture` and `tactic` are a command's.
pub fn plan_sized(camp: &Camp, w: &dyn World, forced: bool, culture: Option<Culture>, size: Size, tactic: Option<Tactic>) -> Result<(Active, f64), Start> {
    if w.peaceful() || camp.raids.active.is_some() || (!forced && !can_raid(camp, w)) {
        return Err(Start::CannotRaid);
    }
    if tactic == Some(Tactic::Siege) && !camp.has_room(super::scheduler::Cap::Sieges, camp.sieges()) {
        return Err(Start::NoSiegeRoom);
    }
    let rules = camp.rt.raid_settings;
    let mods = raid_mods(camp.rt.evolution);
    let now = w.time();
    let mut rng = Rng::new(seed(camp, now));
    let beds = camp.raids.beds;
    let level = colony_level(camp, beds);
    let world = w.difficulty_id();
    let told = camp.rt.rules.storyteller;
    // The storyteller adapts through its points, so the old adaptive step stays out of the raiders' stats.
    let difficulty = if told { START_DIFFICULTY } else { camp.raids.difficulty };
    let remnant = culture == Some(Culture::Construct) || culture.is_none() && constructs::picks(camp, now, seed(camp, now));
    // What pays for `raiders` common raiders pays for fewer constructs.
    let paid_for = |raiders: u32| if remnant { constructs::squad_size(raiders * super::storyteller::POINTS_PER_RAIDER) } else { raiders };
    let (total, adjust, strength) = match size {
        Size::Count(n) => (n.max(1), 1.0, 0),
        Size::Own | Size::Share(_) => {
            let receivers = camp.permissions.who_can(camp.owner, super::permissions::Action::ReceiveMessages);
            let players = w.colony_players(&receivers, camp.hall.unwrap_or(camp.center), camp.claim_radius);
            if told {
                let points = match size {
                    Size::Share(share) => camp.raid_points(share, now),
                    _ => camp.planned_points(now),
                };
                if !forced && points == 0 {
                    return Err(Start::TooSmall);
                }
                let max = rules.max_raiders.max(1) as u32;
                let paid = paid_for(amount_for_points(points, players, mods.size_mult));
                // What the cap keeps out makes the others up to twice as strong.
                (paid.min(max), spawn_adjust(paid.min(max * 2), rules.max_raiders), points)
            } else {
                let previous = diff_mod(difficulty, rules.difficulty, world, camp.raids.spawn_adjust);
                let share = if let Size::Share(share) = size { f64::from(share) } else { 1.0 };
                let raiders = amount(level, previous, players, f64::from(rng.f32()), rules.max_raiders, mods.size_mult * share);
                let n = paid_for(raiders);
                if !forced && level < MIN_RAID_LEVEL {
                    return Err(Start::TooSmall);
                }
                (n, spawn_adjust(n, rules.max_raiders), raiders * super::storyteller::POINTS_PER_RAIDER)
            }
        }
    };
    // A command's count keeps to the open assault unless it names another way; the roll leaves the others alone.
    let mut plan_rng = Rng::new(seed(camp, now) ^ 0x5441_4354_4943);
    let mut way = tactic.unwrap_or_else(|| raid_tactics::choose(strength, plan_rng.next_u64(), |t| raid_tactics::allowed(camp, t, total)));
    let sites = buildings(camp);
    let heart = camp.hall.unwrap_or(camp.center);
    let mut spawns: Vec<Pos> = Vec::new();
    let (mut wanted, mut retries) = (way.points_wanted(total), 0);
    if way == Tactic::Split {
        for _ in 0..SPLIT_TRIES {
            if spawns.len() as u32 >= wanted {
                break;
            }
            if let Some(p) = spawn_point(w, heart, &sites, &mut rng).filter(|&p| spawns.iter().all(|&q| raid_tactics::apart(heart, p, q))) {
                spawns.push(p);
            }
        }
        if spawns.len() < 2 {
            way = Tactic::Assault;
            wanted = way.points_wanted(total);
        }
    }
    let mut tried = spawns.len() as u32;
    while way != Tactic::Split && tried < wanted {
        match spawn_point(w, heart, &sites, &mut rng) {
            Some(p) => {
                if !spawns.contains(&p) {
                    spawns.push(p);
                }
                tried += 1;
            }
            None if retries < SPAWN_RETRIES => retries += 1,
            None => tried += 1,
        }
    }
    if spawns.is_empty() {
        log::debug!("foundry: no raid: no ground to start from past the {} buildings around {heart:?}", sites.len());
        return Err(Start::NoSpawnPoint);
    }
    let picked = match culture {
        Some(_) => None,
        None if remnant => Some(constructs::faction()),
        None => illagers::pick(camp, now, rng.next_u64()).or_else(|| pick_faction(&camp.factions, rng.next_u64())),
    };
    let want = culture.or_else(|| picked.and_then(culture_of_faction));
    let biome = w.raid_biome(camp.center);
    let each = per_point(total, spawns.len() as u32);
    // One culture per raid (the saved state), rolled at the first point; the ship test is per point.
    let (rand, coin) = ((rng.next_u64() % 100) as u32, f64::from(rng.f32()));
    let (chosen, _) = choose_culture(want, biome, rand, coin, |c| super::raid_ships::fits(w, spawns[0], c, each));
    // Who comes by ship lands and fights as ever; only a command sends them another way by land.
    if tactic.is_none() && chosen.sails() && spawns.iter().any(|&p| super::raid_ships::fits(w, p, chosen, each)) {
        way = Tactic::Assault;
    }
    let points: Vec<Point> = spawns
        .iter()
        .map(|&spawn| {
            let ship = way == Tactic::Assault && chosen.sails() && super::raid_ships::fits(w, spawn, chosen, each);
            Point { spawn, horde: Horde::of_culture(chosen, each), ship, ship_amount: if ship { each } else { 0 }, ..Point::default() }
        })
        .collect();
    let nights_left = if points.iter().any(|p| p.ship) { super::raid_ships::SHIP_NIGHTS_LEFT } else { NIGHTS_LEFT };
    let active = Active {
        culture: chosen,
        faction: raid_faction(picked, chosen),
        started: now,
        nights_left,
        amount: total,
        level,
        diff_mod: diff_mod(difficulty, rules.difficulty, world, adjust),
        tier: mods.tier,
        beds: max_colonists(beds),
        points,
        tactic: way,
        charge_at: if way == Tactic::Split { now + raid_tactics::MUSTER_MIN + plan_rng.next_u64() % (raid_tactics::MUSTER_MAX - raid_tactics::MUSTER_MIN + 1) } else { 0 },
        ..Active::default()
    };
    Ok((active, adjust))
}

/// Starts a raid that is a major threat of its own.
pub fn start(camp: &mut Camp, w: &mut dyn World, forced: bool, culture: Option<Culture>, count: Option<u32>) -> Start {
    start_as(camp, w, forced, culture, count, None)
}

/// [`start`] with the archetype a command names.
pub fn start_as(camp: &mut Camp, w: &mut dyn World, forced: bool, culture: Option<Culture>, count: Option<u32>, tactic: Option<Tactic>) -> Start {
    let result = send(camp, w, forced, culture, count, tactic);
    if result == Start::Started {
        camp.story_struck(w.time());
    }
    result
}

pub(super) fn send(camp: &mut Camp, w: &mut dyn World, forced: bool, culture: Option<Culture>, count: Option<u32>, tactic: Option<Tactic>) -> Start {
    send_sized(camp, w, forced, culture, count.into(), tactic)
}

/// Plans a raid and hands it to the runtime (`raid_run::launch`); records it once it is out.
pub(super) fn send_sized(camp: &mut Camp, w: &mut dyn World, forced: bool, culture: Option<Culture>, size: Size, tactic: Option<Tactic>) -> Start {
    let (mut active, adjust) = match plan_sized(camp, w, forced, culture, size, tactic) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if !super::raid_run::launch(camp, w, &mut active) {
        let at: Vec<Pos> = active.points.iter().map(|p| p.spawn).collect();
        log::debug!("foundry: no raid: none of the {} {:?} raiders could be brought at {at:?}", active.amount, active.culture);
        return Start::NoSpawnPoint;
    }
    if let Some(landing) = active.landing.as_mut() {
        landing.thinned = !matches!(size, Size::Count(_));
    }
    let mut amount = active.amount;
    if active.landing.is_some() {
        (amount, active.initial) = super::raid_pods::expected(camp, &active);
    }
    camp.raids.spawn_adjust = adjust;
    camp.chronicle_add(super::chronicle::What::Raid, amount.to_string(), active.started);
    illagers::launched(camp, active.culture);
    camp.raids.begin(active);
    if let Some(record) = camp.raids.history.last_mut() {
        record.amount = amount;
    }
    Start::Started
}

fn try_waiting(camp: &mut Camp, w: &mut dyn World, forced: bool) {
    if camp.raids.next.as_ref().is_some_and(|p| p.omen) && !server_has_room(camp) {
        return;
    }
    let result = start(camp, w, forced, None, None);
    camp.raids.settle(result);
    // With nobody near, the ground was not searched: the raid waits for a nightfall when it can be.
    if result == Start::NoSpawnPoint && ticking_with_margin(w, camp.hall.unwrap_or(camp.center)) {
        camp.story_raid_failed(w.time());
    }
}

/// Once per camp tick: the nightfall edge, a daytime raid that is due, and the running raid.
pub fn tick(camp: &mut Camp, w: &mut dyn World) {
    if w.block(camp.center) != BlockView::Unloaded {
        camp.raids.beds = home_beds(camp);
    }
    let night = w.is_night();
    let fell = camp.raids.night == Some(false) && night;
    camp.raids.night = Some(night);
    if fell {
        nightfall(camp, w);
    }
    if !night {
        let time = (w.day_time() % DAY) as u32;
        if let Some(p) = camp.raids.next.clone() {
            if p.day_at.is_some_and(|at| time >= at && u64::from(time) < NIGHTFALL) && w.time() % 100 == 0 {
                try_waiting(camp, w, p.forced);
            }
        }
    }
    super::raid_run::tick(camp, w);
}

/// `(min, average)` nights between raids: the configured ones, shortened by world evolution.
pub(super) fn spacing(camp: &Camp) -> (u32, u32) {
    let (mods, rules) = (raid_mods(camp.rt.evolution), camp.rt.raid_settings);
    (mods.min_nights(rules.min_nights.max(0) as u32), mods.average_nights(rules.average_nights.max(0) as u32))
}

fn nightfall(camp: &mut Camp, w: &mut dyn World) {
    let rules = camp.rt.raid_settings;
    let (min_nights, average_nights) = spacing(camp);
    let mut rng = Rng::new(seed(camp, w.time()) ^ 0x4e49_4748_5446_414c);
    let cx = NightCx {
        // The storyteller books its own raids.
        can_raid: !camp.rt.rules.storyteller && can_raid(camp, w),
        night_only: rules.night_only,
        min_nights,
        average_nights,
        beds: camp.raids.beds,
        roll: f64::from(rng.f32()),
        day_at: (rng.next_u64() % 12_000) as u32,
    };
    // The running raid counts its nights before a new one may start.
    super::raid_run::nightfall(camp, w);
    if let Some(p) = camp.raids.nightfall(&cx) {
        try_waiting(camp, w, p.forced);
    }
}

/// An operator books a raid for the next nightfall; false on peaceful.
pub fn book(camp: &mut Camp, w: &dyn World) -> bool {
    if w.peaceful() {
        return false;
    }
    camp.raids.next = Some(Pending { forced: true, ..Pending::default() });
    true
}

/// `/foundry raids status`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Status {
    pub level: u32,
    pub beds: u32,
    pub difficulty: u8,
    pub nights_since: u32,
    pub extra_days: u32,
    pub waiting: bool,
    pub active: bool,
    pub chance: f64,
}

pub fn status(camp: &Camp, w: &dyn World) -> Status {
    let (min, average) = spacing(camp);
    let s = &camp.raids;
    Status {
        level: colony_level(camp, s.beds),
        beds: max_colonists(s.beds),
        difficulty: s.difficulty,
        nights_since: s.nights_since,
        extra_days: s.extra_days,
        waiting: s.next.is_some(),
        active: s.active.is_some(),
        chance: s.chance(!camp.rt.rules.storyteller && can_raid(camp, w), min, average),
    }
}

impl Camp {
    /// A colonist died or was carried off (called before it leaves the roster; prisoners do not count).
    pub(crate) fn raid_lost(&mut self, id: ColonistId) {
        let Some(c) = self.colonists.iter().find(|c| c.id == id).filter(|c| c.prisoner.is_none()) else { return };
        let guard = c.hired == Some(Work::Guard);
        self.raids.lost_colonist(guard);
        self.story_loss(super::storyteller::Loss::Gone, self.rt.last_tick.unwrap_or(0));
    }
}

// ---------------------------------------------------------------------------------------------
// What the runtime asks of the world
// ---------------------------------------------------------------------------------------------

/// A raider to spawn (R1 gives it its stats and gear from these).
#[derive(Clone, Debug, PartialEq)]
pub struct Spawn {
    /// One of [`RAIDERS`], or a vanilla extra.
    pub kind: &'static str,
    pub at: Vec3,
    pub level: u32,
    pub diff_mod: f64,
    pub tier: u8,
    /// A tier 4+ chief with double health ([`super::raiders::units`]).
    pub elite: bool,
    /// Rides this one (a ravager's rider).
    pub rider: Option<&'static str>,
}

/// A raid's boss bar (R2).
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    /// Names the bar: the camp's claim centre and the raid's start.
    pub key: (Pos, u64),
    pub title: Line,
    /// 0..1.
    pub progress: f32,
    pub players: Vec<u128>,
}

// ---------------------------------------------------------------------------------------------
// What the engine's hooks saw
// ---------------------------------------------------------------------------------------------

/// A raider event a hook saw, applied at the next level tick (hooks may run while the state is held).
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// R4: a raider died; `by`: the player or entity that killed it.
    Died { uuid: u128, kind: &'static str, at: Option<Vec3>, by: Option<u128> },
    /// R4: a raider was hurt (ends the camp-fire preparation; the downed roll's hit window).
    Hurt { entity: u32, amount: f32, by: Option<u32> },
    /// R2: a raider or tier extra came into the level (a replaced one, loaded again).
    Joined { entity: u32 },
    /// R2: a prisoner was picked up; a raider among them leaves its raid.
    Captured { uuid: u128 },
    /// R4: a hard hit comes back at the player who dealt it.
    Thorns { attacker: u32, amount: f32 },
    /// MECHS: a shock charge burst here.
    ShockBurst { at: Vec3, by: u32 },
    /// MECHS: lightning struck a construct.
    Shocked { entity: u32 },
    /// MECHS: a bombard's shell came down.
    Shell { projectile: u32, owner: u32, at: Vec3 },
}

/// The static id of a raider type (hooks carry a borrowed one).
pub fn raider_id(kind: &str) -> Option<&'static str> {
    RAIDERS.iter().find(|r| r.0 == kind).map(|r| r.0)
}
