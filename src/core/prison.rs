//! The prison (RC1): Foundry's own building, in MineColonies' look (MineColonies has none). It is the
//! warden's hut (`Work::Warden`, files `prison<level>.json` from `tools/make_prison.py`): a guard room
//! with the warden's desk (the hut block) and a guard post, and behind a wall of iron bars the cells,
//! each with a prisoner's cot, a food trough and an iron door.
//!
//! This module only reads the building: where its cells, cots, troughs and doors are, and which items
//! are prisoner clothes. What prisoners and the warden do there is the prisoner behaviour's (RC1).

use super::Pos;
use super::Work;
use serde::{Deserialize, Serialize};
use super::blueprint::Blueprint;
use super::factions::{FactionBook, FactionKind};

/// The warden's desk: the prison's hut block and the warden's station.
pub const WARDEN_DESK: &str = "foundry_settlements:hut_warden";
/// A prisoner's cot: a bed that marks a prisoner's place (one prisoner each). Not a vanilla bed
/// (one block, nobody sleeps the night away in it).
pub const PRISONER_COT: &str = "foundry_settlements:prisoner_cot";
/// Where a prisoner's meals are put.
pub const FOOD_TROUGH: &str = "foundry_settlements:food_trough";
/// A cell's door: vanilla's, so only the warden (or redstone) opens it.
pub const CELL_DOOR: &str = "minecraft:iron_door";
/// Prisoner clothes (chest, legs): what a prisoner is dressed in.
pub const UNIFORM: [&str; 2] = ["foundry_settlements:prisoner_tunic", "foundry_settlements:prisoner_trousers"];

/// Whether `item` is part of the prisoner uniform.
pub fn is_uniform(item: &str) -> bool {
    UNIFORM.contains(&item)
}

/// Whether a blueprint is a prison (any level).
pub fn is_prison(bp: &Blueprint) -> bool {
    bp.workplace().is_some_and(|(w, _)| w == Work::Warden)
}

/// One cell of a prison: its cot (where the prisoner sleeps; the cell's key), its trough and door,
/// positions in the blueprint's frame (relative to the hut block, before rotation).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub cot: Pos,
    pub foot: Option<Pos>,
    pub trough: Option<Pos>,
    pub door: Option<Pos>,
}

fn of(bp: &Blueprint, block: &str) -> Vec<Pos> {
    bp.parts.iter().filter(|p| p.block == block).map(|p| p.at).collect()
}

fn d2(a: Pos, b: Pos) -> i32 {
    (0..3).map(|i| (a[i] - b[i]).pow(2)).sum()
}

/// The prison's cells: one per cot, with the nearest trough and cell door not already another
/// cell's. Empty for any other building.
pub fn cells(bp: &Blueprint) -> Vec<Cell> {
    fn legacy_foot(p: &super::blueprint::Part) -> Option<Pos> {
        let (_, facing) = p.props.iter().find(|(k, _)| k == "facing")?;
        let (dx, dz) = match facing.as_str() {
            "north" => (0, -1),
            "south" => (0, 1),
            "west" => (-1, 0),
            "east" => (1, 0),
            _ => return None,
        };
        Some([p.at[0] + dx, p.at[1], p.at[2] + dz])
    }
    if !is_prison(bp) {
        return Vec::new();
    }
    let mut troughs = of(bp, FOOD_TROUGH);
    let mut doors = of(bp, CELL_DOOR);
    fn take(list: &mut Vec<Pos>, at: Pos) -> Option<Pos> {
        let i = (0..list.len()).min_by_key(|i| d2(list[*i], at))?;
        Some(list.remove(i))
    }
    bp.parts
        .iter()
        .filter(|p| p.block == PRISONER_COT)
        .map(|p| {
            // `cot` is the head half; a saved 1x1 cot has no `facing` and its foot lies toward its old `facing` prop.
            let (cot, foot) = match p.facing.and_then(|t| super::blueprint::second_half(&p.block, p.at, Some(t))) {
                Some((head, _, _)) => (head, Some(p.at)),
                None => (p.at, legacy_foot(p)),
            };
            Cell { cot, foot, trough: take(&mut troughs, cot), door: take(&mut doors, cot) }
        })
        .collect()
}

/// How many prisoners the prison holds: one per cot.
pub fn capacity(bp: &Blueprint) -> usize {
    if is_prison(bp) { of(bp, PRISONER_COT).len() } else { 0 }
}

// ---------------------------------------------------------------------------------------------
// Prisoner behaviour (RC1). Pure rules over plain data, so every one is unit-tested: the camp
// keeps a `Prison` per prison building and calls these from its tick. Randomness is seeded
// (`roll`), so a run replays.
// ---------------------------------------------------------------------------------------------

use super::recreation::roll;

/// Ticks in a day, and between warden talks (three in-game hours).
pub const DAY: u32 = 24_000;
pub const TALK_EVERY: u32 = 3_000;
/// How far an escape spreads to other cells.
pub const BREAK_RADIUS: i32 = 20;

/// What a captive is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Raider,
    Pillager,
    Barbarian,
    /// A member of a faction that was not hostile to the colony.
    Innocent,
}

impl Kind {
    /// What a captured creature of this entity type is: the raiders (None: not capturable).
    pub fn of_entity(entity: &str) -> Option<Kind> {
        if entity == super::turned::ENTITY {
            return Some(Kind::Raider);
        }
        if let Some((culture, _)) = super::raids::raider(entity) {
            return match culture {
                super::raids::Culture::Construct => None,
                super::raids::Culture::Pirate => Some(Kind::Raider),
                _ => Some(Kind::Barbarian),
            };
        }
        match super::short(entity) {
            "pillager" => Some(Kind::Pillager),
            "vindicator" | "evoker" | "illusioner" => Some(Kind::Raider),
            "barbarian" | "bandit" => Some(Kind::Barbarian),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Kind::Raider => "Raider",
            Kind::Pillager => "Pillager",
            Kind::Barbarian => "Barbarian",
            Kind::Innocent => "Captive",
        }
    }

    /// Hostile kinds are guilty: capturing them angers nobody, executing them weighs less.
    pub fn guilty(self) -> bool {
        self != Kind::Innocent
    }

    /// The faction a captive of this kind belongs to when nobody said: raiders are pirates, an
    /// innocent is a civil settler (B-3: "raiders without a known faction: the pirates slot").
    pub fn default_faction(self) -> u8 {
        if self.guilty() { FactionKind::Pirates.slot() } else { FactionKind::CivilSettlement.slot() }
    }
    /// Starting resistance range (inclusive), by kind.
    pub fn resistance_range(self) -> (u32, u32) {
        match self {
            Kind::Raider => (5, 8),
            Kind::Pillager => (6, 9),
            Kind::Barbarian => (7, 9),
            Kind::Innocent => (5, 7),
        }
    }
}

/// The warden's order for one prisoner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    Recruit,
    ReduceResistance,
    Release,
    Execute,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prisoner {
    pub id: u64,
    pub kind: Kind,
    pub resistance: f32,
    pub order: Order,
    pub mood: i32,
    /// 0 (starved) ..= 1 (fed).
    pub food: f32,
    pub cot: Pos,
    /// Ticks until this prisoner tries to break out (counts down faster in bad conditions).
    pub break_in: f32,
    /// Ticks since the last warden talk.
    pub since_talk: u32,
    /// The faction it belongs to (None: its kind's default; an arrested colonist has none).
    #[serde(default)]
    pub faction: Option<u8>,
    /// Counts as guilty until this tick (an arrested guest that fought back).
    #[serde(default)]
    pub guilty_until: u64,
    /// Was one of the camp's own colonists before it was arrested.
    #[serde(default)]
    pub was_colonist: bool,
    /// A stranger of no faction (a wanderer): no goodwill moves with what happens to it.
    #[serde(default)]
    pub factionless: bool,
    /// KIDNAP K10: a turned captive recaptured in a raid; recruiting brings them home (4.2 without RESCUED).
    #[serde(default)]
    pub was_turned_captive: bool,
}

impl Prisoner {
    /// The faction its release, capture and execution move: its own, else its kind's. An arrested
    /// colonist and a stranger belong to none.
    pub fn faction_id(&self) -> Option<u8> {
        self.faction.or((!self.was_colonist && !self.factionless).then(|| self.kind.default_faction()))
    }

    /// Hostile kinds are always guilty; an innocent is while it harmed the colony in the last day
    /// (`guilty_until`; colony-sim wiki "Prisoner": "harmed the colony in the last 24 h").
    pub fn is_guilty(&self, now: u64) -> bool {
        self.kind.guilty() || now < self.guilty_until
    }

    /// Prisoners wear the uniform and do no work.
    pub fn works(&self) -> bool {
        false
    }
}

/// A raider is downed (knocked out, not killed) at a third of its health or less.
pub fn is_downed(health: f32, max: f32) -> bool {
    max > 0.0 && health > 0.0 && health <= max / 3.0
}

impl Order {
    pub const ALL: [Order; 4] = [Order::Recruit, Order::ReduceResistance, Order::Release, Order::Execute];

    pub fn name(self) -> &'static str {
        match self {
            Order::Recruit => "Recruit",
            Order::ReduceResistance => "Reduce resistance",
            Order::Release => "Release",
            Order::Execute => "Execute",
        }
    }
}

/// What a capture did.
#[derive(Clone, Debug, PartialEq)]
pub struct Capture {
    pub prisoner: Prisoner,
    /// The captive's faction was not hostile: it is angry now.
    pub angers_faction: bool,
    /// The faction of the captive (see [`Prisoner::faction`]).
    pub faction: Option<u8>,
}

/// A colonist carries a downed (not dead) person to a free cot. `None`: dead, not downed, or no room.
pub fn capture(seed: u64, id: u64, kind: Kind, downed: bool, dead: bool, free_cot: Option<Pos>) -> Option<Capture> {
    capture_of(seed, id, kind, None, downed, dead, free_cot)
}

/// [`capture`] of a member of `faction` (None: the kind's default).
pub fn capture_of(seed: u64, id: u64, kind: Kind, faction: Option<u8>, downed: bool, dead: bool, free_cot: Option<Pos>) -> Option<Capture> {
    let cot = free_cot?;
    if dead || !downed {
        return None;
    }
    let (lo, hi) = kind.resistance_range();
    let resistance = (lo + (roll(seed ^ id) % u64::from(hi - lo + 1)) as u32) as f32;
    Some(Capture {
        prisoner: Prisoner {
            id,
            kind,
            resistance,
            order: Order::ReduceResistance,
            mood: 0,
            food: 1.0,
            cot,
            break_in: base_break_ticks(seed, id),
            since_talk: 0,
            faction,
            guilty_until: 0,
            was_colonist: false,
            factionless: false,
            was_turned_captive: false,
        },
        angers_faction: !kind.guilty(),
        faction,
    })
}

/// The first cot of the prison's cells that no prisoner holds.
pub fn free_cot(cells: &[Pos], held: &[Pos]) -> Option<Pos> {
    cells.iter().copied().find(|c| !held.contains(c))
}

/// Mood factor of a talk, piecewise through the wiki's points: 0.2 at -100, 1.0 at 0, 1.5 at +100.
pub fn mood_factor(mood: i32) -> f32 {
    let m = mood.clamp(-100, 100) as f32;
    if m < 0.0 { 1.0 + 0.8 * m / 100.0 } else { 1.0 + 0.5 * m / 100.0 }
}

/// The warden's Social skill as a factor: 1.0 at level 0, +5% a level.
pub fn social_factor(level: u32) -> f32 {
    1.0 + level as f32 * 0.05
}

/// How much one warden talk lowers resistance: 1.0 x opinion(0.5-1.5) x mood(0.2-1.5) x Social.
pub fn talk_reduction(opinion: f32, mood: i32, social_level: u32) -> f32 {
    opinion.clamp(0.5, 1.5) * mood_factor(mood) * social_factor(social_level)
}

/// One warden talk: lowers resistance (never below 0). True when it just reached 0.
pub fn talk(p: &mut Prisoner, opinion: f32, social_level: u32) -> bool {
    if p.resistance <= 0.0 {
        return false;
    }
    p.resistance = (p.resistance - talk_reduction(opinion, p.mood, social_level)).max(0.0);
    p.since_talk = 0;
    p.resistance == 0.0
}

/// Whether a talk is due (the warden talks every few in-game hours).
pub fn talk_due(p: &Prisoner) -> bool {
    p.since_talk >= TALK_EVERY && p.resistance > 0.0
}

/// The recruit roll at resistance 0: better mood and a bigger colony make it likelier (5%..95%).
pub fn recruit_chance(mood: i32, colony_size: u32) -> f32 {
    (0.3 + mood.clamp(-100, 100) as f32 / 200.0 + colony_size.min(40) as f32 / 100.0).clamp(0.05, 0.95)
}

/// `forced` (B-10 inspired recruitment) skips the roll.
pub fn recruit_roll(seed: u64, id: u64, mood: i32, colony_size: u32, forced: bool) -> bool {
    forced || (roll(seed ^ id.rotate_left(17)) % 10_000) as f32 / 10_000.0 < recruit_chance(mood, colony_size)
}

/// What an order does to the colony.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Nothing yet (still working on resistance).
    Pending,
    /// Becomes a colonist.
    Recruited,
    /// Recruit roll failed at resistance 0: the prisoner stays, the warden keeps talking.
    Refused,
    /// Freed: its faction (None: an arrested colonist) thinks better of the colony by `goodwill`
    /// points (what `FactionBook::release` will give; 0 for a locked faction).
    Released { faction: Option<u8>, goodwill: i32 },
    /// Killed: the colony's thoughts depend on `guilty` (`jail.rs` thoughts).
    Executed { guilty: bool },
}

/// Applies the prisoner's order. Recruit needs resistance 0 and a roll; Reduce just waits.
pub fn resolve(p: &Prisoner, seed: u64, colony_size: u32, factions: &FactionBook, now: u64) -> Outcome {
    match p.order {
        Order::Release => {
            let faction = p.faction_id();
            let goodwill = faction.and_then(|f| factions.get(f)).map_or(0, |f| f.release_delta() as i32);
            Outcome::Released { faction, goodwill }
        }
        Order::Execute => Outcome::Executed { guilty: p.is_guilty(now) },
        Order::Recruit if p.resistance <= 0.0 => {
            if recruit_roll(seed, p.id, p.mood, colony_size, false) { Outcome::Recruited } else { Outcome::Refused }
        }
        Order::Recruit | Order::ReduceResistance => Outcome::Pending,
    }
}

/// Chance an arrest succeeds: 0.5 + 5% a level of the arrester's Social, at most 0.95
/// [unsourced: the wiki says "depends on Social skill"].
pub fn arrest_chance(social_level: u32) -> f32 {
    (0.5 + social_level as f32 * 0.05).clamp(0.5, 0.95)
}

/// The seeded roll of an arrest.
pub fn arrest_roll(seed: u64, id: u64, social_level: u32) -> bool {
    (roll(seed ^ id.rotate_left(41)) % 10_000) as f32 / 10_000.0 < arrest_chance(social_level)
}

/// The warden brings food to the trough: fed to full. Without it, food drains over a day.
pub fn feed(p: &mut Prisoner) {
    p.food = 1.0;
}

pub fn hunger_tick(p: &mut Prisoner, dt: u32) {
    p.food = (p.food - dt as f32 / DAY as f32).max(0.0);
}

/// Light level (0..=15) from which a cell counts as lit.
pub const CELL_LIT_MIN: u8 = 8;

/// Mood from the cell: light, bed, decor and meals each count (a fed, lit, furnished cell is +), the
/// base of a prisoner being a prisoner is -20. Clamped to -100..=100.
pub fn cell_mood(lit: bool, decor: i32, food: f32) -> i32 {
    (-20 + if lit { 10 } else { -10 } + decor.clamp(-20, 20) + ((food - 0.5) * 40.0) as i32).clamp(-100, 100)
}

fn base_break_ticks(seed: u64, id: u64) -> f32 {
    // 2..4 days, per prisoner.
    (u64::from(2 * DAY) + roll(seed ^ id.rotate_left(33)) % u64::from(2 * DAY)) as f32
}

/// How fast a prisoner's break timer runs: x2 with no warden on duty, x0.5 behind an iron door.
/// Mood does not change it (the colony-sim wiki/wiki/Prisoner: "mood does not change prison-break chance").
pub fn break_rate(warden_on_duty: bool, iron_door: bool) -> f32 {
    (if warden_on_duty { 1.0 } else { 2.0 }) * if iron_door { 0.5 } else { 1.0 }
}

/// Advances one prisoner's break timer; true when it runs out (they break out).
pub fn break_tick(p: &mut Prisoner, dt: u32, warden_on_duty: bool, iron_door: bool) -> bool {
    p.since_talk += dt;
    p.break_in -= dt as f32 * break_rate(warden_on_duty, iron_door);
    p.break_in <= 0.0
}

/// What an escape does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Escape {
    pub escapee: u64,
    /// Escapees open doors and grab weapons on the way.
    pub opens_doors: bool,
    pub grabs_weapons: bool,
    /// Other prisoners that join (cots within BREAK_RADIUS, 50% each).
    pub joiners: Vec<u64>,
}

pub fn escape(seed: u64, who: &Prisoner, others: &[Prisoner]) -> Escape {
    let mut joiners = Vec::new();
    for o in others.iter().filter(|o| o.id != who.id && d2(o.cot, who.cot) <= BREAK_RADIUS * BREAK_RADIUS) {
        if roll(seed ^ o.id.rotate_left(9) ^ who.id) % 2 == 0 {
            joiners.push(o.id);
        }
    }
    Escape { escapee: who.id, opens_doors: true, grabs_weapons: true, joiners }
}

/// With no warden on duty for a whole day, the prisoners flee.
pub fn flee(no_warden_ticks: u32) -> bool {
    no_warden_ticks >= DAY
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Priorities, blueprint};

    const LEVELS: [&str; 3] = [
        include_str!("../../data/foundry_settlements/foundry_blueprints/medievaloak/prison1.json"),
        include_str!("../../data/foundry_settlements/foundry_blueprints/medievaloak/prison2.json"),
        include_str!("../../data/foundry_settlements/foundry_blueprints/medievaloak/prison3.json"),
    ];

    fn level(l: usize) -> Blueprint {
        Blueprint::from_import(&format!("warden_hut_{l}"), "medievaloak", LEVELS[l - 1]).expect("prison blueprint reads")
    }

    #[test]
    fn prison_levels_are_the_wardens_hut() {
        for l in 1..=3 {
            let bp = level(l);
            assert_eq!(bp.workplace(), Some((Work::Warden, l as u8)));
            assert!(is_prison(&bp));
            // The warden's desk is the hut block at the anchor, facing the entrance, and the station.
            let desk = bp.parts.iter().find(|p| p.at == [0, 0, 0]).expect("a block at the anchor");
            assert_eq!(desk.block, WARDEN_DESK);
            assert!(desk.props.iter().any(|(k, v)| k == "facing" && v == "south"));
            assert_eq!(bp.station(), Some([0, 0, 0]));
            assert_eq!(bp.parts.iter().filter(|p| p.block == WARDEN_DESK).count(), 1);
        }
    }

    #[test]
    fn every_cell_has_a_cot_a_trough_and_a_door() {
        for (l, want) in [(1, 2), (2, 3), (3, 4)] {
            let bp = level(l);
            assert_eq!(capacity(&bp), want, "level {l}");
            let cells = cells(&bp);
            assert_eq!(cells.len(), want);
            let mut doors: Vec<Pos> = cells.iter().map(|c| c.door.expect("a door")).collect();
            doors.sort();
            doors.dedup();
            assert_eq!(doors.len(), want, "one door per cell");
            for c in &cells {
                let t = c.trough.expect("a trough");
                assert!(d2(t, c.cot) <= 4, "the trough is beside the cot");
                assert_eq!(c.cot[1], 0, "cots stand on the floor (the desk's level)");
            }
            // The 1x2 cot is a two-part bed to the builder (`facing` points foot -> head).
            assert!(bp.parts.iter().filter(|p| p.block == PRISONER_COT).all(|p| p.facing.is_some()));
            for c in &cells {
                let foot = c.foot.expect("1x2 cot has a foot half");
                assert_eq!((c.cot[0] - foot[0]).abs() + (c.cot[1] - foot[1]).abs() + (c.cot[2] - foot[2]).abs(), 1);
            }
        }
    }

    #[test]
    fn legacy_1x1_cot_blueprint_still_produces_cell() {
        let bp = Blueprint {
            name: "prison_hut_1".into(),
            style: None,
            graves: Vec::new(),
            volume: None,
            parts: vec![
                crate::core::blueprint::Part { at: [0, 0, 0], block: WARDEN_DESK.into(), item: WARDEN_DESK.into(), facing: None, props: vec![("facing".into(), "south".into())] },
                crate::core::blueprint::Part { at: [2, 0, -4], block: PRISONER_COT.into(), item: PRISONER_COT.into(), facing: None, props: vec![("facing".into(), "south".into())] },
            ],
        };
        let cs = cells(&bp);
        assert_eq!(cs.len(), 1);
        assert_eq!(cs[0].cot, [2, 0, -4]);
        assert_eq!(cs[0].foot, Some([2, 0, -3]));
    }

    #[test]
    fn upgrades_grow_the_prison() {
        let span = |bp: &Blueprint| {
            let xs: Vec<i32> = bp.parts.iter().map(|p| p.at[0]).collect();
            xs.iter().max().unwrap() - xs.iter().min().unwrap()
        };
        assert!(span(&level(1)) < span(&level(2)) && span(&level(2)) < span(&level(3)));
        assert!(level(1).bill().len() > 3);
    }

    #[test]
    fn other_buildings_have_no_cells() {
        let hut = blueprint::hut(Work::Build, 2);
        assert!(!is_prison(&hut));
        assert!(cells(&hut).is_empty());
        assert_eq!(capacity(&hut), 0);
        // The fallback hut of the warden still is a prison (no cells: no cots).
        assert!(is_prison(&blueprint::hut(Work::Warden, 1)));
    }

    // ---- prisoner behaviour (RC1) ----
    fn pr(id: u64) -> Prisoner {
        capture(7, id, Kind::Raider, true, false, Some([0, 0, 0])).unwrap().prisoner
    }

    #[test]
    fn capture_needs_downed_alive_and_a_cot() {
        assert!(capture(1, 1, Kind::Raider, true, false, Some([1, 0, 1])).is_some());
        assert!(capture(1, 1, Kind::Raider, false, false, Some([1, 0, 1])).is_none(), "standing raiders are not carried");
        assert!(capture(1, 1, Kind::Raider, true, true, Some([1, 0, 1])).is_none(), "killed, not downed");
        assert!(capture(1, 1, Kind::Raider, true, false, None).is_none(), "no free cot");
        let cot = free_cot(&[[0, 0, 0], [2, 0, 0]], &[[0, 0, 0]]);
        assert_eq!(cot, Some([2, 0, 0]));
        assert_eq!(free_cot(&[[0, 0, 0]], &[[0, 0, 0]]), None);
    }

    #[test]
    fn capturing_the_innocent_angers_their_faction() {
        assert!(!capture(1, 1, Kind::Raider, true, false, Some([0; 3])).unwrap().angers_faction);
        assert!(capture(1, 1, Kind::Innocent, true, false, Some([0; 3])).unwrap().angers_faction);
    }

    #[test]
    fn resistance_is_random_by_kind_and_seeded() {
        for kind in [Kind::Raider, Kind::Pillager, Kind::Barbarian, Kind::Innocent] {
            let (lo, hi) = kind.resistance_range();
            assert!(5 <= lo && hi <= 9);
            let mut seen = std::collections::BTreeSet::new();
            for id in 0..200 {
                let r = capture(3, id, kind, true, false, Some([0; 3])).unwrap().prisoner.resistance as u32;
                assert!((lo..=hi).contains(&r));
                seen.insert(r);
            }
            assert!(seen.len() > 1, "varies");
        }
        let a = capture(3, 9, Kind::Raider, true, false, Some([0; 3])).unwrap();
        assert_eq!(a, capture(3, 9, Kind::Raider, true, false, Some([0; 3])).unwrap(), "same seed, same prisoner");
    }

    #[test]
    fn prisoners_do_no_work_and_wear_the_uniform() {
        assert!(!pr(1).works());
        assert!(UNIFORM.iter().all(|i| is_uniform(i)));
    }

    #[test]
    fn talk_formula() {
        assert!((talk_reduction(1.0, 0, 0) - 1.0).abs() < 1e-5); // mood 0 -> 1.0
        assert!((mood_factor(-100) - 0.2).abs() < 1e-6 && (mood_factor(0) - 1.0).abs() < 1e-6 && (mood_factor(100) - 1.5).abs() < 1e-6);
        assert!((talk_reduction(9.0, 100, 0) - 2.25).abs() < 1e-5, "opinion clamps to 1.5");
        assert!((talk_reduction(0.0, 100, 0) - 0.75).abs() < 1e-6, "opinion clamps to 0.5");
        assert!(talk_reduction(1.0, 0, 10) > talk_reduction(1.0, 0, 0), "Social skill helps");
    }

    #[test]
    fn talks_lower_resistance_to_zero_but_not_below() {
        let mut p = pr(1);
        p.resistance = 1.0;
        p.mood = 100;
        assert!(talk(&mut p, 1.5, 5));
        assert_eq!(p.resistance, 0.0);
        assert!(!talk(&mut p, 1.0, 0), "already at 0");
        let mut q = pr(2);
        q.resistance = 8.0;
        assert!(!talk(&mut q, 1.0, 0));
        assert!(q.resistance < 8.0 && q.resistance >= 7.0 - 1e-6);
    }

    #[test]
    fn talks_come_every_few_hours() {
        let mut p = pr(1);
        assert!(!talk_due(&p));
        break_tick(&mut p, TALK_EVERY, true, false);
        assert!(talk_due(&p));
        talk(&mut p, 1.0, 0);
        assert!(!talk_due(&p));
    }

    #[test]
    fn recruit_needs_zero_resistance_then_a_roll() {
        let mut p = pr(1);
        p.order = Order::Recruit;
        assert_eq!(resolve(&p, 5, 10, &book(), 0), Outcome::Pending, "still resisting");
        p.resistance = 0.0;
        assert!(recruit_chance(100, 40) > recruit_chance(-100, 0));
        assert!((0.05..=0.95).contains(&recruit_chance(-100, 0)) && (0.05..=0.95).contains(&recruit_chance(100, 99)));
        p.mood = 100;
        let wins = (0..1000).filter(|s| resolve(&p, *s, 40, &book(), 0) == Outcome::Recruited).count();
        assert!(wins > 800, "happy prisoner in a big colony joins: {wins}");
        p.mood = -100;
        let wins = (0..1000).filter(|s| resolve(&p, *s, 0, &book(), 0) == Outcome::Recruited).count();
        assert!(wins < 150, "miserable prisoner in a tiny colony rarely does: {wins}");
        assert_eq!(resolve(&p, 1, 0, &book(), 0) == Outcome::Refused, resolve(&p, 1, 0, &book(), 0) != Outcome::Recruited);
        assert!(recruit_roll(1, 1, -100, 0, true), "forced skips the roll");
    }

    fn book() -> FactionBook {
        FactionBook::new(3)
    }

    #[test]
    fn release_and_execute_outcomes() {
        let mut p = pr(1);
        p.order = Order::Release;
        // A pirate: the locked faction gives nothing.
        assert_eq!(resolve(&p, 1, 5, &book(), 0), Outcome::Released { faction: Some(FactionKind::Pirates.slot()), goodwill: 0 });
        p.order = Order::Execute;
        assert_eq!(resolve(&p, 1, 5, &book(), 0), Outcome::Executed { guilty: true });
        p.kind = Kind::Innocent;
        assert_eq!(resolve(&p, 1, 5, &book(), 0), Outcome::Executed { guilty: false });
        p.guilty_until = 100;
        assert_eq!(resolve(&p, 1, 5, &book(), 99), Outcome::Executed { guilty: true }, "it harmed the colony in the last day");
        assert_eq!(resolve(&p, 1, 5, &book(), 100), Outcome::Executed { guilty: false });
        p.order = Order::Release;
        let Outcome::Released { faction, goodwill } = resolve(&p, 1, 5, &book(), 0) else { panic!() };
        assert_eq!(faction, Some(FactionKind::CivilSettlement.slot()));
        assert!(goodwill == 12 || goodwill == 15, "the release table: {goodwill}");
        p.was_colonist = true;
        assert!(matches!(resolve(&p, 1, 5, &book(), 0), Outcome::Released { faction: None, goodwill: 0 }), "an arrested colonist has no faction");
    }

    #[test]
    fn break_rate_ignores_mood() {
        // The rate takes no mood at all; the timer ticks equally whatever the prisoner's mood.
        let (mut a, mut b) = (pr(3), pr(3));
        a.mood = -100;
        b.mood = 100;
        break_tick(&mut a, 5000, true, false);
        break_tick(&mut b, 5000, true, false);
        assert_eq!(a.break_in, b.break_in);
        assert_eq!(break_rate(false, false), 2.0);
        assert_eq!(break_rate(true, true), 0.5);
        assert_eq!(break_rate(true, false), 1.0);
    }

    #[test]
    fn mood_factor_points() {
        assert!((mood_factor(-100) - 0.2).abs() < 1e-6);
        assert!((mood_factor(0) - 1.0).abs() < 1e-6);
        assert!((mood_factor(100) - 1.5).abs() < 1e-6);
        assert!((mood_factor(-50) - 0.6).abs() < 1e-6 && (mood_factor(50) - 1.25).abs() < 1e-6, "piecewise, not linear");
    }

    #[test]
    fn food_and_mood() {
        let mut p = pr(1);
        hunger_tick(&mut p, DAY / 2);
        assert!((p.food - 0.5).abs() < 1e-5);
        feed(&mut p);
        assert_eq!(p.food, 1.0);
        hunger_tick(&mut p, 2 * DAY);
        assert_eq!(p.food, 0.0);
        assert!(cell_mood(true, 10, 1.0) > cell_mood(false, -10, 0.0));
        assert!((-100..=100).contains(&cell_mood(true, 99, 5.0)));
    }

    #[test]
    fn break_timer_rules() {
        // No warden on duty: faster. Iron door: slower. Mood: no effect.
        assert!(break_rate(false, false) > break_rate(true, false));
        assert!(break_rate(true, true) < break_rate(true, false));
        let mut p = pr(1);
        let start = p.break_in;
        assert!((2 * DAY) as f32 <= start && start < (4 * DAY) as f32);
        assert!(!break_tick(&mut p, 1000, true, true));
        assert!(p.break_in < start);
        assert!(break_tick(&mut p, 10 * DAY, true, true), "in the end they break out");
    }

    #[test]
    fn escapes_open_doors_grab_weapons_and_pull_neighbours() {
        let mut ps: Vec<Prisoner> = (0..40).map(pr).collect();
        for (i, p) in ps.iter_mut().enumerate() {
            p.cot = if i < 30 { [i as i32 % 5, 0, 0] } else { [100, 0, 0] };
        }
        let e = escape(11, &ps[0], &ps);
        assert!(e.opens_doors && e.grabs_weapons);
        assert!(!e.joiners.contains(&0));
        assert!(e.joiners.iter().all(|id| *id < 30), "only cells within 20 blocks join");
        assert!((8..=22).contains(&e.joiners.len()), "about half of 29: {}", e.joiners.len());
        assert_eq!(e, escape(11, &ps[0], &ps), "seeded");
    }

    #[test]
    fn no_warden_for_a_day_means_they_flee() {
        assert!(!flee(DAY - 1));
        assert!(flee(DAY));
    }


    #[test]
    fn uniform_items() {
        assert!(is_uniform("foundry_settlements:prisoner_tunic"));
        assert!(is_uniform("foundry_settlements:prisoner_trousers"));
        assert!(!is_uniform("minecraft:leather_chestplate"));
    }

    #[test]
    fn warden_work() {
        assert_eq!(Work::parse("warden"), Some(Work::Warden));
        assert_eq!(Work::parse("prison"), Some(Work::Warden));
        assert_eq!(Work::Warden.building(), "prison");
        assert_eq!(Work::Build.building(), "build");
        assert_eq!(Work::Warden.title_line().key, "work.foundry_settlements.warden");
        assert_eq!(blueprint::station_block(Work::Warden), WARDEN_DESK);
        // Opted into, like guarding; a save from before the warden loads it off.
        assert_eq!(Priorities::starting().get(Work::Warden), None);
        let old = Priorities::from(vec![2u8; 18]);
        assert_eq!(old.get(Work::Art), Some(2));
        assert_eq!(old.get(Work::Warden), None);
        let mut letters: Vec<&str> = Work::ALL.iter().map(|w| w.letter()).collect();
        letters.sort();
        letters.dedup();
        assert_eq!(letters.len(), Work::ALL.len());
    }
}
