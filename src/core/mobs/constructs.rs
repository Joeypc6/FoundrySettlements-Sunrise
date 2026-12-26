//! MECHS (#862): the Clockwork Remnant, a late raid culture of machines: its squads, when it comes, shock and adaptation, and what its husks give.

use crate::core::camp::Camp;
use crate::core::factions::FactionKind;
use crate::core::raid_run;
use crate::core::raiders::FOLLOW_RANGE;
use crate::core::raids::{self, Culture, Horde};
use crate::core::recreation::roll;
use crate::core::{Vec3, World};
use serde::{Deserialize, Serialize};

pub const BLADE_STALKER: &str = "foundry_settlements:blade_stalker";
pub const ARC_MARKSMAN: &str = "foundry_settlements:arc_marksman";
pub const SIEGE_BOMBARD: &str = "foundry_settlements:siege_bombard";
pub const DREADNOUGHT_GOLEM: &str = "foundry_settlements:dreadnought_golem";
pub const SHOCK_CHARGE: &str = "foundry_settlements:shock_charge";
pub const COMPONENT: &str = "foundry_settlements:clockwork_component";

/// The raid points and wealth from which the Remnant takes notice of a settlement.
pub const MIN_POINTS: u32 = 1_200;
pub const MIN_WEALTH: f32 = 100_000.0;
/// One raid in this many is the Remnant's once it may come.
const ONE_IN: u64 = 4;
/// Most units a squad is worked out for.
const MAX_SQUAD: u32 = 1_000;

/// How far its marksmen and bombards shoot.
pub const RANGE: f64 = 40.0;
/// Armour a marksman's bolt goes through.
pub const BOLT_PENETRATION: f32 = 0.6;
/// The blast of a bombard's shell.
pub const SHELL_POWER: f32 = 1.2;

/// Reach of a shock charge's burst.
pub const SHOCK_RADIUS: f64 = 4.0;
pub const STUN: u64 = 100;
/// The heaviest frame shakes a shock off sooner.
pub const HEAVY_STUN: u64 = 60;
/// How long a construct that came to stays adapted.
pub const ADAPT: u64 = 600;
const STEP: u64 = 20;
/// How long constructs go on fighting an outsider who attacked them.
pub const GRUDGE: u64 = 1_200;

pub fn is_construct(kind: &str) -> bool {
    raids::raider(kind).is_some_and(|(culture, _)| culture == Culture::Construct)
}

/// The raid points one unit costs.
pub fn cost(kind: &str) -> u32 {
    match kind {
        ARC_MARKSMAN => 130,
        SIEGE_BOMBARD => 160,
        DREADNOUGHT_GOLEM => 300,
        _ => 100,
    }
}

/// The make-up of `n` constructs: three in eight shoot, one in eight is a dreadnought.
pub fn squad(n: u32) -> Horde {
    let (chiefs, archers) = (n / 8, n * 3 / 8);
    Horde { melee: n - chiefs - archers, archers, chiefs }
}

/// The unit types of a squad, one entry for each construct; every third shooter is a bombard.
pub fn members(squad: &Horde) -> impl Iterator<Item = &'static str> {
    let bombards = squad.archers / 3;
    [(DREADNOUGHT_GOLEM, squad.chiefs), (ARC_MARKSMAN, squad.archers - bombards), (SIEGE_BOMBARD, bombards), (BLADE_STALKER, squad.melee)]
        .into_iter()
        .flat_map(|(kind, n)| (0..n).map(move |_| kind))
}

pub fn squad_cost(squad: &Horde) -> u32 {
    members(squad).map(cost).sum()
}

/// The largest squad `points` pay for, at least one construct.
pub fn squad_size(points: u32) -> u32 {
    (1..=MAX_SQUAD).take_while(|&n| squad_cost(&squad(n)) <= points).last().unwrap_or(1)
}

/// Whether the settlement is rich and strong enough to draw the Remnant.
pub fn may_come(camp: &Camp, now: u64) -> bool {
    camp.rt.rules.storyteller && !camp.illagers.ominous && camp.story.wealth.total() >= MIN_WEALTH && camp.planned_points(now) >= MIN_POINTS
}

/// Whether this raid is the Remnant's.
pub fn picks(camp: &Camp, now: u64, seed: u64) -> bool {
    may_come(camp, now) && roll(seed ^ 0x434C_4F43) % ONE_IN == 0
}

/// A construct a shock hit: halted until `until`, then proof against another until `adapted_until`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shocked {
    pub uuid: u128,
    pub until: u64,
    pub adapted_until: u64,
}

pub fn stun_ticks(kind: &str) -> u64 {
    if kind == DREADNOUGHT_GOLEM { HEAVY_STUN } else { STUN }
}

/// Shocks a construct; false when it is still stunned or adapted.
pub fn shock(camp: &mut Camp, uuid: u128, kind: &str, now: u64) -> bool {
    camp.shocked.retain(|s| now < s.adapted_until);
    if camp.shocked.iter().any(|s| s.uuid == uuid) {
        return false;
    }
    let until = now + stun_ticks(kind);
    camp.shocked.push(Shocked { uuid, until, adapted_until: until + ADAPT });
    true
}

pub fn halted(camp: &Camp, uuid: u128, now: u64) -> bool {
    camp.shocked.iter().any(|s| s.uuid == uuid && now < s.until)
}

/// The settlement a construct at `at` fights: the one it raids, else the nearest running one it could see from there.
pub fn camp_of(camps: &[Camp], uuid: u128, at: Vec3) -> Option<usize> {
    let away = |c: &Camp| {
        let heart = c.hall.unwrap_or(c.center);
        (f64::from(heart[0]) - at[0]).hypot(f64::from(heart[2]) - at[2])
    };
    let near = |c: &Camp| !c.clock.paused() && !c.fully_abandoned && away(c) <= f64::from(c.claim_radius) * 16.0 + FOLLOW_RANGE;
    camps
        .iter()
        .position(|c| raid_run::on_roster(c, uuid))
        .or_else(|| (0..camps.len()).filter(|&i| near(&camps[i])).min_by(|&a, &b| away(&camps[a]).total_cmp(&away(&camps[b]))))
}

/// Whom a settlement's constructs fight: its residents and colonists (by entity id), nobody else unprovoked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quarry {
    pub colony: Option<u32>,
    pub players: Vec<u128>,
    pub colonists: Vec<u32>,
}

/// An entity a construct could aim at or a shell could reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub id: u32,
    pub living: bool,
    pub player: Option<u128>,
}

impl Quarry {
    pub fn of(camp: &Camp, colonists: Vec<u32>) -> Quarry {
        Quarry { colony: Some(camp.colony_id), players: camp.permissions.residents(camp.owner), colonists }
    }

    /// Whether `target` is fair game; `provoked`: it attacked them lately.
    pub fn holds(&self, target: &Target, provoked: bool) -> bool {
        target.living && (provoked || target.player.map_or_else(|| self.colonists.contains(&target.id), |p| self.players.contains(&p)))
    }

    /// Those of `seen` a construct at `from` may hunt, the nearest first; whoever is not fair game is passed over.
    pub fn foes(&self, from: Vec3, seen: &[(Target, Vec3)], provoked: impl Fn(u32) -> bool) -> Vec<Target> {
        let away = |at: &Vec3| at.iter().zip(from).map(|(a, b)| (a - b).powi(2)).sum::<f64>();
        let mut near: Vec<(f64, Target)> = seen.iter().map(|(t, at)| (away(at), *t)).filter(|(d, t)| *d <= FOLLOW_RANGE * FOLLOW_RANGE && self.holds(t, provoked(t.id))).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().map(|(_, t)| t).collect()
    }
}

/// Holds the stunned still and lets them go again.
pub fn tick(camp: &mut Camp, w: &mut dyn World) {
    let now = w.time();
    if camp.shocked.is_empty() || now % STEP != 0 {
        return;
    }
    for s in &camp.shocked {
        w.construct_halt(s.uuid, now < s.until);
    }
    camp.shocked.retain(|s| now < s.adapted_until);
}

/// Status effects that act on flesh.
pub const FLESH_EFFECTS: [&str; 12] = [
    "minecraft:poison", "minecraft:wither", "minecraft:hunger", "minecraft:nausea", "minecraft:blindness", "minecraft:darkness", "minecraft:infested", "minecraft:regeneration",
    "minecraft:instant_health", "minecraft:instant_damage", "minecraft:saturation", "minecraft:weakness",
];

/// Harm a construct shrugs off: want of air or food, poison, heat short of lava, and cold.
pub fn unfelt(damage_type: &str) -> bool {
    matches!(
        crate::core::short(damage_type),
        "drown" | "in_wall" | "starve" | "dry_out" | "freeze" | "wither" | "magic" | "on_fire" | "in_fire" | "hot_floor" | "campfire"
    )
}

pub fn shocks(damage_type: &str) -> bool {
    crate::core::short(damage_type) == "lightning_bolt"
}

const DRAG: f64 = 0.99;
const GRAVITY: f64 = 0.05;
/// Longest flight a shot is worked out for.
const MAX_FLIGHT: i32 = 120;

/// How a construct shoots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub speed: f64,
    /// Ticks from taking aim to the first shot, and between shots.
    pub every: u64,
    /// The arrow's damage for each point of the unit's own.
    pub damage: f64,
}

pub fn shot_of(kind: &str) -> Option<Shot> {
    match kind {
        ARC_MARKSMAN => Some(Shot { speed: 3.2, every: 60, damage: 0.8 }),
        SIEGE_BOMBARD => Some(Shot { speed: 1.9, every: 100, damage: 0.1 }),
        _ => None,
    }
}

/// The arrow velocity, at most `speed`, that goes from `from` to `to`; None: out of reach.
pub fn aim(from: Vec3, to: Vec3, speed: f64) -> Option<Vec3> {
    let gap = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    (1..=MAX_FLIGHT).find_map(|ticks| {
        let t = f64::from(ticks);
        let carried = (1.0 - DRAG.powi(ticks)) / (1.0 - DRAG);
        let drop = GRAVITY * (t - carried) / (1.0 - DRAG);
        let v = [gap[0] / carried, (gap[1] + drop) / carried, gap[2] / carried];
        (v.iter().map(|c| c * c).sum::<f64>() <= speed * speed).then_some(v)
    })
}

pub fn faction() -> u8 {
    FactionKind::Clockwork.slot()
}
